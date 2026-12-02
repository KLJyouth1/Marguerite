"""工具与技能注册表框架（设计稿 §6）。

工具注册字段（缺字段不得注册）：名称 / 一句话用途 / 何时用 / 何时不用 /
输入输出格式 / 风险等级 / 姿态 / 允许调用者。
权限默认拒绝、按工具逐项放行；每个工具调用在执行前由代码层校验
“调用者身份 + 工具 + 参数范围”，校验失败直接拒并记日志。

技能注册：SKILL.md 渐进式披露结构（三级加载：元数据常驻 → 正文按需 →
脚本与参考再按需）+ 晋升三门槛校验函数。
与协作方舟 Skill 的调用接口：只做接口与注册，不实现方舟 Skill 本身。
方舟的 5 个 ark-* Skill 以 pack 形式经 packs.execute 调用（设计稿 §6.5）。
"""

from __future__ import annotations

from dataclasses import dataclass, field
from enum import Enum
from typing import Optional


class RiskTier(str, Enum):
    """风险等级（设计稿 §6.1）+ 四档分级（设计稿 §8.3）。"""

    READ_ONLY = "read_only"          # ① 只读与内部：无需批准
    REVERSIBLE_WRITE = "reversible"  # ② 可逆写入：监督者复核后执行
    EXTERNAL_OR_MONEY = "external"   # ③ 对外或涉钱：Noah 批（审批卡片）
    DESTRUCTIVE = "destructive"      # ④ 破坏性或改权限：Noah 批 + 二次确认


class Posture(str, Enum):
    """四种姿态（设计稿 §8.3），按动作分，不按系统分。"""

    IN_THE_LOOP = "in_the_loop"    # 每步都批
    ON_THE_LOOP = "on_the_loop"    # 人看着、可随时打断
    IN_COMMAND = "in_command"      # 人定政策，约束自动跑
    OUT_OF_THE_LOOP = "out_of_the_loop"  # 事后看日志


@dataclass(frozen=True)
class ToolRecord:
    name: str
    purpose: str  # 一句话用途
    when_to_use: str  # 何时用
    when_not_to_use: str  # 何时不用（写清比写“何时用”更重要）
    input_schema: dict
    output_schema: dict
    risk: RiskTier
    posture: Posture
    allowed_callers: tuple[str, ...] = ()  # 哪个子智能体可调；默认谁都不能调
    version: str = "1.0.0"  # 服务器 / 工具版本钉死，不自动跟最新版


@dataclass(frozen=True)
class ToolCallRequest:
    caller: str  # 调用者身份（监督者 / 某子智能体）
    tool_name: str
    arguments: dict


class ToolRegistry:
    """工具注册表：单一注册表入口，新增工具不用改监督者（设计稿 §2）。"""

    def __init__(self) -> None:
        self._tools: dict[str, ToolRecord] = {}

    def register(self, tool: ToolRecord) -> None:
        required = [tool.name, tool.purpose, tool.when_to_use,
                    tool.when_not_to_use]
        if any(not v for v in required):
            raise ValueError(f"工具缺字段，不得注册: {tool.name}")
        if not tool.input_schema or not tool.output_schema:
            raise ValueError(f"工具缺输入/输出格式，不得注册: {tool.name}")
        if tool.name in self._tools:
            raise ValueError(f"工具已存在: {tool.name}")
        self._tools[tool.name] = tool

    def get(self, name: str) -> Optional[ToolRecord]:
        return self._tools.get(name)

    def list_for(self, caller: str) -> list[ToolRecord]:
        """某调用者的 allow-list（默认什么都没有）。"""
        return [t for t in self._tools.values() if caller in t.allowed_callers]

    def check_call(self, call: ToolCallRequest) -> tuple[bool, str]:
        """执行前代码层校验：调用者身份 + 工具 + 参数范围。

        返回 (通过与否, 原因)。校验失败直接拒并记日志（由调用方记审计日志）。
        参数范围校验：本骨架只校验必填参数存在；数值范围校验由各工具
        在注册时以 input_schema 的 ``required`` / ``ranges`` 声明。
        """
        tool = self._tools.get(call.tool_name)
        if tool is None:
            return False, f"未知工具: {call.tool_name}"
        if call.caller not in tool.allowed_callers:
            return False, f"调用者 {call.caller} 无权调用 {call.tool_name}"
        required = tool.input_schema.get("required", [])
        missing = [k for k in required if k not in call.arguments]
        if missing:
            return False, f"缺必填参数: {', '.join(missing)}"
        for key, (low, high) in tool.input_schema.get("ranges", {}).items():
            value = call.arguments.get(key)
            if value is not None and not (low <= value <= high):
                return False, f"参数 {key} 超出范围 [{low}, {high}]"
        return True, "通过"

    def names(self) -> list[str]:
        return sorted(self._tools)


# -- 技能 -----------------------------------------------------------------

@dataclass
class SkillRecord:
    """技能：SKILL.md 渐进式披露结构（设计稿 §6.3）。

    目录形态：``<skill-name>/SKILL.md + scripts/ + references/ + assets/``。
    三级加载：第一级只加载元数据（name + description）；第二级按需加载
    SKILL.md 正文（500 行以内为宜）；第三级只在正文引用时读脚本与参考。
    ``description`` 是触发器：写“何时用、用于什么任务”。
    """

    name: str
    description: str  # 触发器：何时用、用于什么任务
    path: str  # 技能目录相对路径
    # 技能卡固定结构：意图 / 适用条件 / 前置条件 / 步骤 / 进展标志 /
    # 终止证据 / 失败恢复（设计稿 §6.3）。
    intent: str = ""
    applicable_when: str = ""
    not_applicable_when: str = ""  # 适用边界（晋升门槛之一）
    preconditions: str = ""
    steps: str = ""
    progress_signals: str = ""
    termination_evidence: str = ""
    failure_recovery: str = ""
    # 校验规则（晋升门槛之一）：客观标准；没有客观标准时由 Noah 复核意见作评估信号。
    verification_rule: str = ""
    success_traces: list[str] = field(default_factory=list)  # 成功证据链接
    level: str = "internal"  # internal（大管家自用）/ public（花圃分发）


class SkillRegistry:
    """技能注册表。技能库靠“合并”生长而不是无界堆积。"""

    def __init__(self) -> None:
        self._skills: dict[str, SkillRecord] = {}

    def register(self, skill: SkillRecord) -> None:
        if not skill.name or not skill.description or not skill.path:
            raise ValueError("技能缺 name/description/path，不得注册")
        if skill.name in self._skills:
            raise ValueError(f"技能已存在: {skill.name}")
        self._skills[skill.name] = skill

    def get(self, name: str) -> Optional[SkillRecord]:
        return self._skills.get(name)

    def metadata_only(self) -> list[dict[str, str]]:
        """第一级加载：只返回全部技能的元数据（name + description）。"""
        return [{"name": s.name, "description": s.description}
                for s in self._skills.values()]

    def names(self) -> list[str]:
        return sorted(self._skills)


@dataclass(frozen=True)
class PromotionCheck:
    """晋升三门槛校验结果（设计稿 §6.3，缺一不可）。"""

    has_evidence: bool  # 至少 2 次成功轨迹（证据链接保留）
    has_boundary: bool  # 写清何时不适用
    has_verification: bool  # 做完怎么验证（客观标准或 Noah 复核意见）
    reasons: tuple[str, ...] = ()

    @property
    def passed(self) -> bool:
        return self.has_evidence and self.has_boundary and self.has_verification


def check_promotion_thresholds(skill: SkillRecord) -> PromotionCheck:
    """技能晋升三门槛校验函数。晋升须 Noah 批，不自动上架。"""
    reasons: list[str] = []
    has_evidence = len(skill.success_traces) >= 2
    if not has_evidence:
        reasons.append(f"成功证据不足：{len(skill.success_traces)} 次，需 ≥2 次")
    has_boundary = bool(skill.not_applicable_when.strip())
    if not has_boundary:
        reasons.append("未写清适用边界（何时不适用）")
    has_verification = bool(skill.verification_rule.strip())
    if not has_verification:
        reasons.append("未写校验规则（做完怎么验证）")
    return PromotionCheck(has_evidence=has_evidence, has_boundary=has_boundary,
                          has_verification=has_verification,
                          reasons=tuple(reasons))


# -- 与协作方舟 Skill 的调用接口 ------------------------------------------

# 方舟的 5 个 ark-* Skill（设计稿 §6.5）。只做接口与注册，不实现方舟本身。
ARK_SKILLS = ("ark-direction", "ark-requirements", "ark-develop",
              "ark-test", "ark-accept")


class ArkSkillBridge:
    """大管家 ↔ 协作方舟 Skill 的调用接口。

    方舟管“一个项目从想法到验收的过程”，大管家管“平台 24 小时运营与监管”
    （设计稿 §6.5）。方舟 Skill 以 pack 形式经 packs.execute 调用；
    调用走同一任务单格式与审批分级（见 orchestrator.TaskSheet）。
    方舟的日志与私人项目内容不进大管家的记忆系统。
    """

    def __init__(self, skill_registry: SkillRegistry) -> None:
        self.skills = skill_registry

    def available_ark_skills(self) -> list[str]:
        return [name for name in ARK_SKILLS if self.skills.get(name) is not None]

    def build_pack_call(self, skill_name: str, *, task_sheet_id: str,
                        arguments: dict) -> dict:
        """构造一次 packs.execute 调用请求（只构造，不执行）。

        执行方是部署方的 packs.execute 运行时；本骨架不实现方舟 Skill，
        不执行、不伪造执行结果。
        """
        if skill_name not in ARK_SKILLS:
            raise ValueError(f"不是方舟 Skill: {skill_name}")
        if self.skills.get(skill_name) is None:
            raise ValueError(f"方舟 Skill 未注册: {skill_name}")
        return {
            "pack": skill_name,
            "entry": "packs.execute",
            "task_sheet_id": task_sheet_id,
            "arguments": arguments,
            "status": "not_executed",  # 骨架：只构造调用请求，不执行
        }
