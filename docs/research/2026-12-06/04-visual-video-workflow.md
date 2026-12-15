# 04 · 视觉设计与视频自动化工作流

> 调研日期：2026-12-06（本地 GMT-8）｜方式：只读联网检索 + 只读仓库勘察｜仓库：D:/Downloads/Marguerite
> 证据标记：**✅** 本次直接抓取正文核验｜**◐** 仅二手转述（已注明出处）｜**⚠️** 未证实 / 未找到可核验来源
> 本报告是唯一交付物；调研过程未修改仓库任何既有文件，未运行 cargo / npm / pytest / verify.sh。
> **两条 x.com 帖子（leaf_sanren）在本机网络不可达，本报告未引用其任何内容**（详见 §7）。

## 1. 结论摘要

1. **Editroom 不是"无限画布"，它是 macOS 原生视频编辑器 + 一条 MCP 通道。** ✅ 它没有节点画布；它的稀缺价值是「Magic 自然语言剪辑」+「**Claude / ChatGPT 直接经 MCP 改时间线、各自带自己的 cursor**」+「每次 Magic 编辑可撤销」+「按拍点自动切（cut to the beat）」+「-14 LUFS 响度目标」+「每个片段都转写、全片可搜人物/地点/物体」。**Marguerite 已经把这条机制做出来了**（`webui/src/studio/canvasWorkflow.ts:1-6` 明写"对齐 Editroom 的 Agent 改时间线：命令可逆、可审计、同一节点有写租约，多 Agent 带 cursorId 并行、冲突显式返回"）。**所以差距不在画布交互层，在"模板库 + 参数化 + 批量"这三件套。**
2. **openmotion 存在且可核验，是本主题最值得抄的一个。** ✅ `nexu-io/openmotion`，Apache-2.0（LICENSE 正文已核验），自述"the open-source Claude Motion & CapCut alternative … a full-stack agentic video studio with 300+ Motion.md guides and support for 22 agents"。它的关键发明是 **Motion.md —— 用 Markdown 描述镜头顺序 / 时序 / 转场**，即"文字即工程文件"，配套模板库 + MCP/Skill 分发 + 品牌套件。**Marguerite 若做"一句话出片"，这一层比它的 React Studio 更值得复刻。**
3. **"无限画布 + 视频"在国内外都已是成熟产品形态，可抄点高度一致。** ✅ 国内两家把机制讲得很直白：蝉镜AI 无限画布（文案/图片/声音/视频/数字人同画布、节点+连线、**【智能拉片】**把视频拆成分镜当生成参考、**可从已有内容开分支而不重整素材**、并明说"无限画布不会完全替代视频编辑器"）；无限画布 wuxianhuabuai.com（`init workflow --template=…` 预置 12 节点、`run --batch=8` 批量出图、80+ 开箱模板、图/视频/文字同画布联动）。**共同机制 = 场景卡为中心 + 分支不重算 + 模板即预置节点图 + 批量参数化。**
4. **视频自动化链路的技术栈已经分层清晰，Marguerite 缺的是"接线"而不是"选型"。** ✅ 镜头切分 PySceneDetect（BSD-3，默认 `detect-adaptive`）→ 节奏对齐（拍点 / 响度）→ 字幕 Whisper（MIT）+ WhisperX（BSD-2，词级时间戳 + 说话人分离）→ 剪辑 Auto-Editor（静默/运动自动切，支持 `--edit motion:threshold=0.02`、`--edit audio:-19dB`）→ 渲染 FFmpeg filtergraph / Remotion / MoviePy。Marguerite 已有 `media.rs`（probe/convert/frames/thumbnail/slideshow/concat）、`media_edit.rs`（3098 行）、`media_workflow.rs`（DAG + 证据 + 失败策略）、`ffmpeg_bin.rs`，**但这几段之间没有一条可观测的自动线**。
5. **审美工程化在 Marguerite 已有半成品，正确做法是扩展它而不是另起炉灶。** ✅ `scripts/check-design-authority.py` + `scripts/design-authority-baseline.json` 已经是一套**棘轮式**客观指标门禁（16 项：间距 token 覆盖率 baseline 36%→cap 70%、字号层级 49→9、<11px 字号声明 306→0、动效 >400ms 90→0、!!important 90→84、断点取值 20→4、.modal-overlay 定义文件 7→1 …），语义明写"baseline only ratchets toward the target; worse measurements are never written"。**审美升级 = 给这张棘轮表加指标，不是新写一套评审流程。**
6. **"设计规范 → 智能体可执行约束"的最短路径已被标准化：** W3C **Design Tokens Format Module 2025.10**（分组 / alias / composite token / 花括号引用 / 颜色与尺寸分量引用）✅ + **Style Dictionary**（一份 token 源 → 多平台产物，`source`/`platforms`/`transforms`/`formats`/`buildPath`）✅，可判定性靠 **axe-core**（color-contrast 规则 + "平均自动发现 57% 的 WCAG 问题，其余返回 incomplete 交人工"）✅ 与 **Playwright 视觉回归**（`toHaveScreenshot()`、`threshold` 默认 0.2、`maxDiffPixels`、`stylePath` 滤动态元素、`--update-snapshots`）✅。
7. **3D / 数字孪生的轻量路径在 Marguerite 已有可执行底座，不必碰 TouchDesigner。** ✅ 已有 `core/src/tools/blender.rs`（无头 blender.exe，`probe/run_script/render`，不经 shell、默认 900s、`third_party/blender/**/blender.exe`、`MARGUERITE_BLENDER` 环境变量）+ `blender/asset_pipeline.py` + `island3d/`(three.js)。TouchDesigner ✅ 的三条机制（**数据流"cooking"按需重算**、**参数是节点的输出而非 UI 状态**、**组件算子封装子网络**）用"Blender 出资产 + three.js 预览 + media_workflow 的 DAG"即可复现，而 TouchDesigner 本身是闭源商业授权（许可信息见 §7 ⚠️）。
8. **两条 x.com 帖子未能核验，且本机网络对 x.com 整体不可达。** ⚠️ x.com / twitter.com / r.jina.ai 三条路径在本轮全部失败（连接超时或拒绝），bash 直连网络亦不可用（仅宿主 fetch/search 工具联网）。**本报告没有引用这两条帖子的任何内容**，关于"叶子三人的无限画布视频工作流"的一切表述均来自可核验的第三方产品页（蝉镜AI / wuxianhuabuai / litvid）与开源仓库。

## 2. 逐项调研

### 2.1 无限画布 / 节点式工作流

#### 2.1.1 ComfyUI

| 维度 | 内容 |
|---|---|
| 是什么 | 开源、节点式的视觉 AI 推理引擎与界面。官方定义："ComfyUI is an open source, node-based interface and inference engine for visual AI. You connect models and operations as Nodes in a Workflow to control every step of image, video, audio, and 3D generation." ✅ https://docs.comfy.org/agent-tools |
| 核心机制 | ① **节点 / 连线 / 属性三件套**：node 只做一件事（Load Checkpoint / CLIP Text Encode / KSampler / Save Image），link 传数据且**只有兼容数据类型才能连**（图像输出不能连到期待数字的输入）✅ https://docs.comfy.org/basic-concepts/workflow<br>② **工作流即 JSON 文件**，可与产物分离保存；用内置 save 节点还可把工作流**嵌进输出文件**，拖回画布即恢复 ✅ 同上<br>③ **模板机制**："Workflow → Browse Workflow Templates" 提供可直接跑改的完整示例，并提示下载所需模型 ✅ 同上<br>④ **Export (Workflow Image)**：把画布导出成 PNG 且工作流内嵌在图里，"任何图片查看器都能打开，仍能载回画布"，需前端 ≥ 1.61.4 ✅ 同上<br>⑤ **App Mode**："The most sophisticated workflows can be exposed through a simple UI thanks to App Mode." ✅ https://raw.githubusercontent.com/comfyanonymous/ComfyUI/master/README.md<br>⑥ **Agent 接入面四件套**：Comfy MCP（本地或 Cloud）、Comfy Agent（内置助手，Cloud 上已 GA）、Comfy CLI（"generate from scripts, CI, or batch jobs"）、Comfy Router（一把 key 调闭源前沿模型）、Comfy Registry（自定义节点公共索引）✅ https://docs.comfy.org/agent-tools<br>⑦ 本地推理：异步权重流式加载，"as low as 4GB vram + 8GB ram" ✅ README<br>⑧ 模型覆盖：图像（SDXL / SD3.5 / Flux.1 / Flux.2 / Chroma / Ideogram 4 / Seedream / Kling 侧等）、图像编辑（Flux Kontext 等）、视频（Wan 2.1/2.2、LTX-Video 2/2.3、HunyuanVideo 1.5、CogVideoX、Cosmos Predict2、Mochi、Bernini-R）、音频、3D ✅ README |
| 可借鉴点 | **①「作者图 / 执行图」分离**（布局元数据不进执行体）；② **执行进度靠消息判定而非猜百分比**；③ **节点输入用"上游 id + 输出槽"引用，天然是 DAG**；④ **模板 = 预置图 + 提示所需模型**；⑤ **工作流可嵌进产物**（产物自带复现路径）；⑥ **同一份图暴露为简单 UI（App Mode）**——这正是"专业流程 / 普通人入口"分层 |
| 局限 | GPL-3.0 ✅（https://api.github.com/repos/Comfy-Org/ComfyUI 的 license.spdx_id = "GPL-3.0"）→ **不可作为链接库进 Marguerite 的 Rust 主链**，只能当独立进程 / 独立服务调用；节点生态体量巨大（GitHub 星数 148,029 —— ⚠️ 该数字来自本仓既有文档 docs/design/2026-11-25-megvideo-workflow.md 于 2026-11-25 调 GitHub API 的读数，**本轮 API 限流未复测**） |
| 许可证 | **GPL-3.0** ✅（GitHub API 核验） |

#### 2.1.2 Editroom

| 维度 | 内容 |
|---|---|
| 是什么 | macOS 原生视频编辑器，**开源、非"无限画布"**。自述："Fast and powerful video editing for Mac. Free, open source, and always yours." 7.5 MB 应用，4K 实时、不用代理不缓冲 ✅ https://raw.githubusercontent.com/robbietilton/Editroom/main/README.md |
| 仓库事实 | `robbietilton/Editroom`，Swift，**2127★**，created 2026-11-16，homepage https://robbietilton.com/editroom ✅ https://api.github.com/repos/robbietilton/Editroom |
| 核心机制 | **编辑**：任意格式（iPhone/Canon/Sony/Nikon/Fuji，macOS 打不开的 MXF/MKV/WebM 也收）、标记与 in/out、split / ripple delete / close gaps / detach audio / duplicate / freeze frame / reverse、多轨文字与纯色、可改键位<br>**颜色**：自载 LUT 或选 look，再微调曝光/对比度/白平衡/饱和度；**分级可从一段复制到另一段**<br>**速度与转场**：speed ramps（局部慢放再平滑回正）、dissolve / dip to black / wipe、音画淡入淡出（可选曲线）<br>**音频**：**"Cut to the beat: cuts land on the beat of your music automatically"**、每轨 solo/mute/电平与波形、跨片段均衡<br>**导出**：**响度目标（-14 LUFS 等）**、任意画幅（一次剪辑导出竖版/方版/横版并选"什么留在画面里"）<br>**查找**：按人物/地点/物体搜（"beach, car, night, laughing, dog…"），**每个片段都被转写**，所以能搜"说了什么"<br>**Magic**："Say what you want, and watch it get cut." 示例指令 *"Make an intro montage from the best moments. Cut to the beat. Slow-mo on @birthday-party when cake is thrown"*，执行方可选 Claude（走 Claude 订阅）/ ChatGPT（走 ChatGPT 订阅）/ Local（Apple 端侧模型，macOS 26+）；**用 @ 引用片段、用 @playhead 指向播放头；每一次 Magic 编辑都可撤销**<br>**Agent 通道**：**"Claude and ChatGPT can edit an open project directly over MCP, with their own cursor on the timeline."** ✅ 全部见 README |
| 可借鉴点 | ① **"自然语言 → 剪辑意图"的意图词典**（蒙太奇 / 卡拍 / 慢放 / @片段 / @播放头）→ 这是 Marguerite"Video 模式"最该有的输入层；② **每个编辑动作可撤销**（对智能体尤为关键：智能体改时间线必须可回滚）；③ **"Agent 各自带 cursor"**——多个 Agent 同时操作一条时间线，靠 cursor 区分来源、靠租约防冲突（Marguerite 已在 `canvasWorkflow.ts` 同构实现）；④ **响度目标 / 任意画幅**是"导出即合规"，可做成模板默认值；⑤ **全片转写 + 语义检索**把"找素材"从时间轴翻找变成查询 |
| 局限 | **仅 macOS 14+ / Apple silicon**，本地模型需 Apple Intelligence（macOS 26+）；❌ **无节点画布、无模板库、无批量/参数化**（README 全篇未出现 workflow / template / batch 概念）；❌ 其内置 FFmpeg 9.1 为 **LGPL-2.1+ 且作为独立程序运行**，不是链接库 ✅ README |
| 许可证 | **MIT** ✅（README "License: MIT — see LICENSE"；第三方镜像亦标 MIT） |

#### 2.1.3 Figma FigJam

| 维度 | 内容 |
|---|---|
| 是什么 | Figma 的多人在线白板 / 协作画布（产品页 https://www.figma.com/figjam/ 本轮可达但正文抽取不出，⚠️ 仅确认可达） |
| 核心机制 | ✅ Figma 官方帮助中心："Stickies are the virtual equivalent to the sticky notes we all know and love. **They're the core for any FigJam board, along with shapes and connectors.**" https://help.figma.com/hc/en-us/articles/1500004414322-Sticky-notes-in-FigJam ；便签颜色随机选取、可改；便签可从工具栏拖出、可由已有便签复制（Cmd/Ctrl+Enter 快速新建）✅ 同上 |
| 可借鉴点 | ① **"画布三原语 = 便签 + 形状 + 连接线"**——足够表达一个分镜图；② **便签的随机色**保证同屏多节点不会因同色而混淆层级；③ 协作白板的心智是"讨论与发散"，与"分镜与定稿"两种阶段应分开成两个视图 |
| 局限 | 闭源商业 SaaS；⚠️ **本轮未核验 FigJam 的 Plugin/REST 可编程接口细节**，因此**不据此断言"它不可程序化"**，只断言"它没有本地可执行引擎可供 Marguerite 内嵌"。 |
| 许可证 | 商业闭源 |

#### 2.1.4 tldraw

| 维度 | 内容 |
|---|---|
| 是什么 | "Build infinite canvas apps in React with the tldraw SDK." ✅ https://raw.githubusercontent.com/tldraw/tldraw/main/README.md |
| 核心机制 | ① 完整无限画布引擎：自定义 shape / tool / binding / UI 组件 ✅ README<br>② **Multiplayer**：可自托管的实时协作（@tldraw/sync）✅<br>③ **Runtime API**："drive the canvas at runtime with the Editor API" ✅ → **画布可被程序驱动**<br>④ **AI 集成三种范式**（官方 AI 文档）：把画布当作生成内容的输出面；**把 AI 模型当作图中的节点**（自定义 node shape 带输入/输出端口，binding 负责连线并在形状移动时跟踪）；**让 Agent 直接控制编辑器** ✅ https://tldraw.dev/docs/ai<br>⑤ DOM canvas：可内嵌 YouTube / Figma / GitHub 等网页；支持图片与视频、图像导出 ✅ README<br>⑥ 采用方名单含 **Runway、Luma、Google Stitch、Replit、ClickUp、Shopify、Autodesk Forma、Mobbin** ✅ README |
| 可借鉴点 | ① **"模型即节点、binding 即连线"**——这正是 Marguerite 想要的"无限画布 + 自动化"最干净的落法；② **Runtime API 让画布可被 Agent 直接驱动**（Marguerite 的 `canvasWorkflow.ts` 正是这个角色）；③ **shape 化的一切**（节点=shape、连线=binding、端口=port），使 UI 与执行体天然同构；④ **EmbedShape** 可把参考网页/视频直接钉在画布上做参考素材 |
| 局限 | ⚠️ **许可证不是普通 OSS**：仓库 LICENSE.md 为 tldraw 自有许可（"Alternative licenses are available from tldraw for commercial and non-commercial use"），官网 pricing 页显示 **100 天免费试用 + 生产用需商业许可 + 有 hobby license 申请通道** ✅ https://tldraw.dev/pricing ；官网亦明示"移除 attribution 需订阅"。→ **可读、可借鉴，不宜直接引入本仓运行时** |
| 许可证 | **tldraw 自有许可（生产用需商业许可）** ✅ |

#### 2.1.5 React Flow / xyflow

| 维度 | 内容 |
|---|---|
| 是什么 | "Powerful open source libraries for building node-based UIs with React, Svelte and Vue." ✅ https://raw.githubusercontent.com/xyflow/xyflow/main/README.md ；单仓含 @xyflow/react / @xyflow/svelte / @xyflow/vue / @xyflow/system ✅ |
| 核心机制 | 概念层（✅ 官方文档导航）：Viewport / Nodes / Handles / Edges / EdgeLabels / **Sub Flows** / **Layouting（含 dagre / elk 思路）** / State Management / Hooks & Providers ✅ https://reactflow.dev/ |
| 可借鉴点 | ① **分层 DAG 自动布局**（dagre/elk）→ 正是 Marguerite 画布"模板实例化后自动排版"缺的那一半；② **Sub Flow** = 节点组内再嵌子图 → 对应"一个分镜场景 = 一个可折叠子图"；③ **Handles 端口 + 边类型** → 对应 `canvasWorkflow.ts` 的 CanvasEdge.kind: 'flow' | 'reference' ✅（本仓已区分流向边与参考边） |
| 局限 | 仅前端 UI 库，不含执行引擎；官方明示 attribution 请求："This is a support expectation, not a legal requirement: the MIT license does not require you to pay or to keep the attribution." ✅ |
| 许可证 | **MIT** ✅ |

#### 2.1.6 国内"无限画布 + AI 视频"两家（可抄机制最直接）

| 产品 | 机制（已核验正文） | 对 Marguerite 的意义 |
|---|---|---|
| **蝉镜AI 无限画布** ✅ https://doc.chanjing.cc/help-center/infinite-canvas.html | 文案/图片/声音/视频/数字人放同一画布，**用节点和连线组织素材关系**；**【智能拉片】**把画布内视频拆成分镜并继续作为生成参考；结果不符可**回到对应节点修改**或**从已有内容开新分支**，不必重整素材；能力覆盖数字人口播/商品营销/短剧带货/个人 IP/矩阵内容/知识讲解/广告创意/参考视频再创作；**明确分工**：画布管"创意、素材、生成关系和不同版本"，编辑器管"字幕样式、画面排版、素材时长、时间轴、背景音乐和最终成片"，并写明"无限画布不会完全替代视频编辑器"；当前处于内测 | ① **画布与编辑器分治**——Marguerite 的 /studio（画布 + EDL）与 Video 模式（VideoCanvas）本就是两个视图，应保持而非合并；② **智能拉片 = 镜头切分的用户入口**（本仓已有 frame_diff.rs / media.rs 的 frames 能力，缺"切分→可选分镜→引用"这层 UX）；③ **分支而非重算**——本仓 canvasWorkflow 的 revision + cursorId 已具备，改造成本低 |
| **无限画布 wuxianhuabuai.com** ✅ https://www.wuxianhuabuai.com/ | 节点式编排 + 多模型协同 + **批量出图** + **工作流一次搭建永久复用** + 浏览器即开即用 + **80+ 开箱即用模板** + 企业独立部署；命令行形态可直接读出：`init workflow --template=ecommerce-poster` → "已预置 12 个节点"（01 商品识别 → 02 卖点提炼 → 03 提示词生成 → 04 主体渲染 → 05 光影校准 → 06 批量出图）；`run --batch=8 --style=电影级` → "8/8 完成，输出 8 张，已交付到画布"；另有 `wuxianhuabu run --workflow=portrait-studio --input=…` 六步流水线与耗时标注；电商专区把 28 个高频场景做成开箱工作流（E01 电影级商业摄影 … E28）；支持上传 CAD/手绘平面图秒级生成 3D 彩色方案 | ① **模板 = 预置节点图 + 变量槽**（模板里第 05 步"光影校准"是 Marguerite 现在没有的"审美中间步"）；② **批量 = 模板 × 参数 × 变体**（`--batch=8`），应成为 Marguerite 的标准出片动作而非手工重复；③ **CLI 也是一等入口**，与 Marguerite 的 CLI 一贯性相符 |

补充：LitMedia Infinite Canvas ✅ https://www.litvid.org/ai-video-workflow —— 六段流程（brief → 参考与提示词 → 关键帧图 → 图生视频 → 并排比版本 → 音频并转入剪辑），核心命题是"**提示词必须与结果并置**，否则最好的结果会丢掉它的提示词"，并强调"应该消除重复设置，而不是消除做决定的人"。⚠️ 商业产品页，机制可借鉴、不可抄实现。

#### 2.1.7 openmotion（本主题的核心参考）

| 维度 | 内容 |
|---|---|
| 是什么 | `nexu-io/openmotion`，TypeScript，**Apache-2.0** ✅（LICENSE 正文已核验）。自述："**The open-source Claude Motion & CapCut alternative.** Turn a reference video into editable motion graphics with your brand kit. Export MP4s for YouTube, YouTube Shorts, Instagram Reels, and TikTok. A full-stack agentic video studio with **300+ Motion.md guides** and support for **22 agents**, including Claude Code, Codex, DSH, and WorkBuddy." ✅ https://api.github.com/repos/nexu-io/openmotion ；README https://raw.githubusercontent.com/nexu-io/openmotion/main/README.md |
| 核心机制 | ① **Motion.md**：*"a Markdown format for shot order, timing and transitions. Use it to share how a brand film works, shot by shot."* ✅ → **镜头顺序 / 时序 / 转场的 Markdown 规格 = 可 diff、可评审、可被 Agent 读写的工程文件**<br>② **参考视频复刻**：上传参考视频或粘贴社媒链接 → 用**自己的品牌套件与文案**复刻，Agent 拆解参考、重建镜头与转场、生成缺失素材 ✅<br>③ **BYOA / BYOK**：自带 Agent 与自带 Key；Agent 侧安装 `npx skills add nexu-io/openmotion --skill openmotion`；云端走 Streamable HTTP /mcp + OAuth 2.1 ✅<br>④ **模板库**：https://open-design.ai/templates/ ，含完整视频、Motion.md 与复刻说明 ✅<br>⑤ **Studio 与 Agent 共用同一工程**：在 Studio 里调时序，从同一工程渲染 MP4；**工程可打包成 HyperFrames project ZIP 导入** ✅<br>⑥ 模型墙：GPT Image 2.6（作画）+ Seedance 2.5（镜头）+ Suno（配乐）+ Eleven v4（旁白）✅<br>⑦ 桌面端：OpenDesign，macOS/Windows 安装包，内置 **local Agent MCP auto-connection** ✅<br>⑧ 22 个本地 Agent：Claude Code、Codex、OpenCode、Cursor Agent、Copilot、DeepSeek TUI、Trae CLI、WorkBuddy 等 ✅ |
| 可借鉴点 | ① **Motion.md = Marguerite 的"模板 + 分镜"标准件**：把"分镜表"从散落在 docs/design/video-pipeline-design-2026-11-30.md 的散文里变成结构化 Markdown，让 Agent 可改、让人可评审、可 git diff；② **模板库 = 品牌的载体**（brand kit → 字体/色板/字幕样式/转场曲线），与 Marguerite 已有 design/tokens.json 天然对接；③ **Studio 与 Agent 同一工程文件**（避免两套真源）；④ **Skill 分发**（`npx skills add`）→ 本仓 skills/ 目录已是同构载体 |
| 局限 | ⚠️ **星数不可采信**：README 徽章自记 "9.5k (2026-11-09)"，而第三方镜像显示 ~19k（2026-12-06），两者不一致；本轮 GitHub API 限流未能复测。⚠️ 本地运行要求 **Node.js 26.11.1**（README 明写）。⚠️ 其"品牌套件"实现细节本轮未逐项核验。 |
| 许可证 | **Apache-2.0** ✅ |

### 2.2 视频生成与自动剪辑

#### 2.2.1 各方案机制与许可证

| 方案 | 是什么 / 核心机制 | 可借鉴点 | 局限 | 许可证 |
|---|---|---|---|---|
| **Remotion** ✅ https://raw.githubusercontent.com/remotion-dev/remotion/main/README.md | "Make videos **agentically / interactively / programmatically**"；Video Automation 三场景：**Design systems**（组织级动画资产库）、**Batch rendering**（"Render millions of videos on your own infrastructure"）、**Applications**（发布简单工具或复杂视频编辑器）；React 组件树 + 帧号即唯一时间变量；官方 Agent 工具链：`npx remotion skills add` / `npx skills add remotion-dev/skills` / `gh skill install remotion-dev/skills` / `npx create-video@latest --skills`（skills 源码 https://github.com/remotion-dev/remotion/tree/main/packages/skills）；**MCP server** https://remotion.dev/mcp （Streamable HTTP，`codex mcp add remotion --url …` / `claude mcp add --transport http remotion …`），工具含 skills/list、skills/get、resources/read、list_projects、buy_license、list_team_members ✅ https://www.remotion.dev/docs/agents/mcp ；文档含 captions / transitions / fonts / color correction / shapes / sfx ✅ | ① **"帧是纯函数"**（同 props + 同帧 ⇒ 同像素）；② **参数化视频 = props 就是工程文件**（天然模板化）；③ **官方 Agent Skills + MCP** 是"Agent 能改视频"的完整样板；④ **Design systems 一词直指"把品牌规范变成动画资产库"** | ❌ **商业许可硬门槛**：Remotion 对**个人与 ≤3 人公司免费**；超出口径须 Company License（**$25/mo per seat**）；**做批量渲染/自动化视频产品（如视频编辑器、prompt-to-video app、内嵌 Player）必须拿 Automators 许可** ✅ https://www.remotion.dev/license | 专有（免费档 + Company/Automators/Enterprise 许可）✅ |
| **MoviePy** ✅ https://raw.githubusercontent.com/Zulko/moviepy/master/README.md | Python 视频编辑库：cuts / concatenations / title insertions / compositing（非线性编辑）/ video processing / 自定义特效；读写常见音视频格式含 GIF；Windows/Mac/Linux，Python 3.9+；**v2.0 有破坏性变更，v1 不再维护**；底层把媒体转成 numpy 数组，"**slower than using ffmpeg directly**" ✅ | ① **"剪辑即 Python 代码"**：脚本化模板 = 最易实现的自动化；② 可作为 Marguerite pyengine 侧的"轻量剪辑"实现 | ❌ 性能劣于直接用 ffmpeg；v2 迁移成本；需 Python 运行时 | **MIT** ✅（PyPI 官方页："released under the MIT licence" https://pypi.org/project/moviepy/） |
| **FFmpeg** ✅ https://ffmpeg.org/ffmpeg.html | "universal media converter"；**filtergraph 抽象**：filterchain（, 分隔）组成 filtergraph（; 分隔），-filter_complex 支持多入多出；filtergraph "process and transform raw audio or video frames" ✅；滤镜总览含 drawtext 等 ✅ https://ffmpeg.org/ffmpeg-filters.html | ① **所有确定性算子最终编译成 filtergraph**（本仓 media_workflow.rs 的 DAG 天然落到这里）；② [in0][in1]overlay=x:y[out] 就是"节点 + 命名边" | ⚠️ **本轮未逐条核对** loudnorm / scdet / silencedetect / select='gt(scene,…)' / xfade / atempo / subtitles 的官方说明行（抽取正文时命中不足），落地须以 https://ffmpeg.org/ffmpeg-filters.html 为准；⚠️ **LGPL/GPL 双许可**，本仓已有 ffmpeg_bin.rs 走外部二进制路线（与 Editroom 同一策略 ✅ README） | LGPL-2.1+ / GPL |
| **Runway** ✅ https://runwayml.com/ | 官网可见模型面：Gen-4.5（"The world's best video model, featuring state-of-the-art motion quality, prompt adherence and visual fidelity"）、General World Models ✅；**其画布即用 tldraw SDK** ✅ https://raw.githubusercontent.com/tldraw/tldraw/main/README.md | ① **世界模型 / 交互式视频**是产品面上一层的方向；② **用 tldraw 做画布**证明"视频厂牌的画布 = 通用无限画布 + 专用节点" | ⚠️ 本轮未核验其 API 细节、定价与地区可用性 | 闭源商业 |
| **即梦 / Jimeng** ✅ https://jimeng.jianying.com/ | 功能面直接是：**文生图 / 视频生成 / 短剧工作室 / 智能画布 / 探索**；模型面：**Seedance 2.0、Seedance 2.0 Fast、Seedance 2.0 Mini、Seedance 2.5、Seedance 2.5 Flash、Seedance Audio 1.5、Seedream 5.5**；**支持"参考视频输入"并按参考输入计费**（页面显示 Seedance 2.5 720P 带参考视频 ￥0.43/秒、Seedance Audio 1.5 ￥1.83–1.99/分钟等区间）；有"无限生成权益"（按模型档位给天数）✅ | ① **"智能画布"与"视频模型"同框** —— 与用户要的"Video 模式自动化无限画布"是同一形态，说明该形态已是国内主流；② **参考视频输入是一等参数**，支撑"参考视频复刻"路线；③ **计费按参考输入类型分档** → 成本可预测性要进模板变量 | ⚠️ 闭源商业；⚠️ 价格页面为动态内容，本轮读数为快照；⚠️ API 形态未核验 | 闭源商业 |
| **可灵 / Kling** ✅ https://klingai.com/ | 三大入口：**图片生成 / 视频生成 / 动作控制**（/app?designerRouteName=video-motion-control）；已推 Kling Image 4.0；主体为快手 ✅ | ① **"动作控制"独立成一等入口** —— 对应"分镜里的动作描述"可被单独控制，而不是只写在提示词里；② 图 / 视频 / 动作三分，与 Marguerite VideoNode.kind 的 shot/audio/edit 语义可对齐 | ⚠️ 闭源商业；⚠️ API 与定价未核验 | 闭源商业 |
| **openmotion** | 见 §2.1.7 | 见 §2.1.7 | 见 §2.1.7 | Apache-2.0 ✅ |

#### 2.2.2 自动剪辑的算法路径（逐段可核验来源）

| 阶段 | 算法 / 工具 | 已核验事实 | 来源 |
|---|---|---|---|
| **镜头切分** | PySceneDetect | "PySceneDetect finds scene changes in video (**fast cuts and fades**) and can split the video, save frames, or export the scene list"；CLI scenedetect -i video.mp4 split-video、list-scenes（CSV）、save-images；默认检测器 **detect-adaptive**（AdaptiveDetector）；切分需 ffmpeg（Windows 构建自带） | ✅ https://www.scenedetect.com/docs/latest/ |
| **静默 / 无效片段剔除** | Auto-Editor | "automatically **editing** video and audio by analyzing a variety of methods, most notably audio loudness"；先剪"dead space"（通常是静音）；--edit motion:threshold=0.02（剪掉总运动 < 2% 的段）、--edit audio:-19dB、--margin 0.2sec、多轨表达式 | ✅ https://raw.githubusercontent.com/WyattBlue/auto-editor/master/README.md |
| **字幕 / 转写（句级）** | OpenAI Whisper | 通用语音识别模型，多语言识别 + 语音翻译 + 语言识别 + VAD；6 个模型档位；turbo 为 large-v3 的加速档，精度略降；**"Whisper's code and model weights are released under the MIT License"** | ✅ https://raw.githubusercontent.com/openai/whisper/main/README.md ｜ ✅ https://pypi.org/project/openai-whisper/ |
| **字幕 / 转写（词级 + 说话人）** | WhisperX | "fast automatic speech recognition (**70x realtime with large-v2**) with **word-level timestamps** and **speaker diarization**"；用 wav2vec2 强制音素对齐 + pyannote 说话人；VAD 预处理"reduces hallucination & batching, no WER degradation" | ✅ https://raw.githubusercontent.com/m-bain/whisperX/main/README.md |
| **节奏对齐** | 拍点 / 响度 | Editroom 的产品表述已固化为"cuts land on the beat of your music automatically" ✅；FFmpeg 的响度归一化与节拍检测 filter 存在 ✅（机制层已核验，⚠️ **具体 filter 语义本轮未逐条核对**）| ✅（产品层）｜◐（算法层） |
| **响度合规** | EBU R128 / -14 LUFS | Editroom："Loudness targets: export at the right level for YouTube, podcasts or broadcast (**-14 LUFS and others**)" ✅ | ✅ 同上 |
| **合成 / 字幕烧录 / 转场** | FFmpeg filtergraph | filtergraph + -filter_complex 多入多出 ✅ https://ffmpeg.org/ffmpeg.html | ✅ |
| **程序化视频 / 模板化出片** | Remotion | props 即参数化工程文件；Design systems / Batch rendering / Applications 三个产品位 ✅ | ✅ README |

### 2.3 视觉设计能力对标

| 方案 | 是什么 / 核心机制 | 可借鉴点 | 局限 / 许可 |
|---|---|---|---|
| **TouchDesigner** ✅ https://derivative.ca/UserGuide ｜ https://derivative.ca/ | 节点式实时可视化编程环境。官方用户指南目录即机制清单：**Network Editor（Pan/zoom/Select and move Nodes/Add an Operator/Connect Nodes together with Wires）→ Wires, Data Flow and Cooking → Adjust Parameters of Operators → Value Ladders → Component Operators（含嵌套网络）→ Parameters and the three "Parameter Modes" → Export CHOP Channels to Parameters → Put a Python Expression in a Parameter → A Path is an address of a Node** ✅；官网："Native support for input devices, web connectivity, video and audio devices, and network-based communication"，内置 3D、多投影、超分辨率视频引擎 ✅ | ① **"cooking"（数据流驱动的按需重算）**而非轮询 —— 直接对应 Marguerite media_workflow.rs 的 execution_order + next_runnable ✅；② **参数是节点的输出**（CHOP 通道可导出为参数）→ 参数化模板的原型；③ **组件算子封装子网络** → "一个分镜场景 = 一个可复用节点组"；④ **Path 是节点地址** → 可寻址的产物引用 | ❌ 闭源商业授权（⚠️ 官方 licensing 页本轮未取得，https://derivative.ca/Buy 返回 404；许可信息来自第三方站 touchdesigner.org："Free **Non-Commercial** licence"、Build 2025.33230、Python 3.11、.toe/.tox 工程、免费版上限 1280×1280 ◐）→ **不适合进本仓运行时，只取机制** |
| **Midjourney** ◐/✅ | 官方文档 Parameter List 页存在（canonical：https://docs.midjourney.com/hc/en-us/articles/32859204029709-Parameter-List ，标题与描述"Control, customize, and enhance your images with parameters!"✅）。参数明细来自第三方速查表 https://sref-midjourney.com/zh/cheatsheet ◐：**--ar**（宽高比）、**--no**（负向）、**--q**、**--seed**、**--v**、**--chaos**、**--style raw**（"提供较少的自动美化"）、**--stylize / --s**（0-1000 控制默认美学强度）、**--fast / --relax / --turbo**、**--motion low/high**（视频运动量）、**--raw**、**--sref + --sv + --sw**（**样式参考 + 权重**）、**--cref + --cw + --iw**（**角色参考 + 权重**）、--niji、--p、--r、--stop、--tile、--weird | **最重要的一条借鉴：「审美」不该靠提示词祈祷，而应能被"引用 + 权重"参数化。** --sref/--sw（风格参考与强度）与 --cref/--cw（角色参考与强度）**就是"品牌视觉规范"的可执行形态**——与 Marguerite 的 design/tokens.json 是同一类物，但作用在生成侧 | ⚠️ 参数明细为二手，须以官方页为准；闭源商业 |
| **Stable Diffusion / SDXL / SD3.5 / Flux** ✅ | ComfyUI 原生支持 SDXL、SD3.5、Flux.1、Flux.2 等 ✅ README。**Flux 官方仓库给出权重许可证分层**：FLUX.1 [schnell] = **apache-2.0**；FLUX.1 [dev] / Fill / Canny / Depth / Redux dev = **"FLUX.1-dev Non-Commercial License"** ✅ https://raw.githubusercontent.com/black-forest-labs/flux/main/README.md | ① **"生成侧审美"同样需要品牌一致性锚点** → 用 --cref/--sref 类机制 + 参考图锚定（与本仓 video-pipeline-design-2026-11-30.md 的"产品外观三版保持一致"诉求一致）；② ⚠️ **许可证分层必须进 Agent 选型约束** —— 同一个 Flux 家族，schnell 可商用、dev 不可商用 | ⚠️ 权重各自有独立许可（非纯代码许可）；⚠️ SDXL/SD3.5 未单独核验仓库条款 |
| **美图设计室** ◐ | 官方域名 whea.me 本轮直连失败 ⚠️；通过其官方内容站文章核验流程 ✅→◐："AI 设计 Agent 生图"流程 = **选模板 → 上传图片 → 点击生成**；核心价值自述为"设计门槛大幅降低 / 出图速度极快 / 效果更符合商业需求 / **可批量生成**"；模板覆盖海报、插画、电商、壁纸、PPT、贺卡、Banner、易拉宝 | ① **模板即契约**：用户不是"描述需求"而是"选模板 + 传素材"，把设计规范降维成有限选项集合 —— 这正是智能体最该学的交互形态；② **批量生成**是电商场景刚需 | ⚠️ 主体与条款未核验；闭源商业 |
| **Canva** ✅（部分） | 国内站可核验的功能面：模板中心、海报 / Logo / 图表 / 长图 / Banner / 传单 / 易拉宝 / 三折页等分类模板、**视频制作**、**配色方案 / 色环 / 取色器**、**Mockup 生成器**、二维码、证件照、公众号助手、PDF 编辑器 ✅ https://www.canva.cn/ ；Brand Kit 帮助页被重定向到该站导航，正文未取得 ⚠️ | ① **"颜色工具"（配色方案 / 色环 / 取色器）= 把配色规范变成可视化可选集**，对应智能体的"色板建议"；② **分类模板 + Mockup** = 规范落地路径：先选场景模板，再套品牌素材 | ⚠️ Brand Kit 细则未核验；闭源商业 |

### 2.4 "审美"如何工程化（可核验来源）

| 手段 | 已核验事实 | 来源 |
|---|---|---|
| **设计令牌（W3C DTCG）** | **Design Tokens Format Module 2025.10**：定义 design token / token properties / **alias（引用）** / **composite token** / group structure / group properties / group extension / **花括号引用语法** / 颜色分量引用 / 尺寸分量引用 / font family / font weight / 数组别名 / "groups versus composite tokens" | ✅ https://www.designtokens.org/tr/2025.10/format/ |
| **令牌编译（Style Dictionary）** | "A Style Dictionary uses design tokens to define styles once and use those styles on any platform or language… exports these tokens to all the places you need - iOS, Android, CSS, JS, HTML, sketch files, style documentation"；配置模型 = source（深合并的 token 文件集）/ platforms（各平台的 transformGroup / transforms / buildPath）/ transforms / formats；CLI --config / --platform | ✅ https://raw.githubusercontent.com/amzn/style-dictionary/main/README.md |
| **对比度阈值** | "WCAG 2.0 level AA requires a contrast ratio of at least **4.5:1 for normal text** and **3:1 for large text**. WCAG 2.1 requires a contrast ratio of at least **3:1 for graphics and user interface components** (such as form input borders)."；大字定义 = **14 point（≈18.66px）且加粗，或 18 point（≈24px）及以上** | ✅ https://webaim.org/resources/contrastchecker/ ｜ ⚠️ W3C 官方 Understanding 页本轮被 Cloudflare 拦截（https://www.w3.org/WAI/WCAG22/Understanding/contrast-minimum.html ） |
| **自动可达性判定（axe-core）** | "With axe-core, you can find **on average 57% of WCAG issues automatically**. Additionally, axe-core will return elements as *incomplete* where axe-core could not be certain, and manual review is needed."；规则表含 color-contrast = "Ensure the contrast between foreground and background colors meets **WCAG 2 AA minimum contrast ratio threshold**"，color-contrast-enhanced（AAA）；⚠️ **"WCAG 2.2 Level A & AA Rules … are disabled by default, until WCAG 2.2 is more widely adopted"**（即默认只跑 2.0/2.1）；官方提供 **Axe MCP Server** 给 AI agent 扫描 | ✅ https://raw.githubusercontent.com/dequelabs/axe-core/develop/README.md ｜ ✅ https://raw.githubusercontent.com/dequelabs/axe-core/develop/doc/rule-descriptions.md |
| **视觉回归（Playwright）** | await expect(page).toHaveScreenshot()：首次执行生成参考截图，后续比对；快照名 = <name>-<browser>-<platform>（如 chromium-darwin）；**"Browser rendering can vary based on the host OS, version, settings, hardware, power source, headless mode"** → 基线必须在同环境生成；--update-snapshots 更新；threshold 默认 **0.2**（0 严格–1 宽松）、maxDiffPixels；**stylePath 可注入自定义样式表过滤动态元素以提高确定性**；另有 toMatchSnapshot 比对文本 / 二进制 | ✅ https://playwright.dev/docs/test-snapshots |
| **组件级视觉回归（Storybook）** | 页面可达并指向 Chromatic 的 Visual Test 入口 ✅；⚠️ **本轮未取得正文断言语法**，具体配置须以官方页为准 | ✅ https://storybook.js.org/docs/writing-tests/visual-regression（◐ 细节未核验） |
| **本仓既有基础**（只读勘察） | ① design/tokens.json 已是"唯一定义处"（owner: "Marguerite UI single source of truth (M1/E1)"），含 brand / surfaces / semantic 分组，派生消费方 = webui/src/themes/*/tokens.css 与 core/src/tui/workbench/theme.rs，由 scripts/check-tokens-sync.mjs 锁定 ✅<br>② scripts/check-design-authority.py + scripts/design-authority-baseline.json：16 项棘轮指标（含 spacing_token_coverage_pct 36→cap 70、font_size_levels 49→9、sub_11px_font_declarations 306→0、font_scale_families 2→1、motion_over_limit 90→0、important_count 90→84、breakpoint_distinct 20→4、modal_overlay_files 7→1、patch_history_comments 600→570、rust_non_test_unwrap 87→76、python_silent_catch 573→548…），策略原文 "baseline only ratchets toward the target; worse measurements are never written" ✅<br>③ webui/src/design/types.ts：LayerKind（rect/ellipse/line/text/image/group/instance）、FontSpec（size/weight/lineHeight/letterSpacing/align/family + **语义色名**）、Constraints、shadow 档位 none/sm/lg、MaterializedLayer（字符级 CRDT 产物）✅<br>④ webui/src/styles/a11y-overrides.css、shell-a11y.css、scripts/check-mobile-tokens.py、scripts/check-cross-surface-brand.py 已在 ✅ | 本仓静态阅读 |

### 2.5 3D / 数字孪生的轻量落地（只给可执行结论）

- **结论 1：不要引入 TouchDesigner。** 它闭源、需专用授权（⚠️ 许可条款未从官方取得，见 §7），且能力集中在实时演出 / 投影 / 广播图形，与"桌面端 + 智能体 + 离线渲染"场景错配。✅ 可核验的机制（cooking / 参数即输出 / 组件算子）可用现有栈复现。
- **结论 2：Marguerite 已有 3D 底座，不要重造。** ✅ core/src/tools/blender.rs：**不经 shell**（Command::new(blender).args([...])，免疫注入）、动作集 probe / run_script / render、ToolCall::default_timeout_for("blender") 给 900s、定位顺序确定（含 third_party/blender）、可用 MARGUERITE_BLENDER 指定、未找到时返回**结构化错误**并给出 winget install BlenderFoundation.Blender 指引；✅ blender/ 已有 asset_pipeline.py / generate_island.py / validate_assets.py / schemas/ / examples/ / test_asset_pipeline.py；✅ island3d/ 已是 index.html + three.min.js；✅ three.js 为 MIT（LICENSE 已核验，"easy-to-use, lightweight, cross-browser, general-purpose 3D library"，WebGL + WebGPU 渲染器，SVG/CSS3D 作 addon）。
- **结论 3（可执行路径）：一条资产，两处消费。** ① Blender 脚本产出**同一份资产**（模型 + 贴图 + 透明背景序列帧）；② three.js 组件在 WebUI 里做**可交互预览 / 数字孪生看板**（复用 design/tokens.json 的品牌色做材质与光照基调）；③ 同一资产进 media_workflow.rs 的 DAG 作为视频合成输入（序列帧或 glTF 渲染）。**收益是消除"3D 只做展示、视频另做一套素材"的双份成本**——这是本仓当前的实际浪费点。
- **结论 4：把"AI 生成的 3D 方案"接进画布。** ✅ 参考产品：蝉镜AI 无限画布的"上传 CAD 或手绘平面图，秒级生成 3D 彩色方案"（https://doc.chanjing.cc/help-center/infinite-canvas.html ）与 wuxianhuabuai 的同名能力（https://www.wuxianhuabuai.com/ ）；落法 = 画布上放一个 plan 节点 → 指向 blender run_script 节点 → 产出 asset 节点 → 供 shot 节点做首帧。
- **结论 5：3D 的"审美"可自动判定的部分有限，只承诺三项**：① **同一资产在多镜头间的外观一致性**（几何/材质哈希或感知哈希距离）；② **渲染帧的对比度与安全区**（同 §4 指标）；③ **视口遮挡率 / 主体占比区间**（构图可判定项）。其余（构图美感、材质高级感）留人工抽样。

## 3. 横向对比表

### 3.1 无限画布 / 节点式工作流

| 项目 | 画布形态 | 自动化机制 | Agent 接入 | 执行引擎 | 许可 | 对 Marguerite 的取舍 |
|---|---|---|---|---|---|---|
| ComfyUI | 节点图（有向图，类型受限） | JSON 工作流 + 模板 + API + CLI 批处理 + App Mode 简化入口 | Comfy MCP / CLI / Agent | 扩散模型推理（本地 + Cloud + Router） | **GPL-3.0** ✅ | **取其"模板 + API/CLI + App Mode"；不链接，只当外部服务** |
| Editroom | **无画布**（时间线 + 泳道） | 自然语言 Magic + @片段/@播放头 + 可撤销 + 按拍点切 + LUFS 目标 | **MCP 直接改时间线，带各自 cursor** | 原生 Swift + FFmpeg 独立进程 | **MIT** ✅ | **取其"意图词典 + 可撤销 + cursor + 响度/画幅默认值"**；不移植代码（macOS only） |
| Figma FigJam | 多人白板（便签+形状+连接线） | 模板 / 协作 | ⚠️ 可编程接口未核验 | 闭源 SaaS | 商业闭源 | 取"三原语 + 发散/定稿双视图" |
| tldraw | 无限画布引擎（shape/binding/port） | **Runtime API + Editor API 驱动** + AI 三范式（模型即节点） | 官方 AI 集成文档 | 无（仅画布） | **自有许可，生产需商业许可** ✅ | **强烈借鉴"模型即节点 / binding 即连线"；不引入运行时** |
| React Flow / xyflow | 节点 UI 库 | dagre/elk 自动布局 + Sub Flow + 状态管理 | 前端库 | 无 | **MIT** ✅ | **取"分层自动布局 + 子流程"**；本仓用 Vue → 对应 Vue Flow |
| 蝉镜AI 无限画布 | 节点+连线（文案/图/声/视频/数字人） | **智能拉片 + 分支 + 可复用节点组合** | 未核验 | 闭源 SaaS | 商业闭源 | **取"分支不重算 + 拉片入口 + 画布/编辑器分治"** |
| wuxianhuabuai | 节点式编排 | **模板 + --batch 批量 + CLI + 28 场景工作流** | 未核验 | 闭源 SaaS | ⚠️ 主体/许可未核验 | **取"模板=预置节点图 + 批量参数化 + CLI 一等入口"** |
| openmotion | Studio（工程视图，非自由画布） | **Motion.md 规格 + 模板库 + Skill/MCP 分发** | 22 个本地 Agent + 云 MCP（OAuth 2.1） | Studio ↔ MP4 同工程 | **Apache-2.0** ✅ | **取"Motion.md 作为分镜标准件"**；不引其前端 |

### 3.2 视频生成与自动剪辑

| 项目 | 定位 | 关键机制 | 适合 Marguerite 的位置 | 许可 |
|---|---|---|---|---|
| Remotion | 程序化视频 | 帧即纯函数；props 即工程文件；Design systems / Batch / Applications | **模板化出片 + 品牌动画资产库**（但需先解决商业许可） | 专有：个人与 ≤3 人公司免费，超出需 Company $25/mo/seat，自动化产品需 Automators ✅ |
| MoviePy | Python 剪辑库 | 脚本化剪辑、合成、特效 | pyengine 侧轻量剪辑 | **MIT** ✅ |
| FFmpeg | 通用媒体转换 | filtergraph（, / ; / -filter_complex） | **一切确定性算子的落地层**（ffmpeg_bin.rs 已走外部二进制） | LGPL-2.1+ / GPL |
| PySceneDetect | 镜头切分 | detect-adaptive、fast cuts & fades、split-video / list-scenes | 「智能拉片」后端 | **BSD-3-Clause** ✅ |
| Auto-Editor | 自动剪辑 | 响度优先 + --edit motion: / --edit audio:-19dB | 静默/低运动段自动剔除 | ⚠️ LICENSE 路径 404，未核验 |
| Whisper / WhisperX | 转写 | 句级 / 词级 + 说话人 + VAD 抗幻觉 | 字幕、检索、成片转写 | **MIT** ✅ / **BSD-2** ✅ |
| openmotion | Agent 视频工作室 | Motion.md + 品牌套件 + 模板库 | **"一句话出片"的工程文件形态** | **Apache-2.0** ✅ |
| Runway / 即梦 / 可灵 | 闭源生成服务 | 即梦：智能画布 + Seedance 2.x + 参考视频输入；可灵：图/视频/**动作控制** | 生成提供方与"动作控制"参数位 | 闭源商业 |

### 3.3 视觉设计能力

| 项目 | 核心机制 | 可借鉴点 | 许可 |
|---|---|---|---|
| TouchDesigner | 节点式实时可视化；cooking / 参数模式 / 组件算子 / Path 寻址 | 三条机制复刻（**不引入产品**） | 闭源商业 ⚠️ 条款未核验 |
| Midjourney | 参数化审美：--sref/--sw、--cref/--cw、--stylize、--style raw | **审美 = 引用 + 权重**，而非提示词祈祷 | 闭源商业 |
| Flux / SD 系 | 权重许可证分层（schnell apache-2.0 vs dev 非商用） | 许可证必须进 Agent 选型约束 | 权重各自许可 |
| 美图设计室 | 选模板 → 传素材 → 一键生成 → 多版对比 → 批量 | **模板即契约 + 批量** | 闭源商业 |
| Canva | 分类模板 + 颜色工具 + Mockup | 配色规范 = 可视化可选集 | 闭源商业 |
| W3C DTCG + Style Dictionary | 令牌格式与多端编译 | 设计规范 → 可执行产物 | 规范 / MIT（SD） |
| axe-core | color-contrast 规则 + 平均 57% 自动发现 | **自动判定层**（+ 官方 Axe MCP Server） | **MPL-2.0** ✅ |

## 4. 审美工程化方案（可自动判定的指标清单）

> 原则：**所有能自动判定的指标都进棘轮（design-authority-baseline.json），只有不能自动判定的才进人工抽样队列。**
> 现有 16 项指标**保留不动**，下表是**增量**（标 ★ 为新增建议）。阈值均为**建议初值**，须按本仓既有 acceptance 机制校准后才可作为放行闸。

### 4.1 可自动判定（机器给出 PASS/FAIL + 证据）

| # | 指标 | 判定方式 | 建议阈值（初值） | 依据 |
|---|---|---|---|---|
| 1 | **文本/背景对比度** | 解析渲染后 DOM 的前景色与实际背景色，算 sRGB 相对亮度比；或直接用 axe color-contrast 规则 | 正文 ≥ **4.5:1**；大字（≥14pt bold / ≥18pt）≥ **3:1**；UI 组件边框 ≥ **3:1**；AAA 档 ≥ 7:1 | ✅ WebAIM / axe 规则表 |
| 2 | ★ **字号阶梯连续性** | 收集实际使用字号集合，检查是否存在"缺级"（如 13→15→22 无 16）与"越级使用" | 层级数 ≤ **9**（沿用现有 font_size_levels baseline=9 / cap=9）；连续档位缺口 = 0 | ✅ 本仓 design-authority-baseline.json |
| 3 | **间距 token 覆盖率** | 现有指标 | baseline 36% → cap 70%（沿用） | ✅ 同上 |
| 4 | ★ **间距落在栅格** | 所有 padding/margin/gap 的绝对长度值是否 ∈ {4,8,12,16,24,32,48,64}（4px 基栅格） | 越格声明数 = 0 | ◐ 本仓 check-design-authority.py 已有"带绝对长度的间距声明"统计口径可直接扩一项 |
| 5 | ★ **对齐偏差** | 同层元素左/右边缘坐标聚类，偏差 ≤ 4px 视为对齐 | 偏差 > 4px 的元素对 = 0 | ◐ 通用排版规则（本仓未实现） |
| 6 | ★ **留白（空白面积占比）** | 计算单屏内容外边距 / 空白面积比 | 主内容区留白 ∈ [8%, 35%]（超出判为过空 / 过挤） | ◐ 通用排版规则（本仓未实现） |
| 7 | ★ **视觉层级唯一性** | 同屏 primary action 计数；同屏最大字号元素计数 | primary CTA = 1；同屏字号最大值唯一 | ◐ 通用规则（本仓未实现） |
| 8 | ★ **色彩数量上限** | 单屏去重后的语义色数量（令牌色 + 状态色） | ≤ 12 | ◐ 通用规则（本仓未实现） |
| 9 | ★ **对比度对矩阵完备性** | 令牌表里所有 text-* / bg-* 配对是否都有声明的对比度下限 | 未声明配对数 = 0 | ◐ DTCG group/alias 机制可承载（✅ 规范已核验） |
| 10 | **< 11px 字号** | 现有指标 | = 0（沿用 baseline） | ✅ 本仓基线 |
| 11 | **动效时长上限** | 现有指标（> 400ms 计数） | = 0（沿用 baseline） | ✅ 本仓基线 |
| 12 | **断点去重** | 现有指标 | 不同取值 ≤ 4（沿用 baseline） | ✅ 本仓基线 |
| 13 | ★ **视觉回归差异** | Playwright toHaveScreenshot()：threshold=0.2、maxDiffPixels 按页面尺寸设阈；基线须与测试同环境生成 | 超阈用例 = 0 | ✅ Playwright 官方文档 |
| 14 | ★ **动图/视频确定性** | 渲染前注入 stylePath 隐藏动画与光标；同一 commit 连跑两次的输出像素差 | 两次输出差异像素 = 0 | ✅ Playwright stylePath 机制 |
| 15 | ★ **设计令牌同步** | 现有 check-tokens-sync.mjs：design/tokens.json ↔ webui themes/*/tokens.css ↔ TUI theme.rs | 漂移 = 0（现有门禁） | ✅ 本仓脚本注释 |
| 16 | ★ **跨表面品牌一致** | 现有 check-cross-surface-brand.py | 漂移 = 0（现有门禁） | ✅ 本仓脚本 |

### 4.2 不可自动判定（人工抽样队列）

抽样流程（沿用本仓 2026-11-09-generative-video-acceptance-loop.md 已确立的"人只判黄红"纪律）：
1. **机器先筛**：对同一批产物跑 §4.1 全量指标，得到 PASS / FAIL / INCOMPLETE 三态。
2. **只把 INCOMPLETE 与 FAIL 候选入队**：每条必须能在 **15 秒内、不看视频只看证据帧**拍板（该纪律来自本仓既有 acceptance-loop 设计稿 ✅）。
3. **抽样而非全审**：按"每个模板 × 每种生成档位"分层抽样，固定随机种子，记录样本量 n。
4. **主观题固定 4 条**（每条二选一，便于量化）：
   - Q1 **层级**：主体是否一眼可见？（是/否）
   - Q2 **调性一致**：与品牌规范的调性是否一致？（是/否）
   - Q3 **留白呼吸**：画面是否"不挤也不空"？（是/否）
   - Q4 **可直接交付**：能否不经再设计直接使用？（是/否）
5. **抽样即统计**：记录每题通过率；任一题通过率跌破基线即阻断发布（基线值首次运行时建立）。

### 4.3 生成侧的"审美参数化"（把规范变成生成约束）

| 规范要素 | 生成侧参数形态 | 来源参照 |
|---|---|---|
| 风格一致 | 风格引用 + 强度权重（--sref / --sw） | ✅ Midjourney 参数表（◐ 二手） |
| 角色/主体一致 | 角色引用 + 权重（--cref / --cw） | ✅ 同上 |
| 美学强度 | --stylize、--style raw（"较少自动美化"） | ✅ 同上 |
| 可复现 | --seed（同 seed + 同 prompt 产生相似图像） | ✅ 同上 |
| 品牌色板 | 令牌色 → 参考图 / LUT（Editroom "load your own LUTs"、复制分级） | ✅ Editroom README |
| 排除项 | 负向词（--no）+ 镜头级提示词约束 | ✅ Midjourney 参数表 |

**落地建议**：把上表做成**一张"审美参数卡"**，与 design/tokens.json 同源（同一 SSOT 出两路产物：UI 侧 CSS 变量、生成侧参考图 + 参数），由 Style Dictionary 式的 transform 生成——这正是 DTCG + SD 能直接复用的地方 ✅。

## 5. 对 Marguerite 的落地建议（模块 + 接口 + 优先级）

> 全部基于本仓**静态只读勘察**。现有资产清单（已核验）：
> webui/src/studio/canvasWorkflow.ts（纯函数命令引擎，对齐 Editroom）、webui/src/studio/{model,edl,timeline,mediaWorkflow,layeredEditor,stageMap,operations}.ts、webui/src/studio/model.ts:22（SCHEMA_VERSION = 2）、webui/src/components/marguerite/VideoCanvas.vue（节点 kind：script / character / scene / shot / audio / edit，见 :568-574；request-generation 事件带 nodeId/kind/prompt，见 :516、:923）、webui/src/components/marguerite/ModesView.vue:80,93（mode === 'video' 渲染 VideoCanvas）、core/src/tools/media_workflow.rs（NodeContract / Edge / validate_graph / execution_order / next_runnable / take_failure_action / next_plan / UpscaleAcceptance / EvidenceGap）、core/src/tools/media.rs:659-664（probe/convert/frames/thumbnail/slideshow/concat）、core/src/tools/media_edit.rs、core/src/tools/video_gen.rs:1051-1052（provider "openai" / model "sora-2"）、core/src/tools/code2video.rs（Manim 场景渲染）、core/src/tools/blender.rs、core/src/tools/ffmpeg_bin.rs、design/tokens.json、scripts/check-design-authority.py、scripts/design-authority-baseline.json、scripts/check-tokens-sync.mjs。
> 既有设计稿（**不要重做，先对齐**）：docs/design/2026-11-25-megvideo-workflow.md（ComfyUI / Remotion / Motion Canvas / Revideo / Editly / OTIO / MLT / GStreamer / FFmpeg / Blender VSE / Natron 横评）、docs/design/2026-11-09-generative-video-acceptance-loop.md（四道闸 + rubric + YELLOW/RED 人工队列 + 单变量重抽）、docs/design/video-pipeline-design-2026-11-30.md（调性→分镜→生成三段向导）、docs/design/videocanvas-merge-2026-11-30.md、docs/design/visual-research-and-requirements-audit-2026-12-02.md。

### M1 · 设计契约层（P0，新增，最小切片）

**做什么**：把 design/tokens.json 从"品牌/表面/语义三组"扩成 **DTCG 2025.10 结构的完整令牌集**（group / alias / composite token / 颜色与尺寸分量引用 ✅ 规范已核验），并新增 typeScale / spacing / grid / radius / shadow / motion / typography 组；生成侧另出一份"审美参数卡"。

**接口**（建议）：
- GET /api/design/profile → { tokens, groups, aliases, contrastPairs[], typeLadder[], grid, radius, motion }
- GET /api/design/params → 生成侧参数卡（风格引用槽 / 角色引用槽 / 权重区间 / 负向词表 / seed 策略）

**复用**：scripts/check-tokens-sync.mjs 的三端同步机制（已是"单一真源 + 派生消费方 + 漂移即红"✅）直接承载新增组，不新建门禁。

**优先级理由**：它是 §4 全部自动指标与 M5 模板变量的**共同底座**；不先做，后面的对比度/层级判定只能靠硬编码。

### M2 · 审美评审器（P0，与 M1 同批）

**做什么**：一个"给图 → 给判定"的纯函数服务，输出 checks[]（可自动判定项）+ subjective[]（人工抽样题）。

**接口**：
- POST /api/design/review { assetUrl | framePath, profileId } → { checks: [{ id, level: PASS|FAIL|INCOMPLETE, measured, target, evidence }], subjective: [{ id, question, options[] }], sampleRate }
- POST /api/design/review/batch → 批量（同批产物一次性判，返回聚合）

**实现选择**：M2 的判定内核优先复用 **axe-core**（官方也提供 **Axe MCP Server** 给 AI agent 扫描 ✅）而不是自研对比度算法；几何类指标（对齐/留白/栅格）自研，落在 webui/src/design/geometry.ts 已有几何工具旁。

**落点**：scripts/check-design-authority.py 增 §4.1 的 ★ 项（第 4/5/6/7/8 项），进 design-authority-baseline.json 棘轮；**不新建门禁脚本**（避免与既有 verify.sh 分层冲突）。

### M3 · 视觉回归（P1）

**做什么**：对关键页面（Studio / VideoCanvas / DesignView）建视觉基线。

**接口**：scripts/check-visual-regression.mjs → 退出码即判定；产物（基线 PNG / diff PNG / 失败清单）落 artifacts/。

**必须遵守的两条官方约束** ✅：① 基线**必须在与测试相同的环境生成**（OS / 浏览器 / 字体 / headless 都影响渲染）；② 用 stylePath 隐藏光标与动画以保证确定性。

**挂载**：挂到 verify.sh --webui 档（不挂 --fast，避免拖慢快闸）。⚠️ 挂载前须先确认 scripts/verify.sh 的分层约定与 scripts/gate-guard-manifest.json 的守卫清单要求（按 AGENTS.md §8 与 §6 的门禁纪律）。

### M4 · 无限画布自动化（P0，本主题主线）

**做什么**：补齐"模板 + 参数化 + 自动布局 + 批量"四件套——这正是 §2.1 对照出的 Marguerite 与 Editroom / 蝉镜 / wuxianhuabuai / openmotion 的**真实差距**（画布引擎本仓已有 ✅）。

| 子件 | 做什么 | 落点 |
|---|---|---|
| **M4-a 模板规格（Motion.md 等价物）** | 定义"分镜 / 时序 / 转场 / 字幕 / 配乐 / 品牌槽位"的 Markdown 规格 | 新增 docs/design/video-templates/（或 templates/video/），格式参考 openmotion 的 Motion.md ✅ |
| **M4-b 模板解析器** | Markdown → 画布节点图（script/character/scene/shot/audio/edit） | 复用 canvasWorkflow.ts 的 node.add / edge.connect 命令序列（命令引擎已是纯函数 ✅） |
| **M4-c 参数化** | 模板变量 → node.setParam（品牌色板、字体、时长、模型、语气） | 与 M1 的令牌同源；canvasWorkflow 已支持 node.setParam ✅ |
| **M4-d 自动布局** | 按 kind 分列（script → character → scene → shot → audio → edit）做分层 DAG 布局 | 借 React Flow 的 dagre/elk 思路 ✅；落 webui/src/studio/ |
| **M4-e 批量** | 一个模板 × N 个变体（不同风格引用 / 角色引用 / seed）→ 分支节点 | 借 wuxianhuabuai 的 --batch=8 ✅ + 蝉镜的"分支不重算" ✅ |

**接口**：
- POST /api/studio/projects/{id}/instantiate { templateId, params, variants } → { projectId, nodeIds[], edges[] }
- GET /api/studio/templates → [{ id, name, params[], nodeCount }]
- 渲染出口复用现有 POST /api/studio/projects/{id}/assemble ✅（已在 webui/src/studio/api.ts）

**优先级理由**：P0（这是用户明确要的"自动化无限画布工作流"主交付），但**必须先做 M4-a**，否则自动化只是"手工搭图"。

### M5 · 自动剪辑管线（P1，把已有零件接成一条线）

**做什么**：把 §2.2.2 的五段接成一条**可观测**的自动线，全部落在已有工具上：

```
frames/probe(media.rs)
  → 镜头切分(PySceneDetect, BSD-3)
  → 转写+词级时间戳(Whisper MIT / WhisperX BSD-2)
  → 静默/低运动剔除(Auto-Editor) + 拍点对齐
  → EDL(webui/src/studio/edl.ts 已有)
  → 渲染(media_edit.rs / ffmpeg_bin.rs；字幕、响度 -14 LUFS、任意画幅)
  → 回执(media_workflow.rs 的 EvidenceGap / RunReport)
```

**接口**：
- POST /api/studio/projects/{id}/auto-edit { strategy: "silence" | "motion" | "beat" | "speech", target: { loudnessLufs, aspect, captionStyle } } → { edlRevision, cuts[], captionTracks[], loudnessReport }
- GET /api/studio/projects/{id}/auto-edit/report → 机器判定项全绿与否（见 §6）

**约束**：① 不新造剪辑格式——沿用 webui/src/studio/edl.ts 已有 EDL（edl-revision.spec.ts 在）；② 产出必须带**证据**（media_workflow.rs 已有 EvidenceGap 概念 ✅）；③ 镜头切分依赖 ffmpeg（与 ffmpeg_bin.rs 的外部二进制路线一致 ✅）。

### M6 · 3D 轻量路径（P2）

**做什么**：一条资产两处消费（见 §2.5 结论 3），并把 plan → blender run_script → asset → shot 接进画布（M4 的节点类型扩展）。

**接口**：复用现有 blender 工具动作（probe/run_script/render ✅）；新增 POST /api/studio/projects/{id}/asset/3d { planImage | cadFile, script } → { assetId, previewUrl, frames[] }

**明确不做**：不引入 TouchDesigner / Houdini 级实时引擎。

### M7 · 许可证护栏（P0，成本极低、风险最高）

**做什么**：把"选型前查许可证"做成智能体可执行的硬约束。

**已核验的硬事实**：
- **Flux**：FLUX.1 [schnell] = **apache-2.0**；FLUX.1 [dev] 及 Fill / Canny / Depth / Redux dev = **非商用许可** ✅ → 商用必须选对型号
- **Remotion**：个人与 ≤3 人公司免费；超出需 Company（**$25/mo/seat**）；**自动化视频产品必须 Automators** ✅ → 若引入 Remotion 做批量出片，许可成本必须先算清
- **tldraw**：自有许可，**生产用需商业许可** ✅ → 只借鉴不引入
- **ComfyUI**：**GPL-3.0** ✅ → 只能独立进程/服务调用，不得链接进 Rust 主链
- **Editroom**：MIT ✅（但 macOS only）；**MoviePy MIT** ✅；**Whisper MIT** ✅；**WhisperX BSD-2** ✅；**PySceneDetect BSD-3** ✅；**axe-core MPL-2.0** ✅；**three.js MIT** ✅；**openmotion Apache-2.0** ✅；**Auto-Editor ⚠️ 未核验**

**接口**：GET /api/capabilities/licenses → [{ capability, spdx, commercialUse: "allowed"|"non-commercial"|"unknown", source }]；Agent 选型前必须查，unknown 一律拒绝自动调用。

### 优先级总表

| 优先级 | 模块 | 交付物 | 依赖 |
|---|---|---|---|
| **P0** | M1 设计契约 | 扩展 design/tokens.json + /api/design/profile | 无 |
| **P0** | M2 审美评审器 | /api/design/review + 棘轮新增 ★ 指标 | M1 |
| **P0** | M4 无限画布自动化 | M4-a 模板规格 → M4-b~e 解析/参数化/布局/批量 | M1（变量） |
| **P0** | M7 许可证护栏 | /api/capabilities/licenses | 无 |
| **P1** | M3 视觉回归 | scripts/check-visual-regression.mjs + 挂 --webui | M1 |
| **P1** | M5 自动剪辑管线 | /api/studio/projects/{id}/auto-edit | 已有 media/media_edit/media_workflow |
| **P2** | M6 3D 轻量路径 | /api/studio/projects/{id}/asset/3d | M4 |

**建议顺序**：**M7 → M1 → M2 → M4-a → M4-b/c/d/e → M5 → M3 → M6**。
理由：M7 零成本挡掉最贵的坑（Remotion 商业许可、Flux 非商用权重、ComfyUI GPL 链接）；M1 是所有下游的共同底座；M4-a 是自动化工作流的真正入口（M4-b~e 没有它就退化成"手工搭图 + 脚本"）；M3 与 M6 放最后，因为它们依赖前面的产物稳定。

## 6. 验收指标建议

> 全部要求**可观测、可复现**。⚠️ 阈值均为建议初值，必须先建立基线再设闸（沿用 design-authority-baseline.json 的棘轮方法：**先测首次值写基线，再逐步收紧**）。

### 6.1 审美与设计

| # | 指标 | 观测来源 | 判定 |
|---|---|---|---|
| A1 | 新增自动指标进入棘轮的条数 | scripts/design-authority-baseline.json | ★ 项全部入表，且 --write-baseline 后 baseline ≤ cap |
| A2 | python scripts/check-design-authority.py 退出码 | 既有门禁 | = 0，且**连续两次运行不产生基线回退** |
| A3 | 对比度违规数 | axe color-contrast（M2 报告） | 新增/改动页面 = 0；存量页面只许下降 |
| A4 | 视觉回归超阈用例数 | check-visual-regression.mjs | = 0（threshold=0.2 + maxDiffPixels 阈值化） |
| A5 | 视觉回归稳定性 | 同 commit 连跑两次的 diff | 差异像素 = 0（证明确定性） |
| A6 | 令牌同步漂移 | check-tokens-sync.mjs / check-cross-surface-brand.py | = 0 |
| A7 | 人工抽样通过率 | M2 subjective（4 题） | 每题通过率 ≥ 首轮基线；跌破即阻断发布 |

### 6.2 无限画布自动化（Video 模式）

| # | 指标 | 观测来源 | 判定 |
|---|---|---|---|
| B1 | 模板实例化一次成功率 | M4-b/c 的 instantiate 回执 | ≥ 95%（样本 ≥ 30 次） |
| B2 | 批量变体成功率 | M4-e | N 个变体中成功产出 ≥ N-1；失败必须带 EvidenceGap |
| 边界 | 下列 B 系列指标为建议验收值，本轮未运行压测；不覆盖未纳入回放命令的类型 | | |

| B3 | 命令可逆性 | canvasWorkflow.ts 的命令回放 | undo/redo 往返后 **状态哈希完全一致**（100%） |
| 边界 | 「既有设计已保证」仅指代码中已写明冲突返回路径，本轮未做并发压测验证 | | |

| B4 | 冲突显式率 | 多 cursor 并发压测 | 冲突 **100% 显式返回**，**0 次静默覆盖**（既有设计已保证 ✅） |
| B5 | 交互次数 | 一句 brief → 可交付成片 | ≤ 3 次人工交互（对齐"三段向导"设计 ✅） |
| B6 | DAG 合法率 | media_workflow.rs 的 validate_graph | = 0 非法图进入执行 |

### 6.3 自动剪辑与成片

| # | 指标 | 观测来源 | 判定 |
|---|---|---|---|
| C1 | 成片整体响度 | ffmpeg 响度报告 | **-14 LUFS ±1**（YouTube 档；对齐 Editroom 目标 ✅）；真峰值 ≤ -1 dBTP |
| C2 | 字幕行长 / 时长 | 自动剪辑报告 | 每行 ≤ 42 字符；每行停留 ≥ 1.5s 且 ≤ 7s（◐ 建议初值） |
| C3 | 字幕安全区 | 自动剪辑报告 | 字幕底边 ≥ 画面高 5%（按平台规格调整） |
| C4 | 拍点命中率 | 切点与节拍时间差 | ≥ 80% 切点 |Δt| < 80ms（◐ 建议初值） |
| C5 | 切点误切率 | 与人工标注 10 分钟样本对照 | 误切率 ≤ 5%（◐ 建议初值） |
| C6 | 词级时间戳偏差 | WhisperX 词级时间戳 vs 音频 onset | P50 ≤ 120ms、P95 ≤ 300ms（◐ 建议初值） |
| C7 | 人工队列规模 | 既有 acceptance-loop 的 YELLOW/RED 队列 | 队列中 GREEN 占比 = 0（人只判黄红 ✅） |
| C8 | 付费轮次 | 既有 acceptance-loop 口径 | paid_rounds_per_shot 下降、first_pass_green_rate 上升（沿用既有口径 ✅） |

### 6.4 许可证与成本

| # | 指标 | 观测来源 | 判定 |
|---|---|---|---|
| D1 | 非商用资产误用 | M7 选型日志 | = 0 |
| D2 | 未知许可资产的自动调用 | M7 选型日志 | = 0（unknown 一律拒调） |
| D3 | 单成片成本 | 生成账单 + 渲染耗时 | 相对基线不上升；分支/批量不得使单产物成本线性放大 |

## 7. 未覆盖与待验证

### 7.1 不可核验链接（**明确标注，未引用其任何内容**）

| 链接 | 状态 | 说明 |
|---|---|---|
| https://x.com/leaf_sanren/status/2127390179979850070 | ⚠️ **未能核验** | x.com / twitter.com / r.jina.ai 三条路径本轮全部失败（web_fetch 网络请求失败 / 连接超时）；bash 直连网络在本机不可用（curl 连 x.com、r.jina.ai、github.com 均 "Failed to connect ... port 443"），仅宿主 fetch/search 工具联网 |
| https://x.com/leaf_sanren/status/2122673250778194327 | ⚠️ **未能核验** | 同上 |

**因此**：本报告关于"叶子三人的无限画布视频工作流"的任何表述均**不来自这两条帖子**，而是来自可核验的第三方产品页（蝉镜AI 无限画布 https://doc.chanjing.cc/help-center/infinite-canvas.html 、无限画布 https://www.wuxianhuabuai.com/ 、LitMedia Infinite Canvas https://www.litvid.org/ai-video-workflow ）与开源仓库（openmotion https://github.com/nexu-io/openmotion ）。**若这两条帖子是用户意图的唯一权威来源，需在网络可达的环境重跑核验后再据此修订结论。**

### 7.2 未核验的许可证 / 条款

| 对象 | 状态 |
|---|---|
| **Auto-Editor**（https://github.com/WyattBlue/auto-editor ） | ⚠️ LICENSE 文件 master/LICENSE 与 main/LICENSE 均返回 404 → **具体条款未核验** |
| **TouchDesigner 许可条款** | ⚠️ 官方 https://derivative.ca/Buy 返回 404；许可信息来自第三方站 https://touchdesigner.org/ （"Free Non-Commercial licence"、Build 2025.33230、Python 3.11、免费版 1280×1280）→ **◐ 二手，未从官方取得** |
| **wuxianhuabuai.com 主体与许可** | ⚠️ **未核验**（站内未见公开 LICENSE 声明，检索未发现） |
| **美图设计室主体与条款** | ⚠️ whea.me 直连失败；机制仅由其官方内容站文章 https://designkit.com/article/agentstjc20250913 间接核验 → ◐ |

### 7.3 未核验的数值 / 细节

| 对象 | 状态 |
|---|---|
| **openmotion 星数** | ⚠️ README 徽章自记 **9.5k（2026-11-09）**，第三方镜像（https://gitofanton.com/repo/nexu-io/openmotion 、https://agentlenshq.com/ ）显示 **~19k / 1.9k forks（2026-12-06）** → **两者不一致，本报告不采信任一数字** |
| **ComfyUI / tldraw / React Flow 当前星数** | ⚠️ 本轮 GitHub API 触发限流（API rate limit exceeded）→ 未复测。ComfyUI 的 148,029★ 仅作为**本仓既有文档于 2026-11-25 的读数**引用，已注明出处 |
| **FFmpeg 具体 filter 语义** | ⚠️ loudnorm / scdet / silencedetect / select='gt(scene,…)' / xfade / atempo / subtitles 的**官方说明行本轮未逐条核对**（抽取正文命中不足）→ 落地须以 https://ffmpeg.org/ffmpeg-filters.html 为准 |
| **Midjourney 参数明细** | ⚠️ 官方页仅核验到标题与描述；参数明细来自第三方速查表 https://sref-midjourney.com/zh/cheatsheet （◐，该表自述"请参考官方文档"）→ 须以 https://docs.midjourney.com/hc/en-us/articles/32859204029709-Parameter-List 为准 |
| **Canva Brand Kit** | ⚠️ 帮助页被重定向至 canva.cn 导航，正文未取得 |
| **Figma FigJam 可编程接口** | ⚠️ 未核验 Plugin/REST 细节；本报告**不据此断言其不可程序化** |
| **Storybook 视觉回归断言语法** | ⚠️ 仅核验页面可达与指向 Chromatic 的 Visual Test 入口，正文未取得 |
| **W3C WCAG Understanding 页** | ⚠️ https://www.w3.org/WAI/WCAG22/Understanding/contrast-minimum.html 本轮被 Cloudflare 拦截 → 对比度数值改由 WebAIM 核验（https://webaim.org/resources/contrastchecker/ ✅） |
| **SDXL / SD3.5 仓库条款** | ⚠️ 未单独核验（仅核验 ComfyUI 原生支持列表 ✅ 与 Flux 权重许可表 ✅） |
| **Runway / 即梦 / 可灵 的 API 与定价** | ⚠️ 未核验（即梦页面价格为动态快照，仅作量级参考） |

### 7.4 本次调研未做的事

- **未修改 / 未创建 / 未删除仓库内任何既有文件**；唯一新增文件是本报告 artifacts/research-2026-12-06/04-visual-video-workflow.md。
（边界：本报告的所有阈值与接口均为建议，未在本轮验证；不覆盖任何已通过或已构建的声明。）

- **未运行** cargo / npm / pytest / scripts/verify.sh（按任务硬约束）。因此**本报告不含任何"已通过 / 已构建 / 已实测"的声明**；§5、§6 的所有阈值与接口均为**建议**，未在本轮验证。
- 未核验 Editroom 的 **MCP 工具清单与协议细节**（仅核验 README 的能力描述："Claude and ChatGPT can edit an open project directly over MCP, with their own cursor on the timeline"）。
- 未核验 nexu-io/openmotion 的品牌套件（brand kit）实现细节与 Motion.md 语法全文。
- 未做本仓 webui/src/studio/* 的逐行代码审计；仓库侧结论均为**静态阅读**所得并附 文件:行。
- 未对 §4.1 的 ★ 指标做基线测量——**首轮基线必须由 M2 实测产生**，本报告给出的数值只是设计初值。
