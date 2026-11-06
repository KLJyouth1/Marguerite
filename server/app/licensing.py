from __future__ import annotations

import base64
from datetime import datetime, timedelta, timezone
import json
import secrets
from typing import Mapping

from cryptography.exceptions import InvalidSignature
from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey, Ed25519PublicKey

ENTITLEMENT_LIFETIME = timedelta(days=14)


class LicenseTokenError(ValueError):
    def __init__(self, code: str) -> None:
        self.code = code
        super().__init__(code)


def _b64(data: bytes) -> str:
    return base64.urlsafe_b64encode(data).decode("ascii").rstrip("=")


def _unb64(value: str) -> bytes:
    return base64.urlsafe_b64decode(value + "=" * (-len(value) % 4))


def _segment(value: dict) -> str:
    return _b64(json.dumps(value, ensure_ascii=False, sort_keys=True, separators=(",", ":")).encode("utf-8"))


def sign_entitlement(
    private_key: str,
    key_id: str,
    subject: str,
    tier: str,
    features: list[str],
    now: datetime | None = None,
) -> tuple[str, dict]:
    moment = now or datetime.now(timezone.utc)
    issued_at = int(moment.timestamp())
    payload = {
        "sub": subject,
        "tier": tier,
        "features": features,
        "issued_at": issued_at,
        "exp": issued_at + int(ENTITLEMENT_LIFETIME.total_seconds()),
        "nonce": secrets.token_urlsafe(18),
        "kid": key_id,
    }
    header = {"alg": "EdDSA", "kid": key_id, "typ": "JWT"}
    unsigned = f"{_segment(header)}.{_segment(payload)}"
    key = Ed25519PrivateKey.from_private_bytes(_unb64(private_key))
    token = f"{unsigned}.{_b64(key.sign(unsigned.encode('ascii')))}"
    return token, payload


def verify_entitlement(
    token: str,
    public_keys: Mapping[str, str],
    now: datetime | None = None,
) -> dict:
    try:
        header_part, payload_part, signature_part = token.split(".")
        header = json.loads(_unb64(header_part))
        payload = json.loads(_unb64(payload_part))
        signature = _unb64(signature_part)
    except (ValueError, TypeError, json.JSONDecodeError) as exc:
        raise LicenseTokenError("TOKEN_MALFORMED") from exc
    if not isinstance(header, dict) or not isinstance(payload, dict):
        raise LicenseTokenError("TOKEN_MALFORMED")
    if header.get("alg") != "EdDSA" or header.get("typ") != "JWT":
        raise LicenseTokenError("TOKEN_MALFORMED")
    key_id = header.get("kid")
    if not isinstance(key_id, str) or payload.get("kid") != key_id:
        raise LicenseTokenError("TOKEN_KEY_UNKNOWN")
    if key_id not in public_keys:
        raise LicenseTokenError("TOKEN_KEY_UNKNOWN")
    required = {"sub", "tier", "features", "issued_at", "exp", "nonce", "kid"}
    if not required.issubset(payload) or not isinstance(payload["features"], list):
        raise LicenseTokenError("TOKEN_MALFORMED")
    if any(not isinstance(feature, str) for feature in payload["features"]):
        raise LicenseTokenError("TOKEN_MALFORMED")
    if not isinstance(payload["issued_at"], int) or not isinstance(payload["exp"], int):
        raise LicenseTokenError("TOKEN_MALFORMED")
    try:
        public_key = Ed25519PublicKey.from_public_bytes(_unb64(public_keys[key_id]))
        public_key.verify(signature, f"{header_part}.{payload_part}".encode("ascii"))
    except (InvalidSignature, ValueError, TypeError) as exc:
        raise LicenseTokenError("TOKEN_SIGNATURE_INVALID") from exc
    moment = now or datetime.now(timezone.utc)
    if payload["exp"] <= int(moment.timestamp()):
        raise LicenseTokenError("TOKEN_EXPIRED")
    return payload
