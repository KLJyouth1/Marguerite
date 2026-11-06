# Marguerite Harness 内核插件接口规范（`marguerite.harness/v1`）

> 文档状态：**接口设计 + 离线校验器 + 可独立运行的 stub；不是内核加载器发布公告**。
>
> **Marguerite 内核不开源。本规范只承诺插件 / Skill 的“描述与清单层面可与 DSH 双向转换”这一设计目标；不承诺内部 API 兼容，不承诺 Cordis 服务兼容，不承诺任意 JS / React / Node 代码可运行，也不承诺行为等价。**
>
> **当前第三方可以按本规范编写并用校验器检查 manifest，也可以单独运行 stub；当前内核不能加载本文的新 `plugin.json` / `entry` 协议。现有 DSH 二创清单解析与 MCP 入口是另一套格式，不能混写为“本规范已可用”。**

## 0. 第三方先读

- 每个插件必须显式声明能力，并由用户授权；空 `capabilities` 表示零权限，是合法且推荐的默认值。
- 文件写入、网络、外部命令、模型调用、长期记忆写入均无隐式权限；运行时每次调用仍须由内核 broker 再检查授权。
- UI 只允许 `form`、`slider`、`table`、`preview`、`diff`、`config_panel` 六类内置控件。插件与 Agent 不得注入 HTML、JS、CSS、前端模块或内联事件处理器。
- 插件只上报用量，不定价、不修改计费状态，不携带商业活动规则。
- 校验器只证明“清单符合本文的静态规则”，不证明插件安全、签名可信、行为正确或内核能够加载。

最小检查：

```bash
python scripts/validate_plugin_manifest.py examples/plugins/stub-hello/plugin.json
python scripts/validate_plugin_manifest.py --self-test
python examples/plugins/stub-hello/echo.py --call "hello"
```

## 1. 包布局与清单

一个 v1 包至少包含：

```text
my-plugin/
├── plugin.json
└── entry.py                 # runtime=python3 时；名称由作者决定
```

`plugin.json` 必须是 UTF-8、无 BOM、无注释的 JSON object。未知顶层字段一律拒绝，避免把拼错的权限字段当成“未声明”。DSH 字段必须先经显式转换，不能直接混入本格式。

### 1.1 顶层 schema

| 字段 | 类型 / 必填 | 规则 |
|---|---|---|
| `schema_version` | string，必填 | 固定为 `marguerite.harness/v1`。 |
| `id` | string，必填 | 3–64 字符；小写字母开头，只含小写字母、数字、`-`；全局唯一。 |
| `version` | string，必填 | 严格 SemVer：`MAJOR.MINOR.PATCH`，可带预发布与构建元数据；`1.0` 非法。 |
| `kind` | string，必填 | `tool`、`skill`、`provider`、`sandbox`、`memory`、`ui`、`interceptor`、`metering` 之一。 |
| `description` | string，可选 | 面向用户的纯文本；不得当作 HTML 渲染。 |
| `entry` | object，必填 | `{ "runtime": "python3" \| "executable", "path": "relative/file" }`；见 §2。 |
| `capabilities` | array，必填、可为空 | 逐项能力对象；禁止字符串 `"*"`、对象类型 `"*"` 与省略字段代替声明。 |
| `permissions_required` | string array，必填、可为空 | 必须与 `capabilities[].type` 去重后的集合完全相等；用于生成逐项授权页。 |
| `min_kernel_version` | string，必填 | 裸 SemVer，含该版本；不得写 `*`、`latest`、比较符或版本范围。 |
| `license` | string，必填 | 非空 SPDX 表达式；校验器只检查非空，不冒充许可证兼容性审查。 |
| `author` | string，必填 | 非空作者或组织名。 |
| `signature` | null 或 object，必填 | `null` 表示未签名；对象格式见 §11。 |
| `tools` | array，可选 | 工具契约；`kind=tool` 时至少一项，见 §4。 |
| `skills` | array，可选 | 技能契约；`kind=skill` 时至少一项，见 §4。 |
| `provider` | object，可选 | `kind=provider` 时必填，见 §5。 |
| `sandbox` | object，可选 | `kind=sandbox` 时必填，见 §6。 |
| `memory` | object，可选 | `kind=memory` 时必填，见 §6。 |
| `ui` | object，可选 | `kind=ui` 时必填，见 §7。 |
| `interceptor` | object，可选 | `kind=interceptor` 时必填，见 §8。 |
| `metering` | object，可选 | `kind=metering` 时必填，见 §9。 |

### 1.2 能力对象

`capabilities` 的每一项必须有唯一 `type`。`permissions_required` 重复引用同一类型不会改变权限，也不得以多次声明扩大范围。

| `type` | 额外必填字段 | 范围规则 |
|---|---|---|
| `fs.read` / `fs.write` | `paths: string[]` | 非空；只允许 `workspace/`、`plugin-data/`、`session/` 下的相对前缀，例如 `workspace/**`。拒绝盘根、所有绝对路径、UNC、`..`、反斜杠、空路径与除末尾 `/**` 外的通配符。 |
| `net.http` | `domains: string[]` | 非空显式主机白名单；只允许 HTTPS。不得含 scheme、端口、路径、`userinfo` 或任何 `*`。 |
| `process.exec` | `commands: object[]` | 非空；每项为 `{ "executable": "git", "argv_prefix": ["status"] }`。可执行名不得含路径分隔符；内核直接 spawn，不经过 shell。 |
| `model.invoke` | `models: string[]` | 非空 `provider/model` 列表；只允许引用内核已登记的模型，不允许在调用时临时换模型。 |
| `memory.read` / `memory.write` | `layers: string[]` | 非空子集：`session`、`runtime`、`long_term`。 |
| `ui.render` | 无 | 仍受 §8 的控件白名单约束，不代表可执行前端代码。 |
| `events.publish` / `events.subscribe` | `topics: string[]` | 非空显式主题列表；禁止 `*` 与 `**`。 |
| `metering.report` | `metrics: string[]` | 非空子集：`input_tokens`、`output_tokens`、`duration_ms`、`calls`。 |

授权页必须展示插件 id、版本、每项能力及完整范围。用户拒绝任一项时，插件保持未启用；不允许“拒绝写盘但仍允许写盘”的降级启用。

## 2. `entry` 与进程协议

v1 只定义两种运行时标签；标签存在不代表当前内核已有对应 supervisor：

| `entry.runtime` | `entry.path` | 启动方式 |
|---|---|---|
| `python3` | 包内 `.py` 文件 | 由内核解析可信的 Python 3 解释器，脚本路径作为单独 argv；不得经 shell。 |
| `executable` | 包内可执行文件 | 直接 spawn；Windows 与 Unix 的可执行性由安装器检查。 |

两种情况都必须满足：相对路径、规范化后仍在包目录内、目标为普通文件、禁止符号链接逃逸、禁止 `..`。校验器检查相对路径、扩展名与文件存在性；符号链接和 OS 可执行位属于安装器职责，**该校验器未检查这两项**。

进程协议定为单行 JSON-RPC 2.0 over stdin/stdout：

- 一帧一行、UTF-8；日志只写 stderr；响应 `id` 必须与请求一致。
- 工具调用：`method="tools/call"`，`params={"name":"stub.echo","arguments":{"text":"hello"}}`。
- 工具结果：`result={"ok":true,"data":...}`；`data` 必须匹配该工具的 `returns` schema。
- 调用错误：JSON-RPC `error`，`data.code` 使用稳定机器码，`data.retryable` 为 boolean；不得把错误文本当机器码。
- 内核负责超时、进程回收、输出字节上限和取消；插件不得自行扩大这些限制。

## 3. 生命周期钩子

生命周期方法与工具调用共用进程通道。`params` 的公共字段：

```json
{
  "plugin_id": "stub-hello",
  "plugin_version": "0.1.0",
  "plugin_dir": "由内核给出的绝对包目录",
  "grants": [],
  "previous_version": null,
  "purge": false
}
```

成功返回：

```json
{
  "ok": true,
  "state": "enabled",
  "changes": ["registered:stub.echo"],
  "rolled_back": false
}
```

失败返回 `ok=false`，并含 `code`、`message`、`retryable`、`rolled_back`。`message` 面向人，判断逻辑只能读 `code`。

| 方法 | 成功终态 | 幂等要求 | 失败回滚 |
|---|---|---|---|
| `lifecycle.install` | `installed` | 同 id + 同 version 重放不得重复复制、注册或产生第二份状态；`changes=[]`。 | 删除本次新建且属于该插件的注册与临时文件；不得碰既有版本。 |
| `lifecycle.enable` | `enabled` | 已启用时直接成功；不得重复注册工具、事件或 UI。 | 回到 `disabled`，撤销本次新增注册；旧版本若原先启用则恢复旧版本。 |
| `lifecycle.disable` | `disabled` | 已禁用时直接成功；清理动作只执行一次。 | 若注销失败则恢复先前注册并报告 `LIFECYCLE_ROLLBACK_FAILED`。 |
| `lifecycle.uninstall` | `absent` | 已不存在时成功；默认 `purge=false` 保留用户数据。 | 恢复清单与注册；只有用户另行确认 `purge=true` 才允许删除 `plugin-data/`。 |
| `lifecycle.upgrade` | 新版本 `installed`，旧版本状态不变 | 同源版本与目标版本重放不得重复迁移；数据迁移必须有版本标记。 | 新旧版本任一方失败都回到旧版本与其原启用态；能力扩权时新版本不得启用。 |

**任何钩子都不得在未取得对应授权时执行外部命令、联网、写越权路径或调用模型。** `install` 的下载、校验、解包由内核完成，不允许插件借安装脚本绕过能力系统。所有钩子由内核设置超时；超时按失败并回滚处理。

## 4. 工具与 Skill 契约

### 4.1 工具

每项工具字段：

| 字段 | 规则 |
|---|---|
| `name` | `[a-z][a-z0-9_]*(\.[a-z][a-z0-9_]*)+`，例如 `stub.echo`；插件内唯一。 |
| `description` | 非空纯文本，说明何时使用、副作用与限制。 |
| `parameters` | JSON Schema object；必须含 `"type":"object"` 与 `"additionalProperties":false`。 |
| `returns` | JSON Schema object，描述 `result.data`；必须含 `"type"`。 |
| `timeout_ms` | 1–300000 的整数；内核可以收紧，不能放宽。 |
| `idempotency` | `read_only`、`idempotent_write`、`non_idempotent_write`。 |
| `idem_key` | 固定为 `kernel.tool.v1`，禁止插件自带随机 key 或自定义绕过规则。 |

幂等口径与现有内核一致：

- `read_only`：重放安全，不需要副作用账本；`idempotent_write`：重复执行到同一终态，可自动重试，成功后账本可复用；`non_idempotent_write`：不得自动重试，执行前必须登记账本。依据：[core/src/tools/reliability.rs:82-145](../../core/src/tools/reliability.rs#L82-L145)。
- `kernel.tool.v1` 的作用域为 `(session, turn, tool, sorted_arguments)`，各段长度前缀消除拼接歧义，使用跨进程稳定的 FNV-1a 64 位十六进制值。依据：[core/src/tools/reliability.rs:376-402](../../core/src/tools/reliability.rs#L376-L402)。
- 字符串参数保持原值。JSON 中的非字符串值先按 RFC 8785 规范化为其 JSON 文本，再进入同一排序与长度前缀流程；这是适配层扩展，**不是内部 API 或逐字节行为等价承诺**。
- 缺少 `turn` 时沿用内核的保守降级，不把未知结局伪装为可复用成功。写类工具的超时结果为 `unknown`，必须由内核 resolve，而不是插件自行改账本。

### 4.2 Skill

每项 Skill：

```json
{
  "name": "review-readme",
  "description": "检查说明是否可复核",
  "triggers": ["检查 README", "review readme"],
  "input": { "type": "object", "additionalProperties": false },
  "artifacts": [
    { "path": "workspace/review.md", "media_type": "text/markdown", "required": true }
  ],
  "acceptance": ["文件存在", "每条结论附来源"]
}
```

- `triggers` 至少一项，匹配只用于候选排序，不授予执行权限。
- `input` 是 JSON Schema object；`artifacts` 逐项声明路径、媒体类型和是否必需，路径仍受 `fs.write` 授权限制。
- `acceptance` 至少一项，必须是人可核对或由工具验证的条件；不得写“效果很好”这类不可验收句。
- Skill 可以引用本插件工具，但不能借提示词获得未声明能力。

## 5. Provider 接口

`kind=provider` 时：

```json
{
  "provider": {
    "capabilities": {
      "streaming": true,
      "tool_calling": true,
      "vision": false,
      "context_tokens": 128000
    },
    "secret_refs": ["api_key"]
  }
}
```

- 三个能力标志必须为 boolean；`context_tokens` 为正整数，表示硬上限，不代表有效上下文质量。
- 网络与模型调用仍须分别声明 `net.http` 和 `model.invoke`；Provider 能力表不是权限。
- 禁止在 manifest、entry、配置默认值或日志中硬编码密钥。`secret_refs` 只含逻辑引用名，不含真实密钥。
- 密钥由内核 secret broker 注入单次 provider 请求，不进入工具结果、事件或审计详情。进程环境默认不继承用户密钥；确需环境注入时只能注入本次已授权引用，并在子进程退出后丢弃。

引用解析优先级：

1. 用户对本次请求显式选择且已授权的 secret ref；
2. 当前生效模型 profile 绑定的 secret ref；
3. 插件声明的唯一默认逻辑 ref 与用户已保存绑定的组合；
4. 都没有则返回 `SECRET_NOT_CONFIGURED`，不得尝试读取其他环境变量或配置项。

## 6. Sandbox 与 Memory 接口

### 6.1 Sandbox 后端

```json
{
  "sandbox": {
    "features": { "network": false, "write_disk": true, "snapshot": true }
  }
}
```

三个字段均为 boolean，表示后端能力位，不表示调用者自动获得权限。实际执行取“后端能力位 ∩ 插件声明 ∩ 用户授权 ∩ 本次策略”的交集：任一项为否即拒绝。`snapshot` 表示可创建与恢复快照；快照不得包含未脱敏密钥。

### 6.2 Memory 后端

```json
{
  "memory": {
    "layers": {
      "session": { "read": true, "write": true },
      "runtime": { "read": true, "write": false },
      "long_term": { "read": true, "write": false }
    }
  }
}
```

| 层 | 内容 | 生命周期与权限 |
|---|---|---|
| `session` | 当前会话消息、摘要、明确关联的工作上下文 | 随会话隔离；读写分别需要 `memory.read` / `memory.write` 的 `session` 范围。 |
| `runtime` | 进程缓存、任务临时状态、锁与队列 | 不写长期事实；重启可丢弃；不得跨插件读取。 |
| `long_term` | 用户确认的事实、偏好与可溯源知识 | 写入需显式 `long_term` 授权；读取仍需授权；必须带来源、更新时间与删除入口。 |

后端声明某层 `write=true` 只表示具备写入能力，插件仍须持有同层 `memory.write`。长期记忆不得由模型输出静默写入。

## 7. UI / A2UI 协议

### 7.1 节点

`ui` 只有一个必填 `nodes` 数组；节点通用字段为 `control`、`id`、`label`、`props`、`events`、`children`。`control` 必须为下列值之一，`props` 不得出现白名单外字段：

| 控件 | 允许的 `props` | 允许的声明式事件 |
|---|---|---|
| `form` | `fields`、`values` | `submit` |
| `slider` | `min`、`max`、`step`、`value` | `change` |
| `table` | `columns`、`rows` | `select` |
| `preview` | `text`、`mime`、`language` | `open` |
| `diff` | `before`、`after`、`file_path` | `save` |
| `config_panel` | `schema`、`values` | `save` |

事件只能写成 `{ "type": "submit", "action": "tool:stub.echo" }`；action 必须指向本插件已声明工具。事件不是 JavaScript，工具仍须重新校验输入与授权。

### 7.2 碰到即拒绝并审计

以下任一项出现在 UI 字段名、属性或字符串值中，整份 manifest 拒绝；运行时同样拒绝整棵节点树，不能只删除恶意节点后继续渲染：

- `<script>` 或其大小写变体；
- `javascript:`；
- `<iframe>`；
- `onclick=` 等内联事件处理器，以及 `onClick`、`onload` 等事件属性名；
- `html`、`srcdoc`、`script` 属性和任何原始前端代码字段。

审计记录至少含 `plugin_id`、版本、节点路径、规则名、规范化哈希与时间；不得把恶意正文写进日志。校验器对应规则名为 `UI_SCRIPT_FORBIDDEN`、`UI_JAVASCRIPT_URL_FORBIDDEN`、`UI_IFRAME_FORBIDDEN`、`UI_INLINE_EVENT_FORBIDDEN`、`UI_PROPERTY_FORBIDDEN`。

## 8. Interceptor

```json
{
  "interceptor": {
    "hooks": ["pre_tool_use", "post_tool_use"],
    "timeout_ms": 1000,
    "failure_policy": "deny"
  }
}
```

- `pre_tool_use` 可返回 `allow`、`deny` 或要求用户确认；不得静默改写参数。任何参数变化须生成 diff 并重新走授权。
- `post_tool_use` 可追加审计注解，不得把失败改成成功或伪造结果。
- v1 的 `failure_policy` 固定 `deny`；超时、异常、无效响应均拒绝。拦截器自身需要的文件、网络等权限仍逐项声明。

## 9. 计量与计费边界

`kind=metering` 的 `metering.metrics` 只允许 `input_tokens`、`output_tokens`、`duration_ms`、`calls`。上报帧：

```json
{
  "plugin_id": "stub-hello",
  "call_id": "内核生成",
  "metrics": { "input_tokens": 0, "output_tokens": 0, "duration_ms": 2, "calls": 1 }
}
```

- 只允许追加用量事件；`call_id` 去重，插件不得修改、删除或结算本地账本。
- manifest、上报值和钩子结果中的售价、订阅价、折扣、分成、促销、活动排期字段一律拒绝。
- 插件不得返回“已扣费”“已退款”“余额已改”等状态；商业计费状态只能来自独立账户系统。
- **目标发布边界：本接口的插件与计量面本地二进制不含商业价格与活动逻辑。** 此处“价格”指商品售价、订阅价与折扣，不是模型 token 成本估算。
- 现有 [core/src/agent/cost.rs:1-33](../../core/src/agent/cost.rs#L1-L33) 确有 token 成本单价表，因此不得把上一句扩大成“当前整个 core 已无任何价格数值”。本规范没有对历史全部二进制作这项审计结论。

## 10. DSH 清单互操作

### 10.1 来源等级

以下来源是公开源码 / 文档的本机快照，并通过对应 upstream commit 给出公开链接；`third_party/` 本身不随 Marguerite 仓库发布。

- **[DSH-O1] 官方 bundle manifest**：[publish.zh.md:35-43](https://github.com/deepseek-ai/deepseek-harness/blob/47f943859bef60e4160492346772ded9b24f765a/docs/user/develop/basic/publish.zh.md#L35-L43)，本机 `third_party/harness/harness-core/docs/user/develop/basic/publish.zh.md:35-43`。可核对 `name`、`version`、`type`、`main`、`files`、`dsh.bundle.patch`。
- **[DSH-O2] 官方 client manifest**：[client-modules.zh.md:47-51](https://github.com/deepseek-ai/deepseek-harness/blob/47f943859bef60e4160492346772ded9b24f765a/docs/subsystems/client-modules.zh.md#L47-L51)，本机对应文件同路径。可核对 `dsh.client.platform`、`dsh.client.inject`、`dsh.client.immediately`、`exports["./client"]`。
- **[DSH-C1] 社区 `dsh.plugin.json` 示例**：[dsh-code-review/dsh.plugin.json:1-12](https://github.com/Dominic789654/awesome-deepseek-harness/blob/85cee4f8c82b6515195e4eefdd1a51b90740fa74/plugins/dsh-code-review/dsh.plugin.json#L1-L12)。可核对 `id`、`version`、`main`、`description`、`engines.dsh`、`contributes.tools`、`contributes.skills`。**字段存在已核实；该社区形状是否属于当前官方 DSH 通用 schema，待核实。**
- **[DSH-C2] 社区 bundle 开发文档**：[developing-dsh-plugins.md:47-81](https://github.com/NanmiCoder/dsh-agent-teams/blob/d1d31c1d38a0dbef7d56ecd5edcfb95c107902d0/docs/developing-dsh-plugins.md#L47-L81) 与同文件 135-155 行。可核对 `dsh.bundle.patch`、`dsh.client.inject`、`dsh.client.platform`、`exports["./client"]` 与 Cordis 的 `name`、`inject`、`Config`、`apply`。

Marguerite 的 `plugins/manifests/*.plugin.json` 是本仓二创 / 适配格式，不单独作为上游 DSH 字段证据；其性质见 [core/src/plugins/adaptation.rs:1-14](../../core/src/plugins/adaptation.rs#L1-L14)。

### 10.2 三列兼容矩阵

| 处理 | DSH 字段（来源） | 转换规则与损失 |
|---|---|---|
| 直接读取描述值 | `version`、`description` [DSH-C1] | 类型与 SemVer 检查后可复制；`description` 永远按纯文本处理。 |
| 直接读取描述值 | 社区形状 `id` [DSH-C1] | 符合本文 id 规则时复制；其官方通用性仍按上方“待核实”标记。 |
| 转换 | 官方包 `name` [DSH-O1] | 映射为本格式 `id`；不符合 id 规则时报错，不自动改名后假装同一包。反向映射为 `name=id`。 |
| 转换 | `contributes.tools`、`contributes.skills` [DSH-C1] | 只导入名称清单；DSH 示例没有本文要求的完整参数、返回、超时与幂等字段，作者补齐前不得注册为可执行工具 / Skill。反向只导出名称，并明确丢失扩展契约。 |
| 转换 | `files` [DSH-O1] | 只作为包文件目录输入；逐项做路径与签名校验，不能把 `files` 当权限。反向生成文件清单需以实际包内容重算。 |
| 转换 | `dsh.bundle.patch` [DSH-O1] | 读取为“上游组合层来源”元数据；Cordis patch 不映射成权限、生命周期或 UI，执行须拒绝。反向只能写出作者另行提供的 patch，不能从本规范自动推导。 |
| 拒绝直载 | `main`、`type` [DSH-O1] | 代表 Node / ESM 代码入口与模块语义；本规范没有 Node runtime，也不执行 Cordis 插件。作者可另写合规 `entry`，但属人工移植。 |
| 拒绝直载 | `engines.dsh` [DSH-C1] | DSH 版本范围不能换算为 `min_kernel_version`；作者必须另填 Marguerite 版本。反向也不得伪造成 DSH 版本范围。 |
| 拒绝直载 | `dsh.client.platform`、`dsh.client.inject`、`dsh.client.immediately`、`exports["./client"]` [DSH-O2] | 这些字段描述浏览器 bundle / 服务依赖；与本规范的内置控件白名单冲突，不得转成可执行 UI。可人工重写成 `ui.nodes`。 |
| 拒绝直载 | Cordis `inject`、`Config`、`apply` [DSH-C2] | 属于内部服务注入与代码执行契约，不在描述互操作范围；不得映射成同名内核 API。 |

“双向转换”的验收单位是**清单 + 转换损失报告**：每个输入字段必须出现在输出或 `rejected/losses` 中，禁止静默丢弃。只要涉及上表“拒绝直载”项，输出只能标为 `metadata_only`，不得标为可执行。转换器本身**未实现**；本节是映射规范，不是转换器发布说明。

## 11. 安全模型与拒绝顺序

### 11.1 签名与信任链

`signature=null` 只能进入显式“不 trusted、逐次授权”的开发路径；分发路径要求：

```json
{
  "signature": {
    "algorithm": "ed25519",
    "key_id": "root-2026-01",
    "public_key": "base64(32 bytes)",
    "entry_sha256": "64 lowercase hex characters",
    "value": "base64(64 bytes)"
  }
}
```

签名输入：将 `signature` 置为 `null` 的 manifest 按 RFC 8785 规范化，拼接一个字节 `0x00` 与 entry 原始字节，取 SHA-256；再对 `b"marguerite.harness/v1\0" || digest` 做 Ed25519 签名。`entry_sha256` 同时用于快速对账。

信任链为“本地信任根 key id → 公钥 → manifest + entry 签名 → 授权快照”。manifest 内自带公钥只证明自洽，**不自建信任**；`key_id` 必须命中用户或管理员预先配置的 trust root。当前 Python 校验器只检查字段形状、Base64 长度与 entry 哈希，**不验证 Ed25519**；内核密码学验签也未接线。

### 11.2 升级扩权

授权快照绑定 `(plugin_id, version, canonical_capabilities_hash)`。升级时：

1. 能力范围不变且签名可信，可沿用授权；
2. 新增能力、扩大路径 / 域名 / 命令 / 模型 / 记忆范围，必须重新展示 diff 并授权；
3. 范围缩小不自动恢复旧权限，仍按新快照保存；
4. 未重新授权前，新版本保持 `installed` 而非 `enabled`，旧版本状态不变。

### 11.3 越权调用的判定顺序

任一步失败即停止，后续步骤不得产生副作用：

1. **结构**：JSON、schema、未知字段、entry 路径是否合法；
2. **来源**：签名与 trust root 是否满足当前安装策略；
3. **版本**：`schema_version`、`min_kernel_version`、依赖与生命周期状态是否接受；
4. **声明**：能力是否显式、无通配、范围合法，UI 是否命中拒绝项；
5. **授权**：当前授权快照是否精确覆盖本次插件版本与能力哈希；
6. **调用时检查**：每次请求再次核对插件启用态、session、路径规范化后的根、精确域名、argv 前缀、模型 ref、记忆层和工具名；
7. **资源限制**：超时、输出大小、速率与并发是否超限；
8. **审计**：记录允许 / 拒绝、规则名与授权快照哈希，然后才 dispatch；拒绝审计不记录密钥或恶意正文。

典型错误码：`CAPABILITY_NOT_DECLARED`、`GRANT_REQUIRED`、`PATH_OUTSIDE_GRANT`、`DOMAIN_NOT_ALLOWED`、`COMMAND_NOT_ALLOWED`、`UI_FORBIDDEN`、`SIGNATURE_UNTRUSTED`、`PLUGIN_NOT_ENABLED`。

## 12. 版本与弃用策略

- `schema_version` 管结构兼容性；新增 required 字段、改变字段语义、扩大默认权限都是破坏性变更，必须升级 major（例如 v2），不能偷偷改 v1。
- 可选字段只能以“旧校验器拒绝未知字段、新校验器可识别”的方式新增；作者一旦使用，就应提高 `min_kernel_version` 到识别该字段的内核版本。
- `min_kernel_version` 是最低 inclusive 版本，不是 DSH 版本，也不表示更高内核永远兼容未知 schema major。
- 破坏性迁移必须提供显式 v1 → v2 转换步骤、逐项损失报告与失败即不安装的语义；未提供迁移器前，旧包继续按旧规则校验，不得自动猜测转换。
- 弃用公告必须列出被弃字段、替代字段、首个拒绝该字段的内核版本与迁移示例；本文不为尚未实现的 v2 预设日期或兼容承诺。

## 13. 当前事实与内核缺口

### 13.1 已有但不同格式的事实

- 现有 `PluginManifest` 必填 `name/version/description`，`capabilities` 是字符串数组，另有 `mcp` 与原生 `entry` 字段；它不是本文的 `id/kind/capabilities[] object` schema：[core/src/plugins/manifest.rs:188-249](../../core/src/plugins/manifest.rs#L188-L249)。
- 现有 `plugins.mcp.start` 会读取 `*.plugin.json` 的 `mcp` 声明并启动进程：[core/src/gateway/plugins_mcp_rpc.rs:31-128](../../core/src/gateway/plugins_mcp_rpc.rs#L31-L128)。MCP supervisor 会执行 `initialize` 与 `tools/list`：[core/src/plugins/mcp_launch.rs:179-237](../../core/src/plugins/mcp_launch.rs#L179-L237)。
- 本文 stub 文件名是 `plugin.json`，没有旧格式所需的 `name` 与 `mcp`，其 `capabilities` 类型也不同；因此**不能直接投放到现有清单目录来加载**。

### 13.2 本规范尚未接线的内核部分

1. 新 schema 的生产解析器与目录发现：需要把 `plugin.json` 转为运行时模型，而不是复用旧 `PluginManifest` 后静默忽略字段。
2. 安装 / 启用 / 禁用 / 卸载 / 升级 RPC 与事务状态机：需要真实 dispatch、回滚和幂等测试。
3. `entry` supervisor：需要启动、JSON-RPC 路由、超时、取消、输出上限与进程回收。
4. 授权快照与 capability broker：需要持久授权、升级 diff，以及路径 / 网络 / 命令 / 模型 / 记忆的逐次强制检查。
5. 签名验签与 trust root：需要 Ed25519 验签、信任根配置、包文件哈希与撤销策略。
6. A2UI 渲染器与运行时拒绝审计：需要内置控件、声明式事件路由和恶意输入测试。
7. Provider secret broker、三层 Memory 路由与只追加计量入口：需要把规范字段接到真实后端，而不是接受清单后空转。
8. DSH 双向转换器与损失报告：需要按 §10 实现并给每个 rejected / loss 字段留证据。

在上述项目完成前，第三方交付物的准确状态是“可按规范开发、可静态校验、可独立测试 entry”，不是“可安装到 Marguerite”。
