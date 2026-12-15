"""超脑 A4 防御器（Phase 1，第一步）。

职责：登录爆破检测（按 IP 与按账号双维度）、指数退避、账号锁定 +
IP 临时封禁（带 TTL）、自适应限流（按 IP/路由的令牌桶，攻击时自动收紧）、
本地 IP 信誉评分。

设计依据：design.md §4 A4、§6 审批门；封禁阈值按 Noah 的决定
（§8 附 Q3/Q8：按行业标准定）取 OWASP 认证备忘单 + NIST SP 800-63B
节流思路 + fail2ban 式递进封禁。

封禁阈值（全部是可配置常量，见 DefenseConfig；不要写死在逻辑里）：
- 单账号 10 分钟内 5 次失败登录 -> 锁定账号 30 分钟（指数退避：24 小时内
  再次锁定，锁定时长翻倍，上限 8 小时）。
- 单 IP 10 分钟内 10 次失败登录 -> 封 IP 1 小时。
- 24 小时内再次违规 -> 封 24 小时。
- 7 天内第三次违规 -> 封 7 天，并转人工复核（needs_manual_review=True，
  须 Noah 在管理台人工复核后才能提前解封；TTL 到期仍自动解封）。

硬性排除（审计发现：风险 IP Top1 是 127.0.0.1，必须修掉）：
回环 127.0.0.0/8、RFC1918 内网段（10/8、172.16/12、192.168/16）、
链路本地地址（169.254/16、fe80::/10）一律排除出风险榜：不计入 IP 维
度失败、不进信誉分、不触发 IP 封禁、不出现在 risk_top() 里。
账号维度的失败计数与源 IP 无关（账号锁看的是账号本身），仍正常计数。

本模块是纯逻辑，不碰网络、不读密钥、不发请求。时间全部经注入的
``now`` 参数传入，便于测试用假时钟；生产调用方不传 ``now`` 即用 UTC 现在。
审计：所有自动封禁 / 锁定 / 到期解封都经 ``audit_sink`` 回调出去，
由调用方写进 Guardian 的 AuditLog 哈希链（见 defense_api.py 的接线）；
不设 audit_sink 时只记在内存事件列表里，不丢信号。

依赖：只用标准库。状态在内存里（单机部署、进程内）；重启后状态清空，
这是已知限制——持久化（SQLite）是后续工作，不在此伪装成已有。
"""

from __future__ import annotations

import ipaddress
from dataclasses import dataclass, field
from datetime import datetime, timedelta, timezone
from typing import Callable, Optional

# ---------------------------------------------------------------------------
# 可配置常量（封禁阈值与限流参数：全部集中在这里，逻辑里只读配置）
# ---------------------------------------------------------------------------


@dataclass
class DefenseConfig:
    """防御器全部可调参数。改数值 = 改配置，不改逻辑；数值变更建议走审批。"""

    # -- 账号维度：失败登录计数与锁定 --
    account_fail_window: timedelta = timedelta(minutes=10)  # 10 分钟窗口
    account_fail_threshold: int = 5                          # 5 次失败即锁定
    account_lock_duration: timedelta = timedelta(minutes=30)  # 锁定 30 分钟
    account_lock_backoff_cap: timedelta = timedelta(hours=8)  # 指数退避上限 8 小时
    account_backoff_window: timedelta = timedelta(hours=24)   # 24 小时内再次锁定则翻倍

    # -- IP 维度：失败登录计数与封禁 --
    ip_fail_window: timedelta = timedelta(minutes=10)  # 10 分钟窗口
    ip_fail_threshold: int = 10                        # 10 次失败即封禁
    ip_ban_duration: timedelta = timedelta(hours=1)    # 首犯封 1 小时
    ip_repeat_ban_duration: timedelta = timedelta(hours=24)   # 24 小时内再犯封 24 小时
    ip_third_ban_duration: timedelta = timedelta(days=7)      # 7 天内第三次封 7 天
    ip_repeat_window: timedelta = timedelta(hours=24)  # “再次违规”的判定窗口
    ip_third_window: timedelta = timedelta(days=7)     # “第三次违规”的判定窗口

    # -- 蜜罐/滥用信号：同一 IP 在 ip_fail_window 内命中次数阈值 --
    # 真人永远看不到、也不会填写蜜罐字段，命中一次已属异常；阈值取 2 是给
    # 自动填充插件/代理误触留一次余量（OWASP 蜜罐实践里的误报取舍）。
    honeypot_threshold: int = 2

    # -- 自适应限流：令牌桶 --
    bucket_capacity: int = 60            # 每 IP+路由桶容量（突发上限）
    bucket_refill_per_second: float = 1.0  # 每秒补充令牌数
    tighten_factor: float = 0.25         # 攻击时收紧系数（容量与补充速率同乘）
    tighten_reputation: int = 50         # 信誉分达到该值即视为“攻击中”，收紧

    # -- 本地 IP 信誉分（0–100） --
    reputation_fail_points: int = 10     # 每次失败登录 +10
    reputation_ban_points: int = 25      # 每次被封禁 +25
    reputation_decay_per_hour: int = 1   # 无新失败时每小时 -1（自然衰减）
    reputation_max: int = 100

    # -- allowlist：Noah 的 IP（可配置；默认空，不硬编码任何真实 IP） --
    # 生产配置从环境变量 / 部署配置注入，形如 ["203.0.113.10", "2001:db8::/32"]。
    allowlist: tuple[str, ...] = ()

    def __post_init__(self) -> None:
        if self.account_fail_threshold <= 0 or self.ip_fail_threshold <= 0:
            raise ValueError("失败阈值必须是正数")
        if self.honeypot_threshold <= 0:
            raise ValueError("蜜罐阈值必须是正数")
        if not 0 < self.tighten_factor <= 1:
            raise ValueError("收紧系数须在 (0, 1] 内")


# 默认配置实例（调用方一般直接用这个，或按部署需要覆盖个别字段）。
DEFAULT_CONFIG = DefenseConfig()


# ---------------------------------------------------------------------------
# 内部地址判定（回环 / RFC1918 / 链路本地：一律排除出风险榜）
# ---------------------------------------------------------------------------

# ipaddress 模块的 is_private 在不同版本下对 127.0.0.0/8、169.254/16 等
# 覆盖并不稳定，因此用显式网段判定，不依赖 is_private 的版本行为。
_INTERNAL_NETWORKS = (
    ipaddress.ip_network("127.0.0.0/8"),     # 回环
    ipaddress.ip_network("10.0.0.0/8"),      # RFC1918
    ipaddress.ip_network("172.16.0.0/12"),   # RFC1918
    ipaddress.ip_network("192.168.0.0/16"),  # RFC1918
    ipaddress.ip_network("169.254.0.0/16"),  # IPv4 链路本地
    ipaddress.ip_network("fe80::/10"),      # IPv6 链路本地
    ipaddress.ip_network("::1/128"),        # IPv6 回环
)


def is_internal_ip(ip: str) -> bool:
    """该 IP 是否属于排除范围（回环 / RFC1918 / 链路本地）。"""
    try:
        addr = ipaddress.ip_address(ip.strip())
    except ValueError:
        # 解析不出的 IP 不当作内部地址；调用方应先做输入校验。
        return False
    return any(addr in net for net in _INTERNAL_NETWORKS)


def _parse_ip_networks(entries: tuple[str, ...]) -> list:
    networks = []
    for entry in entries:
        entry = entry.strip()
        if not entry:
            continue
        try:
            networks.append(ipaddress.ip_network(entry, strict=False))
        except ValueError:
            # allowlist 里写错的条目直接报错，不静默跳过（配错 allowlist 很危险）。
            raise ValueError(f"allowlist 条目无效：{entry!r}")
    return networks


# ---------------------------------------------------------------------------
# 状态记录
# ---------------------------------------------------------------------------


@dataclass
class BanRecord:
    """一条 IP 封禁：带 TTL，到期自动解封。"""

    ip: str
    reason: str
    until: datetime
    level: int = 1  # 1=首犯 1h；2=24h 内再犯 24h；3=7 天内第三次 7 天
    needs_manual_review: bool = False
    created_at: datetime = field(default_factory=lambda: datetime.now(timezone.utc))

    def is_expired(self, now: datetime) -> bool:
        return now >= self.until


@dataclass
class AccountLock:
    """一次账号锁定：带 TTL，到期自动解锁。"""

    account: str
    until: datetime
    consecutive_locks: int = 1  # 24 小时内的连续锁定次数（指数退避用）
    created_at: datetime = field(default_factory=lambda: datetime.now(timezone.utc))

    def is_expired(self, now: datetime) -> bool:
        return now >= self.until


@dataclass
class _IpReputation:
    score: int = 0
    last_updated: Optional[datetime] = None


@dataclass
class _TokenBucket:
    tokens: float
    last_refill: datetime


# 审计事件（经 audit_sink 交给调用方写进 AuditLog；字段与 AuditLog 对齐）。
AuditSink = Callable[[dict], None]


# ---------------------------------------------------------------------------
# 防御引擎
# ---------------------------------------------------------------------------


class DefenseEngine:
    """爆破检测 + 封禁 / 锁定 + 自适应限流 + 本地 IP 信誉。

    用法（生产接线见 defense_api.py）：
        engine = DefenseEngine(config=DefenseConfig(allowlist=(... ,)))
        engine.attach_audit(lambda event: audit_log.append(...))
        engine.record_login_failure(ip=..., account=..., now=...)
        engine.is_ip_blocked(ip) / engine.is_account_locked(account)
    """

    def __init__(self, config: DefenseConfig | None = None,
                 audit_sink: AuditSink | None = None) -> None:
        self.config = config or DefenseConfig()
        self._allowlist = _parse_ip_networks(self.config.allowlist)
        self._audit_sink = audit_sink
        # 失败时间线（滑动窗口计数用）
        self._account_failures: dict[str, list[datetime]] = {}
        self._ip_failures: dict[str, list[datetime]] = {}
        # 生效中的封禁 / 锁定
        self._ip_bans: dict[str, BanRecord] = {}
        self._account_locks: dict[str, AccountLock] = {}
        # 违规历史（递进封禁判定用：每次封禁记一条）
        self._ip_violation_history: dict[str, list[datetime]] = {}
        self._account_lock_history: dict[str, list[datetime]] = {}
        # 信誉分与令牌桶
        self._reputation: dict[str, _IpReputation] = {}
        self._buckets: dict[tuple[str, str], _TokenBucket] = {}
        # 内存事件列表（未接审计时也不丢信号；最近 1000 条）
        self.events: list[dict] = []

    # -- 内部工具 ----------------------------------------------------------

    @staticmethod
    def _now(now: Optional[datetime]) -> datetime:
        moment = now or datetime.now(timezone.utc)
        if moment.tzinfo is None:
            moment = moment.replace(tzinfo=timezone.utc)
        return moment

    def _emit(self, event: dict) -> None:
        self.events.append(event)
        if len(self.events) > 1000:
            self.events = self.events[-1000:]
        if self._audit_sink is not None:
            self._audit_sink(event)

    def attach_audit(self, sink: AuditSink) -> None:
        """接上审计落盘（Guardian AuditLog.append 的包装）。"""
        self._audit_sink = sink

    def is_allowlisted(self, ip: str) -> bool:
        """Noah 的 IP（allowlist）：永不封禁、不限流。"""
        try:
            addr = ipaddress.ip_address(ip.strip())
        except ValueError:
            return False
        return any(addr in net for net in self._allowlist)

    @staticmethod
    def _prune(failures: list[datetime], window_start: datetime) -> list[datetime]:
        return [t for t in failures if t >= window_start]

    # -- 失败登录记录（爆破检测入口） ---------------------------------------

    def record_login_failure(self, *, ip: str, account: str,
                             now: Optional[datetime] = None) -> dict:
        """记一次失败登录；达到阈值即触发锁定 / 封禁。

        返回本次触发的动作摘要：{"account_locked": bool, "ip_banned": bool,
        "ban": BanRecord | None, "lock": AccountLock | None}。
        内部 IP 只走账号维度（不进 IP 维度、不加信誉分、不触发 IP 封禁）。
        allowlist IP 不触发任何动作。"""
        moment = self._now(now)
        result: dict = {"account_locked": False, "ip_banned": False,
                        "ban": None, "lock": None}
        if self.is_allowlisted(ip):
            return result

        # -- 账号维度（与源 IP 无关） --
        if not self.is_account_locked(account, now=moment):
            history = self._prune(
                self._account_failures.get(account, []),
                moment - self.config.account_fail_window)
            history.append(moment)
            self._account_failures[account] = history
            if len(history) >= self.config.account_fail_threshold:
                lock = self._lock_account(account, moment)
                result["account_locked"] = True
                result["lock"] = lock
                self._account_failures[account] = []

        # -- IP 维度（内部地址跳过：不出风险榜、不封禁） --
        if not is_internal_ip(ip) and not self.is_ip_blocked(ip, now=moment):
            history = self._prune(
                self._ip_failures.get(ip, []),
                moment - self.config.ip_fail_window)
            history.append(moment)
            self._ip_failures[ip] = history
            self._add_reputation(ip, self.config.reputation_fail_points, moment)
            if len(history) >= self.config.ip_fail_threshold:
                ban = self._ban_ip(ip, "登录失败超过阈值", moment)
                result["ip_banned"] = True
                result["ban"] = ban
                self._ip_failures[ip] = []
        return result

    def record_login_success(self, *, ip: str, account: str,
                             now: Optional[datetime] = None) -> None:
        """一次成功登录：清掉该账号与该 IP 的失败计数（避免旧失败攒着误触发）。"""
        moment = self._now(now)
        self._account_failures.pop(account, None)
        if not is_internal_ip(ip):
            self._ip_failures.pop(ip, None)
            self._add_reputation(ip, -self.config.reputation_fail_points, moment)

    # -- 非登录类滥用信号（蜜罐命中 / 扫描器探测） --------------------------

    def record_abuse_signal(self, *, ip: str, reason: str,
                            now: Optional[datetime] = None) -> dict:
        """记一次非登录类强信号（如注册表单蜜罐被填写）。

        与登录失败共用 IP 失败窗口与封禁阶梯（首犯 1h → 24h → 7 天），
        不做账号维度。内部 IP、allowlist 与非法 IP 一律不入账（不误封不可解对象）。
        返回 ``{"counted": bool, "ip_banned": bool, "ban": BanRecord | None}``。
        """
        moment = self._now(now)
        result: dict = {"counted": False, "ip_banned": False, "ban": None}
        if not ip:
            return result
        try:
            ipaddress.ip_address(ip.strip())
        except ValueError:
            # 非法 IP（如测试夹具的 "testclient"）无法封禁也无从解封，不入账。
            return result
        if is_internal_ip(ip) or self.is_allowlisted(ip):
            return result
        if self.is_ip_blocked(ip, now=moment):
            result["counted"] = True
            return result
        history = self._prune(
            self._ip_failures.get(ip, []),
            moment - self.config.ip_fail_window)
        history.append(moment)
        self._ip_failures[ip] = history
        result["counted"] = True
        self._add_reputation(ip, self.config.reputation_fail_points, moment)
        if len(history) >= self.config.honeypot_threshold:
            ban = self._ban_ip(ip, reason, moment)
            result["ip_banned"] = True
            result["ban"] = ban
            self._ip_failures[ip] = []
        return result

    # -- 账号锁定（指数退避） -----------------------------------------------

    def _lock_account(self, account: str, moment: datetime) -> AccountLock:
        prior = self._account_lock_history.get(account, [])
        recent = [t for t in prior
                  if t >= moment - self.config.account_backoff_window]
        consecutive = len(recent) + 1
        # 指数退避：基础 30 分钟，每多一次连续锁定翻倍，上限 8 小时。
        duration = self.config.account_lock_duration * (2 ** (consecutive - 1))
        if duration > self.config.account_lock_backoff_cap:
            duration = self.config.account_lock_backoff_cap
        lock = AccountLock(account=account, until=moment + duration,
                           consecutive_locks=consecutive, created_at=moment)
        self._account_locks[account] = lock
        self._account_lock_history.setdefault(account, []).append(moment)
        self._emit({"action": "account_lock", "target": f"account:{account}",
                    "result": "success",
                    "reason_code": "ACCOUNT_LOCKED",
                    "detail": f"锁定 {duration}（10 分钟内失败达阈值；"
                              f"24 小时内第 {consecutive} 次锁定）",
                    "until": lock.until.isoformat(), "actor": "superbrain-defense"})
        return lock

    def is_account_locked(self, account: str,
                          now: Optional[datetime] = None) -> bool:
        moment = self._now(now)
        lock = self._account_locks.get(account)
        if lock is None:
            return False
        if lock.is_expired(moment):
            del self._account_locks[account]
            self._emit({"action": "account_unlock_expired",
                        "target": f"account:{account}", "result": "success",
                        "reason_code": "LOCK_TTL_EXPIRED",
                        "detail": "锁定时长到期，自动解锁",
                        "actor": "superbrain-defense"})
            return False
        return True

    def unlock_account(self, account: str, *, by: str,
                       now: Optional[datetime] = None) -> bool:
        """人工提前解锁（须 Noah 审批，调用方校验审批人；by 记进审计）。"""
        self._now(now)
        if account not in self._account_locks:
            return False
        del self._account_locks[account]
        self._account_failures.pop(account, None)
        self._emit({"action": "account_unlock_manual",
                    "target": f"account:{account}", "result": "success",
                    "reason_code": "MANUAL_UNLOCK",
                    "detail": f"人工提前解锁，操作人 {by}",
                    "actor": "superbrain-defense"})
        return True

    # -- IP 封禁（fail2ban 式递进） ------------------------------------------

    def _ban_ip(self, ip: str, reason: str, moment: datetime) -> BanRecord:
        history = self._ip_violation_history.get(ip, [])
        in_24h = [t for t in history if t >= moment - self.config.ip_repeat_window]
        in_7d = [t for t in history if t >= moment - self.config.ip_third_window]
        # 本次是 7 天内第 3 次（含本次）-> 7 天 + 人工复核；
        # 24 小时内第 2 次（含本次）-> 24 小时；否则首犯 1 小时。
        if len(in_7d) + 1 >= 3:
            duration, level, review = (self.config.ip_third_ban_duration, 3, True)
        elif len(in_24h) + 1 >= 2:
            duration, level, review = (self.config.ip_repeat_ban_duration, 2, False)
        else:
            duration, level, review = (self.config.ip_ban_duration, 1, False)
        ban = BanRecord(ip=ip, reason=reason, until=moment + duration,
                        level=level, needs_manual_review=review,
                        created_at=moment)
        self._ip_bans[ip] = ban
        self._ip_violation_history.setdefault(ip, []).append(moment)
        self._add_reputation(ip, self.config.reputation_ban_points, moment)
        self._emit({"action": "ip_ban", "target": f"ip:{ip}",
                    "result": "success",
                    "reason_code": "IP_BANNED_LEVEL_%d" % level,
                    "detail": f"{reason}；封禁 {duration}（第 {level} 级）"
                              + ("；转人工复核" if review else ""),
                    "until": ban.until.isoformat(), "actor": "superbrain-defense"})
        return ban

    def ban_ip_manual(self, ip: str, *, reason: str, duration: timedelta,
                      by: str, now: Optional[datetime] = None) -> Optional[BanRecord]:
        """人工封禁（须 Noah 审批，调用方校验审批人）。内部 IP 与 allowlist 拒绝封禁。"""
        moment = self._now(now)
        if is_internal_ip(ip) or self.is_allowlisted(ip):
            return None
        ban = BanRecord(ip=ip, reason=f"人工封禁（{by}）：{reason}",
                        until=moment + duration, level=0,
                        needs_manual_review=False, created_at=moment)
        self._ip_bans[ip] = ban
        self._ip_violation_history.setdefault(ip, []).append(moment)
        self._add_reputation(ip, self.config.reputation_ban_points, moment)
        self._emit({"action": "ip_ban_manual", "target": f"ip:{ip}",
                    "result": "success", "reason_code": "IP_BANNED_MANUAL",
                    "detail": f"人工封禁 {duration}，操作人 {by}",
                    "until": ban.until.isoformat(), "actor": "superbrain-defense"})
        return ban

    def is_ip_blocked(self, ip: str, now: Optional[datetime] = None) -> bool:
        moment = self._now(now)
        if self.is_allowlisted(ip):
            return False
        ban = self._ip_bans.get(ip)
        if ban is None:
            return False
        if ban.is_expired(moment):
            del self._ip_bans[ip]
            self._emit({"action": "ip_unban_expired", "target": f"ip:{ip}",
                        "result": "success", "reason_code": "BAN_TTL_EXPIRED",
                        "detail": "封禁到期，自动解封",
                        "actor": "superbrain-defense"})
            return False
        return True

    def unban_ip(self, ip: str, *, by: str,
                 now: Optional[datetime] = None) -> bool:
        """人工提前解封（须 Noah 审批；7 天级封禁须人工复核，调用方校验）。"""
        self._now(now)
        if ip not in self._ip_bans:
            return False
        del self._ip_bans[ip]
        self._ip_failures.pop(ip, None)
        self._emit({"action": "ip_unban_manual", "target": f"ip:{ip}",
                    "result": "success", "reason_code": "MANUAL_UNBAN",
                    "detail": f"人工提前解封，操作人 {by}",
                    "actor": "superbrain-defense"})
        return True

    def purge_expired(self, now: Optional[datetime] = None) -> dict:
        """扫一遍到期封禁 / 锁定，全部自动解封并记审计；返回解封清单。

        供定时任务调用（每分钟一次即可）；is_ip_blocked / is_account_locked
        本身也会在访问时惰性解封，purge 是为了让解封不依赖下一次访问。"""
        moment = self._now(now)
        unbanned, unlocked = [], []
        for ip in list(self._ip_bans):
            if self._ip_bans[ip].is_expired(moment):
                del self._ip_bans[ip]
                unbanned.append(ip)
                self._emit({"action": "ip_unban_expired", "target": f"ip:{ip}",
                            "result": "success",
                            "reason_code": "BAN_TTL_EXPIRED",
                            "detail": "封禁到期，自动解封（定时清理）",
                            "actor": "superbrain-defense"})
        for account in list(self._account_locks):
            if self._account_locks[account].is_expired(moment):
                del self._account_locks[account]
                unlocked.append(account)
                self._emit({"action": "account_unlock_expired",
                            "target": f"account:{account}", "result": "success",
                            "reason_code": "LOCK_TTL_EXPIRED",
                            "detail": "锁定时长到期，自动解锁（定时清理）",
                            "actor": "superbrain-defense"})
        return {"unbanned_ips": unbanned, "unlocked_accounts": unlocked}

    # -- 本地 IP 信誉分 ------------------------------------------------------

    def _add_reputation(self, ip: str, delta: int, moment: datetime) -> None:
        if is_internal_ip(ip):
            return  # 内部地址不进信誉分
        rep = self._reputation.setdefault(ip, _IpReputation())
        rep.score = max(0, min(self.config.reputation_max,
                               rep.score + delta))
        rep.last_updated = moment

    def reputation_score(self, ip: str,
                         now: Optional[datetime] = None) -> int:
        """当前信誉分（0–100，越高越可疑）；内部地址恒为 0。"""
        moment = self._now(now)
        if is_internal_ip(ip):
            return 0
        rep = self._reputation.get(ip)
        if rep is None or rep.last_updated is None:
            return 0
        hours = max(0.0, (moment - rep.last_updated).total_seconds() / 3600)
        decayed = rep.score - int(hours) * self.config.reputation_decay_per_hour
        return max(0, decayed)

    def risk_top(self, n: int = 10,
                 now: Optional[datetime] = None) -> list[dict]:
        """风险 IP 榜（只含外部 IP，按信誉分降序）。内部地址永不出现——
        审计发现的“Top1 是 127.0.0.1”即由此修复。"""
        moment = self._now(now)
        rows = []
        for ip in self._reputation:
            if is_internal_ip(ip):
                continue
            score = self.reputation_score(ip, now=moment)
            if score <= 0:
                continue
            ban = self._ip_bans.get(ip)
            rows.append({
                "ip": ip,
                "reputation": score,
                "banned": bool(ban and not ban.is_expired(moment)),
                "ban_level": ban.level if ban else 0,
                "needs_manual_review": bool(ban and ban.needs_manual_review),
            })
        rows.sort(key=lambda r: (-r["reputation"], r["ip"]))
        return rows[:n]

    # -- 自适应限流（令牌桶，按 IP/路由） -------------------------------------

    def allow_request(self, *, ip: str, route: str = "default",
                      now: Optional[datetime] = None) -> bool:
        """令牌桶：有令牌放行并扣 1，无令牌拒绝。内部 IP 与 allowlist 不限流
        （本地流量是受信的；边缘限流在 Nginx 层做）。信誉分达到阈值时
        该 IP 的桶自动收紧（容量与补充速率同乘 tighten_factor）。"""
        moment = self._now(now)
        if is_internal_ip(ip) or self.is_allowlisted(ip):
            return True
        tightened = self.reputation_score(ip, now=moment) >= self.config.tighten_reputation
        capacity = float(self.config.bucket_capacity)
        refill = self.config.bucket_refill_per_second
        if tightened:
            capacity *= self.config.tighten_factor
            refill *= self.config.tighten_factor
        key = (ip, route)
        bucket = self._buckets.get(key)
        if bucket is None:
            bucket = _TokenBucket(tokens=capacity, last_refill=moment)
            self._buckets[key] = bucket
        else:
            elapsed = max(0.0, (moment - bucket.last_refill).total_seconds())
            bucket.tokens = min(capacity, bucket.tokens + elapsed * refill)
            bucket.last_refill = moment
            # 收紧后若桶里令牌超过新容量，直接压到新容量。
            if bucket.tokens > capacity:
                bucket.tokens = capacity
        if bucket.tokens >= 1:
            bucket.tokens -= 1
            return True
        return False

    # -- 给安全守护子智能体的真实状态 ----------------------------------------

    def status_snapshot(self, now: Optional[datetime] = None) -> dict:
        """安全守护子智能体读取的真实状态（全部来自本引擎的实测数据，
        不是静态文案；其他子智能体没有数据源，继续标“未接通”）。"""
        moment = self._now(now)
        active_bans = [b for b in self._ip_bans.values()
                       if not b.is_expired(moment)]
        active_locks = [lk for lk in self._account_locks.values()
                        if not lk.is_expired(moment)]
        return {
            "connected": True,
            "source": "superbrain-defense (DefenseEngine)",
            "active_ip_bans": len(active_bans),
            "active_account_locks": len(active_locks),
            "manual_review_pending": sum(
                1 for b in active_bans if b.needs_manual_review),
            "risk_top": self.risk_top(5, now=moment),
            "events_recorded": len(self.events),
            "at": moment.isoformat(),
        }
