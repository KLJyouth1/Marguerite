"""GitHub App 集成（后端）：配置管理、webhook 接收、OAuth/设备流代理、安装跟踪。
安全边界：
- client_secret / webhook_secret / 私钥 AESGCM 加密落库（复用 gateway.secrets，GW_SECRET_KEY）；
- webhook 端点公开可达但强制 HMAC-SHA256 验签，未配置 secret 时 fail-closed 拒收；
- 错误响应保留 GitHub 原始状态码与错误体，不翻译成『请重试』；
- 管理端点全部 require_roles('owner') + 审计。
"""
from __future__ import annotations
import hashlib
import hmac
import json
import time
from datetime import datetime, timezone
from fastapi import APIRouter, Depends, HTTPException, Request
from pydantic import BaseModel, Field
from .auth import require_roles
from .db import connect
from .gateway.secrets import open_sealed, seal

router = APIRouter()

# GitHub 侧固定端点与配额（集中命名，避免散落的字面量各自漂移）。
GITHUB_OAUTH_TOKEN_URL = "https://github.com/login/oauth/access_token"
GITHUB_DEVICE_CODE_URL = "https://github.com/login/device/code"
GITHUB_HTTP_TIMEOUT_S = 15
GITHUB_EVENTS_DEFAULT_LIMIT = 50
GITHUB_EVENTS_MIN_LIMIT = 1
GITHUB_EVENTS_MAX_LIMIT = 200
GITHUB_DEVICE_DEFAULT_INTERVAL_S = 5

SCHEMA = """
CREATE TABLE IF NOT EXISTS gh_app_config (
    id INTEGER PRIMARY KEY,
    app_id TEXT NOT NULL,
    app_slug TEXT NOT NULL DEFAULT '',
    client_id TEXT NOT NULL,
    client_secret_sealed TEXT NOT NULL,
    webhook_secret_sealed TEXT NOT NULL DEFAULT '',
    private_key_sealed TEXT NOT NULL DEFAULT '',
    updated_at TEXT NOT NULL,
    updated_by TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS gh_webhook_events (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    delivery_id TEXT NOT NULL,
    event TEXT NOT NULL,
    action TEXT NOT NULL DEFAULT '',
    payload TEXT NOT NULL,
    verified INTEGER NOT NULL DEFAULT 1,
    received_at TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS gh_installations (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    installation_id INTEGER NOT NULL UNIQUE,
    account_login TEXT NOT NULL,
    account_type TEXT NOT NULL DEFAULT '',
    repository_selection TEXT NOT NULL DEFAULT '',
    status TEXT NOT NULL DEFAULT 'active',
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
"""


def ensure_schema(connection) -> None:
    """幂等建表（SQLite/MySQL 双兼容，sqlcompat 翻译 DDL）。"""
    from app.sqlcompat import split_statements
    for stmt in split_statements(SCHEMA):
        connection.execute(stmt)


def _now() -> str:
    return datetime.now(timezone.utc).isoformat(timespec="seconds")


def _audit(request: Request, action: str, result: str, detail: dict | None = None) -> None:
    from contextlib import closing
    with closing(connect(request.app.state.settings.database_url)) as connection:
        from .audit import write_audit
        write_audit(connection, request, action, "github_app", result, detail or {})
        connection.commit()


def _load_config(connection) -> dict | None:
    row = connection.execute("SELECT * FROM gh_app_config WHERE id = 1").fetchone()
    return dict(row) if row else None


def _b64url(data: bytes) -> str:
    import base64
    return base64.urlsafe_b64encode(data).rstrip(b"=").decode("ascii")


def _app_jwt(app_id: str, private_key_pem: str) -> str:
    """RS256 JWT（cryptography 实现，不依赖 PyJWT）。"""
    from cryptography.hazmat.primitives import hashes, serialization
    from cryptography.hazmat.primitives.asymmetric import padding
    header = _b64url(json.dumps({"alg": "RS256", "typ": "JWT"}, separators=(",", ":")).encode())
    now = int(time.time())
    payload = _b64url(json.dumps({"iat": now - 60, "exp": now + 300, "iss": str(app_id)}, separators=(",", ":")).encode())
    signing_input = header + "." + payload
    key = serialization.load_pem_private_key(private_key_pem.encode("utf-8"), password=None)
    sig = key.sign(signing_input.encode("ascii"), padding.PKCS1v15(), hashes.SHA256())
    return signing_input + "." + _b64url(sig)


class GithubConfigInput(BaseModel):
    app_id: str = Field(min_length=1, max_length=32)
    app_slug: str = Field(default="", max_length=128)
    client_id: str = Field(min_length=1, max_length=128)
    client_secret: str = Field(min_length=1, max_length=256)
    webhook_secret: str = Field(default="", max_length=256)
    private_key_pem: str = Field(default="", max_length=20000)


@router.get("/api/admin/github/config")
def github_config_get(request: Request, _: dict = Depends(require_roles("owner"))):
    """读取配置（脱敏：只返回非密钥字段与各密钥的已配置状态）。"""
    from contextlib import closing
    with closing(connect(request.app.state.settings.database_url)) as connection:
        ensure_schema(connection)
        cfg = _load_config(connection)
    if not cfg:
        return {"configured": False}
    return {
        "configured": True,
        "app_id": cfg["app_id"],
        "app_slug": cfg["app_slug"],
        "client_id": cfg["client_id"],
        "has_client_secret": bool(cfg["client_secret_sealed"]),
        "has_webhook_secret": bool(cfg["webhook_secret_sealed"]),
        "has_private_key": bool(cfg["private_key_sealed"]),
        "updated_at": cfg["updated_at"],
        "updated_by": cfg["updated_by"],
    }


@router.put("/api/admin/github/config")
def github_config_put(request: Request, payload: GithubConfigInput, _: dict = Depends(require_roles("owner"))):
    """保存配置：密钥 AESGCM 加密落库，明文不落日志不回显。"""
    from contextlib import closing
    sealed_secret = seal(payload.client_secret)
    sealed_webhook = seal(payload.webhook_secret) if payload.webhook_secret else ""
    sealed_key = seal(payload.private_key_pem) if payload.private_key_pem else ""
    with closing(connect(request.app.state.settings.database_url)) as connection:
        ensure_schema(connection)
        existing = _load_config(connection)
        if existing:
            connection.execute(
                "UPDATE gh_app_config SET app_id=?, app_slug=?, client_id=?, client_secret_sealed=?,"
                " webhook_secret_sealed=?, private_key_sealed=?, updated_at=?, updated_by=? WHERE id=1",
                (payload.app_id, payload.app_slug, payload.client_id, sealed_secret,
                 sealed_webhook, sealed_key, _now(), "admin"),
            )
        else:
            connection.execute(
                "INSERT INTO gh_app_config (id, app_id, app_slug, client_id, client_secret_sealed,"
                " webhook_secret_sealed, private_key_sealed, updated_at, updated_by)"
                " VALUES (1,?,?,?,?,?,?,?,?)",
                (payload.app_id, payload.app_slug, payload.client_id, sealed_secret,
                 sealed_webhook, sealed_key, _now(), "admin"),
            )
        connection.commit()
    _audit(request, "github.config.save", "ok", {"app_id": payload.app_id})
    return {"status": "ok"}


@router.post("/api/github/webhook")
async def github_webhook(request: Request):
    """GitHub App webhook 接收：公开可达，强制 HMAC-SHA256 验签。
    未配置 webhook_secret 时 fail-closed 拒收（401），不猜测、不降级。"""
    from contextlib import closing
    body = await request.body()
    delivery_id = request.headers.get("X-GitHub-Delivery", "")
    event = request.headers.get("X-GitHub-Event", "")
    signature = request.headers.get("X-Hub-Signature-256", "")
    if not delivery_id or not event:
        raise HTTPException(status_code=400, detail="MISSING_GITHUB_HEADERS")
    with closing(connect(request.app.state.settings.database_url)) as connection:
        ensure_schema(connection)
        cfg = _load_config(connection)
    if not cfg or not cfg["webhook_secret_sealed"]:
        raise HTTPException(status_code=401, detail="WEBHOOK_SECRET_NOT_CONFIGURED")
    secret = open_sealed(cfg["webhook_secret_sealed"])
    expected = "sha256=" + hmac.new(secret.encode("utf-8"), body, hashlib.sha256).hexdigest()
    if not hmac.compare_digest(expected, signature):
        raise HTTPException(status_code=401, detail="SIGNATURE_MISMATCH")
    try:
        payload = json.loads(body)
    except (ValueError, UnicodeDecodeError):
        raise HTTPException(status_code=400, detail="INVALID_JSON")
    action = str(payload.get("action", ""))
    with closing(connect(request.app.state.settings.database_url)) as connection:
        ensure_schema(connection)
        connection.execute(
            "INSERT INTO gh_webhook_events (delivery_id, event, action, payload, verified, received_at)"
            " VALUES (?,?,?,?,1,?)",
            (delivery_id, event, action, body.decode("utf-8", errors="replace")[:60000], _now()),
        )
        if event == "installation" and isinstance(payload.get("installation"), dict):
            inst = payload["installation"]
            account = payload.get("sender") or {}
            inst_id = int(inst.get("id", 0))
            if inst_id:
                status = "removed" if action == "deleted" else "active"
                existing = connection.execute(
                    "SELECT id FROM gh_installations WHERE installation_id=?", (inst_id,)
                ).fetchone()
                if existing:
                    connection.execute(
                        "UPDATE gh_installations SET status=?, repository_selection=?, updated_at=? WHERE installation_id=?",
                        (status, str(inst.get("repository_selection", "")), _now(), inst_id),
                    )
                else:
                    connection.execute(
                        "INSERT INTO gh_installations (installation_id, account_login, account_type,"
                        " repository_selection, status, created_at, updated_at) VALUES (?,?,?,?,?,?,?)",
                        (inst_id, str(account.get("login", "")), str(account.get("type", "")),
                         str(inst.get("repository_selection", "")), status, _now(), _now()),
                    )
        connection.commit()
    return {"status": "ok", "delivery": delivery_id, "event": event, "action": action}


@router.get("/api/admin/github/events")
def github_events(
    request: Request,
    limit: int = GITHUB_EVENTS_DEFAULT_LIMIT,
    _: dict = Depends(require_roles("owner")),
):
    """webhook 事件日志（最近 N 条，payload 截断展示）。"""
    from contextlib import closing
    limit = max(GITHUB_EVENTS_MIN_LIMIT, min(limit, GITHUB_EVENTS_MAX_LIMIT))
    with closing(connect(request.app.state.settings.database_url)) as connection:
        ensure_schema(connection)
        rows = connection.execute(
            "SELECT id, delivery_id, event, action, verified, received_at, payload FROM gh_webhook_events"
            " ORDER BY id DESC LIMIT ?", (limit,),
        ).fetchall()
    return {
        "events": [
            {
                "id": r["id"], "delivery_id": r["delivery_id"], "event": r["event"],
                "action": r["action"], "verified": bool(r["verified"]),
                "received_at": r["received_at"], "payload_head": (r["payload"] or "")[:500],
            }
            for r in rows
        ]
    }


@router.get("/api/admin/github/installations")
def github_installations(request: Request, _: dict = Depends(require_roles("owner"))):
    """安装列表（由 installation webhook 事件维护）。"""
    from contextlib import closing
    with closing(connect(request.app.state.settings.database_url)) as connection:
        ensure_schema(connection)
        rows = connection.execute(
            "SELECT installation_id, account_login, account_type, repository_selection, status,"
            " created_at, updated_at FROM gh_installations ORDER BY id DESC LIMIT 100"
        ).fetchall()
    return {"installations": [dict(r) for r in rows]}


@router.get("/api/github/oauth/callback")
def github_oauth_callback(request: Request, code: str = "", state: str = "", error: str = "", error_description: str = ""):
    """OAuth 用户回调：code 换 access_token。错误保留 GitHub 原始码与描述，不翻译。"""
    import httpx
    if error:
        return {"status": "error", "error": error, "error_description": error_description}
    if not code:
        raise HTTPException(status_code=400, detail="MISSING_CODE")
    from contextlib import closing
    with closing(connect(request.app.state.settings.database_url)) as connection:
        ensure_schema(connection)
        cfg = _load_config(connection)
    if not cfg:
        raise HTTPException(status_code=503, detail="GITHUB_APP_NOT_CONFIGURED")
    client_secret = open_sealed(cfg["client_secret_sealed"])
    try:
        with httpx.Client(timeout=GITHUB_HTTP_TIMEOUT_S) as client:
            resp = client.post(
                GITHUB_OAUTH_TOKEN_URL,
                json={"client_id": cfg["client_id"], "client_secret": client_secret, "code": code},
                headers={"Accept": "application/json"},
            )
    except httpx.HTTPError as exc:
        raise HTTPException(status_code=502, detail="GITHUB_UNREACHABLE: " + str(exc)[:200])
    data = resp.json()
    if resp.status_code != 200 or "access_token" not in data:
        return {
            "status": "error",
            "github_status": resp.status_code,
            "github_error": data.get("error", ""),
            "github_error_description": data.get("error_description", ""),
        }
    return {
        "status": "ok",
        "access_token": data["access_token"],
        "token_type": data.get("token_type", "bearer"),
        "scope": data.get("scope", ""),
    }


@router.post("/api/admin/github/device/code")
def github_device_code(request: Request, _: dict = Depends(require_roles("owner"))):
    """设备流启动：向 GitHub 申请 device_code 与 user_code（桌面端用）。"""
    import httpx
    from contextlib import closing
    with closing(connect(request.app.state.settings.database_url)) as connection:
        ensure_schema(connection)
        cfg = _load_config(connection)
    if not cfg:
        raise HTTPException(status_code=503, detail="GITHUB_APP_NOT_CONFIGURED")
    client_secret = open_sealed(cfg["client_secret_sealed"])
    try:
        with httpx.Client(timeout=GITHUB_HTTP_TIMEOUT_S) as client:
            resp = client.post(
                GITHUB_DEVICE_CODE_URL,
                json={"client_id": cfg["client_id"], "scope": "read:user"},
                headers={"Accept": "application/json"},
            )
    except httpx.HTTPError as exc:
        raise HTTPException(status_code=502, detail="GITHUB_UNREACHABLE: " + str(exc)[:200])
    data = resp.json()
    if resp.status_code != 200 or "device_code" not in data:
        return {"status": "error", "github_status": resp.status_code, "github_response": data}
    _audit(request, "github.device.code", "ok", {"interval": data.get("interval", GITHUB_DEVICE_DEFAULT_INTERVAL_S)})
    return {
        "status": "ok",
        "device_code": data["device_code"],
        "user_code": data.get("user_code", ""),
        "verification_uri": data.get("verification_uri", ""),
        "expires_in": data.get("expires_in", 900),
        "interval": data.get("interval", GITHUB_DEVICE_DEFAULT_INTERVAL_S),
    }


@router.post("/api/admin/github/device/token")
def github_device_token(request: Request, payload: dict, _: dict = Depends(require_roles("owner"))):
    """设备流轮询：用 device_code 换 access_token。authorization_pending 原样透传。"""
    import httpx
    from contextlib import closing
    device_code = str(payload.get("device_code", ""))
    if not device_code:
        raise HTTPException(status_code=400, detail="MISSING_DEVICE_CODE")
    with closing(connect(request.app.state.settings.database_url)) as connection:
        ensure_schema(connection)
        cfg = _load_config(connection)
    if not cfg:
        raise HTTPException(status_code=503, detail="GITHUB_APP_NOT_CONFIGURED")
    client_secret = open_sealed(cfg["client_secret_sealed"])
    try:
        with httpx.Client(timeout=GITHUB_HTTP_TIMEOUT_S) as client:
            resp = client.post(
                GITHUB_OAUTH_TOKEN_URL,
                json={
                    "client_id": cfg["client_id"],
                    "client_secret": client_secret,
                    "device_code": device_code,
                    "grant_type": "urn:ietf:params:oauth:grant-type:device_code",
                },
                headers={"Accept": "application/json"},
            )
    except httpx.HTTPError as exc:
        raise HTTPException(status_code=502, detail="GITHUB_UNREACHABLE: " + str(exc)[:200])
    data = resp.json()
    if "access_token" in data:
        _audit(request, "github.device.token", "ok", {})
        return {"status": "ok", "access_token": data["access_token"], "token_type": data.get("token_type", "bearer")}
    return {
        "status": "pending",
        "github_error": data.get("error", ""),
        "github_error_description": data.get("error_description", ""),
    }
