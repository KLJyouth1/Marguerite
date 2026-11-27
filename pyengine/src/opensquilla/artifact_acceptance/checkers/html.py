"""HTML / 前端页面的可执行验收检查器。

测量交给 Playwright（Node 桥），归类与报告交回 Python —— 这样检查逻辑可单测、
可离线复核，也不会把「看起来没问题」当结论。
"""

from __future__ import annotations

import json
import os
import shutil
import subprocess
import tempfile
import time
from pathlib import Path
from typing import Any

from ..report import (
    STATUS_SKIP,
    CheckerResult,
    CheckRun,
    Finding,
    NotChecked,
)

KIND = "html"

# 检查项全集：只要有一项没跑，就必须进 notChecked（跳过 ≠ 通过）。
HTML_CHECKS: tuple[str, ...] = (
    "html.horizontal_overflow",
    "html.element_offscreen",
    "html.text_clipped",
    "html.resource_error",
    "html.empty_anchor",
    "html.placeholder_copy",
    "html.image_missing_alt",
    "html.image_zero_size",
    "html.console_error",
    "html.first_screen_empty",
)

_BRIDGE = Path(__file__).resolve().parent.parent / "bridges" / "html_probe.mjs"
# 浏览器冷启动在低配/被杀软扫描的机器上可能到 20s 量级；给足预算，
# 超时是「没跑到」而不是「有问题」，会进 notChecked 而不是被当成通过。
_TIMEOUT_SECONDS = 240


def _node_executable() -> str | None:
    return shutil.which("node") or shutil.which("node.exe")


def _playwright_roots() -> list[Path]:
    """按优先级给出可能含 playwright 的 node_modules 根。

    顺序刻意覆盖三种真实部署形态：仓库开发树、独立 worktree（无 node_modules）、
    打包侧车（依赖在包目录旁）。任一处命中即可。
    """
    roots: list[Path] = []
    explicit = os.environ.get("OPENSSQUILLA_PLAYWRIGHT_PATH")
    if explicit:
        roots.append(Path(explicit))

    anchor = Path(__file__).resolve()
    for ancestor in list(anchor.parents)[:7]:
        roots.append(ancestor / "webui" / "node_modules")
        roots.append(ancestor / "node_modules")
    roots.append(Path.cwd() / "node_modules")

    seen: set[Path] = set()
    candidates: list[Path] = []
    for root in roots:
        if root.is_dir() and root not in seen:
            seen.add(root)
            candidates.append(root)
    return candidates


def _env_for_probe(roots: list[Path]) -> dict[str, str]:
    env = dict(os.environ)
    if roots:
        env["NODE_PATH"] = os.pathsep.join(str(root) for root in roots)
    return env


def _run_probe(request: dict[str, Any], roots: list[Path]) -> dict[str, Any]:
    node = _node_executable()
    if node is None:
        return {"ok": False, "reason": "node executable not found"}
    with tempfile.TemporaryDirectory(prefix="artifact-accept-") as tmp:
        request_path = Path(tmp) / "request.json"
        request_path.write_text(json.dumps(request, ensure_ascii=False), encoding="utf-8")
        try:
            completed = subprocess.run(
                [node, str(_BRIDGE), str(request_path)],
                capture_output=True,
                timeout=_TIMEOUT_SECONDS,
                env=_env_for_probe(roots),
                check=False,
            )
        except subprocess.TimeoutExpired:
            return {"ok": False, "reason": f"probe timeout after {_TIMEOUT_SECONDS}s"}
        stdout = completed.stdout.decode("utf-8", errors="replace").strip()
        if not stdout:
            stderr = completed.stderr.decode("utf-8", errors="replace").strip()
            return {
                "ok": False,
                "reason": "probe produced no output",
                "error": stderr[:2000],
                "exitCode": completed.returncode,
            }
        try:
            return json.loads(stdout)
        except json.JSONDecodeError as exc:
            return {
                "ok": False,
                "reason": f"probe output is not JSON: {exc}",
                "error": stdout[:2000],
                "exitCode": completed.returncode,
            }


def _all_not_checked(reason: str) -> CheckerResult:
    return CheckerResult(
        checks=[],
        findings=[],
        not_checked=[NotChecked(check_id=check, reason=reason) for check in HTML_CHECKS]
        + [NotChecked(check_id="html.browser", reason=reason)],
        meta={"kind": KIND, "degraded": reason},
    )


def check(
    path: Path,
    *,
    evidence_dir: Path | None = None,
    allow_network: bool = False,
    viewport: tuple[int, int] = (1440, 900),
) -> CheckerResult:
    """对单个 HTML 文件跑全部可执行检查。"""
    target = Path(path)
    if not target.is_file():
        return _all_not_checked(f"文件不存在：{target}")
    if _node_executable() is None:
        return _all_not_checked("未找到 node 可执行文件，HTML 的浏览器类检查无法运行")
    roots = _playwright_roots()
    if not roots:
        return _all_not_checked(
            "未找到包含 playwright 的 node_modules（可设 OPENSSQUILLA_PLAYWRIGHT_PATH）"
        )

    started = time.monotonic()
    payload = _run_probe(
        {
            "url": target.resolve().as_uri(),
            "viewport": {"width": viewport[0], "height": viewport[1]},
            "evidenceDir": str(evidence_dir or ""),
            "allowNetwork": allow_network,
        },
        roots,
    )
    elapsed_ms = int((time.monotonic() - started) * 1000)

    if not payload.get("ok"):
        reason = payload.get("reason") or "probe failed"
        detail = payload.get("error") or ""
        return CheckerResult(
            checks=[],
            findings=[],
            not_checked=[
                NotChecked(check_id=check, reason=f"{reason} {detail}".strip())
                for check in HTML_CHECKS
            ],
            meta={"kind": KIND, "elapsedMs": elapsed_ms, "probe": payload},
        )

    checks = [
        CheckRun(
            check_id=str(item.get("code") or ""),
            status=str(item.get("status") or STATUS_SKIP),
            detail=str(item.get("detail") or ""),
            duration_ms=elapsed_ms,
        )
        for item in payload.get("checks") or []
    ]
    findings = [
        Finding(
            code=str(item.get("code") or ""),
            location=str(item.get("location") or ""),
            message=str(item.get("message") or ""),
            severity=str(item.get("severity") or "error"),
            evidence=dict(item.get("evidence") or {}),
            remedy=str(item.get("remedy") or ""),
        )
        for item in payload.get("findings") or []
    ]
    not_checked = [
        NotChecked(
            check_id=str(item.get("code") or ""),
            reason=str(item.get("reason") or ""),
        )
        for item in payload.get("notChecked") or []
    ]

    # 兜底：探针没回报的检查项一律记为未覆盖，绝不能默认通过。
    reported = {check.check_id for check in checks} | {item.check_id for item in not_checked}
    for check_id in HTML_CHECKS:
        if check_id not in reported:
            not_checked.append(
                NotChecked(check_id=check_id, reason="探针未回报该检查项（不视为通过）")
            )

    return CheckerResult(
        checks=checks,
        findings=findings,
        not_checked=not_checked,
        meta={
            "kind": KIND,
            "elapsedMs": elapsed_ms,
            "playwrightFrom": payload.get("playwrightFrom"),
            **(payload.get("meta") or {}),
        },
    )
