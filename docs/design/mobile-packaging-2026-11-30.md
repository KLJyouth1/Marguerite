# Marguerite 移动端出包与源码位置决策

> 决策员：Muse（Noah 授权决定本事项）
> 状态：**仅 staged，未推送、未改仓库、未创建账号、未发真实请求、未写真实密钥**
> 依据：`~/MEMORY.md`、`~/workspace/marguerite-windows-checklist.md`（附录 A–D）
> 仓库：`KLJyouth1/Marguerite`，分支 `muse-bridge`

---

## 0. 结论（先说结果）

**从本仓库出不了 Android / iOS 安装包。不要给任何“能出包”的错误预期。**

原因逐条（均已只读核实，见 §1）：

1. **缺 Gradle 工程**：仓库根目录与 `brand/app/android/` 下均无 `build.gradle`、`settings.gradle`、`gradlew`，逐路径查询均返回不存在。
2. **缺 Android 清单与源码**：无 `AndroidManifest.xml`（根目录与 `brand/app/android/` 下均无），无任何 `.kt` / `.java` 源码文件；`brand/app/android/` 只有启动图标（`mipmap-*`）与 1 个背景色 XML。
3. **缺 Xcode 工程**：`brand/app/ios/` 下无 `*.xcodeproj/project.pbxproj`，无 `Info.plist`，无 `AppDelegate.swift`，无任何 Swift / Objective-C 源码；只有 AppIcon 图标 PNG 与 `Contents.json`。
4. **源码不在库内**：Android App 源码不在 `muse-bridge` 这个仓库里。可能在另一个仓库，或在 Noah 本机——**未核实**，本文不编造位置。
5. **没有可执行的出包入口**：仓库内没有任何 Android / iOS 构建脚本或 CI 工作流能产出 APK / AAB / IPA。图标文件本身不能编译成安装包。

**本仓库现在就能出的东西（核实无误）：**

| 产物 | 版本 | 出包入口 | 产物形态 |
|---|---|---|---|
| 桌面端（Tauri 2 + Vue） | 0.2.25 | CI 工作流 `.github/workflows/desktop-installer.yml`（手动触发 `workflow_dispatch`），或 Windows 本机 `scripts\package_full.cmd public` + `installer\build.ps1` | MSI + NSIS `.exe`，再经安装器壳产 `MargueriteSetup.exe` / `MargueriteDownloader.exe` |
| App：工作台（Workbench） | 1.1.0 | `python workbench/packaging/package_workbench.py`（先跑 `check_version_sync.py`，先在 `workbench/frontend` 跑 `npm run build`） | `workbench\dist\Marguerite_Workbench_1.1.0.zip`，解压后 `start.bat` 在 `http://127.0.0.1:8011` 运行 |

注意：上面两样是**本仓库能出的全部**。所谓“Android App 1.1.0 / 1.2.0”与工作台 1.1.0 只是版本号数字相近，**未核实**它们是否为同一产品、是否共享代码——不要把工作台 zip 当成 Android 安装包发给用户。

---

## 1. 只读核查记录（本次核查的全部证据）

- **核查日期**：2026-11-29（PST；对应 UTC 2026-11-30）
- **核查方式**：GitHub 连接器只读（`get_file_contents` 目录清单 + 逐路径存在性查询、`list_commits`）；未克隆、未推送、未写任何内容。
- **核查对象**：`muse-bridge` 分支头，提交 `e6b8157dca4804c2dcb4cfee0d12f167cfda9a2e`（经 `list_commits` 确认，提交信息为“ci: desktop-installer.yml 落地 Muse 设计稿（docs/design/ci-desktop-installer-2026-11-30.md）— 由本机过快闸的提交 03165fa2 同字节落地”，作者 `KLJyouth1`，提交时间 `2026-11-30T04:08:36Z`）。

### 1.1 `brand/app/android/` —— 只有图标与 1 个资源文件

目录清单（7 个子目录，无任何文件在顶层）：

- `mipmap-anydpi-v26/` —— 仅 `ic_launcher.xml`（334 字节，自适应图标前景/背景定义）
- `mipmap-hdpi/` —— 仅 `ic_launcher.png`（4474 字节）等启动图标 PNG
- `mipmap-mdpi/`、`mipmap-xhdpi/`、`mipmap-xxhdpi/`、`mipmap-xxxhdpi/` —— 同为各密度启动图标 PNG
- `values/` —— 仅 `ic_launcher_background.xml`（121 字节）

逐路径查询确认**不存在**的文件：

- `build.gradle`（根目录）——不存在
- `settings.gradle`（根目录）——不存在
- `gradlew`（根目录）——不存在
- `AndroidManifest.xml`（根目录）——不存在
- `brand/app/android/AndroidManifest.xml` ——不存在
- `brand/app/android/build.gradle` ——不存在

结论：该目录是**图标资源包**，不是 Android 工程。没有构建配置、没有清单、没有源码。

### 1.2 `brand/app/ios/` —— 只有图标与 1 份索引文件

目录清单返回的全部内容均为 `AppIcon-*.png`（如 `AppIcon-20x20@1x.png` 724 字节、`AppIcon-512@2x.png` 37935 字节等）与 1 份 `Contents.json`（SHA `34034cd06578d4033f17ca44c9808c863c8a77bb`，内容为图标尺寸/idiom/scale 索引）。

逐路径查询确认**不存在**的文件：

- `brand/app/ios/Marguerite.xcodeproj/project.pbxproj` ——不存在
- `brand/app/ios/Info.plist` ——不存在
- `brand/app/ios/AppDelegate.swift` ——不存在

结论：该目录是 **Xcode AppIcon 图标集**，不是 iOS 工程。没有工程文件、没有 Info.plist、没有源码。

### 1.3 `workbench/packaging/` —— 出包入口如记忆所述，核实通过

目录清单（3 个文件）：

- `check_version_sync.py`（1873 字节，SHA `677d4e04…`）
- `consolidate_layout.py`（4009 字节，SHA `4c9bdd1c…`）
- `package_workbench.py`（10444 字节，SHA `9da1f67e7d255bcf38d23e927a89a1fab598995c`；文件头写明“Package the Marguerite Workbench into a distributable zip + verified layout”，用法 `python workbench/packaging/package_workbench.py`）

另核实 `workbench/VERSION` 内容为 `1.1.0`（SHA `1cc5f657e054cf13e5a0ac45d475d8caab594d9f`）。与 Windows 清单附录 B1 所述一致。

### 1.4 桌面端出包入口 —— 核实通过

- `scripts/package_full.cmd` 存在（SHA `d5b3ea39451dcccd69015317ec6710258fb9fdd1`）。
- `installer/build.ps1` 存在（SHA `730c2a412fc3300c9ce18c07ae90d952c441fd1d`；参数含 `-Channel public`、`-Payload`，与清单附录 A4 一致）。
- `.github/workflows/desktop-installer.yml` 存在（SHA `a149b76a36268a16a5ff4315909bd001d9b9a856`；仅 `workflow_dispatch` 手动触发，不自动跑、不创建 Release，与清单附录 A 一致）。

### 1.5 核查方法说明与局限

- GitHub 的 `search_code` 未能限定到本仓库（返回全站结果），故**未采用**其结果；上述“不存在”的结论以目录清单 + 逐路径查询的返回为准。
- 本次核查只覆盖 `muse-bridge` 头 `e6b8157d`。以下**未核实**：`muse-bridge-wip` / `audit/guard-and-test-selfproof` 等其他分支是否含有移动端源码；Noah 本机未提交工作里是否含有移动端源码；Android App 源码是否在另一个仓库。
- 仓库可见性不在本次核查范围内。据 `MEMORY.md` 更新，2026-11-29 21:12 PST 仓库已由 Noah 改为私有（未由本次核查独立核实）；本次核查通过 GitHub 连接器仍可只读访问，不影响上述结论。

---

## 2. 需要 Noah 提供什么（逐项清单，未提供前无法开工）

请 Noah 逐项回复；**缺任何一项标 ★ 的，Android / iOS 出包都无法开始**。

### Android（★ 为必需）

1. ★ **Android App 源码位置**：仓库地址 + 分支（或源码压缩包）。若在 Noah 本机，请说明本机路径；若在另一仓库，请给仓库名与分支。
2. ★ **工程形态确认**：源码是原生 Android（Kotlin/Java + Gradle）、还是 Flutter / React Native / Tauri Mobile / Capacitor 等跨平台方案？——不同方案出包命令完全不同，**未核实**，不得假设。
3. ★ **应用标识**：包名（applicationId，如 `com.xxx.marguerite`）、版本号与版本名（1.1.0 / 1.2.0 具体指哪一个，versionCode 是多少）——**未核实**。
4. ★ **签名材料位置**：release keystore（`.jks` / `.keystore`）文件位置、keystore 密码、key 别名与 key 密码。**不要把密码写进聊天记录或仓库**；只说明文件在哪、密码由谁在出包时现场提供。
5. **目标系统版本与机型**：最低 Android 版本（minSdk）、目标版本（targetSdk）、需实测的机型/模拟器清单。
6. **分发方式**：只要 APK（侧载安装）还是要 AAB（上架 Google Play）？如需上架，Google Play 账号与应用条目是否已建——**未核实**。

### iOS

7. **是否需要出包**：请 Noah 明确 iOS 是否本次就要出包，还是暂缓。——在此之前，iOS 按“暂缓、只保留图标资源”处理。
8. 如需出包，★ **Xcode 工程位置**：`.xcodeproj` / `.xcworkspace` 所在仓库 + 分支（或源码包），以及 Bundle ID。
9. ★ **签名材料位置**：分发证书（`.p12`）与描述文件（`.mobileprovision`）位置、Apple Developer 账号（Team ID）——**未核实**，不要把证书文件或密码发进仓库。
10. **目标系统版本与机型**：最低 iOS 版本、需实测的机型（iPhone / iPad）。
11. **分发方式**：TestFlight 内测、Ad Hoc 分发，还是 App Store 上架？如需上架，App Store Connect 条目是否已建——**未核实**。

### 通用

12. **图标复用确认**：`brand/app/android/` 与 `brand/app/ios/` 的现有图标是否就是要用的正式图标？如是，拿到源码后直接把这两组资源并入工程；如否，请提供新图标。
13. **版本号归属**：Android App 的 1.1.0 / 1.2.0 与工作台 1.1.0、桌面端 0.2.25 三者是否独立演进？请确认，以免发版时版本号张冠李戴。

---

## 3. 拿到源码后的出包路线（检查清单）

> 以下路线是**通用检查清单**，不是已验证的命令。源码到手后，须先按源码里的真实工程文件（`build.gradle` / `Podfile` / `.xcodeproj` 等）把命令逐条核对一遍再执行；源码里的实际配置与本清单不一致时，以源码为准。

### 3.1 Android 出包检查清单

**前置条件**

- [ ] 源码已就位（仓库已克隆到出包机，或源码包已解压），并确认分支/提交号。
- [ ] 工程形态已确认（原生 Gradle / Flutter / RN / 其他），并记录对应的构建命令。
- [ ] JDK 版本与 Gradle 版本与工程要求一致（以 `gradle/wrapper/gradle-wrapper.properties` 为准，未核实前不假设版本）。
- [ ] Android SDK 与目标 API Level 已安装；`ANDROID_HOME` / `ANDROID_SDK_ROOT` 已配置。
- [ ] 签名 keystore 已就位（文件在出包机上，不在仓库里）；keystore 密码、key 别名、key 密码已由 Noah 在出包时提供（不写入任何文件、不记入文档）。
- [ ] 包名、versionCode、versionName 已与 Noah 确认，且与 §2 第 3 项一致。
- [ ] `brand/app/android/` 的图标已并入工程 `res/` 对应目录（mipmap 各密度 + `values/ic_launcher_background.xml`），图标在工程里被正确引用。

**打包步骤（原生 Gradle 工程的通用流程；非 Gradle 工程须按实际方案替换）**

1. `cd <源码根目录>`
2. `./gradlew assembleRelease`（产 APK）或 `./gradlew bundleRelease`（产 AAB，按 §2 第 6 项决定）。
3. 检查签名：确认产物已用 release keystore 签名（不是 debug 签名）；核对签名指纹（SHA-1 / SHA-256）与 Noah 提供的证书一致。
4. 产物命名：`Marguerite_Android_<versionName>_<versionCode>.apk`（或 `.aab`），与桌面端/工作台的命名规则保持一致（`Marguerite_Workbench_1.1.0.zip` 式：产品名 + 版本号）。
5. 记录产物 SHA256，写入交付清单。

**验证项（全部通过才交付）** <!-- WALL-CLAIM-OK: 设计稿内部的范围表述，非实现覆盖率结论；实现完成度以 verify.sh 门禁实测为准 -->

- [ ] 安装包能在目标机型/模拟器上正常安装（无“解析包错误”、无签名冲突）。
- [ ] 安装后 App 能正常启动，首页正常显示。
- [ ] 设置/关于页显示的版本号、版本名与本次发版一致。
- [ ] 图标显示为 Marguerite 正式图标（非默认 Android 图标）。
- [ ] 关键链路冒烟：登录（如有）、三模式入口、与后端/工作台的连通性——按源码实际功能逐项核对，不通的诚实标注，不伪装通过。
- [ ] 交付时同时提供下载链接（Noah 的要求）。

### 3.2 iOS 出包检查清单

**前置条件**

- [ ] Xcode 工程已就位（`.xcodeproj` / `.xcworkspace`），并确认分支/提交号。
- [ ] 出包机为 macOS + 已安装对应版本 Xcode（版本号按工程要求，未核实前不假设）。
- [ ] Apple Developer 账号、Team ID、Bundle ID 已确认；分发证书（`.p12`）与描述文件（`.mobileprovision`）已安装到出包机钥匙串/ Xcode。
- [ ] `brand/app/ios/` 的 AppIcon 图标集已并入工程 `Assets.xcassets`，`Contents.json` 索引与图标文件一致。
- [ ] 最低 iOS 版本、目标设备（iPhone / iPad）已与 Noah 确认。
- [ ] 分发方式已确认（TestFlight / Ad Hoc / App Store，见 §2 第 11 项）。

**打包步骤（Xcode 通用流程）**

1. 在 Xcode 打开工程，确认 Signing & Capabilities 的 Team 与 Bundle ID 无报错。
2. 选择 `Any iOS Device (arm64)` 为目标设备，执行 Product → Archive。
3. 在 Organizer 中校验归档（Validate App），确认签名与描述文件无误。
4. 按分发方式导出：Distribute App → TestFlight / App Store Connect，或 Ad Hoc 导出 `.ipa`。
5. 产物命名：`Marguerite_iOS_<version>_<build>.ipa`（TestFlight 上传则以 App Store Connect 中的版本号/构建号为准）。
6. 记录产物 SHA256，写入交付清单。

**验证项（全部通过才交付）** <!-- WALL-CLAIM-OK: 设计稿内部的范围表述，非实现覆盖率结论；实现完成度以 verify.sh 门禁实测为准 -->

- [ ] `.ipa` / TestFlight 构建能在目标机型上正常安装（无签名/描述文件报错、无“无法验证完整性”）。
- [ ] 安装后 App 能正常启动，首页正常显示。
- [ ] 设置/关于页显示的版本号、构建号与本次发版一致。
- [ ] 图标显示为 Marguerite 正式图标（非默认占位图标）。
- [ ] 关键链路冒烟：同 §3.1 验证项，按源码实际功能逐项核对，不通的诚实标注。
- [ ] 交付时同时提供下载链接（Noah 的要求；TestFlight 则提供 TestFlight 邀请链接）。

---

## 4. 诚实边界

- **没有任何 Android / iOS 安装包已产出。** 本文档不是出包凭证；不要凭本文向任何人声称包已备好。
- **没有编造任何源码位置。** Android / iOS 源码位置、工程形态、包名、签名材料位置、商店账号状态，凡未核实的均已写明“未核实”。
- **不要把工作台 zip 冒充成 Android 安装包。** `Marguerite_Workbench_1.1.0.zip` 是 Windows 上跑的 Python 后端 + React SPA，解压后在 `http://127.0.0.1:8011` 运行，不是 APK/AAB，不能装到手机上。
- **不要把图标当成 App。** `brand/app/android/` 与 `brand/app/ios/` 只是图标资源；图标齐全不等于 App 齐全。
- **签名密钥与密码绝不写入仓库、文档或聊天记录。** 出包时由 Noah 在出包机上现场提供。

---

## 5. 关于 Noah 要求的“2 小时内 App 安装包发给他”——如实说明

**本环境（VM）无法产出安装包，2 小时期限内也无法变出 Android / iOS 安装包。原因：**

1. 桌面端出包需 Windows 本机 + Rust/MSVC 工具链（见 Windows 清单附录 A0），本环境没有。
2. Android / iOS 源码不在仓库内（见 §1），无源码就无从打包；即使源码立刻到手，Android 需 JDK + Android SDK、iOS 需 macOS + Xcode，本环境同样没有。
3. 另据 `MEMORY.md` 更新（2026-11-29 21:11）：工作台 zip 的构建已只读核实就绪（`VERSION` 1.1.0、前端 `tsc && vite build`、后端仅 fastapi/uvicorn/pydantic/pygments/httpx/pytest、打包脚本跨平台、产物 `workbench/dist/Marguerite_Workbench_1.1.0.zip`、启动 `http://127.0.0.1:8011`），但执行被系统安全提示拦下，**须 Noah 用 plain words 明示同意后才能继续**；若 Noah 不同意，App 包改由他在 Windows 本机按 Windows 清单附录 B 出包。

**Noah 本地出包的最短路径（按 Windows 清单附录与 CI 工作流）：**

- **桌面端（最快，CI 路径）**：到 GitHub 仓库 Actions 页，手动触发 `Desktop installer (manual)` 工作流（`workflow_dispatch`），等它跑完后下载 MSI/NSIS 两个 artifact；再在 Windows 本机跑 `installer\build.ps1 -Configuration Release -Channel public` 生成 Setup/Downloader。签名步骤仓库内没有脚本（见清单附录 A5），正式交付前须另行确认签名流程。
- **桌面端（本机路径）**：`D:\Downloads\Marguerite` 上切 `muse-bridge`、拉最新 → `scripts\package_full.cmd public` → `installer\build.ps1`（见清单附录 A1–A4；前置条件见 A0：Rust 1.95.0 MSVC、Node ≥ 22.12、Python、MSVC、.NET SDK、WiX、Git LFS、D 盘 ≥ 30 GB）。
- **工作台 App（本机路径）**：`python workbench/packaging/check_version_sync.py` → `cd workbench\frontend && npm run build` → `python workbench/packaging/package_workbench.py` → 产物 `workbench\dist\Marguerite_Workbench_1.1.0.zip`（见清单附录 B1）。**Android / iOS 没有最短路径**——先等 §2 清单的回复，源码到手后再按 §3 执行。
- **交付要求**：每种安装包交付时必须同时提供下载链接（Noah 的要求）；上传目标：桌面端 `KLJyouth1/Marguerite-Releases`，工作台 zip 同仓库交付渠道（按清单附录 A6/C）。

---

## 6. 决策记录

| 事项 | 决定 | 理由 |
|---|---|---|
| 能否从本仓库出 Android / iOS 包 | 不能 | §1 核查：无工程、无清单、无源码、无构建脚本 |
| 是否编造一个“能出包”的方案 | 否 | 诚实边界（§4）；编造的命令会在 Noah 本机上立刻失败，浪费 2 小时期限 |
| iOS 是否本次出包 | 待 Noah 定（§2 第 7 项） | 无源码、无工程、无证书信息，无法自行决定 |
| 图标资源如何处理 | 拿到源码后并入工程复用（§3） | 两组图标是仓库内唯一可用的移动端资产，且与品牌一致 |
| 源码位置由谁指认 | Noah（§2 清单） | 只有 Noah 知道源码在哪个仓库/本机路径；Muse 不猜 |
| 2 小时期限内的交付物 | 本决策文档 + Windows 清单已有的可出包路径（桌面 CI/工作台 zip），不含 Android/iOS 安装包 | 本环境无法产出安装包；假装包已备好是说谎 |

---

*本文档仅 staged，未推送。后续进展（Noah 回复 §2 清单、源码到手、首次出包）发生时，另起记录更新本文档，不改写已核查的事实。*
