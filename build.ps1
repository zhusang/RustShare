# Windows x64. Run from PowerShell with .\build.ps1
param([string]$Toolchain = "1.91.0-x86_64-pc-windows-gnu", [switch]$BrowserTests)
$ErrorActionPreference = 'Stop'
$oldPath = $env:PATH
$oldTarget = $env:CARGO_TARGET_DIR
$oldToolchain = $env:RUSTUP_TOOLCHAIN
$oldPython = $env:PYTHONUTF8
Push-Location -LiteralPath $PSScriptRoot
try {
    $env:RUSTUP_TOOLCHAIN = $Toolchain
    if ($Toolchain -like '*-gnu' -and (Test-Path -LiteralPath 'C:\msys64\mingw64\bin\windres.exe')) {
        $env:PATH = "C:\msys64\mingw64\bin;$env:PATH"
    }
    # Some versions of the MinGW linker cannot read paths containing CJK characters.
    if (-not $env:CARGO_TARGET_DIR) {
        $env:CARGO_TARGET_DIR = Join-Path $env:LOCALAPPDATA 'RustShare-build\gongxiang'
    }
    cargo test --locked --release
    if ($LASTEXITCODE -ne 0) { throw 'Tests failed.' }
    if ($BrowserTests) {
        $env:PYTHONUTF8 = '1'
        python qa/browser.py
        if ($LASTEXITCODE -ne 0) { throw 'Browser tests failed.' }
    }
    cargo build --locked --release
    if ($LASTEXITCODE -ne 0) { throw 'Build failed.' }
    $bin = Join-Path $env:CARGO_TARGET_DIR 'release\RustShare.exe'
    New-Item -ItemType Directory -Path 'dist' -Force | Out-Null
    $version = (Get-Content -LiteralPath Cargo.toml | Select-String -Pattern '^version = "([^"]+)"').Matches[0].Groups[1].Value
    $output = Join-Path 'dist' "RustShare-v$version.exe"
    Copy-Item -LiteralPath $bin -Destination $output -Force
    if ((Get-FileHash $bin).Hash -ne (Get-FileHash $output).Hash) {throw 'Copy verification failed.'}
    Get-Item -LiteralPath $output | Select-Object FullName,Length
} finally {
    Pop-Location
    $env:PATH = $oldPath
    $env:CARGO_TARGET_DIR = $oldTarget
    $env:RUSTUP_TOOLCHAIN = $oldToolchain
    $env:PYTHONUTF8 = $oldPython
}
