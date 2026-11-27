# MCP 现状核查：能配置 ≠ 能用（现状 → 缺口 → 落点）

- **状态**：现状核查（只读）。本文**未改任何代码**，主树正在收口，另有线在改核心文件。
- **核实时刻**：2026-11-10。`git rev-parse --short HEAD` = `2101092`，`git rev-parse --abbrev-ref HEAD` = `master`，`git status --short` = **297 条**（工作树口径）。
- **行号口径**：本文所有 `文件:行` 均为上述工作树实测。工作树已有 297 条未提交改动，**行号会随后续改动漂移**，复核时以符号名（函数名/常量名）为准，行号仅作定位起点。
- **标注约定**：
  - `【事实】` 有代码/仓库文件出处，并给出 `文件:行`。
  - `【推断】` 由事实推出，未运行实测。
  - `【不确定，需实测】` 明确写出缺什么证据，不用推测文字盖过去。
- **与既有设计稿的关系**：同目录另有 [`2026-11-10-mcp-capability-plane.md`](./2026-11-10-mcp-capability-plane.md)（设计稿，含 G1–G4、四层架构、P0–P3）。本文是**现状核查口径**，引用其结论并校正其事实层误差（见 §6），**不重复它的架构设计**。

---

## 0. 一页结论

**总判定：MCP 在本仓目前是「客户端连接器 + 一组配置读写 RPC」，不是「能力平面」。**

能做的事很少，但确实是真的：可以从 `config.yaml` 里读到 `mcp.servers[]`，可以真握手、真 `tools/list`、真 `tools/call`（stdio 与 HTTP 都能），也可以经插件清单 `mcp` 字段真起常驻子进程并调工具。

不能做的事很多，且多数**表面上看不出来**：

| 维度 | 结论 |
|---|---|
| 握手 | stdio 握手成功后会**立刻 kill 子进程**；HTTP 根本没有 `initialize`（只 GET 根路径，5xx 也算连上）【事实】 |
| 复用 | stdio **每次操作都冷启动**：`list_tools` / `call_tool` 各自重新 spawn + initialize + 请求 + kill【事实】 |
| 生命周期 | 没有人管。MCP 连接与 `Orchestrator` 同生共死，而 Orchestrator **每轮请求都新建**【事实】 |
| 按需 | 有唯一一条真实通道：前端 `capabilityRefs` 里 `kind:"mcp"`（需要用户手动 @）【事实】 |
| 工具面 | MCP 工具**永不进首轮 function schema**；首轮只有 ≤20 个内置工具 + 1 个发现工具【事实】 |
| 编队 | `scoped` 视图**完全不放行 MCP**（`get_tool` / `describe_mcp_tools` 直接返回空）【事实】 |
| 参数保真 | 所有工具参数被压成 `HashMap<String,String>`，数字/布尔/嵌套对象全部变字符串【事实】 |
| 结果保真 | MCP `image` 内容**直接丢弃**（`=> None`）；只认 `content`，`structuredContent` 判错【事实】 |
| 状态证据 | 探测结果只活在 `McpView` 组件内存里；`mcp.servers.list` 不返回任何状态【事实】 |
| 自述数字 | 系统提示里的「已连接 MCP 工具数」**结构上恒为 0**（用全新 registry 算的）【事实】 |
| 声明格式 | 三套互不相认；仓库自带的 `skills/blender-skills/.mcp.json`（Claude `mcpServers` 格式）**没有任何解析代码**【事实】 |

**三档状态分布（按用户要求逐项核实调用点后的结果）**

| 状态 | 条目 | 位置 |
|---|---|---|
| **实现了且被调用** | stdio/HTTP 客户端、`list_tools`、`call_tool`、`connect_configured_mcp_clients`、`mcp.servers.probe`、`mcp.tools.list`、`plugins.mcp.start/stop/list/call`、`webui` 两个 MCP 页 | §1.1–§1.6 |
| **实现了但无人调用** | `McpServer`（本仓对外作 MCP 服务器）、`mcp_launch::stop_all`、`gateway/mcp_router.rs` 整个模块、`Candidate::Mcp` 路由变体、`tools/` 里 **stdio CLI 自述「下一阶段」** | §1.2、§1.7、§4 |
| **根本没实现** | SSE 传输、Streamable HTTP（`Mcp-Session-Id`）、`tools/list` 分页（`nextCursor`）、`structuredContent` 解析、进程级 MCP 宿主、空闲超时/崩溃重启、状态与证据持久化、`mcpServers` 格式解析 | §2 |

---

## 1. 现状（按 7 项）

### 1.1 MCP 客户端：有协议实现，但传输与语义都不完整

**位置**：`core/src/mcp/client.rs`（单文件实现，无独立 transport 层）。

**协议版本与身份**【事实】：

```rust
// core/src/mcp/client.rs:246
"protocolVersion": "2024-11-05",
```

`clientInfo` 为 `marguerite` / `env!("CARGO_PKG_VERSION")`。

**传输支持矩阵**

| 传输 | 状态 | 证据 |
|---|---|---|
| stdio（子进程 JSON-RPC over stdin/stdout） | 有，但每次操作冷启动 | `client.rs:308-314`、`:361`、`:483`、`:522` |
| HTTP 单端点 JSON-RPC POST | 有，但**无 `initialize`** | `client.rs:315-339` |
| SSE（`text/event-stream`） | **没有** | 全文件无 `text/event-stream` / `Accept: text/event-stream` |
| Streamable HTTP（`Mcp-Session-Id`） | **没有** | 全文件无 `Mcp-Session-Id` / session 头 |

**`connect()` 的真实语义**【事实】：

```rust
// core/src/mcp/client.rs:302-305
/// 连接 MCP Server（HTTP=根路径探活 / stdio=握手后退出）
pub async fn connect(&mut self) -> Result<()> {
    self.handshake().await
}
```

```rust
// core/src/mcp/client.rs:308-314
async fn handshake(&self) -> Result<()> {
    if self.is_stdio() {
        let (mut child, _, _) = self.stdio_handshake().await?;
        let _ = child.kill().await;          // ← 握手成功后立刻 kill
        self.connected.store(true, Ordering::SeqCst);
        return Ok(());
    }
```

```rust
// core/src/mcp/client.rs:330-333
if resp.status().is_success() || resp.status().is_server_error() {
    // 服务器可达（即使返回 5xx 也说明服务器在运行）
    self.connected.store(true, Ordering::SeqCst);
```

即：**`connect()` 不是「建立会话」，而是「探活一次」**。stdio 分支探完就把进程杀了；HTTP 分支把任意返回 2xx/5xx 的 Web 服务都判为 `connected` —— 一个纯静态站点、一个 nginx 默认页，都能让 `is_connected()` 变 `true`。

**`tools/list` 与 `tools/call` 的实现**【事实】：

- `pub async fn list_tools(&mut self)` 在 `client.rs:361`；`pub async fn call_tool(...)` 在 `client.rs:483`，内部 `call_tool_once` 在 `:522`。
- stdio 分支在两者中都是「重新 `spawn` → `initialize` → 发请求 → 读完 kill」，即**每次调用付一次冷启动**。
- HTTP 分支直接 `POST` `tools/list` / `tools/call`，**没有前置 `initialize`**，也不带会话头 —— 对严格实现 MCP 规范的服务端这不是合法序列。

**协议能力缺口**【事实】：

| 能力 | 现状 | 证据 |
|---|---|---|
| 分页 | 无 `nextCursor` 处理，只取第一页 | `client.rs:361` 后无 cursor 循环 |
| `structuredContent` | 不解析；结果必须含 `content` 数组，否则判错 | `client.rs:606` `parse_mcp_result` |
| 图片内容 | **丢弃**（`Image { .. } => None`） | `core/src/mcp/registry.rs:89` |
| 工具名冲突 | 本地优先、MCP 同名静默遮蔽，只 `tracing::warn!` | `registry.rs:955` `merge_tool_descriptions` |
| 工具名清洗 | 有单一事实源 | `client.rs:52` `sanitize_mcp_tool_name` |

**参数类型保真丢失**【事实】（这是最容易被漏掉的一条，因为它跨模块）：

```rust
// core/src/agent/runtime.rs:2001-2017（节选）
/// 把 LLM 给出的工具参数 JSON 字符串解析为 `HashMap<String, String>`。
pub(crate) fn parse_tool_args(json: &str) -> HashMap<String, String> {
    ...
                    other => other.to_string(),   // ← 数字/布尔/对象/数组 全部 to_string()
```

而 `McpToolExecutor::call_once` 的签名就是 `args: &HashMap<String, String>`（`registry.rs`），最终原样塞进 `tools/call` 的 `arguments`。**任何带 `number` / `boolean` / 嵌套对象 / 数组 schema 的 MCP 工具都会参数类型错误**（例如 Playwright 的坐标数组、Excel 的行列号）。

---

### 1.2 服务生命周期：没有人管

**谁启动**：`core/src/orchestration/mod.rs:363` `connect_configured_mcp_clients(&config)`，被 `:671` 的 `Orchestrator` 构造函数调用。

```rust
// core/src/orchestration/mod.rs:399-400
Some(u) => crate::mcp::client::McpClient::new(&u),
None => crate::mcp::client::McpClient::new_stdio(&command, &args, env),
```

每个 server 一个 **OS 线程 + current-thread runtime**，线程内 `connect()` + `list_tools()`；主线程在 `:421` `handle.join()` **串行等待**。构造发生在 async 网关 handler 内（`core/src/gateway/chat.rs:4087` `Orchestrator::new_with_workspace_roots(...)`）→ **同步 join 阻塞 tokio worker**，N 个 server 最坏串行阻塞 N×30s【事实】。

**谁停止**：没有人显式停。`kill_on_drop(true)`（`client.rs:227`）在客户端 drop 时兜底杀子进程。而客户端与 Orchestrator 同生共死，Orchestrator **每轮请求都新建**：

```rust
// core/src/orchestration/mod.rs:685
// 工具集中移除。网关聊天路径**每轮请求都新建 Orchestrator**，所以补丁写盘后
```

**结论表**

| 能力 | 现状 | 证据 |
|---|---|---|
| 启动 | 每轮请求、每 server 一个线程、串行 join | `orchestration/mod.rs:363,671,421` |
| 停止 | 只有 `kill_on_drop` 兜底，无显式关闭链 | `client.rs:227` |
| 空闲超时 | **无** | 无任何 idle/TTL 逻辑（`mcp.tools.list` 的 60s TTL 是**结果缓存**，不是进程） |
| 崩溃重启 | **无**。子进程死了没有任何 `try_wait` 监听 | `client.rs` 无 `try_wait`/`wait` 巡检 |
| 孤儿清理 | **无**。`ping`/心跳/登记表都没有 | 全仓无 MCP 进程登记 |
| 端口占用处理 | **无**。stdio 不涉端口；HTTP 只 GET，不绑端口 | `client.rs:315-339` |
| 并发 | 首轮 N 个 server 串行握手 | `orchestration/mod.rs:421` |

**另一条独立链路（插件 MCP）反而有真常驻**：`core/src/plugins/mcp_launch.rs`。

| 能力 | 现状 | 证据 |
|---|---|---|
| 常驻进程 | 有，`static PROCS: OnceLock<Mutex<HashMap<String, Proc>>>` | `:136` |
| 启动 | `start()`：同名先 `stop()` 再起（幂等替换）；`initialize` 失败即 `Err`；`tools/list` 失败**响亮 `Err`** | `:182` |
| 超时 | `McpLaunchSpec.timeout_ms`，`effective_timeout()` clamp 1s–120s | `:39,53,58,61` |
| 停止 | `stop()` 从 map 移除 + drop（`kill_on_drop`） | `:274` |
| 关闭全部 | `stop_all()` **全仓零调用点**，但注释写「网关正常退出时调用」 | `:349-350` |
| 运行态 | `is_running()` **只读快照**，不查进程是否真活 | `:329` |
| 并发 | `call()` **持全局锁跨 await**，所有插件调用串行化 | `:316-323` |

`stop_all` 与 `McpServer` 的调用点核查结果【事实】：

```
core/src/plugins/mcp_launch.rs:350  → 仅定义，无调用点
core/src/mcp/server.rs:598/606/619/634/689/750 → McpServer::new 只出现在自身 #[cfg(test)]
```

---

### 1.3 配置与注册表：六个字段，没有启停语义之外的东西

**位置**：`~/.marguerite/config.yaml`（`core/src/persistence/config.rs:868` `config_path()`；`MARGUERITE_CONFIG_DIR` / `MARGUERITE_DATA_DIR` 可覆盖）。

```rust
// core/src/persistence/config.rs:148-172
/// MCP 服务器配置
pub struct McpServerConfig {
    pub name: String,                          // :152
    pub command: String,                       // :155
    pub args: Vec<String>,                     // :158
    pub env: HashMap<String, String>,           // :161
    pub url: Option<String>,                   // :165
    #[serde(default = "default_true")]
    pub enabled: bool,                         // :171
}
```

```rust
// core/src/persistence/config.rs:174-180
pub struct McpConfig {
    #[serde(default)]
    pub servers: Vec<McpServerConfig>,
}
```

**字段缺口**【事实】：无 `timeout`、无 `transport`（靠 `url` 有无隐式判定）、无 `cwd`、无工具白名单/黑名单、无空闲超时、无自动启停策略、无健康检查间隔。

**启停开关的真实语义**【事实】：

```rust
// core/src/persistence/config.rs:166-171（注释原文）
/// 是否参与运行期加载（工具注册 / 对话注入 / 批量探测）。
/// 缺省 `true`：旧配置文件无需迁移。停用只影响运行期消费，
/// 配置本身仍保留，探测 / 编辑 / 删除照常可用。
```

`enabled: false` 的效果**仅是「连接时跳过」**：`orchestration/mod.rs` 的循环里 `if !enabled { continue }`。**没有任何常驻进程需要被停**（因为本来就没有常驻），所以 `setEnabled` 在运行期不产生任何副作用 —— 见 §4-①。

**启停状态持久化**：`enabled` 会写回 `config.yaml`（`gateway/mcp.rs:95` `save_server`）；**运行态（是否连上/进程是否在跑）不持久化**，因为根本没有这个字段。

---

### 1.4 工具暴露给模型：MCP 工具首轮一律看不到

这是最容易误判的一项。**「配置了 MCP」与「模型能看见 MCP 工具」之间隔着一整套稀疏激活机制。**

**首轮真实工具面**【事实】：

```rust
// core/src/agent/tool_schema.rs:40
const MAX_INITIAL_TOOLS: usize = 20;
// :75
const MAX_DISCOVERED_TOOLS: usize = 8;
```

- 生产路径唯一入口是 `SessionToolFace::bootstrap_scoped(...)`（`tool_schema.rs:134`，调用点 `core/src/agent/runtime.rs:630`）。
- 首轮面 = `FIXED_FACE`（`tool_schema.rs:47`，编译期断言 `len() <= 20`，`:73`）∩ 当前可用工具，再加 1 个发现工具 `discover_tool_def()`（`:753`）。
- **MCP 工具不在 `FIXED_FACE` 里**（那张表是内置工具名的静态切片）→ **MCP 工具永远不进首轮 schema**。

**MCP 工具进入上下文的唯一两条路**【事实】：

1. `marguerite_tool_search` / `_marguerite_discover_tools`（`tool_schema.rs:667` `discover`）：
   - 判据 `relevance_score(query, name, description)`（`:803`），用 tokenize（CJK bigram 感知）+ `tool_tags`；
   - **`tool_tags` 只给内置工具配了中文标签，MCP 工具没有中文标签** → 中文请求匹配英文 MCP 描述的能力弱【推断，未实测匹配率】；
   - 返回 `take(MAX_DISCOVERED_TOOLS)` = 最多 8 个（`:713`）。
2. `sparse_activation` 路由：`TOP_K_TOOLS=6`（`:64`）、`TOP_K_SKILLS=10`（`:62`）、`MIN_RELEVANCE=0.12`（`:71`）、`CORE_TOOL_NAMES` 恰好 8 个（`:97`，`:1832` 有断言）。

**关键事实：`Candidate::Mcp` 变体存在但零构造点**【事实】：

```rust
// core/src/agent/sparse_activation.rs:145
    Mcp,
// :154
            Self::Mcp => "mcp",
```

```
Grep "Candidate::Mcp|Candidate::mcp(" over core/src → No matches found
```

即路由层的「MCP 候选」是个**空壳变体**：能声明、能序列化成 `"mcp"`，但**没有任何代码生产它**。所以「按路由选中 MCP 工具」这条路今天不存在。

**`scoped`（编队）视图完全屏蔽 MCP**【事实】：

```rust
// core/src/mcp/registry.rs:633-638
pub fn get_tool(&self, name: &str) -> Option<Box<dyn ToolExecutor>> {
    ...
    if self.scope.is_some() {          // ← scoped 时直接 None
```

```rust
// core/src/mcp/registry.rs:936-937
pub fn describe_mcp_tools(&self) -> Vec<(String, String, serde_json::Value)> {
    if self.scope.is_some() {          // ← scoped 返回空
```

```rust
// core/src/mcp/registry.rs:699  catalog() —— 只返回本地工具
```

**一处不一致**【事实】：`describe_mcp_tools` **不应用 `turn_allows`**（回合白名单），而本地工具在 `list_tools`（`:664`）里受它过滤。也就是说 **turn 级白名单对 MCP 工具失效**。

**冲突处理**：`merge_tool_descriptions`（`:955`）本地优先，MCP 同名进 `shadowed` 只 `warn`，不报错、不提示模型。

---

### 1.5 网关方法：8 个 `mcp.*` + 4 个 `plugins.mcp.*`

**分派位置**：`core/src/gateway/methods.rs`；方法登记：`core/src/gateway/protocol.rs:434-440`（`mcp.*`）、`:455-458`（`plugins.mcp.*`）。

| 方法 | handler | 分派 | 真实行为 | 有取证？ |
|---|---|---|---|---|
| `mcp.servers.list` | `gateway/mcp.rs:29` | `methods.rs:2612` | 读 `Config`，返回 `name/command/args/env/url/enabled` | **否**（纯配置，无状态） |
| `mcp.servers.add` | `gateway/mcp.rs:174` | `:2613` | 校验后写 `Config` 并落盘 | 否（写操作本身即事实） |
| `mcp.servers.update` | `gateway/mcp.rs:182` | `:2614` | 同上，要求已存在 | 否 |
| `mcp.servers.remove` | `gateway/mcp.rs:187` | `:2615` | 从 `Config` 删除并落盘 | 否 |
| `mcp.servers.setEnabled` | `gateway/mcp.rs:245` | `:2616` | **只改 `enabled` 并落盘**，运行期不启停任何进程 | **否（见 §4-①）** |
| `mcp.servers.probe` | `gateway/mcp.rs:272` | `:1175` | 新建客户端 → `connect()` → `list_tools()`，8s 超时；失败回 `ok:false` + `code:"MCP_PROBE_FAILED"` | **是**（但 `connect()` 语义见 §1.1） |
| `mcp.tools.list` | `gateway/mcp.rs:416` | `:1180` | **串行**遍历所有 enabled server 各探一次（各 8s），60s TTL 缓存，支持 `cachedOnly`，如实标 `cached`/`stale`；`ok: all_ok` | **是** |
| `plugins.mcp.start` | `gateway/plugins_mcp_rpc.rs:93` | `:1111` | 允许免清单试跑 `{name,command,args,env,cwd,timeoutMs}`；否则读 `manifest.mcp`，无则明确报错 | **是**（`initialize` + `tools/list` 失败即 `Err`） |
| `plugins.mcp.stop` | `:147` | `:1112` | 从 `PROCS` 移除 | 是 |
| `plugins.mcp.list` | `:161` | `:1113` | 合并「清单声明」+「运行态快照」，带 `declared` 布尔 | **部分**（状态来自快照，崩溃不更新） |
| `plugins.mcp.call` | `:239` | `:1114` | 取 `PROCS` 中进程 → `tools/call` | 是 |

**更正一处早前误记**：`plugins.mcp.start` / `plugins.mcp.stop` **是**登记在 `protocol.rs:455-456` 的，并非未登记。

**`gateway/mcp.rs:214` `connect_and_list_tools`** 是 `probe` 与 `tools.list` 共用的探测内核，返回 `ServerToolProbe{name, ok, tools, error}`；`aggregate_tool_list`（`:312`）负责合并与标 `cached`/`stale`（`stale_view` `:382`）。这一层**是诚实的**：部分 server 失败时外层 `ok:false`，不假装全绿。

**死模块**：`core/src/gateway/mcp_router.rs` 文件头自述 ——

```
// core/src/gateway/mcp_router.rs:10
//! - 本 crate **不真连任何外部 MCP server**；真实 stdio / Streamable HTTP transport
```

`McpTransport`（`:61`）、`McpEndpoint`（`:77`）、`McpError`（`:29`）**全仓无任何实现或使用**。这是「实现了但无人调用」的典型：它看起来像 transport 抽象层，实际是纯装饰。

---

### 1.6 前端：有两个 MCP 管理页，但都不显示「可用」

| 视图 | 能力 | 证据 |
|---|---|---|
| `webui/src/views/McpView.vue` | 服务器表格（传输/启用/args/env/探测列）、单个探测、全部探测、增删改、复制 JSON；下方插件区：`plugins.mcp.list` 表格 + start/stop 按钮 + 手填 `plugins.mcp.call` 调试框 | `:42,90,220-225,438-443,519,585,614,633,647,663` |
| `webui/src/views/EngineHealthView.vue` | **第二处** MCP 卡片：列表 + 添加（name/url/command）+ 单个 probe | `:259,263,272,276,283,831,952,962,967-974` |
| `webui/src/views/ToolsView.vue` | 工具总览：`tools.catalog`（本地）+ `mcp.tools.list{cachedOnly:true}`（失败者进 `disabled`） | `:404,429` |
| `webui/src/views/SkillsView.vue` | 只展示 `config.mcp.servers` 的**名字** | `:190-192,681,706` |
| `webui/src/composables/chat/referenceCatalog.ts` | @ 提及候选来自 `mcp.servers.list`；`enabled===false` 标「已停用 · 本轮不可用」 | `:73,79,170` |

**没有「把已配置说成已就绪」的硬编码谎言**【事实】：`McpView.vue:90` 未探测时显示 `notProbed` 徽标。

**但有三处软性混同**【事实/推断】：

1. **@ 提及候选里，「已配置但连不上」与「真可用」外观无差别**：只有 `enabled===false` 才加标注（`referenceCatalog.ts:79`），`enabled===true` 但从未探测成功的 server 与健康 server 长得一样。`【推断】` 未跑实测截图对比。
2. **`probeAll` 部分失败会清空全部结果**：见

```ts
// webui/src/views/McpView.vue:663-667
    const res = await rpc.call<ToolsPayload>('mcp.tools.list')
    bulkTools.value = res
  } catch (e) {
    bulkTools.value = null      // ← 一个坏 server 让整块面板变空
```

   而 `mcp.tools.list` 在部分失败时外层返回 `ok:false`（`gateway/mcp.rs` `ok: all_ok`），`rpc.call` 会 reject（`webui/src/stores/rpc.ts` 用 `data.error` 构 Error）→ 健康 server 的工具也一起消失。`【推断】` 代码链完整，**未运行实测**。
3. **探测结果是组件内存态**：`bulkTools` 是 `ref<ToolsPayload|null>`（`McpView.vue:335`），刷新即回「未探测」。没有服务端状态可读，因为 `mcp.servers.list` 不返回状态。

**表单字段缺口**【事实】：只有 `name / url / command / args / env`，**无 `cwd`、无 `timeout`、无传输选择器**（`url` 有值即判 HTTP）。这与后端 `McpServerConfig` 六字段一致 —— 前端没有隐瞒，是配置结构本身就没有。

---

### 1.7 声明格式：三套，互不相认

| 格式 | 载体 | 字段 | Marguerite 认吗 |
|---|---|---|---|
| **Marguerite 插件清单** `mcp` 字段 | `plugins/manifests/echo-mcp.plugin.json`；结构定义 `core/src/plugins/manifest.rs:248` | `command / args / env / cwd / timeoutMs`（`McpLaunchSpec`，`mcp_launch.rs:39`） | **认**，且 `plugins.mcp.start` **真能用**（真常驻 + initialize + tools/list） |
| **Claude/Cursor `mcpServers`** | `skills/blender-skills/.mcp.json`（仓库内随包发布） | `mcpServers.blender.{command,args,env}` | **不认**：全仓 `Grep mcpServers` over `*.rs` → **0 命中** |
| **Trae `.trae-plugin`** | `c:\Users\Administrator\.trae-cn\plugins\trae-remote-official\*\` | 只有 `keywords` 含 `"mcp"`、`skills`、`interface`；`lark` 的 `connector.json` 是 `type:"oauth"` 的 **connector**，不是 MCP 声明 | **不认**（也没有可认的东西） |

**这三套对不上的后果**【推断】：仓库里已经躺着 Blender 的 `mcpServers` 声明（`BLENDER_HOST`/`BLENDER_PORT` 都配好了），而 Marguerite 读不到它 —— 用户必须**手工把同样的内容抄成** `config.yaml` 的 `mcp.servers[]` 或插件清单 `mcp` 字段。这是「装了不动」的又一个实例，与 `core/src/plugins/patch.rs:3-4` 自述的病根同源：

```rust
// core/src/plugins/patch.rs:3-4
//! 现状缺陷：`plugins/manifests/*.plugin.json` 只被当**数据**读（市场列表 / 能力对账），
//! 没有任何代码把一份清单**装配**进运行期组合 —— 即「装了不动」在本项目是**完全静默**的。
```

---

## 2. 缺口

按「是否可机器判定」排序，每条挂现状依据。G 编号映射到既有设计稿 `2026-11-10-mcp-capability-plane.md` §1.2 的 G1–G4。

| ID | 缺口 | 现状依据 | 影响 | 映射 |
|---|---|---|---|---|
| **G1** | 无进程级 MCP 宿主：连接绑在每轮新建的 Orchestrator 上 | `orchestration/mod.rs:671,685`；`client.rs:227` | 池化/空闲回收/崩溃重启**无处安放**；stdio 每轮冷启动 | 设计稿 G1 |
| **G2** | stdio 每次操作冷启动：`list_tools`/`call_tool` 各自 spawn+initialize+kill | `client.rs:308-314,361,483,522` | 一次对话 N 次 spawn；延迟与进程抖动 | 设计稿 G1 |
| **G3** | HTTP 无 `initialize`、无会话头；`connect()` 把任意 2xx/5xx 判为连上 | `client.rs:315-339` | 对严格服务端非法；`is_connected` 语义失真 | 新增 |
| **G4** | 无 SSE / 无 Streamable HTTP | 全文件无相关实现 | 无法接社区主流 remote MCP（多为 SSE/Streamable） | 新增 |
| **G5** | 无 `tools/list` 分页 | `client.rs:361` 无 cursor 循环 | 工具多的 server 只看到第一页 | 新增 |
| **G6** | 无状态与证据持久化 | `gateway/mcp.rs:29` 不返回状态；`McpView.vue:335` 内存态 | 「已配置」与「可用」无法区分；刷新即失忆 | 设计稿 G3 |
| **G7** | MCP 工具永不进首轮 schema；`Candidate::Mcp` 零构造 | `tool_schema.rs:40,47,73`；`sparse_activation.rs:145` | 模型首轮完全看不见 MCP，需靠检索才发现 | 设计稿 G2 |
| **G8** | `scoped`/编队视图完全屏蔽 MCP | `registry.rs:638,937,699` | 编队模式下 MCP 能力归零，且无提示 | 新增 |
| **G9** | 参数类型保真丢失（全压成 String） | `runtime.rs:2006,2017`；`registry.rs` `call_once(args: &HashMap<String,String>)` | 带 number/bool/嵌套 schema 的 MCP 工具**必然**报参数错 | 新增 |
| **G10** | 结果保真丢失：`image` 丢弃、`structuredContent` 不认 | `registry.rs:89`；`client.rs:606` | 截图类（Playwright/PS）与结构化返回类工具实质不可用 | 新增 |
| **G11** | 工具名无 server 前缀，同名静默遮蔽 | `registry.rs:955` | 冲突时模型拿到错误工具且无告警 | 新增 |
| **G12** | 两套 MCP 子系统互不相通 | `orchestration/mod.rs:363`（→模型工具面）vs `plugins_mcp_rpc.rs:93`（→常驻但**不进模型工具面**） | 真正健壮的实现（常驻）反而模型用不到 | 新增 |
| **G13** | 无空闲超时 / 崩溃重启 / 孤儿清理 / `stop_all` 零调用 | `mcp_launch.rs:329,349-350`；`client.rs` 无 `try_wait` | 进程泄漏、僵尸状态、重启后孤儿 | 设计稿 G1 |
| **G14** | 声明格式三套互不相认 | `manifest.rs:248`；`skills/blender-skills/.mcp.json`；全仓 `mcpServers` 0 命中 | 现成 MCP 生态配置无法直接导入 | 新增 |
| **G15** | 能力自述失真：`mcp.connectedTools` 结构恒为 0 | `capability.rs:105,118,214` | 系统提示告诉模型「0 个 MCP 工具」，与真实配置矛盾 | 设计稿 G3 |
| **G16** | 文档/CLI 漂移 | `docs/mcp.md:22,23,24,63,74,79`；`cli/program.rs:2555` | 文档承诺的能力不存在；CLI 仍称 stdio「下一阶段」 | 新增 |
| **G17** | `describe_mcp_tools` 不应用 `turn_allows` | `registry.rs:936` vs `:664` | 回合白名单对 MCP 失效（权限不一致） | 新增 |

---

## 3. 落点（改哪个文件 / 工作量 / 依赖）

工作量档位：**S** = 单文件、局部改动；**M** = 跨 2–3 文件、需补测试；**L** = 需新模块或结构性前置。**不给天数**。

| 缺口 | 落点文件 | 具体改什么 | 量 | 依赖 |
|---|---|---|---|---|
| G1 宿主 | `core/src/orchestration/mod.rs`（注入点 `:671`）、新 `core/src/mcp/host.rs` | 把 `connect_configured_mcp_clients` 从「每轮构造」改为「进程级单例 `Arc<McpHostManager>` 注入」 | **L** | 先定宿主归属（网关进程 vs CLI 进程） |
| G2 冷启动复用 | `core/src/mcp/client.rs:361,483,522` | 常驻 `Proc` 复用（可直接抄 `plugins/mcp_launch.rs:39-350` 的 `Proc` 形态） | **M** | G1（没有宿主就没有地方放常驻） |
| G3 HTTP 握手 | `core/src/mcp/client.rs:302-340` | HTTP 分支补真 `initialize`；`connect()` 语义拆成 `probe()` 与 `open_session()` | **S** | 无 |
| G4 SSE / Streamable | `core/src/mcp/client.rs`（新增 transport）+ 用上或删掉 `gateway/mcp_router.rs` | 实现两条传输之一（建议先 Streamable HTTP）；`mcp_router.rs` 目前是空壳，须先决定「用它」还是「删它」 | **L** | G1（复用宿主后才有连接池意义） |
| G5 分页 | `core/src/mcp/client.rs:361` | `tools/list` 加 `nextCursor` 循环 + 上限保护 | **S** | 无 |
| G6 状态与证据 | `core/src/gateway/mcp.rs:29,214`；`webui/src/views/McpView.vue` | `mcp.servers.list` 增 `state` 字段（`unverified/verified/failed/stale` + `lastVerifiedAt` + `toolCount`）；探测结果落盘而非组件内存 | **M** | 与设计稿 §6.2 新增 RPC 契约对齐 |
| G7 首轮可视 | `core/src/agent/tool_schema.rs:47,134`；`core/src/agent/sparse_activation.rs:145` | 二选一：① 允许「已验证 MCP 工具」按相关度进入 top-k；② 给 `Candidate::Mcp` 补真实构造点 | **M** | G6（不知道哪些已验证，就无法放行） |
| G8 编队放行 | `core/src/mcp/registry.rs:638,937` | scoped 视图按 `scope` 白名单过滤 MCP，而不是一律屏蔽 | **S** | 需定义 scope 如何表达「允许哪些 MCP」 |
| G9 参数保真 | `core/src/agent/runtime.rs:2006`；`core/src/mcp/registry.rs` `call_once` 签名 | 参数类型从 `HashMap<String,String>` 改为 `serde_json::Value`（**跨层改动，波及所有本地工具执行器**） | **L** | 无（但是全局契约变更，须单独切片） |
| G10 结果保真 | `core/src/mcp/registry.rs:89`；`client.rs:606` | `Image` 落盘为资源并回传引用；`structuredContent` 旁路保留 | **M** | 需定「图片去哪」（工作区目录 / 会话资产） |
| G11 命名空间 | `core/src/mcp/registry.rs:955`；`client.rs:52` `sanitize_mcp_tool_name` | 工具名加 server 前缀；冲突从 `warn` 升级为可观测告警 | **S** | 需与 G9 一起做（都动工具契约） |
| G12 两链合一 | `core/src/plugins/mcp_launch.rs` + `core/src/mcp/registry.rs` | 让 `plugins.mcp.start` 起的进程注册进 `ToolRegistry`（今天它只存在于 `PROCS`） | **M** | G1（统一宿主） |
| G13 生命周期 | `core/src/plugins/mcp_launch.rs:289,329,350`；`core/src/mcp/client.rs` | `is_running` 改查 `try_wait`；`stop_all` 接进网关退出路径；空闲超时 + 崩溃重启 | **M** | G1、G6（状态得有地方存） |
| G14 格式兼容 | 新解析层（建议 `core/src/mcp/catalog.rs`） | 解析 `mcpServers` 并转成 `McpServerConfig`；导入而非直接运行 | **M** | G6（导入后要标 `unverified`） |
| G15 自述诚实 | `core/src/agent/capability.rs:105,118,214` | **删除**用全新 registry 算 `connectedTools` 的做法；改为读宿主真实状态，读不到就报「未知」 | **S** | G6 |
| G16 文档/CLI 对齐 | `docs/mcp.md:22-24,63,74,79`；`core/src/cli/program.rs:2528,2555` | 删掉「异步连接池 / 5 分钟 TTL / 启动时连接」；`mcp tools` 支持 stdio | **S** | G2（先让 stdio 真复用，文案才站得住） |
| G17 turn 白名单 | `core/src/mcp/registry.rs:936` | `describe_mcp_tools` 补 `turn_allows` 过滤 | **S** | 无 |

**建议的最小可信切片（P0）**：G6 + G15 + G3 + G13。理由：这四项**不触碰每轮 Orchestrator 结构**，却能把「已配置 ≠ 可用」这条铁律先立起来 —— 界面开始说真话，系统提示不再自述 0，HTTP 不再把 nginx 当 MCP，进程状态不再撒谎。G1/G2 是结构性前置，须单独立项。

---

## 4. 「回了成功但没做事」清单

用户点名要的一节。每条：`文件:行`｜对外表现｜真实行为｜为什么算「回了成功没做事」。

| # | 位置 | 对外表现 | 真实行为 | 判定理由 |
|---|---|---|---|---|
| ① | `core/src/gateway/mcp.rs:245` `mcp_servers_set_enabled` | 回 `ok:true`，配置里的 `enabled` 变了 | **只写 `Config` 并落盘**；运行期不启停任何进程、不触发任何连接 | 方法名与前端按钮（「启用/停用」）都暗示运行期生效；实际要等**下一轮请求新建 Orchestrator** 才被读到，且「停用」只是不再去连 |
| ② | `core/src/agent/capability.rs:105,118,214` `selfcheck` | 系统提示里出现 `"connectedTools": <n>` | `let mut registry = ToolRegistry::new();`（`:105`）**从未加入任何 MCP client**，故 `describe_mcp_tools().len()`（`:118`）**结构上恒为 0** | 一个名为「已连接工具数」的字段，其实现方式保证了它永远是 0；不是「现在是 0」，是「不可能是别的值」 |
| ③ | `core/src/plugins/mcp_launch.rs:329,289` `is_running` / `list` | `plugins.mcp.list` 回 `running:true` 的插件 | 读的是写入时刻的快照 `{running, tools, error}`，**没有任何 `try_wait` / `waitpid` 校验**；子进程崩溃后快照不变 | 进程已死仍报「运行中」。这是最危险的一类：模型/用户会继续对死进程发 `tools/call` |
| ④ | `core/src/plugins/mcp_launch.rs:316-326` `call` | 成功时回 `{ok:true, result}`；失败时 `?` 提前返回 `Err` | 失败路径**不更新快照、不清理 `PROCS`**；死进程留在 map 里，后续 `call` 继续报「未运行」以外的错（`request` 超时/IO 错） | 失败后状态继续撒谎；且 `stop()` 是唯一能移除条目的路径，用户不看 UI 就永远清不掉 |
| ⑤ | `core/src/plugins/mcp_launch.rs:349-350` `stop_all` | 注释：「进程退出前的兜底；网关正常退出时调用」 | **全仓零调用点**（`Grep stop_all()` 只命中定义与两个无关模块） | 注释描述了一个不存在的关闭链。`kill_on_drop` 只在 map 被 drop 时生效，而 `PROCS` 是 `OnceLock`，**进程退出时不 drop** |
| ⑥ | `core/src/mcp/server.rs:34,65,90,98` `McpServer` | 模块文档称「支持端口绑定」、`start()`/`stop()`/`is_running()` 齐全 | `McpServer::new` **只出现在自身 `#[cfg(test)]`**（`:598,606,619,634,689,750`），**无任何生产入口** | 整个「本仓对外当 MCP 服务器」的能力是死代码；文档读起来像功能 |
| ⑦ | `core/src/mcp/client.rs:330-333` `connect` HTTP 分支 | `is_connected() == true`，`mcp.servers.probe` 回 `ok:true`（若根路径 200） | 只 `GET` 根路径；`is_success() || is_server_error()` 即置 `connected` | 「已连接」在这里的含义是「HTTP 服务器活着」，不是「MCP 握手成功」。一个 nginx 首页就能骗过 |
| ⑧ | `core/src/agent/capability_cards.rs:326,329` | 注入系统提示：「其工具名会直接出现在本轮 function schema 里（未出现 = 未连接）」「插件进程的工具经 `plugins.mcp.call` 调用」 | ① MCP 工具**首轮绝不进** schema（§1.4）；② 模型**没有** `plugins.mcp.call` 这个工具（它只是网关 RPC） | 模型被要求按这两条行动，而两条都无法照做 → 会表现为「我找不到工具」或编造调用 |
| ⑨ | `core/src/mcp/registry.rs:936` `describe_mcp_tools` | MCP 工具照常出现在 LLM 工具描述里 | 不过 `turn_allows`（本地工具在 `:664` 过） | turn 白名单对 MCP 静默失效：本回合被禁用的 MCP 工具仍在描述里可见。属于「权限回了成功但没生效」 |
| ⑩ | `docs/mcp.md:22,23,24,74` | 文档承诺：异步连接池、`initialize` 支持、工具清单缓存 5 分钟 TTL、启动时连接 | 无连接池（每次 spawn）、HTTP 无 `initialize`、TTL 只是 `mcp.tools.list` 的结果缓存而非工具缓存、连接发生在**每轮**而非启动时 | 文档是对外契约。四条里四条都不成立，且读起来完全合理 —— 这类「文档级伪完成」最难被发现 |

**补充（不算「回成功没做事」，但属同一病根）**：`core/src/gateway/mcp_router.rs:10` 自述「本 crate 不真连任何外部 MCP server」，`McpTransport`/`McpEndpoint` 零实现零使用 —— 它不撒谎（明说了不连），但它**长得像** transport 层，会让人误以为传输抽象已就位。

---

## 5. 不确定项（集中收口）

| # | 不确定的是什么 | 为什么不确定 | 怎么实测 |
|---|---|---|---|
| U1 | `probeAll` 部分失败是否真的清空健康结果 | 依据是「`mcp.tools.list` 外层 `ok:all_ok` → `rpc.call` reject → `catch` 置 `bulkTools=null`」的**代码链推断**，未运行 | 起 2 个 server（1 好 1 坏），点「全部探测」，看健康 server 的工具是否消失 |
| U2 | 内置本地工具总数（`tools.catalog` 条数） | 未实跑 `tools.catalog` | 网关起来后调 `tools.catalog` 数 `len()` |
| U3 | `plugins.mcp.list` 对崩溃进程的实际呈现 | 代码推断为 `running:true`（快照不更新），未实跑 | `plugins.mcp.start` 起一个 echo server → `kill` 掉子进程 → 再 `plugins.mcp.list` |
| U4 | Windows 子进程树回收（Job Object）可行性 | 未验证 Job Object 对 python/node 孙进程的实际归属 | 起 `cmd /c uvx blender-mcp` → 杀父进程 → 看 `uvx`/`python` 是否残留 |
| U5 | 中文请求对英文 MCP 描述的实际检索命中率 | `tool_tags` 只有内置工具的中文标签，MCP 无标签；未跑相关度实测 | 用「帮我抠图」类中文 query 打 `marguerite_tool_search`，看是否命中 `photoshop_*` |
| U6 | `mcp.tools.list` 串行探测在 N 个 server 下的实际耗时 | 代码上是串行（各 8s 超时），未测 N 大时的墙钟表现 | 配 5 个不可达 server，测 `mcp.tools.list` 耗时 |

---

## 6. 对既有设计稿的事实层校正

`2026-11-10-mcp-capability-plane.md` 的架构判断（G1–G4、四层、P0–P3）本次核查**未发现需要推翻之处**。以下是其事实层需要校正/补充的点：

| 既有设计稿的表述 | 本次核查结果 |
|---|---|
| 「MCP 客户端双传输：HTTP JSON-RPC 与 stdio」 | 成立，但**HTTP 分支没有 `initialize`**，且 `connect()` 只是 GET 根路径探活（`client.rs:315-339`）——「双传输」不等于「双份合规」 |
| 「`connect_configured_mcp_clients` … 每个 server 一个 OS 线程 + current-thread runtime」 | 成立；补充：主线程在 `orchestration/mod.rs:421` **`handle.join()` 串行等待**，在 async handler 内会阻塞 tokio worker |
| 「工具面合并（`registry.rs:936`）」 | 成立；补充两条它未提的：① `describe_mcp_tools` **不应用 `turn_allows`**；② `scoped` 时 `get_tool`/`describe_mcp_tools` **完全屏蔽 MCP** |
| 「稀疏激活路由 … `Candidate` 含 MCP」 | **需更正**：`Candidate::Mcp` 变体存在（`sparse_activation.rs:145`）但**零构造点**（全仓 grep 无命中），路由层今天不产 MCP 候选 |
| 「网关 RPC … `mcp.tools.list` 60s TTL 缓存」 | 成立，但要与 `docs/mcp.md:74` 的「工具清单 5 分钟 TTL」区分：前者是**聚合结果缓存**，后者宣称的是**工具清单缓存**，不是同一件事 |
| 未提及 `plugins.mcp.*` 这条链 | **需补充**：这条链（`plugins/mcp_launch.rs` + `gateway/plugins_mcp_rpc.rs`）是仓库里**唯一**做对了「常驻 + initialize + tools/list 失败即报错」的实现，但它**不进模型工具面**（G12）。做宿主时应复用它而不是重写 |
| 未提及 `McpServer` / `mcp_router.rs` 是死代码 | **需补充**：两者都是「实现了但无人调用」，在做架构前应明确处置（接上或删除），否则会被误当成已有基础 |

---

## 7. 本次核查的方法与边界

- **做了什么**：读代码 + 全仓符号检索（`Grep` 调用点），逐条核实「是否被调用」。所有结论要么带 `文件:行`，要么标 `【推断】`/`【不确定，需实测】`。
- **没做什么**：未编译、未运行网关、未跑任何 MCP server 实测、未运行 `scripts/verify.sh`。因此本文**不产生任何「构建通过/测试通过/门禁全绿」结论**，也不得以本文作为完成声明依据（AGENTS.md §8）。
- **只读确认**：本次未修改任何源码与配置，未 commit。唯一新增文件即本文。
