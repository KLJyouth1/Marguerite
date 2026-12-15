"""Bind-aware Bearer-token policy for HTTP and the server startup path."""

from __future__ import annotations

import secrets

import pytest
from fastapi.testclient import TestClient

from marguerite_workbench.api import app
from marguerite_workbench.auth import (
    ENV_API_TOKEN,
    MISSING_TOKEN_DETAIL,
    authorize_request,
    validate_bind_security,
)
from marguerite_workbench.cli import EXIT_REJECTED, main


@pytest.fixture
def client(_isolated_env):
    with TestClient(app) as test_client:
        yield test_client


def _strong_token() -> str:
    # Generated at runtime: no usable credential is stored in the repository.
    return secrets.token_urlsafe(32)


@pytest.mark.parametrize(
    "host_env",
    ["MARGERITE_BIND_HOST", "MARGERITE_HOST", "HOST"],
)
def test_external_bind_without_token_is_fail_closed(client, monkeypatch, host_env):
    monkeypatch.setenv(host_env, "0.0.0.0")

    health = client.get("/api/health")
    assert health.status_code == 200

    response = client.get("/api/agent/tools")
    assert response.status_code == 503
    assert ENV_API_TOKEN in response.json()["detail"]
    assert "Bearer" not in response.json()["detail"]


def test_external_bind_rejects_weak_token(client, monkeypatch):
    monkeypatch.setenv("MARGERITE_BIND_HOST", "0.0.0.0")
    monkeypatch.setenv(ENV_API_TOKEN, "too-short")

    response = client.get("/api/agent/tools", headers={"Authorization": "Bearer too-short"})
    assert response.status_code == 503
    assert "at least 32 characters" in response.json()["detail"]
    assert "too-short" not in response.text


def test_external_bind_accepts_correct_bearer_and_rejects_wrong_or_missing(
    client, monkeypatch
):
    expected = _strong_token()
    wrong = _strong_token()
    monkeypatch.setenv("MARGERITE_BIND_HOST", "0.0.0.0")
    monkeypatch.setenv(ENV_API_TOKEN, expected)

    assert client.get("/api/health").status_code == 200

    missing = client.get("/api/agent/tools")
    assert missing.status_code == 401
    assert missing.headers["www-authenticate"].startswith("Bearer")

    invalid = client.get(
        "/api/agent/tools", headers={"Authorization": f"Bearer {wrong}"}
    )
    assert invalid.status_code == 401
    assert expected not in invalid.text and wrong not in invalid.text

    malformed = client.get(
        "/api/agent/tools", headers={"Authorization": expected}
    )
    assert malformed.status_code == 401

    accepted = client.get(
        "/api/agent/tools", headers={"Authorization": f"Bearer {expected}"}
    )
    assert accepted.status_code == 200
    assert isinstance(accepted.json()["tools"], list)

    # Legacy non-/api business endpoint is covered by the same ASGI policy.
    assert client.get("/harness/capabilities").status_code == 401
    assert client.get(
        "/harness/capabilities", headers={"Authorization": f"Bearer {expected}"}
    ).status_code == 200


def test_loopback_remains_zero_config(client, monkeypatch):
    monkeypatch.setenv("MARGERITE_BIND_HOST", "127.0.0.1")
    response = client.get("/api/agent/tools")
    assert response.status_code == 200
    assert client.get("/harness/capabilities").status_code == 200


def test_direct_uvicorn_non_loopback_scope_is_denied_without_env_host(
    client, monkeypatch
):
    """ASGI server address catches `uvicorn --host 0.0.0.0` without env config."""
    from marguerite_workbench.auth import authorize_request

    allowed, detail, status = authorize_request(
        "/api/agent/tools", [], scope_server=("192.0.2.10", 8011)
    )
    assert allowed is False
    assert status == 503
    assert ENV_API_TOKEN in detail

    # TestClient's synthetic hostname and real loopback sockets do not trigger
    # the direct-bind fallback, preserving zero-config local tests.
    allowed, _detail, status = authorize_request(
        "/api/agent/tools", [], scope_server=("testserver", 80)
    )
    assert allowed is True and status is None
    allowed, _detail, status = authorize_request(
        "/api/agent/tools", [], scope_server=("127.0.0.1", 8011)
    )
    assert allowed is True and status is None


def test_cors_preflight_is_not_bearer_challenged(client, monkeypatch):
    monkeypatch.setenv("MARGERITE_BIND_HOST", "0.0.0.0")
    token = _strong_token()
    monkeypatch.setenv(ENV_API_TOKEN, token)
    response = client.options(
        "/api/agent/run",
        headers={
            "Origin": "http://127.0.0.1:8011",
            "Access-Control-Request-Method": "POST",
            "Access-Control-Request-Headers": "authorization,content-type",
        },
    )
    assert response.status_code != 401
    assert response.status_code == 200


def test_websocket_policy_default_denies_non_api_paths():
    token = _strong_token()
    headers = [(b"authorization", f"Bearer {token}".encode())]
    env = {"MARGERITE_BIND_HOST": "0.0.0.0", ENV_API_TOKEN: token}

    allowed, _detail, status = authorize_request(
        "/future-events", [], environ=env, websocket=True,
    )
    assert allowed is False and status == 401
    allowed, _detail, status = authorize_request(
        "/future-events", headers, environ=env, websocket=True,
    )
    assert allowed is True


def test_non_ip_localhost_name_is_loopback():
    validate_bind_security("localhost")
    validate_bind_security("::1")
    with pytest.raises(ValueError, match=ENV_API_TOKEN):
        validate_bind_security("192.0.2.20")


def test_cli_serve_defaults_to_environment_host(monkeypatch):
    monkeypatch.setenv("MARGERITE_HOST", "0.0.0.0")
    parser = __import__("marguerite_workbench.cli", fromlist=["build_parser"]).build_parser()
    args = parser.parse_args(["serve"])
    assert args.host == "0.0.0.0"


def test_cli_serve_refuses_external_bind_before_uvicorn(monkeypatch, capsys):
    def _must_not_start(*_args, **_kwargs):
        raise AssertionError("uvicorn.run must not be called for an unsafe bind")

    import uvicorn

    monkeypatch.setattr(uvicorn, "run", _must_not_start)
    code = main(["serve", "--host", "0.0.0.0", "--port", "8011"])
    captured = capsys.readouterr()
    assert code == EXIT_REJECTED
    assert ENV_API_TOKEN in captured.err
    assert MISSING_TOKEN_DETAIL.split(".")[0] in captured.err
