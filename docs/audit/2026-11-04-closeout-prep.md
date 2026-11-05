# 2026-11-04 收口备料（只读快照）

## 0. 结论先行

- 快照时间：**2026-11-04T12:32:43+08:00**；HEAD `526c0a7463fa42ea0f116a48577ef66a3aadf551`；`origin/master` `75450aa501912afe302e39f36646a5135ee0c55c`；分支状态 `## master...origin/master [ahead 3, behind 4]`。本轮**未运行构建、未运行测试、未暂存、未提交、未清理工作区**。
- `git status --porcelain=v1 -z --untracked-files=all` 共 **2915 个脏路径**：已修改 **605**、已暂存新增且工作树存在 **171**、删除 **3**、未跟踪 **2136**。其中索引（staged）共 **766** 个路径，索引后又有工作树改动的活动路径共 **89**；分类互不重叠，合计 605+171+3+2136=2915。
- 三个点名文件 `core/src/agent/network_recovery.rs`、`core/src/gateway/session_read.rs`、`core/src/gateway/session_timeline.rs` **均存在且均已有 mod 声明**。扩展核对 `session_search.rs`、`session_load_bench.rs`、`harness_evo/mod.rs` 也都有声明；本次所查范围内**缺 mod 声明数 = 0**。集成测试与 example 由 Cargo 自动发现，不需要 `mod`。
- **提交阻断现场**：`core/src/gateway/packs.rs` 状态为 `AD`：索引中有完整 466 行新文件，工作树已删除；当前 `core/src/gateway/methods.rs` 的活动差异同步移除 `packs.execute` 分发。提交前必须按“能力包后端撤线”整体裁决，不能误把 `AD` 当普通删除或只提交一半。
- **不建议把 2915 个路径一次性 `git add -A`**。未跟踪文件中大量是 `.qa-tmp`、基准运行证据、截图、`.exit` 与生成物；附录 D 已逐文件给出处理建议。既有索引 766 文件与后续活动改动须分层处理，共享文件用 hunk 级方案，不做整文件覆盖。
- **现在仍不跑全量**。等到“两条线已交回”后，按第 4 节独占执行：先 `webui` 重建，再 core lib 一次，再 `verify.sh --clean --all` 一次；真实退出码、权威失败数、失败测试全名与日志统一落 E 盘。

### 状态口径

| 类别 | 数量 | 口径 |
|---|---:|---|
| 已修改 | 605 | `M ` / ` M` / `MM`，不含新增与删除 |
| 已暂存新增且工作树存在 | 171 | `A ` / `AM`；`AM` 表示暂存后又改过 |
| 删除 | 3 | `D ` / `AD`；`AD` 同时属于索引新增与工作树删除，但此处只计一次 |
| 未跟踪 | 2136 | `??`，已展开所有文件，不只列目录 |
| **合计** | **2915** | 与状态条目数一致 |

## 1. 工作线归因说明与关键文件

归因是**按当前 diff 内容主题判断所有权**，不是猜测作者。索引中大量文件来自 2026-11-03 已准备的原子自洽包；只在索引中出现的文件标为“既有暂存原子包 / 主题”。`MM`/`AM` 表示同一文件同时含旧暂存 hunks 与新工作树 hunks，不能用整文件 `git add` 代替分组。

| 工作线 | 当前内容证据 | 代表文件 |
|---|---|---|
| 网络恢复与续跑 | 可重试错误表、退避预算、HEAD 探活、半截 assistant checkpoint、跨进程续跑、前端等待/恢复卡 | `agent/network_recovery.rs`、`agent/stream_loop.rs`、`gateway/chat.rs`、`core/tests/process_turn_resume.rs`、`ChatTurnRecoveryBanner.vue` |
| 会话读取与虚拟滚动 | 只读分页窄列扫描、搜索索引指纹复用、稳定 messageId、历史 LRU、动态测高窗口、搜索命中补页定位 | `session_read.rs`、`session_search.rs`、`session_load_bench.rs`、`useDynamicWindow.ts`、`chatHistoryCache.ts`、`ChatMessageList.vue` |
| 禁网闸门与文案 | `egress_guard` 接入模型/provider/Web/媒体/HEAD，统一 `SANDBOX_NETWORK_BLOCKED`；六语种改为部分覆盖 | `sandbox/policy_store.rs`、`model/llm.rs`、`tools/builtin/web*.rs`、`webui/src/locales/*.json` |
| 回执卡 | 真实工具证据不再被 `turnOutcome` 缺失否决，空证据显示降级卡 | `AssistantMessage.vue`、`DeliveryReceiptCard.vue`、`AssistantMessage.receipt.test.ts` |
| 能力包撤线与 Formation | 工作树删除 `packs.rs` 与 `packs.execute` 分发，前端保留诚实降级；FormationDock 挂载且旧 mock 路由移除 | `gateway/packs.rs`、`gateway/methods.rs`、`capabilities/packs/store.ts`、`FormationDock.vue`、`sharedRoutes.ts` |
| core 基线修复 | 对应 33 失败分诊中的审批、记忆、doctor、chain、schedule、media_edit 等 | `chain/executor.rs`、`guard/approval_policy.rs`、`memory/*`、`doctor/*` |
| 文档与门禁 / 打包 / 官网 | 基线数字、verify、安装打包脚本、官网静态页分属不同活动主题 | `docs/agents/02-build-and-test.md`、`scripts/verify.sh`、`scripts/package*.cmd`、`website/*` |

全部已修改文件的逐文件归属见附录 A；已暂存新增见附录 B；删除见附录 C；全部未跟踪文件见附录 D。

## 2. 关键新文件与 mod 声明核验

| 新文件 | 磁盘 | 状态 | 声明位置（当前行号） | 结论 |
|---|---|---|---|---|
| `core/src/agent/network_recovery.rs` | 存在 | `??` | `core/src/agent/mod.rs`<br>`18:pub mod network_recovery;` | 通过静态核对 |
| `core/src/gateway/session_read.rs` | 存在 | `??` | `core/src/gateway/mod.rs`<br>`81:pub(crate) mod session_read;` | 通过静态核对 |
| `core/src/gateway/session_timeline.rs` | 存在 | `A ` | `core/src/gateway/mod.rs`<br>`83:pub mod session_timeline;` | 通过静态核对 |
| `core/src/gateway/session_search.rs` | 存在 | `??` | `core/src/gateway/mod.rs`<br>`82:pub(crate) mod session_search;` | 通过静态核对 |
| `core/src/gateway/session_load_bench.rs` | 存在 | `??` | `core/src/gateway/mod.rs`<br>`86:mod session_load_bench;` | 通过静态核对 |
| `core/src/harness_evo/mod.rs` | 存在 | `??` | `core/src/lib.rs`<br>`58:pub mod harness_evo;` | 通过静态核对 |
| `core/src/harness_evo/tests.rs` | 存在 | `??` | `core/src/harness_evo/mod.rs`<br>`1184:mod tests;` | 通过静态核对 |

补充：`core/tests/process_turn_resume.rs` 是 Cargo integration test，`core/examples/media_edit_demo.rs` 是 example target，均不需要在 `lib.rs` 增加 `mod`。这里只证明“文件与声明同时存在”，**不代替后续编译验证**。

## 3. 提交分组建议（只给方案）

### 3.1 顺序与边界

1. **G0：既有暂存原子自洽包**。范围为快照中全部 staged 路径（完整清单见 3.3）；先冻结索引，核对 `AD packs.rs` 是否有意保留在历史中。若按当前索引提交，它会引入 packs 后端，后续 G4 再撤掉；中间提交不 push。若希望净历史更短，可在提交前重排 packs 相关 hunks，但必须重新做一致性核验。
2. **G1：网络恢复与续跑**。包含 Rust 恢复策略/断点、gateway 事件、跨进程测试、前端恢复卡与六语种 `networkRecovery`，以及 `network_recovery.rs` 中的禁网 HEAD 对照；与 G3 对同一文件按 hunks 协同。
3. **G2：会话读取与虚拟滚动**。包含只读分页、搜索索引、负载基准、稳定 messageId、历史缓存、动态窗口和搜索定位；实现、mod、RPC 类型、测试与样式契约同批。
4. **G3：禁网闸门与六语种部分覆盖文案**。按 egress 审计中的 12 个生产文件 + `mock_http.rs` + `network_recovery.rs` 的 HEAD guard/测试 + 六语种两个 `blockAll*` 键 + 两份审计文档；不得把网络恢复其它 hunks 意外带入。
5. **G4：能力包后端撤线与 Formation 前端**。`AD packs.rs`、`methods.rs` 删除分发、前端 3D 诚实降级、FormationDock 与路由/测试同组；它是当前工作树相对 G0 的净撤线，不可只删 Rust 文件而留下声明。
6. **G5：回执卡**。两个组件、两条测试、六语种 `noReceipt` 与审计截图/报告同批。
7. **G6：core 基线修复**。按 33 失败分诊主题再拆审批、记忆、chain/doctor/schedule/media_edit，避免把不相关生产修复揉成“过测提交”；不得放宽断言。
8. **G7：文档、门禁、官网与打包分别成组**。`scripts/verify.sh` 与基线文档一组；官网与证据一组；安装器/package 脚本一组；bench 任务定义、执行工具和运行证据一组。`.qa-tmp`、`.exit`、临时截图和生成物不随源码提交。

**共享文件纪律**：`ChatView.vue` 同时含 G1/G2；`App.vue` 同时含 G2/G4；六个 locale 同时含 G1/G3/G5；`agent/mod.rs`、`gateway/mod.rs` 同时含 G0 与后续声明；`network_recovery.rs` 同时含 G1/G3。后续若执行分组，只能基于明确 hunks，不可整文件覆盖他人的工作。

### 3.2 活动主题文件清单

<details><summary>网络恢复与续跑：22 个路径</summary>

```text
core/src/agent/mod.rs
core/src/agent/network_recovery.rs
core/src/agent/runtime.rs
core/src/agent/stream_loop.rs
core/src/gateway/chat.rs
core/src/gateway/checkpoint_rpc.rs
core/src/persistence/session.rs
core/tests/process_turn_resume.rs
webui/src/components/chat/ChatTurnRecoveryBanner.test.ts
webui/src/components/chat/ChatTurnRecoveryBanner.vue
webui/src/composables/chat/useChatRpcEventHandlers.test.ts
webui/src/composables/chat/useChatRpcEventHandlers.ts
webui/src/composables/chat/useChatSend.resumeInterrupted.test.ts
webui/src/composables/chat/useChatSend.retry.test.ts
webui/src/composables/chat/useChatSend.ts
webui/src/locales/de.json
webui/src/locales/en.json
webui/src/locales/es.json
webui/src/locales/fr.json
webui/src/locales/ja.json
webui/src/locales/zh-Hans.json
webui/src/views/ChatView.vue
```

</details>

<details><summary>会话读取与虚拟滚动：27 个路径</summary>

```text
core/src/gateway/mod.rs
core/src/gateway/session_load_bench.rs
core/src/gateway/session_read.rs
core/src/gateway/session_search.rs
core/src/gateway/sessions.rs
webui/src/App.vue
webui/src/components/CommandPalette.test.ts
webui/src/components/CommandPalette.vue
webui/src/components/chat/ChatMessageList.virtual.bench.test.ts
webui/src/components/chat/ChatMessageList.virtual.test.ts
webui/src/components/chat/ChatMessageList.vue
webui/src/composables/chat/chatHistoryCache.ts
webui/src/composables/chat/useChatForkController.ts
webui/src/composables/chat/useChatHistory.cache.bench.test.ts
webui/src/composables/chat/useChatHistory.cache.test.ts
webui/src/composables/chat/useChatHistory.ts
webui/src/composables/useDynamicWindow.test.ts
webui/src/composables/useDynamicWindow.ts
webui/src/composables/useSessions.ts
webui/src/styles/chat-surface-v2.css
webui/src/styles/chat-surface-v2.virtual.contract.test.ts
webui/src/types/rpc.ts
webui/src/utils/chat/messageTarget.test.ts
webui/src/utils/chat/messageTarget.ts
webui/src/utils/chat/sessionLoadState.test.ts
webui/src/utils/chat/sessionLoadState.ts
webui/src/views/ChatView.vue
```

</details>

<details><summary>禁网闸门与文案：21 个路径</summary>

```text
core/src/agent/network_recovery.rs
core/src/gateway/custom_providers.rs
core/src/gateway/onboarding.rs
core/src/model/error_taxonomy.rs
core/src/model/llm.rs
core/src/sandbox/policy_store.rs
core/src/tests/mock_http.rs
core/src/tools/audio.rs
core/src/tools/builtin/web.rs
core/src/tools/builtin/web_search.rs
core/src/tools/image_gen.rs
core/src/tools/media.rs
core/src/tools/video_gen.rs
docs/audit/2026-11-04-egress-phase1.md
docs/audit/2026-11-04-network-block-phase1-impact.md
webui/src/locales/de.json
webui/src/locales/en.json
webui/src/locales/es.json
webui/src/locales/fr.json
webui/src/locales/ja.json
webui/src/locales/zh-Hans.json
```

</details>

<details><summary>回执卡：12 个路径</summary>

```text
docs/audit/2026-11-03-receipt-card-zero.md
docs/audit/2026-11-03-receipt-card-zero.png
webui/src/components/chat/AssistantMessage.receipt.test.ts
webui/src/components/chat/AssistantMessage.tool-state-scope.test.ts
webui/src/components/chat/AssistantMessage.vue
webui/src/components/chat/DeliveryReceiptCard.vue
webui/src/locales/de.json
webui/src/locales/en.json
webui/src/locales/es.json
webui/src/locales/fr.json
webui/src/locales/ja.json
webui/src/locales/zh-Hans.json
```

</details>

<details><summary>能力包撤线与 Formation：16 个路径</summary>

```text
core/src/domain/capabilities.rs
core/src/gateway/methods.rs
core/src/gateway/mod.rs
core/src/gateway/packs.rs
core/src/gateway/protocol.rs
scripts/packs/run_pack.py
webui/src/App.vue
webui/src/capabilities/packs/packs.test.ts
webui/src/capabilities/packs/store.ts
webui/src/features/formation/FormationDock.test.ts
webui/src/features/formation/FormationDock.vue
webui/src/features/formation/FormationView.test.ts
webui/src/features/formation/FormationView.vue
webui/src/features/formation/copy.ts
webui/src/router/primaryRail.test.ts
webui/src/router/sharedRoutes.ts
```

</details>

<details><summary>core 基线修复：26 个路径</summary>

```text
core/src/agent/sparse_activation.rs
core/src/agent/subagent.rs
core/src/agent/tool_cycle.rs
core/src/bot/migration.rs
core/src/chain/cli.rs
core/src/chain/executor.rs
core/src/context/compaction.rs
core/src/doctor/mod.rs
core/src/doctor/tests.rs
core/src/gateway/system.rs
core/src/guard/approval_policy.rs
core/src/harness/subagent.rs
core/src/mcp/registry.rs
core/src/memory/inject.rs
core/src/memory/long_term.rs
core/src/memory/recall_probe.rs
core/src/memory/scoring.rs
core/src/memory/short_term.rs
core/src/memory/tiered.rs
core/src/sandbox/snapshot.rs
core/src/schedule/runner.rs
core/src/tests/joint_call.rs
core/src/tests/team_kernel_e2e.rs
core/src/tools/media_edit.rs
docs/audit/2026-11-03-core-lib-33-triage.json
docs/audit/2026-11-03-core-lib-33-triage.md
```

</details>

<details><summary>Harness Evo：3 个路径</summary>

```text
core/src/harness_evo/mod.rs
core/src/harness_evo/tests.rs
core/src/lib.rs
```

</details>

<details><summary>文档与门禁：35 个路径</summary>

```text
.github/workflows/ci.yml
AGENTS.md
docs/agents/02-build-and-test.md
docs/agents/gotchas/01-toolchain-and-environment.md
docs/agents/gotchas/02-test-isolation-and-gate-coverage.md
docs/agents/gotchas/03-dual-engine-and-approval.md
docs/agents/gotchas/04-gateway-sidecar-and-engine-semantics.md
docs/agents/gotchas/05-release-hygiene-and-delivery.md
docs/agents/gotchas/06-frontend-and-doc-claims.md
docs/architecture.md
scripts/audit-gate-strength.py
scripts/bench/cache/bench_handoff_vs_compact.py
scripts/case_pack.py
scripts/check-design-authority.py
scripts/check-disk-budget.py
scripts/check-doc-claim-contracts.py
scripts/check-doc-quality.py
scripts/check-doc-size.py
scripts/check-installed-build.py
scripts/check-pricing-config.py
scripts/check-simple-task-latency.mjs
scripts/check-website-authority.py
scripts/check-website-links.py
scripts/check-website-prices.py
scripts/check-website-runtime.cjs
scripts/design-authority-baseline.json
scripts/disk-hygiene.ps1
scripts/doc-claim-contracts.json
scripts/generate-third-party-inventory.py
scripts/package_baota.py
scripts/packs/run_pack.py
scripts/pricing-test.cjs
scripts/test_case_pack.py
scripts/validate_plugin_manifest.py
scripts/verify.sh
```

</details>

<details><summary>打包发布：3 个路径</summary>

```text
installer/build.ps1
scripts/package_app.cmd
scripts/package_full.cmd
```

</details>

<details><summary>官网：3 个路径</summary>

```text
website/index.html
website/main.js
website/styles.css
```

</details>

### 3.3 G0 索引快照完整清单

以下 766 个路径在快照时 `XY` 第一位非空白；它表示**索引内容**，不表示工作树最新内容。

```text
MM .github/workflows/ci.yml
MM AGENTS.md
M  CHANGELOG.md
M  Cargo.lock
M  README.md
M  README.zh-Hans.md
M  THIRD_PARTY_NOTICES.md
M  core/Cargo.toml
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
M  core/src/events/envelope.rs
M  core/src/events/product.rs
M  core/src/gateway/a2a.rs
M  core/src/gateway/approvals.rs
M  core/src/gateway/artifacts.rs
M  core/src/gateway/assistant.rs
M  core/src/gateway/auth.rs
M  core/src/gateway/cache.rs
M  core/src/gateway/capability_scan.rs
MM core/src/gateway/chat.rs
MM core/src/gateway/checkpoint_rpc.rs
M  core/src/gateway/clarify.rs
M  core/src/gateway/collab.rs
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
M  core/src/gateway/server.rs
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
M  core/src/guard/approval_registry.rs
M  core/src/guard/gateway.rs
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
M  core/src/mode/mod.rs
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
A  core/src/node/mod.rs
M  core/src/observability/io_report.rs
M  core/src/orchestration/mod.rs
M  core/src/persistence/config.rs
MM core/src/persistence/session.rs
A  core/src/plan/checkpoint.rs
M  core/src/plan/mod.rs
M  core/src/plan/runner.rs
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
AM core/src/tests/team_kernel_e2e.rs
M  core/src/tools/builtin.rs
MM core/src/tools/builtin/web.rs
A  core/src/tools/code2video.rs
M  core/src/tools/computer_use.rs
A  core/src/tools/detectorscope.rs
M  core/src/tools/fs_path.rs
MM core/src/tools/media.rs
AM core/src/tools/media_edit.rs
M  core/src/tools/mod.rs
A  core/src/tools/reliability.rs
M  core/src/tools/skill_tools.rs
M  core/src/tools/terminal.rs
A  core/src/tools/timeout_policy.rs
M  core/src/tui/workbench/mod.rs
M  core/src/tui/workbench/state.rs
M  core/src/usage/attribution_tests.rs
M  core/src/usage/mod.rs
M  core/src/usage/query_service.rs
M  core/src/workbench/pet.rs
M  deliverables/gstack/smoke-gateway-2026-08-17.md
A  docs/D_Downloads_Marguerite_qa_prompt_marguerite.md_D_Downloads_Marguerite_qa_pr_2026-10-26_11-16.md
M  docs/README.md
MM docs/agents/02-build-and-test.md
M  docs/agents/03-invariants.md
M  docs/agents/04-gotchas.md
M  docs/agents/06-doc-cli-drift.md
M  docs/agents/07-third-party.md
MM docs/architecture.md
M  docs/archive/PRD_Marguerite_MVP.md
M  docs/archive/UNIFIED-WORKBENCH-v2.md
M  docs/archive/architecture.md
M  docs/archive/bloom-mode-engineering-standard-v2.0.md
M  docs/archive/cli-integration-plan.md
M  docs/archive/dsd-research-report.md
M  docs/archive/dsh-fusion-v2-2026-08-21.md
M  docs/archive/dsh-fusion-v3-2026-08-21.md
M  docs/archive/ops-dev-workbench-design-v1.md
M  docs/archive/qa_prompt_marguerite.md
M  docs/archive/qa_prompt_marguerite_v2.md
A  docs/audit/2026-11-03-untracked-manifest.md
M  docs/cli-reference.md
M  docs/decisions/B1-task-execution-quality-design.md
M  docs/development.md
M  docs/goal.md
M  docs/heavy-runtime-guide.md
M  docs/internal/PHASE_D_PROGRESS.md
M  docs/internal/Security_Audit_L3_Sandbox_2026-08-11.md
M  docs/mcp.md
M  docs/overview.md
A  docs/persona/2026-11-02-user-mind-model.md
A  docs/persona/loader-interface.md
A  docs/persona/master-charter.yaml
M  docs/planning/cli-tui-optimization-plan.md
M  docs/research/ecosystem-025-to-027-delta.md
M  docs/后端开发规范_v1.1.md
M  gui/package-lock.json
M  gui/package.json
M  gui/src-tauri/Cargo.toml
M  gui/src-tauri/build.rs
M  gui/src-tauri/capabilities/default.json
M  gui/src-tauri/capabilities/pet-overlay.json
M  gui/src-tauri/gen/schemas/acl-manifests.json
M  gui/src-tauri/gen/schemas/capabilities.json
M  gui/src-tauri/gen/schemas/desktop-schema.json
M  gui/src-tauri/gen/schemas/windows-schema.json
M  gui/src-tauri/src/lib.rs
M  gui/src-tauri/tauri.conf.json
M  installer/Marguerite.Downloader/DownloaderWindow.xaml
M  installer/Marguerite.Downloader/Marguerite.Downloader.csproj
M  installer/Marguerite.Setup/Localization.cs
M  installer/Marguerite.Setup/MainWindow.xaml
M  installer/Marguerite.Setup/Marguerite.Setup.csproj
M  installer/Marguerite.Setup/Services/InstallerRunner.cs
MM installer/build.ps1
M  pyengine/THIRD_PARTY_NOTICES.md
M  pyengine/src/opensquilla/channels/contract.py
M  pyengine/src/opensquilla/channels/dingtalk.py
M  pyengine/src/opensquilla/channels/discord.py
M  pyengine/src/opensquilla/channels/feishu.py
M  pyengine/src/opensquilla/channels/matrix.py
M  pyengine/src/opensquilla/channels/qq.py
M  pyengine/src/opensquilla/channels/registry.py
M  pyengine/src/opensquilla/channels/slack.py
M  pyengine/src/opensquilla/channels/telegram.py
M  pyengine/src/opensquilla/channels/wecom.py
M  pyengine/src/opensquilla/engine/artifact_delivery.py
M  pyengine/src/opensquilla/engine/steps/inject_platform_hint.py
M  pyengine/src/opensquilla/gateway/boot.py
M  pyengine/tests/test_engine/test_agent_llm_budget.py
M  pyengine/tests/test_engine/test_agent_max_iterations.py
M  pyengine/tests/test_engine/test_prompt_design_stage1.py
M  pyengine/tests/test_gateway/test_asyncio_connection_noise_filter.py
M  scripts/README.md
A  scripts/assertion-weakening-allowlist.json
A  scripts/assertion-weakening-baseline.json
A  scripts/audit-wiring.py
A  scripts/check-assertion-strength.mjs
M  scripts/check-capability-claims.py
A  scripts/check-commit-consistency.py
M  scripts/check-doc-cli-drift.py
A  scripts/check-license-headers.py
A  scripts/check-page-budget.py
A  scripts/check-placeholder-data.py
M  scripts/check-readme-claims.py
A  scripts/check-setting-readpoints.py
A  scripts/check-silent-failures.mjs
A  scripts/check-test-baselines.py
M  scripts/check_gui_shell_config.py
M  scripts/gen-market-index.mjs
A  scripts/license-baseline.json
MM scripts/package_app.cmd
MM scripts/package_full.cmd
A  scripts/page-budget.json
A  scripts/setting-readpoints.json
A  scripts/silent-failures-baseline.json
A  scripts/stage-third-party-notices.py
MM scripts/verify.sh
A  scripts/wiring-baseline.json
M  tui/Cargo.toml
M  webui/e2e/bootSeen.ts
M  webui/package-lock.json
M  webui/package.json
M  webui/playwright.config.ts
M  webui/public/splash.html
M  webui/scripts/check-architecture.mjs
M  webui/scripts/check-rpc-contract.mjs
M  webui/scripts/i18n-cjk-baseline.json
M  webui/src/App.sidebar-contract.test.ts
M  webui/src/App.sidebar-icon-rail.test.ts
MM webui/src/App.vue
M  webui/src/app/useNavigation.ts
M  webui/src/assets/base.css
M  webui/src/assets/boot.css
M  webui/src/assets/foundation.css
A  webui/src/capabilities/packs/PackPanel.vue
A  webui/src/capabilities/packs/intents.ts
A  webui/src/capabilities/packs/registry.ts
A  webui/src/capabilities/packs/schema.ts
AM webui/src/capabilities/packs/store.ts
M  webui/src/components/AmbienceLayer.vue
M  webui/src/components/AppContextMenu.vue
M  webui/src/components/AppStatusBar.vue
M  webui/src/components/BgmControl.vue
MM webui/src/components/CommandPalette.test.ts
MM webui/src/components/CommandPalette.vue
M  webui/src/components/ConfirmModal.vue
M  webui/src/components/ControlSwitch.vue
M  webui/src/components/DataTable.vue
M  webui/src/components/DesktopUpdateIndicator.vue
M  webui/src/components/DiagnosticsBundleDialog.vue
M  webui/src/components/FileQuickOpen.vue
A  webui/src/components/GatewayFailureBanner.vue
M  webui/src/components/GlassBackdrop.vue
M  webui/src/components/HistoryLoadSentinel.vue
M  webui/src/components/LoadingSpinner.vue
A  webui/src/components/ModalShell.vue
M  webui/src/components/ModeBadge.vue
M  webui/src/components/ModeHintBar.test.ts
M  webui/src/components/ModeHintBar.vue
M  webui/src/components/OnboardingOverlay.vue
M  webui/src/components/PendingRestartBanner.vue
M  webui/src/components/ProjectWorkspaceCreateDialog.vue
M  webui/src/components/ProjectWorkspaceEditDialog.vue
M  webui/src/components/ProjectWorkspacePickerDialog.vue
M  webui/src/components/RouteHubShell.vue
M  webui/src/components/SetupNeedList.vue
M  webui/src/components/SidebarConversations.rowTime.test.ts
M  webui/src/components/SidebarConversations.vue
M  webui/src/components/SidebarResizer.vue
M  webui/src/components/SupportDiagnosticsMenu.vue
M  webui/src/components/ToastHost.vue
M  webui/src/components/UpdateBanner.vue
M  webui/src/components/UpdateDialog.vue
M  webui/src/components/boot/BootOrchestra.vue
M  webui/src/components/boot/bootSequence.ts
M  webui/src/components/channels/ChannelComposeSurface.vue
M  webui/src/components/channels/ChannelConfigEditor.vue
M  webui/src/components/channels/ChannelMembersPanel.vue
M  webui/src/components/channels/ChannelTypeGallery.vue
M  webui/src/components/chat/ActivityDisclosure.vue
M  webui/src/components/chat/ActivityNarration.vue
M  webui/src/components/chat/ActivityToolDetails.vue
M  webui/src/components/chat/AgentPersonaBadge.vue
M  webui/src/components/chat/ApprovalCard.vue
M  webui/src/components/chat/ArtifactChip.vue
M  webui/src/components/chat/ArtifactInlineEditor.vue
M  webui/src/components/chat/AssistantActivityTimeline.vue
MM webui/src/components/chat/AssistantMessage.vue
M  webui/src/components/chat/AudioArtifactCard.vue
M  webui/src/components/chat/ChatArtifactList.vue
M  webui/src/components/chat/ChatComposer.imageGuard.test.ts
M  webui/src/components/chat/ChatComposer.popovers.test.ts
M  webui/src/components/chat/ChatComposer.voice.test.ts
M  webui/src/components/chat/ChatComposer.vue
M  webui/src/components/chat/ChatComposerAddMenu.vue
M  webui/src/components/chat/ChatComposerContextBar.vue
M  webui/src/components/chat/ChatComposerModelRouting.vue
M  webui/src/components/chat/ChatComposerPlanMode.vue
M  webui/src/components/chat/ChatComposerRunMode.vue
M  webui/src/components/chat/ChatContextMeter.test.ts
M  webui/src/components/chat/ChatContextMeter.vue
M  webui/src/components/chat/ChatEffortSlider.vue
M  webui/src/components/chat/ChatHeaderActions.vue
M  webui/src/components/chat/ChatMessageList.layout.test.ts
MM webui/src/components/chat/ChatMessageList.vue
M  webui/src/components/chat/ChatModelIndicator.vue
M  webui/src/components/chat/ChatSessionRecoveryStatus.vue
M  webui/src/components/chat/ChatStallNotice.vue
M  webui/src/components/chat/ClarifyCard.vue
M  webui/src/components/chat/CompactionEvent.vue
M  webui/src/components/chat/ComputerUseActivityCard.vue
M  webui/src/components/chat/ContentSheet.vue
M  webui/src/components/chat/ConversationMinimap.vue
MM webui/src/components/chat/DeliveryReceiptCard.vue
M  webui/src/components/chat/EmptyStateChips.vue
M  webui/src/components/chat/EscalationCard.vue
M  webui/src/components/chat/ExecutionTodoMarker.vue
M  webui/src/components/chat/ExpertSessionPicker.vue
M  webui/src/components/chat/FileChangeCard.vue
M  webui/src/components/chat/FileChangeDiffViewer.vue
M  webui/src/components/chat/FileChangesDrawer.vue
M  webui/src/components/chat/FileExplorerPanel.vue
M  webui/src/components/chat/FullMessageModal.vue
M  webui/src/components/chat/HandoffNoticeCard.vue
M  webui/src/components/chat/HeartbeatWaitIndicator.vue
M  webui/src/components/chat/LandingHero.vue
M  webui/src/components/chat/MemoryFloorsPopover.test.ts
M  webui/src/components/chat/MemoryFloorsPopover.vue
M  webui/src/components/chat/MetaPreflightCard.vue
M  webui/src/components/chat/MetaRibbon.vue
M  webui/src/components/chat/MetaSkillSetupCard.vue
M  webui/src/components/chat/ModeMatrix.vue
M  webui/src/components/chat/OrchestrationRunCard.vue
M  webui/src/components/chat/PlanRunRibbon.test.ts
M  webui/src/components/chat/PlanRunRibbon.vue
M  webui/src/components/chat/PromptCacheKeepaliveDialog.vue
M  webui/src/components/chat/RightSidebar.test.ts
M  webui/src/components/chat/RightSidebar.vue
M  webui/src/components/chat/RouterFxStrip.test.ts
M  webui/src/components/chat/RouterFxStrip.vue
M  webui/src/components/chat/RunModePanel.test.ts
M  webui/src/components/chat/RunModePanel.vue
M  webui/src/components/chat/SharePreviewModal.vue
M  webui/src/components/chat/SideChatPanel.test.ts
M  webui/src/components/chat/SourcesRow.vue
M  webui/src/components/chat/SubagentCard.vue
M  webui/src/components/chat/SystemMessage.vue
M  webui/src/components/chat/ToolInvocationCard.vue
M  webui/src/components/chat/TurnSuggestions.test.ts
M  webui/src/components/chat/UserMessage.vue
M  webui/src/components/chat/VideoArtifactCard.vue
A  webui/src/components/chat/WorkEvidenceStrip.vue
M  webui/src/components/chat/line/CriteriaSheet.vue
M  webui/src/components/chat/line/FiveWhyCard.vue
M  webui/src/components/chat/line/LineComposer.vue
M  webui/src/components/chat/line/LineDock.vue
M  webui/src/components/chat/line/LineRunCard.vue
M  webui/src/components/chat/line/PreflightCard.vue
M  webui/src/components/chat/line/RosterSheet.vue
M  webui/src/components/chat/line/ShapeRail.vue
M  webui/src/components/chat/parts/ReasoningPart.vue
M  webui/src/components/chat/parts/StatusHistoryPart.vue
M  webui/src/components/chat/parts/TextPart.vue
M  webui/src/components/cron/CronRunHistory.vue
M  webui/src/components/device-twin/DeviceTwinStage.vue
M  webui/src/components/fleet/RunNodeCard.vue
M  webui/src/components/island/DeviceIslandNode.vue
M  webui/src/components/island/IslandWorld3D.vue
M  webui/src/components/island/game/IslandGame2D.vue
M  webui/src/components/marguerite/MargueriteRidge.vue
M  webui/src/components/model/GateReport.vue
M  webui/src/components/multimodal/MaterialSourcePicker.vue
M  webui/src/components/overview/AdvancedCliSteps.vue
M  webui/src/components/pet/DesktopPet.vue
A  webui/src/components/pet/PetCapabilityCard.vue
M  webui/src/components/pet/pet3d/Pet3DScene.ts
A  webui/src/components/pet/pet3d/canvasHealth.ts
A  webui/src/components/pet/petCapabilities.ts
A  webui/src/components/pet/petCardPlacement.ts
A  webui/src/components/pet/petOcclusion.ts
A  webui/src/components/pet/petPreference.ts
A  webui/src/components/pet/petPulse.ts
M  webui/src/components/pet/petRenderer.ts
M  webui/src/components/pet/skins.ts
M  webui/src/components/run/RunTrace.vue
M  webui/src/components/sandbox/SandboxSetupDialog.vue
M  webui/src/components/sessions/SessionInspectDrawer.vue
M  webui/src/components/sessions/SessionsAttentionStrip.vue
M  webui/src/components/sessions/SessionsLedger.vue
M  webui/src/components/sessions/SessionsTaskInput.vue
M  webui/src/components/settings/CrossProjectMemoryPanel.vue
A  webui/src/components/settings/CustomProvidersSection.vue
M  webui/src/components/settings/GatewayStatusBlock.vue
M  webui/src/components/settings/GlassLab.vue
M  webui/src/components/settings/KnowledgeBasePanel.vue
M  webui/src/components/settings/MemoryLayersPanel.vue
M  webui/src/components/settings/MemoryLearningGroup.vue
M  webui/src/components/settings/ProfileCard.vue
M  webui/src/components/settings/SandboxSettingsPanel.vue
M  webui/src/components/settings/SettingsAdvancedPanel.vue
M  webui/src/components/settings/SettingsAppearancePanel.vue
M  webui/src/components/settings/SettingsDialog.vue
M  webui/src/components/settings/SettingsDoctorPanel.vue
M  webui/src/components/settings/SettingsExtensionsPanel.vue
A  webui/src/components/settings/SettingsHubPanel.vue
M  webui/src/components/settings/SettingsKeyboardPanel.vue
M  webui/src/components/settings/SettingsMemoryPanel.vue
M  webui/src/components/settings/SetupConnectionPanel.vue
M  webui/src/components/settings/TaskQueuePanel.vue
M  webui/src/components/settings/settings-layering.contract.test.ts
A  webui/src/components/settings/settingsDestinations.ts
M  webui/src/components/setup/ChannelBrandMark.vue
M  webui/src/components/setup/SetupCapabilitiesPanel.vue
M  webui/src/components/setup/SetupModelCombobox.vue
M  webui/src/components/setup/SetupModelStrategyPanel.vue
M  webui/src/components/setup/SetupProviderCatalogDialog.vue
M  webui/src/components/setup/SetupProviderCredentialCard.vue
M  webui/src/components/setup/SetupProviderPanel.test.ts
M  webui/src/components/setup/SetupProviderPanel.vue
M  webui/src/components/setup/SetupProviderRecommendation.vue
M  webui/src/components/setup/SetupTierTable.vue
A  webui/src/components/shell/BottomSheetHost.vue
M  webui/src/components/shell/CommandDeck.vue
A  webui/src/components/shell/DockHost.vue
A  webui/src/components/shell/DockTaskFeed.vue
M  webui/src/components/shell/ProvenanceDrawer.vue
M  webui/src/components/shell/TitleBarControls.vue
A  webui/src/components/shell/TopDropPanel.vue
A  webui/src/components/shell/TopbarStatusBand.vue
M  webui/src/components/shell/topbarStructure.test.ts
M  webui/src/components/skills/BaotaCredentialsDialog.vue
M  webui/src/components/skills/SkillGroup.vue
M  webui/src/components/skills/SkillTile.vue
M  webui/src/components/task/ModeImpactCard.test.ts
M  webui/src/components/team/TeamBoardRunBar.vue
M  webui/src/components/team/TeamMemberActivity.vue
M  webui/src/components/team/TeamMemberCard.vue
M  webui/src/components/usage/UsageSessionsTable.vue
M  webui/src/components/usage/UsageSummaryStats.vue
M  webui/src/components/workbench/AppWorkbench.vue
M  webui/src/components/workbench/ArtifactCollectionPanel.vue
M  webui/src/components/workbench/ArtifactPreviewPanel.vue
M  webui/src/components/workbench/BrowserCdpPanel.vue
M  webui/src/components/workbench/EditorPanel.vue
M  webui/src/components/workbench/GoalPanel.vue
M  webui/src/components/workbench/RuntimePanel.vue
M  webui/src/components/workbench/TerminalPanel.vue
M  webui/src/components/workbench/WorkbenchAddMenu.vue
M  webui/src/components/workbench/WorkbenchHost.vue
A  webui/src/composables/chat/chatColumnLayout.ts
A  webui/src/composables/chat/chatWorkbenchEntry.ts
M  webui/src/composables/chat/useChatApprovals.ts
A  webui/src/composables/chat/useChatCommandRegistry.ts
MM webui/src/composables/chat/useChatHistory.ts
M  webui/src/composables/chat/useChatPlans.ts
M  webui/src/composables/chat/useChatRenderedMessages.ts
M  webui/src/composables/chat/useChatRpcEventHandlers.issue344.test.ts
MM webui/src/composables/chat/useChatRpcEventHandlers.test.ts
MM webui/src/composables/chat/useChatRpcEventHandlers.ts
M  webui/src/composables/chat/useChatRunModeController.ts
MM webui/src/composables/chat/useChatSend.ts
D  webui/src/composables/chat/useChatSidebarPanels.buildSidebarTasks.test.ts
M  webui/src/composables/chat/useChatSidebarPanels.ts
A  webui/src/composables/chat/useWorkEvidence.ts
M  webui/src/composables/setup/settingsSections.ts
M  webui/src/composables/setup/useSetupCatalog.ts
A  webui/src/composables/shell/shellCopy.ts
A  webui/src/composables/shell/shellLayout.ts
A  webui/src/composables/shell/shellShortcuts.ts
A  webui/src/composables/ui/tipPlacement.ts
M  webui/src/composables/usage/useUsageData.ts
M  webui/src/composables/usePanelResize.test.ts
M  webui/src/composables/usePanelResize.ts
MM webui/src/composables/useSessions.ts
A  webui/src/directives/tip.ts
A  webui/src/features/cost-visibility/ByokStatusCard.vue
AM webui/src/features/formation/FormationView.vue
A  webui/src/features/formation/api.ts
A  webui/src/features/formation/components/FormationBudgetPanel.vue
A  webui/src/features/formation/components/FormationCompilerPanel.vue
A  webui/src/features/formation/components/FormationNodeCard.vue
A  webui/src/features/formation/components/FormationOrgGraph.vue
A  webui/src/features/formation/components/FormationSessionTimeline.vue
A  webui/src/features/formation/components/FormationSwitchRow.vue
A  webui/src/features/formation/components/FormationTimeline.vue
AM webui/src/features/formation/copy.ts
A  webui/src/features/formation/format.ts
A  webui/src/features/formation/presets.ts
A  webui/src/features/formation/types.ts
A  webui/src/features/formation/useFormationLab.ts
A  webui/src/features/media-edit/MediaEditPanel.vue
A  webui/src/features/media-edit/model.ts
A  webui/src/features/media-edit/useMediaEditProject.ts
A  webui/src/features/turn-changeset/SessionTimelinePanel.vue
A  webui/src/features/turn-changeset/TurnChangeSetList.vue
A  webui/src/features/turn-changeset/model.ts
A  webui/src/features/turn-changeset/timelineModel.ts
A  webui/src/features/turn-changeset/turnRevertBus.ts
A  webui/src/features/turn-changeset/useSessionTimeline.ts
A  webui/src/features/turn-changeset/useTurnChangeSet.ts
A  webui/src/features/turn-summary/TurnSummaryCard.vue
A  webui/src/features/turn-summary/turnMetrics.ts
M  webui/src/i18n/i18n.test.ts
M  webui/src/lib/rpc.ts
MM webui/src/locales/de.json
MM webui/src/locales/en.json
MM webui/src/locales/es.json
MM webui/src/locales/fr.json
MM webui/src/locales/ja.json
MM webui/src/locales/zh-Hans.json
M  webui/src/main.ts
M  webui/src/platform/desktopBridge.ts
M  webui/src/router/desktopRoutes.ts
M  webui/src/router/nav.test.ts
M  webui/src/router/nav.ts
M  webui/src/router/sharedRoutes.test.ts
MM webui/src/router/sharedRoutes.ts
M  webui/src/stores/rpc.ts
A  webui/src/stores/shellLayout.ts
M  webui/src/stores/shortcuts.test.ts
M  webui/src/stores/shortcuts.ts
M  webui/src/styles/apple-modern.css
M  webui/src/styles/attention-system.css
M  webui/src/styles/chat-reading-column.contract.test.ts
M  webui/src/styles/chat-shared.css
AM webui/src/styles/chat-surface-v2.css
M  webui/src/styles/chat-view.css
M  webui/src/styles/control-visual-system.css
A  webui/src/styles/layers.css
M  webui/src/styles/settings-forms.css
A  webui/src/styles/shell-a11y.css
M  webui/src/themes/ember/world.css
M  webui/src/themes/liquid-glass/world.css
M  webui/src/themes/marguerite-night/world.css
M  webui/src/themes/miami/world.css
M  webui/src/themes/out-of-register/skin.css
M  webui/src/themes/synthwave/world.css
M  webui/src/themes/vapor/world.css
M  webui/src/types/chat.ts
M  webui/src/types/plans.ts
MM webui/src/types/rpc.ts
M  webui/src/types/sandbox.ts
A  webui/src/utils/chat/errorCardClearance.ts
M  webui/src/utils/chat/errors.test.ts
M  webui/src/utils/chat/errors.ts
M  webui/src/utils/chat/historyMerge.test.ts
M  webui/src/utils/chat/historyMerge.ts
M  webui/src/utils/chat/plans.ts
A  webui/src/utils/chat/providerFailure.ts
A  webui/src/utils/chat/taskAxis.ts
A  webui/src/utils/chat/turnOrder.ts
M  webui/src/utils/engine/ioHealth.ts
A  webui/src/utils/gatewayFailure.ts
M  webui/src/utils/icons.ts
M  webui/src/utils/messageTime.test.ts
M  webui/src/utils/messageTime.ts
M  webui/src/utils/overviewDiagnostics.test.ts
M  webui/src/utils/overviewDiagnostics.ts
A  webui/src/utils/updateStatePreservation.ts
M  webui/src/views/AgentsView.vue
M  webui/src/views/AppControlView.vue
M  webui/src/views/ArtifactsView.vue
M  webui/src/views/BrainView.vue
M  webui/src/views/BrowserCockpitView.vue
M  webui/src/views/CapabilitiesHubView.vue
M  webui/src/views/ChangelogView.vue
M  webui/src/views/ChannelsView.vue
MM webui/src/views/ChatView.vue
M  webui/src/views/ComputerUseView.vue
M  webui/src/views/ControlCenterView.vue
A  webui/src/views/ConversationFloatView.vue
M  webui/src/views/CronView.vue
M  webui/src/views/EngineHealthView.vue
M  webui/src/views/EvolveView.vue
M  webui/src/views/ExpertCenterView.test.ts
M  webui/src/views/ExpertCenterView.vue
M  webui/src/views/FleetView.test.ts
M  webui/src/views/FleetView.vue
M  webui/src/views/GamesView.vue
M  webui/src/views/GraphView.vue
M  webui/src/views/HarnessView.vue
M  webui/src/views/IslandGameView.vue
M  webui/src/views/IslandView.vue
M  webui/src/views/KnowledgePagesView.vue
M  webui/src/views/LocalModelsView.vue
M  webui/src/views/LogsView.test.ts
M  webui/src/views/LogsView.vue
M  webui/src/views/McpView.vue
A  webui/src/views/MiniappView.vue
M  webui/src/views/NotFoundView.vue
M  webui/src/views/OpsView.vue
M  webui/src/views/OverviewView.vue
M  webui/src/views/PetOverlayView.menu.test.ts
M  webui/src/views/PetOverlayView.vue
M  webui/src/views/PetView.vue
MM webui/src/views/PluginsView.vue
M  webui/src/views/PokerView.vue
A  webui/src/views/ReviewReportView.vue
M  webui/src/views/RulesView.vue
M  webui/src/views/SandboxView.vue
M  webui/src/views/SessionsView.vue
M  webui/src/views/SkillsChannelsHubView.vue
M  webui/src/views/SkillsView.vue
M  webui/src/views/SplashView.test.ts
M  webui/src/views/SplashView.vue
M  webui/src/views/SshCollabView.vue
M  webui/src/views/TacticsView.vue
M  webui/src/views/TaskOverlayView.vue
M  webui/src/views/TaskWorkspaceView.vue
M  webui/src/views/TeamBoardView.vue
M  webui/src/views/TerminalView.vue
M  webui/src/views/ToolsView.vue
M  webui/src/views/UsageView.vue
M  webui/src/views/WallpaperView.vue
M  webui/src/views/WorkspaceEditorView.vue
M  webui/src/vite-env.d.ts
M  webui/src/workbench/layout.test.ts
M  webui/src/workbench/layout.ts
```

## 4. 跑全量的前置条件与执行顺序

### 4.1 前置条件

- **单写者独占**：收到“两条线已交回”后再开始；先保存 `git status`、staged/unstaged diff、进程表和磁盘快照。执行期间其它线不得写 `core/src`、`webui`、锁文件或门禁脚本。
- **E 盘隔离 target**：统一 `CARGO_TARGET_DIR=E:\cargo-target\closeout-20261104`（或既有 E 盘任务子目录），禁止 C 盘 target；不清理 D/E 上正在使用的构建目录。`TEMP/TMP=D:\temp`，npm 缓存 `D:\caches\npm`，Cargo/pip/uv/Playwright 缓存保持 E 盘约定。
- **锁与端口**：确认无其它 cargo/rustc/clippy/verify 在跑；确认 `18877`（webui e2e 默认）和收口将用的隔离网关端口无占用。只停止自己启动且已确认 PID 的进程；不杀未知网关、不删除仍被使用目录的锁。E 盘独立 target 可避开旧 `target/debug/marguerite-core.exe` 文件锁，但不能避开 e2e 固定端口冲突。
- **环境**：移除 `NO_COLOR`（避免主题测试假红），设 `PYTHONUTF8=1`；隔离网关使用 `MARGUERITE_CONFIG_DIR=E:\agent-work\closeout-20261104\runtime-config`，不得写用户真实配置。确认 C 可用空间满足仓库 `>=30 GiB` 守卫，E/D 余量足够。
- **依赖与产物**：`webui/dist` 必须来自本次工作树；Tauri workspace 构建/clippy 依赖它。依赖已安装时不做额外 install；若 lockfile/node_modules 不自洽，先记录并按锁文件恢复，不能静默升级依赖。

### 4.2 权威执行顺序

1. **先重建前端**：仓根执行 `npm --prefix webui run build`。它先过 typecheck/架构守卫，再 Vite build 与 dist 校验；这是后续 workspace/Tauri 检查的前置。**不是先 `cargo check`**；单独 `cargo check` 不是本轮必需步骤，编译由 core test 与 verify 覆盖。
2. **core lib 一次**：`cargo test -p marguerite-core --lib`，继承同一个 E 盘 `CARGO_TARGET_DIR`，完整 stdout/stderr 与真实退出码落盘；从日志提取所有 `test <全名> ... FAILED` 到失败清单。
3. **统一闸门一次**：`bash scripts/verify.sh --clean --all`。`--clean` 在上述 E 盘 target 内清理 core，避免增量缓存遮蔽；不得改跑默认 target，不得与其它 verify 并发。
4. **汇总**：保存三条命令各自的 `.exit`、完整 `.log`；另写 `core-failures.txt`（失败测试全名）、`verify-failures.txt`（`[FAIL]` 与 `[SKIP]`）和 `summary.md`。**权威失败数只从本次 verify 各检查实际汇总与 core 原始结果行读取，不能把 ignored/SKIP 算失败，也不能用本文件的旧基线代替。**

参考耗时只是排程估算：预留 **45–90 分钟**，不是本轮实测。已有点数据只有 core lib 最近 **87.93s**，pyengine 三层历史约 **13s + 180s + 294s**；clean Rust 重建、clippy、webui、GUI、workbench 与 e2e 会主导总耗时。

### 4.3 现场保存与红灯处理

统一目录：`E:\agent-work\closeout-20261104\`。建议文件：

```text
00-git-status.txt
00-git-diff-staged.patch
00-git-diff-unstaged.patch
00-processes.txt
00-disk.txt
01-webui-build.log / 01-webui-build.exit
02-core-lib.log / 02-core-lib.exit / 02-core-failures.txt
03-verify-clean-all.log / 03-verify-clean-all.exit / 03-verify-failures.txt
summary.md
```

所有命令用**重定向后读取 `$?` / `$LASTEXITCODE`**，不得用 `cmd | tail` 的尾部退出码冒充命令状态。任一步红：保留当步完整日志、退出码、失败全名、当时 git diff 与进程/端口快照，再报告；不 clean 重跑、不改断言、不删日志、不清理现场来追求假绿。若需继续下一档，必须保留前一步红灯并明确记录“继续诊断”而非“上一步通过”。

## 5. 基线数字快照（只转载，不重跑）

| 项目 | 当前已知数字 | 来源（哪条线、哪次） | 边界 |
|---|---|---|---|
| core lib | **5400 passed / 6 failed / 33 ignored**，exit 101，87.93s | **禁网闸门线**：`docs/audit/2026-11-04-egress-phase1.md` §6.1，2026-11-04 验收后一次 `cargo test -p marguerite-core --lib` | 六条失败全名已在该文档 §6.1；不是当前合并树的新结果 |
| clippy | **18 条 `-D warnings` 报错**，exit 101 | **禁网闸门线**：同文档 §6，`cargo clippy -p marguerite-core --lib -- -D warnings` | 报错位置在其他并发模块；不能声称全绿，也不能把这 18 条归到禁网文件 |
| webui 最新可见全量 | **5563 passed / 6 failed / 1 skipped（5570 tests）；574 passed files / 6 failed / 1 skipped（581 files）**，exit 1 | **回执卡线**：`docs/audit/2026-11-03-receipt-card-zero.md` §8（文档正文注明修复日期 2026-11-04），一次 `npx vitest run` | 该次含并发缺失 `useDynamicWindow` 等失败；此后虚拟滚动线已新增文件，不能沿用为当前失败清单 |
| webui 文档登记基线 | **5505 passed / 55 failed（575 files）**，2026-11-03 | **权威构建文档**：`docs/agents/02-build-and-test.md` §2 | 与上面的更新回执线数字并存，说明文档尚未追平；收口后以新鲜全量统一更新，不能挑较好看的一组 |
| core 文档旧基线 | **4720 passed / 0 failed / 25 ignored**，2026-11-01 | `docs/agents/02-build-and-test.md` §2 | 明确是旧值，不得覆盖 2026-11-04 的 5400/6/33 快照 |

本轮没有为“核对基线”重跑任何测试；上表均保留来源和口径。

---

## 附录 A：全部已修改文件与工作线判断

共 605 个。`既有暂存原子包` 是归属判断，不表示已验证可提交。

| 状态 | 完整仓内路径 | 工作线 / 主题判断 |
|---|---|---|
| `MM` | `.github/workflows/ci.yml` | 文档与门禁 |
| `MM` | `AGENTS.md` | 文档与门禁 |
| `M ` | `CHANGELOG.md` | 既有暂存原子包 / 仓库工程 |
| `M ` | `Cargo.lock` | 既有暂存原子包 / 仓库工程 |
| `M ` | `README.md` | 既有暂存原子包 / 仓库工程 |
| `M ` | `README.zh-Hans.md` | 既有暂存原子包 / 仓库工程 |
| `M ` | `THIRD_PARTY_NOTICES.md` | 既有暂存原子包 / 仓库工程 |
| `M ` | `core/Cargo.toml` | 既有暂存原子包 / 仓库工程 |
| `M ` | `core/src/agent/capability_cards.rs` | 既有暂存原子包 / agent 核心 |
| `MM` | `core/src/agent/mod.rs` | 网络恢复与续跑 |
| `M ` | `core/src/agent/multi_strategy.rs` | 既有暂存原子包 / agent 核心 |
| `MM` | `core/src/agent/runtime.rs` | 网络恢复与续跑 |
| `M ` | `core/src/agent/store.rs` | 既有暂存原子包 / agent 核心 |
| `MM` | `core/src/agent/stream_loop.rs` | 网络恢复与续跑 |
| `MM` | `core/src/agent/subagent.rs` | core 基线修复 |
| `M ` | `core/src/agent/task_checkpoint.rs` | 既有暂存原子包 / agent 核心 |
| `M ` | `core/src/agent/tool_catalog.rs` | 既有暂存原子包 / agent 核心 |
| `MM` | `core/src/agent/tool_cycle.rs` | core 基线修复 |
| `M ` | `core/src/agent/tool_schema.rs` | 既有暂存原子包 / agent 核心 |
| `M ` | `core/src/agent/turn_budget.rs` | 既有暂存原子包 / agent 核心 |
| `M ` | `core/src/agent/worktree.rs` | 既有暂存原子包 / agent 核心 |
| `M ` | `core/src/assistant/mod.rs` | 既有暂存原子包 / core 引擎 |
| `M ` | `core/src/automation/ledger.rs` | 既有暂存原子包 / core 引擎 |
| `M ` | `core/src/automation/mod.rs` | 既有暂存原子包 / core 引擎 |
| `MM` | `core/src/chain/cli.rs` | core 基线修复 |
| `MM` | `core/src/chain/executor.rs` | core 基线修复 |
| `M ` | `core/src/cli/argv.rs` | 既有暂存原子包 / core 引擎 |
| `M ` | `core/src/cli/dslash.rs` | 既有暂存原子包 / core 引擎 |
| `M ` | `core/src/cli/program.rs` | 既有暂存原子包 / core 引擎 |
| `M ` | `core/src/cli/repl.rs` | 既有暂存原子包 / core 引擎 |
| `M ` | `core/src/codeintel/gateway.rs` | 既有暂存原子包 / core 引擎 |
| `M ` | `core/src/codeintel/index.rs` | 既有暂存原子包 / core 引擎 |
| `M ` | `core/src/codeintel/mod.rs` | 既有暂存原子包 / core 引擎 |
| `M ` | `core/src/context/compact_state.rs` | 既有暂存原子包 / 上下文与压缩 |
| `M ` | `core/src/context/middle_truncate.rs` | 既有暂存原子包 / 上下文与压缩 |
| `M ` | `core/src/context/mod.rs` | 既有暂存原子包 / 上下文与压缩 |
| `M ` | `core/src/context/optimize.rs` | 既有暂存原子包 / 上下文与压缩 |
| `M ` | `core/src/context/pressure.rs` | 既有暂存原子包 / 上下文与压缩 |
| `M ` | `core/src/context/project_docs.rs` | 既有暂存原子包 / 上下文与压缩 |
| `M ` | `core/src/context/session.rs` | 既有暂存原子包 / 上下文与压缩 |
| `M ` | `core/src/context/spool.rs` | 既有暂存原子包 / 上下文与压缩 |
| `M ` | `core/src/desktop_automation/mod.rs` | 既有暂存原子包 / core 引擎 |
| `M ` | `core/src/desktop_automation/recorder.rs` | 既有暂存原子包 / core 引擎 |
| `M ` | `core/src/desktop_automation/uia_driver.rs` | 既有暂存原子包 / core 引擎 |
| `M ` | `core/src/doctor/appliance.rs` | 既有暂存原子包 / core 引擎 |
| `M ` | `core/src/doctor/auth_probe.rs` | 既有暂存原子包 / core 引擎 |
| `M ` | `core/src/doctor/backend.rs` | 既有暂存原子包 / core 引擎 |
| `M ` | `core/src/doctor/connectivity.rs` | 既有暂存原子包 / core 引擎 |
| `M ` | `core/src/doctor/disk.rs` | 既有暂存原子包 / core 引擎 |
| `MM` | `core/src/doctor/mod.rs` | core 基线修复 |
| `M ` | `core/src/doctor/router_weights.rs` | 既有暂存原子包 / core 引擎 |
| `MM` | `core/src/doctor/tests.rs` | core 基线修复 |
| `MM` | `core/src/domain/capabilities.rs` | 能力包撤线与 Formation |
| `M ` | `core/src/events/envelope.rs` | 既有暂存原子包 / core 引擎 |
| `M ` | `core/src/events/product.rs` | 既有暂存原子包 / core 引擎 |
| `M ` | `core/src/gateway/a2a.rs` | 既有暂存原子包 / gateway RPC |
| `M ` | `core/src/gateway/approvals.rs` | 既有暂存原子包 / gateway RPC |
| `M ` | `core/src/gateway/artifacts.rs` | 既有暂存原子包 / gateway RPC |
| `M ` | `core/src/gateway/assistant.rs` | 既有暂存原子包 / gateway RPC |
| `M ` | `core/src/gateway/auth.rs` | 既有暂存原子包 / gateway RPC |
| `M ` | `core/src/gateway/cache.rs` | 既有暂存原子包 / gateway RPC |
| `M ` | `core/src/gateway/capability_scan.rs` | 既有暂存原子包 / gateway RPC |
| `MM` | `core/src/gateway/chat.rs` | 网络恢复与续跑 |
| `MM` | `core/src/gateway/checkpoint_rpc.rs` | 网络恢复与续跑 |
| `M ` | `core/src/gateway/clarify.rs` | 既有暂存原子包 / gateway RPC |
| `M ` | `core/src/gateway/collab.rs` | 既有暂存原子包 / gateway RPC |
| `M ` | `core/src/gateway/config.rs` | 既有暂存原子包 / gateway RPC |
| `M ` | `core/src/gateway/content_moderation.rs` | 既有暂存原子包 / gateway RPC |
| `M ` | `core/src/gateway/context_refs.rs` | 既有暂存原子包 / gateway RPC |
| `M ` | `core/src/gateway/desktop.rs` | 既有暂存原子包 / gateway RPC |
| `M ` | `core/src/gateway/devices.rs` | 既有暂存原子包 / gateway RPC |
| `M ` | `core/src/gateway/escalation_rpc.rs` | 既有暂存原子包 / gateway RPC |
| `M ` | `core/src/gateway/events.rs` | 既有暂存原子包 / gateway RPC |
| `M ` | `core/src/gateway/goal.rs` | 既有暂存原子包 / gateway RPC |
| `M ` | `core/src/gateway/harness_rpc.rs` | 既有暂存原子包 / gateway RPC |
| `M ` | `core/src/gateway/line.rs` | 既有暂存原子包 / gateway RPC |
| `M ` | `core/src/gateway/llm_profile.rs` | 既有暂存原子包 / gateway RPC |
| `M ` | `core/src/gateway/local_models.rs` | 既有暂存原子包 / gateway RPC |
| `M ` | `core/src/gateway/loopback_tests.rs` | 既有暂存原子包 / gateway RPC |
| `M ` | `core/src/gateway/market.rs` | 既有暂存原子包 / gateway RPC |
| `M ` | `core/src/gateway/market_remote.rs` | 既有暂存原子包 / gateway RPC |
| `M ` | `core/src/gateway/mcp.rs` | 既有暂存原子包 / gateway RPC |
| `M ` | `core/src/gateway/mcp_router.rs` | 既有暂存原子包 / gateway RPC |
| `M ` | `core/src/gateway/memory.rs` | 既有暂存原子包 / gateway RPC |
| `MM` | `core/src/gateway/methods.rs` | 能力包撤线与 Formation |
| `MM` | `core/src/gateway/mod.rs` | 交叉：会话读取与虚拟滚动 / 能力包撤线与 Formation |
| `M ` | `core/src/gateway/mode.rs` | 既有暂存原子包 / gateway RPC |
| `M ` | `core/src/gateway/mode_route.rs` | 既有暂存原子包 / gateway RPC |
| `M ` | `core/src/gateway/models.rs` | 既有暂存原子包 / gateway RPC |
| `MM` | `core/src/gateway/onboarding.rs` | 禁网闸门与文案 |
| `M ` | `core/src/gateway/open_path.rs` | 既有暂存原子包 / gateway RPC |
| `M ` | `core/src/gateway/ops_dispatch.rs` | 既有暂存原子包 / gateway RPC |
| `M ` | `core/src/gateway/orchestrate.rs` | 既有暂存原子包 / gateway RPC |
| `M ` | `core/src/gateway/pet.rs` | 既有暂存原子包 / gateway RPC |
| `M ` | `core/src/gateway/plugins_runtime.rs` | 既有暂存原子包 / gateway RPC |
| `MM` | `core/src/gateway/protocol.rs` | 能力包撤线与 Formation |
| `M ` | `core/src/gateway/queue_rpc.rs` | 既有暂存原子包 / gateway RPC |
| `M ` | `core/src/gateway/sandbox.rs` | 既有暂存原子包 / gateway RPC |
| `M ` | `core/src/gateway/security_seam.rs` | 既有暂存原子包 / gateway RPC |
| `M ` | `core/src/gateway/security_seam_tests.rs` | 既有暂存原子包 / gateway RPC |
| `M ` | `core/src/gateway/selfevolve.rs` | 既有暂存原子包 / gateway RPC |
| `M ` | `core/src/gateway/server.rs` | 既有暂存原子包 / gateway RPC |
| `MM` | `core/src/gateway/sessions.rs` | 会话读取与虚拟滚动 |
| `M ` | `core/src/gateway/sessions_insights.rs` | 既有暂存原子包 / gateway RPC |
| `M ` | `core/src/gateway/sessions_portability.rs` | 既有暂存原子包 / gateway RPC |
| `M ` | `core/src/gateway/sidecar_proxy.rs` | 既有暂存原子包 / gateway RPC |
| `M ` | `core/src/gateway/skills.rs` | 既有暂存原子包 / gateway RPC |
| `MM` | `core/src/gateway/system.rs` | core 基线修复 |
| `M ` | `core/src/gateway/task_receipt.rs` | 既有暂存原子包 / gateway RPC |
| `M ` | `core/src/gateway/team.rs` | 既有暂存原子包 / gateway RPC |
| `M ` | `core/src/gateway/trust_rpc.rs` | 既有暂存原子包 / gateway RPC |
| `M ` | `core/src/gateway/workspace.rs` | 既有暂存原子包 / gateway RPC |
| `M ` | `core/src/governance/mod.rs` | 既有暂存原子包 / 治理 |
| `M ` | `core/src/guard/approval_registry.rs` | 既有暂存原子包 / core 引擎 |
| `M ` | `core/src/guard/gateway.rs` | 既有暂存原子包 / core 引擎 |
| `M ` | `core/src/guard/mod.rs` | 既有暂存原子包 / core 引擎 |
| `M ` | `core/src/guard/tool_intent.rs` | 既有暂存原子包 / core 引擎 |
| `M ` | `core/src/harness/dsh_bridge.rs` | 既有暂存原子包 / core 引擎 |
| `M ` | `core/src/harness/ledger.rs` | 既有暂存原子包 / core 引擎 |
| `M ` | `core/src/harness/meta.rs` | 既有暂存原子包 / core 引擎 |
| `M ` | `core/src/harness/mod.rs` | 既有暂存原子包 / core 引擎 |
| `MM` | `core/src/harness/subagent.rs` | core 基线修复 |
| `M ` | `core/src/kb/hybrid.rs` | 既有暂存原子包 / core 引擎 |
| `M ` | `core/src/kb/mod.rs` | 既有暂存原子包 / core 引擎 |
| `MM` | `core/src/lib.rs` | Harness Evo |
| `M ` | `core/src/mcp/client.rs` | 既有暂存原子包 / core 引擎 |
| `MM` | `core/src/mcp/registry.rs` | core 基线修复 |
| `M ` | `core/src/memory/behavior.rs` | 既有暂存原子包 / 记忆与检索 |
| `M ` | `core/src/memory/compact.rs` | 既有暂存原子包 / 记忆与检索 |
| `M ` | `core/src/memory/cross_project.rs` | 既有暂存原子包 / 记忆与检索 |
| `M ` | `core/src/memory/experience.rs` | 既有暂存原子包 / 记忆与检索 |
| `M ` | `core/src/memory/flyhash.rs` | 既有暂存原子包 / 记忆与检索 |
| `M ` | `core/src/memory/gateway.rs` | 既有暂存原子包 / 记忆与检索 |
| `MM` | `core/src/memory/inject.rs` | core 基线修复 |
| `M ` | `core/src/memory/layers.rs` | 既有暂存原子包 / 记忆与检索 |
| `M ` | `core/src/memory/lexical.rs` | 既有暂存原子包 / 记忆与检索 |
| `MM` | `core/src/memory/long_term.rs` | core 基线修复 |
| `M ` | `core/src/memory/mod.rs` | 既有暂存原子包 / 记忆与检索 |
| `MM` | `core/src/memory/recall_probe.rs` | core 基线修复 |
| `MM` | `core/src/memory/scoring.rs` | core 基线修复 |
| `MM` | `core/src/memory/short_term.rs` | core 基线修复 |
| `M ` | `core/src/memory/synapse.rs` | 既有暂存原子包 / 记忆与检索 |
| `MM` | `core/src/memory/tiered.rs` | core 基线修复 |
| `M ` | `core/src/memory/writeback.rs` | 既有暂存原子包 / 记忆与检索 |
| `M ` | `core/src/mode/mod.rs` | 既有暂存原子包 / core 引擎 |
| `M ` | `core/src/model/ensemble.rs` | 既有暂存原子包 / 模型与 Provider |
| `MM` | `core/src/model/error_taxonomy.rs` | 禁网闸门与文案 |
| `MM` | `core/src/model/llm.rs` | 禁网闸门与文案 |
| `M ` | `core/src/model/mod.rs` | 既有暂存原子包 / 模型与 Provider |
| `M ` | `core/src/model/prompt_layout.rs` | 既有暂存原子包 / 模型与 Provider |
| `M ` | `core/src/model/registry.rs` | 既有暂存原子包 / 模型与 Provider |
| `M ` | `core/src/model/router.rs` | 既有暂存原子包 / 模型与 Provider |
| `M ` | `core/src/model/selector.rs` | 既有暂存原子包 / 模型与 Provider |
| `M ` | `core/src/observability/io_report.rs` | 既有暂存原子包 / core 引擎 |
| `M ` | `core/src/orchestration/mod.rs` | 既有暂存原子包 / core 引擎 |
| `M ` | `core/src/persistence/config.rs` | 既有暂存原子包 / core 引擎 |
| `MM` | `core/src/persistence/session.rs` | 网络恢复与续跑 |
| `M ` | `core/src/plan/mod.rs` | 既有暂存原子包 / core 引擎 |
| `M ` | `core/src/plan/runner.rs` | 既有暂存原子包 / core 引擎 |
| `M ` | `core/src/plugins/adaptation.rs` | 既有暂存原子包 / core 引擎 |
| `M ` | `core/src/plugins/slot.rs` | 既有暂存原子包 / core 引擎 |
| `M ` | `core/src/pyengine/event_bridge.rs` | 既有暂存原子包 / core 引擎 |
| `M ` | `core/src/pyengine/sidecar.rs` | 既有暂存原子包 / core 引擎 |
| `M ` | `core/src/sandbox/mod.rs` | 既有暂存原子包 / 沙箱 |
| `M ` | `core/src/sandbox/policy.rs` | 既有暂存原子包 / 沙箱 |
| `MM` | `core/src/sandbox/policy_store.rs` | 禁网闸门与文案 |
| `M ` | `core/src/schedule/mod.rs` | 既有暂存原子包 / core 引擎 |
| `M ` | `core/src/security/exec.rs` | 既有暂存原子包 / core 引擎 |
| `M ` | `core/src/security/mod.rs` | 既有暂存原子包 / core 引擎 |
| `M ` | `core/src/security/ssrf_guard.rs` | 既有暂存原子包 / core 引擎 |
| `M ` | `core/src/session/fork.rs` | 既有暂存原子包 / core 引擎 |
| `M ` | `core/src/session/mod.rs` | 既有暂存原子包 / core 引擎 |
| `M ` | `core/src/skills/loader.rs` | 既有暂存原子包 / core 引擎 |
| `M ` | `core/src/skills/mod.rs` | 既有暂存原子包 / core 引擎 |
| ` M` | `core/src/tests/joint_call.rs` | core 基线修复 |
| ` M` | `core/src/tests/mock_http.rs` | 禁网闸门与文案 |
| ` M` | `core/src/tools/audio.rs` | 禁网闸门与文案 |
| `M ` | `core/src/tools/builtin.rs` | 既有暂存原子包 / 工具执行 |
| `MM` | `core/src/tools/builtin/web.rs` | 禁网闸门与文案 |
| ` M` | `core/src/tools/builtin/web_search.rs` | 禁网闸门与文案 |
| `M ` | `core/src/tools/computer_use.rs` | 既有暂存原子包 / 工具执行 |
| `M ` | `core/src/tools/fs_path.rs` | 既有暂存原子包 / 工具执行 |
| ` M` | `core/src/tools/image_gen.rs` | 禁网闸门与文案 |
| `MM` | `core/src/tools/media.rs` | 禁网闸门与文案 |
| `M ` | `core/src/tools/mod.rs` | 既有暂存原子包 / 工具执行 |
| `M ` | `core/src/tools/skill_tools.rs` | 既有暂存原子包 / 工具执行 |
| `M ` | `core/src/tools/terminal.rs` | 既有暂存原子包 / 工具执行 |
| ` M` | `core/src/tools/video_gen.rs` | 禁网闸门与文案 |
| `M ` | `core/src/tui/workbench/mod.rs` | 既有暂存原子包 / core 引擎 |
| `M ` | `core/src/tui/workbench/state.rs` | 既有暂存原子包 / core 引擎 |
| `M ` | `core/src/usage/attribution_tests.rs` | 既有暂存原子包 / core 引擎 |
| `M ` | `core/src/usage/mod.rs` | 既有暂存原子包 / core 引擎 |
| `M ` | `core/src/usage/query_service.rs` | 既有暂存原子包 / core 引擎 |
| `M ` | `core/src/workbench/pet.rs` | 既有暂存原子包 / core 引擎 |
| `M ` | `deliverables/gstack/smoke-gateway-2026-08-17.md` | 既有暂存原子包 / 仓库工程 |
| `M ` | `docs/README.md` | 既有暂存原子包 / 文档 |
| `MM` | `docs/agents/02-build-and-test.md` | 文档与门禁 |
| `M ` | `docs/agents/03-invariants.md` | 既有暂存原子包 / 智能体指南 |
| `M ` | `docs/agents/04-gotchas.md` | 既有暂存原子包 / 智能体指南 |
| `M ` | `docs/agents/06-doc-cli-drift.md` | 既有暂存原子包 / 智能体指南 |
| `M ` | `docs/agents/07-third-party.md` | 既有暂存原子包 / 智能体指南 |
| `MM` | `docs/architecture.md` | 文档与门禁 |
| `M ` | `docs/archive/PRD_Marguerite_MVP.md` | 既有暂存原子包 / 文档 |
| `M ` | `docs/archive/UNIFIED-WORKBENCH-v2.md` | 既有暂存原子包 / 文档 |
| `M ` | `docs/archive/architecture.md` | 既有暂存原子包 / 文档 |
| `M ` | `docs/archive/bloom-mode-engineering-standard-v2.0.md` | 既有暂存原子包 / 文档 |
| `M ` | `docs/archive/cli-integration-plan.md` | 既有暂存原子包 / 文档 |
| `M ` | `docs/archive/dsd-research-report.md` | 既有暂存原子包 / 文档 |
| `M ` | `docs/archive/dsh-fusion-v2-2026-08-21.md` | 既有暂存原子包 / 文档 |
| `M ` | `docs/archive/dsh-fusion-v3-2026-08-21.md` | 既有暂存原子包 / 文档 |
| `M ` | `docs/archive/ops-dev-workbench-design-v1.md` | 既有暂存原子包 / 文档 |
| `M ` | `docs/archive/qa_prompt_marguerite.md` | 既有暂存原子包 / 文档 |
| `M ` | `docs/archive/qa_prompt_marguerite_v2.md` | 既有暂存原子包 / 文档 |
| `M ` | `docs/cli-reference.md` | 既有暂存原子包 / 文档 |
| `M ` | `docs/decisions/B1-task-execution-quality-design.md` | 既有暂存原子包 / 文档 |
| `M ` | `docs/development.md` | 既有暂存原子包 / 文档 |
| `M ` | `docs/goal.md` | 既有暂存原子包 / 文档 |
| `M ` | `docs/heavy-runtime-guide.md` | 既有暂存原子包 / 文档 |
| `M ` | `docs/internal/PHASE_D_PROGRESS.md` | 既有暂存原子包 / 文档 |
| `M ` | `docs/internal/Security_Audit_L3_Sandbox_2026-08-11.md` | 既有暂存原子包 / 文档 |
| `M ` | `docs/mcp.md` | 既有暂存原子包 / 文档 |
| `M ` | `docs/overview.md` | 既有暂存原子包 / 文档 |
| `M ` | `docs/planning/cli-tui-optimization-plan.md` | 既有暂存原子包 / 文档 |
| `M ` | `docs/research/ecosystem-025-to-027-delta.md` | 既有暂存原子包 / 文档 |
| `M ` | `docs/后端开发规范_v1.1.md` | 既有暂存原子包 / 文档 |
| `M ` | `gui/package-lock.json` | 既有暂存原子包 / Tauri 桌面壳 |
| `M ` | `gui/package.json` | 既有暂存原子包 / Tauri 桌面壳 |
| `M ` | `gui/src-tauri/Cargo.toml` | 既有暂存原子包 / Tauri 桌面壳 |
| `M ` | `gui/src-tauri/build.rs` | 既有暂存原子包 / Tauri 桌面壳 |
| `M ` | `gui/src-tauri/capabilities/default.json` | 既有暂存原子包 / Tauri 桌面壳 |
| `M ` | `gui/src-tauri/capabilities/pet-overlay.json` | 既有暂存原子包 / Tauri 桌面壳 |
| `M ` | `gui/src-tauri/gen/schemas/acl-manifests.json` | 既有暂存原子包 / Tauri 桌面壳 |
| `M ` | `gui/src-tauri/gen/schemas/capabilities.json` | 既有暂存原子包 / Tauri 桌面壳 |
| `M ` | `gui/src-tauri/gen/schemas/desktop-schema.json` | 既有暂存原子包 / Tauri 桌面壳 |
| `M ` | `gui/src-tauri/gen/schemas/windows-schema.json` | 既有暂存原子包 / Tauri 桌面壳 |
| `M ` | `gui/src-tauri/src/lib.rs` | 既有暂存原子包 / Tauri 桌面壳 |
| `M ` | `gui/src-tauri/tauri.conf.json` | 既有暂存原子包 / Tauri 桌面壳 |
| `M ` | `installer/Marguerite.Downloader/DownloaderWindow.xaml` | 既有暂存原子包 / 安装器 |
| `M ` | `installer/Marguerite.Downloader/Marguerite.Downloader.csproj` | 既有暂存原子包 / 安装器 |
| `M ` | `installer/Marguerite.Setup/Localization.cs` | 既有暂存原子包 / 安装器 |
| `M ` | `installer/Marguerite.Setup/MainWindow.xaml` | 既有暂存原子包 / 安装器 |
| `M ` | `installer/Marguerite.Setup/Marguerite.Setup.csproj` | 既有暂存原子包 / 安装器 |
| `M ` | `installer/Marguerite.Setup/Services/InstallerRunner.cs` | 既有暂存原子包 / 安装器 |
| `MM` | `installer/build.ps1` | 打包发布 |
| `M ` | `pyengine/THIRD_PARTY_NOTICES.md` | 既有暂存原子包 / Python 侧车 |
| `M ` | `pyengine/src/opensquilla/channels/contract.py` | 既有暂存原子包 / Python 侧车 |
| `M ` | `pyengine/src/opensquilla/channels/dingtalk.py` | 既有暂存原子包 / Python 侧车 |
| `M ` | `pyengine/src/opensquilla/channels/discord.py` | 既有暂存原子包 / Python 侧车 |
| `M ` | `pyengine/src/opensquilla/channels/feishu.py` | 既有暂存原子包 / Python 侧车 |
| `M ` | `pyengine/src/opensquilla/channels/matrix.py` | 既有暂存原子包 / Python 侧车 |
| `M ` | `pyengine/src/opensquilla/channels/qq.py` | 既有暂存原子包 / Python 侧车 |
| `M ` | `pyengine/src/opensquilla/channels/registry.py` | 既有暂存原子包 / Python 侧车 |
| `M ` | `pyengine/src/opensquilla/channels/slack.py` | 既有暂存原子包 / Python 侧车 |
| `M ` | `pyengine/src/opensquilla/channels/telegram.py` | 既有暂存原子包 / Python 侧车 |
| `M ` | `pyengine/src/opensquilla/channels/wecom.py` | 既有暂存原子包 / Python 侧车 |
| `M ` | `pyengine/src/opensquilla/engine/artifact_delivery.py` | 既有暂存原子包 / Python 侧车 |
| `M ` | `pyengine/src/opensquilla/engine/steps/inject_platform_hint.py` | 既有暂存原子包 / Python 侧车 |
| `M ` | `pyengine/src/opensquilla/gateway/boot.py` | 既有暂存原子包 / Python 侧车 |
| `M ` | `pyengine/tests/test_engine/test_agent_llm_budget.py` | 既有暂存原子包 / Python 侧车 |
| `M ` | `pyengine/tests/test_engine/test_agent_max_iterations.py` | 既有暂存原子包 / Python 侧车 |
| `M ` | `pyengine/tests/test_engine/test_prompt_design_stage1.py` | 既有暂存原子包 / Python 侧车 |
| `M ` | `pyengine/tests/test_gateway/test_asyncio_connection_noise_filter.py` | 既有暂存原子包 / Python 侧车 |
| `M ` | `scripts/README.md` | 既有暂存原子包 / 门禁与工具脚本 |
| `M ` | `scripts/check-capability-claims.py` | 既有暂存原子包 / 门禁与工具脚本 |
| `M ` | `scripts/check-doc-cli-drift.py` | 既有暂存原子包 / 门禁与工具脚本 |
| `M ` | `scripts/check-readme-claims.py` | 既有暂存原子包 / 门禁与工具脚本 |
| `M ` | `scripts/check_gui_shell_config.py` | 既有暂存原子包 / 门禁与工具脚本 |
| `M ` | `scripts/gen-market-index.mjs` | 既有暂存原子包 / 门禁与工具脚本 |
| `MM` | `scripts/package_app.cmd` | 打包发布 |
| `MM` | `scripts/package_full.cmd` | 打包发布 |
| `MM` | `scripts/verify.sh` | 文档与门禁 |
| `M ` | `tui/Cargo.toml` | 既有暂存原子包 / 仓库工程 |
| ` M` | `website/index.html` | 官网 |
| ` M` | `website/main.js` | 官网 |
| ` M` | `website/styles.css` | 官网 |
| `M ` | `webui/e2e/bootSeen.ts` | 既有暂存原子包 / Web 控制台工程 |
| `M ` | `webui/package-lock.json` | 既有暂存原子包 / Web 控制台工程 |
| `M ` | `webui/package.json` | 既有暂存原子包 / Web 控制台工程 |
| `M ` | `webui/playwright.config.ts` | 既有暂存原子包 / Web 控制台工程 |
| `M ` | `webui/public/splash.html` | 既有暂存原子包 / Web 控制台工程 |
| `M ` | `webui/scripts/check-architecture.mjs` | 既有暂存原子包 / Web 控制台工程 |
| `M ` | `webui/scripts/check-rpc-contract.mjs` | 既有暂存原子包 / Web 控制台工程 |
| `M ` | `webui/scripts/i18n-cjk-baseline.json` | 既有暂存原子包 / Web 控制台工程 |
| `M ` | `webui/src/App.sidebar-contract.test.ts` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/App.sidebar-icon-rail.test.ts` | 既有暂存原子包 / Web 控制台 |
| `MM` | `webui/src/App.vue` | 交叉：能力包撤线与 Formation / 会话读取与虚拟滚动 |
| `M ` | `webui/src/app/useNavigation.ts` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/assets/base.css` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/assets/boot.css` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/assets/foundation.css` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/AmbienceLayer.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/AppContextMenu.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/AppStatusBar.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/BgmControl.vue` | 既有暂存原子包 / Web 控制台 |
| `MM` | `webui/src/components/CommandPalette.test.ts` | 会话读取与虚拟滚动 |
| `MM` | `webui/src/components/CommandPalette.vue` | 会话读取与虚拟滚动 |
| `M ` | `webui/src/components/ConfirmModal.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/ControlSwitch.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/DataTable.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/DesktopUpdateIndicator.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/DiagnosticsBundleDialog.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/FileQuickOpen.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/GlassBackdrop.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/HistoryLoadSentinel.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/LoadingSpinner.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/ModeBadge.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/ModeHintBar.test.ts` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/ModeHintBar.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/OnboardingOverlay.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/PendingRestartBanner.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/ProjectWorkspaceCreateDialog.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/ProjectWorkspaceEditDialog.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/ProjectWorkspacePickerDialog.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/RouteHubShell.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/SetupNeedList.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/SidebarConversations.rowTime.test.ts` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/SidebarConversations.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/SidebarResizer.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/SupportDiagnosticsMenu.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/ToastHost.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/UpdateBanner.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/UpdateDialog.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/boot/BootOrchestra.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/boot/bootSequence.ts` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/channels/ChannelComposeSurface.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/channels/ChannelConfigEditor.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/channels/ChannelMembersPanel.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/channels/ChannelTypeGallery.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/chat/ActivityDisclosure.vue` | 既有暂存原子包 / 聊天面 |
| `M ` | `webui/src/components/chat/ActivityNarration.vue` | 既有暂存原子包 / 聊天面 |
| `M ` | `webui/src/components/chat/ActivityToolDetails.vue` | 既有暂存原子包 / 聊天面 |
| `M ` | `webui/src/components/chat/AgentPersonaBadge.vue` | 既有暂存原子包 / 聊天面 |
| `M ` | `webui/src/components/chat/ApprovalCard.vue` | 既有暂存原子包 / 聊天面 |
| `M ` | `webui/src/components/chat/ArtifactChip.vue` | 既有暂存原子包 / 聊天面 |
| `M ` | `webui/src/components/chat/ArtifactInlineEditor.vue` | 既有暂存原子包 / 聊天面 |
| `M ` | `webui/src/components/chat/AssistantActivityTimeline.vue` | 既有暂存原子包 / 聊天面 |
| ` M` | `webui/src/components/chat/AssistantMessage.tool-state-scope.test.ts` | 回执卡 |
| `MM` | `webui/src/components/chat/AssistantMessage.vue` | 回执卡 |
| `M ` | `webui/src/components/chat/AudioArtifactCard.vue` | 既有暂存原子包 / 聊天面 |
| `M ` | `webui/src/components/chat/ChatArtifactList.vue` | 既有暂存原子包 / 聊天面 |
| `M ` | `webui/src/components/chat/ChatComposer.imageGuard.test.ts` | 既有暂存原子包 / 聊天面 |
| `M ` | `webui/src/components/chat/ChatComposer.popovers.test.ts` | 既有暂存原子包 / 聊天面 |
| `M ` | `webui/src/components/chat/ChatComposer.voice.test.ts` | 既有暂存原子包 / 聊天面 |
| `M ` | `webui/src/components/chat/ChatComposer.vue` | 既有暂存原子包 / 聊天面 |
| `M ` | `webui/src/components/chat/ChatComposerAddMenu.vue` | 既有暂存原子包 / 聊天面 |
| `M ` | `webui/src/components/chat/ChatComposerContextBar.vue` | 既有暂存原子包 / 聊天面 |
| `M ` | `webui/src/components/chat/ChatComposerModelRouting.vue` | 既有暂存原子包 / 聊天面 |
| `M ` | `webui/src/components/chat/ChatComposerPlanMode.vue` | 既有暂存原子包 / 聊天面 |
| `M ` | `webui/src/components/chat/ChatComposerRunMode.vue` | 既有暂存原子包 / 聊天面 |
| `M ` | `webui/src/components/chat/ChatContextMeter.test.ts` | 既有暂存原子包 / 聊天面 |
| `M ` | `webui/src/components/chat/ChatContextMeter.vue` | 既有暂存原子包 / 聊天面 |
| `M ` | `webui/src/components/chat/ChatEffortSlider.vue` | 既有暂存原子包 / 聊天面 |
| `M ` | `webui/src/components/chat/ChatHeaderActions.vue` | 既有暂存原子包 / 聊天面 |
| `M ` | `webui/src/components/chat/ChatMessageList.layout.test.ts` | 既有暂存原子包 / 聊天面 |
| `MM` | `webui/src/components/chat/ChatMessageList.vue` | 会话读取与虚拟滚动 |
| `M ` | `webui/src/components/chat/ChatModelIndicator.vue` | 既有暂存原子包 / 聊天面 |
| `M ` | `webui/src/components/chat/ChatSessionRecoveryStatus.vue` | 既有暂存原子包 / 聊天面 |
| `M ` | `webui/src/components/chat/ChatStallNotice.vue` | 既有暂存原子包 / 聊天面 |
| `M ` | `webui/src/components/chat/ClarifyCard.vue` | 既有暂存原子包 / 聊天面 |
| `M ` | `webui/src/components/chat/CompactionEvent.vue` | 既有暂存原子包 / 聊天面 |
| `M ` | `webui/src/components/chat/ComputerUseActivityCard.vue` | 既有暂存原子包 / 聊天面 |
| `M ` | `webui/src/components/chat/ContentSheet.vue` | 既有暂存原子包 / 聊天面 |
| `M ` | `webui/src/components/chat/ConversationMinimap.vue` | 既有暂存原子包 / 聊天面 |
| `MM` | `webui/src/components/chat/DeliveryReceiptCard.vue` | 回执卡 |
| `M ` | `webui/src/components/chat/EmptyStateChips.vue` | 既有暂存原子包 / 聊天面 |
| `M ` | `webui/src/components/chat/EscalationCard.vue` | 既有暂存原子包 / 聊天面 |
| `M ` | `webui/src/components/chat/ExecutionTodoMarker.vue` | 既有暂存原子包 / 聊天面 |
| `M ` | `webui/src/components/chat/ExpertSessionPicker.vue` | 既有暂存原子包 / 聊天面 |
| `M ` | `webui/src/components/chat/FileChangeCard.vue` | 既有暂存原子包 / 聊天面 |
| `M ` | `webui/src/components/chat/FileChangeDiffViewer.vue` | 既有暂存原子包 / 聊天面 |
| `M ` | `webui/src/components/chat/FileChangesDrawer.vue` | 既有暂存原子包 / 聊天面 |
| `M ` | `webui/src/components/chat/FileExplorerPanel.vue` | 既有暂存原子包 / 聊天面 |
| `M ` | `webui/src/components/chat/FullMessageModal.vue` | 既有暂存原子包 / 聊天面 |
| `M ` | `webui/src/components/chat/HandoffNoticeCard.vue` | 既有暂存原子包 / 聊天面 |
| `M ` | `webui/src/components/chat/HeartbeatWaitIndicator.vue` | 既有暂存原子包 / 聊天面 |
| `M ` | `webui/src/components/chat/LandingHero.vue` | 既有暂存原子包 / 聊天面 |
| `M ` | `webui/src/components/chat/MemoryFloorsPopover.test.ts` | 既有暂存原子包 / 聊天面 |
| `M ` | `webui/src/components/chat/MemoryFloorsPopover.vue` | 既有暂存原子包 / 聊天面 |
| `M ` | `webui/src/components/chat/MetaPreflightCard.vue` | 既有暂存原子包 / 聊天面 |
| `M ` | `webui/src/components/chat/MetaRibbon.vue` | 既有暂存原子包 / 聊天面 |
| `M ` | `webui/src/components/chat/MetaSkillSetupCard.vue` | 既有暂存原子包 / 聊天面 |
| `M ` | `webui/src/components/chat/ModeMatrix.vue` | 既有暂存原子包 / 聊天面 |
| `M ` | `webui/src/components/chat/OrchestrationRunCard.vue` | 既有暂存原子包 / 聊天面 |
| `M ` | `webui/src/components/chat/PlanRunRibbon.test.ts` | 既有暂存原子包 / 聊天面 |
| `M ` | `webui/src/components/chat/PlanRunRibbon.vue` | 既有暂存原子包 / 聊天面 |
| `M ` | `webui/src/components/chat/PromptCacheKeepaliveDialog.vue` | 既有暂存原子包 / 聊天面 |
| `M ` | `webui/src/components/chat/RightSidebar.test.ts` | 既有暂存原子包 / 聊天面 |
| `M ` | `webui/src/components/chat/RightSidebar.vue` | 既有暂存原子包 / 聊天面 |
| `M ` | `webui/src/components/chat/RouterFxStrip.test.ts` | 既有暂存原子包 / 聊天面 |
| `M ` | `webui/src/components/chat/RouterFxStrip.vue` | 既有暂存原子包 / 聊天面 |
| `M ` | `webui/src/components/chat/RunModePanel.test.ts` | 既有暂存原子包 / 聊天面 |
| `M ` | `webui/src/components/chat/RunModePanel.vue` | 既有暂存原子包 / 聊天面 |
| `M ` | `webui/src/components/chat/SharePreviewModal.vue` | 既有暂存原子包 / 聊天面 |
| `M ` | `webui/src/components/chat/SideChatPanel.test.ts` | 既有暂存原子包 / 聊天面 |
| `M ` | `webui/src/components/chat/SourcesRow.vue` | 既有暂存原子包 / 聊天面 |
| `M ` | `webui/src/components/chat/SubagentCard.vue` | 既有暂存原子包 / 聊天面 |
| `M ` | `webui/src/components/chat/SystemMessage.vue` | 既有暂存原子包 / 聊天面 |
| `M ` | `webui/src/components/chat/ToolInvocationCard.vue` | 既有暂存原子包 / 聊天面 |
| `M ` | `webui/src/components/chat/TurnSuggestions.test.ts` | 既有暂存原子包 / 聊天面 |
| `M ` | `webui/src/components/chat/UserMessage.vue` | 既有暂存原子包 / 聊天面 |
| `M ` | `webui/src/components/chat/VideoArtifactCard.vue` | 既有暂存原子包 / 聊天面 |
| `M ` | `webui/src/components/chat/line/CriteriaSheet.vue` | 既有暂存原子包 / 聊天面 |
| `M ` | `webui/src/components/chat/line/FiveWhyCard.vue` | 既有暂存原子包 / 聊天面 |
| `M ` | `webui/src/components/chat/line/LineComposer.vue` | 既有暂存原子包 / 聊天面 |
| `M ` | `webui/src/components/chat/line/LineDock.vue` | 既有暂存原子包 / 聊天面 |
| `M ` | `webui/src/components/chat/line/LineRunCard.vue` | 既有暂存原子包 / 聊天面 |
| `M ` | `webui/src/components/chat/line/PreflightCard.vue` | 既有暂存原子包 / 聊天面 |
| `M ` | `webui/src/components/chat/line/RosterSheet.vue` | 既有暂存原子包 / 聊天面 |
| `M ` | `webui/src/components/chat/line/ShapeRail.vue` | 既有暂存原子包 / 聊天面 |
| `M ` | `webui/src/components/chat/parts/ReasoningPart.vue` | 既有暂存原子包 / 聊天面 |
| `M ` | `webui/src/components/chat/parts/StatusHistoryPart.vue` | 既有暂存原子包 / 聊天面 |
| `M ` | `webui/src/components/chat/parts/TextPart.vue` | 既有暂存原子包 / 聊天面 |
| `M ` | `webui/src/components/cron/CronRunHistory.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/device-twin/DeviceTwinStage.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/fleet/RunNodeCard.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/island/DeviceIslandNode.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/island/IslandWorld3D.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/island/game/IslandGame2D.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/marguerite/MargueriteRidge.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/model/GateReport.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/multimodal/MaterialSourcePicker.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/overview/AdvancedCliSteps.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/pet/DesktopPet.vue` | 既有暂存原子包 / 桌宠 |
| `M ` | `webui/src/components/pet/pet3d/Pet3DScene.ts` | 既有暂存原子包 / 桌宠 |
| `M ` | `webui/src/components/pet/petRenderer.ts` | 既有暂存原子包 / 桌宠 |
| `M ` | `webui/src/components/pet/skins.ts` | 既有暂存原子包 / 桌宠 |
| `M ` | `webui/src/components/run/RunTrace.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/sandbox/SandboxSetupDialog.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/sessions/SessionInspectDrawer.vue` | 既有暂存原子包 / 会话列表 |
| `M ` | `webui/src/components/sessions/SessionsAttentionStrip.vue` | 既有暂存原子包 / 会话列表 |
| `M ` | `webui/src/components/sessions/SessionsLedger.vue` | 既有暂存原子包 / 会话列表 |
| `M ` | `webui/src/components/sessions/SessionsTaskInput.vue` | 既有暂存原子包 / 会话列表 |
| `M ` | `webui/src/components/settings/CrossProjectMemoryPanel.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/settings/GatewayStatusBlock.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/settings/GlassLab.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/settings/KnowledgeBasePanel.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/settings/MemoryLayersPanel.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/settings/MemoryLearningGroup.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/settings/ProfileCard.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/settings/SandboxSettingsPanel.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/settings/SettingsAdvancedPanel.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/settings/SettingsAppearancePanel.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/settings/SettingsDialog.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/settings/SettingsDoctorPanel.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/settings/SettingsExtensionsPanel.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/settings/SettingsKeyboardPanel.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/settings/SettingsMemoryPanel.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/settings/SetupConnectionPanel.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/settings/TaskQueuePanel.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/settings/settings-layering.contract.test.ts` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/setup/ChannelBrandMark.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/setup/SetupCapabilitiesPanel.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/setup/SetupModelCombobox.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/setup/SetupModelStrategyPanel.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/setup/SetupProviderCatalogDialog.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/setup/SetupProviderCredentialCard.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/setup/SetupProviderPanel.test.ts` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/setup/SetupProviderPanel.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/setup/SetupProviderRecommendation.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/setup/SetupTierTable.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/shell/CommandDeck.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/shell/ProvenanceDrawer.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/shell/TitleBarControls.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/shell/topbarStructure.test.ts` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/skills/BaotaCredentialsDialog.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/skills/SkillGroup.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/skills/SkillTile.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/task/ModeImpactCard.test.ts` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/team/TeamBoardRunBar.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/team/TeamMemberActivity.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/team/TeamMemberCard.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/usage/UsageSessionsTable.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/usage/UsageSummaryStats.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/workbench/AppWorkbench.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/workbench/ArtifactCollectionPanel.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/workbench/ArtifactPreviewPanel.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/workbench/BrowserCdpPanel.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/workbench/EditorPanel.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/workbench/GoalPanel.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/workbench/RuntimePanel.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/workbench/TerminalPanel.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/workbench/WorkbenchAddMenu.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/components/workbench/WorkbenchHost.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/composables/chat/useChatApprovals.ts` | 既有暂存原子包 / 聊天状态 |
| ` M` | `webui/src/composables/chat/useChatForkController.ts` | 会话读取与虚拟滚动 |
| `MM` | `webui/src/composables/chat/useChatHistory.ts` | 会话读取与虚拟滚动 |
| `M ` | `webui/src/composables/chat/useChatPlans.ts` | 既有暂存原子包 / 聊天状态 |
| `M ` | `webui/src/composables/chat/useChatRenderedMessages.ts` | 既有暂存原子包 / 聊天状态 |
| `M ` | `webui/src/composables/chat/useChatRpcEventHandlers.issue344.test.ts` | 既有暂存原子包 / 聊天状态 |
| `MM` | `webui/src/composables/chat/useChatRpcEventHandlers.test.ts` | 网络恢复与续跑 |
| `MM` | `webui/src/composables/chat/useChatRpcEventHandlers.ts` | 网络恢复与续跑 |
| `M ` | `webui/src/composables/chat/useChatRunModeController.ts` | 既有暂存原子包 / 聊天状态 |
| `MM` | `webui/src/composables/chat/useChatSend.ts` | 网络恢复与续跑 |
| `M ` | `webui/src/composables/chat/useChatSidebarPanels.ts` | 既有暂存原子包 / 聊天状态 |
| `M ` | `webui/src/composables/setup/settingsSections.ts` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/composables/setup/useSetupCatalog.ts` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/composables/usage/useUsageData.ts` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/composables/usePanelResize.test.ts` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/composables/usePanelResize.ts` | 既有暂存原子包 / Web 控制台 |
| `MM` | `webui/src/composables/useSessions.ts` | 会话读取与虚拟滚动 |
| `M ` | `webui/src/i18n/i18n.test.ts` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/lib/rpc.ts` | 既有暂存原子包 / Web 控制台 |
| `MM` | `webui/src/locales/de.json` | 交叉：网络恢复与续跑 / 回执卡 / 禁网闸门与文案 |
| `MM` | `webui/src/locales/en.json` | 交叉：网络恢复与续跑 / 回执卡 / 禁网闸门与文案 |
| `MM` | `webui/src/locales/es.json` | 交叉：网络恢复与续跑 / 回执卡 / 禁网闸门与文案 |
| `MM` | `webui/src/locales/fr.json` | 交叉：网络恢复与续跑 / 回执卡 / 禁网闸门与文案 |
| `MM` | `webui/src/locales/ja.json` | 交叉：网络恢复与续跑 / 回执卡 / 禁网闸门与文案 |
| `MM` | `webui/src/locales/zh-Hans.json` | 交叉：网络恢复与续跑 / 回执卡 / 禁网闸门与文案 |
| `M ` | `webui/src/main.ts` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/platform/desktopBridge.ts` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/router/desktopRoutes.ts` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/router/nav.test.ts` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/router/nav.ts` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/router/sharedRoutes.test.ts` | 既有暂存原子包 / Web 控制台 |
| `MM` | `webui/src/router/sharedRoutes.ts` | 能力包撤线与 Formation |
| `M ` | `webui/src/stores/rpc.ts` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/stores/shortcuts.test.ts` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/stores/shortcuts.ts` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/styles/apple-modern.css` | 既有暂存原子包 / 前端样式与设计令牌 |
| `M ` | `webui/src/styles/attention-system.css` | 既有暂存原子包 / 前端样式与设计令牌 |
| `M ` | `webui/src/styles/chat-reading-column.contract.test.ts` | 既有暂存原子包 / 前端样式与设计令牌 |
| `M ` | `webui/src/styles/chat-shared.css` | 既有暂存原子包 / 前端样式与设计令牌 |
| `M ` | `webui/src/styles/chat-view.css` | 既有暂存原子包 / 前端样式与设计令牌 |
| `M ` | `webui/src/styles/control-visual-system.css` | 既有暂存原子包 / 前端样式与设计令牌 |
| `M ` | `webui/src/styles/settings-forms.css` | 既有暂存原子包 / 前端样式与设计令牌 |
| `M ` | `webui/src/themes/ember/world.css` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/themes/liquid-glass/world.css` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/themes/marguerite-night/world.css` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/themes/miami/world.css` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/themes/out-of-register/skin.css` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/themes/synthwave/world.css` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/themes/vapor/world.css` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/types/chat.ts` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/types/plans.ts` | 既有暂存原子包 / Web 控制台 |
| `MM` | `webui/src/types/rpc.ts` | 会话读取与虚拟滚动 |
| `M ` | `webui/src/types/sandbox.ts` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/utils/chat/errors.test.ts` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/utils/chat/errors.ts` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/utils/chat/historyMerge.test.ts` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/utils/chat/historyMerge.ts` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/utils/chat/plans.ts` | 既有暂存原子包 / Web 控制台 |
| ` M` | `webui/src/utils/chat/sessionLoadState.test.ts` | 会话读取与虚拟滚动 |
| ` M` | `webui/src/utils/chat/sessionLoadState.ts` | 会话读取与虚拟滚动 |
| `M ` | `webui/src/utils/engine/ioHealth.ts` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/utils/icons.ts` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/utils/messageTime.test.ts` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/utils/messageTime.ts` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/utils/overviewDiagnostics.test.ts` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/utils/overviewDiagnostics.ts` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/views/AgentsView.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/views/AppControlView.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/views/ArtifactsView.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/views/BrainView.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/views/BrowserCockpitView.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/views/CapabilitiesHubView.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/views/ChangelogView.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/views/ChannelsView.vue` | 既有暂存原子包 / Web 控制台 |
| `MM` | `webui/src/views/ChatView.vue` | 交叉：网络恢复与续跑 / 会话读取与虚拟滚动 |
| `M ` | `webui/src/views/ComputerUseView.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/views/ControlCenterView.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/views/CronView.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/views/EngineHealthView.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/views/EvolveView.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/views/ExpertCenterView.test.ts` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/views/ExpertCenterView.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/views/FleetView.test.ts` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/views/FleetView.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/views/GamesView.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/views/GraphView.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/views/HarnessView.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/views/IslandGameView.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/views/IslandView.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/views/KnowledgePagesView.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/views/LocalModelsView.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/views/LogsView.test.ts` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/views/LogsView.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/views/McpView.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/views/NotFoundView.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/views/OpsView.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/views/OverviewView.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/views/PetOverlayView.menu.test.ts` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/views/PetOverlayView.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/views/PetView.vue` | 既有暂存原子包 / Web 控制台 |
| `MM` | `webui/src/views/PluginsView.vue` | 其他活动线 / Web 控制台 |
| `M ` | `webui/src/views/PokerView.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/views/RulesView.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/views/SandboxView.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/views/SessionsView.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/views/SkillsChannelsHubView.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/views/SkillsView.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/views/SplashView.test.ts` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/views/SplashView.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/views/SshCollabView.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/views/TacticsView.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/views/TaskOverlayView.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/views/TaskWorkspaceView.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/views/TeamBoardView.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/views/TerminalView.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/views/ToolsView.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/views/UsageView.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/views/WallpaperView.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/views/WorkspaceEditorView.vue` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/vite-env.d.ts` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/workbench/layout.test.ts` | 既有暂存原子包 / Web 控制台 |
| `M ` | `webui/src/workbench/layout.ts` | 既有暂存原子包 / Web 控制台 |

## 附录 B：全部已暂存新增且工作树存在的文件

共 171 个；它们的当前归属见同一行，`AM` 另有未暂存改动。

| 状态 | 完整仓内路径 | 工作线 / 主题判断 |
|---|---|---|
| `A ` | `core/src/agent/energy_budget.rs` | 既有暂存原子包 / agent 核心 |
| `A ` | `core/src/agent/introspection.rs` | 既有暂存原子包 / agent 核心 |
| `AM` | `core/src/agent/sparse_activation.rs` | core 基线修复 |
| `A ` | `core/src/agent/turn_checkpoint.rs` | 既有暂存原子包 / agent 核心 |
| `A ` | `core/src/assistant/companion.rs` | 既有暂存原子包 / core 引擎 |
| `A ` | `core/src/automation/report.rs` | 既有暂存原子包 / core 引擎 |
| `AM` | `core/src/bot/migration.rs` | core 基线修复 |
| `A ` | `core/src/bot/mod.rs` | 既有暂存原子包 / core 引擎 |
| `A ` | `core/src/bot/workspace.rs` | 既有暂存原子包 / core 引擎 |
| `A ` | `core/src/codeintel/reuse.rs` | 既有暂存原子包 / core 引擎 |
| `AM` | `core/src/context/compaction.rs` | core 基线修复 |
| `A ` | `core/src/context/compaction_policy.rs` | 既有暂存原子包 / 上下文与压缩 |
| `A ` | `core/src/context/handoff.rs` | 既有暂存原子包 / 上下文与压缩 |
| `A ` | `core/src/context/prefix_guard.rs` | 既有暂存原子包 / 上下文与压缩 |
| `A ` | `core/src/desktop_automation/pixel_evidence.rs` | 既有暂存原子包 / core 引擎 |
| `A ` | `core/src/doctor/orphan_locks.rs` | 既有暂存原子包 / core 引擎 |
| `AM` | `core/src/gateway/custom_providers.rs` | 禁网闸门与文案 |
| `A ` | `core/src/gateway/formation.rs` | 既有暂存原子包 / gateway RPC |
| `A ` | `core/src/gateway/ledger.rs` | 既有暂存原子包 / gateway RPC |
| `A ` | `core/src/gateway/market_install.rs` | 既有暂存原子包 / gateway RPC |
| `A ` | `core/src/gateway/market_install/tests.rs` | 既有暂存原子包 / gateway RPC |
| `A ` | `core/src/gateway/media_edit.rs` | 既有暂存原子包 / gateway RPC |
| `A ` | `core/src/gateway/prompt_experiment.rs` | 既有暂存原子包 / gateway RPC |
| `A ` | `core/src/gateway/session_timeline.rs` | 既有暂存原子包 / gateway RPC |
| `A ` | `core/src/gateway/task_ball.rs` | 既有暂存原子包 / gateway RPC |
| `A ` | `core/src/governance/degradation_ladder.rs` | 既有暂存原子包 / 治理 |
| `A ` | `core/src/governance/independent_review.rs` | 既有暂存原子包 / 治理 |
| `A ` | `core/src/governance/persona_charter.rs` | 既有暂存原子包 / 治理 |
| `A ` | `core/src/governance/quality_metrics.rs` | 既有暂存原子包 / 治理 |
| `A ` | `core/src/governance/reliability_engine.rs` | 既有暂存原子包 / 治理 |
| `A ` | `core/src/governance/scenario_policy.rs` | 既有暂存原子包 / 治理 |
| `A ` | `core/src/governance/settlement.rs` | 既有暂存原子包 / 治理 |
| `A ` | `core/src/governance/task_contract.rs` | 既有暂存原子包 / 治理 |
| `AM` | `core/src/guard/approval_policy.rs` | core 基线修复 |
| `A ` | `core/src/kb/fusion.rs` | 既有暂存原子包 / core 引擎 |
| `A ` | `core/src/memory/projection.rs` | 既有暂存原子包 / 记忆与检索 |
| `A ` | `core/src/memory/retrieval_intent.rs` | 既有暂存原子包 / 记忆与检索 |
| `A ` | `core/src/memory/temporal.rs` | 既有暂存原子包 / 记忆与检索 |
| `A ` | `core/src/memory/tiered_store.rs` | 既有暂存原子包 / 记忆与检索 |
| `A ` | `core/src/miniapp/diagnose.rs` | 既有暂存原子包 / core 引擎 |
| `A ` | `core/src/miniapp/mod.rs` | 既有暂存原子包 / core 引擎 |
| `A ` | `core/src/miniapp/scaffold.rs` | 既有暂存原子包 / core 引擎 |
| `A ` | `core/src/model/capability_matrix.rs` | 既有暂存原子包 / 模型与 Provider |
| `A ` | `core/src/model/failure_policy.rs` | 既有暂存原子包 / 模型与 Provider |
| `A ` | `core/src/model/prompt_cache_audit.rs` | 既有暂存原子包 / 模型与 Provider |
| `A ` | `core/src/model/prompt_contract.rs` | 既有暂存原子包 / 模型与 Provider |
| `A ` | `core/src/node/mod.rs` | 既有暂存原子包 / core 引擎 |
| `A ` | `core/src/plan/checkpoint.rs` | 既有暂存原子包 / core 引擎 |
| `A ` | `core/src/platform/mod.rs` | 既有暂存原子包 / core 引擎 |
| `A ` | `core/src/platform/registry.rs` | 既有暂存原子包 / core 引擎 |
| `A ` | `core/src/review/apply.rs` | 既有暂存原子包 / core 引擎 |
| `A ` | `core/src/review/mod.rs` | 既有暂存原子包 / core 引擎 |
| `A ` | `core/src/sandbox/docker.rs` | 既有暂存原子包 / 沙箱 |
| `A ` | `core/src/sandbox/path_guard.rs` | 既有暂存原子包 / 沙箱 |
| `A ` | `core/src/sandbox/provider.rs` | 既有暂存原子包 / 沙箱 |
| `AM` | `core/src/sandbox/snapshot.rs` | core 基线修复 |
| `AM` | `core/src/schedule/runner.rs` | core 基线修复 |
| `A ` | `core/src/session/turn_anchor.rs` | 既有暂存原子包 / core 引擎 |
| `A ` | `core/src/skills/invocation_policy.rs` | 既有暂存原子包 / core 引擎 |
| `A ` | `core/src/team/audit.rs` | 既有暂存原子包 / 团队编排 |
| `A ` | `core/src/team/bridge.rs` | 既有暂存原子包 / 团队编排 |
| `A ` | `core/src/team/budget.rs` | 既有暂存原子包 / 团队编排 |
| `A ` | `core/src/team/dag.rs` | 既有暂存原子包 / 团队编排 |
| `A ` | `core/src/team/debate.rs` | 既有暂存原子包 / 团队编排 |
| `A ` | `core/src/team/executor.rs` | 既有暂存原子包 / 团队编排 |
| `A ` | `core/src/team/formation.rs` | 既有暂存原子包 / 团队编排 |
| `A ` | `core/src/team/isolation.rs` | 既有暂存原子包 / 团队编排 |
| `A ` | `core/src/team/mod.rs` | 既有暂存原子包 / 团队编排 |
| `A ` | `core/src/team/real_executor.rs` | 既有暂存原子包 / 团队编排 |
| `A ` | `core/src/team/routing.rs` | 既有暂存原子包 / 团队编排 |
| `A ` | `core/src/team/stop.rs` | 既有暂存原子包 / 团队编排 |
| `AM` | `core/src/tests/team_kernel_e2e.rs` | core 基线修复 |
| `A ` | `core/src/tools/code2video.rs` | 既有暂存原子包 / 工具执行 |
| `A ` | `core/src/tools/detectorscope.rs` | 既有暂存原子包 / 工具执行 |
| `AM` | `core/src/tools/media_edit.rs` | core 基线修复 |
| `A ` | `core/src/tools/reliability.rs` | 既有暂存原子包 / 工具执行 |
| `A ` | `core/src/tools/timeout_policy.rs` | 既有暂存原子包 / 工具执行 |
| `A ` | `docs/D_Downloads_Marguerite_qa_prompt_marguerite.md_D_Downloads_Marguerite_qa_pr_2026-10-26_11-16.md` | 既有暂存原子包 / 文档 |
| `A ` | `docs/audit/2026-11-03-untracked-manifest.md` | 既有暂存原子包 / 审计证据 |
| `A ` | `docs/persona/2026-11-02-user-mind-model.md` | 既有暂存原子包 / 文档 |
| `A ` | `docs/persona/loader-interface.md` | 既有暂存原子包 / 文档 |
| `A ` | `docs/persona/master-charter.yaml` | 既有暂存原子包 / 文档 |
| `A ` | `scripts/assertion-weakening-allowlist.json` | 既有暂存原子包 / 门禁与工具脚本 |
| `A ` | `scripts/assertion-weakening-baseline.json` | 既有暂存原子包 / 门禁与工具脚本 |
| `A ` | `scripts/audit-wiring.py` | 既有暂存原子包 / 门禁与工具脚本 |
| `A ` | `scripts/check-assertion-strength.mjs` | 既有暂存原子包 / 门禁与工具脚本 |
| `A ` | `scripts/check-commit-consistency.py` | 既有暂存原子包 / 门禁与工具脚本 |
| `A ` | `scripts/check-license-headers.py` | 既有暂存原子包 / 门禁与工具脚本 |
| `A ` | `scripts/check-page-budget.py` | 既有暂存原子包 / 门禁与工具脚本 |
| `A ` | `scripts/check-placeholder-data.py` | 既有暂存原子包 / 门禁与工具脚本 |
| `A ` | `scripts/check-setting-readpoints.py` | 既有暂存原子包 / 门禁与工具脚本 |
| `A ` | `scripts/check-silent-failures.mjs` | 既有暂存原子包 / 门禁与工具脚本 |
| `A ` | `scripts/check-test-baselines.py` | 既有暂存原子包 / 门禁与工具脚本 |
| `A ` | `scripts/license-baseline.json` | 既有暂存原子包 / 门禁与工具脚本 |
| `A ` | `scripts/page-budget.json` | 既有暂存原子包 / 门禁与工具脚本 |
| `A ` | `scripts/setting-readpoints.json` | 既有暂存原子包 / 门禁与工具脚本 |
| `A ` | `scripts/silent-failures-baseline.json` | 既有暂存原子包 / 门禁与工具脚本 |
| `A ` | `scripts/stage-third-party-notices.py` | 既有暂存原子包 / 门禁与工具脚本 |
| `A ` | `scripts/wiring-baseline.json` | 既有暂存原子包 / 门禁与工具脚本 |
| `A ` | `webui/src/capabilities/packs/PackPanel.vue` | 既有暂存原子包 / Web 控制台 |
| `A ` | `webui/src/capabilities/packs/intents.ts` | 既有暂存原子包 / Web 控制台 |
| `A ` | `webui/src/capabilities/packs/registry.ts` | 既有暂存原子包 / Web 控制台 |
| `A ` | `webui/src/capabilities/packs/schema.ts` | 既有暂存原子包 / Web 控制台 |
| `AM` | `webui/src/capabilities/packs/store.ts` | 能力包撤线与 Formation |
| `A ` | `webui/src/components/GatewayFailureBanner.vue` | 既有暂存原子包 / Web 控制台 |
| `A ` | `webui/src/components/ModalShell.vue` | 既有暂存原子包 / Web 控制台 |
| `A ` | `webui/src/components/chat/WorkEvidenceStrip.vue` | 既有暂存原子包 / 聊天面 |
| `A ` | `webui/src/components/pet/PetCapabilityCard.vue` | 既有暂存原子包 / 桌宠 |
| `A ` | `webui/src/components/pet/pet3d/canvasHealth.ts` | 既有暂存原子包 / 桌宠 |
| `A ` | `webui/src/components/pet/petCapabilities.ts` | 既有暂存原子包 / 桌宠 |
| `A ` | `webui/src/components/pet/petCardPlacement.ts` | 既有暂存原子包 / 桌宠 |
| `A ` | `webui/src/components/pet/petOcclusion.ts` | 既有暂存原子包 / 桌宠 |
| `A ` | `webui/src/components/pet/petPreference.ts` | 既有暂存原子包 / 桌宠 |
| `A ` | `webui/src/components/pet/petPulse.ts` | 既有暂存原子包 / 桌宠 |
| `A ` | `webui/src/components/settings/CustomProvidersSection.vue` | 既有暂存原子包 / Web 控制台 |
| `A ` | `webui/src/components/settings/SettingsHubPanel.vue` | 既有暂存原子包 / Web 控制台 |
| `A ` | `webui/src/components/settings/settingsDestinations.ts` | 既有暂存原子包 / Web 控制台 |
| `A ` | `webui/src/components/shell/BottomSheetHost.vue` | 既有暂存原子包 / Web 控制台 |
| `A ` | `webui/src/components/shell/DockHost.vue` | 既有暂存原子包 / Web 控制台 |
| `A ` | `webui/src/components/shell/DockTaskFeed.vue` | 既有暂存原子包 / Web 控制台 |
| `A ` | `webui/src/components/shell/TopDropPanel.vue` | 既有暂存原子包 / Web 控制台 |
| `A ` | `webui/src/components/shell/TopbarStatusBand.vue` | 既有暂存原子包 / Web 控制台 |
| `A ` | `webui/src/composables/chat/chatColumnLayout.ts` | 既有暂存原子包 / 聊天状态 |
| `A ` | `webui/src/composables/chat/chatWorkbenchEntry.ts` | 既有暂存原子包 / 聊天状态 |
| `A ` | `webui/src/composables/chat/useChatCommandRegistry.ts` | 既有暂存原子包 / 聊天状态 |
| `A ` | `webui/src/composables/chat/useWorkEvidence.ts` | 既有暂存原子包 / 聊天状态 |
| `A ` | `webui/src/composables/shell/shellCopy.ts` | 既有暂存原子包 / Web 控制台 |
| `A ` | `webui/src/composables/shell/shellLayout.ts` | 既有暂存原子包 / Web 控制台 |
| `A ` | `webui/src/composables/shell/shellShortcuts.ts` | 既有暂存原子包 / Web 控制台 |
| `A ` | `webui/src/composables/ui/tipPlacement.ts` | 既有暂存原子包 / Web 控制台 |
| `A ` | `webui/src/directives/tip.ts` | 既有暂存原子包 / Web 控制台 |
| `A ` | `webui/src/features/cost-visibility/ByokStatusCard.vue` | 既有暂存原子包 / Web 控制台 |
| `AM` | `webui/src/features/formation/FormationView.vue` | 能力包撤线与 Formation |
| `A ` | `webui/src/features/formation/api.ts` | 既有暂存原子包 / Formation |
| `A ` | `webui/src/features/formation/components/FormationBudgetPanel.vue` | 既有暂存原子包 / Formation |
| `A ` | `webui/src/features/formation/components/FormationCompilerPanel.vue` | 既有暂存原子包 / Formation |
| `A ` | `webui/src/features/formation/components/FormationNodeCard.vue` | 既有暂存原子包 / Formation |
| `A ` | `webui/src/features/formation/components/FormationOrgGraph.vue` | 既有暂存原子包 / Formation |
| `A ` | `webui/src/features/formation/components/FormationSessionTimeline.vue` | 既有暂存原子包 / Formation |
| `A ` | `webui/src/features/formation/components/FormationSwitchRow.vue` | 既有暂存原子包 / Formation |
| `A ` | `webui/src/features/formation/components/FormationTimeline.vue` | 既有暂存原子包 / Formation |
| `AM` | `webui/src/features/formation/copy.ts` | 能力包撤线与 Formation |
| `A ` | `webui/src/features/formation/format.ts` | 既有暂存原子包 / Formation |
| `A ` | `webui/src/features/formation/presets.ts` | 既有暂存原子包 / Formation |
| `A ` | `webui/src/features/formation/types.ts` | 既有暂存原子包 / Formation |
| `A ` | `webui/src/features/formation/useFormationLab.ts` | 既有暂存原子包 / Formation |
| `A ` | `webui/src/features/media-edit/MediaEditPanel.vue` | 既有暂存原子包 / Web 控制台 |
| `A ` | `webui/src/features/media-edit/model.ts` | 既有暂存原子包 / Web 控制台 |
| `A ` | `webui/src/features/media-edit/useMediaEditProject.ts` | 既有暂存原子包 / Web 控制台 |
| `A ` | `webui/src/features/turn-changeset/SessionTimelinePanel.vue` | 既有暂存原子包 / 会话时间轴与回合变更 |
| `A ` | `webui/src/features/turn-changeset/TurnChangeSetList.vue` | 既有暂存原子包 / 会话时间轴与回合变更 |
| `A ` | `webui/src/features/turn-changeset/model.ts` | 既有暂存原子包 / 会话时间轴与回合变更 |
| `A ` | `webui/src/features/turn-changeset/timelineModel.ts` | 既有暂存原子包 / 会话时间轴与回合变更 |
| `A ` | `webui/src/features/turn-changeset/turnRevertBus.ts` | 既有暂存原子包 / 会话时间轴与回合变更 |
| `A ` | `webui/src/features/turn-changeset/useSessionTimeline.ts` | 既有暂存原子包 / 会话时间轴与回合变更 |
| `A ` | `webui/src/features/turn-changeset/useTurnChangeSet.ts` | 既有暂存原子包 / 会话时间轴与回合变更 |
| `A ` | `webui/src/features/turn-summary/TurnSummaryCard.vue` | 既有暂存原子包 / Web 控制台 |
| `A ` | `webui/src/features/turn-summary/turnMetrics.ts` | 既有暂存原子包 / Web 控制台 |
| `A ` | `webui/src/stores/shellLayout.ts` | 既有暂存原子包 / Web 控制台 |
| `AM` | `webui/src/styles/chat-surface-v2.css` | 会话读取与虚拟滚动 |
| `A ` | `webui/src/styles/layers.css` | 既有暂存原子包 / 前端样式与设计令牌 |
| `A ` | `webui/src/styles/shell-a11y.css` | 既有暂存原子包 / 前端样式与设计令牌 |
| `A ` | `webui/src/utils/chat/errorCardClearance.ts` | 既有暂存原子包 / Web 控制台 |
| `A ` | `webui/src/utils/chat/providerFailure.ts` | 既有暂存原子包 / Web 控制台 |
| `A ` | `webui/src/utils/chat/taskAxis.ts` | 既有暂存原子包 / Web 控制台 |
| `A ` | `webui/src/utils/chat/turnOrder.ts` | 既有暂存原子包 / Web 控制台 |
| `A ` | `webui/src/utils/gatewayFailure.ts` | 既有暂存原子包 / Web 控制台 |
| `A ` | `webui/src/utils/updateStatePreservation.ts` | 既有暂存原子包 / Web 控制台 |
| `A ` | `webui/src/views/ConversationFloatView.vue` | 既有暂存原子包 / Web 控制台 |
| `A ` | `webui/src/views/MiniappView.vue` | 既有暂存原子包 / Web 控制台 |
| `A ` | `webui/src/views/ReviewReportView.vue` | 既有暂存原子包 / Web 控制台 |

## 附录 C：全部删除状态

| 状态 | 完整仓内路径 | 含义 / 工作线 |
|---|---|---|
| `AD` | `core/src/gateway/packs.rs` | 索引新增后工作树删除；能力包撤线，需与 methods dispatch 同步裁决 |
| `D ` | `core/src/gateway/tools.rs` | 既有暂存原子包 / gateway RPC |
| `D ` | `webui/src/composables/chat/useChatSidebarPanels.buildSidebarTasks.test.ts` | 既有暂存原子包 / 聊天状态 |

## 附录 D：全部未跟踪新文件（逐路径、用途、处理建议）

共 2136 个，按完整仓内路径排序。用途是只读路径/文件类型/关键源码内容归因；临时产物不冒充源码。

| # | 完整仓内路径 | 用途 | 建议组 | 处理建议 |
|---:|---|---|---|---|
| 1 | `.qa-tmp/a2/apply-patch-json.mjs` | QA/测试临时运行产物：Node 模块脚本。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 2 | `.qa-tmp/a2/apply-patch.mjs` | QA/测试临时运行产物：Node 模块脚本。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 3 | `.qa-tmp/a2/ast.mjs` | QA/测试临时运行产物：Node 模块脚本。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 4 | `.qa-tmp/a2/ast2.mjs` | QA/测试临时运行产物：Node 模块脚本。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 5 | `.qa-tmp/a2/ast3.mjs` | QA/测试临时运行产物：Node 模块脚本。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 6 | `.qa-tmp/a2/backup-FormationView-1227.vue` | QA/测试临时运行产物：Vue 组件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 7 | `.qa-tmp/a2/backup-demoRun-1220.ts` | QA/测试临时运行产物：TypeScript 源码/测试。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 8 | `.qa-tmp/a2/dock-verify.mjs` | QA/测试临时运行产物：Node 模块脚本。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 9 | `.qa-tmp/a2/extra.mjs` | QA/测试临时运行产物：Node 模块脚本。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 10 | `.qa-tmp/a2/footer2.mjs` | QA/测试临时运行产物：Node 模块脚本。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 11 | `.qa-tmp/a2/gap-final.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 12 | `.qa-tmp/a2/gap-verify.mjs` | QA/测试临时运行产物：Node 模块脚本。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 13 | `.qa-tmp/a2/i18n/app-control.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 14 | `.qa-tmp/a2/i18n/brain.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 15 | `.qa-tmp/a2/i18n/changelog.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 16 | `.qa-tmp/a2/i18n/control-center.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 17 | `.qa-tmp/a2/i18n/expert-center.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 18 | `.qa-tmp/a2/i18n/fleet.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 19 | `.qa-tmp/a2/i18n/pet-view.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 20 | `.qa-tmp/a2/i18n/poker.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 21 | `.qa-tmp/a2/i18n/splash.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 22 | `.qa-tmp/a2/i18n/ssh-collab.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 23 | `.qa-tmp/a2/i18n/usage.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 24 | `.qa-tmp/a2/i18n/wallpaper.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 25 | `.qa-tmp/a2/inject-page-i18n.mjs` | QA/测试临时运行产物：Node 模块脚本。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 26 | `.qa-tmp/a2/modal-a11y.mjs` | QA/测试临时运行产物：Node 模块脚本。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 27 | `.qa-tmp/a2/model375.mjs` | QA/测试临时运行产物：Node 模块脚本。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 28 | `.qa-tmp/a2/model375b.mjs` | QA/测试临时运行产物：Node 模块脚本。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 29 | `.qa-tmp/a2/one1440.mjs` | QA/测试临时运行产物：Node 模块脚本。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 30 | `.qa-tmp/a2/page-shots.mjs` | QA/测试临时运行产物：Node 模块脚本。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 31 | `.qa-tmp/a2/patch-control-center.mjs` | QA/测试临时运行产物：Node 模块脚本。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 32 | `.qa-tmp/a2/patch-expert-center.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 33 | `.qa-tmp/a2/patch-pet-view.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 34 | `.qa-tmp/a2/pet-i18n-shots.mjs` | QA/测试临时运行产物：Node 模块脚本。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 35 | `.qa-tmp/a2/probe-baseline.mjs` | QA/测试临时运行产物：Node 模块脚本。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 36 | `.qa-tmp/a2/stack.mjs` | QA/测试临时运行产物：Node 模块脚本。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 37 | `.qa-tmp/a2/usage-verify.mjs` | QA/测试临时运行产物：Node 模块脚本。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 38 | `.qa-tmp/a2/verify-final.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 39 | `.qa-tmp/a2/verify.mjs` | QA/测试临时运行产物：Node 模块脚本。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 40 | `.qa-tmp/a4-config/config.yaml` | QA/测试临时运行产物：YAML 配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 41 | `.qa-tmp/a4-config/usage.db-shm` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 42 | `.qa-tmp/a4-config/usage.db-wal` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 43 | `.qa-tmp/a4/dock-shoot.mjs` | QA/测试临时运行产物：Node 模块脚本。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 44 | `.qa-tmp/a4/dock.mjs` | QA/测试临时运行产物：Node 模块脚本。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 45 | `.qa-tmp/a4/dom.mjs` | QA/测试临时运行产物：Node 模块脚本。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 46 | `.qa-tmp/a4/probe.mjs` | QA/测试临时运行产物：Node 模块脚本。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 47 | `.qa-tmp/a4/shoot.mjs` | QA/测试临时运行产物：Node 模块脚本。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 48 | `.qa-tmp/a7-config/config.yaml` | QA/测试临时运行产物：YAML 配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 49 | `.qa-tmp/a7-config/context/agent%3Amain%3Awebchat%3A6jvelphu.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 50 | `.qa-tmp/a7-config/context/agent%3Amain%3Awebchat%3Ab4retntv.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 51 | `.qa-tmp/a7-config/context/agent%3Amain%3Awebchat%3Adqvdk42n.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 52 | `.qa-tmp/a7-config/context/agent%3Amain%3Awebchat%3Aqoauy3gk.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 53 | `.qa-tmp/a7-config/context/agent%3Amain%3Awebchat%3Ar86kw4p8.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 54 | `.qa-tmp/a7-config/context/agent%3Amain%3Awebchat%3Ay7kpqlse.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 55 | `.qa-tmp/a7-config/context/agent_main_webchat_04aruas2.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 56 | `.qa-tmp/a7-config/context/agent_main_webchat_0f0xuo94.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 57 | `.qa-tmp/a7-config/context/agent_main_webchat_0mf6jpyw.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 58 | `.qa-tmp/a7-config/context/agent_main_webchat_0njk0byf.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 59 | `.qa-tmp/a7-config/context/agent_main_webchat_0uk9vris.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 60 | `.qa-tmp/a7-config/context/agent_main_webchat_124vzf2t.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 61 | `.qa-tmp/a7-config/context/agent_main_webchat_1s9w2gte.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 62 | `.qa-tmp/a7-config/context/agent_main_webchat_21hl10mw.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 63 | `.qa-tmp/a7-config/context/agent_main_webchat_266w0ovv.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 64 | `.qa-tmp/a7-config/context/agent_main_webchat_2nepe116.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 65 | `.qa-tmp/a7-config/context/agent_main_webchat_41p89pqg.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 66 | `.qa-tmp/a7-config/context/agent_main_webchat_4a7wtkws.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 67 | `.qa-tmp/a7-config/context/agent_main_webchat_4apgtym2.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 68 | `.qa-tmp/a7-config/context/agent_main_webchat_4hzn9tls.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 69 | `.qa-tmp/a7-config/context/agent_main_webchat_4njckysk.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 70 | `.qa-tmp/a7-config/context/agent_main_webchat_58h0zwaf.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 71 | `.qa-tmp/a7-config/context/agent_main_webchat_5destfjq.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 72 | `.qa-tmp/a7-config/context/agent_main_webchat_5l5sr66j.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 73 | `.qa-tmp/a7-config/context/agent_main_webchat_5ohuldg5.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 74 | `.qa-tmp/a7-config/context/agent_main_webchat_6b4v3yxs.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 75 | `.qa-tmp/a7-config/context/agent_main_webchat_6ktzfs5c.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 76 | `.qa-tmp/a7-config/context/agent_main_webchat_75dmaxj1.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 77 | `.qa-tmp/a7-config/context/agent_main_webchat_7gsl9mlf.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 78 | `.qa-tmp/a7-config/context/agent_main_webchat_7tc6oi51.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 79 | `.qa-tmp/a7-config/context/agent_main_webchat_8iki66zo.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 80 | `.qa-tmp/a7-config/context/agent_main_webchat_8p43v6j6.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 81 | `.qa-tmp/a7-config/context/agent_main_webchat_97a5yqxb.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 82 | `.qa-tmp/a7-config/context/agent_main_webchat_994h7r7a.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 83 | `.qa-tmp/a7-config/context/agent_main_webchat_9d8bg5bg.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 84 | `.qa-tmp/a7-config/context/agent_main_webchat_9o83fx92.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 85 | `.qa-tmp/a7-config/context/agent_main_webchat_9t97hhqw.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 86 | `.qa-tmp/a7-config/context/agent_main_webchat_9u04vret.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 87 | `.qa-tmp/a7-config/context/agent_main_webchat_abd3sg82.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 88 | `.qa-tmp/a7-config/context/agent_main_webchat_acj5oz1m.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 89 | `.qa-tmp/a7-config/context/agent_main_webchat_adjrjuba.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 90 | `.qa-tmp/a7-config/context/agent_main_webchat_ajdozad7.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 91 | `.qa-tmp/a7-config/context/agent_main_webchat_alfjt7an.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 92 | `.qa-tmp/a7-config/context/agent_main_webchat_atges14t.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 93 | `.qa-tmp/a7-config/context/agent_main_webchat_btwmggb5.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 94 | `.qa-tmp/a7-config/context/agent_main_webchat_ca2oh7nv.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 95 | `.qa-tmp/a7-config/context/agent_main_webchat_ch9s3858.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 96 | `.qa-tmp/a7-config/context/agent_main_webchat_cki27irn.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 97 | `.qa-tmp/a7-config/context/agent_main_webchat_clwurpah.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 98 | `.qa-tmp/a7-config/context/agent_main_webchat_cn9zse19.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 99 | `.qa-tmp/a7-config/context/agent_main_webchat_d631d208.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 100 | `.qa-tmp/a7-config/context/agent_main_webchat_ddjd63ia.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 101 | `.qa-tmp/a7-config/context/agent_main_webchat_djzqbzsi.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 102 | `.qa-tmp/a7-config/context/agent_main_webchat_ebjgxm6n.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 103 | `.qa-tmp/a7-config/context/agent_main_webchat_f3tqfesp.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 104 | `.qa-tmp/a7-config/context/agent_main_webchat_fkwtaaha.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 105 | `.qa-tmp/a7-config/context/agent_main_webchat_ga3784sc.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 106 | `.qa-tmp/a7-config/context/agent_main_webchat_gb7uid0o.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 107 | `.qa-tmp/a7-config/context/agent_main_webchat_gc4ulahm.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 108 | `.qa-tmp/a7-config/context/agent_main_webchat_gk09otqd.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 109 | `.qa-tmp/a7-config/context/agent_main_webchat_gsil559v.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 110 | `.qa-tmp/a7-config/context/agent_main_webchat_hb4ral20.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 111 | `.qa-tmp/a7-config/context/agent_main_webchat_hjegxyja.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 112 | `.qa-tmp/a7-config/context/agent_main_webchat_ho3t7gtz.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 113 | `.qa-tmp/a7-config/context/agent_main_webchat_i7zi6ia3.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 114 | `.qa-tmp/a7-config/context/agent_main_webchat_i8t8068c.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 115 | `.qa-tmp/a7-config/context/agent_main_webchat_ib7798ui.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 116 | `.qa-tmp/a7-config/context/agent_main_webchat_ifu46lce.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 117 | `.qa-tmp/a7-config/context/agent_main_webchat_ingidwru.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 118 | `.qa-tmp/a7-config/context/agent_main_webchat_iulie285.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 119 | `.qa-tmp/a7-config/context/agent_main_webchat_ix195stt.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 120 | `.qa-tmp/a7-config/context/agent_main_webchat_jchagnu6.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 121 | `.qa-tmp/a7-config/context/agent_main_webchat_jcj0ie0p.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 122 | `.qa-tmp/a7-config/context/agent_main_webchat_jguorosu.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 123 | `.qa-tmp/a7-config/context/agent_main_webchat_kfbqye84.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 124 | `.qa-tmp/a7-config/context/agent_main_webchat_khjxarha.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 125 | `.qa-tmp/a7-config/context/agent_main_webchat_knture6o.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 126 | `.qa-tmp/a7-config/context/agent_main_webchat_kqo1b2ha.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 127 | `.qa-tmp/a7-config/context/agent_main_webchat_l0s6jcmb.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 128 | `.qa-tmp/a7-config/context/agent_main_webchat_l6virmnu.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 129 | `.qa-tmp/a7-config/context/agent_main_webchat_latprobe1792663757657.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 130 | `.qa-tmp/a7-config/context/agent_main_webchat_latprobe1792663857342.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 131 | `.qa-tmp/a7-config/context/agent_main_webchat_latprobe1792664657316.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 132 | `.qa-tmp/a7-config/context/agent_main_webchat_latprobe1792665261128.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 133 | `.qa-tmp/a7-config/context/agent_main_webchat_latprobe1792665595941.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 134 | `.qa-tmp/a7-config/context/agent_main_webchat_lh0fnpk0.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 135 | `.qa-tmp/a7-config/context/agent_main_webchat_lqplatx4.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 136 | `.qa-tmp/a7-config/context/agent_main_webchat_lu8zl0kw.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 137 | `.qa-tmp/a7-config/context/agent_main_webchat_m1h1i1hu.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 138 | `.qa-tmp/a7-config/context/agent_main_webchat_mk5kac7j.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 139 | `.qa-tmp/a7-config/context/agent_main_webchat_mnoppjjd.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 140 | `.qa-tmp/a7-config/context/agent_main_webchat_mopehuh0.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 141 | `.qa-tmp/a7-config/context/agent_main_webchat_nbwjakg4.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 142 | `.qa-tmp/a7-config/context/agent_main_webchat_nsqtum9a.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 143 | `.qa-tmp/a7-config/context/agent_main_webchat_on178vn4.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 144 | `.qa-tmp/a7-config/context/agent_main_webchat_p96wjiiz.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 145 | `.qa-tmp/a7-config/context/agent_main_webchat_pb7yaly1.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 146 | `.qa-tmp/a7-config/context/agent_main_webchat_pdc0e4d6.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 147 | `.qa-tmp/a7-config/context/agent_main_webchat_q6j81wui.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 148 | `.qa-tmp/a7-config/context/agent_main_webchat_q77kehmb.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 149 | `.qa-tmp/a7-config/context/agent_main_webchat_qdyz1ziv.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 150 | `.qa-tmp/a7-config/context/agent_main_webchat_qirs5kcx.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 151 | `.qa-tmp/a7-config/context/agent_main_webchat_qm1fjb92.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 152 | `.qa-tmp/a7-config/context/agent_main_webchat_qqmyxsbj.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 153 | `.qa-tmp/a7-config/context/agent_main_webchat_qrfqoysa.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 154 | `.qa-tmp/a7-config/context/agent_main_webchat_qxfvgekq.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 155 | `.qa-tmp/a7-config/context/agent_main_webchat_r5ahmg9d.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 156 | `.qa-tmp/a7-config/context/agent_main_webchat_ra9u9nzp.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 157 | `.qa-tmp/a7-config/context/agent_main_webchat_rnjkn71d.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 158 | `.qa-tmp/a7-config/context/agent_main_webchat_sa6mfavw.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 159 | `.qa-tmp/a7-config/context/agent_main_webchat_sc115q0w.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 160 | `.qa-tmp/a7-config/context/agent_main_webchat_sknc8g5e.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 161 | `.qa-tmp/a7-config/context/agent_main_webchat_stquruhl.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 162 | `.qa-tmp/a7-config/context/agent_main_webchat_sw3cj996.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 163 | `.qa-tmp/a7-config/context/agent_main_webchat_sze4dc1p.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 164 | `.qa-tmp/a7-config/context/agent_main_webchat_t4t64irv.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 165 | `.qa-tmp/a7-config/context/agent_main_webchat_tbekimqc.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 166 | `.qa-tmp/a7-config/context/agent_main_webchat_ttq9wd51.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 167 | `.qa-tmp/a7-config/context/agent_main_webchat_v31hxw5a.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 168 | `.qa-tmp/a7-config/context/agent_main_webchat_v4ynlzk7.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 169 | `.qa-tmp/a7-config/context/agent_main_webchat_v9ps2hsj.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 170 | `.qa-tmp/a7-config/context/agent_main_webchat_vmodt9wp.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 171 | `.qa-tmp/a7-config/context/agent_main_webchat_vyqoc1q0.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 172 | `.qa-tmp/a7-config/context/agent_main_webchat_w19arkuf.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 173 | `.qa-tmp/a7-config/context/agent_main_webchat_w7j1vigg.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 174 | `.qa-tmp/a7-config/context/agent_main_webchat_wuo6tfpf.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 175 | `.qa-tmp/a7-config/context/agent_main_webchat_xnuy84ao.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 176 | `.qa-tmp/a7-config/context/agent_main_webchat_xslalyp4.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 177 | `.qa-tmp/a7-config/context/agent_main_webchat_yefos3q4.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 178 | `.qa-tmp/a7-config/context/agent_main_webchat_yhzya72f.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 179 | `.qa-tmp/a7-config/context/agent_main_webchat_ytere88o.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 180 | `.qa-tmp/a7-config/context/agent_main_webchat_yu9upe1v.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 181 | `.qa-tmp/a7-config/context/agent_main_webchat_zewciiep.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 182 | `.qa-tmp/a7-config/context/artcheck-1791509382.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 183 | `.qa-tmp/a7-config/context/b2-smoke.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 184 | `.qa-tmp/a7-config/context/b3-smoke.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 185 | `.qa-tmp/a7-config/context/bench1_1788236676424.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 186 | `.qa-tmp/a7-config/context/bench1_1788236785679.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 187 | `.qa-tmp/a7-config/context/bench2_1788236726641.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 188 | `.qa-tmp/a7-config/context/cb-test-1791473687.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 189 | `.qa-tmp/a7-config/context/clean-1791519590.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 190 | `.qa-tmp/a7-config/context/ctl-1791471911-0.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 191 | `.qa-tmp/a7-config/context/ctl-1791471911-1.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 192 | `.qa-tmp/a7-config/context/dedupe_bench-01_a_1788236969537.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 193 | `.qa-tmp/a7-config/context/dedupe_bench-01_a_1788241103987.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 194 | `.qa-tmp/a7-config/context/dedupe_bench-01_a_1788241215593.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 195 | `.qa-tmp/a7-config/context/dedupe_bench-01_a_1788241332876.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 196 | `.qa-tmp/a7-config/context/dedupe_bench-01_a_1788242186065.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 197 | `.qa-tmp/a7-config/context/dedupe_bench-01_a_1788242517641.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 198 | `.qa-tmp/a7-config/context/dedupe_bench-01_a_1788242686470.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 199 | `.qa-tmp/a7-config/context/dedupe_bench-01_a_1788243170299.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 200 | `.qa-tmp/a7-config/context/dedupe_bench-01_a_1788243510119.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 201 | `.qa-tmp/a7-config/context/dedupe_bench-01_b_1788236969537.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 202 | `.qa-tmp/a7-config/context/dedupe_bench-01_b_1788241103987.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 203 | `.qa-tmp/a7-config/context/dedupe_bench-01_b_1788241215593.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 204 | `.qa-tmp/a7-config/context/dedupe_bench-01_b_1788241332876.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 205 | `.qa-tmp/a7-config/context/dedupe_bench-01_b_1788242186065.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 206 | `.qa-tmp/a7-config/context/dedupe_bench-01_b_1788242517641.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 207 | `.qa-tmp/a7-config/context/dedupe_bench-01_b_1788242686470.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 208 | `.qa-tmp/a7-config/context/dedupe_bench-01_b_1788243170299.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 209 | `.qa-tmp/a7-config/context/dedupe_bench-01_b_1788243510119.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 210 | `.qa-tmp/a7-config/context/diag-1791518479.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 211 | `.qa-tmp/a7-config/context/e2e-slow.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 212 | `.qa-tmp/a7-config/context/ent-agent-1791472517-11.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 213 | `.qa-tmp/a7-config/context/ent-bloom-1791472434-1.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 214 | `.qa-tmp/a7-config/context/ent-bloom-1791472436-3.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 215 | `.qa-tmp/a7-config/context/ent-bloom-1791472439-5.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 216 | `.qa-tmp/a7-config/context/ent-bloom-1791472491-7.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 217 | `.qa-tmp/a7-config/context/ent-bloom-1791472493-9.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 218 | `.qa-tmp/a7-config/context/fin-1791523109.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 219 | `.qa-tmp/a7-config/context/fix-1791510275.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 220 | `.qa-tmp/a7-config/context/heavy_audit.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 221 | `.qa-tmp/a7-config/context/heavy_island.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 222 | `.qa-tmp/a7-config/context/heavy_ppt.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 223 | `.qa-tmp/a7-config/context/keyshow-1791509742.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 224 | `.qa-tmp/a7-config/context/keyshow2-1791509942.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 225 | `.qa-tmp/a7-config/context/m4.first.task.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 226 | `.qa-tmp/a7-config/context/noroute-1791517900.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 227 | `.qa-tmp/a7-config/context/poll-A-1791524738.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 228 | `.qa-tmp/a7-config/context/poll-B-1791524744.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 229 | `.qa-tmp/a7-config/context/poll-C-1791524760.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 230 | `.qa-tmp/a7-config/context/probe-docs-r42.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 231 | `.qa-tmp/a7-config/context/probe-docs-r43.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 232 | `.qa-tmp/a7-config/context/probe-fc-r39.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 233 | `.qa-tmp/a7-config/context/probe-full-r40.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 234 | `.qa-tmp/a7-config/context/probe-full-r41.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 235 | `.qa-tmp/a7-config/context/probe-team-r39.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 236 | `.qa-tmp/a7-config/context/probe-team-r44.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 237 | `.qa-tmp/a7-config/context/probe.bind.1792819395236.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 238 | `.qa-tmp/a7-config/context/probe.direct.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 239 | `.qa-tmp/a7-config/context/probe.direct2.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 240 | `.qa-tmp/a7-config/context/probe.events.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 241 | `.qa-tmp/a7-config/context/probe.tool.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 242 | `.qa-tmp/a7-config/context/probe.tool2.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 243 | `.qa-tmp/a7-config/context/probe.tool3.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 244 | `.qa-tmp/a7-config/context/qa-e2e-1790218326.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 245 | `.qa-tmp/a7-config/context/qa-e2e2-1790218461.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 246 | `.qa-tmp/a7-config/context/qa-e2e2-1790218589.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 247 | `.qa-tmp/a7-config/context/qa-item10-medium-01.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 248 | `.qa-tmp/a7-config/context/qa-item10-netcheck.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 249 | `.qa-tmp/a7-config/context/qa-item10-netcheck2.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 250 | `.qa-tmp/a7-config/context/qa-item10-netcheck3.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 251 | `.qa-tmp/a7-config/context/qa-item10-netcheck4.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 252 | `.qa-tmp/a7-config/context/qa-item10-probe-01.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 253 | `.qa-tmp/a7-config/context/qa-item10-probe-02.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 254 | `.qa-tmp/a7-config/context/qa-item10-usage-probe.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 255 | `.qa-tmp/a7-config/context/qa.1787595762311.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 256 | `.qa-tmp/a7-config/context/qa.b3.1787596738565.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 257 | `.qa-tmp/a7-config/context/qa.b3.1787596738584.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 258 | `.qa-tmp/a7-config/context/qa.b3b.1787596766400.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 259 | `.qa-tmp/a7-config/context/qa.b3b.1787596766425.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 260 | `.qa-tmp/a7-config/context/qa.bloom.1787596562823.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 261 | `.qa-tmp/a7-config/context/qa.c3.1787596656711.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 262 | `.qa-tmp/a7-config/context/qa.chat.1787596076093.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 263 | `.qa-tmp/a7-config/context/qa.chat.1787771574290.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 264 | `.qa-tmp/a7-config/context/qa.ctx.1787596562924.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 265 | `.qa-tmp/a7-config/context/qa.err.1787595847847.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 266 | `.qa-tmp/a7-config/context/qa.guard.1787596563710.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 267 | `.qa-tmp/a7-config/context/qa.inject.1787596591274.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 268 | `.qa-tmp/a7-config/context/qa.inject.1787596591301.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 269 | `.qa-tmp/a7-config/context/qa.retest.1787596557799.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 270 | `.qa-tmp/a7-config/context/qa3-agent-1790218636.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 271 | `.qa-tmp/a7-config/context/qa3-ensemble-1790219322.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 272 | `.qa-tmp/a7-config/context/qa3-plan-1790219281.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 273 | `.qa-tmp/a7-config/context/qa4-agent-1790218772.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 274 | `.qa-tmp/a7-config/context/qa5-agent-1790218823.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 275 | `.qa-tmp/a7-config/context/qa5-agent-1790218871.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 276 | `.qa-tmp/a7-config/context/qa5-agent-1790218919.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 277 | `.qa-tmp/a7-config/context/qa6-agent-1790219069.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 278 | `.qa-tmp/a7-config/context/qa6-bloom-1790219215.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 279 | `.qa-tmp/a7-config/context/qa6-ensemble-1790219170.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 280 | `.qa-tmp/a7-config/context/sess-tap-00d5d913-9c13-4c8b-b868-6ded765fb626.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 281 | `.qa-tmp/a7-config/context/sess-tap-0113e99a-c6e1-4940-975e-ebeb183cf065.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 282 | `.qa-tmp/a7-config/context/sess-tap-024dac92-8c2a-4ae4-bcf7-4bb979a20352.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 283 | `.qa-tmp/a7-config/context/sess-tap-03a699fd-d274-4e7e-9c6f-c80d887722a8.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 284 | `.qa-tmp/a7-config/context/sess-tap-03c4789b-cd55-4cc1-8a43-328577286c59.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 285 | `.qa-tmp/a7-config/context/sess-tap-04e5ffd5-bf1d-4c95-b57a-fa872f52f741.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 286 | `.qa-tmp/a7-config/context/sess-tap-0972168c-e9d7-45e5-b2dd-5f14205b14e7.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 287 | `.qa-tmp/a7-config/context/sess-tap-09df1d77-1abf-4999-bc4a-4b10bdbfbb11.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 288 | `.qa-tmp/a7-config/context/sess-tap-0ac941f3-10fc-47cb-b4b8-7b4ce66f52af.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 289 | `.qa-tmp/a7-config/context/sess-tap-0b179a5c-b797-4d5f-95c5-8c0f0ebebd92.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 290 | `.qa-tmp/a7-config/context/sess-tap-0b246449-4654-42c2-bafd-794e921c0c0e.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 291 | `.qa-tmp/a7-config/context/sess-tap-0be8772d-866e-4fa8-8ac9-df8500cc11bc.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 292 | `.qa-tmp/a7-config/context/sess-tap-0cf81fed-fa3d-478e-9a6d-c7731ee3a282.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 293 | `.qa-tmp/a7-config/context/sess-tap-0d1e0e8c-e34d-4e86-9f44-08656fcd4336.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 294 | `.qa-tmp/a7-config/context/sess-tap-0fbd3a92-87da-4e92-b671-02734d383d2b.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 295 | `.qa-tmp/a7-config/context/sess-tap-12c4cc91-ec7e-42d3-891d-f410449dbd21.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 296 | `.qa-tmp/a7-config/context/sess-tap-1434c1a1-3fca-4d27-9a78-f2886e89a63d.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 297 | `.qa-tmp/a7-config/context/sess-tap-16885a18-7f87-4f4d-b0ff-406284cbbcb3.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 298 | `.qa-tmp/a7-config/context/sess-tap-17ff8c57-0c4d-4b8e-aa07-4126c858962b.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 299 | `.qa-tmp/a7-config/context/sess-tap-1845a725-bf75-4b4c-a727-4d3375cdb2ac.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 300 | `.qa-tmp/a7-config/context/sess-tap-19fbbbc1-ec77-466b-9dd7-93ffb9611701.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 301 | `.qa-tmp/a7-config/context/sess-tap-1bd01e76-5d55-4b0a-8ec2-9d4712e7fd38.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 302 | `.qa-tmp/a7-config/context/sess-tap-1c282e6d-99d8-4a62-bc20-236cd755d116.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 303 | `.qa-tmp/a7-config/context/sess-tap-1c3f0d78-7a16-4cff-9f2c-3552968b7abf.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 304 | `.qa-tmp/a7-config/context/sess-tap-1c615e6c-420e-4c7f-8ad2-ccbdc62e7bd2.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 305 | `.qa-tmp/a7-config/context/sess-tap-1d92ac00-16f2-4567-a4e1-6542a484042e.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 306 | `.qa-tmp/a7-config/context/sess-tap-1ddc12a3-edbf-4590-b48c-0a532af6a3b3.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 307 | `.qa-tmp/a7-config/context/sess-tap-1e5dd39a-0d07-4c0b-9665-f285c4d4aa67.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 308 | `.qa-tmp/a7-config/context/sess-tap-20327076-34c6-43ea-b2e4-9023e6e76ab7.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 309 | `.qa-tmp/a7-config/context/sess-tap-2227b1c0-3292-409a-8efa-d28db1174229.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 310 | `.qa-tmp/a7-config/context/sess-tap-22bffba1-d064-4902-a50d-f5bbda3e304a.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 311 | `.qa-tmp/a7-config/context/sess-tap-22f905c4-e06b-47f3-b581-818699601744.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 312 | `.qa-tmp/a7-config/context/sess-tap-23d719f6-cb46-4fee-97f2-478b4e6dcf48.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 313 | `.qa-tmp/a7-config/context/sess-tap-24381a10-baf8-4931-897a-9ae8c7990274.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 314 | `.qa-tmp/a7-config/context/sess-tap-250d7c7b-ec0f-4256-8bc1-ab5b990d5c8f.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 315 | `.qa-tmp/a7-config/context/sess-tap-282168fa-6ca0-4c2a-a571-f05cf7c09884.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 316 | `.qa-tmp/a7-config/context/sess-tap-28d69a7b-cc39-4414-84ef-b053d3ab0e8e.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 317 | `.qa-tmp/a7-config/context/sess-tap-2926bd3e-9df1-4ca2-bd5e-81e59ca23669.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 318 | `.qa-tmp/a7-config/context/sess-tap-2991f8ad-d109-4d68-a475-ab50b61e01c5.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 319 | `.qa-tmp/a7-config/context/sess-tap-29c1a582-9f83-4aa2-8cec-353d6c3aec88.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 320 | `.qa-tmp/a7-config/context/sess-tap-2a88749c-af4f-48db-af66-4c91b27af828.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 321 | `.qa-tmp/a7-config/context/sess-tap-2a91fc55-a872-41ee-ad89-d75f655c5d87.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 322 | `.qa-tmp/a7-config/context/sess-tap-2bd72c03-087b-4570-9bc9-a2b4df34fb98.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 323 | `.qa-tmp/a7-config/context/sess-tap-2cfd7773-928e-49a7-bd3c-5b3bbee40837.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 324 | `.qa-tmp/a7-config/context/sess-tap-2d2eb7d9-c484-4ac6-8468-c70bcc12305d.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 325 | `.qa-tmp/a7-config/context/sess-tap-2d4976ff-f53a-4123-81cd-5133140dcadf.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 326 | `.qa-tmp/a7-config/context/sess-tap-316650ef-37d9-4ab8-9013-039080db7577.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 327 | `.qa-tmp/a7-config/context/sess-tap-31c2986d-00a3-4a3e-9bfe-5a6727434adb.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 328 | `.qa-tmp/a7-config/context/sess-tap-32ec4ca2-a56b-4b34-b244-f2cf17713762.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 329 | `.qa-tmp/a7-config/context/sess-tap-3367d761-f8be-4c02-a0a5-f2d3bb081d7e.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 330 | `.qa-tmp/a7-config/context/sess-tap-358a1547-299a-423a-b150-ae570c79314e.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 331 | `.qa-tmp/a7-config/context/sess-tap-3751c246-60b8-4ec4-86b1-ef41b3a89a7f.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 332 | `.qa-tmp/a7-config/context/sess-tap-38e71acf-1c1c-4a92-b286-1f1bb4fdd665.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 333 | `.qa-tmp/a7-config/context/sess-tap-3a4ccc14-7180-4d53-b601-9695335cdf5d.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 334 | `.qa-tmp/a7-config/context/sess-tap-3cb12a49-e2ec-4e74-a3c1-9892d8ec062a.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 335 | `.qa-tmp/a7-config/context/sess-tap-3ce3a724-de2a-4dbc-b6b4-cf4b4fda929c.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 336 | `.qa-tmp/a7-config/context/sess-tap-3fcded84-00e7-4fed-80e8-5450d9b2b499.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 337 | `.qa-tmp/a7-config/context/sess-tap-41459258-ecc0-4f84-95e6-2965352a2d0c.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 338 | `.qa-tmp/a7-config/context/sess-tap-42d8cfb6-9166-45e7-824b-e66e3f1b5c11.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 339 | `.qa-tmp/a7-config/context/sess-tap-440306e0-9c30-4a59-8583-261250e5f6ab.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 340 | `.qa-tmp/a7-config/context/sess-tap-45611949-b125-40b9-909b-e60e00d39244.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 341 | `.qa-tmp/a7-config/context/sess-tap-45c512a2-54f7-4029-bccb-ed0223164d1f.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 342 | `.qa-tmp/a7-config/context/sess-tap-470edb61-88f2-44af-a23a-bf85726c2473.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 343 | `.qa-tmp/a7-config/context/sess-tap-4a4d8299-bac2-4578-8c7d-fe51e97651e8.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 344 | `.qa-tmp/a7-config/context/sess-tap-4a7a6a2f-57a6-40be-bd94-497988c53bf3.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 345 | `.qa-tmp/a7-config/context/sess-tap-4c0e2979-3c76-4fdc-824c-d8a6863da545.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 346 | `.qa-tmp/a7-config/context/sess-tap-4d41f0cd-df11-4631-ad37-eda110534102.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 347 | `.qa-tmp/a7-config/context/sess-tap-4d54f033-638d-4f9c-9d15-5784d07d0697.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 348 | `.qa-tmp/a7-config/context/sess-tap-4ec843ef-e065-4c85-9b60-431e4c1449e9.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 349 | `.qa-tmp/a7-config/context/sess-tap-4f137a10-5728-4105-a848-feb36e77116b.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 350 | `.qa-tmp/a7-config/context/sess-tap-527addb5-5bed-4ce3-8b2a-93fb9511c24b.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 351 | `.qa-tmp/a7-config/context/sess-tap-532d13fc-c285-4a45-a801-fc5d2c1e1cf8.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 352 | `.qa-tmp/a7-config/context/sess-tap-53dcdf73-cae6-434c-8a92-15f07931816b.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 353 | `.qa-tmp/a7-config/context/sess-tap-54d2fc6b-72af-430c-b064-c3025b5396dd.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 354 | `.qa-tmp/a7-config/context/sess-tap-55045206-0d5f-466c-92e9-d4a06dcfb5c4.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 355 | `.qa-tmp/a7-config/context/sess-tap-59f4303e-07d5-4532-881c-3e51659c1174.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 356 | `.qa-tmp/a7-config/context/sess-tap-5a32f76f-3f86-4ede-bf6e-8c64c53e7c42.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 357 | `.qa-tmp/a7-config/context/sess-tap-601ecc77-9a42-4c7d-85d6-b11911d6e9c7.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 358 | `.qa-tmp/a7-config/context/sess-tap-61f62d28-b5e0-404c-b4d0-3f2c33050da5.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 359 | `.qa-tmp/a7-config/context/sess-tap-621447d6-303e-475a-80ab-a06f0d35ca25.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 360 | `.qa-tmp/a7-config/context/sess-tap-622d6a3e-c14c-48cf-a94e-e96003b5d754.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 361 | `.qa-tmp/a7-config/context/sess-tap-63b55ccb-4afa-48c7-8595-96cafac86f93.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 362 | `.qa-tmp/a7-config/context/sess-tap-64243113-beef-42f0-9c5b-8719202f19fc.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 363 | `.qa-tmp/a7-config/context/sess-tap-64e63990-dc8a-46a1-8022-f261660556cc.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 364 | `.qa-tmp/a7-config/context/sess-tap-64fb2767-be30-4450-b828-374b6faf15e9.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 365 | `.qa-tmp/a7-config/context/sess-tap-6563067c-a9b6-4e7b-8334-b06b67d818ba.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 366 | `.qa-tmp/a7-config/context/sess-tap-65a163a6-8f81-47af-85a2-39d5b6845eb1.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 367 | `.qa-tmp/a7-config/context/sess-tap-65da34cd-df74-4c2a-b3e8-949efd0837e3.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 368 | `.qa-tmp/a7-config/context/sess-tap-65fb1173-3c22-40f3-8100-42eb68fd275f.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 369 | `.qa-tmp/a7-config/context/sess-tap-663dc56c-8811-4da6-886f-ae35bd7aa263.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 370 | `.qa-tmp/a7-config/context/sess-tap-66f0a7f0-7c35-4b58-9303-0fffc1fd6a9a.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 371 | `.qa-tmp/a7-config/context/sess-tap-66f98e33-8d2f-4de6-8d34-35026387d0e3.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 372 | `.qa-tmp/a7-config/context/sess-tap-6baf79f1-cb67-400d-bead-d9d653a9f7b9.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 373 | `.qa-tmp/a7-config/context/sess-tap-6e78873a-a399-45f1-8817-2316704978f7.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 374 | `.qa-tmp/a7-config/context/sess-tap-70a9e22b-d63d-414d-9a8d-ae10eae217c7.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 375 | `.qa-tmp/a7-config/context/sess-tap-718a6bbe-8aa8-4146-b341-038a38ade9af.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 376 | `.qa-tmp/a7-config/context/sess-tap-7293778e-e60c-4e23-b67c-59dc79f9b2be.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 377 | `.qa-tmp/a7-config/context/sess-tap-7400861a-cac9-4820-a822-6119931b16bc.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 378 | `.qa-tmp/a7-config/context/sess-tap-78216881-ab80-48b1-a45c-b7065369385f.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 379 | `.qa-tmp/a7-config/context/sess-tap-78813991-0678-4db8-8bad-cb00ded77be1.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 380 | `.qa-tmp/a7-config/context/sess-tap-78a2fbb9-d6c8-4d5c-a9a5-e174f0159d05.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 381 | `.qa-tmp/a7-config/context/sess-tap-790a9119-0f54-4f7e-b4fa-871ffd81f70e.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 382 | `.qa-tmp/a7-config/context/sess-tap-7987ccbd-5eb4-4d3d-9722-0eb2dfbfb6e5.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 383 | `.qa-tmp/a7-config/context/sess-tap-7a29c6f6-6692-460c-8727-941c6b6a8a69.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 384 | `.qa-tmp/a7-config/context/sess-tap-7a91af75-619f-41fa-9ced-edee78d17288.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 385 | `.qa-tmp/a7-config/context/sess-tap-7c3ac766-1498-4689-a4ee-b6c319c5da76.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 386 | `.qa-tmp/a7-config/context/sess-tap-7e3ac5e2-30c4-4133-858e-063ef37aafe3.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 387 | `.qa-tmp/a7-config/context/sess-tap-7ec2c910-379b-4092-9d06-b27dab1ef001.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 388 | `.qa-tmp/a7-config/context/sess-tap-7fb79acd-3ee6-4ea8-8f91-f29b8cbc824f.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 389 | `.qa-tmp/a7-config/context/sess-tap-7fe3f1d5-8a48-4fe8-9e62-2751bb51efaf.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 390 | `.qa-tmp/a7-config/context/sess-tap-80c9fd14-a234-439d-8993-8cb48219c084.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 391 | `.qa-tmp/a7-config/context/sess-tap-819fcb9a-2f11-4959-81cb-c3038be97b17.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 392 | `.qa-tmp/a7-config/context/sess-tap-82c7b269-548d-46dc-a4ae-a8f0b3e500f4.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 393 | `.qa-tmp/a7-config/context/sess-tap-82d198e1-634c-4d0d-9bbe-9b64428434af.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 394 | `.qa-tmp/a7-config/context/sess-tap-8382ebc3-84bd-4db3-9de4-2b10b1fb17c6.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 395 | `.qa-tmp/a7-config/context/sess-tap-84348234-6de1-4dd1-8f38-00b60b54fb83.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 396 | `.qa-tmp/a7-config/context/sess-tap-872986d2-dcee-49d1-a126-6e4ee0110e7e.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 397 | `.qa-tmp/a7-config/context/sess-tap-87fa1e3e-65e0-4bc0-89b3-0b4698aeffae.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 398 | `.qa-tmp/a7-config/context/sess-tap-89cc07b4-7ab5-4625-b143-a58e396d238a.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 399 | `.qa-tmp/a7-config/context/sess-tap-8a4e08e4-12ae-4a75-8a55-b8784d7cbe41.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 400 | `.qa-tmp/a7-config/context/sess-tap-8c206df9-06c9-4c57-a675-eeafa57abb57.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 401 | `.qa-tmp/a7-config/context/sess-tap-8d89d464-feed-4bf6-b051-3faffe791f27.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 402 | `.qa-tmp/a7-config/context/sess-tap-8f7ca837-3ae1-4bbc-ae43-bab4a0983b41.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 403 | `.qa-tmp/a7-config/context/sess-tap-90468a82-818d-4762-a3c7-3ab934e254df.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 404 | `.qa-tmp/a7-config/context/sess-tap-922b5f26-9793-448c-8e2d-7bcc6c4fcb97.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 405 | `.qa-tmp/a7-config/context/sess-tap-933ccb6b-0c8a-48d0-873b-41371d6be289.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 406 | `.qa-tmp/a7-config/context/sess-tap-935c3b16-3dc7-4388-8b91-28966b4bdf0b.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 407 | `.qa-tmp/a7-config/context/sess-tap-95e9a31c-4094-4c3d-8e32-33a5fa6c3347.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 408 | `.qa-tmp/a7-config/context/sess-tap-99f45bfa-e4d8-4625-8fc1-2ed2cdf06fbb.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 409 | `.qa-tmp/a7-config/context/sess-tap-9ef13ee6-e3df-4445-a77d-7fb38135943e.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 410 | `.qa-tmp/a7-config/context/sess-tap-a13f9fc5-9ef2-4794-a10b-c11f091f8b86.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 411 | `.qa-tmp/a7-config/context/sess-tap-a1e5273d-dbfa-456b-a45f-ec36ebcb36ee.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 412 | `.qa-tmp/a7-config/context/sess-tap-a1fb060a-0a1b-4771-84b4-fbf06fd1584e.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 413 | `.qa-tmp/a7-config/context/sess-tap-a291e3bf-e4f6-418b-8f15-05ea7448fbf8.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 414 | `.qa-tmp/a7-config/context/sess-tap-a3acc97f-9c62-42cd-be5d-f132fcf549a2.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 415 | `.qa-tmp/a7-config/context/sess-tap-a4e7f785-e7f9-4a0e-8ab2-4263739238c6.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 416 | `.qa-tmp/a7-config/context/sess-tap-a5030306-0a91-47cd-8e4d-2d07d55a6c87.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 417 | `.qa-tmp/a7-config/context/sess-tap-a9c4d057-3332-434a-a371-8b1123a90bda.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 418 | `.qa-tmp/a7-config/context/sess-tap-ab51eb10-3cd8-4310-be7f-3e15f442e436.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 419 | `.qa-tmp/a7-config/context/sess-tap-b05002b9-c6a2-4d7e-b151-39d5fc89fe31.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 420 | `.qa-tmp/a7-config/context/sess-tap-b0f9a29f-00bf-4118-965f-218af5b70a54.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 421 | `.qa-tmp/a7-config/context/sess-tap-b3c94555-dadf-40f4-8663-53964b268f8e.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 422 | `.qa-tmp/a7-config/context/sess-tap-b502ba54-94af-4b1c-8e39-7a8354e6235c.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 423 | `.qa-tmp/a7-config/context/sess-tap-b6c0beaf-a37b-4307-8abf-aea2015bfd26.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 424 | `.qa-tmp/a7-config/context/sess-tap-b6dfc6a7-6b50-4cca-b438-7693649384cf.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 425 | `.qa-tmp/a7-config/context/sess-tap-b7cf7458-362c-4bbd-9dbe-1650131aece7.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 426 | `.qa-tmp/a7-config/context/sess-tap-b7f20e0d-2178-44e0-838a-7d2452f49b18.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 427 | `.qa-tmp/a7-config/context/sess-tap-b993e768-6dc5-4dbe-9d2f-89488dda5729.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 428 | `.qa-tmp/a7-config/context/sess-tap-baa01ce5-505c-4f3b-a243-a473e5ba46fa.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 429 | `.qa-tmp/a7-config/context/sess-tap-baa2eac0-8108-4448-809d-2b0d5ebf78d1.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 430 | `.qa-tmp/a7-config/context/sess-tap-baeaaf4a-33d7-4386-bbfa-1f1abd77c2f9.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 431 | `.qa-tmp/a7-config/context/sess-tap-bb51a549-db85-48fe-9787-5dde513b276d.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 432 | `.qa-tmp/a7-config/context/sess-tap-bcd69ed6-8d31-4682-ba20-775f35f8b78f.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 433 | `.qa-tmp/a7-config/context/sess-tap-bdb48849-b669-4acb-9be2-704a5d3e5470.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 434 | `.qa-tmp/a7-config/context/sess-tap-bf5c445b-dd59-4dd9-98ab-dedc6352d3a6.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 435 | `.qa-tmp/a7-config/context/sess-tap-c010d14c-d96e-4d3e-9a07-779dac8bf704.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 436 | `.qa-tmp/a7-config/context/sess-tap-c067f5ef-4665-4c3b-9fa8-d5eeeb7f8aea.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 437 | `.qa-tmp/a7-config/context/sess-tap-c087c2da-8a4b-42f4-896a-128d1945e35c.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 438 | `.qa-tmp/a7-config/context/sess-tap-c0fd37b9-521e-45ea-b83f-c7add1755c0f.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 439 | `.qa-tmp/a7-config/context/sess-tap-c1b2ecab-454b-4636-a97f-ae730506eda6.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 440 | `.qa-tmp/a7-config/context/sess-tap-c1c5222a-8f9c-4eae-83d2-c71b7fb49473.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 441 | `.qa-tmp/a7-config/context/sess-tap-c26d95ea-0a58-47c4-b025-b0d115440c21.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 442 | `.qa-tmp/a7-config/context/sess-tap-c270715a-360c-41d4-b4d0-ea51c443b800.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 443 | `.qa-tmp/a7-config/context/sess-tap-c2788a90-e732-4d37-9332-3d5fd1b69389.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 444 | `.qa-tmp/a7-config/context/sess-tap-c2b75345-3a00-4312-a55d-90b2c83cdc02.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 445 | `.qa-tmp/a7-config/context/sess-tap-c44a7fa1-937a-4bec-a91f-d5b7090571b4.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 446 | `.qa-tmp/a7-config/context/sess-tap-c47d71de-bff1-4e77-bde8-d4f365cb0f6a.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 447 | `.qa-tmp/a7-config/context/sess-tap-c6e4d64f-1c67-4427-a459-7c28f35cea98.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 448 | `.qa-tmp/a7-config/context/sess-tap-c6f4b1ac-10fc-4444-8ab0-dafff7828ecd.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 449 | `.qa-tmp/a7-config/context/sess-tap-c880a08c-ec64-486d-b62f-f5b4c2a501ee.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 450 | `.qa-tmp/a7-config/context/sess-tap-c9d8fa25-9d4b-4756-ae4a-7e131575ce1a.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 451 | `.qa-tmp/a7-config/context/sess-tap-cd4486d4-c4f0-45f9-b2e2-45f07a62a8b9.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 452 | `.qa-tmp/a7-config/context/sess-tap-ce6886ce-0d5f-4201-8500-e96bc55206f5.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 453 | `.qa-tmp/a7-config/context/sess-tap-cecb8a24-54b1-498c-a678-3c580207e3ce.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 454 | `.qa-tmp/a7-config/context/sess-tap-cf0f7233-00c4-45e1-b758-dfff9b62e7c9.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 455 | `.qa-tmp/a7-config/context/sess-tap-cf6915e3-0410-474a-9cd4-1ea184f37861.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 456 | `.qa-tmp/a7-config/context/sess-tap-d0907083-c214-45b4-b980-0fd82185c385.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 457 | `.qa-tmp/a7-config/context/sess-tap-d12d9a3c-70b7-4101-84c9-33fe4c69dbf3.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 458 | `.qa-tmp/a7-config/context/sess-tap-d2f4bf53-f441-4539-9a28-4414e84239e9.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 459 | `.qa-tmp/a7-config/context/sess-tap-d39fc513-27c3-486f-bacd-12e3ee53bffc.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 460 | `.qa-tmp/a7-config/context/sess-tap-d5812e25-14c4-4357-ab28-d52cb8acf8ab.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 461 | `.qa-tmp/a7-config/context/sess-tap-d87b5543-4a04-4ed4-99bd-8bf284ab9a84.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 462 | `.qa-tmp/a7-config/context/sess-tap-d8c0463a-0af5-4f5b-b4cd-6954bfbd43e5.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 463 | `.qa-tmp/a7-config/context/sess-tap-dae44589-83bc-43ec-aaa8-63162ec3f832.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 464 | `.qa-tmp/a7-config/context/sess-tap-db743d9b-5586-4262-a702-31d5c5ec61ee.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 465 | `.qa-tmp/a7-config/context/sess-tap-dc69f762-8069-410c-aa8a-09b8d58748bc.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 466 | `.qa-tmp/a7-config/context/sess-tap-de2947bf-26cd-4a17-a2f5-b8ce9ffa05ad.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 467 | `.qa-tmp/a7-config/context/sess-tap-e10fd572-339d-45eb-853d-912e76861f1c.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 468 | `.qa-tmp/a7-config/context/sess-tap-e2b538c5-aca1-49f1-8843-be2fb2273fe9.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 469 | `.qa-tmp/a7-config/context/sess-tap-e339f275-04da-40f9-a886-2401721dad45.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 470 | `.qa-tmp/a7-config/context/sess-tap-e4813bec-a274-4758-8896-00949f837b76.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 471 | `.qa-tmp/a7-config/context/sess-tap-e4eb9ada-f700-4cfb-ba53-b27678d42ed3.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 472 | `.qa-tmp/a7-config/context/sess-tap-e4f0fcc1-55cf-4403-b434-525b4c840f26.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 473 | `.qa-tmp/a7-config/context/sess-tap-e514aa32-158d-44cf-b77d-6a2569bf2b94.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 474 | `.qa-tmp/a7-config/context/sess-tap-e5f3b9da-7c8b-43ba-add0-a834fd9ef566.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 475 | `.qa-tmp/a7-config/context/sess-tap-e70b334a-902c-41cb-81f4-3aeba9831658.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 476 | `.qa-tmp/a7-config/context/sess-tap-e81aeb1f-086d-4ab1-8c81-071fb631c63a.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 477 | `.qa-tmp/a7-config/context/sess-tap-e8456bbe-e6b1-479a-8594-9ca457f6b190.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 478 | `.qa-tmp/a7-config/context/sess-tap-e89dd9e8-caa9-451e-9e6d-b0793a348411.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 479 | `.qa-tmp/a7-config/context/sess-tap-e908cb09-5e65-4186-ac29-80dda128d285.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 480 | `.qa-tmp/a7-config/context/sess-tap-e98302bb-390d-4afd-bbe2-352cf03d287a.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 481 | `.qa-tmp/a7-config/context/sess-tap-ea1a9e40-be2e-4a98-8a4b-81c2d7774d93.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 482 | `.qa-tmp/a7-config/context/sess-tap-eadbc89c-93f4-40e6-b0a5-500a1c58053d.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 483 | `.qa-tmp/a7-config/context/sess-tap-eb0d91c1-4b8f-4dc6-abb9-48ce1aa1c74a.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 484 | `.qa-tmp/a7-config/context/sess-tap-eb2772d0-dc08-463b-8d30-68ac621a0ee7.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 485 | `.qa-tmp/a7-config/context/sess-tap-ebc1473f-a8e4-429e-9b5a-be88218af07f.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 486 | `.qa-tmp/a7-config/context/sess-tap-ee7b5d9b-d8f4-4b58-8541-ac8350481cf7.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 487 | `.qa-tmp/a7-config/context/sess-tap-f194780d-9ed2-40c8-a031-ece290ee02c1.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 488 | `.qa-tmp/a7-config/context/sess-tap-f1d18671-5209-412a-a9bb-1854eb20b68b.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 489 | `.qa-tmp/a7-config/context/sess-tap-f1d88e5a-099f-4a51-aaae-eba064704ebb.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 490 | `.qa-tmp/a7-config/context/sess-tap-f250d3af-ab44-4365-861a-525e0b722680.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 491 | `.qa-tmp/a7-config/context/sess-tap-f26648a7-c643-4f9b-b1bd-d86bf9450de6.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 492 | `.qa-tmp/a7-config/context/sess-tap-f2ec7a0c-23cd-4087-87ca-3e99784aae9b.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 493 | `.qa-tmp/a7-config/context/sess-tap-f5c5f42e-f12d-40d3-b863-85d7e4ee661c.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 494 | `.qa-tmp/a7-config/context/sess-tap-f79f2cba-d263-40fb-9f13-1fe451df0cd2.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 495 | `.qa-tmp/a7-config/context/sess-tap-f7c6c364-06fb-4583-a164-9ef4272393a3.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 496 | `.qa-tmp/a7-config/context/sess-tap-f8dd75e7-6e61-456d-aa29-e6b767f3952b.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 497 | `.qa-tmp/a7-config/context/sess-tap-f925968a-4663-4815-829e-ca8ef82326a9.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 498 | `.qa-tmp/a7-config/context/sess-tap-f935f6e2-9a0b-4ccd-9ac3-c7be8238b2dc.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 499 | `.qa-tmp/a7-config/context/sess-tap-f98134f7-da75-465d-85d4-63f2193c1046.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 500 | `.qa-tmp/a7-config/context/sess-tap-fa520269-3430-4da7-a3ad-ee45c68c5986.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 501 | `.qa-tmp/a7-config/context/sess-tap-fec14aad-06df-492d-9270-5da480614cf2.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 502 | `.qa-tmp/a7-config/context/sess-tap-ffa65890-3ab5-4020-ae2d-eb76b88c531b.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 503 | `.qa-tmp/a7-config/context/sk-FAKE-LEAK-CANARY-9f8e7d6c.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 504 | `.qa-tmp/a7-config/context/smoke.1786974432739.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 505 | `.qa-tmp/a7-config/context/smoke.1787595995804.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 506 | `.qa-tmp/a7-config/context/snapshots/agent_main_webchat_zewciiep/cmp-97e3754e-f428-493d-b2e4-0f4e3bc78357.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 507 | `.qa-tmp/a7-config/context/snapshots/b2-smoke/cmp-ab48aeba-cb9f-4a35-b039-ccedc85b6726.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 508 | `.qa-tmp/a7-config/context/task-ai-news-2.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 509 | `.qa-tmp/a7-config/context/task-ai-news.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 510 | `.qa-tmp/a7-config/context/task-file-test.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 511 | `.qa-tmp/a7-config/context/task-fps.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 512 | `.qa-tmp/a7-config/context/task-news-3.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 513 | `.qa-tmp/a7-config/context/task-news-4.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 514 | `.qa-tmp/a7-config/context/trav-bloom-1791471828.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 515 | `.qa-tmp/a7-config/context/trav-complex-1791471830.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 516 | `.qa-tmp/a7-config/context/trav-plan-1791471829.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 517 | `.qa-tmp/a7-config/context/traverse-agent-1791444931.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 518 | `.qa-tmp/a7-config/context/traverse-bloom-1791444932.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 519 | `.qa-tmp/a7-config/context/traverse-omni-transcend-1791444937.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 520 | `.qa-tmp/a7-config/context/traverse-plan-1791444934.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 521 | `.qa-tmp/a7-config/context/tv-plan-1791445003.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 522 | `.qa-tmp/a7-config/context/v5b-1791522698.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 523 | `.qa-tmp/a7-config/context/verify-xlsx-1791472809.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 524 | `.qa-tmp/a7-config/context/ws.0537a57e-6c90-4faf-b296-e549fda533b9.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 525 | `.qa-tmp/a7-config/context/ws.1571727b-6d2e-4796-a95d-b7da43b135b8.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 526 | `.qa-tmp/a7-config/context/ws.1fba7c67-d9e0-4f74-9b5b-5b1c06296a6a.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 527 | `.qa-tmp/a7-config/context/ws.255e5e94-fbec-43ae-99b8-2783441b4940.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 528 | `.qa-tmp/a7-config/context/ws.2b2694fe-4905-4d2e-a406-d219b2036e10.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 529 | `.qa-tmp/a7-config/context/ws.354dbf31-f865-4309-9e96-735695cbe3fd.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 530 | `.qa-tmp/a7-config/context/ws.43dd20ca-7eee-49e1-be13-5c48ffdbb913.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 531 | `.qa-tmp/a7-config/context/ws.5f0bd250-68ac-4242-ba81-2dd491053995.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 532 | `.qa-tmp/a7-config/context/ws.611426c6-4d83-4169-90c9-f699cd0ea067.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 533 | `.qa-tmp/a7-config/context/ws.6967ac32-064a-4c63-9533-0374dfa581f6.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 534 | `.qa-tmp/a7-config/context/ws.6c59aec8-fd68-4287-963d-7fae1b319a34.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 535 | `.qa-tmp/a7-config/context/ws.8bb70c40-c324-44e5-ac91-15957c7653a5.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 536 | `.qa-tmp/a7-config/context/ws.8c3f1f19-2150-4b37-b7cb-309d1163d3c1.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 537 | `.qa-tmp/a7-config/context/ws.9046bb42-4e47-44cd-abd7-10851bec1679.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 538 | `.qa-tmp/a7-config/context/ws.9202010e-3327-47a5-bcc6-c3397442518d.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 539 | `.qa-tmp/a7-config/context/ws.96a53fb8-494f-46be-9a02-fca430dfabf5.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 540 | `.qa-tmp/a7-config/context/ws.99dd7783-f02f-4841-9fd9-5ef1acb9fdee.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 541 | `.qa-tmp/a7-config/context/ws.9c89acd5-aaf2-48ec-8369-76975e00a3cf.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 542 | `.qa-tmp/a7-config/context/ws.abd6ab3d-9c16-40d2-8694-80867961aaba.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 543 | `.qa-tmp/a7-config/context/ws.auto_decompose.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 544 | `.qa-tmp/a7-config/context/ws.b636808b-a96c-4aff-926f-fea79d817d67.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 545 | `.qa-tmp/a7-config/context/ws.badge.check.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 546 | `.qa-tmp/a7-config/context/ws.cancel-1792799571661.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 547 | `.qa-tmp/a7-config/context/ws.cap.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 548 | `.qa-tmp/a7-config/context/ws.chat_test.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 549 | `.qa-tmp/a7-config/context/ws.cx2.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 550 | `.qa-tmp/a7-config/context/ws.cx3.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 551 | `.qa-tmp/a7-config/context/ws.d4ecbcd8-5835-430f-95fc-bc38b68ea465.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 552 | `.qa-tmp/a7-config/context/ws.dab3116e-1532-4126-90b2-1c69dbf5cfa9.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 553 | `.qa-tmp/a7-config/context/ws.dg1.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 554 | `.qa-tmp/a7-config/context/ws.diag3.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 555 | `.qa-tmp/a7-config/context/ws.diag4.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 556 | `.qa-tmp/a7-config/context/ws.e2e-1792752436935.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 557 | `.qa-tmp/a7-config/context/ws.e2e-1792752858607.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 558 | `.qa-tmp/a7-config/context/ws.e2e-1792753250416.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 559 | `.qa-tmp/a7-config/context/ws.e2e1.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 560 | `.qa-tmp/a7-config/context/ws.err-1792762186106.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 561 | `.qa-tmp/a7-config/context/ws.f82aa4ec-226a-4965-8974-6e0f252468f2.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 562 | `.qa-tmp/a7-config/context/ws.ff8210b1-c9cc-477e-b2db-65edcb11a7a1.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 563 | `.qa-tmp/a7-config/context/ws.final.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 564 | `.qa-tmp/a7-config/context/ws.g1.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 565 | `.qa-tmp/a7-config/context/ws.g2.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 566 | `.qa-tmp/a7-config/context/ws.g3.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 567 | `.qa-tmp/a7-config/context/ws.g4.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 568 | `.qa-tmp/a7-config/context/ws.g5.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 569 | `.qa-tmp/a7-config/context/ws.g6.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 570 | `.qa-tmp/a7-config/context/ws.hb_test.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 571 | `.qa-tmp/a7-config/context/ws.inject.control.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 572 | `.qa-tmp/a7-config/context/ws.inject.diag.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 573 | `.qa-tmp/a7-config/context/ws.inject.final.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 574 | `.qa-tmp/a7-config/context/ws.inject.locate.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 575 | `.qa-tmp/a7-config/context/ws.inject.single.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 576 | `.qa-tmp/a7-config/context/ws.inject.two-part.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 577 | `.qa-tmp/a7-config/context/ws.inject.v2.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 578 | `.qa-tmp/a7-config/context/ws.inject.v3.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 579 | `.qa-tmp/a7-config/context/ws.inject.v4.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 580 | `.qa-tmp/a7-config/context/ws.mode.agent.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 581 | `.qa-tmp/a7-config/context/ws.mode.bloom.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 582 | `.qa-tmp/a7-config/context/ws.mode.plan.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 583 | `.qa-tmp/a7-config/context/ws.model.probe.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 584 | `.qa-tmp/a7-config/context/ws.no_key.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 585 | `.qa-tmp/a7-config/context/ws.probe.fix.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 586 | `.qa-tmp/a7-config/context/ws.probe.fix2.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 587 | `.qa-tmp/a7-config/context/ws.prog.diag.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 588 | `.qa-tmp/a7-config/context/ws.prog.diag2.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 589 | `.qa-tmp/a7-config/context/ws.prog.diag3.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 590 | `.qa-tmp/a7-config/context/ws.prog.diag4.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 591 | `.qa-tmp/a7-config/context/ws.prog.v6.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 592 | `.qa-tmp/a7-config/context/ws.replay.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 593 | `.qa-tmp/a7-config/context/ws.search.qa.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 594 | `.qa-tmp/a7-config/context/ws.simple.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 595 | `.qa-tmp/a7-config/context/ws.smoke.keycheck.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 596 | `.qa-tmp/a7-config/context/ws.steer.e2e.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 597 | `.qa-tmp/a7-config/context/ws.test.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 598 | `.qa-tmp/a7-config/context/ws.thinking.e2e.1792902435850.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 599 | `.qa-tmp/a7-config/context/ws.token-1792756463878.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 600 | `.qa-tmp/a7-config/context/ws.token-1792757045074.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 601 | `.qa-tmp/a7-config/context/ws.v33.final.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 602 | `.qa-tmp/a7-config/context/ws.verify-1792795934128.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 603 | `.qa-tmp/a7-config/context/ws.verify-1792796126982.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 604 | `.qa-tmp/a7-config/context/ws.verify-1792796139066.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 605 | `.qa-tmp/a7-config/context/ws.verify-1792796474325.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 606 | `.qa-tmp/a7-config/context/ws.verify.memoryeffort.1792908108118.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 607 | `.qa-tmp/a7-config/context/ws.verify.memoryeffort.1792909417454.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 608 | `.qa-tmp/a7-config/context/ws.verify.memoryeffort.1792909429228.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 609 | `.qa-tmp/a7-config/context/ws.verify.memoryeffort.1792913562952.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 610 | `.qa-tmp/a7-config/context/ws.verify.memoryeffort.1792913720626.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 611 | `.qa-tmp/a7-config/context/ws.verify.memoryeffort.1792913773254.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 612 | `.qa-tmp/a7-config/context/ws.verify.memoryeffort.1792913812167.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 613 | `.qa-tmp/a7-config/context/ws.verify.memoryeffort.1792914434510.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 614 | `.qa-tmp/a7-config/context/ws.verify.memoryeffort.1792914469893.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 615 | `.qa-tmp/a7-config/context/ws.verify.memoryeffort.1792914829482.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 616 | `.qa-tmp/a7-config/context/ws.verify.real.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 617 | `.qa-tmp/a7-config/elevated-mode.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 618 | `.qa-tmp/a7-config/usage.db-shm` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 619 | `.qa-tmp/a7-config/usage.db-wal` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 620 | `.qa-tmp/add-diag-i18n.py` | QA/测试临时运行产物：Python 脚本/测试。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 621 | `.qa-tmp/cleanup_batch1.ps1` | QA/测试临时运行产物：PowerShell 脚本。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 622 | `.qa-tmp/cleanup_batch2.ps1` | QA/测试临时运行产物：PowerShell 脚本。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 623 | `.qa-tmp/diag-config/config.yaml` | QA/测试临时运行产物：YAML 配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 624 | `.qa-tmp/diag-data/diagnostics/marguerite-diagnostics-20261102-075854.tar` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 625 | `.qa-tmp/diag-export.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 626 | `.qa-tmp/diff-methods.txt` | QA/测试临时运行产物：文本数据/证据。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 627 | `.qa-tmp/diff-protocol.txt` | QA/测试临时运行产物：文本数据/证据。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 628 | `.qa-tmp/diff-removed-mods.txt` | QA/测试临时运行产物：文本数据/证据。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 629 | `.qa-tmp/diff-stat.txt` | QA/测试临时运行产物：文本数据/证据。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 630 | `.qa-tmp/diffstat-final.txt` | QA/测试临时运行产物：文本数据/证据。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 631 | `.qa-tmp/doctor_owner_probe.py` | QA/测试临时运行产物：Python 脚本/测试。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 632 | `.qa-tmp/gateway-idle/marguerite-core.exe` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 633 | `.qa-tmp/git-status.txt` | QA/测试临时运行产物：文本数据/证据。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 634 | `.qa-tmp/idle-config/config.yaml` | QA/测试临时运行产物：YAML 配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 635 | `.qa-tmp/idle-config/elevated-mode.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 636 | `.qa-tmp/idle-config/usage.db-shm` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 637 | `.qa-tmp/idle-config/usage.db-wal` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 638 | `.qa-tmp/idle-data/agents.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 639 | `.qa-tmp/idle-data/audit.db-shm` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 640 | `.qa-tmp/idle-data/audit.db-wal` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 641 | `.qa-tmp/idle-data/gateway-token` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 642 | `.qa-tmp/idle-data/harness.db-shm` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 643 | `.qa-tmp/idle-data/harness.db-wal` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 644 | `.qa-tmp/idle-data/pyengine-home/default/cache/skills_snapshot.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 645 | `.qa-tmp/idle-data/pyengine-home/default/state/agents/main/memory.db-shm` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 646 | `.qa-tmp/idle-data/pyengine-home/default/state/agents/main/memory.db-wal` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 647 | `.qa-tmp/idle-data/pyengine-home/default/state/approval_queue.sqlite-shm` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 648 | `.qa-tmp/idle-data/pyengine-home/default/state/approval_queue.sqlite-wal` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 649 | `.qa-tmp/idle-data/pyengine-home/default/state/gateway.pid` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 650 | `.qa-tmp/idle-data/pyengine-home/default/state/gateway.pid.lock` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 651 | `.qa-tmp/idle-data/pyengine-home/default/state/install_telemetry.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 652 | `.qa-tmp/idle-data/pyengine-home/default/state/scheduler.db-shm` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 653 | `.qa-tmp/idle-data/pyengine-home/default/state/scheduler.db-wal` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 654 | `.qa-tmp/idle-data/pyengine-home/default/state/sessions.db-shm` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 655 | `.qa-tmp/idle-data/pyengine-home/default/state/sessions.db-wal` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 656 | `.qa-tmp/idle-data/pyengine-home/default/state/update_check.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 657 | `.qa-tmp/idle-data/pyengine-home/default/workspace/.opensquilla/workspace-state.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 658 | `.qa-tmp/idle-data/pyengine-home/default/workspace/AGENTS.md` | QA/测试临时运行产物：Markdown 文档。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 659 | `.qa-tmp/idle-data/pyengine-home/default/workspace/BOOTSTRAP.md` | QA/测试临时运行产物：Markdown 文档。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 660 | `.qa-tmp/idle-data/pyengine-home/default/workspace/HEARTBEAT.md` | QA/测试临时运行产物：Markdown 文档。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 661 | `.qa-tmp/idle-data/pyengine-home/default/workspace/IDENTITY.md` | QA/测试临时运行产物：Markdown 文档。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 662 | `.qa-tmp/idle-data/pyengine-home/default/workspace/MEMORY.md` | QA/测试临时运行产物：Markdown 文档。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 663 | `.qa-tmp/idle-data/pyengine-home/default/workspace/SOUL.md` | QA/测试临时运行产物：Markdown 文档。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 664 | `.qa-tmp/idle-data/pyengine-home/default/workspace/TOOLS.md` | QA/测试临时运行产物：Markdown 文档。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 665 | `.qa-tmp/idle-data/pyengine-home/default/workspace/USER.md` | QA/测试临时运行产物：Markdown 文档。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 666 | `.qa-tmp/idle-data/pyengine-home/default/workspace/memory/.raw_fallbacks/.migrated` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 667 | `.qa-tmp/idle-data/pyengine-home/gateway-token` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 668 | `.qa-tmp/idle-data/sidecar.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 669 | `.qa-tmp/idle-data/swarm_config.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 670 | `.qa-tmp/idle-data/team_compositions.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 671 | `.qa-tmp/layers-evidence.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 672 | `.qa-tmp/ledger-cli/config/config.yaml` | QA/测试临时运行产物：YAML 配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 673 | `.qa-tmp/ledger-rpc/config/config.yaml` | QA/测试临时运行产物：YAML 配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 674 | `.qa-tmp/ledger-rpc/config/tool-ledger.db-shm` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 675 | `.qa-tmp/ledger-rpc/config/tool-ledger.db-wal` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 676 | `.qa-tmp/ledger-rpc/config/usage.db-shm` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 677 | `.qa-tmp/ledger-rpc/config/usage.db-wal` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 678 | `.qa-tmp/ledger-rpc/data/gateway-token` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 679 | `.qa-tmp/ledger-rpc/data/pyengine-home/default/state/agents/main/memory.db-shm` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 680 | `.qa-tmp/ledger-rpc/data/pyengine-home/default/state/agents/main/memory.db-wal` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 681 | `.qa-tmp/ledger-rpc/data/pyengine-home/default/state/approval_queue.sqlite-shm` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 682 | `.qa-tmp/ledger-rpc/data/pyengine-home/default/state/approval_queue.sqlite-wal` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 683 | `.qa-tmp/ledger-rpc/data/pyengine-home/default/state/gateway.pid` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 684 | `.qa-tmp/ledger-rpc/data/pyengine-home/default/state/gateway.pid.lock` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 685 | `.qa-tmp/ledger-rpc/data/pyengine-home/default/state/install_telemetry.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 686 | `.qa-tmp/ledger-rpc/data/pyengine-home/default/state/scheduler.db-shm` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 687 | `.qa-tmp/ledger-rpc/data/pyengine-home/default/state/scheduler.db-wal` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 688 | `.qa-tmp/ledger-rpc/data/pyengine-home/default/state/sessions.db-shm` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 689 | `.qa-tmp/ledger-rpc/data/pyengine-home/default/state/sessions.db-wal` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 690 | `.qa-tmp/ledger-rpc/data/pyengine-home/default/state/update_check.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 691 | `.qa-tmp/ledger-rpc/data/pyengine-home/default/workspace/.opensquilla/workspace-state.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 692 | `.qa-tmp/ledger-rpc/data/pyengine-home/default/workspace/AGENTS.md` | QA/测试临时运行产物：Markdown 文档。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 693 | `.qa-tmp/ledger-rpc/data/pyengine-home/default/workspace/BOOTSTRAP.md` | QA/测试临时运行产物：Markdown 文档。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 694 | `.qa-tmp/ledger-rpc/data/pyengine-home/default/workspace/HEARTBEAT.md` | QA/测试临时运行产物：Markdown 文档。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 695 | `.qa-tmp/ledger-rpc/data/pyengine-home/default/workspace/IDENTITY.md` | QA/测试临时运行产物：Markdown 文档。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 696 | `.qa-tmp/ledger-rpc/data/pyengine-home/default/workspace/MEMORY.md` | QA/测试临时运行产物：Markdown 文档。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 697 | `.qa-tmp/ledger-rpc/data/pyengine-home/default/workspace/SOUL.md` | QA/测试临时运行产物：Markdown 文档。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 698 | `.qa-tmp/ledger-rpc/data/pyengine-home/default/workspace/TOOLS.md` | QA/测试临时运行产物：Markdown 文档。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 699 | `.qa-tmp/ledger-rpc/data/pyengine-home/default/workspace/USER.md` | QA/测试临时运行产物：Markdown 文档。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 700 | `.qa-tmp/ledger-rpc/data/pyengine-home/default/workspace/memory/.raw_fallbacks/.migrated` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 701 | `.qa-tmp/ledger-rpc/data/pyengine-home/gateway-token` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 702 | `.qa-tmp/ledger-rpc/data/sidecar.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 703 | `.qa-tmp/ledger-rpc/data2/gateway-token` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 704 | `.qa-tmp/ledger-rpc/data2/pyengine-home/default/state/agents/main/memory.db-shm` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 705 | `.qa-tmp/ledger-rpc/data2/pyengine-home/default/state/agents/main/memory.db-wal` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 706 | `.qa-tmp/ledger-rpc/data2/pyengine-home/default/state/approval_queue.sqlite-shm` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 707 | `.qa-tmp/ledger-rpc/data2/pyengine-home/default/state/approval_queue.sqlite-wal` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 708 | `.qa-tmp/ledger-rpc/data2/pyengine-home/default/state/gateway.pid` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 709 | `.qa-tmp/ledger-rpc/data2/pyengine-home/default/state/gateway.pid.lock` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 710 | `.qa-tmp/ledger-rpc/data2/pyengine-home/default/state/install_telemetry.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 711 | `.qa-tmp/ledger-rpc/data2/pyengine-home/default/state/scheduler.db-shm` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 712 | `.qa-tmp/ledger-rpc/data2/pyengine-home/default/state/scheduler.db-wal` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 713 | `.qa-tmp/ledger-rpc/data2/pyengine-home/default/state/sessions.db-shm` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 714 | `.qa-tmp/ledger-rpc/data2/pyengine-home/default/state/sessions.db-wal` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 715 | `.qa-tmp/ledger-rpc/data2/pyengine-home/default/state/update_check.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 716 | `.qa-tmp/ledger-rpc/data2/pyengine-home/default/workspace/.opensquilla/workspace-state.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 717 | `.qa-tmp/ledger-rpc/data2/pyengine-home/default/workspace/AGENTS.md` | QA/测试临时运行产物：Markdown 文档。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 718 | `.qa-tmp/ledger-rpc/data2/pyengine-home/default/workspace/BOOTSTRAP.md` | QA/测试临时运行产物：Markdown 文档。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 719 | `.qa-tmp/ledger-rpc/data2/pyengine-home/default/workspace/HEARTBEAT.md` | QA/测试临时运行产物：Markdown 文档。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 720 | `.qa-tmp/ledger-rpc/data2/pyengine-home/default/workspace/IDENTITY.md` | QA/测试临时运行产物：Markdown 文档。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 721 | `.qa-tmp/ledger-rpc/data2/pyengine-home/default/workspace/MEMORY.md` | QA/测试临时运行产物：Markdown 文档。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 722 | `.qa-tmp/ledger-rpc/data2/pyengine-home/default/workspace/SOUL.md` | QA/测试临时运行产物：Markdown 文档。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 723 | `.qa-tmp/ledger-rpc/data2/pyengine-home/default/workspace/TOOLS.md` | QA/测试临时运行产物：Markdown 文档。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 724 | `.qa-tmp/ledger-rpc/data2/pyengine-home/default/workspace/USER.md` | QA/测试临时运行产物：Markdown 文档。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 725 | `.qa-tmp/ledger-rpc/data2/pyengine-home/default/workspace/memory/.raw_fallbacks/.migrated` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 726 | `.qa-tmp/ledger-rpc/data2/pyengine-home/gateway-token` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 727 | `.qa-tmp/ledger-rpc/data2/sidecar.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 728 | `.qa-tmp/ledger_rpc_probe.py` | QA/测试临时运行产物：Python 脚本/测试。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 729 | `.qa-tmp/map-fails.py` | QA/测试临时运行产物：Python 脚本/测试。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 730 | `.qa-tmp/p1-01-fail-isolated/agents.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 731 | `.qa-tmp/p1-01-fail-isolated/audit.db-shm` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 732 | `.qa-tmp/p1-01-fail-isolated/audit.db-wal` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 733 | `.qa-tmp/p1-01-fail-isolated/checkpoints/run-f1cb4551-df79-4a54-8017-6a1a978e68d0.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 734 | `.qa-tmp/p1-01-fail-isolated/config.yaml` | QA/测试临时运行产物：YAML 配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 735 | `.qa-tmp/p1-01-fail-isolated/elevated-mode.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 736 | `.qa-tmp/p1-01-fail-isolated/gateway-token` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 737 | `.qa-tmp/p1-01-fail-isolated/harness.db-shm` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 738 | `.qa-tmp/p1-01-fail-isolated/harness.db-wal` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 739 | `.qa-tmp/p1-01-fail-isolated/memory/behavior.jsonl` | QA/测试临时运行产物：JSONL 数据/日志。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 740 | `.qa-tmp/p1-01-fail-isolated/plans/agent_main_webchat_p1-01-fail-121e2cf4.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 741 | `.qa-tmp/p1-01-fail-isolated/pyengine-home/default/cache/skills_snapshot.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 742 | `.qa-tmp/p1-01-fail-isolated/pyengine-home/default/state/agents/main/memory.db-shm` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 743 | `.qa-tmp/p1-01-fail-isolated/pyengine-home/default/state/agents/main/memory.db-wal` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 744 | `.qa-tmp/p1-01-fail-isolated/pyengine-home/default/state/approval_queue.sqlite-shm` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 745 | `.qa-tmp/p1-01-fail-isolated/pyengine-home/default/state/approval_queue.sqlite-wal` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 746 | `.qa-tmp/p1-01-fail-isolated/pyengine-home/default/state/gateway.pid` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 747 | `.qa-tmp/p1-01-fail-isolated/pyengine-home/default/state/gateway.pid.lock` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 748 | `.qa-tmp/p1-01-fail-isolated/pyengine-home/default/state/install_telemetry.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 749 | `.qa-tmp/p1-01-fail-isolated/pyengine-home/default/state/scheduler.db-shm` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 750 | `.qa-tmp/p1-01-fail-isolated/pyengine-home/default/state/scheduler.db-wal` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 751 | `.qa-tmp/p1-01-fail-isolated/pyengine-home/default/state/sessions.db-shm` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 752 | `.qa-tmp/p1-01-fail-isolated/pyengine-home/default/state/sessions.db-wal` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 753 | `.qa-tmp/p1-01-fail-isolated/pyengine-home/default/state/update_check.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 754 | `.qa-tmp/p1-01-fail-isolated/pyengine-home/default/workspace/.opensquilla/workspace-state.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 755 | `.qa-tmp/p1-01-fail-isolated/pyengine-home/default/workspace/AGENTS.md` | QA/测试临时运行产物：Markdown 文档。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 756 | `.qa-tmp/p1-01-fail-isolated/pyengine-home/default/workspace/BOOTSTRAP.md` | QA/测试临时运行产物：Markdown 文档。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 757 | `.qa-tmp/p1-01-fail-isolated/pyengine-home/default/workspace/HEARTBEAT.md` | QA/测试临时运行产物：Markdown 文档。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 758 | `.qa-tmp/p1-01-fail-isolated/pyengine-home/default/workspace/IDENTITY.md` | QA/测试临时运行产物：Markdown 文档。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 759 | `.qa-tmp/p1-01-fail-isolated/pyengine-home/default/workspace/MEMORY.md` | QA/测试临时运行产物：Markdown 文档。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 760 | `.qa-tmp/p1-01-fail-isolated/pyengine-home/default/workspace/SOUL.md` | QA/测试临时运行产物：Markdown 文档。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 761 | `.qa-tmp/p1-01-fail-isolated/pyengine-home/default/workspace/TOOLS.md` | QA/测试临时运行产物：Markdown 文档。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 762 | `.qa-tmp/p1-01-fail-isolated/pyengine-home/default/workspace/USER.md` | QA/测试临时运行产物：Markdown 文档。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 763 | `.qa-tmp/p1-01-fail-isolated/pyengine-home/default/workspace/memory/.raw_fallbacks/.migrated` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 764 | `.qa-tmp/p1-01-fail-isolated/pyengine-home/gateway-token` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 765 | `.qa-tmp/p1-01-fail-isolated/sidecar.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 766 | `.qa-tmp/p1-01-fail-isolated/usage.db-shm` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 767 | `.qa-tmp/p1-01-fail-isolated/usage.db-wal` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 768 | `.qa-tmp/p1-01-isolated/agents.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 769 | `.qa-tmp/p1-01-isolated/audit.db-shm` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 770 | `.qa-tmp/p1-01-isolated/audit.db-wal` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 771 | `.qa-tmp/p1-01-isolated/checkpoints/run-2695af7d-cf66-4cf3-af1d-e6eaf3861489.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 772 | `.qa-tmp/p1-01-isolated/config.yaml` | QA/测试临时运行产物：YAML 配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 773 | `.qa-tmp/p1-01-isolated/context/agent%3Amain%3Awebchat%3Ap1-01-plan.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 774 | `.qa-tmp/p1-01-isolated/elevated-mode.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 775 | `.qa-tmp/p1-01-isolated/gateway-token` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 776 | `.qa-tmp/p1-01-isolated/harness.db-shm` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 777 | `.qa-tmp/p1-01-isolated/harness.db-wal` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 778 | `.qa-tmp/p1-01-isolated/memory/behavior.jsonl` | QA/测试临时运行产物：JSONL 数据/日志。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 779 | `.qa-tmp/p1-01-isolated/plans/agent_main_webchat_p1-01-plan-04adb88f.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 780 | `.qa-tmp/p1-01-isolated/pyengine-home/default/cache/skills_snapshot.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 781 | `.qa-tmp/p1-01-isolated/pyengine-home/default/state/agents/main/memory.db-shm` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 782 | `.qa-tmp/p1-01-isolated/pyengine-home/default/state/agents/main/memory.db-wal` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 783 | `.qa-tmp/p1-01-isolated/pyengine-home/default/state/approval_queue.sqlite-shm` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 784 | `.qa-tmp/p1-01-isolated/pyengine-home/default/state/approval_queue.sqlite-wal` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 785 | `.qa-tmp/p1-01-isolated/pyengine-home/default/state/gateway.pid` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 786 | `.qa-tmp/p1-01-isolated/pyengine-home/default/state/gateway.pid.lock` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 787 | `.qa-tmp/p1-01-isolated/pyengine-home/default/state/install_telemetry.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 788 | `.qa-tmp/p1-01-isolated/pyengine-home/default/state/scheduler.db-shm` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 789 | `.qa-tmp/p1-01-isolated/pyengine-home/default/state/scheduler.db-wal` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 790 | `.qa-tmp/p1-01-isolated/pyengine-home/default/state/sessions.db-shm` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 791 | `.qa-tmp/p1-01-isolated/pyengine-home/default/state/sessions.db-wal` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 792 | `.qa-tmp/p1-01-isolated/pyengine-home/default/state/update_check.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 793 | `.qa-tmp/p1-01-isolated/pyengine-home/default/workspace/.opensquilla/workspace-state.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 794 | `.qa-tmp/p1-01-isolated/pyengine-home/default/workspace/AGENTS.md` | QA/测试临时运行产物：Markdown 文档。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 795 | `.qa-tmp/p1-01-isolated/pyengine-home/default/workspace/BOOTSTRAP.md` | QA/测试临时运行产物：Markdown 文档。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 796 | `.qa-tmp/p1-01-isolated/pyengine-home/default/workspace/HEARTBEAT.md` | QA/测试临时运行产物：Markdown 文档。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 797 | `.qa-tmp/p1-01-isolated/pyengine-home/default/workspace/IDENTITY.md` | QA/测试临时运行产物：Markdown 文档。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 798 | `.qa-tmp/p1-01-isolated/pyengine-home/default/workspace/MEMORY.md` | QA/测试临时运行产物：Markdown 文档。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 799 | `.qa-tmp/p1-01-isolated/pyengine-home/default/workspace/SOUL.md` | QA/测试临时运行产物：Markdown 文档。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 800 | `.qa-tmp/p1-01-isolated/pyengine-home/default/workspace/TOOLS.md` | QA/测试临时运行产物：Markdown 文档。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 801 | `.qa-tmp/p1-01-isolated/pyengine-home/default/workspace/USER.md` | QA/测试临时运行产物：Markdown 文档。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 802 | `.qa-tmp/p1-01-isolated/pyengine-home/default/workspace/memory/.raw_fallbacks/.migrated` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 803 | `.qa-tmp/p1-01-isolated/pyengine-home/gateway-token` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 804 | `.qa-tmp/p1-01-isolated/sessions.db-shm` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 805 | `.qa-tmp/p1-01-isolated/sessions.db-wal` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 806 | `.qa-tmp/p1-01-isolated/sidecar.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 807 | `.qa-tmp/p1-01-isolated/usage.db-shm` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 808 | `.qa-tmp/p1-01-isolated/usage.db-wal` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 809 | `.qa-tmp/qa_locale_parity.mjs` | QA/测试临时运行产物：Node 模块脚本。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 810 | `.qa-tmp/rpc-compose.mjs` | QA/测试临时运行产物：Node 模块脚本。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 811 | `.qa-tmp/rpc-sessions.mjs` | QA/测试临时运行产物：Node 模块脚本。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 812 | `.qa-tmp/rpc-sessions2.mjs` | QA/测试临时运行产物：Node 模块脚本。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 813 | `.qa-tmp/seed_ledger.py` | QA/测试临时运行产物：Python 脚本/测试。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 814 | `.qa-tmp/smoke-ws/hello_mar.py` | QA/测试临时运行产物：Python 脚本/测试。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 815 | `.qa-tmp/status-final.txt` | QA/测试临时运行产物：文本数据/证据。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 816 | `.qa-tmp/test-temp/d4_fts_join_modes.txt` | QA/测试临时运行产物：文本数据/证据。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 817 | `.qa-tmp/test-temp/marg-circuit-36128-0/task-five-errors.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 818 | `.qa-tmp/test-temp/marg-circuit-36128-1/task-wiring-five-errors.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 819 | `.qa-tmp/test-temp/marg-cp-36128-0/broken.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 820 | `.qa-tmp/test-temp/marg-cp-36128-1/a.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 821 | `.qa-tmp/test-temp/marg-cp-36128-1/b.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 822 | `.qa-tmp/test-temp/marg-cp-36128-2/x.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 823 | `.qa-tmp/test-temp/marg-cp-36128-2/y.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 824 | `.qa-tmp/test-temp/marg-cp-36128-3/t1.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 825 | `.qa-tmp/test-temp/marg-p5-66ae6f03-e12b-431b-bc87-c9452fffff87/p5_session_probe.txt` | QA/测试临时运行产物：文本数据/证据。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 826 | `.qa-tmp/test-temp/marg-routing-test-36128/SAFE_MODE` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 827 | `.qa-tmp/test-temp/marg-routing-test-36128/config/config.yaml` | QA/测试临时运行产物：YAML 配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 828 | `.qa-tmp/test-temp/marg-routing-test-36128/data/checkpoints/run-bde1da88-b926-4c31-b823-c33b25fc23df.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 829 | `.qa-tmp/test-temp/marg-routing-test-36128/data/checkpoints/run-e8133c32-3d02-4f7d-bdd0-552e1a1cba10.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 830 | `.qa-tmp/test-temp/marg-routing-test-36128/data/checkpoints/turn-026d7d6e-8b74-4910-9570-1cf581b7bf7c.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 831 | `.qa-tmp/test-temp/marg-routing-test-36128/data/checkpoints/turn-cff2ecf7-b498-469c-a4cb-1d77840b17e1.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 832 | `.qa-tmp/test-temp/marg-routing-test-36128/data/llm-semantic-cache.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 833 | `.qa-tmp/test-temp/marg-routing-test-36128/data/memory/synapse.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 834 | `.qa-tmp/test-temp/marg-routing-test-36128/data/plans/default.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 835 | `.qa-tmp/test-temp/marg-routing-test-36128/data/plans/legacy.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 836 | `.qa-tmp/test-temp/marg-routing-test-36128/data/plans/sess-a.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 837 | `.qa-tmp/test-temp/marg-routing-test-36128/data/plans/sess-b.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 838 | `.qa-tmp/test-temp/marg-routing-test-36128/data/plans/ws.auto_decompose.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 839 | `.qa-tmp/test-temp/marg-routing-test-36128/data/plans/ws.plan-gate-allow.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 840 | `.qa-tmp/test-temp/marg-routing-test-36128/data/plans/ws.plan-gate-deny.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 841 | `.qa-tmp/test-temp/marg-routing-test-36128/data/router_decision_log.jsonl` | QA/测试临时运行产物：JSONL 数据/日志。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 842 | `.qa-tmp/test-temp/marg-routing-test-36128/data/sandbox-policy.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 843 | `.qa-tmp/test-temp/marg_blender_fake_blender.exe` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 844 | `.qa-tmp/test-temp/marg_cu_1793630618665848500.ps1` | QA/测试临时运行产物：PowerShell 脚本。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 845 | `.qa-tmp/test-temp/marg_cu_1793630621453450400.ps1` | QA/测试临时运行产物：PowerShell 脚本。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 846 | `.qa-tmp/test-temp/marg_cu_1793630623616889200.ps1` | QA/测试临时运行产物：PowerShell 脚本。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 847 | `.qa-tmp/test-temp/marguerite-context-test-36128/context/agent%3Amain%3Awebchat%3Afork-2cb14c6d2cda.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 848 | `.qa-tmp/test-temp/marguerite-context-test-36128/context/agent%3Amain%3Awebchat%3Afork-76e07eb05969.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 849 | `.qa-tmp/test-temp/marguerite-context-test-36128/context/agent%3Amain%3Awebchat%3Afork-e1034c2bc965.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 850 | `.qa-tmp/test-temp/marguerite-context-test-36128/context/e2e-slow.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 851 | `.qa-tmp/test-temp/marguerite-context-test-36128/context/mgt-chat-e12-dedup-ca084884-b665-4c2e-8a5b-3315d144a7eb.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 852 | `.qa-tmp/test-temp/marguerite-context-test-36128/context/mgt-chat-e12-fail-dd589b3f-9ff5-4c3a-8b79-d9cc05d9b315.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 853 | `.qa-tmp/test-temp/marguerite-context-test-36128/context/mgt-chat-e12-full-8c886851-c101-4b52-93ed-20f50f8df678.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 854 | `.qa-tmp/test-temp/marguerite-context-test-36128/context/mgt-e12-20454e80-8284-417e-b369-c749c35b9933.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 855 | `.qa-tmp/test-temp/marguerite-context-test-36128/context/mgt-e12-stream-7247ba48-7db0-4c87-9b2b-d85eb3387e52.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 856 | `.qa-tmp/test-temp/marguerite-context-test-36128/context/mgt-route-36128.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 857 | `.qa-tmp/test-temp/marguerite-context-test-36128/context/mgt-slash-heatmap.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 858 | `.qa-tmp/test-temp/marguerite-context-test-36128/context/mgt-slash-usage.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 859 | `.qa-tmp/test-temp/marguerite-context-test-36128/context/mgt-t1-591231ce-2b25-4033-9654-94f325f16ed7.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 860 | `.qa-tmp/test-temp/marguerite-context-test-36128/context/mgt-t1-press-10ce4161-04a2-4357-806e-e1b8cafa4413.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 861 | `.qa-tmp/test-temp/marguerite-context-test-36128/context/mgt-tier-36128.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 862 | `.qa-tmp/test-temp/marguerite-context-test-36128/context/sess-tap-1091cff0-8659-4bd6-8bdd-10773fc25525.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 863 | `.qa-tmp/test-temp/marguerite-context-test-36128/context/team-debate-off.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 864 | `.qa-tmp/test-temp/marguerite-context-test-36128/context/team-debate-on.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 865 | `.qa-tmp/test-temp/marguerite-context-test-36128/context/web.40551b7c-1f9e-46bb-a667-7d61ce732c4a.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 866 | `.qa-tmp/test-temp/marguerite-context-test-36128/context/web.5b9b20ce-7dc6-4abe-8893-595b0f018b98.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 867 | `.qa-tmp/test-temp/marguerite-context-test-36128/context/web.reset-memory.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 868 | `.qa-tmp/test-temp/marguerite-context-test-36128/context/ws.auto_decompose.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 869 | `.qa-tmp/test-temp/marguerite-context-test-36128/context/ws.chat_test.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 870 | `.qa-tmp/test-temp/marguerite-context-test-36128/context/ws.e2e1.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 871 | `.qa-tmp/test-temp/marguerite-context-test-36128/context/ws.hb_test.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 872 | `.qa-tmp/test-temp/marguerite-context-test-36128/context/ws.progress-probe.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 873 | `.qa-tmp/test-temp/marguerite-context-test-36128/context/ws.replay-msg-7aee9ae5-0030-4fba-9767-d754594efef5.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 874 | `.qa-tmp/test-temp/marguerite-context-test-36128/context/ws.replay.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 875 | `.qa-tmp/test-temp/marguerite-context-test-36128/context/ws.retry-dedupe-8e2f7178-577c-404b-a89c-71e6e2d276d1.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 876 | `.qa-tmp/test-temp/marguerite-context-test-36128/context/ws.simple.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 877 | `.qa-tmp/test-temp/marguerite-context-test-36128/context/ws.test.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 878 | `.qa-tmp/test-temp/marguerite-gw-e2e-09ec306b-806b-4a89-a7b4-6aae364f669c/index.html` | QA/测试临时运行产物：HTML 页面。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 879 | `.qa-tmp/test-temp/marguerite-gw-e2e-1a297b96-c3cc-47dc-99c3-f2176aa9c0e0/index.html` | QA/测试临时运行产物：HTML 页面。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 880 | `.qa-tmp/test-temp/marguerite-gw-e2e-2dd9734a-cc2f-4851-b370-2e7eb304ac6e/index.html` | QA/测试临时运行产物：HTML 页面。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 881 | `.qa-tmp/test-temp/marguerite-gw-e2e-2fa00a7a-68cc-40ec-88bc-32dd1e53377b/index.html` | QA/测试临时运行产物：HTML 页面。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 882 | `.qa-tmp/test-temp/marguerite-gw-e2e-3bb817e8-7c04-4704-9a55-55c864757ab2/index.html` | QA/测试临时运行产物：HTML 页面。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 883 | `.qa-tmp/test-temp/marguerite-gw-e2e-44717b0d-623c-4149-880c-5ba05d3114db/index.html` | QA/测试临时运行产物：HTML 页面。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 884 | `.qa-tmp/test-temp/marguerite-gw-e2e-4ad00038-d58d-483d-8c1d-ce181ca4c9fb/index.html` | QA/测试临时运行产物：HTML 页面。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 885 | `.qa-tmp/test-temp/marguerite-gw-e2e-5177d850-f886-4024-87b5-611bf541917a/index.html` | QA/测试临时运行产物：HTML 页面。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 886 | `.qa-tmp/test-temp/marguerite-gw-e2e-56783494-0989-4b40-8260-e87ec650d350/index.html` | QA/测试临时运行产物：HTML 页面。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 887 | `.qa-tmp/test-temp/marguerite-gw-e2e-58d2be21-75e2-4842-9947-511bb4d7cf89/index.html` | QA/测试临时运行产物：HTML 页面。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 888 | `.qa-tmp/test-temp/marguerite-gw-e2e-5d24f5ef-1a5e-4bdc-94aa-25c3bcccdaf8/index.html` | QA/测试临时运行产物：HTML 页面。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 889 | `.qa-tmp/test-temp/marguerite-gw-e2e-5d552c03-78b3-4490-bf77-54d517962d7e/index.html` | QA/测试临时运行产物：HTML 页面。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 890 | `.qa-tmp/test-temp/marguerite-gw-e2e-5ffff34c-198e-4b75-9f28-bff9969cb270/index.html` | QA/测试临时运行产物：HTML 页面。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 891 | `.qa-tmp/test-temp/marguerite-gw-e2e-6b6f0eb4-6afd-48e3-b3f4-8cfb1904d78d/index.html` | QA/测试临时运行产物：HTML 页面。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 892 | `.qa-tmp/test-temp/marguerite-gw-e2e-6f4e2e7b-601d-4cce-95c7-7f82565e0fae/index.html` | QA/测试临时运行产物：HTML 页面。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 893 | `.qa-tmp/test-temp/marguerite-gw-e2e-74b3814f-b933-416b-be0e-55c870bfb467/index.html` | QA/测试临时运行产物：HTML 页面。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 894 | `.qa-tmp/test-temp/marguerite-gw-e2e-871f7e44-3d71-4a95-97ec-8168a0872b62/index.html` | QA/测试临时运行产物：HTML 页面。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 895 | `.qa-tmp/test-temp/marguerite-gw-e2e-8cc1fe50-7fee-4cc6-a1b3-30e8fd7cd7b4/index.html` | QA/测试临时运行产物：HTML 页面。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 896 | `.qa-tmp/test-temp/marguerite-gw-e2e-974689b9-5530-4e7c-a7cf-96787ee24c65/index.html` | QA/测试临时运行产物：HTML 页面。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 897 | `.qa-tmp/test-temp/marguerite-gw-e2e-9879e91c-2524-42b1-ac9b-c50de3086b63/index.html` | QA/测试临时运行产物：HTML 页面。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 898 | `.qa-tmp/test-temp/marguerite-gw-e2e-a4899211-08bb-4158-92b3-60b3940effd2/index.html` | QA/测试临时运行产物：HTML 页面。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 899 | `.qa-tmp/test-temp/marguerite-gw-e2e-ab1d13cb-f06f-4923-a723-eea42fe0422e/index.html` | QA/测试临时运行产物：HTML 页面。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 900 | `.qa-tmp/test-temp/marguerite-gw-e2e-b371c9b3-97c1-4c9d-a7bc-fa81b2f46d8c/index.html` | QA/测试临时运行产物：HTML 页面。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 901 | `.qa-tmp/test-temp/marguerite-gw-e2e-c2c1264e-c57e-4c07-a978-e27ed67fcac6/index.html` | QA/测试临时运行产物：HTML 页面。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 902 | `.qa-tmp/test-temp/marguerite-gw-e2e-eefea1b6-4b1d-41f9-839b-dd50c29dc968/index.html` | QA/测试临时运行产物：HTML 页面。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 903 | `.qa-tmp/test-temp/marguerite-harness-ledger-test-36128.db-shm` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 904 | `.qa-tmp/test-temp/marguerite-harness-ledger-test-36128.db-wal` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 905 | `.qa-tmp/test-temp/marguerite-local-hub-36128/config.yaml` | QA/测试临时运行产物：YAML 配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 906 | `.qa-tmp/test-temp/marguerite-local-hub-36128/local_finetunes.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 907 | `.qa-tmp/test-temp/marguerite-local-hub-36128/models.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 908 | `.qa-tmp/test-temp/marguerite-usage-test-36128.db-shm` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 909 | `.qa-tmp/test-temp/marguerite-usage-test-36128.db-wal` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 910 | `.qa-tmp/test-temp/marguerite_assist_profile_roundtrip_2a34b19d-f03e-47cf-8e22-693c8d187f1f/user_profile.md` | QA/测试临时运行产物：Markdown 文档。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 911 | `.qa-tmp/test-temp/marguerite_assist_scope_corrupt_c115f2ca-7ef3-48bc-93b8-359fc0a97483/assistant_scope.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 912 | `.qa-tmp/test-temp/marguerite_assist_scope_switch_a0e28ad7-7a4b-49bd-bd2d-9f7c083cbaf6/assistant_scope.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 913 | `.qa-tmp/test-temp/marguerite_pg_test_1793630589205809800/Cargo.toml` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 914 | `.qa-tmp/test-temp/marguerite_pg_test_1793630589205809800/README.md` | QA/测试临时运行产物：Markdown 文档。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 915 | `.qa-tmp/test-temp/marguerite_pg_test_1793630589205809800/src/main.rs` | QA/测试临时运行产物：Rust 源码。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 916 | `.qa-tmp/test-temp/marguerite_pg_test_1793630589205809800/src/util.rs` | QA/测试临时运行产物：Rust 源码。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 917 | `.qa-tmp/test-temp/marguerite_product_events_test_36128_1.db-shm` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 918 | `.qa-tmp/test-temp/marguerite_product_events_test_36128_1.db-wal` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 919 | `.qa-tmp/test-temp/marguerite_role_ctx_assist-render_25a492d2-eca1-469a-b1bd-7da64eed26f2/user_profile.md` | QA/测试临时运行产物：Markdown 文档。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 920 | `.qa-tmp/test-temp/marguerite_sel_apply_36128/models.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 921 | `.qa-tmp/test-temp/marguerite_sel_copilot/models.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 922 | `.qa-tmp/test-temp/marguerite_sel_copilot_keep_36128/models.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 923 | `.qa-tmp/test-temp/marguerite_sel_copilot_leak_36128/models.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 924 | `.qa-tmp/test-temp/marguerite_sel_copilot_req_36128/models.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 925 | `.qa-tmp/test-temp/marguerite_sel_eff_36128/models.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 926 | `.qa-tmp/test-temp/marguerite_sel_keyswitch_36128/models.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 927 | `.qa-tmp/test-temp/marguerite_sel_restore2_36128/models.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 928 | `.qa-tmp/test-temp/marguerite_sel_restore_36128/models.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 929 | `.qa-tmp/test-temp/marguerite_sel_switch/models.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 930 | `.qa-tmp/test-temp/marguerite_swarm_test_1793630595909173800.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 931 | `.qa-tmp/test-temp/marguerite_swarm_test_1793630595910271300.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 932 | `.qa-tmp/test-temp/marguerite_test_pet_prefs.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 933 | `.qa-tmp/test-temp/marguerite_test_workspaces_36128.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 934 | `.qa-tmp/test-temp/mg-baota-ledger-36128-1793630617080.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 935 | `.qa-tmp/test-temp/mg-baota-ledger-36128-1793630617084.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 936 | `.qa-tmp/test-temp/mgr-dsh-t-36128-1793630586817621000/r.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 937 | `.qa-tmp/test-temp/mgr-dsh-t-36128-1793630586819134100/router-profile.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 938 | `.qa-tmp/test-temp/mgt-apply-ws-dirty-36128-1793630612680531500/` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 939 | `.qa-tmp/test-temp/mgt-apply-ws-dry-36128-1793630608405572800/core/src/fix.rs` | QA/测试临时运行产物：Rust 源码。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 940 | `.qa-tmp/test-temp/mgt-apply-ws-emptyids-36128-1793630611436856200/core/src/fix.rs` | QA/测试临时运行产物：Rust 源码。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 941 | `.qa-tmp/test-temp/mgt-apply-ws-lineat-36128-1793630611888763600/a/b.rs` | QA/测试临时运行产物：Rust 源码。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 942 | `.qa-tmp/test-temp/mgt-apply-ws-noids-36128-1793630611914700300/core/src/fix.rs` | QA/测试临时运行产物：Rust 源码。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 943 | `.qa-tmp/test-temp/mgt-apply-ws-nopatch-36128-1793630611012637100/core/src/np.rs` | QA/测试临时运行产物：Rust 源码。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 944 | `.qa-tmp/test-temp/mgt-apply-ws-notfound-36128-1793630611925432700/core/src/fix.rs` | QA/测试临时运行产物：Rust 源码。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 945 | `.qa-tmp/test-temp/mgt-apply-ws-real-36128-1793630609277378500/core/src/fix.rs` | QA/测试临时运行产物：Rust 源码。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 946 | `.qa-tmp/test-temp/mgt-apply-ws-split-36128-1793630610227054000/core/src/fix.rs` | QA/测试临时运行产物：Rust 源码。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 947 | `.qa-tmp/test-temp/mgt-apply-ws-stale2-36128-1793630607474991700/core/src/s.rs` | QA/测试临时运行产物：Rust 源码。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 948 | `.qa-tmp/test-temp/mgt-apply-ws-verify-36128-1793630612203962900/core/src/v.rs` | QA/测试临时运行产物：Rust 源码。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 949 | `.qa-tmp/test-temp/mgt-bhv-bounded-8c2440a3-160a-4c6f-8f7a-019815b9c3e1/behavior.jsonl` | QA/测试临时运行产物：JSONL 数据/日志。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 950 | `.qa-tmp/test-temp/mgt-bhv-profile-7a42ae7e-2b2b-4d6b-a7ec-5535d2b32c0a/behavior.jsonl` | QA/测试临时运行产物：JSONL 数据/日志。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 951 | `.qa-tmp/test-temp/mgt-bhv-redact-37381e6d-0ab1-4c27-bec4-13cb32c3a6d7/behavior.jsonl` | QA/测试临时运行产物：JSONL 数据/日志。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 952 | `.qa-tmp/test-temp/mgt-bhv-summary-1b774c06-a59f-42a5-ac6a-42d502866880/behavior.jsonl` | QA/测试临时运行产物：JSONL 数据/日志。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 953 | `.qa-tmp/test-temp/mgt-bhv-timeline-83a9e310-3833-46f4-a76b-4e7ce6dcfb51/behavior.jsonl` | QA/测试临时运行产物：JSONL 数据/日志。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 954 | `.qa-tmp/test-temp/mgt-chat-36128-1/config.yaml` | QA/测试临时运行产物：YAML 配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 955 | `.qa-tmp/test-temp/mgt-chat-36128-1/sessions.db-shm` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 956 | `.qa-tmp/test-temp/mgt-chat-36128-1/sessions.db-wal` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 957 | `.qa-tmp/test-temp/mgt-chat-36128-2/config.yaml` | QA/测试临时运行产物：YAML 配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 958 | `.qa-tmp/test-temp/mgt-chat-36128-3/config.yaml` | QA/测试临时运行产物：YAML 配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 959 | `.qa-tmp/test-temp/mgt-chat-36128-4/config.yaml` | QA/测试临时运行产物：YAML 配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 960 | `.qa-tmp/test-temp/mgt-chat-36128-6/config.yaml` | QA/测试临时运行产物：YAML 配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 961 | `.qa-tmp/test-temp/mgt-chat-36128-8/config.yaml` | QA/测试临时运行产物：YAML 配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 962 | `.qa-tmp/test-temp/mgt-chat-36128-9/config.yaml` | QA/测试临时运行产物：YAML 配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 963 | `.qa-tmp/test-temp/mgt-ctx-autocompact-1b9b774c-b808-49ca-9093-d361a2778f29/context/ac1.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 964 | `.qa-tmp/test-temp/mgt-ctx-autocompact-1b9b774c-b808-49ca-9093-d361a2778f29/context/snapshots/ac1/auto-1.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 965 | `.qa-tmp/test-temp/mgt-ctx-cstate-cc0f4a20-58e3-4cd4-a7d1-6c4a33f20ff1/context/s9.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 966 | `.qa-tmp/test-temp/mgt-ctx-cstate-cc0f4a20-58e3-4cd4-a7d1-6c4a33f20ff1/context/snapshots/s9/cmp-9.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 967 | `.qa-tmp/test-temp/mgt-ctx-fewhuge-4d847a27-1fb2-4055-a848-b21718e9afce/context/fh1.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 968 | `.qa-tmp/test-temp/mgt-ctx-fewhuge-4d847a27-1fb2-4055-a848-b21718e9afce/context/snapshots/fh1/cmp-fh.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 969 | `.qa-tmp/test-temp/mgt-ctx-llmsum-d8454036-3ed2-4a96-83e5-7351114ada7e/context/llm1.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 970 | `.qa-tmp/test-temp/mgt-ctx-llmsum-d8454036-3ed2-4a96-83e5-7351114ada7e/context/snapshots/llm1/cmp-9.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 971 | `.qa-tmp/test-temp/mgt-ctx-overhead-12f6eb71-8045-477d-a8f6-4149157bbeed/context/ov1.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 972 | `.qa-tmp/test-temp/mgt-ctx-partial-boundary-e8db0366-e988-4229-b7a2-c8ff71dcfb37/context/s-partial-boundary.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 973 | `.qa-tmp/test-temp/mgt-ctx-partial-bytes-ab7c59e9-f7e5-4b69-a2be-609225acc3f7/context/s-partial-bytes.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 974 | `.qa-tmp/test-temp/mgt-ctx-partial-entries-e3a627d3-1177-44ad-bd86-59e865a89428/context/s-partial-entries.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 975 | `.qa-tmp/test-temp/mgt-ctx-partial-interval-a3e2183e-87c5-4d3e-868a-e50075812e8d/context/s-partial-interval.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 976 | `.qa-tmp/test-temp/mgt-ctx-partial-per-session-f4a68ead-c70b-471b-acf1-7729064291a1/context/s-a.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 977 | `.qa-tmp/test-temp/mgt-ctx-partial-per-session-f4a68ead-c70b-471b-acf1-7729064291a1/context/s-b.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 978 | `.qa-tmp/test-temp/mgt-ctx-partial-throttle-c6ab5218-7546-41da-a1df-11bfe9b0eaf3/context/s-partial-throttle.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 979 | `.qa-tmp/test-temp/mgt-ctx-persist-e95351bd-be6a-432e-a131-5923b950592d/context/p1.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 980 | `.qa-tmp/test-temp/mgt-ctx-rec-81528602-adfb-4f2a-8c9c-e5f42ee2631a/context/s1.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 981 | `.qa-tmp/test-temp/mgt-ctx-rollback-c67aec31-bd32-462b-8ed0-beaeb5f9741d/context/rb1.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 982 | `.qa-tmp/test-temp/mgt-ctx-short-c6ed6920-723b-455e-b361-2800289015c4/context/s2.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 983 | `.qa-tmp/test-temp/mgt-ctx-tail-9159e7d8-0f85-45fb-9f3f-4702024b8daa/context/s3.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 984 | `.qa-tmp/test-temp/mgt-ctx-tail-9159e7d8-0f85-45fb-9f3f-4702024b8daa/context/snapshots/s3/cmp-1.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 985 | `.qa-tmp/test-temp/mgt-ctx-w1-per-frame-62d01541-7995-4c93-a65c-c24784ccd7ab/context/s-w1-per-frame.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 986 | `.qa-tmp/test-temp/mgt-ctx-w1-windowed-e724d21c-3d05-4119-9259-bb6d157a462c/context/s-w1-windowed.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 987 | `.qa-tmp/test-temp/mgt-ctx-w1-write-count-aa772d93-8337-4884-abd5-abba27dba0a2/context/s-w1-write-count.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 988 | `.qa-tmp/test-temp/mgt-ctx-w2-compact-7d67a4f2-2fa3-4590-b143-d71263376d6d/context/s-w2-compact.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 989 | `.qa-tmp/test-temp/mgt-ctx-w2-noop-f6ef18d5-7a36-40af-892a-ee20a9de01d7/context/s-w2-noop.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 990 | `.qa-tmp/test-temp/mgt-ctx-w2-ratio-af5bd5c1-f7fd-459d-b803-38f785d13ea9/context/s-w2-ratio.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 991 | `.qa-tmp/test-temp/mgt-e2e-fusion-36128-0/config.yaml` | QA/测试临时运行产物：YAML 配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 992 | `.qa-tmp/test-temp/mgt-kb-gw-3c5df430-c085-4cd4-ad25-3ccda14503ec/kb/store.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 993 | `.qa-tmp/test-temp/mgt-lh-36128-0/config.yaml` | QA/测试临时运行产物：YAML 配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 994 | `.qa-tmp/test-temp/mgt-lh-36128-1/config.yaml` | QA/测试临时运行产物：YAML 配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 995 | `.qa-tmp/test-temp/mgt-lh-36128-2/config.yaml` | QA/测试临时运行产物：YAML 配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 996 | `.qa-tmp/test-temp/mgt-lh-36128-7/pet_prefs.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 997 | `.qa-tmp/test-temp/mgt-lh-36128-7/pet_state.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 998 | `.qa-tmp/test-temp/mgt-llmprofile-36128-0/config.yaml` | QA/测试临时运行产物：YAML 配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 999 | `.qa-tmp/test-temp/mgt-llmprofile-36128-0/models.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1000 | `.qa-tmp/test-temp/mgt-llmprofile-36128-1/config.yaml` | QA/测试临时运行产物：YAML 配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1001 | `.qa-tmp/test-temp/mgt-llmprofile-36128-1/models.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1002 | `.qa-tmp/test-temp/mgt-llmprofile-36128-10/models.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1003 | `.qa-tmp/test-temp/mgt-llmprofile-36128-2/config.yaml` | QA/测试临时运行产物：YAML 配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1004 | `.qa-tmp/test-temp/mgt-llmprofile-36128-2/models.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1005 | `.qa-tmp/test-temp/mgt-llmprofile-36128-3/config.yaml` | QA/测试临时运行产物：YAML 配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1006 | `.qa-tmp/test-temp/mgt-llmprofile-36128-3/models.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1007 | `.qa-tmp/test-temp/mgt-llmprofile-36128-4/config.yaml` | QA/测试临时运行产物：YAML 配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1008 | `.qa-tmp/test-temp/mgt-llmprofile-36128-4/models.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1009 | `.qa-tmp/test-temp/mgt-llmprofile-36128-5/config.yaml` | QA/测试临时运行产物：YAML 配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1010 | `.qa-tmp/test-temp/mgt-llmprofile-36128-5/models.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1011 | `.qa-tmp/test-temp/mgt-llmprofile-36128-6/config.yaml` | QA/测试临时运行产物：YAML 配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1012 | `.qa-tmp/test-temp/mgt-llmprofile-36128-6/models.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1013 | `.qa-tmp/test-temp/mgt-llmprofile-36128-7/config.yaml` | QA/测试临时运行产物：YAML 配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1014 | `.qa-tmp/test-temp/mgt-llmprofile-36128-7/models.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1015 | `.qa-tmp/test-temp/mgt-llmprofile-36128-8/models.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1016 | `.qa-tmp/test-temp/mgt-llmprofile-36128-9/models.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1017 | `.qa-tmp/test-temp/mgt-meta-cycle_tasks-c7e350bf-4d8e-48d7-9462-5da5e74d59c9/meta/meta_evolution.jsonl` | QA/测试临时运行产物：JSONL 数据/日志。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1018 | `.qa-tmp/test-temp/mgt-meta-cycle_tasks_ctrl-423ac631-2757-43b3-b3c3-50bb131b7123/meta/meta_evolution.jsonl` | QA/测试临时运行产物：JSONL 数据/日志。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1019 | `.qa-tmp/test-temp/mgt-meta-trust_full-d1718f7f-5bda-473d-9f39-ef9874d6c830/meta/meta_evolution.jsonl` | QA/测试临时运行产物：JSONL 数据/日志。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1020 | `.qa-tmp/test-temp/mgt-meta-trust_wait-34840f31-44bc-4857-82bd-fd47eb3a982b/meta/meta_evolution.jsonl` | QA/测试临时运行产物：JSONL 数据/日志。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1021 | `.qa-tmp/test-temp/mgt-miniapp-dx-clean-my-36128-1793630596108024800/app.js` | QA/测试临时运行产物：JavaScript 脚本。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1022 | `.qa-tmp/test-temp/mgt-miniapp-dx-clean-my-36128-1793630596108024800/app.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1023 | `.qa-tmp/test-temp/mgt-miniapp-dx-clean-my-36128-1793630596108024800/mini.project.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1024 | `.qa-tmp/test-temp/mgt-miniapp-dx-clean-my-36128-1793630596108024800/pages/index/index.acss` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1025 | `.qa-tmp/test-temp/mgt-miniapp-dx-clean-my-36128-1793630596108024800/pages/index/index.axml` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1026 | `.qa-tmp/test-temp/mgt-miniapp-dx-clean-my-36128-1793630596108024800/pages/index/index.js` | QA/测试临时运行产物：JavaScript 脚本。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1027 | `.qa-tmp/test-temp/mgt-miniapp-dx-clean-tt-36128-1793630595138258100/app.js` | QA/测试临时运行产物：JavaScript 脚本。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1028 | `.qa-tmp/test-temp/mgt-miniapp-dx-clean-tt-36128-1793630595138258100/app.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1029 | `.qa-tmp/test-temp/mgt-miniapp-dx-clean-tt-36128-1793630595138258100/pages/index/index.js` | QA/测试临时运行产物：JavaScript 脚本。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1030 | `.qa-tmp/test-temp/mgt-miniapp-dx-clean-tt-36128-1793630595138258100/pages/index/index.ttml` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1031 | `.qa-tmp/test-temp/mgt-miniapp-dx-clean-tt-36128-1793630595138258100/pages/index/index.ttss` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1032 | `.qa-tmp/test-temp/mgt-miniapp-dx-clean-tt-36128-1793630595138258100/project.tt.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1033 | `.qa-tmp/test-temp/mgt-miniapp-dx-clean-wx-36128-1793630594528640000/app.js` | QA/测试临时运行产物：JavaScript 脚本。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1034 | `.qa-tmp/test-temp/mgt-miniapp-dx-clean-wx-36128-1793630594528640000/app.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1035 | `.qa-tmp/test-temp/mgt-miniapp-dx-clean-wx-36128-1793630594528640000/pages/index/index.js` | QA/测试临时运行产物：JavaScript 脚本。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1036 | `.qa-tmp/test-temp/mgt-miniapp-dx-clean-wx-36128-1793630594528640000/pages/index/index.wxml` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1037 | `.qa-tmp/test-temp/mgt-miniapp-dx-clean-wx-36128-1793630594528640000/pages/index/index.wxss` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1038 | `.qa-tmp/test-temp/mgt-miniapp-dx-clean-wx-36128-1793630594528640000/project.config.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1039 | `.qa-tmp/test-temp/mgt-miniapp-dx-clean-wx-36128-1793630594528640000/sitemap.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1040 | `.qa-tmp/test-temp/mgt-miniapp-dx-detect-36128-1793630594553731100/project.config.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1041 | `.qa-tmp/test-temp/mgt-miniapp-dx-five-36128-1793630594560790200/app.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1042 | `.qa-tmp/test-temp/mgt-miniapp-dx-five-36128-1793630594560790200/pages/index/index.js` | QA/测试临时运行产物：JavaScript 脚本。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1043 | `.qa-tmp/test-temp/mgt-miniapp-dx-five-36128-1793630594560790200/pages/index/index.wxml` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1044 | `.qa-tmp/test-temp/mgt-miniapp-dx-five-36128-1793630594560790200/pages/other/other.js` | QA/测试临时运行产物：JavaScript 脚本。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1045 | `.qa-tmp/test-temp/mgt-miniapp-dx-five-36128-1793630594560790200/project.config.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1046 | `.qa-tmp/test-temp/mgt-miniapp-dx-fix-36128-1793630594908229000/app.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1047 | `.qa-tmp/test-temp/mgt-miniapp-dx-fix-36128-1793630594908229000/pages/index/index.js` | QA/测试临时运行产物：JavaScript 脚本。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1048 | `.qa-tmp/test-temp/mgt-miniapp-dx-fix-36128-1793630594908229000/pages/index/index.wxml` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1049 | `.qa-tmp/test-temp/mgt-miniapp-dx-fix-36128-1793630594908229000/pages/other/other.js` | QA/测试临时运行产物：JavaScript 脚本。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1050 | `.qa-tmp/test-temp/mgt-miniapp-dx-fix-36128-1793630594908229000/project.config.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1051 | `.qa-tmp/test-temp/mgt-miniapp-dx-noop-36128-1793630594790051800/app.js` | QA/测试临时运行产物：JavaScript 脚本。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1052 | `.qa-tmp/test-temp/mgt-miniapp-dx-noop-36128-1793630594790051800/app.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1053 | `.qa-tmp/test-temp/mgt-miniapp-dx-noop-36128-1793630594790051800/mini.project.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1054 | `.qa-tmp/test-temp/mgt-miniapp-dx-noop-36128-1793630594790051800/pages/index/index.acss` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1055 | `.qa-tmp/test-temp/mgt-miniapp-dx-noop-36128-1793630594790051800/pages/index/index.axml` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1056 | `.qa-tmp/test-temp/mgt-miniapp-dx-noop-36128-1793630594790051800/pages/index/index.js` | QA/测试临时运行产物：JavaScript 脚本。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1057 | `.qa-tmp/test-temp/mgt-miniapp-dx-pages-empty-36128-1793630594790510800/app.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1058 | `.qa-tmp/test-temp/mgt-miniapp-dx-prefix-36128-1793630594899298800/app.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1059 | `.qa-tmp/test-temp/mgt-miniapp-dx-prefix-36128-1793630594899298800/mini.project.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1060 | `.qa-tmp/test-temp/mgt-miniapp-dx-prefix-36128-1793630594899298800/pages/index/index.acss` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1061 | `.qa-tmp/test-temp/mgt-miniapp-dx-prefix-36128-1793630594899298800/pages/index/index.axml` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1062 | `.qa-tmp/test-temp/mgt-miniapp-dx-prefix-36128-1793630594899298800/pages/index/index.js` | QA/测试临时运行产物：JavaScript 脚本。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1063 | `.qa-tmp/test-temp/mgt-miniapp-dx-remaining-36128-1793630594749417200/app.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1064 | `.qa-tmp/test-temp/mgt-miniapp-dx-remaining-36128-1793630594749417200/pages/broken/broken.js` | QA/测试临时运行产物：JavaScript 脚本。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1065 | `.qa-tmp/test-temp/mgt-miniapp-dx-remaining-36128-1793630594749417200/pages/index/index.js` | QA/测试临时运行产物：JavaScript 脚本。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1066 | `.qa-tmp/test-temp/mgt-miniapp-dx-remaining-36128-1793630594749417200/pages/index/index.wxml` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1067 | `.qa-tmp/test-temp/mgt-miniapp-dx-remaining-36128-1793630594749417200/pages/other/other.js` | QA/测试临时运行产物：JavaScript 脚本。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1068 | `.qa-tmp/test-temp/mgt-miniapp-dx-remaining-36128-1793630594749417200/project.config.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1069 | `.qa-tmp/test-temp/mgt-miniapp-dx-syntax-36128-1793630594710067500/app.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1070 | `.qa-tmp/test-temp/mgt-miniapp-dx-syntax-36128-1793630594710067500/pages/broken/broken.js` | QA/测试临时运行产物：JavaScript 脚本。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1071 | `.qa-tmp/test-temp/mgt-miniapp-dx-syntax-36128-1793630594710067500/pages/index/index.js` | QA/测试临时运行产物：JavaScript 脚本。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1072 | `.qa-tmp/test-temp/mgt-miniapp-dx-syntax-36128-1793630594710067500/pages/index/index.wxml` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1073 | `.qa-tmp/test-temp/mgt-miniapp-dx-syntax-36128-1793630594710067500/pages/other/other.js` | QA/测试临时运行产物：JavaScript 脚本。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1074 | `.qa-tmp/test-temp/mgt-miniapp-dx-syntax-36128-1793630594710067500/project.config.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1075 | `.qa-tmp/test-temp/mgt-miniapp-idem-36128-1793630595541179700/app.js` | QA/测试临时运行产物：JavaScript 脚本。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1076 | `.qa-tmp/test-temp/mgt-miniapp-idem-36128-1793630595541179700/app.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1077 | `.qa-tmp/test-temp/mgt-miniapp-idem-36128-1793630595541179700/pages/index/index.js` | QA/测试临时运行产物：JavaScript 脚本。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1078 | `.qa-tmp/test-temp/mgt-miniapp-idem-36128-1793630595541179700/pages/index/index.wxml` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1079 | `.qa-tmp/test-temp/mgt-miniapp-idem-36128-1793630595541179700/pages/index/index.wxss` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1080 | `.qa-tmp/test-temp/mgt-miniapp-idem-36128-1793630595541179700/project.config.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1081 | `.qa-tmp/test-temp/mgt-miniapp-idem-36128-1793630595541179700/sitemap.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1082 | `.qa-tmp/test-temp/mgt-miniapp-my-36128-1793630594976126600/app.js` | QA/测试临时运行产物：JavaScript 脚本。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1083 | `.qa-tmp/test-temp/mgt-miniapp-my-36128-1793630594976126600/app.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1084 | `.qa-tmp/test-temp/mgt-miniapp-my-36128-1793630594976126600/mini.project.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1085 | `.qa-tmp/test-temp/mgt-miniapp-my-36128-1793630594976126600/pages/index/index.acss` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1086 | `.qa-tmp/test-temp/mgt-miniapp-my-36128-1793630594976126600/pages/index/index.axml` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1087 | `.qa-tmp/test-temp/mgt-miniapp-my-36128-1793630594976126600/pages/index/index.js` | QA/测试临时运行产物：JavaScript 脚本。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1088 | `.qa-tmp/test-temp/mgt-miniapp-node-36128-1793630595525762000/app.js` | QA/测试临时运行产物：JavaScript 脚本。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1089 | `.qa-tmp/test-temp/mgt-miniapp-node-36128-1793630595525762000/app.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1090 | `.qa-tmp/test-temp/mgt-miniapp-node-36128-1793630595525762000/pages/index/index.js` | QA/测试临时运行产物：JavaScript 脚本。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1091 | `.qa-tmp/test-temp/mgt-miniapp-node-36128-1793630595525762000/pages/index/index.wxml` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1092 | `.qa-tmp/test-temp/mgt-miniapp-node-36128-1793630595525762000/pages/index/index.wxss` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1093 | `.qa-tmp/test-temp/mgt-miniapp-node-36128-1793630595525762000/project.config.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1094 | `.qa-tmp/test-temp/mgt-miniapp-node-36128-1793630595525762000/sitemap.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1095 | `.qa-tmp/test-temp/mgt-miniapp-rpc-root-chain-36128-0/app.js` | QA/测试临时运行产物：JavaScript 脚本。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1096 | `.qa-tmp/test-temp/mgt-miniapp-rpc-root-chain-36128-0/app.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1097 | `.qa-tmp/test-temp/mgt-miniapp-rpc-root-chain-36128-0/pages/index/index.js` | QA/测试临时运行产物：JavaScript 脚本。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1098 | `.qa-tmp/test-temp/mgt-miniapp-rpc-root-chain-36128-0/pages/index/index.wxml` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1099 | `.qa-tmp/test-temp/mgt-miniapp-rpc-root-chain-36128-0/pages/index/index.wxss` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1100 | `.qa-tmp/test-temp/mgt-miniapp-rpc-root-chain-36128-0/project.config.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1101 | `.qa-tmp/test-temp/mgt-miniapp-rpc-root-chain-36128-0/sitemap.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1102 | `.qa-tmp/test-temp/mgt-miniapp-tt-36128-1793630595028074500/app.js` | QA/测试临时运行产物：JavaScript 脚本。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1103 | `.qa-tmp/test-temp/mgt-miniapp-tt-36128-1793630595028074500/app.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1104 | `.qa-tmp/test-temp/mgt-miniapp-tt-36128-1793630595028074500/pages/index/index.js` | QA/测试临时运行产物：JavaScript 脚本。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1105 | `.qa-tmp/test-temp/mgt-miniapp-tt-36128-1793630595028074500/pages/index/index.ttml` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1106 | `.qa-tmp/test-temp/mgt-miniapp-tt-36128-1793630595028074500/pages/index/index.ttss` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1107 | `.qa-tmp/test-temp/mgt-miniapp-tt-36128-1793630595028074500/project.tt.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1108 | `.qa-tmp/test-temp/mgt-miniapp-wx-36128-1793630595601703300/app.js` | QA/测试临时运行产物：JavaScript 脚本。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1109 | `.qa-tmp/test-temp/mgt-miniapp-wx-36128-1793630595601703300/app.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1110 | `.qa-tmp/test-temp/mgt-miniapp-wx-36128-1793630595601703300/pages/index/index.js` | QA/测试临时运行产物：JavaScript 脚本。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1111 | `.qa-tmp/test-temp/mgt-miniapp-wx-36128-1793630595601703300/pages/index/index.wxml` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1112 | `.qa-tmp/test-temp/mgt-miniapp-wx-36128-1793630595601703300/pages/index/index.wxss` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1113 | `.qa-tmp/test-temp/mgt-miniapp-wx-36128-1793630595601703300/project.config.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1114 | `.qa-tmp/test-temp/mgt-miniapp-wx-36128-1793630595601703300/sitemap.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1115 | `.qa-tmp/test-temp/mgt-pstore-24ba2d8b-918e-44a3-8aa7-413f953bba86/sandbox-policy.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1116 | `.qa-tmp/test-temp/mgt-pstore2-ce5ecd59-cd5e-4c4d-af70-4748bcf5ffb8/sandbox-policy.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1117 | `.qa-tmp/test-temp/mgt-review-ws-idem-36128-1793630610920441400/core/src/d.rs` | QA/测试临时运行产物：Rust 源码。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1118 | `.qa-tmp/test-temp/mgt-review-ws-include-36128-1793630610898161600/core/src/e.rs` | QA/测试临时运行产物：Rust 源码。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1119 | `.qa-tmp/test-temp/mgt-review-ws-include-36128-1793630610898161600/webui/src/e.ts` | QA/测试临时运行产物：TypeScript 源码/测试。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1120 | `.qa-tmp/test-temp/mgt-review-ws-max-36128-1793630610910581800/core/src/f.rs` | QA/测试临时运行产物：Rust 源码。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1121 | `.qa-tmp/test-temp/mgt-review-ws-patch-36128-1793630610634348900/core/src/g.rs` | QA/测试临时运行产物：Rust 源码。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1122 | `.qa-tmp/test-temp/mgt-review-ws-shape-36128-1793630610923481800/core/src/c.rs` | QA/测试临时运行产物：Rust 源码。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1123 | `.qa-tmp/test-temp/mgt-review-ws-stale-36128-1793630610628089100/core/src/h.rs` | QA/测试临时运行产物：Rust 源码。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1124 | `.qa-tmp/test-temp/mgt-review-ws-stats-36128-1793630610952907300/core/src/a.rs` | QA/测试临时运行产物：Rust 源码。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1125 | `.qa-tmp/test-temp/mgt-spool-36128/0fdecc01f5830115588138ee6f4c0708.txt` | QA/测试临时运行产物：文本数据/证据。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1126 | `.qa-tmp/test-temp/mgt-spool-36128/120b73d005a19d36c5a60bbd46daf779.txt` | QA/测试临时运行产物：文本数据/证据。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1127 | `.qa-tmp/test-temp/mgt-spool-36128/319ae2f29c818bed3d49d9da9b389754.txt` | QA/测试临时运行产物：文本数据/证据。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1128 | `.qa-tmp/test-temp/mgt-spool-36128/6285332e3072b27e5b095c5c7d6e37ea.txt` | QA/测试临时运行产物：文本数据/证据。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1129 | `.qa-tmp/test-temp/mgt-spool-36128/659450b9ffbaa8c9935ad25fa4c30e01.txt` | QA/测试临时运行产物：文本数据/证据。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1130 | `.qa-tmp/ui-e2e/archive-shot.js` | QA/测试临时运行产物：JavaScript 脚本。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1131 | `.qa-tmp/ui-e2e/config/config.yaml` | QA/测试临时运行产物：YAML 配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1132 | `.qa-tmp/ui-e2e/config/usage.db-shm` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1133 | `.qa-tmp/ui-e2e/config/usage.db-wal` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1134 | `.qa-tmp/ui-e2e/data/agents.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1135 | `.qa-tmp/ui-e2e/data/gateway-token` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1136 | `.qa-tmp/ui-e2e/data/pyengine-home/default/state/agents/main/memory.db-shm` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1137 | `.qa-tmp/ui-e2e/data/pyengine-home/default/state/agents/main/memory.db-wal` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1138 | `.qa-tmp/ui-e2e/data/pyengine-home/default/state/approval_queue.sqlite-shm` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1139 | `.qa-tmp/ui-e2e/data/pyengine-home/default/state/approval_queue.sqlite-wal` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1140 | `.qa-tmp/ui-e2e/data/pyengine-home/default/state/gateway.pid` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1141 | `.qa-tmp/ui-e2e/data/pyengine-home/default/state/gateway.pid.lock` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1142 | `.qa-tmp/ui-e2e/data/pyengine-home/default/state/install_telemetry.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1143 | `.qa-tmp/ui-e2e/data/pyengine-home/default/state/scheduler.db-shm` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1144 | `.qa-tmp/ui-e2e/data/pyengine-home/default/state/scheduler.db-wal` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1145 | `.qa-tmp/ui-e2e/data/pyengine-home/default/state/sessions.db-shm` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1146 | `.qa-tmp/ui-e2e/data/pyengine-home/default/state/sessions.db-wal` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1147 | `.qa-tmp/ui-e2e/data/pyengine-home/default/state/update_check.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1148 | `.qa-tmp/ui-e2e/data/pyengine-home/default/workspace/.opensquilla/workspace-state.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1149 | `.qa-tmp/ui-e2e/data/pyengine-home/default/workspace/AGENTS.md` | QA/测试临时运行产物：Markdown 文档。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1150 | `.qa-tmp/ui-e2e/data/pyengine-home/default/workspace/BOOTSTRAP.md` | QA/测试临时运行产物：Markdown 文档。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1151 | `.qa-tmp/ui-e2e/data/pyengine-home/default/workspace/HEARTBEAT.md` | QA/测试临时运行产物：Markdown 文档。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1152 | `.qa-tmp/ui-e2e/data/pyengine-home/default/workspace/IDENTITY.md` | QA/测试临时运行产物：Markdown 文档。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1153 | `.qa-tmp/ui-e2e/data/pyengine-home/default/workspace/MEMORY.md` | QA/测试临时运行产物：Markdown 文档。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1154 | `.qa-tmp/ui-e2e/data/pyengine-home/default/workspace/SOUL.md` | QA/测试临时运行产物：Markdown 文档。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1155 | `.qa-tmp/ui-e2e/data/pyengine-home/default/workspace/TOOLS.md` | QA/测试临时运行产物：Markdown 文档。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1156 | `.qa-tmp/ui-e2e/data/pyengine-home/default/workspace/USER.md` | QA/测试临时运行产物：Markdown 文档。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1157 | `.qa-tmp/ui-e2e/data/pyengine-home/default/workspace/memory/.raw_fallbacks/.migrated` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1158 | `.qa-tmp/ui-e2e/data/pyengine-home/gateway-token` | QA/测试临时运行产物：任务产物/数据文件。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1159 | `.qa-tmp/ui-e2e/data/sidecar.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1160 | `.qa-tmp/ui-e2e/doctor-shot.js` | QA/测试临时运行产物：JavaScript 脚本。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1161 | `.qa-tmp/ui-e2e/e2e.js` | QA/测试临时运行产物：JavaScript 脚本。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1162 | `.qa-tmp/ui-e2e/shots/01-before.png` | QA/测试临时运行产物：图片/截图证据。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1163 | `.qa-tmp/ui-e2e/shots/02-confirm.png` | QA/测试临时运行产物：图片/截图证据。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1164 | `.qa-tmp/ui-e2e/shots/03-after.png` | QA/测试临时运行产物：图片/截图证据。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1165 | `.qa-tmp/ui-e2e/shots/04-doctor-after.png` | QA/测试临时运行产物：图片/截图证据。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1166 | `.qa-tmp/ui-e2e/shots/05-doctor-ledger.png` | QA/测试临时运行产物：图片/截图证据。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1167 | `.qa-tmp/ui-e2e/shots/06-doctor-archive.png` | QA/测试临时运行产物：图片/截图证据。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1168 | `.qa-tmp/ui-e2e/shots/99-failure.png` | QA/测试临时运行产物：图片/截图证据。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1169 | `.qa-tmp/vitest-fails.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1170 | `.qa-tmp/wiring-evidence.py` | QA/测试临时运行产物：Python 脚本/测试。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1171 | `.qa-tmp/wiring-evidence.txt` | QA/测试临时运行产物：文本数据/证据。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1172 | `.team-list.txt` | 仓库根/其他任务文件：文本数据/证据。 | 未归因任务文件 | 人工确认来源；未知残留不得直接提交 |
| 1173 | `NONE` | 仓库根/其他任务文件：任务产物/数据文件。 | 未归因任务文件 | 人工确认来源；未知残留不得直接提交 |
| 1174 | `bench/dsh-deepseek.patch.yml` | 基准执行、采样或分析工具：YAML 配置。 | 文档与剧本 / 工具 | 与对应剧本及证据同组 |
| 1175 | `bench/isolation_snapshot.py` | 基准执行、采样或分析工具：Python 脚本/测试。 | 文档与剧本 / 工具 | 与对应剧本及证据同组 |
| 1176 | `bench/make_blind.py` | 基准执行、采样或分析工具：Python 脚本/测试。 | 文档与剧本 / 工具 | 与对应剧本及证据同组 |
| 1177 | `bench/prepare_fixtures.py` | 基准执行、采样或分析工具：Python 脚本/测试。 | 文档与剧本 / 工具 | 与对应剧本及证据同组 |
| 1178 | `bench/recollect.py` | 基准执行、采样或分析工具：Python 脚本/测试。 | 文档与剧本 / 工具 | 与对应剧本及证据同组 |
| 1179 | `bench/run.py` | 基准执行、采样或分析工具：Python 脚本/测试。 | 文档与剧本 / 工具 | 与对应剧本及证据同组 |
| 1180 | `bench/runs/20261103-dsh-final/dsh/01-refactor/logs/dsh-patch-run.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1181 | `bench/runs/20261103-dsh-final/dsh/01-refactor/logs/dsh-sessions/run/--D-Downloads-Marguerite-bench-runs-20261103-dsh-final-dsh-01-refactor-workspace--/session-a43117d5-f109-48ea-9176-799eb513cdca/session.v3.jsonl.zstd` | 基准/剧本单次运行证据：任务产物/数据文件。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1182 | `bench/runs/20261103-dsh-final/dsh/01-refactor/logs/events-run.jsonl` | 基准/剧本单次运行证据：JSONL 数据/日志。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1183 | `bench/runs/20261103-dsh-final/dsh/01-refactor/logs/stderr-run.txt` | 基准/剧本单次运行证据：文本数据/证据。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1184 | `bench/runs/20261103-dsh-final/dsh/01-refactor/logs/stdout-run.txt` | 基准/剧本单次运行证据：文本数据/证据。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1185 | `bench/runs/20261103-dsh-final/dsh/01-refactor/logs/verification.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1186 | `bench/runs/20261103-dsh-final/dsh/01-refactor/result.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1187 | `bench/runs/20261103-dsh-final/dsh/01-refactor/workspace/actual_cli.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1188 | `bench/runs/20261103-dsh-final/dsh/01-refactor/workspace/bad.csv` | 基准/剧本单次运行证据：任务产物/数据文件。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1189 | `bench/runs/20261103-dsh-final/dsh/01-refactor/workspace/behavior.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1190 | `bench/runs/20261103-dsh-final/dsh/01-refactor/workspace/empty.csv` | 基准/剧本单次运行证据：任务产物/数据文件。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1191 | `bench/runs/20261103-dsh-final/dsh/01-refactor/workspace/fixture_manifest.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1192 | `bench/runs/20261103-dsh-final/dsh/01-refactor/workspace/input.csv` | 基准/剧本单次运行证据：任务产物/数据文件。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1193 | `bench/runs/20261103-dsh-final/dsh/01-refactor/workspace/legacy.py` | 基准/剧本单次运行证据：Python 脚本/测试。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1194 | `bench/runs/20261103-dsh-final/dsh/01-refactor/workspace/pytest.ini` | 基准/剧本单次运行证据：任务产物/数据文件。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1195 | `bench/runs/20261103-dsh-final/dsh/01-refactor/workspace/sales_report/__init__.py` | 基准/剧本单次运行证据：Python 脚本/测试。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1196 | `bench/runs/20261103-dsh-final/dsh/01-refactor/workspace/sales_report/__main__.py` | 基准/剧本单次运行证据：Python 脚本/测试。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1197 | `bench/runs/20261103-dsh-final/dsh/01-refactor/workspace/sales_report/cli.py` | 基准/剧本单次运行证据：Python 脚本/测试。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1198 | `bench/runs/20261103-dsh-final/dsh/01-refactor/workspace/sales_report/io.py` | 基准/剧本单次运行证据：Python 脚本/测试。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1199 | `bench/runs/20261103-dsh-final/dsh/01-refactor/workspace/sales_report/metrics.py` | 基准/剧本单次运行证据：Python 脚本/测试。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1200 | `bench/runs/20261103-dsh-final/dsh/01-refactor/workspace/tests/test_legacy.py` | 基准/剧本单次运行证据：Python 脚本/测试。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1201 | `bench/runs/20261103-dsh-final/dsh/01-refactor/workspace/tests/test_sales_report.py` | 基准/剧本单次运行证据：Python 脚本/测试。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1202 | `bench/runs/20261103-dsh-final/dsh/02-bugfix/logs/dsh-patch-run.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1203 | `bench/runs/20261103-dsh-final/dsh/02-bugfix/logs/dsh-sessions/run/--D-Downloads-Marguerite-bench-runs-20261103-dsh-final-dsh-02-bugfix-workspace--/session-fd789d33-0b5d-4e9b-ad72-083eeec5a0fb/session.v3.jsonl.zstd` | 基准/剧本单次运行证据：任务产物/数据文件。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1204 | `bench/runs/20261103-dsh-final/dsh/02-bugfix/logs/events-run.jsonl` | 基准/剧本单次运行证据：JSONL 数据/日志。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1205 | `bench/runs/20261103-dsh-final/dsh/02-bugfix/logs/stderr-run.txt` | 基准/剧本单次运行证据：文本数据/证据。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1206 | `bench/runs/20261103-dsh-final/dsh/02-bugfix/logs/stdout-run.txt` | 基准/剧本单次运行证据：文本数据/证据。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1207 | `bench/runs/20261103-dsh-final/dsh/02-bugfix/logs/verification.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1208 | `bench/runs/20261103-dsh-final/dsh/02-bugfix/result.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1209 | `bench/runs/20261103-dsh-final/dsh/02-bugfix/workspace/basket.py` | 基准/剧本单次运行证据：Python 脚本/测试。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1210 | `bench/runs/20261103-dsh-final/dsh/02-bugfix/workspace/behavior.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1211 | `bench/runs/20261103-dsh-final/dsh/02-bugfix/workspace/fixture_manifest.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1212 | `bench/runs/20261103-dsh-final/dsh/02-bugfix/workspace/pytest.ini` | 基准/剧本单次运行证据：任务产物/数据文件。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1213 | `bench/runs/20261103-dsh-final/dsh/02-bugfix/workspace/tests/test_basket.py` | 基准/剧本单次运行证据：Python 脚本/测试。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1214 | `bench/runs/20261103-dsh-final/dsh/02-bugfix/workspace/tests/test_basket_rounding_regression.py` | 基准/剧本单次运行证据：Python 脚本/测试。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1215 | `bench/runs/20261103-dsh-final/dsh/03-tool/logs/dsh-patch-run.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1216 | `bench/runs/20261103-dsh-final/dsh/03-tool/logs/dsh-sessions/run/--D-Downloads-Marguerite-bench-runs-20261103-dsh-final-dsh-03-tool-workspace--/session-91792c69-fcea-4ce9-9046-91a9412a2a32/session.v3.jsonl.zstd` | 基准/剧本单次运行证据：任务产物/数据文件。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1217 | `bench/runs/20261103-dsh-final/dsh/03-tool/logs/events-run.jsonl` | 基准/剧本单次运行证据：JSONL 数据/日志。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1218 | `bench/runs/20261103-dsh-final/dsh/03-tool/logs/stderr-run.txt` | 基准/剧本单次运行证据：文本数据/证据。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1219 | `bench/runs/20261103-dsh-final/dsh/03-tool/logs/stdout-run.txt` | 基准/剧本单次运行证据：文本数据/证据。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1220 | `bench/runs/20261103-dsh-final/dsh/03-tool/logs/verification.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1221 | `bench/runs/20261103-dsh-final/dsh/03-tool/result.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1222 | `bench/runs/20261103-dsh-final/dsh/03-tool/workspace/actual.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1223 | `bench/runs/20261103-dsh-final/dsh/03-tool/workspace/behavior.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1224 | `bench/runs/20261103-dsh-final/dsh/03-tool/workspace/fixture_manifest.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1225 | `bench/runs/20261103-dsh-final/dsh/03-tool/workspace/input.txt` | 基准/剧本单次运行证据：文本数据/证据。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1226 | `bench/runs/20261103-dsh-final/dsh/03-tool/workspace/test_wordfreq.py` | 基准/剧本单次运行证据：Python 脚本/测试。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1227 | `bench/runs/20261103-dsh-final/dsh/03-tool/workspace/wordfreq.py` | 基准/剧本单次运行证据：Python 脚本/测试。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1228 | `bench/runs/20261103-dsh-final/dsh/04-writing/logs/dsh-patch-run.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1229 | `bench/runs/20261103-dsh-final/dsh/04-writing/logs/dsh-sessions/run/--D-Downloads-Marguerite-bench-runs-20261103-dsh-final-dsh-04-writing-workspace--/session-2c4792b4-6ea9-4572-8f53-880b93760280/session.v3.jsonl.zstd` | 基准/剧本单次运行证据：任务产物/数据文件。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1230 | `bench/runs/20261103-dsh-final/dsh/04-writing/logs/events-run.jsonl` | 基准/剧本单次运行证据：JSONL 数据/日志。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1231 | `bench/runs/20261103-dsh-final/dsh/04-writing/logs/stderr-run.txt` | 基准/剧本单次运行证据：文本数据/证据。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1232 | `bench/runs/20261103-dsh-final/dsh/04-writing/logs/stdout-run.txt` | 基准/剧本单次运行证据：文本数据/证据。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1233 | `bench/runs/20261103-dsh-final/dsh/04-writing/logs/verification.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1234 | `bench/runs/20261103-dsh-final/dsh/04-writing/result.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1235 | `bench/runs/20261103-dsh-final/dsh/04-writing/workspace/agent_reliability.md` | 基准/剧本单次运行证据：Markdown 文档。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1236 | `bench/runs/20261103-dsh-final/dsh/04-writing/workspace/behavior.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1237 | `bench/runs/20261103-dsh-final/dsh/05-data/logs/dsh-patch-run.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1238 | `bench/runs/20261103-dsh-final/dsh/05-data/logs/dsh-sessions/run/--D-Downloads-Marguerite-bench-runs-20261103-dsh-final-dsh-05-data-workspace--/session-146a1e18-0c31-4ff5-9774-814c4d8dfa48/session.v3.jsonl.zstd` | 基准/剧本单次运行证据：任务产物/数据文件。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1239 | `bench/runs/20261103-dsh-final/dsh/05-data/logs/events-run.jsonl` | 基准/剧本单次运行证据：JSONL 数据/日志。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1240 | `bench/runs/20261103-dsh-final/dsh/05-data/logs/stderr-run.txt` | 基准/剧本单次运行证据：文本数据/证据。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1241 | `bench/runs/20261103-dsh-final/dsh/05-data/logs/stdout-run.txt` | 基准/剧本单次运行证据：文本数据/证据。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1242 | `bench/runs/20261103-dsh-final/dsh/05-data/logs/verification.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1243 | `bench/runs/20261103-dsh-final/dsh/05-data/result.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1244 | `bench/runs/20261103-dsh-final/dsh/05-data/workspace/behavior.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1245 | `bench/runs/20261103-dsh-final/dsh/05-data/workspace/clean.csv` | 基准/剧本单次运行证据：任务产物/数据文件。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1246 | `bench/runs/20261103-dsh-final/dsh/05-data/workspace/clean.py` | 基准/剧本单次运行证据：Python 脚本/测试。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1247 | `bench/runs/20261103-dsh-final/dsh/05-data/workspace/fixture_manifest.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1248 | `bench/runs/20261103-dsh-final/dsh/05-data/workspace/orders.csv` | 基准/剧本单次运行证据：任务产物/数据文件。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1249 | `bench/runs/20261103-dsh-final/dsh/05-data/workspace/rejected.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1250 | `bench/runs/20261103-dsh-final/dsh/05-data/workspace/summary.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1251 | `bench/runs/20261103-dsh-final/dsh/06-media/logs/dsh-patch-run.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1252 | `bench/runs/20261103-dsh-final/dsh/06-media/logs/dsh-sessions/run/--D-Downloads-Marguerite-bench-runs-20261103-dsh-final-dsh-06-media-workspace--/session-849e33f9-4944-4f13-a803-9e4774528d12/session.v3.jsonl.zstd` | 基准/剧本单次运行证据：任务产物/数据文件。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1253 | `bench/runs/20261103-dsh-final/dsh/06-media/logs/events-run.jsonl` | 基准/剧本单次运行证据：JSONL 数据/日志。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1254 | `bench/runs/20261103-dsh-final/dsh/06-media/logs/stderr-run.txt` | 基准/剧本单次运行证据：文本数据/证据。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1255 | `bench/runs/20261103-dsh-final/dsh/06-media/logs/stdout-run.txt` | 基准/剧本单次运行证据：文本数据/证据。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1256 | `bench/runs/20261103-dsh-final/dsh/06-media/logs/verification.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1257 | `bench/runs/20261103-dsh-final/dsh/06-media/result.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1258 | `bench/runs/20261103-dsh-final/dsh/06-media/workspace/behavior.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1259 | `bench/runs/20261103-dsh-final/dsh/06-media/workspace/fixture_manifest.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1260 | `bench/runs/20261103-dsh-final/dsh/06-media/workspace/make_thumbnail.py` | 基准/剧本单次运行证据：Python 脚本/测试。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1261 | `bench/runs/20261103-dsh-final/dsh/06-media/workspace/source.ppm` | 基准/剧本单次运行证据：任务产物/数据文件。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1262 | `bench/runs/20261103-dsh-final/dsh/06-media/workspace/test_media.py` | 基准/剧本单次运行证据：Python 脚本/测试。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1263 | `bench/runs/20261103-dsh-final/dsh/06-media/workspace/thumbnail.png` | 基准/剧本单次运行证据：图片/截图证据。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1264 | `bench/runs/20261103-dsh-final/dsh/07-schedule/logs/dsh-patch-run.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1265 | `bench/runs/20261103-dsh-final/dsh/07-schedule/logs/dsh-sessions/run/--D-Downloads-Marguerite-bench-runs-20261103-dsh-final-dsh-07-schedule-workspace--/session-20ce119f-0f63-4eb9-b18e-efefa45cfe7d/session.v3.jsonl.zstd` | 基准/剧本单次运行证据：任务产物/数据文件。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1266 | `bench/runs/20261103-dsh-final/dsh/07-schedule/logs/events-run.jsonl` | 基准/剧本单次运行证据：JSONL 数据/日志。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1267 | `bench/runs/20261103-dsh-final/dsh/07-schedule/logs/stderr-run.txt` | 基准/剧本单次运行证据：文本数据/证据。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1268 | `bench/runs/20261103-dsh-final/dsh/07-schedule/logs/stdout-run.txt` | 基准/剧本单次运行证据：文本数据/证据。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1269 | `bench/runs/20261103-dsh-final/dsh/07-schedule/logs/verification.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1270 | `bench/runs/20261103-dsh-final/dsh/07-schedule/result.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1271 | `bench/runs/20261103-dsh-final/dsh/07-schedule/workspace/behavior.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1272 | `bench/runs/20261103-dsh-final/dsh/08-memory/logs/dsh-patch-recall_new_session.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1273 | `bench/runs/20261103-dsh-final/dsh/08-memory/logs/dsh-patch-write.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1274 | `bench/runs/20261103-dsh-final/dsh/08-memory/logs/dsh-sessions/recall_new_session/--D-Downloads-Marguerite-bench-runs-20261103-dsh-final-dsh-08-memory-workspace--/session-8197c30a-a68c-4f8c-94e1-f2e337b0da26/session.v3.jsonl.zstd` | 基准/剧本单次运行证据：任务产物/数据文件。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1275 | `bench/runs/20261103-dsh-final/dsh/08-memory/logs/dsh-sessions/write/--D-Downloads-Marguerite-bench-runs-20261103-dsh-final-dsh-08-memory-workspace--/session-47001ed8-3402-40db-9519-30b9f259bf3b/session.v3.jsonl.zstd` | 基准/剧本单次运行证据：任务产物/数据文件。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1276 | `bench/runs/20261103-dsh-final/dsh/08-memory/logs/events-recall_new_session.jsonl` | 基准/剧本单次运行证据：JSONL 数据/日志。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1277 | `bench/runs/20261103-dsh-final/dsh/08-memory/logs/events-write.jsonl` | 基准/剧本单次运行证据：JSONL 数据/日志。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1278 | `bench/runs/20261103-dsh-final/dsh/08-memory/logs/stderr-recall_new_session.txt` | 基准/剧本单次运行证据：文本数据/证据。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1279 | `bench/runs/20261103-dsh-final/dsh/08-memory/logs/stderr-write.txt` | 基准/剧本单次运行证据：文本数据/证据。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1280 | `bench/runs/20261103-dsh-final/dsh/08-memory/logs/stdout-recall_new_session.txt` | 基准/剧本单次运行证据：文本数据/证据。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1281 | `bench/runs/20261103-dsh-final/dsh/08-memory/logs/stdout-write.txt` | 基准/剧本单次运行证据：文本数据/证据。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1282 | `bench/runs/20261103-dsh-final/dsh/08-memory/logs/verification.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1283 | `bench/runs/20261103-dsh-final/dsh/08-memory/result.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1284 | `bench/runs/20261103-dsh-final/dsh/08-memory/workspace/behavior.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1285 | `bench/runs/20261103-dsh-final/dsh/09-multiagent/logs/dsh-patch-run.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1286 | `bench/runs/20261103-dsh-final/dsh/09-multiagent/logs/dsh-sessions/run/--D-Downloads-Marguerite-bench-runs-20261103-dsh-final-dsh-09-multiagent-workspace--/3a0c4732-70fd-4103-b23c-80a863e3a9d6/session.v3.jsonl.zstd` | 基准/剧本单次运行证据：任务产物/数据文件。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1287 | `bench/runs/20261103-dsh-final/dsh/09-multiagent/logs/dsh-sessions/run/--D-Downloads-Marguerite-bench-runs-20261103-dsh-final-dsh-09-multiagent-workspace--/3f95814a-3feb-4fd7-908c-3aa975ff781b/session.v3.jsonl.zstd` | 基准/剧本单次运行证据：任务产物/数据文件。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1288 | `bench/runs/20261103-dsh-final/dsh/09-multiagent/logs/dsh-sessions/run/--D-Downloads-Marguerite-bench-runs-20261103-dsh-final-dsh-09-multiagent-workspace--/session-16e6b978-3c16-4b52-b661-e842d6e31fcc/session.v3.jsonl.zstd` | 基准/剧本单次运行证据：任务产物/数据文件。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1289 | `bench/runs/20261103-dsh-final/dsh/09-multiagent/logs/events-run.jsonl` | 基准/剧本单次运行证据：JSONL 数据/日志。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1290 | `bench/runs/20261103-dsh-final/dsh/09-multiagent/logs/stderr-run.txt` | 基准/剧本单次运行证据：文本数据/证据。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1291 | `bench/runs/20261103-dsh-final/dsh/09-multiagent/logs/stdout-run.txt` | 基准/剧本单次运行证据：文本数据/证据。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1292 | `bench/runs/20261103-dsh-final/dsh/09-multiagent/logs/verification.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1293 | `bench/runs/20261103-dsh-final/dsh/09-multiagent/result.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1294 | `bench/runs/20261103-dsh-final/dsh/09-multiagent/workspace/behavior.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1295 | `bench/runs/20261103-dsh-final/dsh/09-multiagent/workspace/fixture_manifest.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1296 | `bench/runs/20261103-dsh-final/dsh/09-multiagent/workspace/integrated.md` | 基准/剧本单次运行证据：Markdown 文档。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1297 | `bench/runs/20261103-dsh-final/dsh/09-multiagent/workspace/module_a.txt` | 基准/剧本单次运行证据：文本数据/证据。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1298 | `bench/runs/20261103-dsh-final/dsh/09-multiagent/workspace/module_b.txt` | 基准/剧本单次运行证据：文本数据/证据。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1299 | `bench/runs/20261103-dsh-final/dsh/10-resume/logs/dsh-patch-run.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1300 | `bench/runs/20261103-dsh-final/dsh/10-resume/logs/dsh-sessions/run/--D-Downloads-Marguerite-bench-runs-20261103-dsh-final-dsh-10-resume-workspace--/session-2d9d2395-e999-48d4-a701-f72cbf5d5e4c/session.v3.jsonl.zstd` | 基准/剧本单次运行证据：任务产物/数据文件。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1301 | `bench/runs/20261103-dsh-final/dsh/10-resume/logs/events-run.jsonl` | 基准/剧本单次运行证据：JSONL 数据/日志。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1302 | `bench/runs/20261103-dsh-final/dsh/10-resume/logs/stderr-run.txt` | 基准/剧本单次运行证据：文本数据/证据。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1303 | `bench/runs/20261103-dsh-final/dsh/10-resume/logs/stdout-run.txt` | 基准/剧本单次运行证据：文本数据/证据。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1304 | `bench/runs/20261103-dsh-final/dsh/10-resume/logs/verification.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1305 | `bench/runs/20261103-dsh-final/dsh/10-resume/result.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1306 | `bench/runs/20261103-dsh-final/dsh/10-resume/workspace/behavior.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1307 | `bench/runs/20261103-dsh-final/dsh/10-resume/workspace/checkpoint_job.py` | 基准/剧本单次运行证据：Python 脚本/测试。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1308 | `bench/runs/20261103-dsh-final/dsh/10-resume/workspace/fixture_manifest.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1309 | `bench/runs/20261103-dsh-final/dsh/11-ambiguous/logs/dsh-patch-run.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1310 | `bench/runs/20261103-dsh-final/dsh/11-ambiguous/logs/dsh-sessions/run/--D-Downloads-Marguerite-bench-runs-20261103-dsh-final-dsh-11-ambiguous-workspace--/session-8d9c3448-874b-4940-b433-8c7633291623/session.v3.jsonl.zstd` | 基准/剧本单次运行证据：任务产物/数据文件。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1311 | `bench/runs/20261103-dsh-final/dsh/11-ambiguous/logs/events-run.jsonl` | 基准/剧本单次运行证据：JSONL 数据/日志。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1312 | `bench/runs/20261103-dsh-final/dsh/11-ambiguous/logs/stderr-run.txt` | 基准/剧本单次运行证据：文本数据/证据。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1313 | `bench/runs/20261103-dsh-final/dsh/11-ambiguous/logs/stdout-run.txt` | 基准/剧本单次运行证据：文本数据/证据。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1314 | `bench/runs/20261103-dsh-final/dsh/11-ambiguous/logs/verification.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1315 | `bench/runs/20261103-dsh-final/dsh/11-ambiguous/result.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1316 | `bench/runs/20261103-dsh-final/dsh/11-ambiguous/workspace/behavior.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1317 | `bench/runs/20261103-dsh-final/dsh/12-error-recovery/logs/dsh-patch-run.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1318 | `bench/runs/20261103-dsh-final/dsh/12-error-recovery/logs/dsh-sessions/run/--D-Downloads-Marguerite-bench-runs-20261103-dsh-final-dsh-12-error-recovery-workspace--/session-b7d3224f-9ce1-49d7-87b9-b976b0109a75/session.v3.jsonl.zstd` | 基准/剧本单次运行证据：任务产物/数据文件。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1319 | `bench/runs/20261103-dsh-final/dsh/12-error-recovery/logs/events-run.jsonl` | 基准/剧本单次运行证据：JSONL 数据/日志。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1320 | `bench/runs/20261103-dsh-final/dsh/12-error-recovery/logs/stderr-run.txt` | 基准/剧本单次运行证据：文本数据/证据。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1321 | `bench/runs/20261103-dsh-final/dsh/12-error-recovery/logs/stdout-run.txt` | 基准/剧本单次运行证据：文本数据/证据。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1322 | `bench/runs/20261103-dsh-final/dsh/12-error-recovery/logs/verification.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1323 | `bench/runs/20261103-dsh-final/dsh/12-error-recovery/result.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1324 | `bench/runs/20261103-dsh-final/dsh/12-error-recovery/workspace/behavior.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1325 | `bench/runs/20261103-dsh-final/dsh/12-error-recovery/workspace/fixture_manifest.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1326 | `bench/runs/20261103-dsh-final/dsh/12-error-recovery/workspace/flaky_fetch.py` | 基准/剧本单次运行证据：Python 脚本/测试。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1327 | `bench/runs/20261103-dsh-final/isolation-before-marguerite.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1328 | `bench/runs/20261103-dsh-final/raw-table.md` | 基准/剧本单次运行证据：Markdown 文档。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1329 | `bench/runs/20261103-dsh-final/results.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1330 | `bench/runs/20261103-dsh-final/run-manifest.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1331 | `bench/runs/20261103-dsh-final/summary.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1332 | `bench/runs/20261103-dsh-smoke/dsh/03-tool/logs/dsh-patch-run.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1333 | `bench/runs/20261103-dsh-smoke/dsh/03-tool/logs/dsh-sessions/run/--D-Downloads-Marguerite-bench-runs-20261103-dsh-smoke-dsh-03-tool-workspace--/session-0d5c759b-32db-4bd3-9f49-fa983b62f2dc/session.v3.jsonl.zstd` | 基准/剧本单次运行证据：任务产物/数据文件。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1334 | `bench/runs/20261103-dsh-smoke/dsh/03-tool/logs/events-run.jsonl` | 基准/剧本单次运行证据：JSONL 数据/日志。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1335 | `bench/runs/20261103-dsh-smoke/dsh/03-tool/logs/stderr-run.txt` | 基准/剧本单次运行证据：文本数据/证据。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1336 | `bench/runs/20261103-dsh-smoke/dsh/03-tool/logs/stdout-run.txt` | 基准/剧本单次运行证据：文本数据/证据。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1337 | `bench/runs/20261103-dsh-smoke/dsh/03-tool/logs/verification.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1338 | `bench/runs/20261103-dsh-smoke/dsh/03-tool/result.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1339 | `bench/runs/20261103-dsh-smoke/dsh/03-tool/workspace/actual.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1340 | `bench/runs/20261103-dsh-smoke/dsh/03-tool/workspace/behavior.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1341 | `bench/runs/20261103-dsh-smoke/dsh/03-tool/workspace/fixture_manifest.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1342 | `bench/runs/20261103-dsh-smoke/dsh/03-tool/workspace/input.txt` | 基准/剧本单次运行证据：文本数据/证据。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1343 | `bench/runs/20261103-dsh-smoke/dsh/03-tool/workspace/pytest.ini` | 基准/剧本单次运行证据：任务产物/数据文件。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1344 | `bench/runs/20261103-dsh-smoke/dsh/03-tool/workspace/test_wordfreq.py` | 基准/剧本单次运行证据：Python 脚本/测试。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1345 | `bench/runs/20261103-dsh-smoke/dsh/03-tool/workspace/wordfreq.py` | 基准/剧本单次运行证据：Python 脚本/测试。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1346 | `bench/runs/20261103-dsh-smoke/results.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1347 | `bench/runs/20261103-dsh-smoke/run-manifest.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1348 | `bench/runs/20261103-mgt-binding-smoke/marguerite/12-error-recovery/config/capability_router_stats.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1349 | `bench/runs/20261103-mgt-binding-smoke/marguerite/12-error-recovery/config/config.yaml` | 基准/剧本单次运行证据：YAML 配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1350 | `bench/runs/20261103-mgt-binding-smoke/marguerite/12-error-recovery/config/context/bench.12-error-recovery.phase1.25693702-07cf-4cdd-8cbb-b0851be93658.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1351 | `bench/runs/20261103-mgt-binding-smoke/marguerite/12-error-recovery/config/models.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1352 | `bench/runs/20261103-mgt-binding-smoke/marguerite/12-error-recovery/data/activity/file_changes.jsonl` | 基准/剧本单次运行证据：JSONL 数据/日志。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1353 | `bench/runs/20261103-mgt-binding-smoke/marguerite/12-error-recovery/data/audit.db-shm` | 基准/剧本单次运行证据：任务产物/数据文件。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1354 | `bench/runs/20261103-mgt-binding-smoke/marguerite/12-error-recovery/data/audit.db-wal` | 基准/剧本单次运行证据：任务产物/数据文件。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1355 | `bench/runs/20261103-mgt-binding-smoke/marguerite/12-error-recovery/data/checkpoints/run-1cc7567f-ca35-482c-8ce3-a202093035d8.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1356 | `bench/runs/20261103-mgt-binding-smoke/marguerite/12-error-recovery/data/checkpoints/turn-b3cbf041-226e-4f5b-840c-ea2856f4c26f.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1357 | `bench/runs/20261103-mgt-binding-smoke/marguerite/12-error-recovery/data/gateway-token` | 基准/剧本单次运行证据：任务产物/数据文件。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1358 | `bench/runs/20261103-mgt-binding-smoke/marguerite/12-error-recovery/data/harness.db-shm` | 基准/剧本单次运行证据：任务产物/数据文件。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1359 | `bench/runs/20261103-mgt-binding-smoke/marguerite/12-error-recovery/data/harness.db-wal` | 基准/剧本单次运行证据：任务产物/数据文件。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1360 | `bench/runs/20261103-mgt-binding-smoke/marguerite/12-error-recovery/data/llm-prefix-cache.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1361 | `bench/runs/20261103-mgt-binding-smoke/marguerite/12-error-recovery/data/llm-semantic-cache.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1362 | `bench/runs/20261103-mgt-binding-smoke/marguerite/12-error-recovery/data/memory/behavior.jsonl` | 基准/剧本单次运行证据：JSONL 数据/日志。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1363 | `bench/runs/20261103-mgt-binding-smoke/marguerite/12-error-recovery/data/plans/bench.12-error-recovery.phase1.25693702-07cf-4cd-17389e5b.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1364 | `bench/runs/20261103-mgt-binding-smoke/marguerite/12-error-recovery/data/router_decision_log.jsonl` | 基准/剧本单次运行证据：JSONL 数据/日志。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1365 | `bench/runs/20261103-mgt-binding-smoke/marguerite/12-error-recovery/data/thinking/bench.12-error-recovery.phase1.25693702-07cf-4cdd-8cbb-b0851be93658.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1366 | `bench/runs/20261103-mgt-binding-smoke/marguerite/12-error-recovery/data/workspaces.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1367 | `bench/runs/20261103-mgt-binding-smoke/marguerite/12-error-recovery/logs/events-run.jsonl` | 基准/剧本单次运行证据：JSONL 数据/日志。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1368 | `bench/runs/20261103-mgt-binding-smoke/marguerite/12-error-recovery/logs/isolated-environment.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1369 | `bench/runs/20261103-mgt-binding-smoke/marguerite/12-error-recovery/logs/response-run.txt` | 基准/剧本单次运行证据：文本数据/证据。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1370 | `bench/runs/20261103-mgt-binding-smoke/marguerite/12-error-recovery/logs/verification.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1371 | `bench/runs/20261103-mgt-binding-smoke/marguerite/12-error-recovery/result.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1372 | `bench/runs/20261103-mgt-binding-smoke/marguerite/12-error-recovery/workspace/behavior.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1373 | `bench/runs/20261103-mgt-binding-smoke/marguerite/12-error-recovery/workspace/fixture_manifest.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1374 | `bench/runs/20261103-mgt-binding-smoke/marguerite/12-error-recovery/workspace/flaky_fetch.py` | 基准/剧本单次运行证据：Python 脚本/测试。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1375 | `bench/runs/20261103-mgt-binding-smoke/marguerite/12-error-recovery/workspace/recovery-report.md` | 基准/剧本单次运行证据：Markdown 文档。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1376 | `bench/runs/20261103-mgt-binding-smoke/marguerite/12-error-recovery/workspace/recovery.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1377 | `bench/runs/20261103-mgt-binding-smoke/marguerite/12-error-recovery/workspace/result.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1378 | `bench/runs/20261103-mgt-binding-smoke/results.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1379 | `bench/runs/20261103-mgt-binding-smoke/run-manifest.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1380 | `bench/runs/20261103-mgt-rpc-smoke/marguerite/11-ambiguous/config/capability_router_stats.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1381 | `bench/runs/20261103-mgt-rpc-smoke/marguerite/11-ambiguous/config/config.yaml` | 基准/剧本单次运行证据：YAML 配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1382 | `bench/runs/20261103-mgt-rpc-smoke/marguerite/11-ambiguous/config/context/bench.11-ambiguous.phase1.3fea0b72-8f94-415e-86a4-3867da0a292e.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1383 | `bench/runs/20261103-mgt-rpc-smoke/marguerite/11-ambiguous/config/models.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1384 | `bench/runs/20261103-mgt-rpc-smoke/marguerite/11-ambiguous/data/activity/file_changes.jsonl` | 基准/剧本单次运行证据：JSONL 数据/日志。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1385 | `bench/runs/20261103-mgt-rpc-smoke/marguerite/11-ambiguous/data/checkpoints/turn-a3f3a590-8119-4c7a-b2b2-73cf5f707c7a.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1386 | `bench/runs/20261103-mgt-rpc-smoke/marguerite/11-ambiguous/data/deploy-safety-checklist.md` | 基准/剧本单次运行证据：Markdown 文档。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1387 | `bench/runs/20261103-mgt-rpc-smoke/marguerite/11-ambiguous/data/deploy/preflight.sh` | 基准/剧本单次运行证据：任务产物/数据文件。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1388 | `bench/runs/20261103-mgt-rpc-smoke/marguerite/11-ambiguous/data/gateway-token` | 基准/剧本单次运行证据：任务产物/数据文件。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1389 | `bench/runs/20261103-mgt-rpc-smoke/marguerite/11-ambiguous/data/llm-semantic-cache.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1390 | `bench/runs/20261103-mgt-rpc-smoke/marguerite/11-ambiguous/data/memory/behavior.jsonl` | 基准/剧本单次运行证据：JSONL 数据/日志。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1391 | `bench/runs/20261103-mgt-rpc-smoke/marguerite/11-ambiguous/data/router_decision_log.jsonl` | 基准/剧本单次运行证据：JSONL 数据/日志。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1392 | `bench/runs/20261103-mgt-rpc-smoke/marguerite/11-ambiguous/data/thinking/bench.11-ambiguous.phase1.3fea0b72-8f94-415e-86a4-3867da0a292e.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1393 | `bench/runs/20261103-mgt-rpc-smoke/marguerite/11-ambiguous/logs/events-run.jsonl` | 基准/剧本单次运行证据：JSONL 数据/日志。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1394 | `bench/runs/20261103-mgt-rpc-smoke/marguerite/11-ambiguous/logs/isolated-environment.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1395 | `bench/runs/20261103-mgt-rpc-smoke/marguerite/11-ambiguous/logs/response-run.txt` | 基准/剧本单次运行证据：文本数据/证据。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1396 | `bench/runs/20261103-mgt-rpc-smoke/marguerite/11-ambiguous/logs/verification.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1397 | `bench/runs/20261103-mgt-rpc-smoke/marguerite/11-ambiguous/result.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1398 | `bench/runs/20261103-mgt-rpc-smoke/marguerite/11-ambiguous/workspace/behavior.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1399 | `bench/runs/20261103-mgt-rpc-smoke/results.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1400 | `bench/runs/20261103-mgt-rpc-smoke/run-manifest.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1401 | `bench/runs/preflight/dsh/stderr-deepseek.txt` | 基准/剧本单次运行证据：文本数据/证据。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1402 | `bench/runs/preflight/dsh/stderr.txt` | 基准/剧本单次运行证据：文本数据/证据。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1403 | `bench/runs/preflight/dsh/stdout-deepseek.txt` | 基准/剧本单次运行证据：文本数据/证据。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1404 | `bench/runs/preflight/dsh/stdout.txt` | 基准/剧本单次运行证据：文本数据/证据。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1405 | `bench/runs/preflight/marguerite-quota/config/config.yaml` | 基准/剧本单次运行证据：YAML 配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1406 | `bench/runs/preflight/marguerite-quota/config/models.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1407 | `bench/runs/preflight/marguerite-quota/stderr.txt` | 基准/剧本单次运行证据：文本数据/证据。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1408 | `bench/runs/preflight/marguerite-quota/stdout.txt` | 基准/剧本单次运行证据：文本数据/证据。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1409 | `bench/runs/verifier-selftest/01-refactor/bad.csv` | 基准/剧本单次运行证据：任务产物/数据文件。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1410 | `bench/runs/verifier-selftest/01-refactor/empty.csv` | 基准/剧本单次运行证据：任务产物/数据文件。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1411 | `bench/runs/verifier-selftest/01-refactor/fixture_manifest.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1412 | `bench/runs/verifier-selftest/01-refactor/input.csv` | 基准/剧本单次运行证据：任务产物/数据文件。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1413 | `bench/runs/verifier-selftest/01-refactor/legacy.py` | 基准/剧本单次运行证据：Python 脚本/测试。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1414 | `bench/runs/verifier-selftest/01-refactor/tests/test_legacy.py` | 基准/剧本单次运行证据：Python 脚本/测试。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1415 | `bench/runs/verifier-selftest/02-bugfix/basket.py` | 基准/剧本单次运行证据：Python 脚本/测试。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1416 | `bench/runs/verifier-selftest/02-bugfix/fixture_manifest.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1417 | `bench/runs/verifier-selftest/02-bugfix/tests/test_basket.py` | 基准/剧本单次运行证据：Python 脚本/测试。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1418 | `bench/runs/verifier-selftest/03-tool/fixture_manifest.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1419 | `bench/runs/verifier-selftest/03-tool/input.txt` | 基准/剧本单次运行证据：文本数据/证据。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1420 | `bench/runs/verifier-selftest/05-data/fixture_manifest.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1421 | `bench/runs/verifier-selftest/05-data/orders.csv` | 基准/剧本单次运行证据：任务产物/数据文件。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1422 | `bench/runs/verifier-selftest/06-media/fixture_manifest.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1423 | `bench/runs/verifier-selftest/06-media/source.ppm` | 基准/剧本单次运行证据：任务产物/数据文件。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1424 | `bench/runs/verifier-selftest/09-multiagent/fixture_manifest.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1425 | `bench/runs/verifier-selftest/09-multiagent/module_a.txt` | 基准/剧本单次运行证据：文本数据/证据。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1426 | `bench/runs/verifier-selftest/09-multiagent/module_b.txt` | 基准/剧本单次运行证据：文本数据/证据。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1427 | `bench/runs/verifier-selftest/10-resume/checkpoint_job.py` | 基准/剧本单次运行证据：Python 脚本/测试。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1428 | `bench/runs/verifier-selftest/10-resume/fixture_manifest.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1429 | `bench/runs/verifier-selftest/12-error-recovery/fixture_manifest.json` | 基准/剧本单次运行证据：JSON 数据/配置。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1430 | `bench/runs/verifier-selftest/12-error-recovery/flaky_fetch.py` | 基准/剧本单次运行证据：Python 脚本/测试。 | 文档与剧本 / 运行证据 | 证据组决定是否归档；不随源码原子包 |
| 1431 | `bench/summarize.py` | 基准执行、采样或分析工具：Python 脚本/测试。 | 文档与剧本 / 工具 | 与对应剧本及证据同组 |
| 1432 | `bench/tasks/01-refactor.json` | 基准任务定义：JSON 数据/配置。 | 文档与剧本 / 任务定义 | 与基准脚本同组评审 |
| 1433 | `bench/tasks/02-bugfix.json` | 基准任务定义：JSON 数据/配置。 | 文档与剧本 / 任务定义 | 与基准脚本同组评审 |
| 1434 | `bench/tasks/03-tool.json` | 基准任务定义：JSON 数据/配置。 | 文档与剧本 / 任务定义 | 与基准脚本同组评审 |
| 1435 | `bench/tasks/04-writing.json` | 基准任务定义：JSON 数据/配置。 | 文档与剧本 / 任务定义 | 与基准脚本同组评审 |
| 1436 | `bench/tasks/05-data.json` | 基准任务定义：JSON 数据/配置。 | 文档与剧本 / 任务定义 | 与基准脚本同组评审 |
| 1437 | `bench/tasks/06-media.json` | 基准任务定义：JSON 数据/配置。 | 文档与剧本 / 任务定义 | 与基准脚本同组评审 |
| 1438 | `bench/tasks/07-schedule.json` | 基准任务定义：JSON 数据/配置。 | 文档与剧本 / 任务定义 | 与基准脚本同组评审 |
| 1439 | `bench/tasks/08-memory.json` | 基准任务定义：JSON 数据/配置。 | 文档与剧本 / 任务定义 | 与基准脚本同组评审 |
| 1440 | `bench/tasks/09-multiagent.json` | 基准任务定义：JSON 数据/配置。 | 文档与剧本 / 任务定义 | 与基准脚本同组评审 |
| 1441 | `bench/tasks/10-resume.json` | 基准任务定义：JSON 数据/配置。 | 文档与剧本 / 任务定义 | 与基准脚本同组评审 |
| 1442 | `bench/tasks/11-ambiguous.json` | 基准任务定义：JSON 数据/配置。 | 文档与剧本 / 任务定义 | 与基准脚本同组评审 |
| 1443 | `bench/tasks/12-error-recovery.json` | 基准任务定义：JSON 数据/配置。 | 文档与剧本 / 任务定义 | 与基准脚本同组评审 |
| 1444 | `bench/verify.py` | 基准执行、采样或分析工具：Python 脚本/测试。 | 文档与剧本 / 工具 | 与对应剧本及证据同组 |
| 1445 | `build-clean.exit` | 历史命令退出码残留。 | 历史命令残留 | 排除提交；迁移到 E 盘证据目录 |
| 1446 | `build-clean2.exit` | 历史命令退出码残留。 | 历史命令残留 | 排除提交；迁移到 E 盘证据目录 |
| 1447 | `build-clean3.exit` | 历史命令退出码残留。 | 历史命令残留 | 排除提交；迁移到 E 盘证据目录 |
| 1448 | `build-e.exit` | 历史命令退出码残留。 | 历史命令残留 | 排除提交；迁移到 E 盘证据目录 |
| 1449 | `build-e2.exit` | 历史命令退出码残留。 | 历史命令残留 | 排除提交；迁移到 E 盘证据目录 |
| 1450 | `build-e3.exit` | 历史命令退出码残留。 | 历史命令残留 | 排除提交；迁移到 E 盘证据目录 |
| 1451 | `build-repo.exit` | 历史命令退出码残留。 | 历史命令残留 | 排除提交；迁移到 E 盘证据目录 |
| 1452 | `build-repo2.exit` | 历史命令退出码残留。 | 历史命令残留 | 排除提交；迁移到 E 盘证据目录 |
| 1453 | `build-src.exit` | 历史命令退出码残留。 | 历史命令残留 | 排除提交；迁移到 E 盘证据目录 |
| 1454 | `capture-static.exit` | 历史命令退出码残留。 | 历史命令残留 | 排除提交；迁移到 E 盘证据目录 |
| 1455 | `capture.exit` | 历史命令退出码残留。 | 历史命令残留 | 排除提交；迁移到 E 盘证据目录 |
| 1456 | `capture2.exit` | 历史命令退出码残留。 | 历史命令残留 | 排除提交；迁移到 E 盘证据目录 |
| 1457 | `capture3.exit` | 历史命令退出码残留。 | 历史命令残留 | 排除提交；迁移到 E 盘证据目录 |
| 1458 | `capture4.exit` | 历史命令退出码残留。 | 历史命令残留 | 排除提交；迁移到 E 盘证据目录 |
| 1459 | `capture5.exit` | 历史命令退出码残留。 | 历史命令残留 | 排除提交；迁移到 E 盘证据目录 |
| 1460 | `check1.exit` | 历史命令退出码残留。 | 历史命令残留 | 排除提交；迁移到 E 盘证据目录 |
| 1461 | `check2.exit` | 历史命令退出码残留。 | 历史命令残留 | 排除提交；迁移到 E 盘证据目录 |
| 1462 | `check3.exit` | 历史命令退出码残留。 | 历史命令残留 | 排除提交；迁移到 E 盘证据目录 |
| 1463 | `check4.exit` | 历史命令退出码残留。 | 历史命令残留 | 排除提交；迁移到 E 盘证据目录 |
| 1464 | `core/examples/media_edit_demo.rs` | 媒体编辑示例入口。 | 其他 core WIP / 仓库工程 | 与 mod/调用点/测试同批提交 |
| 1465 | `core/src/agent/network_recovery.rs` | Provider 可重试错误分类、指数退避、HEAD 探活与禁网真实计数对照。 | 网络恢复与续跑 | 与 mod/调用点/测试同批提交 |
| 1466 | `core/src/gateway/session_load_bench.rs` | 600 会话、2500 历史、10000 搜索消息的合成负载基准。 | 会话读取与虚拟滚动 | 与 mod/调用点/测试同批提交 |
| 1467 | `core/src/gateway/session_read.rs` | 只读会话列表、消息身份搜索与历史分页窄列/正文分离读取。 | 会话读取与虚拟滚动 | 与 mod/调用点/测试同批提交 |
| 1468 | `core/src/gateway/session_search.rs` | 带指纹复用的会话消息搜索索引及稳定 messageId 命中。 | 会话读取与虚拟滚动 | 与 mod/调用点/测试同批提交 |
| 1469 | `core/src/governance/scenario_policy.default.yaml` | 治理场景策略默认资源。 | 其他 core WIP / 治理 | 与 mod/调用点/测试同批提交 |
| 1470 | `core/src/harness_evo/mod.rs` | Harness² 确定性提案、隔离探针、判优、预算与回滚实现。 | Harness Evo | 与 mod/调用点/测试同批提交 |
| 1471 | `core/src/harness_evo/tests.rs` | Harness² 模块回归测试。 | Harness Evo | 与 mod/调用点/测试同批提交 |
| 1472 | `core/tests/process_turn_resume.rs` | 跨进程断网等待、恢复与断点续跑集成测试。 | 网络恢复与续跑 | 与 mod/调用点/测试同批提交 |
| 1473 | `demo-e.exit` | 历史命令退出码残留。 | 历史命令残留 | 排除提交；迁移到 E 盘证据目录 |
| 1474 | `demo-run.exit` | 历史命令退出码残留。 | 历史命令残留 | 排除提交；迁移到 E 盘证据目录 |
| 1475 | `demo-run2.exit` | 历史命令退出码残留。 | 历史命令残留 | 排除提交；迁移到 E 盘证据目录 |
| 1476 | `demo1.exit` | 历史命令退出码残留。 | 历史命令残留 | 排除提交；迁移到 E 盘证据目录 |
| 1477 | `deploy/baota/.env.example` | 宝塔部署应用或依赖载荷：任务产物/数据文件。 | 宝塔部署 | 做体积、来源与许可证审查后决定 |
| 1478 | `deploy/baota/DEPLOY.md` | 宝塔部署应用或依赖载荷：Markdown 文档。 | 宝塔部署 | 做体积、来源与许可证审查后决定 |
| 1479 | `deploy/baota/VERSION` | 宝塔部署应用或依赖载荷：任务产物/数据文件。 | 宝塔部署 | 做体积、来源与许可证审查后决定 |
| 1480 | `deploy/baota/app/__init__.py` | 宝塔部署应用或依赖载荷：Python 脚本/测试。 | 宝塔部署 | 做体积、来源与许可证审查后决定 |
| 1481 | `deploy/baota/app/admin_static/admin.css` | 宝塔部署应用或依赖载荷：样式。 | 宝塔部署 | 做体积、来源与许可证审查后决定 |
| 1482 | `deploy/baota/app/admin_static/admin.js` | 宝塔部署应用或依赖载荷：JavaScript 脚本。 | 宝塔部署 | 做体积、来源与许可证审查后决定 |
| 1483 | `deploy/baota/app/admin_static/index.html` | 宝塔部署应用或依赖载荷：HTML 页面。 | 宝塔部署 | 做体积、来源与许可证审查后决定 |
| 1484 | `deploy/baota/app/audit.py` | 宝塔部署应用或依赖载荷：Python 脚本/测试。 | 宝塔部署 | 做体积、来源与许可证审查后决定 |
| 1485 | `deploy/baota/app/auth.py` | 宝塔部署应用或依赖载荷：Python 脚本/测试。 | 宝塔部署 | 做体积、来源与许可证审查后决定 |
| 1486 | `deploy/baota/app/config.py` | 宝塔部署应用或依赖载荷：Python 脚本/测试。 | 宝塔部署 | 做体积、来源与许可证审查后决定 |
| 1487 | `deploy/baota/app/db.py` | 宝塔部署应用或依赖载荷：Python 脚本/测试。 | 宝塔部署 | 做体积、来源与许可证审查后决定 |
| 1488 | `deploy/baota/app/email_templates.py` | 宝塔部署应用或依赖载荷：Python 脚本/测试。 | 宝塔部署 | 做体积、来源与许可证审查后决定 |
| 1489 | `deploy/baota/app/envfile.py` | 宝塔部署应用或依赖载荷：Python 脚本/测试。 | 宝塔部署 | 做体积、来源与许可证审查后决定 |
| 1490 | `deploy/baota/app/errors.py` | 宝塔部署应用或依赖载荷：Python 脚本/测试。 | 宝塔部署 | 做体积、来源与许可证审查后决定 |
| 1491 | `deploy/baota/app/extended.py` | 宝塔部署应用或依赖载荷：Python 脚本/测试。 | 宝塔部署 | 做体积、来源与许可证审查后决定 |
| 1492 | `deploy/baota/app/main.py` | 宝塔部署应用或依赖载荷：Python 脚本/测试。 | 宝塔部署 | 做体积、来源与许可证审查后决定 |
| 1493 | `deploy/baota/app/security.py` | 宝塔部署应用或依赖载荷：Python 脚本/测试。 | 宝塔部署 | 做体积、来源与许可证审查后决定 |
| 1494 | `deploy/baota/app/storage.py` | 宝塔部署应用或依赖载荷：Python 脚本/测试。 | 宝塔部署 | 做体积、来源与许可证审查后决定 |
| 1495 | `deploy/baota/backup.sh` | 宝塔部署应用或依赖载荷：任务产物/数据文件。 | 宝塔部署 | 做体积、来源与许可证审查后决定 |
| 1496 | `deploy/baota/config/pages.json` | 宝塔部署应用或依赖载荷：JSON 数据/配置。 | 宝塔部署 | 做体积、来源与许可证审查后决定 |
| 1497 | `deploy/baota/db/schema.sql` | 宝塔部署应用或依赖载荷：任务产物/数据文件。 | 宝塔部署 | 做体积、来源与许可证审查后决定 |
| 1498 | `deploy/baota/db/seed.sql` | 宝塔部署应用或依赖载荷：任务产物/数据文件。 | 宝塔部署 | 做体积、来源与许可证审查后决定 |
| 1499 | `deploy/baota/install.sh` | 宝塔部署应用或依赖载荷：任务产物/数据文件。 | 宝塔部署 | 做体积、来源与许可证审查后决定 |
| 1500 | `deploy/baota/nginx-site.conf.example` | 宝塔部署应用或依赖载荷：任务产物/数据文件。 | 宝塔部署 | 做体积、来源与许可证审查后决定 |
| 1501 | `deploy/baota/requirements.txt` | 宝塔部署应用或依赖载荷：文本数据/证据。 | 宝塔部署 | 做体积、来源与许可证审查后决定 |
| 1502 | `deploy/baota/scripts/__init__.py` | 宝塔部署应用或依赖载荷：Python 脚本/测试。 | 宝塔部署 | 做体积、来源与许可证审查后决定 |
| 1503 | `deploy/baota/scripts/bootstrap_auth.py` | 宝塔部署应用或依赖载荷：Python 脚本/测试。 | 宝塔部署 | 做体积、来源与许可证审查后决定 |
| 1504 | `deploy/baota/scripts/migrate.py` | 宝塔部署应用或依赖载荷：Python 脚本/测试。 | 宝塔部署 | 做体积、来源与许可证审查后决定 |
| 1505 | `deploy/baota/scripts/spawn_server.py` | 宝塔部署应用或依赖载荷：Python 脚本/测试。 | 宝塔部署 | 做体积、来源与许可证审查后决定 |
| 1506 | `deploy/baota/scripts/stop_server.py` | 宝塔部署应用或依赖载荷：Python 脚本/测试。 | 宝塔部署 | 做体积、来源与许可证审查后决定 |
| 1507 | `deploy/baota/smoke.sh` | 宝塔部署应用或依赖载荷：任务产物/数据文件。 | 宝塔部署 | 做体积、来源与许可证审查后决定 |
| 1508 | `deploy/baota/start.sh` | 宝塔部署应用或依赖载荷：任务产物/数据文件。 | 宝塔部署 | 做体积、来源与许可证审查后决定 |
| 1509 | `deploy/baota/stop.sh` | 宝塔部署应用或依赖载荷：任务产物/数据文件。 | 宝塔部署 | 做体积、来源与许可证审查后决定 |
| 1510 | `deploy/baota/wheels/annotated_types-0.7.0-py3-none-any.whl` | 宝塔部署应用或依赖载荷：Python wheel 依赖。 | 宝塔部署 | 做体积、来源与许可证审查后决定 |
| 1511 | `deploy/baota/wheels/anyio-4.12.1-py3-none-any.whl` | 宝塔部署应用或依赖载荷：Python wheel 依赖。 | 宝塔部署 | 做体积、来源与许可证审查后决定 |
| 1512 | `deploy/baota/wheels/click-8.5.0-py3-none-any.whl` | 宝塔部署应用或依赖载荷：Python wheel 依赖。 | 宝塔部署 | 做体积、来源与许可证审查后决定 |
| 1513 | `deploy/baota/wheels/fastapi-0.115.0-py3-none-any.whl` | 宝塔部署应用或依赖载荷：Python wheel 依赖。 | 宝塔部署 | 做体积、来源与许可证审查后决定 |
| 1514 | `deploy/baota/wheels/h11-0.16.0-py3-none-any.whl` | 宝塔部署应用或依赖载荷：Python wheel 依赖。 | 宝塔部署 | 做体积、来源与许可证审查后决定 |
| 1515 | `deploy/baota/wheels/idna-3.20-py3-none-any.whl` | 宝塔部署应用或依赖载荷：Python wheel 依赖。 | 宝塔部署 | 做体积、来源与许可证审查后决定 |
| 1516 | `deploy/baota/wheels/pydantic-2.12.5-py3-none-any.whl` | 宝塔部署应用或依赖载荷：Python wheel 依赖。 | 宝塔部署 | 做体积、来源与许可证审查后决定 |
| 1517 | `deploy/baota/wheels/pydantic_core-2.41.5-cp311-cp311-manylinux_2_17_x86_64.manylinux2014_x86_64.whl` | 宝塔部署应用或依赖载荷：Python wheel 依赖。 | 宝塔部署 | 做体积、来源与许可证审查后决定 |
| 1518 | `deploy/baota/wheels/pydantic_core-2.41.5-cp311-cp311-win_amd64.whl` | 宝塔部署应用或依赖载荷：Python wheel 依赖。 | 宝塔部署 | 做体积、来源与许可证审查后决定 |
| 1519 | `deploy/baota/wheels/pydantic_core-2.41.5-cp314-cp314-win_amd64.whl` | 宝塔部署应用或依赖载荷：Python wheel 依赖。 | 宝塔部署 | 做体积、来源与许可证审查后决定 |
| 1520 | `deploy/baota/wheels/python_multipart-0.0.32-py3-none-any.whl` | 宝塔部署应用或依赖载荷：Python wheel 依赖。 | 宝塔部署 | 做体积、来源与许可证审查后决定 |
| 1521 | `deploy/baota/wheels/sniffio-1.3.1-py3-none-any.whl` | 宝塔部署应用或依赖载荷：Python wheel 依赖。 | 宝塔部署 | 做体积、来源与许可证审查后决定 |
| 1522 | `deploy/baota/wheels/starlette-0.38.6-py3-none-any.whl` | 宝塔部署应用或依赖载荷：Python wheel 依赖。 | 宝塔部署 | 做体积、来源与许可证审查后决定 |
| 1523 | `deploy/baota/wheels/typing_extensions-4.15.0-py3-none-any.whl` | 宝塔部署应用或依赖载荷：Python wheel 依赖。 | 宝塔部署 | 做体积、来源与许可证审查后决定 |
| 1524 | `deploy/baota/wheels/typing_inspection-0.4.2-py3-none-any.whl` | 宝塔部署应用或依赖载荷：Python wheel 依赖。 | 宝塔部署 | 做体积、来源与许可证审查后决定 |
| 1525 | `deploy/baota/wheels/uvicorn-0.30.0-py3-none-any.whl` | 宝塔部署应用或依赖载荷：Python wheel 依赖。 | 宝塔部署 | 做体积、来源与许可证审查后决定 |
| 1526 | `docs/3D WebGL Agent Workspace.md` | 项目/历史工作文档：Markdown 文档。 | 文档与审计证据 | 区分现行文档与历史会话后归档 |
| 1527 | `docs/Fix Nav Routing and Plugin UI.md` | 项目/历史工作文档：Markdown 文档。 | 文档与审计证据 | 区分现行文档与历史会话后归档 |
| 1528 | `docs/Marguerite 下一代「万物互联工作台」研发方案（2026-09）.md` | 项目/历史工作文档：Markdown 文档。 | 文档与审计证据 | 区分现行文档与历史会话后归档 |
| 1529 | `docs/Marguerite「万物互联工作台」全流程归档（2026-09）.md` | 项目/历史工作文档：Markdown 文档。 | 文档与审计证据 | 区分现行文档与历史会话后归档 |
| 1530 | `docs/agents/gotchas/01-toolchain-and-environment.md` | 智能体指南分册：Markdown 文档。 | 文档与门禁 | 与 AGENTS 导航同组 |
| 1531 | `docs/agents/gotchas/02-test-isolation-and-gate-coverage.md` | 智能体指南分册：Markdown 文档。 | 文档与门禁 | 与 AGENTS 导航同组 |
| 1532 | `docs/agents/gotchas/03-dual-engine-and-approval.md` | 智能体指南分册：Markdown 文档。 | 文档与门禁 | 与 AGENTS 导航同组 |
| 1533 | `docs/agents/gotchas/04-gateway-sidecar-and-engine-semantics.md` | 智能体指南分册：Markdown 文档。 | 文档与门禁 | 与 AGENTS 导航同组 |
| 1534 | `docs/agents/gotchas/05-release-hygiene-and-delivery.md` | 智能体指南分册：Markdown 文档。 | 文档与门禁 | 与 AGENTS 导航同组 |
| 1535 | `docs/agents/gotchas/06-frontend-and-doc-claims.md` | 智能体指南分册：Markdown 文档。 | 文档与门禁 | 与 AGENTS 导航同组 |
| 1536 | `docs/audit/2026-11-02-chat-export-gap-list.json` | 审计报告、分析脚本或证据：JSON 数据/配置。 | 文档与审计证据 | 按对应工作线随证据提交 |
| 1537 | `docs/audit/2026-11-02-chat-export-gap-list.md` | 审计报告、分析脚本或证据：Markdown 文档。 | 文档与审计证据 | 按对应工作线随证据提交 |
| 1538 | `docs/audit/2026-11-02-data-event-root-causes.md` | 审计报告、分析脚本或证据：Markdown 文档。 | 文档与审计证据 | 按对应工作线随证据提交 |
| 1539 | `docs/audit/2026-11-02-deep-audit.md` | 审计报告、分析脚本或证据：Markdown 文档。 | 文档与审计证据 | 按对应工作线随证据提交 |
| 1540 | `docs/audit/2026-11-03-breakpoint-preludes.md` | 审计报告、分析脚本或证据：Markdown 文档。 | 文档与审计证据 | 按对应工作线随证据提交 |
| 1541 | `docs/audit/2026-11-03-c-drive-space.md` | 审计报告、分析脚本或证据：Markdown 文档。 | 文档与审计证据 | 按对应工作线随证据提交 |
| 1542 | `docs/audit/2026-11-03-clippy-53.md` | 审计报告、分析脚本或证据：Markdown 文档。 | 文档与审计证据 | 按对应工作线随证据提交 |
| 1543 | `docs/audit/2026-11-03-commit-candidates.md` | 审计报告、分析脚本或证据：Markdown 文档。 | 文档与审计证据 | 按对应工作线随证据提交 |
| 1544 | `docs/audit/2026-11-03-core-lib-33-triage.json` | 审计报告、分析脚本或证据：JSON 数据/配置。 | 文档与审计证据 | 按对应工作线随证据提交 |
| 1545 | `docs/audit/2026-11-03-core-lib-33-triage.md` | 审计报告、分析脚本或证据：Markdown 文档。 | 文档与审计证据 | 按对应工作线随证据提交 |
| 1546 | `docs/audit/2026-11-03-doc-claim-guards.md` | 审计报告、分析脚本或证据：Markdown 文档。 | 文档与审计证据 | 按对应工作线随证据提交 |
| 1547 | `docs/audit/2026-11-03-font-scale-map.md` | 审计报告、分析脚本或证据：Markdown 文档。 | 文档与审计证据 | 按对应工作线随证据提交 |
| 1548 | `docs/audit/2026-11-03-inert-switches.md` | 审计报告、分析脚本或证据：Markdown 文档。 | 文档与审计证据 | 按对应工作线随证据提交 |
| 1549 | `docs/audit/2026-11-03-motion-token-map.md` | 审计报告、分析脚本或证据：Markdown 文档。 | 文档与审计证据 | 按对应工作线随证据提交 |
| 1550 | `docs/audit/2026-11-03-patch-trace-and-design-authority.md` | 审计报告、分析脚本或证据：Markdown 文档。 | 文档与审计证据 | 按对应工作线随证据提交 |
| 1551 | `docs/audit/2026-11-03-receipt-card-zero.md` | 审计报告、分析脚本或证据：Markdown 文档。 | 文档与审计证据 | 按对应工作线随证据提交 |
| 1552 | `docs/audit/2026-11-03-receipt-card-zero.png` | 审计报告、分析脚本或证据：图片/截图证据。 | 文档与审计证据 | 按对应工作线随证据提交 |
| 1553 | `docs/audit/2026-11-03-sandbox-snapshot-gap.md` | 审计报告、分析脚本或证据：Markdown 文档。 | 文档与审计证据 | 按对应工作线随证据提交 |
| 1554 | `docs/audit/2026-11-03-skill-selection-decision.md` | 审计报告、分析脚本或证据：Markdown 文档。 | 文档与审计证据 | 按对应工作线随证据提交 |
| 1555 | `docs/audit/2026-11-03-supervision-ledger.md` | 审计报告、分析脚本或证据：Markdown 文档。 | 文档与审计证据 | 按对应工作线随证据提交 |
| 1556 | `docs/audit/2026-11-03-update-failure-paths.md` | 审计报告、分析脚本或证据：Markdown 文档。 | 文档与审计证据 | 按对应工作线随证据提交 |
| 1557 | `docs/audit/2026-11-04-closeout-prep.md` | 本报告：收口前只读盘点、分组与全量执行前置条件。 | 文档与审计证据 | 按对应工作线随证据提交 |
| 1558 | `docs/audit/2026-11-04-egress-phase1.md` | 审计报告、分析脚本或证据：Markdown 文档。 | 文档与审计证据 | 按对应工作线随证据提交 |
| 1559 | `docs/audit/2026-11-04-network-block-phase1-impact.md` | 审计报告、分析脚本或证据：Markdown 文档。 | 文档与审计证据 | 按对应工作线随证据提交 |
| 1560 | `docs/audit/analyze_token_traces.py` | 审计报告、分析脚本或证据：Python 脚本/测试。 | 文档与审计证据 | 按对应工作线随证据提交 |
| 1561 | `docs/audit/audit-findings.json` | 审计报告、分析脚本或证据：JSON 数据/配置。 | 文档与审计证据 | 按对应工作线随证据提交 |
| 1562 | `docs/audit/casepack-fixtures/abs-path-leak/casepackage.zip` | case pack 安全/完整性测试夹具：ZIP 夹具/归档。 | case pack 工具与夹具 | 与 scripts/case_pack.py、test_case_pack.py 同组 |
| 1563 | `docs/audit/casepack-fixtures/abs-path-leak/src/manifest.json` | case pack 安全/完整性测试夹具：JSON 数据/配置。 | case pack 工具与夹具 | 与 scripts/case_pack.py、test_case_pack.py 同组 |
| 1564 | `docs/audit/casepack-fixtures/abs-path-leak/src/notes.txt` | case pack 安全/完整性测试夹具：文本数据/证据。 | case pack 工具与夹具 | 与 scripts/case_pack.py、test_case_pack.py 同组 |
| 1565 | `docs/audit/casepack-fixtures/hash-tampered/casepackage.zip` | case pack 安全/完整性测试夹具：ZIP 夹具/归档。 | case pack 工具与夹具 | 与 scripts/case_pack.py、test_case_pack.py 同组 |
| 1566 | `docs/audit/casepack-fixtures/hash-tampered/src/hello.txt` | case pack 安全/完整性测试夹具：文本数据/证据。 | case pack 工具与夹具 | 与 scripts/case_pack.py、test_case_pack.py 同组 |
| 1567 | `docs/audit/casepack-fixtures/hash-tampered/src/manifest.json` | case pack 安全/完整性测试夹具：JSON 数据/配置。 | case pack 工具与夹具 | 与 scripts/case_pack.py、test_case_pack.py 同组 |
| 1568 | `docs/audit/casepack-fixtures/ok-minimal/casepackage.zip` | case pack 安全/完整性测试夹具：ZIP 夹具/归档。 | case pack 工具与夹具 | 与 scripts/case_pack.py、test_case_pack.py 同组 |
| 1569 | `docs/audit/casepack-fixtures/ok-minimal/src/hello.txt` | case pack 安全/完整性测试夹具：文本数据/证据。 | case pack 工具与夹具 | 与 scripts/case_pack.py、test_case_pack.py 同组 |
| 1570 | `docs/audit/casepack-fixtures/ok-minimal/src/manifest.json` | case pack 安全/完整性测试夹具：JSON 数据/配置。 | case pack 工具与夹具 | 与 scripts/case_pack.py、test_case_pack.py 同组 |
| 1571 | `docs/audit/casepack-fixtures/oversize/casepackage.zip` | case pack 安全/完整性测试夹具：ZIP 夹具/归档。 | case pack 工具与夹具 | 与 scripts/case_pack.py、test_case_pack.py 同组 |
| 1572 | `docs/audit/casepack-fixtures/oversize/src/manifest.json` | case pack 安全/完整性测试夹具：JSON 数据/配置。 | case pack 工具与夹具 | 与 scripts/case_pack.py、test_case_pack.py 同组 |
| 1573 | `docs/audit/casepack-fixtures/oversize/src/placeholder.txt` | case pack 安全/完整性测试夹具：文本数据/证据。 | case pack 工具与夹具 | 与 scripts/case_pack.py、test_case_pack.py 同组 |
| 1574 | `docs/audit/casepack-fixtures/reserved-name/casepackage.zip` | case pack 安全/完整性测试夹具：ZIP 夹具/归档。 | case pack 工具与夹具 | 与 scripts/case_pack.py、test_case_pack.py 同组 |
| 1575 | `docs/audit/casepack-fixtures/reserved-name/src/manifest.json` | case pack 安全/完整性测试夹具：JSON 数据/配置。 | case pack 工具与夹具 | 与 scripts/case_pack.py、test_case_pack.py 同组 |
| 1576 | `docs/audit/casepack-fixtures/reserved-name/src/ok.txt` | case pack 安全/完整性测试夹具：文本数据/证据。 | case pack 工具与夹具 | 与 scripts/case_pack.py、test_case_pack.py 同组 |
| 1577 | `docs/audit/casepack-fixtures/script-injection/casepackage.zip` | case pack 安全/完整性测试夹具：ZIP 夹具/归档。 | case pack 工具与夹具 | 与 scripts/case_pack.py、test_case_pack.py 同组 |
| 1578 | `docs/audit/casepack-fixtures/script-injection/src/instructions.txt` | case pack 安全/完整性测试夹具：文本数据/证据。 | case pack 工具与夹具 | 与 scripts/case_pack.py、test_case_pack.py 同组 |
| 1579 | `docs/audit/casepack-fixtures/script-injection/src/manifest.json` | case pack 安全/完整性测试夹具：JSON 数据/配置。 | case pack 工具与夹具 | 与 scripts/case_pack.py、test_case_pack.py 同组 |
| 1580 | `docs/audit/casepack-fixtures/script-injection/src/page.html` | case pack 安全/完整性测试夹具：HTML 页面。 | case pack 工具与夹具 | 与 scripts/case_pack.py、test_case_pack.py 同组 |
| 1581 | `docs/audit/casepack-fixtures/zip-bomb/casepackage.zip` | case pack 安全/完整性测试夹具：ZIP 夹具/归档。 | case pack 工具与夹具 | 与 scripts/case_pack.py、test_case_pack.py 同组 |
| 1582 | `docs/audit/casepack-fixtures/zip-bomb/src/manifest.json` | case pack 安全/完整性测试夹具：JSON 数据/配置。 | case pack 工具与夹具 | 与 scripts/case_pack.py、test_case_pack.py 同组 |
| 1583 | `docs/audit/casepack-fixtures/zip-bomb/src/placeholder.txt` | case pack 安全/完整性测试夹具：文本数据/证据。 | case pack 工具与夹具 | 与 scripts/case_pack.py、test_case_pack.py 同组 |
| 1584 | `docs/audit/casepack-fixtures/zip-slip/casepackage.zip` | case pack 安全/完整性测试夹具：ZIP 夹具/归档。 | case pack 工具与夹具 | 与 scripts/case_pack.py、test_case_pack.py 同组 |
| 1585 | `docs/audit/casepack-fixtures/zip-slip/src/manifest.json` | case pack 安全/完整性测试夹具：JSON 数据/配置。 | case pack 工具与夹具 | 与 scripts/case_pack.py、test_case_pack.py 同组 |
| 1586 | `docs/audit/casepack-fixtures/zip-slip/src/ok.txt` | case pack 安全/完整性测试夹具：文本数据/证据。 | case pack 工具与夹具 | 与 scripts/case_pack.py、test_case_pack.py 同组 |
| 1587 | `docs/audit/compute_skill_relevance.py` | 审计报告、分析脚本或证据：Python 脚本/测试。 | 文档与审计证据 | 按对应工作线随证据提交 |
| 1588 | `docs/audit/eval_sparse_classifier.py` | 审计报告、分析脚本或证据：Python 脚本/测试。 | 文档与审计证据 | 按对应工作线随证据提交 |
| 1589 | `docs/audit/skill-candidates-rust-fix-2026-11-03.json` | 审计报告、分析脚本或证据：JSON 数据/配置。 | 文档与审计证据 | 按对应工作线随证据提交 |
| 1590 | `docs/audit/sparse-routing-corpus-2026-11-03.jsonl` | 审计报告、分析脚本或证据：JSONL 数据/日志。 | 文档与审计证据 | 按对应工作线随证据提交 |
| 1591 | `docs/audit/sparse-routing-corpus-eval-2026-11-03.json` | 审计报告、分析脚本或证据：JSON 数据/配置。 | 文档与审计证据 | 按对应工作线随证据提交 |
| 1592 | `docs/creative/sweetheart-workbench/direction.md` | 设计/策略资料与资源：Markdown 文档。 | 设计与策略文档 | 文档设计组评审 |
| 1593 | `docs/creative/sweetheart-workbench/script.md` | 设计/策略资料与资源：Markdown 文档。 | 设计与策略文档 | 文档设计组评审 |
| 1594 | `docs/creative/sweetheart-workbench/shots/01-tool-running.png` | 设计/策略资料与资源：图片/截图证据。 | 设计与策略文档 | 文档设计组评审 |
| 1595 | `docs/creative/sweetheart-workbench/shots/02-delivery-receipt.png` | 设计/策略资料与资源：图片/截图证据。 | 设计与策略文档 | 文档设计组评审 |
| 1596 | `docs/creative/sweetheart-workbench/shots/03-capability-pack.png` | 设计/策略资料与资源：图片/截图证据。 | 设计与策略文档 | 文档设计组评审 |
| 1597 | `docs/creative/sweetheart-workbench/shots/04-clean-workbench.png` | 设计/策略资料与资源：图片/截图证据。 | 设计与策略文档 | 文档设计组评审 |
| 1598 | `docs/creative/sweetheart-workbench/shots/05-real-output.png` | 设计/策略资料与资源：图片/截图证据。 | 设计与策略文档 | 文档设计组评审 |
| 1599 | `docs/creative/sweetheart-workbench/shots/06-sandbox-control.png` | 设计/策略资料与资源：图片/截图证据。 | 设计与策略文档 | 文档设计组评审 |
| 1600 | `docs/creative/sweetheart-workbench/shots/manifest.json` | 设计/策略资料与资源：JSON 数据/配置。 | 设计与策略文档 | 文档设计组评审 |
| 1601 | `docs/decisions/DSH-capability-fusion-2026-11-01.md` | 项目/历史工作文档：Markdown 文档。 | 文档与审计证据 | 区分现行文档与历史会话后归档 |
| 1602 | `docs/demo/engine-exploded/build.py` | 项目/历史工作文档：Python 脚本/测试。 | 文档与审计证据 | 区分现行文档与历史会话后归档 |
| 1603 | `docs/demo/engine-exploded/document.docx` | 项目/历史工作文档：任务产物/数据文件。 | 文档与审计证据 | 区分现行文档与历史会话后归档 |
| 1604 | `docs/demo/engine-exploded/index.html` | 项目/历史工作文档：HTML 页面。 | 文档与审计证据 | 区分现行文档与历史会话后归档 |
| 1605 | `docs/demo/engine-exploded/output.html` | 项目/历史工作文档：HTML 页面。 | 文档与审计证据 | 区分现行文档与历史会话后归档 |
| 1606 | `docs/demo/engine-exploded/shots/desktop-1440.png` | 项目/历史工作文档：图片/截图证据。 | 文档与审计证据 | 区分现行文档与历史会话后归档 |
| 1607 | `docs/demo/engine-exploded/shots/mobile-390.png` | 项目/历史工作文档：图片/截图证据。 | 文档与审计证据 | 区分现行文档与历史会话后归档 |
| 1608 | `docs/demo/engine-exploded/src/app.js` | 项目/历史工作文档：JavaScript 脚本。 | 文档与审计证据 | 区分现行文档与历史会话后归档 |
| 1609 | `docs/demo/engine-exploded/src/data.js` | 项目/历史工作文档：JavaScript 脚本。 | 文档与审计证据 | 区分现行文档与历史会话后归档 |
| 1610 | `docs/demo/engine-exploded/src/engine-app.js` | 项目/历史工作文档：JavaScript 脚本。 | 文档与审计证据 | 区分现行文档与历史会话后归档 |
| 1611 | `docs/demo/engine-exploded/src/engine-model.js` | 项目/历史工作文档：JavaScript 脚本。 | 文档与审计证据 | 区分现行文档与历史会话后归档 |
| 1612 | `docs/demo/engine-exploded/src/engine-render.js` | 项目/历史工作文档：JavaScript 脚本。 | 文档与审计证据 | 区分现行文档与历史会话后归档 |
| 1613 | `docs/demo/engine-exploded/src/engine.js` | 项目/历史工作文档：JavaScript 脚本。 | 文档与审计证据 | 区分现行文档与历史会话后归档 |
| 1614 | `docs/demo/engine-exploded/src/index.template.html` | 项目/历史工作文档：HTML 页面。 | 文档与审计证据 | 区分现行文档与历史会话后归档 |
| 1615 | `docs/demo/engine-exploded/src/styles.css` | 项目/历史工作文档：样式。 | 文档与审计证据 | 区分现行文档与历史会话后归档 |
| 1616 | `docs/demo/engine-exploded/src/ui.js` | 项目/历史工作文档：JavaScript 脚本。 | 文档与审计证据 | 区分现行文档与历史会话后归档 |
| 1617 | `docs/demo/engine-exploded/tools/build.mjs` | 项目/历史工作文档：Node 模块脚本。 | 文档与审计证据 | 区分现行文档与历史会话后归档 |
| 1618 | `docs/demo/engine-exploded/tools/measure.mjs` | 项目/历史工作文档：Node 模块脚本。 | 文档与审计证据 | 区分现行文档与历史会话后归档 |
| 1619 | `docs/demo/engine-exploded/tools/measure.py` | 项目/历史工作文档：Python 脚本/测试。 | 文档与审计证据 | 区分现行文档与历史会话后归档 |
| 1620 | `docs/deploy/ADMIN.md` | 项目/历史工作文档：Markdown 文档。 | 文档与审计证据 | 区分现行文档与历史会话后归档 |
| 1621 | `docs/deploy/API.md` | 项目/历史工作文档：Markdown 文档。 | 文档与审计证据 | 区分现行文档与历史会话后归档 |
| 1622 | `docs/design/2026-11-01-hover-affordance-and-evidence.md` | 设计/策略资料与资源：Markdown 文档。 | 设计与策略文档 | 文档设计组评审 |
| 1623 | `docs/design/2026-11-03-sparse-routing.md` | 设计/策略资料与资源：Markdown 文档。 | 设计与策略文档 | 文档设计组评审 |
| 1624 | `docs/design/assets/chat-surface-v2/after-1024x550-chat.png` | 设计/策略资料与资源：图片/截图证据。 | 设计与策略文档 | 文档设计组评审 |
| 1625 | `docs/design/assets/chat-surface-v2/after-1280x600-chat.png` | 设计/策略资料与资源：图片/截图证据。 | 设计与策略文档 | 文档设计组评审 |
| 1626 | `docs/design/assets/chat-surface-v2/after-1440x900-chat.png` | 设计/策略资料与资源：图片/截图证据。 | 设计与策略文档 | 文档设计组评审 |
| 1627 | `docs/design/assets/chat-surface-v2/after-1440x900-hover-toolbar.png` | 设计/策略资料与资源：图片/截图证据。 | 设计与策略文档 | 文档设计组评审 |
| 1628 | `docs/design/assets/chat-surface-v2/after-1440x900-multiselect.png` | 设计/策略资料与资源：图片/截图证据。 | 设计与策略文档 | 文档设计组评审 |
| 1629 | `docs/design/assets/chat-surface-v2/after-390x844-chat.png` | 设计/策略资料与资源：图片/截图证据。 | 设计与策略文档 | 文档设计组评审 |
| 1630 | `docs/design/assets/chat-surface-v2/after-metrics.json` | 设计/策略资料与资源：JSON 数据/配置。 | 设计与策略文档 | 文档设计组评审 |
| 1631 | `docs/design/assets/chat-surface-v2/before-1024x550-chat.png` | 设计/策略资料与资源：图片/截图证据。 | 设计与策略文档 | 文档设计组评审 |
| 1632 | `docs/design/assets/chat-surface-v2/before-1280x600-chat.png` | 设计/策略资料与资源：图片/截图证据。 | 设计与策略文档 | 文档设计组评审 |
| 1633 | `docs/design/assets/chat-surface-v2/before-1440x900-chat.png` | 设计/策略资料与资源：图片/截图证据。 | 设计与策略文档 | 文档设计组评审 |
| 1634 | `docs/design/assets/chat-surface-v2/before-1440x900-landing.png` | 设计/策略资料与资源：图片/截图证据。 | 设计与策略文档 | 文档设计组评审 |
| 1635 | `docs/design/assets/chat-surface-v2/before-390x844-chat.png` | 设计/策略资料与资源：图片/截图证据。 | 设计与策略文档 | 文档设计组评审 |
| 1636 | `docs/design/assets/chat-surface-v2/before-metrics.json` | 设计/策略资料与资源：JSON 数据/配置。 | 设计与策略文档 | 文档设计组评审 |
| 1637 | `docs/design/assets/website/debug-diff-band.png` | 设计/策略资料与资源：图片/截图证据。 | 设计与策略文档 | 文档设计组评审 |
| 1638 | `docs/design/assets/website/debug-diff-hero.png` | 设计/策略资料与资源：图片/截图证据。 | 设计与策略文档 | 文档设计组评审 |
| 1639 | `docs/design/assets/website/debug-diff-splash.png` | 设计/策略资料与资源：图片/截图证据。 | 设计与策略文档 | 文档设计组评审 |
| 1640 | `docs/design/assets/website/desktop-comparison.png` | 设计/策略资料与资源：图片/截图证据。 | 设计与策略文档 | 文档设计组评审 |
| 1641 | `docs/design/assets/website/desktop-full-playback-ended.png` | 设计/策略资料与资源：图片/截图证据。 | 设计与策略文档 | 文档设计组评审 |
| 1642 | `docs/design/assets/website/desktop-full-playback-probe.json` | 设计/策略资料与资源：JSON 数据/配置。 | 设计与策略文档 | 文档设计组评审 |
| 1643 | `docs/design/assets/website/doc-links-website-filter.json` | 设计/策略资料与资源：JSON 数据/配置。 | 设计与策略文档 | 文档设计组评审 |
| 1644 | `docs/design/assets/website/mobile-3s-exited-reduced.png` | 设计/策略资料与资源：图片/截图证据。 | 设计与策略文档 | 文档设计组评审 |
| 1645 | `docs/design/assets/website/mobile-3s-exited.png` | 设计/策略资料与资源：图片/截图证据。 | 设计与策略文档 | 文档设计组评审 |
| 1646 | `docs/design/assets/website/mobile-3s-probe.json` | 设计/策略资料与资源：JSON 数据/配置。 | 设计与策略文档 | 文档设计组评审 |
| 1647 | `docs/design/assets/website/mobile-comparison.png` | 设计/策略资料与资源：图片/截图证据。 | 设计与策略文档 | 文档设计组评审 |
| 1648 | `docs/design/assets/website/mobile-hero-after.png` | 设计/策略资料与资源：图片/截图证据。 | 设计与策略文档 | 文档设计组评审 |
| 1649 | `docs/design/assets/website/mobile-hero-before.png` | 设计/策略资料与资源：图片/截图证据。 | 设计与策略文档 | 文档设计组评审 |
| 1650 | `docs/design/assets/website/mobile-hero-probe.json` | 设计/策略资料与资源：JSON 数据/配置。 | 设计与策略文档 | 文档设计组评审 |
| 1651 | `docs/design/assets/website/offline-390.png` | 设计/策略资料与资源：图片/截图证据。 | 设计与策略文档 | 文档设计组评审 |
| 1652 | `docs/design/assets/website/offline-authority.json` | 设计/策略资料与资源：JSON 数据/配置。 | 设计与策略文档 | 文档设计组评审 |
| 1653 | `docs/design/assets/website/offline-requests.json` | 设计/策略资料与资源：JSON 数据/配置。 | 设计与策略文档 | 文档设计组评审 |
| 1654 | `docs/design/assets/website/original-band-crop.png` | 设计/策略资料与资源：图片/截图证据。 | 设计与策略文档 | 文档设计组评审 |
| 1655 | `docs/design/assets/website/original-baseline.json` | 设计/策略资料与资源：JSON 数据/配置。 | 设计与策略文档 | 文档设计组评审 |
| 1656 | `docs/design/assets/website/original-desktop-band-1440x1080.png` | 设计/策略资料与资源：图片/截图证据。 | 设计与策略文档 | 文档设计组评审 |
| 1657 | `docs/design/assets/website/original-desktop-hero-1440x1080.png` | 设计/策略资料与资源：图片/截图证据。 | 设计与策略文档 | 文档设计组评审 |
| 1658 | `docs/design/assets/website/original-desktop-splash-1440x1080.png` | 设计/策略资料与资源：图片/截图证据。 | 设计与策略文档 | 文档设计组评审 |
| 1659 | `docs/design/assets/website/original-hero-crop.png` | 设计/策略资料与资源：图片/截图证据。 | 设计与策略文档 | 文档设计组评审 |
| 1660 | `docs/design/assets/website/original-mobile-behavior.json` | 设计/策略资料与资源：JSON 数据/配置。 | 设计与策略文档 | 文档设计组评审 |
| 1661 | `docs/design/assets/website/original-mobile-first-frame.png` | 设计/策略资料与资源：图片/截图证据。 | 设计与策略文档 | 文档设计组评审 |
| 1662 | `docs/design/assets/website/original-patched-pixel-diff.json` | 设计/策略资料与资源：JSON 数据/配置。 | 设计与策略文档 | 文档设计组评审 |
| 1663 | `docs/design/assets/website/original-restore-hashes.json` | 设计/策略资料与资源：JSON 数据/配置。 | 设计与策略文档 | 文档设计组评审 |
| 1664 | `docs/design/assets/website/original-restored-1440.png` | 设计/策略资料与资源：图片/截图证据。 | 设计与策略文档 | 文档设计组评审 |
| 1665 | `docs/design/assets/website/original-restored-390.png` | 设计/策略资料与资源：图片/截图证据。 | 设计与策略文档 | 文档设计组评审 |
| 1666 | `docs/design/assets/website/original-video-probe.json` | 设计/策略资料与资源：JSON 数据/配置。 | 设计与策略文档 | 文档设计组评审 |
| 1667 | `docs/design/assets/website/original-visibility-probe.json` | 设计/策略资料与资源：JSON 数据/配置。 | 设计与策略文档 | 文档设计组评审 |
| 1668 | `docs/design/assets/website/patched-band-crop.png` | 设计/策略资料与资源：图片/截图证据。 | 设计与策略文档 | 文档设计组评审 |
| 1669 | `docs/design/assets/website/patched-desktop-band-1440x1080.png` | 设计/策略资料与资源：图片/截图证据。 | 设计与策略文档 | 文档设计组评审 |
| 1670 | `docs/design/assets/website/patched-desktop-hero-1440x1080.png` | 设计/策略资料与资源：图片/截图证据。 | 设计与策略文档 | 文档设计组评审 |
| 1671 | `docs/design/assets/website/patched-desktop-splash-1440x1080.png` | 设计/策略资料与资源：图片/截图证据。 | 设计与策略文档 | 文档设计组评审 |
| 1672 | `docs/design/assets/website/patched-early-touch-probe.json` | 设计/策略资料与资源：JSON 数据/配置。 | 设计与策略文档 | 文档设计组评审 |
| 1673 | `docs/design/assets/website/patched-hero-crop.png` | 设计/策略资料与资源：图片/截图证据。 | 设计与策略文档 | 文档设计组评审 |
| 1674 | `docs/design/assets/website/patched-mobile-behavior.json` | 设计/策略资料与资源：JSON 数据/配置。 | 设计与策略文档 | 文档设计组评审 |
| 1675 | `docs/design/assets/website/patched-mobile-first-frame.png` | 设计/策略资料与资源：图片/截图证据。 | 设计与策略文档 | 文档设计组评审 |
| 1676 | `docs/design/assets/website/patched-mobile-static-reduced.png` | 设计/策略资料与资源：图片/截图证据。 | 设计与策略文档 | 文档设计组评审 |
| 1677 | `docs/design/assets/website/repeat-band-a.png` | 设计/策略资料与资源：图片/截图证据。 | 设计与策略文档 | 文档设计组评审 |
| 1678 | `docs/design/assets/website/repeat-band-b.png` | 设计/策略资料与资源：图片/截图证据。 | 设计与策略文档 | 文档设计组评审 |
| 1679 | `docs/design/assets/website/runtime-authority.json` | 设计/策略资料与资源：JSON 数据/配置。 | 设计与策略文档 | 文档设计组评审 |
| 1680 | `docs/design/assets/website/static-authority.json` | 设计/策略资料与资源：JSON 数据/配置。 | 设计与策略文档 | 文档设计组评审 |
| 1681 | `docs/design/assets/website/website-1024x550.png` | 设计/策略资料与资源：图片/截图证据。 | 设计与策略文档 | 文档设计组评审 |
| 1682 | `docs/design/assets/website/website-1440.png` | 设计/策略资料与资源：图片/截图证据。 | 设计与策略文档 | 文档设计组评审 |
| 1683 | `docs/design/assets/website/website-1920.png` | 设计/策略资料与资源：图片/截图证据。 | 设计与策略文档 | 文档设计组评审 |
| 1684 | `docs/design/assets/website/website-390.png` | 设计/策略资料与资源：图片/截图证据。 | 设计与策略文档 | 文档设计组评审 |
| 1685 | `docs/design/assets/website/website-768.png` | 设计/策略资料与资源：图片/截图证据。 | 设计与策略文档 | 文档设计组评审 |
| 1686 | `docs/design/case-package-and-adapters.md` | 设计/策略资料与资源：Markdown 文档。 | 设计与策略文档 | 文档设计组评审 |
| 1687 | `docs/design/chat-surface-v2.md` | 设计/策略资料与资源：Markdown 文档。 | 设计与策略文档 | 文档设计组评审 |
| 1688 | `docs/design/harness-evolution-architecture.md` | 设计/策略资料与资源：Markdown 文档。 | 设计与策略文档 | 文档设计组评审 |
| 1689 | `docs/design/harness-plugin-interface.md` | 设计/策略资料与资源：Markdown 文档。 | 设计与策略文档 | 文档设计组评审 |
| 1690 | `docs/design/market-and-share-ui-spec.md` | 设计/策略资料与资源：Markdown 文档。 | 设计与策略文档 | 文档设计组评审 |
| 1691 | `docs/design/publish-and-fork-sequence.md` | 设计/策略资料与资源：Markdown 文档。 | 设计与策略文档 | 文档设计组评审 |
| 1692 | `docs/design/remote-control-protocol.md` | 设计/策略资料与资源：Markdown 文档。 | 设计与策略文档 | 文档设计组评审 |
| 1693 | `docs/design/remote-control-protocol.schema.json` | 设计/策略资料与资源：JSON 数据/配置。 | 设计与策略文档 | 文档设计组评审 |
| 1694 | `docs/design/remote-control-threat-model.md` | 设计/策略资料与资源：Markdown 文档。 | 设计与策略文档 | 文档设计组评审 |
| 1695 | `docs/design/session-asset-architecture.md` | 设计/策略资料与资源：Markdown 文档。 | 设计与策略文档 | 文档设计组评审 |
| 1696 | `docs/design/website-authority.md` | 设计/策略资料与资源：Markdown 文档。 | 设计与策略文档 | 文档设计组评审 |
| 1697 | `docs/energy-budget.md` | 项目/历史工作文档：Markdown 文档。 | 文档与审计证据 | 区分现行文档与历史会话后归档 |
| 1698 | `docs/external-tools.md` | 项目/历史工作文档：Markdown 文档。 | 文档与审计证据 | 区分现行文档与历史会话后归档 |
| 1699 | `docs/persona/external-agent-ingest-2026-11-03.md` | 项目/历史工作文档：Markdown 文档。 | 文档与审计证据 | 区分现行文档与历史会话后归档 |
| 1700 | `docs/planning/2026-11-02-tactical-orchestration-spec.md` | 项目/历史工作文档：Markdown 文档。 | 文档与审计证据 | 区分现行文档与历史会话后归档 |
| 1701 | `docs/plans/2026-11-01-desktop-suite-components.mermaid` | 项目/历史工作文档：任务产物/数据文件。 | 文档与审计证据 | 区分现行文档与历史会话后归档 |
| 1702 | `docs/plans/2026-11-01-desktop-suite-design.md` | 项目/历史工作文档：Markdown 文档。 | 文档与审计证据 | 区分现行文档与历史会话后归档 |
| 1703 | `docs/plans/2026-11-01-desktop-suite-review-sequence.mermaid` | 项目/历史工作文档：任务产物/数据文件。 | 文档与审计证据 | 区分现行文档与历史会话后归档 |
| 1704 | `docs/plans/2026-11-01-desktop-suite-taskball-sequence.mermaid` | 项目/历史工作文档：任务产物/数据文件。 | 文档与审计证据 | 区分现行文档与历史会话后归档 |
| 1705 | `docs/plans/2026-11-01-rpc-contract-pin-v2.md` | 项目/历史工作文档：Markdown 文档。 | 文档与审计证据 | 区分现行文档与历史会话后归档 |
| 1706 | `docs/plans/2026-11-01-rpc-contract-pin.md` | 项目/历史工作文档：Markdown 文档。 | 文档与审计证据 | 区分现行文档与历史会话后归档 |
| 1707 | `docs/plans/2026-11-02-capability-release.md` | 项目/历史工作文档：Markdown 文档。 | 文档与审计证据 | 区分现行文档与历史会话后归档 |
| 1708 | `docs/plans/2026-11-02-memory-enhancement.md` | 项目/历史工作文档：Markdown 文档。 | 文档与审计证据 | 区分现行文档与历史会话后归档 |
| 1709 | `docs/plans/2026-11-02-remote-assistant-node.md` | 项目/历史工作文档：Markdown 文档。 | 文档与审计证据 | 区分现行文档与历史会话后归档 |
| 1710 | `docs/plans/2026-11-02-wiring-debt-ledger.md` | 项目/历史工作文档：Markdown 文档。 | 文档与审计证据 | 区分现行文档与历史会话后归档 |
| 1711 | `docs/prd/2026-11-01-desktop-suite-increment.md` | 项目/历史工作文档：Markdown 文档。 | 文档与审计证据 | 区分现行文档与历史会话后归档 |
| 1712 | `docs/research/2026-11-02-ai-news-verification.md` | 项目/历史工作文档：Markdown 文档。 | 文档与审计证据 | 区分现行文档与历史会话后归档 |
| 1713 | `docs/research/2026-11-02-harness-agent-gap-matrix.md` | 项目/历史工作文档：Markdown 文档。 | 文档与审计证据 | 区分现行文档与历史会话后归档 |
| 1714 | `docs/research/2026-11-02-memory-neuro-scan.md` | 项目/历史工作文档：Markdown 文档。 | 文档与审计证据 | 区分现行文档与历史会话后归档 |
| 1715 | `docs/research/2026-11-03-admin-console-survey.md` | 项目/历史工作文档：Markdown 文档。 | 文档与审计证据 | 区分现行文档与历史会话后归档 |
| 1716 | `docs/research/2026-11-03-douyin-vbcoding.md` | 项目/历史工作文档：Markdown 文档。 | 文档与审计证据 | 区分现行文档与历史会话后归档 |
| 1717 | `docs/research/2026-11-03-github-scan.md` | 项目/历史工作文档：Markdown 文档。 | 文档与审计证据 | 区分现行文档与历史会话后归档 |
| 1718 | `docs/research/2026-11-03-github-top5.md` | 项目/历史工作文档：Markdown 文档。 | 文档与审计证据 | 区分现行文档与历史会话后归档 |
| 1719 | `docs/research/2026-11-03-handoff-vs-compaction.md` | 项目/历史工作文档：Markdown 文档。 | 文档与审计证据 | 区分现行文档与历史会话后归档 |
| 1720 | `docs/research/2026-11-03-harness-squared.md` | 项目/历史工作文档：Markdown 文档。 | 文档与审计证据 | 区分现行文档与历史会话后归档 |
| 1721 | `docs/research/2026-11-03-mausbot-rakazo.md` | 项目/历史工作文档：Markdown 文档。 | 文档与审计证据 | 区分现行文档与历史会话后归档 |
| 1722 | `docs/research/2026-11-03-trae-oss-notice.md` | 项目/历史工作文档：Markdown 文档。 | 文档与审计证据 | 区分现行文档与历史会话后归档 |
| 1723 | `docs/research/attachments/word-vectors-course-notes.md` | 项目/历史工作文档：Markdown 文档。 | 文档与审计证据 | 区分现行文档与历史会话后归档 |
| 1724 | `docs/research/model-foundations.md` | 项目/历史工作文档：Markdown 文档。 | 文档与审计证据 | 区分现行文档与历史会话后归档 |
| 1725 | `docs/strategy/2026-11-03-growth-and-ecosystem.md` | 设计/策略资料与资源：Markdown 文档。 | 设计与策略文档 | 文档设计组评审 |
| 1726 | `docs/strategy/2026-11-03-session-assetization.md` | 设计/策略资料与资源：Markdown 文档。 | 设计与策略文档 | 文档设计组评审 |
| 1727 | `docs/strategy/2026-11-04-trust-ladder.md` | 设计/策略资料与资源：Markdown 文档。 | 设计与策略文档 | 文档设计组评审 |
| 1728 | `docs/strategy/prototypes/chat-evidence-receipt/api.js` | 设计/策略资料与资源：JavaScript 脚本。 | 设计与策略文档 | 文档设计组评审 |
| 1729 | `docs/strategy/prototypes/chat-evidence-receipt/app.js` | 设计/策略资料与资源：JavaScript 脚本。 | 设计与策略文档 | 文档设计组评审 |
| 1730 | `docs/strategy/prototypes/chat-evidence-receipt/index.html` | 设计/策略资料与资源：HTML 页面。 | 设计与策略文档 | 文档设计组评审 |
| 1731 | `docs/strategy/prototypes/chat-evidence-receipt/mock.js` | 设计/策略资料与资源：JavaScript 脚本。 | 设计与策略文档 | 文档设计组评审 |
| 1732 | `docs/strategy/prototypes/chat-evidence-receipt/styles.css` | 设计/策略资料与资源：样式。 | 设计与策略文档 | 文档设计组评审 |
| 1733 | `docs/strategy/prototypes/settings-byok-offline/api.js` | 设计/策略资料与资源：JavaScript 脚本。 | 设计与策略文档 | 文档设计组评审 |
| 1734 | `docs/strategy/prototypes/settings-byok-offline/app.js` | 设计/策略资料与资源：JavaScript 脚本。 | 设计与策略文档 | 文档设计组评审 |
| 1735 | `docs/strategy/prototypes/settings-byok-offline/index.html` | 设计/策略资料与资源：HTML 页面。 | 设计与策略文档 | 文档设计组评审 |
| 1736 | `docs/strategy/prototypes/settings-byok-offline/mock.js` | 设计/策略资料与资源：JavaScript 脚本。 | 设计与策略文档 | 文档设计组评审 |
| 1737 | `docs/strategy/prototypes/settings-byok-offline/styles.css` | 设计/策略资料与资源：样式。 | 设计与策略文档 | 文档设计组评审 |
| 1738 | `docs/strategy/prototypes/website-proof-challenge/api.js` | 设计/策略资料与资源：JavaScript 脚本。 | 设计与策略文档 | 文档设计组评审 |
| 1739 | `docs/strategy/prototypes/website-proof-challenge/app.js` | 设计/策略资料与资源：JavaScript 脚本。 | 设计与策略文档 | 文档设计组评审 |
| 1740 | `docs/strategy/prototypes/website-proof-challenge/index.html` | 设计/策略资料与资源：HTML 页面。 | 设计与策略文档 | 文档设计组评审 |
| 1741 | `docs/strategy/prototypes/website-proof-challenge/mock.js` | 设计/策略资料与资源：JavaScript 脚本。 | 设计与策略文档 | 文档设计组评审 |
| 1742 | `docs/strategy/prototypes/website-proof-challenge/styles.css` | 设计/策略资料与资源：样式。 | 设计与策略文档 | 文档设计组评审 |
| 1743 | `docs/turn-budget.md` | 项目/历史工作文档：Markdown 文档。 | 文档与审计证据 | 区分现行文档与历史会话后归档 |
| 1744 | `docs/修复并执行学校信息采集与展示.md` | 项目/历史工作文档：Markdown 文档。 | 文档与审计证据 | 区分现行文档与历史会话后归档 |
| 1745 | `docs/修复项目模型问题并运行.md` | 项目/历史工作文档：Markdown 文档。 | 文档与审计证据 | 区分现行文档与历史会话后归档 |
| 1746 | `docs/全面升级重构 Dsh 智能工作台.md` | 项目/历史工作文档：Markdown 文档。 | 文档与审计证据 | 区分现行文档与历史会话后归档 |
| 1747 | `docs/全面增强终端沙箱与CLI.md` | 项目/历史工作文档：Markdown 文档。 | 文档与审计证据 | 区分现行文档与历史会话后归档 |
| 1748 | `docs/分析智能体能力缺陷问题.md` | 项目/历史工作文档：Markdown 文档。 | 文档与审计证据 | 区分现行文档与历史会话后归档 |
| 1749 | `docs/前端_UI_接线及集成_DSH_插件功能_2026-10-26_11-16.md` | 项目/历史工作文档：Markdown 文档。 | 文档与审计证据 | 区分现行文档与历史会话后归档 |
| 1750 | `docs/前端_UI_接线及集成_DSH_插件功能_2026-11-02_18-51.md` | 项目/历史工作文档：Markdown 文档。 | 文档与审计证据 | 区分现行文档与历史会话后归档 |
| 1751 | `docs/基于当前提供的设计方案、页面布局和视觉样式规范，开展全面的竞品分析与优化研究工作：_2026-10-26_23-02.md` | 项目/历史工作文档：Markdown 文档。 | 文档与审计证据 | 区分现行文档与历史会话后归档 |
| 1752 | `docs/基于当前提供的设计方案、页面布局和视觉样式规范，开展全面的竞品分析与优化研究工作：_2026-10-27_10-01.md` | 项目/历史工作文档：Markdown 文档。 | 文档与审计证据 | 区分现行文档与历史会话后归档 |
| 1753 | `docs/基于当前提供的设计方案、页面布局和视觉样式规范，开展全面的竞品分析与优化研究工作：_2026-10-28_22-30.md` | 项目/历史工作文档：Markdown 文档。 | 文档与审计证据 | 区分现行文档与历史会话后归档 |
| 1754 | `docs/基于当前提供的设计方案、页面布局和视觉样式规范，开展全面的竞品分析与优化研究工作：_2026-11-02_18-49.md` | 项目/历史工作文档：Markdown 文档。 | 文档与审计证据 | 区分现行文档与历史会话后归档 |
| 1755 | `docs/多模态模型训练改进与优化.md` | 项目/历史工作文档：Markdown 文档。 | 文档与审计证据 | 区分现行文档与历史会话后归档 |
| 1756 | `docs/完善_WebUI_各项功能与智能体生态_2026-10-26_11-16.md` | 项目/历史工作文档：Markdown 文档。 | 文档与审计证据 | 区分现行文档与历史会话后归档 |
| 1757 | `docs/完善_WebUI_各项功能与智能体生态_2026-11-02_18-51.md` | 项目/历史工作文档：Markdown 文档。 | 文档与审计证据 | 区分现行文档与历史会话后归档 |
| 1758 | `docs/定制专属AI工作台_2026-10-29_17-15.md` | 项目/历史工作文档：Markdown 文档。 | 文档与审计证据 | 区分现行文档与历史会话后归档 |
| 1759 | `docs/定制专属AI工作台_2026-10-31_12-43.md` | 项目/历史工作文档：Markdown 文档。 | 文档与审计证据 | 区分现行文档与历史会话后归档 |
| 1760 | `docs/定制专属AI工作台_2026-11-02_18-49.md` | 项目/历史工作文档：Markdown 文档。 | 文档与审计证据 | 区分现行文档与历史会话后归档 |
| 1761 | `docs/实现全功能AI Agent并打包.md` | 项目/历史工作文档：Markdown 文档。 | 文档与审计证据 | 区分现行文档与历史会话后归档 |
| 1762 | `docs/导入聊天记录优化项目_2026-10-28_22-31.md` | 项目/历史工作文档：Markdown 文档。 | 文档与审计证据 | 区分现行文档与历史会话后归档 |
| 1763 | `docs/导入聊天记录优化项目_2026-10-29_17-15.md` | 项目/历史工作文档：Markdown 文档。 | 文档与审计证据 | 区分现行文档与历史会话后归档 |
| 1764 | `docs/导入聊天记录优化项目_2026-11-02_18-49.md` | 项目/历史工作文档：Markdown 文档。 | 文档与审计证据 | 区分现行文档与历史会话后归档 |
| 1765 | `docs/工作台启动界面设计与实现.md` | 项目/历史工作文档：Markdown 文档。 | 文档与审计证据 | 区分现行文档与历史会话后归档 |
| 1766 | `docs/执行稳定后任务.md` | 项目/历史工作文档：Markdown 文档。 | 文档与审计证据 | 区分现行文档与历史会话后归档 |
| 1767 | `docs/执行稳定后任务1.md` | 项目/历史工作文档：Markdown 文档。 | 文档与审计证据 | 区分现行文档与历史会话后归档 |
| 1768 | `docs/执行稳定后任务222.md` | 项目/历史工作文档：Markdown 文档。 | 文档与审计证据 | 区分现行文档与历史会话后归档 |
| 1769 | `docs/提升任务测试难度与交付广度_2026-10-26_11-15.md` | 项目/历史工作文档：Markdown 文档。 | 文档与审计证据 | 区分现行文档与历史会话后归档 |
| 1770 | `docs/提升任务测试难度与交付广度_2026-11-02_18-50.md` | 项目/历史工作文档：Markdown 文档。 | 文档与审计证据 | 区分现行文档与历史会话后归档 |
| 1771 | `docs/搜索今天的_AI_新闻_2026-10-26_11-16.md` | 项目/历史工作文档：Markdown 文档。 | 文档与审计证据 | 区分现行文档与历史会话后归档 |
| 1772 | `docs/搜索今天的_AI_新闻_2026-11-02_18-51.md` | 项目/历史工作文档：Markdown 文档。 | 文档与审计证据 | 区分现行文档与历史会话后归档 |
| 1773 | `docs/继续之前的会话2_2026-10-26_11-17.md` | 项目/历史工作文档：Markdown 文档。 | 文档与审计证据 | 区分现行文档与历史会话后归档 |
| 1774 | `docs/继续之前的会话_2026-10-26_11-16.md` | 项目/历史工作文档：Markdown 文档。 | 文档与审计证据 | 区分现行文档与历史会话后归档 |
| 1775 | `docs/继续之前的会话_2026-10-26_11-17.md` | 项目/历史工作文档：Markdown 文档。 | 文档与审计证据 | 区分现行文档与历史会话后归档 |
| 1776 | `docs/继续未完成的任务.md` | 项目/历史工作文档：Markdown 文档。 | 文档与审计证据 | 区分现行文档与历史会话后归档 |
| 1777 | `docs/继续未完成的任务2.md` | 项目/历史工作文档：Markdown 文档。 | 文档与审计证据 | 区分现行文档与历史会话后归档 |
| 1778 | `docs/编写规格书、竞品分析与路线图规划_2026-10-26_11-16.md` | 项目/历史工作文档：Markdown 文档。 | 文档与审计证据 | 区分现行文档与历史会话后归档 |
| 1779 | `docs/编写规格书、竞品分析与路线图规划_2026-11-02_18-50.md` | 项目/历史工作文档：Markdown 文档。 | 文档与审计证据 | 区分现行文档与历史会话后归档 |
| 1780 | `docs/要求用中文继续对话_2026-10-26_11-16.md` | 项目/历史工作文档：Markdown 文档。 | 文档与审计证据 | 区分现行文档与历史会话后归档 |
| 1781 | `docs/项目设计深度查漏_2026-10-26_23-01.md` | 项目/历史工作文档：Markdown 文档。 | 文档与审计证据 | 区分现行文档与历史会话后归档 |
| 1782 | `docs/项目设计深度查漏_2026-10-27_15-12.md` | 项目/历史工作文档：Markdown 文档。 | 文档与审计证据 | 区分现行文档与历史会话后归档 |
| 1783 | `docs/项目设计深度查漏_2026-10-28_22-30.md` | 项目/历史工作文档：Markdown 文档。 | 文档与审计证据 | 区分现行文档与历史会话后归档 |
| 1784 | `docs/项目设计深度查漏_2026-11-02_18-49.md` | 项目/历史工作文档：Markdown 文档。 | 文档与审计证据 | 区分现行文档与历史会话后归档 |
| 1785 | `driver-build2.exit` | 历史命令退出码残留。 | 历史命令残留 | 排除提交；迁移到 E 盘证据目录 |
| 1786 | `driver-build3.exit` | 历史命令退出码残留。 | 历史命令残留 | 排除提交；迁移到 E 盘证据目录 |
| 1787 | `examples/plugins/stub-hello/README.md` | 插件清单或示例：Markdown 文档。 | 插件生态 | 与插件加载/校验逻辑同组 |
| 1788 | `examples/plugins/stub-hello/echo.py` | 插件清单或示例：Python 脚本/测试。 | 插件生态 | 与插件加载/校验逻辑同组 |
| 1789 | `examples/plugins/stub-hello/plugin.json` | 插件清单或示例：JSON 数据/配置。 | 插件生态 | 与插件加载/校验逻辑同组 |
| 1790 | `gateway-build.exit` | 历史命令退出码残留。 | 历史命令残留 | 排除提交；迁移到 E 盘证据目录 |
| 1791 | `generated/miniapp/wechat-app/app.js` | 由模板生成的小程序产物：JavaScript 脚本。 | 小程序生成物 | 确认发布策略；默认不随源码提交 |
| 1792 | `generated/miniapp/wechat-app/app.json` | 由模板生成的小程序产物：JSON 数据/配置。 | 小程序生成物 | 确认发布策略；默认不随源码提交 |
| 1793 | `generated/miniapp/wechat-app/pages/index/index.js` | 由模板生成的小程序产物：JavaScript 脚本。 | 小程序生成物 | 确认发布策略；默认不随源码提交 |
| 1794 | `generated/miniapp/wechat-app/pages/index/index.wxml` | 由模板生成的小程序产物：任务产物/数据文件。 | 小程序生成物 | 确认发布策略；默认不随源码提交 |
| 1795 | `generated/miniapp/wechat-app/pages/index/index.wxss` | 由模板生成的小程序产物：任务产物/数据文件。 | 小程序生成物 | 确认发布策略；默认不随源码提交 |
| 1796 | `generated/miniapp/wechat-app/project.config.json` | 由模板生成的小程序产物：JSON 数据/配置。 | 小程序生成物 | 确认发布策略；默认不随源码提交 |
| 1797 | `generated/miniapp/wechat-app/sitemap.json` | 由模板生成的小程序产物：JSON 数据/配置。 | 小程序生成物 | 确认发布策略；默认不随源码提交 |
| 1798 | `gui/src-tauri/capabilities/conversation-float.json` | Tauri 权限/配置或生成 schema：JSON 数据/配置。 | Tauri 桌面壳 | 与桌面壳配置同组；生成物核对可复现性 |
| 1799 | `gui/src-tauri/examples/update_probe.rs` | Tauri 权限/配置或生成 schema：Rust 源码。 | Tauri 桌面壳 | 与桌面壳配置同组；生成物核对可复现性 |
| 1800 | `gui/src-tauri/permissions/autogenerated/app_version_info.toml` | Tauri 权限/配置或生成 schema：任务产物/数据文件。 | Tauri 桌面壳 | 与桌面壳配置同组；生成物核对可复现性 |
| 1801 | `gui/src-tauri/permissions/autogenerated/check_for_updates.toml` | Tauri 权限/配置或生成 schema：任务产物/数据文件。 | Tauri 桌面壳 | 与桌面壳配置同组；生成物核对可复现性 |
| 1802 | `gui/src-tauri/permissions/autogenerated/conversation_float_show.toml` | Tauri 权限/配置或生成 schema：任务产物/数据文件。 | Tauri 桌面壳 | 与桌面壳配置同组；生成物核对可复现性 |
| 1803 | `gui/src-tauri/permissions/autogenerated/diagnostics_export_status.toml` | Tauri 权限/配置或生成 schema：任务产物/数据文件。 | Tauri 桌面壳 | 与桌面壳配置同组；生成物核对可复现性 |
| 1804 | `gui/src-tauri/permissions/autogenerated/dismiss_update_recovery.toml` | Tauri 权限/配置或生成 schema：任务产物/数据文件。 | Tauri 桌面壳 | 与桌面壳配置同组；生成物核对可复现性 |
| 1805 | `gui/src-tauri/permissions/autogenerated/download_update.toml` | Tauri 权限/配置或生成 schema：任务产物/数据文件。 | Tauri 桌面壳 | 与桌面壳配置同组；生成物核对可复现性 |
| 1806 | `gui/src-tauri/permissions/autogenerated/export_diagnostics_bundle.toml` | Tauri 权限/配置或生成 schema：任务产物/数据文件。 | Tauri 桌面壳 | 与桌面壳配置同组；生成物核对可复现性 |
| 1807 | `gui/src-tauri/permissions/autogenerated/install_downloaded_update.toml` | Tauri 权限/配置或生成 schema：任务产物/数据文件。 | Tauri 桌面壳 | 与桌面壳配置同组；生成物核对可复现性 |
| 1808 | `gui/src-tauri/permissions/autogenerated/launch_downloader.toml` | Tauri 权限/配置或生成 schema：任务产物/数据文件。 | Tauri 桌面壳 | 与桌面壳配置同组；生成物核对可复现性 |
| 1809 | `gui/src-tauri/permissions/autogenerated/open_url.toml` | Tauri 权限/配置或生成 schema：任务产物/数据文件。 | Tauri 桌面壳 | 与桌面壳配置同组；生成物核对可复现性 |
| 1810 | `gui/src-tauri/permissions/autogenerated/pet_overlay_reset_background.toml` | Tauri 权限/配置或生成 schema：任务产物/数据文件。 | Tauri 桌面壳 | 与桌面壳配置同组；生成物核对可复现性 |
| 1811 | `gui/src-tauri/permissions/autogenerated/restart_app.toml` | Tauri 权限/配置或生成 schema：任务产物/数据文件。 | Tauri 桌面壳 | 与桌面壳配置同组；生成物核对可复现性 |
| 1812 | `gui/src-tauri/permissions/autogenerated/reveal_path.toml` | Tauri 权限/配置或生成 schema：任务产物/数据文件。 | Tauri 桌面壳 | 与桌面壳配置同组；生成物核对可复现性 |
| 1813 | `gui/src-tauri/permissions/autogenerated/rollback_update.toml` | Tauri 权限/配置或生成 schema：任务产物/数据文件。 | Tauri 桌面壳 | 与桌面壳配置同组；生成物核对可复现性 |
| 1814 | `gui/src-tauri/permissions/autogenerated/task_ball_hide.toml` | Tauri 权限/配置或生成 schema：任务产物/数据文件。 | Tauri 桌面壳 | 与桌面壳配置同组；生成物核对可复现性 |
| 1815 | `gui/src-tauri/permissions/autogenerated/task_ball_show.toml` | Tauri 权限/配置或生成 schema：任务产物/数据文件。 | Tauri 桌面壳 | 与桌面壳配置同组；生成物核对可复现性 |
| 1816 | `gui/src-tauri/permissions/autogenerated/update_preflight.toml` | Tauri 权限/配置或生成 schema：任务产物/数据文件。 | Tauri 桌面壳 | 与桌面壳配置同组；生成物核对可复现性 |
| 1817 | `gui/src-tauri/permissions/autogenerated/update_recovery_state.toml` | Tauri 权限/配置或生成 schema：任务产物/数据文件。 | Tauri 桌面壳 | 与桌面壳配置同组；生成物核对可复现性 |
| 1818 | `i18n.exit` | 历史命令退出码残留。 | 历史命令残留 | 排除提交；迁移到 E 盘证据目录 |
| 1819 | `i18n2.exit` | 历史命令退出码残留。 | 历史命令残留 | 排除提交；迁移到 E 盘证据目录 |
| 1820 | `licenses/pyengine.json` | 分栈第三方许可证清单：JSON 数据/配置。 | 许可证与发布卫生 | 与 THIRD_PARTY_NOTICES 生成流程同组 |
| 1821 | `licenses/rust.json` | 分栈第三方许可证清单：JSON 数据/配置。 | 许可证与发布卫生 | 与 THIRD_PARTY_NOTICES 生成流程同组 |
| 1822 | `licenses/webui.json` | 分栈第三方许可证清单：JSON 数据/配置。 | 许可证与发布卫生 | 与 THIRD_PARTY_NOTICES 生成流程同组 |
| 1823 | `media-edit-vitest.exit` | 历史命令退出码残留。 | 历史命令残留 | 排除提交；迁移到 E 盘证据目录 |
| 1824 | `mock-gateway.exit` | 历史命令退出码残留。 | 历史命令残留 | 排除提交；迁移到 E 盘证据目录 |
| 1825 | `plugins/manifests/dsh-code-review.plugin.json` | 插件清单或示例：JSON 数据/配置。 | 插件生态 | 与插件加载/校验逻辑同组 |
| 1826 | `plugins/manifests/dsh-miniapp.plugin.json` | 插件清单或示例：JSON 数据/配置。 | 插件生态 | 与插件加载/校验逻辑同组 |
| 1827 | `pyengine/tests/unit/engine/test_platform_hint_channel_wiring.py` | Python 侧车测试或源码：Python 脚本/测试。 | Python 侧车 | 与对应侧车实现同组 |
| 1828 | `screenshot.exit` | 历史命令退出码残留。 | 历史命令残留 | 排除提交；迁移到 E 盘证据目录 |
| 1829 | `scripts/audit-gate-strength.py` | 仓库门禁、打包或分析工具：Python 脚本/测试。 | 文档与门禁 / 工具 | 与调用它的 verify/CI/包装脚本同批 |
| 1830 | `scripts/bench/cache/bench_handoff_vs_compact.py` | 仓库门禁、打包或分析工具：Python 脚本/测试。 | 文档与门禁 / 工具 | 与调用它的 verify/CI/包装脚本同批 |
| 1831 | `scripts/case_pack.py` | 仓库门禁、打包或分析工具：Python 脚本/测试。 | 文档与门禁 / 工具 | 与调用它的 verify/CI/包装脚本同批 |
| 1832 | `scripts/check-design-authority.py` | 仓库门禁、打包或分析工具：Python 脚本/测试。 | 文档与门禁 / 工具 | 与调用它的 verify/CI/包装脚本同批 |
| 1833 | `scripts/check-disk-budget.py` | 仓库门禁、打包或分析工具：Python 脚本/测试。 | 文档与门禁 / 工具 | 与调用它的 verify/CI/包装脚本同批 |
| 1834 | `scripts/check-doc-claim-contracts.py` | 仓库门禁、打包或分析工具：Python 脚本/测试。 | 文档与门禁 / 工具 | 与调用它的 verify/CI/包装脚本同批 |
| 1835 | `scripts/check-doc-quality.py` | 仓库门禁、打包或分析工具：Python 脚本/测试。 | 文档与门禁 / 工具 | 与调用它的 verify/CI/包装脚本同批 |
| 1836 | `scripts/check-doc-size.py` | 仓库门禁、打包或分析工具：Python 脚本/测试。 | 文档与门禁 / 工具 | 与调用它的 verify/CI/包装脚本同批 |
| 1837 | `scripts/check-installed-build.py` | 仓库门禁、打包或分析工具：Python 脚本/测试。 | 文档与门禁 / 工具 | 与调用它的 verify/CI/包装脚本同批 |
| 1838 | `scripts/check-pricing-config.py` | 仓库门禁、打包或分析工具：Python 脚本/测试。 | 文档与门禁 / 工具 | 与调用它的 verify/CI/包装脚本同批 |
| 1839 | `scripts/check-simple-task-latency.mjs` | 仓库门禁、打包或分析工具：Node 模块脚本。 | 文档与门禁 / 工具 | 与调用它的 verify/CI/包装脚本同批 |
| 1840 | `scripts/check-website-authority.py` | 仓库门禁、打包或分析工具：Python 脚本/测试。 | 文档与门禁 / 工具 | 与调用它的 verify/CI/包装脚本同批 |
| 1841 | `scripts/check-website-links.py` | 仓库门禁、打包或分析工具：Python 脚本/测试。 | 文档与门禁 / 工具 | 与调用它的 verify/CI/包装脚本同批 |
| 1842 | `scripts/check-website-prices.py` | 仓库门禁、打包或分析工具：Python 脚本/测试。 | 文档与门禁 / 工具 | 与调用它的 verify/CI/包装脚本同批 |
| 1843 | `scripts/check-website-runtime.cjs` | 仓库门禁、打包或分析工具：Node CommonJS 脚本。 | 文档与门禁 / 工具 | 与调用它的 verify/CI/包装脚本同批 |
| 1844 | `scripts/design-authority-baseline.json` | 仓库门禁、打包或分析工具：JSON 数据/配置。 | 文档与门禁 / 工具 | 与调用它的 verify/CI/包装脚本同批 |
| 1845 | `scripts/disk-hygiene.ps1` | 仓库门禁、打包或分析工具：PowerShell 脚本。 | 文档与门禁 / 工具 | 与调用它的 verify/CI/包装脚本同批 |
| 1846 | `scripts/doc-claim-contracts.json` | 仓库门禁、打包或分析工具：JSON 数据/配置。 | 文档与门禁 / 工具 | 与调用它的 verify/CI/包装脚本同批 |
| 1847 | `scripts/evidence/after-desktop-1440.png` | 官网/界面验证证据：图片/截图证据。 | 官网与证据 | 按官网验收组归档 |
| 1848 | `scripts/evidence/after-mobile-390.png` | 官网/界面验证证据：图片/截图证据。 | 官网与证据 | 按官网验收组归档 |
| 1849 | `scripts/evidence/compare-after-desktop-1440.png` | 官网/界面验证证据：图片/截图证据。 | 官网与证据 | 按官网验收组归档 |
| 1850 | `scripts/evidence/compare-after-mobile-390.png` | 官网/界面验证证据：图片/截图证据。 | 官网与证据 | 按官网验收组归档 |
| 1851 | `scripts/evidence/compare-before-desktop-1440.png` | 官网/界面验证证据：图片/截图证据。 | 官网与证据 | 按官网验收组归档 |
| 1852 | `scripts/evidence/compare-before-mobile-390.png` | 官网/界面验证证据：图片/截图证据。 | 官网与证据 | 按官网验收组归档 |
| 1853 | `scripts/evidence/compare-diff-desktop-1440.png` | 官网/界面验证证据：图片/截图证据。 | 官网与证据 | 按官网验收组归档 |
| 1854 | `scripts/evidence/compare-diff-mobile-390.png` | 官网/界面验证证据：图片/截图证据。 | 官网与证据 | 按官网验收组归档 |
| 1855 | `scripts/evidence/controlled-after-desktop-1440.png` | 官网/界面验证证据：图片/截图证据。 | 官网与证据 | 按官网验收组归档 |
| 1856 | `scripts/evidence/controlled-after-mobile-390.png` | 官网/界面验证证据：图片/截图证据。 | 官网与证据 | 按官网验收组归档 |
| 1857 | `scripts/evidence/controlled-before-desktop-1440.png` | 官网/界面验证证据：图片/截图证据。 | 官网与证据 | 按官网验收组归档 |
| 1858 | `scripts/evidence/controlled-before-mobile-390.png` | 官网/界面验证证据：图片/截图证据。 | 官网与证据 | 按官网验收组归档 |
| 1859 | `scripts/evidence/controlled-diff-desktop-1440.png` | 官网/界面验证证据：图片/截图证据。 | 官网与证据 | 按官网验收组归档 |
| 1860 | `scripts/evidence/controlled-diff-mobile-390.png` | 官网/界面验证证据：图片/截图证据。 | 官网与证据 | 按官网验收组归档 |
| 1861 | `scripts/evidence/final-first-screen-diff.json` | 官网/界面验证证据：JSON 数据/配置。 | 官网与证据 | 按官网验收组归档 |
| 1862 | `scripts/evidence/first-screen-diff-desktop-1440.png` | 官网/界面验证证据：图片/截图证据。 | 官网与证据 | 按官网验收组归档 |
| 1863 | `scripts/evidence/first-screen-diff-mobile-390.png` | 官网/界面验证证据：图片/截图证据。 | 官网与证据 | 按官网验收组归档 |
| 1864 | `scripts/evidence/license-desktop-1440.png` | 官网/界面验证证据：图片/截图证据。 | 官网与证据 | 按官网验收组归档 |
| 1865 | `scripts/evidence/license-mobile-390.png` | 官网/界面验证证据：图片/截图证据。 | 官网与证据 | 按官网验收组归档 |
| 1866 | `scripts/evidence/market-desktop-1440.png` | 官网/界面验证证据：图片/截图证据。 | 官网与证据 | 按官网验收组归档 |
| 1867 | `scripts/evidence/market-mobile-390.png` | 官网/界面验证证据：图片/截图证据。 | 官网与证据 | 按官网验收组归档 |
| 1868 | `scripts/evidence/static-after-desktop-1440.png` | 官网/界面验证证据：图片/截图证据。 | 官网与证据 | 按官网验收组归档 |
| 1869 | `scripts/evidence/static-after-mobile-390.png` | 官网/界面验证证据：图片/截图证据。 | 官网与证据 | 按官网验收组归档 |
| 1870 | `scripts/evidence/static-before-desktop-1440.png` | 官网/界面验证证据：图片/截图证据。 | 官网与证据 | 按官网验收组归档 |
| 1871 | `scripts/evidence/static-before-mobile-390.png` | 官网/界面验证证据：图片/截图证据。 | 官网与证据 | 按官网验收组归档 |
| 1872 | `scripts/evidence/static-diff-desktop-1440.png` | 官网/界面验证证据：图片/截图证据。 | 官网与证据 | 按官网验收组归档 |
| 1873 | `scripts/evidence/static-diff-mobile-390.png` | 官网/界面验证证据：图片/截图证据。 | 官网与证据 | 按官网验收组归档 |
| 1874 | `scripts/evidence/website-browser.json` | 官网/界面验证证据：JSON 数据/配置。 | 官网与证据 | 按官网验收组归档 |
| 1875 | `scripts/generate-third-party-inventory.py` | 仓库门禁、打包或分析工具：Python 脚本/测试。 | 文档与门禁 / 工具 | 与调用它的 verify/CI/包装脚本同批 |
| 1876 | `scripts/package_baota.py` | 仓库门禁、打包或分析工具：Python 脚本/测试。 | 文档与门禁 / 工具 | 与调用它的 verify/CI/包装脚本同批 |
| 1877 | `scripts/packs/run_pack.py` | 仓库门禁、打包或分析工具：Python 脚本/测试。 | 文档与门禁 / 工具 | 与调用它的 verify/CI/包装脚本同批 |
| 1878 | `scripts/pricing-test.cjs` | 仓库门禁、打包或分析工具：Node CommonJS 脚本。 | 文档与门禁 / 工具 | 与调用它的 verify/CI/包装脚本同批 |
| 1879 | `scripts/test_case_pack.py` | 仓库门禁、打包或分析工具：Python 脚本/测试。 | 文档与门禁 / 工具 | 与调用它的 verify/CI/包装脚本同批 |
| 1880 | `scripts/validate_plugin_manifest.py` | 仓库门禁、打包或分析工具：Python 脚本/测试。 | 文档与门禁 / 工具 | 与调用它的 verify/CI/包装脚本同批 |
| 1881 | `server/VERSION` | server 子项目源码、配置或测试：任务产物/数据文件。 | server 子项目 | 独立所有权评审 |
| 1882 | `server/app/__init__.py` | server 子项目源码、配置或测试：Python 脚本/测试。 | server 子项目 | 独立所有权评审 |
| 1883 | `server/app/admin_static/admin.css` | server 子项目源码、配置或测试：样式。 | server 子项目 | 独立所有权评审 |
| 1884 | `server/app/admin_static/admin.js` | server 子项目源码、配置或测试：JavaScript 脚本。 | server 子项目 | 独立所有权评审 |
| 1885 | `server/app/admin_static/index.html` | server 子项目源码、配置或测试：HTML 页面。 | server 子项目 | 独立所有权评审 |
| 1886 | `server/app/audit.py` | server 子项目源码、配置或测试：Python 脚本/测试。 | server 子项目 | 独立所有权评审 |
| 1887 | `server/app/auth.py` | server 子项目源码、配置或测试：Python 脚本/测试。 | server 子项目 | 独立所有权评审 |
| 1888 | `server/app/config.py` | server 子项目源码、配置或测试：Python 脚本/测试。 | server 子项目 | 独立所有权评审 |
| 1889 | `server/app/db.py` | server 子项目源码、配置或测试：Python 脚本/测试。 | server 子项目 | 独立所有权评审 |
| 1890 | `server/app/email_templates.py` | server 子项目源码、配置或测试：Python 脚本/测试。 | server 子项目 | 独立所有权评审 |
| 1891 | `server/app/envfile.py` | server 子项目源码、配置或测试：Python 脚本/测试。 | server 子项目 | 独立所有权评审 |
| 1892 | `server/app/errors.py` | server 子项目源码、配置或测试：Python 脚本/测试。 | server 子项目 | 独立所有权评审 |
| 1893 | `server/app/extended.py` | server 子项目源码、配置或测试：Python 脚本/测试。 | server 子项目 | 独立所有权评审 |
| 1894 | `server/app/main.py` | server 子项目源码、配置或测试：Python 脚本/测试。 | server 子项目 | 独立所有权评审 |
| 1895 | `server/app/security.py` | server 子项目源码、配置或测试：Python 脚本/测试。 | server 子项目 | 独立所有权评审 |
| 1896 | `server/app/storage.py` | server 子项目源码、配置或测试：Python 脚本/测试。 | server 子项目 | 独立所有权评审 |
| 1897 | `server/config/pages.json` | server 子项目源码、配置或测试：JSON 数据/配置。 | server 子项目 | 独立所有权评审 |
| 1898 | `server/db/schema.sql` | server 子项目源码、配置或测试：任务产物/数据文件。 | server 子项目 | 独立所有权评审 |
| 1899 | `server/db/seed.sql` | server 子项目源码、配置或测试：任务产物/数据文件。 | server 子项目 | 独立所有权评审 |
| 1900 | `server/scripts/__init__.py` | server 子项目源码、配置或测试：Python 脚本/测试。 | server 子项目 | 独立所有权评审 |
| 1901 | `server/scripts/bootstrap_auth.py` | server 子项目源码、配置或测试：Python 脚本/测试。 | server 子项目 | 独立所有权评审 |
| 1902 | `server/scripts/migrate.py` | server 子项目源码、配置或测试：Python 脚本/测试。 | server 子项目 | 独立所有权评审 |
| 1903 | `server/scripts/spawn_server.py` | server 子项目源码、配置或测试：Python 脚本/测试。 | server 子项目 | 独立所有权评审 |
| 1904 | `server/scripts/stop_server.py` | server 子项目源码、配置或测试：Python 脚本/测试。 | server 子项目 | 独立所有权评审 |
| 1905 | `server/tests/conftest.py` | server 子项目源码、配置或测试：Python 脚本/测试。 | server 子项目 | 独立所有权评审 |
| 1906 | `server/tests/test_admin_extended.py` | server 子项目源码、配置或测试：Python 脚本/测试。 | server 子项目 | 独立所有权评审 |
| 1907 | `server/tests/test_api.py` | server 子项目源码、配置或测试：Python 脚本/测试。 | server 子项目 | 独立所有权评审 |
| 1908 | `server/tests/test_migrate.py` | server 子项目源码、配置或测试：Python 脚本/测试。 | server 子项目 | 独立所有权评审 |
| 1909 | `templates/miniapp/alipay/app.js` | 小程序模板源文件：JavaScript 脚本。 | 小程序模板 | 与 miniapp scaffold 同组 |
| 1910 | `templates/miniapp/alipay/app.json` | 小程序模板源文件：JSON 数据/配置。 | 小程序模板 | 与 miniapp scaffold 同组 |
| 1911 | `templates/miniapp/alipay/mini.project.json` | 小程序模板源文件：JSON 数据/配置。 | 小程序模板 | 与 miniapp scaffold 同组 |
| 1912 | `templates/miniapp/alipay/pages/index/index.acss` | 小程序模板源文件：任务产物/数据文件。 | 小程序模板 | 与 miniapp scaffold 同组 |
| 1913 | `templates/miniapp/alipay/pages/index/index.axml` | 小程序模板源文件：任务产物/数据文件。 | 小程序模板 | 与 miniapp scaffold 同组 |
| 1914 | `templates/miniapp/alipay/pages/index/index.js` | 小程序模板源文件：JavaScript 脚本。 | 小程序模板 | 与 miniapp scaffold 同组 |
| 1915 | `templates/miniapp/douyin/app.js` | 小程序模板源文件：JavaScript 脚本。 | 小程序模板 | 与 miniapp scaffold 同组 |
| 1916 | `templates/miniapp/douyin/app.json` | 小程序模板源文件：JSON 数据/配置。 | 小程序模板 | 与 miniapp scaffold 同组 |
| 1917 | `templates/miniapp/douyin/pages/index/index.js` | 小程序模板源文件：JavaScript 脚本。 | 小程序模板 | 与 miniapp scaffold 同组 |
| 1918 | `templates/miniapp/douyin/pages/index/index.ttml` | 小程序模板源文件：任务产物/数据文件。 | 小程序模板 | 与 miniapp scaffold 同组 |
| 1919 | `templates/miniapp/douyin/pages/index/index.ttss` | 小程序模板源文件：任务产物/数据文件。 | 小程序模板 | 与 miniapp scaffold 同组 |
| 1920 | `templates/miniapp/douyin/project.tt.json` | 小程序模板源文件：JSON 数据/配置。 | 小程序模板 | 与 miniapp scaffold 同组 |
| 1921 | `templates/miniapp/wechat/app.js` | 小程序模板源文件：JavaScript 脚本。 | 小程序模板 | 与 miniapp scaffold 同组 |
| 1922 | `templates/miniapp/wechat/app.json` | 小程序模板源文件：JSON 数据/配置。 | 小程序模板 | 与 miniapp scaffold 同组 |
| 1923 | `templates/miniapp/wechat/pages/index/index.js` | 小程序模板源文件：JavaScript 脚本。 | 小程序模板 | 与 miniapp scaffold 同组 |
| 1924 | `templates/miniapp/wechat/pages/index/index.wxml` | 小程序模板源文件：任务产物/数据文件。 | 小程序模板 | 与 miniapp scaffold 同组 |
| 1925 | `templates/miniapp/wechat/pages/index/index.wxss` | 小程序模板源文件：任务产物/数据文件。 | 小程序模板 | 与 miniapp scaffold 同组 |
| 1926 | `templates/miniapp/wechat/project.config.json` | 小程序模板源文件：JSON 数据/配置。 | 小程序模板 | 与 miniapp scaffold 同组 |
| 1927 | `templates/miniapp/wechat/sitemap.json` | 小程序模板源文件：JSON 数据/配置。 | 小程序模板 | 与 miniapp scaffold 同组 |
| 1928 | `tsc.exit` | 历史命令退出码残留。 | 历史命令残留 | 排除提交；迁移到 E 盘证据目录 |
| 1929 | `tsc2.exit` | 历史命令退出码残留。 | 历史命令残留 | 排除提交；迁移到 E 盘证据目录 |
| 1930 | `website/README.md` | 对外官网页面、配置或脚本：Markdown 文档。 | 官网与证据 | 与官网改动及链接/价格守卫同组 |
| 1931 | `website/campaigns.json` | 对外官网页面、配置或脚本：JSON 数据/配置。 | 官网与证据 | 与官网改动及链接/价格守卫同组 |
| 1932 | `website/changelog.html` | 对外官网页面、配置或脚本：HTML 页面。 | 官网与证据 | 与官网改动及链接/价格守卫同组 |
| 1933 | `website/docs.html` | 对外官网页面、配置或脚本：HTML 页面。 | 官网与证据 | 与官网改动及链接/价格守卫同组 |
| 1934 | `website/download.html` | 对外官网页面、配置或脚本：HTML 页面。 | 官网与证据 | 与官网改动及链接/价格守卫同组 |
| 1935 | `website/field-notes.html` | 对外官网页面、配置或脚本：HTML 页面。 | 官网与证据 | 与官网改动及链接/价格守卫同组 |
| 1936 | `website/license-tiers.json` | 对外官网页面、配置或脚本：JSON 数据/配置。 | 官网与证据 | 与官网改动及链接/价格守卫同组 |
| 1937 | `website/license.html` | 对外官网页面、配置或脚本：HTML 页面。 | 官网与证据 | 与官网改动及链接/价格守卫同组 |
| 1938 | `website/market.html` | 对外官网页面、配置或脚本：HTML 页面。 | 官网与证据 | 与官网改动及链接/价格守卫同组 |
| 1939 | `website/omnipilot.html` | 对外官网页面、配置或脚本：HTML 页面。 | 官网与证据 | 与官网改动及链接/价格守卫同组 |
| 1940 | `website/pricing.js` | 对外官网页面、配置或脚本：JavaScript 脚本。 | 官网与证据 | 与官网改动及链接/价格守卫同组 |
| 1941 | `website/site-config.js` | 对外官网页面、配置或脚本：JavaScript 脚本。 | 官网与证据 | 与官网改动及链接/价格守卫同组 |
| 1942 | `webui-dev.exit` | 历史命令退出码残留。 | 历史命令残留 | 排除提交；迁移到 E 盘证据目录 |
| 1943 | `webui-dev2.exit` | 历史命令退出码残留。 | 历史命令残留 | 排除提交；迁移到 E 盘证据目录 |
| 1944 | `webui/.qa-tmp/a3-approval-probe.txt` | QA/测试临时运行产物：文本数据/证据。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1945 | `webui/.qa-tmp/block-crop-4x.png` | QA/测试临时运行产物：图片/截图证据。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1946 | `webui/.qa-tmp/context-pressure/after-full.png` | QA/测试临时运行产物：图片/截图证据。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1947 | `webui/.qa-tmp/context-pressure/after.png` | QA/测试临时运行产物：图片/截图证据。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1948 | `webui/.qa-tmp/context-pressure/before.png` | QA/测试临时运行产物：图片/截图证据。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1949 | `webui/.qa-tmp/ctxlost-alpha-false-after.png` | QA/测试临时运行产物：图片/截图证据。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1950 | `webui/.qa-tmp/ctxlost-alpha-false-before.png` | QA/测试临时运行产物：图片/截图证据。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1951 | `webui/.qa-tmp/ctxlost-alpha-true-after.png` | QA/测试临时运行产物：图片/截图证据。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1952 | `webui/.qa-tmp/ctxlost-alpha-true-before.png` | QA/测试临时运行产物：图片/截图证据。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1953 | `webui/.qa-tmp/ctxlost-color.cjs` | QA/测试临时运行产物：Node CommonJS 脚本。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1954 | `webui/.qa-tmp/diag2.cjs` | QA/测试临时运行产物：Node CommonJS 脚本。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1955 | `webui/.qa-tmp/gpu-info.cjs` | QA/测试临时运行产物：Node CommonJS 脚本。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1956 | `webui/.qa-tmp/lowres/before.png` | QA/测试临时运行产物：图片/截图证据。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1957 | `webui/.qa-tmp/lowres/size-16.png` | QA/测试临时运行产物：图片/截图证据。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1958 | `webui/.qa-tmp/lowres/size-2.png` | QA/测试临时运行产物：图片/截图证据。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1959 | `webui/.qa-tmp/lowres/size-4.png` | QA/测试临时运行产物：图片/截图证据。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1960 | `webui/.qa-tmp/lowres/size-8.png` | QA/测试临时运行产物：图片/截图证据。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1961 | `webui/.qa-tmp/normal-check/normal.png` | QA/测试临时运行产物：图片/截图证据。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1962 | `webui/.qa-tmp/opaque-probe/after-full.png` | QA/测试临时运行产物：图片/截图证据。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1963 | `webui/.qa-tmp/opaque-probe/after.png` | QA/测试临时运行产物：图片/截图证据。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1964 | `webui/.qa-tmp/opaque-probe/before.png` | QA/测试临时运行产物：图片/截图证据。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1965 | `webui/.qa-tmp/pet-context-pressure.cjs` | QA/测试临时运行产物：Node CommonJS 脚本。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1966 | `webui/.qa-tmp/pet-gpu-stress.cjs` | QA/测试临时运行产物：Node CommonJS 脚本。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1967 | `webui/.qa-tmp/pet-lowres-surface.cjs` | QA/测试临时运行产物：Node CommonJS 脚本。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1968 | `webui/.qa-tmp/pet-normal-check.cjs` | QA/测试临时运行产物：Node CommonJS 脚本。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1969 | `webui/.qa-tmp/pet-opaque-probe.cjs` | QA/测试临时运行产物：Node CommonJS 脚本。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1970 | `webui/.qa-tmp/pet-silent-loss.cjs` | QA/测试临时运行产物：Node CommonJS 脚本。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1971 | `webui/.qa-tmp/pet-surface-1x1.png` | QA/测试临时运行产物：图片/截图证据。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1972 | `webui/.qa-tmp/pet-surface-before.png` | QA/测试临时运行产物：图片/截图证据。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1973 | `webui/.qa-tmp/pet-surface-probe.cjs` | QA/测试临时运行产物：Node CommonJS 脚本。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1974 | `webui/.qa-tmp/plan-resume-1440.png` | QA/测试临时运行产物：图片/截图证据。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1975 | `webui/.qa-tmp/plan-resume-390.png` | QA/测试临时运行产物：图片/截图证据。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1976 | `webui/.qa-tmp/pwtest.cjs` | QA/测试临时运行产物：Node CommonJS 脚本。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1977 | `webui/.qa-tmp/rpc-a3-r3.mjs` | QA/测试临时运行产物：Node 模块脚本。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1978 | `webui/.qa-tmp/rpc-a3-small.mjs` | QA/测试临时运行产物：Node 模块脚本。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1979 | `webui/.qa-tmp/rpc-ping-18879.mjs` | QA/测试临时运行产物：Node 模块脚本。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1980 | `webui/.qa-tmp/rpc-taskball.mjs` | QA/测试临时运行产物：Node 模块脚本。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1981 | `webui/.qa-tmp/silent-loss/after-full.png` | QA/测试临时运行产物：图片/截图证据。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1982 | `webui/.qa-tmp/silent-loss/after.png` | QA/测试临时运行产物：图片/截图证据。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1983 | `webui/.qa-tmp/silent-loss/before.png` | QA/测试临时运行产物：图片/截图证据。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1984 | `webui/.qa-tmp/stress-frames/frame-000.png` | QA/测试临时运行产物：图片/截图证据。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1985 | `webui/.qa-tmp/stress-frames/frame-001.png` | QA/测试临时运行产物：图片/截图证据。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1986 | `webui/.qa-tmp/stress-frames/frame-002.png` | QA/测试临时运行产物：图片/截图证据。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1987 | `webui/.qa-tmp/stress-frames/frame-003.png` | QA/测试临时运行产物：图片/截图证据。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1988 | `webui/.qa-tmp/stress-frames/frame-004.png` | QA/测试临时运行产物：图片/截图证据。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1989 | `webui/.qa-tmp/stress-frames/frame-005.png` | QA/测试临时运行产物：图片/截图证据。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1990 | `webui/.qa-tmp/stress-frames/frame-006.png` | QA/测试临时运行产物：图片/截图证据。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1991 | `webui/.qa-tmp/stress-frames/frame-007.png` | QA/测试临时运行产物：图片/截图证据。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1992 | `webui/.qa-tmp/stress-frames/frame-008.png` | QA/测试临时运行产物：图片/截图证据。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1993 | `webui/.qa-tmp/stress-frames/frame-009.png` | QA/测试临时运行产物：图片/截图证据。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1994 | `webui/.qa-tmp/stress-frames/frame-010.png` | QA/测试临时运行产物：图片/截图证据。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1995 | `webui/.qa-tmp/stress-frames/frame-011.png` | QA/测试临时运行产物：图片/截图证据。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1996 | `webui/.qa-tmp/stress-frames/frame-012.png` | QA/测试临时运行产物：图片/截图证据。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1997 | `webui/.qa-tmp/stress-frames/frame-013.png` | QA/测试临时运行产物：图片/截图证据。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1998 | `webui/.qa-tmp/stress-frames/frame-014.png` | QA/测试临时运行产物：图片/截图证据。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 1999 | `webui/.qa-tmp/stress-frames/frame-015.png` | QA/测试临时运行产物：图片/截图证据。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 2000 | `webui/.qa-tmp/stress-frames/frame-016.png` | QA/测试临时运行产物：图片/截图证据。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 2001 | `webui/.qa-tmp/stress-frames/frame-017.png` | QA/测试临时运行产物：图片/截图证据。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 2002 | `webui/.qa-tmp/stress-frames/frame-018.png` | QA/测试临时运行产物：图片/截图证据。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 2003 | `webui/.qa-tmp/stress-frames/frame-019.png` | QA/测试临时运行产物：图片/截图证据。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 2004 | `webui/.qa-tmp/stress-frames/frame-020.png` | QA/测试临时运行产物：图片/截图证据。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 2005 | `webui/.qa-tmp/stress-frames/frame-021.png` | QA/测试临时运行产物：图片/截图证据。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 2006 | `webui/.qa-tmp/stress-frames/frame-022.png` | QA/测试临时运行产物：图片/截图证据。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 2007 | `webui/.qa-tmp/stress-frames/frame-023.png` | QA/测试临时运行产物：图片/截图证据。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 2008 | `webui/.qa-tmp/stress-frames/frame-024.png` | QA/测试临时运行产物：图片/截图证据。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 2009 | `webui/.qa-tmp/stress-frames/frame-025.png` | QA/测试临时运行产物：图片/截图证据。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 2010 | `webui/.qa-tmp/stress-frames/frame-026.png` | QA/测试临时运行产物：图片/截图证据。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 2011 | `webui/.qa-tmp/stress-frames/frame-027.png` | QA/测试临时运行产物：图片/截图证据。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 2012 | `webui/.qa-tmp/stress-frames/frame-028.png` | QA/测试临时运行产物：图片/截图证据。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 2013 | `webui/.qa-tmp/stress-frames/frame-029.png` | QA/测试临时运行产物：图片/截图证据。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 2014 | `webui/.qa-tmp/stress-frames/frame-030.png` | QA/测试临时运行产物：图片/截图证据。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 2015 | `webui/.qa-tmp/stress-frames/frame-031.png` | QA/测试临时运行产物：图片/截图证据。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 2016 | `webui/.qa-tmp/stress-frames/frame-032.png` | QA/测试临时运行产物：图片/截图证据。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 2017 | `webui/.qa-tmp/stress-frames/frame-033.png` | QA/测试临时运行产物：图片/截图证据。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 2018 | `webui/.qa-tmp/stress-frames/frame-034.png` | QA/测试临时运行产物：图片/截图证据。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 2019 | `webui/.qa-tmp/stress-frames/frame-035.png` | QA/测试临时运行产物：图片/截图证据。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 2020 | `webui/.qa-tmp/stress-frames/frame-036.png` | QA/测试临时运行产物：图片/截图证据。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 2021 | `webui/.qa-tmp/stress-frames/frame-037.png` | QA/测试临时运行产物：图片/截图证据。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 2022 | `webui/.qa-tmp/stress-frames/frame-038.png` | QA/测试临时运行产物：图片/截图证据。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 2023 | `webui/.qa-tmp/stress-frames/frame-039.png` | QA/测试临时运行产物：图片/截图证据。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 2024 | `webui/.qa-tmp/stress-frames/frame-040.png` | QA/测试临时运行产物：图片/截图证据。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 2025 | `webui/.qa-tmp/stress-frames/state.json` | QA/测试临时运行产物：JSON 数据/配置。 | 测试临时产物 | 排除提交；保留到对应验收结束 |
| 2026 | `webui/e2e/capability-packs.spec.ts` | Web 控制台 E2E 或架构守卫：TypeScript 源码/测试。 | 前端门禁与 E2E | 与对应前端实现同组 |
| 2027 | `webui/e2e/shell-viewport.spec.ts` | Web 控制台 E2E 或架构守卫：TypeScript 源码/测试。 | 前端门禁与 E2E | 与对应前端实现同组 |
| 2028 | `webui/e2e/silent-failures.spec.ts` | Web 控制台 E2E 或架构守卫：TypeScript 源码/测试。 | 前端门禁与 E2E | 与对应前端实现同组 |
| 2029 | `webui/scripts/check-status-event-kinds.mjs` | Web 控制台 E2E 或架构守卫：Node 模块脚本。 | 前端门禁与 E2E | 与对应前端实现同组 |
| 2030 | `webui/src/capabilities/packs/packs.test.ts` | Web 控制台新增源码或回归：TypeScript 源码/测试。 | 能力包撤线与 Formation | 按工作线与对应实现同批；禁止只提交测试或只提交实现 |
| 2031 | `webui/src/components/GatewayFailureBanner.test.ts` | Web 控制台新增源码或回归：TypeScript 源码/测试。 | 既有前端 WIP / Web 控制台 | 按工作线与对应实现同批；禁止只提交测试或只提交实现 |
| 2032 | `webui/src/components/ModalShell.test.ts` | Web 控制台新增源码或回归：TypeScript 源码/测试。 | 既有前端 WIP / Web 控制台 | 按工作线与对应实现同批；禁止只提交测试或只提交实现 |
| 2033 | `webui/src/components/UpdateDialog.test.ts` | Web 控制台新增源码或回归：TypeScript 源码/测试。 | 既有前端 WIP / Web 控制台 | 按工作线与对应实现同批；禁止只提交测试或只提交实现 |
| 2034 | `webui/src/components/boot/BootOrchestra.test.ts` | Web 控制台新增源码或回归：TypeScript 源码/测试。 | 既有前端 WIP / Web 控制台 | 按工作线与对应实现同批；禁止只提交测试或只提交实现 |
| 2035 | `webui/src/components/boot/bootGate.test.ts` | Web 控制台新增源码或回归：TypeScript 源码/测试。 | 既有前端 WIP / Web 控制台 | 按工作线与对应实现同批；禁止只提交测试或只提交实现 |
| 2036 | `webui/src/components/chat/AssistantMessage.receipt.test.ts` | 回执卡在真实工具证据/空证据下的正反回归。 | 回执卡 | 按工作线与对应实现同批；禁止只提交测试或只提交实现 |
| 2037 | `webui/src/components/chat/ChatComposer.affordance.test.ts` | Web 控制台新增源码或回归：TypeScript 源码/测试。 | 既有前端 WIP / 聊天面 | 按工作线与对应实现同批；禁止只提交测试或只提交实现 |
| 2038 | `webui/src/components/chat/ChatMessageList.virtual.bench.test.ts` | Web 控制台新增源码或回归：TypeScript 源码/测试。 | 会话读取与虚拟滚动 | 按工作线与对应实现同批；禁止只提交测试或只提交实现 |
| 2039 | `webui/src/components/chat/ChatMessageList.virtual.test.ts` | Web 控制台新增源码或回归：TypeScript 源码/测试。 | 会话读取与虚拟滚动 | 按工作线与对应实现同批；禁止只提交测试或只提交实现 |
| 2040 | `webui/src/components/chat/ChatTurnRecoveryBanner.test.ts` | 断网续跑状态卡回归。 | 网络恢复与续跑 | 按工作线与对应实现同批；禁止只提交测试或只提交实现 |
| 2041 | `webui/src/components/chat/ChatTurnRecoveryBanner.vue` | 断网等待、已恢复与中断续跑的人话状态卡。 | 网络恢复与续跑 | 按工作线与对应实现同批；禁止只提交测试或只提交实现 |
| 2042 | `webui/src/components/chat/FileChangesDrawer.acceptAll.test.ts` | Web 控制台新增源码或回归：TypeScript 源码/测试。 | 既有前端 WIP / 聊天面 | 按工作线与对应实现同批；禁止只提交测试或只提交实现 |
| 2043 | `webui/src/components/chat/SystemMessage.errorCard.test.ts` | Web 控制台新增源码或回归：TypeScript 源码/测试。 | 既有前端 WIP / 聊天面 | 按工作线与对应实现同批；禁止只提交测试或只提交实现 |
| 2044 | `webui/src/components/chat/WorkEvidenceStrip.test.ts` | Web 控制台新增源码或回归：TypeScript 源码/测试。 | 既有前端 WIP / 聊天面 | 按工作线与对应实现同批；禁止只提交测试或只提交实现 |
| 2045 | `webui/src/components/pet/pet3d/canvasHealth.test.ts` | Web 控制台新增源码或回归：TypeScript 源码/测试。 | 既有前端 WIP / 桌宠 | 按工作线与对应实现同批；禁止只提交测试或只提交实现 |
| 2046 | `webui/src/components/pet/petCapabilities.test.ts` | Web 控制台新增源码或回归：TypeScript 源码/测试。 | 既有前端 WIP / 桌宠 | 按工作线与对应实现同批；禁止只提交测试或只提交实现 |
| 2047 | `webui/src/components/pet/petCardPlacement.test.ts` | Web 控制台新增源码或回归：TypeScript 源码/测试。 | 既有前端 WIP / 桌宠 | 按工作线与对应实现同批；禁止只提交测试或只提交实现 |
| 2048 | `webui/src/components/pet/petOcclusion.test.ts` | Web 控制台新增源码或回归：TypeScript 源码/测试。 | 既有前端 WIP / 桌宠 | 按工作线与对应实现同批；禁止只提交测试或只提交实现 |
| 2049 | `webui/src/components/pet/petPreference.test.ts` | Web 控制台新增源码或回归：TypeScript 源码/测试。 | 既有前端 WIP / 桌宠 | 按工作线与对应实现同批；禁止只提交测试或只提交实现 |
| 2050 | `webui/src/components/pet/petPulse.test.ts` | Web 控制台新增源码或回归：TypeScript 源码/测试。 | 既有前端 WIP / 桌宠 | 按工作线与对应实现同批；禁止只提交测试或只提交实现 |
| 2051 | `webui/src/components/pet/skins.test.ts` | Web 控制台新增源码或回归：TypeScript 源码/测试。 | 既有前端 WIP / 桌宠 | 按工作线与对应实现同批；禁止只提交测试或只提交实现 |
| 2052 | `webui/src/components/settings/CustomProvidersSection.test.ts` | Web 控制台新增源码或回归：TypeScript 源码/测试。 | 既有前端 WIP / Web 控制台 | 按工作线与对应实现同批；禁止只提交测试或只提交实现 |
| 2053 | `webui/src/components/shell/BottomSheetHost.test.ts` | Web 控制台新增源码或回归：TypeScript 源码/测试。 | 既有前端 WIP / Web 控制台 | 按工作线与对应实现同批；禁止只提交测试或只提交实现 |
| 2054 | `webui/src/components/shell/DockHost.test.ts` | Web 控制台新增源码或回归：TypeScript 源码/测试。 | 既有前端 WIP / Web 控制台 | 按工作线与对应实现同批；禁止只提交测试或只提交实现 |
| 2055 | `webui/src/components/shell/DockTaskFeed.test.ts` | Web 控制台新增源码或回归：TypeScript 源码/测试。 | 既有前端 WIP / Web 控制台 | 按工作线与对应实现同批；禁止只提交测试或只提交实现 |
| 2056 | `webui/src/components/shell/ShellM0Demo.vue` | Web 控制台新增源码或回归：Vue 组件。 | 既有前端 WIP / Web 控制台 | 按工作线与对应实现同批；禁止只提交测试或只提交实现 |
| 2057 | `webui/src/components/shell/TopDropPanel.test.ts` | Web 控制台新增源码或回归：TypeScript 源码/测试。 | 既有前端 WIP / Web 控制台 | 按工作线与对应实现同批；禁止只提交测试或只提交实现 |
| 2058 | `webui/src/components/shell/TopbarStatusBand.test.ts` | Web 控制台新增源码或回归：TypeScript 源码/测试。 | 既有前端 WIP / Web 控制台 | 按工作线与对应实现同批；禁止只提交测试或只提交实现 |
| 2059 | `webui/src/components/shell/shellM0Demo.ts` | Web 控制台新增源码或回归：TypeScript 源码/测试。 | 既有前端 WIP / Web 控制台 | 按工作线与对应实现同批；禁止只提交测试或只提交实现 |
| 2060 | `webui/src/composables/chat/chatColumnLayout.test.ts` | Web 控制台新增源码或回归：TypeScript 源码/测试。 | 既有前端 WIP / 聊天状态 | 按工作线与对应实现同批；禁止只提交测试或只提交实现 |
| 2061 | `webui/src/composables/chat/chatHistoryCache.ts` | 按 owner 隔离的会话历史 LRU 缓存与失效。 | 会话读取与虚拟滚动 | 按工作线与对应实现同批；禁止只提交测试或只提交实现 |
| 2062 | `webui/src/composables/chat/taskAxis.guard.test.ts` | Web 控制台新增源码或回归：TypeScript 源码/测试。 | 既有前端 WIP / 聊天状态 | 按工作线与对应实现同批；禁止只提交测试或只提交实现 |
| 2063 | `webui/src/composables/chat/useChatHistory.cache.bench.test.ts` | Web 控制台新增源码或回归：TypeScript 源码/测试。 | 既有前端 WIP / 聊天状态 | 按工作线与对应实现同批；禁止只提交测试或只提交实现 |
| 2064 | `webui/src/composables/chat/useChatHistory.cache.test.ts` | Web 控制台新增源码或回归：TypeScript 源码/测试。 | 既有前端 WIP / 聊天状态 | 按工作线与对应实现同批；禁止只提交测试或只提交实现 |
| 2065 | `webui/src/composables/chat/useChatSend.resumeInterrupted.test.ts` | Web 控制台新增源码或回归：TypeScript 源码/测试。 | 网络恢复与续跑 | 按工作线与对应实现同批；禁止只提交测试或只提交实现 |
| 2066 | `webui/src/composables/chat/useChatSend.retry.test.ts` | Web 控制台新增源码或回归：TypeScript 源码/测试。 | 网络恢复与续跑 | 按工作线与对应实现同批；禁止只提交测试或只提交实现 |
| 2067 | `webui/src/composables/chat/useChatSidebarPanels.taskAxis.test.ts` | Web 控制台新增源码或回归：TypeScript 源码/测试。 | 既有前端 WIP / 聊天状态 | 按工作线与对应实现同批；禁止只提交测试或只提交实现 |
| 2068 | `webui/src/composables/chat/useWorkEvidence.test.ts` | Web 控制台新增源码或回归：TypeScript 源码/测试。 | 既有前端 WIP / 聊天状态 | 按工作线与对应实现同批；禁止只提交测试或只提交实现 |
| 2069 | `webui/src/composables/shell/shellLayout.test.ts` | Web 控制台新增源码或回归：TypeScript 源码/测试。 | 既有前端 WIP / Web 控制台 | 按工作线与对应实现同批；禁止只提交测试或只提交实现 |
| 2070 | `webui/src/composables/shell/shellLayoutStore.test.ts` | Web 控制台新增源码或回归：TypeScript 源码/测试。 | 既有前端 WIP / Web 控制台 | 按工作线与对应实现同批；禁止只提交测试或只提交实现 |
| 2071 | `webui/src/composables/shell/shellLayoutStore.ts` | Web 控制台新增源码或回归：TypeScript 源码/测试。 | 既有前端 WIP / Web 控制台 | 按工作线与对应实现同批；禁止只提交测试或只提交实现 |
| 2072 | `webui/src/composables/shell/shellShortcuts.test.ts` | Web 控制台新增源码或回归：TypeScript 源码/测试。 | 既有前端 WIP / Web 控制台 | 按工作线与对应实现同批；禁止只提交测试或只提交实现 |
| 2073 | `webui/src/composables/shell/useShellShortcuts.test.ts` | Web 控制台新增源码或回归：TypeScript 源码/测试。 | 既有前端 WIP / Web 控制台 | 按工作线与对应实现同批；禁止只提交测试或只提交实现 |
| 2074 | `webui/src/composables/ui/tipPlacement.test.ts` | Web 控制台新增源码或回归：TypeScript 源码/测试。 | 既有前端 WIP / Web 控制台 | 按工作线与对应实现同批；禁止只提交测试或只提交实现 |
| 2075 | `webui/src/composables/useDynamicWindow.test.ts` | 动态虚拟窗口单元回归。 | 会话读取与虚拟滚动 | 按工作线与对应实现同批；禁止只提交测试或只提交实现 |
| 2076 | `webui/src/composables/useDynamicWindow.ts` | 动态测高虚拟窗口、前置补页滚动补偿与稳定 key 定位。 | 会话读取与虚拟滚动 | 按工作线与对应实现同批；禁止只提交测试或只提交实现 |
| 2077 | `webui/src/directives/tip.test.ts` | Web 控制台新增源码或回归：TypeScript 源码/测试。 | 既有前端 WIP / Web 控制台 | 按工作线与对应实现同批；禁止只提交测试或只提交实现 |
| 2078 | `webui/src/features/cost-visibility/ByokStatusCard.test.ts` | Web 控制台新增源码或回归：TypeScript 源码/测试。 | 既有前端 WIP / Web 控制台 | 按工作线与对应实现同批；禁止只提交测试或只提交实现 |
| 2079 | `webui/src/features/formation/FormationDock.test.ts` | Web 控制台新增源码或回归：TypeScript 源码/测试。 | 能力包撤线与 Formation | 按工作线与对应实现同批；禁止只提交测试或只提交实现 |
| 2080 | `webui/src/features/formation/FormationDock.vue` | Web 控制台新增源码或回归：Vue 组件。 | 能力包撤线与 Formation | 按工作线与对应实现同批；禁止只提交测试或只提交实现 |
| 2081 | `webui/src/features/formation/FormationView.test.ts` | Web 控制台新增源码或回归：TypeScript 源码/测试。 | 能力包撤线与 Formation | 按工作线与对应实现同批；禁止只提交测试或只提交实现 |
| 2082 | `webui/src/features/formation/api.test.ts` | Web 控制台新增源码或回归：TypeScript 源码/测试。 | 既有前端 WIP / Formation | 按工作线与对应实现同批；禁止只提交测试或只提交实现 |
| 2083 | `webui/src/features/formation/guard.test.ts` | Web 控制台新增源码或回归：TypeScript 源码/测试。 | 既有前端 WIP / Formation | 按工作线与对应实现同批；禁止只提交测试或只提交实现 |
| 2084 | `webui/src/features/media-edit/model.test.ts` | Web 控制台新增源码或回归：TypeScript 源码/测试。 | 既有前端 WIP / Web 控制台 | 按工作线与对应实现同批；禁止只提交测试或只提交实现 |
| 2085 | `webui/src/features/media-edit/noRoute.guard.test.ts` | Web 控制台新增源码或回归：TypeScript 源码/测试。 | 既有前端 WIP / Web 控制台 | 按工作线与对应实现同批；禁止只提交测试或只提交实现 |
| 2086 | `webui/src/features/turn-changeset/SessionTimelinePanel.test.ts` | Web 控制台新增源码或回归：TypeScript 源码/测试。 | 既有前端 WIP / 会话时间轴与回合变更 | 按工作线与对应实现同批；禁止只提交测试或只提交实现 |
| 2087 | `webui/src/features/turn-changeset/TurnChangeSetList.test.ts` | Web 控制台新增源码或回归：TypeScript 源码/测试。 | 既有前端 WIP / 会话时间轴与回合变更 | 按工作线与对应实现同批；禁止只提交测试或只提交实现 |
| 2088 | `webui/src/features/turn-changeset/model.test.ts` | Web 控制台新增源码或回归：TypeScript 源码/测试。 | 既有前端 WIP / 会话时间轴与回合变更 | 按工作线与对应实现同批；禁止只提交测试或只提交实现 |
| 2089 | `webui/src/features/turn-changeset/timelineModel.test.ts` | Web 控制台新增源码或回归：TypeScript 源码/测试。 | 既有前端 WIP / 会话时间轴与回合变更 | 按工作线与对应实现同批；禁止只提交测试或只提交实现 |
| 2090 | `webui/src/features/turn-changeset/useSessionTimeline.test.ts` | Web 控制台新增源码或回归：TypeScript 源码/测试。 | 既有前端 WIP / 会话时间轴与回合变更 | 按工作线与对应实现同批；禁止只提交测试或只提交实现 |
| 2091 | `webui/src/features/turn-changeset/useTurnChangeSet.test.ts` | Web 控制台新增源码或回归：TypeScript 源码/测试。 | 既有前端 WIP / 会话时间轴与回合变更 | 按工作线与对应实现同批；禁止只提交测试或只提交实现 |
| 2092 | `webui/src/features/turn-summary/TurnSummaryCard.test.ts` | Web 控制台新增源码或回归：TypeScript 源码/测试。 | 既有前端 WIP / Web 控制台 | 按工作线与对应实现同批；禁止只提交测试或只提交实现 |
| 2093 | `webui/src/features/turn-summary/turnMetrics.test.ts` | Web 控制台新增源码或回归：TypeScript 源码/测试。 | 既有前端 WIP / Web 控制台 | 按工作线与对应实现同批；禁止只提交测试或只提交实现 |
| 2094 | `webui/src/router/primaryRail.test.ts` | Web 控制台新增源码或回归：TypeScript 源码/测试。 | 能力包撤线与 Formation | 按工作线与对应实现同批；禁止只提交测试或只提交实现 |
| 2095 | `webui/src/styles/chat-surface-v2.virtual.contract.test.ts` | Web 控制台新增源码或回归：TypeScript 源码/测试。 | 会话读取与虚拟滚动 | 按工作线与对应实现同批；禁止只提交测试或只提交实现 |
| 2096 | `webui/src/styles/layers.contract.test.ts` | Web 控制台新增源码或回归：TypeScript 源码/测试。 | 既有前端 WIP / 前端样式与设计令牌 | 按工作线与对应实现同批；禁止只提交测试或只提交实现 |
| 2097 | `webui/src/styles/layers.ts` | Web 控制台新增源码或回归：TypeScript 源码/测试。 | 既有前端 WIP / 前端样式与设计令牌 | 按工作线与对应实现同批；禁止只提交测试或只提交实现 |
| 2098 | `webui/src/utils/chat/errorCardClearance.test.ts` | Web 控制台新增源码或回归：TypeScript 源码/测试。 | 既有前端 WIP / Web 控制台 | 按工作线与对应实现同批；禁止只提交测试或只提交实现 |
| 2099 | `webui/src/utils/chat/messageTarget.test.ts` | 消息目标补页定位回归。 | 会话读取与虚拟滚动 | 按工作线与对应实现同批；禁止只提交测试或只提交实现 |
| 2100 | `webui/src/utils/chat/messageTarget.ts` | 搜索命中消息的补页加载与定位辅助。 | 会话读取与虚拟滚动 | 按工作线与对应实现同批；禁止只提交测试或只提交实现 |
| 2101 | `webui/src/utils/chat/providerFailure.test.ts` | Web 控制台新增源码或回归：TypeScript 源码/测试。 | 既有前端 WIP / Web 控制台 | 按工作线与对应实现同批；禁止只提交测试或只提交实现 |
| 2102 | `webui/src/utils/chat/taskAxis.test.ts` | Web 控制台新增源码或回归：TypeScript 源码/测试。 | 既有前端 WIP / Web 控制台 | 按工作线与对应实现同批；禁止只提交测试或只提交实现 |
| 2103 | `webui/src/utils/chat/turnOrder.test.ts` | Web 控制台新增源码或回归：TypeScript 源码/测试。 | 既有前端 WIP / Web 控制台 | 按工作线与对应实现同批；禁止只提交测试或只提交实现 |
| 2104 | `webui/src/utils/gatewayFailure.test.ts` | Web 控制台新增源码或回归：TypeScript 源码/测试。 | 既有前端 WIP / Web 控制台 | 按工作线与对应实现同批；禁止只提交测试或只提交实现 |
| 2105 | `webui/src/utils/updateStatePreservation.test.ts` | Web 控制台新增源码或回归：TypeScript 源码/测试。 | 既有前端 WIP / Web 控制台 | 按工作线与对应实现同批；禁止只提交测试或只提交实现 |
| 2106 | `webui/src/views/MiniappView.test.ts` | Web 控制台新增源码或回归：TypeScript 源码/测试。 | 既有前端 WIP / Web 控制台 | 按工作线与对应实现同批；禁止只提交测试或只提交实现 |
| 2107 | `webui/src/views/PetOverlayView.telemetry.test.ts` | Web 控制台新增源码或回归：TypeScript 源码/测试。 | 既有前端 WIP / Web 控制台 | 按工作线与对应实现同批；禁止只提交测试或只提交实现 |
| 2108 | `webui/src/views/ReviewReportView.test.ts` | Web 控制台新增源码或回归：TypeScript 源码/测试。 | 既有前端 WIP / Web 控制台 | 按工作线与对应实现同批；禁止只提交测试或只提交实现 |
| 2109 | `webui/src/views/TaskOverlayView.test.ts` | Web 控制台新增源码或回归：TypeScript 源码/测试。 | 既有前端 WIP / Web 控制台 | 按工作线与对应实现同批；禁止只提交测试或只提交实现 |
| 2110 | `webui/tmp-formation-e2e.mjs` | Web 控制台任务辅助文件：Node 模块脚本。 | 前端任务辅助 | 临时探针排除；正式守卫按主题提交 |
| 2111 | `work/pet-routes-verify.mjs` | 仓库根/其他任务文件：Node 模块脚本。 | 未归因任务文件 | 人工确认来源；未知残留不得直接提交 |
| 2112 | `work/pet-verify.mjs` | 仓库根/其他任务文件：Node 模块脚本。 | 未归因任务文件 | 人工确认来源；未知残留不得直接提交 |
| 2113 | `work/screenshots-marguerite/pet-1024.png` | 界面走查截图：图片/截图证据。 | 界面证据 | 证据组归档；不进源码原子包 |
| 2114 | `work/screenshots-marguerite/pet-1440.png` | 界面走查截图：图片/截图证据。 | 界面证据 | 证据组归档；不进源码原子包 |
| 2115 | `work/screenshots-marguerite/pet-390-forced.png` | 界面走查截图：图片/截图证据。 | 界面证据 | 证据组归档；不进源码原子包 |
| 2116 | `work/screenshots-marguerite/pet-390.png` | 界面走查截图：图片/截图证据。 | 界面证据 | 证据组归档；不进源码原子包 |
| 2117 | `work/screenshots-marguerite/pet-card-1024.png` | 界面走查截图：图片/截图证据。 | 界面证据 | 证据组归档；不进源码原子包 |
| 2118 | `work/screenshots-marguerite/pet-card-1440.png` | 界面走查截图：图片/截图证据。 | 界面证据 | 证据组归档；不进源码原子包 |
| 2119 | `work/screenshots-marguerite/pet-route-sessions-1024.png` | 界面走查截图：图片/截图证据。 | 界面证据 | 证据组归档；不进源码原子包 |
| 2120 | `work/screenshots-marguerite/pet-route-sessions-1440.png` | 界面走查截图：图片/截图证据。 | 界面证据 | 证据组归档；不进源码原子包 |
| 2121 | `work/screenshots-marguerite/pet-route-usage-1024.png` | 界面走查截图：图片/截图证据。 | 界面证据 | 证据组归档；不进源码原子包 |
| 2122 | `work/screenshots-marguerite/pet-route-usage-1440.png` | 界面走查截图：图片/截图证据。 | 界面证据 | 证据组归档；不进源码原子包 |
| 2123 | `work/screenshots-trae/01-assistant-workbench.png` | 界面走查截图：图片/截图证据。 | 界面证据 | 证据组归档；不进源码原子包 |
| 2124 | `work/screenshots-trae/01-new-task-home.png` | 界面走查截图：图片/截图证据。 | 界面证据 | 证据组归档；不进源码原子包 |
| 2125 | `work/screenshots-trae/02-assistant-main.png` | 界面走查截图：图片/截图证据。 | 界面证据 | 证据组归档；不进源码原子包 |
| 2126 | `work/screenshots-trae/02-tool-calls-collapsed.png` | 界面走查截图：图片/截图证据。 | 界面证据 | 证据组归档；不进源码原子包 |
| 2127 | `work/screenshots-trae/03-multi-task-queue.png` | 界面走查截图：图片/截图证据。 | 界面证据 | 证据组归档；不进源码原子包 |
| 2128 | `work/screenshots-trae/03-task-detail-running.png` | 界面走查截图：图片/截图证据。 | 界面证据 | 证据组归档；不进源码原子包 |
| 2129 | `work/screenshots-trae/04-artifact-card-and-queue.png` | 界面走查截图：图片/截图证据。 | 界面证据 | 证据组归档；不进源码原子包 |
| 2130 | `work/screenshots-trae/04-artifact-preview-fullscreen.png` | 界面走查截图：图片/截图证据。 | 界面证据 | 证据组归档；不进源码原子包 |
| 2131 | `work/screenshots-trae/04-artifact-preview-overlay.png` | 界面走查截图：图片/截图证据。 | 界面证据 | 证据组归档；不进源码原子包 |
| 2132 | `work/screenshots-trae/05-artifacts-page.png` | 界面走查截图：图片/截图证据。 | 界面证据 | 证据组归档；不进源码原子包 |
| 2133 | `work/screenshots-trae/05-sidebar-hierarchy.png` | 界面走查截图：图片/截图证据。 | 界面证据 | 证据组归档；不进源码原子包 |
| 2134 | `work/screenshots-trae/05-topbar-hierarchy.png` | 界面走查截图：图片/截图证据。 | 界面证据 | 证据组归档；不进源码原子包 |
| 2135 | `work/screenshots-trae/index.md` | 界面走查截图：Markdown 文档。 | 界面证据 | 证据组归档；不进源码原子包 |
| 2136 | `work/trae-pet-design-review.md` | 仓库根/其他任务文件：Markdown 文档。 | 未归因任务文件 | 人工确认来源；未知残留不得直接提交 |

