from __future__ import annotations

from contextlib import closing
from datetime import datetime, timedelta, timezone
import hashlib
import json
import sqlite3

from fastapi import Request

from .db import connect

TZ_UTC_8 = timezone(timedelta(hours=8))


def write_audit(
    connection: sqlite3.Connection,
    request: Request,
    action: str,
    object_id: str,
    result: str,
    detail: dict,
    object_type: str | None = None,
) -> None:
    identity = getattr(request.state, "admin_identity", None) or {"admin_user_id": "system"}
    summary = f"{request.method} {request.url.path}"
    if request.url.query:
        summary += f"?{request.url.query}"
    connection.execute(
        "INSERT INTO admin_audit (at, admin_user_id, action, object_type, object_id, result, ip, request_summary_hash, detail) "
        "VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
        (
            datetime.now(TZ_UTC_8).isoformat(timespec="seconds"),
            identity["admin_user_id"], action, object_type or action.split(".", 1)[0], object_id,
            result, request.client.host if request.client else "",
            hashlib.sha256(summary.encode("utf-8")).hexdigest(),
            json.dumps(detail, ensure_ascii=False),
        ),
    )


def write_asset_access_audit(settings, request: Request, asset_id: str, action: str, result: str) -> None:
    payload = getattr(request.state, "asset_entitlement", None) or {}
    nonce = payload.get("nonce", "")
    subject = payload.get("sub", "anonymous")
    client_host = request.client.host if request.client else ""
    user_agent = request.headers.get("user-agent", "")
    device = request.headers.get("x-marguerite-device") or user_agent

    def digest(value: str) -> str:
        return hashlib.sha256(value.encode("utf-8")).hexdigest()

    with closing(connect(settings.database_url)) as connection:
        connection.execute(
            "INSERT INTO asset_access_audit "
            "(at, asset_id, action, subject, entitlement_nonce_hash, device_hash, result, ip_hash, ua_hash) "
            "VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
            (
                datetime.now(TZ_UTC_8).isoformat(timespec="seconds"),
                asset_id,
                action,
                subject,
                digest(nonce) if nonce else "",
                digest(settings.privacy_salt + device),
                result,
                digest(settings.privacy_salt + client_host),
                digest(settings.privacy_salt + user_agent),
            ),
        )
        connection.commit()
