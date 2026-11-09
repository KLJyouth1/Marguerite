# Qoder CN 官网 IA、定价与大使计划研究

- **研究性质：** research-only；仅整理已实际读取的 Qoder CN 官方页面、官方文档与公开 HTML，不继续无限扩抓。
- **统一访问日期：** 2026-11-07。
- **覆盖范围：** 官网信息架构、页面目的与 CTA、个人/团队/企业定价、Credits 计量、免费限制与超限、资源包、折扣与时段机制、服务账号后付费、大使计划及未核实字段。
- **证据标签：**
  - **官方口径**：官方定价、文档、公告、活动或企业页面直接披露。
  - **多方交叉**：两个以上官方页面相互印证；不代表独立媒体验证。
  - **无法核实**：公开页面缺字段、需登录、页面冲突或抓取失败。
- **引用方式：** 正文 `[cite:N]` 均链接至对应官方页面，完整来源见文末 [Sources](#sources)。除另有说明外，每条引用访问日期均为 **2026-11-07**。
- **边界提醒：** Qoder CN 与 Qoder 国际版的 Credits 不等价、不可互通；“Qoder CN（全家桶）”“Qoder CN（原灵码）”“通义灵码（存量）”是不同产品线/合同口径，价格不得混用。

---

## 1. 官网信息架构（IA）

| 页面 | 页面目的 | 面向对象 | 主要内容与 CTA | 已核实跳转路径 |
|---|---|---|---|---|
| [Qoder CN 首页](https://qoder.cn/) [cite:1](https://qoder.cn/) | 获客、说服、产品家族分流 | 开发者、创作者、企业、集成方 | “你的智能体工作台”；分产品下载；“查看 Agent SDK”“查看 Cloud Agents”“体验 QoderWake”“体验 Qoder 企业版” | 首页 → Desktop / IDE / JetBrains / CLI / Mobile 下载；→ Agent SDK；→ Cloud Agents；→ QoderWake；→ Enterprise；FAQ → Pricing |
| [全新 Qoder / Desktop](https://qoder.cn/qoder) [cite:2](https://qoder.cn/qoder) | 获客、说服 | 软件开发及日常工作的个人与团队 | Harness、多模型、Browser Use、Computer Use、团队协作、跨端任务、扩展生态；明确 CTA“体验 Qoder 移动版” | Desktop → Mobile；首页及下载页 → Desktop 安装 |
| [Qoder CN IDE](https://qoder.cn/ide) [cite:3](https://qoder.cn/ide) | 获客、说服 | 需要完整 AI IDE 的开发者 | 编程智能体、Experts、Agentic Chat、NEXT、RepoWiki、Rules/Commands/MCP；展示 macOS、Windows、Linux 下载入口 | IDE → 下载页对应平台；Security 页也会回链 IDE |
| [JetBrains 插件](https://qoder.cn/jetbrains) [cite:4](https://qoder.cn/jetbrains) | 获客、说服 | IntelliJ IDEA、PyCharm 等 JetBrains 用户 | 后端框架、数据库 Schema、AST、调试调用栈和 Inspection 能力 | JetBrains 页 → 下载页 → JetBrains Marketplace 或 ZIP |
| [Qoder CN CLI](https://qoder.cn/cli) [cite:5](https://qoder.cn/cli) | 获客、说服、文档 | 终端开发者、CI/CD 与工具链接入方 | 终端 Agent、脚本、管道、ACP、Code Review；主要行动是复制各平台安装命令 | CLI → 安装命令；下载页 → CLI 最近更新 |
| [Qoder CN Mobile](https://qoder.cn/mobile) [cite:6](https://qoder.cn/mobile) | 获客、说服、跨端协同 | 需要远程审批和跟进任务的用户 | iOS、Android、HarmonyOS；远程控制、云端任务、审批、验收；部分能力明确标为“即将支持” | Mobile → 下载页 → App Store / APK / 华为应用市场 |
| [Agent SDK](https://qoder.cn/agent-sdk) [cite:7](https://qoder.cn/agent-sdk) | 获客、生态、说服、文档 | SaaS 厂商、企业集成方、研发平台团队 | Agent Harness、长程任务、上下文、检查点、子 Agent、权限与审计；CTA“查看文档” | Agent SDK → `docs.qoder.cn/cli/sdk/overview` |
| [Cloud Agents](https://qoder.cn/cloud-agents) [cite:8](https://qoder.cn/cloud-agents) | 获客、生态、说服 | 需要 Agent as a Service 的开发者和企业 | Agent Runtime、Sandbox、API、Template、Identity、Vault、Batch、可观测性；本次文本抓取未获得明确按钮文案 | 首页 → Cloud Agents；文档首页 → Cloud Agents Overview |
| [QoderWake CN](https://qoder.cn/qoderwake) [cite:9](https://qoder.cn/qoderwake) | 获客、说服 | 需要数字员工和 IM 自动化的个人及组织 | IM/定时/Hooks/API 触发、多岗位协作、长期记忆、权限审批；CTA“立即下载 / 所有下载” | QoderWake → `download?product=qoderwake` |
| [Enterprise](https://qoder.cn/enterprise) [cite:10](https://qoder.cn/enterprise) | 获客、说服、信任 | 企业管理者、平台与合规团队 | 企业知识引擎、度量、身份、权限、预算、审计、安全认证；首页入口文案为“体验 Qoder 企业版” | 首页 → Enterprise；计费文档 → 阿里云购买页；本次未获取 Enterprise 页按钮目标 |
| [Pricing](https://qoder.cn/pricing?client=qoder) [cite:11](https://qoder.cn/pricing?client=qoder) | 定价、转化 | 个人、团队、企业 | 个人订阅、企业订阅、会员卡、Add-on Packs、功能比较 | Pricing → 订阅；计费文档 → Teams / Enterprise / VPC 阿里云购买页 |
| [Download](https://qoder.cn/download) [cite:12](https://qoder.cn/download) | 获客、转化、文档 | 全部产品用户 | Desktop、Mobile、IDE、JetBrains、CLI、QoderWake 下载；含 QoderWork 运营调整通知 | Download → 各安装包、应用商店、产品文档、最近更新 |
| [Marketplace](https://qoder.cn/marketplace) [cite:13](https://qoder.cn/marketplace) | 生态 | Agent 用户、技能和插件创作者 | Skills、Plugins；MCP 显示“敬请期待”；“创建、分享、帮助更多人” | 官网 Footer → Marketplace；本次未获取创建入口目标 |
| [Qoder Security](https://qoder.cn/security) [cite:14](https://qoder.cn/security) | 说服、信任、文档 | 开发者、企业安全与研发管理团队 | L1/L2/L3 扫描、验证和自动修复；CTA“操作指南”“用户实践” | Security → IDE / CLI；→ 操作指南；→ 用户实践 |
| [官方文档](https://docs.qoder.cn/) [cite:15](https://docs.qoder.cn/) | 文档、信任、转化 | 所有用户、管理员、集成方 | 产品家族、快速开始、账号订阅、计费、企业、SDK、Cloud Agents、Mobile 等 | 文档 → 各产品指南、计费说明、购买入口、服务账号 |
| [CN 更新日志](https://changelog.qoder.cn/app) [cite:16](https://changelog.qoder.cn/app) | 文档、信任、持续留存 | 现有用户、管理员、研究者 | 全产品版本历史；CTA“立即获取” | Changelog → Download；侧栏 → App、IDE、Plugin、CLI、SDK、Cloud Agents、QoderWake、Mobile |
| [Qoder CN 大使计划](https://ambassador-program-6pmlhfuf2fg.qoder.website/?spm=5176.28644950.0.0.4c9179bbQ3pTbT) [cite:17](https://ambassador-program-6pmlhfuf2fg.qoder.website/?spm=5176.28644950.0.0.4c9179bbQ3pTbT) | 生态、获客、社区共创 | 深度用户、创作者、教育者、社区组织者 | 权益、申请要求、评审和 FAQ；CTA“立即申请” | Ambassador → 钉钉申请表单 |
| [Qoder CN 用户协议](https://qoder.cn/product-service) [cite:18](https://qoder.cn/product-service) | 信任、法律合规 | 全部用户 | 服务主体、协议范围、服务规则；更新日期“2026年5月20日” | Footer → 服务条款 |
| [Qoder CN 隐私政策](https://qoder.cn/privacy-policy) [cite:19](https://qoder.cn/privacy-policy) | 信任、法律合规 | 全部用户 | 信息收集、Cookie、共享、保存、未成年人及联系方式；更新日期“2026年6月3日”，生效日期“2026年6月10日” | Footer → 隐私政策 |
| [Activities](https://qoder.cn/activities) | 获客、活动运营 | 个人及企业用户 | Footer 存在该入口；本次抓取超时，页面内容及 CTA **无法核实** | Footer → Activities |
| [Qoder CN Blog](https://qoder.cn/blog) | 内容获客、说服 | 潜在及现有用户 | 本次抓取返回首页内容；`blog.qoder.cn` 返回空内容，独立博客 IA **无法核实** | HTML 元数据声明 Blog；实际跳转本次未核实 |
| [Contact Sales](https://qoder.cn/contact-sales) | 企业转化 | 企业采购者 | 本次抓取返回首页内容，独立联系销售页 **无法核实** | 企业方案咨询入口目标本次未核实 |

---

## 2. 个人订阅

| 档位 | 月付原文 | 年付原文 | Credits 与主要权益 | 证据 |
|---|---:|---:|---|---|
| 体验版 | **“¥0”** | 官方页未披露年付 | **“有限的体验额度，含为期 2 周的试用及 300 Credits”**；有限次数补全 | [Pricing](https://qoder.cn/pricing?client=qoder) [cite:11](https://qoder.cn/pricing?client=qoder)、[计费说明](https://docs.qoder.cn/product-overview/billing-description) [cite:20](https://docs.qoder.cn/product-overview/billing-description)，**多方交叉** |
| 专业版 Pro | **“¥59 /月”** | **“637.20 元/年（原价 708 元，优惠 10%）”** | **“2,000 Credits / 月”**；更多对话与 Agent 请求、Repo Wiki、专家团等 | 同上；月付为**多方交叉**，年付为**官方口径** |
| 高级版 Pro+ | **“¥169 /月”** | **“1,825.20 元/年（原价 2,028 元，优惠 10%）”** | **“6,000 Credits / 月”**；包含 Pro 全部功能，面向更专业、高频场景并优先体验新功能 | 同上 |
| 旗舰版 Ultra | **“¥559 /月”** | **“6,037.20 元/年（原价 6,708 元，优惠 10%）”** | **“20,000 Credits / 月”**；重度用户、高性能旗舰套餐、优先体验新功能 | 同上 |

补充事实：

- 个人付费方式均为**预付费订阅**，计费单位为“月”。[cite:20](https://docs.qoder.cn/product-overview/billing-description)
- Pricing 页称个人版支持 Desktop、JetBrains、CLI、QoderWork、QoderWake、Mobile，并明确写有 **“VSC 插件停止演进”**。[cite:11](https://qoder.cn/pricing?client=qoder)
- **会员卡：** Pricing 页存在该标签，但本次未获取其价格、Credits、有效期或兑换规则，记为 **“官方页存在入口；具体字段本次未获取/无法核实”**。

---

## 3. Teams、Enterprise、Enterprise VPC 与服务账号

以下为 **Qoder CN（全家桶）** 当前文档价格，不与“原灵码”产品线的 99 元企业标准版混用。

| 档位 | 单价原文 | Credits | 起购数量 | 关键权益 | 证据 |
|---|---:|---|---|---|---|
| 团队版 Teams | **“99 元 / 席位·月”** | **“3,000 Credits / 席位·月”** | **“1 席位起”** | 集中计费、管理员控制台、SSO | [计费说明](https://docs.qoder.cn/product-overview/billing-description) [cite:20](https://docs.qoder.cn/product-overview/billing-description)，官方口径 |
| 企业标准版 Enterprise | **“149 元 / 席位·月”** | **“3,000 Credits / 席位·月，可团队共享”** | **“10 席位起”** | 群组权限与计费、模型策略、插件下发、私有能力市场、审计、优先支持 | 同上 |
| 企业专属版 Enterprise VPC | **“199 元 / 席位·月”** | **“3,000 Credits / 席位·月，可团队共享”** | **“50 席位起”** | 独立实例与存储、专有网络、访问控制、IP 白名单 | 同上 |
| 服务账号 SA 后付费 | **“0.046 元 / credit”** | 按实际消耗结算，不占用成员席位 | 按组织开通 | 面向自动化任务、Agent、非人工应用；可设单 SA 周期用量上限 | [服务账号](https://docs.qoder.cn/enterprise/service-account) [cite:21](https://docs.qoder.cn/enterprise/service-account)，官方口径 |

企业计费补充：

- Teams、Enterprise、Enterprise VPC 均支持**按月或按年**；年付实付总额和优惠以订单为准。[cite:20](https://docs.qoder.cn/product-overview/billing-description)
- Enterprise 成员移出组织后，席位回到待分配状态，当前周期可再分配。
- Teams 席位中的 Credits 一旦被使用，该席位在当前周期绑定成员，不能再分配给其他人。
- Enterprise VPC 不支持 Qoder Cloud Agents；其他个人版、Teams、Enterprise 支持文档列出的完整客户端。
- “Qoder CN（原灵码）”另列企业标准版 **99 元/席位·月**、企业专属版 **199 元/席位·月**。这是不同产品线，不应据此把全家桶 Enterprise 的 149 元判为页面矛盾。
- 2026-05-20 前的“通义灵码（存量）”价格 **79 元/席位·月、159 元/席位·月**只用于存量合同查询，不是当前新购价格；原个人专业版在存量表写作“限时免费 59 元 / 月”。

---

## 4. Add-on / 共享资源包

| 资源包 | 价格与步长 | 有效期 | 适用与到期规则 |
|---|---|---|---|
| 个人资源包 | **“40 元 / 1,000 Credits”**；步长 **1,000 Credits** | **“自购买日起 1 个月”** | Pro / Pro+ / Ultra；一次性预付费、无自动续费；到期未用完自动清零 |
| 企业共享资源包·3 个月 | **“80 元 / 2,000 Credits”**；步长 **2,000 Credits** | **“自购买日起 3 个月”** | Teams、Enterprise；不支持退款 |
| 企业共享资源包·1 年 | **“120 元 / 3,000 Credits”**；步长 **3,000 Credits** | **“自购买日起 1 年”** | Teams、Enterprise；不支持退款 |

来源：[Pricing](https://qoder.cn/pricing?client=qoder) [cite:11](https://qoder.cn/pricing?client=qoder)、[计费说明](https://docs.qoder.cn/product-overview/billing-description) [cite:20](https://docs.qoder.cn/product-overview/billing-description)；个人包为**多方交叉**，企业包为**官方口径**。

文档另列“Qoder CN（原灵码）”企业资源包 **80 元 / 2,000 Credits、有效期 3 个月**。文档特别提醒：全家桶企业成员共享资源包**不适用于 Enterprise VPC**，也不能把它当作 SA 后付费的开通状态。

---

## 5. 免费层、超限与重置

| 项目 | 官方事实 | 来源与等级 |
|---|---|---|
| 免费试用 | 新用户获得 **“为期 2 周的 Pro 试用及 300 Credits”**；首页 FAQ 写明试用后可升级，或不操作而自动降级为免费版 | [首页 FAQ](https://qoder.cn/) [cite:1](https://qoder.cn/)、[计费说明](https://docs.qoder.cn/product-overview/billing-description) [cite:20](https://docs.qoder.cn/product-overview/billing-description)，**多方交叉** |
| 试用账号限制 | **“专业试用版每名用户仅限一个账号。任何额外创建的试用账号将被暂停使用。”** | [首页](https://qoder.cn/) [cite:1](https://qoder.cn/)，官方口径 |
| Credits 用尽 | 高级模型及 Agent 等高消耗功能不可用；自动切换基础模型，保留有限代码补全；可购资源包或等待下一周期 | [Credits](https://docs.qoder.cn/product-overview/credits) [cite:22](https://docs.qoder.cn/product-overview/credits)，官方口径 |
| Plan Credits 重置 | 以购买日为准而非自然月；未用完额度不累计，周期末归零重置 | 同上 |
| 扣减顺序 | 优先消耗最早到期 Credits；到期时间相同时先 Plan、后 Add-on | 同上 |
| 失败请求 | **“模型调用失败时不扣减 Credits，仅在调用成功时计费。”** | 同上 |
| 实际消耗 | 由任务复杂度和模型决定；Agent 请求通常为 Ask 的 **“2–4 倍”**，该倍数是官方异常排查页的参考说明，不是固定报价 | 同上 |
| CN 与国际版互通 | **“Qoder CN 与 Qoder 定价不同，两者的 Credits 不等价，不可互通使用。”** | 同上 |
| 税费 | 价格不含适用税费，最终税额取决于账单地址、税务登记号等 | [首页 FAQ](https://qoder.cn/) [cite:1](https://qoder.cn/)，官方口径 |
| 自动续费扣款 | 企业版周期到期前 **9 天**扣款，个人版到期前 **1 天**扣款；失败则下一周期不可用 | [计费说明](https://docs.qoder.cn/product-overview/billing-description) [cite:20](https://docs.qoder.cn/product-overview/billing-description)，官方口径 |

---

## 6. 折扣、加赠与时段机制

| 机制 | 官方原文与条件 | 时间状态（访问日） |
|---|---|---|
| 个人年付 | Pro / Pro+ / Ultra 年付均写明 **“优惠 10%”** | 当前计费文档仍展示 [cite:20](https://docs.qoder.cn/product-overview/billing-description) |
| 专业版首次月付 | **“首月从 59 元直降至 19.9 元，包含 2000 Credits”**；仅限从未成功付费的 CN 个人账号，数量有限，以 Pricing 和实际支付为准 | 2026-10-31 10:00 开始；结束时间待公告 [cite:23](https://docs.qoder.cn/events/purchase-offer) |
| 高级版首次月付 | 169 元，原 6,000 Credits 外加赠 **6,000 Qwen 专属 Credits**，首月合计 12,000 | 同上；加赠 30 个自然日有效 |
| 首次年付加赠 | Pro 年付 637.2 元，首月加赠 2,000；Pro+ 年付 1,825.2 元，首月加赠 6,000 | 仅首月加赠；次月恢复套餐额度 |
| 月付续费/升级/过期重开 | Pro / Pro+ / Ultra 分别加赠 **1,000 / 2,000 / 3,000 Qwen 专属 Credits** | 2026-10-21 00:00 开始；年付不参与；每个自然月每人一次 [cite:24](https://docs.qoder.cn/events/renewal-offer) |
| Qwen3.8-Max 错峰 | 标准 0.5x；08:00–22:00 无折扣；22:00–08:00 **“0.25x（5 折）”** | 2026-08-03 开始，结束未公布 [cite:25](https://docs.qoder.cn/product-overview/qwen-3-7-series-model-staggering-discount) |
| Qwen3.7-Max 错峰 | 标准 0.5x；错峰 **“0.1x（2 折）”** | 2026-06-23 开始，结束未公布 |
| Qwen3.7-Plus 错峰 | 常规 0.1x；错峰 **“0.04x（4 折）”** | 2026-06-23 开始，结束未公布 |
| Qwen3.8-Flash 机制变更 | 免费期于 **“2026 年 11 月 6 日 24:00”**结束；11 月 7 日起错峰 **0.04×（4 折）**，常规 0.1× | **访问日当天已由免费转为错峰折扣** [cite:26](https://docs.qoder.cn/events/flashoffer) |
| 每日领取 | 每日 10:00 后可在 Qoder CN Desktop 主动领取 **“100 通用 Credits”**；每轮一次、不可补领、每笔 30 天有效 | 2026-09-18 10:00 开始，结束另行公告；企业订阅不适用 [cite:27](https://docs.qoder.cn/events/100credits) |

错峰活动页的参与条件原文列出 **“Pro Trial / Pro / Teams”**，未在该栏明确列出 Pro+ / Ultra；本报告不自行扩写覆盖范围。其 FAQ 又说明不在 Pro Trial 且 Credits 已用尽的社区版用户无法使用高级模型，不适用该活动。

**文档不一致提醒：**“Qwen 系列模型特惠折扣”页的折扣表尚未列出 Qwen3.8-Flash，但 Flash 专页明确写明其自 11 月 7 日起转为 0.04× 错峰折扣。本报告保留两处原文，不擅自合并成一张“统一费率表”。[cite:25](https://docs.qoder.cn/product-overview/qwen-3-7-series-model-staggering-discount) [cite:26](https://docs.qoder.cn/events/flashoffer)

---

## 7. Qoder CN 大使计划

来源：[Qoder CN 大使计划](https://ambassador-program-6pmlhfuf2fg.qoder.website/?spm=5176.28644950.0.0.4c9179bbQ3pTbT) [cite:17](https://ambassador-program-6pmlhfuf2fg.qoder.website/?spm=5176.28644950.0.0.4c9179bbQ3pTbT)，2026-11-07，官方口径。

| 字段 | 页面真实内容 |
|---|---|
| 计划性质 | 面向所有用户的共创计划，不是雇佣岗位，也不是付费代言合作 |
| 基本资格 | **“年满 18 岁”**；认同 Qoder CN，乐于创造与分享；面向全国 |
| 评审侧重 | 深度使用 Qoder CN、真实实践、真实影响力、社区连接潜力、希望带来的价值 |
| 粉丝/社群要求 | 不强制大量粉丝或大社群；更看重真实影响力、持续实践和连接能力 |
| 技术专家要求 | 不需要；开发者、创作者、教育者、社区组织者、行业实践者均可 |
| 名额 | 每期名额有限，择优邀请；合适申请者会收到团队进一步联系 |
| 既有大使 | 也需要重新申请；过往参与和贡献纳入评审参考 |
| Credits 权益 | **“全年享有免费 Qoder CN Credits（相当于 559 元/月旗舰版会员额度）”** |
| 内测 | 优先参与 Qoder CN 内测 |
| 活动支持 | 官方活动物料与经费支持，**需要提前申请通过** |
| 官方认可 | 大使徽章及编号；有机会官方渠道展示、专访 |
| 社群与共创 | 官方社群、与团队直接交流、参与产品共创、专属活动邀请 |
| 周边 | 限定 Qoder 周边及不定期专属福利 |
| 大使职责 | 分享方法、作品和踩坑经验；发起交流/共创；把社区真实声音带回团队；任期内持续参与 |
| 主要 CTA | “立即申请”，跳钉钉表单 |
| 返利比例 | **官方页未披露/无法核实** |
| 结算方式/周期 | **官方页未披露/无法核实**；页面还明确不是付费职位 |
| Cookie / 归因期 | **官方页未披露/无法核实** |
| 推广链接/专属折扣码 | **官方页未披露/无法核实** |
| 任期具体长度 | **官方页未披露/无法核实**，仅出现“在任期内持续参与” |
| 素材下载包 | **官方页未披露/无法核实**；仅明确活动物料支持需提前申请 |

---

## 8. 关键原文摘录

1. **个人年付折扣**  
   > “59 元/月；637.20 元/年（原价 708 元，优惠 10%）”  
   来源：[计费说明](https://docs.qoder.cn/product-overview/billing-description) [cite:20](https://docs.qoder.cn/product-overview/billing-description)，官方口径。

2. **Credits 用尽后的行为**  
   > “高级模型（Agent 模式等高消耗功能）将不可用。”  
   > “系统自动切换到基础模型，继续提供有限的代码补全等基础能力。”  
   来源：[Credits](https://docs.qoder.cn/product-overview/credits) [cite:22](https://docs.qoder.cn/product-overview/credits)，官方口径。

3. **大使权益**  
   > “全年享有免费 Qoder CN Credits（相当于 559 元/月旗舰版会员额度）”  
   来源：[大使计划](https://ambassador-program-6pmlhfuf2fg.qoder.website/?spm=5176.28644950.0.0.4c9179bbQ3pTbT) [cite:17](https://ambassador-program-6pmlhfuf2fg.qoder.website/?spm=5176.28644950.0.0.4c9179bbQ3pTbT)，官方口径。

4. **大使不是返利职位**  
   > “Qoder CN大使不是雇佣岗位或付费代言合作，而是一项面向创造者的社区共创计划。”  
   来源：同上。

5. **Mobile 尚未完全交付的能力**  
   > “任务成果，随手验收（即将支持）”  
   > “云端运行，持续在线（即将支持）”  
   来源：[Mobile](https://qoder.cn/mobile) [cite:6](https://qoder.cn/mobile)，官方口径。竞争分析中不应把这两项写成当前已全面可用。

6. **QoderWork 停止运营预告**  
   > “QoderWork CN 将于 2027 年 9 月 5 日正式停止运营。”  
   > “建议您提前迁移至 Qoder CN 桌面版，Qoder CN 桌面版已内置数据导入工具，可导入任务记录、技能与记忆。”  
   来源：[Download](https://qoder.cn/download) [cite:12](https://qoder.cn/download)，官方口径。

---

## 9. 事实与推断分离

### 可直接作为 backlog 证据的官方事实

- Qoder CN 已形成 Desktop、IDE、JetBrains、CLI、Mobile、Agent SDK、Cloud Agents、QoderWake 的多入口产品家族。
- 商业计费同时存在个人订阅、企业席位、共享资源包和 SA 后付费四种机制。
- SA 后付费和 Cloud Agents/Agent SDK 是官方已公开的平台型用量与集成入口。
- 大使计划当前公开权益是产品 Credits、内测、活动物料/经费、官方认可、社群与周边，而非现金返利。

### 仅属研究推断，不能写成官方结论

- **推断：** SA 后付费和 Cloud Agents/Agent SDK 使 Qoder 不仅依赖个人订阅，也具备平台型用量收入入口。官方未披露收入结构，不能推断收入占比。
- **推断：** 大使计划当前更偏社区共创和产品采用，而不是现金联盟营销。依据是页面明确“不是付费代言”，且未披露返利、结算或归因期。
- **不可推断：** 不能因某产品页存在下载入口就推断所有展示能力均已 GA；Mobile 页面明确存在“即将支持”。

---

## 10. 抓取失败、动态渲染与未核实字段

| 项目 | 结果与影响 |
|---|---|
| Pricing 动态标签 | 文本抓取成功读取个人月付、Add-on 和部分比较表；年付、企业价格和完整规则通过官方计费文档补齐。会员卡标签存在，但其价格与权益**本次未获取/无法核实**。 |
| Pricing 动态浏览器 | 一次浏览器会话后来回到 `about:blank`，未据此作任何页面结论；改用官方 Pricing 文本、官方文档及公开 HTML。 |
| Ambassador | 公开页读取成功，未遇到登录或验证码；申请表单本身未提交、未登录。返利、结算、Cookie、归因期等字段因页面未披露而缺失。 |
| Activities | 抓取超时，标记 **无法核实**，未重复等待。 |
| `qoder.cn/blog` | 返回首页内容；`blog.qoder.cn` 返回空内容。博客独立 IA **无法核实**。 |
| `qoder.cn/contact-sales` | 返回首页内容，独立销售联系页 **无法核实**。 |
| `qoder.cn/changelog` | 返回首页内容；实际可用 CN 更新日志位于 `changelog.qoder.cn`。 |
| 登录、验证码、授权 | 未等待任何人工接管，未提交任何表单，未访问需要授权的用量、订单或企业控制台。 |
| 官方未披露数据 | 大使返利/结算/归因、会员卡详细价格、活动页内容、独立销售页内容均保留为“官方页未披露/本次未获取”，未作估算。 |

---

## Sources

1. [Qoder CN 首页](https://qoder.cn/)
2. [全新 Qoder / Desktop](https://qoder.cn/qoder)
3. [Qoder CN IDE](https://qoder.cn/ide)
4. [Qoder CN JetBrains 插件](https://qoder.cn/jetbrains)
5. [Qoder CN CLI](https://qoder.cn/cli)
6. [Qoder CN Mobile](https://qoder.cn/mobile)
7. [Qoder Agent SDK](https://qoder.cn/agent-sdk)
8. [Qoder Cloud Agents](https://qoder.cn/cloud-agents)
9. [QoderWake CN](https://qoder.cn/qoderwake)
10. [Qoder Enterprise](https://qoder.cn/enterprise)
11. [Qoder CN Pricing](https://qoder.cn/pricing?client=qoder)
12. [Qoder CN Download](https://qoder.cn/download)
13. [Qoder Marketplace](https://qoder.cn/marketplace)
14. [Qoder Security](https://qoder.cn/security)
15. [Qoder CN 官方文档](https://docs.qoder.cn/)
16. [Qoder CN 更新日志](https://changelog.qoder.cn/app)
17. [Qoder CN 大使计划](https://ambassador-program-6pmlhfuf2fg.qoder.website/?spm=5176.28644950.0.0.4c9179bbQ3pTbT)
18. [Qoder CN 用户协议](https://qoder.cn/product-service)
19. [Qoder CN 隐私政策](https://qoder.cn/privacy-policy)
20. [Qoder CN 计费说明](https://docs.qoder.cn/product-overview/billing-description)
21. [Qoder CN 服务账号](https://docs.qoder.cn/enterprise/service-account)
22. [Qoder CN Credits](https://docs.qoder.cn/product-overview/credits)
23. [首次付费特惠](https://docs.qoder.cn/events/purchase-offer)
24. [续费活动](https://docs.qoder.cn/events/renewal-offer)
25. [Qwen 系列模型特惠折扣](https://docs.qoder.cn/product-overview/qwen-3-7-series-model-staggering-discount)
26. [Qwen3.8-Flash 机制变更](https://docs.qoder.cn/events/flashoffer)
27. [每日领取 100 Credits](https://docs.qoder.cn/events/100credits)
