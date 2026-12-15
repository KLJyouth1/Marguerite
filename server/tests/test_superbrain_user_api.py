"""超脑用户版助手（user_api）的边界测试。

只钉最容易越界的几条规则：
1. 未登录不能读用户版状态；
2. 普通买家登录后能拿到状态帧（真实挂载 + 真实会话鉴权）；
3. 未配置模型密钥时如实 503 ``MODEL_NOT_CONFIGURED``，不假装回答；
4. 清空历史只删本人、未登录 401、重复清空仍然成功（幂等）。
"""
from __future__ import annotations

import json
import queue
import socket
import struct
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

import pytest
from fastapi.testclient import TestClient
from starlette.requests import Request

from app.superbrain import user_api
from tests.test_admin_ops import _register


@pytest.fixture
def user_dir(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> Path:
    """把用户版对话库指到 tmp，别写部署机目录。"""
    data = tmp_path / "superbrain-user"
    monkeypatch.setattr(user_api, "USER_DATA_DIR", data)
    monkeypatch.setattr(user_api, "USER_DB_PATH", data / "superbrain-user.db")
    return data


def test_user_state_requires_login(client: TestClient, user_dir: Path):
    response = client.get("/api/superbrain/user/state")
    assert response.status_code == 401, response.text
    assert response.json()["code"] == "UNAUTHORIZED"


def test_user_state_after_register(client: TestClient, user_dir: Path):
    _register(client, "assistant-state@example.invalid")
    response = client.get("/api/superbrain/user/state")
    assert response.status_code == 200, response.text
    body = response.json()
    assert body["identity"]["name"]
    assert body["links"] and body["capabilities"]
    assert body["counts"]["messages"] == 0


def test_user_chat_without_model_key_is_honest_503(
    client: TestClient, user_dir: Path, monkeypatch: pytest.MonkeyPatch
):
    monkeypatch.delenv("DEEPSEEK_API_KEY", raising=False)
    _register(client, "assistant-chat@example.invalid")
    response = client.post(
        "/api/superbrain/user/chat", json={"message": "桌面端怎么下载？"},
    )
    assert response.status_code == 503, response.text
    assert response.json()["code"] == "MODEL_NOT_CONFIGURED"


def test_user_chat_rate_limit(client: TestClient, user_dir: Path, monkeypatch: pytest.MonkeyPatch):
    monkeypatch.delenv("DEEPSEEK_API_KEY", raising=False)
    _register(client, "assistant-rate@example.invalid")
    # 先耗尽滑窗额度；未配置模型时返回 503，但限流计数已发生。
    for _ in range(user_api.RATE_LIMIT_PER_MINUTE):
        client.post("/api/superbrain/user/chat", json={"message": "在吗"})
    blocked = client.post("/api/superbrain/user/chat", json={"message": "在吗"})
    assert blocked.status_code == 429, blocked.text
    assert blocked.json()["code"] == "RATE_LIMITED"


def test_user_account_requires_login(client: TestClient, user_dir: Path):
    response = client.get("/api/superbrain/user/account")
    assert response.status_code == 401, response.text
    assert response.json()["code"] == "UNAUTHORIZED"


def test_user_account_is_own_summary_without_secrets(client: TestClient, user_dir: Path):
    _register(client, "assistant-account@example.invalid")
    response = client.get("/api/superbrain/user/account")
    assert response.status_code == 200, response.text
    body = response.json()
    assert body["orgs"], body
    org = body["orgs"][0]
    assert {"org_id", "plan_code", "balance_minor", "quota", "desktop_devices"} <= set(org)
    # 助手上下文里不许出现用户行、登录会话与订单明细。
    assert "user" not in body and "sessions" not in body
    assert "orders" not in org
    assert "password" not in response.text.lower()


def test_user_chat_parses_actions_and_injects_account(
    client: TestClient, user_dir: Path, monkeypatch: pytest.MonkeyPatch
):
    monkeypatch.setenv("DEEPSEEK_API_KEY", "test-key")
    _register(client, "assistant-actions@example.invalid")
    captured: dict = {}

    class _Resp:
        status_code = 200

        def json(self):
            return {"choices": [{"message": {"content": (
                "你的额度可以在个人中心看。\n"
                'ACTIONS: [{"type":"open_url","href":"/account/","label":"打开个人中心"},'
                '{"type":"open_url","href":"javascript:alert(1)","label":"坏链接"},'
                '{"type":"open_url","href":"//evil.example","label":"协议相对"},'
                '{"type":"open_url","href":"https://www.baidu.com","label":"打开百度"}]'
            )}}]}

    def _fake_post(url, **kwargs):
        captured["payload"] = kwargs.get("json")
        return _Resp()

    monkeypatch.setattr(user_api.httpx, "post", _fake_post)
    response = client.post("/api/superbrain/user/chat", json={"message": "我有多少额度"})
    assert response.status_code == 200, response.text
    body = response.json()
    # 协议行必须从回复里摘掉，且只保留合法动作（javascript: 与 // 一律拒绝）。
    assert "ACTIONS:" not in body["reply"]
    assert body["actions"] == [
        {"type": "open_url", "href": "/account/", "label": "打开个人中心"},
        {"type": "open_url", "href": "https://www.baidu.com", "label": "打开百度"},
    ]
    # 账户摘要必须进系统提示，否则助手还是只会说「我查不了」。
    system = captured["payload"]["messages"][0]["content"]
    assert "账户摘要" in system
    assert "orgs" in system
    # 人设必须点名堵死截图里的两种坏答法：
    # 「打开网页」被当成没能力（其实给个按钮就行）、把能力清单原样背给用户。
    assert "open_url 按钮就是「打开」本身" in system
    assert "不要把你的能力清单原样背给用户" in system


def _install_fake_model(monkeypatch: pytest.MonkeyPatch, content: str = "好的。\nACTIONS: []") -> None:
    """接管模型调用：不联网，返回固定回复。"""

    class _Resp:
        status_code = 200

        def json(self):
            return {"choices": [{"message": {"content": content}}]}

    monkeypatch.setenv("DEEPSEEK_API_KEY", "test-key")
    monkeypatch.setattr(user_api.httpx, "post", lambda url, **kwargs: _Resp())


# -- 来源：账户值真被引用才给「本人账户摘要」 ------------------------------------


def _citable_account_value(summary: dict) -> str | None:
    """从真实账户摘要里挑一个够区分度的值：档位码优先，其次是四位数以上的额度 / 到期时间戳。"""
    for org in summary.get("orgs", []):
        code = org.get("plan_code")
        if isinstance(code, str) and len(code) >= user_api.SOURCE_MIN_TEXT_CHARS:
            return code
        for key in ("balance_minor", "entitlement_ends_at_ms"):
            value = org.get(key)
            if isinstance(value, int) and len(str(abs(value))) >= user_api.SOURCE_MIN_NUMBER_DIGITS:
                return str(value)
        for row in org.get("quota") or []:
            for key in ("available", "granted", "consumed", "period_end_ms"):
                value = row.get(key)
                if isinstance(value, int) and len(str(abs(value))) >= user_api.SOURCE_MIN_NUMBER_DIGITS:
                    return str(value)
    return None


def test_sources_carry_account_when_account_value_is_cited(
    client: TestClient, user_dir: Path, monkeypatch: pytest.MonkeyPatch
):
    """回复里真出现本人账户摘要里的值 → sources 必须带 account 且指向个人中心。"""
    _register(client, "sources-account@example.invalid")
    summary = client.get("/api/superbrain/user/account").json()
    cited = _citable_account_value(summary)
    assert cited, f"注册后的账户摘要里必须至少有一个可当引用证据的值：{summary}"
    _install_fake_model(monkeypatch, f"你当前的账户数据是 {cited}。")
    response = client.post("/api/superbrain/user/chat", json={"message": "我的额度还剩多少"})
    assert response.status_code == 200, response.text
    by_kind = {item["kind"]: item for item in response.json()["sources"]}
    assert "account" in by_kind, response.json()["sources"]
    assert by_kind["account"]["href"] == "/account/"
    assert cited in by_kind["account"]["matched"]


def test_sources_omit_account_when_summary_unavailable(
    client: TestClient, user_dir: Path, monkeypatch: pytest.MonkeyPatch
):
    """账户摘要 unavailable → 即使回复里出现同一个值，也不得声称账户来源。"""
    _register(client, "sources-account-unavailable@example.invalid")
    summary = client.get("/api/superbrain/user/account").json()
    cited = _citable_account_value(summary)
    assert cited, f"注册后的账户摘要里必须至少有一个可当引用证据的值：{summary}"

    def _boom(request, identity):
        raise RuntimeError("账户摘要读不到")

    monkeypatch.setattr(user_api, "_account_summary", _boom)
    _install_fake_model(monkeypatch, f"你当前的账户数据是 {cited}。")
    response = client.post("/api/superbrain/user/chat", json={"message": "我的额度还剩多少"})
    assert response.status_code == 200, response.text
    assert "account" not in {item["kind"] for item in response.json()["sources"]}


def test_user_history_clear_requires_login(client: TestClient, user_dir: Path):
    response = client.delete("/api/superbrain/user/history")
    assert response.status_code == 401, response.text
    assert response.json()["code"] == "UNAUTHORIZED"


def test_user_history_clear_empties_own_history(
    client: TestClient, user_dir: Path, monkeypatch: pytest.MonkeyPatch
):
    _install_fake_model(monkeypatch)
    _register(client, "assistant-clear@example.invalid")
    client.post("/api/superbrain/user/chat", json={"message": "在吗"})
    assert client.get("/api/superbrain/user/history").json()["messages"]

    cleared = client.delete("/api/superbrain/user/history")
    assert cleared.status_code == 200, cleared.text
    # 一轮对话落两行（用户 + 助手），清空后服务端不再返回旧消息。
    assert cleared.json()["deleted"] == 2
    assert client.get("/api/superbrain/user/history").json()["messages"] == []

    # 幂等：再清一次仍然成功，且这次没有行可删。
    again = client.delete("/api/superbrain/user/history")
    assert again.status_code == 200, again.text
    assert again.json()["deleted"] == 0
    assert client.get("/api/superbrain/user/history").json()["messages"] == []


def test_user_history_clear_keeps_other_account(
    client: TestClient, user_dir: Path, monkeypatch: pytest.MonkeyPatch
):
    _install_fake_model(monkeypatch)
    first_uid, _, _ = _register(client, "assistant-clear-a@example.invalid")
    client.post("/api/superbrain/user/chat", json={"message": "我是甲"})
    second_uid, _, _ = _register(client, "assistant-clear-b@example.invalid")
    client.post("/api/superbrain/user/chat", json={"message": "我是乙"})
    assert client.get("/api/superbrain/user/history").json()["messages"]

    assert client.delete("/api/superbrain/user/history").status_code == 200
    assert client.get("/api/superbrain/user/history").json()["messages"] == []
    # 只删本人：另一个账号的两行必须原样留着。
    with user_api._conn() as connection:
        remaining = dict(connection.execute(
            "SELECT user_id, COUNT(*) FROM user_messages GROUP BY user_id").fetchall())
    assert remaining == {str(first_uid): 2}
    assert str(second_uid) not in remaining


# -- 动作链接白名单（服务端只放行站内相对路径与 https://） --------------------------

REJECTED_ACTION_HREFS = (
    ("javascript", "javascript:alert(1)"),
    ("data", "data:text/html,<script>alert(1)</script>"),
    ("protocol-relative", "//evil.example/x"),
    ("vbscript", "vbscript:msgbox"),
)


def _actions_reply(*actions: dict) -> str:
    """拼一条带 ACTIONS 协议行的模型回复。"""
    return "给你入口。\nACTIONS: [" + ",".join(
        json.dumps(item, ensure_ascii=False) for item in actions) + "]"


@pytest.mark.parametrize("slug,href", REJECTED_ACTION_HREFS)
def test_user_chat_rejects_each_dangerous_action_href(
    client: TestClient, user_dir: Path, monkeypatch: pytest.MonkeyPatch, slug: str, href: str
):
    """四类危险链接逐条被拒：每次只放一条坏链接 + 一条合法链接，
    排除「被 MAX_ACTIONS 条数上限截断」造成的假通过。"""
    _install_fake_model(monkeypatch, _actions_reply(
        {"type": "open_url", "href": href, "label": "坏链接"},
        {"type": "open_url", "href": "/account/", "label": "打开个人中心"},
    ))
    _register(client, f"assistant-href-{slug}@example.invalid")
    response = client.post("/api/superbrain/user/chat", json={"message": "给我入口"})
    assert response.status_code == 200, response.text
    assert response.json()["actions"] == [
        {"type": "open_url", "href": "/account/", "label": "打开个人中心"}
    ], f"{href} 必须被服务端动作白名单拒绝"


def test_user_chat_keeps_site_relative_and_https_actions(
    client: TestClient, user_dir: Path, monkeypatch: pytest.MonkeyPatch
):
    """白名单内（站内相对路径 / https:// 绝对地址）仍被接受；判定前先 strip。"""
    _install_fake_model(monkeypatch, _actions_reply(
        {"type": "open_url", "href": "/account/", "label": "打开个人中心"},
        {"type": "open_url", "href": "https://www.example.com/x", "label": "外部 https"},
        {"type": "open_url", "href": "  /download.html  ", "label": "带首尾空白"},
    ))
    _register(client, "assistant-href-ok@example.invalid")
    response = client.post("/api/superbrain/user/chat", json={"message": "给我入口"})
    assert response.status_code == 200, response.text
    assert response.json()["actions"] == [
        {"type": "open_url", "href": "/account/", "label": "打开个人中心"},
        {"type": "open_url", "href": "https://www.example.com/x", "label": "外部 https"},
        {"type": "open_url", "href": "/download.html", "label": "带首尾空白"},
    ]


def test_safe_href_whitelist_judges_after_strip_and_case_fold():
    """白名单判定前先 strip、剔除制表/换行并转小写（大小写不敏感）。

    反斜杠与制表符形态的协议相对链接（浏览器解析后落到站外主机）同样被拒。
    """
    for ok in ("/account/", "  /account/  ", "https://www.example.com/x",
               " HTTPS://WWW.EXAMPLE.COM/X ", "/acc\tount/"):
        assert user_api._safe_href(ok) is True, ok
    for bad in (
        "javascript:alert(1)", "  JavaScript:alert(1)  ", "JAVASCRIPT:alert(1)",
        "data:text/html,<script>alert(1)</script>", " DATA:text/html,x ",
        "//evil.example/x", " //evil.example/x ", "/\\evil.example/x", "/\\/evil.example/x",
        "/\t/evil.example/x", "/\n/evil.example/x", "/\r/evil.example/x",
        "vbscript:msgbox", " VBScript:msgbox ",
        "https:/evil.example", "http://insecure.example/x", "", "   ",
        "//" + "x" * user_api.ACTION_HREF_MAX,
    ):
        assert user_api._safe_href(bad) is False, bad


# -- 负控：清空历史依赖真实删除 ---------------------------------------------------


class _NoDeleteConnection:
    """负控夹具：把底层 DELETE 打成 no-op（rowcount=0），其余语句照常走真实连接。"""

    class _Cursor:
        rowcount = 0

    def __init__(self, real) -> None:
        self._real = real

    def __enter__(self):
        self._real.__enter__()
        return self

    def __exit__(self, *exc_info):
        return self._real.__exit__(*exc_info)

    def execute(self, sql, *args):
        if sql.lstrip().upper().startswith("DELETE"):
            return self._Cursor()
        return self._real.execute(sql, *args)

    def commit(self) -> None:
        self._real.commit()


def test_negative_control_history_clear_depends_on_real_delete(
    client: TestClient, user_dir: Path, monkeypatch: pytest.MonkeyPatch
):
    """负控：把底层删除打成 no-op → 「清空后 /history 为空」这条断言必须翻转成仍返回旧消息。

    破坏点：``user_api._conn`` 包一层，把 DELETE 语句换成 no-op 游标。
    期望翻转：正常路径 deleted=2 且 /history 为空；破坏后 deleted=0 且旧消息原样还在——
    证明「清空后为空」真的依赖删除动作，而不是 /history 自己过滤出来的。
    """
    _install_fake_model(monkeypatch)
    _register(client, "assistant-clear-negative@example.invalid")
    client.post("/api/superbrain/user/chat", json={"message": "在吗"})
    before = client.get("/api/superbrain/user/history").json()["messages"]
    assert before

    real_conn = user_api._conn
    monkeypatch.setattr(user_api, "_conn", lambda: _NoDeleteConnection(real_conn()))

    cleared = client.delete("/api/superbrain/user/history")
    assert cleared.status_code == 200, cleared.text
    assert cleared.json()["deleted"] == 0
    assert client.get("/api/superbrain/user/history").json()["messages"] == before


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
    client: TestClient, user_dir: Path, monkeypatch: pytest.MonkeyPatch
):
    """侧栏「停止」只 abort 浏览器侧请求：服务端探测到客户端已断开 → 整轮不写历史。

    断言两条：这一轮在 /history 里**不存在**（条数与内容都不变），且端点仍照常返回 200
    （客户端已不在，响应会被丢弃，但状态码与响应形状不变）。
    """
    _install_fake_model(monkeypatch)
    _register(client, "assistant-gone@example.invalid")
    # 先正常落一轮作为基线：证明 /history 读的不是空表。
    client.post("/api/superbrain/user/chat", json={"message": "基线一轮"})
    before = client.get("/api/superbrain/user/history").json()["messages"]
    assert len(before) == 2, before

    _install_probe_receive(monkeypatch, "disconnect")
    stopped = client.post("/api/superbrain/user/chat", json={"message": "被停止的那一轮"})
    # 照常 200：客户端已不在，响应会被丢弃；形状与正常路径一致。
    assert stopped.status_code == 200, stopped.text
    assert set(stopped.json()) == {"reply", "actions", "sources", "at"}

    after = client.get("/api/superbrain/user/history").json()["messages"]
    assert after == before, "客户端已断开时整轮（用户 + 助手）都不得写进历史"
    assert all("被停止的那一轮" not in item["body"] for item in after)


def test_chat_keeps_history_when_disconnect_probe_fails(
    client: TestClient, user_dir: Path, monkeypatch: pytest.MonkeyPatch
):
    """探测本身炸了必须按「未断开」处理：宁可照旧写历史，也绝不静默丢历史。"""
    _install_fake_model(monkeypatch)
    _register(client, "assistant-probe-boom@example.invalid")
    _install_probe_receive(monkeypatch, "explode")

    response = client.post("/api/superbrain/user/chat", json={"message": "探测炸了也要落库"})
    assert response.status_code == 200, response.text
    messages = client.get("/api/superbrain/user/history").json()["messages"]
    assert [item["role"] for item in messages] == ["user", "assistant"]
    assert messages[0]["body"] == "探测炸了也要落库"


def test_negative_control_chat_history_skip_follows_disconnect_probe(
    client: TestClient, user_dir: Path, monkeypatch: pytest.MonkeyPatch
):
    """负控：把断开探测打成「恒不报告断开」→ 历史照写，证明「不写历史」真来自断开探测。

    破坏点：端点拿到的 ``Request._receive`` 在正文读完后再读时只回普通消息（没有
    ``http.disconnect``）。
    期望翻转：正常断开路径（见 test_chat_skips_history_when_client_disconnected）不写历史；
    破坏后同一请求把这一轮照写进 /history——证明「不写」不是实现里被写死的。
    """
    _install_fake_model(monkeypatch)
    _register(client, "assistant-gone-negative@example.invalid")
    _install_probe_receive(monkeypatch, "normal")

    response = client.post("/api/superbrain/user/chat", json={"message": "探测恒不报断开"})
    assert response.status_code == 200, response.text
    messages = client.get("/api/superbrain/user/history").json()["messages"]
    assert [item["role"] for item in messages] == ["user", "assistant"]
    assert messages[0]["body"] == "探测恒不报断开"


def test_client_gone_helper_is_false_outside_anyio_worker_thread():
    """端点若被直接调用（不在 anyio 线程池里），探测必须回落「未断开」而不是抛错。"""
    plain = Request({"type": "http", "method": "POST", "path": "/x",
                     "headers": [], "query_string": b""})
    assert user_api._client_gone(plain) is False


def test_client_gone_helper_is_false_without_receive_channel():
    """拿不到 ``_receive`` 通道时同样回落「未断开」：绝不因为探测不到就静默丢历史。"""

    class _NoChannel:
        pass

    assert user_api._client_gone(_NoChannel()) is False


# -- 真实栈端到端：真实 uvicorn + 真实 app + 慢模型桩 + 真实 TCP abort ----------------

MODEL_STUB_DELAY_SECONDS = 3.0
_MODEL_CALLS: "queue.Queue[tuple[threading.Event, threading.Event]]" = queue.Queue()


class _SlowModelStub(BaseHTTPRequestHandler):
    """故意慢 3 秒的本地模型桩：收到请求后先睡 3 秒，再回 OpenAI 形状的 JSON。"""

    protocol_version = "HTTP/1.1"

    def do_POST(self):  # noqa: N802 - http.server 固定接口名
        length = int(self.headers.get("content-length") or 0)
        if length:
            self.rfile.read(length)
        hit, served = _MODEL_CALLS.get(timeout=30)
        hit.set()
        time.sleep(MODEL_STUB_DELAY_SECONDS)
        payload = json.dumps(
            {"choices": [{"message": {"content": "慢模型桩回复。\nACTIONS: []"}}]}
        ).encode("utf-8")
        try:
            self.send_response(200)
            self.send_header("Content-Type", "application/json")
            self.send_header("Content-Length", str(len(payload)))
            self.end_headers()
            self.wfile.write(payload)
        except OSError:
            pass
        served.set()

    def log_message(self, *args):  # noqa: A003 - 静音
        pass


class _ChatDoneRecorder:
    """只记录 chat 请求的 ASGI 调用何时返回；scope / receive / send 原样透传。

    不加任何中间件、不包 receive —— 探测要穿过的是仓库自己的真实中间件栈。
    """

    def __init__(self, app) -> None:
        self.app = app
        self.events: list[threading.Event] = []

    def expect(self) -> threading.Event:
        event = threading.Event()
        self.events.append(event)
        return event

    async def __call__(self, scope, receive, send) -> None:
        try:
            await self.app(scope, receive, send)
        finally:
            if scope.get("path") == "/api/superbrain/user/chat" and self.events:
                self.events[-1].set()


def test_live_uvicorn_real_abort_does_not_write_history(
    client: TestClient, user_dir: Path, monkeypatch: pytest.MonkeyPatch
):
    """真实 uvicorn + 真实 app + 慢 3 秒模型桩 + 真实 TCP abort（防回归的关键用例）。

    上一轮用 ``Request.is_disconnected()`` 的实现在打桩单测里全绿，真机却恒 False：
    ``BaseHTTPMiddleware`` 的 checkpoint 会吞掉已到手的 ``http.disconnect``。
    本用例不碰任何桩：起真实 uvicorn，用裸 socket 发请求、在模型还在跑时 RST 掉连接，
    断言 /history 不含这一轮；再正常发一轮，断言写进去了。
    """
    import httpx
    import uvicorn

    # 宿主代理环境变量会劫持回环请求（端点里的 httpx.post 用默认 trust_env=True）。
    for name in ("HTTP_PROXY", "HTTPS_PROXY", "ALL_PROXY",
                 "http_proxy", "https_proxy", "all_proxy"):
        monkeypatch.delenv(name, raising=False)
    monkeypatch.setenv("NO_PROXY", "127.0.0.1,localhost")
    monkeypatch.setenv("DEEPSEEK_API_KEY", "test-key")

    while not _MODEL_CALLS.empty():
        _MODEL_CALLS.get_nowait()
    model_server = ThreadingHTTPServer(("127.0.0.1", 0), _SlowModelStub)
    model_port = model_server.server_address[1]
    threading.Thread(target=model_server.serve_forever, daemon=True).start()
    monkeypatch.setenv("DEEPSEEK_BASE_URL", f"http://127.0.0.1:{model_port}/v1")

    with socket.socket() as probe:
        probe.bind(("127.0.0.1", 0))
        port = probe.getsockname()[1]
    recorder = _ChatDoneRecorder(client.app)
    config = uvicorn.Config(recorder, host="127.0.0.1", port=port,
                            log_level="warning", lifespan="off")
    server = uvicorn.Server(config)
    server.install_signal_handlers = lambda: None
    thread = threading.Thread(target=server.run, daemon=True)
    thread.start()
    try:
        for _ in range(200):
            if server.started:
                break
            time.sleep(0.05)
        assert server.started, "uvicorn 没起来"

        with httpx.Client(base_url=f"http://127.0.0.1:{port}", timeout=30,
                          trust_env=False) as live:
            agreements = [
                {"code": item["code"], "version": item["version"]}
                for item in live.get("/api/eco/agreements?context=register").json()["items"]
            ]
            registered = live.post("/api/v1/auth/register", json={
                "email": "assistant-live-abort@example.invalid",
                "password": "correct horse battery",
                "org_name": "Live", "device_name": "pytest",
                "agreements": agreements,
            })
            assert registered.status_code == 201, registered.text
            cookie_header = "; ".join(
                f"{name}={value}" for name, value in live.cookies.items())
            assert cookie_header, "注册后没拿到会话 cookie"

            def history() -> list[dict]:
                response = live.get("/api/superbrain/user/history")
                assert response.status_code == 200, response.text
                return response.json()["messages"]

            def expect_model_call() -> tuple[threading.Event, threading.Event]:
                hit, served = threading.Event(), threading.Event()
                _MODEL_CALLS.put((hit, served))
                return hit, served

            # 基线：先正常落一轮，证明 /history 读的不是空表。
            baseline_done = recorder.expect()
            expect_model_call()
            baseline = live.post("/api/superbrain/user/chat", json={"message": "基线一轮"})
            assert baseline.status_code == 200, baseline.text
            assert baseline_done.wait(30), "基线这一轮的服务端调用没跑完"
            before = history()
            assert len(before) == 2, before

            # 真实 abort：裸 socket 发请求 → 等模型桩确认服务端已进入本轮 → RST 掉连接。
            stopped_text = "被真实 abort 的那一轮"
            body = json.dumps({"message": stopped_text}).encode("utf-8")
            raw = (
                f"POST /api/superbrain/user/chat HTTP/1.1\r\n"
                f"Host: 127.0.0.1:{port}\r\n"
                f"Cookie: {cookie_header}\r\n"
                f"Content-Type: application/json\r\n"
                f"Content-Length: {len(body)}\r\n"
                f"Connection: close\r\n\r\n"
            ).encode("ascii") + body
            hit, served = expect_model_call()
            stopped_done = recorder.expect()
            sock = socket.create_connection(("127.0.0.1", port), timeout=15)
            sock.sendall(raw)
            assert hit.wait(30), "模型桩没收到请求：服务端还没进入这一轮"
            sock.setsockopt(socket.SOL_SOCKET, socket.SO_LINGER, struct.pack("ii", 1, 0))
            sock.close()
            assert served.wait(30), "模型桩没把响应发完"
            assert stopped_done.wait(30), "服务端这一轮没跑完"

            after = history()
            assert after == before, "客户端已断开时整轮（用户 + 助手）都不得写进历史"
            assert all(stopped_text not in item["body"] for item in after)

            # 对照：正常发一轮，必须照旧写进去。
            control_done = recorder.expect()
            expect_model_call()
            control = live.post("/api/superbrain/user/chat", json={"message": "正常对照的一轮"})
            assert control.status_code == 200, control.text
            assert control_done.wait(30), "对照这一轮的服务端调用没跑完"
            final = history()
            assert len(final) == len(before) + 2, final
            assert any("正常对照的一轮" in item["body"] for item in final)
    finally:
        server.should_exit = True
        thread.join(timeout=15)
        model_server.shutdown()
        model_server.server_close()


