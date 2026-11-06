# 战术推演系统（智能体自动编排）规格

> 状态：设计规格（v1，2026-11-02）
> 范围：只定义编队模型、协作规则、质量与预算纪律、可观测契约、界面行为、落地拆解；**不含实现代码**。
> 事实基线：本文引用的模块路径均经仓库内 `Glob` / `Grep` / `Read` 核实；未核实的路径不写入。
> 约束：本规格只新增 `docs/planning/` 文档；不修改 `core/`、`webui/`、`pyengine/` 源码，不 commit / stash / 切分支。

---

## 0. 结论先行

### 0.1 最小可行版本（MVP）

MVP 不是“再写一个多智能体框架”，而是把已有原语收束成一条**可编译、可预演、可验收的编队流水线**：

1. **一个编队编译器**：把用户勾选的开关编译成 `FormationSpec`（角色、模型档、并行宽度、工具域、记忆/知识域、预算权重、领地）。
2. **一个主控 + 单向派单**：主控只做规划、裁决、验收；子体只接单、执行、回报。子体之间没有地址簿，所有跨体信息由主控转述。
3. **一个工作区租约**：写操作按文件领地独占，跨领地写在工具执行前硬拒绝。
4. **一个预算账本**：团队总预算按权重分配，任务级预留、闲置回收、超支暂停。
5. **三级闸门**：执行者自检 → 独立评审（异模型或异角色）→ 主控验收；验收只认证据，不认“看起来完成”。
6. **一条证据链**：契约、命令输出、截图、diff、评审结论、最终裁决全部落到 run 台账，可回放。
7. **一个编排视图**：主会话即编队视图；子体折叠为摘要卡；输入区只有一套“编队开关”，勾选时实时预估角色与成本区间。

MVP 可复用的现有原语（均已存在）：

| 能力 | 现有模块 |
|---|---|
| 子体真实 spawn、并发闸门、模型路由 | [subagent.rs](file:///d:/Downloads/Marguerite/core/src/agent/subagent.rs) |
| 团队成员并行执行 | [team.rs](file:///d:/Downloads/Marguerite/core/src/agent/team.rs) |
| 任务 DAG / Kahn 分层 | [dag.rs](file:///d:/Downloads/Marguerite/core/src/orchestration/dag.rs) |
| 形态路由与权限门 | [orchestrate.rs](file:///d:/Downloads/Marguerite/core/src/gateway/orchestrate.rs) |
| 形状编译、预演、派单、复盘 | [line/mod.rs](file:///d:/Downloads/Marguerite/core/src/line/mod.rs) / [gateway/line.rs](file:///d:/Downloads/Marguerite/core/src/gateway/line.rs) |
| 完成门禁、证据判据、安抚话术检测 | [completion_gate.rs](file:///d:/Downloads/Marguerite/core/src/governance/completion_gate.rs) |
| git 检查点 | [checkpoint.rs](file:///d:/Downloads/Marguerite/core/src/harness/checkpoint.rs) |
| 追加写运行台账与确定性回放 | [ledger.rs](file:///d:/Downloads/Marguerite/core/src/harness/ledger.rs) |
| 团队/成员实时投影 | [member_registry.rs](file:///d:/Downloads/Marguerite/core/src/orchestration/member_registry.rs) |
| 稳定前缀与共享缓存 | [prefix_scope.rs](file:///d:/Downloads/Marguerite/core/src/agent/prefix_scope.rs) / [optimize.rs](file:///d:/Downloads/Marguerite/core/src/context/optimize.rs) / [cache/mod.rs](file:///d:/Downloads/Marguerite/core/src/cache/mod.rs) |
| 回合预算、循环检测 | [turn_budget.rs](file:///d:/Downloads/Marguerite/core/src/agent/turn_budget.rs) / [budget_policy.rs](file:///d:/Downloads/Marguerite/core/src/agent/budget_policy.rs) |
| 多策略并行与择优 | [multi_strategy.rs](file:///d:/Downloads/Marguerite/core/src/agent/multi_strategy.rs) |
| 战术推演与反事实对照 | [tactics/mod.rs](file:///d:/Downloads/Marguerite/core/src/tactics/mod.rs) |

### 0.2 当前架构真做不到什么（必须如实标注）

以下不是“还没排期”，而是**现有执行模型的结构性限制**。规格中的规则若与之冲突，以“改造项”形式进入 M1/M2/M4，不得在文档里假装已具备。

1. **子体工具域不是硬隔离**。[subagent.rs](file:///d:/Downloads/Marguerite/core/src/agent/subagent.rs) 的 `SubAgentManager` 持有**一个共享** `ToolRegistry`，`spawn_with_spec` 只接收任务、上下文、系统提示、意图、复杂度；没有 per-agent 工具白名单。今天的“工具域”只能靠提示词约束，不是执行层拒绝。因此“全部工具与技能”开关在 MVP 里必须配合工具调用拦截器，否则只是文案。
2. **子体之间存在直连路径**。[team.rs](file:///d:/Downloads/Marguerite/core/src/agent/team.rs) 的 `run_p2p` 实现成员信箱与依赖唤醒；[gateway/line.rs](file:///d:/Downloads/Marguerite/core/src/gateway/line.rs) 的产线阶段也复用依赖感知调度。这与“子体互不直接通信、全部经主控转述”冲突。MVP 必须走 `Team::run` 的主控聚合语义，或在 M1 新增 lead-mediated 调度；**不得**在编队路径调用 `run_p2p`。
3. **子体嵌套深度恒为 1**。[line/mod.rs](file:///d:/Downloads/Marguerite/core/src/line/mod.rs) 明确写明 `execute_subagent_task_spec` 不接 `SubAgentManager`，阶段串行是当前唯一可靠的“深度”来源。今天的编队是**一层主控 + 一层执行者**，不能表达“主控 → 子主控 → 更小的子体”。
4. **没有 per-agent token / 缓存归因**。[usage/attribution.rs](file:///d:/Downloads/Marguerite/core/src/usage/attribution.rs) 是 run 级（`run_id/session/model`），没有 `agent_id`；[gateway/cache.rs](file:///d:/Downloads/Marguerite/core/src/gateway/cache.rs) 的 `cache.status` 是进程级 / 多层缓存级，不是席位级。要出“每 agent token 与缓存命中面板”，M2 必须扩展归因键。
5. **并发闸门是全局的，不是每编队一份**。`SubAgentManager::ensure_concurrency` 抬高的是进程级信号量；同一进程内多个编队会互相争抢。规格里的“并行宽度”只能保证**不超过**全局闸门，不能保证每队独立配额。
6. **provider 前缀缓存不可承诺**。缓存是否命中取决于供应商实现、最小可缓存块、tokenizer、模型命名空间；本仓只能测量，不能保证。任何“90% 命中”的承诺都是虚报。
7. **检查点不能删除快照之后新建的文件**。[checkpoint.rs](file:///d:/Downloads/Marguerite/core/src/harness/checkpoint.rs) 的回滚只恢复快照内文件内容，不删除新建文件（删除需要 `git clean`，属破坏性操作，模块刻意不提供）。因此“关键写操作前打 checkpoint”只能保证**已存在文件可回滚**；新建文件必须靠 run 清单 + 显式清理策略。
8. **审批超时后的重试没有全局单飞保证**。审批注册表会消费超时项，但工具回路仍可能在拒绝/超时后再次发起同一命令；[turn_budget.rs](file:///d:/Downloads/Marguerite/core/src/agent/turn_budget.rs) 只在“同一工具同参连续 3 次”时拦截。规格要求“审批超时禁止重试”，M4 必须在编队层加单飞与终态。
9. **没有文件领地/写租约原语**。[worktree.rs](file:///d:/Downloads/Marguerite/core/src/agent/worktree.rs) 提供隔离工作树，但不是 per-agent 写锁；跨领地写目前没有执行层拒绝。
10. **真钱成本默认不可得**。[cost.rs](file:///d:/Downloads/Marguerite/core/src/agent/cost.rs) 刻意不内置价格，价目表为空是合法状态；未定价时不得写 `cost_usd: 0`。界面只能给 token 估算区间，不能伪装成美元。
11. **蜂群只读不是执行层保证**。今天蜂群分片与普通子体共用工具面；“只许读”仍是提示词约束。M1 必须把只读策略做成工具调用拒绝。
12. **记忆/知识域不是 per-agent 作用域**。[memory/inject.rs](file:///d:/Downloads/Marguerite/core/src/memory/inject.rs)、[memory/experience.rs](file:///d:/Downloads/Marguerite/core/src/memory/experience.rs) 的注入是回合级全局装配，目前没有“给 A 子体注入项目记忆、给 B 子体不注入”的席位级切片。

### 0.3 单一事实源（本规格的核心决策）

当前仓库同时存在两套“形状”：

- [orchestration/mod.rs](file:///d:/Downloads/Marguerite/core/src/orchestration/mod.rs) 的自动决策（`Orchestrator::analyze`），注释写“零用户编排 UI”。
- [ChatView.vue](file:///d:/Downloads/Marguerite/webui/src/views/ChatView.vue) 的四按钮旧五形态 + [LineDock.vue](file:///d:/Downloads/Marguerite/webui/src/components/chat/line/LineDock.vue) 的产线，另有 `orchestration` 与 `line` 两套状态并存。

本规格裁定：**用户开关是产品事实源，自动分析是建议器，不是否决者**。

- 用户勾选 → 编译成唯一 `FormationSpec`。
- `FormationSpec` 再编译成 `LineSpec`（现有产线）作为执行计划。
- `orchestrate.run` 的旧五形态退化为**兼容适配器**：`single/subagent/team/expert/swarm` 只用于旧客户端。
- `Orchestrator::analyze` 只在用户选择“自动”时作为推荐器；它不能覆盖用户显式勾选，只能给出风险提示与成本差。
- `ChatComposer` 与 `LineDock` 不得保留两套并行选择器；MVP 只保留一套“编队开关”，`LineDock` 改为“计划 / 预演”抽屉。

> 这条决策与旧注释“零用户编排 UI”冲突。本规格明确取代该注释的产品口径；源码注释的修订留给后续实现会话，不在本次文档任务中改源码。

---

## 1. 术语与计量口径

| 术语 | 定义 |
|---|---|
| 编队（Formation） | 一次任务中主控、执行者、专家、蜂群、多模型策略的集合及其关系 |
| 席位（Node） | 编队中的一个可执行单元；有独立角色、模型档、工具域、预算与状态 |
| 领地（Territory） | 一组文件 glob 的读写范围；写领地独占，读领地可共享 |
| 验收契约（Contract） | 子体接单时必须产出的交付物、验证命令、禁止改动清单、预算与依赖 |
| 证据（Evidence） | 可复核的命令输出、测试结果、截图、diff、文件哈希 |
| CU（Cost Unit） | 成本估算单位：**8k prompt + 2k completion 的标准模型单轮，无缓存**。1 CU ≈ 10k billed tokens；只用于相对估算，不是账单 |
| 稳定前缀（Stable Prefix） | 逐字节稳定、可被 provider KV cache 复用的消息前缀块 |
| 前缀模板（PrefixTemplate） | 由全局系统块、工具 schema、知识清单、角色备忘组成的有序模板；同模型同模板可共享 |
| 冷启动（Cold Start） | 某会话/某 agent 的第一次请求；按定义缓存命中为 0 |
| 稳态（Steady State） | 同一 agent 或同一模板的后续请求；缓存命中才有意义 |

**诚实性总则**：所有“未知”必须显示为 `null` / “不可测”，不得写成 0；所有“估算”必须带区间与假设；所有“完成”必须有证据。

---

## 2. 编队模型（Formation）

### 2.1 开关清单与编译映射

用户可勾选的开关固定为以下九类。开关不是直接执行参数，而是**编译输入**。

| 开关 | 机器键 | 默认 | 编译出的节点 | 模型档 | 默认并行宽度 | 工具域 | 记忆/知识域 | 预算权重 | 成本指数（估算） |
|---|---|---|---|---|---|---|---|---|---|
| 极致执行多模型 | `extreme_multi_model` | 关 | 3 个候选策略 + 1 选择器（`multi_model_probe`） | strong ×2、standard ×1、selector economy | 3 | 只读求解；产出候选 diff/方案，不直接写 | 与主队共享必要切片 | 20 | 2.4–3.2 CU |
| 主智能体 | `lead` | **强制开** | 1 个 `lead` | strong | 1 | 全读；写仅限 run 证据/报告目录 | 全量（只读） | 15 | 0.5–0.8 CU |
| 多个子智能体 | `subagents` | 开，2 个 | N 个 `worker` | standard（复杂任务可升 strong） | `min(N, 6)` | 按领地与角色白名单 | 按任务切片 | 40（N 人均分） | 1.0 CU/个（复杂 1.5–2.0） |
| 专家/团队 | `experts` | 关 | 2–3 个 `expert` | reviewer（异模型优先） | `min(3, N)` | 只读 + 运行验证命令 | 领域切片 | 15 | 0.35 CU/次评审 |
| 蜂群 | `swarm` | 关 | W 个 `swarm_shard` | economy / standard | 8（范围 4–16） | **只读枚举**；禁一切写与变更 | 只读召回 | 15 | 0.12–0.2 CU/片 |
| 记忆 | `memory` | 开 | 不新增节点；给每个 worker 附加召回切片 | — | — | `memory` 读工具 | 短期 + 项目记忆，top-k=5 | 5 | +0.05–0.15 CU/席位 |
| 经验 | `experience` | 开 | 不新增节点；附加经验切片 | — | — | `memory` 读工具 | 经验库 top-k=3 | 3 | +0.03–0.10 CU/席位 |
| 知识库 | `knowledge` | 关 | 不新增节点；附加知识切片 | — | — | `knowledge` 读工具 | 知识页/文档 top-k=5 | 7 | +0.05–0.20 CU/席位 |
| 全部工具与技能 | `all_tools_skills` | 关 | 不新增节点；扩大工具 schema | — | — | 全工具面（仍受领地与只读策略） | — | 0（计入席位开销） | +0.2–0.6 CU/席位（schema 2–6k tokens） |

**强制规则**：

- `lead` 永远为 1；用户取消勾选时自动补齐，并显示“主控为编队必需，已自动启用”。
- 只勾 `subagents` 而不勾 `lead` 是非法输入；编译器补主控，不报错。
- 只勾 `lead` 且无其他执行席位 → `Solo` 编队；这是合法的“低成本”形态。
- `swarm` 与写意图（`write` / `delete` / `deploy`）同时出现 → 编译器拒绝，或把蜂群降级为只读枚举并明确提示；不得静默放行。
- `experts` 永远是只读席位；不得给专家写领地。专家可以产出 patch 文件，但应用补丁必须由 worker 或主控另行派单。
- `multi_model_probe` 永远是候选生产者，不得直接写；其候选由主控裁决后交给 worker 应用。

### 2.2 成本单位与估算公式

**单席位基础成本**（CU）：

| 席位 | 一次调用 | 典型调用次数 | 小计 |
|---|---:|---:|---:|
| lead 规划 | 0.15 | 1–2 | 0.15–0.30 |
| lead 裁决/验收 | 0.20 | 1–2 | 0.20–0.40 |
| worker 标准任务 | 1.00 | 1 | 1.00 |
| worker 复杂任务 | 1.50 | 1 | 1.50 |
| worker 长程任务 | 2.00 | 1 | 2.00 |
| expert 评审 | 0.35 | 1–2 | 0.35–0.70 |
| swarm 分片 | 0.15 | 1 | 0.15 |
| multi-model 策略 | 0.80 | 1 | 0.80 |
| multi-model 选择器 | 0.30 | 1 | 0.30 |
| memory 召回 | 0.05 | 1 | 0.05 |
| experience 召回 | 0.04 | 1 | 0.04 |
| knowledge 召回 | 0.08 | 1 | 0.08 |

**编队总成本区间**：

```
low  = Σ(席位基础成本 × 0.8) × 任务复杂度系数
base = Σ(席位基础成本) × 任务复杂度系数
high = Σ(席位基础成本 × 1.3) × 任务复杂度系数
```

任务复杂度系数：简单 `1.0`；单文件 `1.0`；跨模块 `1.5`；长程 `2.0`；蜂群枚举 `1.0`；团队评审 `1.2`。

**模型档倍率**：economy `0.5`；standard `1.0`；strong `1.6–2.0`；reviewer `1.0–1.6`（若与执行者同模型则 `1.0`，异模型才取上限）。

**预算权重归一化**：

```
usable = team_budget_tokens × 0.9      // 10% 作为不可动用的应急余量
share_i = weight_i / Σ(enabled weights) × usable
```

权重只对已启用项求和；未启用的项不占份额。主控份额不得低于 `usable` 的 10%。

### 2.3 “极致执行”与“低成本”两档的差异

| 维度 | 低成本（Lean） | 标准（Standard） | 极致（Extreme） |
|---|---|---|---|
| 默认开关 | lead + 1 worker + memory + experience | lead + 2 workers + 1 expert + memory + experience | lead + 4–6 workers + 2–3 experts + swarm 8 + multi-model 3 + memory + experience + knowledge + all tools |
| 模型档 | economy / standard | standard + reviewer | strong + reviewer + economy 蜂群 |
| 并行宽度 | 1–2 | 2–4 | 6–8（蜂群可 16） |
| 质量闸门 | 自检 + 主控验收；只读任务可免独立评审 | 自检 + 独立评审 + 主控验收 | 三级全开；高风险双评审 |
| 预算份额 | 总预算 20–35% | 45–65% | 80–100% |
| 成本指数 | 0.8–1.6 CU | 2.5–4.5 CU | 6–12 CU |
| 缓存预期（同 agent 稳态） | 75–90% | 65–85% | 45–75% |
| 缓存预期（跨 agent 首轮） | 不适用（单 worker） | 40–70% | 20–55% |
| 适用 | 问答、单文件修复、快速调研 | 常规多文件改动、方案评审 | 跨模块重构、长程交付、蜂群枚举、高风险发布 |

**两档不是“同一套规则调参数”，而是不同的默认编队**：

- 低成本默认**不启用**蜂群、多模型、知识库、全工具；专家可省。
- 极致默认**强制**独立评审与检查点；蜂群只读；多模型候选必须由主控裁决；全工具仍受领地与只读策略。
- 标准是可解释的中间态：两个 worker、一个评审、无蜂群、无多模型。

### 2.4 编队编译算法（可执行规则）

输入：`switches`、任务文本、3×3 用户模式、`team_budget_tokens`、全局并发上限。

步骤：

1. **规范化**：`lead = true`；若所有执行类开关都关，则 `pattern = Solo`。
2. **任务分类**：由意图分类器与预演得出 `task_class ∈ {simple, single_file, cross_module, long_run, swarm_enum, team_review}`；拿不准取 `cross_module`，不取最低档。
3. **非法组合裁决**：
   - 写意图 + 蜂群 → `swarm_readonly` 降级，或拒绝（用户坚持写蜂群时返回 `FORMATION_SWARM_WRITE_FORBIDDEN`）。
   - 专家 + 写领地 → 移除写领地，保留只读。
   - 多模型 + 单文件 → 允许多模型，但候选必须走 diff 评审；若用户只要低成本则降级为单 worker。
4. **节点数上限**：按 §2.5 的任务类上限截断；超限时优先保留 lead、worker、expert，削减 swarm 与 multi-model。
5. **宽度**：`width = min(用户宽度, 任务类宽度上限, 全局并发上限)`；蜂群宽度单独按只读枚举上限。
6. **角色名册**：从现有角色键 `researcher / coder / sandbox / browser / guard / orchestrator` 与团队名册展开；未知角色必须标注 `personaFallback=true`，不得静默降级成通用执行者。
7. **领地切分**：按文件/模块边界分配；每个写席位至少一个独占 glob；无法切分 → `FORMATION_TERRITORY_CONFLICT`。
8. **预算分配**：按 §2.2 归一化；给每个任务预留 `task_budget`；应急余量 10%。
9. **生成 `FormationSpec`**：包含 `spec_hash`（规范化 JSON 的 sha256，排除时间戳/随机 id）。
10. **预演**：调用现有产线预演（`line.preflight` 语义）与战术推演（`tactics.simulate` 语义）；输出成功率、p90 耗时、p90 成本、失败归因。
11. **用户确认**：确认后才可执行；确认绑定 `spec_hash`。

### 2.5 任务类上限

| 任务类 | 节点上限 | 并行宽度上限 | 评审席位数 | 蜂群 | 说明 |
|---|---:|---:|---:|---|---|
| simple | 2 | 1 | 0 | 禁 | 主控 + 至多 1 个只读 worker |
| single_file | 4 | 2 | 1 | 禁 | 执行 + 评审分开 |
| cross_module | 8 | 4 | 1–2 | 只读枚举可用 | 按模块切分 |
| long_run | 10 | 6 | 2 | 只读枚举可用 | 必须有检查点与里程碑 |
| swarm_enum | 18 | 16 | 1 | 必须 | 只读；分片去重 |
| team_review | 6 | 3 | 2–3 | 禁 | 专家为主，worker 只应用修复 |

**上限来源**：现有产线 `MAX_STAGES = 3`、`MAX_WIDTH = 16`（[line/mod.rs](file:///d:/Downloads/Marguerite/core/src/line/mod.rs)）；本规格不突破这两个上限。节点上限是产品纪律，不是执行硬限制；超过上限时必须拒绝并说明原因。

### 2.6 `FormationSpec` 字段（设计契约）

| 字段 | 类型 | 必填 | 说明 |
|---|---|---|---|
| `spec_id` | string | 是 | 本次编队 id |
| `spec_hash` | string | 是 | 规范化 JSON 哈希；确认与执行绑定 |
| `pattern` | enum | 是 | `solo / fanout / panel / swarm / relay / mixed` |
| `task_class` | enum | 是 | §2.5 的六类 |
| `lead` | node | 是 | 唯一主控 |
| `nodes` | array | 是 | worker / expert / swarm_shard / multi_model_probe |
| `edges` | array | 是 | `depends_on`，含 `hard/soft` 与 `on_failure` |
| `territories` | array | 是 | `id / globs / owner / mode(rw|ro) / lease_id` |
| `budget` | object | 是 | `team_tokens / usable / weights / contingency / reserve_policy` |
| `context_policy` | object | 是 | 记忆/经验/知识/工具 schema 的切片上限 |
| `quality_policy` | object | 是 | 哪些任务强制独立评审、证据类型 |
| `cache_policy` | object | 是 | 前缀模板 id、稳定块清单、动态块位置 |
| `created_at` | string | 是 | 仅用于展示，**不进入哈希** |

---

## 3. 分工规则

### 3.1 主控的职责与禁令

| 职责 | 主控做 | 主控不做 |
|---|---|---|
| 规划 | 拆任务、定依赖、定验收标准、定预算 | 不写产品代码/文档/配置 |
| 派单 | 生成验收契约、授予领地租约、指定模型档 | 不替子体执行工具调用 |
| 裁决 | 处理冲突、选择多模型候选、决定重试/终止 | 不直接修改子体产物 |
| 验收 | 核对证据、运行集成验证、出最终裁决 | 不以“我看过了”替代命令输出 |
| 对外 | 写最终用户回复、结论摘要、风险说明 | 不把子体全文粘进回复 |

**可执行的边界**：

- 主控的写工具只允许写 run 目录：`<data_dir>/formation/<run_id>/`（计划、裁决、证据索引、最终报告）。
- 主控对工作区源码/文档/配置只有读权限；需要改动时必须派给 worker。
- 若任务小到主控可以“顺手改”，必须显式切换为 `Solo` 编队并由用户确认；不得在编队模式里越权。
- 主控不得把自己的规划文本计为“交付物”；交付物必须是可回查的文件/命令结果。

### 3.2 领地模型

| 规则 | 内容 |
|---|---|
| 写独占 | 同一 glob 同一时刻只能有一个 `rw` 租约；两个 worker 申请重叠写领地 → 拒绝并让主控重新切分 |
| 读共享 | `ro` 租约可多席位共享；默认全仓可读，除非契约显式缩小 |
| 路径规范化 | 写前 canonicalize；Windows 大小写不敏感；拒绝 `..` 逃逸与符号链接跳出 |
| 租约生命周期 | 派单时授予；任务完成/失败/取消时释放；超时自动回收 |
| 未分配领地 | 仓库根配置、CI、发布脚本默认归主控；worker 必须显式申请 |
| 跨领地写 | 工具执行前拒绝，错误码 `TERRITORY_VIOLATION`；不得靠提示词“请勿修改” |
| Shell 写 | worker 的 shell 命令必须 `cwd` 在领地内，且命令在写允许清单内；否则拒绝 |
| 测试文件 | 测试 glob 归对应实现 worker；若设独立测试 worker，则实现 worker 不得改测试 |
| 接口文件 | 公共接口/类型定义先由一个席位冻结；下游只读；改接口必须主控仲裁并升契约版本 |

### 3.3 子智能体切分规则

1. **按文件领地切分**优先：一个 worker 一个模块/目录；跨目录任务拆成多个 worker。
2. **按依赖层切分**：先用 DAG 分层；同层可并行，层间串行；硬依赖必须等上游完成。
3. **按接口切分**：接口/类型/协议先做；接口冻结后再并行实现。
4. **单 worker 文件上限**：标准任务 ≤ 5 个文件；重构 ≤ 8 个；超过则拆。
5. **单文件过大**：按符号/行区间切分，但同一时刻仍只能一个写者；评审者可读。
6. **禁止按“感觉”切分**：每个 worker 的契约必须列出交付物路径与验收命令；列不出就说明切分不成立。
7. **角色匹配**：调研→researcher；实现→coder；测试/性能→sandbox；安全/反例→guard；浏览器→browser；未知角色标注 fallback。

### 3.4 专家与团队

- **用途**：评审、深挖、风险反例、架构/安全/性能/兼容性审查；不做常规产出。
- **只读**：专家不持写租约；可运行只读命令与验证命令；可产出 patch 文件到 run 目录，由 worker 应用。
- **独立性**：专家不得是执行该任务的同一个 agent 实例；最好不同模型；至少不同角色 + 全新上下文。
- **团队名册**：从现有团队名册展开（[gateway/team.rs](file:///d:/Downloads/Marguerite/core/src/gateway/team.rs) 的组合持久化与 `TEAM_DEFS` 对齐）；名册解析不到 → 报错，不静默降级。
- **触发**：跨模块、安全、性能、架构、需求含糊、高风险发布；简单问答不启用专家。

### 3.5 蜂群

| 允许 | 禁止 |
|---|---|
| 只读文件枚举、grep、目录遍历 | 写文件、编辑、删除、移动 |
| 只读网页/文档抓取 | 发消息、提交表单、购买、部署 |
| 知识库/记忆只读召回 | 执行变更类 shell、迁移、安装 |
| 分类、摘要、去重、打标 | 直接产出最终交付物 |
| 为写任务提供“调用点/影响面”清单 | 让蜂群分片直接改代码 |

**执行规则**：

- 宽度 4–16；每片一个**不相交**的查询切片（目录/关键词/URL 列表）。
- 每片结果必须带来源（文件路径 + 行号 / URL + 抓取时间）。
- 主控按内容哈希去重；重复率与丢弃数必须上报，不静默吞掉。
- 分片失败只标记该片；失败片 > 30% 时主控重新切片或降级为普通 worker 枚举，不得假装“全量覆盖”。
- 蜂群结果只是**输入**；任何写任务必须另派 worker，并在契约中引用蜂群证据。

---

## 4. 配合协议

### 4.1 拓扑：星型，禁止子体直连

```
                 ┌──────────┐
                 │   Lead   │
                 └────┬─────┘
        ┌─────────────┼─────────────┐
        ▼             ▼             ▼
   ┌─────────┐   ┌─────────┐   ┌─────────┐
   │ Worker A│   │ Worker B│   │ Expert  │
   └─────────┘   └─────────┘   └─────────┘
        （子体之间没有边；所有消息经 Lead 转述）
```

**硬规则**：

- 编队路径**不得**调用 `Team::run_p2p` 的信箱直连；MVP 使用 `Team::run` 的“主控聚合”语义，或在 M1 新增 lead-mediated 调度。
- 子体没有对等地址簿；不得广播、不得点对点发消息、不得共享可变会话。
- 子体只能读自己的契约、自己的领地、主控转述的依赖摘要；不得读其他子体的思维链。
- 任何“协作”都必须表现为一次主控派单或一次主控转述；没有例外。

### 4.2 消息类型

| 类型 | 方向 | 作用 | 必填字段 |
|---|---|---|---|
| `order` | Lead → Node | 派单 | `task_id, contract_id, node_id, deadline, budget` |
| `contract` | Node → Lead | 接单时产出验收契约 | §4.3 全部字段 |
| `progress` | Node → Lead | 进度/工具事件 | `task_id, state, current_step, tokens_used, artifacts` |
| `result` | Node → Lead | 交付 | `summary, artifact_refs, evidence_refs, diff_stat, open_issues` |
| `review` | Expert → Lead | 评审结论 | `target_task, verdict, findings, evidence_refs` |
| `verdict` | Lead → Node/Run | 裁决 | `task_id, verdict, reason, next_action` |
| `stop` | Lead → Node | 停止 | `task_id, reason, checkpoint_id` |

消息统一带 `run_id / msg_id / schema_version / created_at`；`created_at` 只用于展示与排序，不进入哈希。

### 4.3 验收契约（接单必填）

| 字段 | 必填 | 校验规则 |
|---|---|---|
| `contract_id` | 是 | 全局唯一；版本化 |
| `task_id` / `node_id` | 是 | 与派单一致 |
| `owner` | 是 | 执行席位 id |
| `write_territory` | 是 | 非空 glob 列表；每个 glob 必须能落到仓库内 |
| `read_scope` | 是 | 至少包含交付物依赖；不得为空 |
| `deliverables` | 是 | 每项含 `path`、`type`、`acceptance`（可判真的条件） |
| `verification` | 是 | 每项含 `command`、`cwd`、`timeout_s`、`expected_exit`、`expected_output`（正则或子串） |
| `prohibited_changes` | 是 | 非空 glob；至少包含“领地外全部” |
| `evidence_required` | 是 | `command/test/screenshot/diff/file_hash` 的组合 |
| `budget` | 是 | `tokens / tool_calls / wall_time_s` |
| `depends_on` | 否 | 上游 `task_id` + `hard/soft` + `on_failure` |
| `done_definition` | 是 | 一句话，必须能映射到 `deliverables + verification` |

**接单校验**：

- 缺任一必填字段 → `CONTRACT_INCOMPLETE`，子体不得开始。
- `deliverables` 为空或不可判真 → 拒绝。
- `verification` 为空 → 拒绝（只读调研任务也必须给出“可回查的来源/命令”）。
- `write_territory` 与已有租约重叠 → `TERRITORY_CONFLICT`，主控重新切分。
- 契约哈希随结果一起回传；结果与契约不匹配 → `CONTRACT_DRIFT`。

### 4.4 回报规则

- `result.summary` ≤ 800 tokens；只写结论、关键决策、风险、未完成项。
- 代码/长文档不进消息；写入 run 目录或工作区，消息里只放 `path + line range + sha256`。
- `diff` 以 patch 文件引用，不贴全文；`diff_stat` 给增删行数。
- 每个结论至少一条 `evidence_ref`；没有证据的结论标 `unverified`。
- 主控最多发 2 轮澄清；超过则判 `failed` 或 `needs_user`，不得无限追问。
- 同一任务重复结果按 `task_id + contract_hash + output_hash` 去重；重复执行必须新 `attempt`。

### 4.5 汇流与冲突裁决

主控在所有任务进入终态后执行：

1. **完整性检查**：每个任务是否有 `result + evidence + review`；缺一即不能进入验收。
2. **领地检查**：`git status` / `git diff --stat`；任何领地外改动 → `TERRITORY_VIOLATION`，不得验收。
3. **集成验证**：运行契约外的集成命令（构建、测试、lint）；失败即整体失败，不允许“分任务都过了”冒充集成通过。
4. **冲突分类与裁决**：

| 冲突类 | 判定 | 裁决规则 |
|---|---|---|
| 同文件重叠写 | 两个 worker 改了同一文件 | 协议违规；保留契约优先者，另一方结果作废；主控重新派单 |
| 接口不一致 | 调用方与被调方签名/类型不符 | 以接口契约为准；先冻结接口的席位优先；另一方适配 |
| 测试矛盾 | 一方通过、一方失败 | 测试是权威；失败方必须修复或回滚 |
| 语义冲突 | 两种都自洽的方案 | 主控按验收标准选；平票选 diff 更小、风险更低者 |
| 证据冲突 | 两份证据结论相反 | 以可复现命令为准；不可复现的证据作废 |

5. **裁决记录**：每个冲突必须记录 `conflict_id / 证据 / 选择 / 理由`；进入证据链。
6. **最终裁决**：主控出 `passed / failed / unverified / unknown`，与 [ledger.rs](file:///d:/Downloads/Marguerite/core/src/harness/ledger.rs) 的四个合法结论一致。

---

## 5. 质量控制

### 5.1 三级闸门

| 闸门 | 执行者 | 输入 | 输出 | 失败动作 |
|---|---|---|---|---|
| G1 自检 | 任务 owner | 契约、diff、命令输出 | `SelfCheckReport` | 修复；修不动则 `failed`，不得进入 G2 |
| G2 独立评审 | 非 owner 的 expert / reviewer | 契约、diff、证据、验收标准 | `ReviewVerdict` | `request_changes` 退回一轮；`reject` 直接失败 |
| G3 主控验收 | Lead | G1 + G2 + 集成验证 + 领地检查 | `FinalVerdict` | 失败/退回/终止；不得越级判过 |

**独立性定义**：

- 必须是不同 agent 实例；不能是 owner 的自问自答。
- 必须使用不同角色提示；最好不同模型。
- 必须重新从磁盘读取产物与证据；不得只读 owner 的总结。
- 若环境只有一个模型：允许“同模型 + 异角色 + 全新上下文”，但必须在界面标注 `independence: role-only`，且高风险任务仍需第二个评审（可为只读专家 + 人工确认）。
- 同一 agent 的自检只算 G1，不算 G2。

### 5.2 证据规格

| 证据类型 | 必填 | 有效性规则 |
|---|---|---|
| `command` | `command, cwd, exit_code, started_at, ended_at, output_digest, output_excerpt` | `exit_code` 必须存在；`exit_code=0`；输出摘要与完整日志哈希一致；命令可复现 |
| `test` | `command, passed, failed, ignored, duration_s` | `failed=0`；`passed>0`；不得用“没跑”冒充通过 |
| `screenshot` | `path, sha256, captured_at, target` | 文件存在且非空；UI 证据必须能对应到页面/窗口；关键交互需前后对比 |
| `diff` | `patch_path, sha256, files_changed, insertions, deletions` | patch 可应用；变更文件在领地内 |
| `file_hash` | `path, size, sha256` | 文件存在；`size>0`；哈希与产物一致 |
| `log` | `source, digest, excerpt` | 只能佐证，不能替代 `command/test` |

**禁止**：

- 只有“已完成”“看起来没问题”“应该可以”而没有命令输出。
- 截图只有局部、无时间/目标，无法判断对应哪次运行。
- 用 `status=ok` 冒充 `passed`；`ledger.rs` 明确 `status=ok` 只能推出 `unverified`。
- 用子体的总结替代证据；总结是索引，不是证据。

### 5.3 风险分级与闸门矩阵

| 变更类型 | G1 | G2 | G3 | 额外要求 |
|---|---|---|---|---|
| 只读问答/调研 | 必需 | 可选 | 必需 | 来源可回查 |
| 只改文档 | 必需 | 可选 | 必需 | 链接/事实核对 |
| 单文件代码 | 必需 | **必需** | 必需 | 单测/构建 |
| 多文件/重构 | 必需 | **必需**（异模型优先） | 必需 | 集成测试 + 领地检查 |
| 安全/权限/密钥 | 必需 | **双评审**（含 guard 角色） | 必需 | 人工审批 + 检查点 |
| 删除/迁移/发布 | 必需 | **双评审** | 必需 | 检查点 + dry-run + 用户确认 |
| 跨模块接口 | 必需 | **必需** | 必需 | 接口冻结记录 |

### 5.4 与现有 `CompletionGate` 的映射

现有 [completion_gate.rs](file:///d:/Downloads/Marguerite/core/src/governance/completion_gate.rs) 已提供 `Criterion`、`VerificationStatus`、`CompletionVerdict`、`PlacationDetector`。本规格要求：

- `Criterion` 必须来自契约的 `deliverables + verification`，不得由模型自由发挥。
- `passed` 至少满足一条可执行判据 + 产物存在性检查；否则 `unverified`。
- `failed` 任一判据失败；`unknown` 外部依赖不可用。
- `PlacationDetector` 命中且无证据 → `unverified`，不得 `passed`。
- 验收结论写入 `harness` 台账；`verdict` 只能是四个合法值之一。

### 5.5 退回与重审

- G2 `request_changes` → 只允许**一轮**修改；修改后必须重新 G1 + G2。
- 修改后 diff 变化 → 原评审作废；必须重审，不得复用旧结论。
- G3 驳回 → 主控可重派一次；第二次仍失败 → 任务 `failed`，不得无限循环。
- 任何“改完直接说通过”都视为未评审；证据链里没有新的 `review` 记录即无效。

---

## 6. 防错与止损

### 6.1 预演等于执行权

执行权流程：

```
编译 FormationSpec
   → 预演（战术推演 + 权限门 + 成本区间 + 领地校验）
   → 用户确认（绑定 spec_hash）
   → 锁定 plan_hash
   → 执行
```

**硬规则**：

- 未经预演与确认，不得执行任何写操作；只读问答可豁免预演，但仍要编译。
- `plan_hash` 包含：`FormationSpec`、`LineSpec`、预算、领地租约、工具策略、验收标准；**不包含**时间戳、随机 id、用户展示文本。
- 执行每个阶段前校验 `plan_hash`；运行中发现需要偏离（新文件、额外工具、额外席位）→ 暂停，提交 `formation.amend`，生成新 hash，重新确认。
- `PLAN_DRIFT`：实际执行与锁定计划不一致 → 立即停止，不得“边跑边改计划”。
- 预演结论必须带“未知”标注：样本不足的失败先验不得伪装成实测（复用 `tactics` 的 `unknowns` 纪律）。

### 6.2 检查点

| 触发点 | 何时 | 必须记录 |
|---|---|---|
| 首次写之前 | 任何 `rw` 工具调用前 | `checkpoint_id, base_commit, dirty_state, untracked_files` |
| 每波写之前 | 每个 DAG 波次开始 | 同上 + `wave_id` |
| 破坏性操作前 | 删除/迁移/批量替换/发布 | 同上 + 影响面清单 |
| 应用多文件补丁前 | patch 应用前 | 同上 + patch hash |
| 依赖安装/升级前 | 包管理器写操作前 | 同上 + lockfile hash |

**回滚语义**：

- 已跟踪文件：恢复到检查点内容。
- 快照后新建的文件：检查点**不能删除**；必须依赖 run 的 `created_files` 清单，逐个确认后清理；不属于本 run 创建的文件一律不删。
- 回滚后必须运行 `git status` + 关键文件哈希比对，记录证据；不得只口头说“已回滚”。
- 检查点失败 → 阻止写操作（fail-closed），不得继续。

### 6.3 失败隔离

状态机：

```
queued → running → waiting_approval → completed
                    ↘ failed
                    ↘ blocked
                    ↘ stalled
                    ↘ cancelled
                    ↘ degraded
```

| 状态 | 含义 | 允许转移 |
|---|---|---|
| `queued` | 已派单未开始 | running / cancelled |
| `running` | 正在执行 | waiting_approval / completed / failed / stalled |
| `waiting_approval` | 等待人工裁决 | running / failed（超时） / cancelled |
| `completed` | 交付且通过 G1（不等于最终 passed） | G2/G3 后进入最终裁决 |
| `failed` | 执行失败 | 主控可重派；不得自动重试 |
| `blocked` | 上游硬依赖失败 | 上游恢复后回到 queued；否则保持 |
| `stalled` | 无进展 | 主控重派/缩范围/终止 |
| `cancelled` | 用户或主控停止 | 终态 |
| `degraded` | 部分交付但满足最低验收 | 主控决定是否进入 G2 |

**依赖语义**：

- `on_failure: block` → 下游 `blocked`；独立分支继续。
- `on_failure: degrade` → 下游带部分输入继续，并标注 `degraded_input`。
- `on_failure: skip` → 下游跳过，主控记录缺口。
- 单个 worker 失败**不阻塞整轮**；只有主控失败才终止整轮。
- 主控失败不得自动提拔某个 worker 当主控（会破坏角色分离）；只能用户重跑或明确改选。

### 6.4 循环与无进展检测

| 信号 | 阈值 | 动作 |
|---|---|---|
| 同一 agent 同一工具同参连续调用 | 3 次 | 停止该 agent，`LOOP_DETECTED` |
| 同一 agent 连续空转轮次 | 3 轮 | 停止该 agent |
| 同一任务输出哈希重复 | 2 次 | 判无进展，退回或停止 |
| 连续无状态变化 | 5 分钟（可配置） | 标记 `stalled`，主控重派/缩范围 |
| 预算消耗 ≥40% 且无任何产物 | 首次 | 警告并要求缩小范围 |
| 预算消耗 ≥70% 且无任何产物 | 首次 | 停止并重规划，不得继续烧 |
| DAG 关键路径 2 个心跳无变化 | 30s/心跳 | 标记 `stalled` |
| 同一任务重派 | 2 次 | 判 `failed`，升级给用户 |

现有 [turn_budget.rs](file:///d:/Downloads/Marguerite/core/src/agent/turn_budget.rs) 已实现“同工具同参 3 次 / 连续 3 轮空转 / 审批被拒后重试”的回合级检测；编队层只做**跨席位、跨任务**的同族检测，不重复实现回合内逻辑。

### 6.5 跨领地写：执行层拒绝

- 拦截点：工具执行前（write / edit / delete / move / shell 写），不是提示词。
- 校验：canonicalize 路径 → 匹配租约 → 检查读写模式 → 检查命令白名单。
- 拒绝：返回 `TERRITORY_VIOLATION`，写入审计与证据链；不得静默重定向到别的目录。
- Shell：worker 的 `cwd` 必须在领地内；写类命令必须在允许清单；否则拒绝。
- 主控也不能绕过；需要新领地时走 `formation.amend` 授予新租约，原租约不自动扩大。
- 读跨领地默认允许；契约可显式缩小读范围。

### 6.6 审批超时与重试

| 规则 | 内容 |
|---|---|
| 单飞 | 每个 `approval_id` 同时只有一个等待者；不得并发复用 |
| 超时 | 默认 300s（可配置）；超时即终态 `expired`，fail-closed |
| 禁止重试 | 超时后不得自动重发同一命令、同一审批 id；必须由主控新建任务 + 新审批 id |
| 拒绝 | 拒绝后不得重试同一命令；需要换方案，重新派单 |
| 逐次审批 | 不批量批准跨席位；每个工具调用独立审批 |
| 可见性 | 卡片显示倒计时、超时原因、下一步；不得只弹 toast |
| 审计 | 审批 id、工具、参数摘要、裁决人、时间、结果全部入台账 |

当前 [approval_registry.rs](file:///d:/Downloads/Marguerite/core/src/guard/approval_registry.rs) 已在超时后消费并移除挂起项；编队层要补的是**禁止重试的终态传播**，不是再建一个审批队列。

### 6.7 停止与止损

- 用户停止：取消所有 queued/running；正在执行的写操作在原子步骤后停；写后必须留检查点；未完成的任务标 `cancelled`，不得声称完成。
- 预算止损：达到团队预算 100% 立即停止；输出部分结论与缺口，标 `budget_exhausted`。
- 质量止损：G2 连续两次 `reject` → 停止该任务；不得第三次“再试试”。
- 安全止损：密钥/权限/发布类操作审批超时 → 直接失败，不提权、不绕过。

---

## 7. Token 治理

### 7.1 预算账本

| 字段 | 含义 | 规则 |
|---|---|---|
| `team_budget_tokens` | 本次编队总预算 | 由模式/任务类/用户设置决定 |
| `usable` | 可分配预算 | `team_budget × 0.9`；10% 应急余量不可动用，除非主控显式申请 |
| `weight_i` | 席位权重 | §2.1；只对启用项求和 |
| `share_i` | 席位份额 | `weight_i / Σweight × usable` |
| `reserved` | 已预留 | 派单时按任务 `task_budget` 预留 |
| `spent` | 已消耗 | 每次模型调用/工具调用后累加 |
| `reclaimed` | 已回收 | 闲置/完成任务的未用预留回到池 |
| `remaining` | 余额 | `usable - spent - reserved + reclaimed` |

**硬规则**：

- 任务超支上限 = 预留的 120%；达到即暂停，向主控申请追加；不得静默借用其他任务预算。
- 全局达到 100% → 停止；120% 是绝对红线，任何情况下不得越过。
- 闲置回收：席位无任务 2 分钟 → 释放未用预留；保留席位热态（上下文摘要），但不再占预算。
- 任务完成/失败/取消 → 立即释放剩余预留。
- 所有 token 计数按 `usage` 真实计量；缓存命中单独记 `cache_read_tokens`，不混入普通 prompt 成本。

### 7.2 上下文切片

每个席位只接必要上下文，不接全量历史。

| 切片 | 上限 | 规则 |
|---|---:|---|
| 验收契约 | 400 tokens | 只给本任务契约 |
| 相关文件 | 任务预算的 40% | 只给领地 + 接口文件；片段带行号；不给全仓 |
| 记忆 | 10% | top-k=5；每条约 300–800 tokens |
| 经验 | 5% | top-k=3；只给同族任务 |
| 知识库 | 15% | top-k=5；每块 ≤500 tokens |
| 工具 schema | 20% | 只给允许工具；全工具时上限 6k tokens |
| 历史 | 0（默认） | 只给主控转述的决策/依赖摘要；不给其他席位完整对话 |

**总上下文 ≤ 模型窗口的 70%**，留 30% 给推理与输出。

**切片纪律**：

- 动态内容（记忆召回、经验提示、知识块、用户输入）必须放在稳定块之后；不得插到系统前缀中间。
- 文件引用优先 `path + line range + hash`；需要全文时写文件引用，不粘贴。
- 同一内容不在多个席位重复注入；主控负责去重与共享引用。
- 记忆/知识召回失败 → 标注 `context_gap`，不得假装“没有相关知识”。

### 7.3 回报与摘要

- 子体回报 ≤800 tokens；主控汇总 ≤1200 tokens 给用户。
- 代码、日志全文、长文档一律落文件，消息只放引用。
- 每条结论最多 3 条关键证据；其余放证据层。
- 主控聚合时按内容哈希去重；重复结论保留一条并标注来源数。
- 摘要必须包含：完成了什么、没完成什么、证据在哪、风险是什么；不得只写“已完成”。

### 7.4 席位复用

- `agent_slot_key = role + territory + model`；同键任务**串行复用**同一席位，不新开。
- 复用上下文只保留：契约、上次结果摘要、关键决策；不保留完整工具轨迹。
- 席位闲置 3 分钟 → 释放槽位，但保留摘要；下次同键任务可重建。
- 单轮最多新开 8 个席位；任务多于席位时排队，不得无限 spawn。
- 同一领地的小任务批量合并给一个 worker；不得“每改一行开一个 agent”。

### 7.5 成本显示

- 有价目表：显示 `cost_usd` + token；价目表来源与时间必须可见。
- 无价目表：`cost_usd = null`，只显示 token 与 CU 估算；**不得显示 $0.00**。
- 每个席位、每个任务、整个 run 三级汇总；缓存命中单独列。
- 预算面板显示 `reserved / spent / reclaimed / remaining`；未知字段显示“不可测”。

---

## 8. 缓存命中

### 8.1 前缀稳定硬规则

前缀按以下顺序拼接；**前四块必须逐字节稳定**：

| 顺序 | 块 | 是否稳定 | 内容要求 |
|---:|---|---|---|
| 1 | 全局系统契约 | 稳定 | 产品身份、安全边界、输出格式；版本化；无时间戳/随机 id |
| 2 | 工具 schema | 稳定 | 按工具名排序；规范化 JSON（键排序、无多余空白）；同模型同工具域必须同字节 |
| 3 | 团队共享知识块 | 稳定 | 按内容哈希排序；清单版本化；未变内容不得重写 |
| 4 | 角色备忘 | 稳定 | 每角色一份模板；模板版本化；同角色同模型必须同字节 |
| 5 | 任务契约 | 动态 | 每次任务不同；放在稳定块之后 |
| 6 | 记忆/经验/知识召回 | 动态 | 必须放尾部；不得插到稳定块中间 |
| 7 | 用户输入/历史/工具结果 | 动态 | 追加式；压缩后视为新前缀 |

**十条硬规则**：

1. 时间戳、随机 UUID、会话 id、用户名、当前时间不得出现在第 1–4 块。
2. 任何动态内容必须位于最后一个稳定块之后；否则前缀从该字节起全部失效。
3. 同一模型、同一工具域、同一知识清单版本 → 第 1–4 块字节完全一致。
4. 工具定义按名称排序；描述稳定；不得按席位临时裁剪工具 schema（要裁剪就换模板）。
5. 知识/记忆块按内容哈希寻址；内容不变则字节不变；内容变化则新哈希、新模板。
6. 角色备忘模板版本化；改模板 = 换 `prefix_template_id`，旧缓存作废，这是预期成本。
7. 规范化 JSON 用于哈希：键排序、无无意义空白、统一数字格式。
8. 不同模型不得共享 provider 前缀缓存（tokenizer / 命名空间不同）；跨模型命中按 0 处理。
9. 密钥、token、个人隐私不得进入前缀；必须脱敏。
10. 缓存命中不得压过正确性：内容哈希不一致时必须重算，不得服务旧记忆。

`prefix_template_id = sha256(model_family + tool_schema_hash + kb_manifest_hash + role_memo_hash + global_system_hash)`

**漂移检测**：每个模板用现有 `PrefixCacheTracker::observe_stable_prefix_scoped(scope, prefix)` 记录；同一模板前缀漂移 > 0 即告警，并在证据层标 `PREFIX_DRIFT`。

### 8.2 可达成目标（诚实口径，不承诺 90%）

以下数字是**测量目标区间**，不是产品承诺；实际取决于 provider 是否支持前缀缓存、最小可缓存块、模型与 tokenizer。

| 场景 | 同 agent 连续回合 | 跨 agent 首轮 | 能否到 90% | 前提 |
|---|---|---|---|---|
| 问答，系统/工具稳定，无压缩 | 75–90%（中位约 85%） | 不适用 | **不能承诺**；长历史 + 短输入可能接近 90% | 同模型、无记忆前插、无压缩 |
| 同一回合内工具回路（同 agent） | **85–97%**（第 2 次调用起） | 不适用 | **只有这里可能稳定超过 90%** | 追加式、工具结果只追加、不重写前缀 |
| 多 agent 同模型，共享模板 + 短角色备忘 | 70–90% | **40–70%** | 跨 agent 首轮**不能** | 第 1–4 块同字节；角色备忘短 |
| 多 agent 同模型，长角色备忘 / 独立工具域 | 60–85% | **10–30%** | 不能 | 角色/工具差异吃掉共享前缀 |
| 多 agent 异模型 | 各模型内 40–70% | **0%（跨模型）** | 不能 | tokenizer/命名空间不同 |
| 蜂群只读枚举（同模型） | 不适用（一次性） | **50–75%** | 不能 | 共享前缀 + 短任务切片 |
| 长程多日，含压缩/重启 | 35–65% | 20–40% | 不能 | 压缩会重写历史，命中周期性掉底 |
| 记忆/知识重注入（尾部） | 60–85% | 30–50% | 不能 | 动态块在尾部，不破坏前缀 |
| 任意会话/agent 第一次请求 | **0%** | **0%** | 定义上不能 | 冷启动无缓存 |
| provider 不支持前缀缓存 / 低于最小块 | 0% | 0% | 不能 | 供应商限制 |
| 每席位不同工具 schema | 50–80% | 10–30% | 不能 | schema 差异是硬断裂 |

**明确结论**：

- **不承诺 90%。** 只有“同 agent、同一回合、追加式工具回路”有较稳定的 90%+ 可能；跨 agent 首轮、冷启动、跨模型、压缩后，结构上到不了 90%。
- 任何宣传必须同时给出分母、样本数、provider、模型、是否压缩；缺一即视为虚报。
- 蜂群/专家这类一次性席位，首轮命中上限由“共享块占比”决定，不由愿望决定。

### 8.3 测量口径

| 指标 | 公式 | 说明 |
|---|---|---|
| `server_cache_hit_rate` | `Σ cache_read_tokens / Σ prompt_tokens` | provider 上报的缓存读 token / 输入 token；**按请求汇总后相除，不得平均百分比** |
| `cold_start_hit_rate` | 第一次请求的命中率 | 通常为 0；单独报告，不混入稳态 |
| `steady_state_hit_rate` | 排除每个 agent 第一次请求后的汇总 | 用于判断模板是否稳定 |
| `cross_agent_first_turn_hit_rate` | 每个 agent 首轮 `cache_read / prompt` 的汇总 | 衡量共享前缀设计 |
| `client_hit_rate` | 客户端精确缓存命中率 | 与 provider 缓存**分开**，不得相加 |
| `prefix_reuse_ratio` | `prefix_saved_tokens / prompt_tokens` | 本地前缀复用；不是 provider 缓存 |
| `unknown` | — | provider 未上报字段 → `null`，显示“不可测”，不得写 0 |

**样本要求**：

- 单次运行只能作参考；`n < 5` 不得下结论。
- A/B（模板开/关）至少 20 次同任务运行；比较总 token 成本，不只比较命中率。
- 报告必须带：模型、provider、时间窗、是否压缩、上下文切片版本、`prefix_template_id`。
- 缓存收益按“节省的输入 token”计，不按“命中率”计；命中但输出变长可能总成本更高。

### 8.4 优化动作与预期增量（非保证）

| 动作 | 预期增量 | 代价 |
|---|---|---|
| 记忆/知识从稳定块移到尾部 | 同 agent 连续回合 +10–25pp | 首轮无收益 |
| 工具 schema 稳定排序/同字节 | 跨 agent +5–15pp | 需要 schema 版本管理 |
| 缩短角色备忘 | 跨 agent +5–10pp | 角色个性变弱 |
| 同模型席位共享模板 | 跨 agent 从 0 → 40–70% | 需要模型档统一 |
| 避免运行中切换模型 | 防止跨模型 0% | 可能牺牲能力 |
| 避免运行中压缩 | 防止命中周期掉底 | 长程需要压缩，需权衡 |
| 同模板席位并发启动 | 提高 provider 缓存窗口复用 | 受并发闸门限制 |

### 8.5 缓存安全边界

- 不跨用户、不跨团队共享缓存；按会话/run 作用域隔离。
- 不缓存密钥、凭据、个人数据；缓存键不得包含敏感明文。
- 缓存命中不跳过验证；证据链仍必须新鲜。
- 记忆内容变化 → 新哈希；不得用旧缓存冒充新事实。

---

## 9. 可观测与可视化

### 9.1 数据源

| 数据 | 来源 |
|---|---|
| 运行/节点状态 | 新编队事件 + 现有 `agent.started/stopped`、`session.event.progress` |
| 工具调用 | `session.event.tool_use_start` / `tool_result`（注意事件名不是 `tool_call`） |
| 审批 | `session.event.approval` + `/api/approvals` |
| 成员投影 | `team.members`（[member_registry.rs](file:///d:/Downloads/Marguerite/core/src/orchestration/member_registry.rs)） |
| 台账/回放 | `harness.ledger.query/replay`（[ledger.rs](file:///d:/Downloads/Marguerite/core/src/harness/ledger.rs)） |
| 缓存 | `cache.status`（[gateway/cache.rs](file:///d:/Downloads/Marguerite/core/src/gateway/cache.rs)） |
| token/成本 | `usage` 台账 + [usage/attribution.rs](file:///d:/Downloads/Marguerite/core/src/usage/attribution.rs) + [agent/cost.rs](file:///d:/Downloads/Marguerite/core/src/agent/cost.rs) |
| 战术推演/复盘 | [tactics/mod.rs](file:///d:/Downloads/Marguerite/core/src/tactics/mod.rs)、`tactics.replay` |

### 9.2 编队图

节点类型：`lead / worker / expert / swarm_shard / multi_model_probe`。

节点状态（必须覆盖用户要求的五态，另加三态）：

| 状态 | 含义 | 视觉 |
|---|---|---|
| `queued` | 已派单未开始 | 灰/虚线 |
| `running` | 执行中 | 主色 + 进度 |
| `waiting_approval` | 等审批 | 警示色 + 倒计时 |
| `failed` | 失败 | 错误色 + 原因 |
| `completed` | 已完成（待终审） | 成功色 + 待验收标记 |
| `blocked` | 上游硬依赖失败 | 灰 + 阻塞原因 |
| `stalled` | 无进展 | 警示色 + 最后活动时间 |
| `cancelled` | 已停止 | 中性 + 终止原因 |

**节点卡必须显示**：角色、模型档、当前步骤、token 用量、预算余额、缓存命中、领地、契约 id、证据数。

**边**：`depends_on`，区分 `hard/soft`；失败边显示 `on_failure` 策略。

### 9.3 依赖 DAG

- 按层/波展示；同层并行；关键路径高亮。
- 阻塞节点显示“等待谁 + 为什么”。
- 主控的汇流/裁决是特殊节点（`merge/arbitrate`），不是普通 worker。
- 支持展开/折叠；>50 节点虚拟化。

### 9.4 每 agent 的 token 与缓存面板

| 列 | 说明 |
|---|---|
| `agent_id / role / model` | 身份 |
| `prompt_tokens / completion_tokens / cached_tokens` | 真实计量 |
| `server_cache_hit_rate` | 按请求汇总；未知 `null` |
| `client_hit_rate` | 单独列 |
| `budget_reserved / spent / remaining` | 预算账本 |
| `tool_calls / failures` | 执行质量 |
| `cost_usd` | 有价目表才显示；否则 `null` |
| `prefix_template_id` | 缓存模板 |

**边界**：当前没有 per-agent 归因，MVP 只能显示“全局缓存 + run 级 token”；席位级缓存列在 M2 完成后才可用。缺数据必须显示 `source_gaps`，不得用全局数字冒充席位数字。

### 9.5 证据链

- 每条证据有 `evidence_id / task_id / agent_id / type / command / exit_code / artifact / digest / captured_at`。
- 链路：`order → contract → progress → result → evidence → review → verdict`。
- 证据可展开：命令、输出摘要、完整日志路径、产物路径、哈希。
- 证据不足的任务在界面上标“未验收”，不得与“通过”混排。

### 9.6 时间线回放

- `formation.replay(run_id)` 返回按 `seq` 排序的帧；回放摘要排除时间戳（与 `harness` 的确定性回放一致）。
- 支持：跳到检查点、跳到审批、跳到失败、对比“计划 vs 实际”。
- 回放只读；不得从回放里重放写操作。
- 时间线显示审批等待、预算变更、重派、回收、停止原因。

### 9.7 事件与 RPC 契约（设计）

| 方法/事件 | 类型 | 关键字段 |
|---|---|---|
| `formation.compile` | 同步 | `switches, task, mode → FormationSpec + estimate` |
| `formation.preflight` | 同步 | `spec → verdict, cost_range, risks, unknowns` |
| `formation.run` | 异步 | `spec_hash, confirmed → run_id` |
| `formation.status` | 同步 | `run_id → nodes, edges, budget, verdict` |
| `formation.amend` | 同步 | `run_id, reason, patch → new spec_hash` |
| `formation.cancel` | 同步 | `run_id, node_id? → cancelled` |
| `formation.replay` | 同步 | `run_id → frames, digest` |
| `formation.run.started` | 事件 | `run_id, spec_hash, pattern` |
| `formation.node.updated` | 事件 | `run_id, node_id, status, step, tokens` |
| `formation.budget.updated` | 事件 | `run_id, reserved, spent, reclaimed` |
| `formation.evidence.added` | 事件 | `run_id, task_id, evidence_id, type, digest` |
| `formation.verdict` | 事件 | `run_id, task_id, verdict, reason` |
| `formation.run.completed` | 事件 | `run_id, verdict, totals, gaps` |

**契约纪律**：新增 RPC 必须以 Rust 为先（RUST_FIRST），前端字面量必须与 Rust 方法表对账；缺失/幽灵声明由现有契约守卫拦截。

### 9.8 降级诚实

- 数据源未接入：显示 `source_gaps`，不显示 0。
- 成员投影只覆盖走 `ProgressReporter` 的路径；solo 无成员是正确空态。
- 投影有界（最多 512 成员/会话）：超出显示 `dropped` 计数，不假装全量。
- 缓存/成本未知：`null` + “不可测”。

---

## 10. 会话界面

### 10.1 布局

```
┌────────────────────────────────────────────────────────────┐
│ 运行头：任务摘要 · 编队形态 · 预算 · 状态 · 停止/暂停       │
├────────────────────────────────────────────────────────────┤
│ 编队条： [Lead] [Worker A] [Worker B] [Expert] [Swarm×8]    │
│         默认折叠为摘要卡；点开看契约/结果/证据               │
├────────────────────────────────────────────────────────────┤
│ 主会话：结论层（默认） / 证据层 / 原始日志                   │
│         子体产出折叠为摘要卡；可展开、可跳转                 │
├────────────────────────────────────────────────────────────┤
│ 输入区：编队开关 · 实时预估（角色 + 成本区间 + 缓存预期）   │
└────────────────────────────────────────────────────────────┘
```

### 10.2 输入区：编队开关

**分组**：

1. 执行规模：`extreme_multi_model`、`subagents`（数量 1–8）。
2. 协作角色：`experts`（数量 1–3）、`swarm`（宽度 4–16）。
3. 上下文：`memory`、`experience`、`knowledge`。
4. 工具：`all_tools_skills`。

**每个开关必须显示**：

- 当前状态、默认值、关闭后的替代行为。
- 勾选后的角色预览（例如“将启用 1 主控 + 2 子体 + 2 专家”）。
- 成本区间（`low–high CU` + token 区间），并标注“估算，不含未定价费用”。
- 缓存预期区间（按 §8.2 场景匹配；不承诺 90%）。
- 不可用的原因（例如“蜂群不用于写任务”），而不是灰掉不给理由。

**实时预估公式**：

```
preview_cost = 编译出的席位基础成本之和 × 复杂度系数
low = preview_cost × 0.8
high = preview_cost × 1.3
preview_tokens = Σ(席位上下文切片上限 + 预计输出)
```

**持久化**：按会话保存上次选择；提供“恢复推荐编队”；默认不自动勾选蜂群/多模型/全工具。

**校验**：

- 非法组合在点击发送前给出原因与替代方案；不得发送后才报错。
- `lead` 不可关闭；关闭时自动补齐并提示。
- 开关变化 → 重新编译 → 预估更新；不触发实际执行。

### 10.3 输出分层

| 层 | 默认 | 内容 | 交互 |
|---|---|---|---|
| 结论层 | 显示 | 最终答案、裁决、关键决策、产物清单、风险 | 可复制、可导出 |
| 证据层 | 显示 | 契约、命令输出、测试、截图、diff、评审结论 | 可展开、可跳转文件 |
| 原始日志 | 隐藏 | 工具日志、事件流、思考摘要 | 需显式展开；有上限；可下载 |

**规则**：

- 默认只显示结论层 + 证据层；原始日志不默认灌入 DOM。
- 每个结论旁有“证据”入口；无证据的结论标 `unverified`。
- 失败/阻塞节点在结论层直接可见，不藏在日志里。
- 导出 Markdown 时按层导出，证据带路径与哈希。

### 10.4 与现有界面的合并

- 现有 `ChatComposer` 的 `orchestration` 四按钮与 `LineDock` 不得并存为两套选择器。
- 合并方案：编队开关是唯一入口；旧五形态映射为预设（`single/subagent/team/expert/swarm`）；`LineDock` 只保留“计划 / 预演 / 回执”抽屉。
- `ChatView` 现有的 `orchestration` 状态与 `line` 状态合并为一个 `formation` store；发送前只编译一次。
- 旧客户端仍可调 `orchestrate.run`；新入口走 `formation.compile → formation.run`。

### 10.5 交互与可用性

- 子体摘要卡：角色、状态、一句话结果、token、证据数；点击展开。
- 审批内联在节点卡：允许/拒绝、倒计时、超时原因；不弹全屏 modal。
- 停止：确认后取消所有节点；写操作在原子步骤后停；显示已保存检查点。
- 重规划：保留已完成任务，只重派失败/阻塞；不得整轮重跑。
- 键盘：Tab 遍历开关；Enter 发送；Esc 关闭抽屉；焦点不丢。
- 动效：只用于状态变化；`prefers-reduced-motion` 下静止。
- i18n：6 个 locale 全量键；不得硬编码中文。
- 性能：>50 节点虚拟化；>8 节点默认折叠；日志懒加载。

---

## 11. 场景矩阵

### 11.1 逐场景规则

| 场景 | 触发特征 | 编队建议 | 并行宽度 | 预算档 | 预期缓存 | 质量闸门 | 失败预案 |
|---|---|---|---|---:|---|---|---|---|
| 简单问答 | 短问题、无写意图、无实时数据 | Solo：lead + 可选 1 只读 worker；不启专家/蜂群/多模型 | 1 | 5–10% | 首轮 0%；连续 75–90% | 自检 + 主控 | 直接答；不确定时 1 个只读检索；不烧工具 |
| 单文件修复 | 明确文件/函数、单点改动 | lead + 1 worker + 1 reviewer；不用蜂群；记忆可选 | 1（评审串行） | 15–25% | 同 agent 70–90%；跨 agent 40–65% | 三级全开 | worker 失败 → 同槽重派一次（带错误）；评审拒绝 → 一轮修改；仍失败则上报 |
| 跨模块重构 | 多文件/接口/依赖 | lead + 3–4 worker 按模块 + 1–2 expert；可加 2 路多模型候选；蜂群仅枚举调用点 | 4 | 45–65% | 同 agent 55–80%；跨 agent 30–50% | 三级 + 集成测试 + 接口冻结 | 先冻结接口；依赖失败标 blocked；每波检查点；冲突由主控裁决；必要时回滚 |
| 长程多日任务 | 多里程碑、跨天、需恢复 | lead + 3–6 worker + 2 expert + memory/experience/knowledge；蜂群只读盘点 | 6 | 80–100% | 35–65%（压缩/重启会掉） | 三级 + 里程碑检查点 + 台账 | 每里程碑落检查点；失败只标该段；从台账恢复；闲置回收；审批超时不重试 |
| 蜂群枚举 | “找出所有/盘点/调研”只读 | lead + 8–16 swarm_shard + 1 expert；无写 worker | 8–16 | 20–35% | 跨 agent 首轮 50–75%；无连续回合 | 自检 + 主控；专家抽查 | 分片失败隔离；>30% 失败则重切片；去重；禁止写；缺口如实上报 |
| 团队评审 | 方案/架构/安全评审 | lead + 2–3 expert + 1 worker 应用修复；无蜂群 | 3 | 25–40% | 跨 agent 40–65%（角色备忘越长越低） | 双评审 + 主控 | 意见冲突 → 主控按标准裁决；只有单模型时标 role-only；未裁决前不得写 |

### 11.2 场景到编队的判定优先级

1. 有写意图且影响 >1 文件 → `cross_module`；有删除/迁移/发布 → 升 `long_run` + 高风险闸门。
2. 只读且要求“全量/所有/盘点” → `swarm_enum`；否则 `simple` 或单 worker 调研。
3. 评审/方案/安全词 → `team_review`；除非同时有明确实现任务。
4. 跨天/多里程碑/需要恢复 → `long_run`。
5. 拿不准 → `cross_module`，不用最低档；但同时限制预算与宽度，避免过度编队。

---

## 12. 落地拆解（供后续会话直接照做）

> 本节只给任务、领地、依赖与验收；不写实现。所有源码改动留给后续实现会话，且必须遵守仓库 `AGENTS.md` 的验证铁律。

### 12.1 里程碑总表

| 里程碑 | 目标 | 新增/主要文件领地（建议） | 依赖 | 验收标准 | 门禁 |
|---|---|---|---|---|---|
| **M1 编排内核** | 开关 → `FormationSpec` → 主控派单 → 领地/契约/状态机 | `core/src/formation/{mod,spec,compiler,territory,protocol,dispatch}.rs`（新）；`core/src/agent/subagent.rs`（工具策略）；`core/src/agent/team.rs`（lead-mediated）；`core/src/gateway/orchestrate.rs`（兼容适配） | 无（复用现有 `SubAgentManager` / `Team::run` / `orchestration::dag`） | 9 类开关任意组合可编译；lead 必在；非法组合有错误码；领地冲突拒绝；不调用 `run_p2p`；状态机可单测 | `bash scripts/verify.sh --core` |
| **M2 预算与缓存** | 预算账本、上下文切片、前缀模板、per-agent 归因 | `core/src/formation/{budget,context_slice,prefix_template}.rs`（新）；`core/src/agent/prefix_scope.rs`；`core/src/cache/mod.rs`；`core/src/usage/attribution.rs` | M1 的 `FormationSpec` 类型 | 权重归一化；预留/回收/超支暂停；切片上限生效；前缀哈希 10 次稳定；动态字段不进前缀；per-agent token/cache 可查 | `--core` + 定向缓存测试 |
| **M3 可视化** | 编队图、DAG、token/缓存面板、证据链、时间线回放 | `webui/src/views/FormationView.vue`（新）或并入 `ChatView.vue`；`webui/src/components/chat/formation/**`（新）；`webui/src/composables/formation/**`（新）；`webui/src/router/**` | M1 事件 + M2 指标 | 100 节点可渲染；五态 + 三扩展态；DAG 阻塞原因；证据链可展开；回放可跳转；缺数据显示 gaps | `--webui` |
| **M4 质量闸门** | 契约校验、三级闸门、证据规格、检查点、审批单飞 | `core/src/formation/quality.rs`（新）；`core/src/governance/completion_gate.rs`；`core/src/harness/checkpoint.rs`；`core/src/gateway/approvals.rs` | M1 契约类型 | 缺契约拒绝；G1/G2/G3 可判；证据四值结论；检查点清单；审批超时不重试；循环检测 | `--core` |
| **M5 界面** | 编队开关、实时预估、输出分层、摘要卡 | `webui/src/components/chat/ChatComposer.vue`；`webui/src/views/ChatView.vue`；`webui/src/components/chat/formation/**`；6 个 locale | M3 + M4 的 UI 契约 | 开关实时预估；非法组合发送前提示；结论/证据/日志三层；子体折叠/跳转；无重复选择器；移动端可用；6 locale 完整 | `--webui` + `--all` |

### 12.2 依赖顺序

```
M1 ──┬── M2（预算/缓存）
     ├── M4（质量闸门）
     └── M3（可视化，可先用 mock 数据） // fake-data-ok: 阶段性开发计划，交付前必须接真实指标
             └── M5（界面整合，依赖 M3 + M4）
```

- M1 必须先完成，因为 `FormationSpec`、节点状态、契约类型是其余里程碑的共同类型。
- M2 与 M4 可在 M1 类型冻结后并行；两者互不改同一文件。
- M3 可在 M2/M4 完成前用 mock 数据开发，最后接真实指标。<!-- // fake-data-ok: 阶段性开发计划，交付前必须接真实指标 -->
- M5 最后做，避免界面先行导致契约反复。

### 12.3 各里程碑的可执行任务清单

#### M1 编排内核

| # | 任务 | 产出 | 验收 |
|---|---|---|---|
| M1-1 | 定义 `FormationSpec` / `Node` / `Edge` / `Territory` / `Contract` 类型 | 纯数据 + 序列化测试 | 9 类开关组合往返不丢字段 |
| M1-2 | 实现编译器（§2.4 规则） | `compile(switches, task, mode) → spec` | 非法组合错误码；lead 必在；上限生效 |
| M1-3 | 领地注册与租约 | `grant/revoke/check` | 重叠写拒绝；路径逃逸拒绝；读共享 |
| M1-4 | 主控派单适配器 | 基于 `SubAgentManager::spawn_with_spec` / `Team::run` | 不调用 `run_p2p`；子体无对等通信 |
| M1-5 | 工具策略执行层 | per-node 允许/拒绝 | 跨领地写 `TERRITORY_VIOLATION`；蜂群写拒绝 |
| M1-6 | 状态机与事件 | `formation.node.updated` | 五态 + 三扩展态转移合法 |
| M1-7 | 旧 `orchestrate.run` 兼容适配 | 五形态映射到 `FormationSpec` | 旧客户端不破 |

#### M2 预算与缓存

| # | 任务 | 产出 | 验收 |
|---|---|---|---|
| M2-1 | 预算账本 | `reserve/spend/reclaim/stop` | 权重归一化；120% 硬顶；闲置回收 |
| M2-2 | 上下文切片器 | `ContextPack` | 六类切片上限；总 ≤70% 窗口 |
| M2-3 | 前缀模板 | `PrefixTemplate` + hash | 稳定块顺序；动态块尾部；10 次哈希一致 |
| M2-4 | per-agent 归因 | `agent_id` 维度 | 席位级 token/cache；未知 `null` |
| M2-5 | 缓存测量 | 冷启动/稳态/跨 agent | 按请求汇总；不平均百分比；不混客户端缓存 |

#### M3 可视化

| # | 任务 | 产出 | 验收 |
|---|---|---|---|
| M3-1 | 编队图 | 节点/边/状态 | 五态 + 阻塞/停滞/取消 |
| M3-2 | DAG 视图 | 层/关键路径/阻塞原因 | 100 节点虚拟化 |
| M3-3 | 指标面板 | token/cache/cost/budget | 未知显示 null；gaps 可见 |
| M3-4 | 证据链 | 契约→证据→评审→裁决 | 可展开、可跳转文件 |
| M3-5 | 时间线回放 | `formation.replay` | 确定性摘要；跳检查点/审批 |

#### M4 质量闸门

| # | 任务 | 产出 | 验收 |
|---|---|---|---|
| M4-1 | 契约校验 | `CONTRACT_INCOMPLETE/DRIFT` | 缺字段拒绝；哈希绑定 |
| M4-2 | 三级闸门 | G1/G2/G3 | 独立评审不可自签；退回一轮 |
| M4-3 | 证据规格 | 六类证据校验 | 无 exit code 不算 command 证据 |
| M4-4 | 检查点集成 | 触发/回滚/清单 | 新建文件清单；回滚后有哈希证据 |
| M4-5 | 审批单飞 | 超时终态 | 不自动重试；新 id 才可重试 |
| M4-6 | 循环/无进展 | 编队级检测 | 阈值命中即停；不静默重试 |

#### M5 界面

| # | 任务 | 产出 | 验收 |
|---|---|---|---|
| M5-1 | 编队开关面板 | 九类开关 + 数量 | 分组、默认、禁用原因 |
| M5-2 | 实时预估 | 角色 + 成本区间 + 缓存 | 勾选即更新；不触发执行 |
| M5-3 | 输出分层 | 结论/证据/日志 | 默认前两层；日志懒加载 |
| M5-4 | 摘要卡 | 折叠/展开/跳转 | >8 节点折叠；>50 虚拟化 |
| M5-5 | 合并旧选择器 | 唯一入口 | `ChatComposer`/`LineDock` 不再双选 |
| M5-6 | i18n/可访问性 | 6 locale | 键完整；键盘可达 |

### 12.4 文件领地与并行边界

- **M1 与 M2** 不共享文件；M1 的 `formation/spec.rs` 是 M2 的输入，先冻结。
- **M1 与 M4** 共享 `formation` 模块目录但不共享文件；M4 只依赖契约类型。
- **M2 与 M4** 不共享文件；可并行。
- **M3 与 M5** 共享 `webui/src/components/chat/formation/**`，必须串行：M3 先定组件契约，M5 再接线。
- 任何实现会话都不得同时改 `core/src/agent/team.rs` 与 `core/src/agent/subagent.rs` 以外的执行路径；避免并发写者冲突。

### 12.5 完成前验证

实现会话在每个里程碑完成时执行：

```bash
bash scripts/verify.sh --core     # M1/M2/M4
bash scripts/verify.sh --webui    # M3/M5
bash scripts/verify.sh --all      # 全量集成
```

要求：每条 `[PASS]`、最终 exit 0；`[SKIP]` 不算通过；文档/产物用 `bash scripts/assert-deliverables.sh <path>` 校验存在且非空。完成声明必须附本次运行证据，不得用“之前跑过”替代。

---

## 13. 未决产品决策与风险

### 13.1 需要用户拍板的决策

| # | 决策 | 选项 | 本规格建议 |
|---|---|---|---|
| D1 | 用户开关是“事实源”还是“建议” | 强制 / 建议 / 自动 | 事实源；自动分析只做推荐 |
| D2 | 主控是否允许写文档 | 完全禁写 / 仅文档 / 允许小修 | 仅 run 目录报告；产品文档也必须派单 |
| D3 | 蜂群宽度上限 | 16 / 32 / 不设 | 16（与产线 `MAX_WIDTH` 一致） |
| D4 | 独立评审在只有一个模型时是否强制 | 强制异模型 / 允许异角色 / 允许跳过 | 允许“异角色 + 全新上下文”，标 `role-only`；高风险仍需第二评审 |
| D5 | 长程任务预算上限 | 固定 / 按里程碑 / 用户可调 | 按里程碑 + 团队总预算硬顶 |
| D6 | 缓存目标是否对外宣传 | 不宣传 / 给区间 / 给 90% | 只给区间与测量口径，不宣传 90% |
| D7 | 多模型候选是否直接写 | 允许 / 只出 diff | 只出 diff，主控裁决后由 worker 应用 |

### 13.2 风险登记

| 风险 | 影响 | 缓解 |
|---|---|---|
| 工具域只靠提示词 | 跨领地/越权写 | M1 工具调用拦截器；未接入前不得宣称“硬隔离” |
| `run_p2p` 直连残留 | 违反配合协议 | 编队路径禁用；M1 加守卫测试 |
| 子体嵌套深度 1 | 无法表达层级组织 | 规格明确“一层”；深层需求用多阶段产线，不假装支持 |
| 全局并发闸门争抢 | 多编队互相拖慢 | 每队宽度只做上限；M2 加队列/配额；界面显示等待 |
| provider 缓存不可控 | 命中目标落空 | 只测量、不承诺；按模板/模型分组报告 |
| 检查点不能删新文件 | 回滚不彻底 | run `created_files` 清单 + 显式清理确认 |
| 审批超时重试 | 高危操作重复 | M4 单飞 + 终态；拒绝后不重试 |
| 成本价目表缺失 | 成本显示失真 | `cost_usd=null`；只给 CU/token 区间 |
| 席位级缓存无归因 | 面板造假风险 | M2 前只显示全局；gaps 明示 |
| 旧 UI 双选择器 | 用户困惑/漂移 | M5 合并为唯一编队开关；旧形态变预设 |

---

## 14. 附录

### 14.1 错误码

| 错误码 | 含义 | 处理 |
|---|---|---|
| `FORMATION_INVALID` | 开关组合非法 | 返回原因与替代组合 |
| `FORMATION_SWARM_WRITE_FORBIDDEN` | 蜂群用于写任务 | 降级只读或拒绝 |
| `FORMATION_TERRITORY_CONFLICT` | 写领地重叠/无法切分 | 主控重新切分 |
| `TERRITORY_VIOLATION` | 跨领地写 | 工具执行前拒绝；审计 |
| `CONTRACT_INCOMPLETE` | 契约缺字段 | 子体不得开始 |
| `CONTRACT_DRIFT` | 结果与契约不符 | 作废结果，重派 |
| `PLAN_DRIFT` | 执行偏离确认计划 | 停止；重新预演确认 |
| `APPROVAL_EXPIRED` | 审批超时 | fail-closed；新 id 才可重试 |
| `LOOP_DETECTED` | 循环/同参重复 | 停止该席位 |
| `NO_PROGRESS` | 无进展 | 重派/缩范围/停止 |
| `BUDGET_EXHAUSTED` | 预算耗尽 | 停止；输出部分与缺口 |
| `BUDGET_OVERRUN` | 单任务超 120% | 暂停，申请追加 |
| `REVIEW_INDEPENDENCE_WEAK` | 仅异角色评审 | 标注；高风险加人工/第二评审 |
| `CACHE_UNMEASURABLE` | provider 未上报 | 显示不可测，不写 0 |

### 14.2 术语表

| 术语 | 说明 |
|---|---|
| Lead | 主控；唯一规划/裁决/验收者 |
| Worker | 有写领地的执行者 |
| Expert | 只读评审/深挖者 |
| Swarm shard | 只读枚举分片 |
| Multi-model probe | 多模型候选生产者，不直接写 |
| Contract | 验收契约；接单必填 |
| Evidence | 可复核证据；验收只认它 |
| Territory | 文件读写领地 |
| CU | 成本估算单位 |
| PrefixTemplate | 稳定前缀模板 |
| Cold start | 首次请求，缓存 0% |
| Steady state | 同 agent/同模板后续请求 |

### 14.3 本文档的验收

- 文件存在且非空：`bash scripts/assert-deliverables.sh docs/planning/2026-11-02-tactical-orchestration-spec.md`。
- 未修改任何源码、未 commit/stash/切分支。
- 所有引用的现有路径均已核实；未核实的能力以“当前做不到”显式列出。
