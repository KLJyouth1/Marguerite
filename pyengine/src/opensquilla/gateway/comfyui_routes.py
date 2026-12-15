"""HTTP routes for ComfyUI endpoints, workflow validation and Studio jobs."""

from __future__ import annotations

import json
import logging
from collections.abc import Callable
from typing import Any

from starlette.applications import Starlette
from starlette.requests import Request
from starlette.responses import JSONResponse
from starlette.routing import Route

from opensquilla.gateway.comfyui_client import (
    ComfyClient,
    ComfyClientError,
    redact_payload,
)
from opensquilla.gateway.comfyui_jobs import ComfyJobService
from opensquilla.gateway.comfyui_store import EndpointStore
from opensquilla.gateway.comfyui_workflow import WorkflowError

logger = logging.getLogger(__name__)

MAX_REQUEST_BYTES = 16 * 1024 * 1024


def capability_descriptor() -> dict[str, Any]:
    """Machine-readable discovery for the later Task 15 UI (no UI work here)."""

    return {
        "available": True,
        "adapter": "pyengine.gateway.comfyui",
        "apiFormat": "prompt-api-object",
        "authTypes": ["none", "bearer", "basic", "api_key"],
        "features": [
            "system_stats",
            "object_info",
            "prompt",
            "queue",
            "history",
            "view",
            "cancel",
            "workflow_hash",
            "parameter_mapping",
            "output_node_selection",
            "asset_sha256",
        ],
        "defaultMaxDownloadBytes": 256 * 1024 * 1024,
        "remoteHttpPolicy": "https-required-except-loopback-or-explicit-trusted-network",
        "realGenerationVerified": False,
        "verificationNote": (
            "本地 HTTP 协议契约桩可验证协议；真实 ComfyUI 模型生成未验证（unverified）"
        ),
    }


def _json(payload: Any, status: int = 200) -> JSONResponse:
    return JSONResponse(payload, status_code=status)


def _error(exc: Exception) -> JSONResponse:
    if isinstance(exc, ComfyClientError):
        return _json(
            {"ok": False, "error": exc.code, "message": exc.message, **exc.to_payload()},
            exc.status_code or 400,
        )
    if isinstance(exc, WorkflowError):
        return _json(
            {
                "ok": False,
                "error": exc.code,
                "message": exc.message,
                "details": exc.details,
            },
            400,
        )
    logger.error("comfyui route internal failure: %s", type(exc).__name__)
    return _json(
        {
            "ok": False,
            "error": "COMFY_ROUTE_ERROR",
            "message": f"ComfyUI 路由内部错误（{type(exc).__name__}），详见侧车日志",
        },
        500,
    )


async def _body(request: Request) -> dict[str, Any]:
    content_length = request.headers.get("content-length")
    if content_length:
        try:
            if int(content_length) > MAX_REQUEST_BYTES:
                raise ComfyClientError(
                    "COMFY_REQUEST_TOO_LARGE", "请求体超过 16 MiB", status_code=413
                )
        except ValueError as exc:
            raise ComfyClientError("COMFY_REQUEST_INVALID", "Content-Length 非法") from exc
    chunks: list[bytes] = []
    total = 0
    async for chunk in request.stream():
        total += len(chunk)
        if total > MAX_REQUEST_BYTES:
            raise ComfyClientError(
                "COMFY_REQUEST_TOO_LARGE", "请求体超过 16 MiB", status_code=413
            )
        chunks.append(chunk)
    raw = b"".join(chunks)
    try:
        data = json.loads(raw or b"{}")
    except (UnicodeDecodeError, json.JSONDecodeError) as exc:
        raise ComfyClientError("COMFY_REQUEST_JSON_INVALID", "请求体必须是合法 JSON") from exc
    if not isinstance(data, dict):
        raise ComfyClientError("COMFY_REQUEST_INVALID", "请求 JSON 顶层必须是对象")
    return data


def register_comfyui_routes(
    app: Starlette,
    *,
    config: Any,
    studio_store: Any,
    guarded: Callable[[Request], JSONResponse | None],
    ensure_canvas: Callable[[dict[str, Any], str | None, dict[str, Any]], None],
    set_shot_status: Callable[[dict[str, Any], str | None, str], None],
    set_workflow: Callable[[dict[str, Any], str | None, str, str, str], None],
    job_service: ComfyJobService | None = None,
) -> ComfyJobService:
    endpoints = EndpointStore(studio_store.root / "comfyui")
    jobs = job_service or ComfyJobService(
        studio_store,
        endpoints,
        ensure_canvas=ensure_canvas,
        set_shot_status=set_shot_status,
        set_workflow=set_workflow,
    )
    jobs.recover_interrupted()

    def blocked(request: Request) -> JSONResponse | None:
        return guarded(request)

    def project_exists(project_id: str) -> None:
        from opensquilla.gateway.studio import StudioValidationError

        try:
            studio_store.load(project_id)
        except FileNotFoundError as exc:
            raise ComfyClientError(
                "COMFY_PROJECT_NOT_FOUND", "项目不存在", status_code=404
            ) from exc
        except StudioValidationError as exc:
            raise ComfyClientError("COMFY_PROJECT_INVALID", exc.errors[0], status_code=400) from exc

    async def endpoint_collection(request: Request) -> JSONResponse:
        denied = blocked(request)
        if denied is not None:
            return denied
        try:
            if request.method == "GET":
                return _json({"ok": True, "endpoints": endpoints.list_public()})
            body = await _body(request)
            endpoint = await endpoints.upsert_async(body)
            return _json({"ok": True, "endpoint": endpoints.public_view(endpoint)}, 201)
        except Exception as exc:  # noqa: BLE001 - route boundary maps known errors
            return _error(exc)

    async def endpoint_detail(request: Request) -> JSONResponse:
        denied = blocked(request)
        if denied is not None:
            return denied
        endpoint_id = request.path_params["endpoint_id"]
        try:
            if request.method == "DELETE":
                await endpoints.delete(endpoint_id)
                return _json({"ok": True, "deleted": endpoint_id})
            body = await _body(request)
            endpoint = await endpoints.upsert_async(body, endpoint_id=endpoint_id)
            return _json({"ok": True, "endpoint": endpoints.public_view(endpoint)})
        except Exception as exc:  # noqa: BLE001
            return _error(exc)

    async def endpoint_test(request: Request) -> JSONResponse:
        denied = blocked(request)
        if denied is not None:
            return denied
        endpoint_id = request.path_params["endpoint_id"]
        try:
            # Optional unsaved probe body lets an operator test baseUrl/auth
            # before persisting; an empty body tests the stored endpoint.
            probe = await _body(request) if request.headers.get("content-length") else {}
            stored = endpoints.get(endpoint_id)
            if probe:
                resolved_stored = endpoints.with_secret(stored)
                endpoint = {**resolved_stored, **probe}
                if isinstance(probe.get("auth"), dict):
                    auth = {**resolved_stored.get("auth", {}), **probe["auth"]}
                    if probe["auth"].get("secret") == "[redacted]":
                        auth["secret"] = resolved_stored.get("auth", {}).get("secret", "")
                    endpoint["auth"] = auth
            else:
                endpoint = stored
            if not endpoint.get("enabled", True):
                raise ComfyClientError("COMFY_ENDPOINT_DISABLED", "端点已停用", status_code=409)
            resolved = endpoints.with_secret(endpoint)
            async with ComfyClient(resolved) as client:
                diagnostic = await client.test_connection()
            if not probe:
                await endpoints.record_diagnostic(endpoint_id, diagnostic)
            return _json({"ok": True, "diagnostic": diagnostic})
        except Exception as exc:  # noqa: BLE001
            payload = exc.to_payload() if isinstance(exc, ComfyClientError) else {
                "code": "COMFY_TEST_FAILED",
                "message": f"连接测试失败（{type(exc).__name__}）",
            }
            payload["ok"] = False
            if not probe:
                try:
                    await endpoints.record_diagnostic(endpoint_id, payload)
                except Exception as diagnostic_exc:  # noqa: BLE001
                    logger.warning(
                        "comfyui diagnostic write failed: %s",
                        type(diagnostic_exc).__name__,
                    )
            return _error(exc)

    async def endpoint_object_info(request: Request) -> JSONResponse:
        denied = blocked(request)
        if denied is not None:
            return denied
        endpoint_id = request.path_params["endpoint_id"]
        try:
            endpoint = endpoints.get(endpoint_id)
            async with ComfyClient(endpoints.with_secret(endpoint)) as client:
                info = await client.object_info()
                safe_info = redact_payload(info, client.secrets)
            nodes = [
                {
                    "classType": class_type,
                    "category": raw.get("category") if isinstance(raw, dict) else None,
                    "outputNode": bool(raw.get("output_node")) if isinstance(raw, dict) else False,
                    "input": raw.get("input") if isinstance(raw, dict) else None,
                }
                for class_type, raw in sorted(safe_info.items())
                if isinstance(raw, dict)
            ]
            return _json({"ok": True, "objectInfo": safe_info, "nodes": nodes})
        except Exception as exc:  # noqa: BLE001
            return _error(exc)

    async def validate(request: Request) -> JSONResponse:
        denied = blocked(request)
        if denied is not None:
            return denied
        try:
            body = await _body(request)
            endpoint_id = str(body.get("endpointId") or "")
            endpoint = endpoints.get(endpoint_id)
            async with ComfyClient(endpoints.with_secret(endpoint)) as client:
                info = await client.object_info()
            prepared = jobs.validate(endpoint, info, body)
            return _json(
                {
                    "ok": True,
                    "workflowHash": prepared["workflowHash"],
                    "effectiveWorkflowHash": prepared["effectiveWorkflowHash"],
                    "parameterMapping": prepared["parameterMapping"],
                    "outputNodeIds": prepared["outputNodeIds"],
                    "outputCandidates": prepared["outputCandidates"],
                    "outputSelectionSource": prepared["outputSelectionSource"],
                    # 回显应用映射后的 API prompt 供用户确认；不含端点鉴权。
                    "workflow": prepared["workflow"],
                }
            )
        except Exception as exc:  # noqa: BLE001
            return _error(exc)

    async def project_jobs(request: Request) -> JSONResponse:
        denied = blocked(request)
        if denied is not None:
            return denied
        project_id = request.path_params["project_id"]
        try:
            project_exists(project_id)
            if request.method == "GET":
                project = studio_store.load(project_id)
                items = [
                    job
                    for job in project.get("jobs") or []
                    if isinstance(job, dict) and job.get("provider") == "comfyui"
                ]
                return _json({"ok": True, "jobs": list(reversed(items))})
            body = await _body(request)
            endpoint_id = str(body.get("endpointId") or "")
            endpoint = endpoints.get(endpoint_id)
            if not endpoint.get("enabled", True):
                raise ComfyClientError("COMFY_ENDPOINT_DISABLED", "端点已停用", status_code=409)
            async with ComfyClient(endpoints.with_secret(endpoint)) as client:
                info = await client.object_info()
            prepared = jobs.validate(endpoint, info, body)
            job, _endpoint = await jobs.create_job(project_id, body, prepared=prepared)
            jobs.start(project_id, str(job["id"]), prepared=prepared)
            return _json({"ok": True, "job": job}, 202)
        except Exception as exc:  # noqa: BLE001
            return _error(exc)

    async def project_job_detail(request: Request) -> JSONResponse:
        denied = blocked(request)
        if denied is not None:
            return denied
        project_id = request.path_params["project_id"]
        job_id = request.path_params["job_id"]
        try:
            return _json({"ok": True, "job": jobs.get_job_or_project_error(project_id, job_id)})
        except Exception as exc:  # noqa: BLE001
            return _error(exc)

    async def project_job_history(request: Request) -> JSONResponse:
        denied = blocked(request)
        if denied is not None:
            return denied
        project_id = request.path_params["project_id"]
        job_id = request.path_params["job_id"]
        try:
            job = jobs.get_job_or_project_error(project_id, job_id)
            prompt_id = str(job.get("promptId") or "")
            if not prompt_id:
                raise ComfyClientError(
                    "COMFY_PROMPT_NOT_SUBMITTED", "任务还没有 promptId", status_code=409
                )
            endpoint = endpoints.get(
                str((job.get("comfyui") or {}).get("endpointId") or "")
            )
            async with ComfyClient(endpoints.with_secret(endpoint)) as client:
                history = await client.history(prompt_id)
                safe_history = redact_payload(history, client.secrets)
            return _json(
                {
                    "ok": True,
                    "promptId": prompt_id,
                    "endpointId": endpoint.get("id"),
                    "history": safe_history,
                }
            )
        except Exception as exc:  # noqa: BLE001
            return _error(exc)

    async def project_job_sync(request: Request) -> JSONResponse:
        denied = blocked(request)
        if denied is not None:
            return denied
        project_id = request.path_params["project_id"]
        job_id = request.path_params["job_id"]
        try:
            body = await _body(request) if request.headers.get("content-length") else {}
            force = bool(body.get("force")) if body else False
            job = jobs.get_job_or_project_error(project_id, job_id)
            if not job.get("promptId"):
                raise ComfyClientError(
                    "COMFY_PROMPT_NOT_SUBMITTED",
                    "任务还没有 promptId，无法同步远端状态",
                    status_code=409,
                )
            if not force and job.get("status") in {"succeeded", "failed", "cancelled"}:
                return _json({"ok": True, "job": job, "terminal": True, "changed": False})
            terminal = await jobs.sync_once(project_id, job_id, force=force)
            fresh = jobs.get_job_or_project_error(project_id, job_id)
            return _json({"ok": True, "job": fresh, "terminal": terminal, "changed": True})
        except Exception as exc:  # noqa: BLE001
            return _error(exc)

    async def project_job_cancel(request: Request) -> JSONResponse:
        denied = blocked(request)
        if denied is not None:
            return denied
        project_id = request.path_params["project_id"]
        job_id = request.path_params["job_id"]
        try:
            body = await _body(request) if request.headers.get("content-length") else {}
            interrupt_running = bool(body.get("interruptRunning")) if body else False
            if interrupt_running:
                # Persist the explicit acknowledgement before invoking the
                # instance-global /interrupt operation.
                await jobs._update(project_id, job_id, interruptRunning=True)
            job = await jobs.request_cancel(
                project_id, job_id, interrupt_running=interrupt_running
            )
            return _json({"ok": True, "job": job})
        except Exception as exc:  # noqa: BLE001
            return _error(exc)

    app.router.routes.extend(
        [
            Route("/api/studio/comfyui/endpoints", endpoint_collection, methods=["GET", "POST"]),
            Route(
                "/api/studio/comfyui/endpoints/{endpoint_id}",
                endpoint_detail,
                methods=["PATCH", "DELETE"],
            ),
            Route(
                "/api/studio/comfyui/endpoints/{endpoint_id}/test",
                endpoint_test,
                methods=["POST"],
            ),
            Route(
                "/api/studio/comfyui/endpoints/{endpoint_id}/object_info",
                endpoint_object_info,
                methods=["GET"],
            ),
            Route("/api/studio/comfyui/workflows/validate", validate, methods=["POST"]),
            Route(
                "/api/studio/projects/{project_id}/comfyui/jobs",
                project_jobs,
                methods=["GET", "POST"],
            ),
            Route(
                "/api/studio/projects/{project_id}/comfyui/jobs/{job_id}",
                project_job_detail,
                methods=["GET"],
            ),
            Route(
                "/api/studio/projects/{project_id}/comfyui/jobs/{job_id}/history",
                project_job_history,
                methods=["GET"],
            ),
            Route(
                "/api/studio/projects/{project_id}/comfyui/jobs/{job_id}/sync",
                project_job_sync,
                methods=["POST"],
            ),
            Route(
                "/api/studio/projects/{project_id}/comfyui/jobs/{job_id}/cancel",
                project_job_cancel,
                methods=["POST"],
            ),
        ]
    )
    return jobs
