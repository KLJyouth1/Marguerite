"""Marguerite 超脑 A6 证据库：事件包导出与校验（incident.py）。

设计依据：design.md §4 A6。复用 Guardian ``AuditLog`` 的哈希链
（``append``/``verify``），本模块只做“把一段审计事件打包成可验证的
事件包”这一层，不改审计链本身。

事件包 = ``incident.json``（事件 + 清单）+ ``incident.html``（渲染好的
事件单，可直接打开 / 打印）。包内清单带整包 SHA-256 摘要，
``verify_incident_package()`` 可重算验证，改过任何一个字节都会验出。

不做的事：不把证据发给任何第三方；不做区块链式存证（设计已定：
单机场景下哈希链 + 异地备份已够用）。
"""

from __future__ import annotations

import hashlib
import html
import json
import os
from dataclasses import asdict, is_dataclass
from datetime import datetime, timezone
from pathlib import Path
from typing import Any, Iterable, Optional

__all__ = [
    "build_incident_package",
    "export_incident_package",
    "package_digest",
    "verify_incident_package",
]


def _event_to_dict(event: Any) -> dict:
    """审计事件 -> 可 JSON 化的 dict。接受 AuditEvent dataclass、dict，
    或任意带属性的对象；未知类型直接抛错，不静默丢字段。"""
    if isinstance(event, dict):
        return dict(event)
    if is_dataclass(event):
        return asdict(event)
    if hasattr(event, "__dict__"):
        return dict(vars(event))
    raise TypeError(f"无法打包的审计事件类型：{type(event).__name__}")


def _canonical_json(payload: Any) -> str:
    """规范 JSON：键排序、紧凑分隔、UTF-8 原样——摘要计算与校验共用，
    同一份内容在任何机器上算出同一个摘要。"""
    return json.dumps(payload, ensure_ascii=False, sort_keys=True,
                      separators=(",", ":"))


def package_digest(events: list[dict]) -> str:
    """整包事件摘要：对规范 JSON 做 SHA-256。"""
    return hashlib.sha256(
        _canonical_json(events).encode("utf-8")).hexdigest()


def build_incident_package(
    events: Iterable[Any], *, incident_id: str, title: str,
    chain_ok: Optional[bool] = None,
    broken_at: Optional[int] = None,
    created_at: Optional[str] = None,
) -> dict:
    """组装事件包（纯函数，不写盘）。

    ``chain_ok``/``broken_at`` 由调用方在打包前调 ``verify_chain()`` 填入；
    不传时记为 ``unknown``，绝不谎称链是好的。
    事件字段在打包前不二次脱敏——审计日志落盘时已由 ``AuditLog.append``
    脱敏过；这里只做原样搬运，摘要才可信。
    """
    if not incident_id.strip():
        raise ValueError("incident_id 不能为空")
    event_dicts = [_event_to_dict(e) for e in events]
    manifest = {
        "incident_id": incident_id,
        "title": title,
        "created_at": created_at or datetime.now(timezone.utc).isoformat(),
        "event_count": len(event_dicts),
        "chain_ok": chain_ok,
        "broken_at": broken_at,
        "events_sha256": package_digest(event_dicts),
        "format_version": 1,
    }
    return {"manifest": manifest, "events": event_dicts}


def _render_html(package: dict) -> str:
    """渲染 HTML 事件单：纯静态、无 JS、无外部资源，可离线打开与打印。
    全部事件字段经 ``html.escape`` 转义，不拼原始 HTML。"""
    manifest = package["manifest"]
    rows = "\n".join(
        "<tr>" + "".join(
            f"<td>{html.escape(str(event.get(field, '')))}</td>"
            for field in ("id", "created_at", "run_id", "actor", "action",
                          "target", "result", "reason_code")
        ) + "</tr>"
        for event in package["events"]
    )
    chain_text = (
        "未知（打包时未校验）" if manifest["chain_ok"] is None else
        ("通过" if manifest["chain_ok"]
         else f"断裂于 id={manifest['broken_at']}"))
    return "\n".join([
        "<!DOCTYPE html>",
        '<html lang="zh-CN"><head><meta charset="utf-8">',
        f"<title>事件单 {html.escape(manifest['incident_id'])}</title>",
        "<style>body{font-family:sans-serif;margin:2em}table{border-collapse:"
        "collapse}td,th{border:1px solid #999;padding:4px 8px;font-size:13px}"
        "</style></head><body>",
        f"<h1>事件单 {html.escape(manifest['incident_id'])}</h1>",
        f"<p>标题：{html.escape(manifest['title'])}</p>",
        f"<p>导出时间：{html.escape(manifest['created_at'])}</p>",
        f"<p>事件数：{manifest['event_count']}；哈希链校验：{chain_text}</p>",
        f"<p>事件摘要 SHA-256：<code>{manifest['events_sha256']}</code></p>",
        "<table><tr><th>id</th><th>时间</th><th>run_id</th><th>actor</th>"
        "<th>action</th><th>target</th><th>result</th><th>reason_code</th></tr>",
        rows,
        "</table></body></html>",
    ])


def export_incident_package(package: dict, out_dir: str | os.PathLike) -> dict:
    """把事件包写盘：``incident.json`` + ``incident.html``，返回写盘结果。

    写盘用“先写临时文件再原子改名”，避免导出中途被读到半个文件。
    """
    out = Path(out_dir)
    out.mkdir(parents=True, exist_ok=True)
    json_path = out / "incident.json"
    html_path = out / "incident.html"
    json_text = json.dumps(package, ensure_ascii=False, indent=2,
                           sort_keys=True)
    for target, text in ((json_path, json_text),
                         (html_path, _render_html(package))):
        tmp = target.with_suffix(target.suffix + ".tmp")
        tmp.write_text(text, encoding="utf-8")
        os.replace(tmp, target)
    return {
        "incident_id": package["manifest"]["incident_id"],
        "dir": str(out),
        "files": ["incident.json", "incident.html"],
        "events_sha256": package["manifest"]["events_sha256"],
    }


def verify_incident_package(package_dir: str | os.PathLike) -> dict:
    """校验磁盘上的事件包：文件齐全 + 摘要重算一致。

    返回 ``{"ok": bool, "reasons": [...]}``；任何一项不符即 ``ok=False``，
    并在 reasons 里写清哪一项坏了，不只给一个笼统的失败。
    """
    reasons: list[str] = []
    package_dir = Path(package_dir)
    json_path = package_dir / "incident.json"
    html_path = package_dir / "incident.html"
    if not json_path.is_file():
        return {"ok": False, "reasons": ["缺 incident.json"]}
    if not html_path.is_file():
        reasons.append("缺 incident.html（事件单）")
    try:
        package = json.loads(json_path.read_text(encoding="utf-8"))
    except (json.JSONDecodeError, UnicodeDecodeError) as exc:
        return {"ok": False, "reasons": [f"incident.json 解析失败：{exc}"]}
    manifest = package.get("manifest") or {}
    events = package.get("events")
    if not isinstance(events, list):
        return {"ok": False, "reasons": ["incident.json 缺 events 列表"]}
    if len(events) != manifest.get("event_count"):
        reasons.append(
            f"事件数与清单不符：清单 {manifest.get('event_count')}，实际 {len(events)}")
    if package_digest(events) != manifest.get("events_sha256"):
        reasons.append("事件摘要 SHA-256 不符：事件内容被改过")
    return {"ok": not reasons, "reasons": reasons,
            "incident_id": manifest.get("incident_id")}
