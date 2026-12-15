# Marguerite 会话记录与项目实况（2026-11-29）

> 写于 2026-11-29 15:10（Asia/Shanghai）。发版验证仍在进行，本文是此刻的快照。
> 只写文件，不 commit，不改仓库源码。所有代码改动都**未提交**。

## 1. 这一路做了什么（按时间）

| 时间 | 事项 | 结果 |
|---|---|---|
| 上午 | 扫描本机各 AI 工具里与「玛格丽特 / marguerite」有关的记录（Trae 各版本、Qoder、AutoClaw、ZCode、Marvis、豆包、ima、WorkBuddy AI、Gemini、Gemini Pro、Concord；豆包浏览器除外） | 11,792 文件 / 40.5 MB，移到 `D:\Downloads\Marguerite-records\ai-tool-records-2026-11-29\`（report.md、matches.jsonl、chat/、scan_ai_tools.py）；索引在 `D:\Downloads\Marguerite-records\README.md`；仓库内只留指针 `docs/research/ai-tool-records-2026-11-29.md` |
| 命中数 | Trae CN 3534、WorkBuddy 4280、Qoder 1002、豆包 850、ZCode 347、AutoClaw 80、Marvis 74、TRAE SOLO CN 58、Trae 6；Gemini / Gemini Pro / Concord / ima 无相关记录 | — |
| 上午–11:49 | 安卓 APP 1.1.0 从零重写（单 Activity + Compose + Material3，旧 Java 壳移到 `mobile/android/legacy-java-shell/`），修约 5 轮 Kotlin 编译错误与一个真 bug（点「开始使用」不进首页） | `assembleDebug` / `assembleRelease` BUILD SUCCESSFUL，`apksigner verify` 通过 |
| 11:49 | 模拟器（手写 AVD `mq361`，android-36.1 x86_64，WHPX）装 release 包实测 | 6 页引导、五个页签、会话回复、暗/亮主题正常；截图 `D:\Downloads\Marguerite-records\shots\01–08`；logcat 无 FATAL。未做单元测试、未做真机 |
| 11:04–12:29 | 发版闸门首轮 `bash scripts/verify.sh --clean --release`（日志 `verify-release-2026-11-29.log`） | 62 PASS / 8 FAIL |
| 12:10–12:37 | 你选择「修回去：恢复被删的测试和断言，再打包」，28 项仓库红全部修完并逐项复验（见 §3） | 单项全绿 |
| 12:35–12:55 | run2（`verify-release-2026-11-29-run2.log`） | core 单测 6612 过 2 红（两条都是测试自身不密闭），带红即弃，12:55 主动停掉 |
| 12:57–13:57 | run3（`verify-release-2026-11-29-run3.log`，带 updater 签名环境变量） | 291 PASS / 2 FAIL（webui e2e 一条 + 全量构建门禁被文件占用）；13:57 主动停掉 |
| 13:57–14:31 | 定位并修 e2e 红（对话页首屏贴底后被自动补页拽回中部） | 对话相关 6 个 spec × 3 轮 30/30 全过；vue-tsc 0 |
| 14:32 | 起 run4（`verify-release-2026-11-29-run4.log`） | **被拒**：并行任务 14:27 起了 `verify.sh --clean --all`，占着工作区单例锁 |
| 14:27–现在 | 并行任务的全量检查 r4（`verify-all-2026-11-29-r4.log`） | 15:07 时 278 PASS / 1 FAIL（core 单测一条负载相关偶发，见 §4）；仍在跑 |

## 2. 记录收集

- 位置：`D:\Downloads\Marguerite-records\ai-tool-records-2026-11-29\`（report.md 是总报告，matches.jsonl 是逐条命中，chat/ 是聊天原文片段）。
- 仓库里只有指针文档，没有把 40 MB 记录塞进仓库。
- 并行设计任务已交付的记录/盘点文档在 `storage://user`：`Marguerite-桌面真相盘点与三端设计落地-2026-11-29.md` 等，可一并看。

## 3. 仓库改动清单（全部未 commit）

### 3.1 为了「修回去」而改（治理闸门 28 红）
- `docs/design/page-atlas/devices.md`：`MainActivity.java` → `MainActivity.kt`（文档链接闸门）。
- `core/src/tools/{code_video,manim_video,web_video}.rs`：恢复被 11-09 整树提交误删的 `#[ignore] real_*_end_to_end` 测试；`webui/src/components/island/world3d/gdd/gddHotReload.{ts,test.ts}` 从 origin/master 恢复（断言强度闸门）。
- `core/src/orchestration/plan/mod.rs` Drop 守卫 3 处 unwrap → `if let`；`agent/sparse_activation.rs`、`gateway/attachments.rs`、`events/bus.rs`、`plan/mod.rs` 的 `let _ =` 改显式 `tracing::debug!`；`webui/src/components/chat/MarginNote.vue` 断点 767→768（设计权威闸门，13 pass / 0 regression）。
- 硬编码基线：prune 3 条失效 `latest/download/MargueriteDownloader.exe`，add 3 条 `releases/download/v0.2.25/...`（2026-11-29 至 2026-12-29），`baseline_cap` 983→986，证据 `docs/design/2026-11-29-hardcoded-baseline-prune.md`；`server/app/admin_static/admin.js`、`server/app/ecosystem/api.py` 两处误报改写。
- `core/src/orchestration/mod.rs` 测试改为断言「报告 + ### 参考原文 + [S1] 引用」新契约。
- `core/src/memory/injection_evidence.rs:92` clippy `&format!` 去 `&`。
- `pyengine/tests/test_gateway/test_webui_sources_row_static.py` 改 i18n 契约；`workbench/backend/marguerite_workbench/tests/test_research_protocol.py` mock 结构与期望补齐；`server/tests/test_ecosystem.py` 三条用例修回（付费 app 交付尾巴、目录基线 3/5、付费详情不露直链）。
- webui：`ChatMessageList.vue` 接回 `useDynamicWindow` 虚拟窗口（11-09 误删，ChatView 一直在传 `scroll-container`）；`AssistantMessage.vue` 成功工具调用也挂回执；`gddHotReload.ts` catch 加 `console.warn`；`skillScenes.ts` 登记 `examples` / `readonly-code-quality`；`ChatView.fork-transition.test.ts`、`AssistantMessage.tool-state-scope.test.ts` 修测试自身。
- 测试基线刷成 core 6614/0/42、webui 6531→6534/0（`README.md`、`README.zh-Hans.md`、`docs/agents/02-build-and-test.md`）。

### 3.2 测试不密闭（run2 两条红）
- `core/src/gateway/memory.rs`：`open_ledger_stays_inside_injected_config_dir` 加 `crate::tests::test_serialization::lock_blocking()`（`MARGUERITE_DATA_DIR` 是进程级环境变量，并发用例会互相改）。
- `core/src/harness/subagent.rs` 测试 helper `manager()`：模型端点指向 `http://127.0.0.1:9` 并清空 key，不再打真实云端（原先 BYOK 密钥会发 401，与 200ms 超时赛跑）。
- 验证：`19 passed; 0 failed in 1.51s`；run3 core lib `6614 passed; 0 failed; 42 ignored`。

### 3.3 对话页首屏贴底（run3 e2e 红，14:31 修完）
- 根因：首屏先 `scrollTop = scrollHeight`，此刻行还是估算高度（120px），实测变高（约 300px）后同一 scrollTop 落在会话中部；历史层 `useChatHistory` 自动补更早分页时又按「第一条可见消息」锚定，把视图拽回中部；虚拟窗口 `useDynamicWindow` 没有贴底保持。
- 改动：`webui/src/composables/useDynamicWindow.ts`（贴底标志：到底边置位、非贴底 scroll 事件清除、程序贴底先置 `expectPinEvent`；高度/视口变化后下一帧重新贴底；新增 `scrollToBottom()` / `isPinnedToBottom()`，挂载时登记到容器）；新文件 `webui/src/utils/chat/liveEdgePin.ts`（WeakMap 登记，`pinToLiveEdge(container)`，未登记时退回原生写法）；`webui/src/views/ChatView.vue` 输入区贴底与 `webui/src/composables/chat/useChatComposerController.ts` 的 `scrollToBottom` 改走 `pinToLiveEdge`；`useChatHistory.ts` 新增 `isPinnedToBottom` 选项，贴底时补页不锚定；`ChatMessageList.vue` 暴露 `isPinnedToBottom`。
- 验证：`floating-composer`、`chat-markdown-images`、`chat-theme`、`meta-ribbon`、`deliverables`、`artifact-preview` 6 个 spec，workers=2 连跑 3 轮，各 30/30 全过；`npx vue-tsc --noEmit` 0 错；`useDynamicWindow.test.ts` + `chat-surface-v2.virtual.contract.test.ts` 5 过。测试与断言一条没改弱，临时调试钩子已全部移除（spec 文件与提交版一致）。
- 教训：e2e 网关托管的是 `webui/dist`，改源码必须先 `cd webui && npm run build`（约 2.5 分钟）再跑；调试要用 `E:\cargo-target\debug\marguerite-core.exe` 的副本，否则会把 `cargo build` 卡成 os error 32（run3 那条「全量构建」红就是这么来的，不是代码问题）。

### 3.4 core 单测负载偶发（并行任务 r4 的红，14:52 修）
- `core/src/tests/team_kernel_e2e.rs` 的 `real_team_run_requires_independent_review_for_done_verified`：宿主审批轮询只等 5s，机器繁忙时（r4 那轮单测跑了 534s，平时 360s）审批还没登记就超时，用例被误判。上限改到 30s（与 `turn_timeout_secs` 对齐），断言不变。同文件另一条同模式用例未动。
- 这条改动还没单独复验（r4 占着 cargo），run4 会覆盖。

### 3.5 安卓与文档
- `mobile/android/`（未跟踪）：Compose 版源码、`README.md`、`.gitignore` 追加 `/mobile/android/build/`、`.gradle/`、`local.properties`、`.kotlin/`；签名密钥库 `mobile/android/build/marguerite-release.jks` + `build/keystore.properties`（已 git-ignore，**需自行备份到仓库外**；证书 SHA-256 `2d08ab0deb8765acfa2c510b947d720f72ef1b38653b163c7e48922e30c2bb38`）。
- `release/Marguerite-0.2.25-release-notes.md` 的字节数/哈希改成实际值。
- 并行任务回推（同在工作树，未 commit）：安卓 1.2.0、webui 对话日期分隔（`messageTime.ts`、`useChatRenderedMessages.ts`、`ChatMessageList.vue` `.chat-day-separator`、六语言包、2 个测试、`scripts/change-ownership.json`）、`docs/design/2026-11-29-mobile-1.2.0-and-chat-day-separator.md`、官网同步；`core/src/harness/subagent.rs` 还有它的 worktree-path 断言改动。**这些都保留着，没动。**
- `skills/examples/`、`skills/readonly-code-quality/` 是并行任务新建的未跟踪目录，不要删。

## 4. 各轮检查结果

| 轮次 | 命令 | PASS / FAIL | 红在哪 |
|---|---|---|---|
| 首轮 | `--clean --release`，11:04–12:29 | 62 / 8 | 7 条治理红（已修）+ `发布构建` 末尾 updater 签名缺私钥 |
| run2 | `--clean --release`，12:35–12:55 | — | core 单测 6612/2（memory.rs、subagent.rs，测试不密闭，已修）；带红主动停 |
| run3 | `--clean --release`，12:57–13:57 | 291 / 2 | webui e2e `floating-composer.spec.ts:415`（已修）；`全量构建门禁` os error 32（我占文件，环境问题）；主动停 |
| run4 | `--clean --release`，14:32 | 被拒 | 工作区单例锁被并行任务 r4 持有 |
| r4（并行任务） | `--clean --all`，14:27–进行中 | 278 / 1（15:07） | core 单测 `real_team_run_requires_independent_review_for_done_verified`（已改 30s） |

单项复验已全绿：clippy workspace 0；pyengine 网关契约 0；workbench 117 过；server 3139 过 / 11 skip；vitest 6534 过 / 0 红（701 文件）；vue-tsc 0；基线对账 PASS；设计权威 13/0；断言强度 PASS；文档链接 1467 PASS；硬编码 hits=1281=baseline、new=0。

## 5. 安装包位置

- 安卓 1.1.0：`D:\Downloads\Marguerite\release\Marguerite-Android.apk`（11,075,941 B，SHA-256 `c3884e7c2839c3733a8029688c5efb6a8141e4b63b52db281aa4d76a6a928964`）+ `release\SHA256SUMS-android-1.1.0.txt`；已发布 `storage://user/Marguerite-Android.apk`。
- 安卓 1.2.0（并行任务交付）：`storage://user/Marguerite-Android-1.2.0.apk`（10,930,095 B，sha256 `b6cc9df8…33edf`，apksigner 通过）。
- 桌面 0.2.25（11-26 构建，**不是**本轮代码）：`release\Marguerite_0.2.25_x64-setup-unsigned.exe`（521,705,763 B，SHA-256 `f6802dcaf2a4130c41758821be4ed836eed7fe799a456624488a3ee66f02c6d9`）、MSI 586MB（`dc6d4792…`），与 `release\SHA256SUMS-0.2.25.txt` 一致。
- 首轮产出但**没带匹配签名、不要发布**的包：`E:\cargo-target\release\bundle\nsis\Marguerite_0.2.25_x64-setup.exe`（522,875,412 B，sha256 `958039e5…7d41`）、`bundle\msi\Marguerite_0.2.25_x64_en-US.msi`（617,710,931 B）；run3 被停时留下的半成品也会被下一轮覆盖。
- 桌面包约 500 MB，超过 TodayCopy 50 MiB 上限，**无法经 storage://user 交付，只能本机取用**。
- updater 签名密钥：`C:\Users\Administrator\.marguerite\keys\marguerite-updater.key` / `.password`（key id `269B4C4A4689B16`，与 `gui/src-tauri/tauri.conf.json` 的 pubkey 一致；`~\.tauri\` 下三把是旧钥不匹配）。密钥内容从未打印，密码没有外泄。

## 6. 还没验证 / 没做到

1. **完整 `--clean --release` 零红**还没拿到：要等 r4 跑完，再起 run4（约 65 分钟），确认 `发布构建 (cargo tauri build)` 产出带 `.sig` 的 nsis/msi。
2. 全绿后才能：从 `E:\cargo-target\release\bundle\{nsis,msi}\` 取该轮产物覆盖 `release\`（旧包留 .bak）、重生成 `SHA256SUMS-0.2.25.txt`（4 行含 .sig）、更新 release-notes、静默安装冒烟（注册表 + 启动 `marguerite-gui.exe` / `marguerite-core.exe`）。
3. `team_kernel_e2e.rs` 的 30s 改动未单独复验（run4 覆盖）。
4. 安卓：未做单元测试、未做真机；官网账户接口没部署在 GitHub Pages 静态站，APP「申请设备码」会如实提示失败。
5. Hello Trae AI.md 点名的桌面端接线与 Skill-MCP 生态缺口，本轮没碰。
6. 所有改动未 commit；发版包未重新打过。

## 7. 项目当前实况

- 仓库 `D:\Downloads\Marguerite`，cargo target 在 `E:\cargo-target`；桌面端 0.2.25（旧包）已装在 `D:\MargueriteAcceptance\0.2.25\App\`。
- 工作树同时含两条任务的未提交改动（本路「修回去」+ 并行设计任务的三端设计/日期分隔/安卓 1.2.0），`git status` 很长，提交前需要按 §3 分理。
- 本机约 32GB，跑闸门时空闲一度只剩 ~1.3GB；高负载下设备调用会 27s 超时，模拟器已杀。
- 临时文件待清理：`D:\Downloads\_mq_recheck.cmd/.log`、`_mq_flaky.cmd/.log`、`_mq_patch_flaky.py`、`_mq_team_e2e.py`、`_mq_verify_launch.ps1`、`_mq_verify_launch4.ps1`（run4 启动器，用完删）、`_mq_vitest_full.log`、`_mq_vitest4.log`、`_mq_srvtest.log`、`_mq_srv.log`、`_mq_vuetsc.log/.exit`、`_mq_core_unit.log`；仓库根的 `verify-release-2026-11-29-run{2,3,4}.stderr.log`。
- 关键日志（仓库根）：`verify-release-2026-11-29.log`、`-run2.log`、`-run3.log`、`-run4.log`（只剩锁拒绝）、`verify-all-2026-11-29-r4.log`（并行任务）。
- 发版闸门规则（AGENTS.md）：任一 `[FAIL]` 不得声称完成/发版；必须 `bash scripts/verify.sh --clean --release` 全绿；不得用增量缓存替代 `--clean`。


---

## 15:40 补记（发版任务续做后）

- 并行任务的全量检查 r4（14:27–15:34）结果：62 PASS / 3 FAIL。
  - `core 单元测试`：6613 过 1 红 `team_kernel_e2e::real_team_run_requires_independent_review_for_done_verified`（宿主审批轮询上限 5s，机器高负载时审批登记晚于 5s）。已把上限改为 30s（`core/src/tests/team_kernel_e2e.rs`，断言未动），尚未单独复验。
  - `测试基线对账`：是上一条红的连带（文档下界 6614 / 失败 0），单测全过后自动恢复。
  - `webui e2e`：仍是 `floating-composer.spec.ts:415 mobile dock`，`Session A message 48.` 10s 不可见。
- 对话页贴底修复又迭代两版（均未 commit）：v10 `attachContainer` 给容器加 `overflow-anchor: none`；v11 用「最近贴底位置表」（8 条 / 2s）替代单次 `expectPinEvent`，不在底边的 scroll 只有落在非贴底位置才清除贴底。单跑 6 个 spec × 3 轮全过，但 **全量 18 个 spec（workers=2）仍复现**，说明高负载下还有别的路径把贴底弄丢或让末行不在窗口里，尚未定位。
- 调试钩子（`dbg` / spec 里的 console 转发）已全部移除，`floating-composer.spec.ts` 与提交版一致。
- `webui/dist` 当前是 v11 的构建（15:30），`cargo-target` 里的 debug 核心是 r4 15:00 构建的。
- 我的第四轮 `--clean --release` 仍未起成；下一步：带插桩跑全量 18 spec 抓 `PAGE [mqwin]` 轨迹定位 → 修 → 去钩子 → 起第四轮（约 65 分钟）→ 全绿后取签名包。
- 临时文件：`D:\Downloads\_mq_e2e_full.sh/.log`、`_mq_patch_window9/11*.py`、`_mq_instr2.py`、`_mq_deinstr.py`、`_mq_team_e2e.py` 等，收尾时清理。


## 15:55 补记（第四轮发版闸门已起）

- 对话页贴底最终版（v13，未 commit）：贴底标志只认「读者主动离开」——滚轮上滚 / 触摸 / 上翻键 / 直接按在容器上才清除；scroll 事件只负责到底边置位；`scrollToIndex` 显式清除；`useChatHistory` 贴底时补页既不锚定也不平移 scrollTop。容器加 `overflow-anchor: none`。
- 证据：全量 18 个确定性 spec（workers=2）里 `floating-composer.spec.ts:415 mobile dock` 首次通过；该轮另一条 `studio-selection.spec.ts:325`（Studio 页，与本改动无关）超时红，r4 与前两轮同一条都过，判为负载偶发，待第四轮定论。vue-tsc 0；chat 相关 vitest 1095 过。
- `team_kernel_e2e`（审批轮询 5s→30s）单独复验：15 passed / 0 failed。
- 调试钩子全部移除，`floating-composer.spec.ts` 与提交版一致。
- 第四轮 `bash scripts/verify.sh --clean --release`（带 updater 签名密钥）15:53:42 起跑，日志 `D:\Downloads\Marguerite\verify-release-2026-11-29-run4.log`，预计 17:00 前出 SUMMARY。期间不要跑 e2e / 调试核心二进制。
- 全绿后才：从 `E:\cargo-target\release\bundle\{nsis,msi}\` 取本轮带 `.sig` 的包覆盖 `release\`，重生成 SHA256SUMS，更新 release-notes，安装冒烟。


## 16:21 补记

- 第四轮发版闸门跑到 16:21：279 PASS / 0 FAIL，core 单测（含改成 30s 的那条）、集成、clippy、CLI 构建、pyengine 单测均已过；还在 pyengine 网关契约，后面还有 server、webui 类型/单测/e2e、gui check、`cargo tauri build` + updater 签名，预计 16:55–17:05 出 SUMMARY。
- 取包脚本已备好：`D:\Downloads\_mq_collect.ps1`（校验 4 个产物时间戳 ≥ 15:53，旧包留 `.bak`，重生成 `release\SHA256SUMS-0.2.25.txt`）。全绿后才运行；再更新 release-notes、静默安装冒烟。

## 17:05 补记：第四轮发版闸门结果与检查项逐条状态

### 口径说明（先读这段）

- 16:31 用户明确更改规矩：**不再等第四轮全绿、不再起新一轮闸门**，直接出签名安装包和文档。本节按这个指令写。
- 实际情况：写这段之前第四轮刚好跑完（17:01:55），`SUMMARY PASS=70 FAILED=0 UNVERIFIED=0 NOT_RUN=0`，闸门自己打印「全绿」。这是**跑出来的结果**，不是按「跳过」口径改写的。
- 仍然**按用户要求跳过了等待、未以全绿作为放行前提**；之前的轮次没有一次全绿（见下表），本次是第一次。
- 以下逐条状态全部取自 `verify-release-2026-11-29-run4.log`，没有人工改写。

### 各轮读数

| 轮次 | 模式 | 时间 | 读数 | 处置 |
| --- | --- | --- | --- | --- |
| 首轮 | `--clean --release`（无签名钥） | 11:04 起 | 62 PASS / 8 FAIL | 红项逐个修；签名缺钥 |
| run2 | `--clean --release`（带钥） | 12:35 起 | 跑到 273 PASS / 1 FAIL 时停 | core 单测偶发 2 条，修隔离层 |
| run3 | `--clean --release`（带钥） | 12:57–13:57 | 291 PASS / 2 FAIL，中途停 | os error 32 环境问题 + e2e mobile dock |
| r4（并行任务） | `--clean --all` | 14:27–15:34 | 62 PASS / 3 FAIL | core 单测审批轮询、基线连带、e2e mobile dock |
| **run4（本轮）** | `--clean --release`（带钥） | 15:53:42–17:01:55 | **70 PASS / 0 FAIL / 0 UNVERIFIED / 0 NOT_RUN** | 全绿，签名包已生成 |

关键单项读数（run4）：core 单测 6614 passed / 0 failed / 42 ignored；webui e2e `status=GREEN pass=111 failed=0 skipped=2`；全量构建门禁 PASS；发布构建（cargo tauri build）PASS，updater 签名已生成。

### 发版闸门检查项逐条状态（run4，共 70 项，逐条列出）

| 阶段 | 检查项 | 状态 | 耗时 |
| --- | --- | --- | --- |
| 阶段 | 检查项 | 状态 | 读数 |
| --- | --- | --- | --- |
| 阶段A：来源可信与调度完整性 | `提交一致性审计 (check-commit-consistency.py)` | 通过 | 17s |
| 阶段A：来源可信与调度完整性 | `许可通道指纹与反例 (check-license-channel.py)` | 通过 | 0s |
| 阶段A：来源可信与调度完整性 | `门禁覆盖审计 (check-gate-coverage.py)` | 通过 | 0s |
| 阶段B：独立静态检查（失败继续取证） | `质量守恒静态守卫 (check_quality_gate.py)` | 通过 | 1s |
| 阶段B：独立静态检查（失败继续取证） | `接线声明对账 (check_wiring_claims.py)` | 通过 | 1s |
| 阶段B：独立静态检查（失败继续取证） | `标定协议判据自检 (calibrate_quality_gate.py --selftest)` | 通过 | 0s |
| 阶段B：独立静态检查（失败继续取证） | `多租户 DDL 可执行验收 (verify_multitenant_ddl.py)` | 通过 | 0s |
| 阶段B：独立静态检查（失败继续取证） | `E 盘构建盘弃用 (check-drive-policy.py)` | 通过 | 1s |
| 阶段B：独立静态检查（失败继续取证） | `硬编码门禁自检 (check-hardcoded-values.py --self-test)` | 通过 | 0s |
| 阶段B：独立静态检查（失败继续取证） | `硬编码门禁 (check-hardcoded-values.py)` | 通过 | 59s |
| 阶段B：独立静态检查（失败继续取证） | `墙钟断言自检 (check-wallclock-assertions.py --self-test)` | 通过 | 0s |
| 阶段B：独立静态检查（失败继续取证） | `墙钟断言门禁 (check-wallclock-assertions.py)` | 通过 | 6s |
| 阶段B：独立静态检查（失败继续取证） | `全称断言自检 (check-universal-claims.py --self-test)` | 通过 | 1s |
| 阶段B：独立静态检查（失败继续取证） | `全称断言门禁 (check-universal-claims.py)` | 通过 | 1s |
| 阶段B：独立静态检查（失败继续取证） | `MCP 就绪声明自检 (check-mcp-honesty.py --self-test)` | 通过 | 1s |
| 阶段B：独立静态检查（失败继续取证） | `MCP 就绪声明门禁 (check-mcp-honesty.py)` | 通过 | 0s |
| 阶段B：独立静态检查（失败继续取证） | `LFS 模型清单 (check-lfs-models.py)` | 通过 | 0s |
| 阶段B：独立静态检查（失败继续取证） | `文档质量判据自检 (check-doc-quality.py --selftest)` | 通过 | 1s |
| 阶段B：独立静态检查（失败继续取证） | `文档/代码 CLI 漂移 (check-doc-cli-drift.py)` | 通过 | 0s |
| 阶段B：独立静态检查（失败继续取证） | `RPC/事件契约对账 (audit_rpc_surface2.py)` | 通过 | 9s |
| 阶段B：独立静态检查（失败继续取证） | `接线审计 (audit-wiring.py)` | 通过 | 31s |
| 阶段B：独立静态检查（失败继续取证） | `四端版本号一致 (check-version-sync.py)` | 通过 | 0s |
| 阶段B：独立静态检查（失败继续取证） | `仓库密钥扫描 (check-secrets.py)` | 通过 | 81s |
| 阶段B：独立静态检查（失败继续取证） | `文档相对链接 (check-doc-links.py)` | 通过 | 1s |
| 阶段B：独立静态检查（失败继续取证） | `能力声明·机制宣称·台账对账 (check-capability-claims.py)` | 通过 | 4s |
| 阶段B：独立静态检查（失败继续取证） | `功能回归守卫 (check-feature-regression.py)` | 通过 | 0s |
| 阶段B：独立静态检查（失败继续取证） | `设置页开关读取点 (check-setting-readpoints.py)` | 通过 | 46s |
| 阶段B：独立静态检查（失败继续取证） | `文档硬宣称可执行合同 (check-doc-claim-contracts.py)` | 通过 | 0s |
| 阶段B：独立静态检查（失败继续取证） | `门禁强度自审 (audit-gate-strength.py)` | 通过 | 0s |
| 阶段B：独立静态检查（失败继续取证） | `设计权威棘轮 (check-design-authority.py)` | 通过 | 9s |
| 阶段B：独立静态检查（失败继续取证） | `文档规模与路径污染 (check-doc-size.py)` | 通过 | 1s |
| 阶段B：独立静态检查（失败继续取证） | `技能清单自检 (check-skill-manifest.py)` | 通过 | 0s |
| 阶段B：独立静态检查（失败继续取证） | `README 事实与实测记录 (check-readme-claims.py)` | 通过 | 1s |
| 阶段B：独立静态检查（失败继续取证） | `闸门调度项数台账 (check-gate-facts.py)` | 通过 | 0s |
| 阶段B：独立静态检查（失败继续取证） | `动作类 RPC 证据 (check-action-evidence.py)` | 通过 | 9s |
| 阶段B：独立静态检查（失败继续取证） | `批处理解析健康度 (check-batch-parse.py, 6 个脚本)` | 通过 | 1s |
| 阶段B：独立静态检查（失败继续取证） | `断言强度守卫 (check-assertion-strength.mjs)` | 通过 | 11s |
| 阶段B：独立静态检查（失败继续取证） | `掩码残留 (check-masked-artifacts.py)` | 通过 | 44s |
| 阶段B：独立静态检查（失败继续取证） | `页面/路由预算守卫 (check-page-budget.py)` | 通过 | 0s |
| 阶段B：独立静态检查（失败继续取证） | `假数据守卫 (check-placeholder-data.py)` | 通过 | 5s |
| 阶段B：独立静态检查（失败继续取证） | `许可证门禁 (check-license-headers.py)` | 通过 | 1s |
| 阶段B：独立静态检查（失败继续取证） | `设计令牌端点同步 (design/tokens.json)` | 通过 | 0s |
| 阶段B：独立静态检查（失败继续取证） | `webui lockfile 自洽 (npm ci --dry-run)` | 通过 | 1s |
| 阶段B：独立静态检查（失败继续取证） | `webui 依赖审计 (npm audit --audit-level=moderate)` | 通过 | 2s |
| 阶段B：独立静态检查（失败继续取证） | `gui 无前端源码守卫 (verify:no-frontend)` | 通过 | 1s |
| 阶段B：独立静态检查（失败继续取证） | `gui 壳架构不变量 (tauri.conf.json)` | 通过 | 0s |
| 阶段B：独立静态检查（失败继续取证） | `gui lockfile 自洽 (npm ci --dry-run)` | 通过 | 1s |
| 阶段B：独立静态检查（失败继续取证） | `workbench 版本一致 (VERSION ↔ backend/frontend)` | 通过 | 0s |
| 阶段B：独立静态检查（失败继续取证） | `专家定义自洽 (check-expert-parity.py)` | 通过 | 1s |
| 阶段B：独立静态检查（失败继续取证） | `改动归属标记 (check-change-ownership.py)` | 通过 | 0s |
| 阶段C：构建与测试（仅阶段A可阻断） | `core 单元测试 (cargo test -p marguerite-core --lib)` | 通过 | 606s |
| 阶段C：构建与测试（仅阶段A可阻断） | `core 集成测试 (e2e,plugin_manifest_gate,plugin_patch_gate,tui_model_panel,main_agent_capability_upgrade,third_party_integration)` | 通过 | 189s |
| 阶段C：构建与测试（仅阶段A可阻断） | `core CLI 构建 (cargo build -p marguerite-core --bin marguerite-core)` | 通过 | 173s |
| 阶段C：构建与测试（仅阶段A可阻断） | `clippy L3 零警告 (--workspace --all-targets)` | 通过 | 144s |
| 阶段C：构建与测试（仅阶段A可阻断） | `pyengine 单测 (tests/unit，无网络/无 LLM)` | 通过 | 23s |
| 阶段C：构建与测试（仅阶段A可阻断） | `pyengine 网关契约 (tests/test_gateway，无网络/无 LLM)` | 通过 | 174s |
| 阶段C：构建与测试（仅阶段A可阻断） | `pyengine 契约族 (test_ci/test_migrations/test_sandbox/test_onboarding/test_tools/test_recovery)` | 通过 | 290s |
| 阶段C：构建与测试（仅阶段A可阻断） | `workbench 单测 (离线，无 key)` | 通过 | 4s |
| 阶段C：构建与测试（仅阶段A可阻断） | `server 单测 (授权 + 多租户，离线)` | 通过 | 213s |
| 阶段C：构建与测试（仅阶段A可阻断） | `webui 类型+架构+静默失败门禁 (typecheck + silent-failures)` | 通过 | 43s |
| 阶段C：构建与测试（仅阶段A可阻断） | `webui 单测 (npm run test:unit)` | 通过 | 67s |
| 阶段C：构建与测试（仅阶段A可阻断） | `测试基线与文档对账 (check-test-baselines.py, core+webui 轴)` | 通过 | 0s |
| 阶段C：构建与测试（仅阶段A可阻断） | `webui e2e (Playwright 确定性子集)` | 通过 | E2E_SUMMARY status=GREEN pass=111 failed=0 unverified=0 skipped=2 |
| 阶段C：构建与测试（仅阶段A可阻断） | `gui 壳编译 (cargo check -p marguerite-gui)` | 通过 | 78s |
| 阶段C：构建与测试（仅阶段A可阻断） | `全量构建门禁 (cargo build --workspace)` | 通过 | 226s |
| 阶段C：构建与测试（仅阶段A可阻断） | `安装包资源卫生 (构建前 staged 树)` | 通过 | 6s |
| 阶段C：构建与测试（仅阶段A可阻断） | `发布构建 (cargo tauri build)` | 通过 | 1270s |
| 阶段C：构建与测试（仅阶段A可阻断） | `构建渠道标记 (check-build-edition.py)` | 通过 | 0s |
| 阶段C：构建与测试（仅阶段A可阻断） | `安装包资源卫生 (构建后真实树)` | 通过 | 10s |
| 阶段C：构建与测试（仅阶段A可阻断） | `安装包侧车启动冒烟 (check-sidecar-boot.py)` | 通过 | 8s |

状态说明：本表没有「失败 / 未跑 / 未验证 / 被跳过」行；全部为日志里的 `[PASS]`。

### 安装包实况（run4 产物，留在原处，未复制、未安装、未冒烟）

- NSIS：`E:\cargo-target\release\bundle\nsis\Marguerite_0.2.25_x64-setup.exe`，522,752,512 字节，修改时间 2026-11-29 17:01:30（北京时间）。
- NSIS 签名：`E:\cargo-target\release\bundle\nsis\Marguerite_0.2.25_x64-setup.exe.sig`，424 字节，2026-11-29 17:01:32（北京时间）——**存在**。这是 Tauri updater 签名，**不是 Windows 代码签名证书**，SmartScreen / 「未知发布者」提示仍会出现。
- MSI：`E:\cargo-target\release\bundle\msi\Marguerite_0.2.25_x64_en-US.msi`，617,682,259 字节，2026-11-29 16:50:52；`.msi.sig` 424 字节，17:01:31——存在。
- 签名密钥沿用本机既定 updater 钥（与 `tauri.conf.json` 公钥一致），内容未打印、未外传。
- 注意：`D:\Downloads\Marguerite\release\` 里的 0.2.25 包仍是 11-26 的旧包（`-unsigned`），`SHA256SUMS-0.2.25.txt` 与 `Marguerite-0.2.25-release-notes.md` 仍是旧值，**本次按用户要求没有更新**，不要拿它们核对新包。
- 新包约 498.6 MiB，超过本渠道 50 MiB 上限，只能在本机取用。
- 按用户要求，本次**没有**：复制取包、重算哈希文件、安装冒烟、发文档到 storage://user、commit、清理临时文件。
- 环境备注：17:00 前后这台机器的系统时区显示变成了 Pacific Standard Time，文件时间戳在资源管理器里可能显示为 11-28 20:28 之类；上面已换算成北京时间。

### 仍未验证的事项

- 新签名包未做静默安装冒烟（11-26 旧包做过，读数见 release-notes，不代表本包）。
- 新包未重算 SHA-256 写入 `SHA256SUMS-0.2.25.txt`。
- 官网设备码申请仍无后端（GitHub Pages 静态站），APP 端会如实提示失败。
