#Requires -RunAsAdministrator
param([Parameter(Mandatory)][string]$Domain, [Parameter(Mandatory)][string]$AdminEmail,
      [ValidateSet('existing-proxy','standalone')][string]$Mode='existing-proxy',
      [ValidateRange(1024,65535)][int]$Port=18800)
$ErrorActionPreference = 'Stop'
Set-Location -LiteralPath $PSScriptRoot
$releases = (Get-Item -LiteralPath $PSScriptRoot).Parent
if ($releases.Name -ne 'releases') { throw 'Expected site/releases/<version>' }
$shared = Join-Path $releases.Parent.FullName 'shared'
$ports = @($Port)
$accounts = @('MrgSiteApp')
if ($Mode -eq 'standalone') { $ports += 80,443; $accounts += 'MrgSiteTLS' }
$busy = [Net.NetworkInformation.IPGlobalProperties]::GetIPGlobalProperties().GetActiveTcpListeners().Port
foreach ($p in $ports) { if ($p -in $busy) { throw "TCP $p in use" } }
$users = Get-LocalUser
$tasks = Get-ScheduledTask -TaskPath '\'
if ($tasks.TaskName -contains 'Marguerite-Site' -or ($Mode -eq 'standalone' -and $tasks.TaskName -contains 'Marguerite-HTTPS')) { throw 'Existing task; use migration procedure' }
foreach ($name in $accounts) { if ($users.Name -contains $name) { throw "Existing account: $name; use migration procedure" } }
& .\install.ps1
if ($LASTEXITCODE) { throw 'Offline install failed' }
$action = if (Test-Path -LiteralPath $shared) { 'configure' } else { 'init' }
& .\.venv\Scripts\python.exe prepare.py $action $Domain --admin-email $AdminEmail --port $Port
if ($LASTEXITCODE) { throw 'Configuration failed' }
function Grant-Access($path,$permission) {
    & icacls.exe $path /grant:r $permission | Out-Null
    if ($LASTEXITCODE) { throw "ACL failed: $path" }
}
foreach ($name in $accounts) {
    $bytes = New-Object byte[] 48
    $rng = [Security.Cryptography.RandomNumberGenerator]::Create()
    try { $rng.GetBytes($bytes) } finally { $rng.Dispose() }
    $secret = ConvertTo-SecureString ([Convert]::ToBase64String($bytes)+'aA1!') -AsPlainText -Force
    $user = New-LocalUser -Name $name -Password $secret -PasswordNeverExpires -UserMayNotChangePassword
    $sid = '*' + $user.SID.Value
    Grant-Access $PSScriptRoot "${sid}:(OI)(CI)RX"
    if ($name -eq 'MrgSiteApp') {
        Grant-Access $shared "${sid}:(RX,W)"
        Grant-Access (Join-Path $shared '.env') "${sid}:M"
        foreach ($sub in 'uploads','data') { Grant-Access (Join-Path $shared $sub) "${sid}:(OI)(CI)M" }
    }
}
& .\register.ps1 -ServiceAccount "$env:COMPUTERNAME\MrgSiteApp" -BackendOnly:($Mode -eq 'existing-proxy')
Write-Output 'Registered for next boot. Existing proxy mode: merge proxy.location.conf into your HTTPS site.'
