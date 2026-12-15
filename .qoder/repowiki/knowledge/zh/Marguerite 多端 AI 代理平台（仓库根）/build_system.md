## 总体架构

Marguerite 仓库是一个跨语言 Monorepo，采用「Cargo workspace 作为核心编排、各子项目自管语言级工具」的分层构建体系：

- Rust 侧：根 `Cargo.toml` 声明 `[workspace] members = ["core", "gui/src-tauri", "tui"]`，并强制 `resolver = "2"`；所有 Rust crate 的依赖在顶层 `Cargo.lock` 统一锁定。
- Node/WebUI 侧：Vue3 前端通过 npm (`webui/package-lock.json`) 独立管理依赖，构建产物输出到 `webui/dist`，被 Tauri `build.rs` 拷贝为桌面打包资源。
- Python 侧：`pyengine`（Hatch/Hatchling）、`server`（requirements.txt / pytest）、`platform` 各自持有独立 Python 构建文件，由 scripts 下的校验脚本统一拉通。
- Android / Chrome 扩展 / Blender 资产管线 各有自有构建系统 (Gradle、WXT、Blender Python API)。

## 关键构建入口

| 入口 | 职责 | 说明 |
| --- | --- | --- |
| `scripts/package_full.cmd` | 完整桌面包组装 | 唯一官方路径，强制 `MARGUERITE_CHANNEL=public`，调用 `build-target.cmd`、`build-env-guard.cmd`、Tauri build、PySide 原生编译、技能资源收集、NSIS/WiX 安装器生成、SHA256 校验 |
| `scripts/package_app.cmd` | Windows MSI+NSIS 旧路径 | 同 `package_full.cmd` 但更简化的 Windows 打包脚本 |
| `scripts/package_tauri.sh` | Linux/macOS Tauri 打包 | Linux 需 `libwebkit2gtk-4.1-dev` 等 system deps |
| `installer/build.ps1` | .NET 4.8 安装器壳 (Setup/Downloader) | 从 `core/Cargo.toml` 读取单一真源版本号，用 dotnet build 产出 net48 二进制 |
| `scripts/package_baota.py` | 宝塔部署包 | 平台 Web 运行时分发 |
| `core/Cargo.toml` | 版本与 Cargo 元数据 | `version` 是整个仓库版本**单一事实源**，`installer/build.ps1`、`github/workflows/desktop-installer.yml`、`.github/workflows/release.yml` 均按正则从此处提取 |

## CI / 持续集成（`.github/workflows/`）

### `ci.yml` — 六项独立门禁

六个 job 回答评审者关心的事：`docs`（文档与 CLI 表面漂移、README/网站断言 vs 实际产物、能力声明 vs 调用点、许可证扫描、secret 扫描、工作树债务棘轮）、`rust`（单元测试 + `cargo build --workspace` + `cargo clippy --all-targets -D warnings`）、`webui`、`gui`、`pyengine`、`workbench`。

关键点：
- `rust` job 依赖 `webui` job，通过 `actions/download-artifact@v4` 取得真实 `webui/dist`，而非伪造占位 —— 缺失目录会直接导致 `tauri::generate_context!()` 的 `bundle.resources` 校验失败。
- `RUST_VERSION: "1.95.0"` 与 `rust-toolchain.toml` 中硬锁的 `channel = "1.95.0-x86_64-pc-windows-msvc"` 形成对照：CI 显式 `export RUSTUP_TOOLCHAIN=` 覆盖该文件，避免在 Linux runner 上解析出 gnu host。
- 所有 cargo step 前都执行 `unset NO_COLOR`，因为 `NO_COLOR=1` 会让两个主题测试走单色回退路径而误报失败。
- `concurrency: cancel-in-progress: true` 保证新 push 替换旧 run。

### `release.yml` — 标签驱动的多目标制品归档

触发条件 `on.push.tags: v*`。对 ubuntu/windows/macos 三矩阵分别 `cargo build --release -p marguerite-core -p marguerite-tui`，Windows 用 `Compress-Archive` 打包 zip，Linux/macOS 用 `tar.gz`，最终通过 `softprops/action-gh-release@v2` 上传到 Release，产物名 `marguerite-core-$TAG-$TARGET.zip|tar.gz`。

明确不在此处构建 Tauri 桌面壳与 webui —— 因为 `cargo tauri build` 需要 per-OS installer toolchain（WiX/NSIS），且控制台 bundle 由 `scripts/package_app.cmd` 产出。

### `desktop-installer.yml` — 人工触发的 Windows MSI+NSIS 流水线

仅 `workflow_dispatch` 触发，支持输入 `skip_wix`（等价置 `MARGUERITE_NO_MSI=1`）。

关键设计原则（对应 `docs/design/ci-desktop-installer-2026-11-30.md`）：
- **零重新实现**：工作流不重复 `package_full.cmd` 的任何步骤，只准备前置环境（Node 22、Python 3.12、dotnet 8.0、MSVC C 编译器、cargo-tauri-cli `^2`、WiX best-effort）；磁盘门禁、行尾自检、债务棘轮、wallclock、LFS、sidecar 原生编译全部由脚本自身完成。
- fail-closed 的门禁：磁盘门禁拒绝 C: 盘且要求 ≥30 GB；`check_drive_policy` 非静默拒绝，必须用允许路径。
- WiX 缺失是有意降级：`choco install wixtoolset` 失败或找不到 `candle.exe` 时写入 `MARGUERITE_NO_MSI=1` 和 `WIX_MISSING=1`，构建继续产出 NSIS-only。
- 代码签名按需：证书通过 Secret 注入，不存在时整个 codesign step 跳过并在 summary 写明未签名。
- 产物验证：`.exe` 必须非空，预期存在 `.msi` 时必须非空；校验后按 `core/Cargo.toml` 的版本名放入 `out/installers` 与 `out/setup`。

## 版本与渠道策略

- **版本单一真源**：仅在 `core/Cargo.toml` 维护 `version`。`installer/build.ps1` 用正则 `(\d+\.\d+\.\d+)` 抽取；`.github/workflows/desktop-installer.yml` 同样从该文件读版；`package_channel.ps1` / `package_channel.cmd` 依据通道改写载荷命名。
- **通道枚举**：仅 `public` 与 `internal`；`package_full.cmd` 与 `package_app.cmd` 均以 `if /I not ...=="public" exit /b 1` 硬性拒绝其它值。
- **Target 隔离**：`build-target.cmd` 将 `CARGO_TARGET_DIR` 拼成 `marguerite-{warmup,package,internal,public}-%CHANNEL%`；`package_full.cmd` 中的 target-dir safety gate 要求 leaf 名包含这些关键字之一，否则 abort，防止并发会话互相清仓。
- **环境变量守卫**：`build-env-guard.cmd` 在运行期把可能被指向禁止盘符的路径重定向到允许的固定子目录，并以形如 `which var / original / actual / reason` 的行打印原因——从不静默地放行，也从不向用户反问确认。

## 约定与约束

1. **Rust 工具链必须匹配 `rust-toolchain.toml` 中的 `1.95.0-x86_64-pc-windows-msvc`** —— 注释明确记录原因是 yrs 0.27.3 使用直到 1.95 才稳定的 `if let` match-arm guard (RFC 2294)，且 `x86_64-pc-windows-gnu` 无 stdio.h / MSVC std。
2. **`rust-toolchain.toml` 只能写裸 msvc 三元组**：注释强调不能只写 `1.95.0`，否则会解析为 gnu host，导致 `tree-sitter` 等 C 依赖编译失败且缺少 msvc std。
3. **`NO_COLOR` 必须 unset**：`ci.yml` 与 `scripts/verify.sh` 都显式 `unset NO_COLOR`，原因是 `NO_COLOR=1` 会让两个主题测试取单色回退路径失败。
4. **`MARGUERITE_CHANNEL` 仅接受 `public`**：`package_full.cmd`、`package_app.cmd` 均在启动时检查并 exit 1。
5. **`core/Cargo.toml` 是版本单一事实源**：`installer/build.ps1` 若从中读不到符合 `^\d+\.\d+\.\d+$` 的 version 则 throw。
6. **CLI / 文档 / README / website 数字门栏不可手工对齐**：`scripts/check-doc-cli-drift.py`、`scripts/check-readme-claims.py`、`scripts/check-website-claims.py`、`scripts/check-capability-claims.py` 联合构成“文档描述必须与代码一致”的门禁。
7. **CI 只读仓库**：`ci.yml` 与 `desktop-installer.yml` 均设置 `permissions.contents: read`（仅有 `release.yml` 需要 `contents: write`）。
8. **Tauri `beforeDevCommand` 为空**：桌面开发模式使用 `devUrl: http://localhost:18790/control/`，前端在独立进程启动，Tauri 本身只做浏览器容器。
9. **GitHub PR 触发面**：`ci.yml` 的 branches 列表显式包含 `master, main, muse-bridge, 'muse-bridge-*'`；注释记录了因 `muse-bridge` 不在其中导致 push 完全无 CI 的历史问题（审计 SD-01）。
10. **Release 分支/标签**：`release.yml` 只对 `push.tags.v*` 响应；当前分支名以注释形式出现在 `ci.yml` 中（`muse-bridge`）用于解释为何要手动加入分支白名单。

## 涉及的主要脚本/文件

- `.github/workflows/ci.yml`、`.github/workflows/release.yml`、`.github/workflows/desktop-installer.yml`
- `scripts/package_full.cmd`、`scripts/package_app.cmd`、`scripts/package_tauri.sh`、`scripts/package_baota.py`、`scripts/build-target.cmd`、`scripts/build-env-guard.cmd`
- `installer/build.ps1`
- `core/Cargo.toml`、`Cargo.toml`（workspace）、`rust-toolchain.toml`
- `gui/src-tauri/tauri.conf.json`、`gui/src-tauri/build.rs`
- `webui/package.json`、`webui/package-lock.json`
- `config.yaml`、`last-bundled.txt`、`last-final.txt`、`last-latest.txt`、`last-ship.txt`、`last-ui.txt`、`last-unzip.txt`