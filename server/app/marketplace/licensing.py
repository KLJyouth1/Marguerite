"""市场许可令牌、设备指纹与水印标识。

技术边界的诚实说明（方案文档同款）：
- Ed25519 签名保证「令牌内容不可伪造」，不保证「拿到令牌的人不会复制」。
- 设备绑定把可用性收敛到已激活设备，越权复制需要同时伪造令牌与设备指纹。
- 水印标识用于追溯购买来源，是「提高成本 + 可追责」，不是「不可破解」。
"""
from __future__ import annotations

import base64
from datetime import datetime, timezone
import hashlib
import hmac
import json
import secrets
from typing import Mapping

from cryptography.exceptions import InvalidSignature
from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey, Ed25519PublicKey

TOKEN_TYPE = "MLT"
REQUIRED_CLAIMS = {
    "typ", "lid", "oid", "pid", "tier", "sub", "dvh", "features", "models",
    "wm", "iat", "exp", "offline_until", "hb", "kid", "nonce",
}


class MarketLicenseError(ValueError):
    def __init__(self, code: str) -> None:
        self.code = code
        super().__init__(code)


def b64(data: bytes) -> str:
    return base64.urlsafe_b64encode(data).decode("ascii").rstrip("=")


def unb64(value: str) -> bytes:
    return base64.urlsafe_b64decode(value + "=" * (-len(value) % 4))


def segment(value: dict) -> str:
    return b64(json.dumps(value, ensure_ascii=False, sort_keys=True, separators=(",", ":")).encode("utf-8"))


def device_hash(privacy_salt: str, fingerprint: str) -> str:
    value = (fingerprint or "").strip()
    if not value:
        raise MarketLicenseError("DEVICE_FINGERPRINT_REQUIRED")
    return hashlib.sha256((privacy_salt + value).encode("utf-8")).hexdigest()


def sign_market_license(private_key: str, key_id: str, claims: dict) -> tuple[str, dict]:
    payload = dict(claims)
    payload.setdefault("typ", "market-license")
    payload.setdefault("kid", key_id)
    payload.setdefault("nonce", secrets.token_urlsafe(18))
    header = {"alg": "EdDSA", "kid": key_id, "typ": TOKEN_TYPE}
    unsigned = f"{segment(header)}.{segment(payload)}"
    key = Ed25519PrivateKey.from_private_bytes(unb64(private_key))
    return f"{unsigned}.{b64(key.sign(unsigned.encode('ascii')))}", payload


def verify_market_license(token: str, public_keys: Mapping[str, str], now: datetime | None = None) -> dict:
    try:
        header_part, payload_part, signature_part = token.split(".")
        header = json.loads(unb64(header_part))
        payload = json.loads(unb64(payload_part))
        signature = unb64(signature_part)
    except (ValueError, TypeError, json.JSONDecodeError) as exc:
        raise MarketLicenseError("TOKEN_MALFORMED") from exc
    if not isinstance(header, dict) or not isinstance(payload, dict):
        raise MarketLicenseError("TOKEN_MALFORMED")
    if header.get("alg") != "EdDSA" or header.get("typ") != TOKEN_TYPE:
        raise MarketLicenseError("TOKEN_MALFORMED")
    key_id = header.get("kid")
    if not isinstance(key_id, str) or payload.get("kid") != key_id or key_id not in public_keys:
        raise MarketLicenseError("TOKEN_KEY_UNKNOWN")
    if not REQUIRED_CLAIMS.issubset(payload):
        raise MarketLicenseError("TOKEN_MALFORMED")
    if not isinstance(payload["features"], list) or not isinstance(payload["models"], list):
        raise MarketLicenseError("TOKEN_MALFORMED")
    if not isinstance(payload["iat"], int) or not isinstance(payload["exp"], int):
        raise MarketLicenseError("TOKEN_MALFORMED")
    try:
        public_key = Ed25519PublicKey.from_public_bytes(unb64(public_keys[key_id]))
        public_key.verify(signature, f"{header_part}.{payload_part}".encode("ascii"))
    except (InvalidSignature, ValueError, TypeError) as exc:
        raise MarketLicenseError("TOKEN_SIGNATURE_INVALID") from exc
    moment = now or datetime.now(timezone.utc)
    if payload["exp"] <= int(moment.timestamp()):
        raise MarketLicenseError("TOKEN_EXPIRED")
    return payload


def watermark_code(secret: str, license_id: str, order_id: str, buyer_email: str, product_id: str) -> str:
    key = secret or "marguerite-market-watermark"
    message = f"{license_id}|{order_id}|{buyer_email.lower()}|{product_id}".encode("utf-8")
    return hmac.new(key.encode("utf-8"), message, hashlib.sha256).hexdigest()[:32]


def watermark_manifest(code: str, buyer_email: str, level: str) -> dict:
    buyer_fingerprint = hashlib.sha256(buyer_email.strip().lower().encode("utf-8")).hexdigest()[:16]
    points = ["bundle_manifest", "generated_file_header", "agent_prompt_footer"]
    if level == "aggressive":
        points += ["archive_comment", "config_default_key", "about_dialog"]
    return {
        "code": code,
        "buyer_fingerprint": buyer_fingerprint,
        "level": level,
        "injection_points": points,
        "redundancy": len(points),
        "purpose": "溯源与提高仿制成本",
        "boundary": "水印可被移除或伪造，不构成防破解保证",
    }


def version_tuple(value: str) -> tuple[int, ...]:
    parts: list[int] = []
    for piece in (value or "0").split("."):
        digits = "".join(ch for ch in piece if ch.isdigit())
        parts.append(int(digits) if digits else 0)
    while len(parts) < 3:
        parts.append(0)
    return tuple(parts)


def version_less(left: str, right: str) -> bool:
    return version_tuple(left) < version_tuple(right)
