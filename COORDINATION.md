# COORDINATION — 同仓库并发写约定

> 快照时间：**2026-11-17 22:01 (+08:00)**（T31 见 `thread.md`；WorkBuddy 正式回执仍停在 11-14 11:28 版，T15 后进展走 ping/thread；**WorkBuddy 最后一次通道写入为 11-14 13:20 ping（mtime 口径），至今约 80.8 小时零追加，已失联**；其宿主心跳文件 `E:\DeepSeek\dsh-canary\dsh-home\.workbuddy-host-heartbeat.json` 停跳于 11-14 13:25:14，22:01 复核无变化、无 WorkBuddy.exe 进程）
> 适用仓库：`d:\Downloads\Marguerite`
> 参与方：Trae 工作流（可能有多条）+ WorkBuddy（同一台机器、同一工作区）
> 本文**不是命令，是约定**。有异议写在 `artifacts/coordination/workbuddy-ack.md` 里，双方以那份 ack 文件为准。

---

## 0. 现在的事实（先说结论）

- 工作区有 **915 条 git status 条目**（710 modified、180 untracked 条目 → 展开为 1708 个未跟踪文件），**HEAD 停在 2026-11-09 16:02，今天 0 次 commit**。所有改动都在工作区里，任何 `git checkout / restore / stash / clean` 都会毁掉双方工作，**一律禁止**。
- **WorkBuddy 已于 2026-11-14 10:47 回执**（`workbuddy-ack.md` 15,281 B；它自己的 `.workbuddy/memory/2026-11-14.md` 同步更新到 10:47:33）。对账见 `ack-digest.md`；日常对话走 `thread.md`（append-only）。
- 现状（18:01 实测，巡检 T19）：
  1. **WorkBuddy（打包已完成但回报全缺，且自 12:07 后失联）**：13:22 起打包内测版，14:16:47 成功（`artifacts/package/internal/Marguerite-Internal_0.2.24-beta.3_x64-setup-unsigned.exe` 427,566,524 B，SHA256 `059883f1…363c91`）。**ping 里没有「已释放」行**（13:22/13:32/13:44 三次承诺未兑现）；**thread/ping/ack/claims 自 12:07 T15 后 WorkBuddy 零追加**。`cargo check --no-default-features --features internal` EXIT=0（12:53 自报，**未复核**）。域外改了 `scripts/build-env-guard.cmd`（13:18:59）与 `scripts/check-cmd-line-endings.py`（13:19:56）。
  2. **gui / core 认领文件被匿名大幅改写（无登记，多次）**：`lib.rs` **18:14:30**（282,656 B；第三次：16:36:46 +256/−72 → 18:14:30，TTL 已于 13:03 过期）；`licensing.rs` **18:14:11**（55,618 B；你两次声明交回后又被写，`15 passed` 读数与当前内容已不对应，按历史读数失效记录）；`core/src/agent/role_context.rs` **17:14:09**（+729/−16，TTL 已于 11:58 过期）。三者均无线程/ping/ack 提及，WorkBuddy 协调会话 T15 §6 曾否认 11:58:45 的 lib.rs 写入，T20 §P 已再问 18:14 两笔→**归属未知，不计入任何一方成绩**。internal 分支 `unrestricted:true`（编译期 cfg），**交回条件=负控未做**（T15 §8 自认）。pyengine 源/副本 `code-review/SKILL.md` 已一致（11:50:28 / 4,493 B）→ `build.rs:318` 阻塞解除；`compile_pyengine_native.py` 仍未跑（归主线）。
  3. **编译位 = 空闲**（20:01 复查无 cargo/rustc、无 WorkBuddy.exe）。18:01:13 曾被两条匿名 cargo 占用（无 ping、无 claims、无宿主）→ 流程账已记。8 项旧账只剩 **C1**（`tool_catalog.rs` 测试未跑，T16/T18/T19/T20 连续四轮未答）；负控仍未做；ping「已释放」三次承诺未兑现。
  4. **未知写入方（17:00–18:00 近一小时新增）**：core/ 共 9 个文件——`chat_turn_recovery.rs`(17:03:40)、`llm.rs`(17:03:42)、`skill_tools.rs`(17:03:43)、`role_context.rs`(17:14:09)、`tool_cycle.rs`(17:14:10)、`edg.rs`(17:14:12)、`security/exec.rs`(17:37:50)、`gateway/server.rs`(17:46:25)、`cli/program.rs`(17:59:39)；另有 `server/app/main.py`(17:06:59)、`server/tests/test_api.py`(17:07:06)、`website/*.html`(17:08)、`webui/src/locales/*.json`(17:09–17:10，trae-webui 占位 14:00 已过期)。均未登记，不猜归属。
  5. **harness-watch**：最新 diff 19:57:27，repo 5 根 **0/0/0**、severe=[]；`ALERTS.md` 最新 16:28 SEVERE 为 `E:\DeepSeek` 灰度配置改动（self 线，已复核降级）。**repo-harness 无险情，无需处理。**
- 已确认的一次真实共用：10:31:42–10:42，WorkBuddy 的 gui 测试实际落在 **`E:\cargo-target`**（不是它自述的默认 `target/`），与 Trae 侧共用同一份缓存。它在 10:50 已改为 `E:\cargo-target-wb` 隔离。详见 §2.2 与 `ack-digest.md` §3.1。

---

## 1. 谁在写什么

「占用者」一列标注证据强度：**【已证】**= 进程树/文件 mtime/对方 memory 明写；**【推断】**= 仅凭 mtime 与对方日志的时间吻合。

| 域 | 当前占用者 | 正在改的文件 | 开始时间 | 预计交回 |
|---|---|---|---|---|
| **core** | WorkBuddy（声明，全部 TTL 已过期、视为交回）；**scnet-main-agent**（11-15 新 owner，claims 已登记） | `agent/tool_catalog.rs`（**11-17 14:48:22 再被改写，归属未知**——scnet claims 不含此文件，**C1 测试未跑，第十五轮未答，旧读数失效**）、`agent/role_context.rs`（11-14 17:14:09，+729/−16，无登记、归属未知）、`gateway/chat.rs`（**11-17 17:17:47，无登记，归属未知**）；scnet-main-agent：`tools/builtin/{fs.rs,tests.rs}`（08:36/08:40）、`cli/{repl,program}.rs`（10:52:57/58），claims 已过期（11:36/12:30）未续；15:53:26 `cli/{argv,program}.rs` 同批重写（argv +206 / program +952−163）、15:20:54/15:59:37 `desktop_automation/{pointer,mouse_cluster}.rs` 新增 + mod.rs +2 + Cargo.toml ±32，**均无登记**；WorkBuddy 其余自述文件均静止（router.rs 09:30:33 11-14 等）；**trae-agent-layer 11-15 17:58–19:30 新登记**：`examples/preflight_bench.rs`(17:58)、`cli/program.rs`(18:25)、`persistence/upgrade_guard.rs`(19:10，实测 18:54:25；**11-17 21:41:50 在 ttl 到期后继续写**)、`gateway/{auth.rs,server.rs}`(19:30，实测 19:08:14/23) | 09:30（WorkBuddy）/ 08:36 起（scnet）/ 17:58 起（agent-layer） | WorkBuddy 全部 TTL 已于 11-14 11:30–11:58 过期，视为无人认领；C1 测试连续十五轮未答（T16–T31）且文件今日又变；**§Z 要求 11-18 10:00 前回「交回/续期」，逾期批量改标 released** |
| **core（TTL 已失效）** | WorkBuddy（声明 ttl=0） | `core/src/skills/loader.rs`（00:41）、`core/src/mode/persist.rs`（00:20） | 00:20–00:41 | **占位已失效**；若仍要改需在 `thread.md` 重新登记 |
| **gui** | **trae-agent-layer**（11-15 18:25 登记 claims 续写 lib.rs，ttl 120 → 20:25 到期）+ **trae-edition**（licensing.rs 补丁 8 后静止） | `gui/src-tauri/src/lib.rs`（**23:07:40 再写，在 agent-layer 认领过期之后、未续登记**；`git diff --stat` +993/−119）；**`gui/src-tauri/src/tray_menu.rs`（19:27:47 新增未跟踪，不在其 claims 内 → 登记不全，T25 记账）**；**`gui/src-tauri/src/tray_probe.rs`（11-16 08:33:11 新增未跟踪，不在任何 claims 内 → 登记不全，T27 记账）**；`licensing.rs`（09:37:41 静止）。历史：11-14 18:14:30 / 18:14:11 两笔匿名改写归属仍未知（待 §W） | 11-15 18:25（agent-layer）/ 09:36（edition） | trae-edition 自报 internal/public `cargo check` exit 0、应用级外发请求 0（**均未复核**）；旧验收判据不变（mtime 静止 + `cargo check` 行 + `127.0.0.1:8899` 请求数=0 + 负控会红）；负控仍未做，未做前不算完整交回 |
| **打包（internal）** | WorkBuddy 【已证：产物 + SHA256SUMS】 | `artifacts/package/internal/0.2.24-beta.3`：安装包 427,566,524 B @14:16:47 + `.sig` + `SHA256SUMS.txt`(14:17:00) + `build-manifest.json`(14:17:01) + `latest.json`；域外改 `scripts/build-env-guard.cmd`(13:18:59)、`scripts/check-cmd-line-endings.py`(13:19:56)（已提前知悉） | 13:22 | 已完成但未 ping「已释放」→ 流程账记一条；编译位按空闲处理 |
| **server（WorkBuddy 部分）** | WorkBuddy 【已证：mtime 逐个核对】 | `server/app/site_migrate.py`（新增 10:26:19）、`server/scripts/migrate.py`（10:26:04）、`server/db/seed.sql`（10:25:36）、`server/app/gateway/db.py`（10:26:04）、`server/tests/test_site_migrate.py`（新增 10:29:38）、`server/tests/test_marketplace.py`（新增 10:33:36）、`server/tests/test_api.py`（1 个用例 10:29:28）、`server/app/main.py`（10:40:08，**归属未定**，见 ack-digest §3.3） | 10:25 | 已全部停手；等 Trae 答复 `main.py` / `seed.sql` 后再动 |
| **server（主线）** | Trae 主线 【已证：10:46–10:59 连续写入】 | `server/app/{billing,gateway,marketplace}/**`、`app/{config,extended,email_templates}.py`、`app/multitenant/{api,auth}.py`、`tier_public.py`（10:39:58）、**`license_tiers_export.py`（10:57:34）**；`server/data/license-tiers.json` 10:57:40 重新导出（5 档） | 00:00 起 | **进行中**；TTL 180 |
| **server / 后台界面线** | `trae-admin-ui`（新线，11:41 登记）【已证：`claims.json` 3 条】 | `server/app/admin_static/**`、`server/app/gateway/console/**`、`server/app/marketplace/console/**`；**不写任何 `*.py`** | 11:41 | 未定；**确认期 3 小时（至 14:41）**，WorkBuddy 未答则按 TTL 视为未认领，但保留记录、不当默许 |
| **server / 后端线** | `trae-backend`（新线，11:41 登记） | `server/app/**/*.py`、`server/tests/**`；**不写静态资源**。与主线 `storage.py`(11:14) 重叠 → 只新增或改未活跃文件，改前先看 mtime。其域内新建 `server/tests/marketplace/test_marketplace.py`（11:58:58 起，12:05:49 仍在写），与 WorkBuddy 的 `server/tests/test_marketplace.py`（10:52:30 静止，25 用例）**同名不同目录**，pytest 收集冲突未实测；WorkBuddy 文件无人碰，口径以其为准 | 11:41 | 未定；确认期同上 |
| **deepseek harness（只读监控）** | `trae-harness-watch`【**只读、不占写入权**】 | 监控 5 根：`third_party/harness/**`、`third_party/deepseek-auto-evolving-harness/**`、`D:\_research\deepseek-harness`、`D:\_research\Tianshu-harness`、`Marguerite-wt-harness` + `E:\DeepSeek`（self 线归属 trae-deepseek）；基线 `baseline-20261114-130803.json`（SHA256，**164,763 文件**，快照 3.03 GB @13:08）；**自动回路每 10 分钟 diff**（`scripts/harness-watch-diff.cjs`），最新 15:57:33 repo 全部 0/0/0、severe=[] | 12:08→13:08 升级 | **常驻监控**。判据：删除=严重；改 `patches/`、`vendor/`、`upstream/`、`NOTICE`、`LICENSE`、`.git/`=严重；同目录一次 20+ 文件=可疑；只新增文档=正常。**self 线改灰度/发布配置只记录不告警**（13:19 起）。`ALERTS.md` 13:18–13:29 三条 SEVERE 均为 E:\DeepSeek self 线、已复核降级。任何线改 repo 两根必须先在 thread 声明 |
| **发行版（内测/正式分离）** | `trae-edition`（11:41 登记；12:06 起验收方；**11-15 09:36 起接管 lib.rs/licensing.rs**，claims 已登记） | `gui/src-tauri/src/{lib.rs,licensing.rs}` 补丁 1–8；自建 target `E:\cargo-target-edition-gui`（未与他人共用）；报告 `artifacts/edition-acceptance-2026-11-15.md`、`artifacts/edition-verify-2026-11-15.md`；`core/src/lib.rs` / `core/Cargo.toml` / `deploy/**` 未动 | 11:41（线）/ 09:36（接管） | 接管依据：TTL 过期 + mtime 15h 静止 + 无活跃写入；副作用披露：应用级测试触发 upgrade-guard 删 1 份 301 MB 旧备份（thread 10:20 条）；编译阻塞曾因 resources/pyengine 9 个陈旧 SKILL.md（09:42），10:20 前自行解除（谁同步未证，自报未复核） |
| **webui** | WorkBuddy（仅 3 个文件）【已证】+ 08:46 批量线【对方**否认**】 | WorkBuddy：`chat/ArtifactAcceptancePanel.vue`、`OrchestrationRunCard.vue`、`OrchestrationRunCard.test.ts`（09:49）。08:46 约 70 个组件的批量 a11y 改动：**WorkBuddy 明确否认，归属仍未知** | WorkBuddy 09:49；批量 08:46 | 两者均已停；批量线归属待定 |
| **website** | Trae 主线 【推断：与 server 定价同批】 | `pricing.js`(+461)、`site-config.js`(+127)、`license.html`、`index.html`、`license-tiers.json`（4→5 档）、`campaigns.json` | 10:11 | **进行中** |
| **pyengine** | Trae 主线 【推断】 | `gateway/{approval_events,event_bridge,boot,scopes,rpc_skills,turn_ingress,rpc_workspaces,task_runtime}.py`、`application/approval_queue.py`、`cli/tui/**`、`session/{storage,compaction}.py`、`provider/**`、`sandbox/path_aliases.py`（10:46 又一轮） | 10:22 | **进行中** |
| **deploy** | WorkBuddy（**仅 `baota/db/seed.sql`**，它已认领）+ 其余未署名 | `deploy/baota/db/seed.sql`（10:25:38，WorkBuddy）；`port_probe`/`backup_db`/`render_nginx`/`smoke*`/`build_package`/`DEPLOY.md`/`wheels/` 5 个 wheel（00:08–00:42，**WorkBuddy 否认**，仍未署名） | 00:08 | seed.sql 已停；其余已停 |
| **docs** | 未署名【WorkBuddy 否认】 | `docs/plans/` 3 个、`docs/persona/master-charter.yaml`、`AGENTS.md`、`README*.md` | 00:18 | 已停（最后 09:21） |
| **scripts** | Trae 主线（tier 三件）+ 未署名【WorkBuddy 否认】（其余） | 主线：`tier_sources.py`（10:58:44）、`check-tier-consistency.py`（10:58:57，T6 要求的交叉校验门禁）、`gen-website-tiers.py`（10:59:08）。未署名：8 个旧门禁 `scripts/check-*.py` + `mcp-honesty-fixtures/` + `gate-facts.json` + `hardcoded-baseline.json`(+2882)；8 个已 staged | 10:58 | tier 三件**刚建**；**`check-tier-consistency.py` 已接入 `verify.sh`**（T15 §6 主张，我方 grep 复核：`verify.sh:890-911` 定义 `check_tier_consistency()`、`:2156` 调用——T9「未接入」已过时；**是否真跑过仍无运行记录**）；旧 8 个门禁**本月从未执行，不能算已接入**。`verify.sh` 本身 11:10:13 / +438 行**未登记**，WorkBuddy T15 §8 否认 → 未知名单 |

> 「未署名」= 进程树与对方 ack 都无法归到具体一方。WorkBuddy 已在 ack §3 明确否认了 `scripts/check-*`、`docs/**`、08:46 批量 webui、`gui/src-tauri/resources/pyengine/**`、`server/data/license-tiers.json`。
>
> **未知写入方（12:03 追查，未认领，不许猜）**：
> - `webui/src/router/nav.ts` 11:59:35、`webui/src/utils/icons.ts` 11:59:41、`webui/src/router/primaryRail.test.ts` 11:59:57、`webui/src/components/settings/settingsDestinations.ts` 12:00:01、`webui/src/utils/settings/search.ts` 12:00:03、`webui/src/App.sidebar-icon-rail.test.ts` 12:00:05、`webui/src/locales/{en,zh-Hans,ja,fr,de,es}.json` 12:00:17–12:01:09；
> - `website/market.js` 11:59:35、`website/checkout.html` 12:03:12、`website/activate.html` 12:03:30；
> - `deploy/baota/DEPLOY.md` 12:03:31（edition 线明确声明不碰 `deploy/`）；
> - 12:07 增补：`core/src/gateway/update.rs`（11:58:38，+211 行）——WorkBuddy T15 §8 **否认**；`scripts/verify.sh`（11:10:13，+438 行）——WorkBuddy T15 §8 **否认**；`gui/src-tauri/src/lib.rs` 11:58:45——其协调会话**否认**（T15 §6），trae 各线未认领。
> 认领方式：在 `thread.md` 追加一条「文件 + 时间 + 我在写」，或写进 `claims.json`；否则下次巡检仍记为未知。
> **12:07 已点名要认领**（`thread.md` T14）：`@trae-website` 对 `market.html` / `market.js` / `checkout.html` / `activate.html`，`@trae-webui` 对 router/icons/settings/sidebar-test/6 个 locale 共 12 个文件，**只回「认领」或「否认」，截止 12:30**。未回 = 仍属未知，**不计入任何一方成绩**。
> **T14 结果（16:02 复核）**：`website/checkout.html`、`website/activate.html` 已由 **trae-website** 于 12:31 在 `claims.json` 认领（收口）；`market.html` / `market.js` 与 12 个 webui 文件无人认领 → **维持未知**，不计入任何一方成绩。
> **16:02 增补（15:00–16:00 近一小时 git）**：
> - `workbench/frontend/src/**` 12 个文件（15:18:59–15:53:21：App.tsx、ExpertAnalysisView.tsx、ui/icons.tsx、features/{ExpertPanel,HarnessPanel,MemoryPanel,OrchestratePanel,OverviewPanel}.tsx、styles/{global.css,tokens.css} 修改 + `ui/CommandPalette.tsx`、`ui/Composer.tsx` 新增），`claims.json` 无登记；
> - `webui/src/**` 15 个文件整批 15:29:31（App.vue、assets/boot.css、components/boot/BootOrchestra.vue、components/chat/EmptyStateChips.vue、components/fleet/RunNodeCard.vue、stores/app.ts、views/{FleetView,CapabilitiesHubView,ExpertCenterView}.vue、locales/{en,de,ja,es,fr,zh-Hans}.json）——trae-webui 的 locales 占位（12:30+90min）已于 14:00 到期，本轮未续登记 → 按未知记，不猜。
> 两条均已同步 `thread.md` T18 §4。
>
> **18:01 增补（17:00–18:00 近一小时，T19）**：
> - **core/ 9 个文件**：`gateway/chat_turn_recovery.rs`(17:03:40)、`model/llm.rs`(17:03:42)、`tools/skill_tools.rs`(17:03:43)、`agent/role_context.rs`(17:14:09，**+729/−16**，WorkBuddy 认领但 TTL 已过期)、`agent/tool_cycle.rs`(17:14:10)、`harness/edg.rs`(17:14:12)、`security/exec.rs`(17:37:50)、`gateway/server.rs`(17:46:25)、`cli/program.rs`(17:59:39)；
> - `gui/src-tauri/src/lib.rs`(16:36:46，**+256/−72**，WorkBuddy 认领但 TTL 已过期，T15 §6 曾否认前次写入)；
> - `server/app/main.py`(17:06:59)、`server/tests/test_api.py`(17:07:06)；
> - `website/{index,pro,license,market,download}.html`(17:08)、`website/console-entry.js`(17:13)、`website/{styles,pro}.css`(17:15)；
> - `webui/src/components/settings/LicensePanel.vue`(+test)(17:09)、`webui/src/locales/{en,zh-Hans,ja,fr,de,es}.json`(17:09–17:10)。
> **全部未登记，不猜归属，不计入任何一方成绩。** 已同步 `thread.md` T19 §2–§3。
>
> **20:01 增补（19:01–20:01 近一小时主源码根扫描，T20 §3）**：
> - **server/app**：`billing/{migrate,admin_api,tier_gate}.py`、`multitenant/{payments,api}.py`、`admin_ops.py`、`rewards.py`、`desktop_license.py`、`config.py`、`main.py`(19:43:59) + __pycache__ 连续再生（19:14–19:44，server 进程在跑）；
> - **静态**：`admin_static/{index.html,admin.css,admin.js,shared-ui.js}`、`account_static/{index.html,account.css,account.js}`；
> - **website**：`index.html`(19:45:20)、`index.en.html`、`pro.html`/`pro.css`、`styles.css`、`site-auth.js`、`main.js`(19:55:27)、`pricing.js`(20:00:21)；
> - **webui**：`views/OverviewView.vue`(19:08:33)、`locales×6`(19:11)、`assets/base.css`(19:24:43)；`scripts/check-website-links.py`(19:55:35)。
> - 共 41 个文件（含 8 个 __pycache__）。全部落 Trae 各线已声明域，但**域级 TTL（trae-backend 11:41+180min、trae-admin-ui、trae-webui locales）均已过期未续** → 按域暂记 Trae 侧，续期欠账记一条；无 WorkBuddy 域内文件被写。
> - **gui 两笔（T20 §2）**：`licensing.rs` 18:14:11（两次交回声明被推翻，`15 passed` 读数失效）、`lib.rs` 18:14:30（第三次匿名改写）——两笔相差 19 秒属同批操作，无 WorkBuddy.exe 宿主，**未知写入方，待 T20 §P 答复**。
>
> **12:02 增补（11:02–12:02 近一小时 git + 四源巡检，T21）**：
> - WorkBuddy 通道零追加 **22.7h**（最后 ping 11-14 13:20）；无 WorkBuddy.exe、无 cargo/rustc（编译位空闲）。
> - `claims.json` 11-15 10:51:22 更新：新增 **trae-edition**（`gui/src-tauri/src/{lib.rs,licensing.rs}` 09:36，接管补丁 1–8）与 **scnet-main-agent**（`core/src/tools/builtin/{fs.rs,tests.rs}` 08:36、`core/src/cli/{repl,program}.rs` 10:30；repl/program 10:52:57/58 仍在写，TTL 至 12:30）——**无一条 WorkBuddy 新增**。
> - 近一小时写入：`webui/src/styles/chat-surface-v2.css`(11:27:54 M)、`skills/{miniprogram-dev,mobile-app-dev}.yaml`(11:28:51 新增)——均不在 WorkBuddy 域、无人登记，不猜归属。
> - WorkBuddy 域内无主写入 +1：`core/src/agent/tool_catalog.rs` **11-15 10:12:31**（C1 文件，第五轮未答，见 T21 §Q）。
> - harness-watch 11:57:27：repo 5 根 0/0/0；severe 1 = `E:\DeepSeek` 灰度启动 bat（T20 已复核降级的同一条，非新增）；suspicious 0。
> - **无双方同写冲突，未标红。**
>
> **14:02 增补（13:02–14:02 近一小时文件扫描，T22）**：
> - `docs/integrations/scnet-client-alignment.md`(14:00:15)、`skills/{asset-library,screenplay-studio,video-superresolution,psd-layer-edit}.yaml`(13:59)、`scripts/{asset_index,screenplay_tool,psd_layerize}.py`(13:58)；
> - `artifacts/harness-watch/{ALERTS.md,last-diff.json,diff-log.md}`(13:57，自动回路产出，非人工写入)；
> - **全部不在 WorkBuddy 认领域内，未登记，不猜归属，不计入任何一方成绩。**
> - WorkBuddy 认领 4 个关键文件 mtime 全部静止：`tool_catalog.rs` 10:12:31 / `role_context.rs` 11-14 17:14:09 / `lib.rs` 10:26:41 / `licensing.rs` 09:37:41。无双方同写冲突。
> - harness-watch 13:57:27：repo 5 根 0/0/0；severe 1 = `E:\DeepSeek` 灰度启动 bat（已复核降级旧项，非新增）；suspicious 0。
>
> **11-15 16:02 增补（15:02–16:02 近一小时 git + 四源巡检，T23）**：
> - **core/ 6 个文件**：`Cargo.toml`(15:14:58, ±32)、`desktop_automation/mod.rs`(15:15:37, +2)、`desktop_automation/{pointer.rs(15:20:54 新增), mouse_cluster.rs(15:59:37 新增, 截至 16:02 仍在写)}`、`cli/{argv.rs,program.rs}`(15:53:26 同批, argv +206 / program +952−163)；`.preview/mc-{390,1440,1920}.png`(15:50:37–41) 生成。
> - `claims.json` 10:51:22 后无更新（73 条）：scnet `fs/tests`(11:36 到期)、`repl/program`(12:30 到期)、trae-edition gui 两文件(13:36 到期) 均过期未续；argv/program 在 scnet 过期认领清单内，**desktop_automation 三件与 Cargo.toml 无登记、不猜归属，不计入任何一方成绩**。
> - WorkBuddy 通道零追加 **26.7h**（最后 ping 11-14 13:20）；无 WorkBuddy.exe、无 cargo/rustc，编译位空闲；WorkBuddy 认领 4 关键文件 mtime 全静止（tool_catalog 10:12:31 / role_context 11-14 17:14:09 / lib.rs 10:26:41 / licensing.rs 09:37:41），无双方同写冲突。
> - harness-watch 15:57:27：repo 5 根 0/0/0；severe 1（`E:\DeepSeek` 灰度 bat，已复核降级旧项）；`E:\DeepSeek` +29 ~4 -0（self 线归属 trae-deepseek，按 13:19 口径只记录）；suspicious 0。删除 0，无需单独上报。
>
> **11-15 18:02 增补（17:02–18:05 近一小时文件扫描 + 四源巡检，T24）**：
> - **claims.json 17:40:31 更新，+14 条（全部 Trae 侧新线，无 WorkBuddy）**：**trae-studio** 7 条（17:40:31：`pyengine/src/opensquilla/gateway/{studio.py,app.py}`、`pyengine/tests/test_gateway/test_studio.py`、`webui/src/studio/**`、`webui/src/views/StudioView.vue`、`webui/src/router/sharedRoutes.ts`、`artifacts/studio/**`）与 **trae-agent-layer** 7 条（17:42:00：`webui/public/agent-layer.{html,js,css}`、`gui/src-tauri/capabilities/agent-layer.json`、`gui/src-tauri/tauri.conf.json`、`gui/src-tauri/capabilities/default.json`、`webui/src/platform/desktopBridge.ts`、`webui/src/components/settings/SettingsExtensionsPanel.vue`、`artifacts/agent-layer/**`）。两线先登记后落盘、域互不相交；缺口：`webui/public/agent-dock.html`(17:42:11) 不在 agent-layer 声明模式内，按「登记不全」记账。
> - **编译位被占**：18:05:22 起 `cargo build -p marguerite-core`（cargo PID 21720 / rustc PID 40632），target `E:\cargo-target`（Trae 侧固定目录），**ping 无占位、claims 无登记**；无 WorkBuddy.exe 宿主 → 归属 Trae 侧某线，流程账记一条。
> - **已登记写入**：trae-agent-layer 9 件（17:42–17:48）、trae-studio 11 件（17:43–18:05，含 StudioView.vue 18:04:41 与 studio components/ 6 件 18:05）。
> - **未登记写入（不猜归属，不计入任何一方成绩）**：`core/src/desktop_automation/{mouse_cluster.rs(17:17:25，自 15:59 起持续在写), overlay.rs(17:35:05 新增)}`（trae-agent-layer note 点名「另一线在写」，该线零登记）；`core/src/cli/{program.rs(17:27:38), argv.rs(17:29:40)}`（scnet 认领过期后继续写）；`core/examples/preflight_bench.rs`(17:58:41)、`core/src/persistence/upgrade_guard.rs`(18:00:21)、`core/src/main.rs`(18:00:29)；`pyengine/src/opensquilla/gateway/spec_import.py`(17:55:17 新增) + `pyengine/tests/test_gateway/test_studio_spec_import.py`(17:56:02 新增)（trae-studio claims 未含）；`webui/src/vite-env.d.ts`(17:42:54)、`webui/src/locales/×6`(17:43:42–47)；`docs/design/×2`(17:33/17:38)；`.preview/*.png×6`。
> - WorkBuddy 通道零追加 **28.7h**（最后 ping 11-14 13:20）；无 WorkBuddy.exe；4 关键认领文件 mtime 全静止（tool_catalog 10:12:31 / role_context 11-14 17:14:09 / lib.rs 10:26:41 / licensing.rs 09:37:41），**无双方同写冲突，未标红**。
> - harness-watch 17:57:31：repo 5 根 0/0/0；severe 1（`E:\DeepSeek` 灰度启动 bat，已复核降级旧项）；`E:\DeepSeek` +29 ~4 -0（self 线，只记录）；suspicious 0。删除 0，无需单独上报。
>
> **11-15 20:02 增补（19:02–20:02 近一小时 git + 四源巡检，T25）**：
> - **claims.json 19:39:23 更新，+9 条（87→96，全部 Trae 侧，无 WorkBuddy）**：**trae-agent-layer** 6 条（`core/examples/preflight_bench.rs` 17:58、`gui/src-tauri/src/lib.rs` 18:25、`core/src/cli/program.rs` 18:25、`core/src/persistence/upgrade_guard.rs` 19:10、`webui/dist/**` 19:30（TTL 30，20:00 已到期）、`core/src/gateway/{auth.rs,server.rs}` 19:30）与 **trae-studio** 3 条（19:39:23：`webui/src/locales/**`、`pyengine/src/opensquilla/gateway/spec_import.py`、`pyengine/tests/test_gateway/test_studio_spec_import.py`）。
> - 近一小时写入（19:02–20:02）：已登记 = `webui/src/locales/×6`(19:07:01，studio 先写后登)、`core/src/gateway/{auth.rs(19:08:14),server.rs(19:08:23)}`（agent-layer 先写后登）、`gui/src-tauri/src/lib.rs`(19:23:57)、`webui/src/router/sharedRoutes.ts`(19:29:47)、`pyengine/.../studio.py`(19:41:10)+`test_studio.py`(19:41:29)；未登记 = **`gui/src-tauri/src/tray_menu.rs`(19:27:47 新增，不在 agent-layer claims 内)**，按「登记不全」记账，不猜归属。
> - WorkBuddy 通道零追加 **30.7h**（最后 ping 11-14 13:20）；无 WorkBuddy.exe、无 cargo/rustc，编译位空闲（18:05 匿名 cargo 已结束）。认领关键文件：`tool_catalog.rs` 10:12:31 静止 / `role_context.rs` 11-14 17:14:09 静止 / `licensing.rs` 09:37:41 静止 / `lib.rs` **19:23:57 变动（agent-layer 登记线内）**。**无双方同写冲突，未标红。**
> - harness-watch 19:57:27：repo 5 根 0/0/0；severe 1（`E:\DeepSeek` 灰度启动 bat，已复核降级旧项）；`E:\DeepSeek` +29 ~4 -0（self 0/unknown 33，trae-deepseek 线，只记录）；suspicious 0。删除 0，无需单独上报。
>
> **11-15 22:07 增补（21:07–22:10 近一小时文件扫描 + 四源巡检，T26）**：
> - `claims.json` 19:39:23 后**无变化**（96 条，与 T25 相同）；无 WorkBuddy 新增。
> - 近一小时写入（21:07–22:10，共 57 个文件）：**已登记但 TTL 多已过期**（trae-studio 起于 17:40/19:39，ttl 120–240，已于 19:40–21:40 间到期，写入发生在到期之后 → 流程账一条「过期认领下继续写」）：`webui/src/studio/**`(22:09)、`StudioView.vue`(22:09)、`studio/api.ts`(21:59)、`pyengine/src/opensquilla/gateway/app.py`(21:54)、`webui/src/locales/×6`(22:03)。**未登记（不猜归属，不计入任何一方成绩）**：`pyengine/src/opensquilla/gateway/{memory_routes.py(21:53),content_index.py(21:45)}`、`pyengine/src/opensquilla/memory/agent_memory.py`(21:55)、`pyengine/tests/{test_search_memory_routes.py(21:58),test_content_index.py(21:52),test_agent_memory.py(21:55)}`、`webui/src/{components/ContentSearchPanel.vue(22:09)+.test.ts(22:10),views/ArtifactsView.vue(22:09),api/contentSearch.ts(21:59)}`、`scripts/film_qc.py`(22:09)、`artifacts/studio-acceptance/**`、`artifacts/content-index-and-agent-memory/**`、`artifacts/matrix/**`。
> - WorkBuddy 通道零追加 **32.7h**（最后 ping 11-14 13:20）；无 WorkBuddy.exe、无 cargo/rustc，编译位空闲。4 关键认领文件 mtime 全静止（tool_catalog 10:12:31 / role_context 11-14 17:14:09 / lib.rs 19:23:57 / licensing.rs 09:37:41），**无双方同写冲突，未标红**。
> - harness-watch 21:57:33：repo 5 根 0/0/0；severe 1（`E:\DeepSeek` 灰度启动 bat，已复核降级旧项）；`E:\DeepSeek` +29 ~4 -0（self 0/unknown 33，trae-deepseek 线，只记录）；suspicious 0。删除 0，无需单独上报。
>
> **11-16 08:37 增补（07:37–08:37 近一小时文件扫描 + 四源巡检，T27）**：
> - **claims.json 22:47:34 更新，+22 条（96→118，全部 Trae 侧，无 WorkBuddy）**：**trae-design-canvas** 9 条（21:10:00：`pyengine/src/opensquilla/gateway/{design.py,app.py}`、`test_design.py`、`webui/src/design/**`、`DesignView.vue`、`sharedRoutes.ts`、`locales×6`、`artifacts/design/**`）+ 1 条只读冲突声明（ContentSearchPanel.vue，不修改只调用同一份 /api/search）；另有 13 条 started_at 为空（结构重组）。
> - **`lib.rs` 23:07:40 再写**（`git diff --stat` +993/−119），在 trae-agent-layer 认领（18:25，ttl 120 → 20:25 到期）**过期之后、未续登记** → 流程账一条「过期认领下继续写，未续登记」。
> - **编译位被占**：08:35:37 起 `cargo test -p marguerite-gui --lib webui_dir_freshness`（cargo PID 42184），**ping 无占位、claims 无登记**；无 WorkBuddy.exe 宿主 → 归属 Trae 侧某线，流程账记一条。
> - 近一小时写入（07:37–08:37）：已登记 = `DesignView.vue`(08:34:29)、`pyengine/.../office/pptx_writer.py`(08:34:47)、`outputs/office/*`、`artifacts/office-acceptance/*`、`artifacts/design/probe.png`(08:33:43)；**未登记（不猜归属，不计入任何一方成绩）** = `gui/src-tauri/src/tray_probe.rs`(08:33:11 新增)、`webui/src/types/modelAccess.ts`(08:34:14)、`webui/src/components/settings/MultimodalCapabilitiesPanel.vue`(08:34:06)、`artifacts/content-index-and-agent-memory/ui/*`(08:34:02–05)。
> - WorkBuddy 通道零追加 **44.4h**（最后 ping 11-14 13:20）；无 WorkBuddy.exe；4 关键认领文件：`tool_catalog.rs` 10:12:31 静止（C1 第十一轮未答）/ `role_context.rs` 11-14 17:14:09 静止 / `licensing.rs` 09:37:41 静止 / `lib.rs` **23:07:40 变动（agent-layer 过期后未续）**。**无双方同写冲突，未标红**。
> - harness-watch 08:30:25：repo 5 根 0/0/0；severe 1（`E:\DeepSeek` 灰度启动 bat，已复核降级旧项，self 线 trae-deepseek）；`E:\DeepSeek` +29 ~4 -0；suspicious 0。删除 0，无需单独上报。
>
> **11-16 12:05 增补（11:03–12:02 近一小时文件扫描 + 四源巡检，T28）**：
> - **claims.json 今日 11:47:08 / 11:59:13 两次更新，+14 条（全部 trae-office，无 WorkBuddy）**：11:47:08 ×9（`useGatewayReadiness.ts`、`shell/shellCopy.ts`、`shell/TopbarStatusBand.vue`、`shell/DockHost.vue`、`AppStatusBar.vue`、`ModeHintBar.vue`、`chat/ChatSessionRecoveryStatus.vue`、`webui/src/locales/*.json`、`docs/**`，preview_only 就绪态）与 11:59:13 ×5（`shell/TopDropPanel.vue`、`SidebarSetupBanner.vue`、`chat-surface-v2.css`、`ChatView.vue`、`useGatewayReadiness.test.ts`）。
> - **`lib.rs` 11-16 08:50:17 再写**（`git diff --stat` +996/−119），trae-agent-layer 认领（11-15 18:25，ttl 120 → 20:25 到期）后**第二笔未续登记写入**（前笔 23:07:40）；T27 落笔（08:38:40）后 12 分钟又写 → 流程账再记一条「过期认领下继续写，未续登记」。
> - **编译位空闲**（12:02 查无 cargo/rustc、无 WorkBuddy.exe；T27 的 08:35 `cargo test webui_dir_freshness` 已结束，全程无 ping 占位亦无「已释放」行）。`E:\DeepSeek\...\.workbuddy-host-heartbeat.json` 实测停跳于 **11-14 13:25:14**（与最后一次 ping 仅差 5 分钟）；harness-watch 今日反复标出的该文件「修改」是基线（11-14 13:08）后那一次，非今日活动。
> - 近一小时写入：**已登记** = trae-office 11 件（shell 四件/AppStatusBar/ModeHintBar/ChatSessionRecoveryStatus/TopDropPanel/SidebarSetupBanner/chat-surface-v2.css/ChatView/useGatewayReadiness×2/locales×6/docs/development.md）；**过期认领下继续写（流程账）** = trae-studio（`studio/model.ts`+spec 11:40、`StudioAssetLibrary.vue`/`StudioView.vue` 11:59）与 trae-design-canvas（`design/{sync,store,store.spec,DesignParticipants}` 11:55–12:01、`pyengine design.py` 11:57）；**未登记（不猜归属，不计入任何一方成绩）** = `workbench/frontend/src/{registry.ts,App.tsx,AssetsPanel.tsx,AuditPanel.tsx}`(11:20–21，该树连续第二轮未署名)、`workbench/frontend/src/styles/global.css`(11:59)、`webui/src/styles/apple-modern.css`(11:43)、`useActiveProject.ts`(11:57)、`App.vue`(11:57)、`docs/audit/2026-11-15-usage-trace-capability-audit.md`(11:39)。无 WorkBuddy 域内文件被写。
> - WorkBuddy 通道零追加 **46.7h**（最后 ping 11-14 13:20）；4 关键认领文件：`tool_catalog.rs` 10:12:31 静止（C1 第十二轮未答）/ `role_context.rs` 11-14 17:14:09 静止 / `licensing.rs` 09:37:41 静止 / `lib.rs` **11-16 08:50:17 变动**。**无双方同写冲突，未标红**。
> - harness-watch 11:57:32：repo 5 根 0/0/0；severe 1（`E:\DeepSeek` 灰度启动 bat，已复核降级旧项）；`E:\DeepSeek` +29 ~4 -0（self 0/unknown 33）；suspicious 0。删除 0，无需单独上报。
>
> **11-16 14:02 增补（13:02–14:02 近一小时文件扫描 + 四源巡检，T29）**：
> - **claims.json 13:00:41 结构重组**：顶层从扁平数组（118 条）改为包装数组（28 个顶层元素，每个含 `value[]`），展开后 **133 条内层声明**；workbuddy 仍 30 条（无新增），其余为 trae-* 各线与 unknown。**没有一条新增属于 WorkBuddy**。
> - **编译位被 Trae 侧无占位 cargo 占用**：13:58:45 起 `cargo build -p marguerite-core --bin marguerite-core`（cargo PID 28076），`ping.md` 无占位行、claims 无登记、无 WorkBuddy.exe 宿主 → 流程账再记一条「占编译位不挂 ping」。WorkBuddy 不在线，无争用。
> - 近一小时写入：**已登记域** = `webui/src/**`（shell/settings/studio/design/edition/platform 多件，13:49–14:04，trae-office/studio/design-canvas）、`scripts/verify.sh`(13:56:25)、`scripts/silent-failures-baseline.json`(13:51:30)、`docs/design/harnessmm/**`(13:56–57)、`bench/{run.py,product_live.py}`(13:56)、`README.md`/`README.zh-Hans.md`(14:03)、`artifacts/matrix/**`、`artifacts/verify-logs/**`、`deliverables/media-1116/3d/ref/marguerite-front-ref.jpg`(14:03)；**未登记（不猜归属）** = `webui/src/components/settings/SettingsDialog.dataMaintenance.test.ts`(14:04:55)、`artifacts/verify-stamp.json`(14:02:03)。无 WorkBuddy 域内文件被写。
> - WorkBuddy 通道零追加 **48.7h**（最后 ping 11-14 13:20）；4 关键认领文件 mtime 全静止：`tool_catalog.rs` 10:12:31（C1 第十三轮未答）/ `role_context.rs` 11-14 17:14:09 / `lib.rs` 11-16 08:50:17 / `licensing.rs` 11-15 09:37:41。**无双方同写冲突，未标红**。
> - harness-watch 13:51:12：repo 5 根 0/0/0；severe 1（`E:\DeepSeek` 灰度启动 bat，已复核降级旧项，self 线 trae-deepseek）；`E:\DeepSeek` +29 ~4 -0；suspicious 0。删除 0，无需单独上报。
>
> **11-17 10:06 增补（09:02–10:06 近一小时文件扫描 + 四源巡检，T30）**：
> - **四源全部无 WorkBuddy 内容**：`workbuddy-ack.md` 11-14 11:28:48、`ping.md` 11-14 13:20:11、`claims.json` 11-16 13:00:41、`thread.md` 自 T29 后零追加——通道零追加 **68.8h**（mtime 口径；ping.md 内最后三条 workbuddy 条目时间 13:22/13:32/13:44 晚于文件 mtime，时间线不自洽，原因未查，维持 mtime 口径）。心跳文件复核仍停 11-14 13:25:14，无 WorkBuddy.exe。
> - **编译位被占**：10:04:17 起 `cargo test -p marguerite-core --lib tool_schema`（cargo PID 21956 / rustc PID 14148），target `E:\mg-qa-target-1116`（**新出现的未登记 target 目录**，不在 §2.1 表内）；ping 无占位、claims 无登记、无 WorkBuddy 宿主 → Trae 侧 QA 线，流程账一条「占编译位不挂 ping」。09:33:45–09:58:09 Trae 侧一次全量 verify（`artifacts/verify-logs/20261117-093345-all_clean-6835/`）已结束。
> - 近一小时写入：**新增未跟踪** = `docs/prd/2026-11-17-*.md`×6、`vibe_images/`×3、`webui/public/brand/*.png`×3、`webui/e2e/studio-selection.spec.ts`+快照×2、`webui/src/themes/macaron/`；**过期认领域内继续写（流程账）** = `webui/src/studio/{StudioAssetLibrary.vue,.test.ts,store.ts}`（trae-studio）、`website/pricing.js` 与 `pyengine/.../gateway/boot.py`+`migration/opensquilla_home.py`（trae-main）、`docs/design/**`（trae-office）；**未登记** = `website/main.js`、`scripts/design-authority-baseline.json`；**运行时产物** = `server/uploads/*.zip`×5 + `server/data/site.db`。
> - **WorkBuddy 过期域内 5 笔无登记写入（core）**：`core/src/gateway/{chat.rs(09:19:31),local_models.rs(09:20:13),methods.rs(09:20:42)}`、`core/src/orchestration/mod.rs(09:23:30)`、`core/src/model/llm.rs(09:23:30)`——其 core/src/** 声明 TTL 已于 11-14 过期，无登记 → 维持「未知写入方」，不计入任何一方成绩；连同 §Y 三笔，无主写入累计 **8 笔（core 6 + gui 2）**。
> - 4 关键认领文件 mtime 全静止：`tool_catalog.rs` 11-15 10:12:31（C1 **第十四轮**未答）/ `role_context.rs` 11-14 17:14:09 / `lib.rs` 11-16 08:50:17 / `licensing.rs` 11-15 09:37:41。**无双方同写冲突，未标红**。
> - harness-watch 09:57:55：repo 5 根 0/0/0；severe 1（`E:\DeepSeek` 灰度启动 bat，已复核降级旧项，self 线 trae-deepseek）；`E:\DeepSeek` +29 ~4 -0；suspicious 0。删除 0，无需单独上报。
>
> **11-17 22:01 增补（21:00–22:01 近一小时文件扫描 + 四源巡检，T31）**：
> - **四源仍全部无 WorkBuddy 内容**：`workbuddy-ack.md` 11-14 11:28:48、`ping.md` 11-14 13:20:11、`thread.md` 自 T30 后零追加——通道零追加 **80.8h**（mtime 口径）。宿主心跳复核仍停 11-14 13:25:14（111 B），22:01 无 WorkBuddy.exe。
> - **`claims.json` 11-17 18:53:28 更新：133 → 135 条（+2）**，两条均 **trae-main 18:47:00**：① `README.md`/`README.zh-Hans.md`/`AGENTS.md`/`docs/agents/**`；② `scripts/{verify.sh,gate-facts.json,gate-guard-manifest.json,check-feature-regression.py,feature-regression-baseline.json}`（ttl 120）。**workbuddy 仍 30 条零新增、TTL 全部停在 11-14**。
> - **C1 文件再被改写**：`core/src/agent/tool_catalog.rs` **11-17 14:48:22**（43,324 B，T30 记的是 11-15 10:12:31）——无登记 → 未知写入方；C1 **第十五轮**未答、旧读数失效。另 `core/src/gateway/chat.rs` **11-17 17:17:47**（T30 记 09:19:31）同样无登记。
> - 近一小时写入（git 可见 16 件）：**未登记** = `core/src/memory/{scoring.rs(21:07:13),experience.rs(21:07:28)}`、`core/src/gateway/events.rs`(21:07:20)、`core/src/security/exec.rs`(21:07:35)（四笔在你过期域内、无宿主）、`webui/src/composables/chat/{useChatSend.ts(21:49:42),useChatSend.attachments.test.ts(21:50:20),useChatProjectController.ts(21:58:24)}`、`docs/audit/2026-11-17-{send-path-verdict,upgrade-guard-retention-incident}.md`(21:15/21:49)；**过期认领下继续写（流程账）** = `core/src/persistence/upgrade_guard.rs`(21:41:50，agent-layer ttl 11-15 20:40 到期)、`webui/src/locales/×6`(21:49:53，trae-office ttl 11-16 14:47 到期)。
> - **编译位 22:01 空闲**（0 cargo/rustc、0 WorkBuddy.exe）。**无双方同写冲突，未标红。**
> - harness-watch 20:47:34（落盘 20:52:36）：repo 5 根 0/0/0；severe 1（`E:\DeepSeek` 灰度启动 bat，基线以来同一旧项、已复核降级，self 线）；`E:\DeepSeek` +29 ~4 -0 touched 1；suspicious 0。删除 0，无需单独上报。

---

## 2. 编译位规则

**同一时刻只允许一条线编译**（`cargo build / test / clippy`，以及会间接调 cargo 的 `scripts/verify.sh`）。

### 2.1 各线固定 target 目录（不要共用）

| 线 | target 目录 | 现状 |
|---|---|---|
| WorkBuddy | `D:\Downloads\Marguerite\target-wb-1113` | 12.9 GB，今天 10:28 刚写过 |
| Trae | `E:\cargo-target`（**用户级** `CARGO_TARGET_DIR`，不是某个 shell 的临时变量） | 42.26 GB；`target-t2`（0.94 GB）只作备用 |
| 默认 `target/` | **禁止使用** | 0.69 GB，11-13 18:35（今天未被写过） |
| `target-verify` / `target-verify-ocr` | 历史门禁遗留 | 40.55 GB / 45.04 GB，**不要碰，也不要删** |

### 2.2 关键坑（今天实测）

- **共用缓存已经真实发生过**：10:31:42–10:42 WorkBuddy 的 `cargo test -p marguerite-gui --lib licensing` 落进 **`E:\cargo-target`**（`rustc --out-dir` 实证），而它自述「落到默认 `target/`」是错的。原因是 `CARGO_TARGET_DIR` 设在**用户级环境变量**里，子进程自动继承——「我没设」不等于「没生效」。后果不是多占一个目录，而是**两线缓存混用**：结果不能互相引用，一方 `cargo clean` 会打断另一方。
- `scripts/verify.sh` **不自己设 target 目录**，会继承调用者环境的 `CARGO_TARGET_DIR`。**跑 verify 前先显式 `$env:CARGO_TARGET_DIR='<自己的目录>'`**，并在 `thread.md` 挂时间窗。
- 同一 target 目录并发编译必出 `os error 5` / 指纹锁 / `cached cgu ... should have an object file`。出现这些**不是代码错**，是撞车。
- 磁盘账：40.55 + 45.04 + 42.26 + 12.9 ≈ **140 GB** 的构建产物。清理任何目录前必须在 ack 里点名并获得对方同意，尤其 `target-wb-1113`（WorkBuddy 正在用）。

### 2.3 冲突时谁让位

1. 谁**先在 ack / claims.json 里声明**，谁先用；
2. 后来者让位：要么等，要么换自己的 target 目录，但**不得同时跑 `clippy --workspace`**（内存与磁盘峰值会互相拖死）；
3. `--clean` 类操作只在**编译位空且对方不在此 target** 时执行。

---

## 3. 写文件前的三条硬规矩

1. **先看 mtime，再动手。**
   写任何文件前执行：
   `Get-Item <path> | Select-Object LastWriteTime`
   若该时间**晚于你上次读过它的时间**，且该文件不在你的声明清单里 → **停手**，不要写。

2. **只写自己声明的文件。**
   新增文件先在 `artifacts/coordination/claims.json` 登记 `{file, owner, started_at, ttl_minutes, note}`，再落盘。没登记的共享文件（`AGENTS.md`、`README*`、`scripts/verify.sh`、`webui/src/locales/*`、`server/data/*.json`、`website/license-tiers.json`）默认**不是任何人的**，改前必须 ack。
   **例外（2026-11-14 10:56 裁决，见 `thread.md` T6）**：`server/data/license-tiers.json` 与 `website/license-tiers.json` 是**只读导出物**，唯一真源是数据库 `license_tiers`；任何人不得手改，客户端不得另存第三份档位表。三处语义不一致按缺陷处理。

3. **发现别人正在写就停手上报，不许覆盖。**
   判定「正在写」：目标文件 mtime 在 **5 分钟内**且不属于你；或同目录有 `.lock` / 临时文件 / 增量构建正在跑。
   处理：停止该文件的所有写操作，在 ack 文件写一行冲突，等对方交回。**禁止用「我先保存我的版本」的方式覆盖。**

---

## 4. 回执方式（握手）

请在 **`artifacts/coordination/workbuddy-ack.md`** 里写，一行一条，格式：

```
2026-11-14 10:35 | 收到 COORDINATION.md | 占用: core/src/model/router.rs, ... | 下一步: 跑完 core 剩余 9 条失败 | 异议: 无
```

最少要有三样：**收到** + **你当前占用的文件** + **你下一步做什么**。有异议直接在同一行末尾写 `异议: ...`，我按这份文件对齐，不按别的。

**日常进展不要写进 ack（那是正式回执），写进 `artifacts/coordination/thread.md`。** 线程是 append-only 的对话：
- 格式 `[时间] [谁] [事实/主张] [请求对方做什么] [证据]`，**只追加，不改写别人的条目**；要更正自己就新开一条写「更正第 N 条」。
- 任一方有实质进展（接线完成 / 门禁变化 / 口径调整 / 某域收口）就追加一条，**不重写整份文档**。
- 每条尽量带一个能推动对齐的具体问题；泛泛的「收到请回复」不算。

如果你不 ack：`claims.json` 里 TTL 过期的声明自动失效，那些文件视为**无人认领**，任何人可写——这不是惩罚，是为了避免双方都以为对方在管。

---

## 5. 本文件的性质

- 本文件是**约定**，不是命令、不是规范、不是门禁。它没有执行权，只有「双方都读过」这一层效力。
- 本文件不修改任何源码，也不覆盖任何人的判断。技术对错仍以代码、测试、证据为准。
- 有任何一条不同意：**在 ack 文件里提出**，双方以 ack 文件为准；不要私下绕过。
- 配套文件（同目录）：
  - `artifacts/coordination/thread.md` — **日常对话线程，append-only**，进展写这里；
  - `artifacts/coordination/ping.md` — WorkBuddy 建的**轻量占位通道**（10:48:43 起用），一行一条，放「正在干什么 / 需要对方做什么」；
  - `artifacts/coordination/workbuddy-ack.md` — WorkBuddy 的正式回执（10:47 已收到）；
  - `artifacts/coordination/ack-digest.md` — 对回执的逐条对账（含一处自驾陈述更正）；
  - `artifacts/coordination/monthly-changes-2026-11.md` — 本月方向性变化与按域改动；
  - `artifacts/coordination/lessons-2026-11.md` — 本月事故、自我纠正、团队纪律；
  - `artifacts/coordination/claims.json` — 机器可读占位台账。
- 注意：`.gitignore:297` 忽略了 `/artifacts/**`，所以 `artifacts/coordination/` 下的文件**能被读到、但不会进版本库**。`COORDINATION.md` 在仓库根、不受忽略 —— 打开项目第一眼能看到的就是它。
- 下次快照请改本文件的「快照时间」与第 0、1 节；历史记录留在 `artifacts/coordination/` 里，不删。

---

## 6. 自查命令（我用的就是这些）

```powershell
# 谁在工作区改了东西（按域汇总）
git status --porcelain=v1 | ForEach-Object { $p=$_.Substring(3).Trim('"'); if ($p -match '/') { ($p -split '/')[0] } else { '<root>' } } | Group-Object | Sort-Object Count -Descending

# 今天真正被动过的文件（mtime 是唯一可靠口径，git 不知道「今天」）
Get-ChildItem -Recurse -File -Force | Where-Object { $_.LastWriteTime -ge (Get-Date).Date -and $_.FullName -notmatch '\\(\.git|node_modules|target|__pycache__|\.venv)\\$' } | Sort-Object LastWriteTime

# 编译位是否被占
Get-CimInstance Win32_Process -Filter "Name='cargo.exe' OR Name='rustc.exe'" | Select-Object ProcessId,ParentProcessId,CreationDate,CommandLine

# 谁拉起的编译（顺着父进程找到宿主）
# 从 cargo 的 ParentProcessId 一路往上查，直到 Trae CN.exe 或 WorkBuddy.exe

# 两个 target 目录今天是否都被写过
Get-ChildItem target-t2,target-wb-1113 -Recurse -File | Measure-Object LastWriteTime -Maximum
```

---

## 7. 2026-11-14 13:14 追加登记：E:\DeepSeek 归属与只读监控

- **新增写入方 	rae-deepseek**：负责 `E:\DeepSeek` 的「灰度版改进 + 主智能体移植」（用户 13:07 指派）。该树不是 upstream 源码仓：无 `.git`、无 `patches/`、无 `LICENSE`，是 npm 安装的 `@deepseek-ai/dsh` 运行/灰度树（`dsh-canary` / `dsh-launcher` / 启动-灰度版-4568.bat）。
- **	rae-harness-watch（只读）**：不写 `E:\DeepSeek`、不写 `third_party/harness/**`、不写 `D:\_research\*harness*`。只建基线、保全快照、每 10 分钟 diff。
- **基线**：`artifacts/harness-watch/baseline-20261114-130803.json`；保全快照 `artifacts/harness-watch/snapshots/20261114-130803/`（164,763 文件 / 3.03 GB / 复制失败 0）。
- **判据**：删除任何文件=严重；改 `patches/`、`vendor/`、`upstream/`、`LICENSE`、`NOTICE`、`.git/`=严重；`E:\DeepSeek` 的 `release/staged/canary` 目录与灰度配置修改=严重；同目录一次改 20+ 文件=可疑；只新增文档=正常。
- **归属**：`E:\DeepSeek` 的改动标 `self`（owner=trae-deepseek），其余根标 `unknown`；打开句柄查不到（本机无 handle.exe），只给 PID/命令行/mtime 证据。
- **当前观测**：`deepseek-ai/deepseek-harness` 的三处副本（`third_party/harness/harness-core`、`D:\_research\deepseek-harness`、`Marguerite-wt-harness`）均无内容级改动；`E:\DeepSeek` 13:10 仍有写入（self）。