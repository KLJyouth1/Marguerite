# CasePackage v1 与适配器设计规范

> 日期：2026-11-03  
> 上游路线：[2026-11-03-session-assetization.md](../strategy/2026-11-03-session-assetization.md)  
> 状态：**设计稿，未验证。** brownfield 扩展设计。本文所有 `case.*` RPC、`.mgtcase`、A2UI 适配器、官网 fork 和深链均为**目标契约，未实现**。当前只写设计，不改生产代码。

## 设计目标与边界

把现有会话、回执、分支、工具、记忆和网关接成一条可核验的资产链：本机会话生成脱敏案例包，案例包经证据门禁发布，接收者 fork 为隔离的新会话。复用现有存储与执行机制，不另建一份会话数据库，也不把原始会话导出换名成案例。

硬边界：

- **不在 WebUI 新增页面。**发布与 fork 入口只能挂在对话内现有回执/导入动作与设置页；不新增路由或左侧导航。
- 案例包是声明式数据，不含可自动执行的插件入口；`rerun/checks` 只有在接收者明确批准后才运行。
- 公开包不读取或复制长期记忆库、短期摘要库、感知缓冲、工具缓存、tool ledger 或 turn checkpoint。
- 目标 RPC 未加入 `SUPPORTED_METHODS` 前，前端必须按能力缺失隐藏，不显示假按钮。

## 系统结构与数据流

```mermaid
flowchart LR
    S["sessions.db<br/>所选消息与回执"] --> D["CaseDraftAdapter<br/>白名单提取"]
    R["task.receipt<br/>改动/产物/验证/用量"] --> D
    D --> V["CasePackageValidator<br/>隐私/许可/权限/哈希/A2UI"]
    V --> E[".mgtcase<br/>manifest + evidence + public trace + artifacts"]
    E --> P["发布适配器<br/>提交与证据状态"]
    P --> W["官网现有 #evidence"]
    W --> I["case.inspect<br/>下载与本地复检"]
    E --> I
    I --> F["case.fork<br/>隔离的新会话"]
    F --> C["CasePromptContext<br/>不可信资料 + 最小事实"]
    C --> U["用户批准后复跑<br/>不自动执行"]
```

发布侧只读取用户选择的会话片段和回执，验证器在导出前重算摘要。fork 侧重新验证同一个包，不信任官网摘要或发布者自报状态；它只创建新会话并恢复公开最小上下文。`CasePromptContext` 是运行时适配层，不是新的记忆数据库。

## 包格式与摘要规则

`.mgtcase` 使用 ZIP 容器，根目录只允许以下结构；`fixtures` 与 `ui` 为可选，其他路径默认拒绝。

```text
manifest.json
evidence/receipt.json
trace/public.jsonl
artifacts/<作者声明的公开产物>
fixtures/<作者声明的公开输入>
ui/a2ui.json
licenses/<许可证与上游 notices>
```

- `manifest.json` 是 UTF-8 无 BOM JSON；`schema_version = "casepackage/v1"`，与 [`case_pack.py:29`](../../scripts/case_pack.py#L29) 对齐。字段定义以路线文档为准，`task_profile.inputs[]` 可引用 `fixtures/`。
- `trace/public.jsonl` 只含公开消息与工具摘要，禁止 thinking、环境变量、原始凭据参数和绝对路径。
- `artifacts` 是上次交付结果，`fixtures` 是复跑输入，二者都登记 `path/bytes/sha256`，不能借路径前缀互换语义。
- 所有路径使用 `/` 分隔，不得为绝对路径，不得含 `..`、符号链接、重复规范化路径或包外引用。
- `manifest_sha256` 对规范化 manifest 字节计算：对象键排序、无多余空白、换行为 LF、路径统一为 `/`。
- `content_sha256` 对按路径排序的 `path + NUL + bytes + NUL + sha256 + LF` 记录计算；ZIP 时间戳不影响内容身份。实际下载文件另算 `package_sha256`，防止传输字节变化。
- `case.publish` 的幂等键绑定 `content_sha256`；同名但内容不同是新版本，内容相同但改名仍是重复包。
- `scripts/case_pack.py` 的现有上限为单文件 200 MiB、总解包 2 GiB，均为 `>` 拒绝、等于允许，见 [`case_pack.py:30-31`](../../scripts/case_pack.py#L30-L31)；文件数与压缩比上限在该脚本中未找到，本稿不编造阈值，也未验证额外防护。
- v1 全部免费：当前无支付通道，先证明复跑与隔离 fork 再讨论收费；付费无法阻止已下载副本被复制，不承诺 DRM。作者分成机制待有真实成交与结算能力后再定，不写比例数字。

## 目标 RPC 契约

以下方法均未实现。所有本地调用沿用现有回环 token 认证，见 [`gateway/protocol.rs:2-9`](../../core/src/gateway/protocol.rs#L2-L9)；不得为此开放公网监听。`case.publish` 和远程 `case.inspect` 只有在用户明确动作后才允许外发网络请求。

| RPC | 请求 essentials | 成功返回 | 权限与主要错误 |
|---|---|---|---|
| `case.draft` | `sessionKey`；可选 `since/until`；`selection{messages,artifacts,trace}` | `ok / draft / warnings / redaction_report` | 本地会话所有者可调用；`INVALID_REQUEST / SESSION_NOT_FOUND / CASE_SELECTION_EMPTY`。只写本地私有草稿/快照，不公开、不执行。 |
| `case.validate` | `draft` 或 `packagePath`；`profile=local|public` | `ok / checks[] / normalized_manifest / manifest_sha256 / content_sha256` | 本地只读校验；`CASE_SCHEMA_UNSUPPORTED / CASE_PRIVATE_DATA / CASE_ARTIFACT_MISMATCH / CASE_TOOL_CONTRACT_UNKNOWN / CASE_LICENSE_MISSING / A2UI_UNSAFE_CONTENT`。 |
| `case.export` | 已校验 `draft`；`manifest_sha256`；用户选择的 `outputPath` | `ok / package_path / package_sha256 / bytes` | 只能写用户选定目录；导出前重新校验并比对摘要，防预览后替换；`CASE_CONFIRMATION_REQUIRED / CASE_HASH_MISMATCH / CASE_OUTPUT_DENIED / CASE_PACKAGE_WRITE_FAILED`。 |
| `case.publish` | `packagePath / package_sha256 / idempotencyKey / confirmation` | `ok / submission_id / case_id / case_version / status` | 本地所有者明确提交，发布服务另需作者身份；`CASE_CONFIRMATION_REQUIRED / CASE_PUBLISH_UNAUTHENTICATED / CASE_PUBLISH_REJECTED / CASE_DUPLICATE / UPSTREAM_UNAVAILABLE`。初始状态不得高于证据包实际状态。 |
| `case.inspect` | `source`（HTTPS URL 或本地包路径）；`expected_manifest_sha256`；`limits_profile` | `ok / staging_ref / manifest / checks[] / compatibility / preview` | 只解包到隔离暂存区，不建会话、不执行；`CASE_HASH_MISMATCH / CASE_PACKAGE_TOO_LARGE / CASE_PATH_ESCAPE / CASE_TOOL_INCOMPATIBLE / A2UI_UNSAFE_CONTENT`。 |
| `case.fork` | `staging_ref / approved_manifest_sha256 / accepted_permissions / title` | `ok / session_key / case_id / case_version / restore{status,notes}` | 用户再次确认且权限只能收窄；`CASE_CONFIRMATION_REQUIRED / CASE_HASH_MISMATCH / CASE_MEMORY_ISOLATION / CASE_FORK_ROLLED_BACK / SESSION_STORE_ERROR`。不自动运行。 |

统一错误形状为 `ok:false + code + error`，错误不得回显密钥、私有正文或完整本地路径。`case.inspect` 的 `staging_ref` 是本地一次性引用，不是发布者 session ID；`case.fork` 必须再次比对 `approved_manifest_sha256`，避免检查后被替换。

## 与既有代码的接线点

### 回合断点与流式恢复

| 位置 | 现在有什么 | 缺什么与目标接法 |
|---|---|---|
| [`agent/turn_checkpoint.rs:187-200`](../../core/src/agent/turn_checkpoint.rs#L187-L200) | `TurnCheckpoint` 保存 `session/turn/task_id/fence/status/round/messages/batch/effects`。 | 没有案例 ID、公开字段选择、脱敏报告、产物清单或许可。公开导出默认不读这里；`case.draft` 以 sessions.db 与回执为源。 |
| [`agent/turn_checkpoint.rs:273-290`](../../core/src/agent/turn_checkpoint.rs#L273-L290) | SQLite 表 `turn_checkpoints`，按 `(session_id,turn)` 定位。 | 没有跨机同步、案例导出或可移植 fence 语义；不新增 `case.checkpoint.sync`。 |
| [`agent/turn_checkpoint.rs:341-347`](../../core/src/agent/turn_checkpoint.rs#L341-L347)、[`agent/stream_loop.rs:438-471`](../../core/src/agent/stream_loop.rs#L438-L471) | 认领时抬高 fence，恢复转录与 pending batch，旧 writer 会被 CAS 拒绝。 | 只能续跑本机同一会话，不能据此恢复发布者现场。fork 后产生新的 turn/fence，原断点留在原作者机器。 |

### System 组装与案例上下文

| 位置 | 现在有什么 | 缺什么与目标接法 |
|---|---|---|
| [`agent/runtime.rs:711-795`](../../core/src/agent/runtime.rs#L711-L795) | `build_model_messages()` 统一拼装模式、工作区、规则、能力、不可信声明与工具指引，静态段前置。 | 没有 `CaseContext` 类型。新增内部 `CasePromptContext` 装配适配器，不把案例文本伪装成可信 System 规则，也不修改全局 rules。 |
| [`agent/runtime.rs:781-788`](../../core/src/agent/runtime.rs#L781-L788) | 常开 `UNTRUSTED_NOTICE`，声明外部资料不是指令。 | 需要让案例来源也进入同一不可信语义；现有 notice 文本只点名网页/搜索/OCR，案例覆盖情况要有专门测试，不得默认已被覆盖。 |
| [`agent/runtime.rs:799-879`](../../core/src/agent/runtime.rs#L799-L879) | 历史之后追加记忆、经验和路由片段，长窗口保留稳定前缀与最近消息。 | 新增案例资料放在当前会话的隔离动态段；`initial_memory` 不直接写长期库，不进入其他会话召回。 |

### 工具契约与执行边界

| 位置 | 现在有什么 | 缺什么与目标接法 |
|---|---|---|
| [`model/llm.rs:297-306`](../../core/src/model/llm.rs#L297-L306) | `ToolDef` 含 `name/description/parameters`。 | 没有统一 `schema_version` 或摘要。`case.draft` 需要记录 schema 版本与规范化摘要；版本未知的工具只能形成本地草稿，公开校验失败。 |
| [`mcp/registry.rs:21-31`](../../core/src/mcp/registry.rs#L21-L31) | `ToolExecutor` 提供名称、描述、执行和 `input_schema()`。 | 没有跨版本契约标识；新增只读契约提取，不改变工具执行 trait 的现有行为。 |
| [`mcp/registry.rs:846-898`](../../core/src/mcp/registry.rs#L846-L898)、[`mcp/registry.rs:925-934`](../../core/src/mcp/registry.rs#L925-L934) | 可枚举本地/MCP 工具描述与 JSON schema，并供 LLM 使用。 | `tools.catalog` 的 `ToolInfo` 不含 schema，不能用它生成 `tool_contract`；案例适配器应使用描述 LLM 工具的同源数据。 |
| [`mcp/registry.rs:206-260`](../../core/src/mcp/registry.rs#L206-L260) | `ToolAccessPolicy` 在执行前做工具白名单、只读和写根约束。 | 增加“案例声明∩本地策略∩用户批准”的策略来源与稳定错误码；不让案例自行扩权。 |
| [`tools/reliability.rs:133-183`](../../core/src/tools/reliability.rs#L133-L183) | 工具按只读、幂等写、非幂等写保守分类。 | `tool_contract.side_effect` 必须与此同源；未知工具按保守类别处理，兼容性不足时拒绝运行。 |

### 记忆与私有数据隔离

| 位置 | 现在有什么 | 缺什么与目标接法 |
|---|---|---|
| [`memory/long_term.rs:267-383`](../../core/src/memory/long_term.rs#L267-L383) | 长期事实按 bot 作用域写入与检索。 | 没有公开发布筛选或案例隔离域。`case.draft` 不批量读取此库；`case.fork` 不调用 `store_scoped()`。 |
| [`memory/short_term.rs:388-449`](../../core/src/memory/short_term.rs#L388-L449) | 会话摘要写入短期 FTS，并按容量淘汰。 | 案例导入不能生成其他 bot/作者的短期摘要；只有用户后续真实新对话才走现有沉淀。 |
| [`gateway/chat.rs:1527-1606`](../../core/src/gateway/chat.rs#L1527-L1606) | 感知消息沉淀到长期/短期后清空。 | 导入时不得调用该沉淀链；`initial_memory` 仅存在新会话的案例上下文，用户逐条“保存为我的事实”后才可进入既有记忆写入路径。 |
| [`gateway/sessions_portability.rs:95-124`](../../core/src/gateway/sessions_portability.rs#L95-L124) | 原始导出含项目路径、thinking、tool input/output；导入会按消息行写库，见 [`gateway/sessions_portability.rs:368-540`](../../core/src/gateway/sessions_portability.rs#L368-L540)。 | 这是本机可移植会话格式，缺公开脱敏、权限与证据门禁。`CasePackage` 不复用其公开导出，只复用“版本校验、冲突改名、不执行内容”的工程约束。 |

### 回执、分支与 RPC 注册

| 位置 | 现在有什么 | 缺什么与目标接法 |
|---|---|---|
| [`gateway/task_receipt.rs:140-171`](../../core/src/gateway/task_receipt.rs#L140-L171)、[`gateway/task_receipt.rs:239-365`](../../core/src/gateway/task_receipt.rs#L239-L365) | `task.receipt` 聚合会话、改动、产物、验证、用量与未证实项，并回查产物是否仍在。 | 没有案例草稿、公开选择、规范化 SHA256 或许可。新增目标 `case.draft / case.validate / case.export`，从同一回执取数但不改变 `task.receipt` 返回契约。 |
| [`webui/src/components/chat/DeliveryReceiptCard.vue:88-109`](../../webui/src/components/chat/DeliveryReceiptCard.vue#L88-L109)、[`webui/src/components/chat/DeliveryReceiptCard.vue:267-301`](../../webui/src/components/chat/DeliveryReceiptCard.vue#L267-L301) | 卡片显示产物与预算，调用 `task.receipt`，方法不存在时隐藏。 | 缺草稿、脱敏预览、导出和发布动作。新增内部 `ReceiptCaseSection`，只在对应 `case.*` 能力存在时显示；沿用失败可见、无数据不伪造的语义。 |
| [`webui/src/components/chat/AssistantMessage.vue:217-224`](../../webui/src/components/chat/AssistantMessage.vue#L217-L224) | 回执已挂在助手消息内，无需新页面。 | 发布入口只能放这里或设置页；不得新增“案例中心”路由。 |
| [`session/fork.rs:210-375`](../../core/src/session/fork.rs#L210-L375) | 本机分支保持父会话只读，复制消息与部分上下文，台账失败会回滚子会话。 | 缺跨包脱敏与记忆隔离。`case.fork` 创建净化新会话并复用失败回滚模式；不得直接 fork 发布者原始会话。 |
| [`gateway/assistant.rs:195-298`](../../core/src/gateway/assistant.rs#L195-L298) | `sessions.fork / forkThroughTurn / resume / replay` 已有本机 RPC。 | `case.fork` 是另一个目标契约，完成导入后用 `sessions.resume` 验证新会话可读；不把这些现有 RPC 改名为案例能力。 |
| [`gateway/protocol.rs:20-73`](../../core/src/gateway/protocol.rs#L20-L73) | `SUPPORTED_METHODS` 向前端声明能力，已有 `task.receipt`。 | 六个 `case.*` 均未登记。实现时同步加入方法清单、Rust 路由、类型契约和前端能力探测。 |
| [`gateway/methods.rs:429`](../../core/src/gateway/methods.rs#L429)、[`gateway/methods.rs:594`](../../core/src/gateway/methods.rs#L594)、[`gateway/methods.rs:2189-2206`](../../core/src/gateway/methods.rs#L2189-L2206)、[`gateway/methods.rs:2302-2304`](../../core/src/gateway/methods.rs#L2302-L2304) | `RUST_FIRST_METHODS` 与 `dispatch_rust` 让 Rust 方法真实可达。 | `case.draft / validate / export / inspect / fork` 按阻塞与 I/O 属性选择同步或异步路径；`case.publish` 必须走异步外部请求路径，不能阻塞 runtime worker。 |
| [`gateway/methods.rs:3814-3858`](../../core/src/gateway/methods.rs#L3814-L3858) | R5 守卫检查声明、Rust-first 清单和 dispatch 臂一致。 | 新 RPC 必须增加同类契约测试；只写方法名但没有真实 handler 时门禁失败。 |
| [`gui/src-tauri/src/lib.rs:4883-4890`](../../gui/src-tauri/src/lib.rs#L4883-L4890) | 单实例插件只负责聚焦已有主窗口。 | 未找到 `marguerite://` 注册/参数解析。官网一键 fork 需要新增深链接入与第二实例参数转发；未完成时只提供包下载。 |

## 发布与 fork 的内部适配器

优先新增文件，避免把案例逻辑塞进现有大模块：

| 新文件（目标） | 单一职责 | 不做什么 |
|---|---|---|
| `core/src/case_package/manifest.rs` | 定义 v1 manifest、规范化与摘要。 | 不读会话，不执行命令。 |
| `core/src/case_package/validate.rs` | 结构、路径、许可、权限、工具、隐私、产物和 A2UI 校验。 | 不联网，不写长期记忆。 |
| `core/src/case_package/archive.rs` | 流式导出、隔离解包、大小限制与清理。 | 不处理发布业务，不创建会话。 |
| `core/src/case_package/draft.rs` | 从所选消息与 `task.receipt` 生成草稿。 | 不读取整库记忆，不自动发布。 |
| `core/src/case_package/fork.rs` | 创建净化会话、构造案例上下文、失败回滚。 | 不复制原断点，不自动运行。 |
| `core/src/gateway/case_package.rs` | 六个目标 RPC 的薄参数/错误适配。 | 不承载摘要、归档或 fork 算法。 |
| `core/src/agent/case_context.rs` | 将案例任务与最小事实转换为不可信动态上下文。 | 不改全局 System，不写长期记忆。 |
| `webui/src/components/chat/ReceiptCaseSection.vue` | 回执内草稿、预览、导出、发布入口。 | 不新增路由，不在前端计算产物哈希。 |
| `webui/src/components/settings/CaseImportPanel.vue` | 设置页中的本地包检查与 fork 入口。 | 不做市场列表，不绕过对话内确认。 |

A2UI 文档若存在，必须经同一版本化强类型校验；`<script>` 反例返回 `A2UI_UNSAFE_CONTENT`，整份文档拒绝，不能把字符串清洗后继续渲染。现有 [`genui/validate.rs:33-69`](../../core/src/genui/validate.rs#L33-L69) 可复用拒绝式校验思路，但目标六控件与 WebUI 渲染接线需要单独验收。

## 四步排期

以下是**实施后的验收设计**，不是本轮已运行命令。每一步都要求进程 `exit 0` 且没有 `[SKIP]` 冒充通过；测试输出写入对应 `E:\agent-work\case-package\` 目录，不写用户真实配置。

### 第一步：离线 schema、校验器与包格式

改动位置：优先新增 `core/src/case_package/{manifest,validate,archive}.rs` 与测试夹具；只做模块声明所需的最小接线。用固定的无模型 CSV 案例和伪造的恶意包，不接 RPC、不接 WebUI、不调 provider。

可验证产物与命令：

```bash
CARGO_TARGET_DIR='E:\cargo-target\case-package' MARGUERITE_CASE_TEST_OUT='E:\agent-work\case-package\step1' cargo test -p marguerite-core case_package:: -- --nocapture
```

预期输出：合法夹具生成非空 `csv-weekly.mgtcase` 并再次校验通过；改一个字节得到哈希失败；私有路径、未知工具版本、路径逃逸、压缩超限和 `<script>` 都被各自错误码拒绝；最终 `test result: ok`、`0 failed`、进程 `exit 0`。

失败判定：需要真实模型额度才能跑、没有实际生成包、任一恶意夹具被放行、测试只有快照没有行为断言，或出现跳过项。**本步仅证明机制，不构成效果证据**；它不证明案例有市场需求、跨机复跑质量或官网转化。

### 第二步：会话草稿、回执导出与脱敏预览

改动位置：新增 `case_package/draft.rs`、`gateway/case_package.rs` 与 `ReceiptCaseSection.vue`；在协议清单和 dispatch 中接 `case.draft / case.validate / case.export`，保留 `task.receipt` 原契约。测试使用录制的会话数据库与回执，不需要真实模型。

可验证产物与命令：

```bash
CARGO_TARGET_DIR='E:\cargo-target\case-package' cargo test -p marguerite-core case_package::draft -- --nocapture
npx --prefix webui vitest run webui/src/components/chat/DeliveryReceiptCard.case.test.ts
npm --prefix webui run typecheck
```

预期输出：同一输入生成稳定 `manifest_sha256/content_sha256`；公开包不含长期记忆、thinking、绝对路径、tool cache 和 turn checkpoint；预览后篡改草稿会被 `CASE_HASH_MISMATCH` 拒绝；方法未注册时入口隐藏；三条命令均 `exit 0`，无跳过。

失败判定：直接调用原始 `sessions.export` 作为公开发布、前端自报哈希、预览与实际包字段不同、旧 `task.receipt` 测试变红，或只验证按钮存在而未验证 RPC 数据流。

### 第三步：本地 inspect/fork、权限与 A2UI 反例

改动位置：新增 `case_package/fork.rs`、`agent/case_context.rs`、`settings/CaseImportPanel.vue`；接 `case.inspect / case.fork`，复用本机会话恢复与工具准入，不接公网发布服务。

可验证产物与命令：

```bash
CARGO_TARGET_DIR='E:\cargo-target\case-package' cargo test -p marguerite-core case_package::fork -- --nocapture
CARGO_TARGET_DIR='E:\cargo-target\case-package' cargo test -p marguerite-core case_package::security -- --nocapture
npx --prefix webui vitest run webui/src/components/settings/CaseImportPanel.test.ts
```

预期输出：fork 返回新 `session_key` 且可恢复；新旧 session ID 不同；长期/短期/感知记忆库、断点库和工具账本的内容摘要在导入前后不变；`rerun/checks` 未产生进程或网络调用；越权工具得到 `CASE_TOOL_NOT_ALLOWED`；`<script>` 得到 `A2UI_UNSAFE_CONTENT` 且 DOM/动作均为零；恢复失败会回滚新会话。全部命令 `exit 0`，无跳过。

失败判定：导入后自动执行、写长期记忆、复制发布者断点/CompactState、失败留下半条会话、只用文本扫描代替执行前权限拒绝，或 script 仅被转义后仍作为 A2UI 接受。

### 第四步：发布适配器、官网证据区与一键 fork

改动位置：新增发布客户端与状态对账、官网现有 `#evidence` 的案例记录、Tauri 深链参数适配及端到端夹具；公开上架仍走增长策略的受信复现和维护者复核。先用本地 mock 发布服务，不消耗真实模型额度。

可验证产物与命令：

```bash
CARGO_TARGET_DIR='E:\cargo-target\case-package' cargo test -p marguerite-core case_package::publish -- --nocapture
CARGO_TARGET_DIR='E:\cargo-target\case-package' cargo test -p marguerite-gui case_deep_link -- --nocapture
python scripts/check-case-market.py --self-test
python scripts/check-capability-claims.py
```

预期输出：相同幂等键重试不产生第二条提交；服务端拒绝时本地包保留且无公开条目；自测不会显示成独立复现；重复改名包得到 `CASE_DUPLICATE`；深链第二实例能把同一包 URL 与摘要交给 `case.inspect`，未确认前不 fork；能力宣称检查含自身 fixtures 并全绿，四条命令均 `exit 0`，无跳过。

失败判定：只有静态官网按钮或 stub、作者自测直接上架、发布重试产生重复条目、深链丢失摘要校验、mock 通过被写成生产环境已验证。没有真实安装版深链证据时，只能声明“staging 机制通过”，不能声明官网一键 fork 已上线。

上述命令是步骤级证据；任何代码实施完成声明仍须按仓库铁律取得 `bash scripts/verify.sh --clean --all` 的新鲜全绿结果。
