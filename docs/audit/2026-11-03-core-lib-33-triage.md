**确定性失败 23 条 / 噪声 9 条 / 环境 1 条 / 超时 0 条。**

# 2026-11-03 core lib 33 条失败隔离分诊

## 范围与可复核方法

- 基线为单次全量 `5349 passed; 33 failed`，退出码 101。本轮没有重跑全量，没有改生产代码、测试、断言或期望值，也没有把隔离通过解释为已修复。
- 所有运行共用既有 [lib 单测二进制](file:///E:/mgt-compile-target/debug/deps/marguerite_core-0ae49d33f69d8d89.exe)，123600384 字节，mtime `2026-11-03 18:07:35 +08:00`，SHA256 `94E79641809FF120924A87D8E96A21A0CC2DA4504DA48ABDEE32F4EA4FBAD30E`；`--list` 退出码 0。
- 每条独立 `--exact --test-threads=1 --nocapture` 跑 3 次，单条超时预算 200 秒；出现通过的条目再跑所属模块单线程。99 次隔离运行均无超时，完整日志在 [isolated](file:///E:/temp/mgt-core-33-triage/isolated)，汇总证据在 [results.json](file:///E:/temp/mgt-core-33-triage/isolated/results.json)。
- 判定：`deterministic`=3/3 失败；`noise`=隔离至少一次通过；`env`=机器前置状态变化解释原失败；`timeout`=达到 200 秒。类别：A 生产代码错，B 测试期望过时，C 夹具/数据坏，D 环境前置或异步环境噪声。噪声条目仍需全量共享状态治理，不以重跑通过关单。
- 文件行号是被测二进制日志中的位置。当前工作树已有后续未提交改动时，本报告只定性旧二进制，不把新源码当作已验证结果。

## 确定性失败（23）

| # | 用例 | 类别 | 文件:行 | 一句原因 |
|---:|---|:---:|---|---|
| 1 | `agent::runtime::tests::capability_guard_state_is_declared_outside_the_round_loop` | B | [runtime.rs:2577](file:///d:/Downloads/Marguerite/core/src/agent/runtime.rs#L2577) | 测试仍以源码文本寻找 round 循环；stream_loop 结构变化后，旧静态结构断言稳定报“缺少 round 循环”。 |
| 2 | `agent::sparse_activation::tests::large_real_corpus_evaluation_is_reproducible` | C | [sparse-routing-corpus-2026-11-03.jsonl:1](file:///d:/Downloads/Marguerite/docs/audit/sparse-routing-corpus-2026-11-03.jsonl#L1) | 被测二进制 include_str! 嵌入的语料中有记录缺少 FixtureRecord 必需的 id 字段，评估尚未开始即反序列化失败。 |
| 3 | `agent::subagent::tests::ensure_concurrency_only_raises_the_gate` | B | [subagent.rs:1865](file:///d:/Downloads/Marguerite/core/src/agent/subagent.rs#L1865) | 并发门控当前稳定返回 5，而测试仍期待 8 人团队加 1 余量等于 9；契约变更后期望未同步。 |
| 4 | `chain::cli::tests::test_run_direct_chain_explain_succeeds` | C | [cli.rs:199](file:///d:/Downloads/Marguerite/core/src/chain/cli.rs#L199) | direct-chain explain 的测试夹具未产生第二步 s2 输出，三次均在同一输出内容断言失败。 |
| 6 | `chain::executor::tests::c1_search_and_commit_succeed` | C | [executor.rs:1237](file:///d:/Downloads/Marguerite/core/src/chain/executor.rs#L1237) | search-and-commit 夹具链稳定未 succeeded；隔离与模块单线程均复现，不是全量共享锁噪声。 |
| 7 | `chain::executor::tests::c9_safety_net_inactive_in_agent_mode` | C | [executor.rs:1724](file:///d:/Downloads/Marguerite/core/src/chain/executor.rs#L1724) | agent-mode 夹具未把文件改成 mutated-by-agent，实际稳定为 base；模块单线程亦复现。 |
| 10 | `context::compaction::tests::plan_stops_adding_stages_once_coverage_reached` | B | [compaction.rs:500](file:///d:/Downloads/Marguerite/core/src/context/compaction.rs#L500) | 实现达到覆盖后只保留 PruneToolResults/CollapseTurns，测试仍期待追加 Summarize，与用例本身的停止语义相矛盾。 |
| 11 | `context::compaction::tests::plan_targets_retain_budget_not_a_new_threshold` | B | [compaction.rs:490](file:///d:/Downloads/Marguerite/core/src/context/compaction.rs#L490) | retain_budget 当前稳定为 512，测试仍写旧值 200；预算契约变更后期望未同步。 |
| 13 | `doctor::tests::report_default_probe_off_keeps_eleven_items` | B | [tests.rs:387](file:///d:/Downloads/Marguerite/core/src/doctor/tests.rs#L387) | 生产报告已稳定为 12 项，测试仍固定期待 11 项；新增项为 bot_scope。 |
| 14 | `doctor::tests::report_has_all_eleven_items_and_fields` | B | [tests.rs:21](file:///d:/Downloads/Marguerite/core/src/doctor/tests.rs#L21) | 生产报告已稳定为 12 项，测试仍固定期待 11 项；新增项为 bot_scope。 |
| 15 | `gateway::chat::tests::compaction_does_not_change_stable_prefix_sha` | C | [chat.rs:4337](file:///d:/Downloads/Marguerite/core/src/gateway/chat.rs#L4337) | 夹具写入与提示词读取使用分裂的记忆后端：实际前缀混入 cross_project/compacted/行为记忆，却没有夹具要求的命中段。 |
| 20 | `gateway::chat::tests::tiered_memory_on_injects_recalled_block` | C | [chat.rs:4375](file:///d:/Downloads/Marguerite/core/src/gateway/chat.rs#L4375) | 与 compaction 用例同源：夹具写入和 tiered 注入读取的记忆后端分裂，实际出现无关持久记忆而非目标分层段。 |
| 22 | `gateway::system::tests::doctor_status_returns_full_eleven_item_report` | B | [system.rs:291](file:///d:/Downloads/Marguerite/core/src/gateway/system.rs#L291) | doctor.status 与 CLI 同源地返回 12 项，测试仍要求 11 项；新增项为 bot_scope。 |
| 23 | `guard::approval_policy::tests::unattended_cross_territory_path_is_not_safe` | B | [approval_policy.rs:1085](file:///d:/Downloads/Marguerite/core/src/guard/approval_policy.rs#L1085) | 审批矩阵已返回更具体的 args.cross-territory-write，测试仍期待旧 unattended.write-requires-approval 规则名。 |
| 24 | `harness::subagent::tests::test_worktree_only_for_write_hazard_members` | B | [subagent.rs:1126](file:///d:/Downloads/Marguerite/core/src/harness/subagent.rs#L1126) | Windows 下 worktree 与 repo 路径的 canonicalized/显示形态不一致，测试直接 starts_with 的路径前缀期望过时。 |
| 25 | `memory::recall_probe::ratchet_floors_hold` | A | [scoring.rs:105](file:///d:/Downloads/Marguerite/core/src/memory/scoring.rs#L105) | 被测二进制旧 tiered 融合/截断造成真实检索质量退化：精度 0.520 低于 0.60 棘轮及 loose 基线 0.5575，且夹具未变。 |
| 26 | `memory::tiered::tests::relative_cutoff_uses_the_candidate_score_quantile` | B | [tiered.rs:617](file:///d:/Downloads/Marguerite/core/src/memory/tiered.rs#L617) | 断言文本仍写 P25 并期待 6 个 id，被测分位契约稳定保留 7 个；分位规则变化后测试未同步。 |
| 27 | `schedule::runner::tests::delivery_key_is_persisted_and_suppresses_repeats` | C | [runner.rs:443](file:///d:/Downloads/Marguerite/core/src/schedule/runner.rs#L443) | isolated_db 在独立进程中重复使用固定临时目录且不清理，历史 delivery 记录破坏计数前提；重复运行计数继续增长。 |
| 29 | `tests::joint_call::joint_call_routes_spawns_and_executes_tool` | C | [joint_call.rs:213](file:///d:/Downloads/Marguerite/core/src/tests/joint_call.rs#L213) | 未知 probe 工具默认 Ask，而夹具没有审批宿主自动放行，工具执行计数稳定为 0 而非 1。 |
| 30 | `tests::team_kernel_e2e::real_team_run_requires_independent_review_for_done_verified` | C | [team_kernel_e2e.rs:761](file:///d:/Downloads/Marguerite/core/src/tests/team_kernel_e2e.rs#L761) | 团队夹具缺少审批宿主且没有可核验证据，预期输出数组为空，旧断言直接取 index 0 触发越界。 |
| 31 | `tests::team_kernel_e2e::repeated_scope_denials_trigger_automatic_fallback` | C | [team_kernel_e2e.rs:968](file:///d:/Downloads/Marguerite/core/src/tests/team_kernel_e2e.rs#L968) | 通用审批阻断先于预期 scope fallback，运行 denials=0/evidence=[]；夹具未建立重复越权拒绝所需路径。 |
| 32 | `tests::team_kernel_e2e::unattended_production_run_allows_readonly_and_interrupts_write` | B | [team_kernel_e2e.rs:857](file:///d:/Downloads/Marguerite/core/src/tests/team_kernel_e2e.rs#L857) | 测试仍在 report.outputs 找 APPROVAL_DENIED；实际目标文件未落盘，安全意图达成，但拒绝证据的观测位置已改变。 |
| 33 | `tools::media_edit::tests::local_srt_splits_and_shifts_cues` | B | [media_edit.rs:2811](file:///d:/Downloads/Marguerite/core/src/tools/media_edit.rs#L2811) | 输入 offset=2s、duration=3s 恰好覆盖 two 的 2–5s 区间，生成 3s 字幕符合输入；测试却期待 1s。 |

## 噪声与环境（10）

| # | 用例 | 判定/类别 | 隔离通过/失败 | 模块单线程复跑 | 为什么这样判 |
|---:|---|---|---:|---|---|
| 5 | `chain::executor::tests::approval_survives_console_rest_round_trip` | noise/C | 3/0 | FAILED. 22 passed; 2 failed; 0 ignored; 0 measured; 5391 filtered out; finished in 143.20s | 全量共享锁/夹具状态噪声：隔离 3/3 通过，模块单线程复跑中本用例也通过，仅 c1/c9 仍失败。 |
| 8 | `chain::executor::tests::m2_c1_high_risk_approval_emits_intent_and_registers` | noise/C | 3/0 | FAILED. 22 passed; 2 failed; 0 ignored; 0 measured; 5391 filtered out; finished in 142.52s | 全量共享锁/夹具状态噪声：隔离 3/3 通过，模块单线程复跑中本用例通过，失败仅为 c1/c9。 |
| 9 | `chain::executor::tests::m2_c1_high_risk_denied_stops_chain` | noise/C | 3/0 | FAILED. 22 passed; 2 failed; 0 ignored; 0 measured; 5391 filtered out; finished in 125.91s | 全量共享锁/夹具状态噪声：隔离 3/3 通过，模块单线程复跑中本用例通过，失败仅为 c1/c9。 |
| 12 | `doctor::tests::disk_free_over_threshold_ok` | env/D | 3/0 | FAILED. 20 passed; 2 failed; 0 ignored; 0 measured; 5393 filtered out; finished in 32.41s | 机器磁盘前置状态：原全量时 C 盘约 1.4 GiB 低于 2 GiB 阈值；复测可用 31,971,311,616 字节，隔离 3/3 通过。 |
| 16 | `gateway::chat::tests::test_chat_retry_concurrent_duplicate_executes_once` | noise/D | 2/1 | FAILED. 44 passed; 2 failed; 1 ignored; 0 measured; 5368 filtered out; finished in 163.74s | 本地 mock 重试的异步时序噪声：2/3 通过、1/3 在“首轮应失败”前提失败；不是外部 provider 不可用。 |
| 17 | `gateway::chat::tests::test_chat_retry_reruns_provider_and_keeps_one_user_row` | noise/D | 3/0 | FAILED. 44 passed; 2 failed; 1 ignored; 0 measured; 5368 filtered out; finished in 146.92s | 本地 mock 重试在全量负载下的时序噪声：隔离 3/3 通过，模块复跑仍有其他 chat 用例失败。 |
| 18 | `gateway::chat::tests::test_send_emits_run_heartbeat_during_long_provider_wait` | noise/D | 3/0 | FAILED. 43 passed; 3 failed; 1 ignored; 0 measured; 5368 filtered out; finished in 191.44s | heartbeat 帧数依赖异步调度：隔离 3/3 通过，但模块单线程复跑仍可失败，故只判噪声、不关单。 |
| 19 | `gateway::chat::tests::test_send_runs_turn_and_publishes_enriched_done` | noise/D | 3/0 | FAILED. 43 passed; 3 failed; 1 ignored; 0 measured; 5368 filtered out; finished in 196.52s | Thinking/富 Done 事件依赖本地引擎异步调度：隔离 3/3 通过，模块复跑仍有 chat 失败，不判外部 provider 退化。 |
| 21 | `gateway::server::tests::e2e_fusion_methods_over_ws` | noise/D | 3/0 | ok. 35 passed; 0 failed; 0 ignored; 0 measured; 5380 filtered out; finished in 12.53s | WebSocket 全量并发噪声：隔离 3/3 通过，gateway::server 模块单线程 35/35 通过。 |
| 28 | `schedule::runner::tests::due_delivery_persists_system_message_with_delivery_key` | noise/C | 1/2 | FAILED. 2 passed; 2 failed; 0 ignored; 0 measured; 5411 filtered out; finished in 18.78s | 固定临时库与模块内其他用例互相污染：隔离 1/3 通过、2/3 失败，模块单线程 2 通过 2 失败，判共享夹具噪声。 |

## 四项专项核查

### 1. doctor：生产侧现在是 12 项

三条 `11 vs 12`（#13、#14、#22）都是 **B**。生产聚合器当前依次收集 12 项，第 12 项是 `bot_scope`，加入点在 [mod.rs:336-337](file:///d:/Downloads/Marguerite/core/src/doctor/mod.rs#L336-L337)，诊断器本体从 [mod.rs:347](file:///d:/Downloads/Marguerite/core/src/doctor/mod.rs#L347) 开始，用于检查 bot 归属迁移的 `agent_id` 列。`git log -S check_bot_scope` 无输出；它属于当前未提交 bot 归属迁移改动，不能伪造一个提交作者。三条失败均稳定为实际 12、期望 11，因此不是生产少报，而是测试数量与字段清单未跟随新增项。

#12 是 **D/env**，不是 `11 vs 12`：原全量时 C 盘约 1.4 GiB，低于 2 GiB 阈值；复测记录可用空间为 31,971,311,616 字节，隔离 3/3 通过。模块复跑的 20 通过 2 失败也只剩两条 11/12 断言。

### 2. gateway::chat：两条确定性夹具分裂，四条异步噪声

这些用例走本地 mock provider/本地引擎，不以真实外部 provider 或联网为前提，因此不能把失败归因于 offline。

| # | 核查点 | 结论 |
|---:|---|---|
| 15 | compaction 前缀无目标记忆命中段 | **确定性 C**，3/3 失败；实际前缀含 cross_project/compacted/行为记忆，证明读到的是另一持久后端，不是空 provider。 |
| 16 | 并发 retry 的 attempt=1 Error/首轮前提 | **噪声 D**，2/3 通过、1/3 在“首轮应失败”失败；模块 44 通过 2 失败，保留异步时序问题。 |
| 17 | retry 重跑且只留一行 user | **噪声 D**，3/3 通过；模块 44 通过 2 失败，不用隔离通过关单。 |
| 18 | 长等待 heartbeat 0 帧 | **噪声 D**，3/3 通过；模块复跑 43 通过 3 失败，说明调度/共享状态下仍可失败。 |
| 19 | 缺 Thinking 事件/富 Done | **噪声 D**，3/3 通过；模块复跑 43 通过 3 失败，非真实 provider 缺失。 |
| 20 | tiered 未注入目标段 | **确定性 C**，3/3 失败；与 #15 同为夹具写入后端和读取后端分裂。 |

### 3. memory::recall_probe：检索质量退化，不是评估集变化

评估语料为 15 族、75 文档、45 查询；夹具自 2026-10-29 未变。被测二进制的旧算法为：正词面候选 `rank=max(coverage, cosine)`、P25 截断、`top_k=5`；loose 基线为共享实词数降序、`top_k=5`、无 P25 截断。完整外部分析在 [recall-analysis.json](file:///E:/temp/mgt-core-33-triage/recall-analysis.json)。

| 算法 | 命中查询 | 饿死查询 | 注入精度 | 填满率 |
|---|---:|---:|---:|---:|
| tiered | 35/45 | 5 | 0.520 | 0.360 |
| loose 关键词基线 | 35/45 | 5 | 0.5575 | 0.400 |

前 5 条 miss 明细（期望族 → 实际返回）：

| 期望族 | query | 实际 |
|---|---|---|
| `en-npm-lockfile` | a brand new checkout cannot build but my machine is fine | en-tauri-dist#21, en-tauri-dist#20, en-tauri-dist#23 |
| `en-tauri-dist` | packaging bails out before the compiler even starts | ∅（starved） |
| `hard-wipe` | the demo environment quietly loses its records while we sleep | en-config-dir#8 |
| `hard-wipe` | is there a way to keep the preview copy intact past dawn | ∅（starved） |
| `hard-context` | why do my later turns ignore what I said at the outset | ∅（starved） |

全部 10 条 miss 均保存在 JSON 产物的 `special_checks.recall_probe.misses`。#25 判 **A**：相同语料上 tiered 精度既低于 0.60 棘轮，也低于朴素关键词基线，且出现跨族误召回。当前 [scoring.rs:102-112](file:///d:/Downloads/Marguerite/core/src/memory/scoring.rs#L102-L112) 已能看到后续算法改动说明，但本次没有重编译验证它，不据此宣称已修复。

### 4. media_edit：实际 SRT 是 3 秒

测试输入在 [media_edit.rs:2805-2811](file:///d:/Downloads/Marguerite/core/src/tools/media_edit.rs#L2805-L2811)：`two=2–5s`，调用 `local_srt(cues, offset=2s, duration=3s)`。段内范围自然覆盖完整 3 秒。实际输出只有一条 cue，连同末尾空行共 4 行，不足 5 行；全部原文为：

```text
1
00:00:00,000 --> 00:00:03,000
two

```

因此 #33 判 **B**：实际 SRT 与输入区间一致，测试寻找 `00:00:01,000` 的期望不成立；本轮未改它。

## 下一步建议分组（按文件所有权）

以下只是修复所有权与冲突建议，不是完成声明。噪声条目先做共享状态/时序治理，不能用单次通过关单。

| 建议归属 | 条目 | 建议动作 | 冲突风险 |
|---|---|---|---|
| **审批矩阵线**（[approval_policy.rs](file:///d:/Downloads/Marguerite/core/src/guard/approval_policy.rs) 及团队/joint 测试） | #23、#29、#30、#31、#32；#5/#8/#9 仅保留全量共享锁复核 | 由正在写审批矩阵的一线统一处理规则名、审批宿主和拒绝证据观测契约，避免测试各自假设 Ask/Allow。 | **高**：直接覆盖在跑的 guard/approval_policy 所有权；team_kernel_e2e 当前已有未提交断言改动，必须基于最新 diff 协调。 |
| **记忆回归线**（[memory](file:///d:/Downloads/Marguerite/core/src/memory) + [chat.rs](file:///d:/Downloads/Marguerite/core/src/gateway/chat.rs)） | #15、#20、#25、#26 | 统一记忆后端夹具、分位契约与检索棘轮；先用新鲜二进制重测，再决定改生产还是改过期期望。 | **高**：#25/#26 与在跑 memory/* 写者同文件；#15/#20 还跨 gateway/chat，需串行。 |
| gateway::chat 异步噪声 | #16、#17、#18、#19 | 单独保留为共享事件总线/异步调度调查，不拨给离线 provider，也不因隔离通过关闭。 | **中高**：与记忆线共用 chat.rs；不要在两条线上并行改同文件。 |
| doctor / gateway::system | #12、#13、#14、#22 | #12 只处理机器磁盘前置；三条 11/12 由测试清单同步 bot_scope，并由 CLI/RPC 同源契约一次核验。 | **中**：测试可独立修，但 doctor/mod.rs 有未提交 bot migration，避免覆盖该写者。 |
| compaction | #10、#11 | 由 context/compaction 所有者确认 retain_budget=512 与达到覆盖即停止的新契约，再同步期望。 | **低中**：单文件局部，未发现在跑写者证据；仍先检查工作树 diff。 |
| media_edit | #33 | 独立修正字幕区间期望并保留 3 秒 SRT 作为回归证据。 | **低**：tools/media_edit.rs 局部，和其他组无共享文件。 |
| chain / executor / cli | #4、#6、#7；#5/#8/#9 只做全量噪声复核 | c1/c9 修夹具链，cli 修第二步输出夹具；三条 approval 噪声不在隔离层改生产。 | **中**：c1/c9 与 approval 用例同 executor.rs；涉及 M2 审批时与审批矩阵线串行。 |
| schedule::runner | #27、#28 | 将临时库目录改为真正跨进程唯一并清理历史状态，再重跑模块，区分持久化缺陷与脏库。 | **低中**：同文件两条一起改，避免与其他核心写者并行。 |
| agent / subagent / harness | #1、#3、#24 | 分别核对 round 结构断言、并发帽契约、Windows 路径规范化；不要混成一个修复。 | **中**：三个不同文件，但 capability guard 语义可能与审批线交叉；先确认所有权。 |
| sparse_activation 语料 | #2 | 先用新鲜二进制确认 include_str! 的新语料；当前工作树扫描为非 metadata 记录 missing_id=0，本轮不能宣称旧二进制问题已消失。 | **低**：语料与测试局部；必须避免用旧二进制验证新夹具。 |
| gateway::server | #21 | 不安排生产修复；保留全量并发复核，模块 35/35 仅证明本次模块复跑通过。 | **低**：独立文件；若查全量共享状态需与网关组协调。 |

## 证据边界

本轮产物是**隔离分诊**，不是全量门禁，不表示 33 条已修复，也不表示当前工作树全绿。所有分类都可由 JSON 中每条 3 次运行的退出码、结果行、日志路径及模块复跑记录复核。
