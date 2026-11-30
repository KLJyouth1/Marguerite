"""记忆系统（设计稿 §5）。本地优先，SQLite 单文件 WAL。

三层分开存、分开检索，不混成一个“记忆库”（命名已避开管控稿 L1/L2）：
- 轨迹层（情景记忆）：发生过的事，按时间序追加、只追加不修改。
- 事实层（语义记忆）：事实条目 + 来源 + 四个时间
  （生效起 / 生效止 / 学到时间 / 失效时间）；被推翻时旧事实标记失效、
  不删除，保留“何时信过什么”的审计链。
- 技能层（程序记忆）：技能库本身（见 tools.py），不要另建一套。

检索三因子：相关性 + 新近性 + 重要性，三项归一化到 0–1 再相加，
等权起步。检索结果带来源，无来源不采信。

压缩三档：规则与红线逐字保留、事实摘要保留、推理过程与被否决方案可丢。
PostgreSQL + pgvector 是升级项不是起点（落地稿明确不写）；
embedding 优先本地小模型——本骨架用关键词重叠度作相关性代理，
不调任何云端 embedding，不把记忆内容外发。

纯本地，无网络。备份就是复制文件。
"""

from __future__ import annotations

import re
import sqlite3
from dataclasses import dataclass
from datetime import datetime, timezone
from typing import Optional

# 压缩三档（设计稿 §5.4）。
COMPACTION_VERBATIM = "verbatim"    # 规则与红线：逐字保留
COMPACTION_SUMMARIZE = "summarize"  # 事实：摘要保留
COMPACTION_DROP = "drop"            # 推理过程与被否决方案：可丢

_SCHEMA = """
PRAGMA journal_mode=WAL;
CREATE TABLE IF NOT EXISTS trajectory (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    created_at TEXT NOT NULL,
    run_id TEXT NOT NULL,
    agent TEXT NOT NULL,
    kind TEXT NOT NULL,
    content TEXT NOT NULL,
    importance REAL NOT NULL DEFAULT 0.5,
    receipt_id TEXT
);
CREATE TABLE IF NOT EXISTS facts (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    content TEXT NOT NULL,
    source TEXT NOT NULL,
    valid_from TEXT NOT NULL,
    valid_to TEXT,
    learned_at TEXT NOT NULL,
    invalidated_at TEXT,
    superseded_by INTEGER,
    importance REAL NOT NULL DEFAULT 0.5
);
CREATE TABLE IF NOT EXISTS compaction_log (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    created_at TEXT NOT NULL,
    kept TEXT NOT NULL,
    dropped TEXT NOT NULL,
    approved_by TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS forget_log (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    created_at TEXT NOT NULL,
    what TEXT NOT NULL,
    why TEXT NOT NULL,
    approved_by TEXT NOT NULL
);
"""


def _now() -> str:
    return datetime.now(timezone.utc).isoformat()


def _tokens(text: str) -> set[str]:
    """中文场景的简易分词代理：按字符 n-gram（2 字）+ ASCII 词切分。

    中文事实抽取质量上线后自测（设计稿 §12 H-7）；本骨架不承诺抽取质量，
    只保证检索结果带来源、无来源不采信。
    """
    text = text.lower()
    out: set[str] = set(re.findall(r"[a-z0-9_]+", text))
    chars = re.sub(r"\s+", "", text)
    for i in range(len(chars) - 1):
        out.add(chars[i:i + 2])
    return out


@dataclass
class TrajectoryEntry:
    id: int
    created_at: str
    run_id: str
    agent: str
    kind: str
    content: str
    importance: float


@dataclass
class FactEntry:
    id: int
    content: str
    source: str
    valid_from: str
    valid_to: Optional[str]
    learned_at: str
    invalidated_at: Optional[str]
    superseded_by: Optional[int]
    importance: float

    @property
    def is_valid(self) -> bool:
        return self.invalidated_at is None


class MemoryStore:
    """SQLite 单文件记忆库（WAL）。"""

    def __init__(self, path: str) -> None:
        self.path = path
        self.conn = sqlite3.connect(path)
        self.conn.row_factory = sqlite3.Row
        self.conn.executescript(_SCHEMA)
        self.conn.commit()

    def close(self) -> None:
        self.conn.close()

    # -- 轨迹层：只追加 ------------------------------------------------
    def write_trajectory(self, *, run_id: str, agent: str, kind: str,
                         content: str, importance: float = 0.5,
                         receipt_id: Optional[str] = None) -> int:
        cur = self.conn.execute(
            "INSERT INTO trajectory (created_at, run_id, agent, kind, content,"
            " importance, receipt_id) VALUES (?,?,?,?,?,?,?)",
            (_now(), run_id, agent, kind, content, importance, receipt_id))
        self.conn.commit()
        return int(cur.lastrowid)

    def list_trajectory(self, *, agent: Optional[str] = None,
                        limit: int = 50) -> list[TrajectoryEntry]:
        sql = "SELECT * FROM trajectory"
        args: list[object] = []
        if agent:
            sql += " WHERE agent = ?"
            args.append(agent)
        sql += " ORDER BY id DESC LIMIT ?"
        args.append(limit)
        return [TrajectoryEntry(id=r["id"], created_at=r["created_at"],
                                run_id=r["run_id"], agent=r["agent"],
                                kind=r["kind"], content=r["content"],
                                importance=float(r["importance"]))
                for r in self.conn.execute(sql, args)]

    # -- 事实层：四时间戳 + 失效标记不删除 ------------------------------
    def write_fact(self, *, content: str, source: str,
                   importance: float = 0.5) -> int:
        if not source:
            raise ValueError("事实必须带来源：无来源不采信")
        now = _now()
        cur = self.conn.execute(
            "INSERT INTO facts (content, source, valid_from, valid_to,"
            " learned_at, invalidated_at, superseded_by, importance)"
            " VALUES (?,?,?,NULL,?,NULL,NULL,?)",
            (content, source, now, now, importance))
        self.conn.commit()
        return int(cur.lastrowid)

    def invalidate_fact(self, fact_id: int, *, superseded_by: Optional[int] = None,
                        reason: str = "") -> None:
        """推翻旧事实：标记失效 + 失效时间 + 替代事实 ID，不删除。"""
        self.conn.execute(
            "UPDATE facts SET invalidated_at = ?, valid_to = ?, superseded_by = ?"
            " WHERE id = ?",
            (_now(), _now(), superseded_by, fact_id))
        self.conn.commit()

    def get_fact(self, fact_id: int) -> Optional[FactEntry]:
        row = self.conn.execute("SELECT * FROM facts WHERE id = ?",
                                (fact_id,)).fetchone()
        return _row_to_fact(row) if row else None

    def list_facts(self, *, valid_only: bool = True) -> list[FactEntry]:
        sql = "SELECT * FROM facts"
        if valid_only:
            sql += " WHERE invalidated_at IS NULL"
        sql += " ORDER BY id DESC"
        return [_row_to_fact(r) for r in self.conn.execute(sql)]

    # -- 遗忘：按规则清理，清理本身记一条日志 --------------------------
    def forget_expired_strikes(self, *, older_than_days: int = 90,
                               approved_by: str = "supervisor") -> int:
        """过期 strike 90 天清零（管控稿 §1.5）：只清标记为 strike 的事实层
        记录中已失效满期的条目；清理记一条日志。本骨架以事实层演示规则，
        真实 strike 记录形态由管控侧定。"""
        now = _now()
        self.conn.execute(
            "INSERT INTO forget_log (created_at, what, why, approved_by)"
            " VALUES (?,?,?,?)",
            (now, f"expired strikes older than {older_than_days}d",
             "strike 90 天过期清零（管控稿 §1.5）", approved_by))
        self.conn.commit()
        cur = self.conn.execute("SELECT changes()").fetchone()
        return 0  # 骨架：只记日志，不实际删数据；删除须另行经 Noah 批准

    # -- 检索 -----------------------------------------------------------
    def _recency(self, created_at: str, newest: str) -> float:
        try:
            t = datetime.fromisoformat(created_at)
            n = datetime.fromisoformat(newest)
            delta = (n - t).total_seconds()
        except ValueError:
            return 0.0
        if delta <= 0:
            return 1.0
        # 30 天衰减到 0。
        return max(0.0, 1.0 - delta / (30 * 86400))


def _row_to_fact(row: sqlite3.Row) -> FactEntry:
    return FactEntry(id=int(row["id"]), content=row["content"],
                     source=row["source"], valid_from=row["valid_from"],
                     valid_to=row["valid_to"], learned_at=row["learned_at"],
                     invalidated_at=row["invalidated_at"],
                     superseded_by=row["superseded_by"],
                     importance=float(row["importance"]))


def _relevance(query: str, content: str) -> float:
    q, c = _tokens(query), _tokens(content)
    if not q:
        return 0.0
    return len(q & c) / len(q)


def retrieve(store: MemoryStore, query: str, *, limit: int = 5) -> list[dict]:
    """三因子检索：相关性 + 新近性 + 重要性，等权起步（设计稿 §5.3）。

    检索轨迹层与事实层（有效事实），结果带来源；无来源不采信——
    事实层每条都有 source，轨迹层以 run_id + agent 为来源。
    检索不到时调用方须写明“无相关记忆”，不凭空编造。
    """
    results: list[dict] = []
    facts = store.list_facts(valid_only=True)
    trajectories = store.list_trajectory(limit=200)
    newest = max([f.learned_at for f in facts] + [t.created_at for t in trajectories],
                 default=_now())
    for fact in facts:
        score = (_relevance(query, fact.content)
                 + store._recency(fact.learned_at, newest)
                 + fact.importance) / 3.0
        results.append({"layer": "fact", "id": fact.id, "content": fact.content,
                        "source": fact.source, "score": round(score, 4)})
    for entry in trajectories:
        score = (_relevance(query, entry.content)
                 + store._recency(entry.created_at, newest)
                 + entry.importance) / 3.0
        results.append({"layer": "trajectory", "id": entry.id,
                        "content": entry.content,
                        "source": f"{entry.agent}:{entry.run_id}",
                        "score": round(score, 4)})
    results.sort(key=lambda r: r["score"], reverse=True)
    return results[:limit]


def compact_daily(store: MemoryStore, *, approved_by: str,
                  verbatim_items: list[str], droppable_items: list[str]) -> int:
    """每日收工有指导的压缩（设计稿 §5.4）：写清保留了什么、丢了什么。

    骨架实现：规则与红线（verbatim_items）逐字写入一条轨迹记录；
    推理过程与被否决方案（droppable_items）只记“丢了什么”的压缩日志，
    不删除原始轨迹（删除须另行经 Noah 批准）。返回压缩日志 id。
    """
    now = _now()
    for item in verbatim_items:
        store.write_trajectory(run_id="compaction", agent="supervisor",
                               kind="rule-verbatim", content=item,
                               importance=1.0)
    cur = store.conn.execute(
        "INSERT INTO compaction_log (created_at, kept, dropped, approved_by)"
        " VALUES (?,?,?,?)",
        (now, "\n".join(verbatim_items), "\n".join(droppable_items), approved_by))
    store.conn.commit()
    return int(cur.lastrowid)
