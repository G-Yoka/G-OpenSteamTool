//! Steam `appinfo` 缓存的读取入口。
//!
//! 2026 年末起 Steam 客户端把 `appcache/appinfo.vdf` 拆成 `appcache/appinfo/`
//! 下的 256 个分片 `appinfo_00.vdf` … `appinfo_ff.vdf`（格式魔数 0x0756442A），
//! 转换完就删掉旧文件。这里两种布局都读：先读分片目录，没有可用的分片再
//! 回退到旧的单文件（v40/v41），旧 `steam-vdf-parser` 只能解析旧格式。
//!
//! 分片格式（均为小端）：
//! - 44 字节文件头：magic、universe、分片号、分片数、app 数、索引字节数、
//!   字符串数、字符串表字节数、数据字节数、索引 CRC32、头 CRC32
//! - 索引：每条 `appid`、数据偏移、数据长度、摘要长度，后面是 `摘要长度`
//!   字节的派生字段（`16 + 摘要长度` 是一条的长度）
//! - 字符串表：NUL 结尾的字符串，没有计数
//! - 数据：每条 20 字节 SHA-1 之后接跟 v41 相同的二进制 VDF（key 是字符串
//!   表下标）
//!
//! 为复用 `steam-vdf-parser` 的 v41 解析器（它认识字符串表下标的 key），把
//! 一个分片重组成同数据的 v41 单文件再交给它解析。

use std::fs;
use std::path::{Path, PathBuf};

use steam_vdf_parser::binary::{read_u32_le, read_u32_le_at};
use steam_vdf_parser::value::{Obj as VdfObject, Value as VdfValue};
use steam_vdf_parser::Vdf;

/// 分片文件魔数：appinfo 格式 42（0x0756442A）。
const SHARD_MAGIC: u32 = 0x0756_442A;
/// 旧单文件 v41 的魔数。重组分片时用它作为假文件的头。
const APPINFO_MAGIC_V41: u32 = 0x0756_4429;

const SHARD_HEADER_LEN: usize = 44;
const SHARD_INDEX_ENTRY_HEADER_LEN: usize = 16;
const SHARD_PAYLOAD_HASH_LEN: usize = 20;
/// v41 app 条目头里 size 字段之后的固定部分是 60 字节；
/// 加上 appid/size 两个 u32 共 68 字节。
const APPINFO_ENTRY_HEADER_AFTER_SIZE: usize = 60;
const APPINFO_ENTRY_HEADER_LEN: usize = 8 + APPINFO_ENTRY_HEADER_AFTER_SIZE;

/// 解析出来的 appinfo 文档：根对象以 AppId 的十进制字符串为 key。
pub struct AppInfoCache {
    pub document: Vdf<'static>,
    /// 数据来自哪种布局，用于界面/日志说明。
    pub source: &'static str,
}

/// 读取 Steam 的 appinfo 缓存。
///
/// 分片目录存在时优先读分片；读不出（目录为空 / 全部损坏）再回退旧单文件。
/// 两者都找不到或都读不出时返回带原因的错误。
pub fn load(steam_dir: &Path) -> Result<AppInfoCache, String> {
    let appcache = steam_dir.join("appcache");
    let legacy_path = appcache.join("appinfo.vdf");
    let shard_dir = appcache.join("appinfo");

    let mut failures: Vec<String> = Vec::new();

    if shard_dir.is_dir() {
        match read_shards(&shard_dir) {
            Ok(document) => {
                return Ok(AppInfoCache {
                    document,
                    source: "appcache/appinfo/*.vdf",
                });
            }
            Err(err) => failures.push(err),
        }
    }

    if legacy_path.is_file() {
        match read_legacy(&legacy_path) {
            Ok(document) => {
                return Ok(AppInfoCache {
                    document,
                    source: "appcache/appinfo.vdf",
                });
            }
            Err(err) => failures.push(err),
        }
    }

    if failures.is_empty() {
        Err(format!(
            "无法读取 appinfo 缓存：{} 和 {} 都不存在，请先启动一次 Steam 让客户端生成缓存",
            legacy_path.display(),
            shard_dir.display()
        ))
    } else {
        Err(failures.join("；"))
    }
}

fn read_legacy(path: &Path) -> Result<Vdf<'static>, String> {
    let data = fs::read(path).map_err(|err| format!("无法读取 {}: {err}", path.display()))?;
    let document = steam_vdf_parser::parse_appinfo(&data)
        .map_err(|err| format!("无法解析 {}: {err}", path.display()))?;
    Ok(document.into_owned())
}

fn read_shards(dir: &Path) -> Result<Vdf<'static>, String> {
    let read_dir = fs::read_dir(dir).map_err(|err| format!("无法读取 {}: {err}", dir.display()))?;
    let mut paths: Vec<PathBuf> = read_dir
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(is_shard_name)
        })
        .collect();
    paths.sort();
    if paths.is_empty() {
        return Err(format!("{} 下没有 appinfo_*.vdf 分片", dir.display()));
    }

    let mut root = VdfObject::new();
    let mut failure: Option<String> = None;
    let mut failed = 0usize;
    for path in paths {
        let parsed = fs::read(&path)
            .map_err(|err| format!("无法读取 {}: {err}", path.display()))
            .and_then(|data| {
                parse_shard(&data).map_err(|err| format!("{}: {err}", path.display()))
            });
        match parsed {
            Ok(shard) => {
                if let Some(object) = shard.as_obj() {
                    // 分片之间没有重复的 appid；直接合并成一个“旧格式”根对象，
                    // 调用方原来的遍历代码（dlc_appids_from_appinfo 等）不用改。
                    for (key, value) in object.iter() {
                        root.insert(key.clone(), value.clone());
                    }
                }
            }
            Err(err) => {
                failed += 1;
                if failure.is_none() {
                    failure = Some(err);
                }
            }
        }
    }

    if root.is_empty() {
        let detail = failure.unwrap_or_else(|| "没有可解析的条目".into());
        return Err(format!(
            "无法从 {} 读取 appinfo 分片（{failed} 个失败）：{detail}",
            dir.display()
        ));
    }
    Ok(Vdf::new("appinfo_universe_1", VdfValue::Obj(root)))
}

/// 分片文件名必须是 `appinfo_<两位十六进制>.vdf`（`appinfo_a6.vdf.123.tmp` 之类的
/// 临时文件不读）。
fn is_shard_name(name: &str) -> bool {
    let Some(middle) = name
        .strip_prefix("appinfo_")
        .and_then(|rest| rest.strip_suffix(".vdf"))
    else {
        return false;
    };
    middle.len() == 2 && middle.bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// 把 v42 分片重组成 v41 单文件的字节流再交给 `steam-vdf-parser`。
///
/// 分片的每条索引已经给出 appid、数据偏移与长度：取数据去掉前 20 字节
/// SHA-1 后的二进制 VDF，填进 v41 的 68 字节 app 条目头（除 appid 与
/// size 外的字段解析器不读，填 0 即可），末尾接上带计数的原字符串表。
fn parse_shard(data: &[u8]) -> Result<Vdf<'static>, String> {
    if data.len() < SHARD_HEADER_LEN {
        return Err("分片文件过短".into());
    }
    let magic = read_u32_le(data).ok_or("读取分片魔数失败")?;
    if magic != SHARD_MAGIC {
        return Err(format!("分片魔数不对：{magic:#010x}"));
    }
    let universe = read_u32_le(&data[4..]).ok_or("读取 universe 失败")?;
    let app_count = read_u32_le_at(data, 16).ok_or("读取 app 数失败")? as usize;
    let index_size = read_u32_le_at(data, 20).ok_or("读取索引长度失败")? as usize;
    let string_count = read_u32_le_at(data, 24).ok_or("读取字符串数失败")?;
    let string_table_size = read_u32_le_at(data, 28).ok_or("读取字符串表长度失败")? as usize;
    let data_size = read_u32_le_at(data, 32).ok_or("读取数据长度失败")? as usize;

    let index_start = SHARD_HEADER_LEN;
    let index_end = index_start.checked_add(index_size).ok_or("索引长度溢出")?;
    let strings_end = index_end
        .checked_add(string_table_size)
        .ok_or("字符串表长度溢出")?;
    let data_end = strings_end.checked_add(data_size).ok_or("数据长度溢出")?;
    if data_end > data.len() {
        return Err(format!(
            "分片长度不够：需要 {data_end} 字节，文件只有 {} 字节",
            data.len()
        ));
    }

    let index = &data[index_start..index_end];
    let strings = &data[index_end..strings_end];
    let payloads = &data[strings_end..data_end];

    let mut entries: Vec<(u32, usize, usize)> = Vec::with_capacity(app_count);
    let mut offset = 0usize;
    for _ in 0..app_count {
        if offset + SHARD_INDEX_ENTRY_HEADER_LEN > index.len() {
            return Err("分片索引表被截断".into());
        }
        let appid = read_u32_le_at(index, offset).ok_or("读取索引 appid 失败")?;
        let data_offset = read_u32_le_at(index, offset + 4).ok_or("读取索引数据偏移失败")? as usize;
        let entry_data_size =
            read_u32_le_at(index, offset + 8).ok_or("读取索引数据长度失败")? as usize;
        let summary_size =
            read_u32_le_at(index, offset + 12).ok_or("读取索引摘要长度失败")? as usize;
        let entry_len = SHARD_INDEX_ENTRY_HEADER_LEN
            .checked_add(summary_size)
            .ok_or("索引条目长度溢出")?;
        if entry_len > index.len() - offset {
            return Err("分片索引条目越界".into());
        }
        let end = data_offset
            .checked_add(entry_data_size)
            .ok_or("索引数据范围溢出")?;
        if end > payloads.len() {
            return Err("分片索引的数据范围越界".into());
        }
        entries.push((appid, data_offset, entry_data_size));
        offset += entry_len;
    }
    if offset != index.len() {
        return Err("分片索引长度与 app 数对不上".into());
    }

    // 组装等价的 v41 文件：16 字节头 + 各 app 条目（68 字节头 + VDF）+ 字符串表。
    let app_bytes = entries
        .iter()
        .try_fold(0usize, |total, (_, _, size)| {
            total
                .checked_add(APPINFO_ENTRY_HEADER_LEN + size.saturating_sub(SHARD_PAYLOAD_HASH_LEN))
        })
        .ok_or("分片条目总长度溢出")?;
    let string_table_offset = 16usize.checked_add(app_bytes).ok_or("字符串表偏移溢出")?;
    let mut converted = Vec::with_capacity(string_table_offset + 4 + string_table_size);
    converted.extend_from_slice(&APPINFO_MAGIC_V41.to_le_bytes());
    converted.extend_from_slice(&universe.to_le_bytes());
    converted.extend_from_slice(&(string_table_offset as u64).to_le_bytes());

    for (appid, data_offset, entry_data_size) in &entries {
        let payload = &payloads[*data_offset..*data_offset + *entry_data_size];
        if payload.len() < SHARD_PAYLOAD_HASH_LEN {
            return Err(format!("appid {appid} 的数据不足 20 字节"));
        }
        let vdf = &payload[SHARD_PAYLOAD_HASH_LEN..];
        let size = APPINFO_ENTRY_HEADER_AFTER_SIZE + vdf.len();
        let size = u32::try_from(size).map_err(|_| "单条 app 数据过大".to_string())?;
        converted.extend_from_slice(&appid.to_le_bytes());
        converted.extend_from_slice(&size.to_le_bytes());
        converted.extend_from_slice(&[0u8; APPINFO_ENTRY_HEADER_AFTER_SIZE]);
        converted.extend_from_slice(vdf);
    }
    converted.extend_from_slice(&string_count.to_le_bytes());
    converted.extend_from_slice(strings);

    let document = steam_vdf_parser::parse_appinfo(&converted)
        .map_err(|err| format!("重组后的 appinfo 解析失败: {err}"))?;
    Ok(document.into_owned())
}

#[cfg(test)]
pub(crate) mod test_support {
    use super::*;

    /// 供测试用的小型 v42 分片构造器。把 `(key, value)` 树按字符串表下标编码成
    /// 二进制 VDF，再包成 44 字节头 + 索引 + 字符串表 + 数据。
    #[derive(Clone, Debug)]
    pub enum Val {
        Obj(Vec<(&'static str, Val)>),
        Str(&'static str),
        Int(i32),
    }

    pub fn shard(shard_index: u32, apps: &[(u32, Val)]) -> Vec<u8> {
        let mut strings: Vec<&'static str> = Vec::new();
        let mut payloads: Vec<Vec<u8>> = Vec::new();
        for (_, node) in apps {
            let mut body = Vec::new();
            encode_obj(node, &mut strings, &mut body);
            payloads.push(body);
        }

        let mut string_table = Vec::new();
        for value in &strings {
            string_table.extend_from_slice(value.as_bytes());
            string_table.push(0);
        }

        let app_count = apps.len();
        let mut index = Vec::with_capacity(app_count * 80);
        let mut data_section = Vec::new();
        for ((appid, _), payload) in apps.iter().zip(payloads.iter()) {
            let data_size = SHARD_PAYLOAD_HASH_LEN + payload.len();
            index.extend_from_slice(&appid.to_le_bytes());
            index.extend_from_slice(&(data_section.len() as u32).to_le_bytes());
            index.extend_from_slice(&(data_size as u32).to_le_bytes());
            index.extend_from_slice(&64u32.to_le_bytes());
            index.extend_from_slice(&[0u8; 64]);
            data_section.extend_from_slice(&[0u8; SHARD_PAYLOAD_HASH_LEN]);
            data_section.extend_from_slice(payload);
        }

        let mut out = Vec::new();
        out.extend_from_slice(&SHARD_MAGIC.to_le_bytes());
        out.extend_from_slice(&1u32.to_le_bytes());
        out.extend_from_slice(&shard_index.to_le_bytes());
        out.extend_from_slice(&256u32.to_le_bytes());
        out.extend_from_slice(&(app_count as u32).to_le_bytes());
        out.extend_from_slice(&(index.len() as u32).to_le_bytes());
        out.extend_from_slice(&(strings.len() as u32).to_le_bytes());
        out.extend_from_slice(&(string_table.len() as u32).to_le_bytes());
        out.extend_from_slice(&(data_section.len() as u32).to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes()); // index CRC
        out.extend_from_slice(&0u32.to_le_bytes()); // header CRC
        out.extend_from_slice(&index);
        out.extend_from_slice(&string_table);
        out.extend_from_slice(&data_section);
        out
    }

    fn intern(strings: &mut Vec<&'static str>, value: &'static str) -> u32 {
        if let Some(index) = strings.iter().position(|existing| *existing == value) {
            return index as u32;
        }
        strings.push(value);
        (strings.len() - 1) as u32
    }

    fn encode_obj(node: &Val, strings: &mut Vec<&'static str>, out: &mut Vec<u8>) {
        let Val::Obj(items) = node else {
            return;
        };
        for (key, value) in items {
            let key_index = intern(strings, key).to_le_bytes();
            match value {
                Val::Obj(_) => {
                    out.push(0x00);
                    out.extend_from_slice(&key_index);
                    encode_obj(value, strings, out);
                    out.push(0x08);
                }
                Val::Str(text) => {
                    out.push(0x01);
                    out.extend_from_slice(&key_index);
                    out.extend_from_slice(text.as_bytes());
                    out.push(0);
                }
                Val::Int(number) => {
                    out.push(0x02);
                    out.extend_from_slice(&key_index);
                    out.extend_from_slice(&number.to_le_bytes());
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::test_support::{shard, Val};
    use super::*;

    fn write_shard(dir: &Path, name: &str, data: &[u8]) {
        let shard_dir = dir.join("appcache").join("appinfo");
        fs::create_dir_all(&shard_dir).unwrap();
        fs::write(shard_dir.join(name), data).unwrap();
    }

    #[test]
    fn loads_apps_from_shard_directory() {
        let dir = tempfile::tempdir().unwrap();
        let data = shard(
            0,
            &[
                (
                    100,
                    Val::Obj(vec![(
                        "appinfo",
                        Val::Obj(vec![
                            ("appid", Val::Int(100)),
                            ("common", Val::Obj(vec![("name", Val::Str("Shard Game"))])),
                        ]),
                    )]),
                ),
                (
                    200,
                    Val::Obj(vec![("appinfo", Val::Obj(vec![("appid", Val::Int(200))]))]),
                ),
            ],
        );
        write_shard(dir.path(), "appinfo_00.vdf", &data);

        let cache = load(dir.path()).unwrap();
        assert_eq!(cache.source, "appcache/appinfo/*.vdf");
        let root = cache.document.as_obj().unwrap();
        assert_eq!(root.len(), 2);
        assert_eq!(
            root.get("100")
                .and_then(VdfValue::as_obj)
                .and_then(|app| app.get("appinfo"))
                .and_then(VdfValue::as_obj)
                .and_then(|payload| payload.get("common"))
                .and_then(VdfValue::as_obj)
                .and_then(|common| common.get("name"))
                .and_then(VdfValue::as_str),
            Some("Shard Game")
        );
    }

    #[test]
    fn falls_back_to_legacy_file_when_shards_are_missing() {
        let dir = tempfile::tempdir().unwrap();
        // 没有分片目录时走旧 appinfo.vdf 的读取分支：这里只验证错误信息里
        // 带上了该路径（完整的 v41 夹具见 steam-vdf-parser 自己的测试）。
        let appcache = dir.path().join("appcache");
        fs::create_dir_all(&appcache).unwrap();
        fs::write(appcache.join("appinfo.vdf"), b"not a vdf").unwrap();
        let err = match load(dir.path()) {
            Ok(_) => panic!("expected parse error"),
            Err(err) => err,
        };
        assert!(err.contains("appinfo.vdf"));
    }

    #[test]
    fn skips_temp_files_and_corrupt_shards() {
        let dir = tempfile::tempdir().unwrap();
        let data = shard(
            0,
            &[(
                100,
                Val::Obj(vec![("appinfo", Val::Obj(vec![("appid", Val::Int(100))]))]),
            )],
        );
        write_shard(dir.path(), "appinfo_00.vdf", &data);
        write_shard(dir.path(), "appinfo_00.vdf.123.tmp", b"junk");
        write_shard(dir.path(), "appinfo_01.vdf", b"broken");

        let cache = load(dir.path()).unwrap();
        assert_eq!(cache.document.as_obj().unwrap().len(), 1);
    }

    #[test]
    fn reports_missing_cache_with_both_layouts() {
        let dir = tempfile::tempdir().unwrap();
        let err = match load(dir.path()) {
            Ok(_) => panic!("expected missing cache error"),
            Err(err) => err,
        };
        assert!(err.contains("appinfo.vdf"));
        assert!(err.contains("appinfo"));
    }
}
