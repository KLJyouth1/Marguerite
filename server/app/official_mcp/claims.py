"""一次性 Key 领取 token 与邮件 outbox。

设计边界：
- 领取 token 只以 SHA-256 入库，明文仅在创建/轮换投递 token 时出现一次；
- Key 本身不可恢复地只存 hash，因此领取所需的 Key 明文必须用注入式 AEAD
  加密后存入 ``wrapped_key``；未配置 cipher 时不会退化为明文存储；
- 邮件发送失败只更新领取记录的 outbox 状态，不重建申请或 MCP Key；
- 消费用条件 UPDATE 保证重放/并发最多成功一次。
"""

from __future__ import annotations

import hashlib
import hmac
import json
import os
import secrets
from dataclasses import dataclass
from typing import Any, Callable, Mapping, Protocol
from urllib.parse import quote

from app.multitenant.util import new_id, now_ms

from .errors import HTTP_TOO_MANY_REQUESTS, HTTP_UNPROCESSABLE_ENTITY, MCPError
from .keys import (
    DEFAULT_RPM,
    hash_token,
    key_view,
    write_audit,
)

CLAIM_PREFIX = "mcpclaim_"
CLAIM_TTL_SECONDS = 15 * 60
MAX_DELIVERY_ATTEMPTS = 20
OUTBOX_PENDING = "pending"
OUTBOX_SENDING = "sending"
OUTBOX_SENT = "sent"
OUTBOX_FAILED = "failed"
NONCE_LENGTH_BYTES = 12
CLAIM_MIN_TTL_SECONDS = 1
CLAIM_MAX_TTL_SECONDS = 24 * 3600
MILLISECONDS_PER_SECOND = 1000
INITIAL_DELIVERY_ATTEMPTS = 0
DELIVERY_ATTEMPT_INCREMENT = 1
DEFAULT_OUTBOX_PAGE_LIMIT = 50
MIN_OUTBOX_PAGE_LIMIT = 1
MAX_OUTBOX_PAGE_LIMIT = 200


class ClaimCipher(Protocol):
    def encrypt(self, plaintext: str, *, associated_data: str) -> str: ...

    def decrypt(self, ciphertext: str, *, associated_data: str) -> str: ...


class ClaimEmailSender(Protocol):
    def send(
        self,
        *,
        to_email: str,
        subject: str,
        text: str,
        html: str | None = None,
    ) -> Any: ...


@dataclass
class AESGCMClaimCipher:
    """基于 ``cryptography`` 的本地 AEAD；主会话可换成 KMS 实现。"""

    secret: str | bytes
    context: bytes = b"marguerite-official-mcp-claim-v1"

    def __post_init__(self) -> None:
        if not self.secret:
            raise MCPError(500, "MCP_CLAIM_SECRET_MISSING", "缺少领取记录加密密钥")
        raw = self.secret.encode("utf-8") if isinstance(self.secret, str) else self.secret
        self._key = hashlib.sha256(raw).digest()

    def encrypt(self, plaintext: str, *, associated_data: str) -> str:
        from cryptography.hazmat.primitives.ciphers.aead import AESGCM

        nonce = os.urandom(NONCE_LENGTH_BYTES)
        ciphertext = AESGCM(self._key).encrypt(
            nonce, plaintext.encode("utf-8"), associated_data.encode("utf-8")
        )
        return "v1:" + (nonce + ciphertext).hex()

    def decrypt(self, ciphertext: str, *, associated_data: str) -> str:
        from cryptography.hazmat.primitives.ciphers.aead import AESGCM

        try:
            version, raw_hex = ciphertext.split(":", 1)
            if version != "v1":
                raise ValueError("unsupported version")
            raw = bytes.fromhex(raw_hex)
            nonce, encrypted = raw[:NONCE_LENGTH_BYTES], raw[NONCE_LENGTH_BYTES:]
            return AESGCM(self._key).decrypt(
                nonce, encrypted, associated_data.encode("utf-8")
            ).decode("utf-8")
        except Exception as exc:
            raise MCPError(500, "CLAIM_WRAPPED_KEY_UNREADABLE", "领取记录无法解密") from exc


def cipher_from_env(environ: Mapping[str, str] | None = None) -> AESGCMClaimCipher:
    env = os.environ if environ is None else environ
    secret = env.get("MCP_CLAIM_SECRET", "").strip()
    if len(secret) < 16:
        raise MCPError(
            503, "MCP_CLAIM_CIPHER_NOT_CONFIGURED",
            "MCP 领取加密未配置：请设置至少 16 字符的 MCP_CLAIM_SECRET",
        )
    return AESGCMClaimCipher(secret)


def new_claim_token() -> str:
    return CLAIM_PREFIX + secrets.token_urlsafe(32)


def _associated_data(claim_id: str, key_id: str) -> str:
    return f"mcp-claim:{claim_id}:{key_id}"


def _row_dict(row: Any) -> dict[str, Any]:
    return dict(row)


def claim_view(row: Any) -> dict[str, Any]:
    value = _row_dict(row)
    return {
        "id": value["id"],
        "user_id": value["user_id"],
        "application_id": value["application_id"],
        "key_id": value["key_id"],
        "email": value["email"],
        "expires_at_ms": value["expires_at_ms"],
        "consumed_at_ms": value.get("consumed_at_ms"),
        "delivery_status": value["delivery_status"],
        "delivery_attempts": int(value.get("delivery_attempts") or INITIAL_DELIVERY_ATTEMPTS),
        "last_error_code": value.get("last_error_code") or "",
        "last_attempt_at_ms": value.get("last_attempt_at_ms"),
        "sent_at_ms": value.get("sent_at_ms"),
        "created_at_ms": value["created_at_ms"],
    }


def get_claim_row(connection, claim_id: str) -> Any:
    row = connection.execute("SELECT * FROM mcp_claim_tokens WHERE id=?", (claim_id,)).fetchone()
    if row is None:
        raise MCPError(404, "CLAIM_NOT_FOUND", "领取记录不存在")
    return row


def get_claim_for_key(connection, key_id: str) -> dict[str, Any] | None:
    row = connection.execute(
        "SELECT * FROM mcp_claim_tokens WHERE key_id=? ORDER BY created_at_ms DESC LIMIT 1",
        (key_id,),
    ).fetchone()
    return claim_view(row) if row is not None else None


def create_claim_for_key(
    connection,
    *,
    key: Mapping[str, Any],
    user_id: str,
    application_id: str,
    email: str,
    plaintext: str,
    cipher: ClaimCipher,
    ttl_seconds: int = CLAIM_TTL_SECONDS,
    now: int | None = None,
) -> dict[str, Any]:
    """为已签发 Key 创建领取记录；由签发申请/轮换的同一事务调用。"""
    if not plaintext.startswith("mgmcp_"):
        raise MCPError(HTTP_UNPROCESSABLE_ENTITY, "KEY_PLAINTEXT_INVALID", "只能封装新签发的 MCP Key")
    if ttl_seconds <= 0 or ttl_seconds > CLAIM_MAX_TTL_SECONDS:
        raise MCPError(
            HTTP_UNPROCESSABLE_ENTITY, "CLAIM_TTL_INVALID",
            f"领取 TTL 必须在 {CLAIM_MIN_TTL_SECONDS} 秒到 24 小时之间",
        )
    claim_id = new_id()
    token = new_claim_token()
    at = int(now if now is not None else now_ms())
    expires = at + int(ttl_seconds * MILLISECONDS_PER_SECOND)
    wrapped = cipher.encrypt(plaintext, associated_data=_associated_data(claim_id, key["id"]))
    connection.execute(
        """INSERT INTO mcp_claim_tokens
        (id,token_hash,user_id,application_id,key_id,email,wrapped_key,expires_at_ms,
         delivery_status,delivery_attempts,created_at_ms,updated_at_ms)
        VALUES(?,?,?,?,?,?,?,?,'pending',0,?,?)""",
        (
            claim_id, hash_token(token), user_id, application_id, key["id"], email,
            wrapped, expires, at, at,
        ),
    )
    row = get_claim_row(connection, claim_id)
    return {"token": token, "claim": claim_view(row), "expires_at_ms": expires}


def _find_by_token(connection, token: str) -> Any:
    if not token or not token.startswith(CLAIM_PREFIX):
        raise MCPError(400, "CLAIM_TOKEN_INVALID", "领取链接无效")
    row = connection.execute(
        "SELECT * FROM mcp_claim_tokens WHERE token_hash=?", (hash_token(token),)
    ).fetchone()
    if row is None:
        raise MCPError(404, "CLAIM_NOT_FOUND", "领取链接无效或已被新的投递链接替代")
    return row


def consume_claim(
    connection,
    token: str,
    *,
    user_id: str,
    email_verified: bool = False,
    current_email: str | None = None,
    cipher: ClaimCipher,
    now: int | None = None,
) -> dict[str, Any]:
    """验证同账号、邮箱已验证、未过期且未消费，成功后返回一次 Key 明文。

    调用方必须提供事务；若解密失败或审计写入失败，事务回滚可保留领取机会。
    """
    if not user_id:
        raise MCPError(401, "UNAUTHORIZED", "请先登录后领取 Key")
    if not email_verified:
        raise MCPError(403, "EMAIL_NOT_VERIFIED", "请先完成邮箱验证再领取 Key")
    row = _find_by_token(connection, token)
    value = _row_dict(row)
    at = int(now if now is not None else now_ms())
    if value["consumed_at_ms"] is not None:
        raise MCPError(409, "CLAIM_ALREADY_USED", "领取链接已使用，不能再次显示 Key")
    if int(value["expires_at_ms"]) <= at:
        raise MCPError(410, "CLAIM_EXPIRED", "领取链接已过期，请在账户中重新发起投递")
    if not hmac.compare_digest(str(value["user_id"]), str(user_id)):
        raise MCPError(403, "CLAIM_OWNER_MISMATCH", "该领取链接属于其他用户")
    if current_email is not None:
        if not hmac.compare_digest(value["email"].lower(), current_email.strip().lower()):
            raise MCPError(403, "CLAIM_EMAIL_MISMATCH", "请使用申请时验证的邮箱领取")
    application = connection.execute(
        "SELECT * FROM mcp_developer_applications WHERE id=?", (value["application_id"],)
    ).fetchone()
    key_row = connection.execute(
        "SELECT * FROM mcp_api_keys WHERE id=?", (value["key_id"],)
    ).fetchone()
    if application is None or key_row is None:
        raise MCPError(410, "CLAIM_UNAVAILABLE", "申请或 Key 不存在")
    if application["user_id"] != user_id or key_row["user_id"] != user_id:
        raise MCPError(403, "CLAIM_OWNER_MISMATCH", "领取记录与账号绑定不一致")
    if key_row["revoked_at_ms"] is not None or key_row["status"] != "active":
        raise MCPError(410, "KEY_UNAVAILABLE", "Key 已吊销或暂停，不能再领取")
    if key_row["expires_at_ms"] is not None and int(key_row["expires_at_ms"]) <= at:
        raise MCPError(410, "KEY_EXPIRED", "Key 已过期，请轮换后再领取")

    plaintext = cipher.decrypt(
        value["wrapped_key"], associated_data=_associated_data(value["id"], value["key_id"])
    )
    cursor = connection.execute(
        "UPDATE mcp_claim_tokens SET consumed_at_ms=?,consumed_by_user_id=?,updated_at_ms=? "
        "WHERE id=? AND consumed_at_ms IS NULL",
        (at, user_id, at, value["id"]),
    )
    if getattr(cursor, "rowcount", 0) != 1:
        # 并发消费时另一请求已成功；不返回明文。
        raise MCPError(409, "CLAIM_ALREADY_USED", "领取链接已使用，不能再次显示 Key")
    write_audit(
        connection, action="claim.consume", result="success", key=dict(key_row),
        user_id=user_id, actor={"user_id": user_id},
        detail={"claim_id": value["id"]}, now=at,
    )
    return {
        "key": plaintext,
        "key_info": key_view(key_row),
        "claim_id": value["id"],
        "shown_once": True,
    }


def _rotate_delivery_token(connection, row: Mapping[str, Any], at: int) -> str:
    token = new_claim_token()
    # 未消费的 outbox 重试可以替换链接；旧 token 立即失效，避免多封邮件多链接。
    connection.execute(
        "UPDATE mcp_claim_tokens SET token_hash=?,updated_at_ms=? WHERE id=? "
        "AND consumed_at_ms IS NULL",
        (hash_token(token), at, row["id"]),
    )
    return token


def build_claim_url(base_url: str, token: str) -> str:
    base = (base_url or "").strip().rstrip("/")
    if not base:
        raise MCPError(500, "CLAIM_BASE_URL_MISSING", "缺少领取页基础地址")
    separator = "&" if "?" in base else "?"
    # 兼容两种配置：站点根地址，或主会话已配置的完整领取页（如 mcp-claim.html）。
    if base.endswith(("/account/mcp/claim", ".html", ".htm")):
        return f"{base}{separator}token={quote(token, safe='')}"
    return f"{base}/account/mcp/claim?token={quote(token, safe='')}"


def build_claim_message(
    *,
    to_email: str,
    claim_url: str,
    endpoint: str,
    docs_url: str = "",
    rpm: int = DEFAULT_RPM,
) -> tuple[str, str, str]:
    subject = "Marguerite 官方 MCP 接入与一次性 Key 领取"
    docs_line = f"接入文档：{docs_url}\n" if docs_url else ""
    text = (
        "你的 Marguerite 官方 MCP 申请已批准。\n\n"
        f"Endpoint：{endpoint}\n"
        f"{docs_line}"
        f"每分钟请求上限：{int(rpm)}（多进程部署的实际全局限流以服务端为准）\n"
        f"请在 15 分钟内登录同一账号并完成邮箱验证后领取，Key 仅显示一次：\n{claim_url}\n\n"
        "配置示例：\n"
        "Authorization: Bearer <YOUR_MGMCP_KEY>\n"
        'JSON-RPC initialize -> tools/list -> tools/call\n\n'
        "仅用于研究与模拟，不构成投资建议，不承诺收益；不提供真实券商下单或代客理财。\n"
        "如果这不是你的申请，请忽略本邮件并联系管理员吊销相关 Key。\n"
    )
    html = (
        "<p>你的 Marguerite 官方 MCP 申请已批准。</p>"
        f"<p>Endpoint：<code>{endpoint}</code><br>"
        f"每分钟请求上限：{int(rpm)}</p>"
        f"<p><a href=\"{claim_url}\">登录并一次性领取 Key</a>"
        "（链接 15 分钟内有效，仅显示一次）</p>"
        f"{f'<p><a href=\"{docs_url}\">接入文档</a></p>' if docs_url else ''}"
        "<p>仅用于研究与模拟，不构成投资建议，不承诺收益；"
        "不提供真实券商下单或代客理财。</p>"
    )
    return subject, text, html


def deliver_claim_email(
    connection,
    claim_id: str,
    *,
    sender: ClaimEmailSender,
    endpoint: str,
    claim_base_url: str,
    docs_url: str = "",
    token: str | None = None,
    now: int | None = None,
) -> dict[str, Any]:
    """发送领取邮件并推进 outbox；不重建 Key，也不在邮件中放明文 Key。

    首次投递可传入 create_claim_for_key 返回的 token。失败重试不传 token，
    函数会轮换未消费链接并增加 attempts。sender 抛异常时状态为 failed，
    异常文本不入库，只记录稳定错误码。
    """
    row = _row_dict(get_claim_row(connection, claim_id))
    if row["consumed_at_ms"] is not None:
        raise MCPError(409, "CLAIM_ALREADY_USED", "Key 已领取，不能再次发送领取邮件")
    at = int(now if now is not None else now_ms())
    attempts = int(row.get("delivery_attempts") or INITIAL_DELIVERY_ATTEMPTS)
    if attempts >= MAX_DELIVERY_ATTEMPTS:
        raise MCPError(
            HTTP_TOO_MANY_REQUESTS, "CLAIM_DELIVERY_ATTEMPTS_EXCEEDED", "邮件重试次数过多"
        )
    if token is None:
        token = _rotate_delivery_token(connection, row, at)
    else:
        if not hmac.compare_digest(hash_token(token), row["token_hash"]):
            raise MCPError(400, "CLAIM_TOKEN_MISMATCH", "传入的领取 token 与记录不匹配")
    claim_url = build_claim_url(claim_base_url, token)
    key_row = connection.execute("SELECT rpm FROM mcp_api_keys WHERE id=?", (row["key_id"],)).fetchone()
    rpm = int(key_row["rpm"]) if key_row is not None else 0
    subject, text, html = build_claim_message(
        to_email=row["email"], claim_url=claim_url, endpoint=endpoint,
        docs_url=docs_url, rpm=rpm,
    )
    connection.execute(
        "UPDATE mcp_claim_tokens SET delivery_status=?,delivery_attempts=?,"
        "last_attempt_at_ms=?,updated_at_ms=?,last_error_code='' WHERE id=?",
        (OUTBOX_SENDING, attempts + DELIVERY_ATTEMPT_INCREMENT, at, at, claim_id),
    )
    try:
        sender.send(to_email=row["email"], subject=subject, text=text, html=html)
    except Exception as exc:
        error_code = getattr(exc, "code", None) or "SMTP_SEND_FAILED"
        error_code = str(error_code)[:80]
        connection.execute(
            "UPDATE mcp_claim_tokens SET delivery_status=?,last_error_code=?,updated_at_ms=? "
            "WHERE id=?",
            (OUTBOX_FAILED, error_code, at, claim_id),
        )
        write_audit(
            connection, action="claim.email.send", result="failed",
            application_id=row["application_id"], user_id=row["user_id"],
            key_id=row["key_id"], detail={"claim_id": claim_id, "error_code": error_code}, now=at,
        )
        # 不抛异常：让调用方事务提交 failed outbox，随后可原 Key 重试。
        # 失败通过 delivery_status/last_error_code 和审计明确可见，不是静默成功。
        return claim_view(get_claim_row(connection, claim_id))
    connection.execute(
        "UPDATE mcp_claim_tokens SET delivery_status=?,sent_at_ms=?,last_error_code='',"
        "updated_at_ms=? WHERE id=?",
        (OUTBOX_SENT, at, at, claim_id),
    )
    write_audit(
        connection, action="claim.email.send", result="sent",
        application_id=row["application_id"], user_id=row["user_id"],
        key_id=row["key_id"],
        detail={"claim_id": claim_id, "attempt": attempts + DELIVERY_ATTEMPT_INCREMENT},
        now=at,
    )
    return claim_view(get_claim_row(connection, claim_id))


def retry_failed_delivery(
    connection,
    claim_id: str,
    *,
    sender: ClaimEmailSender,
    endpoint: str,
    claim_base_url: str,
    docs_url: str = "",
    now: int | None = None,
) -> dict[str, Any]:
    row = get_claim_row(connection, claim_id)
    if row["delivery_status"] == OUTBOX_SENT and row["consumed_at_ms"] is None:
        # 允许用户要求重发；仍只发领取链接并轮换 token，不重建 Key。
        pass
    return deliver_claim_email(
        connection, claim_id, sender=sender, endpoint=endpoint,
        claim_base_url=claim_base_url, docs_url=docs_url, token=None, now=now,
    )


def delivery_outbox(
    connection, *, status: str = OUTBOX_FAILED, limit: int = DEFAULT_OUTBOX_PAGE_LIMIT
) -> list[dict[str, Any]]:
    if status not in {OUTBOX_PENDING, OUTBOX_SENDING, OUTBOX_SENT, OUTBOX_FAILED}:
        raise MCPError(HTTP_UNPROCESSABLE_ENTITY, "OUTBOX_STATUS_INVALID", "邮件 outbox 状态非法")
    rows = connection.execute(
        "SELECT * FROM mcp_claim_tokens WHERE delivery_status=? AND consumed_at_ms IS NULL "
        "ORDER BY updated_at_ms ASC LIMIT ?",
        (status, max(MIN_OUTBOX_PAGE_LIMIT, min(int(limit), MAX_OUTBOX_PAGE_LIMIT))),
    ).fetchall()
    return [claim_view(row) for row in rows]
