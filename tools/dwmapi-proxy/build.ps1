# Rebuild app/src-tauri/resources/dlls/dwmapi.dll from dwmapi.cpp.
# Needs Visual Studio Build Tools (MSVC x64 toolchain).
$ErrorActionPreference = 'Stop'

$here = Split-Path -Parent $MyInvocation.MyCommand.Path
$repo = (Resolve-Path (Join-Path $here '..\..')).Path
$target = Join-Path $repo 'app\src-tauri\resources\dlls\dwmapi.dll'

$vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
if (-not (Test-Path $vswhere)) { throw 'vswhere.exe not found; install Visual Studio Build Tools.' }
$vs = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
if (-not $vs) { throw 'Visual Studio Build Tools with the C++ toolchain not found.' }
$vcvars = Join-Path $vs 'VC\Auxiliary\Build\vcvars64.bat'
if (-not (Test-Path $vcvars)) { throw "vcvars64.bat not found: $vcvars" }

$out = Join-Path $env:TEMP 'g-opensteamtool-dwmapi-build'
New-Item -ItemType Directory -Force -Path $out | Out-Null

& cmd /c "`"$vcvars`" >nul && cd /d `"$out`" && cl /nologo /O2 /MT /LD /Brepro `"$here\dwmapi.cpp`" /Fe:dwmapi.dll /link /NOLOGO"
if ($LASTEXITCODE -ne 0) { throw "cl failed with exit code $LASTEXITCODE" }

Copy-Item (Join-Path $out 'dwmapi.dll') $target -Force
Write-Host "Wrote $target"
Write-Host "SHA256 $((Get-FileHash $target -Algorithm SHA256).Hash)"
