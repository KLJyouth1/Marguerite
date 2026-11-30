# 认知控制面（Cognitive Control Plane）：把既有 harness 器官接成一台整机

> 状态：**设计提案 + P1 首个纵切已落地（2026-11-25）**。已落地的三条：①回合收口时把「已核验到哪」投影成工作账本，经 `harness.working_ledger` 只读暴露，在对话页输入框上方显示一条默认折叠的账本条；②P0 的机制档位 `harness.profile`（fast/full/loop + 该档实际开启的机制）与账本快照上的机制标签；③P1 的 loop 档回合内重锚与上下文注入（后者由命名开关控制、默认关闭）。`Harness` 门面**仍没有生产构造点**，已显式登记为未接线（见 §5 P0 行）。其余标 `[plan]` 的类型、工具与收益对照仍未实现、未测量，在实现、契约登记与门禁通过之前不代表可用。证据分三类并就地标注：本仓源码核对为 `[obs]`，本轮实跑并取得退出码为 `[run]`，公开资料里的数字为 `[web]`（他方自报或二手转述，未在 Marguerite 上复现）；未加标记的句子属于作者判断。
>
> 证据标记沿用 [HarnessMM 整合方案](./2026-11-06-harnessmm-integration-plan.md) §0：`[obs]` 本轮读码核对 ｜ `[run]` 本轮实跑并取得退出码 ｜ `[web]` 公开资料转述 ｜ `[hyp]` 待验证假设 ｜ `[plan]` 打算做。
>
> 关联：Harness 演进架构（历史标识 `b6ab2b6b:docs/design/harness-evolution-architecture.md`）（本文沿用该提案；当前实现见 [Harness² 提案与隔离探针](../../core/src/harness_evo/mod.rs)）｜[治理层门禁接线](./2026-11-07-governance-gate-wiring.md)（本文 P0 沿用其「可达性 × 可见度」判据）｜[记忆系统](../memory.md)｜[回合预算](../turn-budget.md)。

## 0. 一段话结论

J-Space 值得借的**不是跑分，是拆法**：它把「防走神」拆成四件可核对的事——按任务难度加载机制、一份始终在场的小账本、带验证者的检查点、监控必须换动作。它的跑分是项目方自报的，社区两次复测都没复现，其中一次反而更费资源 `[web]`。这四件事的零件 Marguerite 基本都有：任务契约、完成门禁、降级阶梯、追加写运行台账、缓存稳定的记忆前缀、带 A/B 纪律的八层记忆。**缺的是一根把它们串进回合内部每道接缝的脊柱**：`Harness` 门面没有生产构造点，治理器官挂在回合与计划的两端和团队路径上，回合内部的工具批次之间没有重锚点（§2）。所以本提案**不新增器官**，只加一层薄的认知控制面：准入门 → 工作账本 → 注意力装配 → 分布验证 → 回退决策表 → 演化；P0 先补可达性与机制开关，再谈收益。

## 1. 证据复盘：每个来源支持什么、不支持什么

| 来源 | 实际支持的结论 | 不能推出的结论 |
|---|---|---|
| J-Space Cognition Suite V3.6（社区项目，以 Skill 形式分发的推理时控制套件）`[web]` | 机制清单：`fast / full / loop` 三档按任务决定加载量，单步可核验的任务不加载额外机制；`Goal / Core / Verified / Open / Next` 五槽账本；检查点须同时记录**验证者**与**覆盖范围**；监控必须导向五种不同动作（继续 / 带诊断重试 / 独立路线 / 有界候选差分 / 回到最近已验证状态）；同时只保持一到两个活跃项目，共享约束建立一次后向依赖分支广播 | 任何收益数字。报告声称 Terminal Bench 2.1 由 87.9 到 90.1、NL2Repo 由 61.5 到 73.4、DeepSWE 由 62.7 到 72.0，均来自项目方自己的测试；Issue #10 的 A/B 中两组完成度无明显差异而 J-Space 组耗用更多资源；Issue #26 用 8 张 H20 复测得 77.5%，低于自报的 87.1%；Issue #23 质疑其三天内完成约 1750 小时工作量。它是第三方社区项目，并非 Anthropic 出品（README 自称取材于 Anthropic 的 J-space 研究，两者不是同一件东西） |
| OpenAI《Harness engineering》`[web]` | 给地图不给手册：约 100 行 `AGENTS.md` 当目录，`docs/` 当事实源，由 lint 与 CI 机械校验新鲜度与交叉链接；执行计划是一等工件（进行中 / 已完成 / 技术债同库版本化）；**约束不变量而不是微管实现**（分层依赖方向由自定义 lint 强制，错误信息里带修复指令）；让应用本身对智能体可读（每个 worktree 可启动、接 Chrome DevTools、日志与指标可查）；熵与垃圾回收：把「黄金原则」写进仓库，后台任务定期扫偏差并开小 PR | 其「端到端自主完成新功能」可泛化——原文写明这依赖该仓库的结构与工具投入，不应假定普遍成立 |
| Anthropic《Effective context engineering for AI agents》`[web]` | 注意力是有限预算，只放最小的高信号 token 集；压缩时保留架构决策、未解 bug、实现细节，丢弃冗余工具输出；工具结果清理是最轻的一档；结构化笔记（NOTES.md）让智能体跨上下文重置保持进度；JIT 检索只带轻量标识符；子代理把数万 token 的探索压成 1–2k token 回传 | 具体阈值（何时压缩、留几条）可直接搬到本仓 |
| Anthropic《Agent harness design: 3 patterns》`[web]` | 让模型编排自己的工具输出：给代码执行工具后，BrowseComp 上 Opus 4.6 由 45.3% 到 61.6%（厂商自报）；技能做渐进披露；子代理隔离（BrowseComp +2.8%）；记忆文件夹（BrowseComp-Plus 上 Sonnet 4.5 由 60.4% 到 67.2%）；同一压缩预算下不同模型差异极大（Sonnet 4.5 持平 43%，Opus 4.5 为 68%，Opus 4.6 为 84%）；缓存 token 按基础输入价 10% 计，静态在前、动态在后，换模型与增删工具都会破坏缓存 | 上述数字能迁移到 Marguerite 的模型与任务分布 |
| Claude Code 源码解读（第三方，基于外泄源码，非官方文档）`[web]` | 缓存是架构约束：系统提示里划稳定 / 动态边界，fork 共享的参数字节级一致，消息确定性序列化；五层压缩按「保质期」分别处理（工具结果落盘只留预览 → 噪声裁剪 → API 层清理 → 旧轮归档 → 全量压缩）；到处放熔断器（压缩连续 3 次失败即停、权限连续 3 次或累计 20 次即回退、续写最多 3 次）；恢复循环结束前不向消费者暴露中间错误；主循环外并行跑小模型辅助调用；空闲时做记忆巩固；有一键关闭多项功能的消融基线开关 | 这些实现细节的当前版本仍然如此 |
| Codex App Server `[web]` | `thread → turn → item` 三级事件模型 | — |
| 同一模型、不同 harness（社区评测，36氪转述）`[web]` | DeepSeek V4 Flash 在 30 项任务上，Pi 通过 20 项，Claude Code 与 Codex 各 16 项，文章给出的成功率区间为 46.7% 至 66.7%；Pi 的缓存命中率达 99.93%，同一模型在其他 harness 上通常为 94% 至 97% | 该评测的抽样与打分严谨性；对 Marguerite 的迁移——它只说明 harness 与缓存策略的差异足以造成两位数的成功率差，不说明哪一种做法在自己的任务分布上成立 |

> 读法：这些来源指向同一件事——**harness 的杠杆来自循环里的纪律**（接缝处重锚、按保质期管上下文、每步留证据、失败换动作），而不是来自往提示词里加更多指令。J-Space 的价值是把这个纪律讲得最直白；它的翻车恰好说明「加协议文本」本身不等于收益。

## 2. Marguerite 现状：零件在，脊柱缺

下表除「工作账本（P1 新增）」一行标 `[run]` 外均为 `[obs]`（设计阶段读码；检索范围为仓库内 `*.rs`，不含 `artifacts/`）。

| 能力 | 现有承载 | 接线证据 | 判定 |
|---|---|---|---|
| 运行台账 | [`harness/ledger.rs`](../../core/src/harness/ledger.rs#L1-L50)：SQLite 追加写，对齐 `session → run → item`，结论四态 `passed / failed / unverified / unknown`，「跑完」只记为 `unverified` | 门面在 `Harness::run_isolated_with_hazard` 内写运行记录；而 `Harness::new` / `run_isolated` 除自身单测外，仅见 [`gateway/harness_rpc.rs`](../../core/src/gateway/harness_rpc.rs#L42-L45) 读一次 `HarnessConfig::default()` 用于展示 | 器件就绪，**入口缺位** |
| 任务契约 | [`governance/task_contract.rs`](../../core/src/governance/task_contract.rs#L1-L82)：开始前声明验收点与证据类型，终态四态，只有 `done_verified` 算成功 | [`governance/settlement.rs`](../../core/src/governance/settlement.rs#L5-L24) 自述为 `done_verified` 的唯一入口；`team/executor.rs`、`team/real_executor.rs`、`independent_review.rs`、`reliability_engine.rs` 引用 | 已接线（回合结算与团队路径） |
| 完成门禁 | [`governance/completion_gate.rs`](../../core/src/governance/completion_gate.rs#L1-L14)：反幻觉、产出非空、时间压力、敷衍话术四道检查，失败带归因 | `plan/runner.rs` 多处、`orchestration/mod.rs` 构造并调用 | 已接线（计划与编排） |
| 降级阶梯 | [`governance/degradation_ladder.rs`](../../core/src/governance/degradation_ladder.rs#L1-L47)：同一策略三次失败必须降级（直接执行 → 换工具 → 换模型 → 拆子任务 → 部分交付） | 类型名全仓 14 处命中分布于 3 个文件，消费者模块只有 `reliability_engine.rs`（其余为定义与再导出）；该引擎是否在主对话链路上**未核实** | 待核实 |
| 回合内循环 | [`agent/stream_loop.rs`](../../core/src/agent/stream_loop.rs) | 文件内检索 `TaskContract` / `DegradationLadder` / `CompletionGate` 标识符为 0 命中 | 接缝处无重锚（缺口 G1） |
| 工作账本（P1 新增） | [`harness/working_ledger.rs`](../../core/src/harness/working_ledger.rs)：五槽只读投影；`Verified` 只收带独立验证者的证据；`PassTier` 由任务分档推导，`fast` 档不建账本 | [`orchestration/mod.rs`](../../core/src/orchestration/mod.rs) 的 `record_working_ledger`（`dispatch` 收口时写入）；[`gateway/harness_rpc.rs`](../../core/src/gateway/harness_rpc.rs) 的 `harness_working_ledger`（只读 RPC）；[`WorkingLedgerStrip.vue`](../../webui/src/components/chat/WorkingLedgerStrip.vue)（对话页账本条）；`scripts/check_wiring_claims.py` 把两个消费点登记为绊线 | 已接线到界面 `[run]`；只在回合收口投影一次，未注入模型上下文（缺口 G1 未动） |
| 记忆与知识库注入 | [`gateway/chat.rs::memory_stable_prefix_with_layers`](../../core/src/gateway/chat.rs#L2512-L2532)：多路并行召回合并为单一稳定 System 前缀，总预算 1200 估算 token，拼装顺序固定以保 KV 缓存，含知识库层与新会话首轮交接 | 主对话路径 | 已接线 |
| 记忆候选台账 | `memory/candidate.rs`；[memory.md](../memory.md) 记录了 hit@5、误注入等 A/B，未达门槛的滚动摘要与分层稀疏层默认关闭 | — | 证据纪律已在 |
| 回合预算 | [`agent/turn_budget.rs`](../../core/src/agent/turn_budget.rs)（见 [turn-budget.md](../turn-budget.md)）：三档基线、有进展才扩容、只对病态循环止损 | 主对话路径 | 已接线 |
| 压缩 / 交接 / 开场简报 | `context/compaction.rs`、`context/handoff.rs`（1400 字符）、`context/continuity.rs`（1200 字符） | `chat.rs` 在新会话首轮注入交接 | 已接线 |
| 演化 | [`harness/meta.rs`](../../core/src/harness/meta.rs#L1-L30)：监控 → 诊断 → 规划 → 沙箱评估 → 版本闭环，默认不自动上线；另有 `harness_evo` | `selfevolve.*` RPC | 机制在，缺机制级开关 |
| 机制开关 | `core/src` 内 `消融|ablation|kill_switch|feature_flag` 共 5 处命中、分布 4 个文件 | 本轮未逐条阅读 | 是否成体系**未核实** |

**三条诊断**

- **D1 脊柱缺位。** 把钩子、路由、预算、并发、台账串起来的 `Harness` 门面没有生产构造点（按类型名全仓检索；经 `Default` 等其他构造路径不在覆盖内）。器件层面：钩子运行器另被 `harness/dsh_bridge.rs` 使用，隔离子代理与带策略路由的构造只见于 harness 模块族内部。[治理层门禁接线](./2026-11-07-governance-gate-wiring.md) §0 的公式在这里同样适用：约束的实际价值 = 被执行的概率 × 违反时的可见度——没有调用点，两个乘数都接近零。
- **D2 治理在边界，不在接缝。** 契约、门禁、结算挂在回合与计划的两端；一个回合内部的几十次工具调用之间，模型看到的是不断变长的历史，而不是一份「目标 / 约束 / 已核验 / 未解 / 下一步」的定长状态。J-Space 所说的工作集过载与表征漂移，正发生在这段区间。
- **D3 有测量文化，缺机制级对照。** 记忆层已经用 hit@5 与误注入做过取舍，但 harness 机制（账本、重锚、独立复核）目前没有「同模型、同任务、只差一个开关」的对照手段。

## 3. 架构：认知控制面

```text
用户意图
  │
  ▼
0 准入门 Pass Gate ── 复用 budget_policy / turn_budget 档位；每回合判一次，回合内不变
  │  fast：不加载额外机制      full：契约 + 门禁      loop：账本 + 检查点 + 独立复核
  ▼
┌────────────────────────────── 一个回合 ──────────────────────────────┐
│ 1 工作账本 Working Ledger   Goal · Core · Verified · Open · Next       │
│      = TaskContract + 门禁证据的只读投影；Verified 槽只收带验证者的证据  │
│ 2 注意力装配                [稳定前缀] 账本 [JIT 检索] [近轮] [工具预览]  │
│      稳定前缀回合内字节不变；账本是动态区第一块；统一预算总账            │
│ 3 执行                      现有工具循环（流式、并发安全、钩子）          │
│ 4 分布验证                  每批工具后轻量核验 → 覆盖矩阵 → loop 档独立复核│
│ 5 回退决策表                继续 / 带诊断重试 / 独立路线 / 差分 / 回到已核验 │
└──────────────────────────────────────────────────────────────────────┘
  │
  ▼
6 演化面   台账打标 → 信号 → 消融 → 提案 → 灰度（复用 meta / harness_evo）
```

**三条设计主张**（本提案与「把 J-Space 抄一遍」的区别所在）：

1. **账本是证据的投影，不是模型的自述。** J-Space 的账本由模型用文字维护，本质上仍是自我报告。本仓已有「自述只算已提交证据」的语义，因此可以更强：`Verified` 槽由验证器写入，模型无权把条目标成已验证。
2. **回合内冻结、边界推进。** 重锚想要账本常新，KV 缓存想要前缀稳定，两者相冲。解法是：账本放在动态区首位，回合内字节不变，只在回合边界推进；压缩后从契约与台账**重新投影**，不从摘要里捡。
3. **可达性先于收益。** 先让每个机制有名字、有开关、在台账上留痕，再谈它有没有用——否则对照做不成，收益只能是自报。

### 3.0 准入门：机制是任务挣来的

- **借鉴**：J-Space 的 `fast / full / loop`——简短要求可以缩短回答，但不能把验证强度降到门控底线以下。
- **复用**：[`agent/budget_policy.rs`](../../core/src/agent/budget_policy.rs) 的 Simple / Standard / Complex / Deep 与 [`agent/turn_budget.rs`](../../core/src/agent/turn_budget.rs) 的 Chat / Coding / LongRun 已经是两套难度分层。
- **`PassTier`（已实现 `[run]`）**：由上述档位**推导**，不另写分类器。映射按任务分档：Simple → `fast`；Standard → `full`；Complex 与 Deep → `loop`。按 `turn_budget` 形态（Chat / Coding / LongRun）的那一半映射未做。`fast` 档不建账本，有单测钉住。
- **不变量**：档位每回合判一次，回合内不变——这是可复现性与缓存共同的要求（J-Space 的一个社区 harness 预设也是这么做的：一回合内系统段字节不变，检查点只在回合边界推进 `[web]`）。

### 3.1 工作账本：模型看得见的定长状态

- **借鉴**：J-Space 五槽账本；「检查点必须记录验证者与覆盖范围」。
- **复用**：[`TaskContract`](../../core/src/governance/task_contract.rs)（目标、验收点、证据类型、`EvidenceOrigin`）与 [`HarnessLedger`](../../core/src/harness/ledger.rs)。账本**不是新事实源**，是它们的投影：

| 槽 | 来源 | 谁能写 |
|---|---|---|
| Goal | 契约目标 | 契约声明时 |
| Core | 验收点与硬约束（宪法、禁止项） | 契约声明时 |
| Verified | 状态为 `Passed` 且带 checker 的验收点及其覆盖范围 | **只有验证器** |
| Open | 缺口（`Gap`）、未核验项 | 验证器；模型可追加 |
| Next | 计划的下一步 | 模型可改写，验证器可在降级时覆盖 |

- **已实现 `[run]`**：`WorkingLedger` 投影（五槽、定长渲染、各槽硬字符上限），只读，供界面读取。同时活跃的账本只有当前回合这一份。
- **仍为 `[plan]`**：受控的 `ledger_update` 工具。在账本进入模型上下文之前它没有调用方，所以先不做；跨项目信息只经注入进入。
- **放置与刷新（部分实现 `[run]`）**：账本放在稳定前缀**之后**、动态区之首（用户消息之前的系统消息）；回合内冻结，只在回合边界推进；压缩后与子代理返回后**必须**从契约与台账重新投影。注入由 `MARGUERITE_HARNESS_LEDGER_CONTEXT=1` 打开，**默认关闭**：稳定前缀哈希不变尚未被独立验证，默认开启会伤 KV 缓存命中率，也让开关两侧不可比。
- **要补的接缝（对应 D2）**：账本在每批工具调用之后重新投影一次（已实现 `[run]`，仅 loop 档；只把**真实工具失败**追加进 `Open`，`Verified` 仍只由验证器写入），而不是每回合一次 `[hyp]`——这是本提案里最需要 A/B 的一条，见 §4。

### 3.2 注意力装配：按保质期分层，一张预算总账

- **借鉴**：Anthropic 的注意力预算与 JIT 检索；Claude Code 的五层「保质期」压缩与缓存边界；Codex 的「地图不是手册」（本仓 `AGENTS.md` 已于 2026-10-29 做过同样的瘦身）。
- **复用**：`memory_stable_prefix_with_layers`、知识库层、`context/project_docs.rs`、技能渐进披露、[`agent/sparse_activation.rs`](../../core/src/agent/sparse_activation.rs) 的工具提示面、`agent/tool_compress.rs`。
- **新增 `[plan]`**：
  1. **预算总账** `AttentionBudget`：记忆、知识库、账本、交接、工具预览各给上限，记录「上限 / 实际 / 截断原因」，并写进现有候选台账——让「这一轮注意力花在哪」可查。
  2. **工具结果落盘预览**：超阈值的工具输出存盘，上下文里只留预览与路径；替换字符串一经确定不再变化（保护缓存）。
  3. **程序化工具调用**：让模型用代码过滤工具输出，而不是把整张表读进上下文（Anthropic 报告该模式在 BrowseComp 上的提升见 §1 `[web]`；本仓有 `tools/code.rs`，是否已作为通用编排面暴露**未核实**）。

### 3.3 分布验证：完成是矩阵的属性

- **借鉴**：J-Space 的验证覆盖；本仓铁律「无新鲜验证证据不得声称完成」。
- **复用**：`TaskContract::assess`、[`CompletionGate`](../../core/src/governance/completion_gate.rs)、[`independent_review.rs`](../../core/src/governance/independent_review.rs)、[`quality_gate.rs`](../../core/src/harness/quality_gate.rs) 的验证强度阶梯（确定性规则 → 独立上下文模型 → 回归集）。
- **新增 `[plan]`**：
  1. **覆盖矩阵**：`coverage = 已核验的必需验收点 / 必需验收点`，按验收点逐行列出验证者、证据类型、时间。`done_verified` 当且仅当 `coverage = 1`——这与 `TaskStatus::is_success` 的现有语义一致，只是把它显式化。
  2. **每批工具后的轻量核验**：只跑确定性规则（文件存在且非空、命令退出码、哈希），结果直接写入账本 `Verified` 或 `Open`。
  3. **loop 档启用独立复核**：在收口前由独立上下文复核一遍覆盖矩阵，分歧保留到有判别性检查为止。

### 3.4 回退决策表：监控必须换动作

- **借鉴**：J-Space「监控必须导向不同动作」；Claude Code 的熔断器与恢复循环。
- **复用**：[`DegradationLadder`](../../core/src/governance/degradation_ladder.rs)、`turn_budget` 的病态循环判据、[`agent/turn_checkpoint.rs`](../../core/src/agent/turn_checkpoint.rs)、`plan/checkpoint.rs`、`session/rollback.rs`。

| 观测 | 动作 | 复用承载 `[plan]` |
|---|---|---|
| 有进展且未触顶 | 继续 | `turn_budget` 的进展信号 |
| 失败可解释 | **带诊断重试**：把失败类别与上次策略一并交给模型，禁止原样重发 | 降级阶梯；`pathological_repeat` |
| 多条路径结论冲突 | 开独立路线并对账 | 独立复核 |
| 演绎不再增加约束 | 转有界候选 + 差分测试 | `agent/multi_strategy.rs`（未读，待评估） |
| 检测到退化 | **回到最近已核验状态**再继续 | 回合检查点 / 回滚 |
| 同一路径连续失败 | 熔断，转人工或部分交付 | 阶梯到底的 `FallbackPackage` |

- **待核实 `[hyp]`**：压缩、审批、续写三条路径是否各有次数上限；重试是否把「为什么失败」带回给了模型。

### 3.5 演化面：先能消融，再谈学习

- **复用**：Harness 演进架构（历史标识 `b6ab2b6b:docs/design/harness-evolution-architecture.md`）已经定了「不另造第三套自进化系统」，本节的演化落在它的提案 → 探针 → 评审 → 灰度链路上。
- **新增（部分实现 `[run]`）**：具名的 `harness.profile` 机制档位（`fast / full / loop` 与该档实际开启的机制），账本快照带同一份机制标签，A/B 可按标签分组。仍未做：门面接线的运行台账级打标（生产上还没有经 `Harness` 的 run，见 §5 P0 行）。

## 4. 指标与基线合同（预登记，本轮未测量）

| 层 | 指标 | 方向 | 采集点 |
|---|---|---|---|
| 任务 | `done_verified` 率；每任务触发降级的次数；人工接管率 | ↑ ↓ ↓ | `TaskStatus`、运行台账（现有） |
| 注意力 | 记忆 hit@5 与误注入（沿用 memory.md 口径）；**目标偏离率**（收口产物与 `Goal` 的偏离，由独立裁判抽检）；每轮注入 token | ↑ ↓ ↓ | 候选台账（现有）；账本快照 `[plan]` |
| 速率 | 首 token 延迟；端到端墙钟；每任务 token；缓存命中率 | ↓ ↓ ↓ ↑ | 用量台账、`cache.status`（现有） |
| 守卫 | 审批等待时长；安全拒绝数；病态循环终止数 | 不增 不降 不减 | 守卫与预算事件（现有） |

**对照协议 `[plan]`**：固定一份三档任务集；固定 revision 与全部开关；每轮只动一个机制；各条件重复到足以按区间判定而非点估计；原始 trace 与账本快照落盘；门槛与停止条件在跑之前写定。J-Space 的教训就写在这里：**自报的提升不算数，先让别的人能复现。**

## 5. 路线图

| 阶段 | 做什么 | 完成判据 | 状态（2026-11-25） |
|---|---|---|---|
| **P0 可达性** | 给 `Harness` 门面一个真实调用点，或明确登记为未接线；建立 `harness.profile` 与台账打标；把「账本重锚」列为首个待测机制 | 生产路径上能观察到一次带机制标记的 run；摘掉调用点时门禁判红（沿用 11-07 的可达性审计思路） | **已落地（2026-11-25 第二轮）**，走的是「明确登记为未接线」这条合法路径：`harness/mod.rs` 新增 `FacadeWiring::{NotWired,Wired}` 常量，与 `scripts/check_wiring_claims.py` 的 `unwired` 登记双钉；`gateway/harness_rpc.rs::harness_profile` + `methods.rs` 分派 + `protocol.rs` 声明（契约守卫要求两侧同时存在）已通；台账带 `profile` 与 `tags`。`Harness::new` 仍只在单测里，未接线状态如实暴露。 |
| **P1 工作账本** | `PassTier` 推导、`WorkingLedger` 投影与放置、回合边界推进 | `fast` 档请求体字节与现状一致；`loop` 档每批工具后账本可回查；`Verified` 槽无法被模型写入（负例测试） | **已完成（2026-11-25 第三轮）**，两项剩余均落地且默认关闭：`stream_loop.rs::reanchor_ledger_after_batch` 仅 `PassTier::Loop` 时按本批真实失败重锚（`working_ledger::tier_of` 只读、不复制投影）；`insert_ledger_turn_block` 在稳定前缀之后、动态区之首注入一次，同源块幂等跳过。开关 `MARGUERITE_FEATURE_LEDGER_IN_CONTEXT`（兼容旧名 `MARGUERITE_HARNESS_LEDGER_CONTEXT`），**默认关闭**——尚无 A/B 测量，开启前不得声称收益。**已知风险**：开关开启时 `orchestration` 的既有重锚可能让同一批失败被投影两次（`clamp_items` 去重使内容一致，仅 `turn_seq` 多跳一次）。 |
| **P2 注意力总账** | `AttentionBudget`、工具结果落盘预览 | 每轮可回答「注意力花在哪」；稳定前缀在回合内哈希不变 | 未开始 |
| **P3 分布验证** | 覆盖矩阵、每批轻量核验、loop 档独立复核 | `coverage` 与 `TaskStatus` 在回放集上零矛盾 | 未开始；只有结算路径上的覆盖范围被投影进账本（§5.1 出入 1） |
| **P4 回退与演化** | 带诊断重试、回到最近已核验状态；按 §4 做单机制 A/B | 各机制都有「开 / 关」的原始对照记录，达门槛才默认开启 | 未开始 |

### 5.1 落地记录：P1 首个纵切（2026-11-25）

**范围。** 一条纵切：回合收口 → 账本投影 → RPC → 对话页。它只让「已核验到哪」变得可见，不改变回合结果，也不向模型上下文注入任何字节。

| 层 | 承载 | 说明 |
|---|---|---|
| 投影 | `core/src/harness/working_ledger.rs` | `PassTier`、`WorkingLedger::from_verdict` / `from_settlement`、进程内快照（每会话留最新一条，最多跟踪 32 个会话） |
| 写入 | `core/src/orchestration/mod.rs` 的 `record_working_ledger` | `Orchestrator::dispatch` 收口时调用；先于 `settle_reliability` 留下结算槽的副本 |
| 读取 | `core/src/gateway/harness_rpc.rs` 的 `harness_working_ledger` | RPC `harness.working_ledger`，入参 `{session}`；没有快照时如实返回 `available: false` |
| 界面 | `webui/src/components/chat/WorkingLedgerStrip.vue`、`webui/src/composables/chat/useWorkingLedger.ts` | 输入框上方、产线条之前，默认折叠；没有账本时整条不渲染 |
| 绊线 | `scripts/check_wiring_claims.py` | `working_ledger` 具名登记，两个消费点任一被删即判红 |

**与设计的三处出入（如实记录）。**

1. **数据源比设计窄。** 主循环回合不产出 `EvidenceRecord`，所以默认路径上只有完成门禁那一级的投影：状态是 `gate_passed`（门禁通过），`verified` 为空，界面明写「门禁放行不等于独立核验」。契约级的验收点与覆盖范围只在编队回合的终态结算里出现，而编队内核默认关闭——本轮实机回合没有走到这条路径。
2. **只在回合收口投影一次。** §3.1 写的「每批工具调用之后重新投影」没有做，缺口 G1 原样保留。
3. **`ledger_update` 未做。** 设计主张一（模型无权把条目标成已验证）目前靠「根本没有写入入口」成立；负例测试钉住执行者自述的 `Passed` 证据进不了 `verified`。

**实机观察（隔离实例 + 真实模型回合，一个会话、两个计划子步骤）。**

- 回合收口后账本条出现，档位显示「标准档」，状态「门禁通过」，与 §3.0 的映射一致。
- 暴露了一个真实缺陷并已修：计划执行器把子步骤任务包装成 `【计划子步骤 步骤号｜标题】` 加一行整体目标，账本的目标槽把这层写给模型看的包装原样显示了。解析函数放在拥有该格式的 `plan/runner.rs`，构造与解析共用同一组常量。
- 未修的既有现象：只靠 `config.yaml` 直连、没有 `models.json` 的实例，对话页模型选择器显示「—」。与本纵切无关，记在这里备查。

## 6. 不做什么

- **不整包引入 J-Space 的 `SKILL.md`**：每回合注入协议文本会挤占注意力并破坏稳定前缀，而它自己的复测就是反例。
- **不新造自进化系统**：演化面挂在既有提案评审链路上。
- **不把账本放进稳定前缀**，也不在 `fast` 档加载重机制。
- **不默认开启任何新机制**：沿用记忆层「未达门槛即默认关闭」的做法。
- **不在没有对照记录时写收益数字**。

## 7. 证据基线声明

- **revision**：`2101092`，工作区另有大量未提交改动（本轮只读，未改任何源码）。
- **读了什么**：`harness/mod.rs` 全文；`harness/{ledger,quality_gate,routing,meta}.rs`、`governance/{task_contract,completion_gate,degradation_ladder}.rs`、`context/continuity.rs`、`harness_evo/mod.rs` 的模块头；`gateway/chat.rs` 记忆前缀装配段；`docs/memory.md`、`docs/turn-budget.md` 与三份既有设计文档；另做若干全仓标识符检索。
- **没读什么**：`agent/stream_loop.rs`、`agent/runtime.rs`、`orchestration/mod.rs` 的正文；`agent/multi_strategy.rs`；`reliability_engine.rs` 的调用方。因此 D2 与 §3.4 的待核实项都是假设。
- **结论性质**：纯静态阅读加公开资料检索，**没有任何运行测量**；§4 的全部门槛尚未标定。
- **本轮实跑 `[run]`**：对本文跑过文档与声明类门禁 `check-doc-links.py`、`check-doc-size.py`、`check-doc-claim-contracts.py`、`check-universal-claims.py`、`check-readme-claims.py`、`check-doc-cli-drift.py`、`check-capability-claims.py`、`check_wiring_claims.py`、`audit-wiring.py`，最终版退出码均为 0。其中 `check-universal-claims.py` 首跑判红 1 处（状态行里一句没写边界的全称断言），按门禁给出的修复方向改写后转绿。两点边界：`check-doc-size.py` 的路径污染子检查只扫已跟踪文件，本文件尚未入库、不在其覆盖内（另行检索盘符路径，未命中）；**未运行 `scripts/verify.sh --clean --all`**，本轮没有源码改动，也不据此声称门禁全绿。
- **最主要的未验证项**：回合内重锚是否真的降低目标偏离且不增加 token——这正是 J-Space 自报成立、而复测不成立的那一类命题。

## 8. 来源

- J-Space Cognition Suite V3.6 README（镜像）: http://www.shturl.cc/871210953ecf44638bfb236471a9bf71
- J-Space 的一个社区 harness 预设（请求缓存稳定的回合检查点）: http://www.shturl.cc/af4f60d00ca57a8edf39b0b2e1da2252
- J-Space 机制摘要（五槽账本、验证者覆盖、监控换动作）: https://findthe.tools/tool/j-space-cognition-suite-v36
- 36氪《一个 Skill 让 DeepSeek V4 Pro 超过 Fable 5？热门插件被锤了》: https://36kr.com/p/3945947019558273
- 36氪《撞名 Anthropic 的「外挂」刷屏：无人能复现，Token 开销反而翻倍》: https://36kr.com/p/3946075308702849
- 36氪《DeepSeek + Pi 组合跑赢 Claude Code？》（同一模型不同 harness 的通过数与缓存命中率）: https://36kr.com/p/3936187229142153
- OpenAI, *Harness engineering: leveraging Codex in an agent-first world*: https://openai.com/index/harness-engineering/
- OpenAI, *Unlocking the Codex harness: how we built the App Server*: https://openai.com/index/unlocking-the-codex-harness/
- Anthropic, *Effective context engineering for AI agents*: https://www.anthropic.com/engineering/effective-context-engineering-for-ai-agents
- Anthropic, *Agent harness design: 3 patterns for harnessing Claude's intelligence*: https://claude.com/blog/harnessing-claudes-intelligence
- Bojie Li《一场泄露看懂 Claude Code》（第三方源码解读）: https://01.me/files/claude-code-talk/dist/slidev-exported.pdf
