<#
.SYNOPSIS
  Hard-gated wrapper around `cargo mutants` for this repo.

.DESCRIPTION
  Fixes three accidents that actually happened during the 2026-11-09 retention batch:
  1. Target volume ran out of space -> link failed with LNK1318 -> cargo-mutants recorded
     the mutant as "Unviable", so an infrastructure failure leaked into the mutation score.
     -> assert free space >= MinFreeGB before starting, otherwise BLOCKED (no hard run).
  2. A killed batch left `/* ~ changed by cargo-mutants ~ */` in the source tree, which
     broke the next baseline build. -> scan before AND after the batch, abort if any hit.
  3. "Unviable" became a catch-all. -> after the batch, every Unviable must carry a rustc
     `error[E....]` diagnostic in its own log; otherwise it is flagged INFRA_FAILURE and
     the script exits non-zero.
  4. --in-place rewrites the source file in the working tree, so the tree is NOT in a
     deterministic state while the batch runs. Run it only in a dedicated worktree that
     nothing else is building: --in-place is forbidden on a shared/primary checkout, use
     --copy there instead. CARGO_TARGET_DIR alone is NOT enough: it isolates build
     artifacts only, not the source mutation.

  Usage:
    .\scripts\mutation\run_cargo_mutants.ps1 -File core/src/memory/short_term.rs `
        -Filter 'short_term\.rs:(7[5-9][0-9]|...):' -TestArg 'short_term::tests'

  Exit codes: 0 finished (all four states explained); 2 not enough free space, not started;
              3 residue found, not started / left after run; 5 an Unviable without type evidence.

  NOTE: keep this file ASCII-only. Windows PowerShell 5.1 reads BOM-less files as the ANSI
  code page, so non-ASCII text inside string literals can swallow quotes and break parsing.
#>
param(
    [Parameter(Mandatory = $true)][string]$File,
    [Parameter(Mandatory = $true)][string]$Filter,
    [string]$TestArg = '',
    [int]$MinFreeGB = 30,
    [string]$TargetDir = $env:CARGO_TARGET_DIR,
    [string]$RepoRoot = (Split-Path -Parent (Split-Path -Parent $PSScriptRoot))
)

$ErrorActionPreference = 'Stop'

function Get-Residue {
    $hits = Get-ChildItem -Path (Join-Path $RepoRoot 'core/src') -Recurse -Filter *.rs |
        Select-String -Pattern '~ changed by cargo-mutants ~'
    return @($hits)
}

function Assert-ResidueClean([string]$Stage) {
    $hits = Get-Residue
    if ($hits.Count -gt 0) {
        Write-Host "[ABORT:$Stage] cargo-mutants residue in source, restore from HEAD first:" -ForegroundColor Red
        $hits | ForEach-Object { Write-Host ("  {0}:{1}" -f $_.Path, $_.LineNumber) }
        exit 3
    }
    Write-Host "[PASS:$Stage] residue check: 0 hit(s)"
}

# --- Gate 1: free disk space ---
if (-not $TargetDir) { throw 'CARGO_TARGET_DIR is not set and -TargetDir was not given' }
$volume = [System.IO.Path]::GetPathRoot($TargetDir)
$driveName = $volume.Substring(0, 1)
$freeGB = [math]::Round((Get-PSDrive -Name $driveName).Free / 1GB, 2)
Write-Host ("[DISK] target={0} volume={1} free={2} GB threshold={3} GB" -f $TargetDir, $volume, $freeGB, $MinFreeGB)
if ($freeGB -lt $MinFreeGB) {
    Write-Host ("[BLOCKED] free {0} GB < {1} GB; not starting. Free space or switch volume." -f $freeGB, $MinFreeGB) -ForegroundColor Yellow
    exit 2
}
Write-Host '[PASS:Disk] enough free space'

# --- Gate 2: residue before the run ---
Assert-ResidueClean 'PreRun'

# --- Run ---
$mutantsArgs = @(
    'mutants', '--in-place', '--file', $File, '-F', $Filter,
    '-p', 'marguerite-core', '--test-package', 'marguerite-core',
    '-C', '--lib', '-t', '300', '--baseline', 'run'
)
if ($TestArg) { $mutantsArgs += @('--cargo-test-arg', $TestArg) }
Write-Host ("[RUN] cargo " + ($mutantsArgs -join ' '))
Push-Location $RepoRoot
try { & cargo @mutantsArgs *> (Join-Path $RepoRoot 'mutants-batch.log') }
finally { Pop-Location }
$exit = $LASTEXITCODE
Write-Host "[RUN] cargo-mutants exit=$exit (non-zero only means some mutants survived/timed out)"

# --- Gate 3: residue after the run ---
Assert-ResidueClean 'PostRun'

# --- Gate 4: Unviable must carry compiler evidence ---
$outcomesPath = Join-Path $RepoRoot 'mutants.out/outcomes.json'
if (-not (Test-Path $outcomesPath)) { throw "missing $outcomesPath, the batch produced no result" }
$outcomes = (Get-Content $outcomesPath -Raw | ConvertFrom-Json).outcomes
$stem = ($File -replace '^[\\/]+', '') -replace '[\\/]', '__'
$infra = @()
$documented = 0
foreach ($o in $outcomes) {
    if ($o.summary -ne 'Unviable') { continue }
    $line = $o.scenario.Mutant.span.start.line
    $col = $o.scenario.Mutant.span.start.column
    $pattern = '{0}_line_{1}_col_{2}*.log' -f $stem, $line, $col
    $logs = Get-ChildItem -Path (Join-Path $RepoRoot 'mutants.out/log') -Filter $pattern -ErrorAction SilentlyContinue
    $hasTypeError = $false
    foreach ($l in $logs) {
        if ((Get-Content $l.FullName -Raw) -match 'error\[E\d{4}\]') { $hasTypeError = $true; break }
    }
    if ($hasTypeError) {
        $documented++
        Write-Host ("[PASS:Unviable] {0}:{1} has rustc type error evidence" -f $line, $col)
    }
    else {
        $infra += ("{0}:{1} no error[E....] found" -f $line, $col)
    }
}

$counts = @{}
foreach ($o in $outcomes) { $counts[$o.summary] = 1 + [int]$counts[$o.summary] }
$killed = [int]$counts['CaughtMutant']; $survived = [int]$counts['MissedMutant']
$timeout = [int]$counts['Timeout']; $unviable = [int]$counts['Unviable']
$denom = $killed + $survived
$score = if ($denom -gt 0) { [math]::Round($killed / $denom, 4) } else { 'n/a' }
Write-Host ("[SUMMARY] KILLED={0} SURVIVED={1} TIMEOUT={2} UNVIABLE={3}(typed {4}) score={5} (denominator=KILLED+SURVIVED, excludes UNVIABLE/TIMEOUT)" -f $killed, $survived, $timeout, $unviable, $documented, $score)

if ($infra.Count -gt 0) {
    Write-Host '[FAIL:Infra] these Unviable have no compiler evidence; they must be rerun:' -ForegroundColor Red
    $infra | ForEach-Object { Write-Host "  $_" }
    exit 5
}
Write-Host '[PASS] every Unviable carries rustc type-error evidence'
exit 0
