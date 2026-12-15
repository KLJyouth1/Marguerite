"""ComfyUI submission, queue/history reconciliation and Studio asset write-back.

A job becomes ``succeeded`` only after history reports success, every selected
output file passes size/type checks, bytes are hashed, and asset records are
committed to the owning Studio project.  Polling is idempotent by
``(prompt_id, node, filename, subfolder, type)``.
"""

from __future__ import annotations

import asyncio
import hashlib
import json
import logging
import os
import time
import uuid
from collections.abc import Callable, Mapping
from pathlib import Path
from typing import Any

import httpx

from opensquilla.gateway.comfyui_client import (
    DEFAULT_MAX_DOWNLOAD_BYTES,
    ComfyClient,
    ComfyClientError,
    prompt_id_is_valid,
    redact_payload,
)
from opensquilla.gateway.comfyui_store import EndpointStore
from opensquilla.gateway.comfyui_workflow import (
    WorkflowError,
    extract_output_files,
    validate_workflow,
)

logger = logging.getLogger(__name__)

RAW_EVIDENCE_LIMIT = 512 * 1024
DEFAULT_POLL_INTERVAL_SEC = 1.0
DEFAULT_JOB_TIMEOUT_SEC = 3600.0
MAX_JOB_TIMEOUT_SEC = 86400.0
MAX_OUTPUT_FILES = 32
_ASSET_EXTENSIONS = {
    "image": {".png", ".jpg", ".jpeg", ".webp", ".gif"},
    "video": {".mp4", ".webm", ".mov"},
    "audio": {".wav", ".mp3", ".flac", ".ogg"},
}


def _now_iso() -> str:
    return time.strftime("%Y-%m-%dT%H:%M:%S%z")


def _new_job_id() -> str:
    return f"jb_{uuid.uuid4().hex[:10]}"


def _find_job(project: Mapping[str, Any], job_id: str) -> dict[str, Any] | None:
    for job in project.get("jobs") or []:
        if isinstance(job, dict) and job.get("id") == job_id and job.get("provider") == "comfyui":
            return job
    return None


def _safe_text(message: str, secrets: list[str] | None = None) -> str:
    return str(redact_payload(message[:2000], secrets or []))


def _bounded_raw(value: Any, secrets: list[str]) -> dict[str, Any]:
    safe = redact_payload(value, secrets)
    encoded = json.dumps(safe, ensure_ascii=False, sort_keys=True, default=str).encode("utf-8")
    if len(encoded) <= RAW_EVIDENCE_LIMIT:
        return {"truncated": False, "data": safe}
    return {
        "truncated": True,
        "limitBytes": RAW_EVIDENCE_LIMIT,
        "sha256": hashlib.sha256(encoded).hexdigest(),
        "note": "原始 queue/history 超过项目证据上限；仅保留哈希与已提取状态，未伪造完整响应",
    }


def _history_progress(entry: Mapping[str, Any]) -> dict[str, Any]:
    status = entry.get("status")
    messages = status.get("messages") if isinstance(status, Mapping) else None
    latest: Mapping[str, Any] | None = None
    if isinstance(messages, list):
        for message in messages:
            if not isinstance(message, list) or len(message) < 2:
                continue
            if message[0] not in {"progress", "execution_progress"}:
                continue
            data = message[1]
            if isinstance(data, Mapping) and isinstance(data.get("value"), int):
                latest = data
    if latest is None:
        return {"value": None, "max": None, "percent": None, "source": "not-reported"}
    maximum = latest.get("max")
    value = latest.get("value")
    percent = None
    if isinstance(maximum, int) and maximum > 0:
        percent = min(99, max(0, int(value * 100 / maximum)))
    return {
        "value": value,
        "max": maximum if isinstance(maximum, int) else None,
        "percent": percent,
        "source": "history.status.messages.progress",
    }


def _history_error(entry: Mapping[str, Any]) -> tuple[str, str, bool]:
    status = entry.get("status")
    messages = status.get("messages") if isinstance(status, Mapping) else None
    interrupted = False
    errors: list[Any] = []
    if isinstance(messages, list):
        for message in messages:
            if not isinstance(message, list) or len(message) < 2:
                continue
            if message[0] in {"execution_interrupted", "execution_cancelled"}:
                interrupted = True
            if message[0] in {"execution_error", "execution_interrupted"}:
                errors.append(message[1])
    status_str = str(status.get("status_str") or "").lower() if isinstance(status, Mapping) else ""
    if status_str not in {"error", "failed"} and not errors and not interrupted:
        return "", "", False
    detail = json.dumps(errors or status, ensure_ascii=False, default=str)[:2000]
    return (
        "COMFY_PROMPT_INTERRUPTED" if interrupted else "COMFY_PROMPT_FAILED",
        "ComfyUI 已中断任务" if interrupted else f"ComfyUI 执行失败：{detail}",
        interrupted,
    )


def _history_succeeded(entry: Mapping[str, Any]) -> bool:
    status = entry.get("status")
    if not isinstance(status, Mapping):
        return False
    if status.get("completed") is True:
        return True
    return str(status.get("status_str") or "").lower() == "success"


def sniff_media(blob: bytes, filename: str, content_type: str) -> tuple[str, str]:
    """Return ``(kind, extension)`` after checking bytes, not only the filename."""

    if blob.startswith(b"\x89PNG\r\n\x1a\n"):
        return "image", ".png"
    if blob.startswith(b"\xff\xd8\xff"):
        return "image", ".jpg"
    if len(blob) >= 12 and blob[:4] == b"RIFF" and blob[8:12] == b"WEBP":
        return "image", ".webp"
    if blob.startswith((b"GIF87a", b"GIF89a")):
        return "image", ".gif"
    if len(blob) >= 12 and blob[4:8] == b"ftyp":
        brand = blob[8:12]
        if brand in {b"qt  "}:
            return "video", ".mov"
        return "video", ".mp4"
    if blob.startswith(b"\x1a\x45\xdf\xa3"):
        return "video", ".webm"
    if len(blob) >= 12 and blob[:4] == b"RIFF" and blob[8:12] == b"WAVE":
        return "audio", ".wav"
    if blob.startswith(b"fLaC"):
        return "audio", ".flac"
    if blob.startswith(b"OggS"):
        return "audio", ".ogg"
    if blob.startswith(b"ID3") or (len(blob) >= 2 and blob[0] == 0xFF and blob[1] & 0xE0 == 0xE0):
        return "audio", ".mp3"

    suffix = Path(filename).suffix.lower()
    expected_kind = next(
        (kind for kind, extensions in _ASSET_EXTENSIONS.items() if suffix in extensions), ""
    )
    raise ComfyClientError(
        "COMFY_OUTPUT_TYPE_REJECTED",
        "产物文件签名与允许的图片/视频/音频类型不符，未登记 ready 资产",
        details={
            "filename": Path(filename).name,
            "declaredContentType": content_type[:100],
            "expectedKind": expected_kind or "unknown",
        },
    )


class ComfyJobService:
    def __init__(
        self,
        store: Any,
        endpoints: EndpointStore,
        *,
        transport: httpx.AsyncBaseTransport | None = None,
        poll_interval_sec: float = DEFAULT_POLL_INTERVAL_SEC,
        max_download_bytes: int = DEFAULT_MAX_DOWNLOAD_BYTES,
        ensure_canvas: Callable[[dict[str, Any], str | None, dict[str, Any]], None] | None = None,
        set_shot_status: Callable[[dict[str, Any], str | None, str], None] | None = None,
        set_workflow: Callable[[dict[str, Any], str | None, str, str, str], None] | None = None,
    ) -> None:
        self.store = store
        self.endpoints = endpoints
        self.transport = transport
        self.poll_interval_sec = poll_interval_sec
        self.max_download_bytes = max_download_bytes
        self.ensure_canvas = ensure_canvas
        self.set_shot_status = set_shot_status
        self.set_workflow = set_workflow
        self.tasks: dict[str, asyncio.Task[None]] = {}
        self._deadlines: dict[str, float] = {}
        self._missing_polls: dict[str, int] = {}
        self._cancel_wait: dict[str, bool] = {}
        self._cancel_absent: dict[str, int] = {}
        self._download_locks: dict[str, asyncio.Lock] = {}

    # -- lifecycle ----------------------------------------------------------
    def start(
        self, project_id: str, job_id: str, *, prepared: dict[str, Any] | None = None
    ) -> None:
        task = asyncio.create_task(self._run(project_id, job_id, prepared=prepared))
        self.tasks[job_id] = task
        task.add_done_callback(lambda _task: self.tasks.pop(job_id, None))

    def recover_interrupted(self) -> int:
        recovered = 0
        for path in sorted(self.store.projects.glob("st_*.json")):
            try:
                project = self.store.load(path.stem)
            except Exception as exc:  # noqa: BLE001 - same recovery boundary as Studio jobs
                logger.warning("comfyui recovery skipped %s: %s", path, exc)
                continue
            changed = False
            for job in project.get("jobs") or []:
                if (
                    isinstance(job, dict)
                    and job.get("provider") == "comfyui"
                    and job.get("status") in {"queued", "running", "submitting", "cancelling"}
                ):
                    job.update(
                        status="interrupted",
                        errorCode="COMFY_JOB_INTERRUPTED",
                        errorMessage=(
                            "进程重启：ComfyUI 任务状态未知；"
                            "可用 promptId 显式同步/恢复，不会自动重新提交"
                        ),
                        resumable=bool(job.get("promptId")),
                        updatedAt=_now_iso(),
                    )
                    if job.get("shotId"):
                        if self.set_shot_status:
                            self.set_shot_status(project, job["shotId"], "failed")
                        if self.set_workflow:
                            self.set_workflow(
                                project,
                                job["shotId"],
                                "generate",
                                "failed",
                                "COMFY_JOB_INTERRUPTED: 进程重启，远端状态待同步",
                            )
                    changed = True
                    recovered += 1
            if changed:
                project["revision"] = int(project.get("revision") or 0) + 1
                self.store.save(project)
        return recovered

    def get_project(self, project_id: str) -> dict[str, Any]:
        return self.store.load(project_id)

    def get_job(self, project_id: str, job_id: str) -> dict[str, Any]:
        project = self.store.load(project_id)
        job = _find_job(project, job_id)
        if job is None:
            raise ComfyClientError("COMFY_JOB_NOT_FOUND", "ComfyUI 任务不存在", status_code=404)
        return job

    def get_job_or_project_error(self, project_id: str, job_id: str) -> dict[str, Any]:
        try:
            return self.get_job(project_id, job_id)
        except FileNotFoundError as exc:
            raise ComfyClientError(
                "COMFY_PROJECT_NOT_FOUND", "项目不存在", status_code=404
            ) from exc

    async def _mutate(
        self, project_id: str, job_id: str, update: Callable[[dict[str, Any]], None]
    ) -> dict[str, Any] | None:
        async with self.store.lock(project_id):
            try:
                project = self.store.load(project_id)
            except FileNotFoundError:
                return None
            job = _find_job(project, job_id)
            if job is None:
                return None
            update(job)
            job["updatedAt"] = _now_iso()
            project["revision"] = int(project.get("revision") or 0) + 1
            self.store.save(project)
            return job

    async def _update(self, project_id: str, job_id: str, **fields: Any) -> None:
        def apply(job: dict[str, Any]) -> None:
            job.update(fields)

        await self._mutate(project_id, job_id, apply)

    async def _log(self, project_id: str, job_id: str, message: str) -> None:
        def apply(job: dict[str, Any]) -> None:
            logs = job.setdefault("log", [])
            logs.append({"at": _now_iso(), "message": message[:1000]})
            del logs[:-40]

        await self._mutate(project_id, job_id, apply)

    async def _fail(
        self,
        project_id: str,
        job_id: str,
        code: str,
        message: str,
        *,
        details: dict[str, Any] | None = None,
        status: str = "failed",
    ) -> None:
        # Shot/workflow callbacks need the whole project, so use a separate
        # whole-project mutation instead of hiding them in a job-only updater.
        async with self.store.lock(project_id):
            try:
                project = self.store.load(project_id)
            except FileNotFoundError:
                return
            job = _find_job(project, job_id)
            if job is None or job.get("status") in {"succeeded", "cancelled", "failed"}:
                return
            secrets = list((details or {}).pop("_secrets", []) or [])
            safe_message = _safe_text(message, secrets)
            job.update(
                status=status,
                errorCode=code,
                errorMessage=safe_message,
                error=redact_payload(details or {}, secrets),
                finishedAt=_now_iso(),
                updatedAt=_now_iso(),
            )
            logs = job.setdefault("log", [])
            logs.append({"at": _now_iso(), "message": f"{code}: {safe_message[:800]}"})
            del logs[:-40]
            if job.get("shotId"):
                if self.set_shot_status:
                    self.set_shot_status(project, job["shotId"], "failed")
                if self.set_workflow:
                    self.set_workflow(
                        project, job["shotId"], "generate", "failed", f"{code}: {message[:300]}"
                    )
            project["revision"] = int(project.get("revision") or 0) + 1
            self.store.save(project)

    # -- creation/submission ------------------------------------------------
    def validate(
        self, endpoint: dict[str, Any], object_info: dict[str, Any], body: Mapping[str, Any]
    ) -> dict[str, Any]:
        prepared = validate_workflow(
            body.get("workflow"),
            object_info=object_info,
            parameter_mapping=body.get("parameterMapping"),
            prompt_text=str(body.get("prompt") or ""),
            output_node_ids=body.get("outputNodeIds"),
        )
        prepared["endpointUpdatedAt"] = endpoint.get("updatedAt") or ""
        return prepared

    async def create_job(
        self, project_id: str, body: Mapping[str, Any], *, prepared: dict[str, Any]
    ) -> tuple[dict[str, Any], dict[str, Any]]:
        async with self.store.lock(project_id):
            project = self.store.load(project_id)
            shot_id = str(body.get("shotId") or "")
            version_id = str(body.get("promptVersionId") or "")
            if shot_id:
                shot = next(
                    (
                        item
                        for item in project.get("shots") or []
                        if item.get("id") == shot_id
                    ),
                    None,
                )
                if shot is None:
                    raise ComfyClientError("COMFY_SHOT_NOT_FOUND", "镜头不存在", status_code=404)
                if version_id and not any(
                    version.get("id") == version_id for version in shot.get("promptVersions") or []
                ):
                    raise ComfyClientError(
                        "COMFY_PROMPT_VERSION_NOT_FOUND", "提示词版本不属于该镜头", status_code=400
                    )
            endpoint_id = str(body.get("endpointId") or "")
            endpoint = self.endpoints.get(endpoint_id)
            if not endpoint.get("enabled", True):
                raise ComfyClientError("COMFY_ENDPOINT_DISABLED", "端点已停用", status_code=409)
            if "shotId" in body and not isinstance(body.get("shotId"), str):
                raise ComfyClientError("COMFY_SHOT_INVALID", "shotId 必须是字符串")
            if "promptVersionId" in body and not isinstance(
                body.get("promptVersionId"), str
            ):
                raise ComfyClientError(
                    "COMFY_PROMPT_VERSION_INVALID", "promptVersionId 必须是字符串"
                )
            timeout = body.get("jobTimeoutSec", DEFAULT_JOB_TIMEOUT_SEC)
            if isinstance(timeout, bool) or not isinstance(timeout, (int, float)):
                raise ComfyClientError("COMFY_JOB_TIMEOUT_INVALID", "jobTimeoutSec 必须是数字")
            if not 30 <= float(timeout) <= MAX_JOB_TIMEOUT_SEC:
                raise ComfyClientError(
                    "COMFY_JOB_TIMEOUT_INVALID", "jobTimeoutSec 必须在 30–86400 秒之间"
                )
            job = {
                "id": _new_job_id(),
                "provider": "comfyui",
                "kind": "comfyui_workflow",
                "shotId": shot_id or None,
                "promptVersionId": version_id or None,
                "prompt": str(body.get("prompt") or "")[:20000],
                "status": "queued",
                "progress": 0,
                "progressSource": "local:accepted-before-prompt-id",
                "attempts": 1,
                "promptId": None,
                "upstreamTaskId": None,
                "artifactId": None,
                "assetIds": [],
                "errorCode": "",
                "errorMessage": "",
                "cancelRequested": False,
                "createdAt": _now_iso(),
                "updatedAt": _now_iso(),
                "log": [{"at": _now_iso(), "message": "ComfyUI 任务已创建，等待校验并提交"}],
                "comfyui": {
                    "endpointId": endpoint_id,
                    "endpointName": endpoint.get("name"),
                    "baseUrl": endpoint.get("baseUrl"),
                    "endpointUpdatedAt": prepared.get("endpointUpdatedAt"),
                    "workflowHash": prepared["workflowHash"],
                    "effectiveWorkflowHash": prepared["effectiveWorkflowHash"],
                    "parameterMapping": prepared["parameterMapping"],
                    "outputNodeIds": prepared["outputNodeIds"],
                    "outputCandidates": prepared["outputCandidates"],
                    "outputSelectionSource": prepared["outputSelectionSource"],
                    "workflow": prepared["workflow"],
                    "remoteStatus": "created",
                    "queuePosition": None,
                    "raw": None,
                },
            }
            project.setdefault("jobs", []).append(job)
            if shot_id:
                if self.set_shot_status:
                    self.set_shot_status(project, shot_id, "generating")
                if self.set_workflow:
                    self.set_workflow(project, shot_id, "generate", "running", "")
            project["revision"] = int(project.get("revision") or 0) + 1
            self.store.save(project)
        self._deadlines[job["id"]] = time.monotonic() + float(timeout)
        return job, endpoint

    def _client(self, endpoint: dict[str, Any]) -> ComfyClient:
        resolved = self.endpoints.with_secret(endpoint)
        return ComfyClient(
            resolved, transport=self.transport, max_download_bytes=self.max_download_bytes
        )

    async def _run(
        self, project_id: str, job_id: str, *, prepared: dict[str, Any] | None = None
    ) -> None:
        try:
            project = self.store.load(project_id)
            job = _find_job(project, job_id)
            if job is None:
                return
            endpoint = self.endpoints.get(str((job.get("comfyui") or {}).get("endpointId") or ""))
            if (
                prepared is not None
                and prepared.get("endpointUpdatedAt")
                and endpoint.get("updatedAt") != prepared["endpointUpdatedAt"]
            ):
                raise ComfyClientError(
                    "COMFY_ENDPOINT_CHANGED",
                    "端点配置在工作流校验后已变化；为避免把密钥/地址提交到另一配置，已停止，请重新校验并创建任务",
                )
            async with self._client(endpoint) as client:
                if prepared is None:
                    # Only explicit recovery callers use this branch.  The
                    # submission route always supplies the validated snapshot.
                    info = await client.object_info()
                    prepared = self.validate(endpoint, info, job)
                await self._update(
                    project_id,
                    job_id,
                    comfyui={
                        **(job.get("comfyui") or {}),
                        "endpointName": endpoint.get("name"),
                        "baseUrl": endpoint.get("baseUrl"),
                        "workflowHash": prepared["workflowHash"],
                        "effectiveWorkflowHash": prepared["effectiveWorkflowHash"],
                        "parameterMapping": prepared["parameterMapping"],
                        "outputNodeIds": prepared["outputNodeIds"],
                        "outputCandidates": prepared["outputCandidates"],
                        "outputSelectionSource": prepared["outputSelectionSource"],
                    },
                )
                current = self.get_job(project_id, job_id)
                if current.get("cancelRequested"):
                    await self._cancel_before_submit(project_id, job_id)
                    return
                await self._update(project_id, job_id, status="submitting")
                submitted = await client.submit_prompt(prepared["workflow"])
                prompt_id = str(submitted["prompt_id"])
                if not prompt_id_is_valid(prompt_id):
                    raise ComfyClientError("COMFY_PROMPT_ID_INVALID", "prompt_id 非法")
                await self._update(
                    project_id,
                    job_id,
                    status="queued",
                    promptId=prompt_id,
                    upstreamTaskId=prompt_id,
                    submittedAt=_now_iso(),
                    submitResponse=_bounded_raw(submitted, client.secrets),
                )
                await self._log(project_id, job_id, f"已提交 prompt_id={prompt_id}")
                current = self.get_job(project_id, job_id)
                if current.get("cancelRequested"):
                    await self._request_remote_cancel(
                        client,
                        project_id,
                        job_id,
                        current,
                        interrupt_running=bool(current.get("interruptRunning")),
                    )
                while True:
                    await asyncio.sleep(self.poll_interval_sec)
                    terminal = await self.sync_once(project_id, job_id, client=client)
                    if terminal:
                        return
        except asyncio.CancelledError:
            await self._fail(
                project_id, job_id, "COMFY_LOCAL_CANCELLED", "本地后台任务停止；远端状态需显式同步",
                status="interrupted",
            )
            raise
        except (ComfyClientError, WorkflowError) as exc:
            if isinstance(exc, WorkflowError):
                code = exc.code
                message = exc.message
                details = dict(exc.details)
            else:
                code = exc.code
                message = exc.message
                details = dict(exc.details)
            details["_secrets"] = client.secrets if "client" in locals() else []
            try:
                latest = self.get_job(project_id, job_id)
            except ComfyClientError:
                latest = None
            uncertain_submit = isinstance(exc, ComfyClientError) and (
                exc.code in {"COMFY_TIMEOUT", "COMFY_NETWORK_ERROR"}
                or (exc.status_code is not None and exc.status_code >= 500)
            )
            if latest is not None and latest.get("status") == "submitting" and uncertain_submit:
                code = "COMFY_SUBMIT_UNKNOWN"
                message = (
                    f"/prompt 提交阶段失败（原错误 {code}）；是否已创建远端 prompt 未知。"
                    "不会自动重提，请在 ComfyUI 队列/历史核对后用已有 promptId 同步"
                )
                details["originalCode"] = exc.code if isinstance(exc, ComfyClientError) else code
            await self._fail(project_id, job_id, code, message, details=details)
        except Exception as exc:  # noqa: BLE001 - background failure must be visible
            # Do not use logger.exception here: an unexpected exception's
            # traceback/text could contain an upstream credential.
            logger.error("comfyui background job %s failed: %s", job_id, type(exc).__name__)
            await self._fail(
                project_id,
                job_id,
                "COMFY_SERVICE_ERROR",
                f"ComfyUI 后台任务内部错误（{type(exc).__name__}），详见侧车日志",
            )

    async def _cancel_before_submit(self, project_id: str, job_id: str) -> None:
        await self._fail(
            project_id,
            job_id,
            "COMFY_CANCELLED_BEFORE_SUBMIT",
            "任务在提交前已取消，未调用 /prompt",
            status="cancelled",
        )

    async def _request_remote_cancel(
        self,
        client: ComfyClient,
        project_id: str,
        job_id: str,
        job: dict[str, Any],
        *,
        interrupt_running: bool = False,
    ) -> None:
        prompt_id = str(job.get("promptId") or "")
        queue = await client.queue()
        running, pending = self._queue_entries(queue, prompt_id)
        if not running and not pending:
            # History is authoritative if the prompt already finished; sync_once
            # will collect it rather than falsely declaring cancellation.
            return
        if pending is not None:
            await client.delete_from_queue(prompt_id)
            self._cancel_wait[job_id] = False
            await self._update(
                project_id, job_id, status="cancelling", cancelRemoteRequestedAt=_now_iso()
            )
            return
        if running is not None and not interrupt_running:
            # /interrupt is instance-global and has no prompt_id parameter.
            # Require explicit operator acknowledgement before affecting other
            # prompts that may share this ComfyUI instance.
            await self._update(
                project_id,
                job_id,
                status="running",
                cancelRequested=True,
                cancelRequiresGlobalInterrupt=True,
                cancelMessage=(
                    "该 prompt 正在运行；ComfyUI /interrupt 会中断实例当前任务。"
                    "确认影响后，以 interruptRunning=true 再次请求取消"
                ),
            )
            return
        # Re-read immediately before the global interrupt and verify the same
        # prompt is still running.  This narrows (but cannot atomically remove)
        # the instance-wide race inherent in ComfyUI's /interrupt API.
        latest_queue = await client.queue()
        latest_running, _latest_pending = self._queue_entries(latest_queue, prompt_id)
        if latest_running is None:
            return
        await client.interrupt()
        self._cancel_wait[job_id] = True
        await self._update(
            project_id,
            job_id,
            status="cancelling",
            cancelRequiresGlobalInterrupt=False,
            cancelRemoteRequestedAt=_now_iso(),
        )

    async def request_cancel(
        self, project_id: str, job_id: str, *, interrupt_running: bool = False
    ) -> dict[str, Any]:
        job = self.get_job_or_project_error(project_id, job_id)
        if job.get("status") in {"succeeded", "failed", "cancelled"}:
            return job
        await self._update(project_id, job_id, cancelRequested=True)
        prompt_id = str(job.get("promptId") or "")
        if not prompt_id:
            return self.get_job(project_id, job_id)
        endpoint = self.endpoints.get(str((job.get("comfyui") or {}).get("endpointId") or ""))
        async with self._client(endpoint) as client:
            current = self.get_job(project_id, job_id)
            await self._request_remote_cancel(
                client,
                project_id,
                job_id,
                current,
                interrupt_running=interrupt_running,
            )
            return self.get_job(project_id, job_id)

    # -- queue/history ------------------------------------------------------
    @staticmethod
    def _queue_entries(
        queue: Mapping[str, Any], prompt_id: str
    ) -> tuple[dict[str, Any] | None, dict[str, Any] | None]:
        def find(rows: Any) -> dict[str, Any] | None:
            if not isinstance(rows, list):
                return None
            for index, row in enumerate(rows):
                if isinstance(row, list) and len(row) >= 2 and str(row[1]) == prompt_id:
                    return {"index": index, "raw": row}
                if isinstance(row, Mapping) and str(row.get("prompt_id")) == prompt_id:
                    return {"index": index, "raw": row}
            return None

        return find(queue.get("queue_running")), find(queue.get("queue_pending"))

    async def sync_once(
        self,
        project_id: str,
        job_id: str,
        *,
        client: ComfyClient | None = None,
        force: bool = False,
    ) -> bool:
        """Poll once; return True when a terminal state was persisted.

        ``force`` re-checks an already failed/interrupted prompt.  It never
        resubmits and never duplicates a committed output file.
        """

        job = self.get_job(project_id, job_id)
        if job.get("status") == "succeeded":
            return True
        if job.get("status") in {"failed", "cancelled"} and not force:
            return True
        prompt_id = str(job.get("promptId") or "")
        if not prompt_id:
            return False
        endpoint = self.endpoints.get(str((job.get("comfyui") or {}).get("endpointId") or ""))
        if client is None:
            async with self._client(endpoint) as owned:
                return await self.sync_once(project_id, job_id, client=owned, force=force)

        if force and job.get("status") in {"failed", "cancelled", "interrupted"}:
            await self._update(
                project_id,
                job_id,
                status="running",
                errorCode="",
                errorMessage="",
                finishedAt=None,
                syncAttemptedAt=_now_iso(),
            )
            self._missing_polls[job_id] = 0
            job = self.get_job(project_id, job_id)

        deadline = self._deadlines.get(job_id)
        if not force and deadline is not None and time.monotonic() > deadline:
            await self._fail(
                project_id,
                job_id,
                "COMFY_JOB_TIMEOUT",
                "超过本任务的 jobTimeoutSec；未登记产物，远端可能仍在运行，可稍后显式同步",
                details={"promptId": prompt_id},
            )
            return True

        history = await client.history(prompt_id)
        queue = await client.queue()
        running, pending = self._queue_entries(queue, prompt_id)
        raw = _bounded_raw(
            {"queue": queue, "history": {prompt_id: history} if history else None},
            client.secrets,
        )
        comfy = dict(job.get("comfyui") or {})
        comfy["raw"] = raw
        comfy["lastCheckedAt"] = _now_iso()

        if history is not None:
            code, message, interrupted = _history_error(history)
            if code:
                await self._fail(
                    project_id,
                    job_id,
                    code,
                    message,
                    details={
                        "history": redact_payload(history, client.secrets),
                        "_secrets": client.secrets,
                    },
                    status="cancelled" if interrupted and job.get("cancelRequested") else "failed",
                )
                return True
            progress = _history_progress(history)
            if not _history_succeeded(history):
                await self._update(
                    project_id,
                    job_id,
                    status="running",
                    comfyui=comfy,
                    remoteProgress=progress,
                    progress=progress.get("percent"),
                    progressSource=progress.get("source"),
                )
                return False
            output_ids = [str(x) for x in comfy.get("outputNodeIds") or []]
            files = extract_output_files(history, output_ids)
            if not files:
                await self._fail(
                    project_id,
                    job_id,
                    "COMFY_OUTPUT_MISSING",
                    "ComfyUI 历史报告完成，但所选输出节点没有允许下载的媒体文件；未登记 ready",
                    details={"history": redact_payload(history, client.secrets)},
                )
                return True
            try:
                await self._download_and_complete(
                    client, project_id, job_id, history, files, progress, raw
                )
            except ComfyClientError as exc:
                await self._fail(
                    project_id,
                    job_id,
                    exc.code,
                    exc.message,
                    details={**exc.details, "_secrets": client.secrets},
                )
                return True
            return True

        if running is not None:
            if (
                job.get("cancelRequested")
                and self._cancel_wait.get(job_id) is False
                and not job.get("interruptRunning")
            ):
                self._cancel_wait.pop(job_id, None)
                await self._update(
                    project_id,
                    job_id,
                    status="running",
                    cancelRequiresGlobalInterrupt=True,
                    cancelMessage=(
                        "prompt 已开始运行；需要再次确认允许 ComfyUI /interrupt "
                        "影响实例当前任务"
                    ),
                    comfyui=comfy,
                )
                return False
            comfy.update(remoteStatus="running", queuePosition=None)
            await self._update(
                project_id,
                job_id,
                status="cancelling" if self._cancel_wait.get(job_id) else "running",
                comfyui=comfy,
                progress=None,
                progressSource="queue:running;value-not-reported",
            )
            self._missing_polls[job_id] = 0
            return False
        if pending is not None:
            if job.get("cancelRequested") and self._cancel_wait.get(job_id) is False:
                # Delete can be eventually consistent in a multi-worker queue.
                await client.delete_from_queue(prompt_id)
                await self._update(project_id, job_id, status="cancelling", comfyui=comfy)
                return False
            position = int(pending["index"]) + 1
            comfy.update(remoteStatus="pending", queuePosition=position)
            await self._update(
                project_id,
                job_id,
                status="queued",
                comfyui=comfy,
                progress=0,
                progressSource="queue:pending",
                queuePosition=position,
            )
            self._missing_polls[job_id] = 0
            return False

        missing = self._missing_polls.get(job_id, 0) + 1
        self._missing_polls[job_id] = missing
        if job.get("cancelRequested") and self._cancel_wait.get(job_id) is False:
            # Running/pending branches above re-check phase before counting
            # absence; here both queue lists are empty and history is absent.
            if history is None:
                absent = self._cancel_absent.get(job_id, 0) + 1
                self._cancel_absent[job_id] = absent
                if absent >= 2:
                    await self._fail(
                        project_id,
                        job_id,
                        "COMFY_CANCELLED",
                        "等待队列删除后连续两次 queue/history 均无此 prompt，确认已取消",
                        status="cancelled",
                    )
                    return True
                comfy.update(remoteStatus="cancel-delete-observed;confirming-absence")
                await self._update(project_id, job_id, comfyui=comfy)
                return False
        if job.get("status") == "cancelling":
            comfy.update(remoteStatus="cancelling;history-pending")
            await self._update(project_id, job_id, comfyui=comfy)
        else:
            comfy.update(remoteStatus="not-in-queue-or-history", missingPolls=missing)
            await self._update(project_id, job_id, comfyui=comfy)
        threshold = max(3, int(30 / max(self.poll_interval_sec, 0.05)))
        if missing >= threshold:
            await self._fail(
                project_id,
                job_id,
                "COMFY_PROMPT_LOST",
                "连续多次轮询均不在队列/历史中；无法确认执行结果，"
                "未登记产物。可检查端点或稍后用 promptId 同步",
                details={"promptId": prompt_id, "missingPolls": missing},
            )
            return True
        return False

    # -- download and asset commit -----------------------------------------
    async def _download_and_complete(
        self,
        client: ComfyClient,
        project_id: str,
        job_id: str,
        history: Mapping[str, Any],
        files: list[dict[str, Any]],
        progress: Mapping[str, Any],
        raw: dict[str, Any],
    ) -> None:
        lock = self._download_locks.setdefault(job_id, asyncio.Lock())
        async with lock:
            await self._download_and_complete_locked(
                client, project_id, job_id, history, files, progress, raw
            )

    async def _download_and_complete_locked(
        self,
        client: ComfyClient,
        project_id: str,
        job_id: str,
        history: Mapping[str, Any],
        files: list[dict[str, Any]],
        progress: Mapping[str, Any],
        raw: dict[str, Any],
    ) -> None:
        if len(files) > MAX_OUTPUT_FILES:
            raise ComfyClientError(
                "COMFY_OUTPUT_COUNT_LIMIT", f"单次最多下载 {MAX_OUTPUT_FILES} 个输出文件"
            )
        job = self.get_job(project_id, job_id)
        comfy = dict(job.get("comfyui") or {})
        existing = {
            str(item.get("comfyFileKey") or "")
            for item in job.get("outputs") or []
            if isinstance(item, dict)
        }
        downloaded: list[dict[str, Any]] = []
        temporary_paths: list[Path] = []
        try:
            for descriptor in files:
                key = self._file_key(descriptor)
                if key in existing:
                    continue
                blob, content_type = await client.view(descriptor["viewQuery"])
                kind, extension = sniff_media(blob, descriptor["filename"], content_type)
                asset_id = f"as_{uuid.uuid4().hex[:10]}"
                rel = f"{project_id}/assets/{asset_id}{extension}"
                target = self.store.projects / rel
                target.parent.mkdir(parents=True, exist_ok=True)
                temporary = target.with_suffix(target.suffix + ".part")
                temporary.write_bytes(blob)
                temporary_paths.append(temporary)
                digest = hashlib.sha256(blob).hexdigest()
                downloaded.append(
                    {
                        "asset_id": asset_id,
                        "rel": rel,
                        "target": target,
                        "temporary": temporary,
                        "kind": kind,
                        "extension": extension,
                        "bytes": len(blob),
                        "sha256": digest,
                        "descriptor": descriptor,
                    }
                )
            for item in downloaded:
                os.replace(item["temporary"], item["target"])
                item["temporary"] = None

            def commit(project: dict[str, Any]) -> None:
                current_job = _find_job(project, job_id)
                if current_job is None:
                    return
                assets = project.setdefault("assets", [])
                known_assets = {str(asset.get("id")) for asset in assets}
                known_files = {
                    str(output.get("comfyFileKey"))
                    for output in current_job.get("outputs") or []
                    if isinstance(output, dict)
                }
                new_assets: list[dict[str, Any]] = []
                outputs = list(current_job.get("outputs") or [])
                for item in downloaded:
                    descriptor = item["descriptor"]
                    file_key = self._file_key(descriptor)
                    if file_key in known_files or item["asset_id"] in known_assets:
                        continue
                    asset = {
                        "id": item["asset_id"],
                        "kind": item["kind"],
                        "status": "ready",
                        "name": (
                            f"comfyui-{str(current_job.get('promptId') or 'prompt')[:8]}"
                            f"-{item['asset_id']}{item['extension']}"
                        ),
                        "relPath": item["rel"],
                        "bytes": item["bytes"],
                        "sha256": item["sha256"],
                        "createdAt": _now_iso(),
                        "origin": "generation",
                        "source": "comfyui",
                        "tags": ["comfyui", str(descriptor["nodeId"])],
                        "text": str(current_job.get("prompt") or ""),
                        "lineage": {
                            "shotId": current_job.get("shotId"),
                            "jobId": job_id,
                            "promptVersionId": current_job.get("promptVersionId"),
                            "provider": "comfyui",
                            "endpointId": comfy.get("endpointId"),
                            "promptId": current_job.get("promptId"),
                            "workflowHash": comfy.get("workflowHash"),
                            "effectiveWorkflowHash": comfy.get("effectiveWorkflowHash"),
                            "parameterMapping": comfy.get("parameterMapping"),
                            "outputNodeId": descriptor["nodeId"],
                            "comfyFile": descriptor["viewQuery"],
                            "comfyFileKey": self._file_key(descriptor),
                        },
                        "comfyFileKey": file_key,
                    }
                    assets.append(asset)
                    new_assets.append(asset)
                    outputs.append(
                        {
                            "comfyFileKey": file_key,
                            "assetId": asset["id"],
                            "nodeId": descriptor["nodeId"],
                            "filename": descriptor["filename"],
                            "subfolder": descriptor["subfolder"],
                            "type": descriptor["type"],
                            "sha256": item["sha256"],
                            "bytes": item["bytes"],
                            "status": "ready",
                        }
                    )
                current_job.update(
                    status="succeeded",
                    progress=100,
                    progressSource="history:success+download-verified",
                    remoteStatus="success",
                    remoteProgress=dict(progress),
                    artifactId=(outputs[-1].get("assetId") if outputs else None),
                    assetId=(outputs[-1].get("assetId") if outputs else None),
                    assetIds=[output.get("assetId") for output in outputs if output.get("assetId")],
                    outputs=outputs,
                    finishedAt=_now_iso(),
                    errorCode="",
                    errorMessage="",
                    comfyui={
                        **comfy,
                        "raw": raw,
                        "historyStatus": redact_payload(
                            history.get("status"), client.secrets
                        ),
                    },
                )
                current_job.setdefault("log", []).append(
                    {
                        "at": _now_iso(),
                        "message": (
                            f"已登记 {len(downloaded)} 个 ComfyUI 产物并校验 SHA-256"
                        ),
                    }
                )
                if current_job.get("shotId"):
                    if self.set_shot_status:
                        self.set_shot_status(project, current_job["shotId"], "generated")
                    if self.set_workflow:
                        self.set_workflow(project, current_job["shotId"], "generate", "done", "")
                        self.set_workflow(project, current_job["shotId"], "asset", "done", "")
                if self.ensure_canvas:
                    for asset in new_assets:
                        self.ensure_canvas(project, current_job.get("shotId"), asset)

            async with self.store.lock(project_id):
                project = self.store.load(project_id)
                commit(project)
                project["revision"] = int(project.get("revision") or 0) + 1
                self.store.save(project)
        except Exception:
            for path in temporary_paths:
                try:
                    path.unlink(missing_ok=True)
                except OSError as exc:
                    logger.warning("comfyui temp cleanup failed: %s", type(exc).__name__)
            # Files already renamed but not committed to project JSON are not
            # referenced by any asset record; remove them too so a failed
            # multi-output download cannot leave orphaned ready-looking bytes.
            for item in downloaded:
                try:
                    item["target"].unlink(missing_ok=True)
                except OSError as exc:
                    logger.warning("comfyui output cleanup failed: %s", type(exc).__name__)
            raise

    @staticmethod
    def _file_key(descriptor: Mapping[str, Any]) -> str:
        return hashlib.sha256(
            json.dumps(descriptor["viewQuery"], sort_keys=True).encode("utf-8")
        ).hexdigest()
