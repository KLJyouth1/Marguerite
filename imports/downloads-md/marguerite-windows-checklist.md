# Marguerite — Windows 本地运行清单

> 2026-11-30 整理。Noah 的要求：全量门禁之类的本地验证不用在开发时纠结，
> 只管把项目做完；需要 Windows 本地跑的，写成这份清单，最后和 App、桌面端
> 安装包一起交给他。
>
> 执行环境：Noah 的 Windows 机器，项目在 `D:\Downloads\Marguerite`，
> 分支 `muse-bridge`（不要动 `master`）。

## 0. 跑之前先做（重要）

- [ ] 先处理 2026-11-29 那批本地未提交的并行工作：它不在 GitHub 上。
  跑任何验证前先备份，确认哪些要提交、哪些不要，避免验证结果
  混进未提交的改动里。
- [ ] 切到 `muse-bridge`，拉到最新提交再跑，不要在旧提交上跑。

## 1. 前端类型与单测（webui）

在仓库根目录（或按仓库约定的 webui 目录）执行：

- [ ] `npm run typecheck`
  覆盖：ModesView 接线（`/modes/:mode?` 路由 + `initialMode` prop）、
  McpCatalog 接线（完成后补进此处）。
- [ ] `npm run test:unit -- src/components/marguerite/ModesView.test.ts`
  预期：11 个测试通过（本地独立 harness 已复跑 11/11，但仓库级未跑过）。
- [ ] `npm run test:unit -- src/components/marguerite/`
  预期：娃娃、视频画布（22/22）、编程+办公（10/10）、ModesView（11）全部通过。
- [ ] `npm run test:unit -- src/components/marguerite/McpCatalog.test.ts src/views/McpView.test.ts`
  预期：13 个测试通过（目录 7 个 + McpView 6 个；本地独立 harness 已复跑 13/13，
  但仓库级未跑过）。另核对：已推送的 McpCatalog.vue 曾因 `<script setup>` 内
  `export` 与 `defineProps` 默认值引用本地变量而编译不过，本次已拆出
  `mcpCatalogData.ts` 修复，仓库级 typecheck 须确认 0 报错。
- [ ] 架构守卫（路由/导航改动触发的那一项，按仓库约定跑）
  覆盖：ModesView 路由条目（Work 组、navOrder 37.6）与 McpView 接线。

## 2. 官网验证

- [ ] `scripts/verify.sh --website`
- [ ] 官网链接检查（含新增的 `website/login.html` 是否被部署/导航收录）
- [ ] 本地静态服务器预览：开屏视频、首页三支宣传视频轮播与计数、
  页脚雏菊（含生态页）、登录提交、仪表盘 401/空态/概览计数。

## 3. 全量门禁

- [ ] `scripts/verify.sh --clean --release`（约 65 分钟）
  参考：2026-11-29 在这台机器上的 release gate run4 是 70/70 通过；
  本次改动（模式组件、官网、MCP 目录、ModesView 接线、McpCatalog 接线）
  之后需重新跑一次，不要把旧的 70/70 当作本次的结果。

## 4. 安装包（与本清单一起交付）

- [ ] 桌面端安装包：按附录 A 的步骤出包、签名。
  参考：桌面 0.2.25，之前本机已有约 500 MB 的签名安装包。
  交付时必须同时提供下载链接。
- [ ] App 安装包：按附录 B 的步骤出包。
  参考：工作台 1.1.0（`workbench/VERSION`）；Android App 1.1.0/1.2.0
  在仓库内没有找到对应的构建配置，见附录 B 的说明。
  交付时必须同时提供下载链接。
- [ ] 出包后核对：按附录 C 逐项核对。

## 5. 不在本清单里的事

- 黑色小屋：官网代码里没找到，等 Noah 找到出处后再补进官网，
  不阻塞出包。
- 模型请求转发 / 指纹混淆：2026-11-29 官网改版未实现，只记为待定，
  不阻塞出包。
- 预置 MCP 目录的 12 项待核实：已明确标为不预置，上线前逐项重核，
  不阻塞出包；沙箱实测（滴滴、麦当劳授权链路）另行安排。

---

# 附录：出包步骤（2026-11-30 补充）

> 依据：只读核查 `muse-bridge` 分支头 `b6b06c4e` 上的真实文件——
> `scripts/package_full.cmd`、`scripts/package_app.cmd`、
> `scripts/build-target.cmd`、`installer/build.ps1`、
> `gui/src-tauri/tauri.conf.json`、`gui/src-tauri/Cargo.toml`、
> `gui/package.json`、`webui/package.json`、`rust-toolchain.toml`、
> `workbench/packaging/package_workbench.py`、`workbench/README.md`、
> `workbench/VERSION`。没有编造命令；仓库里找不到的步骤写明“待确认”。
>
> 执行环境：Noah 的 Windows 机器，`D:\Downloads\Marguerite`，
> 分支 `muse-bridge`。以下命令除特别注明外均在仓库根目录执行。

## 附录 A. 桌面端出包（Tauri 2 + Vue，0.2.25）

版本单一来源：`core/Cargo.toml` 的 `version`（`installer/build.ps1`
只从这里读版本，并与安装包文件名核对）。`webui/package.json`、
`gui/src-tauri/tauri.conf.json`、`gui/src-tauri/Cargo.toml` 均为 0.2.25。

### A0. 前置条件（缺一不可，缺了出包脚本会直接拒绝）

- Rust 工具链：`rust-toolchain.toml` 锁定 `1.95.0-x86_64-pc-windows-msvc`
  （MSVC 版，不是 gnu 版；gnu 版缺 C 依赖头文件，编译会失败）。
  `cargo tauri` 须在 PATH 上（`gui/package.json` 的 devDependencies 里有
  `@tauri-apps/cli ^2`；若 `cargo tauri` 提示找不到，按 Tauri 官方方式
  安装与该版本对应的 cargo-tauri）。
- Node.js ≥ 22.12.0（`webui/package.json` 的 `engines` 要求）。
- Python（出包脚本多处调用 `python`；pyengine 原生编译需要内嵌
  Python 3.12 + Cython + MSVC）。
- MSVC BuildTools（含 `cl.exe`，供 C 依赖与 pyengine 原生编译用）。
- .NET SDK（`installer/build.ps1` 用 `dotnet build` 编译 net48 的安装器壳）。
- WiX 工具链（出 MSI 用；没有时可设 `MARGUERITE_NO_MSI=1` 只出 NSIS，
  构建清单会如实记 `installers.msi=false`）。
- Git LFS（路由模型产物用 LFS 管理；指针文件会触发 5b 门禁）。
- 磁盘：目标盘（默认 `D:\cargo-target`）至少 30 GB 空闲，且不能是 C 盘
  （`scripts/build-target.cmd` 的磁盘门禁会拒绝；2026-11-12 曾因 D 盘
  写满导致源码文件被截断为 0 字节）。
- WebView2：离线安装器已内嵌进安装包（`tauri.conf.json` 的
  `webviewInstallMode: offlineInstaller, silent: true`），出包时不需要联网下载。

### A1. 准备

```cmd
cd /d D:\Downloads\Marguerite
git checkout muse-bridge
git pull
```

先按本清单第 0 节处理本地未提交工作，再拉最新提交。

### A2. 构建前端

```cmd
cd webui
npm ci
npm run build
```

`npm run build` = `typecheck`（架构守卫 + `vue-tsc --noEmit`）+
`build:artifact`（splash i18n 检查 → `vite build` → 产物归一化与检查）。
产物必须在 `webui/dist`（含 `index.html`），否则出包脚本在第 3 步退出。

### A3. 完整出包（推荐主路径）

```cmd
cd /d D:\Downloads\Marguerite
scripts\package_full.cmd public
```

只做官方包，通道必须是 `public`（脚本内硬性检查，`internal` 会拒绝）。
该脚本 7 步依次做：目标目录安全门禁 → 批处理行尾自检 → 工作区债务
棘轮（`scripts/check-worktree-debt.py`；新债务超基线会拒绝，rc=3
表示本机不适用、记 SKIP）→ 清理构建目录 → 同步 `webui/dist`、
skills 与全部资源（config / pyengine / btpanel-mcp / mode / scripts）
→ Git LFS 指针门禁、wallclock 断言门禁、MCP 诚实性门禁 → 把 Python
sidecar 编译成原生 `.pyd`（防反编译；缺前置条件 rc=2、导入回归
rc=1，都会中止）→ 暂存资源卫生门禁 → pyengine 构建版本戳
（`public`）→ `cargo tauri build --verbose -- --no-default-features
--features public` → 重新扫描实际装进安装包的资源树并回读版本戳。

产物位置（默认）：`D:\cargo-target\marguerite-full-package-public\release\bundle\`
下应同时有非空的 `.msi` 与 `.exe`（NSIS）。脚本最后会打印产物清单并
逐个核对文件个数（`webui/dist` 源文件数与包内文件数必须一致）。

> 轻量替代路径：`scripts\package_app.cmd public` 也能打出 MSI + NSIS，
> 门禁较少（债务棘轮、第三方声明暂存、wallclock、MCP 诚实性、
> pyengine 新鲜度、路由产物门禁仍在，但没有 sidecar 原生编译、
> 资源卫生复扫等步骤）。正式发版用 `package_full.cmd`，不要用轻量
> 路径代替。

### A4. 安装器壳（Setup + Downloader）

```powershell
powershell -ExecutionPolicy Bypass -File installer\build.ps1 -Configuration Release -Channel public
```

该脚本自动从 `D:\cargo-target\marguerite-full-package-public\release\bundle\nsis`
找最新的 `Marguerite_<版本>_x64-setup(-unsigned).exe`（也可用 `-Payload <路径>`
显式指定）；核对载荷版本与 `core/Cargo.toml` 一致后，生成
`installer/generated` 下的 `ChannelInfo.g.cs`（含载荷 SHA256），再用
`dotnet build` 编译 `installer/Marguerite.Setup` 与
`installer/Marguerite.Downloader`（.NET Framework 4.8）。

产物位置（默认）：`deliverables\Marguerite-Setup-<版本>\`，内含
`MargueriteSetup.exe`、`MargueriteDownloader.exe`、NSIS 载荷、
`SHA256SUMS.txt`（三者哈希逐个核对过）。

### A5. 签名（所需材料由 Noah 提供）

仓库脚本里**没有**签名命令：`package_full.cmd`、`package_app.cmd`、
`installer/build.ps1` 均不调用 signtool，载荷文件名本身允许
`-unsigned` 后缀。签名分两件，均为待确认：

- **安装包代码签名**：MSI、NSIS `.exe`、`MargueriteSetup.exe`、
  `MargueriteDownloader.exe` 的签名命令与证书（.pfx 或硬件密钥）
  在仓库内没有脚本——**待在完整检出中确认**（Noah 本机之前已有
  约 500 MB 的签名安装包，签名流程可能在他本机的其他位置）。
  未签名也可以先出包验证，但正式交付前必须签名。
- **自动更新签名**：`tauri.conf.json` 的 `bundle.createUpdaterArtifacts`
  为 `true`，更新端点为 `https://github.com/KLJyouth1/Marguerite-Releases/releases/latest/download/latest.json`；
  更新产物签名密钥从环境变量读取（`gui/src-tauri/Cargo.toml` 注释）：
  `TAURI_SIGNING_PRIVATE_KEY` 与 `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`。
  密钥本身不写入任何文件、不记录在本清单里，由 Noah 在出包环境变量中提供。

### A6. 发布

- 把 `deliverables\Marguerite-Setup-<版本>\` 下的三个文件上传到
  `KLJyouth1/Marguerite-Releases`（公开渠道；内测渠道对应
  `KLJyouth1/Marguerite-Insider`，本次只做公开渠道）。
- 交付时必须同时提供下载链接（Noah 的要求）。

## 附录 B. App 出包

### B1. 仓库内的 App：工作台（Workbench）1.1.0

仓库里能出包的 App 是工作台：Python 后端 + React SPA，
`workbench/VERSION` 为 `1.1.0`（版本单一来源，与
`backend/marguerite_workbench/api.py` 与前端 `package.json`
三处同步，由 `workbench/packaging/check_version_sync.py` 强制检查）。

```cmd
cd /d D:\Downloads\Marguerite
python workbench/packaging/check_version_sync.py
cd workbench\frontend
npm run build
cd /d D:\Downloads\Marguerite
python workbench/packaging/package_workbench.py
```

该脚本 5 步：构建前端 SPA → 暂存后端源码与前端产物 →
用 uvicorn 在回环地址上真实启动暂存产物并探测 `/api/health`、
SPA 首页与静态资源 → 打包。产物：`workbench\dist\Marguerite_Workbench_<版本>.zip`。
解压后运行 `start.bat`（或 `start.ps1` / `start.sh`）即在
`http://127.0.0.1:8011` 获得完整工作台。

补充验证（可选但建议）：`bash scripts/verify.sh --workbench`
（71 个离线后端用例 + 版本同步检查）。

### B2. Android / iOS：仓库内无出包配置

- Android：仓库内**没有** Gradle 工程、`build.gradle`、`gradlew`、
  APK/AAB 构建脚本。`brand/app/android/` 只有启动图标与资源
  （mipmap、values），没有应用源码与构建配置。
- iOS：仓库内**没有** Xcode 工程与出包配置。`brand/app/ios/`
  只有 AppIcon 图标与 `Contents.json`，没有应用源码与构建配置。
- 结论：Noah 提到的 Android App 1.1.0/1.2.0 的构建配置不在
  `muse-bridge` 这个仓库里——可能在另一个仓库，或在 Noah 本机。
  **待确认**：Android App 的源码位置与构建命令由 Noah 指认后，
  再补进本附录；不要凭空编造 Gradle 命令。

## 附录 C. 出包后核对清单

在干净环境（或另一台机器）上逐项核对，全部通过才交付：

- [ ] MSI 与 NSIS 安装包均能正常安装；安装后桌面端能正常启动，
  主窗口 1280×820 正常显示（`tauri.conf.json` 主窗口尺寸）。
- [ ] `MargueriteSetup.exe` / `MargueriteDownloader.exe` 能正常运行，
  安装器显示的版本号与 `core/Cargo.toml` 一致，SHA256 与
  `SHA256SUMS.txt` 一致。
- [ ] ModesView 路由在成品里可达：`/modes`（视频）、
  `/modes/coding`（编程）、`/modes/office`（办公），三种模式的
  布局、配色、娃娃状态切换正常。
- [ ] McpView 第 ⑤ 分区“预置服务目录”在成品里可见；待核实项为
  禁用态；点“请求授权”只显示提示，不发起任何真实请求。
- [ ] 官网链接可达：首页三支宣传视频、开屏视频、登录页
  `website/login.html`、仪表盘。
- [ ] 自动更新端点可达（`Marguerite-Releases` 的 `latest.json`），
  更新产物签名校验通过（若本次带更新产物）。
- [ ] 工作台 zip：解压后 `start.bat` 启动，`http://127.0.0.1:8011`
  首页与 `/api/health` 正常。
- [ ] 交付物：桌面端安装包 + App + 本清单 + 各自的下载链接。

## 附录 D. 待确认事项（出包前需 Noah 或完整检出确认）

1. 安装包代码签名的命令与证书位置（见 A5）。
2. Android App 的源码位置与构建命令（见 B2）。
3. iOS 是否需要出包；如需，源码位置与构建方式同样待确认。
4. `TAURI_SIGNING_PRIVATE_KEY` / `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`
   是否已在出包机器的环境变量中配好（见 A5）。
5. `MARGUERITE_NO_MSI`：本机是否有 WiX 工具链；没有则只出 NSIS，
   构建清单会如实记录。
