# ruff: noqa: UP040
# Cython 3.3.1 原生编译不接受 PEP 695 `type` 别名，本模块保留 TypeAlias 写法。
"""Typed launch contracts shared by chat entrypoints and frontends."""

from __future__ import annotations

from dataclasses import dataclass
from typing import TypeAlias

from opensquilla.cli.chat.frontend import ChatCommandLauncher, ChatSessionRunner

ChatCommandRunner: TypeAlias = ChatSessionRunner


@dataclass(frozen=True)
class ChatCommandRequest:
    model: str
    session_id: str
    standalone: bool
    workspace: str
    workspace_strict: bool | None
    timeout: float | None
    ui: str | None = None


@dataclass(frozen=True)
class ChatCommandLaunchOverrides:
    launch_chat: ChatCommandLauncher | None = None
    standalone_runner: ChatSessionRunner | None = None
    gateway_runner: ChatSessionRunner | None = None
