"""A1 探针 Watchdog（超脑 Phase 1，设计稿 §4 A1）。

每分钟健康检查：首页与关键接口存活、/api/health、网关调用、
上游渠道连通性、密钥库可用性（GW_SECRET_KEY 是否配好）、SMTP 连通性、
证书剩余天数、磁盘/内存水位、systemd 服务状态。

诚实边界（设计稿 §10）：
- 每个探针只返回 OK / DEGRADED / DOWN + 证据（状态码、耗时、错误摘要），
  不写假数据；没跑过的探针不在时间线里冒充“正常”。
- 本模块不读任何密钥明文：密钥库探针只判“配没配”（与
  ``app/gateway/secrets.py`` 的 ``vault_ready()`` 同一口径：去空白后
  长度 >= 16），不读值、不打印值、不进日志。
- 真实网络/系统调用只发生在 ``default_probes()`` 构造的探针里；
  判定逻辑（classify_*）是纯函数，可离线单测。定时调度由 main.py
  接线（见 INTEGRATION.md），本模块不自己起线程、不自己发告警。
"""

from __future__ import annotations

import os
import shutil
import socket
import ssl
import subprocess
import time
import urllib.error
import urllib.request
from collections import deque
from dataclasses import dataclass, field
from datetime import datetime, timezone
from typing import Callable, Optional

# -- 状态与阈值 ---------------------------------------------------------------

OK = "OK"
DEGRADED = "DEGRADED"
DOWN = "DOWN"
STATUSES = (OK, DEGRADED, DOWN)

# 磁盘水位：>= 80% 降级，>= 95% 宕机（与 maintenance.disk_alert 同一口径）。
DISK_DEGRADED_PCT = 80.0
DISK_DOWN_PCT = 95.0
# 内存水位：>= 85% 降级，>= 95% 宕机。
MEM_DEGRADED_PCT = 85.0
MEM_DOWN_PCT = 95.0
# HTTP 慢响应：> 5 秒降级（证据里留耗时，不直接判 DOWN）。
SLOW_MS = 5000
# 证书：>= 30 天正常，14–29 天降级，7–13 天降级（加急），< 7 天宕机。
CERT_DEGRADED_DAYS = 30
CERT_DOWN_DAYS = 7
# 默认 systemd 单元名（部署方可在接线时改）。
DEFAULT_UNIT = "marguerite"
DEFAULT_TIMEOUT_S = 10


@dataclass(frozen=True)
class ProbeResult:
    """一次探针结果：状态 + 证据。证据只含状态码、耗时、错误摘要，
    绝不含密钥、完整请求体或用户个人数据。"""

    name: str
    status: str  # OK / DEGRADED / DOWN
    checked_at: str = field(default_factory=lambda: datetime.now(timezone.utc).isoformat())
    latency_ms: Optional[float] = None
    status_code: Optional[int] = None
    detail: str = ""
    evidence: dict = field(default_factory=dict)

    def to_dict(self) -> dict:
        return {
            "name": self.name, "status": self.status,
            "checked_at": self.checked_at, "latency_ms": self.latency_ms,
            "status_code": self.status_code, "detail": self.detail,
            "evidence": dict(self.evidence),
        }


def _now() -> str:
    return datetime.now(timezone.utc).isoformat()


def _result(name: str, status: str, *, latency_ms: Optional[float] = None,
            status_code: Optional[int] = None, detail: str = "",
            evidence: Optional[dict] = None) -> ProbeResult:
    return ProbeResult(name=name, status=status, checked_at=_now(),
                       latency_ms=latency_ms, status_code=status_code,
                       detail=detail, evidence=evidence or {})


# -- 纯判定函数（可离线单测） -------------------------------------------------

def classify_http(*, status_code: Optional[int], latency_ms: Optional[float],
                  error: Optional[str]) -> str:
    """HTTP 探针判定：出错/5xx → DOWN；4xx 或慢响应 → DEGRADED；2xx/3xx → OK。"""
    if error:
        return DOWN
    if status_code is None:
        return DOWN
    if status_code >= 500:
        return DOWN
    if status_code >= 400:
        return DEGRADED
    if latency_ms is not None and latency_ms > SLOW_MS:
        return DEGRADED
    return OK


def classify_disk(used_pct: float) -> str:
    if used_pct >= DISK_DOWN_PCT:
        return DOWN
    if used_pct >= DISK_DEGRADED_PCT:
        return DEGRADED
    return OK


def classify_memory(used_pct: float) -> str:
    if used_pct >= MEM_DOWN_PCT:
        return DOWN
    if used_pct >= MEM_DEGRADED_PCT:
        return DEGRADED
    return OK


def classify_cert(days_left: Optional[float]) -> str:
    """证书剩余天数判定：无法读取 → DEGRADED（不是 OK，也不是 DOWN；
    证据里写清“无法读取”，不猜）。"""
    if days_left is None:
        return DEGRADED
    if days_left < CERT_DOWN_DAYS:
        return DOWN
    if days_left < CERT_DEGRADED_DAYS:
        return DEGRADED
    return OK


def classify_systemd(state: str) -> str:
    """systemd 单元状态判定：active → OK；failed → DOWN；
    其他（inactive/activating/unknown/无法查询）→ DEGRADED。"""
    state = (state or "").strip().lower()
    if state == "active":
        return OK
    if state == "failed":
        return DOWN
    return DEGRADED


def vault_configured() -> bool:
    """密钥库是否配好：只判存在性（去空白后长度 >= 16），与
    ``app/gateway/secrets.py`` 的 ``vault_ready()`` 同一口径。
    不读值、不返回任何密钥内容。"""
    try:
        from app.gateway.secrets import vault_ready  # type: ignore
        return bool(vault_ready())
    except Exception:
        return len(os.environ.get("GW_SECRET_KEY", "").strip()) >= 16


def overall_status(results: list[ProbeResult]) -> str:
    """整站健康：任一 DOWN → DOWN；否则任一 DEGRADED → DEGRADED；否则 OK。
    空列表（一次都没跑过）→ DEGRADED，绝不谎报 OK。"""
    if not results:
        return DEGRADED
    if any(r.status == DOWN for r in results):
        return DOWN
    if any(r.status == DEGRADED for r in results):
        return DEGRADED
    return OK


# -- 真实探针（只在运行时调用；测试用桩替换） ---------------------------------

def probe_http(name: str, url: str, *, timeout_s: int = DEFAULT_TIMEOUT_S) -> ProbeResult:
    """GET 探针：首页 / 关键接口 / /api/health 共用。只记状态码与耗时。"""
    started = time.monotonic()
    try:
        req = urllib.request.Request(url, method="GET",
                                     headers={"User-Agent": "Marguerite-SuperBrain-Watchdog/1.0"})
        with urllib.request.urlopen(req, timeout=timeout_s) as resp:
            code = resp.status
            resp.read(1)  # 只确认可读，不存正文
        latency = (time.monotonic() - started) * 1000
        status = classify_http(status_code=code, latency_ms=latency, error=None)
        return _result(name, status, latency_ms=round(latency, 1), status_code=code,
                       detail=f"HTTP {code}，耗时 {latency:.0f}ms",
                       evidence={"url": url, "status_code": code,
                                 "latency_ms": round(latency, 1)})
    except urllib.error.HTTPError as exc:
        latency = (time.monotonic() - started) * 1000
        status = classify_http(status_code=exc.code, latency_ms=latency, error=None)
        return _result(name, status, latency_ms=round(latency, 1), status_code=exc.code,
                       detail=f"HTTP {exc.code}",
                       evidence={"url": url, "status_code": exc.code,
                                 "error": f"HTTPError {exc.code}"})
    except Exception as exc:  # noqa: BLE001 - 探针本身绝不能抛错
        latency = (time.monotonic() - started) * 1000
        return _result(name, DOWN, latency_ms=round(latency, 1),
                       detail=f"请求失败：{type(exc).__name__}",
                       evidence={"url": url, "error": f"{type(exc).__name__}: {exc}"[:300]})


def probe_vault() -> ProbeResult:
    """密钥库探针：只判配没配。未配是 DEGRADED（服务还能跑，但 vault
    渠道密钥与 GitHub App 凭据无法加密保存），不是 DOWN。"""
    ok = vault_configured()
    return _result("vault", OK if ok else DEGRADED,
                   detail="密钥库已配置" if ok else "GW_SECRET_KEY 未配置或短于 16 字符",
                   evidence={"configured": ok})


def probe_smtp(host: str, port: int = 25, *, timeout_s: int = DEFAULT_TIMEOUT_S) -> ProbeResult:
    """SMTP 探针：只做 TCP 连通 + 读 banner，不登录、不发信、不碰凭据。
    未配置 host → DEGRADED（证据写“未配置”，不判 DOWN、不伪造成立）。"""
    if not host:
        return _result("smtp", DEGRADED, detail="SMTP 未配置",
                       evidence={"configured": False})
    started = time.monotonic()
    try:
        with socket.create_connection((host, port), timeout=timeout_s) as sock:
            sock.settimeout(timeout_s)
            banner = sock.recv(256).decode("utf-8", "replace").strip()
        latency = (time.monotonic() - started) * 1000
        ok = banner.startswith("220")
        return _result("smtp", OK if ok else DEGRADED,
                       latency_ms=round(latency, 1),
                       detail=f"SMTP banner：{banner[:80]}" if banner else "SMTP 无 banner",
                       evidence={"host": host, "port": port, "banner_ok": ok})
    except Exception as exc:  # noqa: BLE001
        latency = (time.monotonic() - started) * 1000
        return _result("smtp", DOWN, latency_ms=round(latency, 1),
                       detail=f"SMTP 连通失败：{type(exc).__name__}",
                       evidence={"host": host, "port": port,
                                 "error": f"{type(exc).__name__}: {exc}"[:300]})


def probe_disk(path: str = "/") -> ProbeResult:
    try:
        usage = shutil.disk_usage(path)
        used_pct = 100.0 * (usage.total - usage.free) / usage.total if usage.total else 0.0
        status = classify_disk(used_pct)
        return _result("disk", status, detail=f"磁盘已用 {used_pct:.1f}%",
                       evidence={"path": path, "used_pct": round(used_pct, 1),
                                 "free_bytes": usage.free, "total_bytes": usage.total})
    except Exception as exc:  # noqa: BLE001
        return _result("disk", DEGRADED, detail=f"磁盘用量无法读取：{type(exc).__name__}",
                       evidence={"path": path, "error": str(exc)[:200]})


def probe_memory() -> ProbeResult:
    """内存水位：读 /proc/meminfo（Linux 单机部署）；读不到 → DEGRADED。"""
    try:
        fields: dict[str, int] = {}
        with open("/proc/meminfo", encoding="utf-8") as fh:
            for line in fh:
                parts = line.split(":")
                if len(parts) == 2:
                    fields[parts[0].strip()] = int(parts[1].split()[0])
        total = fields.get("MemTotal", 0)
        avail = fields.get("MemAvailable", fields.get("MemFree", 0))
        if not total:
            raise ValueError("MemTotal 缺失")
        used_pct = 100.0 * (total - avail) / total
        status = classify_memory(used_pct)
        return _result("memory", status, detail=f"内存已用 {used_pct:.1f}%",
                       evidence={"used_pct": round(used_pct, 1),
                                 "total_kib": total, "available_kib": avail})
    except Exception as exc:  # noqa: BLE001
        return _result("memory", DEGRADED, detail=f"内存用量无法读取：{type(exc).__name__}",
                       evidence={"error": str(exc)[:200]})


def probe_cert(cert_path: str) -> ProbeResult:
    """证书剩余天数：用 openssl 读本地 PEM 的 notAfter；openssl 不可用或
    文件缺失 → DEGRADED（证据写清原因，不猜天数）。"""
    if not cert_path or not os.path.isfile(cert_path):
        return _result("cert", DEGRADED, detail="证书文件未配置或不存在",
                       evidence={"configured": False})
    try:
        out = subprocess.run(
            ["openssl", "x509", "-in", cert_path, "-noout", "-enddate"],
            capture_output=True, text=True, timeout=10, check=False)
        text = (out.stdout or "").strip()
        if out.returncode != 0 or "notAfter=" not in text:
            return _result("cert", DEGRADED, detail="证书到期日无法解析",
                           evidence={"cert_path": cert_path, "openssl_rc": out.returncode})
        raw = text.split("notAfter=", 1)[1].strip()
        expiry = datetime.strptime(raw, "%b %d %H:%M:%S %Y %Z").replace(tzinfo=timezone.utc)
        days_left = (expiry - datetime.now(timezone.utc)).total_seconds() / 86400.0
        status = classify_cert(days_left)
        return _result("cert", status,
                       detail=f"证书剩余 {days_left:.1f} 天",
                       evidence={"days_left": round(days_left, 1),
                                 "expires_at": expiry.isoformat()})
    except Exception as exc:  # noqa: BLE001
        return _result("cert", DEGRADED, detail=f"证书检查失败：{type(exc).__name__}",
                       evidence={"cert_path": cert_path, "error": str(exc)[:200]})


def probe_systemd(unit: str = DEFAULT_UNIT) -> ProbeResult:
    """systemd 单元状态：systemctl is-active；无 systemctl → DEGRADED。"""
    try:
        out = subprocess.run(["systemctl", "is-active", unit],
                             capture_output=True, text=True, timeout=10, check=False)
        state = (out.stdout or "").strip() or "unknown"
        status = classify_systemd(state)
        return _result("systemd", status, detail=f"单元 {unit}：{state}",
                       evidence={"unit": unit, "state": state})
    except Exception as exc:  # noqa: BLE001
        return _result("systemd", DEGRADED,
                       detail=f"systemd 状态无法查询：{type(exc).__name__}",
                       evidence={"unit": unit, "error": str(exc)[:200]})


def probe_gateway_call(base_url: str, *, timeout_s: int = DEFAULT_TIMEOUT_S) -> ProbeResult:
    """网关调用探针：调一次轻量只读端点（/api/health 同源即可证明网关
    进程可达；真实模型调用的最小调用探测走 gateway 的 probe 接口，
    不由本探针伪造“模型能返回”）。未配 base_url → DEGRADED。"""
    if not base_url:
        return _result("gateway", DEGRADED, detail="网关地址未配置",
                       evidence={"configured": False})
    return probe_http("gateway", base_url.rstrip("/") + "/api/health",
                      timeout_s=timeout_s)


def probe_tls_expiry(host: str, port: int = 443, *,
                     timeout_s: int = DEFAULT_TIMEOUT_S) -> ProbeResult:
    """上游渠道 TLS 证书剩余天数（对公网端点）：握手失败 → DOWN；
    证书解析失败 → DEGRADED。只读对端证书，不发业务请求。"""
    if not host:
        return _result("upstream_tls", DEGRADED, detail="上游地址未配置",
                       evidence={"configured": False})
    try:
        ctx = ssl.create_default_context()
        with socket.create_connection((host, port), timeout=timeout_s) as sock:
            with ctx.wrap_socket(sock, server_hostname=host) as ssock:
                cert = ssock.getpeercert()
        raw = (cert.get("notAfter") or "") if isinstance(cert, dict) else ""
        if not raw:
            return _result("upstream_tls", DEGRADED, detail="对端证书到期日无法读取",
                           evidence={"host": host})
        expiry = datetime.strptime(raw, "%b %d %H:%M:%S %Y %Z").replace(tzinfo=timezone.utc)
        days_left = (expiry - datetime.now(timezone.utc)).total_seconds() / 86400.0
        status = classify_cert(days_left)
        return _result("upstream_tls", status,
                       detail=f"上游证书剩余 {days_left:.1f} 天",
                       evidence={"host": host, "days_left": round(days_left, 1),
                                 "expires_at": expiry.isoformat()})
    except Exception as exc:  # noqa: BLE001
        return _result("upstream_tls", DOWN,
                       detail=f"上游 TLS 握手失败：{type(exc).__name__}",
                       evidence={"host": host, "error": f"{type(exc).__name__}: {exc}"[:300]})


# -- 健康时间线 -----------------------------------------------------------------

class HealthTimeline:
    """健康时间线：只保留最近 N 次整轮检查结果（内存环形缓冲）。
    管理台只展示异常与待决（沿用 guardian.html 总览原则），本类只存
    数据、不决定展示；持久化（如需）由接线方把 to_dict() 写入 SQLite。"""

    def __init__(self, *, max_rounds: int = 1440) -> None:
        self._rounds: deque[dict] = deque(maxlen=max_rounds)

    def record(self, results: list[ProbeResult]) -> dict:
        entry = {"checked_at": _now(), "overall": overall_status(results),
                 "results": [r.to_dict() for r in results]}
        self._rounds.append(entry)
        return entry

    def latest(self) -> Optional[dict]:
        return self._rounds[-1] if self._rounds else None

    def recent(self, limit: int = 60) -> list[dict]:
        return list(self._rounds)[-limit:]

    def summary(self) -> dict:
        """最近一轮摘要；从未跑过 → status "未接通"，不谎报。"""
        last = self.latest()
        if last is None:
            return {"status": "未接通", "overall": None, "checked_at": None,
                    "counts": {}, "down": [], "degraded": []}
        results = last["results"]
        counts = {s: sum(1 for r in results if r["status"] == s) for s in STATUSES}
        return {"status": "已接通", "overall": last["overall"],
                "checked_at": last["checked_at"], "counts": counts,
                "down": [r["name"] for r in results if r["status"] == DOWN],
                "degraded": [r["name"] for r in results if r["status"] == DEGRADED]}


# -- Watchdog：每分钟一轮 -------------------------------------------------------

ProbeFn = Callable[[], ProbeResult]


class Watchdog:
    """探针调度器：持有探针函数表，每轮逐个跑；单个探针抛错只记该探针
    DOWN，不拖垮整轮。派发复用 Guardian TaskSheet 语义（见
    agents_wiring.build_watchdog_task_sheet）：目标/输出/工具/边界四要素
    齐全才派发，本类只执行、不决策。"""

    def __init__(self, probes: Optional[dict[str, ProbeFn]] = None,
                 *, timeline: Optional[HealthTimeline] = None) -> None:
        self.probes: dict[str, ProbeFn] = dict(probes or {})
        self.timeline = timeline or HealthTimeline()

    def register(self, name: str, fn: ProbeFn) -> None:
        self.probes[name] = fn

    def run_once(self) -> list[ProbeResult]:
        results: list[ProbeResult] = []
        for name, fn in self.probes.items():
            try:
                result = fn()
            except Exception as exc:  # noqa: BLE001
                result = _result(name, DOWN, detail=f"探针执行失败：{type(exc).__name__}",
                                 evidence={"error": str(exc)[:300]})
            if result.status not in STATUSES:
                result = _result(name, DOWN, detail="探针返回非法状态",
                                 evidence={"returned": str(result.status)[:100]})
            results.append(result)
        self.timeline.record(results)
        return results


def default_probes(*, base_url: str = "http://127.0.0.1:18800",
                   smtp_host: str = "", smtp_port: int = 25,
                   cert_path: str = "", unit: str = DEFAULT_UNIT,
                   upstream_host: str = "") -> dict[str, ProbeFn]:
    """运行时默认探针表（接线方按部署实际值填参；空值即“未配置”，
    探针如实报 DEGRADED，不伪造）。"""
    return {
        "homepage": lambda: probe_http("homepage", base_url.rstrip("/") + "/"),
        "api_health": lambda: probe_http("api_health", base_url.rstrip("/") + "/api/health"),
        "gateway": lambda: probe_gateway_call(base_url),
        "upstream_tls": lambda: probe_tls_expiry(upstream_host) if upstream_host
                       else _result("upstream_tls", DEGRADED, detail="上游渠道未配置",
                                    evidence={"configured": False}),
        "vault": probe_vault,
        "smtp": lambda: probe_smtp(smtp_host, smtp_port),
        "cert": lambda: probe_cert(cert_path),
        "disk": probe_disk,
        "memory": probe_memory,
        "systemd": lambda: probe_systemd(unit),
    }
