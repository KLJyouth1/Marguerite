# 2026-11-03 未跟踪成果同批提交清单

> 快照：2026-11-03T15:27:04+08:00；HEAD `526c0a7`。只生成清单与候选命令，**未执行 `git add` / `commit` / `push` / `stash`**。
> 工作树有并发改动，计数以本快照为准。`target-*`、`.qa-tmp`、日志与构建产物不在清单内，禁止用 `git add -A` 代替路径白名单。

## 1. 实测规模

- 一致性检查（15:27 后复跑）：4,350 条 tracked-source 引用中，**134 条 referenced-untracked / 105 个唯一直接目标 / 0 条 missing-target**，exit 1；12 项反例自检 exit 0。
- 直接目标递归展开后为 **150** 个文件；门禁直接调用与运行时基线补 15 个；本次一致性检查器 1 个；`package_app.cmd` 新增的第三方声明调用再补 1 个。
- **最小同批集合：167 个未跟踪文件，3,115,527 B**：`core/src` 78、`webui/src` 72、`scripts/` 17。

## 2. #122 档位与同族守卫

**选择 (a)：保留仓根 `working-directory`，不改 `ci.yml`。** 扫描器同时读取 `webui/src` 与仓根基线，`webui/scripts/` 没有已跟踪等价物。`scripts/check-silent-failures.mjs` 与 `scripts/silent-failures-baseline.json` 已在最小集合。
改前 `git ls-files --error-unmatch` 对二者 exit 1；改后本地 Node 能加载并扫描 834 文件，但守卫本身 **exit 1 / 15 条 NEW silent-failure**。这 15 条是实质结果，未放宽基线、未改业务文件。
同族按仓根 `scripts/` 独立 `check-*` / `check_` 脚本、且 verify/CI 均不引用统计：当前 **11 个既有（未跟踪 5）**；加本次一致性脚本后 **12 个（未跟踪 6）**。`webui/scripts` 由 package.json 架构链调用，不混入。

| 脚本 | 其它引用 | 已进 git |
|---|---|---|
| `scripts/check-commit-consistency.py` | 本次新增；尚无 verify/CI 接线 | 否 |
| `scripts/check-design-authority.py` | docs/audit/2026-11-03-patch-trace-and-design-authority.md | 否 |
| `scripts/check-doc-quality.py` | 无 | 否 |
| `scripts/check-doc-size.py` | docs/agents/04-gotchas.md:9 | 否 |
| `scripts/check-effective-chain.py` | 无 | 是 |
| `scripts/check-installed-build.py` | docs/audit/2026-11-02-chat-export-gap-list.md | 否 |
| `scripts/check-lfs-models.py` | scripts/package_full.cmd:228 | 是 |
| `scripts/check-simple-task-latency.mjs` | 无 | 否 |
| `scripts/check_package_redlines.py` | scripts/README.md:43 | 是 |
| `scripts/check_plan_revision.py` | scripts/README.md:45 | 是 |
| `scripts/check_version_sync.mjs` | 无（verify.sh 使用同名 .py） | 是 |
| `scripts/check_visual_redlines.py` | scripts/README.md:44 | 是 |

这些无人调度脚本不属于 fresh-checkout 最小依赖；不要为了凑数接进 `verify.sh`。

## 3. 两档修法（未执行）

### A. 一起原子提交（推荐）

一次消除 tracked 修改与未跟踪闭包的交叉引用及 CI 缺模块；审查面较大，且 wiring 与 silent-failure 的真实红仍需后续处理。下面数组同时就是**按目录分组的最小清单**（目录注释含文件数/字节数，每行注释含引用者）。

```powershell
# 不用 git add -A；先暂存 tracked 修改，再加入下面的精确未跟踪白名单。
git add -u
$paths = @(
  # core/src/agent/ — 4 个文件，170,390 B
  'core/src/agent/energy_budget.rs',  # core/src/agent/mod.rs:14
  'core/src/agent/introspection.rs',  # core/src/agent/mod.rs:16
  'core/src/agent/sparse_activation.rs',  # core/src/agent/mod.rs:23
  'core/src/agent/turn_checkpoint.rs',  # core/src/agent/mod.rs:36
  # core/src/assistant/ — 1 个文件，36,350 B
  'core/src/assistant/companion.rs',  # core/src/assistant/mod.rs:18
  # core/src/automation/ — 1 个文件，9,674 B
  'core/src/automation/report.rs',  # core/src/automation/mod.rs:13
  # core/src/bot/ — 3 个文件，33,768 B
  'core/src/bot/migration.rs',  # core/src/bot/mod.rs:14
  'core/src/bot/mod.rs',  # core/src/lib.rs:15
  'core/src/bot/workspace.rs',  # core/src/bot/mod.rs:15
  # core/src/codeintel/ — 1 个文件，49,509 B
  'core/src/codeintel/reuse.rs',  # core/src/codeintel/mod.rs:8
  # core/src/context/ — 4 个文件，70,691 B
  'core/src/context/compaction.rs',  # core/src/context/mod.rs:8
  'core/src/context/compaction_policy.rs',  # core/src/context/mod.rs:9
  'core/src/context/handoff.rs',  # core/src/context/mod.rs:11
  'core/src/context/prefix_guard.rs',  # core/src/context/mod.rs:15
  # core/src/desktop_automation/ — 1 个文件，40,728 B
  'core/src/desktop_automation/pixel_evidence.rs',  # core/src/desktop_automation/mod.rs:33
  # core/src/doctor/ — 1 个文件，31,239 B
  'core/src/doctor/orphan_locks.rs',  # core/src/doctor/mod.rs:29
  # core/src/gateway/ — 9 个文件，297,742 B
  'core/src/gateway/custom_providers.rs',  # core/src/gateway/mod.rs:28
  'core/src/gateway/formation.rs',  # core/src/gateway/mod.rs:36
  'core/src/gateway/ledger.rs',  # core/src/gateway/mod.rs:40
  'core/src/gateway/market_install.rs',  # core/src/gateway/mod.rs:49
  'core/src/gateway/media_edit.rs',  # core/src/gateway/mod.rs:53
  'core/src/gateway/packs.rs',  # core/src/gateway/mod.rs:64
  'core/src/gateway/prompt_experiment.rs',  # core/src/gateway/mod.rs:71
  'core/src/gateway/session_timeline.rs',  # core/src/gateway/mod.rs:82
  'core/src/gateway/task_ball.rs',  # core/src/gateway/mod.rs:91
  # core/src/gateway/market_install/ — 1 个文件，38,734 B
  'core/src/gateway/market_install/tests.rs',  # core/src/gateway/market_install.rs:1674
  # core/src/governance/ — 8 个文件，156,215 B
  'core/src/governance/degradation_ladder.rs',  # core/src/governance/mod.rs:16
  'core/src/governance/independent_review.rs',  # core/src/governance/mod.rs:17
  'core/src/governance/persona_charter.rs',  # core/src/governance/mod.rs:18
  'core/src/governance/quality_metrics.rs',  # core/src/governance/mod.rs:19
  'core/src/governance/reliability_engine.rs',  # core/src/governance/mod.rs:20
  'core/src/governance/scenario_policy.rs',  # core/src/governance/mod.rs:22
  'core/src/governance/settlement.rs',  # core/src/governance/mod.rs:23
  'core/src/governance/task_contract.rs',  # core/src/governance/mod.rs:24
  # core/src/guard/ — 1 个文件，39,760 B
  'core/src/guard/approval_policy.rs',  # core/src/guard/mod.rs:9
  # core/src/kb/ — 1 个文件，8,693 B
  'core/src/kb/fusion.rs',  # core/src/kb/mod.rs:11
  # core/src/memory/ — 4 个文件，72,874 B
  'core/src/memory/projection.rs',  # core/src/memory/mod.rs:23
  'core/src/memory/retrieval_intent.rs',  # core/src/memory/mod.rs:25
  'core/src/memory/temporal.rs',  # core/src/memory/mod.rs:30
  'core/src/memory/tiered_store.rs',  # core/src/memory/mod.rs:32
  # core/src/miniapp/ — 3 个文件，55,495 B
  'core/src/miniapp/diagnose.rs',  # core/src/miniapp/mod.rs:30
  'core/src/miniapp/mod.rs',  # core/src/lib.rs:99
  'core/src/miniapp/scaffold.rs',  # core/src/miniapp/mod.rs:31
  # core/src/model/ — 4 个文件，140,770 B
  'core/src/model/capability_matrix.rs',  # core/src/model/mod.rs:9
  'core/src/model/failure_policy.rs',  # core/src/model/mod.rs:14
  'core/src/model/prompt_cache_audit.rs',  # core/src/model/mod.rs:24
  'core/src/model/prompt_contract.rs',  # core/src/model/mod.rs:25
  # core/src/node/ — 1 个文件，38,308 B
  'core/src/node/mod.rs',  # core/src/lib.rs:104
  # core/src/plan/ — 1 个文件，9,239 B
  'core/src/plan/checkpoint.rs',  # core/src/plan/mod.rs:43
  # core/src/platform/ — 2 个文件，30,363 B
  'core/src/platform/mod.rs',  # core/src/lib.rs:100
  'core/src/platform/registry.rs',  # core/src/platform/mod.rs:2
  # core/src/review/ — 2 个文件，75,601 B
  'core/src/review/apply.rs',  # core/src/review/mod.rs:26
  'core/src/review/mod.rs',  # core/src/lib.rs:98
  # core/src/sandbox/ — 4 个文件，73,583 B
  'core/src/sandbox/docker.rs',  # core/src/sandbox/mod.rs:8
  'core/src/sandbox/path_guard.rs',  # core/src/sandbox/mod.rs:9
  'core/src/sandbox/provider.rs',  # core/src/sandbox/mod.rs:12
  'core/src/sandbox/snapshot.rs',  # core/src/sandbox/mod.rs:14
  # core/src/schedule/ — 1 个文件，19,546 B
  'core/src/schedule/runner.rs',  # core/src/schedule/mod.rs:16
  # core/src/session/ — 1 个文件，3,068 B
  'core/src/session/turn_anchor.rs',  # core/src/session/mod.rs:6
  # core/src/skills/ — 1 个文件，17,630 B
  'core/src/skills/invocation_policy.rs',  # core/src/skills/mod.rs:10
  # core/src/team/ — 12 个文件，256,737 B
  'core/src/team/audit.rs',  # core/src/team/mod.rs:41
  'core/src/team/bridge.rs',  # core/src/team/mod.rs:42
  'core/src/team/budget.rs',  # core/src/team/mod.rs:43
  'core/src/team/dag.rs',  # core/src/team/mod.rs:44
  'core/src/team/debate.rs',  # core/src/team/mod.rs:45
  'core/src/team/executor.rs',  # core/src/team/mod.rs:46
  'core/src/team/formation.rs',  # core/src/team/mod.rs:47
  'core/src/team/isolation.rs',  # core/src/team/mod.rs:48
  'core/src/team/mod.rs',  # core/src/lib.rs:117
  'core/src/team/real_executor.rs',  # core/src/team/mod.rs:49
  'core/src/team/routing.rs',  # core/src/team/mod.rs:50
  'core/src/team/stop.rs',  # core/src/team/mod.rs:51
  # core/src/tests/ — 1 个文件，47,600 B
  'core/src/tests/team_kernel_e2e.rs',  # core/src/lib.rs:142
  # core/src/tools/ — 5 个文件，373,930 B
  'core/src/tools/code2video.rs',  # core/src/tools/mod.rs:9
  'core/src/tools/detectorscope.rs',  # core/src/tools/mod.rs:13
  'core/src/tools/media_edit.rs',  # core/src/tools/mod.rs:22
  'core/src/tools/reliability.rs',  # core/src/tools/mod.rs:25
  'core/src/tools/timeout_policy.rs',  # core/src/tools/mod.rs:33
  # scripts/ — 17 个文件，251,008 B
  'scripts/assertion-weakening-allowlist.json',  # scripts/check-assertion-strength.mjs:44
  'scripts/assertion-weakening-baseline.json',  # scripts/check-assertion-strength.mjs:45
  'scripts/audit-wiring.py',  # scripts/verify.sh:422
  'scripts/check-assertion-strength.mjs',  # scripts/verify.sh:521
  'scripts/check-commit-consistency.py',  # 本次新增一致性守卫，随本清单同批
  'scripts/check-license-headers.py',  # scripts/verify.sh:543
  'scripts/check-page-budget.py',  # scripts/verify.sh:535
  'scripts/check-placeholder-data.py',  # scripts/verify.sh:539
  'scripts/check-setting-readpoints.py',  # scripts/verify.sh:472
  'scripts/check-silent-failures.mjs',  # .github/workflows/ci.yml:246
  'scripts/check-test-baselines.py',  # scripts/verify.sh:450
  'scripts/license-baseline.json',  # scripts/check-license-headers.py:42
  'scripts/page-budget.json',  # scripts/check-page-budget.py:41
  'scripts/setting-readpoints.json',  # scripts/check-setting-readpoints.py:47, scripts/verify.sh:467
  'scripts/silent-failures-baseline.json',  # scripts/check-silent-failures.mjs:30, scripts/verify.sh
  'scripts/stage-third-party-notices.py',  # scripts/package_app.cmd:117
  'scripts/wiring-baseline.json',  # scripts/audit-wiring.py:62
  # webui/src/capabilities/packs/ — 5 个文件，51,839 B
  'webui/src/capabilities/packs/PackPanel.vue',  # webui/src/App.vue:607
  'webui/src/capabilities/packs/intents.ts',  # webui/src/capabilities/packs/store.ts:4
  'webui/src/capabilities/packs/registry.ts',  # webui/src/capabilities/packs/PackPanel.vue:238, webui/src/capabilities/packs/intents.ts:1, webui/src/capabilities/packs/store.ts:3
  'webui/src/capabilities/packs/schema.ts',  # webui/src/capabilities/packs/intents.ts:2, webui/src/capabilities/packs/registry.ts:1, webui/src/capabilities/packs/store.ts:10
  'webui/src/capabilities/packs/store.ts',  # webui/src/capabilities/packs/PackPanel.vue:237, webui/src/capabilities/packs/PackPanel.vue:239, webui/src/components/CommandPalette.vue:108, webui/src/components/settings/SettingsHubPanel.vue:57
  # webui/src/components/ — 2 个文件，11,385 B
  'webui/src/components/GatewayFailureBanner.vue',  # webui/src/App.vue:603
  'webui/src/components/ModalShell.vue',  # webui/src/components/ConfirmModal.vue:35, webui/src/components/DiagnosticsBundleDialog.vue:94, webui/src/components/ProjectWorkspaceCreateDialog.vue:75, webui/src/components/ProjectWorkspaceEditDialog.vue:31, webui/src/components/ProjectWorkspacePickerDialog.vue:318, webui/src/views/AgentsView.vue:293
  # webui/src/components/chat/ — 1 个文件，4,729 B
  'webui/src/components/chat/WorkEvidenceStrip.vue',  # webui/src/views/ChatView.vue:1066
  # webui/src/components/pet/ — 6 个文件，34,359 B
  'webui/src/components/pet/PetCapabilityCard.vue',  # webui/src/components/pet/DesktopPet.vue:152, webui/src/views/PetOverlayView.vue:134
  'webui/src/components/pet/petCapabilities.ts',  # webui/src/components/pet/PetCapabilityCard.vue:116
  'webui/src/components/pet/petCardPlacement.ts',  # webui/src/components/pet/DesktopPet.vue:153, webui/src/components/pet/PetCapabilityCard.vue:114
  'webui/src/components/pet/petOcclusion.ts',  # webui/src/components/pet/DesktopPet.vue:146
  'webui/src/components/pet/petPreference.ts',  # webui/src/components/pet/DesktopPet.vue:144, webui/src/components/settings/SettingsExtensionsPanel.vue:125
  'webui/src/components/pet/petPulse.ts',  # webui/src/components/pet/DesktopPet.vue:154, webui/src/components/pet/PetCapabilityCard.vue:115, webui/src/views/PetOverlayView.vue:126
  # webui/src/components/pet/pet3d/ — 1 个文件，3,347 B
  'webui/src/components/pet/pet3d/canvasHealth.ts',  # webui/src/components/pet/pet3d/Pet3DScene.ts:35
  # webui/src/components/settings/ — 3 个文件，60,511 B
  'webui/src/components/settings/CustomProvidersSection.vue',  # webui/src/components/setup/SetupProviderPanel.vue:13
  'webui/src/components/settings/SettingsHubPanel.vue',  # webui/src/components/settings/SettingsDialog.vue:335
  'webui/src/components/settings/settingsDestinations.ts',  # webui/src/components/settings/SettingsDialog.vue:336, webui/src/components/settings/SettingsHubPanel.vue:53
  # webui/src/components/shell/ — 5 个文件，55,514 B
  'webui/src/components/shell/BottomSheetHost.vue',  # webui/src/views/ChatView.vue:1060
  'webui/src/components/shell/DockHost.vue',  # webui/src/views/ChatView.vue:1058
  'webui/src/components/shell/DockTaskFeed.vue',  # webui/src/views/ChatView.vue:1059
  'webui/src/components/shell/TopDropPanel.vue',  # webui/src/App.vue:648
  'webui/src/components/shell/TopbarStatusBand.vue',  # webui/src/App.vue:647
  # webui/src/composables/chat/ — 4 个文件，8,147 B
  'webui/src/composables/chat/chatColumnLayout.ts',  # webui/src/views/ChatView.vue:1203
  'webui/src/composables/chat/chatWorkbenchEntry.ts',  # webui/src/App.vue:561, webui/src/views/ChatView.vue:1312
  'webui/src/composables/chat/useChatCommandRegistry.ts',  # webui/src/components/CommandPalette.vue:114, webui/src/views/ChatView.vue:1134
  'webui/src/composables/chat/useWorkEvidence.ts',  # webui/src/components/chat/WorkEvidenceStrip.vue:43
  # webui/src/composables/shell/ — 3 个文件，34,797 B
  'webui/src/composables/shell/shellCopy.ts',  # webui/src/App.vue:646, webui/src/components/CommandPalette.vue:107, webui/src/components/shell/BottomSheetHost.vue:90, webui/src/components/shell/DockHost.vue:170, webui/src/components/shell/DockTaskFeed.vue:36, webui/src/components/shell/TopDropPanel.vue:131, webui/src/components/shell/TopbarStatusBand.vue:95
  'webui/src/composables/shell/shellLayout.ts',  # webui/src/App.vue:645, webui/src/components/shell/DockHost.vue:165, webui/src/components/shell/TopbarStatusBand.vue:94, webui/src/composables/chat/chatColumnLayout.ts:14, webui/src/stores/shellLayout.ts:26, webui/src/views/ChatView.vue:1061
  'webui/src/composables/shell/shellShortcuts.ts',  # webui/src/App.vue:644, webui/src/views/ChatView.vue:1062
  # webui/src/composables/ui/ — 1 个文件，3,620 B
  'webui/src/composables/ui/tipPlacement.ts',  # webui/src/directives/tip.ts:34
  # webui/src/directives/ — 1 个文件，13,954 B
  'webui/src/directives/tip.ts',  # webui/src/App.vue:586, webui/src/components/chat/ChatComposer.vue:566, webui/src/components/shell/DockHost.vue:164, webui/src/components/shell/TitleBarControls.vue:16, webui/src/components/shell/TopbarStatusBand.vue:93, webui/src/main.ts:13
  # webui/src/features/cost-visibility/ — 1 个文件，7,069 B
  'webui/src/features/cost-visibility/ByokStatusCard.vue',  # webui/src/components/settings/SettingsDialog.vue:313
  # webui/src/features/formation/ — 7 个文件，51,664 B
  'webui/src/features/formation/FormationView.vue',  # webui/src/router/sharedRoutes.ts:181
  'webui/src/features/formation/api.ts',  # webui/src/features/formation/useFormationLab.ts:5
  'webui/src/features/formation/copy.ts',  # webui/src/features/formation/FormationView.vue:219, webui/src/features/formation/components/FormationBudgetPanel.vue:167, webui/src/features/formation/components/FormationCompilerPanel.vue:182, webui/src/features/formation/components/FormationNodeCard.vue:97, webui/src/features/formation/components/FormationOrgGraph.vue:104, webui/src/features/formation/components/FormationSessionTimeline.vue:124, webui/src/features/formation/components/FormationTimeline.vue:42
  'webui/src/features/formation/format.ts',  # webui/src/features/formation/components/FormationBudgetPanel.vue:168, webui/src/features/formation/components/FormationNodeCard.vue:98, webui/src/features/formation/components/FormationOrgGraph.vue:105, webui/src/features/formation/components/FormationSessionTimeline.vue:125
  'webui/src/features/formation/presets.ts',  # webui/src/features/formation/FormationView.vue:220, webui/src/features/formation/useFormationLab.ts:12
  'webui/src/features/formation/types.ts',  # webui/src/components/pet/petPulse.ts:15, webui/src/features/formation/FormationView.vue:222, webui/src/features/formation/api.ts:4, webui/src/features/formation/components/FormationBudgetPanel.vue:169, webui/src/features/formation/components/FormationCompilerPanel.vue:183, webui/src/features/formation/components/FormationNodeCard.vue:99, webui/src/features/formation/components/FormationOrgGraph.vue:106, webui/src/features/formation/components/FormationSessionTimeline.vue:126, webui/src/features/formation/components/FormationTimeline.vue:43, webui/src/features/formation/copy.ts:3, webui/src/features/formation/presets.ts:3, webui/src/features/formation/useFormationLab.ts:13
  'webui/src/features/formation/useFormationLab.ts',  # webui/src/features/formation/FormationView.vue:221
  # webui/src/features/formation/components/ — 7 个文件，72,198 B
  'webui/src/features/formation/components/FormationBudgetPanel.vue',  # webui/src/features/formation/FormationView.vue:223
  'webui/src/features/formation/components/FormationCompilerPanel.vue',  # webui/src/features/formation/FormationView.vue:224
  'webui/src/features/formation/components/FormationNodeCard.vue',  # webui/src/features/formation/components/FormationOrgGraph.vue:107
  'webui/src/features/formation/components/FormationOrgGraph.vue',  # webui/src/features/formation/FormationView.vue:225
  'webui/src/features/formation/components/FormationSessionTimeline.vue',  # webui/src/features/formation/FormationView.vue:226
  'webui/src/features/formation/components/FormationSwitchRow.vue',  # webui/src/features/formation/components/FormationCompilerPanel.vue:184
  'webui/src/features/formation/components/FormationTimeline.vue',  # webui/src/features/formation/FormationView.vue:227
  # webui/src/features/media-edit/ — 3 个文件，38,690 B
  'webui/src/features/media-edit/MediaEditPanel.vue',  # webui/src/views/ChatView.vue:1071
  'webui/src/features/media-edit/model.ts',  # webui/src/features/media-edit/MediaEditPanel.vue:290, webui/src/features/media-edit/useMediaEditProject.ts:9
  'webui/src/features/media-edit/useMediaEditProject.ts',  # webui/src/features/media-edit/MediaEditPanel.vue:304
  # webui/src/features/turn-changeset/ — 7 个文件，70,448 B
  'webui/src/features/turn-changeset/SessionTimelinePanel.vue',  # webui/src/views/ChatView.vue:1070
  'webui/src/features/turn-changeset/TurnChangeSetList.vue',  # webui/src/features/turn-summary/TurnSummaryCard.vue:76
  'webui/src/features/turn-changeset/model.ts',  # webui/src/features/turn-changeset/TurnChangeSetList.vue:145, webui/src/features/turn-changeset/TurnChangeSetList.vue:146, webui/src/features/turn-changeset/useTurnChangeSet.ts:12
  'webui/src/features/turn-changeset/timelineModel.ts',  # webui/src/features/turn-changeset/SessionTimelinePanel.vue:240, webui/src/features/turn-changeset/useSessionTimeline.ts:9
  'webui/src/features/turn-changeset/turnRevertBus.ts',  # webui/src/features/turn-summary/TurnSummaryCard.vue:78, webui/src/views/ChatView.vue:1072
  'webui/src/features/turn-changeset/useSessionTimeline.ts',  # webui/src/features/turn-changeset/SessionTimelinePanel.vue:254
  'webui/src/features/turn-changeset/useTurnChangeSet.ts',  # webui/src/features/turn-changeset/TurnChangeSetList.vue:147, webui/src/features/turn-summary/TurnSummaryCard.vue:77
  # webui/src/features/turn-summary/ — 2 个文件，14,098 B
  'webui/src/features/turn-summary/TurnSummaryCard.vue',  # webui/src/components/chat/AssistantMessage.vue:428
  'webui/src/features/turn-summary/turnMetrics.ts',  # webui/src/components/chat/AssistantMessage.vue:429, webui/src/features/turn-summary/TurnSummaryCard.vue:81, webui/src/views/ChatView.vue:1197
  # webui/src/stores/ — 1 个文件，22,223 B
  'webui/src/stores/shellLayout.ts',  # webui/src/App.vue:643, webui/src/components/chat/RightSidebar.test.ts:16, webui/src/components/chat/RightSidebar.vue:462, webui/src/components/shell/BottomSheetHost.vue:91, webui/src/components/shell/DockHost.vue:169, webui/src/components/shell/DockTaskFeed.vue:37, webui/src/composables/chat/useChatSidebarPanels.ts:6, webui/src/views/ChatView.vue:1045
  # webui/src/styles/ — 3 个文件，33,214 B
  'webui/src/styles/chat-surface-v2.css',  # webui/src/main.ts:29
  'webui/src/styles/layers.css',  # webui/src/main.ts:19
  'webui/src/styles/shell-a11y.css',  # webui/src/main.ts:32
  # webui/src/utils/ — 2 个文件，8,240 B
  'webui/src/utils/gatewayFailure.ts',  # webui/src/components/GatewayFailureBanner.vue:8
  'webui/src/utils/updateStatePreservation.ts',  # webui/src/components/UpdateDialog.vue:6
  # webui/src/utils/chat/ — 4 个文件，19,728 B
  'webui/src/utils/chat/errorCardClearance.ts',  # webui/src/views/ChatView.vue:1331
  'webui/src/utils/chat/providerFailure.ts',  # webui/src/components/chat/SystemMessage.vue:130, webui/src/composables/chat/useChatRpcEventHandlers.ts:57, webui/src/composables/chat/useChatSend.ts:40, webui/src/types/chat.ts:517, webui/src/types/chat.ts:573
  'webui/src/utils/chat/taskAxis.ts',  # webui/src/components/chat/RightSidebar.vue:453, webui/src/composables/chat/useChatSidebarPanels.ts:7
  'webui/src/utils/chat/turnOrder.ts',  # webui/src/composables/chat/useChatHistory.ts:22, webui/src/composables/chat/useChatRpcEventHandlers.ts:59, webui/src/composables/chat/useChatSend.ts:42, webui/src/utils/chat/historyMerge.test.ts:10
  # webui/src/views/ — 3 个文件，46,508 B
  'webui/src/views/ConversationFloatView.vue',  # webui/src/router/desktopRoutes.ts:13
  'webui/src/views/MiniappView.vue',  # webui/src/router/sharedRoutes.ts:48
  'webui/src/views/ReviewReportView.vue',  # webui/src/router/sharedRoutes.ts:47
)
git add -- $paths
git status --short
python scripts/check-commit-consistency.py  # 必须在 staging 后实测到 exit 0
git commit -m "fix: make tracked sources and CI guards self-contained"
```

### B. 分模块提交

审查较小，但 core → webui → scripts/CI 的中间提交仍会被全局一致性检查判红；逐个 push 也会让 CI 在中间态失败。只可本地分 commit，全部完成并复跑后一次性 push；整目录范围大于最小集合。

```powershell
git add -- core/src
git commit -m "fix: complete core module sources"
git add -- webui/src
git commit -m "fix: complete webui source dependencies"
git add -- scripts .github/workflows/ci.yml README.md README.zh-Hans.md AGENTS.md docs/agents/02-build-and-test.md docs/audit/2026-11-03-untracked-manifest.md
git commit -m "fix: align guards and documented gate evidence"
python scripts/check-commit-consistency.py
```

**推荐 A**：当前 CI 已引用未跟踪脚本，core/webui 交叉面大，原子提交最容易证明 fresh checkout 自洽；B 仅适合必须拆审查且不在中间态 push。

## 4. 提交前复跑

```bash
python scripts/check-commit-consistency.py --self-test
python scripts/check-commit-consistency.py
python scripts/check-readme-claims.py --self-test
python scripts/check-readme-claims.py
python scripts/check-test-baselines.py --self-test
node scripts/check-silent-failures.mjs  # 当前 exit 1 / 15 条，不是缺模块
python scripts/audit-wiring.py          # 当前 exit 1 / 第 29 项为红
```
