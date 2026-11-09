# 记忆层账实核查：界面清单与逐层有效性（第一次报告）

日期：2026-11-07。范围：主引擎 `core/`、主控制台 `webui/`；`pyengine/` 与独立 `workbench/` 只用于辨析口径。本文不包含密钥、用户记忆正文或隐私数据。

> 后续根修更新：经验层读写分库已按用户批准修复，迁移与新会话注入证据见第 12 节；三条争议对质见第 14 节。当前口径是：八层都有真实可用路径，但默认配置加载七层，`tiered` 为显式开启的可选层；行为按会话隔离；短期层是末条消息快照检索，不是自动会话摘要。第 1–11 节保留改前核查与方案，便于对照改前红、改后绿。

## 1. 先给结论

- 主控制台正式口径是 **7 层记忆 + 1 层经验 = 8 层**，权威枚举在 `core/src/memory/layers.rs:1-47`；聊天输入区的 `MemoryFloorsPopover` 也实际渲染 8 个开关。
- 记忆页的 `memory.layers.status` 目前只返回 7 层，漏掉 `tiered`；`MemoryLayersPanel` 的六语文案也写死“七层”。这是第二套互相矛盾的界面口径，不是用户看错。
- 本次可复现证据支持 **7 层真实有效、1 层半成品、0 层仅界面展示**。半成品是第 8 层“经验”：正常 `memory.save` 写入 `data_dir/marguerite_experience.db`，主对话却检索 `data_dir/memory/experience.db`，所以“界面保存成功”不等于“主对话能召回”。
- “三层”只能描述感知 → 短期 → 长期的沉淀骨架，或 `tiered` 内部的 L1/L2/L3 存储结构，不能继续作为整个产品记忆面的总层数。
- 知识库、画像、专家、记忆导入、自学习、缓存、压缩、上下文预算/压力都不是第 9、10、11……个正式记忆楼层；应保留各自名称与能力边界，不能为了凑数改名，也不能悄悄删除。

## 2. 用户在界面真正看到的内容

### 2.1 正式记忆楼层（8 个）

| 楼层 | 界面名称 | 出现位置与指标 | 数据来源 |
|---|---|---|---|
| 1 | 感知层 | 聊天输入区“记忆楼层”：开关、锁定态；记忆页“感知记忆”：会话文件计数、RPC 可达性 | `memory.layers.switches.get`、`memory.layers.status`、`memory.sensory.search` |
| 2 | 短期层 | 楼层开关；记忆页条目数、快照检索、消息数 | `memory.layers.status`、`memory.short_term.search` |
| 3 | 长期层 | 楼层开关；记忆页条目数、语义检索与分数 | `memory.layers.status`、`memory.long_term.search` |
| 4 | 召回层 | 楼层开关；记忆页 user/feedback/auto/project 计数与检索 | `memory.layers.status`、`memory.recall.search` |
| 5 | 跨项目层 | 楼层开关；记忆页跨项目命中项目/文件/行号/摘要/分数，展开上下文 | `memory.cross_project.search/expand` |
| 6 | 行为层 | 楼层开关；事件数、轮次、工具调用次数、最近动作、时间线 | `memory.behavior.list/summary` |
| 7 | 分层稀疏层 | 楼层开关；`memory.tiered.status` 的内部三层计数、索引一致性、容量与截断参数 | `memory.tiered.status`；**当前 `memory.layers.status` 漏了这一层** |
| 8 | 经验层 | 楼层开关；经验条目检索；治理总数、已验证、待验证、已软删、自动捕获状态 | `memory.search/save/list/entries/stats/validate/delete` |

界面证据：`MemoryFloorsPopover.vue:47-95,201-215` 渲染楼层与开关；`MemoryLayersPanel.vue:84-148,482-552` 拉取状态、检索和注入快照；`core/src/memory/gateway.rs:315-363` 当前只返回七项。

### 2.2 同页或运行时可见，但不应算“新记忆层”的项目

| 界面项 | 用户看到的指标 | 正确归类 |
|---|---|---|
| 上一轮记忆注入 | hits、kept、tokens/budget、trimmed、各层 kept/hits | 8 层的**观测快照**，不是第 9 层；长期与短期还合并显示为 `long_short` |
| 知识库 | documents、chunks、engine、检索分数、已索引文档 | 独立 RAG 知识库；召回层的 project 类可复用 KB，但 KB 整体不是正式楼层 |
| 画像分析 | role、tone、expertise | 画像抽取能力，不是独立存储楼层 |
| 专家团队 | lineage、mindset、expertise、skills/playbook | 编排与专家档案，不是记忆楼层 |
| 记忆与画像导入 | provider/model、本地/远程、任务状态、diff 文件与 +/-、目标 USER/MEMORY/IMPORT | 导入/迁移工作流，不是新存储层 |
| 记忆与自学习 | dream/self-learning 开关、样本高价值数/门槛、模型基线/学习版、训练门原因 | 训练与路由自学习，不属于 8 层枚举 |
| 上下文用量表 | 本轮 tokens、窗口、百分比、工具 tokens、压力档、窗口来源 | 上下文预算观测，不是记忆层 |
| 上下文压力 chip | 压力百分比；点击手动压缩 | 压缩入口与告警，不是记忆层 |
| T0/T1/T2 缓存、分页、交接包、压缩摘要 | 缓存命中、预算、分页与接续状态 | 上下文工程机制；可与记忆协作，但不纳入 7+1 计数 |

位置：`MemoryView.vue:10-19` 同页排列六块面板；`ChatContextMeter.vue:1-34`；`ChatContextPressureChip.vue:1-22`；`MemoryLearningGroup.vue:95-179`。

### 2.3 另一套独立产品口径

`workbench/` 是独立子项目，另有 **L1 sensory / L2 short_term / L3 working / L4 episodic / L5 semantic / L6 procedural / L7 meta** 七层（`core_bridge.py:56-68`，SQLite 表 `memory_items`，L1 仅内存）。它不是主引擎第 9 层，也不能与主引擎 7+1 相加。`pyengine/` 另有 `LongTermMemoryStore`（`files/chunks/chunks_fts/embedding_cache/meta`）和 `MEMORY.md` 快照注入，是 Python 执行链自己的记忆实现，不是 `layers.rs` 中的额外楼层。

## 3. 逐层实现、读写与判定

| 层 | 实现与存储 | 写入路径 | 读取/注入路径与生效条件 | 判定与本次证据 |
|---|---|---|---|---|
| 感知 | `context/session.rs` 的会话 JSON 台账；另有 `memory/sensory.rs` + `sensory_memory` 表 | 用户/助手/工具消息逐条追加台账 | `session_history_messages` 最近 60 条灌入 lead；锁定开启，配置 false 也解析 true | **真实有效**。隔离播种后返回 2 条历史，`config_sensory=false` 仍为 `resolved_sensory=true`。注意：主链实际用的是 context JSON，不是 `SensoryMemory::save`；后者本次未见生产调用 |
| 短期 | `short_term.rs`；`marguerite_short_term.db`，表 `short_term_sessions` + FTS5 | `persist_session` 在自动捕获开启时沉淀末条消息快照与消息数；默认开，留存上限 2000 | `memory_stable_prefix_with_layers` 按查询 FTS top 4；楼层默认开；受自动捕获影响的是写入而非读取 | **快照检索真实有效，但不是自动会话摘要**。种子快照进入 prompt，关闭短期层后 `[短期记忆·]` 从 1 变 0；完整消息不在本层落盘，见第 14 节 |
| 长期 | `long_term.rs`；`marguerite_ltm_gw.db`，表 `long_term_memory`，256 维本地向量 | 同一沉淀链，`consolidate_in_scope`；默认自动捕获开 | 向量 + 实词证据 top 4；楼层默认开；词面优先、相对截断 | **真实有效**。种子进入 prompt，关闭长期层后 `[长期记忆]` 从 1 变 0 |
| 召回 | `recall.rs`；`data_dir/memory/user.json`、`feedback.json`、`auto.json`，project 走 KB | ACP `memory.remember` 显式写；持久后端由 CLI serve 注入 | 四类各 top 3；楼层默认开；进程缓存 TTL 5 秒 | **真实有效**。User 种子进入 prompt，关闭召回层后目标段从 1 变 0；12 个召回单测通过 |
| 跨项目 | `cross_project.rs`；外部 `~/.trae-cn/memory/projects/*/{project_memory.md,topics.md}` + `config_dir/memory/cross_project_facts.jsonl` | 外部工具写 Markdown；本引擎经 `inject::remember` → `writeback::remember_fact` 过准入闸写事实。注意自动写回只在 tiered 开启时触发 | `recall_stable_prefix` top 4；楼层默认开；受 `cross_project_hint` 硬闸与 1200 token 总预算约束 | **真实有效**。Markdown 种子命中；关闭后目标段 1→0；旧无闸路径有命中、新关闭路径为 0 字符；15 passed / 1 ignored |
| 行为 | `behavior.rs`；`data_dir/memory/behavior.jsonl` + 进程台账 | chat/plan 真实生命周期与工具事件；楼层默认开，事件写入不受 auto_capture 总开关统一管理 | 当前会话最近 3 条，每条 120 字，直接进 System 前缀；全局快照仅用于监控/显式全局 RPC | **改前有跨会话串读缺陷，已根修**。主聊天与角色路径均改用 `recent_session_events`；改前红、改后绿见第 14 节 |
| 分层稀疏 | `inject.rs` / `tiered.rs` / `tiered_store.rs`；`config_dir/memory_tiered.sqlite`，表 `tiered_memory` | 楼层开启且 auto_capture 开启时，本轮先召回后写入；文本少于 8 字拒绝；写回事实另过 promote 闸 | 默认 **关闭**；legacy top_k=3、字符预算 1200；意图路由 env 默认关；再受全局 1200 token 预算约束 | **真实有效（显式开启后）**。定向 on/off 两例均通过，开启时目标原文进入 System 前缀，关闭时无该段。flyhash 当前不参与打分；内部 L1/L2 生产写入未使用，只 L3 持久写入 |
| 经验 | `experience.rs`；`experience_ledger` 表 | `memory.save`、`memory_save`、自进化实例写 `data_dir/marguerite_experience.db`；显式保存不受 auto_capture 限制 | 主对话却读 `data_dir/memory/experience.db`，top 3；角色上下文和 KB 索引读根目录库 | **半成品**。往“主对话所读库”直接播种时，目标经验进入 prompt，关闭后 1→0；17 个底层单测通过。但正常保存库与主对话库不同，生产写→读闭环断开，不能判真实有效 |

共同预算与短路：主对话非感知记忆按 `cross_project → long_short → recall → experience → behavior → tiered` 排序，共享 1200 估算 token（`gateway/chat.rs:1993-2038,2256-2303`）。高优先级长片段会消耗预算，后续层可被裁为 0；`memory.inject.last` 能看到裁剪数。长期/短期合并成 `long_short`，所以观测快照不能分别证明二者的预算占用，需配合段落标记。

## 4. 本次实际执行的验证

隔离证据测试：

```powershell
$env:CARGO_TARGET_DIR='E:\cargo-target'
$env:MQ_LAYERS_EVIDENCE_OUT='E:\agent-work\memory-layer-audit\layers-evidence.json'
cargo test -p marguerite-core --lib layers_evidence_all_on_vs_each_floor_off -- --ignored --test-threads=1 --nocapture
```

结果：`LAYERS_EVIDENCE_EXIT=0`，`1 passed / 0 failed`；证据 JSON 落盘 `E:\agent-work\memory-layer-audit\layers-evidence.json`。该测试是证据采集而非全断言测试，因此又运行了定向回归：

- `tiered_memory_`：2 passed / 0 failed（on 真注入、off 不注入）；
- `memory::gateway::tests`：9 passed / 0 failed；
- `memory::experience::tests`：17 passed / 0 failed；
- `memory::recall::tests`：12 passed / 0 failed；
- `memory::behavior::tests`：11 passed / 0 failed；
- `memory::cross_project::tests`：15 passed / 0 failed / 1 ignored（忽略项不计通过）；
- `agent::role_context::tests`：9 passed / 0 failed。

所有命令均单独读取 `$LASTEXITCODE`，不是管道尾部退出码。编译另出现一处既存 `gateway/elevated.rs:81` unused Result 警告；本次不把它伪报为零警告，也未运行完整 `verify.sh --clean --all`，所以这里只声明上述定向证据，不声明全仓完成或全绿。

## 5. 立即可修与必须后续修的分界

- 立即可修且不碰禁区：`memory.layers.status` 补上 `tiered` 及真实计数；六语审计文案改为 8 层；当前对外文档和官网把“三层沉淀骨架 + 其余五层 = 7+1”说全。
- 经验层最小根修应把主对话 `gateway/chat.rs:2213-2215` 的读取路径统一到既有生产权威库 `data_dir/marguerite_experience.db`，并加“`memory.save` → 主对话 prompt”回归。该文件被本次任务明确禁止修改，所以本报告只给方案，不用隐式路径重定向或双库兼容 shim 绕过边界。
- 不把“测试里直接往主对话读取库播种能注入”冒充“用户正常保存能注入”。经验层在根修并完成该端到端回归前，始终保持“半成品”判定。

---

# 文档不一致与修复方案（第二次报告）

## 6. 当前对外/现行文档：原口径与处理结果

下表的“原文行号”是本次修改前所读工作树中的行号；这些位置已全部改成“完整 8 层 + 三层沉淀骨架”的一致口径。

| 文件与原文行号 | 原文/原数字 | 本次处理 |
|---|---|---|
| `README.md:166` | `Three-layer memory<br/>sensory · short-term · long-term` | 改为 `7+1 memory floors`，列全八层 |
| `README.md:330-331` | `Three-layer memory, on disk. Sensory → short-term → long-term` | 改为三层骨架 + recall/cross-project/behavior/opt-in tiered/experience = 8 |
| `README.zh-Hans.md:148` | `三层记忆<br/>感觉 · 短期 · 长期` | 改为 `7+1 记忆楼层`，列全八层，并把“感觉”统一为“感知” |
| `README.zh-Hans.md:301` | `三层记忆落盘：感知 → 短期 → 长期` | 改为三层沉淀骨架 + 另外五层；注明分层稀疏默认关闭 |
| `docs/memory.md:3` | `Marguerite 采用三层记忆架构` | 改为完整 7+1，明确三层仅是骨架 |
| `docs/memory.md:39,43-62` | 固定 `0.35` 余弦门；感知→短期→长期命中即停；低置信度触发 LLM 重新归纳 | 按现役实现改为两路证据、相对截断、八层按开关检索、1200 token 总预算；无命中不伪造、不额外调用 LLM |
| `docs/memory.md:8,16,27,69-76` | 感知层只写 SQLite；后台维护索引；配置只列三项 | 补主链 context JSON 台账、会话落盘沉淀、auto_capture/tiered/七项楼层开关 |
| `docs/architecture.md:20` | `memory/ # 三层记忆` | 改为 `7+1 记忆楼层（三层沉淀骨架 + 五个扩展层）` |
| `docs/architecture.md:132-135` | `三层记忆，分层检索（感知 → 短期 → 长期）` | 改为完整八层及各实现文件 |
| `docs/architecture.md:202` | 数据流只写感知→短期→长期 | 保留骨架，补召回/跨项目/行为/分层稀疏/经验按开关注入 |
| `docs/development.md:37` | `MCP · 三层记忆 · 四层护栏` | 改为 `MCP · 7+1 记忆楼层 · 四层护栏` |
| `docs/PRODUCT.md:33` | `记忆与技能本地闭环：三层记忆` | 改为 7+1 并列全八层 |
| `website/docs.html:655` | `感知、短期、长期三层记忆` | 官网改为 7+1，同时保留三层骨架与本地向量说明 |
| `core/src/memory/gateway.rs:315-363` | 状态注释和返回值只有七层，缺 `tiered` | 增加第 8 项及 `tier_counts()` 的真实总数；不是硬编码一个“8”展示 |
| 六语 `webui/src/locales/*.json:1557,1575-1583` | `Audit the seven...` / `审计七层...`，标签缺 `tiered` | 六语全部改为 7+1，并复用各语言已有的 tiered 名称 |

官网补充：`website/site-config.js` 无 memory 宣称；`website/index.html` / `index.en.html` 只有不分层数的 layered memory，不存在另一个隐藏数字。官网命中“三层缓存”的位置与记忆楼层无关，未误改。

## 7. 其他现行文件：不是同一口径，不能机械替换

| 文件与行号 | 原文与数字 | 判定 |
|---|---|---|
| `docs/internal/PHASE_E_PROGRESS.md:9` | `既有 core/src/memory/ 三层记忆底座` | **可成立的骨架口径**，不是产品总层数；保留 |
| `docs/decisions/OPEN-DECISIONS.md:52` | `收口“记忆 5 层仅 project 实装”差距` | 2026-08-08 已解决事项的历史问题描述，不是当前层数宣称；保留原文 |
| `docs/design/2026-11-04-license-channel-contract.md:161,177` | `8 层记忆有 RPC 和开关 ≠ 8 层质量已重做`；能力状态 `partial` | 与本次证据纪律一致；保留 |
| `docs/research/2026-11-07-harness-capability-matrix.md:12` | `8 层记忆的唯一事实源与开关` | 与实现一致；保留 |
| `docs/research/2026-11-03-mausbot-rakazo.md:102,345` | `8 层可开关` / `8 层记忆注入有楼层开关` | 与实现一致；保留 |
| `docs/audit/2026-11-02-chat-export-gap-list.md:165` | `7 层记忆 + 经验（8 层）` | 层数一致；其旧验证结论由本报告的新鲜证据与经验层缺口进一步限定 |
| `docs/3D WebGL Agent Workspace.md:552,578` | `七层记忆面板渲染为空` | 当时缺陷记录，描述旧的七层审计面板；不作为当前对外口径，不改历史 |
| `docs/UNIFIED_WORKBENCH_MERGE_PLAN.md:58` | `src/memory/ ← 三层记忆` | 2026-09-02 的目录合并方案，属于历史设计记录；不拿来指导当前层数 |
| `workbench/backend/marguerite_workbench/core_bridge.py:1,5-6,149`、`memory.py:1,40`、`README.md:73`、`cli.py:910`、`frontend/src/{registry.ts:37,api/client.ts:147,features/OverviewPanel.tsx:133,175}` | `7-layer` / L1–L7 | **独立 workbench 的七层**，真实目录是 sensory/short_term/working/episodic/semantic/procedural/meta，不与主引擎 7+1 相加 |
| `core/src/memory/tiered.rs:3` | `三层：L1 感官 / L2 短时 / L3 语义长时` | **tiered 内部结构**，不是完整产品层数；当前生产写入只用 L3，内部 L1/L2 不计入 8 层之外 |

## 8. 归档与会话记录：保留原文，不作为当前宣称

以下位置也能检索到层数，但均为历史、会话导出或外部项目架构。它们不应被机械改成 8，否则是在篡改当时事实或把别的产品的架构写错。

### 8.1 `docs/archive/` 中 Marguerite 自身的历史口径

- `architecture.md:16`：`memory/ # 三层记忆（sensory / short_term / long_term）`。
- `capability-reconciliation.md:153`：`记忆 5 层——仅 project 实装`。
- `external-integration-optimization-plan.md:187`：`memory/ 12 文件…7 层记忆（sensory/short_term/long_term/recall/cross_project/behavior/experience）`。
- `FUNCTIONAL_AUDIT_REPORT_2026-08-11.md:32`：`7 层记忆/上下文/跨项目/压缩/知识蒸馏 | 部分实现`。
- `marguerite-0.1.5-audit-vs-dsh.md:50`：`三层记忆(语义部分)`。
- `qa_prompt_marguerite.md:53`、`qa_prompt_marguerite_v2.md:60`：`三层记忆（感知/短期/长期）`。
- `unified-workbench-architecture.html:269`：`三层记忆`。
- `univagent-consolidation-to-marguerite-v1.md:41,259`：`三层记忆（sensory/short_term/long_term）`、`三层记忆(memory_layers 4层+project)`。
- `UNIFIED_WORKBENCH_DESIGN.md:138`：`memory/ # 三层记忆（感知/短期/长期）`。

### 8.2 `docs/archive/` 中外部产品的层数，不属于本仓当前口径

- `bloom-mode-competitor-deepdive.md:8,64`：hermes-agent `5-layer memory`。
- `external-integration-optimization-plan.md:115`：LeAgent 三层（episodic/semantic/procedural）。
- `external-capability-research.md:20,63`：claude-mem 三层（summary/timeline/observation）。
- `univagent-integration-doc-v1.md:628`、`univagent-consolidation-to-marguerite-v1.md:109,161,192,326`：hermes 五层。

### 8.3 会话导出、QA 与设计讨论

- `docs/继续之前的会话_2026-10-26_11-16.md:40335,40376,40798,41244,41285,42191,42720`：历史 README/QA 摘录中的 `三层记忆`。
- `docs/D_Downloads_Marguerite_qa_prompt_marguerite.md_D_Downloads_Marguerite_qa_pr_2026-10-26_11-16.md:433,5218,6250,12807,14699`：历史 QA 中的 `三层记忆`。
- `docs/分析智能体能力缺陷问题.md:1815,1843,1902,2442` 与根目录 `分析智能体能力缺陷问题.md:74`：当时问题分析中的 `7-layer memory` / `7 层记忆`；不是当前权威架构文档。
- `docs/修复项目模型问题并运行.md:2103`：当时代码盘点中的 `记忆（memory/）：三层——sensory…`。
- `docs/执行稳定后任务.md:10157`、`docs/执行稳定后任务1.md:10157`、`docs/执行稳定后任务222.md:10157`：设计讨论中的另一种 `会话/项目/全局` 三层，不是现役 `layers.rs` 枚举。
- `docs/工作台启动界面设计与实现.md:4643,5084,5101,5114,5226,5773`：当时 UI 巡检记录，明确写 `7 层记忆 + 经验，共 8 层` 及八层名称，与本次结论一致。

`artifacts/` 是不随仓库发布的内部工作记录，本报告没有用其中的旧研究或旧会话导出替代当前代码证据，也没有批量改写这些历史材料。

## 9. 为什么修文档和断链，而不是删层

1. `layers.rs` 是唯一权威枚举，8 个 id 都有真实结构、配置与 RPC；七层已有新鲜注入证据，删层会直接违反“只能多不能少”。
2. 经验层不是“只有界面”：它有 SQLite、显式写入、检索和另一条可注入路径，缺陷是主对话读写分库。正确动作是统一存储路径并补端到端回归，不是把第八层抹掉。
3. 三层不是全错，而是**适用范围被写错**：它仍可准确描述沉淀骨架和 tiered 内部结构。文档应补齐外层完整口径，而不是连这个真实子结构也删掉。
4. 知识库、画像、专家、导入、自学习、缓存和上下文预算各有真实职责。它们不纳入 7+1，但仍以原名称保留在界面与文档中，不属于“悄悄从清单去掉”。

## 10. 实现侧剩余修复方案（按必要性排序）

### P0：经验层写读同库（当前唯一“半成品”根修）

- 权威库选 `Config::data_dir()/marguerite_experience.db`：`memory.save`、自进化、角色上下文、KB 索引、统计已经使用它。
- 在任务禁区解除后，把 `core/src/gateway/chat.rs:2213-2215` 的 `data_dir/memory/experience.db` 改为该权威库；同时把证据采集夹具改为通过正常 `memory_save` 写入，禁止继续用“往读取库直接播种”掩盖断链。
- 新增端到端回归：隔离 config/data 目录 → 调正常 `memory_save` → 只开 experience → 调 `memory_stable_prefix_with_layers` → 断言目标正文进入 System 前缀且快照 `experience.kept=1`；再关闭 experience，断言正文消失。
- 数据保留：若用户机器上已有 `memory/experience.db`，先做备份并按 `(agent_id, signature)` 合并到权威库，冲突保留更新时间较新的条目；不得直接删除或覆盖旧库。是否确有用户数据需先探测，不能凭空声称需要迁移。
- 验证后移除 `docs/memory.md` 的“半成品”边界；在此之前保留，不做全有效宣称。

### P1：观测与证据增强，不改变层数

- 将注入快照的 `long_short` 拆成 `long_term` 与 `short_term`，让 1200 token 预算能逐层归因；需要改 `gateway/chat.rs`，本次只给方案。
- 给每层保留“写入 → 触发 → 输出/检索变化”的常驻测试。现有 `layers_evidence` 是采集器，不应代替断言；tiered 的独立 on/off 测试是必须保留的互补证据。
- `memory.layers.status.reachable` 当前只表示 RPC 列表非空，不等于运行健康。不要把这张卡单独当成有效性的证明；真实有效性仍以 prompt/检索变化为准。
- tiered 内部 L1/L2 当前没有生产写入。若未来把它们作为用户可见能力，应先补真实写入/TTL/晋升证据；现在不把它们虚报成额外两层。

### P2：自动写入口径保持显式

- `auto_capture_enabled=false` 停自动沉淀，但显式 `memory.save` 仍可写，这是既有契约；行为事件目前不归属这个总开关，应在设置说明里写清，避免误解为“所有写入全停”。
- 跨项目的本引擎自动事实写回由 tiered 的 `remember` 触发，tiered 默认关闭时只读外部/既有事实。若产品目标是默认持续学习，应把“事实写回”与“tiered 召回开关”解耦，另行补 A/B 证据；这不是靠改文档能解决的问题。

## 11. 本次已实施的最小改动与验证

已改：后端状态与测试、六语 locale、当前 README 两份、`docs/memory.md`、`docs/architecture.md`、`docs/development.md`、`docs/PRODUCT.md`、`website/docs.html`，以及本报告。未改 `core/src/plan/`、`core/src/guard/`、`core/src/gateway/methods.rs`、`core/src/gateway/chat.rs`，未 commit。

新鲜验证：

- `memory::gateway::tests`：**9 passed / 0 failed**，包含 8 个 id、RPC 数组、真实 count 形状与前端标签键；退出码 0。
- 初次前端记忆相关测试：**9 passed / 0 failed（3 files）**；14 项架构守卫全部退出 0，六语 key parity 通过。
- 追加 `MemoryLayersPanel` 的 tiered 渲染测试：**2 passed / 0 failed（1 file）**，确认第 8 层名称、真实 count 与 reachable 能实际渲染；完整 `npm run typecheck` 的 14 项架构守卫再次通过，但 `vue-tsc` 退出 2：6 个错误全部位于未编辑的 `src/lib/rpcErrors.test.ts` 与 `src/views/LocalModelsView.test.ts`，本次记忆文件没有类型错误。
- `check-readme-claims.py`、`check-doc-cli-drift.py`、`check-capability-claims.py`、`check-doc-size.py`：均退出 0。
- `check-website-claims.py`：退出 1，失败为 `field-notes.html` 的代码行数/文件数与三处 43→47 门禁数漂移；`check-doc-links.py`：退出 1，失败为另一份多媒体研究文档两条缺失相对链接。它们不在本次编辑行，未为追求表面全绿扩大改动。
- 本次没有运行完整 `verify.sh --clean --all`，因此不声明全仓完成、全绿或经验层已修复。

---

# 经验层根修结果与边界外红灯（第三次补充）

## 12. 统一权威库：改前红、改后绿

### 12.1 动手前的重叠检查

- 首次执行 `git diff --stat -- core/src/gateway/chat.rs`，记录既有未提交改动为 **477 insertions / 152 deletions**。
- 完整既有 diff 已保存到 `E:\agent-work\memory-layer-audit\chat-pre-approved-existing.diff`，统计保存为同目录 `chat-pre-approved-existing.stat`。
- 逐项检索既有 diff 的经验库路径与相关调用后，2213–2215 没有别人的重叠改动，因此才实施本次根修。

### 12.2 同一条命令的红绿证据

改前与改后执行的都是：

```powershell
cargo test -p marguerite-core --lib gateway::chat::tests::experience_saved_via_rpc_injects_into_new_session_and_preserves_legacy -- --exact --test-threads=1
```

- **改前：退出码 101，0 passed / 1 failed。** 失败断言正是“正常 `memory.save` 的经验必须在新会话读回并注入”。日志同时显示旧库两条经验已经注入，证明不是夹具没写好，而是正常保存库与主对话读取库确实分离。证据：`E:\agent-work\memory-layer-audit\experience-authority-before.log`。
- **改后：退出码 0，1 passed / 0 failed。** 同一个新会话、同一份隔离数据现在同时满足：正常保存的新经验被注入、旧库独有条目被迁移并注入、权威库冲突项保留、旧库冲突版本不覆盖、`experience.migrated.db` 备份存在。证据：`E:\agent-work\memory-layer-audit\experience-authority-after.log`。

### 12.3 生产改动与旧数据语义

- 主对话经验注入已统一读取 `data_dir/marguerite_experience.db`，与正常 `memory.save`、统计、角色上下文和 KB 索引一致。
- `memory/experience.rs` 新增一次性迁移：旧 `data_dir/memory/experience.db` 的独有条目并入权威库；同一 `(agent_id, signature)` 冲突时保留权威库版本；空 signature 条目不会因互相误撞而丢弃。
- 成功后旧文件保留为 `experience.migrated.db`；若该备份名已存在则追加时间戳，不覆盖既有备份。
- 迁移任一步失败都不重命名、不删除旧文件，主对话仅读权威库并记录明确告警：此时**旧库独有且尚未迁入的经验暂时读不到**，不会静默宣称迁移成功。
- 本次测试全部使用独立临时 config/data 目录，没有读取或改写真实用户经验库。

### 12.4 编译与回归

- `cargo check -p marguerite-core --lib`：**退出码 0**。日志仍有一处既存 `core/src/gateway/elevated.rs:81` unused Result 警告，本次未把它伪报为零警告。
- `memory::experience::tests`：**17 passed / 0 failed**，退出码 0。
- 八层证据采集 `layers_evidence_all_on_vs_each_floor_off`：**1 passed / 0 failed**，退出码 0；改后 JSON 中经验层 `hits=1 / kept=1`、`contains.experience=true`。改前后全开前缀 hash 均为 `d0476e00b4fc21d1`，说明旧库迁移后的内容保持一致。
- `git diff --check` 对本次 Rust 与文档改动退出 0。未运行完整 `verify.sh --clean --all`，不据此扩展成全仓全绿声明。

## 13. 边界外红灯移交清单（本次未修）

### 13.1 WebUI typecheck 线：6 个错误

- `webui/src/lib/rpcErrors.test.ts:4`：两个 TS2305 —— `@/lib/rpcErrors` 未导出 `desktopActionFailure`、`requireRpcSuccess`。
- `webui/src/views/LocalModelsView.test.ts:567,599,628,652`：四个 TS2349 —— 表达式不可调用，联合类型中包含无调用签名的构造分支。
- 归属：**webui 类型检查/测试契约线**。证据：`E:\agent-work\memory-layer-audit\webui-typecheck-after.log`。

### 13.2 官网硬事实线：9 处漂移

- `website/field-notes.html`：`rust_lines` 宣称 411,264 / 实测 415,712；`fe_lines` 401,714 / 402,217；`fe_files` 1,450 / 1,452；`py_lines` 465,110 / 470,875；`py_files` 1,019 / 1,045（共 5 项）。
- `website/docs.html`：两条 gate 对账仍为 43 / 实测 47（共 2 项）。
- `website/index.en.html`：`gate_checks` 43 / 实测 47（1 项）。
- `website/field-notes.html`：另有 `gate_checks` 43 / 实测 47（1 项）。
- 归属：**官网事实与发布文案对账线**。证据：`E:\agent-work\memory-layer-audit\check-website.log`。

### 13.3 文档链接线：2 条死链

- `docs/research/2026-11-07-multimedia-workbench/02-wish-workbench-ia.md:30` → `03-action-addressability.md`。
- 同文件 `:571` → `03-action-addressability.md`。
- 归属：**多媒体研究工作台文档链接线**。证据：`E:\agent-work\memory-layer-audit\check-doc-links.log`。

本次未改 `core/src/plan/`、`core/src/guard/`、`core/src/gateway/methods.rs`，未修上述边界外红灯，未 commit。

---

# 三条争议测试对质（第四次补充）

## 14. 对照结论：默认态、隔离性与“摘要”必须分开判定

| 争议 | 对方的判断 | 我此前判断的修正 | 本次测试证据 | 最终怎么定 |
|---|---|---|---|---|
| `tiered` 默认关闭 | 默认关就不能含糊地说默认有效 | **我此前的“真实有效”没有单列默认态，口径不完整，改口。** | `MemoryConfig::default` 与 serde 缺省均为 `tiered_enabled=false`（`persistence/config.rs:203-210,232-242`）；`ResolvedLayers::from_config/load` 直接采用该值（`memory/layers.rs:125-153`）。`memory_dispute_default_config_does_not_load_tiered_recall` 从未改开关的默认配置落盘再加载，断言 `layers.tiered=false`，并证明预置 tiered 条目不进入 prompt：**通过**。另跑 `tiered_memory_on_injects_recalled_block`，显式开启后同一条目真实注入：**通过**。 | **对方对默认态的判断成立。** 八层中默认加载七层；`tiered` 是显式开启后有效的可选层，不能写成“默认八层全生效”，也不能因默认关就说它没有实现。 |
| 行为层串会话 | 全局最近事件可能污染其他会话，与层级隔离冲突 | **我此前只把“全局最近”当局限，没有上升为隔离缺陷；这个判断站不住，改口。** | 改前 `memory_dispute_behavior_prompt_is_session_scoped`：A 的 System 前缀同时出现 A、B 两个唯一动作标记，断言“A 不得读到 B”失败；角色路径独立用例也同样失败。两条日志均为 exit 101。新增 `recent_session_events(session, limit)` 后，主聊天与角色路径都按当前 session 过滤；同一组测试改后 **4/4 通过，exit 0**。 | **对方判断成立，是真缺陷，已最小根修。** `recent_events` 的全局快照仍保留给元智能体监控；`memory.behavior.list` 的显式全局查询能力也没有删除。 |
| 短期层不是会话摘要 | 若只是缓存最近消息，就不能称为会话摘要沉淀 | **我此前把“FTS 检索有效”与“会话摘要”混在了一起，原表述站不住，改口。** | 主链 `consolidate_runtime_memory` 在 `gateway/chat.rs:1640-1667` 取 `all.last()` 原文；`store_session_scoped` 在 `short_term.rs:398-446` 只写 `summary/search_text/message_count`，没有保存 messages 正文。`memory_dispute_short_term_stores_snapshot_not_history` 断言末条快照可检索、消息数为 2、较早消息唯一词检索为空：**通过**。 | **对方判断成立。** 不删层，也不伪造摘要能力：本层正名为“末条消息快照的跨会话 FTS 检索”。现行 `docs/memory.md`、`docs/architecture.md`、楼层元数据与六语界面说明均已改为该口径。 |

## 14.1 行为缺陷的改前红、改后绿

改前同一过滤命令：

```powershell
cargo test -p marguerite-core --lib memory_dispute -- --nocapture --test-threads=1
```

- 改前：**2 passed / 1 failed，exit 101**。失败内容明确包含 `SESSION_A_PRIVATE_ACTION_51a8cf` 与 `SESSION_B_PRIVATE_ACTION_92bd40` 同时进入 A 的前缀。证据：`E:\agent-work\memory-layer-audit\dispute-before.log`。
- 角色路径改前：**0 passed / 1 failed，exit 101**，A 同样读到 B。证据：`E:\agent-work\memory-layer-audit\behavior-role-before.log`。
- 根修后：**4 passed / 0 failed，exit 0**，覆盖默认 tiered、短期快照、主聊天双会话、角色路径双会话。证据：`E:\agent-work\memory-layer-audit\dispute-final.log`。

生产改动只有一处新读取语义：`recent_session_events`（`core/src/memory/behavior.rs`）复用既有 `timeline(Some(session), limit)`；主聊天和角色上下文分别改调它。没有改事件结构、存储文件、全局监控 RPC 或其他记忆楼层。

## 14.2 本次定向回归与边界

- `tiered_memory_`：**2 passed / 0 failed**，关时不注入、开时真实注入。
- `agent::role_context::tests`：**10 passed / 0 failed**。
- `memory::`：**274 passed / 0 failed / 1 ignored**；ignored 不计入通过。
- `MemoryFloorsPopover.test.ts`：**6 passed / 0 failed**。
- 六语 JSON 逐个解析及旧“会话摘要”文案反例检查：exit 0；`node scripts/check-i18n.mjs`：exit 0。
- `cargo check -p marguerite-core --lib`：exit 0；仍有既存 `gateway/elevated.rs:81` unused Result 警告。
- `git diff --check`：exit 0。全仓 `cargo fmt --all -- --check` 仍有大量既存格式差异，未为本次三条争议格式化整个工作区，也不宣称该检查通过。
- 未运行 `scripts/verify.sh --clean --all`，所以这里只声明上述定向测试与编译证据，不扩展成全仓全绿。所有双会话标记均为无隐私测试常量，台账使用临时目录并在测试结束恢复原进程状态。

---

# 短期滚动摘要实现与三组质量门槛（第五次补充）

## 15. 热区、实现与默认值

- 动手前再次保存 `chat.rs` diff：仍为 **670 insertions / 157 deletions**；前后两份 diff 的 SHA256 均为 `A1E716682F5EF6F94F575A813CA75A1E87758C9EA41B257A1AE149643D4174CE`，确认目标段未被其他改动覆盖。快照在 `E:\agent-work\memory-layer-audit\chat-pre-summary-{existing,approved}.diff`。
- 按批准只改 `chat.rs` 两处：构造短期记忆时注入 `rolling_summary_from_config()`；更新末条快照注释。`consolidate_runtime_memory` 的运行逻辑未改。
- 新实现位于 `short_term.rs`：上一份 v1 摘要 + 当前完整窗口滚动合并；目标/进展/决策/下一步/工具条目带 `session#mN`；旧内容只标 `legacy-snapshot`；空内容或来源校验失败逐字回退。生产开启路径为 **600 字符有界摘要**，6000 字符无界实现仅作测量对照。
- **默认仍为关闭**：`MemoryConfig`、缺字段 serde 和 `ShortTermMemory::new` 都回落 false。关闭后 `summary/search_text/message_count` 与旧实现逐字一致，并有数据库字段级测试。

## 15.1 改前红、改后绿

- 首轮 5 条契约在旧实现上为 **2 passed / 3 failed，exit 101**：窗口决策丢失、第二轮覆盖第一轮、legacy 被覆盖。实现后 7 条全部通过；随后普通中间消息反例先失败后通过。
- 有界摘要两条反例在 6000 字符实现上失败：低信号寒暄/状态未过滤、600 字符硬上限不存在。加入显著度优先级与 600 字符上限后 **2/2 通过**；每条保留内容仍必须通过 ref 校验。
- `memory::short_term::tests` 当时完整模块为 **33 passed / 0 failed**，包含 FTS、迁移、bot 作用域、淘汰、滚动摘要与测量测试；不是全仓测试。
- `git diff --check`：**exit 0**。

## 15.2 同一语料、45 查询、12 负向 prompt：旧 / 无界 / 600 字符有界

判定线在测量前固定为：**有界摘要宏精度 ≥0.7083、负向误注入 ≤2、hit@5 >18，三项同时满足才允许默认开启**。

| 模式 | hit@5 / 真命中 prompt | 宏平均注入精度 | 负向误注入 prompt（12 条中） | 注入行 | 正确行 | 摘要估算 token 总量 |
|---|---:|---:|---:|---:|---:|---:|
| 旧末条快照 | 18 | 0.7083 | 2 | 26 | 18 | 345 |
| 无界 6000 字符 | 34 | 0.6111 | 5 | 64 | 34 | 3168 |
| 有界 600 字符 | 32 | 0.6077 | 5 | 63 | 32 | 2948 |

证据：`E:\agent-work\memory-layer-audit\rolling-summary-three-way.log`，测试 `print_rolling_summary_prompt_ab` 输出 `SHORT_TERM_ROLLING_AB` JSON，exit 0。

**当前结论：实现保留、默认关闭，主要问题是候选质量而非单纯体量。** 600 字符上限确实触发，但三组检索测量没有模拟最终 1200 字 prompt 裁剪，不能据此排除所有预算影响。小样本显示同一误命中在旧快照、无界和有界三版中持续存在，继续调参没有当前证据支持。滚动实现保留为默认关闭的显式实验路径，默认生产行为继续使用旧末条快照。

## 15.3 上限触发、单次注入与来源真命中率

先纠正一处口径：上表的 345/3168/2948 tokens 是 **15 份会话摘要的总和**，不是一次 prompt 注入量。600 字符限制的是每个会话的一份摘要，不是全局 prompt 预算。

- 截断实例：`bounded_summary_hard_cap_keeps_all_output_lines_traceable` 实际输出 **555 字 / 740 估算 tokens**，末尾为“其余条目因输出预算省略”；保留条目仍带 `bounded-cap#mN`。证据：`bounded-cap-example.log`。
- 三条查询的三模式诊断（不重跑 45+12）：`diagnose_bounded_injection_sizes`，证据：`injection-three-mode-examples.log`。

| 查询 | 旧快照：字/tokens（结果） | 无界：字/tokens（结果） | 600 字有界：字/tokens（结果） |
|---|---|---|---|
| 改写后旧摘要为何仍命中 | 0/0（无返回） | 683/201（真命中） | 585/188（真命中） |
| Rust 链表反转（负向） | 76/20（误命中） | 714/209（**同一误命中**） | 600/192（**同一误命中**） |
| SQL top 10 客户（负向） | 0/0 | 0/0 | 0/0 |

这组小样本证明：上限真实生效且单轮体积下降，但同一错误候选不随压缩消失。它支持“候选相关性过滤不足”，也提醒误命中并非摘要独有——旧原文同样会因 Rust 词面碰撞命中 Rust gateway。

按 45 查询既有聚合结果重算**行级真命中率**（正确行 / 注入行）：

| 来源 | 正确行 / 注入行 | 行级真命中率 | 错误行 |
|---|---:|---:|---:|
| 原文末条快照 | 18 / 26 | 69.23% | 8 |
| 无界滚动摘要 | 34 / 64 | 53.13% | 30 |
| 600 字有界摘要 | 32 / 63 | 50.79% | 31 |

因此，当前可证实的是：滚动摘要扩大候选集后，错误族候选增长，行级真命中率下降；最终 1200 字 prompt 裁剪对 A/B 的进一步影响未被这三组检索数据覆盖。结论限定为**候选质量有直接证据，生产预算影响未充分测量**，不再调参。

文档已同步三处口径：`docs/memory.md` 的窗口/refs/回退与三组数据、`docs/architecture.md` 的默认快照 + 可选摘要、`memory/layers.rs` 与六语楼层说明的“可选且默认关闭”。

---

# tiered 生产注入 A/B 与默认值建议（第六次补充）

## 16. 同一 75 语料、45 正向查询、12 负向 prompt

测试 `print_tiered_prompt_ab` 直接走生产 `inject::recall_with_plan + render`：`top_k=3`、单段 1200 字预算；查询从不入库，避免自匹配。off 与主聊天一致，整段 tiered 前缀省略。token 是仓库的预算估算与校准估算，**不是 provider 实测**。证据：`E:\agent-work\memory-layer-audit\tiered-prompt-ab-final.log`，exit 0。

| 指标 | off | on：45 正向 prompt | on：12 负向 prompt |
|---|---:|---:|---:|
| 有真命中的 prompt | 0 | 33（hit@3 = 73.33%） | 0 |
| 有注入的 prompt | 0 | 40 | 5 |
| 注入条目 | 0 | 104 | 9 |
| 正确条目 | 0 | 69 | 0 |
| 错误条目 | 0 | 35 | 9 |
| 行级真命中率 | — | 66.35% | 0% |
| 宏平均注入精度 | — | 0.6583 | 0 |
| 负向误注入 prompt | 0 | 0 | 5 / 12（41.67%） |
| 预算估算 token 增量 | 0 | 6270 | 659 |
| 校准估算 token 增量 | 0 | 3468 | 364 |

57 条 prompt 合计增量为 **6929 预算估算 tokens / 3832 校准估算 tokens**，平均分别为 **121.56 / 67.23 tokens 每条**；正向 45 条的预算估算平均为 **139.33 tokens 每条**。这些数字只测 tiered 片段的增量，不包含其他记忆层。

## 16.1 默认值建议：保持关闭

建议不是“因为保守”，而是三项实测代价同时存在：

1. 正向注入中 **35 / 104 = 33.65%** 为错误族条目；
2. 无相关语料时 **5 / 12 = 41.67%** 的负向 prompt 仍发生误注入；
3. 在以上错误率下，每条 prompt 仍新增平均 **121.56 预算估算 tokens**。

开启确实把真命中从 0 提到 33/45，但这组数据没有证明它适合无差别默认开启。**默认保持 `memory.tiered_enabled=false`；需要更高召回、且能审查弱相关候选的工作流可显式开启。** 该建议不改变 tiered 已实现、可召回的能力，也不删除任何楼层。

## 16.2 最终非测量回归与热区复核

- 为避免重复刷数，最终回归显式跳过 `print_rolling_summary_prompt_ab`、`diagnose_bounded_injection_sizes`、`print_tiered_prompt_ab`。其余 `memory::` 回归为 **286 passed / 0 failed / 1 ignored**，ignored 不计入通过；聊天 `memory_dispute` 为 **4 passed / 0 failed**。
- `cargo check -p marguerite-core --lib`：exit 0，仅剩既存 `gateway/elevated.rs:81` unused Result 警告；新增的测试专用无界构造器已限制在 `#[cfg(test)]`，不增加生产警告。
- `git diff --check`、`check-doc-size.py`、六语检查、报告落盘门禁均为 exit 0。
- `chat.rs` 最终 numstat 为 672/158；与批准前 diff 逐行比对，只有开关注入和注释两个 hunk 变化。增量数字来自原开关注入行被替换为两行（+2/-1），没有第三个代码改动点。
- 未运行 `scripts/verify.sh --clean --all`，不声称全仓全绿；未 commit。

---

# 仅兜底策略与最终判定（第七次补充，记忆收口）

## 17. 从额外候选改为原文零命中才补位

- 新增 `fallback_summary_never_expands_original_hits`：旧实现查不到独立原文快照，改前 exit 101；双轨存储与兜底检索实现后 exit 0。原文有命中时只返回原文，原文零命中时才返回摘要，同一查询不合并两套候选。
- `summary/search_text` 永远保留末条原文；新增 `rolling_summary/rolling_search_text` 与独立 FTS 表。开启摘要不再覆盖原文，关闭时原三字段逐字保持旧行为。
- 原文与摘要两个索引在更新、删除、容量淘汰时都同步撤旧写新；淘汰路径仍只做逐行 delete，不做全表 rebuild。短期模块最终 **36 passed / 0 failed**。
- 生产开启路径固定为仅兜底；旧的“额外候选”行为只在测试对照中复现，不再作为生产策略。

## 17.1 四组同库、45 查询、12 负向 prompt

判定线保持不变：**宏精度 ≥0.7083、负向误注入 ≤2、hit@5 >18，三项同时满足才允许默认开启**。证据：`E:\agent-work\memory-layer-audit\rolling-summary-four-way.log`，exit 0。

| 模式 | hit@5 | 宏平均精度 | 负向误注入（12 条中） | 返回结果估算 tokens（45+12） | 15 份库存摘要估算 tokens |
|---|---:|---:|---:|---:|---:|
| 旧末条快照 | 18 | 0.7083 | 2 | 696 | 345 |
| 无界额外候选 | 34 | 0.6111 | 5 | 15128 | 3168 |
| 600 字额外候选 | 32 | 0.6077 | 5 | 13923 | 2948 |
| **600 字仅兜底** | **26** | **0.6154** | **5** | **4757** | **2948** |

“返回结果 tokens”按每个查询实际返回的摘要逐条求和，避免再把 15 份库存总量误当成一次注入量。

## 17.2 最终处理：部分满足，默认关闭，不再实验

- hit@5：**26 > 18，通过**。
- 宏精度：**0.6154 < 0.7083，未通过**。
- 负向误注入：**5 > 2，未通过**。

因此属于用户定义的“只满足部分”，不是“全不过”：**保留实现但默认不启用**，差距是精度与负向误注入。默认 `memory.short_term_rolling_summary_enabled=false` 不变，不再开新实验。`tiered_enabled=false` 也保持不变。记忆项按此收口。

最终非测量回归：`memory::` **287 passed / 0 failed / 1 ignored**，聊天 `memory_dispute` **4/4**；短期模块 **36/36**。`cargo check`、`git diff --check`、六语检查、文档大小与报告落盘门禁均 exit 0；仅剩既存 `gateway/elevated.rs:81` 编译警告。未运行全量 `--clean --all`，未 commit。
