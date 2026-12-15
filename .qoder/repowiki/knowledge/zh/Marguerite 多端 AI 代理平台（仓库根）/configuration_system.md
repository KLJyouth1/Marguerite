## 概述

Marguerite 仓库采用**分层、按进程边界隔离**的配置体系：核心 Rust CLI/引擎通过 YAML 配置文件加载，平台 Python Web 运行时通过 `platform.env` + `settings` 表加载，MCP 凭据则经加密凭证台账与环境变量注入。仓库根级 `config.yaml` 仅作为默认模板存在。

## 关键文件与包

- 仓库根配置模板：`config.yaml`（包含 `model` / `mcp.servers` / `memory` / `skills` / `log` 五大段）
- 核心配置内核：`core/src/persistence/config.rs`（Rust，Serde 定义 `LogConfig` / `ModelConfig` / `SecondaryModelConfig` / `McpConfig` / `McpServerConfig` 等结构体）
- 平台运行配置：`platform/app/config.py`（Python，`load()` 装配完整 `CFG` dict）
- 平台环境变量：`platform/config/platform.env.example` / `platform/config/platform.env`
- 站点页面白名单：`server/config/pages.json`

## 架构与约定

### 1. 位置分层：模板 → 用户覆盖 → 代码默认值

- 仓库根 `config.yaml` 是**默认配置模板**，注释标明“首次运行时会自动复制到 `~/.marguerite/config.yaml`”。
- 运行时实际读路径为 `~/.marguerite/config.yaml`，由 Rust 侧 `Config::load` 完成解析（模块头注明确写：`默认配置文件路径: ~/.marguerite/config.yaml`）。
- 测试与 CI 通过 `MARGUERITE_CONFIG_DIR` 重定向该目录（见 `core/tests/read_only_cli.rs`、`core/tests/process_turn_resume.rs` 等夹具设置该变量），从而避免污染真实用户目录。
- Python 端平台配置走另一条路径：`CONFIG_DIR = ROOT / "config"`，读取 `config/platform.env`；若不存在则从 `platform.env.example` 复制一份再写入进程环境。

### 2. 三个配置源按优先级合并

| 来源 | 格式 | 用途 | 读取方 |
|------|------|------|--------|
| 默认模板 | YAML（仓库根 `config.yaml`） | model/mcp/memory/skills/log 初始值 | Rust `Config::load` |
| 环境变量 | `.env` / `platform.env` 键值对 | HOST/PORT/SITE_NAME/支付密钥等 | `platform/app/config.py::_load_env_file` |
| 数据库 | SQLite `settings` 表 | 后台可覆盖的运行时开关 | Platform Python 侧 |

`platform/app/config.py` 中的设计原则注释声明：**零第三方依赖，所有可变配置落在 `config/platform.env` 与数据库 settings 表，不写死在代码**。

### 3. MCP 凭据的分离策略（secret_env / bearer_token_ref / dsn）

`McpServerConfig` 在 Rust 中定义了三种敏感值通道：

- `env`：**明文**键值对，可直接序列化落 YAML；
- `secret_env`：**仅存键名**，值由宿主进程环境注入，因此可安全回显给界面（提示「已挂载 secret」）；
- `bearer_token_env`：Bearer Token **的环境变量名**而非值；token 本体另存于加密凭证台账 `mcp/<server-name>`；
- `dsn`：数据库连接串只持久化、`skip_serializing_if` 控制回显，RPC 一律返回 `dsnConfigured` bool，禁止把 DSN 回给界面。

注释明确约束：`api_key`、`copilot_model.api_key` 均使用 `#[serde(skip_serializing)]`，即**密钥绝不落 YAML**。pyengine 迁移脚本 `hermes.py` 也会在迁移时对 config.yaml 做语法容错处理（`skipped` 记录）。

### 4. 模型配置的默认值与协议可选字段

`ModelConfig` 提供 `default_provider()` → `"deepseek"`、`default_model_name()` → `"deepseek-v4-pro"`、`default_base_url()` → `https://api.deepseek.com`；并带有 `wire_api`（Chat/Responses 双协议）与 `timeout_secs`（缺省 0）等字段，全部带 `#[serde(default)]` 以保证存量配置兼容。

### 5. 站点路由清单（运行时可配）

`server/config/pages.json` 以 JSON 数组形式列出前端静态页路由（如 `/index.html`、`/pro.html`、`/market.html`、`/account.html`、`/login.html` 等），供站点服务判断哪些 URL 应命中本地静态资源。

### 6. 构建期产物与发布

`platform/scripts/build_release.py` 将 `config/platform.env`、`config/platform.env.example` 等纳入构建产物清单，并在打包后计算 SHA-256，用于校验配置一致性。

## 约定的约束

- 用户覆盖目录由 `MARGUERITE_CONFIG_DIR` 覆盖（测试即依赖此约定隔离数据），默认 `~/.marguerite/`；Rust 与 Python 两端各自读取对应子集。
- 平台运行目录可由 `MARGUERITE_DATA_DIR` 覆盖（Python 侧读取后创建 `storage/packages/uploads/logs` 等子目录）。
- 密钥类字段一律不使用明文序列化到 YAML：`api_key`、`copilot_model.api_key`、`bearer_token_ref`、`dsn` 均以 `skip_serializing` / `skip_serializing_if` 或仅保存键名的方式规避落盘风险。
- 平台默认值集中在 `DEFAULTS` dict，`.env` 未覆盖的 key 通过 `os.environ.setdefault(key, value)` 补全，确保 `CFG` 字典一定完整可用。
- MCP server 的 `enabled` 字段缺省 `true`（旧配置零迁移即可用），但关闭仅影响运行期工具注册与对话注入，探测/编辑/RPC 仍保留。
- `pages.json` 由构建/部署脚本维护，新增页面需同时登记，属于被脚本守护的契约型配置。
