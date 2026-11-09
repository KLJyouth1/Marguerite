# Marguerite 真实生成能力盘点（图像 / 修图 / 视频 / 音频 / 3D）

- 盘点时间：2026-11-07（Asia/Shanghai）
- 环境：Windows 11 22631，仓库 `D:\Downloads\Marguerite`
- 证据目录：`E:\agent-work\wish-capability-inventory-20261107\`
- 边界：未改产品代码，未 commit，未安装依赖，未下载模型权重；云端只做了最小调用。
- 保密：只记录凭证键名、非空状态、HTTP 结果和脱敏错误；本文不包含任何 API Key、Token、Cookie 或签名 URL 参数值。

## 1. 先给结论

1. **本机现在就能真跑的，是传统媒体与程序化资产链路**：ffmpeg/ffprobe、Pillow/OpenCV 图像处理、ffmpeg 音视频合成与转码、便携 Blender 无界面 GLB 导出、Three.js GLB 回读。上述均有本轮真实产物。
2. **本机还不能直接真跑 AI 生图、AI 生视频、离线 ASR/TTS 或 AI 3D**。本地没有对应生成权重；专用云端凭证未配置。当前 DeepSeek 凭证有效，但其四个媒体端点实测全部 404。
3. **仓库不是“只有 UI”**：Rust 与 Python 都有真实 HTTP/provider 实现，WebUI 的剪辑面板也接了真实 RPC。主要缺口是有效 provider/模型、通用 AI 修图接线、离线模型权重，以及少数已定位的实现缺陷。
4. **Blender 本体可用，不代表仓库资产管线可用**。便携版直接立方体 GLB 导出成功；`blender/asset_pipeline.py` 在正式安装的 5.2.2 与便携版 4.5.9 上都因调用不存在的 `primitive_octahedron_add` 而失败，且错误时进程仍返回 exit 0。
5. **最短 MVP 路径不是先装一大批库**。复用现有 ffmpeg + Pillow/OpenCV + Blender + Three.js，先打通一个真实图像/修图 provider、一个视频 provider、一个 TTS/ASR 通道，再统一产物与配额，就能形成可用的许愿工作台底座。

## 2. 三态清单

“需凭证”表示代码链路存在；它不是对任意模型都能用的保证，接入后仍须通过一次真实生成。

| 能力 | 三态 | 当前证据与边界 |
|---|---|---|
| 图像绘制、缩放、对比度调整 | **能真跑** | Pillow 12.0.0 生成 512×512 PNG 并编辑为 256×256；OpenCV `cv2` 可导入 |
| 视频转码、帧合成、拼接、抽帧、封面 | **能真跑** | ffmpeg/ffprobe 8.1.1；12 帧合成 H.264 MP4，完整解码 exit 0 |
| 音频生成（测试音）、转码 | **能真跑** | 440 Hz 正弦 WAV → MP3；ffprobe 与完整解码通过；这不是 TTS |
| 程序化 3D / Blender 批处理 | **能真跑** | 便携 Blender 4.5.9 LTS，直接导出 GLB 成功 |
| glTF/GLB 读取与前端消费 | **能真跑** | 独立二进制回读与 Three.js GLTFLoader 均得到 2 Mesh / 48 顶点 / 24 三角形 |
| 本地文本模型推理 | **能真跑（非媒体生成）** | Ollama 0.15.2，`qwen2.5:0.5b` 实际返回 `OK.` |
| Rust `media` / 对话式剪辑后端 | **能真跑（实现已接线）** | 真实 ffmpeg 动作、项目文件、段缓存和版本链存在；本轮直接验证 ffmpeg，未跑完整 RPC 剪辑项目 |
| 云端 AI 生图 | **需凭证/端点** | Rust 与 Python 均有真实实现；专用 provider 键均不存在；DeepSeek 图像端点 404 |
| AI 图生图 / 修图 | **需凭证/端点** | `nano-banana-pro --input-image` 是真实实现，需 `OPENROUTER_API_KEY`；Rust 通用工具尚无 edits 入参 |
| 云端 AI 生视频 | **需凭证/模型/端点** | Rust 同步/异步工具与 OpenRouter 技能存在；OpenRouter 键不存在；DeepSeek 视频端点 404 |
| 云端 TTS | **需凭证/端点** | OpenAI 兼容与 ElevenLabs 实现存在；相关键不存在；DeepSeek speech 端点 404 |
| 云端 ASR | **需凭证/端点** | OpenAI 兼容与 ElevenLabs 实现存在；DeepSeek transcription 端点 404 |
| ElevenLabs 音乐 / 歌曲 / 配音 | **需凭证/套餐实测** | 真实工具与 provider 方法已接线，但 `ELEVENLABS_API_KEY` 不存在，未验证账号套餐权限 |
| 离线 ASR | **完全缺失：模型权重** | `faster-whisper 1.2.1` 可导入，但没有 Whisper 权重；现有 silero-vad 只是 VAD，不是 ASR |
| 离线系统 TTS | **完全缺失：语音包** | Windows SAPI 实测报 `No voice installed on the system...` |
| 本地 AI 文生图 | **完全缺失：可运行权重与依赖组合** | torch/diffusers 已装，但无扩散模型权重；transformers 当前导入失败 |
| 本地 AI 文生视频 | **完全缺失** | 未发现视频生成模型、权重或本地运行时 |
| AI 文生 3D / 图生 3D | **完全缺失** | 只有程序化 Blender 与 GLB 消费链，未发现 text/image-to-3D provider、模型或权重 |
| ImageMagick | **完全缺失，非 MVP 阻塞** | `magick` 不存在；系统 `convert.exe` 是 Windows 磁盘工具，不是 ImageMagick |
| moviepy / torchaudio / soundfile / librosa / pydub | **完全缺失，非当前最短路径阻塞** | 主 Python 均未安装；已有 ffmpeg 可承担本轮处理 |
| Manim | **完全缺失** | `manim` 未安装，因此 `manim_video` 当前不能兑现 |

## 3. 已接线但本轮实测失败（不与“完全缺失”混同）

| 项 | 卡点与原始结果 |
|---|---|
| DeepSeek 多媒体声明 | `GET /models` = 200，凭证有效；图像、视频、speech、transcription 四个 POST 均为 **HTTP 404，空响应体**。当前档案的全模态勾选是错误声明 |
| `blender/asset_pipeline.py` | 正式安装 5.2.2 与便携版 4.5.9 均报 `AttributeError: Calling operator "bpy.ops.mesh.primitive_octahedron_add" error, could not be found`；均没有 GLB，进程却 exit 0 |
| Windows SAPI | `PlatformNotSupportedException`：`No voice installed on the system or none available with the current security setting.` |
| `edge-tts 7.2.8` | WebSocket 握手 HTTP 403 `Invalid response status`，未产生音频；该服务不是离线引擎 |
| transformers | 已安装 5.3.0，但导入失败：要求 `huggingface-hub>=1.3.0,<2.0`，实际为 2.3.0 |
| Ollama 首次 qwen3 小输出预算 | `qwen3:0.6b` 在 8 token 预算下 HTTP 200 但正文为空、`done_reason=length`；改用 `qwen2.5:0.5b` 后得到 `OK.`，未把空正文算作成功生成 |

## 4. 本机工具、库与模型事实

### 4.1 可执行工具

| 工具 | 版本 / 状态 | 路径 |
|---|---|---|
| ffmpeg | **8.1.1 essentials**，含 libx264/libmp3lame | `C:\ProgramData\chocolatey\bin\ffmpeg.exe` |
| ffprobe | **8.1.1 essentials** | `C:\ProgramData\chocolatey\bin\ffprobe.exe` |
| Blender（正式安装） | **5.2.2 LTS**，注册表与 exe 均存在；PATH 中无 `blender` | `E:\Blender Foundation\Blender 5.2\blender.exe` |
| Blender（仓库便携版） | **4.5.9 LTS**，本轮直接 GLB 导出使用此版本 | `D:\Downloads\Marguerite\third_party\blender\blender-4.5.9-windows-x64\blender.exe` |
| Node.js | **v24.11.1** | `C:\Program Files\nodejs\node.exe` |
| npm | **11.7.0** | `C:\Program Files\nodejs\npm.cmd` |
| Ollama | **0.15.2** | 用户级 Ollama 安装路径 |
| Python 主环境 | **3.14.0** | `C:\Python314\python.exe` |
| pyengine venv | **3.12.13** | `D:\Downloads\Marguerite\pyengine\.venv\Scripts\python.exe` |
| 打包 Python | **3.12.13** | `D:\Downloads\Marguerite\gui\src-tauri\resources\python\python.exe` |
| ImageMagick | **不存在** | PATH、两个标准 Program Files 位置与卸载注册表均未发现 |

`MARGUERITE_BLENDER` 当前未设置；[blender.rs](../../core/src/tools/blender.rs#L195-L255) 的默认发现链只看 PATH、`Program Files/Blender Foundation` 与仓库 `third_party`，不会命中 E 盘的正式安装目录，因此当前默认可发现的是仓库便携版。

### 4.2 主 Python 3.14 的相关库

| 库 | 实测版本 / 状态 |
|---|---|
| Pillow | 12.0.0，生成与回读通过 |
| OpenCV | `cv2` 导入为 **4.10.0**；同时存在 opencv-python 4.12.0.88、headless 4.13.0.92、contrib 4.10.0.84，存在多包共存事实 |
| torch | **2.11.0+cu128**，导入成功，`cuda_available=true`，CUDA 12.8 |
| torchvision | 0.26.0，导入元数据为 `0.26.0+cpu` |
| diffusers / accelerate / safetensors | 0.42.0 / 1.13.0 / 0.8.0，导入成功 |
| transformers | 5.3.0 已安装但导入失败，原因见 §3 |
| faster-whisper | 1.2.1，导入成功；无 ASR 权重 |
| av / imageio / imageio-ffmpeg | 18.1.0 / 2.37.3 / **未安装** |
| numpy / scipy / onnxruntime | 2.4.4 / 1.17.1 / 1.24.4，均导入成功 |
| edge-tts | 7.2.8，导入成功；真实服务调用 403 |
| matplotlib / scikit-image | 3.10.8 / 0.26.0 |
| moviepy / torchaudio / openai-whisper | 均未安装 |
| soundfile / librosa / pydub / audioread | 均未安装 |
| trimesh / pygltflib / 独立 bpy | 均未安装；GLB 回读改用标准库与 Three.js 完成 |
| manim / rembg / gTTS / TTS | 均未安装 |

pyengine venv 与打包 Python 都有 Pillow 13.0.0、httpx、requests；没有 torch/diffusers/faster-whisper。打包 Python 没有 numpy。不能用主 Python 的库版本冒充侧车或安装包内的能力。

### 4.3 本地模型与权重

- `ollama list` 返回 16 个条目，其中包括 qwen、llama、deepseek-r1、moondream 等；另有一个 `-cloud` 条目没有本地大小。**这些不是扩散图像、视频、TTS 或 3D 生成权重**。
- Hugging Face 缓存 `C:\Users\Administrator\.cache\huggingface\hub`：
  - `Qwen/Qwen2.5-0.5B-Instruct`：999,586,347 字节，7 文件；
  - `deepghs/silero-vad-onnx`：2,327,524 字节，1 文件，只是 VAD。
- 默认指向的 `E:\hf_cache\hub` 实测 `CacheNotFound`。
- 仓库还有路由用 ONNX 模型与归档 GGUF；没有证据表明它们是图像/视频/TTS/3D 生成模型。
- 本轮未下载任何模型，也未做本地扩散生成，因为没有可验证的权重与可运行依赖组合。

## 5. 仓库已有能力：真实接线、桩与 UI 的边界

| 位置 | 静态核查结论 | 当前运行态 |
|---|---|---|
| [image_gen.rs](../../core/src/tools/image_gen.rs#L222-L345) | 真实 OpenAI 兼容 `/v1/images/generations`，支持 URL/base64 落盘与产物登记；**没有输入图或 `/images/edits`** | 已接线，需有效 provider；DeepSeek 404 |
| [video_gen.rs](../../core/src/tools/video_gen.rs#L600-L744) | 真实视频 POST、同步结果与异步任务轮询、下载落盘 | 已接线，需有效 provider；DeepSeek 404 |
| [audio.rs](../../core/src/tools/audio.rs#L99-L165) | 云端 ASR/TTS + 本地 whisper CLI + Windows SAPI 降级 | 云端 404；无 Whisper 权重；SAPI 无语音包 |
| [media.rs](../../core/src/tools/media.rs#L1216-L1440) | `probe/convert/frames/thumbnail/slideshow/concat` 真实 ffmpeg 桥 | 本机前提满足，直接 ffmpeg 实测通过 |
| [media_edit.rs](../../core/src/tools/media_edit.rs#L285-L400) | 真实分析、计划、段级渲染、版本与回退；ASR/自动配乐明确标不可用 | 实现存在；本轮未跑完整项目级 RPC |
| [code_video.rs](../../core/src/tools/code_video.rs#L92-L132) | 本地代码打字动画，Rust 栅格化 + ffmpeg，不依赖云端 | 已接线；本轮未单独跑该 Rust 工具 |
| [manim_video.rs](../../core/src/tools/manim_video.rs#L61-L107) | 真实 Manim 子进程与产物校验 | Manim 未安装，当前不可跑 |
| [blender.rs](../../core/src/tools/blender.rs#L136-L255) | 真实二进制发现、无界面脚本/渲染、产物存在性校验 | 便携 Blender 可发现；直接导出通过 |
| [builtin.rs](../../core/src/tools/builtin.rs#L195-L243) | 上述工具确实进入内置注册表，Blender 是可选注册 | 不是孤立源码 |
| [media.py](../../pyengine/src/opensquilla/tools/builtin/media.py#L547-L662) | Python `image_generate` 走真实 provider、回退、落盘与 ArtifactStore | 配置段为空且默认 disabled；无专用键 |
| [image_generation.py](../../pyengine/src/opensquilla/provider/image_generation.py#L162-L241) | OpenAI 真实图像调用；同文件另有 OpenRouter、TokenRhythm、Qwen Token Plan | 四个专用键均未发现 |
| [nano-banana-pro](../../pyengine/src/opensquilla/skills/bundled/nano-banana-pro/SKILL.md#L42-L94) | 真实生成及 `--input-image` 图生图；默认不产出占位图 | 需 OpenRouter 凭证；编辑须直接调脚本，默认 `with:` 不路由输入图 |
| [openrouter-video-generator](../../pyengine/src/opensquilla/skills/bundled/openrouter-video-generator/SKILL.md#L41-L107) | 真实提交/轮询/下载/MP4 校验 | 需凭证与模型；`user-invocable:false`，是 AwesomeWebpage 专用子技能，不是通用入口 |
| [audio.py](../../pyengine/src/opensquilla/provider/audio.py#L304-L399) | ElevenLabs TTS/STT；同文件还有音乐、歌曲、配音、声音转换 | 真实实现，未配置、未验证套餐权限 |
| [MediaEditPanel.vue](../../webui/src/features/media-edit/MediaEditPanel.vue#L1-L8) + [useMediaEditProject.ts](../../webui/src/features/media-edit/useMediaEditProject.ts#L59-L129) | 聊天内面板调用 `media.edit.state` / `media.edit.rollback`，不是只有静态 UI | 未做本轮端到端界面验收 |
| [glbHotReload.ts](../../webui/src/components/island/world3d/glbHotReload.ts#L92-L186) | Three.js GLTFLoader、非退化检查、默认 50,000 三角形预算、失败回退 | 新 GLB 的真实 GLTFLoader 解析通过 |

结论：**没有发现用 mock 冒充本轮真实生成的证据**；但也未把“实现存在”直接等同于“当前可用”。OpenRouter 视频技能里的 replacement slot、图像技能可选 placeholder 均没有被当成本轮生成产物。

## 6. 凭证与最小云端调用

### 6.1 配置存在性

- 当前 Rust active 档案：`deepseek-primary`，模型 `deepseek-v4-flash`，43 个档案中它被显式勾选了图像/视频/音频输入/输出。
- 命中凭证键名：`MARGUERITE_API_KEY_DEEPSEEK_PRIMARY`，只确认非空，不记录值。
- 另有全局槽和 `MARGUERITE_API_KEY_1_PRIMARY` 键名；当前媒体解析优先使用 active 专用槽，因此**未把其它槽伪装成已验证媒体凭证**。
- 以下专用键在进程环境及所查 `.env` 中均未发现非空值：`OPENAI_API_KEY`、`OPENROUTER_API_KEY`、`TOKENRHYTHM_API_KEY`、`QWEN_TOKEN_PLAN_API_KEY`、`ELEVENLABS_API_KEY`、Stability/Replicate/FAL/Runway/Kling 等所查键。
- `C:\Users\Administrator\.opensquilla\config.toml` 没有 `image_generation`、`audio`、`llm`、`attachments` 配置段；Python 图像/音频配置保持默认 disabled。

### 6.2 本轮真实请求

执行：`C:\Python314\python.exe E:\agent-work\wish-capability-inventory-20261107\deepseek_media_probe.py`。脚本内部读取凭证，证据只保留 `Bearer <redacted>`。

| 请求 | 结果 | 耗时 |
|---|---|---:|
| `GET https://api.deepseek.com/models` | **HTTP 200**，返回 2 个模型；凭证最小调用通过 | 157.731 ms |
| `POST /v1/images/generations` | **HTTP 404，空响应体**，无图像 | 163.089 ms |
| `POST /v1/videos/generations` | **HTTP 404，空响应体**，无视频任务 | 170.052 ms |
| `POST /v1/audio/speech` | **HTTP 404，空响应体**，无音频 | 259.715 ms |
| `POST /v1/audio/transcriptions`（真实 MP3 multipart） | **HTTP 404，空响应体**，无转写 | 158.388 ms |

原始脱敏证据：`E:\agent-work\wish-capability-inventory-20261107\deepseek-media-evidence.json`。

## 7. 最小真实产物与命令

### 7.1 图像与本地修图（不是 AI 生图）

执行 `media_local_verify.py`：Pillow 生成几何测试图并重新解码校验，再制作对比度/尺寸变体。

| 产物 | 尺寸 | 字节 | 生成耗时 | SHA-256 |
|---|---:|---:|---:|---|
| `E:\agent-work\wish-capability-inventory-20261107\local-image.png` | 512×512 | 6,229 | **26.279 ms** | `f6ba5746c32f243fab18a6af67d341783c6cf68b45bf8e476048074a72a3ff20` |
| `E:\agent-work\wish-capability-inventory-20261107\local-image-edited.png` | 256×256 | 11,481 | 未单独计时 | `15a6253cfbb9e6e19d3c2a20053f809c2d13930a37087bce08453244311989ec` |

本轮还通过图像读取工具查看了原图，内容确为真实几何测试图。**没有把它标为 AI 文生图。**

### 7.2 视频：真实帧序列 → MP4

核心命令：

```powershell
ffmpeg -y -loglevel error -framerate 12 -i E:\agent-work\wish-capability-inventory-20261107\frames\frame-%03d.png -c:v libx264 -pix_fmt yuv420p -movflags +faststart E:\agent-work\wish-capability-inventory-20261107\local-video.mp4
ffmpeg -v error -i E:\agent-work\wish-capability-inventory-20261107\local-video.mp4 -f null -
```

结果：编码 **140.165 ms / exit 0**；完整解码 **exit 0，stderr 为空**。

- 文件：`E:\agent-work\wish-capability-inventory-20261107\local-video.mp4`
- 3,817 字节；1.000 秒；H.264；320×180；12 fps；ffprobe `nb_frames=12`
- 容器总码率 30,536 bit/s；视频流码率 22,832 bit/s
- SHA-256：`7af4ef5a4d484b39ca48870ae5a7c59daf36941027291de96968d21e55c650b6`

### 7.3 音频：测试音生成与转码

SAPI 先真实失败，随后用 ffmpeg `sine=frequency=440:duration=2` 生成 PCM WAV，再执行：

```powershell
ffmpeg -y -loglevel error -i E:\agent-work\wish-capability-inventory-20261107\local-speech.wav -c:a libmp3lame -b:a 128k E:\agent-work\wish-capability-inventory-20261107\local-audio.mp3
ffmpeg -v error -i E:\agent-work\wish-capability-inventory-20261107\local-audio.mp3 -f null -
```

结果：WAV 176,478 字节；MP3 **33,062 字节、2.000 秒、44,100 Hz、单声道、容器码率 132,248 bit/s**；转码 75.622 ms；完整解码 exit 0。SHA-256：`95c474b515c42088c33428bc67f42f2c8ffaee561ca23006a31766ea313f86b5`。

注意：源文件名虽为 `local-speech.wav`，其实际内容是 **440 Hz 正弦波，不是语音**。本轮没有成功的 TTS 产物。

### 7.4 3D：Blender 导出与两种独立回读

先用便携版 4.5.9 与正式安装版 5.2.2 分别跑仓库资产管线，两次都在同一位置失败、均无 GLB，且进程均返回 exit 0：

```text
AttributeError: Calling operator "bpy.ops.mesh.primitive_octahedron_add" error, could not be found
```

随后不改产品代码，直接用 Blender 自带 Python 导出立方体：

```powershell
blender --background --factory-startup --python-expr "import bpy; bpy.ops.mesh.primitive_cube_add(size=2, location=(0,0,0)); bpy.ops.export_scene.gltf(filepath=r'E:\agent-work\wish-capability-inventory-20261107\blender-cube.glb', export_format='GLB')"
```

- Blender 4.5.9 LTS，651.258 ms / exit 0，stderr 为空。
- 产物：`E:\agent-work\wish-capability-inventory-20261107\blender-cube.glb`，3,448 字节。
- 标准库解析 GLB：magic=`glTF`、version=2、声明长度=实际长度=3,448；2 Mesh、48 顶点、24 三角形。
- Three.js 0.185.1 `GLTFLoader.parseAsync`：同样得到 2 Mesh、48 顶点、24 三角形。
- SHA-256：`942e98b0a14450b0c79339bacb3d1e8b2b645d3cc9b766f0a6e822ddbd830e9e`

## 8. 存储、命名、去重与配额

| 层 | 落盘与命名 | 去重 / 哈希 | 上限与缺口 |
|---|---|---|---|
| Rust 图像/视频/音频生成 | 工作区 `generated/images|videos|audio/<YYYYmmdd-HHMMSS>.<ext>`，也允许 `out` | [file_change.rs](../../core/src/tools/file_change.rs#L264-L355) 计算 SHA-256 供台账/竞态校验；台账按**路径**替换，不是按内容寻址 | 所读生成写盘路径未见统一单文件/总量配额；秒级时间戳同秒同名可能碰撞 |
| Rust 对话式剪辑 | `.marguerite/media-edit/<project>/{project.json,segments,out}`；`segments/<spec-hash前16位>.mp4`、`out/cut-vN.mp4` | 段规格哈希用于真实缓存复用；成片记录 SHA | 计划最多 48 段；`media` 单次最多 120 输入；素材输入单文件 12 MiB；未见剪辑总磁盘预算 |
| Rust 代码动画 | `generated/videos/code-<timestamp>.mp4` | 登记产物 | 最长 180 秒、400 行、20,000 字符；防止临时 PPM 失控 |
| Python ArtifactStore | `<media_root>/artifacts/s/<session-token>/<artifact-token>/data + meta.json` | 单文件记录 SHA-256，但每次发布生成随机 `art-*`；**相同内容普通发布会重复占盘** | 默认单文件 **30 MiB**，产物区总量 **512 MiB**；bundle 100 MiB / 2,000 文件 / 32 层，见 [artifacts.py](../../pyengine/src/opensquilla/artifacts.py#L1208-L1367) |
| Python 会话附件材料 | `<media_root>/transcripts/<session_id>/<sha256>` | **内容寻址，已存在则不重写实打去重**，见 [attachment_refs.py](../../pyengine/src/opensquilla/attachment_refs.py#L95-L118) | 可配置 transcript 磁盘预算；与 ArtifactStore 是不同机制 |
| OpenRouter 技能 | 图像/视频调用方指定输出目录 | 图像校验尺寸、格式与完整性；视频检查 MP4 box | 图像下载 32 MiB、25 MP、边长 16,384；视频下载 256 MiB；不是全局资产配额 |
| WebUI GLB | `webui` 静态资产 + manifest + 运行时模板替换 | revision 原子替换；失败保留旧模板/程序化几何 | 默认 50,000 三角形预算，不是磁盘配额 |

关键架构事实：**SHA-256 用于完整性/缓存，不自动等于全局去重**。当前 Rust 普通生成、Python ArtifactStore、Python 会话附件、剪辑缓存是不同存储语义，许愿工作台需要一个统一资产清单与预算口径。

## 9. 许愿工作台的最短路径

按“最少新增依赖、最快得到真实产物”排序：

1. **先接通一个图像 + 修图 provider**。优先复用 `nano-banana-pro` 的生成/输入图能力或 Python OpenAI/OpenRouter 适配器；配置真实凭证后分别做 1 次生图、1 次输入图编辑。Rust 通用 `image_generate` 若要承担对话式修图，还需补输入图与对应 edits/chat 形状，不能只勾 `image_output`。
2. **接通一个视频 provider，并固定一套真实模型/端点契约**。复用 `video_generate` 的同步/异步轮询或 OpenRouter 技能；用最短片段验证提交、轮询、下载、ffprobe、解码。DeepSeek 当前四项全 404，不应继续作为媒体 provider 宣称。
3. **音频先选一个可用 TTS，再选 ASR**。云端最短是配置一个真实 TTS/ASR provider；离线则需要 Whisper 权重（须另行批准下载）以及可用的系统语音包。`edge-tts` 当前 403、SAPI 当前无语音包，都不能算现成通道。
4. **修复 Blender 资产管线的兼容性并加失败锁**。替换不存在的 octahedron operator（或直接用兼容的网格构造），确保 Python 异常产生非零退出且 `expect_file` 不存在时失败；随后重跑同一 `code_crystal.json → GLB → GLTFLoader` 验证。AI 文生 3D 是另一项全新 provider/模型工作，不在“修脚本”内。
5. **把产物统一成可审计资产清单**。复用 Python 会话附件的 SHA 内容寻址思路，将 Rust/Python 生成物统一登记 `provider/model/prompt SHA/input SHA/output SHA/bytes/duration/dimensions`；在生成入口统一单文件与总盘预算，避免随机 artifact id 与秒级时间戳造成重复占盘或碰撞。
6. **把能力声明改成实测状态**。设置页除了勾选，还要保存 `configured / auth_ok / generation_ok / unsupported / failed` 与最近证据；DeepSeek 这种“凭证 200、媒体 404”必须显示为媒体不可用。
7. **只有确定要离线 AI 时，再修本地模型栈**。修 transformers 与 huggingface-hub 兼容、选择并获批下载扩散/ASR 等权重，再做小图/短音频实测。离线视频与 AI 3D 不是当前最短 MVP 路径。

建议的最小验收门槛：1 张真实 AI 图 + 1 张真实输入图编辑 + 1 段云端短视频 + 1 段真实 TTS + 1 段 ASR 文本 + 1 个修复后的资产 GLB；全部具备文件、字节、格式、耗时、SHA、provider/model 与可重放错误证据。

## 10. 本轮未覆盖与证据索引

- 未运行完整 `verify.sh --clean --all`：本轮不改产品代码，也不是构建/测试验收；未用既有测试记录冒充新鲜能力证据。
- 未跑 WebUI 完整剪辑 RPC、浏览器画面或安装版端到端；前端结论限于真实源码接线与 Three.js 实际解析。
- 未做付费 OpenAI/OpenRouter/ElevenLabs 生成，因为对应键未发现；未验证任何账号配额或套餐权限。
- 未下载 Whisper/扩散/视频/3D 权重，未做本地 AI 生成。
- 未跑通的不写成功；无云端图像、云端视频或 TTS 产物落盘。

主要证据文件：

- `runtime-inventory.json`：运行时、版本与各 Python 库导入结果
- `config-inventory.json`：脱敏配置与凭证键存在性
- `deepseek-media-evidence.json`：凭证与四个媒体端点结果
- `local-media-evidence.json`：图像、视频、音频命令、产物与 ffprobe/解码结果
- `blender-evidence.json`：便携版 4.5.9 跑仓库资产管线的失败原文
- `blender-5.2.2-evidence.json`：正式安装版 5.2.2 跑同一管线的失败原文
- `blender-cube-evidence.json`：直接 Blender 导出与 GLB 回读
- `three-glb-evidence.json`：Three.js 真实解析计数
- `local-model-evidence.json`：模型缓存与 Ollama 最小生成
- `edge-tts-evidence.json`：edge-tts 403（已脱敏）
