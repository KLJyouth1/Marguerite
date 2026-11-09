# Marguerite 本地现状与既有研究基线

> 调研日期：2026-11-07  
> 作用：固定本轮竞品调研的本地对照基线，避免重复已有研究，也避免把「未产品化」误写成「完全不存在」。  
> 边界：本页只读源码与既有研究，不修改产品代码，不运行全量产品门禁。外部竞品的证据矩阵另见后续各专篇。

## 1. 证据口径

- **本地源码**：本次实际读取的 Marguerite 文件，给相对路径与行号；只证明所读实现，不自动证明生产路径已实测。
- **官方口径**：本次实际读取的竞品官网、官方文档、官方博客或官方更新日志。
- **多方交叉**：两个以上相互独立且可回溯的来源一致；同源转载不算独立交叉。
- **单一爆料**：只有单个非官方来源、单条社区证据或媒体转述；不能作为价格与返利的锚点。
- **无法核实**：页面需登录、验证码、授权，或公开入口失败且替代官方路径也未取得内容。标记缺失字段后继续其他研究，不等待人工接管。
- 所有外部页面的访问日期统一记为 **2026-11-07**；价格、比例、版本号不做估算，不用模型记忆补齐。

## 2. 既有研究复用地图

| 既有产物 | 本轮直接复用的结论 | 本轮不重复做什么 |
|---|---|---|
| [多模态能力矩阵](../2026-11-07-multimedia-workbench/01-capability-matrix.md) | Marguerite 已有图像、视频、音频、段级剪辑、Meta DAG、付费防重放与 Blender 执行桥；短板是统一创作对象、外部任务身份、精细编辑、生成式 3D 与主路径贯通。 | 不重做十个开源创作项目的源码矩阵，不把创作能力差距改写成商业差距。 |
| [许愿工作台 IA](../2026-11-07-multimedia-workbench/02-wish-workbench-ia.md) | 应采用「对话 + 右侧 Workbench」，复用 Wish/Asset/Task/Film 投影、命令总线、revision、审批和质量报告，不新增孤立 Studio 页面。 | 不重复设计创作台六视图，不建议为竞品每个入口都新增产品页面。 |
| [动作可寻址性普查](../2026-11-07-multimedia-workbench/03-action-addressability.md) | 静态普查为 A=128、F=1297、M=579，合计 2004；A 不代表所有运行面已实测。 | 不重复逐按钮审计，不把 A 的数量当成商业能力或实测成功率。 |
| [动作接入计划](../2026-11-07-multimedia-workbench/04-action-rollout-plan.md) | 26 个样本中 20 个实测可用、5 个前提未满足、1 个调用失败；22 条候选命令覆盖 1153 条候选 F，468 条 M 属接线而非从零开发。 | 不把计划覆盖率写成已实现率，不重复首批 26 条实施计划。 |
| [Harness 能力矩阵](../2026-11-07-harness-capability-matrix.md) | 长板是 8 层记忆唯一事实源、审批、工具结果压缩与原文 spool、会话压缩、turn checkpoint、真实缓存用量字段；短板是生产并行、统一 Schema、技能 L3、统一上下文预算、缓存命中测量、记忆治理。 | 不重复 Kimi/Claude/OpenAI 等 Harness 官方机制矩阵，不把静态能力当成同模型 A/B 结果。 |
| [Harness 机制计划](../2026-11-07-harness-mechanism-plan.md) | 优先统一 Schema/错误/重试、ContextLedger、记忆 scope 与 tombstone、稳定前缀与真实缓存覆盖、完整技能 L2/L3；真实模型对照仍为 NOT_RUN。 | 不重新编造效果数字，不把竞品更新日志当成 Marguerite 已提升的证明。 |
| [工作台交互研究](../../../workbench-product-interaction-research-2026-11-07.md) | 机会在「意图→计划→执行→等待→恢复→副作用证据→交付回执」；审批与交付回执是长板，单 run/内存投影是中间断点。 | 不重复十款交互产品的机制研究，不建议用更多面板掩盖状态分裂。 |
| [早期 Agent 工作台竞品研究](../2026-10-24-agent-workbench-competitive-research.md) | 多维预算、证据优先、worktree 隔离、远程执行端与 IDE 共存仍有价值。 | 不重复旧的 IDE/终端技术选型；价格与版本只采用本轮新抓页面。 |
| [管理后台实现范式](../2026-11-03-admin-console-survey.md) | 现有站点可采用 FastAPI + SQLite + 模板；邀请码原子兑换、支付未配置/未实现、SMTP 失败与审计字段已有基础；产品 tier 与管理员 role 必须分离。 | 不重新比较 17 个 Admin 框架，不引入重型多服务后台。 |
| 前沿机制研究的原始官方来源 | 长任务需要可归因的 harness、结构化交接、可撤销记忆、独立验证与受控多智能体；长上下文不等于可靠工作长度。 | 不引用内部工作记录作为公开交付链接，不重复论文综述。 |

## 3. 官网实际 IA 与转化角色

### 3.1 主站页面

| 页面 | 当前内容与转化角色 | 主要 CTA / 跳转 | 面向对象 | 本地证据 |
|---|---|---|---|---|
| `index.html` | 获客首屏、品牌片、产品定位、全站入口；核心转化是观看演示与下载。 | `观看 85 秒`→`docs.html#film`；`专用下载`→GitHub 下载器；卡片进入技术文档、模型、案例、日志、下载、服务档位、市场。 | 初次到访的个人用户、开发者。 | [index.html](../../../website/index.html#L143-L180)、[全站卡片](../../../website/index.html#L203-L215) |
| `index.en.html` | 英文获客与下载页，覆盖四入口、证据、版本、截图与下载。 | 锚点跳转与 GitHub 下载；未形成与中文站相同的文档、服务、市场分流。 | 英语个人用户、开发者。 | [index.en.html](../../../website/index.en.html#L33-L52)、[下载区](../../../website/index.en.html#L218-L232) |
| `docs.html` | 单页技术说服与信任：影片、规格、四入口、真实截图、浏览器演示、形态比较、能力、战术、工程纪律、FAQ。 | 多处`下载桌面端`；演示与战术在浏览器本地运行。 | 想深入验证产品的个人与技术人员。 | [规格与 CTA](../../../website/docs.html#L197-L210)、[能力](../../../website/docs.html#L626-L708)、[信任](../../../website/docs.html#L861-L930) |
| `field-notes.html` | 工程案例复盘与开发史，承担信任与差异化证明；不是客户案例。 | 返回相关技术与下载路径。 | 重视工程证据的开发者。 | [field-notes.html](../../../website/field-notes.html#L18-L22)、[开发史](../../../website/field-notes.html#L285-L290) |
| `changelog.html` | 当前版本与 0.2.15–0.2.20 历史记录，承担持续交付信任与再下载。 | `下载最新版`、`查看全部发布历史`。 | 现有用户、评估更新节奏的开发者。 | [changelog.html](../../../website/changelog.html#L24-L56)、[历史版本](../../../website/changelog.html#L57-L121) |
| `download.html` | 下载转化、版本与校验说明、源码构建入口。 | 下载器、GitHub Releases；源码构建为`敬请期待`。 | 已产生安装意图的用户、开发者。 | [download.html](../../../website/download.html#L16-L62) |
| `license.html` | 服务档位与 MIT 边界展示，理论上是定价环节；当前明确只是示例，不构成报价或合同。 | 主要回到首页、市场与下载；无购买、预登记或联系销售 CTA。 | 个人商用、小型组织、企业访客的静态分流。 | [license.html](../../../website/license.html#L21-L36) |
| `market.html` | 资产生态空态，展示会话快照、Skill、MCP、主题桌宠、战术模板字段；不可下载。 | 返回首页与服务档位，无作者入驻或真实资产 CTA。 | 潜在生态用户与作者，仅作边界说明。 | [market.html](../../../website/market.html#L21-L36) |
| `omnipilot.html` | 本地模型技术说明、评测、资产与 SHA256，承担低硬件/离线差异化与信任。 | 模型权重、adapter、release 与校验文件外链。 | 本地模型用户、开发者。 | [omnipilot.html](../../../website/omnipilot.html#L20-L33)、[模型资产](../../../website/omnipilot.html#L71-L93) |

### 3.2 不计入主站 IA 的文件

- `console.prototype.html` 明示「独立原型 · 不进主站导航」，含企业版、配额与结算、租户与成员等**示意**内容；同时明示未接 PSP、数字非真实统计。不能当成企业后台已经上线的证据。[console.prototype.html](../../../website/console.prototype.html#L66-L84)、[诚实边界](../../../website/console.prototype.html#L126-L140)
- `edg-studio.prototype.html` 明示未接主站、无后端，且写明官网是静态站，没有登录/支付/配额后端。不能当成决策图或资产发布生产页。[edg-studio.prototype.html](../../../website/edg-studio.prototype.html#L74-L88)

### 3.3 当前真实转化链

```text
首页获客
  ├─→ 技术长页 / 工程案例 / 更新日志 → 下载 → GitHub Releases
  ├─→ OmniPilot 技术证明 → 模型资产下载
  ├─→ 服务档位示例 → 终止：无报价确认、预登记、联系销售或支付
  └─→ 资产市场空态 → 终止：无真实 bundle、作者入驻或下载
```

由此可确定的本地缺口**类别**是：真实商业转化闭环、团队/企业采购承接、生态作者转化、客户侧社会证明，以及支撑这些环节的安全/隐私/服务条款入口。是否应补成独立页面、如何排序，须由后续竞品证据决定；本页不提前把所有类别都列为 P0。

## 4. 商业与计量底座：不是空白，但尚未闭环

| 领域 | 当前真实实现 | 判定 |
|---|---|---|
| 官网服务档位 | 四档 JSON 为个人非商用 0、个人商用 39、小型组织 199、企业 999；每项都标「示例值，待所有者确认」，不是可执行报价。个人/组织边界按自然人成员数，非席位或并发。 | **示例配置**，不可拿去做竞品价格高低比较。[license-tiers.json](../../../website/license-tiers.json#L1-L50) |
| 活动引擎 | `pricing.js` 能按时间、页面、scope 过滤活动，支持 percent/amount/override、叠加与非叠加、倒计时；当前活动及 20% 同样是示例。 | **规则引擎可复用**，真实 offer、合同与支付尚未成立。[pricing.js](../../../website/pricing.js#L46-L116)、[campaigns.json](../../../website/campaigns.json#L1-L18) |
| 公开交易闭环 | 静态官网明示没有支付、订单、发票、兑换核销或真实预登记提交；服务端另有沙箱订单实现，但不是公开真实交易。 | **公开真实交易未上线**，不能把静态价格卡或沙箱回调当商业上线。[website/README.md](../../../website/README.md#L7-L10)、[payments.py](../../../server/app/multitenant/payments.py#L66-L118) |
| 桌面授权 | `public` 构建的 `LicenseManager` 支持本地快照与加密凭证读取、签名 entitlement 校验、激活、刷新、退出、私有资产列表与下载；激活使用密码或邀请码二选一。非 `public` 构建返回 `internal_unrestricted`，激活等接口为 `NOT_APPLICABLE`。 | **可复用的桌面授权底座**，不等于官网支付或组织后台已完成。[licensing.rs](../../../gui/src-tauri/src/licensing.rs#L142-L232)、[激活](../../../gui/src-tauri/src/licensing.rs#L409-L444)、[Tauri commands](../../../gui/src-tauri/src/licensing.rs#L942-L1036) |
| 授权配置同源 | 桌面激活目标是编译期站点 `SITE_BASE_URL` 的 `/api/license/activate`；官网静态 `license-tiers.json` 是另一份展示配置。当前读取未发现桌面管理器消费该 JSON 的路径。 | **展示档位与运行时 entitlement 不是单一事实源**，后续需对账而非只改文案。[licensing.rs](../../../gui/src-tauri/src/licensing.rs#L409-L444)、[license-tiers.json](../../../website/license-tiers.json#L1-L50) |
| 用量与预算 | `UsageLedger` 由真实台账事件计算 `tokens_used/usd_used`，`BudgetSnapshot` 含 tokens/USD 上限、已用、剩余比例与计量起点；可按会话取快照或取最紧预算。 | **真实计量与预算底座**，不是订阅积分、支付账单或推广返利。[usage/mod.rs](../../../core/src/usage/mod.rs#L852-L910) |
| 邀请与站点后台 | 既有研究已读 `server`：邀请码有高熵、邮箱绑定、有效期、吊销与原子兑换；支付参数不全返回 503，占位实现返回 501；后台审计与邮件表已有基础。 | **服务端零件可复用**，支付和完整后台流程未闭环，不重写 Admin 框架。[管理后台研究 §3](../2026-11-03-admin-console-survey.md) |
| 多租户服务端（默认关闭） | `MARGUERITE_MULTITENANT_ENABLED` 默认 false；开启后挂载注册/登录/会话、设备授权、组织资源、成员、订单、权益、配额与审计 API。成员有 owner/admin/member，资源读写按 membership 校验。 | **可选服务端底座存在，但默认未开放**，不能写成主站已提供组织后台。[config.py](../../../server/app/config.py#L22-L41)、[main.py](../../../server/app/main.py#L438-L443)、[multitenant/api.py](../../../server/app/multitenant/api.py#L287-L420) |
| 沙箱订单与权益 | `PaymentService` 支持幂等订单、plan/campaign 快照、沙箱回调验签、paid/refunded、权益发放/撤销与审计；非 sandbox provider 返回 501。 | **订单状态机可复用，真实 PSP 未配置**；沙箱 paid 不是收入。[payments.py](../../../server/app/multitenant/payments.py#L57-L118)、[回调与权益](../../../server/app/multitenant/payments.py#L128-L234) |
| 组织配额与超限 | `QuotaService` 有 token/edg_cache 周期配额、并发扣减、幂等计量、软/硬限制；超限策略可 `reject/throttle/degrade`，并区分 METERED 与多种未计量状态。 | **超额行为已有可复用合同**，尚未据此证明与桌面 UsageLedger 或公开套餐完全同源。[quota.py](../../../server/app/multitenant/quota.py#L42-L88)、[消费与超限](../../../server/app/multitenant/quota.py#L112-L212) |
| 企业控制台 | 目前主站没有生产入口；原型中的配额结算、权益灰度、租户成员是示意数据。 | **原型，不是企业产品事实**；真实可选服务端与这份视觉原型仍需分开。[console.prototype.html](../../../website/console.prototype.html#L126-L140) |

## 5. 知识库与开发生态底座

| 领域 | 当前真实实现 | 边界 |
|---|---|---|
| 本地知识库 | `KnowledgeBase` 持久化文档、分块、hash、来源路径、mtime/size 与质量计数；支持启动恢复、增量重建和移除源文件对应文档。 | 轻量本地库，不是团队云知识库；单索引加载上限 32 MiB。[store.rs](../../../core/src/kb/store.rs#L16-L47)、[来源与增量](../../../core/src/kb/store.rs#L64-L102) |
| 检索 | `kb.search` 为 BM25；`kb.search.hybrid` 为 BM25 + 向量 + RRF，超过 2000 块诚实降级纯 BM25，默认向量是 hash256，配置后可接真实模型。 | 默认 hash 向量不能宣称与专用嵌入模型等效；大规模效果需实测。[kb/gateway.rs](../../../core/src/kb/gateway.rs#L403-L476) |
| 管理与质量 | 设置面板支持标题+正文入库、检索、列表、删除；知识页另有文件导入、hash、重复/去噪/拒绝/大小/持久化与混合分数展示。 | 已有两个用户面，后续应核对对象与入口是否同源，不再造第三个知识库。[KnowledgeBasePanel.vue](../../../webui/src/components/settings/KnowledgeBasePanel.vue#L38-L124)、[KnowledgePagesView.vue](../../../webui/src/views/KnowledgePagesView.vue#L50-L138) |
| Agent 可达 | Agent 工具目录与能力卡包含 `kb_search/kb_ingest`；写方法在 RBAC 中要求 Developer 或 Admin，Guest 被拒。 | 有 agent 路径与写权限门槛；不能据此推定团队权限、共享空间或跨租户治理已完成。[capability_cards.rs](../../../core/src/agent/capability_cards.rs#L133-L144)、[rbac/policy.rs](../../../core/src/rbac/policy.rs#L43-L54) |
| 生态 | 官网市场只有字段空态；代码内已有 Skill、MCP、知识库、产物等机制。 | 「内部能力存在」尚未转成可分发资产、作者权益、审核、安装转化与第三方收入机制。 |

## 6. Claude 承载相关本地事实

本页只固定承载接缝，不重新核实逐型号官方规格；型号规格引用另一路已有结论。

- 模型种子声明了 Sonnet 4.6、Opus 4.7、Haiku 4.5 的上下文、图像、推理档位、每百万输入/输出 token 美元价与流式稳定性；这些是 `tier_caps_declared` 的**本地声明**，不是本轮重新取得的官方页面证据。[seed_models.json](../../../core/src/model/seed_models.json#L117-L159)、[Haiku](../../../core/src/model/seed_models.json#L323-L343)
- Anthropic 请求已支持 Messages API、tool_use/tool_result、显式 `cache_control`、cache read/write usage，以及 `thinking:{type:"enabled",budget_tokens}`；测试覆盖 stop_reason 归一、思考预算小于 max_tokens、开启思考后移除 temperature。[llm.rs](../../../core/src/model/llm.rs#L1288-L1356)、[wire_api_tests.rs](../../../core/src/model/wire_api_tests.rs#L678-L764)
- 思考支持判断是模型名启发式：Claude 3.7 或 4 系即返回支持；`Normal/Deep/Max` 分别映射 1024/4096/8192 token。它尚未表达 adaptive thinking 与 extended thinking 的不同 wire 类型，因此「能发出思考字段」不等于每个型号档都协议正确。[llm.rs](../../../core/src/model/llm.rs#L3471-L3518)
- 计费模型能表达按百万输入/输出 token、按请求、免费与价格来源；当前字段没有独立表达 cache read/write、长上下文价格档或时段价格。[capability_matrix.rs](../../../core/src/model/capability_matrix.rs#L109-L185)
- 既有 Harness 矩阵的约束继续有效：有真实缓存用量字段不等于所有请求级缓存控制均已统一；静态能力声明不等于真实模型 A/B 已运行。[Harness 矩阵](../2026-11-07-harness-capability-matrix.md)

## 7. 本地基线结论

1. **最短路线不是重写商业底座。** 应复用桌面 entitlement、邀请兑换、UsageLedger、多租户成员/资源、沙箱订单/权益、组织配额与活动规则，先统一展示档位、运行时权益、真实订单和两套用量事实；真实 PSP 另行接入。
2. **知识库不是从零补课。** 竞争差距更可能在多源接入、引用与权限、共享知识、更新治理、首次任务成功与生态分发，而不是再做一个 BM25 页面。
3. **Claude 基础协议可承载，但不能按型号名粗放放行。** 承载工作的重点是逐型号 wire capability、思考类型/预算、完整价格维度和真实验收，不是再写一个 Anthropic provider。
4. **官网当前最强的是工程证据与下载，最弱的是商业、团队与生态转化。** 这一判断只描述本地现状；具体补页和优先级由 Qoder 与其他竞品页面证据决定。
