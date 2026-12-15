# 记忆九域升级 + 子代理活性监管：架构与契约设计（工单 #26，合并 #33 / #32）

- 日期：2026-12-03　分支：muse-bridge
- 性质：**设计与契约文档**。本文不落任何代码、不改 locales/scripts、不跑 cargo/npm/verify.sh，
  也不做任何 git 写操作。所有「现状」结论均引自同批只读审计与调研，标注 path:line。
- 工单关系：本册 = #26（记忆九域升级架构与契约）∪ #33（蜂群 A2+A3+A7：压缩可观测 · 子代理监管 · 协同协议）
  ∪ #32（蜂群 A1+A6：能力注册表 · 自动选择 · 自撰写受控流程）。三者共用一份契约面，避免 RPC/事件重复声明。
- 下游：#27（core 实现）→ #28（UI 实现）→ #29（统一构建·基准·截图·交付）。
- 输入（已全文读入）：
  `D:/temp/memory-upgrade/research-memory-lifecycle.md`（下称**调研A**，机制编号 1a/1b/2a/2b/3–10 + 建议 R1–R5）；
  `research-retrieval-vector.md`（**调研B**，§1–§6 + 附录来源编号 [B-1]–[B-34]）；
  `research-cache-distill-ux.md`（**调研C**，§1–§8，来源编号 [C-1]–[C-35]）；
  `audit-core-memory.md`（九域①②③⑥⑨ 我方现状）、`audit-core-context-cache.md`（④⑤⑦⑧）、
  `audit-gateway-rpc.md`（RPC/事件面 + 追加面清单）、`audit-ui.md`（webui/mobile UI 面）。
- 证据分级（沿用审计口径）：**【证据】**= 已读到 path:line 的实际代码或实测数据；
  **【推断】**= 由结构合理推出但未逐行验证；**【空白】**= 无任何来源/代码可依，本文给出**自定义方案**并标 `ADR 候选`。
- 红线：网关令牌（`IPQD` 开头）**不读取、不输出、不入日志**；本文所有「归因/对账」设计一律使用
  sha256 指纹而非原文（形态出处 [C-7]），与 #26 的缓存面板纪律同构。

## 目录

| 章 | 内容 |
|---|---|
| ① | 现状摘要（九域 有/半有/没有 一览 + 监管/能力两面补充） |
| ② | 设计总则（本地优先 / SQLite 单库 / 离线可降级 / 不引重型云栈，逐条「采用/不采用/为什么+来源」） |
| ③ | 存储契约（memory 表 + memory_link 表 + 迁移与回滚） |
| ④ | 检索契约（jieba FTS5 + sqlite-vec 双路 → RRF → 可选 rerank；版本戳记与重建） |
| ⑤ | 组装与缓存契约（预算组装 / 前缀稳定化 / 残差 0 命中率对账） |
| ⑥ | 生命周期契约（写入 / 召回三因子 / 遗忘曲线 / 双时态冲突 / 过期×更新交互语义） |
| ⑦ | 经验蒸馏契约（轨迹 → sleep-time → 补丁提案 → 审批 → 版本化回滚；三线互喂） |
| ⑧ | 子代理监管协议（#33：心跳 / 活性证据 / 卡住判定 / 六态状态机 / 重试-改派-终止 / 自检循环 / 脱离托管与断点续跑 / 分发契约七字段） |
| ⑨ | 能力注册表面（#32：能力·权限·成本·延迟·可靠性 / 意图路由 / 无合适工具显式说明 / 自撰写受控流程） |
| ⑩ | RPC / 事件追加面（含需主会话串行合并点） |
| ⑪ | 分阶段施工计划与目标函数口径（#27→#28→#29；trace A/B，不编指标） |
| ⑫ | 剩余风险与待用户确认项 |

---

## ① 现状摘要

> 判定口径与审计册一致：**有** = 默认生效的真实生产路径；**半有** = 骨架真实但关键策略默认关/零接线/能力残缺；
> **没有** = 多形状多位置搜索无果。行号 = 工作区版本（工作区长期有未提交改动，行号非 HEAD）。

### 1.1 九域一览（引 `audit-core-memory.md` / `audit-core-context-cache.md` 判定总表）

| 域 | 判定 | 我方现状一句话 | 关键证据（path:line） |
|---|---|---|---|
| ① 记忆分层 | **半有** | 9 层开关模型真实接线；去重/同 key 取代已实现；衰减·冲突裁决·三因子加权属「建好未接线」或默认关 | `core/src/memory/layers.rs:44-54`（FLOOR_ORDER 九层）、`persistence/config.rs:261`（tiered 默认关）、`memory/promote.rs:109-111`（7 天半衰期 retention，唯一调用在测试 `:431`）、`memory/temporal.rs:26`（模块自认「尚未接线」，callers 0 命中）、`memory/scoring.rs:122-134`（词面优先单因子） |
| ② 经验自动沉淀 | **半有** | 回合外 LLM 抽取真实产出 189 条，但输入只有首尾 3000 字符对话文本，来源指针缺失、置信度恒 0.6、验证闭环断链 | `core/src/tui/workbench/mod.rs:385-395`（spawn extract）、`:508-521`（MAX_EXTRACT_INPUT_CHARS=3000）、`memory/experience.rs:113-121`（默认 confidence=0.6、status=draft、session_key 空）、`D:/temp/memory-upgrade/ledger-probe.log`（189 条全 draft、validated=0） |
| ③ 知识库 | **半有** | BM25/分块/去噪/去重/RRF 真实；增量重建「检测真实、执行零接线」，drifts=117 标记后 3 周无人重建；rerank 不存在；单一全局命名空间 | `core/src/kb/store.rs:300-350`（apply_changes）、`kb/gateway.rs:142-221`（启动自检只写 `rebuild_required.json`）、`kb/gateway.rs:1196,1221`+`integrity.rs:215`（apply_changes 唯一 callers 全是测试）、`domain/capabilities.rs:176`（宣称「本地向量检索+重排」与代码不符）、`kb/gateway.rs:467-511`（hybrid 每次全量重嵌入、向量不持久化） |
| ④ 上下文预算组装 | **有** | 台账+窗口自适应预算+4 层渐进压缩+交接优先+分段账本+组装报告全链路真实；pin=前缀冻结+Required 切片；新契约组装默认灰度关 | `core/src/context/session.rs:35-48`（budget_for_window）、`model/prompt_contract.rs:185-209`（SlicePriority::Required）、`gateway/chat.rs:4219-4223`（`MARGUERITE_FEATURE_PROMPT_CONTRACT` 默认 false）、`prompt_contract.rs:273-405`（AssemblyReport） |
| ⑤ 缓存命中 | **有** | 前缀稳定化+客户端三层缓存+服务端 KV 计量双轨真实，口径诚实且有回归守卫；但稳定前缀实测仅 122 token，低于一切 provider 门槛 → 恒 0 命中是结构问题 | `core/src/cache/mod.rs:556-819`（coverage 主指标）、`gateway/cache.rs:393-471`（回归守卫）、`gateway/chat.rs:4168-4170`（122 token 自述）、`context/prefix_guard.rs:27-85`（PrefixPin SHA-256） |
| ⑥ 类脑 | **半有** | 真巩固在 memory 层、真扩散激活在 synapse；aris_brain 是真实确定性状态机但决策不进执行链、「夜间巩固」是计数器算术；harness_evo 是未编入 crate 的孤儿模块 | `memory/synapse.rs:167-229`（扩散激活）、`:282-300`（6h ×0.9 边衰减）、`aris_brain.rs:441-448`（夜间巩固=计数器）、`chat.rs:712-726`（psi 只广播不路由）、`core/src/lib.rs:60`（只有 `pub mod harness;`，harness_evo 0 引用） |
| ⑦ 向量 | **半有** | 可替换嵌入抽象 + long_term「后端名+分词版本」口径戳记与自动重建真实；无 ANN/sqlite-vec/hnsw（全线性扫描），experience 无戳记、kb 向量不持久化、tiered 写死哈希后端 | `memory/embedding.rs:21-38`（Embedding trait）、`:40-57`（默认 local-hash 256）、`memory/long_term.rs:37-48,233-258`（vector_format 戳记+align 重建）、`kb/hybrid.rs:293-301`（全量余弦扫描）、审计扫描 `sqlite_vec\|hnsw\|onnxruntime\|candle` 于 core/src **0 命中** |
| ⑧ 权重 | **半有** | 各处权重真实存在且可解释，但 Rust core 全部硬编码、config 零 weight 字段；三因子加权和曾被实测推翻；OmniWeights/with_weights 建好未接线；边界：仅指本仓 core/src 现状扫描，不覆盖 pyengine 与 workbench 的权重实现 | `persistence/config.rs`（`weight` -i 0 命中）、`memory/tiered.rs:7-13`（0.60/0.30/0.10 魔数被中文基线推翻的成文教训）、`kb/fusion.rs:24`（RRF_K=60 常量）、`kb/hybrid.rs:105-124`（with_weights 零生产调用）、`model/omni.rs:14-50`（OmniWeights 未接线） |
| ⑨ 轨迹蒸馏 | **半有** | 轨迹→失败信号→提案→人工审核台账真实（selfevolve），但「Live」停在台账无执行器；tool_ledger/audit 两条轨迹旁路；brief 是执行前意图蒸馏，三条蒸馏线互不喂 | `harness/meta.rs:364-392`（ChangeTarget 白名单 13 类，含 MemoryWeight/RetrievalPolicy）、`:1182-1222`（approve/promote_live 仅台账状态迁移）、`chat.rs`+`agent/` grep `selfevolve` **0 命中**、`brief/mod.rs:705-735`（输入仅 context_entries，不读轨迹）、`tools/reliability.rs:557-584`（tool_ledger 生产库实测 **0 行**） |

### 1.2 九域之外的两面（本册新增契约的落点）

**监管面（#33 要补的洞）——现状是「主回合有看门狗，子代理与后台任务没有」**：

- 【证据】主对话回合已有真实卡死兜底：`gateway/chat.rs:3138-3230` `spawn_turn_watchdog`（独立 OS 线程，
  阈值 `DEFAULT_TURN_STALL_SECS=90`，`chat.rs:3007`，env `MARGUERITE_TURN_STALL_TIMEOUT_SECS` 可覆盖），
  发 `TURN_STALLED` 终态帧并 abort；且已解决两个误杀场景——等待用户不算卡死（`turn_waiting_on_user` `:3122-3131`）、
  终态单发布者（`terminal.swap` `:3188`）。**这是本册状态机可直接复用的成熟件**。
- 【证据】但监督只覆盖「主回合」：`gateway/run_registry.rs:34-61` 是**内存投影**（`MAX_SESSIONS=128`、24h 过期、
  心跳明确不算产出 `:148-152`），重启即归零（模块头 `:16-18` 自述）；`latest_snapshot()`（`:308-332`）供手机
  `/api/phone/progress` 单行进度，没有「每个子任务一张卡」的结构。
- 【证据】子代理状态只有 5 态且无心跳：`agent/subagent.rs:97-108` `SubAgentStatus = Pending|Running|Completed|Failed|TimedOut`；
  `harness/subagent.rs:1-15` 补齐并发闸门/预算隔离/sidechain 转录（`<data_dir>/harness/subagents/<id>.jsonl`），
  但**无活性证据、无卡住判定、无重试/改派/终止操作面**。
- 【证据】运行时台账有骨架缺活性列：`harness/ledger.rs:724-742` `harness_runs(run_id, session_id, trace_id, target,
  status, started_at_ms, ended_at_ms, elapsed_ms, prompt_tokens, output_tokens, model, policy, error_code, verdict)`
  ——**没有 last_heartbeat_at / last_activity_evidence / state 六态**；`verdict` 四值 `passed|failed|unverified|unknown`
  （`:31-38`）默认 `unverified`，正是「不拿 status=ok 冒充通过」的现成纪律。
- 【证据】断点续跑分三档成熟度：回合级真实（`agent/stream_loop.rs:1193`「跳过第 N 轮模型请求，从 pending 调用继续」）、
  步骤级真实（`agent/task_checkpoint.rs:28-32`：计划路径改走 `plan::checkpoint`，按步骤记录续跑）、
  整任务重放**不支持**（`task_checkpoint.rs:18-22`：`tasks.checkpoint.replay` 如实回 `TASK_REPLAY_UNSUPPORTED`）。
- 【证据】超时预算已有观测学习：`agent/timeout_learning.rs:1-30`（自适应超时，**只增不减**红线、样本不足不用分位数）、
  `agent/tool_cycle::default_timeout_for` 三层静态表。
- 【推断】因此「后台任务脱离托管/回收」「子代理卡住标红」「断点续跑产品化」目前是空白面（ADR 候选 A-3/A-4）。

**能力面（#32 要补的洞）**：

- 【证据】能力卡存在但字段不含权限/延迟/可靠性：`agent/capability_cards.rs:40-52`
  `CapabilityCard{id, family, tools, entries, triggers, prerequisites, fallback, forbidden_shortcuts, cost}`；
  `:54`「顺序固定（稳定半区必须逐字节可复现）」= 前缀纪律已内建。
- 【证据】意图路由是稀疏激活打分而非能力契约：`agent/sparse_activation.rs:62-71`
  `3.0×relevance + 0.5×usage + 0.8×hit_rate + 0.6×UCB`，`MIN_RELEVANCE=0.12`，top-k 10/6，env 开关默认开；
  模型选择 `model/router.rs:633-635`→`:541-572` 是 **intent×complexity 规则表 + priority**，规则表
  `include_str!("routing_rules.json")` 编译期打包（`:1224,1372-1376`），21 条有测试钉死。
- 【证据】统一能力注册表存在，但它是**产品叙事清单**：`domain/capabilities.rs:1-9`「产品的能力清单唯一来源」，
  成熟度 `Real|Partial|Narrative`（`:71-80`），且实测有失实条目（`:176` kb.rag 宣称重排、`:218` 经验升格闭环标 Real，
  均与代码不符，见 audit 域③/域②）。
- 【证据】能力自检已存在但只读且无常循：`agent/capability.rs:1-18`（`agent.selfcheck`：真实工具/MCP/技能/人设来源摊成事实，
  30s 缓存 `:33`），`cli/program.rs:86`「能力自检（真实落地状态）」。**「无合适工具时显式说明」全仓 0 命中**
  （形状 `没有合适|无合适|no_suitable`）→ 设计空白（ADR 候选 A-5）。
- 【证据】自撰写已有零件但未成受控流程：`skills.create/update/setEnabled/coverage` RPC（`gateway/methods.rs:3700-3704`）、
  `ChangeTarget::ToolScript/SkillDefinition/ExpertChecklist` 提案白名单（`harness/meta.rs:364-392`）、
  沙箱回放四闸（`:1-30` 模块头的 PromotionCriteria）——但无「沙箱验证 + 用户确认门」串成的端到端流程。

### 1.3 UI 面（引 `audit-ui.md` §0）

| 域 | webui | mobile | 一句话 |
|---|---|---|---|
| 记忆管理 | 半有 | 有（仅本机） | `/memory` 七面板列表/治理/导入齐（`MemoryView.vue:12-20`），Agent 记忆只读（`api/agentMemory.ts:147-196` 无写接口）、无衰减/冲突可视化 |
| 知识库 | 半有 | 没有 | 检索/摄入/质量/wiki 齐（`KnowledgePagesView.vue:425-490`），无索引过程态、无 `kb.*` 增量重建、无命名空间 |
| 上下文检查器 | 半有 | 没有 | 压力/预算/注入快照散布五处（`ChatContextMeter.vue:89-167`、`CacheStrip.vue:166-174` 账本一行、`EngineHealthView.vue:825-836` JSON 截断回显），无集中页 |
| 缓存面板 | 有 | 没有 | composer 三把尺子 + 中枢三层仪表 + keepalive 状态机（`CacheStrip.vue:1-11`、`ControlCenterView.vue:240-280`、`promptCacheKeepalive.ts:1-23`） |

- 【证据】chat 右侧面板已是合流点：`webui/src/components/chat/RightSidebar.vue:43-70`（tab 容器）、
  `composables/chat/useChatSidebarPanels.ts:26-45`（任务轴只读三条真实来源：`plans.list`+`plan_run`+`progress(step_progress)`、
  `team.members`+`progress(orchestration)`、`approval`；找不到真实节点显示空态，「不用消息冒充」）、
  `components/chat/BackgroundTaskTab.vue:1-45`（编排 runs + 流水线 steps 卡列表，D11 谎报防线：分母不真实不打百分比）。
  → 本册的「子代理状态卡」直接挂这套面板，不新造第二条数据通路。
- 【证据】mobile 侧唯一进度口是单行 `latest_snapshot()`（`phone/Net.kt:86-150` 只打 `/api/phone/{redeem,progress,revoke}`），
  且记忆与网关零同步（`phone/Rpc.kt:250-363` 无 memory.*/kb.*/cache.*/context.*）。

### 1.4 现状小结（本册要解决的四件事）

1. **记忆的「策略层」全在开关后面**：衰减（默认关）、冲突双时态（零接线）、频率（测试钉死不得进 rank）、
   重要度（只进写闸不进召回）→ 召回退化为词面单因子，九域里最贵的东西没在用。
2. **检索栈缺三块地基**：中文 FTS5 分词（unicode61 整句成单 token）、持久化向量索引、嵌入版本与重建执行
   （KB drifts=117 无人重建是同一失能的产品级表现）。
3. **三条蒸馏线互不喂、闭环止于台账**：轨迹→经验断链、提案→运行时断链、brief 不吃结果，且 tool_ledger 生产 0 行。
4. **活性监管只在主回合**：子代理与后台任务既无状态卡也无心跳/证据/处置面，「跑没跑死」只能靠用户盯。

---

## ② 设计总则

### 2.1 八条总则（本册所有契约都须能回指到这里）

| # | 总则 | 含义 | 破约即缺陷 |
|---|---|---|---|
| P1 | **本地优先，云只做增益** | 记忆/检索/蒸馏/监管全链路在断网+无云端模型时必须可用；LLM 打分与嵌入只提升质量，不是运行前提。走现有模型路由 cheap 档，失败静默回退规则并记 provenance（调研A R3/R4）。 | 任何「没有 X 就写不进/查不出」的设计 |
| P2 | **SQLite 单库单事务** | 记忆主数据、FTS5 索引、向量表、链接表、版本表、监管台账同库异表、同事务写入；不引第二存储引擎（调研A R1、调研B §2.5）。 | 需要跨库对齐一致性的任何组件 |
| P3 | **离线可降级 + 降级必须可见** | 检索三档降级链（L-full / L-fts / L-like，调研B §6.3）、写路径三级（L0 规则 / L1 抽取 / L2 逐字，调研A R3）；每次降级写 `meta` 并在 UI 显示「当前为降级模式」——与仓库「[SKIP] 永远不算通过」文化同构。 | 静默变绿、把「无样本」显示成 0% |
| P4 | **不引重型云栈/过度工程** | 万~十万条规模下 ANN、KG+PPR、图数据库、云端嵌入、多向量存储一律不做（调研B §5.3 防过度工程清单）。 | 为「能力叙事」引入第二个常驻服务 |
| P5 | **基线优先，改动须过对拍** | 任何记忆/检索策略改动，必须在自建中文标注集 held-out 上**不劣于「逐字 + jieba FTS5 基线」**才允许合入；写路径成本（调用数/token/时间）回归即红（调研A R5、调研B §5.1/§6.4）。 | 拿论文自测数字替代本地实测 |
| P6 | **状态与宣称必须有证据** | 子代理「在跑」必须给出证据四件套（进程/日志/文件 mtime/工具回执）；能力宣称必须与代码一致——现成反例：`domain/capabilities.rs:176` 宣称 kb 有重排、`:218` 宣称经验升格闭环 Real，均与代码不符，本册要求撤下或兑现。 | 用 `status=ok` 冒充 `verdict=passed`（`harness/ledger.rs:31-38` 已有四值口径，沿用） |
| P7 | **用户主权与可回滚** | 蒸馏产物默认**提案制**（diff + 证据指针 + 置信度 → 用户审批 → 版本化 → 可回滚），不自动应用（调研C §4.5：Cursor 移除自动记忆是最强镜鉴 [C-24]）；自撰写扩展默认「用户确认后启用」；用户显式「忘掉 X」是唯一即时物理删除通道（调研A R2）。 | 悄悄改写影响后续所有任务的 profile |
| P8 | **前缀稳定性是一等约束** | 记忆/经验/路由等动态内容**只进尾部**，冻结前缀（tools + 静态段）必须 ≥ provider 门槛；能力表驱动判定，禁止模型名硬编码门控（调研C §1.3/§6 轴 1，CacheLint 120 例缺陷 [C-6]）。 | 新契约把检索结果塞进稳定前缀 |

### 2.2 采用 / 不采用裁决总表（逐条对应调研，含来源链接）

**记忆机制（调研A）**

| 项 | 裁决 | 为什么 | 来源 |
|---|---|---|---|
| 记忆流三因子检索（recency/importance/relevance，归一后加权） | **采用**（改：时间单位天、权重按 kind 分档） | 一条 `ORDER BY` 即可进 SQLite，零新依赖；游戏小时尺度不适用桌面会话 | [arXiv 2304.03442 §4.1](https://arxiv.org/html/2304.03442v2)、[generative_agents](https://github.com/joonspk-research/generative_agents)、调研A 机制 1a |
| Reflection 批归纳（洞察带证据编号） | **改造采用**：sleep-time/idle 触发，阈值三者取先 | 桌面事件密度远低于沙盒，GA 的 150 必须重标定 | 同上 §4.2、调研A 机制 1b/R4 |
| 三层记忆 core/recall/archival | **采用**（映射 persona/mode=core、会话史=recall、提炼事实=archival） | 与九域「记忆分层」语义一一对应，一库多表即可 | [MemGPT arXiv 2310.08560](https://arxiv.org/abs/2310.08560)、[Letta memory blocks](https://docs.letta.com/concepts/memgpt)、调研A 机制 2a |
| 自编辑记忆 API（agent 工具改自己记忆） | **改造采用**：自动抽取为主干，自编辑为补充，每次编辑写 diff 进台账 | 全靠 agent 自觉会漏记；台账化 = 可审计 | Letta/MemGPT 同上、调研A 机制 2b |
| Mem0 两阶段 extract→update | **改造采用**：保留形态，DELETE 一律改失效标记，UPDATE 保守化，写调用预算 ≤2 次/轮 | 审计显示关掉 UPDATE+DELETE 后 LoCoMo 反而 67.36→69.42；Mem0 匹配实例没跑赢逐字 RAG | [arXiv 2504.19413](https://arxiv.org/abs/2504.19413)、[arXiv 2610.30755](https://arxiv.org/abs/2610.30755)、[MemDelta arXiv 2606.29914](https://arxiv.org/html/2606.29914v1)、调研A 机制 3 |
| 遗忘曲线 R=exp(−t/S) + 频率加权 | **采用**（作为衰减/清理主干公式，删除阈值自定） | 两列即可实现，零 LLM 成本补 LLM 打分漂移 | [arXiv 2305.10250](https://arxiv.org/abs/2305.10250)、[MemoryBank repo](https://github.com/zhongwanjun/MemoryBank-SiliconFriend)、调研A 机制 4/R2 |
| A-MEM 原子笔记 + 显式链接 | **改造采用**：采用结构与链接表；旧笔记自动演化降级到 sleep-time，不进同步写路径 | 每写一次都要 LLM 在离线/低配不可接受 | [arXiv 2502.12110](https://arxiv.org/abs/2502.12110)、[AgenticMemory](https://github.com/WujiangXu/AgenticMemory)、调研A 机制 5 |
| Zep/Graphiti 双时态（valid/invalid + created/expired，冲突标失效不删除） | **概念采用、实现不采用**：只做关系表四时戳列，不引 Graphiti/Neo4j，异步入图改同步写行 | 图栈对单机过重且违背 P2；四列时戳在关系表几乎免费，正面回答「冲突/过期」两域 | [arXiv 2501.13956](https://arxiv.org/abs/2501.13956)、[graphiti](https://github.com/getzep/graphiti)、调研A 机制 6 |
| 写时 LLM 重要度打分 | **改造采用**：规则分为主 + LLM 精化可选批处理 + 召回命中做动态强度 | 每条一次 LLM 会把写成本放大；打分漂移是成文批评 | 调研A 机制 7、[MEMOIR arXiv 2611.07631](https://arxiv.org/html/2611.07631v1) |
| 用户画像持续演化 | **采用**：画像=特殊 kind 高持久度记忆，不衰减不清理，变更走 ledger，UI 可见可编辑 | persona/mode 已是一等公民；可见可编辑解决「被模型悄悄写歪」 | MemoryBank/Letta V2 MemFS+dreaming（[C-21](https://docs.letta.com/guides/agents/sleep-time-agents)/[C-22](https://docs.letta.com/concepts/memfs)）、调研A 机制 8 |
| 经验自动沉淀（轨迹→教训，洞察池投票升降） | **改造采用**：只做「事件触发 + sleep-time 批蒸馏 + 置信升降」，不做 RL/在线演化 | ExpeL 数字来自游戏/问答任务域，桌面助手无先例（调研A §3-1） | [Reflexion arXiv 2303.11366](https://arxiv.org/abs/2303.11366)、[ExpeL arXiv 2308.10144](https://arxiv.org/abs/2308.10144)、调研A 机制 9 |
| LongMemEval/LoCoMo 作为验收轴 | **采用**（作验收与迭代顺序依据，不作运行时机制） | 细粒度 value + 事实增强 key + 时间感知查询扩展是被证有效且便宜的三板斧 | [arXiv 2410.10813](https://arxiv.org/abs/2410.10813)、[arXiv 2402.17753](https://arxiv.org/abs/2402.17753)、调研A 机制 10 |

**检索栈（调研B）**

| 项 | 裁决 | 为什么 | 来源 |
|---|---|---|---|
| jieba-rs 分词 + FTS5(unicode61) 主路 | **采用（P0）** | 官方文档直推：汉字属 Lo，连续汉字整句成单 token，`MATCH '记忆'` 命中不了「我的记忆库」；纯 Rust 零 native 依赖 | [SQLite FTS5 §4.3.1](https://www.sqlite.org/fts5.html)、[jieba-rs](https://github.com/messense/jieba-rs)、调研B [B-17][B-23] |
| FTS5 trigram 辅表兜底 | **采用（兜底）** | 2 字以下与专名漏检的保险丝；SQLite 内置零依赖，代价是索引膨胀 | [FTS5 §4.3.4](https://www.sqlite.org/fts5.html)、[3.34.0 release log](https://www.sqlite.org/releaselog/3_34_0.html)、调研B [B-17] |
| wangfenjin/simple tokenizer | **不采用（备选）** | C++ 扩展 + cppjieba 依赖要编译进产物，违背 P4；拼音搜索不在需求域 | [simple](https://github.com/wangfenjin/simple)、[作者博客](https://www.wangfenjin.com/posts/simple-tokenizer/)、调研B [B-24] |
| sqlite-vec vec0（512 维 cosine，同库同事务） | **采用** | 同库 ACID 无双存储；Rust crate cc 静态链接，Tauri/Windows 零 DLL；此规模 brute-force 够用 | [sqlite-vec](https://github.com/asg017/sqlite-vec)、[Rust 文档](https://alexgarcia.xyz/sqlite-vec/rust.html)、[稳定版博客](https://alexgarcia.xyz/blog/2024/sqlite-vec-stable-release/index.html)、调研B §2 |
| hnswlib / USearch | **不采用** | 独立索引文件 = 双写一致性问题；能力过剩，exact 模式也不比 vec0 快 | [hnswlib](https://github.com/nmslib/hnswlib)、[usearch](https://github.com/unum-cloud/usearch)、调研B [B-15][B-16] |
| LanceDB | **不采用（保留升级路径）** | 它是第二个存储引擎，跨引擎事务/备份自管，违背 P2；官方自己说「10 万行以下索引是不必要的开销」 | [lancedb](https://github.com/lancedb/lancedb)、[Vector Indexing 文档](https://docs.lancedb.com/indexing/vector-index)、调研B [B-14] |
| ANN 索引（万~十万向量） | **不采用** | 两路独立证据（LanceDB 官方 + 作者基准外推）指向此规模无需 ANN | 调研B §2.3/§5.2 |
| bge-small-zh-v1.5（24M/512）默认档 | **采用** | C-MTEB 中文检索 63.07 > E5-base 61.63 > ada-002 52.00；24M 单条 CPU 毫秒级 | [模型卡](https://huggingface.co/BAAI/bge-small-zh-v1.5)、[C-Pack arXiv 2309.07597](https://arxiv.org/html/2309.07597)、调研B [B-5][B-28] |
| bge-m3 升级档（长文本/多语） | **采用（升级档）** | 8192 token + dense/sparse/colbert 三合一；MIRACL zh dense 62.7 vs BM25 17.5 | [bge-m3](https://huggingface.co/BAAI/bge-m3) 见调研B [B-4][B-29] |
| multilingual-e5-small / paraphrase-MiniLM-L12-v2 | **不采用** | 前者中文弱且必须加 `query:/passage:` 前缀；后者 max_seq 128 对记忆 chunk 是致命的 | [e5-small](https://huggingface.co/intfloat/multilingual-e5-small)、[MiniLM](https://huggingface.co/sentence-transformers/paraphrase-multilingual-MiniLM-L12-v2)、调研B [B-6][B-30][B-31] |
| fastembed crate（ort/ONNX，CPU int8 默认，CUDA fp16 可选） | **采用** | 同步 API 无需 Tokio；模型清单内嵌全部候选 + reranker | [fastembed-rs](https://github.com/Anush008/fastembed-rs)、[ort](https://github.com/pykeio/ort)、[ONNX 量化文档](https://onnxruntime.ai/docs/performance/model-optimizations/quantization.html)、调研B [B-20][B-22] |
| candle / llama.cpp 侧车嵌入 | **备选** | 纯 Rust 无 C 运行时（candle）或复用既有 GGUF 侧车（llama.cpp `/v1/embeddings`+`/reranking`），但当前路径成熟度不如 ONNX | [candle](https://github.com/huggingface/candle)、[llama.cpp server README](https://github.com/ggml-org/llama.cpp/blob/master/tools/server/README.md)、调研B [B-21][B-19] |
| RRF k=60 融合（双路各 top-50） | **采用** | 只用名次免疫量纲；原论文 + Elastic 默认 + Qdrant 4/5 数据集胜单路 | [Cormack SIGIR 2009 PDF](https://cormack.uwaterloo.ca/cormacksigir09-rrf.pdf)、[Elastic RRF](https://www.elastic.co/docs/reference/elasticsearch/rest-apis/reciprocal-rank-fusion)、[Qdrant Hybrid](https://qdrant.tech/articles/hybrid-search/)、调研B [B-1][B-9][B-10] |
| 分数归一加权融合（Weaviate RSF / Qdrant DBSF） | **备选不默认** | 需按查询归一、调参面大；有标注集后再对比 | [Weaviate hybrid](https://docs.weaviate.io/weaviate/search/hybrid)、调研B [B-12][B-10] |
| 可选 rerank：bge-reranker-base ONNX，仅 top-10~20，默认关 | **采用（可选档）** | MIT、中英、有官方 ONNX；CPU 10 候选 47–156ms 可接受，100 候选 0.5–5s 不可进同步路径；且 5 数据集里只有 2 个过 held-out 验证 | [bge-reranker-base](https://huggingface.co/BAAI/bge-reranker-base)、[Qdrant When Is a Reranker Worth It](https://qdrant.tech/documentation/search-tuning/when-a-reranker-is-worth-it/)、调研B [B-11][B-26] |
| bge-reranker-v2-m3 | **备选** | Apache-2.0、多语更强但 568M 更重，CPU 慢约一倍 | [模型卡](https://huggingface.co/BAAI/bge-reranker-v2-m3)、调研B [B-27] |
| jina-reranker-v2 | **禁用** | **CC-BY-NC-4.0 非商用**，且 ONNX CPU 路径 <2 docs/s | 调研B §1.1/[B-11] |
| HippoRAG / GraphRAG（KG + PPR） | **不采用** | 增益集中在多跳（2Wiki +20pp），弱多跳反被 dense 击败；建图要 LLM 常驻 | [arXiv 2405.14831](https://arxiv.org/abs/2405.14831)、调研B [B-2] |

**缓存 / 蒸馏 / UX（调研C）**

| 项 | 裁决 | 为什么 | 来源 |
|---|---|---|---|
| Anthropic 面顶层 `cache_control` 自动缓存 + tools/system 显式断点 | **采用** | 一行改动覆盖多轮主干，断点自动前移；官方推荐布局 | [Anthropic cookbook](https://raw.githubusercontent.com/anthropics/anthropic-cookbook/main/misc/prompt_caching.ipynb)、[AWS Bedrock](https://docs.aws.amazon.com/bedrock/latest/userguide/prompt-caching.html)、调研C [C-3][C-1] |
| 1h TTL 用于 persona/系统段 | **改造采用**：按会话节奏选档 | 桌面突发节奏下 1h 写 2× 一次性 vs 5min 每次过期 1.25×，小时内 ≥2 次重写即回本 | 调研C [C-1][C-3]/§1.4 |
| OpenAI 面 `prompt_cache_key`=会话 id + 前缀 ≥1024 | **采用** | 官方路由 hint；单机远达不到 ~15rpm/key 上限 | [Azure OpenAI](https://learn.microsoft.com/en-us/azure/ai-services/openai/how-to/prompt-caching)、调研C [C-2] |
| 一次性蒸馏/打分调用关缓存 | **采用** | GPT-5.6+ 上单次 ≥1024 token 开缓存白付 1.25× 写费 | 调研C [C-5][C-2] |
| 缓存能力表（模型→最小长度/TTL/标记形状/价格倍率，带日期） | **采用** | CacheLint 120 缺陷里 37 例是模型名硬编码门控；provider 语义会漂移 | [arXiv 2610.34817](https://arxiv.org/html/2610.34817v1)、调研C [C-6] |
| 残差 0 对账恒等式 + miss 三分类 | **采用** | 比单一百分比强在可归因；复用现有 drift scope + prefix_operations | 调研C [C-7]/§3.3 |
| 健康三档（90/70）+ 只列异常行 | **采用（阈值自标定）** | 借形不借值——是经验值非权威标定 | 调研C [C-7] |
| 换 key/换模型用 sha256 指纹归因 | **采用（硬红线）** | 与本任务「网关令牌绝不可读取/输出」同构 | 调研C [C-7]/§3.3-6 |
| vLLM APC / SGLang RadixAttention 作本机默认栈 | **不采用** | Linux-only + 4GB KV 池 + 单用户并发≈1，收益/成本比差；机制与 Marguerite 客户端 PrefixCache 同构 | [vLLM APC](https://docs.vllm.ai/en/latest/features/automatic_prefix_caching.html)、[安装要求](https://docs.vllm.ai/en/latest/getting_started/installation/gpu.html)、[SGLang blog](https://lmsys.org/blog/2024-01-17-sglang/)、调研C [C-9][C-11][C-12] |
| llama.cpp `cache_prompt`（默认开）单 slot 保多轮命中 | **采用（本地路径）** | token 级前缀复用免费且默认开 | 调研C [C-14] |
| `--cache-idle-slots`/`--cache-ram` 跨会话存档 | **暂缓（守卫）** | issue #27148 并发串话报告未消解，多会话网关先实测正确性 | 调研C [C-14]/§2.2 |
| 索引/明细分离 + 渐进披露（MEMORY.md 200 行/25KB + 主题文件按需） | **采用** | Claude Code 与 Letta MemFS 同构收敛 | [Claude Code memory](https://code.claude.com/docs/en/memory)、[MemFS](https://docs.letta.com/concepts/memfs)、调研C [C-20][C-22] |
| git 式版本化记忆 | **改造采用**：SQLite 版本表/台账模拟 commit-diff-rollback | 主存储不变（P2），不引真 git 依赖 | [Letta Memory & dreaming](https://docs.letta.com/guides/agents/sleep-time-agents)、调研C [C-21]/§4.5 |
| 蒸馏产物自动应用 | **不采用** | Cursor 1.0 beta→1.2 批准门→2.1 官方移除：云端存储×隐私互斥、不可审计是结构性原因 | 调研C [C-24]/§4.2 |
| sleep-time compute 批处理 | **采用（触发器借形）** | 论文数字（~5×/+13%/+18%）全为作者自测，只在「同项目同模板重复率高」处摊销 | [arXiv 2504.13171](https://arxiv.org/abs/2504.13171)、调研C [C-23] |
| sidecar 常驻小模型做后台抽取 | **不采用为默认** | 走现有模型路由 cheap 档 + 失败降级规则，不新增常驻模型 | 调研C [C-24]/§4.5、调研A R4 |

### 2.3 与现状的对齐（不推倒重来）

1. **不新建第二套记忆系统**：本册的 `memory` 表是**目标主表**，落地方式是「新增 + 视图化旧表 + 分域迁移」，
   旧表（`long_term_memory`、`tiered_memory`、`experience_ledger`、`cross_project_facts.jsonl`）在 #27 期间保持可读，
   避免把 `memory.layers.status` 四路搜索一次打断（`core/src/memory/gateway.rs:115-233`）。
2. **复用已有成熟件**：卡死判定复用 `spawn_turn_watchdog` 的三条经验（独立 OS 线程、等待用户不算卡死、终态单发布者）；
   版本戳记复用 `long_term.rs:37-48` 的「后端名+分词版本」形态；台账追加性复用 `harness_items` 的 UPDATE/DELETE 拒绝 trigger（`harness/ledger.rs:758-765`）。
3. **不改既有语义，只增字段**：`cache.status` 已是全量聚合面，本册遵循「只增字段不改既有语义」先例（`gateway/cache.rs:93-94`），
   新观测以子对象挂在同一响应里（见 ⑩ 的命名裁决）。
4. **宣称与代码对齐**：`domain/capabilities.rs:176/:218` 两条失实宣称，在 #27 兑现（接上重排/升格闭环）之前必须降级为
   `Partial` 并写清边界——这是 P6 的第一批落点。

---

## ③ 存储契约

### 3.1 库与表布局（含「单库」边界的诚实说明）

`ADR 候选 1`：**单库的含义界定为「记忆域内单库同事务」，不是「全产品单文件」**。
现状是 WAL + busy_timeout 三库共用（`core/src/memory/mod.rs:64-69`），监管台账另有 `harness.db`
（`harness/ledger.rs:724-765`，append-only 由 trigger 保证）。裁决：

| 库 | 内容 | 事务边界 | 理由 |
|---|---|---|---|
| `memory.db`（新） | `memory` / `memory_link` / `memory_fts`(jieba) / `memory_trig`(trigram) / `vec_memory`(vec0) / `embedding_registry` / `memory_version` / `memory_ledger` | 记忆行 + FTS + 向量 + 版本 **同一事务**（调研A R1、调研B §2.5 同库 ACID） | 双写一致性是本册唯一无法用「事后补偿」修的问题 |
| `harness.db`（改） | `harness_runs` 增列 + `run_activity` 新表（见 ⑧） | 与记忆域**不同事务**，靠 `run_id` 逻辑外键 | 沿用现成 append-only trigger 与 verdict 口径，不迁移既有台账 |
| 旧记忆库（保留读） | `marguerite_ltm_gw.db` / `marguerite_experience.db` / `memory_tiered.sqlite` / `short_term.db` / `cross_project_facts.jsonl` | 只读/双写观察期 | 一次性合并会让 `memory.layers.status` 四路搜索与既有 RPC 同时失真 |

### 3.2 `memory` 表（目标主表）

```sql
CREATE TABLE IF NOT EXISTS memory (
  id              INTEGER PRIMARY KEY AUTOINCREMENT,
  kind            TEXT NOT NULL CHECK (kind IN
                    ('session','fact','profile','reflection','lesson')),
  text            TEXT NOT NULL,                -- 原文逐字保留（调研A R3「宁存原文不乱提炼」）
  context_note    TEXT NOT NULL DEFAULT '',     -- A-MEM 式上下文摘要（可空，sleep-time 回填）
  keywords        TEXT NOT NULL DEFAULT '',     -- jieba tfidf 关键词，空格拼接（供 FTS 加权与展示）
  importance      REAL NOT NULL DEFAULT 0.0,    -- 归一 [0,1]；写入时为规则分
  importance_src  TEXT NOT NULL DEFAULT 'rule', -- rule | llm | rule+llm | user
  created_at      INTEGER NOT NULL,             -- 入库时间（epoch ms，与 tiered_memory 同单位）
  last_accessed_at INTEGER NOT NULL DEFAULT 0,  -- 0 = 从未被召回命中
  access_count    INTEGER NOT NULL DEFAULT 0,
  strength        REAL NOT NULL DEFAULT 1.0,    -- 遗忘曲线 S（见 ⑥）
  valid_at        INTEGER,                      -- 双时态：现实生效时间（NULL = 未知）
  invalid_at      INTEGER,                      -- 双时态：现实失效时间（NULL = 仍有效）
  superseded_by   INTEGER REFERENCES memory(id),-- 取代者（失效不删除，调研A 机制 6）
  source_ids      TEXT NOT NULL DEFAULT '[]',   -- JSON 证据指针（见 3.4）
  tier            TEXT NOT NULL DEFAULT 'durable' CHECK (tier IN
                    ('transient','session','durable','permanent')),
  agent_id        TEXT,                         -- 归属（沿用 long_term.rs:211-218 只增列范式）
  session_key     TEXT NOT NULL DEFAULT '',
  dedup_key       TEXT NOT NULL DEFAULT '',     -- 同 key 取代判定（复用 tiered_memory 语义）
  provenance      TEXT NOT NULL DEFAULT '',     -- rule-only | model:<route> | user | imported:<file>
  meta            TEXT NOT NULL DEFAULT '{}',   -- 降级标注、score_source、rerank 等只读观测
  legacy_table    TEXT,                         -- 影子导入回链（迁移与回滚用）
  legacy_id       TEXT,
  deleted_at      INTEGER                       -- 仅「用户显式忘掉」或清理闸门落盘时写
);
CREATE INDEX IF NOT EXISTS idx_mem_kind_active ON memory(kind, invalid_at, superseded_by);
CREATE INDEX IF NOT EXISTS idx_mem_access      ON memory(last_accessed_at);
CREATE INDEX IF NOT EXISTS idx_mem_dedup       ON memory(dedup_key) WHERE superseded_by IS NULL;
```

**列语义规则（写进契约，实现不得各自解释）**

| 列 | 规则 | 依据 |
|---|---|---|
| `kind` | 五值封闭。`session`=会话片段/滚动摘要；`fact`=可被更新的事实；`profile`=画像与偏好；`reflection`=高阶归纳；`lesson`=经验教训。现有 `pitfall/decision/pattern` 三类经验**映射进 `lesson`**（子类型存 `meta.expert_kind`），避免第二次分裂 kind 轴 | 调研A R1 + `experience.rs:113-121` 现状 |
| `importance` | **规则分为主**（零成本零漂移）：命中「记住/以后/我讨厌」+0.20、含金额/日期/承诺/人名 +0.15、用户显式纠正 +0.25（封顶 1.0）；闲聊 0.1 以下直接不写。LLM 精化只走 sleep-time 批处理写 `importance_refined`（进 `meta`）并置 `importance_src`；打分失败静默回退规则分并记 `score_source=rule` | 调研A 机制 7、R3/R4；现状 `promote.rs:39-47` 的 0.70/0.25 阈值与 +0.20 显式加分可直接复用 |
| `last_accessed_at` / `access_count` | 召回命中即更新（`+1`、置 now）。**允许进 rank**——现状相反：`tiered.rs:811-830` 有测试钉死「access_count 不得泄漏进 rank」。本册裁决：新表的频率项**参与排序但参与上限封顶**（见 ⑥ 三因子），并同步改写该测试语义 | 调研A 机制 4/R2 vs `memory/tiered.rs:811-830`【证据】 |
| `strength` | 遗忘曲线 S；命中 `S += 1`（饱和上限 32，防半衰期无界），失效行冻结不再增长（见 ⑥.4 ADR 候选 3） | 调研A 机制 4 + §3-5「无来源给出方案」→ 自定义 |
| `valid_at` / `invalid_at` / `superseded_by` | 双时态三列是本次性价比最高的单项借鉴。**删除一律改失效标记**；回答「现在住哪」用 `invalid_at IS NULL`，回答「以前住哪」用 `valid_at` 区间查询；边界：该约定目前只是本册建议加 `memory/temporal.rs` 雏形，未接线前生产路径不生效，也不覆盖 tool_ledger / audit 等旁路存储 | 调研A 机制 6/R1；雏形已在本仓 `memory/temporal.rs:68-87`（未接线） |
| `source_ids` | JSON 数组，元素是**指针不是副本**：`{"t":"ledger","id":"tool_ledger:<idem_key>"}` / `{"t":"session","session":..,"turn":..}` / `{"t":"harness","run_id":..,"seq":..}` / `{"t":"kb","doc_id":..}` / `{"t":"file","path":..,"mtime_ms":..}` | 用户硬要求「状态真实证据」+ 调研C §5.2 Claude「引用回链原对话」[C-30] |
| `tier` | **寿命策略轴**，与「九层注入开关轴」正交：`transient`(sensory 类，只进不清理候选之外)、`session`(半衰期 7d)、`durable`(90d)、`permanent`(profile/reflection/lesson，不衰减不参与清理)。映射：`layers.rs:44-54` 决定「这层进不进上下文」，`tier` 决定「这条记忆怎么老」 | 调研A R2；现状 `promote.rs:133-155` 的 L1/L2/L3 降级层可直接映射为前三档 |

### 3.3 `memory_link` 表 + 配套索引表

```sql
CREATE TABLE IF NOT EXISTS memory_link (
  src        INTEGER NOT NULL REFERENCES memory(id),
  dst        INTEGER NOT NULL REFERENCES memory(id),
  kind       TEXT NOT NULL CHECK (kind IN
               ('supersedes','supports','contradicts','derives','refers','co_occurred')),
  weight     REAL NOT NULL DEFAULT 1.0,
  created_at INTEGER NOT NULL,
  evidence   TEXT NOT NULL DEFAULT '',   -- 建链依据（同 dedup_key / 同 run / 共现计数）
  PRIMARY KEY (src, dst, kind)
);
CREATE INDEX IF NOT EXISTS idx_link_dst ON memory_link(dst, kind);
```

- 检索=向量找种子 → 沿链扩展一跳（调研A 机制 5）；`co_occurred` 由 synapse 共现图**投影**生成
  （`memory/synapse.rs:121-159` Hebbian +1 饱和 8），不新造第二套关联存储。
- 建链放在 sleep-time 批任务，**不进同步写路径**（调研A 机制 5 的「演化降级为批任务」裁决）。
- FTS/向量三张配套表（DDL 见 ④）与 `memory` 同库；`memory_version` 版本表定义见 ⑦.4。

### 3.4 迁移与回滚方案（兼容 HEAD schema）

**兼容前提【证据】**：现网 schema 是「TEXT 存向量 + 幂等加列」形态——
`long_term_memory(content, meta, vector TEXT, timestamp)` + `memory_meta(key,value)`（`memory/long_term.rs:197-208`）、
`tiered_memory(..., access_count, last_access, superseded_by, conflict_winner, conflict_reason,
UNIQUE(dedup_key) WHERE superseded_by IS NULL)`（`memory/tiered_store.rs:41-58`）、
`experience_ledger(..., confidence, status, session_key, deleted_at, repeat_count, last_seen_at)`（`memory/experience.rs:200-233`）。
加列一律走 `crate::bot::migration::ensure_column` 幂等范式（`long_term.rs:211-218`）。

**六步迁移（#27 执行，本册只定契约）**

| 步 | 动作 | 可逆性 | 断言（进 #27 验收） |
|---|---|---|---|
| M0 预检 | 只读统计各旧库行数/schema 指纹；WAL 可正常打开 | 无写操作 | 任一行数读取失败 → 整个迁移**拒绝启动**，不留半成品 |
| M1 建新库 | `memory.db` 幂等建表（`CREATE TABLE IF NOT EXISTS`），并写入 `meta.schema_version` | 删文件即回退 | 新库存在不影响任何旧路径 |
| M2 影子导入 | 旧表 → `memory`（保留 `legacy_table/legacy_id` 回链）；`superseded_by`/`deleted_at` 原样搬运；JSON 文件类（`recall.rs:237-243` 的 user/feedback/auto 三文件、`writeback.rs:17-22` 的 `cross_project_facts.jsonl`）逐行导入并把文件路径写进 `source_ids` | 幂等重跑（按 `legacy_table+legacy_id` 去重） | 导入条数 == 旧表活跃条数 + 明确差集清单（差集必须逐条给理由） |
| M3 索引重建 | jieba FTS5 回填 + 向量批嵌入 + `memory_link` 初建；**分词口径换代必须用 Rust 侧重算 `search_text`**，`'rebuild'` 只抄列造不出分词结果（现成教训：`memory/short_term.rs:671-673` 注释） | 可重跑 | FTS 命中回归：对 ≥20 条中文样例查询，新旧命中集合差值可解释 |
| M4 灰度切读 | env `MARGUERITE_FEATURE_MEMORY_V2`（默认 false）+ `hash(session)%100` 稳定分桶，沿用 `gateway/prompt_experiment.rs:1-12,80-112` 的分桶与安全阀范式；安全阀=新路径超时/异常当场回退旧路径 | 关 flag 即回退 | 回退原因落 `memory_ledger`，不得静默 |
| M5 观察期与停写 | 双写期（写新必写旧）≥2 周或 ≥N 次会话（N 由 #27 依实际流量定，不写死）；对账通过后旧表转只读，文件保留 30 天 | 只读可恢复 | 双写不一致计数必须为 0，或逐条归类为「预期语义差」 |

**回滚剧本**：M4 前回滚 = 关 flag（零影响）；M4 后回滚 = 关 flag + 从 `legacy_*` 回链重建旧表增量
（旧表在停写前从未被 DROP，**本册禁止任何 DROP/重建旧表的操作**——与仓库铁律 3「工作区不可逆操作禁用」同一伦理）。

**失败处理契约**：任何一步失败 → 写 `%LOCALAPPDATA%/Marguerite/memory/migration_failed.json`（原因、步序、时间、
行数快照），并保持 M3 前状态；**绝不静默丢数据**（对齐 `kb/store.rs:299`「读不出的文件保持旧索引不静默丢」）。

`ADR 候选 2`：**旧表退役节奏**。本册建议 `long_term` 先并入（同为 SQLite、字段可直映），
`tiered_memory` 的 cluster/flyhash 结构**不并入**（保留为联想/聚类副索引，`tiered.rs:13,27-28` 已证明 flyhash 主路净贡献为负），
`recall` 三 JSON 文件并入 `memory(kind='profile')` 后文件保留只读一个版本周期。需用户确认。

---

## ④ 检索契约

### 4.1 一句话栈

**SQLite 单库：jieba 分词的 FTS5(bm25) + sqlite-vec vec0(bge-small-zh-v1.5, 512 维, cosine) 双路各取 top-50
→ RRF(k=60) 融合 → 三因子（新近/重要/频率）加权 boost → 可选 bge-reranker-base 重排 top-10~20 → 注入 3–8 条**
（调研A R2 + 调研B §6.1 合成；`RRF_K=60` 本仓已是常量 `kb/fusion.rs:24`，非新增魔数）。

```sql
-- 词法主路（jieba 分词后空格拼接；原句另存 memory.text 供逐字取证）
CREATE VIRTUAL TABLE IF NOT EXISTS memory_fts USING fts5(
  memory_id UNINDEXED, kind UNINDEXED, seg_text, tokenize = 'unicode61');
-- 兜底辅路（trigram：2 字以下查询与专名漏检的保险丝，调研B §4.2 路线 B）
CREATE VIRTUAL TABLE IF NOT EXISTS memory_trig USING fts5(
  memory_id UNINDEXED, text, tokenize = 'trigram');
-- 向量路（vec0 虚拟表；维度写死在建表语句 → 换模型 = 新表，见 4.4）
CREATE VIRTUAL TABLE IF NOT EXISTS vec_memory USING vec0(
  memory_id INTEGER PRIMARY KEY,
  embedding float[512] distance_metric=cosine,
  +kind TEXT, +tier TEXT,              -- auxiliary 列（展示用，不进 WHERE）
  partition key = kind                  -- 每分区需 100+ 向量，否则 oversharding 反慢
);
```

**写入顺序（同一事务）**：`memory` 行 → `memory_fts`/`memory_trig` 同步 → `vec_memory`（嵌入不可用时留空，
**不阻塞写路径**）。外部内容虚表不会自动同步，必须显式维护（现成教训：`memory/short_term.rs:665-668,2407-2409`
「旧库是靠那一句把 id 写进索引的」→ 本表用 `memory_id UNINDEXED` 明确杜绝「索引了 id」的历史缺陷）。

### 4.2 融合与加权（公式即契约）

```
RRF(d)      = Σ_{r ∈ {fts, vec}} 1 / (60 + rank_r(d))        -- rank 从 1 起；未进该路不贡献
score(d)    = w_r·norm(RRF(d)) + w_n·recency(d) + w_i·importance(d) + w_f·frequency(d)
             （四项各自 min-max 归一到 [0,1]——GA 原文要求，否则 importance 碾压，调研A 机制 1a）
```

| kind | (w_r, w_n, w_i) 起点 | 频率项 | 依据 |
|---|---|---|---|
| session | (0.30, 0.40, 0.30) | `w_f ≤ 0.10` 且只调序 | 调研A R2 |
| fact / profile | (0.40, 0.10, 0.50) | 同上 | 「事实不因旧而消失」多源一致结论 |
| reflection / lesson | 同 fact，另加置信项（⑦.3 升降权） | 同上 | 调研A 机制 9 |

- 起点值**必须**经自建中文标注集回归后才允许调整（P5）；现状 `tiered.rs:7-13` 已有一次「三系数从未被测量、
  是魔数」的推翻记录，本册不得重犯——所有权重进 `memory.db` 的 `retrieval_weights` 配置表并带 `source` 与 `updated_at`。
  `ADR 候选 4`：权重配置面是否走 `config.patch`（对齐侧车 `weights.json` 的 dev/test 分离纪律，
  `pyengine/.../content_index.py:20,44,936-940,1215`）还是只读常量表。建议：**#27 先落只读常量表 + RPC 可观测，
  可写配置面等标注集就绪后开**（现状 Rust core 零 weight 字段，`persistence/config.rs` 实测 0 命中）。
- 语义盲区保留诚实标注：`LOCAL_HASH_IS_SEMANTIC=false`（`memory/scoring.rs:80`）——**默认后端不是语义**，
  真实语义只在 `real-embed` 生效时成立，检索响应必须回报实际用的后端名（现成范式：`kb/gateway.rs:493-498` 的 `engine` 字段）。

### 4.3 无嵌入时的诚实降级（三级，绝不静默）

| 档 | 触发条件 | 行为 | 元数据 |
|---|---|---|---|
| L-full | 模型在位且 vec0 正常、`model_id` 与库内一致 | 双路 + RRF（+ 可选 rerank） | `retrieval_mode=hybrid` |
| L-fts | 无嵌入模型 / 权重下载失败 / vec0 加载失败 / 向量 stale（换模型重建期） | 纯 jieba FTS5 + trigram 兜底 | `retrieval_mode=fts-only, reason=<model-missing\|vec-init-failed\|vector-stale>` |
| L-like | FTS5 也异常（虚表损坏/分词口径不一致） | 原文 `LIKE` 扫描（10 万条可接受） | `retrieval_mode=like-scan, reason=fts-unavailable` |

- 降级原因必须同时出现在：RPC 响应、`memory.inject.last` 快照、UI「当前为降级模式」徽标（调研B §6.3；
  面板纪律同 `gateway/cache.rs:93-100` 的 `*_nosample`）。
- rerank 超时/失败 → 静默回退 RRF 序并标 `rerank=off`，**绝不阻塞主检索**；默认关闭，只有在中文标注集
  held-out 上赢过「调好的 RRF」才允许默认开（调研B §1.4，5 数据集仅 2 个过验证）。
- 离线捆绑：`huggingface.co` 本机直连被阻断（调研B 实测），故安装包内置 bge-small-zh int8 ONNX（几十 MB 级）
  或支持本地模型目录/镜像端点配置；**首次启动不得依赖网络**（调研B §6.3 末）。

### 4.4 版本戳记与重建（修「drifts=117 无人重建」）

```sql
CREATE TABLE IF NOT EXISTS embedding_registry (
  model_id TEXT PRIMARY KEY, dim INTEGER NOT NULL, version TEXT NOT NULL,
  runtime TEXT NOT NULL,          -- ort-cpu-int8 | ort-cuda-fp16 | hash256
  quant TEXT NOT NULL, prefix_instruction TEXT NOT NULL,  -- 前缀/指令也是版本的一部分
  created_at INTEGER NOT NULL, active INTEGER NOT NULL DEFAULT 0
);
```

- 每条向量行带 `model_id`；查询前校验「当前 active 模型 == 库内 model_id」，不匹配 → 该库只走 FTS5 并标
  `vector=stale`（调研B §3.4）。现成同族实现已在 `memory/long_term.rs:37-48,233-258`（口径戳记 + 失配就地重建 +
  「每后端至多自动重建一次」的进程级有界），本册把它**升级为全库通用**并补齐 `experience`/`kb` 缺口
  （现状 `experience.rs:661` 只按维度跳过、无戳记；`kb/gateway.rs:491-492` 每次全量重嵌入、向量不落库）。
- 换模型流程：建新 `vec_memory_v2` → sleep-time 后台分批重嵌入（限速防抢 CPU/GPU）→ 双写期新写进两表 →
  追平后原子切 `active` 指针 → 旧表延迟清理。**FTS5 全程可用，重建期自动 L-fts**（调研B §3.4）。
- **KB 重建接线（本册明确要求，非可选）**：
  1. 启动自检写完 `rebuild_required.json` 后（现状只标不建：`kb/gateway.rs:140-141,142-221`），
     在同一后台任务里按标记调用 `KbSource::apply_changes`（`kb/store.rs:300-350`）——**给零生产调用方的
     `apply_changes` 接上第一个生产调用点**（现状 callers 仅测试：`kb/gateway.rs:1196,1221`、`integrity.rs:215`）；
  2. 新增 RPC `kb.rebuild { scope: stale_only|all, dry_run }`（追加面见 ⑩），返回逐文档
     `rebuilt/removed/unchanged/failed` 与耗时，可中断可续跑（断点=已处理 doc_id 集合）；
  3. 面板上把 drift 计数从「日志里的 warn」升为可见徽标 + 一键重建（交互范式借现成的
     `ContentSearchPanel.vue:184-200,334-347`（`/api/search/reindex` 带 docs/lastBuild.elapsedMs）与
     `WorkspaceEditorView.vue:653-657`（`code.reuse.rebuild`），见 `audit-ui.md` §3 反例注）。
  4. 验收硬条件：本机当前状态 checked=245 / needsRebuild=94 / missing=23 / last_ingest_at=2026-11-08（【证据】
     `rebuild_required.json`、`kb/store.json` 只读解析）→ 施工后必须出现「标记被消费」的可核对记录。

### 4.5 记忆场景的索引侧功夫（比换引擎更划算的部分）

- **细粒度切分**：记忆写入按「一条一事实」切，`context_note` 承载 A-MEM 式摘要；KB 块保持 400 字符/80 重叠
  现状但改为可配置（`kb/store.rs:242` 硬编码【证据】）。依据：LongMemEval 被证有效三板斧之一 = 会话分解到细粒度 value
  （调研A 机制 10、调研B §5.2-5）。
- **事实增强 key**：把 `keywords`/`entity`（人名/项目名/金额/日期）写进 FTS 列，让「用户记得原词」类查询走词法路——
  这正是 DBPedia-entity 类「纯 dense 反而胜融合」的中文实例（调研B §1.3-1/§4.3）。
- **时间感知查询扩展**：查询含「上次/之前/现在/上个月」时，展开为时间窗过滤 + `valid_at` 区间条件，
  并把时间戳与置信度随注入条目一起给模型（可拒答依据）。依据：knowledge-update 检索 62.8% vs 全上下文 71.8%
  的短板在时间/更新维度，不靠检索引擎升级解决（调研B §5.2-5、调研A 机制 10）。
- **注入格式**：top-k **3–8 条**，每条前缀 `[YYYY-MM-DD · kind · 置信]`（调研A R2；LoCoMo「检索到≠用得好」的直接对策）。
- **不做**：KG+PPR、多向量 ColBERT 存储、云嵌入、ANN（调研B §5.3 防过度工程清单）。

---

## ⑤ 组装与缓存契约

### 5.1 预算组装契约（pin / 任务类型 recipe / 构成可观测）

**a. pin 的两层语义要分开，别再混（现状只有一层）**

| 层 | 现状 | 本册契约 |
|---|---|---|
| 前缀 pin | `PrefixPin`：不可变前缀文本 + SHA-256，无 `&mut` 入口；压缩前后各取 SHA 对比，无 pin 时诚实返回 null（`context/prefix_guard.rs:27-85`） | 保持，并把「压缩必然带来一次缓存重建」计入压缩收益投影（现状 `session.rs:1057-1077` 的 compaction_evidence 已标「离线投影」，补一项 `cache_repay_tokens`） |
| 条目 pin | **没有**：`ContextEntry{role,text,tokens,at_ms}` 无 pin 字段（`context/session.rs:71-76`）；切片级只有 `SlicePriority::Required` 不可被挤掉（`model/prompt_contract.rs:185-209`）；UI 侧 pin 只存在于助手偏好（`AssistantPanel.vue:17-21`）与 Agent 记忆只读徽标（`AgentMemoryPanel.vue:322`） | 新增 `memory.pinned`（`meta.pin=true`）+ 切片级 `Required` 复用；Required 超预算仍走安全阀回退 legacy 而非静默丢记忆（现成不变量 `prompt_contract.rs:301-302`、`chat.rs:4787-4795`）。**消息级 pin 不在本册范围**（属 #28 UI 需求确认项） |

**b. 按任务类型的组装配方（recipe）**

配方键复用现成分类器 `TaskKind::classify`（Code/Reasoning/Tool/Long/Chat，`model/thinking.rs:143-273`，
`chat.rs:4392-4396` 真实读取）——**现状它只驱动思考档位，不驱动组装**（【证据】+【推断】见 audit 域④）。
本册定义为一张可观测配方表（`context_recipe`，#27 落 core）：

| 字段 | 含义 | 起点 |
|---|---|---|
| `slices` | 允许进上下文的切片集合（memory/project_docs/dispatch/persona/code_map/cross_project/experience） | 沿用 `prompt_contract.rs:162-372` 白名单，不新造切片名 |
| `budget_share` | 各切片预算占比（与 `BudgetLedger{system,tools,history,retrieval,output_reserve}` 对账，`context/budget_ledger.rs:11-107`） | retrieval 12–20%（现状 `retrieval_intent.rs:327-416` 的 char_budget 900–1600 是同一意图的实现，默认关 env `MARGUERITE_FEATURE_MEMORY_INTENT_POLICY`） |
| `top_k` / `tier_filter` | 记忆注入条数与寿命档 | 3–8 条（调研A R2）；Chat 只取 durable/permanent |
| `tail_only` | 恒为 true | P8：动态内容只进尾部 |

**c. 组装构成可观测：`context.inspect`（新 RPC，见 ⑩）**

数据源三块现成件拼起来，不新造台账：`AssemblyReport`（各段 token 占比 `SectionUsage.share_ratio`、
逐切片准入 `SliceAdmission`+9 种 `AdmissionReason`、谁挤掉谁 `EvictionRecord`、`PrefixOperation`、
`BudgetReport.cacheable_prefix_tokens`，`prompt_contract.rs:273-405`）+ `context.status`
（`session.rs:2261-2326`）+ `memory.inject.last`（进程级单槽快照，`chat.rs:2531`，写入 `:2799-2828`）。
**必须补的缺口**：① legacy 路径（默认生效路径）不落 AssemblyRecord，`prompt.contract.report` 只覆盖灰度五段契约
（【证据】`gateway/prompt_experiment.rs:1-12` + audit-gateway-rpc §1.4/§1.7-6）→ 本册要求 `context.inspect`
在 legacy 路径下也能给出「本轮实际进上下文的切片清单 + token + 挤掉原因」，**拿不到就返回 `unavailable` 并注明原因**，
不得回空数组冒充「什么都没注入」；② 召回历史批次台账（`memory.candidate::recent_entries`，`chat.rs:2824-2825`）
需可查（现在无 RPC）；③ 引用回链：每条注入条目带 `source_ids` 指针，UI 可跳原会话/台账（调研C §5.2 Claude 形态 [C-30]）。

### 5.2 前缀稳定化契约（P8 的可执行版）

| 规则 | 判定/动作 | 依据 |
|---|---|---|
| 冻结前缀必须 ≥ 门槛 | 现状静态四段仅 **122 token**（`chat.rs:4168-4170` 自述），低于所有 provider 门槛（512/1024/2048/4096，按模型分档 [C-4][C-5]）→ 恒 0 命中是**结构问题**。动作：把 `tools` 声明与静态四段**一起**冻结计入累计长度（工具定义计入累计门槛 [C-1]），目标 ≥ 模型门槛并在 `context.inspect` 里显示 `cacheable_prefix_tokens / 门槛` 的比值 | 调研C §1.4/§6 轴 1 |
| 能力表驱动，禁模型名硬编码 | 新增 `cache_capability_table(model_id, min_cache_tokens, ttl_options[], marker_shape, write_multiplier, read_multiplier, source, dated)`；资格判定查表。**表必须带日期版本**——provider 语义会漂移（Anthropic 曾把默认 TTL 1h 缩到 5min） | CacheLint 37/120 缺陷是模型名门控 [C-6]；调研C §1.4 |
| 动态记忆只进尾部 | 维持 M2 五段契约「静态四段=前缀、动态切片只进尾部」，并把 `MARGUERITE_FEATURE_PROMPT_CONTRACT` 从灰度转默认（分桶+安全阀保留）；legacy 路径的 volatile System（记忆召回/经验/路由片段留原位）迁移掉 | 调研C §1.3 黄金律 [C-1][C-2][C-5]、§6 轴 1-2 |
| 序列化规范化 | 键排序、工具顺序固定、无界取值（trace_id/时间戳/UUID）绝不进前缀；「只改空白符」也按缓存失效事件评估（BPE 词边界重排） | 调研C §1.3 [C-6]（goose#2434、openclaw#64198 类缺陷） |
| 压缩生命周期守卫 | 不跨轮改写已缓存前缀；确需改写（历史图片裁剪类）则预期一次重建并把重建成本计入压缩收益投影 | openclaw#58038 缺陷类 [C-6]；调研C §1.4 |
| 会话连续性 | 中途不切模型/不换 key；确需切换 → 面板标 MODEL/KEY SWITCH（key 用 sha256 前 12 位指纹，不落原文） | 调研C §6 轴 1-6、§3.3 |
| TTL 选档 | persona/系统段按会话节奏：请求间隔 <5min 用 5min（命中免费续期）；5min–1h 用 1h（小时内 ≥2 次重写即回本）；长 TTL 断点必须排在短 TTL 之前 | 调研C [C-1][C-3]、§1.4 |
| 一次性调用关缓存 | 蒸馏/打分类单发调用走 explicit 无断点（GPT-5.6+ 会白付 1.25× 写费），或走写免费的旧模型档 | 调研C [C-5][C-2] |

### 5.3 命中率对账契约（残差 0）

主指标**保持** token 加权 coverage = Σ缓存读 token / Σ归一总输入 token（`cache/mod.rs:556-819` 现状已是此口径，
与 vLLM 官方 `prefix_cache_hits/queries` 同构 [C-9]）。**升级项**：

```
恒等式： Σinput = Σcached + ΣnewContent + ΣcompRepay + ΣttlRepay        （残差必须 = 0）
净节省  = Σcached × (1 − read_multiplier) − Σcreation × (write_multiplier − 1)
```

| 契约项 | 要求 | 依据 |
|---|---|---|
| miss 三分类归因 | 本轮合法新增 / 压缩折叠导致的前缀分叉重付 / TTL 过期或客户端改写。复用现成 `stable_prefix_drift_by_scope`（`agent.stable_half`、`compress.tool_results`，`cache/mod.rs:625-664,724-734`）与 `prefix_operations` 记录 | 调研C §3.3、[C-7] |
| 残差 = 0 断言 | 进契约测试：`cache.status` 响应的 `reconcile.residual == 0`，非 0 时 UI 显示「对账不平」而不是隐藏 | 调研C §3.3-2；与 `gateway/cache.rs:393-471` 既有「hits+misses==lookups」同类 |
| 归一防错 | Anthropic/Bedrock 分母漏加 read+creation → 虚高；OpenAI/DeepSeek 重复加 cached → 翻倍。现状 `normalize_cache_read` 已处理（`llm.rs:3391-3400,3461-3468`）；新增字段必须走同一归一函数，禁止第二处求和 | CacheLint 23/120 是读侧错计 [C-6]；调研C §3.1 |
| 资格门槛随模型 | 合格请求命中率的分母来自能力表，不写死 1024 | 调研C §3.1-4、[C-4] |
| 健康三档 + 只列异常行 | 起点 90/70 三档、异常行（命中<85% 或 miss≥5000）**以本机流量分布自标定**后固化 | 调研C [C-7]（经验值非权威） |
| 诚实标注 | 无流量 ≠ 0%（现状 `*_nosample`，`gateway/cache.rs:93-100`）；被取消的流拿不到 usage → 标「无用量」；网关重启后命中骤降 = **塌缩（预期行为）**，面板解释而非让用户当 bug 查 | 调研C §3.1-6 [C-5][C-7] |
| 欺骗性指标降级 | `read/(read+creation)` 在 DeepSeek 上恒 100%，已降级为诊断字段（现状 `cache/mod.rs` 口径注释）→ 不得回到主指标位；DeepSeek 缓存是 best-effort，「结构相同」≠「必命中」；边界：恒 100% 仅指本次 DeepSeek 实测 run 的该口径读数，不覆盖其它 provider、其它 run 与真实未命中场景 | 调研C §3.1-5 [C-17] |
| 令牌红线 | 任何 key/base_url 归因只出 sha256 指纹；**`IPQD` 开头的网关令牌绝不读取、输出、入日志** | 本任务硬红线 + 调研C §3.3-6 |

### 5.4 观测面命名裁决（避免同义重复）

`audit-gateway-rpc.md` §3.4 已列出两个命名冲突：`cache.stats` 与现有 `cache.status` 同义重叠、
`context.inspect` 与 `context.status`+`prompt.contract.report` 部分重叠。本册裁决（`ADR 候选 5`）：

1. **不新增 `cache.stats`**：残差对账、健康档、异常行、净节省、能力表全部作为 **`cache.status` 的新增子对象**
   （`reconcile` / `health` / `anomalies[]` / `net_saving` / `capability`），遵循「只增字段不改既有语义」先例
   （`gateway/cache.rs:93-94`）。理由：多一条永久声明 + 前端双数据源是纯负债（现状 `useCacheMetrics.ts` 已在兼容
   新旧两套字段拼写，`audit-core-context-cache.md` webui 小节）。
2. **新增 `context.inspect`**：语义 = 「本轮组装明细」，与 `context.status`（占用/档位）、
   `prompt.contract.report`（五段契约灰度台账）三者职责不重叠；`prompt.contract.report` 保留为调试口。
3. 若 #28 UI 需要独立的轮询端点，再决定是否补 `cache.stats` 薄别名——**默认不做**，列进 ⑫ 待确认。

---

## ⑥ 生命周期契约

### 6.1 写入契约（extract → 保守 update，DELETE 改失效标记）

**门控（L0，零模型成本，默认生效）**：命中以下任一才写——显式「记住/以后/我讨厌」指令、金额、日期、承诺、
人名/项目名、用户纠正句式；其余闲聊直接跳过。理由：MemDelta 的「逐字 RAG $0.01 / 0 次 LLM 调用 / 47.2%」
已经证明朴素基线极强，**宁存原文不乱提炼**（调研A R3、调研B §5.1 表）。
现状可直接复用：写回闸门 `memory/writeback.rs:273`→`promote::decide`（Promote≥0.70 / Keep≥0.25 / Drop，
`promote.rs:39-47`，显式「记住」+0.20）。

**必须解耦的默认关链条【证据】**：`memory/inject.rs:182-231 remember()` 只在 `tiered_on` 时被调
（`gateway/chat.rs:2603-2610`）且受 `auto_capture_enabled` 二重门控 → **默认配置下自动写回链路整体休眠**。
本册契约：自动写入通道与「注入层开关」解耦（tiered 继续默认关，但 `memory` 表的自动写入门默认开），
显式工具 `memory_save`（`tools/builtin/memory_tools.rs:37`）不受 auto_capture 门控的现状保持不变。

**抽取→更新（L1，有路由模型时）**：一次 extract（候选事实）+ 一次 update 裁决（检索 top-k≈10 相似旧记忆），
**每轮 LLM 调用预算 ≤2 次**，超限排队进 sleep-time（调研A R3）。裁决动作：

| 动作 | 语义 | 与现状差异 |
|---|---|---|
| ADD | 新行，`valid_at` 取事件时间（未知则 = created_at 并标 `meta.time_inferred=true`） | — |
| UPDATE | 保守：只在同 `dedup_key` 或同主语+同谓语时改 `text`/`keywords`，旧值进 `memory_version` | 现状同 key 只更新时间戳（`long_term.rs:288-320`） |
| SUPERSEDE | 新行 + 旧行 `invalid_at/superseded_by`；**替代 Mem0 的 DELETE** | 调研A 机制 3 的审计结论：关掉 UPDATE+DELETE 后 LoCoMo 反而 67.36→69.42 |
| NOOP / DUPLICATE | 不新增，只 `repeat_count+=1`/`access_count+=1`（现成幂等签名范式 `experience.rs:370-400`） | — |
| ~~DELETE~~ | **禁用**。物理删除只有两条通道：用户显式忘掉、清理闸门 tombstone（6.4） | 与仓库「不静默丢数据」纪律一致（`kb/store.rs:299`） |

**降级（L2，无模型/超时/配额耗尽）**：逐字追加 + FTS 索引，`provenance='rule-only'`，UI 可见「当前为降级模式」
（调研A R3）。**绝不因抽取失败丢原文**——与 `brief` 的 `brief_llm_unavailable` 不伪造半条记录同纪律
（`audit-core-memory.md` 域⑨ 9.3）。

### 6.2 召回契约（三因子 + 无副作用读路径）

排序公式见 ④.2。本册补两条**写侧契约**，直接吸取被实测推翻的教训：

1. **读路径不得有同步写副作用**。现状 `tiered.rs:7-13` 自述旧实现失败根因之一即「读路径 touch 写副作用污染稳定性」，
   且 `tiered.rs:811-830` 用测试钉死 access_count 不进 rank。裁决：`access_count/last_accessed_at/strength` 的更新
   改为**回合结束后异步批量 flush**（进程内聚合，落库幂等），新测试改为钉「同一查询序列 → 同一排序（touch 前）」
   与「touch 后排序单调性可控」，而不是钉死频率永不参与排序。`ADR 候选 6`。
2. **召回必须留痕**。每轮召回批次进 `memory_ledger`（新表，见 ⑦.4），并把批次 id 随注入条目写进上下文
   → 支撑 `context.inspect` 的回链与「这轮记忆到底进没进上下文」的可核对回答（现状只有进程级单槽快照
   `memory.inject.last`，历史批次无 RPC，`audit-gateway-rpc.md` §1.7-1）。

### 6.3 遗忘曲线（R = exp(−t/S)，频率加权）

```
R(d) = exp( −Δt / S_eff )
S_eff   = base_halflife(kind) × (1 + 0.5 · ln(1 + access_count)) / ln 2   -- 半衰期口径换算，命中即「越用越牢」
命中召回： access_count += 1，Δt 归零（last_accessed_at = now），S += 1（饱和上限 32）
```

| kind / tier | base_halflife | 说明 |
|---|---|---|
| session | **7 天** | 衰减只影响排序与清理候选 |
| fact | **90 天** | **时间衰减永不删除有效事实**（调研A R2 原文强调） |
| profile / reflection / lesson | **不衰减**（tier=permanent） | 画像与教训是「高持久度记忆」，变更走台账（调研A 机制 8） |

- 数值出处是**工程师经验值而非同行评议标定**（常见 7d/30d；GA 的 0.995/h 是**游戏小时**，照搬即类别错误），
  本文按桌面会话节奏取起点并登记为「无可靠参考」（调研A §3-2、§4 R2）。
- 图边衰减与条目衰减是两条独立通道，不合并：synapse 边每完整 6h ×0.9、<0.05 剪枝（`memory/synapse.rs:282-300`，
  已生产接线，由 `cross_project.rs:639` 驱动）；条目侧要接的是 `promote::sweep`
  （现状唯一调用在测试 `promote.rs:431`）→ 本册要求接**每日一次 idle 扫描**（进 ⑦.2 触发器同一调度器）。

### 6.4 冲突裁决（双时态）与「过期清理 × 知识更新」交互语义

**冲突裁决**：接线现成台账 `memory/temporal.rs`——Fact 带 `valid_from/valid_to/confidence/evidence/superseded_by`
（`:68-87`）、裁决序「置信度→证据条数→生效时间→id」（`:203-216`）、Duplicate/Supersede/Independent 三态、
只失效不删除（`:301-330`）、14 个单测齐全但模块头自认未接线（`:26`，callers 0 命中）。
边界继承其自我限制：**只处理同主语+同谓语冲突，不做实体消歧、不猜否定**（`:31-35`）——
实体消歧留给 #32 的画像层与 KB 层，本册不宣称解决。
治理侧现成件一并接线：`memory/governance.rs:264-289 down_rank`（置信×新近×命中，只降 `governance_rank`、永不删除、
永不回升）+ 显式 `key=value` 主题键取代（`:11-16`，自由文本不猜主题）——现状挂在 tiered 层 +
env `MARGUERITE_FEATURE_MEMORY_GOVERNANCE`（默认关）双重门后。`ADR 候选 7`：治理降级的「永不回升」是否要改为
「被再次命中可回升」（本册建议：**保持永不回升**，回升会引入不可解释的排序抖动；用 `access_count` 抗衰减替代回升）。

**过期清理 × 知识更新（`ADR 候选 3`，调研A §3-5 明示「无任何来源给出方案，属设计空白」→ 本文自定义）**：

| # | 规则 | 为什么 |
|---|---|---|
| C1 | **失效即冻结衰减**：`invalid_at IS NOT NULL ∨ superseded_by IS NOT NULL` 的行，`strength/access_count` 不再变化，且不进清理候选队列头部（排在 session 之后） | 僵尸行继续衰减会「永远删不掉又永远排不到」，白占索引 |
| C2 | **清理候选判据**：`recency 分量 < 0.02` **且** `access_count ≤ 1` **且** `kind='session'` 三者同时成立 | 调研A R2 原式；有效事实/画像/教训永不由时间触发改动作 |
| C3 | **被取代的 fact 长期保留**（默认到容量闸门或用户忘掉） | 「以前住哪」是合法问题，双时态的全部价值在此 |
| C4 | **两类删除语义不同**：① 系统清理 = tombstone（写 `deleted_at`，`memory_ledger` 留痕，**FTS/vec 行物理删**，索引不留僵尸）；② 用户显式「忘掉 X」= **唯一即时物理删除通道**（现成入口 `forget_fact` 硬删除 `writeback.rs:392-397`、`gateway/assistant.rs:182` 接线，语义不变） | 合规与用户主权优先；索引里的 tombstone 会继续被词法命中，是实际缺陷源 |
| C5 | **竞态处理**：清理任务跳过 `invalid_at IS NULL ∧ superseded_by IS NULL` 的行，即使它满足 C2 的时间条件但**近 24h 内被更新过**（`meta.updated_at` 判定）；即「知识更新赢，清理让路」，下一轮再判 | 避免「刚被纠正的事实被清理线程按旧时间戳判死」这一类不可解释丢失 |
| C6 | **容量闸门与时间闸门分离**：容量超限按「最旧 + 未验证 + 低命中」淘（现成先例：`writeback.rs:42-47` 的 1024 上限先淘已取代留痕、`experience.rs:22-24` 的 1000 行最旧+未验证优先） | 两条闸门混用会让「容量策略」伪装成「遗忘曲线」，事后无法解释 |
| C7 | **可核对**：每次清理输出 `(候选数, tombstone 数, 物理删数, 依据分布)` 进 `memory_ledger`，RPC 可查（⑩ `memory.lifecycle.report`） | 与 §8 铁律同构：动作类必须有副作用证据 |

### 6.5 生命周期与九域现状的对应（施工即修默认关）

| 调研机制 | 我方现状（path:line） | 本册落点 |
|---|---|---|
| 1a 三因子 | 词面单因子（`scoring.rs:122-134`），importance 不进召回、recency 仅 tie-break（`long_term.rs:138-144`）、频率被测试钉死（`tiered.rs:811-830`） | ④.2 + ⑥.2（含 ADR 候选 6 的测试改写） |
| 4 遗忘曲线 | 条目级 retention 建好未接线（`promote.rs:109-111,431`） | ⑥.3 + idle 扫描接 `WriteGate::sweep` |
| 6 双时态 | `temporal.rs` 全实现零接线（`:26`） | ⑥.4 + ③.2 三列 |
| 7 写时打分 | 规则分为主、无 LLM 写时打分（`writeback.rs:219` 注释）→ 方向一致 | ⑥.1（保持规则分为主 + 可选精化） |
| 3 两阶段写 | 无 LLM 写裁决；`auto_capture` 默认链休眠（`chat.rs:2603-2610`、`config.rs:259`） | ⑥.1 L1/L2 + 解耦默认门 |

---

## ⑦ 经验蒸馏契约

### 7.1 轨迹源（原料在哪、现在谁在用）

| 轨迹源 | 现状【证据】 | 本册用法 |
|---|---|---|
| `behavior.jsonl`（2699 行：user_message 994 / plan_step_done 652 / assistant_reply 554 / aborted 167 / plan_step_failed 162 / tool_call 86 / tool_result 84） | 唯一消费者是 `harness/meta.rs:215-219 observe_recent` → 四类失败信号（`agent_self/tool_fault/tool_insufficient/capability_gap`，`meta.rs:52-60`）；**经验抽取器不读它** | 作为 sleep-time 蒸馏的**主输入**（失败/重试/用户纠正三类事件即 Claude Code「同一错误犯第二次」触发判据的产品化，调研C [C-19][C-20]） |
| `tool_ledger`（`tools/reliability.rs:557-584`，字段含 idem_key/state/attempts/code/reason/result_digest/artifacts_json） | **生产库实测 0 行**（failure policy 未启用不写，`reliability.rs:22`）；消费者仅 doctor 与 `tools.ledger.list/resolve` | 本册前置条件：**动作类工具（run/start/launch/exec/download/stop）成功路径必须写台账并带外部副作用证据 token**——这正是 `check_action_evidence` 守卫的既有纪律（`AGENTS.md` §8 闸门分层），台账有行之后蒸馏才有「工具回执」这一类证据 |
| `harness.db`（1 run / 13 items，append-only） | 只被 `harness.ledger.*` 读（`gateway/methods.rs:3708-3717`） | 子代理/隔离运行的**逐项证据源**（⑧ 活性证据第四件套） |
| `audit.db`（422,926 行，SHA-256 哈希链） | 只供审计/导出/出站策略（`events/product.rs:21`、`gateway/security_seam.rs:14`） | 作为「证据指针」的可信锚（`source_ids` 指向 audit seq），**不整体喂给 LLM** |
| 对话文本（首尾各 1500 字符，`tui/workbench/mod.rs:508-521`） | 现状唯一抽取输入 → 189 条全 draft、validated=0、confidence 恒 0.6、session_key 全空（`ledger-probe.log`） | 保留，但**必须与轨迹证据合并**，且写入携带 `session_key`/`source_ids`/规则化初始置信度 |

### 7.2 sleep-time 批蒸馏（触发器与预算）

```
触发（三者取先，调研A R4 + Letta dreaming 官方触发器 [C-21]）：
  T1 累计未处理 importance ≥ 50        （GA 的 150 按桌面密度缩 1/3 起步）
  T2 新增事件 ≥ 30 条                  （behavior.jsonl + tool_ledger 增量）
  T3 距上次蒸馏 ≥ 24h  或  上下文刚被压缩（compaction 完成点，session.rs:2357+ 的 Compaction 事件）
执行：模型路由 cheap 档 · 独立后台能量配额（现成范式 record_background("experience_distill")，mod.rs:556-568）
     · 超配额推迟不扣用户回合 · 失败回退规则并标 provenance · 一次性调用关缓存（§5.2 末行）
输入：最近 100 条事件 + 同模板历史任务（GA 原样：输入 100 条→提 3 问→检索证据→产 5 条洞察并引用证据编号）
写入门控：跳过「可从代码/git 推导」与「已存在于 rules/profile」的内容（Claude Code 纪律 [C-20]）
```

### 7.3 三类产物与置信升降

| 产物 | 落点 | 置信升降（ExpeL 洞察池 ADD/UPVOTE/DOWNVOTE 的本地化） |
|---|---|---|
| **lesson** | `memory(kind='lesson', tier='permanent')`，`meta.expert_kind=pitfall\|decision\|pattern` | 升降信号 = **该 lesson 注入后同模板任务的成功率变化**（`harness_runs.verdict` + `behavior.plan_step_failed` 可直接查）；反复验证 ↑ 置信、被证伪 ↓ 并标 `invalid_at` |
| **画像** | `memory(kind='profile')` + `agent.profile.analyze` 现成 RPC 面 | 不参与衰减与清理（调研A 机制 8）；变更 100% 走 `memory_version` + 台账；边界：100% 仅限当前 profile 写入路径的实测口径，不覆盖迁移脚本、手工改库与未来新增写入点 |
| **briefProfile 补丁提案** | `memory_version(scope='brief_profile')` 的 **proposal** 行 | 提案带 `diff + evidence[] + confidence + 影响面估计`；批准后才 `briefProfile.save` 新版本 |

**验证闭环补链（修现状断链）**：`set_validated` 唯一生产接线是手动 `memory.validate`（`gateway/memory.rs:358`）、
`mark_validated` 零生产调用、「踩坑→验证→升格」多形状 grep 0 命中（`audit-core-memory.md` 域② 2.3）。本册定义自动触发：
**同签名 lesson 注入后连续 N=2 次同模板任务 `verdict=passed` → `validated=1` 并升格为 `durable`**；
证据不足时**永远停在 draft**，不伪造验证（`harness/ledger.rs:31-38` 的 `unverified` 默认值就是为此存在的）。

### 7.4 版本化与回滚（提案制，不自动应用）

```sql
CREATE TABLE IF NOT EXISTS memory_version (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  scope TEXT NOT NULL,          -- memory:<id> | brief_profile:<name> | persona:<id> | profile
  action TEXT NOT NULL,         -- proposal | approved | rejected | applied | rollback
  base_hash TEXT NOT NULL,      -- 变更前内容 sha256
  payload_hash TEXT NOT NULL,   -- 变更后内容 sha256
  diff TEXT NOT NULL,           -- 单 hunk ≤20 行的校验同 harness_evo 范式(mod.rs:127-145)
  evidence TEXT NOT NULL,       -- JSON 指针数组（同 source_ids 形状）
  confidence REAL NOT NULL DEFAULT 0.0,
  created_at INTEGER NOT NULL, actor TEXT NOT NULL,   -- agent | user
  note TEXT NOT NULL DEFAULT ''
);
CREATE TABLE IF NOT EXISTS memory_ledger (   -- 动作台账：写入/取代/清理/召回批次/迁移，append-only
  id INTEGER PRIMARY KEY AUTOINCREMENT, at_ms INTEGER NOT NULL,
  op TEXT NOT NULL, target TEXT NOT NULL, reason TEXT NOT NULL, detail TEXT NOT NULL DEFAULT '{}'
);
```

**闭环（对齐调研C §4.4 建议形态）**：

```
tool-ledger / behavior 轨迹三类事件
  → sleep-time 批蒸馏（§7.2 触发器）
  → 补丁提案（diff + ledger 证据指针 + 置信度）→ memory_version(action='proposal')
  → 用户审批（批准 / 编辑后批准 / 拒绝；UI 展示 diff，见 #28）
  → briefProfile.save 新版本（旧版保留，可回滚）→ memory_version(action='applied'/'rollback')
  → distill 注入（版本冻结、批量生效，不逐轮漂移 → 缓存友好；应用后预期一次前缀重建并计入投影）
```

- **为什么不自动应用**：Cursor 自动记忆 1.0 beta → 1.2 要求批准 → **2.1 官方移除**（迁移路径是「导出 .mdc 并入 Rules」），
  结构性原因是云端存储×隐私模式互斥、不可审计（调研C [C-24] §4.2）。Letta dreaming 的「agent 复审」**不等于**用户审批
  （[C-21]）。profile 影响**所有后续任务**，必须比单条记忆更严。
- 版本化用 SQLite 版本表/台账模拟 git commit-diff-rollback，**不引真 git 依赖**（P2；调研C §4.5）。
- 「轨迹→profile 补丁提案→审批→版本化应用」的完整闭环**无公开产品先例**（调研C §7-6）→ 本文自定义，列 ADR 候选 8。

### 7.5 三条蒸馏线互喂（修现状「互不喂」）

现状【证据】：brief 是**执行前意图蒸馏**（输入仅 `context_entries` + cwd/project，`brief/mod.rs:705-735`，
模板变量白名单 6 键 `:54-61`，不读任何轨迹）；selfevolve 是**执行后失败蒸馏**且**止于台账**
（`meta.rs:1182-1222` approve/promote_live 只改台账状态，chat/agent/tui grep `meta_evolution` 0 命中）；
经验抽取是**回合后教训蒸馏**（只吃对话文本）。三线并行、互不喂。

| 喂给 | 内容 | 落地约束 |
|---|---|---|
| brief ← lesson/profile | 任务模板同源的 top-k lesson 注入简报的「资源/约束（红线）」段（尾部，不进前缀） | brief 输出结构不变（目标/背景/资源/约束/步骤/验收/交付格式），只补证据指针字段 |
| selfevolve ← memory_ledger + verdict | 提案的证据从「仅 behavior」扩到 tool_ledger/harness_items；**并且补执行器**：`ChangeTarget::SystemPrompt/TaskRules/ToolDefaultParams/MemoryWeight/RetrievalPolicy` 批准后才真正写回，否则**诚实降级宣称名称为「提案管理器」** | 执行器属 #27 的硬要求或改名二选一，不允许继续标 Real |
| experience ← selfevolve 诊断 | 四类根因判为 `tool_insufficient/capability_gap` 的事件直接产 `kind='lesson', meta.root_cause=…` 候选，不再重复抽同签名（现成幂等签名可复用） | 幂等键 = `root_cause + tool + template` |
| 三者共同消费者 | `context.inspect`（⑤.1c）与记忆管理页（#28）——**同一条证据指针必须能在两处点开同一处原文** | 避免「面板 A 说注入了、面板 B 说没有」 |

### 7.6 索引/明细分离与渐进披露（注入预算形态）

- 索引层：`MEMORY.md` 式一页索引（上限借形 200 行 / 25KB），只列 kind + 一行摘要 + 指针；
  明细层：主题条目按需读取（`memory.get`/`memory.search`）。依据：Claude Code auto memory 与 Letta MemFS 同构收敛
  （调研C [C-20][C-22]、§4.5-1）。
- 现状对照：根目录 `AGENTS.md` 的「瘦入口 + `docs/agents/` 分册」正是同一模式，且踩过「159 KB 超预算被截断」的坑
  ——记忆注入切片必须显式声明**自身上限**，不得假设模型能看完。

---

## ⑧ 子代理监管协议（#33）

> 产品硬要求逐条落到本章：每个子代理/后台任务一张可见状态卡、心跳与卡住检测、进度实时冒泡、
> 后台超时与回收（脱离托管/断点续跑/恢复）、状态真实证据、主智能体定期自检、chat 右侧面板合流、
> 验收 = 模拟卡死标红恢复。设计原则：**复用已验证的看门狗经验，不新造第二套监督**（§1.2 已列现成件）。

### 8.1 数据模型扩展与六态状态机

**a. `harness_runs` 增列（幂等 `ensure_column` 范式）**——现状该表有 `started_at_ms/ended_at_ms/status/verdict/error_code`，
**没有心跳列、没有最后活动证据列**（`harness/ledger.rs:724-742`【证据】）：

```sql
ALTER TABLE harness_runs ADD COLUMN run_kind TEXT NOT NULL DEFAULT '';      -- chat_turn | subagent | background | plan_step
ALTER TABLE harness_runs ADD COLUMN parent_run_id TEXT;                    -- 谁派的（形成监督树）
ALTER TABLE harness_runs ADD COLUMN state TEXT NOT NULL DEFAULT 'queued';  -- 六态（见 b）
ALTER TABLE harness_runs ADD COLUMN step INTEGER;                          -- 当前步骤（未知 = NULL，不填 0）
ALTER TABLE harness_runs ADD COLUMN steps_total INTEGER;
ALTER TABLE harness_runs ADD COLUMN last_heartbeat_at INTEGER;             -- 心跳时间（epoch ms）
ALTER TABLE harness_runs ADD COLUMN last_activity_at INTEGER;              -- 最后一次「有产出」的时间（心跳不算产出）
ALTER TABLE harness_runs ADD COLUMN evidence TEXT NOT NULL DEFAULT '{}';   -- 活性证据四件套快照（见 8.2）
ALTER TABLE harness_runs ADD COLUMN stall_reason TEXT;                     -- 判红依据（哪几件静默 + 超阈值倍数）
ALTER TABLE harness_runs ADD COLUMN detached_at INTEGER;                   -- 脱离托管时间（NULL = 仍在父回合监督内）
ALTER TABLE harness_runs ADD COLUMN lease_owner TEXT;                      -- 监督者标识（turn | daemon | ui）
ALTER TABLE harness_runs ADD COLUMN resumable INTEGER NOT NULL DEFAULT 0;  -- 是否有可用断点
CREATE INDEX IF NOT EXISTS idx_runs_state ON harness_runs(state, last_activity_at);
```

新增 `run_activity` 表（append-only，与 `harness_items` 同纪律：trigger 拒绝 UPDATE/DELETE，
`harness/ledger.rs:758-765`）记录每次心跳/状态迁移/处置动作，供「卡片不许说谎」。

**b. 六态（本册定义，`ADR 候选 9`）**

| state | 含义 | 进入条件 | 与现状映射 |
|---|---|---|---|
| `queued` | 已分发未开跑 | 拿到 run_id、未取到并发许可 | `SubAgentStatus::Pending`（`agent/subagent.rs:99`）；并发闸门 `harness/subagent.rs:1-15` ConcurrencyGate |
| `running` | 在跑且有活动证据 | `last_activity_at` 在阈值内 | `Running` |
| `stalled` | **疑似卡住**（黄）→ **判定卡住**（红） | 超阈值且证据静默（8.3） | 现状仅主回合有 `TURN_STALLED`（`chat.rs:3138+`），子代理/后台**无对应物** |
| `blocked` | 等待用户/依赖/审批，**不是故障** | `turn_waiting_on_user()` 为真（`chat.rs:3122-3131`）或等待上游 run | 现状只在 watchdog 内联判断，无持久状态 |
| `failed` | 未达成（含 `timeout` / `cancelled` / `crashed` / `orphaned` 子因，走 `error_code`） | 终态或看门狗收口 | `Failed{error}`、`TimedOut`（`subagent.rs:105-107`；`is_cancelled_by_user` `:110-112`） |
| `succeeded` | 正常跑完（终态）；**是否达成由 `verdict` 表达**，卡片仅在 `verdict='passed'` 时显示「完成」，`unverified` 显示「完成·未验证」 | 执行体正常收尾 | `Completed{result}` + `harness/ledger.rs:31-38` 四值 verdict |

映射纪律：**`state` 是活性轴，`verdict` 是达成轴，两者不得互相冒充**（「跑完了」≠「做对了」，与 §8 铁律同构）。

**c. 状态卡字段（UI 契约，#28 消费；数据全部来自 8.1a，UI 不得自行推断）**

`任务名(run.target/goal)` · `开始(started_at_ms)` · `当前步骤(step/steps_total，未知显「—」)` ·
`最后心跳(last_heartbeat_at + 距今秒数)` · `已耗时(now − started_at_ms，终态用 ended_at_ms)` ·
`六态徽章 + 子因` · `证据摘要(哪件在动)` · `操作(重试/改派/终止/查看转录)`。
不得伪造进度：`percent` 只在事件明确携带时填（现成纪律 `run_registry.rs:18-19,368-381`；
UI 侧 D11 谎报防线 `BackgroundTaskTab.vue:31-45`「分母不真实时不打百分比」）。

### 8.2 活性证据四件套（状态真实证据）

| # | 证据 | 取法 | 现状可用性【证据】 |
|---|---|---|---|
| E1 | **进程**：子进程是否存在、CPU 时间是否增长 | `pid` + OS 探测（Windows：任务管理器同源 API） | `agent/worktree.rs:880` 已有「`try_wait` 轮询 + 超时 kill 防 git 卡死拖住 agent」范式可借；**通用 pid 活性探测无**→ 空白（`ADR 候选 10`：优先 `sysinfo` 类轻依赖还是 WinAPI 直调） |
| E2 | **日志/转录**：sidechain 转录文件字节数与 mtime 是否推进 | 观察 `<data_dir>/harness/subagents/<id>.jsonl` | 真实存在（`harness/subagent.rs:9-12` 每子代理一文件一把锁） |
| E3 | **文件**：产物目录 mtime/新增文件 | 声明 `expected_artifacts` 后按 glob 观察 | 部分存在（`tools/reliability.rs` 的 `artifacts_json` 字段、`audit-deliverables` 类校验） |
| E4 | **工具回执**：`tool_ledger.state/attempts/code` 与 `harness_items` 追加 | 直接查两库 | schema 齐（`reliability.rs:557-584`、`ledger.rs:743-757`），**但 tool_ledger 实测 0 行** → 依赖 §7.1 的「动作类工具必须写台账」前置 |

**契约**：`evidence` JSON = `{"proc":"alive|gone|unknown","log":{"mtime_ms":..,"bytes":..,"delta":..},
"files":{"changed":..},"tool":{"ledger_rows":..,"last_state":".."},"observed_at":..}`。
四件全 `unknown` 时卡片显示「**无证据**」并判红，**不得显示为 running**（现状 `run_registry.rs:16-18` 的
「读不到投影必须显示未知，不得用 0/idle 冒充」是同一纪律，本册把它从「进度字段」推广到「状态字段」）。

### 8.3 心跳与卡住判定（阈值 + 判定依据）

- **心跳发射点**：子代理/后台循环每 15s 发 `session.event.run_heartbeat`（现成 EventType，
  `envelope.rs:105,156,196`；`run_registry.rs:148-152` 已定义「心跳只证明进程活着，不代表有产出」）。
  心跳 payload：`{run_id, state, step, last_tool, evidence_digest}`。
- **阈值表（起点值，#27 以本机实测校准，全部 env 可覆盖；边界：起点值不是校准结论，未实测的机型与负载不在本表覆盖内）**

| 场景 | suspected（黄） | confirmed（红） | 依据/现成件 |
|---|---|---|---|
| 模型流式无增量 token | 90s | 180s | 直接复用 `DEFAULT_TURN_STALL_SECS=90`（`chat.rs:3007`）与 env `MARGUERITE_TURN_STALL_TIMEOUT_SECS`（`:3108-3115`） |
| 工具执行中 | ≥ learned 超时（`max(static_default, learned)`，只增不减） | ≥ 1.5× learned 且 E1–E4 全静默 | `agent/timeout_learning.rs:1-30`（含「超时不是样本」「样本不足不用分位数」两条红线）、`tool_cycle::default_timeout_for` |
| 子代理整体 | ≥ `SubAgentConfig.default_timeout`（`subagent.rs:26-30`） | ≥ 2× 且无 E2 推进 | 现成配置位 |
| 后台 shell / 长命令 | stdout 静默 120s | E1 无 CPU 增长 **且** E3 无文件变化 **且** E4 无回执 | 新写（本册空白点之一） |
| 等待用户/审批/上游 | **不判卡死**，转 `blocked` 并一次性告知 | — | 现成修复：`chat.rs:3160-3183`「等待用户不是卡死」+ `blocked` 状态帧（2026-11-25 教训，必须原样继承） |

- **判定算法（确定性、可单测）**：
  `stalled := idle(last_activity) ≥ threshold × k ∧ ¬waiting_on_user ∧ 静默证据数 ≥ 3`；
  `k=1 → suspected`，`k≥2 ∨ 四件全静默 → confirmed`。终态单发布者（`terminal.swap` CAS，`chat.rs:3186-3189` 范式），
  看门狗与执行分支不得各发一条终态。
- **看门狗实现约束**：沿用**独立 OS 线程**而非 tokio 任务——「tokio 运行时若被同步阻塞或饿死，看门狗必须仍能醒来收口」
  （`chat.rs:3135-3136` 原注释），这条经验必须写进 #27 的实现契约，因为它兜的正是「运行时里没有任何东西在推进」。

### 8.4 处置：重试 / 改派 / 终止

| 动作 | 前置条件（副作用红线） | 语义 | 现成件 |
|---|---|---|---|
| **重试 retry** | 本回合**未解析出工具调用且无执行结果**才允许整回合重发；否则禁止重试、只能断点续跑 | `RoundRetry::{Allowed, BlockedByParsedCalls, BlockedByExecutedResults}` | `agent/retry_guard.rs:1-30,33-45`（可直接复用，含「删任一条件单测会红」的不变量设计） |
| **续跑 resume** | `resumable=1` | 从 checkpoint 恢复，跳过已完成步骤/已回填工具结果 | `stream_loop.rs:1193`（回合级）、`plan::checkpoint`（步骤级，`task_checkpoint.rs:28-32`） |
| **改派 reassign** | 释放并发许可 + 释放/复用 worktree + 新席位拿到同一 DispatchContract | 换席位/换模型/换执行体重跑，旧 run 记 `superseded_by_run` | 席位与接手人来自 `SeatEscalation.owner`（`team_contract.rs:79-82`）；隔离工作树 `agent/worktree.rs:1-30`；模型档位 `model/router.rs:541-572` |
| **终止 terminate** | 必须**先取终态位再 kill**，并回收子进程与 worktree | 发 `failed(error_code=cancelled)` + tombstone；不得留孤儿进程 | abort handle 范式（`chat.rs:3138+` 的 `AbortHandle`）、超时 kill 范式（`worktree.rs:880`、`automation/audit.rs:124`「带超时的命令执行，避免外部工具卡死阻塞 cron」） |
| **回收 reap** | 终态且证据已归档 | 清 `run_registry` 投影（`forget`，`run_registry.rs:261-264`）、删 worktree、释放许可 | 投影 24h/MAX_SESSIONS=128 淘汰（`run_registry.rs:34-36,194-212`） |

每次处置写 `run_activity` + `audit.db`（哈希链）→ 「谁在什么时候对它做了什么」可回放。

### 8.5 后台超时与回收：脱离托管 / 断点续跑 / 恢复

**这是「今天环境里的坑」的产品化**：长命令被移到后台后失去监督、父回合结束子任务变孤儿、
进程重启后「昨天在跑什么」全部归零、超时后不知死活只能重跑。

1. **脱离托管（detach）**：父回合结束/被中止时，明确选择 `detach` 的后台 run 转入 **daemon 监督**
   （`lease_owner='daemon'`，`detached_at` 记录），不受父 abort 影响；未声明 detach 的子 run 随父取消（默认语义不变，
   避免静默泄漏）。UI 卡片必须显式区分「随父取消」与「已脱离托管，由守护监督」。
2. **断点续跑（checkpoint）**：`run.checkpoint` 载荷扩展为
   `{原始输入全文, 已完成步骤 + 产物, 已回填工具结果 idem_key 集合, worktree 分支/HEAD, 幂等账本指针}`。
   现状缺口明确：`task_checkpoint.rs:18-22` 一期**不做重放**（只存 `session_id`/标题前 80 字，
   `tasks.checkpoint.replay` 如实回 `TASK_REPLAY_UNSUPPORTED`）。本册要求二选一：
   **补齐载荷让 replay 真能跑**，或**继续诚实报错并改名 `checkpoint.report`**——不允许中间态（`ADR 候选 11`）。
3. **恢复（restart sweep）**：网关启动时扫描 `harness_runs WHERE state IN ('running','stalled','blocked','queued')
   ∧ ended_at_ms IS NULL` → 标 `failed(error_code=orphaned)` 或 `state='interrupted'` 候选（依 `resumable`），
   并把 `run_registry` 投影从 DB **hydrate**（现状投影纯内存、重启归零，`run_registry.rs:16-18`）。
   UI 显示「来自持久化台账，非实时」徽标；hydrate 失败 → 显示「未知」，不得显示 idle。
4. **超时回收**：run 级 `timeout_at`（由 `timeout_learning` 与 DispatchContract 声明共同决定）→
   到期 = `failed(timeout)` + 回收 + 冒泡，**不静默重跑**（重跑属显式 retry 动作，受 8.4 副作用红线约束）。

### 8.6 进度实时冒泡与面板合流

- **事件**：新增 `EventType::RunLiveness` → 线名 `run_liveness` → WS 帧 `session.event.run_liveness`
  （走 `session.event.*` 通配，`SUPPORTED_EVENTS` 免逐名登记，`audit-gateway-rpc.md` §2.1/§3.1-8；
  机械成本 = `envelope.rs` 四处同步 + 前端 `RpcEventMap` 一条）。
- **投影扩展**：`run_registry.project()` 现忽略 `MemoryRecall` 等新事件（`_ => return false`，`:188`），
  且分类表 `:43` 不含记忆类——**必须扩**：`RunLiveness` 更新 `state/stalled` 字段、心跳不刷新 `last_event_ms`
  （保持 `:148-152` 的既有语义）；`MAX_SESSIONS=128` 与 24h 过期改为可配置并说明理由（子代理数量远多于会话数）。
- **chat 右侧面板合流点（不新造通路）**：`RightSidebar.vue:43-70`（tab 容器）+
  `useChatSidebarPanels.ts:26-45`（任务轴，只读三条真实来源）+ `BackgroundTaskTab.vue:1-45`（后台任务卡列表）。
  状态卡作为任务轴的**新一类节点 `liveness`** 挂进 `utils/chat/taskAxis.buildTaskAxis`，数据源=
  `sessions.list` 的 live 字段扩展（`run_registry::snapshot`，`run_registry.rs:267-292`）+ 新 RPC `runs.liveness.list`（⑩）。
  空态与降级照旧纪律：找不到真实节点显示空态，**不用聊天消息冒充进度**。
- **窄屏/移动端**：手机 `/api/phone/progress` 现在是单行 `latest_snapshot()`（`run_registry.rs:308-332`、
  `phone.rs` 消费），本册要求该端点增 `runs[]` 数组（有界，取 stalled/running 优先），
  保持「一屏一行」旧客户端兼容（新字段可缺省）。

### 8.7 主智能体定期自检循环

现成件：`agent.selfcheck`（`agent/capability.rs:42+`，只读、把真实工具/MCP/技能/人设来源摊成事实、结果缓存 30s `:33-34`）
+ `selfevolve.sweep/cycle`（手动 RPC，`gateway/selfevolve.rs:31-49`，无自动触发——`automation/`、`server.rs`
grep selfevolve 0 命中【证据】）。本册定义**自检循环**（liveness self-check loop）：

| 项 | 契约 |
|---|---|
| 触发 | idle 或每 30min（与 §7.2 sleep-time 共用调度器，不新起常驻线程）；网关启动后首跑一次（负责 8.5-3 的 hydrate 报告） |
| 检查内容 | ① 能力/工具/技能/MCP 真实清单与人设哈希（`agent.selfcheck`）② 非终态 run 活性（有无 stalled/orphaned）③ 台账一致性（tool_ledger 行数是否为 0、`rebuild_required.json` 是否仍有标记未消费）④ 记忆写路径是否处于降级（provenance=rule-only 比例）⑤ 缓存恒等式残差是否为 0 |
| 输出 | 结构化 report + 每条附证据指针；异常项**冒泡为状态卡/提案**，不自动改配置（P7） |
| 写回 | 结论进 `memory(kind='reflection', tier='permanent')`，`source_ids` 指向本次审计行；同一结论重复出现走 `repeat_count` 幂等（现成范式 `experience.rs:370-400`） |
| 红线 | 自检**不是**决策器：现状 aris_brain 的 psi strategy「只广播不被消费」（`chat.rs:712-726`【证据】）是反面教材，本册自检循环若声称「影响行为」必须给出真实消费点，否则文案降级为「报告器」 |

### 8.8 分发契约七字段（DispatchContract）

主智能体每次分发（子代理 / 蜂群席位 / 后台任务）**必须**产出七字段完整契约；缺任一字段 → **拒绝分发并说明缺什么**，
不得静默补默认（防止「派下去才知道要干什么」的返工）。落点：`SeatContract`（`agent/team_contract.rs:52-67`）
+ `orchestration::roster_specs` 拼进成员任务提示的现成消费路径（`team_contract.rs:9-12`【证据】）。

| 字段 | 含义 | 现成对应 | 新增要求 |
|---|---|---|---|
| 目标 `goal` | 一句话可验收目标 | `TeamContract.goal:34` / `SeatContract.mission:56` | — |
| 边界 `boundary` | 明确不做什么、可用工具面 | `not_doing:58`、`tools:60`（声明面，实际权限仍由注册表/信任档位决定，`:14-16` 诚实边界） | 必须写「不得改动的路径/不得执行的命令类别」 |
| 输入 `inputs` | 文件/上下文/前置产物指针 | 简报产物（`brief/mod.rs` 目标/背景/资源） | 必须是**指针**而非粘贴正文（缓存与 token 预算） |
| 产物 `artifacts` | 必须交付什么（可枚举） | `deliverables:62` | 每条声明期望路径/glob → 供 E3 证据校验 |
| 验收 `acceptance` | 判定人 + 判据 | `SeatAcceptance{judge,criteria}:69-76`、`ContractGate:38` | 判据必须机械可验（命令/断言/回查），否则 `verdict=unverified` |
| 所有权 `ownership` | 谁负责、谁接手 | `SeatEscalation.owner:79-82` | 接手路径必须可执行（对应 8.4 改派动作） |
| 回报 `report` | 何时以何种格式回报、带哪些证据 | `TeamMessage`/`Mailbox`/`TeamOutcome`（`agent/team.rs:42,71,157`） | **新增**：回报必须含 `evidence[]`（日志片段/命令输出/文件路径/工具回执 id）；无证据 = 未验证 |

`ADR 候选 12`：`report` 是新增到 `contracts/delivery_squad.json` 的必填字段，还是由 `SeatEscalation` 派生默认值。
建议**必填**（派生默认会让「回报格式」变成隐式约定，正是返工源头）。

---

## ⑨ 能力注册表面（#32）

### 9.1 现状（三块真实但不齐的件）

| 件 | 现状【证据】 | 差距 |
|---|---|---|
| 能力卡 | `agent/capability_cards.rs:40-52`：`id/family/tools/entries/triggers/prerequisites/fallback/forbidden_shortcuts/cost`，且 `:54` 明确「顺序固定，稳定半区必须逐字节可复现」（KV 前缀纪律已内建） | **无权限、无延迟、无可靠性、无观测来源** |
| 能力目录（进提示） | `agent/tool_catalog.rs:1-24`：把「本机到底有什么可用」（工具分组/内置表面/技能索引/决策规则）写进**稳定段**，技能索引进程级缓存防首 token 延迟线性增长 | 目录是**文本视图**，不是可查询结构；无 per-capability 遥测 |
| 稀疏路由 | `agent/sparse_activation.rs:62-71`：`3.0×relevance + 0.5×usage + 0.8×hit_rate + 0.6×UCB`，`MIN_RELEVANCE=0.12`，top-k 10/6，env 默认开（`:78`）；RPC `capability.router.report/usage`（`methods.rs:3049-3050`） | 已有 hit_rate/UCB ≈ 可靠性雏形，但**不回写能力卡**；权重不可配（`audit` 域⑧） |
| 反脚本守卫 | `agent/capability_guard.rs:1-14`：识别「用脚本模拟已可用结构化工具」，返回 `CAPABILITY_MISROUTE`，默认 warn，同 turn 每能力只纠偏一次 | 只纠偏「有而不用」，**不处理「确实没有」** |
| 产品能力清单 | `domain/capabilities.rs:1-9`「能力清单唯一来源」+ 成熟度 `Real/Partial/Narrative`（`:71-80`） | 存在失实条目（`:176` kb 重排、`:218` 经验升格闭环），与代码不符 |
| 可配置打分器 | `model/omni.rs:10-50`：`OmniWeights{capability:0.5,cost:0.3,latency:0.2}` 可归一化注入、来源 `Default/User` 显式标记——**建好未接线**（callers 扫描仅 `model/mod.rs:69` re-export） | 缺执行点 |
| 受控改进链 | `harness/trust.rs:1-14`：提案(ImprovementPlan) → 变更集(可 diff) → 回滚点 → **外生验证** → 才允许合并，四环缺一不可；`ChangeTarget` 13 类白名单不含 core 源（`meta.rs:364-392` + 护栏测试 `:16-18`） | 无「用户确认门」这一环；且无运行时执行器（⑨.5） |

### 9.2 能力记录契约（字段即表面）

在 `CapabilityCard` 上**增列**（保持 `&'static` 顺序稳定，不破坏前缀纪律）：

| 字段 | 类型/取值 | 来源 | 诚实规则 |
|---|---|---|---|
| `permissions` | `{fs_read, fs_write, net, shell, desktop, mcp, memory_write, cost_ceiling}` 位集 | 工具注册表 + rbac 策略（`rbac/policy.rs:1-10` 方法级 ACL；`gateway/memory.rs:51-61` 本地恒 Admin） | 声明面与执行面分开写：「提示里声明可用」≠「信任档位允许」 |
| `cost_class` | 现有 `CostClass`（Cheap/Moderate/Expensive）+ 实测折算 | 现有 `capability_cards.rs:51` + `usage` 表 | 必须同时给「倍率类」与「实测 token/时间」两栏 |
| `latency` | `{p50_ms, p95_ms, samples, measured_at}` | `harness_items.elapsed_ms`（`ledger.rs:743-757`）+ `tool_ledger` 回执 | `samples < MIN_SAMPLES` → 字段置 `null` 并显示「未测量」，**不得填静态猜测**（同 `timeout_learning.rs` 的样本红线） |
| `reliability` | `{hit_rate, ucb, success_n, fail_n, window}` | `sparse_activation` 现成 `hit_rate/UCB` + `harness_runs.verdict`（`passed/failed/unverified/unknown`） | **`unverified` 不计入分母**，也不计入成功率——否则「跑完没验证」会被算成成功 |
| `evidence` | 指向 `harness_runs.run_id` / `tool_ledger.idem_key` / 基准套件 | 同上 | 无证据的能力条目 maturity 上限为 `Partial` |
| `degrades_to` | 回退链（现有 `fallback` 的结构化版） | 现有 `fallback` | 回退项本身必须也在表里且可用 |
| `surface_version` | 带日期的表版本（与 §5.2 缓存能力表同一范式） | 新增 | provider/模型改名不得导致静默失效（CacheLint 37/120 [C-6]） |

`ADR 候选 13`：**冷启动可靠性取值**。建议 `reliability=null` + UI 显示「未观测」，路由时按 `UCB` 乐观项处理
（现成 `+0.6×UCB` 已是乐观估计），不引入人为先验常量。

### 9.3 意图路由契约

```
意图/任务类型 → 能力候选（capability_cards + tool_catalog + skills + mcp）
  → 打分 = OmniWeights(capability, cost, latency) ⊕ sparse_activation(relevance, usage, hit_rate, UCB)
  → 选择：工具面（ToolDisclosure 逐轮扩展）+ 模型档位（router 规则表 priority 最大者胜）
  → 记录：capability.router.report 落「为什么选了它 / 谁被排除」
```

三条硬要求：

1. **接线 `OmniWeights`，而不是再造打分器**——零件已存在（`model/omni.rs:10-50`，含归一化与来源标记），
   缺的是执行点；接线时权重起点仍为 0.5/0.3/0.2，**改动必须走标注集回归**（P5，同 §4.2 权重纪律）。
2. **能力表驱动，禁模型名/工具名硬编码门控**：现状反例两处——`domain/capabilities.rs` 的失实宣称、
   `model/router.rs:1224` 编译期规则表（`add_rule` pub 但零生产调用【证据】）。裁决：路由规则改为**可读+可提案**
   （RPC `capability.rules.list` 只读；改规则走 ⑨.5 的确认门），能力表带日期版本。
3. **可靠性与活性联动**：能力所属运行体若处于 ⑧ 的 `stalled/failed`，其 `reliability` 当轮临时下调并说明
   「因运行体卡死降级」——这是把监管协议与能力表面缝起来的那一针（避免反复派单给已卡死的席位）。

### 9.4 「无合适工具」显式说明（当前为空白）

【证据】全仓 grep `没有合适|无合适|no_suitable` **0 命中** → 设计空白（`ADR 候选 14`）。本册自定义三处出口，
一次实现、三处消费，禁止只在提示里写一句空话：

| 出口 | 内容 | 落点 |
|---|---|---|
| 模型侧 | 注入一段**结构化缺口声明**：`NO_CAPABILITY: 意图 X 无匹配能力；最接近的 A/B 缺 <前置>；可选路径 = ①请用户授权 ②自撰写（受控） ③如实说明做不到` | 稳定段之外的**尾部动态段**（P8）；与 `capability_guard` 的 `CAPABILITY_MISROUTE` 互斥（前者是「有而不用」，后者是「确实没有」） |
| UI 侧 | 对话里显示「能力缺口」卡（含缺失前置与三条路径），并冒泡到状态卡区域 | #28 |
| 治理侧 | 写 `memory(kind='lesson', meta.root_cause='capability_gap')` 候选 + `selfevolve` 提案（复用现成根因判定：同需求重复 ≥2 次判能力缺口，`meta.rs:54`） | ⑦.5 三线互喂 |

**弃答优先于编造**：无匹配能力时模型应答「做不到/需要 X」，这与 §8 铁律「[SKIP] 永远不算通过」、
LongMemEval「弃答能力」同构（调研A 机制 10）。

### 9.5 自撰写受控流程（沙箱验证 + 用户确认门，默认确认后启用）

用户口径：**自撰写扩展默认用户确认后启用**。流程（`trust.rs:1-14` 四环 + 新增第五环「用户确认」）：

```
1 提案       ChangeTarget ∈ {ToolScript, SkillDefinition, ExpertChecklist, TeamSop, SwarmPolicy,
             MemoryWeight, RetrievalPolicy, ...}（meta.rs:364-392 白名单；结构上不含 core/src，护栏测试钉死）
2 变更集     单 hunk ≤20 行校验（现成 harness_evo 范式 mod.rs:127-145）+ diff + 证据指针
3 回滚点     版本快照（briefProfile/persona/skill 各自版本表；⑦.4）
4 沙箱验证   真实执行：隔离工作树（agent/worktree.rs）+ 沙箱终端（sandbox.terminal.* RPC）
             必须产出外部副作用证据 token（check_action_evidence 同一纪律）；
             回放四闸不劣化：无回退 / 成功率 / token 涨幅 / 时延涨幅（meta.rs PromotionCriteria）
5 用户确认   展示 diff + 沙箱证据 + 影响面 + 权限请求；「批准 / 编辑后批准 / 拒绝」
6 启用与观察 灰度（沿用 prompt_experiment 的稳定分桶），观察期内自动回滚条件 = 四闸任一劣化或 run 失败率上升
```

- **红线（不采信自评）**：`harness/trust.rs:5-8` 已成文「自评门失效——智能体给自己的改动打分几乎总是放行」，
  故第 4 步必须是**外生验证**（真实命令输出/产物回查），第 5 步必须是**人**。
  现成反面教材：`harness_evo/mod.rs:3,12` 自认「确定性假 provider，仅证明机制，不构成效果证据」，
  且该目录**未编入 crate**（`lib.rs:60` 只有 `pub mod harness;`）→ 本册要求 #27 **删除该孤儿目录或接线**，
  二者择一，不允许继续留着当「机制已存在」的证据。
- 自撰写产物同样进活性监管：新工具/技能首次执行必须建 `harness_runs(run_kind='subagent')` 记录，
  以便 9.2 的 `latency/reliability` 有真实观测来源。

### 9.6 表面（UI 消费点，供 #28）

现成可读点：`capability.router.report`（已在 `EngineHealthView.vue:863` 以 JSON 截断回显）、
`capability.router.usage`、`skills.coverage`（`methods.rs:3704`）、`experts.list`、`tools.catalog`（`:3013`）、
`agent.selfcheck`。本册新增 `capability.surface.get`（⑩）把「能力 × 权限 × 成本 × 延迟 × 可靠性 × 证据」摊成一张表，
UI 呈现要求：未测量显「—/未观测」、缺口显式列出、每条可点回证据。

---

## ⑩ RPC / 事件追加面

> 依据 `audit-gateway-rpc.md` §1（现状盘点）、§2（事件面缺口）、§3（追加面十步与守卫）、§3.4（命名冲突预判）。
> 现状基线【证据】：memory.* Rust 原生 21 + memory.import.* 8、kb.* 10、context.* 5、**cache.* 仅 cache.status 1**；
> EventType 29 变体；快照 `D:/temp/memory-upgrade/rpc-surface-snapshot.txt`：扫描 567，
> [A] 有实现未声明 = 0、[B] 声明无实现 = 0、[E] 侧车独有未声明 = 98、[D] 前端订阅但 core 无发射 = 2。
> **本册的新增面不得让 [A]/[B] 由 0 变正，也不得新增 [D] 孤儿订阅。**

### 10.1 方法追加清单（全部走 `brief.*` 最新合规范式，`audit-gateway-rpc.md` §5.1）

命名纪律：避开 `memory.import.` / `memory.repair.` / `memory.dream` 三个 PY 前缀段（免触发双实现守卫）；
**不使用侧车已占用的名字**（`memory.show` / `memory.index` / `memory.raw_fallbacks.*` / `memory.import.preview`，
§1.2 现状是「有实现无入口」），改用 `memory.get` 等新名，避免形成新遮蔽关系（§3.4-2 风险）。

| 方法 | 同步/异步 | 参数 → 返回 | 数据源 | 章 |
|---|---|---|---|---|
| `memory.search.hybrid` | sync | `{query, kind[], tier[], topK, rerank?}` → `{hits[{id,score,parts{rrf,recency,importance,frequency},source_ids}], retrieval_mode, engine, degraded?}` | ③/④ 新表 + vec0 | ④ |
| `memory.get` | sync | `{id}` → 行 + 链接 + 版本历史摘要 | `memory`/`memory_link`/`memory_version` | ③ |
| `memory.invalidate` | sync | `{id, reason, superseded_by?}` → tombstone 结果 | ⑥.1 SUPERSEDE | ⑥ |
| `memory.forget` | sync | `{id \| query, hard:true}` → 物理删计数 | ⑥.4 C4（唯一即时删除通道） | ⑥ |
| `memory.recall.history` | sync | `{session, limit}` → 召回批次列表（含 recallId/进上下文与否/token） | `memory_ledger`（现 `memory.candidate::recent_entries` 无 RPC，§1.7-1） | ⑥ |
| `memory.lifecycle.sweep` | **async** | `{dry_run?}` → 衰减/清理报告 | `promote::WriteGate::sweep`（现唯一调用在测试） | ⑥ |
| `memory.lifecycle.report` | sync | `{}` → 最近 N 次 `(候选/tombstone/物理删/依据分布)` | `memory_ledger` | ⑥ |
| `memory.lifecycle.maintain` | **async** | `{}` → `{skipped, capacity, sweep}`（库不存在时 `skipped:true` 且**不建库**；失败回 `MEMORY_MAINTENANCE_FAILED`） | `memory::maintenance::run_once`（`spawn_blocking` 包同步 sqlite）；常驻巡检由 `maintenance::spawn_periodic`（首轮延迟 300s、间隔 6h）承担 | ⑥（已接线生产） |
| `memory.distill.run` | **async** | `{trigger?}` → 本次蒸馏产物计数 | sleep-time 蒸馏（⑦.2） | ⑦ |
| `memory.distill.status` | sync | `{}` → 上次触发时间/待处理事件数/配额 | 同上 | ⑦ |
| `memory.proposal.list` | sync | `{state[]}` → 补丁提案（diff+evidence+confidence） | `memory_version(action='proposal')` | ⑦ |
| `memory.proposal.approve` / `.reject` / `.edit` | **async** | `{id, note?}` → 应用结果与新版本 | ⑦.4 闭环 | ⑦ |
| `memory.version.list` / `memory.version.rollback` | sync / **async** | `{scope}` / `{version_id}` | ⑦.4 版本表 | ⑦ |
| `kb.rebuild` | **async** | `{scope: stale_only\|all, dry_run?}` → 逐文档 `rebuilt/removed/unchanged/failed` + 耗时 | `KbSource::apply_changes`（现零生产调用） | ④ |
| `kb.drift.get` | sync | `{}` → checked/upToDate/needsRebuild/missing/last_ingest_at | `rebuild_required.json` + `store.stats` | ④ |
| `context.inspect` | sync | `{session, turn?}` → 段清单+token 占比+准入结论+挤掉记录+前缀操作+`cacheable_prefix_tokens/门槛`+缺口说明 | `AssemblyReport`+`context.status`+`memory.inject.last`（legacy 路径取不到时返回 `unavailable`+原因） | ⑤ |
| `cache.status`（**扩展不改语义**） | sync | 增 `reconcile{identity,residual,miss_by_class}`/`health{band,thresholds}`/`anomalies[]`/`net_saving`/`capability{model,write_mult,read_mult,ttl,dated}` | ⑤.3 | ⑤ |
| `cache.requests` | sync | `{session?, limit, only_anomalies?}` → 逐请求下钻（会话聚合借 OpenRouter Sessions 形态 [C-5]） | 同上 | ⑤ |
| `cache.evict` / `cache.clear` | sync | `{scope}` → 驱逐计数（现无任何缓存控制 RPC，§1.7-5） | `cache/mod.rs` | ⑤ |
| `runs.liveness.list` / `runs.liveness.get` | sync | `{session?, state[]?}` / `{run_id}` → 状态卡载荷 | `harness_runs` 增列 + `run_registry` 投影 | ⑧ |
| `runs.retry` / `runs.reassign` / `runs.terminate` / `runs.detach` / `runs.resume` | **async** | `{run_id, ...}` → 处置结果 + 台账 id | ⑧.4/⑧.5（动作类必须带证据 token，`check_action_evidence` 纪律） | ⑧ |
| `runs.selfcheck.report` | sync | `{}` → 主智能体自检结论 + 证据指针 | `agent.selfcheck` + ⑧.7 循环 | ⑧ |
| `capability.surface.get` | sync | `{}` → 能力 × 权限 × 成本 × 延迟 × 可靠性 × 证据 + `surface_version` | ⑨.2 | ⑨ |
| `capability.rules.list` | sync | `{}` → 生效路由规则（含来源与日期） | `model/router.rs` 规则表 | ⑨ |
| `capability.gap.list` | sync | `{}` → 能力缺口候选（`root_cause=capability_gap`） | ⑨.4/⑦.5 | ⑨ |

**每个方法 10 步（照抄 `audit-gateway-rpc.md` §3.1，实现时逐条打勾）**：域 handler →
`methods.rs` **字面量分派臂**（守卫只认 `"a.b" =>`，`if method==` 会被判幽灵，`:1410-1412` 注释）→
`protocol.rs SUPPORTED_METHODS` → `ASYNC_ONLY_METHODS`（若 async）→ 命中 PY 前缀才需 `RUST_OWNED`/`DUAL_IMPL_BASELINE`
二选一 → 族守卫测试（仿 r5 `:5186-5210` / governance `:5245-5268`）→ 事件四处同步（若需）→
前端 `rpc.ts` 类型/订阅 → 门禁对账。**sync 路径无需重复写臂**（§3.1 末注：`:4143` 自动到 `dispatch_rust`）。

### 10.2 事件追加清单

| 新事件（EventType 变体 → 线名） | 发射点 | 前端消费 | 补的缺口 |
|---|---|---|---|
| `RunLiveness` → `run_liveness` | ⑧.3 判定/迁移处、⑧.5 detach/reap | 状态卡（`BackgroundTaskTab`/任务轴） | 无「疑似卡住/已卡住/已恢复」事件 |
| `MemoryChanged` → `memory_changed` | ⑥.1 写/取代/失效/删除落地 | 记忆管理页免轮询 | §2.3-1「写入/验证/删除/导入落地静默」 |
| `MemoryInjected` → `memory_injected` | 主注入路径（现 `chat.rs:2560→:2789` 只写进程级槽，不发事件） | 上下文检查器实时 | §2.3-2「主注入路径在事件面不可见」 |
| `ContextAssembled` → `context_assembled` | ⑤.1c 组装完成（含安全阀回退原因） | 组装面板 | §2.3-3「只有压缩生命周期」 |
| `CacheReconcile` → `cache_reconcile` | ⑤.3 恒等式结算（残差非 0 或塌缩时发） | 缓存面板警告条 | §2.3-4 客户端缓存命中无事件 |
| `DistillProposal` → `distill_proposal` | ⑦.4 提案生成 | 审批卡 | 无提案事件 |
| `CapabilityGap` → `capability_gap` | ⑨.4 判定 | 缺口卡 | 无 |
| `MemoryRecall`（**扩展 payload**） | 现唯一发射点 `cross_project.rs:669` 且受 synapse 开关闸门 → 保留并补 `retrieval_mode`/`degraded`/`score_parts` | 已有订阅（`rpc.ts:1138`） | 不新增变体，只扩字段 |

机械成本（§2.3-5、§3.1-8）：`events/envelope.rs` 加变体 + `as_str` + `from_wire` + **往返测试表 `:858-909`**
（不进表就红；表外名字必须解析失败 `:901-909`）+ 发射点 publish + 前端 `RpcEventMap`（`rpc.ts:1111-1141`）加条目。
`session.event.*` 通配已覆盖，**`SUPPORTED_EVENTS` 无需逐名登记**（先例：BriefUpdated `envelope.rs:122-125`）。边界：该通配只覆盖 `session.event.*` 命名空间，不覆盖 `event.*` 其它前缀与侧车动态拼出的事件名。
`envelope.rs:39` 的「11 种全集」文档注释已过期（实为 29），新增后同步改为「以枚举体为准」而非再写死数字。

### 10.3 需主会话串行合并的点（并发会话热文件，改前先认领）

| 文件 | 为什么必须串行 | 建议批次 |
|---|---|---|
| `core/src/gateway/methods.rs`（5808 行） | 三张表 + 分派臂全在此；`git status` 显示本会话已 M（在途改动） | 每批一个 PR，臂与声明同 commit |
| `core/src/gateway/protocol.rs`（1342 行，SUPPORTED_METHODS ~470 名） | 守卫 `every_dispatch_arm_is_declared…`（`:1314`）源码扫描，漏声明即红 | 同上，与 methods.rs **同一批** |
| `core/src/events/envelope.rs` | 四处同步 + 往返测试表；本会话已 M | 事件单独一批 |
| `core/src/agent/stream_loop.rs`、`core/src/gateway/run_registry.rs` | 本会话工作区已 M（活性改造直接触及） | ⑧ 单独一批，先 rebase 再改 |
| `webui/src/types/rpc.ts`、`webui/src/locales/*.json`（7 个语言文件） | 上次合并 63 文件冲突中六个语言文件只能按键取并集（`docs/design/2026-12-02-three-surfaces-upgrade-plan.md` §3） | 词条与类型各一批，**先 core 后 webui** |
| `pyengine/.../scopes.py` | 仅当选侧车实现路线（本册默认 Rust 原生） | 不动 |

顺序裁决（§3.4）：**先 core（handler+臂+声明+守卫）→ 事件 → 后 webui（类型/订阅/面板）**；
webui 先加 `supportsMethod('memory.X')` 门控而 core 未声明会被守卫 1 立即判红。
每批合并后由主会话跑 `bash scripts/verify.sh --clean --all`（本册不跑，编译资源占用中）；
单项取证可用 `--core`（含 `audit_rpc_surface2.py`）+ `--webui`。

---

## ⑪ 分阶段施工计划与目标函数口径

### 11.1 目标函数口径（先定口径，再动代码；**不编指标**）

> 每条指标必须满足：① 分子/分母写死在本册；② 数据源字段已存在或在本册某章新建；③ 无样本时显式 `nosample`。
> **拿不到数据的指标不进面板、不进验收。**

| 指标 | 公式 | 数据源（字段已存在/新建） | 诚实规则 |
|---|---|---|---|
| **任务完成率** | `count(verdict='passed') / count(终态 run 除去用户主动取消)` | `harness_runs.verdict`、`error_code='cancelled'`（`ledger.rs:724-739` + ⑧.1a 增列） | `unverified` 计入分母、**不计入分子**（「跑完没验」不是完成） |
| **一次通过率（FPY）** | `count(verdict='passed' ∧ 无 retry ∧ 无 reassign ∧ 未进 stalled)` / `count(完成 run)` | `run_activity`（⑧.1a 新建 append-only） | 卡片级判定，不看模型自述 |
| **返工率** | `count(同 DispatchContract 哈希在 7d 窗口内被重开/改派)` / `count(分发数)` | `harness_runs.target` + 契约哈希（⑧.8 新列 `contract_hash`） | 同一用户显式改需求要排除（`actor='user'` 标注） |
| **遗漏** | ① 声明的 `expected_artifacts` 未落盘条数；② 用户同一纠正出现 ≥2 次而记忆无对应条目 | E3 文件证据 + `behavior.jsonl`（2699 行实测）+ `memory` 表 | ①类必须给路径级证据（`assert-deliverables` 同纪律） |
| **纠正** | 每会话用户纠正事件数（纠正句式 / `memory.forget` / `assistant.facts.delete`） | `behavior.jsonl` + `memory_ledger` | 记「纠正」不记「模型自认错误」——自评不作数（`trust.rs:5-8`） |
| **追问** | 每任务澄清轮次（`chat.clarify` 事件 + `state='blocked'` 计数） | 现成 `chat.clarify` 臂（`methods.rs:1413`）+ ⑧.1b | 追问 ≠ 失败：是返工的前置成本，单独看趋势 |
| **时延** | 端到端 `elapsed_ms` p50/p95；检索 p50/p95（④）；组装耗时 p95（⑤）；TTFT | `harness_runs.elapsed_ms`、新 `retrieval_timing`、`AssemblyRecord` | 三档分开报，不合成一个「平均数」 |
| **成本** | ① token：prompt/completion + 缓存净效果（`读节省 − 写溢价`，⑤.3）；② 写路径 LLM 调用数/记忆条（上限 ≤2/轮）；③ 嵌入调用数与耗时 | `usage.*` 8 个 RPC（`methods.rs:3451-3465`）、`memory_ledger`、`embedding_registry` | 写路径成本**回归即红**（调研A R5-④） |

**trace A/B 协议**：臂标识直接用 `harness_runs.trace_id`（已存在列，`ledger.rs:727`【证据】）——
A = 基线（逐字 + jieba FTS5、无三因子、无活性监管），B = 改造后；同一 eval 任务集（与 #31 共用题库）双跑，
报八指标差值 + 配对显著性检验（MemDelta 用 McNemar 的做法，调研B §5.1）。
**验收底线（P5）**：B 在①LongMemEval 风格中文抽样（≥50 题）②知识更新正确率 ③弃答率 ④写路径成本
四轴上**不劣于 A** 才允许合入；检索/重排改动另加 held-out 对比（调研B §1.5/§6.4）。

### 11.2 #27 · core 实现（含基准与迁移）

| 批 | 内容 | 依赖 | 阶段验收（可核对） |
|---|---|---|---|
| 27-A | `memory.db` 建库 + `memory`/`memory_link`/`memory_fts`(jieba)/`memory_trig`/版本表/台账表 + M0–M3 迁移 | ③④ | 迁移前后行数对账报告；≥20 条中文查询新旧命中差集可解释；**jieba 分词修复后中文 FTS 不再整句成单 token**（用 `sqlite.org` 规则反例做回归用例） |
| 27-B | vec0 + fastembed(bge-small-zh int8) + `embedding_registry` + 双路→RRF→可选 rerank + 三级降级 | 27-A | **本机实测** 10 万×512 合成库检索 p50/p95（裁决调研B §6.5 的 33ms vs 1.7s 矛盾，禁止引用任何一方当结论）；索引构建耗时与内存峰值落盘；无模型时 `retrieval_mode=fts-only` 生效且可见 |
| 27-C | 生命周期接线：自动写入解耦默认门、extract→保守 update、SUPERSEDE、`temporal.rs` 接持久化、`WriteGate::sweep` 接 idle、三因子进 rank | 27-A/B | 四轴评测跑通且 B≥A；`memory_tiered` 的「access_count 不进 rank」测试语义按 ADR 候选 6 更新；写路径调用数 ≤2/轮 有断言 |
| 27-D | 蒸馏闭环：轨迹接入（tool_ledger 启用写入）、sleep-time 触发器、三类产物、提案→审批→版本化→回滚 | 27-C | 189 条历史经验完成一次迁移且 `session_key/source_ids` 非空比例可报；`validated` 自动升格有证据链；profile 变更 100% 有 `memory_version` 行；边界：100% 仅限本项验收口径下的 profile 变更，不覆盖迁移脚本与手工改库 |
| 27-E | 活性监管：`harness_runs` 增列 + `run_activity`、六态状态机、心跳发射、卡住判定（含 `blocked` 豁免）、retry/reassign/terminate/detach/resume、重启 hydrate、自检循环 | 与 27-A~D 并行（不同文件面） | **模拟卡死标红恢复**通过（11.4）；孤儿进程被回收；等待用户不被标红（继承 `chat.rs:3160-3183` 教训的回归用例） |
| 27-F | 能力表面：`CapabilityCard` 增列、OmniWeights 接线、缺口显式声明、自撰写五环流程（含 `harness_evo` 删除或接线、`capabilities.rs:176/218` 兑现或改名） | 27-E | 每条 `latency/reliability` 都能指到真实观测行；未观测显 `null`；「无合适工具」在提示/台账里可查 |
| 27-G | RPC/事件面（⑩ 全清单，先 core 后 webui） | 各批 | [A]/[B] 保持 0；族守卫新增成套；`envelope.rs` 往返测试表覆盖新变体 |

### 11.3 #28 · UI 实现（三面板 + 状态卡合流）

| 面 | 内容 | 数据源 | 验收 |
|---|---|---|---|
| 记忆管理页 | Topics 式列表（kind/tier/importance/strength/valid 区间/来源指针/置信）、条目级编辑与失效、**Pause vs Reset 二分**、敏感类别默认不存 + 保存时通知、逐字导出、变更历史 diff | `memory.search.hybrid`/`memory.get`/`memory.lifecycle.report`/`memory.version.list` | 「删会话不删记忆」在 UI 明示（调研C §5.5）；无降级模式徽标不得出现「已记住」字样 |
| 上下文检查器 | 已加载切片 + token 占比 + 挤掉原因 + 引用回链 + 前缀冻结状态（SHA 前后）+「模型实际看到什么」逐字视图 | `context.inspect` + `prompt.contract.report` | 与 `memory.inject.last` 读数一致；取不到时显 `unavailable` + 原因 |
| 缓存面板 | 三把尺子保留 + 恒等式残差 + 健康三档 + 只列异常行 + 塌缩警告 + 净节省 + 指纹归因 + 逐请求下钻/会话聚合 | `cache.status`(扩展) + `cache.requests` | 残差非 0 必须可见；令牌原文永不出现 |
| 子代理状态卡 | chat 右侧面板任务轴新增 `liveness` 节点：六态徽章 + 心跳距今 + 已耗时 + 当前步骤 + 证据摘要 + 重试/改派/终止按钮 | `runs.liveness.list` + `session.event.run_liveness` | 与 `RightSidebar.vue:43-70`/`useChatSidebarPanels.ts:26-45`/`BackgroundTaskTab.vue:1-45` 合流，**不新建第二条数据通路**；窄屏收起规则沿用现有面板 |
| 能力表面 | 能力 × 权限 × 成本 × 延迟 × 可靠性 × 证据 表 + 缺口清单 + 自撰写审批卡 | `capability.surface.get`/`capability.gap.list`/提案 RPC | 未观测显「—」；审批卡必带 diff 与沙箱证据 |

跨端：mobile 侧只做 `/api/phone/progress` 的 `runs[]` 扩展（⑧.6），**不在本册承诺移动端记忆同步**——
现状两端记忆是两套不相通系统（`audit-ui.md` §0 跨端最大缺口、`phone/Rpc.kt:250-363` 无 memory.* 调用），
同步契约列为 ⑫ 待确认项。

### 11.4 统一验收剧本（模拟卡死标红恢复）

夹具四类 run（env 把阈值缩到 10s 便于确定性）：

1. **hang**：子代理起循环但零输出零文件零回执 → 期望 10s 黄、20s 红（`stalled`），卡片标红并给 `stall_reason`（哪几件静默）；
2. **有心跳无进展**：`run_heartbeat` 正常发、E2/E3/E4 全静默 → 期望同样判红（心跳不得洗白停滞，`run_registry.rs:148-152` 语义）；
3. **等待用户**：挂起审批 → 期望 `blocked` + 一次性告知，**永不标红**；
4. **进程已死**：kill 子进程 → 期望 `failed(crashed)` + 回收 + 不留孤儿。

随后**恢复路径**各跑一遍：重试（受 8.4 副作用红线约束）、改派（换席位/换模型）、断点续跑（从 checkpoint，
已完成工具结果不重放）、重启 hydrate（网关重启后卡片显示持久化状态且带「非实时」徽标）。
每条断言必须核对：`run_activity` 行数与状态序列、`audit.db` 哈希链、UI 截图三件套（与 #29 交付同批）。

### 11.5 基准交付（#29）

产物：八指标 before/after（A/B 同表）、四轴评测报告、检索 p50/p95 与索引构建耗时、命中率与净节省、
一次通过率与返工率、模拟卡死剧本录像/截图、改动归属清单。
**全部数字来自本次实测**，禁止沿用调研里的作者自测值（调研A §3-6、调研B §6.5、调研C §7-5 三处都独立警示同一件事）。

---

## ⑫ 剩余风险与待用户确认项

### 12.1 风险登记

| # | 风险 | 影响 | 缓解（写进 #27 契约） | 证据 |
|---|---|---|---|---|
| R-1 | **事件面全局广播**：每个已认证 WS 连接订阅 `**`，无会话/权限过滤；握手后 principal 硬编码 `isOwner:true` | 新增 `memory_changed` / `run_liveness` 若带正文，会把记忆内容与任务细节推给任意本机连接（设备令牌上 `/ws` 目前必被拒，故现网只有主令牌，但边界一旦 scope 化就漏） | **事件载荷最小化**：只发 id/状态/计数/指针，正文一律走 RPC 拉取；scope 化（`audit-gateway-rpc.md` §4.3 七处改动面）作为独立工单，不由本册偷偷带 | `server.rs:720`、`protocol.rs:1005-1008`、`auth.rs:217-226`【证据】 |
| R-2 | **sqlite-vec pre-v1 + 单人核心、近 6 个月 push 放缓** | API 变更、上游停更 | 锁 0.1.9；vendored C 源可自维护；vec0 加载失败自动 L-fts 不阻塞 | 调研B §2.1/§2.5/§6.5 |
| R-3 | **ort 2.0 长期 RC（无稳定版）** | 嵌入运行时供应链 | 锁 rc.15 + fastembed 7.x 稳定版兜底；加载失败即降级 | 调研B §3.3/§6.5 |
| R-4 | **模型分发**：本机 `huggingface.co` 直连被阻断 | 首启无法嵌入 | 安装包捆绑 int8 ONNX（几十 MB 级）或本地目录/镜像端点配置；**首启不依赖网络** | 调研B §3.1 模型卡说明/§6.3 末 |
| R-5 | **基准数字互相矛盾**（作者基准 33ms@1M×128 vs 第三方 sqlite-vec p50 1.7s） | 选错栈或误判性能 | **本机实测是唯一裁决**；10 万×512 p50/p95 为 27-B 硬验收项 | 调研B §2.3 方法学警示 |
| R-6 | **复杂记忆管线可能不如逐字基线**（MemDelta/审计多次证伪） | 白付成本、还降质 | 四轴 + held-out「不劣于基线」门禁；写路径成本回归即红；默认规则门控 | 调研A R5、调研B §5.1 |
| R-7 | **中文标注集不存在**（`jieba-BM25 vs bge-small-zh` 在记忆轴无公开基准） | 验收无尺子 | #29 前自建 LongMemEval 式中文抽样（≥50 题），与 #31 eval 集**共用题库**，不做两套 | 调研A §3-4、调研B §5.2-1/§6.5 |
| R-8 | **读路径写副作用回归**（tiered 三因子曾因 touch 污染稳定性被推翻） | 排序不可复现、测试抖动 | ⑥.2 异步批量 flush + 两条新测试（touch 前排序确定 / touch 后单调可控） | `memory/tiered.rs:7-13,811-830`【证据】 |
| R-9 | **4GB 显存争抢**（bge-m3 fp16 ≈1.1GB + reranker ≈0.56GB 与本地 LLM 共驻） | 嵌入/重排把主对话挤崩 | 默认 CPU int8 不占显存；GPU 档做显存预算调度；rerank 默认关 | 调研B §3.2/§6.5 |
| R-10 | **灰度转默认的风险**：prompt contract 当前默认关，转默认后安全阀必须真能回退 | 主链路组装异常 | 保留四安全阀（组装超时/白名单外前缀操作/Required 不可用/连续 diff 异常）与 `hash(session)%100` 分桶；回退原因落台账 | `gateway/prompt_experiment.rs:1-12,80-112`【证据】 |
| R-11 | **tool_ledger 启用写入带来的体量与留存问题**（现 0 行；`result_digest`/`artifacts_json` 若含正文则体积与隐私双爆） | 库膨胀、敏感外泄 | 只存 digest + 指针，不存正文；保留期与清理走 tombstone；启用范围先限动作类工具 | `tools/reliability.rs:557-584`【证据】 |
| R-12 | **并行会话抢同一批热文件**（`methods.rs`/`protocol.rs`/`envelope.rs`/`stream_loop.rs`/`run_registry.rs` 工作区已 M） | 冲突与互相覆盖 | ⑩.3 串行合并点 + 独立 `CARGO_TARGET_DIR`（契约 R9 纪律）+ 每批认领登记 | `git status` 本会话快照 |
| R-13 | **「Live 版本」无执行器却宣称 Real**（selfevolve 止于台账；`capabilities.rs:176/218` 失实；`harness_evo` 未编入 crate） | 伪完成、契约债 | 27-F 三选一硬要求：**补执行器 / 撤宣称 / 删死代码**，不允许第三种 | `harness/meta.rs:1182-1222`、`core/src/lib.rs:60`【证据】 |
| R-14 | **指标口径与 #31 分叉** | 两套数字互相打脸 | 八指标定义以本册 11.1 为单一事实源，#31 复用；差异必须先改文档再改代码 | 本册 + 工单 #31 在途 |

### 12.2 ADR 候选清单（本文自定义、需正式记 ADR）

| 号 | 决策点 | 本文默认方案 | 章 |
|---|---|---|---|
| ADR-1 | 「SQLite 单库」边界 | 记忆域内单库同事务（`memory.db`）；监管台账留 `harness.db`，跨库靠 run_id 逻辑外键 | ③.1 |
| ADR-2 | 旧表退役节奏 | `long_term` 先并入；`tiered` 的 cluster/flyhash 保留为副索引不并入；三个 recall JSON 并入后文件只读留一个版本周期 | ③.4 |
| ADR-3 | **过期清理 × 知识更新交互语义**（调研明示无来源） | C1 失效即冻结衰减 · C2 三条件清理候选 · C3 被取代 fact 长期保留 · C4 tombstone vs 用户硬删双通道 · C5 更新赢清理让路 · C6 容量与时间闸门分离 · C7 清理报告可核对 | ⑥.4 |
| ADR-4 | 记忆权重可配置面 | #27 只落只读常量表 + RPC 可观测；可写面待标注集就绪 | ④.2 |
| ADR-5 | 观测面命名 | 不新增 `cache.stats`（扩 `cache.status` 子对象）；新增 `context.inspect`；新增 `cache.requests/evict/clear` | ⑤.4 |
| ADR-6 | 频率进 rank 与测试语义改写 | 访问计数异步 flush，改「钉死不进 rank」为「touch 前排序确定 + touch 后单调可控」 | ⑥.2 |
| ADR-7 | 治理降级可否回升 | 保持**永不回升**，用频率抗衰减替代回升 | ⑥.4 |
| ADR-8 | 蒸馏闭环形态（无产品先例） | 提案（diff+证据+置信）→ 用户审批 → 版本化 → 可回滚，绝不自动应用 | ⑦.4 |
| ADR-9 | 六态状态机 | `queued/running/stalled/blocked/failed/succeeded`，且 **state（活性）与 verdict（达成）两轴分离** | ⑧.1 |
| ADR-10 | 进程活性探测实现 | 待定（轻量系统信息库 vs Windows API 直调），先按 E2/E3/E4 三件判定，E1 缺位时显 `unknown` | ⑧.2 |
| ADR-11 | 整任务重放 | 补齐 checkpoint 载荷让 replay 真能跑，**或**诚实保留 `TASK_REPLAY_UNSUPPORTED` 并改名 `checkpoint.report`；禁止中间态 | ⑧.5 |
| ADR-12 | DispatchContract 第七字段 `report` | 必填（派生默认会让回报格式变隐式约定，是返工源头） | ⑧.8 |
| ADR-13 | 冷启动可靠性取值 | `null` + 「未观测」，路由用 UCB 乐观项，不引入人为先验 | ⑨.2 |
| ADR-14 | 「无合适工具」出口 | 三处出口（提示 NO_CAPABILITY 段 / UI 缺口卡 / `capability_gap` 提案）同批落地 | ⑨.4 |

### 12.3 待用户确认项

| # | 需要拍板的事 | 选项与本文建议 |
|---|---|---|
| Q1 | 自动写入是否**默认开**（现状默认休眠，`chat.rs:2603-2610`+`config.rs:259`） | 建议：规则门控 L0 默认开、LLM 抽取 L1 默认开但走 cheap 档、UI 显示 provenance |
| Q2 | 记忆条目是否包含敏感类别（健康/宗教/政治/性别认同等） | 建议照 Claude 形态：**默认不存**，opt-in 后每次保存通知（调研C [C-30]） |
| Q3 | 蒸馏提案的审批粒度：逐条审批 / 批量审批 / 「低风险自动应用」白名单 | 建议：逐条起步，观察 2 周后再谈白名单；**不做无证据的自动应用** |
| Q4 | `cache.status` 扩展 vs 独立 `cache.stats` 轮询端点（#28 UI 可能希望后者） | 建议扩展；若 UI 明确要独立端点，再定（ADR-5） |
| Q5 | 六态命名与颜色语义（尤其 `blocked` 是否独立色、`stalled` 黄/红是否合并显示） | 建议：`stalled` 内部两档但 UI 合并为「卡住」红，`blocked` 中性色不告警 |
| Q6 | 卡住阈值默认值（90/180s、工具 learned×1/×1.5、后台 120s）与是否允许会话级覆盖 | 建议：全局默认 + 会话覆盖 + 测试 env 缩短（11.4 剧本） |
| Q7 | `detach`（脱离托管）是否需要用户显式授权，还是子任务声明即可 | 建议：默认父回合结束即取消，**显式声明 + UI 可见**才可 detach，避免孤儿堆积 |
| Q8 | tool_ledger 从「0 行」转为默认写入：启用范围与保留期 | 建议：先动作类工具 + 30 天保留 + 只存 digest/指针 |
| Q9 | mobile 记忆同步是否纳入本轮（#28/#29） | 建议：**不纳入**，本轮只做进度 `runs[]`；同步契约单开工单（现状两端记忆互不可见） |
| Q10 | 旧数据迁移是否需要在 UI 里给用户「已导入 N 条 / 差集清单」的确认步骤 | 建议：需要（导入即改写用户长期记忆资产，静默迁移违反 P7） |
| Q11 | `/ws` 事件最小化是否会削弱现有前端（`session.event.*` 现收全量） | 需与主会话确认：改动只影响**新增**事件，不动既有帧 |
| Q12 | 撤下 `domain/capabilities.rs:176/218` 失实宣称的对外口径（官网/README 是否同步） | 建议：同批改，否则触发 `check-capability-claims` 类门禁 |

### 12.4 本册明确不做（避免被误读为范围）

- 不写代码、不改 locales/scripts、不跑 cargo/npm/verify.sh、不做 git 写操作（工单约束）；
- 不做 Neo4j/Graphiti 图栈、ANN、KG+PPR、云嵌入/云记忆、vLLM/SGLang 本机默认栈（P4 + 调研裁决）；
- 不做设备令牌 scope 化与 `/ws` 鉴权重设计（只登记为 R-1 关联工单）；
- 不做跨端记忆同步契约（Q9）；
- 不给「效果一定提升」的承诺——本册只给**可核对的判定口径与门禁**，数字留给 #29 实测。
