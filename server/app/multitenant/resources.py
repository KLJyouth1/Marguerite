from __future__ import annotations

import json

from app.errors import ApiError

from .audit import write_audit
from .util import json_text, new_id, now_ms


def require_membership(connection, user_id: str, org_id: str, roles: tuple[str, ...] = ("owner", "admin", "member")):
    row = connection.execute(
        """SELECT m.role FROM mt_memberships m JOIN mt_orgs o ON o.id=m.org_id
        WHERE m.user_id=? AND m.org_id=? AND o.status='active'""", (user_id, org_id),
    ).fetchone()
    if row is None:
        raise ApiError(404, "ORG_NOT_FOUND", "组织不存在")
    if row["role"] not in roles:
        raise ApiError(403, "RBAC_FORBIDDEN", "当前角色无权执行该操作")
    return row["role"]


def resource_dict(row) -> dict:
    return {
        "id": row["id"], "owner_org_id": row["owner_org_id"], "kind": row["kind"], "scope": row["scope"],
        "payload": json.loads(row["payload_json"]), "created_by_user_id": row["created_by_user_id"],
        "created_at_ms": row["created_at_ms"], "updated_at_ms": row["updated_at_ms"],
    }


class ResourceService:
    def __init__(self, db) -> None:
        self.db = db

    def create(self, *, user_id: str, org_id: str, kind: str, scope: str, payload: dict) -> dict:
        if kind not in {"asset", "community_edg"} or scope not in {"tenant", "public_asset", "community_edg"}:
            raise ApiError(422, "RESOURCE_SCOPE_INVALID", "资源类型或共享范围无效")
        if (scope == "public_asset" and kind != "asset") or (scope == "community_edg" and kind != "community_edg"):
            raise ApiError(422, "RESOURCE_SCOPE_INVALID", "共享范围与资源类型不匹配")
        at = now_ms()
        resource_id = new_id()
        with self.db.transaction() as connection:
            require_membership(connection, user_id, org_id, ("owner", "admin") if scope != "tenant" else ("owner", "admin", "member"))
            connection.execute(
                """INSERT INTO mt_resources
                (id,owner_org_id,kind,scope,payload_json,created_by_user_id,created_at_ms,updated_at_ms)
                VALUES(?,?,?,?,?,?,?,?)""",
                (resource_id, org_id, kind, scope, json_text(payload), user_id, at, at),
            )
            write_audit(
                connection, org_id=org_id, actor_type="user", actor_id=user_id, action="resource.create",
                object_type="resource", object_id=resource_id, after={"kind": kind, "scope": scope}, at_ms=at,
            )
            row = connection.execute("SELECT * FROM mt_resources WHERE id=?", (resource_id,)).fetchone()
        return resource_dict(row)

    def read(self, user_id: str, org_id: str, resource_id: str) -> dict:
        with self.db.transaction() as connection:
            require_membership(connection, user_id, org_id)
            row = connection.execute(
                """SELECT * FROM mt_resources r WHERE r.id=? AND (
                    (r.owner_org_id=? AND r.scope='tenant') OR r.scope='public_asset'
                    OR (r.scope='community_edg' AND (r.owner_org_id=? OR EXISTS(
                        SELECT 1 FROM mt_resource_shares s WHERE s.resource_id=r.id AND s.org_id=?
                    )))
                )""",
                (resource_id, org_id, org_id, org_id),
            ).fetchone()
            if row is None:
                raise ApiError(404, "RESOURCE_NOT_FOUND", "资源不存在")
            return resource_dict(row)

    def update(self, user_id: str, org_id: str, resource_id: str, payload: dict) -> dict:
        with self.db.transaction() as connection:
            require_membership(connection, user_id, org_id)
            row = connection.execute(
                "SELECT * FROM mt_resources WHERE id=? AND owner_org_id=?", (resource_id, org_id),
            ).fetchone()
            if row is None:
                raise ApiError(404, "RESOURCE_NOT_FOUND", "资源不存在")
            require_membership(connection, user_id, org_id, ("owner", "admin"))
            connection.execute(
                "UPDATE mt_resources SET payload_json=?,updated_at_ms=? WHERE id=? AND owner_org_id=?",
                (json_text(payload), now_ms(), resource_id, org_id),
            )
            write_audit(
                connection, org_id=org_id, actor_type="user", actor_id=user_id, action="resource.update",
                object_type="resource", object_id=resource_id, before=json.loads(row["payload_json"]), after=payload,
            )
            return resource_dict(connection.execute("SELECT * FROM mt_resources WHERE id=?", (resource_id,)).fetchone())

    def share(self, *, user_id: str, org_id: str, resource_id: str, allowed_org_id: str) -> dict:
        with self.db.transaction() as connection:
            require_membership(connection, user_id, org_id, ("owner", "admin"))
            resource = connection.execute(
                "SELECT * FROM mt_resources WHERE id=? AND owner_org_id=? AND scope='community_edg'",
                (resource_id, org_id),
            ).fetchone()
            if resource is None:
                raise ApiError(404, "RESOURCE_NOT_FOUND", "可共享社区 EDG 不存在")
            connection.execute(
                "INSERT INTO mt_resource_shares(resource_id,org_id,created_at_ms) VALUES(?,?,?) ON CONFLICT DO NOTHING",
                (resource_id, allowed_org_id, now_ms()),
            )
            write_audit(
                connection, org_id=org_id, actor_type="user", actor_id=user_id, action="resource.share",
                object_type="resource", object_id=resource_id, after={"allowed_org_id": allowed_org_id},
            )
        return {"resource_id": resource_id, "allowed_org_id": allowed_org_id, "access": "read"}
