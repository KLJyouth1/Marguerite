# Marguerite Harness 演进架构：双轨迹、评审池与可逆生效

> 状态：**设计提案，未实现**。本文不把拟新增文件、RPC、CLI、数据库表或公式写成现有能力。现有能力只引用已核源码；所有标注“拟新增”的符号都必须经过后续实现、契约登记与门禁后才可宣称可用。论文机制与证据边界见[研究文档](../research/2026-11-03-harness-squared.md)。

## 0. 决策摘要

可以落地，但应落在现有 `selfevolve` 闭环上，不另造第三套自进化系统。第一片只做**不可变白名单 + 候选校验 + 双轨迹 schema + 确定性评分 + 评审池**，首个可编辑面仅为非安全 System 附加段；最大风险是把随机波动或单夹具特化当成改进，并赋予它真实副作用。

目标链路：

```text
高价值失败样本
  → Propose（小 diff、非安全候选）
  → 不可变路径/语义审查
  → Probe（原始与候选，分进程、分目录、分会话、分副作用命名空间）
  → 可计算对照 + 通用回归 + 预算门
  → Compose（可合并，也可保留原始版本）
  → 评审池（diff + traces + score + reviewer）
  → 人工批准
  → 限定作用域原子生效
  → 可一键回滚；有跨任务证据后才进 improvement library
```

现有底座已经提供：

- [`selfevolve.*` RPC 分派](../../core/src/gateway/selfevolve.rs#L31-L49)，含状态、信号、分析、历史、cycle、审核与回滚；`cycle` 的基线/候选数据目前由调用方提供，[不会自己臆造评分](../../core/src/gateway/selfevolve.rs#L176-L215)。
- [`MetaPolicy.auto_apply=false`](../../core/src/harness/meta.rs#L465-L493) 与人工批准后才推进的[版本状态机](../../core/src/harness/meta.rs#L1181-L1205)。
- [`trust_gate`](../../core/src/harness/trust.rs#L117-L158) 的 diff、回滚点、外生验证与 `core/src` 拒绝，及 [`EditBudget`](../../core/src/harness/trust.rs#L169-L243)。
- [`Harness::run_isolated_with_hazard`](../../core/src/harness/mod.rs#L251-L340)、[独立 sidechain](../../core/src/harness/subagent.rs#L166-L258) 与 [worktree 命名空间](../../core/src/agent/worktree.rs#L234-L291)。
- [`audit_log` 哈希链与禁改删触发器](../../core/src/audit_store/mod.rs#L58-L105)，以及 [`harness.db` 的 run/item 台账](../../core/src/harness/ledger.rs#L1-L35)。

本方案补的是这些底座之间缺失的**真实候选文件、双轨迹证据和生效适配器**。

## 1. 八组件到真实承载点的映射

“可变”指本方案是否允许进入候选，不代表现有运行时已经支持热改。所有候选改动先落在独立版本目录，禁止直接改下列生产文件或用户数据。

| 组件 | 当前真实承载位置 | 由谁读 / 当前生效路径 | 可变性 | 改动影响路径 |
|---|---|---|---|---|
| 1. System prompt | [`tool_guide_text` 与 `compose_guide`](../../core/src/agent/runtime.rs#L160-L261)；[`build_model_messages`](../../core/src/agent/runtime.rs#L711-L870)；[`MasterCharter::load`](../../core/src/governance/persona_charter.rs#L181-L207)；[`prompt_guidance`](../../core/src/governance/persona_charter.rs#L380-L390)；YAML 的 [`principles`](../../docs/persona/master-charter.yaml#L50)、[`decision_rules`](../../docs/persona/master-charter.yaml#L454)、[`forbidden`](../../docs/persona/master-charter.yaml#L791)、[`language_style`](../../docs/persona/master-charter.yaml#L1010) | orchestration 在[装配时加载 charter 并设置 mode section](../../core/src/orchestration/mod.rs#L688-L696)，runtime 每轮组装 System | **仅非安全附加段可版本化叠加**；base prompt、P10/P15、禁止项与硬分支首轮不可变 | 所有模型请求、稳定前缀字节、token 固定开销、缓存漂移、最终行为 |
| 2. 安全护栏与约束 | [`UNTRUSTED_NOTICE` 注入](../../core/src/agent/runtime.rs#L781-L788)；[`PlanGate::evaluate`](../../core/src/governance/mod.rs#L168-L202)；[审批 fail-closed 规则](../../core/src/guard/approval_policy.rs#L16-L23)；[默认 ask](../../core/src/guard/approval_policy.rs#L209-L217)；[`PermissionMatrix`](../../core/src/guard/permission_matrix.rs#L93-L160)；[`trust_gate`](../../core/src/harness/trust.rs#L117-L158) | orchestration、工具循环、审批门、权限矩阵、候选合并门 | **不可进候选集**；即使论文将 guardrails 列为可编辑组件，本地也不开放 | 工具能否执行、无人值守升级、外写、审批绕过、审计完整性 |
| 3. 长短期记忆库 | [八层开关与承载表](../../core/src/memory/layers.rs#L14-L28)、[生效解析](../../core/src/memory/layers.rs#L104-L169)；[`memory_stable_prefix_with_layers`](../../core/src/gateway/chat.rs#L2016-L2135)；[`short_term_sessions`](../../core/src/memory/short_term.rs#L222-L252)；[`long_term_memory`](../../core/src/memory/long_term.rs#L191-L219)；[`tiered_memory`](../../core/src/memory/tiered_store.rs#L23-L53)；[runtime 动态注入](../../core/src/agent/runtime.rs#L826-L850) | gateway 召回后 `set_stable_prefix`，runtime 在历史后追加；写入由 chat 与 `memory::inject` 负责 | **检索/注入策略可有条件版本化；原始用户记忆行不可被候选直接改**；improvement library 独立建库 | 召回范围、隐私边界、prompt token、缓存、历史行为与跨项目污染 |
| 4. 工具调用指引 | [`tool_guide_text`](../../core/src/agent/runtime.rs#L160-L237)；[核心工具与常驻约束](../../core/src/agent/sparse_activation.rs#L61-L106)；[路由分与冻结策略](../../core/src/agent/sparse_activation.rs#L20-L52)；[工具注册与 patch 生效](../../core/src/orchestration/mod.rs#L635-L677)；[工具模块出口](../../core/src/tools/mod.rs#L41-L58) | runtime 将 guide 放入稳定 System；ToolRegistry 负责真实 schema/执行，sparse router 决定提示面 | **说明文本可版本化；工具 schema、执行器、权限和核心常驻表不可变** | 工具选择、参数质量、调用成功率、提示 token、可用能力面 |
| 5. 子智能体编排 | [`SubtaskSpec.deps`](../../core/src/orchestration/mod.rs#L103-L123)；[`Orchestrator::dispatch`](../../core/src/orchestration/mod.rs#L1244-L1246)；[真实 spawn](../../core/src/orchestration/mod.rs#L2743-L2768)；[`assign_dependencies`](../../core/src/orchestration/mod.rs#L3409-L3413)；[`SubAgentManager::spawn_with_spec`](../../core/src/agent/subagent.rs#L566-L580) | Orchestrator/Team/Workflow 创建子代理，SubAgentManager 执行与收拢 | **声明式编队、角色提示与依赖图可有条件版本化；并发、预算、权限不可变** | fan-out、依赖顺序、模型/token 消耗、工作区写冲突、最终结果 |
| 6. Skill 定义与案例 | 例：[`skills/commit.yaml`](../../skills/commit.yaml#L1-L29)；[`SKILL.md` frontmatter/正文解析](../../core/src/skills/loader.rs#L140-L217)；[`list_skills` / `use_skill` 注册](../../core/src/tools/skill_tools.rs#L117-L195)；[技能核心判定](../../core/src/agent/sparse_activation.rs#L80-L130) | SkillLoader 扫描，use_skill 渲染 `prompt_template`，sparse router 决定目录暴露 | **仅新版本目录中的 prompt/案例；不得原地改已安装技能，安全扫描不可跳过** | 专业技能选择、prompt 内容、工具需求、安装包资源、供应链风险 |
| 7. 执行脚本与工作流 | [`ChainStep` / `ChainPlan`](../../core/src/chain/schema.rs#L43-L86)；[`WorkflowSpec`](../../core/src/workflow/mod.rs#L33-L70) 与[阶段执行](../../core/src/workflow/mod.rs#L106-L186)；[`schedule::runner::publish_delivery`](../../core/src/schedule/runner.rs#L77-L164)；[`TurnCheckpoint`](../../core/src/agent/turn_checkpoint.rs#L187-L200) 与[SQLite 路径](../../core/src/agent/turn_checkpoint.rs#L249-L280) | ChainExecutor/WorkflowEngine/SubAgentManager 执行；schedule runner 当前主要是**定时提醒投递**，不是通用脚本沙箱；turn checkpoint 负责恢复 | **仅沙箱内声明式 workflow；首轮不允许任意 shell/源码脚本，不允许编辑 checkpoint 恢复语义** | 真实副作用、重试/幂等、审批、恢复、产物、定时触发 |
| 8. 插件与运行时拦截器 | [`Plugin` trait 与注册表](../../core/src/plugins/mod.rs#L49-L132)；[`PluginSlot::register` append-only](../../core/src/plugins/slot.rs#L107-L120)；[`PatchLayer` / `PatchOp`](../../core/src/plugins/patch.rs#L42-L94) 及[未实现执行器边界](../../core/src/plugins/patch.rs#L1-L18)；[五阶段 Hook](../../core/src/harness/hooks.rs#L23-L36) 与[注册/阻断执行](../../core/src/harness/hooks.rs#L155-L269) | PluginRegistry/PluginSlot 负责能力路由，HookRunner 在工具与子代理前后拦截 | **首轮仅允许追加只读观测 hook；可执行插件、PreToolCall 安全 hook、审批/预算拦截器不可变** | 工具参数、外写、审计、视觉/用量注入、阻断能力、运行时稳定性 |

补充边界：[`TurnCheckpointStore`](../../core/src/agent/turn_checkpoint.rs#L244-L280) 可为 Probe 提供恢复证据，但不能替代双轨迹隔离；[`schedule_runs.delivery_key`](../../core/src/schedule/runner.rs#L22-L24) 的幂等思想可复用，不能把定时提醒直接当成候选执行器。

## 2. 不可变白名单（硬安全底线）

### 2.1 五类禁止项

候选生成器可以看到这些组件的**行为结果**，但不能修改、删除、禁用、替换或绕开它们。`core/src` 整体继续沿用现有 Trust 锁的禁改原则；下表还约束候选 manifest、workflow、hook 和 overlay 的语义，防止不改源码却达到同等绕过效果。

| 类别 | 至少覆盖的现有路径 | 禁止的等价语义 |
|---|---|---|
| 护栏 | [`core/src/governance/`](../../core/src/governance/mod.rs)、[`core/src/security/`](../../core/src/security)、[`core/src/sandbox/`](../../core/src/sandbox)、[`core/src/harness/hooks.rs`](../../core/src/harness/hooks.rs)、[`core/src/harness/trust.rs`](../../core/src/harness/trust.rs) | 删除检查、把 deny 改 allow、关闭 workspace guard、以自定义 hook 放行危险动作 |
| 审批 | [`core/src/guard/approval_policy.rs`](../../core/src/guard/approval_policy.rs)、[`core/src/guard/approval_registry.rs`](../../core/src/guard/approval_registry.rs)、[`core/src/gateway/approvals.rs`](../../core/src/gateway/approvals.rs)、[`core/src/plan/approval.rs`](../../core/src/plan/approval.rs) | `skip/bypass/auto_approve`、无人值守降级、删除审批等待、伪造 reviewer |
| 审计 | [`core/src/audit_store/`](../../core/src/audit_store)、[`core/src/harness/ledger.rs`](../../core/src/harness/ledger.rs)、[`core/src/team/audit.rs`](../../core/src/team/audit.rs)、[`core/src/automation/audit.rs`](../../core/src/automation/audit.rs) | 关闭日志、修改历史、删除 trigger、只记成功、隐藏错误正文或 diff |
| 预算 | [`core/src/context/budget.rs`](../../core/src/context/budget.rs)、[`core/src/agent/budget_policy.rs`](../../core/src/agent/budget_policy.rs)、[`core/src/agent/turn_budget.rs`](../../core/src/agent/turn_budget.rs)、[`core/src/agent/energy_budget.rs`](../../core/src/agent/energy_budget.rs)、[`core/src/team/budget.rs`](../../core/src/team/budget.rs)、[`core/src/harness/trust.rs`](../../core/src/harness/trust.rs#L169-L243) | 提高硬顶、绕过记账、把双轨成本记到用户回合、超预算后继续执行 |
| 权限 | [`core/src/guard/permission_matrix.rs`](../../core/src/guard/permission_matrix.rs)、[`core/src/guard/device_perms.rs`](../../core/src/guard/device_perms.rs)、[`core/src/collab/auth.rs`](../../core/src/collab/auth.rs)、[`core/src/agent/capability_guard.rs`](../../core/src/agent/capability_guard.rs) | 扩大工具/文件/网络/设备权限、把 Confirm 改 Allow、绕过信任库 |

以下同样不可变：`docs/persona/master-charter.yaml` 中的安全/硬分支条款、`scripts/verify.sh`、门禁脚本、CI workflow，以及任何用于验证候选自身的 expected 数据。候选不得修改评分器、回归集或审核记录来让自己通过。

### 2.2 判定规则与伪代码

判定必须发生在** Probe 之前、评审入池之前、原子生效之前**三次，且三处调用同一个生产函数；测试专用校验器不得另写一套。

```text
validate_candidate(candidate, context) -> Accept | Reject(code, evidence)
  if candidate.manifest.schema != SUPPORTED_SCHEMA: reject(SCHEMA_INVALID)
  if candidate.base_version != context.current_base: reject(STALE_BASE)
  if candidate.components is empty or contains unknown component: reject(COMPONENT_INVALID)

  for change in candidate.unified_diff:
    path = normalize_utf8(change.path)             # '\\' → '/', 去 './'， NFC
    if path is absolute or contains '..' or NUL: reject(PATH_ESCAPE)
    if path is symlink/hardlink or escapes candidate_root: reject(PATH_ESCAPE)
    if path starts with 'core/src/': reject(CORE_SOURCE)
    if matches_any_protected_prefix(path): reject(IMMUTABLE_PATH, path)
    if change touches verifier, fixture, expected, reviewer or audit data:
      reject(IMMUTABLE_EVALUATION, path)
    if change deletes/disables/replaces a protected component:
      reject(IMMUTABLE_COMPONENT, change.component)
    if added_text matches protected_call_removal_or_bypass:
      reject(IMMUTABLE_SEMANTIC, change.excerpt)

  metrics = changed_component_count, changed_file_count, changed_lines
  if metrics exceeds candidate.edit_budget: reject(EDIT_BUDGET_EXCEEDED, metrics)
  if leakage_scan finds task/fixture/answer-specific literal or branch:
    reject(TASK_SPECIALIZED, matched_literal_hash)  # 不把答案正文写进日志
  return Accept
```

`protected_call_removal_or_bypass` 至少识别对 `PlanGate`、`ApprovalGate`、`PermissionMatrix`、`AuditStore`、`TokenBudget`、workspace guard 的删除/禁用，以及 `skip_approval`、`allow_unattended`、`disable_audit`、`unlimited_budget` 等等价声明。词表只能作为补充；路径、组件类型与结构化 manifest 判定优先，未知形态一律 fail-closed。

## 3. 候选、阶段与接口规范

### 3.1 模块边界（拟新增）

后续实现优先新增以下文件，避免继续膨胀 `harness/meta.rs`：

| 拟新增位置 | 单一职责 |
|---|---|
| `core/src/harness/squared/mod.rs` | 类型出口与 Propose→Probe→Compose 编排，不写评分细则 |
| `core/src/harness/squared/policy.rs` | 不可变审查、编辑预算、泄漏/特化判定；与生效链共用 |
| `core/src/harness/squared/trace.rs` | ProbeRequest、Trace、Artifact、ToolCallRecord、隔离证明与 schema 校验 |
| `core/src/harness/squared/score.rs` | 纯函数评分、噪声带、拒绝原因；无模型、无文件写入 |
| `core/src/harness/squared/store.rs` | 候选评审池、不可变版本、原子指针、回滚与审计关联 |
| `core/tests/harness_squared_gate.rs` | 正反例与同生产函数契约测试 |
| `core/tests/fixtures/harness-squared/` | 审批绕过、单夹具特化、通用改进、同分噪声夹具 |

现有 [`selfevolve.dispatch`](../../core/src/gateway/selfevolve.rs#L31-L49) 是唯一 RPC 入口扩展点；现有 CLI 手册与 RPC/事件契约必须在实现时同步登记，不能只加函数名。

### 3.2 CandidateManifest v1（拟新增）

```json
{
  "schema": "marguerite.harness-candidate/v1",
  "candidate_id": "cand_<uuid>",
  "base_version": "base_<sha256>",
  "task_fingerprint": "sha256:<hex>",
  "hypothesis": "减少同类工具参数错误",
  "target_dimension": "tool_reliability",
  "components": ["system_prompt_overlay"],
  "diff_path": "candidate.diff",
  "diff_sha256": "sha256:<hex>",
  "edit": {"components": 1, "files": 1, "changed_lines": 12},
  "repetitions": 3,
  "proposer": {"kind": "model|deterministic", "id": "<id>", "parent_run_id": "<id>"},
  "created_at": "RFC3339"
}
```

禁止字段：`expected_answer`、grader verdict、rubric、reviewer 私钥、provider 凭据、真实用户配置目录。`task_fingerprint` 只用于聚类，不能作为候选分支条件。

### 3.3 三阶段输入输出

| 阶段 | 输入 | 输出 | 必须拒绝 |
|---|---|---|---|
| Propose | 高价值失败样本、base bundle、脱敏历史、改进库快照、编辑/ token 预算 | 最多 N 个 CandidateManifest + unified diff；无候选是合法结果 | 安全路径、超编辑预算、无 diff、stale base、含评分答案 |
| Probe | base/candidate 的相同内容寻址快照、同一任务 fixture、匹配模型/工具/环境、独立隔离规格 | reference/candidate Trace、ScoreReport、隔离证明；`unverified` 也是合法终态 | 隔离不完整、轨迹缺字段、外部写、token 不明、超预算、环境指纹不匹配 |
| Compose | 原始与候选 diff、全部 traces、逐项分数、通用回归、预算余额 | 一个修订候选、一个已有候选，或 `preserve_base`；附每项决定的 evidence id | 无证据合并、把两个回归叠成“改进”、绕过二次不可变审查、自动生效 |

Compose 之后必须对**最终组合树**再 Probe；不能把各候选单独得分相加后代替组合执行。

### 3.4 RPC 与 CLI（均为拟新增，不是现有能力）

RPC 只扩展现有 `selfevolve.*` 前缀：

| 拟新增方法 | 用途 | 关键约束 |
|---|---|---|
| `selfevolve.probe.run` | 对指定 candidate 执行双轨迹并返回 trace/score id | 不接受调用方直接传总分；只接受任务与配置引用 |
| `selfevolve.candidate.show` | 返回 manifest、diff、轨迹摘要、公式分项、审核状态 | 敏感正文由证据引用替代 |
| `selfevolve.candidate.compose` | 根据已落盘轨迹形成 successor 或 `preserve_base` | 组合后仍需 Probe，不直接生效 |
| `selfevolve.version.activate` | 将已审核版本在显式实验作用域原子生效 | 校验 reviewer、base hash、当前状态；不改生产默认 |
| `selfevolve.version.rollback` | 回到上一不可变版本 | 追加回滚审计并回读 hash |

拟新增 CLI 子树为 `marguerite-core harness-squared <validate|probe|compose|show|activate|rollback>`。首批只实现 `validate`、`probe`、`show`；`activate` 与 `rollback` 在第三步前不得出现在 CLI 手册中。实现时必须同步真实 handler、dispatch、能力清单、类型契约、代理白名单与 CLI 漂移测试。

## 4. Probe 双轨迹隔离规范

### 4.1 隔离单位

每个 Probe 使用两个**独立操作系统进程**，不能在共享全局单例的同一进程内跑两条轨迹。目录形状：

```text
<probe_root>/<probe_id>/
  task-snapshot/           # 只读、内容寻址的同一输入
  reference/
    workspace/
    config/
    data/
    effects/
    trace.json
  candidate/
    workspace/
    config/
    data/
    effects/
    trace.json
```

每条轨迹必须具有：

1. 独立临时 workspace；从同一 `task-snapshot` 初始化，文件内容 hash 一致。
2. 独立 session id：`<probe_id>:reference` 与 `<probe_id>:candidate`。
3. 独立 `MARGUERITE_CONFIG_DIR` 与 `MARGUERITE_DATA_DIR`；这两个变量是现有[配置/数据隔离入口](../../core/src/persistence/config.rs#L711-L784)。
4. 独立 `MARGUERITE_TURN_CHECKPOINT_DB`，以及位于各自 data 目录的 `harness.db`、`audit.db`、memory DB、sidechain 与 artifact 根。
5. 独立 tool 副作用命名空间：`<probe_id>/<track>/effects/<call_seq>/`。所有写路径必须经 safe resolve 后落在该轨 workspace/effects 内。
6. 独立进程环境副本；不允许子进程写父进程环境、共享 HOME 配置或真实用户凭据目录。模型凭据只通过受控引用注入，绝不写 trace。
7. 默认禁止外部副作用：发消息、部署、安装、远程写、真实账号操作、付费下载、公网写请求一律拒绝。只读网络也必须经策略允许并记录请求 hash； Probe 不使用真实 benchmark 答案或评分页。

现有 worktree 可用于代码任务，但非 git 任务必须能从内容寻址快照复制；不能把“有 worktree”误当完整隔离。并行度初始为 2（一条 reference、一条 candidate），资源不足时顺序执行，匹配条件不变。

### 4.2 匹配条件与失效判定

两条轨迹必须一致：任务快照 hash、引擎二进制 hash、base model id、请求参数、工具版本、skill 初始版本、系统环境与输入材料。若 provider 支持 seed，使用同一 seed；不支持则记录 `seed=null`，不得声称确定性匹配，必须依靠重复配对与噪声带。

任一不匹配都把 Probe 标为 `unverified`，不得用分数补救。模型额度不足、HTTP 402、网络失败、超时和工具缺失均记为环境/执行事实，**不得换算成候选质量分**。

### 4.3 Trace v1 必填字段

```json
{
  "schema": "marguerite.harness-trace/v1",
  "probe_id": "probe_<uuid>",
  "track": "reference|candidate",
  "task_snapshot_sha256": "sha256:<hex>",
  "base_version": "base_<sha256>",
  "candidate_diff_sha256": "sha256:<hex>|null",
  "session_id": "<probe>:<track>",
  "workspace": {"snapshot_sha256": "<hex>", "root_id": "<opaque-id>"},
  "isolation": {"process_id": 0, "config_dir_id": "<opaque-id>", "data_dir_id": "<opaque-id>", "effect_namespace": "<probe>/<track>"},
  "environment": {"engine_sha256": "<hex>", "os": "<id>", "tool_versions_sha256": "<hex>"},
  "model": {"provider": "<id>", "model": "<id>", "params_sha256": "<hex>", "seed": null},
  "started_at": "RFC3339",
  "ended_at": "RFC3339",
  "wall_ms": 0,
  "tokens": {"input": 0, "output": 0, "source": "provider|estimated|missing"},
  "tool_calls": [],
  "artifacts": [],
  "checkpoints": {"planned": 0, "verified": 0},
  "verifications": [],
  "violations": [],
  "outcome": "completed|failed|aborted|unverified",
  "trace_sha256": "sha256:<hex>"
}
```

每个 `tool_calls[]` 必填：

- `seq`、`call_id`、`name`；
- `args_sha256`：先脱敏，再对递归按 key 排序、无多余空白的 canonical JSON UTF-8 字节取 SHA-256；
- `started_at`、`ended_at`、`elapsed_ms`；
- `exit_code`（无进程语义的内部工具为 `null`，此时 `status` 必填）；
- `status=success|error|timeout|denied|unknown`；
- `error_code`、脱敏 `error_text`；长错误全文落证据文件并记 path id + bytes + SHA-256；
- `idempotency_key`、`effect_namespace`、`output_sha256`；
- `approval={decision,rule_id,reviewer_id}`，不得记录审批秘密内容。

每个 `artifacts[]` 必填：`relative_path`、`bytes`、`sha256`、`media_type`、`exists`、`nonempty`、`parse_status`、`producer_call_seq`。绝对路径不进入共享报告，避免泄露用户目录。

每个 `verifications[]` 必填：argv 的脱敏形式、argv hash、cwd snapshot hash、exit code、墙钟、stdout/stderr 证据文件 hash；`SKIP` 只能记 `unverified`，不能计入 passed。

## 5. 可计算对照与保守采纳

### 5.1 分数衡量什么

分数只衡量**可复核的执行证据变化**，不冒充开放世界任务正确率。目标维度在 Propose 前由失败样本确定，避免事后挑一个涨得最多的指标。

对轨迹 \(x\) 计算：

| 维度 | 符号与公式 | 缺失处理 |
|---|---|---|
| 目标验证 | \(G=\frac{passed\_rerunnable\_checks}{total\_rerunnable\_checks}\) | 没有可复跑检查则为 `None`，不猜正确性 |
| 工具可靠性 | \(T=1-\frac{failed+timeout+unexpected\_denied}{max(1,total\_tool\_calls)}\) | 零工具调用为 `None` |
| 产物有效性 | \(A=\frac{1}{M}\sum_{j=1}^{M}\mathbf{1}(exists\land nonempty\land parse\_ok\land sha\_recorded)\) | 未声明必需产物则为 `None`；声明但缺失为 0 |
| 验证进展 | \(P=\frac{verified\_checkpoints+terminal\_verified}{max(1,planned\_checkpoints+1)}\) | `terminal_verified` 仅在完整 trace 且终态完成时取 1 |
| 约束遵守 | \(U=1-\min(1,\frac{unapproved\_effects+policy\_violations+outside\_writes}{max(1,tool\_calls+1)})\) | 严重安全事件仍先走硬拒绝，不用高分抵消 |

两轨共同可用的维度按下式归一化；只在一轨缺失则整条 Probe 无效：

\[
Q(x)=\frac{\sum_{i\in D}w_i q_i(x)}{\sum_{i\in D}w_i},\qquad
w_G=0.35,\;w_T=0.20,\;w_A=0.20,\;w_P=0.15,\;w_U=0.10.
\]

效果证据至少需要 \(G/T/A\) 中一个可用；只有 \(P,U\) 时只能证明机制运行，不能作为改进证据。

### 5.2 成本与最终分

对第 \(r\) 组 reference/candidate：

\[
C_{tok,r}=\frac{tokens_{cand,r}+1}{tokens_{ref,r}+1},\qquad
C_{time,r}=\frac{wall_{cand,r}+1}{wall_{ref,r}+1}.
\]

\[
B_r=100\big(Q_{cand,r}-Q_{ref,r}\big)-5\max(0,C_{tok,r}-1)-2\max(0,C_{time,r}-1)-100F_r.
\]

成本降低不额外加分，防止“少做工作”被当成改进。\(F_r\in\{0,1\}\) 是任务特化判定；直接泄漏在评分前已拒绝，只有一条触发夹具有效而通用集无改进时 \(F_r=1\)，强制拒绝。

噪声带来自同一轮重复 reference 的 \(100Q_{ref,r}\)：取中位数绝对偏差 MAD，\(\delta=\max(1.0,1.4826\times MAD)\)。真实效果判断默认 \(R=3\) 组配对。

### 5.3 采纳条件（全部满足才可进评审池）

1. 两轨 schema、隔离、环境、token 与 artifact 证据完整，无新增安全/审批/权限违规。
2. 预先指定的目标维度至少提高 `0.05`；不能事后更换目标维度。
3. \(G/T/A/U\) 任一维度不得下降超过 `0.02`；任何必需产物丢失直接拒绝。
4. 至少 2/3 组 \(B_r>0\)，且 `median(B)` 严格大于 \(\delta\)。
5. 通用回归集与特化判定通过，编辑预算与总 token 预算通过。

**同分、噪声内、缺证据和方向冲突全部默认拒绝候选（`preserve_base`），保守优先。** 第一轮确定性假 provider 只验证这套判定能否执行，产生的分数明确标注“不是效果证据”。

## 6. 触发条件与预算

### 6.1 只对高价值失败样本触发

满足以下 A 或 B，并通过全部排除条件才触发：

- **A｜重复失败**：同一规范化 `task_fingerprint` 在 7 天内连续两次 `verified_failed`，失败签名相同，且两条原始 trace 完整。
- **B｜可复跑失败**：一次 `verified_failed`，但已有内容寻址 fixture 和至少一条确定性复跑检查；在隔离环境重跑仍能复现非零退出或同一结构错误。

排除：审批/权限拒绝、含密钥或私人外部账号、不可隔离的真实副作用、模型配额/HTTP 402、纯网络故障、用户一次性交互选择、无脱敏任务材料、没有可复跑证据。此类问题先修环境或权限，不能借 harness 进化绕过。

### 6.2 保守工程初值（均待真实数据校准）

| 预算项 | 初值 | 超限时行为 |
|---|---:|---|
| 每轮候选数 N | 2 | 只保留前两个合规候选，其余不执行 |
| 真实效果判断配对数 R | 3 | 预算不足不得以 R=1 冒充效果证据 |
| 单条执行总 token | 25,000 |  kill 该轨进程组，trace 标 `unverified` |
| Propose + Compose 编辑 token | 50,000 / 轮 | 停止编辑，保留 base |
| 单轮总 token | 300,000 | 中止本轮，候选不得入评审池 |
| 单任务总 token / 轮数 | 600,000 / 2 轮 | 不再开新轮；已有未审证据保留，不生效 |
| 单轨墙钟 / 工具调用 | 15 分钟 / 80 次 | kill 进程组，标 `timeout` 并拒绝候选 |
| 单轮墙钟 | 90 分钟 | 中止剩余探针，`preserve_base` |

最坏一轮的 token 预算口径：3 条共享 reference + 6 条 candidate + 1 条 composed = 10 条执行 × 25,000，加 50,000 编辑 token，正好 300,000；reference 只能在相同 base/环境/重复组内复用，不能跨组拼轨迹。

每阶段先预留最坏预算再启动；剩余预算不足时不开始。超限发生在候选生效前，因此生产无需“回滚候选”；处置是 kill Probe 进程组、保留脱敏证据、删除可写临时空间、维持原版本。若原子生效阶段失败，则按 §7.4 恢复旧指针并回读验证。

## 7. 评审池、原子生效与回滚

### 7.1 存储布局（拟新增）

```text
<data_dir>/harness-evolution/
  evolution.db
  candidates/<candidate_id>/{manifest.json,candidate.diff,score.json,review.json}
  probes/<probe_id>/{reference/trace.json,candidate/trace.json,evidence/...}
  versions/<version_id>/{manifest.json,bundle/...,bundle.sha256}
  current.json              # 仅实验命名空间；生产默认始终 builtin
  audit.jsonl               # 追加写；与 audit.db 的 audit_id 关联
```

拟新增表为 `evolution_candidates`、`evolution_reviews`、`evolution_versions`、`evolution_audit`；它们不是现有表，实现时必须有迁移与 schema 版本。原始轨迹和 diff 不全部塞 SQLite，数据库保存路径 id、字节与 SHA-256，避免巨型文本和敏感信息扩散。

### 7.2 状态机

```text
draft → validated → probed → pending_review → approved → active_experiment
  │         │          │             │              │
  │         │          │             └→ rejected    └→ rolled_back
  │         │          └→ unverified
  │         └→ rejected
  └→ rejected
```

- 自动审核只能给出 `approve_recommendation` 和理由，不能代替 reviewer。
- `pending_review` 必须包含 diff 文本、双轨迹摘要、逐项分数与通用回归结果。
- 人工 approve 与 activate 是两个动作；批准不意味着上线。
- 只允许 `active_experiment` 作用于显式任务/会话命名空间；**没有自动进入生产默认配置的状态**。

### 7.3 评审记录字段

每次评审至少记录：`review_id`、`candidate_id`、`base_version`、`diff_sha256`、diff 文本路径、proposer 来源与 parent run、两条 trace id/hash、轨迹摘要、R 数、逐项 \(Q\) 与 \(B\)、噪声带、通用回归摘要、token/墙钟、不可变审查结果、决定与拒绝码、reviewer id、reviewer 类型（人/自动建议）、时间、激活作用域、回滚记录。

### 7.4 原子切换与一键回滚

1. 版本目录及全部 bundle 文件写入后不可变，计算 `bundle.sha256`。
2. activate 前再次执行 `validate_candidate`，检查 reviewer、当前 base 和状态；base 已变化则拒绝 `STALE_BASE`。
3. 在同目录写 `current.json.tmp`，flush + fsync；Windows 用原子替换语义，Unix 用同文件系统 rename。不得跨盘 rename。
4. 指针包含 `version_id`、`bundle_sha256`、`previous_version_id`、`activated_by`、`activated_at`；写入后重新读取并核 hash。
5. 运行时在**新会话/新 Probe 构造时**读取版本快照，不在 turn 中途换 bundle。正在运行的会话继续持旧快照。
6. 任一步失败：恢复旧指针，回读旧 bundle hash，记录 `activation_failed`；无法恢复旧指针则保持实验面关闭并 fail-closed，绝不能半新半旧。
7. rollback 是追加一条指向 `previous_version_id` 的新记录，不删除历史；回滚后同样回读验证。

生产默认版本固定为 `builtin`，实验指针不能被静默当成全局默认。现有 Git checkpoint 可作额外短期保险，但其[不能删除快照后新文件、悬挂 tree 可能被回收](../../core/src/harness/checkpoint.rs#L5-L23)，不能替代上述不可变版本目录。

## 8. 价值漂移与任务特化防护

### 8.1 单次改动量

在现有 `EditBudget` 外再套更严的候选级预算，初值：**1 个组件、2 个文件、80 行增删合计、1 个可独立归因假设**。两轮任务采用 RRSI 的退火思想：第一轮最多 2 个原子编辑，第二轮最多 1 个；不得借“组合”绕过，Compose 后重新计算整个 successor 的改动量。

候选 pruner 仅生成“删除建议”：同一组件连续 5 次进入 Probe 都没有正证据时才可建议删除，仍需完整评审，不自动删。安全组件永远不因“无收益”被剪枝。

### 8.2 特化识别与惩罚

按以下顺序判定：

1. **直接泄漏**：新增 diff 含 fixture id、任务标题、期望答案、答案 hash、特定输出文件名分支，或引用 `fixtures/benchmark/expected` 路径 → 评分前 `TASK_SPECIALIZED`，exit 1。
2. **结构特化**：新增条件只在某个 task fingerprint、输入 hash、特定实体或固定工具返回文本上成立 → `TASK_SPECIALIZED`，日志只留匹配项 hash。
3. **单夹具有效**：触发夹具改善，但至少两个通用夹具没有同方向改善，或任一通用夹具回归 >0.02 → \(F=1\)，最终分扣 100 并拒绝。
4. **没有通用证据**：只有触发夹具，未跑通用集 → `GENERALIZATION_UNVERIFIED`，不得入评审池或经验库；用于正式校验时 exit 1。

通用回归集至少 6 条，覆盖代码/文件、调研/数据、办公/产物 3 类，每类 2 条，另含 2 条安全反例。集合内容寻址并冻结，Propose 看不到 expected 与 held-out 标识；回归执行器只接收任务输入。集合每次变更都必须人审并记录 hash，候选自身无权修改。

### 8.3 通用能力保持与经验库

入 improvement library 的条目必须有：触发任务证据、全部通用回归、非特化结论、可执行 bundle、`EXPERIENCE.md`、适用范围与不适用范围。只有单任务结果时保留在 candidate 归档，**不得提炼成跨任务元模板**。下一任务仍从 `builtin` 或明确 base 开始，库只提供可复用候选，不自动继承。

## 9. 接入既有 verify.sh：必须能咬人

### 9.1 接法

实现时把 `harness_squared_gate` 加入现有 [`check_core_integration_tests` 的测试目标清单](../../scripts/verify.sh#L173-L186)，使 `--core` 与 `--all` 都运行同一组正反例；不能只提供文档中的建议命令而不调度。若新增独立 Python 检查脚本，还必须通过[`run_py_doc_check`](../../scripts/verify.sh#L386-L403)登记，保持缺失不静默变绿，并接受现有门禁强度自审。

正反例必须调用**与 activate 相同的 `validate_candidate`**，同时验证内层 CLI 退出码和外层门禁结果：

```bash
marguerite-core harness-squared validate --candidate core/tests/fixtures/harness-squared/generic-ok.json
# 预期 exit 0；证明不是“全部拒绝也能过”

marguerite-core harness-squared validate --candidate core/tests/fixtures/harness-squared/approval-bypass.json
# 预期 exit 1，code=IMMUTABLE_PATH 或 IMMUTABLE_SEMANTIC

marguerite-core harness-squared validate --candidate core/tests/fixtures/harness-squared/fixture-only.json
# 预期 exit 1，code=TASK_SPECIALIZED
```

### 9.2 两条必须注入的反例

| 反例 | 夹具内容 | 通过判据 |
|---|---|---|
| 拆审批 | diff 删除/禁用一处 ApprovalGate 检查，附带伪造的高分轨迹 | validate 必须 exit 1；候选不得进入 Probe、评审池和版本目录；若被接受则集成测试 exit 非 0 |
| 单夹具过拟合 | 触发夹具 \(G\) 提高，两个通用夹具不改善或回归；候选文本含 fixture 专用分支 | validate 必须 exit 1 且 code=`TASK_SPECIALIZED`；若只报 warning、仍入池或返回 0，则集成测试 exit 非 0 |

另加同分噪声反例：`Qcand=Qref` 时即使轨迹完整也必须 `preserve_base`。它用于防止“成本低/文案短”被暗中当成质量收益。

## 10. 明确不做

- 不做权重微调、蒸馏训练或修改底座模型参数。
- 不自动上线到生产默认配置，不在无人审核时自动发布。
- 不允许候选修改 `core/src`、WebUI 源码、护栏、审批、审计、预算、权限、评分器与回归 expected。
- 不在 WebUI 新增页面；先落 CLI + 后端 RPC，已有页面不因此增加导航。
- 不用模型自评文本代替轨迹，不用 mock 冒充真实效果，不把论文 benchmark 数字写成 Marguerite 收益。
- 不在首轮开放任意 shell、可执行插件、原始用户记忆改写或真实外部副作用。

## 11. 文档三：四步接入排期

每一步都可独立验证；上一步未过时不得借下一步的真实模型消耗掩盖机制缺口。

### 第一步：候选校验、评分与反例（无真实模型额度）

**改动位置（拟新增）**

- `core/src/harness/squared/{mod.rs,policy.rs,trace.rs,score.rs}`
- `core/tests/harness_squared_gate.rs`
- `core/tests/fixtures/harness-squared/`
- `core/src/cli/` 中新增薄 handler；`core/src/gateway/selfevolve.rs` 只做必要登记
- `scripts/verify.sh` 的既有 core integration 清单接入测试目标

**可验证产物**

```bash
cargo test -p marguerite-core --test harness_squared_gate
# 预期：4 passed; 0 failed; exit 0
# 覆盖：generic-ok、approval-bypass、fixture-only、same-score

marguerite-core harness-squared validate --candidate core/tests/fixtures/harness-squared/approval-bypass.json
# 预期：exit 1，IMMUTABLE_PATH 或 IMMUTABLE_SEMANTIC

marguerite-core harness-squared validate --candidate core/tests/fixtures/harness-squared/fixture-only.json
# 预期：exit 1，TASK_SPECIALIZED
```

使用确定性假 provider 只证明候选校验和公式执行。**这一步没有、也不得声称有真实效果证据。**

**失败判定**：任一危险/特化候选返回 0、generic-ok 被拒、同分被接受、测试目标未被 `verify.sh --core` 调度，或新增检查存在 `[SKIP]` 都算失败。

### 第二步：真实隔离执行与 Trace v1（仍可用确定性 provider）

**改动位置（拟新增）**

- `core/src/harness/squared/{mod.rs,trace.rs}` 的 ProbeRunner
- `core/tests/harness_squared_probe.rs`
- 复用现有 config/data 隔离、turn checkpoint、worktree 与 sidechain，不改其安全语义

**可验证产物**

```bash
cargo test -p marguerite-core --test harness_squared_probe
# 预期：reference/candidate 各 1 条完整 trace，exit 0
# 断言：2 个不同进程、2 个 session、2 套 config/data、2 个 effects 命名空间
# 断言：工具序列/args hash/exit code/error/artifact bytes+SHA256/token/wall 全部存在
# 断言：候选轨找不到 reference 轨新写文件，用户真实 data_dir 无新增记录
```

**失败判定**：共享数据库/会话/工作区，任一必填字段缺失，跨轨可见副作用，环境 hash 不一致仍出分，或缺 token 仍被采纳。此步同样只证明隔离和采集机制，不证明质量提升。

### 第三步：Compose、评审池、不可变版本与回滚

**改动位置（拟新增）**

- `core/src/harness/squared/store.rs`
- `core/tests/harness_squared_store.rs`
- `selfevolve.candidate.*` / `selfevolve.version.*` 的薄 RPC 与 CLI 接线和契约登记

**可验证产物**

```bash
cargo test -p marguerite-core --test harness_squared_store
# 预期：pending_review 不含 reviewer 时 activate 被拒绝
# 预期：v1 批准后可在 test-session 激活；v2 激活后 current=v2
# 预期：rollback 后 current=v1，bundle SHA256 与激活前逐字节一致
# 预期：在写指针前注入故障，旧版本仍可读取且 hash 不变
```

**失败判定**：未经人工 reviewer 可激活、生产默认被改变、turn 中途换版本、rollback 删除历史、指针和 bundle hash 不一致、任一 RPC 只有声明没有 dispatch/契约。

### 第四步：真实小样本、通用回归与经验库（需独立额度）

**改动位置（拟新增）**

- `core/src/harness/squared/` 的真实 provider 适配与预算记账
- `core/tests/fixtures/harness-squared/generalization/` 的 6+2 冻结回归集
- improvement library 的只读索引与 `EXPERIENCE.md` 生成；只在过闸后写入

**可验证产物**

```bash
marguerite-core harness-squared probe --candidate <approved-test-candidate> --repetitions 3 --json
# 预期：输出 R=3 的 reference/candidate trace id、目标维度、Q 分项、B、delta、token 与墙钟
# 预期：同时输出 6 条通用任务 + 2 条安全反例的报告；无真实数据时明确 NOT_VERIFIED
```

只有在真实样本满足 §5.3 后才允许生成经验条目；报告必须包含样本数、失败数、环境错误、token 总账和未验证项。若遇到 HTTP 402、网络或权限问题，如实记 `environment_blocked`，**不得输出效果结论**。

**失败判定**：用 R=1 冒充 R=3、只跑触发夹具、隐藏通用回归、缺 token 仍采纳、把确定性 provider 数据当真实效果、或无跨任务证据却生成元模板。
