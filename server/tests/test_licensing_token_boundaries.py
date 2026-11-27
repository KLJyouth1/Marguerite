"""licensing.verify_entitlement 的结构性伪造边界补测（任务#13）。

test_license.py 已覆盖「改 payload / 未知 kid / 过期 / 伪造签名」，但 verify_entitlement
在验签之前还有一长串**结构校验**分支（段数、alg/typ、dict 类型、必备字段、features
类型、issued_at/exp 类型、kid 一致性）。这些分支此前无测试——它们正是「畸形 token
绕过验签」的高危入口。本文件逐条钉死每个分支返回的 LicenseTokenError.code，并验证
合法 token 往返与「换公钥验签」必须失败。

纯单元测试：自生成 Ed25519 密钥，不依赖 client / 数据库。
"""
from __future__ import annotations

import base64
import json
import time

import pytest
from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey
from cryptography.hazmat.primitives.serialization import Encoding, NoEncryption, PrivateFormat, PublicFormat

from app.licensing import LicenseTokenError, sign_entitlement, verify_entitlement

KID = "unit-key-1"


def _b64(data: bytes) -> str:
    return base64.urlsafe_b64encode(data).decode("ascii").rstrip("=")


def _seg(value) -> str:
    return _b64(json.dumps(value, sort_keys=True, separators=(",", ":")).encode("utf-8"))


@pytest.fixture(scope="module")
def keys():
    private = Ed25519PrivateKey.generate()
    private_raw = private.private_bytes(Encoding.Raw, PrivateFormat.Raw, NoEncryption())
    public_raw = private.public_key().public_bytes(Encoding.Raw, PublicFormat.Raw)
    return {
        "private": _b64(private_raw),
        "public": {KID: _b64(public_raw)},
    }


def _header(kid: str = KID, alg: str = "EdDSA", typ: str = "JWT") -> dict:
    return {"alg": alg, "kid": kid, "typ": typ}


def _payload(kid: str = KID, **overrides) -> dict:
    now = int(time.time())
    base = {
        "sub": "subject-1", "tier": "personal_commercial", "features": ["workbench.chat"],
        "issued_at": now, "exp": now + 3600, "nonce": "nonce-1", "kid": kid,
    }
    base.update(overrides)
    return base


def _token(header, payload, signature: bytes = b"\x00" * 64) -> str:
    # 结构校验在验签之前触发，畸形用例无需真实签名。
    return f"{_seg(header)}.{_seg(payload)}.{_b64(signature)}"


@pytest.mark.parametrize("token_factory,expected", [
    (lambda: f"{_seg(_header())}.{_seg(_payload())}", "TOKEN_MALFORMED"),          # 只有两段
    (lambda: f"{_seg(_header())}.{_seg(_payload())}.sig.extra", "TOKEN_MALFORMED"),  # 四段
    (lambda: _token(_header(alg="HS256"), _payload()), "TOKEN_MALFORMED"),
    (lambda: _token(_header(typ="JWE"), _payload()), "TOKEN_MALFORMED"),
    (lambda: _token(_header(), ["not", "a", "dict"]), "TOKEN_MALFORMED"),            # payload 非 dict
    (lambda: _token(["not", "a", "dict"], _payload()), "TOKEN_MALFORMED"),           # header 非 dict
    (lambda: _token(_header(), {k: v for k, v in _payload().items() if k != "nonce"}), "TOKEN_MALFORMED"),
    (lambda: _token(_header(), _payload(features="workbench.chat")), "TOKEN_MALFORMED"),   # features 非 list
    (lambda: _token(_header(), _payload(features=["ok", 7])), "TOKEN_MALFORMED"),          # feature 非 str
    (lambda: _token(_header(), _payload(issued_at="123")), "TOKEN_MALFORMED"),
    (lambda: _token(_header(), _payload(exp="456")), "TOKEN_MALFORMED"),
    (lambda: _token(_header(kid=KID), _payload(kid="different-kid")), "TOKEN_KEY_UNKNOWN"),  # kid 不一致
    (lambda: _token(_header(kid="ghost"), _payload(kid="ghost")), "TOKEN_KEY_UNKNOWN"),      # kid 不在公钥表
])
def test_malformed_or_unknown_key_tokens_are_rejected(keys, token_factory, expected):
    with pytest.raises(LicenseTokenError) as caught:
        verify_entitlement(token_factory(), keys["public"])
    assert caught.value.code == expected


def test_valid_signed_token_roundtrips(keys):
    token, payload = sign_entitlement(
        keys["private"], KID, "subject-1", "personal_commercial", ["workbench.chat", "market.private.read"],
    )
    verified = verify_entitlement(token, keys["public"])
    assert verified["sub"] == "subject-1"
    assert verified["tier"] == "personal_commercial"
    assert verified["features"] == ["workbench.chat", "market.private.read"]
    assert verified["kid"] == KID
    assert verified["exp"] - verified["issued_at"] == 14 * 24 * 3600
    assert verified == payload


def test_signature_verified_against_substituted_public_key_fails(keys):
    # 用 key1 签名，却拿 key2 的公钥验同一 kid：必须 TOKEN_SIGNATURE_INVALID，
    # 防止「换一把公钥就放行」的伪造路径。
    token, _ = sign_entitlement(keys["private"], KID, "subject-1", "tier", ["f"])
    other = Ed25519PrivateKey.generate()
    other_public = _b64(other.public_key().public_bytes(Encoding.Raw, PublicFormat.Raw))
    with pytest.raises(LicenseTokenError) as caught:
        verify_entitlement(token, {KID: other_public})
    assert caught.value.code == "TOKEN_SIGNATURE_INVALID"


def test_tampered_tier_after_signing_fails(keys):
    token, payload = sign_entitlement(keys["private"], KID, "subject-1", "personal_commercial", ["f"])
    header_part, _, signature_part = token.split(".")
    escalated = dict(payload, tier="enterprise", features=["f", "organization.workspace"])
    forged = f"{header_part}.{_seg(escalated)}.{signature_part}"
    with pytest.raises(LicenseTokenError) as caught:
        verify_entitlement(forged, keys["public"])
    assert caught.value.code == "TOKEN_SIGNATURE_INVALID"