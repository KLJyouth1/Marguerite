from __future__ import annotations

import pytest

from app.errors import ApiError
from app.multitenant.auth import AuthService

from .conftest import PASSWORD, register


def test_refresh_rotates_tokens_and_device_revocation_is_immediate(db):
    identity = register(db, "refresh@example.invalid")
    service = AuthService(db, privacy_salt="test-privacy-salt", mail_mode="sandbox")
    old_refresh = identity["session"]["refresh_token"]
    rotated = service.refresh(old_refresh, "127.0.0.1")

    assert rotated["refresh_token"] != old_refresh
    with pytest.raises(ApiError) as caught:
        service.refresh(old_refresh, "127.0.0.1")
    assert caught.value.code == "UNAUTHORIZED"

    sessions = service.list_sessions(identity["user"]["id"])
    service.revoke_session(identity["user"]["id"], sessions[0]["id"])
    with pytest.raises(ApiError):
        service.authenticate(rotated["access_token"], "127.0.0.1")


def test_login_rate_limit_locks_after_five_failures(db):
    identity = register(db, "lock@example.invalid")
    service = AuthService(db, privacy_salt="test-privacy-salt", mail_mode="sandbox")
    for _ in range(5):
        with pytest.raises(ApiError) as caught:
            service.login(identity["user"]["email"], "wrong-password", "device", "127.0.0.1")
        assert caught.value.code == "UNAUTHORIZED"
    with pytest.raises(ApiError) as locked:
        service.login(identity["user"]["email"], PASSWORD, "device", "127.0.0.1")
    assert locked.value.code == "LOGIN_RATE_LIMITED"
