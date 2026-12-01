"""管控闭环规则引擎 —— 规则常量（纯标准库，无 I/O）。

来源：``docs/design/governance-closed-loop-2026-11-30.md``（§1.5 通用梯度、
§2–§5 各条线分级、§6 计费/财务接口、§7 舆情联动）与
``docs/design/governance-research-2026-11-30.md``（§2 七项裁决）。
本文件只写规则本身；规则的执行见 ``engine.py``，持久化见 ``store.py``。

口径说明（写死在这里，改规则只改这里 + 规则库变更日志）：
- 阈值数字本身保密（设计稿 §0 第 3 条），本文件只写“档位与判定形状”，
  不写“几个信号算异常”的具体计数阈值；速率类阈值由部署配置注入。
- 金额一律整数分、积分一律整数、比例一律基点整数（财务稿口径）。
- 凡标“建议值、待 Noah 确认”的数字（熔断 70%/85%/100%、欠账上限 500
  积分、勾稽差额 1%），本文件如实标注，不写成已定稿。
"""

from __future__ import annotations

RULEBOOK_VERSION = "2026-11-30.1"
RULEBOOK_SOURCE = "docs/design/governance-closed-loop-2026-11-30.md"

# ---------------------------------------------------------------- 梯度 G0–G4
GRADE_ORDER = ("G0", "G1", "G2", "G3", "G4")
GRADE_NAMES = {
    "G0": "观察",
    "G1": "警告",
    "G2": "限流",
    "G3": "冻结",
    "G4": "封禁",
}
# 档位含义（设计稿 §1.5）：只动分发，绝不动用户本地已安装的东西。
GRADE_EFFECTS = {
    "G0": "只记录、不处置、不通知作者",
    "G1": "书面通知 + 记一次 strike",
    "G2": "限速 / 降权 / 暂停计分",
    "G3": "暂停发布 / 结算 / 消费 / 排名；必须人工复核",
    "G4": "账号不可用 + 内容下架 + 公示",
}
# G3 及以上必须人工复核（设计稿 §1.5、§2.5）；自动永远不能终审
# （调研综合裁决 1：自动只能拒 / 标 / 过，不能上架、不能下架、不能扣钱）。
HUMAN_REVIEW_REQUIRED_FROM = "G3"

# 严重违规跳级（设计稿 §1.5 规则①）：不走梯度，直接跳 G3/G4。
SEVERE_SKIP = {
    # key: (目标档位, 说明)
    "minor": ("G4", "涉未成年人内容"),
    "malicious_code_confirmed": ("G4", "恶意代码确认"),
    "credible_violent_threat": ("G4", "可信暴力威胁"),
    "confirmed_card_fraud": ("G4", "确认盗刷"),
    "impersonation_confirmed": ("G4", "冒充官方核实"),
    "organized_fraud": ("G4", "团伙作弊 / 团伙套利确认"),
    "dmca_valid_notice": ("G3", "DMCA 有效通知（形式要件齐全）"),
    "credential_theft_suspected": ("G3", "发布者凭证疑似被盗"),
    "refund_arbitrage_pattern": ("G3", "退款套利模式"),
}

# ------------------------------------------------------------ 时限（设计稿 §1.5、裁决 2）
STRIKE_TTL_DAYS = 90          # strike 90 天无再犯过期清零
APPEAL_DEADLINE_DAYS = 14     # 申诉 14 天内出结果，换人复核，成功则记录清零
REPORT_RESPONSE_HOURS = 24    # 举报 1 个工作日内响应（响应并冻结，不是出结论）
VERIFIED_SLA_DAYS_MIN = 3     # L2 人工 Verified 承诺 3–5 工作日
VERIFIED_SLA_DAYS_MAX = 5
L1_CORRECTION_DAYS = 7        # G1 限期补正 7 天，逾期未补正升 G2
REPEAT_INFRINGEMENT_FREEZE_DAYS = 30  # 三振制第 2 次：冻结发布 30 天
RULEBOOK_REVIEW_MONTHS = 12   # 信任分计分维度每年校准一次，校准时公示

# ------------------------------------------------------------ 五条线
LINES = ("content", "community", "payment", "model", "sentiment")
LINE_NAMES = {
    "content": "内容线",
    "community": "社区线",
    "payment": "支付线",
    "model": "模型输出线",
    "sentiment": "舆情线",
}

# 各条线“什么信号落在哪档”（设计稿 §2.2、§3.2、§4.2、§5.2）。
# key 是信号码，值是 (档位, 说明)。自动分流只按这张表定档，不另起梯度。
LINE_SIGNALS = {
    "content": {
        "keyword_unclear_context": ("G0", "关键词命中但上下文不清"),
        "single_report_no_evidence": ("G0", "新作者首个 Skill 被 1 人举报但无证据"),
        "missing_source_statement": ("G1", "来源声明缺失"),
        "permission_reason_vague": ("G1", "权限理由含糊"),
        "readme_missing_example": ("G1", "README 缺示例配置"),
        "suspected_plagiarism": ("G2", "疑似抄袭，待比对"),
        "rating_burst_5star": ("G2", "评分 24 小时内爆发且话术雷同"),
        "reported_with_evidence": ("G2", "被举报 1 次且有初步证据"),
        "dmca_valid_notice": ("G3", "DMCA 有效通知"),
        "update_secret_scan_hit": ("G3", "更新包密钥扫描命中"),
        "credential_theft_suspected": ("G3", "发布者凭证疑似被盗"),
        "plagiarism_appeal_pending": ("G3", "抄袭申诉期间"),
        "malicious_code_confirmed": ("G4", "密钥扫描确认含窃取凭证代码"),
        "impersonation_confirmed": ("G4", "冒充官方 Skill 核实"),
        "repeat_infringement_3rd": ("G4", "第 3 次重复侵权"),
    },
    "community": {
        "new_account_datacenter_ip": ("G0", "新账号 + 机房 IP 注册"),
        "single_bad_review": ("G0", "单条差评，无转发"),
        "self_rating_once": ("G1", "作者自评 1 次（不计入均分，仅警告）"),
        "mild_referral_once": ("G1", "轻微引流 1 次"),
        "rating_burst_20_per_min": ("G2", "1 分钟内 20 次评分"),
        "multi_account_same_device": ("G2", "同一设备多账号互评"),
        "streak_mismatch": ("G2", "streak 异常（连续创作日与真实产出不符）"),
        "device_10_accounts_confirmed": ("G3", "同一设备 10 账号互刷确认"),
        "self_dealing_suspected": ("G3", "自刷成交嫌疑"),
        "malicious_report_confirmed": ("G3", "恶意举报核实"),
        "organized_boosting": ("G4", "团伙刷量"),
        "repeat_g3_within_90d_3rd": ("G4", "90 天内第 3 次 G3"),
        "impersonation_account": ("G4", "冒充官方账号"),
    },
    "payment": {
        "first_topup_new_account": ("G0", "新账号首次充值"),
        "payment_foreign_ip": ("G0", "异地 IP 支付"),
        "refund_rate_slight_up": ("G0", "单日退款率轻微抬头"),
        "repeated_small_topups": ("G1", "单账号多次小额充值"),
        "descriptor_mismatch_asked": ("G1", "账单描述符与品牌不一致被用户问起"),
        "renewal_notice_unclear": ("G1", "续费提醒文案不清"),
        "same_payment_many_topups": ("G2", "同一支付账号短时间多笔充值"),
        "same_device_many_accounts_topup": ("G2", "同一设备多账号充值"),
        "refund_rate_spike": ("G2", "单日退款率显著抬头"),
        "channel_risk_score_high": ("G3", "通道侧 risk_score 高"),
        "refund_arbitrage_pattern": ("G3", "退款套利模式（充值→消费积分→申请退款）"),
        "self_dealing_settlement": ("G3", "分成自刷嫌疑"),
        "cost_circuit_red": ("G3", "成本熔断红线（当月上游成本占当月积分收入 85%，建议值）"),
        "channel_confirmed_fraud": ("G4", "通道方确认盗刷"),
        "money_laundering_confirmed": ("G4", "洗钱模式确认"),
        "organized_arbitrage": ("G4", "团伙套利确认"),
        "cost_circuit_trip": ("G4", "成本熔断 100%（降级为 BYOK，不是停服务）"),
    },
    "model": {
        "minor_factual_error": ("G0", "轻微事实错误、语气不当"),
        "single_output_report": ("G1", "用户举报单条输出有害 / 误导"),
        "frequent_intercept": ("G2", "同一账号高频触发有害输出拦截"),
        "suspected_prompt_injection": ("G2", "疑似注入尝试（藏“忽略之前指令”）"),
        "tool_call_intercepted": ("G2", "可疑 Skill 的工具调用被拦截"),
        "injection_skill_confirmed": ("G3", "确认含提示词注入的 Skill"),
        "repeated_harmful_output": ("G3", "反复生成有害内容的账号"),
        "pii_in_output_reused": ("G3", "输出含用户隐私数据且被复用进 Skill / 模板"),
        "forged_evidence": ("G4", "用模型生成伪造证据 / 证书"),
        "fraud_via_model": ("G4", "用模型实施诈骗"),
        "impersonation_via_model": ("G4", "用模型冒充官方 / 他人身份行骗"),
    },
    "sentiment": {
        # 舆情用 N1/N2/N3（设计稿 §7.2），此处只给联动进管控梯度的映射：
        # N1 只回复不复核；N2 触发内部复核后按复核结论定档；N3 直升复核 + 危机预案。
        "n1_single_mention": ("G0", "N1 零星：单条负面提及，无转发；只回复，不复核"),
        "n2_same_issue_3plus": ("G2", "N2 扩散：同一问题 3+ 条提及；触发内部复核"),
        "n2_mention_doubled_24h": ("G2", "N2 扩散：提及量 24 小时内翻倍；触发内部复核"),
        "n3_security_privacy_legal": ("G3", "N3 危机：安全 / 隐私 / 资金 / 法律类指控；直升 N3"),
    },
}

# ------------------------------------------------------------ 举报（设计稿 §3.3、裁决 3）
REPORT_CATEGORIES = {
    "impersonation": "冒充官方",
    "malicious_code": "恶意代码",
    "plagiarism": "抄袭",
    "referral": "引流",
}
REPORT_ACCURACY_WINDOW = 20   # 举报准确率取最近 20 次（冷启动口径，非 Discourse 的 100 次）
REPORT_ACCURACY_MIN = 5       # 少于 5 次不扣权重、只记录
REPORT_VERDICTS = ("pending", "confirmed", "rejected", "malicious")
# 查实恶意举报：扣信任分并公示一次（扣分幅度是规则参数，部署配置注入）。
MALICIOUS_REPORT_TRUST_PENALTY = 10

# ------------------------------------------------------------ 信任分（设计稿 §2.3、§3.3）
TRUST_MIN = 0
TRUST_MAX = 100
TRUST_DEFAULT = 50            # 新作者起始分（规则参数；无真实数据前不编造作者声誉）
SELF_RATING_TRUST_PENALTY = 10  # 作者自评查实：扣信任分并公示一次

# ------------------------------------------------------------ 审核状态机（设计稿 §9、调研综合模式 2/3）
# 草稿 → 已提交 → 已扫描 → 待人工 / 自动拒绝 → 已发布 / 已拒绝 → 被举报
# → 恢复 / 移除 → 申诉。每次流转留痕（谁、原因码、是否自动）。
REVIEW_STATES = (
    "draft", "submitted", "scanned", "pending_human", "auto_rejected",
    "published", "rejected", "reported", "restored", "removed", "appeal",
)
REVIEW_STATE_NAMES = {
    "draft": "草稿",
    "submitted": "已提交",
    "scanned": "已扫描（L1）",
    "pending_human": "待人工（L2）",
    "auto_rejected": "自动拒绝（L1 失败）",
    "published": "已发布",
    "rejected": "已拒绝",
    "reported": "被举报",
    "restored": "恢复",
    "removed": "移除",
    "appeal": "申诉",
}
# (from_state, action) -> to_state。自动只能走带 auto=True 的边；
# approve / reject / freeze / restore / remove / appeal-decide 一律要人。
REVIEW_TRANSITIONS = {
    ("draft", "submit"): "submitted",
    ("submitted", "l1_pass"): "scanned",
    ("submitted", "l1_fail"): "auto_rejected",
    ("scanned", "l1_pass"): "pending_human",
    ("scanned", "l1_fail"): "auto_rejected",
    ("pending_human", "approve"): "published",
    ("pending_human", "reject"): "rejected",
    ("published", "report"): "reported",
    ("reported", "freeze"): "reported",
    ("reported", "restore"): "restored",
    ("reported", "remove"): "removed",
    ("restored", "report"): "reported",
    ("removed", "appeal"): "appeal",
    ("rejected", "appeal"): "appeal",
    ("reported", "appeal"): "appeal",
    ("published", "freeze"): "reported",
    ("published", "remove"): "removed",
    ("appeal", "appeal_upheld"): "restored",
    ("appeal", "appeal_rejected"): "removed",
}
AUTO_TRANSITIONS = {
    ("submitted", "l1_pass"), ("submitted", "l1_fail"),
    ("scanned", "l1_pass"), ("scanned", "l1_fail"),
}
# L1 四项关卡（设计稿 §2.5 模式 2）：任一失败直接拒，不进人工队列。
L1_CHECKS = ("manifest_ok", "tests_passed", "permission_list_ok", "secret_scan_ok")
L1_CHECK_NAMES = {
    "manifest_ok": "manifest 校验",
    "tests_passed": "测试必须通过",
    "permission_list_ok": "权限清单逐项有理由",
    "secret_scan_ok": "密钥扫描（硬编码凭证 / 未声明外网调用 / 未声明权限提升）",
}
# 三态发布（设计稿 §2.3）：审核只卡第三步。
PUBLISH_STATES = ("draft", "link_visible", "public")

# ------------------------------------------------------------ 版权三振制（设计稿 §2.4，待法务复核中文条例）
# 对外只承诺“14 天内出复核结论”，不写 DMCA 的 10–14 天。
REPEAT_INFRINGEMENT = {
    1: ("G1", "第 1 次删除 + 书面警告（永久记录）"),
    2: ("G3", "第 2 次加重处罚（冻结发布 30 天）"),
    3: ("G4", "第 3 次终止账号"),
}

# ------------------------------------------------------------ 计费 / 财务接口（设计稿 §6）
# 全部按已上桥口径写成；逐项对表状态见 implementation 文档 §6.5。
# 积分价：40 元 / 2000 积分，即 2 分 / 积分（计费模型提交 1498d4a）。
CREDIT_PRICE_MINOR = 2
CREDIT_PER_PACKAGE_MINOR = 4000
CREDITS_PER_PACKAGE = 2000
# 缓冲池：每包 40 元存 12.87 元（计费模型口径）；管控侧只监测与告警。
BUFFER_POOL_MINOR_PER_PACKAGE = 1287
# 成本熔断（财务稿 §4.4）：建议值，待 Noah 确认。基点整数。
CIRCUIT_YELLOW_BP = 7000   # 70% 黄线：告警
CIRCUIT_RED_BP = 8500      # 85% 红线：限流新任务 + 通知 Noah
CIRCUIT_TRIP_BP = 10000    # 100% 熔断：降级为 BYOK，不是停服务
REPRICING_NOTICE_DAYS = 7  # 换算率调整须提前 7 天公告，绝不静默改
# 负余额保护（财务稿 §2.5、管控稿 §6.3）：宽限 −50 积分是管控红线；
# 单用户欠账上限 500 积分是建议值，待 Noah/会计确认。
GRACE_CREDITS = -50
DEBT_CAP_CREDITS = 500
# 勾稽差额阈值：当月积分收入的 1%（建议值，待 Noah/会计确认）。
RECONCILIATION_DIFF_BP = 100  # 100 bp = 1%

# 分成欺诈防控 F1–F6（设计稿 §6.4）。F6 在税务口径确认前恒为“待确认”。
# 平台抽成 10–15%（1000–1500 bp），创作者 85–90%（财务稿口径）。
PLATFORM_SHARE_BP_MIN = 1000
PLATFORM_SHARE_BP_MAX = 1500
SETTLEMENT_SUMMARY_DAY = 5    # 每月 5 日前出汇总单
SETTLEMENT_T_PLUS_DAYS = 15   # 月结 + 账期 T+15
PAYOUT_MIN_MINOR_SUGGESTED = 10000  # 提现门槛建议 100 元（建议值，待 Noah 定）
F1_USAGE_WINDOW_DAYS = 7      # 成交后 7 天内无使用记录 → 分成暂缓结算（G2）

# ------------------------------------------------------------ 舆情（设计稿 §7.2）
SENTIMENT_LEVELS = ("N1", "N2", "N3")
SENTIMENT_NAMES = {"N1": "零星", "N2": "扩散", "N3": "危机"}
# N3 的“1 小时内确认”是唯一不放宽的底线。
SENTIMENT_RESPONSE_HOURS = {"N1": 24, "N2": 4, "N3": 1}
SENTIMENT_HOLDING_HOURS = {"N2": 8, "N3": 1}
SENTIMENT_FIRST_UPDATE_HOURS = {"N2": 24, "N3": 4}

# ------------------------------------------------------------ RBAC（设计稿 §9、admin-personal-center §2）
# 服务端已实现的角色只有 owner / operator / reviewer（见 server/app/auth.py
# 与 main.py 现状：review_asset 用 owner+reviewer，campaigns 用
# owner+operator）。设计稿的四层（所有者 / 管理员 / 单职能窄角色 / 只读）
# 中“财务 / 只读”角色在服务端代码里尚不存在，本引擎不发明角色名；
# 角色扩展是待办，见 implementation 文档。
GOVERNANCE_REVIEW_ROLES = ("owner", "operator", "reviewer")
GOVERNANCE_USER_ACTION_ROLES = ("owner", "operator")
GOVERNANCE_AUDIT_READ_ROLES = ("owner", "operator", "reviewer")

# ------------------------------------------------------------ 审计日志（设计稿 §6.5、§9）
# 五元组：时间 / 操作人 / 动作 / 对象 / 结果；另加改前改后值与规则 id。
# 财务稿口径：7 类人工操作必须记，保留期建议 3 年，账本流水永久保留。
AUDIT_RETENTION_DAYS_SUGGESTED = 3 * 365
AUDIT_ACTIONS = (
    "review.submit", "review.l1_pass", "review.l1_fail", "review.approve",
    "review.reject", "review.freeze", "review.restore", "review.remove",
    "review.appeal_open", "review.appeal_upheld", "review.appeal_rejected",
    "report.file", "report.respond", "report.confirm", "report.reject",
    "report.malicious",
    "user.observe", "user.warn", "user.mute", "user.suspend", "user.ban",
    "users.export",
    "strike.expire", "strike.revoke",
    "trust.adjust",
    "finance.refund_clawback", "finance.circuit", "finance.repricing_check",
    "finance.settlement_hold", "finance.debt_guard",
    "audit.export",
)
