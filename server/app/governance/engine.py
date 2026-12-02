"""管控闭环规则引擎 —— 执行层（纯标准库 + SQLite）。

链路：检测（信号定档）→ 分流（按线按级）→ 处置（按梯度，只动分发）
→ 复核（人工 + 申诉换人 + 14 天时限）→ 改进（审计日志与规则库沉淀）。

硬边界（设计稿 §0、调研综合裁决 1）：
- 自动只能做三件事：拒（L1 失败直接拒）、标（弱信号只记录）、过
  （L1 全通过进人工队列）。上架 Verified、下架、封禁、扣钱、降信任分
  超阈值，一律要人确认；本引擎里自动 actor（``"system"``）调用任何
  需要人的动作都会抛错，不存在“自动终审”的路径。
- 冻结 / 下架只针对分发，绝不远程删除用户本地的东西；本引擎不持有
  任何本地删除能力，状态只影响花圃 / 广场上的分发（评分、排名、结算、
  新安装）。
- 每一次处置都写审计五元组 + 改前改后值 + 规则 id，可申诉、有期限。

接线状态（D-02，2026-11-30，闭环审计断点核对，桥上实查结论）：
本模块末尾 6 个计费 / 财务纯函数（``refund_clawback`` /
``circuit_breaker`` / ``repricing_notice_ok`` / ``settlement_holds`` /
``debt_guard`` / ``triage_sentiment``）在 ``server/app/`` 内 0 调用方，
是纯函数库，未接入运行链——不是漏接，是上游真实流不存在或已有另一套
live 实现（各函数 docstring 注明）。``governance/rules.py:298-299``
的 ``finance.*`` 只是审计动作名字符串，不是调用；``governance/store.py``
的 docstring 只提及 ``guardian/audit.py``（同一哈希链），未 import
本模块的财务函数。引擎类本身（``GovernanceEngine``）的接线不在 D-02
范围内。
"""

from __future__ import annotations

import hashlib
import json
import secrets
import sqlite3
import time

from . import rules
from . import store

DAY_MS = 86_400_000


class GovernanceError(ValueError):
    """规则引擎拒绝：带业务码，调用方按码返回 HTTP 状态。"""

    def __init__(self, code: str, message: str):
        super().__init__(message)
        self.code = code
        self.message = message


def now_ms() -> int:
    return int(time.time() * 1000)


def _new_id(prefix: str) -> str:
    return f"{prefix}-{secrets.token_hex(8)}"


def grade_rank(grade: str) -> int:
    return rules.GRADE_ORDER.index(grade)


def grade_at_least(grade: str, minimum: str) -> bool:
    return grade_rank(grade) >= grade_rank(minimum)


def grade_for_signal(line: str, signal: str) -> tuple[str, str]:
    """信号定档：先按线、再按级（设计稿 §1.4，顺序不可颠倒）。"""
    signals = rules.LINE_SIGNALS.get(line)
    if signals is None:
        raise GovernanceError("UNKNOWN_LINE", f"未知的线：{line}")
    hit = signals.get(signal)
    if hit is None:
        raise GovernanceError("UNKNOWN_SIGNAL", f"线 {line} 下无信号：{signal}")
    return hit


def evaluate_l1(checks: dict) -> tuple[bool, list[str]]:
    """L1 四项关卡：任一失败直接拒，不进人工队列（设计稿 §2.5）。"""
    failed = [name for name in rules.L1_CHECKS if not checks.get(name)]
    return (not failed, failed)


# ------------------------------------------------------------------ 引擎
class GovernanceEngine:
    def __init__(self, connection: sqlite3.Connection,
                 clock=now_ms):
        self.conn = connection
        self.clock = clock
        store.ensure_schema(connection)

    # -- 内部小工具 -------------------------------------------------
    def _now(self) -> int:
        return int(self.clock())

    def _get_item(self, item_id: str) -> dict:
        row = self.conn.execute(
            "SELECT id, kind, title, author_id, state, l1_result, trust_score,"
            " version, created_at_ms, updated_at_ms, decided_by, decided_at_ms,"
            " reason, rule_id FROM gv_review_items WHERE id=?", (item_id,)
        ).fetchone()
        if row is None:
            raise GovernanceError("ITEM_NOT_FOUND", f"审核对象不存在：{item_id}")
        keys = ("id", "kind", "title", "author_id", "state", "l1_result",
                "trust_score", "version", "created_at_ms", "updated_at_ms",
                "decided_by", "decided_at_ms", "reason", "rule_id")
        return dict(zip(keys, row))

    def _transition(self, item: dict, action: str, actor: str,
                    actor_role: str | None, reason: str,
                    rule_id: str | None, automatic: bool) -> dict:
        key = (item["state"], action)
        if key not in rules.REVIEW_TRANSITIONS:
            raise GovernanceError(
                "INVALID_TRANSITION",
                f"状态 {item['state']} 不允许动作 {action}")
        if automatic and key not in rules.AUTO_TRANSITIONS:
            raise GovernanceError(
                "AUTO_FORBIDDEN",
                f"自动不能执行 {action}：终审决定一律要人（裁决 1）")
        to_state = rules.REVIEW_TRANSITIONS[key]
        now = self._now()
        self.conn.execute(
            """INSERT INTO gv_review_events
               (item_id, from_state, to_state, action, actor, actor_role,
                reason, rule_id, automatic, created_at_ms)
               VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)""",
            (item["id"], item["state"], to_state, action, actor,
             actor_role, reason, rule_id, 1 if automatic else 0, now),
        )
        self.conn.execute(
            "UPDATE gv_review_items SET state=?, updated_at_ms=?,"
            " decided_by=?, decided_at_ms=?, reason=?, rule_id=? WHERE id=?",
            (to_state, now, actor, now, reason, rule_id, item["id"]),
        )
        return self._get_item(item["id"])

    def _audit(self, *, actor: str, action: str, object_type: str,
               object_id: str, before: dict | None = None,
               after: dict | None = None, rule_id: str | None = None,
               actor_role: str | None = None,
               result: str = "ok") -> None:
        store.insert_audit(
            self.conn, actor=actor, action=action, object_type=object_type,
            object_id=object_id, before=before, after=after, rule_id=rule_id,
            actor_role=actor_role, result=result,
            created_at_ms=self._now())

    @staticmethod
    def _require_human(actor: str, actor_role: str | None,
                       allowed_roles: tuple) -> None:
        if actor == "system":
            raise GovernanceError("HUMAN_REQUIRED", "该动作必须由人执行，自动不能做")
        if actor_role not in allowed_roles:
            raise GovernanceError(
                "RBAC_FORBIDDEN", f"需要角色：{'/'.join(allowed_roles)}")

    # -- 审核队列 ----------------------------------------------------
    def submit_item(self, kind: str, title: str, author_id: str) -> dict:
        if kind not in ("skill", "demo"):
            raise GovernanceError("BAD_KIND", "kind 只能是 skill 或 demo")
        if not title or len(title) > 200:
            raise GovernanceError("BAD_TITLE", "标题必填，≤200 字")
        now = self._now()
        item_id = _new_id("rv")
        self.conn.execute(
            """INSERT INTO gv_review_items
               (id, kind, title, author_id, state, created_at_ms, updated_at_ms)
               VALUES (?, ?, ?, ?, 'draft', ?, ?)""",
            (item_id, kind, title, author_id, now, now),
        )
        self._audit(actor=author_id, action="review.submit",
                    object_type=f"review:{kind}", object_id=item_id,
                    after={"state": "draft", "title": title})
        self.conn.commit()
        return self._get_item(item_id)

    def l1_screen(self, item_id: str, checks: dict, evidence: str = "") -> dict:
        """L1 关卡：只做拒 / 标 / 过；通过后进人工队列，不是直接上架。

        诚实边界（设计稿 §10 H03）：L1 自动扫描的四项关卡代码尚未实现，
        本方法不伪造扫描结果——``checks`` 必须来自一次真实的核对（人工
        或外部脚本），且必须附 ``evidence``（核对证据：测试日志摘要、
        扫描命令输出等）；无证据不予记录。自动扫描器落地后由扫描器
        直接调同一入口，``actor`` 改为扫描器身份。
        """
        if not evidence or not evidence.strip():
            raise GovernanceError(
                "EVIDENCE_REQUIRED",
                "L1 结果必须附证据（测试日志摘要或扫描输出），无证据不予记录")
        item = self._get_item(item_id)
        if item["state"] not in ("submitted", "scanned"):
            raise GovernanceError(
                "INVALID_STATE", f"状态 {item['state']} 不能跑 L1 扫描")
        # 草稿必须先提交（submit 动作由作者做，不由扫描代劳）。
        if item["state"] == "submitted":
            passed, failed = evaluate_l1(checks)
            l1_result = "pass" if passed else "fail"
            self.conn.execute(
                "UPDATE gv_review_items SET l1_result=? WHERE id=?",
                (l1_result, item_id))
            if not passed:
                item = self._get_item(item_id)
                out = self._transition(
                    item, "l1_fail", "system", None,
                    "L1 失败直接拒：" + "、".join(
                        rules.L1_CHECK_NAMES[f] for f in failed),
                    None, automatic=True)
                self._audit(actor="system", action="review.l1_fail",
                            object_type=f"review:{item['kind']}",
                            object_id=item_id,
                            before={"state": "submitted"},
                            after={"state": "auto_rejected", "failed": failed,
                                   "evidence": evidence.strip()})
                self.conn.commit()
                return out
            # 通过：submitted → scanned → pending_human（两段事件，一次扫描）。
            item = self._get_item(item_id)
            item = self._transition(item, "l1_pass", "system", None,
                                    "L1 四项全通过，进人工队列", None,
                                    automatic=True)
            item = self._transition(item, "l1_pass", "system", None,
                                    "L1 全通过，进人工队列", None,
                                    automatic=True)
            self._audit(actor="system", action="review.l1_pass",
                        object_type=f"review:{item['kind']}",
                        object_id=item_id,
                        before={"state": "submitted"},
                        after={"state": "pending_human",
                               "evidence": evidence.strip()})
            self.conn.commit()
            return item
        # scanned 状态：补扫一次，通过进人工队列。
        passed, failed = evaluate_l1(checks)
        if not passed:
            out = self._transition(
                item, "l1_fail", "system", None,
                "L1 失败直接拒：" + "、".join(
                    rules.L1_CHECK_NAMES[f] for f in failed),
                None, automatic=True)
            self._audit(actor="system", action="review.l1_fail",
                        object_type=f"review:{item['kind']}",
                        object_id=item_id,
                        before={"state": "scanned"},
                        after={"state": "auto_rejected", "failed": failed,
                   "evidence": evidence.strip()})
            self.conn.commit()
            return out
        out = self._transition(item, "l1_pass", "system", None,
                               "L1 全通过，进人工队列", None, automatic=True)
        self._audit(actor="system", action="review.l1_pass",
                    object_type=f"review:{item['kind']}",
                    object_id=item_id,
                    before={"state": "scanned"},
                    after={"state": "pending_human",
                           "evidence": evidence.strip()})
        self.conn.commit()
        return out

    def run_l1_scan(self, item_id: str, manifest: object = None,
                    content: str = "", test_report: str | None = None,
                    ) -> dict:
        """跑一次服务端 L1 自动扫描（D-08）并记录结果。

        扫描本身在 ``l1scan.scan_submission`` 里做（纯函数）；本方法只做
        两件有状态的事：① 把四项结果喂给 ``l1_screen`` 走状态机（失败
        直接拒，不进人工队列；草稿 / 已终审状态按 ``INVALID_STATE`` 拒绝，
        不伪造一次扫描）；② 把逐项详情写进 ``gv_l1_scans`` 供
        ``GET .../l1`` 查询。扫描器身份是 ``l1-scanner``，不是人。
        """
        from .l1scan import scan_submission
        item = self._get_item(item_id)
        scan = scan_submission(kind=item["kind"], manifest=manifest,
                               content=content or "",
                               test_report=test_report)
        out = self.l1_screen(item_id, scan["checks"],
                             evidence=scan["evidence"])
        store.insert_l1_scan(
            self.conn, item_id=item_id, kind=item["kind"],
            checks=scan["checks"], details=scan["details"],
            failures=scan["failures"], evidence=scan["evidence"],
            created_at_ms=self._now())
        self.conn.commit()
        return {"item": out, "scan": scan}

    def get_l1_scans(self, item_id: str, limit: int = 20) -> list[dict]:
        """某审核对象历次 L1 自动扫描（最新在前）。"""
        self._get_item(item_id)  # 不存在即抛错
        return store.list_l1_scans(self.conn, item_id, limit=limit)

    def submit_for_review(self, item_id: str, actor: str) -> dict:
        """草稿 → 已提交（作者提交；提交后才跑 L1）。"""
        item = self._get_item(item_id)
        if item["author_id"] != actor:
            raise GovernanceError("NOT_AUTHOR", "只有作者本人能提交审核")
        out = self._transition(item, "submit", actor, None,
                               "作者提交审核", None, automatic=False)
        self._audit(actor=actor, action="review.submit",
                    object_type=f"review:{item['kind']}", object_id=item_id,
                    before={"state": "draft"}, after={"state": "submitted"})
        self.conn.commit()
        return out

    def decide(self, item_id: str, action: str, actor: str,
               actor_role: str | None, reason: str,
               rule_id: str | None = None) -> dict:
        """人工裁决：approve / reject / freeze / restore / remove。

        一律要人（actor 不能是 system），reason 必填（写进审计与通知）。
        """
        if action not in ("approve", "reject", "freeze", "restore", "remove"):
            raise GovernanceError("BAD_ACTION", f"未知的人工裁决动作：{action}")
        if not reason or not reason.strip():
            raise GovernanceError("REASON_REQUIRED", "处置原因必填，写入审计日志")
        self._require_human(actor, actor_role, rules.GOVERNANCE_REVIEW_ROLES)
        item = self._get_item(item_id)
        before = {"state": item["state"]}
        out = self._transition(item, action, actor, actor_role,
                               reason.strip(), rule_id, automatic=False)
        self._audit(actor=actor, actor_role=actor_role,
                    action=f"review.{action}",
                    object_type=f"review:{item['kind']}", object_id=item_id,
                    before=before, after={"state": out["state"]},
                    rule_id=rule_id)
        self.conn.commit()
        return out

    def list_queue(self, kind: str, state: str | None = None,
                   limit: int = 100) -> list[dict]:
        where = "kind=?"
        args: list = [kind]
        if state:
            if state not in rules.REVIEW_STATES:
                raise GovernanceError("BAD_STATE", f"未知状态：{state}")
            where += " AND state=?"
            args.append(state)
        rows = self.conn.execute(
            "SELECT id, kind, title, author_id, state, l1_result, trust_score,"
            " created_at_ms, updated_at_ms, decided_by, decided_at_ms, reason"
            " FROM gv_review_items WHERE " + where +
            " ORDER BY updated_at_ms DESC, id DESC LIMIT ?",
            (*args, limit)).fetchall()
        keys = ("id", "kind", "title", "author_id", "state", "l1_result",
                "trust_score", "created_at_ms", "updated_at_ms",
                "decided_by", "decided_at_ms", "reason")
        return [dict(zip(keys, r)) for r in rows]

    def list_by_author(self, author_id: str, kind: str | None = None,
                      limit: int = 100) -> list[dict]:
        """作者自查：我提交的 Skill / Demo 与它们的状态（只读视图，
        状态流转的唯一事实来源是审核队列，个人中心只读、不写状态）。"""
        where = "author_id=?"
        args: list = [author_id]
        if kind:
            where += " AND kind=?"
            args.append(kind)
        rows = self.conn.execute(
            "SELECT id, kind, title, author_id, state, l1_result, trust_score,"
            " created_at_ms, updated_at_ms, decided_by, decided_at_ms, reason"
            " FROM gv_review_items WHERE " + where +
            " ORDER BY updated_at_ms DESC, id DESC LIMIT ?",
            (*args, limit)).fetchall()
        keys = ("id", "kind", "title", "author_id", "state", "l1_result",
                "trust_score", "created_at_ms", "updated_at_ms",
                "decided_by", "decided_at_ms", "reason")
        return [dict(zip(keys, r)) for r in rows]

    def get_item_events(self, item_id: str) -> list[dict]:
        """一次审核对象全部流转事件（谁、原因码、是否自动），进审计日志。"""
        self._get_item(item_id)  # 不存在即抛错
        rows = self.conn.execute(
            "SELECT from_state, to_state, action, actor, actor_role, reason,"
            " rule_id, automatic, created_at_ms FROM gv_review_events"
            " WHERE item_id=? ORDER BY created_at_ms ASC, id ASC",
            (item_id,)).fetchall()
        keys = ("from_state", "to_state", "action", "actor", "actor_role",
                "reason", "rule_id", "automatic", "created_at_ms")
        return [dict(zip(keys, r)) for r in rows]

    # -- 举报 --------------------------------------------------------
    def file_report(self, item_id: str, item_kind: str, category: str,
                    reporter_id: str, detail: str = "") -> dict:
        if category not in rules.REPORT_CATEGORIES:
            raise GovernanceError("BAD_CATEGORY", f"举报分类未知：{category}")
        item = self._get_item(item_id)
        if item["kind"] != item_kind:
            raise GovernanceError("KIND_MISMATCH", "举报对象类型与记录不符")
        now = self._now()
        report_id = _new_id("rp")
        self.conn.execute(
            """INSERT INTO gv_reports
               (id, item_id, item_kind, category, reporter_id, detail,
                status, created_at_ms)
               VALUES (?, ?, ?, ?, ?, ?, 'pending', ?)""",
            (report_id, item_id, item_kind, category, reporter_id, detail, now),
        )
        # 被举报：已发布的内容先进复核态（先冻结评分与排名，不下架）。
        if item["state"] == "published":
            self._transition(item, "report", reporter_id, None,
                             f"举报（{rules.REPORT_CATEGORIES[category]}）："
                             "先冻结评分与排名，再复核",
                             None, automatic=False)
        self._audit(actor=reporter_id, action="report.file",
                    object_type=f"review:{item_kind}", object_id=item_id,
                    after={"report_id": report_id, "category": category})
        self.conn.commit()
        return self.get_report(report_id)

    def get_report(self, report_id: str) -> dict:
        row = self.conn.execute(
            "SELECT id, item_id, item_kind, category, reporter_id, detail,"
            " status, created_at_ms, responded_at_ms, decided_at_ms, decided_by"
            " FROM gv_reports WHERE id=?", (report_id,)).fetchone()
        if row is None:
            raise GovernanceError("REPORT_NOT_FOUND", f"举报不存在：{report_id}")
        keys = ("id", "item_id", "item_kind", "category", "reporter_id",
                "detail", "status", "created_at_ms", "responded_at_ms",
                "decided_at_ms", "decided_by")
        return dict(zip(keys, row))

    def list_reports(self, status: str | None = None,
                     limit: int = 100) -> list[dict]:
        """后台举报队列（只读列表）：供指挥台“待处理举报数”卡片与
        审核页按举报查条目。状态只有 pending（待处理）与复核结论
        confirmed / rejected / malicious；respond 只写 responded_at_ms，
        不改 status（见 respond_report）。"""
        if status is not None and status not in (
                "pending", "confirmed", "rejected", "malicious"):
            raise GovernanceError("BAD_STATE", f"未知举报状态：{status}")
        where = "1=1"
        args: list = []
        if status:
            where += " AND status=?"
            args.append(status)
        rows = self.conn.execute(
            "SELECT id, item_id, item_kind, category, reporter_id, detail,"
            " status, created_at_ms, responded_at_ms, decided_at_ms, decided_by"
            " FROM gv_reports WHERE " + where +
            " ORDER BY created_at_ms DESC, id DESC LIMIT ?",
            (*args, limit)).fetchall()
        keys = ("id", "item_id", "item_kind", "category", "reporter_id",
                "detail", "status", "created_at_ms", "responded_at_ms",
                "decided_at_ms", "decided_by")
        return [dict(zip(keys, r)) for r in rows]

    def respond_report(self, report_id: str, actor: str,
                       actor_role: str | None) -> dict:
        """举报响应（1 个工作日内）：响应并冻结，不是出结论。"""
        self._require_human(actor, actor_role, rules.GOVERNANCE_REVIEW_ROLES)
        report = self.get_report(report_id)
        if report["status"] != "pending":
            raise GovernanceError("REPORT_CLOSED", "该举报已处理")
        now = self._now()
        self.conn.execute(
            "UPDATE gv_reports SET responded_at_ms=? WHERE id=?",
            (now, report_id))
        self._audit(actor=actor, actor_role=actor_role, action="report.respond",
                    object_type="report", object_id=report_id,
                    before={"status": "pending"},
                    after={"status": "pending", "responded_at_ms": now})
        self.conn.commit()
        return self.get_report(report_id)

    def resolve_report(self, report_id: str, verdict: str, actor: str,
                       actor_role: str | None, reason: str) -> dict:
        """举报复核结论：confirmed / rejected / malicious（查实恶意举报）。"""
        if verdict not in ("confirmed", "rejected", "malicious"):
            raise GovernanceError("BAD_VERDICT", f"未知复核结论：{verdict}")
        if not reason or not reason.strip():
            raise GovernanceError("REASON_REQUIRED", "复核结论原因必填")
        self._require_human(actor, actor_role, rules.GOVERNANCE_REVIEW_ROLES)
        report = self.get_report(report_id)
        if report["status"] != "pending":
            raise GovernanceError("REPORT_CLOSED", "该举报已处理")
        now = self._now()
        self.conn.execute(
            "UPDATE gv_reports SET status=?, decided_at_ms=?, decided_by=?"
            " WHERE id=?", (verdict, now, actor, report_id))
        self._audit(actor=actor, actor_role=actor_role,
                    action=f"report.{verdict}",
                    object_type="report", object_id=report_id,
                    before={"status": "pending"},
                    after={"status": verdict})
        if verdict == "malicious":
            # 查实恶意举报：扣信任分并公示一次（设计稿 §3.3）。
            self._adjust_trust_locked(
                report["reporter_id"],
                -rules.MALICIOUS_REPORT_TRUST_PENALTY,
                actor, actor_role,
                f"恶意举报查实（举报 {report_id}）：扣信任分"
                f" {rules.MALICIOUS_REPORT_TRUST_PENALTY} 分并公示一次",
                rule_id="community/malicious-report")
        self.conn.commit()
        return self.get_report(report_id)

    def reporter_accuracy(self, reporter_id: str) -> dict:
        """举报准确率：取最近 20 次；不足 20 次按实际次数算；少于 5 次
        不扣权重、只记录（裁决 3）。返回 {total, correct, accuracy}，
        accuracy 在 total < 5 时为 None（不参与权重计算）。"""
        rows = self.conn.execute(
            "SELECT status FROM gv_reports WHERE reporter_id=?"
            " AND status IN ('confirmed','rejected','malicious')"
            " ORDER BY created_at_ms DESC, rowid DESC LIMIT ?",
            (reporter_id, rules.REPORT_ACCURACY_WINDOW)).fetchall()
        total = len(rows)
        correct = sum(1 for (s,) in rows if s == "confirmed")
        return {
            "total": total,
            "correct": correct,
            "accuracy": (correct / total) if total >= rules.REPORT_ACCURACY_MIN else None,
            "window": rules.REPORT_ACCURACY_WINDOW,
            "counts_toward_weight": total >= rules.REPORT_ACCURACY_MIN,
        }

    # -- 信任分 ------------------------------------------------------
    def trust_score(self, user_id: str) -> int:
        row = self.conn.execute(
            "SELECT score FROM gv_trust WHERE user_id=?", (user_id,)).fetchone()
        return row[0] if row else rules.TRUST_DEFAULT

    def adjust_trust(self, user_id: str, delta: int, actor: str,
                     actor_role: str | None, reason: str,
                     rule_id: str | None = None) -> int:
        self._require_human(actor, actor_role, rules.GOVERNANCE_REVIEW_ROLES)
        out = self._adjust_trust_locked(user_id, delta, actor, actor_role,
                                        reason, rule_id)
        self.conn.commit()
        return out

    def _adjust_trust_locked(self, user_id: str, delta: int, actor: str,
                             actor_role: str | None, reason: str,
                             rule_id: str | None) -> int:
        before = self.trust_score(user_id)
        after = max(rules.TRUST_MIN, min(rules.TRUST_MAX, before + delta))
        now = self._now()
        self.conn.execute(
            "INSERT INTO gv_trust (user_id, score, updated_at_ms)"
            " VALUES (?, ?, ?) ON CONFLICT(user_id) DO UPDATE"
            " SET score=excluded.score, updated_at_ms=excluded.updated_at_ms",
            (user_id, after, now))
        self._audit(actor=actor, actor_role=actor_role, action="trust.adjust",
                    object_type="user", object_id=user_id,
                    before={"trust_score": before},
                    after={"trust_score": after, "reason": reason},
                    rule_id=rule_id)
        return after

    # -- 梯度处置 ----------------------------------------------------
    def apply_gradient(self, user_id: str, grade: str, rule_id: str | None,
                       reason: str, actor: str, actor_role: str | None,
                       source_type: str, source_id: str) -> dict:
        """按梯度处置一个账号。G0 只记录；G1+ 记 strike；G3+ 必须人工复核。

        只动分发（评分、排名、结算、新安装），不动用户本地已安装的东西。
        """
        if grade not in rules.GRADE_ORDER:
            raise GovernanceError("BAD_GRADE", f"未知档位：{grade}")
        if not reason or not reason.strip():
            raise GovernanceError("REASON_REQUIRED", "处置原因必填")
        if grade_rank(grade) >= grade_rank(rules.HUMAN_REVIEW_REQUIRED_FROM):
            self._require_human(actor, actor_role,
                                rules.GOVERNANCE_USER_ACTION_ROLES)
        now = self._now()
        action_name = {"G0": "observe", "G1": "warn", "G2": "mute",
                       "G3": "suspend", "G4": "ban"}[grade]
        before = {"status": "normal"}
        after = {"status": action_name, "grade": grade}
        if grade == "G0":
            self._audit(actor=actor, actor_role=actor_role,
                        action="user.observe", object_type="user",
                        object_id=user_id, before=before, after=after,
                        rule_id=rule_id, result="observed")
            self.conn.commit()
            return {"user_id": user_id, "grade": grade, "action": "observe",
                    "strike": None}
        action_id = _new_id("ac")
        expires_at = (now + rules.STRIKE_TTL_DAYS * DAY_MS
                      if grade in ("G1", "G2") else None)
        self.conn.execute(
            """INSERT INTO gv_actions
               (id, user_id, grade, action, rule_id, reason, actor, actor_role,
                source_type, source_id, before_value, after_value,
                created_at_ms, expires_at_ms)
               VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)""",
            (action_id, user_id, grade, action_name, rule_id, reason.strip(),
             actor, actor_role, source_type, source_id,
             json.dumps(before, ensure_ascii=False),
             json.dumps(after, ensure_ascii=False), now, expires_at),
        )
        strike_id = _new_id("st")
        # strike 钉到本次处置 action 上：申诉成功撤销 action 时，
        # 同批撤销它产生的 strike（记录清零，视同未发生）。
        self.conn.execute(
            """INSERT INTO gv_strikes
               (id, user_id, grade, rule_id, reason, source_type, source_id,
                created_at_ms, expires_at_ms)
               VALUES (?, ?, ?, ?, ?, 'action', ?, ?, ?)""",
            (strike_id, user_id, grade, rule_id, reason.strip(),
             action_id, now,
             now + rules.STRIKE_TTL_DAYS * DAY_MS),
        )
        self._audit(actor=actor, actor_role=actor_role,
                    action=f"user.{action_name}", object_type="user",
                    object_id=user_id, before=before, after=after,
                    rule_id=rule_id)
        self.conn.commit()
        return {"user_id": user_id, "grade": grade, "action": action_name,
                "action_id": action_id, "strike_id": strike_id,
                "expires_at_ms": now + rules.STRIKE_TTL_DAYS * DAY_MS}

    def active_strikes(self, user_id: str, at_ms: int | None = None) -> list[dict]:
        """有效 strike：未撤销、且在 90 天有效期内（过期即清零，不留痕删除，
        只按过期过滤；需要“过期清零”事件时由调用方记审计）。"""
        at = at_ms if at_ms is not None else self._now()
        rows = self.conn.execute(
            "SELECT id, user_id, grade, rule_id, reason, source_type,"
            " source_id, created_at_ms, expires_at_ms FROM gv_strikes"
            " WHERE user_id=? AND revoked_at_ms IS NULL AND expires_at_ms>?"
            " ORDER BY created_at_ms DESC",
            (user_id, at)).fetchall()
        keys = ("id", "user_id", "grade", "rule_id", "reason", "source_type",
                "source_id", "created_at_ms", "expires_at_ms")
        return [dict(zip(keys, r)) for r in rows]

    def grade_count_in_window(self, user_id: str, grade: str, days: int,
                              at_ms: int | None = None) -> int:
        """窗口内某档 strike 次数（如 90 天内第 3 次 G3 → G4）。"""
        at = at_ms if at_ms is not None else self._now()
        row = self.conn.execute(
            "SELECT COUNT(*) FROM gv_strikes WHERE user_id=? AND grade=?"
            " AND revoked_at_ms IS NULL AND created_at_ms>? AND created_at_ms<=?",
            (user_id, grade, at - days * DAY_MS, at)).fetchone()
        return row[0]

    def penalty_records(self, user_id: str) -> list[dict]:
        """用户在设置里看到自己的全部处罚记录：条目、级别、原因、有效期、
        是否过期 / 已撤销（设计稿 §1.5 规则④）。只读，不写状态。"""
        now = self._now()
        rows = self.conn.execute(
            "SELECT id, grade, action, rule_id, reason, actor, created_at_ms,"
            " expires_at_ms, revoked_at_ms FROM gv_actions"
            " WHERE user_id=? ORDER BY created_at_ms DESC",
            (user_id,)).fetchall()
        out = []
        for r in rows:
            expired = (r[7] is not None and r[7] <= now)
            out.append({
                "id": r[0], "grade": r[1], "action": r[2], "rule_id": r[3],
                "reason": r[4], "actor": r[5], "created_at_ms": r[6],
                "expires_at_ms": r[7], "revoked_at_ms": r[8],
                "expired": expired, "revoked": r[8] is not None,
                "active": (not expired) and r[8] is None,
            })
        return out

    def list_public_dispositions(self, limit: int = 50) -> list[dict]:
        """公开处置日志：每次下架 / 冻结 / 恢复记一条（时间、对象、原因、
        处理人代号——代号不是真名）。不含用户邮箱与举报人身份。"""
        rows = self.conn.execute(
            "SELECT created_at_ms, user_id, grade, action, reason, actor_role,"
            " actor FROM gv_actions WHERE grade IN ('G3','G4')"
            " ORDER BY created_at_ms DESC LIMIT ?",
            (limit,)).fetchall()
        out = []
        for (created_at_ms, user_id, grade, action, reason,
             actor_role, actor) in rows:
            code = hashlib.sha256(actor.encode("utf-8")).hexdigest()[:6]
            out.append({
                "created_at_ms": created_at_ms,
                "object": f"user:{user_id}",
                "grade": grade, "action": action, "reason": reason,
                "actor_code": f"{actor_role or 'reviewer'}-{code}",
            })
        return out

    # -- 申诉 --------------------------------------------------------
    def file_appeal(self, target_type: str, target_id: str,
                    appellant_id: str, reason: str) -> dict:
        if target_type not in ("action", "review_item"):
            raise GovernanceError("BAD_TARGET", "申诉对象只能是 action 或 review_item")
        if not reason or not reason.strip():
            raise GovernanceError("REASON_REQUIRED", "申诉理由必填")
        original_actor: str
        if target_type == "action":
            row = self.conn.execute(
                "SELECT actor FROM gv_actions WHERE id=?", (target_id,)).fetchone()
            if row is None:
                raise GovernanceError("TARGET_NOT_FOUND", f"处置记录不存在：{target_id}")
            original_actor = row[0]
        else:
            item = self._get_item(target_id)
            if item["state"] not in ("removed", "rejected", "reported"):
                raise GovernanceError(
                    "INVALID_STATE", f"状态 {item['state']} 不可申诉")
            original_actor = item.get("decided_by") or ""
        now = self._now()
        appeal_id = _new_id("ap")
        self.conn.execute(
            """INSERT INTO gv_appeals
               (id, target_type, target_id, appellant_id, original_actor,
                reason, status, created_at_ms, due_at_ms)
               VALUES (?, ?, ?, ?, ?, ?, 'open', ?, ?)""",
            (appeal_id, target_type, target_id, appellant_id, original_actor,
             reason.strip(), now, now + rules.APPEAL_DEADLINE_DAYS * DAY_MS),
        )
        if target_type == "review_item":
            item = self._get_item(target_id)
            self._transition(item, "appeal", appellant_id, None,
                             "申诉已提交，换人复核，14 天内出结果",
                             None, automatic=False)
        self._audit(actor=appellant_id, action="review.appeal_open",
                    object_type=target_type, object_id=target_id,
                    after={"appeal_id": appeal_id,
                           "due_at_ms": now + rules.APPEAL_DEADLINE_DAYS * DAY_MS})
        self.conn.commit()
        return self.get_appeal(appeal_id)

    def list_appeals(self, status: str | None = None,
                     limit: int = 100) -> list[dict]:
        """申诉队列（D-07）：最新在前；status 只认 open / upheld /
        rejected。复核 14 天时限与换人复核由 ``decide_appeal`` 执行，
        本方法只列队，不裁决。"""
        where = "1=1"
        args: list = []
        if status:
            if status not in ("open", "upheld", "rejected"):
                raise GovernanceError("BAD_STATUS", f"未知申诉状态：{status}")
            where += " AND status=?"
            args.append(status)
        rows = self.conn.execute(
            "SELECT id, target_type, target_id, appellant_id, original_actor,"
            " reason, status, created_at_ms, due_at_ms, decided_at_ms,"
            " decided_by, decision_note FROM gv_appeals WHERE " + where +
            " ORDER BY created_at_ms DESC, id DESC LIMIT ?",
            (*args, limit)).fetchall()
        keys = ("id", "target_type", "target_id", "appellant_id",
                "original_actor", "reason", "status", "created_at_ms",
                "due_at_ms", "decided_at_ms", "decided_by", "decision_note")
        return [dict(zip(keys, r)) for r in rows]

    def get_appeal(self, appeal_id: str) -> dict:
        row = self.conn.execute(
            "SELECT id, target_type, target_id, appellant_id, original_actor,"
            " reason, status, created_at_ms, due_at_ms, decided_at_ms,"
            " decided_by, decision_note FROM gv_appeals WHERE id=?",
            (appeal_id,)).fetchone()
        if row is None:
            raise GovernanceError("APPEAL_NOT_FOUND", f"申诉不存在：{appeal_id}")
        keys = ("id", "target_type", "target_id", "appellant_id",
                "original_actor", "reason", "status", "created_at_ms",
                "due_at_ms", "decided_at_ms", "decided_by", "decision_note")
        return dict(zip(keys, row))

    def decide_appeal(self, appeal_id: str, reviewer: str,
                      reviewer_role: str | None, uphold: bool,
                      note: str) -> dict:
        """申诉复核：必须换人（复核人 ≠ 首次处置人），14 天内出结果；
        成功则记录清零（撤销处置 / 恢复内容），视同未发生。"""
        if not note or not note.strip():
            raise GovernanceError("REASON_REQUIRED", "复核结论必填")
        self._require_human(reviewer, reviewer_role,
                            rules.GOVERNANCE_REVIEW_ROLES)
        appeal = self.get_appeal(appeal_id)
        if appeal["status"] != "open":
            raise GovernanceError("APPEAL_CLOSED", "该申诉已出结论")
        if reviewer == appeal["original_actor"]:
            raise GovernanceError(
                "APPEAL_SAME_REVIEWER",
                "申诉必须由未参与首次处置的人复核（换人复核）")
        now = self._now()
        late = now > appeal["due_at_ms"]
        status = "upheld" if uphold else "rejected"
        self.conn.execute(
            "UPDATE gv_appeals SET status=?, decided_at_ms=?, decided_by=?,"
            " decision_note=? WHERE id=?",
            (status, now, reviewer, note.strip(), appeal_id))
        if appeal["target_type"] == "action":
            if uphold:
                self.conn.execute(
                    "UPDATE gv_actions SET revoked_at_ms=?, revoked_by=?"
                    " WHERE id=?", (now, reviewer, appeal["target_id"]))
                self.conn.execute(
                    "UPDATE gv_strikes SET revoked_at_ms=?, revoked_by=?"
                    " WHERE source_type='action' AND source_id=?",
                    (now, reviewer, appeal["target_id"]))
        else:
            item = self._get_item(appeal["target_id"])
            action = "appeal_upheld" if uphold else "appeal_rejected"
            self._transition(item, action, reviewer, reviewer_role,
                             note.strip(), None, automatic=False)
        self._audit(actor=reviewer, actor_role=reviewer_role,
                    action=f"review.appeal_{status}",
                    object_type=appeal["target_type"],
                    object_id=appeal["target_id"],
                    before={"appeal_status": "open"},
                    after={"appeal_status": status, "late": late})
        self.conn.commit()
        return self.get_appeal(appeal_id)


# ---------------------------------------------------------- 计费 / 财务接口（纯函数）
def refund_clawback(purchased_credits: int, consumed_credits: int,
                    amount_minor: int,
                    price_minor_per_credit: int = rules.CREDIT_PRICE_MINOR) -> dict:
    """退款扣回积分（设计稿 §6.1、财务稿 §2.5）：
    积分一旦消费（产生上游成本）不退，未消费部分按比例退；退款后积分
    同步扣回，不得出现“钱退了、积分还在”的窗口。

    返回：未消费积分 / 应扣回积分 / 应退金额（分）/ 不退金额（分）。
    本函数只算数，不写账：真正的退款与扣回由财务侧按 mt_refunds
    （points_returned 字段）执行，管控侧只在退款前冻结（G3）与复核。
    接线（D-02）：未接入运行链——真实退款流存在（
    ``billing/admin_api.py:736`` POST /orders/{order_id}/refund →
    ``multitenant/payments.py:494`` ``refund_via_channel`` →
    ``_mark_refunded``：渠道退款 + 权益撤销 + 额度回收 + 钱款分录），
    但它按钱（分）+ 权益 / 额度回收结算，没有“某订单已消费积分数”
    这一输入，无法真实喂数；硬接须新造消费数来源，属新建假流程，故不接。
    “退款前冻结（G3）”的执行方同样不存在。
    """
    if purchased_credits < 0 or consumed_credits < 0 or amount_minor < 0:
        raise GovernanceError("BAD_AMOUNT", "积分与金额不能为负")
    if consumed_credits > purchased_credits:
        raise GovernanceError("BAD_AMOUNT", "已消费积分不能超过购买积分")
    unconsumed = purchased_credits - consumed_credits
    points_returned = unconsumed
    refund_minor = min(amount_minor, unconsumed * price_minor_per_credit)
    return {
        "purchased_credits": purchased_credits,
        "consumed_credits": consumed_credits,
        "unconsumed_credits": unconsumed,
        "points_returned": points_returned,
        "refund_minor": refund_minor,
        "non_refundable_minor": amount_minor - refund_minor,
    }


def circuit_breaker(cost_minor: int, revenue_minor: int) -> dict:
    """成本熔断判定（设计稿 §6.2、财务稿 §4.4）。

    阈值 70%/85%/100% 是建议值、待 Noah 确认——本函数只按这组建议值
    算档位，不把建议值写成已定稿。熔断后降级为 BYOK，不是停服务；
    已在跑的任务不受影响（由调用方保证）。
    接线（D-02）：未接入运行链——应由月度成本核算调用，需当月上游成本
    与积分收入两个真实月度汇总，二者均不存在；relay 已有的熔断是另一套
    失败次数熔断（``relay_credits.RelayCircuitBreaker``），与本函数无关。
    """
    if cost_minor < 0 or revenue_minor < 0:
        raise GovernanceError("BAD_AMOUNT", "成本与收入不能为负")
    if revenue_minor == 0:
        ratio_bp = None
        level = "trip" if cost_minor > 0 else "ok"
    else:
        ratio_bp = cost_minor * 10000 // revenue_minor
        if ratio_bp >= rules.CIRCUIT_TRIP_BP:
            level = "trip"
        elif ratio_bp >= rules.CIRCUIT_RED_BP:
            level = "red"
        elif ratio_bp >= rules.CIRCUIT_YELLOW_BP:
            level = "yellow"
        else:
            level = "ok"
    actions = {
        "ok": "none",
        "yellow": "notify",
        "red": "limit_new_tasks",
        "trip": "degrade_to_byok",
    }
    return {
        "cost_minor": cost_minor, "revenue_minor": revenue_minor,
        "ratio_bp": ratio_bp, "level": level, "action": actions[level],
        "thresholds_suggested": True,
        "thresholds_bp": {
            "yellow": rules.CIRCUIT_YELLOW_BP,
            "red": rules.CIRCUIT_RED_BP,
            "trip": rules.CIRCUIT_TRIP_BP,
        },
    }


def repricing_notice_ok(announced_at_ms: int | None,
                        effective_at_ms: int) -> dict:
    """重定价公告合规检查（设计稿 §6.2）：换算率调整须提前 7 天公告，
    绝不静默改；已购积分换算率锁定。未公告即改换算率，按 G3 处置。
    接线（D-02）：未接入运行链——应由重定价激活关口调用；定价提案（
    ``guardian/pricing_ingest.py``）不带公告时间字段，无法真实喂数；
    现行 live 公告校验在 ``relay.py`` 经
    ``relay_credits.validate_repricing_notice``。
    """
    if announced_at_ms is None:
        return {"ok": False, "notice_days": None,
                "reason": "未公告即改换算率，按 G3 处置（冻结相关结算，Noah 复核）"}
    days = (effective_at_ms - announced_at_ms) / DAY_MS
    ok = days >= rules.REPRICING_NOTICE_DAYS
    return {"ok": ok, "notice_days": days,
            "reason": "" if ok else
            f"公告提前不足 {rules.REPRICING_NOTICE_DAYS} 天（实为 {days:.1f} 天）"}


def settlement_holds(sale: dict) -> list[dict]:
    """分成欺诈防控 F1–F6（设计稿 §6.4）。输入一笔成交的事实字段，
    输出应暂缓 / 拒绝的结算处置。无公开判例支撑（调研综合 U11），
    结算上线前须补一次专项评估——本函数只实现规则推导部分。
    接线（D-02）：未接入运行链——应由分成结算执行调用，无分成结算执行
    流；F6 税务与发票口径待会计 / 法务确认。
    """
    holds: list[dict] = []
    if sale.get("buyer_used_within_7d") is False:
        holds.append({"rule": "F1", "grade": "G2", "action": "hold_settlement",
                      "reason": "成交后 7 天内无使用记录：分成暂缓结算，复核后决定"})
    if sale.get("buyer_payment_id") and sale.get("buyer_payment_id") == sale.get("seller_payment_id"):
        holds.append({"rule": "F2", "grade": "G3", "action": "deny_settlement",
                      "reason": "买卖双方支付账号重合：该笔分成不结算，查实扣信任分并公示"})
    elif sale.get("buyer_device_id") and sale.get("buyer_device_id") == sale.get("seller_device_id"):
        holds.append({"rule": "F2", "grade": "G2", "action": "hold_settlement",
                      "reason": "买卖双方同一设备：该笔分成暂缓结算"})
    if sale.get("volume_spike_24h"):
        holds.append({"rule": "F3", "grade": "G3", "action": "freeze_settlement",
                      "reason": "同一 Skill 24 小时内成交爆发：先冻结结算再复核"})
    if sale.get("payee_change_requested") or sale.get("free_to_paid_requested"):
        holds.append({"rule": "F4", "grade": "G1", "action": "reject_request",
                      "reason": "收款人锁定：首次发布者为收款人，不可更改；"
                              "免费发布后不可转付费；一律拒绝"})
    if sale.get("settlement_summary_issued_by_day5") is False:
        holds.append({"rule": "F5", "grade": "G2", "action": "alert",
                      "reason": "逾期未出月度汇总单（每月 5 日前）：直升 G2 告警，通知创作者"})
    if not sale.get("tax_confirmed"):
        holds.append({"rule": "F6", "grade": "G0", "action": "block",
                      "reason": "税务与发票口径待会计 / 法务确认：在确认前，"
                              "创作者协议不写税目与发票口径"})
    return holds


def debt_guard(balance_credits: int) -> dict:
    """负余额保护（设计稿 §6.3、财务稿 §2.5，旧口径输入核对）：
    余额下限现为 0，真实余额永不为负；本函数接受负值输入仅用于核对旧口
    径数据，−50 是预检放行额度（余额不足 50 积分以内预检放行），不是
    余额下限。欠账上限 500 积分是建议值。欠账用户下次充值优先抵扣欠账，
    抵扣完成前不恢复宽限额度。
    接线（D-02）：未接入运行链——同一政策 relay 预检已用
    ``relay_credits.decide_precheck`` + ``deferred_debt_blocked``（
    ``relay.py:1293-1310``）与结算 ``relay._settle_overdraft``（余额扣到
    0、缺口记 ``mt_deferred_debts``）实现，本函数是重复实现，无真实输入来源。
    """
    if balance_credits >= 0:
        return {"status": "ok", "action": "none",
                "reason": "余额正常"}
    if balance_credits >= rules.GRACE_CREDITS:
        return {"status": "in_grace", "action": "none",
                "reason": "宽限 −50 积分内：先做完当前任务再提示"}
    if balance_credits > -rules.DEBT_CAP_CREDITS:
        return {"status": "over_grace", "action": "offset_next_topup",
                "reason": "超出宽限：欠账下次充值优先抵扣，抵扣完成前不恢复宽限额度"}
    return {"status": "frozen", "grade": "G2", "action": "freeze_new_task_pre_auth",
            "reason": "欠账超限（> 500 积分，建议值）：冻结该账号的新任务预扣（G2），"
                    "直至欠账清零；冻结前通知用户，不静默冻结"}


def triage_sentiment(level: str) -> dict:
    """舆情分级联动（设计稿 §7.2–§7.3）：舆情本身不是证据，舆情触发
    的是“复核”，不是“处置”。N1 只回复不复核；N2 触发内部复核；
    N3 直升复核 + 危机预案，1 小时内确认是唯一不放宽的底线。
    接线（D-02）：未接入运行链——应由舆情监测流调用；舆情监测无数据源
    与历史基线。
    """
    if level not in rules.SENTIMENT_LEVELS:
        raise GovernanceError("BAD_LEVEL", f"未知舆情级别：{level}")
    if level == "N1":
        return {"level": level, "needs_review": False, "action": "reply_and_log",
                "response_hours": rules.SENTIMENT_RESPONSE_HOURS["N1"],
                "reason": "N1 零星：公开回复 + 私信跟进；记入舆情日志；不触发内部复核"}
    if level == "N2":
        return {"level": level, "needs_review": True, "action": "internal_review",
                "response_hours": rules.SENTIMENT_RESPONSE_HOURS["N2"],
                "holding_hours": rules.SENTIMENT_HOLDING_HOURS["N2"],
                "first_update_hours": rules.SENTIMENT_FIRST_UPDATE_HOURS["N2"],
                "reason": "N2 扩散：暂停相关推广内容；发布 holding 声明；"
                        "触发内部复核（复核结论三选一：属实处置 / 部分属实整改 / 失实回应）"}
    return {"level": level, "needs_review": True, "action": "crisis_plan",
            "response_hours": rules.SENTIMENT_RESPONSE_HOURS["N3"],
            "holding_hours": rules.SENTIMENT_HOLDING_HOURS["N3"],
            "first_update_hours": rules.SENTIMENT_FIRST_UPDATE_HOURS["N3"],
            "reason": "N3 危机：暂停全部对外发布；1 小时内发布确认；"
                    "启动危机预案；法务介入"}
