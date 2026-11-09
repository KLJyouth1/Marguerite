# 2026-11-06 常设监理报告（只读）

> 主快照：2026-11-06 23:33:59 +08:00；首次快照：23:00:27。HEAD 为 `2bcb415d8c439566e8b9452a3d79ba24ddf70cf7`。
>
> 唯一写入：本报告。未修改、暂存、提交、回滚或删除任何既有文件；未运行 `cargo build/test/clippy`、`npm install/run build` 或其他构建测试。
>
> 本次额外执行的只读检查：`check-commit-consistency.py`、updater 探针签名验证、Windows Authenticode 读取、DNS/磁盘查询、Git 索引核对与 `package_app.cmd` 字节统计。静态发现不等于运行时复现；当前整树编译与测试均为**未验证**。

## 0. 结论先行

**当前不可发布，也不存在可采信的当前全绿证据。** 最近的 `verify.sh --clean --all` 在硬编码门禁即停止，未进入构建测试；internal 两个安装包缺 updater 与 Authenticode 签名，public 交付目录为空；`mg.gxggm.com` 仍 NXDOMAIN。与此同时，计划执行存在“永久 running / 成功三态分裂”、提交一致性审计存在 intent-to-add 盲区、多租户与 Harness 两条新线仍在施工中。

工作树是移动靶：

- 23:00：685 个 status 条目；工作树 diff 618 文件、+17658/-4589；2 个真实暂存新增。
- 23:33：723 个 status 条目；工作树 diff 647 文件、+19618/-4764；展开后未跟踪文件 1223 个；实际暂存仍只有 `scripts/webui_e2e_summary.py` 与 `scripts/test_webui_e2e_summary.py`。
- `git status` 会折叠未跟踪目录，因此 status 条目数不能当成文件数。报告中的行号与缺口以各条注明快照为准；多租户文件在审计期间持续出现，已按最后读取状态更新。

## 1. A：改动面清单

23:00 的已跟踪工作树 diff 分布为：`webui` 209、`core` 147、`pyengine` 133、`scripts` 88、`gui` 12、`docs` 9、`website` 6、`installer` 4、`.github` 2，另有根文档、`server`、`tui` 等。下表按任务线归并，不把目录名当成完成证明。

| 文件 / 文件组 | 所属线 | 当前状态 | 证据 |
|---|---|---|---|
| `core/src/plan/{mod,runner,checkpoint}.rs`、`core/src/gateway/methods.rs` | DAG、并行执行、续跑与终态 | **施工中，存在 P0 终态缺陷** | `runner.rs:1495-1497,2563-2594`；`methods.rs:1650-1677` |
| `core/src/harness/{decision_guard,quality_gate}.rs`、`harness/mod.rs` | HarnessMM、质量守恒 | **未接生产；两文件不在 HEAD** | `harness/mod.rs:18,27`；索引为空 blob；`decision_guard.rs:189-229` 无生产调用 |
| `core/src/agent/{store,worktree,trellis,stream_loop,subagent,team}.rs` | 主智能体、worktree、审批与持久化 | 多组修复并存；当前编译未验证 | `worktree.rs:671` 已为 `})()`；`docs/audit/2026-11-06-manual-sweep-core.md:27-36` |
| `core/src/memory/**` | 记忆召回、写盘与隔离 | 棘轮有新近通过证据，其他修复未形成当前全绿 | `E:\agent-work\doc-claims-reconciliation\core-lib.log:3088` 为棘轮 ok；同日志 7 条其他失败 |
| `core/src/gateway/**` | 网关假成功、插件、市场、RPC | 审查与修复未收口 | `manual-sweep-gateway-tui.md:21-29,50-77` |
| `core/src/{model,tools,orchestration,context,persistence,sandbox}/**` | 主智能体与工具可靠性 | 多线并行修改；当前全树结果未验证 | 23:33 diff 汇总；`manual-sweep-core.md:75-96` |
| `gui/src-tauri/src/{lib,licensing,recovery}.rs` | 桌面更新、回滚、许可 | 回滚仍有半事务 | `lib.rs:4120-4137,4144-4158` |
| `webui/vite.config.ts` | 前端构建产物 | **返回值契约写错** | `vite.config.ts:26-28,102-104`；Vite `index.d.ts:2841-2848` |
| `webui/src/**` | 聊天、设置、桌宠、更新与错误反馈 | 审查进行中；多条 fail-open / 死控件 | `manual-sweep-gui.md:17-41`；本报告 §2、§5 |
| `webui/e2e/**`、`scripts/{webui_e2e_summary,test_webui_e2e_summary}.py` | E2E 三态与覆盖 | 两汇总脚本已真实暂存；当前 E2E 未复测 | `git diff --cached`；`backlog-triage.md:159-167` |
| `tui/src/main.rs` | TUI 配置与 legacy flag | 仅小范围修正；包内 0 行为测试 | `manual-sweep-gateway-tui.md:31-48` |
| `pyengine/src/**`、`pyengine/tests/**` | 侧车、沙箱、技能、CLI 与静默失败 | 大量修复；覆盖和最新契约测试未收口 | `manual-sweep-buildchain.md:13-23,163-167`；`doc-claims-reconciliation.md:105-122,327-359` |
| `scripts/**`、`installer/**`、`.github/**` | 门禁、安装器、CI | 多数为加固；仍有执行入口和编码缺口 | `manual-sweep-buildchain.md:35-43`；`installer/build.ps1:72-80` |
| `server/app/multitenant/**`、`server/tests/multitenant/**` | 登录、支付、配额、多租户 | **持续施工中，尚未挂载主应用** | `server/app/main.py:438-440` 只挂旧 router；`api.py:17` 另有新 router |
| `docs/design/{multitenant*,harnessmm*}`、`docs/design/multitenant-v1.sql` | 两套多租户/Harness 设计 | **权威模型冲突，待主控裁决** | `multitenant-design-convergence.md:30-59,68-73` |
| `bench/harnessmm/**` | EDG 原型与双臂评测 | 有真实报告；目标未达成 | `results/replay-20261106/summary.json:77-102`；`results/smoke-20261106-a/report.md:29-52` |
| `README*.md`、`AGENTS.md`、`docs/agents/**`、`website/**` | 对外事实与测试基线 | 对账进行中；部分报告改动尚未落到当前文件 | `doc-claims-reconciliation.md:365-417` 对照当前 `README.md:401-406`、`02-build-and-test.md:49-50` |
| `D:\build-snap\2bcb415` | 0.2.22 打包快照 | HEAD 正确；仅见未跟踪 `licenses/` | 快照 `git status/log` |
| `D:\deliverables\0.2.22` | 安装包与构建日志 | internal 两包在、无 `.sig`；public 空 | `logs/internal-build-2.log:551-557`；目录清单 |
| `D:\agent-work` | 隔离修复工作区 | **不存在** | 23:03 与最终 `Test-Path` 均为 False |

## 2. B：缺口清单（P0 / P1 / P2）

### P0：发版阻断、数据/终态完整性或可直接证明的假成功

| 编号 | 缺口与判据 | 文件 + 行号证据 |
|---|---|---|
| P0-1 | **权威全量门禁没有走到测试。** 21:46 `--clean --all` 因 3 个新增硬编码命中停止，退出 1；不得沿用更早全绿。 | `artifacts/2026-11-06-verify-clean-all-r3.log:91-100`：`trellis.rs`、`collab.rs`、`ops_dispatch.rs`，`VERIFY_CLEAN_ALL_EXIT=1` |
| P0-2 | **提交一致性 PASS 不能证明 fresh checkout 自洽。** 两个 Harness 文件不在 HEAD，也不在实际暂存内容中；索引仅 intent-to-add 空 blob `e69de29`。本次只读审计却返回 0、`referenced_untracked=0`。 | `scripts/check-commit-consistency.py:291-296` 只使用 `git ls-files`；`harness/mod.rs:18,27` 已引用两模块；23:33 `git ls-files --stage` 与 `git ls-tree HEAD` 对账 |
| P0-3 | **缺失修订会永久留下 running；在线并行 RPC 又先报 `executed:true`。** 修订缺失在统一收尾前直接 `bail!`；依赖预检/空波次错误只在后台 warning，新 `include_dependencies` 在线不可达。 | `plan/runner.rs:1495-1497,1991-2006,2563-2594`；`gateway/methods.rs:1623-1677`；`plan/mod.rs:3641-3645` 只有离线模拟读取该参数 |
| P0-4 | **完成门禁后出现三套终态。** PlanRun、长时任务、checkpoint 与事件先按成功结算，门禁失败时只改长时任务为 failed，没有降级 PlanRun/checkpoint 或重发终态。 | `plan/runner.rs:1244-1288` 先结算；`:1304-1408` 后门禁；`:1410-1418` 只补 `g.fail` |
| P0-5 | **当前安装包不具备可信更新链。** internal MSI/NSIS 虽生成，updater 签名失败且交付目录无 `.sig`；找到的私钥与公钥 key id 相同，但本次探针 `MAIN_SIG_VALID=False`、`GLOBAL_SIG_VALID=False`；两包 Authenticode 均 `NotSigned`；public 目录为空。 | `D:\deliverables\0.2.22\logs\internal-build-2.log:551-557`；`logs\verify_probe_signature.py:26-35` 及本次输出；两安装包路径与本次 `Get-AuthenticodeSignature` 输出 |
| P0-6 | **当前没有可称为“全树只剩 N 条确定红”的稳定基线。** 两份近时独立实测分别得到 core 7/8、WebUI 10/9，且失败集合不完全相同；当前树又已继续变化。 | `doc-claims-reconciliation.md:19-56`；`backlog-triage.md:25-66`；详见 §3.2 |

### P1：高优先级功能、接线、部署与验证缺口

| 编号 | 缺口与判据 | 文件 + 行号证据 |
|---|---|---|
| P1-1 | **多租户仍在半截施工。** 最后读取时 `api/auth/payments/quota/resources/db` 已出现，但主应用未挂载新 router；真实支付仅 sandbox，非 sandbox 直接 501。两套租户与配额权威模型也未裁决。 | `server/app/main.py:438-440`；`server/app/multitenant/api.py:1-17`；`payments.py:66-83`；`multitenant-design-convergence.md:45-73` |
| P1-2 | **Harness 守卫未接生产，且契约自身有意图校验缺口。** `GuardSpec` 有 `intent_fingerprint`，`Receipt` 无当前意图，`verify_guard` 不比较它却返回 `ExactHit`。 | `decision_guard.rs:127-160,187-229`；全仓调用仅自身测试 |
| P1-3 | **质量守恒允许净节省为 0。** `net_saved()` 未进入裁决；`rho=100%` 且验证开销等于全部节省时仍可为 `VerifiedReuse`。模块还用 `#![allow(dead_code)]` 掩盖未接线状态。 | `quality_gate.rs:1,205-220,252-276` |
| P1-4 | **HarnessMM 实测未达标。** live 一题双臂均失败、质量下降；replay 是合成 usage，`run_valid=false`、`goal_attained=false`，不能与论文 87.93% 直接比较。 | `bench/harnessmm/results/smoke-20261106-a/report.md:29-52,66-74`；`results/replay-20261106/summary.json:77-102` |
| P1-5 | **桌面回滚半事务可能形成双实例。** 旧进程先启动，pending 后归档；归档失败时当前进程不退出。 | `gui/src-tauri/src/lib.rs:4110-4137,4142-4158` |
| P1-6 | **Vite 非字体资产会被无差别内联。** 回调返回 `4096` 而不是 boolean/undefined，违背“保留 4 KiB 默认策略”的注释和 Vite 类型契约。 | `webui/vite.config.ts:26-28,102-104`；`webui/node_modules/vite/dist/node/index.d.ts:2841-2848` |
| P1-7 | **前端仍有多条失败不可见 / fail-open。** ① MetaSkill 墓碑读取失败返回空集并继续恢复；② 任务球先清已读再 fire-and-forget 开窗；③ 首次引导隐藏具体错误且“开始使用”可能不关闭；④ 记忆 undo preview 丢弃失败仍清场。 | `metaDiscardOutbox.ts:96-104` + `ChatView.vue:3435-3457`；`TaskOverlayView.vue:183-185,233-249` + `task_ball.rs:551-581`；`OnboardingOverlay.vue:80-84,227-249,258-264,434-448`；`SettingsMemoryPanel.vue:673-701` |
| P1-8 | **异步生命周期仍有缺口。** 侧聊天自动换会话会重置 generation，导致 abort 失败必然被陈旧代判断吞掉；更新弹窗的异步 listen rejection 在下载期没有错误路径。 | `useSideChatSession.ts:173-196,415-451`；`UpdateDialog.vue:164-187,258-294` |
| P1-9 | **CI 不执行提交一致性与门禁覆盖审计。** 本机 `verify.sh` 已接线，但 CI 没有调用两脚本，也没有 `--fast/--core/--all`；CI 可在未执行这两项时变绿。 | `scripts/verify.sh:1333-1344,1360-1368,1429-1443`；`.github/workflows/ci.yml:54-107,400-409,446-447`；全 workflow 对两脚本名零命中 |
| P1-10 | **新增质量门禁和大量 Python 回归没有执行入口。** `check_quality_gate.py`、`verify_multitenant_ddl.py` 未接入 verify/CI；后者与下划线命名也不被 `check-*` 覆盖器识别。`test_memory/test_scheduler/test_skills` 等不在 pyengine 门禁集合，生产源码树中的 `test_manual_audit_regressions.py` 连 `testpaths` 都不覆盖。 | `scripts/check-gate-coverage.py:19`；`scripts/verify.sh:975-982,1004-1012,1035-1053`；`pyengine/pyproject.toml:154-155`；`pyengine/src/opensquilla/cli/test_manual_audit_regressions.py:1-28` |
| P1-11 | **路由产物清单在 fresh checkout 会缺实现并跳过测试。** 实现脚本仍未跟踪，conftest 将缺文件列为跳过条件。 | `pyengine/tests/test_ci/test_router_artifact_manifest.py:7-8,22-37`；`pyengine/tests/conftest.py:497-506`；`git status` 为 `?? pyengine/scripts/update_router_artifact_manifest.py` |
| P1-12 | **官网检查仍有漏检面。** 数字/版本已扩展到多页，但 `docs.html` 的 `data-proof="tools"` 不在逐卡清单；路径存在性与源码仓库外链仍只扫描 `index.html`。 | `website/docs.html:787-792`；`scripts/check-website-claims.py:312-321,464-489` |
| P1-13 | **新设计文档引入 fresh clone 必失效的 artifacts 链接。** 本地链接检查可过，但目标 Markdown 被 `.gitignore` 排除且未跟踪。 | `docs/design/2026-11-06-decision-reuse-refactor.md:4`；`.gitignore:292-300`；`AGENTS.md:80-83` 的“当前 0 处引用”已不再成立 |
| P1-14 | **文档对账报告与当前文件仍未闭合。** 报告记录契约族新实测为 4445/12/391 并称已同步，但当前 README 仍是 4387/0/390，`02-build-and-test.md` 仍是 4446/0/390；裸收集另有 1 error。 | `doc-claims-reconciliation.md:105-122,327-359,365-417`；当前 `README.md:401-406`、`README.zh-Hans.md:361-363`、`02-build-and-test.md:49-50` |
| P1-15 | **打包脚本内容已损坏。** 本次字节核验 `U_FFFD_COUNT=1800`、`CJK_COUNT=7`、`CRLF_COUNT=217`；批处理可解析不代表中文与注释内容完好。 | `scripts/package_app.cmd`；本次只读字节统计；同类登记见 `backlog-triage.md:167` |
| P1-16 | **线上部署未闭环。** 域名仍 NXDOMAIN；宝塔验收 8 项全部未勾选；SMTP、真实支付、Linux/nginx/SSL 均无生产证据。 | 本次 `Resolve-DnsName mg.gxggm.com`；`deploy/baota/DEPLOY.md:143-160` |
| P1-17 | **磁盘低于仓库预算。** 最终 C/D/E 可用为 25.54/54.82/132.52 GiB；C 低于 30 GiB 要求，且仍在下降。 | 本次 `Get-PSDrive`；`docs/agents/02-build-and-test.md:101-108` |
| P1-18 | **四路逐文件扫描均未完成。** core 仍有 428 个源码文件和 11 个集成测试文件未读；gateway 缺陷清单待汇总；WebUI src 已读 1023/1493；buildchain 的 pyengine 总覆盖仍在汇总。 | `manual-sweep-core.md:27-36`；`manual-sweep-gateway-tui.md:21-29,50-60`；`manual-sweep-gui.md:17-41`；`manual-sweep-buildchain.md:13-23,148-167` |

### P2：卫生与较低优先级覆盖缺口

1. **派生大文档仅被分类隔离，未做体积治理。** HEAD 中 `docs/执行稳定后任务.md` 为 2,637,018 B、`执行稳定后任务1.md` 为 2,042,199 B；`check-doc-size.py:26-30,167-181` 只约束 `docs/agents/**`。
2. **安装器新增 SelfTest 无标准执行入口。** `installer/build.ps1:72-80` 只构建与查文件，未调用 `--selftest`；verify/CI 同样未调用。
3. **E2E GREEN 覆盖与 backlog 常量分离。** `backlog-triage.md:159-163` 记录 GREEN 17/61、44 个未进 GREEN，`WEBUI_E2E_BACKLOG=18` 仍是手打常量；当前 E2E 结果未复测。

## 3. C：历史未解项逐条重新核实

### 3.1 `worktree.rs` 闭包、门禁脚本、CI 与派生文档

| 历史项 | 本次结论 | 证据 |
|---|---|---|
| `core/src/agent/worktree.rs:674` 附近闭包未调用 | **当前源码形态已修为立即调用 `})()`，编译未验证。** 原行号现约为 671。 | `core/src/agent/worktree.rs:670-674` |
| `check-website-claims` 只解析 `index.html` | **不再是全项单页，但也不是全站覆盖。** 主数字读取 index/field-notes/docs/index.en，版本另查 changelog；路径与源码外链仍只查 index，`tools` 卡漏检。 | `scripts/check-website-claims.py:271-305,410-418,464-489` |
| `check-commit-consistency.py` 零接线且未跟踪 | **该旧结论已解除：文件已跟踪，本机 fast/core/all 已接线。** 但 CI 未接线，并新增 intent-to-add 盲区，见 P0-2。 | `scripts/verify.sh:1333-1344`；本次静态审计 exit 0；`.github/workflows/ci.yml:54-107` |
| `ci.yml` silent-failure 引用未提交文件 | **已解除。** `check-silent-failures.mjs` 与 `silent-failures-baseline.json` 均存在且被 Git 跟踪。 | `ci.yml:240-246`；`git ls-files` 两路径均有结果 |
| `docs/` 超大派生文本 | **仍存在，且是 HEAD 已跟踪旧导出，不是本轮新增。** 已从 CLI 合同扫描隔离，未纳入体积治理。 | `git ls-tree -l HEAD`：2,637,018 B 与 2,042,199 B；`check-doc-size.py:26-30` |
| `mg.gxggm.com` | **仍 NXDOMAIN。** | 23:33 `Resolve-DnsName` 返回 `DNS name does not exist` |
| C/D/E 盘余量 | **25.54 / 54.82 / 132.52 GiB 可用。** 初次为 25.81/55.34/137.13，审计期间继续下降。 | 两次 `Get-PSDrive` 实测 |
| updater 私钥与两个 internal 包 | **背景结论得到一手确认。** 私钥探针双重签名验证均 False，两包 Authenticode 均 NotSigned，updater 签名亦缺。 | `verify_probe_signature.py:26-35` 本次输出；`internal-build-2.log:555-557`；本次 Authenticode 输出 |

### 3.2 最近测试红：只能给“已落盘实测”，不能冒充当前复测

**当前确定性红总数无法核实。** 本次被禁止跑测试，且最近 `--clean --all` 未进入测试。以下是最近可找到的原始证据：

- `E:\agent-work\doc-claims-reconciliation\core-lib.log`（22:16:27）：**5594 passed / 7 failed / 34 ignored**。7 条为：
  1. `doctor::tests::doctor_status_rpc_probe_param_flows_to_model_api_item`
  2. `gateway::capability_scan::tests::mixed_case_rules_still_match_lowercased_source`
  3. `gateway::models::tests::profiles_set_active_mirrors_config_and_publishes_wire_api`
  4. `gateway::sidecar_proxy::tests::router_allows_capability_preview_without_gateway_token`
  5. `plan::runner::tests::missing_revision_settles_started_run_as_failed`
  6. `sandbox::policy_store::tests::policy_get_reports_default_materialization_failure`
  7. `tools::computer_use::pilot::tests::scale_contract_promises_direct_pixels_only_when_equal`
- 同目录 `webui-unit.log`（22:27:02）：**5700 passed / 10 failed / 2 skipped**。其中 7 条断言失败、3 条 15 秒超时：
  1. `primaryRail.test.ts` route-record count
  2. `ChannelsView.test.ts` configured channels cards（超时）
  3. `workbench/runtime.test.ts` same-id reopen epoch detach
  4. `ChatComposer.workspace.test.ts` project chooser permission
  5–7. `TurnChangeSummary.test.ts` 三条：统计/canRevert、两段撤销、部分失败提示
  8. `SetupProviderCredentialCard.test.ts` tablet layout media query
  9–10. `SettingsDialog.dataMaintenance.test.ts` 两条焦点用例（均超时）
- `backlog-triage.md:29-66` 的另一组近时实测为 **core 5595/8/34、WebUI 5699/9/2**。core 多出 `plan::tests::parallel_explicit_unknown_step_is_not_a_silent_success`；WebUI 的具体集合也与上面不完全相同。这说明并发施工期间不能把某一组数字命名为“当前确定性全集”。
- `pyengine-unit.log`（22:33:21）：**834 passed / 1 failed / 7 skipped**；失败为 `tests/unit/cli/tui/test_slash_adapters.py::test_standalone_save_falls_back_to_memory_when_durable_read_fails`。
- `doc-claims-reconciliation.md:105-122`：契约族为 **4445 passed / 12 failed / 391 skipped**；`test_tools` 的 10 条均在 `test_workspace_write_deny_effects.py`，`test_recovery` 另有两条。裸收集在 `:327-359` 为 **20609 collected / 1 error**，根因是不同目录同名 `test_audit_regressions.py` 导致 import mismatch。
- pyengine `tests/test_gateway` 日志停在 55%，无 pytest 汇总；web e2e 本轮未复测。两者都只能标 **UNVERIFIED**。

## 4. D：用户任务真实状态分组

口径：排除“简历升级”“UU 远程”。**正在动**只表示当日有实现/测试/报告活动，不表示可发布；**可归档**只表示原小子交付有证据，绝不表示当前整树全绿。实时会话内部状态不可直接读取，活跃判断来自当日 topics、文件、mtime 与日志交叉核对。

### 4.1 真正在动的（27 条）

Marguerite 双版本打包；多租户后端：登录/支付/配额；打包链与脚本层逐文件排查；gui 桌面壳与前端逐文件排查；core 服务端逐文件排查；gateway 与 tui 逐文件排查（重开）；文档与官网宣称对账；HarnessMM 设计：EDG schema 与控制器；主智能体能力增强：现状、门禁与改造设计；网关假成功修复；假实现与假完成核查（账实核对）；持久化失败必须可见；生产接线审计；全量任务台账对账；收口：合并后重建与权威全量门禁；修 core 14 条失败；审批策略矩阵与并行审批；监理：质量与真实性复核；插件市场真实下载安装；回合变更清单与时间轴范围操作；安装与自更新端到端验证；服务商自定义置顶与连接验证；RPC 声明与界面入口对账；开关与配置诚实性；计划自愈与续跑；伪完成与静默失败清理；主控收口：台账 + 全量闸门。

代表证据：四路 `manual-sweep-*.md`；`docs/agent/2026-11-06-main-agent-capability-upgrade.md:1-29`；多租户 `server/app/multitenant/**` 持续落盘；`artifacts/2026-11-06-verify-clean-all-r3.log:91-100`；`doc-claims-reconciliation.md`；本报告 P0/P1。

### 4.2 已停滞、只完成前半或受外部条件阻塞的（40 条）

官网后台与授权：mg.gxggm.com 单源 + 签名凭证 + 宝塔包；Token 账本与 PTC 回执化；信任阶梯蓝图；长驻进程健康面；公开暴露面应急排查；升级兼容性审计；会话记录加载机制增强；沙箱抽象与工作区快照；回执卡零渲染根因；bot 一等实体与归属落地；左栏收敛与能力包框架；官网后端 + 宝塔一键部署包；官网价格与营销活动控制；官网重做 + 外观门禁；会话资产化：案例包模型与双向打通；Harness² 最小闭环；Harness² 落地方案；增长与生态；10 份未编译文件首次编译；会话挖掘与主智能体宪章；行为级对比：Marguerite vs 本机 DSH；调度投递腿；Trae 开源软件声明；对话式剪辑；独立调度与回合级断点续跑；复用优先前置检查；编排与可靠性接进 dispatch；合规能力释放方案；记忆层开关真实生效；能量预算与可逆降级；工具失败防线接线；右栏 tasks 轴接真实编排；日志噪音与连接抖动；三个确定性缺陷修复；速度与成本可见性；A1 中断恢复与收尾；主智能体可靠性引擎；A6 信息架构与命名；A2 移动端聊天页与 composer；Marguerite WebUI 监控与体验测试。

代表证据：`docs/audit/2026-11-04-task-ledger.md:18-28,31-41,44-63,68-111` 的 B/C 项；`long-running-health.md:9-11,49-59`；`public-exposure-incident.md:58-81`；`deploy/baota/DEPLOY.md:143-160`。这些旧结论未全部重新运行，故分组为“停滞/未闭环”，不是断言每条源码都原样未变。

### 4.3 已完成原小子交付、可归档的（38 条）

全清单分诊与波次计划；HarnessMM 设计：页面原型与评测脚本；HarnessMM 实测对标：跑赢 87.93%（**实验已完成，结论为未跑赢/未达成**）；启动预检 -shm 失败与无窗口取证；私有资产落地与服务端强制验证；断网等待与中断续跑；修复内测版启动拦截；升级预检闸门：备份验证 + 只读恢复模式；客户端双通道契约；口号守卫化；M3 编队可视化；自更新四条故障路径真实验证；远控威胁模型与协议；Harness 插件接口规范；后台面板范式调研；发版诚实线；案例包 CasePackage v1；33 条 core 单测失败隔离重跑；补丁痕迹审计与设计权威基线；稀疏能力路由与反坍缩；把口号补成守卫；对话页视觉与交互重做；GitHub 开源作品扫描与借鉴；聊天面逐像素审计与文案修复；四向侧栏设计与原型；记忆与类脑资料扫描；错误分类与重复消息深挖；聊天导出全量读取与缺口对账；A5 Boot 首启跳过；1024×550 外壳逐像素审计；更新可靠性与故障可读；harness 与 agent 差距矩阵；深度缺陷猎取审计；AI 进展清单核实；M1 编排内核骨架；DeepSeek harness 借鉴勘察；推演规范：智能体自动编排；记忆检索质量与常驻回归网。

归档边界：

- **审计/设计/研究归档**：全清单分诊、远控模型、Harness 插件规范、后台调研、GitHub 扫描、四向侧栏、记忆类脑资料、harness 差距、DeepSeek 勘察、推演规范等，不能升级成生产实现完成。
- **定向产品证据归档**：断网续跑、M1/M3、CasePackage、更新故障路径、双通道契约等，只保留其原测试范围；不替代本次 clean-all。
- **负结果也可归档**：HarnessMM 的产出是基准骨架、原始数据和“未达标”结论，禁止改写为“跑赢 87.93%”。
- 主要证据：`backlog-triage.md:1-23`；`docs/audit/2026-11-04-task-ledger.md` 中对应 A 项；提交 `148c94c`、`b6ab2b6`、`7755bf8`；`bench/harnessmm/results/**`；`core-lib.log:3088` 的记忆棘轮通过记录。

### 4.4 找不到任何证据的（0 条）

审计初期“全清单分诊与波次计划”曾未找到同边界交付，但 `docs/audit/2026-11-06-backlog-triage.md` 随后落盘，已改判为审计交付完成。此处保留该变化，避免用早期快照覆盖新事实。

## 5. E：六个专业视角

### 5.1 产品经理

1. **不得对外宣称付费服务已上线。** 官网仍写示例价与未开通支付/订单/发票/核销（`website/license.html:15,26-30`）；真实多租户支付仅 sandbox，其他 provider 501（`payments.py:81-83`）；域名 NXDOMAIN，宝塔 8 项未验收。
2. **先裁决唯一权威再宣布多租户。** 两套租户主键、登录态和配额账本并存（`multitenant-design-convergence.md:45-59`），若直接合并会形成“两份真相源 = 无真相源”。
3. **发版交付不是“目录里有 exe”。** public 为空、internal 无签名、更新探针双重失败，当前只能交付明确标注的未签名内测候选，不能承诺自动更新。

### 5.2 高级全栈工程师

1. **先统一 PlanRun 的终态事务。** `runner.rs:1495-1497` 的早退、`1244-1418` 的先成功后门禁、`methods.rs:1650-1677` 的先接受后失败，必须共用同一条预检—执行—finally 收口链，不能只补某个状态字段。
2. **契约要双向对账。** 当前接线审计另有 9 个“实现已存在但无 shipped consumer”的方法与 1 个新增孤儿模块（`doc-claims-reconciliation.md:164-193`）；`include_dependencies` 是其中一个具体在线不可达例子。
3. **异步错误不能清除用户状态。** 任务球清已读后开窗失败、侧聊天 reset 吞 abort 失败、记忆 preview 丢弃失败仍清场，都会让本地 UI 与服务器事实分叉。

### 5.3 运维工程师

1. **先修发布可重复性。** 签名私钥不可用、public 未构建、`package_app.cmd` 含 1800 个替换字符、构建快照另有未跟踪 `licenses/`；任何一项都不适合靠“再跑一次”掩盖。
2. **释放并约束构建/证据磁盘。** C 可用 25.54 GiB，低于 30 GiB 门禁；未跟踪 1223 个文件混合源码、PDB、日志、截图和 `bench/runs`，需要按任务归属分账，不由监理盲删。
3. **CI 与本机门禁形状不一致。** 提交一致性、门禁覆盖、质量 DDL 与大量 Python 回归在 CI 不执行；绿徽章不能代表同一套质量合同。

### 5.4 Agent 与模型专家

1. **EDG/质量复用仍是 E0 契约，不是收益。** 守卫未接线、意图指纹未比较、净节省可为 0，live/replay 又都未达标；不得启用自动复用或宣称省 token 提质。
2. **测量与守卫要同时存在。** `measurement-gap-register.md:19-37` 明确 E0/E1/E2 分界；合成 +218.6bp、457123 不能当真实任务收益。记忆棘轮此次通过是好证据，但仍不能外推为真实 token 成本下降。
3. **工具失败防线默认关闭。** `tools/reliability.rs:2049-2069` 的 `enabled` 与 `timeout_enabled` 默认均 false；在默认配置下不能宣传超时、重试和幂等账本全部生效。

### 5.5 skills 与 tools 专家

1. **权限是真校验，但审计回执未持久化。** 设备调用已接入实体策略 fail-closed（`gateway/devices.rs:166-197,218-267`），但返回明确 `receipts_persistent:false`（`:161-163`），重启后的可查性不能宣称。
2. **守卫本身必须证明它声称证明的东西。** `decision_guard.rs` 缺当前意图输入，`ExactHit` 名不副实；在修复前不能把它当成高危复用防线。
3. **测试/校验脚本不是装饰品。** 质量 DDL、路由清单、安装器 SelfTest 与生产源码树 Python 回归都无标准执行入口；应先接调度，再计算“守卫数量”。

### 5.6 工作台设计与开发专家

1. **主按钮必须完成可见动作。** 首次引导“开始使用”在探测失败时可只刷新而不关闭（`OnboardingOverlay.vue:80-84,258-264`），同时具体 `verifyError` 未在完成页展示（`:434-448`）。这是信息层级与控件契约双重失败。
2. **任务球不能把“已读”当“已打开”。** `openResult` 只标记已读，真正开窗被空 catch；用户会失去提醒入口，属于典型演示型死控件。
3. **回合变更与草稿恢复要优先修正确性再修视觉。** 最近 `TurnChangeSummary` 三条实测红分别涉及 canRevert、两段确认与失败提示；MetaSkill 墓碑读取失败还会让已取消草稿重新进入恢复集合（`metaDiscardOutbox.ts:96-104` + `ChatView.vue:3435-3457`）。

## 6. 我无法核实的事项与原因

1. **当前整树能否编译、当前测试的确定全集**：按任务要求未运行 cargo/npm；且工作树在审计期间从 618 增至 647 个 diff 文件，最近全量门禁又提前停止。
2. **实时会话的真实暂停点与负责人意图**：只能读取本机 memory topics 和落盘文件，读不到各并行会话未落盘上下文或实时会话列表；“正在动/停滞”是证据分组，不是对会话存活的保证。
3. **静态缺陷的运行时复现**：未启动应用、网关或浏览器；PlanRun、Vite、Onboarding、TaskOverlay 等结论均来自当前控制流与契约，不冒充截图或真机结果。
4. **远端 GitHub 当前可见性、密钥是否已吊销**：本次未重新访问 GitHub；公开暴露面只引用 11 月 4 日审计，不断言远端现在仍处同一状态。
5. **真实 Linux 宝塔、DNS/SSL、SMTP、商户支付、干净 VM 安装升级**：本机没有这些外部条件或授权；未执行。
6. **真实模型质量、token 成本与 87.93% 可比性**：未发起新模型调用；只读取既有 live/replay 报告。真实生产命中率、质量提升与账单收益均未知。
7. **报告之后的变化**：多租户与文档在读取期间持续落盘；后续复核必须重新取快照，不能把本报告当永久状态。

## 7. 下一步该谁做什么（按优先级）

1. **主控 + 门禁线（P0）**：先修 `check-commit-consistency.py` 对 intent-to-add/空 blob 的识别，确保 `harness/mod.rs` 与两个实现原子进入同一提交；处理 `trellis/collab/ops_dispatch` 三项硬编码新增。未取得新的完整 clean-all 日志前，不发“全绿”结论。
2. **Plan + gateway 线（P0）**：把缺失修订、并行预检、后台 panic/Err、完成门禁统一纳入一个 fail-closed 收尾事务；预检成功前不得返回 `executed:true`，任何失败都必须同步 PlanRun、长时任务、checkpoint 与终态事件。
3. **打包发布线（P0）**：明确 updater 密钥轮换与旧客户端人工迁移方案，或在内测构建中真实禁用/隐藏不可用的更新动作并重打包；随后生成有效 updater 与 Authenticode 签名。public 未构建要明示，不得用 internal 包冒充双版本交付。
4. **多租户主控 + server 线（P1）**：按收敛报告裁决唯一租户主键、登录态和配额账本；建议复用 FastAPI 控制面、把质量域降为局部契约。完成 router 挂载与测试前，不宣称登录/支付/配额上线；真实 PSP 仍另行接入。
5. **前端与桌面线（P1）**：修 Vite boolean 返回、MetaSkill 墓碑 fail-open、任务球开窗、Onboarding CTA、侧聊天 abort、更新 listen 与回滚半事务；每项都保留“失败后服务器与 UI 状态一致”的反例。
6. **构建链与测试线（P1）**：把提交一致性/门禁覆盖接入 CI，把质量 DDL、路由清单、Python 新回归和安装器 SelfTest 接入真实调度；修 `package_app.cmd` 编码后再谈可重复发布。
7. **运维与官网线（P1，需外部条件）**：先释放 C 盘至门禁线以上并停止根目录生成物增长；由有权限者配置域名、Linux 宝塔、SSL、SMTP 与商户 sandbox/生产参数，再逐项完成 8 项验收。
8. **四路扫描与文档线（P1/P2）**：先完成剩余覆盖和缺陷清单，再汇总“已读无问题”；同步当前测试基线、清除新引入的 artifacts 死链。派生大文档只登记治理，不在本轮由监理搬移或删除。

以上均是指派建议；本监理未执行这些修改。
