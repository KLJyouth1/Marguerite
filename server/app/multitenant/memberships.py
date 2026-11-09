from __future__ import annotations

from app.errors import ApiError

from .audit import write_audit
from .auth import normalize_email
from .resources import require_membership
from .util import now_ms


class MembershipService:
    def __init__(self, db) -> None:
        self.db = db

    def add(self, *, actor_user_id: str, org_id: str, email: str, role: str) -> dict:
        if role not in {"admin", "member"}:
            raise ApiError(422, "MEMBER_ROLE_INVALID", "成员邀请只能授予 admin/member；owner 必须走转移")
        email = normalize_email(email)
        with self.db.transaction() as connection:
            actor_role = require_membership(connection, actor_user_id, org_id, ("owner", "admin"))
            user = connection.execute("SELECT * FROM mt_users WHERE email=?", (email,)).fetchone()
            if user is None:
                raise ApiError(404, "USER_NOT_FOUND", "被邀请邮箱尚未注册")
            existing = connection.execute(
                "SELECT role FROM mt_memberships WHERE org_id=? AND user_id=?", (org_id, user["id"]),
            ).fetchone()
            if existing and existing["role"] == "owner":
                raise ApiError(409, "OWNER_TRANSFER_REQUIRED", "不能通过成员接口变更 owner")
            connection.execute(
                """INSERT INTO mt_memberships(org_id,user_id,role,created_at_ms) VALUES(?,?,?,?)
                ON CONFLICT(org_id,user_id) DO UPDATE SET role=excluded.role""",
                (org_id, user["id"], role, now_ms()),
            )
            write_audit(
                connection, org_id=org_id, actor_type="user", actor_id=actor_user_id, action="member.upsert",
                object_type="membership", object_id=f"{org_id}:{user['id']}",
                before={"role": existing["role"]} if existing else None,
                after={"role": role, "actor_role": actor_role},
            )
        return {"org_id": org_id, "user_id": user["id"], "email": email, "role": role}
