"""超脑告警 A8：健康时间线、去重、升级、误报反馈、邮件通道。

设计依据：``~/workspace/marguerite-superbrain/design.md`` §4 A8、§5、§6；
复用 Guardian ``server/app/guardian/security_ops.py`` 的 Alert 语义
（去重键 = 环境 + 服务 + 告警名 + 区域，绝不用时间戳；
10 分钟未确认即升级；三档路由 page / ticket / info），
在此基础上补设计稿要求的三点：

1. 健康时间线与告警去重——同一根因 1 小时内只发一次；
2. 升级路径——值班摘要 → 即时通道（邮件，Noah 已定）→ Noah 人工；
3. 误报反馈——Noah 点“误报”后规则自动降档并记录。

邮件通道与诚实前提
------------------
发信走仓库现有基础设施的同一口径：配置唯一读取口是
``app.config.mail_settings()`` / ``app.config.mail_status()``
（``MT_MAIL_MODE`` 默认 ``sandbox``，``delivers_mail`` 只在
``mode == "smtp"`` 且 SMTP 配齐时为真；SMTP 发送本身沿用
``app.extended.send_email`` 的 ``smtplib.SMTP + STARTTLS + login``
模式）。本模块不直接 import 那些模块——纯逻辑层只接受注入的
配置字典，便于隔离测试；接线层见 ``alerts_api.py``。

沙箱诚实规则（不可违反）：``MT_MAIL_MODE`` 不是 ``smtp``，或 SMTP
未配齐时，``MailChannel.send()`` **不尝试建连、不返回已发送**，
返回 ``delivered=False``，``reason`` 为 ``MAIL_SANDBOX_NOT_DELIVERED``
或 ``SMTP_NOT_CONFIGURED``；调用方必须把该状态原样展示为“未发出”，
绝不写成“已发送”。上线前置条件见 ``REPORT.md``。

本模块纯标准库：不发网络（除 ``MailChannel`` 在 smtp 模式下按注入
配置建连外）、不读密钥明文、不写磁盘。密钥值永不进日志与返回值。
"""

from __future__ import annotations

import smtplib
from dataclasses import dataclass, field
from datetime import datetime, timedelta, timezone
from email.message import EmailMessage
from enum import Enum
from typing import Optional

# -- 与 security_ops.Alert 对齐的三档严重度 -----------------------------------

class AlertSeverity(str, Enum):
    PAGE = "page"      # 值得半夜叫醒：支付失败、数据损坏、鉴权宕机、>10% 请求 500
    TICKET = "ticket"  # 消息通道一小时内响应
    INFO = "info"      # 只记日志、每天一封晨报


# 同一根因的去重窗口：设计稿 §4 A8（1 小时内只发一次）。
DEDUP_WINDOW = timedelta(hours=1)
# Guardian 既有口径：10 分钟未确认即升级（security_ops.ESCALATION_MINUTES）。
ESCALATION_MINUTES = 10
# ticket 级告警未确认满此时长后升级为即时通道（与 10 分钟口径一致）。
TICKET_ESCALATION = timedelta(minutes=ESCALATION_MINUTES)


def dedup_key(*, env: str = "prod", service: str, name: str,
              region: str = "default") -> str:
    """去重键：环境 + 服务 + 告警名 + 区域。绝不用时间戳。"""
    return f"{env}|{service}|{name}|{region}"


def _parse_ts(value: str) -> datetime:
    parsed = datetime.fromisoformat(value)
    if parsed.tzinfo is None:
        parsed = parsed.replace(tzinfo=timezone.utc)
    return parsed


def _now() -> datetime:
    return datetime.now(timezone.utc)


# -- 健康时间线 -----------------------------------------------------------------

@dataclass
class HealthEvent:
    """探针/检查写入健康时间线的一条记录（只展示异常与待决，正常折叠）。"""

    service: str
    status: str  # OK / DEGRADED / DOWN
    evidence: str = ""
    created_at: str = field(default_factory=lambda: _now().isoformat())

    def is_abnormal(self) -> bool:
        return self.status in ("DEGRADED", "DOWN")


# -- 告警记录与去重 --------------------------------------------------------------

@dataclass
class AlertRecord:
    """一条超脑告警。``root_cause`` 为空时默认等于去重键。"""

    name: str
    service: str
    severity: AlertSeverity = AlertSeverity.INFO
    env: str = "prod"
    region: str = "default"
    root_cause: str = ""
    runbook: str = ""
    owner: str = "noah"
    created_at: str = field(default_factory=lambda: _now().isoformat())
    acknowledged_at: Optional[str] = None
    # 去重计数：窗口内被压住的重复次数（不含首次）。
    suppressed_count: int = 0
    # 本条实际发出的通道（digest / email / none），诚实记录。
    delivered_via: str = "none"
    delivery_reason: str = ""

    def __post_init__(self) -> None:
        if not self.root_cause:
            self.root_cause = self.key()

    def key(self) -> str:
        return dedup_key(env=self.env, service=self.service,
                         name=self.name, region=self.region)

    def acknowledge(self, *, by: str = "noah",
                    now: Optional[datetime] = None) -> None:
        self.acknowledged_at = (now or _now()).isoformat()

    def needs_escalation(self, *, now: Optional[datetime] = None) -> bool:
        """10 分钟未确认即升级；已确认的不升级。"""
        if self.acknowledged_at is not None:
            return False
        moment = now or _now()
        return (moment - _parse_ts(self.created_at)) >= TICKET_ESCALATION


@dataclass
class DispatchDecision:
    """一次派发的结果。``action`` 只取诚实值，绝不把未发出写成已发送。"""

    action: str  # sent | suppressed_duplicate | queued_digest | not_delivered | failed
    alert_key: str
    channel: str  # email / digest / none
    delivered: bool
    reason: str = ""
    detail: str = ""


class AlertStore:
    """告警内存库：健康时间线 + 去重 + 升级判定 + 误报反馈。

    注意：本 lane 只实现内存态。跨重启持久化（SQLite 表 + 迁移）是
    接线待办，见 REPORT.md；不要把内存态当成已落库。
    """

    def __init__(self) -> None:
        self.timeline: list[HealthEvent] = []
        self.alerts: list[AlertRecord] = []
        # 根因 -> 最近一次“发出”的时间（去重窗口的锚点）。
        self._last_sent: dict[str, datetime] = {}
        # 误报反馈记录：每条含根因、降档前后、操作人与时间。
        self.false_positive_log: list[dict] = []
        # 根因 -> 当前降档后的严重度（误报反馈产生）。
        self.demoted_severity: dict[str, AlertSeverity] = {}

    # -- 健康时间线 --
    def record_health(self, event: HealthEvent) -> HealthEvent:
        self.timeline.append(event)
        return event

    def abnormal_timeline(self, *, limit: int = 100) -> list[HealthEvent]:
        """总览原则：只展示异常与待决，正常状态折叠。"""
        return [e for e in self.timeline if e.is_abnormal()][-limit:]

    # -- 去重 --
    def should_send(self, alert: AlertRecord,
                    *, now: Optional[datetime] = None) -> bool:
        """同一根因 1 小时内只发一次。窗口内返回 False（调用方计 suppressed）。"""
        moment = now or _now()
        last = self._last_sent.get(alert.root_cause)
        if last is None:
            return True
        return (moment - last) >= DEDUP_WINDOW

    def mark_sent(self, alert: AlertRecord,
                  *, now: Optional[datetime] = None) -> None:
        self._last_sent[alert.root_cause] = now or _now()

    def ingest(self, alert: AlertRecord,
               *, now: Optional[datetime] = None) -> DispatchDecision:
        """收一条告警：先做误报降档，再做去重；返回是否应继续派发。

        去重窗口内的重复不丢弃：计入首次那条的 ``suppressed_count``，
        决策为 ``suppressed_duplicate``。
        """
        moment = now or _now()
        demoted = self.demoted_severity.get(alert.root_cause)
        if demoted is not None and demoted != alert.severity:
            alert.severity = demoted
        if not self.should_send(alert, now=moment):
            for existing in reversed(self.alerts):
                if existing.root_cause == alert.root_cause:
                    existing.suppressed_count += 1
                    break
            return DispatchDecision(
                action="suppressed_duplicate", alert_key=alert.key(),
                channel="none", delivered=False,
                reason="DEDUP_WINDOW",
                detail="同一根因 1 小时内已发出，本次只计数、不重发。")
        self.alerts.append(alert)
        self.mark_sent(alert, now=moment)
        return DispatchDecision(
            action="queued_digest", alert_key=alert.key(), channel="digest",
            delivered=False, reason="",
            detail="已收录，待按升级路径决定通道（见 escalate()/dispatch()）。")

    # -- 升级路径：值班摘要 → 即时通道（邮件）→ Noah 人工 --
    def escalation_channel(self, alert: AlertRecord,
                           *, now: Optional[datetime] = None) -> str:
        """决定一条告警此刻应走的通道。

        - page：立即走即时通道（邮件）；
        - ticket：未确认满 10 分钟 → 即时通道，否则只进值班摘要；
        - info：只进值班摘要（每天一封晨报），不走即时通道。
        """
        moment = now or _now()
        if alert.severity == AlertSeverity.PAGE:
            return "email"
        if alert.severity == AlertSeverity.TICKET:
            return "email" if alert.needs_escalation(now=moment) else "digest"
        return "digest"

    def due_escalations(self, *, now: Optional[datetime] = None) -> list[AlertRecord]:
        """当前应升级到即时通道、且尚未确认的告警（供定时任务扫描）。"""
        moment = now or _now()
        return [a for a in self.alerts
                if a.acknowledged_at is None
                and self.escalation_channel(a, now=moment) == "email"
                and a.delivered_via != "email"]

    def unacknowledged(self) -> list[AlertRecord]:
        return [a for a in self.alerts if a.acknowledged_at is None]

    def morning_digest(self, *, now: Optional[datetime] = None) -> dict:
        """每天一封晨报的内容（沉默纪律：平时只报异常与待决）。"""
        unacked = self.unacknowledged()
        suppressed_total = sum(a.suppressed_count for a in self.alerts)
        return {
            "generated_at": (now or _now()).isoformat(),
            "unacknowledged": len(unacked),
            "suppressed_duplicates": suppressed_total,
            "abnormal_timeline": len(self.abnormal_timeline()),
            "false_positive_feedback": len(self.false_positive_log),
            "items": [
                {"key": a.key(), "name": a.name, "service": a.service,
                 "severity": a.severity.value, "root_cause": a.root_cause,
                 "created_at": a.created_at,
                 "suppressed_count": a.suppressed_count,
                 "delivered_via": a.delivered_via}
                for a in unacked
            ],
        }

    # -- 误报反馈 --
    def mark_false_positive(self, *, root_cause: str, by: str = "noah",
                            note: str = "",
                            now: Optional[datetime] = None) -> dict:
        """Noah 点“误报”：该根因的规则自动降档一级并记录。

        page → ticket，ticket → info，info 保持 info（已是最低档）。
        降档只影响此后新收的同根因告警，不改写已发出的历史记录。
        """
        moment = now or _now()
        current = self.demoted_severity.get(root_cause)
        if current is None:
            # 以该根因最近一条告警的严重度为起点；无历史则从 page 起降。
            recent = [a for a in reversed(self.alerts)
                      if a.root_cause == root_cause]
            current = recent[0].severity if recent else AlertSeverity.PAGE
        order = [AlertSeverity.PAGE, AlertSeverity.TICKET, AlertSeverity.INFO]
        idx = order.index(current)
        new = order[min(idx + 1, len(order) - 1)]
        self.demoted_severity[root_cause] = new
        entry = {
            "root_cause": root_cause, "by": by,
            "from_severity": current.value, "to_severity": new.value,
            "note": note, "at": moment.isoformat(),
        }
        self.false_positive_log.append(entry)
        return entry


# -- 邮件通道 --------------------------------------------------------------------

@dataclass
class DeliveryResult:
    delivered: bool
    mode: str  # sandbox / smtp / invalid
    reason: str  # 机器可读码：SENT / MAIL_SANDBOX_NOT_DELIVERED / SMTP_NOT_CONFIGURED / SMTP_SEND_FAILED
    detail: str = ""


def delivers_mail(mail_status: dict) -> bool:
    """与 ``app.config.mail_status()`` 同口径：只有 smtp 且配齐才真投递。"""
    return bool(mail_status.get("delivers_mail"))


class MailChannel:
    """告警即时通道（邮件）。

    ``settings`` 结构与 ``app.config.mail_settings()`` 一致：
    ``{"mode": "sandbox"|"smtp", "smtp": {"host","port","tls",
    "username","password","from_address"}}``。
    密码只在 smtp 建连那一刻使用，永不记录、永不返回。
    """

    def __init__(self, settings: dict) -> None:
        self.settings = settings

    @property
    def mode(self) -> str:
        return str(self.settings.get("mode", "sandbox")).strip().lower()

    def status(self) -> dict:
        """脱敏状态（绝不含密码）：供管理台如实展示“能发 / 不能发”。"""
        smtp = self.settings.get("smtp") or {}
        missing = [label for key, label in
                   (("host", "SMTP_HOST"), ("port", "SMTP_PORT"),
                    ("from_address", "SMTP_FROM"))
                   if not str(smtp.get(key) or "").strip()]
        mode_valid = self.mode in ("sandbox", "smtp")
        ready = mode_valid and (self.mode == "sandbox" or not missing)
        return {
            "mode": self.mode,
            "mode_valid": mode_valid,
            "ready": ready,
            "delivers_mail": self.mode == "smtp" and ready,
            "missing": missing,
            "detail": ("沙箱邮件模式：不会真实投递；生产请设 MT_MAIL_MODE=smtp"
                       if self.mode == "sandbox" else
                       ("SMTP 未配置：缺少 " + "、".join(missing) if missing
                        else "SMTP 已配置")),
        }

    def send(self, *, to: str, subject: str, body_text: str,
             body_html: Optional[str] = None) -> DeliveryResult:
        """发一封告警邮件。沙箱下如实返回未发出，绝不伪造已发送。"""
        st = self.status()
        if not st["mode_valid"]:
            return DeliveryResult(False, self.mode, "SMTP_NOT_CONFIGURED",
                                  f"MT_MAIL_MODE={self.mode!r} 无效；只支持 sandbox 或 smtp")
        if not st["delivers_mail"]:
            if self.mode == "sandbox":
                return DeliveryResult(
                    False, "sandbox", "MAIL_SANDBOX_NOT_DELIVERED",
                    "沙箱邮件模式：未真实投递（MT_MAIL_MODE=sandbox）。"
                    "上线前置：MT_MAIL_MODE=smtp + 已验证的 SMTP。")
            return DeliveryResult(False, "smtp", "SMTP_NOT_CONFIGURED",
                                  "SMTP 未配置：缺少 " + "、".join(st["missing"]))
        smtp_cfg = self.settings["smtp"]
        message = EmailMessage()
        message["Subject"] = subject
        message["From"] = smtp_cfg["from_address"]
        message["To"] = to
        message.set_content(body_text)
        if body_html:
            message.add_alternative(body_html, subtype="html")
        try:
            with smtplib.SMTP(str(smtp_cfg["host"]),
                              int(str(smtp_cfg["port"])), timeout=10) as smtp:
                if str(smtp_cfg.get("tls", "true")).lower() == "true":
                    smtp.starttls()
                username = str(smtp_cfg.get("username") or "")
                if username:
                    smtp.login(username, str(smtp_cfg.get("password") or ""))
                smtp.send_message(message)
        except (OSError, smtplib.SMTPException) as exc:
            return DeliveryResult(False, "smtp", "SMTP_SEND_FAILED",
                                  f"SMTP 发送失败：{type(exc).__name__}（详见服务端日志）")
        return DeliveryResult(True, "smtp", "SENT", "已通过 SMTP 投递")


def render_alert_email(alert: AlertRecord, *, base_url: str = "") -> dict:
    """告警邮件渲染（纯文本 + HTML，不含任何密钥）。"""
    subject = f"【Marguerite 超脑告警 {alert.severity.value}】{alert.service} / {alert.name}"
    lines = [
        f"服务：{alert.service}",
        f"告警：{alert.name}",
        f"严重度：{alert.severity.value}",
        f"根因：{alert.root_cause}",
        f"环境：{alert.env} / {alert.region}",
        f"发生时间：{alert.created_at}",
        f"负责人：{alert.owner}",
        f"Runbook：{alert.runbook or '（未填）'}",
        "处理：请登录管理台超脑分区确认或标记误报；"
        "10 分钟未确认将升级。",
    ]
    if base_url:
        lines.append(f"管理台：{base_url.rstrip('/')}/admin/guardian.html#superbrain")
    body = "\n".join(lines)
    return {"subject": subject, "body_text": body,
            "body_html": "<pre>" + body + "</pre>"}


class AlertDispatcher:
    """把 AlertStore 与 MailChannel 接起来：去重 → 定通道 → 发邮件。"""

    def __init__(self, store: AlertStore, channel: MailChannel,
                 *, notify_to: str = "") -> None:
        self.store = store
        self.channel = channel
        self.notify_to = notify_to.strip()

    def dispatch(self, alert: AlertRecord,
                 *, now: Optional[datetime] = None) -> DispatchDecision:
        decision = self.store.ingest(alert, now=now)
        if decision.action == "suppressed_duplicate":
            return decision
        channel = self.store.escalation_channel(alert, now=now)
        if channel != "email":
            alert.delivered_via = "digest"
            alert.delivery_reason = "QUEUED_DIGEST"
            return DispatchDecision(
                action="queued_digest", alert_key=alert.key(),
                channel="digest", delivered=False, reason="QUEUED_DIGEST",
                detail="未达即时通道条件，只进值班摘要（每天一封晨报）。")
        if not self.notify_to:
            alert.delivered_via = "none"
            alert.delivery_reason = "NO_NOTIFY_ADDRESS"
            return DispatchDecision(
                action="not_delivered", alert_key=alert.key(),
                channel="email", delivered=False, reason="NO_NOTIFY_ADDRESS",
                detail="未配置告警收件人，未发出。")
        rendered = render_alert_email(alert)
        result = self.channel.send(to=self.notify_to,
                                   subject=rendered["subject"],
                                   body_text=rendered["body_text"],
                                   body_html=rendered["body_html"])
        alert.delivered_via = "email" if result.delivered else "none"
        alert.delivery_reason = result.reason
        if result.delivered:
            return DispatchDecision(action="sent", alert_key=alert.key(),
                                    channel="email", delivered=True,
                                    reason="SENT", detail=result.detail)
        return DispatchDecision(action="not_delivered", alert_key=alert.key(),
                                channel="email", delivered=False,
                                reason=result.reason, detail=result.detail)

    def escalate_due(self, *, now: Optional[datetime] = None) -> list[DispatchDecision]:
        """定时扫描：把到期的 ticket 升级到即时通道（邮件）。"""
        moment = now or _now()
        results: list[DispatchDecision] = []
        for alert in self.store.due_escalations(now=moment):
            if not self.notify_to:
                alert.delivery_reason = "NO_NOTIFY_ADDRESS"
                results.append(DispatchDecision(
                    action="not_delivered", alert_key=alert.key(),
                    channel="email", delivered=False,
                    reason="NO_NOTIFY_ADDRESS", detail="未配置告警收件人，未发出。"))
                continue
            rendered = render_alert_email(alert)
            result = self.channel.send(to=self.notify_to,
                                       subject=rendered["subject"],
                                       body_text=rendered["body_text"],
                                       body_html=rendered["body_html"])
            alert.delivered_via = "email" if result.delivered else "none"
            alert.delivery_reason = result.reason
            results.append(DispatchDecision(
                action="sent" if result.delivered else "not_delivered",
                alert_key=alert.key(), channel="email",
                delivered=result.delivered, reason=result.reason,
                detail=result.detail))
        return results


def alert_public_view(alert: AlertRecord) -> dict:
    """管理台/扩展展示用视图（不含任何内部敏感字段）。"""
    return {
        "key": alert.key(), "name": alert.name, "service": alert.service,
        "severity": alert.severity.value, "env": alert.env,
        "region": alert.region, "root_cause": alert.root_cause,
        "runbook": alert.runbook, "owner": alert.owner,
        "created_at": alert.created_at,
        "acknowledged_at": alert.acknowledged_at,
        "suppressed_count": alert.suppressed_count,
        "delivered_via": alert.delivered_via,
        "delivery_reason": alert.delivery_reason,
    }
