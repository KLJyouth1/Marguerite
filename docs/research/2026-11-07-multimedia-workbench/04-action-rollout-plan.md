# 动作真实可用性验证与最小命令面接入计划

> 日期：2026-11-07。范围：承接 [03-action-addressability.md](03-action-addressability.md) 的 A=128 / F=1297 / M=579。
>
> 边界：本轮只实测、分组和制定计划，不改产品代码、不 commit。实测未触发付费生成、素材上传、外部浏览器导航、桌面点击或用户文件删除；写入与进程样本均在独立工作区创建并清理。覆盖率是**计划语义覆盖**，不是已实现或已验收比例。

## 1. 128 条 A：真实调用与名义存在必须分开

### 1.1 两个总数字

本轮抽取 **26 个 A 类动作，覆盖 16 个视图/面板**，逐项真实调用并做动作级判定：

| 判定 | 数量 | 含义 |
|---|---:|---|
| **实测可用** | **20** | 真实执行器返回成功，并检查动作语义、文件/状态或组合链结果；不是只看 `ok:true` |
| 前提未满足 | 5 | 调用路径可达，但缺目标对象、真实项目、会话或生产注入；不计实测可用 |
| 调用失败 | 1 | 所选 ACP 运行面没有该工具；主 Orchestrator 另一装配面仍待复验 |
| **名义存在** | **108** | 128 − 20；包括前提未满足 5、调用失败 1、未抽测 102 |

因此，当前可下的结论是：**20 条实测可用，108 条仍是名义存在**。不能把 26 条样本的成功率外推成 128 条的成功率，也不能把未抽测 102 条写成失败。

### 1.2 运行环境与复测

- Rust 侧使用当前工作树执行 `cargo build --locked -p marguerite-core --bin marguerite-core`，独立 `CARGO_TARGET_DIR=E:\cargo-target\action-rollout-plan`，**构建 exit 0，耗时 5m08s**；编译器报告 `core/src/gateway/elevated.rs:81` 一条 `unused_must_use` warning，本轮未改产品代码，未把它写成零警告。
- 新二进制为 `E:\cargo-target\action-rollout-plan\debug\marguerite-core.exe`，mtime **2026-11-07 19:38:40**。经真实 `127.0.0.1:19191` 启动，`ping` 成功，`tools.list` 实测 **75 个工具**；随后同一套 26 动作复测仍为 **20 / 5 / 1**，探针脚本 `UNEXPECTED=[]`、exit **0**。
- Python 侧使用生产 `ToolRegistry`、`AgentRegistry`、`SessionStorage/SessionManager` 和真实工具 wrapper；存储为隔离内存/临时对象，未使用 mock handler。
- 复测末尾 `terminal action=list` 返回“当前没有终端会话”，随后停止本次 ACP 服务。旧二进制预跑与新鲜二进制复跑分类一致，但报告只以新鲜二进制复跑为最终证据。

### 1.3 判定纪律

- `ok:true` 只是传输/执行回执。产物详情不存在、浏览器会话不存在、剪辑项目不存在等，即使某个实现返回空成功，也只记“前提未满足”。
- 组合动作必须走完整链路。SL-03 要求 `artifacts list → write_file → artifacts register`；WB-154 同时验证会话标题列表和全文命中，不用其中一个冒充另一个。
- 写文件样本独立回读内容、移动后检查旧/新路径、删除后检查文件不存在；终端样本先启动 30 秒等待再发 Ctrl+C，最后 kill 清理。
- 敏感回执只保留长度或脱敏摘要，窗口标题、跨会话产物内容不落报告。
- 原始逐项请求与脱敏回执见 [04-runtime-evidence.json](04-runtime-evidence.json)。初次探针脚本曾误把 JSON-RPC `id` 当 `terminal_id`，已保留中间记录但**不计入产品失败**；修正后使用返回文本中的 `term_*` 并重跑。

### 1.4 26 个样本逐项结果

| 动作 | 视图/面板 | 判定 | 实测证据与边界 |
|---|---|---|---|
| AR-01 刷新产物 | ArtifactsView | **实测可用** | ACP `artifacts list` 成功；跨会话内容脱敏 |
| AR-02 产物详情 | ArtifactsView | 前提未满足 | 不存在的产物 ID；只证明错误路径可达 |
| CU-25 窗口列表 | ComputerUseView | **实测可用** | `computer_use window_list` 成功；标题脱敏 |
| TA-02 执行推演 | TacticsView | **实测可用** | 单任务、100 trials、固定 seed 的 `tactics plan` 成功 |
| TA-15 反事实回放 | TacticsView | 前提未满足 | 没有对应 run_id，不拿空回放冒充完成 |
| TB-02 刷新团队 | TeamBoardView | **实测可用** | `team_board members` 返回成功；成员内容脱敏 |
| BC-03 关闭浏览器会话 | BrowserCockpitView | 前提未满足 | 没有已验证 CDP 会话，未触碰真实浏览器 |
| WB-002 新建终端 | WorkbenchAddMenu | **实测可用** | 返回真实 `term_*`，并核验 cwd 为隔离根 |
| TE-06 发送命令 | TerminalView | **实测可用** | 向真实 PTY 写入 `Write-Output 'ACP_PROBE'` |
| TE-08 查询状态 | TerminalView | **实测可用** | 对同一 `term_*` 查询成功 |
| TE-02 中断进程 | TerminalView | **实测可用** | 先运行隔离的 30 秒等待，再发送 Ctrl+C |
| TE-04 终止终端 | TerminalView | **实测可用** | 探针终端确认停止并移除注册 |
| TE-10 指定后端执行 | TerminalView | **实测可用** | `shell_exec` 返回 `ACP_SHELL_PROBE` |
| WE-02 刷新目录 | WorkspaceEditorView | **实测可用** | `list_dir` 返回隔离工作区内容 |
| WE-09 保存当前文件 | WorkspaceEditorView | **实测可用** | `write_file` 后独立读取，内容完全一致 |
| WE-05 打开文件 | WorkspaceEditorView | **实测可用** | `read_file force:true` 返回探针正文 |
| WB-176 Quick Open 检索 | QuickOpen | **实测可用** | `find_files{name:note,max:20}` 找到真实探针文件 |
| FX-03 新建目录 | FileExplorerPanel | **实测可用** | `make_dir handoff` 后目录存在 |
| FX-12 重命名 | FileExplorerPanel | **实测可用** | 旧路径消失、新路径存在 |
| FX-13 永久删除 | FileExplorerPanel | **实测可用** | 仅删除自己创建的探针文件，删除后不存在 |
| MEP-05 回滚剪辑版本 | MediaEditPanel | 前提未满足 | 没有真实剪辑项目/版本，未触发渲染 |
| WB-474 搜索技能注册表 | SkillsRegistryPanel | 调用失败 | ACP 75 工具中无 `search_skills`；主 Orchestrator 未复验 |
| SL-03 写交接单 | useChatSlashCommands | **实测可用** | 三段链全部成功，交接文件真实存在并登记 |
| AG-02 刷新智能体 | AgentsView | **实测可用** | 生产 `AgentRegistry` 返回内置 `main`；非 mock |
| CR-02 刷新自动化 | CronView | 前提未满足 | standalone 注册表没有 scheduler 注入，返回 `Scheduler not available` |
| WB-154 会话/消息搜索 | CommandPalette | **实测可用** | 真实内存 SessionStorage 同时返回标题与 `cerulean` 全文命中 |

## 2. 1297 条 F：先排除不接的，再谈最小命令面

### 2.1 分组口径

按“功能归属的许愿视图 × 核心旅程”机械归组，而不是按现有路由平摊。每条 F 只进一个组、最多由一条命令承接；跨视图共用动作先按 `ui.view.navigate / ui.workbench.control / preferences.set / draft.discard` 归并，避免重复计数。

全量 F 为 **1297**。其中 **1153 条进入候选命令面**，**144 条明确不接**。所以下文同时给两个分母：

- `候选覆盖率 = 已覆盖动作 / 1153`；
- `全量 F 覆盖率 = 已覆盖动作 / 1297`。

机器可复算的分组、命令计数、曲线与 M 明细见 [04-action-groups.json](04-action-groups.json)。

### 2.2 六视图 × 核心旅程

格内为「全部 F / 候选 F」。候选为 0 的旅程仍列出，因为它解释为什么不接；分镜的排序、白模对比及工作流预演在当前 F 中为 0，将作为新领域能力而不是旧按钮适配。

| 视图 | 核心旅程与动作数 | 合计 |
|---|---|---:|
| **愿望概览** | 愿望输入 324/324；导航 52/52；面板 47/47；澄清 42/42；会话/队列 34/34；偏好 32/32；撤销 31/31；视觉不接 55/0；娱乐不接 19/0；凭据不接 15/0 | **651 / 562** |
| **剧本** | 正文 130/130；面板 16/16；知识/记忆/模型上下文 10/10；撤销 4/4；导航 4/4；结构 3/3；偏好 1/1；版本差异 1/1；视觉不接 10/0；凭据不接 7/0；娱乐不接 5/0 | **191 / 169** |
| **分镜** | 镜头参数 11/11；面板 2/2；导航 1/1；撤销 1/1；当前镜预览 1/1；视觉不接 15/0；娱乐不接 7/0 | **38 / 16** |
| **资产** | 预览 28/28；导出/复制 11/11；素材登记 9/9；元数据 5/5；面板 5/5；撤销 3/3；导航 1/1 | **62 / 62** |
| **工作流** | 编排/节点/配置 206/206；工具/任务选择 46/46；面板 18/18；导航 13/13；撤销 9/9；偏好 9/9；视觉不接 6/0；危险不接 1/0 | **308 / 301** |
| **成片** | 导出/分享 21/21；播放 11/11；时间线 7/7；面板 4/4；视觉不接 3/0；娱乐不接 1/0 | **47 / 43** |
| **合计** | — | **1297 / 1153** |

### 2.3 根本不该给 agent 直接调的 144 条

| 类别 | 数量 | 处置 |
|---|---:|---|
| 纯视觉偏好或瞬时状态 | 89 | 滚动、悬停、指针轨迹、光标/选区、动画、主题/壁纸、相机视角等不进入工程命令；面板级语义控制不受此类误伤 |
| 非创作娱乐 | 32 | 游戏、桌宠、岛屿娱乐动作不进入许愿最小命令面 |
| 敏感凭据 | 22 | 密钥、密码、凭据 reveal、邀请码等不开放给模型读取或转述；只允许受控 provider profile 引用 |
| 危险或不可撤销 | 1 | 本地高风险清空名册不接 agent；需要人在界面上明确操作 |
| **合计** | **144** | **不是待接线 backlog，不随覆盖率目标被迫开放** |

F 的定义已经排除了直接后端副作用，所以“危险/不可撤销”数量较少；M 中的高风险动作另在 §3 统计，不能混到这里重复计算。

## 3. 579 条 M：接线、开发、禁模三轨

| 类别 | 数量 | 判定依据 | 后续处置 |
|---|---:|---|---|
| **接线** | **468** | RPC、REST、Tauri、DOM/原生能力或已有工具语义真实存在，缺的是 agent 命令、参数适配、统一回执或许愿 UI | 优先复用真实执行器，不重写领域能力 |
| **开发** | **6** | `BrowserPreviewPanel` 的 071/072/073/074/076/545 全仓无消费 runtime，是死面板而非完整能力 | 实现生产 runtime，或移除死面板；不能用浏览器截图/选择器点击冒充原生预览 |
| **禁模/仅人工** | **105** | 原表明确 `禁模`，或标注不应默认开放/提权须人工 | 不接通用 agent；保留人工、审批或只读证据 |
| **合计** | **579** | — | — |

这里特意修正一个容易误判的口径：ML-01/04、AIE-10 等虽然与现有 agent 工具的参数不完全一致，但前端已有真实 RPC，归入**接线适配**，不是“底层能力从零开发”。反之，BrowserPreviewPanel 没有消费者，才归入开发。

## 4. 22 条命令的边际覆盖曲线

优先级按用户最常说的愿望排序：先说愿望与澄清，再写剧本/分镜，再补素材与工作流，最后时间线、导出和交付；不是按动作数量从大到小排。

| 命令数 | 第 N 条命令 | 累计覆盖动作 | 候选覆盖率 | 全量 F 覆盖率 |
|---:|---|---:|---:|---:|
| 1 | `wish.create` | 324 | 28.10% | 24.98% |
| 2 | `wish.clarify.submit` | 366 | 31.74% | 28.22% |
| 3 | `script.update` | 496 | 43.02% | 38.24% |
| 4 | `storyboard.update` | 507 | 43.97% | 39.09% |
| 5 | `asset.register` | 516 | 44.75% | 39.78% |
| 6 | `workflow.update` | 722 | 62.62% | 55.67% |
| 7 | `film.timeline.update` | 729 | 63.23% | 56.21% |
| 8 | `film.export` | 750 | 65.05% | 57.83% |
| 9 | `asset.preview` | 778 | 67.48% | 59.98% |
| 10 | `ui.view.navigate` | 849 | 73.63% | 65.46% |
| 11 | `ui.workbench.control` | 941 | 81.61% | 72.55% |
| 12 | `ui.session.select` | 975 | 84.56% | 75.17% |
| 13 | `script.structure.update` | 978 | 84.82% | 75.40% |
| 14 | `film.preview` | 989 | 85.78% | 76.25% |
| 15 | `asset.export` | 1000 | 86.73% | 77.10% |
| 16 | `script.context.set` | 1010 | 87.60% | 77.87% |
| 17 | `preferences.set` | 1052 | 91.24% | 81.11% |
| 18 | `workflow.select` | 1098 | 95.23% | 84.66% |
| 19 | `ui.preview.select` | 1099 | 95.32% | 84.73% |
| 20 | `asset.update` | 1104 | 95.75% | 85.12% |
| 21 | `script.compare` | 1105 | 95.84% | 85.20% |
| 22 | `draft.discard` | 1153 | **100.00%** | **88.90%** |

```text
候选覆盖率（每格约 5%）
 1  28.10%  █████▋
 2  31.74%  ██████▍
 3  43.02%  ████████▋
 4  43.97%  ████████▊
 5  44.75%  ████████▉
 6  62.62%  ████████████▌
 7  63.23%  ████████████▋
 8  65.05%  █████████████
 9  67.48%  █████████████▌
10  73.63%  ██████████████▋
11  81.61%  ████████████████▎
12  84.56%  ████████████████▉
13  84.82%  ████████████████▉
14  85.78%  █████████████████
15  86.73%  █████████████████▎
16  87.60%  █████████████████▌
17  91.24%  ██████████████████▎
18  95.23%  ███████████████████
19  95.32%  ███████████████████
20  95.75%  ███████████████████
21  95.84%  ███████████████████
22 100.00%  ████████████████████
```

**读法**：6 条覆盖 62.62% 候选动作，12 条覆盖 84.56%，17 条覆盖 91.24%，22 条覆盖全部 1153 条候选动作；22 条对应全量 F 的 88.90%。这是当前 22 个语义簇的最小候选集，不声称数学上不可能再合并；不把它压成一个无约束的“万能 execute”换取虚假低命令数。

## 5. 第一批 26 条：逐条红绿验收

首批 = 上述 22 条适配命令 + 4 条许愿主链不可缺少、但当前 F 覆盖为 0 的新命令：`storyboard.compare / storyboard.reorder / workflow.validate / delivery.review`。

统一 RED 规则：先写契约测试并在真实旧路径上证明失败，例如 `UNKNOWN_OPERATION`、找不到命令、对象/版本不存在或 UI 无 ack；禁止只写一个没有断言的新测试叫 RED。统一 GREEN 规则：真实 executor + 真实状态/文件回读 + UI bridge ack（涉及 UI 时），不能用 mock 终验；`SKIP` 不算通过。

| # | 命令（覆盖 F） | RED：改前必须复现 | GREEN：改后验收 | 主要热文件/归属 |
|---:|---|---|---|---|
| 1 | `wish.create`（324） | 自由文本只进入 Chat 草稿，无稳定 Wish ID | 同 `request_key` 返回同一 Wish；revision=1；未预演无外部副作用；通用 `chat.send` 不由此冒充已覆盖 | 新增 WishStore/service/schema；`ChatComposer.vue`、`ChatView.vue` |
| 2 | `wish.clarify.submit`（42） | 澄清选择只是组件状态，agent 无法一次提交一组 | 一组字段一次提交；未知字段拒绝；revision 冲突返回差异；不产生第三轮追问 | `meta/clarify_schema.py`、`types.py`、`inputs.py`；Chat clarify 组件 |
| 3 | `script.update`（130） | 正文只存编辑器本地 draft | `base_version` patch 生成不可变新版本；旧版不变；并发冲突不覆盖；来源引用完整 | 新增 ScriptStore；`EditorPanel.vue`、`CodeMirrorEditor.vue` |
| 4 | `storyboard.update`（11） | 没有统一 Shot 对象和稳定 ID | 镜头 patch 产生新 revision；stable_key 不变；只把受影响下游标 stale；未知 shot 报错 | 新增 StoryboardStore；分镜面板；Wish schema |
| 5 | `asset.register`（9） | 附件/素材只有浏览器临时对象或 REST 私有路径 | 临时文件 SHA 去重；`.partial` 不得 ready；rights 必填；路径穿越/空文件拒绝；重复 key 不重复登记 | `useChatAttachments.ts`、`core/src/tools/workbench.rs`、`artifact_validation.py` |
| 6 | `workflow.update`（206） | Line/编排 spec 只在本地，拖拽与按钮无共同命令 | typed JSON Patch 落 revision；同 key 幂等；只改配置不执行；非法节点/未知字段拒绝 | `components/chat/line/*`、`useOrchestrationRuns.ts`、`meta/scheduler.py` |
| 7 | `film.timeline.update`（7） | 时间线段 spec 与 media_edit 版本不统一 | 目标段 spec hash 改变、无关段复用；生成真实 media_edit 新版本；dummy/空段失败 | `core/src/tools/media_edit.rs`、`media.rs`、`features/media-edit/*` |
| 8 | `film.export`（21） | 导出只是浏览器下载，agent 无冻结快照合同 | 冻结版本导出真实文件；ffprobe/时长/分辨率/响度报告齐全；重复 key 返回原 artifact；`.partial` 不交付 | `media_edit.rs`、`MediaEditPanel.vue`、`artifact_validation.py` |
| 9 | `asset.preview`（28） | 通用 blob 预览只有前端 lease，`read_file` 不能覆盖 | UI ack 的 asset ID/revision/blob SHA 一致；无客户端返回 `UI_CLIENT_UNAVAILABLE`；图片/PDF/视频不转文本 | `ArtifactPreviewPanel.vue`、`AppWorkbench.vue`、`workbench/store.ts` |
| 10 | `ui.view.navigate`（71） | agent 只能口头说“打开页面”，无路由 ack | 白名单路由导航成功并返回 ack；未知路由拒绝；返回命令恢复上一页 | `webui/src/router`、导航 store、UI bridge |
| 11 | `ui.workbench.control`（92） | tab、宽度、展开和 provider 清理只有私有 handler | open/activate/close/expand/width 全部 ack；同 ID 幂等；provider dispose 真实完成；禁止任意 CSS selector | `WorkbenchHost.vue`、`workbench/store.ts`、`AppWorkbench.vue` |
| 12 | `ui.session.select`（34） | 当前会话/队列选择只在本地 | 选中真实有权限的 session；当前 Wish/队列投影一致；未知/越权 session 拒绝 | `useSessions.ts`、session store、UI bridge |
| 13 | `script.structure.update`（3） | 角色/规则/验收条款是独立本地 spec | 结构化角色/规则/验收落同一 Script 版本；引用存在；数值范围与未知字段校验通过 | `RosterSheet.vue`、`CriteriaSheet.vue`、`ShapeRail.vue` |
| 14 | `film.preview`（11） | 播放位置与当前 Film 版本无 agent 合同 | 回执包含 film/version/timecode/frame hash；stale 版本禁止作为当前成片预览 | `MediaEditPanel.vue`、预览 provider、UI bridge |
| 15 | `asset.export`（11） | 复制/下载只在浏览器，文件完整性无回执 | 导出 path/text/blob 的 SHA 与源一致；禁止静默放大；覆盖需批准；可复制文本内容一致 | `ArtifactPreviewPanel.vue`、`DeliverablesDrawer.vue`、artifact service |
| 16 | `script.context.set`（10） | 模型/知识/记忆上下文散落本地选择器 | 新上下文快照 pin 模型与知识版本；回执不含密钥；无效引用和跨工作区读取被拒绝 | `core/src/persistence/config.rs`、知识/模型选择器、ScriptStore |
| 17 | `preferences.set`（42） | 非视觉偏好只写 localStorage，无作用域和撤销 | allowlist 内偏好可设置并恢复旧值；视觉/凭据 key 明确拒绝；同值幂等 | `webui/src/stores/app.ts`、设置面板、`core/src/persistence/config.rs` |
| 18 | `workflow.select`（46） | 工具/任务/供应商选择只改过滤和当前项 | 选中项来自动态 catalog；不可用时返回原因；过滤与选择 ack 同源，不猜静态名字 | `ToolsView.vue`、任务/插件面板、catalog service |
| 19 | `ui.preview.select`（1） | 当前预览对象只有组件状态 | 选择真实 shot/asset 并返回 revision ack；对象过期时报 `STALE_OUTPUT` | UI bridge、预览 store、StoryboardStore |
| 20 | `asset.update`（5） | 资产名/角色/授权等元数据无版本命令 | patch 产生新元数据版本，内容 SHA 不变；rights 变更有审计；旧版本可回退 | AssetStore、`core/src/tools/workbench.rs` |
| 21 | `script.compare`（1） | diff 视图只能展示本地状态 | 两个不可变版本生成结构化 diff 和来源边；只读不写；未知版本报错 | ScriptStore、`EditorPanel.vue`、diff UI |
| 22 | `draft.discard`（48） | 取消/重置语义各组件不同，可能误删已批准历史 | 只丢弃指定 scope 的未提交 draft；已批准版本不变；重复 discard 幂等；返回当前 committed revision | Chat/编辑器/各草稿 store、命令总线 |
| 23 | `storyboard.compare`（0，新增） | 没有白模/原片/版本的统一比较对象 | 比较返回两侧真实 asset ID、版本、尺寸和差异；缺资产明确失败；不允许 dummy 白模 | Storyboard/AssetStore、分镜对比视图、Blender bridge |
| 24 | `storyboard.reorder`（0，新增） | 没有可保持缓存身份的镜头排序 | `ordered_shot_ids` 必须是原集合完整排列；stable_key 不变；逆排序可撤回；不错误重渲全部镜头 | StoryboardStore、分镜镜头带、`meta/scheduler.py` |
| 25 | `workflow.validate`（0，新增） | 接线前没有统一 typed-port/DAG/风险校验 | 检出端口类型错误、环、缺输入、付费/上传风险；非法图禁止 execute；报告可定位节点/边 | `meta/scheduler.py`、Line preflight、WorkflowStore |
| 26 | `delivery.review`（0，新增） | 交付回执与质量结果可能分离，未验证也能口头交付 | 硬门全过才可 accepted；`not_run/unavailable` 只能 blocked/review_required；警告接受记录人/理由/hash | `artifact_validation.py`、质量报告、Deliverables UI |

## 6. 热文件与冲突控制

### 6.1 当前工作树已有未提交改动（2026-11-07 `git status --short` 实测）

| 热文件 | 当前状态 | 接入时的冲突控制 |
|---|---|---|
| `core/src/gateway/chat.rs` | **M，已有 WIP** | 首批不把 Wish 主链塞入该文件；只评估薄转发，先确认 WIP 归属 |
| `core/src/gateway/methods.rs` | **M，已有 WIP** | 新命令优先独立模块；注册点保持最小 diff，禁止覆盖现有 hunks |
| `core/src/persistence/config.rs` | **M，已有 WIP** | 偏好与上下文 slice 单独审；密钥字段不进 schema/日志 |
| `core/src/tools/media.rs` | **M，已有 WIP** | 时间线/导出与当前改动逐段对账，不重写动作分派 |
| `webui/src/components/workbench/WorkbenchHost.vue` | **M，已有 WIP** | UI bridge 尽量独立成模块，Host 只保留薄适配；重点回归 tab 生命周期 |
| `webui/src/composables/useSessions.ts` | **M，已有 WIP** | 会话选择不搬移现有恢复逻辑；先加只读契约测试 |
| `webui/src/features/media-edit/MediaEditPanel.vue` | **M，已有 WIP** | 版本/预览按钮只改命令描述绑定，保留已有交互与样式 |
| `webui/src/views/ChatView.vue` | **M，已有 WIP** | 文件巨大且多人热点；不在首批做大段重排，使用独立 command controller |

这些 M 状态只证明“当前有未提交改动”，不证明改动属于本任务线。禁止 checkout/restore/stash 覆盖它们。

### 6.2 结构性热点（本次状态检查未显示 M，也应控制 blast radius）

- `core/src/tools/workbench.rs`、`core/src/tools/media_edit.rs`：产物、media_edit 权威事实，新增命令只能复用，不复制第二套版本/缓存。
- `pyengine/src/opensquilla/skills/meta/scheduler.py`、`clarify_schema.py`、`types.py`、`inputs.py`：Meta DAG 与澄清默认值，修改必须有对应定向回归。
- `webui/src/components/chat/ChatComposer.vue`、`webui/src/composables/chat/useChatAttachments.ts`、`webui/src/components/workbench/AppWorkbench.vue`、`webui/src/components/workbench/ArtifactPreviewPanel.vue`：愿望输入、上传与预览的汇合点。
- `webui/src/components/chat/line/*`、`webui/src/composables/chat/useOrchestrationRuns.ts`：本地编排草稿与真实运行之间的边界。
- 新增文件优先放在独立 `wish-workbench` 技能和独立 UI command bus；热文件只留注册/薄适配，避免 26 条命令同时挤进少数 giant files。

## 7. 执行顺序与退出条件

| 切片 | 命令 | 退出条件 |
|---|---|---|
| A. 契约与回归底座 | 先为 26 条建立 RED；命令 envelope、request key、revision、错误码、UI ack | 26 条 RED 都有旧路径失败证据；测试数据只使用隔离工作区；热文件 WIP 归属已确认 |
| B. 愿望主链 | 1–9、13–16、19–21、23–26 | 一句愿望能贯穿 Wish→Script→Shot→Asset→Film；真实版本/资产/质量报告可回读；无付费副作用 |
| C. UI 最小面 | 10–12、17–18、22 | 页面、Workbench、会话、非视觉偏好、选择与撤销都有真实 ack；144 条禁接项仍不可调用 |
| D. 全量复核 | 26 条全部 GREEN 后 | 覆盖计数不变：1153 候选 F 语义覆盖 + 4 新领域命令；468 接线只计实际完成项，不把计划数写成已接数 |

后续队列必须单独推进，不能借首批曲线宣称全部完成：

1. **102 条未抽测 A**：按 Rust ACP、主 Orchestrator、Python 生产面分别补真实样本；尤其 `kb_* / reuse_search / search_skills / ssh_*` 不得用 ACP 未装配误判为全局失败，也不得继续只靠源码写“可用”。
2. **5 条前提未满足**：建立真实产物、CDP、media_edit、scheduler、tactics run 的隔离 fixture 后重测；缺 fixture 前仍不记实测可用。
3. **468 条 M 接线**：按同一愿望旅程继续接，不追求“全 RPC 暴露”；`chat.send` 需要完整 fork/queue/orchestrate/line/meta 语义，不能用 `sessions_send` 简化冒充。
4. **6 条开发**：先决定实现 BrowserPreviewPanel runtime 还是移除死面板；未决定前保持 M，不在 UI 上做假接线。
5. **105 条禁模与 144 条不接 F**：作为安全验收的反例集合，确保模型无法经新总线绕过。

## 8. 证据与未验证边界

- [03-action-addressability.md](03-action-addressability.md)：2004 条静态动作底表。
- [04-runtime-evidence.json](04-runtime-evidence.json)：26 个样本的请求、脱敏回执、分类与视图覆盖。
- [04-action-groups.json](04-action-groups.json)：六视图旅程、排除项、22 条曲线、579 的分类明细。
- [ACP listener](../../../core/src/serve/acp/listener.rs#L27-L65)、[ACP tools.invoke](../../../core/src/serve/acp/session.rs#L260-L329)、[ACP 生产注册](../../../core/src/cli/program.rs#L1695-L1707)。
- [Python ToolRegistry](../../../pyengine/src/opensquilla/tools/registry.py#L54-L76)、[AgentRegistry](../../../pyengine/src/opensquilla/agents/registry.py#L31-L50)、[SessionManager](../../../pyengine/src/opensquilla/session/manager.py#L562-L599)。
- 计划阶段没有运行 `verify.sh --clean --all`；六命令实施阶段已经运行，结果为 **26 PASS / 8 FAIL / 14 NOT_RUN**，并非全绿，详见 §9.5。没有执行 128 条全量实测，也没有把 22/26 条计划命令写成已全部注册能力。

## 9. 六命令收窄实施与实机验收（2026-11-07）

### 9.1 组合调整与覆盖口径

曲线原前六条是 `wish.create / wish.clarify.submit / script.update / storyboard.update / asset.register / workflow.update`。本轮没有机械照搬：

- `wish.create` 的计划落点包含已有 WIP 的 `ChatView.vue`；`storyboard.update` 与 `asset.register` 还需要新建 Shot/Asset 权威对象和持久化语义，不是先打通桥的最小切片。
- 因此改用次优组合：`workflow.update / script.update / ui.workbench.control / ui.view.navigate / workflow.select / preferences.set`。它们分别落在 `LineComposer`、`CodeMirrorEditor`、Workbench store、Router、`ToolsView` 和用量偏好上，避开既有 WIP 的 `WorkbenchHost.vue`、`EditorPanel.vue`、`stores/app.ts`、`persistence/config.rs`，也不触碰 `plan/runner.rs` 与 `gateway/methods.rs`。
- 按原曲线各命令的边际动作数计算，这组对应 **587 / 1153 = 50.91%** 候选动作、**587 / 1297 = 45.26%** 全量 F；不是原前六条的 62.62%。该百分比只说明命令面归属，**不表示 587 条动作已经逐条验收**。

### 9.2 共用命令包络

调用入口为 `window.MargueriteWorkbenchCommands`，与按钮、自然语言驱动和外部 browser evaluate 共用同一总线。

```ts
{
  command_id?: string
  name: string
  args: Record<string, unknown>
  request_key: string
  dry_run?: boolean
  timeout_ms?: number
}
```

- `request_key` 必填。同一页面生命周期内，同 key 且 `name + args + dry_run` 指纹相同，返回原回执；指纹不同返回 `IDEMPOTENCY_CONFLICT`，不会重复执行。
- `dry_run=true` 返回 `status=preview`；没有专门 preview 的命令也只返回说明，不调用 execute，不变更状态。
- 回执统一为 `ok / command_id / name / status / revision / result / error / rollback / duration_ms`。状态为 `preview / completed / rolled_back / failed`。
- `rollback(command_id)` 是页面内存中的一次性逆操作；刷新后句柄不保留，重复撤销或本来不可撤销返回 `ROLLBACK_UNAVAILABLE`。
- `TIMEOUT` 只表示回执等待超时并标记 `retryable=true`，**不承诺取消已经开始的 adapter**；调用方必须回读状态后再决定是否重试。
- 共用错误还包括 `UNKNOWN_OPERATION / INVALID_PARAMS / INTERNAL_ERROR`；各命令的领域错误见下表。

### 9.3 六条命令契约

| 命令 | 参数与返回 | 领域错误 | 默认超时 | 撤销 |
|---|---|---|---:|---|
| `workflow.update` | `spec: LineSpec`；可选 `expected_revision`（非负整数，放在 args）。返回 `goal / revision`，同值返回 `unchanged=true`；dry-run 另返回本地 `validation` | `UI_CLIENT_UNAVAILABLE / INVALID_PARAMS / REVISION_CONFLICT` | 1000 ms | 有。恢复旧 LineComposer spec，并等待 Vue 更新后返回实际 revision |
| `script.update` | `content: string`；可选 `path / expected_revision`。返回 `path / revision / content_length`，同值返回 `unchanged=true` | `UI_CLIENT_UNAVAILABLE / CAPABILITY_UNAVAILABLE / OBJECT_NOT_FOUND / INVALID_PARAMS / REVISION_CONFLICT` | 1000 ms | 有。恢复活动 CodeMirror 的旧草稿 |
| `ui.workbench.control` | `action=open/close/set_expanded/activate/set_width`，按动作用 `item / item_id / value / width`；返回对应 `item_id / active_item_id / expanded / width` | `DANGEROUS_ACTION_DISABLED / OBJECT_NOT_FOUND / INVALID_PARAMS` | 1500 ms | open、展开、激活、宽度可逆；**close 明确不可撤销**。只允许 dom 的 file/artifact-preview/diff；close 只允许关闭本总线创建的拥有者面板 |
| `ui.view.navigate` | `route` 为站内绝对路径，不允许 query/hash、`..` 或外站；返回 `from / to` | `INVALID_PARAMS` | 3000 ms | 有。返回上一路由 |
| `workflow.select` | 可选 `query / source(all,builtin,mcp) / status(all,enabled,disabled)`；`open_detail=true` 时 `tool_name` 必填。返回 `selected / matched` | `UI_CLIENT_UNAVAILABLE / OBJECT_NOT_FOUND / INVALID_PARAMS` | 1500 ms | 有。恢复旧过滤条件与详情选择；找不到工具时先恢复旧状态再报错 |
| `preferences.set` | `key=usage.range` 时 value 为 `all/7/14/30`；`key=usage.currency` 时 value 为 `USD/CNY`。返回 `key / value / previous` | `SENSITIVE_KEY_FORBIDDEN / KEY_FORBIDDEN / INVALID_PARAMS` | 1000 ms | 有。恢复 previous；有活动视图时更新响应式实例，无视图时直接读写同一 localStorage，撤销时重选当前活动实例 |

除 `close` 外，上述撤销都是状态逆操作，不代表外部副作用补偿；本批没有开放进程、终端、原生面板、导出、上传或凭据写入。

### 9.4 RED → GREEN 与自然语言实机证据

- 六条命令和公共包络的行为测试位于 `webui/src/workbench/commands.test.ts`，不是编译错误冒充 RED。覆盖真实 LineComposer、CodeMirror、Workbench store、Router、ToolsView、用量偏好，以及幂等冲突、dry-run、超时、多消费者卸载和敏感 key 拒绝。
- 无视图偏好用例改前为 `UI_CLIENT_UNAVAILABLE`，实现 storage fallback 后转绿。新增 revision 断言还抓到 `workflow.update` 的真 RED：实际改动后回执仍为 0；等待 Vue 更新后，同一用例取得 `result.revision=1` 与 envelope `revision=1`。
- 最终命令测试：`npm run test:unit -- src/workbench/commands.test.ts` → **12 passed / 0 failed，exit 0**。

自然语言验收使用生产 `AgentRuntime` 把一句原话转成受限 JSON 计划，再经回环 ACP `tools.invoke → browser.evaluate` 调用同一命令总线，没有经过 `plan/runner.rs`：

> 工具页只显示 browser 工具并打开它的详情，然后去用量页把范围设为 30 天。

测试前置独立归一为 7 天；模型计划恰好三条，最终实机回执与页面回读为：

1. `workflow.select`：`ok=true, selected=browser, matched=1`。
2. `ui.view.navigate`：`ok=true, from=/tools?token=nl-six-test-token, to=/usage`；最终 `location.pathname=/control/usage`。
3. `preferences.set`：`ok=true, previous=7, value=30`；最终 localStorage 为 `30`，UsageView 已挂载，实际激活项包含 **`30d`**。

### 9.5 验证结果与不能声称完成的边界

- 定向命令与邻近回归为 28/28；架构守卫链 exit 0。最终单独重跑六命令仍为 12/12。
- 最终全量 WebUI 回归为 **5769 passed / 5 failed / 2 skipped**，另有 `referenceCatalog.test.ts` 一个套件因被测模块缺失而导入失败。失败位于路由基线、ChatComposer references、供应商凭据卡 CSS 和该引用目录 WIP，不在六命令文件内；不能把定向绿写成全量绿。
- 最终 `npx vue-tsc --noEmit` 为 exit 2，5 个错误全部位于既有 WIP 的 `useChatDraftPersistence.test.ts`；本任务不越权修另一工作线。
- `verify.sh --clean --all` 已真实运行并取得 exit 1：**26 PASS / 8 FAIL / 14 NOT_RUN**。阶段 A 的提交一致性检查包含本任务按用户要求保持未跟踪的新命令文件，也包含另一工作线的 `capability_contract.rs`，因此阶段 C 构建与测试被阻断。
- 首次全门禁发现本批 10 条新增硬编码告警；提取具名超时/耗时常量后复扫，本批新增为 0。复扫仍有 1 条新增位于另一 WIP 的 `core/src/memory/short_term.rs`，所以该门禁整体仍为红。
- 其余全门禁失败为既有/并发 WIP 的 CLI 文档漂移、`harness_evo` 接线棘轮、门禁强度、设计权威、断言强度与假数据守卫。**本轮不声称全仓门禁通过，不 commit。**
