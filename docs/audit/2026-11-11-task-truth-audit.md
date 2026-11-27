# 真实任务成败账（2026-11-11）

只读取证。数据源：`C:\Users\Administrator\.marguerite\{sessions,long_running,usage,turn-checkpoints}.db`、
`C:\Users\Administrator\AppData\Local\Marguerite\{audit,harness,session-projections}.db`、
`pyengine-home\default\logs\debug.log`、诊断包 `Marguerite-diagnostics-1794404366765.tar`（91 组 sidecar 日志）、
真实网关进程 HTTP/WS 实测。

---

## 一、结论先行

1. **模型调用不通，根因已证实：DeepSeek 账号余额为 0，`/chat/completions` 返回 HTTP 402 Insufficient Balance。**
   两个 Key（`.env` 的 `sk-867f…`、pyengine `config.toml` 的 `sk-bfd5…`）全部 402；`/models` 200（免费接口），
   真发对话就 402。`deepseek-flash` / `deepseek-v4-pro` / `deepseek-v4.1-flash` 三个模型名都试过，一致 402。
2. **就算充值也跑不成**：工程配置的模型 id `deepseek-v4-flash`、`deepseek-v4.1-flash` 在上游**不存在**，
   上游只有 `deepseek-flash`、`deepseek-v4-pro`。
3. **不是没模型可用**：本机 `127.0.0.1:8092`（Trae 代理）用 `.env` 里的 `sk-trae-…` 实测 200 正常出字
   （`glm-5.3-flash` → `pong`），它提供 29 个模型（含 `deepseek-v4.1-flash`、`kimi-k3.1-pro`）。
   默认线路指向一个没钱账号，是本项目最大的单点。
4. **在模型下面还有 3 个独立缺陷，都会让任务「静默死掉」且界面无任何反馈**（见第四节）。

---

## 二、真实任务账

| 指标 | 数值 | 说明 |
|---|---|---|
| 会话总数 | 378 | 全部 `state=idle` |
| 用户消息 | 4,949 | |
| 助手消息 | 3,616 | 其中 **2,953 条（81.7%）长度 ≤20 字符**，29 条完全空 |
| 工具调用消息 | 257 | 216 成功 / **40 失败** / 1 未知 |
| 完全没有助手回复的会话 | 93 | 只存了用户那一句 |
| 助手消息 >10 条的会话 | 7 | |
| `turn_attempts` 记录 | **7 条** | 4 succeeded / 3 partial，错误码全为空 |
| `harness_runs` | 1 条 | `status=failed`，`error_code=HARNESS_RUN_FAILED` |
| `long_running_tasks` | 13,359 条 | completed 587 / failed 1,331 / interrupted 4,727 / paused 5,456 / resumed 1,258 |
| 其中非占位目标（goal≠'x'） | 2,061 条 | interrupted 1,287 / completed 587 / paused 113 / failed 74 |
| `audit_log` | 422,828 条 | **422,439 条（99.9%）是 `ws.connect → unauthorized`**；`event.tool.call` 仅 1 条 |
| `usage_events` | 12,955 条 | 最后一次真实调用 2026-11-11，模型 `glm-5.3-flash` |

**「跑成过几个」的诚实回答：0 个可交付成果。**

- 587 条 `completed` 的 long-running 任务，checkpoint 里只有 `step-1/2/3`，相邻时间差 200–300 ms，
  是压测/冒烟脚本，不是用户任务。对应的 FPS 游戏任务在 `D:\Downloads` 全盘搜索**没有任何 `fps-game.html`**。
- 有产物的场合（`deliverables/`、`artifacts/ppt-quality-*`）时间在 10-27 至 11-07，是 bench / 人工脚本产物，
  与真实会话无关。
- 最近一次真实用户任务 `agent:main:webchat:xfskla0j`（2026-11-11 13:22 UTC「帮我优化这个PPT」）：
  用户 1 条 → 助手 1 条（454 字，内容是「没有完成 + 请你补充信息」）→ 再无产出。

典型实例（会话 ID 可直接复查）：

| 会话 | 用户请求 | 终态 |
|---|---|---|
| `agent:main:webchat:xfskla0j` | 帮我优化这个PPT | 回复"后台分析子任务全部因模型服务超时失败"，无产物 |
| `agent:main:webchat:attach-evidence-1794362301695` | 读附件并原样复述字符串 | `计划执行结束：计划执行失败：没有可交付的完成步骤。`（3 个 step 全 `STEP_FAILED`，各耗 12–14 s） |
| `agent:main:webchat:nl-six` | 打开工具页并用 browser 操作 | 同上 25 字失败收尾，6 次 browser 调用全部 `ok=0` |
| `agent:main:webchat:nl-six-lite` | 同上 | 同上 |
| `a5ief6rg` | 多路并行子任务 | 4 路子任务全部耗尽 48 轮工具预算中断，2 路完全无正文 |
| `agent:main:webchat:827k3wbd` | 操控电脑开 WPS 做 PPT | 只有用户 1 条消息，无任何回复 |

---

## 三、死亡点分布（按原因归类）

| # | 死亡点 | 数量级 | 证据 |
|---|---|---|---|
| 1 | **上游 402 无余额** | 所有走 deepseek 直连的调用 | `provider.chat_http_error status_code=402 Insufficient Balance`；`turn_outcome.reason='402'` |
| 2 | **模型 id 不存在** | 所有走默认配置的调用 | `model_resolved='deepseek-v4-flash'`，上游 `/models` 只有 `deepseek-flash`/`deepseek-v4-pro` |
| 3 | **计划执行零可交付步骤** | 3 次明确 `failed`，另有 212 次「计划已停止」、171 次「complete」空收尾、39 次 `not_armed` | `core/src/plan/runner.rs:335`；`assistant` 文本 |
| 4 | **审批超时 fail-closed** | 8 次 `shell_exec` 返回 `APPROVAL_TIMEOUT`（全部 `rm -rf` 探针） | 会话 `a3-r3-live-*` 连续 8 条 |
| 5 | **browser 工具失败** | 6 次 `ok=0` | 会话 `nl-six` / `nl-six-lite` |
| 6 | **子任务轮次预算耗尽** | 4 路并行全部 48 轮中断 | `a5ief6rg` 助手自述 |
| 7 | **WebSocket 未授权洪泛** | 422,439 次；11-02 单日 239,564 次，11-21 单日 82,004 次，11-07 15,921 次，11-11 仍 336 次 | `audit_log` + `debug.log: client_ws_keepalive_timeout` |
| 8 | **端到端卡死无终态** | 实测 3/3 次 | `chat.send` 返回 `queued` 后 120 s 只见 `tick`，随后 WS 1011 |
| 9 | **provider 名不认识导致挂死** | 配置 `provider="trae"` 时 100% | `ProviderBuildError: Unknown provider 'trae'`，无错误事件、无终态 | <!-- WALL-CLAIM-OK: 100% 是该故障的复现率，不是覆盖率结论 -->
| 10 | **custom provider 默认 8k 上下文 → 本地拒发并回滚用户消息** | 配置 `provider="custom"` 时 100% | `context_window_tokens=8192` → `provider_request_too_large` → `user_message_rolled_back` | <!-- WALL-CLAIM-OK: 100% 是该故障的复现率，不是覆盖率结论 -->
| 11 | **配置 BOM 导致网关拒绝启动** | 1 处 | `C:\Users\Administrator\.opensquilla\config.toml` 首字节 `EF BB BF`，`Invalid statement (at line 1, column 1)` |
| 12 | **路由器依赖缺失** | 每次启动 | `No module named 'joblib'` → `squilla_router.strategy_unavailable` |
| 13 | **记忆库只读降级** | 每次启动 | `MEMORY_READ_ONLY: provider 或分块元数据已变化` |

---

## 四、端到端复现（逐步实录）

环境：仓库 `pyengine` venv 启动真实网关 `gateway.exe run --port 4781x`，`LOCALAPPDATA` 指向
`D:\e2e-run`，`--config` 指向真实配置副本（deepseek / `deepseek-v4.1-flash` / `sk-bfd5…`）。
探针文件 `D:\e2e-run\probe.txt` 内容 `MARGUERITE-E2E-PROBE-7F3A9`。

**A. 最小任务「只回复两个字：pong」**

| 时刻 | 请求/响应/状态 |
|---|---|
| +0.03 s | WS `/ws` → `event: connect.challenge`（nonce） |
| +0.05 s | 发 `req connect {role:operator, scopes:["*"]}` → `hello-ok protocol 3` |
| +0.05 s | 发 `req chat.send {sessionKey:"e2e-probe-ping2", message:"只回复两个字：pong…"}` |
| +0.20 s | `res ok:true status:accepted task_status:queued task_id:83db1007…` |
| 服务端 +1.4 s | `turn_runner.model_resolved model='deepseek-v4-flash'` |
| 服务端 +1.5 s | `provider.request_proof estimated_tokens=9629`（21 字消息，含系统提示+工具面共 30,867 字符） |
| 服务端 +2.0 s | `provider.chat_http_error status_code=402 Insufficient Balance` |
| 服务端 +2.2 s | 回退 `deepseek-v4-pro` → 同样 402；再试 `deepseek-v4-flash` → 402 |
| 服务端 +2.4 s | `provider_failure.unclassified provider='ensemble' failure_family='' status_code=402` |
| 服务端 +2.4 s | `turn_runner.error_persisted code='402' turn_outcome={'kind':'failed','reason':'402','retryable':false}` |
| 客户端 0–120 s | **只收到 `tick` 心跳，没有任何 `error`/`done` 事件** |
| 客户端 +120 s | 连接被 `1011 internal error` 关闭 |

`chat.history` 里的落库结果（原样）：

```
user   : "[2026-11-11T22:01+08:00] 只回复两个字：pong。不要调用任何工具。"
system : "Error: DeepSeek chat request failed (HTTP 402): Insufficient Balance (request_id: ***) (ref: d5f93171)"
turn_outcomes: [{status:"failed", outcome:{kind:"failed", reason:"402", error_class:"402", retryable:false}}]
```

→ **没有任何 assistant 消息**。这一条就是「任务跑不成」的最小完整证据链：
请求发得出去、token 算得出来、上游 402、终态记为 failed、但前端什么都没收到。

**B. 最小任务「读取 D:\e2e-run\probe.txt 并用一句回答」**

结果与 A 相同：`accepted → queued → 120 s 只有 tick → 1011`。区别只是失败点更早（同一 402）。

**C. 对照实验（换活线路）**

| 配置 | 结果 |
|---|---|
| `provider="custom"` + 代理 `127.0.0.1:8092` + `glm-5.3-flash` | `preflight_compaction.skipped reason='non_history_envelope_exhausts_budget' context_window_tokens=8192` → `provider.request_budget_exhausted estimated_tokens=14779` → `error_persisted code='provider_request_too_large'` → `user_message_rolled_back`。**一次 HTTP 都没发出**，用户消息被回滚删除 |
| `provider="trae"` | `ProviderBuildError: Unknown provider 'trae'`（可选值里没有 trae）→ 无事件、无终态、挂死 |
| `provider="deepseek"` + 代理 `base_url` + `glm-5.3-flash` | 路由器把模型改成 `deepseek-v4-flash`（代理没有这个 id）→ 连发 2 次请求后静默停在 in-flight，无终态 |

结论：**换活线路也跑不成**，因为下游还有「上下文窗口默认 8192」「provider 白名单」「路由器强制改模型」
三处硬伤。这不是单一 bug，是链路上多段同时断。

---

## 五、那条余额问题的结论

- **已证实**，不是推测：`HTTP 402 {"error":{"message":"Insufficient Balance","type":"insufficient_balance_error"}}`，
  两个 Key 都复现，`request_id` 分别为 `a9552044-…`、`effcdffe-…`。
- **它是第一名，但不是唯一一名**。就算立刻充值，`deepseek-v4-flash` / `deepseek-v4.1-flash` 仍然 400 Model Not Exist。
- **可立即验证的替代路径**：`http://127.0.0.1:8092/v1` + `sk-trae-…` + `glm-5.3-flash` 已实测 200。
  但要真跑成任务，必须同时给 custom provider 正确的上下文窗口（≥ 32k，实测系统提示+工具面已 14.8k tokens），
  并把 `provider="trae"` 这类不在白名单里的名字改成受支持的名字或注册进 provider 注册表。

---

## 六、界面侧（与任务失败同源，不作为本次主线）

- `audit_log` 里 99.9% 是 `ws.connect → unauthorized`，说明前端反复握手失败重连（11-02 单日 23.9 万次）。
  这解释了「页面卡、控件重叠、状态不同步」的一部分——前端一直在重连，投影状态反复重置。
- 助手消息 81.7% ≤20 字符，且出现 `889 × "子步骤完成：已交付有依据的结论。"`、`778 × "你好，Marguerite！"`、
  `764 × "好的"`、`212 × "计划执行结束：计划已停止。"` 这类固定串。这些不是模型回答，是系统占位符落库，
  直接导致「聊天气泡里没有真内容」。

---

## 七、建议的修复顺序（按阻塞强度）

1. 换掉默认 LLM 线路：指向 `127.0.0.1:8092/v1` 或给 DeepSeek 充值，并把模型名改成上游存在的 id。
2. 让失败可见：`provider.chat_http_error` 必须转成前端可见的 `error` 事件 + 终态帧（现在只有 tick）。
3. 给 custom provider 正确的 context window（默认 8192 会把每一次请求在本地掐死并回滚用户消息）。
4. `provider` 未知时立刻报错收尾，不要挂死。
5. 前端 WS 授权：定位 `ws.connect unauthorized` 的握手来源（token/scope），止住重连洪泛。
6. 清掉落库的占位串（`子步骤完成：已交付有依据的结论。` 等），它们让「失败」伪装成「完成」。
