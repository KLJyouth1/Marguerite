"""Marguerite 只读洞察面：Fleet / 记忆分层 / 知识图谱 / 项目图谱。

Web UI 的 ``/fleet`` 与 ``/graph`` 首屏直接调用下面四个方法。Rust 网关已在
``core/src/gateway/fleet.rs``、``core/src/gateway/kb.rs`` 与
``core/src/memory/gateway.rs`` 实现；Python 引擎此前没有注册它们，于是语义
路由到 Python 侧时整页报 ``Method not found``。本模块按 Rust 的返回结构逐字段
补齐只读视图（字段名、单位、可选字段的缺省表现保持一致）。

数据来源（复用既有真源，不新建第二份业务真相）
--------------------------------------------
- ``fleet.list``          ← 运行中的 ``config.llm``，按 Rust
  ``FleetConfig::with_defaults`` 派生 architect / builder / reviewer 三角色。
- ``memory.layers.status`` ← ``ctx.memory_managers`` 的真实计数，外加共享
  agent memory 库里 ``status='active'`` 的条目数。
- ``kb.status``           ← ``MARGUERITE_INDEX_ROOT`` 下的 ``content.sqlite3``
  （只读打开；库不存在 = 真实空库，不创建）。
- ``kb.graph.view``       ← 共享 ``<data_dir>/marguerite_experience.db``，复刻
  Rust ``kb::graph`` 的启发式实体/关系抽取（确定性、零 NLP 依赖）。
- ``graph.project.list``  ← 共享 ``<data_dir>/project_graphs/*.json``。

失败一律走 RPC 错误通道（:class:`RpcHandlerError`），不把 ``error`` 塞进 result。
"""

from __future__ import annotations

import json
import sqlite3
from pathlib import Path
from typing import Any

from starlette.concurrency import run_in_threadpool

from opensquilla.gateway.content_index import index_root, marguerite_data_dir
from opensquilla.gateway.rpc import RpcContext, RpcHandlerError, get_dispatcher

_d = get_dispatcher()


# --------------------------------------------------------------------------- #
# fleet.list
# --------------------------------------------------------------------------- #

#: 与 Rust ``FleetConfig::with_defaults`` 同源的默认三角色。
_FLEET_ROLE_TEMPLATES: tuple[tuple[str, str, str, str, int, str], ...] = (
    (
        "architect",
        "架构师",
        "Architect",
        "Deep",
        1,
        "你是架构师，负责分析需求、设计方案、拆解任务。输出结构化计划。",
    ),
    (
        "builder",
        "构建者",
        "Builder",
        "Fast",
        3,
        "你是构建者，负责按计划执行任务、调用工具、编写代码。简洁高效。",
    ),
    (
        "reviewer",
        "审查者",
        "Reviewer",
        "Standard",
        1,
        "你是审查者，负责验证结果、发现问题、给出改进建议。严格但建设性。",
    ),
)


@_d.method("fleet.list", scope="operator.read")
async def _handle_fleet_list(params: dict | None, ctx: RpcContext) -> dict[str, Any]:
    if params is not None and not isinstance(params, dict):
        raise ValueError("params must be an object")

    llm = getattr(getattr(ctx, "config", None), "llm", None)
    provider = str(getattr(llm, "provider", "") or "").strip()
    model = str(getattr(llm, "model", "") or "").strip()
    if not provider or not model:
        raise RpcHandlerError(
            "FLEET_CONFIG_UNAVAILABLE",
            "fleet.list 需要 config.llm.provider / config.llm.model；当前配置未提供，无法派生角色",
            details={"provider": provider, "model": model},
        )

    roles: list[dict[str, Any]] = []
    for role_id, label, kind, reasoning, concurrency, system_prompt in _FLEET_ROLE_TEMPLATES:
        # Rust 在 architect 上把 chat 模型换成同族 reasoner；保持同一派生规则。
        role_model = model.replace("chat", "reasoner") if role_id == "architect" else model
        roles.append(
            {
                "role_id": role_id,
                "label": label,
                "kind": kind,
                "provider": provider,
                "model": role_model,
                "reasoning": reasoning,
                "max_concurrency": concurrency,
                "system_prompt": system_prompt,
            }
        )

    return {
        "roles": roles,
        "default_role": "builder",
        "failover_chain": ["builder", "architect"],
        "enabled": False,
    }


# --------------------------------------------------------------------------- #
# memory.layers.status
# --------------------------------------------------------------------------- #


def _integer_or_none(value: Any) -> int | None:
    if isinstance(value, bool) or not isinstance(value, int):
        return None
    return value


def _layer(
    *,
    layer_id: str,
    name: str,
    module: str,
    implemented: bool,
    rpc: list[str],
    count: int | None,
) -> dict[str, Any]:
    return {
        "id": layer_id,
        "name": name,
        "module": module,
        "implemented": implemented,
        "rpc": rpc,
        # 与 Rust 同义：reachable = 该层声明了 RPC；未实现的层没有可调用面。
        "reachable": bool(rpc),
        "count": count,
    }


@_d.method("memory.layers.status", scope="operator.read")
async def _handle_memory_layers_status(
    params: dict | None, ctx: RpcContext
) -> dict[str, Any]:
    if params is not None and not isinstance(params, dict):
        raise ValueError("params must be an object")

    managers = getattr(ctx, "memory_managers", None) or {}
    manager = managers[sorted(managers)[0]] if managers else None

    long_term_count: int | None = None
    if manager is not None:
        try:
            status = await manager.status()
        except Exception as exc:  # noqa: BLE001 — 转成带 code 的 RPC 错误
            raise RpcHandlerError(
                "MEMORY_STATUS_DEGRADED",
                f"读取记忆管理器状态失败：{type(exc).__name__}: {exc}",
                retryable=True,
                details={"agent_id": getattr(manager, "agent_id", "")},
            ) from exc
        long_term_count = _integer_or_none(status.get("file_count"))

    memory_cfg = getattr(getattr(ctx, "config", None), "memory", None)
    auto_capture_enabled = bool(getattr(memory_cfg, "auto_capture_enabled", True)) and (
        str(getattr(memory_cfg, "capture_mode", "") or "") != "off"
    )

    # 与 Rust 的 8 层 id/name/module 逐字段对齐；implemented/reachable/count 报
    # Python 侧真实情况：未实现的层不给 rpc、不填计数（None），不用 0 冒充「已测量」。
    # experience/behavior/cross_project 与 Rust 一样不提供计数口径（None）。
    layers = [
        _layer(
            layer_id="sensory",
            name="感知记忆",
            module="memory::sensory",
            implemented=False,
            rpc=[],
            count=None,
        ),
        _layer(
            layer_id="short_term",
            name="短期记忆",
            module="memory::short_term",
            implemented=False,
            rpc=[],
            count=None,
        ),
        _layer(
            layer_id="long_term",
            name="长期记忆",
            module="memory::long_term",
            implemented=True,
            rpc=["memory.list", "memory.search", "memory.show"],
            count=long_term_count,
        ),
        _layer(
            layer_id="experience",
            name="经验记忆",
            module="memory::experience",
            implemented=False,
            rpc=[],
            count=None,
        ),
        _layer(
            layer_id="recall",
            name="召回/回忆",
            module="memory::recall",
            implemented=False,
            rpc=[],
            count=None,
        ),
        _layer(
            layer_id="behavior",
            name="行为记忆",
            module="memory::behavior",
            implemented=False,
            rpc=[],
            count=None,
        ),
        _layer(
            layer_id="cross_project",
            name="跨项目记忆",
            module="memory::cross_project",
            implemented=False,
            rpc=[],
            count=None,
        ),
        _layer(
            layer_id="tiered",
            name="分层稀疏记忆",
            module="memory::inject",
            implemented=False,
            rpc=[],
            count=None,
        ),
    ]

    return {"autoCaptureEnabled": auto_capture_enabled, "layers": layers}


# --------------------------------------------------------------------------- #
# kb.status
# --------------------------------------------------------------------------- #


def _kb_status_snapshot() -> dict[str, Any]:
    """只读读取内容索引；库不存在 = 真实空库（不 mkdir、不建表）。"""
    db_path = index_root() / "content.sqlite3"
    documents = 0
    fts = False
    last_build: dict[str, Any] = {}

    if db_path.is_file():
        try:
            conn = sqlite3.connect(
                f"file:{db_path.as_posix()}?mode=ro", uri=True, timeout=5.0
            )
            try:
                conn.row_factory = sqlite3.Row
                documents = int(
                    conn.execute("SELECT COUNT(*) FROM document").fetchone()[0]
                )
                row = conn.execute(
                    "SELECT value FROM meta WHERE key = 'last_build'"
                ).fetchone()
                if row is not None:
                    parsed = json.loads(row["value"])
                    last_build = parsed if isinstance(parsed, dict) else {}
                fts = (
                    conn.execute(
                        "SELECT 1 FROM sqlite_master "
                        "WHERE type = 'table' AND name = 'document_fts'"
                    ).fetchone()
                    is not None
                )
            finally:
                conn.close()
        except sqlite3.Error as exc:
            raise RpcHandlerError(
                "KB_STATUS_UNAVAILABLE",
                f"读取内容索引 {db_path} 失败：{type(exc).__name__}: {exc}",
                retryable=True,
            ) from exc

    size_bytes = 0
    for suffix in ("", "-wal", "-shm"):
        try:
            size_bytes += db_path.with_name(db_path.name + suffix).stat().st_size
        except OSError:
            continue

    # Python 索引不切块：每篇文档就是一个可检索单元，`chunks` 因此等于文档数。
    # duplicates/denoised/rejected 没有对应计分器，如实报 0（从未拒绝过入库）。
    return {
        "documents": documents,
        "chunks": documents,
        "engine": "bm25" if fts else "local",
        "persisted": db_path.is_file(),
        "storePath": str(db_path),
        "duplicatesRejected": 0,
        "denoisedDropped": 0,
        "rejected": 0,
        "lastIngestAt": last_build.get("builtAt"),
        "sizeBytes": size_bytes,
        "path": str(db_path),
        "duplicateRejected": 0,
        "denoisedRejected": 0,
        "audit": {
            "ok": True,
            "skipped": True,
            "issues": ["audit_not_supported:pyengine"],
            "chunkTotal": documents,
        },
        "lastError": None,
    }


@_d.method("kb.status", scope="operator.read")
async def _handle_kb_status(params: dict | None, ctx: RpcContext) -> dict[str, Any]:
    if params is not None and not isinstance(params, dict):
        raise ValueError("params must be an object")
    snapshot = await run_in_threadpool(_kb_status_snapshot)
    memory_cfg = getattr(getattr(ctx, "config", None), "memory", None)
    snapshot["autoRecallEnabled"] = bool(
        getattr(memory_cfg, "auto_recall_enabled", True)
    )
    return snapshot


# --------------------------------------------------------------------------- #
# kb.graph.view
# --------------------------------------------------------------------------- #

# Rust ``kb::graph`` 的抽取规则原样移植：零 NLP 依赖、确定性、可复现。
_IGNORE_SUBJECTS = frozenset(
    {
        "The", "A", "An", "It", "This", "That", "These", "Those", "When", "Then",
        "If", "For", "In", "On", "At", "To", "Of", "As", "But", "Or", "And", "We",
        "They", "You", "He", "She", "I",
    }
)

_OBJECT_STOPWORDS = frozenset(
    {
        "the", "a", "an", "and", "or", "but", "of", "to", "in", "on", "for",
        "with", "is", "are", "was", "were", "be", "been", "being", "it", "this",
        "that", "as", "at", "by", "from", "not", "no",
    }
)

_RELATION_CONNECTORS: tuple[tuple[str, str], ...] = (
    (" is a ", "is_a"),
    (" is an ", "is_a"),
    (" uses ", "uses"),
    (" implements ", "implements"),
    (" provides ", "provides"),
)


def _is_capitalized_word(word: str) -> bool:
    return bool(word) and word[0].isupper()


def _strip_trailing_nonword(value: str) -> str:
    end = len(value)
    while end > 0:
        char = value[end - 1]
        if char.isalnum() or char == " ":
            break
        end -= 1
    return value[:end].strip()


def _extract_entities(text: str) -> list[str]:
    entities: list[str] = []

    index = 0
    while index < len(text):
        if text[index] != '"':
            index += 1
            continue
        closing = text.find('"', index + 1)
        content = text[index + 1 : closing if closing >= 0 else len(text)].strip()
        if len(content) >= 3 and any(char.isalpha() for char in content):
            entities.append(content)
        index = (closing + 1) if closing >= 0 else len(text)

    words = text.split()
    cursor = 0
    while cursor < len(words):
        if not _is_capitalized_word(words[cursor]):
            cursor += 1
            continue
        run: list[str] = []
        probe = cursor
        while probe < len(words) and _is_capitalized_word(words[probe]) and len(run) < 3:
            run.append(words[probe])
            probe += 1
        if len(run) == 1 and run[0] in _IGNORE_SUBJECTS:
            cursor = probe
            continue
        entity = _strip_trailing_nonword(" ".join(run))
        if entity and any(char.isalpha() for char in entity):
            entities.append(entity)
        cursor = probe

    seen: set[str] = set()
    unique: list[str] = []
    for entity in entities:
        if entity not in seen:
            seen.add(entity)
            unique.append(entity)
    return unique


def _entity_at_left(text: str, pos: int) -> str | None:
    words = list(reversed(text[:pos].split()))
    run: list[str] = []
    for word in words:
        if _is_capitalized_word(word) and len(run) < 3:
            run.append(word)
        else:
            break
    while run and run[-1] in _IGNORE_SUBJECTS:
        run.pop()
    if not run:
        return None
    run.reverse()
    entity = _strip_trailing_nonword(" ".join(run))
    return entity if any(char.isalpha() for char in entity) else None


def _strip_trailing_non_alnum(value: str) -> str:
    end = len(value)
    while end > 0 and not value[end - 1].isalnum():
        end -= 1
    return value[:end]


def _phrase_at_right(text: str, pos: int) -> str | None:
    run: list[str] = []
    for word in text[pos:].split():
        bare = _strip_trailing_non_alnum(word)
        if not bare or len(run) >= 3:
            break
        run.append(bare)
    while run and (run[-1].lower() in _OBJECT_STOPWORDS or not run[-1]):
        run.pop()
    if not run:
        return None
    phrase = " ".join(run)
    return phrase if any(char.isalpha() for char in phrase) else None


def _extract_relations(text: str) -> list[tuple[str, str, str]]:
    relations: list[tuple[str, str, str]] = []
    for pattern, kind in _RELATION_CONNECTORS:
        search_from = 0
        while True:
            found = text.find(pattern, search_from)
            if found < 0:
                break
            right_pos = found + len(pattern)
            source = _entity_at_left(text, found)
            target = _phrase_at_right(text, right_pos)
            if source and target and source != target:
                relations.append((source, target, kind))
            search_from = right_pos
    return relations


def _read_recent_experiences(db_path: Path) -> list[tuple[str, str]]:
    """最近 100 条未删除经验（与 Rust ``ExperienceLedger::list_recent(100)`` 同序）。"""

    conn = sqlite3.connect(f"file:{db_path.as_posix()}?mode=ro", uri=True, timeout=5.0)
    try:
        conn.row_factory = sqlite3.Row
        rows = conn.execute(
            "SELECT id, title, body FROM experience_ledger "
            "WHERE deleted_at IS NULL ORDER BY created_at DESC LIMIT 100"
        ).fetchall()
    finally:
        conn.close()
    return [(f"exp:{row['id']}", f"{row['title']} {row['body']}") for row in rows]


def _build_graph(
    documents: list[tuple[str, str]],
) -> tuple[list[dict[str, Any]], list[dict[str, Any]]]:
    entities: set[str] = set()
    # Rust 用 (from, to, kind) 去重并累加权重；dict 保持首次插入顺序。
    weights: dict[tuple[str, str, str], float] = {}

    def add_edge(source: str, target: str, kind: str, delta: float) -> None:
        key = (source, target, kind)
        weights[key] = weights.get(key, 0.0) + delta

    for _doc_id, text in documents:
        doc_entities = _extract_entities(text)
        relations = _extract_relations(text)
        entities.update(doc_entities)
        for index, first in enumerate(doc_entities):
            for second in doc_entities[index + 1 :]:
                left, right = (first, second) if first <= second else (second, first)
                add_edge(left, right, "co_occurs", 1.0)
        for source, target, kind in relations:
            entities.add(source)
            entities.add(target)
            add_edge(source, target, kind, 2.0)

    degree: dict[str, int] = {}
    edges: list[dict[str, Any]] = []
    for (source, target, kind), weight in weights.items():
        degree[source] = degree.get(source, 0) + 1
        degree[target] = degree.get(target, 0) + 1
        edges.append({"from": source, "to": target, "kind": kind, "weight": weight})

    nodes = [{"id": entity, "degree": degree.get(entity, 0)} for entity in sorted(entities)]
    return nodes, edges


@_d.method("kb.graph.view", scope="operator.read")
async def _handle_kb_graph_view(params: dict | None, ctx: RpcContext) -> dict[str, Any]:
    if params is not None and not isinstance(params, dict):
        raise ValueError("params must be an object")

    db_path = marguerite_data_dir() / "marguerite_experience.db"
    # 台账不存在 = 尚未产生经验（与 Rust 相同的「真实空图」），不是故障。
    if not db_path.is_file():
        return {"ok": True, "nodes": [], "edges": [], "entity_count": 0, "edge_count": 0}

    try:
        documents = await run_in_threadpool(_read_recent_experiences, db_path)
    except Exception as exc:  # noqa: BLE001 — 转成带 code 的 RPC 错误
        raise RpcHandlerError(
            "KB_AUTO_INDEX_FAILED",
            f"读取经验台账 {db_path} 失败：{type(exc).__name__}: {exc}",
        ) from exc

    nodes, edges = _build_graph(documents)
    return {
        "ok": True,
        "nodes": nodes,
        "edges": edges,
        "entity_count": len(nodes),
        "edge_count": len(edges),
    }


# --------------------------------------------------------------------------- #
# graph.project.list
# --------------------------------------------------------------------------- #


def _list_project_graphs() -> list[dict[str, Any]]:
    directory = marguerite_data_dir() / "project_graphs"
    if not directory.is_dir():
        return []
    try:
        paths = sorted(directory.glob("*.json"))
    except OSError as exc:
        raise RpcHandlerError(
            "GRAPH_STORE_UNAVAILABLE",
            f"读取项目图谱目录 {directory} 失败：{type(exc).__name__}: {exc}",
        ) from exc

    items: list[dict[str, Any]] = []
    for path in paths:
        try:
            payload = json.loads(path.read_text(encoding="utf-8", errors="replace"))
        except (OSError, ValueError):
            # 与 Rust `list()` 一致：解析不了的单个文件跳过，不拖垮整个列表。
            continue
        if not isinstance(payload, dict):
            continue
        nodes = payload.get("nodes")
        edges = payload.get("edges")
        if not isinstance(nodes, list) or not isinstance(edges, list):
            continue
        items.append(
            {
                # 文件名的 stem 就是 Rust `key_for(project)` 的稳定哈希。
                "key": path.stem,
                "project": str(payload.get("project") or path.stem),
                "nodes": len(nodes),
                "edges": len(edges),
            }
        )
    items.sort(key=lambda item: item["project"])
    return items


@_d.method("graph.project.list", scope="operator.read")
async def _handle_graph_project_list(
    params: dict | None, ctx: RpcContext
) -> dict[str, Any]:
    if params is not None and not isinstance(params, dict):
        raise ValueError("params must be an object")
    items = await run_in_threadpool(_list_project_graphs)
    return {"items": items, "total": len(items)}
