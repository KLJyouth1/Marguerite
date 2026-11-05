# 四个数据/事件层根因收口（2026-11-02）

> 范围：`core/src/gateway/**` · `core/src/model/**` · `core/src/agent/**`（错误与用量） · `core/src/persistence/**` · `core/src/context/**` · `pyengine/**`（只读核对）。
> 前端 `webui/` **只读**：需要前端配合的部分见 §6「交接项」，本轮没有改任何 webui 文件。
> 未 commit / 未 stash / 未切分支；构建使用独立 `CARGO_TARGET_DIR=E:\mgt-target`；复现使用隔离 `MARGUERITE_CONFIG_DIR`，未触碰 18790 上正在运行的 `marguerite-gui.exe`，未覆盖 `%LOCALAPPDATA%\Marguerite`。

## 0. 结论表

| # | 根因 | 状态 | 关键证据 |
|---|---|---|---|
| 1 | provider 错误被压成 `OTHER`，且 `anyhow!` 格式化截断错误链、上下文全丢 | **已修** | 402 现场前后日志（§1.2）；`http_402_quota_error_carries_context_and_request_id_header` 通过 |
| 2 | 失败轮次点「重试」会落库第二条同样的用户消息（真落库两条，不是渲染两次） | **已修** | 真机 `sessions.db` 两条 `你好`（§2.1）；幂等/重试去重测试通过 |
| 3 | 自动分派选中的专家团队/集群没有接 `ProgressReporter`，前端永远「未挂接」 | **已修** | 自动分派事件序列（§3.3）；`auto_dispatch_expert_team_publishes_orchestration_progress_sequence` 通过 |
| 4 | `system.status` / `models.list` 读启动快照，`config.get` 读 models.json active → 同一模型两个 provider；上下文表只读估算 | **已修** | `config.yaml=dsh` + `models.json=deepseek` 单源回归测试；真机 1.5K 估算 vs 24K 真实用量（§4.1） |

## 1. 根因一：错误分类太粗（`OTHER: The model provider request failed.`）

### 1.1 全链路映射点（provider → 侧车 → Rust 网关 → RPC）

| 层 | 位置 | 此前行为 | 本轮 |
|---|---|---|---|
| provider HTTP 响应 | [`core/src/model/llm.rs`](../../core/src/model/llm.rs) `chat_complete*` / `chat_complete_stream*` | `provider_http_error(status, body)` → `ProviderErrorClass::from_status`：401/403 → `AUTH_FAILED`，429 → `RATE_LIMITED`，5xx → `SERVER`，**其它（含 402/400/404/422）一律 `OTHER`**；不提取 provider 错误码，不带 model/provider/request_id/时间 | `ProviderError::from_http_response`：402 / `insufficient_quota` / 429 → 额度或限流；403/400/422 + policy 码 → `REFUSED_BY_POLICY`；5xx → provider 不可用；并补齐上下文 |
| 错误构造 | [`core/src/model/error_taxonomy.rs`](../../core/src/model/error_taxonomy.rs) | `ProviderError` 只有 `class/message/detail`；稳定码 `AUTH_FAILED/RATE_LIMITED/TIMEOUT/NETWORK/SERVER/OTHER` | 新增 `Quota`（`QUOTA_EXCEEDED`）、`RefusedByPolicy`（`REFUSED_BY_POLICY`）；新增语义类别 `provider_unreachable/timeout/rate_limited_or_quota/auth_invalid/refused_by_policy/unknown`；新增 `http_status/provider_code/request_id/model/provider/occurred_at` |
| 故障转移聚合 | [`core/src/model/router.rs`](../../core/src/model/router.rs) `try_failover_chain` | 全部候选同类失败时只保留 `class`，上下文丢失；混合失败直接退化成裸 `anyhow!` | 保留原始归类对象；同类失败原样带上下文；混合失败按「额度 > 鉴权 > 政策 > 限流 > 5xx > 超时/网络 > 未知」上报最有行动价值的一条，并在 detail 里逐候选附带 `request_id` |
| 编排 lead | [`core/src/agent/runtime.rs`](../../core/src/agent/runtime.rs) `process_input` | `Err(anyhow!("Chat completion failed: {}", e))` —— **格式化字符串截断 anyhow 链**，网关 `code_of` 取不到归类，最终码退化为 `orchestrator`，主文案只剩 `OTHER: ...` | `Err(e.context("Chat completion failed"))` 保链；事件改用 `Envelope::error_structured(code, safe_message, context)` |
| 网关 → 前端 | [`core/src/gateway/chat.rs`](../../core/src/gateway/chat.rs) `chat.send` 后台任务 | `Envelope::error(session, code, message)`，只有 code/message | `Envelope::error_structured`，payload 顶层带 `model/provider/http_status/provider_code/request_id/occurred_at/error_class`；服务端 `tracing::warn!` 用同一 `request_id` |
| 事件传输 | [`core/src/gateway/events.rs`](../../core/src/gateway/events.rs) | `EventType::Error` → `session.event.error` | 不变（订阅端无需改频道名） |
| 前端（只读） | [`webui/src/utils/chat/errors.ts`](../../webui/src/utils/chat/errors.ts) | 只认 `AUTH_FAILED/RATE_LIMITED/NETWORK/SERVER/TIMEOUT/OTHER` | 新码 `QUOTA_EXCEEDED/REFUSED_BY_POLICY` 会走 fallback（后端 `safe_message`），交接项见 §6 |

### 1.2 真实现场复现 + 分类前/后日志对比

复现方式：**错误 `base_url`（断网可达性）** + 本地 mock provider 返回 HTTP 402 `insufficient_quota`，两者都走真实 `LLMClient → ModelRouter → Orchestrator` 链路。

**分类前（HEAD 二进制，`target-a2/debug/marguerite-core.exe`，隔离配置）**

402（mock）：

```text
WARN marguerite_core::model::llm: model provider request failed status=402 class="OTHER" detail={"error": {"code": "insufficient_quota", ...}}
执行失败: Chat completion failed: all failover candidates failed (2/2):
  deepseek-v4-pro: NETWORK: ... | deepseek-v4-flash: OTHER: The model provider request failed. (HTTP 402)
```

死端点（`http://127.0.0.1:1`）：

```text
WARN marguerite_core::model::llm: model provider network failure class="NETWORK" detail=Request failed: error sending request for url (http://127.0.0.1:1/v1/chat/completions)
执行失败: Chat completion failed: NETWORK: Could not reach the model provider (network error or timeout).
```

问题：402 真实原因是 `insufficient_quota`，但 `class=OTHER`、`provider_code` 未提取、没有 model/provider/request_id/发生时间；网关随后也因 `anyhow!` 截链拿不到 `OTHER`，只能回 `orchestrator` + 原始串。

**分类后**（本轮二进制 `E:\mgt-target\debug\marguerite-core.exe`，同一隔离配置、同一 mock）：

402（mock）：

```text
WARN marguerite_core::model::llm: model provider request failed
  status=402 code="QUOTA_EXCEEDED" error_class="rate_limited_or_quota"
  provider_code="insufficient_quota" model=deepseek-v4-pro provider=custom:127.0.0.1:18994
  request_id=req-7fe904c2-303b-4c64-87e2-d894076d6213
  detail={"error": {"code": "insufficient_quota", ...}}
WARN marguerite_core::model::llm: ... model=deepseek-v4-flash request_id=req-aaff629e-61c6-4cee-b88e-a876517d8974 ...
WARN marguerite_core::model::router: all failover candidates failed with the same class
  code="QUOTA_EXCEEDED" error_class="rate_limited_or_quota" request_id="req-7fe904c2-..." candidates=2
  detail=deepseek-v4-pro: QUOTA_EXCEEDED: ... (HTTP 402) [request_id=req-7fe904c2-...] | deepseek-v4-flash: QUOTA_EXCEEDED: ... [request_id=req-aaff629e-...]
执行失败: Chat completion failed: QUOTA_EXCEEDED: The model provider rejected the request because the account quota or balance is exhausted. Check billing or switch models. (HTTP 402)
```

死端点（`http://127.0.0.1:1`）：

```text
WARN marguerite_core::model::llm: model provider network failure
  code="NETWORK" error_class="provider_unreachable" model=deepseek-v4-pro
  provider=custom:127.0.0.1:1 request_id=req-fb6311e6-28a5-4f46-ab76-8f2f908becff
  detail=Request failed: error sending request for url (http://127.0.0.1:1/v1/chat/completions)
WARN marguerite_core::model::router: all failover candidates failed with the same class
  code="NETWORK" error_class="provider_unreachable" candidates=2
  detail=deepseek-v4-pro: NETWORK: ... [request_id=req-fb6311e6-...] | deepseek-v4-flash: NETWORK: ... [request_id=req-3dc95b99-...]
执行失败: Chat completion failed: NETWORK: Could not reach the model provider (network error).
```

对比结论：同一次 402 从 `class=OTHER / 无 provider_code / 无 request_id` 变为 `QUOTA_EXCEEDED / rate_limited_or_quota / insufficient_quota / req-<uuid>`；死端点从「无上下文」变为 `provider_unreachable` + 模型 + 端点 + request_id。重试/故障转移链里两个候选的 `request_id` 都保留在 detail，可按 id 对账。

### 1.3 修法

- `ProviderErrorClass` 增加 `Quota` / `RefusedByPolicy`；`from_response(status, provider_code, body)` 按「错误码优先、状态兜底」归类。
- `provider_code_from_body` 兼容 OpenAI/DeepSeek `error.code|error.type`、Anthropic `error.type`、顶层 `code|type`。
- `ProviderError` 自带六件套上下文；`Display` 仍只输出 `code: safe_message`，原始正文只进 `detail`（仅服务端日志）。
- 每次 HTTP 尝试生成 `req-<uuid>`，随 `x-request-id` / `x-marguerite-request-id` 头发给 provider；错误对象、网关日志、错误帧复用同一个 id。
- `agent::runtime` / 子代理 / 404 回退全部改 `.context()` 保链（禁止 `anyhow!("... {}", e)` 截断 anyhow 链）。

## 2. 根因二：重复「你好」是真落库两条

### 2.1 现场核查（只读真实 `sessions.db`）

真机库 `~/.marguerite/sessions.db`（进程 `marguerite-gui.exe` PID 31280，未改动）：

```text
session agent:main:webchat:eyze303v:
  id 4392978  role=user  content=你好  timestamp=2026-11-02T12:13:18.602+00:00
  id 4392979  role=user  content=你好  timestamp=2026-11-02T12:13:18.602+00:00
```

（实际两条时间戳分别为 12:11:03.530 与 12:13:18.602；该会话 `role='user'` 计数 = 2，无 assistant 行 —— 第一轮失败后前端「重试」又发了一次。）

结论：**不是渲染层重复，是 DB 真有两行**。发送侧此前只按 `clientRequestId` 做幂等；前端「重试」实现（[`ChatView.vue:4785-4791`](../../webui/src/views/ChatView.vue#L4785-L4791)）是把上一条用户文本回填输入框再 `onComposerSend()`，会生成**新的** `clientMessageId` / `clientRequestId`，因此幂等键全部落空。

### 2.2 修法（发送侧，不在渲染层去重）

1. **DB 结构幂等**：`session_messages` 新增 `client_message_id` 列 + partial unique index `(session_id, client_message_id) WHERE client_message_id IS NOT NULL`；追加消息时同键直接跳过（`append_message_with_client_id` 返回 `false`）。
2. **chat.send 双键幂等**：`clientRequestId` 与 `msg:<session>:<clientMessageId>` 任一命中都返回既有 `task_id`（`replayed:true`），不重复执行。
3. **失败轮次重试去重**：新请求若与「末条未被回答的用户消息」内容完全相同，则**不追加**第二条用户行、不重复记模型台账，直接重跑该轮（`last_message_is_unanswered_user`）。已有 assistant/tool 回复后的同文案发送仍按新消息处理。

### 2.3 验收测试

- `persistence::session::append_only_tests::client_message_id_makes_append_idempotent`：同键重放只 1 行；不同键同文案允许 2 行；无键旧调用方行为不变。
- `persistence::session::append_only_tests::unanswered_user_detection_is_last_row_only`：只有末条未回答 user 判重试；已有回复后不吞消息。
- `gateway::chat::tests::test_send_replay_by_client_message_id_does_not_persist_twice`：换 `clientRequestId`、同 `clientMessageId` 重放 → 同一 task、user 行数 = 1。
- `gateway::chat::tests::test_retry_of_failed_turn_does_not_persist_second_user_row`：失败后重试（新 id、同文案）→ user 行数仍 = 1。

## 3. 根因三：底栏「未挂接 · 无可见进度事件」

### 3.1 订阅端（前端，只读）

[`webui/src/composables/chat/useOrchestrationRuns.ts`](../../webui/src/composables/chat/useOrchestrationRuns.ts)：

- 频道：`session.event.progress`
- 过滤：`payload.kind === "orchestration"`，且 `payload.engine !== "line"`（产线独立面板）
- 字段：`phase`（`run_started/member_started/member_thinking/tool_call/tool_result/member_completed/lead_synthesizing/run_completed/run_failed`）、`runId`、`memberId`、`role`、`roleLabel`、`task`、`thinking`、`round`、`tool`、`argsPreview`、`ok`、`elapsedMs`、`outputPreview`、`summary`、`reply`、`summaries`、`form`、`goal`、`memberEstimate`

### 3.2 生产端逐一对账

| 发布点 | 调用栈 | 此前是否发帧 |
|---|---|---|
| `ProgressReporter::emit` | `agent/subagent.rs:170-193` → `EventBus::publish(EventType::Progress)` → `gateway/events.rs` `session.event.progress` | 基础设施本身正确 |
| `dispatch_team`（手动团队） | `orchestration/mod.rs:2873 begin_orchestration` + `2875 set_progress` | ✅ 发 |
| `spawn_subagents_parallel`（orchestrate.run 子智能体） | `orchestration/mod.rs:2993 begin_orchestration` + `2995 set_progress` | ✅ 发 |
| **自动分派 `dispatch_core` → ExpertTeam / Cluster** | `orchestration/mod.rs:1478` 直接 `team.run_p2p` | ❌ **不发**（`begin_orchestration` / `set_progress` 都没有） |
| `gateway/chat.rs` 私总线桥 | `run_turn_inner` 订阅 `{session}.*` → 转发到网关总线 | ✅ 有 `Progress` 就转发 |

**根因**：同一件事有两套实现 —— 手动 `dispatch_team` 接了进度，自动分派的 `dispatch_core` 分支是复制出来的另一条执行链，漏掉了 `begin_orchestration` 与 `set_progress`。所以自动选中的专家团队/集群在后台真实 spawn 了成员，但前端一个 `kind:"orchestration"` 帧都收不到 → 底栏「未挂接 · 无可见进度事件」。

**为什么不早发**：不是事件总线或频道名的问题，是**发布点缺失**。`ProgressReporter` 只挂在 `SubAgentManager` 的 `progress` 槽上；`set_progress` 没人调用时，子代理的 `member_started/member_completed` 全都 `if let Some(p)` 跳过。

### 3.3 修法与真实事件序列

`dispatch_core` 的 `ExpertTeam | Cluster` 分支现在与 `dispatch_team` 同源：

1. `begin_orchestration(form, text, member_estimate)` → `run_started`（`form=expert|swarm`）；
2. `self.subagents.set_progress(reporter.clone())` → 每个子体 `member_started` / `member_thinking` / `tool_call` / `tool_result` / `member_completed`；
3. `lead_synthesizing`；
4. 成功 `run_completed`（带 `reply` + `summaries`）、取消/综合失败/完成门禁失败 `run_failed`。

真实多子体事件序列（`auto_dispatch_expert_team_publishes_orchestration_progress_sequence`，走真实 `dispatch` 入口 + 本地 mock provider，仅 HTTP 端点被替身）：

```text
ORCHESTRATION_EVENT_SEQUENCE=["run_started", "member_started", "member_completed",
  "member_started", "member_completed", "lead_synthesizing", "run_completed"]
test result: ok. 1 passed; 0 failed; 0 ignored
```

该序列逐帧满足前端契约：`runId` 全帧一致（`orch-<ms>-<uuid8>`）、`memberId/role/task` 非空、`member_completed` 带 `elapsedMs/summary`、末帧 `run_completed`。撤销修复后首帧就不是 `run_started`（该用例会红）。

## 4. 根因四：provider 命名双源 + token 计数只读估算

### 4.1 双源定位

| 数据源 | 位置 | 读什么 | 问题 |
|---|---|---|---|
| `config.get.llm` | [`core/src/gateway/config.rs:41-120`](../../core/src/gateway/config.rs#L41-L120) | `models.json` active 档案（`effective_model_fields`） | 正确源 |
| `system.status` / `status` | [`core/src/gateway/system.rs:40-49`](../../core/src/gateway/system.rs#L40-L49) | **`ctx.config`（网关启动时的 config.yaml 快照）** | 陈旧第二源；`config.yaml` 残留 `provider=dsh` 时顶栏出现 `dsh` |
| `models.list.current` | [`core/src/gateway/models.rs:15-32`](../../core/src/gateway/models.rs#L15-L32) | **`Config::load()` 的 `config.model`** | 同上 |
| 侧车自述 | `pyengine-home/default/config.toml`（`llm.provider = "deepseek"`） | 侧车自己的配置 | 与 Rust 网关无关；不是 `dsh` 的来源 |

**`dsh` 是什么**：不是 provider，也不是侧车/渠道/别名。它是 **DeepSeek Harness**（本仓 `dsh.*` 能力族与 `plugins/manifests/dsh-*.plugin.json` 的命名空间，见 [`core/src/domain/capabilities.rs`](../../core/src/domain/capabilities.rs)）。它出现在 provider 位只可能是配置里残留的陈旧值；本轮把三个 RPC 统一到 `models.json` active 档案后，`provider` 只可能来自真实档案声明。

复现（回归测试 `gateway::system::tests::status_and_config_get_share_one_provider_source`）：

- 隔离目录写入 `config.yaml: provider=dsh, model=deepseek-v4-flash`
- 写入 `models.json: active=deepseek-primary, provider=deepseek`
- 断言 `system.status.provider`、`config.get.llm.provider`、`models.list.current.provider` 三者都是 `deepseek`

### 4.2 token 计数核对（真机数据）

前端脚注 [`ChatContextMeter.vue`](../../webui/src/components/chat/ChatContextMeter.vue) 读 `usage.status → sessions[].contextStatus.contextTokens`，而 `contextTokens` 来自上下文台账的**启发式估算**（`estimate_tokens`：CJK 1.6 token/字），**不含**系统提示、工具 schema、记忆召回、消息框架。

真机同库对照（只读 `sessions.db` / `usage.db` / `context/*.json`）：

| 会话 | 台账估算 `used_tokens` | provider 真实 `prompt_tokens`（usage_events） | 偏差 |
|---|---|---|---|
| `agent:main:webchat:2h1rpen0` | 74 + 927 + 545 = **1,546** | 23,059 / 23,604 / 24,721 / 25,576 | **约 15–16 倍低估** |
| `agent:main:webchat:eyze303v`（截图会话） | 4 + 4 = **8**（另可能有瞬时 overhead；无 usage 行） | **无**（provider 调用全失败，未返回 usage） | 截图的 `65` 不可能是真实 provider 用量；它是台账估算 |

**修法**：`usage::record_attributed` 在 provider 返回 usage 时把 `total_tokens` 写入上下文台账的新字段 `provider_tokens`（只接受更大值；压缩后归零）。`context::pressure` 产出 `contextStatus` 时 `contextTokens = max(估算, provider_tokens)`，并用 `tokenSource = "provider_usage"` 如实标注来源；新增 `providerTokens` 字段供前端展示「真实/估算」。这样前端无需改代码就能读到真实用量；`chatTokens/toolTokens` 仍来自台账分项。

## 5. 验证与复现命令

### 5.1 编译与测试

```powershell
$env:CARGO_TARGET_DIR="E:\mgt-target"
cargo check -p marguerite-core --lib --tests
cargo test -p marguerite-core --lib model::error_taxonomy
cargo test -p marguerite-core --lib context::pressure::tests::provider_usage_raises_the_reading_and_names_its_source
cargo test -p marguerite-core --lib model::llm::tests::http_402_quota_error_carries_context_and_request_id_header
cargo test -p marguerite-core --lib persistence::session::append_only_tests
cargo test -p marguerite-core --lib gateway::chat::tests::test_send_replay_by_client_message_id_does_not_persist_twice
cargo test -p marguerite-core --lib gateway::chat::tests::test_retry_of_failed_turn_does_not_persist_second_user_row
cargo test -p marguerite-core --lib gateway::system::tests::status_and_config_get_share_one_provider_source
cargo test -p marguerite-core --lib orchestration::tests::auto_dispatch_expert_team_publishes_orchestration_progress_sequence -- --nocapture
```

全量门禁：

```powershell
$env:CARGO_TARGET_DIR="E:\mgt-target"
cargo test -p marguerite-core --lib
cargo clippy -p marguerite-core --all-targets -- -D warnings
```

### 5.2 错误分类前后对比复现

```powershell
# 隔离配置（不碰 ~/.marguerite）
$dir = Join-Path $env:TEMP "mgt-err-after"; New-Item -ItemType Directory -Force $dir | Out-Null
@"
model:
  provider: custom
  model_name: deepseek-v4-flash
  base_url: http://127.0.0.1:18991
  timeout_secs: 5
  wire_api: chat
"@ | Set-Content (Join-Path $dir "config.yaml") -Encoding utf8
$env:MARGUERITE_CONFIG_DIR=$dir; $env:MARGUERITE_DATA_DIR=$dir; $env:RUST_LOG="warn"
E:\mgt-target\debug\marguerite-core.exe -p "你好"
```

（402 mock 见 §5.3；死端点把 `base_url` 换成 `http://127.0.0.1:1` 即可。）

### 5.3 402 mock（一次性 Python，仅本机回环）

```python
import http.server, socketserver, json
class H(http.server.BaseHTTPRequestHandler):
    def do_POST(self):
        body = json.dumps({"error": {"code": "insufficient_quota", "type": "insufficient_quota", "message": "quota exhausted"}}).encode()
        self.send_response(402); self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body))); self.end_headers()
        self.wfile.write(body)
    def log_message(self, *a): pass
socketserver.TCPServer(("127.0.0.1", 18991), H).serve_forever()
```

## 6. 前端交接项（不改 webui，交给前端会话）

1. **错误本地化**：`webui/src/utils/chat/errors.ts` 增加
   - `QUOTA_EXCEEDED` → 「账户额度/余额不足，请充值或切换模型」
   - `REFUSED_BY_POLICY` → 「请求被模型服务的内容/使用政策拒绝」
   - 可选：用 `payload.error_class`（`provider_unreachable/timeout/rate_limited_or_quota/auth_invalid/refused_by_policy/unknown`）选图标/引导，避免再解析文案。
2. **错误详情**：后端错误帧现在带 `model/provider/http_status/provider_code/request_id/occurred_at`；失败卡片可展示 `request_id`（便于对日志），但**不要**展示 `detail`（后端本就不下发）。
3. **模型胶囊单一源**：顶栏与输入框都只读 `config.get.llm`（provider/model/base_url），不要读 `system.status` / `models.list.current` 作为第二来源；如需展示来源，用新增的 `model_source: "models.json:active"`。
4. **上下文表**：`contextStatus` 新增 `providerTokens` 与 `tokenSource`（`provider_usage` / `session_context_tokens`）。建议在工具提示里标注「真实用量 / 估算」，并优先展示 `contextTokens`（后端已取真实值）。
5. **编排状态条**：订阅端已正确（`session.event.progress` + `kind:"orchestration"`）；后端已补齐自动分派发布点。若底栏仍写「未挂接」，请检查它是否只统计了 `agent.started/stopped` 而没统计 `session.event.progress`。

## 7. 未完成 / blocked

- **前端重试按钮**：`ChatView.retryAuthFailure` 仍是「回填输入框再发送」（新 `clientMessageId`）。后端已用「末条未回答用户消息」兜住，不再产生第二条；但若前端愿意保留原 `clientMessageId` 重放，可少一次重跑判定（交接项，不阻塞）。
- **Python 侧车 `usage.status`**：其 `_context_status` 仍只读台账估算；它没有「最近一次 provider 调用用量」字段，直接拿累计 input 当上下文会过报。若部署走 Python 版 `usage.status`，需要侧车补 last-call usage 后再对齐；Rust 网关路径已修。
- **自动分派 DualLeader / Pipeline**：本轮补齐的是 ExpertTeam/Cluster（真机黑盒的主路径）。DualLeader/Pipeline 仍靠 `step_*` / thinking 事件，不发 `kind:"orchestration"` 泳道帧；若底栏要求所有形态都有泳道，下一步按同一模式补这两个分支。
