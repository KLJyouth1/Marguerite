[CmdletBinding()]
param(
  [switch]$Apply,
  [switch]$Report,
  [string]$ReportPath = '',
  [int]$KeepDays = 3
)
$ErrorActionPreference = 'Stop'
if (-not $ReportPath) {
  $stateBase = if ($env:LOCALAPPDATA) { $env:LOCALAPPDATA } else { Join-Path $env:USERPROFILE '.local\share' }
  $ReportPath = Join-Path $stateBase 'Marguerite\disk-hygiene\latest.json'
}
if ($Apply -and $Report) { throw 'Use -Apply or -Report, not both.' }
if ($KeepDays -lt 3) { throw 'KeepDays must be at least 3.' }
$homeDir = $env:USERPROFILE
$cutoff = (Get-Date).AddDays(-$KeepDays)
$stateDir = Split-Path -Parent $ReportPath
$historyDir = Join-Path $stateDir 'history'
$repoRoot = Split-Path -Parent $PSScriptRoot
$protectedRoots = @(
  (Join-Path $homeDir '.trae-cn\memory'),
  (Join-Path $homeDir '.trae-cn\attachments'),
  (Join-Path $homeDir 'AppData\Local\Marguerite\.qa-tmp'),
  (Join-Path $repoRoot 'target')
)
foreach ($name in @('MARGUERITE_CARGO_TARGET_ROOT','CARGO_TARGET_DIR')) {
  $value = [Environment]::GetEnvironmentVariable($name)
  if ($value) { $protectedRoots += $value }
}
$evidenceExtensions = @('.db','.db-wal','.db-shm','.png','.jpg','.jpeg','.webp','.json','.jsonl','.ndjson','.log','.txt','.md','.pdf','.html')

function Test-Protected([string]$Path) {
  foreach ($root in $protectedRoots) {
    if ($Path.Equals($root,[StringComparison]::OrdinalIgnoreCase) -or $Path.StartsWith($root + '\',[StringComparison]::OrdinalIgnoreCase)) { return $true }
  }
  if ($Path -match '(^|\\)(\.git|node_modules|outputs)(\\|$)') { return $true }
  if ($Path -match '(^|\\)(\.qa-tmp|_audit\d*|_arch_audit|\.marguerite-audit)(\\|$)') { return $true }
  if ($Path -match '\.db(-wal|-shm)?$') { return $true }
  return $false
}

function Get-FilesSafe([string]$Root) {
  if (-not (Test-Path -LiteralPath $Root -PathType Container)) { return }
  $rootItem = Get-Item -LiteralPath $Root -Force
  if ($rootItem.Attributes -band [IO.FileAttributes]::ReparsePoint) { return }
  # PowerShell does not follow directory links by default; also exclude reparse files.
  Get-ChildItem -LiteralPath $Root -File -Recurse -Force -ErrorAction SilentlyContinue |
    Where-Object { -not ($_.Attributes -band [IO.FileAttributes]::ReparsePoint) }
}

function Get-TreeStat([string]$Path) {
  $files = @(Get-FilesSafe $Path)
  $bytes = ($files | Measure-Object Length -Sum).Sum
  if ($null -eq $bytes) { $bytes = 0 }
  $latest = [datetime]::MinValue
  foreach ($f in $files) { if ($f.LastWriteTime -gt $latest) { $latest = $f.LastWriteTime } }
  return [pscustomobject]@{path=$Path;bytes=[int64]$bytes;files=$files.Count;latest_write=$(if($latest -eq [datetime]::MinValue){$null}else{$latest.ToString('o')})}
}

$candidates = New-Object System.Collections.Generic.List[object]
function Add-Candidates([string]$Category,[string]$Root,[scriptblock]$Filter,[string]$Reason) {
  foreach ($f in @(Get-FilesSafe $Root)) {
    if ($f.LastWriteTime -ge $cutoff -or (Test-Protected $f.FullName)) { continue }
    if (& $Filter $f) {
      $candidates.Add([pscustomobject]@{category=$Category;path=$f.FullName;bytes=[int64]$f.Length;mtime=$f.LastWriteTime.ToString('o');reason=$Reason})
    }
  }
}

$tempRoots = @((Join-Path $homeDir 'AppData\Local\Temp'),'C:\Windows\Temp')
if ($env:TEMP) { $tempRoots += $env:TEMP }
$tempRoots = @($tempRoots | Select-Object -Unique)
foreach ($root in $tempRoots) {
  Add-Candidates 'expired_temp' $root {param($f) $f.Extension -notin @('.db','.db-wal','.db-shm')} "Temp file older than $KeepDays days; locked files are skipped."
}
$logRoots = @(
  (Join-Path $homeDir '.workbuddy\logs'),
  (Join-Path $homeDir 'AppData\Local\CodeBuddyExtension\Logs'),
  (Join-Path $homeDir 'AppData\Local\Marguerite'),
  (Join-Path $homeDir 'AppData\Roaming\Trae CN\ModularData\ai-agent\command-execution')
)
foreach ($root in $logRoots) {
  Add-Candidates 'old_logs' $root {param($f) $f.Extension -eq '.log'} "Text log older than $KeepDays days; databases and evidence directories are excluded."
}
$assistantRoot = Join-Path $homeDir '.trae-cn\assistant'
if (Test-Path -LiteralPath $assistantRoot) {
  $workRoots = @(Get-ChildItem -LiteralPath $assistantRoot -Directory -Recurse -Force -ErrorAction SilentlyContinue | Where-Object { $_.Name -eq 'work' -and -not ($_.Attributes -band [IO.FileAttributes]::ReparsePoint) })
  foreach ($work in $workRoots) {
    $taskRoot = $work.Parent.FullName
    $completed = (Test-Path -LiteralPath (Join-Path $taskRoot 'outputs') -PathType Container) -or (Test-Path -LiteralPath (Join-Path $taskRoot '.complete'))
    if (-not $completed) { continue }
    Add-Candidates 'completed_task_work' $work.FullName {param($f) $f.Extension.ToLowerInvariant() -notin $evidenceExtensions} "Intermediate file in completed task work older than $KeepDays days; outputs and evidence are retained."
  }
}

$groups = @($candidates | Group-Object category)
$deletedFiles = 0
$deletedBytes = [int64]0
$failed = 0
$freeBefore = (Get-PSDrive C).Free
foreach ($group in $groups) {
  $items = @($group.Group)
  $bytes = ($items | Measure-Object bytes -Sum).Sum
  [pscustomobject]@{Category=$group.Name;Mode=$(if($Apply){'APPLY'}else{'DRY-RUN'});Files=$items.Count;Bytes=[int64]$bytes;GB=[math]::Round($bytes/1GB,3)} | Format-List
  $items | Sort-Object bytes -Descending | Select-Object -First 20 -ExpandProperty path
  if ($Apply) {
    foreach ($item in $items) {
      try {
        Remove-Item -LiteralPath $item.path -Force -ErrorAction Stop
        $deletedFiles++
        $deletedBytes += $item.bytes
      } catch { $failed++; Write-Warning "LOCKED/FAILED $($item.path): $($_.Exception.Message)" }
    }
  }
}
if ($groups.Count -eq 0) { 'No eligible files. Protected and recent files are not candidates.' }
if ($Apply) {
  $freeAfter = (Get-PSDrive C).Free
  [pscustomobject]@{DeletedFiles=$deletedFiles;DeletedBytes=$deletedBytes;Failed=$failed;CFreeDeltaBytes=[int64]($freeAfter-$freeBefore)} | Format-List
  exit $(if($failed -gt 0){1}else{0})
}

$drive = Get-CimInstance Win32_LogicalDisk -Filter "DeviceID='C:'"
$watchPaths = @(
  (Join-Path $homeDir '.trae-cn\assistant'),
  (Join-Path $homeDir 'AppData\Local\Temp'),
  (Join-Path $homeDir 'AppData\Local\Marguerite'),
  (Join-Path $homeDir '.workbuddy'),
  (Join-Path $homeDir 'AppData\Roaming\Trae CN\ModularData\ai-agent'),
  (Join-Path $homeDir '.cargo\registry'),
  (Join-Path $homeDir 'AppData\Local\ms-playwright')
)
$directories = @($watchPaths | ForEach-Object { Get-TreeStat $_ })
$now = Get-Date
$current = [pscustomobject]@{
  timestamp=$now.ToString('o')
  c_free_bytes=[int64]$drive.FreeSpace
  directories=[pscustomobject]@{}
}
foreach ($dir in $directories) { $current.directories | Add-Member -NotePropertyName $dir.path -NotePropertyValue ([pscustomobject]@{bytes=$dir.bytes}) }
$history = @()
if ($Report) {
  New-Item -ItemType Directory -Force -Path $historyDir | Out-Null
  $snapshotName = 'snapshot-' + $now.ToString('yyyyMMdd-HHmmss') + "-$PID.json"
  $snapshotPath = Join-Path $historyDir $snapshotName
  [IO.File]::WriteAllText($snapshotPath,($current | ConvertTo-Json -Depth 6),(New-Object Text.UTF8Encoding($false)))
  $history = @(Get-ChildItem -LiteralPath $historyDir -Filter 'snapshot-*.json' -File | Where-Object { $_.LastWriteTime -ge $now.AddDays(-3) } | Sort-Object LastWriteTime | ForEach-Object { Get-Content -LiteralPath $_.FullName -Raw | ConvertFrom-Json })
  if ($history.Count -eq 0 -or $history[-1].timestamp -ne $current.timestamp) { $history += $current }
}
$reportCandidates = @($groups | ForEach-Object {
  $items = @($_.Group)
  $sum = ($items | Measure-Object bytes -Sum).Sum
  [pscustomobject]@{category=$_.Name;files=$items.Count;bytes=[int64]$sum;sample_paths=@($items | Sort-Object bytes -Descending | Select-Object -First 20 -ExpandProperty path);reason=$items[0].reason}
})
$reportObject = [pscustomobject]@{
  schema_version=1
  generated_at=$now.ToString('o')
  mode='dry-run-report'
  c_drive=[pscustomobject]@{total_bytes=[int64]$drive.Size;free_bytes=[int64]$drive.FreeSpace;free_gib=[math]::Round($drive.FreeSpace/1GB,3);free_percent=[math]::Round(100*$drive.FreeSpace/$drive.Size,3)}
  thresholds=[pscustomobject]@{minimum_free_bytes=[int64]30GB;warning_free_percent=15;maximum_growth_bytes_per_day=[int64]2GB;keep_days=$KeepDays}
  warning=($drive.FreeSpace -lt 30GB -or (100*$drive.FreeSpace/$drive.Size) -lt 15)
  candidates=$reportCandidates
  directories=$directories
  recent_snapshots=$history
}
if ($reportObject.warning) { Write-Warning 'C: is below 30 GiB or 15 percent free; review the listed dry-run candidates.' }
if ($Report) {
  New-Item -ItemType Directory -Force -Path $stateDir | Out-Null
  $json = $reportObject | ConvertTo-Json -Depth 8
  [IO.File]::WriteAllText($ReportPath,$json,(New-Object Text.UTF8Encoding($false)))
  $json
}
