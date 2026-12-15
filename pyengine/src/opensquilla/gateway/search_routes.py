"""`/api/search/*` 路由：统一内容索引的 HTTP 面。

挂在侧车上（经 Rust 网关 `/api/*` 兜底代理同源可达），与制片台路由同口径：
同源校验、JSON 错误体、不在 GET 上做写操作。
"""

from __future__ import annotations

import json
import time
from datetime import datetime
from typing import Any

from starlette.applications import Starlette
from starlette.concurrency import run_in_threadpool
from starlette.requests import Request
from starlette.responses import JSONResponse
from starlette.routing import Route

from opensquilla.gateway.config import GatewayConfig
from opensquilla.gateway.content_index import ContentIndex
from opensquilla.gateway.origin_guard import (
    forbidden_origin_response,
    request_origin_allowed,
)


def _json(payload: Any, status: int = 200) -> JSONResponse:
    return JSONResponse(payload, status_code=status)


def _error(message: str, status: int = 400, **extra: Any) -> JSONResponse:
    return _json({"ok": False, "error": message, **extra}, status)


#: 单个请求体的硬上限：流式读入时超限即拒，不把整个 body 攒进内存。
MAX_BODY_BYTES = 16 * 1024 * 1024


def _parse_time(value: str | None) -> float | None:
    if value is None or not str(value).strip():
        return None
    raw = str(value).strip()
    try:
        return float(raw)
    except ValueError:
        pass
    for fmt in ("%Y-%m-%d", "%Y/%m/%d", "%Y-%m"):
        try:
            return time.mktime(datetime.strptime(raw, fmt).timetuple())
        except ValueError:
            continue
    raise ValueError(f"时间参数无法解析：{raw}（用 YYYY-MM-DD 或 epoch 秒）")


def register_search_routes(
    app: Starlette,
    *,
    config: GatewayConfig | None = None,
    index: ContentIndex | None = None,
) -> None:
    content_index = index or ContentIndex()

    def guarded(request: Request) -> JSONResponse | None:
        if not request_origin_allowed(request, config):
            return forbidden_origin_response()
        return None

    async def search(request: Request):  # type: ignore[no-untyped-def]
        blocked = guarded(request)
        if blocked is not None:
            return blocked
        params = request.query_params
        types = [item.strip() for item in (params.get("types") or "").split(",") if item.strip()]
        try:
            since = _parse_time(params.get("since"))
            until = _parse_time(params.get("until"))
            limit = int(params.get("limit") or 20)
            offset = int(params.get("offset") or 0)
        except (ValueError, TypeError) as exc:
            return _error(str(exc), 400)
        try:
            result = await run_in_threadpool(
                content_index.search,
                params.get("q") or "",
                types=types,
                project=(params.get("project") or "").strip() or None,
                since=since,
                until=until,
                limit=limit,
                offset=offset,
            )
        except Exception as exc:  # noqa: BLE001 — 索引坏掉要如实回错，不返回空结果冒充"没找到"
            return _error(f"检索失败：{type(exc).__name__}: {exc}", 500)
        return _json(result)

    async def stats(request: Request):  # type: ignore[no-untyped-def]
        blocked = guarded(request)
        if blocked is not None:
            return blocked
        try:
            result = await run_in_threadpool(content_index.stats)
        except Exception as exc:  # noqa: BLE001
            return _error(f"读取索引状态失败：{type(exc).__name__}: {exc}", 500)
        return _json(result)

    async def reindex(request: Request):  # type: ignore[no-untyped-def]
        blocked = guarded(request)
        if blocked is not None:
            return blocked
        declared = request.headers.get("content-length")
        if declared:
            try:
                declared_bytes = int(declared)
            except ValueError:
                return _error("Content-Length 非法", 400)
            if declared_bytes > MAX_BODY_BYTES:
                return _error(f"请求体超过 {MAX_BODY_BYTES} 字节上限", 413)
        chunks: list[bytes] = []
        total = 0
        async for chunk in request.stream():
            total += len(chunk)
            if total > MAX_BODY_BYTES:
                return _error(f"请求体超过 {MAX_BODY_BYTES} 字节上限", 413)
            chunks.append(chunk)
        try:
            payload = json.loads(b"".join(chunks) or b"{}")
            if not isinstance(payload, dict):
                payload = {}
        except (json.JSONDecodeError, UnicodeDecodeError):
            return _error("请求体必须是 JSON 对象", 400)
        try:
            result = await run_in_threadpool(content_index.build, full=bool(payload.get("full")))
        except Exception as exc:  # noqa: BLE001
            return _error(f"索引构建失败：{type(exc).__name__}: {exc}", 500)
        return _json({"ok": True, **result})

    app.router.routes.extend(
        [
            Route("/api/search", search, methods=["GET"]),
            Route("/api/search/stats", stats, methods=["GET"]),
            Route("/api/search/reindex", reindex, methods=["POST"]),
        ]
    )


__all__ = ["register_search_routes"]
