# Downloads the pinned sing-box release into scripts/dl and verifies its SHA-256.
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$version = '1.14.6'
$sha256 = 'c298c9c295d320ac838aa284a36121cd6f1450feb6768b56fa4ed59f0d24517b'

$name = "sing-box-$version-windows-amd64"
$dl = Join-Path $PSScriptRoot 'dl'
$exe = Join-Path $dl "$name\sing-box.exe"
$zip = Join-Path $dl "$name.zip"
New-Item -ItemType Directory -Force $dl | Out-Null

if (-not (Test-Path $zip)) {
    Invoke-WebRequest -UseBasicParsing -OutFile $zip `
        "https://github.com/SagerNet/sing-box/releases/download/v$version/$name.zip"
}
$actual = (Get-FileHash $zip -Algorithm SHA256).Hash.ToLowerInvariant()
if ($actual -ne $sha256) {
    Remove-Item $zip
    throw "sing-box $version has SHA-256 $actual, expected $sha256"
}
# Always unpack the verified archive, so an exe changed on disk is never reused.
Expand-Archive $zip $dl -Force
if (-not (Test-Path $exe)) { throw "sing-box.exe is not in the archive" }
Write-Output $exe
