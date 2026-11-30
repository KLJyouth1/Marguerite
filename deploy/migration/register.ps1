param([Parameter(Mandatory)][string]$ServiceAccount, [switch]$BackendOnly)
$ErrorActionPreference = 'Stop'
$principal = New-ScheduledTaskPrincipal -UserId $ServiceAccount -LogonType S4U -RunLevel Limited
$trigger = New-ScheduledTaskTrigger -AtStartup
$settings = New-ScheduledTaskSettingsSet -RestartCount 999 -RestartInterval (New-TimeSpan -Minutes 1) -ExecutionTimeLimit ([TimeSpan]::Zero) -MultipleInstances IgnoreNew -StartWhenAvailable
$actions = [ordered]@{'Marguerite-Site' = New-ScheduledTaskAction -Execute "$PSScriptRoot\.venv\Scripts\python.exe" -Argument 'serve.py' -WorkingDirectory $PSScriptRoot}
if (!$BackendOnly) {
    $actions['Marguerite-HTTPS'] = New-ScheduledTaskAction -Execute "$PSScriptRoot\runtime\proxy\caddy.exe" -Argument 'run --config Caddyfile --adapter caddyfile' -WorkingDirectory $PSScriptRoot
}
foreach ($name in $actions.Keys) {
    if (Get-ScheduledTask -TaskPath '\' | Where-Object TaskName -eq $name) { throw "Existing task: $name" }
}
foreach ($name in $actions.Keys) {
    if ($name -eq 'Marguerite-HTTPS') {
        $principal = New-ScheduledTaskPrincipal -UserId "$env:COMPUTERNAME\MrgSiteTLS" -LogonType S4U -RunLevel Limited
    }
    Register-ScheduledTask -TaskName $name -Action $actions[$name] -Principal $principal -Trigger $trigger -Settings $settings
}
