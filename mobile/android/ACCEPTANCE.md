# Marguerite 手机端 Release 验收对照表（工单 #17）

> 验收日期：2026-12-03 · 验收环境：emulator-5554（Android API 36，1080×2400，x86_64）
> 本文档为**诚实验收**：只记实测所见与代码可证事实；测不了的写「未实测」并说明原因，不伪造通过。
> 截图目录：`D:/temp/redesign-2026-12-03/mobile-release/`（42 张 PNG，下文以文件名引用）。
> 过程日志（aapt / apksigner / install / launch / UI dump / 网关探针）同目录，退出码均不经管道取。

## 0. 对标基准说明（诚实前提）

工单指定对标「Today v1.27.1 基准」。仓库内**没有**该版本的安装包、截图或规格文档
（全仓 grep `1.27.1` 零命中），无法逐像素对照。因此「对标」列按工单功能清单 +
本仓设计文档（`docs/design/marguerite-next-ia-2026-12-02.md` 四支柱 IA、
`mobile/android/README.md` 1.4.0 交付说明、muse.ai 截图视觉调研）填写预期行为，
「实现判定」与「证据」列全部来自本次模拟器实测与源码核对。凡涉及 Today 具体界面细节处，
只能对照到「功能项是否存在且真实」，不能对照到「与 Today 像素级一致」。

## 1. APK 核验（不重复构建）

| 项 | 实测值 | 证据 |
|---|---|---|
| 产物路径 | `mobile/android/build/outputs/apk/release/MargueritePhone-release.apk` | 11,226,287 B，2026-12-02 19:28 |
| 包名 / 版本 | `app.marguerite.phone` · versionCode **9** · versionName **1.4.0** | `aapt dump badging` exit 0（`aapt-badging.log`）；与 `output-metadata.json` 一致 |
| SDK | minSdk 26 · targetSdk 34 · compileSdk 35 | 同上 |
| 签名 | `apksigner verify --print-certs` **exit 0**；签名者 SHA-256 `2d08ab0deb8765acfa2c510b947d720f72ef1b38653b163c7e48922e30c2bb38` | `apksigner-verify.log`；与 README.md:76 登记的自签证书逐字一致 |
| 新鲜度 | 最新 Kotlin 源码 `Rpc.kt` 改于 19:16，APK 构建 19:28；`find src -newer <apk>` 对 `.kt`/`.xml` **零命中** → APK 含最新代码，**无需重建** | 本次实测 |
| 安装 | `adb -s emulator-5554 install -r` → `Success`，exit 0 | `install.log` |
| 启动 | `am start -n app.marguerite.phone/.MainActivity` exit 0；冷启动 TotalTime 1207ms | `launch.log` / `launch-w.log` |
| 关于页回读 | 「手机端 1.4.0」「包名 app.marguerite.phone」 | `24-about.png` |
| 单元测试 | `build/test-results/testDebugUnitTest/`（19:31）：RpcTest **26/0 失败** + LogicTest **8/0 失败** = **34 全绿** | XML 实读，非转述 |

**关于 `acceptance-build.log`**：该文件是 **2026-11-28 旧 acceptance 变体**的构建日志
（尾部 Signer SHA-256 `9ccef6ad…`、产物 `Marguerite-acceptance.apk`），**不是**本次 12-02 release 的日志。
本次 release 的构建证据以 `output-metadata.json` + `apksigner verify` + 源码新鲜度比对为准，如实区分，不混用。

**权限声明核对**：badging 列出 INTERNET / POST_NOTIFICATIONS / READ_CALENDAR / WRITE_CALENDAR /
READ_CONTACTS / READ_SMS / READ_MEDIA_IMAGES·VIDEO·AUDIO / READ_MEDIA_VISUAL_USER_SELECTED /
READ_EXTERNAL_STORAGE(maxSdk=32) / ACCESS_FINE·COARSE·BACKGROUND_LOCATION / SCHEDULE_EXACT_ALARM /
USE_EXACT_ALARM(maxSdk=32) / RECEIVE_BOOT_COMPLETED / PACKAGE_USAGE_STATS / QUERY_ALL_PACKAGES /
FOREGROUND_SERVICE(_DATA_SYNC) / REQUEST_IGNORE_BATTERY_OPTIMIZATIONS。
**无 CAMERA、无 RECORD_AUDIO**（见对照表「相机」行）。

## 2. 验收对照表

判定口径：**真实实现** = 功能完整且本次实测可见真实行为；**半实现** = 机制/页面已实现但存在可达性或对端缺口；
**未实现** = 代码与声明均不存在；**未实测** = 实现存在但本次环境测不到，注明原因。
代码路径相对 `mobile/android/src/main/java/app/marguerite/phone/`（core 侧另注全路径）。

| # | 功能项 | 对标（Today v1.27.1 基准） | 判定 | 证据（截图 / 代码 path:line） | 备注 |
|---|---|---|---|---|---|
| 1 | 系统权限矩阵（M-APP1：8 类能力 × 五态） | 权限中心逐项真实状态，不画假绿勾 | **真实实现** | `12-permission-center.png`；`Permissions.kt:45`（PermState 五态）`:73`（PermProbe）`:52`（PermLedger）；`ui/PermissionCenter.kt:118`（三 tab） | 闹钟看 canScheduleExactAlarms、使用时长看 AppOps、通知回读活动通知数；「写回日历：未实现」明写不画绿 |
| 2 | 运行时权限真实申请 + 授权后回读 | 系统弹窗真实申请，授权后读真实数据 | **真实实现** | `13-permission-dialog-calendar.png`（系统弹窗）→ `14-permission-calendar-granted.png`（已授权 +「今天 0 个日程」真实查询）；`15-permission-contacts-granted.png`（0 位联系人回读）；`37-notification-dialog.png`（POST_NOTIFICATIONS） | 日历/通讯录/通知三处均见系统真实弹窗；授权后计数来自 ContentResolver/NotificationManager 真读 |
| 3 | 权限撤销回归 | 收回权限后状态立即回落 | **真实实现** | `pm revoke READ_CALENDAR` 后首页日程卡回落「授权日历后…」链接、`20-life.png` 日历行「未授权」 | 撤销即进程被杀重启后状态仍正确回落，无残留假绿 |
| 4 | SAF 多目录授权 + 真实递归计数 | 用户亲手挑目录，计数真实遍历 | **真实实现** | `39-permission-saf-tab.png`（空态诚实）→ `41-saf-picker.png`（系统 DocumentsUI）→ `42-saf-granted.png`（「已授权 1 个目录」+ Documents「读得到」+「空目录」）；`Permissions.kt:396`（Saf）`:403`（persistedUriPermissions） | 完整走完系统选目录→ALLOW→真实遍历；空目录如实标「空目录」，不冒充有文件 |
| 5 | 应用枚举（QUERY_ALL_PACKAGES 与可见性区分） | 真实枚举本机应用 | **真实实现** | `40-permission-apps-tab.png`：「本机读到 258 个应用（1 个非系统），其中 20 个可启动…QUERY_ALL_PACKAGES 生效」 | 数字为 PackageManager 实读；可启动/系统标签区分 |
| 6 | Skills/MCP 接真实 RPC（M-APP2：GatewayRpc / supports 门控 / 诚实副标题 / McpPresets 动态计数） | 技能与 MCP 列表来自网关真实回包 | **半实现** | 机制：`Rpc.kt:162`（supports=READY∧methods 列出）`:329`（refreshSkills）`:346`（setSkillEnabled）；`RpcModels.kt:322/329/342`（mcpSubtitle/skillsSubtitle/methodBadge）；`ui/Pages.kt:175`（进页 refresh）`:218/:282`（`McpPresets.ALL.size` 动态计数，32 项=25 verified+7 guide，`McpPresets.kt` 实数）；RpcTest 26 绿含诚实性断言。**2026-12-03 补记：入口已修复**——`ui/Logic.kt:119-137` 新增 `homeMoreEntries()` 纯数据表（me/skills/mcp/life 四条），`ui/Home.kt:383-410` 渲染瓷砖，`LogicTest.kt:131` 钉住「四个孤儿路由一个都不能少」；`testReleaseUnitTest` 实跑 LogicTest 11 + RpcTest 26 全绿。**剩余**：真机截图待补（本次无常驻模拟器），其余均可复现 | 入口修复已进 2026-12-03 18:05 重打的 release APK（sha256 a2ce0538…，11,226,287 B）；页面可达性由单测+构建双证据支撑，截图按上节命令在模拟器恢复后补 |
| 7 | 配对流程（node.pairing.issue → redeem） | 桌面签发六位码，手机兑换设备令牌 | **未实测**（成功路径） | 手机侧实现完整：`Net.kt:117-123`（redeem→`/api/phone/redeem`）；core 侧 `core/src/gateway/phone.rs:217`（redeem）`:374`（rpc_issue_pairing）、`methods.rs:1132`。失败路径实测：`17-pairing-probe-oldgw.png`（HTTP 308 如实报错）、`18-pairing-redeem-denied.png`（401→「授权已失效…」） | 宿主 18791 为**旧二进制**：无 `/api/phone/redeem` 专用面（POST 落入通用令牌 401「缺少或错误的本地网关 token」，而新源码应回 `pairing_denied`，见 `phone.rs:253-262`）；`/phone` 308→/control/。成功配对**需桌面端新构建配合**，不硬试不造假 |
| 8 | 连接页 IA（桌面配对页 + 入口） | 连接设备页：码输入/测试连接/引导 | **真实实现** | `16-pairing.png`；`ui/Profile.kt:150-200`（PairingScreen）；入口 `ui/Home.kt:511-513`（VM 卡「去配对/配对详情」）、`ui/Chat.kt:357`（来源行「桌面」） | 三步引导 + `adb reverse` 一键复制 + 网关地址/凭据本机加密说明；未配对不画假在线 |
| 9 | 首页 Today | 问候+简报+养成+计划+团队+证据 | **真实实现** | `02-home-default-mode.png` / `38-home-fresh.png`；`ui/Home.kt`（HomeBlocks）`ui/Modes.kt:315-322`（homeCards 按模式重排） | 本地虚拟机卡只报真信号（未配对/busy/lastSync/progress），无假 CPU 假进度；日程卡授权后真读日历 |
| 10 | 每模式独立界面（首页/视频/编程/办公） | 桌面 workspaceMode 四套长相 | **真实实现** | `01-home-office-mode.png`（书斋稿纸）`03-home-video-mode.png`（片场齿孔+琥珀）`04-home-coding-mode.png`（工程台电路+翡翠）`02`（云海蓝）；`ui/Modes.kt:77/93/288`（WorkMode/ModeSpec/specOf）`ui/Theme.kt:68/106-109`（mqFor + 420ms animateColorAsState） | 换模式整 app 渐变换装+卡片重排+专属装饰/开场白/输入提示；会话页随模式换 chip 与 quickPrompts（`05/06` 工程台实测） |
| 11 | 会话（真打字机 + 本机规则引擎 + Artifact 卡） | 对话流式呈现，来源诚实 | **真实实现** | `06-chat-typewriter.png`（「正在写」+ 光标截断在「读▌」，逐字呈现中途实拍）→ `07-chat-reply.png`（完整诚实回复+交接引导）；`ui/Chat.kt:91-165`（2–4 字符/32ms、Job.cancel 补写）；`Brain.kt`（规则驱动不联网） | 来源行「本机 规则驱动，不联网 / 桌面 未配对 / 官网 未绑定」；今日概览 Artifact 三统计为本机真实台账 0/0/0 |
| 12 | 任务（筛选 + 定时区 + 规则推荐） | 任务列表+定时+推荐 | **真实实现** | `08-tasks.png`（五态筛选计数+诚实空态）；`ui/Tasks.kt:80-120`（定时区 scheduled.isNotEmpty 才渲染、如实标「单次」；推荐读真实状态） | 空数据时定时/推荐区隐藏而非摆假卡；本机无 cron 模型不假装循环 |
| 13 | 记忆（文件夹总览 + 摘要叙事 + 全量子路由） | 记忆文件夹+摘要 | **真实实现** | `09-memory.png` / `22-memory-home.png`（六文件夹计数+摘要）`23-memory-all.png`（全量列表）；`ui/MemoryHomeScreen.kt:54-93` | SAF 卡诚实区分「还没授权」≠「没有文件」 |
| 14 | Mallow 陪伴页 | 角色页：陪伴起点+动态/日记+成长 | **真实实现** | `10-mallow.png`；`ui/MallowScreen.kt:51-170` | 「从 2026-12-02 起陪伴·第 1 天」真实日期；动态=近 7 天真实事件，空则如实说空 |
| 15 | 开屏仪式感动效（晨光序章） | 设计稿 §9 首开仪式 | **真实实现** | `26-ritual-act1.png`（云海苏醒+星）`27-ritual-act2.png`（雏菊逐瓣绽放+「一朵雏菊，正为你慢慢睁开眼。」）`28-ritual-act3.png`（Mallow 浮现挥手+花瓣）`29-ritual-act4.png`（承诺逐行淡入）；`ui/Ritual.kt:167`（13.5s 五幕）`ui/Logic.kt:109`（ritualPhaseFor 纯函数，LogicTest 钉边界）；`MainActivity.kt:31-44`（ritual_seen_v1 只播一次） | pm clear 后冷启动实拍四幕；带「跳过」；系统动画关闭时落终帧（reduce-motion） |
| 16 | 云海启动页（回归用户） | 1.65s 淡出 | **真实实现** | `25-splash-cloudsea.png`（淡出中途实拍：云海渐变+雏菊核+Marguerite 字标）；`ui/Splash.kt:63-75`（1.2s+450ms） | 不阻塞主界面装配，纯时间驱动 |
| 17 | 引导 6 页 + 完成时通知申请 | 新手引导 | **真实实现** | `31`~`36-onboarding-*.png`（欢迎/称呼/助理名/方向/连接器/就绪）；`ui/Onboarding.kt:79-217`；`37-notification-dialog.png` | 称呼必填校验、连接器「需要时再问我」诚实文案、完成即弹 POST_NOTIFICATIONS |
| 18 | 我的页（Profile）/ 生态商城 / 成果文件 | 「我的」聚合页 | **半实现 → 入口已修复（截图待补）** | 页面完整：`ui/Profile.kt:74-144`、`ui/Pages.kt:362`；**入口**：`ui/Logic.kt:130`（`QuickEntry("me", "我的", Route.Me)`）+ `ui/Home.kt:397` 渲染 + `ui/MallowScreen.kt:175` RowAction；`LogicTest.kt:131` 钉住路由不可缺失（11 绿） | 原「不可达」缺口已由 #13 入口表修复；剩余为真机截图复核。文案漂移见 C-3（VM_PAIRING_NOTE 仍指旧路径） |
| 19 | 生活渠道页 | 日历/通讯录/短信/相册本机只读 | **真实实现** | `20-life.png`；入口 `ui/Home.kt:414`（日程卡未授权时） | 入口条件化：日历**已授权后**首页不再给 Life 入口（Profile 孤儿后无其他入口）——IA 小缺口，如实记录；隐私说明「不上传、收回即停读」 |
| 20 | 证据 / 团队 / 设置 / 关于 子路由 | 子路由聚合 | **真实实现** | `19-evidence.png` `21-team.png` `11-settings.png` `24-about.png`；`ui/Nav.kt:219-235` | 设置含外观三档/通知开关/8 项授权摘要/清除数据二次确认；关于页版本回读 1.4.0 |
| 21 | 相机能力 | （若对标含拍照） | **未实现** | badging 无 CAMERA 声明；`grep -r CAMERA src/` 零命中 | 手机端无相机功能，非「测不了」而是「没有」；不冒充 | ⚠️ **【2026-12-14 过期标注】** 本行结论已被实测取代：**存单页已有「拍照」入口**（系统相机 Intent + FileProvider，`ui/Receipts.kt:327-343`），**会话输入区也有「拍照」**（`ui/Chat.kt:880`）。`CAMERA` 权限**仍不声明**是有意为之（拍照委派给系统相机应用，声明反而会让既有存单拍照在未授权时失效，见 `src/main/AndroidManifest.xml:110` 注释），所以「badging 无 CAMERA 声明」这半句仍成立，但「手机端无相机功能」这半句**已不成立**。原文保留不删，请勿再据此判断。 |
| 22 | 真机依赖数据（真实通讯录/短信/日历内容、真实相机） | 真实个人数据读取 | **未实测** | 模拟器通讯录/日历/短信为空（回读 0 条为证） | 读取链路已用空数据验证诚实回读；**有数据时的渲染与性能需真机**，模拟器无法代表 |

## 3. 已知诚实缺口（必须列入，不伪装）

### C-1 · 设备令牌在 /ws 上无效（如实降级，非缺陷伪装）

> ⚠️ **【2026-12-14 过期标注】** 本节结论**已被当前代码取代**，原文保留仅作留痕，请勿再据此判断。
> - `/ws` 握手**已同时认主令牌与设备令牌**：手机侧 `phone/Rpc.kt:15-19` 现写明握手同时认两者并逐方法过 `NodeScope`；
>   服务端 `core/src/gateway/server.rs:1519-1538`（握手）、`:1598-1600`、`:1612-1621`、`:1630-1680`（逐方法作用域判定），`core/src/node/scope_map.rs:46-181` 落实方法档位。
> - 因此「设备令牌在 /ws 上无效」**不再成立**；真实约束变成**档位**：`node/mod.rs:75` `DEFAULT_SCOPES` 默认只发 `Observe`，
>   而 `chat.send` 需 `Interact`（`scope_map.rs:125-133`），`models.profiles.list/set_active` **未登记** → `DEVICE_METHOD_NOT_ALLOWED`（`scope_map.rs:179-181` + `methods.rs:540,543`）。
> - 手机侧文案已随之更新：`RpcModels.kt:34`（`SCOPE_MISSING` 引导去桌面端升档）、`ui/Models.kt:226-227`（不再声称设备令牌不能驱动 /ws）。
> - 本节下面「手机侧行为」里「预期收到 UNAUTHORIZED」的描述同属过期；`DesktopPairingInvalidationTest`（11 条）与 `DesktopFailureStatesTest`（7 条）现覆盖四态区分。
> - 仍成立的只有：**配对成功路径未实测**（无真机/模拟器证据，见 `tasks.md` Task 4.6）。

- **事实**：core 网关 `/ws` 握手只认**网关主令牌**——`core/src/gateway/server.rs:1166` `await_connect` →
  `auth::verify(t, &state.token)`（F-T4-01 修复后缺失/错误令牌同走 UNAUTHORIZED）。
  手机配对拿到的**设备令牌**只在 `/api/phone/` 前缀的 HTTP 接口有效（`core/src/gateway/phone.rs`）。
- **手机侧行为**：`Rpc.kt:10-19` 块注释已钉死该判定；以设备令牌发起 `/ws` 预期收到 UNAUTHORIZED →
  `RpcPhase.RPC_UNAUTHORIZED`，UI 显示「RPC 未授权」并给「去配对 / 重试」入口（`ui/Mcp.kt:461` RpcBlockedState），
  **不伪造连接成功**。副标题在未 READY 时只写「未连接 · 数据不落地 / 显示本机清单」（`RpcModels.kt:322-342`）。
- **本次实测边界**：模拟器未配对（旧网关无配对 REST 面，见 #7），故 RPC 通道停在 IDLE/未配对态；
  C-1 的 UNAUTHORIZED 路径由 RpcTest 脚本化帧覆盖（握手三态 + 错误码映射），**真机配对后的 /ws 拒绝态需桌面新构建联调**。
- **解法方向**（不在本 lane 实施）：桌面端补一个设备级 RPC 授权方法；当前方法面没有，故不猜方法名。
  与 README.md:90 登记一致。

### C-2 · 「我的」页簇 UI 不可达（IA 重构丢入口）——**2026-12-03 已修复**

原缺陷：`Route.Me` 全仓无 `nav.go`，Profile/Skills/MCP/商城/成果文件不可达。
**修复（#13 入口补全，非改 IA）**：`ui/Logic.kt:126-137` `homeMoreEntries()` 四入口纯数据表 +
`orphanRoutesToBridge` 对账清单；`ui/Home.kt:383-410` 首页第二行渲染瓷砖（图标映射 `Home.kt:575`）；
`ui/MallowScreen.kt:175` 补「我的」RowAction；`LogicTest.kt:131` 断言四个孤儿路由一个都不能少。
**证据**：`testReleaseUnitTest` 实跑 `LogicTest 11 passed / RpcTest 26 passed`（2026-12-03 18:05，
XML 见 `build/test-results/testReleaseUnitTest/`）；release APK 同步重打（18:05，sha256 a2ce0538…）。
**残留**：真机截图未补（本机无常驻模拟器，启动后按上节命令 5 分钟内可补）；文案漂移见 C-3。

### C-3 · 文案与实际 IA 漂移

`Brain.kt:83/98`、`ui/Home.kt:550`（VM_PAIRING_NOTE）仍引导用户去「我的 → 桌面配对 / 生活渠道」，
但「我的」不可达；实际可用入口是首页 VM 卡「去配对」与日程卡。文案需随 C-2 一并修正。

### C-4 · 生活渠道入口条件化

日历授权后首页日程卡变为纯展示（`ui/Home.kt:410-420`），Life 页失去首页入口（Profile 孤儿后无替代）。
功能本身真实（`20-life.png`），但可达性随权限状态变化，属 IA 小缺口。

### C-5 · 配对成功路径未实测

宿主 18791 旧二进制无配对 REST 面（探针证据见 #7 与 `probe-redeem.json`）。
`node.pairing.issue`（`methods.rs:1132`）需新构建桌面端签发码才能走通 issue→redeem→progress 全链。
**标记：未实测，需桌面端新构建配合。** 本次只实测了手机侧失败路径的诚实降级（308/401 均如实报错，不造假配对）。

## 4. 判定计数

| 判定 | 数量 | 行号 |
|---|---|---|
| 真实实现 | **17** | #1–5, #8–17, #19, #20 |
| 半实现 | **2** | #6（Skills/MCP 机制真实但页面不可达）, #18（我的页簇不可达） |
| 未实现 | **1** | #21（相机：无声明无代码） |
| 未实测 | **2** | #7（配对成功路径，需桌面新构建）, #22（真机个人数据） |

合计 22 项。另：C-1 为服务端授权边界的如实降级，单列不计入上表功能判定。

## 5. 复现附录

```bash
# APK 核验（退出码不经管道）
BT=/c/Users/Administrator/AppData/Local/Android/Sdk/build-tools/36.1.0
"$BT/aapt.exe" dump badging <apk> > aapt-badging.log 2>&1; echo AAPT_EXIT=$?
"$BT/apksigner.bat" verify --print-certs <apk> > apksigner-verify.log 2>&1; echo SIGNER_EXIT=$?
# 安装与启动
adb -s emulator-5554 install -r <apk> > install.log 2>&1; echo INSTALL_EXIT=$?
adb -s emulator-5554 shell am start -n app.marguerite.phone/.MainActivity
# 截图 / 导航
adb -s emulator-5554 exec-out screencap -p > NN-<name>.png
adb -s emulator-5554 exec-out uiautomator dump /dev/tty > ui-<name>.xml
# 首开仪式复现（会清空本机应用数据）
adb -s emulator-5554 shell pm clear app.marguerite.phone
# 旧网关配对探针（无需任何令牌）
curl -s -X POST -H "Authorization: Bearer 000000" http://127.0.0.1:18791/api/phone/redeem
```

截图清单（42 张）：01–04 首页四模式 · 05–07 会话（空态/打字机中途/完整回复）· 08 任务 · 09/22/23 记忆 ·
10 Mallow · 11 设置 · 12–15 权限中心与日历/通讯录授权 · 16–18 配对页与旧网关失败路径 · 19 证据 · 20 生活渠道 ·
21 团队 · 24 关于 · 25 云海启动页 · 26–29 仪式四幕 · 30 仪式结束/引导首页 · 31–36 引导六页 · 37 通知弹窗 ·
38 全新首页 · 39–40 SAF/应用枚举 · 41–42 SAF 系统选目录与授权回读。

> 纪律声明：本次验收未运行 cargo / verify.sh（主会话占用编译），未做任何 git 写操作；
> 网关令牌未写入任何交付文件、日志或本汇报。唯一例外已处置：旧网关 `/control/` HTML 的
> `data-ws-token` 属性内嵌主令牌（回环托管的既有设计），curl 探针日志 `probe-phone2.json` 曾随之落盘，
> 发现后已立即脱敏为 `REDACTED-GATEWAY-TOKEN`，全目录复检零残留；该令牌从未进入本仓或汇报。
> 所有结论附本次实测退出码或截图/代码证据。
## 2026-12-11 — 设备 hello 身份 + 角色档位（构建证据）

- 源码改动：设备令牌握手改为如实回报 `{isOwner:false, kind:"device", deviceId, label, scopes}`（`core/src/gateway/{protocol,server}.rs`）；手机端 `DeviceSelf`/`parseDeviceSelf`/`roleLabelOf` 与「设备」页「本机档位」行（`Rpc.kt`/`RpcModels.kt`/`ui/Devices.kt`）。
- 编译：`JAVA_HOME=<Android Studio JBR> ./gradlew --no-daemon :compileDebugKotlin` → **BUILD SUCCESSFUL**。
- 正式包：`MARGUERITE_SITE_BASE_URL=https://marguerite.gxggm.com ./gradlew --no-daemon :assembleRelease` → **BUILD SUCCESSFUL in 2m 7s**。
  - 产物 `build/outputs/apk/release/MargueritePhone-release.apk`，64,145,787 B；versionName 2.0.0 / versionCode 11。
  - APK SHA256 `2dac29c3253ec2c7fec68674a4258f16e09b1544fecc72a649e0e07a7137c17c`；签名证书 SHA-256 `2d08ab0de…`（仓库内 `build/marguerite-release.jks`）。
  > ⚠️ **【2026-12-14 过期标注】** 上面两行的**体积与 APK SHA256 均已过期**，原文保留仅作 12-11 那次构建的留痕：
  > - 该产物已被后续构建覆盖，**无法再回读复核**；当前 `build/outputs/apk/release/` 里的不是这一份。
  > - **体积与 SHA256 的唯一真源是门禁当次输出**：`python scripts/check-mobile-artifact.py`（exit 0 = 体积在 50–80 MiB 界内、`apksigner verify` rc=0、SHA256 两次回读一致）。**本文件与任何文档都不要再复制这些数字** —— 产物每重打一次它们就过期一次（`scripts/check-mobile-artifact.py` 的 docstring 曾因同样原因漂移，已于同日更正）。
  > - 签名证书 SHA-256 `2d08ab0de…` 这一项**未过期**：门禁实跑读到的 `signer_sha256` 与之逐字一致（同一把 `build/marguerite-release.jks` 正式发布密钥）。
  > - 另注：仓库根 `release/Marguerite-Android-v2.0.0-release.apk`（64,145,787 B，12-11 15:18）与本记录**大小一致但 SHA256 不一致**（`F2D187A5…`），对应关系未核验，引用前须重新 `apksigner verify --print-certs` + SHA256 对账。
  - 交付副本：`release/Marguerite-Android-v2.0.0-release.apk`。
- `sdk-debug.py acceptance`（旧 Java 壳路径）：修复 aapt2 重复资源（brand 作为覆盖层）与品牌色生成物纳入后 **EXIT=0**，产物 SHA256 `f74d08c0…`，仅用于验证打包链路。
- 未做：真机/模拟器安装与截图（按本轮「不做测试、调试台账另起一轮」口径留待测试轮）；`sdk-debug.py release` 需受保护外置密钥库与四口令，本会话不可得，正式签名以 gradle 路径为准。
