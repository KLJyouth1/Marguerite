from __future__ import annotations

import functools
import hashlib
import hmac
import logging
import re
import secrets
import smtplib
import sqlite3
import threading
from collections import OrderedDict
from collections.abc import Callable
from dataclasses import dataclass
from email.message import EmailMessage
from urllib.parse import quote

from starlette import status

from app import buyer_identity
from app.config import production_mode
from app.email_templates import render_link_email
from app.errors import ApiError

from .audit import write_audit
from .util import iso_ms, new_id, now_ms

EMAIL = re.compile(r"^[^@\s]+@[^@\s]+\.[^@\s]+$")
MS_PER_MINUTE = 60_000
ACCESS_TTL_MS = 30 * 60 * 1000
REFRESH_TTL_MS = 30 * 24 * 60 * 60 * 1000
VERIFY_TTL_MS = 24 * 60 * 60 * 1000
RECOVERY_TTL_MS = 30 * 60 * 1000
SCRYPT_N = 32_768
SCRYPT_R = 8
SCRYPT_P = 1
_SMTP_TIMEOUT_SECONDS = 10
# email_messages.type 与模板 kind 共用同一套取值；_delivery 的 purpose 在此映射。
_EMAIL_MESSAGE_KIND = {"verify": "registration_verification", "recovery": "password_reset"}
_LOGIN_FAILURE_COUNT_INITIAL = 0
_LOGIN_FAILURE_COUNT_STEP = 1
_LOGIN_LOCKOUT_MS = 15 * 60 * 1000
_LOGIN_LOCKOUT_AFTER_FAILURES = 5
_REGISTER_WINDOW_MS = 60 * 60 * 1000
_REGISTER_LIMIT = 5
_VERIFICATION_COOLDOWN_MS = 60 * 1000
_RECOVERY_COOLDOWN_MS = 60 * 1000
_RECOVERY_WINDOW_MS = 60 * 1000
_RECOVERY_EMAIL_LIMIT = 3
_RECOVERY_IP_LIMIT = 10
_RECOVERY_MAX_FAILURES = 20
_RECOVERY_THROTTLE_MAX_ENTRIES = 4096


def _open_smtp(smtp_settings: dict):
    """按显式安全模式或端口选择隐式 SSL / STARTTLS / 明文 SMTP。

    返回未进入上下文的客户端；调用方使用 ``with`` 保证 QUIT/关闭。
    """
    port = int(smtp_settings["port"])
    # 隐式 SSL 端口以标准库 SMTP_SSL_PORT 为唯一口径，避免散落的魔法数字。
    smtp_ssl_port = int(smtplib.SMTP_SSL_PORT)
    security = smtp_settings.get("security") or (
        "ssl" if port == smtp_ssl_port else "starttls"
    )
    if security == "ssl":
        return smtplib.SMTP_SSL(smtp_settings["host"], port, timeout=_SMTP_TIMEOUT_SECONDS)
    return smtplib.SMTP(smtp_settings["host"], port, timeout=_SMTP_TIMEOUT_SECONDS)


def _flush_email_log_on_error(method):
    """方法装饰器：_delivery 的 SMTP 失败会回滚主事务，失败日志必须在回滚后补写。

    _delivery 把待写记录挂在 ApiError.extra["email_log"] 上；本装饰器在方法
    的事务退出（已回滚）后用独立连接写入 email_messages。其它异常（无
    email_log）直接原样抛出；补写失败只记 warning，绝不掩盖原异常。
    """
    @functools.wraps(method)
    def wrapper(self, *args, **kwargs):
        try:
            return method(self, *args, **kwargs)
        except ApiError as exc:
            self._flush_email_failure_log(exc)
            raise
    return wrapper


def normalize_email(value: str) -> str:
    normalized = value.strip().lower()
    if not EMAIL.fullmatch(normalized):
        raise ApiError(status.HTTP_422_UNPROCESSABLE_CONTENT, "EMAIL_INVALID", "邮箱格式无效")
    return normalized


def hash_password(password: str) -> str:
    raw = password.encode("utf-8")
    if len(raw) < 12 or len(raw) > 1024:
        raise ApiError(status.HTTP_422_UNPROCESSABLE_CONTENT, "PASSWORD_INVALID", "口令需为 12–1024 字节")
    salt = secrets.token_bytes(16)
    digest = hashlib.scrypt(raw, salt=salt, n=SCRYPT_N, r=SCRYPT_R, p=SCRYPT_P, dklen=32, maxmem=64 * 1024 * 1024)
    return f"scrypt${SCRYPT_N}${SCRYPT_R}${SCRYPT_P}${salt.hex()}${digest.hex()}"


def verify_password(password: str, encoded: str) -> bool:
    try:
        algorithm, n, r, p, salt, expected = encoded.split("$", 5)
        if algorithm != "scrypt":
            return False
        actual = hashlib.scrypt(
            password.encode("utf-8"), salt=bytes.fromhex(salt), n=int(n), r=int(r), p=int(p),
            dklen=len(bytes.fromhex(expected)), maxmem=64 * 1024 * 1024,
        )
        return hmac.compare_digest(actual, bytes.fromhex(expected))
    except (ValueError, TypeError):
        return False


def token_hash(token: str) -> str:
    return hashlib.sha256(token.encode("utf-8")).hexdigest()


@dataclass
class _ThrottleEntry:
    last_ms: int
    window_start_ms: int
    attempts: int = 0
    failures: int = 0


class _RecoveryThrottle:
    """找回密码发送节流：每邮箱冷却 + 每 IP 窗口上限 + 失败计数。

    - 邮箱与来源 IP 都由请求方提供，因此 key 一律哈希（不存原文、长度有界），
      条目数有硬上限并按 LRU 淘汰 —— 随机 key 无法把内存撑爆。
    - 判定在查库之前执行，且对「已注册 / 未注册」一视同仁：限流本身不能变成
      新的枚举侧信道。
    """

    def __init__(
        self,
        *,
        cooldown_ms: int = _RECOVERY_COOLDOWN_MS,
        window_ms: int = _RECOVERY_WINDOW_MS,
        email_limit: int = _RECOVERY_EMAIL_LIMIT,
        ip_limit: int = _RECOVERY_IP_LIMIT,
        max_failures: int = _RECOVERY_MAX_FAILURES,
        max_entries: int = _RECOVERY_THROTTLE_MAX_ENTRIES,
        clock: Callable[[], int] = now_ms,
    ) -> None:
        self._cooldown_ms = int(cooldown_ms)
        self._window_ms = int(window_ms)
        self._limits = {"email": int(email_limit), "ip": int(ip_limit)}
        self._max_failures = int(max_failures)
        self._max_entries = max(1, int(max_entries))
        self._clock = clock
        self._entries: OrderedDict[str, _ThrottleEntry] = OrderedDict()
        self._lock = threading.Lock()

    def entry_count(self) -> int:
        """当前跟踪的 key 数（可观测：测试与运维据此确认上限生效）。"""
        with self._lock:
            return len(self._entries)

    @staticmethod
    def _key(scope: str, value: str) -> str:
        return f"{scope}:{hashlib.sha256(value.encode('utf-8')).hexdigest()}"

    def _roll_window(self, entry: _ThrottleEntry, now: int) -> None:
        if now - entry.window_start_ms >= self._window_ms:
            entry.window_start_ms = now
            entry.attempts = 0
            entry.failures = 0

    def check(self, *, email: str, client_ip: str) -> int:
        """返回需要等待的秒数；0 表示放行且已记账。"""
        now = self._clock()
        scopes = (("email", email), ("ip", client_ip or "<unknown>"))
        with self._lock:
            retry_ms = 0
            for scope, value in scopes:
                entry = self._entries.get(self._key(scope, value))
                if entry is None:
                    continue
                self._roll_window(entry, now)
                if scope == "email" and now - entry.last_ms < self._cooldown_ms:
                    retry_ms = max(retry_ms, self._cooldown_ms - (now - entry.last_ms))
                if entry.attempts >= self._limits[scope] or entry.failures >= self._max_failures:
                    retry_ms = max(retry_ms, self._window_ms - (now - entry.window_start_ms))
            for scope, value in scopes:
                key = self._key(scope, value)
                entry = self._entries.get(key)
                if entry is None:
                    entry = _ThrottleEntry(last_ms=now, window_start_ms=now)
                    self._entries[key] = entry
                self._roll_window(entry, now)
                if retry_ms > 0:
                    entry.failures += 1
                else:
                    entry.last_ms = now
                    entry.attempts += 1
                self._entries.move_to_end(key)
            while len(self._entries) > self._max_entries:
                self._entries.popitem(last=False)
        if retry_ms <= 0:
            return 0
        return max(1, -(-retry_ms // 1000))


# 进程级单例：AuthService 每个请求新建，状态必须跨请求存活。
_RECOVERY_THROTTLE = _RecoveryThrottle()


def _buyer_identity_target(connection):
    """取 buyer_identity 可用的原生 sqlite3 连接。

    `buyer_identity.ensure_schema` 走 `executescript`，只有 sqlite3 原生连接支持；
    `Database.transaction()` 产出的是只代理 `execute` 的包装器，因此显式取 `.raw`。
    返回 None 表示当前方言无法承载身份映射（调用方记录可见告警）。
    """
    target = getattr(connection, "raw", connection)
    return target if hasattr(target, "executescript") else None


class _IdentityConnection:
    """事务内代理：把 `executescript` 置空。

    sqlite3 的 `executescript` 会先隐式提交挂起的事务（实测 Python 3.12），
    若在建表时直接透传，注册事务会被提前 COMMIT，后续邮件失败就留下半成品账号。
    因此建表统一放在 BEGIN 之前（见 `_ensure_buyer_identity_schema`），
    事务内只走 `execute`。
    """

    def __init__(self, connection) -> None:
        self._connection = connection

    def execute(self, sql: str, params=()):
        return self._connection.execute(sql, params)

    def executescript(self, script: str) -> None:
        return None


def _ensure_buyer_identity_schema(db) -> None:
    """在业务事务开始前独立建表；数据库不可用时只告警，不阻断注册。"""
    try:
        with db.connection() as connection:
            target = _buyer_identity_target(connection)
            if target is None:
                return
            buyer_identity.ensure_schema(target)
    except (sqlite3.Error, OSError) as exc:  # pragma: no cover - 库不可用由健康检查暴露
        logging.warning("buyer_identity 建表失败：%s", exc)


def _buyer_identity_ready(connection) -> bool:
    try:
        connection.execute("SELECT 1 FROM buyer_identity LIMIT 1").fetchone()
        return True
    except sqlite3.OperationalError as exc:
        if "no such table" in str(exc).lower():
            return False
        raise


def _link_buyer_identity(connection, email: str, *, mt_user_id: str, mt_org_id: str | None) -> None:
    target = _buyer_identity_target(connection)
    if target is None:
        logging.warning("buyer_identity 仅支持 SQLite：跳过站点账号身份映射 %s", email)
        return
    try:
        buyer_identity.upsert(
            _IdentityConnection(connection), email, mt_user_id=mt_user_id, mt_org_id=mt_org_id,
        )
    except sqlite3.OperationalError as exc:
        if "no such table" not in str(exc).lower():
            raise
        # 建表发生在启动期；这里缺失只可能来自未执行迁移的裸库，注册继续但身份映射缺失必须可见。
        logging.warning("buyer_identity 表缺失，跳过身份映射（email=%s）：%s", email, exc)


_DUMMY_HASH = "scrypt$32768$8$1$00000000000000000000000000000000$" + hashlib.scrypt(
    b"not-the-password", salt=bytes(16), n=SCRYPT_N, r=SCRYPT_R, p=SCRYPT_P, dklen=32, maxmem=64 * 1024 * 1024
).hex()


def public_user(row) -> dict:
    return {
        "id": row["id"], "email": row["email"], "status": row["status"],
        "display_name": row["display_name"] if "display_name" in row.keys() else "",
        "avatar": row["avatar"] if "avatar" in row.keys() else "",
        "email_verified_at_ms": row["email_verified_at_ms"], "created_at_ms": row["created_at_ms"],
    }


_DISPLAY_NAME_MAX = 40
_AVATAR_MAX_CHARS = 300_000
_AVATAR_PATTERN = re.compile(r"^data:image/(png|jpeg|jpg|webp|gif);base64,[A-Za-z0-9+/=]+$")


def normalize_display_name(value: str) -> str:
    """展示名：去首尾空白、压缩内部空白，长度上限 40；空串表示清除。"""
    name = " ".join(str(value or "").split())
    if len(name) > _DISPLAY_NAME_MAX:
        raise ApiError(422, "DISPLAY_NAME_TOO_LONG", f"展示名最多 {_DISPLAY_NAME_MAX} 个字符")
    return name


def validate_avatar(value: str) -> str:
    """头像只接受 http(s) 外链或受限大小的 data:image；拒绝脚本协议与超长内容。"""
    avatar = str(value or "").strip()
    if not avatar:
        return ""
    if len(avatar) > _AVATAR_MAX_CHARS:
        raise ApiError(422, "AVATAR_TOO_LARGE", "头像内容过大，请使用外链或压缩后的图片")
    if avatar.startswith(("https://", "http://")) or _AVATAR_PATTERN.match(avatar):
        return avatar
    raise ApiError(422, "AVATAR_INVALID", "头像只支持 http(s) 链接或 png/jpeg/webp/gif 的 data URL")


def _flush_email_log_on_error(method):
    """方法装饰器：_delivery 的 SMTP 失败会回滚主事务，失败日志须在回滚后补写。

    _delivery 把待写记录挂在 ApiError.extra["email_log"] 上；本装饰器在方法
    的事务退出（已回滚）后用独立连接写入 email_messages。其它异常（无
    email_log）直接原样抛出；补写失败只记 warning，绝不掩盖原异常。
    """
    @functools.wraps(method)
    def wrapper(self, *args, **kwargs):
        try:
            return method(self, *args, **kwargs)
        except ApiError as exc:
            self._flush_email_failure_log(exc)
            raise
    return wrapper


class AuthService:
    def __init__(self, db, *, privacy_salt: str, mail_mode: str = "sandbox", smtp: dict | None = None) -> None:
        self.db = db
        self.privacy_salt = privacy_salt
        self.mail_mode = mail_mode
        self.smtp = smtp or {}

    def _memberships(self, connection, user_id: str) -> list[dict]:
        rows = connection.execute(
            """SELECT m.org_id,m.role,o.name AS org_name,o.kind AS org_kind
            FROM mt_memberships m JOIN mt_orgs o ON o.id=m.org_id
            WHERE m.user_id=? ORDER BY m.org_id""", (user_id,)
        ).fetchall()
        return [{
            "org_id": row["org_id"], "role": row["role"],
            "org_name": row["org_name"],
            "org_kind": row["org_kind"] if "org_kind" in row.keys() else "organization",
        } for row in rows]

    def _assert_active_organization(self, connection, user_id: str) -> None:
        """移动会话的组织闸门：仅当用户已有组织且全部停用时拒绝。

        多组织用户只要还有一个 active 组织即可登录；具体组织的数据访问仍由
        ``require_membership`` 逐组织校验。没有组织的历史账号不在此阻断，
        但后续 license 绑定会要求明确选择可用组织。
        """
        rows = connection.execute(
            """SELECT o.status FROM mt_memberships m JOIN mt_orgs o ON o.id=m.org_id
            WHERE m.user_id=?""", (user_id,),
        ).fetchall()
        if rows and not any(row["status"] == "active" for row in rows):
            raise ApiError(
                status.HTTP_403_FORBIDDEN, "ORG_SUSPENDED",
                "所属组织均已停用，暂时无法建立移动端会话",
            )

    def _new_session(self, connection, user_id: str, device_name: str, client_ip: str, at_ms: int) -> dict:
        access = secrets.token_urlsafe(32)
        refresh = secrets.token_urlsafe(32)
        csrf = secrets.token_urlsafe(24)
        session_id = new_id()
        connection.execute(
            """INSERT INTO mt_sessions
            (id,user_id,access_hash,refresh_hash,csrf_hash,device_name,client_ip,created_at_ms,
             last_seen_at_ms,access_expires_at_ms,refresh_expires_at_ms,revoked_at_ms)
            VALUES(?,?,?,?,?,?,?,?,?,?,?,NULL)""",
            (session_id, user_id, token_hash(access), token_hash(refresh), token_hash(csrf), device_name[:200],
             client_ip, at_ms, at_ms, at_ms + ACCESS_TTL_MS, at_ms + REFRESH_TTL_MS),
        )
        return {
            "id": session_id, "access_token": access, "refresh_token": refresh,
            "access_expires_at_ms": at_ms + ACCESS_TTL_MS, "refresh_expires_at_ms": at_ms + REFRESH_TTL_MS,
            "csrf_token": csrf,
        }

    def _mail_problem(self) -> tuple[str, str] | None:
        """返回 (错误码, 可读原因)；None 表示当前模式可发送。

        sandbox 模式不是故障，但会在 delivery 里明确标注「未真实发送」；
        smtp 模式缺任何一项都必须在写库前失败，避免「注册成功但邮件永远收不到」。
        """
        if self.mail_mode not in ("sandbox", "smtp"):
            return ("MAIL_MODE_INVALID",
                    f"MT_MAIL_MODE={self.mail_mode!r} 无效；只支持 sandbox 或 smtp")
        if self.mail_mode != "smtp":
            return None
        labels = {"host": "SMTP_HOST", "port": "SMTP_PORT", "from_address": "SMTP_FROM"}
        missing = [label for key, label in labels.items() if not self.smtp.get(key)]
        if missing:
            return ("SMTP_NOT_CONFIGURED",
                    f"SMTP 未配置：缺少 {', '.join(missing)}。"
                    "请在管理台「邮件设置」或 server/.env 填写后重启；临时调试可设 MT_MAIL_MODE=sandbox")
        return None

    def _assert_mail_ready(self) -> None:
        problem = self._mail_problem()
        if problem is not None:
            raise ApiError(status.HTTP_503_SERVICE_UNAVAILABLE, problem[0], problem[1])

    def _record_admin_email(self, connection, *, kind: str, email: str, result: str,
                            reason: str = "", base_url_snapshot: str = "", at_ms: int) -> None:
        """在调用方事务内写一行 email_messages（管理台「发送记录」读这张表）。

        只记 smtp 模式的真实发送尝试（sent/failed，与 record_email 的取值一致）；
        沙箱模式不写——它不是真实发送，delivery 已在 mt_email_deliveries 与响应里标明。
        管理台日志绝不能反过来拖垮注册/补发主流程：写失败只记 warning，不抛错。
        """
        try:
            connection.execute(
                """INSERT INTO email_messages
                (at, type, recipient, template, result, failure_reason, retry_count,
                 provider_message_id, base_url_snapshot)
                VALUES (?, ?, ?, ?, ?, ?, 0, NULL, ?)""",
                (iso_ms(at_ms), kind, email, kind, result, reason, base_url_snapshot),
            )
        except Exception as exc:  # noqa: BLE001 - 日志写入失败不得中断注册/补发主流程
            logging.warning("email_messages 写入失败（kind=%s）：%s", kind, exc)

    def _record_admin_email_detached(self, *, kind: str, email: str, result: str,
                                     reason: str = "", base_url_snapshot: str = "", at_ms: int) -> None:
        """用独立连接写 email_messages：主事务回滚后调用，行内容会随回滚消失。

        仿照 extended.py::record_email 自带连接的做法；写失败只记 warning，不抛错。
        只在事务已退出（回滚完成）后调用——SQLite 中 BEGIN IMMEDIATE 持有写锁，
        事务未退出时独立连接写会直接报 database is locked。
        """
        try:
            with self.db.connection() as connection:
                self._record_admin_email(
                    connection, kind=kind, email=email, result=result, reason=reason,
                    base_url_snapshot=base_url_snapshot, at_ms=at_ms,
                )
        except Exception as exc:  # noqa: BLE001 - 同上
            logging.warning("email_messages 独立写入失败（kind=%s）：%s", kind, exc)

    def _flush_email_failure_log(self, exc: ApiError) -> None:
        """回滚后补写 SMTP 失败行：_delivery 把待写记录挂在 ApiError.extra["email_log"] 上。

        由 _flush_email_log_on_error 在方法事务退出后调用；无待写记录时是空操作。
        """
        pending = (exc.extra or {}).get("email_log") if isinstance(exc, ApiError) else None
        if not pending:
            return
        self._record_admin_email_detached(
            kind=pending["kind"], email=pending["email"], result="failed",
            reason=pending.get("reason", ""), base_url_snapshot=pending.get("base_url_snapshot", ""),
            at_ms=pending["at_ms"],
        )

    def _delivery(self, connection, *, user_id: str, email: str, purpose: str, base_url: str, at_ms: int) -> dict:
        self._assert_mail_ready()
        raw = secrets.token_urlsafe(32)
        ttl = VERIFY_TTL_MS if purpose == "verify" else RECOVERY_TTL_MS
        connection.execute(
            """INSERT INTO mt_email_tokens
            (id,user_id,token_hash,purpose,base_url_snapshot,created_at_ms,expires_at_ms,consumed_at_ms)
            VALUES(?,?,?,?,?,?,?,NULL)""",
            (new_id(), user_id, token_hash(raw), purpose, base_url, at_ms, at_ms + ttl),
        )
        route = "verify-email" if purpose == "verify" else "password/reset"
        url = f"{base_url}/api/v1/auth/{route}?token={quote(raw)}"
        kind = _EMAIL_MESSAGE_KIND.get(purpose, purpose)
        result = "sandbox"
        if self.mail_mode == "smtp":
            # 链接模板的键是 verify/reset；令牌 purpose 的 recovery 在此映射为 reset，
            # 否则找回口令在 smtp 模式下会以 ValueError 500（桥头既有问题，见报告 R6）。
            rendered = render_link_email(
                purpose="reset" if purpose == "recovery" else purpose,
                recipient=email,
                url=url,
                expires_minutes=max(1, ttl // MS_PER_MINUTE),
                base_url=base_url,
            )
            message = EmailMessage()
            message["Subject"] = rendered["subject"]
            message["From"] = self.smtp["from_address"]
            message["To"] = email
            message.set_content(rendered["body"])
            message.add_alternative(rendered["html"], subtype="html")
            try:
                with _open_smtp(self.smtp) as smtp:
                    if self.smtp.get("starttls"):
                        smtp.starttls()
                    if self.smtp.get("username"):
                        smtp.login(self.smtp["username"], self.smtp.get("password", ""))
                    smtp.send_message(message)
                result = "accepted"
                # 投递留痕：管理台「发送记录」读 email_messages；成功行随主事务一起提交，
                # 若后续步骤回滚本行也一并消失，不留幽灵“已发送”。
                self._record_admin_email(
                    connection, kind=kind, email=email, result="sent",
                    base_url_snapshot=base_url, at_ms=at_ms,
                )
            except (OSError, smtplib.SMTPException) as exc:
                # 主事务即将回滚：行内写会一并消失。把待写记录挂在异常上，
                # 由外层方法装饰器在事务回滚后用独立连接补写（见 _flush_email_log_on_error）。
                raise ApiError(
                    status.HTTP_502_BAD_GATEWAY, "SMTP_SEND_FAILED",
                    "SMTP 发送失败，账号/令牌事务已回滚",
                    extra={"email_log": {
                        "kind": kind, "email": email, "reason": type(exc).__name__,
                        "base_url_snapshot": base_url, "at_ms": at_ms,
                    }},
                ) from exc
        connection.execute(
            """INSERT INTO mt_email_deliveries
            (id,user_id,email,purpose,mode,result,base_url_snapshot,created_at_ms)
            VALUES(?,?,?,?,?,?,?,?)""",
            (new_id(), user_id, email, purpose, self.mail_mode, result, base_url, at_ms),
        )
        return self._delivery_response(url=url, base_url=base_url, result=result)

    def _delivery_response(self, *, url: str, base_url: str, result: str) -> dict:
        """投递响应的唯一形状：真实投递与未注册邮箱的同形响应都走这里。

        两边共用同一个构造器是刻意的：任何一侧单独漂移（多一个字段、少一句文案）
        都会重新把「邮箱是否注册」暴露成可区分的响应。
        """
        delivery = {"mode": self.mail_mode, "result": result, "base_url_snapshot": base_url}
        if self.mail_mode == "sandbox":
            # 生产环境绝不把验证/找回链接放进 API 响应：任何能注册该邮箱的人
            # 都能直接完成验证，甚至用找回令牌重置密码。调试链接只在非生产返回。
            if not production_mode():
                delivery["debug_url"] = url
                delivery["warning"] = "沙箱邮件模式：未真实发送，仅返回调试链接；生产请把 MT_MAIL_MODE 设为 smtp"
            else:
                delivery["warning"] = (
                    "沙箱邮件模式未真实投递；生产环境不返回验证链接。"
                    "请配置 SMTP，或由管理员核验身份后在后台标记邮箱已验证"
                )
        return delivery

    def _decoy_delivery(self, *, base_url: str) -> dict:
        """未注册邮箱的同形响应：不写令牌、不发信，返回的链接必然不可用。"""
        raw = secrets.token_urlsafe(32)
        url = f"{base_url}/api/v1/auth/password/reset?token={quote(raw)}"
        result = "accepted" if self.mail_mode == "smtp" else "sandbox"
        return self._delivery_response(url=url, base_url=base_url, result=result)

    @_flush_email_log_on_error
    def register(self, *, email: str, password: str, org_name: str = "", kind: str = "personal",
                 device_name: str, client_ip: str,
                 base_url: str, referral_code: str = "", display_name: str = "",
                 agreements: list[dict] | None = None,
                 request_evidence: dict | None = None,
                 at_ms: int | None = None) -> dict:
        # at_ms：与 PaymentService.create_order / QuotaService.consume 同款时钟注入缝。
        # 默认取真实当前时间；跨周期测试要把注册（含试用授额）与下单放进同一条
        # 模拟时间线，否则试用落在真实当月、订单落在模拟账期，首月叠加断言会随
        # 宿主日历漂移（量具坏）。HTTP 路由不传该参数，行为不变。
        email = normalize_email(email)
        if kind not in ("personal", "organization"):
            raise ApiError(status.HTTP_422_UNPROCESSABLE_CONTENT, "ORG_KIND_INVALID", "账户类型无效")
        org_name = org_name.strip()
        if kind == "organization" and not org_name:
            raise ApiError(status.HTTP_422_UNPROCESSABLE_CONTENT, "ORG_NAME_REQUIRED", "组织名称不能为空")
        display = normalize_display_name(display_name) or normalize_display_name(email.split("@")[0])
        if not org_name:
            # 个人空间不要求用户再起一个名字；展示名 + “的个人空间”比把邮箱
            # 或“个人”硬编码成组织名更易读，也不暴露完整邮箱。
            org_name = f"{display}的个人空间"[:200]
        self._assert_mail_ready()
        from app.ecosystem.service import accept_agreements_for_user

        encoded = hash_password(password)
        at = now_ms() if at_ms is None else int(at_ms)
        user_id, org_id = new_id(), new_id()
        rate_key = token_hash(f"{self.privacy_salt}:register:{client_ip}")
        # 建表必须先于 BEGIN：executescript 的隐式提交会截断注册事务。
        _ensure_buyer_identity_schema(self.db)
        with self.db.transaction() as connection:
            limit = connection.execute(
                "SELECT * FROM mt_login_rate_limits WHERE key_hash=?", (rate_key,),
            ).fetchone()
            if limit is not None and limit["first_failed_at_ms"] > at - _REGISTER_WINDOW_MS:
                if limit["failure_count"] >= _REGISTER_LIMIT:
                    raise ApiError(status.HTTP_429_TOO_MANY_REQUESTS, "REGISTER_RATE_LIMITED",
                                   "注册请求过于频繁，请稍后再试")
                connection.execute(
                    "UPDATE mt_login_rate_limits SET failure_count=failure_count+1 WHERE key_hash=?", (rate_key,),
                )
            else:
                connection.execute(
                    """INSERT INTO mt_login_rate_limits(key_hash,failure_count,first_failed_at_ms,locked_until_ms)
                    VALUES(?,1,?,0) ON CONFLICT(key_hash) DO UPDATE SET failure_count=1,first_failed_at_ms=?,locked_until_ms=0""",
                    (rate_key, at, at),
                )
            if connection.execute("SELECT 1 FROM mt_users WHERE email=?", (email,)).fetchone():
                raise ApiError(status.HTTP_409_CONFLICT, "USER_EXISTS", "邮箱已注册")
            connection.execute(
                "INSERT INTO mt_users(id,email,password_hash,email_verified_at_ms,status,display_name,avatar,created_at_ms,updated_at_ms) VALUES(?,?,?,NULL,'active',?,'',?,?)",
                (user_id, email, encoded, display, at, at),
            )
            # HTTP 注册必须传 agreements（空列表也会强制 428）；仅 Postgres 结构校验等
            # 内部程序化调用传 None 时跳过，避免把生态协议表耦合进 mt_ 表验证。
            if agreements is not None:
                accept_agreements_for_user(
                    connection,
                    user_id=user_id,
                    email=email,
                    salt=self.privacy_salt,
                    context="register",
                    accepted=agreements,
                    evidence=request_evidence,
                )
            connection.execute(
                "INSERT INTO mt_orgs(id,name,kind,status,created_at_ms,updated_at_ms) VALUES(?,?,?,'active',?,?)",
                (org_id, org_name[:200], kind, at, at),
            )
            connection.execute(
                "INSERT INTO mt_memberships(org_id,user_id,role,created_at_ms) VALUES(?,?,'owner',?)",
                (org_id, user_id, at),
            )
            # 注册即授 30 天试用（P3 决定 2 的配套接线）：同一事务内建试用行 +
            # $0 试用订单 + 权益行并立即授额，否则新组织调中转会被默认拦截。
            # 试用授额失败时整个注册回滚，绝不留“有组织无配额”的半吊子状态。
            from app.billing import trials

            trial = trials.grant_at_registration(
                connection, org_id=org_id, user_id=user_id, base_url=base_url, at_ms=at,
            )
            # 三处身份打通（P0-1）：站点账号注册与 mt_users/mt_orgs/mt_memberships
            # 在同一事务里落到 buyer_identity，后续 license 激活/自助查询共用这一行。
            _link_buyer_identity(connection, email, mt_user_id=user_id, mt_org_id=org_id)
            if referral_code:
                from app.billing import referrals

                referrals.attach(connection, org_id=org_id, code=referral_code, at_ms=at)
            session = self._new_session(connection, user_id, device_name, client_ip, at)
            delivery = self._delivery(
                connection, user_id=user_id, email=email, purpose="verify", base_url=base_url.rstrip("/"), at_ms=at,
            )
            write_audit(
                connection, org_id=org_id, actor_type="user", actor_id=user_id, action="user.register",
                object_type="org", object_id=org_id, after={"email": email}, at_ms=at,
            )
            user = public_user(connection.execute("SELECT * FROM mt_users WHERE id=?", (user_id,)).fetchone())
            org = dict(connection.execute("SELECT * FROM mt_orgs WHERE id=?", (org_id,)).fetchone())
            memberships = self._memberships(connection, user_id)
        return {"user": user, "org": org, "session": session, "csrf_token": session["csrf_token"],
                "memberships": memberships, "delivery": delivery, "trial": trial}

    def _rate_key(self, email: str, client_ip: str) -> str:
        return token_hash(f"{self.privacy_salt}:{email}:{client_ip}")

    def clear_login_limit(self, email: str, client_ip: str) -> dict:
        """后台解锁登录限流：删除 (email, client_ip) 的失败计数行。

        表里只存哈希，无法按邮箱反查，因此必须同时提供登录时用的来源 IP。
        """
        normalized = normalize_email(email)
        key = self._rate_key(normalized, client_ip)
        at = now_ms()
        with self.db.transaction() as connection:
            row = connection.execute(
                "SELECT * FROM mt_login_rate_limits WHERE key_hash=?", (key,),
            ).fetchone()
            if row is None:
                raise ApiError(status.HTTP_404_NOT_FOUND, "LOGIN_LIMIT_NOT_FOUND",
                               "该邮箱与来源 IP 没有登录失败记录")
            connection.execute("DELETE FROM mt_login_rate_limits WHERE key_hash=?", (key,))
        return {
            "email": normalized, "client_ip": client_ip, "cleared": 1,
            "failure_count": int(row["failure_count"]),
            "locked_until_ms": int(row["locked_until_ms"]),
            "was_locked": int(row["locked_until_ms"]) > at,
        }

    def login(
        self, email: str, password: str, device_name: str, client_ip: str,
        *, require_active_org: bool = False,
    ) -> dict:
        email = normalize_email(email)
        at = now_ms()
        key = self._rate_key(email, client_ip)
        failure: ApiError | None = None
        outcome: dict | None = None
        with self.db.transaction() as connection:
            limited = connection.execute("SELECT * FROM mt_login_rate_limits WHERE key_hash=?", (key,)).fetchone()
            if limited and limited["locked_until_ms"] > at:
                raise ApiError(status.HTTP_429_TOO_MANY_REQUESTS, "LOGIN_RATE_LIMITED", "失败次数过多，请稍后再试")
            row = connection.execute("SELECT * FROM mt_users WHERE email=?", (email,)).fetchone()
            valid = row is not None and row["status"] == "active" and verify_password(password, row["password_hash"] if row else _DUMMY_HASH)
            if row is None:
                verify_password(password, _DUMMY_HASH)
            if not valid:
                count = (limited["failure_count"] if limited else _LOGIN_FAILURE_COUNT_INITIAL) + _LOGIN_FAILURE_COUNT_STEP
                locked_until = at + _LOGIN_LOCKOUT_MS if count >= _LOGIN_LOCKOUT_AFTER_FAILURES else 0
                if limited:
                    connection.execute(
                        "UPDATE mt_login_rate_limits SET failure_count=?,locked_until_ms=? WHERE key_hash=?",
                        (count, locked_until, key),
                    )
                else:
                    connection.execute(
                        "INSERT INTO mt_login_rate_limits(key_hash,failure_count,first_failed_at_ms,locked_until_ms) VALUES(?,?,?,?)",
                        (key, count, at, locked_until),
                    )
                failure = ApiError(status.HTTP_401_UNAUTHORIZED, "UNAUTHORIZED", "邮箱或口令错误")
            else:
                if require_active_org:
                    self._assert_active_organization(connection, row["id"])
                connection.execute("DELETE FROM mt_login_rate_limits WHERE key_hash=?", (key,))
                session = self._new_session(connection, row["id"], device_name, client_ip, at)
                write_audit(
                    connection, org_id=None, actor_type="user", actor_id=row["id"], action="session.login",
                    object_type="session", object_id=session["id"], at_ms=at,
                )
                outcome = {"user": public_user(row), "session": session, "csrf_token": session["csrf_token"],
                           "memberships": self._memberships(connection, row["id"])}
        if failure is not None:
            raise failure
        return outcome

    def authenticate(self, access_token: str, client_ip: str = "") -> dict:
        at = now_ms()
        with self.db.transaction() as connection:
            row = connection.execute(
                """SELECT s.*,u.email,u.status,u.email_verified_at_ms,u.display_name,u.avatar,
                u.created_at_ms AS user_created_at_ms
                FROM mt_sessions s JOIN mt_users u ON u.id=s.user_id
                WHERE s.access_hash=? AND s.revoked_at_ms IS NULL""",
                (token_hash(access_token),),
            ).fetchone()
            if row is None or row["access_expires_at_ms"] <= at or row["status"] != "active":
                raise ApiError(status.HTTP_401_UNAUTHORIZED, "UNAUTHORIZED", "会话无效或已过期")
            connection.execute("UPDATE mt_sessions SET last_seen_at_ms=? WHERE id=?", (at, row["id"]))
            # 同邮箱老用户在升级前没有身份行：首次通过鉴权时 lazy 回填一次（只查一次，
            # 命中即不再写），保证历史账号也能被买家自助端点识别。
            if _buyer_identity_target(connection) is not None and _buyer_identity_ready(connection):
                if buyer_identity.find_by_mt_user(_IdentityConnection(connection), row["user_id"]) is None:
                    membership = connection.execute(
                        "SELECT org_id FROM mt_memberships WHERE user_id=? ORDER BY org_id LIMIT 1",
                        (row["user_id"],),
                    ).fetchone()
                    _link_buyer_identity(
                        connection, row["email"], mt_user_id=row["user_id"],
                        mt_org_id=membership["org_id"] if membership is not None else None,
                    )
            return {
                "session_id": row["id"],
                "user": {"id": row["user_id"], "email": row["email"], "status": row["status"],
                         "display_name": row["display_name"] if "display_name" in row.keys() else "",
                         "avatar": row["avatar"] if "avatar" in row.keys() else "",
                         "email_verified_at_ms": row["email_verified_at_ms"],
                         "created_at_ms": row["user_created_at_ms"]},
                "memberships": self._memberships(connection, row["user_id"]),
            }

    def refresh(
        self, refresh_token: str, client_ip: str, *, require_active_org: bool = False,
        require_active_user: bool = False,
    ) -> dict:
        at = now_ms()
        with self.db.transaction() as connection:
            row = connection.execute(
                """SELECT s.*,u.status AS user_status FROM mt_sessions s
                JOIN mt_users u ON u.id=s.user_id
                WHERE s.refresh_hash=? AND s.revoked_at_ms IS NULL""",
                (token_hash(refresh_token),),
            ).fetchone()
            if (
                row is None or row["refresh_expires_at_ms"] <= at
                or (require_active_user and row["user_status"] != "active")
            ):
                raise ApiError(status.HTTP_401_UNAUTHORIZED, "UNAUTHORIZED", "刷新令牌无效、已过期或账户不可用")
            if require_active_org:
                self._assert_active_organization(connection, row["user_id"])
            access = secrets.token_urlsafe(32)
            new_refresh = secrets.token_urlsafe(32)
            csrf = secrets.token_urlsafe(24)
            connection.execute(
                """UPDATE mt_sessions SET access_hash=?,refresh_hash=?,csrf_hash=?,last_seen_at_ms=?,
                access_expires_at_ms=?,refresh_expires_at_ms=? WHERE id=?""",
                (token_hash(access), token_hash(new_refresh), token_hash(csrf), at,
                 at + ACCESS_TTL_MS, at + REFRESH_TTL_MS, row["id"]),
            )
            user = public_user(connection.execute("SELECT * FROM mt_users WHERE id=?", (row["user_id"],)).fetchone())
            session = {"id": row["id"], "access_token": access, "refresh_token": new_refresh,
                       "access_expires_at_ms": at + ACCESS_TTL_MS, "refresh_expires_at_ms": at + REFRESH_TTL_MS,
                       "csrf_token": csrf}
            result = {"user": user, "session": session, "csrf_token": csrf,
                      "memberships": self._memberships(connection, row["user_id"])}
            result.update(session)
            return result

    def list_sessions(self, user_id: str) -> list[dict]:
        with self.db.connection() as connection:
            rows = connection.execute(
                """SELECT id,device_name,client_ip,created_at_ms,last_seen_at_ms,
                access_expires_at_ms,refresh_expires_at_ms,revoked_at_ms
                FROM mt_sessions WHERE user_id=? ORDER BY created_at_ms DESC""", (user_id,),
            ).fetchall()
        return [dict(row) for row in rows]

    def revoke_session(self, user_id: str, session_id: str) -> None:
        with self.db.transaction() as connection:
            cursor = connection.execute(
                "UPDATE mt_sessions SET revoked_at_ms=? WHERE id=? AND user_id=? AND revoked_at_ms IS NULL",
                (now_ms(), session_id, user_id),
            )
            if cursor.rowcount == 0:
                raise ApiError(status.HTTP_404_NOT_FOUND, "SESSION_NOT_FOUND", "设备会话不存在")
            write_audit(
                connection, org_id=None, actor_type="user", actor_id=user_id, action="session.revoke",
                object_type="session", object_id=session_id,
            )

    def update_profile(self, *, user_id: str, display_name: str | None = None,
                       avatar: str | None = None) -> dict:
        """更新展示名/头像；None 表示不改，空串表示清除。"""
        if display_name is None and avatar is None:
            raise ApiError(422, "PROFILE_EMPTY", "至少提供一个需要修改的资料字段")
        with self.db.transaction() as connection:
            row = connection.execute("SELECT * FROM mt_users WHERE id=?", (user_id,)).fetchone()
            if row is None or row["status"] != "active":
                raise ApiError(404, "USER_NOT_FOUND", "用户不存在或已停用")
            name = row["display_name"] if display_name is None else normalize_display_name(display_name)
            picture = row["avatar"] if avatar is None else validate_avatar(avatar)
            connection.execute(
                "UPDATE mt_users SET display_name=?,avatar=?,updated_at_ms=? WHERE id=?",
                (name, picture, now_ms(), user_id),
            )
            updated = connection.execute("SELECT * FROM mt_users WHERE id=?", (user_id,)).fetchone()
            write_audit(
                connection, org_id=None, actor_type="user", actor_id=user_id,
                action="user.profile.update", object_type="user", object_id=user_id,
                before={"display_name": row["display_name"], "avatar": row["avatar"]},
                after={"display_name": updated["display_name"], "avatar": updated["avatar"]},
            )
            return public_user(updated)

    @_flush_email_log_on_error
    def forgot_password(self, email: str, base_url: str, client_ip: str = "") -> dict:
        email = normalize_email(email)
        # 先做邮件能力预检：SMTP 未配置时对所有邮箱返回同一条 503，避免探测邮箱是否注册。
        self._assert_mail_ready()
        # 节流在查库之前判定，且对已注册/未注册一视同仁（否则 429 本身就是枚举侧信道）。
        retry = _RECOVERY_THROTTLE.check(email=email, client_ip=client_ip)
        if retry > 0:
            raise ApiError(
                status.HTTP_429_TOO_MANY_REQUESTS, "RECOVERY_RATE_LIMITED",
                f"找回邮件发送过于频繁，请 {retry} 秒后再试",
            )
        base = base_url.rstrip("/")
        at = now_ms()
        with self.db.transaction() as connection:
            row = connection.execute("SELECT * FROM mt_users WHERE email=?", (email,)).fetchone()
            if row is None:
                # 未注册邮箱返回同形响应：响应体差异与发信时序都是枚举侧信道。
                return self._decoy_delivery(base_url=base)
            return self._delivery(
                connection, user_id=row["id"], email=email, purpose="recovery", base_url=base, at_ms=at,
            )

    @_flush_email_log_on_error
    def _send_account_mail(self, email: str, base_url: str, purpose: str) -> dict:
        email = normalize_email(email)
        self._assert_mail_ready()
        at = now_ms()
        with self.db.transaction() as connection:
            row = connection.execute("SELECT * FROM mt_users WHERE email=?", (email,)).fetchone()
            if row is None:
                raise ApiError(status.HTTP_404_NOT_FOUND, "USER_NOT_FOUND", "该邮箱尚未注册")
            return self._delivery(
                connection, user_id=row["id"], email=email, purpose=purpose,
                base_url=base_url.rstrip("/"), at_ms=at,
            )

    def send_verification(self, email: str, base_url: str) -> dict:
        return self._send_account_mail(email, base_url, "verify")

    @_flush_email_log_on_error
    def send_verification_for_user(self, user_id: str, base_url: str) -> dict:
        """登录账户自助补发验证邮件；无需知道邮箱，也避免按邮箱枚举账户。"""
        at = now_ms()
        with self.db.transaction() as connection:
            user = connection.execute("SELECT * FROM mt_users WHERE id=?", (user_id,)).fetchone()
            if user is None:
                raise ApiError(status.HTTP_404_NOT_FOUND, "USER_NOT_FOUND", "账户不存在")
            if user["email_verified_at_ms"] is not None:
                return {"sent": False, "already_verified": True}
            latest = connection.execute(
                """SELECT created_at_ms FROM mt_email_tokens
                WHERE user_id=? AND purpose='verify' ORDER BY created_at_ms DESC LIMIT 1""",
                (user_id,),
            ).fetchone()
            if latest is not None and at - int(latest["created_at_ms"]) < _VERIFICATION_COOLDOWN_MS:
                retry = max(1, (_VERIFICATION_COOLDOWN_MS - (at - int(latest["created_at_ms"]))) // 1000)
                # 把「上一封到底发没发出去」带回给用户：仅说「太频繁」会让沙箱模式下
                # 一直收不到信的人以为是自己点太快，而不是根本没投递。
                last = connection.execute(
                    """SELECT mode, result FROM mt_email_deliveries
                    WHERE user_id=? AND purpose='verify' ORDER BY created_at_ms DESC LIMIT 1""",
                    (user_id,),
                ).fetchone()
                if last is None:
                    last_hint = "上一封发送记录未知"
                elif last["mode"] == "sandbox":
                    last_hint = "上一封未真实发送（沙箱模式）"
                else:
                    last_hint = "上一封已发送"
                raise ApiError(
                    status.HTTP_429_TOO_MANY_REQUESTS, "EMAIL_RATE_LIMITED",
                    f"验证邮件发送过于频繁，请 {retry} 秒后再试；{last_hint}",
                    extra={
                        "mode": last["mode"] if last is not None else None,
                        "last_delivery_result": last["result"] if last is not None else None,
                        "retry_after_seconds": retry,
                    },
                )
            delivery = self._delivery(
                connection, user_id=user_id, email=user["email"], purpose="verify",
                base_url=base_url.rstrip("/"), at_ms=at,
            )
            write_audit(
                connection, org_id=None, actor_type="user", actor_id=user_id,
                action="email.verification.request", object_type="user", object_id=user_id,
                after={"mode": delivery["mode"], "result": delivery["result"]}, at_ms=at,
            )
        return {"sent": True, "already_verified": False, "delivery": delivery}

    def send_password_reset(self, email: str, base_url: str) -> dict:
        return self._send_account_mail(email, base_url, "recovery")

    def _consume_email_token(self, connection, raw: str, purpose: str):
        row = connection.execute(
            "SELECT * FROM mt_email_tokens WHERE token_hash=? AND purpose=? AND consumed_at_ms IS NULL",
            (token_hash(raw), purpose),
        ).fetchone()
        if row is None or row["expires_at_ms"] <= now_ms():
            raise ApiError(status.HTTP_410_GONE, "EMAIL_TOKEN_INVALID", "邮件令牌无效或已过期")
        consumed = connection.execute(
            "UPDATE mt_email_tokens SET consumed_at_ms=? WHERE id=? AND consumed_at_ms IS NULL",
            (now_ms(), row["id"]),
        )
        if consumed.rowcount != 1:
            raise ApiError(status.HTTP_410_GONE, "EMAIL_TOKEN_INVALID", "邮件令牌无效或已过期")
        return row

    def verify_email(self, raw: str) -> dict:
        with self.db.transaction() as connection:
            token = self._consume_email_token(connection, raw, "verify")
            connection.execute("UPDATE mt_users SET email_verified_at_ms=?,updated_at_ms=? WHERE id=?",
                               (now_ms(), now_ms(), token["user_id"]))
        return {"verified": True}

    def reset_password(self, raw: str, password: str) -> dict:
        encoded = hash_password(password)
        with self.db.transaction() as connection:
            token = self._consume_email_token(connection, raw, "recovery")
            connection.execute("UPDATE mt_users SET password_hash=?,updated_at_ms=? WHERE id=?",
                               (encoded, now_ms(), token["user_id"]))
            connection.execute("UPDATE mt_sessions SET revoked_at_ms=? WHERE user_id=? AND revoked_at_ms IS NULL",
                               (now_ms(), token["user_id"]))
            write_audit(
                connection, org_id=None, actor_type="user", actor_id=token["user_id"], action="password.reset",
                object_type="user", object_id=token["user_id"],
            )
        return {"reset": True}
