# 文档与官网对外宣称对账（2026-11-06）

> 状态：对账与文档修改已封口。产品测试红项、网关未验证、README 全绿声明撤回后的 SKIP，以及官网 `fe_lines` 并行写入漂移均如实保留，未宣称全绿。
>
> 范围：只编辑 `README.md`、`README.zh-Hans.md`、`AGENTS.md`、`docs/**`、`website/**`。代码、脚本、构建配置、版本号与门禁基线未改；未 commit / push。
>
> 证据目录：`E:\agent-work\doc-claims-reconciliation\`。Python 实测环境：`C:\Python314\python.exe`，Python 3.14.0，pytest 9.1.0。

## 一、现场命令与原始输出

### E1 · core lib

命令（仓库根，未设置新的 `CARGO_TARGET_DIR`）：

```bash
cargo test -p marguerite-core --lib
```

原始输出（`core-lib.log`）：

```text
running 5635 tests
test result: FAILED. 5594 passed; 7 failed; 34 ignored; 0 measured; 0 filtered out; finished in 191.63s
error: test failed, to rerun pass `-p marguerite-core --lib`
CORE_LIB_EXIT=101
```

7 个失败名：

```text
doctor::tests::doctor_status_rpc_probe_param_flows_to_model_api_item
gateway::capability_scan::tests::mixed_case_rules_still_match_lowercased_source
gateway::models::tests::profiles_set_active_mirrors_config_and_publishes_wire_api
gateway::sidecar_proxy::tests::router_allows_capability_preview_without_gateway_token
plan::runner::tests::missing_revision_settles_started_run_as_failed
sandbox::policy_store::tests::policy_get_reports_default_materialization_failure
tools::computer_use::pilot::tests::scale_contract_promises_direct_pixels_only_when_equal
```

### E2 · webui Vitest

命令（`webui/`）：

```bash
npm run test:unit
```

原始输出（`webui-unit.log`，去除 ANSI 颜色控制符，文字未改）：

```text
Test Files  7 failed | 596 passed | 2 skipped (605)
     Tests  10 failed | 5700 passed | 2 skipped (5712)
   Start at  22:24:41
   Duration  141.21s (transform 636.78s, setup 0ms, import 727.87s, tests 414.76s, environment 445.86s)
WEBUI_UNIT_EXIT=1
```

### E3 · pyengine tests/unit

命令（`pyengine/`，`PYTHONUTF8=1`）：

```bash
python -m pytest tests/unit -q --no-header -p no:cacheprovider -m "not (llm or llm_smoke or llm_costly or llm_tools or llm_embedding or llm_reasoning or llm_gateway or llm_image or llm_router_acc or local_golden or webui_browser or tui_real_terminal or live_channel or live_search)"
```

原始输出（`pyengine-unit.log`）：

```text
FAILED tests/unit/cli/tui/test_slash_adapters.py::test_standalone_save_falls_back_to_memory_when_durable_read_fails - FileNotFoundError: [Errno 2] No such file or directory: 'D:\\temp\\pytest-of-Administrator\\pytest-16\\test_standalone_save_falls_bac0\\fallback.md'
1 failed, 834 passed, 7 skipped, 2 warnings in 15.02s
PYENGINE_UNIT_EXIT=1
```

### E4 · pyengine tests/test_gateway：本轮无法证实

命令（`pyengine/`，`PYTHONUTF8=1`）：

```bash
python -m pytest tests/test_gateway -q --no-header -p no:cacheprovider -rfsE
```

原始日志（`pyengine-gateway.log`）只有进度，没有 pytest 汇总：

```text
........................................................................ [ 50%]
........................................................................ [ 53%]
........................................................................ [ 55%]
```

日志停在 55%，随后无对应 Python 进程，未产生 pass / fail / skip 汇总。停止该停滞包装命令后分别执行契约族，避免阻断其他层。结论只能是「无法证实」，没有可报告的本轮退出码或计数；旧值 2956/0/11 不再作为当前结果。

### E5 · pyengine 契约族

命令（`pyengine/`，`PYTHONUTF8=1`，六目录分别执行）：

```bash
python -m pytest tests/test_ci -q --no-header -p no:cacheprovider -rfsE
python -m pytest tests/test_migrations -q --no-header -p no:cacheprovider -rfsE
python -m pytest tests/test_sandbox -q --no-header -p no:cacheprovider -rfsE
python -m pytest tests/test_onboarding -q --no-header -p no:cacheprovider -rfsE
python -m pytest tests/test_tools -q --no-header -p no:cacheprovider -rfsE
python -m pytest tests/test_recovery -q --no-header -p no:cacheprovider -rfsE
```

已落盘的原始汇总（其余待最终复验后补齐）：

```text
test_ci: 37 passed, 1 skipped in 184.02s (0:03:04)
test_migrations: 59 passed in 161.51s (0:02:41)
test_sandbox: 1752 passed, 350 skipped, 2 warnings in 184.70s (0:03:04)
test_onboarding: 957 passed, 8 skipped, 3 warnings in 30.09s
test_tools: 10 failed, 1197 passed, 23 skipped in 296.73s (0:04:56)
test_recovery: 2 failed, 443 passed, 9 skipped, 2 warnings in 390.53s (0:06:30)
CONTRACT_TOTAL: passed=4445 failed=12 skipped=391
```

六项退出码：`test_ci=0`、`test_migrations=0`、`test_sandbox=0`、`test_onboarding=0`、`test_tools=1`、`test_recovery=1`。`test_tools` 的 10 条失败全部位于 `test_workspace_write_deny_effects.py`，原始输出含 `sh : The term 'sh' is not recognized`；`test_recovery` 两条失败为：

```text
tests/test_recovery/test_cleanup.py::test_cleanup_never_deletes_canonical_profile_recreated_after_quarantine
tests/test_recovery/test_transaction.py::test_transaction_recovery_locks_parked_backup_before_restoring_target
```

### E6 · workbench

命令（`workbench/backend/`）：

```bash
python -m pytest marguerite_workbench/tests -q --no-header -p no:cacheprovider
```

原始输出（`workbench-unit.log`）：

```text
73 passed, 34 warnings in 13.68s
WORKBENCH_UNIT_EXIT=0
```

### E7 · 门禁调度数与 README 对账

命令：

```bash
python scripts/check-readme-claims.py
```

编辑前原始输出：

```text
comparing README.md vs README.zh-Hans.md
[PASS] both READMEs agree on every hard fact; N/N gate claims have dated exit-0 records; verify.sh --all dispatches 43 checks; capability self-audit matches the registry (95 total / 92 implemented)
README_CLAIMS_PRE_EXIT=0
```

撤回无证据的 N/N 全绿句后，同一脚本按 fail-closed 语义返回：

```text
[SKIP] not verified: no data extracted for ['gate_total']
FINAL_README_CLAIMS_EXIT=2
```

这不是通过，也不补回旧全绿数字来迎合脚本。

### E8 · 接线审计与 RPC 口径

命令：

```bash
python scripts/audit-wiring.py
```

原始输出节选：

```text
WIRING_SELFTEST: PASS
WIRING AUDIT  declared=511 rust_impl=690 py_impl=257 modules=78 webui_ship_files=840 webui_test_files=605
[PASS] A_ghost_declared: 0（与基线一致）
[FAIL] B_implemented_no_shipped_consumer: 0 -> 9 新增 9 项
[FAIL] D_orphan_rust_modules: 3 -> 4 新增 1 项
        + harness_evo
AUDIT_NAME=wiring FAIL
AUDIT_WIRING_EXIT=1
```

`SUPPORTED_METHODS` 两种解析口径的现场对账：

```text
WEBSITE_SCOPE=512 WIRING_SCOPE=511
ONLY_WEBSITE=['sandbox.path.create-directory']
ONLY_WIRING=[]
```

官网采用完整唯一声明数 512；接线审计的 511 正则口径不含带连字符的方法名。未改任何脚本。

### E9 · 14 项架构守卫

命令（`webui/`）：

```bash
npm run check:architecture
```

原始输出节选（`webui-architecture.log`）：

```text
Architecture guard passed.
Chat security guard passed.
WebUI color guard passed (12 theme(s) contrast-checked).
WebUI motion guard passed.
WebUI radius guard passed.
Theme contract check passed (12 value theme(s) satisfy 29 required roles).
Theme scope guard passed.
Cross-surface accent guard passed.
[check-i18n] OK — zh-Hans, ja, fr, de, es at full key parity with en, no English leakage
[check-channel-catalog-i18n] OK — 8 channel types covered in 6 locales
[check-rpc-contract] OK — SUPPORTED_METHODS 512 条声明全部有实现（幽灵声明 0 条）
WebUI index injection contract passed.
Status kind guard passed: 34 backend kinds == 34 frontend consumers.
WEBUI_ARCHITECTURE_EXIT=0
```

### E10 · CLI 漂移

命令：

```bash
python scripts/check-doc-cli-drift.py
```

原始输出：

```text
OK: 21 routes consistent across argv.rs, program.rs and the authoritative tables.
16 top-level + 25 nested documented CLI tokens all resolve to real CLI code (24 docs scanned).
registered routes = ['browser', 'cache', 'capabilities', 'chat', 'deploy', 'dispatch', 'doctor', 'exec', 'export-diagnostics', 'games', 'gateway', 'goal', 'ledger', 'mcp', 'model', 'sandbox', 'serve', 'session', 'skills', 'subagent', 'team']
CLI_DRIFT_FINAL_EXIT=0
```

键位实现依据：`core/src/tui/workbench/state.rs` 的 Ctrl+C → `UiEffect::Quit`、Tab → `OpenCommandPalette`、Esc 关闭浮层；`core/src/tui/workbench/command.rs` 的 `/help` 将 `help_open = true`。

### E11 · 分册规模与旧锚点

命令：

```bash
python scripts/check-doc-size.py
```

原始输出节选：

```text
[PASS] volume-size docs/agents/02-build-and-test.md bytes=26838 limit=32768
[PASS] volume-size docs/agents/04-gotchas.md bytes=4790 limit=32768
[PASS] volume-size docs/agents/gotchas/01-toolchain-and-environment.md bytes=14165 limit=32768
[PASS] volume-size docs/agents/gotchas/02-test-isolation-and-gate-coverage.md bytes=24611 limit=32768
[PASS] volume-size docs/agents/gotchas/03-dual-engine-and-approval.md bytes=20482 limit=32768
[PASS] volume-size docs/agents/gotchas/04-gateway-sidecar-and-engine-semantics.md bytes=25704 limit=32768
[PASS] volume-size docs/agents/gotchas/05-release-hygiene-and-delivery.md bytes=26535 limit=32768
[PASS] volume-size docs/agents/gotchas/06-frontend-and-doc-claims.md bytes=22788 limit=32768
[PASS] volume-size ALL 12 agent handbook files within 32 KiB
RESULT DOC_SIZE_GATE_OK
DOC_SIZE_FINAL_EXIT=0
```

拆分前标题由 `git show 0716efd^:docs/agents/04-gotchas.md` 确认为 `## 4. 已知坑（gotchas）`，故保留显式锚点 `4-已知坑gotchas`。

### E12 · 文档链接

```bash
python scripts/check-doc-links.py
```

```text
[PASS] 1077 relative links across 303 first-party docs all resolve
FINAL_DOC_LINKS_EXIT=0
```

### E13 · 四份 core/webui 基线对账

```bash
python scripts/check-test-baselines.py --core-log E:\agent-work\doc-claims-reconciliation\core-lib.log --webui-log E:\agent-work\doc-claims-reconciliation\webui-unit.log
```

```text
[PASS] documented baselines match fresh measurements: core=5594/7/34; webui=5700/10 in 605 files; gate=43
FINAL_TEST_BASELINES_EXIT=0
```

### E14 · 官网硬事实

首次执行 `python scripts/check-website-claims.py` 报 22 处漂移：

```text
rust_lines: 302,625 -> 410,259（当次实测）
rust_files: 593 -> 690
fe_lines: 357,192 -> 400,869
fe_files: 1,287 -> 1,445
py_lines: 463,984 -> 465,042
py_files: 1,018 -> 1,019
tool_modules: 32 -> 37
views: 50 -> 53
core_dirs: 65 -> 72
rpc_methods: 489 -> 512
cjk_lines: 380 -> 46
cli_routes: 20 -> 21
gate_checks: 28 / 38 / 26 -> 43
WEBSITE_CLAIMS_PRE_EXIT=1
```

并行代码写入期间行数持续变化。中间曾取得一次全量 PASS，但后续复验又出现漂移；不能把那次 PASS 当最终状态。最后一次校验原文：

```text
[FAIL] 官网硬事实对账 1 处漂移：
   - fe_lines: website/field-notes.html 宣称 401,649 · 实测 401,714
WEBSITE_CLAIMS_SNAPSHOT_EXIT=1
```

页面随后采用最后一次实测快照 **401,714**，并明确注明「并行写入中的后续实时值无法持续证实」，不再追逐复跑。其余最后实测指标为：Rust 411,264 行 / 691 文件、前端 1,450 文件、Python 465,110 行 / 1,019 文件、技能文档 1,631、工具模块 37、视图 53、内核模块 72、RPC 512、CLI 21、守卫 14、语言 6、版本同步 15 处、门禁 43、core 5,594、webui 5,700、56 BPM、CJK 46 行。官网最终校验不是全绿，唯一剩余项是并行写入导致的 `fe_lines` 实时漂移。

### E15 · 空白与链接检查

```bash
git diff --check -- README.md README.zh-Hans.md AGENTS.md docs website
```

```text
FINAL_DOC_DIFF_CHECK_EXIT=0
```

### E16 · 裸 pytest 收集

先执行 `python scripts/check-pyengine-collection.py`，得到：

```text
[FAIL] 1 collection error(s) in pyengine/tests
       tests/test_scheduler/test_audit_regressions.py
         -> (no exception line found)
PYENGINE_COLLECTION_EXIT=1
```

为取得脚本未打印的总数与真实异常，在 `pyengine/` 直接执行：

```bash
python -m pytest tests --collect-only -q --continue-on-collection-errors -p no:cacheprovider
```

原始输出（`pyengine-collect-direct.log`）：

```text
ERROR collecting tests/test_scheduler/test_audit_regressions.py
import file mismatch:
imported module 'test_audit_regressions' has this __file__ attribute:
  D:\Downloads\Marguerite\pyengine\tests\test_memory\test_audit_regressions.py
which is not the same as the test file we want to collect:
  D:\Downloads\Marguerite\pyengine\tests\test_scheduler\test_audit_regressions.py
HINT: remove __pycache__ / .pyc files and/or use a unique basename for your test file modules
ERROR tests/test_scheduler/test_audit_regressions.py
20609 tests collected, 1 error in 31.51s
PYENGINE_COLLECT_DIRECT_EXIT=1
```

未删除缓存、未改测试名，也未用绕过方式制造干净收集。

## 二、逐处改动台账

依据列引用上面的命令与原始输出。未改历史事故复盘中的当时计数，只改当前面向读者的基线、能力数字与描述。

### A. README.md

| 位置 | 原文 | 改成 | 依据 |
|---|---|---|---|
| Tests 徽章 | 4720 passing，last green 2026-11-01 | 5594 passing / 7 failed，2026-11-06 | E1 |
| 顶部三条状态 | 旧验证项、34 项未验证、core 38 / webui 55 等旧红项 | 本轮验证项、43 项/Clippy/e2e/网关等未验证项、core 7 / webui 10 / pyengine unit 1 / 契约族 12 / 收集 1 / wiring 红项 | E1、E2、E3、E4、E5、E6、E8、E9、E10、E11、E16 |
| CLI 能力表与 `--help` 注释 | 20 subcommands | 21 subcommands | E10 |
| 2026 开发史 | 2026-11-01 28/28、当前 38 项 | 当前 43 项，本轮未完整清洁复跑，不宣称全绿 | E7 |
| Quality gates 总述 | 38 项、28/28 历史全绿、core 旧编译阻断 | 43 项及本轮分层真实结果，无当前全绿断言 | E1、E2、E7、E8 |
| core 行 | 4720/0/25 | 5594/7/34，2026-11-06 | E1 |
| webui 行 | 5505/55，575 files，52 超时 + 3 断言 | 5700/10，605 files，5712 tests，2 skipped，文件级 596/7/2 | E2 |
| pyengine unit 行 | 823/0/7 | 834/1/7，15.02s | E3 |
| pyengine gateway 行 | 2956/0/11 | 55% 后无汇总，本轮无法证实 | E4 |
| pyengine 契约族行 | 4387/0/390 | 4445/12/391，六目录分别实测 | E5 |
| 裸收集与说明段 | 20668/0；把「收集干净」作为前提 | 20609/1；明确有收集总数不等于无错误或全绿 | E16 |
| Clippy 行 | zero warnings | 本轮未复跑，无法证实 | 未执行该命令，降级措辞 |
| 架构守卫行 | 14 项全绿（无本轮日期） | 14 项全绿，2026-11-06，exit 0 | E9 |
| workbench 三处 | 71 offline tests | 73 offline tests | E6 |
| 侧车说明段 | unit 823 passing、gateway 2956 passing | unit 834/1；gateway 本轮无汇总、无法证实 | E3、E4 |

### B. README.zh-Hans.md

| 位置 | 原文 | 改成 | 依据 |
|---|---|---|---|
| Tests 徽章 | 4720 passing，last green 2026-11-01 | 5594 passing / 7 failed，2026-11-06 | E1 |
| 顶部三条状态 | 旧验证项、34 项未验证、core 38 / webui 55 等旧红项 | 与英文一致的本轮验证、未验证与红项 | E1、E2、E3、E4、E5、E6、E8、E9、E10、E11、E16 |
| CLI 能力表与 `--help` 注释 | 20 个子命令 | 21 个子命令 | E10 |
| 2026 开发史 | 2026-11-01 28/28、当前 38 项 | 当前 43 项，不宣称全绿 | E7 |
| 质量门禁总述 | 38 项、28/28 历史全绿、core 旧编译阻断 | 43 项及本轮真实分层结果，无当前全绿断言 | E1、E2、E7、E8 |
| core 行 | 4720/0/25 | 5594/7/34，2026-11-06 | E1 |
| webui 行 | 5505/55，575 个文件，52 超时 + 3 断言 | 5700/10，605 个文件，5712 条，2 skipped，文件级 596/7/2 | E2 |
| pyengine unit 行 | 823/0/7 | 834/1/7，15.02s | E3 |
| pyengine gateway 行 | 2956/0/11 | 55% 后无汇总，本轮无法证实 | E4 |
| pyengine 契约族行 | 4387/0/390 | 4445/12/391，六目录分别实测 | E5 |
| 裸收集与说明段 | 20668/0；把「收集干净」作为前提 | 20609/1；明确有收集总数不等于无错误或全绿 | E16 |
| Clippy 行 | 零告警 | 本轮未复跑，无法证实 | 未执行该命令，降级措辞 |
| 架构守卫行 | 14 项全绿（无本轮日期） | 14 项全绿，2026-11-06，exit 0 | E9 |
| workbench 三处 | 71 个离线用例 | 73 个离线用例 | E6 |
| 侧车说明段 | unit 821 通过、gateway 2956 通过 | unit 834/1；gateway 本轮无法证实 | E3、E4 |

### C. AGENTS.md 与 docs/agents

| 位置 | 原文 | 改成 | 依据 |
|---|---|---|---|
| AGENTS.md `--all` | 当前调度 38 项 | 当前调度 43 项，注明实测命令 | E7 |
| AGENTS.md workbench 当前说明两处 | 71 个离线用例 | 73 个离线用例；R28 历史句保留 | E6 |
| 02-build-and-test.md 架构命令注释 | 13 项，缺 status-event-kinds | 14 项，补 status-event-kinds | E9 |
| 02-build-and-test.md webui 命令注释 | 5505/55/575 files | 5700/10/605 files，5712 tests，2 skipped，文件级 596/7/2 | E2 |
| 02-build-and-test.md dispatch | 38 项 | 43 项 | E7 |
| 02-build-and-test.md 当前基线 | core 4720/0/25、webui 5505/55、pyengine 旧值、历史全绿段 | core 5594/7/34、webui 5700/10、unit 834/1、gateway 无法证实、契约族 4445/12/391 | E1、E2、E3、E4、E5、E7 |
| 02-build-and-test.md 契约族不一致记录 | 4446/0/390 与 README 4387/0/390 并存，未重跑 | 六目录实测合计 4445/12/391，统一当前口径 | E5 |
| 02-build-and-test.md web e2e | 旧 7/11/83 作为当前结果 | 本轮未复测，当前计数无法证实；棘轮基线值未改 | 未执行 e2e，降级措辞 |
| 02-build-and-test.md workbench | 71 个离线用例 | 73 个离线用例 | E6 |
| 04-gotchas.md | 索引标题使旧自动锚点失效 | 增加显式 `4-已知坑gotchas` 锚点，保留新索引锚点 | E11；拆分前标题证据 |

### D. docs/cli-reference.md

| 位置 | 原文 | 改成 | 依据 |
|---|---|---|---|
| §1 概览 | 双原生 egui 桌面、无 Web 端、离线回显 | CLI / ratatui TUI / Tauri 桌面 / Vue3 Web 控制台四入口，回环托管，本地离线编排 | AGENTS.md 仓库结构与当前 `webui/`、`gui/` 事实 |
| §6 常用交互 | Ctrl+C 中断、离线回显 | Ctrl+C 退出、本地离线编排 | E10 键位实现 |
| §6 帮助 | `?` 帮助（如已实现） | `/help` 打开帮助，Tab 命令面板，Esc 关闭浮层 | E10 键位实现 |
| 页脚 | 不引入任何 Web GUI | Tauri 壳加载回环 Vue 控制台，共用核心 | AGENTS.md 与 E10 所在当前实现 |

### E. website

| 位置 | 原文 | 改成 | 依据 |
|---|---|---|---|
| index.html 页脚 | CLI 20、RPC 489 | CLI 21、RPC 512 | E8、E10 |
| index.html 证据快照日期 | 2026-10-31 | 2026-11-06 | 本轮对账日期 |
| index.en.html CLI | Twenty routes | Twenty-one routes | E10 |
| index.en.html 门禁 | 26 release gates | 43 release gates | E7 |
| index.en.html RPC | 470 RPC methods | 512 RPC methods，0 phantom | E8、E9 |
| field-notes.html 开发史 | 28/28、38 项 | 43 项，本轮未完整清洁复跑，不宣称全绿 | E7 |
| field-notes.html Rust | 302,625 行 / 593 文件 | 411,264 行 / 691 文件 | E14 |
| field-notes.html 前端 | 357,192 行 / 1,287 文件 | 401,714 行 / 1,450 文件，注明并行写入快照边界 | E14 |
| field-notes.html Python | 463,984 行 / 1,018 文件 | 465,110 行 / 1,019 文件 | E14 |
| field-notes.html 工具模块 | 32 | 37 | E14 |
| field-notes.html 数据日期 | 2026-10-31 | 2026-11-06 | 本轮对账日期 |
| docs.html CLI 区 | 二十条路由、20 个子命令、routes:20，缺 ledger | 二十一条路由、21 个子命令、routes:21，补 ledger | E10 |
| docs.html 机制卡 | 28 项门禁、RPC 489 | 43 项门禁、RPC 512 | E7、E8 |
| docs.html 网关卡 | RPC 489 | RPC 512 | E8 |
| docs.html 数据卡 | views 50、core modules 65、RPC 489 | views 53、core modules 72、RPC 512 | E14 |
| docs.html 架构守卫 | 十三道、13 个条目 | 十四道，补状态事件 kind 契约 | E9 |
| docs.html CJK 棘轮描述 | 当前 380 行 | 当前 46 行（仅文档描述，未改基线文件） | E14 |
| docs.html 可复核卡 | 28 项发版门禁 | 43 项发版门禁 | E7 |
| docs.html 测试数据卡 | core 4720/0、webui 5505/55、gate 38、CLI 20 | core 5594/7/34、webui 5700/10/2 skipped、gate 43、CLI 21 | E1、E2、E7、E10 |
| docs.html 门禁终端 | 旧 PASS / 28/28 全绿输出 | 标明分层实测、core/webui/unit/契约族/收集红项、gateway 无法证实、Clippy 未跑、workbench 73、无全绿断言 | E1、E2、E3、E4、E5、E6、E7、E16 |
| docs.html 门禁注释 | 2026-11-01 28/28 与 2026-11-03 旧值 | 2026-11-06 本轮范围与真实红项 | E1、E2、E7、E8 |

## 三、未能证实、只能降级措辞

- 完整 43 项 `verify.sh --clean --all` 未运行：没有当前全绿结论。
- 官网前端行数在并行会话写入中连续变化：最后实测快照为 401,714，后续实时值无法稳定证实；最终官网校验保留 1 处 FAIL，不拿中间一次 PASS 冒充最终全绿。
- `tests/test_gateway` 在 55% 后无 pytest 汇总：当前计数无法证实。
- Clippy、web e2e、真实安装包构建未在本轮复跑：不保留当前通过宣称。
- `check-readme-claims.py` 在移除 N/N 后以 exit 2 / SKIP 报无 `gate_total`；不补假全绿迎合检查。
- `scripts/verify.sh` 的 workbench 检查名与 `workbench/README.md` 仍有 71 字样；它们属于只读范围，本任务不改，当前实测为 73。
- `docs/cli-reference.md` 版头仍有 v0.1.5 的历史版本作用域；硬规矩要求不改版本号，本任务未触碰，未把它写成已与当前版本一致。
- core 7、webui 10、pyengine unit 1、契约族 12、裸收集 1 与接线审计红项只登记，不在文档任务中修代码。

## 四、最终复验结果

- [x] 契约族六目录全部有独立汇总并现算总计：4445/12/391。
- [x] 裸 pytest 收集数实测并同步两份 README：20609 collected / 1 error。
- [x] `check-website-claims.py` 已复验并如实登记：最终 exit 1，仅 `fe_lines` 因并行写入从 401,649 变为 401,714；页面采用最后实测快照，实时值无法稳定证实，其余指标对齐。
- [x] `check-test-baselines.py`、`check-doc-cli-drift.py`、`check-doc-size.py`、`check-doc-links.py`、`git diff --check` 均为 exit 0；`check-readme-claims.py` 为 exit 2 / SKIP，原因见 E7，不计入通过。
- [x] `C:\Program Files\Git\bin\bash.exe scripts/assert-deliverables.sh docs/audit/2026-11-06-doc-claims-reconciliation.md` 返回 `ASSERT_DELIVERABLES_GIT_BASH_EXIT=0`；初次因 PowerShell 找不到 `bash` 而未执行，未计为通过。
