# Installs, uses, updates and removes NetRoute, and checks that nothing is left.
# Changes the machine: meant for a throwaway one (CI). Needs administrator rights.
param([Parameter(Mandatory)][string]$Installer)
$ErrorActionPreference = 'Stop'
if (-not $env:CI) { throw 'This script is for CI machines only.' }

$dir = Join-Path $env:ProgramFiles 'NetRoute'
$data = Join-Path $env:ProgramData 'NetRoute'
$exe = Join-Path $dir 'netroute.exe'

function Assert($ok, [string]$what) {
    if (-not $ok) { throw "FAILED: $what" }
    Write-Host "ok  $what"
}
function Wait-Until([scriptblock]$test, [int]$seconds = 30) {
    $end = (Get-Date).AddSeconds($seconds)
    while ((Get-Date) -lt $end) {
        if (& $test) { return $true }
        Start-Sleep -Milliseconds 300
    }
    return $false
}
function Invoke-NetRoute {
    $out = & $exe @args
    if ($LASTEXITCODE -ne 0) { throw "netroute $args failed: $out" }
    $out
}
function Get-State { try { (& $exe state 2>$null | Out-String) | ConvertFrom-Json } catch { $null } }
function Get-StartMode { (Get-CimInstance Win32_Service -Filter "Name='NetRoute'").StartMode }
# Entries that let anyone but SYSTEM, Administrators and TrustedInstaller write.
function Get-OpenEntries([string]$path) {
    $trusted = 'S-1-5-18', 'S-1-5-32-544', 'S-1-3-0', 'S-1-5-80-956008885-3418522649-1831038044-1853292631-2271478464'
    $write = [Security.AccessControl.FileSystemRights]'WriteData, AppendData, Delete, ChangePermissions, TakeOwnership'
    (Get-Acl $path).GetAccessRules($true, $true, [Security.Principal.SecurityIdentifier]) | Where-Object {
        $_.AccessControlType -eq 'Allow' -and $_.IdentityReference.Value -notin $trusted -and ($_.FileSystemRights -band $write)
    }
}

function Get-IconHash([string]$path) {
    $image = [Drawing.Icon]::ExtractAssociatedIcon($path).ToBitmap()
    $stream = New-Object IO.MemoryStream
    $image.Save($stream, [Drawing.Imaging.ImageFormat]::Png)
    [BitConverter]::ToString([Security.Cryptography.SHA256]::Create().ComputeHash($stream.ToArray()))
}
Add-Type -AssemblyName System.Drawing

# --- install
Start-Process $Installer -ArgumentList '/S' -Wait
foreach ($f in 'netroute-app.exe', 'netroute.exe', 'sing-box.exe', 'LICENSE.txt', 'THIRD_PARTY.txt', 'sing-box-LICENSE.txt', 'GPL-3.0.txt', 'Outfit-LICENSE.txt') {
    Assert (Test-Path (Join-Path $dir $f)) "installed $f"
}
$icon = Get-IconHash (Join-Path $dir 'netroute-app.exe')
Assert ((Get-IconHash (Resolve-Path $Installer).Path) -eq $icon) 'the installer shows the NetRoute icon'
Assert ((Get-IconHash (Join-Path $dir 'uninstall.exe')) -eq $icon) 'the uninstaller shows the NetRoute icon'
Assert (-not (Get-OpenEntries $exe)) 'users cannot replace netroute.exe'
Assert (-not (Get-Service NetRoute -ErrorAction SilentlyContinue)) 'no service until the user wants it'
Invoke-NetRoute adapters | Write-Host

# --- a data folder another user prepared in advance
New-Item -ItemType Directory -Force (Join-Path $data 'private') | Out-Null
'{"apps":[]}' | Set-Content (Join-Path $data 'settings.json')
icacls $data /grant '*S-1-1-0:(OI)(CI)F' /T | Out-Null
Assert (Get-OpenEntries (Join-Path $data 'settings.json')) 'the prepared folder is open'

# --- service
Invoke-NetRoute service install
Assert (Wait-Until { (Get-State).mode -eq 'service' }) 'the service answers on the pipe'
Assert ((Get-CimInstance Win32_Service -Filter "Name='NetRoute'").PathName -like "`"$exe`"*") 'the service path is quoted'
Assert ((Get-StartMode) -eq 'Auto') 'the service starts with Windows'
foreach ($p in $data, (Join-Path $data 'settings.json'), (Join-Path $data 'private')) {
    Assert (-not (Get-OpenEntries $p)) "users cannot write to $p"
}
$readers = (Get-Acl (Join-Path $data 'private\api-secret')).GetAccessRules($true, $true, [Security.Principal.SecurityIdentifier]).IdentityReference.Value
Assert (-not ($readers | Where-Object { $_ -notin 'S-1-5-18', 'S-1-5-32-544' })) 'only administrators can read the API secret'
# The CI machine has only a virtual adapter, so sing-box must not start and touch its network.
Assert ((Get-State).problem.code -eq 'no_home') 'a virtual adapter is not home internet'
Assert (Wait-Until { Test-Path (Join-Path $data 'valve-nets.txt') } 45) 'the Valve list was downloaded'

Invoke-NetRoute set curl.exe mobile
Assert (((Get-State).apps | Where-Object exe -eq 'curl.exe').target -eq 'mobile') 'an app can be set to mobile'

# --- update over a running service
Start-Process $Installer -ArgumentList '/S' -Wait
Assert (Wait-Until { (Get-State).mode -eq 'service' }) 'the service runs again after an update'
Assert (((Get-State).apps | Where-Object exe -eq 'curl.exe').target -eq 'mobile') 'settings survive an update'

# --- off, on, off while it runs
Invoke-NetRoute service disable
Assert ((Get-StartMode) -eq 'Manual') 'start with Windows can be turned off'
Assert (-not (Get-State).problem.detail) 'the service still runs'
Invoke-NetRoute stop
Assert (Wait-Until { -not (Get-Process netroute, sing-box -ErrorAction SilentlyContinue) }) 'stop ends every process'

# --- started by the app (host mode)
$engine = Start-Process $exe -ArgumentList 'run' -WindowStyle Hidden -PassThru
Assert (Wait-Until { (Get-State).mode -eq 'host' }) 'the engine runs without the service'
$second = Start-Process $exe -ArgumentList 'run' -WindowStyle Hidden -PassThru -Wait
Assert ($second.ExitCode -ne 0) 'a second engine refuses to start'
Assert ((Get-Content (Join-Path $data 'last-error.txt') -Raw).Length -gt 0) 'the reason is saved for the app'
Assert ($null -ne (Get-State)) 'the first engine is not disturbed'

# --- remove while it runs
Invoke-NetRoute service install 2>$null
Start-Process (Join-Path $dir 'uninstall.exe') -ArgumentList '/S', '/DELETEAPPDATA' -Wait
Assert (Wait-Until { -not (Test-Path $dir) } 60) 'the program folder is gone'
Assert (Wait-Until { -not (Get-Service NetRoute -ErrorAction SilentlyContinue) }) 'the service is gone'
Assert (Wait-Until { -not (Test-Path $data) }) 'the data folder is gone'
Assert (-not (Get-Process netroute, netroute-app, sing-box -ErrorAction SilentlyContinue)) 'no process is left'
Assert (-not (Get-NetAdapter -Name netroute -ErrorAction SilentlyContinue)) 'no virtual adapter is left'
Write-Host 'All installer checks passed.'
