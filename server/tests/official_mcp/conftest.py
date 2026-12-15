from __future__ import annotations

import sys
from pathlib import Path
from typing import Any

import pytest
from fastapi import FastAPI, Request
from fastapi.responses import JSONResponse
from fastapi.testclient import TestClient

SERVER_ROOT = Path(__file__).resolve().parents[2]
if str(SERVER_ROOT) not in sys.path:
    sys.path.insert(0, str(SERVER_ROOT))

from app.errors import ApiError  # noqa: E402
from app.multitenant.db import Database  # noqa: E402
from app.official_mcp.claims import AESGCMClaimCipher  # noqa: E402
from app.official_mcp.errors import MCPError  # noqa: E402
from app.official_mcp.http_api import create_router  # noqa: E402
from app.official_mcp.keys import reset_rate_windows  # noqa: E402

SCHEMA = SERVER_ROOT / "app" / "official_mcp" / "schema.sql"


class RecordingSender:
    def __init__(self, *, fail_times: int = 0) -> None:
        self.fail_times = fail_times
        self.messages: list[dict[str, Any]] = []

    def send(self, *, to_email: str, subject: str, text: str, html: str | None = None) -> None:
        if self.fail_times > 0:
            self.fail_times -= 1
            raise RuntimeError("simulated smtp unavailable")
        self.messages.append({"to_email": to_email, "subject": subject,
                              "text": text, "html": html})


@pytest.fixture
def database(tmp_path: Path):
    db = Database(f"sqlite:///{(tmp_path / 'mcp-test.db').as_posix()}")
    raw = db._connect()
    try:
        raw.executescript(SCHEMA.read_text(encoding="utf-8"))
        raw.raw.commit()
    finally:
        raw.raw.close()
    yield db
    db.close()


@pytest.fixture
def identity_state():
    return {
        "user_id": "usr_alice",
        "email": "alice@example.invalid",
        "email_verified": True,
        "is_admin": False,
    }


@pytest.fixture
def sender():
    return RecordingSender()


@pytest.fixture
def app(database: Database, identity_state: dict[str, Any], sender: RecordingSender):
    application = FastAPI()
    application.include_router(create_router())
    application.state.mcp_db_provider = lambda request: database
    application.state.mcp_identity_resolver = lambda request: dict(identity_state)  # noqa: E731
    def _email_verified(identity):
        user = identity.get("user") if isinstance(identity, dict) else None
        if isinstance(user, dict) and "email_verified_at_ms" in user:
            return user["email_verified_at_ms"] is not None
        return bool(identity_state["email_verified"])

    application.state.mcp_email_verified = _email_verified
    application.state.mcp_csrf_validator = lambda request, identity: None
    application.state.mcp_claim_cipher = AESGCMClaimCipher("test-only-mcp-claim-secret-123456")
    application.state.mcp_email_sender = sender
    application.state.mcp_endpoint = "https://mcp.example.invalid/api/mcp/v1"
    application.state.mcp_claim_base_url = "https://example.invalid/account/mcp/claim"
    application.state.mcp_docs_url = "https://example.invalid/docs/mcp"
    application.state.mcp_auto_email = False

    @application.exception_handler(ApiError)
    async def api_error(_: Request, exc: ApiError):
        headers = {}
        extra = getattr(exc, "extra", {})
        if extra.get("www_authenticate"):
            headers["WWW-Authenticate"] = extra["www_authenticate"]
        if extra.get("retry_after"):
            headers["Retry-After"] = str(extra["retry_after"])
        return JSONResponse(
            status_code=exc.status_code,
            content={"ok": False, "code": exc.code, "error": exc.message},
            headers=headers,
        )

    @application.exception_handler(MCPError)
    async def mcp_error(request: Request, exc: MCPError):
        return await api_error(request, exc)

    return application


@pytest.fixture
def client(app: FastAPI):
    with TestClient(app) as test_client:
        yield test_client
    reset_rate_windows()


@pytest.fixture
def submit(client: TestClient):
    def _submit(**overrides: Any):
        payload = {
            "purpose": "个人研究：整理公开财报并做只读行情分析",
            "website_url": "https://example.invalid/research",
            "scene": "自己的研究脚本",
            "agreement_version": "2026-12-04.v1",
            "agreement_accepted": True,
            "idempotency_key": "idem-alice-001",
        }
        payload.update(overrides)
        return client.post("/api/mcp/v1/applications", json=payload)

    return _submit


def jsonrpc(method: str, *, rpc_id: Any = 1, params: Any = None) -> dict[str, Any]:
    message: dict[str, Any] = {"jsonrpc": "2.0", "id": rpc_id, "method": method}
    if params is not None:
        message["params"] = params
    return message


def auth(key: str) -> dict[str, str]:
    return {"Authorization": f"Bearer {key}"}


def rows(database: Database, table: str) -> list[dict[str, Any]]:
    with database.connection() as connection:
        return [dict(row) for row in connection.execute(f"SELECT * FROM {table}").fetchall()]
