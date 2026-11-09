# Marguerite 竞品驱动改进 Backlog

> 日期：2026-11-07  
> 规则：每条都有外部或既有研究来源、访问日期、原文摘录、本地文件证据、差距类型、改动量级、优先级与撞车判断。没有证据的条目不进入本表；不编 owner，不编工期，不抄一个无法验证的价格数字。

## 1. 排期与量级口径

- **W0 · 事实与合同**：先统一规格、套餐、价格、权限和法律边界；没有这些，后续页面与支付只会制造假成功。
- **W1 · 核心闭环**：完成免费层、计量、超额、交易、组织与首次使用；每项都可独立验收。
- **W2 · 生态与信任**：知识共享、真实市场、内容/大使、客户证据与迁移治理。
- **W3 · 规模化选项**：现金分销、校园、SSO/SCIM 等；有真实客户与单位经济后再做。
- **S**：单模块及测试；**M**：2–4 个模块及集成测试；**L**：跨层协议、数据迁移、多运行时或外部交易改造。量级不是工期。
- **撞车**：判断该项是否会与大型厂商的资本、模型、渠道或生态优势正面竞争，而不是判断功能是否相似。

## 2. 总表

| ID | 主题 | Wave | 优先级 | 量级 | 差距类型 | 正面撞车 |
|---|---|---|---|---|---|---|
| BILL-01 | 版本化套餐与区域价格目录 | W0 | P0 | L | 计量计费 | 否 |
| BILL-02 | 统一计量、超额与预算决策 | W0 | P0 | L | 计量计费 / 协议承载 | 否 |
| TRUST-01 | 隐私、安全、服务与商业条款 | W0 | P0 | M | 官网与转化 / 商业机制 | 否 |
| CLAUDE-01 | 型号规格驱动的思考协议 | W0 | P0 | M | 协议承载 | 否 |
| BILL-06 | 真实支付、订单与 entitlement 对账 | W1 | P0 | L | 商业机制 / 计量计费 | 否，PSP 应借 |
| IA-01 | 角色化官网 IA 与完整转化链 | W1 | P1 | M–L | 官网与转化 | 部分，版式不是护城河 |
| BILL-03 | 可持续免费层与 BYOK 边界 | W1 | P1 | M–L | 计量计费 / 商业机制 | 部分，不打补贴战 |
| BILL-04 | 套餐生命周期、迁移与下线 | W1 | P1 | M | 计量计费 / 商业机制 | 否 |
| BILL-05 | 用户可见的用量与成本账单 | W1 | P1 | M–L | 计量计费 / 产品能力 | 否 |
| ORG-01 | 组织方案、销售承接与首次部署 | W1 | P1 | L | 商业机制 / 官网与转化 | 部分 |
| ORG-02 | 组织成员、共享额度与权限 | W1 | P1 | L | 商业机制 / 协议承载 | 部分 |
| ORG-03 | 服务账号、Cloud Agents 与平台计量 | W2 | P1 | L | 商业机制 / 协议承载 / 计量计费 | 部分 |
| GROW-01 | 消费积分邀请与反作弊 | W2 | P1 | M–L | 商业机制 | 部分，激励不是护城河 |
| ECO-01 | 真实资产市场与作者审核 | W2 | P1 | L | 官网与转化 / 商业机制 / 产品能力 | 部分 |
| KB-01 | 可共享、可引用的知识空间 | W2 | P1 | L | 产品能力 / 协议承载 | 否 |
| KB-02 | 知识生命周期、隐私与停用迁移 | W2 | P1 | M–L | 产品能力 / 协议承载 / 官网与转化 | 否 |
| DOC-01 | 任务型文档、计费 FAQ 与支持入口 | W2 | P1 | M | 官网与转化 | 否 |
| TRUST-02 | 可复现的客户证据与配对评测 | W2 | P1 | M | 官网与转化 / 产品能力 | 否 |
| CHANGE-01 | 机器可读日志、弃用与迁移台账 | W2 | P1 | M | 官网与转化 / 商业机制 | 否 |
| GROW-02 | 大使申请、素材与社区支持 | W3 | P2 | M | 商业机制 / 官网与转化 | 否 |
| GROW-03 | 企业伙伴 deal registration 与现金结算 | W3 | P2 | L | 商业机制 | 是，若过早正面建伙伴网 |
| CLAUDE-02 | 完整价格维度与真实型号验收 | W2 | P1 | M–L | 计量计费 / 协议承载 | 否 |

---

## 3. W0 · 事实与合同

### BILL-01 · 版本化套餐与区域价格目录

- **来源与访问日期**：[Trae 国际新计费](https://docs.trae.ai/ide/new-plans-and-billing)、[Trae 国际旧计费（Legacy）](https://docs.trae.ai/ide/billing?_lang=zh)、[扣子积分单位公告](https://docs.coze.cn/credits-unit-update)、[Qoder CN Pricing](https://qoder.cn/pricing?client=qoder)、[Qoder 国际价格文档](https://docs.qoder.com/zh/account/pricing)，均访问于 **2026-11-07**；证据等级：**官方口径 / 多方官方页面交叉**；详见 [Qoder 官网研究](01-qoder-website.md) 与 [商业矩阵](02a-commercial-devtools.md)。
- **原文摘录**：Trae 同时保留 “Legacy” 旧体系与 “Dollar Usage” 新体系；扣子写明“**25 旧积分折算为 1 新积分…实际购买力保持不变**”。Qoder CN 当前为 **¥59/¥169/¥559**，国际文档另为 **US$10/US$20/US$60/US$200**；两者 Credits 明确不可互通。GitHub 则明示“**1 AI credit = $0.01 USD**”。[GitHub 个人计费](https://docs.github.com/en/copilot/concepts/billing-and-usage/individuals/billing)，2026-11-07。
- **Marguerite 当前现状**：[website/license-tiers.json](../../../website/license-tiers.json#L1-L50) 只有四档示例价；[multitenant/payments.py](../../../server/app/multitenant/payments.py#L66-L118) 另有 plan/version/snapshot；[gui licensing.rs](../../../gui/src-tauri/src/licensing.rs#L409-L444) 又消费运行时 entitlement。三者没有形成一个公开套餐事实源。
- **差距类型 / 量级 / 优先级**：计量计费；**L / P0**。
- **是否正面撞车**：**否**。这是商业数据基础设施，不是与大厂比价格。
- **排期依赖与退出证据**：W0 首项。建立带 `product/region/currency/plan_code/version/effective_at/ends_at/metric/quota/period/rollover/overage/entitlement/source_url/accessed_at` 的目录；静态官网、服务端订单、桌面 entitlement 同源读取。用区域、币种、旧版到期、积分换单位和价格缺失反例验收；任何示例价都不能进入正式报价接口。

### BILL-02 · 统一计量、超额与预算决策

- **来源与访问日期**：[Trae 国际计费](https://docs.trae.ai/ide/new-plans-and-billing)、[智谱 Coding Plan](https://docs.bigmodel.cn/cn/coding-plan/overview)、[GitHub 组织计费](https://docs.github.com/en/copilot/concepts/billing-and-usage/organizations-and-enterprises/billing)、[Qoder CN Credits](https://docs.qoder.cn/product-overview/credits)，均 **2026-11-07**；证据等级：**官方口径 / 多方官方页面交叉**。
- **原文摘录**：Trae 超额可开 On-Demand，“**每累计 $3 扣费一次**”；智谱“**系统不会继续消耗您的其他资源包/账户余额**”；GitHub “**additional usage is enabled by default**”，管理员可关闭。Qoder 另明确“**模型调用失败时不扣减 Credits，仅在调用成功时计费**”，并优先消耗最早到期 Credits。
- **Marguerite 当前现状**：[UsageLedger](../../../core/src/usage/mod.rs#L852-L910) 已算真实 token/USD 预算；[QuotaService](../../../server/app/multitenant/quota.py#L112-L212) 已有 `reject/throttle/degrade`、硬上限、幂等扣减和未计量状态。两套事实与产品入口尚未证明同源。
- **差距类型 / 量级 / 优先级**：计量计费 + 协议承载；**L / P0**。
- **是否正面撞车**：**否**。
- **排期依赖与退出证据**：依赖 BILL-01。形成一次 `quote → authorize → meter → settle/reject/throttle/degrade` 决策回执；个人默认不得静默扣费，组织后付必须显式授权并有硬上限。用额度为 0、欠费、并发最后一份额度、重复 usage_id、未知用量、失败请求、退款和恢复反例验收；失败请求不得扣减，多个额度包按到期顺序消耗，任何未计量都不得写成 0 成本。

### TRUST-01 · 隐私、安全、服务与商业条款

- **来源与访问日期**：[Trae 国际官网](https://www.trae.ai/)、[Windsurf Pricing](https://windsurf.com/pricing)、[Lovable Partner Code of Conduct](https://solutions-partner-program-rules.lovable.app/)、[Qoder 用户协议](https://qoder.cn/product-service)、[Qoder 隐私政策](https://qoder.cn/privacy-policy)，均 **2026-11-07**；证据等级：**官方口径 / 多方官方页面交叉**。
- **原文摘录**：Trae 首页在最终 CTA 前设置“**Privacy and Security**”；Windsurf 企业项列 SSO、RBAC、volume discounts、hybrid deployment；Lovable 对伙伴要求“**Maintain a unique Lovable account for every individual… Do not share credentials**”。Qoder 将用户协议与隐私政策作为独立页面并标注更新/生效日期。
- **Marguerite 当前现状**：[docs.html](../../../website/docs.html#L861-L930) 有本地优先和可验证承诺，[field-notes](../../../website/field-notes.html#L163-L187) 有安全复盘，但主站没有独立的隐私/数据流、服务条款、credits 有效期、退款、税务/发票、第三方伙伴规则页面；[license.html](../../../website/license.html#L26-L31) 还明确不构成合同。
- **差距类型 / 量级 / 优先级**：官网与转化 + 商业机制；**M / P0**。
- **是否正面撞车**：**否**。
- **排期依赖与退出证据**：W0 与 BILL-01 并行。发布机器可链接的本地数据流、各 provider 上传边界、遥测选择、知识库/记忆删除、模型生成内容责任、订阅/积分/退款/发票/服务级别和伙伴行为条款；下载、购买、邀请和资产上架 CTA 能回到对应条款，不以“本地优先”掩盖云模型出网。

### CLAUDE-01 · 型号规格驱动的思考协议

- **来源与访问日期**：[另一路 Claude 规格记录](../../../docs/多模态模型训练改进与优化.md#L1441-L1452)、[Claude Tool Use](https://platform.claude.com/docs/en/agents-and-tools/tool-use/implement-tool-use)、[Prompt Caching](https://platform.claude.com/docs/en/build-with-claude/prompt-caching)，访问/引用日期 **2026-11-07**；证据等级：**官方口径（Claude 规格为另一路官方表结论，本路未独立复核）**。
- **原文摘录**：另一路记录“**Opus 4.7 的 Extended thinking 是 No（它用的是 ‘Adaptive thinking’）…不能把 adaptive thinking 断言等价于 Max**”。本地协议分析见 [Claude 承载专篇](04-claude-carrier-fit.md)。
- **Marguerite 当前现状**：[llm.rs](../../../core/src/model/llm.rs#L3471-L3518) 以 Claude 3.7/4 系名称判断思考支持，统一发 `type:"enabled"`；[seed_models.json](../../../core/src/model/seed_models.json#L117-L159) 却按型号声明 Deep/Max。声明与 wire 生成不是同一能力模型。
- **差距类型 / 量级 / 优先级**：协议承载；**M / P0**。
- **是否正面撞车**：**否**，也不是自研基础模型。
- **排期依赖与退出证据**：W0。建立 dated model spec，显式表达 adaptive/extended/off、wire type、budget、输出共享、工具/temperature 约束；未知型号不注入思考字段。每个型号每档保存脱敏请求/响应、usage、stop_reason 与工具回环；未真实运行标 NOT_RUN。

---

## 4. W1 · 核心闭环

### BILL-06 · 真实支付、订单与 entitlement 对账

- **来源与访问日期**：[Kimi Business](https://www.kimi.com/help/kimi-business)、[Trae Pricing](https://www.trae.ai/pricing/)，均 **2026-11-07**；证据等级：**官方口径**。
- **原文摘录**：Kimi Business 公开“**¥4,200/座/年…2 座起售**”，提供在线购买、二维码与 `sales@kimi.com`；Trae 定价 CTA 分别为“**Get started**”与“**Upgrade plan**”，而不是只有一张价格卡。
- **Marguerite 当前现状**：[website/README.md](../../../website/README.md#L7-L10) 明示无真实支付/订单/发票；[payments.py](../../../server/app/multitenant/payments.py#L57-L118) 已有沙箱订单、幂等、plan/campaign 快照，非 sandbox 返回 501；[licensing.rs](../../../gui/src-tauri/src/licensing.rs#L409-L444) 有独立激活。
- **差距类型 / 量级 / 优先级**：商业机制 + 计量计费；**L / P0**。
- **是否正面撞车**：**否，支付通道、税务与发票能力应借 PSP/合规服务，不自建支付编排。**
- **排期依赖与退出证据**：依赖 BILL-01/02、TRUST-01。真实 provider 沙箱→小额真实交易→退款/拒付→权益撤销全链验收；订单、支付事件、权益、发票状态可互查，崩溃恢复不重复发权益，沙箱 paid 永不计入收入。

### IA-01 · 角色化官网 IA 与完整转化链

- **来源与访问日期**：[Qoder CN 首页](https://qoder.cn/)、[Qoder Pricing](https://qoder.cn/pricing?client=qoder)、[Qoder Agent SDK](https://qoder.cn/agent-sdk)、[Qoder Enterprise](https://qoder.cn/enterprise)、[Qoder 大使计划](https://ambassador-program-6pmlhfuf2fg.qoder.website/?spm=5176.28644950.0.0.4c9179bbQ3pTbT)，均 **2026-11-07**；证据等级：**官方口径 / 多方官方页面交叉**，完整 IA 见 [Qoder 官网研究](01-qoder-website.md)。
- **原文摘录**：首页先写“**你的智能体工作台**”，再分流 Desktop/IDE/JetBrains/CLI/Mobile，随后给出“**查看 Agent SDK**”“**体验 Qoder 企业版**”；Pricing 同时提供个人订阅、企业订阅、会员卡和 Add-on Packs；大使页以“**立即申请**”衔接真实共创，而不是只有产品介绍。
- **Marguerite 当前现状**：[index.html](../../../website/index.html#L203-L215) 已能把访客分到技术、模型、案例、日志、下载、服务和市场；[license.html](../../../website/license.html#L21-L36) 在定价环节终止，无试用/购买/Usage；[market.html](../../../website/market.html#L21-L36) 无真实生态动作；主站没有大使申请、Agent SDK/Cloud 方案、独立企业方案、隐私/条款和支持入口。现有强项是工程证据与下载，不应推倒重做。
- **差距类型 / 量级 / 优先级**：官网与转化；**M–L / P1**。
- **是否正面撞车**：**部分**。页面分类可以借鉴，但复制 Qoder 的产品家族、视觉和口号没有护城河。
- **排期依赖与退出证据**：依赖 BILL-01/03/06、TRUST-01、ECO-01。保留现有首页证据优势，补齐“角色/任务 → 可验证演示 → 试用或下载 → 套餐与 Usage → 团队/生态/支持”路径；每个 CTA 都有真实下一屏和回执，企业、开发者、创作者、组织者分别能看到相关方案，未上线动作保持明确不可用以避免假转化。

### BILL-03 · 可持续免费层与 BYOK 边界

- **来源与访问日期**：[Trae 国际新计费](https://docs.trae.ai/ide/new-plans-and-billing)、[Trae 中国计费](https://docs.trae.cn/ide_plans-and-billing)、[Claude Pricing](https://claude.com/pricing)、[GitHub Copilot Plans](https://docs.github.com/en/copilot/get-started/plans)、[Qoder CN Pricing](https://qoder.cn/pricing?client=qoder)、[Qoder CN Credits](https://docs.qoder.cn/product-overview/credits)，均 **2026-11-07**；证据等级：**官方口径 / 多方官方页面交叉**。
- **原文摘录**：国际 Free “**仅 Auto 模式**”且用量有限；中国 Free 写“**所有功能均可免费使用**”并每月赠送 500 积分；Claude Free 不含 Claude Code；GitHub Free 为“**2,000 次补全/月**”。Qoder 体验版支持 BYOK、2 周 Pro 试用及 300 Credits，额度耗尽后自动切换基础模型并保留有限能力。
- **Marguerite 当前现状**：[license-tiers.json](../../../website/license-tiers.json#L1-L12) 的个人非商用档只写 MIT 软件免费，没有区分本地/BYOK/平台托管成本；[license.html](../../../website/license.html#L26-L31) 全是示例。
- **差距类型 / 量级 / 优先级**：计量计费 + 商业机制；**M–L / P1**。
- **是否正面撞车**：**部分**。不能用大厂补贴换用户；本地与 BYOK 是差异化，托管免费额度是成本决策。
- **排期依赖与退出证据**：依赖 BILL-01/02。公开本地免费、BYOK 免费、托管 Auto 限额、超限停止/升级的矩阵；免费用户遇上限有明确下一步，不暗中降级到更弱模型，也不把第三方模型成本包装成永久免费。

### BILL-04 · 套餐生命周期、迁移与下线

- **来源与访问日期**：[Cursor Referral](https://cursor.com/help/account-and-billing/referral-program)、[Coze 企业套餐下线公告](https://docs.coze.cn/enterprise-plan-discontinuation-notice)、[Trae 旧/新计费](https://docs.trae.ai/ide/new-plans-and-billing)、[Qoder 下载与停运公告](https://qoder.cn/download)、[Qoder IDE 1.3.0](https://changelog.qoder.cn/ide#one-subscription-universal-across-all-products-the-unified-credits-system-for-qoder-cn-personal-edition-is-now-officially-available)，均 **2026-11-07**；证据等级：**官方口径 / 多方官方页面交叉**。
- **原文摘录**：Cursor “**New referral invites and referral rewards are no longer available**”；Coze 企业标准/旗舰“**2026-11-30 暂停新售**”，服务到期不得晚于 **2027-12-31**；QoderWork CN 预告“**2027 年 9 月 5 日正式停止运营**”并建议迁移 Desktop；Qoder VSC Deprecated 后，原订阅后续周期自动退款并取消续费。
- **Marguerite 当前现状**：[campaigns.json](../../../website/campaigns.json#L1-L18) 只有活动时间与折扣；[payments.py](../../../server/app/multitenant/payments.py#L96-L105) 已有 plan/campaign 快照，但公开套餐没有停售、存量续订、迁移、信用余额转换与失效通知合同。
- **差距类型 / 量级 / 优先级**：计量计费 + 商业机制；**M / P1**。
- **是否正面撞车**：**否**。
- **排期依赖与退出证据**：依赖 BILL-01。建立 `draft/on_sale/legacy/end_of_sale/migrated/retired` 状态与通知记录；老订单保持原快照，新购不能买 legacy，迁移前后 entitlement/余额/有效期可对账，活动结束不静默改价。

### BILL-05 · 用户可见的用量与成本账单

- **来源与访问日期**：[GitHub 个人计费](https://docs.github.com/en/copilot/concepts/billing-and-usage/individuals/billing)、[Kimi API 定价](https://platform.kimi.com/docs/pricing/chat)、[Replit AI billing](https://docs.replit.com/billing/ai-billing)、[Qoder CN Credits](https://docs.qoder.cn/product-overview/credits)，均 **2026-11-07**；证据等级：**官方口径 / 多方官方页面交叉**。
- **原文摘录**：GitHub 按“**输入、输出、缓存 token 及模型刊例价**”折算 AI credits；Kimi 价格表同时列输入、输出、缓存命中与缓存写入；Replit Agent 采用“**effort-based pricing**”；Qoder Credits 日志记录获取原因、数量、生效和到期日期，并区分 Plan 与 Add-on。
- **Marguerite 当前现状**：[usage/mod.rs](../../../core/src/usage/mod.rs#L852-L910) 有真实 token/USD；[quota.py](../../../server/app/multitenant/quota.py#L214-L227) 有未计量事件与 `UNKNOWN_PARTIAL_COVERAGE`；[capability_matrix.rs](../../../core/src/model/capability_matrix.rs#L109-L185) 只有基础输入/输出/request 价格。
- **差距类型 / 量级 / 优先级**：计量计费 + 产品能力；**M–L / P1**。
- **是否正面撞车**：**否**，透明成本是工作台信任的一部分。
- **排期依赖与退出证据**：依赖 BILL-01/02、CLAUDE-02。账单按会话/模型/任务展示输入、输出、cache read/write、订阅额度、后付、未计量与数据来源；合计由明细现算，未知覆盖显著标记，不能生成虚假“节省 100%”。

### ORG-01 · 组织方案、销售承接与首次部署

- **来源与访问日期**：[Trae 企业套餐](https://docs.trae.cn/enterprise_billing-overview-for-trae-enterprise)、[Claude Contact Sales](https://claude.com/contact-sales)、[Kimi Business](https://www.kimi.com/help/kimi-business)，均 **2026-11-07**；证据等级：**官方口径**。
- **原文摘录**：Trae 团队版“**¥149/席/月，1 席起**”、旗舰“**¥259/席/月，3 席起**”；Claude 复杂部署、**500+ 席位**或 BAA 建议联系销售；Kimi 同时给在线购买与销售邮箱。
- **Marguerite 当前现状**：[license.html](../../../website/license.html#L21-L36) 只有示例组织价且无联系销售；[console.prototype.html](../../../website/console.prototype.html#L126-L140) 是未接 PSP 的示意原型；[multitenant/api.py](../../../server/app/multitenant/api.py#L193-L284) 已有默认关闭的注册/登录/设备路径。
- **差距类型 / 量级 / 优先级**：商业机制 + 官网与转化；**L / P1**。
- **是否正面撞车**：**部分**。组织采购是必答题，但不能复制大厂“全企业套件”叙事；只承诺私有部署、证据、审计与可恢复工作流。
- **排期依赖与退出证据**：依赖 BILL-01/06、TRUST-01。形成组织方案页、预约销售/预登记、部署清单与真实联系回执；访客能区分自助小组织与定制企业，首次部署得到管理员、成员、配额、数据边界和验收步骤。

### ORG-02 · 组织成员、共享额度与权限

- **来源与访问日期**：[GitHub 组织计费](https://docs.github.com/en/copilot/concepts/billing-and-usage/organizations-and-enterprises/billing)、[Trae 企业计费项](https://docs.trae.cn/enterprise_billing-items)、[Qoder CN 计费说明](https://docs.qoder.cn/product-overview/billing-description)，均 **2026-11-07**；证据等级：**官方口径 / 多方官方页面交叉**。
- **原文摘录**：GitHub Business/Enterprise 按用户额度“**组织内池化**”，additional usage 默认开启，管理员可关闭；Trae 企业“**席位费、按量计费、加量包**”并列；Qoder Teams 为 99 元/席位·月、3,000 Credits 且使用后绑定成员，Enterprise 为 149 元并支持团队共享，说明席位、额度和共享方式必须分开建模。
- **Marguerite 当前现状**：[memberships.py](../../../server/app/multitenant/memberships.py#L11-L40) 有 owner/admin/member；[resources.py](../../../server/app/multitenant/resources.py) 与 API 有 membership 检查；[quota.py](../../../server/app/multitenant/quota.py#L42-L88) 有组织周期配额。默认多租户关闭，且与本地知识库/桌面 UsageLedger 尚未统一。
- **差距类型 / 量级 / 优先级**：商业机制 + 协议承载；**L / P1**。
- **是否正面撞车**：**部分**，基础成员/预算是补课，不是差异化。
- **排期依赖与退出证据**：依赖 BILL-02、ORG-01。成员邀请/移除、owner 转移、角色变更、额度共享、个人硬上限、离职回收与审计全链通过；跨租户读取返回不可探测的 404，agent team 与客户组织 team 永不混用。

---

## 5. W2 · 生态与信任

### ORG-03 · 服务账号、Cloud Agents 与平台计量

- **来源与访问日期**：[Qoder CN 服务账号](https://docs.qoder.cn/enterprise/service-account)、[Qoder Agent SDK](https://qoder.cn/agent-sdk)、[Qoder Cloud Agents](https://qoder.cn/cloud-agents)，均 **2026-11-07**；证据等级：**官方口径**。
- **原文摘录**：服务账号后付费为“**0.046 元 / credit**”，按实际消耗结算、不占成员席位，可设单 SA 周期上限；Agent SDK 面向产品集成，Cloud Agents 提供 Runtime、Sandbox、API、Identity、Vault、Batch 与可观测性。价格只记录证据，不建议照抄。
- **Marguerite 当前现状**：[multitenant/api.py](../../../server/app/multitenant/api.py#L171-L190) 以用户 cookie/Bearer 身份鉴权，[QuotaService](../../../server/app/multitenant/quota.py#L112-L212) 有组织配额；本次所读未见独立的 service account 凭证、非人工用量归属、SA 周期上限与审计模型。核心 Agent 已有多入口，但尚未形成可计费的平台账号合同。
- **差距类型 / 量级 / 优先级**：商业机制 + 协议承载 + 计量计费；**L / P1**。
- **是否正面撞车**：**部分**。Cloud Agent 平台是 Qoder 等大厂的主战场，不应在本地可靠性未验证前抢通用 AaaS；先服务现有组织的自动化任务。
- **排期依赖与退出证据**：依赖 ORG-02、BILL-02/05、TRUST-01。为自动化任务建立 SA 创建/轮换/吊销、scope、org/project 归属、周期上限、幂等 usage、审计和告警；SA 与真人席位分开计价和授权，禁止 SA 读取成员私人知识或绕过审批。先完成组织内自动化验收，再决定是否开放通用 Cloud Agents。

### GROW-01 · 消费积分邀请与反作弊

- **来源与访问日期**：[Trae 邀请规则](https://docs.trae.cn/ide_invite-new-users-to-earn-credits-for-traecode)、[Bolt Referral](https://support.bolt.new/external-resources/referral-program)、[Replit Referral](https://replit.com/refer)、[Cursor Referral](https://cursor.com/help/account-and-billing/referral-program)，均 **2026-11-07**；证据等级：**官方口径**。
- **原文摘录**：Trae“**邀请人与被邀请人双方各得 500 通用积分**”，邀请人上限 3500、积分 31 天；Bolt“**you earn 15%… up to $50 per referral**”，奖励冻结 30 天；Replit“**Earn $20 in credits for you & a friend**”。Cursor 则明确“**Cursor ended the referral program due to increased levels of fraud**”，说明反作弊不是上线后的补丁。
- **Marguerite 当前现状**：[licensing.rs](../../../gui/src-tauri/src/licensing.rs#L409-L444) 的邀请码用于激活，不是推荐归因；[server 邀请码研究](../2026-11-03-admin-console-survey.md) 证明一次性兑换、有效期、吊销与原子兑换可复用，但没有推广关系、奖励账本或反作弊。
- **差距类型 / 量级 / 优先级**：商业机制；**M–L / P1**。
- **是否正面撞车**：**部分**。积分只是获客成本，不是护城河；现金比例不预设，先算清单位经济。
- **排期依赖与退出证据**：依赖 BILL-01/02/06。先做消费积分而非现金：定义首购归因、双方奖励、有效期、封顶、退款 clawback、自邀/批量注册/设备与 IP 风险、人工复核；奖励不可提现，和现金伙伴账完全分离。

### ECO-01 · 真实资产市场与作者审核

- **来源与访问日期**：[Trae IDE v3.5.97~3.5.104](https://docs.trae.ai/ide/changelog#0bdb21a4)、[Trae Work v0.1.35~0.1.39](https://docs.trae.ai/solo/changelog#f3242444)、[Qoder Plugins](https://docs.qoder.com/qoder-plugins)、[Cursor Publisher Terms](https://cursor.com/marketplace-publisher-terms)，均 **2026-11-07**；证据等级：**官方口径 / 多方官方页面交叉**。
- **原文摘录**：IDE“**Launched the Marketplace**”；Work“**Launched the plugin marketplace**”。Qoder 插件可打包“**rules, skills, agents, commands, MCP servers, and hooks**”；Cursor 则选择“**Marketplace to publishers free of charge**”且插件必须免费，说明市场不必然等于付费抽成。
- **Marguerite 当前现状**：[market.html](../../../website/market.html#L21-L36) 只有五类占位卡；[server/main.py](../../../server/app/main.py#L200-L340) 已有资产列表/上传/审核路径；[licensing.rs](../../../gui/src-tauri/src/licensing.rs#L1004-L1036) 有私有资产列表与下载；三者没有形成公开作者转化链。
- **差距类型 / 量级 / 优先级**：官网与转化 + 商业机制 + 产品能力；**L / P1**。
- **是否正面撞车**：**部分**。不要比插件数量；先聚焦可验证的 Marguerite 工作流/知识/模板资产。
- **排期依赖与退出证据**：依赖 TRUST-01、BILL-06。打通作者申请→bundle 安全扫描→许可/来源/最低版本→人审→签名发布→安装/升级/回滚→下载审计；安装前显示权限、网络端点、脚本、上下文成本与发布者，团队可用私有 registry/allowlist。空态由真实 API 驱动，未过审不可见；先验证免费资产采用，付费 Extension/服务与 Skills/模板/MCP 分成条款分开，作者收益规则在真实交易后另行启用。

### KB-01 · 可共享、可引用的知识空间

- **来源与访问日期**：[Qoder Knowledge Base](https://docs.qoder.com/qoder/knowledge-base)、[Qoder Repo Wiki](https://docs.qoder.com/qoder/repo-wiki)、[Copilot Spaces 协作](https://docs.github.com/en/copilot/how-tos/copilot-on-github/customize-copilot/copilot-spaces/collaborate-with-others)、[Windsurf Context Awareness](https://docs.windsurf.com/context-awareness/overview)，均 **2026-11-07**；证据等级：**官方口径 / 多方官方页面交叉**，详见 [知识生态矩阵](05-knowledge-ecosystem.md)。
- **原文摘录**：Qoder KB 可选“**User or Workspace**”，并区分 Memory、Repo Wiki 与团队维护的 Knowledge Base；Copilot Spaces 有 admin/editor/viewer，查看者仍只能访问自己原本有权访问的来源；Windsurf 则警告管理员加入的 Google Docs“**do not obey individual user access controls**”。
- **Marguerite 当前现状**：[kb/store.rs](../../../core/src/kb/store.rs#L16-L47) 有本地持久文档/hash/来源；[kb/gateway.rs](../../../core/src/kb/gateway.rs#L403-L476) 有 BM25 与混合检索；[rbac/policy.rs](../../../core/src/rbac/policy.rs#L43-L54) 有写权限；[multitenant/resources](../../../server/app/multitenant/resources.py) 是另一套组织资源，没有证明与 KB 同源。
- **差距类型 / 量级 / 优先级**：产品能力 + 协议承载；**L / P1**。
- **是否正面撞车**：**否**。重点不是知识库数量，而是权限、证据与可恢复性。
- **排期依赖与退出证据**：依赖 ORG-02、TRUST-01。区分一次性附件、代码索引、Repo Wiki、精选知识、个人/项目记忆、Rules/Skills；统一 doc/chunk/source/locator/hash/version/acl，答案逐条引用并可回读。空间 ACL 与来源 ACL 必须显式选择“继承来源”或“管理员强制团队可见”，禁止隐式扩权；禁止把 8 层记忆与知识库混成第 9 层。

### KB-02 · 知识生命周期、隐私与停用迁移

- **来源与访问日期**：[Trae Codebase indexing](https://docs.trae.ai/ide/codebase-indexing?_lang=en)、[Trae @ symbols](https://docs.trae.ai/ide/number-sign?_lang=en)、[GitHub Copilot Knowledge Bases 退役通知](https://github.blog/changelog/2025-08-20-sunset-notice-copilot-knowledge-bases/)、[Qoder Workspace Index](https://docs.qoder.com/qoder/indexing)，均 **2026-11-07**；证据等级：**官方口径**。
- **原文摘录**：Trae“**2026-10-22 及之后发布的客户端版本停用 Indexing & Docs**”，替代为 Upload Attachment；GitHub“**Copilot Knowledge Bases 已于 2025-11-01 退役，由 Copilot Spaces 替代**”；Qoder 云端“**Only vector data is retained in the cloud**”。
- **Marguerite 当前现状**：[kb/store.rs](../../../core/src/kb/store.rs#L64-L102) 已记录来源路径、mtime/size 并支持增量重建/移除；[kb/gateway.rs](../../../core/src/kb/gateway.rs#L429-L476) 超过 2000 块降级 BM25；主站没有公开索引上传范围、向量保留、TTL、彻底删除或停用迁移合同，详见 [本地基线](00-local-baseline.md)。
- **差距类型 / 量级 / 优先级**：产品能力 + 协议承载 + 官网与转化；**M–L / P1**。
- **是否正面撞车**：**否**。大厂也退役知识产品，生命周期与迁移可信度比“永久索引”口号更重要。
- **排期依赖与退出证据**：依赖 KB-01、TRUST-01、CHANGE-01。实现来源/commit/分支、最后同步、hash、索引状态、失败原因、重建、TTL、导出、彻底删除、secrets/ignore、云端向量保留与删除 SLA；停用任一知识机制时提供导出、替代入口和旧数据清理证明，不能沿用旧链路隐私承诺。

### DOC-01 · 任务型文档、计费 FAQ 与支持入口

- **来源与访问日期**：[Trae 国际计费文档](https://docs.trae.ai/ide/new-plans-and-billing)、[GitHub Copilot 个人计费](https://docs.github.com/en/copilot/concepts/billing-and-usage/individuals/billing)、[Bolt Referral Troubleshooting](https://support.bolt.new/external-resources/referral-program)、[Qoder Quickstart](https://docs.qoder.com/qoder/quickstart)、[Qoder Feedback](https://docs.qoder.com/qoder/feedback)，均 **2026-11-07**；证据等级：**官方口径 / 多方官方页面交叉**。
- **原文摘录**：Bolt 在邀请文档直接回答“**My friend subscribed but I didn't get a reward**”与“**My reward shows as pending**”；Qoder Quickstart 用小仓库和可运行测试完成首次验证，再引导把持久知识存入 KB/Repo Wiki；Feedback 指导提供复现信息、截图和诊断材料，崩溃诊断上传逐次征求同意。
- **Marguerite 当前现状**：[docs.html](../../../website/docs.html#L197-L210) 是产品说服长页，FAQ 偏能力；[license.html](../../../website/license.html#L21-L36) 没有计费/超额/退款/激活故障文档；全站无公开支持工单或联系入口。
- **差距类型 / 量级 / 优先级**：官网与转化；**M / P1**。
- **是否正面撞车**：**否**。
- **排期依赖与退出证据**：依赖 BILL-01/03/06、ORG-01。形成快速开始、首个可验证任务、把结果保存为知识/Skill 并邀请团队、BYOK、套餐与超额、授权激活、恢复/对账、下载校验、支持工单与诊断授权路径；每篇有适用版本和更新日期，文档动词与真实 CLI/RPC 对账。托管服务上线后再增加组件 status 与事故记录，不制作静态假状态页。

### TRUST-02 · 可复现的客户证据与配对评测

- **来源与访问日期**：[Trae 国际官网](https://www.trae.ai/)、[Trae Cue-Pro 官方博客](https://www.trae.ai/blog/product_update_1229)、[Qoder CN 首页](https://qoder.cn/)、[Qoder 知识工程案例](https://docs.qoder.com/customer-cases/qoder-case-gaode)，均 **2026-11-07**；证据等级：**官方口径 / 多方官方页面交叉**。
- **原文摘录**：Trae 首页在下载 CTA 前放用户评价；Cue-Pro 官方自报接受率提升 **19%**、CPO 提升 **20%**。Qoder 首页展示“**6,000,000+ 开发者**”和真实任务反馈，另以知识工程案例承接团队采纳；这些均属于厂商公开口径，不是独立效果审计。
- **Marguerite 当前现状**：[field-notes.html](../../../website/field-notes.html#L18-L22) 是内部工程复盘，不是客户案例；[Harness 机制计划](../2026-11-07-harness-mechanism-plan.md) 的真实模型对照明确为 **NOT_RUN**，因此官网不能用“效率提升”空泛承诺。
- **差距类型 / 量级 / 优先级**：官网与转化 + 产品能力；**M / P1**。
- **是否正面撞车**：**否**，证据质量比评价数量更重要。
- **排期依赖与退出证据**：W2。发布可复现的 bare vs harness 配对结果、任务集/模型/版本/预算/失败样本与原始文件；客户案例须获得授权并给任务前后证据。未运行的栏目保持 NOT_RUN，不用匿名赞美或虚构 Logo 填坑。

### CHANGE-01 · 机器可读日志、弃用与迁移台账

- **来源与访问日期**：[Trae v1.4.2](https://docs.trae.ai/ide/changelog#f67d4af9)、[Cursor Referral](https://cursor.com/help/account-and-billing/referral-program)、[Coze 企业下线公告](https://docs.coze.cn/enterprise-plan-discontinuation-notice)、[Qoder 下载与停运公告](https://qoder.cn/download)、[Qoder IDE 1.34.0](https://changelog.qoder.cn/ide#1.33.0)，均 **2026-11-07**；证据等级：**官方口径 / 多方官方页面交叉**。
- **原文摘录**：Trae“**Removed the built-in Vue-Official extension**”；Cursor“**New referral invites and referral rewards are no longer available**”；Coze 给出停售与最终服务日期；Qoder 写明“**Quest 视窗已下线**”并给 Desktop/Editor 两种继续路径，QoderWork 停运公告同时提供任务记录、技能与记忆的导入方向。
- **Marguerite 当前现状**：[changelog.html](../../../website/changelog.html#L24-L121) 有当前与部分历史版本，但以功能/修复为主，缺少结构化发布数据、影响面、弃用日期、迁移指令与套餐变更索引。
- **差距类型 / 量级 / 优先级**：官网与转化 + 商业机制；**M / P1**。
- **是否正面撞车**：**否**。
- **排期依赖与退出证据**：依赖 BILL-04。以单一数据源生成网页与机器可读 feed；每条含版本、日期、地区、类型、影响对象、所需动作、旧/新行为和证据链接； pricing/模型/权益下线能自动出现在迁移页，文档链接门禁通过。

### CLAUDE-02 · 完整价格维度与真实型号验收

- **来源与访问日期**：[Kimi API 定价](https://platform.kimi.com/docs/pricing/chat)、[GitHub 个人计费](https://docs.github.com/en/copilot/concepts/billing-and-usage/individuals/billing)、[Claude 承载专篇](04-claude-carrier-fit.md)，均 **2026-11-07**；证据等级：**官方口径**。
- **原文摘录**：Kimi 同页区分输入、输出、缓存命中、缓存写入与 Batch；GitHub 明确“**Unused credits are forfeited**”。价格不仅是输入/输出两个数字，额度是否结转也改变真实成本。
- **Marguerite 当前现状**：[BillingBasis](../../../core/src/model/capability_matrix.rs#L109-L185) 只表达输入/输出/request/free；[seed_models.json](../../../core/src/model/seed_models.json#L117-L159) 的基础价是本地声明，尚无本轮真实账单对账。
- **差距类型 / 量级 / 优先级**：计量计费 + 协议承载；**M–L / P1**。
- **是否正面撞车**：**否**。
- **排期依赖与退出证据**：依赖 CLAUDE-01、BILL-05。扩展 dated price spec 覆盖 cache read/write、长上下文、时段、批次、结转与价格来源；每个 Claude 型号完成普通、思考、工具、图像、长上下文、缓存和故障验收，任一未测不得写“全能力承载”。

---

## 6. W3 · 规模化选项

### GROW-02 · 大使申请、素材与社区支持

- **来源与访问日期**：[Qoder CN 大使计划](https://ambassador-program-6pmlhfuf2fg.qoder.website/?spm=5176.28644950.0.0.4c9179bbQ3pTbT)、[Cursor Ambassadors](https://cursor.com/ambassadors)、[Claude Community Ambassadors](https://claude.com/community/ambassadors)、[Replit Campus Leaders](https://community-hub.replit.app/campus-leaders)，均 **2026-11-07**；证据等级：**官方口径 / 多方官方页面交叉**。
- **原文摘录**：Qoder“**全年享有免费 Qoder CN Credits（相当于 559 元/月旗舰版会员额度）**”，活动物料与经费需提前申请，且明确“**不是雇佣岗位或付费代言合作**”；Cursor 提供 Credits 与 meetup 经费；Claude 提供内容、活动经费与预发布但“**doesn't include direct payment**”；Replit 提供 Activation in a Box。
- **Marguerite 当前现状**：主站没有大使申请、行为准则、品牌素材、活动支持或归因页；[market.html](../../../website/market.html#L21-L36) 仍是空态。当前没有足够真实资产与案例支撑大规模招募。
- **差距类型 / 量级 / 优先级**：商业机制 + 官网与转化；**M / P2**。
- **是否正面撞车**：**否**，但不应以头衔和贴纸替代社区成果。
- **排期依赖与退出证据**：依赖 ECO-01、TRUST-02。形成申请/审核、行为准则、品牌 kit、示例任务、活动预算审批、内容授权、贡献台账与退出机制；先小规模验证真实案例和活动，不公开承诺未批经费或现金比例。

### GROW-03 · 企业伙伴 deal registration 与现金结算

- **来源与访问日期**：[Lovable Solution Partner Rules](https://solutions-partner-program-rules.lovable.app/)、[Bolt Referral](https://support.bolt.new/external-resources/referral-program)，均 **2026-11-07**；证据等级：**官方口径**。
- **原文摘录**：Lovable 四档为 **0%/10%/15%/20%**，“**Only enterprise subscriptions that are sold count as an eligible lead**”，lead 排他 6 个月、最低 payout $500、2026 年交易统一 2027-01-31 支付；Bolt 现金推荐由 Cello 处理并冻结 30 天。
- **Marguerite 当前现状**：没有伙伴等级、deal registration、冲突归因、税务表单、佣金账或支付渠道；[server payments](../../../server/app/multitenant/payments.py#L57-L118) 只覆盖客户订单沙箱，不是伙伴结算。
- **差距类型 / 量级 / 优先级**：商业机制；**L / P2**。
- **是否正面撞车**：**是，若在没有企业客户与交付伙伴时就复制完整伙伴网络。** 大厂已有渠道与品牌，应先做少量联合交付。
- **排期依赖与退出证据**：依赖 ORG-01、ECO-01、TRUST-02 及真实成交。先建 partner 申请、lead 排他、客户授权、交付验收、退款/税务/发票与结算台账；佣金率、门槛和支付日必须经单位经济与法务审批，不能照抄 Lovable/Bolt 数字。

---

## 7. 明确不进入本轮 backlog 的事项

- **不逐页复制竞品功能，不另起独立通用 Work 产品。** Trae 的 Work→新 TRAE 融合只支持继续统一 Marguerite 四入口与数据迁移；具体创作台命令和 Wish 主链已由 [既有 IA](../2026-11-07-multimedia-workbench/02-wish-workbench-ia.md) 覆盖，不重复立项。
- **不重写知识库、任务引擎或支付编排。** 分别复用现有 KB、多租户资源/配额和 PSP；确需新增的只是统一投影与对账。
- **不预设返利比例、校园折扣或套餐价格。** 这些数字需要真实成本、税务、客户与所有者决策；本 backlog 只要求机制可配置和证据完整。
- **不把“接更多模型”“更大窗口”“更多 Agent 名称”当差异化项目。** 竞争优势必须由同模型任务结果、恢复与证据来证明。
