"""可由主会话既有 ``ApiError`` 异常处理器转换的领域错误。"""

from __future__ import annotations

from app.errors import ApiError

HTTP_UNPROCESSABLE_ENTITY = 422
HTTP_TOO_MANY_REQUESTS = 429


class MCPError(ApiError):
    """兼容现有统一错误响应，同时携带可选 HTTP 头/机器可读详情。"""

    def __init__(
        self,
        status_code: int,
        code: str,
        message: str,
        *,
        extra: dict | None = None,
    ) -> None:
        super().__init__(status_code, code, message)
        self.extra = dict(extra or {})
