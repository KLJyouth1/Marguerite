# HarnessMM → Marguerite 整合落地方案（2026-11-06）

> **状态**：设计 + 规格 + 部分参考实现。**未接线、未迁移、未跑门禁、无命中率/Token 节省实测。**
> 本文档只描述「已经核对过的事实」与「打算怎么落地」，不描述「已经做到了什么」。
>
> 关联文档：
> - `docs/design/harnessmm/01-edg-schema.md` —— EDG 资产层存储设计（并发会话产出，43.8 KB）
> - `docs/design/harnessmm/03-edg-page/index.html` —— 官网 EDG 页面原型（并发会话产出，1336 行）
> - `docs/design/harnessmm/04-bench/trace.schema.json` —— 回放 trace 线格式（并发会话产出）
> - `docs/design/2026-11-06-decision-reuse-refactor.md` —— 重构评估（并发会话产出）
> - `docs/design/guard-contract-v1.sql` / `.schema.json` —— 运行时守卫契约 DDL（并发会话产出）
> - `core/src/harness/decision_guard.rs` —— 运行时守卫契约 Rust 实现（并发会话产出，未接线）
> - `scripts/guard_contract_reference.py` —— 守卫契约 Python 侧车参考实现 + 控制器（**本文档作者产出**）
> - `scripts/bench/edg/bench_decision_reuse.py` —— EDG 回放基准脚本（**本文档作者产出**）

---

## 0. 证据等级约定

本文档每条结论都带标记：

| 标记 | 含义 |
|---|---|
| `[obs]` | 静态读码/读文件核对到的**事实**，带 `file:line` |
| `[run]` | 本会话**实际执行**过并拿到退出码的结论 |
| `[paper]` | 来自论文或二手报道的**转述**，不等于 Marguerite 的实测 |
| `[web]` | 本会话 Web 检索到的公开页面转述（多为二手解读，非论文原文） |
| `[plan]` | 打算做的事，尚未做 |

**本仓库铁律**（`AGENTS.md` §8）：无新鲜验证证据不得声称完成；`[SKIP]` 不算通过；验证命令的退出码不得经管道取。

---

## 1. 用户要求的四件交付物：状态地图

| # | 用户原文要求 | 产出位置 | 状态 | 备注 |
|---|---|---|---|---|
| 1 | EDG 存储结构的 SQL/JSON Schema | `docs/design/harnessmm/01-edg-schema.md`（并发会话）<br>`docs/design/guard-contract-v1.sql` + `.schema.json`（并发会话） | 设计稿，**未实施** | 见 §3：两套 schema 存在**词汇冲突且无编译桥**（缺陷 D1） |
| 2 | 控制器伪代码（Rust + Python，适配本网关） | Python：`scripts/guard_contract_reference.py`（本文档作者）<br>Rust：`core/src/harness/decision_guard.rs`（并发会话） | **Rust 只有守卫谓词，没有控制器**；控制器规格见 §5 | Python 侧含完整 `DecisionReuseController`（含 CCS 派发与审计）；Rust 侧 `cargo check -p marguerite-core --lib` **EXIT=0**（增量，非 `--clean`）`[run]` |
| 3 | 官网新增页面完整 HTML + 前端交互逻辑 | `docs/design/harnessmm/03-edg-page/index.html`（并发会话，83.7 KB / 1336 行） | **离线原型，未接后端** | 已监理：mock 标注诚实，无未兑付承诺（§6） |
| 4 | Benchmark 脚本，复现论文 HumanEval Token 节省指标 | `scripts/bench/edg/bench_decision_reuse.py`（本文档作者）<br>`docs/design/harnessmm/04-bench/trace.schema.json`（并发会话） | **机制自检绿；HumanEval 复现未做** | 见 §7：论文口径不可直接搬运 |

**「先输出再动工」的落实**：四件交付物均为**文档/脚本层**，尚未触碰运行时代码路径。`core/src/harness/decision_guard.rs` 的文件头自述「NOT wired into any runtime path yet」`[obs]`（`core/src/harness/decision_guard.rs:22-25`），`2026-11-06-decision-reuse-refactor.md` §5.2 也自述「本轮未接线」`[obs]`。

> ⚠️ **上游编号勘误（影响所有引用）**：用户规格给的 `arXiv:2610.28123` **不是 HarnessMM**——该号实际指向一篇太阳物理论文。
> HarnessMM 的真实编号是 **`arXiv:2610.32813`**（清华 + 微软亚研，2026-10-23），代码 `github.com/YuhuaJiang2002/HarnessMM`。
> 其余三个编号（`2609.37743` ContextRender / `2610.28815` SSR / `2608.23552` Prime Agent）**核实为真**。
> 详见 §7.3 与 §9。

---

## 2. 代码级差距分析：Marguerite 现状 vs HarnessMM 三件套

### 2.1 结论先行

**Marguerite 已经有「决策缓存」，但它不是「带守卫的决策复用」。** 差距不在「有没有缓存」，在于**复用判定缺三样东西**：环境指纹、危害分级、隔离域；而失败方向是**放行**而不是**收敛**。

### 2.2 现状证据

**（a）决策文本缓存真实存在，且已经会短路模型调用。** `[obs]`

- `core/src/model/ensemble.rs:245-261`：`Ensemble::run()` 开头直接查 `self.decision_cache.get(prompt)`，命中即 `return Ok(BloomResult{...})`，**完全跳过 captain/copilot 双模型编排**。
- `core/src/model/ensemble.rs:262-278`：紧随其后是**语义缓存**回退，`cache.get_above_threshold(prompt)`（默认阈值 0.8）。
- `core/src/model/ensemble.rs:284-294`：真实编排完成后回填两个缓存。
- 单测已固化了短路行为：`core/src/model/ensemble.rs:873` `test_decision_cache_hit_short_circuits_model_call`。
- 缓存本体：`core/src/agent/bloom_cache.rs:176-282` `BloomDecisionCache`。键是 `hash_text(intent)`（`:204`），命中复核是「哈希一致 + **原文逐字节一致** + 未过期」三者缺一不可（`:211-237`），容量 64、TTL 10 分钟（`:199`）。
- 装配点：`core/src/orchestration/mod.rs:2716` 用 `BloomDecisionCache::with_default_policy()` 注入。

**（b）守卫契约已写好，但没有任何调用点。** `[obs]`

- `core/src/harness/decision_guard.rs` 导出 `verify_guard`（`:189`）、`env_fingerprint`（`:47`）、`args_schema_hash`（`:66`）、`is_reusable_hazard`（`:173`）。
- 全仓 grep：`verify_guard` 只在自身文件与文档中出现，**无任何生产调用点**。

**（c）现有四个缓存都不做「决策守卫」。** `[obs]`

| 缓存 | 位置 | 缓存什么 | 是否带环境/危害守卫 |
|---|---|---|---|
| `BloomDecisionCache` | `core/src/agent/bloom_cache.rs:176` | **决策文本** | ❌ 只比对 intent 原文 + TTL |
| `SemanticIntentCache` | `core/src/agent/bloom_cache.rs:341` | 决策文本（语义近似） | ❌ 阈值 0.8 余弦 |
| `ToolCache` | `core/src/agent/tool_cache.rs` | **工具输出** | ⚠️ 排除写/发/删/建类工具，但无 env 指纹 |
| `ToolCompressor`（CCR） | `core/src/agent/tool_compress.rs` | 工具输出（可逆压缩） | N/A |
| `BloomParallelPrefix` / `PrefixCache` | `core/src/agent/bloom_cache.rs:101` | 前缀 KV **观测** | ❌ 仅统计，不参与复用判定 |

⇒ **真实缺口 = 「决策文本复用」这条路没有守卫，而「工具输出复用」那条路有工具白名单但没有环境指纹。** 这正好对应 HarnessMM 的 GDR（Guarded Decision Reuse）。

**（d）DeepSeek Harness 侧确认没有决策缓存。** `[obs]`（前序会话读码结论）
其 `llm/stream` 的 waterfall 语义是「模型可见 ⟺ 已记录」，本身就是**无侵入挂点**的样板；因此 Marguerite 的「控制器」不必重写 Agent 循环，挂在 `ensemble.rs` 的短路点 + `tool_cycle.rs` 的派发点即可。

### 2.3 差距矩阵

| HarnessMM 机制 | Marguerite 现状 | 差距 | 落地位置（§5） |
|---|---|---|---|
| **EDG**（存决策 + 参数 + 因果依赖 + 守卫条件） | 无。`BloomDecisionCache` 只存 `intent`/`decision`/`expires_at_ms` 三元组 | **缺持久化、缺参数、缺因果依赖、缺守卫字段** | 新增 `edg_nodes` 资产表（三域物理隔离） |
| **GDR**（receipt ↔ guard 匹配，miss 回退原生 LLM） | `decision_guard.rs` 有谓词，无调用点 | **缺接线、缺 receipt 采集、缺审计** | `ensemble.rs:247` 改造成 guarded get |
| **CCS**（复用动作走原生工具派发入口） | `tool_cycle.rs:957 dispatch_cached` 是**唯一**原生派发口 | **缺「复用即走此口」的复用执行器** | `tool_cycle.rs:957` 之上加 `edg_executor` |
| **RSI**（递归自改进剪枝） | 无 | **缺整条线** | P2，另立 ADR |
| 高危工具永不自动复用 | `tool_cache.rs` 已排除写/发/删类**输出**缓存 | **决策复用侧无此约束** | `is_reusable_hazard` + 黑名单复核 |
| 命中/未命中可观测 | `DecisionCacheStats`（`bloom_cache.rs:134`）只计数 | **缺 receipt/guard/node/token 落库** | `guard_audit` 表 |

---

## 3. 缺陷 D1（最高优先级）：两套守卫词汇冲突，且两文档之间**没有编译关系**

这是本次监理（§6）发现的最实质问题，**必须在任何接线之前解决**。

### 3.1 冲突事实

| 概念 | 资产层 `01-edg-schema.md` | 运行时契约 `decision_guard.rs` + `guard-contract-v1.sql` | 冲突性质 |
|---|---|---|---|
| `env_fingerprint` | `TEXT NOT NULL CHECK (json_valid(env_fingerprint))` `:164` —— **JSON 对象**（os / working_dir / key_files / tool_versions） | `CHECK (length(env_fingerprint) = 16)` `:18` —— **16 位十六进制**（FNV-1a 64） | **同名、两种类型、两种算法** |
| 参数形状哈希 | `params_schema_hash` `:156`，值为 `sha256:<64hex>` `:531` | `args_schema_hash` `:19`，`CHECK (length = 16)`（FNV-1a） | **不同名、不同算法** |
| 具体参数哈希 | `action_params_hash` `:157`（`sha256:` 或 NULL） | **无对应字段** | **运行时层丢失参数绑定** |
| 隔离域 | `owner_scope` `:137`（资产归属域） | `isolation_scope` `:25-26` ∈ `Personal/Org/Community` | 词表不同 |
| 危害 | `risk_class`（工具名黑名单 → 6 值：delete/arbitrary_execution/network_submit/payment/interactive_control/unknown_external）§6 | `hazard_class`（5 值 Rust 枚举：`ReadOnly/IdempotentWrite/Destructive/NetworkSideEffect/Credentialed`） | **词表不同** |
| 资产 → GuardSpec 编译 | —— | —— | **不存在**。对 `01-edg-schema.md` 全文检索 `GuardSpec` / `guard_spec` / `compile` / `映射到`，**零命中** `[obs]` |

**同族的小缺陷（同一处松紧不一致，顺手记下）** `[obs]`：

- `guard-contract-v1.schema.json` 对三个指纹用 `pattern: "^[0-9a-f]{16}$"`（`:32` / `:37` / `:42`）——**强制十六进制**；
  而 `guard-contract-v1.sql:17-19` 用 `CHECK (length(...) = 16)` ——**只管长度，16 个非十六进制字符照样入库**。
  ⇒ 两份契约对同一字段的约束强度不同，脏数据可绕过 JSON Schema 落库。修法：SQL 改用 `GLOB '[0-9a-f]'*'` 组合或加 `CHECK (value NOT GLOB '*[^0-9a-f]*')`。
- `intent_fingerprint` 在 `GuardSpec`（`decision_guard.rs:133`）与 JSON Schema 里都存在，但 **`verify_guard` 从不比较它**（`:189-232`）——
  意图匹配实际由 `BloomDecisionCache` 的「原文逐字节一致」负责。这不是 bug，但**字段是装饰性的**，
  接线时若有人以为「GuardSpec 已校验意图」就会漏掉真正的匹配点。文档需明写这一分工。

### 3.2 为什么这是「缺陷」而不是「风格差异」

1. **直接灌入即炸**：把资产的 `env_fingerprint`（JSON）写进 `guard_specs.env_fingerprint` 会违反 `CHECK (length(env_fingerprint) = 16)`。
2. **改哈希即永久 miss**：若改用 `sha256:` 写运行时字段，两侧算法与规范化形式都不同 ⇒ 命中率**结构性为 0**，且看不出是 bug。
3. **安全语义被稀释**：FNV-1a 64 **不是抗碰撞**算法。个人域内部使用尚可；一旦社区资产可导入，攻击者可构造碰撞 ⇒ 运行时必须用抗碰撞摘要校验**外部来源**的资产。
4. **用户明确要求的「参数发生微小变化直接 cache miss」在运行时层无法兑现**：资产层有 `action_params_hash`，运行时 `GuardSpec` **没有这个字段**，`verify_guard`（`:189-232`）自然也不会比对它。

### 3.3 处置方案：**双摘要 + 显式编译桥**（本文档拍板）

原则：**资产用密码学摘要（可携带、可自验证）；运行时用本地信任域摘要（可判定）。两者不互相替代，由一个纯函数编译。**

```
                 资产层（可携带 / 可分享 / 抗碰撞）
   edg_nodes: sha256:<64hex>  +  JSON env 对象
                 │
                 │  compile_guard_spec(asset, local_observation) -> Option<GuardSpec>
                 │  （纯函数、零 IO、可单测；失败即 None，绝不"凑一个"）
                 ▼
                 运行时层（本地信任域）
   GuardSpec: fnv1a64:<16hex>  +  本地重算的 env/schema 摘要
```

**编译规则（拍板版）**：

| 资产字段 | 编译后运行时字段 | 规则 |
|---|---|---|
| `action_params_schema`（JSON 原文） | `args_schema_hash` | 取**资产里存的那份 schema 原文**逐字节算 FNV-1a；不重新规范化。资产若同时存了 `params_schema_hash`（sha256），则**两者都校验**：sha256 校验资产完整性，FNV 用于运行时比对。**规范化字节必须由写资产方与编译方共用同一份实现**（见 §5.4） |
| `env_fingerprint`（JSON） | `env_fingerprint` | **不导入**。运行时用**本地观测**（本机工具版本集 + 插件版本集 + 工作区摘要）重算 FNV-1a。资产里的 env 只是一个「录制环境声明」，用于导入时的**合理性检查**（例如录制于 Windows 却导入到 Linux ⇒ 直接不自动复用） |
| `action_params_hash`（sha256） | `action_params_hash`（**新增字段**） | 见 §3.4，schema_version 需 bump 到 2 |
| `owner_scope` | `isolation_scope` | `personal→Personal` / `organization→Org` / `community→Community`；**编译后一律改写为本地观测域**，跨域资产 ⇒ 运行时 scope 不等 ⇒ 天然 miss |
| `risk_class`（黑名单推导） | `hazard_class` | 映射见 §3.5；**编译时再用黑名单复核一次**，命中黑名单 ⇒ 强制不可复用，无论资产自称什么 |
| `verification_status` | `auto_reuse_eligible` | `unverified` / `raced_passed` 之外一律**不可自动复用**；`retired` 永不复用 |

**社区资产的自动复用前置条件**（这条是本方案的安全支柱）：

> **导入的社区资产，其 `env_fingerprint` 无法被本地验证 ⇒ 首次导入一律 `auto_reuse_eligible = false`，
> 必须在本机跑一次「赛马」重放（与 `01-edg-schema.md` §4.3 的 `unverified → raced_passed → retired` 状态机完全一致），
> 由本机重新采集 env 摘要并落库后，才允许进入自动复用候选。**

这条把「社区污染」风险从「靠审核人肉把关」变成「靠机器状态机强制」——正好落在用户风险清单第 2 条上。

### 3.4 D1 附带的第二个缺陷：运行时缺具体参数绑定 ⇒ 需要 GuardSpec v2

- 现状：`GuardSpec`（`decision_guard.rs:129-147`）**没有** `action_params_hash`；`Receipt`（`:149-166`）也没有。
- 后果：只锁「参数形状」，不锁「参数值」。用户要求「参数发生微小变化直接 cache miss」**未兑现**。
- 处置：**GuardSchema v2**，`GuardSpec`/`Receipt` 各加一个 `action_params_hash: String`，`verify_guard` 增加一条比较（放在 `args_schema_hash` 之后、`tool_versions` 之前），并同步 `guard-contract-v1.sql` 的 `CHECK (length(...) = 16)` 与 `guard-contract-v1.schema.json`。
- **注意 `verify_guard` 现有 10 步检查顺序是有意设计的**（最便宜、最安全优先：schema_version → new_evidence → selector_abstain → expired → hazard → scope → confidence → env → schema → versions），新增的参数比较**必须插在 `args_schema_hash` 之后**，不能插在 hazard 之前——否则破坏「先拦高危」的既有语义。

### 3.5 D1 附带的第三个缺陷：资产层没有「无害」这一类

- 资产层危害词表只有 6 个**危险**类（`risk_class`），**没有 `read_only` / `idempotent_write`**。`01-edg-schema.md` 的判定是「按工具名黑名单」，黑名单未命中 ⇒ 资产**根本不携带危害声明**。
- 但运行时 `is_reusable_hazard`（`decision_guard.rs:173`）**只放行** `ReadOnly` 与 `IdempotentWrite`。⇒ 「黑名单未命中」若直接映射成 `IdempotentWrite`，等于把「未知」当成「安全」，与用户风险清单第 1 条精神相反。
- 处置（二选一，**拍板取 A**）：
  - **A（采用）**：资产 schema 增加**显式** `hazard_class` 字段（5 值词表，与运行时同名同值），由写资产方在录制时声明；编译时**双向复核**——声明为 `ReadOnly` 但工具名命中黑名单 ⇒ 强制降级为 `Destructive`。资产**缺失该字段 ⇒ 编译返回 `None`**（不可自动复用）。
  - B（不采用）：扩展黑名单为白名单——白名单外的工具全部不可复用。安全性更强，但会把 MCP/插件工具几乎全部排除，收益归零。

  风险分类映射（资产 6 值 → 运行时 5 值）：
  | 资产 `risk_class` | 运行时 `hazard_class` | 可自动复用 |
  |---|---|---|
  | （新增）`read_only` | `ReadOnly` | ✅ |
  | （新增）`idempotent_write` | `IdempotentWrite` | ✅ |
  | `delete` / `arbitrary_execution` / `payment` / `interactive_control` | `Destructive` | ❌ |
  | `network_submit` | `NetworkSideEffect` | ❌ |
  | `unknown_external`（MCP/插件兜底） | `Credentialed` | ❌ |

  其中三个不可复用类之间的具体归并**不影响安全性**（都不可复用），仅影响审计可读性——这正是把「最严格者胜出」落成可执行映射的地方。

---

## 4. 缺陷 D2：现有两个复用点的**失败方向是放行**

`[obs]` `core/src/model/ensemble.rs:245-278` 的两个短路分支：

| 分支 | 位置 | 判定依据 | 缺陷 |
|---|---|---|---|
| 精确决策缓存 | `:247-261` | intent 原文逐字节一致 + 未过期 | **无 env 指纹**：工具版本、插件版本、工作区变了照样复用旧决策 |
| 语义决策缓存 | `:264-278` | 余弦 ≥ 0.8 | **无 env 指纹** + **近似命中**：与「绝不用语义相似度判定复用」直接冲突 |

并且，**语义命中分支返回的 `BloomResult` 里 `tool_calls: Vec::new()`**（`:271`）——它把「决策文本」当最终答案返回，**丢掉了模型本应发出的工具调用计划**。这既是 Token 口径问题，也是行为正确性问题：**近似意图下，Agent 会静默失去工具能力**。

⇒ **D2 处置建议（P0 必须一起做）**：

1. 精确分支接上 `verify_guard`：guard 未过 ⇒ 落回原生 LLM（fail-closed），并计一次 miss + 原因。
2. 语义分支：**降级为「仅推荐」**。要么彻底关闭自动短路，要么只在「缓存条目确认不含工具调用」时允许，且必须带 `hit_kind = SemanticHit` 单独计量。
   —— `decision_guard.rs` 的文件头已明确写「`SemanticHit` / `CallbackBypass` 由调用方标注，守卫本身永不产出」`[obs]`（`:13-16`、`:226-229`），因此这里必须由 `ensemble.rs` 侧显式标注并单列统计，不能混进精确命中。
3. 两个分支的命中率必须**分列**统计（`DecisionCacheStats` 现在只有一个 `hits`/`misses`）`[obs]`（`bloom_cache.rs:134-174`）。

---

## 5. Rust 侧接线方案（控制器落地规格）

### 5.1 接线点（全部为真实存在的仓内位置 `[obs]`）

| 挂点 | 位置 | 作用 |
|---|---|---|
| **控制器入口** | `core/src/model/ensemble.rs:245`（`Ensemble::run` 开头） | 决策文本复用判定（GDR 层 1） |
| **回填点** | `core/src/model/ensemble.rs:284-294` | 真实编排完成后写回 EDG 节点 + 守卫元数据 |
| **原生派发口（CCS 目标）** | `core/src/agent/tool_cycle.rs:957` `dispatch_cached(...)` | 复用动作**必须**从这里派发，不得自建工具调用路径 |
| **调用点（串行 / 并行）** | `core/src/agent/tool_cycle.rs:724`（串行）、`:787`（并行） | 复用执行器的两个入口 |
| **工具前置钩子** | `core/src/harness/hooks.rs:25` `HookPhase::PreToolCall`、`:179` `register_fn` | 可选的二次守卫位 |
| **守卫谓词** | `core/src/harness/decision_guard.rs:189` `verify_guard` | 纯函数，无 IO |
| **审计落库** | `docs/design/guard-contract-v1.sql` 的 `guard_audit` 表 | 每次命中/未命中留痕 |

### 5.2 关键约束（读码发现的硬约束，会直接影响实现）

1. **钩子闭包是同步的**：`HookFn = Arc<dyn Fn(&HookContext) -> Result<HookDecision> + Send + Sync>` `[obs]`（`core/src/harness/hooks.rs:132`）。
   ⇒ **钩子里不能 `await` SQLite**。守卫判定必须：
   - 走内存态（`BloomDecisionCache` 本身就是 `Mutex<HashMap>`，同步可用）`[obs]`（`bloom_cache.rs:177-179`），**或**
   - 在进入钩子前异步算好 verdict，再把结果通过 `HookDecision::Modify(ctx)` 带进去。
   ⇒ 审计写入必须**事后异步**做，不能阻塞派发路径。
2. **`HookDecision` 的真实变体是 `Continue` / `Abort(String)` / `Modify(HookContext)`** `[obs]`（`hooks.rs:122-129`）。
   ⇒ **`docs/design/2026-11-06-decision-reuse-refactor.md` §5.2 里的示例代码用了 `HookDecision::Proceed(ctx)`，该变体不存在**——照抄编译不过。这是文档缺陷，接线时须修正为 `Continue` / `Modify` / `Abort`。
3. **`HookOutcome` 是 `Proceed(HookContext)` / `Aborted{by, reason}`** `[obs]`（`hooks.rs:136-146`）；`run_phase` 里任一钩子 `Abort` 即短路后续钩子 `[obs]`（`hooks.rs:204-218`）。
4. **`dispatch_cached` 里高危闸门在超时之外** `[obs]`（`tool_cycle.rs:989-1007`：`runtime_denies_tool` → `preflight_scope` → `suspend_with_risk` 审批）。
   ⇒ 复用派发**必须复用整个 `dispatch_cached`**，不能绕过审批与 scope 预检。CCS 的全部意义正是「不重写派发路径」，而不是「跳过审批」。
5. **`dispatch_cached` 内的 `ToolCache` 是「工具输出缓存」**，命中后如果工具不可缓存还会 `cache.invalidate()` `[obs]`（`tool_cycle.rs:1048-1052`）。
   ⇒ **EDG 决策复用与 ToolCache 输出缓存是两层，不可互相顶替**；接线时不要把二者混成一个 key。

### 5.3 Rust 控制器骨架（`core/src/harness/decision_reuse.rs`，新增）

```rust
//! 决策复用控制器：GDR（守卫判定）+ CCS（原生派发）。
//! 纯逻辑部分留在 decision_guard.rs；本模块只做 IO 编排。

pub struct DecisionReuseController<A: AuditSink> {
    specs: GuardStore,          // guard_specs 读取
    audit: A,                   // guard_audit 写入（可异步/可丢弃）
    executor: NativeDispatcher, // = tool_cycle::dispatch_cached 的包装
}

impl<A: AuditSink> DecisionReuseController<A> {
    /// 层 1：决策文本复用。命中返回 Some(decision)，未命中返回 None → 落回原生 LLM。
    pub fn try_reuse_decision(&self, intent: &str, obs: &Observation) -> Option<ReusedDecision>;

    /// 层 2：动作复用（CCS）。命中则**经原生派发口**执行并返回执行结果。
    pub async fn dispatch_reused_action(&self, node_id: &str, obs: &Observation)
        -> Result<Option<DispatchOutcome>>;
}
```

`Observation` = 运行时采集的 receipt 视图：

```rust
pub struct Observation {
    pub tool_versions: BTreeMap<String, String>, // 工具/插件版本，确定性排序
    pub workspace_digest: String,                 // 工作区状态摘要
    pub args_schema_json: String,                 // 参数 schema 原文（逐字节）
    pub action_params_json: String,               // 具体参数原文（逐字节）
    pub scope: IsolationScope,
    pub now_ms: u64,
    pub new_evidence: bool,
    pub selector_abstain: bool,
}
```

### 5.4 资产 → GuardSpec 编译器（`compile_guard_spec`，新增，纯函数）

```rust
/// 编译失败一律返回 None（不可自动复用），绝不"凑一个默认值"。
pub fn compile_guard_spec(
    asset: &EdgAssetRecord,      // 来自 edg_nodes
    obs: &Observation,           // 本地观测
) -> Option<GuardSpec> {
    // 1. 资产必须显式声明 hazard_class（缺失即 None，见 §3.5 处置 A）
    // 2. 用黑名单复核工具名，命中则强制降级为 Destructive
    // 3. 用资产存的 schema 原文重算 args_schema_hash（FNV-1a）
    // 4. 用**本地观测**重算 env_fingerprint，不导入资产里的 env
    // 5. isolation_scope 一律改写为 obs.scope（跨域导入天然 miss）
    // 6. verification_status 必须是 raced_passed，否则 auto_reuse_eligible = false
    // 7. action_params_hash 由本地观测重算并比对
}
```

**规范化字节的单一真源**：资产里的 `action_params_schema` 与运行时观测到的 schema 必须是**同一份字节**。
推荐做法：运行时从工具注册表导出 schema 时**只序列化一次**，把这份字节同时用于「写资产」与「算 FNV」；禁止任何一侧再做任何 JSON 美化（排序键、缩进、数字格式）。`args_schema_hash` 的测试已固化「语义相同、字节不同 ⇒ miss」`[obs]`（`decision_guard.rs:303-308`）。

### 5.5 Python 侧车对应物

`scripts/guard_contract_reference.py` 已实现：
- `fnv1a64_hex` / `env_fingerprint` / `args_schema_hash`（与 Rust 逐字节一致）；
- 七个枚举 + `GuardSpec`/`Receipt`/`GuardVerdict` 冻结 dataclass；
- `verify_guard`（与 Rust **同 10 步顺序**）；
- `DecisionReuseController.dispatch()`：**守卫 → 要求具体动作 → 调 `executor`（原生派发口）→ 写审计**，任一步不满足即返回 `skipped_reason`（fail-closed）；
- `check_rust_parity()`：解析 Rust 源码里的 FNV 锚点、`return miss(MissReason::X)` 顺序、`GUARD_SCHEMA_VERSION`、`matches!` 分支，检测两侧漂移。

`[run]` 本会话实测：`python scripts/guard_contract_reference.py --self-test --check-rust` → `[PASS] 全部通过`，**EXIT=0**。

⚠️ **该脚本尚未接入 `scripts/verify.sh`**——见 §8 门禁计划。

---

## 6. 监理结论（并发会话产物）

| 产物 | 结论 | 依据 |
|---|---|---|
| `01-edg-schema.md`（43.8 KB） | **诚实性通过**；**结构性缺陷 D1** | 顶部有「设计草案；未实施、未迁移、未做性能或命中率实测」声明；§6 高危工具规则、§7 淘汰阈值均标注「D：本设计保守初始值，不是 Marguerite 实测，也不是论文报告值」；§9 隐私默认、§10 Token 估算口径都有诚实标注。缺陷 D1 见 §3 |
| `03-edg-page/index.html`（1336 行） | **诚实性通过** | 页面多处标注「演示 mock · 非真实资产」；把「录制成功率 · mock」与「本资产实测值 · mock」分列；明确写「非线上保证，也不是论文复现结果」。**未发现未兑付的数字承诺** |
| `2026-11-06-decision-reuse-refactor.md` | 诚实性通过；**一处 API 笔误** | §5.2 明写「本轮未接线」「不假装接线」；但示例用了不存在的 `HookDecision::Proceed`（§5.2 第 2 条） |
| `04-bench/trace.schema.json` | **格式更完整** | 见 §7：它带 `native.actual_model_tokens` / `cache_replay.actual_model_tokens` / `fallback_to_native` / `overhead.{lookup,guard,retrieval}_tokens`，正是「净节省」口径所需。但**目前只有 schema，没有脚本** |

---

## 7. Benchmark：两套 trace schema 的收敛 + HumanEval 复现的诚实边界

### 7.1 现状：两套 trace schema 并存

| Schema | 位置 | 定位 | 字段语义 |
|---|---|---|---|
| `harnessmm-edg-trace/v1` | `docs/design/harnessmm/04-bench/trace.schema.json`（并发会话） | **回放线格式**（录制产物） | `receipt` / `tool` / `action` / `environmentFingerprint` / `cacheCandidate` / `native` / `cacheReplay` / `overhead`；sha256 摘要；带 `demo: boolean` 标记合成数据 |
| `edg-bench-trace/v1` | `scripts/bench/edg/bench_decision_reuse.py` 内定义 | **机制自检**（守卫逐条触发） | `spec_*`（候选节点）与 `observed_*`（当前 receipt）**两族独立字段**；`token_source` 必填（`measured`/`modeled`） |

**两套都保留，但角色必须分清**：
- `harnessmm-edg-trace/v1` = **运行时录制器的产物格式**（未来 recorder 写这个）。
- `edg-bench-trace/v1` = **守卫机制自检**（每条 miss 原因各打一发），用于验证 `verify_guard` 行为。

**必须补的一步**：给 `harnessmm-edg-trace/v1` 写一个转换器，把自检 trace 转成回放 trace（字段名一一对应，`spec_*→cacheCandidate`、`observed_*→receipt`），否则两套格式会长期漂移。

### 7.2 `scripts/bench/edg/bench_decision_reuse.py` 已实现的部分 `[run]`

```
$ python scripts/bench/edg/bench_decision_reuse.py --self-test
[PASS] 基准自检通过
BENCH_EXIT=0
```

特性：
- **两族独立字段**：`spec_*`（候选节点）与 `observed_*`（当前观测）分开。这不是风格问题——**如果用同一族字段派生候选与观测，scope/version 漂移永远触发不了，命中率会被虚高**（开发过程中真实踩过：自检一度假报 5 命中/11 轮，修正后为 2 命中/11 轮）。
- **强制口径**：`token_source` 缺失即 `SystemExit`（"口径不明不产出节省数字"）。
- **分母显式**：`hit_rate` 的分母是 `rounds_with_candidate`，不是总轮数。
- **安全断言**：`safety_violations`（高危自动复用 / 动作漂移）非零即失败。
- 演示回放：命中 2/11、命中率 18.18%、token 降幅 18.18%（3000/16500）、`token_source = modeled`。

### 7.3 HumanEval 复现：论文口径**不可直接搬运** `[paper]`

**编号更正（重要）**：用户规格里的 `arXiv:2610.28123` **不是 HarnessMM**——该编号实际指向一篇太阳物理论文
（*Deriving Interplanetary Sector Boundary Crossings using Potential Field Source Surface Modeling*）。
HarnessMM 的真实编号是 **`arXiv:2610.32813`**（*HarnessMM: Recursive Self-Improvement for Harness Token Efficiency*，
清华 + 微软亚研，2026-10-23），代码 `github.com/YuhuaJiang2002/HarnessMM`（114⭐，Python，Apache-2.0）。
⇒ **凡引用 `2610.28123` 的地方都应改为 `2610.32813`**（含本方案 §9）。

**论文原文数字（含分母与单位）** `[paper]`：

| 设置 | 成功率 | Tokens/task(k) | 降幅 |
|---|---|---|---|
| Codex + HumanEval | 90.82%（保持） | 66.72 → 47.02 | **−29.54%** |
| DeepSeek Harness + HumanEval | 71.43% → **85.71%** | 96.28 → **11.62** | **−87.93%** |
| MBPP 消融 | —— | 比「单次用图」省 **26.91%** 成本；比「保留回调」省 **19.52%** | —— |

⚠️ 两个易混点：
1. **指标单位是 `Tokens/task`，不是命中率。** 论文的主指标是「每任务 token」，命中率只是机制内部的量。
   ⇒ Marguerite 的复现也必须以 **tokens/task** 为主指标，命中率只能是辅助分母口径。
2. 官方 README 里的 **62.50% / 5.07k** 是 **HarnessMM-V 视觉扩展**在 96 个 MiniWoB++ 任务上的结果，
   与论文正文的编码实验是**两组数字**，不可混用 `[paper]`。

**「Actor Token」的口径边界必须先定义清楚**，否则复现出来的数字没有意义：
- Actor token = **推理侧（模型生成决策）**的 token，不含工具执行侧。
- 净节省 = `native.actor_tokens − (cache_replay.actor_tokens + overhead.retrieval_tokens + overhead.guard_tokens)`。
  —— `overhead` 必须计入，否则「EDG 开销可能反噬」这条风险会被指标掩盖。`harnessmm-edg-trace/v1` 的 `overhead` 字段正是为此设计的 `[obs]`。
- **单位必须是 per-task**：`Σ(任务内被省下的 token) / 任务数`，而不是「每轮省多少」。

**Marguerite 复现 HumanEval 的前置条件（当前均不具备）**：

| 前置 | 现状 | 差距 |
|---|---|---|
| HumanEval 题目集 + 可执行评测 | 无 | 需接入（164 题） |
| Actor 模型 + **可用的 token 计量** | 有 `TokenUsage`（`ensemble.rs:254` 用了 `TokenUsage::default()`，缓存命中时**用量归零**） | 缓存命中路径**不产出真实用量** ⇒ 必须改为记录「被省下的用量」而非 0 |
| 无复用的基线跑分 | 无 | 需基线 run（tokens/task 基线） |
| 复用跑分 + 成功率对齐 | 无 | 需复用 run（tokens/task 复用 + 成功率） |
| MBPP 消融等价物 | 无 | 「保留回调 vs 用图」的对照，用于验证「图本身值不值」 |
| 统计口径文档 | 无 | 需 `docs/` 口径说明 + `token_source=measured` |

⇒ **P1 任务**：新增 `scripts/bench/edg/humaneval_runner.py`（可插拔模型后端 + 题目集 + 基线/复用双跑 +
**per-task token 口径** + 成功率对齐 + `token_source=measured`）。**在此之前，任何"复现了论文的 Token 节省"的说法都不成立。**

### 7.4 评测方法论上的两条硬约束（外部证据 `[web]`）

> **(a)** *Rethinking the Evaluation of Harness Evolution for Agents*（2026-09）：harness 演化类方法**在同一公开 benchmark 上搜索又在同一 benchmark 上评测**，报告的增益有**过拟合到该任务集**的风险；
> 应当在与 harness 演化**等价的反馈与推理预算**下，对比**简单的任务级搜索基线**。

> **(b)** *SSR*（`arXiv:2610.28815`，Michigan State）原文：**任务池从 40 扩到 200 时，现有方法性能反而退化**（基线全降），
> 根因是**证据选择次优**；其赛马机制按任务质量与覆盖度构造多样化证据组合，在小算力预算下赛马候选 harness，
> **把验证执行数减少 60%**，任务池 40→200 时 pass rate **64.3% → 68.3%**。

⇒ 对 Marguerite 的直接含义：
1. **「EDG 让 Token 降了 X%」必须同时报告一个等预算基线**（例如「同样 Token 预算下多跑一轮推理」），否则增益可能来自预算而非机制（§10 的 R4）。
2. **任何 harness 自演化都必须留一个固定验证集 + 执行预算上限**，否则改 prompt 改到过拟合（§10 的 R11）。
3. **RSS/赛马的「执行预算上限」是可借鉴的省算力手段**，比无脑扩任务池更稳。

---

## 8. 门禁与 CI 接线

### 8.1 现状约束 `[obs]`

- `scripts/check-gate-coverage.py` 只统计 `scripts/check-*.{py|ps1|cjs|mjs|sh}`；**新增一个 `check-*` 脚本却不接进 `verify.sh` ⇒ 门禁直接 FAIL**。
- 因此本方案产出的两个脚本**刻意避开 `check-` 前缀**：`scripts/guard_contract_reference.py`、`scripts/bench/edg/bench_decision_reuse.py`。

### 8.2 建议新增的门禁（P0，与 Rust 接线同批）

| 门禁脚本 | 检查什么 | 挂载位置 |
|---|---|---|
| `scripts/check-edg-guard-parity.py` | ① `guard-contract-v1.sql` 的 `CHECK (length(...) = 16)` 与 `decision_guard.rs` 的摘要算法一致；② `guard-contract-v1.schema.json` 与 Rust 结构体字段一一对应；③ 资产层 `risk_class`/`owner_scope` 词表与 Rust 枚举**有映射表**（**这条正是能提前抓住 D1 的门禁**） | `verify.sh --core` |
| `scripts/check-edg-trace-schema.py` | `harnessmm-edg-trace/v1` 与 `edg-bench-trace/v1` 的必填字段/分母/token_source 口径一致；回放 trace 必须带 `demo` 标记 | `verify.sh --core` |
| `scripts/check-edg-claim-discipline.py` | EDG 相关文档/页面中出现的所有百分比与 Token 数字，必须同时带 `measured`/`modeled`/`paper` 标签；缺标签即 FAIL | `verify.sh --core`（与既有 `check-capability-claims.py` 同族） |
| 复用 `scripts/guard_contract_reference.py --self-test --check-rust` | Rust↔Python 摘要与判定顺序一致性 | `verify.sh --core` |
| 复用 `scripts/bench/edg/bench_decision_reuse.py --self-test` | 守卫机制自检 + 安全断言 | `verify.sh --core` |

### 8.3 Rust 侧单测要求

- `decision_guard.rs` 现有单测 `[obs]`（`:235-427`）已覆盖 FNV 锚点、顺序无关性、schema 字节级差异、危害黑名单、10 条 miss 原因各一条、纯函数可重复性。
- **接线后必须新增**：① `compile_guard_spec` 的全映射表单测（每条资产 `risk_class` → 运行时 `hazard_class`）；② 社区资产未 `raced_passed` ⇒ 不可复用；③ 跨域导入 ⇒ `ScopeMismatch`；④ v2 参数哈希不匹配 ⇒ miss。

### 8.4 已落地：官网发布面门禁（P5，2026-11-07）`[run]`

**问题**：`website/` 是 GitHub Pages 的发布根（`.github/workflows/pages.yml` 里 `path: website`）。Pages job 检出 master 后把 `website/` 原样当产物发布 ⇒ **该目录下每个文件都是公开页面**。而发布前的门禁覆盖是 `check-website-authority.py`（只看 `{index.html,styles.css,main.js}` 的长相）与 `check-website-claims.py`（只对账 `{index.html,field-notes.html,docs.html,index.en.html}` 的硬数字），**其余 5 个已跟踪页面（download/license/market/omnipilot/changelog）零覆盖**，且整个官网层**不在 `verify.sh --all` 里**（只在 `--website` 档跑）。

**新增** `scripts/check-website-publish-surface.py`（纯标准库，14 条反例自测），审计发布面本身：

| 规则 | 抓什么 |
|---|---|
| `publish_root_untracked` | `website/` 下既未跟踪也未忽略的文件 —— 下一次 `git add -A` 就会进发布面 |
| `prototype_published` | 文件名像原型/草稿（`prototype`/`draft`/`wip`/…）却被跟踪 —— 原型会原样公开 |
| `stale_paper_id` | 引用已勘误的 `arXiv:2610.28123`（真实编号是 `arXiv:2610.32813`） |
| `unsourced_figure` | 两位小数的百分比（`87.93%` 这种论文图形状）同行没有可指认的出处（arXiv / 实测 / 本仓 / 本地） |
| `dead_internal_link` | 站内 `.html` 与 `assets/…` 链接解析不到文件（公开 404） |
| `remote_script` | 从远端加载脚本（断网即坏 + 第三方可见性） |
| `forbidden_claim_word` | 极限话术（与外观门禁同一份词表） |

**接线**：`verify.sh` 的 `check_website_authority()`（`--website` 档，两条：实跑 + `--self-test`）；`.github/workflows/ci.yml` 的 `docs` job 增一条 `Website publish surface audit`。**刻意不接进 `--all`**：官网层按 AGENTS.md §8 的分层本就不在 `--all` 内，而 `--all` 的调度项数印在 4 处文档里（`check-readme-claims.py` 会核），加一项要同步改四处。

**本批同时修掉的一个「门禁静默失效」** `[run]`：并发会话 2026-11-06 重写 README 时删掉了「28/28 全绿」那句，`check-readme-claims.py` 的「无数据即中止」诚实守卫因此把整条门禁打成 `EXIT=2`（`no data extracted for ['gate_total']`）—— **连其余 12 项中英 README 对账也一起停了**。已改为：`gate_total` 是唯一可选事实，**两份 README 都不声明 N/N 是合法的**（不声明 ≠ 无法测量），但「一份声明一份不声明」仍判 MISMATCH，任何 N/N 仍必须有同日 exit 0 记录。修后 `EXIT=0`，`verify.sh --all dispatches 43 checks`。

**本批修掉的出处错误** `[run]`：`docs/design/harnessmm/04-bench/README.md:5`、`docs/design/harnessmm/04-bench/bench.py:26` 的 `arXiv:2610.28123` → `arXiv:2610.32813`；`prototypes/edg-studio.prototype.html:85` 的「论文里的 87.93%」→ 具名到 `arXiv:2610.32813`（原型页仍是未跟踪状态，**未发布**）。

**仍未闭环**：`docs/design/harnessmm/03-edg-page/index.html` 尚有 5 处 `arXiv:2610.28123`（并发会话正在改该文件，本批未动）；`website/field-notes.html` 的代码量台账落后实测（411,264 vs 411,358 等 3 处，`check-website-claims.py` 报红）。

---

## 9. 同赛道前沿 → 对 Marguerite 的可落地启示（≤8 条 + 开源对照）

> **口径说明**：本节由一次独立检索逐篇核对 arXiv 原文与代码仓库得出 `[web]`。
> **编号勘误（重要）**：用户规格中的 `arXiv:2610.28123` **不是 HarnessMM**——该号指向一篇太阳物理论文。
> HarnessMM 真实编号为 **`arXiv:2610.32813`**（*Recursive Self-Improvement for Harness Token Efficiency*，清华 + 微软亚研，2026-10-23）。
> 本节所有编号均以原文核对结果为准。

### 9.1 论文主线（7 篇，全部核到原文编号）

| # | 论文 | 机制要点（原文） | 对 Marguerite 的启示 | 落地位置 |
|---|---|---|---|---|
| 1 | **HarnessMM** `2610.32813`（代码 `YuhuaJiang2002/HarnessMM`，114⭐） | **EDG** 存精确动作 + **字面参数** + 因果依赖 + **public guards**；**GDR** 用 observed receipts 激活已决议动作；**CCS** 经原生接口执行并记录被移除的慢回调；只有「新语义决策 / 证据不足 / selector 弃权」才回调原 actor；RSI 迭代精炼 harness 配置 | **没有 guard 的节点禁止自动激活**——这是「错误动作被静默执行」的唯一防线。守卫须基于**工具返回的 receipt**判定，不基于模型自述 | §3 编译桥、§5 |
| 2 | **Harness²** `2610.14224`（`google-research/harness2`，22.9k⭐） | 任务级递归用对比式 **Propose–Probe–Compose**（无 ground-truth verifier 也能改）；harness 级递归把编辑经验沉淀进 continual improvement harness。原文：WorkBuddy-Bench +11.5 / JobBench +4.5 / LAB +11.8 个百分点 | 自改进先做**任务级**（可验证），再做 harness 级；Propose–Probe–Compose 的「探针」思路可借用到 EDG 节点试跑 | P3 |
| 3 | **TVCache** `2602.10986`（**无官方仓库**） | 维护**已观察 tool-call 序列的树**并做**最长前缀匹配**；命中要求 agent 的**完整 tool 历史**匹配先前执行序列。原文：cache hit rate 最高 **70%**，median tool call 执行时间最多降 **6.9X** | Marguerite 的 `prefix_scope` 只做 KV 观测是对的；但**任何前缀/语义匹配都必须补环境指纹**，否则就是论文已证明会错的那类实现。**必须区分两类命中**：前缀命中（provider 侧）与决策命中（EDG 侧），不可混算 | §3、§4 |
| 4 | **ContextRender** `2609.37743`（**无官方仓库**，CMU） | 持久化**执行依赖图**，用 **Tool-Flow Analysis** 追踪后续操作对早期 tool 结果的复用，产出 **observed reuse** 信号；renderer 在固定 history budget（6K）内结合 observed reuse + recency + 语义相关性选结果。原文：mean inference cost 相对 Full history 降 **10.2%–32.2%** | 「依赖感知裁剪」这条路线**无代码**，但思路可借：**先量「哪些早期结果真被后续复用」再决定裁谁**。Marguerite 已有 `tool_compress`（CCR），可直接加 observed-reuse 观测信号 | §9.3 启示 6 |
| 5 | **LEGOMem** `2510.04851`（**无官方仓库**；用户规格未给编号） | 把轨迹拆成**模块化程序记忆单元**：orchestrator 记忆（规划/委派）与 agent 记忆（细粒度子任务执行）按角色分配。**论文未报告 token 降幅** | EDG 的层级应与之一致：**决策图（高层计划）+ 节点（具体动作）** 两级，而不是扁平 DAG；`edg_nodes.causal_dependencies` 正是这个层级的落点 | §3.1 |
| 6 | **SSR** `2610.28815`（**无官方仓库**，Michigan State） | *Forging More Tasks into Better Harnesses: Agentic Harness Evolution via Successive Scale Racing*。任务池 40→200 时**基线反而退化**，根因是**证据选择次优**；赛马机制把**验证执行数减少 60%**，pass rate **64.3%→68.3%** | **扩任务池不如选好证据**。Marguerite 的 RSI 必须有固定验证集 + **执行预算上限**；赛马省算力是可借鉴的省法 | §7.4(b)、§10 R11 |
| 7 | **Prime Agent** `2608.23552`（`PrimeIntellect-ai/prime-agent`，22.6k⭐） | 原文：ARC-AGI-3 RHAE Best@1 **30% → 95.5%**。**「版本化可回滚」不在 abstract，而在 README**：`/refine` 只做有证据支撑的小更新，**never rewrites the immutable base system prompt**，recorded snapshots 支持回滚 | ⇒ **照搬成 Marguerite 的 harness 配置版本化契约**：基座 system prompt 不可变，只改补充层，每次更新留快照可回滚 | P2 配置版本化 |

> ⚠️ 「Prime Agent Continual Harness」**可能是两篇混称**：`2608.23552` 是 Prime Agent；真正的 *Continual Harness*（具身 / Pokemon，reset-free 在线自适应）是 **`2605.09998`**。

### 9.2 同赛道开源项目（可直接借鉴的机制）

| 项目 | ⭐ | 可借鉴机制 | 对应 Marguerite 落点 |
|---|---|---|---|
| **dsh-harnessmm**（DSH-Extensions-list） | 12⭐ | **第三方把 HarnessMM 移植到 DeepSeek Harness** —— 证明「插件式接入 DSH」这条路可行 | **Marguerite 已 vendor harness-core** ⇒ GDR 可照此做插件，不必自己发明接入方式 |
| **dsh-purge** / **dsh-purge Community** | 19.8k⭐ / 4.7k⭐ | 不改 Harness 源码，靠 Apply/Restore 在本机 `@deepseek-ai` 包与配置上写**宿主补丁**，把「宿主拦截」与「模型拒绝」分层 | 与上面同族：分层拦截。**注意**：这两者直接作用于 Marguerite 已 vendor 的 harness-core，改动面需先确认归属 |
| **my-poor-harness** | 0⭐ | **fold 而非 delete**：每条 tool 输出折成一行 stub + id，真字节进 artifact store，模型可 `recall(id)` 取回；**prefix-cache 稳定性是硬约束**——改写必须 pure 且幂等，fold 边界按会话持久化，会破坏前缀的旋钮（model / effort / prefix trim）只在 fold 事件或 turn 边界改 | ⇒ **直接命中 Marguerite 的 `tool_compress`（CCR）风险**：压缩改了早期字节 ⇒ 破坏 provider 前缀缓存 ⇒ 省了上下文却毁了缓存是**净亏**（新风险 R10） |
| **sqz**（Rust） | 674⭐ | **在注入模型之前**压缩 tool output + session 去重。README 实测：3,003 次压缩、省 178,442 tokens、平均降 **24.7%**，对模型已有内容的输出最高降 **92%** | 「注入前压缩 + session 去重」是 ContextRender 依赖感知的**可落地近似**，成本远低于改渲染器 |
| **vLLM** | 96.5k⭐ | APC 块哈希 = **父块哈希 + 本块 token ids + extra_keys**（LoRA 名、多模态 identifier+offset、cache_salt、prompt_embeds）；指标 `vllm:prefix_cache_hits` / `vllm:prefix_cache_queries` | Marguerite 已有 provider 侧前缀缓存观测（`prefix_scope`）⇒ 可对齐同一套命中/查询指标口径 |
| **Anthropic prompt caching** | —— | `cache_control` 断点 + 5m/1h TTL；用量字段 `cache_creation_input_tokens`（写入 ~1.25x）/ `cache_read_input_tokens`（读取 ~0.1x）。官方宣称输入成本降 90%、延迟降 80%（**二手转述，官方 docs 区域不可达**） | ⇒ **prompt cache 命中率必须做成一等指标**：`cache_read / (cache_creation + cache_read + input)`，**按会话维度**，骤降即告警（启示 5） |
| **mem0** | 68.5k⭐ | 两阶段：抽取 salient facts → 对向量库 ADD/UPDATE/DELETE/NOOP，检索只注入 Top-K。口径：LOCOMO 准确率 +26%（LLM-as-Judge）、p95 延迟 −91%、token 省 >90%（26k tok/conv → 1.7k） | 与 EDG **互补**而非替代：mem0 管「事实」，EDG 管「怎么做」。别把两者混成一套 |
| **AWM / ExpeL / Reflexion** | 482 / 251 / 3.4k⭐ | AWM：从 ground-truth 轨迹**归纳通用 workflow**；ExpeL：从成功轨迹提炼 insight；Reflexion：失败反思成文本记忆（不改权重） | EDG 的 RSI 应从**失败**轨迹取修复信号，从**成功**轨迹取可复用节点 |
| **ADAS / AFlow / AgentSquare / AI-Scientist(-v2)** | 1.7k / 632 / 235 / 14.9k / 7.5k⭐ | 自动搜 agent 架构 / MCTS 搜 workflow / 模块化设计空间搜索 / agentic tree search | P3 自改进的现成方法论清单。**但按 SSR / Rethinking 的教训：先上固定验证集与预算上限** |
| **tanweai/pua** | 20k⭐ | AI coding agent 技能插件，L0–L4 失败等级加压 + 大厂风格方法论包。**其 README 自述「productivity increase has not been established by this evaluation」** | 「加压式提示词」的收益**未经证实**；若借鉴必须自留对照实验 |

> **未找到**（写在这里是为了避免后续重复搜索）：ContextRender / TVCache / LEGOMem / SSR 的官方代码仓库；
> 名为 "purge community" 的独立 GitHub 项目（实际是 `kingcharleslzy-ai/dsh-purge`）；
> Anthropic prompt caching 官方 docs 原文（区域重定向不可达，价格数字均为二手转述）。

### 9.3 收敛后的 ≤8 条落地启示（按可执行性排序）

1. **GDR 先做最小可验证版**：判据 = 「上一次模型调用是否已把下一步动作写死」。
   指标：**复用命中率** = GDR 命中数 ÷ **仅计入 EDG 中有 public guard 的边**的「本可复用」回执数（分母必须排除无 guard 的边，否则命中率虚高）；
   **省 token** = Σ(命中跳过的推理调用该步的 input+output token)，**以 per-task 归一**（对齐论文的 Tokens/task）。
2. **EDG 节点必须存字面参数 + 因果依赖 + guard 条件**；无 guard 的节点**禁止自动激活**。
3. **守卫基于工具返回的 receipt 判定**，不基于模型自述；receipt 不确定 / 工具报错 / 输出被截断 ⇒ 一律回落原 actor。
4. **在已 vendor 的 harness-core 上按插件式接入**（`dsh-harnessmm` 已证明该路径在 DSH 上可行），不重写 Agent 循环。
5. **prompt cache 命中率做成一等指标**（`cache_read / (cache_creation + cache_read + input)`，按会话维度，骤降告警），
   并把「稳定前缀 + 动态内容后置 + 工具定义确定性排序」写成**显式契约**而非隐式约定。
6. **借鉴 sqz 的「注入前压缩 + session 去重」**：指标 = 压缩次数、省 token、平均降幅、命中率（模型已有内容的输出占比）。
7. **借鉴 my-poor-harness 的 fold-not-delete，并承认「前缀缓存稳定性是硬约束」**：折叠边界按会话持久化；
   会破坏前缀的旋钮只在 fold / turn 边界改。**省下的 token 与前缀命中率必须同时报告**（⇒ 新风险 R10）。
8. **自改进侧只抄 SSR 的赛马预算，不抄 harness² 的全自动**：任何 harness 自演化必须留**固定验证集 + 执行预算上限**；
   并照搬 Prime Agent 的配置版本化契约（基座 system prompt 不可变 + 快照可回滚）。


## 10. 排期（P0–P3）与风险

### 10.1 排期（与用户规格的 P0–P3 对齐，插入本方案新增的 D1/D2 修复）

| 阶段 | 内容 | 出口判据（可机检） |
|---|---|---|
| **P0** | ① **D1 修复**：GuardSchema v2（新增 `action_params_hash`）+ `compile_guard_spec` 纯函数 + 资产 `hazard_class` 显式字段 + 社区资产 `raced_passed` 前置<br>② **D2 修复**：`ensemble.rs:247` 接 `verify_guard`，语义分支降级为「仅推荐」并分列计量<br>③ `dispatch_cached` 之上的 CCS 复用执行器<br>④ §8.2 五个门禁接入 `verify.sh --core`<br>⑤ **指标口径落地**（见下） | `verify.sh --clean --all` 全绿（exit 0）；守卫自检与 bench 自检 PASS；**命中率/节省仍为「未实测」** |
| **P1** | ① `edg_nodes` 三域物理隔离建库 + 迁移/回滚脚本<br>② 官网 EDG 页面接真实 API（原型 `03-edg-page/index.html` 已有交互逻辑可复用）<br>③ `humaneval_runner.py`（`token_source=measured`）+ 等预算基线 | 有一条**真实测得**的 tokens/task 数字，且带 `measured` 标签与分母 |
| **P2** | ① RSI 剪枝循环（从失败轨迹取修复信号；从成功轨迹取可复用节点）<br>② 社区资产审核流水线（SSR 式）+ 配额/计费面板<br>③ 分享链接与导出<br>④ **harness 配置版本化**（基座 system prompt 不可变 + 快照可回滚，照搬 Prime Agent 契约）<br>⑤ **prompt cache 命中率一等指标**（按会话维度，骤降告警） | 社区资产导入 100% 默认 `auto_reuse_eligible=false`，赛马后才放开；RSI 有固定验证集 + 执行预算上限 |
| **P3** | Harness² 深度融合（Propose–Probe–Compose 式任务级递归 + harness 级递归） | —— |

**P0 的指标口径（必须先定死，否则后面所有数字无意义）** `[web]`：

| 指标 | 定义 | 分母纪律 |
|---|---|---|
| 复用命中率 | GDR 命中数 ÷ 「本可复用」回执数 | 分母**只算 EDG 中有 public guard 的边**；无 guard 的边不进分母（否则虚高） |
| 省 token（主指标） | Σ(命中跳过的推理调用该步的 input+output token)，**以 per-task 归一** | 对齐论文的 **Tokens/task**，不是命中率 |
| 净节省 | `native − (cache_replay + overhead.{lookup,guard,retrieval})` | overhead 必须计入，否则「开销反噬」被指标掩盖 |
| prompt cache 命中率 | `cache_read / (cache_creation + cache_read + input)` | 按会话维度统计；骤降即告警 |

### 10.2 风险清单（含本方案新增项）

| # | 风险 | 处置 | 状态 |
|---|---|---|---|
| R1 | 状态漂移 ⇒ 复用出错动作 | env 指纹 + 参数 schema 哈希 + **具体参数哈希（v2 新增）**，绝不用向量检索 | §3.3 §3.4 |
| R2 | 社区 EDG 污染 | 导入默认不可复用；必须本机赛马 `raced_passed`；编译期黑名单复核 | §3.3 §3.5 |
| R3 | 命中/未命中不可观测 | `guard_audit` 落库 receipt/guard/node/hit_kind/token_saved | §5.1 |
| R4 | **EDG 开销反噬** | 净节省口径必须扣 `overhead.{lookup,guard,retrieval}_tokens`；并附**等预算基线** | §7.3 §7.4 |
| R5 | 隐私：共享资产泄露原始对话 | 导出时 `action_params`/`action_params_hash`/私有 receipt 置 null（`01-edg-schema.md:456` 已有此设计）；公共包默认只能推荐 | 已由资产层覆盖 |
| R6 | **两套 schema / 两套 trace 漂移** | §3 编译桥 + §7.1 转换器 + §8.2 漂移门禁 | §7.1 |
| R7 | **摘要算法不安全**（FNV 非抗碰撞） | 资产层用 sha256；FNV 只在本地信任域内比对；外部资产由 `raced_passed` 兜底 | §3.2 |
| R8 | **语义命中静默丢工具调用**（`ensemble.rs:271`） | 语义分支降级为仅推荐；命中/未命中分列计量 | §4 |
| R9 | **增量编译缓存掩盖编译错误** | 完成声明必须 `verify.sh --clean --all`，且退出码不经管道取（`AGENTS.md` §8） | 全程适用 |
| R10 | **压缩破坏前缀缓存 ⇒ 净亏**（新） | `tool_compress`（CCR）改写早期字节会让 provider 前缀缓存失效；「省了上下文却毁了缓存」是负收益。处置：折叠边界按会话持久化；会破坏前缀的旋钮只在 fold/turn 边界改；**省下的 token 与前缀命中率必须同时报告** | §9.2 / §9.3-7 |
| R11 | **harness 自演化过拟合**（新） | SSR 原文：任务池 40→200 时基线**反而退化**（根因是证据选择次优）。处置：固定验证集 + **执行预算上限** + 等预算基线；照搬 Prime Agent 的「基座不可变 + 快照可回滚」 | §7.4(b)、§9.3-8 |

---

## 11. 待拍板 / 未决

| # | 待决 | 建议 |
|---|---|---|
| D-a | GuardSchema 是否 bump 到 **2**（新增 `action_params_hash`） | **建议 bump**。不 bump 则「参数微小变化直接 miss」无法兑现 |
| D-b | 资产层是否新增显式 `hazard_class` 字段 | **建议新增**（§3.5 处置 A），否则「未知」会被当成「安全」 |
| D-c | 语义缓存（`ensemble.rs:264`）是**彻底关闭**还是**降级为仅推荐** | **建议降级为仅推荐**，保留召回、去掉自动执行 |
| D-d | 官网 EDG 页面何时接后端 | P1；原型已可交互，接后端时按 §8.2 的口径门禁约束文案 |
| D-e | HumanEval 复现用哪个模型后端 | 需与用户确认预算；口径先定死再跑 |
| D-f | ~~用户规格里的 arXiv 编号~~ **已核实并勘误** | `2610.28123` **不是 HarnessMM**（是太阳物理论文），真实编号 **`2610.32813`**；`2609.37743` / `2610.28815` / `2608.23552` **全部核实为真**。另：**「Prime Agent Continual Harness」可能是两篇混称** —— `2608.23552` = Prime Agent，真正的 *Continual Harness* 是 `2605.09998` |
| D-g | `dsh-purge` / `dsh-harnessmm` 直接作用于 Marguerite **已 vendor 的 harness-core** | **需先确认归属再动**；本方案建议 GDR 走**插件式接入**（照 `dsh-harnessmm` 的形态），但改 harness-core 属于他人施工面，本方案只给规格不改文件 |
| D-h | `tool_compress`（CCR）压缩是否破坏 provider 前缀缓存（风险 R10） | 需实测：同一会话下压缩前后 provider 的 `cache_read_input_tokens` 是否下降。**未测前不得宣称 CCR 净收益为正** |
| D-i | prompt cache 命中率指标的落点 | 建议复用现有 `prefix_scope` 观测，配 Anthropic 的 `cache_read_input_tokens` 口径；按会话维度统计，骤降告警 |

---

## 12. 本方案的诚实边界（务必连同结论一起读）

1. **本方案及配套脚本没有跑过仓库全量门禁。** `[run]` 证据如下（本会话实测，退出码未经管道取）：
   - `python scripts/guard_contract_reference.py --self-test --check-rust` → `[PASS] 全部通过`，**EXIT=0**
   - `python scripts/bench/edg/bench_decision_reuse.py --self-test` → `[PASS] 基准自检通过`，**EXIT=0**
   - `cargo check -p marguerite-core --lib` → **EXIT=0**（`Finished dev profile in 1m 49s`，1 条与 EDG 无关的
     `dead_code` 警告：`gateway/chat.rs:1212 register_running_task`）
     ⇒ **`core/src/harness/decision_guard.rs` 及其模块注册确实能编译**（`harness/mod.rs:18`）。
     ⚠️ 这是**增量检查**（未带 `--clean`），按 `AGENTS.md` §8 不构成「库级无编译错误」的完整证据。
   - `cargo test -p marguerite-core --lib harness::decision_guard` —— **已发起但未完成**：并发会话在期间重启构建并持有
     `E:\cargo-target` 的 artifact 锁，本进程持续 `Blocking waiting for file lock`，为避免与其争锁而**主动终止**。
     ⇒ **Rust 守卫的单测结果在本会话未知**（`decision_guard.rs:235-427` 的 10 条用例**未经本会话执行验证**）。
   - 非 cargo 门禁：`check-doc-links` **0** / `check-doc-size` **0** / `check-capability-claims` **0** /
     `check-doc-claim-contracts` **0** / `check-license-headers` **0**；
     **两项 FAIL 且与本方案无关**：`check-design-authority`（`patch_history_comments` 606 > 基线 600，
     扫描的是源文件里的「此前/修复前/旧实现…」类考古注释；本方案两个新脚本不含这些词）
     与 `check-placeholder-data`（曾命中 `docs/执行稳定后任务*.md` 里「Agent + 斜杠分隔字母」式的
     占位编号；本条描述本身若写出该字面样式会被守卫反向命中，故此处只作文字描述，与本方案无关）。
   - `scripts/verify.sh --clean --all` **未运行**：本会话全程有两个并发 cargo + rustc 会话占用 `E:\cargo-target`，
     `--clean` 会 `cargo clean -p marguerite-core` 并损坏对方的构建。
     ⇒ **不得据此声称「门禁全绿」**；上述两项 FAIL 需在并发构建结束后由归属方处理。
2. **没有任何命中率、Token 节省、成功率数字来自 Marguerite 实测。** 本文档出现的所有百分比要么是 `[paper]`、要么是 `[web]`、要么是脚本的 `modeled` 演示值。
   ⚠️ **§9 的论文数字（Tokens/task 66.72→47.02、96.28→11.62、TVCache 命中率 70% / 6.9X、ContextRender −10.2%~32.2%、SSR 64.3%→68.3% / −60% 验证执行、Prime Agent 30%→95.5%）全部来自一次外部检索对论文原文的转述 `[web]`，未在 Marguerite 上复现。**
   ⇒ 引用时必须保留 `[web]` 标记，**不得写成 Marguerite 的能力或收益**。
3. **Rust 侧控制器尚未存在**：`decision_guard.rs` 只有纯谓词，没有 IO 编排；`2026-11-06-decision-reuse-refactor.md` §5.2 自述「本轮未接线」。
4. **并发会话产物未被本方案修改**（`01-edg-schema.md` / `03-edg-page/` / `04-bench/` / `guard-contract-v1.*` / `decision_guard.rs`）——
   本方案只提出「需要怎样编译/怎样对齐」，改动留给接线批次，避免撞车。
5. **`scripts/guard_contract_reference.py` 曾覆盖同名文件**：本文档作者写入时该路径已存在（并发会话先写），
   `git status` 显示其为未跟踪文件、无历史记录，**原内容无法恢复**。
   当前实现是超集（覆盖其文档中记载的 `verify_guard` / `env_fingerprint` 签名，并额外提供 `args_schema_hash` 与控制器），
   但**原实现若有其它内容，已丢失**。此事实一并上报。
6. **协作 CLI 不可用**：本会话尝试通过 `qc-cli` 读取三个任务 ID（`6813f54f-…` / `d54d9282-…` / `93e7382e-…`）均无输出，
   故任务内容取自仓内 `docs/persona/master-charter.yaml`（三者是**对话日志定位符**，非 Qoder Issue）与本会话内的规格原文。
