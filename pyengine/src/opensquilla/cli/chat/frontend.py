# ruff: noqa: UP040
# Cython 3.3.1 原生编译不接受 PEP 695 `type` 别名，本模块保留 TypeAlias 写法。
"""Frontend-neutral chat command contracts."""

from __future__ import annotations

from collections.abc import Callable, Coroutine
from typing import Any, Protocol, TypeAlias

from opensquilla.cli.chat.output import ChatOutputHandle

# PEP 695 `type` aliases are not supported by Cython 3.3.1; the TypeAlias form
# is the semantically equivalent pre-695 spelling.
ChatSessionRunner: TypeAlias = Callable[..., Coroutine[Any, Any, None]]
ChatCommandLauncher: TypeAlias = Callable[..., None]


class ChatSessionHandle(Protocol):
    @property
    def session_key(self) -> str | None: ...

    @property
    def model(self) -> str | None: ...

    def output(self) -> ChatOutputHandle | None: ...
