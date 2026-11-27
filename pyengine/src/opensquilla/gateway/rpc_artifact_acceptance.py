"""产物验收回路的 RPC 入口。

- `artifact.acceptance.check`：对单个产物跑可执行检查，把完整报告落到本地台账；
- `artifact.acceptance.latest`：读回某产物最近一次报告（交付卡片用）；
- `artifact.acceptance.list`：按会话列出最近验过的产物（回执面板用）。

台账落在 media root 下的 `artifact_acceptance/`，键是产物绝对路径的 SHA-1 ——
这样产物改名/移动不会串号，且同一份产物重复验收只保留最新结论。
"""

from __future__ import annotations

import asyncio
import hashlib
import json
import time
from pathlib import Path
from typing import Any

from opensquilla.artifact_acceptance import run_acceptance
from opensquilla.artifact_acceptance.checkers import SUFFIX_TO_KIND, detect_kind
from opensquilla.gateway.rpc import RpcContext, RpcHandlerError, get_dispatcher
from opensquilla.paths import media_root_from_config
from opensquilla.session.keys import canonicalize_session_key

_d = get_dispatcher()

_LEDGER_DIRNAME = "artifact_acceptance"
_MAX_LIST = 100
# HTML 要跑桌面 + 移动两个视口，且浏览器冷启动在低配机器上可到 20s 量级。
_CHECK_TIMEOUT_SECONDS = 300
_ERROR_INVALID = "INVALID_REQUEST"


def _ledger_dir(config: Any) -> Path:
    directory = media_root_from_config(config) / _LEDGER_DIRNAME
    directory.mkdir(parents=True, exist_ok=True)
    return directory


def _ledger_path(config: Any, artifact_path: str) -> Path:
    digest = hashlib.sha1(str(Path(artifact_path).resolve()).casefold().encode("utf-8")).hexdigest()
    return _ledger_dir(config) / f"{digest}.json"


def _require_path(params: dict[str, Any] | None) -> Path:
    if not isinstance(params, dict):
        raise RpcHandlerError(_ERROR_INVALID, "params 必须是对象")
    raw = params.get("path")
    if not isinstance(raw, str) or not raw.strip():
        raise RpcHandlerError(_ERROR_INVALID, "params.path 必填")
    target = Path(raw).expanduser()
    if not target.is_file():
        raise RpcHandlerError(_ERROR_INVALID, f"产物不存在：{target}")
    if target.suffix.casefold() not in SUFFIX_TO_KIND:
        raise RpcHandlerError(
            _ERROR_INVALID,
            f"不支持的产物类型：{target.suffix}；支持 {sorted(set(SUFFIX_TO_KIND))}",
        )
    return target


def _optional_session_key(params: dict[str, Any] | None) -> str | None:
    if not isinstance(params, dict):
        return None
    raw = params.get("sessionKey")
    if not isinstance(raw, str) or not raw.strip():
        return None
    try:
        return canonicalize_session_key(raw)
    except Exception:  # noqa: BLE001 - 会话键不合法不应阻断验收
        return None


def _bounded_rounds(value: Any) -> int:
    if isinstance(value, bool):
        return 1
    try:
        parsed = int(value)
    except (TypeError, ValueError):
        return 1
    return max(1, min(parsed, 3))


@_d.method("artifact.acceptance.check", scope="operator.write")
async def _handle_acceptance_check(
    params: dict[str, Any] | None,
    ctx: RpcContext,
) -> dict[str, Any]:
    """跑一次产物验收（检查 + 对抗式双评审），结果落台账。"""

    target = _require_path(params)
    payload = params or {}
    kind = payload.get("kind")
    if kind is not None and kind not in SUFFIX_TO_KIND.values():
        raise RpcHandlerError(_ERROR_INVALID, f"未知产物类型：{kind}")

    # 几何类问题（越界/截断/溢出）只有截图能让人一眼确认，
    # 所以这里给出证据目录，报告里的 finding.evidence.screenshot 才是真路径。
    digest = hashlib.sha1(str(target.resolve()).casefold().encode("utf-8")).hexdigest()
    evidence_dir = _ledger_dir(ctx.config) / "evidence" / digest

    def _run() -> dict[str, Any]:
        report = run_acceptance(
            target,
            kind=kind or detect_kind(target),
            allow_network=bool(payload.get("allowNetwork")),
            max_rounds=_bounded_rounds(payload.get("maxRounds")),
            evidence_dir=evidence_dir,
        )
        return report.to_dict()

    try:
        report_dict = await asyncio.wait_for(
            asyncio.to_thread(_run),
            timeout=_CHECK_TIMEOUT_SECONDS,
        )
    except TimeoutError as exc:
        raise RpcHandlerError(
            _ERROR_INVALID,
            f"验收超时（>{_CHECK_TIMEOUT_SECONDS}s）",
        ) from exc
    except ValueError as exc:
        raise RpcHandlerError(_ERROR_INVALID, str(exc)) from exc

    record = {
        "path": str(target.resolve()),
        "sessionKey": _optional_session_key(params),
        "updatedAt": int(time.time() * 1000),
        "evidenceDir": str(evidence_dir),
        "report": report_dict,
    }
    ledger = _ledger_path(ctx.config, str(target))
    ledger.write_text(json.dumps(record, ensure_ascii=False, indent=2), encoding="utf-8")
    return {**report_dict, "ledger": str(ledger), "updatedAt": record["updatedAt"]}


@_d.method("artifact.acceptance.latest", scope="operator.read")
async def _handle_acceptance_latest(
    params: dict[str, Any] | None,
    ctx: RpcContext,
) -> dict[str, Any]:
    """读回某产物最近一次验收报告。"""

    target = _require_path(params)
    ledger = _ledger_path(ctx.config, str(target))
    if not ledger.is_file():
        return {"exists": False, "path": str(target.resolve())}
    try:
        record = json.loads(ledger.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as exc:
        raise RpcHandlerError(_ERROR_INVALID, f"台账损坏：{exc}") from exc
    return {"exists": True, **record}


@_d.method("artifact.acceptance.list", scope="operator.read")
async def _handle_acceptance_list(
    params: dict[str, Any] | None,
    ctx: RpcContext,
) -> dict[str, Any]:
    """按会话列出最近验收过的产物摘要（不返回完整 findings，避免回执过大）。"""

    session_key = _optional_session_key(params)
    directory = _ledger_dir(ctx.config)
    items: list[dict[str, Any]] = []
    for entry in sorted(directory.glob("*.json"), key=lambda p: p.stat().st_mtime, reverse=True):
        if len(items) >= _MAX_LIST:
            break
        try:
            record = json.loads(entry.read_text(encoding="utf-8"))
        except (OSError, json.JSONDecodeError):
            continue
        if session_key is not None and record.get("sessionKey") not in (None, session_key):
            continue
        report = record.get("report") or {}
        counts = report.get("counts") or {}
        items.append(
            {
                "path": record.get("path"),
                "kind": report.get("kind"),
                "passed": bool(report.get("passed")),
                "summary": report.get("summary"),
                "roundSummary": report.get("roundSummary"),
                "counts": report.get("counts"),
                # 证据目录必须能从列表直接拿到：之前只有 check 的返回值里有，
                # 于是「列表里看到一条没过，想知道截图在哪」只能再调一次 check。
                "evidenceDir": record.get("evidenceDir"),
                # 启发式告警数单列，避免「passed=true 却 counts.findings>0」被误读。
                "advisoryCount": int(counts.get("advisory") or 0),
                "updatedAt": record.get("updatedAt"),
            }
        )
    return {"items": items}
