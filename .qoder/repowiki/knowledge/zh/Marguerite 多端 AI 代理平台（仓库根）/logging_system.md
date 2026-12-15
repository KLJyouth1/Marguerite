## 概述

Marguerite 是 Rust/Python/前端多语言 Monorepo，日志系统在 Rust 与 Python 两条代码路径上分别实现，并通过 CLI 启动入口和 gateway boot 流程统一装配。

## Rust 侧：tracing + tracing-subscriber

- 框架：`tracing` crate + `tracing_subscriber::fmt`，通过环境变量 `RUST_LOG` 控制全局 filter。默认级别为 `warn`，输出到 `stderr` 以避免污染 stdout 业务输出。
- 初始化点在 `core/src/cli/program.rs` 的 `Program::init_logging()`，在解析参数、加载配置之后调用，使用 `EnvFilter::try_from_default_env().unwrap_or_else(|_| "warn".into())` 构建 filter，并通过 `with_writer(std::io::stderr)` 指定 sink。
- 全局 subscriber 只初始化一次：若已存在则会打印 `日志初始化跳过（全局 subscriber 已存在）: {err}` 并继续执行，保证多次调用的安全性。
- 各模块通过 `use tracing::{debug, info, warn, error, trace};` 直接引用，例如 `memory/hooks.rs`、`memory/embedding.rs`、`tools/builtin.rs`、`gateway/server.rs`、`persistence/config.rs` 等大量文件中均按模块命名空间组织 `tracing` 调用。
- 未找到 `env_logger`/`slog`/`log4rs` 等替代方案的启用代码，当前仓库仅依赖 `tracing` 作为 Rust 侧唯一日志通道。

## Python 侧：structlog 标准库 + stdlib logging

- Gateway 主线使用 `structlog`。模块中典型写法为 `from opensquilla.gateway.boot import ...` 后 `log = structlog.get_logger(__name__)`（见 `boot.py`、`app.py`、`auth.py`、`channel_dispatch.py`、`attachment_ingest.py`、`agent_tasks.py` 等数十个文件）。
- 日志级别映射集中定义在 `pyengine/src/opensquilla/gateway/boot.py`：将字符串 `"CRITICAL"/"FATAL"/"ERROR"/"WARNING"/"WARN"/"INFO"/"DEBUG"/"TRACE"/"NOTSET"` 映射到 `logging.*` 常量，`TRACE` 对应 `logging.DEBUG`。
- `structlog.configure()` 的处理器链包含：`contextvars.merge_contextvars`（异步上下文变量透传）、`StackInfoRenderer`、`set_exc_info`；wrapper_class 使用 `make_filtering_bound_logger(logging.NOTSET)`，logger_factory 为 `std.lib.LoggerFactory()`。该配置位于 `_setup_structlog` / 相关函数中（由 boot 流程调用）。
- Level 解析函数 `_resolve_log_level(config)` 优先读取环境变量 `OPENSQUILLA_LOG_LEVEL`，其次回退到 `config.log_level`。
- Console handler：对 root logger `opensquilla_logger = logging.getLogger("opensquilla")` 设置 level，并追加 console handler 写入 stderr。
- File handler：当 `config.log_file_enabled` 时，以 `RotatingFileHandler` 写入 `<log_dir>/debug.log`，通过 `config.log_file_max_bytes` 与 `config.log_file_backup_count` 做轮转切割。
- 非结构化代码仍使用 stdlib `logging.getLogger(__name__)`，例如 `comfyui_routes.py`、`comfyui_jobs.py`、`comfyui_workflow.py` 等 ComfyUI 桥接模块以及 `server/app/*.py` 中的多个模块（`main.py`、`relay.py`、`superbrain/tracing.py`、`official_mcp/protocol.py`、`multitenant/auth.py` 等）。

## 日志级别约定

| 层级 | Rust (`tracing`) | Python (`logging`)
|------|------------------|--------------------
| TRACE | `trace!` | `logging.DEBUG`（`OPENSQUILLA_LOG_LEVEL=trace` 时才有效）
| DEBUG | `debug!` | `logging.DEBUG`
| INFO | `info!` | `logging.INFO`
| WARN | `warn!` | `logging.WARNING`（`warning` 亦支持）
| ERROR | `error!` | `logging.ERROR`
| CRITICAL/FATAL | — | `logging.CRITICAL` / `logging.FATAL`

Rust 侧默认 `warn`，Python 侧默认 `INFO`（`_setup_structlog` 中以 `log_level = _resolve_log_level(config)` 为准），都可通过环境变量覆盖。

## 输出位置约束

- Rust：所有 `tracing` 输出写 `stderr`；stdout 被保留给业务 JSON 输出（如 `CliExit`、JSON 命令结果），避免互相污染。
- Python：console handler 写 stderr；可选 file handler 写 `<log_dir>/debug.log`（按大小轮转，备份份数可配）。此外部分调试工具会把命令输出落盘到 `artifacts/*command-execution/records/<id>/output.log` 这类产物目录，不属于运行时日志通道。

## 关键文件

- `core/src/cli/program.rs` — Rust `Program::init_logging()`，`RUST_LOG` 默认 `warn`，`stderr` writer
- `pyengine/src/opensquilla/gateway/boot.py` — `_resolve_log_level`、`_setup_structlog`、`LoggingConfig` 数据类、`RotatingFileHandler` 组装
- `pyengine/src/opensquilla/observability/turn_call_log.py` — 结构化 turn 事件日志（`structlog` 绑定字段）
- `pyengine/src/opensquilla/observability/decision_log.py` — 结构化决策事件日志
- `pyengine/src/opensquilla/observability/usage_telemetry.py`、`update_check.py` — 使用 stdlib `logging.getLogger(__name__)`
- `server/app/main.py`、`server/app/relay.py`、`server/app/superbrain/tracing.py`、`server/app/official_mcp/protocol.py` — 使用 stdlib `logging` 作为 FastAPI 服务端的传统日志方式
- `server/app/multitenant/auth.py`、`wechat_pay.py` — 业务错误 `logging.warning` 示例

## 约束与规约（来自代码事实）

1. Rust 的 `Program::init_logging()` 是唯一主动安装 `tracing` global subscriber 的位置；重复调用会检测到全局 subscriber 已存在并静默跳过（source: `core/src/cli/program.rs:init_logging`）。
2. Rust 默认 log level 为 `warn`，仅在通过 `RUST_LOG` 环境变量时才会调整（source: `EnvFilter::try_from_default_env().unwrap_or_else(...)`）。
3. Python 的 log level 来源优先级：`OPENSQUILLA_LOG_LEVEL` 环境变量 > `GatewayConfig.log_level`（source: `_resolve_log_level`）。
4. 文件日志开启受 `config.log_file_enabled` 布尔开关控制，关闭时不追加 `RotatingFileHandler`（source: `boot.py` 中 `if not config.log_file_enabled` 分支）。
5. 结构化日志推荐通过 `structlog.get_logger(__name__).bind(...)` 注入 context 字段（如 session id、task id），由 `merge_contextvars` 自动渲染进最终输出行（source: `structlog.configure(... merge_contextvars ...)`）。
6. `TRACE` 级别映射为 `logging.DEBUG`，因此 `OPENSQUILLA_LOG_LEVEL=trace` 等价于打开 debug 详细输出（source: `_LOG_LEVEL_MAP` 中 `'TRACE': logging.DEBUG`）。
