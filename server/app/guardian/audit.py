"""行为日志与审计日志（设计稿 §8.5、调研综合 C16 六条共识）。

六条共识：
1. 先写调查问题再定字段：每条日志回答“谁动了这个资产、做了什么、
   什么时候、从哪来、允许还是拒绝”。
2. 拒绝也要记：拒绝、失败尝试、“什么都没发生”的管理查看都要记。
3. 只追加、防篡改：只追加表 + 哈希链（每条记录带前一条的哈希，改一条则
   后续全断）；应用角色只有 INSERT，没有 UPDATE/DELETE。
4. 状态变更与日志同事务提交（由调用方保证：改了必有记）。
5. 日志里绝不出现密钥与完整个人数据：用标识符代替载荷，账号类字段哈希
   或脱敏；敏感内容脱敏后记，原始 PII 不进日志。
6. 验收标准是重建：能仅凭日志重建一次 staged 事故。

三层日志分开：运行 trace / 策略日志 / 审计日志（本模块实现审计日志层；
trace 与策略日志由 orchestrator / review 以同款结构另记）。

审计契约字段（设计稿 §8.5）：运行 ID、模型调用、工具调用、检索步骤、
控制流事件、结果信号、安全事件。内容捕获默认关闭。
"""

from __future__ import annotations

import hashlib
import json
import re
import sqlite3
from dataclasses import dataclass
from datetime import datetime, timezone
from typing import Optional

_SCHEMA = """
PRAGMA journal_mode=WAL;
CREATE TABLE IF NOT EXISTS audit_log (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    created_at TEXT NOT NULL,
    run_id TEXT NOT NULL,
    actor TEXT NOT NULL,
    action TEXT NOT NULL,
    target TEXT NOT NULL,
    result TEXT NOT NULL,
    reason_code TEXT,
    approver TEXT,
    task_id TEXT,
    prev_hash TEXT NOT NULL,
    hash TEXT NOT NULL
);
"""

# 疑似密钥 / 完整个人数据的模式：命中即脱敏，绝不原样进日志。
_SECRET_PATTERNS = [
    re.compile(r"(?i)(api[_-]?key|secret|token|password|passwd)\s*[:=]\s*\S+"),
    re.compile(r"ghp_[A-Za-z0-9]+"),
    re.compile(r"sk-[A-Za-z0-9_-]+"),
    re.compile(r"\b\d{15,19}\b"),  # 疑似完整卡号
    re.compile(r"\b\d{17}[\dXx]\b"),  # 疑似完整身份证号
    re.compile(r"\b[\w.+-]+@[\w-]+\.[\w.]+\b"),  # 邮箱 → 只留域名
]


def redact(text: str) -> str:
    """脱敏：密钥与完整个人数据绝不进日志正文；邮箱只留域名。"""
    out = text
    for pattern in _SECRET_PATTERNS[:4]:
        out = pattern.sub("[REDACTED]", out)
    out = re.sub(r"\b[\w.+-]+@([\w-]+\.[\w.]+)\b", r"***@\1", out)
    return out


def _entry_hash(prev_hash: str, payload: str) -> str:
    return hashlib.sha256(f"{prev_hash}|{payload}".encode("utf-8")).hexdigest()


@dataclass(frozen=True)
class AuditEvent:
    id: int
    created_at: str
    run_id: str
    actor: str  # 监督者 / 某子智能体 / Noah
    action: str
    target: str
    result: str  # allowed / denied / success / failure
    reason_code: Optional[str]
    approver: Optional[str]
    task_id: Optional[str]
    prev_hash: str
    hash: str


class AuditLog:
    """只追加审计日志（SQLite 单文件 WAL）。"""

    def __init__(self, path: str) -> None:
        self.path = path
        self.conn = sqlite3.connect(path)
        self.conn.row_factory = sqlite3.Row
        self.conn.executescript(_SCHEMA)
        self.conn.commit()

    def close(self) -> None:
        self.conn.close()

    def _last_hash(self) -> str:
        row = self.conn.execute(
            "SELECT hash FROM audit_log ORDER BY id DESC LIMIT 1").fetchone()
        return row["hash"] if row else "GENESIS"

    def append(self, *, run_id: str, actor: str, action: str, target: str,
               result: str, reason_code: Optional[str] = None,
               approver: Optional[str] = None,
               task_id: Optional[str] = None) -> AuditEvent:
        """追加一条。字段先脱敏再落盘；拒绝（denied）也要记。"""
        created_at = datetime.now(timezone.utc).isoformat()
        prev_hash = self._last_hash()
        payload = json.dumps({
            "created_at": created_at, "run_id": run_id, "actor": redact(actor),
            "action": redact(action), "target": redact(target),
            "result": result, "reason_code": reason_code,
            "approver": approver, "task_id": task_id,
        }, ensure_ascii=False, sort_keys=True)
        entry_hash = _entry_hash(prev_hash, payload)
        cur = self.conn.execute(
            "INSERT INTO audit_log (created_at, run_id, actor, action, target,"
            " result, reason_code, approver, task_id, prev_hash, hash)"
            " VALUES (?,?,?,?,?,?,?,?,?,?,?)",
            (created_at, run_id, redact(actor), redact(action), redact(target),
             result, reason_code, approver, task_id, prev_hash, entry_hash))
        self.conn.commit()
        return AuditEvent(id=int(cur.lastrowid), created_at=created_at,
                          run_id=run_id, actor=redact(actor),
                          action=redact(action), target=redact(target),
                          result=result, reason_code=reason_code,
                          approver=approver, task_id=task_id,
                          prev_hash=prev_hash, hash=entry_hash)

    def list(self, *, actor: Optional[str] = None,
             result: Optional[str] = None, limit: int = 100) -> list[AuditEvent]:
        sql = "SELECT * FROM audit_log"
        clauses, args = [], []
        if actor:
            clauses.append("actor = ?")
            args.append(actor)
        if result:
            clauses.append("result = ?")
            args.append(result)
        if clauses:
            sql += " WHERE " + " AND ".join(clauses)
        sql += " ORDER BY id DESC LIMIT ?"
        args.append(limit)
        rows = self.conn.execute(sql, args).fetchall()
        return [AuditEvent(**dict(r)) for r in rows]

    def verify(self) -> tuple[bool, Optional[int]]:
        """哈希链校验：返回 (通过与否, 首个断裂位置 id)。"""
        rows = self.conn.execute(
            "SELECT * FROM audit_log ORDER BY id ASC").fetchall()
        prev = "GENESIS"
        for row in rows:
            payload = json.dumps({
                "created_at": row["created_at"], "run_id": row["run_id"],
                "actor": row["actor"], "action": row["action"],
                "target": row["target"], "result": row["result"],
                "reason_code": row["reason_code"], "approver": row["approver"],
                "task_id": row["task_id"],
            }, ensure_ascii=False, sort_keys=True)
            if row["prev_hash"] != prev:
                return False, int(row["id"])
            if row["hash"] != _entry_hash(prev, payload):
                return False, int(row["id"])
            prev = row["hash"]
        return True, None


def append_event(log: AuditLog, **kwargs) -> AuditEvent:
    """便捷入口：追加一条审计事件。"""
    return log.append(**kwargs)


def verify_chain(log: AuditLog) -> tuple[bool, Optional[int]]:
    """便捷入口：哈希链校验。"""
    return log.verify()
