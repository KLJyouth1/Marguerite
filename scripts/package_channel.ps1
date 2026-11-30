#Requires -Version 5.1
<#
Single entry point for the official desktop package.

What it does:
  1. reads the canonical version from core/Cargo.toml (single source of truth)
  2. builds a Tauri --config overlay (never rewrites gui/src-tauri/tauri.conf.json)
  3. injects MARGUERITE_SITE_BASE_URL so the desktop and its account portal point
     at one site (local by default; official domain at release time)
  4. calls scripts/package_full.cmd
  5. renames installers, writes SHA256SUMS.txt, latest.json and build-manifest.json

Usage:
  scripts\package_channel.cmd
  scripts\package_channel.cmd public -SiteBaseUrl http://127.0.0.1:8790
  scripts\package_channel.cmd public -SiteBaseUrl https://<official-domain> -Notes "..."
  scripts\package_channel.cmd public -LedgerOnly [-OutDir <dir>]

  ... -LedgerOnly [-OutDir <dir>]
    Re-measures artifacts already in the output directory and rewrites
    SHA256SUMS.txt / latest.json / build-manifest.json. No build, no rename.

There is one official package. The former internal/beta channel is not built or
published by this entry point anymore.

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

Release defaults:
  official -> KLJyouth1/Marguerite-Releases (override with -ReleaseRepo / env)

This script is ASCII-only on purpose: Windows PowerShell 5.1 reads BOM-less
.ps1 files as ANSI (cp936), which would garble non-ASCII output.
#>
[CmdletBinding()]
param(
    [Parameter(Position = 0)]
    [ValidateSet('public')]
    [string]$Channel = 'public',

    # Retained so old invocations fail with an explicit message instead of
    # silently producing a second edition. Official builds have no beta stamp.
    [Parameter(Position = 1)]
    [string]$BuildNumber = '',

    # Official site/account origin compiled into the desktop shell. Local by
    # default; pass the real domain at release time.
    [string]$SiteBaseUrl = 'http://127.0.0.1:8790',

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

    # Skip the MSI target. Forced on for the internal channel: its version is a
    # prerelease (0.2.24-beta.N) and WiX rejects it with "pre-release identifier
    # in app version must be numeric-only", independent of toolchain availability.
    # On the public channel it only covers a missing WiX toolchain. NSIS is
    # always built.
    [switch]$NoMsi,

    # Re-derive SHA256SUMS.txt / latest.json / build-manifest.json from the files
    # already in the output directory: no stamp, no build, no rename. Build facts
    # (version, commit, gate, notes) are copied verbatim from the existing
    # build-manifest.json, so this refreshes artifacts and signatures only.
    [switch]$LedgerOnly,

    # Output directory override. -LedgerOnly only, so the very same ledger code
    # path can be exercised against a scratch directory with fake artifacts.
    [string]$OutDir = ''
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

# Moves <installer>.sig next to the renamed installer. Only a non-empty signature
# is shipped: the Tauri updater happily consumes an empty .sig and then fails
# verification on the client, so an empty one must never reach the output dir.
function Move-TauriSignature([string]$SourceInstaller, [string]$DestinationInstaller) {
    $sigPath = "$SourceInstaller.sig"
    if (-not (Test-Path -LiteralPath $sigPath -PathType Leaf)) { return }
    if ((Get-Item -LiteralPath $sigPath).Length -le 0) {
        Write-Warn "empty signature $sigPath ignored (a client would fail updater verification)."
        return
    }
    Move-Item -LiteralPath $sigPath -Destination ($DestinationInstaller + '.sig') -Force
}

function Remove-UpdaterMetadata([string]$OutDir, [string[]]$InstallerNames) {
    foreach ($installerName in $InstallerNames) {
        $sigPath = Join-Path $OutDir "$installerName.sig"
        if (Test-Path -LiteralPath $sigPath -PathType Leaf) {
            Remove-Item -LiteralPath $sigPath -Force
            Write-Step "removed stale updater signature: $sigPath"
        }
    }
    $latestPath = Join-Path $OutDir 'latest.json'
    if (Test-Path -LiteralPath $latestPath -PathType Leaf) {
        Remove-Item -LiteralPath $latestPath -Force
        Write-Step "removed stale updater manifest: $latestPath"
    }
    foreach ($installerName in $InstallerNames) {
        $sigPath = Join-Path $OutDir "$installerName.sig"
        if (Test-Path -LiteralPath $sigPath -PathType Leaf) {
            throw "updater metadata cleanup failed: $sigPath still exists"
        }
    }
    if (Test-Path -LiteralPath $latestPath -PathType Leaf) {
        throw "updater metadata cleanup failed: $latestPath still exists"
    }
}

function Write-Json([string]$Path, $Object) {
    $json = $Object | ConvertTo-Json -Depth 20
    $utf8 = New-Object System.Text.UTF8Encoding($false)
    [System.IO.File]::WriteAllText($Path, $json + "`n", $utf8)
}

# Turns a ConvertFrom-Json object graph into ordered hashtables so two configs can
# be merged key by key. ConvertFrom-Json hands back PSCustomObjects, which have no
# indexer and cannot be merged recursively in place.
function ConvertTo-MergeHashtable($Node) {
    if ($null -eq $Node) { return $null }
    if ($Node -is [System.Collections.IDictionary]) {
        $result = [ordered]@{}
        foreach ($key in $Node.Keys) { $result[$key] = ConvertTo-MergeHashtable $Node[$key] }
        return $result
    }
    if ($Node -is [System.Management.Automation.PSCustomObject]) {
        $result = [ordered]@{}
        foreach ($property in $Node.PSObject.Properties) {
            $result[$property.Name] = ConvertTo-MergeHashtable $property.Value
        }
        return $result
    }
    if ($Node -is [System.Collections.IEnumerable] -and -not ($Node -is [string])) {
        $items = @()
        foreach ($item in $Node) { $items += ,(ConvertTo-MergeHashtable $item) }
        # Unary comma on purpose: returning a bare empty array emits nothing, the
        # caller stores $null, and ConvertTo-Json then writes {} instead of [] --
        # Tauri expects endpoints to be a sequence, so {} would fail to deserialize.
        return ,$items
    }
    return $Node
}

# Recursive merge: objects merge key by key, scalars and arrays are REPLACED.
# Arrays must replace, never concatenate: "endpoints": [] has to be able to clear
# a non-empty endpoint list, which concatenation could never express.
function Merge-DeepConfig($Base, $Override) {
    if ($Base -is [System.Collections.IDictionary] -and $Override -is [System.Collections.IDictionary]) {
        $merged = [ordered]@{}
        foreach ($key in $Base.Keys) { $merged[$key] = $Base[$key] }
        foreach ($key in $Override.Keys) {
            if ($merged.Contains($key) -and
                $merged[$key] -is [System.Collections.IDictionary] -and
                $Override[$key] -is [System.Collections.IDictionary]) {
                $merged[$key] = Merge-DeepConfig $merged[$key] $Override[$key]
            } else {
                $merged[$key] = $Override[$key]
            }
        }
        return $merged
    }
    return $Override
}

# The pyengine build-edition marker is NOT stamped here. `scripts/package_full.cmd`
# robocopies `pyengine/src` into `gui/src-tauri/resources/pyengine/src` in its Step 4,
# which runs after this script -- a stamp written here would be overwritten by the
# source's `EDITION = "public"`. The rewrite (Step 5e) and the gate on the built tree
# (Step 6b) both live in package_full.cmd, on either side of the bundler.

# Derives SHA256SUMS.txt, latest.json and build-manifest.json from the files that
# actually sit in $OutDir. Everything that describes an artifact is measured on
# disk here, so the ledger can never disagree with the shipped bytes:
#   * a signature counts only when <installer>.sig exists, carries bytes, and is
#     not older than its installer; empty or stale signatures are removed;
#   * signature files are hashed alongside installers, so SHA256SUMS.txt and the
#     manifest describe the same set of files;
#   * installers.msi / installers.nsis are derived from the shipped file names,
#     not from a pre-build probe.
# Returns @{ names; updaterManifestWritten; manifest }.
function Write-PackageLedger {
    param(
        [Parameter(Mandatory = $true)][string]$OutDir,
        [Parameter(Mandatory = $true)][string[]]$InstallerNames,
        [Parameter(Mandatory = $true)][System.Collections.IDictionary]$Meta,
        [switch]$SkipUpdaterManifest
    )

    if ($SkipUpdaterManifest) {
        Remove-UpdaterMetadata -OutDir $OutDir -InstallerNames $InstallerNames
    } else {
        $latestPath = Join-Path $OutDir 'latest.json'
        if (Test-Path -LiteralPath $latestPath -PathType Leaf) {
            Remove-Item -LiteralPath $latestPath -Force
            Write-Step "removed previous updater manifest before ledger rebuild: $latestPath"
        }
    }

    $signatureFor = @{}
    if (-not $SkipUpdaterManifest) {
        foreach ($installerName in $InstallerNames) {
            $sigName = "$installerName.sig"
            $sigPath = Join-Path $OutDir $sigName
            if (-not (Test-Path -LiteralPath $sigPath -PathType Leaf)) { continue }
            $sigBytes = [int64](Get-Item -LiteralPath $sigPath).Length
            if ($sigBytes -le 0) {
                Write-Warn "empty updater signature $sigName ignored; $installerName is listed as not signed."
                Remove-Item -LiteralPath $sigPath -Force
                continue
            }
            $installerPath = Join-Path $OutDir $installerName
            if ((Get-Item -LiteralPath $sigPath).LastWriteTimeUtc -lt
                (Get-Item -LiteralPath $installerPath).LastWriteTimeUtc) {
                Write-Warn "stale updater signature $sigName predates $installerName and was removed."
                Remove-Item -LiteralPath $sigPath -Force
                continue
            }
            $signatureFor[$installerName] = [ordered]@{ file = $sigName; bytes = $sigBytes }
        }
    }

    $names = @()
    foreach ($installerName in $InstallerNames) { $names += $installerName }
    foreach ($installerName in $InstallerNames) {
        if ($signatureFor.ContainsKey($installerName)) { $names += $signatureFor[$installerName].file }
    }
    if ($SkipUpdaterManifest -and $names.Count -ne $InstallerNames.Count) {
        throw "updater-disabled ledger contains updater signature artifacts"
    }

    $sums = foreach ($name in $names) {
        "{0}  {1}" -f (Get-Sha256 (Join-Path $OutDir $name)), $name
    }
    $utf8 = New-Object System.Text.UTF8Encoding($false)
    [System.IO.File]::WriteAllText((Join-Path $OutDir 'SHA256SUMS.txt'), (($sums -join "`n") + "`n"), $utf8)

    $exeName = $null
    $msiShipped = $false
    foreach ($installerName in $InstallerNames) {
        if ($installerName.EndsWith('.exe')) { $exeName = $installerName }
        if ($installerName.EndsWith('.msi')) { $msiShipped = $true }
    }

    $updaterManifestWritten = $false
    if (-not $SkipUpdaterManifest -and $null -ne $exeName -and $signatureFor.ContainsKey($exeName)) {
        $signature = (Get-Content -LiteralPath (Join-Path $OutDir $signatureFor[$exeName].file) -Raw -Encoding UTF8).Trim()
        $latest = [ordered]@{
            version   = $Meta.version
            notes     = $Meta.notes
            pub_date  = $Meta.builtAt
            platforms = [ordered]@{
                'windows-x86_64' = [ordered]@{
                    signature = $signature
                    url       = ("https://github.com/{0}/releases/download/v{1}/{2}" -f $Meta.releaseRepo, $Meta.version, $exeName)
                }
            }
        }
        Write-Json (Join-Path $OutDir 'latest.json') $latest
        $updaterManifestWritten = $true
        Write-Step "latest.json written (platform: windows-x86_64, NSIS updater path)."
    } elseif (-not $SkipUpdaterManifest) {
        Write-Warn "no non-empty NSIS .sig found; latest.json was not written."
    }

    $artifactEntries = @()
    foreach ($name in $names) {
        $full = Join-Path $OutDir $name
        $isSignature = $name.EndsWith('.sig')
        $hasSignature = $isSignature
        $signatureFile = $null
        $signatureBytes = $null
        if (-not $isSignature -and $signatureFor.ContainsKey($name)) {
            $hasSignature = $true
            $signatureFile = $signatureFor[$name].file
            $signatureBytes = $signatureFor[$name].bytes
        }
        $artifactEntries += [ordered]@{
            file               = $name
            role               = $(if ($isSignature) { 'updater-signature' } else { 'installer' })
            bytes              = [int64](Get-Item -LiteralPath $full).Length
            sha256             = (Get-Sha256 $full)
            updaterSignature   = $hasSignature
            signatureFile      = $signatureFile
            signatureBytes     = $signatureBytes
            authenticodeSigned = (-not $isSignature -and [bool]$Meta.authenticodeSigned)
        }
    }

    $manifest = [ordered]@{
        status                  = 'ok'
        channel                 = $Meta.channel
        canonicalVersion        = $Meta.canonicalVersion
        version                 = $Meta.version
        versionStamped          = $Meta.versionStamped
        gitCommit               = $Meta.gitCommit
        gitDirty                = $Meta.gitDirty
        builtAt                 = $Meta.builtAt
        productName             = $Meta.productName
        identifier              = $Meta.identifier
        releaseRepo             = $Meta.releaseRepo
        updaterEndpoint         = $Meta.updaterEndpoint
        updaterKeyPresent       = $Meta.updaterKeyPresent
        updaterKeyPath          = $Meta.updaterKeyPath
        updaterManifest         = $(if ($updaterManifestWritten) { 'latest.json' } else { $null })
        authenticodeSigned      = [bool]$Meta.authenticodeSigned
        build                   = [ordered]@{ status = 'ok' }
        installers              = [ordered]@{ msi = $msiShipped; nsis = ($null -ne $exeName) }
        gate                    = $Meta.gate
        notes                   = $Meta.notes
        artifacts               = $artifactEntries
    }
    Write-Json (Join-Path $OutDir 'build-manifest.json') $manifest

    return [ordered]@{
        names                  = $names
        updaterManifestWritten = $updaterManifestWritten
        manifest               = $manifest
    }
}

$scriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$repo = Split-Path -Parent $scriptDir

if (-not $LedgerOnly -and -not [string]::IsNullOrWhiteSpace($OutDir)) {
    throw "-OutDir is only meaningful with -LedgerOnly; drop it to build into artifacts\package\<channel>"
}

# ---- 0a. ledger-only reconciliation ---------------------------------------
# Recomputes SHA256SUMS.txt / latest.json / build-manifest.json from the files
# already present, without a stamp probe, build, rename or move. Build facts are
# copied verbatim from the existing build-manifest.json, so this cannot invent a
# version/commit/gate that was never built -- it only re-measures artifacts.
if ($LedgerOnly) {
    $ledgerOutDir = if (-not [string]::IsNullOrWhiteSpace($OutDir)) {
        $OutDir
    } else {
        Join-Path $repo ("artifacts\package\{0}" -f $Channel)
    }
    $existingPath = Join-Path $ledgerOutDir 'build-manifest.json'
    if (-not (Test-Path -LiteralPath $existingPath -PathType Leaf)) {
        throw "LedgerOnly needs an existing build-manifest.json in $ledgerOutDir to copy build facts from"
    }
    $existing = (Get-Content -LiteralPath $existingPath -Raw -Encoding UTF8) | ConvertFrom-Json
    $ledgerMeta = [ordered]@{
        channel            = $existing.channel
        canonicalVersion   = $existing.canonicalVersion
        version            = $existing.version
        versionStamped     = [bool]$existing.versionStamped
        gitCommit          = $existing.gitCommit
        gitDirty           = [bool]$existing.gitDirty
        builtAt            = $existing.builtAt
        productName        = $existing.productName
        identifier         = $existing.identifier
        releaseRepo        = $existing.releaseRepo
        updaterEndpoint    = $existing.updaterEndpoint
        updaterKeyPresent  = [bool]$existing.updaterKeyPresent
        updaterKeyPath     = $existing.updaterKeyPath
        authenticodeSigned = [bool]$existing.authenticodeSigned
        gate               = $existing.gate
        notes              = $existing.notes
    }
    $ledgerInstallers = @()
    foreach ($file in @(Get-ChildItem -LiteralPath $ledgerOutDir -File)) {
        if ($file.Name.EndsWith('.msi') -or $file.Name.EndsWith('.exe')) { $ledgerInstallers += $file.Name }
    }
    if ($ledgerInstallers.Count -eq 0) {
        throw "LedgerOnly found no .msi/.exe installer under $ledgerOutDir"
    }
    $ledger = Write-PackageLedger -OutDir $ledgerOutDir -InstallerNames $ledgerInstallers -Meta $ledgerMeta -SkipUpdaterManifest:$SkipUpdater
    Write-Host "[package][ledger] rewritten: $ledgerOutDir"
    foreach ($name in $ledger.names) { Write-Host "  - $name" }
    exit 0
}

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
        # PS 5.1 Get-Content defaults to ANSI for BOM-less files: the UTF-8 stamp was
        # decoded as cp936 and Chinese check ids turned into mojibake in the manifest.
        $stamp = Get-Content -LiteralPath $stampPath -Raw -Encoding UTF8 | ConvertFrom-Json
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

if ($BuildNumber -ne '') {
    throw "there is no beta channel anymore; omit the build number and use -SiteBaseUrl for the official site"
}
$version = $canonical

$SiteBaseUrl = ([string]$SiteBaseUrl).Trim()
if ($SiteBaseUrl.EndsWith('/')) { $SiteBaseUrl = $SiteBaseUrl.TrimEnd('/') }
if ($SiteBaseUrl -notmatch '^https?://[^/\s]+$') {
    throw "SiteBaseUrl must be an http(s) origin without a path, query or trailing slash: '$SiteBaseUrl'"
}

# The internal channel stamps a prerelease version (e.g. 0.2.24-beta.2) and WiX
# refuses to build an MSI for it: "pre-release identifier in app version must be
# numeric-only". This is not about the toolchain being unavailable. Forcing the
# switch here makes it impossible to forget, which matters because the failure
# otherwise surfaces only AFTER makensis has finished, wasting a full build.
if ($Channel -eq 'internal') {
    if (-not $NoMsi) {
        Write-Step "internal channel forces -NoMsi: WiX rejects pre-release version identifiers."
    }
    $NoMsi = $true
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
    # Tauri 2 CLI only reads TAURI_SIGNING_PRIVATE_KEY (the key CONTENT); it does not
    # read TAURI_SIGNING_PRIVATE_KEY_PATH. Setting only the path left the bundler
    # failing with "A public key has been found, but no private key" AFTER makensis
    # had already produced the installer (2026-11-10, measured). Feed the content.
    $env:TAURI_SIGNING_PRIVATE_KEY = (Get-Content -LiteralPath $keyPath -Raw).Trim()
}
if ($updaterKey -and -not $SkipUpdater -and
    [string]::IsNullOrWhiteSpace($env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD)) {
    throw ("updater signing key was found but TAURI_SIGNING_PRIVATE_KEY_PASSWORD is missing; " +
        "provide the controlled signing password, or pass -SkipUpdater for an explicitly updater-disabled candidate")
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

# The internal channel turns its own updater off (offline build) while keeping
# updater artifacts so the internal ledger can still verify integrity. That policy
# lives in one file and is DEEP-MERGED here: passing a second --config would leave
# the file dead the moment package_full.cmd stops honouring it, and a plain
# overwrite would drop version/targets/resources computed above.
$internalConfPath = Join-Path $repo 'gui\src-tauri\tauri.internal.conf.json'
if ($Channel -eq 'internal') {
    if (-not (Test-Path -LiteralPath $internalConfPath -PathType Leaf)) {
        throw "internal channel requires $internalConfPath (updater.active=false, endpoints=[], createUpdaterArtifacts=true); it must be deep-merged into the build overlay"
    }
    $internalConf = Get-Content -LiteralPath $internalConfPath -Raw -Encoding UTF8 | ConvertFrom-Json
    $overlay = Merge-DeepConfig $overlay (ConvertTo-MergeHashtable $internalConf)
    $mergedUpdater = $overlay['plugins']['updater']
    $mergedActive = $mergedUpdater['active']
    $mergedEndpoints = @($mergedUpdater['endpoints'])
    $mergedArtifacts = $overlay['bundle']['createUpdaterArtifacts']
    # Verify on the merged result, not on the file: the three values must all be in
    # force at once, otherwise the internal installer still phones home or loses .sig.
    if (-not ($mergedActive -eq $false) -or $mergedEndpoints.Count -ne 0 -or -not ($mergedArtifacts -eq $true)) {
        throw ("internal overlay did not take the three channel invariants: " +
            "updater.active=$mergedActive endpoints=$($mergedEndpoints.Count) createUpdaterArtifacts=$mergedArtifacts")
    }
    Write-Step "internal overlay merged from tauri.internal.conf.json: updater.active=false endpoints=[] createUpdaterArtifacts=true"
}

$overlayPath = Join-Path $outDir ("overlay-{0}.json" -f $version)
Write-Json $overlayPath $overlay
Write-Step "overlay written: $overlayPath"
Write-Step "channel=$Channel canonical=$canonical version=$version commit=$commit dirty=$dirty"

if ($PlanOnly) {
    Write-Step "PlanOnly: overlay complete; no build-edition stamp, no version stamp, no build."
    exit 0
}

# tauri.internal.conf.json keeps createUpdaterArtifacts=true, so an internal build
# without a signing key cannot produce the .sig the internal ledger verifies. Stop
# before the compile instead of failing inside the bundler minutes later.
if ($Channel -eq 'internal' -and -not $updaterKey) {
    throw ("internal channel keeps bundle.createUpdaterArtifacts=true (tauri.internal.conf.json) but no updater " +
        "signing key was found; provide -SigningKey, TAURI_SIGNING_PRIVATE_KEY(_PATH), or " +
        "%USERPROFILE%\.marguerite\keys\marguerite-updater.key")
}

# ---- 5. stamp / build / restore -------------------------------------------
$guiCargo = Join-Path $repo 'gui\src-tauri\Cargo.toml'
$backupPath = Join-Path $env:TEMP ("marguerite-gui-cargo-{0}.bak" -f [guid]::NewGuid().ToString('N'))
# The stamp changes the workspace member version, so cargo rewrites Cargo.lock
# (marguerite-gui entry) during the build. Restoring only Cargo.toml leaves a
# `-beta.N` lock behind: the tree is then dirty with a prerelease lock that no
# gate scans (check-version-sync looks at 15 mirrors, Cargo.lock is not one) and
# the next build rewrites it mid-flight. Back the lock up and restore both.
$lockPath = Join-Path $repo 'Cargo.lock'
$lockBackupPath = Join-Path $env:TEMP ("marguerite-cargo-lock-{0}.bak" -f [guid]::NewGuid().ToString('N'))
$lockBackedUp = $false
$stamped = $false
$buildExit = 1

$env:MARGUERITE_TAURI_CONFIG = $overlayPath
$env:MARGUERITE_CHANNEL = $Channel
$env:MARGUERITE_SITE_BASE_URL = $SiteBaseUrl
if ($NoMsi) { $env:MARGUERITE_NO_MSI = '1' } else { Remove-Item Env:\MARGUERITE_NO_MSI -ErrorAction SilentlyContinue }

try {
    if ($Channel -eq 'internal') {
        Copy-Item -LiteralPath $guiCargo -Destination $backupPath -Force
        if (Test-Path -LiteralPath $lockPath) {
            Copy-Item -LiteralPath $lockPath -Destination $lockBackupPath -Force
            $lockBackedUp = $true
        }
        # Must read as UTF-8 explicitly: PS 5.1 Get-Content defaults to ANSI (cp936)
        # for BOM-less files, which decoded this file's Chinese comments into
        # mojibake and swallowed the following `indexmap = { ... }` dependency line
        # (newlines lost), so the internal build was missing a crate dependency.
        # (2026-11-10, measured.) This file stays ASCII-only for the same reason.
        $guiText = [System.IO.File]::ReadAllText($guiCargo, (New-Object System.Text.UTF8Encoding($false)))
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
    if ($lockBackedUp -and (Test-Path -LiteralPath $lockBackupPath)) {
        Copy-Item -LiteralPath $lockBackupPath -Destination $lockPath -Force
        Remove-Item -LiteralPath $lockBackupPath -Force
        Write-Step "restored Cargo.lock (no prerelease version left behind)"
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
# build-env-guard.cmd redirects CARGO_TARGET_DIR inside the package_full.cmd child
# process only, so the parent value can still point at a denied drive. Collect from
# the same landing directory the guard used, and say so out loud.
$deniedDrives = if ($env:MARGUERITE_DENIED_DRIVES) { $env:MARGUERITE_DENIED_DRIVES } else { 'E' }
if ($targetDir -match '^([A-Za-z]):' -and $deniedDrives.ToUpperInvariant().Contains($Matches[1].ToUpperInvariant())) {
    $redirected = Join-Path $root ("guard-{0}" -f $Channel)
    Write-Step "collect: $targetDir is on denied drive $($Matches[1]) -> $redirected (build-env-guard redirect)"
    $targetDir = $redirected
}

$msiDir = Join-Path $targetDir 'release\bundle\msi'
$nsisDir = Join-Path $targetDir 'release\bundle\nsis'
$msi = @(Get-ChildItem -LiteralPath $msiDir -Filter *.msi -File -Recurse -ErrorAction SilentlyContinue)
$exe = @(Get-ChildItem -LiteralPath $nsisDir -Filter *.exe -File -Recurse -ErrorAction SilentlyContinue)
$msiPresent = $msi.Count -gt 0
# NSIS is the updater carrier: without it the package cannot auto-update at all,
# so a missing .exe is always fatal. MSI is a convenience installer; it is skipped
# for the internal channel (WiX rejects prerelease versions) or when the WiX
# toolchain cannot be downloaded, and the manifest records which reason applied.
if ($exe.Count -eq 0) {
    Write-FailureManifest "NSIS installer not found under $nsisDir"
    Write-Host "[package][ERROR] expected NSIS installer is missing." -ForegroundColor Red
    exit 1
}
if (-not $msiPresent) {
    $noMsiReason = if ($Channel -eq 'internal') {
        'WiX rejects pre-release version identifiers'
    } else {
        'WiX toolchain unavailable'
    }
    Write-Warn "no MSI under $msiDir (no MSI: $noMsiReason): this build ships NSIS only."
    # Appended before any ledger file is written so latest.json and
    # build-manifest.json cannot disagree about what this build ships.
    # Check the trailing punctuation first: the UNSIGNED note above already ends
    # with ".", so appending ". This build..." used to leave `Run anyway'.. This
    # build` in latest.json. ASCII-only on purpose: this script has no BOM and
    # Windows PowerShell 5.1 decodes a no-BOM script as ANSI, where a UTF-8
    # comment can swallow the quote that follows it and break parsing.
    if ($notesText -notmatch '[.!?]$') {
        $notesText += '.'
    }
    $notesText += " This build ships the NSIS installer only (no MSI: $noMsiReason)."
}

$prefix = if ($Channel -eq 'internal') { 'Marguerite-Internal' } else { 'Marguerite' }
$unsignedSuffix = if ($codeSigned) { '' } else { '-unsigned' }
$finalMsiName = "${prefix}_${version}_x64_en-US${unsignedSuffix}.msi"
$finalExeName = "${prefix}_${version}_x64-setup${unsignedSuffix}.exe"
$finalMsi = Join-Path $outDir $finalMsiName
$finalExe = Join-Path $outDir $finalExeName

$installerNames = @()
if ($msiPresent) { $installerNames += $finalMsiName }
$installerNames += $finalExeName
Remove-UpdaterMetadata -OutDir $outDir -InstallerNames $installerNames

if ($msiPresent) {
    Move-Item -LiteralPath $msi[0].FullName -Destination $finalMsi -Force
}
Move-Item -LiteralPath $exe[0].FullName -Destination $finalExe -Force

if ($msiPresent) { Move-TauriSignature $msi[0].FullName $finalMsi }
Move-TauriSignature $exe[0].FullName $finalExe

# ---- 7-8. SHA256SUMS.txt / latest.json / build-manifest.json --------------
# One function derives all three from the output directory, so a signature that
# exists on disk can never be reported as absent in the manifest (the previous
# inline check collapsed both .sig candidates into a single bad path because of
# PowerShell precedence rules and silently matched nothing).
$ledgerMeta = [ordered]@{
    channel            = $Channel
    canonicalVersion   = $canonical
    version            = $version
    versionStamped     = $stamped
    gitCommit          = $commit
    gitDirty           = $dirty
    builtAt            = $builtAt
    productName        = $productName
    identifier         = $identifier
    releaseRepo        = $ReleaseRepo
    updaterEndpoint    = $updaterEndpoint
    updaterKeyPresent  = $updaterKey
    updaterKeyPath     = $keyPath
    authenticodeSigned = $codeSigned
    gate               = $gate
    notes              = $notesText
}
$ledger = Write-PackageLedger -OutDir $outDir -InstallerNames $installerNames -Meta $ledgerMeta -SkipUpdaterManifest:$SkipUpdater
$names = $ledger.names
$updaterManifestWritten = $ledger.updaterManifestWritten

Write-Host ''
Write-Host "[package] done: $Channel $version" -ForegroundColor Green
Write-Host "[package] output: $outDir"
foreach ($name in $names) { Write-Host "  - $name" }
Write-Host "[package] manifest: build-manifest.json (stamped=$stamped, signed=$codeSigned, updater=$updaterManifestWritten)"
