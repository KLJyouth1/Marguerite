"""PY-06：`chat.inject` 的第一个可见入口（CLI `sessions inject`）。

此前 `chat.inject` 有实现、`webui` 零调用，等于只有内部代码能摸到。
本测试锁住两端：

* RPC 处理器确实把消息追加到会话（真实调用，不是断言字符串）；
* CLI 命令把 session id 解析成 key 后调用它，并对非法 role 早失败。
"""

from __future__ import annotations

import asyncio
from typing import Any

import pytest
import typer

from opensquilla.cli import sessions_cmd
from opensquilla.gateway.rpc import RpcContext, get_dispatcher
from opensquilla.gateway.rpc_chat import _handle_chat_inject


class _FakeSessionManager:
    _storage = None

    def __init__(self) -> None:
        self.calls: list[tuple[str, str, str]] = []

    async def append_message(self, key: str, *, role: str, content: str) -> None:
        self.calls.append((key, role, content))


class _FakeClient:
    def __init__(self) -> None:
        self.calls: list[tuple[str, str, str]] = []

    async def resolve_session(self, session_id: str) -> dict[str, Any]:
        return {"key": "ws.s1" if session_id == "s1" else session_id}

    async def inject_message(self, key: str, content: str, *, role: str) -> dict[str, Any]:
        self.calls.append((key, role, content))
        return {"ok": True, "sessionKey": key}


def test_chat_inject_is_registered() -> None:
    assert "chat.inject" in get_dispatcher().methods()


@pytest.mark.asyncio
async def test_chat_inject_appends_message() -> None:
    manager = _FakeSessionManager()
    ctx = RpcContext(conn_id="test", session_manager=manager)

    result = await _handle_chat_inject(
        {"sessionKey": "ws.s1", "role": "system", "content": "补充约束：只改 pyengine/"},
        ctx,
    )

    assert result["ok"] is True
    assert manager.calls == [("ws.s1", "system", "补充约束：只改 pyengine/")]


def test_sessions_inject_command_calls_the_rpc(monkeypatch: pytest.MonkeyPatch) -> None:
    client = _FakeClient()

    def _fake_run_gateway_sync(action, *, json_output: bool = False):
        return asyncio.run(action(client))

    monkeypatch.setattr(sessions_cmd, "run_gateway_sync", _fake_run_gateway_sync)

    sessions_cmd.sessions_inject("s1", "看下这个报错", role="user", json_output=False)

    assert client.calls == [("ws.s1", "user", "看下这个报错")]


def test_sessions_inject_rejects_invalid_role() -> None:
    with pytest.raises(typer.BadParameter):
        sessions_cmd.sessions_inject("s1", "x", role="tool", json_output=False)
