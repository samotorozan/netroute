# Builds the Windows installer into target/release/bundle/nsis.
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$bin = Join-Path $root 'ui\src-tauri\binaries'
$triple = 'x86_64-pc-windows-msvc'

function Invoke-Native([scriptblock]$command) {
    & $command
    if ($LASTEXITCODE -ne 0) { throw "failed ($LASTEXITCODE): $command" }
}

$singbox = & (Join-Path $PSScriptRoot 'fetch-singbox.ps1')
Push-Location $root
try {
    Invoke-Native { cargo build --release --locked -p netroute-cli }
    New-Item -ItemType Directory -Force $bin | Out-Null
    Copy-Item 'target\release\netroute.exe' "$bin\netroute-$triple.exe" -Force
    Copy-Item $singbox "$bin\sing-box-$triple.exe" -Force
    Copy-Item (Join-Path (Split-Path $singbox) 'LICENSE') "$bin\sing-box-LICENSE.txt" -Force
    Set-Location ui
    Invoke-Native { npm ci }
    Invoke-Native { npx tauri build --config src-tauri/tauri.bundle.conf.json -- --locked }
} finally { Pop-Location }
Get-ChildItem (Join-Path $root 'target\release\bundle\nsis\*.exe') | ForEach-Object FullName
