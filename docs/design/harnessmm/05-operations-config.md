# HarnessMM 后台运营配置说明

> 日期：2026-11-06  
> 状态：**设计草案与目标配置；未接入后台、未启用计费、未启用公共 EDG 库。**  
> 完整可整段复制文件：[`05-operations-config.json`](05-operations-config.json)。  
> 所有默认值来源均为 **D（本设计初值）**，不是论文数据、实测效果、现有价格或已上线活动。

## 1. 配置总原则

- 默认 `controller_enabled=false`，组织与公共库也关闭；配置存在不代表能力已实现。
- **token 配额与缓存配额解耦**：`usage_quotas.couple_token_and_cache_quotas=false`。model tokens、EDG 查询/复用次数、活跃节点数、资产字节数是四种不同量纲，不能相互折算。
- 缓存命中默认不计费：`billing.charge_on_cache_hit=false` 且单价为 0。`billing.mode=usage_only` 只记录用量，不表示已有支付或结算通道。
- “新用户 7 天无限缓存”只免除活动期内的**复用操作次数额度**，不取消存储配额、分时段限流、权限、高危二次确认、完整执行与校验。
- 公共库总开关与读/写开关分离。`feature.public_edg_library_enabled`、`public_library.read_enabled`、`public_library.publish_enabled` 必须按各自语义同时满足，不能靠单个前端开关绕过服务端。
- 所有 quota 的 `0` 都表示“不允许新增/不允许继续操作”，**不表示无限**。无限仅由活动中的 `unlimited_cache_hit_operations` 显式表达，并仍受安全约束。
- EDG 只替代重复推理，不替代 mandatory steps 或 verification steps。token 节省必须和质量指标成对出现。

## 2. 字段说明

| 字段路径 | 默认值 | 取值范围/单位 | 改动后影响 |
|---|---|---|---|
| `schema_version` | `harnessmm-operations/v1` | 固定字符串 | 版本不匹配时拒绝加载，不能按未知字段猜测 |
| `revision` | 1 | 正整数，单调递增 | 用于乐观并发更新；revision 相同的并发写必须拒绝 |
| `defaults_source` | `D` | 固定为 design default | 标明阈值来源，禁止改成“实测”而没有证据 |
| `feature.controller_enabled` | false | 布尔 | 总控 EDG 决策复用；关闭时完全走原生推理与执行 |
| `feature.organization_edg_library_enabled` | false | 布尔 | 组织域检索开关；不影响个人 SQLite 本地资产 |
| `feature.public_edg_library_enabled` | false | 布尔 | 公共域总开关；关闭时公共读/写配置不能独立生效 |
| `feature.offline_mode_preferred` | true | 布尔 | 优先 thread/personal 本地真相源；断网不使用伪在线状态 |
| `feature.auto_ingest_successful_traces` | false | 布尔 | 是否自动生成 unverified 草稿；即使开启也不能自动上架或自动复用 |
| `feature.allow_guard_relaxation` | false | 布尔 | 是否允许可证明冗余守卫裁剪；任何参数/轨迹/权限/计划完整性守卫不得放宽 |
| `execution_contract.*_required` | 全部 true | 必须为 true | 强制 mandatory steps、verification plan、计划完整性、质量指标/基线/当前分与 regression_case 留存；关闭即拒绝配置 |
| `matching.priority` | thread → personal → organization → community | 固定四域顺序 | 改变优先级会改变冲突候选来源，不改变精确匹配规则 |
| `matching.exact_only` | true | 必须为 true | 若允许关闭会违反安全契约，配置校验应拒绝 |
| `matching.allow_vector_similarity_for_execution` | false | 必须为 false | 向量只能做独立案例推荐，永远不能变成 hit |
| `matching.lookup_timeout_ms` | 25 | 1–5,000 ms/轮 | 超时 miss；提高会增加尾延迟，不保证提高命中 |
| `matching.guard_timeout_ms` | 50 | 1–10,000 ms/轮 | 文件/环境守卫预算；超时不得跳过剩余校验 |
| `matching.decision_budget_ms` | 100 | 25–15,000 ms/轮 | 查询、守卫与写前审计总预算 |
| `matching.candidate_cap` | 4 | 1–32 个候选 | SQL 多读 1 个检测超限；最终多候选仍按 ambiguous 处理 |
| `matching.max_reused_actions_per_turn` | 8 | 0–64 动作/turn | 防缓存图死循环；0 表示禁止复用执行 |
| `matching.case_recommendation_cap` | 1 | 0–4 个/轮 | 控制低置信案例注入成本；0 表示不推荐 |
| `matching.min_reuse_attempts` | 20 | 0–1,000,000 次 | 自动复用最小样本量；与质量样本量共同取较大者 |
| `matching.min_success_rate` | 0.98 | 0–1 比例 | 自动复用最低真实后置验证成功率 |
| `matching.max_misuse_rate` | 0.01 | 0–1 比例 | 自动复用允许的最大确认误复用率 |
| `matching.min_confidence` | 0.95 | 0–1 比例 | Laplace 平滑运营分，不是统计置信区间 |
| `safety.high_risk_reuse_lock` | true | 必须为 true | 删除、支付、外网表单等永不自动复用 |
| `safety.require_second_confirmation_all_views` | true | 必须为 true | 简洁交付、Trace、DAG 与隐藏工具视图都强制宿主二次确认 |
| `safety.second_confirmation_ttl_seconds` | 120 | 1–3,600 秒 | 确认绑定动作/参数/用户/线程/权限，过期或变化即失效 |
| `safety.permission_tags_required` | true | 必须为 true | 复用前重新推导并校验当前用户最小权限 |
| `safety.unknown_tool_policy` | `deny_reuse` | 仅允许 deny_reuse | 未知来源/版本/副作用类别 fail-closed |
| `safety.allowed_side_effect_class` | `read_only_deterministic` | v1 固定值 | 写、删、执行、支付、物理设备不进入自动复用动作 |
| `safety.write_ahead_audit_required` | true | 必须为 true | 审计意图未提交时缓存动作执行次数必须为 0 |
| `storage_quotas.thread.*` | 256 nodes；8 MiB；64 threads/user | 非负整数；nodes、bytes、threads | 控制每线程活跃子图和线程数；超限不删除健康旧节点 |
| `storage_quotas.personal.*` | 4,096 nodes；64 MiB | 非负整数；nodes、bytes | 控制单用户个人活跃资产，不含既有会话数据库 |
| `storage_quotas.organization.*` | 1,024 nodes/user；16 MiB/user；20,000 nodes/org；1 GiB/org | 非负整数 | 同时限制个人组织发布量和组织总量，防单成员挤占 |
| `storage_quotas.community.*` | 512 nodes/author；8 MiB/author；100,000 nodes；10 GiB | 非负整数 | 控制公开净化资产与社区总量，不含短期 staging |
| `storage_quotas.over_quota_policy` | deny_new_assets_keep_existing_readable | 固定策略 | 超限拒绝新增，旧资产仍可读；不静默删除健康节点 |
| `storage_quotas.archive_order` | retired → expired_unverified → user_approved_cold_archive | 固定顺序 | 决定冷热归档顺序；物理删除仍需用户显式动作 |
| `usage_quotas.couple_token_and_cache_quotas` | false | 必须为 false | 保持 token、缓存操作与存储容量独立核算 |
| `usage_quotas.token.*` | 个人 100,000/day；组织 200,000/member/day；创作者月上限 50,000 | 非负 model tokens | 只约束模型 token，不增加 EDG 节点或字节配额 |
| `usage_quotas.cache.*` | 个人 5,000 lookups/day、1,000 reused/day；组织 10,000/2,000；社区 2,000/500 | 非负次数/day | 只限制检索与复用操作，不增加模型 token 配额 |
| `usage_quotas.cache.over_quota_policy` | fallback_to_native_with_cost_confirmation | 固定策略 | 超额回原生推理前告知可能产生 token 成本，由用户确认 |
| `billing.mode` | `usage_only` | disabled / usage_only / enabled | 默认只记录用量；enabled 也需真实结算服务，不得伪造账单 |
| `billing.charge_on_cache_hit` | false | 布尔 | 是否对命中收费；false 时命中价必须为 0 |
| `billing.cache_hit_price_micros` | 0 | 非负 micros/次，1 元=1,000,000 micros | 与命中开关共同校验；不是现有售价 |
| `billing.charge_on_cache_miss_provider_usage` | true | 布尔 | enabled 时按真实 provider usage 计费；usage_only 只记录 |
| `billing.charge_on_case_recommendation_tokens` | true | 布尔 | 推荐进入 prompt 产生额外 token 时按真实 usage 处理 |
| `billing.controller_local_compute_price_micros` | 0 | 非负 micros/次 | 本地查询/哈希默认不收费，但耗时仍进审计 |
| `billing.provider_price_table` | `{}` | 以真实供应商价格为源 | 空表表示没有报价；不能据空表生成金额 |
| `campaigns.new_user_cache_trial.enabled` | false | 布尔 | 默认不开启活动；开启前校验周期、配额与会计规则 |
| `campaigns.new_user_cache_trial.starts_at/ends_at` | 2026-11-01 / 2026-12-01，UTC+8 | RFC 3339，start < end | 活动可参加的运营周期，不代表活动已上线 |
| `campaigns.new_user_cache_trial.duration_days_per_user` | 7 | 1–90 天/用户 | 每个新用户自己的免费缓存活动时长，且不能超过总活动周期 |
| `campaigns.new_user_cache_trial.unlimited_cache_hit_operations` | true | 布尔 | 仅取消活动期复用操作次数上限；不取消存储/限流/安全 |
| `campaigns.new_user_cache_trial.cache_hit_fee_micros` | 0 | 非负 micros/次 | 活动命中价；默认免费 |
| `campaigns.new_user_cache_trial.grant_model_tokens` | 100,000 | 非负 model tokens | 活动赠送 token，独立于缓存配额；活动关闭时不发放 |
| `campaigns.new_user_cache_trial.*_still_apply` | 全部 true | 必须为 true | 防止“无限”绕过容量、限流或高危锁 |
| `campaigns.creator_rewards.enabled` | false | 布尔 | 默认不发放创作者奖励 |
| `campaigns.creator_rewards.minimum_independent_reviews` | 2 | 1–20 人 | 领取奖励所需独立复核数，作者自测不算独立复核 |
| `campaigns.creator_rewards.model_tokens_per_approved_asset` | 1,000 | 非负 tokens/资产 | 启用后每个通过审核资产的 token 奖励 |
| `campaigns.creator_rewards.monthly_cap_tokens_per_author` | 50,000 | 非负 tokens/月 | 单作者月奖励上限，与 usage token 中同名上限一致 |
| `campaigns.creator_rewards.same_content_variants_count_once` | true | 必须为 true | 按 content hash 防换名刷奖励 |
| `public_library.read_enabled/publish_enabled` | false / false | 布尔 | 分别控制公共下载与上传；仍受总开关约束 |
| `public_library.require_signature` | true | 必须为 true | 公共快照必须验签后才可挂载 |
| `public_library.require_raced_passed` | true | 必须为 true | 未通过多轮赛马不能成为自动复用资产 |
| `public_library.minimum_models` | 2 | 1–32 个真实模型配置 | 公共资产最少独立模型覆盖数；不可用别名冒充两个模型 |
| `public_library.minimum_replays_per_model` | 10 | 1–10,000 次/模型 | 每模型最少回放次数，与自动复用样本阈值共同校验 |
| `public_library.minimum_independent_reviews` | 2 | 1–20 人 | 公共上架与创作者奖励可共用复核结果，但权限独立 |
| `public_library.allow_action_params_export` | false | 布尔 | 默认公共包无具体参数，只能推荐；开启仍需二次确认与扫描 |
| `public_library.allow_absolute_paths/raw_chat/credentials` | 全部 false | 必须为 false | 任一开启都违反隐私边界，配置校验应拒绝 |
| `rate_limits.windows[*]` | 00:00–08:00：120/60/4；08:00–23:00：60/30/2；23:00–24:00：30/15/1 | 半开区间 [start,end)；lookups/min、reused/min、并发 worker | 分时段限流；窗口必须覆盖全天且不重叠，修改下一调度周期生效 |
| `rate_limits.unknown_window_policy` | deny_public_reuse_and_require_private_cost_confirmation | 固定策略 | 配置缺窗时公共复用拒绝，私域回原生推理前确认成本 |
| `retirement.window_days` | 30 | 1–365 天 | 低命中统计窗口 |
| `retirement.min_lookups/min_hit_rate` | 100 / 0.05 | 次数 / 比例 | 窗口内达到样本量且命中率低于阈值才下架 |
| `retirement.min_attempts_for_confidence/min_confidence` | 20 / 0.90 | 次数 / 比例 | 低置信淘汰阈值；低于自动复用阈值时先仅推荐 |
| `retirement.min_attempts_for_success_rate/min_success_rate` | 50 / 0.90 | 次数 / 比例 | 低成功下架阈值 |
| `retirement.min_attempts_for_misuse_rate/max_misuse_rate` | 20 / 0.05 | 次数 / 比例 | 高误判下架阈值 |
| `retirement.max_consecutive_misuse` | 3 | 1–100 次 | 连续误复用达到次数立即下架 |
| `retirement.unverified_archive_after_days` | 90 | 1–3,650 天 | 过期未验证草稿移出活跃快照，不删除审计 |
| `retirement.healthy_node_auto_delete_on_quota` | false | 必须为 false | 容量满时不得静默删除健康节点 |
| `quality.require_paired_token_and_quality` | true | 必须为 true | 只有 token 数字而无同口径质量对照的命中不计收益 |
| `quality.min_quality_samples` | 20 | 0–1,000,000 次 | 自动复用最低质量样本量，与 reuse attempts 取较大者 |
| `quality.on_below_baseline` | `recommend_only` | 固定策略 | 复用质量低于基线时立即降级，不自动执行后续命中 |
| `quality.allow_unpaired_benefit_accounting` | false | 必须为 false | 禁止把无质量对照的 token 估算包装为收益 |
| `quality.retain_regression_cases` | true | 必须为 true | 质量回退样本以 regression_case 留存，用于守卫收紧 |
| `quality.regression_case_retention_days` | 365 | 1–3,650 天 | 私域回退样本保留期；公开分享仍需脱敏与确认 |
| `privacy.require_column_allowlist/physical_staging/additionalProperties_false` | 全部 true | 必须为 true | 强制白名单导出、物理 staging 与严格交换 Schema |
| `privacy.require_second_export_confirmation` | true | 必须为 true | 分享内容或参数变化后确认失效 |
| `privacy.staging_ttl_hours` | 24 | 1–720 小时 | 短期上传暂存到期删除，不进入公共资产表 |
| `privacy.incident_bundle_retention_days` | 30 | 1–3,650 天 | 私域误复现包保留期 |
| `privacy.audit_retention_days` | 90 | 1–3,650 天 | 私域审计明细保留期；墓碑不因明细清理而失效 |
| `observability.record_every_hit_miss` | true | 必须为 true | 每次决策留审计；存储故障时不得声称完整覆盖 |
| `observability.disable_reuse_on_audit_failure` | true | 必须为 true | 审计 writer 故障时自动关闭复用，原生路径可见降级 |
| `observability.unmetered_policy` | `report_unknown_not_zero` | 固定策略 | 插件内部不可见调用和副作用显示未知，不填 0、不纳入节省分子 |
| `observability.coverage_denominator` | `host_known_model_tool_rounds` | 固定口径 | 覆盖率只除以宿主已知模型工具轮次；不能宣称插件内部也 100% 覆盖 |
| `observability.metrics` | lookup/guard/file/audit/candidate/hit/misuse/token_saved_est + instrumented/not_evaluated/native_no_decision/unmetered | 固定指标名集合 | 决定成本、覆盖缺口与误判监控；token_saved_est 必须与质量字段同报，直调与不可见路径不得伪造 EDG 计数 |
| `observability.token_estimate_requires_sample_coverage` | true | 必须为 true | 展示节省估算时同时给估算样本覆盖率和质量对照 |

## 3. 校验与发布规则

1. 配置加载先验证 schema、枚举、比例、时间区间和跨字段约束，再校验 `revision`；非法配置整份拒绝，不应用一半。
2. 安全收紧可即时生效；放宽高危锁、关闭计划完整性、关闭质量对照、允许原始聊天/凭证/绝对路径属于非法配置，不能通过“管理员自定义”绕过。
3. 配额、活动、限流与价格变更必须写运营审计，包含操作者、revision、前后差异和生效时间；不在本文虚构操作者或上线时间。
4. 缓存命中免费不等于整个任务免费：未命中模型、案例推荐新增 token、mandatory steps、verification steps 与真实工具成本仍按各自真实用量处理。
5. 活动赠送 token 与缓存配额分账。公共 EDG 下载不自动赠送模型 token；创作者奖励只按审核后的 `content_sha256` 计一次。
6. 活动或配额用尽回退原生推理时，如果会产生新的付费模型调用，必须先给用户成本提示与确认，不能借“缓存免费”诱导无感扣费。

## 4. 质量与收益配置的强制关系

目标配置另含 `quality` 段，约束如下：

```json
{
  "quality": {
    "require_paired_token_and_quality": true,
    "min_quality_samples": 20,
    "on_below_baseline": "recommend_only",
    "allow_unpaired_benefit_accounting": false,
    "retain_regression_cases": true,
    "regression_case_retention_days": 365
  }
}
```

- 命中后的 mandatory steps 与 verification steps 全部照常执行；缺少任一项在复用前就 miss。
- `output_quality_score` 与 `quality_baseline` 必须来自同一 `quality_metric` 和同一验证计划；指标不同不能比较。
- 只有 `verification_passed=true`、质量已配对且未低于基线的命中，`benefit_eligible` 才能为 true 并累计 `token_saved_est`。
- 质量下降时写入 `regression_case` 样本，保留前后分数、验证计划、轨迹/内容 hash 和守卫收紧状态；不得为让报表好看而删除回退样本。
