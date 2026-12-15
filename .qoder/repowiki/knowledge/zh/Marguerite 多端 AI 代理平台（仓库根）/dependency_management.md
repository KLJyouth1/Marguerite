## 概述

Marguerite 是 Rust + Python + TypeScript/JavaScript 的跨语言 Monorepo，依赖管理按语言各自使用其生态标准工具，并通过 `Cargo.lock`、`requirements.txt` 精确钉版、`package-lock.json` 三种机制实现可重复构建。

## 一、Rust / Cargo workspace

- **workspace 根**：`Cargo.toml` 以 `[workspace]` 聚合 `core`、`gui/src-tauri`、`tui` 三个 crate，并显式指定 `resolver = "2"`。
- **版本约束风格**：`core/Cargo.toml` 中的依赖普遍使用宽松的上界（如 `tracing = "0.1"`、`serde = { version = "1", ... }`），由顶层 `Cargo.lock` 固化到具体小版本。部分关键依赖会显式写出带点号的精确范围（如 `tokio = { version = "1.44.2" }`、`reqwest = { version = "0.12" }`）。
- **平台目标隔离**：通过 `[target.'cfg(target_os = "linux")'.dependencies]`、`[target.'cfg(windows)'.dependencies]`、`[target.'cfg(unix)'.dependencies]` 把 Linux Landlock、Win32 COM/OLE/UIA、libc 等 native 依赖按 target 切分，非目标平台不参与编译，避免引入无关 C toolchain 或 DLL。
- **特性开关**：`features = ["fastembed"]` 下的可选依赖默认不启用；`real-embed = ["dep:fastembed"]` 在激活时才连带编译 `ort`（需要 TLS provider），并在注释中写明 `ort = { version = "=2.0.0-rc.13" }` 需手动补全这一硬性要求。
- **第三方库选择动机**：大量注释记录「为什么选这个 crate」——例如 `rusqlite` 开 `bundled` 特征以避免分发 sqlite3.dll；`sqlite-vec` 内嵌 C 源经 cc 静态链接以达成零 DLL 分发；`tree-sitter-*` 系列直接锁点号版本以对齐 lockfile。

## 二、Python：双轨策略

### 服务端（server/requirements.txt）

- **唯一真源**：文件头部明确标注「本目录唯一真源」，安装方式固定为 `py -3.12 -m venv .venv && ... python -m pip install -r server/requirements.txt`。
- **精确钉版**：全部使用 `==X.Y.Z`（`fastapi==0.159.1`、`starlette==1.9.0`、`httpx==0.28.1`、`cryptography==50.0.2` 等），禁止 `>=`。文件中详细记录了 2026-11-09 那次「松绑定导致测试全红」的历史教训，并规定 fastapi 与 starlette 必须成对升级。
- **强制配对契约**：FastAPI 会把 `on_startup` / `on_shutdown` 透传给 starlette 的 `Router.__init__`，两者版本组合不兼容会在导入期抛 `TypeError`。该契约被注释写成规则：两条同时改、改后跑 `pytest tests -q` 必须全绿。
- **缺失即报错的定位模式**：PyMySQL、paramiko 等按需懒加载，缺少时进程仍能启动但调用点报 `ImportError`；sqlglot、tzdata 这类遗漏则在收集期导致 20+ 用例直接失败，因此被补回清单并钉死。

### pyengine（pyproject.toml + requirements.lock）

- **区间约束**：主依赖统一采用 `>=最小版本,<下一大版本` 的形式（如 `pydantic>=2.14,<3`、`anyio>=4.15,<5`、`lark-oapi>=1.5.3,<2`、`dingtalk-stream>=0.24.3,<0.25`），上限取下一个大版本以防止跨大版本破坏 API。
- **Lock 为准**：`pyproject.toml` 注释明确规定「下界来自 `pyengine/requirements.lock` 里实测通过的版本」，两端不一致时以 lock 为准，升级必须同时修改 pyproject 与 lock 后再复跑 `tests/unit` + `tests/test_gateway`。
- **可选 extra**：dev、mcp、msg、memory、recommended、matrix、matrix-e2e、document-extras、swebench 等 `optional-dependencies` 用 `pip install "opensquilla[memory,recommended]"` 形式按需装配重型传递依赖（如 onnxruntime、scikit-learn）。
- **构建钩子**：`build-system.requires = ["hatchling>=1.31,<2"]`，`[tool.hatch.build.hooks.custom]` 强制 wheel 中的 WebUI dist 与实际源码匹配。

## 三、Node / npm

- **workspace 根**：`package.json` 仅声明 `playwright-core`，`engines.node >=22.12.0`；`package-lock.json` 存在于仓库根、`gui/`、`extension/`、`webui/` 等多处。
- **业务包**：`webui/package.json` 以 Vue 3 + Pinia + Codemirror + Three.js 为主，`scripts.dry-run` 类型校验走 `npm run typecheck`；`gui/package.json` 的 Tauri shell 只声明 React 运行时与 `@tauri-apps/api`，并提供 `deps:lockfile-sync = "npm ci --dry-run"` 脚本。
- **校验闭环**：CI 中通过 `npm ci`（基于 lockfile 严格解析）而非 `npm install` 拉取依赖，保证构建产物确定性。

## 四、构建与 CI 层面的依赖门禁

- `.github/workflows/ci.yml`：所有 job 均通过 `actions/checkout@v4` + 对应工具链拉起，Rust 通过 `RUST_VERSION="1.95.0"` 变量集中声明版本；工作流明确要求 rust 任务消费 webui 的真实产物而非占位文件，使前端打包失败直接阻断 CI。
- `rust-toolchain.toml` 锁定 Windows 开发机的 `channel = "1.95.0-x86_64-pc-windows-msvc"`，CI 则用 host-native 等价工具链绕过该限制。
- 脚本层存在大量「验证型」脚本（`check-build-edition.py`、`compile_pyengine_native.py`、`stamp-build-edition.py`），用于确保构建产物与源码/依赖版本对齐。

## 五、私有源与第三方公告

- 未发现全局 `pip.conf`、`.netrc`、`pip.conf`、`PIP_INDEX_URL`、`registry.npmjs.org` 私仓重定向、`GOPRIVATE` 等专用 private registry 配置。
- 依赖许可合规通过 `licenses/pyengine.json`、`licenses/rust.json`、`licenses/webui.json` 及 `THIRD_PARTY_NOTICES.md`、`pyengine/THIRD_PARTY_NOTICES.md` 归档，由 `scripts/stage-third-party-notices.py` 生成。
- `patches/disable-duplicate-better-sidebar.yaml` 等 patch 文件提示可能使用 patch 类机制覆盖个别第三方行为（数量极少，且非系统级私源）。

## 六、约定与约束（总结）

| 层次 | 工具 | 版本控制策略 | 约束来源 |
| --- | --- | --- | --- |
| Rust | cargo / Cargo.lock | 宽松上界 + 顶层 lock 固化，关键 crate 写点号范围 | `Cargo.toml` + `Cargo.lock` |
| Python (server) | pip `requirements.txt` | 全部 `==` 精确钉版，fastapi↔starlette 成对升级 | `server/requirements.txt` 注释契约 |
| Python (pyengine) | hatch + `pyproject.toml` | `>=min,<nextMajor`，并以 `requirements.lock` 为准 | `pyengine/pyproject.toml` 注释 |
| Node | npm + `package-lock.json` | `npm ci` 严格解析 | `*.lock` + CI workflow |
| Rust toolchain | rustup `rust-toolchain.toml` | 固定 channel/MSVC 目标 | `rust-toolchain.toml` |