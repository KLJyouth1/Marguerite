"""整页级首屏 RPC 的第二批 pyengine 对等实现。

覆盖 ``ExpertCenterView`` / ``EngineHealthView`` / ``RulesView`` / ``GamesView`` /
``KnowledgePagesView`` / ``HarnessView`` / ``ReviewReportView`` 首屏调用的 9 个方法。
Rust 实现分散在 ``core/src/gateway/{team,mode,system,native,long_running,harness_rpc}.rs``、
``core/src/rules/mod.rs``、``core/src/kb/gateway.rs``、``core/src/review/mod.rs``。

数据来源与取舍
--------------
- ``experts.list`` / ``runtime.status`` / ``games.list``：Rust 侧是 ``&'static`` 产品表，
  从运行中的 Rust 网关抓快照落盘（``data/{experts,runtime_status,games}_*.json``），
  不手抄、不改字段。
- ``rules.list``：读共享配置目录 ``~/.marguerite/rules/*.md``（与 Rust
  ``Config::config_dir()/rules`` 同源），按 Rust ``parse_file`` 的 front matter 口径解析。
- ``kb.list``：读共享内容索引 ``~/.marguerite/index/content.sqlite3`` 的 ``document`` 表
  （只读打开），doc_id/title/hash 均来自真实行；Python 侧不切块，故 ``chunks`` 恒 1。
- ``long_running.list``：pyengine 没有长时任务调度台账（Rust ``automation::long_running``
  是 Rust 进程内台账），``tasks`` 恒空是**真实状态**，用 ``source``/``note`` 标明来源。
- ``mode.spec``：pyengine 没有运行时模式规格注册表（Rust ``mode::spec::builtin`` 依赖
  ``mode::runtime_mode()`` 的内存槽），无法诚实回答「当前模式」，故返回明确错误码。
- ``review.diff``：唯一数据源是 ``sessions.fileChanges``（会话文件改动台账），pyengine
  没有该台账，无法凭空产出 diff；返回明确错误码并指出缺什么。
- ``harness.ledger.status``：pyengine 没有 harness 台账，沿用 Rust ``unavailable()``
  的禁用形状（``ok:false, enabled:false, code, error``），不伪造 0 条即「健康」。
"""

from __future__ import annotations

import sqlite3
from typing import Any

from starlette.concurrency import run_in_threadpool

from opensquilla.gateway.content_index import index_root
from opensquilla.gateway.rpc import RpcContext, RpcHandlerError, get_dispatcher
from opensquilla.gateway.rpc_plugins_models import _ensure_object, _load_snapshot, config_dir

_d = get_dispatcher()


# --------------------------------------------------------------------------- #
# rules（规则库）
# --------------------------------------------------------------------------- #


def _split_frontmatter(raw: str) -> tuple[dict[str, str], str]:
    """与 Rust ``rules::split_frontmatter`` 同口径：``---`` 包裹的 key: value 头。"""
    text = raw.lstrip("\ufeff")
    if not text.startswith("---"):
        return {}, text.lstrip("\r\n")
    rest = text[3:]
    end = rest.find("\n---")
    if end < 0:
        return {}, text
    head = rest[:end]
    body = rest[end + 4 :].lstrip("\r\n")
    meta: dict[str, str] = {}
    for line in head.splitlines():
        if ":" not in line:
            continue
        key, value = line.split(":", 1)
        meta[key.strip()] = value.strip()
    return meta, body


def _scan_rules() -> tuple[str, list[dict[str, Any]], int]:
    directory = config_dir() / "rules"
    rules: list[dict[str, Any]] = []
    bodies: list[tuple[str, str]] = []
    try:
        paths = sorted(directory.glob("*.md"), key=lambda p: p.name)
    except OSError:
        paths = []
    for path in paths:
        rule_id = path.stem
        try:
            meta, body = _split_frontmatter(path.read_text(encoding="utf-8"))
        except (OSError, UnicodeDecodeError) as exc:
            rules.append(
                {
                    "id": rule_id,
                    "name": rule_id,
                    "scope": "personal",
                    "enabled": False,
                    "chars": 0,
                    "updatedAt": "",
                    "path": str(path),
                    "error": str(exc),
                }
            )
            continue
        enabled = meta.get("enabled", "true") != "false"
        updated = meta.get("updated", "")
        rules.append(
            {
                "id": rule_id,
                "name": meta.get("name") or rule_id,
                "scope": meta.get("scope") or "personal",
                "enabled": enabled,
                "chars": len(body),
                "updatedAt": updated,
                "path": str(path),
                "error": None,
            }
        )
        if enabled:
            bodies.append((updated, body))
    rules.sort(key=lambda item: item["updatedAt"], reverse=True)
    bodies.sort(key=lambda item: item[0], reverse=True)
    active_chars = len("\n\n".join(body for _, body in bodies)) if bodies else 0
    return str(directory), rules, active_chars


# --------------------------------------------------------------------------- #
# kb（知识库清单）
# --------------------------------------------------------------------------- #


def _kb_list() -> dict[str, Any]:
    db_path = index_root() / "content.sqlite3"
    if not db_path.is_file():
        return {"documents": [], "total": 0}
    try:
        conn = sqlite3.connect(f"file:{db_path.as_posix()}?mode=ro", uri=True)
    except sqlite3.Error as exc:
        raise RpcHandlerError(
            "KB_LIST_UNAVAILABLE",
            f"内容索引不可读：{db_path}: {exc}",
            retryable=True,
            details={"path": str(db_path)},
        ) from exc
    try:
        rows = conn.execute("SELECT id, title, sha256 FROM document ORDER BY id").fetchall()
    except sqlite3.Error as exc:
        raise RpcHandlerError(
            "KB_LIST_UNAVAILABLE",
            f"读取 document 表失败：{exc}",
            retryable=True,
            details={"path": str(db_path)},
        ) from exc
    finally:
        conn.close()
    documents = [
        {
            "doc_id": str(row[0]),
            "title": row[1] if isinstance(row[1], str) else "",
            # Python 侧不切块：一篇文档就是一个检索单元。
            "chunks": 1,
            "hash": row[2] if isinstance(row[2], str) else "",
        }
        for row in rows
    ]
    return {"documents": documents, "total": len(documents)}


# --------------------------------------------------------------------------- #
# RPC handlers
# --------------------------------------------------------------------------- #


@_d.method("experts.list", scope="operator.read")
async def _handle_experts_list(params: Any, ctx: RpcContext) -> dict[str, Any]:
    _ensure_object(params)
    payload = _load_snapshot("experts_catalog.json", code="EXPERTS_CATALOG_UNAVAILABLE")
    experts = payload.get("experts") if isinstance(payload, dict) else None
    if not isinstance(experts, list):
        raise RpcHandlerError(
            "EXPERTS_CATALOG_UNAVAILABLE",
            "专家库快照结构非法（缺 experts 数组）",
            details={"file": "gateway/data/experts_catalog.json"},
        )
    return {"experts": experts}


@_d.method("long_running.list", scope="operator.read")
async def _handle_long_running_list(params: Any, ctx: RpcContext) -> dict[str, Any]:
    _ensure_object(params)
    return {
        "ok": True,
        "tasks": [],
        "source": "pyengine",
        "note": (
            "pyengine 没有长时任务调度台账（Rust automation::long_running 是 Rust 进程内台账）；"
            "tasks 为空表示本引擎确实没有登记任务，而非读取失败"
        ),
    }


@_d.method("mode.spec", scope="operator.read")
async def _handle_mode_spec(params: Any, ctx: RpcContext) -> dict[str, Any]:
    _ensure_object(params)
    raise RpcHandlerError(
        "MODE_SPEC_UNAVAILABLE",
        "pyengine 没有运行时模式规格注册表，无法回答「当前有效模式」",
        retryable=False,
        details={
            "missing": "mode::runtime_mode() 内存槽 + mode::spec::builtin 规格表",
            "engine": "pyengine",
            "available_in": "rust",
        },
    )


@_d.method("runtime.status", scope="operator.read")
async def _handle_runtime_status(params: Any, ctx: RpcContext) -> list[dict[str, Any]]:
    _ensure_object(params)
    payload = _load_snapshot("runtime_status.json", code="RUNTIME_STATUS_UNAVAILABLE")
    if not isinstance(payload, list):
        raise RpcHandlerError(
            "RUNTIME_STATUS_UNAVAILABLE",
            "重运行时清单快照结构非法（应为数组）",
            details={"file": "gateway/data/runtime_status.json"},
        )
    return payload


@_d.method("rules.list", scope="operator.read")
async def _handle_rules_list(params: Any, ctx: RpcContext) -> dict[str, Any]:
    _ensure_object(params)
    directory, rules, active_chars = await run_in_threadpool(_scan_rules)
    return {"ok": True, "dir": directory, "rules": rules, "activeChars": active_chars}


@_d.method("games.list", scope="operator.read")
async def _handle_games_list(params: Any, ctx: RpcContext) -> dict[str, Any]:
    _ensure_object(params)
    payload = _load_snapshot("games_catalog.json", code="GAMES_CATALOG_UNAVAILABLE")
    games = payload.get("games") if isinstance(payload, dict) else None
    if not isinstance(games, list):
        raise RpcHandlerError(
            "GAMES_CATALOG_UNAVAILABLE",
            "小游戏目录快照结构非法（缺 games 数组）",
            details={"file": "gateway/data/games_catalog.json"},
        )
    return {"total": len(games), "games": games}


@_d.method("kb.list", scope="operator.read")
async def _handle_kb_list(params: Any, ctx: RpcContext) -> dict[str, Any]:
    _ensure_object(params)
    return await run_in_threadpool(_kb_list)


@_d.method("review.diff", scope="operator.read")
async def _handle_review_diff(params: Any, ctx: RpcContext) -> dict[str, Any]:
    data = _ensure_object(params)
    session = ""
    for key in ("session", "sessionKey", "session_key"):
        value = data.get(key)
        if isinstance(value, str) and value.strip():
            session = value.strip()
            break
    if not session:
        raise RpcHandlerError(
            "INVALID_REQUEST",
            "review 需要 session（会话键）",
            details={"missing": "session"},
        )
    raise RpcHandlerError(
        "REVIEW_SESSION_CHANGES_UNAVAILABLE",
        "pyengine 没有会话文件改动台账，无法产出真实 diff",
        retryable=False,
        details={
            "missing": "sessions.fileChanges（会话文件改动台账）",
            "session": session,
            "engine": "pyengine",
        },
    )


@_d.method("harness.ledger.status", scope="operator.read")
async def _handle_harness_ledger_status(params: Any, ctx: RpcContext) -> dict[str, Any]:
    _ensure_object(params)
    return {
        "ok": False,
        "enabled": False,
        "error": (
            "pyengine 未提供 harness 台账（Rust harness::ledger 是 Rust 侧 SQLite 观测面）；"
            "有意不返回 0 条即健康的假读数"
        ),
        "code": "LEDGER_UNAVAILABLE",
    }
