#requires -Version 5
# Purpose:
#   End-to-end check of the upgrade_backup retention policy (prune_backups).
#   It fabricates 15 backup directories (14 complete manifests + 1 orphan fragment,
#   one of them older than 30 days), runs the real marguerite-core binary so the
#   guard executes its normal startup preflight, then asserts:
#     - 4 complete backups + 1 orphan are removed
#     - 10 complete backups are kept
#     - the newest 3 fixture backups still exist
#     - freed_bytes equals the sum of the removed directories
#     - retention.log lists all planned removals
#
#   Fixtures live in %TEMP% and are deleted on exit unless -KeepFixture is passed,
#   so nothing temporary is left inside the source tree.
#
# NOTE: this is a MANUAL probe, not a verify.sh gate. It is deliberately named
# `probe-*` because `check-gate-coverage.py` treats every `check-*` script as a
# gate candidate and flags unreferenced ones as orphans, which blocked stage A
# and prevented all real tests from running. It stays out of the gate on purpose:
# it needs a locally built core binary and an installed app, so a clean clone
# or CI cannot produce evidence for it.
#
# Usage (do not run until the tree compiles again):
#   powershell -ExecutionPolicy Bypass -File scripts\probe-upgrade-retention.ps1
#   powershell ... -CoreExe E:\cargo-target\debug\marguerite-core.exe -KeepFixture
#
param(
    [string]$CoreExe = 'E:\cargo-target\debug\marguerite-core.exe',
    [switch]$KeepFixture
)

$ErrorActionPreference = 'Stop'

if (-not (Test-Path -LiteralPath $CoreExe)) {
    Write-Host "FAIL core-exe-missing: $CoreExe"
    exit 2
}

$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$root = Join-Path $env:TEMP ("marguerite-retention-check-{0}-{1}" -f $PID, $stamp)
$configDir = Join-Path $root 'config'
$dataDir = Join-Path $root 'data'
$pythonDir = Join-Path $root 'python'
$backupRoot = Join-Path $root 'backups'
$logPath = Join-Path $root 'core-stderr.log'

New-Item -ItemType Directory -Path $configDir, $dataDir, $pythonDir, $backupRoot -Force | Out-Null

function New-FixtureBackup {
    param(
        [string]$Name,
        [long]$CreatedMs,
        [int]$PayloadBytes,
        [bool]$WithManifest
    )
    $dir = Join-Path $backupRoot $Name
    New-Item -ItemType Directory -Path $dir -Force | Out-Null
    $payload = New-Object byte[] $PayloadBytes
    [System.IO.File]::WriteAllBytes((Join-Path $dir 'payload.bin'), $payload)
    if ($WithManifest) {
        $manifest = [ordered]@{
            version      = 2
            created_at_ms = $CreatedMs
            files        = @()
        } | ConvertTo-Json -Depth 4
        [System.IO.File]::WriteAllText((Join-Path $dir 'manifest.json'), $manifest)
    }
    return $dir
}

$nowMs = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
$dayMs = [long](24 * 60 * 60 * 1000)
$payloadBytes = 1MB

# 14 complete backups: index 0 is the newest, index 13 is older than 30 days.
$completeDirs = @()
for ($i = 0; $i -lt 14; $i++) {
    $created = if ($i -eq 13) { $nowMs - (40 * $dayMs) } else { $nowMs - (($i + 1) * 3600000) }
    $name = "upgrade-fixture-{0:D2}-{1}" -f $i, (1000 + $i)
    $completeDirs += New-FixtureBackup -Name $name -CreatedMs $created -PayloadBytes $payloadBytes -WithManifest $true
}

# 1 orphan fragment: no manifest.json, mtime older than 24h.
$orphanDir = New-FixtureBackup -Name 'upgrade-orphan-9999' -CreatedMs 0 -PayloadBytes $payloadBytes -WithManifest $false
(Get-Item -LiteralPath $orphanDir).LastWriteTime = (Get-Date).AddDays(-2)

function Get-DirBytes {
    param([string]$Path)
    $sum = (Get-ChildItem -LiteralPath $Path -Recurse -File | Measure-Object -Property Length -Sum).Sum
    if ($null -eq $sum) { return [long]0 }
    return [long]$sum
}

$expectedRemoved = @($completeDirs[10], $completeDirs[11], $completeDirs[12], $completeDirs[13], $orphanDir)
$expectedFreed = [long]0
foreach ($dir in $expectedRemoved) { $expectedFreed += Get-DirBytes -Path $dir }

$saved = @{
    MARGUERITE_CONFIG_DIR           = $env:MARGUERITE_CONFIG_DIR
    MARGUERITE_DATA_DIR             = $env:MARGUERITE_DATA_DIR
    OPENSQUILLA_STATE_DIR           = $env:OPENSQUILLA_STATE_DIR
    MARGUERITE_UPGRADE_BACKUP_ROOT  = $env:MARGUERITE_UPGRADE_BACKUP_ROOT
}

$failures = @()
try {
    $env:MARGUERITE_CONFIG_DIR = $configDir
    $env:MARGUERITE_DATA_DIR = $dataDir
    $env:OPENSQUILLA_STATE_DIR = $pythonDir
    $env:MARGUERITE_UPGRADE_BACKUP_ROOT = $backupRoot

    & $CoreExe capabilities list *> $logPath
    $exit = $LASTEXITCODE
    if ($exit -ne 0) { $failures += "preflight-exit=$exit" }

    $text = Get-Content -LiteralPath $logPath -Raw
    $match = [regex]::Match($text, 'retention kept=(\d+) removed=(\d+) failed=(\d+) orphans=(\d+) freed_bytes=(\d+)')
    if (-not $match.Success) {
        $failures += 'retention-line-missing'
    } else {
        $kept = [int]$match.Groups[1].Value
        $removed = [int]$match.Groups[2].Value
        $failed = [int]$match.Groups[3].Value
        $orphans = [int]$match.Groups[4].Value
        $freed = [long]$match.Groups[5].Value

        if ($kept -ne 10) { $failures += "kept=$kept (expected 10)" }
        if ($removed -ne 4) { $failures += "removed=$removed (expected 4)" }
        if ($orphans -ne 1) { $failures += "orphans=$orphans (expected 1)" }
        if ($failed -ne 0) { $failures += "failed=$failed (expected 0)" }
        if ($freed -ne $expectedFreed) { $failures += "freed=$freed (expected $expectedFreed)" }
    }

    foreach ($dir in $expectedRemoved) {
        if (Test-Path -LiteralPath $dir) { $failures += "not-removed: $([System.IO.Path]::GetFileName($dir))" }
    }
    for ($i = 0; $i -lt 3; $i++) {
        if (-not (Test-Path -LiteralPath $completeDirs[$i])) {
            $failures += "newest-kept-missing: $([System.IO.Path]::GetFileName($completeDirs[$i]))"
        }
    }

    $retentionLog = Join-Path $backupRoot 'retention.log'
    if (-not (Test-Path -LiteralPath $retentionLog)) {
        $failures += 'retention-log-missing'
    } else {
        $removeLines = (Select-String -LiteralPath $retentionLog -Pattern '^remove path=' -AllMatches).Count
        if ($removeLines -ne 5) { $failures += "retention-log-lines=$removeLines (expected 5)" }
    }
} finally {
    foreach ($key in $saved.Keys) {
        if ($null -eq $saved[$key]) {
            Remove-Item -Path "Env:$key" -ErrorAction SilentlyContinue
        } else {
            Set-Item -Path "Env:$key" -Value $saved[$key]
        }
    }
    if (-not $KeepFixture) {
        Remove-Item -LiteralPath $root -Recurse -Force -ErrorAction SilentlyContinue
    } else {
        Write-Host "fixture-kept: $root"
    }
}

if ($failures.Count -gt 0) {
    Write-Host ("FAIL retention-check: " + ($failures -join '; '))
    exit 1
}
Write-Host 'PASS retention-check: kept=10 removed=4 orphans=1 failed=0 newest3=intact log=5'
exit 0
