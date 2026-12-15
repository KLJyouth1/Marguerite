"""股票研究领域错误；不依赖 FastAPI，HTTP 状态仅作为后续接线建议。

错误码（稳定字符串）：
- INVALID_ARGUMENT / INVALID_SYMBOL / INVALID_DATE_RANGE / INVALID_BAR
- NO_DATA / DATA_SOURCE_ERROR / DATA_SOURCE_TIMEOUT / DATA_SOURCE_HTTP_ERROR
- DATA_SOURCE_BAD_RESPONSE / DATA_SOURCE_PAYLOAD_TOO_LARGE
- LOOKAHEAD_DETECTED / BACKTEST_INSUFFICIENT_DATA
- PAPER_ACCOUNT_NOT_FOUND(404) / PAPER_FORBIDDEN(403) / PAPER_ORDER_NOT_FOUND(404)
- PAPER_ORDER_NOT_CANCELLABLE(409) / INSUFFICIENT_FUNDS(409)
- INSUFFICIENT_POSITION(409) / LIMIT_PRICE_VIOLATION(422)
- IDEMPOTENCY_KEY_REQUIRED(422) / IDEMPOTENCY_CONFLICT(409)
- PAPER_ACCOUNT_EXISTS(409) / PAPER_STATE_CONFLICT(409)
"""

from __future__ import annotations

from typing import Any


class ResearchError(Exception):
    """领域错误基类。``status_code`` 供后续 API 层映射，不代表本模块依赖 HTTP。"""

    code = "RESEARCH_ERROR"
    status_code = 422

    def __init__(self, message: str, *, details: dict[str, Any] | None = None) -> None:
        super().__init__(message)
        self.message = message
        self.details = details or {}

    def to_dict(self) -> dict[str, Any]:
        return {"error": {"code": self.code, "message": self.message, "details": self.details}}


class InvalidArgument(ResearchError):
    code = "INVALID_ARGUMENT"
    status_code = 422


class InvalidSymbol(InvalidArgument):
    code = "INVALID_SYMBOL"


class InvalidDateRange(InvalidArgument):
    code = "INVALID_DATE_RANGE"


class InvalidBar(InvalidArgument):
    code = "INVALID_BAR"


class NoData(ResearchError):
    code = "NO_DATA"
    status_code = 404


class DataSourceError(ResearchError):
    code = "DATA_SOURCE_ERROR"
    status_code = 502

    def __init__(
        self,
        message: str,
        *,
        source: str = "",
        reason: str | None = None,
        details: dict[str, Any] | None = None,
    ) -> None:
        merged = dict(details or {})
        if source:
            merged["source"] = source
        super().__init__(message, details=merged)
        if reason:
            self.code = f"DATA_SOURCE_{reason}"


class LookaheadDetected(ResearchError):
    code = "LOOKAHEAD_DETECTED"
    status_code = 422


class BacktestInsufficientData(ResearchError):
    code = "BACKTEST_INSUFFICIENT_DATA"
    status_code = 422


class PaperError(ResearchError):
    code = "PAPER_STATE_CONFLICT"
    status_code = 409


class PaperNotFound(PaperError):
    code = "PAPER_ACCOUNT_NOT_FOUND"
    status_code = 404


class PaperOrderNotFound(PaperError):
    code = "PAPER_ORDER_NOT_FOUND"
    status_code = 404


class PaperForbidden(PaperError):
    code = "PAPER_FORBIDDEN"
    status_code = 403


class PaperOrderNotCancellable(PaperError):
    code = "PAPER_ORDER_NOT_CANCELLABLE"


class InsufficientFunds(PaperError):
    code = "INSUFFICIENT_FUNDS"


class InsufficientPosition(PaperError):
    code = "INSUFFICIENT_POSITION"


class LimitPriceViolation(PaperError):
    code = "LIMIT_PRICE_VIOLATION"
    status_code = 422


class IdempotencyKeyRequired(PaperError):
    code = "IDEMPOTENCY_KEY_REQUIRED"
    status_code = 422


class IdempotencyConflict(PaperError):
    code = "IDEMPOTENCY_CONFLICT"


class PaperAccountExists(PaperError):
    code = "PAPER_ACCOUNT_EXISTS"
