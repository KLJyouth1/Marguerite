# Kimi、智谱、豆包/Coze/火山方舟、Replit、Lovable、Bolt 商业机制研究

- **研究性质：** research-only；本文仅整理既定研究结果，不引入媒体价格作为锚点。
- **统一访问日期：** 2026-11-07。
- **覆盖范围：** 公开定价档位与周期、币种、计量单位、免费限制与超限行为、折扣与年付/学生/时段机制、企业版和销售 CTA、官方大使/校园/分销/邀请返利计划、API 与席位边界、冲突及未核实项。
- **证据标签：**
  - **官方口径**：官方定价、文档、公告、活动或企业页面直接披露。
  - **多方交叉**：两个以上官方页面相互印证；官方页面冲突时另标“无法核实”。
  - **单一爆料**：只有单一非官方来源；本文不以此锚定价格。
  - **无法核实**：公开页面缺字段、需登录、页面冲突或抓取失败。
- **引用方式：** 正文 `[cite:N]` 均链接至对应官方页面，完整来源见文末 [Sources](#sources)。除另有说明外，每条引用访问日期均为 **2026-11-07**。

> **边界提醒：** 工作台订阅、团队席位、内部 credits/AFP/token 与标准模型 API 是不同计费体系，不能互相换算或把 token 单价当成席位价。智谱“拼好模”已结束；扣子积分在访问日前刚换单位；扣子个人版和企业版均有已公告的后续变更；火山方舟部分限时活动在访问日后一天即截止，使用时必须保留时间限定。

---

## 1. Kimi

### 1.1 国内会员、企业与超额机制

| 产品/档位 | 公开价格与周期 | 计量、免费限制及超额行为 | 证据 |
|---|---|---|---|
| Free | ¥0；Agent 基础额度，官方未给绝对数值 [cite:2](https://www.kimi.com/resources/kimi-k2-7-code-pricing) | 会员功能共享月度额度池，按实际 token 用量扣减；Plus 及以上才有 Kimi Code [cite:1](https://www.kimi.com/help/membership/membership-pricing) | 官方口径，2026-11-07 |
| Go | 连续包月 ¥49；连续包年 ¥468，折合 ¥39/月 [cite:1](https://www.kimi.com/help/membership/membership-pricing) | 不含 Kimi Code；包月和包年均按月刷新共享额度，未用额度不结转 | 官方口径，2026-11-07 |
| Plus | 连续包月 ¥99；连续包年 ¥948，折合 ¥79/月 [cite:1](https://www.kimi.com/help/membership/membership-pricing) | 月度共享额度；Kimi Code 有滚动 5 小时限额、无周限额 | 官方口径，2026-11-07 |
| Pro | 连续包月 ¥199；连续包年 ¥1,908，折合 ¥159/月 [cite:1](https://www.kimi.com/help/membership/membership-pricing) | 同上 | 官方口径，2026-11-07 |
| Max | 连续包月 ¥699；连续包年 ¥6,708，折合 ¥559/月 [cite:1](https://www.kimi.com/help/membership/membership-pricing) | 同上 | 官方口径，2026-11-07 |
| Ultra | 连续包月 ¥1,399；连续包年 ¥13,428，折合 ¥1,119/月 [cite:1](https://www.kimi.com/help/membership/membership-pricing) | 同上 | 官方口径，2026-11-07 |
| 超额加油包 | 单次最低充值 ¥25；每日最多充值 10 次、累计 ¥3,000，余额上限 ¥10,000 [cite:3](https://www.kimi.com/help/membership/membership-extra-usage) | 订阅额度耗尽后，进行中的任务可完成，新任务提示额度不足；开启加油包后按实际用量扣人民币余额，余额不过期。费率以平台展示为准，官方只称“近似于 API 价格”，并非固定席位价；企业版不支持 [cite:1](https://www.kimi.com/help/membership/membership-pricing) [cite:3](https://www.kimi.com/help/membership/membership-extra-usage) | 官方口径，2026-11-07 |
| Kimi Business | ¥4,200/座/年，约合 ¥350/座/月；2 座起售、年付 ¥8,400 起，单次上限 150 座 [cite:4](https://www.kimi.com/help/kimi-business/kimi-business) | 年度席位订阅，订阅期内增购按剩余天数折算；每月刷新额度。提供在线购买、二维码及 `sales@kimi.com`；大规模 API 另有销售表单 | 官方口径，2026-11-07 |

补充规则：

- 新老会员均受月度共享额度池限制；旧套餐的 Kimi Code 同时保留滚动 5 小时和周限额，新套餐 Plus 及以上取消周限额。[cite:1](https://www.kimi.com/help/membership/membership-pricing)
- 月度额度用完后可等待刷新、升级或开启加油包；余额以人民币显示，先扣限时额度，加油包最后扣。[cite:3](https://www.kimi.com/help/membership/membership-extra-usage)
- Kimi Business 成员接受邀请后获得当期完整额度；组织订阅到期后成员权益冻结，续订恢复。[cite:4](https://www.kimi.com/help/kimi-business/kimi-business)

### 1.2 国际版会员（独立区域，不与国内价格混用）

| 档位 | 月付 | 年付总价 | 年付折合月价 | 证据 |
|---|---:|---:|---:|---|
| Plus | $19/月 | $180/年 | $15/月 | 官方口径，2026-11-07 [cite:62](https://www.kimi.ai/help/membership/membership-overview) |
| Pro | $39/月 | $372/年 | $31/月 | 官方口径，2026-11-07 [cite:62](https://www.kimi.ai/help/membership/membership-overview) |
| Max | $99/月 | $948/年 | $79/月 | 官方口径，2026-11-07 [cite:62](https://www.kimi.ai/help/membership/membership-overview) |
| Ultra | $199/月 | $1,908/年 | $159/月 | 官方口径，2026-11-07 [cite:62](https://www.kimi.ai/help/membership/membership-overview) |

国际版同样是共享月度 credit pool；年付也按月刷新，未用额度不结转。国际旧套餐保留滚动 5 小时和周限额，新套餐 Plus 及以上仅保留滚动 5 小时限额。[cite:62](https://www.kimi.ai/help/membership/membership-overview)

### 1.3 标准 API（与会员/席位分开）

Kimi API 明确“按量计费，不提供订阅制方案”，单位为人民币/百万 token（MTok），不能把下列 token 单价理解为会员席位价。[cite:5](https://platform.kimi.com/docs/pricing/chat)

| API 模型 | 输入 | 输出 | 缓存命中 | 其他 |
|---|---:|---:|---:|---|
| kimi-k3.1-pro | ¥13/MTok | ¥68/MTok | ¥1.30/MTok | 缓存写入 5min ¥13/MTok、1h ¥26/MTok；Batch API 为标准价 60% |
| kimi-k3.1-pro-highspeed | ¥26/MTok | ¥136/MTok | ¥1.30/MTok | 缓存写入 5min ¥26/MTok、1h ¥52/MTok |
| kimi-k3 | ¥20/MTok | ¥100/MTok | ¥2/MTok | 缓存写入 5min ¥20/MTok、1h ¥40/MTok；Batch API 为标准价 60% |
| kimi-k2.7-code | ¥6.50/MTok | ¥27/MTok | ¥1.30/MTok | K2 系列自 2026-10-31 停止向新注册用户开放，官方计划 12 月底全部下线 |
| kimi-k2.7-code-highspeed | ¥13/MTok | ¥54/MTok | ¥2.60/MTok | 同上 |
| kimi-k2.6 | ¥6.50/MTok | ¥27/MTok | ¥1.10/MTok | 同上 |

以上均为 [Kimi API 官方价格页](https://platform.kimi.com/docs/pricing/chat) 直接披露，官方口径，2026-11-07。[cite:5](https://platform.kimi.com/docs/pricing/chat)

### 1.4 大使、邀请返利与校园

| 计划 | 资格与动作 | 奖励、结算、素材与归因 | 证据 |
|---|---|---|---|
| Kimi Ambassador Program | 社区领导者、技术创作者、AI 实践者、行业专家；在线申请后可能进入面试。不要求大型粉丝量，无统一刚性 KPI [cite:6](https://www.kimi.ai/lp/kimi-ambassador) | 早期模型/功能体验、Kimi API credits、ambassador resources、社区支持、官方渠道展示；**未披露固定现金比例、credits 数量、结算周期或销售归因期** | 官方口径，2026-11-07 |
| Moon Companion Plan | 个人用户，企业用户除外；好友经链接或海报二维码确认关系后，须在 24 小时内完成会员订阅支付 [cite:7](https://www.kimi.ai/help/kimi-blackboard/moon-companion-plan) | 双方各得 1 次抽奖机会；奖品为 Kimi Go 等值额度，含 3 天、7 天、15 天、1 个月、1 年等等值档位，但不是固定使用天数。仅首位邀请人、好友首次订阅有效；续费/升级不再奖励。抽奖后通常自动发至账户；不可提现、转让。当前奖品额度有效期至 2026-12-31，抽奖概率未披露 [cite:7](https://www.kimi.ai/help/kimi-blackboard/moon-companion-plan) | 官方口径，2026-11-07 |
| 校园/学生价格 | **本次未找到官方公开学生价或独立校园大使价目**；Ambassador 页面仅把 students 列为可覆盖的社区人群 | 不用第三方优惠码网站补齐 | 无法核实 |

**官方原文短摘录**

- “All membership features … share a single credit pool.”——[会员额度规则](https://www.kimi.ai/help/membership/update-rules) [cite:60](https://www.kimi.ai/help/membership/update-rules)
- “¥4,200/座/年…2 座起售，年付 ¥8,400 起。”——[Kimi Business](https://www.kimi.com/help/kimi-business/kimi-business)
- “Receive Kimi API credits, ambassador resources, and community support.”——[Ambassador](https://www.kimi.ai/lp/kimi-ambassador)
- “they must subscribe and pay successfully within 24 hours. Both of you then receive 1 lucky draw chance.”——[Moon Companion Plan](https://www.kimi.ai/help/kimi-blackboard/moon-companion-plan)

---

## 2. 智谱：GLM Coding Plan / BigModel

本组只纳入与 agent/编程工作台直接相关的 GLM Coding Plan、团队版及 BigModel API；未把智谱清言普通 C 端会员混入。

### 2.1 个人与团队订阅

| 档位 | 当前公开价格 | 额度 | 证据 |
|---|---|---|---|
| Lite 个人版 | 刊例 ¥118/月；连续包季 8 折区域显示折后 ¥94.4/月 [cite:8](https://www.bigmodel.cn/glm-coding) | 每 5 小时 2,000 积分、每周 10,000 积分 [cite:9](https://docs.bigmodel.cn/cn/coding-plan/overview) | 官方口径，2026-11-07 |
| Pro 个人版 | 刊例 ¥538/月；连续包季 8 折区域显示折后 ¥430.4/月 [cite:8](https://www.bigmodel.cn/glm-coding) | 每 5 小时 12,000、每周 60,000 积分 [cite:9](https://docs.bigmodel.cn/cn/coding-plan/overview) | 官方口径，2026-11-07 |
| Max 个人版 | 刊例 ¥1,078/月；连续包季 8 折区域显示折后 ¥862.4/月 [cite:8](https://www.bigmodel.cn/glm-coding) | 每 5 小时 28,000、每周 140,000 积分 [cite:9](https://docs.bigmodel.cn/cn/coding-plan/overview) | 官方口径，2026-11-07 |
| 团队标准席位 | ¥598/席/月；年付 9 折，折后低至 ¥538.2/席/月 [cite:10](https://www.bigmodel.cn/glm-coding?plantype=team) | 每 5 小时 15,000、每周 66,000 积分；2 席起购 [cite:11](https://docs.bigmodel.cn/cn/coding-plan/team) | 官方口径，2026-11-07 |
| 团队高级席位 | ¥1,198/席/月；年付 9 折，折后低至 ¥1,078.2/席/月 [cite:10](https://www.bigmodel.cn/glm-coding?plantype=team) | 每 5 小时 35,000、每周 155,000 积分；2 席起购 [cite:11](https://docs.bigmodel.cn/cn/coding-plan/team) | 官方口径，2026-11-07 |

- **个人年付缺口：** 官方页面存在“连续包年”入口，但公开抓取只返回上述包季折扣及刊例价，**未返回个人包年总价/折后年价，需复核**。
- **个人超额：** 额度耗尽后等待下一个 5 小时周期，不继续扣资源包或账户余额。[cite:9](https://docs.bigmodel.cn/cn/coding-plan/overview)
- **团队超额：** 团队销售页明确支持“超额按量付费及预算控制”。[cite:10](https://www.bigmodel.cn/glm-coding?plantype=team)
- **时段机制：** 非高峰时段模型调用按基础积分的 50% 抵扣；高峰为周一至周五 14:00–18:00（UTC+8）。[cite:9](https://docs.bigmodel.cn/cn/coding-plan/overview)
- **积分刷新：** 5 小时积分在请求消耗 5 小时后动态刷新；周积分从下单时起按 7 天周期刷新。[cite:9](https://docs.bigmodel.cn/cn/coding-plan/overview)
- **企业 CTA：** 团队版提供售前咨询二维码及售前电话 400-6883-991。[cite:10](https://www.bigmodel.cn/glm-coding?plantype=team)
- **体验卡：** 从未订阅者限领一次，含 2,000 体验积分，有效至领取后第 7 天；本次访问的分享链接已失效，只能证明规则，不能证明当前仍有可领取库存。[cite:16](https://www.bigmodel.cn/activity/trial-card/ZN0MDY8EBZ)

### 2.2 标准 API、教育及资源包折扣

| 项目 | 官方口径 |
|---|---|
| GLM-5.3 API | 输入 ¥8/百万 tokens、输出 ¥28/百万 tokens、缓存命中 ¥2/百万 tokens [cite:12](https://docs.bigmodel.cn/cn/guide/start/pricing) |
| GLM-5.3-Flash API | 输入 ¥0.8/百万 tokens、输出 ¥2.8/百万 tokens、缓存命中 ¥0.23/百万 tokens [cite:12](https://docs.bigmodel.cn/cn/guide/start/pricing) |
| GLM-5.3-FlashX API | 输入 ¥2/百万 tokens、输出 ¥7/百万 tokens、缓存命中 ¥0.57/百万 tokens [cite:12](https://docs.bigmodel.cn/cn/guide/start/pricing) |
| 适用边界 | Coding Plan 仅能在官方指定工具/产品环境使用；自建应用、网站、机器人、SaaS 等标准 API 场景不能使用套餐额度 [cite:8](https://www.bigmodel.cn/glm-coding) |
| 教育优惠 | 特惠专区写明“高校师生专属低至 6 折”，适用于**教育专区指定资源包**，不能直接当成 GLM Coding Plan 的学生订阅价 [cite:13](https://www.bigmodel.cn/special_area) |
| 其他资源包促销 | 官方特惠页另有“每日限量秒杀，低至 3 折”及开发者/企业专区；这些是有有效期和限购次数的 API/工具资源包，不是席位订阅 [cite:13](https://www.bigmodel.cn/special_area) |

以上均为官方口径，2026-11-07。

### 2.3 邀请与合作伙伴

| 计划 | 当前状态与规则 | 证据 |
|---|---|---|
| “拼好模”邀请活动 | **已于 2026-07-09 下线，不能当作当前返利。** 历史末版规则：受邀者首单 95 折；邀请人获好友首单实付 10% 赠金，满 3 人才解锁发放；每满 30 人再额外获该 30 单实付总额 10%。绑定后 72 小时内支付，多个链接按最后一次触达；赠金长期有效、不可提现/转让，可抵 Coding、资源包或 API [cite:14](https://docs.bigmodel.cn/cn/coding-plan/credit-campaign-rules) | 官方口径，2026-11-07 |
| 大模型合作伙伴计划 | 启航级、远航级、领航级；要求企业具备业务影响力、售前、交付及集成能力。权益包括收益共享、联合销售、PoC、产品专区/“打单弹药”、培训及联合品牌。**公开页未披露佣金比例、结算周期和归因期** [cite:15](https://bigmodel.cn/partner) | 官方口径，2026-11-07 |
| 校园大使 | **本次未找到官方公开校园大使计划**；只有上述教育专区资源包优惠 | 无法核实 |

**历史规则冲突：** 旧“上新活动”页仍写受邀者 9 折、无 3 人解锁门槛，与末版活动规则的 95 折、满 3 人发放不同；本文以带“已下线”说明的专项规则页为历史末版，不把任何一项当作现行政策。[cite:61](https://docs.bigmodel.cn/cn/update/promotion)

**官方原文短摘录**

- “套餐额度耗尽后…系统不会继续消耗您的其他资源包/账户余额。”——[套餐概览](https://docs.bigmodel.cn/cn/coding-plan/overview)
- “非高峰时段内，模型调用按基础积分消耗的 50% 抵扣。”——[套餐概览](https://docs.bigmodel.cn/cn/coding-plan/overview)
- “‘拼好模’活动…已于 2026 年 7 月 9 日正式下线。”——[活动规则](https://docs.bigmodel.cn/cn/coding-plan/credit-campaign-rules)
- “高校师生专属低至6折优惠。”——[特惠专区](https://www.bigmodel.cn/special_area)

---

## 3. 豆包 / 豆包工作 / 扣子 Coze / 火山方舟

这一集团至少有四条不同商业产品线，不能混价：

1. **豆包工作个人/团队/企业订阅**；
2. **扣子中国版个人/团队/企业套餐**；
3. **火山方舟 Agent Plan / Coding Plan**；
4. **火山方舟标准模型 API**。

豆包 App 学生活动另列；Coze 国际版与扣子中国版不混用。

### 3.1 豆包工作

| 产品 | 价格与额度 | 免费/超额及企业机制 | 证据 |
|---|---|---|---|
| 个人免费版 | 官方未给统一绝对次数；下载并登录桌面端可免费领取 30 天订阅权益 [cite:17](https://www.doubao.com/work/docs/zh-cn/articles/672868468340-personal-subscription) | 免费体验额度用完后等待恢复；视频每日免费次数耗尽后当天不能继续使用。高峰期部分功能可能受限 | 官方口径，2026-11-07 |
| 个人标准/加强/高级 | **公开购买页只返回“订阅豆包专业版”标题，未返回价格，需人工登录购买页核实。** 官方帮助只披露额度分别为免费版 5 倍、20 倍、50 倍 [cite:17](https://www.doubao.com/work/docs/zh-cn/articles/672868468340-personal-subscription) | 付费用户有 5 小时和 7 天滚动限额；不同功能还可能有独立上限。媒体出现的具体价格未采用 | 价格无法核实；倍数为官方口径 |
| 豆包团队订阅 | 1 席起售；按年付费折合 ¥166/席/月、合计 ¥1,988/席/年；按月 ¥198/席/月；含 2,000 点/席/月 [cite:18](https://www.doubao.com/work/pricing) | 2026-11-06 更新的权益文档说明，额外 2,000 点/席/月只限 2026-10-31 前购买，访问日已过期，因此未计入当前额度 [cite:20](https://www.doubao.com/work/docs/zh-cn/articles/855635606021-team-enterprise-benefits) | 官方口径，2026-11-07 |
| 豆包企业订阅 | 100 席起售；席位不含用量，须另购用量套餐，价格未公开 [cite:18](https://www.doubao.com/work/pricing) | 提供“联系销售”；企业统一购买、成员共享。扩容包有效期通常为 1 年或 1 个月，以下单页为准，公开页未给价格 [cite:59](https://www.doubao.com/work/docs/zh-cn/articles/105012251251-add-ons) | 官方口径，2026-11-07 |
| 学生活动 | 完成学生认证可免费领取 3 个月会员 [cite:19](https://www.doubao.com/campaign/kaixue) | 公开页未写活动起止日、适用档位及完整资格，明确“具体活动规则以端内实际为准”；这些字段**需人工登录，未能核实** | 官方口径；细则无法核实 |

### 3.2 扣子中国版：个人套餐

下表为 **2026-11-07 当前价格**；“首月”仅适用于从未订阅过扣子个人版的用户。积分为 2026-11-05 后的新单位，当前额度包含官方所述活动加赠。[cite:21](https://docs.coze.cn/subscription-plan-adjustment-20261112)

| 档位 | 连续包月首月 / 次月起 | 单月购买 | 连续包年 | 当前月积分 |
|---|---:|---:|---:|---:|
| 免费版 | ¥0 | — | — | 无固定订阅积分 |
| 进阶版 | ¥32 / ¥39.90 | ¥39.90 | ¥419/年 | 1,500 |
| 高阶版 | ¥69 / ¥89 | ¥99 | ¥948/年 | 4,500 |
| 旗舰版 | ¥139 / ¥179 | ¥199 | ¥1,899/年 | 10,000 |
| 尊享版 | ¥699 / ¥899 | ¥999 | ¥8,999/年 | 55,000 |

来源：[个人版价格调整公告中的“调整前”价格及当前积分](https://docs.coze.cn/subscription-plan-adjustment-20261112)，官方口径，2026-11-07。[cite:21](https://docs.coze.cn/subscription-plan-adjustment-20261112)

**已公告的后续变化：** 2026-11-12 起，新购或变更套餐时，连续包月次月/单月/包年分别变为：

| 档位 | 连续包月首月 | 连续包月次月起 | 单月购买 | 连续包年 | 调整后月积分 |
|---|---:|---:|---:|---:|---:|
| 进阶版 | ¥39 | ¥45 | ¥49 | ¥490/年 | 2,000 |
| 高阶版 | ¥69 | ¥89 | ¥99 | ¥990/年 | 4,000 |
| 旗舰版 | ¥219 | ¥219 | ¥239 | ¥2,390/年 | 12,000 |
| 尊享版 | ¥629 | ¥629 | ¥699 | ¥6,990/年 | 40,000 |

保持原套餐连续续订的用户继续按原约定执行；新购、升降档或变更订阅周期采用调整后规则。[cite:21](https://docs.coze.cn/subscription-plan-adjustment-20261112)

### 3.3 扣子团队版、企业版与超额

| 档位 | 月起价 | 当前月积分（新单位） | 成员/席位 |
|---|---:|---:|---|
| 团队高阶版 | ¥142 起 | 4,000 起 | 1 席起，最多 50 |
| 团队旗舰版 | ¥283 起 | 8,000 起 | 1 席起，最多 100 |
| 团队尊享版 | ¥1,399 起 | 40,000 起 | 1 席起，可无限增购 |
| 企业标准版 | ¥980 起 | 13,800 起 | 5 席起，最多 100 |
| 企业旗舰版 | ¥8,980 起 | 82,800 起 | 30 席起，可无限增购 |

来源：[当前订阅套餐表](https://docs.coze.cn/guides_edition)，官方口径，2026-11-07。[cite:22](https://docs.coze.cn/guides_edition)

- **个人/团队超额：** 积分为 0 后不可使用，个人版会拦截产生消耗的请求。[cite:23](https://docs.coze.cn/coze_pro/personal_plan)
- **企业超额：** 积分为 0 后自动扣火山账户现金余额；余额不足进入欠费状态。[cite:22](https://docs.coze.cn/guides_edition)
- **企业销售/采购变化：** 企业标准版和旗舰版将于 **2026-11-30 暂停新售**；已购客户可续费/增购，但服务到期不得晚于 **2027-12-31**，届时新版企业套餐全面下线。已签合同未下单者需联系商务经理。[cite:24](https://docs.coze.cn/enterprise-plan-discontinuation-notice)
- **旧版套餐：** 火山引擎旧个人进阶版、旧企业版、旧团队版将于 **2026-12-31** 全面下线，超出该日期的未使用部分自动退款至火山账户。[cite:24](https://docs.coze.cn/enterprise-plan-discontinuation-notice)
- **积分单位：** 2026-11-05 起，25 旧积分＝1 新积分，实际购买力不变；火山账单仍可能显示旧单位。[cite:25](https://docs.coze.cn/credits-unit-update)

### 3.4 扣子邀请活动

| 项目 | 官方规则 | 证据判断 |
|---|---|---|
| 开放资格 | 不定期开放、仅受邀用户；邀请人须为符合规则的新个人版用户，企业版及指定老订阅用户不参加 | 官方口径 |
| 有效邀请 | 活动页生成专属链接；好友须为扣子新用户，并在活动期内经链接首次登录；同一新用户只能被邀请一次 | 官方口径 |
| 奖励 | 规则页写每邀请 1 人得 6,000 积分、有效期 30 天；累计上限以活动页为准，不是现金返利 | **单位需复核**：规则页未标新旧单位，而 2026-11-05 起全部活动积分已按 25:1 换算 |
| 素材/结算/归因 | 专属邀请链接；积分到账以页面提示为准；无固定 cookie 天数，只要求活动期内首次登录 | 官方口径 |

来源：[扣子活动积分规则](https://docs.coze.cn/guides/coze_points_activity_rules) [cite:26](https://docs.coze.cn/guides/coze_points_activity_rules) 及 [积分单位公告](https://docs.coze.cn/credits-unit-update) [cite:25](https://docs.coze.cn/credits-unit-update)。

### 3.5 火山方舟 Agent Plan

| 档位 | 包月价格 | 月 AFP | 周 AFP | 5 小时 AFP |
|---|---:|---:|---:|---:|
| Small | ¥40/月 | 20,000 | 7,000 | 2,000 |
| Medium | ¥200/月 | 100,000 | 35,000 | 10,000 |
| Large | ¥500/月 | 250,000 | 87,500 | 25,000 |
| Max | ¥1,000/月 | 500,000 | 175,000 | 50,000 |

来源：[Agent Plan 套餐概览](https://docs.volcengine.com/docs/ark/agent-plan-personal-plan-overview?lang=zh)，官方口径，2026-11-07。[cite:27](https://docs.volcengine.com/docs/ark/agent-plan-personal-plan-overview?lang=zh)

- AFP 是 Agent Fuel Point，不是标准 API token 单价。
- 未开超额后付费：额度耗尽后等下一周期，不扣其他资源包或余额。
- 开启后：文本/向量模型达到 5 小时、周或月限额会自动切换到超额后付费，额度恢复后再切回套餐。
- 图片、视频、语音和 Harness 没有 5 小时/周额度限制，仅受模型日额度和套餐月额度限制；日额度统一为套餐月额度的一半。
- 文本生成和向量模型套餐权益不可用于普通 API 调用。[cite:27](https://docs.volcengine.com/docs/ark/agent-plan-personal-plan-overview?lang=zh)

**连续包季/包年活动：** 包季 9.7 折、包年 9.5 折。

| 档位 | 连续包季 | 连续包年 |
|---|---:|---:|
| Small | ¥116.4/季 | ¥456/年 |
| Medium | ¥582/季 | ¥2,280/年 |
| Large | ¥1,455/季 | ¥5,700/年 |
| Max | ¥2,910/季 | ¥11,400/年 |

活动页标注有效期 2026-05-19 至 2028-05-19，但折扣只适用于活动期内开通的**首个订阅周期**，续费按扣款日页面价格。[cite:28](https://ark.volcengine.com/region:cn-beijing/docs/agent-plan-personal-annual-quarterly)

### 3.6 火山方舟 Coding Plan

| 产品 | 公开价格与额度 | 超额/企业规则 | 证据 |
|---|---|---|---|
| Lite 个人版 | ¥40/月；包季 ¥116.4、包年 ¥456 [cite:32](https://ark.volcengine.com/region:cn-beijing/docs/coding-plan-personal-annual-quarterly) | 每 5 小时、周、月限额；耗尽等待刷新，不扣余额。只能在指定 AI 编程工具使用，不能用于普通 API [cite:31](https://docs.volcengine.com/docs/82379/1925114?lang=zh) | 官方口径，2026-11-07 |
| Pro 个人版 | ¥200/月；包季 ¥582、包年 ¥2,280 [cite:32](https://ark.volcengine.com/region:cn-beijing/docs/coding-plan-personal-annual-quarterly) | 官方活动页称为 Lite 用量 5 倍；其余同上 | 官方口径，2026-11-07 |
| Team Lite 企业版 | ¥120/席/月 [cite:35](https://ark.volcengine.com/region:cn-beijing/docs/coding-plan-enterprise-plan-overview) | 企业认证后购买，2 席起售；每席相当于 1 个 Lite 个人版用量 | 官方口径，2026-11-07 |
| Team Pro 企业版 | ¥600/席/月 [cite:35](https://ark.volcengine.com/region:cn-beijing/docs/coding-plan-enterprise-plan-overview) | 企业认证后购买，2 席起售；每席相当于 1 个 Pro 个人版用量 | 官方口径，2026-11-07 |

企业版额度耗尽后同样等待周期恢复，不消耗其他资源包或余额；单个席位一次最多可购买 12 个月，存量与新购合计不超过 24 个月。[cite:35](https://ark.volcengine.com/region:cn-beijing/docs/coding-plan-enterprise-plan-overview)

### 3.7 火山方舟限时折扣与邀请返利

| 计划 | 奖励/价格 | 资格、结算和归因 | 证据 |
|---|---|---|---|
| Agent/Coding 普惠活动 | Small、Coding Lite：原价 ¥40，优惠 ¥9.9；Medium、Coding Pro：原价 ¥200，优惠 ¥49.9。最多首两个月 2.5 折，第三个月恢复原价 [cite:29](https://ark.volcengine.com/region:cn-beijing/docs/agent-plan-personal-universal-promotion) [cite:33](https://docs.volcengine.com/docs/ark/coding-plan-personal-universal-promotion?lang=zh) | 活动至 **2026-11-08**，名额有限；新购、续费、升配共享同一优惠资格，用后不因换档/退订重新获得 | 官方口径，2026-11-07 |
| Agent Plan 邀请 | 邀请人得首单实付 5% 代金券；好友首单 9.5 折 [cite:30](https://docs.volcengine.com/docs/ark/agent-plan-personal-small-medium-invitation?lang=zh) | 限 Small/Medium；活动 2026-07-24 至 2026-12-31。链接/邀请码首次绑定，活动期内支付；代金券不可提现/转让/找零，有效至 2027-03-31 | 官方口径，2026-11-07 |
| Coding Plan 邀请 | 邀请人得首单实付 5% 代金券；好友首单 9.5 折 [cite:34](https://docs.volcengine.com/docs/ark/coding-plan-personal-limited-time-invitation-event?lang=zh) | 活动 2026-05-19 至 2026-11-19；首次绑定，受邀者须从未购买任何 Coding Plan；代金券有效至 2027-05-19，不可提现 | 官方口径，2026-11-07 |

**素材：** 两类邀请均提供专属链接和邀请码；未找到独立公开营销素材包。

### 3.8 豆包模型标准 API

| 模型 | 输入 | 输出 | 缓存命中 | 缓存存储 |
|---|---:|---:|---:|---:|
| Doubao-Seed-2.1-Pro | ¥6/百万 tokens | ¥30/百万 tokens | ¥1.20/百万 tokens | ¥0.017/百万 tokens/小时 |
| Doubao-Seed-2.1-Lite | ¥0.80/百万 tokens | ¥2.70/百万 tokens | ¥0.16/百万 tokens | ¥0.017/百万 tokens/小时 |
| Doubao-Seed-2.1-Turbo | ¥3/百万 tokens | ¥15/百万 tokens | ¥0.60/百万 tokens | ¥0.017/百万 tokens/小时 |

来源：[火山方舟模型价格](https://docs.volcengine.com/docs/ark/model-pricing?lang=zh)，官方口径，2026-11-07。[cite:36](https://docs.volcengine.com/docs/ark/model-pricing?lang=zh)

### 3.9 其他推广边界及 Coze 国际版

- 豆包“邀请好友抽大奖”页面要求登录后才能查看/参与；**需人工登录，未能核实**当前奖品、概率、活动期、邀请归因及结算规则，因此不把抽奖页当作长期分销机制。[活动入口](https://www.doubao.com/pc/desktop-fission?activityId=10001)
- 本次未找到扣子或火山方舟官方公开校园大使计划。
- Coze 国际版 `https://www.coze.com/pricing` 返回 “Failed to view the agent”，其美元价格本次未核实。
- 国际版公开文档另列 Free 10 credits/day、Premium Lite 100、Premium 400、Premium Plus 1,000 credits/day，但当前价格页抓取失败，不能确认这些档位是否仍是当前可购买商业报价，也不与扣子中国版混用。[cite:63](https://docs.coze.com/guides/subscription)

**官方原文短摘录**

- “标准套餐额度为免费版的 5 倍，加强套餐…20 倍，高级套餐…50 倍。”——[豆包个人订阅](https://www.doubao.com/work/docs/zh-cn/articles/672868468340-personal-subscription)
- “完成认证即领3个月会员。”——[豆包学生活动](https://www.doubao.com/campaign/kaixue)
- “25 旧积分折算为 1 新积分…实际购买力保持不变。”——[扣子积分公告](https://docs.coze.cn/credits-unit-update)
- “邀请人即可获得该好友首单实际支付金额的 5% 作为代金券奖励。”——[Agent 邀请规则](https://docs.volcengine.com/docs/ark/agent-plan-personal-small-medium-invitation?lang=zh)

---

## 4. Replit

### 4.1 订阅、额度与企业

| 档位 | 价格与周期 | 计量、免费限制及超额 | 证据 |
|---|---|---|---|
| Starter | $0；每日 Agent 额度并设月度上限，但未披露数值；1 个发布应用，发布链接 30 天后下线 [cite:39](https://docs.replit.com/billing/plans/starter-plan) | 每日额度重置；Full Build、Plan Mode、第三方 connectors 等需升级 | 官方口径，2026-11-07 |
| Core | 月付 $20；定价页年付折合 $18/月；含 $20 月度 credits [cite:37](https://replit.com/pricing) | 最多 5 个 builders、1 个并行 Agent 任务；Core credits 不结转 [cite:38](https://docs.replit.com/help/pricing-and-plans) | 官方口径，2026-11-07 |
| Pro | 月付 $100；年付折合 $90/月；基础档含 $100 月度 credits [cite:37](https://replit.com/pricing) | 最多 15 个 builders，无额外 per-user fee；10 个并行任务；未用 credits 可结转 2 个月 [cite:40](https://docs.replit.com/billing/plans/replit-pro) | 官方口径，2026-11-07 |
| Enterprise | Custom；Contact sales [cite:37](https://replit.com/pricing) [cite:48](https://replit.com/enterprise) | SSO、SCIM、审计、单租户/私有网络及专属支持 | 官方口径，2026-11-07 |

**Core 年付冲突：** [定价页](https://replit.com/pricing) 显示年付折合 $18/月；[帮助文档](https://docs.replit.com/help/pricing-and-plans) 同时写 Core 为 **$204/年**。两者无法直接对应，**最终年付总额无法核实，需主会话复核**。

**Pro 高档位：** 定价页另显示年付折算 $215/$425/$825/$2,000 等价格，但公开抓取未返回各自对应的 credits 数量，故不将价格与额度强行配对，需复核。[cite:37](https://replit.com/pricing)

**计量与超额**

- Replit Agent 采用 Free Mode 配额 + effort-based pricing；付费模式按请求复杂度/Checkpoint 扣 credits，而不是单纯按席位或 token。[cite:42](https://docs.replit.com/billing/ai-billing)
- Core/Pro 的 Free Mode 配额每 5 小时刷新并设周限制；Starter 保留自己的每日限制。[cite:38](https://docs.replit.com/help/pricing-and-plans)
- 超出月度 credits 后可购 credit pack 或设置超额使用上限；达到上限后，按量服务会阻断到下一周期或提高限额。[cite:41](https://docs.replit.com/billing/managing-spend)
- Credit packs：$100/$300/$500/$1,000 额度分别售 $100/$290/$480/$950，购买后 6 个月过期。[cite:41](https://docs.replit.com/billing/managing-spend)
- 第三方 AI Integrations 按提供商公开 API 价格从 Replit credits 扣减；这不是 Replit 工作台席位价。[cite:42](https://docs.replit.com/billing/ai-billing)

### 4.2 学生、大使、校园与推荐

| 计划 | 资格与奖励 | 素材、结算及归因 | 证据 |
|---|---|---|---|
| 学生优惠 | `.edu` 验证后 Core 50% off，即 $10/月 [cite:44](https://replit.com/edu/students) | 官方页未披露优惠持续月数或取消后是否可恢复 | 官方口径，2026-11-07 |
| Agent Referral | 每位新付费客户，邀请人与好友各得 $20 Replit credits，页面称即时到账 [cite:43](https://replit.com/refer) | 个人 referral link；不是现金。**公开页未披露 cookie/归因期、奖励上限及 credits 有效期** | 官方口径，2026-11-07 |
| Campus Leaders | 学生、TA、教职或学校员工；约每月投入 3–4 小时。权益为活动 credits、swag、早期体验和团队支持 [cite:45](https://community-hub.replit.app/campus-leaders) | Activation in a Box：活动指南、模板、swag。Replit 教育页提到“earn commissions on signups”，但校园页**未披露佣金率、金额、结算或归因期** [cite:58](https://replit.com/edu) | 奖励存在为官方口径；佣金细则无法核实 |
| Ambassador | 活跃 builder，优先内容创作/社区/活动组织者；需参与 Slack、每月至少 1 小时项目活动及 beta 反馈 [cite:46](https://community-hub.replit.app/ambassadors) | Replit credits、swag、welcome pack、早期体验；未披露固定现金比例或结算 | 官方口径，2026-11-07 |
| Solution Partners | 咨询、实施、转售；申请免费，提供 lead referrals、reselling、联合营销 [cite:47](https://replit.com/partners) | 官方明确有 referral/co-selling，但佣金率和 deal registration 只在 onboarding 说明 | 官方口径；比例未披露 |

**官方原文短摘录**

- “Earn $20 in credits for you & a friend.”——[Referral](https://replit.com/refer)
- “No per-user fees—everyone works from the same plan.”——[Pro](https://docs.replit.com/billing/plans/replit-pro)
- “50% off Core with your .edu email.”——[Students](https://replit.com/edu/students)
- “Commission rates and deal registration policies are covered … during the onboarding call.”——[Partners](https://replit.com/partners)

---

## 5. Lovable

### 5.1 订阅、免费限制与企业

| 档位 | 价格与周期 | 计量与限制 | 证据 |
|---|---|---|---|
| Free | $0 [cite:49](https://lovable.dev/pricing) | 每日 5 build credits、每月最多 30；每月 20 Cloud credits；另有 4 credits 供应用内 AI 功能试用。无限协作者 | 官方口径，2026-11-07 |
| Pro | $25/月，含 100 月 credits [cite:49](https://lovable.dev/pricing) | 无限用户，不按席位；共享 credits，可加购 | 官方口径，2026-11-07 |
| Business | $50/月，含 100 月 credits [cite:49](https://lovable.dev/pricing) | 无限用户；团队工作区、SSO、角色权限等 | 官方口径，2026-11-07 |
| Enterprise | Platform fee + volume-based pricing，金额未公开；Book a demo [cite:49](https://lovable.dev/pricing) | 无限用户、SCIM、审计、EU inference、定制 SLA 等 | 官方口径，2026-11-07 |

- **年付：** 官方写“2 months free”，公开抓取没有返回年付扣款总额，故不自行折算。[cite:49](https://lovable.dev/pricing)
- **计量：** credits 同时覆盖构建、Cloud 和应用内 AI；不同套餐的 credit 价值与消耗率不必然相同，不能当作固定 token 单价。Plan Mode 为 1 credit/message，Default Mode 按任务复杂度。[cite:49](https://lovable.dev/pricing)
- **有效期：** 月付 credits 在发放后 2 个月过期；年付 credits 在年周期结束后 1 个月过期；top-up credits 购买后 12 个月过期；每日 build grant 当日失效。[cite:49](https://lovable.dev/pricing)
- **超额：** 付费套餐支持 on-demand top-up；免费档每日 grant 用尽后的统一拦截文案未在公开页完整披露，因此只记录“等待每日重置或升级”，不扩展成绝对规则。
- **校园：** Lovable for campus 提供高校账单和行政控制，CTA 为 Contact sales；未披露公开价格或学生分销奖励。[cite:49](https://lovable.dev/pricing)

### 5.2 学生折扣

| 项目 | 官方规则 | 证据 |
|---|---|---|
| 资格 | 学校邮箱并确认在读；教师也可参与；仅 Free 用户可领取 | 官方口径，2026-11-07 [cite:50](https://lovable.dev/students) |
| 奖励 | Pro 100 credits 月套餐 50% off，即 $12.50/月，最长 12 个月；其他 Pro 档为每月减 $12.50 | 官方口径，2026-11-07 [cite:50](https://lovable.dev/students) |
| 失效 | 取消后失去折扣且不能再激活；到期后按普通价格续用 | 官方口径，2026-11-07 [cite:50](https://lovable.dev/students) |

### 5.3 Solution Partner Program（仅 Enterprise，不等同普通 affiliate）

| 等级 | 佣金与门槛 | 证据 |
|---|---|---|
| Registered | 0% commission；企业验证、批准并签署协议 | 官方口径，2026-11-07 [cite:51](https://solutions-partner-program-rules.lovable.app/) |
| Select | 10% commission；需 certification 或首笔任意规模 Enterprise deal | 官方口径，2026-11-07 [cite:51](https://solutions-partner-program-rules.lovable.app/) |
| Premier | 15% commission；Enterprise Sold ARR $120,000 或 Managed ARR $240,000 | 官方口径，2026-11-07 [cite:51](https://solutions-partner-program-rules.lovable.app/) |
| Elite | 20% commission；Enterprise Sold ARR $300,000 或 Managed ARR $600,000 | 官方口径，2026-11-07 [cite:51](https://solutions-partner-program-rules.lovable.app/) |

**统一条件与结算**

- 仅面向为客户交付生产软件的 agencies、consultancies、integrators 和独立服务商；必须维持 Business 或更高套餐、注册企业、可验证税号、企业网站和 LinkedIn、企业域名邮箱。[cite:51](https://solutions-partner-program-rules.lovable.app/)
- **只有 Enterprise 订阅成交计入佣金**，佣金基数为 contractual ARR（platform fee + credit commitment），不是 Pro/Business 普通推荐。
- Lead 排他期 6 个月，重复提交会被拒绝；客户付款后佣金记录锁定，佣金率在 deal close 时锁定。
- 最低 payout 为 $500；2026 年符合条件的交易统一在 2027-01-31 以 USD 支付；须先提交 invoice、验证银行信息并提交 W-9 或 W-8。
- 另有 credits 奖励，资格达成后 30 日内发放、12 个月有效。
- 官方素材仅可通过 partner portal 获取，包含品牌资产、等级及认证徽章。[cite:51](https://solutions-partner-program-rules.lovable.app/)

**普通 affiliate：** 本次未找到 Lovable 主站公开、可核实的普通消费者 affiliate/referral 条款。第三方媒体所述固定美元奖励或 Impact 比例未采用；不能与上述 Enterprise Solution Partner 混淆。

**官方原文短摘录**

- “Do you charge per seat or per user? No.”——[Pricing](https://lovable.dev/pricing)
- “You get 50% off Lovable Pro for up to 12 months.”——[Students](https://lovable.dev/students)
- “Only enterprise subscriptions that are sold count as an eligible lead.”——[Solution Partner Program](https://solutions-partner-program-rules.lovable.app/)
- “6-month window…duplicate submissions from other partners are rejected.”——[Solution Partner Program](https://solutions-partner-program-rules.lovable.app/)

---

## 6. Bolt

### 6.1 订阅、额度、超额与企业

| 档位 | 价格与周期 | 计量、免费限制及超额 | 证据 |
|---|---|---|---|
| Free | $0；1M tokens/月、300K tokens/日 [cite:52](https://bolt.new/pricing) | 不结转；日限额后可免费直接编辑代码、等次日重置或升级。免费托管为 10GB 带宽和 333,333 requests/月，超限后网站当月余下时间离线 [cite:53](https://support.bolt.new/account-and-subscription/tokens) [cite:54](https://support.bolt.new/account-and-subscription/billing) | 官方口径，2026-11-07 |
| Pro | $25/月，起步 10M tokens/月 [cite:52](https://bolt.new/pricing) | 无日限额；未用 tokens 在付费订阅有效期间可结转 2 个月 | 官方口径，2026-11-07 |
| Teams | $30/成员/月，起步 10M tokens/成员/月 [cite:52](https://bolt.new/pricing) | 每成员独立 token 配额，集中账单和团队管理 | 官方口径，2026-11-07 |
| Enterprise | Custom、年度合同、按消耗计费；Book a Demo [cite:52](https://bolt.new/pricing) [cite:57](https://bolt.new/enterprise) | 官方价格页写 unlimited tokens、按消耗定价，含专属基础设施、客户经理和 24/7 支持 | 官方口径，2026-11-07 |

- **年付冲突：** 当前 pricing 页写“Save up to 28%”；billing 帮助页一处写“yearly pricing at 10% off”，同时又以 Pro 10M annual **$216/year** 举例。由于示例与当前 $25 月付及两个折扣口径无法统一，**当前各档年付总额无法核实，需主会话复核**。[cite:52](https://bolt.new/pricing) [cite:54](https://support.bolt.new/account-and-subscription/billing)
- **加购：** 最高个人月付 Pro 或年任一档可 reload tokens；价格随套餐变化，reload tokens 不过期。[cite:53](https://support.bolt.new/account-and-subscription/tokens)
- **API 边界：** Bolt tokens 是其读取项目、思考和构建的内部用量单位，不是公开通用模型 API 价目。

### 6.2 推荐、affiliate、校园

| 计划 | 资格、奖励与结算 | 素材与归因 | 证据 |
|---|---|---|---|
| Refer a friend | 好友订付费套餐后，可获其付款额 20% 折扣：月付前 3 个月或年付一次；邀请人获好友支付金额 15% 现金，单个 referral 上限 $50 [cite:55](https://support.bolt.new/external-resources/referral-program) | 必须经个人 referral link 注册再订阅；自邀请、已有 Teams 成员加入不算，新用户购买 Teams 可算。奖励先冻结 30 天确认未退款，由 Cello 处理，通过 PayPal 或 Venmo 收款；未公开固定 cookie 有效期 | 官方口径，2026-11-07 |
| Affiliate / sponsorship | 官方明确：“Bolt doesn’t currently have affiliate or sponsorship programs.” [cite:56](https://support.bolt.new/account-and-subscription/corporate-commercial) | 与上述现金 referral 是不同机制，不矛盾 | 官方口径，2026-11-07 |
| 校园/学生/大使 | **本次未找到官方公开校园、学生折扣或大使计划** | 不使用招聘网站或第三方大使信息补齐 | 无法核实 |

**官方原文短摘录**

- “you earn 15% of what they pay Bolt, up to $50 per referral.”——[Refer a friend](https://support.bolt.new/external-resources/referral-program)
- “Bolt holds your reward for 30 days…”——[Refer a friend](https://support.bolt.new/external-resources/referral-program)
- “Bolt doesn’t currently have affiliate or sponsorship programs.”——[Corporate and commercial](https://support.bolt.new/account-and-subscription/corporate-commercial)

---

## 7. 抓取失败、官方冲突与需主会话复核事项

| 优先级 | 产品 | 待复核字段 | 当前状态 |
|---|---|---|---|
| 高 | 豆包工作个人版 | 标准/加强/高级的连续包月、单月、包年价格及各档绝对额度 | 官方购买页公开抓取仅返回标题；**需人工登录，未能核实**。媒体价格未采用 |
| 高 | 扣子个人版 | 2026-11-12 后新价格是否如期生效；原套餐续订是否维持原价 | 已有官方预告，需在生效日后复核 |
| 高 | 扣子企业版 | 2026-11-30 暂停新售、后续替代企业产品及 2027-12-31 下线路径 | 已有官方下线公告，后续方案尚未披露 |
| 高 | Replit Core | 年付总价：pricing 折合 $18/月 vs 帮助页 $204/年 | **官方页面冲突，无法核实最终 checkout 价** |
| 高 | Replit Pro | 更高 credits 档的额度与 $215/$425/$825/$2,000 年付折算价映射 | 抓取未返回对应 credits 数，未强行配对 |
| 高 | Bolt Pro/Teams | 年付总价与折扣：28% vs 10% vs $216/year 示例 | **官方页面冲突，无法核实最终 checkout 价** |
| 高 | 智谱个人 Coding Plan | 连续包年总价和折后价 | 公开抓取只返回刊例和包季 8 折；未采用第三方年价 |
| 中 | 扣子邀请积分 | 规则页 6,000 积分在 2026-11-05 后的新单位展示值及当前实际上限 | 页面未标新旧单位；**无法核实当前到账数值**，未自行换算为现行额度 |
| 中 | 豆包学生活动 | 活动起止日、适用会员档、学校/学籍资格、是否可与其他优惠叠加 | 公开页只确认认证后领 3 个月；细则需端内登录 |
| 中 | 豆包邀请抽奖 | 当前奖品、概率、活动期、归因和结算 | **需人工登录，未能核实** |
| 中 | Coze 国际版 | 美元定价、免费层和超额规则；旧文档 credits/day 档位是否仍可购买 | `/pricing` 返回工作区错误；本次未核实，不与扣子中国版混价 |
| 中 | Lovable 年付 | Pro/Business 年付实际扣款总额 | 官方只抓到“2 months free”，未自行折算 |
| 中 | Lovable 普通 affiliate | 是否存在公开普通推荐计划、佣金、cookie 和结算 | 未找到官方公开条款；媒体数字未采用。Solution Partner 规则完整但仅适用 Enterprise |
| 中 | Replit Campus Leaders | “commissions on signups”的佣金率、结算、归因期 | 官方校园页仅披露 credits/活动资源，佣金细则未公开 |
| 低 | Kimi Ambassador | API credits 数量、发放周期、是否有现金合作 | 官方仅写提供 credits/resources，未披露数值 |
| 低 | 智谱体验卡 | 当前是否仍有可领取库存 | 本次访问的具体邀请链接已失效；仅能确认规则 |
| 低 | Bolt / Kimi / 智谱 / 扣子校园大使 | 公开校园大使计划 | 本次未找到官方公开计划，未作绝对不存在断言 |

### 仅媒体转述、未作为锚点的事项

| 事项 | 处理方式 | 证据等级 |
|---|---|---|
| 豆包个人标准/加强/高级具体价格 | 检索到媒体转述，但官方公开购买页未返回对应价格，故正文不列媒体数字 | 无法核实 |
| Lovable 普通 affiliate 固定美元奖励或第三方平台佣金 | 未找到官方公开条款，不采用其比例、归因期或结算描述 | 无法核实 |
| 第三方“智谱个人年付价”“Bolt 学生/大使计划”等 | 未用于补齐官方缺失字段 | 无法核实 |

---

## Sources

以下来源均为实际访问的官方页面，访问日期统一为 **2026-11-07**；失败或需登录的入口已在第 7 节单独说明。

### Kimi

- [cite:1] [Kimi 国内会员收费与套餐介绍](https://www.kimi.com/help/membership/membership-pricing)
- [cite:2] [Kimi K2.7 Code 会员与 Free/Go 权益对照](https://www.kimi.com/resources/kimi-k2-7-code-pricing)
- [cite:3] [Kimi 加油包：额外用量购买](https://www.kimi.com/help/membership/membership-extra-usage)
- [cite:4] [Kimi Business 企业版介绍](https://www.kimi.com/help/kimi-business/kimi-business)
- [cite:5] [Kimi API 模型推理价格说明](https://platform.kimi.com/docs/pricing/chat)
- [cite:6] [Kimi Ambassador Program](https://www.kimi.ai/lp/kimi-ambassador)
- [cite:7] [Kimi Moon Companion Plan User Guide](https://www.kimi.ai/help/kimi-blackboard/moon-companion-plan)
- [cite:60] [Kimi Credit update & usage rules](https://www.kimi.ai/help/membership/update-rules)
- [cite:62] [Kimi 国际版 Membership plans overview](https://www.kimi.ai/help/membership/membership-overview)

### 智谱

- [cite:8] [GLM Coding Plan 个人套餐](https://www.bigmodel.cn/glm-coding)
- [cite:9] [GLM Coding Plan 套餐概览与用量](https://docs.bigmodel.cn/cn/coding-plan/overview)
- [cite:10] [GLM Coding Plan 团队套餐价格](https://www.bigmodel.cn/glm-coding?plantype=team)
- [cite:11] [GLM Coding Plan 团队版权益](https://docs.bigmodel.cn/cn/coding-plan/team)
- [cite:12] [BigModel API 定价](https://docs.bigmodel.cn/cn/guide/start/pricing)
- [cite:13] [BigModel 特惠与教育专区](https://www.bigmodel.cn/special_area)
- [cite:14] [“拼好模”活动末版规则及下线说明](https://docs.bigmodel.cn/cn/coding-plan/credit-campaign-rules)
- [cite:15] [智谱大模型合作伙伴计划](https://bigmodel.cn/partner)
- [cite:16] [GLM Coding Plan 体验卡规则（该分享链接已失效）](https://www.bigmodel.cn/activity/trial-card/ZN0MDY8EBZ)
- [cite:61] [BigModel 旧“上新活动”页（仅用于历史冲突说明）](https://docs.bigmodel.cn/cn/update/promotion)

### 豆包、扣子与火山方舟

- [cite:17] [自助购买豆包个人订阅](https://www.doubao.com/work/docs/zh-cn/articles/672868468340-personal-subscription)
- [cite:18] [豆包工作定价](https://www.doubao.com/work/pricing)
- [cite:19] [大学生用豆包：学生认证活动](https://www.doubao.com/campaign/kaixue)
- [cite:20] [豆包团队订阅、企业订阅权益说明](https://www.doubao.com/work/docs/zh-cn/articles/855635606021-team-enterprise-benefits)
- [cite:21] [扣子个人版套餐价格调整公告](https://docs.coze.cn/subscription-plan-adjustment-20261112)
- [cite:22] [扣子当前订阅套餐](https://docs.coze.cn/guides_edition)
- [cite:23] [扣子个人版生命周期与超额规则](https://docs.coze.cn/coze_pro/personal_plan)
- [cite:24] [扣子企业版下线公告](https://docs.coze.cn/enterprise-plan-discontinuation-notice)
- [cite:25] [扣子积分单位调整公告](https://docs.coze.cn/credits-unit-update)
- [cite:26] [扣子活动积分规则](https://docs.coze.cn/guides/coze_points_activity_rules)
- [cite:27] [火山方舟 Agent Plan 个人版套餐概览](https://docs.volcengine.com/docs/ark/agent-plan-personal-plan-overview?lang=zh)
- [cite:28] [Agent Plan 连续包季/包年活动](https://ark.volcengine.com/region:cn-beijing/docs/agent-plan-personal-annual-quarterly)
- [cite:29] [Agent Plan Small & Medium 2.5 折普惠活动](https://ark.volcengine.com/region:cn-beijing/docs/agent-plan-personal-universal-promotion)
- [cite:30] [Agent Plan Small & Medium 限时邀请活动](https://docs.volcengine.com/docs/ark/agent-plan-personal-small-medium-invitation?lang=zh)
- [cite:31] [火山方舟 Coding Plan 个人版套餐概览](https://docs.volcengine.com/docs/82379/1925114?lang=zh)
- [cite:32] [Coding Plan 连续包季/包年活动](https://ark.volcengine.com/region:cn-beijing/docs/coding-plan-personal-annual-quarterly)
- [cite:33] [Coding Plan Lite & Pro 2.5 折普惠活动](https://docs.volcengine.com/docs/ark/coding-plan-personal-universal-promotion?lang=zh)
- [cite:34] [Coding Plan 限时邀请活动](https://docs.volcengine.com/docs/ark/coding-plan-personal-limited-time-invitation-event?lang=zh)
- [cite:35] [Coding Plan 企业版套餐概览](https://ark.volcengine.com/region:cn-beijing/docs/coding-plan-enterprise-plan-overview)
- [cite:36] [火山方舟模型价格](https://docs.volcengine.com/docs/ark/model-pricing?lang=zh)
- [cite:59] [管理员自助购买 AI 用量扩容包](https://www.doubao.com/work/docs/zh-cn/articles/105012251251-add-ons)
- [cite:63] [Coze 国际版 Premium plans（价格未核实）](https://docs.coze.com/guides/subscription)

### Replit

- [cite:37] [Replit Pricing](https://replit.com/pricing)
- [cite:38] [Replit Pricing and plans](https://docs.replit.com/help/pricing-and-plans)
- [cite:39] [Replit Starter Plan](https://docs.replit.com/billing/plans/starter-plan)
- [cite:40] [Replit Pro](https://docs.replit.com/billing/plans/replit-pro)
- [cite:41] [Replit Managing Your Spend](https://docs.replit.com/billing/managing-spend)
- [cite:42] [Replit AI Billing](https://docs.replit.com/billing/ai-billing)
- [cite:43] [Replit Agent Referral Program](https://replit.com/refer)
- [cite:44] [Replit for Students](https://replit.com/edu/students)
- [cite:45] [Replit Campus Leaders](https://community-hub.replit.app/campus-leaders)
- [cite:46] [Replit Ambassador Program](https://community-hub.replit.app/ambassadors)
- [cite:47] [Replit Partner Programs](https://replit.com/partners)
- [cite:48] [Replit Enterprise](https://replit.com/enterprise)
- [cite:58] [Replit for Education](https://replit.com/edu)

### Lovable

- [cite:49] [Lovable Pricing](https://lovable.dev/pricing)
- [cite:50] [Lovable for Students](https://lovable.dev/students)
- [cite:51] [Lovable Solution Partner Program Guide](https://solutions-partner-program-rules.lovable.app/)

### Bolt

- [cite:52] [Bolt Pricing](https://bolt.new/pricing)
- [cite:53] [Bolt Tokens](https://support.bolt.new/account-and-subscription/tokens)
- [cite:54] [Bolt Billing](https://support.bolt.new/account-and-subscription/billing)
- [cite:55] [Bolt Refer a friend](https://support.bolt.new/external-resources/referral-program)
- [cite:56] [Bolt Corporate and commercial](https://support.bolt.new/account-and-subscription/corporate-commercial)
- [cite:57] [Bolt Enterprise](https://bolt.new/enterprise)
