"""九个子智能体逐个上线（落地稿阶段 4、设计稿 §3）。

上线顺序（落地稿 §5.2，不可颠倒）：
- 第 1 批：日常运营、数媒运营（Noah 点名的第一件实事；与阶段 3 抖音三段式衔接）
- 第 2 批：舆情监督、风险控制（监测与分级是管控闭环的执行件；第 1 批的
  对外动作需要舆情与风控的复核兜底）
- 第 3 批：生态维护、用户管理（花圃审核与用户管理是生态飞轮的执行件；
  依赖第 2 批的分级能力）
- 第 4 批：财务核算、平台运维、安全守护（财务核算依赖财务系统 4 阶段的
  进展；平台运维与安全守护是兜底能力，最后上线不影响前三批的日常运营）

每批通用验收（落地稿 §5.3）：
- 工具 allow-list 已定（默认什么都没有，按工具逐项放行），注册表可查；
- 任务单模板已定（四要素齐全）；
- 影子跑：先以影子模式跑（只记日志、不处罚、不执行写操作），确认无误再启用；
- kill-switch 演练通过（该子智能体的停用开关演练一次）；
- 失败隔离：该子智能体失败时不拖垮全局，缺失项标“未完成”并升级；
- 名册页可用（状态、成本、失败日志、提示词 / 规则版本、工具 allow-list、
  kill-switch 状态）；
- 高风险动作已挂审批卡片（发钱、封号、公开上架、对外发布、改分成比例五类）；
- 阶段复盘已写（复盘结论已分流）。

本模块只做上线编排（注册工具、建任务单、影子跑、kill-switch、失败隔离、
名册），不实现子智能体的领域执行逻辑、不发真实模型调用。
高风险动作的审批挂接复用 orchestrator 的任务单与 review 的复盘框架；
审批卡片本身由指挥台（阶段 2）承接，本模块只校验“高风险动作不得绕过审批”。
"""

from __future__ import annotations

from dataclasses import dataclass, field
from datetime import datetime, timezone
from enum import Enum
from typing import Optional

from . import agents as agents_mod
from .audit import AuditLog
from .douyin import assert_no_forbidden_tools
from .orchestrator import Supervisor, TaskSheet
from .tools import Posture, RiskTier, ToolRecord, ToolRegistry

# -- 上线批次（落地稿 §5.2） ------------------------------------------------

BATCHES: dict[int, dict] = {
    1: {"agents": ("agent-daily-ops", "agent-media-ops"),
        "reason": "Noah 点名的第一件实事（抖音发布与运维、日常运营）；"
                  "与阶段 3 的抖音三段式直接衔接"},
    2: {"agents": ("agent-opinion", "agent-risk"),
        "reason": "监测与分级是管控闭环的执行件；第 1 批的对外动作需要"
                  "舆情与风控的复核兜底"},
    3: {"agents": ("agent-eco", "agent-user"),
        "reason": "花圃审核与用户管理是生态飞轮的执行件；依赖第 2 批的分级能力"},
    4: {"agents": ("agent-finance", "agent-platform", "agent-security"),
        "reason": "财务核算依赖财务系统 4 阶段的进展；平台运维与安全守护是"
                  "兜底能力，最后上线不影响前三批的日常运营"},
}

# 五类高风险动作（设计稿 §8.3）：一律走审批卡片，绝不静默执行。
HIGH_RISK_ACTIONS = ("发钱", "封号", "公开上架", "对外发布", "改分成比例")


def batch_agents(batch_no: int) -> tuple[str, ...]:
    """返回某批的子智能体 id；批次号非法即抛错。"""
    batch = BATCHES.get(batch_no)
    if batch is None:
        raise ValueError(f"未知批次：{batch_no}（只允许 1–4）")
    return batch["agents"]


def batch_of(agent_id: str) -> Optional[int]:
    """某子智能体属于哪一批；未知 id 返回 None。"""
    for number, batch in BATCHES.items():
        if agent_id in batch["agents"]:
            return number
    return None


# -- 工具 allow-list：每工具逐项放行（设计稿 §3、§6.1） ----------------------
# 字段：用途 / 何时用 / 何时不用 / 风险 / 姿态。输入输出 schema 以各工具
# 在注册时声明的必填参数为准；只读工具默认无必填参数。

_TOOL_SPECS: dict[str, dict] = {
    # 第 1 批：日常运营
    "content-library-read": {
        "purpose": "读内容库（已批准素材 + 文案 + 模板）",
        "when_to_use": "排期与发布准备时读已批准内容",
        "when_not_to_use": "未批准内容不得读入待发队列",
        "risk": RiskTier.READ_ONLY, "posture": Posture.IN_COMMAND},
    "schedule-read-write-reversible": {
        "purpose": "读写排期表（可逆写，滚动 2 周）",
        "when_to_use": "排期与改期时",
        "when_not_to_use": "高风险内容排期、不可逆改动时",
        "risk": RiskTier.REVERSIBLE_WRITE, "posture": Posture.ON_THE_LOOP},
    "analytics-read": {
        "purpose": "读作品数据（播放 / 点赞 / 评论 / 分享）",
        "when_to_use": "数据回收与复盘时",
        "when_not_to_use": "读他人账号数据时",
        "risk": RiskTier.READ_ONLY, "posture": Posture.OUT_OF_THE_LOOP},
    "review-feed-read": {
        "purpose": "读应用商店评论 feed",
        "when_to_use": "新评论到达、聚合打标签时",
        "when_not_to_use": "直接公开回复时",
        "risk": RiskTier.READ_ONLY, "posture": Posture.IN_COMMAND},
    "reply-draft-write": {
        "purpose": "写评论回复草稿（进人工审阅队列，不直发）",
        "when_to_use": "起草回复草稿时",
        "when_not_to_use": "直接发送公开回复时",
        "risk": RiskTier.REVERSIBLE_WRITE, "posture": Posture.ON_THE_LOOP},
    # 第 1 批：数媒运营
    "local-spec-check": {
        "purpose": "发布前本地规格校验（4GB / 15 分钟 / 格式 / 水印自查）",
        "when_to_use": "发布准备包完成时",
        "when_not_to_use": "代替平台审核判定时",
        "risk": RiskTier.READ_ONLY, "posture": Posture.IN_COMMAND},
    "share-handoff": {
        "purpose": "经官方分享 SDK / H5 把内容递到抖音 App（只递交、不发布）",
        "when_to_use": "Noah 点审批卡片确认后递交时",
        "when_not_to_use": "无审批卡片、无 OAuth 授权、或想代替 Noah 点发布时",
        "risk": RiskTier.EXTERNAL_OR_MONEY, "posture": Posture.IN_THE_LOOP},
    "video-data-read": {
        "purpose": "经官方视频数据接口读自家账号数据（只读）",
        "when_to_use": "发布后 20–30 小时与第 7 天回收时",
        "when_not_to_use": "读他人账号数据、做平台统计分析时",
        "risk": RiskTier.READ_ONLY, "posture": Posture.OUT_OF_THE_LOOP},
    "publish-state-write": {
        "purpose": "写作品六态流转（留痕）",
        "when_to_use": "状态合法流转时",
        "when_not_to_use": "把“已递交”写成“已发布”时",
        "risk": RiskTier.REVERSIBLE_WRITE, "posture": Posture.ON_THE_LOOP},
    # 第 2 批：舆情监督
    "keyword-search-read": {
        "purpose": "按固定关键词清单搜索提及（只读）",
        "when_to_use": "监测扫读时",
        "when_not_to_use": "监测清单外扩词、回应竞品时",
        "risk": RiskTier.READ_ONLY, "posture": Posture.IN_COMMAND},
    "google-alerts-read": {
        "purpose": "读 Google Alerts 免费兜底",
        "when_to_use": "监测扫读时",
        "when_not_to_use": "作为舆情主数据源时",
        "risk": RiskTier.READ_ONLY, "posture": Posture.IN_COMMAND},
    "onsite-sentiment-read": {
        "purpose": "读站内舆情看板（AI 初筛 + 阈值告警）",
        "when_to_use": "监测扫读时",
        "when_not_to_use": "直接定性、直接回应时",
        "risk": RiskTier.READ_ONLY, "posture": Posture.IN_COMMAND},
    "sentiment-triage": {
        "purpose": "情感三档初标 + 分流（自动感谢 / 起草待审 / 立即人工）",
        "when_to_use": "提及初标与分流时",
        "when_not_to_use": "定性、公开回应、删帖时",
        "risk": RiskTier.READ_ONLY, "posture": Posture.IN_COMMAND},
    # 第 2 批：风险控制
    "signal-read": {
        "purpose": "读速率与行为信号（只读）",
        "when_to_use": "异常监测时",
        "when_not_to_use": "直接处置时",
        "risk": RiskTier.READ_ONLY, "posture": Posture.IN_COMMAND},
    "report-classify-dedupe": {
        "purpose": "举报分类与去重",
        "when_to_use": "举报到达时",
        "when_not_to_use": "直接处置被举报对象时",
        "risk": RiskTier.READ_ONLY, "posture": Posture.IN_COMMAND},
    "rate-limit-execute-g2-below": {
        "purpose": "执行 G2 及以下速率规则（限速、冻结计分、异常标记）",
        "when_to_use": "速率阈值命中且定档 ≤G2 时",
        "when_not_to_use": "G3 以上处置、封禁、扣积分时",
        "risk": RiskTier.REVERSIBLE_WRITE, "posture": Posture.ON_THE_LOOP},
    # 第 3 批：生态维护
    "l1-scan-execute": {
        "purpose": "执行 L1 自动扫描（manifest 校验、测试必过、权限清单、密钥扫描）",
        "when_to_use": "花圃新提交 / 更新到达时",
        "when_not_to_use": "代替 L2 人工审核、直接上架时",
        "risk": RiskTier.REVERSIBLE_WRITE, "posture": Posture.IN_COMMAND},
    "trust-score-compute": {
        "purpose": "计算信任分（0–100，计分维度公示、精确算法不公示）",
        "when_to_use": "评价维护与每月校准时",
        "when_not_to_use": "公示精确算法、仅凭分数下架时",
        "risk": RiskTier.READ_ONLY, "posture": Posture.OUT_OF_THE_LOOP},
    "review-read": {
        "purpose": "读评价与评分",
        "when_to_use": "评价维护时",
        "when_not_to_use": "作者自评计分时",
        "risk": RiskTier.READ_ONLY, "posture": Posture.IN_COMMAND},
    "remix-chain-read": {
        "purpose": "读复用链与来源声明",
        "when_to_use": "复用链核对时",
        "when_not_to_use": "改写来源声明时",
        "risk": RiskTier.READ_ONLY, "posture": Posture.IN_COMMAND},
    # 第 3 批：用户管理
    "user-read": {
        "purpose": "读用户列表与详情（敏感字段脱敏后读）",
        "when_to_use": "用户详情摘要与反馈闭环时",
        "when_not_to_use": "读用户完整个人数据、改角色时",
        "risk": RiskTier.READ_ONLY, "posture": Posture.IN_COMMAND},
    "penalty-record-read": {
        "purpose": "读处罚记录",
        "when_to_use": "处罚记录展示与到期清零核对时",
        "when_not_to_use": "执行处罚时",
        "risk": RiskTier.READ_ONLY, "posture": Posture.IN_COMMAND},
    "feedback-read": {
        "purpose": "读用户反馈",
        "when_to_use": "反馈分类、去重、定优先级时",
        "when_not_to_use": "直接公开回复反馈时",
        "risk": RiskTier.READ_ONLY, "posture": Posture.IN_COMMAND},
    "authorization-list-read": {
        "purpose": "读授权清单（分服务、分权限、可撤销、范围明确）",
        "when_to_use": "授权管理核对时",
        "when_not_to_use": "凭空调用未授权服务时",
        "risk": RiskTier.READ_ONLY, "posture": Posture.IN_COMMAND},
    # 第 4 批：财务核算
    "reconcile-read": {
        "purpose": "只读对账（每日 09:00 三方勾稽）",
        "when_to_use": "每日对账时",
        "when_not_to_use": "执行退款、执行结算、冻结结算时",
        "risk": RiskTier.READ_ONLY, "posture": Posture.IN_COMMAND},
    "ledger-read": {
        "purpose": "只读账本（现金复式、积分单式流水）",
        "when_to_use": "收入确认与分成核对时",
        "when_not_to_use": "改账本、记账时",
        "risk": RiskTier.READ_ONLY, "posture": Posture.IN_COMMAND},
    "usage-read": {
        "purpose": "读 relay usage 回读（token 用量）",
        "when_to_use": "成本熔断监测时",
        "when_not_to_use": "定熔断阈值、改换算率时",
        "risk": RiskTier.READ_ONLY, "posture": Posture.OUT_OF_THE_LOOP},
    "circuit-breaker-read": {
        "purpose": "读成本熔断状态（70% / 85% / 100%）",
        "when_to_use": "熔断监测时",
        "when_not_to_use": "执行熔断降级（降级执行另走审批）时",
        "risk": RiskTier.READ_ONLY, "posture": Posture.IN_COMMAND},
    # 第 4 批：平台运维
    "backup-execute-append-only": {
        "purpose": "执行备份（只追加，不删旧备份）",
        "when_to_use": "备份任务时",
        "when_not_to_use": "删除备份、改生产配置时",
        "risk": RiskTier.REVERSIBLE_WRITE, "posture": Posture.ON_THE_LOOP},
    "deploy-execute-after-approval": {
        "purpose": "执行部署（须 Noah 批后执行，六步留痕）",
        "when_to_use": "Noah 批准部署后",
        "when_not_to_use": "未经批准部署、带病上线时",
        "risk": RiskTier.DESTRUCTIVE, "posture": Posture.IN_THE_LOOP},
    "status-read": {
        "purpose": "读服务状态（官网 / relay / 登录）",
        "when_to_use": "运行状态监测时",
        "when_not_to_use": "改生产配置时",
        "risk": RiskTier.READ_ONLY, "posture": Posture.IN_COMMAND},
    "alert-read": {
        "purpose": "读告警（page / ticket / info 三档）",
        "when_to_use": "值班与升级时",
        "when_not_to_use": "静默告警时",
        "risk": RiskTier.READ_ONLY, "posture": Posture.IN_COMMAND},
    # 第 4 批：安全守护
    "log-read": {
        "purpose": "读各处日志（集中、可搜索）",
        "when_to_use": "检测与溯源时",
        "when_not_to_use": "把日志原文含 PII 的内容外发时",
        "risk": RiskTier.READ_ONLY, "posture": Posture.IN_COMMAND},
    "alert-write-to-console": {
        "purpose": "把告警写进指挥台告警队列（带 runbook、负责人、自动恢复条件）",
        "when_to_use": "检测规则命中时",
        "when_not_to_use": "自动封禁 / 隔离（主动响应默认关）时",
        "risk": RiskTier.REVERSIBLE_WRITE, "posture": Posture.IN_COMMAND},
    "key-ledger-read-write-no-plaintext": {
        "purpose": "读写密钥台账（不含密钥明文，只存引用）",
        "when_to_use": "密钥轮换建台账与走四步时",
        "when_not_to_use": "读写密钥明文、吊销密钥（须 Noah 批）时",
        "risk": RiskTier.REVERSIBLE_WRITE, "posture": Posture.ON_THE_LOOP},
    "audit-log-append": {
        "purpose": "追加审计日志（只 INSERT，无 UPDATE/DELETE）",
        "when_to_use": "每次动作留痕时",
        "when_not_to_use": "修改或删除已有审计记录时",
        "risk": RiskTier.REVERSIBLE_WRITE, "posture": Posture.IN_COMMAND},
    # 第 4 批：安全守护（strix 渗透测试）
    # 2026-11-30 闭环审计补：agent-security 早已把 "strix-pentest" 列进
    # tools（agents.py），但本表一直缺这一项，register_all_tools 在
    # 此处抛 ValueError，自检脚本跑不到头——“68/68”无出处就是这么来
    # 的。规格只放行“构造命令 + 范围守卫”，执行本身只由 tools_strix.py
    # 的 CLI 包装做，且须 Noah 另行批准后由监督者手动跑（见该模块头）。
    "strix-pentest": {
        "purpose": "渗透测试扫描（strix CLI 包装，只构造命令、不直接执行；只扫 Noah 拥有或获授权的目标）",
        "when_to_use": "Noah 批准后对自有 / 已授权目标做渗透测试时",
        "when_not_to_use": "未授权目标、他人系统、未配置 LLM key 或未批 runbook 时；代替人工复核下安全结论时",
        "risk": RiskTier.EXTERNAL_OR_MONEY, "posture": Posture.IN_THE_LOOP},
}


def register_batch_tools(registry: ToolRegistry, batch_no: int) -> list[str]:
    """把某批子智能体的工具逐项注册进工具注册表（allow-list）。

    每工具的 allowed_callers 只含其所属子智能体；默认谁都不能调。
    已注册过的工具跳过不重复注册（幂等）；注册前先过抖音禁止清单，
    命中禁止工具即拒（video.create 等绝不进注册表）。
    返回本次新注册的工具名列表。
    """
    agent_ids = batch_agents(batch_no)
    names: list[str] = []
    for agent_id in agent_ids:
        definition = agents_mod.get_agent(agent_id)
        assert definition is not None
        for tool_name in definition.tools:
            if registry.get(tool_name) is not None:
                continue
            spec = _TOOL_SPECS.get(tool_name)
            if spec is None:
                raise ValueError(f"工具无放行规格，不得注册：{tool_name}")
            record = ToolRecord(
                name=tool_name, purpose=spec["purpose"],
                when_to_use=spec["when_to_use"],
                when_not_to_use=spec["when_not_to_use"],
                input_schema={"required": [], "ranges": {}},
                output_schema={"type": "object"},
                risk=spec["risk"], posture=spec["posture"],
                allowed_callers=(agent_id,))
            registry.register(record)
            names.append(tool_name)
    assert_no_forbidden_tools(registry.names())
    return names


def register_all_tools(registry: ToolRegistry) -> list[str]:
    """四批工具全部注册（供自检与一次性核对用；上线仍按批走影子跑）。"""
    names: list[str] = []
    for batch_no in sorted(BATCHES):
        names.extend(register_batch_tools(registry, batch_no))
    return names


# -- 任务单模板（四要素齐全，落地稿 §5.3） ----------------------------------

def build_agent_task_sheet(supervisor: Supervisor, agent_id: str, *,
                           goal: str, output_format: str,
                           boundary: str) -> TaskSheet:
    """为某子智能体建任务单模板：四要素齐全，工具与来源取自该智能体的
    allow-list（可用）+ 明确排除项（不得碰），缺要素不得派发。"""
    definition = agents_mod.get_agent(agent_id)
    if definition is None:
        raise ValueError(f"未知子智能体：{agent_id}")
    tools_and_sources = (
        f"可用工具：{', '.join(definition.tools)}；"
        f"不得碰：{', '.join(definition.tools_excluded)}；"
        f"输入：{definition.inputs}")
    return supervisor.create_task_sheet(
        goal=goal, output_format=output_format,
        tools_and_sources=tools_and_sources, boundary=boundary,
        assignee=agent_id)


# -- 运行时状态：影子跑 / kill-switch / 失败隔离 / 名册 ----------------------

class AgentStatus(str, Enum):
    DISABLED = "disabled"      # 默认关
    SHADOW = "shadow"          # 影子跑：只记日志、不处罚、不执行写操作
    RUNNING = "running"        # 已启用
    PAUSED = "paused"          # 暂停：停新动作、在跑的做完
    TAKEOVER = "takeover"      # 接管：人直接接手，智能体只读
    FAILED = "failed"          # 失败：缺失项标“未完成”并升级


@dataclass
class AgentRuntime:
    """单个子智能体的运行时状态（名册页动态字段的来源）。"""

    agent_id: str
    status: AgentStatus = AgentStatus.DISABLED
    kill_switch_verified: bool = False
    kill_switch_drills: list[str] = field(default_factory=list)
    shadow_since: Optional[str] = None
    shadow_log: list[str] = field(default_factory=list)
    tasks_completed: int = 0
    failure_log: list[str] = field(default_factory=list)
    prompt_version: str = "1.0.0"


class SubagentRuntime:
    """九个子智能体的运行时总管：影子跑、kill-switch、失败隔离、名册。"""

    def __init__(self) -> None:
        self.states: dict[str, AgentRuntime] = {
            agent.id: AgentRuntime(agent_id=agent.id)
            for agent in agents_mod.AGENTS
        }

    def state(self, agent_id: str) -> AgentRuntime:
        runtime = self.states.get(agent_id)
        if runtime is None:
            raise ValueError(f"未知子智能体：{agent_id}")
        return runtime

    # -- kill-switch：演练过才有 ------------------------------------------------
    def verify_kill_switch(self, agent_id: str, *, by: str = "noah",
                           drill_note: str = "") -> AgentRuntime:
        """kill-switch 演练：停用开关演练一次并留痕；未验证的不能启用。"""
        runtime = self.state(agent_id)
        runtime.kill_switch_verified = True
        runtime.kill_switch_drills.append(
            f"{datetime.now(timezone.utc).isoformat()} 演练通过（by={by}）"
            f"{'：' + drill_note if drill_note else ''}")
        return runtime

    # -- 影子跑 ------------------------------------------------------------------
    def activate_shadow(self, agent_id: str, *, run_id: str = "",
                        audit_log: Optional[AuditLog] = None) -> AgentRuntime:
        """新子智能体先以影子模式跑：只记日志、不处罚、不执行写操作。"""
        runtime = self.state(agent_id)
        if runtime.status != AgentStatus.DISABLED:
            raise ValueError(
                f"{agent_id} 当前状态 {runtime.status.value}，不能重复进入影子跑")
        runtime.status = AgentStatus.SHADOW
        runtime.shadow_since = datetime.now(timezone.utc).isoformat()
        runtime.shadow_log.append(
            f"{runtime.shadow_since} 进入影子跑（run_id={run_id or '未指定'}）")
        if audit_log is not None:
            audit_log.append(run_id=run_id or "shadow", actor="supervisor",
                             action="agent_shadow_start", target=agent_id,
                             result="success")
        return runtime

    def record_shadow_observation(self, agent_id: str, note: str) -> None:
        """影子跑观察：只记日志。影子模式下不处罚、不执行写操作，
        本函数只追加观察记录，不产生任何写操作。"""
        runtime = self.state(agent_id)
        if runtime.status != AgentStatus.SHADOW:
            raise ValueError(f"{agent_id} 不在影子跑状态，当前 {runtime.status.value}")
        runtime.shadow_log.append(
            f"{datetime.now(timezone.utc).isoformat()} 观察：{note}")

    def promote_from_shadow(self, agent_id: str, *,
                            approved_by: str) -> AgentRuntime:
        """影子跑 → 启用：须同时满足三条，缺一不可。

        1. kill-switch 已演练验证；2. 影子跑有实际观察记录（跑过才有）；
        3. 批准人必须是 Noah（规则修订的唯一批准人）。
        """
        runtime = self.state(agent_id)
        if runtime.status != AgentStatus.SHADOW:
            raise ValueError(f"{agent_id} 不在影子跑状态，当前 {runtime.status.value}")
        if not runtime.kill_switch_verified:
            raise ValueError(f"{agent_id} kill-switch 未演练验证，不能启用")
        if len(runtime.shadow_log) < 2:
            raise ValueError(f"{agent_id} 影子跑无观察记录（只有进入记录），不能启用")
        if approved_by != "noah":
            raise ValueError("启用须 Noah 批准（规则修订的唯一批准人）")
        runtime.status = AgentStatus.RUNNING
        runtime.shadow_log.append(
            f"{datetime.now(timezone.utc).isoformat()} 影子跑通过，Noah 批准启用")
        return runtime

    # -- 叫停与接管 --------------------------------------------------------------
    def pause(self, agent_id: str, *, by: str = "noah") -> AgentRuntime:
        """暂停：停新动作、在跑的做完。"""
        runtime = self.state(agent_id)
        runtime.status = AgentStatus.PAUSED
        runtime.failure_log.append(
            f"{datetime.now(timezone.utc).isoformat()} 暂停（by={by}）")
        return runtime

    def takeover(self, agent_id: str, *, by: str = "noah") -> AgentRuntime:
        """接管：人直接接手未完成的工作，智能体只读。"""
        runtime = self.state(agent_id)
        runtime.status = AgentStatus.TAKEOVER
        runtime.failure_log.append(
            f"{datetime.now(timezone.utc).isoformat()} 接管（by={by}），智能体只读")
        return runtime

    # -- 失败隔离 ------------------------------------------------------------------
    def record_failure(self, agent_id: str, *, task_sheet_id: str,
                       reason: str, run_id: str = "",
                       audit_log: Optional[AuditLog] = None) -> dict:
        """失败隔离：该子智能体失败时不拖垮全局。

        失败的智能体标 FAILED；其余智能体状态不动；缺失项（任务单 id）
        标“未完成”并升级（返回 isolation 报告，调用方据此升级 Noah）。
        失败记进审计日志（拒绝 / 失败也要记）。
        """
        runtime = self.state(agent_id)
        runtime.status = AgentStatus.FAILED
        entry = (f"{datetime.now(timezone.utc).isoformat()} 失败：{reason}"
                 f"（任务单 {task_sheet_id}）")
        runtime.failure_log.append(entry)
        if audit_log is not None:
            audit_log.append(run_id=run_id or "failure", actor=agent_id,
                             action="agent_failure", target=task_sheet_id,
                             result="failure", reason_code="agent_failed")
        unaffected = [a for a, s in self.states.items()
                      if a != agent_id and s.status in
                      (AgentStatus.RUNNING, AgentStatus.SHADOW)]
        return {"failed": agent_id, "reason": reason,
                "missing_flagged": [task_sheet_id],
                "unaffected_agents": unaffected,
                "escalate_to": "noah"}

    # -- 名册 ----------------------------------------------------------------------
    def roster(self) -> list[dict]:
        """名册页：静态定义 + 运行时状态（状态、kill-switch、影子跑、失败日志）。
        成本字段无真实数据源时诚实标“未接通”，不在此伪造。"""
        rows = []
        for definition in agents_mod.AGENTS:
            runtime = self.states[definition.id]
            rows.append({
                "id": definition.id,
                "name": definition.name,
                "duty": definition.duty,
                "governance_line": definition.governance_line,
                "highest_risk_action": definition.highest_risk_action,
                "batch": batch_of(definition.id),
                "status": runtime.status.value,
                "kill_switch_verified": runtime.kill_switch_verified,
                "shadow_since": runtime.shadow_since,
                "shadow_observations": len(runtime.shadow_log),
                "tasks_completed": runtime.tasks_completed,
                "failure_log": list(runtime.failure_log),
                "prompt_version": runtime.prompt_version,
                "tools": list(definition.tools),
                "tools_excluded": list(definition.tools_excluded),
                "cost": "未接通",  # 无真实数据源，不编数字
            })
        return rows


def activate_batch(batch_no: int, *, runtime: SubagentRuntime,
                   registry: ToolRegistry, run_id: str = "",
                   audit_log: Optional[AuditLog] = None) -> dict:
    """按批上线：注册该批工具 allow-list → 各智能体进入影子跑。

    只做到影子跑；启用（RUNNING）须另走 promote_from_shadow（Noah 批）。
    返回每智能体的上线报告；任一智能体失败不影响同批其他智能体
    （失败隔离：失败的标 FAILED 并写入报告，其余照常进影子跑）。
    """
    agent_ids = batch_agents(batch_no)
    registered = register_batch_tools(registry, batch_no)
    reports: dict[str, dict] = {}
    for agent_id in agent_ids:
        try:
            runtime.activate_shadow(agent_id, run_id=run_id, audit_log=audit_log)
            reports[agent_id] = {"status": AgentStatus.SHADOW.value,
                                 "tools_registered": True}
        except ValueError as exc:
            reports[agent_id] = {"status": AgentStatus.FAILED.value,
                                 "error": str(exc)}
    return {"batch": batch_no, "agents": agent_ids,
            "reason": BATCHES[batch_no]["reason"],
            "tools_registered": registered, "reports": reports}
