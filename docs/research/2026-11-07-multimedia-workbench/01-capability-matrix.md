# 多模态创作能力矩阵与成品源码调研

> 调研日：2026-11-07。范围：成品级开源创作工作台、Codex/Agent 技能、豆包/火山引擎媒体 API、LibTV 与小云雀公开产品资料，以及 Marguerite 当前实现。
>
> 证据边界：开源项目均深读固定 commit 的真实源码，但未在本机逐一安装运行；未发起任何付费生成，未验证 GPU 显存、模型质量、云端配额或真实取消时延。`已具备`表示所读源码存在完整实现，不表示本轮实跑通过。Star、下载量、Issue 仅作采用迹象，不等于活跃用户数。

## 1. 筛选与判定口径

### 1.1 成品硬门槛

1. 有完整 UI 或完整 CLI，不是论文附件、单脚本或模型 demo。
2. 有正式 release 或稳定版本；预发布 Beta 不算稳定版。
3. 默认分支最近一年仍有维护，且有真实用户使用迹象。
4. 有端到端生产链路，而非只封装一次模型调用。
5. 图像、视频、音频、3D、多模态五类各选最强两个，共十个；不足时不为凑数降低标准。

### 1.2 矩阵状态

| 状态 | 含义 |
|---|---|
| 已具备 | 主程序或官方接口存在完整实现；外部模型、密钥或硬件仍是运行前提 |
| 需接线 | 可通过插件、外部引擎、自定义工作流或新增适配层兑现，不能直接当成开箱能力 |
| 缺失 | 本次所读源码未见实现；不是对项目全部第三方生态的否定 |
| 不建议采用 | 能力可能存在，但许可证、安全性、部署或架构不适合 Marguerite 直接采用 |

另用「未验证」标注本轮没有运行证据的质量、性能与兼容性结论。官方宣传、README 单方说法与源码事实分开记录。

## 2. 入选成品与能力矩阵

### 2.1 十个入选项目

以下数据为 **2026-11-07 GitHub API 瞬时值**；star 是采用旁证，不是活跃用户。release 与源码 commit 分开列，避免用旧 release 冒充新快照。所有能力结论均来自固定 commit 源码，未在本机安装运行。

| 项目 | 赛道与成品形态 | License | 最新 release / 最近 push | stars | 依赖与采用裁决 |
|---|---|---|---|---:|---|
| [ComfyUI](https://github.com/Comfy-Org/ComfyUI) `1332fab` | 节点式图像工作流 UI + API | GPL-3.0 | v0.44.0 / 2026-11-04；push 11-07 | 145,496 | 另备模型与 GPU/CPU；参考图与缓存，代码引入须做 copyleft 审查。[cite:40] |
| [InvokeAI](https://github.com/invoke-ai/InvokeAI) `58d090b` | 图像生成、Canvas、Workflow 桌面/Web 台 | Apache-2.0 | v6.14.4 / 2026-11-03；push 11-07 | 29,011 | Python 3.12、模型与硬件；优先参考项目/队列/Canvas。[cite:50] |
| [MoneyPrinterTurbo](https://github.com/harry0703/MoneyPrinterTurbo) `8b0206b` | Streamlit/FastAPI/CLI 自动成片 | MIT | v1.3.10 / 2026-11-07 | 140,383 | FFmpeg、LLM/TTS/库存或云镜头；参考 revision 与防重复扣费。[cite:60] |
| [OpenShot](https://github.com/OpenShot/openshot-qt) `eead0c7` | PyQt 多轨剪辑 + C++ libopenshot | GPL-3.0-or-later | v4.1.1 / 2026-11-02；push 11-07 | 6,753 | 普通剪辑可本地；AI 模板依赖实验性 ComfyUI，参考导出与项目模型。[cite:70] |
| [GPT-SoVITS](https://github.com/RVC-Boss/GPT-SoVITS) `04a44eb` | Gradio/PyQt/FastAPI TTS 与训练台 | MIT | 20250606v2pro / 2025-06-06；push 2026-10-31 | 64,454 | PyTorch/FFmpeg，权重与声音授权；release 旧于所读 v5 快照。[cite:80] |
| [fish-speech](https://github.com/fishaudio/fish-speech) `0f8a12e` | React/Kui TTS、参考音色与流式推理 | Fish Audio Community License | v1.5.1 / 2025-05-31；push 2026-11-02 | 33,603 | 高显存；Hosted Service 与权重许可受限，**不建议直接集成**。[cite:90][cite:95] |
| [3DGenStudio](https://github.com/visualbruno/3DGenStudio) `ef63876` | Electron/React 3D 资产生产台 | 3D Gen Studio Community License | v3.5.7 / 2026-11-03；push 11-06 | 768 | ComfyUI/FastAPI/云 key；限制再分发、付费 SaaS/捆绑，参考结构不直接打包。[cite:100][cite:107] |
| [ComfyUI-3D-Pack](https://github.com/MrForExample/ComfyUI-3D-Pack) `9e8096e` | ComfyUI 宿主内端到端 3D 节点包 | MIT，模型/组件另计 | v0.1.6 / 2025-08-07；push 2025-12-29 | 3,902 | 不是独立应用；宿主、权重、CUDA/编译链与模型许可均需接线。[cite:110][cite:115] |
| [OpenCreator](https://github.com/krillinai/OpenCreator) `ee78eef` | React/Electron 多工具创作台 + Fastify | Apache-2.0 | v3.3.0 / 2026-11-03；push 11-05 | 14,197 | Codex、FFmpeg、云供应商；优先参考 ProviderRequest/Artifact/Snapshot。[cite:120] |
| [ArcReel](https://github.com/ArcReel/ArcReel) `27c2a04` | React/FastAPI 剧本到成片流水线 | AGPL-3.0 + NOTICE | v0.35.0 / 2026-11-01；push 11-07 | 6,201 | Claude Agent SDK、FFmpeg、云模型；参考恢复与账本，不直接移植代码。[cite:130][cite:137] |

OpenCut 主仓重写且 Classic 归档、LTX Desktop 仍标 Beta，因此未入选；Remotion/Revideo 是编程渲染引擎而非成品工作台；Seedance MCP 的 release、采用迹象与 license 均不足。[cite:150][cite:151][cite:152][cite:34]

### 2.2 图像与视频成品能力矩阵

格内状态描述主程序/官方包在所读 commit 的边界；外部模型始终是运行前提。「需接线」包括需要自行组合节点、安装社区插件或接外部引擎。

| 能力 | ComfyUI | InvokeAI | MoneyPrinterTurbo | OpenShot | Marguerite |
|---|---|---|---|---|---|
| 生图 | **已具备**：内置采样/解码/保存节点，需模型。[cite:44] | **已具备**：Generate 主路径。[cite:53] | **缺失**：主链是文案到镜头，不是独立生图台 | **需接线**：实验 ComfyUI 模板。[cite:75] | **已具备**：OpenAI 兼容接口；真实供应商未验收。[cite:1] |
| 修图 | **需接线**：VAE/img2img 节点链。[cite:44] | **已具备**：Denoise 与 Canvas。[cite:53] | **缺失** | **缺失**：未见通用图像编辑器 | **需接线**：输入图只到脚本，未暴露统一参数。[cite:2] |
| 抠图/去背 | **需接线**：去背模型只出 MASK，透明化另接。[cite:44] | **需接线**：官方指向社区节点，非原生。[cite:53] | **缺失** | **缺失** | **需接线**：无统一 mask→alpha 合同 |
| 扩图 | **需接线**：Pad 产生画布/MASK，仍接采样链。[cite:44] | **已具备**：Canvas 生成框与图层。[cite:54] | **缺失** | **缺失** | **缺失**：无扩画布与 outpainting 合同 |
| 局部重绘 | **需接线**：Inpaint/NoiseMask 节点组合。[cite:44] | **已具备**：mask、staging、接受为图层。[cite:54] | **缺失** | **缺失** | **缺失**：无通用 mask/坐标编辑入口 |
| 风格迁移 | **需接线**：StyleModelApply 依赖兼容模型。[cite:44] | **需接线**：IP-Adapter/Krea 风格参考，受模型族限制。[cite:53] | **缺失** | **缺失** | **需接线**：只能走图生图脚本，非独立合同 |
| 视频生成 | **需接线**：本次未核实主仓完整视频模型链 | **需接线**：Video 预设存在，端到端模型输出未验证 | **已具备**：库存或云 AI 镜头自动生产，不内置基础模型。[cite:65] | **需接线**：实验本地 ComfyUI。[cite:75] | **已具备**：同步/任务 ID 轮询下载，未做云验收。[cite:3] |
| 视频剪辑 | **缺失** | **缺失** | **已具备**：自动裁切/拼接/变速/转场；无手动多轨。[cite:65] | **已具备**：多轨、转场、效果、关键帧与导出。[cite:71][cite:73] | **已具备**：ffmpeg 段计划/缓存/版本；非多轨。[cite:4] |
| 配乐/配音 | **缺失** | **缺失** | **已具备**：云/自托管 TTS、曲库与云音乐。[cite:65] | **需接线**：录音/音频编辑已有，TTS/生成音乐依赖 Comfy 模板 | **已具备**：ASR/TTS、配音、音乐/歌曲接口。[cite:6] |
| 语音克隆 | **缺失** | **缺失** | **缺失**：未见授权克隆合同 | **缺失** | **已具备**：ElevenLabs + 强制同意元数据。[cite:7] |
| 3D 生成 | **需接线**：依赖 3D-Pack 等外部插件 | **缺失** | **缺失** | **缺失** | **缺失**：只有 Blender 执行桥，无生成引擎。[cite:11] |

### 2.3 音频与 3D 专项能力矩阵

| 能力 | GPT-SoVITS | fish-speech | 3DGenStudio | ComfyUI-3D-Pack | Marguerite |
|---|---|---|---|---|---|
| 生图/修图 | **缺失** | **缺失** | **需接线**：经 ComfyUI 文生图/图片编辑。[cite:101] | **需接线**：由宿主图像节点组合 | **已具备 / 需接线**：分别见生图与输入图边界。[cite:1][cite:2] |
| 抠图/扩图/局部重绘 | **缺失** | **缺失** | **需接线**：取决于所接 ComfyUI 工作流，不是 3D 台原生保证 | **需接线**：由宿主与其他节点承担 | **需接线 / 缺失 / 缺失**：无统一精细编辑合同 |
| 风格迁移 | **缺失** | **缺失** | **需接线**：图像阶段外部工作流 | **需接线**：宿主模型链 | **需接线**：图生图脚本路径 |
| 视频生成 | **缺失** | **缺失** | **缺失**：动作/渲染不等同通用 AI 视频生成 | **需接线**：Orbit 只输出环绕序列/视频 | **已具备**：provider 提交/轮询/下载。[cite:3] |
| 视频剪辑 | **缺失** | **缺失** | **缺失**：手编动画 clip 不是通用视频时间线 | **缺失** | **已具备**：段级剪辑与版本。[cite:4] |
| 配乐/配音 | **已具备**：TTS 配音；音乐生成缺失。[cite:81] | **已具备**：TTS/多角色；音乐未见入口。[cite:91] | **缺失** | **缺失** | **已具备**：配音与音乐/歌曲 API。[cite:6] |
| 语音克隆 | **已具备**：3–10 秒参考/少样本与微调。[cite:82] | **已具备**：参考音频+转写、持久音色 ID。[cite:93] | **缺失** | **缺失** | **已具备**：云端克隆与同意门槛。[cite:7] |
| 音频剪辑 | **需接线**：数据集切分/合并不是通用编辑器。[cite:84] | **缺失**：Drama 3 编辑宣称未在此快照 UI/API 开放。[cite:96] | **缺失** | **缺失** | **已具备**：ffmpeg 转码/拼接；非多轨音频台 |
| 3D 生成 | **缺失** | **缺失** | **已具备**：文本/图片到网格、纹理、绑定与多格式导出，依赖外部引擎。[cite:101] | **需接线**：完整单图/多视图到网格节点链，宿主与权重必备。[cite:112] | **缺失**：无 text/image-to-3D provider/权重。[cite:11] |

### 2.4 多模态工作台能力矩阵

| 能力 | OpenCreator | ArcReel | Marguerite |
|---|---|---|---|
| 生图 | **已具备**：预览、重做、下载。[cite:121] | **已具备**：角色/场景/分镜等图像链。[cite:131] | **已具备**：provider 工具与技能。[cite:1] |
| 修图/抠图/扩图/局部重绘 | **缺失**：未见通用 mask/图层编辑合同 | **需接线**：有资产与节点编辑，未据此认定通用精细修图 | **需接线 / 缺失**：仅输入图脚本，缺精细合同 |
| 风格迁移 | **需接线**：取决于供应商，未形成统一风格模型合同 | **已具备**：重制转绘公开工作流支持换风格。[cite:131] | **需接线**：图生图路径 |
| 视频生成 | **已具备**：图像/视频任务与下载。[cite:126] | **已具备**：资产参考生视频与 provider job。[cite:132] | **已具备**：三路技能与 Rust 轮询。[cite:3] |
| 视频剪辑 | **已具备**：自动 Remotion/视频翻译合成，非通用多轨。[cite:121] | **已具备**：剪辑时间线、MP4/剪映草稿。[cite:138] | **已具备**：段级剪辑，缺多轨。[cite:4] |
| 配乐/配音 | **已具备**：TTS/翻译配音；音乐生成未证实 | **已具备**：TTS；音乐生成未证实 | **已具备**：TTS/配音/音乐接口。[cite:6] |
| 语音克隆 | **缺失**：本次未见授权克隆合同 | **缺失**：本次未见授权克隆合同 | **已具备**：同意元数据先行。[cite:7] |
| 3D 生成 | **缺失** | **缺失** | **缺失** |
| 愿望→剧本→分镜→资产→成片 | **需接线**：火柴人链完整；通用多工具并非统一长剧链。[cite:121] | **已具备**：多条剧本/广告生产链与审核闸门。[cite:131] | **需接线**：特定短剧已有，通用对象与主界面未贯通。[cite:8] |

## 3. 十项源码深读

### 3.1 ComfyUI：图执行与缓存强，持久任务和大众 IA 弱

- **架构与状态**：Python/aiohttp HTTP+WebSocket，后台 worker 从堆队列取图执行；默认 TS/Vue 前端来自独立 `comfyui-frontend-package`，所以后端 commit 不能充当该前端源码证据。[cite:41][cite:42]
- **任务编排**：`POST /prompt` 返回 `prompt_id`，`/queue`、`/history`、`/api/jobs` 与 WebSocket 提供状态；待运行项出队、运行项软中断，Jobs 映射 completed/failed/cancelled。未见自动重试或统一任务超时。[cite:41]
- **数据与资产**：models/input/output/temp/user 分目录；输出计数器命名，PNG 可内嵌 prompt/workflow。资产库可记录路径、job、预览与可选 BLAKE3，但没有项目实体和持久任务队列。[cite:45]
- **缓存**：执行键含节点 class、祖先、输入和 `IS_CHANGED`；LoadImage 用 SHA-256 检测变化，支持 RAM-pressure/classic/LRU/none 与淘汰。资产哈希的未来去重说明不能当成当前默认去重事实。[cite:43]
- **失败与恢复**：错误事件含节点、输入、traceback 和已执行节点；history/queue 在内存，重启不续跑，已 SaveImage 的中间 PNG 不因后续失败回滚。[cite:41]
- **UI**：默认 Loader→Prompt→KSampler→VAEDecode→SaveImage，自由度极高，复杂参数主要靠节点图而非任务向导收敛。[cite:42]
- **依赖与风险**：默认回环，模型另备；可选 partner 节点会出网计费。GPL、模型/LoRA 条款和第三方任意节点须分别审查。[cite:46]
- **借鉴 / 不采纳**：借鉴 typed graph、输入签名增量执行、自描述 PNG、结构化节点错误；不采纳内存任务史、计数器身份、节点图作为唯一主 UI 和不受限节点供应链。

### 3.2 InvokeAI：最接近可复用项目/队列/Canvas 合同

- **架构与状态**：FastAPI+Socket.IO+invocation graph；webv2 是 React 19 与独立 Canvas engine，另有 webv1/Redux，SQL、JSON 文档和文件共同保存状态。[cite:52][cite:56]
- **任务编排**：入队有幂等键、payload hash 和回执；状态为 pending/in_progress/waiting/completed/failed/canceled，支持取消、暂停/恢复处理器和从保存图克隆失败项手动重试。启动把中断项标 canceled，不是崩溃续跑；未见统一超时。[cite:50]
- **数据模型**：project/workflow 带 revision，session_queue 保存图、project、错误与重试来源；图片 UUID、元数据和缩略图入库，模型路径唯一，默认 BLAKE3。[cite:51][cite:55]
- **缓存**：调用缓存以排除节点 id 的 JSON 做进程内哈希，默认 LRU 512；资源删除使相关项失效，模型/RAM/VRAM 有预算。不是持久跨进程内容寻址缓存。[cite:55]
- **失败与恢复**：session 错误类型/消息/traceback 入库并发事件；中间产物清理保护活动任务、近 30 分钟、已保存文档和仍被引用素材；撤销历史不持久化。[cite:52][cite:54]
- **UI**：Compose/Edit/Video/Workflow 预设，左生成、右检查，中间 Preview/Canvas/Gallery/Workflow；模型切换禁用不兼容组件，比自由节点图更收敛。[cite:54]
- **依赖与风险**：严格 Python 3.12；SD1.5/SDXL 与大模型显存需求不同，外部 OpenAI/Gemini/Seedream 会出网。自定义 Python 节点和模型 OpenRAIL 等许可不可忽略。[cite:56]
- **借鉴 / 不采纳**：借鉴 revision 乐观锁、幂等回执、模型感知参数门控、非破坏 staging、安全回收；不照搬双前端、重启即取消、进程内缓存键和任意节点信任。

### 3.3 MoneyPrinterTurbo：自动成片回执好，双任务模型不宜照搬

- **架构与状态**：Streamlit WebUI、FastAPI、CLI 共用服务层；Memory/Redis 双任务存储，MoviePy/FFmpeg 渲染。[cite:60][cite:61]
- **任务编排**：`POST /videos` 创建 UUID 入队；Redis 用 Lua 占额、租约心跳和启动补派。主任务仅 processing/complete/failed，failed_stage/error 定位阶段，批量中已完成成片保留。[cite:61]
- **重试/取消**：Seedance 提交不重试；拿到 remote_id 后轮询同一任务，默认 1800 秒、连续五次瞬断后报“不确定”。主 API 无取消，忙碌 DELETE 返回 409；运行中主任务重启恢复未证实。[cite:62]
- **数据模型**：普通任务落 `storage/tasks/<id>`；另有未接 WebUI 的 opt-in VideoProject CLI，以 `project.json → revisions → SHA assets → fingerprint artifacts/export` 和稳定 scene ID 驱动局部重渲，不是另一套 AI 生成器。[cite:63]
- **缓存**：素材搜索以业务参数 SHA-256 为键，JSON 24 小时、原子发布；视频按 URL MD5 命名，有按龄清理和删除前身份复查。revision/artifact 无自动淘汰。[cite:64]
- **失败与 UI**：VideoProject 阶段默认 600 秒，有 cancel 文件、显式 retry 和 artifact 校验，`.work` 不可信；WebUI 展示阶段、耗时、日志、remote ID 和错误，主路径为文案—视频—音频—字幕—生成。[cite:63][cite:65]
- **依赖与风险**：LLM 文案→库存或云 AI 镜头→自动合成，不内置基础视频模型；Whisper 可 CPU/CUDA，云镜头付费。代码 MIT 不覆盖素材和模型许可。[cite:65]
- **借鉴 / 不采纳**：借鉴 remote ID 防重复扣费、稳定 scene ID、revision 指纹、原子缓存；不照搬 Streamlit 巨文件、普通任务/VideoProject 双模型、不可取消和无限版本保留。

### 3.4 OpenShot：多轨剪辑与导出纪律强，AI 队列仍是实验附属

- **架构与状态**：Python/PyQt + C++ libopenshot/Timeline/FFmpeg + JUCE；Qt signals 与 UpdateManager 事务历史驱动状态，无服务端多租户模型。[cite:70][cite:71]
- **数据模型**：`.osp` JSON 含 files/clips/effects/layers/markers/profile/version/history；素材可相对引用，项目 assets 集中保存。history 是 undo/redo，不是不可变版本库；agent `data_version` 用于冲突检测和导出快照。[cite:71]
- **AI 任务**：ComfyUI 为内存单 worker 串行队列，状态 queued/running/canceling/completed/failed/canceled；WebSocket+HTTP 轮询，取消 queue-delete/interrupt。未见自动重跑或重启恢复。[cite:72]
- **导出与半成品**：headless 导出冻结 `spec.json`，独立进程逐帧写 `.partial`，成功后改名，支持查询/cancel，异常转 failed 并清理；GUI 路径未见同等的半成品清理和断点续导。[cite:73]
- **缓存与恢复**：缩略图按文件/帧，波形 SHA-256 落盘并有 64 MiB LRU，帧缓存按字节淘汰；自动保存 backup.osp 和 recovery ZIP 有界，AI 队列仅内存。[cite:74]
- **UI**：Simple View 组合素材/转场/效果/时间线，主路径导入→拖轨→属性/关键帧→Export；导出 Simple 与 Advanced 分层。[cite:73][cite:75]
- **依赖与风险**：普通剪辑无需云，AI 官方建议高显存/大内存/磁盘；GPL copyleft、模型许可另审。[cite:70][cite:75]
- **借鉴 / 不采纳**：借鉴可迁移项目、事务历史、冻结快照、`.partial` 提交和参数分层；不采用内存 AI 队列、GUI 逐帧导出和无差别临时目录清理。

### 3.5 GPT-SoVITS：完整 TTS/训练台，不是持久配音任务系统

- **能力与架构**：Gradio 训练/推理 UI、PyQt、FastAPI v2 共用常驻 TTS；支持完整/流式音频、3–10 秒参考和少样本/微调，音乐生成与通用音频编辑器不在主链。[cite:80][cite:81][cite:82]
- **任务语义**：`GET/POST /tts` 直接返回音频，单例 `asyncio.Lock` 只串行化请求；没有任务 ID、持久队列、轮询、重试或 API 取消。停止 flag 后输出静音不能记作可审计 cancelled。[cite:81][cite:83]
- **数据与资产**：无项目/任务实体；API 音频在内存，PyQt 固定写 `output.wav`；模型按版本扫描权重目录，训练资产落 logs/weights。[cite:82][cite:84]
- **缓存**：主/辅参考特征在内存 `prompt_cache`，没有跨进程共享、TTL 或容量淘汰。[cite:82]
- **失败与恢复**：无统一请求超时、半成品清单或断点续作；异常会重载模型并清 CUDA，流式已发前缀不能回补，API 统一 400。[cite:81][cite:82]
- **UI**：数据集工具→格式化→训练→推理；推理页模型、参考/目标、采样和输出混排，高级参数较多。[cite:83]
- **依赖与风险**：本地 PyTorch/FFmpeg，可 CPU 回退，实际 CUDA 需求随模型；MIT 不覆盖底模和声音权利。[cite:80]
- **借鉴 / 不采纳**：借鉴版本化模型注册、数据预处理、参考特征复用与显存清理；不照搬全局单例、固定覆盖文件、静音终态和全参数平铺。

### 3.6 fish-speech：参考音色与请求预校验可借鉴，许可与任务边界限制明显

- **能力与架构**：React `/ui` + Kui/Uvicorn，启动加载模型；支持 TTS、多角色 speaker、参考音频/转写与持久音色 ID。Drama 3 的局部语音编辑只有 README 宣称，此快照 CLI/API/UI 未开放，不能记为已具备。[cite:91][cite:96]
- **任务语义**：`llama_queue` 把请求送单个 daemon 模型线程，`/v1/tts` 同步/流式返回；这是内部 FIFO，不是带任务 ID、轮询、重试、取消的用户作业系统。[cite:92]
- **数据与资产**：持久音色为 `references/<id>/sample.<ext>` 与 `sample.lab`；服务端不登记生成资产，React Blob 下载地址刷新即失，CLI 才写最终音频。[cite:93][cite:94]
- **缓存**：`ref_by_id/ref_by_hash` 是无 TTL/容量上限的进程内字典；多 worker 各自加载模型，不共享队列或显存。[cite:92][cite:93]
- **失败与恢复**：服务器读取无统一超时，断连不传播模型取消；达到 token 上限可能截断仍返回音频，没有结构化 partial。参考音色新增失败会清理临时目录，是可取的事务边界。[cite:92][cite:93]
- **UI**：左 Input/Output、右 Reference/Settings；从 `/v1/tts/defaults` 取默认值，模型不适用参数禁用，但本地 `latency` 字段不能当加速保证。[cite:94]
- **依赖与许可**：S2-Pro/Drama 3 显存要求高；FACL 对 Hosted Service、署名和权重另有限制，可辨识自然人声音须授权。[cite:95]
- **借鉴 / 不采纳**：借鉴预校验、模型默认值协商、音色文件规范、失败回滚、模型线程解耦；不采纳内部 FIFO 当任务中心、无界缓存、Blob 资产库，也未解决许可前直接集成。

### 3.7 3DGenStudio：完整 3D 资产链与结果上传补偿，许可证不宜直接打包

- **能力边界**：文本→3D 走 Tripo/Tencent 云 API，本地走 ComfyUI 文生图/编辑后生成网格；支持图生 3D、白模、UV/重拓扑/烘焙/PBR、GLB/OBJ/FBX/PLY/STL、绑定/动作。不是自研基础 3D 模型或通用 DCC。[cite:101]
- **架构与状态**：React/Vite/Three.js + Electron、Node/Express、FastAPI Mesh Tools、外部 ComfyUI/云 API；桌面 SQLite、共享 PostgreSQL，React Context 与持久卡片共同呈现状态。[cite:102][cite:104]
- **任务编排**：ComfyUI `/prompt`→WebSocket 节点进度→history 轮询→下载→completed/error/cancelled→SSE；取消 jobs-cancel 或 queue-delete/interrupt。云任务需用户 GET RESULT，统一自动重试/取消不存在。[cite:102][cite:103]
- **数据模型**：Projects/Cards/Assets/Connections 统一 Kanban/Graph，`parentId` 串版本，图像/网格/缩略图/工作流/动作分目录。[cite:104]
- **缓存与恢复**：远程资产不可变文件名缓存，原地保存主动失效但无容量淘汰；结果上传失败写 pending-uploads，30 秒扫、最多 20 次并保留放弃文件。这是上传补偿，不是生成断点恢复。[cite:105]
- **失败与 UI**：重启清理本地陈旧 processing 卡片，共享服务器不乱清其他客户端；主路径 Images→Image Edit→Mesh Gen→Mesh Edit→Texturing→Rigging。[cite:105][cite:106]
- **依赖与许可**：ComfyUI、FastAPI、云 key，Mesh Tools 可部分 CPU；许可禁止未经许可的软件转售、付费 SaaS 和商业捆绑，输出可商用不等于软件可再分发。[cite:107]
- **借鉴 / 不采纳**：借鉴卡片—资产—版本、202+SSE、上传 spool；不直接引入限制性代码、无界缓存、内存任务注册和云任务手动取结果。

### 3.8 ComfyUI-3D-Pack：模型节点链完整，宿主/权重/质量终态必须另管

- **能力边界**：单图/多视图→白模或 RGB/PBR 网格，集成多种外部模型；OBJ/PLY/GLB 与 3DGS PLY。主 Mesh 仅单网格、单 albedo 与一张 metallic-roughness，复杂多材质场景不是无损通用合同；无骨骼动画编辑。[cite:110][cite:112]
- **架构与任务**：`__init__.py` 注册节点，Three.js/gsplat iframe 预览；排队、取消、重试和终态全部由宿主 ComfyUI 负责，本包没有独立持久任务系统。[cite:111]
- **数据与缓存**：输出进 ComfyUI output，模型到 Checkpoints；部分下载可 resume，但未固定 HF revision，缓存键不含权重版本。部分 pipeline 缓存无显式淘汰。[cite:112][cite:113]
- **失败与质量**：部分节点清显存/临时文件，不构成统一超时与恢复；固定快照有同名类后绑定遮蔽、固定输出路径并发覆盖和 None→dummy mesh，PBR 失败还可降级只打印警告，不能将“完成”直接当严格质量终态。[cite:113][cite:114]
- **UI**：加载示例→补模型→连 Load/Algorithm/Save/Preview，参数完全节点化，缺少面向普通用户的步骤收敛。[cite:110][cite:111]
- **依赖与许可**：需 ComfyUI、其他节点、HF 权重、CUDA/原生编译链；MIT 不覆盖模型和 vendored 组件，Hunyuan 等有地域/MAU/训练限制。[cite:110][cite:115]
- **借鉴 / 不采纳**：借鉴节点 I/O、示例、可恢复下载和 GLB/3DGS 预览；不称其为自研模型，不采用单纹理主资产模型、固定文件名、dummy 成功和未锁权重供应链。

### 3.9 OpenCreator：ProviderRequest/Artifact/Snapshot 适合许愿台，工具岛 IA 不适合

- **能力边界**：Agent/模板进入创作，火柴人动画有文本/YouTube→剧本审核→旁白配音→一致角色分镜→字幕→Remotion；另有图像、视频、TTS/翻译配音和文章导出。没有通用愿望→长期资产→分集→逐镜主链，Auto Clips/数字人仍开发中，未见 3D。[cite:121]
- **架构与任务**：React 18、Electron、Fastify、SQLite、Codex CLI/app-server、FFmpeg/yt-dlp/Whisper；StageRun 每 1 秒扫描、批量 8、租约 30 秒续租，状态 queued/running/succeeded/failed/canceled/interrupted。[cite:122][cite:123]
- **重试与付费**：显式 stage retry；`ProviderRequest` 在提交前登记 requestKey/requestHash，`unknown_remote_acceptance` 必须先查询、取消或确认可能重复扣费，不能盲目重交。[cite:124]
- **数据与资产**：Project 下 Job、StageRun、Artifact、ResultSnapshot、ProviderRequest、Activity、Issue；Artifact 有路径、版本、SHA、输入指纹和来源边，Snapshot 保存设置与产物引用，上游修改把下游标 stale。[cite:122][cite:125]
- **失败与缓存**：图像/视频落盘失败清理半成品，错误以 Issue、needs_input/failed 呈现；独立视频请求/下载有界，未见统一资产 TTL/LRU，长期版本需容量治理。[cite:125][cite:126]
- **UI**：创作区｜Agent 双栏，窄屏两个页签，双方共享状态机，设置仅展示当前供应商字段。[cite:126]
- **依赖与风险**：源码 Web 要 Node/pnpm/Codex，媒体多依赖云服务；Apache-2.0 不覆盖模型、模板、美术素材和生成内容权利。[cite:120][cite:126]
- **借鉴 / 不采纳**：借鉴 ProviderRequest、Artifact/Snapshot、租约调度与 unknown 裁决；不照搬 Electron+Codex 重绑定和十工具分散 IA。

### 3.10 ArcReel：完整剧本生产链与强账本，AGPL/部署权限是硬边界

- **能力边界**：灵感/小说/剧本/商品素材→内容分析→角色/场景/道具→分集与结构化剧本→分镜→视频/TTS→时间线→MP4/剪映草稿。多宫格、广告配音和参考路线各有边界，未见通用 3D。[cite:131]
- **架构与任务**：React 19+FastAPI+Claude Agent SDK，SQLAlchemy SQLite/PostgreSQL；图像/视频/音频/render 分车道，Task、GenerationBatch、WorkerLease、provider_job_id、checkpoint 持久化。[cite:132][cite:133]
- **队列与取消**：数据库唯一索引对在途同资源去重，SSE+查询兜底，终态 succeeded/failed/cancelled；只能取消 queued，running 跑完。[cite:132][cite:133]
- **恢复**：下载失败沿原 provider_job 续试；重启后不可接续的图像/音频/文本/渲染标失败而不重复扣费，可恢复视频按 checkpoint/job 接续，渲染临时文件清理。[cite:135]
- **数据与缓存**：project.json、剧本、时间线、媒体、versions 与 `.arcreel_artifacts.json` 构成项目；Manifest 以生成依据判 current/stale/missing/blocked，stale 仍可预览/导出但不自动付费重做。版本原子替换，缩略图按 mtime+size 换键，项目回收站 30 天。[cite:134][cite:136]
- **UI**：侧栏｜画布｜Agent，设置主从详情+统一 SaveBar，生成前 saveAndGenerate；内容、资产、样片和批量有审核闸门。[cite:132]
- **依赖与风险**：默认 Docker+SQLite，生产可 PostgreSQL，云模型/自定义 ComfyUI 的硬件取决于实际模型。AGPL 网络开源、NOTICE、商标和随包 GPL FFmpeg须审查；示例 Compose 的 unconfined+NET_ADMIN 不采用。[cite:137]
- **借鉴 / 不采纳**：借鉴 artifact identity/currency、重启不盲交、编辑单元和审核闸门；不整体移植 Claude SDK/React、单可信操作员和高权限部署。


## 4. Marguerite 当前能力与缺口基线

### 4.1 已有实现不是空白

| 领域 | 当前源码事实 | 判定 |
|---|---|---|
| 生图 | `image_generate` 调 OpenAI 兼容 `/images/generations`，支持 b64/URL、下载落盘、产物登记、路径与参数白名单。[cite:1] | 已具备；真实供应商可用性未验证 |
| 图生图 | `nano-banana-pro` 脚本接受 `--input-image`，但 SKILL 入口没有把它暴露成统一 `with:` 参数，Rust `image_generate` 也没有编辑/掩码模型。[cite:2] | 需接线，不能等同精细修图 |
| 视频生成 | Rust 支持同步结果和任务 ID 的提交→轮询→下载；Python `seedance-2-prompt` 另有 OpenRouter、Volcengine、BytePlus 三路、终态、回执和同任务轮询重试。[cite:3] | 已具备；未做真实云任务验收 |
| 视频剪辑 | `media` 使用真实 ffmpeg；`media_edit` 有项目、素材、计划、段表、版本、内容寻址分段缓存、段级重渲、回退即新版本。[cite:4] | 已具备，是最应复用的底座 |
| 剪辑界面 | 聊天内 `MediaEditPanel` 展示时间线、段、版本、渲染耗时、SHA、预览与回退；`media.edit.state/rollback` 与后端项目文件同源。[cite:5] | 已具备，但尚非多轨创作工作台 |
| 配音与音乐 | Rust 有 ASR/TTS 和 Windows SAPI；Python 有 ElevenLabs TTS、配音、音乐、歌曲、音色搜索与产物落盘。[cite:6] | 已具备；供应商配置与音质未验证 |
| 语音克隆 | `voice_clone` 调 ElevenLabs `/v1/voices/add`，前置强制 `consent_metadata`；技能还限制公众人物与未授权素材。[cite:7] | 已具备；声音授权和云端调用未实测 |
| 短剧链路 | `meta-short-drama` 已有需求提取、剧本、免费审查、二次确认、角色参考图、逐镜图/视频、片头片尾、字幕、合成与交付审计。[cite:8] | 已具备特定 1–10 镜、9:16 模板，不是通用项目模型 |
| 执行与恢复 | Meta DAG 调度器支持并行、失败取消兄弟任务、替代步骤、暂停、持久 run/step、失败恢复；付费步骤有 `safe_no_submit / maybe_accepted / receipt` 三态和防重放。[cite:9] | 已具备，不能直接丢弃重写 |
| Blender | `blender` 工具支持二进制发现、无头 bpy、渲染、工作区路径收口、超时和产物非空校验；同日独立实测中，便携 Blender 直接导出 GLB 成功，但仓库 `asset_pipeline.py` 因调用不存在的 operator 失败，且该次 Python 异常进程仍返回 exit 0。[cite:10][cite:11] | 已具备执行桥；仓库资产管线有已定位缺陷，不等于文本/图片生成 3D |
| 生成式 3D | 同日实测盘点未发现 text/image-to-3D provider、模型或权重；已有证据只覆盖程序化 Blender 与 GLB 消费链。[cite:11] | 缺失，需接真实生成引擎；不能标成已生成 3D |
| 资产中心 | Artifacts 聚合已登记产物并回查 `present`；Workbench 有集合列表、预览与会话作用域标签页。[cite:12] | 已具备文件目录，缺媒体血缘、资产版本与授权语义 |

### 4.2 当前最关键的真实缺口

1. **统一创作对象缺失**：短剧 YAML、`media_edit` 项目、Artifacts 和 Meta Run 各自成立，但 Wish / Script / Storyboard / Shot / Asset / Task / Film 没有共享投影。
2. **长任务与外部任务身份未统一**：Rust 视频轮询、Python 付费回执、Meta Run 和 ffmpeg 项目都持久化一部分事实，尚未形成可跨重启对账的一种外部任务合同。
3. **精细图像编辑不足**：没有通用 mask、点/框坐标、非破坏式图层和扩图合同；单张图生图脚本不能替代这些能力。
4. **生成式 3D 未接线**：只有 Blender 执行桥和计划型能力包，没有图片/文本到白模、纹理、GLB 的真实生成链。
5. **主操作路径未贯通**：用户能在对话里触发多个能力，却看不到同一愿望从剧本到成片的阶段、版本、失败和下一步。

## 5. 豆包/火山引擎与 Codex 技能适配证据

### 5.1 Seedream：图像能力比当前 Marguerite 更完整

官方 API 与 SDK 证实：文生图、单图/多图生图、同步或流式返回（视模型）、`layer_decomposition` 图层拆分，以及 `<point>` / `<bbox>` 归一化坐标交互编辑。图层拆分返回底图和最多 16 张透明 PNG 图层，可用于二次编辑；它不是已验证的任意图片一键精确去背算法。[cite:20][cite:21]

图像 URL 与视频 URL 一样只有 24 小时有效期，必须立即下载或转存；官方也提供 TOS 数据订阅路径。[cite:22] 因此 Marguerite 不应把 provider URL 当资产，而应保存字节、内容哈希、MIME、尺寸、来源与生成回执。

### 5.2 Seedance：异步任务合同必须完整实现

官方合同为 `POST /contents/generations/tasks` 创建，`GET /contents/generations/tasks/{id}` 查询，列表可按状态、模型和多个 task ID 过滤。[cite:23][cite:24] 终态包括 `succeeded / failed / cancelled / expired`，另有 `queued / running`。`callback_url` 可推送状态，成功/失败回调在 5 秒未收到成功响应时重试三次；任务执行超时可设 3600–259200 秒，默认 172800 秒。[cite:23]

取消语义不能写错：`DELETE` 只能取消 `queued`；`running` 不可取消；对 `succeeded / failed / expired` 的 `DELETE` 是删除任务记录，不是撤销生成。[cite:25] 任务只保留最近 7 天，视频和尾帧 URL 仅 24 小时。[cite:24]

官方 Python SDK `Tasks.create/get/list/delete` 与异步版本真实存在，图像接口包含参考图、流式与图层拆分。[cite:26] 但 SDK 默认 `max_retries=1`，对 408/409/429/5xx 与连接/超时统一退避重试；同时提供 `post_without_retry`。[cite:27] **付费提交不能直接走默认重试**：Marguerite 应让提交不重试，轮询/下载才有界重试；失去响应时进入 `unknown_remote_acceptance`，先对账而不是再扣一次费。

### 5.3 火山引擎商业与数据边界

调研日现行页面标注 **2026-09-23 生效**的豆包大模型服务协议给出中国大陆地区普通使用许可，并说明平台不主张模型生成内容所有权；输入与输出仍可能包含第三方或平台权利，生成内容也可能与其他用户相似，不能据此承诺独占或不侵权。[cite:28] 2026-04-24 生效的平台专用条款另含商业使用需事先书面许可及地域限制，实际商用必须按订购协议复核，不能用 SDK 的 Apache-2.0 代替模型服务授权。[cite:29]

输入的文字、图片、声音和视频由调用方负责来源合法性；平台可进行自动过滤审核。付费 API 不应与「体验服务仅限体验、不可商用」的规则混用。Marguerite 的审批卡必须列出将上传的资产、供应商、模型和用途，不能只写一句「将调用 AI」。

### 5.4 Codex 官方 imagegen：可借鉴资产纪律，不搬 Codex 运行假设

OpenAI Codex 固定源码包含内置 `image_gen` 优先、显式 CLI 回退、`generate/edit/generate-batch` 三子命令；CLI 的 edit 真实调用 `images.edit` 并支持输入图和 PNG mask。[cite:30] 可复用的做法是：输入图区分 reference/edit target/compositing、编辑明确 invariants、项目资产非破坏式命名、生成后复制进工作区、透明输出保留 alpha、不同资产不用 `n` 代替独立提示词。

不能照搬的是 Codex 内置工具与 `$CODEX_HOME` 假设；Marguerite 需要自己的 provider 适配和产物台账。CLI 批量路径默认并发 5、瞬时错误最多三次，也不能直接成为付费提交默认策略。

### 5.5 BFL 官方技能：好的轮询与 Webhook，仍有反例

BFL 技能文档和示例客户端给出 `polling_url`、`Pending/Ready/Error`、指数退避与抖动、10 分钟临时 URL、并发信号量、HMAC-SHA256 Webhook、重复投递幂等键和 Webhook 失败后回退轮询。[cite:31][cite:32]

可借鉴「短时效资产立即下载」「Webhook 只快速收件，下载与入库后置」「重复事件不重复处理」。但示例 `_request_with_retry` 同时包裹 POST，不能直接复制到付费提交。BFL 服务条款允许个人或商业使用输出但附限制，同时要求输入权利并授予平台广泛的内容处理许可；素材上传与商用仍须单独审查。[cite:33]

### 5.6 现成 Seedance MCP 的裁决

`superproxy/seedance-mcp-server` 的源码确有图像生成/编辑、视频提交/查询/列表/同步等待和 CLI 辅助下载，但截至调研时无正式 release、无 GitHub star，仓库元数据也未声明 license，尚不满足成品筛选门槛。[cite:34] 其 `cancel_video_task` 先 POST `/cancel` 再回退 `DELETE`，容易把「取消」与「删除记录」混成一个成功结果；原始上游错误文本也直接返回。结论：**不建议直接作为 Marguerite 内置 MCP**，只把异步方法拆分作为参考，官方 SDK 仍需外层安全合同。

## 6. 对标差距分析

### 6.1 公开参照的事实边界

LibTV 官方更新页可证实：剧本原创/改编与局部对比、导演拆镜和提示词、手动模式先审计划、可复用角色卡与音色、智能剪辑、画布节点，以及 3D-BOX 的场景/动作/机位/多镜预演；Blender 插件公开的是白模画面或视频回传。它们不证明其内部队列、对象模型或通用 3D 建模导出能力。[cite:140]

小云雀产品说明公开了一句话进入创意、脚本、素材补全与剪辑包装的路径。[cite:142] 官方教程进一步证实：创作画布是左侧画布、右侧 Agent，节点连线表达引用关系，`@` 可引用项目资产，多会话与多生成任务可并行；剧本助手有故事设定→分集大纲→剧本正文三阶段和历史版本查看/回退；重制转绘有资产库、分集脚本、失败分集重试、原片/白模/转绘/对比视图；3D 导演台有站位、姿势、动作、机位、时间轴和截图/录像回画布。[cite:141][cite:143][cite:144][cite:145] 智能预演公开的是先统一规划整组分镜图、再把关键帧插入片段，不是已证实的视频质量 SLA。[cite:146] 两者的内部排队、幂等、缓存、断点恢复与数据模型均**未获取到公开资料**。

### 6.2 Marguerite 缺的是能力还是界面

| 阶段 | Marguerite 已有证据 | 距公开参照的差距 | 缺口性质 |
|---|---|---|---|
| 愿望与需求收敛 | 对话入口、Meta 需求提取与脚本后审核已存在。[cite:8] | 没有持久 Wish、约束来源、默认值依据和跨阶段修订历史；用户看不到同一愿望的主线 | **对象模型 + 界面**；不是缺聊天能力 |
| 剧本 | 特定短剧模板可生成 1–10 镜剧本，修改后需二次批准。[cite:8] | 缺通用的故事设定→分集大纲→正文、局部改写、版本比较/回退和分集实体 | **通用模型与界面均缺**；生成能力可复用，不能重写一套 LLM 调用 |
| 分镜与镜头 | 短剧 YAML 有逐镜描述、角色参考图和逐镜图/视频步骤。[cite:8] | 缺稳定 shot ID 上的独立状态、分镜版本对比、整组预演、逐镜重拍和跨镜依赖视图 | **编排投影 + 界面**；逐镜生成已有局部能力 |
| 资产生产与资产库 | 有图像/视频/音频工具、Artifacts 台账和 Workbench 集合预览。[cite:1][cite:3][cite:6][cite:12] | 缺角色/场景/道具/声音/3D 类型、来源边、输入指纹、版本、授权、current/stale/missing；临时 provider URL 不能直接当资产 | **统一资产合同缺失**，不是单纯缺画廊 |
| 工作流接线 | Meta DAG 有依赖、并行、替代步骤、暂停和恢复。[cite:9] | 缺用户可见的 typed graph、端口校验、引用关系、节点模板和从失败节点安全重放；普通用户不应直接写 DAG YAML | **主要是界面与适配层**，底层调度可复用 |
| 合成与剪辑 | `media_edit` 有段计划、内容寻址分段缓存、段级重渲、字幕/配乐输入、版本回退。[cite:4] | 缺多轨画面/音频/字幕/效果时间线、精确关键帧、整组镜头预演对比和跨轨编辑合同 | **编辑能力 + 界面都缺**；段缓存必须保留 |
| 成片与导出 | ffmpeg 真渲染、MP4 落盘、产物登记和剪辑版本链存在。[cite:4][cite:5] | 缺冻结导出快照、统一预设、可恢复导出、半成品提交纪律、内容/技术质量门和分发清单 | **任务合同 + 界面**；不是重写 ffmpeg |
| 白模复刻与 3D 预演 | Blender 无头执行桥和 GLB 消费链存在；生成式 3D 未接线，仓库资产管线还有已实测缺陷。[cite:10][cite:11] | 缺文本/图片到 3D、场景图、站位/动作/机位/关键帧、白模参考回传和原片对比 | **核心能力与界面均缺**，应排后置独立工作包 |
| 失败恢复与对账 | Meta Run/Step、付费三态和防重放已存在；Seedance 技能可轮询原任务。[cite:3][cite:9] | Rust/Python/媒体项目的外部任务身份、回执、轮询游标、unknown 状态和恢复策略尚未统一 | **跨引擎合同缺口**，不是再做一个队列 |

### 6.3 结构复用裁决

**可以直接照搬结构，不照搬代码。** ComfyUI 的 typed graph 与输入签名缓存、InvokeAI 的项目 revision/幂等回执/模型感知参数门控、MoneyPrinterTurbo 的稳定 scene ID 与 revision 指纹、OpenShot 的冻结导出快照和 `.partial` 原子提交、OpenCreator 的 ProviderRequest 血缘与 unknown 人工裁决、ArcReel 的 artifact manifest/current-stale 判定与按可恢复性分流，分别对应 Marguerite 的真实缺口。[cite:43][cite:51][cite:63][cite:73][cite:124][cite:134]

**必须改造后才能进入现有架构。** 节点图只作为高级视图，普通用户看到的是愿望、剧本、分镜、镜头和成片；底层仍由 Meta DAG 执行。所有付费节点都要接到已有 `replay_safety`，不能因外部引擎有 retry 就绕过。资产仍以工作区字节和 Artifacts 为落点，另加媒体投影，不另建只存 URL 的“云资产”。ComfyUI、OpenShot、ArcReel 的 GPL/AGPL 代码不能因结构合适就直接复制进闭源或许可不兼容的发行物；只独立实现机制，先做法律审查。

**明确避开的坑。** 内存队列重启即丢、把重启中断一律取消当恢复、普通任务与项目任务双模型、无限保留 revision/artifact、用计数器文件名代替内容身份、把任意 Python 自定义节点当可信插件、把付费 POST 包进通用重试、把运行中取消与删除记录混为一谈、无差别启动清缓存，以及 ArcReel 示例部署中的 `NET_ADMIN`/`seccomp/apparmor:unconfined` 权限组合。[cite:43][cite:50][cite:61][cite:64][cite:72][cite:137]

### 6.4 后续实现的依赖顺序

1. **先统一合同**：Wish/Asset/Task/Film 投影、稳定 shot ID、provider request/receipt、unknown 对账、内容哈希与版本链。
2. **再贯通普通主路径**：愿望→剧本→分镜→逐镜资产→段级合成→导出；高级 typed graph 与多轨编辑复用同一对象，不另造任务体系。
3. **补精细能力**：Seedream 坐标/框选编辑、蒙版与非破坏图层、音频质量门、整组预演与分镜对比。
4. **最后接生成式 3D 与白模复刻**：先修已实测的 Blender 资产管线失败，再接生成引擎、场景/动作/机位模型和参考回传；不能把这一阶段提前包装成现有能力。

## 7. 风险与采用边界汇总

| 风险 | 适用对象 | 必须采取的措施 |
|---|---|---|
| 提权与任意代码 | 自定义 Comfy/Invoke 节点、Blender 脚本、OpenCreator/ArcReel 集成 | 默认禁用任意第三方节点；独立进程、工作区路径白名单、无 shell 拼参、网络/文件/进程权限分项审批；不复制示例的 `NET_ADMIN` 与关闭 seccomp/AppArmor |
| 隐性上传素材 | 所有云图像/视频/音频、外部 MCP、库存素材搜索 | 审批卡列出文件哈希、供应商、模型、用途和会出网的字段；默认不上传整个工作区；日志与回执脱敏 |
| 重复扣费 | SDK 默认重试、崩溃恢复、用户连续点击、批量分镜 | 提交前持久化 request key；提交不自动重试；unknown 先查原任务；按钮防重不是唯一幂等机制；人工确认“可能重复”才允许新提交 |
| 资产失效与半成品 | 24 小时 URL、下载中断、进程崩溃、渲染取消 | 先下载到临时文件，校验 MIME/字节/尺寸/时长/哈希后原子改名；`.partial` 永不登记为成片；恢复时按 provider 能力分流 |
| 许可证与商用 | GPL/AGPL 项目、模型权重、字体/音乐/库存素材、云 API | 代码许可、模型许可、素材许可、服务合同四本账分开；不将“输出可商用”推断为“输入/字体/模型均可商用” |
| 多用户与并发 | 云配额、同一项目多窗口、多 GPU/本地 worker | Marguerite 回环单用户不等于任务可无序并发；按 workspace/project/provider 做租约和配额，乐观锁 revision，禁止把单机内存锁当跨进程互斥 |


## 8. 证据缺口与未验证事项

- 十个开源项目未在本机安装运行；正式 release、用户采用与源码链路用于成品判定，不用于宣称当前 commit 无运行缺陷。
- 所有云模型生成质量、价格、配额、延迟、并发上限和实际商用授权均未通过真实账户验证。
- 第三方模型、字体、节点、权重和素材的许可证没有因宿主项目代码许可而自动覆盖；商用前必须逐项建账。
- LibTV 与小云雀闭源内部架构、数据模型、缓存、任务恢复和 SLA 未获取到公开资料，不作推断。
- 本报告没有修改 Marguerite 产品代码，也没有运行产品编译/测试门禁；结论仅用于后续设计。

## Sources

### Marguerite 本地证据

- [cite:1] [image_gen.rs](../../../core/src/tools/image_gen.rs#L117-L340)：OpenAI 兼容生图、b64/URL、下载落盘与产物登记。
- [cite:2] [nano-banana-pro/SKILL.md](../../../pyengine/src/opensquilla/skills/bundled/nano-banana-pro/SKILL.md#L42-L120)；[generate_image.py](../../../pyengine/src/opensquilla/skills/bundled/nano-banana-pro/scripts/generate_image.py)：输入图编辑与付费防重放边界。
- [cite:3] [video_gen.rs](../../../core/src/tools/video_gen.rs#L479-L596)；[seedance-2-prompt/generate_video.py](../../../pyengine/src/opensquilla/skills/bundled/seedance-2-prompt/scripts/generate_video.py)：提交、同任务轮询、下载与回执。
- [cite:4] [media_edit.rs](../../../core/src/tools/media_edit.rs#L1-L330)；[media.rs](../../../core/src/tools/media.rs)：真实 ffmpeg、项目/段/版本/缓存与回退。
- [cite:5] [MediaEditPanel.vue](../../../webui/src/features/media-edit/MediaEditPanel.vue#L1-L220)；[useMediaEditProject.ts](../../../webui/src/features/media-edit/useMediaEditProject.ts#L1-L125)；[gateway/media_edit.rs](../../../core/src/gateway/media_edit.rs#L1-L100)。
- [cite:6] [audio.rs](../../../core/src/tools/audio.rs#L1-L690)；[media.py](../../../pyengine/src/opensquilla/tools/builtin/media.py#L1450-L2240)：ASR/TTS、配音、音乐、歌曲与产物。
- [cite:7] [media.py voice_clone](../../../pyengine/src/opensquilla/tools/builtin/media.py#L1182-L1515)；[voice-clone-lab/SKILL.md](../../../pyengine/src/opensquilla/skills/bundled/voice-clone-lab/SKILL.md#L24-L108)。
- [cite:8] [meta-short-drama/SKILL.md](../../../pyengine/src/opensquilla/skills/bundled/meta-short-drama/SKILL.md#L1-L140)：短剧剧本、审核、逐镜资产、合成和交付合同。
- [cite:9] [meta/scheduler.py](../../../pyengine/src/opensquilla/skills/meta/scheduler.py#L480-L525)；[meta/replay_safety.py](../../../pyengine/src/opensquilla/skills/meta/replay_safety.py#L1-L180)：DAG、失败处理、付费三态与防重放。
- [cite:10] [blender.rs](../../../core/src/tools/blender.rs#L1-L100)：二进制发现、无 shell 拼参、路径、超时与产物校验。
- [cite:11] [2026-11-07 生成能力实测盘点](../../audit/2026-11-07-generation-capability-inventory.md)；[blender/asset_pipeline.py](../../../blender/asset_pipeline.py)：本机媒体/3D 实测与已定位资产管线缺陷。
- [cite:12] [ArtifactsView.vue](../../../webui/src/views/ArtifactsView.vue#L56-L148)；[ArtifactCollectionPanel.vue](../../../webui/src/components/workbench/ArtifactCollectionPanel.vue#L1-L77)；[workbench/types.ts](../../../webui/src/workbench/types.ts)：产物台账、集合预览与会话作用域。

### 云服务、官方技能与 MCP

- [cite:20] [火山方舟图片生成 API](https://docs.volcengine.com/docs/82379/1541523)：文/图生图、模型差异、图层拆分与坐标/框选编辑。
- [cite:21] [火山方舟图片生成教程](https://docs.volcengine.com/docs/82379/1824121)：模型使用与保存边界。
- [cite:22] [图片 URL 与 TOS 数据订阅说明](https://docs.volcengine.com/docs/82379/1541523)；[TOS 数据订阅](https://www.volcengine.com/docs/6349/2280949?lang=zh)。
- [cite:23] [创建视频生成任务 API](https://www.volcengine.com/docs/82379/1520757?lang=zh)：提交、callback、终态与 execution_expires_after。
- [cite:24] [查询视频生成任务](https://www.volcengine.com/docs/82379/1521309?lang=zh)；[查询任务列表](https://www.volcengine.com/docs/82379/1521675?lang=zh)：7 天记录、24 小时 URL 与过滤。
- [cite:25] [取消或删除视频生成任务](https://docs.volcengine.com/docs/82379/1521720?lang=zh)：queued 才能取消，running 不可取消，结束态 DELETE 是删除记录。
- [cite:26] Volcengine SDK 固定 `8be5c6f6c579654fd1fb8ab64b96c0881fb0249c`：[tasks.py](https://github.com/volcengine/volcengine-python-sdk/blob/8be5c6f6c579654fd1fb8ab64b96c0881fb0249c/volcenginesdkarkruntime/resources/content_generation/tasks.py)；[images.py](https://github.com/volcengine/volcengine-python-sdk/blob/8be5c6f6c579654fd1fb8ab64b96c0881fb0249c/volcenginesdkarkruntime/resources/images/images.py)。
- [cite:27] Volcengine SDK [_client.py](https://github.com/volcengine/volcengine-python-sdk/blob/8be5c6f6c579654fd1fb8ab64b96c0881fb0249c/volcenginesdkarkruntime/_client.py)；[_base_client.py](https://github.com/volcengine/volcengine-python-sdk/blob/8be5c6f6c579654fd1fb8ab64b96c0881fb0249c/volcenginesdkarkruntime/_base_client.py)：默认重试与 `post_without_retry`。
- [cite:28] [豆包大模型服务协议](https://docs.volcengine.com/docs/ark/doubao-model-service-agreement?lang=zh)：页面标注 2026-09-23 生效，数据、审核、输出权属与相似输出。
- [cite:29] [火山方舟大模型服务平台专用条款](https://www.volcengine.com/docs/82379/1104498)：页面标注 2026-04-24 生效，地域、商业使用与数据处理条款。
- [cite:30] OpenAI Codex 固定 `c4f0e09912fd4c1173258ccd17e33284a876e826`：[imagegen/SKILL.md](https://github.com/openai/codex/blob/c4f0e09912fd4c1173258ccd17e33284a876e826/codex-rs/skills/src/assets/samples/imagegen/SKILL.md)；[scripts/image_gen.py](https://github.com/openai/codex/blob/c4f0e09912fd4c1173258ccd17e33284a876e826/codex-rs/skills/src/assets/samples/imagegen/scripts/image_gen.py)。
- [cite:31] BFL skills 固定 `8907d515b0ac270a988ec7a239add81ee13d6cba`：[polling-patterns.md](https://github.com/black-forest-labs/skills/blob/8907d515b0ac270a988ec7a239add81ee13d6cba/skills/bfl-api/references/polling-patterns.md)；[rate-limiting.md](https://github.com/black-forest-labs/skills/blob/8907d515b0ac270a988ec7a239add81ee13d6cba/skills/bfl-api/references/rate-limiting.md)。
- [cite:32] BFL [python-client.py](https://github.com/black-forest-labs/skills/blob/8907d515b0ac270a988ec7a239add81ee13d6cba/skills/bfl-api/references/code-examples/python-client.py)；[webhook-integration.md](https://github.com/black-forest-labs/skills/blob/8907d515b0ac270a988ec7a239add81ee13d6cba/skills/bfl-api/references/webhook-integration.md)。
- [cite:33] [BFL FLUX API Service Terms](https://bfl.ai/legal/flux-api-service-terms)；[EU Developer Terms](https://bfl.ai/legal/eu-developer-terms-of-service)；[Website and FLUX Terms](https://bfl.ai/legal/terms-of-service)。
- [cite:34] [superproxy/seedance-mcp-server](https://github.com/superproxy/seedance-mcp-server)；固定 `7a1333f7a8e5f5d5d5487143f587075575823762` 的 [seedance_mcp_server.py](https://github.com/superproxy/seedance-mcp-server/blob/7a1333f7a8e5f5d5d5487143f587075575823762/seedance_mcp_server.py)。

### ComfyUI 与 InvokeAI

- [cite:40] [ComfyUI 固定 commit](https://github.com/Comfy-Org/ComfyUI/commit/1332fabfcc507aa7c548cd5152071ed494c207e8)；[v0.44.0](https://github.com/Comfy-Org/ComfyUI/releases/tag/v0.44.0)；[GPL LICENSE](https://github.com/Comfy-Org/ComfyUI/blob/1332fabfcc507aa7c548cd5152071ed494c207e8/LICENSE)。
- [cite:41] ComfyUI [server.py L1164-L1280](https://github.com/Comfy-Org/ComfyUI/blob/1332fabfcc507aa7c548cd5152071ed494c207e8/server.py#L1164-L1280)；[main.py L337-L394](https://github.com/Comfy-Org/ComfyUI/blob/1332fabfcc507aa7c548cd5152071ed494c207e8/main.py#L337-L394)；[execution.py L694-L832](https://github.com/Comfy-Org/ComfyUI/blob/1332fabfcc507aa7c548cd5152071ed494c207e8/execution.py#L694-L832)。
- [cite:42] ComfyUI [frontend_management.py L217-L256](https://github.com/Comfy-Org/ComfyUI/blob/1332fabfcc507aa7c548cd5152071ed494c207e8/app/frontend_management.py#L217-L256)；[requirements.txt](https://github.com/Comfy-Org/ComfyUI/blob/1332fabfcc507aa7c548cd5152071ed494c207e8/requirements.txt)；[default_workflow.json](https://github.com/Comfy-Org/ComfyUI/blob/1332fabfcc507aa7c548cd5152071ed494c207e8/default_workflow.json)。
- [cite:43] ComfyUI [caching.py L83-L220](https://github.com/Comfy-Org/ComfyUI/blob/1332fabfcc507aa7c548cd5152071ed494c207e8/comfy_execution/caching.py#L83-L220)；[cli_args.py L141-L144](https://github.com/Comfy-Org/ComfyUI/blob/1332fabfcc507aa7c548cd5152071ed494c207e8/comfy/cli_args.py#L141-L144)。
- [cite:44] ComfyUI [nodes.py L417-L455](https://github.com/Comfy-Org/ComfyUI/blob/1332fabfcc507aa7c548cd5152071ed494c207e8/nodes.py#L417-L455)、[L1110-L1150](https://github.com/Comfy-Org/ComfyUI/blob/1332fabfcc507aa7c548cd5152071ed494c207e8/nodes.py#L1110-L1150)、[L1606-L1728](https://github.com/Comfy-Org/ComfyUI/blob/1332fabfcc507aa7c548cd5152071ed494c207e8/nodes.py#L1606-L1728)；[nodes_bg_removal.py](https://github.com/Comfy-Org/ComfyUI/blob/1332fabfcc507aa7c548cd5152071ed494c207e8/comfy_extras/nodes_bg_removal.py)。
- [cite:45] ComfyUI [folder_paths.py](https://github.com/Comfy-Org/ComfyUI/blob/1332fabfcc507aa7c548cd5152071ed494c207e8/folder_paths.py)；[user_manager.py L364-L411](https://github.com/Comfy-Org/ComfyUI/blob/1332fabfcc507aa7c548cd5152071ed494c207e8/app/user_manager.py#L364-L411)；[assets/models.py](https://github.com/Comfy-Org/ComfyUI/blob/1332fabfcc507aa7c548cd5152071ed494c207e8/app/assets/database/models.py)。
- [cite:46] ComfyUI [README L41-L69](https://github.com/Comfy-Org/ComfyUI/blob/1332fabfcc507aa7c548cd5152071ed494c207e8/README.md#L41-L69)、[L146-L197](https://github.com/Comfy-Org/ComfyUI/blob/1332fabfcc507aa7c548cd5152071ed494c207e8/README.md#L146-L197)；[nodes_openai.py L137-L169](https://github.com/Comfy-Org/ComfyUI/blob/1332fabfcc507aa7c548cd5152071ed494c207e8/comfy_api_nodes/nodes_openai.py#L137-L169)。
- [cite:50] InvokeAI [session_queue_common.py L216-L355](https://github.com/invoke-ai/InvokeAI/blob/58d090b9fe1ba4eb70de97ffda6a4c1dd04578cc/invokeai/app/services/session_queue/session_queue_common.py#L216-L355)；[session_queue_default.py L145-L172](https://github.com/invoke-ai/InvokeAI/blob/58d090b9fe1ba4eb70de97ffda6a4c1dd04578cc/invokeai/app/services/session_queue/session_queue_default.py#L145-L172)、[L1179-L1260](https://github.com/invoke-ai/InvokeAI/blob/58d090b9fe1ba4eb70de97ffda6a4c1dd04578cc/invokeai/app/services/session_queue/session_queue_default.py#L1179-L1260)。
- [cite:51] InvokeAI [projects.py](https://github.com/invoke-ai/InvokeAI/blob/58d090b9fe1ba4eb70de97ffda6a4c1dd04578cc/invokeai/app/services/shared/database/schema/projects.py)；[workflows.py](https://github.com/invoke-ai/InvokeAI/blob/58d090b9fe1ba4eb70de97ffda6a4c1dd04578cc/invokeai/app/services/shared/database/schema/workflows.py)；[session_queue.py](https://github.com/invoke-ai/InvokeAI/blob/58d090b9fe1ba4eb70de97ffda6a4c1dd04578cc/invokeai/app/services/shared/database/schema/session_queue.py)。
- [cite:52] InvokeAI [session_processor_default.py L451-L600](https://github.com/invoke-ai/InvokeAI/blob/58d090b9fe1ba4eb70de97ffda6a4c1dd04578cc/invokeai/app/services/session_processor/session_processor_default.py#L451-L600)；[sockets.py L1000-L1073](https://github.com/invoke-ai/InvokeAI/blob/58d090b9fe1ba4eb70de97ffda6a4c1dd04578cc/invokeai/app/api/sockets.py#L1000-L1073)。
- [cite:53] InvokeAI [denoise_latents.py L145-L177](https://github.com/invoke-ai/InvokeAI/blob/58d090b9fe1ba4eb70de97ffda6a4c1dd04578cc/invokeai/app/invocations/sd/denoise_latents.py#L145-L177)；[ip_adapter.py L73-L105](https://github.com/invoke-ai/InvokeAI/blob/58d090b9fe1ba4eb70de97ffda6a4c1dd04578cc/invokeai/app/invocations/sd/ip_adapter.py#L73-L105)；[krea2_style_reference.py](https://github.com/invoke-ai/InvokeAI/blob/58d090b9fe1ba4eb70de97ffda6a4c1dd04578cc/invokeai/app/invocations/krea2/krea2_style_reference.py)；[community-nodes.mdx](https://github.com/invoke-ai/InvokeAI/blob/58d090b9fe1ba4eb70de97ffda6a4c1dd04578cc/docs/src/content/docs/Users%20Guide/08.Workflows/community-nodes.mdx)。
- [cite:54] InvokeAI [Generate 指南](https://github.com/invoke-ai/InvokeAI/blob/58d090b9fe1ba4eb70de97ffda6a4c1dd04578cc/docs/src/content/docs/Users%20Guide/04.Image%20Generation/01.introduction.mdx)；[Workbench](https://github.com/invoke-ai/InvokeAI/blob/58d090b9fe1ba4eb70de97ffda6a4c1dd04578cc/docs/src/content/docs/Users%20Guide/01.Workbench/01.introduction.mdx)；[Projects](https://github.com/invoke-ai/InvokeAI/blob/58d090b9fe1ba4eb70de97ffda6a4c1dd04578cc/docs/src/content/docs/Users%20Guide/02.Projects/introduction.mdx)；[Intermediates](https://github.com/invoke-ai/InvokeAI/blob/58d090b9fe1ba4eb70de97ffda6a4c1dd04578cc/docs/src/content/docs/Users%20Guide/04.Image%20Generation/intermediates.mdx)。
- [cite:55] InvokeAI [invocation_cache_memory.py](https://github.com/invoke-ai/InvokeAI/blob/58d090b9fe1ba4eb70de97ffda6a4c1dd04578cc/invokeai/app/services/invocation_cache/invocation_cache_memory.py)；[model_load_default.py L249-L267](https://github.com/invoke-ai/InvokeAI/blob/58d090b9fe1ba4eb70de97ffda6a4c1dd04578cc/invokeai/app/services/model_load/model_load_default.py#L249-L267)；[names_default.py](https://github.com/invoke-ai/InvokeAI/blob/58d090b9fe1ba4eb70de97ffda6a4c1dd04578cc/invokeai/app/services/names/names_default.py)。
- [cite:56] InvokeAI [硬件要求](https://github.com/invoke-ai/InvokeAI/blob/58d090b9fe1ba4eb70de97ffda6a4c1dd04578cc/docs/src/content/docs/start-here/system-requirements.mdx)；[webv2 package.json](https://github.com/invoke-ai/InvokeAI/blob/58d090b9fe1ba4eb70de97ffda6a4c1dd04578cc/invokeai/frontend/webv2/package.json)；[external_image_generation.py](https://github.com/invoke-ai/InvokeAI/blob/58d090b9fe1ba4eb70de97ffda6a4c1dd04578cc/invokeai/app/invocations/external_image_generation.py)；[Apache LICENSE](https://github.com/invoke-ai/InvokeAI/blob/58d090b9fe1ba4eb70de97ffda6a4c1dd04578cc/LICENSE)；[v6.14.4](https://github.com/invoke-ai/InvokeAI/releases/tag/v6.14.4)。

### 视频与音频

- [cite:60] [MoneyPrinterTurbo 固定 commit](https://github.com/harry0703/MoneyPrinterTurbo/commit/8b0206be2c7977e3bc3cf25ff99a2adc3c9c65f9)；[v1.3.10](https://github.com/harry0703/MoneyPrinterTurbo/releases/tag/v1.3.10)；[MIT LICENSE](https://github.com/harry0703/MoneyPrinterTurbo/blob/8b0206be2c7977e3bc3cf25ff99a2adc3c9c65f9/LICENSE)。
- [cite:61] MoneyPrinterTurbo [video.py L235-L370](https://github.com/harry0703/MoneyPrinterTurbo/blob/8b0206be2c7977e3bc3cf25ff99a2adc3c9c65f9/app/controllers/v1/video.py#L235-L370)；[base_manager.py](https://github.com/harry0703/MoneyPrinterTurbo/blob/8b0206be2c7977e3bc3cf25ff99a2adc3c9c65f9/app/controllers/manager/base_manager.py)；[task.py L1549-L2028](https://github.com/harry0703/MoneyPrinterTurbo/blob/8b0206be2c7977e3bc3cf25ff99a2adc3c9c65f9/app/services/task.py#L1549-L2028)。
- [cite:62] MoneyPrinterTurbo [volcengine_seedance.py L393-L510](https://github.com/harry0703/MoneyPrinterTurbo/blob/8b0206be2c7977e3bc3cf25ff99a2adc3c9c65f9/app/services/volcengine_seedance.py#L393-L510)；[asgi.py](https://github.com/harry0703/MoneyPrinterTurbo/blob/8b0206be2c7977e3bc3cf25ff99a2adc3c9c65f9/app/asgi.py)。
- [cite:63] MoneyPrinterTurbo [video_project.py L246-L628](https://github.com/harry0703/MoneyPrinterTurbo/blob/8b0206be2c7977e3bc3cf25ff99a2adc3c9c65f9/app/services/video_project.py#L246-L628)；[video-projects.md](https://github.com/harry0703/MoneyPrinterTurbo/blob/8b0206be2c7977e3bc3cf25ff99a2adc3c9c65f9/docs/video-projects.md)。
- [cite:64] MoneyPrinterTurbo [material_cache.py L109-L440](https://github.com/harry0703/MoneyPrinterTurbo/blob/8b0206be2c7977e3bc3cf25ff99a2adc3c9c65f9/app/services/material_cache.py#L109-L440)；[cache_manager.py](https://github.com/harry0703/MoneyPrinterTurbo/blob/8b0206be2c7977e3bc3cf25ff99a2adc3c9c65f9/app/services/cache_manager.py)。
- [cite:65] MoneyPrinterTurbo [WebUI 分区](https://github.com/harry0703/MoneyPrinterTurbo/blob/8b0206be2c7977e3bc3cf25ff99a2adc3c9c65f9/webui/Main.py#L5832-L6045)；[任务呈现](https://github.com/harry0703/MoneyPrinterTurbo/blob/8b0206be2c7977e3bc3cf25ff99a2adc3c9c65f9/webui/Main.py#L2070-L2297)；[config.example.toml](https://github.com/harry0703/MoneyPrinterTurbo/blob/8b0206be2c7977e3bc3cf25ff99a2adc3c9c65f9/config.example.toml)。
- [cite:70] [OpenShot 固定 commit](https://github.com/OpenShot/openshot-qt/commit/eead0c71dcb323f6befa7d5935daeb1bedf95cd2)；[v4.1.1](https://github.com/OpenShot/openshot-qt/releases/tag/v4.1.1)；[COPYING](https://github.com/OpenShot/openshot-qt/blob/eead0c71dcb323f6befa7d5935daeb1bedf95cd2/COPYING)。
- [cite:71] OpenShot [_default.project](https://github.com/OpenShot/openshot-qt/blob/eead0c71dcb323f6befa7d5935daeb1bedf95cd2/src/settings/_default.project)；[project_data.py L498-L620](https://github.com/OpenShot/openshot-qt/blob/eead0c71dcb323f6befa7d5935daeb1bedf95cd2/src/classes/project_data.py#L498-L620)；[updates.py L146-L215](https://github.com/OpenShot/openshot-qt/blob/eead0c71dcb323f6befa7d5935daeb1bedf95cd2/src/classes/updates.py#L146-L215)。
- [cite:72] OpenShot [generation_queue.py L166-L328](https://github.com/OpenShot/openshot-qt/blob/eead0c71dcb323f6befa7d5935daeb1bedf95cd2/src/classes/generation_queue.py#L166-L328)；[generation_service.py L1087-L1106](https://github.com/OpenShot/openshot-qt/blob/eead0c71dcb323f6befa7d5935daeb1bedf95cd2/src/classes/generation_service.py#L1087-L1106)。
- [cite:73] OpenShot [agent/render.py L176-L217](https://github.com/OpenShot/openshot-qt/blob/eead0c71dcb323f6befa7d5935daeb1bedf95cd2/src/classes/agent/render.py#L176-L217)；[export_worker.py](https://github.com/OpenShot/openshot-qt/blob/eead0c71dcb323f6befa7d5935daeb1bedf95cd2/src/classes/agent/export_worker.py)；[export.py L1201-L1369](https://github.com/OpenShot/openshot-qt/blob/eead0c71dcb323f6befa7d5935daeb1bedf95cd2/src/windows/export.py#L1201-L1369)。
- [cite:74] OpenShot [main_window.py L819-L969](https://github.com/OpenShot/openshot-qt/blob/eead0c71dcb323f6befa7d5935daeb1bedf95cd2/src/windows/main_window.py#L819-L969)；[waveform_cache.py](https://github.com/OpenShot/openshot-qt/blob/eead0c71dcb323f6befa7d5935daeb1bedf95cd2/src/classes/waveform_cache.py)；[FFmpegWriter.cpp](https://github.com/OpenShot/libopenshot/blob/528ebb1539ddd1df8db780776fe087963def1e6b/src/FFmpegWriter.cpp)。
- [cite:75] [OpenShot AI 文档](https://github.com/OpenShot/openshot-qt/blob/eead0c71dcb323f6befa7d5935daeb1bedf95cd2/doc/ai.rst)；[ComfyUI 模板](https://github.com/OpenShot/openshot-qt/tree/eead0c71dcb323f6befa7d5935daeb1bedf95cd2/src/comfyui)。
- [cite:80] [GPT-SoVITS 固定 commit](https://github.com/RVC-Boss/GPT-SoVITS/commit/04a44eb977586645f33594b72af13a035a2056c6)；[20250606v2pro](https://github.com/RVC-Boss/GPT-SoVITS/releases/tag/20250606v2pro)；[MIT LICENSE](https://github.com/RVC-Boss/GPT-SoVITS/blob/04a44eb977586645f33594b72af13a035a2056c6/LICENSE)。
- [cite:81] GPT-SoVITS [api_v2.py L180-L216](https://github.com/RVC-Boss/GPT-SoVITS/blob/04a44eb977586645f33594b72af13a035a2056c6/api_v2.py#L180-L216)、[L417-L581](https://github.com/RVC-Boss/GPT-SoVITS/blob/04a44eb977586645f33594b72af13a035a2056c6/api_v2.py#L417-L581)。
- [cite:82] GPT-SoVITS [TTS.py L506-L559](https://github.com/RVC-Boss/GPT-SoVITS/blob/04a44eb977586645f33594b72af13a035a2056c6/GPT_SoVITS/TTS_infer_pack/TTS.py#L506-L559)、[L849-L933](https://github.com/RVC-Boss/GPT-SoVITS/blob/04a44eb977586645f33594b72af13a035a2056c6/GPT_SoVITS/TTS_infer_pack/TTS.py#L849-L933)、[L1636-L1678](https://github.com/RVC-Boss/GPT-SoVITS/blob/04a44eb977586645f33594b72af13a035a2056c6/GPT_SoVITS/TTS_infer_pack/TTS.py#L1636-L1678)。
- [cite:83] GPT-SoVITS [inference_webui_fast.py L326-L498](https://github.com/RVC-Boss/GPT-SoVITS/blob/04a44eb977586645f33594b72af13a035a2056c6/GPT_SoVITS/inference_webui_fast.py#L326-L498)；[webui.py L1856-L1983](https://github.com/RVC-Boss/GPT-SoVITS/blob/04a44eb977586645f33594b72af13a035a2056c6/webui.py#L1856-L1983)。
- [cite:84] GPT-SoVITS [subfix_webui.py L149-L235](https://github.com/RVC-Boss/GPT-SoVITS/blob/04a44eb977586645f33594b72af13a035a2056c6/tools/subfix_webui.py#L149-L235)；[inference_gui.py L272-L309](https://github.com/RVC-Boss/GPT-SoVITS/blob/04a44eb977586645f33594b72af13a035a2056c6/GPT_SoVITS/inference_gui.py#L272-L309)。
- [cite:90] [fish-speech 固定 commit](https://github.com/fishaudio/fish-speech/commit/0f8a12e8a651062fdee9c33a894bdccd3a8513f1)；[v1.5.1](https://github.com/fishaudio/fish-speech/releases/tag/v1.5.1)。
- [cite:91] fish-speech [views.py L153-L210](https://github.com/fishaudio/fish-speech/blob/0f8a12e8a651062fdee9c33a894bdccd3a8513f1/tools/server/views.py#L153-L210)；[schema.py L48-L117](https://github.com/fishaudio/fish-speech/blob/0f8a12e8a651062fdee9c33a894bdccd3a8513f1/fish_speech/utils/schema.py#L48-L117)。
- [cite:92] fish-speech [inference_engine/__init__.py L99-L225](https://github.com/fishaudio/fish-speech/blob/0f8a12e8a651062fdee9c33a894bdccd3a8513f1/fish_speech/inference_engine/__init__.py#L99-L225)；[text2semantic/inference.py L1051-L1124](https://github.com/fishaudio/fish-speech/blob/0f8a12e8a651062fdee9c33a894bdccd3a8513f1/fish_speech/models/text2semantic/inference.py#L1051-L1124)。
- [cite:93] fish-speech [reference_loader.py L23-L132](https://github.com/fishaudio/fish-speech/blob/0f8a12e8a651062fdee9c33a894bdccd3a8513f1/fish_speech/inference_engine/reference_loader.py#L23-L132)、[L191-L252](https://github.com/fishaudio/fish-speech/blob/0f8a12e8a651062fdee9c33a894bdccd3a8513f1/fish_speech/inference_engine/reference_loader.py#L191-L252)。
- [cite:94] fish-speech [App.tsx L568-L715](https://github.com/fishaudio/fish-speech/blob/0f8a12e8a651062fdee9c33a894bdccd3a8513f1/awesome_webui/src/App.tsx#L568-L715)、[L1073-L1228](https://github.com/fishaudio/fish-speech/blob/0f8a12e8a651062fdee9c33a894bdccd3a8513f1/awesome_webui/src/App.tsx#L1073-L1228)。
- [cite:95] fish-speech [LICENSE](https://github.com/fishaudio/fish-speech/blob/0f8a12e8a651062fdee9c33a894bdccd3a8513f1/LICENSE)；[硬件要求](https://github.com/fishaudio/fish-speech/blob/0f8a12e8a651062fdee9c33a894bdccd3a8513f1/docs/zh/install.md)。
- [cite:96] fish-speech [Drama 3 generate.py](https://github.com/fishaudio/fish-speech/blob/0f8a12e8a651062fdee9c33a894bdccd3a8513f1/fish_speech/models/text2semantic/fish_omni/generate.py)；[README 能力宣称](https://github.com/fishaudio/fish-speech/blob/0f8a12e8a651062fdee9c33a894bdccd3a8513f1/README.md#L84-L109)。

### 3D

- [cite:100] [3DGenStudio 固定 commit](https://github.com/visualbruno/3DGenStudio/commit/ef638769982c14704448ea37fbc804c0a411d9b4)；[v3.5.7](https://github.com/visualbruno/3DGenStudio/releases/tag/v3.5.7)。
- [cite:101] 3DGenStudio [README L91-L150](https://github.com/visualbruno/3DGenStudio/blob/ef638769982c14704448ea37fbc804c0a411d9b4/README.md#L91-L150)、[L300-L374](https://github.com/visualbruno/3DGenStudio/blob/ef638769982c14704448ea37fbc804c0a411d9b4/README.md#L300-L374)；[meshExport.js](https://github.com/visualbruno/3DGenStudio/blob/ef638769982c14704448ea37fbc804c0a411d9b4/src/utils/meshExport.js)。
- [cite:102] 3DGenStudio [server.js L2724-L2777](https://github.com/visualbruno/3DGenStudio/blob/ef638769982c14704448ea37fbc804c0a411d9b4/server.js#L2724-L2777)、[L4935-L5147](https://github.com/visualbruno/3DGenStudio/blob/ef638769982c14704448ea37fbc804c0a411d9b4/server.js#L4935-L5147)。
- [cite:103] 3DGenStudio [WorkflowJobsContext.jsx](https://github.com/visualbruno/3DGenStudio/blob/ef638769982c14704448ea37fbc804c0a411d9b4/src/context/WorkflowJobsContext.jsx)；[KanbanImageCard.jsx L400-L442](https://github.com/visualbruno/3DGenStudio/blob/ef638769982c14704448ea37fbc804c0a411d9b4/src/components/kanban/KanbanImageCard.jsx#L400-L442)。
- [cite:104] 3DGenStudio [storage.js L43-L76](https://github.com/visualbruno/3DGenStudio/blob/ef638769982c14704448ea37fbc804c0a411d9b4/storage.js#L43-L76)、[L1500-L1607](https://github.com/visualbruno/3DGenStudio/blob/ef638769982c14704448ea37fbc804c0a411d9b4/storage.js#L1500-L1607)。
- [cite:105] 3DGenStudio [gateway.js L323-L411](https://github.com/visualbruno/3DGenStudio/blob/ef638769982c14704448ea37fbc804c0a411d9b4/gateway.js#L323-L411)；[uploadQueue.js](https://github.com/visualbruno/3DGenStudio/blob/ef638769982c14704448ea37fbc804c0a411d9b4/uploadQueue.js)。
- [cite:106] 3DGenStudio [MeshGenApiOptions.jsx](https://github.com/visualbruno/3DGenStudio/blob/ef638769982c14704448ea37fbc804c0a411d9b4/src/components/kanban/MeshGenApiOptions.jsx)；[python-server/README.md](https://github.com/visualbruno/3DGenStudio/blob/ef638769982c14704448ea37fbc804c0a411d9b4/python-server/README.md)。
- [cite:107] [3DGenStudio Community LICENSE](https://github.com/visualbruno/3DGenStudio/blob/ef638769982c14704448ea37fbc804c0a411d9b4/LICENSE)。
- [cite:110] [ComfyUI-3D-Pack 固定 commit](https://github.com/MrForExample/ComfyUI-3D-Pack/commit/9e8096e50c5bcf35e1f3e34c6ae06216101f8a11)；[v0.1.6](https://github.com/MrForExample/ComfyUI-3D-Pack/releases/tag/v0.1.6)；[README L45-L145](https://github.com/MrForExample/ComfyUI-3D-Pack/blob/9e8096e50c5bcf35e1f3e34c6ae06216101f8a11/README.md#L45-L145)。
- [cite:111] ComfyUI-3D-Pack [__init__.py L50-L77](https://github.com/MrForExample/ComfyUI-3D-Pack/blob/9e8096e50c5bcf35e1f3e34c6ae06216101f8a11/__init__.py#L50-L77)；[webserver/server.py](https://github.com/MrForExample/ComfyUI-3D-Pack/blob/9e8096e50c5bcf35e1f3e34c6ae06216101f8a11/webserver/server.py)；[visualization.js](https://github.com/MrForExample/ComfyUI-3D-Pack/blob/9e8096e50c5bcf35e1f3e34c6ae06216101f8a11/web/visualization.js)。
- [cite:112] ComfyUI-3D-Pack [nodes.py L281-L415](https://github.com/MrForExample/ComfyUI-3D-Pack/blob/9e8096e50c5bcf35e1f3e34c6ae06216101f8a11/nodes.py#L281-L415)；[mesh.py L15-L62](https://github.com/MrForExample/ComfyUI-3D-Pack/blob/9e8096e50c5bcf35e1f3e34c6ae06216101f8a11/mesh_processer/mesh.py#L15-L62)、[L600-L623](https://github.com/MrForExample/ComfyUI-3D-Pack/blob/9e8096e50c5bcf35e1f3e34c6ae06216101f8a11/mesh_processer/mesh.py#L600-L623)。
- [cite:113] ComfyUI-3D-Pack [nodes.py L1510-L1558](https://github.com/MrForExample/ComfyUI-3D-Pack/blob/9e8096e50c5bcf35e1f3e34c6ae06216101f8a11/nodes.py#L1510-L1558)、[L5277-L5588](https://github.com/MrForExample/ComfyUI-3D-Pack/blob/9e8096e50c5bcf35e1f3e34c6ae06216101f8a11/nodes.py#L5277-L5588)。
- [cite:114] ComfyUI-3D-Pack [PartCrafter 与输出路径 L5592-L5997](https://github.com/MrForExample/ComfyUI-3D-Pack/blob/9e8096e50c5bcf35e1f3e34c6ae06216101f8a11/nodes.py#L5592-L5997)。
- [cite:115] ComfyUI-3D-Pack [MIT LICENSE](https://github.com/MrForExample/ComfyUI-3D-Pack/blob/9e8096e50c5bcf35e1f3e34c6ae06216101f8a11/LICENSE)；[Hunyuan3D-2 LICENSE](https://github.com/MrForExample/ComfyUI-3D-Pack/blob/9e8096e50c5bcf35e1f3e34c6ae06216101f8a11/Checkpoints/Diffusers/tencent/Hunyuan3D-2/LICENSE)。

### 多模态工作台与公开对标

- [cite:120] [OpenCreator 固定 commit](https://github.com/krillinai/OpenCreator/commit/ee78eef2344cbf6685855e72ff3814cedeffa934)；[v3.3.0](https://github.com/krillinai/OpenCreator/releases/tag/v3.3.0)；[Apache LICENSE](https://github.com/krillinai/OpenCreator/blob/ee78eef2344cbf6685855e72ff3814cedeffa934/LICENSE)。
- [cite:121] OpenCreator [README 能力矩阵 L33-L110](https://github.com/krillinai/OpenCreator/blob/ee78eef2344cbf6685855e72ff3814cedeffa934/README.md#L33-L110)。
- [cite:122] OpenCreator [protocol/creator.ts L4-L44](https://github.com/krillinai/OpenCreator/blob/ee78eef2344cbf6685855e72ff3814cedeffa934/packages/protocol/src/creator.ts#L4-L44)、[L204-L298](https://github.com/krillinai/OpenCreator/blob/ee78eef2344cbf6685855e72ff3814cedeffa934/packages/protocol/src/creator.ts#L204-L298)。
- [cite:123] OpenCreator [stage-scheduler.ts](https://github.com/krillinai/OpenCreator/blob/ee78eef2344cbf6685855e72ff3814cedeffa934/apps/daemon/src/creator/stage-scheduler.ts)；[stage-runner.ts L376-L505](https://github.com/krillinai/OpenCreator/blob/ee78eef2344cbf6685855e72ff3814cedeffa934/apps/daemon/src/creator/stage-runner.ts#L376-L505)。
- [cite:124] OpenCreator [provider-requests.ts](https://github.com/krillinai/OpenCreator/blob/ee78eef2344cbf6685855e72ff3814cedeffa934/apps/daemon/src/creator/provider-requests.ts)；[service.ts L1209-L1268](https://github.com/krillinai/OpenCreator/blob/ee78eef2344cbf6685855e72ff3814cedeffa934/apps/daemon/src/creator/service.ts#L1209-L1268)。
- [cite:125] OpenCreator [repository.ts L264-L437](https://github.com/krillinai/OpenCreator/blob/ee78eef2344cbf6685855e72ff3814cedeffa934/apps/daemon/src/creator/repository.ts#L264-L437)；[service.ts L930-L968](https://github.com/krillinai/OpenCreator/blob/ee78eef2344cbf6685855e72ff3814cedeffa934/apps/daemon/src/creator/service.ts#L930-L968)。
- [cite:126] OpenCreator [video-generation/service.ts](https://github.com/krillinai/OpenCreator/blob/ee78eef2344cbf6685855e72ff3814cedeffa934/apps/daemon/src/video-generation/service.ts)；[image-generation/service.ts](https://github.com/krillinai/OpenCreator/blob/ee78eef2344cbf6685855e72ff3814cedeffa934/apps/daemon/src/image-generation/service.ts)；[CreatorResizableLayout.tsx](https://github.com/krillinai/OpenCreator/blob/ee78eef2344cbf6685855e72ff3814cedeffa934/apps/web/src/features/dashboard/CreatorResizableLayout.tsx)。
- [cite:130] [ArcReel 固定 commit](https://github.com/ArcReel/ArcReel/commit/27c2a0401379f4d8d6ab07d09ad4b9e6232fa4d5)；[v0.35.0](https://github.com/ArcReel/ArcReel/releases/tag/v0.35.0)。
- [cite:131] ArcReel [README L116-L190](https://github.com/ArcReel/ArcReel/blob/27c2a0401379f4d8d6ab07d09ad4b9e6232fa4d5/README.md#L116-L190)；[workflows.md L302-L408](https://github.com/ArcReel/ArcReel/blob/27c2a0401379f4d8d6ab07d09ad4b9e6232fa4d5/website/docs/guide/workflows.md#L302-L408)。
- [cite:132] ArcReel [architecture.md L26-L140](https://github.com/ArcReel/ArcReel/blob/27c2a0401379f4d8d6ab07d09ad4b9e6232fa4d5/website/docs/dev/architecture.md#L26-L140)、[L291-L340](https://github.com/ArcReel/ArcReel/blob/27c2a0401379f4d8d6ab07d09ad4b9e6232fa4d5/website/docs/dev/architecture.md#L291-L340)；[task.py](https://github.com/ArcReel/ArcReel/blob/27c2a0401379f4d8d6ab07d09ad4b9e6232fa4d5/lib/db/models/task.py)。
- [cite:133] ArcReel [task_repo.py L470-L549](https://github.com/ArcReel/ArcReel/blob/27c2a0401379f4d8d6ab07d09ad4b9e6232fa4d5/lib/db/repositories/task_repo.py#L470-L549)；[task_terminal_events.py](https://github.com/ArcReel/ArcReel/blob/27c2a0401379f4d8d6ab07d09ad4b9e6232fa4d5/lib/generation/task_terminal_events.py)。
- [cite:134] ArcReel [artifact_manifest.py L68-L176](https://github.com/ArcReel/ArcReel/blob/27c2a0401379f4d8d6ab07d09ad4b9e6232fa4d5/lib/artifacts/artifact_manifest.py#L68-L176)；[artifact_currency.py L121-L206](https://github.com/ArcReel/ArcReel/blob/27c2a0401379f4d8d6ab07d09ad4b9e6232fa4d5/lib/artifacts/artifact_currency.py#L121-L206)；[version_manager.py L455-L545](https://github.com/ArcReel/ArcReel/blob/27c2a0401379f4d8d6ab07d09ad4b9e6232fa4d5/lib/artifacts/version_manager.py#L455-L545)。
- [cite:135] ArcReel [restart_recovery.py L122-L209](https://github.com/ArcReel/ArcReel/blob/27c2a0401379f4d8d6ab07d09ad4b9e6232fa4d5/lib/generation/restart_recovery.py#L122-L209)；[task_repo.py L600-L662](https://github.com/ArcReel/ArcReel/blob/27c2a0401379f4d8d6ab07d09ad4b9e6232fa4d5/lib/db/repositories/task_repo.py#L600-L662)。
- [cite:136] ArcReel [image_thumbnails.py](https://github.com/ArcReel/ArcReel/blob/27c2a0401379f4d8d6ab07d09ad4b9e6232fa4d5/lib/infra/image_thumbnails.py)；[project_trash.py L284-L405](https://github.com/ArcReel/ArcReel/blob/27c2a0401379f4d8d6ab07d09ad4b9e6232fa4d5/lib/project/project_trash.py#L284-L405)。
- [cite:137] ArcReel [NOTICE](https://github.com/ArcReel/ArcReel/blob/27c2a0401379f4d8d6ab07d09ad4b9e6232fa4d5/NOTICE)；[deployment.md](https://github.com/ArcReel/ArcReel/blob/27c2a0401379f4d8d6ab07d09ad4b9e6232fa4d5/website/docs/ops/deployment.md)；[docker-compose.yml](https://github.com/ArcReel/ArcReel/blob/27c2a0401379f4d8d6ab07d09ad4b9e6232fa4d5/deploy/docker-compose.yml)；[pyproject.toml](https://github.com/ArcReel/ArcReel/blob/27c2a0401379f4d8d6ab07d09ad4b9e6232fa4d5/pyproject.toml)。
- [cite:138] ArcReel [成片与剪映导出](https://github.com/ArcReel/ArcReel/blob/27c2a0401379f4d8d6ab07d09ad4b9e6232fa4d5/website/docs/dev/architecture.md#L452-L522)。
- [cite:140] [LibTV 官方版本更新](https://www.liblib.tv/feature-updates)：剧本、导演、角色、智能剪辑、3D-BOX 与 Blender 回传。
- [cite:141] [小云雀创作 Agent 画布手册](https://xyq.jianying.com/tutorials/creation-agent-canvas)：对话/画布、@引用、资产库、并行与合成。
- [cite:142] [小云雀智能生视频 Agent 产品介绍](https://www.volcengine.com/docs/85621/2306243?lang=zh)：创意、脚本、素材与剪辑包装的公开宣称。
- [cite:143] [小云雀剧本助手](https://www.xiaoyunque.com/tutorials/short-drama-agent-script-assistant)：三阶段、局部微调、历史比较与回退。
- [cite:144] [小云雀重制转绘](https://www.xiaoyunque.com/tutorials/short-drama-remake)：分集重试、资产库、白模参考、对比与导出。
- [cite:145] [小云雀 3D 导演台](https://www.xiaoyunque.com/tutorials/short-drama-agent-3d-director)：对象、站位、动作、机位、时间轴与参考导出。
- [cite:146] [小云雀智能预演](https://www.xiaoyunque.com/tutorials/short-drama-agent-smart-preview)：整组分镜预演与单图再编辑。

### 排除项

- [cite:150] [OpenCut 主仓状态](https://github.com/OpenCut-app/OpenCut/blob/e668010778568641babef2cc40be4703ae6916d6/README.md#L17-L28)；[Archived Classic](https://github.com/OpenCut-app/opencut-classic)。
- [cite:151] [LTX Desktop Beta](https://github.com/Lightricks/LTX-Desktop/blob/8ffed888f3a9afdfbf137fa6193bf1cdc1cd657b/README.md#L7)。
- [cite:152] [Remotion](https://github.com/remotion-dev/remotion#readme)；[Revideo](https://github.com/midrender/revideo#readme)。

