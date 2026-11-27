"""Office 工作台 HTTP 接口（``/api/office/*``）。

四个动作对应「选模板 → 填写 → 预览 → 生成 → 打开目录」这条链路：

======================  ==========================================
``GET  /api/office/templates``   模板目录 + 本机能力探测（字体/依赖）
``POST /api/office/preview``     结构预览，不落盘
``POST /api/office/generate``    生成真文件，登记产物，返回读数
``POST /api/office/reveal``      在资源管理器里定位文件 / 用默认程序打开
======================  ==========================================

失败一律走 :meth:`OfficeRenderError.to_payload`：带 ``code`` / ``error`` / ``remedy``，
前端能直接展示「缺什么、怎么补」。**不做静默降级** —— 缺字体就报缺字体，
图片路径不存在就报路径，不会给一个「看起来成功」的空文件。

安全边界：``reveal`` 只接受**本进程真的生成过**的文件（进程内注册表），
不接受任意路径，避免这个接口变成「在用户机器上执行任意路径」的入口。
"""

from __future__ import annotations

import asyncio
import os
import sys
from pathlib import Path
from typing import Any

from starlette.applications import Starlette
from starlette.requests import Request
from starlette.responses import JSONResponse
from starlette.routing import Route

from opensquilla.artifacts import (
    DEFAULT_ARTIFACT_DISK_BUDGET_BYTES,
    DEFAULT_ARTIFACT_MAX_BYTES,
    ArtifactError,
    ArtifactStore,
    artifact_payload,
)
from opensquilla.gateway.config import GatewayConfig
from opensquilla.gateway.origin_guard import (
    forbidden_origin_response,
    request_origin_allowed,
)
from opensquilla.gateway.session_key import request_session_key
from opensquilla.office import OfficeRenderError, preview, render
from opensquilla.office.templates import resolve_template, template_catalog
from opensquilla.office.tokens import font_dirs_str
from opensquilla.paths import media_root_from_config, native_io_path

_MIME = {
    "docx": "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
    "xlsx": "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
    "pptx": "application/vnd.openxmlformats-officedocument.presentationml.presentation",
}

#: 本进程生成过的文件（绝对路径小写）→ 原始路径。``reveal``/``open`` 只认这个集合。
_GENERATED: dict[str, str] = {}


def _json(payload: Any, status: int = 200) -> JSONResponse:
    return JSONResponse(payload, status_code=status)


def _error(exc: OfficeRenderError, status: int = 400) -> JSONResponse:
    return _json(exc.to_payload(), status)


def _dependencies() -> dict[str, Any]:
    """探测三个生成器依赖是否齐（前端据此提前告知，而不是等生成失败）。"""

    report: dict[str, Any] = {}
    for module, package in (("docx", "python-docx"), ("pptx", "python-pptx"), ("openpyxl", "openpyxl"), ("PIL", "Pillow")):
        try:
            __import__(module)
            report[package] = {"available": True}
        except Exception as exc:  # noqa: BLE001 - 依赖缺失就把真实原因写出来
            report[package] = {"available": False, "error": str(exc)}
    return report


def _fonts_probe() -> dict[str, Any]:
    from opensquilla.office.tokens import is_font_available

    families = ["Microsoft YaHei", "DengXian", "SimHei", "SimSun", "Segoe UI", "Georgia", "Consolas"]
    available = {family: is_font_available(family) for family in families}
    cjk_ready = any(available[family] for family in ("Microsoft YaHei", "DengXian", "SimHei", "SimSun"))
    return {"families": available, "cjkReady": cjk_ready, "searched": list(font_dirs_str())}


def _office_root(config: GatewayConfig | None, project_path: str) -> Path:
    """输出根目录：优先项目目录下的 ``outputs/office``，否则媒体根下的 ``office``。"""

    raw = str(project_path or "").strip()
    if raw:
        candidate = Path(raw).expanduser()
        if candidate.is_dir():
            return candidate / "outputs" / "office"
    return media_root_from_config(config) / "office"


async def _session_id_for(session_manager: Any, session_key: str) -> str | None:
    if not session_key:
        return None
    if session_manager is None:
        return session_key
    get_session = getattr(session_manager, "get_session", None)
    if not callable(get_session):
        return session_key
    try:
        session = await get_session(session_key)
    except Exception:  # noqa: BLE001 - 会话查不到时退化为 key 本身
        return None
    session_id = getattr(session, "session_id", None)
    return session_id if isinstance(session_id, str) and session_id else None


def _spawn(argv: list[str]) -> None:
    """非阻塞拉起外部程序（资源管理器 / 默认打开方式）。测试会替换掉这个函数。"""

    import subprocess

    creationflags = getattr(subprocess, "CREATE_NO_WINDOW", 0) if sys.platform == "win32" else 0
    subprocess.Popen(  # noqa: S603 - argv 由本模块构造，不接受用户输入
        argv,
        creationflags=creationflags,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )


def _reveal(path: str, *, select: bool) -> None:
    """在文件管理器里定位文件，或用默认程序打开。"""

    native = str(native_io_path(path))
    if sys.platform == "win32":
        if select:
            _spawn(["explorer.exe", f"/select,{native}"])
        else:
            os.startfile(native)  # type: ignore[attr-defined]
        return
    if sys.platform == "darwin":
        _spawn(["open", "-R", native] if select else ["open", native])
        return
    target = Path(native).parent if select else Path(native)
    _spawn(["xdg-open", str(target)])


def register_office_routes(
    app: Starlette,
    *,
    config: GatewayConfig | None = None,
    session_manager: Any = None,
) -> None:
    """注册 ``/api/office/*``。这是一次性的单点注册，别处不再挂路由。"""

    def guarded(request: Request) -> JSONResponse | None:
        if not request_origin_allowed(request, config):
            return forbidden_origin_response()
        return None

    async def _body(request: Request) -> dict[str, Any]:
        try:
            payload = await request.json()
        except Exception as exc:  # noqa: BLE001
            raise OfficeRenderError(
                "INVALID_SPEC",
                f"请求体不是合法 JSON：{exc}",
                remedy="传一个 JSON 对象",
            ) from exc
        if not isinstance(payload, dict):
            raise OfficeRenderError("INVALID_SPEC", "请求体必须是 JSON 对象")
        return payload

    async def templates(request: Request):  # type: ignore[no-untyped-def]
        blocked = guarded(request)
        if blocked is not None:
            return blocked
        return _json(
            {
                "ok": True,
                "templates": template_catalog(),
                "dependencies": _dependencies(),
                "fonts": _fonts_probe(),
                "formats": ["docx", "pptx", "xlsx"],
            }
        )

    async def sample(request: Request):  # type: ignore[no-untyped-def]
        """模板样张：真内容，供前端「先看效果再改」。"""

        blocked = guarded(request)
        if blocked is not None:
            return blocked
        template_id = str(request.query_params.get("template") or "formal-report")
        fmt = str(request.query_params.get("format") or "pptx").lower()
        try:
            template = resolve_template(template_id)
        except OfficeRenderError as exc:
            return _error(exc)
        content = template["content"].get(fmt)
        if not isinstance(content, dict):
            return _error(
                OfficeRenderError(
                    "UNSUPPORTED_FORMAT",
                    f"模板「{template_id}」没有「{fmt}」样张",
                    remedy="format 只能是 docx / pptx / xlsx",
                    details={"template": template_id, "format": fmt},
                )
            )
        return _json({"ok": True, "format": fmt, "template": template_id, "spec": {**content, "format": fmt, "template": template_id}})

    async def preview_route(request: Request):  # type: ignore[no-untyped-def]
        blocked = guarded(request)
        if blocked is not None:
            return blocked
        try:
            spec = await _body(request)
            return _json(preview(spec))
        except OfficeRenderError as exc:
            return _error(exc)

    async def generate(request: Request):  # type: ignore[no-untyped-def]
        blocked = guarded(request)
        if blocked is not None:
            return blocked
        try:
            spec = await _body(request)
            project_path = str(spec.get("projectPath") or "")
            out_dir = _office_root(config, project_path) if not spec.get("outputDir") else None
            result = await asyncio.to_thread(render, spec, out_dir=out_dir)
        except OfficeRenderError as exc:
            return _error(exc)
        except Exception as exc:  # noqa: BLE001 - 未预期异常也要带上下文回传，不许静默
            return _json(
                {
                    "ok": False,
                    "code": "RENDER_FAILED",
                    "error": f"生成失败：{type(exc).__name__}: {exc}",
                    "remedy": "把这条错误原文报给维护者；临时可改用另一种格式重试",
                },
                500,
            )

        payload = result.to_payload()
        payload["mime"] = _MIME.get(result.format, "application/octet-stream")
        _GENERATED[result.path.lower()] = result.path

        session_key = str(spec.get("sessionKey") or request_session_key(request) or "")
        session_id = await _session_id_for(session_manager, session_key)
        if session_id:
            try:
                store = ArtifactStore(media_root_from_config(config))
                ref = await asyncio.to_thread(
                    store.publish_file,
                    result.path,
                    session_id=session_id,
                    session_key=session_key,
                    name=Path(result.path).name,
                    mime=payload["mime"],
                    source="office_artifact_create",
                    max_bytes=DEFAULT_ARTIFACT_MAX_BYTES,
                    disk_budget_bytes=DEFAULT_ARTIFACT_DISK_BUDGET_BYTES,
                )
                artifact = artifact_payload(ref)
                payload["artifactId"] = artifact.get("id")
                payload["downloadUrl"] = artifact.get("download_url")
            except ArtifactError as exc:
                # 产物登记失败不影响文件本身；如实告知，不假装成功。
                payload["warnings"] = [
                    *payload.get("warnings", []),
                    f"文件已生成，但登记进产物台账失败：{exc}",
                ]

        payload["folder"] = str(Path(result.path).parent)
        return _json(payload)

    async def reveal(request: Request):  # type: ignore[no-untyped-def]
        blocked = guarded(request)
        if blocked is not None:
            return blocked
        try:
            spec = await _body(request)
        except OfficeRenderError as exc:
            return _error(exc)
        raw = str(spec.get("path") or "").strip()
        if not raw:
            return _error(
                OfficeRenderError("INVALID_SPEC", "缺少 path", remedy="传生成接口返回的 path")
            )
        known = _GENERATED.get(str(Path(raw).expanduser().resolve()).lower())
        if known is None:
            return _error(
                OfficeRenderError(
                    "PATH_NOT_GENERATED",
                    "这个路径不是本次运行生成的产物，拒绝打开",
                    remedy="先调用 /api/office/generate，再用它返回的 path",
                    details={"path": raw},
                ),
                403,
            )
        action = str(spec.get("action") or "reveal")
        try:
            await asyncio.to_thread(_reveal, known, select=action != "open")
        except Exception as exc:  # noqa: BLE001
            return _json(
                {
                    "ok": False,
                    "code": "REVEAL_FAILED",
                    "error": f"打开失败：{exc}",
                    "remedy": f"手动打开目录：{Path(known).parent}",
                },
                500,
            )
        return _json(
            {
                "ok": True,
                "action": action,
                "path": known,
                "folder": str(Path(known).parent),
            }
        )

    app.router.routes.append(Route("/api/office/templates", templates, methods=["GET"]))
    app.router.routes.append(Route("/api/office/sample", sample, methods=["GET"]))
    app.router.routes.append(Route("/api/office/preview", preview_route, methods=["POST"]))
    app.router.routes.append(Route("/api/office/generate", generate, methods=["POST"]))
    app.router.routes.append(Route("/api/office/reveal", reveal, methods=["POST"]))


__all__ = ["register_office_routes"]
