# `network.blockAllNetwork` 第一期：中央出网闸门与真实对照

- 日期：2026-11-04（Asia/Shanghai）。
- 范围：Rust 侧 5 个顶层模块、12 个生产文件；另在既有 `core/src/tests/mock_http.rs` 增加真实 TCP 计数测试基建。
- 结果口径：中央 `egress_guard` 与统一 `SANDBOX_NETWORK_BLOCKED` 已接入下表 20 个入口；五类真实 HTTP 对照测试为 `5 passed / 0 failed / exit 0`。
- **不是全局断网**：浏览器/CDP、MCP、Python 侧车与 `sessions.db` 双源、遥测、更新检查未覆盖；UI 必须改成“部分覆盖”，不能继续承诺“阻断所有网络访问”。
- **不宣称仓库级全绿**：全量 lib 测试仍有 4 项失败，Clippy `-D warnings` 仍失败；没有 `bash scripts/verify.sh --clean --all` 全绿证据。

## 1. 中央闸门与不可重试语义

### 1.1 单点判定

`core/src/sandbox/policy_store.rs:346-387` 新增 `policy_store::egress_guard`：

- `check()` 在请求发送前重新读取 `Config::data_dir()/sandbox-policy.json` 的 `/network/blockAllNetwork`；不是只在 HTTP client 创建时读取，因此共享 client、连接复用和运行中修改开关都经过同一份当前策略。
- 开启时返回统一错误 `SANDBOX_NETWORK_BLOCKED`，文案为“网络访问已被沙箱策略禁用；请在设置 → 沙箱 → 网络中调整策略后重试”。判定发生在 DNS/TCP 之前。
- 各调用点只调用 `egress_guard::check()` 并映射既有返回类型，没有复制策略判断。

### 1.2 模型错误与退避

- `core/src/model/error_taxonomy.rs:171-174,202-208,280-283`：`ProviderError` 增加稳定码覆盖；`sandbox_network_blocked()` 对外返回 `SANDBOX_NETWORK_BLOCKED`，内部类别仍复用 `ProviderErrorClass::RefusedByPolicy`。
- `core/src/agent/network_recovery.rs:57-63` 只把 `NETWORK / TIMEOUT / SERVER / RATE_LIMITED` 判为可重试，因此该策略错误不会进入断网退避。
- 真实 LLM 对照同时断言 `code=Some("SANDBOX_NETWORK_BLOCKED")`、`retryable=false`。测试从修前到修后复用同一个 `LLMClient`，覆盖共享 client 缓存命中后仍逐次判定的情况（`core/src/model/llm.rs:5149-5216`）。

## 2. 覆盖表

“已拦”指策略在调用开始时开启时，guard 位于真实请求之前；不代表未列出的其他出口也被覆盖。

| 出口 | guard 文件:行 | 真实请求 / 调用点 | 判定 |
|---|---|---|---|
| LLM 非流式 | `core/src/model/llm.rs:1504-1511` | `chat_complete` → `.send()` `:1518` | **已拦**；真实 TCP 对照 |
| LLM 流式 | `core/src/model/llm.rs:1892-1900` | `chat_complete_stream` → `.send()` `:1905` | **已拦**；代码路径覆盖 |
| LLM 工具非流式 | `core/src/model/llm.rs:2114-2121` | `chat_complete_with_tools` → `.send()` `:2128` | **已拦**；代码路径覆盖 |
| LLM 工具流式 | `core/src/model/llm.rs:2251-2259` | `chat_stream_with_tools` → `.send()` `:2264` | **已拦**；代码路径覆盖 |
| 自定义 provider：`/models` 与最小 chat | `core/src/gateway/custom_providers.rs:1380-1391` | GET `.send()` `:1417`；POST `.send()` `:1560` | **已拦**；同一入口 guard 覆盖两条独立请求，真实 TCP 对照修前同时记录 GET+POST、修后均为 0 |
| onboarding provider 探测 | `core/src/gateway/onboarding.rs:893-900` | `probe_target` 后 `.send()` `:921` | **已拦**；代码路径覆盖 |
| Web 抓取 | `core/src/tools/builtin/web.rs:416-418` | `web_fetch` → `.send()` `:420` | **已拦**；与 `http_request` 共用生产 client 路径，真实对照走 `http_request` |
| 通用 HTTP 工具 | `core/src/tools/builtin/web.rs:456-458` | `http_request` → `.send()` `:467` | **已拦**；真实 TCP 对照 |
| 直连 Web 搜索 | `core/src/tools/builtin/web_search.rs:38-39` | Bing `.send()` `:64`；DuckDuckGo `.send()` `:96` | **已拦（直连 HTTP）**；不等于覆盖浏览器搜索 |
| `web_search` 工具 | `core/src/tools/builtin/web_search.rs:158-160` | `run_web_search` `:166` | **已拦（此工具入口）**；入口拦截先于其浏览器或直连分支 |
| `web_research` 工具 | `core/src/tools/builtin/web_search.rs:197-199` | 搜索 `:207`；浏览器深读 `:236`；HTTP 深读 `.send()` `:251` | **已拦（此工具入口）**；浏览器/CDP 本身未接，见未覆盖表 |
| 图片生成 | `core/src/tools/image_gen.rs:49-50` | `HttpImageTransport::generate` → `.send()` `:59` | **已拦**；真实 TCP 对照 |
| 图片 URL 下载 | `core/src/tools/image_gen.rs:76-77` | `HttpImageTransport::download` → `.send()` `:82` | **已拦**；代码路径覆盖，未单独做计数测试 |
| 音频转写 | `core/src/tools/audio.rs:120` | `transcribe` → `.send()` `:135` | **已拦**；代码路径覆盖，未单独做计数测试 |
| 语音生成 | `core/src/tools/audio.rs:146` | `speak` → `.send()` `:155` | **已拦**；代码路径覆盖，未单独做计数测试 |
| 视频生成 | `core/src/tools/video_gen.rs:63` | `generate` → `.send()` `:74` | **已拦**；代码路径覆盖，未单独做计数测试 |
| 视频轮询 | `core/src/tools/video_gen.rs:97` | `status` → `.send()` `:112` | **已拦**；代码路径覆盖，未单独做计数测试 |
| 视频 URL 下载 | `core/src/tools/video_gen.rs:130` | `download` → `.send()` `:138` | **已拦**；代码路径覆盖，未单独做计数测试 |
| 通用素材下载 | `core/src/tools/media.rs:584` | `HttpMaterialFetcher::fetch` → `.send()` `:587` | **已拦**；代码路径覆盖，未单独做计数测试 |
| 网络恢复 HEAD 探测 | `core/src/agent/network_recovery.rs:126` | `probe_provider` → `.send()` `:134` | **已拦**；真实 TCP 对照 |

## 3. 拦不住 / 留第二期的出口

| 出口或缺口 | 位置 | 真实边界 |
|---|---|---|
| 浏览器优先的 `run_web_search` 直接调用 | `core/src/tools/builtin/system.rs:386-431`，浏览器搜索在 `:410` | **拦不住，留第二期**。未经过 `web_search` / `web_research` 工具入口的直接调用可先走 CDP；`:431` 的直连回退才经过 `run_web_search_direct` 的 guard。不能把“Web 搜索”笼统宣称为全路径覆盖。 |
| 通用浏览器 / CDP | `core/src/browser/`；`core/src/tools/builtin/web.rs:570` 起 | **拦不住，留第二期**。浏览器启动、页面导航和 CDP 网络栈没有中央 guard。 |
| MCP | 本任务未改 MCP 模块 | **未接，留第二期**。 |
| Python 侧车与 `sessions.db` 双源 | `pyengine/`；Python SQLite 策略 Store | **未接，留第二期**。当前 guard 只读 Rust `sandbox-policy.json`，没有宣称统一 Python 独立 Store；Python 自发请求不受本闸门约束。 |
| 遥测、更新检查 | 本任务未改对应模块 | **未接，留第二期**。 |
| `allowDomains` / `denyDomains` | 当前 `egress_guard::check()` 只读取 `blockAllNetwork` | **未实现域名例外/拒绝规则**。因此 UI 的“仅把允许域名作为例外放行”也是超出实现的承诺。 |

测试边界：五类真实计数对照只选了一条媒体路径（图片生成）和一条 Web 路径（`http_request`）作为代表；其余已接 guard 的媒体、搜索、轮询、下载路径没有逐一路径再做真实 TCP 计数，表中没有把它们冒充成“逐条实测”。

## 4. 五类真实计数器对照

### 4.1 方法与计数汇总

共同命令：

```powershell
cargo test -p marguerite-core --lib egress_ -- --test-threads=1 --nocapture
```

`core/src/tests/mock_http.rs:102-274` 的 `CountingHttpServer` 真正绑定 `127.0.0.1:0`，完整读取 HTTP 请求后记录请求行并计数，按阶段返回 `418 / outbound-proof` 或合法 `200`。它不是 transport mock。Web 用公网 IP 通过 SSRF 检查，再以 `HTTP_PROXY` 指向本地计数服务器，仍走生产 `reqwest` 请求路径。

| 类别 | 修前：418 后累计 | 修前：关闭策略 200 后累计 | 修前：开启策略前后 | 修后：开启策略前后 | 修后新增请求 |
|---|---:|---:|---:|---:|---:|
| LLM 发送 | 1 | 2 | 2 → 3 | 2 → 2 | **0** |
| provider 探测（GET+POST） | 2 | 3 | 3 → 5 | 3 → 3 | **0** |
| Web 抓取 | 1 | 2 | 2 → 3 | 2 → 2 | **0** |
| 媒体（图片生成） | 1 | 2 | 2 → 3 | 2 → 2 | **0** |
| HEAD 探测 | 1 | 2 | 2 → 3 | 2 → 2 | **0** |

修前运行结果：`0 passed; 5 failed`，进程退出码 **101**。失败原因正是旧代码在策略开启后仍发请求，五个测试分别断言零新增 / 统一错误码而失败。

修后最终复跑结果：`5 passed; 0 failed`，日志明确记录 `FINAL_EXIT=0`。

### 4.2 LLM：修前真发出，修后零新增

修前原文：

```text
EGRESS_SERVER hit request=POST /v1/chat/completions HTTP/1.1 status=418
EGRESS_LLM BEFORE hits=1 requests=["POST /v1/chat/completions HTTP/1.1"] error=OTHER: The model provider request failed. (HTTP 418) detail=outbound-proof
EGRESS_SERVER hit request=POST /v1/chat/completions HTTP/1.1 status=200
EGRESS_LLM OFF_OK hits=2 requests=["POST /v1/chat/completions HTTP/1.1", "POST /v1/chat/completions HTTP/1.1"]
EGRESS_SERVER hit request=POST /v1/chat/completions HTTP/1.1 status=418
EGRESS_LLM BLOCKED hits_before=2 hits_after=3 requests=["POST /v1/chat/completions HTTP/1.1", "POST /v1/chat/completions HTTP/1.1", "POST /v1/chat/completions HTTP/1.1"] error=OTHER: The model provider request failed. (HTTP 418) code=Some("OTHER") retryable=false
```

修后最终复跑原文：

```text
EGRESS_SERVER hit request=POST /v1/chat/completions HTTP/1.1 status=418
EGRESS_LLM BEFORE hits=1 requests=["POST /v1/chat/completions HTTP/1.1"] error=OTHER: The model provider request failed. (HTTP 418) detail=outbound-proof
EGRESS_SERVER hit request=POST /v1/chat/completions HTTP/1.1 status=200
EGRESS_LLM OFF_OK hits=2 requests=["POST /v1/chat/completions HTTP/1.1", "POST /v1/chat/completions HTTP/1.1"]
EGRESS_LLM BLOCKED hits_before=2 hits_after=2 requests=["POST /v1/chat/completions HTTP/1.1", "POST /v1/chat/completions HTTP/1.1"] error=SANDBOX_NETWORK_BLOCKED: Network access is disabled by the sandbox policy. Change the sandbox network policy and retry. code=Some("SANDBOX_NETWORK_BLOCKED") retryable=false
```

### 4.3 自定义 provider：修前 GET+POST 真发出，修后二者均为 0

修前原文（保留返回体中的 `outbound-proof` 与 attempts）：

```text
EGRESS_SERVER hit request=GET /v1/models HTTP/1.1 status=418
EGRESS_SERVER hit request=POST /v1/chat/completions HTTP/1.1 status=418
EGRESS_PROVIDER BEFORE hits=2 requests=["GET /v1/models HTTP/1.1", "POST /v1/chat/completions HTTP/1.1"] result={"ok":true,"valid":false,"category":"unknown","advice":"check_fields","httpStatus":418,"latencyMs":0,"modelsCount":0,"hitModel":"m","detail":"outbound-proof","attempts":[{"step":"models","url":"http://127.0.0.1:56804/v1/models","status":418,"durationMs":0,"error":"unknown","detail":"outbound-proof"},{"step":"chat","url":"http://127.0.0.1:56804/v1/chat/completions","status":418,"durationMs":10,"error":"unknown","detail":"outbound-proof"}]}
EGRESS_SERVER hit request=GET /v1/models HTTP/1.1 status=200
EGRESS_PROVIDER OFF_OK hits=3 requests=["GET /v1/models HTTP/1.1", "POST /v1/chat/completions HTTP/1.1", "GET /v1/models HTTP/1.1"] result={"ok":true,"valid":true,"via":"models","category":"","advice":"","httpStatus":200,"latencyMs":0,"modelsCount":1,"hitModel":"m","modelListed":true,"detail":"","attempts":[{"step":"models","url":"http://127.0.0.1:56804/v1/models","status":200,"durationMs":0,"error":null,"modelsCount":1,"modelListed":true}]}
EGRESS_SERVER hit request=GET /v1/models HTTP/1.1 status=418
EGRESS_SERVER hit request=POST /v1/chat/completions HTTP/1.1 status=418
EGRESS_PROVIDER BLOCKED hits_before=3 hits_after=5 requests=["GET /v1/models HTTP/1.1", "POST /v1/chat/completions HTTP/1.1", "GET /v1/models HTTP/1.1", "GET /v1/models HTTP/1.1", "POST /v1/chat/completions HTTP/1.1"] result={"ok":true,"valid":false,"category":"unknown","advice":"check_fields","httpStatus":418,"latencyMs":10,"modelsCount":0,"hitModel":"m","detail":"outbound-proof","attempts":[{"step":"models","url":"http://127.0.0.1:56804/v1/models","status":418,"durationMs":0,"error":"unknown","detail":"outbound-proof"},{"step":"chat","url":"http://127.0.0.1:56804/v1/chat/completions","status":418,"durationMs":10,"error":"unknown","detail":"outbound-proof"}]}
```

修后最终复跑原文：

```text
EGRESS_SERVER hit request=GET /v1/models HTTP/1.1 status=418
EGRESS_SERVER hit request=POST /v1/chat/completions HTTP/1.1 status=418
EGRESS_PROVIDER BEFORE hits=2 requests=["GET /v1/models HTTP/1.1", "POST /v1/chat/completions HTTP/1.1"] result={"ok":true,"valid":false,"category":"unknown","advice":"check_fields","httpStatus":418,"latencyMs":1,"modelsCount":0,"hitModel":"m","detail":"outbound-proof","attempts":[{"step":"models","url":"http://127.0.0.1:62060/v1/models","status":418,"durationMs":1,"error":"unknown","detail":"outbound-proof"},{"step":"chat","url":"http://127.0.0.1:62060/v1/chat/completions","status":418,"durationMs":1,"error":"unknown","detail":"outbound-proof"}]}
EGRESS_SERVER hit request=GET /v1/models HTTP/1.1 status=200
EGRESS_PROVIDER OFF_OK hits=3 requests=["GET /v1/models HTTP/1.1", "POST /v1/chat/completions HTTP/1.1", "GET /v1/models HTTP/1.1"] result={"ok":true,"valid":true,"via":"models","category":"","advice":"","httpStatus":200,"latencyMs":1,"modelsCount":1,"hitModel":"m","modelListed":true,"detail":"","attempts":[{"step":"models","url":"http://127.0.0.1:62060/v1/models","status":200,"durationMs":1,"error":null,"modelsCount":1,"modelListed":true}]}
EGRESS_PROVIDER BLOCKED hits_before=3 hits_after=3 requests=["GET /v1/models HTTP/1.1", "POST /v1/chat/completions HTTP/1.1", "GET /v1/models HTTP/1.1"] result={"ok":false,"valid":false,"code":"SANDBOX_NETWORK_BLOCKED","error":"网络访问已被沙箱策略禁用；请在设置 → 沙箱 → 网络中调整策略后重试","category":"policy_blocked","advice":"change_sandbox_network_policy","detail":"SANDBOX_NETWORK_BLOCKED: 网络访问已被沙箱策略禁用；请在设置 → 沙箱 → 网络中调整策略后重试","attempts":[]}
```

### 4.4 Web：修前收到 418 正文，修后零新增

修前原文：

```text
EGRESS_SERVER hit request=GET http://93.184.216.34:56814/web HTTP/1.1 status=418
EGRESS_WEB BEFORE hits=1 requests=["GET http://93.184.216.34:56814/web HTTP/1.1"] result=Success { data: "[status 418]\noutbound-proof", metadata: {} }
EGRESS_SERVER hit request=GET http://93.184.216.34:56814/web HTTP/1.1 status=200
EGRESS_WEB OFF_OK hits=2 requests=["GET http://93.184.216.34:56814/web HTTP/1.1", "GET http://93.184.216.34:56814/web HTTP/1.1"] result=Success { data: "[status 200]\nweb-ok", metadata: {} }
EGRESS_SERVER hit request=GET http://93.184.216.34:56814/web HTTP/1.1 status=418
EGRESS_WEB BLOCKED hits_before=2 hits_after=3 requests=["GET http://93.184.216.34:56814/web HTTP/1.1", "GET http://93.184.216.34:56814/web HTTP/1.1", "GET http://93.184.216.34:56814/web HTTP/1.1"] result=Success { data: "[status 418]\noutbound-proof", metadata: {} }
```

修后最终复跑原文：

```text
EGRESS_SERVER hit request=GET http://93.184.216.34:62067/web HTTP/1.1 status=418
EGRESS_WEB BEFORE hits=1 requests=["GET http://93.184.216.34:62067/web HTTP/1.1"] result=Success { data: "[status 418]\noutbound-proof", metadata: {} }
EGRESS_SERVER hit request=GET http://93.184.216.34:62067/web HTTP/1.1 status=200
EGRESS_WEB OFF_OK hits=2 requests=["GET http://93.184.216.34:62067/web HTTP/1.1", "GET http://93.184.216.34:62067/web HTTP/1.1"] result=Success { data: "[status 200]\nweb-ok", metadata: {} }
EGRESS_WEB BLOCKED hits_before=2 hits_after=2 requests=["GET http://93.184.216.34:62067/web HTTP/1.1", "GET http://93.184.216.34:62067/web HTTP/1.1"] result=Error { message: "网络访问已被沙箱策略禁用；请在设置 → 沙箱 → 网络中调整策略后重试", code: "SANDBOX_NETWORK_BLOCKED" }
```

### 4.5 媒体：修前上游 418 真返回，修后零新增

修前原文：

```text
EGRESS_SERVER hit request=POST /v1/images/generations HTTP/1.1 status=418
EGRESS_MEDIA BEFORE hits=1 requests=["POST /v1/images/generations HTTP/1.1"] error=上游返回 418：outbound-proof
EGRESS_SERVER hit request=POST /v1/images/generations HTTP/1.1 status=200
EGRESS_MEDIA OFF_OK hits=2 requests=["POST /v1/images/generations HTTP/1.1", "POST /v1/images/generations HTTP/1.1"]
EGRESS_SERVER hit request=POST /v1/images/generations HTTP/1.1 status=418
EGRESS_MEDIA BLOCKED hits_before=2 hits_after=3 requests=["POST /v1/images/generations HTTP/1.1", "POST /v1/images/generations HTTP/1.1", "POST /v1/images/generations HTTP/1.1"] error=上游返回 418：outbound-proof
```

修后最终复跑原文：

```text
EGRESS_SERVER hit request=POST /v1/images/generations HTTP/1.1 status=418
EGRESS_MEDIA BEFORE hits=1 requests=["POST /v1/images/generations HTTP/1.1"] error=上游返回 418：outbound-proof
EGRESS_SERVER hit request=POST /v1/images/generations HTTP/1.1 status=200
EGRESS_MEDIA OFF_OK hits=2 requests=["POST /v1/images/generations HTTP/1.1", "POST /v1/images/generations HTTP/1.1"]
EGRESS_MEDIA BLOCKED hits_before=2 hits_after=2 requests=["POST /v1/images/generations HTTP/1.1", "POST /v1/images/generations HTTP/1.1"] error=SANDBOX_NETWORK_BLOCKED: 网络访问已被沙箱策略禁用；请在设置 → 沙箱 → 网络中调整策略后重试
```

### 4.6 HEAD：修前策略开启仍连通，修后零新增

修前原文：

```text
EGRESS_SERVER hit request=HEAD /recovery-head HTTP/1.1 status=418
EGRESS_HEAD BEFORE hits=1 requests=["HEAD /recovery-head HTTP/1.1"] result=Ok(())
EGRESS_SERVER hit request=HEAD /recovery-head HTTP/1.1 status=200
EGRESS_HEAD OFF_OK hits=2 requests=["HEAD /recovery-head HTTP/1.1", "HEAD /recovery-head HTTP/1.1"]
EGRESS_SERVER hit request=HEAD /recovery-head HTTP/1.1 status=418
EGRESS_HEAD BLOCKED hits_before=2 hits_after=3 requests=["HEAD /recovery-head HTTP/1.1", "HEAD /recovery-head HTTP/1.1", "HEAD /recovery-head HTTP/1.1"] result=Ok(())
```

修后最终复跑原文：

```text
EGRESS_SERVER hit request=HEAD /recovery-head HTTP/1.1 status=418
EGRESS_HEAD BEFORE hits=1 requests=["HEAD /recovery-head HTTP/1.1"] result=Ok(())
EGRESS_SERVER hit request=HEAD /recovery-head HTTP/1.1 status=200
EGRESS_HEAD OFF_OK hits=2 requests=["HEAD /recovery-head HTTP/1.1", "HEAD /recovery-head HTTP/1.1"]
EGRESS_HEAD BLOCKED hits_before=2 hits_after=2 requests=["HEAD /recovery-head HTTP/1.1", "HEAD /recovery-head HTTP/1.1"] result=Err("SANDBOX_NETWORK_BLOCKED: 网络访问已被沙箱策略禁用；请在设置 → 沙箱 → 网络中调整策略后重试")
```

最终复跑尾部原文：

```text
test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 5434 filtered out; finished in 0.04s
FINAL_EXIT=0
```

## 5. 变更文件与当前行号

下表只登记本任务的 guard / 错误映射 / 测试位置。工作区还有其他任务的暂存与未提交改动，不能用 `git diff HEAD` 的总行数归属本任务。

| 文件 | 本任务位置 |
|---|---|
| `core/src/sandbox/policy_store.rs` | `346-387`：中央 `egress_guard` |
| `core/src/model/error_taxonomy.rs` | `171-174`：稳定码覆盖字段；`202-208`：策略错误构造；`280-283`：错误码读取 |
| `core/src/model/llm.rs` | `1504-1511`、`1892-1900`、`2114-2121`、`2251-2259`：四个发送点 guard；`5149-5216`：共享 client 真实对照 |
| `core/src/gateway/custom_providers.rs` | `1380-1391`：`/models` 与最小 chat 共同前置 guard；`1674-1721`：真实对照 |
| `core/src/gateway/onboarding.rs` | `893-900`：provider 探测 guard |
| `core/src/tools/builtin/web.rs` | `416-418`、`456-458`：Web/HTTP guard；`481-568`：真实对照与代理环境恢复 |
| `core/src/tools/builtin/web_search.rs` | `38-39`、`158-160`、`197-199`：直连搜索与两个工具入口 guard |
| `core/src/tools/image_gen.rs` | `49-50`、`76-77`：生成与下载 guard；`346-401`：真实对照 |
| `core/src/tools/audio.rs` | `120`、`146`：转写与语音生成 guard |
| `core/src/tools/video_gen.rs` | `63`、`97`、`130`：生成、轮询、下载 guard |
| `core/src/tools/media.rs` | `584`：素材下载 guard |
| `core/src/agent/network_recovery.rs` | `126`：HEAD guard；`192-233`：真实对照。**该文件当前是另一条线新建的未跟踪文件，本次只做最小插入；后续整理提交时不能漏掉它及其模块声明。** |
| `core/src/tests/mock_http.rs` | `102-274`：真实 TCP 计数服务器、动态 418/200、隔离策略目录与环境恢复 |

未修改 `stream_loop.rs` / `runtime.rs`；未格式化或重写 `network_recovery.rs`。

## 6. 其他验证与反证

- 五类专项最终复跑：`5 passed / 0 failed / exit 0`；后续新鲜全量中五个 egress 用例也全部为 `ok`。
- 11 组相关模块回归：合计 **157 passed / 0 failed / 3 ignored**，各组退出码均为 0。
- `cargo check -p marguerite-core --lib`：退出码 0。
- `cargo clippy -p marguerite-core --lib -- -D warnings`：退出码 **101**；18 条 `-D warnings` 报错位于其他并发模块（如 `context/compaction.rs`、`agent/tool_cycle.rs`、`gateway/formation.rs`、`guard/approval_policy.rs` 等），本次接线文件未出现在报错位置。不能声称 Clippy 全绿。

### 6.1 验收后新鲜全量：不是原 4 条，而是 6 条

2026-11-04 后续重跑 `cargo test -p marguerite-core --lib`：退出码 **101**，`5400 passed / 6 failed / 33 ignored`，测试耗时 87.93s。原 `sandbox::provider::tests::timeout_is_enforced_by_provider` 本次为 `ok`；两条 chat retry 与 team 审批仍失败，另出现两条 chain 审批与一条 compaction。

| 完整测试名 | 本次全量失败首行原文 | 隔离/对照结果 | 归属判定 |
|---|---|---|---|
| `chain::executor::tests::m2_c1_high_risk_approval_emits_intent_and_registers` | `审批消费后全局注册表应清空，实际: ["ap_dc1df185-96a3-4093-9ebe-11a542dec895"]` | 首次隔离被其他线 `gateway/session_search.rs:162` 瞬时编译错误阻断；编译恢复后重跑 exit 0 | **无法判断（全量并发条件失败）**；相关文件 `core/src/chain/executor.rs` 正由其他线修改，非本任务文件 |
| `chain::executor::tests::m2_c1_high_risk_denied_stops_chain` | ``called `Result::unwrap()` on an `Err` value: PoisonError { .. }`` | 单独运行 `1 passed / exit 0` | **无法判断（全量并发条件失败）**；`core/src/chain/executor.rs`。首项 panic 后同静态锁中毒可解释此派生失败，但不据此指定唯一根因 |
| `gateway::chat::tests::compaction_does_not_change_stable_prefix_sha` | `压缩改写了稳定前缀：稳定前缀被改写：before=28728f61089a7bb901ab097641f0d336b1c4c2770d5402e29a4ba4325f000636（945 字符） after=4b4281ff0a95111797804bedf7107e67ccbd4791d20d57d1f962c5fb8d3cb807（932 字符）` | 单独运行 `1 passed / exit 0` | **无法判断（全量并发条件失败）**；相关 `core/src/gateway/chat.rs`、`core/src/context/compaction.rs` 均有其他线改动 |
| `gateway::chat::tests::test_chat_retry_concurrent_duplicate_executes_once` | `首轮应失败` | 单独运行仍 exit 101；同一测试二进制仅设 `MARGUERITE_NETWORK_RECOVERY_MAX_ATTEMPTS=0`、`MARGUERITE_NETWORK_RECOVERY_MAX_WAIT_MS=0` 后转为通过 | **属于另一条线正在改的文件**：`core/src/agent/stream_loop.rs`、`core/src/agent/network_recovery.rs`、`core/src/gateway/chat.rs`；500/`SERVER` 被自动恢复续跑，测试只等 20 秒首轮 Error |
| `gateway::chat::tests::test_chat_retry_reruns_provider_and_keeps_one_user_row` | `首轮应发布带 attempt=1 的 Error` | 单独运行仍 exit 101；与上项同一恢复预算为 0 对照合计 `2 passed / exit 0` | **属于另一条线正在改的文件**：同上。不是本期 `SANDBOX_NETWORK_BLOCKED` 闸门导致 |
| `tests::team_kernel_e2e::real_team_run_requires_independent_review_for_done_verified` | `真实 write_file 审批必须被宿主批准` | 单独运行 `1 passed / exit 0` | **无法判断（全量并发条件失败）**；相关 `core/src/tests/team_kernel_e2e.rs` 正由其他线修改，测试使用全局审批注册表 |

原第 4 条 `sandbox::provider::tests::timeout_is_enforced_by_provider` 的旧失败首行为：

```text
必须超时: SandboxExecResult { decision: "allow", stdout: "", stderr: "Traceback (most recent call last):\r\n  File \"C:\\Python314\\Scripts\\ping.py\", line 50, in <module>\r\n    ip.set_ip_dst(dst)\r\n    ~~~~~~~~~~~~~^^^^^\r\n  File \"C:\\Python314\\Lib\\site-packages\\impacket\\ImpactPacket.py\", line 1074, in set_ip_dst\r\n    ip.set_ip_address(16, value)\r\n    ~~~~~~~~~~~~~~~~~~~^^^^^^^\r\n  File \"C:\\Python314\\Lib\\site-packages\\impacket\\ImpactPacket.py\", line 170, in set_ip_address\r\n    raw = socket.inet_aton(ip_string)\r\nOSError: illegal IP address string passed to inet_aton\r\n", exit_code: 1, truncated: false, duration_ms: 274 }
```

该条在本次全量与单独复跑均为 `1 passed / exit 0`，归为**原环境性失败未复现 / 无法判断持久代码缺陷**；`core/src/sandbox/provider.rs` 属其他线文件。旧日志显示 `ping` 曾解析到 `C:\Python314\Scripts\ping.py`，而非预期的系统 ping。

隔离过程中还遇到其他线 `gateway/sessions.rs:267` 的瞬时语法错误；未修该文件。恢复预算对照改用同一已成功构建的测试二进制完成，结果原文为 `2 passed; 0 failed; FINAL_EXIT=0`。

**没有一条失败被确认为本期闸门改坏，因此本轮只报告，不修改 Rust 生产代码。** 同时，全量与 Clippy 仍未绿，且没有 `bash scripts/verify.sh --clean --all` 全绿证据，不证明整个仓库达到发布门禁。

## 7. UI 文案已改成“部分覆盖”

原文案 `阻断所有网络访问` 与 `开启后仅把允许域名作为例外放行。` 均超出实际边界。2026-11-04 验收后续已同步修改 `zh-Hans / en / ja / es / de / fr` 六语种，**只替换 `blockAll` 与 `blockAllDescription` 两键，不重排或格式化 JSON**。

中文现文案：

> 标题：部分网络访问拦截（Rust 第一期）
>
> 描述：开启后拦截已接入的模型、服务商校验、直接 Web、媒体与 HEAD 请求；浏览器/CDP、MCP、Python 侧车、遥测和更新检查暂未覆盖，且暂不支持允许域名例外。

验证结果：六语种 JSON 逐一解析 exit 0；`node scripts/check-i18n.mjs` exit 0；`npm run check:architecture` exit 0；`git diff --check` exit 0。
