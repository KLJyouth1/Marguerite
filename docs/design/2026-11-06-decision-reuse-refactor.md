# Marguerite 决策复用层 · 重构评估报告（HarnessMM 启示落地）

> 设计台账：2026-11-06 · Marguerite v0.2.22 · 轨道=**重构** · 关键决策 **9** 项 · 未知区 **7** 项 · 独立评审 **通过 5 / 存疑 3 已回修 / 证据不足 1 已补原文（见 §14）**
> 审计材料：`core/src/agent/{bloom_cache,prefix_scope,tool_cache,capability_bench}.rs`、`core/src/context/{compaction,compact_state,middle_truncate,spool}.rs`、`core/src/model/prompt_cache_audit.rs`、`core/src/harness/mod.rs`、`core/src/gateway/methods.rs`（只读侦察，2026-11-06）；外部证据见 [前沿核查报告](../../artifacts/research/harnessmm-frontier-scan-2026-11-06.md)
> 定位：**Agent Harness（运行时宿主）**，不是语言框架。本报告只处理运行时层的拦截、状态与验证。

---

## 0. 执行摘要（先给判断，不绕弯）

用户材料提议「新建 EDG 决策图库 + HarnessMM Controller + 官网社区资产 + 配额计费后台」。**逐条核查后，本轮否定该形态，改为复用收口**，理由三条：

1. **论文是真的，但结论被放大了**。HarnessMM（清华 + MSRA，2026-10-23 预印本）的 87.93% 只在 DeepSeek Harness × HumanEval 一格成立；Codex 同基准 29.54%，MBPP × Codex 成功率反而 91.83%→90.66%。论文自述 token ≠ 美元 ≠ 运行时间，且 certificate **不证明语义正确**。
2. **赛道主力收益在上下文布局，不在决策图**。Pi / Reasonix / Strands 靠 append-only 字节级前缀稳定 + 大对象外置 + 分档，**项目自报 / 媒体转述（等级 B、本仓未实测）** 达到 99.8%+ 命中 / −28%~−80% 成本，且高度依赖 DeepSeek 的字节级前缀缓存特性、换供应商不可直接外推；决策复用是互补的第二条。
3. **Marguerite 不需要「从零建」**。`BloomDecisionCache`、`stable_prefix_key`、`tool_cache`、`prompt_cache_audit`、`capability_bench` 已把三块机制分别落地；`harness/mod.rs` 开篇就写着「复用既有模块，不另起一套平行体系」。再建一个平行 `decision_cache.rs` 就是**双实现漂移**（项目内经验证据：本仓历史缺陷记录，非知识库条目，见 §14）。

> **收益前提检验（独立评审回修）**：以上论证只回答了「新建 vs 复用」的**形态**，没有回答「要不要做」。本仓部署拓扑是单机桌面 + 回环网关，而支撑决策复用收益的外部证据场景全不匹配（HarnessMM 是 98/257 任务批量基准，TVCache 是 RL 后训练并行 rollout）。知识库 `Result Memoization / Reuse · 何时不用` 明写「命中率低的场景维护成本大于收益」、`Prefix-Stable Context` 明写「自托管且推理栈无前缀复用时收益为零」。**门槛**：先用 `capability_bench` 或合成轨迹实测一次 `BloomDecisionCache` 的真实命中率；低于阈值则不启动守卫契约，本轮产物降级为「契约草案」。本轮**未做该实测**，因此收益前提属于 §12 未知区第 7 项。

**本轮实际动作（P0）**：给现有决策缓存加一层**可校验的守卫契约**（GuardContract v1）、把已存在但「尚未接线」的 `prompt_cache_audit` 列入接线方案、统一命中口径三分、用合成 Benchmark 数 callback bypass。P1–P3（社区资产 / 配额计费 / 在线 RSI）判为**架构冲突或需用户拍板**，本轮不实施（§10）。

---

## 1. 现状映射表（重构轨第 2 步）

| 维度 | 现状实现（只读侦察所得） | 备注 |
|---|---|---|
| **E 执行循环** | `agent/runtime.rs` + `agent/stream_loop.rs`；`detect_doom_loop` / `DOOM_LOOP_THRESHOLD`（连续相同工具名 + 参数指纹打断）；`turn_budget.rs` / `budget_policy.rs` / `energy_budget.rs`（轮数、token、超时三道保险） | 已有「防跑飞」，但**无「回调绕过」的显式计数** |
| **T 工具注册** | `agent/tool_cache.rs`：`(tool,args)` 哈希键、TTL、FIFO 驱逐、命中率可观测；**明确「非幂等工具（写/发/删/建）与失败结果不入缓存」**；`tool_catalog.rs` / `tool_schema.rs` / `tool_compress.rs` | 材料里「高危工具黑白名单」**已实现**，不用重做 |
| **C 上下文管理** | `context/{compaction,compact_state,middle_truncate,optimize,spool,continuity,handoff}.rs`；`middle_truncate` = head 20k + tail 4k 近因截断；`prefix_scope.rs::stable_prefix_key` = **仅 System 段参与、volatile 排除、逐字节稳定**；`model/prompt_layout.rs` 固定顺序装配；`model/prompt_cache_audit.rs` = 分段快照诊断 | ⚠️ `prompt_cache_audit.rs` **自述「尚未接线」**：只提供诊断纯函数，运行时不参与装配，且不提供假开关 |
| **S 状态存储** | `agent/bloom_cache.rs`：`BloomDecisionCache`（意图哈希 + 原文逐字节复核 + TTL + FIFO 驱逐）、`DecisionCacheStats{hits,misses,saved_prompt_tokens}`、`SnapshotCache`、`BloomParallelPrefix`；`harness/ledger.rs` / `governance/decisions.rs` / `router/decision_log.rs`；`gateway/methods.rs` 已有 RPC `code.reuse.decisions` / `router.decision` | ⚠️ `CachedDecision` 只有 `{expires_at_ms, intent, decision}`，**无环境指纹 / 工具版本 / 参数 schema / 隔离域 / 置信度 / 失败兜底** |
| **L 生命周期钩子** | `harness/hooks.rs`：`HookRunner` + `HookPhase::{PreToolCall, PreSubagent, PostSubagent}`、`register_fn`、`HookDecision::Abort`；`Harness::new` 自动注册 `workspace_guard`；`harness/trust.rs`（trust_gate / budget_gate） | **CCS 回调替换的真实挂点已存在**，无需虚构 API |
| **V 评估接口** | `agent/capability_bench.rs`（60 条离线确定性用例，自述「不是真实模型基准」）；`harness/eval.rs`（eval_suite / AccelerationReport）；`harness/meta.rs`（candidate 评估 / PromotionVerdict / VersionSnapshot）；`gateway/prompt_experiment.rs`；`scripts/check-*-claims.py` 系列门禁 | 缺少面向「决策复用」的独立验证：没有 callback bypass 计数、没有命中口径三分 |
| **范式 P** | 扩展方式 = 插件化（`harness/registry.rs`）；配置方式 = 声明式 + 命令式混合；部署拓扑 = **单机桌面 + 回环网关**（Web 端仅 127.0.0.1 托管，不开放公网）；编排模式 = 中心化 | 与材料设想的多租户 SaaS 运营后台**不兼容** |
| **模型组合现状** | `model/ensemble.rs` 接了 `SemanticIntentCache`（阈值 0.8，命中**明确标记为 semantic-cache，不冒充精确命中**）；`model/router.rs` / `harness/routing.rs`（Balanced / QualityFirst / CostFirst）；`orchestration/mod.rs` 同时注入 `BloomDecisionCache` + `SemanticIntentCache` | 语义缓存只用于集成/路由层，未见于工具执行路径；边界写得比材料严谨 |
| **框架外现状** | `docs/design/session-asset-architecture.md`：状态「**设计稿，未验证；全部目标表均为规划中 / 未落地**」；`docs/design/market-and-share-ui-spec.md`、`publish-and-fork-sequence.md` 同为设计稿 | ⚠️ 材料 3.2/3.3 的「5 大类资产分享 + 配额计费后台」与这份权威设计稿**正面冲突**。**独立评审回修（证据不足项补原文）**：该文件 §1 逐字写「官网只消费公开投影；不据此新增公开页面，也不把静态 JSON 当成有登录、支付或订单能力的后端」与「『规划中 / 未落地』表示没有同名生产表、目标服务或目标 RPC；不得把本文当成上线说明」。原文路径：`docs/design/session-asset-architecture.md`（本仓内文件，评审包未附，故原判为「证据不足」，现补引原文） |

---

## 2. 缺口清单（重构轨第 3 步）

| # | 缺口 | 定级 | 判据来源 | 证据 |
|---|---|---|---|---|
| 1 | 决策复用缺**环境/版本/schema 守卫**：`CachedDecision` 无环境指纹、工具版本、参数 schema 哈希、隔离域、置信度 | **风险** | 生产级 C 层「失效条件必须先于缓存实现」；HarnessMM GDR；TVCache 最长前缀；vCache 可验证语义缓存 | `bloom_cache.rs:154–169` |
| 2 | `prompt_cache_audit.rs` 诊断能力**未接线**，前缀重写没有失效预算记账 | **优化（高收益）** | 生产级 C 层「重写动作要记账」；Pi/Reasonix/Strands 实证 | `prompt_cache_audit.rs` 头部自述 |
| 3 | `middle_truncate` 近因截断会漏掉「早期结果在晚期被复用」；无 observed-reuse 信号 | **优化** | ContextRender 2609.37743 | `context/middle_truncate.rs` |
| 4 | 三套统计口径（`DecisionCacheStats` / `ToolCacheStats` / `prefix_hits`）互不统一，且**无 callback bypass 计数** | **风险**（V 层） | 论文 fast–slow substitution paradox；生产级横切「缓存命中率/命中 token 占比」 | 三处 stats 结构 |
| 5 | 无「精确命中 / 语义命中 / 回调绕过」三态口径，容易被误当成同一指标对外宣称 | **风险** | 论文「certificate 不证明语义正确」；官网 `check-website-claims.py` | 全仓无该分类 |
| 6 | RSI 若按材料做成在线后台自改进，会与论文离线训练/验证/测试分离不符，且自身计费 | **风险**（待拍板） | SoL-Pi 公开报道；HarnessMM §RSI | 材料 §3.1.2 |
| 7 | 官网社区资产 + 配额/计费/营销面板缺后端支撑 | **阻断**（架构冲突） | `session-asset-architecture.md` 硬边界；P 部署拓扑 | 设计稿 §1 |
| 8 | 87.93% 若进官网文案 = 条件性数字通用化 | **阻断**（合规） | `check-website-claims.py` | 核查报告 §1.1 |

> 「成本浪费」档本轮**未发现**：`model/router.rs` 已有分档，`energy_budget.rs` 已有降级，不存在明显「用大炮打蚊子」的新增错配。

---

## 3. 优先级与方案（重构决策卡，重构轨第 4 步）

- **改什么**（按定级排序）：#8、#7（先裁决，不实施）→ #1、#4、#5（本轮落地）→ #2、#3（本轮给接线规格，代码改动留给下一轮，避免一次性动 `context/*` 共享文件）→ #6（需拍板）。
- **不改什么（克制）**：
  - 不新建平行 `decision_cache.rs` / `edg_store.rs` —— 复用 `BloomDecisionCache`，只在 `harness/` 加**纯契约层**（不存、不查缓存）。
  - 不改 `tool_cache.rs` 的幂等判定 —— 它已经正确。
  - 不改 `prefix_scope.rs` 的稳定前缀键 —— 它已经是字节级且排除 volatile。
  - 不改 `website/index.html` 主站导航 / 能力区 —— `_verify.cjs` 有 15 项 nav、15 项 sec-take、9 张 bento 的硬断言，且静态站无后端。
  - 不把 `SemanticIntentCache` 挪去工具执行路径 —— 那才是真正会翻车的语义误复用。
- **迁移顺序**（每步可独立验证）：
  1. `GuardContract v1` 类型 + JSON Schema + SQLite DDL（纯数据，零运行时风险）
  2. `harness/decision_guard.rs` 守卫校验器（纯函数 + 单测，不改任何现有调用点）
  3. 网关侧 Python 对照实现（参考实现，**不接线**，避免双实现漂移）
  4. Benchmark（数 bypass，产出可复现口径）
  5. 官网原型页（独立文件，不进主站）
  6. **下一轮**才把 `verify_guard` 挂进 `HookRunner::PreToolCall` 并把 `prompt_cache_audit` 接进装配链路 —— 那一步才改变运行时行为，需要单独 RED→GREEN。
- **回滚点**：步骤 1–5 全是新增文件 + `harness/mod.rs` 一行声明，回滚 = 删除新增文件 / 撤回该行，**不动任何现有模块的既有行为**；步骤 6 才需要行为级回滚（关闭 hook 注册开关，默认 off）。

---

## 4. 范式 P 与经济性三视角（每份设计必答）

### 4.1 架构范式 P

| 子维度 | 决策 | 理由 |
|---|---|---|
| 扩展方式 | 插件化（增强层，非内核改写） | 对齐 SoL-Pi「挂在既有 Harness 之上」；`harness/mod.rs` 已有 `register_fn` 注入点 |
| 配置方式 | 声明式（GuardSpec 为 JSON/YAML 可序列化数据） | 守卫条件必须可审计、可版本化、可 diff，不能写死在代码里 |
| 部署拓扑 | **单机**（默认），隔离域按 `personal / org / community` 预留字段但**不启用跨机同步** | 本仓是桌面工作台 + 回环网关；多租户需先裁决后端 |
| 编排模式 | 中心化，守卫校验作为 `PreToolCall` 前置钩子 | 安检门不可被绕过（生产级 L 层） |

### 4.2 成本视角

- **任务-模型分派表**（单智能体形态 B：循环内多档，分档已存在，本轮不新增模型）：

| 步骤 | 档位 | 理由 | 成本/延迟预算 |
|---|---|---|---|
| 守卫匹配 / 指纹比对 | **确定性代码** | 答案集可枚举、可断言、无需理解 | 0 token，目标 1 ms 以内 |
| 意图分诊 / 工具选择 | 快速低价 LLM（现有 router 分档） | 需要语义理解但容错空间大 | 计入 `energy_budget` |
| 主推理 / 复杂编排 | 强力 LLM | 开放推理、跨步因果 | 受 `turn_budget` 约束 |
| 候选配置赛马（RSI/SSR） | 强力 LLM，但**离线** | 论文明确训练/验证/测试分离 | ⚠️ **赛马自身 token 必须计入预算**；SoL-Pi 94% 得分保留率说明有质量代价 |

- **升级链**：守卫不匹配 → 回退原生 LLM（**fail-closed**，不是 fail-open）；语义缓存命中但置信度 < 阈值 → 降级为「案例推荐」，禁止自动复用。
- **降级链**：某档模型不可用（限流/涨价）→ 沿用 `harness/routing.rs` 的 CostFirst 策略；**缓存不跨模型共享**（知识库 Cache-Aware Invalidation：换模型即失效事件）。
- **评估成本**：Benchmark 自身是离线合成轨迹，零 LLM 调用；但赛马类评估的 cost 计入预算（生产级「评估/验证步骤别成为预算外隐性支出」）。

### 4.3 缓存视角（本设计主战场）

| 必答项 | 结论 |
|---|---|
| 前缀是否字节稳定？ | **是**：`stable_prefix_key` 仅 System 段、`stable_prefix_text` 排除 volatile；`prompt_layout.rs` 固定顺序。已满足 |
| 序列化是否确定？ | 是（现有 `hash_text` + 逐字节复核）；GuardContract 新增字段一律用**定长十六进制摘要**，不引入时间戳/随机 id 进前缀 |
| 重写动作有没有失效预算？ | ❌ **缺**：`middle_truncate` 压缩、`prompt_cache_audit` 未接线。本轮给规格，下一轮接线；接线前不得对外宣称「已记账」 |
| 昂贵且确定的中间结果复用？ | ✅ `tool_cache.rs`（幂等）+ `BloomDecisionCache`（编排决策）已有；⚠️ 失效条件**不完备**（缺环境/版本/schema，即缺口 #1） |
| 命中口径？ | **三分**：`ExactHit`（逐字节）/ `SemanticHit`（阈值 + 显式标记）/ `CallbackBypass`（certificate 仅证明回调被省略）。三者**不得相加** |
| 脏缓存防护？ | 写/发/删/建与失败结果不入缓存（已有）；GuardContract 增加 `hazard_class` 黑名单 + 置信度下限 + 隔离域校验 |

### 4.4 体感视角

| 必答项 | 结论 |
|---|---|
| 墙钟预算 | 守卫校验同步执行，目标 **1 ms 以内**（纯哈希比对 + 字段比较）；超时/异常一律 fail-closed 回退 LLM |
| 首字节延迟（TTFT） | 命中路径**直接取预存动作**，跳过一次模型往返 → TTFT 改善；未命中路径**不增加**任何串行环节（守卫是 O(1) 前置检查） |
| 并行上限 | 守卫层无并行；`harness` 现有 `ConcurrencyGate`（默认 5）不变 |
| 流式与可中断 | 沿用 `stream_loop.rs` 的 `AgentEvent` 增量渲染；中断点仍落在回合边界 |
| 取消后的副作用清单 | 复用决策**只允许幂等/只读动作**，因此取消时无不可逆副作用；若 `hazard_class` 判定为写类，直接拒绝复用 |

---

## 5. 可编码落地规格

### 5.1 GuardContract v1 类型表（完整字段定义，满足「类型完整」门槛）

| 类型 | 字段 | 类型 | 说明 |
|---|---|---|---|
| `ModelIdentity` | `provider / model / revision / quantization / context` | `String / String / String / String / BTreeMap<String,String>` | 生成该决策的精确模型身份；revision 仅允许 `weights-sha256:`、`provider:`、`surrogate:` 三种显式来源；context 至少含 context_window / max_tokens / thinking / wire_api |
| `GuardSpec` | `schema_version` | `u32` | 常量 `1` |
| | `node_id` | `String` | 决策节点 id（对应 `BloomDecisionCache::key(intent)` 的十六进制） |
| | `intent_fingerprint` | `String` | 意图原文 FNV 摘要（复用 `crate::cache::hash_text`） |
| | `model_identity` | `ModelIdentity` | 候选决策生成时的模型身份；缺失或 unknown 直接 `ModelDrift` |
| | `env_fingerprint` | `String` | 环境指纹：**模型身份** + 工具版本集 + 插件版本集 + 工作区状态摘要，长度前缀编码后确定性哈希 |
| | `args_schema_hash` | `String` | 参数 schema 序列化后的字节摘要（非语义） |
| | `tool_versions` | `BTreeMap<String,String>` | 有序，保证序列化确定 |
| | `hazard_class` | `HazardClass` | `ReadOnly` / `IdempotentWrite` / `Destructive` / `NetworkSideEffect` / `Credentialed` |
| | `isolation_scope` | `IsolationScope` | `Personal` / `Org` / `Community`（默认 Personal） |
| | `min_confidence` | `f64` | 默认 0.95；低于此值禁止自动复用 |
| | `expires_at_ms` | `u64` | 对齐 `CachedDecision::expires_at_ms` |
| | `fallback_on_miss` | `Fallback` | `InvokeActor`（回退原生 LLM）/ `RecommendOnly`（仅案例推荐） |
| | `confidence` | `f64` | 节点历史成功率；低于 `min_confidence` 禁止自动复用 |
| `Receipt` | `observed_model_identity` | `ModelIdentity` | 当前实际生效的模型身份；与候选逐项不同即 `ModelDrift` |
| | `observed_env_fingerprint` | `String` | 当前观测到的环境指纹 |
| | `observed_args_schema_hash` | `String` | 当前参数 schema 摘要 |
| | `observed_tool_versions` | `BTreeMap<String,String>` | 当前工具/插件版本 |
| | `now_ms` | `u64` | 注入时钟（可单测，不读系统时间） |
| | `new_evidence` | `bool` | 出现新证据 / 新分支 → 强制 miss |
| | `selector_abstain` | `bool` | 选择器弃权 → 强制 miss |
| `GuardVerdict` | `decision` | `GuardDecision` | `Reuse` / `Miss` |
| | `reason` | `MissReason` | `ModelDrift` / `EnvDrift` / `SchemaDrift` / `VersionDrift` / `Expired` / `HazardBlocked` / `ScopeMismatch` / `LowConfidence` / `NewEvidence` / `SelectorAbstain` |
| | `hit_kind` | `HitKind` | `ExactHit` / `SemanticHit` / `CallbackBypass` |
| | `confidence` | `f64` | 节点历史置信度 |

> **对齐声明**：`GuardSpec` 是 `CachedDecision` 的**元数据扩展**，不是替身。运行时仍是 `BloomDecisionCache::get(intent)` 取决策文本，守卫只回答「这次能不能用」。因此不存在双实现漂移。

### 5.2 关键接口签名（真实 API，满足「API 真实」门槛）

```rust
// core/src/harness/decision_guard.rs —— 纯函数，零 IO、零 LLM、零网络
pub fn verify_guard(spec: &GuardSpec, receipt: &Receipt) -> GuardVerdict;
pub fn env_fingerprint(tool_versions: &BTreeMap<String, String>, workspace_digest: &str, model_identity: &ModelIdentity) -> String;
pub fn args_schema_hash(schema_json: &str) -> String;
pub fn is_reusable_hazard(class: HazardClass) -> bool;
```

```python
# scripts/guard_contract_reference.py —— 侧车侧对照（参考实现，不接线）
def verify_guard(spec: dict, receipt: dict) -> dict: ...
def env_fingerprint(tool_versions: dict, workspace_digest: str, model_identity: ModelIdentity) -> str: ...
```

#### 5.2.1 模型身份补强（2026-11-07）

- **原缺口**：此前 EDG `guard_schema.env_fingerprint` 与本 GuardContract 都没有模型维度，是设计缺口，不是实现遗漏。EDG trace 的比较函数虽已精确比较整个环境对象，但 JSON Schema / 校验器会拒绝额外的 `model` 字段，导致契约无法表达模型变化。
- **双重防线**：`ModelIdentity` 进入 `env_fingerprint`；`verify_guard` 还直接比较 `spec.model_identity` 与 `receipt.observed_model_identity`。任一字段或 context 键值变化、字段缺失、revision / quantization 为 unknown，都返回 `Miss(ModelDrift)`，即使调用方忘重算指纹也不能错误复用。
- **revision 证据等级**：优先 `weights-sha256:<真实权重或本地 digest>`；其次 `provider:<provider 明确版本>`；最后才是 `surrogate:<active profile + endpoint 等稳定声明>`。surrogate 只替代“当前声明配置的精确键”，不能接受为权重证明。远端别名静默换权重、digest 未采集或量化标签虚报仍是漏判风险；可获取真实 digest 时必须升级。
- **红绿证据**：同一 `node-00000` 在改前对 provider、model、revision、量化、context_window、thinking 变化均返回 `Reuse`（8 个失败断言）；改后全部 `Miss(ModelDrift)`。Rust 回归先因 `ModelIdentity / observed_model_identity / ModelDrift` 缺失编译失败，补齐后通过。
- **版本边界**：v1 目前仍是未接生产 hook 的设计/契约草案，SQL 未执行迁移，因此本次直接补齐草案；如果已有对外部署的 v1 资产，新增必填模型维度必须 bump schema version 并做旧资产 miss/迁移，不能静默兼容复用。
- **能力边界**：harness 层的复用不能替代模型层的能力提升；模型层自我改进越频繁，harness 层越要靠严格守卫而不是靠经验判断。
- **接线边界（2026-11-08 更新）**：生产挂载已落到 `EnsembleOrchestrator::run` 的 Captain/Copilot 调用前，由 `orchestration/mod.rs` 注入持久 `EdgController`。EDG 命中跳过整轮推理，未命中回退原路径；语义知识只注入上下文，不再直接返回答案。`edg_decisions / edg_reuse_audit / knowledge_reuse_audit` 已使用真实 SQLite。通用工具 hook、社区分享/赛马不在本期；运行时真实权重 digest 未取到时仍只能使用带风险声明的 surrogate，不能宣称所有在线模型都有精确权重标识。

**挂点（本轮已接入 Ensemble；通用工具 hook 仍未接线）**，使用本仓真实 API（见 `harness/mod.rs:174–175`、`harness/hooks.rs`）：

```rust
hooks.register_fn(HookPhase::PreToolCall, "decision_guard", |ctx| {
    match verify_guard(&spec, &receipt) {
        GuardVerdict { decision: GuardDecision::Reuse, .. } => {
            // Certified Callback Substitution：走原生工具接口，记录 bypass +1
            Ok(HookDecision::Proceed(ctx))
        }
        _ => Ok(HookDecision::Abort("GUARD_MISS: fall back to actor".into())),
    }
});
```

> ⚠️ 上面 `HookDecision` 的 `Proceed` 变体与 `bypass` 计数需以 `harness/hooks.rs` 的实际枚举为准；本轮**未接线**，因此不声明它已可编译。这是「不假装接线」的诚实边界。

### 5.3 存储 Schema

- `docs/design/guard-contract-v1.schema.json` —— JSON Schema draft 2020-12，供 `GuardSpec` 序列化校验。
- `docs/design/guard-contract-v1.sql` —— SQLite DDL：`guard_specs` + `guard_audit` 两张表；`guard_audit` 记录每次 `receipt / guard / 节点 / hit_kind / token_saved`，对应论文「每一次命中/未命中必须完整留痕」与生产级可观测性。
- **不新建资产表**：社区资产表属 `session-asset-architecture.md`（规划中 / 未落地），本轮不碰。

### 5.4 模块 / 目录结构（代码骨架）

```
core/src/harness/decision_guard.rs   # 新增：守卫契约纯函数 + #[cfg(test)] 单测
core/src/harness/mod.rs              # 改 1 行：pub mod decision_guard;
docs/design/guard-contract-v1.schema.json  # 新增
docs/design/guard-contract-v1.sql          # 新增
scripts/guard_contract_reference.py        # 新增：Python 对照（不接线）
scripts/bench/guard_contract_bench.py      # 新增：合成轨迹 benchmark
prototypes/edg-studio.prototype.html          # 新增：独立原型页（不进主站导航）
artifacts/research/harnessmm-frontier-scan-2026-11-06.md  # 新增：核查报告
docs/design/2026-11-06-decision-reuse-refactor.md          # 本文件
```

---

## 6. 六层落地对照（设计覆盖度自查）

| 层 | 本轮改动 | 未覆盖（进 §12） |
|---|---|---|
| E | 无（`verify_guard` 是前置判定，不改循环） | bypass 计数接线、打转检测与守卫联动 |
| T | 无（复用 `tool_cache` 幂等判定） | Skill 的 `guard_schema` 可选输出字段（材料 §3.4） |
| C | 给「重写失效预算」规格 | `prompt_cache_audit` 接线、observed-reuse 渲染 |
| S | `GuardSpec` 契约 + DDL（纯数据） | 契约落库 / 版本快照 / 回滚 |
| L | 给 `PreToolCall` 挂点规格 | 实际 hook 注册（下一轮） |
| V | Benchmark 数 bypass + 三态口径 | 独立读路径（CQRS）、真实模型端到端评测 |

---

## 7. 验证设计（V 层，满足「标准可达」门槛）

- **验证强度阶梯**：本轮取**第一档（确定性规则）** —— `verify_guard` 是纯函数，单测可穷举所有 `MissReason`；**不取模型自评**。关键决策的内容正确性另走 §14 独立评审（第二档）。
- **Benchmark 口径**（`scripts/bench/guard_contract_bench.py`）：合成轨迹，统计
  1. `exact_hits` / `semantic_hits` / `callback_bypasses`（三者分开，不相加）
  2. `paid_calls_without` / `paid_calls_with`（模拟 954→415 那种对照）
  3. `guard_miss_reason` 分布（EnvDrift / SchemaDrift / …）
  4. **明确标注：这是合成基线，不是 HumanEval/MBPP 复现，不产出 87.93% 之类可比数字。**
- **可量化标准的可达路径**：守卫匹配 1 ms 以内 的验证路径 = 10 万次 `verify_guard` 循环计时（本机 CPU，无硬件假设）；命中率目标不设硬数字（材料/论文数字均不可外推），只要求**口径可复现**。
- **不宣称**：本轮未运行 `verify.sh --clean --all`（原因见 §13），不宣称门禁全绿。

---

## 8. 风险与回滚

| 改动 | 风险 | 回滚方式 |
|---|---|---|
| 新增 `decision_guard.rs` + mod 一行 | 编译失败 / 与并行会话抢 `mod.rs` | 删文件 + 撤回该行，零行为影响 |
| JSON Schema / DDL | 字段与 `CachedDecision` 不对齐 | 纯文档，删除即可 |
| Python 对照实现 | 被误接线 → 双实现漂移 | 文件头标注「参考实现，禁止在网关注册」；不注册 RPC |
| 官网原型页 | 被 `_verify.cjs` / `check-website-claims.py` 扫到 | 独立文件名 `.prototype.html`、不含版本号与硬数字、不进导航 |
| **未做的接线** | 守卫层目前**不生效**（最大诚实风险） | 已在 §0 / §10 / §12 明说：本轮产出的是契约与证据，不是运行时行为变更 |

---

## 9. 关键决策清单（9 项，供独立评审抽查）

| # | 决策 | 声明依据 |
|---|---|---|
| D1 | 否定「新建 EDG 子系统」，改复用 `BloomDecisionCache` | 仓库现状映射 §1；`harness/mod.rs` 开篇「复用既有模块，不另起一套平行体系」；双实现漂移为**项目内经验证据**（非知识库条目，见 §14）。⚠️ 收益前提未实测，见 §0 检验段与 §12 第 7 项 |
| D2 | P0 重排为「守卫契约 + 口径 + 未接线审计」，而非「Controller + 官网资产」 | Pi/Reasonix/Strands **公开自报数字（等级 B，方向性参考，不作定量依据）**；排期理由 = 契约/口径可零风险先行 + 避免动 `context/*` 共享文件，**不是**「收益主力在上下文布局所以先做守卫」。⚠️ 本轮 P0 不产生运行时收益，代价见 §10 |
| D3 | 命中口径三分，且不相加 | HarnessMM certificate 不证明语义正确；fast–slow substitution paradox |
| D4 | RSI 判为离线/需拍板，不做在线后台 | HarnessMM §RSI 训练/验证/测试分离；SoL-Pi 自耗 |
| D5 | 官网社区资产 + 配额计费判为架构冲突，本轮不实施 | `session-asset-architecture.md` 硬边界；P = 单机 + 静态官网 |
| D6 | 87.93% 不进官网文案 | 条件性数字；`check-website-claims.py` |
| D7 | `prompt_cache_audit` 本轮只给接线规格、不改运行时 | 避免一次性动 `context/*` 共享文件；需单独 RED→GREEN。⚠️ **代价显式化**：把核查报告 §5 启示 2 判为「最高性价比、零语义风险」的接线延后，意味着本轮 P0 零运行时收益；**下一轮 P0 的第一件事必须是该接线，不得再延** |
| D8 | `middle_truncate` 升级方向 = observed-reuse 且保留省略结果 | ContextRender 2609.37743；`context/spool.rs` 可作承载 |
| D9 | 守卫 fail-closed，任何不匹配回退原生 LLM | 生产级 C 层「脏缓存比不缓存更危险」 |

---

## 10. 排期重排（与材料 P0–P3 对照）

| 材料 | 本轮裁决 | 理由 |
|---|---|---|
| P0 Controller + GDR + 本地个人 EDG 库 | **改为**：GuardContract v1（纯契约）+ 三态口径 + 合成 Benchmark；Controller 挂点只给规格。**本轮 P0 不产生任何运行时收益**（§8 已自承守卫层未接线），收益兑现延后至下一轮 | 组件已存在；契约/口径可零风险先行；避免动共享文件与双实现漂移。**不再以「收益主力在上下文布局」作为本排期的支撑理由** —— 该来源恰恰要求「先做前者」，与本排期方向相反（见 §9 D2、§14） |
| P1 EDG 可视化 / 一键导出 / 后台配额营销 | **拆**：可视化给独立原型页（本轮）；一键导出与配额后台 → **架构冲突，需用户裁决后端定位** | 静态官网无登录/支付/订单 |
| P2 SSR 赛马验证 / 公共社区审核 / 资产流通 | **延后**：先做「证据组合选择」离线实验（复用 `capability_bench` + `prompt_experiment`），赛马自身计费计入预算 | SSR 真实发现是证据选择，不是多跑配置 |
| P3 与 Harness² 深度融合 / RSI 在线自改进 | **延后 + 需拍板**：RSI 先做离线配置搜索 | HarnessMM 原文是离线；SoL-Pi 94% 保留率 |

**需用户拍板的一项（不擅自决定）**：是否把 Marguerite 从「单机桌面 + 静态官网」扩展为「带登录/支付/配额后端的多租户服务」。这一步会改写范式 P 的部署拓扑，属产品定位决策，架构师不代拍。

---

## 11. 用户已确认决策 vs 默认假设（可推翻）

| 项 | 状态 |
|---|---|
| 「守正创新 / 第一性原理 / 5 Why 融入改造思路」 | 用户已确认（本次请求原文） |
| 「收集更多相关与最新开源项目」 + 「制定可落地方案且执行」 | 用户已确认 |
| 「先输出再动工」的 4 项交付物（Schema / 控制器双版本 / 官网 HTML / Benchmark） | 用户已确认交付范围；**形态按核查结果重定义**，见 §5 |
| 部署拓扑维持单机 + 静态官网（不新增后端） | **默认假设**，依据 `session-asset-architecture.md`；可推翻，推翻后 P1–P3 需整体重排 |
| 87.93% 等论文数字不作为官网对外宣称 | **默认假设**，依据 `check-website-claims.py` 与论文条件性 |
| 本轮不改运行时行为，只交付契约 + 证据 | **默认假设**，依据「最小 scope + 有界验证」；若用户要求立即接线，需另起 RED→GREEN 轮次 |

---

## 12. 遗留问题与未知区（7 项）

1. **守卫层尚未接线**：本轮 `verify_guard` 不被任何运行时路径调用 —— 这是「设计 + 可编译骨架」，不是功能上线。
2. `HookDecision` 的实际变体名 / bypass 计数字段未在 `harness/hooks.rs` 核实（本轮只读了 `mod.rs` 的用法），接线前必须核对。
3. `prompt_cache_audit` 接进 `prompt_layout` 装配链路的具体插入点未定。
4. observed-reuse 图与 `context/spool.rs` 的数据契约未设计。
5. 真实模型端到端评测（带 API key）未跑；`capability_bench.rs` 自述不是真实基准。
6. LEGOMem 未核实；§2 的 16 篇前沿为等级 B 间接证据；开源项目数字为自报，本仓未实测。
7. **决策复用的收益前提未验证**（独立评审最危险问题 #1）：单机桌面单用户下是否存在高频重复推理，本仓无任何实测；`capability_bench` 自述不是真实基准，本轮 Benchmark 是合成轨迹。在该前提被实测前，§0 的「复用 > 新建」形态判断成立，但「本轮该做决策复用」的收益判断**不是已验证结论**，只能作为待验证假设；若实测命中率低于阈值，本轮产物应降级为「契约草案」，不启动守卫接线。

---

## 13. 验证状态（诚实声明）

- 本轮**未运行** `bash scripts/verify.sh --clean --all`。原因：上一轮该命令在本机卡在 core 集成 e2e 阶段 1h05m 未完成（环境性挂起，非代码回归）；本次请求亦明确要求「所有改动完成后再统一执行门禁、避免中途频繁调用 QA」。
- 本轮**已规划**的收尾验证（见交付概览）：定点 `cargo test -p marguerite-core --lib decision_guard`、JSON Schema 语法校验、Python 对照自测、Benchmark 实跑、设计文档结构自检、静态门禁子集。这些是**有界替代证据**，**不等于全量门禁通过**，不得据此声称「全绿」。
- 按 AGENTS.md §8：无新鲜全绿门禁证据，不得声称完成/通过/已修复。本报告只声称「交付了可编码契约与证据文件」。

---

## 14. 独立评审（已执行 · 一轮回修）

按 `references/production-checklist.md`「独立评审」执行：由**独立上下文子智能体**（只读、不写、看不到本会话过程推理）抽查 §1 / §2 / §3 / §9 D1–D9 / §10。评审包 = 本文件绝对路径 + `artifacts/research/harnessmm-frontier-scan-2026-11-06.md` + 知识库 `efficiency-and-caching.md` 与 `production-checklist.md` + 关键决策清单 D1–D9。

**判定结果**：通过 **5**（D3 三态口径 / D4 RSI 离线 / D6 87.93% 不通用化 / D8 observed-reuse / D9 fail-closed）；存疑 **3**（D1 / D2 / D7）；证据不足 **1**（D5，评审包未附 `session-asset-architecture.md` 原文）。

**评审指出的最危险三问题**（已采信，非盲从）：
1. **收益前提未做反例检验**（根问题）：文档只论证「新建 vs 复用」的形态，未论证单机桌面是否存在高频重复推理；支撑收益的外部证据场景全不匹配（HarnessMM 是 98/257 任务批量基准，TVCache 是 RL 后训练），知识库明写「命中率低的场景维护成本大于收益」。
2. **理由与排期方向相悖**：核查报告 §3 逐字要求「先做上下文布局，再做决策复用」，文档却以「收益主力在上下文布局」为理由把守卫契约排 P0、把 `prompt_cache_audit` 接线推到下一轮，导致本轮 P0 零运行时收益。
3. **等级 B 自报数字被升格为「实证」**：99.8%+ 命中 / −28%~−80% 成本是项目自报、高度依赖 DeepSeek 字节级前缀缓存、本仓未实测。

**本轮回修（一轮，不复审）**：
- §0 补「收益前提检验」段 + 实测门槛；§12 新增未知区第 7 项（收益前提未验证）。
- §9 D1/D2/D7、§10 P0 行：删去反向理由、显式写出「本轮 P0 不产生运行时收益」的代价、把「实证」降格为「等级 B 自报数字」、给 D2 换成真实排期理由（零风险先行 / 避免动共享文件）。
- §1「框架外现状」补 `session-asset-architecture.md` 逐字原文，关闭 D5 证据不足。
- §9 D1 把「双实现漂移为头号缺陷」如实标注为**项目内经验证据**（本仓历史缺陷记录），不再冒充知识库条目。

**仍存疑项处理**：按工作流「最多复审 1 轮，仍存疑进未知区并标注」—— 本轮已回修但未发起第二轮复审；收益前提、运行时收益延后两项已写入 §12 未知区与 §10 代价栏，并标注「独立评审存疑已回修、未复审」。评审**未质疑**用户已确认的决策（守正创新 / 第一性原理 / 收集最新开源项目 / 4 项交付物范围），因此未改动、也无需带回拍板。

> 独立评审是**关键决策抽样**，不等于全文正确性证明；未抽到的项仍靠可编码三门槛与六层自查兜底。
