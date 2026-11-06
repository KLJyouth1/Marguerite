# 记忆增强方案（2026-11-02）：从全景图空白到 P0/P1/P2

> 依据：[`docs/research/2026-11-02-memory-neuro-scan.md`](../research/2026-11-02-memory-neuro-scan.md)
> 原则：**先成体系，再补强**。先画「记忆—上下文—意图」全景图，把外部点子映射到空白/薄弱处，
> 再排优先级；禁止零散加功能。
> 边界：不碰 `core/src/agent/*`、`core/src/team/*`、`core/src/orchestration/mod.rs`、
> `webui` 的 `ChatView` / `ChatComposer` / `chat-view.css` / `base.css`；不 commit/stash/切分支；
> 不新增第三方依赖；新模块默认 feature flag 关闭。

---

## 0. 实施原则（先读这四条）

1. **默认关闭，可观测**：任何会改变 prompt 前缀的记忆能力，默认关闭；开启后必须能在设置页/
   RPC 看到「开没开、为什么、命中哪一路」。这是本仓 `memory.tiered_enabled` 的既有纪律。
2. **确定性优先**：能在规则层解决的，不调 LLM；同一输入必须得到同一输出（不读时钟、不用随机）。
   需要时间就由调用方传 `at`，这是 `promote.rs` / `synapse.rs` 已经钉住的测试纪律。
3. **只失效不删除**：记忆条目过期只降级/关闭 `valid_to`，保留 `superseded_by` 与证据；
   删除不可逆，必须单独走用户显式操作。
4. **不污染旧路径**：`memory/scoring.rs` 的「词面优先 + 相对截断」有 `recall_probe` 实测依据，
   新信号只能加在**新事实层**，不能直接改旧公式；改旧公式必须先让常驻回归变红。

---

## 1. 全景图上的 9 个空白（编号即方案锚点）

| ID | 空白 | 现状证据 | 外部参照 | 补完解决什么 |
|---|---|---|---|---|
| G1 | 检索意图 → 记忆预算 | `crate::intent` 只做任务类型；`inject::recall` 固定 top_k=3/1200 | LeanMem、DoorDash | 不同查询不再共用一条流水线；闲聊不取记忆，回忆/调试拿够预算 |
| G2 | 跨谓语冲突/双时态 | `writeback` 只做同 key `superseded_by` | Graphiti、Eywa、supermemory | 「SQLite→Postgres」这类事实能失效旧值，而不是两条同时活跃 |
| G3 | L1→L2 投影 | L1 会话消息与 L2 长期画像之间只有「够长/显式记住」单闸门 | LeanMem、Memobase、MemOS | 用户重复表达的偏好能沉淀成画像，而不是靠向量碰运气 |
| G4 | 核心块常驻 | `gateway/chat::memory_stable_prefix` 全是召回拼接，无硬预算核心块 | Letta | 省 token：稳定画像常驻，外部记忆只给元数据 |
| G5 | 轻量实体图/多跳 | `core/src/e/recall.rs` 只有 `KeywordRecall`；`kb` 无图 | HippoRAG、LightRAG | 「谁和谁有关」的多跳召回；不做 GraphRAG 全量社区 |
| G6 | 写入节流 | 每条消息 `inject::remember` → `writeback` 重写 JSONL | Memobase BufferZone | 降低写放大与重复候选；flush 后立即可读 |
| G7 | observer/observed scope | scope 只有 project/session | Honcho | 多 agent 时每个 agent 只读自己的观察视角；默认单视角不改变行为 |
| G8 | 会话收尾蒸馏/归档 | `persistence/session.rs` 有 summary/state，无结束蒸馏 | Cognee `improve`、MIRIX `auto_dream` | 会话结束把「被采纳的经验」升级为长期记忆；过期会话可归档 |
| G9 | 中毒隔离/可删溯源 | `writeback` 有 `superseded_by`，无删除/隔离 UI 与来源校验 | HN 共识、Eywa | 错误记忆可隔离、可删除、可查「哪条原话导致它」 |

**不在本轮**：参数级记忆（MEMIT/LoRA）、GraphRAG 全量社区摘要、MemOS 三平面/KV-cache 激活、
多 agent 每记忆一专职 agent。理由见 research §7「不采用」。

---

## 2. P0（本轮已落地 3 项）

> 选择标准：**低冲突**（新增文件为主）、**默认关闭**、**自带单测**、**不依赖外部服务**。
> 三项都在 `core/src/memory/`，不触碰并行会话的 `agent/team/orchestration` 与 `webui`。

### P0-1 检索意图 → 记忆预算（G1）

- **文件**：新增 `core/src/memory/retrieval_intent.rs`；接线改动
  `core/src/memory/inject.rs`（`recall` 选择计划 + 新增 `recall_with_plan`）。
- **改动点**：
  - `MemoryIntent` 8 类（Correction/Preference/Decision/Recall/Debug/Research/TaskAction/Chat）；
    枚举顺序即消歧优先级；`classify` 输出**有序多意图**，不吞并。
  - `RetrievalPlan { top_k, char_budget, include_profile/events/records/behavior, reason }`；
    多意图取预算最大值、层级开关并集；上限 `MAX_TOP_K=6`、`MAX_CHAR_BUDGET=2000`。
  - `recall`：开关关闭时用 `RetrievalPlan::legacy()`（top_k=3/1200，与改前逐字节等价）；
    开启时用 `plan(query)`。`plan.top_k==0` 直接返回 `None`，**不检索**。
- **收益**：闲聊/寒暄不再注入记忆；回忆/调试拿到更大预算；纠正/偏好优先于任务动作；
  计划可日志解释（`reason`）。
- **风险**：线索表是规则，可能漏判（落到 Chat 不取记忆）或误判（多取一点预算）。
  缓解：默认关闭；`reason` 可观测；`legacy` 可一键回退；不改变旧打分。
- **依赖**：无新依赖；不读环境以外状态；`inject.rs` 单例锁沿用 `test_guard`。
- **验收**：
  - `cargo test -p marguerite-core --lib memory::retrieval_intent::tests` **13 passed / 0 failed**；
  - `cargo test -p marguerite-core --lib memory::inject::tests` **10 passed / 0 failed**
    （含「闲聊计划不注入」接线守卫）；
  - 开关关闭时 `recall` 行为与改前一致（legacy 常量 3/1200）。
- **状态**：**已落地**（默认关闭，`MARGUERITE_FEATURE_MEMORY_INTENT_POLICY=1` 开启）。

### P0-2 证据优先的双时态事实台账（G2）

- **文件**：新增 `core/src/memory/temporal.rs`。
- **改动点**：
  - `Evidence { source, quote, captured_at }`；`Fact { id, subject, predicate, object,
    valid_from, valid_to, confidence, evidence[], superseded_by }`。
  - `resolve(existing, candidate)`：重复 → 不插入；无冲突 → 独立；冲突 → 按
    「置信度 → 证据条数 → 生效时间 → id」裁决。
  - `apply`：胜者插入；败者旧事实 `valid_to = candidate.valid_from`、`superseded_by = 胜者 id`；
    **永不删除**。
  - `active_at(facts, at)` 只回 `[valid_from, valid_to)` 内的事实。
- **收益**：跨谓语事实可失效；低置信候选不能覆盖用户原话；历史可追溯；为 P1 接线
  `writeback` 提供裁决内核。
- **风险**：只处理「同主语+同谓语」冲突；跨谓语逻辑矛盾不猜（明确边界）。
  置信度由调用方给，本模块不评估来源可信度。
- **依赖**：`serde`（已有）；无文件 IO（持久化由 P1 接）。
- **验收**：`cargo test -p marguerite-core --lib memory::temporal::tests`
  **13 passed / 0 failed**；特别钉住「旧事实不删除」「低置信不覆盖」「三次替代后只剩最后一条活跃」。
- **状态**：**库层已落地**；**不提供运行时开关**（原 `MARGUERITE_FEATURE_TEMPORAL_FACTS`
  已删除：模块尚未接 `writeback`，留开关等于假承诺）；接线时再补开关与门禁（P1-1）。

### P0-3 L1→L2 会话投影（G3）

- **文件**：新增 `core/src/memory/projection.rs`。
- **改动点**：
  - `MemoryKind::{Profile, Event, Record}`；`ProjectionInput { role, text, at }`；
    `ProjectionCandidate { kind, key, text, importance, confidence, source_index, explicit, reason }`。
  - 只投影 `role=="user"`；跳过 <8 字符、寒暄、问句；按
    correction/profile/decision/event/record 优先级分类。
  - `merge` 按 key 去重：更重要 → 更可信 → 更早来源。
  - `to_entry` 转 `promote::Entry`，可直接过 `promote::decide` / `writeback`。
- **收益**：用户重复偏好可沉淀为画像；决策/纠错有可核对记录；事件带时间线；每条候选可回指
  原消息下标与理由。
- **风险**：规则可能漏掉隐式偏好；`importance` 是启发式，不保证「事实为真」。
  缓解：默认关闭；只产出候选，不直接落盘；落盘仍过 `promote` 闸门。
- **依赖**：复用 `memory::promote::{Entry, gate_score}` 与 `MemoryTierVariant`；无新依赖。
- **验收**：`cargo test -p marguerite-core --lib memory::projection::tests`
  **15 passed / 0 failed**；特别钉住「assistant 消息不投影」「问句不投影」「同 key 不重复」
  「to_entry 过 KEEP 闸门」。
- **状态**：**库层已落地**；**不提供运行时开关**（原 `MARGUERITE_FEATURE_L1_L2_PROJECTION`
  已删除：模块尚未接会话写入路径，留开关等于假承诺）；接线时再补开关与门禁（P1-2）。

---

## 3. P1（下一阶段，按依赖顺序）

### P1-1 把 temporal 接进 writeback（G2 收口）

- **改动点**：`memory/writeback.rs` 的 JSONL 记录增加 `valid_from/valid_to/confidence/evidence`；
  写入前调用 `temporal::resolve`；读取默认 `active_at(now)`；旧记录兼容（缺字段按 `None`）。
- **收益**：跨谓语事实真正失效；检索不再同时回两条矛盾值。
- **风险**：JSONL 迁移；并发写；旧记录语义变化。缓解：feature flag；迁移只加字段不删；
  单写者 + 原子 rename（复用 `persistence` 的原子写）。
- **依赖**：P0-2。
- **验收**：同一 scope 三条事实写后只回最后一条；旧 JSONL 读回不丢；`sessions.export` 仍可用。

### P1-2 投影接会话写入路径（G3 收口）

- **改动点**：在会话回合结束处调用 `projection::project`（只读消息切片），候选过
  `promote::decide` 后写 `writeback`；默认关闭。
- **收益**：L1→L2 真正运行，而不是库层摆着。
- **风险**：回合结束点分布在 `agent/runtime.rs`（**禁改**）与 `gateway/chat.rs`；
  只能接 `gateway/chat.rs`，会漏 CLI/agent 路径。缓解：先在网关路径启用，flag 控制；
  agent 路径等并行会话结束后再补。
- **依赖**：P0-3；`gateway/chat.rs` 可用（不在禁改清单）。
- **验收**：网关会话 10 轮后，重复偏好形成 1 条 Profile；`source_index` 可回指原消息；
  关闭 flag 行为不变。

### P1-3 只读核心块 + 元数据注入（G4）

- **改动点**：`memory/cross_project.rs` 增加 `core_block()`：从事实库取
  Profile/高重要度 Record，按硬字符预算（1200–1600）渲染；`gateway/chat::memory_stable_prefix`
  在稳定前缀里先放核心块，其余记忆只放「类型+时间+一行摘要+取回入口」。
- **收益**：省 token；稳定画像常驻；外部记忆正文按需取。
- **风险**：核心块漂移/污染；与既有五路重复。缓解：核心块只读（模型不能改）；
  去重按 key；预算硬截断；设置页可查。
- **依赖**：P0-3（Profile 来源）、P1-1（事实状态）。
- **验收**：20 轮后核心块 ≤ 预算；外部记忆行不含正文；同一事实不重复出现。

### P1-4 轻量实体图（G5）

- **改动点**：新增 `memory/entity_graph.rs`：从 `temporal::Fact` 的 subject/object 建邻接表，
  边权 = 共现次数；检索时 query 实体命中 → 1 跳邻居扩展；存储用 JSONL（不引图数据库）。
- **收益**：多跳召回（「A 的负责人是谁」→ A→负责人）；比 GraphRAG 轻。
- **风险**：实体消歧误合并；图膨胀。缓解：只从**已裁决事实**建图；实体名归一化；
  边数上限；默认关闭。
- **依赖**：P1-1。
- **验收**：两跳查询能召回直接检索漏掉的条目；图条目上限生效；关闭 flag 行为不变。

### P1-5 写入缓冲（G6）

- **改动点**：`memory/write_buffer.rs`：按会话攒 N 条或 T 秒，批量投影+闸门+写 JSONL；
  `flush` 保证 read-your-write；崩溃后从会话表重建未 flush 消息。
- **收益**：100 条消息写入次数 ≤10；重复候选在 flush 时合并。
- **风险**：异步滞后；进程崩溃丢未 flush。缓解：原始消息已在 sessions 表，可重建；
  `flush` 公开入口；单写者。
- **依赖**：P1-2。
- **验收**：写入次数下降；flush 后立即可读；崩溃恢复测试通过。

### P1-6 observer/observed scope（G7）

- **改动点**：事实记录加 `observer`/`observed` 可选字段；默认 `main-agent`/`user`；
  检索按当前 observer 过滤。单机默认行为不变。
- **收益**：为多 agent 共享记忆做结构性隔离；隐私边界清晰。
- **风险**：字段膨胀；旧记录缺字段。缓解：`serde(default)`；默认单视角；
  多视角启用是 P2。
- **依赖**：P1-1。
- **验收**：同一条事实在 A/B 视角检索可不同；默认配置结果与现在一致。

### P1-7 会话收尾蒸馏/归档（G8）

- **改动点**：会话结束（或空闲 T 分钟）时，把「被采纳的经验/决策/纠错」投影为长期候选；
  过期会话按策略归档（不删除）。接 `gateway` 的会话关闭路径，flag 控制。
- **收益**：解决抖音痛点 P1（跨会话失忆）；会话不再无限增长。
- **风险**：结束点不统一（CLI/TUI/网关）；误蒸馏。缓解：只处理高置信候选；
  `source_index` 可回溯；flag 关闭。
- **依赖**：P1-2。
- **验收**：结束一个含 3 条决策的会话，长期库多 3 条 Record；归档后原会话仍可恢复。

### P1-8 中毒隔离与可删溯源（G9）

- **改动点**：`memory/quarantine.rs`：对 `writeback` 候选做「与现有活跃事实矛盾 +
  无证据 + 低置信」三条件隔离；隔离区不参与召回；提供 `memory.quarantine.list/approve/drop`
  只读/显式操作 RPC；删除必须显式。
- **收益**：HN 共识的「可删/可溯源」；中毒不会级联到 skill/执行记录。
- **风险**：误隔离。缓解：隔离不等于删除；可 approve；RPC 只读 + 显式 drop；
  默认关闭。
- **依赖**：P1-1。
- **验收**：低置信矛盾候选进隔离区、不参与检索；approve 后进活跃库；drop 留审计行。

---

## 4. P2（等 P1 稳定后再做）

| ID | 项 | 改动点 | 收益 | 风险 | 验收 |
|---|---|---|---|---|---|
| P2-1 | 激活先验（Soar/ACT-R） | `memory/scoring.rs` 之外新增 `activation.rs`，`B_i=log(Σt^-d)` 作为第二路重排加分，默认权重 0 | recency/frequency 先验；老但常命中的记忆不被压死 | 魔数换域失效 | `recall_probe` hit@5 不降；权重 0 行为不变 |
| P2-2 | 社区/主题摘要 | 离线批处理，对事实库做主题聚类 + 摘要，产物只读 | 长周期综述 | 全量重建贵 | 构建 token 有上限；可增量 |
| P2-3 | 多视角记忆 | 启用 observer/observed 多视角；每个 agent 只读自己的观察 | 多 agent 共享/隔离 | 一致性与隐私 | 结构性隔离测试；越权读为 0 |
| P2-4 | 记忆导出/导入 | 事实库 + 核心块导出为 Markdown；导入去重 | 可迁移、可 diff | 双源漂移 | 导出→导入 roundtrip 一致 |
| P2-5 | 参数级记忆 | **不采用**，只保留调研结论 | — | 不可审计/对齐税 | 不实施 |

---

## 5. 依赖与排期

```text
P0-1 检索意图 ─────────────┐
P0-3 投影 ────────┐        │
                  ▼        ▼
P1-2 投影接线 ──► P1-5 写入缓冲 ──► P1-7 会话收尾
P0-2 双时态 ──► P1-1 writeback 接线 ──► P1-3 核心块
                              ├─► P1-4 轻量实体图
                              ├─► P1-6 observer/observed
                              └─► P1-8 中毒隔离
P1-3/P1-4/P1-8 稳定 ──► P2-1 激活先验 / P2-2 社区摘要 / P2-3 多视角 / P2-4 导出
```

**先做 P1-1（temporal 接线）再做 P1-3（核心块）**：核心块要读「当前为真」的事实，
没有双时态就会把已被替代的旧值放进常驻区，那是最难排查的污染。

---

## 6. 风险与回退

| 风险 | 触发信号 | 回退 |
|---|---|---|
| 意图规则漏判导致该取不取 | 用户反馈「它忘了刚才说的」 | 关闭 `MARGUERITE_FEATURE_MEMORY_INTENT_POLICY`，回到 legacy 3/1200 |
| 投影产生垃圾记忆 | 长期库出现无来源/低价值条目 | 不落盘（模块尚未接线）；接线后隔离区 drop |
| 双时态迁移破坏旧 JSONL | 读回缺字段/解析失败 | 不回退：JSONL 只加字段不删，旧记录按当前有效 |
| 核心块污染 | 常驻区出现错误画像 | 核心块只读 + 来源下标 + 一键重建；关闭核心块开关 |
| 写入缓冲丢数据 | flush 前崩溃 | 原始消息在 sessions 表，可重建；启动时自动 flush |
| 图膨胀/误合并 | 检索变慢、召回噪声 | 关闭实体图；边数上限；实体名归一化 |

---

## 7. 验收方式（可机械复跑）

### 7.1 本轮 P0 已跑

```powershell
cargo check -p marguerite-core --all-targets          # CHECK_EXIT=0（2026-11-02 本轮）
cargo test -p marguerite-core --lib memory::retrieval_intent::tests   # 13 passed
cargo test -p marguerite-core --lib memory::temporal::tests           # 13 passed
cargo test -p marguerite-core --lib memory::projection::tests         # 15 passed
cargo test -p marguerite-core --lib memory::inject::tests             # 10 passed
cargo clippy -p marguerite-core --all-targets -- -D warnings          # 仅 1 条，在禁改文件
cargo clippy -p marguerite-core --all-targets -- -D warnings -A clippy::too_many_arguments  # exit 0
```

> **clippy 如实说明**：严格 `-D warnings` 本次退出码 101，唯一诊断是
> `core/src/agent/stream_loop.rs:320` 的 `clippy::too_many_arguments`（8 参数）。
> `git diff` 显示该文件有 231 行新增、`git show HEAD` 中不存在该函数——它是**并行会话
> 写入的未提交代码**，且 `core/src/agent/*` 属本轮禁改清单。把它排除后复跑
> `-D warnings -A clippy::too_many_arguments` **exit 0**，证明本轮新增代码 0 诊断。
> 不在本轮擅自改禁改文件来「凑绿」；等并行会话落地后由它自己补 `#[allow]` 或拆参数。

### 7.2 P1 每项的验收

- **P1-1**：三条同 scope 事实写后 `active_at` 只回最后一条；旧 JSONL 读回不丢；
  `sessions.export` 仍可用。
- **P1-2**：网关会话 10 轮后重复偏好形成 1 条 Profile；`source_index` 可回指；
  关闭 flag 行为不变。
- **P1-3**：20 轮后核心块 ≤ 预算；外部记忆行不含正文；同一事实不重复。
- **P1-4**：两跳查询召回直接检索漏掉的条目；图条目上限生效。
- **P1-5**：100 条消息写入次数 ≤10；flush 后立即可读；崩溃恢复测试通过。
- **P1-6**：A/B 视角检索可不同；默认配置行为不变。
- **P1-7**：结束含 3 条决策的会话，长期库多 3 条 Record；归档后仍可恢复。
- **P1-8**：低置信矛盾候选进隔离区、不参与检索；approve/drop 有审计。

---

## 8. 与既有能力的边界（避免重复造轮子）

| 既有能力 | 本方案不重复做什么 |
|---|---|
| `memory/promote.rs` 准入/退场/同 key 取代 | 不再写第二套衰减公式；temporal 只补跨谓语失效 |
| `memory/scoring.rs` 词面优先/相对截断 | 不改旧公式；意图计划只改 top_k/预算，不改排序 |
| `memory/synapse.rs` Hebbian 共现 | 不重复建「共现图」；P1-4 是实体关系图，语义不同 |
| `memory/compact.rs` 抽取式压缩 | 不再写第二套 Observation；投影只做 L1→L2 候选 |
| `context/compaction_policy.rs` 触发点 | 不重复算压缩阈值；P1-7 只做会话收尾蒸馏 |
| `crate::intent::Classifier` 任务意图 | 不重写任务分类；memory::retrieval_intent 只做检索预算 |
| `kb/hybrid.rs` BM25+向量+RRF | 不在记忆层重写 hybrid；P1-4 图检索只做邻居扩展 |

---

## 9. 交付清单

- 文档：本篇 + [`../research/2026-11-02-memory-neuro-scan.md`](../research/2026-11-02-memory-neuro-scan.md)
- 代码（新增）：
  - `core/src/memory/retrieval_intent.rs`
  - `core/src/memory/temporal.rs`
  - `core/src/memory/projection.rs`
- 代码（最小接线）：
  - `core/src/memory/mod.rs`（注册 3 个 `pub mod`）
  - `core/src/memory/inject.rs`（`recall` 选择计划 + `recall_with_plan`）
- 开关（默认关闭）：
  - `MARGUERITE_FEATURE_MEMORY_INTENT_POLICY`（真接线：`memory/inject.rs`）
  - ~~`MARGUERITE_FEATURE_TEMPORAL_FACTS`~~（2026-11-02 删除：无生产读取点）
  - ~~`MARGUERITE_FEATURE_L1_L2_PROJECTION`~~（2026-11-02 删除：无生产读取点）
- 未做（如实）：P0-2/P0-3 尚未接生产写入路径；P1 全部未开工；抖音评论正文不可得。
