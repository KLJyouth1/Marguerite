"""Persistent ComfyUI endpoint configuration with protected auth secrets.

Non-secret fields and only encrypted credentials are stored in
``<studio>/comfyui/endpoints.json``.  On Windows the random Fernet key itself is
protected by DPAPI (current user); other platforms use a ``0600`` key file.
Environment-variable credentials never touch this store.
"""

from __future__ import annotations

import asyncio
import json
import logging
import os
import re
import stat
import sys
import time
import uuid
from pathlib import Path
from typing import Any

from cryptography.fernet import Fernet, InvalidToken

from opensquilla.gateway.comfyui_client import (
    ComfyClientError,
    normalize_base_url,
    redact_payload,
    valid_secret_env_name,
)
from opensquilla.observability.redact import scrub_text

logger = logging.getLogger(__name__)

REDACTED = "[redacted]"
_SCHEMA_VERSION = 1
_NAME_RE = re.compile(r"^[^\x00-\x1f]{1,80}$")
_ENDPOINT_ID_RE = re.compile(r"^ce_[0-9a-f]{8,32}$")
_AUTH_TYPES = {"none", "bearer", "basic", "api_key"}


def _bool_field(name: str, value: Any, default: bool) -> bool:
    if value is None:
        return default
    if not isinstance(value, bool):
        raise ComfyClientError("COMFY_FLAG_INVALID", f"{name} 必须是 JSON 布尔值")
    return value


def _now_iso() -> str:
    return time.strftime("%Y-%m-%dT%H:%M:%S%z")


def _atomic_write(path: Path, payload: dict[str, Any]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    temporary = path.with_suffix(path.suffix + ".tmp")
    fd = os.open(temporary, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600)
    try:
        with os.fdopen(fd, "w", encoding="utf-8") as handle:
            json.dump(payload, handle, ensure_ascii=False, indent=2)
            handle.flush()
            os.fsync(handle.fileno())
        os.replace(temporary, path)
        if os.name != "nt":
            os.chmod(path, stat.S_IRUSR | stat.S_IWUSR)
    finally:
        try:
            temporary.unlink(missing_ok=True)
        except OSError as exc:
            logger.warning("comfyui store temp cleanup failed: %s", exc)


class EndpointStore:
    def __init__(self, root: Path):
        self.root = Path(root)
        self.path = self.root / "endpoints.json"
        self._fernet: Fernet | None = None
        self._write_lock = asyncio.Lock()

    # -- key protection -----------------------------------------------------
    def _load_fernet(self) -> Fernet:
        if self._fernet is not None:
            return self._fernet
        self.root.mkdir(parents=True, exist_ok=True)
        if sys.platform.startswith("win"):
            self._fernet = self._load_windows_dpapi_key()
        else:
            key_path = self.root / "endpoint.key"
            if key_path.is_file():
                key = key_path.read_bytes().strip()
            else:
                key = Fernet.generate_key()
                fd = os.open(key_path, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600)
                with os.fdopen(fd, "wb") as handle:
                    handle.write(key)
                os.chmod(key_path, stat.S_IRUSR | stat.S_IWUSR)
            try:
                self._fernet = Fernet(key)
            except ValueError as exc:
                raise ComfyClientError(
                    "COMFY_CREDENTIAL_KEY_INVALID", "ComfyUI 凭据密钥文件损坏"
                ) from exc
        return self._fernet

    def _load_windows_dpapi_key(self) -> Fernet:
        from opensquilla.sandbox.backend.windows_default_identity import (
            protect_password,
            unprotect_password,
        )

        key_path = self.root / "endpoint-key.dpapi"
        if key_path.is_file():
            protected = key_path.read_text(encoding="ascii").strip()
            try:
                key = unprotect_password(protected).encode("ascii")
            except (OSError, ValueError, UnicodeError) as exc:
                raise ComfyClientError(
                    "COMFY_CREDENTIAL_KEY_UNAVAILABLE",
                    "无法通过当前 Windows 用户解密 ComfyUI 凭据；请重新录入密钥",
                ) from exc
        else:
            key = Fernet.generate_key()
            protected = protect_password(key.decode("ascii"))
            _atomic_write_text_private(key_path, protected)
            try:
                key = unprotect_password(protected).encode("ascii")
            except (OSError, UnicodeError) as exc:
                raise ComfyClientError(
                    "COMFY_CREDENTIAL_KEY_UNAVAILABLE", "DPAPI 密钥回读失败"
                ) from exc
        try:
            return Fernet(key)
        except ValueError as exc:
            raise ComfyClientError(
                "COMFY_CREDENTIAL_KEY_INVALID", "ComfyUI DPAPI 密钥损坏"
            ) from exc

    def encrypt_secret(self, secret: str) -> str:
        token = self._load_fernet().encrypt(secret.encode("utf-8"))
        return token.decode("ascii")

    def decrypt_secret(self, encrypted: str) -> str:
        try:
            return self._load_fernet().decrypt(encrypted.encode("ascii")).decode("utf-8")
        except (InvalidToken, ValueError, UnicodeError) as exc:
            raise ComfyClientError(
                "COMFY_AUTH_DECRYPT_FAILED",
                "无法解密端点鉴权信息；请重新保存密钥",
            ) from exc

    # -- JSON store ---------------------------------------------------------
    def _read(self) -> list[dict[str, Any]]:
        if not self.path.is_file():
            return []
        try:
            data = json.loads(self.path.read_text(encoding="utf-8"))
        except (OSError, json.JSONDecodeError) as exc:
            raise ComfyClientError(
                "COMFY_ENDPOINT_STORE_INVALID", "ComfyUI 端点配置文件无法读取"
            ) from exc
        if not isinstance(data, dict) or data.get("schemaVersion") != _SCHEMA_VERSION:
            raise ComfyClientError(
                "COMFY_ENDPOINT_STORE_INVALID", "ComfyUI 端点配置版本不受支持"
            )
        endpoints = data.get("endpoints")
        if not isinstance(endpoints, list):
            raise ComfyClientError(
                "COMFY_ENDPOINT_STORE_INVALID", "ComfyUI endpoints 必须是数组"
            )
        return [dict(item) for item in endpoints if isinstance(item, dict)]

    def _write(self, endpoints: list[dict[str, Any]]) -> None:
        _atomic_write(
            self.path, {"schemaVersion": _SCHEMA_VERSION, "endpoints": endpoints}
        )

    def list_public(self) -> list[dict[str, Any]]:
        return [self.public_view(item) for item in self._read()]

    def get(self, endpoint_id: str) -> dict[str, Any]:
        if not _ENDPOINT_ID_RE.fullmatch(endpoint_id or ""):
            raise ComfyClientError("COMFY_ENDPOINT_ID_INVALID", "端点 id 非法")
        endpoint = next((item for item in self._read() if item.get("id") == endpoint_id), None)
        if endpoint is None:
            raise ComfyClientError(
                "COMFY_ENDPOINT_NOT_FOUND", "ComfyUI 端点不存在", status_code=404
            )
        return endpoint

    def with_secret(self, endpoint: dict[str, Any]) -> dict[str, Any]:
        resolved = json.loads(json.dumps(endpoint, ensure_ascii=False))
        auth = resolved.setdefault("auth", {})
        encrypted = str(auth.pop("secretEnc", "") or "")
        existing_secret = str(auth.pop("secret", "") or "")
        if existing_secret:
            # An explicit in-memory/probe secret wins over stale ciphertext;
            # this also makes with_secret() idempotent.  public_view() never
            # copies this field.
            auth["secret"] = existing_secret
        elif encrypted:
            auth["secret"] = self.decrypt_secret(encrypted)
        return resolved

    def public_view(self, endpoint: dict[str, Any]) -> dict[str, Any]:
        auth = endpoint.get("auth") if isinstance(endpoint.get("auth"), dict) else {}
        encrypted = bool(auth.get("secretEnc"))
        env_name = str(auth.get("secretEnv") or "")
        env_present = bool(env_name and os.environ.get(env_name))
        return {
            "id": endpoint.get("id"),
            "name": endpoint.get("name"),
            "baseUrl": endpoint.get("baseUrl"),
            "enabled": endpoint.get("enabled", True),
            "allowTrustedNetwork": bool(endpoint.get("allowTrustedNetwork")),
            "timeoutSec": endpoint.get("timeoutSec"),
            "createdAt": endpoint.get("createdAt"),
            "updatedAt": endpoint.get("updatedAt"),
            "lastDiagnostic": endpoint.get("lastDiagnostic"),
            "auth": {
                "type": auth.get("type") or "none",
                "username": auth.get("username") or "",
                "headerName": auth.get("headerName") or "",
                "secretEnv": env_name,
                "hasSecret": encrypted or env_present,
                "secretSource": "encrypted" if encrypted else ("env" if env_present else "none"),
                "secretRedacted": True,
            },
        }

    def upsert(
        self, body: dict[str, Any], *, endpoint_id: str | None = None
    ) -> dict[str, Any]:
        return self._upsert_locked(body, endpoint_id=endpoint_id)

    async def upsert_async(
        self, body: dict[str, Any], *, endpoint_id: str | None = None
    ) -> dict[str, Any]:
        async with self._write_lock:
            return self._upsert_locked(body, endpoint_id=endpoint_id)

    def _upsert_locked(
        self, body: dict[str, Any], *, endpoint_id: str | None = None
    ) -> dict[str, Any]:
        endpoints = self._read()
        existing = None
        if endpoint_id is not None:
            existing = next((item for item in endpoints if item.get("id") == endpoint_id), None)
            if existing is None:
                raise ComfyClientError(
                    "COMFY_ENDPOINT_NOT_FOUND", "ComfyUI 端点不存在", status_code=404
                )
        name = str(body.get("name") or (existing or {}).get("name") or "").strip()
        if not _NAME_RE.fullmatch(name):
            raise ComfyClientError("COMFY_ENDPOINT_NAME_INVALID", "名称须为 1–80 个非控制字符")
        base_url = normalize_base_url(
            str(body.get("baseUrl") or (existing or {}).get("baseUrl") or ""),
            allow_trusted_network=bool(
                body.get("allowTrustedNetwork", (existing or {}).get("allowTrustedNetwork"))
            ),
        )
        timeout = body.get("timeoutSec", (existing or {}).get("timeoutSec", 20))
        if isinstance(timeout, bool) or not isinstance(timeout, (int, float)):
            raise ComfyClientError("COMFY_TIMEOUT_INVALID", "timeoutSec 必须是数字")
        if not 2 <= float(timeout) <= 120:
            raise ComfyClientError("COMFY_TIMEOUT_INVALID", "timeoutSec 必须在 2–120 秒之间")

        old_auth_value = (existing or {}).get("auth")
        old_auth = old_auth_value if isinstance(old_auth_value, dict) else {}
        raw_auth = body.get("auth") if isinstance(body.get("auth"), dict) else {}
        auth_type = str(raw_auth.get("type") or old_auth.get("type") or "none")
        if auth_type not in _AUTH_TYPES:
            raise ComfyClientError("COMFY_AUTH_TYPE_INVALID", "不支持的鉴权类型")
        secret_env = str(raw_auth.get("secretEnv", old_auth.get("secretEnv", "")) or "").strip()
        if secret_env and not valid_secret_env_name(secret_env):
            raise ComfyClientError("COMFY_AUTH_ENV_INVALID", "鉴权环境变量名非法")
        header_name = str(
            raw_auth.get("headerName", old_auth.get("headerName", "X-API-Key")) or "X-API-Key"
        )
        if not re.fullmatch(r"^[A-Za-z0-9-]{1,64}$", header_name):
            raise ComfyClientError("COMFY_AUTH_HEADER_INVALID", "鉴权头名称非法")
        username = str(raw_auth.get("username", old_auth.get("username", "")) or "")[:200]
        secret = raw_auth.get("secret")
        encrypted = str(old_auth.get("secretEnc") or "")
        if raw_auth.get("clearSecret") is True or (
            secret_env
            and not secret
            and ("secretEnv" in raw_auth or "secret" in raw_auth)
        ):
            # An explicit PATCH that selects env auth must not keep using a
            # previous encrypted token behind the operator's back.
            encrypted = ""
        elif secret == REDACTED:
            secret = None
        if isinstance(secret, str) and secret:
            if len(secret) > 4096:
                raise ComfyClientError("COMFY_AUTH_SECRET_INVALID", "密钥过长")
            encrypted = self.encrypt_secret(secret)
        elif isinstance(secret, str) and not secret and secret_env:
            # Explicit empty secret + env name switches an existing encrypted
            # endpoint to environment-only auth.  PATCH without a secret field
            # still preserves the old ciphertext.
            encrypted = ""
        elif auth_type == "none":
            encrypted = ""
            secret_env = ""
        if auth_type != "none" and not encrypted and not secret_env:
            raise ComfyClientError(
                "COMFY_AUTH_SECRET_REQUIRED",
                "启用鉴权时必须提供 secret 或 secretEnv；更新时保留 [redacted] 可沿用旧密钥",
            )

        now = _now_iso()
        endpoint = {
            "id": endpoint_id or f"ce_{uuid.uuid4().hex[:12]}",
            "name": name,
            "baseUrl": base_url,
            "enabled": _bool_field(
                "enabled",
                body.get("enabled"),
                bool((existing or {}).get("enabled", True)),
            ),
            "allowTrustedNetwork": _bool_field(
                "allowTrustedNetwork",
                body.get("allowTrustedNetwork"),
                bool((existing or {}).get("allowTrustedNetwork", False)),
            ),
            "timeoutSec": float(timeout),
            "auth": {
                "type": auth_type,
                "username": username if auth_type == "basic" else "",
                "headerName": header_name if auth_type == "api_key" else "",
                "secretEnv": secret_env,
                "secretEnc": encrypted,
            },
            "createdAt": (existing or {}).get("createdAt") or now,
            "updatedAt": now,
            "lastDiagnostic": (existing or {}).get("lastDiagnostic"),
        }
        if existing is None:
            endpoints.append(endpoint)
        else:
            endpoints = [endpoint if item.get("id") == endpoint_id else item for item in endpoints]
        self._write(endpoints)
        return endpoint

    async def delete(self, endpoint_id: str) -> None:
        async with self._write_lock:
            endpoints = self._read()
            if not any(item.get("id") == endpoint_id for item in endpoints):
                raise ComfyClientError(
                    "COMFY_ENDPOINT_NOT_FOUND", "ComfyUI 端点不存在", status_code=404
                )
            self._write([item for item in endpoints if item.get("id") != endpoint_id])

    async def record_diagnostic(
        self, endpoint_id: str, diagnostic: dict[str, Any]
    ) -> None:
        async with self._write_lock:
            self._record_diagnostic_locked(endpoint_id, diagnostic)

    def _record_diagnostic_locked(
        self, endpoint_id: str, diagnostic: dict[str, Any]
    ) -> None:
        endpoints = self._read()
        for item in endpoints:
            if item.get("id") != endpoint_id:
                continue
            safe = json.loads(json.dumps(diagnostic, ensure_ascii=False, default=str))
            safe = redact_payload(safe)
            if not safe.get("ok"):
                message = scrub_text(str(safe.get("message") or ""))[:500]
                safe["message"] = message
            item["lastDiagnostic"] = safe
            # Diagnostics are not configuration mutations: updatedAt must stay
            # stable for the validated-submission race check.
            self._write(endpoints)
            return


def _atomic_write_text_private(path: Path, text: str) -> None:
    fd = os.open(path, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600)
    with os.fdopen(fd, "w", encoding="ascii") as handle:
        handle.write(text)
    if os.name != "nt":
        os.chmod(path, stat.S_IRUSR | stat.S_IWUSR)
