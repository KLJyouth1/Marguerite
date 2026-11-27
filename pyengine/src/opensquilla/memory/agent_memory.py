"""Agent 记忆子系统：筛选、过期、溯源、版本，以及长任务驻留与复用。

与既有 `memory/store.py` 的关系
-------------------------------
既有 store 管的是"会话摘要 + 检索结果 + 向量缓存"，没有**单条记忆**的生命周期。
这里新增一张记录级账本，不改既有表：

- `memory_item`     一条记忆的当前态（含来源、TTL、置信度、状态）
- `memory_revision` 版本历史（谁、何时、为什么改）
- `task_state`      长任务驻留（阶段、文件指纹、决策、下一步）
- `context_cache`   组装结果的缓存（用于统计真实命中率）
- `code_graph`      代码依赖图（schema 与 `/graph` 的 ProjectGraph 对齐）
- `metric`          命中/未命中计数，供读数

写入纪律：每条记忆必须带 `source_kind + source_ref`；没有来源直接拒绝（ValueError），
不生成"看起来合理但无法追溯"的记忆。
"""

from __future__ import annotations

import hashlib
import json
import os
import re
import sqlite3
import time
from collections.abc import Iterable, Sequence
from dataclasses import dataclass
from pathlib import Path
from typing import Any

from opensquilla.gateway.content_index import tokenize

SOURCE_KINDS = {"session", "file", "task", "user", "agent"}
MEMORY_KINDS = {"ephemeral", "task", "fact", "project", "decision"}

#: 默认 TTL（秒）。写入时可覆盖；`project` 永不过期。
DEFAULT_TTL_SECONDS: dict[str, int | None] = {
    "ephemeral": 24 * 3600,
    "task": 7 * 24 * 3600,
    "fact": 90 * 24 * 3600,
    "decision": 180 * 24 * 3600,
    "project": None,
}

#: 上下文里不同 kind 的权重：决策 > 事实 > 任务 > 项目 > 临时。
KIND_WEIGHTS = {
    "decision": 1.25,
    "fact": 1.15,
    "task": 1.0,
    "project": 0.95,
    "ephemeral": 0.6,
}

_PY_IMPORT_RE = re.compile(r"^\s*(?:from\s+([\w\.]+)\s+import|import\s+([\w\.]+))", re.MULTILINE)
_RS_USE_RE = re.compile(r"^\s*(?:pub\s+)?use\s+((?:crate|super|self)::[\w:]+)", re.MULTILINE)
_TS_IMPORT_RE = re.compile(r"""(?:from\s+['"]([^'"]+)['"]|require\(\s*['"]([^'"]+)['"]\s*\))""")
_SKIP_DIRS = {
    ".git",
    "node_modules",
    "target",
    "dist",
    "__pycache__",
    ".venv",
    "venv",
    ".mypy_cache",
    ".pytest_cache",
    "coverage",
}


def memory_root() -> Path:
    override = os.environ.get("MARGUERITE_AGENT_MEMORY_DB", "").strip()
    if override:
        return Path(override).expanduser()
    base = os.environ.get("MARGUERITE_HOME", "").strip()
    if base:
        return Path(base).expanduser() / "memory" / "agent_memory.db"
    from opensquilla.paths import default_opensquilla_home  # noqa: PLC0415

    return default_opensquilla_home() / "memory" / "agent_memory.db"


def _now() -> float:
    return time.time()


def _normalize(text: str) -> str:
    return re.sub(r"\s+", " ", (text or "").strip())


@dataclass
class TaskState:
    task_id: str
    project: str
    phase: str
    summary: str
    files: list[dict[str, Any]]
    decisions: list[str]
    next_steps: list[str]
    rev: int
    updated_at: float


class AgentMemory:
    def __init__(self, db_path: Path | str | None = None) -> None:
        self.db_path = Path(db_path) if db_path else memory_root()
        self.db_path.parent.mkdir(parents=True, exist_ok=True)
        self._conn: sqlite3.Connection | None = None

    # -- 连接 --------------------------------------------------------------
    def connect(self) -> sqlite3.Connection:
        if self._conn is not None:
            return self._conn
        conn = sqlite3.connect(self.db_path, timeout=5.0, check_same_thread=False)
        conn.row_factory = sqlite3.Row
        conn.execute("PRAGMA journal_mode=WAL")
        conn.execute("PRAGMA busy_timeout=5000")
        conn.execute("PRAGMA synchronous=NORMAL")
        conn.executescript(
            """
            CREATE TABLE IF NOT EXISTS meta(
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS memory_item(
                id TEXT PRIMARY KEY,
                kind TEXT NOT NULL,
                scope TEXT NOT NULL,
                project TEXT NOT NULL,
                task_id TEXT NOT NULL,
                title TEXT NOT NULL,
                body TEXT NOT NULL,
                content_hash TEXT NOT NULL,
                source_kind TEXT NOT NULL,
                source_ref TEXT NOT NULL,
                source_session TEXT NOT NULL,
                source_turn TEXT NOT NULL,
                actor TEXT NOT NULL,
                created_by TEXT NOT NULL DEFAULT '',
                created_at REAL NOT NULL,
                updated_at REAL NOT NULL,
                version INTEGER NOT NULL,
                status TEXT NOT NULL,
                supersedes TEXT NOT NULL,
                ttl_seconds INTEGER,
                expires_at REAL,
                confidence REAL NOT NULL,
                pinned INTEGER NOT NULL,
                tokens TEXT NOT NULL,
                tags TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS memory_status ON memory_item(status);
            CREATE INDEX IF NOT EXISTS memory_scope ON memory_item(scope, project);
            CREATE INDEX IF NOT EXISTS memory_task ON memory_item(task_id);
            CREATE TABLE IF NOT EXISTS memory_revision(
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                item_id TEXT NOT NULL,
                version INTEGER NOT NULL,
                title TEXT NOT NULL,
                body TEXT NOT NULL,
                actor TEXT NOT NULL,
                reason TEXT NOT NULL,
                changed_at REAL NOT NULL,
                source_ref TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS revision_item ON memory_revision(item_id);
            CREATE TABLE IF NOT EXISTS task_state(
                task_id TEXT PRIMARY KEY,
                project TEXT NOT NULL,
                phase TEXT NOT NULL,
                summary TEXT NOT NULL,
                files TEXT NOT NULL,
                decisions TEXT NOT NULL,
                next_steps TEXT NOT NULL,
                updated_at REAL NOT NULL,
                rev INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS context_cache(
                key TEXT PRIMARY KEY,
                text TEXT NOT NULL,
                items TEXT NOT NULL DEFAULT '[]',
                nbytes INTEGER NOT NULL,
                created_at REAL NOT NULL,
                last_hit REAL NOT NULL,
                hits INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS code_graph(
                project TEXT PRIMARY KEY,
                graph_json TEXT NOT NULL,
                built_at REAL NOT NULL,
                source_hash TEXT NOT NULL,
                nodes INTEGER NOT NULL,
                edges INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS metric(
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                name TEXT NOT NULL,
                ts REAL NOT NULL,
                value REAL NOT NULL,
                meta TEXT NOT NULL
            );
            """
        )
        conn.execute("INSERT OR IGNORE INTO meta(key, value) VALUES ('generation', '0')")
        try:
            conn.execute("ALTER TABLE context_cache ADD COLUMN items TEXT NOT NULL DEFAULT '[]'")
        except sqlite3.OperationalError:
            pass
        try:
            conn.execute("ALTER TABLE memory_item ADD COLUMN created_by TEXT NOT NULL DEFAULT ''")
        except sqlite3.OperationalError:
            pass
        conn.commit()
        self._conn = conn
        return conn

    def close(self) -> None:
        if self._conn is not None:
            self._conn.close()
            self._conn = None

    # -- 内部 --------------------------------------------------------------
    def _generation(self) -> int:
        row = self.connect().execute("SELECT value FROM meta WHERE key='generation'").fetchone()
        return int(row["value"]) if row else 0

    def _bump_generation(self) -> None:
        conn = self.connect()
        conn.execute(
            "UPDATE meta SET value = CAST(CAST(value AS INTEGER) + 1 AS TEXT) WHERE key='generation'"  # noqa: E501
        )
        conn.commit()

    def _metric(self, name: str, value: float, meta: dict[str, Any] | None = None) -> None:
        conn = self.connect()
        conn.execute(
            "INSERT INTO metric(name, ts, value, meta) VALUES (?, ?, ?, ?)",
            (name, _now(), float(value), json.dumps(meta or {}, ensure_ascii=False)),
        )
        # 指标必须自己落盘：`context_for_task` 的缓存命中分支在此之后直接 return，
        # 没有别的 commit 机会，不提交就会让「命中率」在进程重启后凭空归零。
        conn.commit()

    @staticmethod
    def _identity(kind: str, scope: str, project: str, task_id: str, title: str) -> str:
        raw = f"{kind}|{scope}|{project}|{task_id}|{_normalize(title)}".encode()
        return "mem_" + hashlib.sha1(raw).hexdigest()[:16]

    def _row_to_item(self, row: sqlite3.Row) -> dict[str, Any]:
        return {
            "id": row["id"],
            "kind": row["kind"],
            "scope": row["scope"],
            "project": row["project"],
            "taskId": row["task_id"],
            "title": row["title"],
            "body": row["body"],
            "contentHash": row["content_hash"],
            "version": row["version"],
            "status": row["status"],
            "supersedes": row["supersedes"] or None,
            "confidence": row["confidence"],
            "pinned": bool(row["pinned"]),
            "ttlSeconds": row["ttl_seconds"],
            "expiresAt": row["expires_at"],
            "createdAt": row["created_at"],
            "updatedAt": row["updated_at"],
            "tags": json.loads(row["tags"] or "[]"),
            "provenance": {
                "sourceKind": row["source_kind"],
                "sourceRef": row["source_ref"],
                "session": row["source_session"],
                "turn": row["source_turn"],
                "createdBy": row["created_by"] or row["actor"],
                "updatedBy": row["actor"],
            },
        }

    # -- 写入 --------------------------------------------------------------
    def put(
        self,
        kind: str,
        title: str,
        body: str,
        *,
        scope: str = "global",
        project: str = "",
        task_id: str = "",
        source_kind: str,
        source_ref: str,
        source_session: str = "",
        source_turn: str = "",
        actor: str = "agent",
        ttl_seconds: int | None = None,
        confidence: float = 0.7,
        tags: Sequence[str] = (),
        pinned: bool = False,
        supersede: bool = False,
        reason: str = "",
    ) -> dict[str, Any]:
        if kind not in MEMORY_KINDS:
            raise ValueError(f"未知记忆类型：{kind}（允许：{sorted(MEMORY_KINDS)}）")
        if source_kind not in SOURCE_KINDS:
            raise ValueError(f"未知来源类型：{source_kind}（允许：{sorted(SOURCE_KINDS)}）")
        if not (source_ref or "").strip():
            raise ValueError("记忆必须带 source_ref：说清来自哪个会话/文件/任务")
        title = _normalize(title)
        body = (body or "").strip()
        if not title or not body:
            raise ValueError("标题与正文都不能为空")
        if ttl_seconds is None:
            ttl_seconds = DEFAULT_TTL_SECONDS.get(kind)
        now = _now()
        expires_at = None if ttl_seconds is None else now + int(ttl_seconds)
        content_hash = hashlib.sha256(_normalize(body).encode("utf-8")).hexdigest()
        item_id = self._identity(kind, scope, project, task_id, title)
        conn = self.connect()
        existing = conn.execute("SELECT * FROM memory_item WHERE id = ?", (item_id,)).fetchone()

        if existing and existing["status"] == "active" and existing["content_hash"] == content_hash:
            conn.execute(
                "UPDATE memory_item SET updated_at = ?, confidence = MAX(confidence, ?), "
                "pinned = MAX(pinned, ?) WHERE id = ?",
                (now, float(confidence), int(pinned), item_id),
            )
            conn.commit()
            self._bump_generation()
            self._metric("memory_put", 1, {"id": item_id, "deduped": True})
            return {
                "id": item_id,
                "version": existing["version"],
                "deduped": True,
                "created": False,
            }

        version = 1
        supersedes = ""
        if existing:
            version = int(existing["version"]) + 1
            supersedes = item_id
            conn.execute(
                """
                INSERT INTO memory_revision(
                    item_id, version, title, body, actor, reason, changed_at, source_ref
                ) VALUES (?, ?, ?, ?, ?, ?, ?, ?)
                """,
                (
                    item_id,
                    existing["version"],
                    existing["title"],
                    existing["body"],
                    existing["actor"],
                    reason or "superseded",
                    now,
                    existing["source_ref"],
                ),
            )
            conn.execute(
                """
                UPDATE memory_item SET title=?, body=?, content_hash=?, source_kind=?,
                    source_ref=?, source_session=?, source_turn=?, actor=?, updated_at=?,
                    version=?, status='active', supersedes=?, ttl_seconds=?, expires_at=?,
                    confidence=?, pinned=?, tokens=?, tags=?
                WHERE id=?
                """,
                (
                    title,
                    body,
                    content_hash,
                    source_kind,
                    source_ref,
                    source_session,
                    source_turn,
                    actor,
                    now,
                    version,
                    supersedes,
                    ttl_seconds,
                    expires_at,
                    float(confidence),
                    int(pinned),
                    " ".join(tokenize(f"{title} {body}")),
                    json.dumps(list(tags), ensure_ascii=False),
                    item_id,
                ),
            )
        else:
            conn.execute(
                """
                INSERT INTO memory_item(
                    id, kind, scope, project, task_id, title, body, content_hash,
                    source_kind, source_ref, source_session, source_turn, actor, created_by,
                    created_at, updated_at, version, status, supersedes,
                    ttl_seconds, expires_at, confidence, pinned, tokens, tags
                ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 'active', '',
                          ?, ?, ?, ?, ?, ?)
                """,
                (
                    item_id,
                    kind,
                    scope,
                    project,
                    task_id,
                    title,
                    body,
                    content_hash,
                    source_kind,
                    source_ref,
                    source_session,
                    source_turn,
                    actor,
                    actor,
                    now,
                    now,
                    version,
                    ttl_seconds,
                    expires_at,
                    float(confidence),
                    int(pinned),
                    " ".join(tokenize(f"{title} {body}")),
                    json.dumps(list(tags), ensure_ascii=False),
                ),
            )
        conn.commit()
        self._bump_generation()
        self._metric("memory_put", 1, {"id": item_id, "deduped": False, "version": version})
        return {
            "id": item_id,
            "version": version,
            "deduped": False,
            "created": existing is None,
            "supersedes": supersedes or None,
        }

    def update(
        self,
        item_id: str,
        *,
        title: str | None = None,
        body: str | None = None,
        actor: str,
        reason: str,
        confidence: float | None = None,
    ) -> dict[str, Any]:
        row = (
            self.connect().execute("SELECT * FROM memory_item WHERE id = ?", (item_id,)).fetchone()
        )
        if row is None:
            raise KeyError(item_id)
        new_title = _normalize(title) if title is not None else row["title"]
        new_body = (body if body is not None else row["body"]).strip()
        if not new_title or not new_body:
            raise ValueError("标题与正文都不能为空")
        now = _now()
        conn = self.connect()
        conn.execute(
            """
            INSERT INTO memory_revision(
                item_id, version, title, body, actor, reason, changed_at, source_ref
            ) VALUES (?, ?, ?, ?, ?, ?, ?, ?)
            """,
            (
                item_id,
                row["version"],
                row["title"],
                row["body"],
                actor,
                reason,
                now,
                row["source_ref"],
            ),
        )
        conn.execute(
            """
            UPDATE memory_item SET title=?, body=?, content_hash=?, version=version+1,
                updated_at=?, actor=?, confidence=?, tokens=?
            WHERE id=?
            """,
            (
                new_title,
                new_body,
                hashlib.sha256(_normalize(new_body).encode("utf-8")).hexdigest(),
                now,
                actor,
                float(confidence if confidence is not None else row["confidence"]),
                " ".join(tokenize(f"{new_title} {new_body}")),
                item_id,
            ),
        )
        conn.commit()
        self._bump_generation()
        self._metric("memory_update", 1, {"id": item_id, "actor": actor})
        return {"id": item_id, "version": int(row["version"]) + 1}

    # -- 读取 --------------------------------------------------------------
    def get(self, item_id: str, *, include_history: bool = True) -> dict[str, Any]:
        conn = self.connect()
        row = conn.execute("SELECT * FROM memory_item WHERE id = ?", (item_id,)).fetchone()
        if row is None:
            raise KeyError(item_id)
        item = self._row_to_item(row)
        if include_history:
            history = [
                {
                    "version": record["version"],
                    "title": record["title"],
                    "body": record["body"],
                    "actor": record["actor"],
                    "reason": record["reason"],
                    "changedAt": record["changed_at"],
                    "sourceRef": record["source_ref"],
                }
                for record in conn.execute(
                    "SELECT * FROM memory_revision WHERE item_id = ? ORDER BY version ASC",
                    (item_id,),
                ).fetchall()
            ]
            item["history"] = history
        return item

    def list_items(
        self,
        *,
        kinds: Iterable[str] | None = None,
        project: str | None = None,
        task_id: str | None = None,
        include: Iterable[str] = (),
        limit: int = 50,
        offset: int = 0,
    ) -> dict[str, Any]:
        statuses = {"active"}
        statuses.update(include)
        params: list[Any] = []
        where = [f"status IN ({','.join('?' for _ in statuses)})"]
        params.extend(sorted(statuses))
        if kinds:
            kind_list = list(kinds)
            where.append(f"kind IN ({','.join('?' for _ in kind_list)})")
            params.extend(kind_list)
        if project:
            where.append("project = ?")
            params.append(project)
        if task_id:
            where.append("task_id = ?")
            params.append(task_id)
        conn = self.connect()
        total = conn.execute(
            f"SELECT COUNT(*) AS n FROM memory_item WHERE {' AND '.join(where)}", params
        ).fetchone()["n"]
        rows = conn.execute(
            f"""
            SELECT * FROM memory_item WHERE {" AND ".join(where)}
            ORDER BY pinned DESC, updated_at DESC
            LIMIT ? OFFSET ?
            """,
            [*params, max(1, min(int(limit), 200)), max(0, int(offset))],
        ).fetchall()
        return {
            "ok": True,
            "total": total,
            "items": [self._row_to_item(row) for row in rows],
        }

    def search(
        self,
        query: str,
        *,
        kinds: Iterable[str] | None = None,
        project: str | None = None,
        include_expired: bool = False,
        limit: int = 20,
    ) -> dict[str, Any]:
        query = (query or "").strip()
        terms = tokenize(query)
        if not terms:
            return {"ok": True, "query": query, "total": 0, "items": []}
        conn = self.connect()
        where = ["status = 'active'"] if not include_expired else ["1=1"]
        params: list[Any] = []
        if kinds:
            kind_list = list(kinds)
            where.append(f"kind IN ({','.join('?' for _ in kind_list)})")
            params.extend(kind_list)
        if project:
            where.append("project = ?")
            params.append(project)
        rows = conn.execute(
            f"SELECT * FROM memory_item WHERE {' AND '.join(where)} LIMIT 2000", params
        ).fetchall()
        now = _now()
        scored = []
        for row in rows:
            if row["expires_at"] is not None and row["expires_at"] < now and not row["pinned"]:
                if not include_expired:
                    continue
            doc_tokens = set(row["tokens"].split())
            overlap = sum(1 for term in set(terms) if term in doc_tokens)
            if overlap == 0:
                continue
            recency = 1.0 / (1.0 + max(0.0, now - float(row["updated_at"])) / (30 * 24 * 3600))
            score = overlap / len(set(terms)) + 0.25 * recency + 0.15 * float(row["confidence"])
            scored.append((score, row))
        scored.sort(key=lambda pair: -pair[0])
        return {
            "ok": True,
            "query": query,
            "total": len(scored),
            "items": [
                {**self._row_to_item(row), "score": round(score, 4)}
                for score, row in scored[: max(1, min(int(limit), 100))]
            ],
        }

    def sweep(self, now: float | None = None) -> dict[str, Any]:
        now = _now() if now is None else float(now)
        conn = self.connect()
        cursor = conn.execute(
            """
            UPDATE memory_item SET status='expired'
            WHERE status='active' AND pinned=0 AND expires_at IS NOT NULL AND expires_at < ?
            """,
            (now,),
        )
        expired = cursor.rowcount or 0
        conn.commit()
        conn.execute("DELETE FROM context_cache")
        conn.commit()
        if expired:
            self._bump_generation()
        self._metric("memory_sweep", float(expired))
        return {"ok": True, "expired": expired, "at": now}

    # -- 任务驻留 ----------------------------------------------------------
    def put_task_state(
        self,
        task_id: str,
        *,
        project: str = "",
        phase: str = "",
        summary: str = "",
        files: Sequence[dict[str, Any]] = (),
        decisions: Sequence[str] = (),
        next_steps: Sequence[str] = (),
    ) -> dict[str, Any]:
        if not (task_id or "").strip():
            raise ValueError("task_id 不能为空")
        now = _now()
        conn = self.connect()
        row = conn.execute("SELECT rev FROM task_state WHERE task_id = ?", (task_id,)).fetchone()
        rev = int(row["rev"]) + 1 if row else 1
        conn.execute(
            """
            INSERT INTO task_state(
                task_id, project, phase, summary, files, decisions, next_steps,
                updated_at, rev
            )
            VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)
            ON CONFLICT(task_id) DO UPDATE SET
                project=excluded.project, phase=excluded.phase, summary=excluded.summary,
                files=excluded.files, decisions=excluded.decisions, next_steps=excluded.next_steps,
                updated_at=excluded.updated_at, rev=excluded.rev
            """,
            (
                task_id,
                project,
                phase,
                summary,
                json.dumps(list(files), ensure_ascii=False),
                json.dumps(list(decisions), ensure_ascii=False),
                json.dumps(list(next_steps), ensure_ascii=False),
                now,
                rev,
            ),
        )
        conn.commit()
        return {"ok": True, "taskId": task_id, "rev": rev, "updatedAt": now}

    def get_task_state(self, task_id: str) -> dict[str, Any] | None:
        row = (
            self.connect()
            .execute("SELECT * FROM task_state WHERE task_id = ?", (task_id,))
            .fetchone()
        )
        if row is None:
            return None
        return {
            "taskId": row["task_id"],
            "project": row["project"],
            "phase": row["phase"],
            "summary": row["summary"],
            "files": json.loads(row["files"] or "[]"),
            "decisions": json.loads(row["decisions"] or "[]"),
            "nextSteps": json.loads(row["next_steps"] or "[]"),
            "rev": row["rev"],
            "updatedAt": row["updated_at"],
        }

    def changed_files(self, task_id: str) -> list[dict[str, Any]]:
        """返回自上次任务态以来内容指纹发生变化的文件；调用方据此决定是否重读。"""
        state = self.get_task_state(task_id)
        if state is None:
            return []
        changed = []
        for entry in state["files"]:
            path = entry.get("path")
            if not path:
                continue
            try:
                st = Path(path).stat()
            except OSError:
                changed.append({**entry, "reason": "missing"})
                continue
            if (
                int(entry.get("size", -1)) != int(st.st_size)
                or abs(float(entry.get("mtime", 0.0)) - float(st.st_mtime)) > 1e-6
            ):
                changed.append({**entry, "reason": "modified"})
        return changed

    # -- 上下文组装 --------------------------------------------------------
    def context_for_task(
        self,
        task_id: str,
        *,
        budget_chars: int = 8000,
        project: str | None = None,
    ) -> dict[str, Any]:
        state = self.get_task_state(task_id)
        if state is None:
            raise KeyError(f"任务不存在：{task_id}")
        budget_chars = max(500, int(budget_chars or 8000))
        generation = self._generation()
        cache_key = f"{task_id}|{state['rev']}|{generation}|{budget_chars}"
        conn = self.connect()
        cached = conn.execute("SELECT * FROM context_cache WHERE key = ?", (cache_key,)).fetchone()
        if cached is not None:
            conn.execute(
                "UPDATE context_cache SET hits = hits + 1, last_hit = ? WHERE key = ?",
                (_now(), cache_key),
            )
            conn.commit()
            self._metric("context_cache_hit", 1, {"taskId": task_id})
            return {
                "ok": True,
                "taskId": task_id,
                "text": cached["text"],
                "chars": len(cached["text"]),
                "cacheHit": True,
                "items": json.loads(cached["items"] or "[]"),
                "truncated": False,
                "cacheKey": cache_key,
            }

        header = [
            f"# 任务态 {task_id}",
            f"阶段：{state['phase'] or '未标注'}（rev {state['rev']}）",
        ]
        if state["summary"]:
            header.append(f"摘要：{state['summary']}")
        if state["decisions"]:
            header.append("已完成决策：")
            header.extend(f"- {item}" for item in state["decisions"])
        if state["nextSteps"]:
            header.append("下一步：")
            header.extend(f"- {item}" for item in state["nextSteps"])
        header.append(
            f"工作集：{len(state['files'])} 个文件已记录 sha/mtime；只重读指纹变化的文件。"
        )
        lines = ["\n".join(header)]

        items = self._context_candidates(task_id, project)
        used: list[dict[str, Any]] = []
        truncated = False
        for item in items:
            block = (
                f"- [{item['kind']}] {item['title']}（来源：{item['provenance']['sourceKind']}"
                f" {item['provenance']['sourceRef']}；v{item['version']}）\n  {item['body']}"
            )
            if len("\n".join(lines)) + len(block) > budget_chars:
                truncated = True
                break
            lines.append(block)
            used.append(
                {
                    "id": item["id"],
                    "title": item["title"],
                    "kind": item["kind"],
                    "sourceRef": item["provenance"]["sourceRef"],
                }
            )
        text = "\n".join(lines)
        conn.execute(
            """
            INSERT INTO context_cache(key, text, items, nbytes, created_at, last_hit, hits)
            VALUES (?, ?, ?, ?, ?, ?, 0)
            ON CONFLICT(key) DO UPDATE SET
                text=excluded.text, items=excluded.items, nbytes=excluded.nbytes,
                created_at=excluded.created_at
            """,
            (
                cache_key,
                text,
                json.dumps(used, ensure_ascii=False),
                len(text),
                _now(),
                _now(),
            ),
        )
        conn.commit()
        self._metric("context_cache_miss", 1, {"taskId": task_id})
        return {
            "ok": True,
            "taskId": task_id,
            "text": text,
            "chars": len(text),
            "cacheHit": False,
            "items": used,
            "truncated": truncated,
            "cacheKey": cache_key,
        }

    def _context_candidates(self, task_id: str, project: str | None) -> list[dict[str, Any]]:
        conn = self.connect()
        now = _now()
        rows = conn.execute(
            """
            SELECT * FROM memory_item
            WHERE status='active'
              AND (task_id = ? OR (task_id = '' AND (project = ? OR scope = 'global')))
            """,
            (task_id, project or ""),
        ).fetchall()
        scored = []
        for row in rows:
            if row["expires_at"] is not None and row["expires_at"] < now and not row["pinned"]:
                continue
            recency = 1.0 / (1.0 + max(0.0, now - float(row["updated_at"])) / (14 * 24 * 3600))
            weight = KIND_WEIGHTS.get(row["kind"], 1.0)
            score = weight * (0.55 + 0.3 * float(row["confidence"]) + 0.15 * recency)
            if row["pinned"]:
                score += 0.5
            scored.append((score, row))
        scored.sort(key=lambda pair: -pair[0])
        return [self._row_to_item(row) for _score, row in scored]

    # -- 代码依赖图与影响域 ------------------------------------------------
    def build_code_graph(
        self,
        project: str,
        roots: Sequence[Path | str],
        *,
        force: bool = False,
    ) -> dict[str, Any]:
        files: list[Path] = []
        for root in roots:
            root_path = Path(root)
            if not root_path.is_dir():
                continue
            for path in root_path.rglob("*"):
                if not path.is_file() or path.suffix.lower() not in {
                    ".py",
                    ".rs",
                    ".ts",
                    ".tsx",
                    ".js",
                    ".vue",
                }:
                    continue
                if any(part in _SKIP_DIRS for part in path.parts):
                    continue
                files.append(path)
        digest = hashlib.sha1()
        for path in sorted(files):
            try:
                st = path.stat()
            except OSError:
                continue
            digest.update(f"{path}:{st.st_size}:{int(st.st_mtime)}".encode())
        source_hash = digest.hexdigest()
        conn = self.connect()
        existing = conn.execute(
            "SELECT source_hash FROM code_graph WHERE project = ?", (project,)
        ).fetchone()
        if existing and existing["source_hash"] == source_hash and not force:
            row = conn.execute(
                "SELECT graph_json FROM code_graph WHERE project = ?", (project,)
            ).fetchone()
            return json.loads(row["graph_json"])

        base = Path(roots[0]) if roots else Path(".")
        nodes = []
        rel_by_stem: dict[str, str] = {}
        for path in files:
            try:
                rel = path.relative_to(base).as_posix()
            except ValueError:
                rel = path.name
            nodes.append({"id": rel, "label": path.stem, "kind": "module", "file": str(path)})
            rel_by_stem.setdefault(path.stem, rel)

        edges = []
        seen_edges: set[tuple[str, str]] = set()
        known_ids = {node["id"] for node in nodes}
        for path in files:
            try:
                rel = path.relative_to(base).as_posix()
            except ValueError:
                rel = path.name
            try:
                text = path.read_text(encoding="utf-8", errors="replace")[:20000]
            except OSError:
                continue
            specs = []
            if path.suffix == ".py":
                specs = [m.group(1) or m.group(2) for m in _PY_IMPORT_RE.finditer(text)]
            elif path.suffix == ".rs":
                specs = [m.group(1) for m in _RS_USE_RE.finditer(text)]
            elif path.suffix in {".ts", ".tsx", ".js", ".vue"}:
                specs = [m.group(1) or m.group(2) for m in _TS_IMPORT_RE.finditer(text)]
            for spec in specs:
                target = self._resolve_import(spec, path, base, rel_by_stem, known_ids)
                if target and target != rel and (rel, target) not in seen_edges:
                    seen_edges.add((rel, target))
                    edges.append({"from": rel, "to": target})
        graph = {
            "project": project,
            "nodes": nodes,
            "edges": edges,
            "summary": {"nodes": len(nodes), "edges": len(edges), "sourceHash": source_hash},
            "builtAt": _now(),
        }
        conn.execute(
            """
            INSERT INTO code_graph(project, graph_json, built_at, source_hash, nodes, edges)
            VALUES (?, ?, ?, ?, ?, ?)
            ON CONFLICT(project) DO UPDATE SET
                graph_json=excluded.graph_json, built_at=excluded.built_at,
                source_hash=excluded.source_hash, nodes=excluded.nodes, edges=excluded.edges
            """,
            (
                project,
                json.dumps(graph, ensure_ascii=False),
                _now(),
                source_hash,
                len(nodes),
                len(edges),
            ),
        )
        conn.commit()
        return graph

    @staticmethod
    def _resolve_import(
        spec: str,
        source: Path,
        base: Path,
        rel_by_stem: dict[str, str],
        known_ids: set[str],
    ) -> str | None:
        if spec.startswith("."):
            candidate = (source.parent / spec).resolve()
            for suffix in ("", ".ts", ".tsx", ".js", ".vue", "/index.ts", "/index.js"):
                path = Path(str(candidate) + suffix)
                try:
                    rel = path.relative_to(base.resolve()).as_posix()
                except ValueError:
                    continue
                if rel in known_ids:
                    return rel
            return None
        tail = spec.replace("::", "/").replace(".", "/").split("/")[-1]
        return rel_by_stem.get(tail)

    def get_code_graph(self, project: str) -> dict[str, Any] | None:
        row = (
            self.connect()
            .execute("SELECT graph_json FROM code_graph WHERE project = ?", (project,))
            .fetchone()
        )
        return json.loads(row["graph_json"]) if row else None

    def impact(self, project: str, path: str, *, depth: int = 3) -> dict[str, Any]:
        graph = self.get_code_graph(project)
        if graph is None:
            raise KeyError(f"没有项目 {project} 的依赖图，先调用 build_code_graph")
        target = path
        node_ids = {node["id"] for node in graph["nodes"]}
        if target not in node_ids:
            matches = [node_id for node_id in node_ids if node_id.endswith(path)]
            if not matches:
                raise KeyError(f"依赖图里没有 {path}")
            target = matches[0]
        reverse: dict[str, list[str]] = {}
        forward: dict[str, list[str]] = {}
        for edge in graph["edges"]:
            reverse.setdefault(edge["to"], []).append(edge["from"])
            forward.setdefault(edge["from"], []).append(edge["to"])

        direct = sorted(set(reverse.get(target, [])))
        transitive: list[str] = []
        frontier = list(direct)
        visited = set(direct) | {target}
        for _ in range(max(1, depth)):
            next_frontier = []
            for node_id in frontier:
                for parent in reverse.get(node_id, []):
                    if parent not in visited:
                        visited.add(parent)
                        next_frontier.append(parent)
            transitive.extend(next_frontier)
            frontier = next_frontier
            if not frontier:
                break
        deps = sorted(set(forward.get(target, [])))
        return {
            "ok": True,
            "project": project,
            "path": target,
            "direct": direct,
            "transitive": sorted(set(transitive)),
            "dependencies": deps,
            "count": len(direct) + len(set(transitive)),
            "graph": graph["summary"],
        }

    # -- 读数 --------------------------------------------------------------
    def stats(self) -> dict[str, Any]:
        conn = self.connect()
        counts = {
            row["status"]: row["n"]
            for row in conn.execute(
                "SELECT status, COUNT(*) AS n FROM memory_item GROUP BY status"
            ).fetchall()
        }
        metrics = {
            row["name"]: row["value"]
            for row in conn.execute(
                "SELECT name, SUM(value) AS value FROM metric GROUP BY name"
            ).fetchall()
        }
        hits = int(metrics.get("context_cache_hit", 0))
        misses = int(metrics.get("context_cache_miss", 0))
        lookups = hits + misses
        size = 0
        for suffix in ("", "-wal", "-shm"):
            try:
                size += Path(str(self.db_path) + suffix).stat().st_size
            except OSError:
                continue
        return {
            "ok": True,
            "counts": counts,
            "total": sum(counts.values()),
            "tasks": conn.execute("SELECT COUNT(*) AS n FROM task_state").fetchone()["n"],
            "graphs": conn.execute("SELECT COUNT(*) AS n FROM code_graph").fetchone()["n"],
            "cache": {
                "entries": conn.execute("SELECT COUNT(*) AS n FROM context_cache").fetchone()["n"],
                "hits": int(hits),
                "lookups": lookups,
                "hitRate": round(int(hits) / lookups, 4) if lookups else 0.0,
            },
            "dbBytes": size,
            "dbPath": str(self.db_path),
            "generation": self._generation(),
        }


__all__ = ["AgentMemory", "DEFAULT_TTL_SECONDS", "MEMORY_KINDS", "SOURCE_KINDS"]
