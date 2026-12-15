"""上游凭证的信封加密。

数据库只保存密文；密钥来自环境变量 ``GW_SECRET_KEY``（不落库、不进仓库）。
未配置密钥时，``vault`` 形态的渠道在写入/调用时会明确报错，而不是退化成明文。
"""
from __future__ import annotations

import base64
import hashlib
import os

from cryptography.hazmat.primitives.ciphers.aead import AESGCM

from app.errors import ApiError

_CONTEXT = b"marguerite-gateway-channel-v1"


def _key() -> bytes:
    raw = os.environ.get("GW_SECRET_KEY", "").strip()
    if len(raw) < 16:
        raise ApiError(
            500,
            "GW_SECRET_KEY_MISSING",
            "vault 凭证需要配置 GW_SECRET_KEY（至少 16 字符）；未配置时拒绝以明文保存",
        )
    return hashlib.sha256(raw.encode("utf-8")).digest()


def vault_ready() -> bool:
    """密钥库是否真正可用：与 ``_key()`` 用同一口径（至少 16 字符）。

    只判「变量非空」会撒谎：密钥已配但短于 16 字符时，管理台仍会显示
    「密钥库已启用」，而 ``seal()`` 实际仍抛 500。所有对外展示密钥库
    启用状态的地方（管理台模型页、启动自检）都应以本函数为准。
    """
    return len(os.environ.get("GW_SECRET_KEY", "").strip()) >= 16


def seal(plaintext: str) -> str:
    if not plaintext:
        raise ApiError(422, "SECRET_EMPTY", "凭证不能为空")
    nonce = os.urandom(12)
    ciphertext = AESGCM(_key()).encrypt(nonce, plaintext.encode("utf-8"), _CONTEXT)
    return base64.urlsafe_b64encode(nonce + ciphertext).decode("ascii")


def open_sealed(token: str) -> str:
    if not token:
        return ""
    try:
        raw = base64.urlsafe_b64decode(token.encode("ascii"))
        nonce, ciphertext = raw[:12], raw[12:]
        return AESGCM(_key()).decrypt(nonce, ciphertext, _CONTEXT).decode("utf-8")
    except ApiError:
        raise
    except Exception as exc:
        raise ApiError(500, "SECRET_UNREADABLE", "渠道凭证无法解密，请重新录入") from exc
