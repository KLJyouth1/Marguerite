# Rust 网络禁用第一期：停止条件与接线影响面

## 结论

**停止条件已触发，本轮不修改 `core/src`，不声称完成接线。** 指定的 Rust 出口没有公共 `reqwest` 拦截器；要覆盖模型共享客户端、provider 校验、Web 搜索抓取、媒体生成/轮询、自定义 provider 和网络恢复 HEAD 探测，至少涉及 **5 个 Rust 顶层模块、12 个生产文件**，超过“最多 3 个模块”的硬边界。

不需要改表结构；停止原因是模块影响面，不是数据库/schema。

本轮只读取了并发文件 `agent/stream_loop.rs`、`agent/runtime.rs` 与 `agent/network_recovery.rs`，没有覆盖或重写它们；未运行修前/修后测试，因此没有可声称的真实 418 请求日志、应用错误或零请求证据。

## 为什么不能只改共享 client

`core/src/model/llm.rs:638-712` 的共享 client 只覆盖 LLMClient 池，而且：

- 缓存键只有 `base_url|timeout_secs`（`:671`），策略开启前已缓存的 client 仍会继续存在；仅在 `build_shared_client` 返回前判断无法可靠覆盖运行中开关变化。
- LLM 真实发送分散在 `:1506-1511`、`:1884-1889`、`:2099-2104`、`:2226-2231`，需要在每次 `.send()` 前检查，而不是只拦建 client。
- `agent/network_recovery.rs:124-137` 另有独立 HEAD client，绕过 LLMClient 池。
- 自定义 provider 校验在 `gateway/custom_providers.rs:1398-1406` 和 `:1537-1549` 各发一次真实请求，不能靠 LLMClient 闸门覆盖。

## 最小完整影响面

| 顶层模块 | 文件与真实请求位置 | 必须做的改动 |
|---|---|---|
| `sandbox`（1） | `core/src/sandbox/policy_store.rs:254-344` | 提供请求级 `blockAllNetwork` 读取与统一拒绝错误；配置读取失败不得静默当作关闭。 |
| `model`（2） | `core/src/model/llm.rs:638-712`、`:1506-1511`、`:1884-1889`、`:2099-2104`、`:2226-2231` | 每次模型请求发送前执行硬闸门；不能仅改连接池创建。 |
| `model`（同层） | `core/src/model/error_taxonomy.rs:41-90`、`:183-226` | 增加/适配 `SANDBOX_NETWORK_BLOCKED`，同时复用 `RefusedByPolicy` 的“不可重试”语义，避免网络恢复把策略拒绝当瞬时断网。 |
| `gateway`（3） | `core/src/gateway/custom_providers.rs:1271-1280`、`:1398-1406`、`:1537-1549` | 自定义 provider 的 GET `/models` 与最小 chat 都需在发送前拒绝；返回 UI 可读的 `code/error/category`。 |
| `gateway`（同层） | `core/src/gateway/onboarding.rs:893-912` | onboarding/provider 探测同样在 `.send()` 前执行同一闸门。 |
| `tools`（4） | `core/src/tools/builtin/web.rs:385-473` | `web_fetch` 与 `http_request` 在 SSRF 校验之后、真实发送之前返回 `SANDBOX_NETWORK_BLOCKED`。 |
| `tools`（同层） | `core/src/tools/builtin/web_search.rs:38-64`、`:190-264` | 搜索引擎直连与深读 reqwest 回退都要拦截；浏览器通道也需明确是否属于同一禁网边界。 |
| `tools`（同层） | `core/src/tools/image_gen.rs:44-88` | 图像生成与图片 URL 下载都拦截。 |
| `tools`（同层） | `core/src/tools/audio.rs:101-163` | 转写与语音生成都拦截。 |
| `tools`（同层） | `core/src/tools/video_gen.rs:57-145` | 视频生成、状态轮询与视频下载都拦截。 |
| `tools`（同层） | `core/src/tools/media.rs:551-588` | 素材抓取 `HttpMaterialFetcher` 也要拦截，避免媒体结果下载旁路。 |
| `agent`（5） | `core/src/agent/network_recovery.rs:124-137`；调用点 `agent/stream_loop.rs:763-769` | HEAD 恢复探测在策略开启时不得发出；复用现有 `RefusedByPolicy` 不可重试语义，不能进入退避续跑。 |

**合计：5 个顶层模块、12 个生产文件。** 这还没有包含测试文件、前端文案或第二期 Python 工作。

## 建议实施顺序（待另一次放宽模块预算后执行）

1. 在 `sandbox/policy_store.rs` 增加请求级策略读取与统一错误描述，拒绝文本建议为“网络访问已被沙箱策略禁用；可在设置 → 沙箱 → 网络中关闭‘阻止所有网络访问’后重试”。统一机器码 `SANDBOX_NETWORK_BLOCKED`。
2. 在 `model/error_taxonomy.rs` 复用 `RefusedByPolicy` 的非重试分类，但保留独立机器码；不能让 `agent/network_recovery.rs:57-63` 把它归为 `NETWORK/TIMEOUT/SERVER/RATE_LIMITED`。
3. 先接自定义 provider 与 LLMClient，再接 Web/媒体，最后接 HEAD 恢复探测；每一层都在 `.send()` 前失败，不依赖建 client 时的状态。
4. 每种出口使用既有错误适配器返回 `code/error`，不把字符串前缀当作唯一契约；UI 不需要改结构或新增页面。
5. Python provider、`sessions.db` 双源与 Python 工具策略统一仍放第二期，不在第一期偷带。

## 真实验收方案（未执行）

使用真实 TCP 本地计数服务器，不使用 mock transport；服务器记录请求行、Header、Body 与命中数。

### A. 修前 outbound-proof

- 自定义 provider `baseUrl=http://127.0.0.1:<port>`，服务器固定返回 `HTTP/1.1 418`，body=`outbound-proof`。
- 走真实 `providers.validate`：应命中 `GET /models`；若按既有回退逻辑继续，则还可能命中 chat，必须按服务器真实日志报告，不能预设只发一次。
- 走真实 LLMClient 与至少一个 Web/媒体路径，分别保存请求日志行、应用原始错误与进程/RPC 退出码。
- 验收点是服务器确实收到请求，且应用错误包含 `418` / `outbound-proof`；本轮未执行，所以没有这些证据。

### B. 修后关闭策略

- `blockAllNetwork=false`，同一路径服务器改为合法 `200`：provider 返回模型列表，LLM 返回最小兼容 chat，Web 返回文本，媒体返回最小兼容 JSON/字节。
- 模型与工具必须成功，服务器新增请求数大于 0；记录真实响应与退出码。

### C. 修后开启策略

- `blockAllNetwork=true`，服务器保持可访问且仍返回 418，排除“目标挂了”造成的假阻断。
- 自定义 provider、LLMClient、Web、媒体与 HEAD 分别调用后，服务器**新增请求数严格为 0**。
- 每个出口返回 `SANDBOX_NETWORK_BLOCKED` 与人话错误；模型策略拒绝不得触发 HEAD 或退避重试。
- 保存服务器计数快照、应用错误原文、RPC/CLI 退出码和模块测试退出码。

### D. 反例

临时让闸门恒 allow，开启态测试必须红且服务器计数增加；恢复后重新为 0。不能只测策略 helper 而不看真实服务器。

## 当前未覆盖出口（因为本轮按停止条件未实施）

- 上述全部指定出口仍未接线：LLMClient、自定义 provider、onboarding 校验、Web 搜索/抓取、图像/音频/视频生成与轮询、素材下载、网络恢复 HEAD。
- 第一期以外也未处理：Python providers 与 Python 工具、`sessions.db` 双源、市场下载、宝塔/API 工具、MCP 远程调用、浏览器/CDP 通道、遥测与更新检查。
- 因此当前不能声称 `network.blockAllNetwork` 已生效，也不能声称“修后请求数为 0”。
