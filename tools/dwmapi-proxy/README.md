# dwmapi 代理源码

`app/src-tauri/resources/dlls/dwmapi.dll` 是这个源码编出来的 dwmapi.dll 劫持代理：
`DllMain` 在宿主进程是 `steam.exe` 时 `LoadLibraryA("OpenSteamTool.dll")`，其余导出转发给
系统真正的 `dwmapi.dll`。

- 来源：OpenSteam001/OpenSteamTool `src/dwmapi/dwmapi.cpp`（GPL-3.0）
- 改动：导出转发从裸模块名改成绝对路径，见下。
- 导出名与序号与上游一致（103 个）。

## 2026-12 修复：`Failed to load steamui.dll`

Steam 11.34.72.15（build 1797451042）的 `steamui.dll` 新增了对
`dwmapi.dll!DwmSetWindowAttribute` 的静态导入。

上游源码把 103 个导出写成 `DWMAPI.<name>` 的裸名转发。`dwmapi` 不在 KnownDLLs 里，Windows
按普通搜索顺序（应用目录优先）解析 `DWMAPI` 时又找到了 Steam 根目录里的这个代理自己，
导出永远解析不到（`GetProcAddress` 返回 193），于是 `steamui.dll` 整体加载失败，Steam 弹出
「Steam - 致命错误：Failed to load steamui.dll」。

改法：所有转发目标改为绝对路径 `C:\Windows\System32\dwmapi.<name>`（`DWMAPI_REAL` 宏）。
导出名和序号保持原样。

## 重新编译

需要 MSVC（VS Build Tools）。直接跑 `build.ps1`，或打开 x64 Native Tools Command Prompt：

```bat
cl /nologo /O2 /MT /LD dwmapi.cpp /Fe:dwmapi.dll
```

然后把生成的 `dwmapi.dll` 覆盖到 `app/src-tauri/resources/dlls/dwmapi.dll`。
