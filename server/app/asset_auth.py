from __future__ import annotations

import json
from contextlib import closing

from fastapi import Request

from .billing import tier_gate
from .db import connect
from .errors import ApiError
from .licensing import LicenseTokenError, verify_entitlement

READ = "market.private.read"
DOWNLOAD = "market.private.download"
ORGANIZATION = "organization.workspace"


def required_features(visibility: str, action: str) -> set[str]:
    if visibility == "public":
        return set()
    if visibility not in {"private", "organization"}:
        raise ApiError(409, "ASSET_VISIBILITY_INVALID", "资产可见性配置无效")
    features = {READ} if action == "read" else {READ, DOWNLOAD}
    if visibility == "organization":
        features.add(ORGANIZATION)
    return features


def credential_features(request: Request, settings, optional: bool = False) -> set[str]:
    request.state.asset_visibility = ["public"]
    scheme, _, token = request.headers.get("authorization", "").partition(" ")
    try:
        if scheme.lower() != "bearer" or not token:
            raise ApiError(401, "ASSET_ENTITLEMENT_REQUIRED", "该资产需要有效 entitlement")
        try:
            payload = verify_entitlement(token, {settings.license_key_id: settings.license_public_key})
        except LicenseTokenError as exc:
            raise ApiError(401, exc.code, "entitlement 无效或已过期") from exc
        request.state.asset_entitlement = payload
        with closing(connect(settings.database_url)) as connection:
            row = connection.execute(
                "SELECT u.disabled_at, l.status, r.revoked_at AS tier_revoked_at, "
                "t.id AS tier_id, t.name AS tier_name, t.asset_visibility_json "
                "FROM license_users u "
                "JOIN licenses l ON l.user_id=u.id JOIN license_tiers t ON t.id=l.tier_id "
                "LEFT JOIN license_tier_revocations r ON r.tier_id=t.id WHERE u.id=?",
                (payload["sub"],),
            ).fetchone()
        if row is None:
            raise ApiError(401, "LICENSE_NOT_FOUND", "entitlement 对应授权不存在")
        if row["disabled_at"] or row["status"] != "active":
            raise ApiError(409, "LICENSE_REVOKED", "授权已吊销")
        if row["tier_revoked_at"]:
            raise ApiError(409, "LICENSE_TIER_REVOKED", "授权档位已吊销")
        try:
            allowed = json.loads(row["asset_visibility_json"] or '["public"]')
        except (TypeError, ValueError):
            allowed = ["public"]
        if not isinstance(allowed, list):
            allowed = ["public"]
        request.state.asset_visibility = [str(item) for item in allowed]
        request.state.asset_tier = {
            "id": row["tier_id"], "name": row["tier_name"],
            "asset_visibility": request.state.asset_visibility,
        }
        return set(payload["features"])
    except ApiError:
        if optional:
            return set()
        raise


def asset_allowed(features: set[str], visibility: str, action: str) -> bool:
    return required_features(visibility, action).issubset(features)


def authorize_asset(request: Request, settings, visibility: str, action: str) -> set[str]:
    required = required_features(visibility, action)
    if not required:
        return set()
    features = credential_features(request, settings)
    tier = getattr(request.state, "asset_tier", None)
    if tier is not None:
        tier_gate.assert_asset_visibility(tier, visibility)
    missing = required - features
    if missing:
        raise ApiError(403, "ASSET_FEATURE_REQUIRED", f"资产缺少所需功能键：{', '.join(sorted(missing))}")
    return features
