"""超脑防御器 / 证据库路由的 owner 会话鉴权（收紧）接线测试。

背景（线上已实证的缺口）：``defense_api`` / ``evidence_api`` 的路由此前没有任何
会话鉴权（挂载处也没补）——读端点匿名可读，写端点只凭 ``?approver=noah``
查询参数就能封 IP / 解封 / 解锁账号。本文件逐个端点钉死收紧后的边界：

1. 匿名访问 defense / evidence **每个**端点 → 401/403（逐个断言，不抽样；
   清单与真实注册的路由逐条对账，漏一个端点即判红）；
2. owner 会话访问 → 200 且数据形状不变（既有行为不回退）；
3. 伪造 ``?approver=noah`` 且无会话 → 401/403 且引擎状态零变化
   （封禁表 / 锁定表长度不变、引擎事件与审计链无新增）；
4. 共享 ADMIN_TOKEN / 非 owner 身份 → 同样拒绝且零写入；
5. 扩展 token 仍可用 ``/defense/snapshot``、``/evidence/snapshot``（这两条不许
   被收紧掉），但进不来 defense / evidence 原路由；
6. 反证（负控）：把鉴权依赖摘掉 / 把审批人改回字面量回落时，上述断言必须翻转。
"""
from __future__ import annotations

import os
from contextlib import closing
from datetime import timedelta
from pathlib import Path

import pytest
from fastapi import FastAPI
from fastapi.responses import JSONResponse
from fastapi.testclient import TestClient

from app.auth import admin_key_fingerprint, hash_password, now_iso
from app.db import connect
from app.errors import ApiError
from app.guardian.audit import AuditLog
from app.superbrain import alerts_api, defense_api, evidence_api
from app.superbrain.extension_tokens import TokenStore

# 非 owner 的真实管理员账号（口令 + 168 位密钥都真实存在，走与 owner 相同的登录链路）。
OPERATOR_PASSWORD = "operator-password"
OPERATOR_KEY = "O" * 168
# 共享 ADMIN_TOKEN：身份是合成的 bearer 伪身份，不是某个具体审批人。
SHARED_ADMIN_TOKEN = {"Authorization": "Bearer test-admin-token"}

BANNED_IP = "203.0.113.7"
LOCKED_ACCOUNT = "victim"

# 逐个端点清单：(方法, 路径, 查询参数, 请求体)。不抽样：下面的对账用例会拿它
# 与真实注册的路由逐条比对。
DEFENSE_ENDPOINTS = (
    ("GET", "/api/superbrain/defense/status", None, None),
    ("GET", "/api/superbrain/defense/bans", None, None),
    ("GET", "/api/superbrain/defense/locks", None, None),
    ("GET", "/api/superbrain/defense/risk-top", {"n": 5}, None),
    ("GET", "/api/superbrain/defense/config", None, None),
    ("POST", "/api/superbrain/defense/ban",
     {"ip": BANNED_IP, "reason": "夹具", "hours": 1}, None),
    ("POST", "/api/superbrain/defense/unban", {"ip": BANNED_IP}, None),
    ("POST", "/api/superbrain/defense/unlock-account", {"account": LOCKED_ACCOUNT}, None),
    ("POST", "/api/superbrain/defense/purge-expired", None, None),
)
EVIDENCE_ENDPOINTS = (
    ("GET", "/api/superbrain/evidence/chain/verify", None, None),
    ("GET", "/api/superbrain/evidence/retention/policy", None, None),
    ("GET", "/api/superbrain/evidence/incidents/pytest-missing/verify", None, None),
    ("POST", "/api/superbrain/evidence/incidents/export", None,
     {"incident_id": "pytest", "title": "夹具事件包"}),
    ("POST", "/api/superbrain/evidence/retention/verify-chain-task", None, None),
)
ALL_ENDPOINTS = DEFENSE_ENDPOINTS + EVIDENCE_ENDPOINTS
DEFENSE_WRITE_ENDPOINTS = tuple(item for item in DEFENSE_ENDPOINTS if item[0] == "POST")

# 控制台只读快照走 capabilities_api（owner_or_extension），不在本次收紧范围内。
SNAPSHOT_PATHS = ("/api/superbrain/defense/snapshot", "/api/superbrain/evidence/snapshot")


@pytest.fixture(autouse=True)
def isolated_paths(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> Path:
    """审计库与事件包导出根都指到 tmp：测试绝不往仓库 / 部署目录写盘。"""
    monkeypatch.setenv("SUPERBRAIN_AUDIT_DB", str(tmp_path / "audit.db"))
    monkeypatch.setenv("SUPERBRAIN_EVIDENCE_EXPORT_ROOT", str(tmp_path / "evidence-exports"))
    return tmp_path


def _verify_admin_mfa(client: TestClient, username: str = "owner",
                      password: str = "test-password", key: str | None = None) -> str:
    pending = client.post(
        "/api/admin/login", json={"username": username, "password": password}
    )
    assert pending.status_code == 200, pending.text
    csrf = pending.json()["csrf_token"]
    verified = client.post(
        "/api/admin/login/key",
        json={"key": key if key is not None else client.app.state.test_admin_key},
        headers={"X-Admin-CSRF": csrf},
    )
    assert verified.status_code == 200, verified.text
    return verified.json()["csrf_token"]


def _create_admin_user(client: TestClient, *, user_id: str, username: str,
                       password: str, key: str, role: str) -> None:
    """补一个真实管理员账号（角色可指定），用于验证「非 owner 身份同样拒绝」。"""
    settings = client.app.state.settings
    with closing(connect(settings.database_url)) as connection:
        connection.execute(
            "INSERT INTO admin_users (id, username, password_hash, admin_role, created_at, "
            "key_hash, key_fingerprint, key_issued_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
            (user_id, username, hash_password(password), role, now_iso(),
             hash_password(key), admin_key_fingerprint(key), now_iso()),
        )
        connection.commit()


def _call(client: TestClient, method: str, path: str, params, body,
          headers: dict | None = None):
    return client.request(method, path, params=params, json=body, headers=headers)


def _engine_state(engine) -> tuple:
    """引擎里一切会被写操作改动的东西（封禁表 / 锁定表 / 违规史 / 事件）。"""
    return (
        len(engine._ip_bans), len(engine._account_locks),
        len(engine._ip_violation_history), len(engine._account_lock_history),
        len(engine.events),
    )


def _audit_event_count(client: TestClient) -> int:
    """证据库读的同一份审计链（Guardian AuditLog）里的事件条数。"""
    log = client.app.state.superbrain_audit_log_factory()
    try:
        return len(log.list(limit=1000))
    finally:
        log.close()


def _seed_ban_and_lock(engine) -> None:
    """先造一条生效封禁与一条生效锁定：解封 / 解锁若被放行就一定会改动状态。"""
    engine.ban_ip_manual(BANNED_IP, reason="夹具封禁",
                         duration=timedelta(hours=1), by="夹具")
    for _ in range(engine.config.account_fail_threshold):
        engine.record_login_failure(ip="198.51.100.9", account=LOCKED_ACCOUNT)
    assert engine.is_ip_blocked(BANNED_IP)
    assert engine.is_account_locked(LOCKED_ACCOUNT)


def _registered_routes(app) -> set[tuple[str, str]]:
    """真实挂载的 (方法, 路径)：含 ``include_router`` 的嵌套路由器。"""
    routes: set[tuple[str, str]] = set()
    for method, path in _iter_routes(app):
        routes.add((method, path))
    return routes


def _iter_routes(node, prefix: str = ""):
    for route in getattr(node, "routes", []) or []:
        path = getattr(route, "path", None)
        if path is not None:
            for method in getattr(route, "methods", None) or set():
                yield method, prefix + path
        original = getattr(route, "original_router", None)
        if original is not None:
            include_prefix = getattr(
                getattr(route, "include_context", None), "prefix", "") or ""
            yield from _iter_routes(original, prefix + include_prefix)


def _template_of(path: str, templates: set[str]) -> str | None:
    """把带具体参数值的请求路径对回注册时的路径模板（含 ``{...}`` 占位）。"""
    parts = path.split("/")
    for template in templates:
        template_parts = template.split("/")
        if len(template_parts) != len(parts):
            continue
        if all(segment.startswith("{") or segment == part
               for segment, part in zip(template_parts, parts)):
            return template
    return None


def _app_without_auth(routers) -> FastAPI:
    """负控用：把路由按原路径重新注册一遍，**不带**路由级鉴权依赖。"""
    app = FastAPI()

    @app.exception_handler(ApiError)
    async def _api_error(_request, exc: ApiError):  # noqa: ANN001 - 与主应用同一渲染口径
        return JSONResponse(status_code=exc.status_code,
                            content={"ok": False, "code": exc.code, "error": exc.message})

    for router in routers:
        for route in router.routes:
            app.add_api_route(route.path, route.endpoint, methods=sorted(route.methods))
    return app


# -- 清单与真实路由对账（证明「逐个端点断言，不抽样」） --------------------------

def test_endpoint_manifest_covers_every_registered_route(client: TestClient):
    routes = {(method, path) for method, path in _registered_routes(client.app)
              if path.startswith(("/api/superbrain/defense/", "/api/superbrain/evidence/"))}
    routes -= {("GET", path) for path in SNAPSHOT_PATHS}
    templates = {path for _method, path in routes}

    covered: set[tuple[str, str]] = set()
    for method, path, _params, _body in ALL_ENDPOINTS:
        template = _template_of(path, templates)
        assert template is not None, f"清单里的端点没有真实路由：{method} {path}"
        covered.add((method, template))
    assert covered == routes, f"漏掉未断言的端点：{routes - covered}"


# -- 1. 匿名逐个端点拒绝 ---------------------------------------------------------

def test_anonymous_is_denied_on_every_endpoint(client: TestClient):
    engine = defense_api.get_engine()
    _seed_ban_and_lock(engine)
    before = _engine_state(engine)

    for method, path, params, body in ALL_ENDPOINTS:
        response = _call(client, method, path, params, body)
        assert response.status_code in (401, 403), f"{method} {path}: {response.text}"
        assert response.json()["code"] == "UNAUTHORIZED", f"{method} {path}: {response.text}"

    assert _engine_state(engine) == before, "匿名请求不得改动任何防御状态"


# -- 2. owner 会话：200 且数据形状不变 -------------------------------------------

def test_owner_session_reads_defense_endpoints_with_unchanged_shape(client: TestClient):
    _verify_admin_mfa(client)

    status = client.get("/api/superbrain/defense/status")
    assert status.status_code == 200, status.text
    assert set(status.json()) == {
        "connected", "source", "active_ip_bans", "active_account_locks",
        "manual_review_pending", "risk_top", "events_recorded", "at",
    }

    bans = client.get("/api/superbrain/defense/bans")
    assert bans.status_code == 200, bans.text
    assert set(bans.json()) == {"bans"}

    locks = client.get("/api/superbrain/defense/locks")
    assert locks.status_code == 200, locks.text
    assert set(locks.json()) == {"locks"}

    risk = client.get("/api/superbrain/defense/risk-top", params={"n": 5})
    assert risk.status_code == 200, risk.text
    assert set(risk.json()) == {"risk_top"}

    config = client.get("/api/superbrain/defense/config")
    assert config.status_code == 200, config.text
    assert set(config.json()) == {
        "account_fail_window_minutes", "account_fail_threshold", "account_lock_minutes",
        "ip_fail_window_minutes", "ip_fail_threshold", "ip_ban_hours",
        "ip_repeat_ban_hours", "ip_third_ban_days", "bucket_capacity",
        "bucket_refill_per_second", "tighten_factor", "allowlist_configured",
    }


def test_owner_session_reads_evidence_endpoints_with_unchanged_shape(
    client: TestClient, isolated_paths: Path
):
    csrf = _verify_admin_mfa(client)
    headers = {"X-Admin-CSRF": csrf}

    chain = client.get("/api/superbrain/evidence/chain/verify")
    assert chain.status_code == 200, chain.text
    assert set(chain.json()) == {"ok", "broken_at"}

    policy = client.get("/api/superbrain/evidence/retention/policy")
    assert policy.status_code == 200, policy.text
    assert set(policy.json()) == {
        "hot_days", "hot_days_default", "cold_archive_prefix", "cold_archive_location",
    }

    missing = client.get("/api/superbrain/evidence/incidents/pytest-missing/verify")
    assert missing.status_code == 200, missing.text
    assert missing.json()["ok"] is False

    exported = client.post("/api/superbrain/evidence/incidents/export",
                           json={"incident_id": "pytest", "title": "夹具事件包"},
                           headers=headers)
    assert exported.status_code == 200, exported.text
    body = exported.json()
    assert set(body) == {"incident_id", "dir", "files", "events_sha256", "chain_ok", "broken_at"}
    assert Path(body["dir"]).is_relative_to(isolated_paths), "事件包不得写进仓库 / 部署目录"

    task = client.post("/api/superbrain/evidence/retention/verify-chain-task", headers=headers)
    assert task.status_code == 200, task.text
    assert set(task.json()) == {"ok", "broken_at", "alerted", "alerts_recorded"}


def test_owner_session_write_actions_record_real_identity(client: TestClient):
    csrf = _verify_admin_mfa(client)
    headers = {"X-Admin-CSRF": csrf}
    engine = defense_api.get_engine()

    banned = client.post("/api/superbrain/defense/ban",
                         params={"ip": BANNED_IP, "reason": "夹具", "hours": 1},
                         headers=headers)
    assert banned.status_code == 200, banned.text
    assert set(banned.json()) == {"banned", "until", "level"}
    assert engine.is_ip_blocked(BANNED_IP)
    ban_event = engine.events[-1]
    assert ban_event["action"] == "ip_ban_manual"
    assert "owner" in ban_event["detail"] and "noah" not in ban_event["detail"]

    unbanned = client.post("/api/superbrain/defense/unban", params={"ip": BANNED_IP},
                           headers=headers)
    assert unbanned.status_code == 200, unbanned.text
    assert unbanned.json() == {"unbanned": BANNED_IP}
    assert not engine.is_ip_blocked(BANNED_IP)
    unban_event = engine.events[-1]
    assert unban_event["action"] == "ip_unban_manual"
    assert "owner" in unban_event["detail"] and "noah" not in unban_event["detail"]

    for _ in range(engine.config.account_fail_threshold):
        engine.record_login_failure(ip="198.51.100.9", account=LOCKED_ACCOUNT)
    unlocked = client.post("/api/superbrain/defense/unlock-account",
                           params={"account": LOCKED_ACCOUNT}, headers=headers)
    assert unlocked.status_code == 200, unlocked.text
    assert unlocked.json() == {"unlocked": LOCKED_ACCOUNT}
    unlock_event = engine.events[-1]
    assert unlock_event["action"] == "account_unlock_manual"
    assert "owner" in unlock_event["detail"] and "noah" not in unlock_event["detail"]

    purged = client.post("/api/superbrain/defense/purge-expired", headers=headers)
    assert purged.status_code == 200, purged.text
    assert set(purged.json()) == {"unbanned_ips", "unlocked_accounts"}


# -- 3. 伪造 approver 且无会话：401/403 + 引擎零写入 ------------------------------

def test_forged_approver_without_session_changes_nothing(client: TestClient):
    engine = defense_api.get_engine()
    _seed_ban_and_lock(engine)
    sink: list[dict] = []
    engine.attach_audit(sink.append)
    before = _engine_state(engine)
    audit_before = _audit_event_count(client)

    for method, path, params, _body in DEFENSE_WRITE_ENDPOINTS:
        forged = dict(params or {})
        forged["approver"] = "noah"
        response = _call(client, method, path, forged, None)
        assert response.status_code in (401, 403), f"{method} {path}: {response.text}"
        assert response.json()["code"] == "UNAUTHORIZED", f"{method} {path}: {response.text}"

    assert _engine_state(engine) == before, "伪造 approver 不得改动封禁表 / 锁定表 / 引擎事件"
    assert sink == [], "伪造 approver 不得向审计链发出任何事件"
    assert _audit_event_count(client) == audit_before, "审计链不得新增事件"
    assert engine.is_ip_blocked(BANNED_IP) and engine.is_account_locked(LOCKED_ACCOUNT)


# -- 4. 共享 ADMIN_TOKEN / 非 owner 身份同样拒绝 ---------------------------------

def test_shared_admin_token_cannot_approve_write_actions(client: TestClient):
    engine = defense_api.get_engine()
    _seed_ban_and_lock(engine)
    before = _engine_state(engine)

    for method, path, params, _body in DEFENSE_WRITE_ENDPOINTS:
        forged = dict(params or {})
        forged["approver"] = "noah"
        response = _call(client, method, path, forged, None, headers=SHARED_ADMIN_TOKEN)
        assert response.status_code == 403, f"{method} {path}: {response.text}"
        assert response.json()["code"] == "APPROVER_IDENTITY_REQUIRED", (
            f"{method} {path}: {response.text}"
        )

    assert _engine_state(engine) == before, "共享 ADMIN_TOKEN 不得写入任何防御状态"
    assert engine.is_ip_blocked(BANNED_IP) and engine.is_account_locked(LOCKED_ACCOUNT)


def test_non_owner_admin_is_denied_on_every_endpoint(client: TestClient):
    engine = defense_api.get_engine()
    _seed_ban_and_lock(engine)
    before = _engine_state(engine)
    _create_admin_user(client, user_id="operator-1", username="operator",
                       password=OPERATOR_PASSWORD, key=OPERATOR_KEY, role="operator")
    csrf = _verify_admin_mfa(client, username="operator",
                             password=OPERATOR_PASSWORD, key=OPERATOR_KEY)
    headers = {"X-Admin-CSRF": csrf}

    for method, path, params, body in ALL_ENDPOINTS:
        response = _call(client, method, path, params, body, headers=headers)
        assert response.status_code == 403, f"{method} {path}: {response.text}"
        assert response.json()["code"] == "RBAC_FORBIDDEN", f"{method} {path}: {response.text}"

    assert _engine_state(engine) == before, "非 owner 身份不得写入任何防御状态"


# -- 5. 扩展 token：快照仍可用，原路由进不来 --------------------------------------

def test_extension_token_keeps_snapshots_but_cannot_reach_raw_routes(
    client: TestClient, monkeypatch: pytest.MonkeyPatch
):
    store = TokenStore(None)
    issued = store.issue(device_id="pytest-ext", scopes=("superbrain:read", "superbrain:act"))
    monkeypatch.setattr(alerts_api, "token_store", store)
    headers = {
        "Authorization": f"Bearer {issued.plaintext}",
        "X-Superbrain-Device": "pytest-ext",
    }

    for path in SNAPSHOT_PATHS:
        response = client.get(path, headers=headers)
        assert response.status_code == 200, f"{path}: {response.text}"
        assert response.json()["connected"] is True

    for method, path, params, body in ALL_ENDPOINTS:
        response = _call(client, method, path, params, body, headers=headers)
        assert response.status_code in (401, 403), f"{method} {path}: {response.text}"
        assert response.json()["code"] == "UNAUTHORIZED", f"{method} {path}: {response.text}"


# -- 6. 反证（负控） --------------------------------------------------------------

def test_negative_control_without_auth_dependency_flips_anonymous_denials(client: TestClient):
    """反证：把鉴权依赖摘掉 → 「匿名必须 401/403」必须翻转成匿名可读 200。

    破坏点：按原路径重新注册 defense / evidence 路由，不带路由级 ``require_roles("owner")``。
    期望翻转：正常路径（见 test_anonymous_is_denied_on_every_endpoint）匿名读是 401；
    破坏后同一批读端点匿名直接 200——证明那道 401 真的来自鉴权依赖。
    """
    evidence_router = evidence_api.create_evidence_router(
        audit_log_factory=lambda: AuditLog(os.environ["SUPERBRAIN_AUDIT_DB"]),
        export_root=os.environ["SUPERBRAIN_EVIDENCE_EXPORT_ROOT"],
    )
    stripped = TestClient(_app_without_auth([defense_api.router, evidence_router]))

    for method, path, params, body in ALL_ENDPOINTS:
        if method != "GET":
            continue
        response = _call(stripped, method, path, params, body)
        assert response.status_code == 200, (
            f"{method} {path}: 摘掉鉴权依赖后匿名必须可读（断言翻转），实际 {response.text}"
        )


def test_negative_control_literal_approver_fallback_flips_shared_token_denial(
    client: TestClient, monkeypatch: pytest.MonkeyPatch
):
    """反证：把审批人推导改回字面量回落 → 共享 ADMIN_TOKEN 的 403 + 零写入必须翻转。

    破坏点：``defense_api._approver`` 换成恒返回字面量 ``"noah"``。
    期望翻转：正常路径（见 test_shared_admin_token_cannot_approve_write_actions）是
    403 ``APPROVER_IDENTITY_REQUIRED`` 且零写入；破坏后同一请求变成 200 + 真解封，
    审计里的操作人也变成字面量——证明那道 403 完全来自真实身份推导。
    """
    engine = defense_api.get_engine()
    _seed_ban_and_lock(engine)
    monkeypatch.setattr(defense_api, "_approver", lambda request: "noah")

    response = client.post("/api/superbrain/defense/unban",
                           params={"ip": BANNED_IP, "approver": "noah"},
                           headers=SHARED_ADMIN_TOKEN)
    assert response.status_code == 200, response.text
    assert response.json() == {"unbanned": BANNED_IP}
    assert not engine.is_ip_blocked(BANNED_IP)
    assert "noah" in engine.events[-1]["detail"]


def test_negative_control_without_auth_and_literal_fallback_reopens_forged_approver(
    client: TestClient, monkeypatch: pytest.MonkeyPatch
):
    """反证：鉴权依赖摘掉 + 审批人回落字面量 → 伪造 approver 的零写入断言必须翻转。

    这正是修复前的缺口形状：没有会话鉴权、审批人只看客户端入参。破坏后同一请求
    匿名即可封 IP——证明零写入来自「真实身份推导 + 路由鉴权」两道闸，不是别处兜底。
    """
    engine = defense_api.get_engine()
    monkeypatch.setattr(defense_api, "_approver", lambda request: "noah")
    stripped = TestClient(_app_without_auth([defense_api.router]))

    response = stripped.post("/api/superbrain/defense/ban",
                             params={"ip": BANNED_IP, "reason": "伪造", "approver": "noah"})
    assert response.status_code == 200, response.text
    assert engine.is_ip_blocked(BANNED_IP)
