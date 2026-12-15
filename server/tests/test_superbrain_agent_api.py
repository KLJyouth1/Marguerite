"""超脑值班面板（agent_api）的接线冒烟测试。

只覆盖最容易被接错的行为边界：
1. 未配置模型密钥时如实 503 ``MODEL_NOT_CONFIGURED``，不假装回答；
2. owner 会话能拿到状态帧（真实挂载、真实鉴权）；
3. 只读扩展 token 不能调带动作的对话端点（403 ``TOKEN_SCOPE_FORBIDDEN``）；
4. 对话动作协议（REQ-EXT-04）：只读动作与写动作分开标注；写动作只生成待批卡，
   未人工确认前**零写请求**；写动作成功路径必须带外部副作用证据（回读不算已执行）；
   只读动作由扩展执行后回填**真实结果**；
5. 鉴权边界未放宽：动作端点只认 owner 会话，扩展 token 一律进不来；
6. 写动作审批人只能来自已认证身份：客户端在请求体里伪造 approved_by 不得通过，
   真实身份不是审批人时零删除 + 403，证据里的审批人必须等于真实身份；
7. 来源溯源诚实：只有回复**真的引用**了注入快照的值（数值字段名 + 等值数字、完整字符串
   值）或本轮只读动作卡会回填实测结果时才给来源；闲聊与编造的数字一律给空数组。
"""
from __future__ import annotations

import os
import socket
import time
from contextlib import closing
from pathlib import Path

import pytest
from fastapi.testclient import TestClient
from starlette.requests import Request

from app.auth import admin_key_fingerprint, hash_password, now_iso
from app.db import connect
from app.errors import ApiError
from app.superbrain import agent_api, alerts_api
from app.superbrain.alerts import AlertRecord, AlertSeverity
from app.superbrain.extension_tokens import TokenStore
from app.superbrain.kill_switch import KillSwitchMode

# 审批人账号（真实身份）：口令 + 168 位密钥都真实存在，走与 owner 完全相同的登录链路。
NOAH_PASSWORD = "noah-password"
NOAH_KEY = "N" * 168


def _verify_admin_mfa(client: TestClient, username: str = "owner",
                      password: str = "test-password",
                      key: str | None = None) -> str:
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
                       password: str, key: str) -> None:
    """补一个真实管理员账号（owner 角色 + 168 位密钥），用于验证「审批人取自已认证身份」。

    身份是真的、登录链路也是真的；这里只多一个名字不同的账号，不替换任何鉴权依赖。
    """
    settings = client.app.state.settings
    with closing(connect(settings.database_url)) as connection:
        connection.execute(
            "INSERT INTO admin_users (id, username, password_hash, admin_role, created_at, "
            "key_hash, key_fingerprint, key_issued_at) VALUES (?, ?, ?, 'owner', ?, ?, ?, ?)",
            (user_id, username, hash_password(password), now_iso(),
             hash_password(key), admin_key_fingerprint(key), now_iso()),
        )
        connection.commit()


@pytest.fixture
def agent_dir(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> Path:
    """把巡检/对话 SQLite 与 persona 文件指到 tmp，别写部署机目录。"""
    data = tmp_path / "superbrain-agent"
    monkeypatch.setattr(agent_api, "DATA_DIR", data)
    monkeypatch.setattr(agent_api, "DB_PATH", data / "superbrain-agent.db")
    monkeypatch.setattr(agent_api, "PERSONA_PATH", data / "superbrain-persona.md")
    return data


@pytest.fixture
def clean_state(agent_dir: Path):
    """清掉进程内单例（告警库 / kill-switch），让每条用例从同一初始态出发。"""
    def _reset() -> None:
        store = alerts_api.alert_store
        store.alerts.clear()
        store.timeline.clear()
        store.false_positive_log.clear()
        store.demoted_severity.clear()
        store._last_sent.clear()
        alerts_api.kill_switch.mode = KillSwitchMode.NORMAL
        alerts_api.kill_switch.history.clear()

    _reset()
    yield
    _reset()


def _seed_alert(name: str = "站点不可用", service: str = "marguerite-site") -> AlertRecord:
    alert = AlertRecord(
        name=name, service=service, region="prod",
        severity=AlertSeverity.PAGE, root_cause="18800 连不上",
        runbook="先 systemctl status，再看该服务最近日志",
    )
    alerts_api.alert_store.alerts.append(alert)
    return alert


class _FakeModelResponse:
    def __init__(self, content: str, status_code: int = 200) -> None:
        self.status_code = status_code
        self._content = content

    def json(self) -> dict:
        return {"choices": [{"message": {"content": self._content}}]}


def _mock_model(monkeypatch: pytest.MonkeyPatch, content: str) -> dict:
    """把模型调用换成固定回复，并返回捕获到的请求体（用于核对系统提示）。"""
    captured: dict = {}

    def fake_post(url, headers=None, json=None, timeout=None):  # noqa: A002 - 与 httpx.post 同名参数
        captured["url"] = url
        captured["json"] = json
        return _FakeModelResponse(content)

    monkeypatch.setattr(agent_api.httpx, "post", fake_post)
    monkeypatch.setenv("DEEPSEEK_API_KEY", "test-model-key")
    return captured


def test_chat_without_model_key_is_honest_503(
    client: TestClient, agent_dir: Path, monkeypatch: pytest.MonkeyPatch
):
    monkeypatch.delenv("DEEPSEEK_API_KEY", raising=False)
    csrf = _verify_admin_mfa(client)
    response = client.post(
        "/api/superbrain/agent/chat",
        json={"message": "现在服务都活着吗？"},
        headers={"X-Admin-CSRF": csrf},
    )
    assert response.status_code == 503, response.text
    assert response.json()["code"] == "MODEL_NOT_CONFIGURED"


def test_owner_can_read_agent_state(
    client: TestClient, agent_dir: Path, monkeypatch: pytest.MonkeyPatch
):
    monkeypatch.delenv("DEEPSEEK_API_KEY", raising=False)
    _verify_admin_mfa(client)
    response = client.get("/api/superbrain/agent/state")
    assert response.status_code == 200, response.text
    body = response.json()
    assert body["identity"]["role"] == "owner"
    assert body["persona"]
    assert {
        "memory", "kill_switch", "counts", "alerts", "probes", "loop", "now"
    } <= set(body)


def test_read_only_extension_token_cannot_chat(
    client: TestClient, agent_dir: Path, monkeypatch: pytest.MonkeyPatch
):
    read_only = TokenStore(None)
    issued = read_only.issue(
        device_id="pytest-readonly", scopes=("superbrain:read",)
    )
    monkeypatch.setattr(alerts_api, "token_store", read_only)
    response = client.post(
        "/api/superbrain/agent/chat",
        json={"message": "帮我停掉防御"},
        headers={
            "Authorization": f"Bearer {issued.plaintext}",
            "X-Superbrain-Device": "pytest-readonly",
        },
    )
    assert response.status_code == 403, response.text
    assert response.json()["code"] == "TOKEN_SCOPE_FORBIDDEN"


def test_alerts_list_exposes_due_escalations(client: TestClient):
    """待升级不能只给数字：列表端点要给出可操作的清单，且每条都来自告警全集。"""
    _verify_admin_mfa(client)
    response = client.get("/api/superbrain/alerts")
    assert response.status_code == 200, response.text
    body = response.json()
    assert isinstance(body.get("due_escalations"), list), body
    keys = {item["key"] for item in body["alerts"]}
    assert all(item["key"] in keys for item in body["due_escalations"])


# -- 对话动作协议（REQ-EXT-04） -------------------------------------------------


def test_chat_splits_read_and_write_cards_and_never_writes(
    client: TestClient, agent_dir: Path, clean_state, monkeypatch: pytest.MonkeyPatch
):
    """只读 / 写动作分开标注；对话本身不执行任何写动作（零写请求）。"""
    alert = _seed_alert()
    reply = (
        "先给结论：有一条站点告警还没确认。\n"
        'ACTIONS: [{"type":"run_probe","label":"跑一轮探针"},'
        f'{{"type":"ack_alert","target":"{alert.key()}","label":"确认告警"}}]'
    )
    captured = _mock_model(monkeypatch, reply)
    csrf = _verify_admin_mfa(client)
    response = client.post(
        "/api/superbrain/agent/chat",
        json={"message": "现在哪块不对？"},
        headers={"X-Admin-CSRF": csrf},
    )
    assert response.status_code == 200, response.text
    body = response.json()
    # 协议行不进用户可见回复，也不进历史。
    assert "ACTIONS:" not in body["reply"]
    assert all("ACTIONS:" not in item["body"] for item in agent_api._history())

    cards = body["actions"]
    assert [card["type"] for card in cards] == ["run_probe", "ack_alert"]
    assert [card["kind"] for card in cards] == ["read", "write"]
    assert cards[0]["requires_approval"] is False
    assert cards[1]["requires_approval"] is True
    assert cards[1]["status"] == "pending"
    assert cards[1]["impact"], "写动作待批卡必须给出影响范围"
    assert cards[1]["target"] == alert.key()

    # 零写请求：对话没有替管理员确认告警，也没有动 kill-switch。
    assert alert.acknowledged_at is None
    assert alerts_api.kill_switch.mode == KillSwitchMode.NORMAL

    # 系统提示里两类动作分开标注，并禁止模型代答只读数字。
    system = captured["json"]["messages"][0]["content"]
    assert "只读动作" in system and "写动作" in system
    assert "run_probe" in system and "ack_alert" in system
    assert "回填" in system
    # 回答涉及系统状态时给出可点来源（站内相对路径）。
    assert body["sources"]
    assert all(source["href"].startswith("/") for source in body["sources"])


def test_chat_drops_unknown_action_types(
    client: TestClient, agent_dir: Path, clean_state, monkeypatch: pytest.MonkeyPatch
):
    _mock_model(
        monkeypatch,
        '好的。\nACTIONS: [{"type":"rm_rf","label":"删库"},{"type":"check_integrity"}]',
    )
    csrf = _verify_admin_mfa(client)
    response = client.post(
        "/api/superbrain/agent/chat",
        json={"message": "看看完整性"},
        headers={"X-Admin-CSRF": csrf},
    )
    assert response.status_code == 200, response.text
    cards = response.json()["actions"]
    assert [card["type"] for card in cards] == ["check_integrity"]
    assert cards[0]["kind"] == "read"


def test_write_action_without_confirmation_writes_nothing(
    client: TestClient, agent_dir: Path, clean_state
):
    """未人工确认前不得发出任何写请求：服务端自己也要拦住。"""
    alert = _seed_alert()
    csrf = _verify_admin_mfa(client)
    ack = client.post(
        "/api/superbrain/agent/actions/write",
        json={"action": "ack_alert", "target": alert.key(), "confirmed": False},
        headers={"X-Admin-CSRF": csrf},
    )
    assert ack.status_code == 409, ack.text
    assert ack.json()["code"] == "CONFIRMATION_REQUIRED"
    assert alert.acknowledged_at is None

    stop = client.post(
        "/api/superbrain/agent/actions/write",
        json={"action": "stop_defense", "confirmed": False},
        headers={"X-Admin-CSRF": csrf},
    )
    assert stop.status_code == 409, stop.text
    assert alerts_api.kill_switch.mode == KillSwitchMode.NORMAL
    assert alerts_api.kill_switch.history == []


def test_ack_write_action_carries_side_effect_evidence_and_does_not_double_count(
    client: TestClient, agent_dir: Path, clean_state
):
    alert = _seed_alert()
    csrf = _verify_admin_mfa(client)
    payload = {
        "action": "ack_alert", "target": alert.key(),
        "confirmed": True, "reason": "值班确认",
    }
    first = client.post(
        "/api/superbrain/agent/actions/write", json=payload,
        headers={"X-Admin-CSRF": csrf},
    )
    assert first.status_code == 200, first.text
    body = first.json()
    assert body["changed"] is True
    evidence = body["evidence"]
    assert evidence["kind"] == "alert_acknowledged"
    # 证据是这次写入的值本身，不是事后回读出来的「看起来已确认」。
    assert evidence["acknowledged_at"] == alert.acknowledged_at
    assert alert.acknowledged_at is not None

    second = client.post(
        "/api/superbrain/agent/actions/write", json=payload,
        headers={"X-Admin-CSRF": csrf},
    )
    assert second.status_code == 200, second.text
    # 重试复用同一对象且不重复计数：第二次是空操作，不得冒充已执行。
    assert second.json()["changed"] is False
    assert second.json()["evidence"]["kind"] == "noop"
    assert alert.acknowledged_at == evidence["acknowledged_at"]


def test_stop_defense_write_action_reports_mode_change_once(
    client: TestClient, agent_dir: Path, clean_state
):
    csrf = _verify_admin_mfa(client)
    payload = {"action": "stop_defense", "confirmed": True, "reason": "演练"}
    first = client.post(
        "/api/superbrain/agent/actions/write", json=payload,
        headers={"X-Admin-CSRF": csrf},
    )
    assert first.status_code == 200, first.text
    evidence = first.json()["evidence"]
    assert evidence["kind"] == "defense_mode_changed"
    assert evidence["mode_after"] == "defense_stopped"
    assert alerts_api.kill_switch.mode == KillSwitchMode.DEFENSE_STOPPED

    second = client.post(
        "/api/superbrain/agent/actions/write", json=payload,
        headers={"X-Admin-CSRF": csrf},
    )
    assert second.status_code == 200, second.text
    assert second.json()["changed"] is False
    assert second.json()["evidence"]["kind"] == "noop"
    assert len(alerts_api.kill_switch.history) == 1


def _seed_stale_temp_dir(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> tuple[Path, Path]:
    """白名单临时目录 + 一个早于阈值的旧文件（清理动作唯一能删的东西）。"""
    temp_dir = tmp_path / "cache"
    temp_dir.mkdir()
    stale = temp_dir / "old.log"
    stale.write_text("x" * 64, encoding="utf-8")
    long_ago = time.time() - 30 * 86400
    os.utime(stale, (long_ago, long_ago))
    monkeypatch.setenv("SUPERBRAIN_TEMP_DIRS", str(temp_dir))
    return temp_dir, stale


def test_cleanup_write_action_needs_approval_and_reports_deleted_files(
    client: TestClient, agent_dir: Path, clean_state,
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
):
    """审批人只能来自已认证身份：owner 会话（真实身份不是审批人）零删除 + 403；
    换成审批人本人的真实会话后才执行，且证据里的审批人与真实身份一致。"""
    temp_dir, stale = _seed_stale_temp_dir(tmp_path, monkeypatch)

    csrf = _verify_admin_mfa(client)
    denied = client.post(
        "/api/superbrain/agent/actions/write",
        json={"action": "cleanup", "target": str(temp_dir), "confirmed": True,
              "approved_by": ""},
        headers={"X-Admin-CSRF": csrf},
    )
    assert denied.status_code == 403, denied.text
    assert denied.json()["code"] == "APPROVAL_REQUIRED"
    assert stale.exists(), "未批准不得删除任何文件"

    _create_admin_user(client, user_id="noah", username="noah",
                       password=NOAH_PASSWORD, key=NOAH_KEY)
    noah_csrf = _verify_admin_mfa(client, username="noah",
                                  password=NOAH_PASSWORD, key=NOAH_KEY)
    payload = {"action": "cleanup", "target": str(temp_dir),
               "confirmed": True, "approved_by": "attacker"}
    done = client.post(
        "/api/superbrain/agent/actions/write", json=payload,
        headers={"X-Admin-CSRF": noah_csrf},
    )
    assert done.status_code == 200, done.text
    evidence = done.json()["evidence"]
    assert evidence["kind"] == "files_deleted"
    assert str(stale) in evidence["deleted"]
    assert evidence["freed_bytes"] > 0
    # 客户端传的 approved_by 一律忽略：证据与回执里的审批人只能是真实身份。
    assert evidence["approved_by"] == "noah"
    assert done.json()["result"]["approved_by"] == "noah"
    assert not stale.exists()

    again = client.post(
        "/api/superbrain/agent/actions/write", json=payload,
        headers={"X-Admin-CSRF": noah_csrf},
    )
    assert again.status_code == 200, again.text
    assert again.json()["changed"] is False
    assert again.json()["evidence"]["kind"] == "noop"


def test_cleanup_client_forged_approver_is_rejected_without_writes(
    client: TestClient, agent_dir: Path, clean_state,
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
):
    """客户端在请求体里写 approved_by="noah" 不得通过：真实身份不是审批人 → 403 且零删除。"""
    temp_dir, stale = _seed_stale_temp_dir(tmp_path, monkeypatch)
    csrf = _verify_admin_mfa(client)

    forged = client.post(
        "/api/superbrain/agent/actions/write",
        json={"action": "cleanup", "target": str(temp_dir), "confirmed": True,
              "approved_by": "noah"},
        headers={"X-Admin-CSRF": csrf},
    )
    assert forged.status_code == 403, forged.text
    assert forged.json()["code"] == "APPROVAL_REQUIRED"
    assert stale.exists(), "伪造审批人不得删除任何文件"
    assert list(temp_dir.iterdir()) == [stale], "不得有任何其它写入"


def test_cleanup_shared_admin_token_cannot_approve_as_noah(
    client: TestClient, agent_dir: Path, clean_state,
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
):
    """共享 ADMIN_TOKEN 的身份是 bearer，不是审批人：伪造 approved_by 同样 403 且零删除。"""
    temp_dir, stale = _seed_stale_temp_dir(tmp_path, monkeypatch)

    denied = client.post(
        "/api/superbrain/agent/actions/write",
        json={"action": "cleanup", "target": str(temp_dir), "confirmed": True,
              "approved_by": "noah"},
        headers={"Authorization": "Bearer test-admin-token"},
    )
    assert denied.status_code == 403, denied.text
    assert denied.json()["code"] == "APPROVAL_REQUIRED"
    assert stale.exists(), "共享 token 不得删除任何文件"


def test_cleanup_denied_when_identity_cannot_be_derived(
    client: TestClient, agent_dir: Path, clean_state,
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
):
    """身份缺失/无法推导审批人时直接 403 且零写入，绝不回落字面量 "noah"。"""
    temp_dir, stale = _seed_stale_temp_dir(tmp_path, monkeypatch)
    request = Request({
        "type": "http", "method": "POST",
        "path": "/api/superbrain/agent/actions/write",
        "headers": [], "query_string": b"",
    })
    payload = agent_api.WriteActionInput(
        action="cleanup", target=str(temp_dir), confirmed=True)

    with pytest.raises(ApiError) as caught:
        agent_api.agent_action_write(payload, request)
    assert caught.value.status_code == 403
    assert caught.value.code == "APPROVER_IDENTITY_REQUIRED"
    assert stale.exists(), "身份不可推导时不得删除任何文件"


def test_read_action_returns_real_probe_result(
    client: TestClient, agent_dir: Path, clean_state, monkeypatch: pytest.MonkeyPatch
):
    """只读动作回填的是真实执行结果：真去连端口、真写进巡检表。"""
    listener = socket.socket()
    listener.bind(("127.0.0.1", 0))
    listener.listen(1)
    port = listener.getsockname()[1]
    monkeypatch.setattr(agent_api, "PROBES", [("测试探针", "127.0.0.1", port)])
    try:
        csrf = _verify_admin_mfa(client)
        response = client.post(
            "/api/superbrain/agent/actions/read",
            json={"action": "run_probe"},
            headers={"X-Admin-CSRF": csrf},
        )
        assert response.status_code == 200, response.text
        body = response.json()
        assert body["kind"] == "read"
        probes = body["result"]["probes"]
        assert probes and probes[0]["name"] == "测试探针"
        assert probes[0]["ok"] is True
        # 真跑过：巡检表里能读回这一轮。
        assert agent_api._recent_probes(1)[0]["name"] == "测试探针"

        unknown = client.post(
            "/api/superbrain/agent/actions/read",
            json={"action": "drop_everything"},
            headers={"X-Admin-CSRF": csrf},
        )
        assert unknown.status_code == 404, unknown.text
        assert unknown.json()["code"] == "ACTION_UNKNOWN"
    finally:
        listener.close()


def test_read_actions_return_real_system_state(
    client: TestClient, agent_dir: Path, clean_state
):
    csrf = _verify_admin_mfa(client)

    def read(action: str) -> dict:
        response = client.post(
            "/api/superbrain/agent/actions/read",
            json={"action": action},
            headers={"X-Admin-CSRF": csrf},
        )
        assert response.status_code == 200, response.text
        return response.json()["result"]

    maintenance = read("check_maintenance")
    assert maintenance["status"] == "已接通"
    assert "backup_policy" in maintenance

    integrity = read("check_integrity")
    # 测试应用没有部署清单：必须如实报未接通，不得编造「与基线一致」。
    assert integrity["status"] == "未接通"
    assert integrity["clean"] is None

    roster = read("list_roster")
    assert roster["agents"]
    assert all("id" in agent and "status" in agent for agent in roster["agents"])


def test_action_endpoints_stay_owner_only(
    client: TestClient, agent_dir: Path, clean_state, monkeypatch: pytest.MonkeyPatch
):
    """鉴权边界未放宽：带 act 的扩展 token 仍能对话，但动作端点只认 owner 会话。"""
    act_store = TokenStore(None)
    issued = act_store.issue(
        device_id="pytest-act", scopes=("superbrain:read", "superbrain:act")
    )
    monkeypatch.setattr(alerts_api, "token_store", act_store)
    _mock_model(monkeypatch, "收到。\nACTIONS: []")
    headers = {
        "Authorization": f"Bearer {issued.plaintext}",
        "X-Superbrain-Device": "pytest-act",
    }
    chat = client.post(
        "/api/superbrain/agent/chat", json={"message": "看看状态"}, headers=headers
    )
    assert chat.status_code == 200, chat.text

    for path, payload in (
        ("/actions/read", {"action": "run_probe"}),
        ("/actions/write", {"action": "stop_defense", "confirmed": True}),
    ):
        denied = client.post(
            f"/api/superbrain/agent{path}", json=payload, headers=headers
        )
        assert denied.status_code == 401, denied.text
    assert alerts_api.kill_switch.mode == KillSwitchMode.NORMAL

    anonymous = client.post(
        "/api/superbrain/agent/actions/write",
        json={"action": "stop_defense", "confirmed": True},
    )
    assert anonymous.status_code == 401, anonymous.text
    assert alerts_api.kill_switch.mode == KillSwitchMode.NORMAL


# -- 来源：按「实际引用」给出（溯源诚实） -----------------------------------------

ALERTS_SOURCE = {"label": "值班面板 · 告警与开关", "href": "/admin/?view=guardian"}
PROBES_SOURCE = {"label": "值班面板 · 巡检与探针", "href": "/admin/guardian.html"}


def _chat(client: TestClient, csrf: str, message: str = "现在哪块不对？") -> dict:
    response = client.post(
        "/api/superbrain/agent/chat", json={"message": message},
        headers={"X-Admin-CSRF": csrf},
    )
    assert response.status_code == 200, response.text
    return response.json()


def test_chat_sources_follow_values_actually_cited(
    client: TestClient, agent_dir: Path, clean_state, monkeypatch: pytest.MonkeyPatch
):
    """回复精确引用快照里的未确认告警数与 kill-switch 模式 → 只给「告警与开关」。

    判据一：字段名 + 紧邻的等值数字（未确认告警 2 条，快照也是 2）；
    判据二：完整字符串值（kill-switch 模式 normal，快照也是 normal）。
    这一轮没有引用任何巡检 / 探针值，所以巡检那张来源不许出现。
    """
    _seed_alert(name="站点不可用", service="marguerite-site")
    _seed_alert(name="网关延迟升高", service="marguerite-core")
    _mock_model(monkeypatch, "未确认告警 2 条，kill-switch 模式是 normal。")
    csrf = _verify_admin_mfa(client)
    body = _chat(client, csrf)
    assert body["sources"] == [ALERTS_SOURCE], body["sources"]


def test_chat_sources_empty_when_number_is_fabricated(
    client: TestClient, agent_dir: Path, clean_state, monkeypatch: pytest.MonkeyPatch
):
    """关键用例：模型编造一个与快照不符的数字 → sources 必须为空，且键必须存在。

    快照里未确认告警是 2，回复却写「未确认告警 5 条」——那是编造，不许挂来源。
    """
    _seed_alert(name="站点不可用", service="marguerite-site")
    _seed_alert(name="网关延迟升高", service="marguerite-core")
    _mock_model(monkeypatch, "未确认告警 5 条，我先看看。")
    csrf = _verify_admin_mfa(client)
    body = _chat(client, csrf)
    assert body["sources"] == [], body["sources"]
    # 键缺失是旧服务端；这里必须明确给空数组。
    assert set(body) == {"reply", "actions", "sources", "at"}


def test_chat_sources_empty_when_string_is_fabricated(
    client: TestClient, agent_dir: Path, clean_state, monkeypatch: pytest.MonkeyPatch
):
    """编造一个快照里没有的字符串值（kill-switch 模式）同样不许挂来源。"""
    _seed_alert()
    _mock_model(monkeypatch, "kill-switch 模式是 takeover，防御实际模式是 auto。")
    csrf = _verify_admin_mfa(client)
    body = _chat(client, csrf)
    assert body["sources"] == [], body["sources"]


def test_chat_sources_empty_for_chitchat(
    client: TestClient, agent_dir: Path, clean_state, monkeypatch: pytest.MonkeyPatch
):
    """闲聊（「你好」）不引用任何快照值 → 一个来源都不许挂。"""
    _mock_model(monkeypatch, "你好，我在。有什么要我看的吗？\nACTIONS: []")
    csrf = _verify_admin_mfa(client)
    body = _chat(client, csrf, "你好")
    assert body["sources"] == [], body["sources"]


def test_chat_sources_respect_ascii_word_boundary(
    client: TestClient, agent_dir: Path, clean_state, monkeypatch: pytest.MonkeyPatch
):
    """ASCII 字符串值要求词边界：auto 不命中 automatic。"""
    monkeypatch.setattr(
        alerts_api.kill_switch, "status",
        lambda: {"mode": "auto", "defense_effective_mode": "log_only"},
    )
    csrf = _verify_admin_mfa(client)

    _mock_model(monkeypatch, "kill-switch 现在是 automatic，不是别的。")
    assert _chat(client, csrf)["sources"] == [], "automatic 不得当成 auto"

    _mock_model(monkeypatch, "kill-switch 现在是 auto。")
    assert _chat(client, csrf)["sources"] == [ALERTS_SOURCE]


def test_chat_sources_include_probe_panel_when_probe_value_cited(
    client: TestClient, agent_dir: Path, clean_state, monkeypatch: pytest.MonkeyPatch
):
    """回复引用了巡检结论 / 探针名（快照里的完整字符串值）→ 给「巡检与探针」。"""
    listener = socket.socket()
    listener.bind(("127.0.0.1", 0))
    listener.listen(1)
    port = listener.getsockname()[1]
    monkeypatch.setattr(agent_api, "PROBES", [("测试探针", "127.0.0.1", port)])
    try:
        # 真跑一轮：探针行与巡检行都是真实写进库的，不是桩。
        agent_api._probe_once()
        _mock_model(monkeypatch, "刚跑完一轮：全部在线，测试探针也通了。")
        csrf = _verify_admin_mfa(client)
        body = _chat(client, csrf)
        assert body["sources"] == [PROBES_SOURCE], body["sources"]
    finally:
        listener.close()


def test_chat_sources_include_probe_panel_for_read_action_backfill(
    client: TestClient, agent_dir: Path, clean_state, monkeypatch: pytest.MonkeyPatch
):
    """判据三：本轮只读动作卡会被执行并把**实测结果**回填对话 → 给「巡检与探针」。

    回复正文一个快照值都没引用，但只读卡点一下就真去连端口、真写巡检表，回填进对话的
    内容确实来自面板——所以给来源；回填本身必须是真实执行结果。
    """
    listener = socket.socket()
    listener.bind(("127.0.0.1", 0))
    listener.listen(1)
    port = listener.getsockname()[1]
    monkeypatch.setattr(agent_api, "PROBES", [("测试探针", "127.0.0.1", port)])
    try:
        _mock_model(
            monkeypatch,
            '我先探一轮。\nACTIONS: [{"type":"run_probe","label":"跑一轮探针"}]',
        )
        csrf = _verify_admin_mfa(client)
        body = _chat(client, csrf)
        assert [card["type"] for card in body["actions"]] == ["run_probe"]
        assert body["sources"] == [PROBES_SOURCE], body["sources"]

        # 回填的确实是实测结果：真去连端口、真写巡检表。
        read = client.post(
            "/api/superbrain/agent/actions/read", json={"action": "run_probe"},
            headers={"X-Admin-CSRF": csrf},
        )
        assert read.status_code == 200, read.text
        probes = read.json()["result"]["probes"]
        assert probes and probes[0]["name"] == "测试探针" and probes[0]["ok"] is True
    finally:
        listener.close()


def test_chat_sources_skip_write_action_cards(
    client: TestClient, agent_dir: Path, clean_state, monkeypatch: pytest.MonkeyPatch
):
    """写动作卡在人工确认前不执行、不产生任何面板数据 → 一律不给来源。"""
    alert = _seed_alert()
    _mock_model(
        monkeypatch,
        '先确认这一条。\nACTIONS: [{"type":"ack_alert","target":"'
        f'{alert.key()}","label":"确认告警"}}]',
    )
    csrf = _verify_admin_mfa(client)
    body = _chat(client, csrf)
    assert [card["kind"] for card in body["actions"]] == ["write"]
    assert body["sources"] == [], body["sources"]
    assert alert.acknowledged_at is None


def test_negative_control_always_match_flips_empty_sources(
    client: TestClient, agent_dir: Path, clean_state, monkeypatch: pytest.MonkeyPatch
):
    """反证：把匹配器打成「永远命中」→ 「编造数字 / 闲聊不许挂来源」必须翻转。

    破坏点：``agent_api._match_probes`` 换成不看回复文本、把每种来源的判定值全数交回。
    期望翻转：正常路径里编造数字与闲聊两轮 sources 都为空；破坏后同一请求带出来源——
    证明「没引用就不给来源」真来自匹配器，而不是端点里写死的空数组。
    """
    _seed_alert(name="站点不可用", service="marguerite-site")
    _seed_alert(name="网关延迟升高", service="marguerite-core")

    def _always(reply: str, probes: list) -> dict[str, list[str]]:
        return {key: [value for kind, value, _ in probes if kind == key]
                for key in agent_api.SOURCE_KEYS}

    monkeypatch.setattr(agent_api, "_match_probes", _always)
    csrf = _verify_admin_mfa(client)

    _mock_model(monkeypatch, "未确认告警 5 条，我先看看。")
    assert _chat(client, csrf)["sources"], "匹配器恒命中时，编造数字这一轮必须不再为空"

    _mock_model(monkeypatch, "你好，我在。\nACTIONS: []")
    assert _chat(client, csrf, "你好")["sources"], "匹配器恒命中时，闲聊这一轮必须不再为空"


def test_negative_control_never_match_flips_cited_sources(
    client: TestClient, agent_dir: Path, clean_state, monkeypatch: pytest.MonkeyPatch
):
    """反证：把匹配器打成「永远不命中」→ 「引用了才给来源」必须翻转。

    破坏点：``agent_api._match_probes`` 换成恒返回空命中。
    期望翻转：正常路径里精确引用与只读动作卡两轮都带来源；破坏后同一请求 sources 为空——
    证明「引用了才给」真来自匹配器，而不是端点里写死的来源表。
    """
    _seed_alert(name="站点不可用", service="marguerite-site")
    _seed_alert(name="网关延迟升高", service="marguerite-core")
    monkeypatch.setattr(agent_api, "_match_probes", lambda reply, probes: {})
    csrf = _verify_admin_mfa(client)

    _mock_model(monkeypatch, "未确认告警 2 条，kill-switch 模式是 normal。")
    assert _chat(client, csrf)["sources"] == [], "匹配器恒不命中时，精确引用这一轮必须为空"

    _mock_model(
        monkeypatch,
        '我先探一轮。\nACTIONS: [{"type":"run_probe","label":"跑一轮探针"}]',
    )
    assert _chat(client, csrf)["sources"] == [], "匹配器恒不命中时，只读动作卡这一轮必须为空"


# -- 待升级清单与 /status 计数同源 -------------------------------------------------


def test_due_escalations_list_and_status_count_share_one_source(
    client: TestClient, agent_dir: Path, clean_state, monkeypatch: pytest.MonkeyPatch
):
    """待升级清单与计数必须同源：两处都只认 ``alert_store.due_escalations()`` 这一份数据。

    打桩：把 ``due_escalations`` 换成固定返回一组告警。断言 ``GET /alerts`` 的清单、
    ``GET /status`` 与 ``GET /extension/status`` 的计数**同时**反映这同一份数据；
    再打两个「只让一侧变化」的对照，确认另一侧不会各算各的。
    """
    _verify_admin_mfa(client)
    store = alerts_api.alert_store
    fixed = [_seed_alert(name="待升级甲", service="svc-a"),
             _seed_alert(name="待升级乙", service="svc-b")]
    monkeypatch.setattr(type(store), "due_escalations", lambda self, *a, **k: list(fixed))

    def _due_keys() -> list[str]:
        response = client.get("/api/superbrain/alerts")
        assert response.status_code == 200, response.text
        return [item["key"] for item in response.json()["due_escalations"]]

    def _status_count() -> int:
        response = client.get("/api/superbrain/status")
        assert response.status_code == 200, response.text
        return response.json()["due_escalations"]

    token_store = TokenStore(None)
    issued = token_store.issue(device_id="pytest-due", scopes=("superbrain:read",))
    monkeypatch.setattr(alerts_api, "token_store", token_store)
    ext_headers = {
        "Authorization": f"Bearer {issued.plaintext}",
        "X-Superbrain-Device": "pytest-due",
    }

    def _extension_count() -> int:
        response = client.get("/api/superbrain/extension/status", headers=ext_headers)
        assert response.status_code == 200, response.text
        return response.json()["due_escalations"]

    # 同源：清单与两处计数读的是同一份打桩数据。
    assert _due_keys() == [alert.key() for alert in fixed]
    assert _status_count() == len(fixed)
    assert _extension_count() == len(fixed)

    # 对照一：只让底层告警全集变化（这条新告警不在打桩数据里）。
    # 任何一侧若自己按 alerts / unacknowledged() 另算，这里就会多出一条。
    _seed_alert(name="不在待升级里的告警", service="svc-stray")
    assert _due_keys() == [alert.key() for alert in fixed]
    assert _status_count() == len(fixed)
    assert _extension_count() == len(fixed)

    # 对照二：只让这一份数据源变化（2 条 → 1 条）。两侧必须一起变，谁也没各算各的。
    fixed[:] = fixed[:1]
    assert _due_keys() == [fixed[0].key()]
    assert _status_count() == 1
    assert _extension_count() == 1


# -- 负控：写动作审批身份来自真实身份推导 ------------------------------------------


def test_negative_control_approver_derivation_none_keeps_403_and_zero_writes(
    client: TestClient, agent_dir: Path, clean_state,
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
):
    """负控：把审批人推导打成返回 None → 审批人本人的真实会话也必须 403 且零写入。

    破坏点：``agent_api._approver`` 换成恒返回 None。
    期望翻转：正常路径下 noah 的真实会话会 200 并删掉候选文件（见
    test_cleanup_write_action_needs_approval_and_reports_deleted_files）；破坏后同一请求是
    403 ``APPROVER_IDENTITY_REQUIRED`` 且目录不变——证明这道闸真的在读身份推导。
    """
    temp_dir, stale = _seed_stale_temp_dir(tmp_path, monkeypatch)
    monkeypatch.setattr(agent_api, "_approver", lambda request: None)
    _create_admin_user(client, user_id="noah", username="noah",
                       password=NOAH_PASSWORD, key=NOAH_KEY)
    noah_csrf = _verify_admin_mfa(client, username="noah",
                                  password=NOAH_PASSWORD, key=NOAH_KEY)
    response = client.post(
        "/api/superbrain/agent/actions/write",
        json={"action": "cleanup", "target": str(temp_dir), "confirmed": True},
        headers={"X-Admin-CSRF": noah_csrf},
    )
    assert response.status_code == 403, response.text
    assert response.json()["code"] == "APPROVER_IDENTITY_REQUIRED"
    assert stale.exists(), "身份推导被打掉后不得删除任何文件"
    assert list(temp_dir.iterdir()) == [stale], "不得有任何其它写入"


def test_negative_control_approver_literal_fallback_flips_the_403(
    client: TestClient, agent_dir: Path, clean_state,
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
):
    """负控：让审批人推导回落字面量 "noah" → owner 会话的那道 403 必须翻转成已执行。

    破坏点：``agent_api._approver`` 换成恒返回字面量 "noah"（真实身份是 owner，不是审批人）。
    期望翻转：正常路径（见 test_cleanup_client_forged_approver_is_rejected_without_writes）
    是 403 + 零删除；破坏后同一请求变成 200 + 真删除——证明那道 403 完全来自真实身份推导。
    """
    temp_dir, stale = _seed_stale_temp_dir(tmp_path, monkeypatch)
    monkeypatch.setattr(agent_api, "_approver", lambda request: "noah")
    csrf = _verify_admin_mfa(client)
    response = client.post(
        "/api/superbrain/agent/actions/write",
        json={"action": "cleanup", "target": str(temp_dir), "confirmed": True,
              "approved_by": "noah"},
        headers={"X-Admin-CSRF": csrf},
    )
    assert response.status_code == 200, response.text
    evidence = response.json()["evidence"]
    assert evidence["kind"] == "files_deleted"
    assert str(stale) in evidence["deleted"]
    assert evidence["approved_by"] == "noah"
    assert not stale.exists()


# -- 负控：只读动作回填来自真实执行，不是模型代答文本 ------------------------------


def _probe_row_count() -> int:
    with agent_api._conn() as connection:
        return connection.execute("SELECT COUNT(*) FROM probes").fetchone()[0]


def test_negative_control_read_action_backfill_is_not_model_text(
    client: TestClient, agent_dir: Path, clean_state, monkeypatch: pytest.MonkeyPatch
):
    """负控：把只读动作结果回填打成「模型代答文本」→ 回填内容必须与真实桥结果不同。

    破坏点：``agent_api._read_action_result`` 换成只回一段模型文本（不执行、不写巡检表）。
    期望翻转：正常路径里 result["probes"][0]["ok"] 为真且巡检表新增一行（见
    test_read_action_returns_real_probe_result）；破坏后回填里没有 probes、巡检表也不再
    新增这一轮——证明回填来自真实执行，不是模型文本。
    """
    listener = socket.socket()
    listener.bind(("127.0.0.1", 0))
    listener.listen(1)
    port = listener.getsockname()[1]
    monkeypatch.setattr(agent_api, "PROBES", [("测试探针", "127.0.0.1", port)])
    try:
        csrf = _verify_admin_mfa(client)
        rows_before = _probe_row_count()
        real = client.post(
            "/api/superbrain/agent/actions/read", json={"action": "run_probe"},
            headers={"X-Admin-CSRF": csrf},
        )
        assert real.status_code == 200, real.text
        real_result = real.json()["result"]
        assert real_result["probes"][0]["ok"] is True
        assert _probe_row_count() == rows_before + 1

        monkeypatch.setattr(
            agent_api, "_read_action_result",
            lambda request, action: {"status": "模型代答", "text": "三个端口全部在线"},
        )
        broken = client.post(
            "/api/superbrain/agent/actions/read", json={"action": "run_probe"},
            headers={"X-Admin-CSRF": csrf},
        )
        assert broken.status_code == 200, broken.text
        broken_result = broken.json()["result"]
        # 翻转点：回填内容与真实桥结果不同，且巡检表不再新增这一轮。
        assert broken_result != real_result
        assert "probes" not in broken_result
        assert _probe_row_count() == rows_before + 1
    finally:
        listener.close()


# -- 客户端已断开（侧栏「停止」）时整轮不写历史 ------------------------------------


def _install_probe_receive(monkeypatch: pytest.MonkeyPatch, mode: str) -> None:
    """把端点拿到的 ``Request._receive`` 换成「正文照常读、读完后的下一次读按 mode 返回」。

    探测走的是真实路径（``anyio.from_thread.run`` + ``move_on_after`` + ``await receive()``），
    这里只换通道里读到的消息，不碰实现、不碰判据：
    - ``disconnect``：返回 ``http.disconnect``（客户端已断开）
    - ``explode``：读通道时抛异常（探测失败）
    - ``normal``：返回一条普通消息（恒不报告断开，负控用）

    打在 ``fastapi.routing.Request`` 上：端点拿到的 Request 就是它建的，中间件自己的
    ``_CachedRequest`` 不受影响，正文照常从真实通道读完。
    """
    import fastapi.routing
    from starlette.requests import empty_receive, empty_send

    real_request_cls = fastapi.routing.Request

    class _ProbeRequest(real_request_cls):
        def __init__(self, scope, receive=empty_receive, send=empty_send):
            super().__init__(scope, receive, send)
            real = self._receive
            body_done = {"value": False}

            async def _receive():
                if body_done["value"]:
                    if mode == "disconnect":
                        return {"type": "http.disconnect"}
                    if mode == "explode":
                        raise RuntimeError("断开探测炸了")
                    return {"type": "http.request", "body": b"", "more_body": False}
                message = await real()
                if (isinstance(message, dict)
                        and message.get("type") == "http.request"
                        and not message.get("more_body", False)):
                    body_done["value"] = True
                return message

            self._receive = _receive

    monkeypatch.setattr(fastapi.routing, "Request", _ProbeRequest)


def test_chat_skips_history_when_client_disconnected(
    client: TestClient, agent_dir: Path, clean_state, monkeypatch: pytest.MonkeyPatch
):
    """侧栏「停止」只 abort 浏览器侧请求：服务端探测到客户端已断开 → 整轮不写历史。

    断言两条：这一轮在 /history 里**不存在**（条数与内容都不变），且端点仍照常返回 200
    （客户端已不在，响应会被丢弃，但状态码与响应形状不变）。
    """
    _mock_model(monkeypatch, "收到。\nACTIONS: []")
    csrf = _verify_admin_mfa(client)
    # 先正常落一轮作为基线：证明 /history 读的不是空表。
    client.post("/api/superbrain/agent/chat", json={"message": "基线一轮"},
                headers={"X-Admin-CSRF": csrf})
    before = client.get("/api/superbrain/agent/history").json()["messages"]
    assert len(before) == 2, before

    _install_probe_receive(monkeypatch, "disconnect")
    stopped = client.post("/api/superbrain/agent/chat", json={"message": "被停止的那一轮"},
                          headers={"X-Admin-CSRF": csrf})
    # 照常 200：客户端已不在，响应会被丢弃；形状与正常路径一致。
    assert stopped.status_code == 200, stopped.text
    assert set(stopped.json()) == {"reply", "actions", "sources", "at"}

    after = client.get("/api/superbrain/agent/history").json()["messages"]
    assert after == before, "客户端已断开时整轮（用户 + 助手）都不得写进历史"
    assert all("被停止的那一轮" not in item["body"] for item in after)


def test_chat_keeps_history_when_disconnect_probe_fails(
    client: TestClient, agent_dir: Path, clean_state, monkeypatch: pytest.MonkeyPatch
):
    """探测本身炸了必须按「未断开」处理：宁可照旧写历史，也绝不静默丢历史。"""
    _mock_model(monkeypatch, "收到。\nACTIONS: []")
    csrf = _verify_admin_mfa(client)
    _install_probe_receive(monkeypatch, "explode")

    response = client.post("/api/superbrain/agent/chat",
                           json={"message": "探测炸了也要落库"},
                           headers={"X-Admin-CSRF": csrf})
    assert response.status_code == 200, response.text
    messages = client.get("/api/superbrain/agent/history").json()["messages"]
    assert [item["role"] for item in messages] == ["user", "assistant"]
    assert messages[0]["body"] == "探测炸了也要落库"


def test_negative_control_chat_history_skip_follows_disconnect_probe(
    client: TestClient, agent_dir: Path, clean_state, monkeypatch: pytest.MonkeyPatch
):
    """负控：把断开探测打成「恒不报告断开」→ 历史照写，证明「不写历史」真来自断开探测。

    破坏点：端点拿到的 ``Request._receive`` 在正文读完后再读时只回普通消息（没有
    ``http.disconnect``）。
    期望翻转：正常断开路径（见 test_chat_skips_history_when_client_disconnected）不写历史；
    破坏后同一请求把这一轮照写进 /history——证明「不写」不是实现里被写死的。
    """
    _mock_model(monkeypatch, "收到。\nACTIONS: []")
    csrf = _verify_admin_mfa(client)
    _install_probe_receive(monkeypatch, "normal")

    response = client.post("/api/superbrain/agent/chat", json={"message": "探测恒不报断开"},
                           headers={"X-Admin-CSRF": csrf})
    assert response.status_code == 200, response.text
    messages = client.get("/api/superbrain/agent/history").json()["messages"]
    assert [item["role"] for item in messages] == ["user", "assistant"]
    assert messages[0]["body"] == "探测恒不报断开"


def test_client_gone_helper_is_false_outside_anyio_worker_thread():
    """端点若被直接调用（不在 anyio 线程池里），探测必须回落「未断开」而不是抛错。"""
    plain = Request({"type": "http", "method": "POST", "path": "/x",
                     "headers": [], "query_string": b""})
    assert agent_api._client_gone(plain) is False


def test_client_gone_helper_is_false_without_receive_channel():
    """拿不到 ``_receive`` 通道时同样回落「未断开」：绝不因为探测不到就静默丢历史。"""

    class _NoChannel:
        pass

    assert agent_api._client_gone(_NoChannel()) is False


# -- 快照聚合：财务/防御/官网页面必须进模型上下文 ---------------------------------

FINANCE_SECTIONS = {
    "财务与运营": {"订单总数": 42, "已支付订单": 7, "近30天已付订单": 3,
                   "累计已付_元": 1386.0, "对账": {"ok": True, "差异条数": 0}},
    "网关用量近30天": {"请求数": 1024, "总token": 999999, "实际结算_元": 1.2345},
}
DEFENSE_DIGEST = {"封禁IP": 5, "锁定账户": 2, "待人工复核": 1, "已记录事件": 9}
FINANCE_SOURCE = {"label": "管理台 · 商业概览", "href": "/admin/?view=billing"}
DEFENSE_SOURCE = {"label": "管理台 · 安防指挥台", "href": "/admin/?view=security"}
SITE_SOURCE = {"label": "官网 · 页面清单", "href": "/"}


def _patch_digests(monkeypatch: pytest.MonkeyPatch, tmp_path: Path) -> None:
    """财务/防御打桩为固定聚合值；官网目录指到 tmp 并放两个带标题的页面。"""
    monkeypatch.setattr(agent_api, "_finance_sections", lambda request: dict(FINANCE_SECTIONS))
    monkeypatch.setattr(agent_api, "_defense_digest", lambda: dict(DEFENSE_DIGEST))
    site = tmp_path / "site"
    site.mkdir()
    (site / "mcp-help.html").write_text(
        "<html><head><title>MCP 接入指南</title></head><body>x</body></html>",
        encoding="utf-8")
    (site / "index.html").write_text("<html><head><title>首页</title></head></html>",
                                     encoding="utf-8")
    monkeypatch.setattr(agent_api, "_site_cache", {"at": 0.0, "pages": []})


def test_chat_snapshot_carries_finance_defense_and_site(
    client: TestClient, agent_dir: Path, clean_state,
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
):
    """管理台页面展示着的数据，模型上下文里也必须有一份：三个区块都要进系统提示。"""
    _patch_digests(monkeypatch, tmp_path)
    monkeypatch.setattr(client.app.state.settings, "website_dir", tmp_path / "site")
    captured = _mock_model(monkeypatch, "收到。\nACTIONS: []")
    csrf = _verify_admin_mfa(client)
    _chat(client, csrf)
    system = captured["json"]["messages"][0]["content"]
    # 断言用带引号的 JSON 键形态：人设文案里也提到这些区块名，裸词断言会假绿。
    assert '"财务与运营"' in system and "订单总数" in system
    assert '"网关用量近30天"' in system and '"防御实测"' in system
    assert "/mcp-help.html" in system and "MCP 接入指南" in system
    # 人设必须堵住截图里那两类废话：背限制、让管理员把数据发过来。
    assert "把数据/截图/导出发我" in system
    # 人设还要钉死「被攻击」这一问：防御实测就是攻击统计，不得再答「没有统计」。
    assert "不得说「没有攻击统计」" in system


def test_defense_digest_states_attack_semantics(monkeypatch: pytest.MonkeyPatch):
    """防御实测区块必须自带「攻击/拦截统计」口径：全 0 计数否则会被模型
    当成「没有统计」而拒答（2026-12-16 线上复验实测）。"""
    from app.superbrain import defense_api

    class _FakeEngine:
        def status_snapshot(self):
            return {"active_ip_bans": 0, "active_account_locks": 0,
                    "manual_review_pending": 0, "events_recorded": 0}

    monkeypatch.setattr(defense_api, "get_engine", lambda: _FakeEngine())
    digest = agent_api._defense_digest()
    assert digest["封禁IP"] == 0 and digest["已记录事件"] == 0
    assert "攻击" in digest["口径"] and "拦截" in digest["口径"]


def test_defense_digest_absent_when_engine_not_connected(monkeypatch: pytest.MonkeyPatch):
    """引擎未接通时如实返回空：快照整块省略，不得留空壳骗模型说「有」。"""
    from app.superbrain import defense_api

    def _boom():
        raise RuntimeError("defense engine not connected")

    monkeypatch.setattr(defense_api, "get_engine", _boom)
    assert agent_api._defense_digest() == {}


def test_chat_sources_finance_and_defense_follow_cited_values(
    client: TestClient, agent_dir: Path, clean_state,
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
):
    """回复精确引用财务/防御的聚合值 → 挂对应来源；数字不符 → 一律不挂。"""
    _patch_digests(monkeypatch, tmp_path)
    monkeypatch.setattr(client.app.state.settings, "website_dir", tmp_path / "site")
    csrf = _verify_admin_mfa(client)

    _mock_model(monkeypatch, "订单总数 42 笔，其中封禁IP 5 个还在生效。")
    body = _chat(client, csrf)
    assert FINANCE_SOURCE in body["sources"] and DEFENSE_SOURCE in body["sources"], body

    _mock_model(monkeypatch, "订单总数 41 笔。")
    assert _chat(client, csrf)["sources"] == []


def test_chat_sources_site_follows_cited_page_path(
    client: TestClient, agent_dir: Path, clean_state,
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
):
    """回复引用了清单里的页面路径 → 给「官网 · 页面清单」；只提标题不算引用。"""
    _patch_digests(monkeypatch, tmp_path)
    monkeypatch.setattr(client.app.state.settings, "website_dir", tmp_path / "site")
    csrf = _verify_admin_mfa(client)

    _mock_model(monkeypatch, "有的，MCP 相关入口在 /mcp-help.html。")
    assert SITE_SOURCE in _chat(client, csrf)["sources"]

    _mock_model(monkeypatch, "有的，页面叫 MCP 接入指南。")
    assert _chat(client, csrf)["sources"] == []


def test_chat_snapshot_sections_degrade_to_honest_absence(
    client: TestClient, agent_dir: Path, clean_state,
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
):
    """区块取不到（库不可用 / 官网目录没配）就整体省略：系统提示里不得出现空壳区块。"""
    monkeypatch.setattr(agent_api, "_finance_sections", lambda request: {})
    monkeypatch.setattr(agent_api, "_defense_digest", lambda: {})
    monkeypatch.setattr(agent_api, "_site_cache", {"at": 0.0, "pages": []})
    monkeypatch.setattr(client.app.state.settings, "website_dir", tmp_path / "missing")
    captured = _mock_model(monkeypatch, "收到。\nACTIONS: []")
    csrf = _verify_admin_mfa(client)
    _chat(client, csrf)
    system = captured["json"]["messages"][0]["content"]
    assert '"财务与运营"' not in system and '"防御实测"' not in system
    assert '"官网页面清单"' not in system
