"""超脑控制台能力契约 / 时序 / 只读快照（capabilities_api）的接线测试。

只钉最容易出错的边界：
1. ``GET /capabilities``：形状逐键断言、``contract == 1``、actions 覆盖契约要求的全部
   ``type`` 且 tier 正确、``endpoints`` 登记的端点真实存在、响应里没有任何密钥 / 哈希；
   鉴权：无 token 401、只读 token 403、带 act 的扩展 token 200。
2. 「清单里的 type 与实际可执行的动作集合一致」：清单里每个动作登记的执行端点必须真的
   挂在应用上；对话动作登记表（``agent_api.READ_ACTIONS`` / ``WRITE_ACTIONS``）里的动作
   一个都不许漏。
3. ``GET /status/series``：``hours`` 越界 400、桶连续且补零、顺序稳定、探针名与告警
   计数与底层数据一致（先插入已知数据再断言）。
4. 三张只读快照：扩展 token 能读（models_api 的读端点它进不来），无密钥泄漏。
5. 反证（负控）：把清单生成器打成「漏掉一个 action」、把桶补零打成「不补零」时，
   对应断言必须翻转。
"""
from __future__ import annotations

import json
import re
from datetime import datetime, timedelta, timezone
from pathlib import Path

import pytest
from fastapi.testclient import TestClient

from app.superbrain import agent_api, alerts_api, capabilities_api
from app.superbrain.alerts import AlertRecord, AlertSeverity
from app.superbrain.extension_tokens import TokenStore

# 契约要求的动作与档位（这是规格本身，钉在测试里；实现只认 capabilities_api 的清单）。
REQUIRED_TIERS = {
    "run_probe": "read",
    "check_integrity": "read",
    "check_maintenance": "read",
    "list_roster": "read",
    "defense_snapshot": "read",
    "evidence_chain": "read",
    "models_snapshot": "read",
    "ack_alert": "write",
    "false_positive": "write",
    "escalate_due": "write",
    "stop_defense": "write_high",
    "resume_defense": "write_high",
    "takeover": "write_high",
    "cleanup": "write_high",
    "revoke_tokens": "write_high",
    "unban": "write_high",
}
ACTION_KEYS = {"type", "tier", "label", "impact", "evidence", "since", "auth"}
ENDPOINT_KEYS = {"path", "method", "since"}
TIERS = {
    "read": {"approval": "none"},
    "write": {"approval": "confirm"},
    "write_high": {"approval": "typed_confirm"},
    "browser": {"approval": "typed_confirm"},
}
SURFACES = ["sidepanel", "dashboard", "popup", "widget"]
# 任何一层字典里都不许出现的密钥 / 哈希字段名。
SECRET_KEYS = {
    "token", "token_hash", "hash", "prev_hash", "secret", "credential",
    "credential_secret", "sealed_credential", "password", "api_key", "plaintext",
}
HOURS = 24


@pytest.fixture
def agent_dir(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> Path:
    """把巡检 SQLite 与审计库都指到 tmp，别写部署机 / 仓库目录。"""
    data = tmp_path / "superbrain-agent"
    monkeypatch.setattr(agent_api, "DATA_DIR", data)
    monkeypatch.setattr(agent_api, "DB_PATH", data / "superbrain-agent.db")
    monkeypatch.setattr(agent_api, "PERSONA_PATH", data / "superbrain-persona.md")
    monkeypatch.setenv("SUPERBRAIN_AUDIT_DB", str(tmp_path / "audit.db"))
    return data


@pytest.fixture
def clean_state(agent_dir: Path):
    """清掉进程内告警单例，让每条用例从同一初始态出发。"""
    def _reset() -> None:
        store = alerts_api.alert_store
        store.alerts.clear()
        store.timeline.clear()
        store.false_positive_log.clear()
        store.demoted_severity.clear()
        store._last_sent.clear()

    _reset()
    yield
    _reset()


def _ext_headers(monkeypatch: pytest.MonkeyPatch, *, device: str = "pytest-console",
                 scopes: tuple[str, ...] = ("superbrain:read", "superbrain:act")) -> dict:
    """签发一条真 token 并把扩展 token 库换上去（走真实鉴权链路）。"""
    store = TokenStore(None)
    issued = store.issue(device_id=device, scopes=scopes)
    monkeypatch.setattr(alerts_api, "token_store", store)
    return {"Authorization": f"Bearer {issued.plaintext}",
            "X-Superbrain-Device": device}


def _iter_routes(node: object, prefix: str = ""):
    """遍历真实挂载的路由（含 ``include_router`` 的嵌套路由器）。"""
    for route in getattr(node, "routes", []) or []:
        path = getattr(route, "path", None)
        if path is not None:
            yield prefix + path, (getattr(route, "methods", None) or set())
        original = getattr(route, "original_router", None)
        if original is not None:
            include_prefix = getattr(
                getattr(route, "include_context", None), "prefix", "") or ""
            yield from _iter_routes(original, prefix + include_prefix)


def _route_set(app) -> set[tuple[str, str]]:
    return {(path, method)
            for path, methods in _iter_routes(app)
            for method in methods}


# -- 契约断言（正例与负控共用同一份） ---------------------------------------------

def _assert_actions_cover_contract(body: dict) -> None:
    """清单必须覆盖契约要求的全部 type，且 tier 一字不差。"""
    tiers = {action["type"]: action["tier"] for action in body["actions"]}
    assert tiers == REQUIRED_TIERS, (
        f"动作清单与契约不一致：缺 {set(REQUIRED_TIERS) - set(tiers)}，"
        f"多 {set(tiers) - set(REQUIRED_TIERS)}，"
        f"档位不符 {[(k, tiers[k], REQUIRED_TIERS[k]) for k in set(tiers) & set(REQUIRED_TIERS) if tiers[k] != REQUIRED_TIERS[k]]}"
    )


def _assert_series_continuous(body: dict, *, hours: int) -> None:
    """桶必须连续补零：hours 个桶、相邻 60 分钟、升序。"""
    assert body["hours"] == hours
    assert body["bucket_minutes"] == 60
    for key, fields in (("alerts", ("created", "acked")), ("due", ("count",))):
        rows = body[key]
        assert len(rows) == hours, f"{key} 桶数 {len(rows)} != {hours}（缺桶 = 没补零）"
        stamps = [datetime.fromisoformat(row["t"]) for row in rows]
        assert stamps == sorted(stamps), f"{key} 桶未按时间升序"
        for earlier, later in zip(stamps, stamps[1:]):
            assert later - earlier == timedelta(minutes=60), f"{key} 桶不连续"
        for row in rows:
            assert set(row) == {"t", *fields}
            assert all(isinstance(row[field], int) for field in fields)
    for probe in body["probes"]:
        buckets = probe["buckets"]
        assert len(buckets) == hours, f"探针 {probe['name']} 桶数 {len(buckets)} != {hours}"
        stamps = [datetime.fromisoformat(row["t"]) for row in buckets]
        assert stamps == sorted(stamps)
        for earlier, later in zip(stamps, stamps[1:]):
            assert later - earlier == timedelta(minutes=60)
        for row in buckets:
            assert set(row) == {"t", "up", "total"}
            assert row["up"] <= row["total"]


def _all_keys(node: object) -> set[str]:
    keys: set[str] = set()
    if isinstance(node, dict):
        for key, value in node.items():
            keys.add(str(key))
            keys |= _all_keys(value)
    elif isinstance(node, list):
        for item in node:
            keys |= _all_keys(item)
    return keys


def _assert_no_secret_material(body: dict, *, plaintext: str = "") -> None:
    text = json.dumps(body, ensure_ascii=False)
    if plaintext:
        assert plaintext not in text, "响应里出现了 token 明文"
    assert not re.search(r"sb_[A-Za-z0-9_\-]{8,}", text), "响应里出现了 sb_ 开头的 token"
    assert not re.search(r"\b[0-9a-f]{64}\b", text), "响应里出现了 64 位哈希"
    assert not (_all_keys(body) & SECRET_KEYS), (
        f"响应里出现了密钥 / 哈希字段：{_all_keys(body) & SECRET_KEYS}"
    )


# -- capabilities ----------------------------------------------------------------

def test_capabilities_shape_is_exact(client: TestClient, monkeypatch: pytest.MonkeyPatch):
    headers = _ext_headers(monkeypatch)
    response = client.get("/api/superbrain/capabilities", headers=headers)
    assert response.status_code == 200, response.text
    body = response.json()

    assert set(body) == {"contract", "server_time", "surfaces", "tiers", "actions", "endpoints"}
    assert body["contract"] == 1
    assert body["surfaces"] == SURFACES
    assert body["tiers"] == TIERS
    # server_time：与既有端点同口径的本地时区 ISO 串（带偏移、到秒）。
    stamp = datetime.fromisoformat(body["server_time"])
    assert stamp.tzinfo is not None
    assert stamp.utcoffset() is not None
    assert body["server_time"] == stamp.isoformat(timespec="seconds")

    assert body["actions"], "动作清单不能为空"
    for action in body["actions"]:
        assert set(action) == ACTION_KEYS
        assert action["tier"] in TIERS
        assert action["label"] and action["impact"], "每个动作都要有中文名与影响范围"
        assert action["evidence"], "每个动作都要写清成功路径的证据种类"
        assert action["since"] == 1
    for endpoint in body["endpoints"]:
        assert set(endpoint) == ENDPOINT_KEYS
        assert endpoint["method"] in {"GET", "POST"}
        assert endpoint["path"].startswith("/")
        assert endpoint["since"] == 1


def test_capabilities_actions_cover_contract_types(client: TestClient,
                                                   monkeypatch: pytest.MonkeyPatch):
    body = client.get("/api/superbrain/capabilities",
                      headers=_ext_headers(monkeypatch)).json()
    _assert_actions_cover_contract(body)
    # 写动作必须写清「会改什么」；只读动作不许冒充写档。
    for action in body["actions"]:
        if action["tier"] == "read":
            assert action["evidence"] in {"none", "probe_row"}
        else:
            assert action["evidence"] not in {"none", ""}, (
                f"写动作 {action['type']} 必须带外部副作用证据种类"
            )


def test_manifest_matches_executable_action_set(client: TestClient,
                                                monkeypatch: pytest.MonkeyPatch):
    """清单里的 type 与实际可执行的动作集合一致：每个动作登记的端点必须真的挂着。"""
    routes = _route_set(client.app)
    specs = capabilities_api.action_specs()
    declared = {spec.type for spec in specs}
    executable = {spec.type for spec in specs
                  if (f"/api/superbrain{spec.path}", spec.method) in routes}
    assert executable == declared, (
        f"清单里登记了却没有真实执行端点的动作：{declared - executable}"
    )
    # 反向：对话动作登记表里的动作一个都不许从契约里漏掉。
    assert set(agent_api.READ_ACTIONS) <= declared
    assert set(agent_api.WRITE_ACTIONS) <= declared
    # 契约登记的只读端点也必须真实存在（路径含参数模板的按注册形态比对）。
    for path, method in capabilities_api.READ_ENDPOINTS:
        assert (f"/api/superbrain{path}", method) in routes, f"契约登记的端点不存在：{path}"

    body = client.get("/api/superbrain/capabilities",
                      headers=_ext_headers(monkeypatch)).json()
    assert [action["type"] for action in body["actions"]] == [spec.type for spec in specs]
    _assert_actions_cover_contract(body)


def _iter_route_objects(node: object, prefix: str = ""):
    """与 ``_iter_routes`` 同一条遍历，但把 route 对象一起带出来（要读它的鉴权依赖）。"""
    for route in getattr(node, "routes", []) or []:
        path = getattr(route, "path", None)
        if path is not None:
            yield prefix + path, (getattr(route, "methods", None) or set()), route
        original = getattr(route, "original_router", None)
        if original is not None:
            include_prefix = getattr(
                getattr(route, "include_context", None), "prefix", "") or ""
            yield from _iter_route_objects(original, prefix + include_prefix)


def test_action_auth_matches_real_route_dependency(client: TestClient,
                                                   monkeypatch: pytest.MonkeyPatch):
    """契约里每个动作的 ``auth`` 必须与它真实执行端点的鉴权依赖一致。

    漂移场景：有人把某个端点从 ``owner_or_extension`` 改成 ``require_roles("owner")``
    却忘了同步 ``OWNER_ONLY_ACTIONS`` —— 扩展会以为能直连，点下去只剩 401/403。
    """
    index: dict[tuple[str, str], object] = {}
    for path, methods, route in _iter_route_objects(client.app):
        for method in methods:
            index[(path, method)] = route

    body = client.get("/api/superbrain/capabilities",
                      headers=_ext_headers(monkeypatch)).json()
    assert body["actions"]
    for action in body["actions"]:
        spec = next(s for s in capabilities_api.action_specs() if s.type == action["type"])
        key = (f"/api/superbrain{spec.path}", spec.method)
        assert key in index, f"动作 {spec.type} 的端点没挂载：{key}"
        dependant = getattr(index[key], "dependant", None)
        deps = getattr(dependant, "dependencies", None) or []
        names = {getattr(dep.call, "__name__", "") for dep in deps}
        direct = "owner_or_extension" in names
        assert action["auth"] == ("owner_or_extension" if direct else "owner"), (
            f"{spec.type} 的 auth={action['auth']} 与真实鉴权依赖不符：{sorted(names)}"
        )


def test_capabilities_leaks_no_secret_material(client: TestClient,
                                               monkeypatch: pytest.MonkeyPatch):
    store = TokenStore(None)
    issued = store.issue(device_id="pytest-secret", scopes=("superbrain:read", "superbrain:act"))
    monkeypatch.setattr(alerts_api, "token_store", store)
    response = client.get("/api/superbrain/capabilities", headers={
        "Authorization": f"Bearer {issued.plaintext}",
        "X-Superbrain-Device": "pytest-secret",
    })
    assert response.status_code == 200, response.text
    _assert_no_secret_material(response.json(), plaintext=issued.plaintext)


def test_capabilities_auth_boundary(client: TestClient, monkeypatch: pytest.MonkeyPatch):
    anonymous = client.get("/api/superbrain/capabilities")
    assert anonymous.status_code == 401, anonymous.text
    assert anonymous.json()["code"] == "UNAUTHORIZED"

    read_only = _ext_headers(monkeypatch, device="pytest-readonly",
                             scopes=("superbrain:read",))
    denied = client.get("/api/superbrain/capabilities", headers=read_only)
    assert denied.status_code == 403, denied.text
    assert denied.json()["code"] == "TOKEN_SCOPE_FORBIDDEN"

    allowed = client.get("/api/superbrain/capabilities",
                         headers=_ext_headers(monkeypatch, device="pytest-act"))
    assert allowed.status_code == 200, allowed.text


# -- series ----------------------------------------------------------------------

def _now_local() -> datetime:
    return datetime.now(timezone.utc).astimezone()


def _bucket_starts(hours: int) -> list[datetime]:
    """测试自己算桶（不复用实现）：上一整点收尾，共 hours 个整点桶。"""
    end = _now_local().replace(minute=0, second=0, microsecond=0)
    return [end - timedelta(hours=hours - index) for index in range(hours)]


def _insert_probe(name: str, at: datetime, ok: int) -> None:
    with agent_api._conn() as connection:
        connection.execute(
            "INSERT INTO probes (name, ok, detail, at) VALUES (?, ?, ?, ?)",
            (name, ok, "夹具", at.isoformat(timespec="seconds")))
        connection.commit()


def _seed_alert(*, created: datetime, acknowledged: datetime | None = None,
                severity: AlertSeverity = AlertSeverity.PAGE) -> AlertRecord:
    alert = AlertRecord(
        name="夹具告警", service="svc", region="prod", severity=severity,
        created_at=created.astimezone(timezone.utc).isoformat())
    if acknowledged is not None:
        alert.acknowledge(now=acknowledged.astimezone(timezone.utc))
    alerts_api.alert_store.alerts.append(alert)
    return alert


def test_series_rejects_out_of_range_hours(client: TestClient, agent_dir: Path,
                                          clean_state, monkeypatch: pytest.MonkeyPatch):
    headers = _ext_headers(monkeypatch)
    for hours in (0, -1, 169, 1000):
        response = client.get(f"/api/superbrain/status/series?hours={hours}", headers=headers)
        assert response.status_code == 400, response.text
        assert response.json()["code"] == "SERIES_HOURS_OUT_OF_RANGE"

    for hours in (1, 168):
        ok = client.get(f"/api/superbrain/status/series?hours={hours}", headers=headers)
        assert ok.status_code == 200, ok.text
        assert len(ok.json()["alerts"]) == hours

    default = client.get("/api/superbrain/status/series", headers=headers)
    assert default.status_code == 200, default.text
    assert default.json()["hours"] == 24

    anonymous = client.get("/api/superbrain/status/series")
    assert anonymous.status_code == 401, anonymous.text


def test_series_buckets_are_continuous_zero_filled_and_ordered(
    client: TestClient, agent_dir: Path, clean_state, monkeypatch: pytest.MonkeyPatch
):
    monkeypatch.setattr(agent_api, "PROBES", [("丙探针", "127.0.0.1", 1)])
    starts = _bucket_starts(HOURS)
    _insert_probe("甲探针", starts[-1] + timedelta(minutes=5), 1)
    _insert_probe("甲探针", starts[-1] + timedelta(minutes=6), 0)
    _insert_probe("乙探针", starts[-3] + timedelta(minutes=1), 1)

    body = client.get("/api/superbrain/status/series",
                      headers=_ext_headers(monkeypatch)).json()
    assert set(body) == {"hours", "bucket_minutes", "generated_at", "probes", "alerts", "due"}
    _assert_series_continuous(body, hours=HOURS)

    names = [probe["name"] for probe in body["probes"]]
    assert names == sorted(names), "probes 必须按 name 升序"
    assert set(names) == {"丙探针", "乙探针", "甲探针"}
    stamps = [datetime.fromisoformat(row["t"]) for row in body["alerts"]]
    assert stamps == starts, "桶起点必须与整点对齐"
    # 没有数据的小时必须补零，而不是被省略。
    assert body["alerts"][0] == {"t": starts[0].isoformat(timespec="seconds"),
                                 "created": 0, "acked": 0}
    assert body["due"][0]["count"] == 0
    # 已配置但窗口内没有样本的探针：整条零线，不是消失。
    configured = next(p for p in body["probes"] if p["name"] == "丙探针")
    assert all(row == {"t": row["t"], "up": 0, "total": 0} for row in configured["buckets"])


def test_series_counts_match_underlying_data(
    client: TestClient, agent_dir: Path, clean_state, monkeypatch: pytest.MonkeyPatch
):
    monkeypatch.setattr(agent_api, "PROBES", [("丙探针", "127.0.0.1", 1)])
    starts = _bucket_starts(HOURS)
    # 甲探针：最后一桶 3 行（2 通 1 断）；乙探针：倒数第三桶 1 行（通）。
    _insert_probe("甲探针", starts[-1] + timedelta(minutes=5), 1)
    _insert_probe("甲探针", starts[-1] + timedelta(minutes=6), 1)
    _insert_probe("甲探针", starts[-1] + timedelta(minutes=7), 0)
    _insert_probe("乙探针", starts[-3] + timedelta(minutes=1), 1)
    # 窗口外（更早）的行不得混进任何桶。
    _insert_probe("甲探针", starts[0] - timedelta(minutes=5), 1)

    # 告警 A：倒数第二桶产生、一直未确认 → 之后每个桶结束时刻都待升级。
    # 告警 B：倒数第五桶产生、倒数第四桶确认 → 确认后不再待升级（取当前确认状态）。
    _seed_alert(created=starts[-2] + timedelta(minutes=5))
    _seed_alert(created=starts[-5] + timedelta(minutes=5),
                acknowledged=starts[-4] + timedelta(minutes=5))

    body = client.get("/api/superbrain/status/series",
                      headers=_ext_headers(monkeypatch)).json()
    by_name = {probe["name"]: probe["buckets"] for probe in body["probes"]}

    assert by_name["甲探针"][-1]["up"] == 2
    assert by_name["甲探针"][-1]["total"] == 3
    assert by_name["甲探针"][-2] == {"t": starts[-2].isoformat(timespec="seconds"),
                                     "up": 0, "total": 0}
    assert by_name["甲探针"][0]["total"] == 0, "窗口外的探针行不得混进窗口"
    assert by_name["乙探针"][-3]["up"] == 1
    assert by_name["乙探针"][-3]["total"] == 1

    assert body["alerts"][-2]["created"] == 1
    assert body["alerts"][-5]["created"] == 1
    assert body["alerts"][-4]["acked"] == 1
    assert body["alerts"][-1]["created"] == 0
    assert body["alerts"][-1]["acked"] == 0

    # 待升级：告警 A 存在之后（桶结束 >= 其产生时刻）才算；告警 B 已确认，全程不算。
    assert body["due"][-3]["count"] == 0
    assert body["due"][-2]["count"] == 1
    assert body["due"][-1]["count"] == 1
    assert all(row["count"] == 0 for row in body["due"][:-2])


def test_series_order_is_stable_across_calls(
    client: TestClient, agent_dir: Path, clean_state, monkeypatch: pytest.MonkeyPatch
):
    monkeypatch.setattr(agent_api, "PROBES", [("丙探针", "127.0.0.1", 1)])
    starts = _bucket_starts(HOURS)
    _insert_probe("甲探针", starts[-1] + timedelta(minutes=5), 1)
    headers = _ext_headers(monkeypatch)
    first = client.get("/api/superbrain/status/series", headers=headers).json()
    second = client.get("/api/superbrain/status/series", headers=headers).json()
    assert [p["name"] for p in first["probes"]] == [p["name"] for p in second["probes"]]
    assert [row["t"] for row in first["alerts"]] == [row["t"] for row in second["alerts"]]
    assert first["probes"] == second["probes"]
    assert first["alerts"] == second["alerts"]
    assert first["due"] == second["due"]


# -- 只读快照 --------------------------------------------------------------------

def test_read_only_snapshots_are_reachable_by_extension_token(
    client: TestClient, agent_dir: Path, monkeypatch: pytest.MonkeyPatch
):
    headers = _ext_headers(monkeypatch)
    for path in ("/api/superbrain/defense/snapshot",
                 "/api/superbrain/evidence/snapshot",
                 "/api/superbrain/models/snapshot"):
        anonymous = client.get(path)
        assert anonymous.status_code == 401, f"{path} 无 token 必须 401"
        response = client.get(path, headers=headers)
        assert response.status_code == 200, f"{path}: {response.text}"
        body = response.json()
        assert body["connected"] is True
        _assert_no_secret_material(body)


def test_models_snapshot_is_not_shadowed_by_model_id_route(
    client: TestClient, agent_dir: Path, monkeypatch: pytest.MonkeyPatch
):
    """models_api 的 GET /{model_id} 会截走 /models/snapshot；控制台路由必须先匹配。"""
    headers = _ext_headers(monkeypatch)
    snapshot = client.get("/api/superbrain/models/snapshot", headers=headers)
    assert snapshot.status_code == 200, snapshot.text
    assert "models" in snapshot.json()
    # 对照：既有只读端点扩展 token 进不去（require_admin），所以才需要这张快照。
    denied = client.get("/api/superbrain/models", headers=headers)
    assert denied.status_code == 401, denied.text


def test_defense_snapshot_reports_disconnected_engine_honestly(
    client: TestClient, agent_dir: Path, monkeypatch: pytest.MonkeyPatch
):
    from fastapi import HTTPException

    def _boom():
        raise HTTPException(status_code=503, detail="defense engine not connected")

    monkeypatch.setattr(capabilities_api.defense_api, "get_engine", _boom)
    response = client.get("/api/superbrain/defense/snapshot",
                          headers=_ext_headers(monkeypatch))
    assert response.status_code == 200, response.text
    body = response.json()
    assert body["connected"] is False
    assert body["status"] is None and body["bans"] is None


# -- 反证（负控） ----------------------------------------------------------------

def test_negative_control_dropping_an_action_flips_coverage(
    client: TestClient, monkeypatch: pytest.MonkeyPatch
):
    """反证：把清单生成器打成「漏掉一个 action」→ 覆盖断言必须翻转。

    破坏点：``capabilities_api.action_specs`` 换成丢掉 ``revoke_tokens`` 的版本。
    期望翻转：正常路径（见 test_capabilities_actions_cover_contract_types）覆盖断言通过；
    破坏后同一响应里该断言必须抛 AssertionError——证明覆盖断言真的在读清单生成器，
    而不是端点里另写了一份。
    """
    original = capabilities_api.action_specs

    def _dropping():
        return tuple(spec for spec in original() if spec.type != "revoke_tokens")

    headers = _ext_headers(monkeypatch)
    healthy = client.get("/api/superbrain/capabilities", headers=headers).json()
    _assert_actions_cover_contract(healthy)

    monkeypatch.setattr(capabilities_api, "action_specs", _dropping)
    broken = client.get("/api/superbrain/capabilities", headers=headers).json()
    with pytest.raises(AssertionError):
        _assert_actions_cover_contract(broken)


def test_negative_control_without_zero_fill_flips_continuity(
    client: TestClient, agent_dir: Path, clean_state, monkeypatch: pytest.MonkeyPatch
):
    """反证：把桶补零打成「不补零」→ 连续性断言必须翻转。

    破坏点：``capabilities_api._continuous_series`` 换成「只输出有数据的桶」。
    期望翻转：正常路径（见 test_series_buckets_are_continuous_zero_filled_and_ordered）
    桶数 = hours；破坏后桶数变少、连续性断言必须抛 AssertionError——证明连续补零真的
    来自实现，而不是测试自己造的数据。
    """
    monkeypatch.setattr(agent_api, "PROBES", [("丙探针", "127.0.0.1", 1)])
    starts = _bucket_starts(HOURS)
    _insert_probe("甲探针", starts[-1] + timedelta(minutes=5), 1)
    real = capabilities_api._continuous_series

    def _sparse(bucket_starts, counts, fields):
        return [row for start in bucket_starts
                if capabilities_api._hour_key(start) in counts
                for row in real([start], counts, fields)]

    headers = _ext_headers(monkeypatch)
    healthy = client.get("/api/superbrain/status/series", headers=headers).json()
    _assert_series_continuous(healthy, hours=HOURS)

    monkeypatch.setattr(capabilities_api, "_continuous_series", _sparse)
    broken = client.get("/api/superbrain/status/series", headers=headers).json()
    assert len(broken["alerts"]) < HOURS
    with pytest.raises(AssertionError):
        _assert_series_continuous(broken, hours=HOURS)
