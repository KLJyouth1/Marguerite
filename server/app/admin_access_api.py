"""超管对管理员账号与 168 位二次密钥的管理接口。

只有 ``owner`` 可以创建/停用管理员、重置口令、轮换密钥。新密钥明文只在
创建或轮换的响应里出现一次；列表只返回指纹，审计只记录指纹。
"""
from __future__ import annotations

from contextlib import closing
import re
import secrets
import sqlite3
from typing import Literal

from fastapi import APIRouter, Depends, Request
from pydantic import BaseModel, ConfigDict, Field

from .auth import (
    admin_key_file_text, admin_key_fingerprint, generate_admin_key, hash_password,
    now_iso, require_roles, write_admin_audit,
)
from .db import connect
from .errors import ApiError

router = APIRouter()
ADMIN = "/api/admin/admin-users"
USERNAME_RE = re.compile(r"^[A-Za-z0-9][A-Za-z0-9._-]{2,63}$")


class AdminUserCreateInput(BaseModel):
    model_config = ConfigDict(str_strip_whitespace=True)
    username: str = Field(min_length=3, max_length=64)
    password: str = Field(min_length=12, max_length=300)
    role: Literal["owner", "operator", "reviewer"] = "operator"


class AdminPasswordResetInput(BaseModel):
    password: str = Field(min_length=12, max_length=300)


class AdminStatusInput(BaseModel):
    disabled: bool


def _user_dict(row: sqlite3.Row) -> dict:
    return {
        "id": row["id"], "username": row["username"], "role": row["admin_role"],
        "created_at": row["created_at"], "disabled_at": row["disabled_at"],
        "key_fingerprint": row["key_fingerprint"] or "",
        "key_issued_at": row["key_issued_at"],
        "key_rotated_at": row["key_rotated_at"],
    }


def _issue_key(connection: sqlite3.Connection, user: sqlite3.Row, actor: str, request: Request) -> dict:
    key = generate_admin_key()
    fingerprint = admin_key_fingerprint(key)
    at = now_iso()
    connection.execute(
        "UPDATE admin_users SET key_hash=?, key_fingerprint=?, key_issued_at=COALESCE(key_issued_at, ?), key_rotated_at=? WHERE id=?",
        (hash_password(key), fingerprint, at, at, user["id"]),
    )
    # 轮换/首次发放都让旧会话失效，避免旧密钥会话继续使用。
    connection.execute(
        "UPDATE admin_sessions SET revoked_at=? WHERE admin_user_id=? AND revoked_at IS NULL",
        (at, user["id"]),
    )
    write_admin_audit(
        connection, request, actor, "admin_user.key.issue", "admin_user", user["id"],
        "issued", {"username": user["username"], "key_fingerprint": fingerprint},
    )
    return {
        "username": user["username"], "role": user["admin_role"],
        "key_fingerprint": fingerprint,
        "key": key,
        "key_file": admin_key_file_text(user["username"], user["admin_role"], key, at),
        "note": "密钥文件只显示一次；服务端只保存 PBKDF2 哈希。",
    }


@router.get(ADMIN)
def list_admin_users(request: Request, _: dict = Depends(require_roles("owner"))):
    with closing(connect(request.app.state.settings.database_url)) as connection:
        rows = connection.execute(
            "SELECT * FROM admin_users ORDER BY created_at, username"
        ).fetchall()
        return [_user_dict(row) for row in rows]


@router.post(ADMIN, status_code=201)
def create_admin_user(payload: AdminUserCreateInput, request: Request,
                      identity: dict = Depends(require_roles("owner"))):
    if not USERNAME_RE.fullmatch(payload.username):
        raise ApiError(422, "ADMIN_USERNAME_INVALID", "用户名只能使用字母、数字、点、下划线、短横线，3-64 位")
    user_id = "usr_" + secrets.token_hex(8)
    at = now_iso()
    key = generate_admin_key()
    fingerprint = admin_key_fingerprint(key)
    with closing(connect(request.app.state.settings.database_url)) as connection:
        try:
            connection.execute(
                "INSERT INTO admin_users (id, username, password_hash, admin_role, created_at, key_hash, key_fingerprint, key_issued_at) "
                "VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
                (user_id, payload.username, hash_password(payload.password), payload.role, at,
                 hash_password(key), fingerprint, at),
            )
        except sqlite3.IntegrityError as exc:
            connection.rollback()
            raise ApiError(409, "ADMIN_USERNAME_TAKEN", "管理员用户名已存在") from exc
        write_admin_audit(
            connection, request, identity["admin_user_id"], "admin_user.create", "admin_user", user_id,
            "created", {"username": payload.username, "role": payload.role, "key_fingerprint": fingerprint},
        )
        connection.commit()
        user = connection.execute("SELECT * FROM admin_users WHERE id=?", (user_id,)).fetchone()
    return {
        "user": _user_dict(user),
        "username": payload.username,
        "key_fingerprint": fingerprint,
        "key": key,
        "key_file": admin_key_file_text(payload.username, payload.role, key, at),
        "note": "密钥文件只显示一次；请通过安全渠道交给该管理员。",
    }


@router.post(f"{ADMIN}/{{user_id}}/rotate-key")
def rotate_admin_key(user_id: str, request: Request, identity: dict = Depends(require_roles("owner"))):
    with closing(connect(request.app.state.settings.database_url)) as connection:
        user = connection.execute("SELECT * FROM admin_users WHERE id=?", (user_id,)).fetchone()
        if user is None:
            raise ApiError(404, "ADMIN_USER_NOT_FOUND", "管理员不存在")
        result = _issue_key(connection, user, identity["admin_user_id"], request)
        connection.commit()
        return result


@router.post(f"{ADMIN}/{{user_id}}/status")
def set_admin_status(user_id: str, payload: AdminStatusInput, request: Request,
                     identity: dict = Depends(require_roles("owner"))):
    with closing(connect(request.app.state.settings.database_url)) as connection:
        user = connection.execute("SELECT * FROM admin_users WHERE id=?", (user_id,)).fetchone()
        if user is None:
            raise ApiError(404, "ADMIN_USER_NOT_FOUND", "管理员不存在")
        if payload.disabled and user["admin_role"] == "owner":
            active_owners = connection.execute(
                "SELECT COUNT(*) FROM admin_users WHERE admin_role='owner' AND disabled_at IS NULL AND id<>?",
                (user_id,),
            ).fetchone()[0]
            if active_owners == 0:
                raise ApiError(422, "LAST_OWNER_PROTECTED", "至少保留一个启用中的 owner")
        at = now_iso() if payload.disabled else None
        connection.execute("UPDATE admin_users SET disabled_at=? WHERE id=?", (at, user_id))
        if payload.disabled:
            connection.execute(
                "UPDATE admin_sessions SET revoked_at=? WHERE admin_user_id=? AND revoked_at IS NULL",
                (now_iso(), user_id),
            )
        write_admin_audit(
            connection, request, identity["admin_user_id"], "admin_user.status", "admin_user", user_id,
            "disabled" if payload.disabled else "enabled", {"username": user["username"]},
        )
        connection.commit()
        return {"id": user_id, "disabled": payload.disabled}


@router.post(f"{ADMIN}/{{user_id}}/password")
def reset_admin_password(user_id: str, payload: AdminPasswordResetInput, request: Request,
                         identity: dict = Depends(require_roles("owner"))):
    with closing(connect(request.app.state.settings.database_url)) as connection:
        user = connection.execute("SELECT * FROM admin_users WHERE id=?", (user_id,)).fetchone()
        if user is None:
            raise ApiError(404, "ADMIN_USER_NOT_FOUND", "管理员不存在")
        connection.execute("UPDATE admin_users SET password_hash=? WHERE id=?", (hash_password(payload.password), user_id))
        connection.execute(
            "UPDATE admin_sessions SET revoked_at=? WHERE admin_user_id=? AND revoked_at IS NULL",
            (now_iso(), user_id),
        )
        write_admin_audit(
            connection, request, identity["admin_user_id"], "admin_user.password.reset", "admin_user", user_id,
            "updated", {"username": user["username"]},
        )
        connection.commit()
        return {"id": user_id, "password_reset": True}
