"""F1 租户与权限：六角色 × 功能矩阵，默认拒绝。

约定：
* mt_memberships 的 owner/admin 视为 ERP 租户管理员（隐式 admin），其余角色必须
  在 erp_members 里有显式授权行；没有授权行的一律 403（矩阵里 ✗ 即默认拒绝）。
* 所有检查在事务内进行，拒绝路径写入 mt_audit_log（越权留痕，PRD F1 异常处理）。
"""

from __future__ import annotations

from typing import Final

from app.errors import ApiError

from ..multitenant.audit import write_audit
from ..multitenant.util import now_ms

READ_ONLY: Final[frozenset[str]] = frozenset({"read"})

ERP_ROLES: Final[tuple[str, ...]] = ("admin", "sales", "purchase", "warehouse", "finance", "viewer")

# 功能 → 允许角色（admin 恒在；矩阵其余格逐条落在这里，缺省即拒绝）。
PERMISSION_MATRIX: Final[dict[str, frozenset[str]]] = {
    "member.manage": frozenset({"admin"}),
    "customer.read": frozenset({"admin", "sales", "purchase", "warehouse", "finance", "viewer"}),
    "customer.write": frozenset({"admin", "sales"}),
    "supplier.read": frozenset({"admin", "sales", "purchase", "warehouse", "finance", "viewer"}),
    "supplier.write": frozenset({"admin", "purchase"}),
    "product.read": frozenset({"admin", "sales", "purchase", "warehouse", "finance", "viewer"}),
    "product.write": frozenset({"admin"}),
    "stock.read": frozenset({"admin", "sales", "purchase", "warehouse", "finance", "viewer"}),
    "stock.write": frozenset({"admin", "warehouse"}),
    "stock.confirm_count": frozenset({"admin"}),
    "order.sales.read": frozenset({"admin", "sales", "purchase", "warehouse", "finance", "viewer"}),
    "order.sales.write": frozenset({"admin", "sales"}),
    "order.purchase.read": frozenset({"admin", "sales", "purchase", "warehouse", "finance", "viewer"}),
    "order.purchase.write": frozenset({"admin", "purchase"}),
    "order.close": frozenset({"admin", "sales", "purchase"}),
    "payment.read": frozenset({"admin", "finance"}),
    "payment.write": frozenset({"admin", "finance"}),
    "report.read": frozenset({"admin", "sales", "purchase", "warehouse", "finance", "viewer"}),
    "audit.read": frozenset({"admin", "finance"}),
}

DENIED_ACTION_PREFIX: Final[str] = "erp.denied"


def _erp_role(connection, org_id: str, user_id: str) -> str | None:
    row = connection.execute(
        "SELECT role FROM erp_members WHERE org_id=? AND user_id=?", (org_id, user_id)
    ).fetchone()
    if row is not None:
        return str(row["role"])
    membership = connection.execute(
        "SELECT role FROM mt_memberships WHERE org_id=? AND user_id=?", (org_id, user_id)
    ).fetchone()
    if membership is not None and membership["role"] in ("owner", "admin"):
        return "admin"
    return None


def require_erp_role(
    connection,
    *,
    org_id: str,
    user_id: str,
    action: str,
    object_type: str = "erp",
    object_id: str = "",
) -> str:
    """校验 (org, user) 对 action 的权限；拒绝即 403/404 并留审计。

    跨租户/非成员 → 404 ORG_NOT_FOUND（不泄露组织存在性，PRD F1 业务规则 1）；
    成员但无该功能授权 → 403 RBAC_FORBIDDEN（默认拒绝）。
    返回生效的 ERP 角色。
    """
    membership = connection.execute(
        """SELECT m.role FROM mt_memberships m JOIN mt_orgs o ON o.id=m.org_id
        WHERE m.user_id=? AND m.org_id=? AND o.status='active'""",
        (user_id, org_id),
    ).fetchone()
    if membership is None:
        raise ApiError(404, "ORG_NOT_FOUND", "组织不存在")
    role = _erp_role(connection, org_id, user_id)
    allowed = PERMISSION_MATRIX.get(action)
    if role is None or allowed is None or role not in allowed:
        write_audit(
            connection, org_id=org_id, actor_type="user", actor_id=user_id,
            action=f"{DENIED_ACTION_PREFIX}.{action}", object_type=object_type, object_id=object_id,
            before=None, after={"erp_role": role, "action": action},
            result="denied", at_ms=now_ms(),
        )
        raise ApiError(403, "RBAC_FORBIDDEN", "当前角色无权执行该操作")
    return role


def set_member_role(connection, *, org_id: str, user_id: str, role: str, at_ms: int | None = None) -> None:
    """写入/更新成员的 ERP 角色授权行（调用方负责 admin 校验与审计）。"""
    if role not in ERP_ROLES:
        raise ApiError(422, "ERP_ROLE_INVALID", f"ERP 角色必须是 {'/'.join(ERP_ROLES)} 之一")
    connection.execute(
        """INSERT INTO erp_members(org_id,user_id,role,created_at_ms) VALUES(?,?,?,?)
        ON CONFLICT(org_id,user_id) DO UPDATE SET role=excluded.role""",
        (org_id, user_id, role, at_ms if at_ms is not None else now_ms()),
    )
