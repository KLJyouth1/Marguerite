# Rust GDR 匹配校验：精确守卫、权限、容量与淘汰

> 日期：2026-11-06  
> 状态：**目标伪代码；未实现、未编译、未运行。**  
> 范围：在 [`02-controller-pseudocode.md`](02-controller-pseudocode.md) 的多入口框架下，进一步固定 Rust 守卫的短路顺序、权限标签、完整轨迹漂移、高危二次确认、检索预算与容量维护。  
> 默认值来源：全部为 **D（本设计保守初值）**，不是论文指标或 Marguerite 实测。

## 1. 判定不变量

1. `hit` 必须同时满足：当前快照可信、唯一候选、资产内容完整、非高危、校验状态有效、权限满足、统计合格、质量不低于同口径基线、任务计划完整、参数完全一致、**模型身份逐项一致**、工具/插件/schema 一致、完整前置轨迹一致、文件指纹一致、其余前置条件通过、写前审计成功。
2. 任何 `unknown`、缺字段、I/O 错误、权限服务错误、哈希错误、超时、额外证据或新分支都不能转成 hit。按 fail-closed 返回 miss/recommend，并走原生 LLM。
3. 匹配键不是向量。允许用 B-tree 精确索引快速找候选，禁止把向量相似度、文本近似或模型判断加入自动复用判定。
4. 高危工具永不自动复用。即使用户给过确认，也只能批准**本次原生 LLM 提出的同一动作**，不能让后续 EDG 节点继承自动放行。
5. 权限标签是节点所需的最小权限，不是资产作者的全部权限。导入者必须用自己的当前权限重新满足每一项；缺失即 miss。
6. EDG 只替代重复推理。`mandatory_steps` 与 `verification_plan` 在命中后照常执行；当前计划缺少任一步直接 miss，质量低于基线仅推荐并保留 `regression_case`。

## 2. 守卫顺序与短路理由

顺序按“先证明资产可信 → 廉价安全拒绝 → 精确值比较 → 有界 I/O → 写前审计”排列。任何一步失败立即停止，后续检查不执行；审计记录首个失败及此前已完成的检查。

| 顺序 | 检查 | 失败码 | 为什么在这里短路 |
|---:|---|---|---|
| 0 | 功能开关、当前快照根与 kill list | `DISABLED` / `SNAPSHOT_INVALID` / `RETIRED` | 快照不可信时不能相信其中任何节点 |
| 1 | `receipt_hash + pre_trace_hash` 精确索引；有动作约束时再加 `params_schema_hash` | `NO_CANDIDATE` / `AMBIGUOUS_CANDIDATE` | 只走部分索引，最多读取 5 个候选；不做全库扫描 |
| 2 | 快照成员、`content_sha256`、`guard_hash` | `ASSET_HASH_MISMATCH` | 防止篡改后的动作名或权限标签进入后续判定 |
| 3 | 高危、来源未知、非只读/不确定工具 | `HIGH_RISK_BLOCKED` / `TOOL_NOT_REUSABLE` | 最廉价且最重要的安全拒绝，不做文件 I/O |
| 4 | `raced_passed`、非 tombstone、版本可激活 | `NOT_VERIFIED` / `RETIRED` | 未验证资产不得进入执行资格 |
| 5 | 权限元数据重新推导 + 当前用户逐项授权 | `PERMISSION_METADATA_MISMATCH` / `PERMISSION_DENIED` | 未授权时连参数、文件和案例详情都不应继续暴露 |
| 6 | 样本量、成功率、误判率、置信分 | `LOW_CONFIDENCE` | 只能案例推荐；推荐内容仍受第 5 步权限约束 |
| 7 | 同指标质量样本、当前分数与原生基线 | `QUALITY_BELOW_BASELINE` / `QUALITY_EVIDENCE_MISSING` | 质量不足或低于基线仅推荐，不能用 token 节省掩盖质量回退 |
| 8 | 动作名、参数 schema、具体参数完整 hash | `ACTION_CHANGED` / `PARAMS_SCHEMA_CHANGED` / `PARAMS_CHANGED` | 任一参数差异立即 miss，不做“近似相同”解释 |
| 9 | **模型 provider、model、revision、量化档、上下文配置**；随后检查工具、插件、Skill 快照、schema 与运行时版本 | `MODEL_DRIFT` / `TOOL_VERSION_CHANGED` / `PLUGIN_CHANGED` / `SKILL_SNAPSHOT_CHANGED` | 防止把旧模型的推理结果当成新模型可用结果，也防止旧决策在新工具面上执行 |
| 10 | 从可信 TraceAccumulator 重算完整前置轨迹、分支与证据游标 | `PRE_TRACE_CHANGED` / `NEW_EVIDENCE` / `BRANCH_CHANGED` | 防止只比较最近一条轨迹而漏掉早期漂移 |
| 11 | 当前计划的 mandatory/verification 步骤集合与定义 hash | `PLAN_UNAVAILABLE` / `PLAN_INCOMPLETE` | 缺少任一步或降低验证强度直接 miss，不能先命中再省步骤 |
| 12 | 逐项重算文件指纹、工作目录、OS 和其他前置条件 | `FILE_FINGERPRINT_CHANGED` / `ENV_CHANGED` / `PRECONDITION_FAILED` | 有界磁盘 I/O 放在最后；任一文件错误都不能跳过 |
| 13 | 写前审计与执行 ticket | `AUDIT_UNAVAILABLE` | 审计未提交则没有 hit，底层工具调用次数必须为 0 |
| 14 | 原生派发前二次检查 3、5、7、8、9、10、11、12、快照代际 | `STALE_REUSE_TICKET` | 关闭检查后到执行前的 TOCTOU 窗口 |

`LOW_CONFIDENCE` 与 `QUALITY_BELOW_BASELINE` 返回 `recommend` 而不是 `hit`；计划缺失及其他安全类失败返回 miss 或 blocked。推荐不得包含当前用户无权限看到的文件内容、参数或轨迹详情。

## 3. 参数与轨迹的精确编码

### 3.1 参数

- `params_schema_hash = SHA256(JCS(action_params_schema))`。
- `action_params_hash = SHA256(JCS(action_params))`；对象键排序、数组保序、重复键拒绝、字符串不做 trim、可选键不因“等于默认值”而省略。
- 数字与字符串是不同类型；`1` 与 `"1"` 必 miss。新增/删除一个键、改数组顺序、改路径一个字符、改布尔或 null 都 miss。
- `action_params IS NULL` 或 `action_params_hash IS NULL` 时，节点只能推荐，不能自动复用。
- 当前参数先用节点 `action_params_schema` 做严格校验，再比较 hash。校验失败返回 `PARAMS_SCHEMA_INVALID`，不能让调用方类型纠正逻辑把值改写后命中。

### 3.2 完整前置轨迹

使用域分离的链式哈希覆盖从 thread 根到当前节点的**完整**序列：

```text
trace_head_0 = SHA256("MARGUERITE_EDG_TRACE_V1\0" + JCS(root_projection))
trace_head_n = SHA256(
    "MARGUERITE_EDG_TRACE_V1\0" +
    trace_head_(n-1) + "\0" +
    JCS(canonical_step_n)
)
pre_trace_hash = trace_head_n
```

每个 `canonical_step` 包含 ordinal、逻辑分支、observation producer/content hash、节点内容 hash、动作名、参数 schema/具体参数 hash、结果状态/hash、工具面 hash、Skill 快照 hash。任何前置步骤改变都会改变最终 head，不能通过只改中间一条记录而不改变 head。

运行时只信任宿主维护的 `TraceAccumulator`：每真实执行一步追加一次，调用方不能直接提交一个 head。冷启动从已持久化轨迹重算；热路径只哈希新增步骤。这样完整轨迹校验的摊销成本是 O(新增步骤)，不是每轮 O(全部历史)。

### 3.3 模型身份的严格匹配

- 环境指纹必须同时包含 `provider`、`model`、`revision`、`quantization` 与 `context`（至少 `context_window / max_tokens / thinking / wire_api`）。任一字段或 context 键值变化直接 `MODEL_DRIFT`，不做同系列、相似量化或近似版本匹配。
- `revision=weights-sha256:<digest>` 只在拿到真实权重 / 本地模型 digest 时使用；`provider:<version>` 只用于 provider 明确给出的版本；其余只能写 `surrogate:<stable-id>`，并记录替代原因。未知 revision、未知量化、缺 context 字段一律 fail-closed。
- surrogate 只能固定当前声明的 profile / endpoint 配置，不能证明云端别名背后的权重未变。它的漏判风险是 provider 静默换代、digest 未采集或量化标签虚报；因此可探测 digest 时必须重新采集并触发新指纹，不能把 surrogate 当成精确权重证明。
- **harness 层的复用不能替代模型层的能力提升**；模型层自我改进越频繁，harness 层越要靠严格守卫而不是靠经验判断。
- 2026-11-07 核验：此前 EDG `env_fingerprint` schema 无模型维度，是设计缺口，不是实现遗漏。本设计补齐后，模型身份既进入指纹，也作为 `GuardSpec / Receipt` 的显式字段再次比较，覆盖调用方忘重算指纹的错误路径。

## 4. 权限标签语义

示例：

```json
{
  "permission_version": "edg-permission/v1",
  "required": [
    { "capability": "tool", "name": "read_file", "action": "read", "resource": "workspace" },
    { "capability": "fs", "name": "workspace", "action": "read", "resource": "relative:docs/design" }
  ]
}
```

`permission_hash` 对该对象的规范化内容计算。判定分两层：

1. **元数据防伪**：由当前策略根据动作、工具来源和资源重新推导 `required`。若节点自报标签比推导结果更少、资源更宽或版本不同，返回 `PERMISSION_METADATA_MISMATCH`，防止资产作者手工删掉权限。
2. **当前授权**：当前用户的 `EffectivePermissions` 必须逐项 `satisfies(requirement, ResourceContext)`。这里是“当前权限覆盖所需最小权限”，不是要求用户权限集与作者逐字相等；但资源包含关系必须单调，不能把 `relative:docs/design` 扩成整个 home 或另一个工作区。

权限服务不可用、未知 capability、路径规范化失败、当前用户/组织/thread 任一缺失都 fail-closed。即使当前用户拥有支付/删除等更大权限，第 3 步高危锁仍然拒绝自动复用。

## 4.1 计划完整性与质量门槛

`mandatory_steps` 和 `verification_plan` 是节点执行契约，不是可供命中后省略的提示。计划完整性按**步骤 ID + 定义 hash + 顺序/依赖**逐项比较；额外当前步骤可以存在，但任一必需步骤缺失、同名定义变弱或验证项减少都返回 `PLAN_INCOMPLETE`。宿主尚未给出确定计划时返回 `PLAN_UNAVAILABLE`，不能先调用 LLM 补计划再计算节省。

```rust
fn check_plan_completeness(node: &EdgNode, current: &TaskPlan)
    -> Result<GuardCheck, GuardCheck>
{
    if current.is_unresolved() {
        return Err(GuardCheck::failed(ReasonCode::PLAN_UNAVAILABLE));
    }
    if node.mandatory_steps.is_empty() || node.verification_plan.steps.is_empty() {
        return Err(GuardCheck::failed(ReasonCode::PLAN_INCOMPLETE));
    }
    for required in node.mandatory_steps.iter().chain(node.verification_plan.steps.iter()) {
        let actual = current.find(required.step_id)
            .ok_or_else(|| GuardCheck::failed(ReasonCode::PLAN_INCOMPLETE))?;
        if actual.definition_hash != required.definition_hash
            || !actual.order_and_dependencies_satisfy(required)
            || actual.verification_strength < required.verification_strength
        {
            return Err(GuardCheck::failed(ReasonCode::PLAN_INCOMPLETE));
        }
    }
    GuardCheck::passed(ReasonCode::PLAN_COMPLETE)
}
```

命中后的原生顺序固定为：真实动作 → mandatory steps → verification plan → 后置条件 → 同指标质量比较 → 审计收尾。步骤依赖失败时按原计划中止，剩余步骤标为未完成而非已完成；任何跳过或未完成都使 `verification_passed=false`、`benefit_eligible=false`。

`quality_metric` 定义 pass@1、产物完整度、可运行性或其他确定性量法；`quality_baseline` 来自不复用 EDG 的原生执行，`output_quality_score` 来自相同指标和验证计划的复用执行。样本少于 20 次（D）、指标/基线/分数缺失或分数低于基线时仅推荐。跌破基线或低于 `previous_output_quality_score` 都必须写 `regression_case`，保留前后分数、计划、样本引用和收紧状态；只有跌破基线才强制仅推荐，任何下降都不能静默删除。

`token_saved_est` 只在 `verification_passed && quality_paired && !regression_case && output_quality_score >= quality_baseline` 时累计。报表必须同时给 token 与质量对照；没有质量对照的 token 数字不是收益。

## 5. Rust 匹配伪代码

以下是目标逻辑，不是现有实现。`Miss` 携带首个失败和脱敏 `GuardReport`；所有 DB/文件 I/O 都有总预算并放入有界 blocking pool。

```rust
struct MatchInput {
    actor: ActorContext,                 // user/org/thread 三者必须真实存在
    receipt: ReceiptMatchProjection,
    trace: TraceAccumulatorView,         // 宿主可信，不接受调用方自报 head
    action_constraint: Option<ActionConstraint>,
    effective_permissions: EffectivePermissions,
    resource_context: ResourceContext,
    current_plan: TaskPlan,                // 宿主已确定；缺失时 PLAN_UNAVAILABLE
}

enum GdrOutcome {
    Hit(VerifiedReuseTicket),
    Miss(GuardReport),
    Recommend { report: GuardReport, case: SanitizedCase },
}

struct GuardReport {
    receipt_hash: Sha256,
    pre_trace_hash: Sha256,
    checks: Vec<GuardCheck>,             // 只含 expected/actual hash 与安全错误码
    first_failure: Option<ReasonCode>,
    lookup_duration_ms: u64,
    guard_duration_ms: u64,
}

async fn gdr_match(
    input: MatchInput,
    stores: &DomainStores,               // thread → personal → org → community
    policy: &PolicyEngine,
    risk: &HighRiskPolicy,
    audit: &AuditWriter,
    budget: MatchBudget,
) -> GdrOutcome {
    let started = MonotonicClock::now();
    let mut report = GuardReport::new(&input, started);
    if !policy.edg_enabled(&input.actor) {
        return report.miss(ReasonCode::DISABLED);
    }

    // 由宿主可信轨迹重算，绝不读取 input 中调用方自报的 pre_trace_hash。
    let pre_trace_hash = input.trace.verified_head();
    report.pre_trace_hash = pre_trace_hash;
    let receipt_hash = sha256_jcs(&input.receipt);
    report.receipt_hash = receipt_hash;

    let snapshot = match stores.current_verified_snapshot().await {
        Ok(value) => value,
        Err(error) => return report.miss(error.safe_reason()),
    };
    // kill list 已在 snapshot 验证时校验完整性；具体节点 tombstone 在候选读取后检查。

    // SQL 使用 idx_*_edg_exact_active 部分索引；LIMIT candidate_cap+1 = 5。
    let candidates = match timeout(budget.lookup, stores.lookup_exact(
        snapshot.id,
        receipt_hash,
        pre_trace_hash,
        input.action_constraint.as_ref().map(|v| v.params_schema_hash),
        DomainOrder::ThreadPersonalOrganizationCommunity,
        Limit(5),
    )).await {
        Ok(Ok(values)) => dedupe_by_content_sha256(values),
        Ok(Err(error)) => return report.miss(error.safe_reason()),
        Err(_) => return report.miss(ReasonCode::LOOKUP_TIMEOUT),
    };
    if candidates.is_empty() {
        return report.miss(ReasonCode::NO_CANDIDATE);
    }
    if candidates.len() != 1 {
        return report.miss(ReasonCode::AMBIGUOUS_CANDIDATE);
    }
    let node = candidates.into_exact_one().unwrap();

    macro_rules! require {
        ($check:expr, $code:expr) => {
            match $check {
                Ok(check) => report.push(check),
                Err(check) => return report.fail($code, check),
            }
        };
    }

    require!(snapshot.verify_member(&node), ReasonCode::SNAPSHOT_INVALID);
    require!(node.verify_content_and_guard_hash(), ReasonCode::ASSET_HASH_MISMATCH);

    // 高危先于任何详细参数/文件检查；成功率和确认 token 均不能覆盖。
    require!(risk.ensure_read_only_deterministic(&node.action),
             ReasonCode::HIGH_RISK_BLOCKED);
    require!(node.verification_status == VerificationStatus::RacedPassed
             && !snapshot.is_tombstoned(&node), ReasonCode::NOT_VERIFIED);

    // 先重新推导所需权限，再检查当前 actor，不信任节点自报的较低权限。
    let derived = match policy.derive_required_permissions(
        &node.action, &input.resource_context,
    ) {
        Ok(value) => value,
        Err(error) => return report.miss(error.safe_reason()),
    };
    require!(derived == node.permission_tags,
             ReasonCode::PERMISSION_METADATA_MISMATCH);
    require!(input.effective_permissions.satisfies_all(
        &derived, &input.actor, &input.resource_context,
    ), ReasonCode::PERMISSION_DENIED);

    if node.action_params.is_none() || node.action_params_hash.is_none() {
        let case = node.sanitize_case_for(&input.actor, &derived);
        return report.recommend(ReasonCode::MISSING_ACTION_PARAMS, case);
    }
    if !node.stats.meets_auto_reuse_thresholds(policy.thresholds()) {
        let case = node.sanitize_case_for(&input.actor, &derived);
        return report.recommend(ReasonCode::LOW_CONFIDENCE, case);
    }
    if !node.stats.meets_quality_baseline(
        &node.quality_metric, node.quality_baseline, policy.min_quality_samples(),
    ) {
        let case = node.sanitize_case_for(&input.actor, &derived);
        return report.recommend(ReasonCode::QUALITY_BELOW_BASELINE, case);
    }

    require!(check_action_name(&node, &input.action_constraint),
             ReasonCode::ACTION_CHANGED);
    require!(check_params_schema(&node, &input.action_constraint),
             ReasonCode::PARAMS_SCHEMA_CHANGED);
    require!(check_concrete_params_exact(&node, &input.action_constraint),
             ReasonCode::PARAMS_CHANGED);
    require!(check_tool_plugin_skill_versions(&node, &input.receipt),
             ReasonCode::TOOL_VERSION_CHANGED);

    let fresh_trace = input.trace.recompute_from_trusted_steps();
    require!(fresh_trace.full_prefix_equals(node.pre_trace_hash),
             ReasonCode::PRE_TRACE_CHANGED);
    require!(fresh_trace.no_new_evidence_or_branch(&node),
             ReasonCode::NEW_EVIDENCE);
    match check_plan_completeness(&node, &input.current_plan) {
        Ok(check) => report.push(check),
        Err(check) => {
            let reason = check.reason_code();
            return report.fail(reason, check);
        }
    }

    let io_result = timeout(budget.guard_io, async {
        check_file_fingerprint_bounded(&node, &input.resource_context, budget.files).await?;
        check_environment_and_preconditions(&node, &input.receipt).await
    }).await;
    match io_result {
        Ok(Ok(check)) => report.push(check),
        Ok(Err(check)) => return report.fail(ReasonCode::ENV_CHANGED, check),
        Err(_) => return report.miss(ReasonCode::GUARD_TIMEOUT),
    }

    let ticket = VerifiedReuseTicket::new(snapshot, node, receipt_hash, pre_trace_hash);
    match timeout(budget.audit_write, audit.write_hit_intent(&ticket, &report)).await {
        Ok(Ok(receipt)) => {
            ticket.attach_audit_receipt(receipt);
            GdrOutcome::Hit(ticket)
        }
        _ => report.miss(ReasonCode::AUDIT_UNAVAILABLE),
    }
}

async fn revalidate_ticket(
    ticket: &VerifiedReuseTicket,
    current: &MatchInput,
    stores: &DomainStores,
    policy: &PolicyEngine,
    risk: &HighRiskPolicy,
) -> Result<(), StaleTicket> {
    risk.ensure_read_only_deterministic(&ticket.node.action)?;
    stores.ensure_snapshot_unchanged(ticket.snapshot_id).await?;
    let required = policy.derive_required_permissions(
        &ticket.node.action, &current.resource_context,
    )?;
    current.effective_permissions.satisfies_all(
        &required, &current.actor, &current.resource_context,
    )?;
    check_concrete_params_exact(&ticket.node, &current.action_constraint)?;
    check_tool_plugin_skill_versions(&ticket.node, &current.receipt)?;
    current.trace.recompute_from_trusted_steps()
        .full_prefix_equals(ticket.pre_trace_hash)?;
    check_plan_completeness(&ticket.node, &current.current_plan)?;
    check_file_fingerprint_bounded(&ticket.node, &current.resource_context, FILES_BUDGET).await?;
    Ok(())
}
```

`gdr_match` 的 `unwrap` 只在 `len()==1` 后使用，属于伪代码中的局部不变量，不是对不受信输入的盲解包。真实实现应返回结构化错误，不新增静默 catch，不以 `#[allow]` 绕过 lint。

## 6. 高危工具与所有视图的二次确认

高危分类至少覆盖：`delete*/remove*/trash`、支付、`http_request`/外网表单提交、任意 shell/code、GUI 控制、设备动作、未知 MCP/插件。`http_request` 即使用于 GET，v1 也保守地整工具禁止自动复用；未来若拆出独立只读 GET 工具，需新 schema、新权限标签和独立赛马。

```rust
enum ViewKind { SimpleDelivery, ExecutionTrace, EdgDag }

struct SecondConfirmation {
    actor_id: String,
    thread_id: String,
    action_hash: Sha256,
    permission_hash: Sha256,
    issued_at_ms: i64,
    expires_at_ms: i64,
    trusted_host_attestation: HostSignature,
}

fn authorize_high_risk(
    action: &Action,
    origin: Option<&ReuseOrigin>,
    view: ViewKind,
    confirmation: Option<&SecondConfirmation>,
    now_ms: i64,
) -> Result<NativeApproval, RiskError> {
    if !is_high_risk(action) {
        return Ok(NativeApproval::UseExistingPolicy);
    }
    if origin.is_some() {
        // 永不自动复用；确认也不能把 EDG origin 变成可执行。
        return Err(RiskError::EdgHighRiskBlocked);
    }

    // SimpleDelivery / ExecutionTrace / EdgDag 一律进入同一宿主审批。
    // “隐藏工具调用”只影响普通行展示，绝不能抑制此确认。
    let token = confirmation.ok_or(RiskError::SecondConfirmationRequired {
        visible_in_every_view: true,
        view,
    })?;
    token.verify_trusted_host()?;
    ensure!(token.actor_id == current_actor_id()?);
    ensure!(token.thread_id == current_thread_id()?);
    ensure!(token.action_hash == sha256_action(action));
    ensure!(token.permission_hash == sha256_permissions(action));
    ensure!(token.issued_at_ms <= now_ms && now_ms < token.expires_at_ms);
    ensure!(token.expires_at_ms - token.issued_at_ms <= 120_000); // 120 秒，D
    Ok(NativeApproval::ExecuteOnceWithFreshConfirmation)
}
```

确认必须来自可信宿主 UI/CLI，而不是模型文本、EDG 参数或网页回传字符串。动作、参数、用户、线程、权限任一项变化，确认失效；批准只执行一次，不保存为后续自动复用许可。

## 7. 检索与哈希成本

| 预算/容量 | 默认值（D） | 单位 | 超限行为 |
|---|---:|---|---|
| `candidate_cap` | 4 | 个不同内容候选 | SQL 读取 5 个以检测超限；最终多于 1 个不同候选即 ambiguous |
| `lookup_timeout` | 25 | ms/轮 | miss，不降级为全表扫描 |
| `guard_io_timeout` | 50 | ms/轮 | miss，不跳过未完成的文件校验 |
| `max_fingerprint_files` | 64 | 个文件/节点 | 资产不可激活，命中返回 `FINGERPRINT_BUDGET_EXCEEDED` |
| `max_fingerprint_bytes` | 8 MiB = 8,388,608 | bytes/轮 | miss；不能只 hash 前 8 MiB 后放行 |
| `max_node_bytes` | 1 MiB = 1,048,576 | bytes/节点规范内容 | 拒绝入库，避免超大 JSON 阻塞 canonicalization |
| `max_new_trace_step_bytes` | 256 KiB = 262,144 | bytes/新增规范步骤 | 记录内容 ref + 内容 hash，不扩大热路径原文 |
| `blocking_hash_workers` | 2 | worker/进程 | 有界排队；超过 decision budget 走原生 LLM |

- 精确索引是 O(log N) 查找 + 最多 5 行读取；不允许随库增长退化为逐节点 JSON 解析或向量全库比对。
- 轨迹用热路径增量哈希，文件默认重新读取声明集合。文件元数据缓存只有在同一执行 ticket 的二次检查间隔内可复用；不能用 mtime 猜测内容未变。
- 对大型库，统计与淘汰全部离线批处理。热路径不跑 `VACUUM`、全表成功率重算、跨库统计或社区上传。
- 监控分别记录 `lookup_ms/trace_hash_ms/file_hash_ms/audit_ms/candidate_rows`。没有真实度量前，不宣称 25/50ms 在某硬件上一定足够。

## 8. 单用户容量与淘汰

### 8.1 默认容量

| 范围 | 活跃节点上限（D） | 规范资产内容上限（D） | 配额语义 |
|---|---:|---:|---|
| 单 thread | 256 nodes | 8 MiB | 临时子图；超限拒绝新增自动入库，可手动导出/清理 |
| 单用户 personal | 4,096 nodes | 64 MiB | 不含既有会话数据库，不用原始聊天膨胀 EDG |
| 单用户发布到单组织 | 1,024 nodes | 16 MiB | 与组织总配额分开，防止单成员挤占 |
| 单作者公开社区资产 | 512 nodes | 8 MiB | 只计已净化公开内容，不含上传 staging |

容量计算基于当前活跃快照的节点数与 `content_sha256` 对应规范内容字节，不用 SQLite 文件大小冒充资产大小。数据库文件、WAL、审计和 staging 另受磁盘配额监控。

超限默认 `EDG_QUOTA_EXCEEDED`：拒绝新增资产并保留旧库可用，**不为了接收新节点而静默删除健康旧节点**。清理顺序为：归档 retired → 归档过期 unverified 草稿 → 用户确认的冷归档。归档只移出活跃快照，审计 hash 与冷存储引用保留；物理删除必须由用户显式执行。

### 8.2 淘汰与降级

| 条件 | 默认值（D） | 动作 |
|---|---|---|
| 质量低于基线 | 同指标样本 ≥ 20 且 `output_quality_score < quality_baseline`；缺证据时同样不得自动复用 | 立即 recommend_only；保留 regression_case，收紧后重新赛马，不静默删除样本 |
| 低命中 | 30 天窗口 lookups ≥ 100 且 hit_rate < 0.05 | retired，移出下一活跃快照 |
| 低置信 | attempts ≥ 20 且 Laplace confidence < 0.90 | retired；在达到该阈值前仅 recommend，不自动执行 |
| 低成功 | attempts ≥ 50 且 success_rate < 0.90 | retired |
| 高误判 | attempts ≥ 20 且 misuse_rate > 0.05 | retired |
| 连续误判 | consecutive_misuse ≥ 3 | 立即 retired，不等窗口 |
| 失效依赖 | 工具/插件/schema 版本不再受支持 | 从活跃快照剔除；新版本重新 unverified + 赛马 |
| 过期草稿 | unverified 且 90 天未使用 | 从活跃快照归档，不冒充已验证资产 |

`confidence=(success_count+1)/(reuse_attempt_count+2)`；`hit_rate=hit_count/lookup_count`。样本不足不因为比率看似很差就下架，只降级观察。所有统计只来自本域真实审计，公共导入的自报统计不参与淘汰或资格。

后台维护伪代码：

```rust
async fn maintain_library(library: LibraryId, now: UnixMs) -> Result<MaintenanceReport> {
    let mut tx = stores.begin(library).await?;
    let mut report = MaintenanceReport::default();

    for case in tx.open_regression_cases(library).await? {
        // 只读保留原样本；收紧通过派生 unverified 新版本完成，不改写事故分数。
        tx.mark_recommend_only(case.node_id, ReasonCode::QUALITY_BELOW_BASELINE).await?;
        tx.create_tightened_unverified_draft(case.id).await?;
        report.regression_cases_retained += 1;
    }

    for node in tx.nodes_with_sufficient_samples(library).await? {
        let verdict = evaluate_retirement(&node.stats, policy.thresholds(), now);
        if verdict.retire {
            tx.append_tombstone(node.id, verdict.reason, now).await?;
            report.retired += 1;
        }
    }
    tx.archive_expired_unverified(now - Duration::days(90)).await?;

    let usage = tx.active_snapshot_usage(library).await?;
    if usage.exceeds(policy.capacity(library)) {
        // 先归档 retired / 过期草稿；仍超限则拒绝后续新增，不删健康节点。
        report.quota_status = tx.archive_disposable_nodes(usage).await?;
    }

    let snapshot = tx.build_candidate_snapshot().await?;
    snapshot.verify_all_content_hashes().await?;
    tx.commit_snapshot_and_audit(snapshot, report).await?;
    Ok(report)
}
```

维护失败不切换 `CURRENT`，保留旧快照和完整错误；不能为了释放空间跳过 tombstone 或删除审计。

## 9. 必须通过的后续测试（本轮未运行）

1. 参数每个键、类型、数组顺序、可选字段、null 与路径字符逐一变异，全部 miss 且无底层工具调用。
2. 在轨迹第 0 步、中间步、最后一步分别插入/替换证据，完整 pre_trace_hash 均变化；交换两步也 miss。
3. 文件缺失、内容变化、绝对路径、symlink 逃逸、I/O 超时、超过 64 文件或 8 MiB 均不命中。
4. 导入需要 `fs:workspace:read` 的 EDG 给无权限用户，返回 `PERMISSION_DENIED`；节点标签被删弱时返回 metadata mismatch。
5. 删除、支付、外网表单在 SimpleDelivery、ExecutionTrace、EdgDag 三视图均要求同一宿主二次确认；EDG origin 即使有确认也被拒绝。
6. 100,000 个节点夹具下验证查询计划使用部分索引而非全表扫描，记录真实 candidate rows 和各段耗时；该规模仅为测试夹具，不是容量承诺。
7. 容量满时不删除健康节点；低命中、低置信、连续误判及回滚 kill list 行为符合上表。
8. 审计写失败、快照变化、权限在检查后撤回，均使工具实际执行次数为 0。
9. 当前计划缺任一 mandatory/verification step 时 `PLAN_INCOMPLETE` 且缓存动作执行次数为 0；完整命中后这些步骤仍按原生顺序执行。
10. 只有 token 没有质量对照时 `benefit_eligible=false`；质量低于基线时仅推荐并保留 regression_case，后续回滚或清理不得删除该样本。
