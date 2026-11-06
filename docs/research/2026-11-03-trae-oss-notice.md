# Trae IDE 开源软件声明对 Marguerite 的可用清单

## 结论

这页声明对 Marguerite 的最大价值不是“照着装依赖”，而是两件更具体的事：**只把 `ignore` 列为直接引入候选；立即补齐第三方许可证的生成、门禁与安装包交付链路。** 50 个唯一组件中，只有 `ignore` 同时满足许可证宽松、现有能力确有缺口、接入点明确；`jschardet` 与 `FFmpeg 6.1.1` 只借设计，不复制代码；其余 47 个不应引入。

需要先处理的合规事实：

- 仓库已有根 `THIRD_PARTY_NOTICES.md` 与 `pyengine/THIRD_PARTY_NOTICES.md`，不是“没有清单”。但 `scripts/check-license-headers.py:144-166` 只认根 `NOTICE.md`，而该文件不存在，门禁口径与实际清单不一致。
- 根清单明确承认“Rust consolidated notice 尚未生成”（`THIRD_PARTY_NOTICES.md:87-89`）；WebUI 清单只覆盖直接依赖，Python 清单也没有可机械对账的完整解析依赖清单。
- `gui/src-tauri/tauri.conf.json:38-47`、`scripts/package_app.cmd` 与 `scripts/package_full.cmd` 未显示根清单进入安装包的复制路径；当前暂存树也没有 `gui/src-tauri/resources/pyengine/THIRD_PARTY_NOTICES.md`。因此不能把“仓库里有声明”当成“用户收到的安装包里有声明”。
- 强 copyleft 条目不可漏：`FFmpeg 6.1.1` 为 GPL-2.0-or-later，`jschardet` 为 LGPL-2.1-or-later；另有 10 个 MPL-2.0 组件。MPL 是文件级 copyleft，不等于 GPL，但也不能按 MIT 处理。

## 抓取范围与证据边界

- 来源：Trae 官方《开源软件声明》[cite:1]。
- 抓取与复核窗口：**2026-11-03 14:20–14:40，Asia/Shanghai（UTC+8）**。
- 抓取方式：浏览器打开页面并读取渲染后的 DOM。正文不是表格，而是 **1 个 `<pre>`、324,839 个字符、6,518 行**。
- 完整性：解析完全部 **28 个许可证分节**，得到 **57 次组件声明、50 个唯一组件**。7 个组件各出现两次，所以下表合并为 50 行，但保留全部声明行号；**没有正文抓取缺口**。
- 版本边界：源页面只有 `FFmpeg 6.1.1` 明确带版本，其余 49 个组件均未标注版本。下表的“未标注”是源页面没有提供，不是抓取遗漏，不能自行补版本。
- 上游边界：组件名、许可证、声明行号来自声明页；用途与上游链接另按官方仓库或包元数据核对。`ada-url`、`go-sqlcipher` 在不同许可证分节重复出现，**不能据此断言它们是双许可证**。
- 本地合规边界：Marguerite 应以自身锁文件和实际包元数据为准，不能拿 Trae 的许可证分节覆盖本地事实。例如 Trae 页只把 DOMPurify 放在 MPL-2.0 下，而 Marguerite 根清单记录的是 `MPL-2.0 OR Apache-2.0` 并选择 Apache-2.0 分支。

## 全量组件表

“声明行”指 `<pre>` 正文从 1 开始的行号。除 FFmpeg 外，版本全部为“未标注”。

| 组件（声明行） | 版本 | 许可证（页面原文） | 解决的问题 | 上游仓库 |
|---|---|---|---|---|
| azuredatastudio（6） | 未标注 | MS-PL | 数据库管理与开发 | [microsoft/azuredatastudio](https://github.com/microsoft/azuredatastudio) |
| const_format（61） | 未标注 | Zlib | Rust 编译期字符串格式化 | [rodrimati1992/const_format_crates](https://github.com/rodrimati1992/const_format_crates) |
| miniz_oxide（62） | 未标注 | Zlib | DEFLATE 压缩与解压 | [Frommi/miniz_oxide](https://github.com/Frommi/miniz_oxide/tree/master/miniz_oxide) |
| const_format_proc_macros（63） | 未标注 | Zlib | const_format 过程宏 | [rodrimati1992/const_format_crates](https://github.com/rodrimati1992/const_format_crates) |
| link_args（64） | 未标注 | Zlib | 编译期传递链接参数 | [ChrisDenton/link_args](https://github.com/ChrisDenton/link_args) |
| globset（83） | 未标注 | Unlicense | 跨平台 glob 匹配 | [BurntSushi/ripgrep · globset](https://github.com/BurntSushi/ripgrep/tree/master/crates/globset) |
| termcolor（84） | 未标注 | Unlicense | 跨平台终端着色 | [BurntSushi/termcolor](https://github.com/BurntSushi/termcolor) |
| byteorder（85） | 未标注 | Unlicense | 大小端数值读写 | [BurntSushi/byteorder](https://github.com/BurntSushi/byteorder) |
| walkdir（86） | 未标注 | Unlicense | 递归目录遍历 | [BurntSushi/walkdir](https://github.com/BurntSushi/walkdir) |
| ignore（87） | 未标注 | Unlicense | gitignore 规则与目录遍历 | [BurntSushi/ripgrep · ignore](https://github.com/BurntSushi/ripgrep/tree/master/crates/ignore) |
| zentaopms（106） | 未标注 | ZPL-1.1 | 敏捷项目管理系统 | [easysoft/zentaopms](https://github.com/easysoft/zentaopms) |
| vscode-codicons（159） | 未标注 | CC-BY-4.0 | VS Code 图标字体 | [microsoft/vscode-codicons](https://github.com/microsoft/vscode-codicons) |
| @vscode/sqlite3（325） | 未标注 | BSD-3-Clause | Node 异步 SQLite3 绑定 | [microsoft/vscode-node-sqlite3](https://github.com/microsoft/vscode-node-sqlite3) |
| golang.org/x/net（326、4716） | 未标注 | BSD-3-Clause | Go 扩展网络库 | [go.googlesource.com/net](https://go.googlesource.com/net) |
| matchit（327） | 未标注 | BSD-3-Clause | 高性能 URL 路由 | [ibraheemdev/matchit](https://github.com/ibraheemdev/matchit) |
| github.com/google/uuid（328、4718） | 未标注 | BSD-3-Clause | Go UUID 生成解析 | [google/uuid](https://github.com/google/uuid) |
| react-transition-group（329） | 未标注 | BSD-3-Clause | React 过渡动画 | [reactjs/react-transition-group](https://github.com/reactjs/react-transition-group) |
| esutils（402、5222） | 未标注 | BSD-2-Clause | ECMAScript 工具函数 | [estools/esutils](https://github.com/estools/esutils) |
| argparse（454） | 未标注 | Python-2.0 | Node.js 命令行解析 | [nodeca/argparse](https://github.com/nodeca/argparse) |
| isexe（539） | 未标注 | BlueOak-1.0.0 | 检测文件是否可执行 | [isaacs/isexe](https://github.com/isaacs/isexe) |
| path-scurry（540） | 未标注 | BlueOak-1.0.0 | Node 路径遍历与缓存 | [isaacs/path-scurry](https://github.com/isaacs/path-scurry) |
| tslib（593、4701） | 未标注 | 0BSD | TypeScript 运行时辅助 | [microsoft/tslib](https://github.com/microsoft/tslib) |
| jschardet（608） | 未标注 | **LGPL-2.1-or-later** | JS 字符编码检测 | [aadsm/jschardet](https://github.com/aadsm/jschardet) |
| slog-async（792） | 未标注 | **MPL-2.0** | slog 异步日志后端 | [slog-rs/async](https://github.com/slog-rs/async) |
| colored（793） | 未标注 | **MPL-2.0** | Rust 终端文本着色 | [mackwic/colored](https://github.com/mackwic/colored) |
| slog（794） | 未标注 | **MPL-2.0** | Rust 结构化日志 | [slog-rs/slog](https://github.com/slog-rs/slog) |
| paris（795） | 未标注 | **MPL-2.0** | CLI 日志与着色 | [0x20F/paris](https://github.com/0x20F/paris) |
| slog-term（796） | 未标注 | **MPL-2.0** | slog 终端格式输出 | [slog-rs/term](https://github.com/slog-rs/term) |
| DOMPurify（797） | 未标注 | **MPL-2.0** | HTML 消毒与 XSS 防护 | [cure53/DOMPurify](https://github.com/cure53/DOMPurify) |
| ada-url（1181、1727） | 未标注 | Apache-2.0；MIT（分节各一次） | WHATWG URL 解析 | [ada-url/rust](https://github.com/ada-url/rust) |
| nightlies（1182） | 未标注 | Apache-2.0 | Electron 夜间构建存储 | [electron/nightlies](https://github.com/electron/nightlies) |
| glob（1608） | 未标注 | ISC | Node 文件通配匹配 | [isaacs/node-glob](https://github.com/isaacs/node-glob) |
| vscode（1728） | 未标注 | MIT | 可扩展代码编辑器 | [microsoft/vscode](https://github.com/microsoft/vscode) |
| type-fest（4494、6000） | 未标注 | CC0-1.0 | TypeScript 实用类型 | [sindresorhus/type-fest](https://github.com/sindresorhus/type-fest) |
| tar（4626） | 未标注 | BlueOak-1.0.0 | Node tar 归档处理 | [isaacs/node-tar](https://github.com/isaacs/node-tar) |
| lru-cache（4627） | 未标注 | BlueOak-1.0.0 | 最近最少使用缓存 | [isaacs/node-lru-cache](https://github.com/isaacs/node-lru-cache) |
| minimatch（4628） | 未标注 | BlueOak-1.0.0 | JS 通配符匹配 | [isaacs/minimatch](https://github.com/isaacs/minimatch) |
| go-sqlcipher（4676、6130） | 未标注 | Unlicense；blessing（分节各一次） | Go SQLCipher 驱动 | [gjrtimmer/go-sqlcipher](https://github.com/gjrtimmer/go-sqlcipher) |
| golang.org/x/telemetry（4717） | 未标注 | BSD-3-Clause | Go 遥测服务与库 | [go.googlesource.com/telemetry](https://go.googlesource.com/telemetry) |
| google-protobuf（4719） | 未标注 | BSD-3-Clause | JS Protocol Buffers | [protocolbuffers/protobuf-javascript](https://github.com/protocolbuffers/protobuf-javascript) |
| github.com/hashicorp/golang-lru/v2（4837） | 未标注 | **MPL-2.0** | Go LRU 缓存 | [hashicorp/golang-lru](https://github.com/hashicorp/golang-lru) |
| github.com/hashicorp/go-multierror（4838） | 未标注 | **MPL-2.0** | Go 多错误聚合 | [hashicorp/go-multierror](https://github.com/hashicorp/go-multierror) |
| github.com/hashicorp/go-version（4839） | 未标注 | **MPL-2.0** | Go 版本约束解析 | [hashicorp/go-version](https://github.com/hashicorp/go-version) |
| github.com/hashicorp/errwrap（4840） | 未标注 | **MPL-2.0** | Go 错误包装查询 | [hashicorp/errwrap](https://github.com/hashicorp/errwrap) |
| github.com/rcrowley/go-metrics（5221） | 未标注 | BSD-2-Clause | Go 应用指标采集 | [rcrowley/go-metrics](https://github.com/rcrowley/go-metrics) |
| marimo（5272） | 未标注 | Apache-2.0 | Python 响应式笔记本 | [marimo-team/marimo](https://github.com/marimo-team/marimo) |
| cloud.google.com/go（5273） | 未标注 | Apache-2.0 | Google Cloud Go 客户端 | [googleapis/google-cloud-go](https://github.com/googleapis/google-cloud-go) |
| eslint-import-resolver-typescript（5421） | 未标注 | ISC | ESLint 解析 TS 导入 | [import-js/eslint-import-resolver-typescript](https://github.com/import-js/eslint-import-resolver-typescript) |
| brace-expansion（5460） | 未标注 | MIT | Shell 风格花括号展开 | [juliangruber/brace-expansion](https://github.com/juliangruber/brace-expansion) |
| FFmpeg（6152） | **6.1.1** | **GPL-2.0-or-later** | 音视频编解码与转码 | [FFmpeg 官方 Git](https://git.ffmpeg.org/ffmpeg.git) |

## 1. 可直接引入

| 组件 | 结论 | 具体接入点与替代代码 | 形态、体积与依赖成本 | 风险与验收 |
|---|---|---|---|---|
| `ignore`（Unlicense） | **引入，但第一批只用于代码索引** | 在 `core/Cargo.toml` 增加直接依赖；用 `ignore::WalkBuilder` 替换 `core/src/codeintel/index.rs:159-207` 的固定目录名列表与 `walk_workspace`，以及 `core/src/codeintel/reuse.rs:221-259` 的 `is_skipped_dir`/`walk_sources`。补上当前缺失的 `.gitignore`/嵌套 ignore 语义，并默认不跟随目录符号链接。暂不改 `core/src/tools/builtin/helpers.rs:132-151`，避免 `find_files` 未经评估就隐藏用户明确要查的 ignored 文件。 | Rust；纯 Rust、无 C 工具链。当前 `Cargo.lock` 没有 `ignore`/`globset`，已有 `walkdir`；至少新增前两个锁文件条目，其余以 `cargo metadata` 为准。**未实装，二进制增量未测量**，实施时须记录 release 构建前后差值，不能编数字。 | `.gitignore` 会改变索引覆盖范围；须补嵌套规则、negation、多根工作区、符号链接逃逸回归测试。若索引召回下降，应调规则而不是绕过安全边界。 |

没有第二个组件进入此类。`miniz_oxide`、`walkdir` 等虽然许可证宽松，但当前没有足够明确的独立引入收益，不能为了凑清单而引入。

## 2. 只能借思路

| 组件 | 结论 | 学哪一点、如何自行实现 | 成本 | 风险 |
|---|---|---|---|---|
| `jschardet`（LGPL-2.1-or-later） | 不复制、不链接；只学“解码策略独立于业务解析” | 在 `core/src/security/exec.rs:447-498` 已有“严格 UTF-8 → Windows OEM 代码页 → lossy 兜底”的正确实现。把它抽成共享解码层，用于仍在 `core/src/doctor/disk.rs:78-98` 直接 `from_utf8_lossy` 的 Windows 命令输出；按已知代码页解码，不移植 jschardet 的猜测算法。 | 无新依赖；一次 Rust 重构与回归测试。 | 通用编码猜测会把 GBK 误判成其他编码；这里优先使用 OS 明确给出的 OEM CP，而不是追求“自动识别所有编码”。 |
| `FFmpeg 6.1.1`（GPL-2.0-or-later） | 不把源码编进 core；只学探测、处理、交付分层 | 保持 `core/src/tools/media.rs:74-82` 的外部进程桥、`media_edit.rs` 的剪辑计划与纯参数构造；不复制编解码实现。补上发布证据：在 `core/src/tools/ffmpeg_bin.rs` 的解析链路记录实际二进制的 `-version`/`-buildconf`，并把对应许可证与源码获取说明随 `resources/bin` 交付。 | 无新库；增加发布元数据与打包校验。 | “外部进程调用”不自动免除分发 GPL 二进制时的义务；若安装包内置 FFmpeg，必须审核对应源码提供方式、构建配置与许可证文本，不能只放一个 exe。 |

### MPL-2.0 的处理口径

MPL-2.0 是文件级 copyleft，并非“法律上绝对不能引入”。本页中的 `slog*`、`colored`、`paris`、DOMPurify 与 4 个 Hashicorp Go 库最终不引入，原因是已有实现或技术栈不合，而不是把 MPL 错当 GPL。未来若确有 MPL 依赖，须保留被覆盖文件的 MPL 条款、源码可得性与 notice；不得仅靠一个包名清单宣称完成合规。

## 3. 不该碰

下表的“接入点”同时给出不接入的原因与当前替代证据；没有真实需求的一律不制造接入点。

| 组件 | 结论 | 接入点 / 当前替代 | 成本 | 风险或理由 |
|---|---|---|---|---|
| azuredatastudio | 不引入 | 无；数据库层是 `core/Cargo.toml:26-28` 的 rusqlite | 整套数据库 IDE | 功能远超需求，MS-PL 义务也不能换成收益 |
| const_format | 不引入 | 无编译期格式化瓶颈证据 | 新直接 crate | 增加 API 面但没有用户价值 |
| const_format_proc_macros | 不引入 | 随 const_format 才有意义 | 过程宏编译成本 | 不应独立引入 |
| miniz_oxide | 不引入 | `core/src/tools/ooxml.rs:6-8` 只解析 ZIP 中央目录；`session/rollback.rs:448-515` 是原始 tar | 底层 DEFLATE API + 格式迁移 | 不能替代 ZIP 解析；若做压缩应先评估锁文件已有 flate2，而非直接用底层库 |
| link_args | 不引入 | Windows 构建链当前无缺失链接参数证据 | 构建期 crate | 修改链接 flags 的风险大于收益 |
| globset | 不单独引入 | 作为 `ignore` 的传递依赖即可 | 额外直接 API | 独立使用会重复造 ignore 规则层 |
| termcolor | 不引入 | `core/Cargo.toml:33-34` 已有 ratatui/crossterm | 第二套终端颜色栈 | 跨终端行为重复 |
| byteorder | 不引入 | `core/src/tools/ooxml.rs:26-35` 仅两个小端读取函数 | 为约 12 行代码加依赖 | 维护成本高于收益 |
| walkdir | 不单独引入 | 由 `ignore` 间接提供；锁文件已有 | 无必要直接依赖 | 单独替换递归不改变 ignore 能力 |
| zentaopms | 不引入 | 不新增项目管理系统或页面 | 整套 PHP 产品 | 与工作台边界不符，ZPL-1.1 还有署名/修改分发条款 |
| vscode-codicons | 不引入 | `webui/package.json` 无图标字体缺口证据 | 字体资产 + CC-BY 署名 | 容易破坏现有图标视觉一致性 |
| @vscode/sqlite3 | 不引入 | Rust 侧已有 rusqlite bundled | Node 原生模块与 ABI 维护 | 技术栈不符 |
| golang.org/x/net | 不引入 | Rust 网关用 axum/reqwest | 新增 Go 工具链 | 无 Go 模块可接 |
| matchit | 不引入 | `core/src/gateway` 已由 axum 路由承载 | 单独路由层 | 不绕过 axum 再建一套路由 |
| github.com/google/uuid | 不引入 | `core/Cargo.toml:25` 已有 Rust uuid | Go 工具链 | 同能力且技术栈不符 |
| react-transition-group | 不引入 | 主前端是 Vue3；React GUI 已归档 | React 运行时与迁移 | 框架不符 |
| esutils | 不引入 | 无 JS 编译器/AST 工具开发需求 | 构建工具依赖 | 对产品能力无增量 |
| argparse | 不引入 | `pyengine/pyproject.toml:30` 已有 Typer；此包是 Node 实现 | 第二套 CLI 栈 | 名称相似不等于可替换 |
| isexe | 不引入 | 无 Node CLI 可执行文件检测缺口 | Node 依赖 | 浏览器 WebUI 无 fs 场景 |
| path-scurry | 不引入 | Rust 代码索引走 `ignore` 方案 | Node 依赖 | 技术栈不符 |
| tslib | 不直接引入 | TypeScript 构建可按需传递使用 | 通常无运行时独立价值 | 不能把它当产品功能 |
| slog-async | 不引入 | `core/Cargo.toml:11-16` 已有 tracing 栈 | 第二套异步日志后端 | 重复且有 MPL 文件义务 |
| colored | 不引入 | crossterm 已覆盖终端着色 | 第二套颜色 API | 重复且有 MPL 文件义务 |
| slog | 不引入 | tracing 已是结构化日志主栈 | 全量日志迁移 | 高成本低收益 |
| paris | 不引入 | crossterm + tracing 已覆盖 | 新格式层 | 重复且有 MPL 文件义务 |
| slog-term | 不引入 | tracing-subscriber 已覆盖 | 第二套 formatter | 重复且有 MPL 文件义务 |
| DOMPurify | 不重复引入 | `webui/package.json:47` 已有；实际用于 `useChatTextRendering.ts`、`artifactPreview.ts`、`ToolResultModal.vue` | 零新增 | 当前任务是保留、升级与审计，不是再装一份 |
| ada-url | 不引入 | `core/src/security/ssrf_guard.rs:8-22` 等使用 `reqwest::Url` | 第二套 URL 实现 | SSRF 等安全路径不宜无收益换实现 |
| nightlies | 不引入 | Tauri updater 已有，非 Electron | 新发布存储系统 | 产品形态不符 |
| glob | 不引入 | Node 文件查找无新增需求；Rust 索引用 `ignore` | Node 依赖 | 技术栈不符 |
| vscode | 不引入 | `webui/package.json:30-46` 已有 CodeMirror 编辑器组件 | 整套编辑器 | 重复、体积与维护成本极高 |
| type-fest | 不引入 | 未找到被阻塞的 TS 类型问题 | devDependency | 只增加类型 API，无运行时收益 |
| tar（Node） | 不引入 | `core/Cargo.toml:52` 已有 Rust tar | Node 运行时 | 同能力且技术栈不符 |
| lru-cache | 不引入 | `webui/src/composables/chat/useArtifactPreview.ts:72-98` 的 8 项 Map LRU 同时负责 `URL.revokeObjectURL` | 新依赖 + 淘汰钩子改造 | 替换不当会泄漏或提前撤销 blob URL |
| minimatch | 不引入 | 无独立 JS glob 需求 | Node 依赖 | 与 `ignore` 方案重复 |
| go-sqlcipher | 不引入 | Rust rusqlite + 现有 AES-GCM 密钥保护链 | Go/cgo + SQLCipher 原生库 | 构建、分发与加密迁移成本远高于收益 |
| golang.org/x/telemetry | 不引入 | `core/src/observability` 已有本地观测体系 | Go 服务与数据治理 | 技术栈不符，且会扩大遥测合规面 |
| google-protobuf | 不引入 | 当前 RPC 使用 JSON/serde_json，无 proto 契约 | 新 schema 与生成链 | 没有跨语言 protobuf 需求 |
| github.com/hashicorp/golang-lru/v2 | 不引入 | Rust/TS 各自已有缓存实现 | Go 工具链 | 技术栈不符；MPL 义务无收益 |
| github.com/hashicorp/go-multierror | 不引入 | Rust 已有 anyhow/thiserror | Go 工具链 | 技术栈不符 |
| github.com/hashicorp/go-version | 不引入 | 无 Go 版本解析模块 | Go 工具链 | 技术栈不符 |
| github.com/hashicorp/errwrap | 不引入 | Rust 已有 anyhow/thiserror | Go 工具链 | 技术栈不符；MPL 义务无收益 |
| github.com/rcrowley/go-metrics | 不引入 | `core/src/observability` 已有指标与报告 | Go 工具链 | 重复建设 |
| marimo | 不引入 | `workbench/` 已有独立 FastAPI + React 实验台 | 新 Python 应用、服务与前端资产 | 不是加一个库，而是引入另一套产品；维护成本高于收益 |
| cloud.google.com/go | 不引入 | 无 Google Cloud Go 调用点 | Go + 云 SDK 依赖树 | 技术栈与需求均不符 |
| eslint-import-resolver-typescript | 不引入 | WebUI 当前以自定义架构守卫和 vue-tsc 为门禁 | devDependency + ESLint 配置 | 只解决 lint 解析，不提供产品能力；无现有缺口证据 |
| brace-expansion | 不引入 | 无 shell 风格展开契约 | Node 依赖 | 不应为可能存在的需求预先加库 |

## 4. 反向收获：Marguerite 合规最小落地方案

### 4.1 先修现有断点，不另造第二套 NOTICE

1. 把 `scripts/check-license-headers.py:144-166` 的登记文件从根 `NOTICE.md` 改为现有 `THIRD_PARTY_NOTICES.md`，同步 `--self-check`  fixture 与 `scripts/README.md`。**不要再新建一个内容重复的 NOTICE.md。**
2. 保留根清单作为人工入口，在其中增加指向机器生成清单的链接；`pyengine/THIRD_PARTY_NOTICES.md` 继续负责侧车的人工归属与内嵌资产说明。
3. 在 `scripts/package_full.cmd` 的资源暂存阶段复制根清单、侧车清单与 `licenses/**` 到 `gui/src-tauri/resources/licenses/`，并由 `scripts/check-shipped-resources.py` 验证安装暂存树非空。当前 `tauri.conf.json` 已打包 `resources`，无需新增顶层资源类别。
4. 对内置 FFmpeg 增加实际二进制的版本、buildconf、许可证与对应源码获取说明；不能用 Trae 页面的 GPL 行替代 Marguerite 自身二进制审核。

### 4.2 生成物放哪里

新增受版本控制的 `licenses/` 作为机器生成层，根 `THIRD_PARTY_NOTICES.md` 只做人审入口与特殊资产说明：

- `licenses/rust.html`：Rust workspace 的依赖、许可证与完整文本，由 cargo-about 生成。
- `licenses/webui.json` + `licenses/webui/`：生产 npm 依赖清单及收集到的许可证文本。
- `licenses/pyengine.json` + `licenses/pyengine/`：发布 Python 环境的依赖清单及许可证文本。
- `licenses/README` 可选，只记录生成命令与输入锁文件哈希；不要把 `artifacts/` 当发布清单位置。

### 4.3 工具与命令示例（均未在本任务执行）

以下命令只用仓库内工具目录或局部虚拟环境，**不需要全局安装**。生成器本身应锁版本；首次实施再执行，本报告没有为了验证命令而安装任何依赖。

Rust（cargo-about，本地 `--root`）：

```powershell
cargo install --locked cargo-about --root .tools/cargo-about
& .tools/cargo-about/bin/cargo-about.exe generate --manifest-path Cargo.toml -o licenses/rust.html scripts/licensing/about.hbs
```

WebUI（license-checker 作为项目 devDependency，而非全局）：

```powershell
npm --prefix webui install --save-dev --save-exact license-checker
Set-Location webui
npm exec --no-install -- license-checker --production --json --out ../licenses/webui.json
Set-Location ..
```

Python 侧车（局部 venv 中安装真实发布依赖与 pip-licenses）：

```powershell
python -m venv .venv-license
& .venv-license/Scripts/python.exe -m pip install ./pyengine pip-licenses
& .venv-license/Scripts/python.exe -m piplicenses --from=mixed --with-license-file --format=json --output-file=licenses/pyengine.json
```

`.tools/`、`.venv-license/` 必须保持忽略，不进入提交或安装包；生成清单与许可证文本才进入 `licenses/`。

### 4.4 怎么接进门禁

在 `scripts/verify.sh:542-544` 现有 `check_license_headers` 旁增加 `check_third_party_notices`，并纳入 `--all`；发布包内容检查纳入 `--release`。最小行为：

1. 从 `Cargo.lock`、`webui/package-lock.json`、Python 发布环境重新生成到临时目录，与 `licenses/` 对账；漂移即 `[FAIL]`，工具缺失按仓库规则记 `[SKIP]`，不能算通过。
2. 检查每个发布依赖都有许可证标识与许可证文本；`UNKNOWN`、缺失文本、未登记的非 MIT 类条款直接失败。
3. 对 GPL/LGPL/AGPL/MPL/MS-PL/ZPL/CC-BY 建立显式人工审核台账，记录分发形态、链接方式、源码获取方式和修改情况；脚本负责发现与对账，不假装自动完成法律判断。
4. 对安装暂存树检查 `resources/licenses/**` 非空且包含根、侧车、Rust、WebUI、Python 清单；再运行既有 `bash scripts/assert-deliverables.sh` 验证产物。

## 建议先做的 3 件事

1. **修 `NOTICE.md` 与 `THIRD_PARTY_NOTICES.md` 的门禁口径，并把现有声明复制进安装暂存树。** 这是最小改动，能同时消除“新增第三方目录必被误拦”和“仓库有声明、用户安装包没有”的真实断点。
2. **生成 Rust / WebUI / Python 三份可重复对账的许可证清单，并挂到 `verify.sh --all` 与 `--release`。** 当前根清单只覆盖 WebUI 直接依赖且明确缺 Rust 汇总，自动化后才能看见传递依赖与 copyleft，而不是靠人工记忆。
3. **在代码索引两处递归中引入 `ignore`，先不动通用文件查找。** 它以较小的纯 Rust 依赖成本补上 `.gitignore` 与符号链接边界，直接减少无关文件索引；收益明确且可用回归测试验收。

## Sources

- [cite:1] Trae 官方文档，《开源软件声明》：https://docs.trae.cn/ide_open-source-software-notice
- 上游用途与仓库地址：见全量表中各组件的官方仓库或包元数据链接。
- 本地判定证据：`THIRD_PARTY_NOTICES.md`、`pyengine/THIRD_PARTY_NOTICES.md`、`core/Cargo.toml`、`webui/package.json`、`scripts/check-license-headers.py`、`scripts/verify.sh`、`gui/src-tauri/tauri.conf.json`、`scripts/package_app.cmd`、`scripts/package_full.cmd`，以及正文逐项列出的源码位置。
