"""三类产物的可执行检查器注册表。"""

from __future__ import annotations

from collections.abc import Callable
from pathlib import Path

from ..report import CheckerResult
from . import html, markdown, pptx

CHECKERS: dict[str, Callable[..., CheckerResult]] = {
    "html": html.check,
    "pptx": pptx.check,
    "markdown": markdown.check,
}

SUFFIX_TO_KIND: dict[str, str] = {
    ".html": "html",
    ".htm": "html",
    ".pptx": "pptx",
    ".md": "markdown",
    ".markdown": "markdown",
    ".mdx": "markdown",
}


def detect_kind(path: Path) -> str:
    suffix = Path(path).suffix.casefold()
    if suffix not in SUFFIX_TO_KIND:
        raise ValueError(
            f"不支持的产物类型：{suffix or '(无扩展名)'}；目前支持 {sorted(set(SUFFIX_TO_KIND))}"
        )
    return SUFFIX_TO_KIND[suffix]


__all__ = ["CHECKERS", "SUFFIX_TO_KIND", "detect_kind"]
