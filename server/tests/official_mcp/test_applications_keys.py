from __future__ import annotations

import json
import re
from typing import Any

from fastapi.testclient import TestClient

from app.official_mcp.applications import submit_application
from app.official_mcp.keys import hash_key

from .conftest import auth, rows


def test_unverified_email_and_agreement_block_submission(client: TestClient, submit, identity_state):
    identity_state["email_verified"] = False
    unverified = submit()
    assert unverified.status_code == 403
    assert unverified.json()["code"] == "EMAIL_NOT_VERIFIED"
    assert rows(client.app.state.mcp_db_provider(None), "mcp_developer_applications") == []

    identity_state["email_verified"] = True
    no_agreement = submit(agreement_accepted=False)
    assert no_agreement.status_code == 428
    missing_version = submit(agreement_version="")
    assert missing_version.status_code == 428


def test_low_risk_idempotent_replay_does_not_reissue(client: TestClient, submit, database):
    first = submit()
    assert first.status_code == 201, first.text
    body = first.json()
    assert body["created"] is True
    assert body["application"]["status"] == "approved"
    assert body["application"]["issued_count"] == 1
    assert re.fullmatch(r"mgmcp_[0-9a-f]{12}_[A-Za-z0-9_-]{40,}", body["key"])
    assert body["claim"] is not None

    second = submit()
    assert second.status_code == 200, second.text
    replay = second.json()
    assert replay["created"] is False
    assert replay["idempotent_replay"] is True
    assert replay["key"] is None
    assert replay["claim"] is None
    assert replay["application"]["id"] == body["application"]["id"]

    assert len(rows(database, "mcp_developer_applications")) == 1
    keys = rows(database, "mcp_api_keys")
    assert len(keys) == 1
    claims = rows(database, "mcp_claim_tokens")
    assert len(claims) == 1
    assert claims[0]["token_hash"] != body["claim"]["token"]
    assert claims[0]["token_hash"] == hash_key(body["claim"]["token"])
    assert "wrapped_key" in claims[0]
    assert body["key"] not in claims[0]["wrapped_key"]


def test_client_cannot_override_approval_scopes_or_rpm(client: TestClient, submit, database):
    low_risk = submit(
        purpose="公开财报与行情数据整理，仅用于个人学习",
        auto_approve=False,
        scopes=["paper.trade", "backtest.run"],
        rpm=0,
    )
    assert low_risk.status_code == 201, low_risk.text
    low_body = low_risk.json()
    assert low_body["application"]["status"] == "approved"
    assert low_body["key_info"]["scopes"] == ["account.read", "market.read"]
    assert low_body["key_info"]["rpm"] == 60

    # 同一用户已有申请，换一个高风险用途并重放提权字段，仍只返回原申请，不重签。
    replay = submit(
        purpose="保证收益并自动交易", auto_approve=True,
        scopes=["paper.trade"], rpm=10000,
    )
    assert replay.status_code == 200
    assert replay.json()["application"]["id"] == low_body["application"]["id"]
    assert replay.json()["key"] is None

    second_user = {
        "user_id": "usr_bob", "email": "bob@example.invalid",
        "email_verified": True, "is_admin": False,
    }
    client.app.state.mcp_identity_resolver = lambda request: dict(second_user)
    forced_pending = submit(
        purpose="内幕消息、荐股、代客理财、自动交易",
        auto_approve=True, scopes=["paper.trade"], rpm=10000,
        idempotency_key="idem-bob-risk",
    )
    assert forced_pending.status_code == 201, forced_pending.text
    assert forced_pending.json()["application"]["status"] == "pending"
    assert forced_pending.json()["key"] is None
    keys = rows(database, "mcp_api_keys")
    assert len(keys) == 1
    assert keys[0]["rpm"] == 60
    assert json.loads(keys[0]["scopes_json"]) == ["account.read", "market.read"]


def test_high_risk_requires_admin_and_approval_issues_one_key(
    client: TestClient, submit, database, identity_state
):
    pending = submit(purpose="我要荐股并代客理财，保证收益，带用户自动交易")
    assert pending.status_code == 201, pending.text
    body = pending.json()
    assert body["application"]["status"] == "pending"
    assert body["application"]["risk_level"] == "high"
    assert body["key"] is None
    assert body["claim"] is None
    assert rows(database, "mcp_api_keys") == []

    forbidden = client.post(
        f"/api/mcp/v1/admin/applications/{body['application']['id']}/approve",
        json={"reason": "self approval"},
    )
    assert forbidden.status_code == 403

    identity_state["is_admin"] = True
    approved = client.post(
        f"/api/mcp/v1/admin/applications/{body['application']['id']}/approve",
        json={"reason": "manual identity verified"},
    )
    assert approved.status_code == 200, approved.text
    approved_body = approved.json()
    assert approved_body["created"] is True
    assert approved_body["key"].startswith("mgmcp_")
    assert approved_body["application"]["status"] == "approved"
    assert len(rows(database, "mcp_api_keys")) == 1

    replay = client.post(
        f"/api/mcp/v1/admin/applications/{body['application']['id']}/approve",
        json={"reason": "retry"},
    )
    assert replay.status_code == 200
    assert replay.json()["created"] is False
    assert replay.json()["key"] is None
    assert len(rows(database, "mcp_api_keys")) == 1

    audit = json.dumps(rows(database, "mcp_key_audit"), ensure_ascii=False)
    assert "manual identity verified" in audit
    assert "application.approve" in audit


def test_reject_and_cross_user_application_read(client: TestClient, submit, identity_state):
    pending = submit(purpose="内幕消息和保证收益")
    application_id = pending.json()["application"]["id"]
    identity_state["user_id"] = "usr_bob"

    denied = client.get(f"/api/mcp/v1/applications/{application_id}")
    assert denied.status_code == 404

    identity_state["user_id"] = "usr_alice"
    identity_state["is_admin"] = True
    rejected = client.post(
        f"/api/mcp/v1/admin/applications/{application_id}/reject",
        json={"reason": "abuse risk"},
    )
    assert rejected.status_code == 200, rejected.text
    assert rejected.json()["status"] == "rejected"


def test_nested_site_identity_can_read_and_revoke_own_application(
    client: TestClient, submit, identity_state
):
    created = submit().json()
    application_id = created["application"]["id"]
    key_id = created["key_info"]["id"]
    identity_state.clear()
    identity_state.update({
        "session_id": "sess-test",
        "user": {
            "id": "usr_alice", "email": "alice@example.invalid",
            "email_verified_at_ms": 1234567890,
        },
        "memberships": [{"org_id": "org_alice", "role": "owner"}],
    })

    detail = client.get(f"/api/mcp/v1/applications/{application_id}")
    assert detail.status_code == 200, detail.text
    assert detail.json()["application"]["id"] == application_id

    revoked = client.post(f"/api/mcp/v1/keys/{key_id}/revoke", json={"reason": "nested identity"})
    assert revoked.status_code == 200, revoked.text
    assert revoked.json()["key"]["status"] == "revoked"


def test_rotate_revokes_old_and_never_returns_old_again(client: TestClient, submit, database):
    first = submit().json()
    old_key = first["key"]
    key_id = first["key_info"]["id"]

    rotated = client.post(f"/api/mcp/v1/keys/{key_id}/rotate", json={})
    assert rotated.status_code == 200, rotated.text
    second = rotated.json()["key"]
    assert second != old_key

    old_call = client.post("/api/mcp/v1", headers=auth(old_key), json={
        "jsonrpc": "2.0", "id": 1, "method": "ping"
    })
    assert old_call.status_code == 401

    new_call = client.post("/api/mcp/v1", headers=auth(second), json={
        "jsonrpc": "2.0", "id": 2, "method": "ping"
    })
    assert new_call.status_code == 200

    again = client.post(f"/api/mcp/v1/keys/{key_id}/rotate", json={})
    assert again.status_code == 409
    assert old_key not in again.text

    listing = client.get("/api/mcp/v1/keys")
    assert listing.status_code == 200
    assert old_key not in listing.text and second not in listing.text
    assert "key_hash" not in listing.text
    application = rows(database, "mcp_developer_applications")[0]
    assert application["active_key_id"] == rotated.json()["key_info"]["id"]
    assert application["issued_count"] == 2


def test_admin_pause_and_resume_immediately_affect_mcp(client: TestClient, submit, identity_state):
    body = submit().json()
    key, key_id = body["key"], body["key_info"]["id"]
    paused = client.post(f"/api/mcp/v1/keys/{key_id}/pause", json={"reason": "abuse"})
    assert paused.status_code == 403
    identity_state["is_admin"] = True
    paused = client.post(f"/api/mcp/v1/keys/{key_id}/pause", json={"reason": "abuse"})
    assert paused.status_code == 200
    denied = client.post("/api/mcp/v1", headers=auth(key), json={
        "jsonrpc": "2.0", "id": 1, "method": "ping"
    })
    assert denied.status_code == 401
    assert denied.json()["code"] == "KEY_SUSPENDED"

    resumed = client.post(f"/api/mcp/v1/keys/{key_id}/resume", json={"reason": "cleared"})
    assert resumed.status_code == 200
    allowed = client.post("/api/mcp/v1", headers=auth(key), json={
        "jsonrpc": "2.0", "id": 2, "method": "ping"
    })
    assert allowed.status_code == 200


def test_admin_policy_update_is_immediate_and_audited(
    client: TestClient, submit, identity_state, database
):
    body = submit().json()
    key, key_id = body["key"], body["key_info"]["id"]
    whoami = {
        "jsonrpc": "2.0", "id": 1, "method": "tools/call",
        "params": {"name": "account.whoami", "arguments": {}},
    }

    assert client.post(
        f"/api/mcp/v1/admin/keys/{key_id}/policy",
        json={"scopes": ["market.read"]},
    ).status_code == 403

    identity_state["is_admin"] = True
    narrowed = client.post(
        f"/api/mcp/v1/admin/keys/{key_id}/policy",
        json={"scopes": ["market.read"], "rpm": 30, "reason": "least privilege"},
    )
    assert narrowed.status_code == 200, narrowed.text
    assert narrowed.json()["scopes"] == ["market.read"]
    assert narrowed.json()["rpm"] == 30
    assert "key_hash" not in narrowed.text and key not in narrowed.text

    denied = client.post("/api/mcp/v1", headers=auth(key), json=whoami)
    assert denied.status_code == 403, denied.text

    widened = client.post(
        f"/api/mcp/v1/admin/keys/{key_id}/policy",
        json={"scopes": ["market.read", "account.read", "backtest.run", "paper.trade"]},
    )
    assert widened.status_code == 200, widened.text
    allowed = client.post("/api/mcp/v1", headers=auth(key), json=whoami)
    assert allowed.status_code == 200, allowed.text

    invalid = client.post(
        f"/api/mcp/v1/admin/keys/{key_id}/policy",
        json={"scopes": ["unknown.scope"]},
    )
    assert invalid.status_code == 422
    with database.connection() as connection:
        audit = connection.execute(
            "SELECT action,detail_json FROM mcp_key_audit WHERE action='key.policy.update'"
        ).fetchall()
        assert len(audit) == 2
        assert "before" in audit[0]["detail_json"] and "after" in audit[0]["detail_json"]


def test_approval_email_and_self_service_reissue_respect_admin_lock(
    client: TestClient, submit, identity_state, sender, database
):
    client.app.state.mcp_auto_email = True
    pending = submit(purpose="公开行情研究，不承诺收益，不接券商下单").json()
    application_id = pending["application"]["id"]
    assert pending["key"] is None
    identity_state["is_admin"] = True
    approved = client.post(
        f"/api/mcp/v1/admin/applications/{application_id}/approve",
        json={"scopes": ["market.read", "account.read", "backtest.run", "paper.trade"]},
    )
    assert approved.status_code == 200, approved.text
    key_id = approved.json()["key_info"]["id"]
    assert len(sender.messages) == 1
    assert sender.messages[0]["to_email"] == identity_state["email"]

    identity_state["is_admin"] = False
    user_revoked = client.post(
        f"/api/mcp/v1/keys/{key_id}/revoke", json={"reason": "replace on new device"}
    )
    assert user_revoked.status_code == 200, user_revoked.text
    reissued = client.post(f"/api/mcp/v1/applications/{application_id}/keys", json={})
    assert reissued.status_code == 201, reissued.text
    assert reissued.json()["key"].startswith("mgmcp_")
    assert reissued.json()["key_info"]["scopes"] == [
        "account.read", "backtest.run", "market.read", "paper.trade"
    ]
    assert len(sender.messages) == 2

    active_id = reissued.json()["key_info"]["id"]
    identity_state["is_admin"] = True
    assert client.post(
        f"/api/mcp/v1/keys/{active_id}/pause", json={"reason": "abuse review"}
    ).status_code == 200
    identity_state["is_admin"] = False
    blocked_by_pause = client.post(f"/api/mcp/v1/applications/{application_id}/keys", json={})
    assert blocked_by_pause.status_code == 409
    assert blocked_by_pause.json()["code"] == "KEY_SUSPENDED"

    identity_state["is_admin"] = True
    assert client.post(
        f"/api/mcp/v1/keys/{active_id}/resume", json={"reason": "cleared"}
    ).status_code == 200
    assert client.post(
        f"/api/mcp/v1/keys/{active_id}/revoke", json={"reason": "admin enforcement"}
    ).status_code == 200
    identity_state["is_admin"] = False
    blocked_by_admin_revoke = client.post(
        f"/api/mcp/v1/applications/{application_id}/keys", json={}
    )
    assert blocked_by_admin_revoke.status_code == 403
    assert blocked_by_admin_revoke.json()["code"] == "ADMIN_REVIEW_REQUIRED"


def test_service_rejects_non_owner_revoke_and_forbidden_scope(database):
    with database.transaction() as connection:
        result = submit_application(
            connection, user_id="usr_owner", email="owner@example.invalid",
            purpose="公开数据研究", agreement_version="v1", idempotency_key="idem-owner",
            email_verified=True, agreement_accepted=True,
        )
        key_id = result["key_info"]["id"]
        from app.official_mcp.errors import MCPError
        from app.official_mcp.keys import revoke_key

        try:
            revoke_key(connection, key_id, actor={"user_id": "usr_other"}, reason="x")
        except MCPError as exc:
            assert exc.status_code == 404
        else:
            raise AssertionError("非所有者吊销必须拒绝")

        try:
            submit_application(
                connection, user_id="usr_other", email="other@example.invalid",
                purpose="公开行情研究", agreement_version="v1", idempotency_key="idem-other",
                email_verified=True, agreement_accepted=True, scopes=["paper.trade"],
            )
        except MCPError as exc:
            assert exc.code == "SELF_SERVICE_SCOPE_FORBIDDEN"
        else:
            raise AssertionError("自助申请不得请求特权 scope")
        assert connection.execute(
            "SELECT COUNT(*) AS n FROM mcp_developer_applications WHERE user_id='usr_other'"
        ).fetchone()["n"] == 0


def test_application_rotation_counts_one_new_key(client: TestClient, submit, database):
    from app.official_mcp.applications import rotate_application_key

    body = submit().json()
    application_id = body["application"]["id"]
    identity = {"user_id": "usr_alice"}
    with database.transaction() as connection:
        rotated = rotate_application_key(connection, application_id, actor=identity)
    assert rotated["key"].startswith("mgmcp_")
    application = rows(database, "mcp_developer_applications")[0]
    assert application["issued_count"] == 2
    assert application["active_key_id"] == rotated["key_info"]["id"]
    assert len(rows(database, "mcp_api_keys")) == 2


def test_schema_is_idempotent(database):
    from pathlib import Path
    schema = Path(__file__).resolve().parents[2] / "app" / "official_mcp" / "schema.sql"
    raw = database._connect()
    try:
        raw.executescript(schema.read_text(encoding="utf-8"))
        raw.raw.commit()
    finally:
        raw.raw.close()
    names = {row["name"] for row in rows(database, "sqlite_master")} if False else set()
    with database.connection() as connection:
        names = {row[0] for row in connection.execute(
            "SELECT name FROM sqlite_master WHERE type='table'"
        ).fetchall()}
    assert {"mcp_developer_applications", "mcp_api_keys", "mcp_key_audit",
            "mcp_claim_tokens"} <= names
