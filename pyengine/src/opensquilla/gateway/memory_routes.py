"""`/api/memory/*` 路由：Agent 记忆子系统的 HTTP 面。

写入必须带来源（`source.kind` + `source.ref`）；缺失时 400，不落"无来源记忆"。
同源校验与制片台/检索路由一致。
"""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any

from starlette.applications import Starlette
from starlette.concurrency import run_in_threadpool
from starlette.requests import Request
from starlette.responses import JSONResponse
from starlette.routing import Route

from opensquilla.gateway.config import GatewayConfig
from opensquilla.gateway.origin_guard import (
    forbidden_origin_response,
    request_origin_allowed,
)
from opensquilla.memory.agent_memory import AgentMemory


def _json(payload: Any, status: int = 200) -> JSONResponse:
    return JSONResponse(payload, status_code=status)


def _error(message: str, status: int = 400) -> JSONResponse:
    return _json({"ok": False, "error": message}, status)


#: 单个请求体的硬上限：流式读入时超限即拒，不把整个 body 攒进内存。
MAX_BODY_BYTES = 16 * 1024 * 1024


async def _read_json(request: Request) -> dict[str, Any] | JSONResponse:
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
    except (json.JSONDecodeError, UnicodeDecodeError):
        return _error("请求体必须是 JSON 对象", 400)
    if not isinstance(payload, dict):
        return _error("请求体必须是 JSON 对象", 400)
    return payload


def register_memory_routes(
    app: Starlette,
    *,
    config: GatewayConfig | None = None,
    memory: AgentMemory | None = None,
) -> None:
    store = memory or AgentMemory()

    def guarded(request: Request) -> JSONResponse | None:
        if not request_origin_allowed(request, config):
            return forbidden_origin_response()
        return None

    async def list_items(request: Request):  # type: ignore[no-untyped-def]
        blocked = guarded(request)
        if blocked is not None:
            return blocked
        params = request.query_params
        kinds = [item for item in (params.get("kinds") or "").split(",") if item]
        include = [item for item in (params.get("include") or "").split(",") if item]
        try:
            result = await run_in_threadpool(
                store.list_items,
                kinds=kinds or None,
                project=(params.get("project") or "").strip() or None,
                task_id=(params.get("taskId") or "").strip() or None,
                include=include,
                limit=int(params.get("limit") or 50),
                offset=int(params.get("offset") or 0),
            )
        except Exception as exc:  # noqa: BLE001
            return _error(f"读取记忆失败：{type(exc).__name__}: {exc}", 500)
        return _json(result)

    async def create_item(request: Request):  # type: ignore[no-untyped-def]
        blocked = guarded(request)
        if blocked is not None:
            return blocked
        payload = await _read_json(request)
        if isinstance(payload, JSONResponse):
            return payload
        source = payload.get("source") or {}
        if not isinstance(source, dict):
            return _error("source 必须是对象", 400)
        try:
            result = await run_in_threadpool(
                store.put,
                str(payload.get("kind") or ""),
                str(payload.get("title") or ""),
                str(payload.get("body") or ""),
                scope=str(payload.get("scope") or "global"),
                project=str(payload.get("project") or ""),
                task_id=str(payload.get("taskId") or ""),
                source_kind=str(source.get("kind") or ""),
                source_ref=str(source.get("ref") or ""),
                source_session=str(source.get("session") or ""),
                source_turn=str(source.get("turn") or ""),
                actor=str(payload.get("actor") or "user"),
                ttl_seconds=payload.get("ttlSeconds"),
                confidence=float(payload.get("confidence") or 0.7),
                tags=[str(item) for item in payload.get("tags") or []],
                pinned=bool(payload.get("pinned")),
                supersede=bool(payload.get("supersede")),
                reason=str(payload.get("reason") or ""),
            )
            item = await run_in_threadpool(store.get, result["id"])
        except (ValueError, TypeError) as exc:
            return _error(str(exc), 400)
        except Exception as exc:  # noqa: BLE001
            return _error(f"写入记忆失败：{type(exc).__name__}: {exc}", 500)
        return _json({"ok": True, **result, "item": item}, 201)

    async def get_item(request: Request):  # type: ignore[no-untyped-def]
        blocked = guarded(request)
        if blocked is not None:
            return blocked
        item_id = request.path_params["item_id"]
        try:
            result = await run_in_threadpool(store.get, item_id)
        except KeyError:
            return _error("记忆不存在", 404)
        except Exception as exc:  # noqa: BLE001
            return _error(f"读取记忆失败：{type(exc).__name__}: {exc}", 500)
        return _json({"ok": True, "item": result})

    async def update_item(request: Request):  # type: ignore[no-untyped-def]
        blocked = guarded(request)
        if blocked is not None:
            return blocked
        payload = await _read_json(request)
        if isinstance(payload, JSONResponse):
            return payload
        actor = str(payload.get("actor") or "").strip()
        reason = str(payload.get("reason") or "").strip()
        if not actor or not reason:
            return _error("更新记忆必须提供 actor 与 reason（谁、为什么改）", 400)
        try:
            result = await run_in_threadpool(
                store.update,
                request.path_params["item_id"],
                title=payload.get("title"),
                body=payload.get("body"),
                actor=actor,
                reason=reason,
                confidence=payload.get("confidence"),
            )
            item = await run_in_threadpool(store.get, request.path_params["item_id"])
        except KeyError:
            return _error("记忆不存在", 404)
        except (ValueError, TypeError) as exc:
            return _error(str(exc), 400)
        except Exception as exc:  # noqa: BLE001
            return _error(f"更新记忆失败：{type(exc).__name__}: {exc}", 500)
        return _json({"ok": True, **result, "item": item})

    async def search(request: Request):  # type: ignore[no-untyped-def]
        blocked = guarded(request)
        if blocked is not None:
            return blocked
        params = request.query_params
        kinds = [item for item in (params.get("kinds") or "").split(",") if item]
        try:
            result = await run_in_threadpool(
                store.search,
                params.get("q") or "",
                kinds=kinds or None,
                project=(params.get("project") or "").strip() or None,
                include_expired=(params.get("includeExpired") or "") == "1",
                limit=int(params.get("limit") or 20),
            )
        except Exception as exc:  # noqa: BLE001
            return _error(f"检索记忆失败：{type(exc).__name__}: {exc}", 500)
        return _json(result)

    async def sweep(request: Request):  # type: ignore[no-untyped-def]
        blocked = guarded(request)
        if blocked is not None:
            return blocked
        try:
            result = await run_in_threadpool(store.sweep)
        except Exception as exc:  # noqa: BLE001
            return _error(f"过期清理失败：{type(exc).__name__}: {exc}", 500)
        return _json(result)

    async def get_task(request: Request):  # type: ignore[no-untyped-def]
        blocked = guarded(request)
        if blocked is not None:
            return blocked
        try:
            state = await run_in_threadpool(store.get_task_state, request.path_params["task_id"])
        except Exception as exc:  # noqa: BLE001
            return _error(f"读取任务态失败：{type(exc).__name__}: {exc}", 500)
        if state is None:
            return _error("任务不存在", 404)
        changed = await run_in_threadpool(store.changed_files, request.path_params["task_id"])
        return _json({"ok": True, "task": state, "changedFiles": changed})

    async def put_task(request: Request):  # type: ignore[no-untyped-def]
        blocked = guarded(request)
        if blocked is not None:
            return blocked
        payload = await _read_json(request)
        if isinstance(payload, JSONResponse):
            return payload
        try:
            result = await run_in_threadpool(
                store.put_task_state,
                request.path_params["task_id"],
                project=str(payload.get("project") or ""),
                phase=str(payload.get("phase") or ""),
                summary=str(payload.get("summary") or ""),
                files=payload.get("files") or [],
                decisions=payload.get("decisions") or [],
                next_steps=payload.get("nextSteps") or [],
            )
        except (ValueError, TypeError) as exc:
            return _error(str(exc), 400)
        except Exception as exc:  # noqa: BLE001
            return _error(f"写入任务态失败：{type(exc).__name__}: {exc}", 500)
        return _json(result)

    async def context(request: Request):  # type: ignore[no-untyped-def]
        blocked = guarded(request)
        if blocked is not None:
            return blocked
        params = request.query_params
        task_id = (params.get("taskId") or "").strip()
        if not task_id:
            return _error("缺少 taskId", 400)
        try:
            result = await run_in_threadpool(
                store.context_for_task,
                task_id,
                budget_chars=int(params.get("budgetChars") or 8000),
                project=(params.get("project") or "").strip() or None,
            )
        except KeyError as exc:
            return _error(str(exc), 404)
        except Exception as exc:  # noqa: BLE001
            return _error(f"组装上下文失败：{type(exc).__name__}: {exc}", 500)
        return _json(result)

    async def build_graph(request: Request):  # type: ignore[no-untyped-def]
        blocked = guarded(request)
        if blocked is not None:
            return blocked
        payload = await _read_json(request)
        if isinstance(payload, JSONResponse):
            return payload
        project = str(payload.get("project") or "").strip()
        roots = [str(item) for item in payload.get("roots") or [] if str(item).strip()]
        if not project or not roots:
            return _error("需要 project 与 roots", 400)
        try:
            graph = await run_in_threadpool(
                store.build_code_graph,
                project,
                [Path(item) for item in roots],
                force=bool(payload.get("force")),
            )
        except Exception as exc:  # noqa: BLE001
            return _error(f"构建依赖图失败：{type(exc).__name__}: {exc}", 500)
        return _json({"ok": True, "project": project, "summary": graph["summary"]})

    async def impact(request: Request):  # type: ignore[no-untyped-def]
        blocked = guarded(request)
        if blocked is not None:
            return blocked
        params = request.query_params
        project = (params.get("project") or "").strip()
        path = (params.get("path") or "").strip()
        if not project or not path:
            return _error("需要 project 与 path", 400)
        try:
            result = await run_in_threadpool(
                store.impact, project, path, depth=int(params.get("depth") or 3)
            )
        except KeyError as exc:
            return _error(str(exc), 404)
        except Exception as exc:  # noqa: BLE001
            return _error(f"计算影响域失败：{type(exc).__name__}: {exc}", 500)
        return _json(result)

    async def stats(request: Request):  # type: ignore[no-untyped-def]
        blocked = guarded(request)
        if blocked is not None:
            return blocked
        try:
            result = await run_in_threadpool(store.stats)
        except Exception as exc:  # noqa: BLE001
            return _error(f"读取记忆状态失败：{type(exc).__name__}: {exc}", 500)
        return _json(result)

    app.router.routes.extend(
        [
            Route("/api/memory/items", list_items, methods=["GET"]),
            Route("/api/memory/items", create_item, methods=["POST"]),
            Route("/api/memory/items/{item_id}", get_item, methods=["GET"]),
            Route("/api/memory/items/{item_id}", update_item, methods=["PUT"]),
            Route("/api/memory/search", search, methods=["GET"]),
            Route("/api/memory/sweep", sweep, methods=["POST"]),
            Route("/api/memory/tasks/{task_id}", get_task, methods=["GET"]),
            Route("/api/memory/tasks/{task_id}", put_task, methods=["PUT"]),
            Route("/api/memory/context", context, methods=["GET"]),
            Route("/api/memory/graph", build_graph, methods=["POST"]),
            Route("/api/memory/impact", impact, methods=["GET"]),
            Route("/api/memory/stats", stats, methods=["GET"]),
        ]
    )


__all__ = ["register_memory_routes"]
