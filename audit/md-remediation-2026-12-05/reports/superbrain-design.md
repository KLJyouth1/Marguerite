# 超脑经验回流 + 桌面胶囊化 · 资产盘点与设计证据报告

- 任务：为「超脑经验回流 + 桌面可视化/胶囊化」做**只读**设计调研，产出设计稿。
- 日期：2026-12-05
- 变动边界：**只新建 2 个文件** ——
  1. 设计稿 [`docs/design/2026-12-05-superbrain-feedback-and-capsule-ui.md`](../../../docs/design/2026-12-05-superbrain-feedback-and-capsule-ui.md)
  2. 本报告
  **未改动任何代码 / 配置 / 脚本 / 测试 / 既有文档**；未执行 `git checkout/restore/stash/clean`；未运行构建或测试。
- 判断口径：**只写读到的**。行号来自 `read` 工具或 `Select-String`（两者在本仓已交叉验证一致）；
  文件行数来自 `Get-Content | Measure-Object -Line`，仅作规模参考。
  ⚠️ 本次实测发现 `Get-Content -TotalCount N` 在含特定换行的文件上会与真实行号错位，**本文与设计稿的行号一律不使用该方法**。

---

## 0. 交付物与自检

| 项 | 结果 |
|---|---|
| 新建文件数 | 2（均为新文件，无覆盖） |
| 代码/配置改动 | 0 |
| 设计稿段落完整性 | A/B/C/D/E 五段齐全，另加风险与不做清单 |
| 每设计点是否标了「复用代码」或「缺口」 | 是（设计稿 §1.2/§2.3/§3.2/§4.2 均为双列表） |
| 与「愿望路线图」去重 | 是（设计稿 §0.3 + 本报告 §4） |
| 是否编译/运行 | **否**（本报告 §5 风险 1 明示） |

---

## 1. 盘点方法

| 手段 | 用途 |
|---|---|
| `Get-ChildItem` 逐层列目录 | 建立模块地图（`core/src` 下 68 个子目录、`webui/src` 下 17 个子目录） |
| `Select-String -Pattern '^(pub (struct|enum|fn|trait|const)|//! )'` | 抽公开 API 面与模块文档，避免逐文件通读 |
| `read`（offset/limit） | 读关键结构体与状态机（`meta.rs` 的判据、`experience.rs` 的 DDL、`storage.py` 的 CAS 上传） |
| 全仓 grep `telemetry` / `decision_reuse` / `pending_daily_usage` | 判定「有没有消费方」（缺口判定的主要依据） |

**scope**：整个仓库。9 类点名资产全部覆盖（§2），另补 5 类未点名但设计必须依赖的资产（§2.10）。

---

## 2. 资产盘点（9 类点名 + 5 类补充）

成熟度三档：**可用**（有实现 + 有测试/契约）/ **半成品**（有实现但缺一段）/ **缺口**（只有设计或只有一半）。

### 2.1 经验（experience）

| 资产 | 位置 | 成熟度 |
|---|---|---|
| 三类形态枚举 `Pitfall/Decision/Pattern` | [`core/src/memory/experience.rs:32`](../../../core/src/memory/experience.rs) | 可用 |
| `Experience` 结构（16 字段） | `experience.rs:61` | 可用 |
| 治理元数据 `ExperienceMeta`（source/actor/confidence/status/session_key） | `experience.rs:103` | 可用 |
| 幂等作用域 `ExperienceScope{signature, agent_id}` | `experience.rs:149` | 可用 |
| SQLite 台账 + 向量索引（惰性、`data_version` 失效检测） | `experience.rs:155` / `:186` / `:199`（DDL） | 可用 |
| 软删 `delete_ids` + `count_deleted` | `:781` / `:805` | 可用 |
| 按 bot 作用域检索 `search_scoped` | `:524` | 可用 |
| 自进化编排 `SelfEvolution`（consolidate + recall） | `:944` / `:957` / `:983` | 可用 |
| 旧库迁移 `migrate_legacy_experience_db` | `:888` | 可用 |
| **成功/纠正两类判据** | — | **缺口**（只有失败侧，在 `meta.rs`） |
| **行版本 / 保留期 / 上传状态 / 来源分类** | — | **缺口**（8 列，见设计稿 §1.2） |
| **按 kind 分桶配额** | — | **缺口**（现为全局 `MAX_EXPERIENCE_ROWS=1000`，`:24`，裁剪策略「最旧+未验证优先」，`:22-24`） |

规模：`experience.rs` 1708 行。

### 2.2 决策复用（harness/decision_reuse）

| 资产 | 位置 | 成熟度 |
|---|---|---|
| `Observation`（运行时观测，含 `model_identity`） | [`core/src/harness/decision_reuse.rs:69`](../../../core/src/harness/decision_reuse.rs) | 可用 |
| `GuardCandidate` / `GuardStore`（fail-closed 契约） | `:118` / `:135` | 可用（`GuardStore` 的生产适配器**未落地**，`:128-135` 注释自承「needs one new SELECT ... wiring step, not this batch」） |
| `GuardAuditEntry` + `AuditSink`（审计不得让复用路径失败） | `:147` / `:184`；`NoopAuditSink` `:190` | 可用 |
| `NativeDispatcher`（复用必须走原生 dispatch 入口） | `:204` | **半成品**（`:199-201` 注释：适配器「does not exist yet」，需先给 `tool_cycle.rs` 加 `pub(crate)` 包装） |
| `DecisionReuseController`（GDR layer1 + CCS layer2） | `:244` | 可用 |
| `EdgAssetRecord` / `AssetRiskClass` / `AssetVerificationStatus` | `:403` / `:437` / `:484` | 可用 |
| 编译态 spec 的 TTL 与置信度下限 | `:57`（600s）/ `:60`（0.95） | 可用 |
| guard 契约 SQL/Schema | `docs/design/guard-contract-v1.sql`（5527B）、`guard-contract-v2.sql`（6764B）、对应 schema.json | 可用 |

规模：`decision_reuse.rs` 1058 行 / 44747 B。

**对设计的意义**：它的「每次复用一条审计、审计绝不阻断复用」是本稿 §3.4 审计面的范式来源；
但**不复用它的存储**（它是 decision 级、本稿是 experience 级聚合）。

### 2.3 记忆：8 层 + 突触

| 资产 | 位置 | 成熟度 |
|---|---|---|
| 9 层定义（7 记忆 + 1 知识 + 1 经验），含「与代码的对应关系」表 | [`core/src/memory/layers.rs:14-26`](../../../core/src/memory/layers.rs) | 可用 |
| `FLOOR_ORDER[9]`（UI 与文档的公共契约） | `:44` | 可用 |
| `LOCKED_FLOORS=["sensory"]` + `lock_reason` | `:58` / `:65` | 可用 |
| `LayerSwitches`（8 个持久化开关）/ `ResolvedLayers` | `:76` / `:120` | 可用 |
| `floor_meta`（中文名/说明集中，避免前端硬编码） | `:190` | 可用 |
| `memory.layers.switches.get/set`（未知 id 直接拒绝） | `:232` / `:265` | 可用 |
| 突触图 `SynapseGraph`（Hebbian、确定性、无时钟、衰减） | [`core/src/memory/synapse.rs:76`](../../../core/src/memory/synapse.rs) | 可用（`:3-16` 有「不是神经网络」的诚实边界） |
| 6 层联邦编排 `FederatedMemory` / `RecallMode` / `FederatedStats` | [`core/src/memory/federated.rs:151`](../../../core/src/memory/federated.rs) | 可用 |
| 治理（来源/取代/只降级遗忘，feature-gated） | [`core/src/memory/governance.rs`](../../../core/src/memory/governance.rs) `:38`(env) / `:91`(Confidence) / `:133`(Provenance) / `:271`(down_rank) / `:384`(audit_rows) | 可用（默认**关**，`:178 feature_enabled`） |
| 行为台账 `BehaviorEvent` / `record_behavior` / summary | [`core/src/memory/behavior.rs:36`](../../../core/src/memory/behavior.rs) / `:206` / `:310` | 可用 |
| 层状态 RPC 聚合（8 层 + 各自 count） | [`core/src/memory/gateway.rs:356-363`](../../../core/src/memory/gateway.rs) | 可用 |
| **记忆地貌可视化** | `webui/src/views/BrainView.vue`（422 行） | **半成品**（Φ 横幅 / 八维情感 / 本地资产，**不是** 8 层×命中×突触的地貌图；该图在「愿望路线图」P0-4 才排期） |

**关键发现（对 C 段至关重要）**：`memory/governance.rs` 的「遗忘」是**只降级不删除**（`:15-16`），
而用户要求的「可删除」是 `experience.rs:781` 的**软删**。两套语义不同，设计稿 §3.3 已分开写。

### 2.4 harness_evo

| 资产 | 位置 | 成熟度 |
|---|---|---|
| 判优权重常量（成功 1000 / 错误 100 / 步 2 / token 0.01 / 墙钟 0.001） | [`core/src/harness_evo/mod.rs:16-24`](../../../core/src/harness_evo/mod.rs) | 可用 |
| `HarnessVersion` / `Candidate` / `ProposalSource` | `:41` / `:89` / `:84` | 可用 |
| 探针 `ProbeTask` / `ProbeExecutor` / `ProbePair` | `:271` / `:276` / `:265` | **半成品**（`:3` 自承「当前探针只使用确定性假 provider，仅证明机制，不构成效果证据」；`:12` 有 `PROVIDER_DISCLAIMER` 常量） |
| 判优 `Reviewer` / `Decision` / `RejectionReason` / `AbortReason` / `compose` | `:373` / `:380` / `:389` / `:400` / `:413` | 可用 |
| 预算 `Budget` + 审计 `AuditEntry` | `:455` / `:472` | 可用 |
| 落盘 `HarnessStore`（历史 + 回滚） | `:480` | 可用 |
| 编排 `EvolutionEngine` / `RunReport` | `:688` / `:683` | 可用 |
| `sha256_hex`（零依赖哈希） | `:1176` | 可用 |

规模：1076 行。

**对设计的意义**：本稿的 L3 签名哈希直接复用 `sha256_hex`（`:1176`）；
但**不用** `harness_evo` 的判优链做超脑校准——它的探针是假 provider（`:3`），拿它判"改进有效"就是拿假证据做真决定。

### 2.5 gateway / audit

| 资产 | 位置 | 成熟度 |
|---|---|---|
| 元智能体 RPC 门面（9 方法 + 写入列语义表） | [`core/src/gateway/selfevolve.rs:6-14`](../../../core/src/gateway/selfevolve.rs) / `:32`(dispatch) | 可用 |
| `selfevolve.sweep`（监控→诊断→规划→登记，无候选评估） | `:168` | 可用 |
| `selfevolve.cycle`（需**真实回放**的基线/候选，缺则拒绝） | `:182`；`:183-185` 注释「本函数不臆造评分」 | 可用 |
| `approve` / `reject` / `promote` / `rollback` | `:228` / `:242` / `:256` / `:276` | 可用 |
| **审计存储**：append-only SQLite + SHA-256 哈希链 | [`core/src/audit_store/mod.rs:10`](../../../core/src/audit_store/mod.rs)（`GENESIS_HASH`）/ `:19` `AuditRecord` / `:59` `AuditStore` | 可用 |
| 审计导出 / 气隙 | `audit_store/export.rs` / `airgap.rs` | 可用 |
| 提示词实验（A/B） | `gateway/prompt_experiment.rs`（947 行） | 可用（本次未细读，**未核实**其与 `selfevolve` 的边界） |
| 会话洞察 / 时间线 / 变更 | `gateway/sessions_insights.rs` / `session_timeline.rs` / `session_changes.rs` | 可用（未细读） |
| **audit_store 与 experience/meta 的接线** | — | **缺口**（三者各自独立，无共同哈希链） |

### 2.6 kb

| 资产 | 位置 | 成熟度 |
|---|---|---|
| 分层：L0 证据 → L1 编译页 → L2 图谱 → L3 索引 → L4 技能 | [`core/src/kb/knowledge_card.rs:1-11`](../../../core/src/kb/knowledge_card.rs) | 可用 |
| `KnowledgeCard`（id/title/scope/claims[]/evidence[]/supersedes/updated_at/confidence） | `:53` | 可用 |
| 七类 Lint（断链/重复实体/无证据断言/过期页/矛盾 claims/孤立页/未引用产物） | `:124`(LintKind) / `:168`(lint_cards) | 可用 |
| 显式 supersede（不覆盖，旧卡保留） | `:309` | 可用 |
| 渲染 `render_markdown` | `:343` | 可用 |
| 混合检索 / 融合 / 去噪 / 重建 / wiki | `kb/hybrid.rs` / `fusion.rs` / `denoiser.rs` / `rebuild.rs` / `wiki.rs` | 可用 |

规模：`knowledge_card.rs` 428 行。

**对设计的意义**：`KnowledgeCard` 的 `evidence[]` + `supersedes` + `confidence` 是**本稿经验模型字段的现成范本**
（设计稿 §1.2 的 `evidence_refs` / `superseded_by` 直接对齐它），避免为经验再造一套卡片语义。

### 2.7 usage

| 资产 | 位置 | 成熟度 |
|---|---|---|
| `UsageAttribution`（run 级 token 归因结构） | [`core/src/usage/attribution.rs:10`](../../../core/src/usage/attribution.rs) | 可用（154 行；`:2` 明示「只负责一次运行范围内的结构化 token 计量，不负责持久化或 provider 接入」） |
| `AttributionError` | `:54` | 可用 |
| 活计数器 / 查询服务 | `usage/live_counters.rs` / `query_service.rs` | 可用（未细读） |
| pyengine 侧用量账本 | `pyengine/migrations/V021__usage_ledger.py`、`V022__telemetry_daily_usage.py`、`V023__router_deployment_telemetry.py`、`V024__usage_native_billing_receipts.py` | 可用 |
| 服务端用量事件（明细 + 幂等 + 只读汇总） | [`server/app/multitenant/usage_events.py`](../../../server/app/multitenant/usage_events.py) `:74`(classify) / `:115`(normalize_event) / `:194`(find_request_replay) / `:204`(insert_event) | 可用 |

**关键发现**：`usage_events.py:194 find_request_replay` 是**服务端已实现的幂等重放检测**——
本稿 §2.2 的「幂等」不变量在服务端有现成先例，不用从零设计。

### 2.8 pyengine 存储与遥测

| 资产 | 位置 | 成熟度 |
|---|---|---|
| 「无内容」日聚合表（**只有计数**，含 `uploaded_at`） | [`pyengine/migrations/V022__telemetry_daily_usage.py:10`](../../../pyengine/migrations/V022__telemetry_daily_usage.py)（文档串 `:1` 明示 content-free） | 可用 |
| 聚合写入（UPSERT，`uploaded_at=NULL` 复位） | [`pyengine/src/opensquilla/session/storage.py:1904`](../../../pyengine/src/opensquilla/session/storage.py) | 可用 |
| 待传查询（`day < ? AND uploaded_at IS NULL`） | `storage.py:1931` | 可用 |
| **CAS 标记已传**（`WHERE day=? AND conversation_turns=?`） | `storage.py:1945-1963` | 可用 |
| 上传协程（封闭日 + Idempotency-Key + 隐私热重载中途 break） | [`pyengine/src/opensquilla/observability/usage_telemetry.py:95`](../../../pyengine/src/opensquilla/observability/usage_telemetry.py) | 可用 |
| 轮询 loop（启动即传，之后每小时） | `usage_telemetry.py:151` | 可用 |
| payload 构造（8 字段，全计数） | `usage_telemetry.py:169-189` | 可用 |
| HMAC 幂等键 `_daily_event_id` | `usage_telemetry.py:192` | 可用 |
| 隐私开关 / 跳过原因 / install id | [`install_telemetry.py:279`](../../../pyengine/src/opensquilla/observability/install_telemetry.py) / `:251` / `:37`(ENV) / `:48-50`(install id 派生源) | 可用 |
| `PrivacyConfig` | `pyengine/src/opensquilla/gateway/config.py`（经 `agent_config.py:106` 引用） | 可用 |
| **Rust 侧的遥测/回流** | — | **缺口**（全仓 grep `telemetry` 在 `core/src` **0 命中**） |
| **经验（而非计数）的回流通道** | — | **缺口** |

**这一节是本稿 B 段最重要的复用来源**：四件套（封闭日 / HMAC 幂等键 / CAS 标记 / 热重载中途止）已经在跑，
本稿是「照着它再开一条同构的通道」，不是发明新机制。

### 2.9 webui Code 模式组件

| 资产 | 位置 | 成熟度 |
|---|---|---|
| Code 工作台外壳 | [`webui/src/components/marguerite/CodingWorkspace.vue:20`](../../../webui/src/components/marguerite/CodingWorkspace.vue)（`data-testid="coding-workspace"`） | 可用 |
| 项目切换器 | `:31` / `:46`(当前目录) | 可用 |
| 构建状态一行 + 详情折叠 | `:61` / `:70` | 可用 |
| 构建目标卡（select/reprobe/build 三动作） | `:78` / `:130` / `:140` / `:150` | 可用 |
| 工具链探测错误/时间 | `:184` / `:185` | 可用 |
| 文件树 / 编辑器 / 运行面板 | `:191` / `:217` / `:231` | 可用 |
| **Run / Test 按钮** | `:241` / `:244` | **半成品**（`disabled`；`:237-240` 注释：点下去只发本地事件，无真实执行） |
| 结构化测试结果（粘贴/终端行解析） | `:263` / `:275` / `:276` | 可用 |
| 审批卡（含「总是允许」） | `:288` / `:297` / `:302` / `:303` | 可用 |
| **操作胶囊** | `:309`（`data-testid="op-capsule"`，浮层不挤内容 `:307-308`） | 可用 |
| 终端面板（折叠） | `:316` / `:322` / `:337` | 可用 |
| 协作方舟只读面板 | `:350`（`ArkPanel`） | 可用 |
| 编码工作台桥（16KB） | `webui/src/components/coding/codingWorkspaceBridge.ts` | 可用（未细读） |
| 四模式壳 | `webui/src/components/marguerite/ModesView.vue`（846 行） | **半成品**（`coding` 路由可达但 Run/Test 未通） |
| 路由 | [`webui/src/router/sharedRoutes.ts:183`](../../../webui/src/router/sharedRoutes.ts)（`/modes/:mode?`，非法值回落视频） | 可用 |
| `ModeKind` 枚举 | [`core/src/mode/mod.rs:122`](../../../core/src/mode/mod.rs) —— **只有 5 个**（`Plan/Agent/Ensemble/Bloom/OmniTranscend`） | 可用（**没有** coding 变体，与「愿望路线图」§5.2 一致） |

### 2.10 对话页与胶囊（点名之外的必读）

| 资产 | 位置 | 成熟度 |
|---|---|---|
| 对话页外壳（v2 表面） | [`webui/src/views/ChatView.vue:1`](../../../webui/src/views/ChatView.vue)（5420 行） | 可用 |
| 状态行（三件合并：证据条 + 文件/会话计数 + 回合账本） | `:798-838` | 可用 |
| 状态行压力 pill（含 `title`+`aria-label`） | `:806-812` | 可用 |
| 回合预算 | `:92` | 可用 |
| 压缩事件 | `:410` | 可用 |
| 用量条 / 降级提示 | `:964` / `:974` | 可用 |
| 助手消息（答案第一视觉块） | [`webui/src/components/chat/AssistantMessage.vue:75`](../../../webui/src/components/chat/AssistantMessage.vue)（67.5KB） | 可用 |
| 溯源条 / 摘要 / 截断提示 / 文件变更 / 回执 / footer | `:43` / `:206` / `:230` / `:250` / `:256` / `:267` | 可用 |
| 逐字元信息弹层（模型/费用/token/缓存） | `:300-318` | 可用 |
| 回执行（默认折叠，`aria-expanded` 由 `:16` toggle 驱动） | [`DeliveryReceiptCard.vue:9`](../../../webui/src/components/chat/DeliveryReceiptCard.vue) | 可用 |
| 计划卡（`:32` 折叠钮；折叠后仍占 220px） | [`PlanCard.vue:32`](../../../webui/src/components/chat/PlanCard.vue) | **半成品**（折叠 ≠ 一行） |
| 编排卡 / 活动折叠 / 活动时间线 / 工具时间线 | `OrchestrationRunCard.vue` / `ActivityDisclosure.vue` / `AssistantActivityTimeline.vue` / `ToolCallTimeline.vue`（1738B） | 可用（四套头部实现，见「愿望路线图」§3.8） |
| 上下文压力 chip / 缓存条 | `ChatContextPressureChip.vue` / `CacheStrip.vue` | 可用 |

### 2.11 设计 tokens / 主题 / 门禁（点名之外但 D 段必需）

| 资产 | 位置 | 成熟度 |
|---|---|---|
| L1 语义角色契约（24 个 required + 34 个 derivedOptional） | [`webui/src/themes/contract.json`](../../../webui/src/themes/contract.json)（version 2） | 可用 |
| 主题 token 的 glob 注入（删一个 `tokens.css` 即同时失去可选与生效） | `webui/src/themes/tokens.ts` | 可用 |
| 17 个值主题目录 | `webui/src/themes/{dark,light,arctic,crt-green,editor-mint,ember,ink,liquid-glass,macaron,marguerite-night,miami,out-of-register,studio-amber,synthwave,task-ink,terminal,vapor}/` | 可用 |
| 胶囊 + 状态点 + 运动文法（**本稿的核心复用**） | [`webui/src/styles/attention-system.css:60`](../../../webui/src/styles/attention-system.css)(`.attn-pill`) / `:112`(`.attn-dot`) / `:281`(keyframes) / `:13-21`(纪律注释) | 可用 |
| 控制台原语（状态 pill / 分段选择器 / 32px 命中区） | `webui/src/styles/control-visual-system.css` `:288` / `:466` / `:1006` | 可用 |
| 对话表面 v2 / 对话页样式 / 阅读列契约 | `chat-surface-v2.css`（28KB）/ `chat-view.css`（37KB）/ `chat-reading-column.contract.test.ts` | 可用 |
| 运动词汇（4 cue + recipes + counts→cue） | [`webui/src/composables/ui/motionGrammar.ts:37`](../../../webui/src/composables/ui/motionGrammar.ts) | 可用 |
| **设计权威门禁**（9 项指标，基线只许变好） | [`scripts/check-design-authority.py`](../../../scripts/check-design-authority.py) `:73`(`spacing_token_coverage_pct` cap 70) / `:75`(`font_size_levels` cap 8) / `:85`(`motion_over_limit` cap **0**) / `:89`(`breakpoint_distinct` cap 4) | 可用（支持 `--write-baseline` / `--strict` / `--list`） |
| webui 三条 CSS 门禁 | `webui/scripts/check-webui-motion.mjs` / `check-webui-radius.mjs` / `check-webui-colors.mjs` | 可用（motion 门禁禁裸 `ms/s` 与裸 `ease`，允许 `/* motion-allow: why */` 逃生） |
| 主题契约/差异化/跨表面 token 门禁 | `check-theme-contract.mjs` / `check-theme-differentiation.mjs` / `check-cross-surface-tokens.mjs` / `check-tokens-sync.mjs` | 可用 |
| 生成式 UI（`Widget` 枚举 + 强类型 + 先 validate） | [`core/src/genui/widget.rs:120`](../../../core/src/genui/widget.rs) / `genui/mod.rs:9`(安全纪律) / `genui/render.rs`(355 行) | **半成品**（渲染器只对 **Ratatui**；webui 侧 grep 无实质消费方） |
| 超脑控制面 UI | [`webui/src/views/EvolveView.vue`](../../../webui/src/views/EvolveView.vue)（399 行）`:92-171` 接 `selfevolve.*` 九方法 | 可用 |
| 共享大脑视图 | `webui/src/views/BrainView.vue`（422 行） | 半成品（见 §2.3 末） |

---

## 3. 缺口清单（编号 · 影响 · 设计稿对应段）

| # | 缺口 | 影响 | 设计稿落点 |
|---|---|---|---|
| G1 | 经验无「成功 / 纠正」判据 | 用户要求 1（做对了要记下来）无法实现 | §1.1、P0-2 |
| G2 | 经验表缺 8 列（`schema_version`/`evidence_refs`/`provenance_class`/`sync_state`/`redaction`/`retention_until`/`origin_version`/`superseded_by`） | 回流无状态机、无保留期、无法追溯 | §1.2、P0-1 |
| G3 | 裁剪策略「最旧+未验证优先」，无 kind 分桶 | 加 `Correction` 后最宝贵的样本最先被删 | §1.4、P0-1 |
| G4 | 通用 PII 脱敏器不存在（`redact` 只覆盖密钥与 PEM） | 隐私防护易被高估 | §1.3、§6.1 风险 |
| G5 | Rust 侧零遥测/回流通道 | 回流只能走 pyengine 代传或新开 RPC | §2.2、P1-2 |
| G6 | 无「跨机聚合」与「最小支持度」 | 单机刷量即可投毒 | §2.3、P1-3 |
| G7 | `MetaLedger` 无 `apply`（只有 6 个读方法） | 「实时同步优化主智能体」只是台账事实，不是运行时事实 | §2.5、P1-4 |
| G8 | 无「多机台账合并」语义 | 多设备版本可能分裂 | §2.3、P1-4 |
| G9 | `audit_store` 与 `experience`/`meta` 未接线 | 投毒防护第 5 道只停留在纸面 | §2.7、P1-1~P1-4 |
| G10 | 无物理清除（VACUUM/硬删）路径 | 「可删除」只到软删 | §3.3、P2 |
| G11 | 单机无「用户」概念（只有 bot + data_dir） | 「每个用户记忆独立」无法在单机承诺 | §3.2、§6.1 风险 6 |
| G12 | 胶囊四套实现（回执/计划卡/编排卡/活动折叠） | 用户学到「每卡有每卡的规矩」 | §4.1（**由「愿望路线图」P1-5 主修**） |
| G13 | 状态点无契约（4 值散在 CSS） | 无法新增语义而不发明新样式 | §4.2、P0-3 |
| G14 | 计划卡折叠仍占 220px | 折叠 ≠ 一行 | §4.4.2（**归 P1-5**） |
| G15 | Code 模式 Run/Test 未接通 | 加「运行卡」就是假卡 | §4.4.3、§6.2 第 8 条 |
| G16 | `genui` 只有 Ratatui 渲染器 | 桌面卡片化缺一半 | §4、P2-1 |
| G17 | `GuardStore` 生产适配器 / `NativeDispatcher` 适配器未落地 | 决策复用在生产路径上未开 | §2.3（本稿不依赖它，仅记事实） |
| G18 | `harness_evo` 探针是确定性假 provider | 不能拿它判「改进有效」 | §2.4、§6.1 风险 |

---

## 4. 与既有设计稿去重核对

| 既有稿 | 已覆盖 | 本稿的处理 |
|---|---|---|
| [2026-12-05-wish-mode-capability-roadmap.md](../../../docs/design/2026-12-05-wish-mode-capability-roadmap.md) | §3.8 Code 模式/对话页/胶囊化现状；P1-5 胶囊统一；P0-4 记忆地貌；§5 十条不做；§6.2 只认 `--clean --all` | **不重复**：胶囊统一与地貌图显式让给它（设计稿 §0.3）；本稿只补状态点语义表 + 三类新胶囊 |
| [2026-11-09-experience-to-product.md](../../../docs/design/2026-11-09-experience-to-product.md) | 经验→产品的改进项清单（8 章） | 本稿是**机制**设计（模型/管线/隔离/UI 语法），不是改进项清单；不复述其条目 |
| [2026-11-06-decision-reuse-refactor.md](../../../docs/design/2026-11-06-decision-reuse-refactor.md) | guard 契约（`guard-contract-v1/v2.sql`、§5.1 置信度、§5.3 观测字段） | 复用其**审计范式**（每次评估一条、审计不阻断），不复用其存储 |
| [2026-11-25-cognitive-control-plane.md](../../../docs/design/2026-11-25-cognitive-control-plane.md) | 认知控制面 | 本稿的「超脑」= 它的 `selfevolve` 一段 |
| [2026-10-31-memory-provenance.md](../../../docs/design/2026-10-31-memory-provenance.md) | 记忆来源（provenance） | 本稿 §3.4 复用其结论（来源/取代/降级），不重开话题 |
| [2026-10-31-attention-first-workbench.md](../../../docs/design/2026-10-31-attention-first-workbench.md) | 「外围而非焦点」「运动编码因果」 | 本稿 §4.2 直接引用 `attention-system.css:1-22` 的这两条纪律，不重新论证 |

---

## 5. 诚实边界

1. **未编译、未运行、未改代码**。全部结论来自静态阅读。任何「应该能跑」都不成立；动手前先 `bash scripts/verify.sh --fast`。
2. **未发现 ≠ 不存在**。「Rust 侧 0 处 telemetry 引用」「webui 无 genui 消费方」是**全仓 grep 未命中**的结论，可能存在内联实现未被识别。
3. **`Getter -TotalCount` 行号不可信**：本次实测 `Get-Content -TotalCount N` 在部分文件上与真实行号错位（`experience.rs` 偏移达 8 行），
   并用 `read` 工具交叉验证出 `Select-String` 与 `read` 一致。本文与设计稿的行号只用后两者。
4. **未细读的模块**（只看了公开面）：`gateway/prompt_experiment.rs`（947 行）、`gateway/sessions_insights.rs`、
   `gateway/session_timeline.rs`、`usage/live_counters.rs`、`usage/query_service.rs`、`codingWorkspaceBridge.ts`（16KB）、
   `webui/src/features/`、`webui/src/studio/`。它们可能已覆盖本稿认为的缺口——引前需再核。
5. **未实测的数值**：`motion_over_limit` 当前实测值、`spacing_token_coverage_pct` 当前实测值均**未运行门禁**，只引用了 cap。
6. **`harness_evo` 的墙钟判据与「真实回放」**：`selfevolve.cycle` 要求调用方提供真实回放结果（`selfevolve.rs:183-185`），
   但本仓哪里产生这份回放**未核实**。
7. **`MetaLedger::apply` 的缺失**是「读代码没找到」，不是「断言不可能」——可能在其他模块里以别的名字实现（未穷尽搜索）。
8. **未评估性能**：经验回流每轮的额外 IO/token 开销、胶囊新增 DOM 节点的渲染成本，**均未测量**。

---

## 6. 建议的下一步（给决策者，不是设计稿内容）

| 顺序 | 动作 | 一句话理由 |
|---|---|---|
| 1 | 先跑 `bash scripts/verify.sh --fast` 取基线 | 本报告全部结论未经运行验证，先确认仓是绿的 |
| 2 | 只做 P0-1（三类落库 + 分桶配额） | 它是唯一「不做就白设计」的一步：数据模型错了后面全返工 |
| 3 | P0-3 胶囊原子 + 状态点契约 | 纯前端，风险最低，能立刻改善 Code 模式观感 |
| 4 | P1-1 的「零自由文本」断言 | 它是三重防护里唯一**不依赖信任**的一条；先把它做成运行期断言 |
| 5 | 其余 P1 等 G7（`apply`）明确后再排 | `apply` 不通，「实时同步」就只是台账层的说法 |

---

## 7. 证据索引（按段）

| 段 | 一手锚点 |
|---|---|
| A 经验模型 | `core/src/memory/experience.rs:24/32/50/61/103/149/199/215/524/550/745/781/805/888/944`；`core/src/kb/knowledge_card.rs:1-11/53/124/168/309`；`core/src/harness/working_ledger.rs:248-250/275-283` |
| B 回流管线 | `core/src/harness/meta.rs:15-17/18/63/87/99/107/112/245/288/364/419/456/468/506/576/584/601/612/651-661/662/700/756/786/804/822/852/869/878/889`；`core/src/gateway/selfevolve.rs:6-14/32/168/182/228/242/256/276`；`pyengine/src/opensquilla/observability/usage_telemetry.py:1-7/25/70/95/103-108/134-137/151/169/192`；`install_telemetry.py:37/42/48-50/251/279`；`pyengine/src/opensquilla/session/storage.py:1904/1931/1945`；`pyengine/migrations/V022__telemetry_daily_usage.py:1/10`；`core/src/memory/cross_project.rs:208-210`；`core/src/harness_evo/mod.rs:1176`；`core/src/audit_store/mod.rs:10/19/59`；`server/app/multitenant/usage_events.py:194` |
| C 隔离契约 | `core/src/bot/mod.rs:8/22-24/27/54-55`；`core/src/memory/experience.rs:523-524/550/781`；`core/src/memory/governance.rs:10-22/38/91/133/178/271/347/384`；`core/src/memory/layers.rs:44/58/65`；`core/src/rbac/roles.rs:9/34`；`server/app/multitenant/quality_boundary.py:8/16`；`core/src/memory/federated.rs:10/458` |
| D 可视化 | `webui/src/styles/attention-system.css:1-22/60-94/104/112-132/281/303-326`；`webui/src/composables/ui/motionGrammar.ts:37/56/97/110`；`webui/src/themes/contract.json`；`webui/src/themes/tokens.ts`；`webui/src/views/ChatView.vue:798-838`；`webui/src/components/chat/AssistantMessage.vue:43/75/206/230/250/256/267/300-318`；`DeliveryReceiptCard.vue:9/16`；`PlanCard.vue:32`；`webui/src/components/marguerite/CodingWorkspace.vue:20/31/46/61/70/78/130/140/150/184/191/217/231/237-245/263/275/288/309/316/350`；`webui/src/views/EvolveView.vue:73/92-171`；`scripts/check-design-authority.py:73/75/79/81/85/89`；`webui/scripts/check-webui-motion.mjs`（文件头注释） |
| E 阶段 | `scripts/verify.sh`；`scripts/gate-facts.json`（`--all` 63 项）；`core/src/mode/mod.rs:122`；`webui/src/router/sharedRoutes.ts:183`；`core/src/genui/widget.rs:120`、`genui/mod.rs:9/39` |
