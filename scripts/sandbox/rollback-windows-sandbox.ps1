#Requires -RunAsAdministrator
<#
.SYNOPSIS
    回滚 OpenSquilla / Marguerite Windows 默认沙箱（pyengine ``windows_default_setup``）的全部系统改动。

.DESCRIPTION
    该 setup 会改动四类系统状态（清单与证据见
    ``docs/design/2026-11-11-sandbox-runtime-zero-download.md`` §7）：

      1. 本地账户  OpenSquillaSandbox（SAM + 随机密码，密码经 DPAPI 存在 marker 里）
      2. 防火墙    9 条 ``opensquilla_sandbox_offline_*`` 规则（作用域=离线账户 SID）
      3. WFP       1 个 provider + 1 个 sublayer + 16 条 persistent filter（GUID 固定）
      4. 文件 ACL  <state-root>/sandbox、sandbox-secrets、sandbox-bin 去掉继承、
                  只授予 当前用户/SYSTEM/Administrators，移除离线 SID
      5. 文件      <state-root>/sandbox/setup_marker.json
                   <state-root>/sandbox/setup_helper_report.json

    本脚本逐项撤销，并在最后重新探测（账户 / 防火墙 / WFP / marker / ACL 继承）
    打印 ``ROLLBACK_VERDICT=clean|dirty``；``dirty`` 表示仍有残留，退出码 1。

    不做的事：不删除 sandbox / sandbox-secrets / sandbox-bin 里的业务数据（只放开 ACL），
    不清理 Windows 安全日志（账户创建事件 4720 属审计日志，不可撤销）。

.PARAMETER StateRoot
    pyengine 的 profile home，默认 ``%LOCALAPPDATA%\Marguerite\pyengine-home\default``。

.PARAMETER KeepAccount
    仅撤销网络边界（防火墙/WFP）与 ACL/marker，保留本地账户（排障用）。

.EXAMPLE
    powershell -NoProfile -ExecutionPolicy Bypass -File scripts\sandbox\rollback-windows-sandbox.ps1
#>
param(
    [string]$StateRoot = (Join-Path $env:LOCALAPPDATA 'Marguerite\pyengine-home\default'),
    [switch]$KeepAccount
)

$ErrorActionPreference = 'Continue'
$ProgressPreference = 'SilentlyContinue'

$OfflineUser = 'OpenSquillaSandbox'
$FirewallRules = @(
    'opensquilla_sandbox_offline_block_non_loopback',
    'opensquilla_sandbox_offline_block_non_loopback_icmp_v4',
    'opensquilla_sandbox_offline_block_non_loopback_icmp_v6',
    'opensquilla_sandbox_offline_block_dns_tcp',
    'opensquilla_sandbox_offline_block_dns_udp',
    'opensquilla_sandbox_offline_block_loopback_icmp_v4',
    'opensquilla_sandbox_offline_block_loopback_icmp_v6',
    'opensquilla_sandbox_offline_block_loopback_udp',
    'opensquilla_sandbox_offline_block_loopback_tcp_except_proxy'
)
$WfpProvider = '8ec0b46b-f650-4145-b248-30b6c3e3a901'
$WfpSublayer = 'b7c0560c-78ed-4010-8bbd-78ac2c2ab401'

$steps = New-Object System.Collections.Generic.List[string]
function Step([string]$text) { $steps.Add($text); Write-Host "[step] $text" }

# 回滚前先记下离线账户 SID：ACL 复核要用它，但账户删掉后已经查不到 SID。
$offlineSid = $null
$offlineAccount = Get-LocalUser -Name $OfflineUser -ErrorAction SilentlyContinue
if ($null -ne $offlineAccount) { $offlineSid = $offlineAccount.SID.Value }

# ── 1. 防火墙规则 ────────────────────────────────────────────────────────────
$removedRules = 0
foreach ($name in $FirewallRules) {
    $existing = Get-NetFirewallRule -Name $name -ErrorAction SilentlyContinue
    if ($null -ne $existing) {
        $existing | Remove-NetFirewallRule -ErrorAction SilentlyContinue
        if ($null -eq (Get-NetFirewallRule -Name $name -ErrorAction SilentlyContinue)) {
            $removedRules++
        }
    }
}
Step "firewall: removed $removedRules / $($FirewallRules.Count)"

# ── 2. WFP provider / sublayer / filters（netsh 无删除子命令，走原生 API）────
$py = @'
import ctypes
import sys
import uuid
from ctypes import wintypes

FILTER_KEY = "7f67c090-5f57-4ec5-95df-4745756290%02d"
SUBLAYER = "b7c0560c-78ed-4010-8bbd-78ac2c2ab401"
PROVIDER = "8ec0b46b-f650-4145-b248-30b6c3e3a901"

E_NOT_FOUND = {
    0x80320003,  # FWP_E_FILTER_NOT_FOUND
    0x80320005,  # FWP_E_PROVIDER_NOT_FOUND
    0x80320009,  # FWP_E_SUBLAYER_NOT_FOUND
}


class GUID(ctypes.Structure):
    _fields_ = [
        ("Data1", ctypes.c_uint32),
        ("Data2", ctypes.c_uint16),
        ("Data3", ctypes.c_uint16),
        ("Data4", ctypes.c_ubyte * 8),
    ]


def guid(text):
    value = GUID()
    ctypes.memmove(ctypes.byref(value), uuid.UUID(text).bytes_le, 16)
    return value


class FWPM_SESSION0(ctypes.Structure):
    _fields_ = [
        ("flags", ctypes.c_uint32),
        ("txnWaitTimeoutInMSec", ctypes.c_uint32),
        ("processId", ctypes.c_uint32),
        ("sid", ctypes.c_void_p),
        ("username", wintypes.LPWSTR),
        ("kernelMode", ctypes.c_int),
    ]


fwpuclnt = ctypes.WinDLL("fwpuclnt", use_last_error=True)
fwpuclnt.FwpmEngineOpen0.argtypes = [
    wintypes.LPCWSTR,
    ctypes.c_uint32,
    ctypes.c_void_p,
    ctypes.POINTER(FWPM_SESSION0),
    ctypes.POINTER(ctypes.c_void_p),
]
fwpuclnt.FwpmEngineOpen0.restype = ctypes.c_uint32
fwpuclnt.FwpmEngineClose0.argtypes = [ctypes.c_void_p]
fwpuclnt.FwpmTransactionBegin0.argtypes = [ctypes.c_void_p, ctypes.c_uint32]
fwpuclnt.FwpmTransactionCommit0.argtypes = [ctypes.c_void_p]
fwpuclnt.FwpmTransactionAbort0.argtypes = [ctypes.c_void_p]
for fn in ("FwpmFilterDeleteByKey0", "FwpmSubLayerDeleteByKey0", "FwpmProviderDeleteByKey0"):
    getattr(fwpuclnt, fn).argtypes = [ctypes.c_void_p, ctypes.POINTER(GUID)]
    getattr(fwpuclnt, fn).restype = ctypes.c_uint32

session = FWPM_SESSION0()
engine = ctypes.c_void_p()
code = fwpuclnt.FwpmEngineOpen0(None, 10, None, ctypes.byref(session), ctypes.byref(engine))
if code != 0:
    print("WFP_ENGINE_OPEN_FAILED=0x%08x" % code)
    sys.exit(2)

results = []
fwpuclnt.FwpmTransactionBegin0(engine, 0)
for index in range(1, 17):
    key = guid(FILTER_KEY % index)
    code = fwpuclnt.FwpmFilterDeleteByKey0(engine, ctypes.byref(key))
    results.append(("filter-%02d" % index, code))
key = guid(SUBLAYER)
code = fwpuclnt.FwpmSubLayerDeleteByKey0(engine, ctypes.byref(key))
results.append(("sublayer", code))
key = guid(PROVIDER)
code = fwpuclnt.FwpmProviderDeleteByKey0(engine, ctypes.byref(key))
results.append(("provider", code))
fwpuclnt.FwpmTransactionCommit0(engine)
fwpuclnt.FwpmEngineClose0(engine)

hard_failures = [name for name, code in results if code != 0 and code not in E_NOT_FOUND]
for name, code in results:
    print("WFP_%s=0x%08x" % (name.replace("-", "_").upper(), code))
print("WFP_HARD_FAILURES=%s" % (",".join(hard_failures) if hard_failures else "none"))
'@

$pyOut = $py | & python - 2>&1
$pyExit = $LASTEXITCODE
$pyOut | ForEach-Object { Write-Host "  $_" }
if ($pyExit -ne 0) {
    Step "wfp: helper exit=$pyExit (engine open failed; provider 可能未被清理)"
} else {
    Step "wfp: filters 16 + sublayer + provider 删除已提交"
}

# ── 3. 文件 ACL：恢复继承 ────────────────────────────────────────────────────
$aclRoots = @(
    (Join-Path $StateRoot 'sandbox'),
    (Join-Path $StateRoot 'sandbox-secrets'),
    (Join-Path $StateRoot 'sandbox-bin')
)
$aclRestored = 0
foreach ($dir in $aclRoots) {
    if (-not (Test-Path -LiteralPath $dir)) { continue }
    & icacls $dir /reset /t /c /l *> $null
    & icacls $dir /inheritance:e /l *> $null
    $aclRestored++
}
Step "acl: restored inheritance on $aclRestored / $($aclRoots.Count) dirs"

# ── 4. 本地账户 ─────────────────────────────────────────────────────────────
if ($KeepAccount) {
    Step "account: kept (-KeepAccount)"
} else {
    $user = Get-LocalUser -Name $OfflineUser -ErrorAction SilentlyContinue
    if ($null -ne $user) {
        Remove-LocalUser -Name $OfflineUser -ErrorAction SilentlyContinue
    }
    $gone = $null -eq (Get-LocalUser -Name $OfflineUser -ErrorAction SilentlyContinue)
    Step "account: $OfflineUser removed=$gone"
}

# ── 5. marker / helper report ───────────────────────────────────────────────
$marker = Join-Path $StateRoot 'sandbox\setup_marker.json'
$report = Join-Path $StateRoot 'sandbox\setup_helper_report.json'
foreach ($file in @($marker, $report)) {
    if (Test-Path -LiteralPath $file) {
        Remove-Item -LiteralPath $file -Force -ErrorAction SilentlyContinue
    }
}
Step "files: marker removed=$(-not (Test-Path -LiteralPath $marker)) report removed=$(-not (Test-Path -LiteralPath $report))"

# ── 6. 复核 ─────────────────────────────────────────────────────────────────
$dirty = New-Object System.Collections.Generic.List[string]

$remainingRules = @($FirewallRules | Where-Object {
        $null -ne (Get-NetFirewallRule -Name $_ -ErrorAction SilentlyContinue)
    })
if ($remainingRules.Count -gt 0) { $dirty.Add("firewall:$($remainingRules -join ',')") }

if (-not $KeepAccount) {
    if ($null -ne (Get-LocalUser -Name $OfflineUser -ErrorAction SilentlyContinue)) {
        $dirty.Add("account:$OfflineUser")
    }
}
if (Test-Path -LiteralPath $marker) { $dirty.Add('marker') }

$wfpState = Join-Path $env:TEMP ("wfp-rollback-" + [guid]::NewGuid().ToString('N') + ".xml")
& netsh wfp show state "file=$wfpState" *> $null
if (Test-Path -LiteralPath $wfpState) {
    $hit = (Select-String -Path $wfpState -Pattern $WfpProvider -SimpleMatch | Measure-Object).Count
    if ($hit -gt 0) { $dirty.Add("wfp-provider:$hit") }
    Remove-Item -LiteralPath $wfpState -Force -ErrorAction SilentlyContinue
} else {
    $dirty.Add('wfp-state-unreadable')
}

foreach ($dir in $aclRoots) {
    if (-not (Test-Path -LiteralPath $dir)) { continue }
    $acl = & icacls $dir 2>&1 | Out-String
    if ($acl -match 'OpenSquillaSandbox') {
        $dirty.Add("acl-still-mentions-offline:$dir")
    } elseif ($null -ne $offlineSid -and $acl -match [regex]::Escape($offlineSid)) {
        $dirty.Add("acl-still-has-offline-sid:$dir")
    }
}

Write-Host ""
Write-Host "== rollback summary =="
$steps | ForEach-Object { Write-Host "  $_" }
if ($dirty.Count -eq 0) {
    Write-Host "ROLLBACK_VERDICT=clean"
    exit 0
}
$joined = $dirty -join ' | '
Write-Host "ROLLBACK_VERDICT=dirty $joined"
exit 1
