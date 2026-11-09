# 许愿工作台信息架构、动作契约与验收设计

> 日期：2026-11-07。范围：Marguerite 当前 WebUI、Rust/Python 执行底座、内置技能与第一轮十项成品源码调研。
>
> 边界：本轮只做调研与设计，不改产品代码、不 commit。动作可寻址性来自静态源码普查；自然语言基准未驱动真实 agent，未发起付费生成，未把目标解析或目标阈值写成当前已支持。PPT 审计与 Meta 默认值只做了对应模块的定向验证。

## 1. 不可妥协的设计结果

1. **一个愿望一条主线**：愿望、剧本、分镜、镜头、资产、任务、成片共享稳定 ID、revision、来源边和状态，不把短剧 YAML、剪辑项目、Artifacts、Meta Run 再复制成四套事实。
2. **按钮与 agent 同一命令面**：用户点击、快捷键、拖拽、自然语言都进入同一命令注册表。前端私有 handler 不得成为唯一执行路径。
3. **先预演，后副作用**：上传、付费、覆盖、删除、进程执行、声音克隆、模型安装都必须展示影响面并获得对应批准。
4. **缺参最多问一组**：能从当前愿望、已批准历史和模板补齐的不问；必须问的一次问全。第三轮追问即基准失败，不把反复追问写成智能。
5. **质量用指标验收**：文件可解码只是底线，还要检查版式、对比度、时长、分辨率、响度、素材放大、引用完整性和 3D 结构。技术门通过不等于“国家赛事金奖”或主观艺术最佳。
6. **复用现有引擎**：Meta DAG、`replay_safety`、`media_edit` 段缓存/版本、Artifacts、Blender/ffmpeg 继续负责各自权威事实；新增的是统一投影、命令契约和界面，不是第二个任务引擎。[cite:3][cite:6]

## 2. 动作可寻址性普查

### 2.1 计数口径

计数单位是**源文件中一个可独立触发的语义动作入口**：按钮、菜单项、快捷键、即时生效的开关/选择、表单或抽屉提交、拖拽/排序/画布操作均计入。`v-for` 的重复实例只算定义一次；按钮和对应快捷键算两个入口；父组件只转发子组件事件时不重复计数；disabled、空 handler 和纯静态元素不计，但在异常清单登记。

三分类使用严格含义：

- **已可寻址**：已有真实 agent 工具/命令，参数能完整表达该动作。只有前端 `rpc.call` 不能直接算入此类。
- **只存在于前端**：动作只改变本地 UI、草稿、路由、剪贴板、偏好或本地缓存；后端不知道这次操作。
- **完全缺失**：动作有工程、后端、原生副作用，或需要独立后端读取，但当前没有任何模型命令可表达。

另用两个补充标签防止掩盖可复用资产：**RPC-only** 标记后端方法已经存在、但 agent 尚未直连的动作；**UI-bridge 候选** 标记纯前端动作中确实需要支持“收起面板”“只看失败镜头”等口语控制的语义动作。它们只作处置标签，不混入三分类总数。焦点、悬停、滚动位置、指针轨迹、动画帧等瞬时状态不纳入 agent 控制目标。

完整逐行动作表见 [03-action-addressability.md](03-action-addressability.md)。本页只引用复核后的总数，不抽样冒充全量。

| 范围 | A · 已可寻址 | F · 只存在于前端 | M · 完全缺失 | 合计 |
|---|---:|---:|---:|---:|
| views / settings / setup | 64 | 550 | 360 | 974 |
| Chat 面板 | 22 | 360 | 99 | 481 |
| Workbench 与全局组件 | 42 | 387 | 120 | 549 |
| **合计** | **128** | **1297** | **579** | **2004** |

**三个总数为 A=128、F=1297、M=579，合计 2004**；占比约 6.39% / 64.72% / 28.89%。A 只表示源码中存在真实 agent 工具与完整参数路径，不表示每个运行实例都放行。F 中大量草稿、焦点、滚动、指针和瞬时状态本来就不该给模型控制；M 才是新增命令或适配的主要缺口。逐行动作、参数、调用链、危险等级、幂等和撤销初判见全量普查。[cite:30]

交叉复核同时执行升级与降级：`agents_list`、文件工具、`kb_* / reuse_search`、浏览器、窗口、cron、技能安装等真实工具补齐为 A；EH-19、ML-01/04、通用 blob 预览和精确坐标点击等假阳性降为 M，未装配的 MaterialSourcePicker 降为 F。`CommandPalette` 搜索需 `sessions_list + session_search` 组合覆盖标题与全文；`sessions_history` 不支持 `before/includeCanonical`，所以“加载更早消息/重试历史加载”仍归 M，不能用近似读取冒充完整覆盖。

统一处置不是“把 2004 项都开放给模型”：A 复用真实执行器；M 中 RPC-only 增加 agent 适配，无后端或死按钮先补真实能力；F 中项目语义迁入命令总线，视图语义经 UI bridge，瞬时状态明确排除。完整工具边界和 agent 命令契约同时列在普查附录与本文 §3。[cite:30]

### 2.2 分类后的统一处置

1. **已有 agent 工具**：登记稳定命令和参数映射，不重写后端能力。
2. **RPC-only**：增加统一 `workbench.execute` 命令适配和方法注册，不另造第二套领域逻辑。
3. **只存在前端**：项目语义迁入命令总线；视图语义经 UI bridge 执行；瞬时状态明确不开放给模型。
4. **完全缺失**：优先补稳定命令、schema、错误码、审批和回执；若按钮本身没有真实消费者，先接线或移除，不把死按钮改造成新的假能力。
5. **所有按钮改由命令描述驱动**：`visibleWhen/enabledWhen` 同时决定按钮可用性和 agent catalog 可用性，杜绝“模型能叫出一个当前不存在的动作”。

## 3. Agent 命令总线与契约

### 3.1 一条执行路径

```text
自然语言 / 按钮 / 菜单 / 快捷键 / 拖拽
  → 当前状态 + 动态 command catalog
  → 参数校验 + 默认值溯源 + dry-run
  → 人工审批（按风险）
  → 同一 command executor
  → RPC / agent tool / UI bridge
  → 领域事件 + 产物 + 质量报告 + 回执
```

命令注册表至少包含：

| 字段 | 含义 |
|---|---|
| `name` | 稳定命令名，如 `wish.script.approve`；版本由 `schema_version` 表达 |
| `schema` | JSON Schema；`extra=forbid`，拒绝未声明字段 |
| `scope` | app / workspace / session / wish / shot / asset |
| `availability` | 当前状态下是否可见、可执行及禁用原因 |
| `side_effect` | read / ui / write / external / paid / destructive / exec |
| `risk` | low / medium / high；决定预演和审批 |
| `idempotency` | read_only / set_absolute / keyed_append / versioned / remote_non_idempotent |
| `rollback` | none / view_previous / inverse_patch / new_version / compensate / none_remote |
| `timeout` | 无进展超时、单次调用预算、远程任务过期预算 |
| `executor` | 真实 RPC、ToolRegistry 工具或 UI bridge；不得只写 handler 名 |

纯视图语义使用 UI bridge，而不是假装后端保存了这些状态：

| 稳定命令 | 入参与语义 | 风险/幂等/撤回 |
|---|---|---|
| `ui.workbench.open` | `{kind, scope, payload}`；打开指定面板，重复 ID 复用 | low UI；关闭可撤回 |
| `ui.workbench.activate` | `{item_id}`；激活已有 tab | low UI；激活前一 tab 可撤回 |
| `ui.workbench.close` | `{item_id}`；关闭 tab 并走 provider 清理 | medium；可重建同类型 tab，外部进程按各自语义处理 |
| `ui.workbench.set_expanded` | `{value:boolean}`；展开/收起 | low UI；同值幂等，互逆 |
| `ui.workbench.set_width` | `{width}`；提交用户宽度偏好，不含拖拽中的瞬时 preview | low UI；`reset` 可撤回 |
| `ui.view.navigate` | `{route}`；导航到已有页面 | low UI；可返回，不代替领域命令 |
| `ui.filter.set` | `{view, filter}`；如只看失败镜头/某类资产 | low UI；清空过滤可撤回 |
| `ui.dialog.dismiss` | `{dialog_id, owned_only:true}`；只关闭 agent 自己打开的非模态面板 | low UI；系统审批/系统窗口不开放强制关闭 |

UI bridge 请求必须带 `command_id + scope + expected_ui_revision`，前端执行后回 ack；没有活动客户端时返回 `UI_CLIENT_UNAVAILABLE`。模型不通过任意 CSS selector 或坐标去“盲点”工作台，只有外部浏览器自动化使用其受控点击命令。

统一入口建议为 `workbench.catalog / workbench.preview / workbench.execute / workbench.status / workbench.cancel / workbench.rollback`。每个功能仍有自己的稳定 `name`，不是让模型只背一个无约束的“万能 execute”。

请求包络：

```json
{
  "schema_version": 1,
  "command_id": "cmd_01J...",
  "name": "wish.shot.regenerate",
  "scope": {"wish_id": "wish_01J...", "shot_id": "shot-03"},
  "expected_revision": 7,
  "request_key": "01J...",
  "dry_run": true,
  "args": {"instruction": "换成夜景，其他不变"},
  "approval_token": null,
  "timeout_seconds": 120
}
```

回执包络：

```json
{
  "ok": true,
  "operation": "wish.shot.regenerate",
  "status": "preview",
  "result": {
    "revision": 7,
    "plan_hash": "sha256:...",
    "uploads": [],
    "paid_actions": [{"provider": "volcengine", "model": "seedance", "cost": "未获取实时报价"}],
    "quality_profile": "video.web_high_fidelity.v1"
  },
  "error": null,
  "rollback": {"mode": "new_version", "available": true}
}
```

失败必须返回 `ok:false + error.code + error.message + error.retryable + error.details`；沿用 `office-automation` 的稳定错误格式，不把上游任意文本当机器合同。[cite:4]

### 3.2 许愿主链命令

下表是新增领域命令的最小集合。既有 WebUI 动作的真实工具/RPC、参数、风险与处置在全量普查表中逐项给出；稳定命令注册规则见 §3.1 与普查附录 §4，不把审计 ID 或前端 handler 当作已存在命令。

| 稳定命令 | 入参 schema（省略公共包络） | 风险 | 幂等与撤回 | 默认预算 |
|---|---|---|---|---|
| `wish.create` | `{raw_text, workspace_id, template_id?}` | low write | keyed_append；归档是补偿，不删历史 | 30s |
| `wish.update` | `{wish_id, patch, expected_revision}` | medium | 同值幂等；`wish.rollback` 新版本 | 30s |
| `wish.clarify.submit` | `{wish_id, fields, confirmed_defaults}` | medium | 同 revision 幂等；回退到预演 | 30s |
| `wish.plan.preview` | `{wish_id, resolved_slots, quality_profile}` | external text | 同 plan hash 返回既有预演 | LLM 120s，外层 150s |
| `wish.approve` | `{wish_id, plan_hash, approved_fields}` | high | 只消费同 plan hash；撤销批准需新 revision | 30s |
| `wish.execute` | `{wish_id, plan_hash, approval_token?}` | high/paid | request key 去重；外部执行不可通用撤回 | 提交 120s，任务另持久化 |
| `wish.status` | `{wish_id, include_tasks?, include_issues?}` | low read | read_only | 30s |
| `wish.pause` / `wish.resume` | `{wish_id, expected_revision}` | medium | 状态互逆；不取消已付费远端任务 | 30s |
| `wish.cancel` | `{wish_id, expected_revision}` | high | 只发协作取消；按 provider 能力补偿 | 60s |
| `wish.retry` | `{wish_id, failed_task_id, mode:"reconcile" or "new_attempt", approval_token?}` | high/paid | reconcile 原任务优先；新付费尝试须再批准 | 120s |
| `wish.rollback` | `{wish_id, target_revision, expected_revision}` | medium | 创建新 head，不删除后续版本 | 60s |
| `script.generate` | `{wish_id, source_refs, stage:"setting" or "outline" or "body"}` | external text | keyed snapshot；旧版本保留 | 180s，外层 240s |
| `script.update` | `{script_id, base_version, edits}` | medium | versioned；可比较/回退 | 60s |
| `script.diff` | `{script_id, left_version, right_version}` | low read | read_only | 30s |
| `script.approve` | `{script_id, version, review_note?}` | medium | 同版本幂等；改稿产生新未批准版本 | 30s |
| `storyboard.generate` | `{script_id, version, shot_plan, preview_mode}` | external/paid | keyed snapshot；不自动覆盖旧分镜 | 240s，媒体任务另计 |
| `storyboard.reorder` | `{storyboard_id, base_version, ordered_shot_ids}` | medium | 数组整体替换；逆排序可撤回 | 30s |
| `storyboard.compare` | `{storyboard_id, left_version, right_version, view:"frames" or "white_model" or "source"}` | low read | read_only | 30s |
| `storyboard.approve` | `{storyboard_id, version, shot_reviews}` | high | 全镜批准才可进入付费视频阶段 | 30s |
| `shot.update` | `{shot_id, base_revision, patch}` | medium | versioned；使下游 stale，不静默重生成 | 30s |
| `shot.regenerate` | `{shot_id, instruction, preserve_asset_ids, approval_token?}` | high/paid | 新资产版本；原任务不可撤费用 | 提交 120s |
| `shot.reconcile` | `{shot_id, provider_request_id}` | medium external | 只查原 remote/request key | 60s |
| `shot.cancel` | `{shot_id, task_id}` | high | 仅 queued 可保证取消；running 回报不可取消 | 60s |
| `asset.register` | `{wish_id, path, role, source_refs, rights}` | medium write | 内容 SHA 去重；登记可新版本 | 60s |
| `asset.update` | `{asset_id, base_version, metadata_patch}` | medium | versioned；元数据变更有审计 | 30s |
| `asset.invalidate` | `{asset_id, reason}` | medium | 标 stale，不删字节；可重验恢复 | 30s |
| `asset.trash` / `asset.restore` | `{asset_id, expected_revision}` | high | 回收站补偿；不直接物理删除 | 60s |
| `workflow.connect` | `{wish_id, from:{node,port}, to:{node,port}, expected_revision}` | medium | typed port 校验；disconnect 撤回 | 30s |
| `workflow.disconnect` | `{wish_id, edge_id, expected_revision}` | medium | connect 可补偿，不触发重跑 | 30s |
| `workflow.reorder` | `{wish_id, ordered_node_ids, expected_revision}` | medium | 逆排序；执行 DAG 与视觉顺序分离 | 30s |
| `workflow.validate` | `{wish_id, revision}` | low read | read_only，返回端口/依赖/付费风险 | 60s |
| `film.render` | `{wish_id, storyboard_version, timeline_spec_hash, approval_token?}` | high | 段 spec hash 复用；失败段单独重渲 | 无进展 600s，总预算默认 3600s |
| `film.cancel` | `{film_id, render_task_id}` | high | 已完成段保留；`.partial` 不登记成片 | 60s |
| `film.export` | `{film_id, version, export_preset, approval_token?}` | high | 冻结快照导出；重复 key 返回原回执 | 无进展 600s，总预算默认 3600s |
| `film.quality.evaluate` | `{film_id, version, quality_profile}` | low read | 同输入 hash 返回既有报告；强制重算需新 ID | 300s，上限 1800s |
| `film.rollback` | `{film_id, target_version, expected_revision}` | medium | 新建回退版本，历史不删除 | 180s |

### 3.3 错误码与恢复语义

| 错误码 | 用户含义 | 默认恢复动作 |
|---|---|---|
| `INVALID_PARAMS` / `UNKNOWN_OPERATION` | 参数或命令不合法 | 展示具体字段；不执行 |
| `CAPABILITY_UNAVAILABLE` / `PROVIDER_NOT_CONFIGURED` | 当前没有真实引擎或配置 | 打开对应设置；不生成占位成功 |
| `APPROVAL_REQUIRED` / `PAYMENT_CONFIRMATION_REQUIRED` | 需要人工或付费批准 | 展示上传、模型、资产 SHA、用途与报价未知项 |
| `CONSENT_REQUIRED` | 声音/素材授权不足 | 一次收集授权字段；禁止绕过 |
| `REVISION_CONFLICT` | 用户和 agent 同时改了对象 | 展示新 revision 与差异；禁止 last-write-wins |
| `IDEMPOTENCY_CONFLICT` | 同 request key 对应不同 payload | 停止；让用户选择原命令或新 key |
| `REMOTE_ACCEPTANCE_UNKNOWN` | 付费请求是否被远端受理不确定 | 只查原任务/对账；禁止自动重交 |
| `REMOTE_TASK_NOT_FOUND` | 本地有 remote ID，远端查无记录 | 核对供应商、地域、7 天保留期；再人工决定新提交 |
| `CANCEL_UNSUPPORTED` | 当前状态不可取消 | 说明 running/终态真实语义；不拿 DELETE 删除记录冒充取消 |
| `POLL_TIMEOUT` / `NO_PROGRESS_TIMEOUT` | 本地等待预算耗尽 | 保留 remote ID；继续对账或提高预算 |
| `DOWNLOAD_FAILED` / `ASSET_VALIDATION_FAILED` | 产物未完整落盘或不合法 | 临时文件清理；沿原结果重试下载/校验 |
| `STALE_OUTPUT` | 上游变更导致产物过期 | 标出影响边；只重建受影响节点 |
| `QUALITY_GATE_FAILED` | 技术指标未过门 | 指出指标和位置；修复后重验，不允许静默交付 |
| `BATCH_PARTIAL_FAILURE` | 批量中一部分成功、一部分失败 | 保留成功项；按 ID 重试失败项，不整批重交 |
| `UI_CLIENT_UNAVAILABLE` | UI bridge 没有可执行客户端 | 不谎称界面已改变；后端任务可独立继续的须分开报告 |

### 3.4 幂等、取消和撤回

- 同 `request_key + payload_hash` 返回原回执；同 key 不同 hash 必须报 `IDEMPOTENCY_CONFLICT`。
- 本地绝对值设置是幂等；追加任务、生成资产、回滚和渲染均需 key。不能用“按钮 disabled”替代持久幂等。
- `rollback` 总是创建新版本；已提交费用不能撤回，远端只能按能力取消、补偿或重新生成。
- Seedance 只把 queued 转为 cancelled；running 返回不可取消；对 succeeded/failed/expired 的 DELETE 是删除记录，不在命令中混用。[cite:21]
- 重试先 `reconcile`：有 remote ID 查 remote ID；只有 request key 且供应商支持才按 key 查；两者都没有就进入人工裁决。[cite:19]

### 3.5 契约同步清单

后续实现每新增或迁移一个命令，必须同次完成：

1. 真实 executor 和 dispatch；
2. `workbench.catalog` 与 `tools.catalog`/ACP 工具暴露；
3. 网关 `SUPPORTED_METHODS`、转发白名单与 UI bridge 注册；
4. TypeScript 类型、前端 store、按钮可用性和 JSON Schema 对齐；
5. 定向测试、文档/CLI 漂移守卫和反例（同 key 不同 payload、过期 revision、未知付费受理）。

这对应现有“真实实现 + dispatch + catalog + 白名单 + 类型 + 文档”的契约纪律；本轮没有修改这些注册文件。[cite:10]

## 4. 自然语言收敛能力

### 4.1 一句话的处理链

| 阶段 | 输入与输出 | 硬约束 |
|---|---|---|
| 意图识别 | 原话 → 封闭 intent enum + 置信度 | 用受限 JSON/choices，不让模型自由编命令；低置信度只给一组候选 |
| 引用解析 | “这张/刚才/上次/第 2 镜” → 稳定对象 ID | 当前选择、当前 Wish、当前产物、同项目最近批准依次解析；歧义一次列全 |
| 槽位抽取 | 目标、输入、输出、约束、风险 → typed slots | 必填字段由 command schema 决定；未知字段拒绝 |
| 默认值解析 | slots + defaults_trace | 每个默认值记录来源、模板版本和是否需确认 |
| 缺参处理 | `missing_fields + ambiguous_fields` | 最多暂停一次、一次问一组；已有 `MetaPaused` 和 `confirmed_fields/prefill_audit` 可复用。[cite:5] |
| 计划与预演 | 命令 DAG、输出路径、质量门、上传/付费/删除清单 | plan hash 固定；内容先大纲/线框/分镜，再进入付费媒体 |
| 批准 | `approval_token(plan_hash)` | 计划变更即失效；批准次数与缺参追问分开计数 |
| 执行 | keyed command calls | 用户与 agent 同 executor；revision 防冲突 |
| 验收 | artifact + quality_report + issues | 硬门失败不发布最终成片；报告部分完成与未验证项 |
| 回执/撤回 | terminal receipt + rollback handle | 明确新版本、补偿、不可撤回费用及 remote unknown |

### 4.2 默认值顺序与禁区

默认值依次来自：

1. 当前原话和当前选择的显式约束；
2. 当前 Wish 已批准约束和锁定决定；
3. 引用文件、项目品牌资料、资产元数据；
4. 当前项目最近一次**已接受**的同类任务设置；
5. 带版本的模板库预设；
6. 只影响安全本地路径和基础质量的系统默认值。

不得默认推断：付费供应商/模型、上传许可、声音授权、版权归属、公众人物身份、商业使用权、覆盖/删除许可、未证实的产品事实、跨项目隐私偏好。没有实时报价时写“未获取实时报价”，不生成成本数字。

### 4.3 预演和失败撤回

预演至少显示：解析出的 intent、输入资产、默认值来源、将执行的命令、影响对象、输出位置、质量门、上传目的地、付费动作、删除/覆盖动作、可撤回性。破坏性操作显示对象清单和 diff；生成任务先展示剧本/分镜/蒙版/低精度预览，不能只显示一句“将调用 AI”。

做错时分四级处理：本地逆操作、版本回退、补偿动作、不可撤回说明。外部付费提交没有“撤销扣费”按钮；只能查询、按状态取消或生成新版本。

### 4.4 自然语言验收基准

以下是**预注册的验收语句与目标解析**，不是从用户日志抽取的语料，也不是本轮实测输出。fixture 会固定输入文件、项目历史和必要的单次补充回答。当前证据列统一为“未产生/未验证”，因此没有任何一条被写成“已支持”。

| ID | 基准语句与 fixture | 目标 intent / 关键槽位 | 目标缺参追问 | 默认值与预演 |
|---|---|---|---|---|
| NL-01 | “帮我把这份报告做成能讲的”；附 12 页中文报告 | `presentation.create_from_document`；source=当前附件，含演讲备注 | **1 组**：受众、时长、模板；已有项目资料时为 0 | 模板来自最近接受值或通用模板；先看大纲、逐页线框和讲稿，再渲染 |
| NL-02 | “这个视频太长了”；附 12 分钟视频 | `video.shorten`；source=当前视频 | **1 组**：60 秒精华 / 3 分钟摘要 / 自定义；不得擅自砍到某时长 | 先给场景切点、段表、保留理由和预计时长，再渲染 |
| NL-03 | “图糊了”；附一张低清产品图 | `image.enhance`；去噪/清晰化，是否放大需预演确认 | **0**；放大倍率作为预演批准项，不算缺参追问 | 默认保守去噪；A/B 对比，明确生成细节不等于恢复真实细节 |
| NL-04 | “做个我们产品的介绍片”；工作区只有产品名 | `video.create_product_intro` | **1 组**：产品资料、受众、平台、时长；缺资料不得编卖点 | 脚本事实引用全部来自补充资料；先剧本和分镜，再付费生成 |
| NL-05 | “把主角换成我们上次那个角色，其他别动”；项目有唯一已批准角色 | `image.edit_subject`；角色=同项目最近批准版本，保留其余区域 | **0** | 先蒙版和不变区域预览；付费编辑前列出输入图、角色图和模型 |
| NL-06 | “把这三张图做成 15 秒竖屏，配个热血点的音乐”；附三图 | `video.slideshow`；15s、9:16、音乐情绪=热血 | **0** | 默认每图 5s、转场模板、响度预设；先排段和音乐授权/供应商 |
| NL-07 | “把白色背景去了，换成透明，别碰产品边缘”；附产品图 | `image.background_remove`；alpha、产品边缘保护 | **0** | 先显示 mask 和棋盘格；校验 alpha、边缘和产品区像素 |
| NL-08 | “把第 2 镜和第 5 镜换一下，再把旁白换成中文男声”；有分镜项目 | `storyboard.reorder` + `audio.voice_change`；2↔5、zh、男声、非克隆 | **0** | 先显示新顺序和音色卡；本地排序与外部 TTS 分开批准 |
| NL-09 | “把刚才那个成片导出成B站能传的，别压糊”；有已批准成片 | `film.export`；web_high_fidelity、保持源画幅/分辨率 | **0** | 显示编码、CRF、音频、faststart、实际平台参数未核验项；先冻结快照 |
| NL-10 | “照这个参考视频做一个一样的”；附参考视频 | `video.remake_reference`；结构/风格复刻，不是无条件复制 | **1 组**：权利确认、保留元素、目标地区/风格/时长 | 先镜头解析和资产本土化；未确认权利不进入生成 |
| NL-11 | “把我这段录音克隆成主播，以后都替我配音”；附本人录音 | `voice.clone_and_tts`；本人、用途、语言、保留期 | **1 组**收集同意元数据；“以后都”不能推断无限授权 | 先音色用途和授权卡；公众人物/权利不清直接拒绝，不找替代绕过 |
| NL-12 | “把这个产品模型做成能转一圈看的，顺便给我白模”；附单张产品图 | `3d.generate_and_turntable`；GLB + white mesh + orbit MP4 | **0**；真实生成引擎不可用时直接报缺失 | 先检查引擎和尺寸假设；输出前做 GLB、纹理、白模和环绕视频质量门 |

每条必须记录的实际结果字段如下。`question_rounds >= 3`、必要槽位被编造、未预演就产生副作用、最终硬门失败，均判该条不达标。

| ID | 必须通过的产物质量门 | 本轮实际产物与判定 |
|---|---|---|
| NL-01 | PPT 全部硬门 + 每页讲稿 + 时长偏差 ≤10% | 未产生；未验证，不计支持 |
| NL-02 | 时长符合所选目标 ±1 帧；段表完整；全片解码；响度达标 | 未产生；未验证，不计支持 |
| NL-03 | 输出尺寸与批准一致；产品区无未批准内容变化；放大有显式记录 | 未产生；未验证，不计支持 |
| NL-04 | 产品事实引用覆盖 100%；分镜无占位；视频/音频全门通过 | 未产生；未验证，不计支持 |
| NL-05 | “其他别动”区域按批准合同校验；角色版本正确；无未批准上传 | 未产生；未验证，不计支持 |
| NL-06 | 15s±1 帧、9:16、无未批准放大、音乐权利记录、响度达标 | 未产生；未验证，不计支持 |
| NL-07 | alpha 非全 0/全 1；产品区像素不变；边缘无未批准裁切 | 未产生；未验证，不计支持 |
| NL-08 | 顺序只交换 2/5；其余 shot hash 不变；中文 TTS 文本和响度过门 | 未产生；未验证，不计支持 |
| NL-09 | 容器/编码可解码；不缩分辨率；CRF 预设过门；时长不变；faststart | 未产生；未验证，不计支持 |
| NL-10 | 权利记录、参考血缘、分镜/白模对比、全部产物门 | 未产生；未验证，不计支持 |
| NL-11 | 同意元数据完整；用途受控；文本可懂度、响度、人工声音身份复核 | 未产生；未验证，不计支持 |
| NL-12 | glTF Validator 0 error、网格有效、白模独立、环绕视频可解码 | 未产生；未验证，不计支持 |

## 5. 可测质量门

### 5.1 现有基础与目标差异

现有 PPT 审计已检查出界、文字溢出、非预期重叠、遮挡、缺字、静默字体回退、矢量形状偏差、对比度和图片放大，当前阈值为对齐均值 ≤1px、最大 ≤2px、图片放大 ≤1.25。[cite:7] 本轮运行 `test_ppt_audit.py` 为 **17 passed**，`test_meta_clarify_defaults.py` 为 **7 passed**；只证明对应模块，不是全量产品门禁。[cite:7][cite:8]

许愿默认门更严格：位图默认不放大，当前 1.25 只作为既有审计兼容边界；需要超分/放大时必须是独立命令、显式倍率和生成细节声明。现有对比度实现的字号切档也需与 WCAG 规则重新对齐，不直接照抄常量。

### 5.2 产物类型指标

| 类型 | 默认硬门 | 阈值依据与失败处理 |
|---|---|---|
| PPT / PDF | `text_overflow/out_of_bounds/unintended_overlap/occlusion/missing_text/silent_font_fallback/vector_unmatched = 0`；对齐均值 ≤1px、最大 ≤2px；正文默认 ≥18pt、来源注 ≥10pt；无未声明空白页 | 前七项与对齐沿用已测试审计；字号是项目演示预设，不冒充赛事标准。失败定位到 slide/element，修后重渲染 |
| 文本对比度 | 普通文字 ≥4.5:1；大号文字和关键非文本图形 ≥3:1 | 采用 WCAG 2.2 AA 对应规则；实际 render 取色，不只读主题变量。[cite:13] |
| PPT 位图 | 默认 `upscale_factor ≤1.0`；矢量形状偏差按现有门；放大须 `allow_upscale=true` 并记录倍率 | 比现有 1.25 更严格，服务于“别压糊/像素级”目标；超分结果标 generated detail，不能宣称恢复真实细节 |
| 讲稿与内容 | 需要讲稿的内容页覆盖率 100%；估算演讲时长与目标偏差 ≤10%；事实型产品陈述来源覆盖 100% | “能讲的”不是只把段落搬上幻灯片；缺来源的内容不得生成肯定句 |
| 图像 | 可解码；MIME/尺寸/比例与批准一致；透明需求保留 alpha；无未批准裁切；默认不放大 | 解码和尺寸是确定性检查；超分单独审批。编辑不变区域按合同做像素 hash 或差异检查 |
| 蒙版编辑 | mask 尺寸与图像一致、非空、坐标合法；“仅改蒙版”时 mask 外像素 hash 不变 | 全图风格迁移不得错误套用 mask 外不变规则；按编辑模式选择门 |
| 视频 | 全片 ffmpeg 解码 exit 0；流数量/编码/分辨率/fps 符合预设；时长与计划偏差 ≤1 帧；默认不放大源素材；无未声明黑帧/占位帧 | 只证明技术完整，不证明叙事质量。缺帧、dummy、静音占位均阻断最终交付 |
| 高保真视频编码 | `web_high_fidelity` 默认 H.264 CRF ≤18、AAC ≥192kbps、faststart；实际码率写入报告 | CRF 是项目质量预设，不用固定码率冒充画质；平台上限未核验时不得声称满足该平台全部规则 |
| 音频 / 视频响度 | 网络旁白预设 integrated **−16 LUFS ±1 LU**、true peak ≤−1.5 dBTP；采样率 48kHz（随视频） | 用 ITU-R BS.1770 系列算法和 FFmpeg ebur128/loudnorm 实测；−16 是项目网络预设，不是统一行业法律。广播等目标改用其显式 profile。[cite:14][cite:15] |
| TTS / 配音 | 文本必须全部合成； pinned ASR 的归一化字错误率目标 ≤2%；响度过门；无法运行 ASR 时文本保真项标未验证，不能自动判最终通过 | 2% 是项目清晰语音目标，不是跨语言通用标准；音色相似度和“像不像本人”另需人工复核，不编一个通用阈值 |
| 剧本 / 分镜 | schema 无未知字段、未解析占位符=0、实体引用全部存在、每镜有时长/画面/镜头/资产引用；总时长偏差 ≤0.5s；最终无 dummy/placeholder | 保证可执行和可追踪，不用字数或“高级感”评分代替内容审核 |
| 3D / GLB | Khronos glTF Validator **0 error**；mesh≥1；坐标/法线/UV 全为有限数；索引合法；退化面默认 0；外部 URI 全部存在或内嵌；包围盒与批准尺寸偏差 ≤1% | Validator 证明规范一致性，不证明造型美观。3D 打印另加 watertight/manifold 门，不能套到所有白模。[cite:16] |
| 3D 环绕视频 | 帧数/fps/时长符合预设；全片解码；相机不穿过模型；纹理/白模模式与请求一致 | 环绕只是展示产物，不能据此反推源 3D 生成质量 |

### 5.3 门的判定纪律

- `unavailable/not_run/not_evaluated` 不等于 passed；任一硬项未验证，最终状态只能是 `blocked` 或 `review_required`。
- 警告可经人工接受，硬失败不可被“整体看起来不错”覆盖。
- 每个报告记录工具版本、输入 SHA、profile、实测值、阈值、错误位置和时间；重算生成新报告 ID。
- 主观艺术质量、表演、品牌调性和竞赛获奖仍需要人工评审，不用技术门伪造保证。

## 6. 信息架构方案取舍

公开对标只用于确定结构：LibTV 的导演计划审核、角色资产和 3D 预演，以及小云雀的对话/画布、剧本版本、失败分集重试和白模/原片对比，均已纳入对应视图与状态设计；闭源内部实现仍不推断。[cite:22][cite:23][cite:24][cite:25]

| 方案 | 结构 | 优点 | 代价 | 裁决 |
|---|---|---|---|---|
| A. 新增独立 Studio 路由 | 全页创作中心 + 独立导航 | 空间大、容易做三栏 | 与 Chat、Artifacts、MediaEdit、Workbench 重复；命令和状态易分叉 | **不作为本轮主方案** |
| B. 对话 + 右侧 Workbench | 会话负责大白话，session-scoped WishPanel 负责对象和预览 | 复用现有 host、keep-alive、预览、断点和移动模式；单一上下文 | 默认 520px 需要收敛信息密度 | **采用**。[cite:1][cite:2] |
| C. 节点图优先 | 全屏 Comfy 式画布 | 表达复杂依赖和自动接线强 | 普通用户认知成本高；容易把技术 DAG 当愿望本身 | **仅作为“工作流”高级视图** |

选择 B 不代表把全部功能塞入一张小卡。WishPanel 是一个 session 作用域、DOM、keep-alive 的创作面板；不新增产品路由，复用 WorkbenchHost 的 tab、resizer、split/overlay/mobile-dialog 和关闭生命周期。[cite:1][cite:2]

### 6.1 六个视图与一个全局问题抽屉

| 视图 | 主区 | 检查器/抽屉 | 唯一主操作 |
|---|---|---|---|
| 愿望概览 | 原话、解析约束、阶段进度、最近版本、下一最佳动作 | 默认值来源、假设、审批与风险 | `生成预演` 或 `继续下一阶段` |
| 剧本 | 故事设定→分集大纲→正文；版本树与局部 diff | 来源、角色/场景引用、评审意见 | `确认此版本` |
| 分镜 | 稳定 shot ID 的镜头带/网格、时长、状态、预览 | 单镜提示词、镜头/站位、输入输出资产、白模/原片对比 | `确认分镜` 或 `重拍当前镜` |
| 资产 | 角色/场景/道具/图像/视频/音频/3D 分组；current/stale/missing | 血缘、版本、授权、hash、来源任务、缓存位置 | `批准资产` 或 `修复选中项` |
| 工作流 | 高级 typed graph、端口类型、依赖和自动接线 diff | 节点参数、错误、付费边界、执行顺序 | `应用接线预演` |
| 成片 | 播放器、media_edit 时间线、段版本、质量报告 | 导出预设、编码、响度、渲染证据、失败段 | `渲染/导出当前版本` |

全局问题抽屉不是第七个孤岛页面：所有视图共用 `Issue + recoveryAction`，点击只定位到对应对象和命令。任务中心作为抽屉展示队列、租约、remote ID、heartbeat 和日志，不改变当前创作位置。

### 6.2 主操作路径

```text
一句愿望
→ 愿望预演（默认值可追溯）
→ 剧本三阶段与版本确认
→ 分镜/整组预演与逐镜确认
→ 资产生产与授权/质量检查
→ 工作流自动接线（高级用户可改）
→ 段级渲染、质量门、成片导出
```

每个视图只保留一个主按钮，其他动作进入二级菜单或检查器。付费操作绝不因用户点击“继续”而隐式捆绑批准。

## 7. 核心对象模型与权威存储

### 7.1 七个主对象

| 对象 | 必要字段与不变量 |
|---|---|
| **Wish** | `id, session_key, workspace_id, raw_text, intent, constraints, defaults_trace, current_script_id, current_storyboard_id, current_film_id, revision, state, created_at, updated_at`；revision 单调递增 |
| **Script** | `id, wish_id, parent_id, version, language, setting, episodes, scenes, characters, source_refs, content_hash, review_state, state`；版本不可变，改稿新建版本 |
| **Storyboard** | `id, script_id, parent_id, version, aspect_ratio, fps, total_duration, ordered_shot_ids, preview_asset_id, content_hash, state`；只能引用一个已存在剧本版本 |
| **Shot** | `id, storyboard_id, stable_key, order, duration, script_beat, camera, blocking, prompt, negative_prompt, input_asset_refs, output_asset_refs, task_ids, revision, state`；stable_key 不随排序变化 |
| **Asset** | `id, wish_id, kind, role, parent_id, version, artifact_id, path, sha256, mime, dimensions, duration, provider, model, source_asset_ids, provider_request_id, rights, currentness, state`；provider URL 不是资产本体 |
| **Task** | `id, wish_id, subject_type, subject_id, operation, engine, request_key, payload_hash, provider_request_id, attempt_of, lease, heartbeat, timeout_policy, retry_policy, quality_report_id, state, error`；重试新建 attempt，不改写旧历史 |
| **Film** | `id, wish_id, storyboard_id, parent_id, version, media_edit_project_id, media_edit_version, timeline_spec_hash, output_asset_id, export_preset, render_stats, quality_report_id, state`；只指向已验证 media_edit 版本和真实文件 |

### 7.2 支撑对象

- `ProviderRequest`：`registered/submitting/waiting_remote/unknown_remote_acceptance/succeeded/failed`，保存 request key、payload hash、remote ID 和脱敏回执。[cite:19]
- `RevisionSnapshot`：对象类型、对象 ID、版本、父版本、spec hash、创建者和命令 ID。
- `Issue`：稳定错误码、受影响对象、严重度、可读消息、可执行恢复命令和状态。
- `QualityReport`：profile、工具版本、实测值、阈值、证据路径、硬失败和警告。
- `Approval`：plan hash、上传/付费/删除范围、资产 hash、有效期、批准人和消费状态。
- `CommandReceipt`：命令 ID、request key、参数 hash、执行器、终态、产物、错误和 rollback handle。
- `WorkflowNode/WorkflowEdge`：节点类型、端口类型、配置和引用；视觉坐标与执行依赖分开。
- `OutboxEvent`：聚合 revision、事件 ID、目标、投递状态，连接不同权威存储而不做分布式假事务。

### 7.3 每类事实只有一个权威来源

| 事实 | 权威存储 | Wish 侧只保存什么 |
|---|---|---|
| Wish/Script/Storyboard/Shot/Asset 元数据与工作流 | pyengine WishStore（SQLite、迁移、WAL、事务、busy_timeout） | 本体与不可变版本 |
| 执行 DAG、run/step、暂停和恢复 | 现有 Meta Run/Step | run/step 引用与投影，不重写执行史 |
| 外部提交和 remote 对账 | ProviderRequest + 供应商远端状态 | 本地回执和最后一次已核实状态 |
| 剪辑段、渲染缓存和版本 | 现有 Rust `media_edit` 项目文件 | `project_id + version + timeline_spec_hash` 指针。[cite:3] |
| 文件字节和存在性 | Artifacts + 工作区内容寻址字节 | `artifact_id + sha256 + rights/role/血缘` 扩展元数据 |
| 质量结果 | 不可变 QualityReport 文件 + WishStore 指针 | 当前报告 ID 和状态 |
| Workbench tab、宽度、临时选中项 | WebUI store / 明确的 UI 偏好 | 不进入创作工程，除非用户显式保存视图预设 |

WishStore 命令事务同时写 revision 与 outbox；执行器投递事件更新投影，事件 ID 幂等消费。跨 Rust/Python/远端不做假装原子的全局事务，使用 outbox、对账和明确 unknown。

### 7.4 资产、缓存和并发

- 字节进入工作区 CAS；先写 `.partial`，校验 MIME、字节、尺寸/时长和 SHA 后原子改名。任何 dummy、空文件或未完成下载不得登记 ready。现有格式感知 PPTX 交付验证也应在统一质量边界复用。[cite:29]
- 稳定 shot/scene ID 驱动依赖比较和局部重渲；导出冻结 spec 快照，`.partial` 不视为成片。这分别复用 MoneyPrinterTurbo 与 OpenShot 已核实的结构，而不是复制其实现。[cite:18][cite:26]
- 缩略图、波形和转码代理按内容 hash + 工具版本 + 参数派生，可独立 LRU；用户源资产和版本不自动 LRU。
- 版本保留采用显式保留/归档策略；回收站可设 30 天，物理清理由用户批准，不做无差别启动清缓存。
- 用户和 agent 命令都携带 `expected_revision`；冲突返回最新差异。相同 request key 去重，不能用相似自然语言文本代替 key。
- worker lease 有 heartbeat；重启先区分可续远端任务与不可续本地任务，禁止把 running 一律 requeue。

## 8. 状态机与失败补救

### 8.1 对象状态

`failed / cancelled / expired` 是终态但不是成功；`unknown_remote_acceptance / stale / retry_pending / unavailable` 等不得被渲染成完成。

| 对象 | 活跃状态 | 可终止态（含失败终态） | 失败/阻塞及非终态 |
|---|---|---|---|
| Wish | draft → clarifying → planning → review → executing ↔ paused | completed、completed_with_warnings、archived | needs_input、blocked、partial_failed、failed、cancelled |
| Script | draft → generating → review → approved | approved、superseded、archived | needs_input、generation_failed、stale |
| Storyboard | draft → generating → review → approved | approved、superseded | needs_input、generation_failed、stale、incomplete |
| Shot | pending → ready → queued → generating → reviewing → approved → locked | approved、locked、superseded | blocked、failed、cancelled、stale、unknown_remote_acceptance（非终态） |
| Asset | registered → materializing → validating → ready → approved | approved、superseded、trashed | invalid、missing、stale、failed、rights_blocked |
| Task | draft → queued → submitting → waiting_remote → running → validating | succeeded、failed、cancelled、expired | unknown_remote_acceptance、interrupted、retry_pending、quality_failed；失败重试是新 attempt |
| Film | draft → rendering → validating → review → exported | exported、superseded | partial_rendered、render_failed、quality_failed、stale、cancelled |
| ProviderRequest | registered → submitting → waiting_remote | succeeded、failed、cancelled、expired | unknown_remote_acceptance（必须先对账，不是失败终态） |
| QualityReport | queued → running | passed、failed | blocked、unavailable、not_run；均不计 passed |
| Approval | pending → approved → consumed | consumed、rejected | expired、plan_changed；过期需重新预演 |

### 8.2 每段失败时用户看到什么、能怎么补救

| 阶段 | 用户可见内容 | 可执行补救（同样走命令） |
|---|---|---|
| 愿望缺参/歧义 | 一组字段、默认值来源、候选项；原始愿望不丢 | 修改字段、选择候选、保存草稿、取消；不反复单字段追问 |
| 剧本生成失败 | 上一已批准版本、失败阶段、脱敏错误 | 同输入重试、修改资料、回到大纲；不会自动进入付费媒体 |
| 剧本改后分镜过期 | stale 的镜头和来源边 | 只重建受影响镜头、保留手工锁定镜头、查看 diff |
| 单镜供应商拒绝/超时 | shot ID、供应商、remote ID、输入资产、保留结果 | 查询原任务、编辑提示词、queued 取消、重新批准后新尝试 |
| 付费受理 unknown | “可能已提交/计费，结果未知”，不是普通失败 | reconcile 原 request/remote；只有用户确认可能重复才新建付费提交 |
| 下载失败/URL 过期 | 已完成远端状态、未落盘事实、临时文件处理结果 | 沿原 remote 重试下载；过期且不可恢复时人工决定新生成 |
| 资产质量失败 | 具体指标、位置、对比预览和报告 | 修 mask/参数、确定性修复后重验；硬失败不能当最终资产 |
| 多镜部分失败 | 成功镜和失败镜分列，成功结果不隐藏 | 只重试失败 ID；不整批重交，不自动替换 dummy |
| 渲染段失败 | 已缓存段、失败段、耗时和错误 | 只重渲失败段、修改该段 spec、回退到上一版本 |
| 导出失败/取消 | 冻结快照、`.partial` 未作为成片、已有版本 | 同快照重试、换预设新导出、关闭旧产物 |
| 质量门失败 | 每个未过指标的实测值/阈值/位置 | 自动修复仅用于确定性问题；人工修复后重算，警告可审慎接受 |
| 重启/租约丢失 | recovering → resumed/failed 的明确过程 | 可续任务沿 checkpoint 接续；不可续标失败，由用户决定新 attempt。[cite:19] |
| 3D 引擎缺失 | `CAPABILITY_UNAVAILABLE` 和真实依赖 | 配置引擎、改用现有 Blender 手动链；不返回空 GLB 或假白模。[cite:9] |

错误卡统一包含：阶段、对象、发生了什么、保留了什么、哪些未知、下一步主命令、详细脱敏日志。恢复按钮不得调用另一套私有 handler。

## 9. 内置化建议

### 9.1 自研、复用与不采用

| 能力 | 裁决 | 理由与边界 |
|---|---|---|
| Wish 对象、命令总线、NL 收敛、ProviderRequest、质量门、UI bridge | **必须自研** | 这是 Marguerite 的对象/安全/交互合同，现成项目没有可直接替代的一套 |
| `wish-workbench` Meta Skill | **自研，参考 office-automation 写法** | `SKILL.md + scripts/schemas.py + errors.py + 定向测试`；只编排已有 RPC/工具，不重写 DAG。[cite:4] |
| `seedream-image-studio` | **内置适配技能，官方 SDK + 外层合同** | 文/图生图、point/bbox、layer decomposition、非破坏资产；URL 立即落盘，禁止任意 base URL。[cite:20][cite:27] |
| `seedance-video-studio` | **内置适配技能，官方 SDK + 外层合同** | submit/status/reconcile/cancel/download 分离；submit 不自动重试，轮询/下载有界重试。[cite:21][cite:27] |
| `media-quality-gate` | **自研确定性技能** | 扩展已有 PPT 审计到图像、音频、视频、GLB；工具版本和报告落盘，禁止 LLM 自评替代机器测量 |
| `blender-3d-studio` | **内置包装现有 Blender 工具** | 只做白模、场景、机位、关键帧、GLB/环绕导出；text/image-to-3D 另接真实引擎，不伪装内置模型 |
| ComfyUI | **可选外部引擎，直接 HTTP/API，不经陌生 MCP** | 只允许 hash-pinned 工作流和节点白名单；隔离进程、回环、模型/节点许可另审，GPL 集成方式需法律评估 |
| GPT-SoVITS | **可选外部 TTS 引擎，外层加任务/资产合同** | MIT 代码可评估，模型和声音授权另算；不把同步锁/静音停止当任务系统 |
| ElevenLabs 现有 TTS/音乐/克隆 | **复用当前 provider** | 继续强制 `consent_metadata`；增加质量门和统一 ProviderRequest，不另造第二套音频调用 |
| Codex imagegen / BFL 技能 | **借鉴资产纪律和 Webhook，不原样内置** | Codex 运行假设和 BFL 示例付费 POST 重试不适合直接复制。[cite:28] |
| `superproxy/seedance-mcp-server` | **不建议采用** | 无 release/star/license，且 cancel/delete 语义混杂；用官方 SDK。[cite:21] |
| fish-speech、3DGenStudio、ArcReel 代码 | **默认不直接集成** | 分别受 Hosted Service、软件再分发/SaaS、AGPL/NOTICE 约束；只借鉴经核验的机制 |
| ComfyUI-3D-Pack | **不作为默认 3D 引擎** | 宿主/权重复杂、模型许可、固定路径和 dummy 输出风险；只有完成质量与供应链治理后才评估 |

### 9.2 技能结构

每个内置技能沿用以下结构，而不是把逻辑塞入一个长脚本：

```text
SKILL.md                 # 能力边界、审批、超时、错误与示例
scripts/
  schemas.py             # Pydantic extra=forbid + operation 映射 + JSON Schema
  errors.py              # 稳定错误码和脱敏结果
  provider.py            # 官方 SDK/真实执行器，禁止任意 shell
  service.py             # 提交、轮询、下载、原子落盘和回执
  quality.py             # 确定性验证
tests/
  test_<skill>_schema.py
  test_<skill>_transport.py
  test_<skill>_recovery.py
  test_<skill>_quality.py
```

每个入口使用统一 JSON stdin/stdout；成功含 `ok/operation/result/error`，领域失败 `ok:false` 并给稳定 code。密钥只从受控 provider profile 解析，不能由 workspace、资产或用户 prompt 传入。

### 9.3 内置技能超时与审批

| 技能/操作 | 单次预算与长任务规则 | 必须审批的情形 |
|---|---|---|
| Wish/剧本预演 | LLM 120–180s，外层 +30–60s | 外发项目资料；付费文本模型若适用 |
| Seedream 图像 | 生成/编辑 600s 上限；下载另 300s | 上传图片、付费模型、批量、覆盖、图层导出 |
| Seedance submit/status | submit 120s、status 60s；单次 wait 最多 900s，持久任务跨调用继续 | 首次提交、可能重复的新 attempt、上传素材 |
| Seedance download | 600s；`.partial` + ffprobe + SHA 后原子提交 | 覆盖同名资产时另批；不自动覆盖 |
| TTS/克隆 | TTS 180s；克隆提交 120s；长配音转持久任务 | 上传录音、克隆、公众人物、商用用途；授权缺即拒绝 |
| ffmpeg 段/成片 | 段默认 540s、拼接 180s；长导出无进展 600s、总预算默认 3600s | 覆盖、批量、外部素材上传；本地渲染本身按预演 |
| Blender | 外层沿用 900s；生成式 3D 远端任务独立持久化 | 任意脚本、模型下载/安装、外部云 3D、覆盖 |
| 质量门 | PPT 120s、图像 60s、音视频 300s、GLB 120s；长视频最多 1800s | 无付费副作用；读取范围超工作区时需路径授权 |

### 9.4 定向测试清单

- schema 未知字段、越界尺寸/时长、非法坐标、空 mask、路径穿越和任意 URL 拒绝；
- 密钥不进 argv、日志、回执、错误、快照或测试产物；
- 付费 POST 在连接超时、 malformed response、进程崩溃后不自动重交；
- 同 request key 同 payload 去重，同 key 不同 payload 拒绝；
- queued/running/succeeded/failed/expired 的取消语义分别验证；
- 24 小时 URL、下载中断、空文件、错误 MIME、半成品和原子提交；
- 多用户/多窗口 revision 冲突、lease 丢失和重启恢复；
- dummy/placeholder/静音/空 GLB 永远不能满足质量门；
- 12 条自然语言基准逐条记录解析、追问、预演、回执和质量结果；第三轮追问即失败；
- UI 全量动作表与 command registry 做覆盖对账，新增按钮未登记即门禁失败。

## 10. 页面级布局与现有风格衔接

### 10.1 响应式骨架

现有 Workbench 已定义：默认宽 520、最小 360、聊天最小 560、最大视口比例 70%；可用宽度 ≥924px 才 split，721–923px 为 overlay，≤720px 或 coarse-only 为 mobile-dialog。[cite:1]

| 模式 | WishPanel 布局 | 主操作 |
|---|---|---|
| 宽 split（面板内容宽 ≥840px） | 顶部 Wish 标题/revision；阶段轨；主区 60% + 检查器 40%；底部固定主操作 | 主检查并排，工作流可完整显示 |
| 默认 split（360–839px） | 单列：标题 48px、阶段轨 36px、主区滚动、检查器底部抽屉、主操作 56px | 检查器不挤压预览；一屏一个主任务 |
| overlay | 单列全高，保留返回会话的明显入口 | 关闭后恢复原聊天焦点 |
| mobile-dialog | 全宽对话框；阶段轨横向滚动；预览、检查器、问题抽屉分层；触控目标 ≥44px | 主操作固定底部；遵守现有 focus trap/inert。[cite:2] |

### 10.2 信息密度

- 顶部只显示愿望名、当前阶段、revision、运行状态和一个主按钮；供应商、模型、费用、日志收进检查器。
- 镜头卡默认两行：镜号/时长/状态 + 预览；完整 prompt、负向提示词、参考资产和远端 ID 在选中后出现。
- 默认只暴露 5 个以内关键参数；其余按“画面/声音/高级供应商/诊断”分组。模型不兼容参数禁用并解释原因，参考 InvokeAI 的参数门控而不是平铺全部选项。[cite:17]
- 普通主路径不出现节点坐标；工作流视图才显示 graph。自动接线先给增删边 diff，不能直接改工程。
- 错误在对应对象原位显示一行摘要，完整错误和恢复动作进入共用问题抽屉；不能只用 toast 消失。

### 10.3 组件与 token 复用

复用 `WorkbenchHost`、panel registry、keep-alive、`ArtifactCollectionPanel`、artifact preview、`MediaEditPanel` 的版本/段证据、Plan/Meta preflight、DeliveryReceipt 和统一 Icon/i18n。[cite:2][cite:11][cite:12]

颜色、字号、间距、圆角、阴影只使用现有 token 和 `color-mix`；按钮沿用 `btn` 体系；不为许愿台另造紫色渐变、另一套卡片风格或另一套状态色。状态不能只靠颜色，必须有文本/图标。所有新文案进入 i18n，tab 支持方向键，移动对话框维持焦点管理。

### 10.4 结构稿先于视觉稿的理由

当前最大风险不是配色，而是对象权威、命令覆盖、异步终态和失败补救。先固定六视图、检查器、主操作和状态，再做视觉稿，可以避免把“漂亮画布”误当完整产品。视觉稿应在本方案和动作普查评审后再出，不在本轮新增产品页面。

## 11. 后续实现切片与验收

| 切片 | 内容 | 可验证退出条件 |
|---|---|---|
| A. 命令底座 | command registry、catalog/preview/execute、UI bridge、全量动作适配 | 全量动作三分类复核；每个按钮有稳定命令；未登记按钮测试失败；同 key 反例通过 |
| B. Wish 投影 | WishStore、七对象、revision/outbox、ProviderRequest、CLI/IM 同一 schema | 用户+agent 并发冲突不丢修改；重启无重复付费；旧 media_edit/Meta Run 不重写 |
| C. NL 与剧本/分镜 | 默认值溯源、一次缺参、三阶段剧本、稳定 shot、预演 | 12 条基准有真实记录；第三轮追问失败；未预演不产生副作用 |
| D. 媒体与质量 | Seedream/Seedance 适配、资产 CAS、段渲染、质量报告 | 云任务真验收、取消/超时/unknown 反例、段级重渲、硬门失败不交付 |
| E. 高级工作流与多轨 | typed graph、自动接线 diff、多轨/音频/字幕、导出预设 | 拖拽与按钮/口语同命令；接线端口错误可测；版本回退不破坏缓存 |
| F. 3D 与白模 | 先修现有 Blender 管线，再接生成引擎、场景/机位/关键帧和对比 | GLB/白模/环绕真实产物过门；无引擎时明确缺失；无 dummy 成功 |

切片 A–D 形成可用主链，E–F 不阻塞基本愿望到成片。不得在未完成 A/B 时先做全屏画布或 3D 视觉包装。

## 12. 证据缺口

- 动作普查是静态源码证据，不等于每个 RPC 已在真机调用成功；只读、写入、危险动作需要不同隔离环境复验。
- 12 条自然语言基准仅完成预注册，未执行真实 agent、未生成对应产物，因此当前全部记为未验证、不计支持。
- 云模型质量、价格、配额、取消时延和实际商业授权未通过真实账户验证。
- 质量阈值中，WCAG 和测量算法有外部依据；CRF、−16 LUFS、字号、时长容差等是明确的项目默认预设，不是通用行业标准。
- 本轮定向运行 PPT 审计与 Meta 默认值测试，共 **27 项通过**（`27 passed in 3.67s`，2026-11-07）；未运行 `verify.sh --clean --all`，不声称产品全量门禁通过。
- 本设计未修改 `core/src/plan/`、`core/src/guard/`、`core/src/gateway/methods.rs`、`core/src/gateway/chat.rs`，未修改其他产品代码，未 commit。

## Sources

- [cite:1] [workbench/layout.ts](../../../webui/src/workbench/layout.ts)：Workbench 宽度、split/overlay/mobile 断点。
- [cite:2] [WorkbenchHost.vue](../../../webui/src/components/workbench/WorkbenchHost.vue)；[workbench/store.ts](../../../webui/src/workbench/store.ts)；[workbench/types.ts](../../../webui/src/workbench/types.ts)；[AppWorkbench.vue](../../../webui/src/components/workbench/AppWorkbench.vue)。
- [cite:3] [media_edit.rs](../../../core/src/tools/media_edit.rs)：段缓存、版本、回退和真实渲染。
- [cite:4] [office-automation/SKILL.md](../../../pyengine/src/opensquilla/skills/bundled/office-automation/SKILL.md)；[schemas.py](../../../pyengine/src/opensquilla/skills/bundled/office-automation/scripts/schemas.py)；[office_cli.py](../../../pyengine/src/opensquilla/skills/bundled/office-automation/scripts/office_cli.py)；[errors.py](../../../pyengine/src/opensquilla/skills/bundled/office-automation/scripts/errors.py)。
- [cite:5] [clarify_schema.py](../../../pyengine/src/opensquilla/skills/meta/clarify_schema.py#L110-L206)；[types.py](../../../pyengine/src/opensquilla/skills/meta/types.py#L100-L200)；[inputs.py](../../../pyengine/src/opensquilla/skills/meta/inputs.py#L229-L280)。
- [cite:6] [meta/scheduler.py](../../../pyengine/src/opensquilla/skills/meta/scheduler.py#L480-L525)；[meta/replay_safety.py](../../../pyengine/src/opensquilla/skills/meta/replay_safety.py#L1-L180)。
- [cite:7] [ppt_quality/audit.py](../../../pyengine/src/opensquilla/skills/bundled/office-automation/scripts/ppt_quality/audit.py#L17-L20)、[L850-L920](../../../pyengine/src/opensquilla/skills/bundled/office-automation/scripts/ppt_quality/audit.py#L850-L920)；[test_ppt_audit.py](../../../pyengine/tests/test_skills/test_ppt_audit.py)。
- [cite:8] [test_meta_clarify_defaults.py](../../../pyengine/tests/test_skills/test_meta_clarify_defaults.py)。
- [cite:9] [2026-11-07 生成能力实测盘点](../../audit/2026-11-07-generation-capability-inventory.md)：Blender 直接导出与仓库资产管线缺陷。
- [cite:10] [gateway/protocol.rs](../../../core/src/gateway/protocol.rs)；[ACP tools.invoke](../../../core/src/serve/acp/session.rs#L260-L329)；[ToolRegistry](../../../core/src/mcp/registry.rs#L867-L948)；[主 Orchestrator 工具装配](../../../core/src/orchestration/mod.rs#L642-L688)；[Python tools/registry.py](../../../pyengine/src/opensquilla/tools/registry.py#L581-L625)；[tools/visibility.py](../../../pyengine/src/opensquilla/tools/visibility.py#L277-L319)。
- [cite:11] [ArtifactsView.vue](../../../webui/src/views/ArtifactsView.vue#L56-L148)；[ArtifactCollectionPanel.vue](../../../webui/src/components/workbench/ArtifactCollectionPanel.vue)。
- [cite:12] [MediaEditPanel.vue](../../../webui/src/features/media-edit/MediaEditPanel.vue#L1-L220)。
- [cite:13] [W3C WCAG 2.2 Contrast (Minimum)](https://www.w3.org/TR/WCAG22/#contrast-minimum)。
- [cite:14] [ITU-R BS.1770 系列](https://www.itu.int/rec/R-REC-BS.1770)；[ITU-R BS.1864-1](https://www.itu.int/dms_pubrec/itu-r/rec/bs/R-REC-BS.1864-1-202311-I!!PDF-E.pdf)。
- [cite:15] [FFmpeg ebur128](https://ffmpeg.org/ffmpeg-filters.html#ebur128-1)；[FFmpeg loudnorm](https://ffmpeg.org/ffmpeg-filters.html#loudnorm)。
- [cite:16] [Khronos glTF Validator](https://github.khronos.org/glTF-Validator/)；[CLI releases](https://github.com/KhronosGroup/glTF-Validator/releases)。
- [cite:17] [InvokeAI 项目/队列/Canvas 源码证据](01-capability-matrix.md)。
- [cite:18] [MoneyPrinterTurbo 与 OpenShot 源码证据](01-capability-matrix.md)。
- [cite:19] [OpenCreator ProviderRequest 与 ArcReel 重启恢复](01-capability-matrix.md)。
- [cite:20] [火山方舟图片生成 API](https://docs.volcengine.com/docs/82379/1541523)。
- [cite:21] [Seedance 创建任务](https://www.volcengine.com/docs/82379/1520757?lang=zh)；[查询任务](https://www.volcengine.com/docs/82379/1521309?lang=zh)；[取消或删除任务](https://docs.volcengine.com/docs/82379/1521720?lang=zh)。
- [cite:22] [LibTV 官方版本更新](https://www.liblib.tv/feature-updates)。
- [cite:23] [小云雀创作 Agent 画布](https://xyq.jianying.com/tutorials/creation-agent-canvas)。
- [cite:24] [小云雀剧本助手](https://www.xiaoyunque.com/tutorials/short-drama-agent-script-assistant)。
- [cite:25] [小云雀重制转绘](https://www.xiaoyunque.com/tutorials/short-drama-remake)；[3D 导演台](https://www.xiaoyunque.com/tutorials/short-drama-agent-3d-director)。
- [cite:26] [OpenShot 导出与 `.partial`](01-capability-matrix.md)。
- [cite:27] [Volcengine SDK tasks.py](https://github.com/volcengine/volcengine-python-sdk/blob/8be5c6f6c579654fd1fb8ab64b96c0881fb0249c/volcenginesdkarkruntime/resources/content_generation/tasks.py)；[_base_client.py](https://github.com/volcengine/volcengine-python-sdk/blob/8be5c6f6c579654fd1fb8ab64b96c0881fb0249c/volcenginesdkarkruntime/_base_client.py)。
- [cite:28] [Codex imagegen 与 BFL 技能裁决](01-capability-matrix.md)。
- [cite:29] [artifact_validation.py](../../../pyengine/src/opensquilla/artifact_validation.py#L1-L140)：格式感知交付验证。
- [cite:30] [WebUI 动作可寻址性全量普查](03-action-addressability.md)。
