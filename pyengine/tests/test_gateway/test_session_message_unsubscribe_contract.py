"""PY-01：`sessions.messages.unsubscribe` 的 pyengine 侧契约与幂等守卫。

真实故障：Rust-only（侧车离线）时退订失败，重连后同一连接仍挂在 Rust 的
订阅表里，消息重复。**修复点不在 pyengine**——退订处理器、幂等语义、无
`subscription_manager` 时的空操作确认在 Python 侧本来都成立；失败发生在
Rust 网关：`sessions.messages.unsubscribe` 未列入 `PY_ENGINE_PREFIXES`
（`core/src/gateway/methods.rs`），侧车离线时落到 `py_unavailable()`。

本文件的职责是「自己这一侧能做的」：
* 锁住 Python 的四个流方法已注册、退订幂等、空管理器不报错；
* 用跨语言守卫把 Rust 前缀表的缺口显式记录成 `KNOWN_RUST_PREFIX_GAPS`，
  core 补上 `"sessions."` 前缀后守卫自动变成「已覆盖」，无需改这里。
"""

from __future__ import annotations

import re
from pathlib import Path

import pytest

from opensquilla.gateway.rpc import RpcContext, get_dispatcher
from opensquilla.gateway.websocket import SubscriptionManager

_REPO_ROOT = Path(__file__).resolve().parents[3]
_RUST_METHODS = _REPO_ROOT / "core" / "src" / "gateway" / "methods.rs"

STREAM_METHODS = (
    "sessions.messages.subscribe",
    "sessions.messages.hydrate",
    "sessions.messages.snapshot",
    "sessions.messages.unsubscribe",
)

# Rust 前缀表尚未收纳 `sessions.` 的已知缺口（core 域，不改）。
KNOWN_RUST_PREFIX_GAPS = frozenset({"sessions.messages.unsubscribe"})


def _rust_prefixes() -> set[str]:
    source = _RUST_METHODS.read_text(encoding="utf-8")
    match = re.search(
        r"PY_ENGINE_PREFIXES:\s*&\[&str\]\s*=\s*&\[(.*?)\];",
        source,
        re.DOTALL,
    )
    assert match is not None, "methods.rs 里找不到 PY_ENGINE_PREFIXES"
    return set(re.findall(r'"([^"]+)"', match.group(1)))


@pytest.mark.parametrize("method", STREAM_METHODS)
def test_stream_methods_are_registered(method: str) -> None:
    assert method in get_dispatcher().methods(), (
        f"{method} 未注册：Rust 在线代理过来会得到「未实现」，而不是真实退订"
    )


@pytest.mark.asyncio
async def test_unsubscribe_removes_subscription_and_is_idempotent() -> None:
    manager = SubscriptionManager()
    manager.subscribe_messages("conn-1", "ws.s1")
    assert manager.get_message_subscribers("ws.s1") == {"conn-1"}

    ctx = RpcContext(conn_id="conn-1", subscription_manager=manager)
    from opensquilla.gateway.rpc_sessions import _handle_sessions_messages_unsubscribe

    await _handle_sessions_messages_unsubscribe({"key": "ws.s1"}, ctx)
    assert manager.get_message_subscribers("ws.s1") == set()

    # 重复退订 / 退订从未订阅过的 key 都不能抛错：这是 Rust 侧
    # 「空操作确认」可以依赖的前提。
    await _handle_sessions_messages_unsubscribe({"key": "ws.s1"}, ctx)
    await _handle_sessions_messages_unsubscribe({"key": "ws.never-subscribed"}, ctx)


@pytest.mark.asyncio
async def test_unsubscribe_without_subscription_manager_is_noop() -> None:
    """Rust-only / 独立进程没有订阅管理器时，退订必须是无害空操作。"""

    from opensquilla.gateway.rpc_sessions import _handle_sessions_messages_unsubscribe

    ctx = RpcContext(conn_id="conn-1", subscription_manager=None)
    assert await _handle_sessions_messages_unsubscribe({"key": "ws.s1"}, ctx) is None


def test_rust_prefix_table_covers_or_records_the_gap() -> None:
    """退订必须被 Rust 前缀表覆盖，或在缺口清单里显式记录。

    其余三个方法走 Rust 的通用兜底代理（在线可用），只有退订会在
    离线重连路径上造成「消息重复」，所以这里只盯退订。
    """

    prefixes = _rust_prefixes()
    method = "sessions.messages.unsubscribe"
    covered = any(method.startswith(prefix) for prefix in prefixes)
    assert covered or method in KNOWN_RUST_PREFIX_GAPS, (
        "退订不在 PY_ENGINE_PREFIXES 且未登记已知缺口：侧车离线时前端会拿到"
        " NOT_IMPLEMENTED，重连后消息重复"
    )


def test_known_gap_is_still_a_real_method() -> None:
    for method in KNOWN_RUST_PREFIX_GAPS:
        assert method in STREAM_METHODS, method
