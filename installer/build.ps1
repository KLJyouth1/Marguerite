param(
    [string]$Configuration = "Release",
    [string]$Payload,
    [string]$OutputRoot,
    [string[]]$Extras = @(),
    [ValidateSet("public", "internal")]
    [string]$Channel = "public",
    [string]$ReleaseRepo = ""
)

$ErrorActionPreference = "Stop"

$projectRoot = $PSScriptRoot
$repoRoot = Split-Path -Parent $projectRoot

$setupProject = Join-Path $projectRoot "Marguerite.Setup\Marguerite.Setup.csproj"
$downloaderProject = Join-Path $projectRoot "Marguerite.Downloader\Marguerite.Downloader.csproj"
$setupExe = Join-Path $projectRoot "Marguerite.Setup\bin\$Configuration\net48\MargueriteSetup.exe"
$downloaderExe = Join-Path $projectRoot "Marguerite.Downloader\bin\$Configuration\net48\MargueriteDownloader.exe"

if (-not $OutputRoot) {
    $OutputRoot = Join-Path $repoRoot "deliverables"
}

# ---------------------------------------------------------------------------
# 0. 单一事实源
#
# canonical 版本只从 core/Cargo.toml 读；载荷版本从真实文件名读，二者必须对得上。
# 安装器壳的 pin（ExpectedVersion / ExpectedSha256）、界面文案、csproj 版本
# 全部由本脚本生成，不再有任何手写死数 —— 历史上它们停在 0.2.17/0.2.22，
# 每发一版就要人肉对齐，漏一次就打出「装不上」的安装器。
# ---------------------------------------------------------------------------
$coreToml = Join-Path $repoRoot "core\Cargo.toml"
$canonical = [regex]::Match((Get-Content $coreToml -Raw), '(?m)^version\s*=\s*"([^"]+)"').Groups[1].Value
if ($canonical -notmatch '^\d+\.\d+\.\d+$') {
    throw "cannot read canonical version from $coreToml"
}

$payloadPatterns = @{
    public   = '^Marguerite_(?<ver>\d+\.\d+\.\d+)_x64-setup(?:-unsigned)?\.exe$'
    # Tauri 用 productName 生成原始文件名（"Marguerite Internal_..." 带空格），
    # package_channel 再重命名成 "Marguerite-Internal_..."；两处都要认。
    internal = '^Marguerite(?:-| )Internal_(?<ver>\d+\.\d+\.\d+(?:-beta\.\d+)?)_x64-setup(?:-unsigned)?\.exe$'
}

if (-not $Payload) {
    $roots = @()
    if ($env:CARGO_TARGET_DIR) { $roots += $env:CARGO_TARGET_DIR }
    $targetRoot = if ($env:MARGUERITE_CARGO_TARGET_ROOT) { $env:MARGUERITE_CARGO_TARGET_ROOT } else { "D:\cargo-target" }
    $roots += (Join-Path $targetRoot ("marguerite-full-package-{0}" -f $Channel))
    $roots += (Join-Path $repoRoot "marguerite_build_target")

    $candidates = @()
    foreach ($root in $roots) {
        $bundleRoot = Join-Path $root "release\bundle\nsis"
        if (-not (Test-Path $bundleRoot)) { continue }
        $candidates += Get-ChildItem -Path $bundleRoot -File |
            Where-Object { $_.Name -match $payloadPatterns[$Channel] }
    }

    if (-not $candidates -or $candidates.Count -eq 0) {
        throw "No $Channel NSIS payload found under: $($roots -join ', '). Pass -Payload explicitly."
    }

    $Payload = ($candidates | Sort-Object LastWriteTime -Descending | Select-Object -First 1).FullName
}

$payloadItem = Get-Item $Payload
# 载荷文件名就是通道声明：Marguerite-Internal_ / "Marguerite Internal_" 都是内测包。
$Channel = if ($payloadItem.Name -match '^Marguerite(?:-| )Internal_') { "internal" } else { "public" }
$versionMatch = [regex]::Match($payloadItem.Name, $payloadPatterns[$Channel])
if (-not $versionMatch.Success) {
    throw "Payload name does not match the $Channel pattern, got $($payloadItem.Name)"
}
$version = $versionMatch.Groups["ver"].Value
$numericVersion = $version.Split('-')[0]
if ($numericVersion -ne $canonical) {
    throw "payload version $version does not belong to canonical $canonical; rebuild the payload first."
}
$payloadHash = (Get-FileHash $payloadItem.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
Write-Host "[BUILD] channel=$Channel version=$version canonical=$canonical"

# ---------------------------------------------------------------------------
# 1. 生成编译期常量（installer/generated，已 gitignore，不入库）
# ---------------------------------------------------------------------------
$isInternal = $Channel -eq "internal"
if ([string]::IsNullOrWhiteSpace($ReleaseRepo)) {
    $ReleaseRepo = $env:MARGUERITE_RELEASE_REPO
}
if ([string]::IsNullOrWhiteSpace($ReleaseRepo)) {
    $ReleaseRepo = if ($Channel -eq "internal") { "KLJyouth1/Marguerite-Insider" } else { "KLJyouth1/Marguerite-Releases" }
}
if ($ReleaseRepo -notmatch '^[^/\s]+/[^/\s]+$') {
    throw "release repo must look like owner/repo, got '$ReleaseRepo'"
}
if ($isInternal -and $ReleaseRepo -eq "KLJyouth1/Marguerite-Releases") {
    throw "internal channel must not point at the public repository ($ReleaseRepo)"
}

$productTitle = if ($isInternal) { "Marguerite Internal" } else { "Marguerite" }
$assetPrefix = if ($isInternal) { "MargueriteInternal" } else { "Marguerite" }
$setupAsset = "$assetPrefix" + "Setup.exe"
$downloaderAsset = "$assetPrefix" + "Downloader.exe"
# 安装包文件名的公共部分；public 保持与历史完全一致。
$installerStem = if ($isInternal) { "Marguerite-Internal" } else { "Marguerite" }
$payloadExample = "{0}_{1}_x64-setup-unsigned.exe" -f $installerStem, $version
$payloadGlob = if ($isInternal) { "Marguerite*Internal_*_x64-setup*.exe" } else { "Marguerite_*_x64-setup*.exe" }
$payloadNamePattern = if ($isInternal) {
    '^Marguerite(?:-| )Internal_(\d+\.\d+\.\d+(?:-beta\.\d+)?)_x64-setup(?:-unsigned)?\.exe$'
} else {
    '^Marguerite_(\d+\.\d+\.\d+)_x64-setup(?:-unsigned)?\.exe$'
}
$installerNamePattern = if ($isInternal) {
    '^Marguerite(?:-| )Internal_.+_x64-setup(?:-unsigned)?\.exe$'
} else {
    '^Marguerite_.+_x64-setup(?:-unsigned)?\.exe$'
}
$workingSubdirectory = if ($isInternal) { "downloader\internal" } else { "downloader" }

$generatedRoot = Join-Path $projectRoot "generated"
$setupGen = Join-Path $generatedRoot "Marguerite.Setup\ChannelInfo.g.cs"
$downloaderGen = Join-Path $generatedRoot "Marguerite.Downloader\ChannelInfo.g.cs"
New-Item -ItemType Directory -Force -Path (Split-Path $setupGen) | Out-Null
New-Item -ItemType Directory -Force -Path (Split-Path $downloaderGen) | Out-Null

$setupCs = @'
// <auto-generated>
// Written by installer/build.ps1 from the real NSIS payload and core/Cargo.toml.
// Do not edit and do not commit: every value is regenerated for each build.
namespace MargueriteSetup
{
    internal static class ChannelInfo
    {
        public const string Channel = "__CHANNEL__";
        public const string ProductName = "__PRODUCT__";
        public const string Version = "__VERSION__";
        public const string PayloadSha256 = "__SHA256__";
        public const string PayloadNamePattern = @"__PATTERN__";
        public const string PayloadGlob = "__GLOB__";
        public const string PayloadExample = "__EXAMPLE__";
    }
}
'@
$setupCs = $setupCs.Replace("__CHANNEL__", $Channel)
$setupCs = $setupCs.Replace("__PRODUCT__", $productTitle)
$setupCs = $setupCs.Replace("__VERSION__", $version)
$setupCs = $setupCs.Replace("__SHA256__", $payloadHash)
$setupCs = $setupCs.Replace("__PATTERN__", $payloadNamePattern)
$setupCs = $setupCs.Replace("__GLOB__", $payloadGlob)
$setupCs = $setupCs.Replace("__EXAMPLE__", $payloadExample)

$downloaderCs = @'
// <auto-generated>
// Written by installer/build.ps1 for the selected release channel.
// Do not edit and do not commit: every value is regenerated for each build.
namespace MargueriteDownloader
{
    internal static class ChannelInfo
    {
        public const string Channel = "__CHANNEL__";
        public const string Version = "__VERSION__";
        public const string ReleaseRepo = "__REPO__";
        public const string DownloaderAsset = "__DOWNLOADER__";
        public const string SetupAsset = "__SETUP__";
        public const string InstallerNamePattern = @"__PATTERN__";
        public const string WorkingSubdirectory = @"__WORKDIR__";
    }
}
'@
$downloaderCs = $downloaderCs.Replace("__CHANNEL__", $Channel)
$downloaderCs = $downloaderCs.Replace("__VERSION__", $version)
$downloaderCs = $downloaderCs.Replace("__REPO__", $ReleaseRepo)
$downloaderCs = $downloaderCs.Replace("__DOWNLOADER__", $downloaderAsset)
$downloaderCs = $downloaderCs.Replace("__SETUP__", $setupAsset)
$downloaderCs = $downloaderCs.Replace("__PATTERN__", $installerNamePattern)
$downloaderCs = $downloaderCs.Replace("__WORKDIR__", $workingSubdirectory)

$utf8Bom = New-Object System.Text.UTF8Encoding($true)
[System.IO.File]::WriteAllText($setupGen, $setupCs, $utf8Bom)
[System.IO.File]::WriteAllText($downloaderGen, $downloaderCs, $utf8Bom)

# 生成结果必须真的带着这一次的哈希，否则后面打出来的安装器会拒绝安装。
if ((Get-Content $setupGen -Raw) -notmatch [regex]::Escape($payloadHash)) {
    throw "generated ChannelInfo does not contain the payload hash: $setupGen"
}
Write-Host "[BUILD] generated ChannelInfo: $setupGen"
Write-Host "[BUILD] generated ChannelInfo: $downloaderGen"

$fileVersion = "$numericVersion.0"
$commonProps = @("/p:Version=$version", "/p:FileVersion=$fileVersion", "/p:AssemblyVersion=$fileVersion")

Write-Host "[BUILD] setup + downloader ($Configuration)"
& dotnet build $setupProject -c $Configuration @commonProps
if ($LASTEXITCODE -ne 0) { throw "setup build failed ($LASTEXITCODE)" }
& dotnet build $downloaderProject -c $Configuration @commonProps
if ($LASTEXITCODE -ne 0) { throw "downloader build failed ($LASTEXITCODE)" }

foreach ($exe in @($setupExe, $downloaderExe)) {
    if (-not (Test-Path $exe)) { throw "missing build output: $exe" }
}

$outputSuffix = if ($isInternal) { "-$Channel" } else { "" }
$outputDir = Join-Path $OutputRoot "Marguerite-Setup-$version$outputSuffix"
New-Item -ItemType Directory -Force $outputDir | Out-Null

$setupTarget = Join-Path $outputDir $setupAsset
[System.IO.File]::Copy($setupExe, $setupTarget, $true)
if ((Get-FileHash $setupExe -Algorithm SHA256).Hash -ne (Get-FileHash $setupTarget -Algorithm SHA256).Hash) {
    throw "setup copy mismatch: target=$setupTarget"
}

$downloaderTarget = Join-Path $outputDir $downloaderAsset
[System.IO.File]::Copy($downloaderExe, $downloaderTarget, $true)
if ((Get-FileHash $downloaderExe -Algorithm SHA256).Hash -ne (Get-FileHash $downloaderTarget -Algorithm SHA256).Hash) {
    throw "downloader copy mismatch: target=$downloaderTarget"
}

$payloadTarget = Join-Path $outputDir $payloadItem.Name
$linked = $false
if (Test-Path $payloadTarget -PathType Leaf) {
    # 上次构建可能留下指向源文件的硬链接；同内容时绝不能把文件复制到自身。
    $existingPayloadHash = (Get-FileHash $payloadTarget -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($existingPayloadHash -ne $payloadHash) {
        [System.IO.File]::Copy($payloadItem.FullName, $payloadTarget, $true)
    }
}
else {
    try {
        New-Item -ItemType HardLink -Path $payloadTarget -Target $payloadItem.FullName | Out-Null
        $linked = $true
    }
    catch {
        $linked = $false
    }

    if (-not $linked) {
        [System.IO.File]::Copy($payloadItem.FullName, $payloadTarget, $true)
    }
}

# 复制后再按内容核对一遍：曾出现过「打印了源大小、目标却没变」的静默失败，
# 那种包会被安装器的 SHA256 拦下，但错误信息离真正原因很远。
$srcHash = (Get-FileHash $payloadItem.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
$dstHash = (Get-FileHash $payloadTarget -Algorithm SHA256).Hash.ToLowerInvariant()
if ($srcHash -ne $dstHash) {
    throw "payload copy mismatch: target=$payloadTarget（期望 $srcHash，实际 $dstHash）"
}

$lines = @()
$packaged = @($setupTarget, $downloaderTarget, $payloadTarget)
foreach ($extra in $Extras) {
    if ([string]::IsNullOrWhiteSpace($extra)) { throw "Extras 包含空路径。" }
    if (-not (Test-Path $extra -PathType Leaf)) { throw "extra 文件不存在或不是文件: $extra" }
    $packaged += (Resolve-Path $extra).Path
}
foreach ($file in $packaged) {
    $lines += (Get-FileHash $file -Algorithm SHA256).Hash.ToLowerInvariant() + "  " + (Split-Path $file -Leaf)
}
$sums = Join-Path $outputDir "SHA256SUMS.txt"
[System.IO.File]::WriteAllLines($sums, [string[]]$lines, (New-Object System.Text.ASCIIEncoding))

Write-Host ""
Write-Host "===== Marguerite cinematic setup + downloader ====="
Write-Host "CHANNEL       = $Channel ($ReleaseRepo)"
Write-Host "VERSION       = $version (canonical $canonical)"
Write-Host "OUTPUT        = $outputDir"
Write-Host "SETUP         = $setupTarget ($((Get-Item $setupTarget).Length) bytes)"
Write-Host "DOWNLOADER    = $downloaderTarget ($((Get-Item $downloaderTarget).Length) bytes)"
Write-Host "PAYLOAD       = $payloadTarget ($($payloadItem.Length) bytes, hardlink=$linked)"
Write-Host "SUMS          = $sums"
Write-Host ""
Write-Host "Standalone downloader run:"
Write-Host "  $downloaderTarget"
Write-Host "Installer only run:"
Write-Host "  $setupTarget"
