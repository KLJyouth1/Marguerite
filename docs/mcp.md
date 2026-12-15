# MCP 集成

MCP（Model Context Protocol）是 Agent 与外部工具 / 数据源之间的标准协议。Marguerite 同时实现 MCP 客户端与服务端，基于 HTTP + JSON-RPC。

## 架构

```
┌─────────────┐   JSON-RPC (HTTP)   ┌──────────────┐
│ Agent 工具循环 │ ─────────────────→ │ MCP Server   │
│ (tool_cycle) │                     │ (外部服务)    │
└──────┬──────┘                     └──────────────┘
       │ 调用工具
       ▼
┌─────────────┐   HTTP JSON-RPC     ┌──────────────┐
│  ToolRegistry│ ←───────────────── │ McpClient    │
│ (注册表)     │   发现 / 调用        │ (客户端)      │
└─────────────┘                     └──────────────┘
```

## 客户端（`core/src/mcp/client.rs`）

- **异步连接池**：reqwest 复用 HTTP 连接，避免重复握手。
- **工具发现与缓存**：从服务器拉取工具清单，缓存 5 分钟（TTL），超时后自动刷新。
- **标准 MCP 协议**：HTTP JSON-RPC，支持 `initialize` / `tools/list` / `tools/call` 等标准方法。

### 配置

在 `~/.marguerite/config.yaml` 中声明 MCP 服务器：

```yaml
mcp:
  servers:
    - name: "my-server"
      url: "http://127.0.0.1:3000/mcp"
```

### 官方托管 MCP（HTTP JSON-RPC）

官方端点为 `POST https://marguerite.gxggm.com/api/mcp/v1`，协议版本 `2025-03-26`。
健康检查为 `GET /api/mcp/v1/healthz`；数据面使用 `Authorization: Bearer mgmcp_...`，
不接受用站点登录 Cookie 替代 API Key。

接入流程：

1. 登录官网并完成邮箱验证，在 `/mcp-apply.html` 提交真实用途；低风险申请自动批准，
   命中人工复核规则的申请由管理员在后台处理。
2. 首次批准时网页显示一次 Key，同时可通过加密的一次性领取链接取回；邮件只发送领取入口。
   领取成功后 token 立即失效，重复领取不会再次返回 Key。
3. 在账户中心 `/account/` 的 MCP 分区查看前缀、状态、scope 与 RPM，或吊销 Key。
   已批准申请可重新签发；普通用户只能继承既有权限，不能自行扩大 scope。

权限边界：

| Scope | 工具 |
|---|---|
| `market.read` | `market.daily_bars`、`market.indicators`、`market.ping` |
| `account.read` | `account.whoami` |
| `backtest.run` | `backtest.sma` |
| `paper.trade` | `paper.account.create`、`paper.account.snapshot`、`paper.order.place`、`paper.order.fill`、`paper.order.cancel` |

新 Key 默认只有 `market.read` 与 `account.read`，RPM 默认 60。`backtest.run` 和
`paper.trade` 必须由管理员显式授予；管理员策略更新会在下一次请求生效，并记录前后值审计。
Key 明文只在签发/轮换响应或一次性领取响应中出现，数据库仅保存前缀和 SHA-256 哈希。

股票工具只提供公开日线研究、SMA 回测与模拟盘，不连接券商、不真实下单，也不承诺收益。
腾讯公开行情可能延迟，再分发与商用许可需由运营方另行核实；回测包含手续费/滑点假设，
历史结果不代表未来表现。模拟盘按 Key 绑定的用户与组织隔离，写订单必须提供幂等键。

应用申请、领取与 Key 管理使用同一站点会话和 CSRF 校验；管理员审核、拒绝和策略调整
另需平台管理员 MFA/RBAC。HTTP 错误使用 `{ok:false,code,error}`；JSON-RPC 工具执行错误
放在 `result.isError` 与结构化内容中，scope 不足等预处理错误使用对应 HTTP 状态和
JSON-RPC `error.data.code`。

#### 桌面端 / CLI 接入（Bearer 配置）

桌面端与 CLI 通过 `core/src/mcp/mod.rs` 的 `client_from_config()` 统一构造客户端：
HTTP 服务器在此解析 Bearer，stdio 服务器不读取 HTTP 凭证；编排器与 `marguerite mcp tools`
都走这一条路径，不再各自 `McpClient::new(url)`。两种配置方式：

```yaml
mcp:
  servers:
    - name: "marguerite-official"
      url: "https://marguerite.gxggm.com/api/mcp/v1"
      # 方式一：进程环境变量（推荐，Key 不落配置文件）
      bearer_token_env: "MARGUERITE_MCP_TOKEN"
    - name: "marguerite-official-ref"
      url: "https://marguerite.gxggm.com/api/mcp/v1"
      # 方式二：加密凭证台账引用 <scope>/<id>
      bearer_token_ref: "mcp/official"
```

解析优先级：`bearer_token_env` > `bearer_token_ref` > 无认证。两条都不配时保持旧的
无认证行为（不发 `Authorization`）；**一旦声明了引用而密钥缺失、为空或类型不符，
构造直接报错并跳过该服务器，不会退化成匿名请求**。Key 只驻留内存：
`BearerToken` 的 `Debug` 输出不含明文，配置、列表与日志里只出现
`bearerTokenConfigured` 之类的布尔事实。凭证台账写入走既有的 BYOK 主密钥加密。

协议版本由服务端协商：网关 `initialize` 发送 `2024-11-05`，官方端点在
`SUPPORTED_PROTOCOL_VERSIONS` 内按请求版本应答，超出范围时回落到 `2025-03-26`。

## 工具注册表（`core/src/mcp/registry.rs`）

统一封装工具执行入口，`ToolExecutor` trait：

```rust
#[async_trait]
pub trait ToolExecutor: Send + Sync {
    fn name(&self) -> &str;
    fn description(&self) -> &str;
    async fn execute(&self, args: &HashMap<String, String>) -> Result<ToolResult>;
    fn input_schema(&self) -> serde_json::Value { serde_json::json!({}) }
}
```

工具循环通过注册表调用工具，结果归并回上下文。

## 服务端（`core/src/mcp/server.rs`）

Marguerite 自身也可作为 MCP 服务器，对外暴露工具：

- **标准 MCP 协议**：HTTP JSON-RPC 请求处理。
- **工具暴露与权限控制**：仅暴露注册且授权的工具。
- **运行控制**：`start()` / `stop()` / `is_running()`，支持端口绑定。

## CLI 管理命令

当前 CLI 仅暴露 `list` 一个动词，用于查看 `config.yaml` 中已声明的 MCP 服务器（连接由引擎在启动时依据 `mcp.servers` 自动建立，无需单独的 `connect` 子命令）：

```bash
marguerite mcp list      # 列出 config.yaml 中已配置的 MCP 服务器
```

> 未匹配到已知子命令时，`mcp` 会打印内嵌帮助并退出（退出码 0）。`connect` / `add` / `remove` 等动词尚未在 CLI 暴露——新增服务器请直接编辑 `config.yaml` 的 `mcp.servers` 字段。

## 关键设计

- **超时与容错**：工具调用默认超时 30s，失败可重试。
- **缓存策略**：工具清单 5 分钟 TTL，减少频繁握手。
- **权限**：服务端暴露工具前校验权限，避免越权调用。

## 宝塔面板（BaoTa）MCP 接入

将宝塔面板（站点 / 数据库 / 文件 / 计划任务 / SSL / 日志 / 终端）封装为**标准 HTTP MCP 服务**，由 Marguerite 引擎通过 `config.mcp.servers` 中带 `url` 的条目在启动时 `best-effort` 连接并注入工具面。

### 架构走向

```
┌──────────────────┐  HTTP JSON-RPC   ┌──────────────────────────────┐
│ Marguerite 引擎   │ ───────────────→ │ baota_bridge/mcp_server.py   │
│ (Orchestrator)    │  tools/list/call │  (BaotaMcpApi 扩展 BaotaAPI) │
│ add_mcp_client()  │ ←─────────────── │  127.0.0.1:18799             │
└──────────────────┘                  └──────────────────────────────┘
```

- Python 服务独立于 Rust 引擎运行，**不需要**将 `baota_bridge` 代码 vendoring 进 Marguerite 仓库。
- 引擎侧默认 `mcp.servers` 为空 → 零行为变化；仅当配置了带 `url` 的宝塔条目才激活。

### 1. 服务端位置与依赖

| 项 | 路径 |
|----|------|
| MCP 服务入口 | `<你的工作目录>\tools\baota_bridge\mcp_server.py` |
| 底层 API 封装 | 同目录 `baota_api.py`（`BaotaAPI`，已处理 auth/CSRF/Playwright 登录） |
| 凭据模板 | 同目录 `.env.example` → 复制为 `.env` |

依赖（在 `baota_bridge` 自己的 venv 中安装）：`flask`/`http.server`（标准库即可）、`requests`、`pycryptodome`、`playwright`（终端/登录需要）。

### 2. 配置凭据（`.env`）

复制 `.env.example` 为 `.env` 并填入真实值（`.env` 已在 `.gitignore`，切勿提交）：

```dotenv
BAOTA_PANEL_URL=http://<面板IP>:<端口>/<安全入口>
BAOTA_USERNAME=<面板账号>
BAOTA_PASSWORD=<面板密码>
BAOTA_SECRET_KEY=<至少32字节随机串，python -c "import secrets;print(secrets.token_urlsafe(32))">
BAOTA_STATE_FILE=./baota_state.enc      # 会话 cookie 加密落盘位置
BAOTA_DRY_RUN=true                       # true=写操作只打印不执行
BAOTA_CONFIRM_EXEC=true                  # true=baota_exec_shell 必须显式 confirm=true 才真执行
```

> 安全声明：服务仅监听 `127.0.0.1`，绝不暴露公网；凭据不硬编码，会话密钥加密保存于 `BAOTA_STATE_FILE`。

### 3. 启动服务

```bash
cd <你的工作目录>\tools\baota_bridge
.venv\Scripts\python.exe mcp_server.py --host 127.0.0.1 --port 18799
```

- `GET  http://127.0.0.1:18799/` → 健康检查 `{"ok":true}`
- `POST http://127.0.0.1:18799/` → JSON-RPC 2.0：`initialize` / `tools/list` / `tools/call`
- 懒加载 `BaotaAPI`，启动**不要求**面板配置立即有效；首次调用工具时才真正建连。

### 4. 接入 Marguerite（`config.mcp.servers`）

编辑 `~/.marguerite/config.yaml`，在 `mcp.servers` 增加一条带 `url` 的条目：

```yaml
mcp:
  servers:
    - name: "baota"
      url: "http://127.0.0.1:18799"
      # command / args / env 为子进程式可选字段，URL 模式留空即可
```

引擎 `Orchestrator::new` 注册完内置工具后，会遍历带 `url` 的条目，在独立 OS 线程 + `tokio` current-thread runtime 中 `connect()` 并 `list_tools()`；失败仅打印 `[mcp]` 告警、不阻断启动。连接成功后工具合并进 `describe_tools_for_llm()`（本地优先、同名冲突本地胜出），LLM 工具面与执行路由（`tool_cycle.rs` / `acp/session.rs`）均可调用。

### 5. 暴露的工具（19 个，前缀 `baota_`）

| 工具 | 能力 |
|------|------|
| `baota_system_info` | 系统服务概览 |
| `baota_network_info` | 网络流量信息 |
| `baota_exec_shell` | 面板终端执行 shell（尊重 `DRY_RUN`；非 dry-run 须 `confirm=true`） |
| `baota_list_sites` / `baota_get_site` / `baota_create_site` / `baota_set_site_status` | 站点管理（列/查/建/启停） |
| `baota_list_files` / `baota_read_file` / `baota_write_file` / `baota_upload_file` | 文件管理（列/读/写/上传） |
| `baota_list_databases` / `baota_create_database` | 数据库管理 |
| `baota_list_ftp` / `baota_create_ftp` | FTP 账号 |
| `baota_list_cron` / `baota_add_cron` | 计划任务（列/增） |
| `baota_list_ssl` | SSL 证书（best-effort，随面板版本） |
| `baota_get_logs` | 面板操作日志 |

### 6. 安全护栏

- `baota_exec_shell` 默认 `DRY_RUN` 仅返回 `{status:true,msg:"dry-run"}`；要真正执行必须 `confirm=true` 且 `BAOTA_DRY_RUN=false`。
- 未知工具返回 JSON-RPC `-32601` 错误；调用失败在 `content[].isError` 标记。

### 7. 验证

```bash
# 引擎侧
cargo test -p marguerite-core --lib            # 基线 1152 passed（含 MCP 工具面合并测试）
marguerite mcp list                            # 应列出 name=baota 的已配置服务器

# 服务侧（独立进程）
curl http://127.0.0.1:18799/                  # {"ok":true}
curl -X POST http://127.0.0.1:18799/ -H 'Content-Type: application/json' \
  -d '{"jsonrpc":"2.0","id":1,"method":"tools/list","params":{}}'   # 返回 19 个 baota_* 工具
```
