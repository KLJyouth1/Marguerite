# 设计稿纠错清单（2026-11-30）

> 核查头：`muse-bridge` `e6b8157d`（2026-11-30 04:08 UTC）。
> 核查方式：GitHub 连接器 `get_file_contents` 只读直读桥上原文（设计稿 20 份 + 引用的仓库文件），
> `list_commits` 核对提交哈希，本地 staged 副本交叉核对基线行数/行数，脚本复算键数与测试数。
> 修正副本位置：`design-docs/docs/design/<原名>.md`（与仓库真实路径一致）。
> 本清单逐条对应修正副本里的每一处改动；除本清单所列外，修正副本与桥上原文无任何其他 diff
> （见 `selfcheck.sh` 的输出）。

## 一、修正的稿子（16 份）

### 1. `docs/design/modes-wiring-2026-11-29.md`（4 处）

| # | 原文 | 错在哪 | 核实方法 | 改成什么 |
|---|---|---|---|---|
| 1-1 | “状态：接线已准备好，尚未推送（见第 6 节）。……推送需 Noah 一句话确认。” | 接线已推送 | `list_commits`：`71878a1b`（2026-11-29 17:36 UTC）“wire ModesView into router and sidebar”在列；`sharedRoutes.ts` 桥上原文含 `/modes/:mode?`、`navOrder: 37.6` | “状态：接线已推送（提交 `71878a1b`，2026-11-29 17:36 UTC）。……推送随后经 Noah 确认完成；第 6 节的‘尚未推送’已过时” |
| 1-2 | §5 “`McpCatalog.vue` 接 `McpView` 是另一件未接线的工作” | 接线已完成 | `list_commits`：`b6b06c4e`（2026-11-29 18:22 UTC）“wire McpCatalog into McpView”在列 | “是另一件工作……（该接线已随后由 `b6b06c4e` 完成）” |
| 1-3 | §6 标题“接线已准备好、尚未推送” | 同 1-1 | 同 1-1 | “接线已推送” |
| 1-4 | §6 “但尚未推送到仓库——后台准备的写操作需 Noah 一句话确认” | 同 1-1 | 同 1-1 | “已推送到仓库（提交 `71878a1b`）” |

### 2. `docs/design/gap-fix-webui-2026-11-30.md`（1 处）

| # | 原文 | 错在哪 | 核实方法 | 改成什么 |
|---|---|---|---|---|
| 2-1 | “状态：**已完成，未推送、未改仓库。** 推送仍需 Noah 一句话（7 小时冲刺期间先放着，09:43 CST 后再问）。” | A 批已推送 | `list_commits`：`6d5065fa`（2026-11-30 00:44 UTC）“McpCatalog i18n + 44-item catalog data, VideoCanvas project persist”在列；桥上 `mcpCatalogData.ts` 实测 44 条（25 verified / 7 guide / 12 pending），`ModesView.vue` 含 `loadStoredProject` | “状态：**已完成，已推送（`6d5065fa`，2026-11-30 00:44 UTC）。** 原文‘未推送……’是写稿时的状态，已过时” |

### 3. `docs/design/video-generation-wiring-2026-11-30.md`（3 处）

| # | 原文 | 错在哪 | 核实方法 | 改成什么 |
|---|---|---|---|---|
| 3-1 | “状态：**未推送、未改仓库。**全部产出只在 staging” | 已推送 | `list_commits`：`d4a9c159`（2026-11-30 01:02 UTC）“wire VideoCanvas generation chain to image-design pack”在列；桥上 `useVideoGeneration.ts`（196 行）在位 | “状态：**已推送（`d4a9c159`，2026-11-30 01:02 UTC）。**……另：本稿的 220 行 ModesView / 1134 行 VideoCanvas 已随后被三方合并版（`45076210`，ModesView 892 行、VideoCanvas 1328 行）取代” |
| 3-2 | §2 标题“本次接通的部分（staging，未推送）” | 同 3-1 | 同 3-1 | “（staging，已推送 `d4a9c159`）” |
| 3-3 | §6 “推送时（Noah 醒后确认）：本目录按仓库相对路径替换/新增 6 个文件……” | 推送已完成 | 同 3-1 | “已推送（`d4a9c159`）：本目录按仓库相对路径替换/新增 6 个文件……” |

### 4. `docs/design/modesview-merge-2026-11-30.md`（7 处）

| # | 原文 | 错在哪 | 核实方法 | 改成什么 |
|---|---|---|---|---|
| 4-1 | §0 “`ModesView.vue`（894 行）” | 行数与桥上不符 | 桥上 `ModesView.vue` 实测 892 行（`wc -l` + `splitlines`）；本地 staged 文件本身 893 行 | “（桥上 892 行；staged 文件本身 893 行，推送时按 §4.2 改了办公文案、少 1 行）” |
| 4-2 | §0 “**未推送，未克隆，未改仓库，未碰凭据。**” | 已推送 | `list_commits`：`45076210`（2026-11-30 01:43 UTC）“three-way merged ModesView + VideoCanvas”在列；桥上文件与本地 staged 副本 diff 仅 1 处（办公文案） | “**已推送（`45076210`，2026-11-30 01:43 UTC）。**” |
| 4-3 | §4.2 “两批一起落地时，须把后缀改掉……合并版刻意没有擅自改文案，只在代码注释里标了出来” | 后缀已在推送时改掉 | 桥上 `ModesView.vue:471-472` 原文：`// A5 已把 office-docs 接线（见 MERGE-REPORT §4）；文案不再写“未接线”。` + `addRequest(\`办公 · 请求导出 .${format}（office-docs）\`)` | 句末补注：“**已在推送时改掉：桥上 `ModesView.vue:471-472`，文案现为 `办公 · 请求导出 .${format}（office-docs）`。**” |
| 4-4 | §7.1 “VideoCanvas 仍需一次三方合并——合并版 ModesView 只有配上它才完整。” | 三方合并已完成 | 桥上 `VideoCanvas.vue` 1328 行，含 `project-changed`（:480）与 `markNodeGenerating`（:865）；与本地 staged 合并版逐字节一致 | “VideoCanvas 的三方合并已完成（`45076210`，与本文件同批）——合并版 ModesView 配上它才完整；以下为合并前的分析（历史记录）。” |
| 4-5 | §7.3 “仓库既有 `ModesView.test.ts`（11 项）与合并版不兼容，须同步更新。……更新方法：用本交付的 `ModesView.merged.test.ts` 替换它” | 已替换 | 桥上 `ModesView.test.ts` 实测 33 个 `it(`，文件头注明 merged（16 + 8 + 7 + 2 = 33） | “已同步更新（`45076210`，现为 33 项的合并版测试）。……更新方法（已执行）：用本交付的……” |
| 4-6 | §7.4 “§4 第 2 条的‘未接线’文案：两批一起落地时改掉后缀（见 §4）。” | 已改掉 | 同 4-3 | “已在推送时改掉（桥上 `ModesView.vue:471-472`，`（office-docs）`）。” |
| 4-7 | §7.6 “A 批的 17 个文件与设计版、生成版的其他文件不在本次交付内。……`VideoCanvas.vue`（待三方合并，§7.1）。推送时须按 SPRINT-REPORT 的建议顺序成批推，ModesView 合并版应与这些文件同批，不可单独推。” | 依赖文件已全部上桥；“待三方合并”已过时 | 桥上 `ModesView.vue` import 行核实：`tokens`（:204）、`modesProjectStorage`（:205）、`useVideoGeneration`（:208）、`DollCompanion`（:200）、`VideoCanvas`（:201）均在位 | 句首补注依赖文件现已全部上桥并核实；结尾改为“（三方合并已完成，§7.1）。已随 `45076210` 同批推送。” |

### 5. `docs/design/videocanvas-merge-2026-11-30.md`（8 处）

| # | 原文 | 错在哪 | 核实方法 | 改成什么 |
|---|---|---|---|---|
| 5-1 | §0 “合并版 ModesView（同目录，894 行）” | 同 4-1 | 同 4-1 | “（同目录，桥上 892 行；staged 893 行）” |
| 5-2 | §0 “**未推送，未克隆，未改仓库，未碰凭据。**” | 同 4-2 | 同 4-2 | “**已推送（`45076210`，2026-11-30 01:43 UTC）。**” |
| 5-3 | §1 基线行数 “1121” | 基线实为 1120 行 | 本地两份基线副本（`marguerite-modes-staging/video/VideoCanvas.vue` 与 `marguerite-push/webui/src/components/marguerite/VideoCanvas.vue`，md5 均为 `f2b63abe89aaf55aa91fd6b47b2eb917`）均为 1120 行；且生成版 1134 − 增量 14 = 1120、A 批 1141 − 净增 21 = 1120，三路自洽 | “1120” |
| 5-4 | §1 “A 批 webui（A6）……1121 + 23 行” | 基线错（见 5-3）；“+23 行”是 diff 行数，不是净增行数 | 基线 vs A 批本地 diff：`352c352`（import 改写，删 1 增 1）、`429a430`（emit 声明 +1）、`512a514,533`（watch 块及前空行 +20）——共增 22、删 1、净 +21；A 批文件实测 1141 行 | “1141（基线 1120 + 净增 21 行；diff 计 23 行：增 22、删 1）” |
| 5-5 | §3 “合并版 vs 设计版 diff = 仅 4 处纯加法（import 改 1 行、emit 声明 +1 行、watch 块 +19 行、`markNodeGenerating` +13 行、expose +1 行），无删除、无改写。” | 自相矛盾：括号内列了 5 项，且 import 行本身就是改写；“无删除、无改写”与 diff 不符 | 本地 diff（设计版 vs 合并版）：`402c402`（import 行改写）、`479a480`（+1）、`562a564,582`（+19）、`836a857,869`（+13）、`951a985`（+1）——共删 1 行、增 35 行、净 +34（1294 → 1328） | “合并版 vs 设计版 diff = 5 处改动（import 行改写 1 行 + 4 处纯加法：emit 声明 +1 行、watch 块 +19 行、`markNodeGenerating` +13 行、expose +1 行），删 1 行、增 35 行，净 +34 行（1294 → 1328）。原文‘仅 4 处纯加法、无删除、无改写’有误……” |
| 5-6 | §5 末尾 “`merged/ModesView.vue:16-19` 的文件头注释仍写着‘pending VideoCanvas three-way merge’。……本次任务书明确‘不得让 ModesView 侧再改’，故只记录、不改。” | 与 staged 文件不符：该注释根本不存在 | 本地 staged `merged/ModesView.vue:16-19` 原文：“Canvas contract this file assumes (satisfied by merged VideoCanvas.vue)”；桥上同款；两文件全文 grep “pending VideoCanvas” 0 命中（仅 :301 “pending doll transition” 无关） | “**ModesView 侧的一处过期注释（经核实无此问题）：**……staged 文件与桥上文件均无‘pending VideoCanvas three-way merge’字样，原文的说法与 staged 文件不符；无需再改。” |
| 5-7 | §7.3 “推送合并版时，用本交付的 `VideoCanvas.merged.test.ts` 替换仓库既有测试文件（39 项已覆盖全部 22 项的意图），而不是在旧文件上打补丁；” | 已执行 | 桥上 `VideoCanvas.test.ts` 实测 39 个 `it(`，文件头注明“37 项源测试 + 2 项合并新增 = 39 项” | 句首改为“仓库既有 `VideoCanvas.test.ts`（22 项）已替换（`45076210`，现为 39 项的合并版测试）：”，句末补“——已按此执行；” | <!-- WALL-CLAIM-OK: 设计稿内部的范围表述，非实现覆盖率结论；实现完成度以 verify.sh 门禁实测为准 -->
| 5-8 | §7.4 “ModesView 文件头注释过期（§5 末尾）：两批一起推时更新。”／§7.5 “推送顺序：合并版 VideoCanvas 必须与合并版 ModesView 同批推” | §7.4 的前提不存在（见 5-6）；§7.5 已执行 | 同 5-6；`list_commits`：`45076210` 一次提交含 ModesView + VideoCanvas 两个合并版 | §7.4 改为“经核实无此问题（见 §5 末尾纠错注），无需更新。”；§7.5 改为“推送顺序（已执行，同批 `45076210`）：……已与合并版 ModesView 同批推上桥” |

### 6. `docs/design/usage-api-mcp-authorization-2026-11-30.md`（1 处）

| # | 原文 | 错在哪 | 核实方法 | 改成什么 |
|---|---|---|---|---|
| 6-1 | “> 未推送。仓库级 `npm run typecheck` / 全量门禁仍需在完整检出或 Windows 本机上跑。” | 已推送 | `list_commits`：`04471bd8`（2026-11-30 02:49 UTC）“real GET /api/v1/account/usage … honest MCP authorization state machine”在列；桥上 `server/app/account_api.py:92` 有 `@router.get("/account/usage")`，`useMcpAuthorization.ts` 在位 | “> 已推送（`04471bd8`，2026-11-30 02:49 UTC）。仓库级 `npm run typecheck` / 全量门禁仍需在完整检出或 Windows 本机上跑。” |

### 7. `docs/design/toolchain-detection-2026-11-30.md`（4 处）

| # | 原文 | 错在哪 | 核实方法 | 改成什么 |
|---|---|---|---|---|
| 7-1 | “状态：设计稿 + 前端诚实修复已做（见 §1），后端接口未实现。” | 后端接口已实现并推送 | 桥上 `gui/src-tauri/src/lib.rs:2432` 有 `async fn toolchain_probe()`，`:7159` 已注册进 handler；`capabilities/default.json:62` 有 `allow-toolchain-probe`；`build.rs:475` 有 `"toolchain_probe"`；`lib.rs` 全长 8294 行 | “后端接口已实现（见纠错注）。”并加纠错注：`toolchain_probe`（方案 A）已实现推送（`a6197c77`），前端诚实修复已推送（`a28da4c6`）；§2 的“无可用通道”是写稿时（`836e8f64`）的结论，现已被取代 |
| 7-2 | §6.1 “定方案 A 还是方案 B（建议 A：改动面小，复用 Tauri 命令形态）。” | 已定方案 A 并已实现 | MEMORY.md：Noah 2026-11-29 18:29 PST 定方案 A；`list_commits`：`a6197c77` 在列 | “定方案 A 还是方案 B——已定方案 A（Noah，2026-11-29 18:29 PST），并已实现推送（`a6197c77`）。” |
| 7-3 | §6.3 “若选方案 A，确认是否接受给 webui 增加 `@tauri-apps/api` 依赖，以及 capability allowlist 的补法。” | 已接受并已落地 | 桥上 `webui/package.json:48` 有 `"@tauri-apps/api": "^2"`；`package-lock.json` 中该包版本为 2.13.0；`default.json` 与 `build.rs` 见 7-1 | “……——已接受并已落地（`webui/package.json` 加 `@tauri-apps/api: ^2`，`capabilities/default.json` 加 `allow-toolchain-probe`，`build.rs` 加 `toolchain_probe`，均在 `a6197c77`）。” |
| 7-4 | §6.4 “是否在 Windows 版里隐藏 iOS 卡片，由 Noah 定。” | Noah 原话是“用户定”，已有授权记录 | MEMORY.md（2026-11-29 晚授权记录）：iOS 卡片按“用户定”理解为交给最终用户决定（加设置开关，默认显示、用户自己能隐藏），如 Noah 意思是他本人定、请他纠正 | 补注该授权记录原文，并注明“待 Noah 纠正” |

### 8. `docs/design/toolchain-probe-implementation-2026-11-30.md`（1 处）

| # | 原文 | 错在哪 | 核实方法 | 改成什么 |
|---|---|---|---|---|
| 8-1 | “> 状态：实现 + 前端接线已做，未推送、**未编译**。” | 已推送；“未编译”仍成立 | `list_commits`：`a6197c77`（2026-11-30 03:14 UTC）在列；桥上 `CodingWorkspace.vue` 988 行（与稿中 918 → 988 一致），`useToolchainProbe.ts` 在位，`CodingWorkspace.toolchain.test.ts` 12 个 `it(`（8 + 4），`useToolchainProbe.test.ts` 8 个 `it(`；无任何编译通过的证据，`cargo check` 仍待 Windows | “> 状态：实现 + 前端接线已做，**已推送（`a6197c77`，2026-11-30 03:14 UTC）、未编译**。” |

### 9. `docs/design/ci-desktop-installer-2026-11-30.md`（2 处）

| # | 原文 | 错在哪 | 核实方法 | 改成什么 |
|---|---|---|---|---|
| 9-1 | “> 状态：**设计稿 + 工作流文件已写，未推送，未在真实 runner 上跑过。**” | 设计稿与工作流文件均已推送 | `list_commits`：`9be086c5`（2026-11-30 02:40 UTC，提交信息“workflow file itself blocked by integration permission, see doc”）与 `e6b8157d`（2026-11-30 04:08 UTC，Noah 本机提交）在列；桥上 `.github/workflows/desktop-installer.yml` 实测 220 行，仅 `workflow_dispatch` 触发（:22），无 push/pull_request | “> 状态：**设计稿已推送（`9be086c5`）；工作流文件已由 Noah 从本机推上桥（`e6b8157d`，220 行，`workflow_dispatch`）；未在真实 runner 上跑过。**”并加纠错注说明 403 已不再挡事 |
| 9-2 | §10.1 “**合并本文件**：把 `.github/workflows/desktop-installer.yml` 合并进 `muse-bridge`（随其他批次一起推即可；合并本身不触发任何构建）。” | 已合并 | 同 9-1 | “**合并本文件**：已完成——Noah 已从本机把 `.github/workflows/desktop-installer.yml` 推上桥（`e6b8157d`）；合并本身不触发任何构建。” |

### 10. `docs/design/login-deployment-checklist-2026-11-30.md`（5 处）

| # | 原文 | 错在哪 | 核实方法 | 改成什么 |
|---|---|---|---|---|
| 10-1 | §1 “`website/login.html` 在分支上存在｜是。292 行，SHA `cf8852f07f12959da137cefea5ebf8a53641e18b`（2026-11-29 提交 `5df0a4b9` 新增）” | 头上 SHA 已变（行数仍是 292） | 桥上 `login.html` 实测：292 行，SHA-256 `c4f82bcd6fd56b0628150b7dc4a9ffeda38ec65529a5f5b7d025369d6dccff3f`。注：旧 SHA 是稿子在 `b6b06c4e` 时记录的值，连接器 ref 只接受分支/标签、不能按提交重读，故旧值未能独立复核，此处只更新为头实测值并保留旧值作对照 | 更新为头实测 SHA，并注明旧值与“文件此后有改动，行数未变” |
| 10-2 | §1 “站内可达性｜**有缺口**：全站只有 `account.html:60` 一处链接到 `login.html`……首页都没有入口” | 页脚已加第二处入口 | 桥上 `website/index.html:477` 原文 `<li><a href="login.html">登录 / 注册</a></li>`；`list_commits`：`bd1826e3`（2026-11-30 00:46 UTC）“homepage footer …”在列 | “**已有两处入口**：`account.html:60`‘先去登录’+ 首页页脚‘站内’栏 `index.html:477`‘登录 / 注册’（A4，`bd1826e3`）。主导航仍无入口（`index.html:78` 注释，约束）” |
| 10-3 | §3 “首页入口｜无。`index.html` 里 "login" 0 命中｜……`index.html:78` 注释‘首页不放账户入口（登录 / 注册 / 个人中心不进首页）’” | 页脚已有链接；:78 注释原文已改写 | 桥上 `index.html:78-81` 注释原文：“首页主导航不放账户入口（登录 / 注册 / 个人中心不进主导航）。账户仍可到达：页脚「站内」栏的一条静态链接（login.html）”；`:477` 见 10-2 | “页脚有，主导航无。`index.html:477` 页脚‘登录 / 注册’静态链接（A4，`bd1826e3`）；主导航仍无”，并更新 :78 注释引文 |
| 10-4 | §5.2 “站内只有一个入口……**本次冲刺不做这个改动**：它是代码改动，需 Noah 定夺后另行实施；首页主导航绝不能加。” | A4 已做（页脚方案） | 同 10-2 | “站内入口已补齐……实际选了页脚方案（`site-auth.js` 账户菜单方案未用）。首页主导航绝不能加（仍是约束）。” |
| 10-5 | §6 “不凭空造黑色小屋：`login.html` 页脚只有雏菊，没有小屋，这是对的（小屋未定位，等 Noah 指认）。” | 小屋已定位 | MEMORY.md：2026-11-29 18:44 第二轮追查已确认小屋在品牌片 `website/assets/video/clip-promo-bg.mp4` 约 11–23 秒“山顶加冕”段（对应原片 78–90 秒，`website/main.js:805-806` 注释印证），并核对两张抽帧静帧；桥上 `main.js:805-806` 注释原文确为“42–54s 霓虹网络 + 78–90s 山顶加冕” | “……这是对的——小屋只存在于品牌片画面里（`website/assets/video/clip-promo-bg.mp4` 约 11–23 秒‘山顶加冕’段，对应原片 78–90 秒，`website/main.js:805-806` 注释印证；2026-11-29 18:44 第二轮追查已定位），页脚从来没有小屋。视频本身绝不能动。” |

### 11. `docs/design/model-forwarding-design-2026-11-30.md`（6 处）

| # | 原文 | 错在哪 | 核实方法 | 改成什么 |
|---|---|---|---|---|
| 11-1 | “> 状态：**待定，未实现，无代码**。本文件只写架构选项、风险与合规边界，供 Noah 定夺。” | Noah 已定方向：L2/L3 必须实现 | MEMORY.md（2026-11-29 纠正）：“**L2/L3 指纹混淆必须实现，不能只留设计稿**” | “> 状态：**Noah 已定方向：L2/L3 指纹混淆必须实现，不能只留设计稿**（2026-11-29 纠正，见 MEMORY.md）；实现尚未开始，无代码。……§5 第 2 项已定，其余待定事项见 §5。” |
| 11-2 | §3 L2 行“**高风险区**：极易被服务商判定为规避检测/滥用；且与‘防止被识别’这一目的本身就可能违反服务商 ToS” | 决定已变（实现），风险提示本身保留 | 同 11-1 | “**Noah 已定实现**（2026-11-29 纠正）；仍是**高风险区**：……实施前须逐家读 ToS、必要时走官方企业/合作渠道” |
| 11-3 | §3 L3 行“**不建议**：动的是用户设备信息，涉及隐私合规；且与 `activate.html` 的许可绑定设备指纹直接冲突……” | 决定已变（实现），冲突仍须先解 | 同 11-1；桥上 `activate.html` 多处“浏览器指纹”原文（:7、:51）证实设备指纹确为许可绑定用途 | “**Noah 已定实现**（2026-11-29 纠正）；仍须先解冲突：……实施方案必须先写清如何分开两者” |
| 11-4 | “**底线**：L2/L3 在没有法务与服务商书面口径之前不得做；……” | “不得做”的禁令已被 Noah 的决定推翻 | 同 11-1 | “**底线（已更新）**：Noah 已定 L2/L3 必须实现，原‘……不得做’改为实施前提：法务与服务商书面口径须在实施中同步确认，L3 与许可绑定设备指纹的冲突须先有分开方案；……” |
| 11-5 | §5.2 “‘指纹’指什么、防谁、做到哪一级（L0–L3）？L2/L3 是否直接排除？” | L2/L3 是否排除已有答案 | 同 11-1 | “……？——已定：L2/L3 必须实现（2026-11-29 Noah 纠正）；待定的是做到哪一级的具体范围与实施排期。” |
| 11-6 | §6 “山间小屋（未定位，仍不动）” | 小屋已定位 | 同 10-5 | “山间小屋（已定位：品牌片约 11–23 秒‘山顶加冕’段；仍不动，视频绝不能动）” |

### 12. `docs/design/fourth-video-checklist-2026-11-30.md`（3 处）

| # | 原文 | 错在哪 | 核实方法 | 改成什么 |
|---|---|---|---|---|
| 12-1 | “仓库 `assets/video/` 里只有开屏 + 现有三支” | 仓库路径缺 `website/` 前缀 | 桥上 `website/index.html:43`：`<source src="assets/video/splash.mp4">`（以 `website/` 为根）；`website/main.js:808-812` CLIPS 清单为 `assets/video/…`（同样以 `website/` 为根） | “仓库 `website/assets/video/` 里只有开屏 + 现有三支” |
| 12-2 | §2 “改动前 Noah 需先提供：第 4 支 mp4 文件本身 + 它的正式名称（如‘XX’）+ 海报（如需）。” | 素材来源已改：Noah 交 Muse 生成 | MEMORY.md（2026-11-29 晚授权）：“第 4 支视频缺素材由 Muse 生成” | “改动前需先有：第 4 支 mp4 文件本身 + 它的正式名称（如‘XX’）+ 海报（如需）——Noah 已交 Muse 生成第 4 支素材（2026-11-29 晚授权），素材到位后再按本清单改四处。” |
| 12-3 | §5 “不碰页脚雏菊与山间小屋（小屋未定位，等 Noah 指认）。” | 小屋已定位 | 同 10-5 | “不碰页脚雏菊与山间小屋（小屋已定位：品牌片约 11–23 秒‘山顶加冕’段；视频本身绝不能动）。” |

### 13. `docs/design/harness-design-2026-11-30.md`（2 处）

| # | 原文 | 错在哪 | 核实方法 | 改成什么 |
|---|---|---|---|---|
| 13-1 | §3.2 “Marguerite 前提：MCP 真实授权先接线（现在只有‘已记录’提示），按需加载是第二步” | 诚实状态机已落地，“只有‘已记录’提示”已过时 | 桥上 `webui/src/views/McpView.vue`（1227 行）含 `useMcpAuthorization` 与 `data-testid="mcp-auth-states"` 面板，同时保留 `catalogRequestRecorded` 提示；`useMcpAuthorization.ts` 注释“本版本没有任何代码路径写入 `authorized`”；`list_commits`：`04471bd8` 在列 | “（诚实状态机已落地，`04471bd8`：授权状态面板 + `useMcpAuthorization`，`canCallService` 全 false；‘已记录’提示仍保留为其中一步；真实 OAuth 仍未接线），按需加载是第二步” |
| 13-2 | §8 “实现顺序（建议，09:43 问 Noah）” | 09:43 节点已过，汇报安排已变 | MEMORY.md：09:43 CST 的冲刺汇报提醒已触发（17:48 PST），因推送已改由 Noah 直接下令进行，该汇报不再单独发 | “实现顺序（建议；09:43 节点已过——推送已改由 Noah 直接下令进行，09:43 CST 的冲刺汇报不再单独发）” |

### 14. `docs/design/repo-wiki-design-2026-11-30.md`（2 处）

| # | 原文 | 错在哪 | 核实方法 | 改成什么 |
|---|---|---|---|---|
| 14-1 | §1 “CodingWorkspace 工具链检测是写死默认值” | 已改为默认 `unchecked` + 真实探测 | 桥上 `CodingWorkspace.vue`（988 行）：默认四卡全为 `unchecked`（:417/431/445/459），挂载自动调 `toolchain_probe`（:112-113 说明、:632 起）；`list_commits`：`a28da4c6`（前端修复）与 `a6197c77`（后端实现）在列 | “CodingWorkspace 工具链检测原先是写死默认值，现已改为默认 `unchecked` + Tauri `toolchain_probe` 自动探测（`a28da4c6` + `a6197c77`，未编译，Windows 实测待做）” |
| 14-2 | §6 “前置依赖：CodingWorkspace 的工具链检测要先从写死默认值改成真实检测，否则地图里的‘环境与工具链’一节就是错的。” | 该依赖已部分满足 | 同 14-1 | 句末补“——该依赖已部分满足（`toolchain_probe` 已实现推送，`a6197c77`；Rust 未编译，Windows 实测待做，见 `toolchain-probe-implementation-2026-11-30.md` §7）。” |

### 15. `docs/design/video-pipeline-design-2026-11-30.md`（1 处）

| # | 原文 | 错在哪 | 核实方法 | 改成什么 |
|---|---|---|---|---|
| 15-1 | §5 “provider、密钥位置、落盘位置仍需 Noah 定（09:43 一并问）；定之前不接任何真实生成提供方，不写任何 provider 的名字进代码。” | 决定权已交 Muse | MEMORY.md（2026-11-29 晚授权）：“`packs.execute` 核心接口（服务商、密钥位置、输出位置）……均已并行开工，staged 不推” | “provider、密钥位置、落盘位置已交 Muse 定（Noah，2026-11-29 晚授权），并行开工中（staged，未推）；定之前不接任何真实生成提供方，不写任何 provider 的名字进代码。” |

### 16. `docs/design/mcp-authorization-flow-2026-11-29.md`（1 处）

| # | 原文 | 错在哪 | 核实方法 | 改成什么 |
|---|---|---|---|---|
| 16-1 | §8.5 “把 `McpCatalog.vue` 接入 webui 的 MCP 页面（`McpView.vue`）并跑 `npm run typecheck` 与相关单测；本次 staging 未做路由接线。” | 接线已完成 | `list_commits`：`b6b06c4e`（2026-11-29 18:22 UTC）“wire McpCatalog into McpView”在列 | “……——接线已完成（`b6b06c4e`，2026-11-29 18:22 UTC）；仓库级 `typecheck` 仍需在完整检出上跑。” |

## 二、核查过、确认无误的稿子（4 份，未产出修正副本）

### A. `docs/design/marguerite-modes-2026-11-29.md`
- 核查方法：全文通读；逐项核对可验证的陈述。
- 核实通过：`lib.rs` 桥上原文含 `approval_decide`（:733，注册表 :7126）、异步 `task_overlay_create`（:1241）与内部同步版 `task_overlay_create_sync`（:1180），与稿中“`approval_decide` 已注册；异步 `task_overlay_create` 包装同步实现（同步须保持内部）”一致；娃娃七态与 MEMORY.md 的 Mallow 记录一致；其余为 2026-11-29 当时的本地报告与计划措辞（70/70 门禁、29/32 项定向测试、17–18 项生态测试等），属历史记录、无桥上反证，不改。
- 未改原因：无与桥上现状矛盾的事实陈述；“push 需 Noah 提供 GitHub auth”是写稿时的操作记录，不是现状断言。

### B. `docs/design/mcp-catalog-2026-11-29.md`
- 核查方法：脚本复算全部表格计数；与桥上 `mcpCatalogData.ts` 逐项对照。
- 核实通过：44 行数据行 = 25 ✅ / 7 🟡 / 12 ⏳；分类：社交 10（3/0/7）、办公 12（11/1/0）、邮箱 4（1/2/1）、外卖 9（3/3/3）、出行 7（5/1/1）、内置 2；“12 个待核实项：S3–S6、S8–S10、E4、F4、F5、F7、R6”枚举恰为 12 项；桥上 `mcpCatalogData.ts` 实测 44 条（25 verified / 7 guide / 12 pending），含 `meta-natural`（S3）改名，与稿中 A3 说明一致。
- 未改原因：计数全部自洽且与桥上一致。厂商官方入口本身是 2026-11-29 的只读核查记录，未重新联网重核（见 DECISION.md 遗留风险）。

### C. `docs/design/commerce-i18n-keys-2026-11-30.md`
- 核查方法：数表行数；读桥上 `en.json` / `zh-Hans.json` / `ja.json` 的 `license.status` 键；读桥上 `LicenseStatus.vue`。
- 核实通过：表 18 行 = 桥上 `license.status` 18 键（en、zh-Hans、ja 三文件一致）；键名逐一对照无差；“真实目录是 `webui/src/locales/`”正确（此前 `webui/src/i18n/locales/` 笔误已在稿内自我纠正）；`LicenseStatus.vue:15` 用 `t('license.status.title')` 等 `license.status.*` 键，与稿述一致。
- 未改原因：无错误。任务书提到的“license.status 键数 19 写成了 18”已是推送时修正过的旧事，与本稿现状无关（本稿表与桥上均为 18）。

### D. `docs/design/script-batch-design-2026-11-30.md`
- 核查方法：全文通读；检查有无可与桥上现状对照的事实陈述。
- 核实通过：全文为前瞻设计（任务层/工具层分层、沙箱安全规则、度量方法），Qoder 自报数字（轮次 −27~28%、Token −26~29%、调用次数 −31%）明确写“不引用”；无提交哈希、行号、键数、测试数等可证伪陈述；“见第 3 轮 A lane”等引用指向清单外的轮次材料，无法核实但不是事实断言。
- 未改原因：无事实错误。

## 三、核查中顺带发现的非设计稿残留问题（未产出修正副本，供主 agent 定夺）

以下问题不在本次 20 份设计稿清单内，按任务范围不改文件，只记录：

1. `webui/src/components/marguerite/README.md` 两处过时表述（A1 只改了 :16、:27，漏了这两处）：
   - `:8` “`.docx` / `.pptx` 明确标注‘经由 office pack，当前层未接线’”——A5 已把 office-docs 接线（`bd1826e3`），桥上 `OfficeStudio.vue` 已写 “through the wired office-docs pack”；该句已是假话。
   - `:16` “`ModesView.test.ts` 11 个测试”——桥上已是 33 项的合并版测试（`45076210`）。
2. `webui/src/components/marguerite/LicenseStatus.test.ts:16` 注释 “The real locale JSONs do NOT have the license.status.* keys yet”——桥上六个 locale 文件已有 18 个 `license.status` 键（`f17d9fa0`），注释已过时（测试本身 11 项，不依赖仓库 locale，不受影响）。
3. `website/login.html:15` 注释“黑色小屋未在 website/ 代码里”——小屋已于 2026-11-29 18:44 在品牌片约 11–23 秒定位（见 10-5），该注释已过时。
4. `webui/src/components/marguerite/CodingWorkspace.vue:418/432/446/460` 四张默认卡片的详情文案仍写 “no toolchain probe is wired in this layer”——`toolchain_probe` 已接线（`a6197c77`），该文案与 :112-113 的新说明（“probe runs on mount through toolchain_probe”）自相矛盾；但它是挂载前默认态的占位文案，是否改动属代码问题，未列入本次设计稿修正。
5. `video-generation-wiring-2026-11-30.md` §1.4 C2 引用 “`lib.rs` 的 `invoke_handler`（约 `:6633` 起）”与 §4.3 同款引用：桥上 `lib.rs` 的 `generate_handler!` 注册表实测在 :7126 起（含 `approval_decide` :7126、`toolchain_probe` :7159），`:6633` 与头现状不符；但该引用明确指向 GAP-AUDIT 核查时的旧版 `lib.rs`（7748 行），且本稿已声明“本轮未重读 lib.rs”，属基线内引用，按裁决原则不改（见 DECISION.md）。

## 四、逐项核实值总表（自检脚本同步打印）

| 核实项 | 桥上实测值（头 `e6b8157d`） | 稿中原值 | 结论 |
|---|---|---|---|
| `ModesView.vue` 行数 | 892（staged 893） | 894（两份合并稿） | 两稿均错，见 4-1 / 5-1 |
| `VideoCanvas.vue` 行数 | 1328（与 staged 逐字节一致） | 1328 | 一致 |
| 基线 `VideoCanvas.vue`（`71878a1b`）行数 | 1120（两份本地副本，md5 `f2b63abe…`） | 1121 | 错，见 5-3 |
| A 批 `VideoCanvas.vue` 行数 | 1141 | “1121 + 23 行” | 错，见 5-4 |
| `ModesView.test.ts` 测试数 | 33 个 `it(` | 33 | 一致 |
| `VideoCanvas.test.ts` 测试数 | 39 个 `it(` | 39 | 一致 |
| `McpCatalog.test.ts` 测试数 | 11 个 `it(` | 11（gap-fix 58 = 11+16+25+6） | 一致 |
| `McpView.test.ts` 测试数 | 10 个 `it(` | 10（usage 稿：6 + 4） | 一致 |
| `CodingWorkspace.toolchain.test.ts` 测试数 | 12 个 `it(` | 12（probe 稿：8 + 4） | 一致 |
| `useToolchainProbe.test.ts` 测试数 | 8 个 `it(` | 8 | 一致 |
| `test_account_usage.py` 测试数 | 9 个 `def test_` | 9 | 一致 |
| `useMcpAuthorization.test.ts` 测试数 | 17 个 `it(` | 17 | 一致 |
| `mcpCatalogData.ts` 条数 | 44（25/7/12） | 44（25/7/12） | 一致 |
| `license.status` 键数（en/zh-Hans/ja） | 18 | 18（表 18 行） | 一致 |
| `mcp.catalog` 键数（en/zh-Hans/ja） | 25 | 25 | 一致 |
| `mcp.page` catalog 相关键（en/zh-Hans/ja） | 3（`catalogTitle`/`catalogHint`/`catalogRequestRecorded`） | 3 | 一致 |
| `mcp.auth` 键数（en/zh-Hans） | 13（5 顶层 + `status` 内 8 态） | 13（8 态 + 5） | 一致 |
| `lib.rs` 行数 / `toolchain_probe` | 8294 行；`async fn toolchain_probe` :2432，注册 :7159 | 7772 → 8294（probe 稿） | 一致 |
| `CodingWorkspace.vue` 行数 | 988 | 918 → 988（probe 稿） | 一致 |
| `desktop-installer.yml` | 220 行，仅 `workflow_dispatch` | 220 行（MEMORY 记录） | 一致 |
| `package_full.cmd` / `build.ps1` / `build-target.cmd` / `rust-toolchain.toml` | 507 / 275 / 26 / 9 行 | 507 / 275 / 26 / 9（CI 稿 §9） | 一致 |
| `login.html` | 292 行，SHA `c4f82bcd…` | 292 行，SHA `cf8852f0…` | 行数一致，SHA 已变，见 10-1 |
| `main.js` 轮播行号 | CLIPS :808-812、CLIP_NAMES :813、自检 :828-829、计数 :844、“正在播放” :839、取段注释 :805-807、`fill: 'forwards'` :1063 | 与 fourth-video 稿 / model-forwarding 稿一致 | 一致 |
| `index.html` 行号 | :78 注释、:108 首屏视频、:156-158 静态计数 `1 / 3`、:477 页脚登录链接 | 与 fourth-video 稿一致（:477 为 A4 新增） | 一致 |
| `site-auth.js` 行号 | GUEST :26/:27、`SESSION_ENDPOINT` :101 | 与 login 清单 §3 一致 | 一致 |
| `account.html:60` | “先去登录”→ `login.html` 原文在位 | 与 login 清单 §3 一致 | 一致 |
| 提交哈希（`list_commits` 前 19 条） | `9c1f189f` `5df0a4b9` `59d1acbc` `71878a1b` `b6b06c4e` `6d5065fa` `bd1826e3` `d2550b6a` `d4a9c159` `ecab623e` `45076210` `f17d9fa0` `af4f29bb` `836e8f64` `a28da4c6` `9be086c5` `04471bd8` `a6197c77` `e6b8157d` 全部在列 | 各稿引用均在列 | 一致 |
