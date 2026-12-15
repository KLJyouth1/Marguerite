# 许愿式项目落地（Wish Mode）能力路线图

> 日期：2026-12-05　性质：**只读调研产出的设计稿**，不含任何代码改动
> 范围：仓库现状盘点（core / webui / pyengine / skills / scripts）→ 八个方向的差距 → 最小切片 → 验收判据 → P0/P1/P2
> 读法：所有"现有"结论都带 `文件:行`；没写行号的一律视为未核实。成熟度三档定义见 §1.3。
> 证据边界：本文只做**静态阅读**（grep / read），**未编译、未运行任何测试、未启动应用**。任何"跑通了"的说法都不在本稿内。

---

## 0. 结论先行（五条）

1. **资产很厚，断在"最后一公里"。** 记忆、检索、编排、补丁、视频渲染、回执台账都是真实现（`core/src` 775 个 `.rs`、448,494 行；`webui/src` 1,827 个前端文件、464,573 行）。但"一句愿望 → 一个通过验收的交付物"这条链上，**至少四处断点**：愿望没有被登记成对象、研究与抓取没接、方舟五阶段未接执行、Code 模式的运行/测试按钮未接通。
2. **最接近"许愿式落地"的骨架已经存在，只是没通电。** 协作方舟五阶段（方向→需求→开发→测试→验收）已写成能力包，但 `status: 'declared'`（[ark.ts:25](../../webui/src/capabilities/packs/ark.ts#L25)），`packs.execute` 明确回 `PACK_NOT_WIRED`（[store.ts:268](../../webui/src/capabilities/packs/store.ts#L268)、[packs.rs:19](../../core/src/gateway/packs.rs#L19)）。执行侧入口反而是完整的（[packs.rs:348](../../core/src/gateway/packs.rs#L348)）。
3. **P0 不需要新引擎（边界：以下四件按现有 RPC 评估可完成，未覆盖真实浏览器抓取、跨用户超脑与生产权限模型）。** 四件事：愿望账本（聚合只读）、方舟前两阶段真接线、研究接抓取、记忆地貌只读；判据可落成命令或契约测试，但抓取链路仍需外部网络与站点规则验证。
4. **三处"看起来有、其实没接"必须先说清**（否则路线图会建在错觉上）：记忆突触图只接了跨项目召回（[cross_project.rs:629](../../core/src/memory/cross_project.rs#L629)），研究产物的 `source_url` 是空串（[pipeline.rs:127](../../core/src/research/pipeline.rs#L127)），Code 模式的 Run/Test 是禁用按钮（[ModesView.vue:511](../../webui/src/components/marguerite/ModesView.vue#L511)）。
5. **不要做的事写在 §5，十条。** 最要紧的一条：**没有验收判据的愿望不发车**——"全自动许愿即交付"不是能力，是负债。

---

## 1. 口径

### 1.1 什么叫"许愿式"

用户用一句口语化愿望表达目标（"帮我把这套课程做成能卖的训练营"），而不是结构化需求（字段、接口、验收）。产品要做的是：**把愿望翻译成可验收的交付契约，并让每一步都留下证据**。

一条愿望在系统里的最小对象（本文称 **Wish**）应包含六件事，缺一件就算"未登记"：

| 字段 | 来源（现有可复用资产） | 现状 |
|---|---|---|
| 原话 `verbatim` | 会话消息 | 有（消息体），但没有稳定 id |
| 结构化简报 `brief` | [brief/mod.rs:171](../../core/src/brief/mod.rs#L171) `BriefBody`（目标/背景/资源/约束含红线/步骤/验收/交付格式） | **有，且已持久化**（每会话一个 JSON） |
| 交付契约 `deliverable` | [deliverable.rs:63](../../core/src/orchestration/deliverable.rs#L63) `DeliverableSpec`、[:305](../../core/src/orchestration/deliverable.rs#L305) `detect(text)` | 有引擎，未挂到愿景点 |
| 验收判据 `acceptance` | brief 的 `acceptance` + [working_ledger.rs:248](../../core/src/harness/working_ledger.rs#L248) `Coverage` | 有字段，未成为放行闸 |
| 状态 `state` | [task_state.rs:16](../../core/src/orchestration/task_state.rs#L16) `NodeState`、[:139](../../core/src/orchestration/task_state.rs#L139) `BlockedOn` | 有，但只服务编排内部 |
| 证据 `evidence` | 交付回执 [DeliveryReceiptCard.vue:1](../../webui/src/components/chat/turn/receipt/DeliveryReceiptCard.vue#L1) + 回合台账 [WorkingLedgerStrip.vue:1](../../webui/src/components/chat/WorkingLedgerStrip.vue#L1) | 有，按回合而非按愿望 |

**结论**：六件事里有五件已有实现，唯一真正缺的是**把它们绑在同一个 id 下**。这是 P0 的立意，也是全稿最短路径。

### 1.2 七段链路（本稿的骨架）

| 段 | 动作 | 主要承载 | 对应方向 |
|---|---|---|---|
| W1 接愿 | 原话 → Brief（含验收、红线） | `brief`、`persona` | §3.4.5 提示词 |
| W2 找料 | 抓取 / 搜索 / 检索 / 长文提炼 | `web*`、`kb`、`research` | §3.1、§3.4.1–4.4 |
| W3 定案 | 计划 / 编排 / 子智能体 | `plan`、`orchestration`、`team` | §3.4.6 |
| W4 产出 | 代码 / 组件 / 视频 / 文档 | `tools`、`packs`、`studio` | §3.3、§3.5、§3.6 |
| W5 取证 | 台账 / 回执 / 验收 | `working_ledger`、`delivery` | §3.7 |
| W6 复用 | 记忆 / SOP / 经验 | `memory`、`experience`、`skills` | §3.2、§3.4.7 |
| W7 呈现 | 对话页 / 胶囊 / 审美 | `ChatView`、`AssistantMessage` | §3.8、§3.5 |

一愿望的"落地率" = W5 判 `verified` 的愿望数 ÷ W1 登记的愿望数。这是唯一值得放在首页的单一指标。

### 1.3 成熟度三档（判定规则，不靠感觉）

| 档位 | 判定（三条全满足才算） | 反例特征 |
|---|---|---|
| **可用** | ① 有生产调用链（不是只在测试/导出里）② 有 UI 或 CLI 可达入口 ③ 有测试或门禁覆盖 | — |
| **半成品** | 代码真实存在，但缺 UI / 缺半条链 / 只在旁路 | "RPC 有了，页面没有" |
| **仅设计** | 只有文档或 `declared` 状态，无执行路径 | 文档写得比代码多 |

> 这条规则直接借用仓库自己的门禁哲学：[check-capability-claims.py:2](../../scripts/check-capability-claims.py#L2) 判定"能力描述里点名的符号是否有生产调用点"，没有就判 FAIL。本文对每个方向的成熟度判断，用的就是同一把尺子。

### 1.4 三条纪律

1. **真源优先**：设计稿、代码注释、README 都可能是历史快照。写进路线图之前必须回代码核对（§1.5 是两个真实翻车例）。
2. **不新增引擎**：P0/P1 只允许"接线、聚合、加判据"。新增后端能力必须有独立设计稿与回滚方案。
3. **判据先行**：每个切片先写"怎么判它成了"，再写"怎么做"。判据必须二选一：**可机器检查**（命令/契约测试/退出码）或**可人工复核**（谁、看什么、几分钟内能判）。

### 1.5 本次核对纠错（两例，说明为什么不能抄设计稿）

| 来源说法 | 代码现状 | 结论 |
|---|---|---|
| [2026-11-25-megvideo-workflow.md:190](../../docs/design/2026-11-25-megvideo-workflow.md#L190) 称"无 Sequence / Track / Clip" | [model.ts:658](../../webui/src/studio/model.ts#L658) `StudioProject` 已含 `sequence`（[:679](../../webui/src/studio/model.ts#L679)），另有 [studio_edl.py:379](../../pyengine/src/opensquilla/gateway/studio_edl.py#L379) 校验与 [studio_render.py:211](../../pyengine/src/opensquilla/gateway/studio_render.py#L211) 渲染计划 | **设计稿滞后于代码**；该文档的差距表只能当历史参考，不能当现状 |
| [AssistantMessage.vue:76](../../webui/src/components/chat/AssistantMessage.vue#L76) 注释称"四张等宽灰卡把回答压住" | 现状已是"答案优先 + 过程折叠 + 小结降为脚注"（[:206](../../webui/src/components/chat/AssistantMessage.vue#L206)），回执默认折叠成一行（[DeliveryReceiptCard.vue:9](../../webui/src/components/chat/turn/receipt/DeliveryReceiptCard.vue#L9)） | **注释滞后于实现**；照着注释做优化会重复劳动 |

> 纪律落地：本文每条"现有"都附行号；每条"缺失"都附**没搜到什么**（而不是"我觉得没有"）。

---

## 2. 基线

### 2.1 规模（本次实测，非估算）

| 层 | 文件数 | 行数 | 备注 |
|---|---|---|---|
| `core/src`（Rust） | 775 | 448,494 | 引擎 + 工具 + 记忆 + 编排 |
| `webui/src`（ts/vue/css） | 1,827 | 464,573 | 其中 `components` 714 个文件、`views` 146 个 |
| `pyengine/src`（Python） | 1,099 | 448,512 | 侧车；含 `gateway/studio*.py` 九个模块 |
| 能力台账条目 | — | 95 条 | [capabilities.rs](../../core/src/domain/capabilities.rs)，`Real` / `Partial` / `Narrative` 三态 |

### 2.2 已有门禁（本路线图的验收基础设施，不用另造）

| 门禁 | 位置 | 对本稿的用处 |
|---|---|---|
| 能力宣称对账 | [verify.sh:739](../../scripts/verify.sh#L739) → [check-capability-claims.py](../../scripts/check-capability-claims.py) | 新能力必须点名"有生产调用点的符号"，否则红 |
| 设计权威棘轮 | [verify.sh:764](../../scripts/verify.sh#L764) → [check-design-authority.py:2](../../scripts/check-design-authority.py#L2) | 视觉改动"只许变好"（间距 token 覆盖率、字号层级、动效超限、`!important`） |
| 动作证据 | [verify.sh:2134](../../scripts/verify.sh#L2134) → `check-action-evidence.py` | `run/start/launch/exec/download/stop` 类动作必须有外部副作用证据 |
| 闸门事实台账 | [gate-facts.json](../../scripts/gate-facts.json) | `--all` 63 项（2026-12-04 实测），文档数字必须与它一致 |
| 完成验证 | `bash scripts/verify.sh --clean --all` | 任何"完成"声明只认这个（AGENTS.md §8） |

> 路线图里每个"验收判据"都要落进这套体系，不能在体系外自建一套。

### 2.3 入口与路由（判断"有没有 UI 可达"的依据）

```
/chat           ChatView 236 KB      → 对话主面（真实编码/研究/编排都在这里）
/studio         StudioView 63 KB     → 视频创作（镜头卡 / 画布 / 成片）
/modes/:mode?   ModesView 30 KB      → 四模式壳：home/video/coding/office
/editor         WorkspaceEditorView  → 真实文件编辑（树 + 标签 + 保存）
/review         ReviewReportView     → 代码评审报告
/memory /knowledge /brain            → 记忆 / 知识库 / 类脑状态页
```

（路由事实见 [sharedRoutes.ts:92](../../webui/src/router/sharedRoutes.ts#L92)、[:174](../../webui/src/router/sharedRoutes.ts#L174)、[:183](../../webui/src/router/sharedRoutes.ts#L183)、[:250](../../webui/src/router/sharedRoutes.ts#L250)、[:231](../../webui/src/router/sharedRoutes.ts#L231)、[:244](../../webui/src/router/sharedRoutes.ts#L244)）

---

## 3. 能力盘点

> 每个方向统一五段：**现有资产（file:line + 成熟度）→ 差距 → 最小切片（1–2 周）→ 验收判据 → 依赖与风险**。
> "差距"只写能力差异，不评价任何外部产品。

### 3.1 长文本能力

**现有资产**

| 资产 | 位置 | 成熟度 |
|---|---|---|
| 五级上下文压缩（Occupancy→Plan→apply） | [compaction.rs:157](../../core/src/context/compaction.rs#L157)、[:203](../../core/src/context/compaction.rs#L203)、[:377](../../core/src/context/compaction.rs#L377) | 可用 |
| 中段截断（保留头尾 + 按工具分策略） | [middle_truncate.rs:57](../../core/src/context/middle_truncate.rs#L57)、[:128](../../core/src/context/middle_truncate.rs#L128) | 可用 |
| 分页引擎（超量折叠） | [paging.rs:87](../../core/src/context/paging.rs#L87)、[:147](../../core/src/context/paging.rs#L147) | 可用 |
| 压缩前预处理（头尾保留） | [session.rs:1193](../../core/src/context/session.rs#L1193) | 可用 |
| 长上下文模型档 | [llm.rs:919](../../core/src/model/llm.rs#L919) `with_long_context` | 可用 |
| 压缩事件进对话流（历史行渲染 + 进度） | [CompactionEvent.vue](../../webui/src/components/chat/CompactionEvent.vue)、挂载于 [ChatMessageList.vue:53](../../webui/src/components/chat/ChatMessageList.vue#L53)、[useChatCompaction.ts:235](../../webui/src/composables/chat/useChatCompaction.ts#L235) | 可用 |
| 文件入库（一等页与设置页两处入口） | [KnowledgePagesView.vue:123](../../webui/src/views/KnowledgePagesView.vue#L123)（`kb.ingest_file` 按钮）、[:524](../../webui/src/views/KnowledgePagesView.vue#L524)（调用）、[kb/gateway.rs:1560](../../core/src/kb/gateway.rs#L1560) | 可用 |
| 文档台账（状态/列表/删除） | [KnowledgePagesView.vue:481](../../webui/src/views/KnowledgePagesView.vue#L481)–[:509](../../webui/src/views/KnowledgePagesView.vue#L509)（`kb.status`/`kb.list`/`kb.delete`） | 可用 |
| 混合检索（BM25 + 向量 RRF）与引用 | [KnowledgePagesView.vue:552](../../webui/src/views/KnowledgePagesView.vue#L552)、[hybrid.rs](../../core/src/kb/hybrid.rs) | 可用 |
| 引用证据独立回读（citation → 原文片段） | [KnowledgePagesView.vue:299](../../webui/src/views/KnowledgePagesView.vue#L299)（`kb.evidence.get`）、[kb/gateway.rs:828](../../core/src/kb/gateway.rs#L828) | 可用 |
| 知识卡：编译（本地/云端+同意）/列表/lint/claim→evidence | [KnowledgeBasePanel.vue:160](../../webui/src/components/settings/KnowledgeBasePanel.vue#L160)–[:222](../../webui/src/components/settings/KnowledgeBasePanel.vue#L222)、[:370](../../webui/src/components/settings/KnowledgeBasePanel.vue#L370)–[:397](../../webui/src/components/settings/KnowledgeBasePanel.vue#L397)、后端 [gateway.rs:722](../../core/src/kb/gateway.rs#L722)、[compiler.rs:38](../../core/src/kb/compiler.rs#L38) | 可用（**位置在设置页**） |
| 工作区 Wiki 生成（codeintel → 确定性页面） | [KnowledgePagesView.vue:156](../../webui/src/views/KnowledgePagesView.vue#L156)、[:338](../../webui/src/views/KnowledgePagesView.vue#L338)、[wiki.rs:100](../../core/src/kb/wiki.rs#L100) | 可用 |
| 知识卡 Markdown 渲染（Rust 侧权威格式） | [knowledge_card.rs:343](../../core/src/kb/knowledge_card.rs#L343) | 可用（前端无导出按钮） |
| 长消息气泡钳制（1200 字 / 16 行 + 展开） | [UserMessage.vue:210](../../webui/src/components/chat/UserMessage.vue#L210)、[:214](../../webui/src/components/chat/UserMessage.vue#L214) | 可用 |

**差距**（先给结论：这一项**不缺能力，缺位置与出口**）

- **卡片工作面藏在"设置 → 记忆 → 知识库"里**：编译、列表、lint 全在 [KnowledgeBasePanel.vue](../../webui/src/components/settings/KnowledgeBasePanel.vue)，而 `/knowledge` 一等页只做到"入库 / 检索 / 引用 / wiki"，没有卡。用户许愿"把这篇文章提炼成要点"时，在知识库页找不到入口。
- **只有单文档 claim，没有跨文档综述**：卡是"逐段摘录 + citation"，没有"多文档共同结论 / 冲突点 / 时间线"的产物形态。
- **卡片没有出口**：`render_markdown` 只在 Rust 侧渲染展示，面板没有"导出 Markdown / 复制"按钮（全组件 grep `download|copy|export` 为 0）。
- **压缩只可见"发生过"，不可见"删了什么"**：`CompactionEvent` 展示事件本身，压缩计划里的 `saved / reached_target`（[compaction.rs:252](../../core/src/context/compaction.rs#L252)、[:269](../../core/src/context/compaction.rs#L269)）没有进入用户视图。

**最小切片（1–2 周）**

> 不新增后端、不重写卡片逻辑：**把已有的搬到位，并补一个出口**。

1. 把 `KnowledgeBasePanel` 的卡片区抽成独立组件 `KnowledgeCardWorkbench.vue`（纯搬运，props 与 RPC 调用不变），同时挂载到 `/knowledge` 与设置页；两处共用同一 `kb.cards.list` 数据源。
2. 卡片区加"导出 Markdown / 复制"：按 [knowledge_card.rs:343](../../core/src/kb/knowledge_card.rs#L343) 的同一格式在前端拼字符串（格式漂移由 `kb.cards.lint` 兜底）。
3. 压缩事件展开时显示"本层保留/裁掉多少条 + 是否达标"（数据来自 `compaction::Record`，只读）。

**验收判据**

| 类型 | 判据 |
|---|---|
| 机器 | 两处挂载渲染同一 fixture：卡片数、claim 数、lint 结果三者一致（快照对比；不一致即红） |
| 机器 | 在 A 处编译一张卡，B 处刷新后可见（同一 `kb.cards.list`；契约测试，证明不是两套数据） |
| 机器 | 导出文本中每条 claim 都带 citation，且随机 3 条 citation 能被 `kb.evidence.get` 解析成功（坏 citation 必须报错） |
| 机器 | `pnpm -C webui typecheck` + `pnpm -C webui test` 绿；`kb.cards.lint` 对坏格式 fixture 返回 issue |
| 人工 | 新用户从 `/knowledge` 出发，3 次点击内完成"导入 → 编译 → 看 claim → 回读原文" |

**依赖与风险**：不新增后端；风险是搬运时把 `rpc.supportsMethod` 的能力探测丢了（旧网关下会白屏）——搬运必须保留每个 RPC 调用的能力门，并补一条"旧网关降级"用例。

---

### 3.2 类脑海马体审美与增强类脑记忆

**现有资产**

| 资产 | 位置 | 成熟度 |
|---|---|---|
| 八层记忆（感知/短期/长期/召回/跨项目/行为/分层稀疏/经验） | [memory/mod.rs](../../core/src/memory/mod.rs)、[docs/memory.md:3](../../docs/memory.md#L3) | 可用 |
| 八层检索与注入 + 1200 token 预算 + 逐层归因台账 | [docs/memory.md:46](../../docs/memory.md#L46) | 可用 |
| 分层稀疏记忆 + 渐进检索 | [tiered.rs:118](../../core/src/memory/tiered.rs#L118)、[:451](../../core/src/memory/tiered.rs#L451) | 可用 |
| 突触图（强化 / 激活扩散 / 衰减 / 落盘） | [synapse.rs:76](../../core/src/memory/synapse.rs#L76)、[:121](../../core/src/memory/synapse.rs#L121)、[:167](../../core/src/memory/synapse.rs#L167)、[:233](../../core/src/memory/synapse.rs#L233) | 半成品 |
| 稀疏指纹（FlyHash / WTA） | [flyhash.rs:87](../../core/src/memory/flyhash.rs#L87)、[:190](../../core/src/memory/flyhash.rs#L190)、[:342](../../core/src/memory/flyhash.rs#L342) | 半成品 |
| 记忆检索离线回归（夹紧 + 棘轮基线） | [recall_probe.rs](../../core/src/memory/recall_probe.rs)（`memory/mod.rs` 内 `mod recall_probe`） | 可用 |
| PSI 类脑循环（八维情绪 / 量子认知 / 因果图） | [aris_brain.rs:298](../../core/src/aris_brain.rs#L298)、[:339](../../core/src/aris_brain.rs#L339)、[:491](../../core/src/aris_brain.rs#L491) | 可用（薄） |
| PSI 进主链路（每条 `chat.send` 触发一次） | [gateway/chat.rs:718](../../core/src/gateway/chat.rs#L718)、[:724](../../core/src/gateway/chat.rs#L724) | 可用 |
| Brain 页（只读 `brain.status`，八维 + φ） | [BrainView.vue:7](../../webui/src/views/BrainView.vue#L7)、[:107](../../webui/src/views/BrainView.vue#L107) | 可用（信息密度低） |
| 记忆页（7 个设置面板堆叠） | [MemoryView.vue:12](../../webui/src/views/MemoryView.vue#L12) | 可用（无"脑"的叙事） |
| 突触状态 RPC（字段契约测试） | [memory/gateway.rs:233](../../core/src/memory/gateway.rs#L233)、[:519](../../core/src/memory/gateway.rs#L519) | 可用 |
| 记忆活性架构（136 KB 设计稿） | [2026-12-03-memory-liveness-architecture.md](../../docs/design/2026-12-03-memory-liveness-architecture.md) | 仅设计 |

**差距**

- **机制侧**：突触图只接在跨项目召回（[cross_project.rs:629](../../core/src/memory/cross_project.rs#L629)），主对话召回排序不走它；`flyhash` 仅经 `memory/mod.rs:97` 导出并在分层稀疏开关下使用，"海马体式索引"（稀疏投影 + 扩散激活）没有进入默认路径。
- **可解释侧**：没有"这条记忆为什么被想起"的单一视图。台账（`MemoryRecallLedger`）有数据（[docs/memory.md:58](../../docs/memory.md#L58)），但只有弹层（[MemoryFloorsPopover.vue](../../webui/src/components/chat/MemoryFloorsPopover.vue)），没有"记忆形成/强化/遗忘"的时间叙事。
- **审美侧**：Brain 页是"八根条 + 一个 φ"，与记忆无关；记忆页是设置面板堆叠。**"海马体"目前只是隐喻，没有对应视觉语言**（没有空间、没有连接、没有时间）。
- 缺"记忆对不对"的判据：`recall_probe` 是离线回归，但没有面向用户的"这条记忆是错的/过期的"的纠正入口（`mark_validated` 只在经验层：[experience.rs:745](../../core/src/memory/experience.rs#L745)）。

**最小切片（1–2 周）**

> **"记忆地貌"（只读真源）**：一张图讲清"它从哪层来、被谁强化、什么时候会掉"。

1. 后端只加**只读字段**（非新能力）：`memory.synapse.status` 增加 `layers`（每层条数/最近命中）与 `recentEdges`（最近 N 条强化，含时间）。
2. 前端新增"地貌"视图（挂在 Brain 页或 Memory 页顶部，**不新增路由**）：横轴时间、纵轴层，节点=记忆条目，边=突触；数据全来自 `memory.synapse.status` + `memory.inject.last`。
3. 点节点 → 右侧显示"为什么召回它"：层、层内名次、token、截断原因（直接消费现有台账字段）。
4. 空数据渲染**空态**（"本会话还没有可展示的强化"），绝不画演示图。

**验收判据**

| 类型 | 判据 |
|---|---|
| 机器 | `memory.synapse.status` 契约测试扩展：`layers` 长度 = 8 且每项含 `name/count/lastHitAt`；`recentEdges` 非空时 UI 节点数 = 数组长度（vitest 用 fixture 断言） |
| 机器 | 空 fixture 渲染 `data-empty="true"`，DOM 内不存在 `data-node`（禁止假图） |
| 机器 | 现有 [memory/gateway.rs:519](../../core/src/memory/gateway.rs#L519) 的字段齐全性测试保持绿（新增字段不破坏旧契约） |
| 人工 | 任选一条真实召回，30 秒内在图上答出"来自哪层、被哪些边强化、是否被预算截断" |
| 人工 | 断言图中不存在任何硬编码的演示条目（搜 `demo`/`mock` 关键字为 0） |

**依赖与风险**：依赖 `memory.synapse.status` 的字段扩展（改动面小、只读）；风险是"审美"容易滑向装饰——本切片的红线是**每个像素都必须对应一个后端字段**，没有字段就不画。

---

### 3.3 OpenMotion 与视频模式

**现有资产**

| 资产 | 位置 | 成熟度 |
|---|---|---|
| OpenMotion 导演适配（compile/audit/selftest） | [openmotion.py](../../skills/openmotion-director/scripts/openmotion.py)（27 KB）、[openmotion-adapter.md:30](../../docs/openmotion-adapter.md#L30) | 半成品（CLI 可用，未接 UI） |
| 插件清单（只声明真实技能） | [openmotion-director.plugin.json](../../plugins/manifests/openmotion-director.plugin.json) | 可用 |
| 审片 rubric（硬失败/警告/人工必看） | [review-rubric.md](../../skills/openmotion-director/references/review-rubric.md) | 半成品（人工清单） |
| 文生视频工具（能力声明 + 真调用） | [video_gen.rs](../../core/src/tools/video_gen.rs)（60 KB）、[capabilities.rs:198](../../core/src/domain/capabilities.rs#L198) | 可用 |
| 视频剪辑/媒体工作流 | [media_edit.rs](../../core/src/tools/media_edit.rs)（105 KB）、[media_workflow.rs](../../core/src/tools/media_workflow.rs)（49 KB） | 可用 |
| 代码生视频 / 网页动效视频 / Manim | [code_video.rs](../../core/src/tools/code_video.rs)、[web_video.rs](../../core/src/tools/web_video.rs)、[manim_video.rs](../../core/src/tools/manim_video.rs) | 可用（后两者 Partial） |
| Studio 工程模型（含 EDL `sequence`） | [model.ts:658](../../webui/src/studio/model.ts#L658)、[edl.ts](../../webui/src/studio/edl.ts)（29 KB） | 半成品（有模型无时间线 UI） |
| EDL 校验 + ffmpeg 渲染计划 + 执行 | [studio_edl.py:379](../../pyengine/src/opensquilla/gateway/studio_edl.py#L379)、[studio_render.py:211](../../pyengine/src/opensquilla/gateway/studio_render.py#L211)、[:724](../../pyengine/src/opensquilla/gateway/studio_render.py#L724) | 可用 |
| Studio 画布/生产条/分镜带 | [StudioView.vue:882](../../webui/src/views/StudioView.vue#L882)、[StudioProductionBar.vue](../../webui/src/studio/components/StudioProductionBar.vue) | 可用 |
| 视频模式画布（节点式） | [VideoCanvas.vue](../../webui/src/components/marguerite/VideoCanvas.vue)（60 KB）、[useVideoGeneration.ts](../../webui/src/components/marguerite/useVideoGeneration.ts) | 半成品（与 Studio 两套并存） |

**差距**

- **时间线缺失**：`sequence.tracks[].clips` 有完整数据与校验，但前端**没有任何时间线组件**（全仓 grep `timeline` 在 `studio/` 只命中 `edl.ts` 的 `timelineStart` 字段，`StudioView` 零命中）。用户看得到"镜头卡"，看不到"成片时间轴"。
- **审片没成为闸**：rubric 是文档 + CLI，Studio 的导出按钮不读审片结论（`asset.review.verdict.hard_fail` 不参与禁用）。
- **OpenMotion 与生成面断链**：`compile` 产出的 `prompt` 已经很适合 `video_generate`，但 Studio 的提示词面板不消费它（[StudioPromptPanel.vue](../../webui/src/studio/components/StudioPromptPanel.vue) 无 openmotion 引用，grep 为 0）。
- **无 ASR（诚实缺失）**：[media_edit.rs:17](../../core/src/tools/media_edit.rs#L17) 明写"本机没有可用本地 ASR"，`speech.state` 永远 `undetected/absent`。任何"自动字幕"的许愿当前都必须降级为"提供 SRT"。
- **两套视频面**：Studio（工程化）与 Modes/VideoCanvas（节点化）并存，用户不知道该在哪做。

**最小切片（1–2 周）**

> 三件事，全部"只读 + 前端"，不加后端能力。

1. **只读时间线**：读 `sequence`，横轴按 `timelineStart`/实测时长排，缺 take 的镜头渲染"空段"（不静默跳过）；点段 → 选中对应 shot。
2. **审片闸接线**：`asset.review.verdict.hard_fail` 非空 → 导出按钮 `disabled` + 一行原因；不弹 toast、不假装可导出。
3. **OpenMotion 一键**：把 `compile` 的 `prompt` 作为"动作脚本提示词"填进现有提示词面板（纯前端消费 JSON，不调新接口）。

**验收判据**

| 类型 | 判据 |
|---|---|
| 机器 | ffprobe 成片时长 vs `Σ clip.duration` 差 ≤ 1 帧（复用 [studio_render.py:166](../../pyengine/src/opensquilla/gateway/studio_render.py#L166) `duration_tolerance` 的口径） |
| 机器 | vitest：移除一个 `selectedClipAssetId` → 时间线总时长减少且出现 `data-gap` 段（证明"空段不跳过"） |
| 机器 | vitest：`hard_fail` fixture → 导出按钮 `disabled === true` 且原因文本非空；无 `hard_fail` → 可点 |
| 机器 | `python -m unittest discover -s skills/openmotion-director/scripts` 通过（现有 10 例），且 `compile` 对 `promise_adjective_only` fixture 返回 `fail` |
| 人工 | 10 镜项目：点时间线任一段能定位到镜头卡；导出前后总时长逐段对得上 |

**依赖与风险**：依赖 Studio 工程读取已含 `sequence`（已核实）；风险是"只读时间线"容易被要求成"可拖拽时间线"——拖拽属于 P2，切片内明确不做（见 §5）。

---

### 3.4 抓取 / 搜索总结 / 检索 / 长文提炼 / 提示词 / 子智能体编排 / SOP 沉淀

> 这七项是许愿链路的 W1–W3 与 W6，逐项给最简四段（资产 → 差距 → 切片 → 判据），最后给一条合并切片的依赖说明。

#### 3.4.1 抓取

| | |
|---|---|
| **资产** | `web_fetch` 工具 [web.rs:404](../../core/src/tools/builtin/web.rs#L404)；可读正文抽取 [:344](../../core/src/tools/builtin/web.rs#L344)；SSRF 守卫（同上 `guarded_http_client`）；CDP 浏览器会话 [browser/mod.rs:58](../../core/src/browser/mod.rs#L58)、[:142](../../core/src/browser/mod.rs#L142) |
| **成熟度** | 可用 |
| **差距** | 抓回来的正文**不进任何库**：没有"抓取 → 入库 → 可检索"的一步；抓取结果只在本轮上下文里存在，下一轮就没了 |
| **切片** | 给 `web_fetch` 结果加一个显式动作"存入知识库"（调 `kb.ingest_file`/`kb.ingest`），落盘 source_url；UI 在来源行加一枚"入库"按钮 |
| **判据** | 机器：入库后 `kb.search` 能命中该 URL 的 chunk，且结果里 `sourceUrl` 非空；重复入库同一 URL 去重（条数不增）；人工：点开来源能看到"已入库"状态 |

#### 3.4.2 搜索总结

| | |
|---|---|
| **资产** | 搜索引擎直连 [web_search.rs:38](../../core/src/tools/builtin/web_search.rs#L38)、工具入口 [:150](../../core/src/tools/builtin/web_search.rs#L150)；研究工具 [web_search.rs:176](../../core/src/tools/builtin/web_search.rs#L176)；Chrome 版搜索 [browser/collect.rs:191](../../core/src/browser/collect.rs#L191) |
| **成熟度** | 半成品 |
| **差距** | "总结"由主模型即席完成，没有结构化来源台账；同一查询两次结果无法对比；没有"结论 ← 证据"的映射 |
| **切片** | 让 `web_research` 输出 `{claims:[{text, sources:[url]}]}` 形状（而不是一段散文），前端用 `SourcesRow` 渲染 claim→来源 |
| **判据** | 机器：每个 claim 至少 1 个 source；source 数 > 0 时 `claims` 非空；无法归因的 claim 标 `unattributed` 而不是静默丢弃；人工：抽查 3 个 claim 能点回原文 |

#### 3.4.3 检索

| | |
|---|---|
| **资产** | BM25 + 256 维特征哈希 + RRF 混合 [hybrid.rs](../../core/src/kb/hybrid.rs)；`kb.rag` 能力（[:176](../../core/src/domain/capabilities.rs#L176)，自述"未接独立 cross-encoder 重排"）；代码库检索 [codeintel/repo_map.rs:100](../../core/src/codeintel/repo_map.rs#L100)；记忆八层召回 [docs/memory.md:46](../../docs/memory.md#L46) |
| **成熟度** | 可用 |
| **差距** | 三套检索（会话记忆 / 知识库 / 代码库）各走各的，没有"一次查询同时命中"的统一入口；无重排模型；>2000 块降级为纯 BM25 是静默的（需确认是否对用户可见） |
| **切片** | 不做新检索，只做"统一检索面板"：一个输入框并发调三路，结果按来源分栏 + 各自的可解释字段（层/分数/文件行） |
| **判据** | 机器：三路各自超时不影响其余两路（坏一路仍返回两栏 + 一行原因）；降级发生时返回 `degraded:true` 且 UI 明示；人工：一次查询能判"该看哪一栏" |

#### 3.4.4 长文提炼

| | |
|---|---|
| **资产** | 知识卡编译/列表/lint/claim→evidence [KnowledgeBasePanel.vue:160](../../webui/src/components/settings/KnowledgeBasePanel.vue#L160)、引用回读 [kb/gateway.rs:828](../../core/src/kb/gateway.rs#L828)、Wiki [wiki.rs:100](../../core/src/kb/wiki.rs#L100)、压缩 [compaction.rs:157](../../core/src/context/compaction.rs#L157) —— 成熟度 **可用**（详见 §3.1） |
| **差距** | 卡只在设置页；无跨文档综述；无导出；压缩裁剪对用户不可见（四条见 §3.1） |
| **切片** | 与 §3.1 合并执行：卡片上移 `/knowledge` + 导出 Markdown + 压缩记录展开（1–2 周） |
| **判据** | 两处挂载同源快照一致；导出 citation 可被 `kb.evidence.get` 解析；压缩记录含 `saved/reached_target` |

#### 3.4.5 提示词

| | |
|---|---|
| **资产** | 简报蒸馏（原话逐字保留 + 结构化 Brief）[brief/mod.rs:171](../../core/src/brief/mod.rs#L171)、[:721](../../core/src/brief/mod.rs#L721)、[:928](../../core/src/brief/mod.rs#L928)；上下文配方（按任务类型的切片预算）[recipe.rs:246](../../core/src/context/recipe.rs#L246)、默认配方 [:273](../../core/src/context/recipe.rs#L273)；人格模板 [persona/mod.rs](../../core/src/persona/mod.rs)；提示词缓存保活 [PromptCacheKeepaliveDialog.vue](../../webui/src/components/chat/PromptCacheKeepaliveDialog.vue) |
| **成熟度** | 可用 |
| **差距** | 蒸馏只作用于"任务简报"，不作用于长文/素材；没有提示词版本对比（改前/改后同任务跑两遍的差异视图）；配方覆盖靠环境变量/配置，界面上不可见 |
| **切片** | ① 简报页展示"本次实际使用的配方切片与预算"（只读，来自 `recipe`）；② 同一 brief 保存两版提示词，跑同一 fixture，diff 两次输出（离线 fixture，不烧真模型） |
| **判据** | 机器：配方渲染函数对同一输入幂等（两次输出字节相等）；diff 视图对 2 个 fixture 输出差异行数 > 0；人工：能回答"这轮为什么长了/短了"（切片占比） |

#### 3.4.6 子智能体编排

| | |
|---|---|
| **资产** | 编排总入口 [orchestration/mod.rs:1620](../../core/src/orchestration/mod.rs#L1620) `dispatch`、[:2480](../../core/src/orchestration/mod.rs#L2480) `dispatch_bloom`、[:3625](../../core/src/orchestration/mod.rs#L3625) `dispatch_team_dag`、[:4013](../../core/src/orchestration/mod.rs#L4013) `spawn_subagents_parallel`；DAG [dag.rs](../../core/src/orchestration/dag.rs)；团队原语 [team/](../../core/src/team)（executor/group/debate/dag）；子智能体运行时 [agent/subagent.rs](../../core/src/agent/subagent.rs)；UI [OrchestrationRunCard.vue](../../webui/src/components/chat/OrchestrationRunCard.vue) |
| **成熟度** | 可用 |
| **差距** | 编排"完成"≠"交付验收"：卡上能给成员状态，但不绑定愿望的验收判据；失败重规划没有可解释记录（只有最终结果）；成本/时延闸存在但不展示"为什么被拦"（部分有 notice） |
| **切片** | 编排卡增加"验收区"：消费愿望的 `acceptance` 列表，逐条显示 `pass/fail/unverified`，全部 pass 才把愿望标 `verified` |
| **判据** | 机器：`acceptance` 为空 → 愿望状态只能是 `produced` 不能是 `verified`（契约测试）；任一 `fail` → 不写 `verified`；人工：卡片上能直接看出"差哪一条" |

#### 3.4.7 SOP 沉淀

| | |
|---|---|
| **资产** | 经验台账（记录/检索/校验/软删）[experience.rs:155](../../core/src/memory/experience.rs#L155)、[:299](../../core/src/memory/experience.rs#L299)、[:745](../../core/src/memory/experience.rs#L745)；自蒸馏 [harness/distill.rs](../../core/src/harness/distill.rs)；决策复用 [decision_reuse.rs](../../core/src/harness/decision_reuse.rs)；技能加载/执行 [skills/loader.rs](../../core/src/skills/loader.rs)、[skills/engine.rs](../../core/src/skills/engine.rs)；技能创建工具 [skill_tools.rs:496](../../core/src/tools/skill_tools.rs#L496)；复用率指标 [harness/eval.rs:236](../../core/src/harness/eval.rs#L236) |
| **成熟度** | 半成品 |
| **差距** | "一次成功"到"一个可复用 SKILL.md"没有受控通道：`create_skill` 是模型直接写文件，缺"候选 → 人工确认 → 进目录 → 复用率回看"的流程；SOP 的**触发条件**（什么场景该用它）没有结构化字段 |
| **切片** | SOP 候选闭环：经验命中 ≥N 次 → 生成候选草案（含触发词/前置条件/步骤/判据）→ 人工确认 → 落 `skills/` → 下一轮统计复用率 |
| **判据** | 机器：候选草案必须含 `trigger/steps/acceptance` 三字段否则拒绝；确认前不写入技能目录（文件不存在断言）；确认后 `list_skills` 能列出；复用率从 [eval.rs:236](../../core/src/harness/eval.rs#L236) 读出 > 0；人工：抽查 1 份 SOP 能在新会话被正确触发 |

**合并切片的依赖**：3.4.1（入库）→ 3.4.4（卡片）→ 3.4.2（报告）是同一条数据流，**必须一起做**，否则每段都能演示但链不起来。这条就是 P0-3。

---

### 3.5 组件与视觉审美 / 视频创作

**现有资产**

| 资产 | 位置 | 成熟度 |
|---|---|---|
| 设计令牌与主题（17 套） | [tokens.ts](../../webui/src/components/marguerite/tokens.ts)、[themes/](../../webui/src/themes) | 可用 |
| 三套视觉系统 CSS | [control-visual-system.css](../../webui/src/styles/control-visual-system.css)（29 KB）、[chat-surface-v2.css](../../webui/src/styles/chat-surface-v2.css)（28 KB）、[apple-modern.css](../../webui/src/styles/apple-modern.css)（27 KB） | 可用 |
| 设计权威棘轮（间距覆盖率/字号层级/动效超限/`!important`） | [check-design-authority.py:2](../../scripts/check-design-authority.py#L2) + [verify.sh:764](../../scripts/verify.sh#L764) | 可用 |
| 视觉红线扫描（emoji 图标/紫粉渐变/硬编码色/AI 模板文案） | [check_visual_redlines.py:3](../../scripts/check_visual_redlines.py#L3) | **可疑**：目标仍是 `desktop/src`（已归档）与 `tui/src`，对 webui 不生效 |
| 品牌规范（logo/配色/favicon 先读 LOGO.md） | [LOGO.md](../../LOGO.md)、[AGENTS.md](../../AGENTS.md) | 可用 |
| 设计画布（CRDT 协同 / 图层 / 导出） | [DesignCanvas.vue](../../webui/src/design/components/DesignCanvas.vue)（44 KB）、[store.ts](../../webui/src/design/store.ts)（36 KB）、[crdt.ts](../../webui/src/design/crdt.ts) | 可用 |
| 组件库 | `webui/src/components` 714 个文件 | 可用（无目录） |
| 视频创作 | 见 §3.3 | 半成品 |

**差距**

- **组件无目录**：714 个组件没有"谁该用哪个"的索引；同一语义（胶囊/折叠/状态点）在四处各写一遍（见 §3.8）。
- **审美只有"防变差"，没有"好不好"**：棘轮保证不回退，但新设计是否达标没有判据；生成侧（出图/出片）完全没有 rubric gate。
- **红线扫描已半失效**：`desktop/` 目录已删除（AGENTS.md §1），脚本仍在扫它——这一点本次未运行验证，标为"可疑"。
- 视频创作的"审美"与"工程"未连：review-rubric 是文档，Studio 不消费。

**最小切片（1–2 周）**

1. **组件地图**：脚本从 `props/emits/slots` 生成只读索引（Markdown 表 + 每个组件的"何时用/何时不用"手写一列），`--check` 模式保证不漏新组件。
2. **三条机器可判的审美红线进 gate**（复用 openmotion rubric 里可自动判的项）：`motion_coverage`、`change_observable`、`late_event`——对 fixture 视频判 pass/fail。
3. **修红线扫描目标**：`TARGETS` 增加 `webui/src`，删除已归档路径；先用 `--write-baseline` 记现状，避免一次红到底。

**验收判据**

| 类型 | 判据 |
|---|---|
| 机器 | 组件地图 `--check`：新增组件未登记 → 退出码 1；已登记 → 0 |
| 机器 | 3 条 rubric 对 2 个 fixture（1 静帧 3s、1 有主体变化）分别判 `fail`/`pass`；判据是阈值 + 退出码，不是"看起来对" |
| 机器 | `python scripts/check-design-authority.py` 保持绿（基线不变差）；红线扫描改目标后 `--write-baseline` 一次、再跑 `exit 0` |
| 人工 | 任取一个新页面，能在组件地图找到它用的 3 个组件与"何时不用"的说明 |

**依赖与风险**：红线扫描改目标可能一次暴露大量历史违规——所以**先记基线再收紧**，否则会变成"修不完就关掉"。

---

### 3.6 代码生成与编辑

**现有资产**

| 资产 | 位置 | 成熟度 |
|---|---|---|
| 补丁应用（统一 diff / hunk） | [tools/patch.rs](../../core/src/tools/patch.rs)、[builtin/patch.rs](../../core/src/tools/builtin/patch.rs)（23 KB） | 可用 |
| 文件改动追踪 | [file_change.rs](../../core/src/tools/file_change.rs)（36 KB） | 可用 |
| 代码执行（沙箱内） | [tools/code.rs:125](../../core/src/tools/code.rs#L125) `code_exec_tool` | 可用 |
| 代码智能（索引 / repo map / 复用检索） | [codeintel/index.rs](../../core/src/codeintel/index.rs)、[repo_map.rs:122](../../core/src/codeintel/repo_map.rs#L122)、[reuse.rs](../../core/src/codeintel/reuse.rs)（49 KB） | 可用 |
| 评审（apply / base branch / 报告） | [review/](../../core/src/review)（apply 32 KB、mod 43 KB）、[ReviewReportView.vue](../../webui/src/views/ReviewReportView.vue)（31 KB） | 可用 |
| 文件编辑器（树/标签/保存） | [WorkspaceEditorView.vue](../../webui/src/views/WorkspaceEditorView.vue) | 可用 |
| Code 模式工作台（工具链探测真实） | [CodingWorkspace.vue:1](../../webui/src/components/marguerite/CodingWorkspace.vue#L1)（"No real builds"） | 半成品（演示壳） |
| Code 模式 Run/Test | 按钮禁用并标"未接通" [ModesView.vue:506](../../webui/src/components/marguerite/ModesView.vue#L506) | 仅设计 |
| 运行模式枚举（plan/agent/ensemble/bloom/omni-transcend） | [mode/mod.rs:122](../../core/src/mode/mod.rs#L122) | 可用（**无 code 档**） |

**差距**

- **没有"编辑 → 运行 → 测试 → 回滚"单页闭环**：编辑在 `/editor`、评审在 `/review`、运行在聊天里、终端在 `/terminal`，四处各一摊。
- **Code 模式的"壳"与"能力"分离**：工具链探测是真的（能报"未安装/不支持"），但构建/测试是假按钮。
- **模式枚举里没有 code**：`ModeKind` 只有五档（[:122](../../core/src/mode/mod.rs#L122)），而 `capability_profile` 的测试里 `mode:"code"` 是被拒绝的输入（[:401](../../core/src/mode/capability_profile.rs#L401)）。Code 目前是**页面/路由概念，不是运行时模式**。
- 缺"改完自己验"的默认动作：补丁后没有自动建议跑哪条命令（`verify.sh` 与项目脚本没被推荐）。

**最小切片（1–2 周）**

> **不新增编辑器、不新增模式枚举**。把已有的四块拼成一个工作区。

1. `/editor` 页增加右侧"验证条"：保存后给出 1–3 条建议命令（来自仓库脚本探测，如 `pnpm typecheck`/`cargo check`），点一次执行（走现有沙箱与审批门）。
2. 执行结果写入 **working ledger**（复用 [working_ledger.rs](../../core/src/harness/working_ledger.rs)），在编辑器里以一条可展开的记录呈现。
3. CodingWorkspace 的 Run/Test 按钮改为"打开编辑器并带上验证条"（不再是禁用假按钮，也不是假装能跑）。

**验收判据**

| 类型 | 判据 |
|---|---|
| 机器 | 点"验证"后，ledger 新增一条记录，含 `command/exitCode/outputHash/durationMs` 四字段；失败时 `exitCode != 0` 且不被写成成功 |
| 机器 | 无可用命令时按钮 `disabled` 且给原因（不能"点了没反应"） |
| 机器 | `cargo check` 与 `pnpm -C webui typecheck` 在改动后仍绿（本次改动不碰核心） |
| 人工 | 改一行代码 → 保存 → 跑一次验证 → 在 1 分钟内看到"过了/没过 + 为什么" |

**依赖与风险**：依赖现有终端与审批门；风险是"验证"被做成自动跑全量 `verify.sh --clean --all`（十分钟级），切片内只允许"项目自带的快命令"，慢命令必须用户显式选择。

---

### 3.7 信息整理与状态追踪

**现有资产**

| 资产 | 位置 | 成熟度 |
|---|---|---|
| 编排节点状态 / 阻塞原因 | [task_state.rs:16](../../core/src/orchestration/task_state.rs#L16)、[:139](../../core/src/orchestration/task_state.rs#L139)、[:54](../../core/src/orchestration/task_state.rs#L54) `BlockedCode` | 可用 |
| 回合台账（放行档位 / 进度 / 覆盖） | [working_ledger.rs:94](../../core/src/harness/working_ledger.rs#L94)、[:212](../../core/src/harness/working_ledger.rs#L212)、[:248](../../core/src/harness/working_ledger.rs#L248) | 可用 |
| 回合变更集 + 会话时间线 | [turn-changeset/SessionTimelinePanel.vue](../../webui/src/features/turn-changeset/SessionTimelinePanel.vue)（28 KB）、[TurnChangeSetList.vue](../../webui/src/features/turn-changeset/TurnChangeSetList.vue) | 可用 |
| 回合小结（降为脚注） | [AssistantMessage.vue:206](../../webui/src/components/chat/AssistantMessage.vue#L206)、[TurnSummaryCard.vue](../../webui/src/features/turn-summary/TurnSummaryCard.vue) | 可用 |
| 交付回执（默认一行 + 展开证据） | [DeliveryReceiptCard.vue:9](../../webui/src/components/chat/turn/receipt/DeliveryReceiptCard.vue#L9) | 可用 |
| 台账条 / 证据条（会话顶部） | [WorkingLedgerStrip.vue](../../webui/src/components/chat/WorkingLedgerStrip.vue)、[WorkEvidenceStrip.vue](../../webui/src/components/chat/WorkEvidenceStrip.vue) | 可用 |
| 计划运行与回滚 | [plan/runner.rs:828](../../core/src/plan/runner.rs#L828) `run_autonomous`、[plan/checkpoint.rs](../../core/src/plan/checkpoint.rs) | 可用 |
| 产物库 / 任务板 | [ArtifactsView.vue](../../webui/src/views/ArtifactsView.vue)、[TeamBoardView.vue](../../webui/src/views/TeamBoardView.vue)、[TaskWorkspaceView.vue](../../webui/src/views/TaskWorkspaceView.vue) | 可用 |

**差距**

- **五处状态、没有一处"愿望"**：回合小结 / 回执 / 台账条 / 证据条 / 会话时间线各自成立，但没有"一个愿望从接愿到验收"的纵向视图；跨会话更是断的。
- **状态语义不统一**：`NodeState`（编排）、`LedgerProgress`（台账）、`PassTier`（放行档）是三套词表，用户要自己翻译。
- **没有"卡在哪"的单一答案**：`BlockedOn` 有精确原因码（依赖/契约/待输入/待审批），但只在编排内部用，没有汇总到愿望级。

**最小切片（1–2 周）**

> **愿望账本（Wish Ledger）**：一个 id 串起六件事，全部聚合只读。

1. 前端新建 `/wish/:id`（或复用 `/task` 的一个分区，**不新增后端表**）：数据来自 `brief`（已有 JSON）、`plan`、`working_ledger`、`artifacts`、`task.receipt`（其 `delivery.status` 字段，[task_receipt.rs:148](../../core/src/gateway/task_receipt.rs#L148)、协议名见 [protocol.rs:73](../../core/src/gateway/protocol.rs#L73)）。
2. 时间线固定五段：接愿 → 计划 → 产出 → 取证 → 验收；每段只有三种状态（未开始/进行中/已通过），映射表写死在前端（避免后端改词表）。
3. 顶部一行"卡在哪"：直接显示 `BlockedOn` 的原因码 + 人话（依赖/契约/待输入/待审批）。
4. 验收未通过时，**不显示"完成"**（哪怕产物已经生成）。

**验收判据**

| 类型 | 判据 |
|---|---|
| 机器 | 给定 fixture（1 brief + 3 plan steps + 2 artifacts + 1 receipt），时间线节点数 = 6 且五段齐全；缺任一数据源 → 对应段显示"未记录"而不是消失 |
| 机器 | 状态映射契约测试：`BlockedCode` 的每个枚举值都有中文/英文文案（漏一个即红） |
| 机器 | `task.receipt` 的 `delivery.status != "delivered"` 时，页面**不得**出现 `data-state="verified"`（DOM 断言） |
| 人工 | 给一个真实会话，30 秒内回答"这个愿望卡在哪、下一步是谁做什么" |

**依赖与风险**：依赖 `task.receipt`（`delivery.status` 字段）与 `brief` 的现有 JSON；风险是"账本"容易变成第二个任务系统——切片内**只聚合、不新建数据**，写操作仍回到原入口。

---

### 3.8 Code 模式界面 / 对话页 / 输出卡片胶囊化

**现有资产**

| 资产 | 位置 | 成熟度 |
|---|---|---|
| 对话页（答案优先 + 过程折叠） | [AssistantMessage.vue:75](../../webui/src/components/chat/AssistantMessage.vue#L75)、[ActivityDisclosure.vue](../../webui/src/components/chat/turn/spine/ActivityDisclosure.vue) | 可用 |
| 回执一行胶囊（默认折叠，`aria-expanded`） | [DeliveryReceiptCard.vue:9](../../webui/src/components/chat/turn/receipt/DeliveryReceiptCard.vue#L9)、[:16](../../webui/src/components/chat/turn/receipt/DeliveryReceiptCard.vue#L16) | 可用 |
| 回合小结降为脚注 | [AssistantMessage.vue:206](../../webui/src/components/chat/AssistantMessage.vue#L206) | 可用 |
| 计划卡（可折叠，折叠高 220px） | [PlanCard.vue:32](../../webui/src/components/chat/turn/spine/PlanCard.vue#L32)、[:545](../../webui/src/components/chat/turn/spine/PlanCard.vue#L545) | 可用 |
| 编排卡（运行中展开、结束默认收起） | [OrchestrationRunCard.vue:26](../../webui/src/components/chat/OrchestrationRunCard.vue#L26) | 可用 |
| 输入区胶囊（模式 / 上下文 / 窗口） | [ChatComposerPresets.vue:3](../../webui/src/components/chat/ChatComposerPresets.vue#L3)、[ChatComposerContextBar.vue:1](../../webui/src/components/chat/ChatComposerContextBar.vue#L1) | 可用 |
| Studio 的 AI 对话胶囊 | [StudioView.vue:882](../../webui/src/views/StudioView.vue#L882)、[:1570](../../webui/src/views/StudioView.vue#L1570) | 可用 |
| 四模式壳（home/video/coding/office） | [ModesView.vue:241](../../webui/src/components/marguerite/ModesView.vue#L241) | 半成品（coding 未接通） |
| 产物 chip | [ArtifactChip.vue](../../webui/src/components/chat/turn/tray/ArtifactChip.vue) | 可用 |

**差距**

- **胶囊语法不统一**：回执（自带 head 按钮）、计划卡（自带 expand 按钮 + 220px 折叠高）、编排卡（结束收起）、活动折叠（`ActivityDisclosure`）**四套实现**，键盘行为、aria、状态点各不相同。用户学到的是"每个卡都有自己的规矩"。
- **折叠 ≠ 一行**：计划卡折叠后仍占 220px（[:545](../../webui/src/components/chat/turn/spine/PlanCard.vue#L545)），不是"胶囊"；回执才是真一行。
- **输出侧没有模式/能力包徽标**：模式胶囊只在输入区，agent 徽标在会话头部（[ChatHeaderActions.vue:10](../../webui/src/components/chat/ChatHeaderActions.vue#L10)）；单条回答里看不出"这是哪个模式/哪个能力包"产出的。
- **Code 模式没有专属动作卡**：因为 Run/Test 未接通（§3.6），对话里也没有"运行/测试/预览"的卡片，只能看终端输出。

**最小切片（1–2 周）**

1. 抽一个 `DisclosureCapsule` 原子：一行头（图标 + 标题 + 状态点 + 摘要 + 展开钮）+ `aria-expanded`/方向键/Esc + slot。
2. 把回执、计划卡、编排卡、活动折叠的**头部**统一到它（主体内容不动，风险最小）。
3. 计划卡新增 `collapsed="one-line"` 档：折叠后一行，展开回到 220px 主体的现有行为。
4. 回答头部加"模式/能力包徽标"（数据来自消息元数据，没有就不渲染）。

**验收判据**

| 类型 | 判据 |
|---|---|
| 机器 | 四处头部都渲染 `[data-capsule]`；折叠时主体不在可访问树（`v-if` 或 `aria-hidden`），vitest 4 例 |
| 机器 | 键盘契约：Tab 一次到胶囊、Enter/Space 展开、Esc 收起；`aria-expanded` 与 DOM 同步（vitest 断言） |
| 机器 | 计划卡折叠后高度断言 ≤ 48px（用容器 `data-collapsed` + CSS 变量断言，不依赖真实渲染尺寸）；展开后 `--plan-card-collapsed-height` 仍生效 |
| 机器 | `pnpm -C webui typecheck` + 相关单测绿；`check-design-authority.py` 不变差 |
| 人工 | 连续读 3 轮回复：默认只看到"答案 + 一行证据"，需要时一次点击展开 |

**依赖与风险**：依赖现有四处组件的 props 兼容；风险是"统一"顺手改了信息层级——切片内只动头部，**不动内容顺序**（答案仍第一）。

---

## 4. 路线图

### P0（2–3 周，四条，全部不新增后端引擎）

| # | 切片 | 依赖 | 验收（一句话） | 风险 |
|---|---|---|---|---|
| P0-1 | **愿望账本**（§3.7）：`brief`+`plan`+`ledger`+`artifacts`+`receipt` 聚合只读时间线，顶部一行"卡在哪" | `brief` JSON、`task.receipt`、`working_ledger` | 6 节点 fixture 契约 + "无 verified 不显示完成"DOM 断言 | 变成第二个任务系统（只聚合，不写入） |
| P0-2 | **方舟前两阶段真接线**（§3.4.7/§3.3 交集）：`ark-direction`/`ark-requirements` 从 `declared` 变 wired，执行器写 `ark/` 文件 + 检查点人工签字 | `packs.execute`、`run_pack.py`、`arkExecutor.ts` | 一次执行产出 2 个 md + 检查点未签字不前进；其余三阶段仍 `PACK_NOT_WIRED` | 五阶段一次全接 → 半成品更多；只接两个 |
| P0-3 | **研究接抓取**（§3.4.1→4.4→4.2）：抓取入库 → 卡片 → 报告，`source_url` 非空 | `web_fetch`、`kb.ingest_file`、`kb.cards.compile`、`research/pipeline.rs` | 入库后 `kb.search` 命中且 `sourceUrl` 非空；每个 claim ≥1 citation | 报告质量依赖模型；判据只看"有没有证据"，不看"写得好不好" |
| P0-4 | **记忆地貌只读**（§3.2）：8 层 × 命中 × 突触一张图，空数据空态 | `memory.synapse.status` 字段扩展、`memory.inject.last` | 契约测试 + 空态 DOM + "每个像素有后端字段"人工复核 | 装饰化；红线是"无字段不画" |

**P0 完成标志**：一条真实愿望可以走完"接愿 → 找料 → 定案 → 产出 → 取证 → 验收"，且账本上能看出它每一步的证据；`verify.sh --clean --all` 全绿。

### P1（4–8 周）

| # | 切片 | 关键判据 |
|---|---|---|
| P1-1 | 视频只读时间线 + 审片闸（§3.3） | 时长 ≤1 帧；`hard_fail` → 导出禁用 |
| P1-2 | Code 验证闭环（§3.6）：编辑器 → 建议命令 → ledger | ledger 四字段；无命令禁用 |
| P1-3 | SOP 候选闭环（§3.4.7） | 草案三字段；确认后 `list_skills` 可见；复用率 > 0 |
| P1-4 | 长文出口（§3.1）：卡片上移 `/knowledge` 一等页 + 导出 Markdown | 两处同源快照一致；导出 citation 可被 `kb.evidence.get` 解析 |
| P1-5 | 胶囊统一四处 + 模式徽标（§3.8） | `[data-capsule]` 四处 + 键盘契约 |
| P1-6 | 组件地图 + 三条审美红线（§3.5） | `--check` 退出码；fixture 判 fail/pass |

### P2（探索 / 重资产，先设计再动手）

| # | 方向 | 为什么放后面 |
|---|---|---|
| P2-1 | 海马体式索引进主召回（稀疏投影 + 扩散 + 重放巩固）（§3.2） | 要动默认召回排序，必须先有离线基准（`recall_probe` 已有）与回滚 |
| P2-2 | 审美判据生成侧（出图/出片 rubric 全量）（§3.5） | 需要稳定的 fixture 与人工标注，否则会误杀 |
| P2-3 | 跨项目愿望复用（§3.4.7 + `cross_project`） | 依赖 P0-1 的愿望 id 与 P1-3 的 SOP |
| P2-4 | 视频可拖拽时间线 / 段级重渲（§3.3，megvideo Phase 2） | 渲染缓存与代理媒体是重资产 |
| P2-5 | 双视频面合并（Studio vs Modes/VideoCanvas）（§3.5） | 先有用户数据再决定保留哪一个，避免拍脑袋 |

---

## 5. 不要做（十条，每条给替代）

1. **不做"许愿即全自动交付"**（无人值守跑到底）。替代：默认停在"验收待签"，人签字才继续。
2. **不为 Code 模式新增第六个 `ModeKind`**。替代：用路由（`/modes/coding`）+ 能力包；`ModeKind` 改动会连带 `mode.get`、TUI、i18n 与五处测试，收益不成比例。
3. **不新建第二套设计系统或第二个前端**。替代：组件地图 + 现有令牌；`gui/src` 的前端已归档（AGENTS.md §1），不得复活。
4. **不做通用 NLE（多轨实时合成/关键帧曲线/LUT 链/OFX）**。替代：只读时间线 + 段级 ffmpeg；理由见 [megvideo-workflow.md:203](../../docs/design/2026-11-25-megvideo-workflow.md#L203)（该段与代码现状无冲突，可沿用）。
5. **不假装 ASR**。替代：`undetected/absent` 如实显示 + 用户提供 SRT（[media_edit.rs:17](../../core/src/tools/media_edit.rs#L17) 已是此姿态，保持）。
6. **不做无真源的"记忆图谱"**。替代：地貌只读真源，空态就空态。
7. **不在 P0/P1 引入向量数据库或重排模型**。替代：现有 BM25 + 256 维 + RRF 足够；降级要可见，不要静默。
8. **不把 `packs` 做成通用脚本执行面**。替代：白名单 + `run_pack.py`；`PACK_NOT_WIRED` 必须继续显式。
9. **不用模型自评当验收**。替代：命令退出码 / 文件存在 / DOM 契约 / 人工签字四选一。
10. **不改写归档与历史文档来"对齐现状"**。替代：新写本稿这类"现状 + 差距"文档，历史稿保留并在引用时标注"已滞后"。

---

## 6. 度量与回归

### 6.1 三个数（只看这三个）

| 指标 | 定义 | 来源 |
|---|---|---|
| 落地率 | `verified` 愿望 / `declared` 愿望 | P0-1 账本 |
| 首产物时间 | 接愿 → 第一个 artifact | 账本时间戳 |
| SOP 复用率 | 上轮沉淀在本轮被调用比例 | [eval.rs:236](../../core/src/harness/eval.rs#L236) 已有字段 |

### 6.2 每次改动必须跑的

```bash
bash scripts/verify.sh --fast          # 快闸（提交级）
bash scripts/verify.sh --clean --all   # 完成声明只认这个（AGENTS.md §8）
```

> `[SKIP]` 永远不算通过；计数以 [gate-facts.json](../../scripts/gate-facts.json) 的 63 为准。

### 6.3 新增契约测试的落点

| 切片 | 测试落点 |
|---|---|
| P0-1 账本 | `webui/src/features/wish/*.spec.ts`（DOM 断言 + 状态映射） |
| P0-2 方舟 | `webui/src/capabilities/packs/ark.test.ts` 扩展 + `packs.rs` 单测 |
| P0-3 研究 | `core/src/research/` 单测（citation 非空）+ `kb` 入库去重 |
| P0-4 地貌 | `core/src/memory/gateway.rs` 契约测试扩展 + 前端空态 |
| P1-1 时间线 | `webui/src/studio/*.spec.ts` + `studio_render` 时长容差 |
| P1-2 验证闭环 | `webui/src/views/WorkspaceEditorView.test.ts` 扩展 |
| P1-5 胶囊 | 四处组件的 `[data-capsule]` 契约测试 |

---

## 7. 风险与未核实项（诚实清单）

1. **未编译、未运行**：本稿全部结论来自静态阅读；任何"应该能跑"都不成立，动手前要先跑 `--fast`。
2. **未发现 ≠ 不存在**：时间线 UI、ASR、Code 模式专属动作卡，结论是"全仓 grep 未命中"，可能存在内联实现未被识别。
3. **`check_visual_redlines.py` 目标可疑**：仍指向已归档的 `desktop/src`；是否已失效**未运行验证**。
4. **`PACK_NOT_WIRED` 的覆盖面**：只核对了 `run_pack.py:626-641` 的四个分支与 `packs.rs` 的 `declared` 分支；是否还有其他 packId 走默认分支未逐一验证。
5. **memory 字段扩展的兼容性**：`memory.synapse.status` 加字段是否会破坏前端消费方（`EngineHealthView`）未实测。
6. **ark 阶段 4/5 的"检查点自动判定"**：设计稿称在阶段 4 联调（[collaboration-ark-2026-11-30.md:406](../../docs/design/collaboration-ark-2026-11-30.md#L406)），代码中未找到判定器；本稿按"仅设计"计。
7. **"设计稿滞后"是本次实测的两例**，不保证穷尽；引用任何 2026-11 月前的设计稿前，先按 §1.4 核对。
8. **性能数字缺失**：长文导入、时间线渲染、地貌图三处都没有实测耗时；切片内必须先量一次再定阈值。

---

## 8. 附录：证据索引（按方向）

| 方向 | 一手锚点（行号已在正文） |
|---|---|
| 长文本 | `context/compaction.rs`、`context/middle_truncate.rs`、`context/paging.rs`、`kb/compiler.rs`、`kb/gateway.rs`、`webui/components/chat/UserMessage.vue` |
| 类脑记忆 | `memory/synapse.rs`、`memory/flyhash.rs`、`memory/tiered.rs`、`aris_brain.rs`、`gateway/chat.rs`、`webui/views/BrainView.vue`、`docs/memory.md` |
| OpenMotion / 视频 | `skills/openmotion-director/`、`docs/openmotion-adapter.md`、`tools/video_gen.rs`、`webui/src/studio/`、`pyengine/.../studio_edl.py`、`studio_render.py` |
| 抓取/搜索 | `tools/builtin/web.rs`、`tools/builtin/web_search.rs`、`browser/mod.rs`、`browser/collect.rs` |
| 检索/长文提炼 | `kb/hybrid.rs`、`kb/compiler.rs`、`kb/knowledge_card.rs`、`kb/wiki.rs` |
| 提示词 | `brief/mod.rs`、`context/recipe.rs`、`persona/mod.rs` |
| 编排 | `orchestration/mod.rs`、`orchestration/dag.rs`、`team/`、`agent/subagent.rs` |
| SOP | `memory/experience.rs`、`harness/distill.rs`、`harness/decision_reuse.rs`、`skills/`、`tools/skill_tools.rs` |
| 视觉/组件 | `webui/src/styles/`、`webui/src/themes/`、`scripts/check-design-authority.py`、`webui/src/design/` |
| 代码 | `tools/patch.rs`、`codeintel/`、`review/`、`webui/views/WorkspaceEditorView.vue`、`webui/components/marguerite/CodingWorkspace.vue` |
| 状态追踪 | `orchestration/task_state.rs`、`harness/working_ledger.rs`、`features/turn-changeset/`、`components/chat/DeliveryReceiptCard.vue` |
| 对话页/胶囊 | `views/ChatView.vue`、`components/chat/AssistantMessage.vue`、`PlanCard.vue`、`OrchestrationRunCard.vue`、`ChatComposerPresets.vue` |

---

*本稿为设计稿，不含实现；任何落地动作以对应切片的验收判据与 `scripts/verify.sh` 为准。*
