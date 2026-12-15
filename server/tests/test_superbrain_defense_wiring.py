"""超脑防御引擎接入真实登录流量的接线测试。

影子记录：登录失败 / 成功必须写进共享的 DefenseEngine；防御记录本身
失败时必须 fail-open（登录仍按原逻辑返回，只落 warning 日志）。
"""
from __future__ import annotations

import logging

from fastapi.testclient import TestClient

from app.superbrain.defense_api import get_engine

PASSWORD = "correct horse battery"


def _register(client: TestClient, email: str) -> None:
    agreements = [
        {"code": item["code"], "version": item["version"]}
        for item in client.get("/api/eco/agreements?context=register").json()["items"]
    ]
    response = client.post("/api/v1/auth/register", json={
        "email": email, "password": PASSWORD, "org_name": "Defense Wiring Org",
        "device_name": "pytest", "agreements": agreements,
    })
    assert response.status_code == 201, response.text


def test_admin_login_failure_records_account_then_success_clears(client: TestClient):
    engine = get_engine()
    account = "owner"
    for _ in range(3):
        denied = client.post(
            "/api/admin/login", json={"username": "owner", "password": "wrong-password"},
        )
        assert denied.status_code == 401, denied.text

    failures = engine._account_failures.get(account)
    assert failures is not None and len(failures) == 3

    ok = client.post("/api/admin/login", json={"username": "owner", "password": "test-password"})
    assert ok.status_code == 200, ok.text
    assert engine._account_failures.get(account) is None


def test_admin_login_failures_reach_account_lock_reading(client: TestClient):
    engine = get_engine()
    for _ in range(5):
        denied = client.post(
            "/api/admin/login", json={"username": "owner", "password": "wrong-password"},
        )
        assert denied.status_code == 401, denied.text

    # 管理台防御视图读的就是 status_snapshot：锁定读数必须非零。
    snapshot = engine.status_snapshot()
    assert snapshot["active_account_locks"] >= 1


def test_mt_login_failure_records_account_then_success_clears(client: TestClient):
    email = "defense-wiring@example.invalid"
    _register(client, email)
    engine = get_engine()
    for _ in range(2):
        denied = client.post("/api/v1/auth/login", json={
            "email": email, "password": "wrong-password", "device_name": "pytest",
        })
        assert denied.status_code == 401, denied.text

    failures = engine._account_failures.get(email)
    assert failures is not None and len(failures) == 2

    ok = client.post("/api/v1/auth/login", json={
        "email": email, "password": PASSWORD, "device_name": "pytest",
    })
    assert ok.status_code == 200, ok.text
    assert engine._account_failures.get(email) is None


def test_defense_engine_error_is_fail_open(
    client: TestClient, monkeypatch, caplog,
):
    email = "fail-open@example.invalid"
    _register(client, email)

    def boom():
        raise RuntimeError("defense engine down")

    monkeypatch.setattr("app.superbrain.defense_api.get_engine", boom)

    with caplog.at_level(logging.WARNING):
        admin = client.post(
            "/api/admin/login", json={"username": "owner", "password": "wrong-password"},
        )
        assert admin.status_code == 401, admin.text
        mt = client.post("/api/v1/auth/login", json={
            "email": email, "password": "wrong-password", "device_name": "pytest",
        })
        assert mt.status_code == 401, mt.text

    warnings = [
        record.getMessage() for record in caplog.records
        if "superbrain defense record failed" in record.getMessage()
    ]
    assert len(warnings) >= 2, "防御记录失败必须落 warning 日志，不能静默吞掉"
