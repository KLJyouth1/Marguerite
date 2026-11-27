# MCP 能力平面：预装、按需启停、工具路由与自写 MCP

- **状态**：设计稿，未落地。本文**不改任何代码**，主树正在收口，另有线在改。
- **核实时刻**：2026-11-10。`git rev-parse --short HEAD` = `2101092`，`git rev-parse --abbrev-ref HEAD` = `master`，`git status --short` = **294 条**（工作树大量未提交改动，本文的"现状"结论按该时刻工作树口径）。
- **标注约定**：`【事实】`有代码或仓库文件出处（给路径行号）；`【实测】`本会话抓到的真实数字（给来源与日期）；`【推断】`由事实推出但未实测；`【不确定】`明确写出不确定在哪，不用流畅文字盖过去。
- **本文的三条硬结论**（先看这三条）：
  1. **今天每个聊天回合都会把 MCP 服务器起一遍再杀一遍**（`kill_on_drop(true)` + 每轮新建 `Orchestrator`），MCP 的"进程池/空闲回收"在现有结构里**无处安放**，先把宿主提到进程级单例，其它设计才有意义。
  2. **"预装"与"注入上下文"必须解耦**。办公三件套实测合计约 137 个工具（46+54+37），全量注入约 **2.8 万 token**（Excel+Word 两台就已 97,379 字节）；预装可以是 0 token，注入必须是按需的一小撮。
  3. **HarnessHub 没有模型路由**，它做的是"多 harness 进程/会话调度 + 证据分层"。按"借鉴它的模型路由与并行策略"去设计会落空；真正能借的是它的**登记先于使用、关闭链、按类内存预算、能力四态**。

---

## 0. 结论摘要

| # | 结论 | 依据 |
|---|---|---|
| 1 | 现存 MCP 能力是"连接器"，不是"能力平面"：能连、能列工具、能调用，但没有生命周期、没有按需、没有证据持久化、没有选择 | §1 缺口 G1–G4 |
| 2 | 目标架构是四层：**Catalog（目录）/ Host（宿主） / Router（路由） / Forge（自写）** | §4.1 |
| 3 | 预装分三档：**内置（零外部依赖）/ 托管（侧车 venv）/ 外部（需目标软件）**；默认只预装"内置"一档，其余默认"有目录条目但未安装、零上下文成本" | §4.2 |
| 4 | 默认后台进程数 = **0**。启停由任务信号驱动，空闲回收与内存预算兜底 | §4.3 |
| 5 | 路由做两级：先选 server（≤3），再选 tool（≤8/每 server）；常驻两个元工具做逃生门 | §4.4 |
| 6 | 自写 MCP 的触发必须是**可判定证据**，不是模型"觉得缺"；生成物有配额与回收 | §4.5 |
| 7 | 铁律：`已配置` ≠ `已验证` ≠ `可用`。`可用` 的唯一判据是握手成功 + `tools/list` 拿到 ≥1 个工具 + 指纹匹配 + 证据未过期 | §4.6 |
| 8 | 内测最小集只做：catalog 12–15 条、状态机、证据落盘、`list` 带 state、两个元工具、手动/规则激活、空闲回收 | §4.7 P0 |
| 9 | **实测推翻三个数字**（Excel 48→46、Word ~20→54、PPT 32→37），且 Excel+Word 两台 ≈ **2.8 万 token**——比原估翻倍，"预装即注入"物理上不可行 | §3.4 表、§3.2 关键量化结论 |
| 10 | **`mcp` SDK 2.x 让 ppt/sqlite/postgres 三台"装上就崩"** → catalog 必须锁版本（禁 `@latest`）、证据记 `resolvedDeps`；并新增证据态 `needs_target`（缺数据库/软件/凭据 ≠ 坏了） | §3.4 事实 1/3、§4.3.1、§6.1 `pin` 段 |

---

## 1. 现状盘点：我们已有什么，缺什么

### 1.1 已有能力

| 能力 | 位置 | 关键事实 |
|---|---|---|
| MCP 客户端双传输 | `core/src/mcp/client.rs:4` | 支持 HTTP JSON-RPC 与 stdio（子进程 JSON-RPC over stdin/stdout）；stdio 单次读超时 30s（`:20-21`），`tools/call` 超时另有环境变量覆盖 |
| 子进程随客户端销毁 | `core/src/mcp/client.rs:227` | `kill_on_drop(true)` —— 客户端一 drop，子进程随即被 kill |
| 每轮重连 | `core/src/orchestration/mod.rs:363-412`、调用点 `:669-673` | `connect_configured_mcp_clients` 遍历 `config.mcp.servers`，`enabled=false` 跳过；`url` 走 `McpClient::new`，否则走 `new_stdio`；每个 server 一个 OS 线程 + current-thread runtime，`connect()` + `list_tools()`；失败只 `eprintln`，不阻断启动 |
| 工具面合并 | `core/src/mcp/registry.rs:936` | `describe_mcp_tools()` 并入 `describe_tools_for_llm()`，**本地工具优先、同名冲突本地胜出**；工具名经 `sanitize_mcp_tool_name` 清洗（单一事实源，见 `client.rs:52`） |
| 网关 RPC | `core/src/gateway/mcp.rs` | `mcp.servers.list/add/update/remove/setEnabled/probe`、`mcp.tools.list`（60s TTL 缓存、`cachedOnly` 只读缓存并如实标 `stale`）；探测 8s 超时 |
| 配置结构 | `core/src/persistence/config.rs`（`McpServerConfig`） | 只有 `name/command/args/env/url/enabled` 六个字段 |
| 稀疏激活路由 | `core/src/agent/sparse_activation.rs:62,64,71,97` | `TOP_K_SKILLS=10`、`TOP_K_TOOLS=6`、`MIN_RELEVANCE=0.12`、`CORE_TOOL_NAMES` 恰好 8 个（`:1832` 有断言）、UCB 探索项、**决策 frozen 不逐轮重算**（只在开场/任务类别切换/失败重规划时重选）、`capability.router.report/usage` 两个 RPC |
| 权限矩阵 | `core/src/guard/permission_matrix.rs:254`、`core/src/guard/approval_policy.rs` | `ToolAutonomy`（含 `ReadOnly`）+ `classify_tool_autonomy(tool)` 按工具名关键词分类；审批由 `approval_policy` 三层规则（Tool / Args / Unattended）+ `ApprovalLevel{Allow,Ask,Deny}` 决定 |
| 控制台 UI | `webui/src/views/McpView.vue` | 服务器表格（传输/启用/args/env/探测列）+ 单个/全部探测 + 增删改/复制 JSON；**探测结果是内存态**，刷新页面即回到"未探测" |
| 办公文档运行时 | `pyengine/pyproject.toml:54-56` | 侧车已依赖 `python-docx>=1.1.0`、`python-pptx>=1.0.0`、`openpyxl>=3.1.0` —— 办公类 MCP 的运行时**已经具备**，不必额外装 |
| 已有 HTTP MCP 实例 | `docs/mcp.md:77-176` | 宝塔面板桥 `:18799`，19 个 `baota_*` 工具 |

### 1.2 四个缺口（本设计要补的，不多不少）

- **G1 无生命周期**：连接与 `Orchestrator` 同生共死，而 `Orchestrator` 每轮新建（`orchestration/mod.rs:686` 注释明确写"网关聊天路径每轮请求都新建 Orchestrator"）。后果：stdio 服务器**每轮冷启动 + 握手 + 列工具**，且没有任何空闲回收/崩溃熔断/进程级单例。`【事实】`
- **G2 无按需**：`enabled: true` 即全量并入工具面。办公三件套实测 **137 个工具（≈2.8 万 token）**会全部进上下文。`【事实】`（`describe_mcp_tools` 无过滤）+`【实测】`（§3.4）
- **G3 无证据持久化**：`probe` 结果只活在 `McpView` 组件状态里；`mcp.servers.list` 不返回探测状态。于是界面默认呈现"已配置"= 看起来"可用"。这正是要立法禁止的那种呈现。`【事实】`
- **G4 无自动选择与自写**：模型只能看见"已被注入"的那批工具，没有"我需要某能力 → 去找 → 拉起"的通道。

---

## 2. HarnessHub 调研：借什么、不借什么

仓库：<https://github.com/wyzz973/HarnessHub>（MIT，pre-release，**仅 macOS**，Node 24 + TypeScript）。它把本机已安装的多个编码 harness（Claude Code / Codex / OpenCode / Hermes / DeepSeek Harness / OpenClaw）放到**一个会话**里，通过各家自己的接口（ACP、Codex app-server、OpenClaw gateway）驱动，用用户自己的登录与模型。

### 2.1 先修正一个前提（重要）

用户原意是"研究它的模型路由、调度、并行策略"。**它没有模型路由。** README 的 Status 段原文：`Later | Managing model providers centrally; for now each harness uses the models it is configured with`。`【事实】`（README，2026-11-10 抓取）

它真正的调度是**进程/会话调度**：

- 每个回合为一条消息现起一个原程序进程，回合结束即关；只有对话显式"保持原生进程"后进程才归对话持有（最多 4 个、空闲 30 分钟）。`【事实】`（ADR-056 背景，引用 `runtime.ts:66-68`、`:1504-1508`）
- 并行 = "保持 4 个" + "并行 4 个"两份预算，最坏 8 个进程，**没有按内存的上限**。`【事实】`（ADR-056）
- 它自己也承认这条代价：实测"启动 + 建会话"Claude ≈ 2.9s、Codex ≈ 4.3s、OpenClaw ≈ 1.3s，而**复用保持中的进程只要 7ms**。`【事实/实测，其本机 M5 Pro 64GiB】`

结论：**"从 HarnessHub 借鉴模型路由"这条路走不通**，它的并行策略也不适合直接搬（它是 macOS 进程组语义、单机单用户、harness 是重进程）。但它踩过的坑与我们即将踩的是同一批。

### 2.2 值得借鉴的 8 条（逐条判"在我们这里成立与否"）

| # | 它的做法 | 它的证据 | 在我们这里成立吗 | 落点 |
|---|---|---|---|---|
| B1 | **登记先于使用**：宿主先在安装级表登记（进程组号、组长启动时间、分类键、状态、固定对话）才承载回合；新所有者启动时按登记清理遗留宿主 | ADR-056 决定 6 | **成立**。我们更需要：网关是多入口（CLI/TUI/桌面/Web），进程必须登记才能跨入口清理 | §4.3 `mcp_hosts.json` |
| B2 | **关闭链**：先关 stdin → 等领头进程退出且进程组清空（宽限 1.5s，实测最长自然退出 1124ms）→ 按 pid+启动时间核对离组后代 → 仍活着再等 10s 并记证据 → 信号只作兜底 | ADR-056 决定 13 | **部分成立**。POSIX 进程组在 Windows 不存在；我们要用 Job Object 等价【不确定：本机未验证 Job Object 对 python/node 孙进程的实际归属】 | §4.3 关闭链 |
| B3 | **按类内存预算、只淘汰空闲未固定者**：全局上限取物理内存 1/8，超了先收回最久未用的空闲会话、再关最久未用的空闲宿主，重的类先于轻的类 | ADR-056 决定 2 | **成立**。我们的 server 有重（github/playwright ~150MB）有轻（excel ~40MB），一刀切超时会让重的反复冷启动 | §4.3 分档空闲时长 |
| B4 | **复用必须过新鲜度判定**：配置/安装指纹变化、结果未知、绑定未确认等任一命中即重开，判不出按不新鲜处理，从不静默续用 | ADR-056 决定 3 | **成立且更简单**：我们只需对 `(command,args,env,url)` 做指纹 + server 版本 + 证据 age | §4.3 指纹 |
| B5 | **能力四态**：designed / implemented / synthetic-passing / real-passing，同一个功能四项分开记，矩阵每条都带证据链接；"wired 不等于真机通过" | README Status 段 + 27 项能力矩阵 | **成立，且正是我们最缺的** | §4.6 状态词汇与证据 |
| B6 | **先落盘再展示 / 未知结果不自动重跑**：事实先提交数据库再发布，重放能精确复现；未知结果绝不自己重跑 | README How it works | **成立**。MCP `tools/call` 超时/崩溃属于"未知结果"，自动重放可能重复副作用（重复写文件、重复发消息） | §4.3 崩溃重启、§4.6 证据 |
| B7 | **有界交接单 + 明说省略了什么**：切换 harness 时给下一家一份折叠到预算内的上下文，**省略了什么要写清楚** | README + ADR-055 | **成立**。工具面注入同理：没注入的工具必须有一行"另有 N 个工具可用 mcp_tool_search 检索"，否则模型不知道自己缺什么 | §4.4 省略清单 |
| B8 | **协议适配层隔离**：Vendor SDK 类型只留在 driver 里，其余代码不按"是谁"分支 | README How it works | **成立**。我们已有雏形（`McpClient` 抽象双传输），但 catalog 层不能出现"如果是 Photoshop 就……" | §4.2 catalog 只声明机制 |

### 2.3 不借鉴的 5 条（附原因）

| 它的做法 | 为什么不搬 |
|---|---|
| 原生会话 + 会话租借（SessionLease）/ 会话是数据、进程是宿主 | MCP 服务器绝大多数是 request/response，没有"会话"概念；引入租借状态机是为解决它的问题，不是我们的 |
| 接力（Relay）交接包、上下文折叠、跨 harness 增量 | 那是"跨 agent 交接"，我们的 MCP 是"同一 agent 调外部工具"；我们只需借 B7 的"省略清单"原则 |
| 每消息启动进程 + `--data-dir` 独占 | 我们要的正是反过来的：进程级常驻 + 空闲回收，否则每轮付冷启动 |
| macOS 专用：进程组、`posix_spawn` 语义、Homebrew 发现 | 我们是 Windows 主战场；进程树清理、安装发现都要另做 |
| 45 个产品的 catalog + 人工维护的能力矩阵 | 人力成本不可持续；我们只做**机器可判**的证据（`initialize` + `tools/list` + 指纹） |

### 2.4 一条结构差异，决定一切

它的宿主是**长驻服务**，进程池有地方放。我们的 `Orchestrator` **每轮新建**，MCP 客户端生命周期被绑在回合上。所以在做任何"预装/按需/池化"之前，必须先把 **MCP 宿主提到网关进程级单例**（`Arc<McpHostManager>` 注入到每个 `Orchestrator`），否则后面的设计全部无处落地。这是 P0 的第一件事，不是优化项。

---

## 3. MCP 生态调研

### 3.1 数字口径（先说清怎么来的）

工具数是本设计的第一等数字（直接决定上下文占用），因此每个数字必须带口径。本文用四档：

- **`实测计数`**：本会话抓取仓库 README 的 Tools 段并逐条数出工具名（2026-11-10）。可复核，但**不等价于 `tools/list` 真实返回**（README 可能落后于代码）。
- **`README 声明`**：README 里直接写了的数字（如"32 Tools"）。
- **`tools-list 实测`**：本机真启动该 server，跑 `initialize` + `tools/list`，数返回数组条数并量 JSON 字节（脚本见 §6.3，逐台记录见 §3.4，2026-11-10）。**这是唯一有资格进 catalog 的口径**；本节标此口径的数字，其余留着等测。
- **`推断`**：按公开文档/仓库结构估计，误差可能 ±30%。**这些数字在 P0 的 catalog 落库前必须逐台 `tools/list` 实测替换**（见 §6.3）。

上下文成本换算（**估算**，口径写死便于复核）：

```
单工具 token ≈ (名称 + 描述 + inputSchema 的 JSON 字节数) / 3.5   （英文描述）
              ≈ 同字节数 / 2.2                                  （中文描述）
本文按 150 token/工具 取中位、200 token/工具 取保守上限。
```

### 3.2 候选清单

> 维护活跃度：`高` = 近 3 个月有提交且有官方/大厂背书；`中` = 有维护但节奏不定；`低/无` = 归档、停更或找不到维护活跃的实现。`【不确定】`：本轮未逐仓库核对 commit 时间戳，活跃度为**基于仓库归属与公开印象的推断**，P0 落库时用 GitHub API 取 `pushed_at` 复核。

#### A. 办公文档（零目标软件依赖，可托管在侧车 venv）

| 服务器 | 仓库 | 传输 | 外部依赖 | 许可 | 工具数（口径） | 上下文成本 |
|---|---|---|---|---|---|---|
| Excel 工作簿 | `haris-musa/excel-mcp-server` | stdio（uvx/pip） | Python + openpyxl | MIT `【推断】` | **46**（`tools-list 实测`；我先前按 README Tools 段数出的 48 与之不符，README 已落后于代码） | **≈19.7k**（69,051 B / 3.5）—— 单台就吃掉一个 32k 窗口的 6 成 |
| Word 文档 | `GongRzhe/Office-Word-MCP-Server` | stdio（uvx） | python-docx | MIT `【推断】` | **54**（`tools-list 实测`；README 分组写的是 ~20–24，实测**翻倍**） | **≈8.1k**（28,328 B / 3.5） |
| PowerPoint | `GongRzhe/Office-PowerPoint-MCP-Server` | stdio（uvx） | python-pptx | MIT `【推断】` | **37**（`tools-list 实测`，需 `--with "mcp<2"`）；⚠️ `@latest` 解析下**起不来**：`mcp` 2.x 已删 `mcp.server.fastmcp`，README 写的 32 也已漂移 | **≈11.0k**（38,393 B / 3.5） |
| 文档转 Markdown | `microsoft/markitdown`（MCP 子包） | stdio | Python | MIT `【推断】` | **1**（`tools-list 实测`，需 420s 首次下载预算，见 §3.4） | ≈0.1k（422 B / 3.5） |

**关键量化结论（已按实测改写）**：Excel + Word 两台 = **100 个工具 / 97,379 字节 ≈ 2.8 万 token**。我原先按"150 token/工具"估的是 1.5 万 —— **实际翻了一倍**。这不是坏消息，是把话说得更硬：**一个 32k 上下文的模型，光装这两台办公 server 的工具说明就满了，连人设和对话都放不下。**"预装即注入"不是不经济，是物理上做不到。

#### B. 创意软件（必须目标软件在跑 + 插件/脚本）

| 服务器 | 仓库 | 传输 | 外部依赖 | 许可 | 工具数（口径） | 上下文成本 |
|---|---|---|---|---|---|---|
| Blender | `ahujasid/blender-mcp` | stdio + Blender addon（socket） | Blender ≥3.x 运行中 + 装 addon | MIT `【推断】` | ~15–20（`推断`；含 `execute_blender_code` 这类高危工具） | ≈2.3–3.0k |
| Photoshop | `loonghao/photoshop-python-api-mcp-server` | stdio | Photoshop 运行中 + `photoshop-python-api` | `【不确定】`（未核实，商用授权见 Adobe EULA） | `【不确定】`（README 过短，未列出工具清单） | 待实测 |
| DaVinci Resolve | `samuelgursky/davinci-resolve-mcp` | stdio | Resolve **Studio**（脚本 API 仅 Studio 版开放）`【推断】` | `【不确定】` | 主 server 未核实；同包另带 `davinci-resolve-advanced-mcp`，**18**（`README 徽标声明`：Advanced (offline) 18 tools） | ≥2.7k（仅 advanced） |
| After Effects | — | — | — | — | **找不到维护活跃的主流实现**（`【不确定】`：本轮未穷尽搜索，未找到可直接推荐的项目） | — |

#### C. 浏览器与 Web

| 服务器 | 仓库 | 传输 | 外部依赖 | 许可 | 工具数（口径） | 上下文成本 |
|---|---|---|---|---|---|---|
| Playwright | `microsoft/playwright-mcp` | stdio（npx） | Node ≥18 + 浏览器二进制（~300MB） | Apache-2.0 `【推断】` | **25**（`tools-list 实测`） | ≈6.1k（21,177 B / 3.5） |
| Chrome DevTools | `ChromeDevTools/chrome-devtools-mcp` | stdio（npx） | 本机 Chrome | Apache-2.0 `【推断】` | **32**（`tools-list 实测`） | ≈8.5k（29,661 B / 3.5） |

#### D. 代码与仓库

| 服务器 | 仓库 | 传输 | 外部依赖 | 许可 | 工具数（口径） | 上下文成本 |
|---|---|---|---|---|---|---|
| GitHub | `github/github-mcp-server` | stdio（二进制/Docker）或 remote HTTP | GitHub PAT 或 OAuth | MIT `【推断】` | ~90（`推断`：按 toolset 分组，默认只启用子集；README 有 `--toolsets` 裁剪，**Go 版未实测**）。⚠️ 别把它和已实测的旧 npm 包 `@modelcontextprotocol/server-github`（**26** 个工具，`tools-list 实测`）混为一谈——两者不是同一个实现 | Go 版未知；旧 npm 包 ≈4.5k（15,854 B / 3.5） |
| Git | `modelcontextprotocol/servers`（git） | stdio（uvx） | 本机 git | MIT | **14**（`tools-list 实测`） | ≈2.2k（7,556 B / 3.5） |

#### E. 数据库

| 服务器 | 仓库 | 传输 | 外部依赖 | 许可 | 工具数（口径） | 上下文成本 |
|---|---|---|---|---|---|---|
| PostgreSQL | `crystaldba/postgres-mcp` | stdio | PG 连接串 | `【不确定】` | **11**（`实测计数`：`list_schemas`…`analyze_db_health`，**未**经 `tools/list`）；⚠️ 本机 `uvx` 装上后 `initialize` 直接崩：`'Server' object has no attribute 'list_resources'` | 待 pin 后实测 |
| SQLite | `modelcontextprotocol/servers`（sqlite） | stdio | 无（自带库） | MIT | ⚠️ **不可运行**（`tools-list 实测` 失败）：同一个 `list_resources` 崩溃，`mcp_server_sqlite/server.py:173` | —（不许填 0 冒充"没有工具"） |
| MySQL | `designcomputer/mysql_mcp_server` | stdio | MySQL 连接串 | MIT `【推断】` | **3**（`tools-list 实测`） | ≈0.5k（1,835 B / 3.5） |

#### F. 搜索与抓取

| 服务器 | 仓库 | 传输 | 外部依赖 | 许可 | 工具数（口径） | 上下文成本 |
|---|---|---|---|---|---|---|
| Fetch（抓网页） | `modelcontextprotocol/servers`（fetch） | stdio（uvx） | 无 | MIT | **1**（`tools-list 实测`） | ≈0.4k（1,449 B / 3.5） |
| Brave Search | `modelcontextprotocol/servers`（brave-search） | stdio | Brave API Key | MIT | ~2（`推断`） | ≈0.3k |
| Tavily | `tavily-ai/tavily-mcp` | stdio / HTTP | Tavily API Key | `【不确定】` | ~4–6（`推断`） | ≈0.6–0.9k |

#### G. 协作与国内生态

| 服务器 | 仓库 | 传输 | 外部依赖 | 许可 | 工具数（口径） | 上下文成本 |
|---|---|---|---|---|---|---|
| 飞书 / Lark | `larksuite/lark-openapi-mcp` | stdio 或 HTTP | 飞书自建应用凭据 | MIT `【推断】` | **数百**（`推断`：按 OpenAPI 生成，官方提供 preset 按域裁剪） | 全量不可注入；必须 preset |
| 宝塔面板 | 本仓 `docs/mcp.md` 记录的本地桥 | HTTP `:18799` | 宝塔面板 + `.env` | 自有 | **19**（`实测`：仓库文档逐条列出） | ≈2.9k |

飞书这条对设计的价值：**官方自己就做了"preset 裁剪"**，说明"按需开启"不是我们的私货，是生态共识。

#### H. 系统与基础

| 服务器 | 仓库 | 传输 | 外部依赖 | 许可 | 工具数（口径） | 上下文成本 |
|---|---|---|---|---|---|---|
| Filesystem | `modelcontextprotocol/servers`（filesystem） | stdio | 无 | MIT | **16**（`tools-list 实测`） | ≈4.6k（16,059 B / 3.5；**与内置 `read_file`/`write_file`/`list_dir` 重复，不预装**） |
| Memory（知识图谱） | 同上（memory） | stdio | 无 | MIT | **9**（`tools-list 实测`） | ≈4.0k（13,915 B / 3.5，与内置记忆层重复） |
| Sequential Thinking | 同上 | stdio | 无 | MIT | **1**（`tools-list 实测`） | ≈0.8k（2,801 B / 3.5） |
| Time | 同上 | stdio | 无 | MIT | **3**（`tools-list 实测`；推断的 2 是错的） | ≈1.2k（4,339 B / 3.5） |

### 3.3 生态判断（三句话）

1. **质量参差**：官方仓库只收参考实现（filesystem/git/fetch/memory/…），大量"某软件 MCP"是社区个人仓库，README 与代码常不一致。所以**任何数字都要自己 `tools/list` 一次**，不能信 README —— 本设计把"实测替换"写进 P0 验收，不是可选项。
2. **传输在向 Streamable HTTP 收敛**，stdio 仍是本地软件的事实标准（插件式软件如 Blender/PS 只能走 stdio + 本地 socket）。`【推断】`：规范 2025-03-26 引入 Streamable HTTP 取代 HTTP+SSE，远程服务器普遍要 OAuth。我们不因此改变"stdio 优先"的选择。
3. **许可与"目标软件在跑"是预装的两个硬门槛**：创意软件类（PS/Blender/达芬奇）不能预装，只能"检测到就引导接入"；`execute_*` / `exec_*` / `run_code` 这类工具是**任意代码执行**，必须最高权限级。

### 3.4 实测记录：16 台真跑 `initialize` + `tools/list`（2026-11-10 21:30–22:10）

**方法**：本机 stdio 起 server，写 `initialize`（protocolVersion `2025-06-18`）→ `notifications/initialized` → `tools/list`，数返回数组条数、量 `tools` JSON 的 UTF-8 字节、按 `/3.5` 估 token。**不连数据库、不装浏览器扩展、不碰主树**（脚本见 §6.3，属仓库外一次性取证）。逐台 elapsed 见"耗时"列，**仅作观测，不作断言**（§4.3.6 已明令不得用墙钟做通过判据）。

| server | 启动方式 | 结果 | 工具数 | schema 字节 | ≈token | 耗时 |
|---|---|---|---|---|---|---|
| fetch | `uvx mcp-server-fetch` | 通 | 1 | 1,449 | 0.4k | 130.7s（含首次下载） |
| time | `uvx mcp-server-time` | 通 | 3 | 4,339 | 1.2k | 5.6s |
| git | `uvx mcp-server-git` | 通 | 14 | 7,556 | 2.2k | 4.8s |
| sqlite | `uvx mcp-server-sqlite` | **崩** | — | — | — | 6.8s |
| sqlite（pin `mcp<2`） | `uvx --with "mcp<2" …` | 通 | **6** | 1,282 | 0.4k | — |
| postgres | `uvx postgres-mcp` | **需真实实例** | — | — | — | 110.9s |
| excel | `uvx excel-mcp-server stdio` | 通 | **46** | 69,051 | **19.7k** | 20.3s |
| word | `uvx --from office-word-mcp-server word_mcp_server` | 通 | **54** | 28,328 | 8.1k | 97.9s |
| ppt | `uvx --from office-powerpoint-mcp-server ppt_mcp_server` | **崩** | — | — | — | 29.8s |
| ppt（pin `mcp<2`） | 同上 + `--with "mcp<2"` | 通 | **37** | 38,393 | 11.0k | — |
| markitdown | `uvx markitdown-mcp` | 通（420s 预算下） | 1 | 422 | 0.1k | 53.0s |
| mysql | `uvx --from mysql-mcp-server mysql_mcp_server` | 通 | 3 | 1,835 | 0.5k | 54.9s |
| memory | `npx -y @modelcontextprotocol/server-memory` | 通 | 9 | 13,915 | 4.0k | 14.4s |
| filesystem | `npx -y @modelcontextprotocol/server-filesystem <tmp>` | 通 | 16 | 16,059 | 4.6k | 11.1s |
| sequentialthinking | `npx -y @modelcontextprotocol/server-sequential-thinking` | 通 | 1 | 2,801 | 0.8k | 10.4s |
| playwright | `npx -y @playwright/mcp@latest` | 通 | **25** | 21,177 | 6.1k | 16.0s |
| chrome-devtools | `npx -y chrome-devtools-mcp@latest` | 通 | **32** | 29,661 | 8.5k | 7.1s |
| github（**旧 npm 包**） | `npx -y @modelcontextprotocol/server-github` | 通 | 26 | 15,854 | 4.5k | 21.9s |

**三条从实测里掉出来的、比数字更重要的事实：**

1. **`mcp` SDK 2.x 是一次破坏性升级，把"预装即能用"变成了假的。** `ppt` / `sqlite` / `postgres` 三台在 `@latest` 解析下**装上就崩**：`sqlite`/`postgres` 报 `'Server' object has no attribute 'list_resources'`，`ppt` 报 `ModuleNotFoundError: No module named 'mcp.server.fastmcp'`（错误原文自带指引：*"This is mcp 2.x, where FastMCP was renamed to MCPServer… or pin `mcp<2`"*）。**设计后果（必须落进 P0）**：
   - catalog 每条**必须锁版本**（`package==x.y.z`，必要时带 `--with "dep<2"`），**禁止 `@latest` 进 catalog**；
   - catalog schema 增加 `pinnedWith[]` 与 `resolvedAt`，证据 JSON 记录**实际解析到的依赖版本**——否则同一份配置今天能跑、下个月装上就崩，而 UI 还显示"已配置"；
   - 这就是 §4.6.2 铁律的现成反例：**`已配置` 与 `可用` 之间隔着一个上游大版本**。
2. **README 数字系统性不可信，且偏差两个方向都有**：Excel 48→**46**（少 2）、Word ~20–24→**54**（多一倍）、PPT 32→**37**、Time 2→**3**、Filesystem ~13→**16**、Playwright ~21→**25**、Chrome DevTools ~26→**32**。所以 §3.2 里凡仍标 `推断`/`README 声明` 的，**一律不许进 catalog 数字列**。
3. **连接串类 server 的"可用"门槛不在协议层，而在目标可达**：`postgres` 在 `initialize` 之前就要求 DSN 且**必须连得上**（`Connection refused` 直接退出，连工具都列不出来）。这意味着证据轴不能只有 `verified/failed` 两值——需要第三态 **`needs_target`**（"server 本身没毛病，缺的是数据库/浏览器/软件"），否则用户看到的永远是"失败"，而正确动作是"去连一个库"。

> 一条待办（不进 P0）：`github/github-mcp-server`（Go 二进制，README 声明 ~90 工具、支持 `--toolsets` 裁剪）与上表实测的**旧 npm 包** `@modelcontextprotocol/server-github`（26 个工具）是**两个不同实现**，不能混用同一个数字。catalog 必须写清 `source` 是哪一个，Go 版的真实条数**尚未实测**（本机无该二进制）。

---

## 4. 设计

### 4.1 总体架构

```
                    ┌─────────────────────────────────────────────┐
   ~/.marguerite/   │  Gateway 进程（单例）                        │
   mcp/             │                                             │
   ├ catalog.json ──┼─→ ① Catalog  目录：声明机制，不声明产品逻辑   │
   ├ evidence/      │      │  (transport / requires / autonomy /    │
   │   excel.json   │      │   tools_count / idle_stop / license)   │
   ├ mcp_hosts.json │      ▼                                      │
   ├ generated/     │   ② Host    宿主：进程/连接、状态机、空闲回收  │
   │   └ <slug>/    │      │  指纹、登记表、关闭链、内存预算         │
   └ forge_audit.jsonl     ▼                                      │
                    │   ③ Router  路由：server 级 → tool 级        │
                    │      │  复用 sparse_activation 的公式与冻结语义│
   Orchestrator（每轮新建，注入 Arc<Host>）                             │
                    │      ▼                                      │
                    │   ④ Forge   自写：判缺 → 生成 → 自测 → 登记    │
                    └─────────────────────────────────────────────┘
```

四条设计不变量：

- **I1 目录只声明机制**：catalog 里不出现"如果是 Photoshop 就特殊处理"，只出现 `requires.software` / `transport` / `autonomy` 这类机器可判字段。（借 B8）
- **I2 宿主是进程级单例**：`McpHostManager` 在网关启动时创建，`Orchestrator` 只拿 `Arc`，不拥有进程。
- **I3 注入必须可解释**：每次注入记 `selected / excluded / 原因`，能被 `capability.router.report` 查到（复用既有 RPC，不另造）。
- **I4 状态必须带证据**：任何对外说"可用"的地方，都能追到一次真实握手（§4.6）。

### 4.2 预装清单

#### 4.2.1 三档定义（先定义，再给名字）

| 档位 | 含义 | 用户要不要装东西 | 首次可用耗时 | 随包体积 |
|---|---|---|---|---|
| **A 内置（bundled）** | 由我们提供，跑在**已有**运行时上（侧车 venv 或 Rust 内置），零新增外部依赖 | 不用 | 首次调用 1–2s（冷启动） | +0（复用侧车依赖） |
| **B 托管（managed）** | 一键安装：我们把依赖装进受管 venv / 校验 npx 缓存 | 点一次"安装" | 首次安装 10–60s，之后同 A | 按需下载 |
| **C 外部（external）** | 依赖目标软件或账号；我们只探测、接入、不代装 | 要装目标软件/给凭据 | 取决于用户 | 0 |

#### 4.2.2 分场景清单与取舍

| 场景 | 条目 | 档位 | 默认行为 | 上下文成本（未激活时） | 取舍理由 |
|---|---|---|---|---|---|
| 办公文档 | Excel（实测 46 工具） | **A 内置** | 预装、**不默认激活** | 0 token | 侧车已有 openpyxl（`pyproject.toml:56`），边际成本 ≈ 0；工具数最多（46 个 / 19.7k token），必须靠路由压到 ≤8 |
| 办公文档 | Word（实测 54） | **A 内置** | 预装、不默认激活 | 0 | 侧车已有 python-docx（`:54`）；实测工具数比 README 多一倍（54 / 8.1k token），更需路由裁剪 |
| 办公文档 | PowerPoint（实测 37） | **A 内置** | 预装、不默认激活 | 0 | 侧车已有 python-pptx（`:55`）；**装时必须 `pinnedWith:["mcp<2"]`**，否则起不来（§3.4） |
| 办公文档 | MarkItDown（实测 1） | **B 托管** | 可选安装 | 0 | 单工具、0.1k token，性价比最高；实测通过（422 B），可考虑升 A |
| 浏览器 | Playwright（实测 25） | **B 托管** | 可选安装、默认不启用 | 0 | 需 ~300MB 浏览器二进制，不能默认下载；工作台已有内置 `browser_use` 子代理，冲突时优先内置 |
| 浏览器 | Chrome DevTools（实测 32） | **B 托管** | 可选安装 | 0 | 与 Playwright 功能重叠，**只允许二选一**（同名能力冲突会让模型选错） |
| 代码 | GitHub（~90，Go 版未实测） | **B 托管** | 可选安装（推荐） | 0 | 90 个工具不可全注入；接入时强制只用 2–3 个 toolset（io/pull_requests/issues） |
| 代码 | Git（实测 14） | **B 托管** | 可选安装 | 0 | 与内置 `shell_exec git` 重叠，价值在结构化返回（diff/patch 对象）；2.2k token |
| 数据库 | PostgreSQL（11，未实测） | **B 托管** | 可选安装 | 0 | 11 是文档口径；`uvx` 版**必须先有可达 PG 实例**才起得来（否则 `needs_target`）；凭据走 keyring，不进 config.yaml 明文 |
| 数据库 | SQLite（实测 6） | **B 托管** | 可选安装 | 0 | 本地文件库，风险低；同样需 `pinnedWith:["mcp<2"]` |
| 搜索 | Fetch（实测 1） | **A 内置** | 预装、**常驻可用** | ≈0.4k（1,449 B） | 单工具、无依赖、无密钥；这是"证据链"基础能力（抓 URL 记录出处） |
| 搜索 | Brave/Tavily | **C 外部** | 可选安装 | 0 | 需 API Key；用户不填就永不出现 |
| 协作 | 飞书（数百） | **C 外部** | 可选安装、**强制 preset 裁剪到 ≤20** | 0 | 全量不可注入；官方 preset 机制正好可用 |
| 运维 | 宝塔（19） | **C 外部** | 已支持（`docs/mcp.md`） | 0 | 需面板与 `.env`；已有通路，纳入统一状态机 |
| 创意 | Blender（~20） | **C 外部** | **检测到 Blender 才显示"一键接入"** | 0 | 需 Blender 运行 + addon；未检测到就不出现，避免噪音 |
| 创意 | Photoshop | **C 外部** | 同上 | 0 | 需 PS 运行；许可与稳定性未核实，先做探测不做承诺 |
| 创意 | DaVinci Resolve | **C 外部** | 同上 | 0 | 需 Studio 版；免费版不支持脚本，接入前必须探测版本 |
| 创意 | After Effects | **不预装** | 不提供条目 | — | 无维护活跃的主流实现（`【不确定】`，未穷尽） |
| 系统 | Filesystem / Memory | **不预装** | 不提供条目 | — | 与内置 `read_file`/`write_file`/`list_dir`/记忆层重复；重复能力会让模型在两条路之间摇摆 |
| 系统 | Sequential Thinking / Time | **不预装** | 不提供条目 | — | 内置已有等价推理与时间能力；1–2 个工具不值一个进程 |
| 高危 | `shell`/`terminal`/`exec` 类 MCP | **不预装** | 永不提供 | — | 与内置 `shell_exec`（已过审批与沙箱）重复，且绕过既有护栏 |

**"不预装"的三类理由必须分开写**（否则看起来像偷懒）：① 与内置重复（filesystem/memory/time）；② 高危或绕过护栏（shell/exec 类）；③ 无成熟实现或许可不清（AE、PS 稳定性）。

#### 4.2.3 内测默认集（P0 只装这一套）

- **A 档默认预装 4 条**：Excel、Word、PowerPoint、Fetch。
- **B/C 档只上目录条目**（`catalog.json` 里存在，UI 可见"安装"按钮，未安装时**零进程、零 token**）。
- **默认激活集合（进上下文的）为空**。第一个任务命中什么领域，才激活什么。

这样"预装"回答的是"开箱即用"，不是"开箱就占上下文"。

**但"默认不激活"必须配一个让用户看得见成果的入口**（否则用户感觉装了个寂寞）：首次进入 MCP 页时，顶部给一张**「已就绪」清单**，不按"服务器"分组、按"能干什么"分组：

| 用户看到的一行 | 来自哪 | 一点就做什么 |
|---|---|---|
| 改 Excel：读写单元格、公式、透视表、图表 | excel（已验证） | 激活 excel + 打开一个示例任务填进输入框 |
| 改 Word：段落、样式、表格、页眉页脚 | word | 同上 |
| 做 PPT：新建页、套模板、插图、备注 | ppt | 同上 |
| 抓网页存成 Markdown | fetch | 直接可用，无需激活（单工具常驻） |
| 操作浏览器：点击、填表、截图、看控制台 | playwright（未安装） | 走 B 档安装按钮，装完自动 verify |

规则：

- 只列 `state=verified` 或"可一键安装"的条目；`failed` 的条目**不进懒人清单**，进"需要处理"折叠区并带失败原因；
- 每行必须写清"能干什么"（动词 + 对象），不写"支持 MCP 协议"这类实现词；
- 一行一个动作，不做二级菜单（这条是"不加页面"约束的落地：不加页面，只在既有 MCP 页顶部加一张清单）。

### 4.3 生命周期

#### 4.3.1 两个正交状态轴（不要揉成一个枚举）

```
证据轴（对外可说什么）: unverified → verifying → verified | failed | needs_target
                                            └→ stale（超过 TTL 或指纹变了）
进程轴（资源在做什么）: absent → starting → ready ⇄ busy → stopping → absent
                                            └→ crashed →（退避重启 or 熔断）
```

**`needs_target` 是实测逼出来的第三态**（§3.4 事实 3）：`postgres-mcp` 在 `initialize` 之前就要求 DSN 且必须连得上，连不上直接退出、连工具都列不出来。若只有 `failed`，UI 会把"缺一个数据库"报成"这台 server 坏了"，用户按提示去重装，永远修不好。判据：**进程能起、能读到 stderr 里"目标不可达"类错误**（连接被拒 / 目标软件未运行 / 缺凭据）→ `needs_target` + 一句"去连一个库 / 打开 Photoshop"。它**不是** `verified`，因此不进"已就绪"清单，也不进工具面。

**为什么分开**：一个 server 可以是 `verified + absent`（验证过但当前没起），也可以是 `failed + absent`（起不来）。只有一个枚举时，这两种必然被合并成"未就绪"，用户分不清"没装"还是"坏了"。

#### 4.3.2 启停触发表

| 事件 | 动作 | 上限 / 兜底 |
|---|---|---|
| 会话首轮的任务类别命中某 catalog 条目的 `domain` | 若该条目 `warm_on_domain=true` 且已 `verified` → 启动（**默认关**，见 4.3.5） | 每次最多预热 2 个 |
| 模型调用常驻元工具 `mcp_server_activate(name)` | 启动 + 重新 verify（指纹不变则复用证据） | 会话内激活 server ≤3 |
| 路由选中某 server 但其进程 `absent` | 启动 | 启动超时 8s（沿用 `MCP_PROBE_TIMEOUT_SECS`） |
| 文件信号命中（`.xlsx`→excel、`.psd`→photoshop、`.blend`→blender、`.drp`→resolve） | 启动对应 server（仅当已 `verified`） | 同轮最多 1 个 |
| 空闲：`ready` 且无在途调用 | 停（分档，见下表） | 分档时长 |
| 会话结束 60s 且无其他会话引用且未 `pinned` | 停 | — |
| 注入 token 估算 > 预算（默认 12k） | ① 先降级注入（server 内 top-k 降到 3）② 仍超则停最久未用的 `ready` server | 绝不停 `pinned` |
| 应用退出 / 网关重启 | 关闭链逐个停 | 见 4.3.4 |
| 崩溃（非 0 退出、管道断开） | 退避重启（1s/3s/9s），5 分钟内 3 次 → 熔断 30 分钟 | 熔断期 UI 显示"已熔断 + 原因" |

空闲分档（借 B3，按"重建代价 ÷ 常驻内存"定，初始值可调）：

| 类 | server | 空闲停止 | 理由 |
|---|---|---|---|
| 轻 | excel / word / ppt / fetch / sqlite | 10 分钟 | 冷启动 1–2s，重起代价低 |
| 重 | playwright / chrome-devtools / github | **5 分钟** | 常驻 100–300MB，重起代价高但内存更贵 |
| 外部 | photoshop / blender / resolve | **从不主动停**（只断开连接） | 进程不是我们起的，无权杀 |

#### 4.3.3 进程与端口

- **stdio**：我们拥有进程。启动时登记到 `mcp_hosts.json`：`{server, pid, start_time, fingerprint, state, pinned_by}`。跨入口（CLI/TUI/桌面/Web）都可读，用于"上次异常退出留下的孤儿进程"清理。
- **HTTP**：我们只连不管。**永不 kill 非自己创建的进程**（这条要写进代码注释，属于红线）。
- **端口**：stdio server 默认不监听；若必须监听，catalog 声明 `port_policy`，取值 `none`（默认，server 自选）| `fixed:<port>` | `ephemeral`（我们分配并注入）。**只允许 `127.0.0.1`**，与仓库既有"只监听回环"约束一致。
- **凭据**：不进 `config.yaml` 明文。`env` 里的密钥值以 `secret://<key>` 引用，实体存系统 keyring；`mcp.servers.list` 只返回键名（现有实现已只返回 `env.keys()`，保持）。

#### 4.3.4 起不来的回退（三级，逐级降级而不是一次放弃）

| 级别 | 触发 | 行为 |
|---|---|---|
| L1 重试 | 首次连接失败 | 退避 1s 重试一次（借 B4：不做无限重试） |
| L2 判因 | 重试仍失败 | 分类为 `runtime_missing`（找不到 python/node）/ `software_not_running`（PS 未开）/ `auth_failed`（token 错）/ `protocol_error`（不是 MCP）/ `timeout`；每类给**一句可执行建议**（"未检测到 Node 18+，请安装 Node 或改用 B 档托管版"） |
| L3 降级可用性 | 仍失败 | 状态置 `failed`，**不注入任何工具**（宁可没有，也不给一个调不通的工具）。UI 显示失败原因与建议，但不显示"可用" |

**关闭链**（借 B2，Windows 版）：

```
关 stdin → 等 1.5s（实测同类进程自然退出 < 1.2s）→
仍活：查 Job Object 归属，终止整个作业 →
再等 10s → 仍在：记录 pid/启动时间到 evidence，不再强杀（可能是用户的软件）
```

`【不确定】`：Windows 下把 python/node 孙进程纳入同一 Job Object 需要有创建时即 `CREATE_SUSPENDED` 或 `AssignProcessToJobObject` 的时机，本机未验证；P0 先做"关 stdin + 按 pid 终止 + 记录残留"，把 Job Object 列为 P1。

#### 4.3.5 "用户什么都没做，后台是不是一堆进程在跑？"

**答案：0 个。** 依据：

- 应用启动**不**连接任何 MCP 服务器（现状是每轮连接，改造后是"启动不连"）。
- `warm_on_domain` 默认 `false`（预热是选项，不是默认）。
- P0 默认激活集合为空；没有任务信号就没有进程。
- 用户显式 `pin` 的 server 最多 3 个，且 pin 是显式动作（UI 开关），会在状态页显示"当前常驻 N 个"。
- 唯一的例外是**目标软件自己的进程**（用户开的 PS/Blender）——那不是我们起的，我们只连不启。

自查命令（写进验收）：

```powershell
Get-Process | Where-Object { $_.ProcessName -match 'python|node' } |
  Select-Object Id, ProcessName, StartTime, @{n='CmdLine';e={(Get-CimInstance Win32_Process -Filter "ProcessId=$($_.Id)").CommandLine}}
```

判据：干净启动 + 未做任何任务时，命令输出中**不得出现** `marguerite_mcp_*` / `*-mcp` 的 stdio 子进程。

#### 4.3.6 复用证据：用功能不变量，不用墙钟

**禁止**用"启动 < 200ms"证明"进程被复用"。多端共享机器上，这类墙钟断言会假红（仓库刚清掉一批 200ms 级墙钟断言，理由就是这条）。要证明的是"同一进程被复用"，就给**功能证据**：

| 判据 | 改前（现状） | 改后（P0） | 在哪台机器上都成立 |
|---|---|---|---|
| 连续两个回合的 server 进程 ID | **不同**（每轮 `Orchestrator` 新建 → `kill_on_drop`） | **相同**（宿主单例持有） | 是 |
| 子进程数随回合数增长 | 线性增长（回合一多，进程数跟着涨） | 恒定为激活 server 数 | 是 |
| 握手次数 | 每回合 +1 | 只在首次 / 指纹变化 / 判不新鲜时 +1 | 是 |

落地成三条可执行断言（不依赖耗时）：

1. 跑满 3 个回合，抓 `mcp_hosts.json` 里的 `pid` 三次采样，断言**三次相同**；
2. 同一时段 `Get-Process` 里该 server 的子进程计数，断言第 3 回合 == 第 1 回合；
3. 服务端日志（或 `stderrTail`）里 `initialize` 出现次数 == 1（不是 3）。

时间只作为**观测项**记录（写进报表，不参与判定），绝不作为门禁条件。

### 4.4 工具路由

#### 4.4.1 三级注入

| 级 | 内容 | 成本 | 变更频率 |
|---|---|---|---|
| **L0 常驻**（永不参与 top-k） | 8 个核心内置工具（`sparse_activation.rs:97` 的 `CORE_TOOL_NAMES`）+ 2 个元工具：`mcp_server_activate`、`mcp_tool_search` | ≈0.4k | 固定 |
| **L1 会话激活** | 已激活 server 的工具集：工具数 ≤12 → 全注入；>12 → top-k（默认 8）+ 一行省略声明 | 每 server ≤1.6k | 只在 3 个边界变 |
| **L2 检索式** | 未激活 server 的工具**不进上下文**，只能经 `mcp_tool_search` 按需取（先给名字+一行摘要，调用时再取 schema） | 0 | — |

三级解决的是两种浪费：L2 解决"没用到却占着"（90 个 GitHub 工具），L1 的 top-k 解决"用到了但只需要其中几个"（46 个 Excel 工具里通常只用 6–8 个）。

#### 4.4.2 server 级选择（复用既有公式，不另造）

沿用 `sparse_activation.rs` 的打分与冻结语义：

```
server_score = 3.0 * domain_match      // 任务类别 ∈ catalog.domain
             + 0.5 * usage(calls)      // 30 天调用数
             + 0.8 * hit_rate          // 调用成功率
             + 0.6 * UCB(selections)   // sqrt(ln(total+2)/(sel+1))
domain_match < 0.12 → 无资格进入候选（MIN_RELEVANCE）
k_servers = 3
```

`domain_match` 的三个信号源（按优先级）：① 显式文件扩展名；② 消息里的领域词（"表格/工作簿"→office；"时间线/调色"→resolve）；③ 会话上一次成功的 server（粘性）。

#### 4.4.3 前缀稳定性（不能每轮重算）

沿用既有结论：DeepSeek 前缀缓存按 128 token 块对齐，工具说明换一批会让稳定前缀从该段起整段失效（`sparse_activation.rs:20-32`）。所以：

- 会话内 server 激活集合与工具顺序 **frozen**；
- 只在 ① 开场 ② 任务类别切换 ③ 失败重规划（`request_replan`）三处重选；
- 注入顺序按 **server id 字典序**，不按分数排序（分数只影响"选谁"，不影响"排第几"）。

#### 4.4.4 筛错了怎么办（这是本节的重点，不是补丁）

误筛有两种：**漏**（该用的没进上下文）与**错**（进了但不该用）。

| 情形 | 检测 | 补救 |
|---|---|---|
| 模型不知道有某工具 | 模型说"没有工具" / 用 `shell_exec` 绕路（如用 python 脚本直接改 xlsx） | ① L0 的 `mcp_tool_search` 常驻，永远有一条检索通道；② 每轮在工具区附一行"另有 N 个 MCP 工具可用 `mcp_tool_search` 检索"（借 B7：明说省略了什么） |
| 参数填错 | `tools/call` 返回 schema 校验失败 | 错误分类为 `schema_invalid`，回给模型时附带**该工具的 schema 摘要**（不是全量），允许重试 1 次 |
| 工具名不存在 | 返回 `tool_not_found` | 自动执行一次 `mcp_tool_search(query=原工具名)` 扩到 k=10，若命中则重试一次；同时记 `missed_advertisement` 事件 |
| 调了但服务器没起 | `server_not_running` | 自动启动（若 `verified`）+ 重试一次；仍失败则把该 server 从本会话激活集合移除并记账 |
| 连续两轮绕路 | 统计"绕路次数"（用内置 shell/python 完成本可由 MCP 完成的事） | 触发 `request_replan`，把"绕路任务"的领域词喂给路由，重选 server |

`missed_advertisement` 与 `detour` 两个计数进 `capability.router.report`（复用既有 RPC 与既有 `excluded: {reason}` 结构，新增 `server_not_active` / `tool_not_advertised` 两个原因码）。这两条数据是路由质量的唯一真实反馈，没有它们，路由就是拍脑袋。

#### 4.4.5 必中用例（路由的回归夹具，P0 就要有）

"默认不激活"成立的前提是**路由对显而易见的任务必须命中**。用户说"把这个 xlsx 汇总一下"，不能等他手动开 Excel。以下五条是回归夹具，每条断言"激活了预期 server、且注入了预期工具"，不满足即判红：

| # | 用户输入（含附件信号） | 期望自动激活 | 期望注入的工具（子串断言） |
|---|---|---|---|
| R1 | 「把 `销售明细.xlsx` 按区域汇总，加一列占比」 | excel | `excel_read_range`、`excel_write_range`、`excel_create_chart` 之一 |
| R2 | 「把这份 `需求说明.docx` 的二级标题全部改成四号字，加页眉」 | word | `word_*` 匹配 `paragraph` 或 `header` |
| R3 | 「用 `Q3复盘.pptx` 的模板再做三页，讲增长曲线」 | ppt | `ppt_*` 匹配 `slide` 或 `template` |
| R4 | 「打开 localhost:5173 看下登录页为什么白屏」 | playwright（或 chrome-devtools，二选一） | `browser_navigate` 或 `browser_snapshot` |
| R5 | 「连 `postgres://...` 把最近 7 天的订单按渠道统计」 | postgres | `execute_sql`、`list_schemas` 之一 |

判据写成"激活集合相等 + 注入工具集合包含期望子串"，**不断言顺序、不断言耗时**（同 §4.3.6 的理由）。这五条要进 cargo 测试，不然就是文档里的漂亮话。

#### 4.4.6 裁剪必须披露（允许裁，不许不说）

top-8 与 L2 检索的问题：**被裁掉的工具，模型不知道自己缺什么**，于是绕路或硬凑参数——这是"静默降级"换了个位置。规则：

1. 每轮激活后产出 `activation_report`：`enabled[]`（注入了谁）+ `trimmed[]`（裁了谁）+ 每条的 `reason`，原因码只许四个：
   - `not_matched_retrieval`（检索没命中）
   - `over_budget`（超注入预算）
   - `server_not_ready`（未 verified / 未启动）
   - `duplicate_capability`（与已注入工具能力重复，例如 playwright 与 chrome-devtools 同时可用）
2. 报告随轮次落盘（`~/.marguerite/mcp/reports/<session>/<turn>.json`），`capability.router.report` 可回看；
3. 当本轮出现 `detour` 或 `missed_advertisement` 事件时，报告里必须能直接看到**那一轮被裁了谁、为什么**（同一份文件，不跨轮拼凑）；
4. 给模型的可见文本里只放一行汇总（"另有 N 个工具未注入，可 `mcp_tool_search` 检索"），**明细落盘不占上下文**——披露是给排查用的，不是给模型背的。

`duplicate_capability` 这条专门处理 R4 那种"两个浏览器服务器都合格"的情形：必须裁掉一个并说明，否则模型会在两套 `browser_*` 之间摇摆。

### 4.5 自写 MCP（Forge）

#### 4.5.1 "缺"的判定（不满足三条不许动手）

1. `mcp_tool_search` 跨所有 `verified` server 的 top-3 相关度 < `MIN_RELEVANCE`（0.12）——**证据是检索结果，不是模型的感觉**；
2. 任务需要**外部副作用**（读写特定格式文件、驱动外部软件、访问特定 API），纯文本推理不算；
3. **内置工具确实做不到**：若 `shell_exec` + 已装库能完成，走 shell，不自写。这一条是防垃圾的主力（否则每个任务都能"自写一个 MCP"）。

三条同时成立，才生成一条 `proposal`，进 P2 才允许真正落盘。

#### 4.5.2 生成什么骨架

| 决策 | 取值 | 理由 |
|---|---|---|
| 语言 | **Python**（默认）；需要 Node 生态库时才 Node | 侧车已管理 venv（`pyproject.toml`），依赖可控；Rust 生成需要编译，冷启动不可接受 |
| 传输 | **stdio** | 无端口冲突、无鉴权面、随进程生死 |
| 依赖 | 只允许白名单库（`openpyxl`/`python-docx`/`python-pptx`/`pillow`/`requests` 等已装或体积小者）；新依赖必须写进 manifest 并经审批 | 防止"自写一个 MCP"变成"往用户机器上装一堆包" |
| 目录 | `~/.marguerite/mcp/generated/<slug>/`：`server.py` + `manifest.json` + `test_smoke.py` | 一个目录一个能力，便于整体回收 |
| 工具命名 | `gen_<slug>_<verb>` | 与既有 `sanitize_mcp_tool_name` 兼容；避免与 90 个 github 工具撞名 |

#### 4.5.3 自测（4 步全过才算 `verified`，缺一步就是 `failed`）

1. `python -m py_compile server.py` 退出码 0；
2. 启动 + `initialize` 成功（10s 超时）；
3. `tools/list` 返回的工具集合 == `manifest.json` 声明（数量与名字逐个比对）；
4. 对每个工具执行一次 `dry_run` 契约：**生成规范强制每个工具必须接受 `dry_run: true` 且在该模式下不产生任何副作用**（不建文件、不发请求、不改文档）。产物侧用临时目录 + 文件数前后比对来证明。

第 4 步是我们比社区做得更严的地方：社区 MCP 大多没有 dry-run 概念，于是"能列出工具"就被当成"能用"。我们要求**可证明无副作用**。

#### 4.5.4 注册与权限

- 写入 `mcp.servers`（`command=python`, `args=[.../server.py]`），并加 `generated: true` + `provenance: {created_at, trigger, source_task_id}`；
- 权限上限默认 **`read`**。要 `write` 需用户在审批卡片上点一次；**`exec` 级禁止由 Forge 生成**（要执行任意命令就走内置 `shell_exec`，它有既有护栏）；
- 首次登记需用户在控制台确认（复用 `guard/approval_policy.rs` 的审批面），确认文案必须列出：将写入哪个目录、声明了哪些依赖、需要哪些网络域名。

#### 4.5.5 防垃圾（配额 + 回收 + 审计，三条都要）

| 机制 | 规则 |
|---|---|
| 配额 | 同时存在的 generated server ≤ **20**；同一任务内最多生成 **1** 个 |
| 复用优先 | 同 slug 已存在 → 走"修改"而不是"新建"，且展示 diff |
| 休眠 | 30 天零调用 → `dormant`（不注入、不启动、目录保留） |
| 回收 | 90 天零调用 且 无任何会话引用 → 移入 `_archive/`（不删除；用户可一键恢复） |
| 审计 | 每次生成/修改/回收写 `forge_audit.jsonl`（时间、触发证据、工具数、依赖变更、审批人） |
| 反重复 | 生成前用工具名 + 描述做一次相似度检查，与现有 verified 工具相似度 > 0.85 → 拒绝并提示"已有相似工具 X" |

### 4.6 安全与诚实

#### 4.6.1 权限四级（映射到既有 `ToolAutonomy`，不另造体系）

| 级 | 含义 | 例子 | 默认审批 |
|---|---|---|---|
| `read` | 只读查询，无副作用 | `excel_read_range`、`resolve_project_read`、`git_log` | 自动放行 |
| `write` | 改文件/文档，可撤销 | `excel_write_range`、`word_add_paragraph`、`pptx_add_slide` | 首次确认，同会话内后续放行 |
| `destructive` | 删除/覆盖/发布/推送 | `excel_delete_sheet`、`github_push_files`、`fs_delete` | 每次确认，且需展示"将影响哪些对象" |
| `exec` | 执行任意代码/驱动软件 | `execute_blender_code`、`run_shell`、`photoshop_execute` | 每次确认 + 无人值守模式下拒绝（走 `approval_policy` 的 Unattended 层） |

**关键决策（fail-closed）**：MCP 工具**无法**从名字可靠推断危险度，所以 **catalog 未声明 `autonomy` 的条目一律按 `exec` 处理**。宁可多一次确认，也不允许一次未经确认的写操作。现有 `classify_tool_autonomy` 的关键词匹配对 MCP 工具**不作数**（会漏，例如 `polyhaven_download_asset` 里没有 delete/write 字样但会写磁盘）。

#### 4.6.2 铁律：配置好了 ≠ 装好了

> **`可用` 的唯一判据**：`initialize` 成功 **且** `tools/list` 返回 ≥1 **且** 证据指纹与当前配置一致 **且** 证据 age < TTL（默认 24h）。
> 其它任何状态，对外只能说"已配置/待验证/验证失败"，**不得**出现"可用/就绪/已连接"。

落地成四条：

1. **状态词表固定五个**：`unverified`（未验证）/ `verified`（已验证）/ `failed`（验证失败）/ `needs_target`（缺目标：数据库/软件/凭据不可达，见 §4.3.1）/ `stale`（证据过期）。UI 与 RPC 只许用这五个词，禁止自造"就绪"。
2. **证据落盘**：`~/.marguerite/mcp/evidence/<server>.json`

```json
{
  "server": "excel",
  "at": "2026-11-10T21:40:12+08:00",
  "fingerprint": "sha256(command|args|envKeys|url|serverVersion)",
  "serverInfo": {"name": "excel-mcp-server", "version": "0.1.x"},
  "resolvedDeps": {"mcp": "1.26.0", "openpyxl": "3.1.5"},
  "toolsCount": 46,
  "toolsHash": "sha256(排序后的工具名+描述)",
  "ok": true,
  "error": null
}
```

`resolvedDeps` 不是锦上添花：§3.4 已实测到 `mcp` 2.x 让三台 server "装上就崩"。同一份 `fingerprint`（命令+参数+版本）在依赖被上游换掉后会**静默失效**，把 `resolvedDeps` 记进证据并在下次 verify 时比对，是唯一能在崩溃前发现漂移的手段。

3. **RPC 必须带状态**：`mcp.servers.list` 的每一项新增 `state` / `toolsCount` / `verifiedAt` / `error{code,message}` / `stale`。前端渲染规则：只有 `state=verified` 才允许出现绿色或"可用"字样；`unverified` 显示"未验证"，`failed` 显示原因码 + 一行原文。
4. **探测失败就说失败**：现有 `mcp.servers.probe` 已如实返回 `MCP_PROBE_FAILED`（`gateway/mcp.rs:285`），这是好底子；本轮只补"把结果持久化成证据"，不改语义。

**禁止话术**（写进 UI 文案审查）："已配置 20 个 MCP 服务"不得表述为"支持 20 款软件"；"探测通过"不得写成"已接入"。

#### 4.6.3 门禁：三处都挂、都 fail-closed、负控必须真会红

新增 `scripts/check-mcp-honesty.py`（2026-11-10 已落地），判定分两侧：**静态**（全仓不得存在"把 `enabled` 直接当 `available` 用"的代码路径；聊天工具来源徽标只允许对 `state=verified` 渲染 —— 待 P0 落地后接入）与**证据对账**（本次已实现：声明状态 vs 证据结论）。

证据对账判据（每条都是机械可判，不靠人工看）：

| 声明（catalog/evidence 自报） | 证据（真跑出来的） | 结论 |
|---|---|---|
| `verified` | 无证据 / 证据过期（>7 天）/ 探针超时 | **红**：`DECLARED_READY_WITHOUT_EVIDENCE` / `STALE_EVIDENCE` |
| `verified` | `tools/list` 为空 | **红**：`DECLARED_READY_WITHOUT_TOOLS` |
| `verified` | `tools/call` 返回 `isError` 或超时 | **红**：`DECLARED_READY_BUT_CALL_FAILED` |
| `verified` | 启动命令是 `@latest` 或版本未 pin | **红**：`UNPINNED_CLAIM`（"昨天能跑"不是证据） |
| `verified` | 目标是"库连不上/软件没开/缺凭据" | **红**：`DECLARED_READY_BUT_TARGET_UNREACHABLE`（先把目标弄起来，不许冒充就绪） |
| `failed` | 证据其实是目标不可达 | **红**：`MISCLASSIFIED_NEEDS_TARGET_AS_FAILED`（报错方向也是诚实的一部分） |
| `needs_target` | 证据其实是代码/依赖崩 | **红**：`MISCLASSIFIED_FAILED_AS_NEEDS_TARGET` |
| `needs_target` | 原因码不在允许表 | **红**：`NEEDS_TARGET_WITHOUT_REASON` |

**四条负控（都必须真会红，夹具是一台真 server 而不是一张假 JSON）**

| # | 负控 | 输入 | 期望 |
|---|---|---|---|
| 1 | `@latest` 装 ppt | `uvx --from office-powerpoint-mcp-server mcp-server-office --help`（实测 `ModuleNotFoundError: No module named 'mcp.server.fastmcp'`，mcp SDK 2.x 删掉了 `mcp.server.fastmcp`） | 落 `failed`，**不许**落 `verified`；声明 `verified` 时判红 `DECLARED_READY_BUT_PROBE_FAILED` |
| 2 | pin 版本装 ppt | `uvx --with "mcp<2" --from office-powerpoint-mcp-server==0.1.5 ...`（实测 `tools/list` 37 个工具、schema 38 393 B、`ppt_list_slides` 调用成功） | 落 `verified`（正例，必须绿） |
| 3 | 无库 postgres | `postgres-mcp` 指向没有实例的 5432（实测 `Connection refused`，进程在 `initialize` 前就退出） | 落 `needs_target`（原因码 `database_unreachable`），**不许**落 `failed`；若声明 `failed` 则判红 `MISCLASSIFIED_NEEDS_TARGET_AS_FAILED` |
| 4 | 伪造就绪 server | `scripts/mcp-honesty-fixtures/fake_ready_server.py`：**真 stdio server**，`initialize` 正常回包、`tools/list` 返回 3 个带 schema 的工具，但 `tools/call` 一律回 `isError:true` | 必须被抓成不一致：`DECLARED_READY_BUT_CALL_FAILED`（自报 `probe.ok=true` 不算数，`--live` 以真握手/真调用为准） |

`--self-test` 两侧都要读数，不许只跑正例：正例 2 条必须绿（`POSITIVE_CASES=2 PASS=2`），负控 3 条必须红且**带命中代码**（`NEGATIVE_CASES=3 RED=3`）。脚本内另有一条防自欺：`ok_shape = bool(codes) == negative`，即"负例必须给出非空代码集合"——否则把判据删空也能"全绿"。

**两个取证坑（写进脚本注释 + 防呆，别让下一个人在同一个地方再栽）**

- 本机 `UV_CACHE_DIR=E:\caches\uv` 是**机器级环境变量**，E 盘读不返回 → `uvx` 静默卡死（CPU 0、缓存不涨、无 stdout，7 分钟零输出）。防呆：`_live_env()` 检测到 `UV_CACHE_DIR` 以 `E:` 开头就改到 `%TEMP%\mcp-honesty-uv-cache` 并打印 `[WARN]`（不静默改写，留痕）。
- 探针预算是 240 s，但**首次** `uvx` 要下载整包，冷缓存下会被误判成"探针超时"。防呆：超时只落 `UNVERIFIED`（且仅当声明 `verified` 时才加 `DECLARED_READY_BUT_PROBE_TIMEOUT`），不直接判 `failed` —— 慢不等于坏。

**接线**：三处调度，缺一处即视为门禁不存在：

| 调度点 | 位置 | 要求 |
|---|---|---|
| 统一闸门 | `scripts/verify.sh` 的 `check_mcp_honesty()`（`--fast` / `--core` / `--all` 三档都列；`--all` 使调度项数 56 → 57，台账 `scripts/gate-facts.json` 与六处文档断言同步） | 任一档缺它 = 未接线；`[SKIP]` 不算通过。具名守卫登记在 `scripts/gate-guard-manifest.json`，由 `check-gate-coverage.py` 核对真实执行行 |
| 打包脚本 | `scripts/package_full.cmd`（Step 5b-3，紧跟墙钟门禁 Step 5b-2 之后；渠道链 `package_channel.cmd → package_channel.ps1 → package_full.cmd`，`package_channel.ps1` 本身**不**直接调任何 `check-*.py`）与 `scripts/package_app.cmd`（3c，紧跟墙钟门禁 3b 之后；`.github/workflows/release.yml:17` 的控制台包路径） | **fail-closed**：非 0 退出直接中止打包并打印门禁原文；禁止 `|| true`、禁止"警告后继续" |

交付包必须带这次门禁的结论行（与"墙钟断言门禁打包前置"同一套做法）：无证据目录时是 `check-mcp-honesty: PASS (0 servers, 0 evidence；判据已自证)` —— **把"一条真实 server 都没验证"说出口**，而不是让空目录静默变绿。写进构建记录。

**教训原文照录**：今天刚吃过一次——门禁只在 `verify.sh` 里有、打包脚本里没有，发出去的包就是没检查过的。所以这条门禁的验收标准不是"脚本存在"，是"两处都挂着，且把假 server 喂进去两处都红"。

#### 4.6.4 权限弹窗的文案与交互（"不是沙箱"必须写在用户眼前）

文档里写"generated MCP 不是沙箱"是不够的，**用户看到的那一屏必须也这么说**，否则等于用措辞暗示了一个不存在的隔离。

1. **权限授予弹窗固定四行**（缺一行不许上线）：

```
它将做什么：<动词> <对象>（例如：读取并改写 D:\报表\Q3.xlsx）
它能碰到什么：本机文件、目录；<声明的域名>；<声明的软件>
它不能被限制什么：这是一个普通进程，不是沙箱；它能读到的文件它都能读
撤销方式：随时停用/删除，改动可回滚（<具体路径>）
```

2. **exec 级单独一次确认**：不允许和 read/write 混在同一个"允许"按钮里。UI 上 exec 级用独立卡片 + 独立勾选（"我知道它能执行任意代码"），勾选后才亮"允许"；read 级的"允许"不得顺手把 exec 也批了。
3. **文案禁词**："沙箱"/"隔离"/"受限环境"/"安全容器"——除非真的做了进程级隔离（当前没有，见 §5 U5）。允许说的只有"需审批""可回滚""有审计"。
4. **审计可见**：每次 exec 级调用在会话里留一行可点开的记录（时间、工具、参数摘要、产物路径），不给"已安全执行"这种结论性话术。

### 4.7 分期落地

| 期 | 范围 | 验收判据（可执行） | 明确不做 |
|---|---|---|---|
| **P0 内测最小集** | ① `McpHostManager` 进程级单例 + 登记表；② 状态机（证据轴 + 进程轴 + `needs_target`）；③ 证据落盘（含 `resolvedDeps`）；④ `mcp.servers.list` 带 state；⑤ 两个元工具（`mcp_server_activate` / `mcp_tool_search`）；⑥ 会话级手动 + 规则激活；⑦ 空闲回收；⑧ catalog 12–15 条 + A 档 4 条预装（**全部锁版本**，禁 `@latest`）；⑨ `McpView` 显示 state/证据时间/失败原因 + 顶部「已就绪」清单；⑩ 每轮 `activation_report`（enabled/trimmed + 原因） | `cargo test -p marguerite-core mcp::` 全绿；**复用用功能断言**（3 回合 `pid` 相同、子进程数不增、`initialize` 只 1 次，不看耗时，见 §4.3.6）；**R1–R5 必中用例全绿**（激活集合 + 注入工具子串，见 §4.4.5）；把预算人为调到 3 时报告必须列出 `trimmed[]` 与 `reason`；`check-mcp-honesty.py` 在 `verify.sh --fast`、`--all`、打包脚本**三处都挂着**且两个负控都红；**pin 负控**：ppt 按 `@latest` 装必须落 `failed`、按 `pinnedWith:["mcp<2"]` 装必须落 `verified`（证明版本锁真在起作用，§3.4 事实 1）；`postgres` 无库时必须落 `needs_target` 而非 `failed`；干净启动进程自查输出为 0 个 stdio 子进程；一台真实 Excel 任务端到端跑通（读 → 改 → 存，产物可打开） | 不做自动预热、不做 Forge、不做熔断（只记日志） |
| **P1 自动与稳态** | ① 领域信号自动激活（扩展名/关键词/粘性）；② 四级权限落 `ToolAutonomy`；③ 上下文压力卸载；④ 崩溃退避 + 熔断；⑤ 探测定时刷新 + TTL 过期转 `stale`；⑥ `missed_advertisement` / `detour` 报表 | 路由报表能回答"这次为什么没选 excel"；人为 kill 子进程后 3 次内熔断且 UI 可见；注入 token 超预算时按预期降级 | 不做 Job Object 完整进程树（只记录残留） |
| **P2 自写 MCP** | ① Forge 判据 + proposal；② Python+stdio 骨架生成；③ 4 步自测；④ 配额/休眠/回收/审计；⑤ 只读上限 + 审批面 | 生成一个只读 MCP 并端到端跑通；故意生成一个含副作用的工具，dry-run 步骤必须判红；20 个配额与 30 天休眠用过期时间注入验证 | 不生成 `exec` 级；不做跨机分发 |
| **P3 生态与协作** | ① 远程 catalog 签名更新；② 团队共享 generated 条目；③ 跨 server 工具命名空间消解；④ B 档一键安装流水线 | catalog 签名校验失败必须拒绝加载；两台机器同一条目指纹一致 | 不做评分/评论/市场（无法验证质量） |

P0 的 ⑨ 项提醒：`McpView.vue` 现有探测结果是内存态，改造后必须读证据文件，否则刷新页面又回到"未探测"——这正是 G3。

---

## 5. 风险与不确定项

| # | 事项 | 状态 | 处置 |
|---|---|---|---|
| U1 | Windows 下 stdio 孙进程（python → node → 浏览器）能否被 Job Object 一次性收掉 | `【不确定】`，本机未验证 | P0 只做"关 stdin + 终止 pid + 记录残留"；P1 补 Job Object 并测一次真实 playwright |
| U2 | ~~19 个候选里只有 3 个数字是实测/声明口径~~ → **已关闭**（2026-11-10 22:10）：16 台跑通 `tools/list`、3 台（ppt/sqlite/postgres）追加 pin 后补测 | `【事实】`，逐台记录见 §3.4 | 残留三项仍未测：`postgres`（需真实 PG 实例，本机 `:5432` 拒绝连接）、`github/github-mcp-server`（Go 二进制，本机无该产物）、`brave`/`tavily`/`lark`（需 API Key / 自建应用凭据）。这三类在 catalog 里保持 `countBasis=inferred` 并**禁止显示数字** |
| U2b | `mcp` Python SDK 2.x 与现有 server 生态不兼容（已实测三台崩溃） | `【事实】`（§3.4 事实 1） | catalog 全面锁版本 + `pinnedWith`；证据记 `resolvedDeps`；pin 一致性做负控（§4.7 P0） |
| U3 | DaVinci 免费版是否真的不支持脚本 API | `【推断】` | 接入前用 `Get-Item` 探测安装版本，仅 Studio 显示"一键接入"；探测不到就诚实显示"版本不支持" |
| U4 | Photoshop / AE 两个 MCP 的维护活跃度与许可 | `【不确定】` | 只做"检测到就引导"，不对其能力做任何承诺；不进 P0 |
| U5 | generated MCP 的**进程级沙箱做不到**（它就是一个 python 进程，能读全盘） | `【不确定】`，属能力边界 | 只能做"声明 + 审批 + 审计 + 可回滚"；必须在文档与 UI 里明写"这不是沙箱"，不许暗示有隔离 |
| U6 | 每轮新建 `Orchestrator` 的结构在其它入口（CLI/TUI）是否一致 | `【推断】` 一致 | P0 改造时以网关为唯一宿主所有者，其它入口通过 RPC 复用 |
| U7 | 办公三件套全部 A 档内置后，侧车启动变重 | `【推断】` | 三个 server 都是按需起的独立进程，不进侧车主进程；不增加引擎启动时间 |

---

## 6. 附录

### 6.1 Catalog 条目 schema（草案）

```json
{
  "id": "excel",
  "display": "Excel 工作簿",
  "domain": ["office", "data"],
  "installTier": "bundled",
  "transport": "stdio",
  "launch": { "kind": "python_module", "module": "marguerite_mcp_excel", "args": [] },
  "pin": {
    "package": "excel-mcp-server==0.1.6",
    "pinnedWith": [],                    // 例：ppt 需要 ["mcp<2"]
    "resolvedAt": "2026-11-10T22:0x:00+08:00",
    "resolvedDeps": { "mcp": "1.26.0", "openpyxl": "3.1.5" }   // 证据 JSON 回写，只记运行时真实解析结果
  },
  "requires": { "software": null, "runtime": "pyengine", "secrets": [] },
  "license": "MIT",
  "autonomyDefault": "write",
  "toolsCount": 46,
  "schemaBytes": 69051,
  "portPolicy": "none",
  "idleStopSecs": 600,
  "warmOnDomain": false,
  "fileSignals": [".xlsx", ".xlsm", ".csv"],
  "source": { "repo": "https://github.com/haris-musa/excel-mcp-server", "verifiedAt": "2026-11-10", "countBasis": "tools-list" }
}
```

`countBasis` 取值：`readme-counted` / `readme-declared` / `tools-list`（真实 `tools/list`）/ `inferred`。**只有 `tools-list` 允许显示给用户看**，其余在 UI 里标"数字待实测"。

`pin` 段是 §3.4 事实 1 的直接产物，三条硬规则：**① 禁止 `@latest` / 无版本约束进 catalog**（`mcp` SDK 2.x 已让 ppt/sqlite/postgres 三台"装上就崩"）；**② `pinnedWith` 必须随条目发布**，装出来的命令要与实测过的那条逐字一致；**③ `resolvedDeps` 由 verify 时回写**，与 `pin` 不一致（依赖被上游换掉）→ 证据转 `stale`，不静默继续用。

### 6.2 RPC 契约改动（新增，不改既有语义）

```
mcp.servers.list      → servers[].{name, state, toolsCount, verifiedAt, error{code,message}, stale, installTier}
mcp.servers.verify    {name} → 同 probe，但写 evidence 文件（probe 保留为"只探不记"的兼容行为）
mcp.servers.start     {name} → {ok, pid}
mcp.servers.stop      {name} → {ok}
mcp.activate          {session, servers:[...]} → 会话级激活集合（frozen 到下一次 replan）
mcp.tool.search       {query, k} → [{tool, server, summary, tokens}]   // 只给摘要，不给 schema
mcp.catalog.list      → 目录条目（含 installTier / 是否已检测到目标软件）
mcp.catalog.install   {id} → B 档一键安装
mcp.forge.propose / mcp.forge.generate / mcp.forge.rollback   // P2
```

### 6.3 "工具数实测"脚本（P0 第一步就要跑）

```
对 catalog 每一条：
  启动 → initialize → tools/list
  记录 toolsCount、tools JSON 字节数、估算 token（字节/3.5）
  把 countBasis 改写为 tools-list，写回 catalog 与本文 §3.2 的数字列
失败条目：记录 error.code，标 failed，不写数字（不许用 README 数字顶替）
  两个必须区分的原因：
    needs_target（目标不可达：DSN 连不上 / 软件没开 / 缺凭据）
    failed（server 自身起不来：依赖不兼容、崩溃、缺包）
```

**本次取证的实际做法**（2026-11-10，§3.4 那张表就是这样来的）：仓库外一次性脚本 `<temp>/mcp-probe/probe.py`（仅标准库，`subprocess` + 换行分隔 JSON-RPC，`initialize` → `notifications/initialized` → `tools/list`，每台独立 240–420s 预算、完成后立即落盘），**不写进仓库**——它是取证工具，不是产品代码。P0 落库时把同一套逻辑收进 `scripts/check-mcp-catalog-counts.py`（fail-closed：catalog 里任何 `countBasis != tools-list` 的条目在发版档必须判红）。

两个当场踩到的坑，写进来免得下次重踩：
1. **`UV_CACHE_DIR` 指向 E 盘会让 uvx 直接卡死**（本机 `E:\caches\uv` 读不返回），表现是"下载中但缓存不涨、CPU 为 0"。跑任何 `uvx` 取证前先把它指到本机盘——这正是 `check_drive_policy` 那条守卫防的东西。
2. **240s 预算会把"首次下载慢"误判成"server 坏了"**：`markitdown` 首次拉 31MB 的 `speechrecognition`，240s 超时；放宽到 420s 后 53s 就跑通并返回 1 个工具。**取证脚本的超时要与"server 是否健康"分开**，否则又是一处把量具问题报成产品问题的假红。

### 6.4 与既有模块的接线点

| 改动 | 位置 |
|---|---|
| 宿主单例注入 | `core/src/orchestration/mod.rs:671`（`connect_configured_mcp_clients` 替换为 `host_manager.ensure(...)`） |
| 工具面过滤 | `core/src/mcp/registry.rs:936-990`（`describe_mcp_tools` 增加"本会话激活集合"参数） |
| 路由扩展 | `core/src/agent/sparse_activation.rs`（新增 server 级 stage，公式与 frozen 语义复用） |
| 状态与证据 | `core/src/gateway/mcp.rs`（list 带 state；verify 写 evidence） |
| 权限 | `core/src/guard/permission_matrix.rs`（MCP 工具按 catalog 声明取 autonomy，未声明默认 `exec`） |
| UI | `webui/src/views/McpView.vue`（探测列改为读证据；新增前置检查页脚：进程数/常驻数/熔断数） |
| 门禁 | `scripts/check-mcp-honesty.py` + `scripts/gate-guard-manifest.json` 登记 |
