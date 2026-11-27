"""PY-02：「引擎组件未加载」与「方法不存在」必须是两种错误。

背景（工单 PY-02）：侧车离线时，`logs.status` / `artifact.acceptance.list` /
`exec.proposals.list` / `exec.proposals.pending_count` /
`sessions.promptCacheKeepalive.status` 被前端读成「功能未实现」，用户以为产品
没做这个能力。这里锁住两件事：

1. 这五个方法在正常启动的侧车里**确实已注册**（所以「未实现」不是它们的
   合法答案）；
2. 当某个已宣告的方法在当前实例里没有处理器时，侧车回
   `SIDECAR_UNAVAILABLE`（可重试、带原因），只有真正未知的方法才回
   `METHOD_NOT_FOUND`。
"""

from __future__ import annotations

import pytest

from opensquilla.gateway.protocol import (
    ERROR_METHOD_NOT_FOUND,
    ERROR_SIDECAR_UNAVAILABLE,
)
from opensquilla.gateway.rpc import RpcContext, RpcRegistry, get_dispatcher
from opensquilla.gateway.scopes import METHOD_SCOPES

# 工单点名的五个方法。它们全部在 METHOD_SCOPES 有显式声明。
REPORTED_UNAVAILABLE_METHODS = (
    "logs.status",
    "artifact.acceptance.list",
    "exec.proposals.list",
    "exec.proposals.pending_count",
    "sessions.promptCacheKeepalive.status",
)


def _ctx() -> RpcContext:
    return RpcContext(conn_id="test-conn")


@pytest.mark.parametrize("method", REPORTED_UNAVAILABLE_METHODS)
def test_reported_methods_are_registered(method: str) -> None:
    """这五个方法有真实处理器，所以「未实现」只能是代理层的误报。"""

    assert method in METHOD_SCOPES
    assert method in get_dispatcher().methods(), (
        f"{method} 未注册：侧车正常启动时它应该可用，"
        "否则前端看到的就是「功能没做」"
    )


@pytest.mark.asyncio
async def test_declared_but_unloaded_method_is_sidecar_unavailable() -> None:
    """已宣告但当前实例未加载 → 可重试的 SIDECAR_UNAVAILABLE。"""

    registry = RpcRegistry()  # 全新的空注册表：模拟组件未加载的实例
    response = await registry.dispatch("req-1", "logs.status", {}, _ctx())

    assert response.ok is False
    assert response.error is not None
    assert response.error.code == ERROR_SIDECAR_UNAVAILABLE
    assert response.error.retryable is True
    assert response.error.details == {
        "method": "logs.status",
        "reason": "handler_not_loaded",
    }
    # 用户可见文案必须说「未加载/可重试」，不能出现「未实现 / not found」。
    assert "未加载" in response.error.message
    assert "not found" not in response.error.message.lower()


@pytest.mark.asyncio
async def test_unknown_method_stays_method_not_found() -> None:
    """真正未知的方法（含只靠前缀分类的命名空间）仍是 METHOD_NOT_FOUND。"""

    registry = RpcRegistry()
    for method in ("foo.bar", "jobs.list", "config.never_existed", "wizard.never_existed"):
        response = await registry.dispatch("req-1", method, {}, _ctx())
        assert response.ok is False
        assert response.error is not None
        assert response.error.code == ERROR_METHOD_NOT_FOUND, method
        assert response.error.retryable is not True


@pytest.mark.asyncio
async def test_unloaded_method_reports_the_requested_name() -> None:
    """错误详情带原始方法名，便于前端按方法名分类展示。"""

    registry = RpcRegistry()
    for method in REPORTED_UNAVAILABLE_METHODS:
        response = await registry.dispatch("req-1", method, {}, _ctx())
        assert response.error is not None
        assert response.error.code == ERROR_SIDECAR_UNAVAILABLE
        assert response.error.details["method"] == method
