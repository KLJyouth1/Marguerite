# Windows 桌面安装包 CI 工作流：设计文档

> 状态：**设计稿已推送（`9be086c5`）；工作流文件已由 Noah 从本机推上桥（`e6b8157d`，220 行，`workflow_dispatch`）；未在真实 runner 上跑过。**
> 纠错注（2026-11-30）：写稿时 GitHub App 403 挡住了工作流文件的推送（`9be086c5` 的提交信息亦如此写）；2026-11-29 晚 Noah 从本机把 `desktop-installer.yml` 推上桥，头变为 `e6b8157d`，403 不再挡事。
> 日期：2026-11-30；分支：`muse-bridge`（核查时头提交 `836e8f64`，即 lib.rs 第 9 批之后）。
> 文件：`.github/workflows/desktop-installer.yml`（本设计稿的配套产物，同批推送）。
> 依据：只读核查——`~/workspace/marguerite-windows-checklist.md` 附录 A（桌面出包
> 真实脚本）、`~/workspace/marguerite-sprint-7h/installers/INSTALLER-CI-REPORT.md`
> （现有 CI 不能出包的全文核查）、仓库现有工作流 `release.yml` / `ci.yml` 原文
> （2026-11-30 从 `muse-bridge` 直读）、`scripts/package_full.cmd` /
> `scripts/build-target.cmd` / `installer/build.ps1` / `rust-toolchain.toml` 原文
> （同日直读）。没有编造命令；仓库里找不到的步骤写明“待确认/未验证”。

## 1. 一句话

新增一个**只手动触发**的 Windows 出包工作流：Noah 在 GitHub Actions 页面点一下
Run workflow，runner 按 Windows 清单附录 A 的真实脚本出包（`package_full.cmd
public` → `installer\build.ps1`），产物以 Actions artifact 形式提供下载；
**不自动跑、不创建 Release、不上传到 Marguerite-Releases、不签名（除非配好
Secret）**。这是现有 CI 之外的第三条路，与 Windows 本机路线并行，不替代它。

## 2. 为什么需要新工作流（现状，全部来自核查报告）

- `release.yml`：只在打 `v*` 标签时触发，只产命令行压缩包（core + TUI），文件头
  注释明确排除 Tauri 桌面构建；打标签即自动创建**公开** GitHub Release，无
  “只构建不发布”模式。
- `ci.yml`：只在推 `master`/`main` 或开 PR 时触发，六个 job 全跑在
  `ubuntu-latest` 上，无打包步骤；`muse-bridge` 的 push 不触发 CI。
- 结论：现有 CI **不能产桌面安装包，也不能产 Android 包**。本工作流是第一个
  能产 MSI/NSIS 的 CI 路径。

## 3. 触发方式

- 唯一触发：`workflow_dispatch`（GitHub 网页：仓库 → Actions →
  “Desktop installer (manual)” → Run workflow，选择分支后点运行）。
- 可选输入两个：
  - `version_note`（字符串，可空）：只写进 run summary 的备注（如发版批次、
    工单号），不影响构建。
  - `skip_wix`（布尔，默认 false）：为 true 时跳过 WiX 安装、只出 NSIS
    （等价于本地设 `MARGUERITE_NO_MSI=1`）。
- **绝不触发的情形**：push、pull_request、tag、定时（schedule）一概没有。
  合并本文件本身也不会触发它；`muse-bridge` 的日常推送不受影响。
- 并发：`concurrency: group: desktop-installer, cancel-in-progress: false`。
  `package_full.cmd` 会清空并重建共用的 `D:\cargo-target`，两次运行重叠会
  互相毁掉构建目录，所以排队等待、不取消正在跑的那一次。

## 4. 构建步骤（与 Windows 清单附录 A 的对照）

| # | 工作流步骤 | 对应清单附录 | 来源（原文位置） |
|---|---|---|---|
| 1 | Checkout（LFS + 全历史） | A0 Git LFS；A3 门禁读 git 状态 | `actions/checkout@v4`，`lfs: true`、`fetch-depth: 0`；LFS 门禁见 `package_full.cmd` Step 5b（`scripts/package_full.cmd:341` 起）；全历史是为避免浅克隆让读 git 的门禁量错东西 |
| 2 | Preflight（版本 + 磁盘） | A0 磁盘 ≥30 GB、非 C 盘 | `build-target.cmd:11`（默认 30 GB）、`:21-24`（不足或在 C: 盘即拒绝）；`MARGUERITE_BUILD_MIN_FREE_GB` 默认 30 |
| 3 | Rust 1.95.0 + RUSTUP_TOOLCHAIN | A0 Rust 1.95.0-x86_64-pc-windows-msvc | `rust-toolchain.toml:9`（channel 锁定）；做法同 `release.yml:71-85`（`dtolnay/rust-toolchain@stable` + `rustup toolchain install` + `RUSTUP_TOOLCHAIN`） |
| 4 | Rust cache | —（与现有工作流一致） | `Swatinem/rust-cache@v2`，同 `release.yml` / `ci.yml` |
| 5 | Node 22 | A0 Node ≥22.12.0；A2 前端构建 | `webui/package.json` engines（清单 A0）；做法同 `ci.yml` webui job（`setup-node@v4`，node 22，npm 缓存） |
| 6 | Python 3.12 | A0 Python（多处调用 `python`；sidecar 需内嵌 3.12 + Cython + MSVC） | 做法同 `ci.yml` pyengine job（`setup-python@v5`，3.12） |
| 7 | .NET SDK 8 | A0 .NET SDK（`installer/build.ps1` 用 `dotnet build` 编译 net48 安装器壳） | `installer/build.ps1:193,195`（`dotnet build` 两处）；`setup-dotnet@v4` 显式钉住 SDK， 不依赖 runner 镜像自带版本 |
| 8 | MSVC 环境 | A0 MSVC BuildTools（含 `cl.exe`，供 C 依赖与 sidecar 原生编译） | `package_full.cmd` Step 5c（`:383-387`，Cython → MSVC → 内嵌 3.12 ABI）；`ilammy/msvc-dev-cmd@v1` |
| 9 | 安装 cargo-tauri CLI（Tauri v2） | A0 `cargo tauri` 须在 PATH 上；A3 Step 6 调 `cargo tauri build` | `package_full.cmd:444,446`（`cargo tauri build --verbose -- --no-default-features --features public`）；`gui/package.json` devDependencies 有 `@tauri-apps/cli ^2`（清单 A0）；`cargo install tauri-cli --version "2" --locked` |
| 10 | WiX（choco 安装，失败不中断）+ 有无检测 | A0 WiX（出 MSI 用；没有时 `MARGUERITE_NO_MSI=1` 只出 NSIS） | `package_full.cmd:488-492`（无 MSI 时 WARN，manifest 记 `installers.msi=false`）；检测不到 `candle.exe` 即写 `MARGUERITE_NO_MSI=1` 进 `GITHUB_ENV` |
| 11 | 前端构建 + 断言 `webui/dist/index.html` 存在 | A2 `cd webui → npm ci → npm run build`；产物必须在 `webui/dist`（含 `index.html`），否则第 3 步退出 | 清单 A2；`npm run build` = typecheck + `vite build` |
| 12 | `scripts\package_full.cmd public` | A3 完整出包（主路径，7 步 + 各道门禁） | `package_full.cmd` 全文 507 行；通道必须是 `public`（`:18-22` 硬性检查，`internal` 拒绝） |
| 13 | `installer\build.ps1 -Configuration Release -Channel public` | A4 安装器壳（Setup + Downloader） | `installer/build.ps1:1-22`（参数与默认输出 `deliverables`）、`:46-65`（按 `CARGO_TARGET_DIR` / `MARGUERITE_CARGO_TARGET_ROOT` 找最新 NSIS 载荷）、`:70-80`（载荷版本须与 `core/Cargo.toml` 一致）、`:193,195`（dotnet build 两处）、产物 `deliverables\Marguerite-Setup-<版本>\`（清单 A4） |
| 14 | 代码签名（占位步骤，仅 Secret 存在时跑） | A5 签名（仓库脚本里**没有**签名命令，只有 `-unsigned` 载荷） | 见 §5；无 Secret 时跳过并在 summary 注明未签名 |
| 15 | 校验产物 + 拷进工作区 + 上传 artifact | A3 产物位置 + A4 产物位置 + 清单 §4“交付时必须同时提供下载链接” | `package_full.cmd:482-506`（bundle 目录须有非空 `.msi` 与 `.exe`）；`installer/build.ps1` 产物目录 `deliverables\Marguerite-Setup-<版本>\`（清单 A4）；`actions/upload-artifact@v4`（同 `ci.yml` webui job 用法） |
| 16 | Run summary | —（可读性） | 版本取自 `core/Cargo.toml`（单一来源，清单 A 章首）；写明 MSI/NSIS、签名状态、未创建 Release |

工作流里**没有**重新实现 `package_full.cmd` 的任何一步：门禁（目标目录
安全、行尾自检、债务棘轮、LFS 指针、wallclock、MCP 诚实性、sidecar 原生
编译、暂存资源卫生、pyengine 构建版本戳、资源重扫）全部由脚本自己跑。
工作流只负责“把脚本跑起来所需的前置条件备齐”，不绕过任何一道门禁。

## 5. Secrets 清单（只写名称与用途，不索取、不记录任何凭据值）

| Secret 名 | 用途 | 缺失时的行为 | 来源 |
|---|---|---|---|
| `TAURI_SIGNING_PRIVATE_KEY` | Tauri 自动更新产物签名私钥 | 为空；构建继续，不做更新签名 | 名称来自 `gui/src-tauri/Cargo.toml` 注释（清单 A5）；工作流以 job 级 env 传入 |
| `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` | 上述私钥口令 | 为空；同上 | 同上 |
| `WINDOWS_CODESIGN_PFX_BASE64` | Windows 代码签名证书（.pfx 的 base64），对 MSI / NSIS `.exe` / Setup / Downloader 做 `signtool` 签名 | 签名步骤跳过，产物保持**未签名**，summary 注明 | **新占位名，由本工作流发明**，仓库里不存在；证书本身待 Noah 指认（清单附录 D 第 1 项） |
| `WINDOWS_CODESIGN_PFX_PASSWORD` | 上述 .pfx 的口令 | 同上 | 同上，新占位名 |

- 除上表四项外，工作流不引用任何其他 secret，不含任何硬编码密钥、口令、
  证书、token。
- `GITHUB_TOKEN`：默认提供，仅用于 checkout 与 upload-artifact；权限
  `contents: read`（不写仓库、不创建 Release）。
- 注意：仓库 Settings 里这些 secret 是否已存在，**本次未确认**（只读连接器
  不提供 secret 清单查询）。以 Noah 在 GitHub 上的核对为准。

## 6. 产物清单与下载方式

一次成功运行产出两个 Actions artifacts（保留 30 天）：

| Artifact | 内容 | 来源 |
|---|---|---|
| `marguerite-installers` | `*.msi`（有 WiX 时）+ NSIS `*.exe`（必有） | `D:\cargo-target\marguerite-full-package-public\release\bundle\`（清单 A3 产物位置），拷进工作区后上传 |
| `marguerite-setup` | `MargueriteSetup.exe`、`MargueriteDownloader.exe`、NSIS 载荷副本、`SHA256SUMS.txt` | `deliverables\Marguerite-Setup-<版本>\`（清单 A4 产物位置） |

- 下载：Actions 页面 → 对应 run → Artifacts 栏下载两个 zip。**下载链接由
  Noah 在发布时提供**（按他的要求：任何安装包交付必须同时提供下载链接）。
- **不自动发布**：产物不会自动出现在 GitHub Release，也不会自动上传到
  `KLJyouth1/Marguerite-Releases`。要发布时，由人在确认 SHA256 与安装测试
  后手动上传（清单 A6）。
- 校验步骤在上传前已做：NSIS `.exe` 必须非空；WiX 预期存在时 `.msi` 必须
  非空；`MargueriteSetup.exe` / `MargueriteDownloader.exe` /
  `SHA256SUMS.txt` 三者缺一不可，否则 job 失败。

## 7. 与现有工作流的关系（互不干扰）

| | `release.yml` | `ci.yml` | `desktop-installer.yml`（新增） |
|---|---|---|---|
| 触发 | push `v*` 标签 | push `master`/`main` + PR | **仅 `workflow_dispatch`** |
| 运行环境 | 三平台矩阵（含 windows-latest） | 全 `ubuntu-latest` | `windows-latest` |
| 产物 | 命令行压缩包（core + TUI） | 无（webui-dist 仅内部流转，保留 1 天） | MSI + NSIS + Setup/Downloader（artifacts，保留 30 天） |
| 权限 | `contents: write`（创建 Release） | `contents: read` | `contents: read` |
| 发布行为 | 自动创建公开 Release | 不发布 | **不创建 Release、不上传** |

- 合并本文件不会触发任何一次构建；`muse-bridge` 的日常推送不触发它；
  它也不触发 `release.yml` / `ci.yml`。
- 与 Windows 本机路线是并行关系：本机路线是已验证的主路径（清单附录 A/C，
  本机已有约 500 MB 签名安装包先例）；CI 路线是新增能力，首次跑通很可能
  需要多轮调试，**不是本机路线的替代品**。

## 8. 已知缺口与未验证项（必须如实写明）

1. **未在真实 runner 上跑过**。本文件只做了 YAML 语法校验与逐项对照（见
   §9），没有触发记录可查。首轮运行即调试轮。
2. **首轮最可能卡住的点**（按可能性排序）：
   - D: 盘可用空间 vs 30 GB 磁盘门禁。`build-target.cmd:11` 规定默认
     30 GB，`:21-24` 不足即拒绝。工作流设
     `MARGUERITE_CARGO_TARGET_ROOT=D:\cargo-target`（脚本默认值），preflight
     会打印 C: / D: 的可用空间；若 runner 的 D: 不足 30 GB，job 会在
     `build-target.cmd` 的磁盘门禁上 fail-closed，届时再定是换目标盘还是
     调阈值（**不要**为让 CI 变绿而悄悄调低阈值——2026-11-12 D 盘写满曾把
     源码文件截断为 0 字节，门禁存在是有原因的）。
   - 工作流债务棘轮（`package_full.cmd` Step 0d，`:75` 起）：自基线记录以来
     仓库新增了 9 批代码，若新债务超基线会 fail-closed。修法是更新基线
     （仓库改动，需另行定夺），不是在工作流里绕过。
   - `TAURI_SIGNING_PRIVATE_KEY` 未配置时，`cargo tauri build` 是否因
     `tauri.conf.json` 的 `bundle.createUpdaterArtifacts=true` 而失败，
     未验证。工作流把两个密钥以空 env 传入；若首轮在此失败，临时方案是
     在触发前配好 Secret，或另行定夺是否在 overlay 里关掉更新产物
     （不由本工作流静默改配置）。
   - `cargo install tauri-cli` 每次从源码编译，耗时数分钟；未做跨运行缓存。
   - WiX 若 choco 装不上，自动降级 NSIS-only（`MARGUERITE_NO_MSI=1`），
     这是有意设计的 fallback，不是失败。
3. **未签名**：无证书 Secret 时产物为未签名，与本地 `-unsigned` 载荷一致；
   正式交付前必须签名（清单 A5、附录 D 第 1 项）。
4. **Android / iOS**：不在本工作流范围内。仓库内无 Gradle/Xcode 工程，
   `brand/app/android|ios/` 只有图标；Android App 源码位置待 Noah 指认后
   再另起工作流（INSTALLER-CI-REPORT §5 方案 C）。不要凭空编造 Gradle 命令。
5. **工作台 App（Workbench 1.1.0）**：不在本工作流范围内，仍走清单附录 B
   的 `package_workbench.py` 本机路线。
6. **版本**：产物版本号以 `core/Cargo.toml` 为单一来源（`build.ps1` 会核对
   载荷版本与之一致，不一致即失败）；工作流不接受外部传入的版本号，
   `version_note` 输入只是备注。

## 9. 验证（本次已做）

- YAML 语法：`python yaml.safe_load` 通过；顶层 `on` 只有
  `workflow_dispatch` 一个键；全文无 `push` / `pull_request` / `tags`
  触发键；引用的 secrets 只有 §5 表中的四项；无任何硬编码密钥/口令/
  证书/token。
- 逐项对照：§4 对照表逐行核对过清单附录 A（A0 前置条件、A2 前端构建、
  A3 完整出包、A4 安装器壳、A5 签名）与四份脚本原文
  （`package_full.cmd` 507 行、`build-target.cmd` 26 行、
  `installer/build.ps1` 275 行、`rust-toolchain.toml` 9 行）。
- 未做的验证：真实 runner 触发、首轮调试、产物安装测试（见 §8；出包后
  核对按清单附录 C）。

## 10. 仍需 Noah 在 GitHub 上做的事

1. **合并本文件**：已完成——Noah 已从本机把 `.github/workflows/desktop-installer.yml` 推上桥（`e6b8157d`）；合并本身不触发任何构建。
2. **点触发**：Actions → “Desktop installer (manual)” → Run workflow，
   选 `muse-bridge` 分支运行；首轮预期需要看日志调试。
3. **补 Secrets（可选，见 §5）**：如需签名更新产物，配
   `TAURI_SIGNING_PRIVATE_KEY` / `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`；
   如需代码签名，把证书转成 base64 存为 `WINDOWS_CODESIGN_PFX_BASE64`
   及口令 `WINDOWS_CODESIGN_PFX_PASSWORD`。不配也能跑，产物未签名。
4. **指认签名证书**：仓库内没有证书与签名命令；之前本机约 500 MB 签名
   安装包的签名流程在他本机何处，需他指认后才能把“正式交付前必须签名”
   这一项闭环。
5. **首轮失败不要慌**：按 §8 第 2 条逐项排查；债务棘轮或磁盘门禁失败是
   门禁在正常工作，不是工作流写错。
