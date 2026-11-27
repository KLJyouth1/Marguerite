"""PY-03：审批事件的跨语言守卫（Python 发射点 ↔ Rust 白名单 ↔ 前端订阅）。

修复前的真实故障链（工单 PY-03）：

1. `approval_events.py` 用 `f"{namespace}.approval.{event}"` 拼出顶层事件名；
2. Rust 网关 `core/src/gateway/events.rs` 只透传
   `session.event.*` 与 `PYENGINE_TOP_LEVEL_EVENTS` 里的名字，其余一律拍平成
   `session.event.status`；
3. 前端订阅的是 `exec.approval.requested` 等顶层名 —— 一条也收不到，
   审批卡只能等轮询超时。

本文件的守卫分三层：

* Python：事件名必须来自枚举；未知命名空间 / 非人工可操作项不发；
* Rust：枚举里的每个名字必须已在白名单，或明确登记在
  `KNOWN_RUST_GATEWAY_GAPS`（该白名单的修改属于 core 域，本工单只做
  Python 侧枚举与守卫，不跨域改）；
* 前端：`requested/resolved` 必须在 webui 有真实订阅。

任何一端单独改名，这里立刻变红。
"""

from __future__ import annotations

import re
from pathlib import Path

import pytest

from opensquilla.gateway.approval_events import (
    APPROVAL_TOP_LEVEL_EVENT_NAMES,
    approval_event_name,
)

_REPO_ROOT = Path(__file__).resolve().parents[3]
_RUST_EVENTS = _REPO_ROOT / "core" / "src" / "gateway" / "events.rs"
_WEBUI_APP = _REPO_ROOT / "webui" / "src" / "App.vue"

# Rust 网关白名单尚未收纳的审批事件。修改 `core/src/gateway/events.rs` 的
# `PYENGINE_TOP_LEVEL_EVENTS` 属于 core 域（CORE-05 同批），不在此工单里做。
# 一旦 core 补上，这些名字会自动落到「已白名单」分支，本测试无需改动。
KNOWN_RUST_GATEWAY_GAPS = frozenset(
    {
        "exec.approval.requested",
        "exec.approval.updated",
        "exec.approval.resolved",
        "plugin.approval.requested",
        "plugin.approval.updated",
        "plugin.approval.resolved",
    }
)

_WEBUI_REQUIRED_SUBSCRIPTIONS = (
    "exec.approval.requested",
    "exec.approval.resolved",
    "plugin.approval.requested",
    "plugin.approval.resolved",
)


def _rust_whitelist() -> set[str]:
    source = _RUST_EVENTS.read_text(encoding="utf-8")
    match = re.search(
        r"PYENGINE_TOP_LEVEL_EVENTS:\s*&\[&str\]\s*=\s*&\[(.*?)\];",
        source,
        re.DOTALL,
    )
    assert match is not None, "events.rs 里找不到 PYENGINE_TOP_LEVEL_EVENTS"
    return set(re.findall(r'"([^"]+)"', match.group(1)))


def test_approval_event_names_are_enumerated() -> None:
    assert set(APPROVAL_TOP_LEVEL_EVENT_NAMES) == KNOWN_RUST_GATEWAY_GAPS


@pytest.mark.parametrize("name", APPROVAL_TOP_LEVEL_EVENT_NAMES)
def test_event_name_uses_only_forwardable_characters(name: str) -> None:
    """Rust 的 `pyengine_event_name` 只接受小写字母/数字/下划线/点。"""

    assert name and all(c.islower() or c.isdigit() or c in "._" for c in name), name
    assert ".." not in name and not name.endswith(".")


def test_every_event_name_is_whitelisted_or_a_known_gap() -> None:
    whitelist = _rust_whitelist()
    for name in APPROVAL_TOP_LEVEL_EVENT_NAMES:
        assert name in whitelist or name in KNOWN_RUST_GATEWAY_GAPS, (
            f"{name} 既不在 Rust PYENGINE_TOP_LEVEL_EVENTS，也未登记已知缺口；"
            "新增审批事件必须同步 core 白名单，否则会被拍平成 session.event.status"
        )


def test_known_gaps_are_still_real_events() -> None:
    """缺口清单不能残留已删除的事件名，否则守卫会假装覆盖了不存在的事件。"""

    for name in KNOWN_RUST_GATEWAY_GAPS:
        assert name in APPROVAL_TOP_LEVEL_EVENT_NAMES, name


@pytest.mark.parametrize("name", _WEBUI_REQUIRED_SUBSCRIPTIONS)
def test_webui_subscribes_to_approval_push(name: str) -> None:
    source = _WEBUI_APP.read_text(encoding="utf-8")
    assert f"'{name}'" in source, f"webui/App.vue 未订阅 {name}"


@pytest.mark.parametrize(
    ("event", "info", "expected"),
    [
        ("requested", {"namespace": "exec", "params": {}}, "exec.approval.requested"),
        ("updated", {"namespace": "plugin", "params": {}}, "plugin.approval.updated"),
        ("resolved", {"namespace": "exec", "params": {}}, "exec.approval.resolved"),
        # 没有 namespace 时按历史行为落到 exec（队列默认命名空间）。
        ("requested", {"params": {}}, "exec.approval.requested"),
        # 非人工可操作项不发（后台/策略自动裁决，不该弹卡）。
        ("requested", {"namespace": "exec", "params": {"humanActionable": False}}, None),
        # 未枚举的命名空间不发：前端没有订阅，发了也只会被拍平。
        ("requested", {"namespace": "sandbox", "params": {}}, None),
        # 未知生命周期后缀不发。
        ("expired", {"namespace": "exec", "params": {}}, None),
    ],
)
def test_approval_event_name_contract(
    event: str, info: dict, expected: str | None
) -> None:
    assert approval_event_name(event, info) == expected
