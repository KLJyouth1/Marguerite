#Requires -Version 5.1
<#
Single entry point for channel packaging (public / internal).

What it does:
  1. reads the canonical version from core/Cargo.toml (single source of truth)
  2. builds a Tauri --config overlay (never rewrites gui/src-tauri/tauri.conf.json)
  3. stamps the prerelease version into gui/src-tauri/Cargo.toml for internal builds
     and ALWAYS restores it afterwards (try/finally)
  4. calls scripts/package_full.cmd
  5. renames installers, writes SHA256SUMS.txt, latest.json and build-manifest.json

Usage:
  scripts\package_channel.cmd public
  scripts\package_channel.cmd internal 3
  scripts\package_channel.cmd internal 3 -ReleaseRepo owner/repo -Notes "..."

Environment:
  MARGUERITE_RELEASE_REPO             owner/repo of the channel release repository
  TAURI_SIGNING_PRIVATE_KEY           updater signing key content (or use _PATH)
  TAURI_SIGNING_PRIVATE_KEY_PATH      path to the updater private key file
  TAURI_SIGNING_PRIVATE_KEY_PASSWORD  optional key password
  MARGUERITE_WINDOWS_CERT_THUMBPRINT  Authenticode cert thumbprint (optional)

Updater key lookup order (first hit wins):
  1. -SigningKey <path>
  2. TAURI_SIGNING_PRIVATE_KEY_PATH
  3. TAURI_SIGNING_PRIVATE_KEY (inline content)
  4. %USERPROFILE%\.marguerite\keys\marguerite-updater.key (outside the repo)

Channel defaults:
  public   -> KLJyouth1/Marguerite-Releases
  internal -> KLJyouth1/Marguerite-Insider (override with -ReleaseRepo / env)

This script is ASCII-only on purpose: Windows PowerShell 5.1 reads BOM-less
.ps1 files as ANSI (cp936), which would garble non-ASCII output.
#>
[CmdletBinding()]
param(
    [Parameter(Position = 0)]
    [ValidateSet('public', 'internal')]
    [string]$Channel = 'public',

    [Parameter(Position = 1)]
    [string]$BuildNumber = '',

    [string]$ReleaseRepo = '',

    [string]$Notes = '',

    # Updater private key file. Reserved for a future shared signing setup; when
    # omitted the script falls back to the env vars and the per-user key path.
    [string]$SigningKey = '',

    # Authenticode certificate thumbprint. Reserved so the same pipeline can
    # produce signed installers once a certificate exists.
    [string]$CertThumbprint = '',

    [switch]$SkipUpdater,

    # Write the overlay and report signing probes, then stop before stamping/building.
    [switch]$PlanOnly,

    # Path to artifacts/verify-stamp.json. Defaults to the repo copy; the stamp is
    # recorded verbatim in build-manifest.json under "gate".
    [string]$GateStamp = '',

    # Path to the verify.sh run log referenced by build-manifest.json "gate.evidence.log".
    [string]$GateLog = '',

    # Exit code of that verify.sh run. -1 means "not supplied".
    [int]$GateExitCode = -1,

    # Skip the MSI target when the WiX toolchain is unavailable. NSIS is always built.
    [switch]$NoMsi
)

$ErrorActionPreference = 'Stop'

function Write-Step([string]$Message) {
    Write-Host "[package] $Message"
}

function Write-Warn([string]$Message) {
    Write-Host "[package][WARN] $Message" -ForegroundColor Yellow
}

function Get-Sha256([string]$Path) {
    return (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant()
}

function Write-Json([string]$Path, $Object) {
    $json = $Object | ConvertTo-Json -Depth 20
    $utf8 = New-Object System.Text.UTF8Encoding($false)
    [System.IO.File]::WriteAllText($Path, $json + "`n", $utf8)
}

$scriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$repo = Split-Path -Parent $scriptDir

# ---- 0. verification gate stamp -------------------------------------------
# build-manifest.json must state, in machine-readable form, which verify.sh run
# backed this package. The stamp is the only trustworthy source: an exit code
# alone does not say which mode ran (a --fast 0 looks identical to an --all 0).
# Rules encoded here:
#   * "green" requires a non-empty check list AND zero fail/skip/not_run entries;
#     a missing or unreadable stamp can never be reported as green.
#   * [SKIP] is never counted as a pass (AGENTS.md section 8).
$gateStatus = 'red'
$gateMode = $null
$gateMeasuredAt = $null
$gateChecksTotal = 0
$gatePassed = @()
$gateFailed = @()
$gateSkipped = @()
$gateNotRun = @()
$gateNote = $null

$stampPath = if (-not [string]::IsNullOrWhiteSpace($GateStamp)) {
    $GateStamp
} else {
    Join-Path $repo 'artifacts\verify-stamp.json'
}

if (-not (Test-Path -LiteralPath $stampPath)) {
    $gateNote = "verify stamp not found: $stampPath"
    Write-Warn $gateNote
} else {
    try {
        $stamp = Get-Content -LiteralPath $stampPath -Raw | ConvertFrom-Json
        $gateMode = if ($stamp.mode) { [string]$stamp.mode } else { $null }
        $gateMeasuredAt = if ($stamp.finished) { [string]$stamp.finished } else { $null }
        $checks = @($stamp.checks)
        $gateChecksTotal = $checks.Count
        foreach ($check in $checks) {
            $id = [string]$check.id
            switch ([string]$check.status) {
                'pass'    { $gatePassed += $id }
                'fail'    { $gateFailed += $id }
                'skip'    { $gateSkipped += $id }
                'not_run' { $gateNotRun += $id }
                default   { $gateNotRun += ("{0} (unknown status '{1}')" -f $id, $check.status) }
            }
        }
        if ($gateChecksTotal -gt 0 -and $gateFailed.Count -eq 0 -and
            $gateSkipped.Count -eq 0 -and $gateNotRun.Count -eq 0) {
            $gateStatus = 'green'
        }
        Write-Step ("gate: mode={0} checks={1} pass={2} fail={3} skip={4} not_run={5} -> {6}" -f `
            $gateMode, $gateChecksTotal, $gatePassed.Count, $gateFailed.Count, `
            $gateSkipped.Count, $gateNotRun.Count, $gateStatus)
        if ($gateStatus -ne 'green') {
            Write-Warn "gate is NOT green; the manifest will record the red state verbatim."
        }
    } catch {
        $gateNote = "cannot parse verify stamp $stampPath : $($_.Exception.Message)"
        Write-Warn $gateNote
    }
}

if ($GateExitCode -ge 0 -and $gateStatus -eq 'green' -and $GateExitCode -ne 0) {
    $gateNote = "gate stamp looks green but the supplied verify exit code is $GateExitCode"
    $gateStatus = 'red'
    Write-Warn $gateNote
}

$gate = [ordered]@{
    status       = $gateStatus
    mode         = $gateMode
    measuredAt   = $gateMeasuredAt
    stamp        = $stampPath
    checksTotal  = $gateChecksTotal
    checksPassed = $gatePassed.Count
    checksFailed = @($gateFailed)
    checksSkipped = @($gateSkipped)
    notRun       = @($gateNotRun)
    evidence     = [ordered]@{
        log      = $(if ([string]::IsNullOrWhiteSpace($GateLog)) { $null } else { $GateLog })
        exitCode = $(if ($GateExitCode -ge 0) { $GateExitCode } else { $null })
    }
    note         = $gateNote
}

# ---- 1. versions -----------------------------------------------------------
$coreToml = Join-Path $repo 'core\Cargo.toml'
$coreText = Get-Content -LiteralPath $coreToml -Raw
$versionMatch = [regex]::Match($coreText, '(?m)^version\s*=\s*"([^"]+)"')
if (-not $versionMatch.Success) {
    throw "cannot read canonical version from $coreToml"
}
$canonical = $versionMatch.Groups[1].Value
if ($canonical -notmatch '^\d+\.\d+\.\d+$') {
    throw "canonical version '$canonical' is not a 3-part semver; the version gate expects X.Y.Z"
}

if ($Channel -eq 'internal') {
    if ($BuildNumber -notmatch '^\d+$') {
        throw "internal channel requires a numeric build number, e.g. 'package_channel.cmd internal 3'"
    }
    $version = "$canonical-beta.$BuildNumber"
} else {
    if ($BuildNumber -ne '') {
        Write-Warn "public channel ignores build number '$BuildNumber'"
    }
    $version = $canonical
}

# ---- 2. git state ----------------------------------------------------------
$commit = ''
try { $commit = (& git -C $repo rev-parse --short HEAD 2>$null) } catch { $commit = '' }
if ([string]::IsNullOrWhiteSpace($commit)) { $commit = 'unknown' }
$dirty = $false
try { $dirty = [bool]((& git -C $repo status --porcelain 2>$null) -join '') } catch { $dirty = $false }

$committedConf = Get-Content -LiteralPath (Join-Path $repo 'gui\src-tauri\tauri.conf.json') -Raw | ConvertFrom-Json

# ---- 3. signing probes -----------------------------------------------------
# Updater key: content in TAURI_SIGNING_PRIVATE_KEY, else a key file. A private
# key is never stored inside the repository; the default lives under the user
# profile so a local build works without exporting anything.
$keyPath = ''
$updaterKey = $false
if (-not [string]::IsNullOrWhiteSpace($SigningKey)) {
    if (-not (Test-Path -LiteralPath $SigningKey)) {
        throw "SigningKey not found: $SigningKey"
    }
    $keyPath = (Resolve-Path -LiteralPath $SigningKey).Path
    $updaterKey = $true
} elseif (-not [string]::IsNullOrWhiteSpace($env:TAURI_SIGNING_PRIVATE_KEY_PATH)) {
    if (-not (Test-Path -LiteralPath $env:TAURI_SIGNING_PRIVATE_KEY_PATH)) {
        throw "TAURI_SIGNING_PRIVATE_KEY_PATH does not exist: $($env:TAURI_SIGNING_PRIVATE_KEY_PATH)"
    }
    $keyPath = (Resolve-Path -LiteralPath $env:TAURI_SIGNING_PRIVATE_KEY_PATH).Path
    $updaterKey = $true
} elseif (-not [string]::IsNullOrWhiteSpace($env:TAURI_SIGNING_PRIVATE_KEY)) {
    $updaterKey = $true
} else {
    $defaultKey = Join-Path $env:USERPROFILE '.marguerite\keys\marguerite-updater.key'
    if (Test-Path -LiteralPath $defaultKey) {
        $keyPath = (Resolve-Path -LiteralPath $defaultKey).Path
        $updaterKey = $true
    }
}
if ($updaterKey -and
    -not [string]::IsNullOrWhiteSpace($keyPath) -and
    [string]::IsNullOrWhiteSpace($env:TAURI_SIGNING_PRIVATE_KEY)) {
    # Child cargo process inherits this; Tauri accepts a path here.
    $env:TAURI_SIGNING_PRIVATE_KEY_PATH = $keyPath
}

# The pubkey embedded in tauri.conf.json must be the pair of the signing key,
# otherwise every updater artifact is unverifiable by installed clients.
if ($updaterKey -and -not [string]::IsNullOrWhiteSpace($keyPath)) {
    $pubPath = "$keyPath.pub"
    if (Test-Path -LiteralPath $pubPath) {
        $expectedPub = (Get-Content -LiteralPath $pubPath -Raw).Trim()
        $configuredPub = [string]$committedConf.plugins.updater.pubkey
        if ($expectedPub -ne $configuredPub.Trim()) {
            throw "updater pubkey mismatch: tauri.conf.json does not match $pubPath; update the pubkey before packaging"
        }
        Write-Step "updater pubkey matches $pubPath"
    } else {
        Write-Warn "no public key next to $keyPath; cannot verify the embedded pubkey."
    }
}

$certThumbprint = if (-not [string]::IsNullOrWhiteSpace($CertThumbprint)) {
    $CertThumbprint
} else {
    $env:MARGUERITE_WINDOWS_CERT_THUMBPRINT
}
$codeSigned = -not [string]::IsNullOrWhiteSpace($certThumbprint)

if ($SkipUpdater) {
    Write-Warn "SkipUpdater set: no updater artifacts (.sig) and no latest.json for this build."
} elseif (-not $updaterKey) {
    Write-Warn "no updater signing key found (no -SigningKey, no TAURI_SIGNING_PRIVATE_KEY, no default key file)."
    Write-Warn "  impact: updater artifacts (.sig) cannot be generated; createUpdaterArtifacts is disabled in the overlay."
    Write-Warn "  impact: latest.json will NOT be written, so in-app auto-update stays unavailable for this build."
} else {
    Write-Step "updater signing key detected ($(if ($keyPath) { $keyPath } else { 'inline env content' })): .sig + latest.json will be produced."
}

if (-not $codeSigned) {
    Write-Warn "no Authenticode certificate (MARGUERITE_WINDOWS_CERT_THUMBPRINT or -CertThumbprint)."
    Write-Warn "  impact: installers are UNSIGNED (-unsigned suffix), Windows SmartScreen will warn users."
} else {
    Write-Step "Authenticode thumbprint detected: installers will be signed."
}

# ---- 4. release repo / overlay --------------------------------------------
if ([string]::IsNullOrWhiteSpace($ReleaseRepo)) {
    $ReleaseRepo = $env:MARGUERITE_RELEASE_REPO
}
if ([string]::IsNullOrWhiteSpace($ReleaseRepo)) {
    if ($Channel -eq 'public') {
        $ReleaseRepo = 'KLJyouth1/Marguerite-Releases'
    } else {
        # Fail closed: an internal build must never fall back to the public
        # repository, otherwise a beta would overwrite the public latest.json.
        $ReleaseRepo = 'KLJyouth1/Marguerite-Insider'
    }
}
if ($ReleaseRepo -notmatch '^[^/\s]+/[^/\s]+$') {
    throw "release repo must look like owner/repo, got '$ReleaseRepo'"
}
if ($Channel -eq 'internal' -and $ReleaseRepo -eq 'KLJyouth1/Marguerite-Releases') {
    throw "internal channel must not publish to the public repository ($ReleaseRepo); pass a dedicated repo"
}

$webuiIndex = Join-Path $repo 'webui\dist\index.html'
if (-not (Test-Path -LiteralPath $webuiIndex)) {
    throw "webui/dist is missing; build it first: cd webui; npm run build"
}

$productName = if ($Channel -eq 'internal') { 'Marguerite Internal' } else { [string]$committedConf.productName }
$identifier = if ($Channel -eq 'internal') { 'com.marguerite.workbench.internal' } else { [string]$committedConf.identifier }

$outDir = Join-Path $repo ("artifacts\package\{0}" -f $Channel)
New-Item -ItemType Directory -Force -Path $outDir | Out-Null

$updaterEndpoint = "https://github.com/$ReleaseRepo/releases/latest/download/latest.json"
$resourceList = @(
    'webui/dist', 'skills', 'resources',
    'resources/modes', 'resources/pyengine', 'resources/btpanel-mcp',
    'resources/docs', 'resources/scripts', 'scripts/packs'
)

$bundleTargets = if ($NoMsi) { @('nsis') } else { @('msi', 'nsis') }
$overlay = [ordered]@{
    version = $version
    bundle  = [ordered]@{
        targets                = $bundleTargets
        resources              = $resourceList
        createUpdaterArtifacts = ($updaterKey -and -not $SkipUpdater)
    }
    plugins = [ordered]@{
        updater = [ordered]@{
            endpoints = @($updaterEndpoint)
        }
    }
}
if ($Channel -eq 'internal') {
    $overlay['productName'] = $productName
    $overlay['identifier'] = $identifier
}
if ($codeSigned) {
    $overlay['bundle']['windows'] = [ordered]@{
        certificateThumbprint = $certThumbprint
        timestampUrl          = 'http://timestamp.digicert.com'
    }
}

$overlayPath = Join-Path $outDir ("overlay-{0}.json" -f $version)
Write-Json $overlayPath $overlay
Write-Step "overlay written: $overlayPath"
Write-Step "channel=$Channel canonical=$canonical version=$version commit=$commit dirty=$dirty"

if ($PlanOnly) {
    Write-Step "PlanOnly: overlay and signing probes complete; no stamp, no build."
    exit 0
}

# ---- 5. stamp / build / restore -------------------------------------------
$guiCargo = Join-Path $repo 'gui\src-tauri\Cargo.toml'
$backupPath = Join-Path $env:TEMP ("marguerite-gui-cargo-{0}.bak" -f [guid]::NewGuid().ToString('N'))
$stamped = $false
$buildExit = 1

$env:MARGUERITE_TAURI_CONFIG = $overlayPath
$env:MARGUERITE_CHANNEL = $Channel
if ($NoMsi) { $env:MARGUERITE_NO_MSI = '1' } else { Remove-Item Env:\MARGUERITE_NO_MSI -ErrorAction SilentlyContinue }

try {
    if ($Channel -eq 'internal') {
        Copy-Item -LiteralPath $guiCargo -Destination $backupPath -Force
        $guiText = Get-Content -LiteralPath $guiCargo -Raw
        $regex = [regex]'(?m)^version\s*=\s*"[^"]+"'
        if (-not $regex.IsMatch($guiText)) {
            throw "cannot find package version in $guiCargo"
        }
        $stampedText = $regex.Replace($guiText, ('version = "' + $version + '"'), 1)
        $utf8 = New-Object System.Text.UTF8Encoding($false)
        [System.IO.File]::WriteAllText($guiCargo, $stampedText, $utf8)
        $stamped = $true
        Write-Step "stamped $guiCargo -> $version (will be restored)"
    }

    Push-Location $repo
    try {
        Write-Step "calling scripts\package_full.cmd $Channel"
        & (Join-Path $scriptDir 'package_full.cmd') $Channel
        $buildExit = $LASTEXITCODE
    } finally {
        Pop-Location
    }
} finally {
    if ($stamped -and (Test-Path -LiteralPath $backupPath)) {
        Copy-Item -LiteralPath $backupPath -Destination $guiCargo -Force
        Remove-Item -LiteralPath $backupPath -Force
        Write-Step "restored $guiCargo (canonical version)"
    }
    Remove-Item Env:MARGUERITE_TAURI_CONFIG -ErrorAction SilentlyContinue
}

$builtAt = (Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssZ')
if ([string]::IsNullOrWhiteSpace($Notes)) {
    $notesText = "Marguerite $Channel $version"
    if (-not $codeSigned) {
        $notesText += ". UNSIGNED build: Windows SmartScreen will warn; choose 'More info' then 'Run anyway'."
    }
} else {
    $notesText = $Notes
}

function Write-FailureManifest([string]$Message) {
    $failure = [ordered]@{
        status            = 'failed'
        channel           = $Channel
        canonicalVersion  = $canonical
        version           = $version
        versionStamped    = $stamped
        gitCommit         = $commit
        gitDirty          = $dirty
        builtAt           = $builtAt
        error             = $Message
        build             = [ordered]@{ status = 'failed' }
        gate              = $gate
        updaterKeyPresent = $updaterKey
        updaterKeyPath    = $keyPath
        authenticodeSigned = $codeSigned
    }
    Write-Json (Join-Path $outDir 'build-manifest.json') $failure
}

if ($buildExit -ne 0) {
    Write-FailureManifest ("package_full.cmd failed with exit code $buildExit")
    Write-Host "[package][ERROR] build failed (exit $buildExit); see log above." -ForegroundColor Red
    exit $buildExit
}

# ---- 6. collect, rename, hash --------------------------------------------
$root = 'D:\cargo-target'
if ($env:MARGUERITE_CARGO_TARGET_ROOT) { $root = $env:MARGUERITE_CARGO_TARGET_ROOT }
$targetDir = Join-Path $root ("marguerite-full-package-{0}" -f $Channel)
if ($env:MARGUERITE_FULL_TARGET -and -not $env:CARGO_TARGET_DIR) {
    $targetDir = "$($env:MARGUERITE_FULL_TARGET)-$Channel"
}
if ($env:CARGO_TARGET_DIR) { $targetDir = $env:CARGO_TARGET_DIR }

$msiDir = Join-Path $targetDir 'release\bundle\msi'
$nsisDir = Join-Path $targetDir 'release\bundle\nsis'
$msi = @(Get-ChildItem -LiteralPath $msiDir -Filter *.msi -File -Recurse -ErrorAction SilentlyContinue)
$exe = @(Get-ChildItem -LiteralPath $nsisDir -Filter *.exe -File -Recurse -ErrorAction SilentlyContinue)
$msiPresent = $msi.Count -gt 0
# NSIS is the updater carrier: without it the package cannot auto-update at all,
# so a missing .exe is always fatal. MSI is a convenience installer; when the WiX
# toolchain cannot be downloaded it is skipped and recorded as such in the manifest.
if ($exe.Count -eq 0) {
    Write-FailureManifest "NSIS installer not found under $nsisDir"
    Write-Host "[package][ERROR] expected NSIS installer is missing." -ForegroundColor Red
    exit 1
}
if (-not $msiPresent) {
    Write-Warn "no MSI under $msiDir (WiX toolchain unavailable or -NoMsi): this build ships NSIS only."
}

$prefix = if ($Channel -eq 'internal') { 'Marguerite-Internal' } else { 'Marguerite' }
$unsignedSuffix = if ($codeSigned) { '' } else { '-unsigned' }
$finalMsiName = "${prefix}_${version}_x64_en-US${unsignedSuffix}.msi"
$finalExeName = "${prefix}_${version}_x64-setup${unsignedSuffix}.exe"
$finalMsi = Join-Path $outDir $finalMsiName
$finalExe = Join-Path $outDir $finalExeName

if ($msiPresent) {
    Move-Item -LiteralPath $msi[0].FullName -Destination $finalMsi -Force
}
Move-Item -LiteralPath $exe[0].FullName -Destination $finalExe -Force

$exeSig = "$($exe[0].FullName).sig"
if ($msiPresent) {
    $msiSig = "$($msi[0].FullName).sig"
    if (Test-Path -LiteralPath $msiSig) { Move-Item -LiteralPath $msiSig -Destination ($finalMsi + '.sig') -Force }
}
if (Test-Path -LiteralPath $exeSig) { Move-Item -LiteralPath $exeSig -Destination ($finalExe + '.sig') -Force }

$names = @()
if ($msiPresent) { $names += $finalMsiName }
$names += $finalExeName
foreach ($candidate in @($finalMsiName + '.sig', $finalExeName + '.sig')) {
    if (Test-Path -LiteralPath (Join-Path $outDir $candidate)) { $names += $candidate }
}

$sums = foreach ($name in $names) {
    $full = Join-Path $outDir $name
    "{0}  {1}" -f (Get-Sha256 $full), $name
}
$sumsPath = Join-Path $outDir 'SHA256SUMS.txt'
$utf8 = New-Object System.Text.UTF8Encoding($false)
[System.IO.File]::WriteAllText($sumsPath, (($sums -join "`n") + "`n"), $utf8)

# ---- 7. latest.json -------------------------------------------------------
$updaterManifestWritten = $false
if (-not $SkipUpdater -and (Test-Path -LiteralPath ($finalExe + '.sig'))) {
    $signature = (Get-Content -LiteralPath ($finalExe + '.sig') -Raw).Trim()
    $latest = [ordered]@{
        version   = $version
        notes     = $notesText
        pub_date  = $builtAt
        platforms = [ordered]@{
            'windows-x86_64' = [ordered]@{
                signature = $signature
                url       = ("https://github.com/{0}/releases/download/v{1}/{2}" -f $ReleaseRepo, $version, $finalExeName)
            }
        }
    }
    Write-Json (Join-Path $outDir 'latest.json') $latest
    $updaterManifestWritten = $true
    Write-Step "latest.json written (platform: windows-x86_64, NSIS updater path)."
} elseif (-not $SkipUpdater) {
    Write-Warn "no NSIS .sig found; latest.json was not written."
}

# ---- 8. build manifest ----------------------------------------------------
$artifactEntries = @()
foreach ($name in $names) {
    $full = Join-Path $outDir $name
    $artifactEntries += [ordered]@{
        file                = $name
        bytes               = (Get-Item -LiteralPath $full).Length
        sha256              = (Get-Sha256 $full)
        updaterSignature    = $name.EndsWith('.sig')
        authenticodeSigned  = (-not $name.EndsWith('.sig') -and $codeSigned)
    }
}

$updaterManifestName = $null
if ($updaterManifestWritten) { $updaterManifestName = 'latest.json' }

if (-not $msiPresent) {
    $notesText = "$notesText. This build ships the NSIS installer only (no MSI: WiX toolchain unavailable)."
}

$manifest = [ordered]@{
    status                  = 'ok'
    channel                 = $Channel
    canonicalVersion        = $canonical
    version                 = $version
    versionStamped          = $stamped
    gitCommit               = $commit
    gitDirty                = $dirty
    builtAt                 = $builtAt
    productName             = $productName
    identifier              = $identifier
    releaseRepo             = $ReleaseRepo
    updaterEndpoint         = $updaterEndpoint
    updaterKeyPresent       = $updaterKey
    updaterKeyPath          = $keyPath
    updaterManifest         = $updaterManifestName
    authenticodeSigned      = $codeSigned
    build                   = [ordered]@{ status = 'ok' }
    installers              = [ordered]@{ msi = $msiPresent; nsis = $true }
    gate                    = $gate
    notes                   = $notesText
    artifacts               = $artifactEntries
}
Write-Json (Join-Path $outDir 'build-manifest.json') $manifest

Write-Host ''
Write-Host "[package] done: $Channel $version" -ForegroundColor Green
Write-Host "[package] output: $outDir"
foreach ($name in $names) { Write-Host "  - $name" }
Write-Host "[package] manifest: build-manifest.json (stamped=$stamped, signed=$codeSigned, updater=$updaterManifestWritten)"
