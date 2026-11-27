"""PY-05：侧车审批补 `unavailable` 取值，与 Rust 裁决形状对齐。

修复前侧车只有 approved / denied / expired 三种 resolution，于是「根本没人
能审批」只能被记成 expired（用户以为是自己没来得及点）。现在网关注入
「当前是否有持审批 scope 的连接」探针，超时收尾据此记 `unavailable`。
未接线时保持旧语义（expired），避免测试/独立队列行为漂移。
"""

from __future__ import annotations

from pathlib import Path

from opensquilla.application.approval_queue import (
    RESOLUTION_EXPIRED,
    RESOLUTION_UNAVAILABLE,
    ApprovalQueue,
)
from opensquilla.application.approval_rpc import approval_status_rpc_payload
from opensquilla.gateway.approval_events import build_approval_event_payload


def _queue(tmp_path: Path) -> ApprovalQueue:
    return ApprovalQueue(db_path=str(tmp_path / "approval_queue.sqlite"))


def test_expiry_without_channel_marks_unavailable(tmp_path: Path) -> None:
    queue = _queue(tmp_path)
    queue.set_channel_availability_probe(lambda: False)
    approval_id = queue.request(namespace="exec", params={"toolName": "shell"})

    assert queue.expire_pending(approval_id) is True

    status = queue.status(approval_id)
    assert status["resolved"] is True
    assert status["approved"] is False
    assert status["resolution"] == RESOLUTION_UNAVAILABLE

    # RPC 线格式把 resolution 原样透出，前端不必为 unavailable 改字段。
    payload = approval_status_rpc_payload(queue, approval_id, "prompt")
    assert payload["resolution"] == RESOLUTION_UNAVAILABLE


def test_expiry_with_channel_keeps_expired(tmp_path: Path) -> None:
    queue = _queue(tmp_path)
    queue.set_channel_availability_probe(lambda: True)
    approval_id = queue.request(namespace="exec", params={"toolName": "shell"})

    queue.expire_pending(approval_id)

    assert queue.status(approval_id)["resolution"] == RESOLUTION_EXPIRED


def test_unwired_queue_keeps_legacy_expired(tmp_path: Path) -> None:
    """未接线的队列（测试、独立进程）不能被误标成 unavailable。"""

    queue = _queue(tmp_path)
    approval_id = queue.request(namespace="exec", params={"toolName": "shell"})

    queue.expire_pending(approval_id)

    assert queue.status(approval_id)["resolution"] == RESOLUTION_EXPIRED


def test_probe_failure_falls_back_to_expired(tmp_path: Path) -> None:
    """探针抛错时按旧语义收尾，不能把「未知」说成「不可用」。"""

    queue = _queue(tmp_path)

    def _boom() -> bool:
        raise RuntimeError("registry unavailable")

    queue.set_channel_availability_probe(_boom)
    approval_id = queue.request(namespace="exec", params={"toolName": "shell"})

    queue.expire_pending(approval_id)

    assert queue.status(approval_id)["resolution"] == RESOLUTION_EXPIRED


def test_resolved_event_payload_carries_unavailable(tmp_path: Path) -> None:
    """审批卡读的是事件 payload，resolution 必须一路带到推送里。"""

    queue = _queue(tmp_path)
    queue.set_channel_availability_probe(lambda: False)
    approval_id = queue.request(namespace="exec", params={"toolName": "shell"})
    queue.expire_pending(approval_id)

    payload = build_approval_event_payload(queue.status(approval_id))

    assert payload["approved"] is False
    assert payload["resolution"] == RESOLUTION_UNAVAILABLE
    assert payload["session_key"] == ""
