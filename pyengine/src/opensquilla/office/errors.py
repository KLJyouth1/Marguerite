"""Office 生成错误：带错误码、定位与修复建议。

「不许静默」在这里落成结构：任何失败都必须带一个稳定的 ``code``（前端可分支）、
一句人话 ``message``（用户能看懂）和 ``remedy``（下一步该做什么）。
"""

from __future__ import annotations

from typing import Any

#: 稳定的错误码。前端/工具层按这些码分支，不要按 message 文本匹配。
CODE_INVALID_SPEC = "INVALID_SPEC"
CODE_INVALID_BLOCK = "INVALID_BLOCK"
CODE_UNSUPPORTED_FORMAT = "UNSUPPORTED_FORMAT"
CODE_MISSING_FONT = "MISSING_FONT"
CODE_IMAGE_NOT_FOUND = "IMAGE_NOT_FOUND"
CODE_IMAGE_UNREADABLE = "IMAGE_UNREADABLE"
CODE_CHART_INVALID = "CHART_INVALID"
CODE_TOO_MANY_COLUMNS = "TOO_MANY_COLUMNS"
CODE_EMPTY_CONTENT = "EMPTY_CONTENT"
CODE_MISSING_DEPENDENCY = "MISSING_DEPENDENCY"
CODE_WRITE_FAILED = "WRITE_FAILED"

#: 这些码都是「调用方给的内容/路径不对」，不是生成器故障。
#: 模型读错误时会先判断「工具坏了没有」——不写清这句，它会转去手写 python-pptx 兜底。
PARAMETER_CODES = frozenset(
    {
        CODE_INVALID_SPEC,
        CODE_INVALID_BLOCK,
        CODE_CHART_INVALID,
        CODE_TOO_MANY_COLUMNS,
        CODE_IMAGE_NOT_FOUND,
        CODE_IMAGE_UNREADABLE,
        CODE_UNSUPPORTED_FORMAT,
        CODE_EMPTY_CONTENT,
    }
)
PARAMETER_PREFIX = "参数不合法，不是工具故障："


class OfficeRenderError(Exception):
    """一次生成过程中的可解释失败。

    Attributes:
        code: 稳定错误码（见模块常量）。
        message: 面向用户的一句话说明。
        remedy: 可执行的修复建议（不要写「请检查输入」这种空话）。
        details: 结构化上下文（块序号、路径、缺失字体名等）。
    """

    def __init__(
        self,
        code: str,
        message: str,
        *,
        remedy: str = "",
        details: dict[str, Any] | None = None,
    ) -> None:
        super().__init__(message)
        self.code = code
        self.message = message
        self.remedy = remedy
        self.details = details or {}

    def to_payload(self) -> dict[str, Any]:
        """序列化为前端/工具层可直接展示的结构。

        参数类错误在 ``error`` 前加一句「参数不合法，不是工具故障」，并在 ``example``
        里给一个最小正确示例——目标是让模型改参数重试，而不是改去手写代码。
        """

        message = self.message
        if self.code in PARAMETER_CODES and not message.startswith(PARAMETER_PREFIX):
            message = f"{PARAMETER_PREFIX}{message}"
        payload: dict[str, Any] = {
            "ok": False,
            "code": self.code,
            "error": message,
            "remedy": self.remedy,
            "details": self.details,
        }
        example = self.details.get("example") if isinstance(self.details, dict) else None
        if example:
            payload["example"] = example
        return payload

    def __str__(self) -> str:
        if self.remedy:
            return f"{self.message}（{self.remedy}）"
        return self.message


def block_error(index: int, message: str, *, remedy: str = "", **details: Any) -> OfficeRenderError:
    """构造一条带块序号的块级错误。"""

    payload = {"blockIndex": index, **details}
    return OfficeRenderError(
        CODE_INVALID_BLOCK,
        f"第 {index + 1} 块：{message}",
        remedy=remedy,
        details=payload,
    )
