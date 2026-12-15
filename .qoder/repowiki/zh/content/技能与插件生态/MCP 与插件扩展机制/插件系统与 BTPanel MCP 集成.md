# 插件系统与 BTPanel MCP 集成

<cite>
**本文引用的文件**
- [core/src/plugins/mod.rs](file://core/src/plugins/mod.rs)
- [core/src/plugins/manifest.rs](file://core/src/plugins/manifest.rs)
- [core/src/plugins/patch.rs](file://core/src/plugins/patch.rs)
- [core/src/plugins/di.rs](file://core/src/plugins/di.rs)
- [core/src/plugins/slot.rs](file://core/src/plugins/slot.rs)
- [core/src/plugins/mcp_launch.rs](file://core/src/plugins/mcp_launch.rs)
- [core/src/tools/builtin.rs](file://core/src/tools/builtin.rs)
- [core/src/tools/detectorscope.rs](file://core/src/tools/detectorscope.rs)
- [core/src/tools/code2video.rs](file://core/src/tools/code2video.rs)
- [core/Cargo.toml](file://core/Cargo.toml)
- [plugins/manifests/dsh-market.plugin.json](file://plugins/manifests/dsh-market.plugin.json)
- [plugins/manifests/openmotion-director.plugin.json](file://plugins/manifests/openmotion-director.plugin.json)
- [scripts/check-capability-claims.py](file://scripts/check-capability-claims.py)
- [btpanel-mcp/pyproject.toml](file://btpanel-mcp/pyproject.toml)
- [btpanel-mcp/README.md](file://btpanel-mcp/README.md)
- [btpanel-mcp/btpanel_mcp/cli.py](file://btpanel-mcp/btpanel_mcp/cli.py)
- [btpanel-mcp/btpanel_mcp/mcp_server.py](file://btpanel-mcp/btpanel_mcp/mcp_server.py)
</cite>

## 目录

1. [引言](#引言)
2. [项目结构](#项目结构)
3. [核心组件](#核心组件)
4. [架构总览](#架构总览)
5. [详细组件分析](#详细组件分析)
6. [依赖关系分析](#依赖关系分析)
7. [性能考虑](#性能考虑)
8. [故障排查指南](#故障排查指南)
9. [结论](#结论)
10. [附录：完整操作示例](#附录完整操作示例)

## 引言

本项目包含两层彼此独立但共享“声明驱动 + 运行时路由”思路的扩展能力：

- **Rust 侧插件系统**（`core/src/plugins/`）以 `Plugin` trait 为轻量契约，以 `plugins/manifests/*.plugin.json` 为声明式清单，通过 `PluginRegistry` 完成注册、索引与按 `capabilities()` 调度的完整链路。
- **Python 侧 btpanel-mcp**（`btpanel-mcp/`）实现标准 MCP Server，通过 JSON-RPC over stdio 或 HTTP+SSE 暴露宝塔面板工具，既可作为独立调试入口，也可被 Marguerite 工作台的 `opensquilla` MCP 配置直接消费。

本文说明这两条链路的接入点、数据结构、编译门控以及常见问题诊断方式。为避免泄露实现细节，文中不内联源码片段，只给出对应文件的精确路径和行号定位。

## 项目结构

### Rust 插件系统

```mermaid
graph TB
    Manifest["plugins/manifests/*.plugin.json<br/>声明式清单"] --> ManifestParser["core/src/plugins/manifest.rs<br/>清单解析与字段校验"]
    ManifestParser --> Bridge["core/src/plugins/manifest.rs<br/>ManifestPlugin"]
    Bridge --> Registry["core/src/plugins/mod.rs<br/>PluginRegistry"]
    CoreTrait["core/src/plugins/mod.rs<br/>Plugin trait<br/>meta / on_load / capabilities / execute"] --> Registry
    Registry --> Invocation["core/src/plugins/mod.rs<br/>invoke<br/>capability → Plugin::execute"]
    Slot["core/src/plugins/slot.rs<br/>SlotExecutor"] --> Registry
    Di["core/src/plugins/di.rs<br/>依赖注入与装载上下文"] --> Registry
    Launch["core/src/plugins/mcp_launch.rs<br/>MCP 子进程启动规范"] --> Registry
```

**图示来源**
- [core/src/plugins/mod.rs:1-200](file://core/src/plugins/mod.rs#L1-L200)
- [core/src/plugins/manifest.rs:1-100](file://core/src/plugins/manifest.rs#L1-L100)

核心组织方式如下：

| 目录或模块 | 职责 | 关键符号 |
| --- | --- | --- |
| `core/src/plugins/mod.rs` | `Plugin` trait、`PluginMeta`、`PluginContext`、`PluginRegistry` | `register`、`load_all`、`unload_all`、`invoke`、`list_meta` |
| `core/src/plugins/manifest.rs` | 清单数据模型、权限、钩子事件、展示元数据、加载报告与错误诊断码 | `PluginManifest`、`Permission`、`HookEvent`、`ManifestDiagnostic`、`ManifestLoadReport` |
| `core/src/plugins/patch.rs` | 清单补丁层与诊断类型 | `PatchDiagnostic`、`PatchLayer` |
| `core/src/plugins/di.rs` | 依赖注入与装载上下文 | 装配用类型与错误 |
| `core/src/plugins/slot.rs` | 槽位注册表与执行语义 | `PluginSlot`、`SlotDescriptor`、`SlotKind`、`SlotResult` |
| `core/src/plugins/mcp_launch.rs` | MCP 子进程启动规格 | `McpLaunchSpec` |

**节来源**
- [core/src/plugins/mod.rs:1-200](file://core/src/plugins/mod.rs#L1-L200)
- [core/src/plugins/manifest.rs:1-100](file://core/src/plugins/manifest.rs#L1-L100)
- [core/src/plugins/manifest.rs:401-600](file://core/src/plugins/manifest.rs#L401-L600)

### Python 侧 BTPanel MCP

```mermaid
graph LR
    PyProject["btpanel-mcp/pyproject.toml<br/>包元信息与入口点"] --> CLI["btpanel_mcp/cli.py<br/>argparse 命令族"]
    CLI --> Config["btpanel_mcp/bt_api.py<br/>BaotaConfig 环境加载"]
    CLI --> Server["btpanel_mcp/mcp_server.py<br/>BtMCP 实例与工具注册"]
    Server --> Tools["baota_* 工具处理器"]
    Server --> Stdio["stdio 消息循环"]
    Server --> SSE["SSE 会话 + POST /message"]
    Tools --> Panel["宝塔面板 REST API"]
```

**图示来源**
- [btpanel-mcp/pyproject.toml:1-18](file://btpanel-mcp/pyproject.toml#L1-L18)
- [btpanel-mcp/btpanel_mcp/cli.py:1-63](file://btpanel-mcp/btpanel_mcp/cli.py#L1-L63)
- [btpanel-mcp/btpanel_mcp/mcp_server.py:1-80](file://btpanel-mcp/btpanel_mcp/mcp_server.py#L1-L80)

该模块是零第三方依赖的自实现 MCP Server；包名固定为 `btpanel-mcp`，可执行入口为 `btpanel-mcp`，默认要求 Python 3.12+。

**节来源**
- [btpanel-mcp/pyproject.toml:1-18](file://btpanel-mcp/pyproject.toml#L1-L18)
- [btpanel-mcp/README.md:1-40](file://btpanel-mcp/README.md#L1-L40)

## 核心组件

### Rust 插件契约与注册表

`Plugin` trait 定义最小契约：元信息、加载生命周期、可用能力列表、以及按能力名分发的执行接口。未实现的 `execute` 会返回带插件名的错误结果，因此调用方无法把缺失实现误判为成功。

`PluginContext` 提供字符串到字符串的配置注入；`PluginRegistry` 维护插件向量与能力索引：每次 `register` 都会清空并重建索引，随后由上层通过 `invoke(capability, input, ctx)` 完成一次“名称 → 插件 → `execute`”的路由。

`load_all` 批量调用 `on_load` 并收集 `(name, Result)`, 支持部分插件初始化失败时仍可保留其余状态；`unload_all` 统一回调 `on_unload`。

**节来源**
- [core/src/plugins/mod.rs:1-180](file://core/src/plugins/mod.rs#L1-L180)
- [core/src/plugins/mod.rs:181-314](file://core/src/plugins/mod.rs#L181-L314)

### 声明式清单模型

`PluginInterface` 直接对齐 `marguerite.harness/v1` 的 `kind`，包含 `tool`、`skill`、`provider`、`sandbox`、`memory`、`ui`、`interceptor`、`metering` 八类，并以 `V1_KINDS` 常量集中维护合法取值。未知字面量明确返回 `None`，不静默兜底。

清单携带以下主要结构：

| 声明项 | 作用 | 关键约束 |
| --- | --- | --- |
| `name`、`version`、`description`、`author` | 基础标识与展示 | `author` 同时接受字符串与含 `name` 的对象形态 |
| `interface` / `kind` | 插件接口类型 | 必须命中 `V1_KINDS` |
| `capabilities` | 能力名数组 | 供 `PluginRegistry::index` 构建 |
| `hooks` | `PreToolUse` / `PostToolUse` / `Notification` / `Stop` / `SelfEvolve` | 事件名经 `HookEvent::parse` 严格解析 |
| `slash_commands` | 斜杠命令登记 | `name`、`description`、`arguments` |
| `subagents` | 子代理登记 | `tools` 列出可调工具，`model` 仅登记 |
| `skills` | 技能引用 | `from` 为空时走默认 `skills` 根 |
| `dependencies` | 对其他 manifest 的依赖声明 | 不参与本机自动下载 |
| `presentation` | UI 展示元数据 | 全为可选字段，UI 未使用不强制 |
| `permission` | 资源访问白名单 | `fs` / `net` / `exec` / `event` / `slot` 五种形态 |

`Activation` 区分 `Restart` 与 `Hot`。未声明 entry 却写 `Hot` 会通过 `ManifestDiagnostic` 发出 `manifest.hot_without_entry` 诊断，避免热加载假象。

`ManifestLoadReport` 将成功清单与逐份 `ManifestIssue` 一起上报，使单个清单字段错误不再导致整个目录装载失败。

**节来源**
- [core/src/plugins/manifest.rs:1-100](file://core/src/plugins/manifest.rs#L1-L100)
- [core/src/plugins/manifest.rs:401-700](file://core/src/plugins/manifest.rs#L401-L700)
- [core/src/plugins/manifest.rs:700-900](file://core/src/plugins/manifest.rs#L700-L900)
- [core/src/plugins/manifest.rs:900-1050](file://core/src/plugins/manifest.rs#L900-L1050)

### 示例清单

`dsh-market.plugin.json` 示范了能力数组、斜杠命令、skills 引用、dependencies 与 events 的组合；`openmotion-director.plugin.json` 进一步展示了 `presentation.display_name`、`subagents.tools` 与 `capability_models` 的存在。

**节来源**
- [plugins/manifests/dsh-market.plugin.json:1-33](file://plugins/manifests/dsh-market.plugin.json#L1-L33)
- [plugins/manifests/openmotion-director.plugin.json:1-33](file://plugins/manifests/openmotion-director.plugin.json#L1-L33)

## 架构总览

```mermaid
graph TB
    subgraph Rust 插件内核
        Trait["Plugin trait"]
        Meta["PluginMeta / PluginContext"]
        Registry["PluginRegistry"]
        Index["能力名 → 索引映射"]
    end

    subgraph 声明式桥接
        ManifestFile["plugins/manifests/*.plugin.json"]
        ManifestModel["PluginManifest / Permission / HookEvent"]
        Bridge["ManifestPlugin"]
    end

    subgraph 外部依赖
        CapabilityClaims["scripts/check-capability-claims.py"]
        CapabilitiesRs["core/src/domain/capabilities.rs"]
        SourceTree["core/src"]
    end

    subgraph Python MCP
        Client["MCP 客户端"]
        Entry["btpanel-mcp (命令行入口)"]
        Router["BtMCP.handle_message"]
        Tools["baota_* 工具处理器"]
        Panel["宝塔面板"]
    end

    ManifestFile --> ManifestModel
    ManifestModel --> Bridge
    Bridge --> Registry
    Trait --> Registry
    Registry --> Index
    Registry --> Trait

    CapabilityClaims --> CapabilitiesRs
    CapabilityClaims --> SourceTree

    Client --> Entry
    Entry --> Router
    Router --> Tools
    Tools --> Panel
```

**图示来源**
- [core/src/plugins/mod.rs:1-200](file://core/src/plugins/mod.rs#L1-L200)
- [core/src/plugins/manifest.rs:1-100](file://core/src/plugins/manifest.rs#L1-L100)
- [scripts/check-capability-claims.py:1-100](file://scripts/check-capability-claims.py#L1-L100)
- [btpanel-mcp/btpanel_mcp/cli.py:1-63](file://btpanel-mcp/btpanel_mcp/cli.py#L1-L63)
- [btpanel-mcp/btpanel_mcp/mcp_server.py:480-650](file://btpanel-mcp/btpanel_mcp/mcp_server.py#L480-L650)

## 详细组件分析

### 插件系统：声明、注册、调度、扩展

#### 契约、生命周期与路由

`Plugin` trait 的四个关键点是理解扩展机制的基础：

1. `meta()` 提供机器可读与展示用的标识。
2. `on_load(ctx)` 做 I/O 之外的准备工作，失败会被 `load_all` 转为错误元组。
3. `capabilities()` 声明“这个插件对外卖什么”。
4. `execute(capability, input, ctx)` 是实际执行入口，缺实现则返回插件名错误的 `Result`。

`PluginRegistry` 的行为可以概括为：

| 方法 | 输入 | 行为 | 返回值 |
| --- | --- | --- | --- |
| `new` | — | 构造空注册表 | `PluginRegistry` |
| `register(plugin)` | `Arc<dyn Plugin>` | 追加后重建能力索引 | 无 |
| `load_all(ctx)` | 插件上下文 | 逐个运行 `on_load` | `Vec<(String, Result)>` |
| `unload_all()` | — | 逐个运行 `on_unload` | 无 |
| `invoke(capability, input, ctx)` | 能力名、输入、上下文 | 查找索引并转发 `execute` | `Result<String>` |
| `len` / `is_empty` | — | 统计已注册插件 | `usize` / `bool` |
| `list_meta()` | — | 汇总全部 `PluginMeta` | `Vec<PluginMeta>` |

**节来源**
- [core/src/plugins/mod.rs:1-180](file://core/src/plugins/mod.rs#L1-L180)

#### 清单到原生插件的桥接

声明式清单不替代 `Plugin` trait，而是由 `ManifestPlugin` 作为适配器包装既有 `Plugin`。这种设计带来三个好处：

- 新插件无需编写完整 trait 实现即可参与 `PluginRegistry`。
- 原生插件与清单插件共用同一注册表和调度路径。
- 钩子、权限、子代理等观察信息集中由 `manifest.rs` 建模，不在业务代码中散落。

`HookEvent` 的 `parse` 对 `PreToolUse`、`PostToolUse`、`Notification`、`Stop`、`SelfEvolve` 及其大小写变体一一对应，未知值返回 `None`。权限模型采用内部标签 `{"kind":"..."}`，目前包括 `Fs`、`Net`、`Exec`、`Event`、`Slot`。

**节来源**
- [core/src/plugins/manifest.rs:1-100](file://core/src/plugins/manifest.rs#L1-L100)
- [core/src/plugins/manifest.rs:100-300](file://core/src/plugins/manifest.rs#L100-L300)
- [core/src/plugins/manifest.rs:300-400](file://core/src/plugins/manifest.rs#L300-L400)

#### 新增扩展点的接入步骤

新增一个清单驱动的扩展应遵循以下顺序：

1. 在 `plugins/manifests/` 下创建 `*.plugin.json`，填写 `name`、`version`、`description`，并通过 `capabilities`、`slash_commands`、`subagents`、`skills`、`dependencies` 声明外部可见面。
2. 若需要 UI 卡片、品牌色、logo 或开发者展示名，添加 `presentation` 可选字段。
3. 若涉及危险资源，添加 `permission`，并让 `code` 字段保持机器可读。
4. 若希望被识别为 `marguerite.harness/v1` 插件，确保 `interface` 为八个合法 `kind` 之一。
5. 将清单交由现有装载流程读取；`ManifestLoadReport` 会把逐项问题与成功清单一起回传。
6. 如需要编译期能力门控，再配合 Cargo feature 控制是否注册工具。

#### 能力声明检查脚本

`scripts/check-capability-claims.py` 的核心目标是防止 Rust 侧能力注册成为“装饰性声明”。它的审计范围包括：

- 扫描 `core/src/domain/capabilities.rs` 中的能力描述文本；
- 与 `core/src` 中 `fn`、`struct`、`enum`、`trait`、`const`、`static`、`type` 等真实定义对比；
- 忽略注释、字符串字面量、字节字符串、字符字面量、`use` 语句和测试块；
- 如果某能力描述提到仓库内的符号却没有生产代码引用，判定为装饰性声明并打印证据；
- 额外校验 `capabilities.rs` 评论中 DSH 融合账表的行数总和与实际行数一致。

脚本退出码约定明确：

| 退出码 | 含义 |
| --- | --- |
| 0 | 所有能力都有对应的生产符号引用；机制声明可验证；DSH 账表算术正确 |
| 1 | 存在装饰性声明、不可检查的机制声明或账表数量不一致 |
| 2 | 无法核验，例如注册表缺失、语法解析出错或缺少账表块 |

这解释了为何新增能力名时不能只改文档：真正决定是否通过的，是源代码树中是否存在可计数引用。

```mermaid
flowchart TD
    Start["开始：读取能力注册表和源树"] --> Parse["解析 capability 描述文本<br/>屏蔽注释、字符串、raw string、char literal"]
    Parse --> CollectSymbols["提取仓库内真实定义"]
    CollectSymbols --> Scan["扫描 core/src 下的生产引用"]
    Scan --> Found{"每个被提到的<br/>仓库符号都被引用？"}
    Found -->|"是"| Ledger["校验 DSH fusion ledger 的行数合计"]
    Found -->|"否"| FailClaim["输出装饰性能力<br/>cap id、定义位置、证据行"]
    Ledger --> LedgerCheck{"行数合计<br/>等于申报总数？"}
    LedgerCheck -->|"是"| Pass["退出码 0"]
    LedgerCheck -->|"否"| FailCount["输出计数不符"]
    FailClaim --> Exit1["退出码 1"]
    FailCount --> Exit1
    Exit1 --> End["结束"]
    Pass --> End
```

**图示来源**
- [scripts/check-capability-claims.py:1-100](file://scripts/check-capability-claims.py#L1-L100)
- [scripts/check-capability-claims.py:100-200](file://scripts/check-capability-claims.py#L100-L200)

**节来源**
- [scripts/check-capability-claims.py:1-100](file://scripts/check-capability-claims.py#L1-L100)

### 外部能力与 feature-gated 条件编译

`core/Cargo.toml` 中的 `[features]` 段明确声明了两个外部适配器：

- `external-detectorscope`
- `external-code2video`

两者都定义为空特性，不会引入新的 crate 或改变依赖图；它们的作用是：

1. 阻止相关 `use` 和构造进入默认编译产物；
2. 阻止 `builtin.rs` 把相应工具推入全局注册表；
3. 允许单独启用，而不会影响其他内置工具。

```mermaid
flowchart TD
    BuildDefault["默认构建<br/>feature = false"] --> NoScope["未注册 detectorscope 工具"]
    BuildDefault --> NoVideo["未注册 code2video 工具"]
    DefaultOK["默认构建仍然成功"]

    BuildWithDetector["--features external-detectorscope"] --> ScopeIn["编译并注册 DetectorScopeTool"]
    ScopeIn --> Venv["detectorscope 包装入独立 venv"]

    BuildWithVideo["--features external-code2video"] --> VideoIn["编译并注册 Code2VideoTool"]
    VideoIn --> Venv2["Manim / ffmpeg 相关环境由用户负责"]

    BuildBoth["两个 feature 同时启用"] --> FullExternal["两个外部工具均加入注册表"]
```

**图示来源**
- [core/Cargo.toml:180-200](file://core/Cargo.toml#L180-L200)
- [core/src/tools/builtin.rs:230-260](file://core/src/tools/builtin.rs#L230-L260)

#### 未启用时的表现

当未指定对应 feature 时：

- 编译器不会看到 `crate::tools::detectorscope::DetectorScopeTool` 的注册代码；
- 全局工具列表中没有 `detectorscope`；
- 客户端收到的是“工具不存在”，而不是运行时报 `No such file` 或 `ModuleNotFoundError`；
- 构建产物体积不受 torch、transformers、Gemma-2 权重请求的影响；
- 其他工具的注册过程继续正常执行。

这说明 feature gate 的作用发生在**编译期与装配期**，不应通过运行时捕获异常来“降级”——错误应在清单、注册表或调用链上尽早显式表达。

#### 修复未启用导致的构建或使用问题

| 症状 | 原因 | 修复方式 |
| --- | --- | --- |
| `cfg(feature = "external-...")` 分支没有生效 | 构建命令没有带上对应 feature | 在 cargo 命令中加入 `--features external-detectorscope` 或 `external-code2video` |
| 目标二进制缺少对应工具 | 当前发行版本未开启该 feature | 使用含对应 feature 的构建开关重新构建 |
| 工具报安装缺失而非编译失败 | tool 已进入注册表但 venv 不存在 | 按文档把依赖装进独立 venv；不要把它写成 crate 依赖 |
| 工具在离线环境无法首次推理 | 模型权重需要从 HuggingFace 获取 | 提前准备权重或调整 timeout/error 路径 |
| 默认关闭的外部工具出现在清单能力中 | 清单声明与实际编译配置不一致 | 先核对 cargo feature 与 manifest 能力声明 |

**节来源**
- [core/Cargo.toml:180-200](file://core/Cargo.toml#L180-L200)
- [core/src/tools/detectorscope.rs:1-60](file://core/src/tools/detectorscope.rs#L1-L60)
- [core/src/tools/code2video.rs:1-50](file://core/src/tools/code2video.rs#L1-L50)
- [core/src/tools/builtin.rs:230-260](file://core/src/tools/builtin.rs#L230-L260)

### BTPanel MCP：命令族与通信协议

#### 命令族与配置

`cli.py` 通过 `argparse` 定义命令族，其中 `transport` 是必填子命令：

| 命令形式 | 用途 |
| --- | --- |
| `btpanel-mcp stdio` | MCP 客户端默认的 stdio JSON-RPC 模式 |
| `btpanel-mcp sse --host --port` | HTTP+SSE 调试模式 |

主函数流程为：解析参数 → 从环境变量构造 `BaotaConfig` → 构造 `BtMCP` → 选择 `run_stdio` 或 `run_sse` → 返回退出码 0。

环境变量约定如下：

| 变量 | 必填 | 说明 |
| --- | --- | --- |
| `BAOTA_BASE_URL` | 调用工具时必填 | 含安全路径的面板地址 |
| `BAOTA_SESSION_FILE` | 二选一 | 浏览器导出的会话 Cookie 文件 |
| `BAOTA_REQUEST_TOKEN` | 二选一 | Windows 风格面板 token，优先于会话文件 |
| `BAOTA_DRY_RUN` | 否 | 默认 `true`，写操作只模拟 |
| `BAETA_CONFIRM_EXEC` | 否 | 默认 `true`，高危 exec 需显式确认 |

**节来源**
- [btpanel-mcp/btpanel_mcp/cli.py:1-63](file://btpanel-mcp/btpanel_mcp/cli.py#L1-L63)

#### JSON-RPC 与两种传输

`mcp_server.py` 实现了 MCP 协议版本 `2024-11-05`，服务端名为 `btpanel-mcp`，版本号 `0.1.0`。

`handle_message` 处理的消息族如下：

| 方法 | 类型 | 响应 |
| --- | --- | --- |
| `initialize` | 请求 | 返回协议版本、`tools.listChanged: false` 与服务端信息 |
| `notifications/initialized` | 通知 | 不回复 |
| `ping` | 请求 | 返回空对象 |
| `_TOOLS` 中的工具 | 由 `tools/call` 分发 | 工具返回值 |
| 未知方法 | 请求 | `-32601 Method not found` |
| 非 `jsonrpc: "2.0"` 的请求 | 请求 | 若有 `id`，返回 `-32600 Invalid Request` |
| 其他无效消息 | 通知语义 | 返回 `None` 表示不响应 |

`srv.call_tool` 会从 `params.name` 取出工具名并在 `_TOOL_MAP` 中查找；找不到对应名称的工具同样返回 `-32601 Method not found`。

stdio 传输是换行分隔的 JSON-RPC；SSE 传输通过 `GET /sse` 建立流，先发 `event: endpoint`，后续通过 `POST /message?sessionId=xxx` 收发消息，服务响应为 `202 Accepted` 后经 SSE 通道回送。

```mermaid
sequenceDiagram
    participant Client as "MCP 客户端"
    participant CLI as "cli.main"
    participant Server as "BtMCP"
    participant Tool as "baota_* 处理器"
    participant Panel as "宝塔面板"

    Client->>CLI: 启动 btpanel-mcp stdio
    CLI->>CLI: load_config()
    CLI->>Server: BtMCP(config)
    Client->>Server: initialize
    Server-->>Client: 协议版本与服务能力
    Client->>Server: tools/list
    Server-->>Client: 工具清单与 inputSchema
    Client->>Server: tools/call baota_health
    Server->>Tool: _h_health
    Tool->>Panel: 可选连通检查
    Panel-->>Tool: 状态或凭据信息
    Tool-->>Server: JSON 结果
    Server-->>Client: JSON-RPC 结果
```

**图示来源**
- [btpanel-mcp/btpanel_mcp/cli.py:30-63](file://btpanel-mcp/btpanel_mcp/cli.py#L30-L63)
- [btpanel-mcp/btpanel_mcp/mcp_server.py:480-650](file://btpanel-mcp/btpanel_mcp/mcp_server.py#L480-L650)
- [btpanel-mcp/btpanel_mcp/mcp_server.py:25-45](file://btpanel-mcp/btpanel_mcp/mcp_server.py#L25-L45)

#### 工具安全门

并非所有工具都直通远端接口。写入类操作具有不同强度的防护：

| 工具 | 安全行为 |
| --- | --- |
| `baota_file_delete` | 即使设置了 `confirm=false` 的非布尔值也必须拒绝；只有显式 `True` 才放行 |
| `baota_exec` | 需要 `BAOTA_CONFIRM_EXEC=true`，且命令须命中只读白名单 |
| `baota_file_write` | 可在不调用远端 API 前做本地代码语法与风险检查 |
| `baota_file_upload` | 文本上传前尝试读取并校验内容 |
| `baota_login` | 保存会话，不回显密码 |
| `baota_logout` | 清除已保存凭据 |
| `baota_credentials` | 只展示来源、模式和文件存在性，不含密码 |

`baota_exec` 的白名单仅允许 `df -h`、`free -m`、`uptime`、`pwd` 以及 `ls` 加前缀；任何 shell 控制符或重定向字符都会被拒绝，包括分号、管道、`$`、反引号、大于小于号和换行符。

**节来源**
- [btpanel-mcp/btpanel_mcp/mcp_server.py:200-300](file://btpanel-mcp/btpanel_mcp/mcp_server.py#L200-L300)
- [btpanel-mcp/btpanel_mcp/mcp_server.py:300-480](file://btpanel-mcp/btpanel_mcp/mcp_server.py#L300-L480)
- [btpanel-mcp/btpanel_mcp/mcp_server.py:1-40](file://btpanel-mcp/btpanel_mcp/mcp_server.py#L1-L40)

#### pyproject.toml 包配置

| 键 | 值 | 影响 |
| --- | --- | --- |
| `[build-system].requires` | setuptools >= 68 | 构建后端 |
| `[build-system].build-backend` | setuptools.build_meta | 使用 setuptools 构建元数据 |
| `[project].name` | btpanel-mcp | pip 包名 |
| `[project].version` | 0.1.0 | 包版本 |
| `[project].description` | 宝塔面板标准 MCP Server | PyPI 描述 |
| `[project].readme` | README.md | 包文档 |
| `[project].requires-python` | >=3.12 | 运行时最低 Python 版本 |
| `[project].dependencies` | 空列表 | 零第三方运行时依赖 |
| `[project.scripts]` | `btpanel-mcp = btpanel_mcp.cli:main` | 安装后生成可执行命令 |
| `[tool.setuptools.packages.find].where` | `.` | 包发现起点 |
| `[tool.setuptools.packages.find].include` | `btpanel_mcp*` | 仅打包命名空间 |

**节来源**
- [btpanel-mcp/pyproject.toml:1-18](file://btpanel-mcp/pyproject.toml#L1-L18)

#### 与 Marguerite 的接入方式

根据 `btpanel-mcp/README.md`，Marguerite 可通过 `opensquilla.toml` 以两种方式接入：

- **stdio**：以 `py -m btpanel_mcp.cli stdio` 启动，并通过 `env` 注入面板地址、会话文件和干跑开关。
- **SSE**：先手动启动监听服务，再用 `url = "http://127.0.0.1:8765/sse"` 连接。

SSE 仅限 `127.0.0.1`，不应对外开放。README 还提供了 `smoke_stdio.py` 用于在无真实凭据的场景下进行序列通测。

**节来源**
- [btpanel-mcp/README.md:40-132](file://btpanel-mcp/README.md#L40-L132)

## 依赖关系分析

```mermaid
graph TB
    Plugins["plugins/manifests/*.plugin.json"]
    ManifestRs["core/src/plugins/manifest.rs"]
    ModRs["core/src/plugins/mod.rs"]
    Diag["scripts/check-capability-claims.py"]
    Capabilities["core/src/domain/capabilities.rs"]
    Builtin["core/src/tools/builtin.rs"]
    Detectorscope["core/src/tools/detectorscope.rs"]
    Code2Video["core/src/tools/code2video.rs"]
    FeatureGate["core/Cargo.toml features"]
    PyEntry["btpanel-mcp/pyproject.toml"]
    CliPy["btpanel-mcp/btpanel_mcp/cli.py"]
    ServerPy["btpanel-mcp/btpanel_mcp/mcp_server.py"]
    ReadmePy["btpanel-mcp/README.md"]

    Plugins --> ManifestRs
    ManifestRs --> ModRs
    ModRs --> Builtin
    FeatureGate --> Builtin
    Builtin --> Detectorscope
    Builtin --> Code2Video
    Detectorscope -.->|"条件构建时"| Builtin
    Code2Video -.->|"条件构建时"| Builtin
    Diag --> Capabilities
    Diag --> Capabilities
    PyEntry --> CliPy
    CliPy --> ServerPy
    ReadmePy --> PyEntry
```

**图示来源**
- [core/Cargo.toml:180-200](file://core/Cargo.toml#L180-L200)
- [core/src/tools/builtin.rs:230-260](file://core/src/tools/builtin.rs#L230-L260)
- [core/src/plugins/mod.rs:1-200](file://core/src/plugins/mod.rs#L1-L200)
- [btpanel-mcp/pyproject.toml:1-18](file://btpanel-mcp/pyproject.toml#L1-L18)
- [scripts/check-capability-claims.py:1-100](file://scripts/check-capability-claims.py#L1-L100)

### 编译期依赖

| 节点 | 依赖方向 | 风险 |
| --- | --- | --- |
| `features.external-detectorscope` | 决定 `detectorscope` 工具是否进入注册表 | 忘记启用会导致目标二进制缺少该工具 |
| `features.external-code2video` | 决定 `code2video` 工具是否进入注册表 | 同上 |
| `core/Cargo.toml` | 所有 Rust 依赖和 target/gated 依赖的根 | 修改时必须注意 target-os 条件 |
| `plugins/manifests/*.plugin.json` | 被装载器解析为 `PluginManifest` | 非法 `kind` 会产生 `ManifestIssue` 而非整体崩溃 |
| `btpanel-mcp/pyproject.toml` | Python 包元数据和脚本入口 | 不改 `entry point` 可直接替换实现 |

### 运行时依赖

| 节点 | 运行时依赖 | 退化策略 |
| --- | --- | --- |
| `detectorscope` 适配器 | Python 解释器、独立 venv 包、模型权重 | 超时、缺包、缺权重、输出不结构化均返回明确错误码 |
| `code2video` 适配器 | Python、Manim、ffmpeg | 分别返回 `NO_PYTHON`、`NO_MANIM`、`NO_FFMPEG`、`TIMEOUT`、`OUTPUT_MISSING` |
| `btpanel-mcp` | Python 3.12+ 标准库 | 无第三方依赖；凭据来自环境变量或会话文件 |
| SSE 服务器 | 网络 socket | 绑定回环地址 |

**节来源**
- [core/src/tools/detectorscope.rs:1-60](file://core/src/tools/detectorscope.rs#L1-L60)
- [core/src/tools/code2video.rs:1-50](file://core/src/tools/code2video.rs#L1-L50)

## 性能考虑

### Rust 插件注册与路由

- `PluginRegistry::register` 每次调用后都会 `reindex`，复杂度近似为 `O(注册插件数 × 平均能力数)`。适合冷启动阶段构建，不适合在高频路径中反复注册。
- `reindex` 用最后插入的同名能力覆盖前面索引，因此同名能力应当只由一个插件提供；重复注册会静默选择后者。
- `invoke` 使用哈希查找，典型复杂度为 `O(1)`；失败时在未找到索引时立即报错，不遍历插件向量。
- `load_all` 收集所有 `(name, Result)`，便于一次性报告多个插件初始化问题，避免第一个错误吞掉其余日志。

### BTPanel MCP 吞吐

- `handle_message` 对消息做 JSON-RPC 形状前置校验，能提前丢弃非协议消息。
- 工具处理器以闭包形式注册，`_TOOL_MAP` 在模块加载时构建，查找为 `O(1)`。
- SSE 场景下消息经队列异步流转，请求先返回 `202 Accepted` 再通过事件通道投递响应。
- `baota_file_upload` 默认每片约 2MB，可通过 `chunk_size_mb` 调整；大文件上传前应评估本地临时占用。
- `detectorscope` 推理默认有 900 秒超时，上限 3600 秒；超长文本超过 8000 字符直接报错，不进行截断。

### 外部适配器的退化优先级

推荐按以下顺序判断失败：

1. 构建特征是否启用；
2. Python 解释器是否存在；
3. 独立 venv 包是否安装；
4. 模型或 Manim/ffmpeg 是否存在；
5. 远程资源拉取是否超时；
6. 输出是否符合契约结构。

## 故障排查指南

### Manifest 字段缺失或格式错误

**常见症状**

- 某个清单没有出现在可用插件列表中；
- 清单出现于 `ManifestLoadReport.issues`；
- `kind` 提示不属于 `tool / skill / provider / sandbox / memory / ui / interceptor / metering`；
- `activation = hot` 但未声明 entry；
- `author` 不是字符串也不是含 `name` 的对象。

**排查步骤**

1. 检查清单所在文件名是否为 `*.plugin.json`。
2. 对照 `PluginInterface::V1_KINDS` 修正 `interface`。
3. 若启用了 `hot`，确认清单同时提供 `entry`。
4. 将 `author` 归一化为字符串，或删除 `presentation` 中尚未消费的字段。
5. 查看 `ManifestLoadReport.issues` 中的 `file`、`item`、`code`、`message`，逐条对应到具体键。

**节来源**
- [core/src/plugins/manifest.rs:300-400](file://core/src/plugins/manifest.rs#L300-L400)
- [core/src/plugins/manifest.rs:600-750](file://core/src/plugins/manifest.rs#L600-L750)

### Feature gate 未启用导致构建或功能不可见

**症状**

- 构建成功但目标二进制中没有 `detectorscope` 或 `code2video` 工具；
- `cargo check` 在普通构建下仍成功；
- 只在添加对应 feature 后才新增一个工具。

**原因与修复**

这是预期设计：外部适配器在默认构建中被完全排除。修复时应选择下列一种：

- 重新构建并附加 `--features external-detectorscope`；
- 重新构建并附加 `--features external-code2video`；
- 同时启用两者得到完整外部工具集；
- 如果工具名仍在清单能力里出现，同步修正清单与构建配置的一致性。

**节来源**
- [core/Cargo.toml:180-200](file://core/Cargo.toml#L180-L200)
- [core/src/tools/builtin.rs:230-260](file://core/src/tools/builtin.rs#L230-L260)

### BTPanel MCP stdio 消息序列不对齐

**症状**

- 客户端报 `Invalid Request`；
- 工具调用返回 `Method not found`；
- 收到 `{"jsonrpc": "2.0", "result": ...}` 但没有对应请求；
- 多次调用后客户端认为消息错位；
- SSE 连接建立后没有 `endpoint` 事件。

**排查方法**

1. 确认每条请求都是形如 `{ "jsonrpc": "2.0", "method": "...", "params": {...} }` 的独立 JSON 文本。
2. stdio 模式下每条消息应以换行分隔。
3. 若没有 `id`，发送方应把消息当作通知处理。
4. 若 `method` 不是 `initialize`、`notifications/initialized`、`ping` 或 `tools/call`，将收到 `-32601`。
5. 在 SSE 模式下先建立 `GET http://127.0.0.1:8765/sse`，再向 `POST http://127.0.0.1:8765/message?sessionId=xxx` 发送消息。
6. 不要在一条管道中混用工具请求和普通日志。
7. 用 `btpanel-mcp/README.md` 提供的 smoke 脚本快速验证序列，再替换真实凭据。

**节来源**
- [btpanel-mcp/btpanel_mcp/cli.py:30-63](file://btpanel-mcp/btpanel_mcp/cli.py#L30-L63)
- [btpanel-mcp/btpanel_mcp/mcp_server.py:480-650](file://btpanel-mcp/btpanel_mcp/mcp_server.py#L480-L650)
- [btpanel-mcp/README.md:40-100](file://btpanel-mcp/README.md#L40-L100)

### 离线场景下 sidecar 返回 501 的行为差异

当依赖面板凭据的能力在没有可用会话时被调用，`btpanel-mcp` 不抛网络异常，而是返回 `isError: true` 加上明确要求配置 `BAOTA_BASE_URL` 与凭据的错误消息。`baota_health` 属于例外：它只在未配置面板地址时返回配置状态，不强制失败。

离线或无凭据的差异点如下：

| 能力类别 | 无面板地址 | 无凭据 | 有地址但无法获取 token |
| --- | --- | --- | --- |
| `baota_health` | 返回配置状态 | 返回配置状态 | 提示可达但未拿到 token |
| `baota_sites_list` 等查询工具 | 返回未配置错误 | 返回缺少凭据错误 | 可能取得 token 后再发起请求 |
| 写操作工具 | 在 `_need_api` 阶段就失败 | 同查询失败路径 | 同查询失败路径 |
| `baota_login` | 需要先传入 `base_url` 或配置 `BAOTA_BASE_URL` | 需要用户名和密码 | 成功后持久化会话 |

若外部 sidecar 在其他场景返回 `501 Not Implemented`，应先区分：

1. MCP 层的方法是否被识别；
2. 工具名是否出现在 `tools/list`；
3. 当前是否有 `baota_login` 生成的会话；
4. `BAOTA_BASE_URL` 是否包含面板安全路径；
5. 是否因 `BAOTA_DRY_RUN=true` 导致写操作只模拟；
6. `baota_exec` 是否因 `BAOTA_CONFIRM_EXEC` 或白名单拒绝。

**节来源**
- [btpanel-mcp/btpanel_mcp/mcp_server.py:40-100](file://btpanel-mcp/btpanel_mcp/mcp_server.py#L40-L100)
- [btpanel-mcp/README.md:60-120](file://btpanel-mcp/README.md#L60-L120)

## 结论

插件系统与 btpanel-mcp 采用相同的设计思想：把“对外承诺”写在声明层，把“实际执行”放在可测试的实现层，并通过明确的失败路径阻止隐式降级。

Rust 侧通过 `Plugin` trait 和 `PluginRegistry` 提供最小契约，再通过 `plugins/manifests/*.plugin.json` 降低新增插件的样板成本；`check-capability-claims.py` 则把能力文档与源代码引用重新对齐。Python 侧通过 `pyproject.toml` 暴露稳定命令入口，用 JSON-RPC over stdio/SSE 与客户端解耦，用环境变量和会话文件替代硬编码凭据，并用多层白名单保护危险能力。

## 附录：完整操作示例

### 示例一：新增一个由 MCP 客户端消费的插件能力

1. 在 `plugins/manifests/` 下新建清单，填入 `name`、`version`、`description`。
2. 设置 `interface` 为 `tool` 或其他已注册的 v1 kind。
3. 如需通过能力路由触发执行，加入 `capabilities`。
4. 如需在 REPL 或 SDK 中可观测，补充 `slash_commands`、`subagents` 和 `skills`。
5. 将清单交给现有装载流程；检查 `ManifestLoadReport` 中的 `issues` 是否为零。
6. 如需在 Rust 工具表暴露该能力，在 `builtin.rs` 或相关注册路径中构造工具对象。
7. 如该能力对应仓库内的符号，请保证签名被 `check-capability-claims.py` 可计数引用。
8. 若该能力属于 heavy-weight 外部适配器，改为使用 feature gate 并在注册表中条件 push。
9. 如果是 Python 侧能力，更新 `mcp_server.py` 的 `_TOOLS` 与 `handle_message` 分发。
10. 在 `btpanel-mcp/README.md` 或 `opensquilla.toml` 中记录 MCP 接入方式，并提供 smoke 验证。

```mermaid
flowchart LR
    Plan["需求：新增可被 MCP 消费的能力"] --> Declared["声明 manifest"]
    Declared --> Loaded["装载并产出 ManifestLoadReport"]
    Loaded --> Registered["注册到工具表或插件索引"]
    Registered --> Verified["检查能力与源码引用"]
    Verified --> Exposed["expose 给 MCP client"]
    Exposed --> Smoke["执行 smoke_stdio 或 tools/list 通测"]
```

### 示例二：新增一个插件与扩展点

1. 定义 Rust 侧的新扩展点：
   - 在 `core/src/plugins/mod.rs` 扩展 `Plugin`、`PluginRegistry` 或 slot 模型；
   - 在 `core/src/plugins/manifest.rs` 增加清单字段、权限或枚举值；
   - 在 `core/src/plugins/patch.rs`、`di.rs`、`slot.rs`、`mcp_launch.rs` 补充装载、诊断或启动逻辑。
2. 创建 `plugins/manifests/<your-plugin>.plugin.json`，字段保持一致。
3. 若扩展会改变全局能力声明，请同步更新 `core/src/domain/capabilities.rs` 及 `scripts/check-capability-claims.py` 期望的引用结构。
4. 若扩展使用重型第三方依赖，新增 Cargo feature，并把注册放入 `#[cfg(feature = "...")]` 分支。
5. 构建时显式启用所需 feature，并验证其他工具没有被连带排除。
6. 如新增 Python MCP 工具，同时更新 `mcp_server.py` 工具表、`pyproject.toml` 入口点和 `README.md`。
7. 用 `tools/list` 和一次无害能力调用进行端到端测试，再把 dry-run 切换为真实执行。

**节来源**
- [core/src/plugins/mod.rs:1-200](file://core/src/plugins/mod.rs#L1-L200)
- [core/src/plugins/manifest.rs:1-100](file://core/src/plugins/manifest.rs#L1-L100)
- [core/Cargo.toml:180-200](file://core/Cargo.toml#L180-L200)
- [btpanel-mcp/btpanel_mcp/mcp_server.py:300-480](file://btpanel-mcp/btpanel_mcp/mcp_server.py#L300-L480)
- [btpanel-mcp/README.md:1-40](file://btpanel-mcp/README.md#L1-L40)
- [scripts/check-capability-claims.py:1-100](file://scripts/check-capability-claims.py#L1-L100)