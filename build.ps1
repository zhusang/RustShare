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
    $history = (New-Item -ItemType Directory -Path 'dist\history' -Force).FullName
    $output = Join-Path $PSScriptRoot 'dist\RustShare.exe'
    $version = (Get-Content -LiteralPath Cargo.toml | Select-String -Pattern '^version = "([^"]+)"').Matches[0].Groups[1].Value
    $archive = Join-Path $history "RustShare-v$version.exe"
    $hash = (Get-FileHash -LiteralPath $bin).Hash
    # Never truncate the active program. Stage beside it before switching versions.
    $stage = Join-Path $PSScriptRoot "dist\RustShare-$([guid]::NewGuid()).tmp"
    try {
        Copy-Item -LiteralPath $bin -Destination $stage
        if ((Get-FileHash -LiteralPath $stage).Hash -ne $hash) { throw 'Copy verification failed.' }
        if ((Test-Path -LiteralPath $archive) -and (Get-FileHash -LiteralPath $archive).Hash -ne $hash) {
            $previous = (Get-FileHash -LiteralPath $archive).Hash.Substring(0,12)
            Copy-Item -LiteralPath $archive -Destination (Join-Path $history "RustShare-v$version-$previous.exe")
        }
        Copy-Item -LiteralPath $stage -Destination $archive -Force
        if ((Get-FileHash -LiteralPath $archive).Hash -ne $hash) { throw 'Archive verification failed.' }
        if (Test-Path -LiteralPath $output) {
            $oldHash = (Get-FileHash -LiteralPath $output).Hash
            if ($oldHash -ne $hash) {
                $saved = Get-ChildItem -LiteralPath $history -Filter '*.exe' -File |
                    Where-Object { (Get-FileHash -LiteralPath $_.FullName).Hash -eq $oldHash } |
                    Select-Object -First 1
                if (!$saved) {
                    Copy-Item -LiteralPath $output -Destination (Join-Path $history "RustShare-backup-$($oldHash.Substring(0,12)).exe")
                }
                # PowerShell otherwise converts $null to an empty backup path.
                [IO.File]::Replace($stage, $output, [System.Management.Automation.Language.NullString]::Value)
            }
        } else {
            [IO.File]::Move($stage, $output)
        }
        if ((Get-FileHash -LiteralPath $output).Hash -ne $hash) { throw 'Install verification failed.' }
    } finally {
        if (Test-Path -LiteralPath $stage) { Remove-Item -LiteralPath $stage }
    }
    Get-Item -LiteralPath $output | Select-Object FullName,Length
} finally {
    Pop-Location
    $env:PATH = $oldPath
    $env:CARGO_TARGET_DIR = $oldTarget
    $env:RUSTUP_TOOLCHAIN = $oldToolchain
    $env:PYTHONUTF8 = $oldPython
}
