"""安全运维闭环 + 复盘沉淀（落地稿阶段 5、设计稿 §10、§7.4）。

- 5-1 轻量 SOC（最小可行版）：日志集中 + 规则告警 + 人工分流。
  第一阶段不上 Wazuh；新规则先只记日志跑 1–2 周，出基线再定阈值；
  主动响应默认关；每月留固定时间做规则复盘。
- 5-2 事故响应：NIST 四阶段循环；每类危机（C-1 至 C-7）一页 runbook
  （前 30 分钟 + 指挥官与备份 + 三条首查 + 升级条件 + 回滚命令 +
  状态模板）；角色四件套；90 分钟桌面推演 + 改进 backlog。
  危机清单口径引管控稿 §7.4（C-1 安全 / C-2 资金 / C-3 数据 /
  C-4 内容 / C-5 服务中断 / C-6 口碑 / C-7 合规）。
- 5-3 密钥轮换：台账先行；Create → Set → Test → Finish 四步 +
  新旧共存 + 金丝雀 + 24–48 小时观察期；泄露 / 离职 / 迁移即触发轮换；
  轮换失败有回滚路径。台账只存引用，绝不存密钥明文。
- 5-4 备份恢复：3-2-1-1-0；每月 30 分钟恢复测试 + 每季度库恢复 +
  每年全量演练；备份失败立即告警；备份加密、密钥与备份分开存；
  RTO/RPO 按数据逐项定。
- 5-5 告警分流：三档路由（page / ticket / info）+ “愿不愿意半夜被叫醒”
  测试句；去重键由告警身份定（环境 + 服务 + 告警名 + 区域），绝不用时间戳；
  每条告警带 runbook、负责人与自动恢复条件；10 分钟未确认即升级；
  每周一次 P3 摘要复盘。
- 5-6 行为复盘与技能沉淀：每周抽 10–20% 任务 trace 复核；每月一次行为
  复核会（升级率、误判案例、规则修订清单）；复盘三级 + 固定四段；
  复盘结论分流（改规则 / 改技能 / 改提示词 / 改权限）；技能晋升三门槛
  复用 tools.check_promotion_thresholds，晋升须 Noah 批。

本模块只做规则、状态机与记录（纯标准库，不发网络、不执行任何封禁 /
隔离 / 吊销动作——主动响应默认关，执法动作须 Noah 批后另行执行）。

2026-12-08 超脑 Phase 1 A4 升级（基于 2026-11-30 快照，暂存未推送）：
SocRuleMode 新增 OBSERVE / CHALLENGE / BLOCK 三档（LOG_ONLY 仍是默认
安全态；ENFORCE 保留做兼容，不再新增）；任何规则升档都须 Noah 审批
（promote_rule 的 approved_by 硬门槛），升 CHALLENGE/BLOCK 仍须 7 天
基线 + 已定阈值。真正的封禁执行在 server/app/superbrain/defense.py
（DefenseEngine，带 TTL 自动解封），本模块只产生“建议动作”，不执行。
"""

from __future__ import annotations

from dataclasses import dataclass, field
from datetime import datetime, timedelta, timezone
from enum import Enum
from typing import Optional

from .audit import AuditLog
from .tools import SkillRecord, check_promotion_thresholds

# -- 具名数值（硬编码门禁：默认值与扫描上限不用魔法数） -----------------------

# 桌面推演默认时长（分钟）。
DRILL_DURATION_MINUTES = 90
# 哈希链校验时拉取的审计事件条数上限。
AUDIT_SCAN_LIMIT = 1000

# -- 5-2 NIST 四阶段 ----------------------------------------------------------

INCIDENT_PHASES = (
    "prepare",  # 准备
    "detect",  # 检测与分析
    "contain",  # 遏制、清除与恢复
    "post_incident",  # 事后活动
)

# 危机清单（管控稿 §7.4）：类型 + 第一动作。runbook 模板见 RUNBOOKS。
CRISIS_TYPES = {
    "C-1": ("安全事件", "下架涉事 Skill + 通知已安装用户 + holding 声明"),
    "C-2": ("资金事件", "公开账目状态 + 暂停相关功能 + holding 声明"),
    "C-3": ("数据事件", "冻结相关功能 + 通知受影响用户 + 法务介入"),
    "C-4": ("内容事件", "下架内容 + 公示处理 + 报警如涉诈骗"),
    "C-5": ("服务中断", "状态页公告 + 预计恢复时间 + 事后复盘"),
    "C-6": ("口碑事件", "事实回应 + 不吵架 + 用改进说话"),
    "C-7": ("合规事件", "暂停收费 + 法务介入 + 不辩解、先合规"),
}

# SEV 分级按“用户能不能完成核心操作”定义，不按内部焦虑程度定义。
SEV_LEVELS = {
    "SEV-1": "大范围加密或域管失陷或确认数据被盗 → 全员响应",
    "SEV-2": "核心操作大面积不可用 → 值班 + Noah",
    "SEV-3": "部分功能受损或单点异常 → 值班处理",
}


@dataclass
class Runbook:
    """一页 runbook（每类危机一页）：只写前 30 分钟、只写一个指挥官 +
    一个备份、只写三条首查、写清升级条件与回滚 / 缓解命令、附状态消息模板。"""

    crisis_id: str  # C-1 … C-7
    name: str
    first_action: str
    commander: str = "Noah（危机负责人）"
    backup_commander: str = "备份核心用户 1 名"
    first_checks: tuple[str, str, str] = ("", "", "")
    escalation_condition: str = ""
    rollback_command: str = ""
    status_template: str = ""

    def render_markdown(self) -> str:
        """一页 runbook 的 Markdown（可打印纸质版，放不依赖主系统的地方）。"""
        checks = "\n".join(f"{i + 1}. {c}" for i, c in enumerate(self.first_checks))
        return "\n".join([
            f"# Runbook {self.crisis_id} {self.name}（前 30 分钟）",
            "",
            f"- 第一动作：{self.first_action}",
            f"- 指挥官：{self.commander}；备份：{self.backup_commander}",
            "- 角色四件套：指挥官（做决定、不亲手修）/ 技术负责人（带调查与遏制）/"
            "通讯负责人（对外单一口径）/ 记录员（逐条记时间线与决定）",
            "",
            "## 三条首查",
            "",
            checks,
            "",
            f"- 升级条件：{self.escalation_condition}",
            f"- 回滚 / 缓解命令：{self.rollback_command}",
            "",
            "## 状态消息模板",
            "",
            self.status_template,
            "",
            "- 铁律：先遏制、别急着清理（隔离不断电，内存是证据；先保全证据再擦除）；"
            "N3 的“1 小时内确认”是唯一不放宽的底线。",
            "",
        ])


def build_runbook(crisis_id: str) -> Runbook:
    """按危机类型生成一页 runbook。未知类型即抛错，不编 runbook。"""
    info = CRISIS_TYPES.get(crisis_id)
    if info is None:
        raise ValueError(f"未知危机类型：{crisis_id}（只允许 C-1 至 C-7）")
    name, first_action = info
    checks = {
        "C-1": ("确认涉事 Skill / 密钥影响范围（哪些用户已安装、哪些 key 疑似泄露）",
                "下架涉事 Skill，通知已安装用户，准备 holding 声明草稿",
                "检查审计日志：谁动了该资产、什么时候、从哪来"),
        "C-2": ("核对订单—渠道账单—银行到账三方，确认是系统故障还是通道问题",
                "公开账目状态，暂停相关收费 / 结算功能",
                "准备 holding 声明草稿（只写已知事实，不承诺赔偿）"),
        "C-3": ("确认泄露范围（哪些用户、哪些字段），冻结相关功能",
                "通知受影响用户，法务介入",
                "保全证据：日志与时间线只追加、不清理"),
        "C-4": ("确认涉事内容与传播范围，下架内容并公示处理",
                "核对是否冒充官方诈骗：涉诈骗报警",
                "准备事实回应（点名问题、不争辩、说下一步）"),
        "C-5": ("确认中断范围（官网 / relay / 登录哪一段不可用）",
                "状态页公告 + 预计恢复时间",
                "按部署六步检查：备份 → 复制 → 检查 → 重启 → 验证 → 坏了回滚"),
        "C-6": ("读原文核对事实，不凭传言回应；确认是否为同一问题多人反映",
                "事实回应：点名问题、不争辩、说下一步、敏感信息转私信",
                "用改进说话：把复核结论与改进写进复盘"),
        "C-7": ("确认被指事项（ICP / 算法备案 / 支付通道）现状，暂停收费",
                "法务介入，不辩解、先合规",
                "合规未完成前不以收费产品名义对外宣传、不向用户收取任何费用"),
    }[crisis_id]
    escalation = {
        "C-1": "确认数据被盗或域管失陷 → SEV-1，全员响应，通知 Noah + 外部顾问",
        "C-2": "疑似跑路传言扩散或结算大面积不到账 → N3，1 小时内确认并发布 holding 声明",
        "C-3": "确认用户数据泄露 → SEV-1，全员响应，法务 + 通知受影响用户",
        "C-4": "涉诈骗或媒体介入 → N3，1 小时内确认，报警",
        "C-5": "核心操作大面积不可用超过 30 分钟 → SEV-2，升级 Noah",
        "C-6": "大 V 加入或提及量跨平台激增 → N3，启动危机预案",
        "C-7": "支付通道被关或监管问询 → N3，暂停收费，法务介入",
    }[crisis_id]
    return Runbook(
        crisis_id=crisis_id, name=name, first_action=first_action,
        first_checks=checks, escalation_condition=escalation,
        rollback_command="按部署六步回滚（备份 → 复制 → 检查 → 重启 → 验证 →"
                         " 坏了回滚）；密钥事件走轮换四步回滚到旧密钥共存态",
        status_template="【状态更新】我们已知晓相关情况，正在核查；"
                        "已知事实：……；下一步：……；更新时间：……。"
                        "（只写已知事实，不猜原因、不承诺赔偿、不删帖）")


def build_all_runbooks() -> dict[str, Runbook]:
    """C-1 至 C-7 各一页 runbook。"""
    return {cid: build_runbook(cid) for cid in CRISIS_TYPES}


@dataclass
class DrillRecord:
    """桌面推演记录（默认时长见 DRILL_DURATION_MINUTES）：产出是跟踪改进 backlog。"""

    crisis_id: str
    held_at: str
    duration_minutes: int = DRILL_DURATION_MINUTES
    improvement_backlog: list[str] = field(default_factory=list)

    def to_markdown(self) -> str:
        lines = [f"# 桌面推演记录 {self.crisis_id}（{self.held_at}，"
                 f"{self.duration_minutes} 分钟）", "",
                 "## 改进 backlog", ""]
        lines += [f"- {item}" for item in self.improvement_backlog] or ["- 无"]
        return "\n".join(lines)


# -- 5-1 轻量 SOC --------------------------------------------------------------

class SocRuleMode(str, Enum):
    LOG_ONLY = "log_only"  # 先只记日志跑 1–2 周，出基线再定阈值（默认安全态）
    OBSERVE = "observe"    # 只记 + 上报观察（超脑 A4 新增；比 log_only 多结构化上报）
    CHALLENGE = "challenge"  # 限流 / 验证码升级路径（超脑 A4 新增）
    BLOCK = "block"        # 封禁，带 TTL（超脑 A4 新增；经 DefenseEngine 执行）
    ENFORCE = "enforce"    # 旧档：出基线、定阈值后才可启用；与 BLOCK 同义，保留做兼容，
    # 新规则一律用 OBSERVE / CHALLENGE / BLOCK，不再新增 ENFORCE 规则。


# 升档方向：只允许往更严格走（降档随时可降，升档须审批，见 promote_rule）。
_MODE_STRICTNESS = {
    SocRuleMode.LOG_ONLY: 0,
    SocRuleMode.OBSERVE: 1,
    SocRuleMode.CHALLENGE: 2,
    SocRuleMode.BLOCK: 3,
    SocRuleMode.ENFORCE: 3,
}


@dataclass
class SocRule:
    """检测规则：新规则先只记日志、不处罚，跑 7–14 天出基线再定阈值。

    模式三档（超脑 A4）：observe（只记）→ challenge（限流/验证码）→
    block（封禁，带 TTL）。log_only 保留为默认安全态；任何规则升档
    （往更严格的模式走）都须 Noah 审批，见 SocLite.promote_rule。
    """

    name: str
    description: str
    mode: SocRuleMode = SocRuleMode.LOG_ONLY
    baseline_days: int = 0  # 已跑基线天数；<7 天不得转 CHALLENGE / BLOCK / ENFORCE
    threshold: Optional[str] = None
    # 升档审批记录：谁批的、什么时候（没批过的升档一律拒绝执行）。
    approved_by: Optional[str] = None
    approved_at: Optional[str] = None

    def can_enforce(self) -> bool:
        """转 ENFORCE / BLOCK 的条件：跑满 7 天基线 + 已定阈值。"""
        return self.baseline_days >= 7 and bool(self.threshold)

    def can_promote_to(self, mode: SocRuleMode) -> bool:
        """能否升到目标模式：降档/平移随时可；升到 CHALLENGE 以上
        须跑满 7 天基线 + 已定阈值（审批另在 promote_rule 里校验）。"""
        if _MODE_STRICTNESS[mode] <= _MODE_STRICTNESS[self.mode]:
            return True
        if mode in (SocRuleMode.CHALLENGE, SocRuleMode.BLOCK,
                    SocRuleMode.ENFORCE):
            return self.can_enforce()
        return True


@dataclass
class SocObservation:
    """SOC 观察记录：规则命中只记日志（LOG_ONLY/OBSERVE）或按模式建议动作。"""

    rule_name: str
    signal: str
    mode_at_hit: SocRuleMode
    created_at: str = field(default_factory=lambda: datetime.now(timezone.utc).isoformat())
    # 本次命中按模式应采取的动作（只建议、不执行；执行方是超脑防御器）。
    action: str = "record_only"

    def __post_init__(self) -> None:
        actions = {
            SocRuleMode.LOG_ONLY: "record_only",
            SocRuleMode.OBSERVE: "record_only",
            SocRuleMode.CHALLENGE: "challenge",
            SocRuleMode.BLOCK: "block_with_ttl",
            SocRuleMode.ENFORCE: "block_with_ttl",
        }
        self.action = actions.get(self.mode_at_hit, "record_only")


class SocLite:
    """轻量 SOC 最小可行版：日志集中 + 规则告警 + 人工分流。

    不装 Wazuh；不自动执法；命中只产生观察记录与（ENFORCE 时的）告警建议，
    处置一律进人工分流。
    """

    def __init__(self) -> None:
        self.rules: dict[str, SocRule] = {}
        self.observations: list[SocObservation] = []

    def add_rule(self, rule: SocRule) -> None:
        if rule.name in self.rules:
            raise ValueError(f"规则已存在：{rule.name}")
        self.rules[rule.name] = rule

    def evaluate(self, rule_name: str, signal: str) -> SocObservation:
        """规则命中：LOG_ONLY/OBSERVE 只记日志；CHALLENGE 建议限流/验证码；
        BLOCK/ENFORCE 建议带 TTL 封禁（仍须经超脑防御器执行并进审计）。"""
        rule = self.rules.get(rule_name)
        if rule is None:
            raise ValueError(f"未知规则：{rule_name}")
        obs = SocObservation(rule_name=rule_name, signal=signal,
                             mode_at_hit=rule.mode)
        self.observations.append(obs)
        return obs

    def promote_rule(self, rule_name: str, *, threshold: str,
                     baseline_days: int,
                     mode: SocRuleMode = SocRuleMode.BLOCK,
                     approved_by: Optional[str] = None) -> SocRule:
        """规则升档：须同时满足三条，缺一即拒绝——
        ① Noah 审批（approved_by == "noah"）；② 目标模式是升档时须跑满
        7 天基线；③ 已定阈值。旧调用（不传 mode/approved_by）默认升 BLOCK，
        但无审批时一律拒绝（这是本次升级新增的硬门槛，旧行为不再放行）。
        降档（往更宽松走）不须基线，但仍须 Noah 审批。"""
        rule = self.rules.get(rule_name)
        if rule is None:
            raise ValueError(f"未知规则：{rule_name}")
        if approved_by != "noah":
            raise ValueError(
                f"规则 {rule_name} 升档/改档须 Noah 审批（approved_by 须为 noah）")
        if mode in (SocRuleMode.CHALLENGE, SocRuleMode.BLOCK,
                    SocRuleMode.ENFORCE) and baseline_days < 7:
            raise ValueError(
                f"规则 {rule_name} 基线不足 {baseline_days} 天（须 ≥7 天），"
                f"不得转 {mode.value}")
        if not threshold:
            raise ValueError(f"规则 {rule_name} 未定阈值，不得改档到 {mode.value}")
        if _MODE_STRICTNESS[mode] > _MODE_STRICTNESS[rule.mode]:
            # 升档：基线条件用 can_promote_to 再校验一次（防 baseline_days
            # 参数与规则已有记录不一致时放行）。
            rule.baseline_days = baseline_days
            rule.threshold = threshold
            if not rule.can_promote_to(mode):
                raise ValueError(
                    f"规则 {rule_name} 不满足转 {mode.value} 的条件"
                    "（须跑满 7 天基线 + 已定阈值）")
        rule.baseline_days = baseline_days
        rule.threshold = threshold
        rule.mode = mode
        rule.approved_by = approved_by
        rule.approved_at = datetime.now(timezone.utc).isoformat()
        return rule


# -- 5-5 告警分流 ---------------------------------------------------------------

class AlertSeverity(str, Enum):
    PAGE = "page"  # 值得半夜叫醒：支付失败、数据损坏、鉴权宕机、>10% 请求 500
    TICKET = "ticket"  # 消息通道一小时内响应
    INFO = "info"  # 只记日志、每周摘要


# 10 分钟未确认即升级（设计稿 §10.4）。
ESCALATION_MINUTES = 10


@dataclass
class Alert:
    """一条告警：带 runbook、负责人与自动恢复条件；去重键由告警身份定。"""

    name: str
    service: str
    env: str = "prod"
    region: str = "default"
    severity: AlertSeverity = AlertSeverity.INFO
    runbook: str = ""
    owner: str = "noah"
    auto_recovery: str = ""
    created_at: str = field(default_factory=lambda: datetime.now(timezone.utc).isoformat())
    acknowledged_at: Optional[str] = None

    def dedup_key(self) -> str:
        """去重键：环境 + 服务 + 告警名 + 区域。绝不能用时间戳，
        否则同一问题永远合并不了（重复风暴合成一条通知）。"""
        return f"{self.env}|{self.service}|{self.name}|{self.region}"

    def route(self) -> str:
        """三档路由：page → 指挥台推送 + 备用联系方式；ticket → 消息通道；
        info → 日志 + 周摘要。超过三档人分不清。"""
        if self.severity == AlertSeverity.PAGE:
            return "page：指挥台推送 + 备用联系方式（愿不愿意半夜被叫醒？愿意才是 page）"
        if self.severity == AlertSeverity.TICKET:
            return "ticket：消息通道，一小时内响应"
        return "info：只记日志，每周一次 P3 摘要复盘"

    def acknowledge(self, *, by: str = "noah",
                    now: Optional[datetime] = None) -> None:
        moment = now or datetime.now(timezone.utc)
        self.acknowledged_at = moment.isoformat()

    def needs_escalation(self, *, now: Optional[datetime] = None) -> bool:
        """10 分钟未确认即升级。"""
        if self.acknowledged_at is not None:
            return False
        moment = now or datetime.now(timezone.utc)
        created = datetime.fromisoformat(self.created_at)
        if created.tzinfo is None:
            created = created.replace(tzinfo=timezone.utc)
        return (moment - created) >= timedelta(minutes=ESCALATION_MINUTES)


def dedupe_alerts(alerts: list[Alert]) -> list[Alert]:
    """按去重键合并重复风暴：同一身份的告警只保留最早一条。"""
    seen: dict[str, Alert] = {}
    for alert in alerts:
        key = alert.dedup_key()
        if key not in seen:
            seen[key] = alert
    return list(seen.values())


# -- 5-3 密钥轮换 ----------------------------------------------------------------

# 金丝雀观察期：24–48 小时（设计稿 §10.3）。
CANARY_OBSERVE_HOURS = (24, 48)


@dataclass
class KeyEntry:
    """密钥台账条目：只存引用与用途，绝不存密钥明文。

    每个密钥用在哪、谁 / 什么能访问它；没有台账的轮换一定会漏。
    """

    key_ref: str  # 引用，如 vault://guardian/keys/<name>（不是明文）
    used_where: str  # 用在哪
    accessible_by: str  # 谁 / 什么能访问它
    created_at: str = field(default_factory=lambda: datetime.now(timezone.utc).isoformat())
    last_rotated_at: Optional[str] = None
    status: str = "active"  # active / rotating / revoked


class KeyRotationState(str, Enum):
    CREATE = "create"
    SET = "set"
    TEST = "test"
    FINISH = "finish"  # 吊销旧密钥（须观察期满）
    DONE = "done"
    ROLLED_BACK = "rolled_back"


@dataclass
class KeyRotation:
    """密钥轮换四步：Create → Set → Test → Finish；新旧共存 + 金丝雀先行，
    留 24–48 小时观察期再吊销旧密钥。轮换失败有回滚路径（回滚到旧密钥共存态）。"""

    key_ref: str
    state: KeyRotationState = KeyRotationState.CREATE
    new_key_ref: Optional[str] = None
    observation_until: Optional[str] = None
    history: list[str] = field(default_factory=list)

    def _log(self, message: str) -> None:
        self.history.append(
            f"{datetime.now(timezone.utc).isoformat()} {message}")

    def create_new(self, *, new_key_ref: str) -> None:
        if self.state != KeyRotationState.CREATE:
            raise ValueError(f"轮换不在 Create 步，当前 {self.state.value}")
        if not new_key_ref.startswith(("vault://", "connector://", "secret://")):
            raise ValueError("新密钥只存引用，不得传入明文")
        self.new_key_ref = new_key_ref
        self.state = KeyRotationState.SET
        self._log(f"Create：已创建新密钥引用 {new_key_ref}（新旧共存）")

    def set_new(self) -> None:
        if self.state != KeyRotationState.SET:
            raise ValueError(f"轮换不在 Set 步，当前 {self.state.value}")
        self.state = KeyRotationState.TEST
        self._log("Set：新密钥已部署到一台金丝雀客户端")

    def test_new(self, *, ok: bool) -> None:
        if self.state != KeyRotationState.TEST:
            raise ValueError(f"轮换不在 Test 步，当前 {self.state.value}")
        if not ok:
            raise ValueError("Test 未通过：回滚到旧密钥共存态，不吊销旧密钥")
        self.state = KeyRotationState.FINISH
        self.observation_until = (
            datetime.now(timezone.utc) + timedelta(hours=CANARY_OBSERVE_HOURS[0])
        ).isoformat()
        self._log(f"Test 通过：金丝雀先行，观察期至 {self.observation_until}"
                  "（24–48 小时后再吊销旧密钥）")

    def finish(self, *, now: Optional[datetime] = None) -> None:
        """Finish：吊销旧密钥。观察期未满即拒绝——须等金丝雀观察期满。"""
        if self.state != KeyRotationState.FINISH:
            raise ValueError(f"轮换不在 Finish 步，当前 {self.state.value}")
        moment = now or datetime.now(timezone.utc)
        until = datetime.fromisoformat(self.observation_until or "")
        if until.tzinfo is None:
            until = until.replace(tzinfo=timezone.utc)
        if moment < until:
            raise ValueError(
                f"观察期未满（至 {self.observation_until}），不得吊销旧密钥")
        self.state = KeyRotationState.DONE
        self._log("Finish：观察期满，吊销旧密钥，轮换完成")

    def rollback(self) -> None:
        """轮换失败回滚：回滚到旧密钥共存态，不吊销旧密钥。"""
        self.state = KeyRotationState.ROLLED_BACK
        self._log("回滚：回到旧密钥共存态，新密钥未生效")


class KeyLedger:
    """密钥台账：先建台账再轮换。"""

    def __init__(self) -> None:
        self.entries: dict[str, KeyEntry] = {}

    def register(self, entry: KeyEntry) -> None:
        if not entry.used_where.strip() or not entry.accessible_by.strip():
            raise ValueError("台账条目须写清用在哪、谁能访问（没有台账的轮换一定会漏）")
        if not entry.key_ref.startswith(("vault://", "connector://", "secret://")):
            raise ValueError("台账只存密钥引用，不得存明文")
        if entry.key_ref in self.entries:
            raise ValueError(f"台账已有该密钥：{entry.key_ref}")
        self.entries[entry.key_ref] = entry

    def start_rotation(self, key_ref: str) -> KeyRotation:
        if key_ref not in self.entries:
            raise ValueError(f"台账无此密钥，先建台账再轮换：{key_ref}")
        return KeyRotation(key_ref=key_ref)


# -- 5-4 备份恢复 -----------------------------------------------------------------

@dataclass(frozen=True)
class BackupPolicy:
    """3-2-1-1-0 口径：3 份拷贝、2 种介质、1 份异地 + 1 份离线 / 不可变拷贝、
    0 个错误即恢复测试通过。备份对象首先是规则库、审计日志、账本流水、
    官网静态站源码、relay 配置、记忆文件。"""

    copies: int = 3
    media_kinds: int = 2
    offsite_copies: int = 1
    offline_copies: int = 1
    max_errors: int = 0


# RTO/RPO 按数据逐项定（设计稿 §10.3），不笼统写“每天备份”。
BACKUP_RTO_RPO: dict[str, dict] = {
    "规则库": {"rto": "1 小时", "rpo": "1 天"},
    "审计日志": {"rto": "1 小时", "rpo": "0（只追加，须完整）"},
    "账本流水": {"rto": "4 小时", "rpo": "0（只追加，须完整）"},
    "官网静态站源码": {"rto": "4 小时", "rpo": "1 天"},
    "relay 配置": {"rto": "1 小时", "rpo": "1 天"},
    "记忆文件": {"rto": "4 小时", "rpo": "1 天"},
}


@dataclass
class RestoreTest:
    """恢复测试记录：每月 30 分钟例行（看日志 → 抽样 → 恢复到别处 →
    打开验内容 → 记结果）；没恢复过的备份只是希望，不是保护。"""

    kind: str  # monthly（每月 30 分钟）/ quarterly（每季度库恢复）/ yearly（每年全量）
    tested_at: str
    target: str  # 恢复对象（如“记忆文件”）
    errors: int
    detail: str = ""

    @property
    def passed(self) -> bool:
        return self.errors == 0


def record_restore_test(*, kind: str, target: str, errors: int,
                        detail: str = "") -> RestoreTest:
    """记一次恢复测试：0 个错误即通过；备份失败本身要立即告警
    （调用方据此生成 page 级告警，本函数不发告警）。"""
    if kind not in ("monthly", "quarterly", "yearly"):
        raise ValueError(f"恢复测试类型无效：{kind}")
    return RestoreTest(kind=kind, tested_at=datetime.now(timezone.utc).isoformat(),
                       target=target, errors=errors, detail=detail)


# -- 5-6 行为复盘与技能沉淀 -------------------------------------------------------

# 复盘结论分流四路（设计稿 §7.4）；归因五类见 review.ATTRIBUTION_CLASSES。
REVIEW_ROUTES = ("change_rule", "change_skill", "change_prompt", "change_permission")


@dataclass
class MonthlyReviewMeeting:
    """月度行为复核会：升级率、误判案例、规则修订清单三样产出。"""

    period: str
    upgrade_rate: Optional[float]  # 升级率；无真实任务数据时为 None，不编数
    misjudged_cases: list[str] = field(default_factory=list)
    rule_revisions: list[str] = field(default_factory=list)

    def to_markdown(self) -> str:
        lines = [f"# 月度行为复核会（{self.period}）", "",
                 f"- 升级率：{self.upgrade_rate if self.upgrade_rate is not None else '无真实任务数据，未统计'}",
                 "", "## 误判案例", ""]
        lines += [f"- {c}" for c in self.misjudged_cases] or ["- 无（或未复核）"]
        lines += ["", "## 规则修订清单", ""]
        lines += [f"- {r}" for r in self.rule_revisions] or ["- 无"]
        lines += ["", "复盘结论分流：改规则 / 改技能 / 改提示词 / 改权限；"
                  "技能晋升须 Noah 批。"]
        return "\n".join(lines)


def sample_traces_for_review(total_traces: int, *, sample_rate: float = 0.15,
                             cold_start_full: bool = True) -> int:
    """每周抽 10–20% 任务 trace 复核（冷启动期量小可全量）。

    返回本周应抽的条数；默认抽 15%。"""
    if total_traces <= 0:
        return 0
    if cold_start_full and total_traces <= 20:
        return total_traces
    return max(1, round(total_traces * sample_rate))


def check_skill_promotion(skill: SkillRecord, *, approved_by: str) -> dict:
    """技能晋升三门槛校验 + Noah 批准：缺一不可。

    有成功证据 ≥2 次、有适用边界、有校验规则；晋升须 Noah 批，不自动上架。
    返回 {"passed", "reasons", "approved"}；未通过或非 Noah 批 → 不晋升。
    """
    result = check_promotion_thresholds(skill)
    approved = approved_by == "noah" and result.passed
    return {"passed": result.passed, "reasons": list(result.reasons),
            "approved": approved,
            "note": "晋升须 Noah 批" if approved_by != "noah" else ""}


def audit_reconstruction_check(log: AuditLog, *, run_id: str) -> dict:
    """审计日志验收复测：仅凭日志能否重建一次 staged 事故。

    校验哈希链 + 该 run_id 下是否同时有“执行”与“拒绝 / 失败”记录；
    哈希链断裂或缺拒绝记录 → 不通过。"""
    ok, broken = log.verify()
    events = log.list(limit=AUDIT_SCAN_LIMIT)
    run_events = [e for e in events if e.run_id == run_id]
    has_denied_or_failure = any(e.result in ("denied", "failure")
                                for e in run_events)
    return {"hash_chain_ok": ok, "broken_at": broken,
            "run_events": len(run_events),
            "has_denied_or_failure": has_denied_or_failure,
            "reconstructable": ok and bool(run_events) and has_denied_or_failure}
