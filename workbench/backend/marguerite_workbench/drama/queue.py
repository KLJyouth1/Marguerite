"""批量生成队列：三级失败分支、断点续跑、配额护栏、批准与双参考锚定、证据纪律。

PRD 依据（docs/prd/2026-11-17-short-drama-episode.md F2/F4/F7 + §5 埋点）：
- 提交任何镜头生成前必须：① 剧本已批准（改稿后须二次批准）；② 集级身份参考
  与该镜构图参考**同时**入参（AC-04：request 字段可查证）；③ 配额护栏放行。
- 成功必须带**外部副作用证据**：产物文件存在 + sha256 回填一致；回读任务状态
  不算成功（``NO_EVIDENCE`` 拒绝标记成功）。
- 失败三级分支：换提示词结构重试（默认 2 次，非原样重试）→ 降级路径
  （首帧图 + 动态分镜，``mode="kenburns"``）→ 人工接管队列（不阻塞其余镜头）。
- 断点续跑：队列状态 JSON 落盘；恢复时已成功（有证据）镜头绝不重跑，
  ``resume_summary`` 给出 done/skipped/remaining 对账。
- 配额护栏：已知配额按预算上限自动暂停（``quota_guard_triggered`` 事件）；
  配额未知走用户设定的保守镜数上限，如实标注「配额未知」，不编造余量。
- 全部埋点事件按 PRD §5 事件名写 JSONL（drama_*.jsonl）。
"""

from __future__ import annotations

import hashlib
import json
import os
import tempfile
import time
from dataclasses import asdict, dataclass, field
from pathlib import Path
from typing import Any, Optional

from .screenplay import APPROVAL_NOT_GRANTED, Episode, Shot

# 状态集：pending → running → succeeded / degraded / manual / blocked
SHOT_STATUSES = ("pending", "running", "succeeded", "degraded", "manual", "blocked")
DEFAULT_MAX_RETRIES = 2
QUEUE_SCHEMA_VERSION = 1


class DramaError(Exception):
    """业务拒绝。``code`` 面向 UI 定位，``message`` 直接可显示。"""

    def __init__(self, code: str, message: str) -> None:
        self.code = code
        super().__init__(message)


def _now_ms() -> int:
    return int(time.time() * 1000)


def _sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as fh:
        for chunk in iter(lambda: fh.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def _atomic_write_json(path: Path, payload: dict[str, Any]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    fd, tmp = tempfile.mkstemp(dir=str(path.parent), suffix=".tmp")
    try:
        with os.fdopen(fd, "w", encoding="utf-8") as fh:
            json.dump(payload, fh, ensure_ascii=False, indent=2)
        os.replace(tmp, path)
    finally:
        if os.path.exists(tmp):
            os.remove(tmp)


@dataclass
class ShotJobState:
    """一镜在队列中的持久化状态。"""

    shot_id: str
    scene_id: str
    status: str = "pending"
    attempts: int = 0
    # 三级分支中的当前位置：retry → degrade → manual
    branch: str = "retry"
    prompt_variant: int = 0
    mode: str = "video"  # video | kenburns（动态分镜降级）
    # 成功证据：产物路径 + sha256 + 可选 ffprobe 时长实测。
    evidence: Optional[dict[str, Any]] = None
    error_code: str = ""
    updated_ms: int = 0

    @property
    def done(self) -> bool:
        return self.status in ("succeeded", "degraded")

    def to_dict(self) -> dict[str, Any]:
        return asdict(self)

    @classmethod
    def from_dict(cls, data: dict[str, Any]) -> "ShotJobState":
        return cls(
            shot_id=str(data["shot_id"]),
            scene_id=str(data.get("scene_id", "")),
            status=str(data.get("status", "pending")),
            attempts=int(data.get("attempts", 0)),
            branch=str(data.get("branch", "retry")),
            prompt_variant=int(data.get("prompt_variant", 0)),
            mode=str(data.get("mode", "video")),
            evidence=data.get("evidence"),
            error_code=str(data.get("error_code", "")),
            updated_ms=int(data.get("updated_ms", 0)),
        )


@dataclass
class QuotaGuard:
    """配额护栏（PRD F7）。``quota_known=False`` 时走保守镜数上限。"""

    budget_cap: float
    cost_per_shot: float
    used_cost: float = 0.0
    quota_known: bool = False
    conservative_shot_limit: int = 0  # 配额未知时的用户设定上限；0 = 未设定则不限制
    events: list[dict[str, Any]] = field(default_factory=list)

    def estimate_total(self, shot_count: int) -> float:
        return round(shot_count * self.cost_per_shot, 4)

    def may_submit(self, shot_count_after: int) -> tuple[bool, str]:
        """提交前预估。返回 (放行, 原因)。触发即记事件，由调用方落盘。"""
        projected = round(self.used_cost + self.cost_per_shot, 4)
        if self.quota_known:
            if projected > self.budget_cap + 1e-9:
                self.events.append(
                    {
                        "event": "drama_quota_guard_triggered",
                        "ts_ms": _now_ms(),
                        "usedCost": self.used_cost,
                        "cap": self.budget_cap,
                    }
                )
                return False, f"预估消耗 {projected} 超预算上限 {self.budget_cap}，队列自动暂停"
            return True, ""
        # 配额未知：保守镜数上限；未设定上限时如实放行并提示未知（不编造余量）。
        if self.conservative_shot_limit and shot_count_after > self.conservative_shot_limit:
            self.events.append(
                {
                    "event": "drama_quota_guard_triggered",
                    "ts_ms": _now_ms(),
                    "quotaKnown": False,
                    "conservativeLimit": self.conservative_shot_limit,
                }
            )
            return False, "配额未知：已达保守镜数上限，队列自动暂停"
        return True, "配额未知：按保守镜数上限执行，不显示余量"


# 提示词换结构重试：变体按索引改写组织方式，而非原样重发（PRD F4 规则 2）。
PROMPT_VARIANTS = (
    "wide establishing first, subject action second",
    "close-up on subject, background motion implied",
    "camera push-in, single continuous gesture",
)


def variant_prompt(base_prompt: str, variant_index: int) -> str:
    if variant_index <= 0:
        return base_prompt
    v = PROMPT_VARIANTS[(variant_index - 1) % len(PROMPT_VARIANTS)]
    return f"{base_prompt} [structure:{v}]"


class EpisodeQueue:
    """整集镜头批量队列。一次实例持有一个落盘目录；状态 JSON 原子写。"""

    def __init__(self, data_dir: Path | str, episode: Episode, cost_per_shot: float) -> None:
        self.dir = Path(data_dir)
        self.dir.mkdir(parents=True, exist_ok=True)
        self.episode = episode
        self.cost_per_shot = float(cost_per_shot)
        self.state_path = self.dir / f"queue-{episode.episode_id}.json"
        self.events_path = self.dir / f"drama_{episode.episode_id}.jsonl"
        self.quota = QuotaGuard(budget_cap=0.0, cost_per_shot=self.cost_per_shot)
        self._jobs: dict[str, ShotJobState] = {}
        self._load_or_init()

    # ------------------------------------------------------------------ 持久化
    def _load_or_init(self) -> None:
        planned = [(sc.id, s.id) for sc in self.episode.scenes for s in sc.shots]
        if self.state_path.exists():
            data = json.loads(self.state_path.read_text(encoding="utf-8"))
            self.quota = QuotaGuard(
                budget_cap=float(data.get("budgetCap", 0.0)),
                cost_per_shot=float(data.get("costPerShot", self.cost_per_shot)),
                used_cost=float(data.get("usedCost", 0.0)),
                quota_known=bool(data.get("quotaKnown", False)),
                conservative_shot_limit=int(data.get("conservativeShotLimit", 0)),
            )
            self._jobs = {
                j["shot_id"]: ShotJobState.from_dict(j) for j in data.get("jobs", [])
            }
            for scene_id, shot_id in planned:
                if shot_id not in self._jobs:
                    self._jobs[shot_id] = ShotJobState(shot_id=shot_id, scene_id=scene_id)
            return
        self._jobs = {sid: ShotJobState(shot_id=sid, scene_id=scid) for scid, sid in planned}
        self._save()

    def _save(self) -> None:
        _atomic_write_json(
            self.state_path,
            {
                "schemaVersion": QUEUE_SCHEMA_VERSION,
                "episodeId": self.episode.episode_id,
                "budgetCap": self.quota.budget_cap,
                "costPerShot": self.quota.cost_per_shot,
                "usedCost": self.quota.used_cost,
                "quotaKnown": self.quota.quota_known,
                "conservativeShotLimit": self.quota.conservative_shot_limit,
                "jobs": [j.to_dict() for j in self._jobs.values()],
            },
        )

    def _emit(self, event: str, **attrs: Any) -> None:
        line = json.dumps({"event": event, "ts_ms": _now_ms(), **attrs}, ensure_ascii=False)
        with self.events_path.open("a", encoding="utf-8") as fh:
            fh.write(line + "\n")

    # ------------------------------------------------------------------ 护栏配置
    def set_quota(self, budget_cap: float, *, quota_known: bool = True,
                  conservative_shot_limit: int = 0) -> None:
        self.quota.budget_cap = float(budget_cap)
        self.quota.quota_known = bool(quota_known)
        self.quota.conservative_shot_limit = int(conservative_shot_limit)
        self._save()

    # ------------------------------------------------------------------ 提交
    def submit_shot(
        self,
        shot_id: str,
        *,
        base_prompt: str,
        identity_ref: Optional[dict[str, str]],
        composition_ref: Optional[dict[str, str]],
    ) -> dict[str, Any]:
        """提交一镜生成。返回带双参考锚定的 request（可查证），失败抛 DramaError。"""
        job = self._jobs.get(shot_id)
        if job is None:
            raise DramaError("UNKNOWN_SHOT", f"镜头 {shot_id} 不在本集剧本中")
        if job.status in ("succeeded", "degraded"):
            raise DramaError("ALREADY_DONE", f"镜头 {shot_id} 已完成，断点续跑不重跑")
        # 批准纪律（AC-03）：未批准/改稿未二次批准 → 拒绝，媒体调用数为 0。
        if not self.episode.is_approved:
            raise DramaError(
                APPROVAL_NOT_GRANTED,
                "媒体生成需要显式批准：剧本已改稿或尚未批准，请先审阅并批准",
            )
        # 双参考锚定（AC-04）：身份参考 + 构图参考缺一不可，不用无参考提示词偷跑。
        if not (identity_ref and identity_ref.get("sha256")):
            raise DramaError("MISSING_IDENTITY_REF", f"镜头 {shot_id} 缺集级身份参考，已阻塞")
        if not (composition_ref and composition_ref.get("sha256")):
            raise DramaError("MISSING_COMPOSITION_REF", f"镜头 {shot_id} 缺构图参考，已阻塞")
        # 配额护栏（AC-07）：预估累计消耗达上限自动暂停。
        allowed, reason = self.quota.may_submit(sum(1 for j in self._jobs.values() if j.status == "running") + 1)
        if not allowed:
            for ev in self.quota.events:
                self._emit(ev["event"], **{k: v for k, v in ev.items() if k not in ("event", "ts_ms")})
            self.quota.events.clear()
            self._save()
            raise DramaError("QUOTA_GUARD", reason)
        if reason and self.quota.events:
            for ev in self.quota.events:
                self._emit(ev["event"], **{k: v for k, v in ev.items() if k not in ("event", "ts_ms")})
            self.quota.events.clear()

        request = {
            "shotId": shot_id,
            "episodeId": self.episode.episode_id,
            "prompt": variant_prompt(base_prompt, job.prompt_variant),
            "identityRef": dict(identity_ref),
            "compositionRef": dict(composition_ref),
            "mode": job.mode,
            "attempt": job.attempts + 1,
        }
        job.status = "running"
        job.attempts += 1
        job.updated_ms = _now_ms()
        self._emit(
            "drama_job_submitted",
            shotId=shot_id,
            attempt=request["attempt"],
            identityRefSha=identity_ref["sha256"],
            compositionRefSha=composition_ref["sha256"],
        )
        self._save()
        return request

    # ------------------------------------------------------------------ 结果回填
    def report_success(self, shot_id: str, artifact_path: Path | str,
                       expected_sha256: str, *, degraded: bool = False,
                       duration_sec: Optional[float] = None) -> ShotJobState:
        """只有外部副作用证据（文件存在 + sha256 一致）才允许标记成功。"""
        job = self._jobs.get(shot_id)
        if job is None:
            raise DramaError("UNKNOWN_SHOT", f"镜头 {shot_id} 不在本集剧本中")
        path = Path(artifact_path)
        if not path.is_file() or path.stat().st_size == 0:
            raise DramaError("NO_EVIDENCE", f"镜头 {shot_id} 无产物文件（{path}），回读状态不算成功")
        actual = _sha256_file(path)
        if expected_sha256 and actual != expected_sha256:
            raise DramaError("EVIDENCE_MISMATCH", f"镜头 {shot_id} 产物 sha256 与台账不一致")
        job.status = "degraded" if degraded else "succeeded"
        job.evidence = {
            "path": str(path),
            "sha256": actual,
            **({"durationSec": duration_sec} if duration_sec is not None else {}),
        }
        job.updated_ms = _now_ms()
        self.quota.used_cost = round(self.quota.used_cost + self.cost_per_shot, 4)
        self._emit(
            "drama_job_succeeded",
            shotId=shot_id,
            sha256=actual,
            degraded=degraded,
            usedCost=self.quota.used_cost,
        )
        self._save()
        return job

    def report_failure(self, shot_id: str, error_code: str) -> ShotJobState:
        """三级失败分支：重试（换结构）→ 降级（动态分镜）→ 人工接管。"""
        job = self._jobs.get(shot_id)
        if job is None:
            raise DramaError("UNKNOWN_SHOT", f"镜头 {shot_id} 不在本集剧本中")
        job.error_code = error_code
        job.updated_ms = _now_ms()
        self._emit("drama_job_failed", shotId=shot_id, attempts=job.attempts, errorCode=error_code)
        if job.branch == "retry":
            if job.attempts <= DEFAULT_MAX_RETRIES:
                job.prompt_variant = job.attempts  # 下一次提交换结构
                job.status = "pending"
            else:
                job.branch = "degrade"
                job.mode = "kenburns"  # 首帧图 + 动态分镜
                job.status = "pending"
                job.prompt_variant = 0
        elif job.branch == "degrade":
            if job.attempts <= DEFAULT_MAX_RETRIES + 1:
                job.status = "pending"
            else:
                job.branch = "manual"
                job.status = "manual"
        else:
            job.status = "manual"
        self._save()
        return job

    # ------------------------------------------------------------------ 断点续跑
    def resume(self) -> dict[str, Any]:
        """重启恢复：已成功镜头绝不重跑（AC-06），返回恢复摘要。"""
        done_before = sum(1 for j in self._jobs.values() if j.status in ("succeeded", "degraded"))
        manual = sum(1 for j in self._jobs.values() if j.status == "manual")
        running_reset = 0
        for job in self._jobs.values():
            if job.status == "running":  # 中断时挂起的任务回到 pending，产物证据仍有效
                job.status = "pending"
                job.updated_ms = _now_ms()
                running_reset += 1
        remaining = sum(1 for j in self._jobs.values() if j.status == "pending")
        if running_reset:
            self._save()
        summary = {
            "doneBefore": done_before,
            "skippedRerun": done_before,
            "manualQueue": manual,
            "resubmitted": running_reset,
            "remaining": remaining,
        }
        self._emit("drama_resume", **summary)
        return summary

    def pending_shot_ids(self) -> list[str]:
        return [j.shot_id for j in self._jobs.values() if j.status == "pending"]

    def manual_shot_ids(self) -> list[str]:
        return [j.shot_id for j in self._jobs.values() if j.status == "manual"]

    def job(self, shot_id: str) -> ShotJobState:
        job = self._jobs.get(shot_id)
        if job is None:
            raise DramaError("UNKNOWN_SHOT", f"镜头 {shot_id} 不在本集剧本中")
        return job
