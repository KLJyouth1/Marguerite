# LibTV 启发的 Marguerite 制片工作流增量设计

- 日期：2026-11-24
- 状态：设计已定，待按实施计划执行
- 前置基线：P0 清洁全量门禁已通过（65 项通过、0 失败、0 未验证、0 未运行，直接退出码 0）
- 约束：不 commit、不清理工作树、不删除旧路由或旧页面、不修改未知文件

## 1. 目标与边界

把 LibTV 本地原型中值得借鉴的“常驻画布、场务参数、导演侧栏、技能发现、阶段工作流、设计交接”转化为 Marguerite 现有架构中的真实增量，而不是复制静态页面或制造演示数据。

本增量覆盖：

1. 修复制片台真实持久化与任务恢复缺口。
2. 增强现有导演 Copilot 的技能发现与指令插入。
3. 让工作流节点打开真实 inspector，并补齐统一模态可访问性。
4. 建立 Studio 资产到 Design 的真实深链。
5. 在现有场务参数面板增加参数驱动的 2D 俯视示意图。

本增量明确不做：

- 不新增或删除路由；`/studio`、`/design`、`/task`、`/editor` 保持现有入口。
- 不重做已有 assembly dock；现有排序、预览、manifest 导出和后端 ffmpeg 拼接继续作为唯一装配实现。
- 不虚构通用工作流执行引擎；工作流仍只表达持久化 DAG 和真实节点状态。
- 不虚构独立 Studio Director Agent；Copilot 仍走本地确定性命令解析与现有 Chat。
- 不把 2D 示意图称为 3DBOX；当前没有可验证的 3D viewport，3DBOX 保持“未实现”边界。
- 不复制 LibTV 品牌、静态素材、静态视频或硬编码场景数据。
- 不把人工 QC 勾选描述成模型验收；人工 QC 与 `asset.review` 机器审片继续分开。

## 2. 参考证据与现有能力映射

| 参考模式 | Marguerite 现有事实 | 本增量决策 |
| --- | --- | --- |
| 画布 + 常驻 AI 侧栏 | `StudioView.vue` 已有画布、资产库、Copilot 与 inspector 抽屉 | 保留编排，只补真实技能入口和面板跳转 |
| 场务参数面板 | `StudioStagePanel.vue` 已写回 `shot.stage`，提示词由 `compilePrompt` 投影 | 增加同源参数 2D 示意图，不另建参数真源 |
| 导演对话 | `StudioCopilotPanel.vue` 已有本地分镜命令与 `chat.send` | 增加 `skills.list` 发现和指令插入，不声称技能已执行 |
| Skills 管理 | `/skills` 与 `skills.list` / `skills.get` 已存在 | 复用列表契约；完整管理仍留在 `/skills` |
| 阶段工作流 | `StudioWorkflowPanel.vue` 已有 DAG 规划、连线、删边、状态 | 节点点击打开真实 inspector；模态复用 `useDialogA11y` |
| 设计排版 | `/design` 已有 CRDT 画布、图层、资产搜索和导出 | 增加 Studio 资产深链，使用真实媒体引用和图层 op |
| 装配时间线 | `StudioCanvas.vue` 已有真实 assembly dock 与后端 MP4 拼接 | 不重复造时间线 |
| 3DBOX | 当前只有 2D 参数 inspector，没有 3D 运行时 | 本增量不做 3D，不伪造运行证据 |

静态参考只能证明“页面或控件存在”，不能证明视频、3D 或业务引擎已运行。本设计的产品验收以 Marguerite 的真实测试、持久化数据和浏览器行为为准。

## 3. 真实缺口

### 3.1 数据模型与恢复

- Python assembly 写 `origin: "assembly"`，TS `Asset.origin` 不接受，刷新后误回落为 `upload`。
- `studio.py` 文件头声称进程重启后把 queued/running 任务标为 interrupted，但 `load()` 没有实现。
- 不能把恢复塞进普通 `load()`：运行中任务的 `_mutate()` 也调用 `load()`，会把活跃任务误标中断。
- `setViewport()` 修改画布视口但没有触发既有 600ms 保存通道。
- interrupted 需要成为任务终态，并提供与 failed 相同的重试入口。

### 3.2 工作流与导演

- Workflow 模态自行监听 window Escape，未进入统一对话框栈，缺焦点陷阱与 invoker 焦点恢复。
- 非连线模式点击节点没有行为，没有打开对应真实面板。
- Copilot 没有技能发现；历史读取失败被静默清空。

### 3.3 设计与场务

- Studio 只读取 `?project&asset`；Design 不消费 query，两边没有资产直达深链。
- 场务只有表单和提示词预览，没有同源参数的视觉投影。
- 当前没有 3DBOX 实现。

## 4. 方案

### 4.1 持久化与恢复

**资产来源**

- `Asset.origin` 增加 `assembly`。
- `normalizeProject` 的 origin 枚举与 Python 实际写值对齐。
- `schemaVersion` 保持 1：这是可选枚举扩展，旧项目继续可读。

**任务状态**

- `GenerationJob.status` 增加 `interrupted`。
- `JOB_STATUSES` 与 Python 恢复写值对齐。
- `interrupted` 是非活跃终态；打开恢复后的项目不启动生成轮询。
- `pollOnce()` 发现 queued/running 转为 interrupted 时同样刷新终态并停止轮询。
- Prompt 面板对 failed 与 interrupted 都显示重试；状态文案走 i18n，不直接展示原始枚举。

**一次性启动恢复**

- 新增模块级 `recover_interrupted_jobs(store)`，在 `register_studio_routes()` 创建 store 后、注册路由前调用一次。
- 遍历真实项目 JSON；在每项目锁内把 queued/running 任务改为 interrupted，追加恢复日志，并把对应 shot 标为 failed、workflow generate 节点标为 failed / `JOB_INTERRUPTED`。
- 有变化时递增 revision 并原子写回；无变化不写文件。
- 第二次调用是幂等的，不重复追加日志或递增 revision。
- 普通 `load()` 保持纯读取，避免误伤活跃任务。

**视口持久化**

- `setViewport()` 在合并 viewport 后调用既有 `touch()`。
- 继续使用 600ms 防抖、`pendingRevision` 去重和 `baseRevision` 乐观锁，不新增保存协议。

### 4.2 工作流

- `StudioWorkflowPanel` 使用 `useDialogA11y(modalRef, open, closeFlow)`，移除自有 window keydown。
- 非连线模式点击节点：发出 `inspect { shotId, kind }`，关闭模态，由 `StudioView` 打开对应真实面板。
- 节点映射：
  - script / shot / continuity / sound → stage inspector；
  - prompt / generate / asset / canvas → prompt inspector；
  - review → quality inspector。
- 连线模式行为保持不变；Escape 仍取消连线或关闭模态。
- 不添加“运行工作流”按钮，因为当前后端没有通用工作流执行引擎。

### 4.3 导演 Copilot 与 Skills

- Copilot 增加技能按钮和可搜索列表，按需调用真实 `skills.list`。
- 只展示启用且有名称的技能；描述来自 RPC，不写死技能清单。
- 点击技能把 `使用技能 <name>：<description>` 插入当前草稿，由用户确认后发送。
- UI 明确“插入指令不等于执行”；真正执行仍由现有 Agent 工具链完成。
- 加载失败显示内联错误和重试，同时 `console.error`，不伪装成空列表。
- 历史读取失败显示内联错误和重试，同时 `console.error`；项目切换后过期请求不得覆盖新项目线程。

### 4.4 Studio → Design 深链

- Studio 资产卡片增加“在设计稿中打开”，导航到 `/design?project=<id>&asset=<id>`。
- Design 启动打开真实设计文档后消费 query，通过真实 Studio REST 读取项目和资产。
- 图片资产作为 image layer；视频/音频/其他资产作为真实引用卡，不伪造缩略图。
- 媒体 token 不写入 CRDT。持久化引用使用 `studio://<projectId>/<assetId>`，渲染和 PNG 导出时通过现有 `assetUrl()` 鉴权获取 blob URL，用完撤销。
- layer id 使用 `ref:studio:<projectId>:<assetId>`，同一资产重复打开只选中既有图层，不重复提交 op。
- 资产不存在、项目不存在或媒体不可读时显示真实错误，不创建假图层。

### 4.5 场务 2D 示意图

- 新增纯函数 `stageMapProjection(stage)`，从真实 `shot.stage` 计算：
  - 主体横向位置（left_third / center / right_third）；
  - 朝向箭头（away / three_quarter / toward）；
  - 相机位置与距离标注；
  - key light 方位投影；
  - 高度、焦距、光圈、DOF、移动方式文本。
- `StudioStagePanel` 用 SVG 渲染投影；不改写 stage，也不新增第二套参数状态。
- 图表明确标注“2D 俯视示意，不是 3D viewport”。
- 不引入 3D 引擎、外部模型或静态 LibTV 素材。

## 5. 文件结构

### 后端

- 修改 `pyengine/src/opensquilla/gateway/studio.py`：一次性恢复与路由注册调用。
- 修改 `pyengine/tests/test_gateway/test_studio.py`：恢复、幂等、assembly origin 既有契约回归。

### 制片台前端

- 修改 `webui/src/studio/model.ts`：origin/status 枚举与归一化。
- 修改 `webui/src/studio/store.ts`：视口保存与 interrupted 终态。
- 修改 `webui/src/studio/components/StudioPromptPanel.vue`：状态文案与 interrupted 重试。
- 修改 `webui/src/studio/components/StudioWorkflowPanel.vue`：统一模态与 inspect 事件。
- 修改 `webui/src/views/StudioView.vue`：消费工作流 inspect 事件。
- 修改 `webui/src/studio/components/StudioCopilotPanel.vue`：技能发现、指令插入、历史错误。
- 修改 `webui/src/studio/components/StudioStagePanel.vue`：2D 示意图。
- 修改 `webui/src/studio/components/StudioAssetLibrary.vue`：Design 深链入口。
- 新增 `webui/src/studio/stageMap.ts` 与测试。

### 设计前端

- 修改 `webui/src/design/store.ts`：可幂等引用的图层创建。
- 修改 `webui/src/design/components/LayerNode.vue`：鉴权媒体 blob 解析。
- 修改 `webui/src/design/export.ts`：导出时解析鉴权媒体。
- 新增 `webui/src/design/media.ts` 与测试：`studio://` 引用解析。
- 修改 `webui/src/views/DesignView.vue`：消费 query、错误展示、一次性消费 query。

### 测试与文案

- 新增 Store 持久化、Workflow、Copilot、stageMap、Design 引用测试。
- 扩展 `webui/e2e/studio-selection.spec.ts` 或新增同夹具 e2e，覆盖真实浏览器工作流与 Design 深链。
- 六语言同步新增 `studio.job.status.*`、`studio.copilot.skills*`、`studio.stage.map*`、`studio.assets.openInDesign`、`studio.workflow.inspect*` 及 Design 深链错误文案。

## 6. 验收标准

### 数据与恢复

- 后端 assembly 产物刷新后 origin 仍为 assembly。
- 路由注册会把已落盘 queued/running 任务恢复为 interrupted；shot/workflow 状态一致；revision 只增长一次。
- 普通 load 不改变运行中任务。
- 视口修改后触发防抖保存；冲突仍走现有 409 流程。
- interrupted 任务可重试，旧 attempt 历史保留。

### 工作流

- 打开模态后焦点进入模态；Tab 在模态内循环；Escape 关闭；焦点回到触发按钮。
- 连线、删边、标准规划行为不回归。
- 非连线模式点击节点打开对应真实 inspector，不触发假执行。

### Copilot

- 技能来自真实 `skills.list`；点击只插入草稿，不直接发送。
- 技能加载失败与历史加载失败均可见、可重试、有日志。
- 本地创建分镜与现有 Chat 流不回归。

### Design 深链

- 图片资产形成真实 image layer；视频等形成引用卡。
- CRDT 不包含会话 token。
- 同一资产重复打开不重复建层。
- PNG 导出能解析真实鉴权媒体。
- 错误资产不产生假图层。

### 场务

- blocking、camera、key light 参数变化会改变示意图。
- 表单、提示词编译和持久化仍以 `shot.stage` 为唯一真源。
- 页面明确 2D 边界，不出现 3D 完成声明。

### 全局

- 目标单测、相关组件测试、真实隔离网关 e2e、typecheck/build 通过。
- 新代码完成后重新运行 `CARGO_TARGET_DIR=/e/cargo-target-full bash scripts/verify.sh --clean --all`，取得新的全绿证据；P0 旧证据不能替代。
- `[SKIP]` 不计为通过。

## 7. 回退策略

- 所有改动均为增量：删除新增 UI 入口即回到现有页面，旧路由与旧能力不受影响。
- 持久化枚举扩展向后兼容；恢复只在路由注册时执行，普通读取不变。
- Design 引用使用独立 layer id；新增引用失败不会改写既有文档。
- 如媒体引用解析失败，显示错误并保留引用卡，不写入 token 或伪造图片。
