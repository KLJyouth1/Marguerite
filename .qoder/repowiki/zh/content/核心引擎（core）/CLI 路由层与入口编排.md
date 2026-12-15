# CLI 路由层与入口编排

<cite>
**本文档引用的文件**
- [argv.rs](file://core/src/cli/argv.rs)
- [route.rs](file://core/src/cli/route.rs)
- [program.rs](file://core/src/cli/program.rs)
- [dslash.rs](file://core/src/cli/dslash.rs)
- [output.rs](file://core/src/cli/output.rs)
- [repl.rs](file://core/src/cli/repl.rs)
- [pipe_input.rs](file://core/src/cli/pipe_input.rs)
- [main.rs](file://core/src/main.rs)
- [mod.rs](file://core/src/cli/mod.rs)
- [Cargo.toml](file://core/Cargo.toml)
- [root Cargo.toml](file://Cargo.toml)
- [check-doc-cli-drift.py](file://scripts/check-doc-cli-drift.py)
</cite>

## 目录
1. [简介](#简介)
2. [项目结构](#项目结构)
3. [核心组件](#核心组件)
4. [架构总览](#架构总览)
5. [详细组件分析](#详细组件分析)
6. [依赖分析](#依赖分析)
7. [性能考量](#性能考量)
8. [故障排查清单](#故障排查清单)
9. [结论](#结论)

## 简介
本节面向 `marguerite` CLI 的“命令入口 → 参数解析 → 路由分发 → 处理器 → 输出”整条链路。核心目标是讲清：命令行如何被解析成 `Args`、如何按模式分派到 `Program::run()` 的四条分支、子命令注册契约如何约束代码与文档一致性，以及 JSON 输出与退出码分层协议。所有说明均以源码注释与实现为准。

## 项目结构
CLI 相关源码集中在 `core/src/cli/` 下，顶层 `core/src/main.rs` 是唯一的进程入口，`core/Cargo.toml` 声明 crate 元数据。模块关系如下。

```mermaid
graph TB
    A["core/src/main.rs"] --> B["core/src/cli/mod.rs"]
    B --> C["argv.rs"]
    B --> D["route.rs"]
    B --> E["program.rs"]
    B --> F["dslash.rs"]
    B --> G["output.rs"]
    B --> H["repl.rs"]
    B --> I["pipe_input.rs"]
    J["core/Cargo.toml"] -.crate name/version.-> E
    K["root Cargo.toml"] -.workspace members.-> J
```

**图表来源**
- [mod.rs:1-25](file://core/src/cli/mod.rs#L1-L25)
- [main.rs:1-168](file://core/src/main.rs#L1-L168)
- [program.rs:1-100](file://core/src/cli/program.rs#L1-L100)
- [cargo-core:1-10](file://core/Cargo.toml#L1-L10)
- [cargo-root:1-5](file://Cargo.toml#L1-L5)

**章节来源**
- [mod.rs:1-25](file://core/src/cli/mod.rs#L1-L25)
- [main.rs:1-168](file://core/src/main.rs#L1-L168)

## 核心组件
- `parse_args()` / `Args` / `CliMode`：自研轻量参数解析器，输出统一结构并记录未知选项与用法错误。
- `RouteTable` + `register(name, handler, description)`：纯函数式命令表，`Interactive`/`Direct` 不走路由表。
- `Program::new()` / `run()`：加载配置 → 初始化日志 → 模式分派（交互 TUI / 单指令 / 子命令 / --goal 会话）。
- `parse_dslash()`：DSH 八类斜杠命令的词法切分与载荷归一化。
- `print_json_ok` / `print_json_err` / `ExitCode` / `CliExit`：机器可读输出契约与分层退出码。
- `ReplStore` / `read_stdin_pipe()`：交互式 REPL 与有界管道输入模型。

**章节来源**
- [argv.rs:1-200](file://core/src/cli/argv.rs#L1-L200)
- [route.rs:1-144](file://core/src/cli/route.rs#L1-L144)
- [program.rs:1-545](file://core/src/cli/program.rs#L1-L545)
- [dslash.rs:1-260](file://core/src/cli/dslash.rs#L1-L260)
- [output.rs:1-181](file://core/src/cli/output.rs#L1-L181)
- [repl.rs:1-160](file://core/src/cli/repl.rs#L1-L160)
- [pipe_input.rs:1-200](file://core/src/cli/pipe_input.rs#L1-L200)

## 架构总览
从 Shell 到结构化 JSON 的端到端调用链。

```mermaid
sequenceDiagram
    participant Shell as "Shell"
    participant Main as "core/src/main.rs<br/>run_main()"
    participant Parse as "argv.rs<br/>parse_args()"
    participant Prog as "program.rs<br/>Program::run()"
    participant Route as "route.rs<br/>RouteTable::route()"
    participant Hand as "各 *handler"
    participant Out as "output.rs<br/>print_json_ok / print_json_err"

    Shell->>Main: marguerite -p "指令"
    Main->>Parse: 提前做 --help/--version/unknown 等早退检查
    Parse-->>Main: Args(mode=Direct, prompt)
    Main->>Prog: Program::new().run()
    Prog->>Prog: 加载 Config + init_logging()
    Prog->>Route: 仅 CliMode::Subcommand 进入路由表
    Route-->>Prog: None（Direct 不匹配）
    Prog->>Hand: handle_direct(args)
    Hand->>Out: print_json_ok(data) 或 print_json_err(code,message,...)
    Out-->>Shell: stdout/stderr 结构化信封
    Main->>Main: downcast CliExit 映射为 ExitCode
```

**图表来源**
- [main.rs:20-50](file://core/src/main.rs#L20-L50)
- [argv.rs:200-260](file://core/src/cli/argv.rs#L200-L260)
- [program.rs:160-260](file://core/src/cli/program.rs#L160-L260)
- [route.rs:60-95](file://core/src/cli/route.rs#L60-L95)
- [output.rs:85-181](file://core/src/cli/output.rs#L85-L181)

## 详细组件分析

### 1. argv.rs —— 自研参数解析器
- **已识别顶层选项**：`-h/--help`、`-V/--version`、`--json`、`--output-format json`、`--safe`（登记为已知、不入 `Args`）、`-p/--prompt <指令>`、`-f/--file <路径>`、`--pipe`、`--probe/--deep`、`--agent <id>`、`--approve <ask|auto|never>`、`--resume <id>`、`--continue/-c`、`--tools/-t`、`--port <n>`、`--health`。
- **`--pipe` 的 mode 提升契约**：`--pipe` 独立出现时，若 `mode == Interactive` 则提升到 `Direct`；但子命令优先，`session list --pipe` 由子命令分支接管。这是修复 P0-F（`--pipe` 永不返回）的关键改动。
- **子命令词法规则**：当 `raw[i]` 命中 `SUBCOMMANDS` 集合时，把 `mode` 设为 `CliMode::Subcommand(name)`，之后收集 `sub_args`，遇到 `-h/--help` 置 `subcommand_help = true`，遇到 `-` 开头且不在透传白名单中的项即停止收集，交由顶层 `unknown_flags` 处理。
- **子命令后置旗标白名单**：`SUBCOMMAND_FLAGS_WITH_VALUE`（如 `--target`、`--api-key`、`--effort`、`--state`、`--owners` 等）原样透传到 `sub_args`，带值的还带上紧随裸词；`SUBCOMMAND_BOOL_FLAGS`（如 `--dry-run`、`--activate`、`--live`、`--clicks`）同样透传。这样 `model tier --effort deep`、`mouse --live --clicks` 等不会在 argv 层报“未知选项”。
- **未知子命令**：未在 `SUBCOMMANDS` 中、也不以 `-` 开头的裸词写入 `unknown_subcommand`；`unknown_flags` 用于未识别的 `-` 前缀项；`usage_errors` 集中记录缺值/非法值，供 `run()` 汇总打印后 exit(2)。

**章节来源**
- [argv.rs:1-200](file://core/src/cli/argv.rs#L1-L200)
- [argv.rs:200-493](file://core/src/cli/argv.rs#L200-L493)

### 2. route.rs —— RouteTable 注册契约
- **`Route`**：含 `name`、`handler fn(&Args,&Config)->Result<()>`、`description` 三个静态字段。
- **`RouteTable::register(name, handler, description)`**：把条目追加到 `routes` 向量；默认构造为空表。
- **`RouteTable::route(args)` 的分发规则**：
  - `CliMode::Subcommand(name)`：顺序扫描 `routes`，命中则返回引用；
  - `CliMode::Interactive | Direct`：**恒返回 `None`**，表示不由路由表处理，交给 `Program` 直接走 `handle_direct()`。
- **测试覆盖**：注册+匹配成功、未知子命令返回 None、Interactive/Direct 返回 None。

```mermaid
classDiagram
    class RouteTable {
        -routes: Vec~Route~
        +new() RouteTable
        +register(name, handler, description) void
        +route(args) Option<&Route>
        +routes() &[Route]
    }
    class Route {
        +name: &str
        +handler: fn(&Args,&Config) -> Result<()>
        +description: &str
    }
    RouteTable --> Route : "持有多条"
```

**图表来源**
- [route.rs:12-60](file://core/src/cli/route.rs#L12-L60)
- [route.rs:60-144](file://core/src/cli/route.rs#L60-L144)

**章节来源**
- [route.rs:1-144](file://core/src/cli/route.rs#L1-L144)

### 3. program.rs —— Program::new / run 四路分发
- **`Program::new()` 注册清单**：`doctor`、`model`、`ledger`、`mcp`、`skills`、`session`、`exec`、`sandbox`、`subagent`、`team`、`mouse`、`browser`、`deploy`、`serve`、`chat`、`gateway`、`goal`、`capabilities`、`cache`、`dispatch`、`games`、`export-diagnostics`。名称必须与 `SUBCOMMANDS` 严格同步。
- **`Program::run()` 完整生命周期**：
  1. 解析参数；
  2. 顶层早退：`--version`（exit 0）、`--help`（exit 0）、`usage_errors`（exit 2）、`unknown_flags`（exit 2）、`unknown_subcommand`（exit 2）、子命令级 `--help`（存在帮助 exit 0，否则 exit 2）；
  3. 加载配置：`Config::load()` + `apply_effective_model()`，统一注入嵌入后端；
  4. `init_logging()`（stderr，默认 warn）；
  5. 按 `args.mode` 分派：
     - `Interactive`：非 legacy UI → `WorkbenchApp`；`MARGUERITE_LEGACY_UI=1` → 旧版 `App`；
     - `Direct`：`handle_direct(&args)`；
     - `Subcommand(name)`：`route_table.route()` 命中则调用 handler，未命中打印可用子命令后 exit(2)。

- **`handle_direct()` 三段式降级**：
  1. **调用链优先**：`chain::cli::run_direct_chain(...)`，本地模板/技能可离线完成；
  2. **离线回显**：`needs_offline_echo`（模型密钥为空）→ 纯规则编排 + 原始输入回显，**退出码 0**；
  3. **真实模型**：构造 `AgentRuntime`，`--tools` 时启动 `ApprovalHost`，再调用 `run_single_shot` 或 `runtime.process_input`；
  - 失败分类：`AUTH_FAILED` → `ExitCode::Auth`(3)；`ResumeError` → 退出码 4；其它错误 → `ExitCode::Temporary`(5)。
  - JSON 成功输出用 `print_json_ok_with_meta({response}, meta{session_id,resumed})`，文本模式直接 `println!`。

- **`--goal / 交互式会话` 语义**：由 `CliMode` 上的 `Subcommand("goal")` 及 `chat` 分支承载；`--resume`/`--continue` 通过 `open_session(...)` 恢复历史，`run_single_shot` 复用同一落盘逻辑。

```mermaid
flowchart TD
    Start(["Program::run()"]) --> Early["--version/--help/usage/unknown?"]
    Early -->|是| ExitEarly["exit 0 或 exit 2"]
    Early -->|否| LoadCfg["加载 Config + apply_effective_model"]
    LoadCfg --> Log["init_logging()"]
    Log --> Mode{"mode"}
    Mode -->|Interactive| Tui["TUI WorkbenchApp/App"]
    Mode -->|Direct| Direct["handle_direct()"]
    Mode -->|Subcommand(name)| Rt["RouteTable::route()"]
    Rt -->|Some| CallHandler["调用对应 *handler"]
    Rt -->|None| Unknown["打印可用子命令; exit 2"]
    Direct --> Chain{"chain::run_direct_chain?"}
    Chain -->|是| OutJsonOk["print_json_ok_with_meta"]
    Chain -->|否| Offline{"needs_offline_echo?"}
    Offline -->|是| Echo["纯规则回显; 退出 0"]
    Offline -->|否| Run["AgentRuntime / run_single_shot"]
    Run --> Done(["Ok(()) 或 CliExit"])
```

**图表来源**
- [program.rs:100-260](file://core/src/cli/program.rs#L100-L260)
- [program.rs:260-545](file://core/src/cli/program.rs#L260-L545)
- [route.rs:60-95](file://core/src/cli/route.rs#L60-L95)

**章节来源**
- [program.rs:1-545](file://core/src/cli/program.rs#L1-L545)

### 4. dslash.rs —— 斜杠命令词法切分与参数提取
- **八类 DSH 命令**：`modlens`、`usage`、`pet`、`games`、`market`、`router`、`sidebar`、`schedule`，通过 `DshSlashKind` 枚举表达。
- **`parse_dslash(input)` 流程**：
  1. 去除首尾空白取第一个 token；不以 `/` 开头 → `NotDsh`；
  2. 去掉 `/` 前缀，对照名表匹配 `kind`，否则 `NotDsh`；
  3. 剩余 token 全部收集为 `args`；
  4. 按 `kind` 调用专用解析器（`parse_modlens`/`parse_usage`/`parse_pet`/`parse_games`/...），把具体参数装入对应 `Payload` 枚举（`ModlensMode`、`GamesCmd`、`RouterMode` 等）；
  5. 组装 `DshSlashCommand { kind, payload, raw }`。
- **错误类型**：`SlashParseError::{NotDsh, MissingArg(String), InvalidSubcommand(String,String), InvalidArg(String)}`。
- **上层桥接**：`topic()` 生成 `slash.<kind>` 主题；`publish_dslash_event()` 经 `EventBus` 派发事件 envelope。
- **转义规则**：`parse_dslash` 本身不做业务转义，仅在失败时返回 `NotDsh`，由上层（REPL / TUI workbench）继续走原有分支，从而对 `/exit`、`/help` 等非 DSH 命令保持向后兼容。

```mermaid
flowchart LR
    In["/marguerite args ..."] --> Trim["trim + split_whitespace()"]
    Trim --> HasSlash{"首 token 以 '/' 开头?"}
    HasSlash -->|否| NotDsh["SlashParseError::NotDsh"]
    HasSlash -->|是| Match{"匹配 DshSlashKind"}
    Match -->|否| NotDsh
    Match -->|是| Collect["收集剩余 tokens 为 args"]
    Collect --> Dispatch{"按 kind 分发"}
    Dispatch --> Payload["装入 DshSlashPayload"]
    Payload --> Cmd["DshSlashCommand{kind,payload,raw}"]
```

**图表来源**
- [dslash.rs:1-260](file://core/src/cli/dslash.rs#L1-L260)

**章节来源**
- [dslash.rs:1-260](file://core/src/cli/dslash.rs#L1-L260)

### 5. output.rs —— JSON 成功/错误契约与分层退出码
- **`ExitCode` 分层**：`Success=0`、`Usage=2`、`Auth=3`、`NotFound=4`、`Temporary=5`、`Conflict=9`；`code()` 给出 i32 原始值。
- **`CliExit`**：库层的“退出意图”，禁止在库层调 `std::process::exit`；由 `main` `downcast` 后决定真正退出码。支持携带字面 `raw(i32)` 用于 `exec`/`sandbox`/`dispatch` 透传。
- **JSON 成功契约**：`print_json_ok(data)` 产出 `{ok:true, data, meta:{schema_version:"1.0", cli:"marguerite"}}`；`print_json_ok_with_meta(data, extra)` 把 `extra`（必须为 object）合并进 `meta`，避免下游因 `meta` 非对象而静默崩溃。
- **JSON 错误契约**：`print_json_err(code, message, hint, retryable)` 写到 **stderr**，形如 `{ok:false, error:{code,message,hibnt,retryable}, meta:{...}}`。
- **`meta_with(extra)` 行为**：固定字段 `schema_version`、`cli` 先插入；`extra` 为非 object 时**整体忽略**（宁可少给，也让 `meta` 仍为对象）；允许调用方覆盖契约字段（`schema_version` 可被重写，作为既有行为记录）。

```mermaid
flowchart TD
    Ok["print_json_ok(data)"] --> OKPayload['{"ok":true,"data":...,"meta":{"schema_version":"1.0","cli":"marguerite"}}']
    Meta["print_json_ok_with_meta(data, extra)"] --> META["extra 是 Object?"]
    META -->|是| Merge["合并额外键"]
    META -->|否| Keep["保留仅契约字段"]
    Err["print_json_err(code,message,flag,hint)"] --> ErrPayload['stdout 无; stderr {"ok":false,"error":{...},"meta":{...}}']
```

**图表来源**
- [output.rs:1-181](file://core/src/cli/output.rs#L1-L181)

**章节来源**
- [output.rs:1-181](file://core/src/cli/output.rs#L1-L181)

### 6. repl.rs 与 pipe_input.rs —— REPL 与管道读取模型
- **`stream_assistant(rx, print)`**：消费 `StreamReceiver`，逐块拼接到完整文本；`print=false` 时静默累积（供 `--json` 单发），遇到错误块写 stderr 并中止，返回已累积文本。
- **`ReplStore`**：封装会话持久化。`open()` 使用默认 DB 路径并与 `session` 子命令同源；`open_strict()` 要求指定会话**必须真实存在**，失败抛 `ResumeError`，防止单发模式下“静默新建会话”。数据库不可用、恢复失败时退化内存模式并在首次提示，保证对话可用。
- **`read_stdin_pipe()`**：TTY 环境提示结束方式，仅受 `TOTAL_CAP_SECS` 兜底；非 TTY 使用空闲超时（默认 5s，`MARGUERITE_PIPE_TIMEOUT_SECS` 可覆盖）+ 总时长兜底。底层 `read_bounded` 使用独立线程泵读并通过 channel 上报 `Chunk/Eof/Failed`，主线程按 `idle`/`total` 收敛；结果带 `eof_seen`/`timed_out`，调用方决定“空输入报错”还是“已有内容继续”。

```mermaid
sequenceDiagram
    participant D as "handle_direct"
    participant P as "pipe_input::read_stdin_pipe"
    participant R as "read_bounded"
    participant T as "pump 线程"
    D->>P: read_stdin_pipe()
    P->>R: read_bounded(reader, idle, total)
    R->>T: spawn pump(reader, tx)
    loop 循环 recv_timeout
        T-->>R: Chunk / Eof / Failed
        R-->>D: BoundedRead{text,eof_seen,timed_out}
    end
    D->>D: is_empty_timeout() ? 用法错误 : trim()
```

**图表来源**
- [repl.rs:1-160](file://core/src/cli/repl.rs#L1-L160)
- [pipe_input.rs:1-200](file://core/src/cli/pipe_input.rs#L1-L200)

**章节来源**
- [repl.rs:1-160](file://core/src/cli/repl.rs#L1-L160)
- [pipe_input.rs:1-200](file://core/src/cli/pipe_input.rs#L1-L200)

### 7. main.rs —— run_main() 与 CliExit 退出码分层策略
- **唯一退出点**：`main()` 调用 `run_main()`，`Ok` 返回 `SUCCESS(0)`；`Err` 尝试 `downcast::<CliExit>()`——命中则转换为 `ExitCode` 对应的 u8 退出码，未命中打印调试信息并以 `FAILURE(1)` 收尾。这保证 `Usage(2)/Auth(3)/NotFound(4)/Temporary(5)/Conflict(9)` 不被 `anyhow` 统一折成 1。
- **run_main() 前置门控**：
  1. 用 `parse_args()` 做纯元信息 + 用法错误的早退，**不触发任何预检或 UI 初始化**；
  2. Safe Mode（`--safe`）：在任何 `Config` 读取之前注入隔离目录，失败则 exit(2)，绝不降级；
  3. 半隔离告警：只设置了 `MARGUERITE_DATA_DIR` 未设置 `OPENSQUILLA_STATE_DIR` 时的警告；
  4. 升级预检：`command_skips_preflight` 跳过只读命令的前置快照，读写命令强制 `startup_preflight()` 备份校验，失败 exit(2)；
  5. 恢复信任授予与队列任务；
  6. `args.len() == 1` → 加载 TUI 配置并进入工作台（legacy/新前端取决于 `MARGUERITE_LEGACY_UI`），否则 `Program::new().run()`。

**章节来源**
- [main.rs:1-168](file://core/src/main.rs#L1-L168)

### 8. Cargo.toml —— 权威版本源与 crate metadata 边界
- **仓库根 `Cargo.toml`**：声明 `[workspace]` 成员 `core`、`gui/src-tauri`、`tui` 并使用 resolver 2。它不存放包版本。
- **`core/Cargo.toml`**：`[package]` 定义 `name = "marguerite-core"`、`version = "0.2.25"`、`edition = 2021`，并列出所有依赖与 feature gate。它是 CLI 二进制所链接 crate 的权威元数据来源（名称、版本、Edition、特性开关），与 CLI 路由/输出契约之间没有直接强耦合。

**章节来源**
- [cargo-root:1-5](file://Cargo.toml#L1-L5)
- [cargo-core:1-10](file://core/Cargo.toml#L1-L10)

## 依赖分析
CLI 模块间的依赖方向清晰且单向：`main` → `cli/mod` → `argv/route/program/(dslash|output|repl|pipe_input)`；`program` 反向依赖 `repl`/`approval_host`/`AgentRuntime` 等运行时能力；`route` 与 `argv` 的耦合只在 `CliMode` 上。

```mermaid
graph LR
    Main["main.rs"] --> Mod["cli/mod.rs"]
    Mod --> Av["argv.rs"]
    Mod --> Rt["route.rs"]
    Mod --> Pr["program.rs"]
    Mod --> DS["dslash.rs"]
    Mod --> Ou["output.rs"]
    Mod --> Rp["repl.rs"]
    Mod --> Pi["pipe_input.rs"]
    Pr --> Av
    Pr --> Rt
    Pr --> Ou
    Pr --> Rp
```

**图表来源**
- [mod.rs:1-25](file://core/src/cli/mod.rs#L1-L25)
- [program.rs:1-100](file://core/src/cli/program.rs#L1-L100)

## 性能考量
- **管道读取有界**：`pipe_input.rs` 用独立线程 + 空闲超时 + 总时长兜底，避免阻塞主线程或永久挂起（P0-F 修复）。
- **日志不污染 stdout**：`init_logging` 写 stderr，`--json` 路径只往 stdout 输出结构化信封。
- **路由匹配线性扫描**：`RouteTable::route` 是 `O(n)` 线性查找；当前子命令数量约 20+，开销可忽略。如需扩展至数百级，建议改用 HashMap。

[本节为通用指导，不直接分析具体源码行]

## 故障排查清单
- **未注册的子命令导致“未知子命令”**  
  现象：`marguerite foo` 打印“未知子命令 'foo'”，并附带 `SUBCOMMANDS.join(", ")`。原因可能是新增命令只改了一处。检查三项是否同步：`argv.rs::SUBCOMMANDS`、`program.rs::new()` 中的 `route_table.register(...)`、以及 `docs/*.md` 中的权威子命令表（见下文检查脚本）。
- **`--json` 输出格式不符**  
  现象：下游解析 `meta` 为 null 或标量崩溃。原因：`meta_with` 要求传入 object，传入了 scalar/array/null 时会整体忽略而不是报错。确认调用点使用的是 `print_json_ok` 还是 `print_json_ok_with_meta(data, Value::Object{...})`，并且 `hint`、`retryable` 在错误路径填写正确。
- **`-p` 与 subcommand 混用**  
  现象：`marguerite chat --continue -p x` 的行为差异。规则：`--pipe` 仅在 `mode==Interactive` 时才提升到 `Direct`，子命令优先级更高；`-p/--prompt` 会直接把 `mode` 置为 `Direct`；子命令分支会把 `--continue/-c`、`--tools/-t`、`--json`、`--resume`、`--approve`、`--output-format` 等全局选项抽走，不放入 `sub_args`。请据此判断实际走的分支。
- **`--pipe` 一直不返回**  
  通常由 `Mode` 未被提升至 `Direct` 引起（遗留实现），或 stdin 确实是 TTY 被当成管道。确认 `argv.rs` 中 `--pipe` 分支是否保留了 `if args.mode == CliMode::Interactive { args.mode = CliMode::Direct; }`；同时检查是否真的提供了 EOF（Windows 用 Ctrl+Z 回车，Unix 用 Ctrl+D），或增大 `MARGUERITE_PIPE_TIMEOUT_SECS`。
- **退出码总是 1**  
  说明错误走了普通 `anyhow` 而非 `CliExit`。排查是否在库层直接 `bail!`，或者使用了未按 `CliExit` 包装的 `usage_error` 分支。`main` 对非 `CliExit` 分支一律回退 1。
- **认证失败与临时失败混淆**  
  `AUTH_FAILED` 必须经 `is_auth_failure_code` 判定后走 `ExitCode::Auth(3)`；限流/网络/服务错误应走 `ExitCode::Temporary(5)`，并在 `--json` 下打印一致的错误码。
- **会话恢复 id 打错仍被 `|| retry` 重试**  
  恢复失败应抛出 `ResumeError` 并被映射为 `ExitCode::NotFound(4)`，脚本里不应无限重试不存在会话。

**章节来源**
- [program.rs:260-545](file://core/src/cli/program.rs#L260-L545)
- [argv.rs:200-493](file://core/src/cli/argv.rs#L200-L493)
- [output.rs:1-181](file://core/src/cli/output.rs#L1-L181)
- [pipe_input.rs:1-200](file://core/src/cli/pipe_input.rs#L1-L200)

## 结论
CLI 路由层通过 `argv.rs` 的轻量解析、`route.rs` 的“只注册、不分发”设计、`program.rs` 的明确四路分派以及 `output.rs` 的结构化输出与分层退出码，形成一条可测、可判别的标准链路。`--pipe` 提升到 `Direct`、`handle_direct` 的三段式降级、`ReplStore` 的严格/宽松恢复两态、以及 `pip_input` 的有界读取，共同补齐了此前“永不返回、静默降级、退出码不唯一”的历史问题。新增子命令时必须同步更新三处（`SUBCOMMANDS`、`program.rs::new()` 注册、文档表格），否则 `scripts/check-doc-cli-drift.py` 会在 Tier 0/Tier 1/Tier 2 任一阶段拦截漂移。