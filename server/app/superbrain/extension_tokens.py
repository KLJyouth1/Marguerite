"""超脑扩展 API token 管理（设计稿 §5）。

- 短期：默认 24 小时，最长 7 天，过期自动失效；
- 绑定设备标识：签发时绑定 ``device_id``，校验时必须一致；
- 单独吊销：按 token 吊销；管理台一键吊销全部；
- 权限边界：token 只能调超脑接口（``/api/superbrain/*``），不能调
  用户 / 财务 / 支付接口——``can_access_path()`` 是唯一判定口径，
  接线层必须在鉴权后用它再拦一道；
- 明文只在签发时返回一次：服务端只存 SHA-256 哈希，日志与列表
  永远不含明文与完整哈希，只含 ``token_id``（哈希前 12 位）与掩码。

本模块纯标准库，不读密钥、不写磁盘、不发网络。
"""

from __future__ import annotations

import hashlib
import secrets
from dataclasses import dataclass, field
from datetime import datetime, timedelta, timezone
from typing import Optional

TOKEN_PREFIX = "sb_"
DEFAULT_TTL = timedelta(hours=24)
MAX_TTL = timedelta(days=7)

# token 唯一允许的接口前缀（超脑接口）。其余一律拒绝。
ALLOWED_PATH_PREFIXES = ("/api/superbrain/",)
# 明确禁止的接口族：哪怕将来有人把前缀放宽，这些也永远禁。
FORBIDDEN_PATH_PREFIXES = (
    "/api/v1/users", "/api/v1/orgs", "/api/v1/auth", "/api/v1/billing",
    "/api/v1/payments", "/api/v1/quota", "/api/v1/memberships",
    "/api/payments", "/api/admin/users", "/api/admin/finance",
    "/api/license", "/api/v1/admin/guardian/finance",
)
ALLOWED_SCOPES = frozenset({"superbrain:read", "superbrain:act"})


def _now() -> datetime:
    return datetime.now(timezone.utc)


def _parse_ts(value: str) -> datetime:
    parsed = datetime.fromisoformat(value)
    if parsed.tzinfo is None:
        parsed = parsed.replace(tzinfo=timezone.utc)
    return parsed


def hash_token(plaintext: str) -> str:
    """服务端唯一存储形式：SHA-256 哈希（hex）。明文永不落库。"""
    return hashlib.sha256(plaintext.encode("utf-8")).hexdigest()


def can_access_path(path: str) -> bool:
    """token 能否调该路径：只允许超脑接口前缀；用户/财务/支付一律禁。

    接线层对每个带扩展 token 的请求都必须调本函数；不要只靠路由挂载
    位置来保证——路由一旦挂错，边界就没了。
    """
    normalized = (path or "").split("?", 1)[0]
    if any(normalized.startswith(p) for p in FORBIDDEN_PATH_PREFIXES):
        return False
    return any(normalized.startswith(p) for p in ALLOWED_PATH_PREFIXES)


@dataclass
class ExtensionToken:
    """一条扩展 token 的服务端记录（不含明文）。"""

    token_id: str  # 哈希前 12 位，仅用于展示与吊销定位
    token_hash: str
    device_id: str
    device_label: str = ""
    issued_by: str = "noah"
    scopes: tuple[str, ...] = ("superbrain:read", "superbrain:act")
    issued_at: str = field(default_factory=lambda: _now().isoformat())
    expires_at: str = ""
    revoked_at: Optional[str] = None
    last_used_at: Optional[str] = None
    use_count: int = 0

    def is_expired(self, *, now: Optional[datetime] = None) -> bool:
        return (now or _now()) >= _parse_ts(self.expires_at)

    def is_active(self, *, now: Optional[datetime] = None) -> bool:
        return self.revoked_at is None and not self.is_expired(now=now)

    def public_view(self) -> dict:
        """管理台列表视图：无明文、无完整哈希。"""
        return {
            "token_id": self.token_id,
            "device_id": self.device_id,
            "device_label": self.device_label,
            "issued_by": self.issued_by,
            "scopes": list(self.scopes),
            "issued_at": self.issued_at,
            "expires_at": self.expires_at,
            "revoked_at": self.revoked_at,
            "last_used_at": self.last_used_at,
            "use_count": self.use_count,
            "active": self.is_active(),
        }


@dataclass
class IssuedToken:
    """签发结果：``plaintext`` 只在这里出现一次，调用方返回给签发者后
    必须立即丢弃，不要再存、不要再记日志。"""

    plaintext: str
    record: ExtensionToken


class TokenStore:
    """扩展 token 内存库。跨重启持久化（SQLite 表 + 迁移）是接线待办，
    见 REPORT.md；不要把内存态当成已落库。"""

    def __init__(self) -> None:
        self._by_hash: dict[str, ExtensionToken] = {}

    def issue(self, *, device_id: str, device_label: str = "",
              issued_by: str = "noah",
              ttl: Optional[timedelta] = None,
              scopes: tuple[str, ...] = ("superbrain:read", "superbrain:act"),
              now: Optional[datetime] = None) -> IssuedToken:
        """签发一条短期、绑定设备的 token。明文只返回一次。"""
        if not device_id or not device_id.strip():
            raise ValueError("签发扩展 token 必须绑定设备标识 device_id")
        if any(s not in ALLOWED_SCOPES for s in scopes):
            raise ValueError(f"token scope 只允许 {sorted(ALLOWED_SCOPES)}")
        ttl = ttl or DEFAULT_TTL
        if ttl <= timedelta(0) or ttl > MAX_TTL:
            raise ValueError("token 有效期须大于 0 且不超过 7 天")
        moment = now or _now()
        plaintext = TOKEN_PREFIX + secrets.token_urlsafe(32)
        digest = hash_token(plaintext)
        record = ExtensionToken(
            token_id=digest[:12], token_hash=digest,
            device_id=device_id.strip(), device_label=device_label,
            issued_by=issued_by, scopes=tuple(scopes),
            issued_at=moment.isoformat(),
            expires_at=(moment + ttl).isoformat(),
        )
        self._by_hash[digest] = record
        return IssuedToken(plaintext=plaintext, record=record)

    def verify(self, plaintext: str, *, device_id: Optional[str] = None,
               now: Optional[datetime] = None) -> Optional[ExtensionToken]:
        """校验 token：明文哈希比对 + 未吊销 + 未过期 + 设备一致。

        设备不一致返回 None（不区分“不存在 / 已吊销 / 设备不对”，
        避免向调用方泄露 token 存在性）。
        成功时更新 ``last_used_at`` / ``use_count``（只读统计，不含明文）。
        """
        if not plaintext or not plaintext.startswith(TOKEN_PREFIX):
            return None
        record = self._by_hash.get(hash_token(plaintext))
        if record is None or not record.is_active(now=now):
            return None
        if device_id is not None and device_id != record.device_id:
            return None
        moment = now or _now()
        record.last_used_at = moment.isoformat()
        record.use_count += 1
        return record

    def revoke(self, token_id: str, *, now: Optional[datetime] = None) -> bool:
        """按 token_id 单独吊销。返回是否命中（未命中返回 False，不抛错）。"""
        for record in self._by_hash.values():
            if record.token_id == token_id and record.revoked_at is None:
                record.revoked_at = (now or _now()).isoformat()
                return True
        return False

    def revoke_all(self, *, now: Optional[datetime] = None) -> int:
        """管理台一键吊销全部：返回本次新吊销的条数。"""
        moment = now or _now()
        count = 0
        for record in self._by_hash.values():
            if record.revoked_at is None:
                record.revoked_at = moment.isoformat()
                count += 1
        return count

    def list_tokens(self) -> list[dict]:
        return [r.public_view() for r in self._by_hash.values()]

    def active_count(self, *, now: Optional[datetime] = None) -> int:
        return sum(1 for r in self._by_hash.values() if r.is_active(now=now))
