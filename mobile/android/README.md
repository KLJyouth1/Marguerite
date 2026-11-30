# Android 手机端（Compose 版，1.2.0）

从 1.1.0 起，手机端改为 **单 Activity + Jetpack Compose + Material3**，旧的两个 Java Activity 壳体保留在 `legacy-java-shell/`，不再参与构建。

## 结构

- `src/main/java/app/marguerite/phone/Model.kt`：全部数据类、`AppModel`（SharedPreferences 持久化）、16 条内置 Skill。
- `Net.kt`：`PrivateStore`（AES-GCM，alias `phone.workspace.v1`）、`Http`、`DesktopLink`（USB 转发到桌面网关 `127.0.0.1:18790`，只看进度）、`OfficialAccount`（官网设备码流程，只发往构建期固定站点）。
- `Life.kt`：通讯录 / 日历 / 短信 / 相册只读、`Reminders`（AlarmManager 精确提醒 + 开机重排）、`Artifacts`（SAF 导入与分享）。
- `Brain.kt`：**规则驱动**的本机助手（记事、建任务、提醒、查任务、交接便签），不联网，不冒充大模型。
- `ui/`：`Theme.kt`（品牌色：Ink `#0B0E14`、Brand Blue `#1A56DB`、暗色 UI 蓝 `#60A5FA`、Strike 橙 `#F56600` 只用于花心）、`Ui.kt`（`DaisyMark` 六瓣雏菊 + 六边形核、卡片、按钮、输入框）、`Nav.kt`（自写返回栈 + Scaffold + 底栏）、`Onboarding.kt`（6 页）、`Home.kt`、`Chat.kt`、`Tasks.kt`、`Evidence.kt`、`Profile.kt`、`Pages.kt`（记忆 / Skills 与 MCP / 生态商城 / 成果文件 / 团队 / 生活渠道）。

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
- 1.2.0 起有 JVM 单测（`src/test/java/app/marguerite/phone/LogicTest.kt`，6 个）：`gradle :testDebugUnitTest`。
- 1.2.0 新增：安静雏菊（首页）、晨昏纸面（会话底色）、核验收件箱（证据页）、今日一页 + TTS、会话日期分隔 / 打字三点 / 「+」弹层 / 能力来源三点、引导第 5 页连接器卡片。未做真机测试。
