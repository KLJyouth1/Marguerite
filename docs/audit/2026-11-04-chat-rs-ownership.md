# `core/src/gateway/chat.rs` 改动归属与完整性审计

- 审计时点：2026-11-04 15:10（Asia/Shanghai，最终快照）
- 范围：`core/src` 状态、`chat.rs` 暂存差异与工作树差异、相关调用点与依赖
- 边界：只读 Git/源码检查；未运行构建或测试，未 `git add`、commit、stash、restore、checkout、clean；未修改任何源码或索引

## 1. 结论

### 1.1 这是谁的、是什么

Git 的暂存区和工作树不记录作者，**不能据此证明是哪个人或哪个会话写的**。以下只能按代码内容、现有任务记录与本次已知工作线归因。

**暂存部分（2277 增 / 303 删）不是单一任务，而是多任务叠加：**

1. **断网/失败轮次续跑与回合审计**：`chat.retry`、`attempt` 递增、失败轮次用户消息去重、`turn_attempts` 起止记录、checkpoint/重放说明、错误上下文与 `request_id`。
2. **既有 G0 原子包中的提示词与模型路径改造**：五段 prompt contract、静态/动态切片、feature flag 与安全回退、按会话类型的 tail budget。
3. **能量预算与 token/PTC 口径**：`begin_turn` / `finish_turn`、`TurnUsageGuard`、provider 实际用量增量与结构估算的分离。
4. **记忆楼层与前缀保护**：`ResolvedLayers`、`memory_stable_prefix_with_layers`、`PrefixPin`、回合边界处理，以及相关测试。
5. **独立调度迁移**：删除回合末 `emit_due_schedule_reminders`，改由 `schedule::runner` 独立触发；该替代实现存在。
6. 上述各部分均伴随测试；另含少量等价格式调整。

**工作树部分（135 增 / 23 删）全部位于 `#[cfg(test)] mod tests` 内，不改生产逻辑：**

1. `phase_b_memory_guard` 改为返回 `crate::memory::inject::TestGuard` 并加 `#[track_caller]`，属于**测试串行闸/共享状态隔离**。
2. tiered 测试显式注入 `memory_tiered.sqlite`，新增 `cleanup_memory_config`，强化压缩前后与开关两条测试的原文断言和清理，属于**分层记忆/前缀守卫与测试隔离**。
3. 两条人工 `chat.retry` 测试把首轮 500 改为不可重试的 400，并新增 `test_server_error_auto_recovers_in_same_attempt`，属于**断网自动恢复**：人工重试与同一 attempt 自动恢复分别验证，避免 5xx 自动恢复抢先完成而架空旧测试前提。

因此，**不能把两份差异解释成“同一个未完成任务的上下半截”**。更准确地说：暂存本身是多任务混合；工作树是对其中“断网恢复”和“tiered/测试串行闸”两条线的后续修正。会话加载与升级闸门不是 `chat.rs` 这份差异的主要归因；token/PTC 只覆盖其中一部分，不能概括整份文件。

### 1.2 完不完整

**静态代码形状基本完整，但不能据此宣布可编译、可交付或验证完成。**

已核对：

- `chat.retry` 有真实实现，且 `methods.rs` 的异步 dispatch、`protocol.rs` 方法清单均登记；`tasks.checkpoint.list` 也有对应 RPC。
- `begin_turn_attempt` / `finish_turn_attempt` / `turn_attempts` / `last_unanswered_user_message` / `user_message_count` 在 `persistence/session.rs` 有实现，`turn_attempts` 表结构存在。
- `done_payload`、`send_response`、`merged_turn_hint`、`memory_stable_prefix_with_layers`、`cross_project_hint`、`run_prompt_experiment` 的当前调用点与签名相匹配。
- `record_turn_persisted_with_client_id`、`last_message_is_unanswered_user`、`latest_turn_attempt`、`session_owner`、`user_turn_count` 均有真实调用点。
- `TurnUsageGuard::start` 在 `run_turn_inner` 使用，`Drop` 有具体用量记录逻辑；prompt contract 在 plan / Bloom / 单轮三条路径均有调用与 legacy 回退。
- 工作树引用的 `TestGuard`、`set_persistent_path_for_test` 在当前工作树的 `memory/inject.rs` 中存在；`cleanup_memory_config` 被三条测试调用。
- 未发现新增 `todo!()` 或 `unimplemented!()`。唯一的 `unreachable!()` 是测试楼层枚举的兜底分支，不是未完成实现。
- 删除的回合末提醒触发在 `schedule/runner.rs` 有明确替代实现，不是单纯删功能。

限制：按要求未运行任何构建或测试，且暂存差异还依赖其它大量文件，所以这里只能给出“未见明显半截代码”的判断，不能排除跨文件签名漂移、编译错误或行为回归。

### 1.3 建议处置：先等，再进统一冻结窗验收

**当前建议“等”，不要现在单独提交，也不要 stash，更不要让别人把 `chat.rs` 当成一个任务盲目补完。**

理由：它不是一个孤立文件的孤立任务，工作树测试又依赖同在工作树中的 `TestGuard`、`network_recovery` 及 `stream_loop` 等配套。最安全的顺序是：先让断网续跑、测试串行闸、prompt/token 等当前工作线交回，再进入统一冻结窗，按任务组核对文件与 hunk，并做统一验证。即使选择冻结窗，也不能把 765 个暂存路径无差别一次提交；`packs.rs` 的 `AD` 等特殊状态也必须单独裁决。

## 2. 三种处置的实际后果

| 处置 | 后果 | 判断 |
|---|---|---|
| 留着不动 | 保留暂存与工作树上下文，不破坏其它正在运行的任务；代价是 panic 收尾线仍需等待或换不冲突的修改窗口 | **当前最安全** |
| 单独提交 `chat.rs` | `git commit --only core/src/gateway/chat.rs` 会提交该路径当前工作树内容，不包含其它暂存路径；但会把 `chat.rs` 与 `TestGuard`、`network_recovery`、`stream_loop`、prompt/energy/session 配套拆开，可能直接形成不可编译或不一致的提交 | **不建议** |
| 先 `git add chat.rs` 再无路径提交 | 会把当前全部暂存内容一起提交；本次实测为 **765 个路径**，不只是 `chat.rs`，会形成大规模多任务混合提交 | **禁止误操作** |
| stash 起来 | 会同时移动该文件的暂存与工作树改动并把它恢复到 HEAD；其它仍引用 `chat::retry`、prompt/energy/session 接口的文件可能立即失去配套，后续 pop 还可能产生 hunk 冲突；默认还不会收纳未跟踪的 `network_recovery.rs` | **不建议，且不得在当前并行工作中执行** |

“单独提交会不会带出别的”取决于命令形式：带 `--only <path>` 不会带出其它暂存文件，但会造成依赖断裂；先 `git add chat.rs` 后无路径提交则会把全部暂存内容卷入。两种都不能解决当前问题。

## 3. 原始命令输出

### 3.1 `git status --porcelain -- core/src`（完整输出）

```text
M  core/src/agent/capability_cards.rs
A  core/src/agent/energy_budget.rs
A  core/src/agent/introspection.rs
MM core/src/agent/mod.rs
M  core/src/agent/multi_strategy.rs
MM core/src/agent/runtime.rs
AM core/src/agent/sparse_activation.rs
M  core/src/agent/store.rs
MM core/src/agent/stream_loop.rs
MM core/src/agent/subagent.rs
M  core/src/agent/task_checkpoint.rs
M  core/src/agent/tool_catalog.rs
MM core/src/agent/tool_cycle.rs
M  core/src/agent/tool_schema.rs
M  core/src/agent/turn_budget.rs
A  core/src/agent/turn_checkpoint.rs
M  core/src/agent/worktree.rs
A  core/src/assistant/companion.rs
M  core/src/assistant/mod.rs
M  core/src/automation/ledger.rs
M  core/src/automation/mod.rs
A  core/src/automation/report.rs
AM core/src/bot/migration.rs
A  core/src/bot/mod.rs
A  core/src/bot/workspace.rs
MM core/src/chain/cli.rs
MM core/src/chain/executor.rs
M  core/src/cli/argv.rs
M  core/src/cli/dslash.rs
M  core/src/cli/program.rs
M  core/src/cli/repl.rs
M  core/src/codeintel/gateway.rs
M  core/src/codeintel/index.rs
M  core/src/codeintel/mod.rs
A  core/src/codeintel/reuse.rs
M  core/src/context/compact_state.rs
AM core/src/context/compaction.rs
A  core/src/context/compaction_policy.rs
A  core/src/context/handoff.rs
M  core/src/context/middle_truncate.rs
M  core/src/context/mod.rs
M  core/src/context/optimize.rs
A  core/src/context/prefix_guard.rs
M  core/src/context/pressure.rs
M  core/src/context/project_docs.rs
M  core/src/context/session.rs
M  core/src/context/spool.rs
M  core/src/desktop_automation/mod.rs
A  core/src/desktop_automation/pixel_evidence.rs
M  core/src/desktop_automation/recorder.rs
M  core/src/desktop_automation/uia_driver.rs
M  core/src/doctor/appliance.rs
M  core/src/doctor/auth_probe.rs
M  core/src/doctor/backend.rs
M  core/src/doctor/connectivity.rs
M  core/src/doctor/disk.rs
MM core/src/doctor/mod.rs
A  core/src/doctor/orphan_locks.rs
M  core/src/doctor/router_weights.rs
MM core/src/doctor/tests.rs
MM core/src/domain/capabilities.rs
MM core/src/events/envelope.rs
M  core/src/events/product.rs
M  core/src/gateway/a2a.rs
MM core/src/gateway/approvals.rs
M  core/src/gateway/artifacts.rs
M  core/src/gateway/assistant.rs
M  core/src/gateway/auth.rs
M  core/src/gateway/cache.rs
M  core/src/gateway/capability_scan.rs
MM core/src/gateway/chat.rs
MM core/src/gateway/checkpoint_rpc.rs
M  core/src/gateway/clarify.rs
MM core/src/gateway/collab.rs
M  core/src/gateway/config.rs
M  core/src/gateway/content_moderation.rs
M  core/src/gateway/context_refs.rs
AM core/src/gateway/custom_providers.rs
M  core/src/gateway/desktop.rs
M  core/src/gateway/devices.rs
M  core/src/gateway/escalation_rpc.rs
M  core/src/gateway/events.rs
A  core/src/gateway/formation.rs
M  core/src/gateway/goal.rs
M  core/src/gateway/harness_rpc.rs
A  core/src/gateway/ledger.rs
M  core/src/gateway/line.rs
M  core/src/gateway/llm_profile.rs
M  core/src/gateway/local_models.rs
M  core/src/gateway/loopback_tests.rs
M  core/src/gateway/market.rs
A  core/src/gateway/market_install.rs
A  core/src/gateway/market_install/tests.rs
M  core/src/gateway/market_remote.rs
M  core/src/gateway/mcp.rs
M  core/src/gateway/mcp_router.rs
A  core/src/gateway/media_edit.rs
M  core/src/gateway/memory.rs
MM core/src/gateway/methods.rs
MM core/src/gateway/mod.rs
M  core/src/gateway/mode.rs
M  core/src/gateway/mode_route.rs
M  core/src/gateway/models.rs
MM core/src/gateway/onboarding.rs
M  core/src/gateway/open_path.rs
M  core/src/gateway/ops_dispatch.rs
M  core/src/gateway/orchestrate.rs
AD core/src/gateway/packs.rs
M  core/src/gateway/pet.rs
M  core/src/gateway/plugins_runtime.rs
A  core/src/gateway/prompt_experiment.rs
MM core/src/gateway/protocol.rs
M  core/src/gateway/queue_rpc.rs
M  core/src/gateway/sandbox.rs
M  core/src/gateway/security_seam.rs
M  core/src/gateway/security_seam_tests.rs
M  core/src/gateway/selfevolve.rs
MM core/src/gateway/server.rs
A  core/src/gateway/session_timeline.rs
MM core/src/gateway/sessions.rs
M  core/src/gateway/sessions_insights.rs
M  core/src/gateway/sessions_portability.rs
M  core/src/gateway/sidecar_proxy.rs
M  core/src/gateway/skills.rs
MM core/src/gateway/system.rs
A  core/src/gateway/task_ball.rs
M  core/src/gateway/task_receipt.rs
M  core/src/gateway/team.rs
D  core/src/gateway/tools.rs
M  core/src/gateway/trust_rpc.rs
M  core/src/gateway/workspace.rs
A  core/src/governance/degradation_ladder.rs
A  core/src/governance/independent_review.rs
M  core/src/governance/mod.rs
A  core/src/governance/persona_charter.rs
A  core/src/governance/quality_metrics.rs
A  core/src/governance/reliability_engine.rs
A  core/src/governance/scenario_policy.rs
A  core/src/governance/settlement.rs
A  core/src/governance/task_contract.rs
AM core/src/guard/approval_policy.rs
MM core/src/guard/approval_registry.rs
MM core/src/guard/gateway.rs
M  core/src/guard/mod.rs
M  core/src/guard/tool_intent.rs
M  core/src/harness/dsh_bridge.rs
M  core/src/harness/ledger.rs
M  core/src/harness/meta.rs
M  core/src/harness/mod.rs
MM core/src/harness/subagent.rs
A  core/src/kb/fusion.rs
M  core/src/kb/hybrid.rs
M  core/src/kb/mod.rs
MM core/src/lib.rs
M  core/src/mcp/client.rs
MM core/src/mcp/registry.rs
M  core/src/memory/behavior.rs
M  core/src/memory/compact.rs
M  core/src/memory/cross_project.rs
M  core/src/memory/experience.rs
M  core/src/memory/flyhash.rs
M  core/src/memory/gateway.rs
MM core/src/memory/inject.rs
M  core/src/memory/layers.rs
M  core/src/memory/lexical.rs
MM core/src/memory/long_term.rs
M  core/src/memory/mod.rs
A  core/src/memory/projection.rs
MM core/src/memory/recall_probe.rs
A  core/src/memory/retrieval_intent.rs
MM core/src/memory/scoring.rs
MM core/src/memory/short_term.rs
M  core/src/memory/synapse.rs
A  core/src/memory/temporal.rs
MM core/src/memory/tiered.rs
A  core/src/memory/tiered_store.rs
M  core/src/memory/writeback.rs
A  core/src/miniapp/diagnose.rs
A  core/src/miniapp/mod.rs
A  core/src/miniapp/scaffold.rs
MM core/src/mode/mod.rs
A  core/src/model/capability_matrix.rs
M  core/src/model/ensemble.rs
MM core/src/model/error_taxonomy.rs
A  core/src/model/failure_policy.rs
MM core/src/model/llm.rs
M  core/src/model/mod.rs
A  core/src/model/prompt_cache_audit.rs
A  core/src/model/prompt_contract.rs
M  core/src/model/prompt_layout.rs
M  core/src/model/registry.rs
M  core/src/model/router.rs
M  core/src/model/selector.rs
 M core/src/model/wire_api_tests.rs
A  core/src/node/mod.rs
M  core/src/observability/io_report.rs
M  core/src/orchestration/mod.rs
M  core/src/persistence/config.rs
 M core/src/persistence/mod.rs
MM core/src/persistence/session.rs
A  core/src/plan/checkpoint.rs
M  core/src/plan/mod.rs
MM core/src/plan/runner.rs
A  core/src/platform/mod.rs
A  core/src/platform/registry.rs
M  core/src/plugins/adaptation.rs
M  core/src/plugins/slot.rs
M  core/src/pyengine/event_bridge.rs
M  core/src/pyengine/sidecar.rs
A  core/src/review/apply.rs
A  core/src/review/mod.rs
A  core/src/sandbox/docker.rs
M  core/src/sandbox/mod.rs
A  core/src/sandbox/path_guard.rs
M  core/src/sandbox/policy.rs
MM core/src/sandbox/policy_store.rs
A  core/src/sandbox/provider.rs
AM core/src/sandbox/snapshot.rs
M  core/src/schedule/mod.rs
AM core/src/schedule/runner.rs
M  core/src/security/exec.rs
M  core/src/security/mod.rs
M  core/src/security/ssrf_guard.rs
M  core/src/session/fork.rs
M  core/src/session/mod.rs
A  core/src/session/turn_anchor.rs
A  core/src/skills/invocation_policy.rs
M  core/src/skills/loader.rs
M  core/src/skills/mod.rs
A  core/src/team/audit.rs
A  core/src/team/bridge.rs
A  core/src/team/budget.rs
A  core/src/team/dag.rs
A  core/src/team/debate.rs
A  core/src/team/executor.rs
A  core/src/team/formation.rs
A  core/src/team/isolation.rs
A  core/src/team/mod.rs
A  core/src/team/real_executor.rs
A  core/src/team/routing.rs
A  core/src/team/stop.rs
 M core/src/tests/joint_call.rs
 M core/src/tests/mock_http.rs
AM core/src/tests/team_kernel_e2e.rs
 M core/src/tools/audio.rs
M  core/src/tools/builtin.rs
MM core/src/tools/builtin/web.rs
 M core/src/tools/builtin/web_search.rs
A  core/src/tools/code2video.rs
M  core/src/tools/computer_use.rs
A  core/src/tools/detectorscope.rs
M  core/src/tools/fs_path.rs
 M core/src/tools/image_gen.rs
MM core/src/tools/media.rs
AM core/src/tools/media_edit.rs
M  core/src/tools/mod.rs
A  core/src/tools/reliability.rs
M  core/src/tools/skill_tools.rs
M  core/src/tools/terminal.rs
A  core/src/tools/timeout_policy.rs
 M core/src/tools/video_gen.rs
M  core/src/tui/workbench/mod.rs
M  core/src/tui/workbench/state.rs
M  core/src/usage/attribution_tests.rs
MM core/src/usage/mod.rs
M  core/src/usage/query_service.rs
M  core/src/workbench/pet.rs
?? core/src/agent/network_recovery.rs
?? core/src/gateway/session_load_bench.rs
?? core/src/gateway/session_read.rs
?? core/src/gateway/session_search.rs
?? core/src/governance/scenario_policy.default.yaml
?? core/src/harness_evo/
?? core/src/persistence/upgrade_guard.rs
?? core/src/tests/test_serialization.rs
```

注：以上是 porcelain 行数；`?? core/src/harness_evo/` 是折叠的未跟踪目录，一行不代表只有一个实际文件。

### 3.2 分类统计与全部 `MM` 文件

```text
MM=42 STAGED_M=138 WORKTREE_M=8 UNTRACKED=8 OTHER=79 TOTAL=275
```

```text
core/src/agent/mod.rs
core/src/agent/runtime.rs
core/src/agent/stream_loop.rs
core/src/agent/subagent.rs
core/src/agent/tool_cycle.rs
core/src/chain/cli.rs
core/src/chain/executor.rs
core/src/doctor/mod.rs
core/src/doctor/tests.rs
core/src/domain/capabilities.rs
core/src/events/envelope.rs
core/src/gateway/approvals.rs
core/src/gateway/chat.rs
core/src/gateway/checkpoint_rpc.rs
core/src/gateway/collab.rs
core/src/gateway/methods.rs
core/src/gateway/mod.rs
core/src/gateway/onboarding.rs
core/src/gateway/protocol.rs
core/src/gateway/server.rs
core/src/gateway/sessions.rs
core/src/gateway/system.rs
core/src/guard/approval_registry.rs
core/src/guard/gateway.rs
core/src/harness/subagent.rs
core/src/lib.rs
core/src/mcp/registry.rs
core/src/memory/inject.rs
core/src/memory/long_term.rs
core/src/memory/recall_probe.rs
core/src/memory/scoring.rs
core/src/memory/short_term.rs
core/src/memory/tiered.rs
core/src/mode/mod.rs
core/src/model/error_taxonomy.rs
core/src/model/llm.rs
core/src/persistence/session.rs
core/src/plan/runner.rs
core/src/sandbox/policy_store.rs
core/src/tools/builtin/web.rs
core/src/tools/media.rs
core/src/usage/mod.rs
```

`OTHER=79` 由 `A `、`AM`、`AD`、`D ` 组成，不属于用户点名的四类，但已完整保留在上面的原始状态输出中。

### 3.3 `chat.rs` 两份统计与全仓暂存规模

```text
=== CACHED_STAT ===
 core/src/gateway/chat.rs | 2580 ++++++++++++++++++++++++++++++++++++++++------
 1 file changed, 2277 insertions(+), 303 deletions(-)
=== WORKTREE_STAT ===
 core/src/gateway/chat.rs | 158 ++++++++++++++++++++++++++++++++++++++++-------
 1 file changed, 135 insertions(+), 23 deletions(-)
=== CACHED_NUMSTAT ===
2277	303	core/src/gateway/chat.rs
=== WORKTREE_NUMSTAT ===
135	23	core/src/gateway/chat.rs
TOTAL_CACHED_FILES=765
```

最终快照复核（2026-11-04T15:10:05+08:00）：

```text
MM core/src/gateway/chat.rs
=== FINAL_CACHED_NUMSTAT ===
2277	303	core/src/gateway/chat.rs
=== FINAL_WORKTREE_NUMSTAT ===
135	23	core/src/gateway/chat.rs
FINAL_TOTAL_CACHED_FILES=765
```

### 3.4 暂存差异 hunk 地图（用于函数级归类）

```text
@@ send / 幂等、attempt、turn 持久化与 spawn 收尾
@@ retry（新增）
@@ abort / session_owner
@@ memory_stable_prefix_with_layers / cross_project_hint / merged_turn_hint
@@ user_turn_count / record_turn_persisted_with_client_id
@@ last_message_is_unanswered_user / latest_turn_attempt
@@ TurnOptions 后的 prompt contract、tail budget、PromptInjection
@@ TurnUsageGuard
@@ run_turn / run_turn_inner 的 plan、Bloom、单轮三路径
@@ done_payload / send_response 的 attempt 参数
@@ tests：prompt contract、记忆楼层、chat.send/retry、attempt 审计
```

暂存完整 diff 为 3144 行，未将其全部复制进本报告；上述归类已按实际 diff 逐块核对，而非只依据文件名猜测。

### 3.5 工作树差异摘要（实际 diff 已全部核对）

```text
phase_b_memory_guard:
  - 返回 std::sync::MutexGuard<'static, ()>
  + 返回 crate::memory::inject::TestGuard，并加 #[track_caller]

isolated_memory_config:
  + set_persistent_path_for_test(Some(dir.join("memory_tiered.sqlite")))

cleanup_memory_config（新增，三条测试调用）:
  + set_persistent_path_for_test(None)
  + reset_for_test()
  + remove_dir_all，Windows 下有限次清理与告警

compaction_does_not_change_stable_prefix_sha / tiered_memory_*:
  + 断言夹具 remember 返回 true
  + 断言 System 前缀确实包含原始 memory_text
  + 输出前 40 字供编码/截断排查
  + 统一 cleanup_memory_config

test_chat_retry_reruns_provider_and_keeps_one_user_row:
  - 首轮 500 / SERVER / provider_unreachable
  + 首轮 400 / OTHER / unknown，确保人工 retry 前提成立

test_server_error_auto_recovers_in_same_attempt（新增）:
  + 500 先 waiting_network，再同一 attempt=1 自动 Done
  + attempts 仅一条且 succeeded，user 行仍为 1

test_chat_retry_concurrent_duplicate_executes_once:
  - 首轮 500
  + 首轮 400，避免自动恢复抢先完成
```

### 3.6 相关配套与依赖快照

```text
=== AGENT_MOD_CACHED ===
+pub mod energy_budget;
+pub mod introspection;
+pub mod turn_checkpoint;

=== AGENT_MOD_WORKTREE ===
+pub mod network_recovery;

=== STREAM_LOOP_CACHED_NUMSTAT ===
1072	274	core/src/agent/stream_loop.rs
=== STREAM_LOOP_WORKTREE_NUMSTAT ===
593	13	core/src/agent/stream_loop.rs
=== MEMORY_INJECT_CACHED_NUMSTAT ===
250	38	core/src/memory/inject.rs
=== MEMORY_INJECT_WORKTREE_NUMSTAT ===
52	20	core/src/memory/inject.rs
```

暂存版 `memory/inject.rs` 有 SQLite 持久化，但工作树测试所需 `TestGuard` 在当前工作树版本中；`network_recovery` 的模块登记也在工作树中。故只提交 `chat.rs` 不能形成自洽交付。

## 4. 风险清单

1. **跨文件依赖断裂（高）**：`chat.rs` 当前内容依赖其它暂存及工作树文件，单文件提交不能证明可编译。
2. **大规模误提交（高）**：当前全仓暂存为 765 路径，含 `core=260`、`webui=399` 等；无路径提交会把多任务一起卷入。
3. **任务归因误判（中高）**：把整份暂存差异归到断网续跑，会把 prompt contract、能量预算、记忆楼层、独立调度等一起错误归属；后续验收与回滚都会失焦。
4. **stash 造成二次破坏（高）**：文件回到 HEAD 后，其它仍引用新接口的文件会立即失配；恢复时还有 hunk 冲突风险。
5. **静态完整不等于验证完成（高）**：本审计未跑构建/测试，任何“已完整、可提交、已通过”的说法都超出证据。
6. **特殊状态需另行裁决（中高）**：`gateway/packs.rs` 为 `AD`，说明索引与工作树方向不同；冻结窗不能简单全量 add/commit。
7. **并行窗口漂移（中）**：本报告是 15:10 快照。其它任务继续修改时，应重新读取状态与 diff，不能把本报告当成永久事实。
