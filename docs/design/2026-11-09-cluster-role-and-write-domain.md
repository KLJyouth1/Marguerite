# 集群角色化与写域互斥 —— 设计与现状盘点

> 日期：2026-11-09 ｜ 状态：设计稿（**不改 `core/` 代码**，出包冻结期）
> 范围：`core/src/mode/`、`core/src/team/`、`core/src/orchestration/`、`core/src/agent/`、`core/src/harness/`、`core/src/governance/`、`impact/`（独立 crate）
> 口径：本文所有「行号」均为本次实测快照；定级只用四档：**已有可用 / 半程 / 空壳 / 未建**。

---

## 0. 结论摘要

1. 1024 格实验能成立，不是因为「agent 多」，而是因为**先有划分、再有并发**。本仓当前的顺序恰好相反：先按「视角/枚举项」拉人，跑完再由 lead 用文本综合。证据见 §6。
2. 并发上限不是一个拍出来的数，而是三个量的下界：

   ```
   W = min(U, V, B)
   U = 本波次可切出的互斥所有权单元数
   V = 验收通道的并行度（能同时判定多少份产物合格）
   B = 写域/执行带宽（当前 = 子代理并发闸门）
   ```

   本仓实测：`B = 5`（`agent/budget_policy.rs:88`），`U` 没有真实按文件/符号切（`orchestration/mod.rs:4387`），`V ≈ 1`（验收器未接线，见 §7）。**当前瓶颈是 V，不是 B**。继续加 agent 只会把队列排长。
3. 写域互斥在本仓有**内核、没接线**：`team/dag.rs:817-831` 有 territory 锁，但 territory 是**从任务文本里正则扫出来的路径字符串**（`team/bridge.rs:462-474`），且生产路径 `Team::run`（`agent/team.rs:295`）根本不消费它。
4. 独立评审在本仓是**空壳**：`governance/verifier.rs` 有完整的 `VerifySpec{acceptance_criteria, verify_command}` 与裁决解析，但 `verify_completion_if_enabled`（`:237`）**全仓无调用方**；`harness/quality_gate.rs` 的 `evaluate_with_calibration` 也**只在测试里被调用**。
5. 影响域引擎存在，但它是**独立工作区**（`impact/Cargo.toml:7` 自带 `[workspace]`），`core/` 没有依赖它。可复用，但需要一次显式接线，不是「已经有了」。
6. 审美类任务的 DoD 不可完全机器判定，**这类任务堆并发没有意义**，只能 rubric + 候选筛选。这条是结论，不是附注（§8.1）。

---

## 1. 六条假设的逐条验证

把来料里的机制当假设，逐条对代码取证。**注意：判定是「本仓是否已具备」，不是「业界是否成立」。**

| # | 假设 | 本仓证据 | 判定 | 缺什么 |
|---|---|---|---|---|
| 1 | 任务先切成空间互斥的所有权单元，每格恰好一个写者 | `team/dag.rs:817-831` 有 `locked_territories` 互斥；`team/formation.rs:498` worker 带 `territory: Some("slice-N")`；但 `Team::run`（`agent/team.rs:295-298`）不用；territory 由文本推导（`team/bridge.rs:474`） | **半程**（内核有、生产断） | 真实路径/符号集；把锁接到 `Team::run_p2p` 所在波次调度 |
| 2 | 角色是三种不同上下文（规划一次 / 执行只装一格 / 评审只看产物+rubric） | `team/formation.rs:444-480` 定义了 `lead(30%) / reviewer(15%) / worker(40% 均分)`，reviewer `read_only: true`、`TaskKind::Review`；但 `TeamKernel` 默认关闭（`team/mod.rs:127-132`） | **已有可用（内核）/ 生产未启用** | 打开开关 + 生产链改用 `FormationPlan` |
| 3 | 通信量 O(n)：执行者只读写自己那一格，彼此不说话 | `Team` 有角色键信箱与 `"*"` 广播（`agent/team.rs:385-387` 的 `run_p2p`）；蜂群路径全部 `deps: Vec::new()`（`orchestration/mod.rs:4407`），成员之间确实不协商，但**也没有所有权**——是「不沟通也不互斥」，不是「靠划分消灭冲突」 | **半程** | 先有互斥所有权（假设 1），才谈得上 O(n) |
| 4 | 完成定义机器可判定 | `orchestration/dag.rs:23` 的 `TaskNode` 只有 `id/role/goal/deps/intent/complexity`，**没有 acceptance/DoD 字段**；`governance/verifier.rs` 有验收能力但未接线 | **未建** | `TaskNode` 加 DoD；验收器接线 |
| 5 | 返工粒度 = 最小单元，所以返工便宜 | 子任务粒度 = 枚举项（`orchestration/mod.rs:4390`「每片至多 5 项」）或「实现/测试/文档」三个视角（`:4412-4416`），**不落文件/符号** | **未建** | 粒度改为文件或符号区间 |
| 6 | 任务同质化 → prompt 前缀一致 → 缓存命中高，边际成本低 | `context/optimize.rs:36` 有 `reorder_stable_prefix`；`:71` `stable_prefix_text` 只取 leading System run；`agent/sparse_activation.rs:520-534` 会话内 `frozen` 保证技能目录顺序不换 | **半程（有稳定性，无同质化）** | 切片共享同一 system + 同一 rubric 文本；打标以便核算命中率 |

> 一句话：只有第 2 条本仓基本具备；第 1、3、6 是半程；第 4、5 是空的。**1024 格能跑，是因为 4/5 被「外部人工」承担了；在本仓，这两件事没人承担。**

---

## 2. 并发上限的计算方式

### 2.1 三个量在本仓对应什么

| 量 | 含义 | 本仓落点 | 当前取值 | 怎么估 |
|---|---|---|---|---|
| `U` 可切出的互斥单元数 | 本波次里「写域两两不相交」的就绪节点数 | `team/dag.rs:361-376` 的 `WidthInput.ready`、`:817-831` 的 territory 锁；`orchestration/dag.rs:368` `topo_layers` | 理论上 = 枚举项分片数；实际没有符号级切分，估出来是**假的** | `U = |{n ∈ ready : claim(n) ∩ ⋃_{running} claim = ∅}|`，claim 为文件集合或符号集合（§3） |
| `V` 验收吞吐 | 单位时间能判定多少份产物合格 | 无并发验收池；`governance/verifier.rs:93` 一次 `verify` 是一次 LLM 往返；`harness/quality_gate.rs:160` 未接线 | **≈ 1** | 确定性命令按 CPU 核数并行；模型评审按「每份产物 1 次调用」估 |
| `B` 写域/执行带宽 | 同时能跑多少执行者 | `agent/subagent.rs:497-522` 的 `ensure_concurrency`；`agent/budget_policy.rs:88` `DEFAULT_SUBAGENT_MAX_CONCURRENT = 5` | **5**（env 可覆盖） | 受 API 限流 / 本机 CPU / 沙箱槽位三者最小值约束 |

### 2.2 判别瓶颈的方法

不是看谁最小，而是看**排队积压在哪**：

- 若 `U < B` → 切分不足，加 agent 无用（互斥单元只有这么多）。
- 若 `V < B` → **验收跟不上**。表现为：产物已完成但没人判、`verify` 队列变长、返工在末尾集中爆发。**本仓当前就是这一档。**
- 若 `B < U` 且 `B < V` → 执行带宽不足，加并发闸门才有意义。

### 2.3 提升顺序（重要）

```
先提 V（验收池 / 确定性判定并行）
→ 再提 U（真实符号级切分）
→ 最后提 B（并发闸门）
```

理由：在 `V≈1` 时提 `B` 只会让「未验收产物」堆积，`run_bloom_auto` 的修复轮次（`orchestration/mod.rs:2300-2330`）会把积压变成重复烧钱。

---

## 3. 写域声明与冲突检测

### 3.1 数据结构（建议加到 `TaskNode`，本次不改）

```rust
/// 写域声明：由**规划者**产出，执行者不得自行扩大。
pub struct WriteClaim {
    pub task_id: String,
    /// 文件级声明（glob 需在派发前展开为具体路径集合）
    pub files: BTreeSet<PathBuf>,
    /// 符号级声明（file + name），用于同文件不同符号的合法并行
    pub symbols: BTreeSet<SymbolRef>,
    /// Exclusive = 独占；Shared = 只读引用（不产生写冲突）
    pub mode: ClaimMode,
    /// 声明基于的 git blob/工作区指纹，防止「声明后文件又变了」
    pub base_fingerprint: String,
    /// 租约，超时自动释放，避免死锁
    pub ttl_ms: u64,
}
```

配套的 `DoD`（见 §6）：

```rust
pub struct DoD {
    /// 机器可判定的检查项；空 = 不可判定，禁止并发度 > 1
    pub checks: Vec<Check>,      // Command{cmd, expect} | FileExists | SchemaValid | DiffScope
    /// 不可判定时的兜底：只允许串行 + rubric 评审
    pub review_only: Option<Rubric>,
}
```

### 3.2 冲突检测：复用 `impact` 还是补

**结论：复用 `impact` 的图，但必须补两层。**

已有能力（`impact/`，独立 crate）：

- `ImpactIndex::build(root)` / `build_with_cache`（`impact/src/graph.rs:76`, `:176`）：tree-sitter 建符号图，实测 **5,437 文件 / 85,863 符号 / 147,661 边**，构建 21.3 s（`impact/probe-results-full-latency.json:3-10`）。
- `ImpactIndex::query(file, name, depth)` → `ImpactReport`（`impact/src/graph.rs:281`）：反向闭包，回答「改这个符号会波及谁」。
- `ResidentIndex::serve`（`impact/src/server.rs:91`）：常驻 + 1 s 刷新（`probe-results-full-latency.json:55`）。实测延迟：热查询 p95 **0.019 ms**、冷查询（编辑后首次）p95 **611 ms**、干净检查点 p95 **209 ms**（`:32/:41/:52`）。

> 诚实校正：来料说的「P95 约 2.5 ms」与仓内实测不符。2.5 ms 量级既不是热查询（0.02 ms）也不是冷查询（611 ms）。**设计时应按「热 0.02 ms / 冷 0.6 s」两档做预算**，不要按 2.5 ms 排产。

需要补的两层：

1. **接线**：`core/Cargo.toml` 目前不依赖 `marguerite-impact`（全仓 `impact` 在 `core/src` 只匹配到 `cache_impact` 字段）。要么加 path 依赖，要么经网关 RPC 以侧车方式调用。**建议侧车 RPC**：`impact` 自带 workspace、独立演进，且冷查询 0.6 s 不该阻塞执行回合。
2. **符号级 claim 的归并规则**：`impact` 给的是「符号 → 受影响文件」，写域声明给的是「文件/符号 → 符号」。需要一张 `claim → 展开后的 (file, symbol) 集合` 的规范化表，否则两边永远不相交（一个按文件比、一个按符号比）。

### 3.3 冲突判定与三种策略

设 `A`、`B` 为两个待派发子任务的展开后写域：

| 条件 | 策略 | 判定依据 | 实现落点 |
|---|---|---|---|
| `A.files ∩ B.files = ∅` 且 `A.symbols ∩ B.symbols = ∅` | **直接并行** | 集合不相交 | `WidthInput.ready` 里计入 |
| 相交，但两边都是 `Shared`（只读） | **直接并行** | 无写者 | 同上 |
| 文件相交、符号不相交，且各自 DoD 能独立跑 | **串行**（加依赖边） | 同文件不同符号；测试命令可分开 | `Team::member_dep`（`agent/team.rs:249`） |
| 符号相交 | **串行** | 同一符号两个写者必然互相覆盖 | 同上 |
| 文件重叠率 > 50%，或共享同一符号 | **合并成一个子任务** | 分开做只是「假并行」，通信/合并成本高于收益 | 规划阶段合并，调度器不感知 |
| 相交且任一方 `Exclusive` 且无法确定符号 | **不派**（defer 到下一波） | 保守优先，宁可慢一轮 | 复用 `locked_territories`（`team/dag.rs:817-831`）的语义 |

阈值说明：50% 不是拍脑袋，是「合并后单任务仍在单执行者上下文预算内」的经验线；应作为可配置项并在首次落地时用真实任务集回归，而不是写死。

### 3.4 territory 从「字符串」升级为「集合」

现状 `team/bridge.rs:474` 的 `derive_territory` 是从文本里扫路径，扫不到就 `None`（等于无声明、等于谁都可能写任何地方）。升级：

1. 规划者在产出子任务时**必须**填 `WriteClaim`；填空 → 拒绝派发（fail-closed），而不是当作「无冲突」。
2. `derive_territory` 保留为**兜底推断**，仅用于「声明缺失时的告警」，不用于放行。
3. 派发前对 `WriteClaim.base_fingerprint` 做一次校验，不一致 → 重新规划该子任务（复用 `impact` 的 `graph_fingerprint`，`impact/src/graph.rs:209`）。

---

## 4. 独立评审角色

### 4.1 它拿什么

| 输入 | 为什么 | 现状 |
|---|---|---|
| 原始需求原文 | 防止「执行者摘要失真」后评审被摘要带跑 | 蜂群只把 `text` 传下去（`orchestration/mod.rs:2290`），可用 |
| 产物（diff / 文件 / 截图） | 只看证据，不看自述 | `TeamOutcome.member_results`（`agent/team.rs:295`）已有；diff 需补 |
| DoD / rubric | 判定标准必须**先于**产物存在 | 未建（§6） |
| 机器证据（test/lint/build 输出） | 让评审不必重跑就能判 | `VerifyRun{stdout,stderr}`（`governance/verifier.rs:20-28`）已有结构 |
| **不给**执行者的中间推理 | 避免同盲区 | 需在 spec 里显式禁止 |

### 4.2 它能做什么

- `Pass`：DoD 全过 → 标记完成。
- `Reject{code, evidence}`：打回，附**具体**失败项（哪个 check、哪行输出）。
- `Reroute{reason}`：要求换执行者（同一子任务、换一个 worker 上下文），仅在「同一执行者已打回 1 次」后允许。

### 4.3 打回上限与升级路径

```
第 1 次打回：原执行者带 critique 重做（最小返工）
第 2 次打回：Reroute 换执行者
第 3 次：降级为串行单人（并发度 1）+ 缩小写域
仍失败：升级到人，附全部证据
```

- 全局评审预算 ≤ 15%（对齐 `team/formation.rs:478` 给 reviewer 的份额），超预算直接升级，不允许「再试一次」。
- 打回也计入止损：`StopLossDetector`（`team/stop.rs:79-108`，默认 repeat 3 / idle 3）已在 `team/executor.rs:433` 接线；评审打回应作为一类「无进展轮次」喂给它，避免「评审-返工」空转。
- **硬约束**：同一子任务的打回次数写入任务台账，跨会话累计；否则重启会话就能绕过上限。

### 4.4 为什么不能让执行者自查

三条，按可验证性排序：

1. **同上下文 = 同盲区**。执行者已经「认定自己对」，再问一遍只会得到同一套假设的复述。独立评审的价值在于**不同的上下文**，不在于「更聪明的模型」。
2. **成本结构不同**。`harness/quality_gate.rs:146-148` 已经写明：独立模型评审是另一次完整推理，**并不比被跳过的执行便宜**；所以它只能用在「确定性规则判不了」的少数样本上，不能当作常规验收。执行者自查更便宜，但便宜在「没有独立信息」。
3. **利益冲突**。执行者的目标是「交付」，评审的目标是「拒绝不合格」。合一之后，拒绝阈值会被交付压力拉低，且无法审计（没有独立记录）。

---

## 5. 分级评审

| 级 | 判据形态 | 单次成本量级 | 适用边界 | 本仓落点 |
|---|---|---|---|---|
| L1 规则检查（可判定） | 命令退出码 / schema / diff 范围 / 文件存在 | 毫秒~秒（本地 CPU） | **所有**代码任务；必须先行 | `VerifySpec.verify_command`（`governance/verifier.rs:57`）；`VerifyRun`（`:20-28`） |
| L2 小模型评审（半判定） | rubric 逐项打分 | 秒级 + 一次 LLM 调用（token 成本 = 一次完整推理） | L1 判不了的语义项：命名、结构、注释、边界说明 | `Verifier::verify`（`governance/verifier.rs:93`）；`VerifierKind::IndependentModel`（`harness/quality_gate.rs:39`） |
| L3 人（审美/取舍） | 主观偏好、产品判断 | 分钟级 | L1/L2 都判不了，且**不可批量** | 无（只有升级路径） |

关键约束（已在代码注释里写明，设计必须遵守）：

- `VerifierKind::DeterministicRule` 档位下**不得自动 bypass**（`harness/quality_gate.rs:36-37`, `:246`）。断网降级时只做「案例推荐」，不冒充验收。
- 独立评审的 ρ（再投资系数）与成本**未实测标定前，自动复用一律关闭**（`harness/quality_gate.rs:142-157`）。这条对「评审自动化」同样适用：没有标定前，L2 只能抽样，不能全量。

---

## 6. 「先有 DoD 再有并行」——顺序问题在哪

### 6.1 代码证据

**证据 A：蜂群先拉人、后无标准**

`core/src/orchestration/mod.rs:2248-2296`：

```rust
let shard_specs = cluster_specs(text);          // 2252：按枚举项/视角切片
for s in shard_specs.into_iter().take(shard_cap) {
    team = team.member(&s.role, ..., &s.task, ...);   // 2254-2262：直接建成员
}
...
let outcome = team.run(&self.subagents, text).await;  // 2290：一次性全播
```

`team.run`（`agent/team.rs:295-298`）是**单波**：`ensure_concurrency(members.len())` 后全员同时跑。全程没有「这份产物怎样才算合格」的字段，也没有验收调用。

**证据 B：DAG 分解不含验收**

`core/src/orchestration/mod.rs:2900`：

```rust
let nodes = dag::decompose(text, kind);   // 只有 goal/role/deps
```

`TaskNode` 定义在 `core/src/orchestration/dag.rs:23`，字段里没有 acceptance/DoD。

**证据 C：验收发生在事后，而且是可选项**

`governance/verifier.rs:237` 的 `verify_completion_if_enabled` 是**事后**接口，且全仓无调用方；`harness/quality_gate.rs:160` 的 `evaluate_with_calibration` 只在测试里被调用（`:500/:515/:523`）。

### 6.2 改成 DoD 先行要动哪里（本次不改，仅列点）

1. `core/src/orchestration/dag.rs:23`：`TaskNode` 增加 `dod: DoD` 与 `write_claim: WriteClaim`。
2. `core/src/orchestration/dag.rs:85` `decompose`：返回前为每个节点生成 DoD；生成后立即做**可判定性检查**。
3. `core/src/orchestration/mod.rs:2900` 之后：`let nodes = dag::decompose(...)` 与 `dag_team(&nodes)` 之间插入 gate：
   - 任一节点 `dod.checks.is_empty() && dod.review_only.is_none()` → 该节点不允许并行（宽度降为 1）。
   - 任一节点 `write_claim` 缺失 → 拒绝派发（fail-closed）。
4. `core/src/orchestration/mod.rs:2290`（蜂群路径）：`team.run(...)` 之前插入同一 gate；`cluster_specs`（`:4387`）的「每片至多 5 项」应改为「按写域切分，每片一个互斥单元」。
5. `core/src/team/executor.rs`：把 reviewer 的裁决从「文本综合」改为「读 `Verdict` 结构」（`governance/verifier.rs:63-72` 已有 `Verdict`）。

### 6.3 拒绝条件（必须写死）

- DoD 为空 → 不允许并发度 > 1（编译期/派发期直接拒绝，不是告警）。
- DoD 含「人工确认」且任务属于批量类 → 不允许并行（人不是并行资源）。
- 写域声明缺失 → 不派发。
- 写域声明基于过期指纹 → 重新规划，不派发。

---

## 7. 现状定级总表

| 能力 | 代码位置 | 定级 | 一句话 |
|---|---|---|---|
| 角色模型（lead/reviewer/worker + 预算份额） | `core/src/team/formation.rs:411-510` | **已有可用（内核）** | 三角色、read-only reviewer、15% 预算都在 |
| 内核开关 | `core/src/team/mod.rs:127-132` | **半程** | 默认关闭，未启用时 `Disabled` |
| 生产蜂群切片 | `core/src/orchestration/mod.rs:2248-2296` | **已有可用（但不是所有权切分）** | 按枚举项/视角切片，非文件/符号 |
| 生产 DAG | `core/src/orchestration/mod.rs:2895-2910` + `orchestration/dag.rs:85` | **半程** | 有依赖拓扑，无 DoD、无写域 |
| 依赖感知执行 | `core/src/agent/team.rs:385-387` | **已有可用** | `run_p2p` 按波次唤醒 |
| 单波执行（蜂群） | `core/src/agent/team.rs:295-298` | **已有可用** | 全员同时跑，靠闸门排队 |
| 并发闸门 | `core/src/agent/subagent.rs:497-522`、`budget_policy.rs:88` | **已有可用** | 默认 5，env 可覆盖 |
| 自适应宽度 | `core/src/team/dag.rs:361-415` | **半程** | 只看 ready/预算，不看验收吞吐 |
| 写域互斥锁 | `core/src/team/dag.rs:817-831` | **已有可用（未被生产路径消费）** | `locked_territories` |
| 写域声明 | `core/src/team/bridge.rs:337/462-474` | **半程** | 从文本扫路径，扫不到即「无声明」 |
| 独立评审角色 | `core/src/team/formation.rs:462-480` | **已有可用（内核）** | read-only + `TaskKind::Review` |
| 评审裁决结构 | `core/src/governance/verifier.rs:38-99` | **空壳（无调用方）** | `VerifySpec` + `Verdict` 齐备但未接线 |
| 质量守恒闸门 | `core/src/harness/quality_gate.rs:160-280` | **空壳（仅测试调用）** | 逻辑完整，无生产调用 |
| 止损检测 | `core/src/team/stop.rs:79-108` | **已有可用** | repeat/idle 各 3 |
| 影响域引擎 | `impact/src/graph.rs:49/281`、`server.rs:91` | **已有可用（独立件）** | 5,437 文件 / 85,863 符号 / 147,661 边 |
| impact ↔ core 接线 | 无（`core/src` 无引用） | **未建** | 需 path 依赖或侧车 RPC |

---

## 8. 诚实边界

### 8.1 审美类任务不适用本设计的并行结论

短剧画面、视觉风格、叙事节奏这类任务，**DoD 不可完全机器判定**。因此：

- `U` 无法定义（「这一格画得对不对」不是二值）。
- `V` 无法并行（人只有一双眼睛）。
- 堆并发的唯一作用是**扩大候选集**，不是提高吞吐。

这类任务应走：**rubric + N 个候选（N = 人能审得过来的量，通常 3–5） + 人工终选**。不要套用「1024 格」的结论——那里成立的前提是「颜色对不对是二值判断」，这一点在审美任务里不成立。

### 8.2 未实测的部分

- 写域重叠率 50% 的合并阈值：**未用真实任务集回归**，是设计假设。
- `V` 的具体吞吐：没有验收池实现，无法测。当前 `≈1` 是「无并发通道」的保守估计。
- `impact` 冷查询 0.6 s 对派发延迟的影响：未做端到端测量。
- 来料「P95 2.5 ms」与仓内实测（热 0.02 ms / 冷 0.6 s）不一致，本文按实测值设计。

---

## 9. 落地顺序（不改 `core/` 的先行项）

冻结期能做的、且不碰 `core/` 的：

1. 把本文的 `WriteClaim` / `DoD` / `CapabilityCard` 契约写成 JSON Schema，放 `docs/design/`，供解冻后直接实现。
2. 用现有 `impact` crate 离线跑一次「真实 PR 的写域重叠率分布」，把 50% 阈值换成实测值。
3. 给 `verify_completion_if_enabled` 补一个只读 RPC 壳（网关侧，不动 `core/`），先让验收可被观测，再谈接线。
4. 用 `team/formation.rs` 的现有内核跑一次离线回放（它默认关闭，但可以单测调用），验证 reviewer 的 15% 预算是否够。

解冻后的第一批改动（按 §6.2 的顺序）：`TaskNode` 字段 → decompose 生成 DoD → 派发 gate → 验收池 → 再提 `B`。
