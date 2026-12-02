"""集→场→镜三级剧本模型：校验、预算表、批准纪律、版本 diff、Fountain 导出。

PRD 依据（docs/prd/2026-11-17-short-drama-episode.md F1/F2/F3）：
- 单一真源落盘为 JSON（``schemaVersion`` + ``revision`` 原子写，对齐 workbench
  其余模块的工程文件约定）。PRD 原文写 YAML 真源，但 workbench 是依赖轻量层
  （verify.sh 只保证 pytest/fastapi/httpx/pydantic，不保证 PyYAML），故选 JSON
  做机器真源、Fountain 做交换格式——PRD 的可 diff/可版本化/可导出三条诉求全部
  满足，且 ``scripts/screenplay_tool.py`` 的场记标题校验规则在此逐条对齐。
- 场景标题规则复用 ``scripts/screenplay_tool.py`` 的 HEADING_RE 语义：
  INT./EXT./内景/外景 + 地点 + - 日/夜（含英文时段）。
- 镜头时长量程 1–30s（``STAGE_RANGES.durationSec``），规划默认 5–10s/镜。
- 批准纪律：批准与剧本版本绑定；任何改稿使批准失效，必须二次批准
  （``APPROVAL_NOT_GRANTED``），未批准期间媒体生成调用数必须为 0（由
  ``queue.EpisodeQueue`` 强制）。
"""

from __future__ import annotations

import re
from dataclasses import asdict, dataclass, field, replace
from typing import Any, Optional

# 与 scripts/screenplay_tool.py 的 HEADING_RE 同语义（地点与时段放宽为一般文本）。
HEADING_RE = re.compile(
    r"^\s*(INT\.|EXT\.|INT\./EXT\.|I/E\.|内景|外景|内/外景)\s*[.、:：]?\s*(.+?)\s*[-－—]\s*"
    r"(日|夜|晨|黄昏|白天|晚上|清晨|DUSK|DAWN|DAY|NIGHT)\s*$",
    re.IGNORECASE,
)

SHOT_DURATION_MIN = 1.0
SHOT_DURATION_MAX = 30.0
# PRD §1.3：一集目标 600s，验收口径 600s ± 60s。
TARGET_SEC_DEFAULT = 600.0
TARGET_TOLERANCE_SEC = 60.0
# 规划层默认每镜 5–10s → 60–120 镜；越界给 warning（不拦死，规划可自定）。
SHOT_COUNT_RANGE = (60, 120)
# 单镜 >10s 必须给上游时长告警（PRD F3 规则 3）。
LONG_SHOT_SEC = 10.0

APPROVAL_NOT_GRANTED = "APPROVAL_NOT_GRANTED"
EPISODE_SCHEMA_VERSION = 1


class ScreenplayError(Exception):
    """结构校验/批准纪律拒绝。``issues`` 逐条面向人。"""

    def __init__(self, issues: list[str]) -> None:
        self.issues = list(issues)
        super().__init__("; ".join(self.issues) if self.issues else "screenplay error")


@dataclass
class Shot:
    """一镜：规划层的最小生成单元。时长单位秒。"""

    id: str
    duration_sec: float
    summary: str = ""
    # 提示词只存编译输入要点，完整七段编译在导演台 compilePrompt 侧完成。
    prompt_notes: str = ""

    def to_dict(self) -> dict[str, Any]:
        return asdict(self)

    @classmethod
    def from_dict(cls, data: dict[str, Any]) -> "Shot":
        return cls(
            id=str(data["id"]),
            duration_sec=float(data["duration_sec"]),
            summary=str(data.get("summary", "")),
            prompt_notes=str(data.get("prompt_notes", "")),
        )


@dataclass
class Scene:
    """一场：HEADING_RE 合规的场景标题 + 顺序镜头表。"""

    id: str
    heading: str
    shots: list[Shot] = field(default_factory=list)

    @property
    def total_sec(self) -> float:
        return sum(s.duration_sec for s in self.shots)

    def to_dict(self) -> dict[str, Any]:
        return {"id": self.id, "heading": self.heading, "shots": [s.to_dict() for s in self.shots]}

    @classmethod
    def from_dict(cls, data: dict[str, Any]) -> "Scene":
        return cls(
            id=str(data["id"]),
            heading=str(data.get("heading", "")),
            shots=[Shot.from_dict(s) for s in data.get("shots", [])],
        )


@dataclass
class Episode:
    """一集：剧本单一真源的内存形态。``revision`` 随改稿递增，版本不覆盖。"""

    episode_id: str
    title: str
    target_sec: float = TARGET_SEC_DEFAULT
    scenes: list[Scene] = field(default_factory=list)
    revision: int = 1
    # 批准纪律：记录最近一次批准对应的 revision；改稿（revision 变化）即失效。
    approved_revision: Optional[int] = None
    # 集级角色设定（bible）：镜头提示词引用这里的角色键，不复述漂移。
    character_bible: dict[str, str] = field(default_factory=dict)
    # 集级全员身份参考图资产（生成并入台账后回填 sha256）。
    identity_ref: Optional[dict[str, str]] = None  # {"assetId", "sha256", ...}

    @property
    def total_sec(self) -> float:
        return sum(sc.total_sec for sc in self.scenes)

    @property
    def shot_count(self) -> int:
        return sum(len(sc.shots) for sc in self.scenes)

    @property
    def is_approved(self) -> bool:
        return self.approved_revision == self.revision

    def to_dict(self) -> dict[str, Any]:
        return {
            "schemaVersion": EPISODE_SCHEMA_VERSION,
            "episodeId": self.episode_id,
            "title": self.title,
            "targetSec": self.target_sec,
            "revision": self.revision,
            "approvedRevision": self.approved_revision,
            "characterBible": dict(self.character_bible),
            "identityRef": self.identity_ref,
            "scenes": [sc.to_dict() for sc in self.scenes],
        }

    @classmethod
    def from_dict(cls, data: dict[str, Any]) -> "Episode":
        return cls(
            episode_id=str(data["episodeId"]),
            title=str(data.get("title", "")),
            target_sec=float(data.get("targetSec", TARGET_SEC_DEFAULT)),
            revision=int(data.get("revision", 1)),
            approved_revision=data.get("approvedRevision"),
            character_bible={str(k): str(v) for k, v in (data.get("characterBible") or {}).items()},
            identity_ref=data.get("identityRef"),
            scenes=[Scene.from_dict(sc) for sc in data.get("scenes", [])],
        )


def validate_episode(ep: Episode) -> list[str]:
    """返回问题清单（空 = 通过）。只报结构问题，不改写内容。"""
    issues: list[str] = []
    if not ep.title.strip():
        issues.append("缺少 title")
    if not ep.scenes:
        issues.append("scenes 为空")
    for sc in ep.scenes:
        sid = sc.id or "#?"
        if not HEADING_RE.match(sc.heading):
            issues.append(f"{sid}: 场景标题不合规（需 INT./EXT./内景/外景 + 地点 + - 时间）：{sc.heading}")
        if not sc.shots:
            issues.append(f"{sid}: shots 为空")
        for shot in sc.shots:
            if shot.duration_sec < SHOT_DURATION_MIN or shot.duration_sec > SHOT_DURATION_MAX:
                issues.append(f"{sid}/{shot.id}: 镜头时长 {shot.duration_sec}s 超出量程 1–30s")
    total = ep.total_sec
    if abs(total - ep.target_sec) > TARGET_TOLERANCE_SEC:
        issues.append(
            f"镜头时长合计 {total:.1f}s 与目标 {ep.target_sec:.0f}s 偏差超过 ±{TARGET_TOLERANCE_SEC:.0f}s"
        )
    return issues


def planning_warnings(ep: Episode) -> list[str]:
    """非阻断告警：镜数规模与长镜拆分建议（PRD F3 规则 3）。"""
    warnings: list[str] = []
    lo, hi = SHOT_COUNT_RANGE
    if not (lo <= ep.shot_count <= hi):
        warnings.append(f"镜数 {ep.shot_count} 在默认规划区间 {lo}–{hi} 之外（可接受，需人工确认）")
    for sc in ep.scenes:
        for shot in sc.shots:
            if shot.duration_sec > LONG_SHOT_SEC:
                warnings.append(f"{sc.id}/{shot.id}: 单镜 {shot.duration_sec}s > {LONG_SHOT_SEC:.0f}s，建议拆为 ≤10s 段")
    return warnings


@dataclass
class BudgetRow:
    """预算表行：一场的镜数 × 时长 × 单镜成本估算。"""

    scene_id: str
    shot_count: int
    total_sec: float
    est_cost: float


@dataclass
class BudgetTable:
    """镜头预算表（PRD F1 规则 3）：超预算必须先经用户确认。"""

    rows: list[BudgetRow]
    total_cost: float
    budget_cap: Optional[float]
    over_budget: bool

    def to_dict(self) -> dict[str, Any]:
        return {
            "rows": [asdict(r) for r in self.rows],
            "totalCost": self.total_cost,
            "budgetCap": self.budget_cap,
            "overBudget": self.over_budget,
        }


def budget_table(ep: Episode, cost_per_shot: float, budget_cap: Optional[float] = None) -> BudgetTable:
    if cost_per_shot <= 0:
        raise ScreenplayError(["cost_per_shot 必须为正数"])
    rows = [BudgetRow(sc.id, len(sc.shots), sc.total_sec, round(len(sc.shots) * cost_per_shot, 4)) for sc in ep.scenes]
    total = round(sum(r.est_cost for r in rows), 4)
    return BudgetTable(
        rows=rows,
        total_cost=total,
        budget_cap=budget_cap,
        over_budget=budget_cap is not None and total > budget_cap,
    )


def revise(ep: Episode, new_scenes: list[Scene], new_title: Optional[str] = None) -> Episode:
    """改稿：按场整体替换并递增 revision；批准随即失效（二次批准纪律）。"""
    if not new_scenes:
        raise ScreenplayError(["改稿后 scenes 为空，拒绝整篇清空"])
    return replace(
        ep,
        title=new_title if new_title is not None else ep.title,
        scenes=list(new_scenes),
        revision=ep.revision + 1,
        approved_revision=None,
    )


def diff_summary(old: Episode, new: Episode) -> list[str]:
    """改稿 diff 摘要：按场/镜定位，供审阅界面展示，不整篇重写。"""
    lines: list[str] = []
    if old.title != new.title:
        lines.append(f"title: {old.title!r} → {new.title!r}")
    old_scenes = {sc.id: sc for sc in old.scenes}
    new_scenes = {sc.id: sc for sc in new.scenes}
    for sid in [s for s in new_scenes if s not in old_scenes]:
        lines.append(f"+ 新增场 {sid}")
    for sid, sc in old_scenes.items():
        if sid not in new_scenes:
            lines.append(f"- 删除场 {sid}")
            continue
        ns = new_scenes[sid]
        if sc.heading != ns.heading:
            lines.append(f"~ 场 {sid} 标题: {sc.heading!r} → {ns.heading!r}")
        old_shots = {s.id: s for s in sc.shots}
        new_shots = {s.id: s for s in ns.shots}
        for shid in [s for s in new_shots if s not in old_shots]:
            lines.append(f"+ 场 {sid} 新增镜 {shid}")
        for shid, so in old_shots.items():
            if shid not in new_shots:
                lines.append(f"- 场 {sid} 删除镜 {shid}")
            elif so.duration_sec != new_shots[shid].duration_sec:
                lines.append(
                    f"~ 场 {sid} 镜 {shid} 时长: {so.duration_sec}s → {new_shots[shid].duration_sec}s"
                )
    return lines


def export_fountain(ep: Episode) -> str:
    """Fountain 交换格式（编剧软件通用纯文本）。镜头以 ``[SHOT id 5s]`` 行内标注。"""
    out: list[str] = [f"Title: {ep.title}", "", f"Credit: written by", "", "Marguerite 短剧生产线", "", "===",
                      ""]
    for sc in ep.scenes:
        out.append(sc.heading.upper())
        out.append("")
        for shot in sc.shots:
            note = shot.summary or shot.prompt_notes or ""
            text = f"[SHOT {shot.id} {shot.duration_sec:g}s]"
            if note:
                text += f" {note}"
            out.append(text)
            out.append("")
    return "\n".join(out)
