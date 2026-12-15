# Python 侧车（OpenSquilla）

<cite>
**本文档引用的文件**   
- [pyengine/pyproject.toml](file://pyengine/pyproject.toml)
- [pyengine/README.md](file://pyengine/README.md)
- [btpanel-mcp/pyproject.toml](file://btpanel-mcp/pyproject.toml)
- [btpanel-mcp/README.md](file://btpanel-mcp/README.md)
- [btpanel-mcp/smoke_stdio.py](file://btpanel-mcp/smoke_stdio.py)
- [btpanel-mcp/btpanel_mcp/cli.py](file://btpanel-mcp/btpanel_mcp/cli.py)
- [btpanel-mcp/btpanel_mcp/mcp_server.py](file://btpanel-mcp/btpanel_mcp/mcp_server.py)
- [pyengine/src/opensquilla/cli/main.py](file://pyengine/src/opensquilla/cli/main.py)
- [pyengine/src/opensquilla/channels/registry.py](file://pyengine/src/opensquilla/channels/registry.py)
- [pyengine/src/opensquilla/gateway_client.py](file://pyengine/src/opensquilla/gateway_client.py)
- [pyengine/src/opensquilla/tools/registry.py](file://pyengine/src/opensquilla/tools/registry.py)
- [core/src/pyengine/sidecar.rs](file://core/src/pyengine/sidecar.rs)
</cite>

## 目录
1. [角色定位与生命周期](#角色定位与生命周期)
2. [命令族结构](#命令族结构)
3. [包配置与构建扩展](#包配置与构建扩展)
4. [渠道注册与会话存储](#渠道注册与会话存储)
5. [工具集合与 Office 套件](#工具集合与-office-套件)
6. [BTPanel MCP 与标准输入通信](#btpanel-mcp-与标准输入通信)
7. [sidecar 与 Gateway 的数据流转及错误传播](#sidecar-与-gateway-的数据流转及错误传播)
8. [依赖关系分析](#依赖关系分析)
9. [性能与可维护性考虑](#性能与可维护性考虑)
10. [故障排查指南](#故障排查指南)
11. [总结](#总结)

## 角色定位与生命周期

Python 侧车是 Marguerite 桌面端的 OpenSquilla Python 运行时，负责把 Rust 核心不擅长处理、需要完整 Python 生态的能力集中到一个独立子进程中。它对外暴露三类能力：

| 能力 | 提供位置 | 典型用途 |
|---|---|---|
| HTTP/WS Gateway | `src/opensquilla/gateway/` | WebSocket 会话、RPC 方法、静态控制台 |
| 多渠道消息 | `src/opensquilla/channels/` | Telegram、DingTalk、Feishu、Slack、Matrix 等接入 |
| 工具与 Office | `src/opensquilla/tools/`、`src/opensquilla/office/` | 文档读写、搜索、沙箱调用、AI 工作流 |
| MCP 服务 | `src/opensquilla/mcp/`、`src/opensquilla/mcp_server/` | 消费外部 MCP 或作为 MCP Server |
| CLI 命令族 | `src/opensquilla/cli/` | gateway、channels、agents、migrate 等子命令 |

Rust 核心通过 `core/src/pyengine/sidecar.rs` 管理进程。生命周期由四个阶段组成：

```mermaid
stateDiagram-v2
    [*] --> 探测配置
    探测配置 --> 启动中 : SidecarConfig::start
    启动中 --> 健康检查等待 : spawn 子进程
    健康检查等待 --> 运行中 : /api/health 通过
    健康检查等待 --> 失败 : 健康超时
    运行中 --> 守护轮询 : 后台任务
    守护轮询 --> 重启中 : 健康检查失败
    重启中 --> 健康检查等待 : 指数退避后重新拉起
    守护轮询 --> 崩溃熔断 : 反复失败
    崩溃熔断 --> 降级
    降级 --> 运行中 : sidecar_start 显式恢复
    运行中 --> 已停止 : drop / stop
    已停止 --> [*]
```

**图来源** 
- [core/src/pyengine/sidecar.rs:1-200](file://core/src/pyengine/sidecar.rs#L1-L200)

关键约束如下：

- **解释器检测**：`SidecarConfig::detect()` 会寻找可用的 Python 3.12+ 解释器、pyengine 源码位置和空闲端口。
- **环境变量契约**：`PYTHONPATH` 指向 pyengine 的 `src` 目录，`Marguerite_HOME` 指向数据目录下的 `pyengine-home`，端口和日志级别按约定透传。
- **健康检查**：默认 90 秒窗口用于较重的网关启动，包括 embedding 模型加载；失败时进入指数退避重启。
- **预检状态**：`PreflightReport` 在进程内单例中缓存最近一次检测结果，并通过 `system.health` 返回。若缺失模块为空表示正常，否则标记为降级并生成前端可读的 `reason`。
- **版本边界**：`pyproject.toml` 要求 `requires-python = ">=3.12"`，类分类器也锁定 Python 3.12；CI 使用 mypy 的 `python_version = "3.12"`。

对初学者而言，这个“抽离”的核心价值在于：Office 文档生成、MCP SDK、多种聊天平台 SDK、向量库和模型库体积大、安装不稳定、崩溃风险高于纯 API 转发层。把它们放在侧车后：

1. Rust core 保持无全局状态、体积小且行为稳定；
2. 缺少 `numpy` 之类的可选依赖只导致局部降级，而不是整个桌面端无法启动；
3. 健康面板能直接显示“实际使用的解释器路径”“实际加载的 pyengine 源码路径”“具体缺失模块”，避免用户只看到日志却感知不到问题。

当 Gateway 需要某个 Python 能力但找不到对应入口、或者 Python 子进程不可用时，上层应当把“离线”语义收敛为明确的 501 响应，而不是静默成功或抛出内部异常。这样前端才能用统一策略显示“功能当前不可用”。

**章节来源**
- [core/src/pyengine/sidecar.rs:1-200](file://core/src/pyengine/sidecar.rs#L1-L200)
- [pyengine/pyproject.toml:1-50](file://pyengine/pyproject.toml#L1-L50)
- [pyengine/README.md:1-30](file://pyengine/README.md#L1-L30)

## 命令族结构

OpenSquilla 的 CLI 入口由 Typer 构建，采用“顶层回调 + 多个子应用”的分发方式。所有子应用先导入再注册，使帮助信息、选项解析和 profile 初始化具有一致的执行时机。

```mermaid
flowchart TD
    A["命令行 argv"] --> B["_top_level_command_index 找到首级命令"]
    B --> C{"是否需要提前激活 profile"}
    C -->|是| D["写入 OPENSQUILLA_PROFILE"]
    C -->|否| E["跳过"]
    D --> F["_load_env_for_active_home 加载 .env"]
    E --> F
    F --> G{"是否恢复离线模式"}
    G -->|是| H["直接设置 OPENSQUILLA_RECOVERY_OFFLINE=1"]
    G -->|否| I["warn_if_proxy_ignored 警告代理忽略"]
    H --> J["Typer 创建 app"]
    I --> J
    J --> K["注册 channels 子应用"]
    J --> L["注册 agents 子应用"]
    J --> M["注册 migrate、recovery、config 等子应用"]
    J --> N["gateway_app 作为独立 entry point"]
```

**图来源** 
- [pyengine/src/opensquilla/cli/main.py:1-200](file://pyengine/src/opensquilla/cli/main.py#L1-L200)

### 顶层分发要点

| 行为 | 作用 |
|---|---|
| `_top_level_command_index` | 忽略 `--profile`、`--profile=`、`--` 和普通参数之前的一串前导标志，准确定位真正命令 |
| `_preactivate_profile_from_argv` | 在 dotenv 引导之前写出 `OPENSQUILLA_PROFILE`，保证后续导入读取到正确配置文件名 |
| `_is_offline_import_verification` | 让 `migrate verify-opensquilla-import` 这类内部校验走离线路径，避免 `.env` 选择污染导入过程 |
| `_RECOVERY_OFFLINE` | 兼容 Electron 传入的环境变量以及以 `recovery` 为命令时的特殊引导 |
| `_main_callback` | 每次命令回调统一安装结构化日志、激活 profile，并在非恢复模式下重复加载环境 |
| `app.add_typer` | 把 `channels`、`agents`、`config`、`cost`、`diagnostics`、`cron`、`dist`、`mcp-server`、`migrate`、`recovery`、`models`、`ensemble`、`providers` 等子命令挂到同一入口 |

`pyproject.toml` 定义了三个关键入口：

| 脚本名 | 目标 | 说明 |
|---|---|---|
| `opensquilla` | `opensquilla.cli.main:app` | 通用 CLI 入口 |
| `gateway` | `opensquilla.cli.main:gateway_app` | 网关实际进程入口 |
| `btpanel-mcp` | `btpanel-mcp/pyproject.toml` | 独立包，由 btpanel-mcp 自身定义 |

需要注意：Gateway 的进程启动描述出现在 `core/src/pyengine/sidecar.rs` 中，示例指向 `<python_exe> -m Marguerite.cli.main gateway run`；而仓库当前 Python 包名为 `opensquilla`。编写部署脚本时应以 `pyproject.toml` 的实际 `[project.scripts]` 为准，不要盲目沿用历史注释中的包名。

**章节来源**
- [pyengine/src/opensquilla/cli/main.py:1-200](file://pyengine/src/opensquilla/cli/main.py#L1-L200)
- [pyengine/pyproject.toml:50-75](file://pyengine/pyproject.toml#L50-L75)
- [btpanel-mcp/pyproject.toml:1-18](file://btpanel-mcp/pyproject.toml#L1-L18)
- [core/src/pyengine/sidecar.rs:1-30](file://core/src/pyengine/sidecar.rs#L1-L30)

## 包配置与构建扩展

OpenSquilla 使用 hatchling 构建，包名是 `opensquilla`，当前版本是 `0.5.2`，描述强调它是“带原生 MCP 工具和多渠道消息能力的 microkernel Python agent runtime”。

| 配置项 | 取值 | 影响 |
|---|---|---|
| `name` | `opensquilla` | pip / hatch wheel 中的包标识 |
| `version` | `0.5.2` | 随发布元数据进入 wheel |
| `requires-python` | `>=3.12` | 不支持低于 3.12 的解释器 |
| `build-backend` | `hatchling.build` | 使用 hatchling 的标准构建后端 |
| `packages` | `src/opensquilla` | 仅打包 `src/opensquilla` 下的包 |
| `artifacts` | `src/opensquilla/gateway/static/dist/**` | 把已构建的前端产物打进 wheel |
| `[project.scripts]` | `opensquilla`、`gateway` | 安装后生成的可执行脚本 |

`pyproject.toml` 还通过 `[tool.hatch.build.targets.wheel.force-include]` 把根级 `migrations/` 目录以 `opensquilla/_migrations/` 的形式打入 wheel。这意味着迁移文件既存在于开发仓库根目录，又必须随包一起发布；如果新建了迁移脚本却没有放进 `force-include`，wheel 安装后将找不到该迁移。

`force-include` 中还列出了一批 HTML coder、PPTX references 和 `html-coder/references/add-css-style.md` 等引用资源。它们不属于 Python 代码，但因技能集运行时需要被导入，所以由构建系统显式复制。

构建钩子通过 `[tool.hatch.build.hooks.custom]` 声明存在一个自定义 hook，其设计意图是让标准 wheel 和 sdist 在未匹配 WebUI 时关闭构建，Editable 安装则跳过该钩子。sdist 仍保留 WebUI 制品，因此下游 wheel 构建不需要 Node.js；同时刻意排除个人音频资源，防止普通源码归档泄露隐私内容。

可选依赖分组很值得注意：

| 分组 | 关键包 | 建议 |
|---|---|---|
| 核心依赖 | starlette、uvicorn、pydantic、sqlalchemy、websockets、yoyo-migrations、httpx、rich、typer 等 41 项 | 始终安装 |
| `dev` | pytest、pytest-asyncio、mypy、ruff | 测试和 lint 必需 |
| `memory` | tiktoken、jieba | 分层记忆召回和分词 |
| `recommended` | lightgbm、onnxruntime、scikit-learn、onnxruntime 等 | 桌面安装包不含内置推理运行时属于预期行为 |
| `mcp` | mcp>=1.2.0 | 标准 MCP 客户端能力 |
| `msg` | extract-msg>=0.48 | Outlook `.msg` 附件提取 |
| `matrix`、`matrix-e2e` | matrix-nio | Matrix 渠道测试 |
| `document-extras` | weasyprint | 文档增强 |
| `swebench` | datasets、swebench | SWE-bench 评测 |

依赖区间的口径遵循 `>=实测最小版本,<<下一个大版本` 规则。例如 starlette 下界来自锁文件跑通结果，上界停在下一个大版本之前，因为大版本升级曾引发收集期类型错误。修改区间时必须同时更新 `pyproject.toml` 与锁文件，并复跑单元测试和 Gateway 相关测试。

`tool.ruff` 指定 Python 3.12 目标、100 字符行长和部分规则集；大量技能模板脚本通过 per-file ignore 保持原始排版。`tool.mypy` 也固定 3.12 平台和 linux 目标，并对第三方 SDK 列表使用 `ignore_missing_imports`。

**章节来源**
- [pyengine/pyproject.toml:1-200](file://pyengine/pyproject.toml#L1-L200)
- [pyengine/pyproject.toml:201-262](file://pyengine/pyproject.toml#L201-L262)
- [pyengine/README.md:20-91](file://pyengine/README.md#L20-L91)

## 渠道注册与会话存储

渠道能力集中在 `pyengine/src/opensquilla/channels/`。`registry.py` 是发现驱动的注册中心，承担“配置文件 → 入口模型 → 构建函数”的中间环节。

```mermaid
classDiagram
    class ChannelRegistration {
        +str type_name
        +BaseModel entry_model
        +Callable build_channel
    }

    class Registry {
        +discover_channel_names() list~str~
        +parse_channel_entry(value) BaseModel
        +markdown_render_hint_for(type_name) str
        +channel_type_for_name(config, name) str
    }

    class SlackChannel {
        +str type
        +dict config
        +send(message)
    }

    class FeishuChannel {
        +str type
        +dict config
        +send(message)
    }

    class ChannelEntry {
        +str name
        +str type
        +bool enabled
        +str agent_id
    }

    Registry --> ChannelRegistration : "解析出"
    ChannelRegistration --> ChannelEntry : "绑定"
    ChannelRegistration --> SlackChannel : "build"
    ChannelRegistration --> FeishuChannel : "build"
```

**图来源** 
- [pyengine/src/opensquilla/channels/registry.py:1-200](file://pyengine/src/opensquilla/channels/registry.py#L1-L200)

### 注册机制

注册表不是简单枚举磁盘文件，而是有明确屏蔽逻辑：

1. `pkgutil.iter_modules` 列出 `opensquilla.channels` 下的非包模块。
2. 去掉以下划线开头的模块。
3. 从 `_INTERNAL` 中剔除 admission、contract、delivery_store、manager、transports、types 等支撑模块。
4. 从 `_HIDDEN` 中暂时隐藏 msteams、terminal、websocket 等尚未完全上线的实现。

这带来一个重要纪律：**新增文件不会自动变成可用渠道**。只有文件既是合法模块、又不在屏蔽集合里、还能匹配对应的 `*ChannelEntry` Pydantic 模型，才会进入候选清单。

此外，`discover_channel_names()` 的结果还会被传给 `_declared_text_rendering`，再通过 `importlib.import_module(f"opensquilla.channels.{type_slug}")` 安全导入适配器模块。由于黑名单已经限制了可导入的名称空间，配置文件中的 `type` 字段即便被恶意篡改，也不能随机导入任意路径模块。

`OUTBOUND_TEXT_RENDERING` 是一个重要的契约扩展点：适配器可以声明自己的 Markdown 渲染语义，注册表据此决定是否向提示词注入 Plain Text 提醒。目前已覆盖 verbatim、rewritten、mixed 等类型，Slack 和 Feishu 还有专门的提示文案。

### 迁移与 SQLite 存储

项目使用 yoyo-migrations 做数据库演进，迁移脚本位于 `pyengine/migrations/`，命名形如 `V001__initial_schema.py`、`V032__meta_launch_discard_tombstones.py`。这些脚本负责调度任务、会话成本汇总、转录、计划修订、sandbox token、协作状态等项目表结构的演化。

```mermaid
flowchart LR
    A["新业务表或字段变更"] --> B["创建 migrations/VNNN__xxx.py"]
    B --> C["确认 yoyo 迁移编号唯一"]
    C --> D["把 migrations/ 加入 force-include 映射"]
    D --> E["本地验证 VNNN 可从空库应用到最新版本"]
    E --> F["回归既有数据路径"]
    F --> G["提交迁移脚本"]
```

[此图为概念流程，不对应单一源码节点]

常见陷阱是“写了 SQL 却没打进 wheel”，此时 `pip install` 后运行出现“找不到相应迁移”的现象；另一个陷阱是把 `migrations/` 目录当作 Python 包的普通源目录，而实际发布路径是 `opensquilla/_migrations/`。

### 会话与传输

渠道层除了通道适配器外，还提供 `transports.py`、`websocket.py`、`stream_policy.py`、`admission.py`、`system_messages.py` 等支撑组件，共同承担会话准入、流控策略、系统消息、传输协议和交付存储等职责。新增渠道时通常不应绕过这些横切关注点，而应该复用它们的入队、限流、投递和审计接口。

**章节来源**
- [pyengine/src/opensquilla/channels/registry.py:1-200](file://pyengine/src/opensquilla/channels/registry.py#L1-L200)
- [pyengine/pyproject.toml:1-100](file://pyengine/pyproject.toml#L1-L100)

## 工具集合与 Office 套件

`pyengine/src/opensquilla/tools/` 不是单一实现目录，而是一个完整的“工具基础设施 + 可见性 + 策略 + 包装”层。真正的动作实现散落在多处，但工具的注册、调用入口、Schema 校验、SSRF 防护、写追踪、路径租约、差异保留等都集中在这一层。

| 目录或文件 | 职责 |
|---|---|
| `tools/registry.py` | 工具注册与发现 |
| `tools/types.py` | 工具返回值、上下文与策略的共享类型 |
| `tools/dispatch.py` | 工具调度的统一入口 |
| `tools/schema_validation.py` | 参数 Schema 校验 |
| `tools/ssrf.py` | SSRF 防御 |
| `tools/path_lease.py` | 操作路径租约 |
| `tools/write_tracking.py` | 写操作追踪 |
| `tools/projected_arguments.py` | 参数投影 |
| `tools/boundary.py` | 工具边界 |
| `tools/tool_boundary.py` | 外层边界契约 |
| `tools/policy_*` | 策略配置、运行时策略、策略辅助与最终化 |

办公相关能力由 `pyengine/src/opensquilla/office/` 承载，并由 Gateway 路由暴露给上层调用。核心依赖覆盖了 Python 官方办公栈：

| 依赖 | 用途 |
|---|---|
| python-docx>=1.1.0 | Word docx 编辑 |
| openpyxl>=3.1.0 | Excel xlsx 读写 |
| python-pptx>=1.0.0 | PowerPoint pptx 生成 |
| pypdf>=4.0.0 | PDF 解析 |
| reportlab>=4.0.0 | PDF/报告绘制 |
| pdfplumber>=0.11 | PDF 抽取 |
| html2text>=2024.2 | HTML 转纯文本 |
| readability-lxml>=0.8 | 正文提取 |
| beautifulsoup4>=4.12 | HTML/XML 解析 |
| lxml | 底层 XML/HTML 处理 |
| pillow>=10.0 | 图像处理 |
| cachetools>=5.3 | 通用缓存 |

对于只想体验基础能力的用户，不必安装 `recommended` 或 heavy extras。文档读取、Word/PPT/Excel 生成、PDF 处理等能力已在核心依赖中声明，因此即使缺少 lightgbm、scikit-learn、onnxruntime，也不会阻断常规办公工具链。

### 新增工具的建议流程

1. 先在现有 `tools/` 基础设施上完成参数解析、Schema 和安全校验；
2. 将工具注册到 `tools/registry.py`；
3. 如果是面向用户的长任务，优先考虑工具包装层的 `envelope`、`write_tracking`、`mutation_receipts` 等机制；
4. 若工具涉及沙箱、权限或路径隔离，复用 `path_lease.py`、`write_policy.py`、`boundary.py`；
5. 补齐测试后再启用工具可见性，避免误暴露实验能力；
6. 若是 Office 场景，优先在 `office/` 或 `skills/` 的工具链中组织实现，而不是把业务逻辑直接塞进 Gateway 路由。

**章节来源**
- [pyengine/pyproject.toml:20-120](file://pyengine/pyproject.toml#L20-L120)
- [pyengine/src/opensquilla/tools/registry.py](file://pyengine/src/opensquilla/tools/registry.py)

## BTPanel MCP 与标准输入通信

`btpanel-mcp` 是一个独立包，名称是 `btpanel-mcp`，版本 `0.1.0`，使用 setuptools 构建。它实现了 MCP 协议版本 `2024-11-05`，并强调零第三方依赖：stdio 和 SSE 都基于 Python 标准库完成。

### 入口与传输

`cli.py` 使用 argparse，支持两种子命令：

| 子命令 | 输出 | 特点 |
|---|---|---|
| `stdio` | 标准输入/输出换行分隔 JSON-RPC | MCP 客户端默认传输 |
| `sse --host 127.0.0.1 --port 8765` | HTTP+SSE | 仅限环回地址，GET `/sse`、POST `/message?sessionId=xxx` |

```mermaid
sequenceDiagram
    participant Client as "MCP 客户端"
    participant Stdio as "stdio 子进程"
    participant Server as "BtMCP"
    participant API as "BaotaAPI"

    Client->>Stdio: initialize 请求
    Stdio->>Server: 解析 protocolVersion
    Server-->>Client: initialize result 含 serverInfo 与 capabilities.tools
    Client->>Stdio: notifications/initialized
    Client->>Stdio: tools/list
    Stdio->>Server: 列举工具
    Server-->>Client: tools 列表及 inputSchema
    Client->>Stdio: tools/call
    Stdio->>Server: 校验凭据与高危命令
    alt 配置齐全
        Server->>API: 执宝塔面板请求
        API-->>Server: 接口响应
        Server-->>Client: content
    else 缺凭据
        Server-->>Client: isError=true 和友好错误
    end
```

**图来源** 
- [btpanel-mcp/btpanel_mcp/cli.py:1-63](file://btpanel-mcp/btpanel_mcp/cli.py#L1-L63)
- [btpanel-mcp/btpanel_mcp/mcp_server.py:1-200](file://btpanel-mcp/btpanel_mcp/mcp_server.py#L1-L200)

### 配置与安全检查

服务端构造于 `mcp_server.py`，其中包含几个重要契约：

1. `PROTOCOL_VERSION` 固定为 `2024-11-05`；
2. 所有写操作默认 dry-run，除非显式关闭；
3. `baota_exec` 白名单只允许 `df`、`free`、`uptime`、`pwd`、`ls`，并拒绝分号、管道、重定向、Shell 替换等控制字符；
4. `BAOTA_CONFIRM_EXEC` 开启时还需要二次确认；
5. `baota_health` 在无凭据时仍应返回配置状态，不抛错；
6. 未知工具调用返回 JSON-RPC `error`，而不是内部异常；
7. 所有工具失败时尽量给出 `content` 中包含的配置提示，例如要求填写 `BAOTA_BASE_URL`。

环境变量如下：

| 变量 | 是否必填 | 用途 |
|---|---|---|
| `BAOTA_BASE_URL` | 调工具时必填 | 面板地址，包含安全路径 |
| `BAOTA_SESSION_FILE` | 二选一 | 浏览器 Cookie 导出的会话 JSON |
| `BAOTA_REQUEST_TOKEN` | 二选一 | Windows 面板风格的 token |
| `BAOTA_DRY_RUN` | 否 | 默认 true |
| `BAOTA_CONFIRM_EXEC` | 否 | 默认 true |

### Smoke 测试

`smoke_stdio.py` 是一个无需真实面板凭据就能运行的冒烟脚本。它的流程是：

1. 清除 `BAOTA_BASE_URL`、`BAOTA_SESSION_FILE`、`BAOTA_REQUEST_TOKEN`；
2. 强制 `BAOTA_DRY_RUN=true`；
3. 以 `subprocess` 启动 `-m btpanel_mcp.cli stdio`；
4. 发送 `initialize`，断言协议版本和服务器名称；
5. 发送 `notifications/initialized`；
6. 发送 `tools/list`，断言至少 19 个工具且包含一组固定的 18 个预期名称；
7. 调用 `baota_sites_list`，验证 `isError=true` 且错误文本中包含 `BAOTA_BASE_URL`；
8. 调用 `baota_health`，验证无凭据时也成功；
9. 调用不存在工具，验证返回 JSON-RPC error；
10. 调用 `ping`，验证空 result；
11. 在 finally 中关闭输入并在 5 秒后终止卡住的子进程。

这个脚本的价值在于：它不只是测“能否启动”，还覆盖了 MCP 握手、工具列表完整性、凭据缺失时的错误形态、未知工具处理和存活探测，非常适合在集成流水线中加入。

**章节来源**
- [btpanel-mcp/pyproject.toml:1-18](file://btpanel-mcp/pyproject.toml#L1-L18)
- [btpanel-mcp/README.md:1-132](file://btpanel-mcp/README.md#L1-L132)
- [btpanel-mcp/btpanel_mcp/cli.py:1-63](file://btpanel-mcp/btpanel_mcp/cli.py#L1-L63)
- [btpanel-mcp/btpanel_mcp/mcp_server.py:1-200](file://btpanel-mcp/btpanel_mcp/mcp_server.py#L1-L200)
- [btpanel-mcp/smoke_stdio.py:1-149](file://btpanel-mcp/smoke_stdio.py#L1-L149)

## sidecar 与 Gateway 的数据流转及错误传播

侧车与 Gateway 之间存在两条主要数据面：

1. **Gateway 作为消费者**：`pyengine/src/opensquilla/gateway_client.py` 提供了可复用的异步 WebSocket RPC 客户端，供非 CLI 适配器连接 OpenSquilla Gateway。
2. **侧车作为生产者**：Rust 侧负责拉起 Python Gateway 子进程，健康轮询、重启、崩溃熔断，并把预检结论暴露给上层。

GatewayRPCClient 的握手顺序是：建立 WebSocket、接收 `connect.challenge`、发送带 role 和 scopes 的 `connect`、收到 `hello-ok` 后才分配监听任务和心跳任务。此后 `call()` 用 UUID 作为请求 id，把 Future 登记进 pending map，收到响应后取出并解包。

```mermaid
sequenceDiagram
    participant Caller as "Python 调用方"
    participant RPC as "GatewayRPCClient"
    participant WS as "WebSocket"
    participant GW as "OpenSquilla Gateway"

    Caller->>RPC: connect(url)
    RPC->>WS: 连接并规范 URL
    WS-->>RPC: connect.challenge
    RPC->>GW: connect(role=operator)
    GW-->>RPC: hello-ok 含 policy
    RPC->>RPC: 创建监听与心跳任务
    Caller->>RPC: call(method, params)
    RPC->>WS: req(id, method, params)
    GW-->>WS: ok + payload 或 error
    alt 成功
        RPC-->>Caller: payload
    else 失败
        RPC-->>Caller: GatewayRPCError(code, message, data)
    end
```

**图来源** 
- [pyengine/src/opensquilla/gateway_client.py:1-200](file://pyengine/src/opensquilla/gateway_client.py#L1-L200)

GatewayRPCError 把 method、code、message、data 一起暴露出来，方便上层区分“连接失败”“超时”“RPC 返回错误对象”等情况。`normalize_gateway_url()` 会自动处理 http、https、ws、wss 以及根路径映射为 `/ws`，调用方不需要拼出一堆边界分支。

### 错误传播矩阵

| 出错位置 | 表现形式 | 建议向上层传播的方式 |
|---|---|---|
| WebSocket 未连接 | `ConnectionError("Gateway connection is not open")` | 直接返回离线或重试信号 |
| 连接阶段异常 | 清理 pending 后抛出封装错误 | 不吞掉原始异常，便于定位握手失败 |
| 请求超时 | `TimeoutError`，携带方法和超时时间 | 转为可重试的请求级错误 |
| Gateway 返回 `ok=false` | `GatewayRPCError`，携带 code/message/data | 由上层决定降级或 501 |
| Python 进程未启动 | 健康检查未通过 | 返回降级状态，并附带缺失模块 |
| Gateway 已知但功能不可用 | 业务 code 为非成功码 | 返回 501 或等价“未实现/不可用”语义 |
| 离线恢复路径 | 跳过 `.env` 选择和代理检查 | 进入 recovery/offline 专用分支 |

关于 501 的一个实用原则是：**501 应该是 Gateway 对“这个能力在当前运行环境中未实现或不可用”的顶层契约，而不是 Python import 失败堆栈的原样透传**。用户界面看到的应该类似“Python 能力不可用”，配合 health 面板中的 `degraded`、`missing`、`reason`，运维人员才能知道下一步是该补依赖还是重启 sidecar。

**章节来源**
- [pyengine/src/opensquilla/gateway_client.py:1-200](file://pyengine/src/opensquilla/gateway_client.py#L1-L200)
- [core/src/pyengine/sidecar.rs:1-200](file://core/src/pyengine/sidecar.rs#L1-L200)

## 依赖关系分析

```mermaid
graph TB
    subgraph "Rust 主进程"
        Core["核心引擎"]
        Sidecar["sidecar 管理器"]
        Health["system.health 预检"]
    end

    subgraph "Python 侧车"
        CLI["CLI main 与子应用"]
        Gateway["Gateway RPC 客户端与服务"]
        Channels["渠道注册与传输"]
        Tools["工具与 Office"]
        Migrations["yoyo 迁移集"]
    end

    subgraph "外部依赖"
        SQLite[("SQLite")]
        MCP["外部 MCP 服务"]
        Panel["宝塔面板 API"]
    end

    Core --> Sidecar
    Sidecar --> CLI
    Health --> Sidecar
    CLI --> Gateway
    CLI --> Channels
    CLI --> Tools
    CLI --> Migrations
    Gateway --> SQLite
    Channels --> SQLite
    Tools --> SQLite
    Gateway --> MCP
    MCP --> Panel
```

**图来源** 
- [pyengine/pyproject.toml:1-120](file://pyengine/pyproject.toml#L1-L120)
- [core/src/pyengine/sidecar.rs:1-200](file://core/src/pyengine/sidecar.rs#L1-L200)
- [btpanel-mcp/btpanel_mcp/cli.py:1-63](file://btpanel-mcp/btpanel_mcp/cli.py#L1-L63)

主要依赖关系可以概括为：

- Rust sidecar 不直接 import opensquilla，而是通过进程命令、环境变量、HTTP 健康检查和预检报告交互；
- OpenSquilla CLI 统一加载 profile、`.env`、logging，再把子命令交给各子系统；
- channels 与 migration 都需要 sqlite 持久化；
- btpanel-mcp 通过标准 MCP 协议与上层 Agent/MCP 消费方通信，而不直接侵入 opensquilla 包内部实现；
- Office、search、provider、agent、scheduler、session、sandbox 等子系统通过 tool registry 和 gateway 路由协同。

## 性能与可维护性考虑

从实现层面看，有几个值得维持的优化点：

1. **健康检查窗口放宽到 90 秒**，适配 Python 侧车中较慢的 model 或 embedding 加载，减少误报重启；
2. **预检结果进程内缓存**，避免每次查询 health 都重新探测全部依赖；
3. **频道名发现只导入候选模块**，并且使用 `_declared_text_rendering` 对 `discover_channel_names()` 的结果再次过滤，降低配置注入带来的危险导入范围；
4. **GatewayRPCClient 用队列和 future 管理请求/响应**，限制消息大小和队列长度，避免单条大消息或泄漏的 pending future 拖垮事件循环；
5. **工具层普遍分离 schema、policy、visibility、SSRF、write tracking**，使新增工具时不必重复实现一致性检查；
6. **btpanel-mcp 的 exec 白名单与 shell 元字符拒绝**，避免“参数本身被当作安全参数”的错觉；
7. **btpanel-mcp SSE 仅监听 127.0.0.1**，降低误暴露风险；
8. **PyProject 依赖区间采用小步保守策略**，避免因上游大版本破坏行为而引入跨版本退化。

建议在新增 Python 能力时坚持以下实践：

- 可选能力使用 optional dependency 分组，不污染核心安装；
- 大型工具改为注册式，而不是在 Gateway 路由中硬编码实现；
- 持久化变更必须配 yoyo 迁移，并确保放入 `force-include`；
- 对外部 SDK 的导入异常要转换为有意义的错误码和 501/降级语义；
- 高危操作必须默认拒绝或 dry-run，并提供二次确认开关。

## 故障排查指南

### Python 版本不匹配

症状：解释器找不到模块，或 mypy、ruff、pip、hatchling 报错。

原因：项目要求 `>=3.12`，且 CI、ruff target-version、mypy python_version 都围绕 3.12。若系统默认 `python` 是更低版本，可能出现依赖解析错误或类型检查行为不一致。

处理建议：

1. 使用 `pyengine/README.md` 中给出的 venv 安装步骤；
2. 确认 `python --version` 不低于 3.12；
3. 检查 `core/src/pyengine/sidecar.rs` 中的 `detect_python` 实际选到的解释器是否与期望一致；
4. 不要把 3.13/3.14 的行为当作稳定契约，除非已经在本仓库验证过。

### 迁移缺失或路径不对

症状：迁移脚本存在于仓库 `migrations/` 目录下，但安装后无法执行或提示找不到。

原因：发布 wheel 的路径不是 `migrations/`，而是 `opensquilla/_migrations/`，由 `pyproject.toml` 的 `[tool.hatch.build.targets.wheel.force-include]` 控制。

处理建议：

1. 确认新迁移已被加入 `force-include`；
2. 确认迁移文件名符合 `VNNN__xxx.py` 递增约定；
3. 在虚拟环境中重新安装包，不要用旧 wheel；
4. 验证空库和应用到最新版都能通过。

### 工具注册但未生效

症状：渠道或工具出现在代码中，但没有出现在发现列表或 help 中。

可能原因：

- 模块名以 `_` 开头，会被注册表自动忽略；
- 模块在 `_INTERNAL` 或 `_HIDDEN` 中；
- 没有找到匹配的 `*ChannelEntry`；
- 工具没有注册到 `tools/registry.py`；
- 工具仍在 experimental 或未被显式开启可见性。

### 无凭据时报错难以理解

症状：调用 btpanel-mcp 工具得到 `isError=true`，但错误信息没有指明缺少哪个环境变量。

原因：`cli.py` 的 `_need_api` 会检查 base_url 和凭据来源，但某些 handler 可能没有统一使用它，或者提示文本不完整。

处理建议：

1. 先用 `baota_health` 查看配置状态；
2. 检查是否设置了 `BAOTA_BASE_URL`；
3. 检查 `BAOTA_SESSION_FILE` 或 `BAOTA_REQUEST_TOKEN`；
4. 用 `smoke_stdio.py` 验证无凭据路径是否正确返回友好错误；
5. 对写操作先确保 `BAOTA_DRY_RUN=true`。

### Gateway 返回 501 或 Python 能力不可用

症状：Gateway 返回离线、未实现或 Python 能力不可用。

含义：这不是网络抖动，而是契约层表达的“当前运行环境不提供该能力”。可能原因是侧车未启动、预检失败、依赖缺失、健康检查反复失败、或 Gateway 明确判定能力未注册。

处理建议：

1. 查看 `system.health` 中的 preflight JSON；
2. 若 `missing` 非空，按具体模块补充依赖；
3. 若 `degraded=true`，先解决依赖而非调优请求；
4. 检查 sidecar 是否处于 Degraded 或 Restarting；
5. 若健康检查频繁失败，查看 Python 子进程健康端点日志；
6. 对前端展示使用统一的“不可用”卡片，不要透传 Python 堆栈。

**章节来源**
- [pyengine/pyproject.toml:1-80](file://pyengine/pyproject.toml#L1-L80)
- [pyengine/README.md:1-91](file://pyengine/README.md#L1-L91)
- [btpanel-mcp/smoke_stdio.py:1-149](file://btpanel-mcp/smoke_stdio.py#L1-L149)
- [btpanel-mcp/btpanel_mcp/mcp_server.py:1-200](file://btpanel-mcp/btpanel_mcp/mcp_server.py#L1-L200)
- [core/src/pyengine/sidecar.rs:1-200](file://core/src/pyengine/sidecar.rs#L1-L200)

## 总结

Python 侧车把 OpenSquilla 的丰富生态收敛到一个受控子进程中，由 Rust sidecar 负责拉起、健康检查和生命周期保护。它的核心价值不是“又一个 Python 服务”，而是清晰的角色边界：

- Gateway miss 转交侧车，侧车无法提供能力时返回 501 等明确契约；
- 命令族通过 Typer 统一引导 profile、环境、日志，再分发到 channels、agents、migrate 等子应用；
- 包定义明确 Python 3.12 基线、依赖区间和 hatchling 构建契约；
- channel 注册采用发现加屏蔽表，避免隐藏或内部模块被误暴露；
- 工具层把注册、策略、边界、SSRF、写追踪与参数投影与业务实现解耦；
- Office 套件在核心依赖中提供基础办公能力，推理相关能力放入 optional dependency 组；
- btpanel-mcp 以零第三方依赖实现标准 MCP stdio/SSE 入口，并用 smoke 测试覆盖握手、工具列表、凭据缺失错误和健康端点；
- 数据面通过 WebSocket GatewayRPCClient 传递请求/响应，错误被收敛为结构化 `GatewayRPCError` 或 501 等上层契约。

扩展这个侧车的最好方式是：先确认需要的是“新 Python 工具”还是“新渠道”或“新 MCP 服务”，再按对应注册路径增加实现，补齐迁移、依赖、可见性与错误语义，最后用 smoke 或单元测试证明它在缺依赖、无凭据、未知工具和离线场景下都行为可预期。