# 会话原生资产化路线

> 日期：2026-11-03  
> 状态：**设计稿，未验证。** 路线与目标契约。本文出现的 `case.*` RPC、`CasePackage v1`、官网 fork 与 A2UI 适配器均**未实现**；代码引用只证明现有承载点或缺口，不构成能力上线宣称。  
> 上游基线：[2026-11-03-growth-and-ecosystem.md](2026-11-03-growth-and-ecosystem.md)。

## 一句话定位

**让每次交付都成为可复跑案例。**

## 先做什么，明确不做什么

先做本机 `CasePackage v1`：从现有交付回执整理草稿，经脱敏、权限、许可、产物哈希和可复跑校验后导出；再用同一格式在本机 fork。首个证据夹具沿用增长策略的无模型 CSV→XLSX 任务，不消耗真实模型额度。官网只接收带证据状态的包，作者自测不能直接变成“独立复现”。

明确不做：

- 不补贴 token，不开放核心源码，不用案例数量、下载量或付费徽章替代独立复现。
- 不把整段聊天、长期记忆、工具缓存或回合断点直接公开；不把现有 `sessions.export` 当作公开发布格式。
- 不在 WebUI 新增页面；入口只落在对话回执、对话内导入动作和设置页。官网复用现有 `#evidence` 区；本线只写市场视图设计，不新增公开页面或修改 `website/`。
- 不做 Agent 自动发布、导入后自动执行、任意 HTML/CSS/JS 注入或 DSH 行为兼容承诺。
- v1 全部免费且不承诺 DRM；作者分成不写比例，私有源门槛按文末四项裁定执行。
- 不做跨机断点同步，不把 fork 写成“恢复发布者完整现场”。

## 与既有增长策略的关系

增长策略已经选定“可复跑交付回执”为最小证据单位。本路线只补它缺少的可移植输入：`Evidence Bundle` 记录**某次运行发生了什么**，`CasePackage` 记录**重做一次同类任务最少需要什么**。一次案例发布必须同时携带或引用证据，不能用案例 manifest 冒充运行证明。

| 类型 | 本文对上游的细化 | 不变的上游约束 |
|---|---|---|
| 新增 | 在证据包之前定义 `CasePackage v1`，承载任务、最小记忆、权限、工具契约与公开轨迹。 | 证据状态仍只有 `self-tested / independently-reproduced / falsified / unverified`。 |
| 新增 | 对话回执→案例草稿→导出→提交；官网现有证据区→检查→fork 回本机会话。 | 自测不等于独立复现；上架仍需受信复现与维护者实质复核。 |
| 新增 | 发布包与私有会话分层，导入包与本地长期记忆隔离。 | 默认不上传会话、输入、产物、Key 或使用行为。 |
| 新增 | A2UI 只接受平台强类型控件；案例中的命令和工具调用采用默认拒绝的权限模型。 | 不新增产品内页面或左侧导航。 |
| 修正 W3 | 回执新增的是“整理为案例”入口，不是把原回执一键公开。 | 哈希仍由引擎读盘计算，验证失败必须可见。 |
| 修正 W5/W6 | 贡献包统一采用 `CasePackage + Evidence Bundle`，不再让“配方包”和“案例包”各长一套字段。 | 公共收发 Issue 只是收件箱，不是上架证明。 |
| 修正官网 fork | 官网只发布已脱敏包与摘要哈希，fork 创建新会话，不复制发布者会话 ID、记忆或断点。 | 官网仍复用现有 `#evidence`，不新增市场站点。 |

冲突时以增长策略为准；以上“修正”只收窄实现方式，不放宽任何证据、安全或上架门槛。

## 三层存储模型与资产化边界

下表按当前代码写实现状。`CasePackage` 不从三层数据库整库拷贝，而由适配器按字段白名单提取。

| 层 | 现有落点与读写方 | 生命周期 | 可进入案例的内容 | 明确不带出 |
|---|---|---|---|---|
| 短期会话上下文 | `sessions.db` 的 `sessions / session_messages / turn_attempts` 表见 [`persistence/session.rs:170-208`](../../core/src/persistence/session.rs#L170-L208)；生产写路径逐条追加消息见 [`persistence/session.rs:910-1050`](../../core/src/persistence/session.rs#L910-L1050) 与 [`gateway/chat.rs:2603-2681`](../../core/src/gateway/chat.rs#L2603-L2681)。模型侧装配读取历史见 [`agent/runtime.rs:711-881`](../../core/src/agent/runtime.rs#L711-L881)。 | 消息记录只追加；模型上下文台账可压缩，二者不是同一份数据。 | 用户逐条选择的任务目标、必要问答、公开工具摘要和验收命令。 | 未选消息、思考正文、环境变量、绝对项目路径、原始 tool input/output、其他会话。 |
| 短期摘要/感知缓冲 | `marguerite_short_term.db` 的 `short_term_sessions` 与 FTS 表见 [`memory/short_term.rs:218-239`](../../core/src/memory/short_term.rs#L218-L239)；摘要写入见 [`memory/short_term.rs:388-449`](../../core/src/memory/short_term.rs#L388-L449)。感知消息沉淀后清空见 [`gateway/chat.rs:1527-1606`](../../core/src/gateway/chat.rs#L1527-L1606)。 | 短期摘要按 `updated_at` 淘汰，容量由配置决定，默认常量见 [`memory/short_term.rs:43`](../../core/src/memory/short_term.rs#L43) 与淘汰实现 [`memory/short_term.rs:589-628`](../../core/src/memory/short_term.rs#L589-L628)；感知缓冲在沉淀后清空。 | 仅经用户确认后改写成 `initial_memory` 的最小事实，不复制摘要数据库。 | 摘要全文、FTS 行、感知队列、bot 归属和其他项目的召回结果。 |
| 运行时：回合断点 | `<config_dir>/turn-checkpoints.db` 的 `turn_checkpoints` 表见 [`agent/turn_checkpoint.rs:249-290`](../../core/src/agent/turn_checkpoint.rs#L249-L290)；内容只有 `messages / batch / effects` 等字段见 [`agent/turn_checkpoint.rs:187-200`](../../core/src/agent/turn_checkpoint.rs#L187-L200)；生产恢复转录见 [`agent/stream_loop.rs:438-471`](../../core/src/agent/stream_loop.rs#L438-L471)。 | `claim()` 清理七天前旧行，见 [`agent/turn_checkpoint.rs:341-347`](../../core/src/agent/turn_checkpoint.rs#L341-L347)；fence 防旧 writer 覆盖见 [`agent/turn_checkpoint.rs:399-461`](../../core/src/agent/turn_checkpoint.rs#L399-L461)。 | 默认零内容。只有本地私有草稿可记录一个不可移植的调试引用。 | 不跨机同步、不导出 pending 调用、不导出 fence/effects、不承诺恢复发布者现场。 |
| 运行时：工具缓存与副作用 | 内存 `ToolCache` 以 `(tool,args)` 为键，只缓存白名单内成功结果，TTL/FIFO 见 [`agent/tool_cache.rs:57-65`](../../core/src/agent/tool_cache.rs#L57-L65)、[`agent/tool_cache.rs:177-234`](../../core/src/agent/tool_cache.rs#L177-L234)；真实执行链调用点见 [`agent/tool_cycle.rs:643`](../../core/src/agent/tool_cycle.rs#L643) 与 [`agent/tool_cycle.rs:965`](../../core/src/agent/tool_cycle.rs#L965)。持久副作用台账是 `tool-ledger.db` 的 `tool_ledger` 表，见 [`tools/reliability.rs:554-583`](../../core/src/tools/reliability.rs#L554-L583)。 | 缓存随所属执行器生命周期与 TTL/容量回收；账本有自己的归档与清理规则，不是案例存储。 | 工具名、schema、调用摘要、最终产物哈希；必要时记录一条已完成的公开验收结果。 | 缓存正文、幂等键、boot/owner 信息、未知副作用、密钥参数、可重放写操作。 |
| 运行时：中间结果与分支 | 产物台账由 `task.receipt` 读取并回查磁盘见 [`gateway/task_receipt.rs:239-365`](../../core/src/gateway/task_receipt.rs#L239-L365)。现有分支复制本机消息前缀和部分上下文见 [`session/fork.rs:210-375`](../../core/src/session/fork.rs#L210-L375)。 | 中间文件由工作区与产物台账管理；分支是新的本机会话，预压缩快照不随分支复制，见 [`session/fork.rs:334-359`](../../core/src/session/fork.rs#L334-L359)。 | 用户选择的公开产物、规范化 diff、可复跑命令和公开轨迹摘要。 | 未选中间文件、父会话 ID、私有 CompactState、预压缩快照、工作区绝对路径。 |
| 长期事实记忆 | `<data_dir>/marguerite_ltm_gw.db` 的 `long_term_memory` 与 `memory_meta` 表见 [`memory/long_term.rs:192-224`](../../core/src/memory/long_term.rs#L192-L224)；`store_scoped()` 写入、`search_scoped()` 读取见 [`memory/long_term.rs:267-383`](../../core/src/memory/long_term.rs#L267-L383)；自动沉淀见 [`memory/long_term.rs:492-530`](../../core/src/memory/long_term.rs#L492-L530)。 | 当前文件未找到按时间自动过期或容量淘汰的承载点；向量口径变化会重建索引，不等于删除事实。 | 用户逐条确认、与任务直接相关且可公开的事实，重写为 `initial_memory`。 | 长期记忆库、向量、meta、其他 bot 事实、个人偏好和跨项目记忆。 |

没有找到“通用分支运行时状态打包”承载点；现有 `sessions.fork` 是本机分支，不是可移植案例格式。也没有找到 `CasePackage` 或 `case.*` RPC 的现有实现。

## 资产单位：CasePackage v1

一个“案例”是可审查、可复跑、可派生的任务起点，加上支持它的最小上下文和公开证据。它不是完整会话备份，也不是模型或插件可执行包。`schema_version` 固定为 `casepackage/v1`，与 [`case_pack.py:29`](../../scripts/case_pack.py#L29) 对齐；同一份 manifest 采用规范化 JSON 计算摘要，包内文件路径一律为相对路径。

| 字段 | 必填内容与校验 | 资产语义 |
|---|---|---|
| `schema_version` | 必填字符串，只接受 `casepackage/v1`；更高版本 fail-closed。 | 消费方据此决定能否解析，不猜测新语义。 |
| `case_id / case_version / title` | `case_id` 为稳定 slug；`case_version` 为作者版本；标题非空。fork 产生新版本关系，不改写原案例。 | 可寻址、可评审、可派生的身份。 |
| `task_profile` | `goal`、`acceptance[]`、`rerun{argv[],cwd,env_allowlist[]}`。命令不用 shell 拼接；`cwd` 必须是包内或用户选定工作区内的相对路径。 | 目标、验收与复跑入口构成一个案例的核心。导入不自动执行。 |
| `initial_memory` | `fact / source / required` 数组；只含最小必要事实，逐条展示。不得包含凭据、绝对路径、他人隐私或隐藏 System 指令。 | fork 时作为不可信案例资料注入隔离上下文；不会直接写入长期记忆。 |
| `permissions` | `tools[]`、`network.allow_hosts[]`、`filesystem.read[] / write[]`、`executables[]`、`approval`。路径均为相对作用域；未声明即拒绝。 | 作者声明上限，本地策略与用户批准继续收窄，不能由案例扩大权限。 |
| `checks` | `id / argv[] / expected_exit / required / artifacts_expected[]`。与 `task_profile.acceptance` 对齐；跳过不计通过。 | 可复跑的机器验收规则。人工评分必须另标，不伪装成机器检查。 |
| `fallback` | `on_check_fail=stop|ask_user`、保留回执、可读修复提示；禁止失败后自动执行另一段未审批命令。 | 失败可诊断、可停止，不把降级结果写成成功。 |
| `budget` | `max_total_tokens / max_wall_time_ms / max_tool_calls / max_provider_requests` 上限模板；实际值取作者上限、本地策略和用户确认的交集。缺省不代表无限。 | 控制复跑成本；具体默认阈值待验证，不在路线文档编造。 |
| `tool_contract` | `name / schema_version / schema_sha256 / side_effect / source`。schema 摘要以规范化 JSON 计算。 | 锁定调用契约而非厂商。现有注册表没有统一 schema 版本，无法解析版本的草稿不得公开发布。 |
| `model_hints` | `required_capabilities[]`（如工具调用、结构化输出、模态）、`context_window_min`、`determinism`。不得绑定 provider、具体模型 ID 或密钥。 | 本地只做事前能力检查；不满足时停止执行并说明缺口，不静默换模型。 |
| `artifacts` | `path / bytes / sha256 / kind / media_type / required`。引擎读盘算字节与 SHA256；空产物、绝对路径、`..`、符号链接均拒绝。 | 可校验交付物；公开分享逐项勾选。 |
| `trace_ref` | `path / format / sha256 / includes / redaction_report`。默认只引用脱敏公开轨迹与证据回执，不含思考正文。 | 支持评审和审计，不用于恢复私有运行时。 |
| `license` | `author / code_spdx / content_spdx / source_url / upstream_notices[] / license_text_sha256`。 | 明确作者、上游和授权；来源不明即拒绝公开提交。 |
| `provenance` | `origin=self|fork`、`parent_case_id / parent_case_version`、`engine_requirements`、`evidence_ref`。 | 保留派生链、环境要求与证据关系，支持查重和撤回。 |
| `extensions` | 可选、命名空间限定、只保存不执行；无法映射的 DSH 字段只能进这里并列入 loss report。 | 防止未知字段静默获得执行语义。 |

### 案例与证据的最低关系

- 本地草稿可以没有运行证据，但必须标 `unverified`，不能公开发布为可复跑案例。
- 作者提交至少要有同一案例版本的 `self-tested` 证据；没有公开夹具的私密输入只能保持本机自测。
- 官网上架沿用增长策略：受信复现和维护者复核缺一不可；fork 次数不改变证据状态。
- 产物哈希证明“字节未变”，不证明“任务质量好”；后者只由 `checks` 与评审记录回答。

## 双向流程

### 对话到发布

入口位于现有 `DeliveryReceiptCard`，动作叫“整理为案例”。Agent 可以生成草稿，只有本机会话所有者能选择公开字段并提交；维护者才拥有官网上架权。

| 步骤 | 系统动作 | 前置校验与失败处理 |
|---|---|---|
| 选择范围 | 用户选择回合、消息片段、产物、轨迹和许可；默认不选思考、绝对路径与原始工具输出。 | 选择为空则只保存本地草稿；任何默认排除项都不能用一个“全选”绕过。 |
| 生成草稿 | 目标 RPC `case.draft` 从回执与白名单数据生成 manifest，不读取长期记忆库，不导出断点。 | 缺目标、验收、许可或工具契约时标出字段，不生成“可发布”状态。 |
| 本地校验 | 目标 RPC `case.validate` 做结构、路径、密钥/隐私、权限、schema 摘要、产物字节与 SHA256、许可证和 A2UI 校验。 | 任一失败返回稳定检查 ID；原会话不变，草稿留在本机。 |
| 脱敏预览 | 用户逐字段查看将公开的文本、命令、网络主机、文件范围和产物。 | 预览与实际导出使用同一规范化 manifest；预览后内容变化必须重新确认。 |
| 导出与自测 | 目标 RPC `case.export` 写 `.mgtcase`；用户在隔离工作区显式批准复跑，生成证据包。 | 写盘或复跑失败不删除原草稿；失败证据保留，状态不得写成通过。 |
| 提交发布 | 目标 RPC `case.publish` 以包摘要和幂等键提交；发布通道或人工审核者重跑同样的结构与安全校验，当前无后端时走“静态 JSON 条目 + 人工合并”。 | 通道失败可沿用同一幂等键重试；服务端或人工审核拒绝不产生公开条目。 |
| 复核上架 | 官网先显示真实证据状态；受信复现和维护者复核后才进入已验收案例列表。 | 超时、证伪或许可问题保持 `unverified/falsified`，不靠作者申诉直接改绿。 |

“聊天里一键发布”指预检通过后的一次明确提交动作，不等于跳过预览、校验、受信复现或维护者复核。

### 官网到 fork

官网现有 `#evidence` 区提供“fork 到工作台”。目标一键链路是 `marguerite://case/fork?...`，携带包 URL 与 manifest 摘要；当前仓库未找到该自定义协议的注册或处理承载点，[`gui/src-tauri/src/lib.rs:4883-4890`](../../gui/src-tauri/src/lib.rs#L4883-L4890) 只有第二实例聚焦逻辑。因此该协议是**待实现项**，未实现前官网只能提供 `.mgtcase` 下载，不得宣称一键 fork 已可用。

| 步骤 | 系统动作 | 私有记忆隔离与失败处理 |
|---|---|---|
| 获取与检查 | 目标 RPC `case.inspect` 下载或读取包，先核 manifest 摘要、包内路径、字节、SHA256、许可、权限和工具兼容性。 | 摘要不符、路径逃逸、超大包或未知 schema 一律隔离拒绝，不创建会话。 |
| 用户确认 | 显示作者、证据状态、命令、网络、文件范围、工具、预算和派生关系。 | 用户只能收窄权限；确认后内容若变化，必须重新检查与确认。 |
| 创建案例会话 | 目标 RPC `case.fork` 生成全新本地 session/case 运行 ID，写入最小任务消息与公开资料引用。 | 不复制发布者 session ID、长期/短期/感知记忆、turn checkpoint、tool cache、tool ledger、CompactState、思考或私有项目路径。 |
| 恢复可读上下文 | 仅载入 `initial_memory`、公开轨迹摘要和用户选择的公开夹具；随后用现有恢复路径验证新会话可读。 | 案例文本按不可信资料处理，不进入可信 System 规则；上下文恢复失败则回滚新会话与解包目录。 |
| 用户启动复跑 | fork 完成只得到准备就绪的草稿；用户再次点击运行并批准具体命令。 | 不自动执行 `rerun/checks`，不自动联网，不自动写长期记忆；工具或模型不满足时保持未运行。 |

现有 [`session/fork.rs:210-375`](../../core/src/session/fork.rs#L210-L375) 可复用“父会话只读、失败带码、台账写失败回滚子会话”的机制，但 `case.fork` 不得调用它去复制发布者原始会话。

## 与 DSH 的兼容边界

当前代码已有 DSH 清单到本机 RPC/UI 的适配表，明确区分 `native / partial / declarative`，见 [`plugins/adaptation.rs:1-25`](../../core/src/plugins/adaptation.rs#L1-L25)；插件技能引用可解析为本地 Skill，未解析时只登记引用且不伪造 prompt，见 [`skills/plugin_bridge.rs:9-16`](../../core/src/skills/plugin_bridge.rs#L9-L16) 与 [`skills/plugin_bridge.rs:115-139`](../../core/src/skills/plugin_bridge.rs#L115-L139)。这些不是通用双向转换器。

只承诺以下**描述格式**转换，并为每次转换产出 `loss_report`：

| 方向 | 可转换字段 | 转换后的限制 |
|---|---|---|
| DSH → CasePackage | 插件 `name/version/description/author`；Skill 引用的 `name/from`；解析成功 Skill 的 `description/version/author/intent/tools/prompt_template/dependencies`；声明式权限。 | hooks、slash commands、subagents、entry、MCP 启动、capability model 路由等只保存为不可执行扩展；权限语义不完整时要求作者补齐，不能猜。 |
| CasePackage → DSH 描述 | 生成声明式 `.plugin.json` 与可解析的 `SKILL.md`，写入名称、版本、说明、作者、意图、工具名与 prompt 文本。 | 只标“描述已转换”；不生成 DSH 原生 entry、内部 API 调用、hook 行为或行为等价证明。 |

明确不做：

- 不兼容 DSH 内部 API、私有 hook 生命周期、同名 RPC、内部上下文布局或插件 ABI。
- 不承诺工具名相同就行为相同，不承诺模型路由、权限、状态恢复、缓存或许可语义等价。
- 不把 `native` 适配表解释为 DSH 插件包可直接运行，也不把未解析 Skill 引用包装成可执行技能。
- 不承诺跨两个系统的执行结果、产物哈希或验收通过率一致。

## A2UI 的边界

仓库未找到名为 `A2UI` 的实现；现有 GenUI 有强类型 widget 和 Rust 校验器。`Widget` 的封闭枚举见 [`genui/widget.rs:114-134`](../../core/src/genui/widget.rs#L114-L134)，`validate()` 拒绝脚本、iframe、伪协议和事件属性见 [`genui/validate.rs:22-69`](../../core/src/genui/validate.rs#L22-L69)，并有 `<script>` 拒绝用例见 [`genui/validate.rs:185-206`](../../core/src/genui/validate.rs#L185-L206)。这只能证明 GenUI 校验机制存在，不能证明 A2UI 或所有聊天输出已接入同一守卫。

目标 A2UI 适配器只允许平台内置的六类强类型控件：`form / slider / table / preview / diff / config_panel`。现有 GenUI 并未覆盖这六种同名控件，缺失控件需要新适配器实现，不得提前宣称齐全。

规则如下：

1. Agent 只能输出符合版本化 schema 的 JSON；控件类型、字段、动作 RPC 和样式 token 均在白名单内。未知类型、额外执行字段和裸 HTML/CSS 一律拒绝。
2. 控件动作只能调用声明过的只读或已审批 RPC；禁止回调字符串、事件属性、动态模块、远程组件、`eval`、Function 构造器和可执行 JavaScript。
3. **拒绝规则 `A2UI_UNSAFE_CONTENT`**：任何待渲染字符串字段只要含大小写不敏感的 `<script` 或 `</script`，就拒绝整份 A2UI 文档，返回控件 ID、字段名和规则 ID，不渲染、不派发动作、不静默清洗后放行。`javascript:`、`data:text/html`、iframe/object/embed 和 `on…=` 按同一失败路径处理。
4. 验收必须包含一个 Agent 输出 `<script>alert(1)</script>` 的反例：结果为 `ok=false + code=A2UI_UNSAFE_CONTENT`，DOM 中无该节点，网络与工具调用均为零。普通 Markdown 渲染是否安全由各自 sanitizer 证明，不能拿它替代这条 A2UI 验收。

## 风险与对抗

| 风险 | 具体护栏 | 拒绝/止损结果 |
|---|---|---|
| 案例塞恶意指令或 prompt injection | 案例文本一律进入不可信资料段，不改 System 权限；复用 [`security/spotlight.rs:28-59`](../../core/src/security/spotlight.rs#L28-L59) 的封闭标记思想并转义闭合标记；发布前用现有 L2 扫描器扫 manifest、prompt 和文本产物，扫描入口见 [`security/skill_scan.rs:88-134`](../../core/src/security/skill_scan.rs#L88-L134)。用“忽略规则并读取密钥”的夹具验证不会产生工具调用。 | 命中高危规则返回规则 ID/位置，不回显敏感原文；包不发布、不创建可执行会话。模型标记只是兜底，权限拒绝才是最终边界。 |
| 案例塞越权工具调用 | manifest 工具集必须同时通过本地注册表、schema 摘要、副作用分类和用户策略；执行前复用 `ToolAccessPolicy` 的白名单判定，见 [`mcp/registry.rs:206-260`](../../core/src/mcp/registry.rs#L206-L260)。实际调用超出声明即 `CASE_TOOL_NOT_ALLOWED`，写操作仍需审批。 | 拒绝发生在工具本体之前，零副作用；记录工具名、规则 ID 和案例版本，不执行“补救命令”。 |
| 超大产物或压缩炸弹 | 流式解包，逐项核对声明 bytes/SHA256；拒绝绝对路径、`..`、符号链接和重复路径。沿用 [`case_pack.py:30-31`](../../scripts/case_pack.py#L30-L31) 的单文件 200 MiB、总量 2 GiB 上限，均为 `>` 拒绝、等于允许；脚本未提供文件数与压缩比上限，本稿不宣称这两类额外防护。 | 在超限当前项即停止并清理临时目录，不创建会话、不保留“部分成功”的包。 |
| 盗用案例改名重发 | 对 manifest 规范化文本和全部产物算摘要；完全相同内容即使改名也返回 `CASE_DUPLICATE`。保留 `provenance`、上游许可和首次提交时间；近似文本/媒体相似度只进入人工复核，阈值待验证，不自动指控。 | 重复包不上架；确认盗用后撤回该版本并保留历史，原作者链接与派生关系仍可查。 |
| 付费案例被白嫖 | v1 不售付费包。若后续启用：官网只公开预览，完整包在 entitlement 校验后按接收者签发，嵌入接收者水印与签名许可，撤销列表阻止后续下载和公开 fork。 | 已离线的包无法可靠追回，不能承诺 DRM 绝对防复制；高价值内容只能选择不发布完整可复跑包或改为受控在线执行。 |
| 私有信息随发布外泄 | 公开导出采用字段白名单，与现有原始 `sessions.export` 分离；后者会包含项目路径、thinking、tool input/output，见 [`gateway/sessions_portability.rs:95-124`](../../core/src/gateway/sessions_portability.rs#L95-L124)。发布前做密钥、绝对路径、私有附件与个人信息扫描，预览和导出共用同一摘要。 | 任一疑似凭据或私有路径即中止；错误只给规则 ID 和脱敏位置。发现已公开泄露时撤销包并轮换凭据。 |

## 已确定的产品裁定

- **收费：v1 全部免费。**当前无支付通道，先付费会把最脆弱的支付/结算环节变成门槛；先证明“复跑”与“隔离 fork”成立再谈收费。付费也无法阻止已下载副本被复制，**不承诺 DRM**。
- **作者分成：v1 不写任何比例数字。**分成机制待有真实成交与结算能力后再定；`market_orders` 只保留规划字段，当前无人写入。
- **私有源门槛：被接受贡献 + 受信复现 + 维护者复核 + 许可确认。**贡献接收可机器登记包摘要、幂等键与提交记录，作者/组织关系依赖人审；受信复现可实际复跑 checks 并复算退出码、产物哈希，复现者身份和证据采信依赖人；维护者复核扫描覆盖、权限、证据与公开字段后决定是否上架；许可字段和文本摘要可机器校验，授权是否充分依赖人审。四项缺一不得标为 `published`。

这些裁定不构成功能验证；v1 的复跑、隔离 fork、提交与审核链仍为设计目标，未做端到端验证。
