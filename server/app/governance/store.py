"""管控闭环规则引擎 —— 存储（SQLite，纯标准库）。

表名前缀 ``gv_``，与财务稿的 ``mt_*`` 表互不混记（管控只写自己的
处置与审计事实；钱与积分的账本仍在财务表里，管控只调接口口径）。

审计日志是只追加 + 哈希链（与 ``server/app/guardian/audit.py`` 同一
做法）：每条记录含前一条的哈希，篡改任一条即断链；只追加，不修改、
不删除。五元组：时间 / 操作人 / 动作 / 对象 / 结果，另加改前改后值
与规则 id（设计稿 §6.5、§9）。

D-09（2026-12-02）：同库新增 ``gv_announcements``（公告，flags.html /
announcements.html 两处同源，不重复建表）、``gv_flags``（开关期望态——
静态站无实时下发，存的是部署期期望态，下次发版生效）、
``gv_admin_settings``（后台配置键值；商户号等只存不回显，密钥证书
永不经此表）。建表同样幂等，由 ``ensure_schema`` 随引擎初始化建立。
"""

from __future__ import annotations

import hashlib
import json
import sqlite3

SCHEMA = """
CREATE TABLE IF NOT EXISTS gv_review_items (
    id TEXT PRIMARY KEY,
    kind TEXT NOT NULL CHECK (kind IN ('skill', 'demo')),
    title TEXT NOT NULL,
    author_id TEXT NOT NULL,
    state TEXT NOT NULL,
    l1_result TEXT,
    trust_score INTEGER NOT NULL DEFAULT 50,
    version INTEGER NOT NULL DEFAULT 1,
    created_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL,
    decided_by TEXT,
    decided_at_ms INTEGER,
    reason TEXT,
    rule_id TEXT
);
CREATE TABLE IF NOT EXISTS gv_review_events (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    item_id TEXT NOT NULL,
    from_state TEXT NOT NULL,
    to_state TEXT NOT NULL,
    action TEXT NOT NULL,
    actor TEXT NOT NULL,
    actor_role TEXT,
    reason TEXT NOT NULL,
    rule_id TEXT,
    automatic INTEGER NOT NULL DEFAULT 0,
    created_at_ms INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_gv_review_events_item
    ON gv_review_events (item_id, created_at_ms);
CREATE TABLE IF NOT EXISTS gv_reports (
    id TEXT PRIMARY KEY,
    item_id TEXT NOT NULL,
    item_kind TEXT NOT NULL,
    category TEXT NOT NULL,
    reporter_id TEXT NOT NULL,
    detail TEXT NOT NULL DEFAULT '',
    status TEXT NOT NULL DEFAULT 'pending',
    created_at_ms INTEGER NOT NULL,
    responded_at_ms INTEGER,
    decided_at_ms INTEGER,
    decided_by TEXT
);
CREATE INDEX IF NOT EXISTS idx_gv_reports_reporter
    ON gv_reports (reporter_id, created_at_ms);
CREATE INDEX IF NOT EXISTS idx_gv_reports_item
    ON gv_reports (item_id, created_at_ms);
CREATE TABLE IF NOT EXISTS gv_strikes (
    id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL,
    grade TEXT NOT NULL,
    rule_id TEXT,
    reason TEXT NOT NULL,
    source_type TEXT NOT NULL,
    source_id TEXT NOT NULL,
    created_at_ms INTEGER NOT NULL,
    expires_at_ms INTEGER NOT NULL,
    revoked_at_ms INTEGER,
    revoked_by TEXT
);
CREATE INDEX IF NOT EXISTS idx_gv_strikes_user
    ON gv_strikes (user_id, created_at_ms);
CREATE TABLE IF NOT EXISTS gv_actions (
    id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL,
    grade TEXT NOT NULL,
    action TEXT NOT NULL,
    rule_id TEXT,
    reason TEXT NOT NULL,
    actor TEXT NOT NULL,
    actor_role TEXT,
    source_type TEXT NOT NULL DEFAULT '',
    source_id TEXT NOT NULL DEFAULT '',
    before_value TEXT NOT NULL DEFAULT '',
    after_value TEXT NOT NULL DEFAULT '',
    created_at_ms INTEGER NOT NULL,
    expires_at_ms INTEGER,
    revoked_at_ms INTEGER,
    revoked_by TEXT
);
CREATE INDEX IF NOT EXISTS idx_gv_actions_user
    ON gv_actions (user_id, created_at_ms);
CREATE TABLE IF NOT EXISTS gv_appeals (
    id TEXT PRIMARY KEY,
    target_type TEXT NOT NULL CHECK (target_type IN ('action', 'review_item')),
    target_id TEXT NOT NULL,
    appellant_id TEXT NOT NULL,
    original_actor TEXT NOT NULL,
    reason TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'open',
    created_at_ms INTEGER NOT NULL,
    due_at_ms INTEGER NOT NULL,
    decided_at_ms INTEGER,
    decided_by TEXT,
    decision_note TEXT
);
CREATE INDEX IF NOT EXISTS idx_gv_appeals_target
    ON gv_appeals (target_type, target_id, created_at_ms);
CREATE TABLE IF NOT EXISTS gv_audit_log (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    actor TEXT NOT NULL,
    actor_role TEXT,
    action TEXT NOT NULL,
    object_type TEXT NOT NULL,
    object_id TEXT NOT NULL,
    before_json TEXT NOT NULL DEFAULT '{}',
    after_json TEXT NOT NULL DEFAULT '{}',
    rule_id TEXT,
    result TEXT NOT NULL DEFAULT 'ok',
    created_at_ms INTEGER NOT NULL,
    prev_hash TEXT NOT NULL DEFAULT '',
    entry_hash TEXT NOT NULL DEFAULT ''
);
CREATE INDEX IF NOT EXISTS idx_gv_audit_object
    ON gv_audit_log (object_type, object_id, created_at_ms);
CREATE INDEX IF NOT EXISTS idx_gv_audit_actor
    ON gv_audit_log (actor, created_at_ms);
CREATE TABLE IF NOT EXISTS gv_trust (
    user_id TEXT PRIMARY KEY,
    score INTEGER NOT NULL DEFAULT 50,
    updated_at_ms INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS gv_rulebook (
    version TEXT PRIMARY KEY,
    content_json TEXT NOT NULL,
    approved_by TEXT NOT NULL,
    created_at_ms INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS gv_l1_scans (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    item_id TEXT NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('skill', 'demo')),
    passed INTEGER NOT NULL,
    checks_json TEXT NOT NULL DEFAULT '{}',
    details_json TEXT NOT NULL DEFAULT '{}',
    failures_json TEXT NOT NULL DEFAULT '[]',
    evidence TEXT NOT NULL DEFAULT '',
    created_at_ms INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_gv_l1_scans_item
    ON gv_l1_scans (item_id, created_at_ms);
CREATE TABLE IF NOT EXISTS gv_announcements (
    id TEXT PRIMARY KEY,
    title TEXT NOT NULL,
    body TEXT NOT NULL DEFAULT '',
    channel TEXT NOT NULL DEFAULT 'site',
    status TEXT NOT NULL CHECK (status IN ('draft', 'scheduled', 'published', 'retracted')),
    author TEXT NOT NULL,
    scheduled_at_ms INTEGER,
    published_at_ms INTEGER,
    retracted_at_ms INTEGER,
    created_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_gv_announcements_status
    ON gv_announcements (status, created_at_ms);
CREATE TABLE IF NOT EXISTS gv_flags (
    key TEXT PRIMARY KEY,
    enabled INTEGER NOT NULL DEFAULT 0,
    updated_by TEXT NOT NULL,
    updated_at_ms INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS gv_admin_settings (
    key TEXT PRIMARY KEY,
    value_json TEXT NOT NULL,
    updated_by TEXT NOT NULL,
    updated_at_ms INTEGER NOT NULL
);
"""


def ensure_schema(connection: sqlite3.Connection) -> None:
    """建表（幂等）。调用方负责提交。"""
    connection.executescript(SCHEMA)


def _entry_hash(prev_hash: str, actor: str, action: str, object_type: str,
                object_id: str, before_json: str, after_json: str,
                rule_id: str | None, created_at_ms: int) -> str:
    payload = "|".join([
        prev_hash, actor, action, object_type, object_id,
        before_json, after_json, rule_id or "", str(created_at_ms),
    ])
    return hashlib.sha256(payload.encode("utf-8")).hexdigest()


def insert_audit(connection: sqlite3.Connection, *, actor: str, action: str,
                 object_type: str, object_id: str, before: dict | None = None,
                 after: dict | None = None, rule_id: str | None = None,
                 actor_role: str | None = None, result: str = "ok",
                 created_at_ms: int) -> int:
    """写一条审计日志（只追加，哈希链）。返回行 id。调用方负责提交。"""
    before_json = json.dumps(before or {}, ensure_ascii=False, sort_keys=True)
    after_json = json.dumps(after or {}, ensure_ascii=False, sort_keys=True)
    row = connection.execute(
        "SELECT entry_hash FROM gv_audit_log ORDER BY id DESC LIMIT 1"
    ).fetchone()
    prev_hash = row[0] if row else ""
    entry_hash = _entry_hash(prev_hash, actor, action, object_type, object_id,
                             before_json, after_json, rule_id, created_at_ms)
    cur = connection.execute(
        """INSERT INTO gv_audit_log
           (actor, actor_role, action, object_type, object_id,
            before_json, after_json, rule_id, result, created_at_ms,
            prev_hash, entry_hash)
           VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)""",
        (actor, actor_role, action, object_type, object_id,
         before_json, after_json, rule_id, result, created_at_ms,
         prev_hash, entry_hash),
    )
    return cur.lastrowid


def verify_audit_chain(connection: sqlite3.Connection) -> tuple[bool, int]:
    """校验哈希链。返回 (是否完整, 已校验条数)。"""
    rows = connection.execute(
        "SELECT id, actor, action, object_type, object_id, before_json,"
        " after_json, rule_id, created_at_ms, prev_hash, entry_hash"
        " FROM gv_audit_log ORDER BY id ASC"
    ).fetchall()
    prev = ""
    for row in rows:
        (row_id, actor, action, object_type, object_id, before_json,
         after_json, rule_id, created_at_ms, prev_hash, entry_hash) = row
        if prev_hash != prev:
            return False, row_id
        expect = _entry_hash(prev_hash, actor, action, object_type, object_id,
                             before_json, after_json, rule_id, created_at_ms)
        if expect != entry_hash:
            return False, row_id
        prev = entry_hash
    return True, len(rows)


def insert_l1_scan(connection: sqlite3.Connection, *, item_id: str,
                   kind: str, checks: dict, details: dict,
                   failures: list[str], evidence: str,
                   created_at_ms: int) -> int:
    """记一次 L1 自动扫描的逐项结果（只追加；命中原文绝不入库——
    详情里只有模式 id 与字段路径）。返回行 id。调用方负责提交。"""
    cur = connection.execute(
        """INSERT INTO gv_l1_scans
           (item_id, kind, passed, checks_json, details_json,
            failures_json, evidence, created_at_ms)
           VALUES (?, ?, ?, ?, ?, ?, ?, ?)""",
        (item_id, kind, 1 if all(checks.values()) else 0,
         json.dumps(checks, ensure_ascii=False, sort_keys=True),
         json.dumps(details, ensure_ascii=False, sort_keys=True),
         json.dumps(failures, ensure_ascii=False),
         evidence, created_at_ms),
    )
    return cur.lastrowid


def list_l1_scans(connection: sqlite3.Connection, item_id: str,
                  limit: int = 20) -> list[dict]:
    """某审核对象历次 L1 自动扫描（最新在前）。"""
    rows = connection.execute(
        "SELECT id, item_id, kind, passed, checks_json, details_json,"
        " failures_json, evidence, created_at_ms FROM gv_l1_scans"
        " WHERE item_id=? ORDER BY created_at_ms DESC, id DESC LIMIT ?",
        (item_id, limit)).fetchall()
    out = []
    for r in rows:
        out.append({
            "id": r[0], "item_id": r[1], "kind": r[2],
            "passed": bool(r[3]),
            "checks": json.loads(r[4]), "details": json.loads(r[5]),
            "failures": json.loads(r[6]), "evidence": r[7],
            "created_at_ms": r[8],
        })
    return out


def list_audit(connection: sqlite3.Connection, *, action: str | None = None,
               actor: str | None = None, object_type: str | None = None,
               object_id: str | None = None, since_ms: int | None = None,
               until_ms: int | None = None, limit: int = 100) -> list[dict]:
    """按结构化过滤器查审计日志（设计稿 §9：只做结构化过滤，不做全文搜索）。"""
    where = ["1=1"]
    args: list = []
    if action:
        where.append("action=?")
        args.append(action)
    if actor:
        where.append("actor=?")
        args.append(actor)
    if object_type:
        where.append("object_type=?")
        args.append(object_type)
    if object_id:
        where.append("object_id=?")
        args.append(object_id)
    if since_ms is not None:
        where.append("created_at_ms>=?")
        args.append(since_ms)
    if until_ms is not None:
        where.append("created_at_ms<=?")
        args.append(until_ms)
    rows = connection.execute(
        "SELECT id, actor, actor_role, action, object_type, object_id,"
        " before_json, after_json, rule_id, result, created_at_ms"
        " FROM gv_audit_log WHERE " + " AND ".join(where) +
        " ORDER BY created_at_ms DESC, id DESC LIMIT ?",
        (*args, limit),
    ).fetchall()
    out = []
    for r in rows:
        out.append({
            "id": r[0], "actor": r[1], "actor_role": r[2], "action": r[3],
            "object_type": r[4], "object_id": r[5],
            "before": json.loads(r[6]), "after": json.loads(r[7]),
            "rule_id": r[8], "result": r[9], "created_at_ms": r[10],
        })
    return out
