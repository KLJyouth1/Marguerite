# 2026-11-06 Backlog 分诊：证据、状态与波次计划

> 只读分诊。除本报告外未改源码、基线、版本号或其他文件；未 commit。工作树是移动靶，行号以本次读取为准。
>
> 快照：HEAD `2bcb415`，2026-11-06 22:23:12 +08:00，`git status --porcelain=v1 -uall` 为 **1706** 条。core 全量测试复用了**已有** `D:\cargo-target\research-honest`，未新建 `CARGO_TARGET_DIR`。
>
> **本轮最终排除口径**：按用户指示，只有**简历相关（含简历录制/校招）**与 **UU 远程相关实现**列入 §6「按用户指示暂停」；不核查实现细节、不作五态判定、不计在诊分布、不安排波次。远程助理 N1/N2/N3 与远控威胁模型/协议均为本项目自有工作，恢复正常分诊。本次仅修订本报告，未重跑全量测试。

## 0. 一句话结论

**按最终排除口径，真正没开工的高优先级项为 29 条（原 P0/P1、合并同项后）：最终全绿收口 1 组、知识库 4、上下文/钩子 5、产线与交付 4，以及记忆管理、代码智能、融合、技能、测试、远程 N2、D 轴、workbench、B 轴、环境登记、E2E、CI 形状、更新清单、可靠性、行为 A/B 各 1。**

在诊状态总数：**已完成 68 / 进行中 3 / 未开始 42 / 与现状矛盾 24 / 未确认 2，共 139 条**。其中原编号 **138 条全部在诊**，另将用户明确要求恢复、但原表漏列的“远控威胁模型与协议”补为 **#139**；暂停区只有两个不编号的范围项，不扣减在诊条数。

判定口径：有当前实现与证据才记“已完成”；四路正在修改的热文件记“进行中”；实现不存在记“未开始”；计数、功能或章节已过期记“与现状矛盾”；缺真实运行证据或无法唯一对应需求记“未确认”。审计/监工条目按其所要求的修复或接线判定，**复现旧红不等于修复完成**。

## 1. 分批回执

| 批次 | 条数 | 已完成 | 进行中 | 未开始 | 与现状矛盾 | 未确认 |
|---|---:|---:|---:|---:|---:|---:|
| P0（#1–8、#36–37、#61、#83、#110、#123、#134） | 15 | 9 | 0 | 1 | 4 | 1 |
| 接线与门禁（#63–65、#77–88、#93–138 中未归入其他批者） | 48 | 17 | 1 | 15 | 14 | 1 |
| 文档与宣称（#29、#64、#68、#75–82、#100、#121、#130） | 13 | 8 | 0 | 0 | 5 | 0 |
| 其余功能（含恢复的 #90–#92 与补充 #139） | 63 | 34 | 2 | 26 | 1 | 0 |
| **在诊总计** | **139** | **68** | **3** | **42** | **24** | **2** |

另：暂停区仅**简历相关**与 **UU 远程相关实现**两个范围项，不编号、不进入上表。

## 2. 已有现场实测（保留原证据；本轮按指示未重跑，不采信清单旧数字）

### 2.1 core 全量 lib

命令：`CARGO_TARGET_DIR=D:\cargo-target\research-honest cargo test -p marguerite-core --lib`（目录已存在）。编译 4m14s，测试 311.71s，**exit 101**。

```text
running 5637 tests
...
failures:
    doctor::tests::doctor_status_rpc_probe_param_flows_to_model_api_item
    gateway::capability_scan::tests::mixed_case_rules_still_match_lowercased_source
    gateway::models::tests::profiles_set_active_mirrors_config_and_publishes_wire_api
    gateway::sidecar_proxy::tests::router_allows_capability_preview_without_gateway_token
    plan::runner::tests::missing_revision_settles_started_run_as_failed
    plan::tests::parallel_explicit_unknown_step_is_not_a_silent_success
    sandbox::policy_store::tests::policy_get_reports_default_materialization_failure
    tools::computer_use::pilot::tests::scale_contract_promises_direct_pixels_only_when_equal

test result: FAILED. 5595 passed; 8 failed; 34 ignored; 0 measured; 0 filtered out; finished in 311.71s
error: test failed, to rerun pass `-p marguerite-core --lib`
```

### 2.2 webui 全量 Vitest

命令：在 `webui/` 执行 `npm run test:unit`，147.89s，**exit 1**。

```text
FAIL src/dist-artifact.contract.test.ts > rejects inlined source even without a map file
FAIL src/router/primaryRail.test.ts > keeps the route-record count at the frozen baseline
FAIL src/workbench/runtime.test.ts > disposes a runtime whose async creation finishes after the item closes
FAIL src/components/chat/ChatComposer.workspace.test.ts > hides the project chooser when the principal cannot create projects
FAIL src/components/chat/TurnChangeSummary.test.ts > 上报本回合统计，并允许外部直接打开两段式撤销确认
FAIL src/components/chat/TurnChangeSummary.test.ts > 撤销需要两步确认，成功后移除汇总并提示
FAIL src/components/chat/TurnChangeSummary.test.ts > 撤销部分失败时保留汇总，并如实说明原因
FAIL src/components/settings/SettingsDialog.dataMaintenance.test.ts > moves focus to the maintenance heading after explicit Advanced activation
FAIL src/components/setup/SetupProviderCredentialCard.test.ts > keeps credential controls in tablet layout until phone widths

 Test Files  7 failed | 596 passed | 2 skipped (605)
      Tests  9 failed | 5699 passed | 2 skipped (5710)
   Duration  147.89s
```

### 2.3 用本次两份日志跑基线对账

命令：`python scripts/check-test-baselines.py --core-log <本次 core log> --webui-log <本次 webui log>`，**exit 2**。

```text
[SKIP] AGENTS.md: no gate baseline matched /\| `--all`（默认） .*?= \*\*(\d+) 项检查\*\*/
[DRIFT] README.md:407: core documents (4720, 0, 25), measured (5595, 8, 34)
[DRIFT] README.md:409: webui documents (5505, 55, 575), measured (5699, 9, 605)
[DRIFT] README.md:386: gate documents (38,), measured (43,)
[DRIFT] README.zh-Hans.md:361: core documents (4720, 0, 25), measured (5595, 8, 34)
[DRIFT] README.zh-Hans.md:363: webui documents (5505, 55, 575), measured (5699, 9, 605)
[DRIFT] README.zh-Hans.md:346: gate documents (38,), measured (43,)
[DRIFT] docs/agents/02-build-and-test.md:49: core documents (4720, 0, 25), measured (5595, 8, 34)
[DRIFT] docs/agents/02-build-and-test.md:21: webui documents (5505, 55, 575), measured (5699, 9, 605)
[DRIFT] docs/agents/02-build-and-test.md:49: webui documents (5505, 55, 575), measured (5699, 9, 605)
```

因此 #8 的 `4898/495→4902/496`、#29 的 `4441/25 + 4949/503` 都不能沿用；当前文档中的 `4720/0/25` 与 `5505/55/575` 同样已过期。

### 2.4 其他新鲜门禁输出

**接线审计**（`python scripts/audit-wiring.py`，exit 1）：

```text
WIRING_SELFTEST: PASS
WIRING AUDIT declared=511 rust_impl=690 py_impl=257 modules=78 webui_ship_files=840 webui_test_files=605
[PASS] A_ghost_declared: 0
[PASS] anchors: 17
[FAIL] B_implemented_no_shipped_consumer: 0 -> 9 新增 9 项
  budget.energy.report, capability.router.report, capability.router.usage,
  code.reuse.decisions, context.handoff, guard.approval.policy,
  sandbox.provider.capabilities, sandbox.snapshot.create, sandbox.snapshot.restore
[PASS] C_implemented_test_only_consumer: 0
[FAIL] D_orphan_rust_modules: 3 -> 4 新增 1 项: harness_evo
[PASS] F2_tui_sidebar_rendered_unreachable: 3 -> 0
[PASS] F4_tui_slash_stub_advertised: 7 -> 0
[PASS] F5_tui_overlay_never_opened: 1 -> 0
[PASS] G1_event_never_published: 0
[PASS] G2_event_published_unconsumed: 0
AUDIT_NAME=wiring FAIL
```

**提交一致性**（exit 1）：

```text
[referenced_untracked] core/src/harness/mod.rs:18 rust-mod 'decision_guard' -> core/src/harness/decision_guard.rs
SUMMARY references=4767 referenced_untracked=1 tracked_reference_missing=0 unique_untracked_targets=1
```

**硬编码门禁**（exit 1，不是旧标题的 exit 2）：

```text
[FAIL] 基线失效: core/src/agent/trellis.rs / 1
[FAIL] 基线失效: core/src/gateway/collab.rs / 22
[FAIL] 基线失效: core/src/gateway/ops_dispatch.rs / 1
BASELINE_CAP entries=966 cap=966
SUMMARY hits=1324 baseline=1321 new=3
```

**当前通过的检查**：

```text
python scripts/check-doc-cli-drift.py
OK: 21 routes consistent across argv.rs, program.rs and the authoritative tables.
16 top-level + 25 nested documented CLI tokens all resolve to real CLI code (24 docs scanned).

python scripts/check-capability-claims.py
[PASS] mechanism-claim self-test (6 fixtures)
registry: 95 capabilities across 667 sources; 10091 in-tree symbols; 126 named by prose
[PASS] every in-tree symbol named by the registry has a production reference
[PASS] every mechanism claim in the registry names a symbol that can be counted
[PASS] DSH ledger: 34 dsh rows, and the table, 合计 and every `···` section agree

python scripts/check-readme-claims.py
[PASS] both READMEs agree on every hard fact; N/N gate claims have dated exit-0 records;
       verify.sh --all dispatches 43 checks; capability self-audit matches the registry (95 total / 92 implemented)

python scripts/check-gate-coverage.py
SUMMARY checkers=38 referenced=26 unreferenced=12   # exit 0；12 个是已登记孤儿，不是 6 个

python scripts/check-doc-size.py
[PASS] volume-size ALL 12 agent handbook files within 32 KiB
RESULT DOC_SIZE_GATE_OK

python scripts/check-license-channel.py --self-test
[PASS] license public/internal channel and private consumer fingerprints
[PASS] negative rejected: internal fingerprint spoof: internal buildChannel fingerprint is missing
[PASS] negative rejected: raw-segment verifier removal: Ed25519 verification must consume signing_input
[PASS] negative rejected: internal command bypass: internal license commands must return NOT_APPLICABLE
```

**官网硬事实**：`check-website-claims.py` exit 1，仍有 **22 处漂移**，但它现在读取的是 `index.html`、`field-notes.html`、`docs.html`、`index.en.html`，不再只读首页（`scripts/check-website-claims.py:273-305`）。

**E2E 覆盖**：`WEBUI_E2E_GREEN` 17 个 spec，`webui/e2e` 总 61 个，实际未进 GREEN **44** 个；`shell-viewport.spec.ts` 与 `capability-packs.spec.ts` 均不在 GREEN。`WEBUI_E2E_BACKLOG=18` 仍是手打常量（`scripts/verify.sh:714-746`）。

**设置与环境变量**：`check-setting-readpoints.py` 为 `switches=18 registered=36`；core 源码中唯一 `MARGUERITE_*` 名为 **134** 个。

**依赖审计**：lock 已为 `vue-i18n/@intlify 11.4.16`，但 `npm audit --audit-level=moderate` 端点返回错误、exit 1，故 #7 不能判“审计通过”。

**package_app.cmd**：`check-batch-parse.py` 为 `parse clean (utf-8, 218 lines)`，但独立字节核验为 `U_FFFD_COUNT=1800`、`CJK_COUNT=7`、`CRLF_COUNT=217`、`BARE_LF_COUNT=0`。解析绿不等于中文内容完好。

## 3. 总表（139 条在诊：原编号 1–138 + 补充 #139）

| 序号 | 原条目 | 状态 | 证据 | 涉及文件 | 建议优先级 |
|---:|---|---|---|---|---|
| 1 | P0-D1/D2 tiered 混合检索与相对截断 | 已完成 | `tiered.rs:425-452,564-572` 合并三层候选、词面优先并相对截断；PRD 注明 RRF 原方案被实测推翻，最终形态不是 RRF。 | `core/src/memory/{tiered,scoring}.rs`、`docs/prd/2026-10-29-memory-substrate-retrieval-fix.md:108-127` | P0 |
| 2 | P0-D3 CJK 双字分词（两处口径同步） | 已完成 | `lexical.rs:59-92` 单字+相邻双字；`long_term.rs:93-104` 嵌入同用 `lexical::tokens/latin_bigrams`。 | `core/src/memory/{lexical,long_term,short_term}.rs` | P0 |
| 3 | P0-D5 感知检索改词面重叠 | 已完成 | `gateway.rs:103-143` 以实词重合替代整段子串；反向自证在 `recall_probe.rs:1001-1021`。 | `core/src/memory/{gateway,recall_probe}.rs` | P0 |
| 4 | P0 记忆检索质量常驻回归网（含自证断言） | 已完成 | `memory/mod.rs:37-39` 仅测试编译，`verify.sh:162-174` 每次跑 core lib；自证断言 `recall_probe.rs:745-768,1001-1021`。与 #132 同项。 | `core/src/memory/{mod,recall_probe}.rs`、`scripts/verify.sh` | P0 |
| 5 | P0 收口：verify.sh --clean --all 全绿证据 | 未开始 | 本次 core **5595/8/34 exit 101**、webui **5699/9/2 exit 1**；无 `--clean --all` 全绿日志。与 #26/#87 合并为最终闸门。 | `scripts/verify.sh`、core/webui 全栈 | P0 |
| 6 | 修 clippy L3：sensory_overlap 变成死代码 | 已完成 | `gateway.rs:110` 被生产 `sensory_search:134` 调用，且被 `recall_probe.rs:30,161` 使用，不是死代码。 | `core/src/memory/{gateway,recall_probe}.rs` | P1 |
| 7 | 修 webui 依赖审计：vue-i18n/@intlify XSS | 未确认 | lock 已升级 `11.4.16`（`package-lock.json:2204-2212`），但 npm audit 端点错误、exit 1，缺当前漏洞结论。 | `webui/package.json`、`webui/package-lock.json` | P1 |
| 8 | 基线漂移：webui 4898/495 → 4902/496 待同步到 README×2 与 AGENTS.md | 与现状矛盾 | 原两组数字及当前文档的 `5505/55/575` 均过期；本次为 **5699 passed / 9 failed / 2 skipped，605 files**。与 #29/#64/#121 合并。 | `README*.md`、`AGENTS.md`、`docs/agents/02-build-and-test.md` | P1 |
| 9 | P1-D4：短期记忆 FTS5 中文零命中 + MATCH 语法暴露 | 已完成 | `short_term.rs:62-124` 同分词器归一化、逐词元加引号；`search` 在 `:454-472` 先编译表达式再 MATCH。 | `core/src/memory/{short_term,lexical}.rs` | P1 |
| 10 | P1-D6 后半：写入去重 / 同族聚类 / 冲突检测 | 已完成 | `tiered.rs:251-353` 实现精确去重、近重复聚簇与 key/value 冲突取代及原因。 | `core/src/memory/tiered.rs` | P1 |
| 11 | P1-D7：记忆落盘 + 真并发写用例 | 已完成 | `tiered_store.rs:38-52` WAL/唯一活跃 dedup；`:407-480` 两连接真实 BUSY 后同 key 只插一次。 | `core/src/memory/tiered_store.rs` | P1 |
| 12 | M1-T1 Rust usage.status 下发 contextStatus（让已上线芯片在纯 Rust 部署亮起） | 已完成 | `usage/mod.rs:273-350,1337-1378` sessions 为行数组，行内含 contextStatus。 | `core/src/{usage/mod.rs,context/{pressure,session}.rs}` | P1 |
| 13 | M1-T2 压力四档阶梯 + ContextConfig（默认关，零迁移） | 已完成 | `context/pressure.rs` 四档与 sanitize；`ContextConfig` 缺省阶梯且 `entry_truncation=false`。 | `core/src/context/pressure.rs`、`core/src/persistence/config.rs` | P1 |
| 14 | M1-T3 第 0 层入口截流：工具输出 spool 留底 + tool_output.retrieve | 已完成 | `context/spool.rs` 有界留底与取回；`tools/builtin/fs.rs:557` 注册真取回工具。 | `core/src/context/spool.rs`、`core/src/{agent,tools}/**` | P1 |
| 15 | M1-T4 第 1 层结构化 CompactState（交接状态，不是明文摘要） | 已完成 | `compact_state.rs:60-151` 结构字段与 source_gaps；`session.rs:895-902` 压缩时采集。 | `core/src/context/{compact_state,session}.rs` | P1 |
| 16 | M1-T5 WebUI TokenMeter：让芯片升级为可读用量条 | 已完成 | `ChatContextMeter.vue:1-48,79-131` 已用/窗口/工具/档位，未知窗口不渲染。 | `webui/src/components/chat/{ChatContextMeter,ChatComposer}.vue` | P1 |
| 17 | 起草下一正式版发布计划（含 0.2.19 收尾 + SSD 写入放大工作流） | 已完成 | `docs/plans/2026-10-30-0.2.19-formal-release-plan.md:1-40` 已有发布计划与 W 组。 | 同上 | P1 |
| 18 | SSD 写入放大：核实 context/session.rs persist 与 append_tool_activity 的每轮放大倍数 | 已完成 | 同文档 `:57-71` 已给逐帧全量重写、3+2K 次、无 WAL 与无界增长的代码级病灶。 | `core/src/{context,persistence,plan,router,workbench}/**` | P1 |
| 19 | W1: record_partial 落盘去抖（内存即时、磁盘限流） | 已完成 | `session.rs:221-245,572-624` 1s 窗口 + 边界必写。 | `core/src/context/session.rs` | P1 |
| 20 | W2: 台账全量重写降载（compact 序列化 + 0-token 开销跳过） | 已完成 | `session.rs:538-559` compact JSON；`:649-654` 0 token 直接返回不重写。 | `core/src/context/session.rs` | P1 |
| 21 | W3: 三库 WAL + 写侧 PRAGMA（含回读校验） | 已完成 | `persistence/mod.rs:26-90` 统一 WAL/NORMAL/busy_timeout + 回读；`usage/mod.rs:140-148` 同口径；audit 保 FULL。 | `core/src/{persistence,usage,audit_store}/**` | P1 |
| 22 | W4: 有界化三件套（context 目录 / plans.json / 决策日志） | 已完成 | `session.rs:247-343` 256MB；`plan/mod.rs:822-891` 按会话裁终态；`decision_log.rs:134-156` 轮转。 | `core/src/{context,plan,router,observability}/**` | P1 |
| 23 | W5: spool 重复写收口（exists 短路但保留淘汰） | 已完成 | `spool.rs:92-132` 已存在仍 `evict_in` 后短路，只有真写才 tally。 | `core/src/context/spool.rs` | P1 |
| 24 | W8: workbench 事件写盘去 open/close | 已完成 | `events.py:80-115` 共享 append handle、逐行 flush、append-only。 | `workbench/backend/marguerite_workbench/events.py` | P2 |
| 25 | W7: 写入量自观测（system.health 的 io 段 + 面板） | 已完成 | `io_report.rs:192-250` io 段；`gateway/system.rs:41-44` 挂载；`ioHealth.ts` 与 EngineHealth 面板。 | `core/src/{observability,gateway}`、`webui/src/{views,utils/engine}` | P1 |
| 26 | 收口：W/R 全部改完后统一门禁（--clean --all + 归档） | 未开始 | 同 #5；本次 core/webui 均红，无全绿终点。 | 全栈 | P0 |
| 27 | 修 scripts/package_app.cmd：中文全损 + cmd.exe 解析红（既有缺陷） | 进行中 | **打包链与脚本**：文件有当前 diff；parse clean 但实测 **1800 个 U+FFFD**，不能判中文修复完成。 | `scripts/package_app.cmd`、`scripts/check-batch-parse.py` | P0 |
| 28 | W 组验收：流式 partial_text 改动前后写入字节数（已给数字 952,987→27,125 B） | 已完成 | 发布计划 `:75-81` 记录 202→3 次与字节数；常驻对照测试 `session.rs:2484` 同口径。 | `core/src/context/session.rs`、发布计划 | P1 |
| 29 | 基线漂移（新）：core 4441/25 + webui 4949/503 待同步到 §2 与 README×2 | 与现状矛盾 | 本次 core **5595/8/34**、webui **5699/9/2/605**；对账器 exit 2。与 #8/#64/#121 合并。 | `README*.md`、`docs/agents/02-build-and-test.md` | P1 |
| 30 | L1 对话产线：core/src/line/ 规格层（可编译形状规格） | 已完成 | `line/mod.rs:1-40` 纯规格、上限与形状定义。 | `core/src/line/mod.rs` | P1 |
| 31 | L2 对话产线：gateway/line.rs 六个 RPC + 阶段执行 + 有界落盘 | 已完成 | 六方法在 `protocol.rs:223-228`；分派 `methods.rs:1195,2956-2960`；`persist_run:1134-1168` 原子有界。 | `core/src/gateway/{line,protocol,methods}.rs` | P1 |
| 32 | L3 对话产线：webui 契约层 + 形状轨 ShapeRail + i18n×6 | 已完成 | `composables/line/{types,lineSpec,catalog}.ts` 契约；`ShapeRail.vue:187` 唯一编辑面；`zh-Hans.json:6662` line 文案族。 | `webui/src/{composables/line,components/chat/line,locales}` | P1 |
| 33 | L4 对话产线：PreflightCard / LineRunCard / FiveWhyCard + 两个 sheet | 已完成 | 三个组件存在且由 `LineRunPanel.vue:1-35` 装配；`RosterSheet.vue`、`CriteriaSheet.vue` 齐备。 | `webui/src/components/chat/line/**` | P1 |
| 34 | L5 对话产线：ChatView 接线（dock + 回执 + 发送缝分流） | 已完成 | `ChatView.vue:381,762,1097` 挂 panel/dock；`:4257-4318` 支持方法与归属会话分流。 | `webui/src/views/ChatView.vue`、`webui/src/composables/line/**` | P1 |
| 35 | 逆向竞品研究：综合与改进工单 | 已完成 | `artifacts/reverse-competitive-analysis.md:1-5` 综合报告与分级证据在库。行为级 A/B 另见 #128。 | `artifacts/reverse-competitive-analysis.md` 等 | P2 |
| 36 | 桌面自动化 P0：坐标点击绕过确认闸门 | 已完成 | `policy.rs:146-177` 裸坐标未知落点必须确认；`:346-357` 回归。 | `core/src/desktop_automation/policy.rs` | P0 |
| 37 | 桌面自动化 P0：kill-switch 未接线 + stop 语义错 | 已完成 | `registry.rs:99-126` 唯一执行漏斗查 kill-switch；`gateway/desktop.rs:289-325` 默认只停自动化，close_apps 显式才退出。 | `core/src/{desktop_automation,gateway/desktop}.rs` | P0 |
| 38 | 桌面自动化 P1：坐标契约显式化（禁嗅探） | 进行中 | **core 主干**：`computer_use_pilot.rs:629-658` 已有契约，但本次 `scale_contract...` 测试仍失败，不能判完成。 | `core/src/tools/computer_use_pilot.rs` | P1 |
| 39 | 桌面自动化 P1：crop_png 恒 None，分块 grounding 是装饰 | 与现状矛盾 | 当前无 `crop_png` 旧实现可修，已由 `pixel_evidence.rs:537-607` 的帧哈希/几何/pixel_diff 与失败标记替代。 | `core/src/desktop_automation/{pixel_evidence,recorder}.rs` | P1 |
| 40 | 桌面自动化 P1：回执无像素证据（快照恒 null） | 已完成 | `recorder.rs:114-153` 两槽写显式帧载荷或失败原因；`pixel_evidence.rs:553-607` 明确不再恒 null。 | `core/src/desktop_automation/{recorder,pixel_evidence}.rs` | P1 |
| 41 | 桌面自动化 P2：SoM 编号框 + SendInput + 剪贴板中文 | 未开始 | 未见 SoM 编号框或 SendInput；`computer_use_pilot.rs:410` 仍 SendKeys。中文输出已有 UTF-8 处理 `computer_use.rs:191-212`，但不足整项。 | `core/src/tools/{computer_use,computer_use_pilot}.rs` | P2 |
| 42 | 知识库 P1：query 改写 / 多 query 扩展 + N 路 RRF | 未开始 | `hybrid.rs:146-218` 支持多 query 输入与 N 路融合，但 `query_rewrite` 只有注释提及、模块不存在，缺实际改写。 | `core/src/kb/{hybrid,fusion}.rs` | P1 |
| 43 | 知识库 P1：score 阈值 + 未命中如实回落全网搜索 | 未开始 | `hybrid.rs:38-39` 只有 RRF 标度不可当相关性的说明；未见阈值或未命中全网回落实现。 | `core/src/kb/**`、检索工具 | P1 |
| 44 | 知识库 P1：引用锚点（段落/偏移）+ 界面可点跳转 | 未开始 | `kb/store.rs` 只有 chunk 文本与文档元数据，无段落偏移；`KnowledgePagesView.vue:346` 仅查询，无可点锚点。 | `core/src/kb/**`、`webui/src/views/KnowledgePagesView.vue` | P1 |
| 45 | 知识库 P1：PDF 解析入口（文本+页码） | 未开始 | `ooxml.rs:128-170` 只校验容器，不抽取文本/页码；KB 无 PDF 入口。 | `core/src/{kb,tools/ooxml}.rs` | P1 |
| 46 | 权限 P1：策略前缀粒度 + 一键固化 + 分档开关 | 已完成 | 前缀规则 `approval_policy.rs:76-128,559-591`；编辑器 `SandboxSettingsPanel.vue:253-259,632-644`；三级信任授权 `TrustCalibrationPanel.vue:60-81` 与权限矩阵。 | `core/src/guard/**`、`core/src/sandbox/policy_store.rs`、设置面板 | P1 |
| 47 | 上下文 P1：历史工具输出回溯遮蔽（masking 排在摘要之前） | 未开始 | 当前 `session.rs:831-879` 折叠/摘要/尾窗没有历史 masking 阶段；只有入口 spool（#14）。 | `core/src/context/**`、`core/src/agent/**` | P1 |
| 48 | 上下文 P1：独立廉价摘要模型 + 半窗触发 + 后台不阻塞 | 未开始 | `context_compact_async:2190-2217` 仅 LLM 摘要函数，没有独立廉价模型配置、半窗预生成或后台调度。 | `core/src/context/session.rs`、模型配置 | P1 |
| 49 | 上下文 P2：事件数闸 + keep_first + 失败递减重试 | 未开始 | 当前触发以 token/条目为主（`session.rs:839-843`），未见 keep_first 或失败递减重试。 | `core/src/context/**` | P2 |
| 50 | 钩子 P1：外部进程执行器 + PermissionRequest/PreCompact/UserPromptSubmit | 未开始 | 只有 `memory/hooks.rs:31,185-192` UserPromptSubmit；无外部进程钩子执行器及另外两类钩子。 | `core/src/{memory,harness}/**` | P1 |
| 51 | 代码智能 P1：filemap 式符号骨架（省略函数体 + 行号标记） | 未开始 | `codeintel/gateway.rs:57-64` 只有按名符号查询，无 filemap/骨架/省略函数体实现。 | `core/src/codeintel/**` | P1 |
| 52 | 产线 P1：独立只读评审阶段 + 过检才合并（前置：证明深度 2） | 未开始 | `line/mod.rs:28-33` 当前串行深度恒 1；无独立评审阶段或评审后合并闸。与 #62 合并。 | `core/src/{line,gateway/line}.rs` | P1 |
| 53 | 记忆 P1：管理面（目录/文件数/按类型清空 + 审计口径） | 未开始 | `memory.rs:472-527` 有统计，`MemoryLayersPanel.vue:420-431` 仅逐条软删；无按类型清空及目录/文件数完整管理口径。 | `core/src/gateway/memory.rs`、`webui/src/components/settings/MemoryLayersPanel.vue` | P1 |
| 54 | 产线 P1：运行轨迹导出 + 每步一行摘要进货架 | 未开始 | 有 `line.retro` 与运行记录，但无轨迹导出 RPC/界面或逐步摘要上架功能。 | `core/src/gateway/line.rs`、`webui/src/components/chat/line/**` | P1 |
| 55 | 迁移 P2：竞品会话/记忆只读 importer（单向） | 未开始 | `sessions_portability.rs:1-16` 仅本仓 JSON 导入；`memory_import.rs:19-26` 是画像文本分类，非竞品只读 importer。 | `core/src/gateway/{sessions_portability,memory_import}.rs` | P2 |
| 56 | 交付 P1：交付物物化为证据链目录 + manifest | 未开始 | `artifacts.rs:26-116` 仅登记/读取产物，无每次交付证据链目录与 manifest；诊断 bundle 不等于交付物证据链。 | `core/src/{gateway/artifacts,observability/bundle}.rs` | P1 |
| 57 | 权限 P1：界面 3 具名档位 + Confirm 可选分类器 + Windows 无 OS 边界明示 | 已完成 | 三档信任选项在 `TrustCalibrationPanel.vue:29-39,152-159`；分类器在 `permission_matrix.rs:254`；Windows 无隔离明示 `SandboxSettingsPanel.vue:24,328-353`。 | 同 #46 | P1 |
| 58 | 智能体 P1：内置角色模板（能力从权限表推导，不靠自由声明） | 未开始 | `agent/store.rs:26-44,229-475` 虽有内置角色，tools 仍手工声明，未见从权限表推导。 | `core/src/agent/store.rs`、权限表 | P1 |
| 59 | 代码智能 P2：repo map（def/ref 图 + PageRank 排序） | 未开始 | `codeintel/` 只有 index/search/symbols/reuse，未见 def/ref 图或 PageRank。 | `core/src/codeintel/**` | P2 |
| 60 | 上下文 P1：Message::Tool 配对是否会被裁剪撕开（先证伪） | 未开始 | `llm.rs:951-1051` 会合成 assistant.tool_calls 与 tool_result，但无跨裁剪配对证伪用例；不能据此宣布无问题。 | `core/src/{model/llm,context}/**` | P1 |
| 61 | 交付卫生 P0：作者本机路径随安装包与仓库发布 | 已完成 | `gotchas/05:76-91` 已修与登记；本次 shipped-resources 仅报 NATIVE stale，无作者路径命中。 | `scripts/check-shipped-resources.py`、发布资源 | P0 |
| 62 | 产线 P1：验收闭环打不开（verdict 接口零消费者却对用户宣称） | 未开始 | `types.ts:90-91` accepted 恒 null；`LineRunCard.vue:110-112` 只显示待判，无 verdict 消费。与 #52 合并。 | 同 #52 | P1 |
| 63 | 契约 P1：RPC 面双向对账（反向漂移 + 孤儿棘轮 + 动态调用显式化） | 已完成 | `audit_rpc_surface2.py:1-18,356-426` 全部实现；`verify.sh:420-437` 接入；audit-wiring 棘轮守 B/C。 | `scripts/{audit_rpc_surface2,audit-wiring}.py`、`scripts/verify.sh` | P1 |
| 64 | 文档 P1：自我计数与实测对账（README 的「28/28 全绿日期」目前无证据） | 与现状矛盾 | 当前 `check-readme-claims` 为 43 项且有 dated exit-0 记录，但基线对账 exit 2；旧“28/28 无证据”及“38 项”均过期。与 #8/#29/#121 合并。 | `README*.md`、`AGENTS.md`、`scripts/check-{readme-claims,test-baselines}.py` | P1 |
| 65 | 工具 P2：audit_rpc_surface2.py 结论反向（修或删）+ events 契约无对账 | 已完成 | 旧 30KB 截断误判已由 `audit_rpc_surface2.py:1-18` 说明并修复；事件面在同脚本与 `verify.sh:420-429` 落地。 | `scripts/audit_rpc_surface2.py`、`scripts/audit-wiring.py` | P2 |
| 66 | 融合 P1：patch S4 槽位绑定真实执行器 | 未开始 | `plugins/patch.rs:14-17,319-397` 仍统一 `UnimplementedExecutor`，调用显式失败。 | `core/src/plugins/{patch,slot}.rs` | P1 |
| 67 | 融合 P1：doctor 孤儿锁判活诊断（源自 dsh-locks） | 已完成 | `doctor/orphan_locks.rs:261-373` 判活与只读诊断；`doctor/mod.rs:327-330` 生产项；提交 `b6ab2b6`。 | `core/src/doctor/{orphan_locks,mod}.rs` | P1 |
| 68 | 融合 P1：DSH 能力融合决策文档落盘 | 已完成 | `docs/decisions/DSH-capability-fusion-2026-11-01.md:1-7` 已落决策、边界与工单映射。 | 同上 | P1 |
| 69 | 沙箱 P1：SandboxPolicy 策略层落地并接入执行链 | 已完成 | `sandbox/policy.rs:14-34` 明确唯一执行真相；`policy_store.rs:14-17` 安装进 exec_policy。 | `core/src/{sandbox,security}/**` | P1 |
| 70 | 技能 P1：allowed-tools 白名单从「解析+下发」到「真校验」 | 未开始 | Rust 仅 `loader.rs:100-117` 解析，未见执行前校验。Python meta 的 `tool_allowlist` 是另一契约，不能替代 SKILL.md。 | `core/src/skills/{loader,engine}.rs`、工具执行链 | P1 |
| 71 | 治理 P1：AuditBundle 导出（拦得住也要出得了报告） | 已完成 | `observability/bundle.rs:1-18,78-157` 只读导出、逐项降级、脱敏与 manifest。 | `core/src/observability/{bundle,redact}.rs` | P1 |
| 72 | 工具面 P1：补齐 mcp/registry 与 unregister 的单调性守卫 | 已完成 | `mcp/registry.rs:156,361,495-510` append-only 与拒绝记账；`plugins/slot.rs:107-187` 重名拒绝及注销 reason。 | `core/src/{mcp/registry,plugins/slot}.rs` | P1 |
| 73 | 会话 P1：save_snapshot 的两处全量重写调用点（缺口 8 的真实残余） | 未开始 | `persistence/session.rs:321-370` 仍 DELETE+全量重插；生产调用例 `gateway/sessions.rs:741`、`cli/repl.rs:188`。 | `core/src/{persistence/session,gateway/sessions,cli/repl}.rs` | P1 |
| 74 | PTC P2：chain 执行器上 RPC + code_exec 的 tool() 桥 | 未开始 | `token-accounting-ptc.md:159-185` 明确无 broker；`code.rs` 临时目录执行、未注入 workspace/ToolRegistry。 | `core/src/{chain,tools/code,gateway}/**` | P2 |
| 75 | 记忆 P1：hybrid_retrieve 零调用点却写进能力卖点（装饰性控制族） | 已完成 | `capabilities.rs:231` 已改为真实 `scoring::lexical_first/keeps` 链路，不再拿 hybrid_retrieve 当卖点；旧零调用事实保留在 `06-doc-cli-drift.md:43-45`。 | `core/src/domain/capabilities.rs`、`core/src/memory/scoring.rs` | P1 |
| 76 | 模型 P1：`model copilot` 档案选择器与请求链两个真相源未打通（copilot_config 零调用点） | 已完成 | `selector.rs:119-167` `effective_copilot_at` 把档案叠到请求配置且隔离跨 provider 密钥；旧入口已删。 | `core/src/model/selector.rs` | P1 |
| 77 | 统一收口：capability 门禁接进 verify.sh（27→28 同步改 README×2 + AGENTS.md §8） | 已完成 | `verify.sh:475-477` 已接；本次 capability 全绿。27→28 是历史增量，当前调度为 43。 | `scripts/verify.sh`、`scripts/check-capability-claims.py`、README/AGENTS | P1 |
| 78 | 文档 P1：04-gotchas.md 126 KB 超自查上限（违 AGENTS.md 分册约定） | 与现状矛盾 | 已拆成索引+六分册；`check-doc-size` 当前 12 册全 ≤32768B，`04-gotchas.md` 为 4790B。 | `docs/agents/04-gotchas.md`、`docs/agents/gotchas/**`、`scripts/check-doc-size.py` | P1 |
| 79 | 能力文案 P1：DSH 台账 5 条已验证为假的文案（#79） | 已完成 | `DSH-capability-fusion...md:93-106` 已记 9 行纠偏与机制轴；本次 capability 全绿。 | `core/src/domain/capabilities.rs`、`scripts/check-capability-claims.py` | P1 |
| 80 | 门禁 P1：check-capability-claims 加「机制声明必须点名可数符号」轴（#80） | 已完成 | `check-capability-claims.py:432-453` 机制轴与六个 fixture 当前全绿。 | 同上 | P1 |
| 81 | 能力文案 P1：harness-core 锚点段 3 行 Real 无实现（#81） | 已完成 | 决策文档 `:67-69` 已将 version/ping 降 Narrative、list_plugins 降 Partial；当前门禁通过。 | `core/src/domain/capabilities.rs`、决策文档 | P1 |
| 82 | 融合 P1：dslash 命令族接真实执行器（/games 参数不被吞 + /usage 五档） | 已完成 | 决策文档 `:50-61` 记录 games/usage 真执行、moves 透传与五档；当前实现已接。 | `core/src/{cli/dslash,schedule,games,usage}/**` | P1 |
| 83 | 环境 P0：PATH 上的 env shim 让门禁假绿（必须写进 §4 并改验证命令） | 已完成 | `gotchas/01:116-126` 已写假 env 与绝对路径绕行；`verify.sh:66-67` 直接 unset NO_COLOR，不再经 shim。 | `docs/agents/gotchas/01-toolchain-and-environment.md`、`scripts/verify.sh` | P0 |
| 84 | 测试 P1：adaptation.rs 两条守卫读不到路径就静默 ok（假绿） | 未开始 | `adaptation.rs:343-350,385-391` 缺文件仍只 eprintln 后 return，Rust 测试仍记 PASS。 | `core/src/plugins/adaptation.rs` | P1 |
| 85 | 测试 P1：真 shell 用例漏拿串行闸（tool_tests 绕过 pty_test_lock） | 已完成 | `terminal.rs:1425-1435` 真往返已获取同一 `pty_test_lock`。 | `core/src/tools/terminal.rs` | P1 |
| 86 | 测试 P1：skills/loader 夹具用固定名临时目录，并发跑互相删 | 已完成 | `loader.rs:1063-1074` 统一 UUID 临时目录。 | `core/src/skills/loader.rs` | P1 |
| 87 | 并行批次收口：共享文件落地 + 抽查 + 统一门禁 | 未开始 | 同 #5/#26；本次 core/webui 均红，无法称统一门禁收口。 | 全栈 | P0 |
| 88 | 修 orphan_locks.rs 及批次遗留编译错误 | 已完成 | `orphan_locks.rs` 在 `b6ab2b6` 落地；本次 core 编译成功并进入 5637 测试执行。 | `core/src/doctor/orphan_locks.rs` 及关联批次 | P0 |
| 89 | 专属个人助理：桌宠上线为助理（情感连续 + 主动搭话） | 已完成 | `assistant/companion.rs:165-188,484-546` 情感快照、策略与台账；`schedule/mod.rs:572-623` `/pet companion/nudge/auto`。 | `core/src/{assistant,schedule,workbench/pet}.rs`、webui pet | P2 |
| 90 | 远程助理 N1：局域网移动节点接入层（配对码/令牌/作用域/审计） | 已完成 | `node/mod.rs:1-31,40-73` 约束齐备；`docs/plans/2026-11-02-remote-assistant-node.md:24-36` 记 N1 已落地及测试。 | `core/src/node/mod.rs` | P1 |
| 91 | 远程助理 N2：局域网监听器（opt-in）+ 手机一屏快照 + RPC | 未开始 | `gateway/server.rs:335-423` 仍只 bind 127.0.0.1；`node/mod.rs` 有 decide_bind 但无第二监听器/快照 RPC。 | `core/src/{node,gateway}/**`、手机快照面 | P1 |
| 92 | 远程助理 N3：微信接入（企业微信长连接 + OpenClaw 渠道插件适配器） | 未开始 | `wecom.py:116-160` 长连接已有，但 require_mention 仍硬默认；OpenClaw 个人微信适配器不存在。 | `pyengine/.../{wecom.py,config.py}`、渠道视图 | P2 |
| 93 | 接线债务台账：audit-wiring.py 七轴十六项 + 17 锚点棘轮落地（旧标题「六轴十四项」已过期） | 已完成 | 当前输出含 A–G、17 anchors、自证与棘轮；`verify.sh:437` 接入。债务本身另算 #97/#109/#129。 | `scripts/{audit-wiring.py,wiring-baseline.json,verify.sh}`、接线台账 | P1 |
| 94 | W1 只读状态类接通（12 条 RPC，零写侧风险） | 与现状矛盾 | 当前面板确有 12 个只读诊断方法（`EngineHealthView.vue:449-462`），但清单中的 `mode.status` 已改为 `mode.get`（`protocol.rs:141-142`），且第 12 个现为 `devices.status`，不能按原名单称 12 条全部接通。 | `webui/src/views/EngineHealthView.vue`、`core/src/gateway/{protocol,methods}.rs` | P1 |
| 95 | C 轴假绿收口：7 条只在测试里消费的 RPC | 已完成 | 当前 `C_implemented_test_only_consumer: 0`；C 轴旧 7 项已有发运消费者。 | `webui/src/{components,views,composables}/**` | P1 |
| 96 | W3 双面合并裁决：desktop.* ×9 与 models.local.* ×4 | 已完成 | `ComputerUseView.vue:183-190,238-264` 真调 desktop 面；`LocalModelsView.vue:575` 用 start/stop；旧双面已不再落 B 轴。 | 同左 + `core/src/gateway/{desktop,local_models}.rs` | P1 |
| 97 | W5 D 轴三模块处置：workflow / recovery / dev | 未开始 | 当前 D 轴仍含三者，另新增 harness_evo；`lib.rs:29,59,97,136` 只有声明，未见生产处置。 | `core/src/{workflow,recovery,dev,harness_evo}` | P1 |
| 98 | 接线棘轮已进 verify.sh（:405/:1193/:1243）且今日真红；唯基线三份文件未提交 ⇒ CI/clone 上第 29 项不存在 | 与现状矛盾 | 旧行号与“未提交”过期：脚本、基线、台账均 tracked，`verify.sh:437` 已接；当前仍 B9/D4 真红，且门禁总项数已为 43。 | 同 #93 | P0 |
| 99 | 渠道层接通 W6：Markdown 渲染提示永不触发 | 已完成 | `inject_platform_hint.py:16-22` 先名字→类型；`registry.py:122-156` 声明推导；发布计划记 12 用例。 | `pyengine/.../{registry,inject_platform_hint,contract}.py` | P1 |
| 100 | 渠道出站渲染能力单一真相源：ChannelMeta 三态化并推导提示表 | 与现状矛盾 | 实际采用适配器模块常量 **四态** `verbatim/rewritten/markdown/mixed` 推导，非 ChannelMeta 三态；`ChannelMeta` 仍死类型（`types.py:199`）。目标已换形达成。 | `pyengine/.../channels/{types,registry,contract}.py` | P1 |
| 101 | W0 渠道面板抢答：channels.status/pairings 翻 PY_FIRST | 已完成 | `methods.rs:1230-1263` 专用分支先于 PY_FIRST；RUST_FIRST 注释 `:426-430` 与回归 `:4388-4403`。 | `core/src/gateway/methods.rs` | P0 |
| 102 | W7 F 轴终端面接通：TUI 可达性 + CLI 第四张表 | 进行中 | **gateway+TUI**：F2/F4/F5 已 0，但当前 F1=4、F3=1；`mod.rs:847` 已开 palette，CLI 表仍待收。 | `core/src/{tui/workbench,cli/program}.rs` | P1 |
| 103 | channels.list 摘除：声明与实现同批删除（不补注册） | 已完成 | 当前 protocol/methods 仅 status/pairings，无 channels.list；A 轴幽灵声明为 0。 | `core/src/gateway/{protocol,methods}.rs` | P1 |
| 104 | 文档：cli-reference 的「egui 桌面 / 无 Web 端」与过期键位对冲 | 已完成 | `cli-reference.md:11` 已改四入口；`:339` 写 `/help`、Tab、Esc，与 `state.rs:894` 实际 OpenCommandPalette 对齐。 | `docs/cli-reference.md`、`core/src/tui/workbench/state.rs` | P1 |
| 105 | W8 发运：workbench 的 zip 进 CI 产物（裁决走独立 artifact） | 未开始 | `ci.yml:411-447` 仅 workbench 测试，没有 package_workbench.py 或 zip upload；当前 CI diff 仅 clippy 范围。 | `.github/workflows/{ci,release}.yml`、`workbench/packaging/**` | P1 |
| 106 | webui 路由 meta 形状断言（防未来漂移，非 G 轴） | 未开始 | 未找到“每 path 必须 meta.nav/group 或具名排除”的全局断言；`primaryRail.test.ts:31` 只冻结数量，nav.test 为点例。 | `webui/src/router/{nav.test.ts,primaryRail.test.ts,sharedRoutes.test.ts}` | P2 |
| 107 | W10① 事件 memory_ref 摘除：变体+反查表+往返测试+TUI 臂同批删 | 已完成 | 当前 G1=0；`state.rs:1023-1034` 右栏改由 memory_recall 真事件驱动，不是空 memory_ref。 | `core/src/{events,tui/workbench}` | P1 |
| 108 | W10②③④ 事件面补订阅：desktop_action_done / review_done / plan 裁决 | 已完成 | `App.vue:2494-2495` 订阅 desktop/review；G2=0，plan 裁决已落。 | `webui/src/App.vue`、`core/src/events/**` | P1 |
| 109 | 监工分诊：B 轴 7→9 条判红 RPC（新增 sandbox.snapshot.create/restore）实现皆真实，统一落「该有界面」 | 未开始 | 当前 B 轴正含这 9 条，UI 消费未开工；与 #118/#129 合并为消费者波次。 | `webui/src/**`、对应 RPC | P1 |
| 110 | 监工 P0：C:/E: 双双 100% 满盘已实际污染验证（ENOSPC 截断输出、DA_RC=120 假红、今日无法跑 --clean --all） | 与现状矛盾 | 本次 C/D/E 可用 **24.67/53.25/98.44 GiB**，不再双 100%；C 仍低于仓库 30GiB 安全线，且本次 core/webui 真红不是 ENOSPC。 | 磁盘与验证环境 | P0 |
| 111 | 监工：6 个新门禁脚本未接进 verify.sh（装饰性闸门风险） | 与现状矛盾 | 当前是 **38 checker / 26 referenced / 12 registered orphan**，不是 6 个；gate coverage exit 0。 | `scripts/check-gate-coverage.py`、`scripts/verify.sh` | P1 |
| 112 | 监工：开关诚实性闸门只覆盖 18 个设置页布尔位；引擎裸读的 ~128 个 MARGUERITE_* 环境变量无登记义务（含可靠性引擎/编队内核/沙箱后端） | 未开始 | 当前仍 switches=18；实测唯一环境变量 **134** 个，未见统一登记义务。 | `scripts/{check-setting-readpoints.py,setting-readpoints.json}`、core 配置 | P1 |
| 113 | 监工：两份新 e2e 证据（1024×550 像素审计 / 能力包）不在 WEBUI_E2E_GREEN，无闸门重跑 | 未开始 | GREEN 17 个中确实不含 `shell-viewport.spec.ts` 与 `capability-packs.spec.ts`。 | `scripts/verify.sh:714-746`、两个 spec | P1 |
| 114 | 监工：WEBUI_E2E_BACKLOG=18 是手打常量且从不校验，实际未进 GREEN 的 spec 是 43 个 | 与现状矛盾 | 常量仍 18，但本次实测未进 GREEN 为 **44**（61−17），旧 43 已过期；未进 GREEN 的两类风险仍在。 | `scripts/verify.sh`、`webui/e2e/**` | P1 |
| 115 | 监工：tasks 轴三条 Rust 帧名走未断言的兜底分支（改名臂一加即全灭） | 已完成 | `taskAxis.ts:1-16,96-115` 只读 plans/team/approval 真源，禁止消息投影；不是旧消息兜底。 | `webui/src/{utils/chat/taskAxis.ts,composables/chat/useChatSidebarPanels.ts}` | P1 |
| 116 | 监工：tests/test_ci 的 CI 形状模块被 conftest 按调用形状静默分流（目录跑=忽略，文件跑=6 failed/3.65s） | 未开始 | `conftest.py:475-511,565-585` 仍把上游 CI 合同列 inherited；pytest initial path 不调用 ignore hook，未见根治。 | `pyengine/tests/conftest.py`、`pyengine/tests/test_ci/**` | P1 |
| 117 | 监工：自更新清单 latest.json 无生成者无门禁（windows-x86_64 全仓 0 命中） | 未开始 | `tauri.conf.json:77` 指 latest.json，但 scripts 中无生成/校验器；`latest.json` 命中主要是磁盘预算同名文件，非更新清单。 | `gui/src-tauri/tauri.conf.json`、打包/更新脚本 | P1 |
| 118 | 监工：sandbox 快照已补 RPC+真往返测试，但 webui 零引用（B 轴 3 项）——能力仍点不到 | 未开始 | 当前 B 轴仍列 provider.capabilities + snapshot.create/restore，webui 无对应调用。与 #109/#129 同组。 | `core/src/gateway/sandbox.rs`、`webui/src/**` | P1 |
| 119 | 监工：回合断点续跑已接通但续跑线索只在日志（list_running 零界面消费者） | 与现状矛盾 | `checkpoint_rpc.rs:36-59` 输出 turn_checkpoints；`ChatView.vue:3279-3299` 真调并筛选 running，EngineHealth 亦消费。 | `core/src/gateway/checkpoint_rpc.rs`、`webui/src/{views,composables}` | P1 |
| 120 | 监工：audit-wiring 判据盲区——死类型与传递性孤儿链不计债 | 未开始 | 审计 D 轴仅顶层模块，未见死类型/传递链判据；`ChannelMeta` 死类型确未计债。 | `scripts/audit-wiring.py`、`pyengine/.../channels/types.py` | P2 |
| 121 | 监工：README×2 对外宣称「锁定门槛 33/33 全绿」，分册却明写从未重跑（最后全绿是 11-01 的 28/28），且第 29 项今日实测 FAIL | 与现状矛盾 | 当前 `check-readme-claims` 为 **43 checks** 且自审通过；旧 33/38 均非当前。真实问题是基线漂移与 core/webui 红，不是旧第 29 项形态。与 #8/#29/#64 合并。 | `README*.md`、`docs/agents/02-build-and-test.md`、verify | P0 |
| 122 | 监工：ci.yml 新增的 silent-failure 步骤引用两个未提交文件（脚本+68KB基线）⇒ 这批提交一落地 webui job 必红 | 与现状矛盾 | `check-silent-failures.mjs` 与 `silent-failures-baseline.json` 均 tracked；CI 步骤在 `ci.yml:240-246`，不再缺文件。 | `.github/workflows/ci.yml`、`scripts/check-silent-failures.mjs`、基线 | P0 |
| 123 | 监工 P0（残余）：13 处「已跟踪源→未跟踪文件」引用仍在，恰好集中在中断续跑/会话加载/Harness²/M3 编队四条线 | 与现状矛盾 | 本次只剩 **1** 处：`core/src/harness/decision_guard.rs`，不是 13 处；仍属 P0 残余。 | `core/src/harness/{mod,decision_guard}.rs` | P0 |
| 124 | 监工：调度投递腿已补「真实会话消息」（幂等 delivery_key + 与网关同库），但在线刷新事件仍零订阅 | 与现状矛盾 | `useChatRpcEventHandlers.ts:81-82,1610-1616` 已订阅 schedule.due/missed 并仅对当前已落盘会话刷新。 | `webui/src/composables/chat/useChatRpcEventHandlers.ts` | P1 |
| 125 | 监工：1024×550 外壳 e2e 今日两次红在「前置等待 .topbar 可见」，几何断言从未执行 | 未确认 | `shell-viewport.spec.ts:34` 仍等待 topbar，且不在 GREEN；本次未重跑该 spec，无法判当前运行结果。 | `webui/e2e/shell-viewport.spec.ts`、启动壳 | P0 |
| 126 | 监工：check-commit-consistency.py（#122/#123 的解药）自测通过却零接线、自身未跟踪 | 与现状矛盾 | 文件已 tracked，`verify.sh:1286-1318` 已接 fast/core/all 首项；本次运行给出 1 个未跟踪目标。 | `scripts/check-commit-consistency.py`、`scripts/verify.sh` | P0 |
| 127 | 监工：工具失败/超时防线被主链路引用却默认关（unwrap_or(false)）+ 无登记无界面 ⇒ 真实运行等于没有 | 未开始 | `ReliabilityConfig::default/from_env:2049-2074` 仍全关；`mcp/registry.rs:815-849` 已接执行段，但无设置登记/界面。 | `core/src/tools/reliability.rs`、`core/src/mcp/registry.rs`、设置台账 | P1 |
| 128 | 监工方法纠正：全仓 0 条「同一任务双跑」行为级对比证据，且竞品基线是 2026-08-13 的陈旧快照 | 未开始 | 现有 reverse/parity 是静态源码对照，没有同任务/同模型/同副作用双跑证据；不能当行为基线。 | `artifacts/{reverse-competitive-analysis,dsh-parity-matrix}.md`、bench | P1 |
| 129 | 监工：接线棘轮今日真红——B 轴 9 条已实现零发货消费者 + D 轴 harness_evo 孤儿模块 | 未开始 | 当前审计与标题完全一致的 B9/D4；与 #97/#109/#118 合并施工。 | `webui/src/**`、`core/src/harness_evo` | P1 |
| 130 | 监工：能力包方向矛盾已消除——前端面板真渲染且 store.ts 真调 packs.execute，后端 methods.rs:765 真分发 | 已完成 | `App.vue:197,609` 渲染，`store.ts:281` 调用，`methods.rs:760-765` spawn_blocking 真分发。 | `webui/src/capabilities/packs/**`、`core/src/gateway/{methods,packs}.rs` | P1 |
| 131 | 监工：check-doc-cli-drift 的扫描范围需重划——docs/ 根目录会话导出 md 贡献 10 条重复 Tier0 + 4 条 Tier1 假阳（'is'/'status'/'terminal'/'top'） | 与现状矛盾 | `check-doc-cli-drift.py:99-117,264-276` 已只收权威根文档且跳过根导出；本次 exit 0，无旧假阳。 | `scripts/check-doc-cli-drift.py` | P1 |
| 132 | 监工：记忆检索「常驻回归网」未进 verify.sh；四条守卫脚本存在但零接线 | 与现状矛盾 | 与 #4 同项：回归不是四个独立脚本，而是 `recall_probe` 测试模块，已随 `cargo test --lib` 常驻执行。 | `core/src/memory/{mod,recall_probe}.rs`、`scripts/verify.sh` | P1 |
| 133 | 监工：官网台账对账器读错页面（check-website-claims 仍解析 index.html） | 与现状矛盾 | `check-website-claims.py:273-305` 已迁到 field-notes/docs/index.en；当前 22 处真实漂移，不是读错首页。 | `scripts/check-website-claims.py`、`website/**` | P1 |
| 134 | 监工 P0：web e2e 真红根因已定位——.conn-pill 类在 0716efd7 被删，芯片改名 status-band__chip--conn，123 处 waitForSelector 永不可解 | 与现状矛盾 | e2e 已批量改 `.status-band__chip--conn`（如 `approval-card.spec.ts:70,283-305`），旧 123 处不可解不再成立；GUI+前端总 e2e 修仍进行。 | `webui/e2e/**`、`TopbarStatusBand.vue` | P0 |
| 135 | 监工：硬编码门禁 exit 2（并发 core/src/agent/trellis.rs 改动令基线条目失效） | 与现状矛盾 | 当前 exit **1**，且除 trellis 外还有 collab/ops_dispatch，共 new=3；不是旧 exit 2 单文件形态。 | `scripts/check-hardcoded-values.py`、`core/src/{agent/trellis,gateway/collab,gateway/ops_dispatch}.rs` | P0 |
| 136 | 监工：今天新提交的 5 个 docs 子目录没进 CLI 漂移门禁的分类表（check-doc-cli-drift Tier0 恒红） | 与现状矛盾 | `EXCLUDED_SUBDIRS:155-163` 已补 agent/creative/demo/deploy/strategy；本次检查 exit 0。 | `scripts/check-doc-cli-drift.py` | P0 |
| 137 | 监工：B2 三态契约脚本 webui_e2e_summary.py / test_webui_e2e_summary.py 未跟踪，却被已跟踪 verify.sh 引用 | 与现状矛盾 | 两文件均 tracked；`verify.sh:765-767,884-889` 使用三态汇总。 | `scripts/{webui_e2e_summary,test_webui_e2e_summary}.py`、`scripts/verify.sh` | P0 |
| 138 | 监工：B4 宽限语义验收达成——public 15 passed / internal 1 passed / self-test 绿，旧断言行级核对未削弱 | 已完成 | `licensing.rs:1211-1290` 观察失败才宽限及边界，internal 单测试 `:1317-1340`；本次 self-test 三项反例也全绿。 | `gui/src-tauri/src/licensing.rs`、`scripts/check-license-channel.py` | P1 |
| 139 | 远控威胁模型与协议（本项目自有安全边界设计；按用户指示补回） | 已完成 | `remote-control-threat-model.md:3-6,257-267` 明确安全设计定稿、本轮只交付设计；`remote-control-protocol.md:1-6,349-363,398-405` 明确接口定稿、D1–D9 已定及 Schema 验证记录。实现进度另见 #90–#92，不以“尚未实现”反判设计未完成。 | `docs/design/{remote-control-threat-model.md,remote-control-protocol.md,remote-control-protocol.schema.json}` | P1 |

## 4. 「与现状矛盾」单独清单

- **#8/#29/#64/#121**：旧 webui/core/门禁计数全过期。当前实测与文档基线对账 exit 2；当前调度为 43 项。
- **#39**：旧 `crop_png` 已非当前形态，像素证据改由 `pixel_evidence` 帧与差异承载。
- **#78**：04-gotchas 已索引化并拆六分册，全部低于 32KiB。
- **#98**：棘轮、基线、台账均已 tracked 且接线；旧行号与“CI 上第 29 项不存在”过期。当前仍 B9/D4 真红。
- **#94**：原 12 条名单中的 `mode.status` 已改为 `mode.get`，当前第 12 个诊断方法是 `devices.status`，不能按旧名单宣称全部接通。
- **#100**：实际不是 ChannelMeta 三态，而是模块常量四态；单一事实源目标已换形完成。
- **#110**：C/E 不再满盘；C 仍低于 30GiB 安全线。
- **#111**：不是 6 个未接脚本，而是 12 个登记孤儿，覆盖审计 exit 0。
- **#114**：实际未进 GREEN 为 44，不是 43；常量仍 18。
- **#119**：`tasks.checkpoint.list` 已有 ChatView 与 EngineHealth 消费者。
- **#122/#126/#137**：相关脚本与基线均已 tracked 且接线，不再缺文件。
- **#123**：未跟踪引用由 13 降为 1，剩余 `harness/decision_guard.rs`。
- **#124**：schedule.due/missed 已有真实前端订阅。
- **#131/#136**：CLI 漂移门禁已重划范围，本次 exit 0。
- **#132**：常驻回归已经由 core lib 常驻执行，不需要四个独立脚本另行接线。
- **#133**：对账器已迁到 field-notes/docs/index.en；当前真实漂移 22 处。
- **#134**：旧 `.conn-pill` 等待已迁到 `.status-band__chip--conn`，不再“123 处永不可解”。
- **#135**：当前 exit 1，失效文件为 trellis/collab/ops_dispatch 三处，不是 exit 2 单文件。

## 5. 「未确认」单独清单

- **#7**：依赖版本已是 11.4.16，但 npm audit 端点失败，不能从版本号直接推断 XSS 已完全消除。需要可用的 audit 或公告级受影响版本对照。
- **#125**：源码仍等待 `.topbar`，且该 spec 不在 GREEN。本次没有执行它，无法判当前是同一前置失败、已通过，还是进入了几何断言后的新失败。

## 6. 按用户指示暂停

依据最终指示，暂停区**只有以下两类**：不核查实现细节、不作五态判定、不计入 139 条在诊分布、不进入文件冲突组或波次计划。

| 范围 | 暂停条目 | 状态 |
|---|---|---|
| 简历相关 | 简历录制 / 校招简历 | **按用户指示暂停** |
| UU 远程相关 | UU 远程相关实现 | **按用户指示暂停** |

除此之外没有其他暂停条目。

## 7. 重复项与同项合并

1. **#4 = #132**：同一常驻记忆回归网。
2. **#8 = #29 = #64 = #121**：同一组测试基线/门禁计数漂移，不应开四份文档工单。
3. **#5 = #26 = #87**：同一次最终 `--clean --all` 收口，不重复跑三遍冒充三项成果。
4. **#52 = #62**：独立只读评审与 verdict 消费是同一条闭环。
5. **#97/#109/#118/#129**：B/D 轴消费者与 harness_evo 处置统一进入同一接线波次；B 轴 9 条不重复计数。
6. **#93 = #98 的工具落地部分**：脚本、基线、棘轮接线与旧状态同步，不重复算第二套审计器。
7. **#107/#108 与 #65 的事件面部分**：统一由 audit-wiring G 轴持续守，不另建事件对账。
8. **#18 与 #28**：#18 是病灶核实，#28 是 W1 的对照验收，不是两条独立收益。

## 8. 文件级冲突（不能并行的组）

| 冲突组 | 条目 | 必须串行的原因 |
|---|---|---|
| 最终门禁与基线 | #5/#26/#87、#8/#29/#64/#121 | 同一 `verify.sh`、同一测试输出与 README/AGENTS/§2 四处基线；先全绿再统一改数。 |
| 打包链 | #27、#61、#105、#117 | `scripts/package_app.cmd`、CI/release、更新清单相互依赖，且当前 package 文本仍损坏。 |
| 桌面自动化 | #38–#41 | 共用 computer_use / desktop_automation 执行与证据链；坐标契约红测先收口。 |
| 知识库 | #42–#45 | 共用 kb store/hybrid/gateway 与检索结果形状；锚点应在 RRF 输出契约稳定后添加。 |
| 上下文与钩子 | #47–#50、#60、#73 | 共用 context/session、消息裁剪与模型序列化；先证配对，再 masking/摘要/事件闸。 |
| 产线与 verdict | #52、#54、#56、#62 | 共用 line 规格、执行记录、回执与交付证据链；先独立评审，再导出/验收。 |
| 代码智能 | #51、#59 | 共用 codeintel 索引/符号图；先符号骨架，再 def/ref+PageRank。 |
| 角色/技能/融合/PTC | #58、#66、#70、#74 | 角色能力表、技能白名单、槽位执行器和 ToolRegistry 需要同一权限真源，不能四套并行。 |
| 接线债务 | #93、#97、#109、#118、#120、#129 | 共用 audit-wiring、基线和消费者表；禁止用更新基线掩盖新债。 |
| E2E 与 CI 形状 | #105、#113、#114、#116、#125 | CI 清单、GREEN/backlog、conftest 与 spec 前置需要单一验收口径。 |
| 远程助理与安全边界 | #90–#92、#139 | #139 安全设计与 #90 N1 是已完成前置；N2 第二监听器与 N3 渠道配置/界面共享会话和令牌边界，先 N2 再 N3。 |

## 9. 可执行波次计划（不含 §6 暂停项）

| 波次 | 可并行工作流 | 条目 | 为什么能并行 / 前置依赖 |
|---|---|---|---|
| **W0：先止住进行中断点** | core 坐标与测试收口 | #38；当前 core 8 红、webui 9 红、提交一致性 1、硬编码 new=3 | 必须先恢复当前红测的归属，禁止把并发红当成全绿；#5/#26/#87 不在本波执行。 |
|  | 打包文本与安装证据 | #27、#61 | 与 core 测试修复文件不重叠；先恢复 package_app.cmd 中文内容，再谈打包。 |
| **W1：独立功能线可并行** | 知识库线 | #42、#43、#44、#45 | 集中在 kb；先 query 改写与结果契约，再加阈值/锚点/PDF。 |
|  | 代码智能线 | #51、#59 | 与 kb 文件不重叠；共用 codeintel 索引，内部先骨架后 repo map。 |
|  | 行为研究线 | #128 | 只新增真实双跑证据，不与其他代码线共享文件；需先更新 2026-08-13 竞品基线。 |
| **W2：上下文/记忆/权限单一主线** | 上下文与记忆 | #47、#48、#49、#50、#53、#60、#73 | 先 #60 配对证伪，再 masking→摘要→事件闸；记忆管理与 save_snapshot 增量写随后。不可与 L 线共用 ChatView。 |
| **W3：产线/交付/角色融合/远程助理可并行的四条线** | 产线与交付 | #52、#54、#56、#62 | 先证明深度 2，再独立评审→过检合并→轨迹/证据链导出→verdict 消费。 |
|  | 角色/技能/PTC | #58、#66、#70、#74 | 从同一权限真源推导角色能力；先 allowed-tools 真校验，再接 slot 执行器与 PTC broker。 |
|  | 迁移 | #55 | sessions_portability 与 line 文件不重叠，可与上述各线并行；必须只读、单向、增量去重。 |
|  | 远程助理（本项目自有功能） | #90–#92、#139 | #139 安全设计与 #90 N1 已完成；#91 先做独立 LAN 监听器与手机快照，#92 再接渠道，遵守最小权限与双端确认边界。 |
| **W4：接线与发布门禁** | RPC/消费者 | #93、#97、#109、#118、#120、#129 | 同一 audit-wiring 与基线由一人串行维护；先 B9 的真实消费者，再 D 轴与传递孤儿。 |
|  | E2E/CI | #105、#113、#114、#116、#125 | 同一 CI/GREEN 集合；先让 #125 跑到真实几何断言，再决定 GREEN 扩容，不手填 backlog。 |
|  | 配置与可靠性 | #112、#127 | 共用 setting-readpoints 与设置面；先环境变量登记，再决定可靠性开关是否默认开及如何呈现。 |
|  | 更新与 workbench 发运 | #105、#117 | CI artifact 与 latest.json 生成器同批设计，避免产物有更新入口但无清单。 |
| **W5：最终验证与文档** | 全栈唯一闸门 | #5/#26/#87；#8/#29/#64/#121 | 前四波完成且 core/webui/其余门禁真实转绿后，只跑一次权威 `--clean --all`；用该次日志统一改 README×2、AGENTS、§2。 |

## 10. 29 条高优先级未开工的计数明细（不含 §6 暂停项）

1. 最终全绿收口：**#5/#26/#87 = 1 组**。
2. 知识库：**#42、#43、#44、#45 = 4**。
3. 上下文/钩子：**#47、#48、#50、#60、#73 = 5**（#49 为 P2，不计入）。
4. 产线与交付：**#52、#54、#56、#62 = 4**。
5. 其余各 1：**#51、#53、#58、#66、#70、#84、#91、#97、#105、#109/#118/#129（同组）、#112、#113、#116、#117、#127、#128 = 15**。

合计：**1 + 4 + 5 + 4 + 15 = 29**。
