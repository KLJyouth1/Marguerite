# MegVideo 视频工作流设计（模块 / 接线 / 数据模型 / UX）

> 日期：2026-11-25
> 状态：**设计稿，未实现。**本文所有目标结构（Sequence / Track / Clip、schemaVersion 2、代理媒体、DAG 节点表）均为规划，仓库里**不存在**对应代码；现有实现只按代码原文描述。
> 范围：只定义 MegVideo（`/studio`）的视频工作流。不修改任何源文件，不新增 RPC，不动 `pyengine/` 与 `core/`。
> 关联：[仓库结构](../../AGENTS.md)；现有制片台数据模型 [model.ts](../../webui/src/studio/model.ts)；后端存储 [studio.py](../../pyengine/src/opensquilla/gateway/studio.py)。

## 0. 口径（先读）

- 【事实】= 本次静态读到代码 / 文档正文，附路径或 URL。
- 【推断】= 基于事实的判断，未运行验证。
- 【未核实】= 查不到、登录墙、或抓到的数据自相矛盾（星数、二手评测数字一律归此类）。
- 本文不写任何 benchmark 数字；只写「判据怎么测」，不写「实测多快」。
- 现有实现的关键事实（逐条可点开核对）：
  - 工程唯一真源是 `projects/<projectId>.json`，`revision` 做乐观锁；媒体在 `projects/<projectId>/assets/<assetId>.<ext>`（[studio.py](../../pyengine/src/opensquilla/gateway/studio.py) 文件头 23–24 行）。
  - 前端数据模型只有 `scenes / shots / assets / jobs / canvas.nodes / workflow.{nodes,edges}`，`SCHEMA_VERSION = 1`（[model.ts](../../webui/src/studio/model.ts)）。
  - 画布是「镜头卡网格 + 首帧接线」两种模式（`flow` / `free`），**没有时间轴、没有播放头、没有轨道**（[StudioCanvas.vue](../../webui/src/studio/components/StudioCanvas.vue)）。
  - 成片只有「按镜头顺序整段拼接」一条路：`POST /api/studio/projects/{id}/assemble`（[api.ts](../../webui/src/studio/api.ts)），后端用 ffmpeg concat 落一个 MP4（[studio.py](../../pyengine/src/opensquilla/gateway/studio.py) 的 `_ffmpeg_concat`）。
  - Rust 侧已有真 ffmpeg 桥：`media`（probe/convert/frames/thumbnail/slideshow/concat）与对话式剪辑 `analyze/plan/cut/render/revise/rollback/state`（[media.rs](../../core/src/tools/media.rs)、[media_edit.rs](../../core/src/tools/media_edit.rs)）。
  - `video_generate` 已有异步轮询与 ffprobe 回读校验（`paramCheck`）（[video_gen.rs](../../core/src/tools/video_gen.rs)）。

## 1. 竞品 / 开源横评

星数取自 `api.github.com`（2026-11-25 抓取）；两个读数明显过期的已标注，不作为判据。

| 项目 | 工作流模型 | 值得抄 | 不该抄 | 星数 / 来源 |
|---|---|---|---|---|
| **ComfyUI** | 有向图。**保存格式**（含 x/y/width、颜色、分组）与 **API 格式**（只有数字节点 id + `class_type` + `inputs`，无布局）分两套；提交走 `POST /prompt`，进度走 `ws://…/ws?clientId=`，结果走 `GET /history/{prompt_id}` | ①「作者图」与「执行图」分离——布局元数据不进执行体；②提交后靠 `executing` 消息判完成，不猜百分比；③节点输入用 `["4", 0]` 这种「上游节点 id + 输出槽」引用，天然是 DAG | ①不允许把 1000+ 节点生态搬进桌面 App；②不抄「一个 workflow.json 自带全部 UI 状态」的耦合 | 148,029（[API](https://api.github.com/repos/Comfy-Org/ComfyUI)）；格式说明见 [Workflow API Format](https://docs.comfy.org/development/api-development/workflow-api-format) / [API Examples](https://docs.comfy.org/development/comfyui-server/api-examples) |
| **Remotion** | React 组件树 + `useCurrentFrame()`，帧号是唯一时间变量；`<Sequence>` 嵌套裁时间 | ①「帧是纯函数」——同一 props + 同一帧必然同一像素，天然可重渲；②禁止 `Math.random()`，随机必须传 seed（官方 system prompt 明确要求）；③参数化视频：props 就是工程文件 | ①不引入 React 运行时到 Rust 侧；②不抄「渲染必须先起 Node 进程」（我们已有 ffmpeg） | 官网自称 73,000+（[remotion.dev/about](https://www.remotion.dev/about)）；GitHub API 读数 21,347 且 `pushed_at=2025-01-22`，与官网冲突 → **星数存疑，未核实** |
| **Motion Canvas** | Generator 函数 `yield*` 描述时间线；场景是代码，不是数据 | ①「时间线 = 一串可中断的动画指令」这个心智；②编辑器与渲染器共享同一份场景代码 | 代码即时间线不适合非程序员导演 | 16,860，但 `pushed_at=2025-02-16`（[API](https://api.github.com/repos/motion-canvas/motion-canvas)）→ 已放缓 |
| **Revideo**（Motion Canvas 分支，仓库已迁到 `midrender/`） | 同上 + 参数化模板 + 浏览器内编辑器 + 服务端渲染 API | ①「模板 + 变量 → MP4」的产品形态，正对 MegVideo「一句话出片」；②渲染与预览共用同一场景描述 | 同 Motion Canvas | 4,231（[API](https://api.github.com/repos/midrender/revideo)） |
| **Editly** | **JSON 编辑规格**：`clips[]`（顺序播放，每 clip 一组 `layers`）+ `transition` + `audioTracks[]` + `defaults` | ①规格即工程文件，人能读、机可校验；②`--fast` 低分辨率预览开关；③流式拼接不吃磁盘 | ①不支持时间轴上重叠的多轨（它是「首尾相接」模型）；②无 undo / 版本 | 5,652（[API](https://api.github.com/repos/mifi/editly)） |
| **OpenTimelineIO** | `Timeline → Stack → Track → (Clip / Gap / Transition / 嵌套 Stack)`；`Clip` 有 `source_range`，媒体有 `available_range` | ①**Gap 是显式对象**——空档不是「缺数据」；②时间用 `RationalTime(value, rate)`，不做浮点秒；③互操作适配器（FCP XML / AAF / CMX3600 EDL） | 不把整棵 OTIO 图当真源；它没有「生成任务」「资产血缘」概念 | 2,117（[API](https://api.github.com/repos/AcademySoftwareFoundation/OpenTimelineIO)）；结构见 [Timeline Structure](https://opentimelineio.readthedocs.io/en/v0.18.0/tutorials/otio-timeline-structure.html) |
| **MLT / Kdenlive** | MLT 是 C 框架；`.kdenlive` 是 MLT XML 的扩展，描述素材与时间线用法 | ①「生产者 → 滤镜 → 消费者」的管线抽象正好映射 ffmpeg filtergraph；②工程文件可被外部编辑器打开（互操作是卖点） | ①XML 工程极难增量写；②LGPL 依赖不进 Rust 主链 | 1,280（[API](https://api.github.com/repos/mltframework/mlt)，`pushed_at=2023` 疑过期）；[MLT XML](https://www.mltframework.org/docs/mltxml/) / [Kdenlive 工程文件](https://docs.kdenlive.org/en/project_and_asset_management/file_management/project_files.html) |
| **GStreamer** | `gst-launch` 一行管线：`src ! decode ! filter ! sink` | ①管线是一等公民、可打印可测试；②「caps 协商」提醒我们：格式不匹配要在节点边界显式声明 | 动态管线 / pad probe 太重，桌面 MVP 不需要 | [gst-launch](https://gstreamer.freedesktop.org/documentation/tools/gst-launch.html)（星数未核实） |
| **FFmpeg filtergraph** | `filterchain`（`,` 分隔）组成 `filtergraph`（`;` 分隔），`-filter_complex` 支持多入多出 | ①**我们的执行底座**：所有确定性算子最终都编译成 filtergraph；②`[in0][in1]overlay=x:y[out]` 就是「节点 + 命名边」 | 不把 filtergraph 字符串直接存进工程（不可增量 diff、无类型） | [ffmpeg-filters](https://ffmpeg.org/ffmpeg-filters.html) / [ffmpeg 文档](https://ffmpeg.org/ffmpeg.html) |
| **Blender VSE** | strip + channel（通道即纵向轨道），支持 meta strip 嵌套 | ①通道模型极简好用；②strip 有「源入点/源出点 + 时间线起点」三件套 | 全功能 NLE 的交互复杂度 | [VSE 手册](https://docs.blender.org/manual/en/latest/video_editing/sequencer/index.html)（正文由前端渲染，**细节未核实**） |
| **Natron** | 节点式合成（类似 Nuke） | 节点图 + 每节点参数面板的范式 | 合成器语义（alpha、色彩空间）不是剪辑 | 官方站 [natron.fr](https://natron.fr/)（星数与细节**未核实**） |
| **PySceneDetect** | 无工作流；`detect-content` / `detect-adaptive` 输出切点 | ①`AdaptiveDetector` 用滚动均值抗快摇误检；②场景检测是「拉片」的第一步 | 不做成独立产品 | 5,567（[API](https://api.github.com/repos/Breakthrough/PySceneDetect)）；[Detectors](https://www.scenedetect.com/docs/latest/api/detectors.html) |
| **LibTV**（LibLibAI） | 未读到官方技术文档。第三方描述：画布式 workspace 把生成「skills」组装成视频，另有 API 供 agent 调用 | ①「AI 导演 Skill 参与创作」的产品叙事；②网页 + 移动数据互通 | 无法核实其内部模型 → 只作产品对标，不抄实现 | 存在性已核实：[liblib.tv](https://www.liblib.tv/wappro)、[Microsoft Store 页](https://apps.microsoft.com/detail/9n7c2h1ld5kq)、[Pexo 评测](https://pexo.ai/blog/what-is-libtv-1029)；功能细节为二手，**未核实** |

**横向结论（【推断】）**：星数最高的两个项目（ComfyUI、Remotion）走的是两条相反的路——ComfyUI 把「图」当一等公民、把 UI 状态单独剥离；Remotion 把「代码」当一等公民、把确定性写进运行时约束。MegVideo 应该同时借两点：**图/时间线是数据（可校验、可 diff），渲染必须是确定性算子**；模型推理节点单独标记为「不确定」，绝不混进可缓存路径。

## 2. MegVideo 目标架构

### 2.1 数据模型：Project → Sequence → Track → Clip → Asset

```text
Project (现有 StudioProject，schemaVersion 升级到 2)
├── brief / scenes / shots        ← 创作意图层（保留现有语义）
├── assets[]                      ← 媒体文件层（现有，含 sha256 / lineage / probe）
├── jobs[]                        ← 生成任务层（现有）
├── canvas                        ← 作者视图（现有，仅 x/y/zoom，不进执行）
└── sequence (新)                 ← 执行/成片层
    ├── fps / canvas{w,h} / durationFrames
    └── tracks[]
        ├── video 轨：clips[]
        ├── title 轨：clips[]（字幕/标题）
        └── audio 轨：clips[]（对白/音乐/环境/音效）
```

**Shot 与 Clip 的关系**（本期最关键的一条口径）：

- `Shot` = **导演语义**：剧本里的一行，有景别、机位、表演、目标时长、连续性契约。1 个 shot 会有 N 次生成（take）。
- `Clip` = **时间线上的一次具体引用**：`assetId` + 源入点/源出点 + 时间线起点 + 速度 + 音量 + 转场。同一个 shot 可以有多个 clip（选不同 take、或同一 take 被切成两段用在片头片尾）。
- 现有 `shot.selectedClipAssetId` 已经是这个绑定的**雏形**（0..1）；`assemble` 接收的 `items[{shotId, assetId}]` 就是「隐式 Sequence」的一次性投影。
- 因此：**shot 不可用于时间轴定位，clip 才可以**。UI 上「拉片表按 shot 排」与「时间线按 clip 排」是两个视图，共用同一批 asset。

```ts
// 目标类型（schemaVersion 2，新增；现有字段不动）
interface Sequence { id: string; name: string; fps: number
  canvas: { width: number; height: number }; durationFrames: number; tracks: Track[] }

interface Track { id: string; kind: 'video' | 'title' | 'audio'; index: number
  clips: Clip[] /* 按 timelineStart 升序，空档由 gap 推出，不落库 */ }

interface Clip { id: string; assetId: string; shotId?: string      // 溯源，可空（导入素材无 shot）
  sourceIn: number; sourceOut: number                              // 单位：帧（序列 fps）
  timelineStart: number; speed: number; volume: number
  transitionIn?: { type: 'cut'|'dissolve'|'fade'|'wipe'; durationFrames: number }
  effects?: string[]; enabled: boolean }
```

- 时间单位：**帧**（整数）+ 序列 fps，导出 OTIO 时转 `RationalTime(v, fps)`。不存浮点秒——浮点秒在多次裁剪后会累积误差，且无法与 ffmpeg 的帧精确行为对齐（【推断】）。
- Gap：不落库。OTIO 要求显式 `Gap`，因此在 `otio.export` 时按相邻 clip 的空隙补齐。
- 为什么保留 `shots[]` 而不是「shot 就是 clip」：现有 9 个 workflow 阶段、质检、连续性、规格锁定（`shot.plan.locks`）全挂在 shot 上；把它们塞进 clip 会让「同一镜头两个 take」共享一份契约的假设崩掉。

### 2.2 执行模型：DAG 节点 = 确定性算子 vs 模型推理节点

两类节点必须**在类型上分开**，因为它们的缓存语义完全相反：

| 类别 | 节点 | 语义 | 缓存 | 重跑结果 |
|---|---|---|---|---|
| 确定性算子 | `op.probe` / `op.trim` / `op.concat` / `op.transition` / `op.overlay` / `op.mix_audio` / `op.frames` / `op.analyze.scene` / `op.export` | 纯函数：`f(输入文件哈希, 参数) → 输出文件` | **内容寻址**，命中即复用 | 字节级相同（同编码器版本下） |
| 模型推理 | `gen.video`（文/图生视频）、`gen.image`（首帧/参考图）、`gen.extend`（续写） | 采样，默认不确定 | **不缓存**，只按 take 归档 | 新 take，不覆盖旧 take |

**关键约束（写进契约，不是建议）**：

1. 确定性算子的缓存键 = `sha256(规范化参数 + 每个输入的 sha256 + 工具版本)`，落 `segments/<hash>.mp4`——这正是 [media_edit.rs](../../core/src/tools/media_edit.rs) 已经实现的 `spec_hash` / `reused` 机制，Phase 2 直接复用，不另造。
2. 模型节点必须落一份**参数快照**：provider / model / endpoint / prompt / size / duration / fps / seed（若上游接受）。现有 `GenerationJob.request.body` 已在记录，UI 缺的是「用这份参数再跑一次」和「锁 seed」。
3. 进度只能是**任务级**：`queued | running | succeeded | failed`。上游大多数不回百分比，现有 `GenerationJob.progress` 在没有上游回报时必须显示「未知」而不是 `0%`（否则就是伪造进度）。
4. 失败分类必须机器可读：`upstream_4xx` / `upstream_5xx` / `timeout` / `param_violation`（ffprobe 实测不符）/ `moderation` / `no_capability`。现有 `video_generate` 已有 `VIDEO_ASYNC_*` 错误码与 `paramCheck`，沿用同一套命名。
5. **不允许**把模型节点放进「命中缓存就跳过」的路径。ComfyUI 的 `executing` 消息只说明节点跑完，不说明参数被遵守；Remotion 的确定性来自「无外部模型」，二者不能混为一谈。

本地模型（ComfyUI + Wan2.1 等）的接入位置【推断】：ComfyUI 只作为一种 **provider 实现**（提交 API 格式 workflow，轮询 `/history`），不作为 MegVideo 的图编辑器。理由：我们自己的 DAG 需要 shot/clip/资产血缘，ComfyUI 的 `workflow.json` 没有这些概念。

### 2.3 存储

| 内容 | 位置 | 现状 |
|---|---|---|
| 工程文件 | `projects/<projectId>.json`（唯一真源，`revision` 乐观锁） | 已有 |
| 原始/派生媒体 | `projects/<projectId>/assets/<assetId>.<ext>` + `lineage.parentAssetId` | 已有 |
| 审片产物 | `projects/<projectId>/review/<runId>/`（report.json / frames.csv / contact sheet） | 已有 |
| 段渲染缓存 | `segments/<spec-hash>.mp4`（工作区级，可跨项目复用） | Rust `media_edit` 已有，**Studio 未接** |
| 代理媒体 | `projects/<id>/proxy/<assetId>.mp4`（540p / crf 30 / 密集关键帧） | **规划（Phase 2）** |

- 单写者：工程文件只由 `pyengine` 的 `StudioStore` 写（原子写 + revision），前端永远不直接落盘。这条保持不变。
- 代理媒体是「播放层」而不是「工程层」：clip 永远指向原片 asset，播放时按 `preferProxy` 开关换 URL；导出永远用原片。
- 媒体去重按 `sha256`（现有 `Asset.sha256`），同一素材被两个 clip 引用不复制文件。

### 2.4 与 Rust 工具面的接线（哪些走谁）

| 能力 | 走哪个工具 | 现状证据 | 缺口 |
|---|---|---|---|
| 文/图生视频 | Studio UI：`POST /api/studio/projects/{id}/jobs`（pyengine 的 `StudioGeneration`）；Agent/Copilot：Rust `video_generate` | [api.ts](../../webui/src/studio/api.ts)、[studio.py](../../pyengine/src/opensquilla/gateway/studio.py)、[video_gen.rs](../../core/src/tools/video_gen.rs) | **双引擎两套 job 形状**：`GenerationJob`（TS）与 `video_generate` 返回体字段不一致 → 需要一份共享 job schema |
| 探测 / 转码 / 抽帧 / 封面 / 拼图 / 拼接 | `media` 的 `probe` / `convert` / `frames` / `thumbnail` / `slideshow` / `concat` | [media.rs](../../core/src/tools/media.rs) | 无 |
| 多段编排 / 裁切 / 变速 / 段级重渲 / 版本回退 | `media` 的 `analyze` / `plan` / `cut` / `render` / `revise` / `rollback` / `state` | [media_edit.rs](../../core/src/tools/media_edit.rs) | **未暴露到 `/api/studio/*`**，Studio 无法调用 |
| 确定性动画（代码/网页/数学/文档） | `code_video` / `web_video` / `manim_video` / `code2video` | [video_gen.rs](../../core/src/tools/video_gen.rs) 的 `VIDEO_FALLBACK_TOOLS` | 未纳入 Studio 的节点类型 |
| 审片量具 | `StudioReview`（review-kit）+ `media probe` | [studio.py](../../pyengine/src/opensquilla/gateway/studio.py) | 结论只挂在 asset 上，未成为「导出前置门」 |
| 场景检测（拉片第一步） | `media` 的 `analyze`（`scene_threshold`） | [media.rs](../../core/src/tools/media.rs) | 有算子，缺「长视频 → 自动建 shot 列表」的编排 |
| 语音识别 / 字幕对齐 | **无** | `media_edit` 明示 `speech.state` 永远 `undetected` 或 `absent` | 需要外部 ASR（Whisper 系）作为可选依赖，且必须标「未检测」 |
| 时间线渲染（转场 / 叠加 / 多轨混音） | **无**（`concat` 只做首尾相接、`-c copy`） | [media.rs](../../core/src/tools/media.rs) 的 `concat` | 必须补 `sequence.render`：编译成 filtergraph |
| OTIO 导出 | **无** | — | 必须补 `otio.export`（为互操作，不为真源） |

【推断】`sequence.render` 与 `otio.export` 是唯一两个「必须新写」的 Rust 侧能力；其余都是「已有算子缺编排」。

## 3. 三期路线（每期带可验收判据）

### Phase 1 — 排片闭环（**不新增任何后端能力**）

做法：把现有 `shots + selectedClipAssetId + assemble` 投影成**只读时间线**，并在前端做「排片 / 核对 / 导出」。

- 时间线视图（只读）：横轴帧刻度，每镜一段，宽度 = `asset.durationSec`（实测值，不是 spec 值）；段间显示 `transitionIn.type`。
- 时长对账：`Σ clip 实测时长` vs `Σ shot.stage.durationSec`，差异逐段显示 `+0.3s` 这类带符号值（现有 `signedSeconds()` 已有此格式）。
- 排片：沿用画布底部 `assembly` 拖拽顺序（现有），补「按镜头序号重排 / 按选中 take 替换」两个纯前端动作。
- 拉片 ↔ 时间线联动：点拉片行 → 时间线定位到该 shot 的首个 clip；点时间线段 → 打开右侧参数面板（现有 `inspect` 事件）。
- 导出：①`marguerite.studio.assembly/v1` manifest（现有 `exportAssemblyManifest`）；②`assemble` 出 MP4（现有）。
- 生成参数卡：把 `job.request.body` 渲染成只读参数表，加「复制为下一次参数」（纯前端）。

**验收判据（全部可在本机复现，且不依赖新接口）**：

1. 10 镜项目：时间线总时长 = `Σ asset.durationSec`（逐段求和，误差 0，仅末位显示舍入）。
2. `assemble` 产出的 MP4，ffprobe 时长与判据 1 的差 ≤ 1 帧（按输出 fps 折算）。
3. 导出 manifest 通过一个新增的**纯解析校验脚本**（只读 JSON、校验 schema 与 segments 非空），且坏 manifest 会红。
4. `git diff` 证明本次**未新增** `/api/studio/*` 路由。
5. 缺 take 的镜头在时间线上显示为「空段」而不是被静默跳过（判据：移除一个 `selectedClipAssetId` 后，总时长减少且出现空段标记）。

### Phase 2 — 真时间线 + 代理 + 段级重渲

- `schemaVersion: 2`：新增 `sequence`；读取 v1 时升级，写回前校验（沿用 `StudioStore` 的 `_validate_*` 风格）。
- 代理媒体：`proxy.build`（media 的 `convert`，540p），播放层切换，导出用原片。
- 段级渲染：把 `media_edit` 的 `spec_hash` 缓存与 `render/revise/rollback` 接到 `/api/studio/*`，clip 级改动只重渲受影响段。
- 撤销/版本：project 级 revision 之外，新增「序列快照」（只存 sequence 的不可变副本），不存媒体。

**验收判据**：

1. 改 1 段（共 8 段）后重渲：`reusedSegments == 7`，总墙钟时间 < 全量重渲的 1/3（量测一次，记录机器配置）。
2. v1 工程打开 → 自动升级 → 保存 → 再读，`shots / assets / continuity / spec` 字段逐一 round-trip 相等（fixture 对比，不等即红）。
3. 代理播放：1920×1080 原片项目的首帧可见时间 < 1s（本地回环，三次取中位数）。
4. `rollback` 到 v1 后，时间线时长与 v1 记录一致（±1 帧）。

### Phase 3 — 推理节点与互操作

- DAG 里加 `gen.*` 节点：首帧 → 视频、视频续写、局部重拍（只新增 take）。
- 审片 gate：`asset.review.verdict.hard_fail` 非空时，导出按钮禁用并给出原因（不是提示，是禁用）。
- 场景检测导入：导入长视频 → `media analyze` → 生成 shot 草稿（标记 `origin: 'detected'`，不自动绑定 take）。
- `otio.export`：`otio_json` 导出，供外部 NLE 打开。

**验收判据**：

1. 局部重拍：旧 take 仍在资产库可回选，新 take 带 `lineage.parentJobId`；时间线未指定 take 时不变。
2. 审片 FAIL 的资产：导出接口返回 4xx 且错误码可读（不是静默跳过该段）。
3. `otio.export` 产物能被 OTIO 的 Python 适配器读回，`Track` 数量、`Clip` 数量与 sequence 一致；Kdenlive 实开作为**加分项**，打不开则如实记「未验证」。
4. 场景检测生成的 shot 都带 `sourceAssetId + 时间窗`，可追溯到原片第几秒。

## 4. 与现有 StudioView 的差距清单

| # | 现状（代码事实） | 目标 | 改动面 |
|---|---|---|---|
| 1 | 只有 `shots/assets/canvas/workflow`，无 Sequence/Track/Clip（[model.ts](../../webui/src/studio/model.ts)） | schemaVersion 2 + `sequence` | `model.ts` 类型与归一化、`studio.py` 校验、迁移函数 |
| 2 | 画布是镜头卡网格 + 首帧接线，无时间轴、无播放头（[StudioCanvas.vue](../../webui/src/studio/components/StudioCanvas.vue)） | 画布之外加时间线视图（不改画布本身） | 新组件 `StudioTimeline.vue` + 灵动岛加第 7 件工具 |
| 3 | 成片只有整段顺序拼接（`assemble`） | 段级 trim / 变速 / 换段 / 转场 | 后端接 `media_edit`，前端加 clip 编辑 |
| 4 | workflow 边只允许同镜头内前向（`connectWorkflow` 用 `workflowStageIndex` 比较） | DAG 可表达跨镜头依赖 | `store.ts` 的校验改「无环 + 类型匹配」，并保留现有防环提示 |
| 5 | 生成任务记录 `request.body`，但无「用同参数重跑 / 锁 seed」 | 参数快照可重放 | `StudioPromptPanel` / 任务卡加动作；provider 不支持 seed 时明确置灰 |
| 6 | 卡片资产条 `preload="none"` 就是为了避免网关限流（代码注释明说）；大素材无代理 | 代理媒体 + 播放层切换 | `proxy.build` + `assetUrl` 加 `variant` 参数 |
| 7 | `media analyze` 有场景切点，但 Studio 无「导入长视频 → 分镜」 | 检测结果落成 shot 草稿 | 新 `POST /api/studio/projects/{id}/detect-scenes`（Phase 3） |
| 8 | 无 ASR；`media_edit` 明示语音状态只能 `undetected/absent`；拉片表 `dialogue` 靠手填（[StudioBreakdownPanel.vue](../../webui/src/studio/components/StudioBreakdownPanel.vue)） | 可选外部 ASR + 词级时间戳对齐到 clip | 新适配器；**无 ASR 时必须继续显示「未检测」** |
| 9 | 资产无 bin / collection，无 EDL/OTIO 互操作 | 导出 OTIO / EDL；资产按 role 分组（现有 `AssetRole` 可复用） | `otio.export` + 资产库分组 |
| 10 | project `revision` 只做并发锁，不是历史版本 | 序列快照 + 回退 | 新存储分支（只存 sequence） |
| 11 | Copilot 的本地解析只能「说一句建 N 个分镜」（[copilot.ts](../../webui/src/studio/copilot.ts)） | 能「按拉片结果排时间线」「按一句话删/换某段」 | `copilot.ts` 加确定性指令 → `store` 动作；抽不出就继续交给聊天 |
| 12 | 台词/声音计划是四轨文本（`AudioPlan`），无真实音轨对象 | 音频轨 = clip 列表（asset + in/out + volume） | Phase 2 起 `AudioStem` 与 audio clip 合一 |

## 5. 不做什么（避免变成半成品 NLE）

- **不做多轨实时合成预览**：预览用「段拼接 + 顺序播放」（现有 `startAssemblyPreview`），逐帧合成留给导出。理由：浏览器里做 GPU 合成等于重写一个 Premiere，收益不成正比。
- **不做关键帧曲线编辑器**：只支持「clip 级参数」（速度、音量、转场时长）。曲线编辑器需要采样模型与插值求值器，且与 ffmpeg 语义不对齐。
- **不做色彩管理与 ACES / LUT 链**：只允许一个 `colorGrade` 字符串进提示词与一个可选的 ffmpeg `eq/curves` 预设（Phase 3 再议）。
- **不做 OFX / 插件市场**：节点类型白名单写死在 Rust 侧（现有 `ACTIONS` 白名单就是正确姿势），新增节点必须过类型校验。
- **不做波纹编辑 / NLE 全套快捷键**：不做「删除后自动前移」这类模式，避免用户在两套心智间切换。
- **不把 ComfyUI 的 workflow.json 当工程文件**：只当 provider 载荷。我们自己的工程文件必须能表达 shot/clip/血缘。
- **不自研编码器 / 不内嵌 FFmpeg 之外的媒体栈**：`media` 已经是真 ffmpeg 桥，够用。
- **不做「自动配乐匹配」**：`media_edit` 已明确只有「用户指定曲目 / 不动音轨」两种，不按情绪猜。
- **不做云端渲染农场**：单机队列 + 并发上限（本地模型 1，云端按 provider 限流）。

## 6. 证据与未核实项

**已核实为「存在」**

- **LibTV**：liblib.tv 站点与 Microsoft Store 条目可公开访问，确为 LibLibAI 的 AI 视频创作平台；Pexo / MagicLight 的第三方评测描述其「画布 + skills + API」形态。**其内部工作流模型、模型清单（如「Seedance 2.5 / H3 / Wan 3.0」这类营销表述）均未核实**，本文不据此设计。
- **ZCode**：`zcode.z.ai` 文档站公开可读（ADE 定位、插件市场、对话分享的权限/有效期选项）。**「分享页」本身需要具体链接，未核实实际可读性与是否需要登录**。
- **Z.ai studio 分享页**：未找到可公开读取的分享页样本，**未核实**。

**查得到但数据自相矛盾**

- **Remotion 星数**：官网 about 页写 73,000+；`api.github.com` 返回 21,347 且 `pushed_at=2025-01-22`（明显过期）。判据取「官网自述」，GitHub 读数记为存疑。
- **MLT 星数**：`api.github.com` 返回 1,280、`pushed_at=2023-07-16`，与 Kdenlive 仍在活跃使用的事实不符，疑为镜像/迁移后的旧仓库。

**抓取失败 / 未核实**

- **Blender VSE**：`docs.blender.org` 手册页由前端渲染，正文未取到；「strip + channel」为通用知识，细节（如 meta strip 行为）**未核实**。
- **Natron**：只确认官网存在，节点模型与维护状态**未核实**。
- **GStreamer 星数**：仓库星数未抓取，**未核实**。
- **Wan2.1 / HunyuanVideo / LTX-Video / Mochi / CogVideoX / AnimateDiff / SVD 在 ComfyUI 中的具体支持形态**：只在第三方教程看到「下载 json 工作流 → 拖进 ComfyUI」这类描述，未逐页核对官方节点仓库；**具体节点名与参数未核实**，本文只用「ComfyUI 把 workflow 存成可复现 JSON」这一条已由官方文档证实的事实。
- **OpenTimelineIO 适配器版本差异**：官方 README 说明 v0.16 之后 PyPI 包只含核心与少数格式，其余适配器需另装；本文未验证本机是否有可用适配器。

**本文中的推断（未验证）**

- 「确定性算子 = 内容寻址缓存键」在 ffmpeg/x264 版本变化时是否字节级稳定：**推断为不稳定**，因此缓存键必须包含工具版本（`media_edit` 的 `spec_hash` 是否已含版本未逐行核对）。
- 「代理媒体能显著降低网关压力」：现有代码注释说明卡片不预载 MP4 是为避免限流，代理后是否足够**未量测**。
- Phase 2 的「< 全量 1/3 墙钟」是**目标值**，不是实测值。

## Sources

- ComfyUI 仓库：<https://api.github.com/repos/Comfy-Org/ComfyUI>
- ComfyUI Workflow API Format：<https://docs.comfy.org/development/api-development/workflow-api-format>
- ComfyUI Server API Examples：<https://docs.comfy.org/development/comfyui-server/api-examples>
- Remotion About（星数自述）：<https://www.remotion.dev/about>
- Remotion 仓库 API：<https://api.github.com/repos/remotion-dev/remotion>
- Remotion 确定性约束（system prompt 文本）：<https://www.remotion.dev/assets/files/system-prompt-2539bc4f04a20c89f7c842818f09af23.txt>
- Motion Canvas 仓库：<https://api.github.com/repos/motion-canvas/motion-canvas>
- Revideo（midrender）仓库：<https://api.github.com/repos/midrender/revideo>
- Revideo 官网：<https://re.video/>
- Editly 仓库：<https://github.com/mifi/editly>（API：<https://api.github.com/repos/mifi/editly>）
- OpenTimelineIO 仓库：<https://api.github.com/repos/AcademySoftwareFoundation/OpenTimelineIO>
- OTIO Timeline Structure：<https://opentimelineio.readthedocs.io/en/v0.18.0/tutorials/otio-timeline-structure.html>
- OTIO 适配器：<https://opentimelineio.readthedocs.io/en/v0.16.0/tutorials/otio-plugins.html>
- MLT 框架：<https://mltframework.org/>、<https://www.mltframework.org/docs/mltxml/>
- Kdenlive 工程文件：<https://docs.kdenlive.org/en/project_and_asset_management/file_management/project_files.html>
- GStreamer gst-launch：<https://gstreamer.freedesktop.org/documentation/tools/gst-launch.html>
- FFmpeg filtergraph：<https://ffmpeg.org/ffmpeg-filters.html>、<https://ffmpeg.org/ffmpeg.html>
- Blender VSE 手册：<https://docs.blender.org/manual/en/latest/video_editing/sequencer/index.html>
- Natron：<https://natron.fr/>
- PySceneDetect 仓库：<https://api.github.com/repos/Breakthrough/PySceneDetect>
- PySceneDetect Detectors：<https://www.scenedetect.com/docs/latest/api/detectors.html>
- LibTV：<https://www.liblib.tv/wappro>、<https://apps.microsoft.com/detail/9n7c2h1ld5kq>、<https://pexo.ai/blog/what-is-libtv-1029>
- ZCode 文档：<https://zcode.z.ai/cn/docs/agents>、<https://zcode.z.ai/cn/docs/plugin>
- WhisperX（词级强制对齐）：<https://arxiv.org/pdf/2303.00747>
- Adobe 代理媒体工作流：<https://helpx.adobe.com/se/premiere/desktop/organize-media/ingest-proxy-workflow/ingest-and-proxy-workflow.html>
