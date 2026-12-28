# 统一的 Windows 打包脚本：调用 NSIS 生成安装器 setup.exe（不打 .zip；默认管理员 UAC 安装到 C:\Program Files，所有用户可用）。
# 编码铁律：本文件必须存为 UTF-8 with BOM + LF 换行——Windows PowerShell 5.1 无 BOM 会把中文注释/字符串按系统 ANSI 读成乱码导致解析失败。
# 用法（PowerShell）：-Version 省略或传 auto 时自动取根目录 Cargo.toml 的版本
#   powershell -NoProfile -ExecutionPolicy Bypass -File scripts\package_windows.ps1
# 前置依赖：先执行 cargo build --release -p app-gui --bin handwriting-font-studio，并安装 NSIS（winget install NSIS.NSIS）。
param(
    [string]$Version = "auto",
    [string]$OutFile = "",
    [string]$BinPath = ""
)

$ErrorActionPreference = "Stop"

$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
# 版本单一真源：根目录 Cargo.toml 的 workspace version；传 auto/空或非法版本时回退到它
$cargoVerMatch = Select-String -Path (Join-Path $repoRoot "Cargo.toml") -Pattern '^\s*version\s*=\s*"([^"]+)"' | Select-Object -First 1
$cargoVer = $cargoVerMatch.Matches[0].Groups[1].Value
$ver = ($Version.TrimStart('v') -replace '[^0-9.]', '')
if ($ver -notmatch '^\d+\.\d+') { $ver = $cargoVer }
if ([string]::IsNullOrWhiteSpace($BinPath)) {
    $binPath = Join-Path $repoRoot "target\release\handwriting-font-studio.exe"
} elseif (-not [System.IO.Path]::IsPathRooted($BinPath)) {
    $binPath = Join-Path (Get-Location).Path $BinPath
} else {
    $binPath = $BinPath
}
if (-not (Test-Path -LiteralPath $binPath)) {
    throw "找不到 release 二进制：$binPath。请先运行 cargo build --release -p app-gui --bin handwriting-font-studio"
}

if ([string]::IsNullOrWhiteSpace($OutFile)) {
    $outFull = Join-Path $repoRoot "dist\handwriting-font-studio-windows-x86_64-setup.exe"
} elseif ([System.IO.Path]::IsPathRooted($OutFile)) {
    $outFull = $OutFile
} else {
    $outFull = Join-Path (Get-Location).Path $OutFile
}
$outDir = Split-Path -Parent $outFull
if ($outDir) { New-Item -ItemType Directory -Force -Path $outDir | Out-Null }

# 定位 makensis：先找 PATH，再找默认安装目录
$nsisCmd = Get-Command makensis -ErrorAction SilentlyContinue
if ($nsisCmd) {
    $makensis = $nsisCmd.Source
} else {
    $candidates = @(
        "${env:ProgramFiles(x86)}\NSIS\makensis.exe",
        "$env:ProgramFiles\NSIS\makensis.exe",
        "$env:LOCALAPPDATA\Programs\NSIS\makensis.exe"
    )
    $makensis = $candidates | Where-Object { $_ -and (Test-Path -LiteralPath $_) } | Select-Object -First 1
}
if (-not $makensis) {
    # 兜底递归搜索常见安装根目录（兼容 Chocolatey、便携包等非默认路径安装方式）
    $searchRoots = @("C:\Program Files (x86)\NSIS", "C:\Program Files\NSIS", "C:\tools", "$env:LOCALAPPDATA\Programs\NSIS")
    foreach ($root in $searchRoots) {
        if (Test-Path -LiteralPath $root) {
            $found = Get-ChildItem -LiteralPath $root -Filter "makensis.exe" -Recurse -ErrorAction SilentlyContinue | Select-Object -First 1
            if ($found) { $makensis = $found.FullName; break }
        }
    }
}
if (-not $makensis) {
    throw "未找到 NSIS 编译器 makensis.exe。请先安装 NSIS：winget install NSIS.NSIS（或到 https://nsis.sourceforge.io/ 下载安装）"
}

$nsiScript = Join-Path $PSScriptRoot "installer_windows.nsi"
Push-Location $repoRoot
try {
    & $makensis /V2 "/DVERSION=$ver" "/DOUTFILE=$outFull" "/DREPO_ROOT=$repoRoot" "/DBIN_FILE=$binPath" $nsiScript
    if ($LASTEXITCODE -ne 0) {
        throw "makensis 打包失败（退出码 $LASTEXITCODE）"
    }
} finally {
    Pop-Location
}
Write-Host "[OK] Windows 安装器已生成（版本 $ver）：$outFull" -ForegroundColor Green
