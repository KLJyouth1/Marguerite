# Android 手机端（Compose 版，1.4.0）

从 1.1.0 起，手机端改为 **单 Activity + Jetpack Compose + Material3**，旧的两个 Java Activity 壳体保留在 `legacy-java-shell/`，不再参与构建。

**1.4.0（2026-12-02）**：把桌面端那套「每个工作模式一套长相」搬进手机——
① **模式系统**（`ui/Modes.kt`）：`WorkMode` = 首页 / 视频 / 编程 / 办公，key 与桌面端
`workspaceMode`（`home|video|coding|office`）逐字对齐，主色也沿用桌面 `tokens.ts`
（视频琥珀 `#F5A524`、编程翡翠 `#34D399`、办公藏青 `#1E4FA3`，浅色下按对比度压深）。每模式一份 `ModeSpec`
（强调色 / 画布底色 / 云海渐变 / 输入框提示语 / 4 条开口建议 / 标题字形），经 `mqFor(base, mode)` 只替换
`Mq` 的强调色层、中性色一律不动，`MargueriteTheme` 里对四个字段做 `animateColorAsState`，所以换模式是
整 app 420ms 渐变换装而不是闪跳；选择存 `work_mode` 偏好，脏值回落首页。
② **Today 模式条与换序**（`ui/Home.kt`）：云海 hero 下方一行图标+文字胶囊（选中项用该模式主色，按下缩放 0.97），
卡片顺序按模式重排（`homeCards(mode)`，同一批真实数据、只是排序与侧重不同），卡片入场 60ms 逐项错开，
且只在**首次**进入该模式时播放（`nav.introPlayed` 记账，回 tab 不重播）；换模式不会重建 `HomeScreen`，
所以每日首访、桌面进度查询这些副作用不会被重复触发。
③ **本地虚拟机卡**：原「团队与桌面」+「Desktop」两张合成一张「本地虚拟机」，只如实汇报网关真给的信号
（配对没有、`busy`、`lastSync`、`progress.percent`、`notice`），未配对写「配对的桌面端里住着你的虚拟机」，
已配对写「已连桌面 · 虚拟机控制台在桌面端打开」，读不到就写「待桌面端开启 / 读取失败」——
桌面端目前没有 VM 状态 RPC，所以这里不画假在线、假 CPU、假进度条。
④ **会话页真打字机**（`ui/Chat.kt`）：删掉 `delay(420)` + 整段追加，改为拿到 `Brain` 完整回复后按
2–4 字符 / 32ms（长回复自动缩间隔，整段约 3 秒）逐字呈现，未落台账前单独画一条带光标的气泡，
完成时才 `appendMessage` 一次；换会话、离开页面、发下一条都会 `Job.cancel()` 取消当前呈现，
取消时把已生成的完整回复补写回去（不丢字也不留半截）。会话页随模式换装：顶栏模式 chip、
输入框占位语取自 `ModeSpec.composerHint`、建议条 = `quickPrompts`（点了直接发），
`Brain.respond` 多一个默认 `HOME` 的模式参数，按模式换开场与追问结构，仍是本机规则引擎，
末尾照实说「深度推理要在桌面端交给真引擎」。
⑤ **Skills 与 MCP 接真 RPC**（`Rpc.kt` 一族 + `ui/Mcp.kt` + `ui/Pages.kt` 的 `SkillsScreen`）：进页即
`refreshSkills()` / `refreshMcp()`，网关技能表来自 `skills.list` 回包、MCP 服务器来自 `mcp.servers.list`
（健康态再叠 `mcp.servers.status`、工具数叠 `mcp.tools.list`，没上报就写「未上报」而不是 0）。开关与增删改
只在 `supports(...)` 为真（READY 且服务端列出该方法）时才打网关，否则保持本地行为并明写
「本地暂存，未同步到桌面端」；副标题在未 READY 时是「未连接 · 数据不落地 / 显示本机清单」，
预置目录计数改成 `McpPresets.ALL.size` 动态取，不再写死「32 项」。
**1.3.1（2026-12-02）**：按 muse 手机端截图做视觉校准——① 底栏由通栏改为悬浮白色胶囊
（五个纯图标、选中项落在浅色圆角块，文字说明留给读屏，`ui/Nav.kt` 的 `FloatingDock`）；
② 浅色底色由灰白改为雾蓝，白色卡片靠雾蓝投影分层、不再描边（`ui/Theme.kt`、`ui/Ui.kt` 的 `MqCard`）；
③ Today 顶部改为居中头像 + 名字胶囊 + 简报气泡（`ui/Home.kt`）；④ 顶部云海渐变改为柔化版并延伸到
状态栏之下（`ui/AppChrome.kt` 的 `CloudseaGradientSoft`），Today 与 Mallow 页不再有硬边色带。
深色模式保留描边、不加投影。功能与数据来源不变。
**1.3.0（2026-12-02）**：全新四支柱信息架构（`docs/design/marguerite-next-ia-2026-12-02.md`，
照 muse.ai 三端截图构思）——底栏 Today/会话/任务/记忆/Mallow；Today 加倒计时计划卡+
团队与桌面卡+证据入口；任务加定时任务区+规则推荐；记忆改文件夹总览+摘要叙事
（全量列表降为子路由）；Mallow 陪伴角色页（陪伴起点+动态/日记+成长）；证据/设置降为子路由。
**1.2.3（2026-12-02）**：视觉调研 × 79 条要求对表落地（`docs/design/visual-research-and-requirements-audit-2026-12-02.md`）——
① Mallow 养成（`MallowGrowth.kt`，与 webui 同键同阈值：摸头+2/完成任务+5/每日首访+3，
连续天数、种子→发芽→开花、四件里程碑装扮穿戴渲染）；② 对话内「今日概览」Artifact 卡
（muse.ai 对话页模式：来源横幅+三统计卡+Artifact 标签，数据为本机真实台账）；③ 输入区白 pill。
**1.2.2（2026-12-02）**：仿 muse 动态状态头像落地（`ui/MallowAvatar.kt`，Mallow 为形象）——
15 态对齐桌面端 DollCompanion；接线三处：Home 问候行（任务进行=在笔记本打字打字动画、
深夜 23–5 点=打瞌睡 Zzz、其余待机呼吸+眨眼）、Chat 思考气泡（侧头+漂浮点）、
Chat 助理消息头像（待机呼吸）。只由真实信号驱动，无信号状态不摆拍。
MCP 预置（44 项目录，与桌面 mcpCatalogData 同源）自 1.2.1 已就位。

## 结构

- `src/main/java/app/marguerite/phone/Model.kt`：全部数据类、`AppModel`（SharedPreferences 持久化）、16 条内置 Skill。
- `Net.kt`：`PrivateStore`（AES-GCM，alias `phone.workspace.v1`）、`Http`、`DesktopLink`（USB 转发到桌面网关 `127.0.0.1:18790`，只看进度）、`OfficialAccount`（官网设备码流程，只发往构建期固定站点）。
- `Rpc.kt` / `RpcModels.kt` / `Ws.kt` / `Json.kt`：桌面网关的**真 RPC 通道**（1.4.0 起）。`Ws.kt` 是自己实现的 RFC6455 帧编解码（`WsSocket : RpcPipe`），`Json.kt` 是纯 JVM 的 JSON 层（单测里 org.json 是桩，故不依赖 Android），`RpcModels.kt` 只做解析与「未上报 / UNKNOWN」这类诚实标签，`Rpc.kt` 是 UI 可观察状态机（`RpcPhase`：IDLE / CONNECTING / RPC_UNAUTHORIZED / UNREACHABLE / READY）。方法名与参数一律取自桌面 `core/src/gateway/methods.rs`（`mcp.servers.*`、`mcp.tools.list`、`skills.*`），并以握手回包 `features.methods` 为准——**服务端没列出的方法一律显示「当前网关版本不支持」，不猜方法名、不把本地写入说成已同步**。
- `BridgeService.kt`：桌面链路心跳前台服务（`FOREGROUND_SERVICE_TYPE_DATA_SYNC`）。是否常驻由用户开关决定（`BridgeCtl.desired`），`running` 只由服务真实回执置位，启动被系统拒绝就落 `lastError` 并撤掉意图，不虚标在线。
- `Life.kt`：通讯录 / 日历 / 短信 / 相册只读、`Reminders`（AlarmManager 精确提醒 + 开机重排）、`Artifacts`（SAF 导入与分享）。
- `Permissions.kt`：系统授权的真实状态机——`PermState` 五态（未申请/已授权/已拒绝/永久拒绝/受限）+ `PermProbe`（checkSelfPermission / shouldShowRequestPermissionRationale / AppOps / `canScheduleExactAlarms` / `areNotificationsEnabled` / `persistedUriPermissions`）+ `PermLedger`（「没问过」与「问过被拒」的本机记账）+ `Saf`（目录树授权、递归真实计数、撤销回读）。**状态只能由系统 API 读出来，读不出来就不给绿。**
- `ui/PermissionCenter.kt`：系统授权中心（`Route.Permissions`）——8 类能力矩阵（闹钟 / 使用时长 / 日历 / 通讯录 / 文件与媒体 / 位置 / 通知 / 短信，媒体库照片/视频/音频逐类五态）、SAF 多根目录卡（真实遍历计数、2000 项截断如实标 `2000+`、系统撤销后按孤儿目录报「读不到」）、应用枚举 tab（QUERY_ALL_PACKAGES 与可见性过滤的真实区分）、onResume 回屏重查、每行「试一试」为真实调用（真定位 / 真通知回读 / 真闹钟落触发证据）。
- `Brain.kt`：**规则驱动**的本机助手（记事、建任务、提醒、查任务、交接便签），不联网，不冒充大模型；`respond(model, input, mode = HOME)` 的模式参数只换措辞结构，不加任何云端调用。
- `ui/`：`Theme.kt`（品牌色：Ink `#0B0E14`、Brand Blue `#1A56DB`、暗色 UI 蓝 `#60A5FA`、Strike 橙 `#F56600` 只用于花心；`mqFor(base, mode)` 只做强调色层换装）、`Modes.kt`（`WorkMode` / `ModeSpec` / `LocalWorkMode` / 模式胶囊条 / 模式徽章 / 模式纹理 hero / 逐项入场 `ModeStaggered`）、`Ui.kt`（`DaisyMark` 六瓣雏菊 + 六边形核、卡片、按钮、输入框）、`Nav.kt`（自写返回栈 + Scaffold + 底栏）、`Onboarding.kt`（6 页）、`Home.kt`、`Chat.kt`、`Tasks.kt`、`Evidence.kt`、`Profile.kt`、`Mcp.kt`（MCP 目录 / 添加面板 / 逐服务器工具表与本机授权 chip，数据全部来自 `GatewayRpc`）、`Pages.kt`（记忆 / Skills 与 MCP / 生态商城 / 成果文件 / 团队 / 生活渠道）。

## 构建（在此目录）

需要 JDK 17+（本机用 Android Studio 自带 JBR 21）、Android SDK platform 35 与 build-tools 36.0.0；`local.properties` 写 `sdk.dir`（已 git-ignore）。

| 目标 | 命令 |
| --- | --- |
| Debug | `gradle :assembleDebug` → `build/outputs/apk/debug/MargueritePhone-debug.apk` |
| Release（已签名） | 先设置 `MARGUERITE_SITE_BASE_URL=https://<官网 origin>`，再 `gradle :assembleRelease` → `build/outputs/apk/release/MargueritePhone-release.apk` |

Release 规则：`SITE_BASE_URL` 必须是 HTTPS；签名信息读 `build/keystore.properties`（`storeFile/storePassword/keyAlias/keyPassword`），密钥库 `build/marguerite-release.jks`，两者都在 `build/` 下，不入库。丢失密钥库就无法发布同包名的升级，请自行备份到仓库外。

2026-11-29 自签证书 SHA-256：`2d08ab0deb8765acfa2c510b947d720f72ef1b38653b163c7e48922e30c2bb38`。

## 验证（2026-11-29）

- `gradle :assembleDebug` / `:assembleRelease` 均 BUILD SUCCESSFUL。
- `apksigner verify --print-certs` 通过，签名者为上述自签证书。
- 模拟器（android-36.1 x86_64）安装 release 包：6 页引导可走完，首页 / 会话 / 任务 / 证据 / 我的 五个 tab 打开无崩溃；会话发送一条消息得到本机模式的诚实回复；暗色、亮色两种系统主题都正常渲染。截图见 `D:\Downloads\Marguerite-records\shots\`。

## 已知限制

- 官网账户接口（`/api/license/device/*`）没有部署在 GitHub Pages 静态站上，申请设备码会得到“请求失败”的真实提示，不会伪造权益。
- 桌面配对依赖 USB 转发（`adb reverse tcp:18790 tcp:18790`），网关只有回环地址，局域网配对不可用。
- 相册缩略图暂用占位图（未引入图片解码库）。
- 1.2.0 起有 JVM 单测：`gradle :testDebugUnitTest` → `LogicTest.kt` 8 个 + 1.4.0 新增 `RpcTest.kt` 26 个（共 34 个，全绿）。`RpcTest` 用脚本化 `RpcPipe` 喂帧，覆盖 WS 地址映射、RFC6455 编解码/分片/ping/close、握手三态、错误码映射，以及**诚实性断言**：通道未 READY 时副标题不得出现计数、`methodBadge` 不得把本地写入说成已同步、未上报字段只能是「未上报 / UNKNOWN」。
- 1.4.0 Skills/MCP 真 RPC 的边界（2026-12-03）：`/ws` 握手只认网关主令牌，配对拿到的**设备令牌**只在 `/api/phone/` 前缀的 HTTP 接口有效，所以真机上这条通道预期停在「RPC 未授权」——界面照实显示该态并给「去配对 / 重试」入口，不伪造连接成功。要让设备令牌能开 `/ws`，需要桌面端补一个设备级 RPC 授权方法（本仓当前方法面里没有，故不猜方法名）。技能开关有 `skills.setEnabled`（参数 `{name, enabled}`），MCP 增删改与探活在 `mcp.servers.*`；**逐工具授权**桌面端没有对应方法，因此只在 Keystore 本机存证并标注「本机」。
- 1.4.0 权限矩阵真实化（2026-12-03）：运行时权限全部按 `src/main/AndroidManifest.xml` 真实声明并接真实系统判定（仓库根目录那份 `AndroidManifest.xml` 只是 `sdk-debug.py` 的旧参考件，不参与构建）；Android 13/14 媒体适配走 `READ_MEDIA_IMAGES/VIDEO/AUDIO`（34+ 的 `READ_MEDIA_VISUAL_USER_SELECTED` 判为「受限·只给选中的照片」，≤32 回落 `READ_EXTERNAL_STORAGE` 并 `maxSdkVersion=32`）；写回日历、视频/音频读取等做不到的能力在授权中心明写「未实现」，不画绿勾。
- 1.2.0 新增：安静雏菊（首页）、晨昏纸面（会话底色）、核验收件箱（证据页）、今日一页 + TTS、会话日期分隔 / 打字三点 / 「+」弹层 / 能力来源三点、引导第 5 页连接器卡片。未做真机测试。
- 1.2.1（muse-bridge 落地）：云海视觉令牌（`ui/AppChrome.kt`，app-ui macaron `--app-*` + 云海 `--cs-*`，装饰面不改正文色，Strike ≤4% 纪律不变）、首页顶部云海渐变 hero、云海启动页（`ui/Splash.kt`，雏菊呼吸 + 金色微光条，1.2s 后 450ms 淡出 / 1.65s 卸载，纯时间驱动对齐设计稿 §9）。Profile 头像与「关于」品牌标接虹彩珍珠环（`AppAvatarRing`，环 3dp + 白缝 2dp + 六 stop sweep 渐变，对齐 app-ui §1.7 验收「虹彩只在环上」）。Skills 与 MCP 页新增 **MCP 预置目录**（`McpPresets.kt`，与桌面 `mcpCatalogData.ts` 44 项同源：25 已核实 + 7 指南上手机，12 项待核实按桌面纪律不上；选定只预填名称，地址按文档获取、授权执行在桌面端，不伪造一键连上）。未做真机测试。

## 测试约定

- **Robolectric + Compose 下，`performClick()` 在 `ModalBottomSheet`（Dialog 窗口）内的节点上不触发 `onClick`。**
  探针实测（临时 `ProbeClickTest` 打印的计数）：普通按钮 1 次、`CompositionLocal` 提供的普通按钮 1 次、
  `ModalBottomSheet` 内按钮 0 次、外面再包一层 `ModalBottomSheet` 的按钮 0 次。
  因此**面板内交互必须用 `performSemanticsAction(SemanticsActions.OnClick)`**
  （仓库现有用法见 `src/test/java/app/marguerite/phone/ui/ExternalJumpFailureTest.kt`）；
  用 `performClick()` 不报错、只是静默点不动，会把「测试没点中」误判成「产品没接线」。
