"""Marguerite 超脑 A5 追踪器：X-Request-Id 贯穿 + 采样 + 脱敏。

设计依据：``~/workspace/marguerite-superbrain/design.md`` §4 A5、§3。
Nginx 用 ``$request_id`` 生成 ``X-Request-Id``（配置片段见本路 REPORT.md，
不猜测仓库里的 nginx 配置路径）；本中间件把该 ID 贯穿到后端日志与审计事件。

约定：
- 追踪数据只存服务器本地，不外发。
- PII 脱敏复用 Guardian ``audit.redact()``（``server/app/guardian/audit.py``），
  本模块不自造脱敏规则；日志只记方法 / 路径 / 状态码 / 耗时，
  绝不记请求头、请求体与响应体（那里可能有密钥与完整个人数据）。
- 错误（HTTP 状态码 >= 400）100% 采样；成功请求低采样，默认 5%，
  可在 1%–10% 之间调；超出范围的配置直接拒绝，不静默钳制。
- 只借 OpenTelemetry 的 trace/span 概念做最小实现，不引入全套 OTEL 服务。
"""

from __future__ import annotations

import contextvars
import logging
import random
import uuid
from typing import Optional

from starlette.middleware.base import BaseHTTPMiddleware
from starlette.requests import Request
from starlette.responses import Response

try:  # 仓库内标准路径：server/app/superbrain/tracing.py -> ..guardian.audit
    from ..guardian.audit import redact
except ImportError:  # 备用绝对路径（包以顶层 server 挂载时）
    from server.app.guardian.audit import redact  # type: ignore[no-redef]

__all__ = [
    "REQUEST_ID_HEADER",
    "RequestTracingMiddleware",
    "Sampler",
    "build_log_record",
    "get_request_id",
    "new_request_id",
    "resolve_request_id",
    "set_request_id",
]

REQUEST_ID_HEADER = "X-Request-Id"

logger = logging.getLogger("superbrain.tracing")

# 当前请求的 trace ID，供同一请求内的日志与审计事件复用。
_request_id_var: contextvars.ContextVar[str] = contextvars.ContextVar(
    "superbrain_request_id", default=""
)


def new_request_id() -> str:
    """生成一个新的 request ID（uuid4 hex，不含任何用户信息）。"""
    return uuid.uuid4().hex


def resolve_request_id(headers) -> str:
    """取上游传来的 X-Request-Id；没有或为空白时生成一个新的。

    ``headers`` 只需支持 ``.get(name)``（Starlette Headers 与 dict 均可）。
    上游值原样透传、不做改写，保证 Nginx 日志与后端日志能对上同一 ID。
    """
    incoming = headers.get(REQUEST_ID_HEADER) if headers is not None else None
    if incoming and str(incoming).strip():
        return str(incoming).strip()
    return new_request_id()


def set_request_id(request_id: str) -> None:
    _request_id_var.set(request_id)


def get_request_id() -> str:
    """取当前请求的 request ID；中间件之外调用时返回空串，不编造 ID。"""
    return _request_id_var.get()


class Sampler:
    """采样器：错误 100% 采样，成功请求按配置比例采样。

    ``success_rate`` 只能在 0.01–0.10（含）之间，即设计定的 1%–10%；
    范围外直接抛错，部署配错时宁可启动失败也不静默跑错采样率。
    """

    MIN_SUCCESS_RATE = 0.01
    MAX_SUCCESS_RATE = 0.10

    def __init__(self, success_rate: float = 0.05,
                 rng: Optional[random.Random] = None) -> None:
        if not self.MIN_SUCCESS_RATE <= success_rate <= self.MAX_SUCCESS_RATE:
            raise ValueError(
                f"成功请求采样率须在 {self.MIN_SUCCESS_RATE}–{self.MAX_SUCCESS_RATE}"
                f" 之间，收到 {success_rate!r}")
        self.success_rate = success_rate
        self._rng = rng or random.Random()

    def should_sample(self, status_code: int,
                      sample_value: Optional[float] = None) -> bool:
        """是否采样这条请求。``sample_value`` 供测试注入确定性抽样值；
        不传时用内部 RNG 抽一个 [0, 1) 的值。"""
        if status_code >= 400:
            return True  # 错误 100% 采样
        value = self._rng.random() if sample_value is None else sample_value
        return value < self.success_rate


def build_log_record(*, request_id: str, method: str, path: str,
                     status_code: int, duration_ms: float) -> dict:
    """拼一条追踪日志记录。路径先过 ``audit.redact()`` 再记；
    只含路由事实，不含任何请求载荷。"""
    return {
        "request_id": request_id,
        "method": method,
        "path": redact(path),
        "status_code": status_code,
        "duration_ms": round(duration_ms, 3),
    }


class RequestTracingMiddleware(BaseHTTPMiddleware):
    """FastAPI/Starlette 中间件：贯穿 X-Request-Id 并按采样率记追踪日志。

    用法（在后端建 app 处挂载，顺序放在最外层以便覆盖全部路由）::

        from server.app.superbrain.tracing import RequestTracingMiddleware
        app.add_middleware(RequestTracingMiddleware, success_rate=0.05)

    审计事件要带同一个 request ID 时，在审计写入处读
    ``get_request_id()`` 填入 ``run_id``/``task_id`` 关联字段即可；
    本中间件不直接写审计日志（审计写入归 Guardian AuditLog 管）。
    """

    def __init__(self, app, success_rate: float = 0.05,
                 rng: Optional[random.Random] = None) -> None:
        super().__init__(app)
        self.sampler = Sampler(success_rate=success_rate, rng=rng)

    async def dispatch(self, request: Request, call_next) -> Response:
        import time

        request_id = resolve_request_id(request.headers)
        set_request_id(request_id)
        # 让下游处理函数也能从 request.state 读到同一个 ID。
        request.state.request_id = request_id
        started = time.monotonic()
        try:
            response = await call_next(request)
        except Exception:
            # 未被路由捕获的异常也按 500 采样记一条，再原样抛出，
            # 不吞异常、不改错误语义。
            duration_ms = (time.monotonic() - started) * 1000.0
            logger.info("request trace: %s",
                        build_log_record(request_id=request_id,
                                         method=request.method,
                                         path=request.url.path,
                                         status_code=500,
                                         duration_ms=duration_ms))
            raise
        duration_ms = (time.monotonic() - started) * 1000.0
        response.headers[REQUEST_ID_HEADER] = request_id
        if self.sampler.should_sample(response.status_code):
            logger.info("request trace: %s",
                        build_log_record(request_id=request_id,
                                         method=request.method,
                                         path=request.url.path,
                                         status_code=response.status_code,
                                         duration_ms=duration_ms))
        return response
