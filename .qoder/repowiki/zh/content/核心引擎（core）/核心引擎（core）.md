# 核心引擎（core）

<cite>
**本文档引用的文件**
- [Cargo.toml](file://core/Cargo.toml)
- [lib.rs](file://core/src/lib.rs)
- [main.rs](file://core/src/main.rs)
- [cli/mod.rs](file://core/src/cli/mod.rs)
- [argv.rs](file://core/src/cli/argv.rs)
- [route.rs](file://core/src/cli/route.rs)
- [program.rs](file://core/src/cli/program.rs)
- [dslash.rs](file://core/src/cli/dslash.rs)
- [output.rs](file://core/src/cli/output.rs)
- [types.rs](file://core/src/types.rs)
- [check-doc-cli-drift.py](file://scripts/check-doc-cli-drift.py)
</cite>

## 目录
1. [简介](#简介)
2. [项目结构](#项目结构)
3. [核心组件](#核心组件)
4. [架构总览](#架构总览)
5. [详细组件分析](#详细组件分析)
6. [依赖关系分析](#依赖关系分析)
7. [性能考量](#性能考量)
8. [故障排查指南](#故障排查指南)
9. [结论](#结论)
10. [附录](#附录)

## 简介

`marguerite-core` 是 Marguerite CLI Workbench 的核心引擎库，提供命令行路由、配置管理、Agent 运行时、模型路由、工具循环、MCP 客户端与统一网关等能力。本仓库的 Rust 侧入口集中在 `core/src/main.rs`，真正的库契约定义在 `core/src/lib.rs`；CLI 子系统则全部收敛于 `core/src/cli/` 下。

本文档面向「从命令行参数到最终产物」的全链路读者：既希望初学者建立心智模型，又为需要新增子命令或修复退出码的开发者提供精确的源码位置。文档以 `cargo metadata` 中的 `core/Cargo.toml` 作为唯一权威版本源（`name = "marguerite-core"`，`version = "0.2.25"`）。

## 项目结构

`core/` 目录按领域划分，`src/` 下的每个子模块对应一个业务面；顶层只有少量门面类型：

```mermaid
graph TB
    subgraph "核心引擎 core/"
        Cargo["Cargo.toml<br/>版本 0.2.25"]
        Lib["lib.rs<br/>模块声明门面"]
        Main["main.rs<br/>进程唯一入口"]
        Types["types.rs<br/>Message 等跨模块契约"]

        subgraph "cli 子模块"
            Mod["cli/mod.rs"]
            Argv["cli/argv.rs"]
            Route["cli/route.rs"]
            Program["cli/program.rs"]
            Dslash["cli/dslash.rs"]
            Output["cli/output.rs"]
        end

        subgraph "上层子系统"
            Gateway["gateway/*"]
            Agent["agent/*"]
            Memory["memory/*"]
            Governance["governance/*"]
            Sidecar["workbench/* + tools/*"]
        end
    end

    Cargo --> Lib
    Main --> Mod
    Mod --> Argv
    Mod --> Route
    Mod --> Program
    Mod --> Dslash
    Mod --> Output
    Program --> Types
    Program --> Gateway
    Program --> Agent
    Program --> Memory
    Program --> Governance
```

**图源**
- [lib.rs:1-161](file://core/src/lib.rs#L1-L161)
- [cli/mod.rs:1-25](file://core/src/cli/mod.rs#L1-L25)
- [Cargo.toml:1-20](file://core/Cargo.toml#L1-L20)

**本节来源**
- [Cargo.toml:1-200](file://core/Cargo.toml#L1-L200)
- [lib.rs:1-161](file://core/src/lib.rs#L1-L161)

## 核心组件

### lib.rs 模块清单与 cargo metadata

`core/Cargo.toml` 是工程元信息的权威来源：包名 `marguerite-core`，版本 `0.2.25`，edition `2021`，描述为 "Marguerite CLI Workbench - Core Engine"。`lib.rs` 则用 `pub mod ...` 把几十个子模块暴露给上游 crate（如桌面端、TUI、server 层）。

可观察到的关键分组包括：`agent`（Agent 运行时/多策略/团队）、`assistant`、`chain`、`cli`、`gateway`、`governance`、`harness`、`intent`、`kb`、`line`、`mcp`、`memory`、`model`、`orchestration`、`persistence`、`pyengine`、`rbac`、`sandbox`、`skills`、`team`、`tools`、`tui`、`types`、`vault`、`vision`、`workbench`、`workflow`、`workspace` 等。

同时 `lib.rs` 中通过 `#[cfg(test)]` 暴露了 `tests::{ dsh_e2e, joint_call, mock_http, team_kernel_e2e, test_serialization }`，使得 `cargo test -p core` 可以直接运行这些单元/联合测试并访问 `pub(crate)` 助手。

### main.rs 的 run_main() 入口与退出码分层

`main()` 是唯一的进程退出点，内部只做一件事：把 `run_main()` 返回的 `Result` 映射成 `ExitCode`——成功返回 0；若错误是 `CliExit`（库层意图），取出其 `code()` 原样转成进程退出码；否则打印 anyhow 错误并以 1 退出。

这带来两个重要性质：

1. **库函数不再 `std::process::exit`**，因此 `handle_direct` 等被单测 / RPC / GUI 复用的函数可以把语义退出码往上传，调用方拿到的是可处理的错误值。
2. **分层退出码不被 anyhow 折成 1**：Usage=2、Auth=3、NotFound=4、Temporary=5、Conflict=9 各自保留含义，脚本可以可靠地区分「用法错误」「认证失败」「资源未找到」「临时失败」「冲突」。

`run_main()` 的执行顺序有严格的设计意图（越靠前的分支越早短路）：

| 步骤 | 行为 | 失败时 |
| --- | --- | --- |
| 1 | `parse_args()` 解析参数 | 早退路径不触发预检写链 |
| 2 | 纯元信息/用法问题（`--version` / `--help` / `usage_errors` / `unknown_flags` / `unknown_subcommand`）→ `Program::new().run()` | 走 Help 输出后 `std::process::exit(0/2)` |
| 3 | 注入 Safe Mode 隔离目录（S10） | 失败 → `exit(2)` |
| 4 | 半隔离告警（漏设 `OPENSQUILLA_STATE_DIR` 时提醒） | 仅 warn |
| 5 | 启动前快照备份/校验（升级防护） | 失败 → `exit(2)` |
| 6 | 恢复信任授予与会话 Backlog | 无失败路径 |
| 7 | 无参 → TUI（WorkbenchApp 或回退 App） | 携带加载失败的 anyhow |
| 8 | 有参 → `Program::new().run()` | 同上 |

**本节来源**
- [main.rs:1-168](file://core/src/main.rs#L1-L168)
- [output.rs:1-181](file://core/src/cli/output.rs#L1-L181)

### CLI 路由层

CLI 子系统由五个文件组成清晰的职责分层：

| 文件 | 职责 | 对外符号 |
| --- | --- | --- |
| `argv.rs` | 自研轻量 argv 解析器 | `Args`、`CliMode`、`SUBCOMMANDS`、`parse_args()` |
| `route.rs` | 路由注册表与匹配 | `RouteTable`、`Route`、`register(name, handler, desc)` |
| `program.rs` | 主程序生命周期、日志、模式分发、`handle_direct()` | `Program`、`CLI_VERSION`、`print_top_help()` |
| `dslash.rs` | 二创斜杠命令（`/modlens` 等 8 条）解析 | `parse_dslash()`、`publish_dslash_event()` 等 |
| `output.rs` | JSON 成功/错误输出契约与退出码 | `print_json_ok`、`print_json_err`、`CliExit`、`ExitCode` |

#### argv.rs —— 自研解析器

`Args` 结构承载所有已识别选项：`mode`、`prompt`、`file`、`pipe`、`sub_args`、`help`、`version`、`json`、`unknown_flags`、`unknown_subcommand`、`usage_errors`、`subcommand_help`、`health`、`port`、`resume`、`continue_last`、`tools`、`agent`、`approve`、`probe`。

`CliMode` 区分三种运行形态：`Interactive`（无参数）、`Direct`（`-p/--prompt`）、`Subcommand(String)`。

`SUBCOMMANDS` 是已注册子命令的权威静态表（含 `doctor`、`model`、`ledger`、`mcp`、`skills`、`session`、`exec`、`deploy`、`serve`、`sandbox`、`subagent`、`team`、`browser`、`mouse`、`chat`、`gateway`、`goal`、`capabilities`、`cache`、`dispatch`、`games`、`export-diagnostics`）。

此外还有两条「透传」旗标清单：`SUBCOMMAND_FLAGS_WITH_VALUE`（如 `--target`、`--bin`、`--service`、`--api-key`、`--model`、`--state`、`--fps` 等）和 `SUBCOMMAND_BOOL_FLAGS`（如 `--dry-run`、`--activate`、`--live`、`--clicks` 等），它们不会被报「未知选项」，而是原样放入 `sub_args` 交给各 handler 自行消费。

#### route.rs —— RouteTable 注册表

`RouteTable` 维护 `Vec<Route>`，`Route` 由 `name`、`handler: fn(&Args, &Config) -> Result<()>`、`description` 组成。`register(name, handler, desc)` 追加条目；`route(args)` 仅在 `CliMode::Subcommand(name)` 时按名称查找，`Interactive` 与 `Direct` 一律返回 `None`（由主程序直接处理）。

`routes()` 暴露完整列表，供 `program.rs` 的 `--help` 与 `check-doc-cli-drift.py` 比对使用。

#### program.rs —— 主程序与分发

`Program::new()` 注册全部子命令及其 handler；`Program::run()` 完成：解析 → 顶层发现（version/help/usage/unknown/unknown-subcommand/subcommand-help）→ 加载配置 → 初始化日志 → 按 `CliMode` 分发。

其中 `handle_direct()` 实现了三段式降级：

1. **调用链优先**（本地模板/技能，无需密钥）——走 `chain::cli::run_direct_chain()`。
2. **离线回显**：未配置 API Key 时用 `Orchestrator::analyze` 给出纯规则编排判定 + 原始输入回显，**不联网、不伪造模型回答**，退出码 0（正常降级路径）。
3. **真实模型**：配置了密钥才进入 `AgentRuntime`，配合 `--resume` / `--continue` / `--tools` 复用 `run_single_shot()`。

#### dslash.rs —— 斜杠命令解析

解析器覆盖 FR-A2 的 8 条 DSH 专用命令：`/modlens`、`/usage`、`/pet`、`/games`、`/market`、`/router`、`/sidebar`、`/schedule`。`parse_dslash` 是独立纯函数，便于离线单测；事件 envelope 统一走 `EventType::Status` + `kind = "slash.command"`，负载包含 `{ name, kind, args }`，避免为 8 条命令分别扩展 `EventType` enum。

#### output.rs —— JSON 契约

成功输出固定为 `{"ok":true,"data":...,"meta":{"schema_version":"1.0","cli":"marguerite"}}`；错误输出到 stderr，结构为 `{"ok":false,"error":{"code","message","hint","retryable"},"meta":{}}`。`PrintJsonOkWithMeta` 允许调用方在不改变契约的前提下向 `meta` 合并额外字段。

**本节来源**
- [cli/argv.rs:1-200](file://core/src/cli/argv.rs#L1-L200)
- [cli/route.rs:1-144](file://core/src/cli/route.rs#L1-L144)
- [cli/program.rs:1-240](file://core/src/cli/program.rs#L1-L240)
- [cli/dslash.rs:1-200](file://core/src/cli/dslash.rs#L1-L200)
- [cli/output.rs:1-181](file://core/src/cli/output.rs#L1-L181)
- [cli/mod.rs:1-25](file://core/src/cli/mod.rs#L1-L25)

## 架构总览

下图展示从命令行参数到最终产物的端到端调用链，以及四种入口角色（tug_workbench、direct、subcommand、chat_goal_session）的选择决策。

```mermaid
flowchart TD
    A["命令行 argv"] --> B["parse_args()<br/>argv.rs"]
    B --> C{"模式判断"}
    C -->|无参数| D["tug_workbench<br/>WorkbenchApp.run()"]
    C -->|-p / -f / --pipe| E["direct<br/>Program.handle_direct()"]
    C -->|子命令名| F["subcommand<br/>RouteTable.route(name)"]
    C -->|--resume/--continue| G["chat_goal_session<br/>repl.run_single_shot()"]
    E --> H["调用链 chain::cli::run_direct_chain"]
    E --> I["needs_offline_echo?"]
    I -->|否| J["AgentRuntime.process_input / run_single_shot"]
    I -->|是| K["离线回显 Orchestrator::analyze<br/>退出码 0"]
    H --> L{"JSON? --json"}
    J --> L
    K --> L
    G --> M["Gateway / Agent / Memory / Governance"]
    F --> N["各子命令 handler"]
    N --> O["print_json_ok / print_json_err"]
    L --> O
    O --> P["ExitCode: 0/2/3/4/5/9"]
```

**图源**
- [main.rs:1-168](file://core/src/main.rs#L1-L168)
- [program.rs:1-545](file://core/src/cli/program.rs#L1-L545)
- [route.rs:1-144](file://core/src/cli/route.rs#L1-L144)
- [output.rs:1-181](file://core/src/cli/output.rs#L1-L181)

## 详细组件分析

### 组件一：命令行入口与主循环（main.rs + cli/program.rs）

`main()` 只负责退出码归约；真正的主循环在 `run_main()`：先做纯元信息与用法检查，再注入 Safe Mode 隔离、执行升级前快照校验、恢复信任与会话 backlog，最后根据参数数量决定 TUI 还是 `Program::run()`。

`Program::run()` 内部另有 7 处 `std::process::exit`（`--version`、`--help`、usage 错误、未知参数、未知子命令、子命令帮助、路由为空），这些只在二进制入口语义下成立；库内一律应改走返回 `Result<_, CliExit>` 的 handler，让调用方自己决定退出码。

**本节来源**
- [main.rs:1-168](file://core/src/main.rs#L1-L168)
- [program.rs:1-240](file://core/src/cli/program.rs#L1-L240)

### 组件二：argv 解析器（cli/argv.rs）

解析器的设计要点：

- **模式判定**：先看 `-p/--prompt` 决定 `Direct`，再看首词是否在 `SUBCOMMANDS` 里决定 `Subcommand`，否则 `Interactive`。
- **未知项分离**：`unknown_flags`（以 `-` 开头但未被识别）、`unknown_subcommand`（非 `-` 开头、不在 `SUBCOMMANDS` 中的裸词）、`usage_errors`（缺值或非法值）三分开，调用方可给出更准确的用法错误提示。
- **透传策略**：`SUBCOMMAND_FLAGS_WITH_VALUE` 与 `SUBCOMMAND_BOOL_FLAGS` 中的选项一律不进未知项，交由 handler 自行消费（例如 `mcp list --endpoint`、`model tier --effort deep`、`mouse cluster --owners ... --seconds --fps --cols --rows`）。

**本节来源**
- [argv.rs:1-200](file://core/src/cli/argv.rs#L1-L200)

### 组件三：RouteTable 注册表（cli/route.rs）

`RouteTable` 实现最朴素的线性查找 `iter().find(...)`，时间复杂度 O(n)，对于 ~25 个路由完全可接受；`register` 追加条目，`route` 仅在 `Subcommand` 模式下工作。单元测试覆盖了 register+route、未命中、Interactive 返回 None、Direct 返回 None 四条分支。

**本节来源**
- [route.rs:1-144](file://core/src/cli/route.rs#L1-L144)

### 组件四：四类入口角色的选择逻辑

| 入口角色 | 触发条件 | 关键函数 | 典型产物 |
| --- | --- | --- | --- |
| `tug_workbench` | `args.len() == 1`（无参）或 TUI 分支 | `load_tui_config()` → `WorkbenchApp::from_config()` | 交互式工作台 |
| `direct` | `CliMode::Direct`（`-p/--prompt`） | `Program::handle_direct()` | 单指令回复或离线回显 |
| `subcommand` | 首词 ∈ `SUBCOMMANDS` | `RouteTable.route()` → 各 handler | 各类 CLI 输出 |
| `chat_goal_session` | `--resume` / `--continue`（`repl.open_session` + `run_single_shot`） | `repl.run_single_shot()` | 会话续聊、流式 REPL |

**本节来源**
- [main.rs:120-168](file://core/src/main.rs#L120-L168)
- [program.rs:200-240](file://core/src/cli/program.rs#L200-L240)
- [program.rs:240-545](file://core/src/cli/program.rs#L240-L545)

### 组件五：公共共享类型（core/src/types.rs）

`types.rs` 集中定义跨模块共享的契约，用于打破循环依赖。当前暴露的最关键类型是 `Message` 枚举，包含四种变体：

- `User { content, timestamp }`
- `Assistant { content, timestamp, thinking: Option<String> }`
- `System { content, timestamp }`
- `Tool { name, input, output, timestamp, elapsed_ms: Option<u64> }`

其中 `elapsed_ms` 字段标记了 P2-10/T14 的改进：仅当能精确归因单次调用时才记录毫秒耗时，批量或多路并行保持 `None`（宁可诚实显示缺失也不伪造数字）。

`Message` 还提供两个便捷方法：`timestamp()` 取任一变体的时间戳，`role()` 返回 `"user"` / `"assistant"` / `"system"` / `"tool"` 角色字符串。

`TeamMember` 位于 `agent/team.rs`，描述团队中的成员：`role`（聚合标签与事件）、`system_prompt`（系统人设提示）、以及具体子任务描述。它由 Agent 团队编排代码使用。

`AgentEvent` 位于 `agent/stream_loop.rs`，表示流式循环中的事件：`StepStart { round }`、`TextDelta { text }`（收到即转发，无缓冲）、思考链增量（与正文分离以避免污染输出）等。

**本节来源**
- [types.rs:1-118](file://core/src/types.rs#L1-L118)
- [agent/team.rs:25-30](file://core/src/agent/team.rs#L25-L30)
- [agent/stream_loop.rs:93-98](file://core/src/agent/stream_loop.rs#L93-L98)

### 组件六：与 Gateway、Agent、Memory、Governance、Sidecar 的集成

从 `cli/program.rs` 的导入可见 CLI 与各子系统的确切耦合点：

| 子系统 | 集成方式 | 主要用途 |
| --- | --- | --- |
| Gateway | `crate::gateway::GatewayState`、`DEFAULT_PORT`、`serve/acp::*` | 启动 ACP 监听、统一 Web 控制台、会话 RPC |
| Agent | `crate::agent::runtime::AgentRuntime`、`orchestration::EngineInvoker/Orchestrator` | 单指令真实模型执行、工具回路、流程编排 |
| Memory | `crate::memory::EmbeddingProvider`（`configure`）、`recall::KbBackedMemory` | 嵌入后端初始化、知识库记忆 |
| Governance | `crate::governance::*`（通过 `guard`） | 信任授予持久化恢复、权限审批 |
| Sidecar | `automation/task_queue::restore_global()`、`deploy::ssh/SshDeployer`、`desktop_automation` | 队列任务恢复、SSH/宝塔一键部署、桌面自动化 |

**本节来源**
- [program.rs:1-120](file://core/src/cli/program.rs#L1-L120)
- [main.rs:1-168](file://core/src/main.rs#L1-L168)

### 组件七：从命令行到产物的端到端示例

以 `echo "你好" | marguerite --pipe` 为例，端到端流程如下：

```mermaid
sequenceDiagram
    participant User as "用户 shell"
    participant Main as "main()"
    participant Run as "run_main()"
    participant Parse as "argv::parse_args()"
    participant Prog as "Program::new().run()"
    participant Direct as "Program::handle_direct()"
    participant Chain as "chain::cli::run_direct_chain()"
    participant Out as "output.rs"

    User->>Main: echo "你好" | marguerite --pipe
    Main->>Run: run_main()
    Run->>Parse: parse_args()
    Parse-->>Run: Args { pipe=true }
    Run->>Prog: Program::new().run()
    Prog->>Direct: handle_direct(&args)
    Direct->>Chain: run_direct_chain(config, prompt, file?)
    Chain-->>Direct: chain_output?
    alt 调用链命中
      Direct->>Out: print_json_ok_with_meta({ response })
    else 未命中且无密钥
      Direct->>Out: 离线回显（退出码 0）
    else 配置了密钥
      Direct->>Out: 真实模型结果
    end
    Out-->>Main: ExitCode
    Main-->>User: 进程退出码 0/2/3/4/5/9
```

**图源**
- [main.rs:25-168](file://core/src/main.rs#L25-L168)
- [program.rs:200-545](file://core/src/cli/program.rs#L200-L545)
- [output.rs:1-181](file://core/src/cli/output.rs#L1-L181)

## 依赖关系分析

```mermaid
graph LR
    Argv["argv.rs"] --> Main["main.rs"]
    Route["route.rs"] --> Program["program.rs"]
    Output["output.rs"] --> Main
    Output --> Program
    Program --> Argv
    Program --> Route
    Program --> Output
    Program --> Types["types.rs"]
    Program --> Runtime["agent/runtime.rs"]
    Program --> Gateway["gateway/*"]
    Program --> Memory["memory/*"]
    Program --> Governance["governance/*"]
    Program --> Automation["automation/*"]
    Program --> Tools["tools/*"]
    Program --> Persistence["persistence/*"]
```

**图源**
- [program.rs:1-120](file://core/src/cli/program.rs#L1-L120)
- [cli/mod.rs:1-25](file://core/src/cli/mod.rs#L1-L25)

### 循环依赖风险

- `types.rs` 被 `cli/program.rs` 引入，但 `types.rs` 本身不反向引入任何 cli 模块，因此是安全的下沉契约层。
- `cli/mod.rs` 用 `pub use` 重新导出 `argv`、`dslash`、`output`、`program`、`route`，下游通过单一入口获取所有 CLI 符号。
- `agent/team.rs` 与 `agent/stream_loop.rs` 定义的 `TeamMember`、`AgentEvent` 被多个上层模块消费（`gateway::team.rs`、`workbench/state.rs`、`harness/registry.rs` 等），属于跨模块协作的关键契约。

**本节来源**
- [cli/mod.rs:1-25](file://core/src/cli/mod.rs#L1-L25)
- [types.rs:1-118](file://core/src/types.rs#L1-L118)

## 性能考量

`run_main()` 中的几个分支刻意做了性能优化：

1. **跳过启动快照的白名单**：只读命令（mouse、gateway/serve --health、doctor、model list 等查询）不调用 `startup_preflight()`，实测可省约 40 秒（274MB 全量快照导致写入命令耗时拉长，而 `--version` 仅 0.8 秒）。
2. **日志初始化延迟**：`init_logging()` 只在 `Program::run()` 确认需要时才 `try_init`，避免不必要开销。
3. **流式事件不缓冲**：`AgentEvent::TextDelta` 收到即转发，不做中间缓冲，降低内存峰值。
4. **测量预算替代零值**：`measured_budget()` / `measured_ratio()` 从 usage 台账读取实际剩余比例，避免因 `SessionState.budget.tokens_used/usd_used` 恒 0 而显示「剩余 100%」假读数。

**本节来源**
- [main.rs:60-120](file://core/src/main.rs#L60-L120)
- [program.rs:460-520](file://core/src/cli/program.rs#L460-L520)

## 故障排查指南

### 为什么新增子命令必须同步三份清单

新增一个子命令时，若只改了一处，CI 会静默放行一份过期文档，形成「表面绿色、实际漂移」的假象。`scripts/check-doc-cli-drift.py` 正是为此建立的三重防线：

| 层级 | 检查内容 | 失败后果 |
| --- | --- | --- |
| Tier 0 | `argv.rs::SUBCOMMANDS` 与 `program.rs::register(...)` 集合一致；文档中 `权威子命令表（N 个` / `当前 **N 个路由**` 与注册数一致；`### 权威子命令表` 表格行列齐平 | FAIL |
| Tier 1 | 每个文档中出现的 `marguerite <sub>` 都必须是已注册路由 | FAIL |
| Tier 2 | 对动词派发型子命令（如 `mcp`），其 `handler` body 内的字符串字面量必须覆盖文档列出的 `marguerite <sub> <verb>` | FAIL |

该脚本会扫描 `ROOT_DOC_FILES`（`PRODUCT.md`、`architecture.md`、`cli-reference.md`、`commands-and-modes-reference.md`、`development.md`、`goal.md`、`heavy-runtime-guide.md`、`mcp.md`、`memory.md`、`ollama-local-models-e2e.md`、`overview.md`、`skills.md`）以及 `docs/agents/*.md`、`docs/teams/*.md` 这类再次声明 CLI 契约的文档。

历史教训：2026-11 的复盘指出旧版 glob 只扫描 `docs/*.md`，漏掉了 `docs/agents/`（恰好是第二张路由表的所在地），于是 `docs/architecture.md` 宣称 19 个子命令而 `docs/agents/03-invariants.md` 宣称 20 个（后者知道 `export-diagnostics`），没有任何 gate 能看到矛盾——因此改为「未分类子目录一律报错而非静默跳过」。

**本节来源**
- [check-doc-cli-drift.py:1-120](file://scripts/check-doc-cli-drift.py#L1-L120)

### 退出码混乱

如果终端看到退出码全是 1，说明某个分支走了 `anyhow!` 而不是 `CliExit`。常见定位点：

| 现象 | 期望退出码 | 定位位置 |
| --- | --- | --- |
| 参数写错 / 未知子命令 / 缺必选参数 | 2（Usage） | `Program::run()` 顶部 + `exit_usage()` |
| API Key 缺失或无效 | 3（Auth） | `is_auth_failure()` + `AUTH_FAILURE_MESSAGE` |
| `--resume` id 打错 / 资源不存在 | 4（NotFound） | `exit_resume_error()` |
| 网络抖动 / 限流 / 服务端错误 | 5（Temporary） | `handle_direct()` 错误分支 |
| 并发 / 状态不一致 | 9（Conflict） | `ExitCode::Conflict` |

**本节来源**
- [output.rs:1-181](file://core/src/cli/output.rs#L1-L181)
- [program.rs:240-545](file://core/src/cli/program.rs#L240-L545)

### JSON 契约破坏

若下游解析报错，通常是因为 `meta` 被写成了标量/数组。`meta_with()` 明确保护了这一边界：只有 `Value::Object` 才会被合并键，其它情况静忽略（空对象 = 没有额外字段），绝不让 `meta` 变成非对象。现有行为允许调用方覆盖契约字段（后写覆盖），已在注释中显式记录以防止他人「顺手加保护」。

**本节来源**
- [output.rs:100-160](file://core/src/cli/output.rs#L100-L160)

## 结论

`core` 模块通过清晰的三层结构承担了整个工程的骨架作用：**`lib.rs` 做模块门面与契约发布，`main.rs` 守住唯一的进程退出边界，`cli/` 实现自研的轻量级参数解析、路由注册与 JSON 输出契约**。`argv.rs` 中的 `SUBCOMMANDS` 与 `program.rs` 中的 `register(...)` 构成一对不可分割的配对契约，`check-doc-cli-drift.py` 用三层扫描将其固化进 CI。理解这套「解析 → 路由 → 执行 → 产出」的流水线，就是理解 Marguerite 核心引擎的第一步。

## 附录

### 版本与构建元信息速查

| 项目 | 取值 | 来源 |
| --- | --- | --- |
| 包名 | `marguerite-core` | `core/Cargo.toml` |
| 版本 | `0.2.25` | `core/Cargo.toml` |
| 编辑期 | `2021` | `core/Cargo.toml` |
| 描述 | "Marguerite CLI Workbench - Core Engine" | `core/Cargo.toml` |
| JSON 协议 schema | `schema_version` = `1.0` | `core/src/cli/output.rs` |
| CLI 标识 | `cli` = `marguerite` | `core/src/cli/output.rs` |

### 关键源码路径索引

| 关注点 | 路径 |
| --- | --- |
| 库模块门面 | `core/src/lib.rs` |
| 进程入口 | `core/src/main.rs` |
| 参数解析 | `core/src/cli/argv.rs` |
| 路由注册表 | `core/src/cli/route.rs` |
| 主程序与分发 | `core/src/cli/program.rs` |
| 斜杠命令 | `core/src/cli/dslash.rs` |
| JSON 输出契约 | `core/src/cli/output.rs` |
| 共享类型 | `core/src/types.rs` |
| CLI 漂移检查 | `scripts/check-doc-cli-drift.py` |