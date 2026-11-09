# TRAE、Cursor、Windsurf、Claude Code/Claude、GitHub Copilot 商业机制研究

以下结果均来自**实际访问官方公开页面**，访问日期统一为 **2026-11-07**；未用记忆、估算或第三方转载作为价格锚点。

## 口径说明

- **官方口径**：官方 pricing/docs/blog/terms/enterprise/program 页面直接披露。
- **多方交叉**：独立来源相互印证；本报告没有用它替代官方价格。
- **单一爆料**：仅媒体或第三方说法；不用于价格锚点。
- **无法核实**：公开页未披露、动态内容缺失或需登录账户。
- “存量/历史方案”与“当前新购方案”分开列示。“官方页未披露”不等于计划绝对不存在。

---

# 一、TRAE

## 1. 国际站当前个人方案

**证据等级：官方口径。** 国际站与中国站是不同价格、币种和计量体系，不能直接比较。

| 档位 | 价格与周期 | 包含用量及限制 |
|---|---|---|
| Free | US$0/月、US$0/年（[官方计费文档](https://docs.trae.ai/ide/new-plans-and-billing)，2026-11-07） | Dollar Usage 为有限额度；仅 Auto；代码补全 **5,000/月**（[国际定价页](https://www.trae.ai/pricing/)，2026-11-07）；云端并行任务 **2 个**（[官方计费文档](https://docs.trae.ai/ide/new-plans-and-billing)，2026-11-07） |
| Lite | US$8/月、US$80/年（[官方计费文档](https://docs.trae.ai/ide/new-plans-and-billing)，2026-11-07） | US$8 Dollar Usage/月、云端并行任务 **2 个**（同上，2026-11-07）；仅向文档列出的部分国家/地区开放 |
| Pro | US$20/月、US$200/年（[官方计费文档](https://docs.trae.ai/ide/new-plans-and-billing)，2026-11-07） | US$20 Dollar Usage/月、云端并行任务 **10 个**（同上，2026-11-07） |
| Pro+ | US$60/月、US$600/年（[官方计费文档](https://docs.trae.ai/ide/new-plans-and-billing)，2026-11-07） | US$60 Dollar Usage/月、云端并行任务 **15 个**（同上，2026-11-07） |
| Ultra | US$200/月、US$2,000/年（[官方计费文档](https://docs.trae.ai/ide/new-plans-and-billing)，2026-11-07） | US$200 Dollar Usage/月、云端并行任务 **20 个**（同上，2026-11-07）；含新模型抢先体验 |

**计量与超限**

- Dollar Usage 是美元计量的 Token 费用，不是固定请求数；公式为“Token 用量 × 对应模型刊例价”（[官方计费文档](https://docs.trae.ai/ide/new-plans-and-billing)，2026-11-07）。
- 额度耗尽后可开启 On-Demand Usage，继续按实际 Token 消耗累计费用，**每累计 US$3 扣费一次**（同上，2026-11-07）。
- Free 的 Dollar Usage 具体美元数、请求数均为**官方页未披露**。
- 国际定价页显示年付“Save **17%**”（[国际定价页](https://www.trae.ai/pricing/)，2026-11-07）；实际比较应以上表年付金额为准。
- 老用户限时按新版年订阅价 **5 折**购买；连续包月老用户可保价，例如原 Pro 继续按 **US$10/月**续费（[官方计费文档](https://docs.trae.ai/ide/new-plans-and-billing)，2026-11-07）。这是存量迁移政策，不是新客公开价。

## 2. 中国站个人方案

**证据等级：官方口径。** 中国站以“积分”计量，只有调用 TRAE 内置模型消耗积分，自定义模型不消耗（[中国站计费文档](https://docs.trae.cn/ide_plans-and-billing)，2026-11-07）。

| 档位 | 单月购买 | 连续包月 | 每月积分及并发 |
|---|---:|---:|---|
| Free | ¥0（[中国站定价页](https://www.trae.cn/pricing)，2026-11-07） | — | 每月登录赠送 **500 积分**、云端并行 **2 个**（[中国站计费文档](https://docs.trae.cn/ide_plans-and-billing)，2026-11-07） |
| Lite | ¥49/31 个自然日（[中国站计费文档](https://docs.trae.cn/ide_plans-and-billing)，2026-11-07） | ¥45；付费新用户首月 ¥39、次月恢复 ¥45（同上，2026-11-07） | **2,000 积分/月、2 个并行任务**（同上，2026-11-07） |
| Pro | ¥99/31 个自然日（同上，2026-11-07） | ¥89；付费新用户首月 ¥69、次月恢复 ¥89（同上，2026-11-07） | **4,000 积分/月、10 个并行任务**（同上，2026-11-07） |
| Pro+ | ¥239/31 个自然日（同上，2026-11-07） | ¥219（同上，2026-11-07） | **12,000 积分/月、10 个并行任务**（同上，2026-11-07） |
| Ultra | ¥699/31 个自然日（同上，2026-11-07） | ¥629（同上，2026-11-07） | **40,000 积分/月、20 个并行任务**（同上，2026-11-07） |

补充机制：

- 免费用户每日签到 **100 积分**，会员每日签到 **200 积分**；新用户注册另有一次性 **2,000 积分**、有效期 **31 个自然日**（[中国站计费文档](https://docs.trae.cn/ide_plans-and-billing)，2026-11-07）。
- 增购积分仅新版付费会员可买，免费用户不可买；价格为 **¥50/1,000 积分**，可选 **1,000 / 2,000 / 3,000 / 5,000 / 10,000 / 20,000 积分**，有效期 **31 个自然日**（同上，2026-11-07）。
- 营销卡片另显示 Lite“低至 **¥34**”、Pro+“低至 **¥167**”、Ultra“低至 **¥489**”（[中国站定价页](https://www.trae.cn/pricing)，2026-11-07）。这些数字与计费文档中的连续包月/首月口径未完全对齐，**最终应付金额需人工登录，未能核实**。
- 营销卡还写“会员签到多得 **3,000 积分**”（同上，2026-11-07），与文档的每日签到口径并存；是否有月度上限或活动差异，**官方公开文本未解释**。

## 3. 中国站企业版、教育版及超限

| 方案 | 公开价格 | 包含额度与关键能力 | 销售 CTA |
|---|---|---|---|
| 团队版 | ¥149/席/月，起购 **1 席**（[企业套餐文档](https://docs.trae.cn/enterprise_billing-overview-for-trae-enterprise)，2026-11-07） | 基础会话额度 ¥40/席/月、CUE **30M Tokens**、云端并行 **10 个**（同上，2026-11-07）；SSO、审计、企业沙箱等 | 中国站定价页导向火山引擎企业咨询（[中国站定价页](https://www.trae.cn/pricing)，2026-11-07） |
| 旗舰版 | ¥259/席/月，起购 **3 席**（[企业套餐文档](https://docs.trae.cn/enterprise_billing-overview-for-trae-enterprise)，2026-11-07） | 基础会话额度 ¥100/席/月、CUE 暂不限量、云端并行 **20 个**（同上，2026-11-07）；增加 OpenAPI、部门管理、命令黑名单、MCP/IP 白名单、专属域名等 | 同上 |
| 教育版 | 价格“详情请咨询销售”，起购 **1 席**（[教育版文档](https://docs.trae.cn/enterprise_education-edition)，2026-11-07） | 基础会话额度 ¥10/席/月、CUE **30M Tokens**、云端并行 **10 个**（同上，2026-11-07） | 预约销售；采购热线 **400-034-7888**（同上，2026-11-07） |

- 超额使用顺序：套餐内额度 → 加量包 → 按量计费。加量包档位为 **¥50 / ¥500 / ¥5,000**，有效期 **12 个月**；加量包用尽后默认转按量计费（[企业计费项](https://docs.trae.cn/enterprise_billing-items)，2026-11-07）。
- 按量计费按小时后付费；出账扣款失败导致欠费后，**2 小时**自动关停按量计费（同上，2026-11-07）。
- 企业内置模型的**套餐内基础会话用量**限时 **5 折**，活动截至 **2026-12-31 23:59（北京时间）**；超额会话用量不参与（[官方活动页](https://docs.trae.cn/enterprise_half-price-campaign-for-trae-built-in-models)，2026-11-07）。

## 4. 邀请、校园、大使及分销

| 项目 | 官方机制 | 未披露字段 |
|---|---|---|
| 当前邀请活动 | 活动期 **2026-09-07 00:00:00 至 2026-12-31 23:59:59（北京时间）**；邀请人通过专属链接邀请从未注册的新用户注册并登录，双方各得 **500 通用积分**；单个邀请人累计最高 **3,500 积分**；实时发放，积分 **31 天**有效（[官方活动规则](https://docs.trae.cn/ide_invite-new-users-to-earn-credits-for-traecode)，2026-11-07） | 积分不可转让、不可兑现金、不可开发票；多人分享同一新用户时的当前归因规则、宣传素材包均为**官方页未披露** |
| 国际站大使/校园/现金联盟 | **本次未找到官方公开计划** | 不应把第三方“TRAE Fellow”个人简介当作官方返利计划 |
| 中国站教育版 | 面向院校、教育主管单位及教育科研机构，销售报价，不是公开学生个人折扣（[教育版文档](https://docs.trae.cn/enterprise_education-edition)，2026-11-07） | 院校折扣率、付款周期为**官方页未披露** |

## 5. TRAE 国际官网 IA 与转化 CTA

**证据等级：官方口径；顶层菜单完整顺序为部分核实。**

| 层级 | 实际抓取内容 |
|---|---|
| 可公开验证的主要路径 | Sitemap 列出 `/ide`、`/solo`、`/work`、`/pricing`、`/blog`、`/download`，另有 `/login`、`/sign-up`（[官方 Sitemap](https://www.trae.ai/sitemap.xml)，2026-11-07）。这些可作为主要 IA 路径，但不等同于菜单实际排列 |
| 首页叙事顺序 | “Ship Faster with TRAE” → 项目控制、全开发周期、SOLO、多智能体 → “AI Development, From Idea to Delivery” → 用户评价 → “Privacy and Security” → “Get Started with TRAE / Try it for Free”（[国际官网](https://www.trae.ai/)，2026-11-07） |
| 首屏及下载 CTA | 公开浏览器快照出现 “Download TraeCode”“Download TraeWork”“TraeWork Web”；首页还直接链接 [TRAE Web](https://work.trae.ai/)（[国际官网](https://www.trae.ai/)，2026-11-07） |
| 底部转化 CTA | “Get Started with TRAE”“Try it for Free”（[国际官网](https://www.trae.ai/)，2026-11-07） |
| 定价 CTA | Free 为 “Get started”，付费档为 “Upgrade plan”（[国际定价页](https://www.trae.ai/pricing/)，2026-11-07） |

### TRAE 证据清单与原文短摘录

- **官方口径｜[国际计费文档](https://docs.trae.ai/ide/new-plans-and-billing)，2026-11-07**：“Dollar Usage…每次模型请求产生的 Token 费用均换算为美元”；“每累计 **$3** 扣费一次。”
- **官方口径｜[中国站计费文档](https://docs.trae.cn/ide_plans-and-billing)，2026-11-07**：“仅调用 TRAE 内置模型时会消耗积分；调用自定义模型不会消耗积分。”
- **官方口径｜[企业计费项](https://docs.trae.cn/enterprise_billing-items)，2026-11-07**：“TRAE 企业版包含三种计费项：席位费、按量计费、加量包。”
- **官方口径｜[邀请活动规则](https://docs.trae.cn/ide_invite-new-users-to-earn-credits-for-traecode)，2026-11-07**：“邀请人与被邀请人双方各得 **500 通用积分**。”
- **官方口径｜[国际官网](https://www.trae.ai/)，2026-11-07**：“Ship Faster with TRAE”；“Get Started with TRAE / Try it for Free。”

---

# 二、Cursor

## 1. 当前新客方案：The X Subscription

**证据等级：官方口径。** 当前方案不是旧的单纯 Cursor 月度额度体系，而是 Cursor、Grok 等共享的订阅。

| 档位 | 月付 | 年付 | 包含用量 |
|---|---:|---:|---|
| Free | US$0（[官方价格文档](https://cursor.com/help/account-and-billing/pricing)，2026-11-07） | — | Limited；Agent、Chat 等具体次数为**官方页未披露** |
| Plus | US$8/月（同上，2026-11-07） | US$80/年（同上，2026-11-07） | Base 周用量池；仅 Cursor 自有模型，不能用第三方模型 |
| Premium | US$30/月（同上，2026-11-07） | US$300/年（同上，2026-11-07） | **4× Plus**（同上，2026-11-07）；增加 Cloud Agents、Automations、Bugbot、第三方模型等 |
| Super | US$100/月（同上，2026-11-07） | US$1,000/年（同上，2026-11-07） | **15× Plus**（同上，2026-11-07） |
| Ultra | US$200/月（同上，2026-11-07） | US$2,000/年（同上，2026-11-07） | **50× Plus**（同上，2026-11-07） |
| Teams | US$30 / US$100 / US$200 每席每月（同上，2026-11-07） | 当前团队年价**官方页未披露** | 分别匹配对应席位档位 |
| Enterprise | Custom（[模型与价格文档](https://cursor.com/docs/models-and-pricing)，2026-11-07） | 年付、定制 | Grok/Cursor 汇总用量池；SCIM、审计日志、精细管理、发票结算；[联系销售](https://cursor.com/contact-sales) |

**计量、免费限制与超限**

- 付费档包含**每周**刷新的 Cursor 模型用量池，在 Cursor、Grok Bot 和 Grok 应用间共享；Base 池的绝对美元数或请求数为**官方页未披露**（[Usage and limits](https://cursor.com/help/models-and-usage/usage-limits)，2026-11-07）。
- 内含用量不结转；Prepaid credit 目前自购买起 **365 天**过期（同上，2026-11-07）。
- 用尽后可充值、等周重置或升级；Auto Top-up 默认关闭。关闭自动充值且无余额时，额外使用停止（[Usage-based charges](https://cursor.com/help/account-and-billing/overages)，2026-11-07）。
- Premium 及以上的第三方模型从第一次请求起即按 API 刊例价使用预付余额，不占 Cursor 模型周池（[模型与价格文档](https://cursor.com/docs/models-and-pricing)，2026-11-07）。
- Teams/Enterprise 的合格第三方模型请求另收 Cursor Token Rate：**US$0.25/百万 tokens**（[Usage and limits](https://cursor.com/help/models-and-usage/usage-limits)，2026-11-07）。
- 官方邀请 FAQ 称年付有 **20%** 折扣（[Referral program](https://cursor.com/help/account-and-billing/referral-program)，2026-11-07）；实际价格锚点仍应使用上表列出的年付金额。

## 2. 存量 Cursor 方案

仅供既有订阅者，非当前新客价：

- Hobby：Free；Start（印度）：**₹649/月、含税**；Pro：**US$20/月**；Pro+：**US$60/月**；Ultra：**US$200/月**；Teams Standard：**US$40/用户/月**；Teams Premium：**US$120/用户/月**（[官方价格文档](https://cursor.com/help/account-and-billing/pricing)，2026-11-07）。
- 存量方案使用两个**月度**用量池；超额可开 on-demand，按 API 费率后付。旧 request-based 方案的 Max Mode 为模型 API 费率加 **20%**（[Usage and limits](https://cursor.com/help/models-and-usage/usage-limits)，2026-11-07）。

## 3. 大使、校园、邀请及渠道

| 项目 | 资格、奖励与素材 | 结算/归因 |
|---|---|---|
| Cursor Ambassadors | 至少 **18 岁**，申请并同意行为准则，参与论坛管理、meetup、hackathon 等；官方称每周审核，通常 **2–3 周**回复（[Ambassadors](https://cursor.com/ambassadors)，2026-11-07）。福利含免费 Cursor credits、新功能 nightly、活动经费、论坛徽章、stickers、merch、私有 Slack；credit 数额为**官方页未披露** | 无现金比例、归因期或佣金结算披露；属于社区支持而非公开销售佣金 |
| Campus Leads | 当前大学生，承诺 **5 小时/周**；福利含旧金山启动行程、活动经费、定制周边、一次黑客松差旅报销及 **6 个月 Cursor Ultra**；页面称申请将在 **1 月**再开放（[Campus Leads](https://cursor.com/campus-leads)，2026-11-07） | 无现金报酬或销售归因披露 |
| 学生优惠 | 已停止 legacy student discount 的新注册；已兑换者保留当前价格至到期。学生可通过校园/线上活动取得折扣或 credits（[官方公告](https://forum.cursor.com/t/new-campus-community-launches/164026)、[学生页](https://cursor.com/students)，2026-11-07） | 不再是可公开核验的固定学生价 |
| Cursor 原推荐返利 | 已关闭，新邀请和新奖励均停止；旧 referral links 不再给新客折扣，已赚取 credits 可继续按原规则使用（[官方 Referral 文档](https://cursor.com/help/account-and-billing/referral-program)，2026-11-07） | 官方论坛称关闭日为 **2026-07-23**（[官方支持回复](https://forum.cursor.com/t/is-the-cursor-referral-discount-program-over-will-there-be-future-referral-campaigns/166990/9)，2026-11-07） |
| Grok Bot 独立邀请 | 不是 Cursor 原推荐计划。逐步开放给美国网页付费、购买已满 **7 天**的个人 Premium/Super/Ultra 用户；被邀请人获 **2 周** Grok Bot；邀请人在好友首次付款后 **7 天**记录一次 usage reset，reset 有效 **6 个月**（[官方 Referral 文档](https://cursor.com/help/account-and-billing/referral-program)，2026-11-07） | 非现金；账户是否已开放需人工登录，未能核实；邀请人数上限为**官方页未披露** |
| 经销商 | 官方定价 FAQ 明确表示订阅仅由 X Subscription Corp. 直接销售，未授权经销商或第三方卖家（[Cursor Pricing](https://cursor.com/pricing)，2026-11-07） | 不应把第三方低价key视为授权分销 |

### Cursor 证据清单与原文短摘录

- **官方口径｜[Pricing and plans](https://cursor.com/help/account-and-billing/pricing)，2026-11-07**：“New customers choose a plan on The X Subscription… legacy Cursor plan… keeps working.”
- **官方口径｜[Usage and limits](https://cursor.com/help/models-and-usage/usage-limits)，2026-11-07**：“keep working from your prepaid credit, wait for your weekly pool to reset, or upgrade.”
- **官方口径｜[Ambassadors](https://cursor.com/ambassadors)，2026-11-07**：“Free Cursor credits for personal usage”“Funding to cover costs for community meetups.”
- **官方口径｜[Referral program](https://cursor.com/help/account-and-billing/referral-program)，2026-11-07**：“New referral invites and referral rewards are no longer available.”
- **官方口径｜[Campus Leads](https://cursor.com/campus-leads)，2026-11-07**：“Access to **6 months of Cursor Ultra**.”

---

# 三、Windsurf

## 1. 当前公开价格与计量

**证据等级：官方口径。**

| 档位 | 当前价格 | 用量与超限 |
|---|---:|---|
| Free | US$0/月（[Windsurf Pricing](https://windsurf.com/pricing)，2026-11-07） | Light 日/周 quota；达到限制后等下一次日或周重置（[Quota 文档](https://docs.windsurf.com/windsurf/accounts/quota)，2026-11-07）；具体美元数、请求数为**官方页未披露** |
| Pro | US$20/月（[Windsurf Pricing](https://windsurf.com/pricing)，2026-11-07） | Standard 日/周 quota；可购 extra usage |
| Max | US$200/月（同上，2026-11-07） | Heavy 日/周 quota；可购 extra usage |
| Teams | US$40/用户/月（同上，2026-11-07） | Standard；集中计费、管理分析、优先支持 |
| Enterprise | “Let’s talk”，定制价（同上，2026-11-07） | ACU 计量，合同决定额度与价格 |

当前计量要点：

- 2026 年 3 月后，self-serve 方案由 credits 改为**日/周 token 成本预算**；不同模型 token 单价不同，免费模型不占 quota（[Quota 文档](https://docs.windsurf.com/windsurf/accounts/quota)，2026-11-07）。
- Pro、Teams、Max 超额后按所用模型 API 刊例价购买 extra usage；快速/优先配置会提高费用（同上，2026-11-07）。
- Free 有无限 inline edits 和 Tab Completions，但 Agent quota 为 Light、模型有限（[官方价格改版博客](https://windsurf.com/blog/windsurf-pricing-plans)，2026-11-07）。
- 官方仅给付费档估算值而非保证：Pro/Teams 每日 Premium Plus **7–27 条**、Premium **8–101 条**、轻量模型 **47–190 条**；Max 分别为 **42–170 / 47–631 / 291–1,190 条**，另有每周上限（同上，2026-11-07）。
- 当前新购年付价格及年付折扣为**官方页未披露**。

## 2. 存量价格与学生优惠

- 原 Pro **US$15/月**、原 Teams **US$30/席/月**的既有订阅者可无限期保价；迁移时既有付费用户增加 **7 天**免费使用期（[Quota 文档](https://docs.windsurf.com/windsurf/accounts/quota)，2026-11-07）。这不是当前新客价。
- 学生页面公开“使用 .edu 邮箱可获 Pro 超过 **50% off**”（[Windsurf for Students](https://windsurf.com/editor/students)，2026-11-07）；具体折后美元价为**官方页未披露**。
- 学生条款：优惠最长连续 **12 个月**；可通过重新验证最多激活 **3 个额外优惠期**，达到上限后自动转全价月付 Pro（[学生条款](https://windsurf.com/student-terms-and-conditions)，2026-11-07）。

## 3. 邀请、AI Fellows 与企业版

| 项目 | 官方机制 | 缺口/注意事项 |
|---|---|---|
| 当前推荐奖励 | 定价页写“Refer a friend to a paid plan to earn **US$10 in extra usage**”（[Windsurf Pricing](https://windsurf.com/pricing)，2026-11-07） | 被邀请人当前奖励、邀请上限、确定归因期为**官方页未披露** |
| 推荐资格与转换 | 邀请人须为 active paid 且被官方接受；被邀请人须是此前未注册的新用户，并通过专属链接注册付费 Pro 或更高档（[Referral Terms](https://windsurf.com/refer/terms-of-service)，2026-11-07） | 条款只举例“例如 **30 天**”，不是明确承诺的归因期，不能按 30 天引用 |
| 奖励结算 | 提供专属 link/code；条款称奖励不可转让、不可兑现金，欺诈、退款、拒付或取消可 clawback（同上，2026-11-07） | 条款仍使用 Flex Credits 名称，与当前“extra usage”命名存在口径差异 |
| 历史邀请机制 | 旧官方博客曾写邀请双方各得 **500 flex credits**、成功邀请人数无上限（[Wave 4 官方博客](https://windsurf.com/blog/windsurf-wave-4)，2026-11-07） | 属于历史规则，不作为当前奖励锚点 |
| AI Fellows | 学生通过 talks、workshops、events 将 Windsurf 带到校园；可另申请黑客松赞助（[学生页](https://windsurf.com/editor/students)，2026-11-07） | 现金、学分、API credit 数额、任期和归因均为**官方页未披露** |
| Enterprise | 新企业方案按 ACU：本地 agent 主要按推理 token，云 agent 还包含 compute、VM 等；合同决定包含 ACU（[Plans and Usage](https://docs.windsurf.com/windsurf/accounts/usage)，2026-11-07）。 pricing 列 SSO、RBAC、volume discounts、hybrid deployment、account management | 公开销售表单位于 [Contact Enterprise](https://windsurf.com/contact/enterprise)；折扣门槛、ACU 单价为**官方页未披露** |
| 现金联盟/公开分销 | **本次未找到官方公开计划** | 推荐奖励是用量，不应写成现金佣金 |

### Windsurf 证据清单与原文短摘录

- **官方口径｜[Quota 文档](https://docs.windsurf.com/windsurf/accounts/quota)，2026-11-07**：“Free: Wait until your next daily or weekly reset”；“Pro, Teams, or Max: Purchase extra usage.”
- **官方口径｜[学生页](https://windsurf.com/editor/students)，2026-11-07**：“Sign up with a .edu email to get over **50% off** on a Pro subscription.”
- **官方口径｜[Referral Terms](https://windsurf.com/refer/terms-of-service)，2026-11-07**：“Referral rewards are non-transferable and cannot be redeemed for cash.”
- **官方口径｜[Plans and Usage](https://docs.windsurf.com/windsurf/accounts/usage)，2026-11-07**：“The exact number of ACUs included depends on your contract.”

---

# 四、Claude Code / Claude

## 1. 含 Claude Code 的订阅价格

**证据等级：官方口径。** Claude Free 不含 Claude Code；最低含 Code 的个人档为 Pro（[Claude Pricing](https://claude.com/pricing)，2026-11-07）。

| 档位 | 价格与周期 | Claude Code/用量 |
|---|---|---|
| Free | US$0（[Claude Pricing](https://claude.com/pricing)，2026-11-07） | 不含 Claude Code；Claude 本身在每 **5 小时**及每周窗口有限量（同上，2026-11-07） |
| Pro | 月付 US$20；年付折合 US$17/月、预付 US$200（同上，2026-11-07） | 含 Claude Code；用量高于 Free，Claude 与 Code 共享限制 |
| Max | US$100/月（同上，2026-11-07） | **5× Pro** 的五小时及每周用量；另含 **US$100/月 Claude Platform API credits**（同上，2026-11-07） |
| Ultra | US$200/月（同上，2026-11-07） | **10× Pro** 每周用量；经核验账户无 **5 小时**限制；含 **US$200/月 API credits**（同上，2026-11-07） |
| Team Standard | 年付 US$20/席/月；月付 US$25/席/月（同上，2026-11-07） | Team 面向 **2–150 人**（同上，2026-11-07）；含 Claude Code |
| Team Premium | 年付 US$100/席/月；月付 US$125/席/月（同上，2026-11-07） | **5× Standard** 用量（同上，2026-11-07）；Team 另有最高 **US$500/月 pooled API credits**（同上，2026-11-07） |
| Enterprise | US$20/席/月、年付，至少 **20 席**，另按 API 费率计使用费（同上，2026-11-07） | Claude Code、SCIM、RBAC、审计、Compliance API、数据保留、IP allowlist、HIPAA-ready 等 |

**重要额度边界**

- Max/Ultra/Team 的“每月 API credits”用于 Claude Platform，**不能拿来支付 Claude、Claude Code 或 Cowork 的 usage credits**（[Usage credits 文档](https://support.claude.com/en/articles/12429409-manage-usage-credits-for-paid-claude-plans)，2026-11-07）。
- Pro/Max/Ultra 超额可启用 usage credits，按标准 API 费率继续，直到月度支出上限或余额耗尽；关闭后则等待五小时/每周重置（同上，2026-11-07）。
- Team 可预购 extra usage；Enterprise 在每月末按实际超额用量结算，均按标准 API 费率（[Team/Enterprise Extra Usage](https://support.claude.com/en/articles/12005970-extra-usage-for-team-and-enterprise-plans)，2026-11-07）。
- API key 登录 Claude Code 是按 token 后付，没有订阅式硬上限；企业席位则显示重置时间，可换轻量模型或经组织允许使用 API key（[Models, usage, and limits](https://support.claude.com/en/articles/14552983-models-usage-and-limits-in-claude-code)，2026-11-07）。
- 当前帮助页写明：**2026-12-07 起**购买的个人 usage credits 通常 **12 个月**过期，此前购买不过期；部分地区例外（[Usage credits 文档](https://support.claude.com/en/articles/12429409-manage-usage-credits-for-paid-claude-plans)，2026-11-07）。这是未来生效规则，不应倒写成当前已生效。

## 2. 企业销售与教育优惠

- Enterprise 可自助购买；复杂部署、**500+ 席位**或 BAA 等需求才建议直接联系销售，也可先与 buying agent 获取报价（[Contact sales](https://claude.com/contact-sales)，2026-11-07）。
- Education plan 面向全校学生、教职工，官方只写“discounted rates”及专用 API credits，未公开折扣率（[Claude Pricing](https://claude.com/pricing)、[教育销售页](https://claude.com/contact-sales/education-plan)，2026-11-07）。

## 3. Guest Pass、校园、大使与伙伴分销

| 项目 | 资格、奖励、素材与结算 | 缺口 |
|---|---|---|
| Claude Code / Cowork Guest Pass | 当前为符合条件的 Pro、Max 用户，数量有限且有有效期；被邀请人须无既往 Claude 付费订阅，获得 **7 天 Pro**（含 Code、Cowork），需填支付信息，未取消则自动转付费（[Guest Passes](https://support.claude.com/en/articles/13456702-claude-code-and-cowork-guest-passes)，2026-11-07） | 每账户 pass 数、具体有效期需人工登录，未能核实 |
| Guest Pass 邀请人奖励 | 某些 offer 会在被邀请人转付费后给邀请人指定金额 overage credits；专属帮助页称 credits 自发发起 **1 年**过期，邀请人降 Free 后失效（同上，2026-11-07） | 金额并非统一公开；属定向 offer，不是所有 Pro/Max 用户固定收益 |
| 通用促销 credit 条款 | 推荐奖励在被邀请人成为付费用户时产生，而非试用时；credit 只抵 usage charges，不抵订阅费、席位费或税，无现金价值、不可转让；未注明日期时默认 **90 天**过期（[Promotional Credit Terms](https://www.anthropic.com/legal/promotion-credit-terms)，2026-11-07） | 与特定活动规则需一起读，不能用通用 **90 天**覆盖 Guest Pass 专属规则 |
| Claude Community Ambassadors | 全球申请，不要求职业开发者头衔，但需 Claude Code/Cowork 实践和社区经历；提供活动经费、每月 API credits、ready-to-use content、swag、官方渠道推广、预发布功能（[Community Ambassadors](https://claude.com/community/ambassadors)，2026-11-07） | 官方明确“不包括直接付款”；API credit 数额为**官方页未披露** |
| 当前学年 Campus | 本科 Builder Club、硕士 Campus Conversations、博士/博后 Science workshops 均写 **US$3,600 cash stipend**；须 **18+** 且在求学国家有工作授权；项目期 **2026 年 9 月至 2027 年 6 月**，申请期 **9 月 1–12 日**（[Claude Campus Program](https://claude.com/programs/campus)，2026-11-07） | 津贴支付时间、方式及税务口径为**官方页未披露** |
| 旧 Campus 页面 | 仍可访问的旧页写 **US$1,750**、税前、**10 周**项目（[Anthropic Campus 旧页](https://www.anthropic.com/campus)，2026-11-07） | 与当前学年页不同；本报告以带明确 **2026–2027** 学年信息的新页为当前锚点，并保留冲突 |
| Claude Partner Network | Services Track：Select 要求至少 **10** 名活跃认证人员、过去 **12 个月**至少 **2 个**生产客户、**1 个**公开案例；Preferred 为 **100 / 15 / 3**；Global Premier 为 **1,000** 名认证人员、**100** 个生产客户、覆盖至少 **3 个区域**及 **15 个**公开案例（[官方伙伴公告](https://www.anthropic.com/news/services-track-partner-hub)，2026-11-07） | referral credit 的比例、金额、结算周期和归因期为**官方页未披露** |
| 伙伴奖励与素材 | 新生意通过 referral credit 和 deal protection 单独奖励；官方投入 **US$100 million**用于培训、技术支持、共享营销（同上，2026-11-07）；[Partner Network](https://claude.com/partners) 提供申请、认证、Partner Hub、模板和 playbooks | 不能把伙伴投入总额写成单个伙伴可获佣金 |
| 开放现金 affiliate | 除上述定向 Guest Pass 和 Partner Network 外，**本次未找到官方公开计划** | 第三方“Claude 高比例联盟”不作为证据 |

### Claude 证据清单与原文短摘录

- **官方口径｜[Claude Pricing](https://claude.com/pricing)，2026-11-07**：“Claude Code is included in all paid plans”；“It shares the same usage limits as the rest of your plan.”
- **官方口径｜[Usage credits](https://support.claude.com/en/articles/12429409-manage-usage-credits-for-paid-claude-plans)，2026-11-07**：“Monthly API credits don’t apply to usage credits in Claude, Claude Code, or Claude Cowork.”
- **官方口径｜[Guest Passes](https://support.claude.com/en/articles/13456702-claude-code-and-cowork-guest-passes)，2026-11-07**：“Sometimes guest passes will result in you receiving a specified amount of overage credits.”
- **官方口径｜[Community Ambassadors](https://claude.com/community/ambassadors)，2026-11-07**：“The program doesn't include direct payment.”
- **官方口径｜[Partner Network 公告](https://www.anthropic.com/news/services-track-partner-hub)，2026-11-07**：“Sending new business to Anthropic is rewarded… through referral credit and deal protection.”

---

# 五、GitHub Copilot

## 1. 当前个人、组织与企业价格

**证据等级：官方口径。** 当前以 GitHub AI Credits 计量，**1 AI credit = US$0.01**（[个人计费文档](https://docs.github.com/en/copilot/concepts/billing-and-usage/individuals/billing)，2026-11-07）。

| 档位 | 当前价格 | 每月包含量及限制 |
|---|---:|---|
| Free | US$0（[Copilot Plans](https://docs.github.com/en/copilot/get-started/plans)，2026-11-07） | **2,000 次补全/月**（[个人计费文档](https://docs.github.com/en/copilot/concepts/billing-and-usage/individuals/billing)，2026-11-07）；有 AI credit allowance，但具体数值为**官方页未披露**；Auto 模型选择 |
| Student | 验证学生免费（[Copilot Plans](https://docs.github.com/en/copilot/get-started/plans)，2026-11-07） | AI credit 具体数值为**官方页未披露**；无限补全；仅 Auto，排除第三方 agents（同上，2026-11-07） |
| Pro | US$10/月（[个人计费文档](https://docs.github.com/en/copilot/concepts/billing-and-usage/individuals/billing)，2026-11-07） | Base **1,000** + Flex **500** = **1,500 AI credits/月**（同上，2026-11-07） |
| Pro+ | US$39/月（同上，2026-11-07） | Base **3,900** + Flex **3,100** = **7,000 AI credits/月**（同上，2026-11-07） |
| Max | US$100/月（同上，2026-11-07） | Base **10,000** + Flex **10,000** = **20,000 AI credits/月**（同上，2026-11-07） |
| Business | US$19/席/月（[组织计费文档](https://docs.github.com/en/copilot/concepts/billing-and-usage/organizations-and-enterprises/billing)，2026-11-07） | **1,900 AI credits/用户/月**，组织内池化（同上，2026-11-07） |
| Enterprise | US$39/席/月（同上，2026-11-07） | **3,900 AI credits/用户/月**，企业内池化、优先模型及功能（同上，2026-11-07） |
| Copilot access：GitHub Enterprise Cloud 已许可用户 | Copilot 席位费 US$0；GitHub Enterprise Cloud 本身并非免费（[Copilot Plans](https://docs.github.com/en/copilot/get-started/plans)，2026-11-07） | 无内含 credits，从首次计量使用开始收费 |
| Copilot Standalone：无上述 Enterprise license 的用户 | US$10/用户/月（同上，2026-11-07） | 同样无内含 credits；功能与模型资格同 Copilot Enterprise |

## 2. 计量、重置、超限与折扣

- Chat、CLI、cloud agent、Spaces、Spark、第三方 coding agents 等按输入、输出、缓存 token 及模型刊例价折算 AI credits；付费档代码补全和 Next Edit Suggestions 不耗 credits 且不限量（[个人计费文档](https://docs.github.com/en/copilot/concepts/billing-and-usage/individuals/billing)，2026-11-07）。
- 内含 credits 不结转，在每月首日 **00:00:00 UTC**重置，而不是跟随订阅日（同上，2026-11-07）。
- 个人超额可升级、设置 additional usage 美元预算或等下月；超额用量后付，与订阅扣款分开（同上，2026-11-07）。
- Business/Enterprise 的 additional usage **默认启用**；管理员显式关闭后，池耗尽会阻塞到下一周期。用户级预算可设硬停止，代码补全和 Next Edit 在 **US$0**预算时仍可用（[组织计费文档](https://docs.github.com/en/copilot/concepts/billing-and-usage/organizations-and-enterprises/billing)，2026-11-07）。
- Copilot code review 除 AI credits 外还消耗 GitHub Actions minutes（[官方计费改版公告](https://github.blog/news-insights/company-news/github-copilot-is-moving-to-usage-based-billing/)，2026-11-07）。
- 付费档使用 Copilot Fusion 的模型成本至 **2026-11-30**有 **30%**折扣；付费档在 Copilot Chat 或 cloud agent 使用 Auto model selection 有 **10%**模型成本折扣（[个人计费文档](https://docs.github.com/en/copilot/concepts/billing-and-usage/individuals/billing)，2026-11-07）。
- Flex allotment 是可变补贴，base credits 固定；不能把当前 Flex 当作永久承诺（[官方 Flex/Max 公告](https://github.blog/news-insights/company-news/github-copilot-individual-plans-introducing-flex-allotments-in-pro-and-pro-and-a-new-max-plan/)，2026-11-07）。

## 3. 年付、学生与校园机制

- 当前新购个人档公开为月付。存量 annual Pro/Pro+ 在到期前仍使用旧 premium-request 体系，到期后转 Free，或提前转月付并获得剩余价值的按比例 credit（[官方计费改版公告](https://github.blog/news-insights/company-news/github-copilot-is-moving-to-usage-based-billing/)，2026-11-07）。具体到期日需人工登录，未能核实。
- Copilot Student 需 GitHub Education 学生验证，官方每月重新评估资格（[学生接入文档](https://docs.github.com/en/copilot/how-tos/copilot-on-github/set-up-copilot/enable-copilot/set-up-for-students)，2026-11-07）。
- GitHub Student Developer Pack 的一般资格为 **13+**、就读学位或文凭课程，并提交学校邮箱或正式在读证明（[GitHub Education Students](https://github.com/education/students)，2026-11-07）。
- 验证教师及部分热门开源维护者也可能免费获得 Copilot Pro，具体资格以官方审核为准（[Copilot Plans](https://docs.github.com/en/copilot/get-started/plans)，2026-11-07）。
- GitHub Campus Experts 是 **GitHub 教育社区计划，不是 Copilot 专属返利**：要求 **18+**、Student Pack 验证、正式高等教育在读、毕业前剩余超过 **1 年**、GitHub 账号满 **6 个月**；提供培训、活动支持、swag、会议及演讲机会（[Campus Experts](https://education.github.com/experts)，2026-11-07）。现金佣金、Copilot 销售归因和奖励比例均为**官方页未披露**。
- **本次未找到 GitHub Copilot 官方公开邀请返利或现金 affiliate 计划**。Microsoft Copilot Student Ambassador 属另一产品，不能混作 GitHub Copilot 计划。

## 4. 企业能力及 CTA

- Business/Enterprise 支持集中策略、模型和用量控制、组织级池化、用户/成本中心/组织/企业预算；Business 与 Enterprise 数据不用于训练（[Copilot Business](https://github.com/features/copilot/copilot-business)、[组织计费文档](https://docs.github.com/en/copilot/concepts/billing-and-usage/organizations-and-enterprises/billing)，2026-11-07）。
- 自助 CTA 为 Subscribe to Business/Enterprise（[Copilot Plans](https://docs.github.com/en/copilot/get-started/plans)，2026-11-07）。
- GitHub Enterprise 内含 Copilot access 的新模式当前由 GitHub/Microsoft account team 办理；自助开放分阶段进行。无预算时 Chat、code review、cloud agent 不可用，但席位、补全及 Next Edit 保留（[官方变更公告](https://github.blog/changelog/2026-10-28-github-enterprise-now-includes-access-to-github-copilot/)，2026-11-07）。
- 过渡期 Business **US$30**、Enterprise **US$70** credits 只适用于 **6–8 月**的促销（[官方计费改版公告](https://github.blog/news-insights/company-news/github-copilot-is-moving-to-usage-based-billing/)，2026-11-07），不是当前常规额度。

### GitHub Copilot 证据清单与原文短摘录

- **官方口径｜[个人计费文档](https://docs.github.com/en/copilot/concepts/billing-and-usage/individuals/billing)，2026-11-07**：“1 AI credit = **$0.01 USD**”；“Unused credits are forfeited.”
- **官方口径｜[组织计费文档](https://docs.github.com/en/copilot/concepts/billing-and-usage/organizations-and-enterprises/billing)，2026-11-07**：“On Copilot Business and Copilot Enterprise, additional usage is enabled by default.”
- **官方口径｜[Copilot Plans](https://docs.github.com/en/copilot/get-started/plans)，2026-11-07**：“Copilot access does not include any GitHub AI Credits.”
- **官方口径｜[学生接入文档](https://docs.github.com/en/copilot/how-tos/copilot-on-github/set-up-copilot/enable-copilot/set-up-for-students)，2026-11-07**：“GitHub reevaluates your eligibility every month.”
- **官方口径｜[Campus Experts](https://education.github.com/experts)，2026-11-07**：“Receive exclusive swag and support from GitHub for your events.”

---

# 六、抓取失败、冲突与主会话复核清单

| 对象 | 状态 | 缺失或需复核字段 |
|---|---|---|
| TRAE CN 最终结算 | **需人工登录，未能核实** | Lite **¥34 vs ¥39**、Pro+ **¥167 vs ¥219**、Ultra **¥489 vs ¥629**的适用周期及最终应付价；签到 **3,000**与每日签到规则的叠加关系（[定价页](https://www.trae.cn/pricing)、[计费文档](https://docs.trae.cn/ide_plans-and-billing)，2026-11-07） |
| TRAE 国际 Free | **无法核实** | Dollar Usage 的具体美元数、请求数；公开页只写 Limited |
| TRAE 官网菜单 | **部分无法核实** | 首页正文、CTA 和 Sitemap 已核实，但动态顶层导航的完整排列未稳定抓出；未把 Sitemap 当作菜单顺序 |
| Cursor 新方案用量 | **官方页未披露** | Base 周池的绝对美元数、请求数及 Free 具体限制 |
| Cursor Grok Bot 邀请 | **需人工登录，未能核实** | 账户是否在逐步开放名单内、可邀请人数、实际 reset 余额 |
| Windsurf 学生价 | **官方页未披露** | 具体折后美元价；官方只公开“超过 **50% off**”（[学生页](https://windsurf.com/editor/students)，2026-11-07）。第三方约 US$10 的说法仅属**单一爆料**，不作价格锚点 |
| Windsurf 推荐账户页 | **需人工登录，未能核实** | 当前被邀请人奖励、账户邀请上限、实际余额；公开条款与当前 extra usage 命名需复核 |
| Claude Guest Pass | **需人工登录，未能核实** | 每账户 pass 数、过期日、是否附带邀请人 overage credit 及金额 |
| Claude Campus | **官方页面冲突** | 新学年页 **US$3,600**与旧页 **US$1,750/10 周**并存；建议主会话按新一届申请材料再次确认支付安排（[新页](https://claude.com/programs/campus)、[旧页](https://www.anthropic.com/campus)，2026-11-07） |
| Claude Partner referral | **官方页未披露** | referral credit 比例/金额、cookie 或归因期、付款周期；Partner Hub 内部 Program Guide 未作登录访问 |
| GitHub Free/Student credits | **官方页未披露** | 两者 AI credit 的具体月度数值；不能用第三方“200 credits”说法补空 |
| GitHub 存量年付 | **需人工登录，未能核实** | 个别账户 annual Pro/Pro+ 到期日、PRU 余额及转月付时的按比例 credit |
| 公开 affiliate | **本次未找到官方公开计划** | TRAE 国际站、Windsurf 现金联盟、GitHub Copilot 推荐返利；Claude 仅确认定向 Guest Pass 和 Partner Network，不能写成全民现金联盟 |

未遇到需要等待的验证码或授权流程；所有账户内字段均按补充约束直接记为「需人工登录，未能核实」。

## Sources

### TRAE

- [TRAE 国际定价](https://www.trae.ai/pricing/)
- [TRAE 国际计费文档](https://docs.trae.ai/ide/new-plans-and-billing)
- [TRAE CN 定价](https://www.trae.cn/pricing)
- [TRAE CN 计费文档](https://docs.trae.cn/ide_plans-and-billing)
- [TRAE CN 企业套餐](https://docs.trae.cn/enterprise_billing-overview-for-trae-enterprise)
- [TRAE CN 企业计费项](https://docs.trae.cn/enterprise_billing-items)
- [TRAE CN 教育版](https://docs.trae.cn/enterprise_education-edition)
- [TRAE CN 邀请活动](https://docs.trae.cn/ide_invite-new-users-to-earn-credits-for-traecode)
- [TRAE 企业内置模型限时半价](https://docs.trae.cn/enterprise_half-price-campaign-for-trae-built-in-models)
- [TRAE 国际官网](https://www.trae.ai/)
- [TRAE 官方 Sitemap](https://www.trae.ai/sitemap.xml)

### Cursor

- [Cursor Pricing](https://cursor.com/pricing)
- [Cursor Pricing and plans](https://cursor.com/help/account-and-billing/pricing)
- [Cursor Usage and limits](https://cursor.com/help/models-and-usage/usage-limits)
- [Cursor Usage-based charges](https://cursor.com/help/account-and-billing/overages)
- [Cursor Models & Pricing](https://cursor.com/docs/models-and-pricing)
- [Cursor Referral program](https://cursor.com/help/account-and-billing/referral-program)
- [Cursor Ambassadors](https://cursor.com/ambassadors)
- [Cursor Campus Leads](https://cursor.com/campus-leads)
- [Cursor Students](https://cursor.com/students)
- [Cursor 校园计划公告](https://forum.cursor.com/t/new-campus-community-launches/164026)
- [Cursor 推荐计划关闭说明](https://forum.cursor.com/t/is-the-cursor-referral-discount-program-over-will-there-be-future-referral-campaigns/166990/9)
- [Cursor Contact Sales](https://cursor.com/contact-sales)

### Windsurf

- [Windsurf Pricing](https://windsurf.com/pricing)
- [Windsurf Quota](https://docs.windsurf.com/windsurf/accounts/quota)
- [Windsurf Plans and Usage](https://docs.windsurf.com/windsurf/accounts/usage)
- [Windsurf 价格改版博客](https://windsurf.com/blog/windsurf-pricing-plans)
- [Windsurf Students](https://windsurf.com/editor/students)
- [Windsurf 学生条款](https://windsurf.com/student-terms-and-conditions)
- [Windsurf Referral Terms](https://windsurf.com/refer/terms-of-service)
- [Windsurf Wave 4 历史推荐机制](https://windsurf.com/blog/windsurf-wave-4)
- [Windsurf Contact Enterprise](https://windsurf.com/contact/enterprise)

### Claude Code / Claude

- [Claude Pricing](https://claude.com/pricing)
- [Claude Enterprise](https://claude.com/enterprise)
- [Claude Contact Sales](https://claude.com/contact-sales)
- [Claude Education Sales](https://claude.com/contact-sales/education-plan)
- [Claude Code Pro/Max 使用与限制](https://support.claude.com/en/articles/11145838-use-claude-code-with-your-pro-or-max-plan)
- [Claude Code Models, usage, and limits](https://support.claude.com/en/articles/14552983-models-usage-and-limits-in-claude-code)
- [Claude 个人 Usage credits](https://support.claude.com/en/articles/12429409-manage-usage-credits-for-paid-claude-plans)
- [Claude Team/Enterprise Extra Usage](https://support.claude.com/en/articles/12005970-extra-usage-for-team-and-enterprise-plans)
- [Claude Guest Passes](https://support.claude.com/en/articles/13456702-claude-code-and-cowork-guest-passes)
- [Claude Promotional Credit Terms](https://www.anthropic.com/legal/promotion-credit-terms)
- [Claude Community Ambassadors](https://claude.com/community/ambassadors)
- [Claude Campus Program](https://claude.com/programs/campus)
- [Anthropic Campus 旧页](https://www.anthropic.com/campus)
- [Claude Partner Network](https://claude.com/partners)
- [Claude Partner Network Services Track 公告](https://www.anthropic.com/news/services-track-partner-hub)

### GitHub Copilot

- [GitHub Copilot Plans 定价页](https://github.com/features/copilot/plans)
- [GitHub Copilot Plans 文档](https://docs.github.com/en/copilot/get-started/plans)
- [GitHub Copilot 个人 AI Credits 计费](https://docs.github.com/en/copilot/concepts/billing-and-usage/individuals/billing)
- [GitHub Copilot 组织与企业计费](https://docs.github.com/en/copilot/concepts/billing-and-usage/organizations-and-enterprises/billing)
- [GitHub Copilot 用量计费改版公告](https://github.blog/news-insights/company-news/github-copilot-is-moving-to-usage-based-billing/)
- [GitHub Copilot Flex/Max 公告](https://github.blog/news-insights/company-news/github-copilot-individual-plans-introducing-flex-allotments-in-pro-and-pro-and-a-new-max-plan/)
- [GitHub Enterprise 内含 Copilot access 公告](https://github.blog/changelog/2026-10-28-github-enterprise-now-includes-access-to-github-copilot/)
- [GitHub Copilot Student 接入](https://docs.github.com/en/copilot/how-tos/copilot-on-github/set-up-copilot/enable-copilot/set-up-for-students)
- [GitHub Education Students](https://github.com/education/students)
- [GitHub Campus Experts](https://education.github.com/experts)
- [GitHub Copilot Business](https://github.com/features/copilot/copilot-business)
