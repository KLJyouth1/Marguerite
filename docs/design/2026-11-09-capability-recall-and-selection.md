# 任务识别与能力召回 —— 设计与现状盘点

> 日期：2026-11-09 ｜ 状态：设计稿（**不改 `core/` 代码**，出包冻结期）
> 范围：`core/src/model/`、`core/src/agent/`、`core/src/skills/`、`core/src/mcp/`、`core/src/plugins/`、`core/src/guard/`、`core/src/cache/`、`core/src/context/`、`core/src/harness/`
> 定级口径：**已有可用 / 半程 / 空壳 / 未建**。

---

## 0. 结论摘要

1. 「选择能力没有依据」这个判断**部分成立**：
   - 召回**有**依据（关键词 + 任务类 + UCB 成功率 + 会话冻结），在 `agent/sparse_activation.rs:472-575`；
   - 约束**弱**（权限只按工具名分档，副作用/成本/失败模式都不进候选）；
   - **模型没有选择权**：router 算完 Top-K 直接给结果，模型只看到被选中的那批（`agent/tool_schema.rs:173-175`），因此也**没有理由可落库**。
2. `TaskKind` 确实只作用于思考档与预算：`model/thinking.rs:142-154` 定义五类，`gateway/chat.rs:827-838` 只用它升思考档，**不参与技能/工具/插件/MCP 选择**。
3. 能力矩阵（`model/capability_matrix.rs`）本身是模型能力声明，**且明确未接生产路由**（`:38-40` 原文：「模块尚未接生产路由」）。不要把它当成已有的选择依据。
4. 缓存账本里已经有「三种命中不得相加」的硬约束（`harness/decision_guard.rs:211-218`），但**没有把 `cache_identity` 与真实请求字节做一致性校验**（全仓仅 `model/pairing.rs` 7 处引用，见 §5.2）。
5. 自动写插件：**只有第 2 步（静态检查）存在**（`plugins/manifest.rs` 的 `validate()`，`:815-869`），其余四步未建；且插件体系当前是「声明式清单、无 entry、不能动态加载」（`plugins/adaptation.rs:1-13`）。

---

## 1. 现状盘点：选择能力的依据在哪

### 1.1 链路

```
用户输入
  └─ TaskKind::classify(prompt)            model/thinking.rs:159
       └─ 只决定：思考档 / 输出预算        gateway/chat.rs:827-838
  └─ ToolDisclosure（关键词打分）          agent/tool_schema.rs（工具面裁剪）
       └─ CapabilityRouter::route_mixed    agent/sparse_activation.rs:472
            ├─ 候选 = 工具 + 技能
            ├─ 打分 = 关键词/任务类 + UCB(历史成功率)
            ├─ 预算 = Top-K（tools/skills 各自 ≤ 64）
            └─ 会话内冻结（frozen）        :520-534
       └─ 模型只看到"被选中的那批"         agent/tool_schema.rs:173-175
```

### 1.2 定级表

| 能力 | 代码位置 | 定级 | 说明 |
|---|---|---|---|
| 任务分类 | `core/src/model/thinking.rs:142-159` | **已有可用** | 五类，纯关键词，保守归 Chat |
| 任务类 → 思考档/预算 | `core/src/gateway/chat.rs:827-838` | **已有可用** | 仅此一处消费 |
| 任务类 → 能力选择 | 无 | **未建** | 没有「Code 任务优先哪些工具」的映射 |
| 关键词召回 | `core/src/agent/tool_schema.rs`（`ToolDisclosure`） | **已有可用** | 粗粒度，用于工具面裁剪 |
| 候选打分 + UCB | `core/src/agent/sparse_activation.rs:796` `compute_decision` | **半程** | 有历史成功率，无成本/副作用/权限项 |
| Top-K 预算 | `:472-490` | **已有可用** | tools/skills 上限 64 |
| 会话内顺序冻结 | `:520-534`、`:242` | **已有可用** | 多轮不换批次（前缀稳定性） |
| 选择理由落库 | 无（`DecisionSummary` 只有结果） | **未建** | `report` 只回放决策，不含「为什么」 |
| 模型在候选里选 | 无 | **未建** | 模型无权挑，router 直接给结果 |
| 成功率回写 | `:625-653` `record_tool_result` → `record_call`（`:994`） | **半程** | 只累计 calls/successes，无失败归因 |
| 副作用/权限元数据 | `core/src/guard/permission_matrix.rs:254` | **半程** | 按**工具名**分档，未知一律 `HighAutonomy`（fail-closed，`:282`） |
| 成本元数据 | 无 | **未建** | token/时延/金额都不进决策 |
| 失败模式元数据 | 无 | **未建** | 没有 error code 目录 |
| 模型能力矩阵 → 路由 | `core/src/model/capability_matrix.rs:38-40` | **空壳** | 注释明确「尚未接生产路由」 |
| 技能结构化描述 | `core/src/skills/registry.rs:50-78` | **半程** | 有 name/description/intent/tools/rating/uses；无 IO/副作用/成本 |
| MCP 工具描述 | `core/src/mcp/registry.rs:128-135` | **半程** | 只有 name/description/source/server + input_schema（`:121-123`） |
| 插件能力声明 | `core/src/plugins/manifest.rs:404` 起 | **半程** | 有 capabilities/permissions，但清单多无 entry |

> 结论：现链路是「**有召回、弱约束、无选择、无理由**」。要补的不是「再加一个 router」，而是**给候选加结构化元数据**，并**把最终选择权交还模型、同时强制留痕**。

---

## 2. 能力索引（CapabilityCard）

### 2.1 schema

一个能力（技能 / 工具 / 插件 / MCP 工具）一张卡片。字段设计原则：**只放能被机器校验或能被计量的东西**，不放营销文案。

```rust
pub struct CapabilityCard {
    // ---- 身份 ----
    pub id: String,              // 稳定 id：skill:<name> / tool:<name> / plugin:<name> / mcp:<server>/<tool>
    pub kind: CapabilityKind,    // Skill | Tool | Plugin | Mcp
    pub version: String,         // 来自 manifest / Cargo / server 版本
    pub source_hash: String,     // 实现产物的哈希，用于防漂移（§2.3）

    // ---- 语义 ----
    pub summary: String,         // 一句话「做什么」，≤ 120 字
    pub when_to_use: Vec<String>,// 触发场景短语，用于召回
    pub when_not_to_use: Vec<String>,

    // ---- 接口 ----
    pub inputs: JsonSchema,      // 技能/插件可为 None（自然语言输入）
    pub outputs: OutputSpec,     // {schema | text | file|artifact}

    // ---- 风险面 ----
    pub side_effect: SideEffect, // class + targets
    pub permissions: Vec<Permission>, // fs/exec/net/secret + scope
    pub requires_approval: bool,
    pub sandbox_profile: String, // 能在哪种沙箱里跑

    // ---- 成本 ----
    pub cost: CostHint,          // tokens_p50 / latency_p50_ms / money_hint（档位，不是精确价）

    // ---- 失败面 ----
    pub failure_modes: Vec<FailureMode>, // {code, symptom, mitigation, retryable}

    // ---- 证据 ----
    pub evidence: EvidencePointer, // 如何验证它真的能用（测试 / 冒烟命令 / 样例）
}

pub struct SideEffect {
    pub class: SideEffectClass,  // ReadOnly | IdempotentWrite | Destructive | NetworkSideEffect | Credentialed
    pub targets: Vec<String>,    // e.g. "workspace:src/**"、"net:api.example.com"
}
```

`SideEffectClass` / `HazardClass` **直接复用** `harness/decision_guard.rs:164-170` 的枚举，不要另起一套——那套已经被质量闸门消费（`harness/quality_gate.rs:196` `is_skippable`）。

### 2.2 存储

分两层，职责不同：

| 层 | 位置 | 内容 | 是否入 git |
|---|---|---|---|
| 源 | 现有清单（SKILL.md frontmatter / tool schema / `plugins/manifests/*.json` / MCP `tools/list`） | 手写的事实 | 是 |
| 派生索引 | `<data_dir>/capability_index/cards/<kind>/<id>.json` + `index.jsonl`（召回用扁平表） | 生成出来的卡片 | **否**（可重建） |

理由：卡片是**派生产物**，入库只会造成「两份真相」。仓库里只保留生成器与校验器。

### 2.3 生成与防漂移

**必须生成，不能手写。** 生成源与字段映射：

| 卡片字段 | 技能 | 内置工具 | MCP 工具 | 插件 |
|---|---|---|---|---|
| `summary` | SKILL.md `description` | tool description | server `description` | manifest `description` |
| `when_to_use` | frontmatter `intent`（已有，`skills/registry.rs:56-57`） | 关键词表 | 名称/描述分词 | manifest `capabilities` |
| `inputs` | `prompt_template` 里的占位 | tool schema | `input_schema`（`mcp/registry.rs:121`） | manifest `parameters` |
| `side_effect` | 保守推断 + 人工覆盖 | **需要新增标注**（当前没有） | 名称启发式 + 人工覆盖 | manifest `capabilities` 前缀（`fs.`/`exec.`/`net.`，见 `manifest.rs:828-836`） |
| `permissions` | 推断 | 同上 | 同上 | `Permission` 枚举 |
| `cost` | 历史 `rating`/`uses` 冷启动 | 无 → 默认档 | 无 → 默认档 | 无 |
| `failure_modes` | 无 → 空 | 无 → 从错误信息聚类 | 无 | 无 |

防漂移三件套：

1. **`source_hash`**：卡片生成时对「实现产物」取哈希（技能 = SKILL.md 内容；工具 = schema + 注册代码版本；MCP = server 返回的 tools/list 原文；插件 = manifest + entry 文件）。
2. **加载期比对**：启动时若 `source_hash` 不一致 → 重建该卡片并记一条 `card.drift` 事件（不是静默更新）。
3. **CI 门禁**：新增 `--capability-index` 检查（放 `scripts/verify.sh` 的 `--core` 档），断言「重建后的卡片 == 仓库内基线快照」，不一致即红。基线快照随 PR 更新，这样「描述改了但没更新卡片」会在 CI 被抓到，而不是等到线上选错。

**已知会漂的三类**（必须在门禁里显式覆盖）：

- 工具 description 改了但 schema 没变；
- MCP server 升级后 `tools/list` 多了/少了字段；
- 插件 manifest 声明了 `exec.` 但实际没有 entry（`manifest.rs:861` 的 `exec_without_decl` 是反过来的检查，需要补正向）。

---

## 3. 召回 → 排序 → 约束求解 → 模型选择

### 3.1 召回（宽进）

- 复用 `CapabilityRouter` 的候选生成与冻结语义（`agent/sparse_activation.rs:472-534`），**不另建一套会话状态**。
- 召回源从「关键词命中」升级为 **BM25 + 向量混合**，取 Top-20：
  - 稀疏：`summary + when_to_use`（已有字段，零成本）；
  - 稠密：卡片 `summary` 的 embedding，存本地（`<data_dir>/capability_index/embeddings.bin`）。
- **冷启动**：向量索引未建好时退回现有关键词打分，不允许「没有向量就不召回」。

### 3.2 约束求解（硬过滤，先于排序）

按顺序剔除，任何一个失败即出局，并记录 `rejected_by`：

| 约束 | 判定 | 数据来源 |
|---|---|---|
| 副作用是否被允许 | `side_effect.class` 必须在当前会话的允许集合内（默认只允许 `ReadOnly`） | `harness/quality_gate.rs:196` `is_skippable` + 会话策略 |
| 权限是否具备 | `permissions ⊆ 当前沙箱 profile` | `guard/permission_matrix.rs:254` `classify_tool_autonomy` |
| 是否需人工批准 | `requires_approval && !auto_approve` → 降权不剔除（保留给模型知情选择） | `permission_matrix.rs:313` `approval_surface` |
| 成本预算 | `cost.tokens_p50 + 当前已用 ≤ 本轮预算` | `agent/budget_policy.rs`（`TurnBudgetLimits`） |
| 依赖是否就绪 | 技能的 `dependencies`（`skills/registry.rs:64-65`）必须已注入 | 现有注册表 |
| 危害等级 | `hazard_class` 不允许复用时直接剔除（不是降权） | `harness/decision_guard.rs:270` |

### 3.3 排序（细排）

```
score = w1 * recall_score          // 召回相关性
      + w2 * success_rate          // 历史成功率（已有：calls/successes，sparse_activation.rs:994）
      + w3 * freshness             // 最近成功距今
      - w4 * cost_norm             // 归一化成本
      - w5 * risk_norm             // 副作用等级归一
```

- 权重 `w1..w5` 初值给一组（如 1.0 / 1.5 / 0.3 / 0.5 / 1.0），**必须可配置且可回放**；不要写死。
- 冷启动（`calls < 5`）时 `success_rate` 用**全局先验**而不是 0，否则新能力永远排不上（探索不足）。可复用现有 UCB 的探索项，避免另造一套 bandit。

### 3.4 让模型在 3–5 个候选里选，并强制给理由

这是与现状最大的差别：**router 退到「给候选 + 约束说明」，最终选择由模型做，且必须留痕。**

- 做法：在工具面里注入一段结构化候选清单（或提供一个 `select_capability` 工具），模型必须返回：

```json
{
  "chosen": "tool:apply_patch",
  "rejected": [
    {"id": "tool:write_file", "why": "会整文件覆盖，当前只需改 3 行"},
    {"id": "mcp:fs/write", "why": "需要 net 权限，本轮沙箱无"}
  ],
  "rationale": "该任务只改单文件局部，apply_patch 的副作用面最小"
}
```

- **落库**：`<data_dir>/capability_selection.jsonl`，一行一条：

```json
{"session":"...","turn":7,"task_kind":"Code","candidates":["..."],"chosen":"...","rejected":[...],"rationale":"...","outcome":"success|failure|unknown","error_code":null}
```

- **拒绝空理由**：`rationale` 为空或与 `rejected` 矛盾（如理由说"无权限"但该候选权限其实满足）→ 视为无效选择，回退到 router 的 Top-1 并记一条 `selection.invalid_rationale`。
- **3–5 个**是硬约束：少于 3 个说明约束过严（应放宽权限而不是让模型没得选），多于 5 个会稀释注意力（按分数截断）。

---

## 4. 反例回流

### 4.1 两类信号

| 信号 | 定义 | 现状 | 采集点 |
|---|---|---|---|
| **选了但失败** | 模型选了 X，执行结果 `success=false` 或验收不通过 | 只记了计数（`sparse_activation.rs:994` `record_call`） | `record_tool_result`（`:625`）扩展为 `OutcomeRecord` |
| **该选没选** | 模型选了 X，用户手动换成 Y（或直接放弃） | **完全没有** | 需在网关/UI 增加 `capability.override` 事件 |

`OutcomeRecord` 建议字段：

```rust
pub struct OutcomeRecord {
    pub card_id: String,
    pub session: String,
    pub turn: u32,
    pub phase: Phase,          // Recall | Execute | Verify
    pub error_code: Option<String>, // 必须来自卡片 failure_modes，否则记 unknown
    pub retryable: bool,
    pub elapsed_ms: u64,
}
```

### 4.2 「该选没选」的采集难点（诚实说明）

- 用户手动切换发生在 UI，不在 `core` 的调用链里；当前网关协议里**没有**这样的事件（`gateway/protocol.rs` 的 `SUPPORTED_METHODS` 无对应方法）。
- 可行做法：在网关新增只读事件 `capability.override{from,to,turn,reason?}`，由前端在用户点「换一个技能/工具」时上报；**本期只设计，不实现**。
- 若拿不到这个信号，就不要假装有——「该选没选」只能靠**离线评测集**（人工标注「这条请求本来该用什么」）覆盖，成本更高但信号更干净。

### 4.3 变成改进依据

三类产出，按可执行性排序：

1. **混淆矩阵**：`capability_confusions.json` = `{task_class × chosen × missed}` 的周聚合。用于回答「Code 类任务里，为什么总选 X 不选 Y」。
2. **卡片改写**：`when_to_use` / `when_not_to_use` 直接来自高频 `missed`；这是**人工审阅后改源清单**，不是自动改卡片（卡片是派生物）。
3. **回归集**：把「选了但失败」与「该选没选」各抽 N 条进 golden set，作为下一次改召回权重/描述的门禁用例。**没有回归集的权重调整视为无效改动。**

---

## 5. 缓存命中率

### 5.1 前缀稳定性

本仓已有三处消费方（`context/optimize.rs:13-14` 自述）：

| 消费方 | 位置 | 作用 |
|---|---|---|
| `reorder_stable_prefix` | `context/optimize.rs:36` | 把可稳定部分重排到最前 |
| `stable_prefix_text` | `context/optimize.rs:71` | 指纹/token 口径，**只取 leading System run** |
| 预热发送范围 | `model/llm.rs::warmup` | 只预热稳定段 |

配套：技能目录在会话内冻结（`agent/sparse_activation.rs:520-534`），保证「同一会话第二轮不会换一批技能说明」。

**设计约束（新增）**：能力候选清单**不能**插在稳定前缀里。它每轮都可能变（召回结果不同），一旦进前缀就是 100% 前缀漂移。做法：候选清单放在**用户轮之后**的 system/developer 消息里，稳定前缀只保留「人设 + 工具 schema + 技能目录」这三段固定顺序。

### 5.2 `cache_identity` 与真实请求字节：两套真相

实证：

- `model/pairing.rs:166` 定义 `cache_identity: ModelIdentity`；`:356-394` 在解析配对时构造；`:453-455` 排序时用它做比较。
- 全仓 `cache_identity` **仅出现 7 次，全部在 `pairing.rs`**——没有任何一处把它与**实际发出的请求体前缀字节**做比对。

也就是说：`cache_identity` 回答的是「我认为这次请求的身份是什么」，而真实缓存命中取决于「实际发出去的字节是否同前缀」。两者可以不一致（例如同一 identity 但技能说明顺序变了、或同一 identity 但 system 文案被动态注入）。

**设计：每轮记一条审计，而不是只依赖 identity。**

```rust
pub struct CacheKeyAudit {
    pub identity_hash: String,     // ModelIdentity 规范化后的哈希
    pub body_prefix_hash: String,  // 实际请求体的稳定前缀哈希（与 stable_prefix_text 同口径）
    pub equal: bool,               // 两者是否指向同一"真相"
    pub stable_prefix_tokens: u32,
}
```

- `equal=false` 时打点 `cache.identity_mismatch`，并把它算进「前缀漂移」，而不是算成「provider 没命中」。
- 已有基础：`PrefixCacheTracker::observe_stable_prefix_scoped`（`cache/mod.rs:599`）支持按 scope 记漂移；scope 常量 `AGENT_STABLE_HALF_SCOPE = "agent.stable_half"`（`:711`）。新增 `capability.candidates` scope 即可归因。

### 5.3 决策级 vs 知识级分账

`harness/decision_guard.rs:211-218` 已经写死一条纪律：**三种命中类型互斥，不得相加**（`ExactHit` / `SemanticHit` / `CallbackBypass`）。设计上沿用：

| 层 | 命中后跳过什么 | 现有实现 | 能否算「省了推理」 |
|---|---|---|---|
| 决策级 | 跳过**编排决策**（选哪个技能/怎么拆） | `agent/bloom_cache.rs:154-220`：intent 逐字节 + TTL，命中返回既有决策文本 | **能**（但须过质量闸门） |
| 知识级 | 跳过**重复检索/重复读取** | `PrefixCacheTracker`（`cache/mod.rs:505-620`）；`agent/tool_cache` | **不能**（省的是 IO，不是推理） |
| 结果级 | 跳过**工具调用** | 工具结果缓存 | 不能，且副作用类禁止（`quality_gate.rs:196`） |

**统一账本**（新增）：

```json
{"turn":7,"layer":"decision|prefix|tool","hit":true,"hit_kind":"exact|semantic|bypass","tokens_saved":812,"verified_by":"rule|model|none","counted_as_reasoning_skip":false}
```

`counted_as_reasoning_skip` 只有在 `layer=decision && verified_by != none` 时为 true。这一条是为了防止「把 prefix cache 命中写成推理节省」的常见虚报。

### 5.4 指标

| 指标 | 定义 | 数据源 |
|---|---|---|
| `decision_hit_rate` | 决策级命中 / 决策级请求 | `BloomDecisionCache` 统计（`bloom_cache.rs:143-152` 已有 `hit_rate`） |
| `prefix_stable_ratio` | 相邻轮稳定前缀哈希不变的比例 | `PrefixCacheTracker` + 新 `CacheKeyAudit` |
| `prefix_drift_by_scope` | 按 scope 的漂移次数 | `cache/mod.rs:515/599`（已有） |
| `candidate_prefix_violations` | 候选清单进入稳定前缀的次数 | 新增检查（应为 0） |
| `reasoning_skipped_tokens` | 仅决策级且已验收 | 统一账本 |

---

## 6. 自动写插件：五步闸门

### 6.1 总览

| 步 | 动作 | 拒绝条件 | 现有可用件 |
|---|---|---|---|
| 1 生成 | 模型产出 `plugin.json` + 代码/`SKILL.md`，写到 `staging/`（**不落插件目录**） | 产物不可解析；无 `capabilities`；无样例输入 | 无 |
| 2 静态检查 | manifest 校验 + 代码静态检查 | 命中 `manifest.hot_without_entry` / `manifest.undeclared_side_effect` / `manifest.empty_shell` / `manifest.exec_without_decl`；schema 不可解析；硬编码密钥；声明 `net.`/`exec.` 但代码里出现未声明的外部调用 | **已有**：`plugins/manifest.rs` 的 `validate()`（`:815-869`） |
| 3 沙箱试跑 | 最小权限 profile（只读 FS、无网、无 secret）跑样例输入 | 超时；崩溃；越权访问；输出不符合声明的 `outputs` schema；副作用超出 `side_effect` 声明 | 无（需新建） |
| 4 人工确认 | 展示 diff + 权限清单 + 试跑证据 | 人不确认；权限清单与能力声明不一致 | 无 |
| 5 入库 | 写 manifest + `source_hash`，注册进能力索引，标 `enabled:false` | `source_hash` 冲突；与现有 id 重名；灰度失败率超阈值 | 无 |

### 6.2 每一步的判定细节

**步 2（唯一已存在的）**：`PluginManifest::validate`（`manifest.rs:815`）已实现四条诊断：

- `hot_without_entry`（`:821`）：`activation == hot` 却未声明 `entry`；
- `undeclared_side_effect`（`:838`）：`capabilities` 出现 `fs.`/`exec.`/`net.` 前缀但未声明对应权限；
- `empty_shell`（`:847`）：`CONTENT_FIELDS`（`capabilities`/`hooks`/`slash_commands`/`subagents`/`skills`/`events`/`mcp`）全空。
  口径与门禁 `plugin_manifest_gate::manifests_are_self_consistent` 共用 `declares_content()`；
  `entry`/`activation`/`permissions`/`dependencies`/`capability_models` 属实现与约束，**不计**为能力块；
- `exec_without_decl`（`:861`）：声明了 `Permission::Exec` 却无任何 `exec.` 能力。

**缺口**：这四条是「清单自洽」检查，**不检查代码**。步 2 还必须补：

- 生成物里的 `Permission` 必须是**最小集**（不能默认给 `Exec`）；
- 不允许「声明 `read.` 但代码里写文件」——需要 AST 级检查（可用 `impact` crate 的 tree-sitter 解析，它已支持 Rust/Python/TS：`impact/Cargo.toml:13-16`）。

**步 3**：沙箱 profile 至少满足：

```
fs: read-only(workspace) + write(staging/out)
net: none
exec: 仅允许声明的解释器/二进制
secrets: 不可见
timeout: 30s
```

拒绝条件写成硬判定，不做「警告放行」。

**步 4**：确认页必须包含三样，缺一不可：权限清单、试跑原始输出、与现有能力的重叠说明（避免「又写了一个同功能插件」）。

**步 5**：`enabled:false` 是默认值，不是建议。启用必须走第二次人工确认（或显式配置），且首次启用后 7 天内按「失败率 > 20% 自动回滚为 disabled」处理。

### 6.3 现状差距（诚实）

- 插件体系是**声明式清单，无 entry，不能动态加载**（`plugins/adaptation.rs:1-13` 原文）。所以「自动写插件」在当前架构下产出的东西**不能直接被加载**——它可以是一个 `SKILL.md`（技能走 `skills/loader.rs`），也可以是一个 MCP server 配置，但**不是传统插件**。
- 因此第 1 步的产物形态应先选**技能**或 **MCP server**，插件的「动态加载」能力要先补，否则五步闸门后面三步没有运行载体。

---

## 7. 现状定级总表

| 能力 | 位置 | 定级 |
|---|---|---|
| 任务分类 | `model/thinking.rs:142-159` | 已有可用 |
| 任务类 → 思考档 | `gateway/chat.rs:827-838` | 已有可用 |
| 任务类 → 能力选择 | — | 未建 |
| 关键词工具裁剪 | `agent/tool_schema.rs`（`ToolDisclosure`） | 已有可用 |
| 候选打分 + UCB | `agent/sparse_activation.rs:796` | 半程 |
| 会话内冻结 | `agent/sparse_activation.rs:520-534` | 已有可用 |
| 模型在候选中选 + 理由 | — | 未建 |
| 选择记录落库 | `sparse_activation.rs:656-680`（只有决策，无理由） | 半程 |
| 成功率回写 | `sparse_activation.rs:625-653` → `:994` | 半程 |
| 失败归因 | — | 未建 |
| 用户手动切换信号 | — | 未建（协议里无此事件） |
| 副作用/权限元数据 | `guard/permission_matrix.rs:254` | 半程 |
| 成本/失败模式元数据 | — | 未建 |
| 能力卡片 | — | 未建 |
| 能力矩阵 → 路由 | `model/capability_matrix.rs:38-40` | 空壳 |
| 前缀稳定性 | `context/optimize.rs:36/71`、`cache/mod.rs:711` | 已有可用 |
| `cache_identity` 一致性审计 | `model/pairing.rs:166`（无比对） | 未建 |
| 命中分层账本 | `harness/decision_guard.rs:211-218`（枚举已有） | 半程 |
| 插件静态检查 | `plugins/manifest.rs:815-869` | 已有可用（仅清单自洽） |
| 插件生成/沙箱/确认/入库 | — | 未建 |

---

## 8. 诚实边界与风险

1. **向量召回的成本未测**：embedding 生成、存储、查询延迟都没有实测。若卡片数在数百量级，关键词召回可能已经够用；不要为了「更像 RAG」而上向量。
2. **「该选没选」当前拿不到**：没有 UI 事件、没有协议方法。本文只给采集设计，不给「已能度量」的结论。
3. **模型选择会引入新的失败模式**：模型可能给出看似合理但错误的理由。`rationale` 与 `rejected` 的矛盾检查只能抓一部分；剩下要靠 `outcome` 回流。
4. **成本权重是拍的**：`w1..w5` 初值没有回归依据，必须用真实任务集调，且调整要有 golden set 门禁。
5. **插件动态加载是前置缺口**：五步闸门里 3/4/5 需要「能跑起来的插件」，当前没有。先做技能与 MCP 两条路径更现实。

---

## 9. 落地顺序（不改 `core/` 的先行项）

冻结期可做：

1. 把 §2.1 的 `CapabilityCard` 与 §3.4 的选择记录写成 JSON Schema，落 `docs/design/`，作为解冻后的实现契约。
2. 用现有 `tools.catalog` / `skills` 输出，离线生成一版卡片快照，人工过一遍「副作用标注」——这一步是纯数据工作，不动代码。
3. 给 `--capability-index` 门禁写脚本骨架（只读、CI 里先报 warn），验证「重建 == 基线」这条路可行。
4. 在 `docs/` 记录一次前缀审计的样本（用现有 `stable_prefix_text` 口径手工比对 3 轮），确认 §5.2 的「两套真相」是否真的会发生。

解冻后顺序：卡片生成器 → 约束求解（硬过滤）→ 模型选择 + 落库 → 前端 `capability.override` 事件 → 缓存账本 → 插件五步闸门（先技能/MCP 形态）。
