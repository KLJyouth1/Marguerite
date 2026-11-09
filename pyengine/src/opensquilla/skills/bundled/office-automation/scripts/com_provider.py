from __future__ import annotations

import importlib.util
import os
import platform
import shutil
from pathlib import Path
from typing import Any

from errors import OfficeError
from ooxml_common import artifact, temporary_output, validate_ooxml

PROGIDS = {
    "wps": {
        "word": "KWPS.Application",
        "excel": "KET.Application",
        "ppt": "KWPP.Application",
    },
    "ms_office": {
        "word": "Word.Application",
        "excel": "Excel.Application",
        "ppt": "PowerPoint.Application",
    },
}


def _registered_progid(progid: str) -> bool:
    if os.name != "nt" or importlib.util.find_spec("win32api") is None:
        return False
    import pywintypes
    import win32api
    import win32con

    try:
        key = win32api.RegOpenKey(win32con.HKEY_CLASSES_ROOT, f"{progid}\\CLSID")
    except pywintypes.error:
        return False
    key.Close()
    return True


def _com_initialize() -> None:
    import pythoncom

    pythoncom.CoInitialize()


def _com_uninitialize() -> None:
    import pythoncom

    pythoncom.CoUninitialize()


def _dispatch_ex(progid: str) -> Any:
    import win32com.client

    return win32com.client.DispatchEx(progid)


def _backend_probe(application: str) -> dict[str, Any]:
    return {
        family: {
            "prog_id": progid,
            "registered": _registered_progid(progid),
            "probe": "registry_only_not_started",
        }
        for family, progid in PROGIDS[application].items()
    }


def capabilities(_request: dict[str, Any]) -> dict[str, Any]:
    from schemas import request_json_schemas

    modules = {
        name: importlib.util.find_spec(name) is not None
        for name in ("docx", "openpyxl", "pptx", "lxml", "win32com")
    }
    soffice = shutil.which("soffice") or shutil.which("libreoffice")
    return {
        "platform": platform.platform(),
        "ooxml": {
            "available": all(modules[name] for name in ("docx", "openpyxl", "pptx", "lxml")),
            "requires_office": False,
            "modules": modules,
        },
        "wps": _backend_probe("wps"),
        "ms_office": _backend_probe("ms_office"),
        "libreoffice": {"available": soffice is not None, "path": soffice},
        "macro_execution": "not_exposed",
        "batch_replace_requires_switch": True,
        "overwrite_requires_switch": True,
        "input_schemas": request_json_schemas(),
    }


def _select_backend(request: dict[str, Any], family: str) -> tuple[str, str]:
    requested = request["application"]
    candidates = (requested,) if requested != "auto" else ("wps", "ms_office")
    for application in candidates:
        progid = PROGIDS[application][family]
        if _registered_progid(progid):
            return application, progid
    raise OfficeError(
        "BACKEND_UNAVAILABLE",
        "所选 Office 自动化后端未注册",
        details={"application": requested, "family": family},
    )


def _prepare_pdf_output(request: dict[str, Any]) -> Path:
    output = Path(request["output_path"]).expanduser().resolve()
    if output.suffix.lower() != ".pdf":
        raise OfficeError("UNSUPPORTED_FORMAT", "PDF 导出路径必须使用 .pdf 扩展名")
    if output.exists() and not request["allow_overwrite"]:
        raise OfficeError("OUTPUT_EXISTS", "输出已存在；覆盖须显式设置 allow_overwrite=true")
    output.parent.mkdir(parents=True, exist_ok=True)
    return output


def _secure_application(app: Any, family: str) -> dict[str, Any]:
    try:
        previous = {
            "AutomationSecurity": app.AutomationSecurity,
            "DisplayAlerts": app.DisplayAlerts,
        }
        app.AutomationSecurity = 3
        app.DisplayAlerts = 0
        if family == "excel":
            previous["EnableEvents"] = app.EnableEvents
            app.EnableEvents = False
        return previous
    except Exception as exc:
        raise OfficeError(
            "COM_SECURITY_UNAVAILABLE",
            "无法禁用宏与交互告警，拒绝打开文档",
            details={"error": str(exc)[:500]},
        ) from exc


def _restore_application(app: Any, previous: dict[str, Any]) -> None:
    for name, value in previous.items():
        setattr(app, name, value)


def _open_document(app: Any, family: str, source: Path) -> Any:
    if family == "word":
        return app.Documents.Open(str(source), False, True, False)
    if family == "excel":
        return app.Workbooks.Open(str(source), 0, True)
    return app.Presentations.Open(str(source), True, False, False)


def _export_document(document: Any, family: str, output: Path) -> None:
    if family == "word":
        document.ExportAsFixedFormat(str(output), 17)
    elif family == "excel":
        document.ExportAsFixedFormat(0, str(output))
    else:
        document.SaveAs(str(output), 32)


def _close_document(document: Any, family: str) -> None:
    if family == "ppt":
        document.Close()
    else:
        document.Close(False)


def _validate_pdf(path: Path) -> None:
    data = path.read_bytes() if path.is_file() else b""
    if not data.startswith(b"%PDF-") or b"%%EOF" not in data[-1024:]:
        raise OfficeError("EXPORT_INVALID", "COM 返回后未生成有效 PDF 容器")


def export_pdf(request: dict[str, Any], family: str) -> dict[str, Any]:
    source = validate_ooxml(request["input_path"], family)
    output = _prepare_pdf_output(request)
    application, progid = _select_backend(request, family)
    temp = temporary_output(output)
    app: Any = None
    document: Any = None
    previous: dict[str, Any] = {}
    error: OfficeError | None = None
    _com_initialize()
    try:
        app = _dispatch_ex(progid)
        previous = _secure_application(app, family)
        try:
            document = _open_document(app, family, source)
        except Exception as exc:
            raise OfficeError(
                "COM_OPEN_FAILED",
                "Office 打开文档失败",
                details={"prog_id": progid, "error": str(exc)[:500]},
            ) from exc
        try:
            _export_document(document, family, temp)
        except Exception as exc:
            raise OfficeError(
                "COM_EXPORT_FAILED",
                "Office 导出 PDF 失败",
                details={"prog_id": progid, "error": str(exc)[:500]},
            ) from exc
        _close_document(document, family)
        document = None
        _validate_pdf(temp)
    except OfficeError as exc:
        error = exc
    except Exception as exc:
        error = OfficeError(
            "COM_OPERATION_FAILED",
            "Office 自动化调用失败",
            retryable=True,
            details={"prog_id": progid, "error": str(exc)[:500]},
        )
    if document is not None:
        try:
            _close_document(document, family)
        except Exception as exc:
            cleanup = f"文档关闭失败：{str(exc)[:300]}"
            if error is None:
                error = OfficeError("COM_CLOSE_FAILED", cleanup)
            else:
                error.details["cleanup_error"] = cleanup
    if app is not None and previous:
        try:
            _restore_application(app, previous)
        except Exception as exc:
            cleanup = f"Office 安全设置恢复失败：{str(exc)[:300]}"
            if error is None:
                error = OfficeError("COM_SECURITY_RESTORE_FAILED", cleanup)
            else:
                error.details["cleanup_error"] = cleanup
    _com_uninitialize()
    if error is not None:
        temp.unlink(missing_ok=True)
        raise error
    os.replace(temp, output)
    return {
        "backend": application,
        "prog_id": progid,
        "macro_execution": "disabled",
        "external_link_updates": "disabled",
        "application_shutdown": "left_running",
        "output": artifact(output),
        "export_verified": True,
    }
