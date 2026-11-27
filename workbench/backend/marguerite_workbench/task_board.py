"""智能体协作看板（agent-board）—— 提交 → 领取 → 交付 → 验收 的任务流转。

为什么放在工作台而不是 core / webui：工作台（workbench）是文件智能 + 专家团 +
agentloop 的融合根，天然拥有「把任务交给专家团分析、再跑 agentloop 出产物」
的两条执行路径；core 网关的 `queue.*` 是会话级任务队列（M2-C6），`queue.start`
在没有执行器时明确失败（见 `core/src/gateway/queue_rpc.rs` 的
``QUEUE_NO_EXECUTOR``）——它不是跨智能体协作面。本模块补的正是这一层：
任务以 JSON 文件落盘（``<data_dir>/board/``），结构对齐 studio 工程文件
（schemaVersion + revision + 原子保存），便于人直接读、diff、备份。

诚实性规则（对齐 AGENTS.md §8 与本仓 R1/R28）：
- 每个状态转移都返回真实落盘后的任务快照；写盘失败如实返回 ``persisted=False``
  （对齐 queue_rpc 的做法），不假装成功。
- 「验收」不是拍脑袋：``accept`` 走 ``harness.ledger.verdict`` 同款四态
  （passed / failed / unverified / unknown），默认 ``unverified``；
  调用方给 ``verdict=passed`` 时必须带 ``acceptance_note``，否则拒绝。
- 「领取」是独占的：已被领取（claim 用新值覆盖）再领取会失败并回传当前持有人。
- 「派专家」复用 ``experts.analyze``（五个蒸馏角色 + 八个专家团的可调分析器），
  结论与置信度原样入任务记录，不二次加工。
- 「跑循环」复用 ``agentloop.AgentLoop``，产物是真实的会话 JSONL；执行结果
  摘要写回任务 ``deliverable.answer``，失败也会写（ loudly，不静默）。
"""

from __future__ import annotations

import json
import os
import re
import tempfile
import threading
import uuid
from pathlib import Path
from typing import Any, Callable, Optional

BOARD_SCHEMA_VERSION = 1

# 任务生命周期（唯一合法状态集；从 core QueueStatus 的扁平集合改为协作语义）：
# submitted（待领取）→ claimed（已领取）→ delivered（已交付，待验收）
#   → accepted（验收通过） / rejected（验收退回 → 可再交付）
# cancelled 任意非终态可取消（终态 accepted/cancelled 不可再变）。
STATUSES = ("submitted", "claimed", "delivered", "accepted", "rejected", "cancelled")
_TERMINAL = ("accepted", "cancelled")

VERDICTS = ("passed", "failed", "unverified", "unknown")  # 对齐 harness.ledger.verdict 四态

_TITLE_MAX = 200
_DESC_MAX = 8000

# reviewer/owner 声明：宽松但非空，禁止纯空白与控制字符。
_ACTOR_RE = re.compile(r"^[\w][\w .\-@]{0,79}$", re.UNICODE)


class BoardError(Exception):
    """业务拒绝（状态机不允许 / 字段非法）。消息面向人，直接可显示。"""

    def __init__(self, code: str, message: str) -> None:
        super().__init__(message)
        self.code = code


def _now_ms() -> int:
    import time

    return int(time.time() * 1000)


def _check_actor(value: Any, field: str) -> str:
    text = str(value or "").strip()
    if not text:
        raise BoardError("INVALID_REQUEST", f"{field} 不可为空")
    if not _ACTOR_RE.match(text):
        raise BoardError("INVALID_REQUEST", f"{field} 只能是 1–80 个可见字符（字母/数字/点/横线/@/空格）")
    return text


class TaskBoard:
    """文件持久化的任务看板。一次实例持有一个目录；线程安全（进程内锁）。"""

    def __init__(self, data_dir: Path | str) -> None:
        self.dir = Path(data_dir) / "board"
        self._lock = threading.Lock()

    # ------------------------------------------------------------------ io
    def _path(self, task_id: str) -> Path:
        # id 由本模块生成（uuid4 hex 前 12 位）；外部传入时先挡掉路径味字符。
        if not re.fullmatch(r"tb_[0-9a-f]{6,32}", task_id or ""):
            raise BoardError("INVALID_REQUEST", "task id 非法（应为 tb_ + 小写十六进制）")
        return self.dir / f"{task_id}.json"

    def _read(self, task_id: str) -> Optional[dict]:
        path = self._path(task_id)
        if not path.is_file():
            return None
        try:
            data = json.loads(path.read_text(encoding="utf-8"))
        except Exception:
            return None  # 坏文件按「不存在」处理；列表视图会单独把它记进 errors
        return data if isinstance(data, dict) else None

    def _write(self, task: dict) -> None:
        """原子保存：临时文件 + os.replace（与 studio 的保存同一纪律）。"""
        self.dir.mkdir(parents=True, exist_ok=True)
        path = self._path(str(task["id"]))
        fd, tmp_name = tempfile.mkstemp(dir=str(self.dir), suffix=".tmp")
        try:
            with os.fdopen(fd, "w", encoding="utf-8") as fh:
                json.dump(task, fh, ensure_ascii=False, indent=2)
                fh.write("\n")
            os.replace(tmp_name, path)
        except Exception:
            try:
                os.unlink(tmp_name)
            except OSError:
                pass
            raise

    @staticmethod
    def _bump(task: dict) -> None:
        task["revision"] = int(task.get("revision") or 0) + 1
        task["updatedAt"] = _now_ms()

    # --------------------------------------------------------------- queries
    def list_tasks(self) -> dict:
        result: dict[str, Any] = {"tasks": [], "errors": [], "counts": {}}
        if not self.dir.is_dir():
            return result
        for path in sorted(self.dir.glob("tb_*.json")):
            try:
                data = json.loads(path.read_text(encoding="utf-8"))
                if not isinstance(data, dict):
                    raise ValueError("任务根节点不是对象")
            except Exception as exc:
                result["errors"].append({"file": path.name, "message": str(exc)[:160]})
                continue
            result["tasks"].append(self.view(data))
        result["tasks"].sort(key=lambda t: t.get("updatedAt") or 0, reverse=True)
        counts: dict[str, int] = {}
        for t in result["tasks"]:
            status = str(t.get("status") or "unknown")
            counts[status] = counts.get(status, 0) + 1
        result["counts"] = counts
        return result

    def get_task(self, task_id: str) -> Optional[dict]:
        data = self._read(task_id)
        return self.view(data) if data else None

    @staticmethod
    def view(task: dict) -> dict:
        """对外形状：只挑字段，防内部临时键泄漏。"""
        return {
            "id": task.get("id"),
            "title": task.get("title"),
            "description": task.get("description"),
            "status": task.get("status"),
            "priority": task.get("priority", 5),
            "submittedBy": task.get("submittedBy"),
            "claimedBy": task.get("claimedBy"),
            "deliverable": task.get("deliverable"),
            "acceptance": task.get("acceptance"),
            "reviews": task.get("reviews") or [],
            "expertRuns": task.get("expertRuns") or [],
            "agentRuns": task.get("agentRuns") or [],
            "revision": task.get("revision"),
            "createdAt": task.get("createdAt"),
            "updatedAt": task.get("updatedAt"),
        }

    # ------------------------------------------------------------- mutations
    def submit(self, title: str, description: str, submitted_by: str, priority: int = 5) -> dict:
        title = str(title or "").strip()
        if not title:
            raise BoardError("INVALID_REQUEST", "title 不可为空")
        if len(title) > _TITLE_MAX:
            raise BoardError("INVALID_REQUEST", f"title 过长（≤{_TITLE_MAX} 字符）")
        description = str(description or "").strip()
        if len(description) > _DESC_MAX:
            raise BoardError("INVALID_REQUEST", f"description 过长（≤{_DESC_MAX} 字符）")
        author = _check_actor(submitted_by, "submittedBy")
        if not isinstance(priority, int) or not 1 <= priority <= 9:
            raise BoardError("INVALID_REQUEST", "priority 只能是 1–9 的整数")
        now = _now_ms()
        task = {
            "schemaVersion": BOARD_SCHEMA_VERSION,
            "id": "tb_" + uuid.uuid4().hex[:12],
            "title": title,
            "description": description,
            "status": "submitted",
            "priority": priority,
            "submittedBy": author,
            "claimedBy": None,
            "deliverable": None,
            "acceptance": None,
            "reviews": [],
            "expertRuns": [],
            "agentRuns": [],
            "revision": 1,
            "createdAt": now,
            "updatedAt": now,
        }
        self._write(task)
        return self.view(task)

    def claim(self, task_id: str, claimed_by: str) -> dict:
        who = _check_actor(claimed_by, "claimedBy")
        with self._lock:
            task = self._require(task_id)
            status = str(task.get("status"))
            if status not in ("submitted", "rejected"):
                raise BoardError(
                    "INVALID_STATE",
                    f"任务当前是 {status}，只有 submitted / rejected 可领取",
                )
            current = task.get("claimedBy")
            if status == "rejected" and current and current != who:
                raise BoardError(
                    "INVALID_STATE",
                    f"任务被退回给原持有人 {current}，{who} 不能领取",
                )
            task["status"] = "claimed"
            task["claimedBy"] = who
            self._bump(task)
            self._write(task)
            return self.view(task)

    def deliver(self, task_id: str, delivered_by: str, answer: str, artifact: str | None = None) -> dict:
        who = _check_actor(delivered_by, "deliveredBy")
        answer = str(answer or "").strip()
        if not answer:
            raise BoardError("INVALID_REQUEST", "answer 不可为空（交付必须带内容，不许空手交）")
        with self._lock:
            task = self._require(task_id)
            status = str(task.get("status"))
            if status not in ("claimed", "delivered"):
                raise BoardError("INVALID_STATE", f"任务当前是 {status}，只有 claimed / delivered 可交付")
            holder = str(task.get("claimedBy") or "")
            if holder and holder != who:
                raise BoardError("INVALID_STATE", f"任务由 {holder} 持有，{who} 不能代为交付")
            if status == "claimed":
                task["claimedBy"] = task.get("claimedBy") or who
            deliverable = {
                "answer": answer[:_DESC_MAX],
                "artifact": str(artifact).strip() if artifact else None,
                "deliveredAt": _now_ms(),
                "deliveredBy": who,
                "persisted": None,  # 由 _write 的结果回填
            }
            task["deliverable"] = deliverable
            task["status"] = "delivered"
            task["acceptance"] = None  # 重新交付作废旧验收
            self._bump(task)
            try:
                self._write(task)
                task["deliverable"]["persisted"] = True
                self._write(task)
            except Exception as exc:
                task["deliverable"]["persisted"] = False
                task["deliverable"]["persistError"] = str(exc)[:160]
                raise BoardError("PERSIST_FAILED", f"交付已入内存但落盘失败：{exc}") from exc
            return self.view(task)

    def accept(self, task_id: str, reviewed_by: str, verdict: str, note: str = "") -> dict:
        reviewer = _check_actor(reviewed_by, "reviewedBy")
        if verdict not in VERDICTS:
            raise BoardError("INVALID_REQUEST", f"verdict 只能是 {'/'.join(VERDICTS)}")
        note = str(note or "").strip()
        if verdict == "passed" and not note:
            raise BoardError(
                "INVALID_REQUEST",
                "verdict=passed 必须附 acceptance_note（验收结论要能对账，不许裸通过）",
            )
        with self._lock:
            task = self._require(task_id)
            status = str(task.get("status"))
            if status != "delivered":
                raise BoardError("INVALID_STATE", f"任务当前是 {status}，只有 delivered 可验收")
            if str(task.get("claimedBy") or "") == reviewer:
                raise BoardError("SELF_REVIEW", "验收人不能是领取人本人（自审自过等于没有验收）")
            record = {
                "verdict": verdict,
                "note": note[:2000],
                "reviewedBy": reviewer,
                "reviewedAt": _now_ms(),
            }
            task["acceptance"] = record
            task["reviews"] = (task.get("reviews") or [])[-19:] + [record]
            if verdict == "passed":
                task["status"] = "accepted"
            elif verdict == "failed":
                task["status"] = "rejected"
                task["claimedBy"] = None  # 退回公共池，任何人都可再领取
            # unverified / unknown：停在 delivered，如实标注「没验出来」
            self._bump(task)
            self._write(task)
            return self.view(task)

    def cancel(self, task_id: str, by: str, reason: str = "") -> dict:
        who = _check_actor(by, "by")
        with self._lock:
            task = self._require(task_id)
            if str(task.get("status")) in _TERMINAL:
                raise BoardError("INVALID_STATE", f"任务已是终态 {task.get('status')}，不可取消")
            task["status"] = "cancelled"
            task["acceptance"] = {
                "verdict": "unknown",
                "note": (f"cancelled by {who}: {str(reason).strip()[:500]}").strip(),
                "reviewedBy": who,
                "reviewedAt": _now_ms(),
            }
            self._bump(task)
            self._write(task)
            return self.view(task)

    # ------------------------------------------------------------ executors
    def run_expert(self, task_id: str, role: str, mode: str = "standard_ask") -> dict:
        """派一个蒸馏专家/专家团角色分析任务描述（复用 experts.analyze_with_mode）。"""
        from marguerite_workbench import experts as experts_mod

        with self._lock:
            task = self._require(task_id)
        payload = {
            "title": task.get("title") or "",
            "description": task.get("description") or "",
            "deliverable": task.get("deliverable") or {},
        }
        analysis = experts_mod.analyze_with_mode(role, payload, mode)
        run = {
            "role": role,
            "mode": mode,
            "verdict": analysis.get("verdict"),
            "confidence": analysis.get("confidence"),
            "findings": analysis.get("findings") or [],
            "recommendations": analysis.get("recommendations") or [],
            "ranAt": _now_ms(),
        }
        with self._lock:
            task = self._require(task_id)
            task["expertRuns"] = (task.get("expertRuns") or [])[-19:] + [run]
            self._bump(task)
            self._write(task)
            return {"task": self.view(task), "analysis": analysis}

    def run_agent(
        self,
        task_id: str,
        workbench,  # marguerite_workbench.engine.Workbench
        bus=None,
        max_rounds: int = 8,
        max_repairs: int = 3,
    ) -> dict:
        """用 agentloop 真跑一次任务描述，把结果摘要写回 deliverable（不动状态）。"""
        from marguerite_workbench.agentloop import DEFAULT_MAX_REPAIRS, DEFAULT_MAX_ROUNDS, AgentLoop

        with self._lock:
            task = self._require(task_id)
            goal = (task.get("description") or task.get("title") or "").strip()
        if not goal:
            raise BoardError("INVALID_REQUEST", "任务没有可执行的描述")
        loop = AgentLoop(
            workspace=workbench.workspace,
            kb=workbench.kb,
            memory=workbench.memory,
            sessions_dir=workbench.data_dir / "sessions",
            bus=bus,
            max_rounds=int(max_rounds) if int(max_rounds) >= 1 else DEFAULT_MAX_ROUNDS,
            max_repairs=int(max_repairs) if int(max_repairs) >= 0 else DEFAULT_MAX_REPAIRS,
        )
        result = loop.run(goal)
        run = {
            "sessionId": result.session_id,
            "status": result.status,
            "steps": len(result.steps),
            "roundsUsed": result.rounds_used,
            "eventsFile": result.events_file,
            "ranAt": _now_ms(),
        }
        with self._lock:
            task = self._require(task_id)
            task["agentRuns"] = (task.get("agentRuns") or [])[-19:] + [run]
            # 执行结果进 deliverable 预览（不改变状态：跑完 ≠ 交付，交付必须显式调 deliver）。
            deliverable = dict(task.get("deliverable") or {})
            deliverable["lastRun"] = {
                "status": result.status,
                "answer": result.answer[:2000],
                "sessionId": result.session_id,
            }
            task["deliverable"] = deliverable
            self._bump(task)
            self._write(task)
            return {"task": self.view(task), "run": run, "answer": result.answer}

    # --------------------------------------------------------------- helpers
    def _require(self, task_id: str) -> dict:
        task = self._read(task_id)
        if task is None:
            raise BoardError("NOT_FOUND", f"任务 {task_id} 不存在（或文件损坏）")
        return task


def board_from_env(data_dir: Path | str | None = None) -> TaskBoard:
    """由 data_dir 构造；API 层每请求调用（目录随 MARGERITE_DATA_DIR 走）。"""
    if data_dir is None:
        from marguerite_workbench import config

        data_dir = config.data_dir()
    return TaskBoard(data_dir)
