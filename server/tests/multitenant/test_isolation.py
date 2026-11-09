from __future__ import annotations

import pytest

from app.errors import ApiError
from app.multitenant.resources import ResourceService

from .conftest import register


def test_cross_tenant_read_is_404_and_does_not_disclose_resource(db):
    first = register(db, "first@example.invalid", "First")
    second = register(db, "second@example.invalid", "Second")
    resource = ResourceService(db).create(
        user_id=first["user"]["id"], org_id=first["org"]["id"],
        kind="asset", scope="tenant", payload={"secret": "first-only"},
    )

    with pytest.raises(ApiError) as caught:
        ResourceService(db).read(second["user"]["id"], second["org"]["id"], resource["id"])

    assert caught.value.status_code == 404
    assert caught.value.code == "RESOURCE_NOT_FOUND"
    assert "first-only" not in caught.value.message


def test_cross_tenant_write_is_404_and_resource_is_unchanged(db):
    first = register(db, "write-first@example.invalid", "First")
    second = register(db, "write-second@example.invalid", "Second")
    service = ResourceService(db)
    resource = service.create(
        user_id=first["user"]["id"], org_id=first["org"]["id"],
        kind="asset", scope="tenant", payload={"version": 1},
    )

    with pytest.raises(ApiError) as caught:
        service.update(second["user"]["id"], second["org"]["id"], resource["id"], {"version": 2})

    assert caught.value.status_code == 404
    with db.connection() as connection:
        stored = connection.execute("SELECT payload_json FROM mt_resources WHERE id=?", (resource["id"],)).fetchone()[0]
    assert stored == '{"version":1}'


def test_community_edg_requires_explicit_share_whitelist(db):
    owner = register(db, "edg-owner@example.invalid", "Owner")
    guest = register(db, "edg-guest@example.invalid", "Guest")
    service = ResourceService(db)
    resource = service.create(
        user_id=owner["user"]["id"], org_id=owner["org"]["id"],
        kind="community_edg", scope="community_edg", payload={"node": "n1"},
    )
    with pytest.raises(ApiError) as caught:
        service.read(guest["user"]["id"], guest["org"]["id"], resource["id"])
    assert caught.value.status_code == 404

    service.share(
        user_id=owner["user"]["id"], org_id=owner["org"]["id"],
        resource_id=resource["id"], allowed_org_id=guest["org"]["id"],
    )
    shared = service.read(guest["user"]["id"], guest["org"]["id"], resource["id"])
    assert shared["id"] == resource["id"]


def test_same_tenant_member_can_read_but_cannot_admin_write(db):
    from app.multitenant.memberships import MembershipService

    owner = register(db, "role-owner@example.invalid", "Role Org")
    member = register(db, "role-member@example.invalid", "Other Org")
    MembershipService(db).add(
        actor_user_id=owner["user"]["id"], org_id=owner["org"]["id"],
        email=member["user"]["email"], role="member",
    )
    service = ResourceService(db)
    resource = service.create(
        user_id=owner["user"]["id"], org_id=owner["org"]["id"],
        kind="asset", scope="tenant", payload={"visible": True},
    )
    assert service.read(member["user"]["id"], owner["org"]["id"], resource["id"])["id"] == resource["id"]
    with pytest.raises(ApiError) as caught:
        service.update(member["user"]["id"], owner["org"]["id"], resource["id"], {"visible": False})
    assert caught.value.status_code == 403
    assert caught.value.code == "RBAC_FORBIDDEN"
