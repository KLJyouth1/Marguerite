# Marguerite CLI 参考手册（v0.1.5）

> 本手册对应 `marguerite-core` / `marguerite-tui` 二进制（构建产物名 `marguerite-core.exe` / `marguerite-tui.exe`）。
> 适用于 **v0.1.5**。所有子命令均支持 `--help` 查看内嵌帮助（退出码 0）。
> 工作台形态（Solo / MAX / 团队 / 集群）由编排内核**自动**决定，无需、也不提供手动选择开关。

---

## 1. 概览

Marguerite 是终端优先的智能体工作台：单 Rust 引擎（`marguerite-core`）+ 四入口（CLI / ratatui TUI / Tauri 桌面端 / Vue3 Web 控制台）。桌面端是加载网关地址的 Tauri 壳；Web 控制台仅由回环网关（`127.0.0.1`）托管，不开放公网。未配置 API Key 时可走本地离线编排路径。

| 形态 | 启动方式 | 说明 |
|------|----------|------|
| 交互工作台 | `marguerite` | 默认；三栏 ratatui 工作台 |
| 单指令 | `marguerite -p "指令"` | 执行后退出，适合脚本/管道 |
| 管道 | `marguerite --pipe` | 从 stdin 读取指令 |
| 子命令 | `marguerite <资源> <动作>` | 见 §4 |

> 排障回退：设置环境变量 `MARGUERITE_LEGACY_UI=1` 可启动旧版单栏 TUI（仅用于排查渲染问题）。

---

## 2. 全局选项

| 选项 | 说明 |
|------|------|
| `-h`, `--help` | 显示顶层帮助，退出 0 |
| `-V`, `--version` | 显示版本号，退出 0 |
| `-p <指令>`, `--prompt <指令>` | 单指令模式（非交互一次性执行，见 §2.1） |
| `-f <文件>`, `--file <文件>` | 将文件内容附加到指令（文件不存在则警告并继续） |
| `--pipe` | 从 stdin 读取指令（有界读取：EOF 即返回，空闲 5s / 总时长 300s 兜底） |
| `--json`, `--output-format json` | 机器可读输出（见 §5） |
| `-c`, `--continue` | 接续最近一次会话（对 `-p` 与 `chat` 都生效） |
| `--resume <session-id>` | 接续指定会话，支持 `session list` 的 8 位短 id |
| `-t`, `--tools` | 启用工具回路（读写文件 / 执行命令 / 检索） |
| `--approve ask\|auto\|never` | 工具审批策略；TTY 默认 `ask`，非 TTY 默认 `never` |

未知全局选项（如 `--bogus`）→ 退出码 **2** 并打印用法。
未知裸词子命令（如 `frobnicate`）→ 退出码 **2** 并打印可用子命令列表。

### 2.1 非交互一次性执行（`-p` / `--pipe`）

`-p` 与 `chat "<问题>"` 现在是**同一套实现**，因此下列旗标两条入口完全一致：

```bash
marguerite -p "解释 src/main.rs" --json          # stdout 只有 JSON 信封
marguerite -p "继续补测试" --continue --json     # 接续上次会话，meta 里带 session_id
marguerite -p "修复 lint" --resume 3f2a1b9c      # 短 id 也可
marguerite -p "重构 User" --tools --approve ask  # 写文件前先看 diff 再批准
```

- 裸 `-p`（不带 `-c/--resume`）**不产生**会话记录，一次性查询无副作用。
- `-c` 在「没有任何已落盘会话」时返回退出码 **4**，不会静默从头开始。
- `--json` 时 `data.response` 为正文；启用会话时 `meta` 追加 `session_id` 与 `resumed`。

---

## 3. 退出码

| 码 | 含义 | 典型触发 |
|----|------|----------|
| 0 | 成功 | 正常完成；`--help`/`--version`；离线回显（未配置密钥时的 `-p`） |
| 1 | 一般错误 | 子命令运行期错误（非以下具体分类的兜底） |
| 2 | 用法错误 | 未知选项 / 未知子命令 / 缺必选参数 / 空指令 / `--pipe` 空输入 / `--approve` 取值非法 |
| 3 | 认证失败 | API Key 缺失或无效（`chat` 需要真实模型时；`-p` 无密钥走离线回显仍为 0） |
| 4 | 资源未找到 | 会话 id 不存在 / 短 id 前缀歧义 / `session delete` 未命中 / `-c` 无历史 |
| 5 | 临时失败（可重试） | 网络错误 / 限流 / 上游 5xx |
| 9 | 冲突 | 并发 / 状态不一致 |

`--json` 模式下，错误信息为 `{"ok":false,"error":{"code","message","hint","retryable"},...}`，`code` 字段与退出码**一致**（历史上 `-p` 的 model 失败曾打印 `code=5` 却退出 1，已统一为 5）。

---

## 4. 子命令

### 4.1 `doctor` — 系统诊断

```
marguerite doctor           运行诊断，输出环境摘要（文本）
marguerite doctor --json    以 JSON 输出（便于脚本 / agent 接入）
```

`--json` 字段：`rust_arch`, `os`, `config_dir`, `model{name,provider}`, `api_key_configured`, `mcp_servers`, `skills_dir`, `status`。

示例：
```
marguerite doctor
marguerite doctor --json | jq .api_key_configured
```

### 4.2 `model` — 模型档案管理

```
marguerite model list                                   列出全部档案
marguerite model current                                显示当前主 / 副模型
marguerite model use <id>                               切换主模型
marguerite model copilot <id|off>                       设置 / 关闭 Bloom 副模型
marguerite model add --id <id> --base-url <url> \
    --model <name> [--provider <p>] [--label <l>] \
    [--api-key <k>] [--kind cloud|local|custom]         新增自定义接入点
marguerite model remove <id>                            删除档案（至少保留一个）
marguerite model path                                   显示 models.json 路径
```

示例：
```
marguerite model list
marguerite model use deepseek-v4-pro
```

### 4.3 `mcp` — MCP 工具服务器管理

```
marguerite mcp list     列出 config.yaml 中已配置的 MCP 服务器
marguerite mcp tools    实时连接带 url 的 HTTP MCP 服务器并拉取工具目录
```

示例：
```
marguerite mcp list
marguerite mcp tools
marguerite mcp list | cat   # 脚本中读取服务器清单
```

> MCP 客户端桥：配置 `mcp.servers[].url` 后，引擎启动时自动连接并拉取工具目录，注册进 ToolRegistry（describe_mcp_tools / McpToolExecutor 缓存执行）；命令式 stdio 桥为下一阶段。

### 4.4 `skills` — 技能管理

```
marguerite skills list                        列出已安装技能（按 rank 升序，标注 SYSTEM/PROJECT/DEFAULT/USER/COMMUNITY 分层）
marguerite skills ranks                       显示技能等级表与优先级语义（rank 越小优先级越高）
marguerite skills install <yaml-url>          从 YAML URL 安装技能
marguerite skills register-batch [dir]        批量注册目录下全部 *.yaml（默认技能目录；解析失败的文件逐个警告跳过，不中断整批）
```

示例：
```
marguerite skills list
marguerite skills install https://example.com/skill.yaml
```

**插件运行时（claude-code-plugins 融合，Phase C-4）**：声明式 `PluginManifest`（hooks / slash_commands / subagents / skills）经 `ManifestPlugin` 桥接进既有 `PluginRegistry`，与原生编译期插件共存；`HookRegistry` 对齐 Claude Code 的 PreToolUse / PostToolUse / Notification / Stop 钩子派发，钩子执行复用 L1/L2/L3 护栏概念。接口位于 `core/src/plugins/manifest.rs`。

### 4.5 `session` — 会话管理

```
marguerite session list [--json]        列出最近会话
marguerite session show <id> [--json]   查看单个会话的元信息与消息
marguerite session delete <id>          删除指定会话
```

- `<id>` 支持 `session list` 展示的**前 8 位短 id**；前缀匹配到多个会话时报错（不猜）。
- 未命中 → 退出码 **4**（历史上 `delete` 未命中会打印「删除失败」却仍退出 0，已修正）。
- `--json` 契约：
  - `list` → `data{sessions:[{session_id,summary,message_count,state,created_at,updated_at}],count}`
  - `show` → `data{session:{...同上},messages:[{role,content,timestamp,thinking?,name?,input?,output?}]}`

示例：
```
marguerite session list
marguerite session list --json | jq -r '.data.sessions[0].session_id'
marguerite session show 3f2a1b9c
marguerite session delete 3f2a1b9c
```

### 4.6 `exec` — 终端沙箱命令执行

```
marguerite exec -- <命令> [参数...]    经终端沙箱门控后执行
```

> 沙箱 fail-closed：非交互 CLI 下，写类命令（如 `rm`）默认拒绝。`--` 之后的参数原样传递，例如 `marguerite exec -- ls -h` 中的 `-h` 透传给 `ls`。

示例：
```
marguerite exec -- ls -la
marguerite exec -- git status
```

### 4.7 `deploy` — 一键部署

```
SSH : marguerite deploy --target ssh://[user@]host[:port][/dir] \
        [--bin <release二进制>] [--service <name>] [--health-url <url>] \
        [--no-systemd] [--dry-run] [--user <u>] [--port <p>] [--identity <key>]
宝塔: marguerite deploy --target baota://<别名> [--bin <二进制>] [--site <域名>] \
        [--service <name>] [--health-url <url>] [--no-ssl] [--dry-run]
注册: marguerite deploy --target baota://<别名> --add-panel \
        --endpoint https://host:8888 --api-key <面板API密钥>
```

流程：探针 → 建目录 → 本地 sha256 → 上传 → 快照回滚点 → 就位 → 安装(systemd/nohup) → 健康探活 →（失败）回滚。`--dry-run` 仅演练远端步骤，不实际连接。

示例：
```
marguerite deploy --target ssh://user@host:22/opt/marguerite --dry-run
marguerite deploy --target baota://mysite --add-panel --endpoint https://host:8888 --api-key $KEY
```

---

### 4.8 `serve` — ACP 回环服务

启动或探测 ACP（Agent Client Protocol）回环服务。**仅绑定 `127.0.0.1`，绝不暴露公网**。

```
健康检查（非阻塞）: marguerite serve --health
启动监听（阻塞）  : marguerite serve [--port <N>]     # 默认端口 18181
```

- `serve --health`：返回 JSON 健康态（校验回环端口可绑定 + API Key 是否已配置），进程立即退出，适合探针 / CI。
- `serve [--port N]`：在 `127.0.0.1:N` 启动 ACP listener，提供 12 个方法（见下「ACP 方法面」）；`agent.invoke` 路由到 `Orchestrator` 离线分析（不调 LLM），`tools.*` 复用 `ToolRegistry` 执行本地工具，`memory.*` 复用 KB 2.0 + claude-mem 融合记忆后端。阻塞运行，按 `Ctrl+C` 退出。

**ACP 方法面（hermes-agent + claude-mem 融合，Phase C-2 / C-3）**：
| 方法 | 说明 |
|------|------|
| `ping` | 健康检查探针，回 `pong` + 会话 id |
| `session.info` | 会话元信息（方法清单 / 回环标志 / sidecar 地址） |
| `agent.invoke` | 经注入的 `AgentInvoker` 调用引擎（离线分析） |
| `health` | 引擎健康快照（转发 invoker.health） |
| `tools.list` | 枚举本地工具（名称/描述/输入 schema），来自 `ToolRegistry::describe_local_tools` |
| `tools.invoke` | 经 `ToolRegistry::execute_local_tool` 执行本地工具，参数 `name` + `args{...}`；复用既有 `ToolExecutor` 回路与分层安全护栏 |
| `permissions.list` | 分层护栏能力清单（L1 命令/执行/SSRF、L2 恶意代码扫描、L3 操作护栏） |
| `auth.capabilities` | 回环信任模型（无外部鉴权、会话作用域） |
| `events.list` | 引擎可发射事件目录（订阅能力 `not_implemented`，诚实标注） |
| `session.list` | 当前活跃会话（ACP 薄壳按 listener 单会话） |
| `memory.search` | 按 `category`（user/project/feedback/auto）+ `query` 召回 top_k 条记忆；`project` 走 KB 2.0 BM25，其余走内存映射（claude-mem 融合，Phase C-3） |
| `memory.remember` | 写入一条记忆（`category` + `key` + `value`），`project` 入 KB 2.0 索引，其余入内存映射 |

> 工具回路仅在 `serve` 注入了工具注册表时启用 `tools.*`；`chat --tools` 与 `serve` 共用同一 `register_builtin_tools`，横幅/计数均动态取自注册表。内置工具随可选域（媒体/图像/视频/Blender/browser/终端/运维）增减，固定数字必然漂移——实测口径以 `marguerite serve --health` 的 `data.engine.tools` 与 `tools.list` 为准（2026-11-14 实测 102）。

`--health` 的 JSON 字段（`data` 内）：`status`（`ok`/`degraded`）、`loopback_bindable`、`port`、`acp_methods[]`、`engine{tools,research_docs,automations}`、`config{model,provider,api_key_configured}`。

示例：
```
marguerite serve --health           # 探针：{"ok":true,"data":{"status":"ok",...}}
marguerite serve --port 19090       # 在回环 19090 启动 ACP 服务
```

> 安全约束：无论端口如何指定，`serve` 永远只监听 `127.0.0.1`（loopback）。不要尝试将其绑定到 `0.0.0.0`。

---

### 4.9 `chat` — 流式对话（纯终端 REPL）

Codex 风格流式对话：可进入交互式 REPL，也可单发一句话。支持接续已有会话（多轮持久化）。

```
marguerite chat                               # 进入交互式流式 REPL（Ctrl-D / /exit 退出）
marguerite chat "<问题>"                      # 单发：流式打印一个回答后退出（等价于 -p，但走流）
marguerite chat --json "<问题>"               # 单发并以 JSON 返回 {"ok":true,"data":{"response":...},"meta":...}
marguerite chat --tools                       # 进入 REPL 并启用 LLM function calling 工具回路
marguerite chat --tools "<问题>"              # 单发并以工具回路作答（文件/Shell/检索等内置工具）
marguerite chat -c                            # 恢复最近一次会话继续对话
marguerite chat --resume <session-id>         # 恢复指定会话（支持 session list 里的短 id 前缀）
marguerite chat -c "接着上面..."              # 续聊时带初始 prompt
```

**会话选项**：
- `-c`, `--continue`：恢复最近一次会话继续对话；**没有任何已落盘会话时退出码 4**（不静默新建）。
- `--resume <session-id>`：恢复指定会话（支持 `session list` 输出的短 id 前缀；未知/歧义 → 退出码 4）。
- `-t`, `--tools`：启用 LLM function calling 工具回路（内置原生工具数量随可选域浮动，实测口径见 `serve --health` 的 `data.engine.tools`）。

**审批（`--approve`，仅 `--tools` 时生效）**：

| 取值 | TTY 行为 | 非 TTY 行为 |
|------|----------|-------------|
| `ask`（TTY 默认） | 每个写类调用先打印 **unified diff**，输入 `y` 批准、其它一律拒绝 | 降级为 `never` |
| `auto` | 自动批准，stderr 逐条留审计行 | 同左（脚本慎用） |
| `never`（非 TTY 默认） | 一律拒绝，fail-closed | 同左 |

审批提示形如（写 `src/main.rs` 前）：

```
┌─ 需要审批：write_file（风险 medium）
│ --- a/src/main.rs
│ +++ b/src/main.rs
│ @@ -1,3 +1,4 @@
│  fn main() {
│ +    println!("hello");
│  }
└─ 允许执行？[y/N]
```

- 预览只读不写：`edit_file` 的 `old_string` 未命中会直接提示「执行将失败」，不会假装有 diff。
- 非 TTY 上 `ask` 降级为 `never`，避免脚本白等一次必然超时的审批。
- 一轮对话里的每个 pending 只询问一次；EOF（Ctrl-D）按拒绝处理。

**REPL 内斜杠命令**：

| 命令 | 作用 |
|------|------|
| `/help` | 显示命令清单 |
| `/history` | 显示当前会话历史（角色 + 内容预览） |
| `/clear` | 清空对话历史（不删除已落盘会话，当前会话 id 不变） |
| `/save` | 立即保存当前会话；空历史时提示「无需保存」，不产生空记录 |
| `/sessions` | 列出最近 10 个会话，当前会话标 `*` |
| `/load <id>` | 切换到指定会话（支持短 id 前缀匹配） |
| `/model` | 显示模型路由说明（模型由 router 按意图/复杂度自动选择） |
| `/schedule [list \| after <秒> <文本> \| at <RFC3339> <文本> \| every <秒> <文本> \| cancel <id>]` | 会话级提醒，落 `~/.marguerite/schedule.db`（`every` 下限 300 秒） |
| `/games [list \| play <id> <动作...>]` | 小游戏目录与对局：`play` 把尾参透传给引擎（如 `/games play tictactoe 0 3 1 4 2`） |
| `/usage [day \| week \| month \| balance \| heatmap]` | 用量台账读数，与 RPC `usage.query` / `usage.daily` 同源；`balance` 给实测预算剩余（本仓无账户接口，不编余额），`heatmap` 现算 13 周 × 7 天字符热力图 |
| `/pages [list \| add <标题> \| show <id> \| search <q> \| rm <id>]` | 本地知识页管理 |
| `/exit` 或 `/quit` | 退出 REPL（或按 Ctrl-D） |

- REPL **每轮对话自动落盘**，与 `marguerite session list` / `marguerite session delete` **共用同一存储**（`~/.marguerite/sessions.db`，SQLite）。REPL 留下的会话可在终端用 `session` 子命令管理。
- 裸单发（无 `-c`/`--resume`）**不落盘**；带 `-c`/`--resume` 的单发会接续既有上下文并落盘。
- 落盘失败时 REPL 仍可继续对话（存储为可降级封装，失败仅提示一次，不中断会话）。
- 无 API Key 时自动离线降级。

示例：
```
marguerite chat  # 进入 REPL
marguerite chat -c  # 恢复最近会话
marguerite chat --resume 3f2a1b9c  # 恢复指定会话
marguerite chat --tools  # 启用工具回路
marguerite chat --tools "读取 src/main.rs 并加超时"  # 单发+工具
marguerite chat "用 Rust 写一个带超时的 TCP 探测"  # 单发
marguerite chat -c "接着上面，补充错误处理"  # 续聊
marguerite chat --json "一句话解释 tokio runtime" | jq .data.response  # JSON 输出
```

> 工具回路（`--tools`）：REPL 与单发均可启用 LLM function calling。`model/llm.rs` 已补齐 function calling（请求体 `tools` 字段 + 流式 `tool_calls` 累积解析），`agent/runtime.rs::run_tool_loop` 驱动 plan→act→observe 闭环，复用 `agent/tool_cycle.rs` 的 `ToolCycle`（顺序执行 + 超时保护 + 熔断）与 `mcp/registry.rs` 的 `ToolRegistry`（经 `describe_local_tools` 生成 `ToolDef`）。启用后模型可调用全部内置原生工具（文件读写/检索/Git/Shell/终端等，数量见 `serve --health`），工具调用过程实时打印。

---

### 4.10 `subagent` — 子代理团队 DAG 编排

`marguerite subagent team "<目标描述>" [--reflect]`：分层 DAG 编排（调研 → 规划 → 实现 → 审校），子代理经 `SubAgentManager::spawn_with_spec` **真实执行**（真实模型路由 + 真实工具注册表），层间依赖保证——下游节点注入上游全部产出后执行，最终由 lead 综合。

- `--reflect`：启用 **agent-s 分阶段反思（s2_5）** 融合（Phase C-5）。在「实现」与「审校」之间插入显式「反思自检」节点，编排结束后对各行阶段产出（工作记忆）做确定性 go/no-go 自检并打印决策。无 `--reflect` 时走经典 4 阶段 `Build` 形态。
- 治理门前置：含破坏性/越权操作的 DAG 会被宪法门拦截，需人工放行。
- 接口：`core/src/orchestration/dag.rs`（`DagKind` / `decompose` / `topo_layers` / `reflect_pass`）；编排入口 `orchestration::Orchestrator::dispatch_team_dag`。

### 4.11 `browser` — 真实浏览器 CDP 操控

`marguerite browser open <url> [--out <file.png>]`：启动真实 Chromium（headless），导航 → 截图保存 → 提取 DOM 元素 `getBoundingClientRect` 归一化坐标（0..1）打印。截图 + 归一化坐标即 computer-use 的「感知」基础（agent-s 对齐：GUI 操控以截图与元素坐标为输入），后续可扩展为点击/输入等真实动作。

- 依赖本机 Chromium/Chrome 可执行文件；未检测到时提示 `browser_bridge 不可用` 并退出。
- 接口：`core/src/browser/mod.rs`（`BrowserBridge`）。

### 4.12 `sandbox` — 沙箱命令执行与终端诊断

```
marguerite sandbox exec -- <命令...>   在受限沙箱中执行（L1 命令护栏 + 分层安全 L3 + JSONL 审计）
marguerite sandbox workspace           显示沙箱工作区、资源限制与默认 shell
marguerite sandbox shells              列出本机可用 shell（pwsh / powershell / cmd / git-bash / wsl…）
marguerite sandbox terminal            真实探测 PTY 是否可用（起一个会话再终止）
```

`exec` 与 `sandbox exec` 都经统一门控执行；后者走更严格的隔离与权限边界（`sec.guardrail` 分层安全 L3），适合运行不可信或高权限操作。

`shells` / `terminal` 是交互式终端的可发现性入口：WebUI 沙箱终端与 `sandbox.terminal.*` RPC 共用同一套 shell 发现与 PTY 实现（`core/src/terminal/shells.rs` + `core/src/terminal/pty.rs`）。默认 shell 优先级为 pwsh → Windows PowerShell → cmd → Git Bash → WSL；可用 `MARGUERITE_TERMINAL_SHELL=<id>` 覆盖。

---

### 4.13 `games` — 内置小游戏（Rust 引擎，离线可玩）

```
marguerite games list                  列出已实装小游戏（2048 / 井字棋 / 贪吃蛇）
marguerite games play <id> <动作...>   按动作驱动引擎并渲染棋盘/结果
marguerite games list --json           以 JSON 输出（便于脚本 / agent 接入）
```

示例：
```
marguerite games list
marguerite games play tictactoe 0 3 1 4 2
marguerite games play 2048 left up left
marguerite games play snake up left down
```

- 引擎零外部依赖、确定性输出；同一动作序列可复现。
- 统一网关同步暴露 `games.list` / `games.play` RPC，Web 控制台与脚本亦可调用。
- 接口：`core/src/games/{mod,game2048,snake,tictactoe}.rs`。

---

## 5. 输出格式契约

- **stdout = 业务数据**；**stderr = 错误/日志/进度**。日志默认 warn 级，可用 `RUST_LOG` 覆盖。
- **文本模式**：人类可读，无 ANSI 色、无 emoji（便于被 agent 抓取与脚本解析）。
- **JSON 模式**（`--json`）：结构稳定——
  - 成功：`{"ok":true,"data":...,"meta":{"schema_version":"1.0","cli":"marguerite"}}`
  - 失败（stderr）：`{"ok":false,"error":{"code","message","hint","retryable"},"meta":{...}}`

---

## 6. 交互模式速览

启动 `marguerite` 进入三栏工作台（ratatui）。编排内核根据任务自动选择形态，用户输入指令即可，无需选择模式。常用交互：输入指令回车执行；`Ctrl+C` 退出；未配置 API Key 时可走本地离线编排路径。

> 输入 `/help` 打开帮助；`Tab` 打开命令面板，`Esc` 关闭帮助或命令面板。全局绑定表见 `core/src/tui/workbench/shortcut.rs`，实际按键归约见 `core/src/tui/workbench/state.rs`。

---

## 7. 常见问题

| 现象 | 处理 |
|------|------|
| `未配置 API Key` | 在 `config.yaml` 的 `model.api_key` 设置；或用 `marguerite model add` 新增接入点 |
| 子命令报 `未知子命令` | 运行 `marguerite --help` 查看可用资源 |
| `exec` 写命令被拒 | 非交互 CLI 下沙箱 fail-closed；交互模式或显式授权后再执行 |
| 部署找不到二进制 | 用 `--bin` 指定 release 单文件，或先构建产出 release |

---

*本手册由 `docs/cli-tui-optimization-plan.md` Phase 2 落地生成；`serve`（§4.8）与 `chat`（§4.9）由 CLI 核心重构 Phase B / B-P1 增补。对应代码 `core/src/cli/{argv,program,output,repl,mod}.rs`。桌面端使用 Tauri 壳加载回环 Vue Web 控制台；CLI、TUI 与 Web 控制台共用同一核心。*
