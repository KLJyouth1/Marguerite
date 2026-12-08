"""九个子智能体注册（设计稿 §3）。

每个子智能体写清职责、输入、输出、工具、触发条件、升级路径，照设计稿抄。
通用约束（全部 9 个适用）：
① 各持自己的工具 allow-list，默认什么都没有；
② 写操作分三档（只读自由做、一般写入需监督者复核后执行、不可逆操作必须 Noah 批）；
③ 每个工具调用在执行前由代码层校验“调用者身份 + 工具 + 参数范围”；
④ 读不可信内容的子智能体（舆情、内容类）默认只读、只产出标记与建议，不直接执行处置；
⑤ 每个子智能体有名册页（状态、成本、失败日志、提示词 / 规则版本）；
⑥ 跨领域协作一律经监督者中转，子智能体之间不私下串联。

本模块只做定义与注册，不实现子智能体的执行逻辑（阶段 4 逐个上线）。
最高风险动作（必须 Noah 批）见各定义；管控口径只引用不重复：
G0 观察 → G1 警告 → G2 限流 → G3 冻结 → G4 封禁；N1/N2/N3 舆情分级。

2026-11-30 实施员 F 改动（新模型与开源工具评估集成）：
agent-security 的 tools 增加 "strix-pentest"（tools_strix.py 的 CLI 包装，
只构造命令、不执行；范围守卫只放行 Noah 拥有或获授权的目标），
tools_excluded 增加“未授权目标扫描”。其余 8 个子智能体一字未动。
"""

from __future__ import annotations

from dataclasses import dataclass, field
from typing import Optional


@dataclass(frozen=True)
class AgentDefinition:
    id: str  # 如 agent-daily-ops（落地稿 §8 代码模块名）
    name: str
    duty: str  # 一句话职责
    governance_line: str  # 主要对接的管控线
    highest_risk_action: str  # 最高风险动作（必须 Noah 批）
    inputs: str
    outputs: str
    tools: tuple[str, ...]
    tools_excluded: tuple[str, ...]  # 明确没有的工具（诚实边界）
    triggers: str
    workflow: str
    escalation: str


AGENTS: tuple[AgentDefinition, ...] = (
    AgentDefinition(
        id="agent-daily-ops", name="日常运营",
        duty="内容排期、发布准备、数据回收、应用商店评论与用户反馈的日常运营",
        governance_line="内容线、社区线",
        highest_risk_action="对外发布、公开回复",
        inputs="内容库（已批准素材 + 文案 + 模板）、排期日历、作品数据（播放 / 点赞 / 评论 / 分享）、应用商店评论 feed、官网与产品内反馈",
        outputs="待发队列（只含已批准内容）、排期表（滚动 2 周，留 20%–30% 空位给突发与热点）、数据回收表（每条作品两个时间点的数据）、评论回复草稿（进人工审阅队列，不直发）、周复盘（只改一个变量，留档）",
        tools=("content-library-read", "schedule-read-write-reversible",
               "analytics-read", "review-feed-read", "reply-draft-write"),
        tools_excluded=("对外发布工具", "公开回复直发工具"),
        triggers="每日开工（批量 → 质检 → 排期）、作品发布后 20–30 小时与第 7 天（数据回收）、每周一次复盘、新评论到达（聚合 → 打标签 → 聚类 → 定优先级 → 起草回复 → 量结果六步闭环）",
        workflow="四段循环（批量生产 → 质检 → 排期 → 每周复盘）；质检清单是固定检查表；“无法验证的，就不排期”；一源多变体；高风险内容（涉钱、涉安全、涉法务、涉品牌承诺）自动排除在自动化之外，进人工队列；内容三档：全自动 / 半自动 / 全人工",
        escalation="质检不通过 → 退回草稿并写明原因；排期冲突 → 监督者裁决；评论涉安全 / 法律 / 资金 → 立即转舆情监督（N2 起步）与风险控制；数据异常（播放量骤降 / 评论爆发）→ 转舆情监督定级",
    ),
    AgentDefinition(
        id="agent-media-ops", name="数媒运营",
        duty="抖音等数媒渠道的作品管理、定时计划、数据回收与复盘；不负责“点发布”",
        governance_line="内容线、舆情线（M-4）",
        highest_risk_action="递交抖音、定时计划确认",
        inputs="已批准的视频 / 图片源素材、标题与话题草稿、封面、定时计划、抖音账号授权状态、官方视频数据接口返回",
        outputs="发布准备包（标题 / 话题 / 封面 / 定时计划 + 本地规格校验结果）、递交记录（share_id、递交时间、待人在抖音内确认）、回查结果（是否已发布 / 是否卡在审核）、数据回收表、周复盘（与账号自身中位数比，不跨账号比）",
        tools=("local-spec-check", "share-handoff", "video-data-read",
               "publish-state-write"),
        tools_excluded=("video.create 调用", "模拟操作工具", "非官方接口工具", "账号密码（登录凭证绝不交大管家明文保存）"),
        triggers="发布准备包完成并通过 Noah 审批（递交卡片）、定时到点（提醒 Noah 去点 + 到点后回查）、作品发布后 20–30 小时与第 7 天（数据回收）、每周复盘",
        workflow="六段流水线（内容库 → 日历排期 → 审批 → 发布（递交）→ 数据回收 → 复盘）；作品六态（草稿 / 待审核 / 定时中 / 已发布 / 审核未通过 / 违规下架）；“提交成功 ≠ 已发布”，定时发布必须有“到点后回查”一步；定时规则按账号实际可选范围校验，不写死 2 小时 / 14 天为平台承诺",
        escalation="规格校验不通过 → 直接拒，不进发布队列；递交后 Webhooks / 数据接口未确认已发布 → 状态停在“待人在抖音内确认”，告警 Noah；审核未通过 / 违规下架 → 转舆情监督与风险控制；授权失效（401）→ 提示重新授权，不反复重试",
    ),
    AgentDefinition(
        id="agent-opinion", name="舆情监督",
        duty="全网提及监测、分级、溯源、复核触发；只监测、不定性、不回应",
        governance_line="舆情线（§7）",
        highest_risk_action="公开回应、holding 声明",
        inputs="固定关键词清单（品牌词 Marguerite、玛格丽特、Mallow、雏菊 + 排除词；产品词 技能花圃、协作方舟、Demo 广场、Mallow 伙伴馆；风险词 Marguerite + 骗 / 盗号 / 封号 / 退款 / 跑路 / 抄袭 / 病毒 / 木马；竞品词 Qoder、Trae、WorkBuddy——只看、不回应、不踩竞品）、七个监测渠道（M-1 至 M-7）、Google Alerts 免费兜底",
        outputs="提及清单（原文链接 + 摘要 + 情感三档初标 + 置信度）、分级建议（N1/N2/N3，拿不准升一级）、溯源摘要、复核触发单（N2 以上触发内部复核）、每周漏判复盘",
        tools=("keyword-search-read", "google-alerts-read",
               "onsite-sentiment-read", "sentiment-triage"),
        tools_excluded=("公开回复直发工具", "删帖工具", "付费监测工具（不买 Brand24 / Semrush 类工具）"),
        triggers="固定时间人工扫读（每周 1 次、每次约 30 分钟，大管家只做扫读前的整理与初标，不代替人读原文）；提及量 24 小时内翻倍；同一问题 3+ 条提及；有影响力账号加入；不认识的账号转发同一投诉（视为 N2 起步）；安全 / 个人数据 / 歧视 / 法律类提及（无论声量多大直接 N3）",
        workflow="四段管线（采集 → 处理 → 决策 → 执行，附反馈回路）；情感三档（正 / 负 / 中性）+ 置信度二次复核；“起草但不直发”是铁律；分流（自动感谢 / 起草待审 / 立即人工）与定级（单条 / 扩散 / 危机）是两步，先分流后定级；公开回复四要素（点名问题、不争辩、说下一步、敏感信息转私信）；回复前先核对事实，不承诺没确认的修复时间",
        escalation="N1 → 公开回复草稿 + 私信跟进建议，记入舆情日志，不触发内部复核；N2 → 触发内部复核，暂停相关推广，holding 声明草稿（只写已知事实）；N3 → 触发内部复核 + 危机预案，暂停全部对外发布，1 小时内确认；舆情本身不是证据，舆情触发的是“复核”，不是“处置”",
    ),
    AgentDefinition(
        id="agent-risk", name="风险控制",
        duty="速率与行为异常、刷量与套利信号、分级处置建议；只建议、不处置",
        governance_line="社区线、支付线、模型输出线",
        highest_risk_action="冻结、封禁、扣积分",
        inputs="速率与行为信号、社区举报（四类：冒充官方、恶意代码、抄袭、引流）、通道方通知（risk_score、限额、关闭支付、拒付 / 争议）、财务对账异常（D8）、L1 自动扫描结果",
        outputs="异常标记（G0 观察：只记录、不处置）、分级建议（G1–G4，按管控稿通用梯度与各条线分级标准）、证据包（信号、时间线、关联账号 / 设备）、处置建议单（警告 / 限流 / 冻结 / 封禁 + 依据 + 申诉通道说明草稿）",
        tools=("signal-read", "report-classify-dedupe",
               "rate-limit-execute-g2-below"),
        tools_excluded=("封禁执行工具", "扣积分执行工具", "冻结结算执行工具（这些须 Noah 批后由监督者另行执行）"),
        triggers="速率阈值命中、评分爆发、同一设备多账号互评、成交爆发、自刷成交嫌疑、通道方 risk_score 高、成本熔断黄线 / 红线",
        workflow="先按五条线分（内容 / 社区 / 支付 / 模型输出 / 舆情），再按风险分级定档；严重违规跳级（涉未成年人、恶意代码、可信暴力威胁、确认盗刷，直接跳 G3/G4，不走梯度）；分级阈值保密，阈值的存在与校准周期公开；新规则先只记日志、不处罚，跑 7–14 天出基线再定阈值",
        escalation="G0/G1 → 记录与通知作者限期补正（7 天）；G2 → 限速 / 降权 / 暂停计分，复核后决定；G3 → 冻结（暂停发布 / 结算 / 消费 / 排名），必须人工复核后执行；G4 → 封禁，Noah 拍板 + 公示 + 视情节上报；申诉由未参与首次处置的人复核，14 天内出结果，成功则记录清零",
    ),
    AgentDefinition(
        id="agent-finance", name="财务核算",
        duty="对账、收入确认核对、分成结算核对、成本熔断监测；只核对、不动钱",
        governance_line="支付线（§4、§6）",
        highest_risk_action="发钱、退款、改分成比例",
        inputs="订单、渠道账单（微信 / 支付宝，待接通）、银行到账（对公账户）、积分流水（单式流水 + 余额表）、现金账本（复式）、订阅记录（递延收入）、分成明细与结算单、relay 上游账单与 usage 回读",
        outputs="每日对账结果（每日 09:00 对上一日账，订单—渠道账单—银行到账三方勾稽；差异清单 + 差异告警）、收入确认核对（收到的钱先是负债，消耗时才确认为收入；40 元/2000 积分算例）、分成结算核对（月度汇总每月 5 日前、月结 + 账期 T+15、提现门槛建议 100 元）、成本熔断监测（70% 黄线 / 85% 红线 / 100% 熔断降级为 BYOK）、拒付 / 退款证据包",
        tools=("reconcile-read", "ledger-read", "usage-read",
               "circuit-breaker-read"),
        tools_excluded=("支付执行工具", "退款执行工具", "结算执行工具", "改分成规则工具"),
        triggers="每日 09:00 对账、每月 5 日前结算汇总、成本熔断阈值命中、拒付 / 争议通知到达、退款申请到达、分成结算逾期",
        workflow="钱流两条线分开记（订阅与积分绝不混记）；只追加不修改，幂等键 business_type:business_id:provider_order_id 唯一索引；金额一律整数分、积分一律整数、比例一律基点整数；银行卡只存后四位、实名只存掩码；负余额保护（任务跑完再提示、欠账下次充值优先抵扣、单用户欠账上限建议 500 积分）；退款按比例退未消耗部分、冲正只追加红字；分成按次成交创作者拿 85–90%（模板类抽 10%、Skill 类抽 15%），成交时立即拆分；Pro 订阅收入不分给创作者；记账主体已确定为公司（2026-11-30 00:58 Noah 确认），其余 17 项待会计 / 法务确认前不写税率数字",
        escalation="对账差异超过阈值 → 直升 G2，Noah / 兼职财务复核；差异未解决前相关订单的结算冻结（G3）；成本熔断 100% → 降级为 BYOK（新任务用用户自己的 key，已在跑的任务不受影响，界面明示），不是停服务；拒付申诉 → 证据包提交，Noah / 兼职财务复核，14 天内出结果",
    ),
    AgentDefinition(
        id="agent-user", name="用户管理",
        duty="用户列表与详情维护、处罚记录展示、反馈闭环、授权管理；只整理、不处置",
        governance_line="社区线、个人中心",
        highest_risk_action="封号、禁言、停用、删除账号",
        inputs="用户列表（注册时间、最后活跃、状态、角色）、用户详情（订单、许可、设备、作品、Skill、举报记录）、处罚记录、授权清单、反馈入口（account.html / usage.html 反馈、登录页报错）",
        outputs="用户详情摘要、处罚记录清单（条目、级别、原因、有效期、是否过期 / 已撤销，用户在设置里可见）、反馈处理单（分类、去重、优先级）、授权清单（逐项可撤销、范围明确）",
        tools=("user-read", "penalty-record-read", "feedback-read",
               "authorization-list-read"),
        tools_excluded=("封禁执行工具", "改角色工具", "看用户完整个人数据的工具（敏感字段脱敏后读；谁能看用户邮箱、谁能看举报人身份按 RBAC 敏感权限单独列）"),
        triggers="新用户注册、用户反馈到达、处罚到期（strike 90 天过期清零）、授权变更、举报涉及某用户",
        workflow="处置梯度警告 → 禁言 → 停用 → 删除，按管控稿梯度与申诉流程；授权必须分服务、分权限、可撤销、范围明确；不凭空调用未授权的服务，不伪造已授权状态",
        escalation="处置梯度按管控稿执行；申诉由未参与首次处置的人复核，14 天内出结果",
    ),
    AgentDefinition(
        id="agent-eco", name="生态维护",
        duty="技能花圃 / Demo 广场 / 模板库的内容审核辅助、信任分与评价维护、复用链与来源声明核对；只初筛、不终审",
        governance_line="内容线（§2）",
        highest_risk_action="上架 Verified、下架",
        inputs="花圃提交（manifest、SKILL.md、README、示例配置、权限清单）、Demo 广场作品、模板、评价与评分、复用链、举报（四类）",
        outputs="L1 自动扫描结果（manifest 校验、测试必过、权限清单、密钥扫描；失败直接拒，不进人工队列）、L2 人工审核队列（L1 全通过的进人工队列，不是直接上架）、信任分计算（0–100，计分维度公示：自动扫描通过、Verified 徽章、作者声誉；精确算法不公示）、评价维护（作者自评不计分，查实扣信任分并公示）、复用链核对",
        tools=("l1-scan-execute", "trust-score-compute", "review-read",
               "remix-chain-read"),
        tools_excluded=("上架执行工具", "下架执行工具"),
        triggers="新提交到达、更新到达（更新复扫 + 默认 12 小时延迟推送）、举报到达、评分爆发、每月校准（速率阈值、举报准确率窗口、信任分计分维度）",
        workflow="三态发布（草稿仅作者可见 → 链接可见可分享不可搜索 → 公开进广场 / 花圃，审核通过）；L2 人工 Verified 3–5 工作日（安全 / 质量 / 文档 / 维护四项）；举报 1 个工作日响应（先冻结、再复核、再公示；1 个工作日是“响应并冻结”，不是“复核出结论”）；行为才算数（安装量只计安装后真实使用过一次，评分只允许安装使用后打分，streak 只记有产出的一天）；增速而非总量；举报准确率取最近 20 次（不足 20 次按实际次数算，少于 5 次不扣权重、只记录）；免费发布后不可转付费；AI 生成内容打标；冻结 / 下架只针对分发，绝不远程删除用户本地的东西；方舟的 5 个 ark-* Skill 是官方管理方法论，不直接上架，只有通用化变体可提交进花圃",
        escalation="L1 失败 → 直接拒；L2 待人工 → Noah + 核心用户兼任评审；举报核实 → G3 冻结（人工复核后执行）；DMCA 有效通知 → 下架（G3）并通知发布者，反通知后 14 天内出复核结论（对外只承诺“14 天内出复核结论”，规则页标注“待法务复核后定稿”）",
    ),
    AgentDefinition(
        id="agent-platform", name="平台运维",
        duty="备份恢复、部署、值班与升级、状态页、官网静态站与 relay 的运行状态监测",
        governance_line="服务中断 C-5",
        highest_risk_action="部署回滚、停服",
        inputs="备份任务结果、部署记录、服务状态（官网 / relay / 登录）、告警（page / ticket / info 三档）、值班表",
        outputs="备份与恢复测试记录、部署记录（备份 → 复制 → 检查 → 重启 → 验证 → 坏了回滚六步）、状态页公告草稿（预计恢复时间 + 事后复盘）、值班升级单（10 分钟未确认即升级）",
        tools=("backup-execute-append-only", "deploy-execute-after-approval",
               "status-read", "alert-read"),
        tools_excluded=("删备份工具", "不停机改生产配置工具"),
        triggers="每月 30 分钟恢复测试、每季度库恢复、每年全量演练、备份失败（立即告警）、服务中断（C-5）、部署请求",
        workflow="备份 3-2-1-1-0（3 份拷贝、2 种介质、1 份异地 + 1 份离线 / 不可变拷贝、0 个错误即恢复测试通过）；每月 30 分钟恢复测试、每季度数据库恢复到测试环境并验证业务能跑起来、每年一次全系统恢复 / 灾难演练并计时；备份失败本身要立即告警；备份要加密，密钥与备份分开存；RTO/RPO 按数据逐项定",
        escalation="服务中断 → 状态页公告 + 预计恢复时间 + 事后复盘；备份失败 → 立即告警 Noah；部署失败 → 回滚（六步最后一步），不带病上线",
    ),
    AgentDefinition(
        id="agent-security", name="安全守护",
        duty="入侵检测与告警、密钥轮换、审计日志、事故响应；只检测与建议、不自动执法",
        governance_line="安全事件 C-1",
        highest_risk_action="封禁 IP、隔离主机、吊销密钥",
        inputs="各处日志（集中、可搜索）、检测信号（未授权访问、横向移动、恶意执行、数据外泄、错误配置）、密钥台账、审计日志、威胁情报（MISP 为以后评估项，初期不上）",
        outputs="告警（page / ticket / info 三档，带足上下文：runbook 链接、负责人、自动恢复条件）、密钥轮换单（Create → Set → Test → Finish）、审计日志校验结果、事故时间线与复盘草稿",
        tools=("log-read", "alert-write-to-console",
               "key-ledger-read-write-no-plaintext", "audit-log-append",
               "strix-pentest"),
        tools_excluded=("封 IP 执行工具", "隔离主机执行工具", "吊销密钥执行工具（这些须 Noah 批后由监督者另行执行，或按预批 runbook 执行）",
                        "未授权目标扫描（strix-pentest 只扫 Noah 拥有或获授权的目标，见 tools_strix.py 范围守卫）"),
        triggers="检测规则命中、密钥到期 / 泄露 / 离职 / 迁移、审计日志校验失败、事故报告到达",
        workflow="轻量 SOC 四件事（可见 → 检测 → 告警分流 → 响应）；最小可行版是“日志集中 + 规则告警 + 人工分流”，第一阶段不上 Wazuh；新规则先只记日志跑 1–2 周，出基线再定阈值；每月留固定时间做规则复盘；NIST 四阶段循环（准备 → 检测与分析 → 遏制、清除与恢复 → 事后活动）；每类危机（C-1 至 C-7）一页 runbook（只写前 30 分钟、只写一个指挥官 + 一个备份、只写三条首查、写清升级条件与回滚命令、附状态消息模板）；角色四件套（指挥官 / 技术负责人 / 通讯负责人 / 记录员）；“先遏制、别急着清理”（隔离不断电，内存是证据）",
        escalation="SEV 分级按“用户能不能完成核心操作”定义；SEV-1（大范围加密或域管失陷或确认数据被盗）→ 全员响应，通知 Noah + 外部顾问（法务 / 保险 / 通道方按实际映射）；密钥疑似泄露 → 立即轮换（Create → Set → Test → Finish，新旧共存，金丝雀先行，留 24–48 小时观察期再吊销旧密钥）",
    ),
)


def get_agent(agent_id: str) -> Optional[AgentDefinition]:
    for agent in AGENTS:
        if agent.id == agent_id:
            return agent
    return None


def roster_summary(defense=None) -> list[dict]:
    """指挥台名册视图的静态定义部分（状态、成本、失败日志等动态字段
    未接通，页面上诚实标“未接通”，不在此伪造）。

    2026-12-08 超脑 Phase 1 A4：传入 DefenseEngine 实例（defense 参数）
    时，只有 agent-security 一项接真实数据（状态来自防御器的实测快照）；
    其余 8 个没有数据源，继续诚实标“未接通”。不传 defense 时行为与
    原来完全一致（全员“未接通”）。"""
    rows = []
    for a in AGENTS:
        row = {
            "id": a.id, "name": a.name, "duty": a.duty,
            "governance_line": a.governance_line,
            "highest_risk_action": a.highest_risk_action,
            "tools": list(a.tools),
            "tools_excluded": list(a.tools_excluded),
            "status": "未接通", "cost": "未接通", "failure_log": "未接通",
        }
        if defense is not None and a.id == "agent-security":
            snapshot = security_agent_status(defense)
            row["status"] = "已接通（防御器实时数据）"
            row["defense_snapshot"] = snapshot
        rows.append(row)
    return rows


def security_agent_status(defense) -> dict:
    """安全守护子智能体的真实状态：直接取 DefenseEngine 的实测快照。

    参数 defense 是 server/app/superbrain/defense.py 的 DefenseEngine
    实例（只要求它有 status_snapshot() 方法，不在此 import 超脑模块，
    避免 Guardian 依赖超脑）。快照里只有计数与风险榜摘要，不含密钥。"""
    snapshot = defense.status_snapshot()
    return {
        "connected": True,
        "source": snapshot.get("source", "superbrain-defense"),
        "active_ip_bans": snapshot.get("active_ip_bans"),
        "active_account_locks": snapshot.get("active_account_locks"),
        "manual_review_pending": snapshot.get("manual_review_pending"),
        "risk_top": snapshot.get("risk_top"),
        "events_recorded": snapshot.get("events_recorded"),
        "at": snapshot.get("at"),
    }
