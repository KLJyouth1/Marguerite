## 1. 总体方案

仓库采用「**按语言划界 + 语义分类稳定码**」的分层错误模型：

- Rust 核心 (`core`) 用 `anyhow::Error` 做传播链，配合领域内聚的自定义错误类型与「分类器函数」把任意 `anyhow` 链判定为稳定的 `StepErrorKind` / `ProviderErrorClass`。
- Python 服务端 (`server/app`) 统一使用 `ApiError(Exception)`，并由 FastAPI 全局 `exception_handler` 渲染为 `{ok: false, code, error}` 形式；请求体验证通过 `RequestValidationError` handler 转换。
- WebUI/Tauri/TSDK 客户端以 `RpcClientError` 等子类识别错误并区分「可重连 / 停止重连」行为。
- 上游 provider 响应一律先经 `ProviderError::from_http_response` 归类，**用户可见文案只取安全描述 `safe_message`，原始正文仅入 `detail`（日志）**。

该体系由多处源码注释显式陈述了设计意图（见下引源），属于已确立的系统性约定而非临时风格。

## 2. 关键文件

| 层级 | 文件 | 作用 |
|---|---|---|
| Rust 核心 | `core/src/errors.rs` | `StepError` / `StepErrorKind` / `classify_step_error` / `is_retryable_step_error` —— 步骤重试裁决 |
| Rust 核心 | `core/src/model/error_taxonomy.rs` | `ProviderErrorClass`、`ProviderError`、`safe_message`、`provider_code_from_body`、`code_of` / `semantic_class_of` / `context_of` |
| Rust 工具层 | `core/src/tools/error_codes.rs` | 工具注册表层的错误码常量表（`INVALID_PARAMS` 等） |
| Python 服务端入口 | `server/app/main.py` | FastAPI 初始化 + `@app.exception_handler(ApiError)` / `RequestValidationError` / `HTTPException` |
| Python 服务端异常基类 | `server/app/errors.py` | `ApiError(status_code, code, message, extra)` |
| WebUI RPC | `webui/src/lib/rpc.ts` | `RpcErrorDetail`、`RpcClientError`、`RpcTimeoutError`、`RpcAbortError`、断线重连策略 |
| WebUI Office 包 | `webui/src/capabilities/packs/office.ts` | `OfficeApiError` 及 `OfficeErrorBody` |
| WebUI 本地化 | `webui/src/locales/*` | `errorCodeSuffix`、`errorCode` 国际化键，用于拼接 `{code}` |

## 3. 架构与约定

### 3.1 Rust 层：`anyhow` 传播链 + 确定性类型 downcast

- **`StepError`** (`core/src/errors.rs`)：承载 `StepErrorKind { GovernanceGate, Constitution, ReflectGate, Provider(...), Unknown }`，构造器如 `governance_gate()` / `reflect_gate()` / `constitution()`。其 `Display` 输出纯文本消息，保证下游中文子串嗅探仍可用。
- **`classify_step_error(err)`**：优先级为 `(1) StepError downcast → (2) ProviderErrorClass via provider_error_of → (3) 子串兜底 → Unknown`。兜底分支会 `tracing::warn!(...)` 提示待迁移点，形成“带告警的渐进迁移”路径。
- **`is_retryable_step_error`**：治理门 / 宪法 / 反思门禁 = `false`；`RateLimited / Server / Network / Timeout` = `true`；`Unknown` = `true`。同文件还给出无 `anyhow` 链的文本版 `is_retryable_step_error_message`，供 `cache::selfcheck` 等调用方直接使用。
- 测试用例直接以 `transient_error_mentioning_governance_gate_is_retryable` 固化原缺陷修复：**含“治理门”字样的瞬时网络错误必须可重试**。

- **`ProviderError`** (`core/src/model/error_taxonomy.rs`)：字段含 `class`, `message`, `detail`, `http_status`, `provider_code`, `request_id`, `model`, `provider`, `occurred_at`。`safe_message` 是安全文案；`Display` 仅输出 `{code}: {message}`，**绝不包含 `detail`**。
- 归类入口 `from_response(status, provider_code, body)` 根据状态码 + provider 错误码前缀（`policy`/`content_filter`/`moderation`/`safety` / `quota`/`billing`/`insufficient_balance`/`insufficient balance`）决定 `AuthFailed / Quota / RefusedByPolicy / RateLimited / Server / Other`。`from_status` 把 402 归 `Quota`（此前落入 `Other`，正是“真实原因被吞掉只回 OTHER”的主因）。
- `context_json()` 产出 `session.event.error` payload，**不含 `detail`**，但含 `model/provider/http_status/provider_code/request_id/occurred_at/error_class`；`request_id` 格式 `req-<uuid>` 随请求头发往 provider 以做对账。
- `provider_error_of` / `code_of` / `semantic_class_of` / `context_of` 四个辅助函数从任意 `anyhow` 链中提取结构化信息，`reconstruct` 时被层层 context 包裹也可穿透。

- **`error_codes.rs`** 集中声明 5 个 wire 错误码常量，`#[test] wire_values_are_stable_and_unique` 强制全大写、非空、互不重复，且测试文档说明“新增错误码必须先在这里登记”。工具层约定明确区分 `INVALID_PARAMS`（未进入工具主体）、`TOOL_ARGUMENTS_INVALID`（解析层拒绝）、`TOOL_NOT_FOUND`（注册表缺失）、`TOOL_SCHEMA_NOT_LOADED`（schema 未披露）、`INTERNAL`（主体未分类失败）。

### 3.2 Python 层：`ApiError` + FastAPI 全局处理器

- `server/app/errors.py` 定义 `ApiError(status_code, code, message, extra=None)`，其中 `extra` 携带结构化附加字段（如 429 的 `mode` / `last_delivery_result` / `retry_after_seconds`），供路由自行拼响应。
- `server/app/main.py` 在 FastAPI 应用上注册三个 handler：
  - `@app.exception_handler(ApiError)` — 渲染通用 JSON（`ok/code/error`）；
  - `@app.exception_handler(RequestValidationError)` — 把 Pydantic 校验错转为 API 错误；
  - `@app.exception_handler(HTTPException)` — 兜住第三方库抛出的 `HTTPException`。
- 整个代码库约 1794 处 `raise ApiError` / `ApiError(...)` 用法（`scripts/check-wiring-claims.py` 等脚本持续巡检一致性）。

### 3.3 WebUI 层：`RpcClientError` 族与重试决策

- `webui/src/lib/rpc.ts` 中 `RpcErrorDetail { code?, message?, details?, retryable?, retry_after_ms?, accepted? }` 与 `RpcClientError extends Error` 作为协议契约。`RpcTimeoutError`（`RPC_TIMEOUT`）与 `RpcAbortError`（`RPC_ABORTED`）是标准错误码。
- 断线重连受双重规则约束：握手返回 `UNAUTHORIZED`，或错误显式声明 `retryable=false` 时**主动停止无限重连**，避免界面停在“正在连接”而网关被刷满无效握手。
- 各能力包按域扩展 `ApiError` 子类（如 `webui/src/capabilities/packs/office.ts` 的 `OfficeApiError`），上层 store 用 `instanceof` 做分支判断（如 `store.ts` 对 `StudioApiError && error.status === 409` 的特殊处理）。
- 本地化通过 `errorCodeSuffix` / `errorCode` 键按语言插入 `{code}` 后缀（见 `webui/src/locales/*.json`），前端以“稳定错误码本地化”为主文案，与 Rust 侧 `safe_message` 原则对齐。

### 3.4 跨层数据流

Rust 侧 `ProviderError.class.code()` → `ProviderErrorClass.semantic_class()` → `ProviderError.context_json().error_class` 一路透传到 Python gateway → `pyengine` → session event error payload → 前端按 `errorCode` 本地化展示，形成端到端的“稳定错误码 + 安全文案”通道。

## 4. 观察到的规范与约束

- **来源文本原文约定（Rust `core/src/errors.rs`）**：分类优先级必须按“类型优先于子串”，且“只有都无法判定时才回退旧的子串嗅探（过渡期兜底 + warn）”，待所有确定性错误产生点迁移到 `StepError` 后移除子串版本。（实现位置见 `deterministic_kind_from_message` 中的 `tracing::warn!` 行。）
- **来源文本原文约定（`core/src/model/error_taxonomy.rs`）**：`ProviderError` 的 `Display` “绝不含 `detail`（防上游正文回显）”，`detail` “仅供服务端日志诊断；前端不展示原始正文，只保留稳定错误码”，“用户可见文案用中性、可本地化的安全描述”。同时要求“稳定错误码（大写蛇形；前端按此后缀做本地化，不解析文案）”。
- **来源文本原文约定（`core/src/tools/error_codes.rs`）**：“新增错误码必须先在这里登记，再在实现里引用；禁止在注册表/工具循环里写裸字符串。”其 `wire_values_are_stable_and_unique` 测试断言每个码都是全大写、非空、且不存在重复项——这是通过 CI 检验的可执行约束。
- **来源文本原文约定（`core/src/errors.rs` 测试注释）**：“外层 context 含『治理门』字样的瞬时网络错误必须可重试（旧实现只 sniff e.to_string()＝最外层 context，会误判为不可重试）”，该用例以断言形式固化了边界行为。
- **来源文本原文约定（`server/app/errors.py`）**：`extra` 字段被设计为“结构化附加字段（如 429 的 mode/last_delivery_result/retry_after_seconds）”，且“main.py 的通用处理器目前只渲染 ok/code/error，需要的路由自行取 extra 拼响应”。
- **来源文本原文约定（`webui/src/lib/rpc.ts`）**：自动重连“被主动停止的原因……触发条件只有两类：握手返回 `UNAUTHORIZED`，或错误显式声明 `retryable=false`”，这类失败重试多少次都无效果，必须 0ms 无限重连也不会刷新无效握手。