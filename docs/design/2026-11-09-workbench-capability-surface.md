# workbench 能力面与仓库资产盘点（2026-11-09）

> 内容：① 给智能体的 `workbench.*` 能力面（参数/权限/确认/降级）；② 为什么"模拟鼠标点击"只能是最后手段；
> ③ 仓库现有视图与组件的复用/缺口清单（带代码位置）；④ 分批落地与门禁。
> 前提：出包冻结期，**不改 `core/`**。
> 关联：[对话页审计](./2026-11-09-conversation-page-audit.md)、[任务工作台信息架构](./2026-11-09-task-workbench-ia.md)。

## 1. 为什么必须是"命令面"而不是模拟点击

智能体要能"切视图、开面板、插素材、定位镜头、导出"，两条路：发命令，或模拟点击。

| 维度 | 命令面（本文） | 模拟点击 |
|---|---|---|
| 稳定性 | 入参是语义（`panel.open{kind:'video-edit'}`） | 依赖像素坐标：窗口尺寸、DPR、主题、语言、字体一变就点空 |
| 幂等 | `request_key` 去重，重复调用只生效一次 | 点两次 = 两个面板，或"开关两下等于没点" |
| 可回滚 | 回执带 `undo`/`revision`（[registry.ts](../../webui/src/workbench/commands/registry.ts) 已实现） | 无回滚概念，只能"再点回去猜" |
| 审计 | 回执含 `duration_ms`、`request_key`、结果码 | 只有坐标与截图，事后无法回答"它做了什么" |
| 权限 | 声明 `requires_confirmation` / `dry_run` / plan-mode 拒绝，在**唯一执行点**拦截 | 点击天然绕过确认门（按钮在哪就能点） |
| 资源竞争 | 不抢占用户输入 | 与真人抢鼠标，误触不可撤销 |
| 失败语义 | 结构化错误码（`PANEL_KIND_UNSUPPORTED` 等） | 失败 = "什么也没发生"，模型会重试到天荒地老 |
| 可测试 | 命令总线已有契约测试（`registry.test.ts` / `install.test.ts`） | 坐标 E2E 极脆 |

**结论**：鼠标点击是"没有 API 的第三方 GUI"的最后手段，不是操作自家工作台的方式。

## 2. 现有命令总线（实测）

三层结构，全部在 `webui/src/workbench/commands/`：

| 文件 | 作用 | 关键能力 |
|---|---|---|
| [types.ts](../../webui/src/workbench/commands/types.ts) | 命令/回执类型 | `name/args/request_key/dry_run/timeout_ms`；回执含 `rollback.available`、`duration_ms`、`revision` |
| [registry.ts](../../webui/src/workbench/commands/registry.ts) | 注册与执行 | 入参白名单（78 行）；`request_key` 必填 + 同键不同 payload → `IDEMPOTENCY_CONFLICT`（83–94）；`dry_run` 预演（102）；回执带 rollback 与 revision（116–119） |
| [install.ts](../../webui/src/workbench/commands/install.ts) | 已注册命令 | `workflow.update`（105）、`script.update`（145）、`ui.workbench.control`（186）、`ui.view.navigate`（249）、`workflow.select`（268）、`preferences.set`（301） |

`ui.workbench.control` 已支持的 action（install.ts:193–236）：
`open` / `close` / `set_expanded` / `activate` / `set_width`；其中 `close` 只允许关闭**本命令总线创建的** item，
其余一律 `DANGEROUS_ACTION_DISABLED`（213 行，理由："其他标签可能含未保存内容"）——这正是"权限在唯一执行点"的雏形。
`install.ts:28` 还有每命令的参数白名单（`keys()`），未知参数直接拒绝。

**冻结期的桥接方式**（不改 core 的两条路）：

1. **L0（现在可做）**：工具结果里携带结构化块 `workbench_ops: [...]`，
   前端在渲染该工具结果时消费（与 `artifact.updated` 的既有模式一致）。
   限制：**仅当 UI 在线时生效**；模型拿不到回执；不能要求用户确认。
2. **L1（解冻后）**：core 注册薄壳工具 `workbench`，经网关把 ops 转发到前端命令总线，把**回执**（含结果码/duration/revision）返回给模型。
   这时"dry_run → 确认 → 执行"的三段式才完整。

本文的能力契约按 L1 写全，L0 只实现其中"无副作用、无需确认"的部分。

## 3. 能力清单

命名空间 `workbench.<verb>`。参数是语义对象，**不允许坐标**（除非显式 `rect` 且属于电脑操控高亮）。

| # | 能力 | 参数 | 副作用 | 幂等键 | 需确认 | Plan 模式 | 无 UI 时 |
|---|---|---|---|---|---|---|---|
| 1 | `workbench.state.get` | `{fields?: string[]}` | 无（只读） | — | 否 | 允许 | 返回 `UI_CLIENT_UNAVAILABLE` |
| 2 | `workbench.view.open` | `{view: 'chat'\|'task'\|'artifacts'\|'settings', params?: object}` | 切换路由 | `request_key` | 否 | 允许 | 同上（内部即 `ui.view.navigate`，已注册） |
| 3 | `workbench.panel.open` | `{kind, payload, target?: 'right'\|'docked'\|'task-canvas', focus?: boolean}` | 打开面板 | `kind+payload` 归一化后 | 否 | 允许 | 同上 |
| 4 | `workbench.panel.activate` | `{item_id}` | 切标签 | 天然幂等 | 否 | 允许 | 同上 |
| 5 | `workbench.panel.close` | `{item_id}` | 关闭（仅自己打开的） | 天然幂等 | 否 | 允许 | 同上 |
| 6 | `workbench.stage.select` | `{task_id, stage_id}` | 画布切阶段 | 天然幂等 | 否 | 允许 | 同上 |
| 7 | `workbench.shot.focus` | `{task_id, shot_id, at_s?: number}` | 时间线定位 + 预览 seek + 对照表高亮 | `task_id+shot_id` | 否 | 允许 | 同上 |
| 8 | `workbench.asset.insert` | `{asset_id\|path, target: {canvas, slot}, mode?: 'reference'\|'copy'}` | **改画布内容**（插入素材/引用） | `asset_id+target` | 否（可 undo） | **拒绝** | 同上 |
| 9 | `workbench.asset.reveal` | `{asset_id}` | 跳到资产库并高亮 | 天然幂等 | 否 | 允许 | 同上 |
| 10 | `workbench.export` | `{format, source, out_path?, options?}` | **写磁盘** | `source+format+revision` | **是** | **拒绝** | 同上 |
| 11 | `workbench.overlay.highlight` | `{rect?\|element_ref?, ttl_ms}` | 显示高亮（仅 computer-use 会话） | 以 `ttl_ms` 自动过期 | 否 | 拒绝 | 静默跳过 |
| 12 | `workbench.session.stop` | `{scope: 'all'\|'task', task_id?}` | **停止执行** | 天然幂等 | **否（安全动作，禁止二次确认）** | 允许 | 由网关直接执行 `desktop.stop` |

**不提供的三类能力（刻意的）**：
- **不提供"写入评审结论"**：评审是人的裁决，模型不能替人签字（与 `AttentionShelf` 的"不在角落里替你决定"一致）。
- **不提供"任意 DOM/坐标点击"**：那等于把模拟点击包一层，见 §6。
- **不提供"改别人任务的状态"**：只能停，不能把失败改成成功。

### 3.1 参数契约示例

```jsonc
// workbench.panel.open
{
  "kind": "video-edit",            // 必须是 WorkbenchPanelKind 白名单
  "payload": { "task_id": "t_01", "version": 3 },
  "target": "task-canvas",
  "focus": false                   // 默认不抢焦点（用户可能在打字）
}
```

```jsonc
// 回执（L1）
{
  "ok": true,
  "cmd": "workbench.panel.open",
  "duration_ms": 42,
  "revision": 17,
  "result": { "item_id": "wb_video_edit_t_01" },
  "rollback": { "available": true }
}
```

## 4. 权限与确认矩阵

| 类别 | 能力 | 策略 |
|---|---|---|
| 只读 | `state.get` | 任意模式；不弹任何确认 |
| 导航 | `view.open` / `panel.open` / `activate` / `close` / `stage.select` / `shot.focus` / `asset.reveal` | 不弹确认；**默认 `focus:false`**，避免抢输入 |
| 组合（可 undo） | `asset.insert` | 执行后给"撤销"入口 5 秒；plan 模式拒绝 |
| 外部写入 | `export` | 必须确认（显示目标路径与预估体积）；plan 模式拒绝 |
| 覆盖层 | `overlay.highlight` | 仅当处于 computer-use 会话；`ttl_ms` 上限 8000；窗口不在前台时不显示 |
| 安全动作 | `session.stop` | **永不确认**；执行即刻生效，回执里报告停掉了几个会话 |

策略判断在**命令总线的单一执行点**（`registry.execute`：入参白名单 + `request_key` 幂等 + 危险动作策略），
不在各画布组件里重复实现——否则又会出现"同一件事两个入口、两套成功条件"（对话页审计 §2 的根因）。
`requires_confirmation` / `plan_mode_denial` 是**新增字段**，现有 registry 只有白名单与危险动作策略，落地时补在类型与执行点各一处。

## 5. 失败码与降级

| 码 | 含义 | 模型应做什么 |
|---|---|---|
| `UI_CLIENT_UNAVAILABLE` | 没有在线 UI（CLI/TUI/远程） | 不要重试；改为在文本里说明"需要打开桌面端" |
| `PANEL_KIND_UNSUPPORTED` | kind 不在白名单 | 查 `workbench.state.get` 返回的可用 kind，选一个 |
| `PANEL_NOT_OWNED` | 试图关闭用户打开的面板 | 改为 `activate` 或放弃 |
| `ASSET_NOT_FOUND` | `asset_id` 无效 | 先 `asset.reveal` 查，再重试 |
| `STALE_REVISION` | 画布内容已被用户改动 | 重新 `state.get`，不要覆盖用户操作 |
| `NEEDS_CONFIRMATION` | 需要用户点确认（L1 才有） | 复述将发生什么，等用户点；**不要绕过** |
| `PLAN_MODE_DENIED` | 计划模式禁止副作用 | 说明需要在执行模式做 |
| `OVERLAY_NO_SESSION` | 无电脑操控会话 | 不要调用 `overlay.highlight` |

## 6. 模拟点击的最后手段

**允许的三个条件（全部满足）**：
1. 目标是**第三方 GUI**，且没有 API/驱动（`desktop_automation/registry.rs` 里没有该 app 的 driver）；
2. 处于**受控的 computer-use 会话**：有独立窗口、常驻浮动条、全局停止；
3. 每步都有 `desktop.action_done` 回执（动作 + 目标元素/bounds + 结果），失败可停。

**禁止**：用模拟点击操作 Marguerite 自己的界面（切面板、开视图、导出）——
那些有命令，用点击只会在主题/缩放/语言变化时静默失效。

## 7. 仓库资产盘点

### 7.1 可直接复用

| 资产 | 位置 | 复用方式 |
|---|---|---|
| 命令总线（幂等/回执/权限/undo） | [webui/src/workbench/commands/](../../webui/src/workbench/commands/) | 扩展新命令，不另起一套 |
| 面板宿主（标签/宽度/生命周期） | [WorkbenchHost.vue](../../webui/src/components/workbench/WorkbenchHost.vue) + [workbench/registry.ts](../../webui/src/workbench/registry.ts) | 画布容器；新增 kind 只需注册 provider |
| 产物预览 / 产物集合 | `components/workbench/ArtifactPreviewPanel.vue`、`ArtifactCollectionPanel.vue` | 画布右栏与证据区 |
| 浏览器预览 + CDP | `components/workbench/BrowserPreviewPanel.vue`、`BrowserCdpPanel.vue`、`browserWorkbenchProvider.ts` | 前端预览与 console 读取 |
| 编辑器（代码/符号定位） | `components/workbench/EditorPanel.vue`、`CodeMirrorEditor.vue`、`editorWorkbenchProvider.ts` | 改动清单点击跳转 |
| 终端 | `components/workbench/TerminalPanel.vue`、`terminalWorkbenchProvider.ts` | dev server 输出/诊断 |
| 任务面板 | `components/workbench/TaskPanel.vue`、`taskWorkbenchProvider.ts` | 任务层侧栏 |
| 任务步骤 / 交付门 | [StepList.vue](../../webui/src/components/task/StepList.vue)、`TaskHeader.vue`、`DeliverableGateCard.vue` | 阶段树的数据源与"交付门"裁决 |
| 产物 chip | [ArtifactChip.vue](../../webui/src/components/chat/turn/tray/ArtifactChip.vue) | L1 唯一引用原子 |
| 视频剪辑面板 | [MediaEditPanel.vue](../../webui/src/features/media-edit/MediaEditPanel.vue) | 视频画布主体（版本/段/计划/渲染证据/回滚） |
| 资产列表 | [ArtifactsView.vue](../../webui/src/views/ArtifactsView.vue) | L3 扩展为网格 + 血缘 |
| 本轮小结（耗时/成本/回滚） | `features/turn-summary/TurnSummaryCard.vue` | 五条共性里的"成本与耗时/可回滚" |
| 缓存条（已实现未挂载） | `components/chat/CacheStrip.vue` | 直接挂到小结卡（纯挂载，无新逻辑） |
| 轮次结果态 | `components/chat/TurnOutcomeStatus.vue`（挂在 `AssistantMessage.vue:39`、`:428`） | 任务卡的状态行可复用其状态词表 |
| 桌面 bounds 与回执 | `core/src/desktop_automation/driver.rs:114`（`Bounds{x,y,width,height}`）、`core/src/gateway/desktop.rs`（`action_done`） | 电脑操控高亮的数据源 |
| 壳窗口与托盘 | `gui/src-tauri/src/lib.rs`（task-overlay / conversation-float / `TrayIconBuilder`） | 电脑操控独立窗口 + 托盘入口 |
| 桌面急停/恢复 | `core/src/gateway/desktop.rs:289–318`（`desktop.stop` 总开关 + 重新开启入口） | `workbench.session.stop` 的落地点 |
| 工具薄壳范式 | `core/src/tools/workbench.rs`（`artifacts.list` / `artifacts.get` / `artifacts.register` / `open_in_system`） | 一律"同源数据"——工具与 UI 读同一张表，不复制 |

### 7.2 缺口（需要新建）

| 缺口 | 新增位置 | 依赖 | 动什么 |
|---|---|---|---|
| 按 `task_id` 寻址任务视图 | `webui/src/composables/task/useTaskRoute.ts` | 前端会话 store（`task_id` 已在事件载荷里，但只用于帧归属） | 前端模型 |
| 阶段树（step.role → 阶段节点） | `webui/src/features/task-canvas/stageMap.ts` | `step_*` 事件 | 纯前端 |
| 任务卡（一任务一卡） | `webui/src/components/chat/TaskCard.vue` | `step_*`/`artifact_updated` | 纯前端 |
| 3D 视口 | `webui/src/features/task-3d/Viewport.vue` | `three@0.185`（已在依赖） | 纯前端 |
| 视频素材箱 / 分镜对照表 | `features/media-edit/MaterialBin.vue`、`ShotSheet.vue` | `media.edit.state` | 纯前端 |
| `frontend-preview` 面板实现 | `components/workbench/FrontendPreviewPanel.vue` + `frontendWorkbenchProvider.ts` | kind 已在 types.ts 声明、**零实现** | 纯前端 |
| 改动清单 / 集群视图 | `features/frontend/ChangeTree.vue`、`ClusterView.vue` | `file_change`、`tool_call` | 纯前端 |
| 电脑操控窗口 + 浮动条 | `views/overlay/ComputerUseOverlayView.vue` + `components/computer-use/ControlBar.vue` | `desktop.*` RPC | 前端 + 壳路由（非导航页） |
| 高亮层（裁剪 + 保留区求差） | `gui/src-tauri/src/windows/highlight.rs` | `Bounds`、DPR | 壳（Rust，非 `core/`） |
| PPT 页网格 | `features/slides/SlideGrid.vue` | `artifact_progress`、`deck` 产物 | 纯前端 |
| 资产身份与血缘 | `webui/src/types/asset.ts` + asset store | `artifacts` 表 | **前端模型新增**（`asset_id`/`derived_from`/`preview_uri`） |

### 7.3 已声明但未实现 / 已实现但未挂载（容易误判的两类）

| 情况 | 位置 | 说明 |
|---|---|---|
| `frontend-preview` | `workbench/types.ts` 的 `WorkbenchPanelKind` | 类型里有，仓库里**0 引用**；不要以为已能用 |
| `CacheStrip` | `components/chat/CacheStrip.vue` | 组件完整，只挂在 `IslandGameView.vue:227`；对话页没有 |
| `MediaEditPanel` 的守卫 | `features/media-edit/noRoute.guard.test.ts` | 锁死"不得成路由/视图"；任务层复用需**显式修改守卫**（决策 D5） |
| FPS 视觉循环 | `core/src/tools/computer_use_loop.rs` | `VisualLoop` 只有测试里的 `ScriptedBackend`，**没有任何生产 `LoopBackend` 实现**，也未注册成工具；能力台账 `tool.fps_assistant` 已由 Real 降为 Narrative（生产实现缺失），不要以为射击操作代理已可用 |

## 8. 分批落地

| 阶段 | 范围 | 为什么先做 |
|---|---|---|
| **P0**（只补落点，不动模型） | 模型/模式/编排入口收口；任务卡（只读）；`CacheStrip` 挂载；消息头状态下沉；电脑操控全局停止按钮 | 全是"已有数据换位置"，风险最低，直接解决"页面没长" |
| **P1**（画布 + 命令面） | `workbench.*` L0（工具结果携带 ops）；前端预览面板；改动清单 + 集群列表（无坐标）；视频素材箱 + 分镜表；PPT 页网格（结构预览） | 复用度最高，不需要 core |
| **P2**（需要解冻或壳改动） | `workbench.*` L1（回执回传模型）；`task_id` 服务端化；PPT 渲染器与视觉校验；presence 光标事件；3D 阶段 API | 每条都依赖 core 或外部渲染器 |

## 9. 门禁与工程约束

- 新增文案一律进 `webui/src/locales/{zh,en}.ts`；`--webui` 的 typecheck 会因缺失 key 失败（`vue-i18n` 严格模式）。
- 新组件只准用设计令牌（`webui/src/styles/tokens.css` 一族），因为 `--webui` 含**令牌登记**检查，硬编码色值会红。
- 新增命令必须带契约测试（参照 `commands/registry.test.ts`）：幂等、权限拒绝、超时、错误码各一条。
- 完成声明前按仓库铁律跑 `bash scripts/verify.sh --clean --all`；本文档只做设计，**不产生**任何 `[PASS]` 证据。
- 文档链接按 `scripts/check-doc-links.py` 校验：本文所有链接必须指向已存在文件，计划中的路径用行内代码。

## 10. 风险

| 风险 | 影响 | 缓解 |
|---|---|---|
| 阶段树依赖 agent 自觉标注 `role` | 阶段名漂移、画布错位 | 每类画布维护受控的 role 枚举；未知 role 落到"其它"且不折叠 |
| `task_id` 语义是"当前活动任务"，一次 run 多子代理时会跳变 | 任务卡可能合并两个任务 | P1 前先与编排层对齐；否则沿用"`task_id` + 首步 title"作为临时键 |
| 视频画布复用 `MediaEditPanel` 触守卫 | 守卫失败 → 门禁红 | 显式改守卫为"两处挂载"，并在提交说明里写清理由 |
| L0 的 ops 无回执 | 模型不知道自己成功没 | 工具结果里返回"已投递/无 UI 丢弃"两种状态，模型据此措辞 |
| 高亮层需要 Rust 改动 | 与"不碰 core"边界相邻 | 只改 `gui/src-tauri`，不碰 `core/`；若壳也冻结则该能力推迟到 P2 |
