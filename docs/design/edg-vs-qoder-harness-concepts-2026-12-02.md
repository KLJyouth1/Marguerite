# EDG vs Qoder-harness 概念对照（2026-12-02）

> 目的：两套设计都讲 harness 与「质量门」，概念词高度重叠但所指不同。
> 本批（GuardSpec v2 + `decision_reuse` 控制器 + 账本对表）动手前先对表，
> 实施与后续接线统一按本表的术语锚点走，不混用。
>
> 底本：桥头 `65fcadec`（`65fcadec22756d277df9b1914b62604ba27c2a6e`）。
> EDG 侧底本：`docs/design/2026-11-06-harnessmm-integration-plan.md`、
> `docs/design/2026-11-06-decision-reuse-refactor.md`、
> `docs/design/2026-11-06-multitenant-quality-harness.md`、
> `docs/design/harnessmm/01-edg-schema.md`、`02-controller-pseudocode.md`、
> `03-dual-store-ddl.md`、`04-rust-gdr-validation.md`、
> `05-operations-config.md`，以及 `core/src/harness/decision_guard.rs`、
> `edg.rs`、`quality_gate.rs`。
> Qoder-harness 侧底本：`docs/design/harness-design-2026-11-30.md`（桥上版，
> 与 `marguerite-sprint-7h/qoder/HARNESS-DESIGN.md` 草稿同文，仅状态行更新）、
> `docs/design/qoder-implementation-2026-11-30.md`。

## 1. 各自一句话

| 系统 | 一句话定义 | 管什么 | 不管什么 |
|---|---|---|---|
| **EDG**（Experience Decision Graph / HarnessMM） | **过去决策的复用**：把已验证的决策/动作以字节精确的守卫重放，跳过整轮模型推理，并把省下的 token 记进账本 | 决策能不能复用、复用后质量是否守恒、复用省了多少 token、谁为复用付配额 | 任务怎么拆解、代码怎么写、提示词怎么组织 |
| **Qoder-harness** | **模型之外的执行层**：上下文放什么、工具怎样调用、长任务怎样延续；模型只做判断，Harness 做其余一切 | 任务五段式推进、工具调用批处理与去重、压缩交接、失败归因回传、产物登记 | 某条具体决策此刻能不能复用（它没有守卫谓词） |

一句话区分：**EDG 决定「这条旧决策能不能用」，Qoder-harness 决定「这次任务怎么做」**。
前者是**运行时判定**（谓词 + 证据 + 账本），后者是**过程编排**（流程 + 关口 + 台账）。

## 2. 概念对照表

| 概念词 | EDG 侧含义 | Qoder-harness 侧含义 | 撞了会怎样 |
|---|---|---|---|
| **harness** | 复用/质量子系统：`decision_guard` + `edg` + `quality_gate` 三个 Rust 模块 | 模型之外的执行层（任务层 Goal + 工具层脚本），Python 库代码在 `server/app/harness/`、`server/app/script_batch/` | 说「接 harness」时不知道指 Rust 守卫还是 Python 任务编排；本批只动前者 |
| **controller / 控制器** | 三个同名物（见 §3）：`edg.rs` 的 `EdgController`（已落地）、`02-controller-pseudocode.md` §6 的 `EdgController`（伪代码，未落地）、本批新建的 `DecisionReuseController`（GDR + CCS） | 没有控制器类型；对应物是五段式流程 + 四个人工关口（过程，不是代码） | 新建控制器若也叫 `EdgController` 会与 `edg.rs` 的同名类型冲突；本批沿用整合方案 §5.3 的名字 `DecisionReuseController` |
| **质量门 / quality gate** | 两层运行时谓词：① `verify_guard`（11 步精确判定，见 §4）；② `quality_gate.rs::evaluate_reuse`（证据制：部署真实执行 + 独立裁判 + 质量差值，三态 `VerifiedReuse / RejectToActor / RecommendOnly`） | Verify 段的退出条件 + 人工关口 + 覆盖边界表（过程检查点，不是谓词） | 把「过了 Verify 段」当成「守卫通过」会绕过字节精确判定；两者都要过才算复用合格 |
| **guard / 守卫** | `verify_guard` 纯函数：版本 → 新证据 → 弃权 → 过期 → 危害 → 域 → 置信度 → 模型 → 环境 → 参数形状 → **具体参数（v2 新增）** → 工具版本，任一步失败即 Miss（fail-closed） | 审批卡关口（人）+ 调用链校验（缺环返回补齐）；是流程守卫，不是代码谓词 | 以为「有关口」就等于「有守卫」：Qoder-harness 的关口拦不住一条字节不一致的决策复用 |
| **复用 / reuse** | 决策复用：字节精确（意图原文、参数 schema、具体参数值、环境、模型身份全锁死）；语义相似度**绝不**作为复用依据 | Archive 段沉淀（Prompt / Skill / 规范变可复用资产）+ CodeMode 脚本复用（重复调用写成脚本一次跑完） | 把 Archive 的「经验沉淀」当成 EDG 的「决策复用」会跳过守卫；两者入库口径完全不同 |
| **命中 / hit** | 三态互斥、**不得相加**：`ExactHit`（字节精确 + 全部守卫通过）/ `SemanticHit`（调用方标注，守卫永不产出）/ `CallbackBypass`（仅证明省略了推理回调） | 提示词/工具缓存命中：§3.3 读文件「内容与之前那次相同」只回一句话、抓网页存原文后读目录 | **直接冲突点**（见 §5）：Qoder §3.3 的「内容相同」是一句话去重，若把它当成决策复用的命中证据，就违反了 EDG「绝不用语义相似度判定复用」；两处「命中」必须分开计量，分属不同层 |
| **资产 / asset** | `edg_nodes` 行：版本不可变（内容变则新 id + `parent_id` 溯源）、`verification_status` 状态机（`unverified → raced_passed → retired`）、`content_sha256`、`receipt_hash` | Archive 段登记的产物（需求 / 代码 / 报告 / 经验），按阶段计数、分四张覆盖边界表 | EDG 资产有版本与赛马状态机，Qoder 资产只有登记与覆盖表；不可互相套用对方的准入条件 |
| **赛马 / race** | 社区资产首次导入一律 `auto_reuse_eligible = false`，必须本机重放（`unverified → raced_passed`）后才进自动复用候选；状态机强制，非人肉审核 | 无对应概念；最接近的是 Build→Verify 的「自我纠错直到达标」（同一任务内的重试，不是资产准入） | 把「任务内重试通过」当成「资产赛马通过」会放行未经本机重放的社区资产 |
| **审计 / audit** | `guard_audit` / `edg_reuse_audit`：每次命中**与**每次未命中都留痕（节点 / 原因 / 守卫 / 收据 / 节省 token）；`token_saved` 为 0 表示「未实测」，永不写 0 冒充「省了 0」 | 回传台账：每条失败记问题、归因类型、处置结果、是否闭环；修复后复跑才算闭环 | 粒度不同：前者是每次判定一行，后者是每次失败一行；不得互相顶替 |
| **预算 / budget** | I3 再投资预算：`verification_budget = saved_tokens × ρ` 是**上限而非运行常量**；在线验收必须由结构性便宜的确定性验证承担 | 上下文预算：进上下文的工具说明 token 数、压缩交接长度；目标是少传重复内容 | 前者是「省下的 token 能再花多少在验证上」，后者是「这次少传多少」；不是同一笔账 |
| **receipt / 收据** | 两个同名类型（见 §3）：`decision_guard::Receipt`（运行时观测：模型身份 / 环境指纹 / 参数哈希 / 工具版本 / 时钟 / 新证据 / 弃权）与 `quality_gate` 的 `QualityReceipt`（质量证据：部署执行 + 冒烟 + 裁判分数 + 质量差值） | `receipt_hash = SHA256(JCS(ReceiptMatchProjection))`：02 伪代码的精确候选检索键（投影含证据游标、分支与动作约束，不含随机任务 id 与墙钟） | 三个「receipt」：运行时观测、质量证据、匹配投影哈希；代码里必须用全名区分，不得简写成 `receipt` 后互相传错 |
| **scope / 域** | `IsolationScope`：`Personal / Org / Community`；跨域复用即 `ScopeMismatch` | 五段式流程的工程域：单工程任务 vs 多工程（第二步）；与复用域无关 | 「组织域」在 EDG 是复用隔离域，在 Qoder-harness 是多工程范围；不是同一维度的域 |

## 3. 同名类型清单（本批实施必须遵守的命名决定）

| 名字 | 有几处 | 本批决定 |
|---|---|---|
| `EdgController` | 2 处：① `core/src/harness/edg.rs:514`（已落地，`GuardSpec` + SQLite）；② `docs/design/harnessmm/02-controller-pseudocode.md` §6（伪代码，`receipt_hash` 精确查找 + `DomainRepositories`，**未落地**） | ② 是设计伪代码，不是代码；新建控制器**不叫** `EdgController`，叫 `DecisionReuseController`（整合方案 §5.3 的名字） |
| `DecisionReuseController` | 2 处：① Python 参考实现 `scripts/guard_contract_reference.py:342`（调用方交入 `GuardSpec`，不拥有 store）；② 本批新建的 Rust 控制器（拥有 `GuardStore`，按 intent / node_id 自己查） | 两者 API 不同是**有意的**：Python 版是守卫语义 + 派发管线的参考实现，Rust 版按整合方案 §5.3 的骨架拥有 store；一致性检查（`--check-rust`）只锁守卫层锚点（FNV 向量、判定顺序、版本号、可复用危害类），不锁控制器形状。见 `REPORT.md` |
| `Receipt` | 2 处：`decision_guard::Receipt`（运行时观测）与 `quality_gate` 的 `QualityReceipt`（质量证据） | 代码里一律用全名；`decision_reuse.rs` 只用 `decision_guard::Receipt`，质量证据留给 `quality_gate.rs` |
| `VerificationStatus` | 2 处：① `edg.rs` 的 `Verified / RecommendOnly`（运行时 `edg_decisions` 行）；② 资产层 `unverified / raced_passed / retired`（`01-edg-schema.md` 的 `edg_nodes` 行） | 本批新增 `AssetVerificationStatus`（`Unverified / RacedPassed / Retired`），与 `edg::VerificationStatus` 分开命名，不复用 |
| `guard_specs` 表 | 2 处：① `docs/design/guard-contract-v1.sql` 的 `guard_specs`（元数据表）；② `edg.rs` 的 `edg_decisions.guard_json`（内嵌 `GuardSpec` 序列化） | 两处都是 GuardSpec 的存放形态，但**只有 ② 有运行时读写**；① 的表至今无 Rust 读写代码（SQL 文件自承「SCHEMA ONLY」）。本批控制器 `GuardStore` 的生产适配以后者为准（`EdgStore::lookup_exact`），不新写 ① 的读写层，避免双实现漂移。见 `REPORT.md` |
| `Harness`（入口） | `core/src/harness/mod.rs` 的 `Harness`（`WIRING_STATE: unwired`，除自身单测外无生产构造点）与 `server/app/harness/`（Qoder 任务层 Python 库） | 本批不碰 `Harness` 入口；`decision_reuse.rs` 是独立模块，只在 `mod.rs` 加一行 `pub mod decision_reuse;`，不进 `Harness` 门面 |

## 4. GuardSpec v2 的判定顺序（本批落地后的完整 12 步）

v1 的 10 步（整合方案 §3.4 原文）实为 11 步（含模型身份比较，文档漏列），v2 在第 11 步之后插入具体参数比较：

```
1  schema_version != 2            → VersionDrift
2  new_evidence                   → NewEvidence
3  selector_abstain               → SelectorAbstain
4  now_ms >= expires_at_ms        → Expired
5  !is_reusable_action            → HazardBlocked
6  scope 不等                     → ScopeMismatch
7  confidence < min_confidence    → LowConfidence
8  模型身份不完整 / 不一致         → ModelDrift
9  env_fingerprint 不等           → EnvDrift
10 args_schema_hash 不等          → SchemaDrift
11 action_params_hash 不等        → ParamsDrift（v2 新增；插在 schema 之后、tool_versions 之前）
12 tool_versions 不等             → VersionDrift
```

顺序是有意设计的（最便宜、最安全优先；「先拦高危」语义不可破坏），
v2 的新增比较必须插在 10 之后、12 之前，不得插在 hazard 之前。
`intent_fingerprint` 仍**不比较**（装饰性字段，见整合方案 §3.1：意图匹配
实际由 `BloomDecisionCache` 的原文逐字节一致负责），v2 不改变这一点。

## 5. 已确认的冲突点：Qoder §3.3「内容相同」vs EDG「绝不用语义相似度」

`harness-design-2026-11-30.md` §3.3（高频工具去重）规定：读文件先查三件事
（范围是否一样、文件改没改、旧内容是否还在上下文），条件满足只回一句话
「内容与之前那次相同」，不再返回第二份全文。

这与 EDG 的「绝不用语义相似度判定复用」**字面冲突，但分层不冲突**：

- §3.3 管的是**文件读取去重**（同一文件、同一范围、未改动 → 不重传全文），
  判定依据是文件内容哈希与改动检测，不是模型打分。
- EDG 管的是**决策复用**（旧决策能不能跳过整轮推理），判定依据是
  `verify_guard` 的 12 步字节精确比较。

实施红线：**文件去重的「相同」不得作为决策复用的命中证据**。两者分属不同层、
分开计量；`decision_reuse.rs` 不引用 §3.3 的去重结论，`server/app/harness/`
不引用 `verify_guard` 的判定结果。

另：Qoder-harness §3.3（高频工具去重）在桥上**未实现**（实施文档四件是
任务层、脚本批处理、项目地图、视频管线，未含 §3.3 去重与 §4 提示词分层/
亲和路由/父子继承）；§3.2 MCP 按需加载等真实 OAuth 接线后。不得宣称已实现。

## 6. 本批实施的术语锚点（供接线时复查）

1. `DecisionReuseController`：GDR（守卫判定）+ CCS（原生派发），IO 编排层；
   纯逻辑留在 `decision_guard.rs`。`try_reuse_decision(intent, obs)`（层 1：
   决策文本复用）与 `dispatch_reused_action(node_id, obs)`（层 2：动作复用，
   经原生派发口）。
2. `compile_guard_spec(asset, obs) -> Option<GuardSpec>`：纯函数，失败一律
   `None`，绝不「凑一个」。资产输入是 `edg_nodes` 行（`EdgAssetRecord`），
   不是 `edg_decisions` 行。
3. `GuardStore`：trait，`load_by_intent` / `load_by_node_id`，返回
   `GuardCandidate { spec, decision_text, action_params_json }`（spec 与负载
   捆绑，见整合方案 §5.1「GuardSpec 是 CachedDecision 的元数据扩展，不是替身」）。
4. `controller_enabled` 默认 `false`（`05-operations-config.json`）：配置存在
   不代表能力已实现；本批控制器默认关闭，接线步骤另行决定开启条件。
   本批不接线、不改 flag、不进 `Harness` 门面。
5. 账本侧（另见 `docs/design/quota-ledger-vs-billing-ledger-2026-12-02.md`）：
   `edg_cache` 是配额账本（`mt_quota_ledger`）的一个计费单元，不是积分；
   积分只活在兑换层，不进底层账本；两处「余额」不得混读。

## 7. 未决 / 待澄清（本批按下列解读实施，见 REPORT.md）

1. 整合方案 §3.3 表「`owner_scope` → `isolation_scope`：编译后一律改写为
   本地观测域」措辞歧义：若按字面把 spec 的 scope 写成运行时 scope，
   `ScopeMismatch` 检查对编译产物恒为真，等于废掉。**本批解读**：「本地观测域」
   指资产所在**本地库**的域（`edg_schema_meta.owner_scope`），编译器原样写入
   spec；跨库资产在 verify 时 `ScopeMismatch` 天然 miss。歧义已记入 REPORT，
   请评审确认该解读。
2. 资产层 `hazard_class` 显式字段（整合方案 §3.5 处置 A）在 `01-edg-schema.md`
   的 DDL 里**尚未增加**：当前所有资产都没有该字段，`compile_guard_spec`
   对它们一律返回 `None`（fail-closed，符合处置 A「缺失即 None」）。该字段
   落到资产 DDL 是后续一轮（EDG 去重 lane）的事，本批不改 `01-edg-schema.md`。
3. `guard_specs` 表（`guard-contract-v1.sql`）至今无 Rust 读写代码；本批不新写。
4. `intent_fingerprint` 在 v2 仍不比较；若以后要比较，需另立设计（该字段目前
   是装饰性的，见整合方案 §3.1）。
