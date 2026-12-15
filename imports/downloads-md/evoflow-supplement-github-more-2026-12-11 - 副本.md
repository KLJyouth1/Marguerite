# 第三篇补充：GitHub 深度挖掘——20 个与 Marguerite 桌面端高度相关的项目

> 核实时间：**2026-12-12 北京时间**（各路仓库页抓取时间为 2026-12-11 21:57 UTC，即北京时间 2026-12-12 05:57；个别发布日期引自第三方核查页时已标注为二手）
> 方法：只读调研。5 路并行研究员分别用 GitHub 仓库页 + README + LICENSE + 官方文档核实；公开 web 搜索只作辅助。**没有克隆、下载、安装、运行任何东西，没有改动任何仓库。**
> 覆盖声明：**没有读完任何一个仓库的每一行代码**。设计点均来自 README 与官方文档，未做代码审计；凡写“未核实”即本次未找到可信原文，不推断、不编造。
> 许可前置（全文最高优先级）：**“源码可见”不等于“开源”**。本文严格区分三类——OSI 开源许可（MIT / Apache-2.0 / GPL-3.0 等）、源码可见或自定义许可（BSL 1.1、Kanana Open License 等）、专有。Marguerite 是要商业化的产品，任何“借鉴”都以不复制受限代码、不违反许可为前提。特别注意：BSL 1.1 自述“is not an Open Source license”。
> 本文档是《EvoFlow × 玻璃拟态 × Higgsfield 调研文档》与《补充调研：Kanana × Lumo Code × Codex/Claude Code》的第三篇补充，单独成篇，不重复前两篇内容。
> 文档语言：简体中文。所有数字均注明来源与抓取时间；Star/Fork 数为抓取瞬间值，之后会变动。

---

## 1. 总览

本次在 GitHub 上真实搜索并逐项核实了 **20 个新项目**，分 5 个方向，各 4 个。全部不在前两篇文档的覆盖清单内（EvoFlow、Kanana、Lumo Code、Codex、Claude Code、MAI Code、Gemini Transcribe、Claude Explore、DBOS、LangGraph、FunASR、whisper.cpp、bolt.diy、Dyad、Qwen3-Coder-Next、DeepSeek-V4、MiniCPM-V、Gemma 3n、apogee、Privateer、Comfy-mcp 等均已排除）。

| # | 项目 | 方向 | 许可证 | Star（抓取时） | 与 Marguerite 最相关的模块 |
|---|---|---|---|---|---|
| 1 | janhq/jan | 桌面 AI 助手壳 | Apache-2.0（须核对 LICENSE 原文，见 §3.1.1） | 46,610 | 桌面端壳、本地优先 + BYOK、MCP |
| 2 | qianyiai/KuroCat | 桌面宠物 + Agent 状态 | MIT | 3,290 | Mallow 桌宠、Coding 模式、MCP、生态造血 |
| 3 | cgisky1980/AI00-X | 桌面 AI 助手壳 | MIT | 5 | 桌面端壳、三模式 Agent 分工、桌宠 |
| 4 | magicuidesign/magicui | 动效 UI 组件库 | MIT（Pro 另付费） | 24,164 | 桌面端 UI、玻璃拟态、三模式动效 |
| 5 | crewAIInc/crewAI | 多智能体编排 | MIT | 61,751 | 协作方舟、三模式 Crew、审批 |
| 6 | microsoft/agent-framework | 多智能体编排 | MIT | 显示 294（异常，事件前约 14,600） | 协作方舟、检查点续跑、审批门 |
| 7 | mem0ai/mem0 | 长期记忆层 | Apache-2.0 | 70,363 | Mallow 长期陪伴、协作方舟经验沉淀 |
| 8 | agentscope-ai/ReMe | 本地优先记忆套件 | Apache-2.0 | 3,910 | Mallow 记忆、协作方舟、本地优先 |
| 9 | anthropics/skills | SKILL.md 技能库 | 按技能分许可（部分 Apache-2.0） | 207,087 | 协作方舟、Office 模式、MCP |
| 10 | vercel-labs/skills | 技能包管理器 CLI | MIT | 43,250 | skillsHub、协作方舟、能力包分发 |
| 11 | modelcontextprotocol/registry | MCP 官方注册表 | Apache-2.0（过渡中） | 7,559 | MCP 预置目录、发现与注册 |
| 12 | openclaw/clawhub | 技能 + 插件注册表 | MIT | 9,582 | skillsHub、协作方舟、生态造血 |
| 13 | m87-labs/moondream | 端侧小视觉语言模型 | 代码 Apache-2.0（3 代为 BSL 1.1） | 10,184 | Video/Office 画面理解、本地优先 |
| 14 | hexgrad/kokoro | 本地 TTS（82M） | Apache-2.0（依赖含 GPLv3） | 10,741 | Mallow 发声、Video 旁白、本地优先 |
| 15 | k2-fsa/sherpa-onnx | 本地语音全家桶运行时 | Apache-2.0（模型另查） | 16,583 | 本地语音层、Mallow 唤醒、Video 字幕 |
| 16 | anomalyco/opencode | 隐私编程智能体 | MIT | 232,516 | Coding 模式、审批机制、BYOK |
| 17 | restatedev/restate | 持久化执行（journal 重放） | BSL 1.1（非开源） | 4,817 | 协作方舟长任务、Video 长链路 |
| 18 | triggerdotdev/trigger.dev | 持久化执行（检查点恢复） | Apache-2.0 | 16,946 | 协作方舟长任务、审批挂起、跨版本续跑 |
| 19 | github/spec-kit | 规格驱动开发 SDD | MIT | 155,168 | 协作方舟、Coding 模式、生态造血 |
| 20 | gastownhall/beads | 图式 issue 追踪 / 智能体记忆 | MIT | 29,585 | 协作方舟、Coding 任务状态机、跨会话记忆 |

一句话总览：本批的核心线索是四条主线——**桌面壳与桌宠的产品化**（Jan、KuroCat、Ai00-X、Magic UI）、**编排与记忆的机制化**（CrewAI、MAF、Mem0、ReMe）、**技能与市场的可分发化**（anthropics/skills、vercel-labs/skills、MCP Registry、ClawHub）、**长任务的可恢复化**（Restate、Trigger.dev、Spec Kit、Beads），外加两条支撑线：**本地语音与视觉**（Moondream、Kokoro、sherpa-onnx）与**编程审批**（OpenCode）。

---

## 2. 搜索方法

### 2.1 五路分工

| 路 | 方向 | 关键词示例 |
|---|---|---|
| A | Tauri/Rust 桌面 AI 助手壳 + 桌面宠物/动态角色 + 玻璃拟态/仪表盘 UI | tauri ai assistant desktop、rust desktop ai agent、desktop pet tauri、live2d desktop pet、glassmorphism dashboard react |
| B | 多智能体编排 / Agent Teams / 自我进化 / 长期记忆与资产沉淀 | multi-agent orchestration、agent teams framework、self-evolving agent、agent long-term memory、agent memory system |
| C | SKILL.md 声明式技能系统、MCP 扩展、技能市场 / 资源包分发 | agent skills SKILL.md、claude skills repository、mcp server registry、agent skills marketplace |
| D | 端侧小模型（1–3B）+ 本地语音转写/TTS/音效 + 隐私优先本地编程智能体与改动审批 | 1B vision language model on-device、local TTS open source、piper tts、kokoro tts、sherpa-onnx、local coding agent ollama、aider、opencode |
| E | 长任务断点续跑 / 检查点 / 工作流恢复 + 个人开发者项目管理 Skill | durable execution framework、workflow checkpoint resume、temporal workflow、spec-driven development、github spec-kit、claude-task-master、beads issue tracker agent |

### 2.2 筛选标准

- **真实存在**：仓库页可打开，Star/Fork、创建日期、提交数、Release 数以 2026-12-11 21:57 UTC 抓取为准。
- **相关度优先**：必须能直接服务于 Marguerite 的 Video/Coding/Office 三模式、Mallow 桌宠、协作方舟、MCP 预置目录、本地优先 + BYOK、生态造血之一；弱相关宁可排除。
- **活跃度**：优先收录 2026 年仍有发布或提交的项目；停更超过约 7 个月或已归档的项目原则上排除（归档项目只在附录 C 说明）。
- **许可可核实**：许可证以仓库页元数据 + 根目录 LICENSE 文件 + README 声明三重核对；无法核实许可的项目不收录。
- **去重**：与前两篇文档已覆盖的项目方向重叠时，只收录形态或机制不同的新项目（如 DBOS 已覆盖则 Restate/Trigger.dev 以“重放 vs 检查点”两种不同形态入选；whisper.cpp 已覆盖则 sherpa-onnx 以“统一运行时 + Rust/Tauri”入选）。
- **质量门**：Star 数不是唯一标准——Ai00-X 仅 5 Star 但因架构与 Marguerite 重合度极高而收录（已明确标注社区极小）；反之 Star 高但许可冲突（如 chatboxai/chatbox 的 GPL-3.0 + Electron）或已停运（如 Smithery 托管身份已终止）则排除。排除理由见附录 C。

---

## 3. 逐项目核实

### 3.1 方向一：桌面壳与桌宠 / UI（A 路）

#### 3.1.1 Jan —— janhq/jan（开源 ChatGPT 替代品，100% 离线）

- **仓库：** https://github.com/janhq/jan
- **Star / Fork（2026-12-12 抓取）：** 46,610 Star / 3,352 Fork；9,595 次提交；108 个 Release；创建于 2023-08-17；默认分支 main；未归档
- **许可证：OSI 开源 Apache-2.0，但有一个检测异常必须写明。** 仓库页元数据显示 `License: Other (NOASSERTION)`，README 第 350–352 行写“Apache 2.0 - Because sharing is caring”；多家二手核查（open-apps 记录、CountText 2026-12-08 核查）一致说明：LICENSE 文件正文就是 Apache License 2.0，署名 Copyright 2025 Menlo Research，另有一行“在面向用户的文档/材料中酌情署名”的请求，GitHub 检测器因此误判为 Other。**本次未直接打开 LICENSE 文件逐行核对原文，见附录 B。**
- **最近活跃：** 最新 Release **v0.8.8，2026-10-28**（安全修复：聊天链接改走系统浏览器、本地 API 加 Origin 检查）；二手来源称最后提交约 2026-11-23、另一来源称最后推送 2026-11-14。仓库页本身只给了当前提交哈希 `49a84bdeaebdfc0f36c00f252eb638f516a48432`，未显示日期。
- **它是干嘛的（以 README 为准）：** 开源 ChatGPT 替代品，100% 离线运行于本机。下载并运行 HuggingFace 上的 Llama、Gemma、Qwen、GPT-oss 等本地模型；也可接 OpenAI、Anthropic、Mistral、Groq、MiniMax 等云厂商；内置自定义助手、MCP 集成、本地 OpenAI 兼容 API（`localhost:1337`）。技术栈 Tauri（Rust）+ React 19 前端，内置 llama.cpp 引擎。
- **值得借鉴的设计点：**
  - 本地引擎 + 云厂商 + BYOK 三层并存的模型接入结构，与 Marguerite“本地优先 + BYOK”完全同构，可对照其 `src-tauri` / 引擎变体（cpu/vulkan/metal/cuda12/cuda13/hip）与 `localhost:1337` 本地 API 的分层方式；
  - MCP 作为一等公民（设置里配 MCP Server，而非外挂），以及 Agents/Projects/Assistants、内置 `web_search`/`web_fetch` 工具、Cowork（Preview）子代理的产品形态，可对照协作方舟的任务拆解与执行层；
  - 出包与分发：Microsoft Store、Flathub、.exe/.dmg/.deb/AppImage 全平台安装包，是 Marguerite“可下载、安装、打开的成品”最直接的对标。
- **与 Marguerite 哪个模块相关：** 桌面端壳（Tauri/Rust）整体、本地优先 + BYOK、MCP、协作方舟（Agent/Projects/子代理）、三模式的底层模型路由。
- **许可红线：** 若 LICENSE 正文确为 Apache-2.0，则可借鉴思路、可引用/改编代码、可商用，须保留版权与许可声明，并注意其附加的“酌情署名”请求（非标准 Apache 条款，建议商用前由法务/Noah 确认该行原文）；**不可把 GitHub 的 Other 检测结果当成“无许可”或“专有”，也不能反过来只凭 README 一句话就断言无附加条件。** 模型本身各有许可，与代码许可分开。
- **来源：** 仓库页 https://github.com/janhq/jan ；README 许可证行 https://github.com/janhq/jan#license ；LICENSE 性质的二手核查 https://github.com/tortuvshin/open-apps/blob/HEAD/content/records/jan.md 、https://counttext.net/ai-tools/jan-install-and-first-chat/

#### 3.1.2 KuroCat —— qianyiai/KuroCat（透明置顶桌面打字小黑猫 & AI 编程伴侣）

- **仓库：** https://github.com/qianyiai/KuroCat
- **Star / Fork（2026-12-12 抓取）：** **3,290 Star / 417 Fork**；220 次提交；40 个 Release；创建于 **2026-11-21**（仅约 3 周就冲到 3 千星，增长极快——搜索中另一快照曾显示 2,647 Star，数字波动大，只以本次抓取为准）；默认分支 main；未归档。官网唯一 kurocat.org，README 明确警告假冒木马站 kurocat.net。
- **许可证：OSI 开源 MIT。** 仓库页元数据 `License: MIT License (MIT)`，根目录有 `LICENSE` 文件，README 徽章亦为 MIT。
- **最近活跃：** README 所示最新版 **v5.2.3**（技能广场上线、修 Xbox 手柄僵尸 XInput、MCP 9 语种气泡等）；仓库页未直接显示该 Release 的日期，**确切发布日期未核实**。创建仅 3 周、已有 40 个 Release、220 次提交，活跃度高但历史短。
- **它是干嘛的（以 README 为准）：** 免费开源 3D/2D 透明置顶桌面打字小黑猫 & AI 编程伴侣，Bongo Cat 的开源替代。Rust + Tauri v2，安装包约 3–4 MB、常驻约 76 MB，支持 Windows（含 Win7）、macOS、Linux（含麒麟/龙芯）与 Android。坐在桌面透明键盘上实时同步每次敲击与鼠标操作；内置 7 款免费角色、技能广场、皮肤广场、OBS 免抠像透明直播源、输密码自动捂眼防偷窥。
- **值得借鉴的设计点（与 Mallow 直接相关）：**
  - **桌宠即 Agent 状态指示器：** 猫头正上方最多叠显 4 路 Agent 实时进度气泡（写代码/思考/等你确认/完工/报错），AI 写代码时小猫自动敲键盘、跑命令时尾巴敲 Enter，需审批或完工时亮灯 + 提示音——这正是 Mallow“思考/工作/完成/出错只接真实信号”的现成产品形态；
  - **桌宠内置 MCP Server：** 单文件原生内置本机 Streamable HTTP（`127.0.0.1:27420/mcp`）与 Stdio 双模式 MCP Server，打开即默认开启，无需 Node.js/Python；10 项工具（`list_cats/get_cat_schema/upsert_cat/patch_cat/switch_cat/delete_cat/get_settings/update_settings/set_agent_status/trigger_action`），支持“一张照片 + 一个指令”让 AI 生成自定义猫并热更新上桌——对 Marguerite 的 MCP 预置目录、Mallow 换装/换形象是极强的借鉴；
  - **生态造血的轻量模式：** 技能广场（一键技能码 `KCS-`、零外网沙箱、SHA-256 校验、默认零预装）与皮肤广场（领养码 `KC-`、在线捏猫、AI 投稿），与 Marguerite“用户生产内容、分享即获客、skillsHub 市场”的路线同构，且坚持“纯本地零外网沙箱、不记录按键内容”；
  - **极轻量工程：** Rust + Tauri v2、~3 MB 安装包、多屏固定、SHA-256 静默更新，可对照 Marguerite 桌面端包体积与启动成本。
- **与 Marguerite 哪个模块相关：** **Mallow 桌宠（最直接）**、Coding 模式（Agent 进度气泡、审批提醒）、MCP（桌宠内置 MCP Server、10 工具）、生态造血（技能/皮肤广场）、本地优先。
- **许可红线：** MIT，可借鉴思路、可引用/改编代码、可商用（含闭源发行），须保留 MIT 版权与许可声明。注意：README 里的猫形象、皮肤、音效等美术资产未逐项核查许可，**不要直接搬运其角色/皮肤/音效文件**；只借鉴机制与代码结构。另注意其官网分流含夸克网盘链接，引用时只引 GitHub 与 kurocat.org。
- **来源：** 仓库页 https://github.com/qianyiai/KuroCat ；README 核心特性与 MCP 章节同页（L240–L362）；MCP 工具表同页 L324–L346。

#### 3.1.3 Ai00-X —— cgisky1980/AI00-X（Tauri 2 + Rust 的 AI 个人助手桌面客户端）

- **仓库：** https://github.com/cgisky1980/AI00-X
- **Star / Fork（2026-12-12 抓取）：** **仅 5 Star / 2 Fork**；847 次提交；3 个 Release；创建于 2026-08-12；默认分支 master；未归档。**社区极小是本项目最大的弱点，收录理由是架构与 Marguerite 的重合度极高，而非成熟度背书。**
- **许可证：OSI 开源 MIT。** 仓库页元数据 `License: MIT License (MIT)`，根目录有 `LICENSE` 文件，README 徽章亦为 MIT。
- **最近活跃：** 搜索快照显示“Last Updated: 4 天前”、发布记录 `Published: 2026-12-07T14:24:44Z`；仓库页当前提交 `478d40987168955576805517e0a156d40a1a117b`，未直接显示提交日期。**确切最后提交日期未核实。**
- **它是干嘛的（以 README 为准）：** Tauri 2.0 + Rust + TypeScript 的 AI 个人助手桌面客户端，把 Agent 系统、本地推理引擎、桌面伴侣形态集成进一个独立桌面应用。核心理念是“能本地跑就本地跑，省钱”：RWKV 本地推理 + 远程 AI API 混合，本地不够强时自动回退到 Anthropic/OpenAI/Gemini 等远程 API，按需付费。
- **值得借鉴的设计点：**
  - **Agent 分工表：** 个人助手（长期记忆 + 人格，编排 Code/Cowork/自定义 Agent）、Code Agent（Agentic/Plan/Debug/Review 四模式）、Cowork Agent（内置 PDF/DOCX/XLSX/PPTX 处理）、自定义 Agent（Markdown 快速定义）——与 Marguerite 的 Video/Coding/Office 三模式 + 协作方舟几乎一一对应，可对照其模式划分与编排方式；
  - **混合推理与智能路由：** RWKV/llama.cpp 本地（LLM/ASR/TTS）+ ACE-Step 音乐生成 + SA3 音频生成，远程只在必要时调用；“编译进安装包、不运行时在线下载”的打包原则，可对照 Marguerite 的本地优先与出包策略；
  - **桌面伴侣形态：** 明确有 `overlay / underlay` 两层桌宠形态与独立的 `underlay-ui`（桌面宠物底层 UI），以及 `tools/avatar-action-studio` 目录，是除 KuroCat 外唯一在架构图里把桌宠当成一等公民的 Tauri 项目；
  - **生态：** 支持 Skills、MCP（含 MCP App）、自定义 Agent、按需 Mini App，与 Marguerite 的 MCP 预置目录与 skillsHub 路线同构。
- **与 Marguerite 哪个模块相关：** 桌面端壳（Tauri 2 + Rust）、Video/Coding/Office 三模式的 Agent 分工、Mallow 桌宠（overlay/underlay）、MCP + Skills 生态、本地优先 + BYOK（本地/远程智能路由）。
- **许可红线：** MIT，可借鉴思路、可引用/改编代码、可商用，须保留版权与许可声明。但须注意：其 llama.cpp 为 submodule、ACE-Step/SA3/ONNX/MNN 等组件各有上游许可与权重来源，打包时须逐个核对，不能把整仓 MIT 当成所有依赖都 MIT；另其 README 免责声明称“业余时间探索研究，非商业盈利项目”，引用代码前仍应以 LICENSE 文件为准。
- **来源：** 仓库页 https://github.com/cgisky1980/AI00-X ；README Introduction/Core Features/Architecture 同页（L138–L249）。

#### 3.1.4 Magic UI —— magicuidesign/magicui（150+ 动画组件与特效的 UI 库）

- **仓库：** https://github.com/magicuidesign/magicui
- **Star / Fork（2026-12-12 抓取）：** **24,164 Star / 1,360 Fork**；1,439 次提交；0 个 Release（无发布包，属 registry 分发模式）；创建于 2023-06-26；默认分支 main；未归档。
- **许可证：OSI 开源 MIT。** 仓库页元数据 `License: MIT License (MIT)`，根目录有 `LICENSE.md`，README 第 144–146 行亦写“Licensed under the MIT license.”。
- **最近活跃：** 二手来源（HysenLabs，数据同步至 2026-11-28）称最后推送为 **2026-11-02**；仓库页当前提交 `56da040f33c58a697d7c39bff9ea1d5eb50646d3`，未直接显示日期。**确切最后提交日期未核实。**
- **它是干嘛的（以 README 与文档为准）：** “为设计工程师准备的 UI 库”，150+ 可复制粘贴进自己应用的动画组件与特效，免费、开源。React + TypeScript + Tailwind CSS + Motion（Framer Motion），shadcn/ui 兼容，通过 shadcn CLI / registry 安装；另有官方 MCP Server 与 CLI。README 本身很短，详细文档在 https://magicui.design/docs 。
- **值得借鉴的设计点（只取与桌面端直接相关的部分）：**
  - **复制粘贴式分发而非 npm 包依赖：** 组件源码直接落进项目、可自由改，最适合 Marguerite 桌面端“按模式换装、三模式不同布局/动画/视觉”的需求，避免整库依赖拖垮包体积；
  - **动效组件可直接服务三模式与 Mallow：** 文本特效、背景光束/网格、卡片悬停、Marquee、Dock（macOS 程序坞式）、Bento Grid 等，适合 Video 模式的画布氛围、Office 模式的仪表盘卡片、Mallow 状态切换的过渡动效；其 `skills/magic-ui` 目录与官方 MCP Server 也与 Marguerite 的 Skill 系统思路相通；
  - **与 shadcn/ui 的组合：** 主题 Token + 玻璃拟态（`backdrop-filter` + 饱和度 + 分层阴影）的做法，可作为 Marguerite 仪表盘玻璃卡片的落地参考，而不必另起一套设计系统。
- **与 Marguerite 哪个模块相关：** 桌面端 UI（玻璃拟态/现代仪表盘）、Video/Coding/Office 三模式的视觉与动效、Mallow 状态过渡动效、官网/管理台亦可复用同一套组件。
- **许可红线：** 免费组件库为 MIT，可借鉴、可复制、可改、可商用（含闭源产品），须保留 MIT 版权与许可声明。**红线在 Pro：** Magic UI Pro（9+ Next.js 模板、50+ 落地页区块）为一次性 $199 的单独付费许可，**不在 MIT 仓库内、不可免费拿、不可转售/再分发**；只用免费组件，不要碰 Pro 模板与付费区块。
- **来源：** 仓库页 https://github.com/magicuidesign/magicui ；README License 行同页 L144–L146；文档 https://magicui.design/docs ；Pro 定价与许可的二手核查 https://saaspic.com/tools/magicui/

---

### 3.2 方向二：多智能体编排 / 自我进化 / 长期记忆（B 路）

#### 3.2.1 CrewAI —— crewAIInc/crewAI（角色化多智能体编排，最优先借鉴）

- **仓库：** https://github.com/crewAIInc/crewAI
- **Star / Fork（2026-12-12 抓取）：** 61,751 Star / 9,482 Fork；创建于 2023-10-27；提交 3,377 个；Release 266 个；未归档
- **许可证：OSI 开源 MIT。** 仓库页页眉直接标注 "License: MIT License (MIT)"，根目录有 `LICENSE` 文件；README 徽章亦为 MIT。
- **最近活跃：** 最新发布 **v1.15.51，2026-12-08**（第三方发布追踪多源一致：https://machinenotes.com/releases/crewai ；https://docs.crewai.com/edge/en/changelog ）。此前 11 月 30 日–12 月 4 日五天连发 5 个版本（1.15.46–1.15.50），节奏极快。
- **它是干嘛的（据 README）：** 开源 Python 框架，用高层抽象 + 底层 API 构建生产级多智能体工作流。两大原语：**Crews**（角色化自主协作的智能体团队）与 **Flows**（事件驱动的确定性工作流），二者可组合。每个 Agent 有 role / goal / backstory / tools / LLM，任务（Task）有描述与预期输出（expected_output），Crew 以 sequential 或 hierarchical 流程运行。
- **值得借鉴的设计点：**
  1. **角色—目标—背景故事三元组定义智能体**（`agents/*.jsonc` + `crew.jsonc` 的 JSON 优先定义方式，2026 年新版脚手架）：与协作方舟“把管理经验文件化”高度同构——方舟的 Skill/角色卡可以直接映射为这种声明式定义，桌面端可做可视化编辑。
  2. **Hierarchical 流程自动设 manager 智能体**，负责任务规划、委派与结果验证——这正是 Mallow Hotline 7 人团队“总协调人带队”的机制化版本，方舟可照搬“经理—执行者—验收”三层。
  3. **Crews（自主）+ Flows（确定性控制）双轨**：自主协作只用在值得放手的地方，关键链路用事件驱动 Flow（`@start/@listen/@router`、结构化状态、条件分支）兜底。对应 Marguerite 的质量门“断掉的链路要么修通要么诚实标注”——Flow 是把“闭环”写进代码的办法。
  4. **对话型 Agent 的审批（approvals）机制**：1.15.48 起，指定工具运行前暂停等人批准、工具调用历史跨轮次保留、MCP 请求签名。这是“人机回环 + 审批”最现成的参考实现。
  5. **内置 memory / knowledge / checkpointing / MCP-A2A 支持**，且支持本地模型（Ollama），与本地优先 + BYOK 兼容。
- **与 Marguerite 的相关模块：** 协作方舟（核心：角色定义、层级委派、审批、Flows 状态机）、Video/Coding/Office 三模式（每种模式 = 一个 Crew 配不同角色卡与流程）、MCP（MCP/A2A 已内置，可对照预置目录设计）。
- **许可红线：** MIT，可自由借鉴思路与引用代码（含商用），须保留版权声明。注意两点边界：① 商业控制面 **CrewAI AMP Suite**（托管部署、可观测、治理）是独立的商业产品，不在 MIT 范围内；② **默认开启匿名遥测**，README 称不收集提示词/任务描述/密钥，可用 `OTEL_SDK_DISABLED=true` 关闭——Marguerite 本地优先的隐私立场下，照搬时必须默认关闭或明确告知。
- **来源：** 仓库页 https://github.com/crewAIInc/crewAI ；发布记录 https://machinenotes.com/releases/crewai ；官方 Changelog https://docs.crewai.com/edge/en/changelog

#### 3.2.2 Microsoft Agent Framework（MAF）—— microsoft/agent-framework（AutoGen + Semantic Kernel 的官方继任者）

- **仓库：** https://github.com/microsoft/agent-framework
- **Star / Fork：⚠️ 数字异常，必须这样读——** 本次抓取仓库页显示 **Stars 294 / Forks 2,685**，但这不是真实热度，而是 2026 年 11 月供应链事件后 GitHub 计数被重置的残留。事件前多源 GitHub API 读数一致：2026-11-05 为 14,539 Star，2026-11-12 为 14,643 Star，2026-11-17 为 14,719 Star；2026-12-01 两次 API 读取跌至 36 Star、0 关注者、Forks 9（后恢复到本次抓取的 2,685，与事件前 2,573 接近，说明主要是 Star 计数被清空）。结论：**真实关注度约 1.46 万 Star（2026 年 11 月中旬水平），当前显示的 294 是重置后重新累积的数字，不代表项目冷清。**
- **许可证：OSI 开源 MIT。** 仓库页页眉标注 MIT，根目录有 `LICENSE` 文件。
- **最近活跃：** 1.0 GA 于 **2026-04-03**（.NET 与 Python）；据第三方核查最新发布为 **agent-framework 1.27.0（2026-12-08）**；仓库创建于 2025-04-28，提交 4,163 个，未归档。
- **它是干嘛的（据 README）：** 微软官方开源框架，.NET 与 Python（另有 Go 预览版）同构 API，用于构建生产级单智能体与多智能体工作流，是 AutoGen 与 Semantic Kernel 合并后的继任者。提供图工作流（sequential / concurrent / handoff / group chat）、checkpointing、流式、人类介入（human-in-the-loop）、时间旅行（time-travel）调试、中间件、OpenTelemetry 可观测、YAML 声明式智能体、Agent Skills。
- **值得借鉴的设计点：**
  1. **五种编排模式并列**：Sequential、Concurrent、Handoff、Group Chat、**Magentic**（manager 智能体按任务进展动态规划、重规划并选择下一个执行者，源自 Magentic-One 研究系统；内外双循环 + Task Ledger / Progress Ledger + stall 计数阈值）。这是“经理动态调度”最完整的公开设计，可作为协作方舟“总协调人”的算法参考。
  2. **Checkpointing + 人类介入是头等机制**：每步后存检查点、可暂停数周等审批、可中途补充信息、崩溃后从检查点恢复（`FileCheckpointStorage` 落本地 JSON）。对应 Marguerite 桌面端“长任务可断点续跑 + 用户审批后才执行写操作”，且与“本地优先”天然契合——检查点就是本地文件。
  3. **“编排 vs 工作流”二分法**：LLM 驱动的自主编排（灵活但不确定）vs 开发者定义的图工作流（确定、可重复），官方建议合规/生产链路用后者。这是对方舟“自主与确定性如何分工”最清晰的原则表述。
  4. **中间件（middleware）+ 声明式 YAML 智能体**：请求/响应处理、异常、审批都可插拔；智能体定义可版本化。对方舟 Skill 系统与管理台配置持久化有直接参考价值。
  5. **记忆/上下文提供方是可插拔的**：内置 FileMemoryProvider 等，并集成 Mem0、Redis、Neo4j 等——即“记忆层不与编排层绑定”，Marguerite 可以只借其接口思想而不绑微软生态。
- **与 Marguerite 的相关模块：** 协作方舟（核心：五种编排、Magentic 调度、检查点续跑、审批门）、Mallow 桌宠（长会话的检查点 + 人类介入可用于“桌宠代办任务中途请示用户”）、本地优先 + BYOK（FileCheckpointStorage 的本地文件思路；多模型供应商支持，不锁定 Azure）。
- **许可红线：** MIT，可自由借鉴与引用代码（含商用）。**但有一条 2026 年 11 月的安全红线必须同步给 Noah：** PyPI 上的 `agent-framework` **1.26.1 与 1.26.2（2026-11-17 上传）是未授权的恶意包，含窃取凭据代码**（OSV 编号 PYSEC-2026-4388、MAL-2026-20101），仓库一度被临时下线、2026-11-30 恢复公开；微软官方建议暂钉在 1.26.0。任何时候采用 MAF 都必须**钉死版本号并校验哈希，绝不浮动安装**，且不得把该事件前的 Star 数当作当前数引用。
- **来源：** 仓库页 https://github.com/microsoft/agent-framework ；MAF 综述 https://www.hivebook.wiki/wiki/microsoft-agent-framework-unified-successor-to-semantic-kernel-autogen ；Magentic 细节 https://github.com/delzubu/agent_framework/blob/HEAD/docs/research/planning_agents/04_microsoft_agent_framework.md ；Star 统计报告 https://www.aiagentsinfo.com/reports/ai-agent-framework-github-stats-december-2026

#### 3.2.3 Mem0 —— mem0ai/mem0（智能体长期记忆层，Mallow 长期陪伴最直接的参考）

- **仓库：** https://github.com/mem0ai/mem0
- **Star / Fork（2026-12-12 抓取）：** 70,363 Star / 8,409 Fork；创建于 2023-06-20；提交 2,687 个；Release 416 个；未归档。第三方 2026-12-11 GitHub API 读数为 70,357 Star，与本次抓取一致。
- **许可证：OSI 开源 Apache-2.0。** 仓库页页眉标注 "Apache License 2.0"，根目录有 `LICENSE` 文件，README 末尾亦写 "Apache 2.0"。
- **最近活跃：** 最新 GitHub 发布为 **ts-v3.3.1（2026-09-25）**，Python 包 `mem0ai` 2.2.1 同日；托管平台侧 2026-12-04 仍有功能变更（搜索默认隐藏被取代的记忆）。即：开源库发布节奏放缓（近两个半月无新 tag），但项目未停更。
- **它是干嘛的（据 README）：** 给 AI 助手与智能体加一层长期记忆的基础设施（"The Memory Layer for AI Agents"），在应用与 LLM 之间：对话进来时提取持久事实（用户偏好、需求、历史），下次调用时检索相关事实注入提示词。分三级记忆（User / Session / Agent），提供库（pip/npm）、自托管服务器（docker compose）与托管云三种形态，`memory.add()` / `memory.search()` 两个核心调用。
- **值得借鉴的设计点：**
  1. **记忆三层作用域（User / Session / Agent）+ 事实提取**：不是把对话原样存下来，而是 LLM 读对话后抽成短事实记录。这是 Mallow“记住用户偏好、项目进展、对话习惯”最省 token 的模型，比全文存档更适合桌面端长期陪伴。
  2. **2026 年 4 月新算法：单遍 ADD-only 提取**——一次 LLM 调用、只追加不覆写，辅以实体链接（entity linking）与多信号检索（语义 + BM25 关键词 + 实体匹配融合）及时间感知检索（temporal reasoning）。README 明确说该算法在 LoCoMo 92.5、LongMemEval 94.4。对方舟“经验沉淀”的启示：**追加式事实 + 实体链接 + 时间排序**，比“覆盖式更新”更抗遗忘、更可审计。
  3. **自托管优先的部署分层**：库 → 自托管服务器 → 托管云，且自托管默认开启鉴权。这与 Marguerite“本地优先 + BYOK”完全同向：记忆库可以先以本地库形态跑在用户机器上。
  4. **Agent Skills 机制**：官方提供 `mem0` / `mem0-integrate` 等 Skill，让编码智能体按测试优先的流程把记忆接进已有仓库——这正是协作方舟 Skill 系统的同类做法，可对照其 Skill 粒度设计。
- **与 Marguerite 的相关模块：** Mallow 桌宠（核心：长期陪伴记忆、偏好沉淀）、协作方舟（经验沉淀：每次任务的事实/教训以 ADD-only 方式追加）、本地优先 + BYOK（自托管形态）、MCP（Mem0 提供 MCP 接入形态）。
- **许可红线：** Apache-2.0，可自由借鉴与引用代码（含商用），须保留声明。**两条诚实提醒：** ① README 自己注明，LoCoMo 92.5 / LongMemEval 94.4 等分数来自**托管平台**（含开源 SDK 没有的专有优化），开源用户“方向相似但数字不完全相同”——引用成绩时不得说成开源版的成绩；② **据 2026-12-11 第三方核查，图记忆（graph memory）已在 v3 从开源版移除，改为托管平台 Custom 套餐专属**（二手）——若方舟需要关系图谱记忆，不能默认 Mem0 开源版自带，须另做方案或核实后再定。
- **来源：** 仓库页 https://github.com/mem0ai/mem0 ；核查页 https://aiagentmemory.org/articles/what-is-mem0-ai/ ；版本对照 https://www.xerj.org/compare/mcp-memory-service-vs-mem0-2026

#### 3.2.4 ReMe —— agentscope-ai/ReMe（本地优先、文件即记忆的自我进化记忆套件，与 Marguerite 契合度最高）

- **仓库：** https://github.com/agentscope-ai/ReMe
- **Star / Fork（2026-12-12 抓取）：** 3,910 Star / 365 Fork；创建于 2024-08-29；提交 1,211 个；Release 83 个；未归档。第三方 2026-12-04 读数为 3,888 Star，与本次抓取一致。
- **许可证：OSI 开源 Apache-2.0。** 仓库页页眉标注 Apache-2.0，根目录有 `LICENSE` 文件，README 末尾亦写 "open source under the Apache License 2.0"。
- **最近活跃：** 最新发布 **v0.4.2.3（2026-11-17）**；最近推送 **2026-12-10**（第三方）；README 更新栏显示 2026-11 发布 HoMe 插件、2026-10 上线多模态记忆与上下文压缩，ReMe5（Proactive Runtime）计划 2026 年底发布。
- **它是干嘛的（据 README）：** 阿里巴巴 AgentScope 团队出品的“本地优先、自我进化的个人知识库”记忆套件（Memory Management Kit for Agents）。口号 "Memory as File, File as Memory"：把对话与外部资料逐步沉淀为可读、可编辑、可搜索、带 wikilink 互联的 Markdown 记忆；多个智能体（QwenPaw、Claude Code、Codex、OpenClaw 等）可共享同一本地工作区，通过 CLI / HTTP / MCP / Python API 接入；默认跑成本地服务（127.0.0.1:2333），工作区默认在 `./.reme`。
- **值得借鉴的设计点（本批最值得细读）：**
  1. **记忆即文件**：持久记忆就是带 frontmatter 与 wikilink 的普通 Markdown，用户与智能体都能用熟悉工具检查、编辑、移动、备份；索引与生成元数据在 `metadata/` 下，**全部可重建**，文件才是唯一事实源。这与 Marguerite“本地优先、文件化工作日志、用户数据归用户”几乎一一对应，且比向量数据库更适合桌面端：用户能直接打开记忆文件检查 Mallow 记住了什么——**可审计性就是信任**。
  2. **四层工作区 + 记忆生命周期**：`session/`（对话源记录 JSONL）→ `daily/`（每日事实与摘要）→ `digest/`（长期记忆，分 personal / procedure / wiki 三类），流水线为 capture → index → consolidate → recall：`auto_memory`（自动蒸馏事实）、`auto_resource`（外部文件转记忆卡）、`auto_index`（BM25 + 可选向量 + RRF 融合检索）、`auto_dream`（定期从最近两天变更中提炼至多 5 条可复用单元，写入/佐证/修正 digest 节点）。——这就是“自我进化”的可落地形态：**睡眠式巩固（dream）+ 效用式剪枝**，且 `digest/procedure/` 正好是协作方舟“经验资产”的安放处。
  3. **Proactive Runtime（ReMe5 预告）**：以文件记忆为核心的事件/时间触发智能体，跟踪任务、记录新进展、到点提醒用户；但 `proactive_read` 被明确限定为“只读兴趣主题、不自行上网、不发通知、不改知识库，是否行动由宿主智能体决定”。这种“主动但克制”的边界设计，值得 Mallow 桌宠照搬：桌宠可以主动提醒，但**行动权始终在用户/主智能体手里**。
  4. **上下文压缩（decision-model context compaction）**：按“对下一步行动的价值”给旧工具调用打分，保留受保护历史，返回可恢复的压缩方案（2026-10 更新）。对应 Marguerite 三模式长会话的上下文膨胀问题。
  5. **跨智能体共享同一记忆工作区**：个人助手、编码智能体可共享同一本地工作区，且仓库内含 `rust/` 目录（有 Rust 引擎组件）——对 Rust 核心的 Marguerite 而言，这是四个项目里唯一在记忆层就考虑到 Rust 的。
  6. **研究根基**：同名论文《Remember Me, Refine Me: A Dynamic Procedural Memory Framework for Experience-Driven Agent Evolution》已被 Findings of ACL 2026 接收，提出三机制：多面蒸馏（成功模式 + 失败触发 + 对比洞察）、场景自适应复用、效用式精炼（自动增补有效记忆、剪掉过时记忆）；实验称配 ReMe 的 Qwen3-8B 超过无记忆的 Qwen3-14B。另有后续 HoMe 插件（用评估反馈自动优化记忆系统，README 称 LongMemEval +2.8pp、BEAM 1M +5.4pp、查询 token 平均降 59.2%/40.7%——**为仓库自述成绩，未独立复现**）。
- **与 Marguerite 的相关模块：** Mallow 桌宠（核心：长期陪伴记忆、睡眠巩固、主动提醒）、协作方舟（核心：`digest/procedure/` = 经验资产沉淀；`auto_dream` = 定期复盘机制）、本地优先 + BYOK（核心：文件即记忆、默认本地服务、无向量库也能跑 BM25）、生态造血（记忆文件可随用户同步/分享，是“用户生产内容”的载体之一）。
- **许可红线：** Apache-2.0，可自由借鉴与引用代码（含商用）。注意三点：① 社区尚小（3.9k Star），且**经历多次重写**（MemoryScope → 0.2 → 0.3 → 如今的文件式设计，ReMe5 又在路上），直接依赖需评估接口稳定性，**借鉴设计比照搬代码更稳妥**；② README 示例 `.env` 默认指向 DashScope（阿里）兼容端点，接入时须按 BYOK 改为用户自带模型；③ 仓库自述的 benchmark 提升（HoMe、LongMemEval 89.4% 等）均为项目方自测口径，未独立验证，引用时须注明来源。
- **来源：** 仓库页 https://github.com/agentscope-ai/ReMe ；论文 https://arxiv.org/html/2512.10696v1/ ；文档站 https://reme.agentscope.io （README 内链，本文未逐页打开）

---

### 3.3 方向三：SKILL.md 声明式技能系统 / MCP 扩展 / 技能市场（C 路）

#### 3.3.1 anthropics/skills —— Anthropic 官方示例技能库（SKILL.md 的事实标准参考实现）

- **仓库：** https://github.com/anthropics/skills
- **Star / Fork（2026-12-12 抓取）：** 207,087 Star / 24,256 Fork；Watchers 1,252；Commits 66；Releases 0；创建于 2025-09-22
- **许可证：无仓库级 LICENSE 文件，须逐技能核实——严格分类为“按技能分许可”，不是单一 OSI 许可。** README 原文：“Many skills in this repo are open source (Apache 2.0)”；docx / pdf / pptx / xlsx 四个文档技能自 2026-11-06 PR #2146（commit `2c5958e`）起也改为 Apache-2.0，各带 `LICENSE.txt`。仓库根目录只有 `README.md` 与 `THIRD_PARTY_NOTICES.md`，GitHub 未给整库定许可证。**不要把整库当作 Apache-2.0 引用。**
- **最近活跃：最后提交 2026-12-04**（commits 页首条：“Update claude-api skill: harness audit, vision, and SDK examples (#2335)”；其后 2026-12-01、2026-11-16 均有提交）
- **它是干嘛的（以 README 为准）：** Anthropic 的 Claude 技能示例库。每个技能是自带 `SKILL.md`（指令 + 元数据）的文件夹，可再带脚本与参考资料，Claude 按任务动态加载。覆盖创意设计、开发技术、企业沟通与文档技能（docx/pdf/pptx/xlsx），另含 `spec/`（Agent Skills 规范）与 `template/`（技能模板）。
- **值得借鉴的设计点：**
  - **Frontmatter 极简 + 渐进披露：** 只强制 `name`（小写、连字符）与 `description` 两个字段；正文是指令、示例与指南。规范层面是三段式渐进披露：启动时只加载 name+description（发现）→ 任务匹配才读全文（激活）→ 执行时才加载 scripts/references（执行）。这正是协作方舟应抄的底座：技能目录常驻内存的只是“名片”，不是全文。
  - **技能即文件夹、可组合：** `SKILL.md` + `scripts/` + `references/` + `assets/` 的结构，Marguerite 的 Video/Coding/Office 三模式技能包可直接套用同一目录结构。
  - **Plugin marketplace 分发：** `/plugin marketplace add anthropics/skills` 后 `/plugin install document-skills@anthropic-agent-skills` / `example-skills@anthropic-agent-skills`，即“仓库 = 市场源、插件 = 分组安装单元”。skillsHub 可照此做“仓库源 + 分组包”两级安装。
  - **文档技能是重点参照：** docx/pdf/pptx/xlsx 四技能是 Claude 生产级文档能力的参考实现，直接对标 Marguerite 的 Office 模式（企业文档、竞赛 PPT、科研论文）。
- **与 Marguerite 哪个模块相关：** 协作方舟（Skill 系统格式与模板第一参照）、Office 模式（docx/pptx/xlsx 技能）、Coding 模式（mcp-builder、frontend-design、webapp-testing 技能）、MCP（内含 mcp-builder 技能，教智能体生成 MCP 服务器）。
- **许可红线：** 思路（SKILL.md 格式、渐进披露、文件夹结构）可自由借鉴——格式本身是开放标准（agentskills.io）。代码/文本：**只引用明确带 Apache-2.0 `LICENSE.txt` 的技能**，且须保留许可与署名；无许可文件的技能不得直接复制粘贴；README 另有免责声明——“仅供演示与教育目的”，生产使用前须自行充分测试。
- **来源：** 仓库页 https://github.com/anthropics/skills ；提交页 https://github.com/anthropics/skills/commits/main（最后提交 2026-12-04）；转 Apache-2.0 的 PR https://github.com/anthropics/skills/pull/2146

#### 3.3.2 vercel-labs/skills —— skills.sh 的 CLI（`npx skills`，技能的“包管理器”）

- **仓库：** https://github.com/vercel-labs/skills
- **Star / Fork（2026-12-12 抓取）：** 43,250 Star / 3,861 Fork；Watchers 145；Commits 796；Releases 59；创建于 2026-01-14
- **许可证：OSI 开源 MIT。** GitHub 仓库页标注 MIT License；已打开 LICENSE 文件核实全文为标准 MIT 文本：https://github.com/vercel-labs/skills/blob/main/LICENSE
- **最近活跃：活跃，但精确最后提交日期未核实**（见附录 B）。仓库页当前 commit `d6a9216`；commits 页本次抓取未显示日期，但列出的 PR 号已到 #3027、#3031，且 Releases 页有 59 个版本、含安全加固类近期改动（如 `feat(security): unify audit details… --bypass-audit` #2919）。只能说“截至 2026-12-11 仍在高频提交”，不可写具体日期。
- **它是干嘛的（以 README 为准）：** 开放 Agent Skills 生态的 CLI。`npx skills add vercel-labs/agent-skills` 可从 GitHub/GitLab/本地路径发现、安装、管理可复用的技能指令集，面向 Claude Code、Cursor、Codex、GitHub Copilot、Windsurf 等 79 个 agent（README 写“OpenCode、Claude Code、Codex、Cursor, and 75 more”）；配套目录站 skills.sh。
- **值得借鉴的设计点（本路含金量最高的一个，直接对标 skillsHub）：**
  - **安装 / 版本 / 锁定三件套：** `skills add / list / check / update / remove / init`；项目安装记录进 `skills-lock.json`，提交后可用 `skills install` 在别机/CI 恢复；锁文件 v2 为每个技能算 `computedHash`（SHA-256，覆盖安装文件、排除 `.git` 等），并记录来源 commit，`--frozen-lockfile` 可按锁定的 commit 精确恢复。**Marguerite 的 skillsHub 若要“可复现、可回滚”，应直接抄这套 lockfile + hash 方案，而不是只存版本号。**
  - **不安装也能用：** `npx skills use <source>@<skill> --agent claude-code`，生成提示词或直接拉起 agent；对应 Marguerite 桌面端“试用技能不落地”的场景。
  - **npm 包同步：** `npx skills sync` 把 npm 包内附带的技能说明链接进项目，随依赖一起更新；即“技能随代码包走”，对 Marguerite 的能力包（capability packs）分发有直接参考价值。
  - **安全审计前置：** 安装/更新流程内置安全审计（audit），有 `--bypass-audit` 显式绕过选项与持旗更新（flagged updates 须用户同意才继续）。**这是 skillsHub 必须抄的：第三方技能默认要过审，绕过须显式确认，绝不能静默安装。**
  - **多 agent 适配：** CLI 自动检测已安装的 agent 并选择安装路径（`.agents/skills/` 等），一次安装、多端可用；Marguerite 的 Video/Coding/Office 三模式 + 桌面端/App/官网多端，可借鉴“一份技能、多目标路径”的安装矩阵。
  - **遥测可关：** 匿名用量采集，`DISABLE_TELEMETRY=1` / `DO_NOT_TRACK=1` 可关闭；本地优先 + 隐私立场与 Marguerite 一致。
- **与 Marguerite 哪个模块相关：** 协作方舟（技能安装/版本/锁定机制）、skillsHub（分发底座第一参照）、本地优先 + BYOK（本地安装、无须常驻云端注册表）、生态造血（为日后技能市场抽成/付费包留出“锁文件 + 版本 + 审计”的技术位）。
- **许可红线：** MIT，可自由借鉴思路与引用/改写代码（含商用），条件是保留版权与许可声明。注意：MIT 只覆盖本仓库 CLI 代码，**不覆盖它分发的第三方技能**——每个被安装技能的许可须另行核查。
- **来源：** 仓库页 https://github.com/vercel-labs/skills ；LICENSE https://github.com/vercel-labs/skills/blob/main/LICENSE ；Releases https://github.com/vercel-labs/skills/releases

#### 3.3.3 modelcontextprotocol/registry —— MCP 官方 Registry（MCP 服务器的“应用商店”源记录）

- **仓库：** https://github.com/modelcontextprotocol/registry
- **Star / Fork（2026-12-12 抓取）：** 7,559 Star / 1,076 Fork；Watchers 82；Commits 913；Releases 61；创建于 2025-02-05
- **许可证：GitHub 元数据显示 License: Other (NOASSERTION)，但 LICENSE 文件本身已核实，分类为 OSI 开源 Apache-2.0（带过渡说明）。** LICENSE 文件开头明确写着：MCP 项目正从 MIT 向 Apache-2.0 过渡，新代码与规范贡献按 Apache-2.0，文档（规范除外）按 CC-BY-4.0；未明确同意重新许可的旧 MIT 贡献仍按 MIT。引用代码时以 Apache-2.0 为主，须注意个别旧文件可能仍是 MIT。
- **最近活跃：活跃，精确最后提交日期未核实**（commits 页本次抓取未显示日期）。可核实的是：Releases 页最新为 v1.8.25（changelog 为 v1.8.24…v1.8.25），含“Add moderation history, sweep review and exact package removal”；README 记载 API 于 2025-10-24 进入 v0.1 冻结、2025-09-08 预览上线。截至 2026-12-11 仍在发布新版本。
- **它是干嘛的（以 README 为准）：** MCP Registry 为 MCP 客户端提供 MCP 服务器列表，“像 MCP 服务器的应用商店”。发布者用 `mcp-publisher` CLI 提交 `server.json`，注册表只存元数据（不托管代码，包仍在 npm/PyPI/Docker Hub 或远端 URL）；客户端据此发现与安装服务器。
- **值得借鉴的设计点：**
  - **命名空间所有权验证（核心机制）：** 发布 `io.github.<user>/<server>` 须以该 GitHub 身份登录或经 GitHub Actions OIDC；发布 `me.adamjones/<server>` 须用 DNS 或 HTTP 质询证明拥有域名。这是 Marguerite MCP 预置目录最该抄的：**不做中心化人工审核，改为“域名/GitHub 身份即所有权”**，低成本防冒名。
  - **只存元数据、不托管代码：** 注册表本身很轻，包的分发复用 npm/PyPI/Docker Hub；Marguerite 的 MCP 目录同样不应自建代码托管，只做索引 + 校验。
  - **安全是分层责任：** 内置 OSV.dev 恶意软件检查（发布时 + 每日扫描），但 README/二手比较文章均说明注册表只移除恶意软件/垃圾/损坏条目，**不做深度安全背书**；下游目录与客户端再做各自的扫描与评级。Marguerite 接入第三方 MCP 时应同样分层：官方注册表查身份 → 本地再做沙箱/审计。
  - **API 冻结策略：** v0.1 API 冻结一个月以上再演进 v1，给集成方稳定期；Marguerite 对外发布技能/MCP 接口时可照此做版本冻结承诺。
  - **发布不走 PR：** README 明确写着“往仓库提 PR 加 server.json 不会发布你的服务器”，须用 `mcp-publisher` CLI。避免 Marguerite 的贡献者走错通道。
- **与 Marguerite 哪个模块相关：** MCP（预置目录的发现与注册机制第一参照）、本地优先 + BYOK（本地 MCP 服务器也可注册、远程亦可，符合本地优先）、生态造血（Marguerite 自研的 MCP 服务器可上官方 Registry 获得分发，等同免费获客渠道）。
- **许可红线：** 思路（命名空间验证、server.json 元数据模型、只存元数据）可自由借鉴；代码按 Apache-2.0（个别旧文件 MIT）引用，须保留许可与署名、修改处留声明；商标不在 Apache-2.0 授权内，不得冒用 MCP 官方名义。
- **来源：** 仓库页 https://github.com/modelcontextprotocol/registry ；LICENSE https://github.com/modelcontextprotocol/registry/blob/main/LICENSE ；Releases https://github.com/modelcontextprotocol/registry/releases（最新 v1.8.25）

#### 3.3.4 openclaw/clawhub —— OpenClaw 官方技能 + 插件注册表（最接近 skillsHub 完整形态的开源实现）

- **仓库：** https://github.com/openclaw/clawhub
- **Star / Fork（2026-12-12 抓取）：** 9,582 Star / 1,495 Fork；Watchers 59；Commits 3,954；创建于 2026-01-03
- **许可证：OSI 开源 MIT。** GitHub 仓库页标注 MIT License；README 徽章亦为 MIT。
- **最近活跃：最新发布 0.28.0，2026-12-09**（Releases 页首条，含 ClawScan 0.4.0、SkillSpector 2.13.7 等更新）；另有二手快照称 2026-12-06 有推送、2026-12-10 Star 数 9,582，与本次抓取一致。活跃度可确认。
- **它是干嘛的（以 README 为准）：** OpenClaw 的公开技能注册表：发布、版本管理与搜索文本型 agent 技能（一个 `SKILL.md` 加配套文件），支持向量搜索与管理审核；同时提供 OpenClaw 原生插件（代码插件、bundle 插件）与整包 Agent Template 的包目录。配套站 clawhub.ai，CLI 为 `clawhub`。
- **值得借鉴的设计点（skillsHub 的端到端参照）：**
  - **版本化发布：** `clawhub skill publish <path>`，带 changelog 与标签（含 `latest`）；版本历史、日期、tag 与下载均可查。对应 skillsHub“技能有版本、可回滚”。
  - **安装冻结（pin）：** `clawhub pin <skill>`，被 pin 的本地安装不会被更新或强制重装覆盖；与 vercel 的 lockfile 思路互补，一个是本地锁、一个是注册表侧版本钉。
  - **改名/合并不断链：** 所有者改名后旧 slug 保留为重定向别名；合并重复技能时源条目隐藏并重定向到 canonical 目标。**这是技能市场最容易忽略的治理细节，skillsHub 应在设计之初就抄。**
  - **安全扫描进发布门禁：** `metadata.openclaw.requires` 在 frontmatter 中声明所需环境变量与二进制；ClawHub 的安全分析会把声明与实际行为对照检查，中等发现保持可见、高危/恶意进可疑过滤；0.28.0 采用已鉴定的 ClawScan 0.4.0 与 SkillSpector 2.13.7。**即“声明即契约，扫描即验真”，比单纯跑杀毒更贴合技能（文本 + 脚本）的风险模型；Marguerite 的技能沙箱可照此做“前置声明 + 行为对照”。**
  - **软删除与权限分级：** 上传的技能用软删除/恢复，硬删除仅管理员；卸载只删本地安装。适合社区市场的内容治理。
  - **向量搜索：** 用 OpenAI embeddings（`text-embedding-3-small`）+ Convex 向量搜索替代关键词搜索，技能发现按语义匹配。注意其后端是 Convex 云服务 + GitHub OAuth，非纯本地——Marguerite 若抄搜索体验，须换成本地向量方案以保本地优先。
  - **遥测最小化：** 仅在登录后 `clawhub install` 时统计安装量以算排行榜，`CLAWHUB_DISABLE_TELEMETRY=1` 可关。
- **与 Marguerite 哪个模块相关：** 协作方舟（技能发布/版本/pin/改名合并全流程）、skillsHub（最完整的开源对标：注册表 + CLI + 扫描 + 治理）、生态造血（其“包目录 + Template 整包”提示 skillsHub 可从单技能扩展到整包 agent 模板，但**本次未在其 README 中找到抽成/付费上架机制**，见附录 B）、Mallow 桌宠（Template 整包思路可用于“桌宠 + 技能”打包分发）。
- **许可红线：** MIT，可自由借鉴思路与引用/改写代码（含商用），须保留版权与许可声明。注意：MIT 只覆盖 ClawHub 本身代码，**不覆盖注册表上他人发布的技能**——每个技能的许可须另查；其向量搜索依赖 OpenAI embeddings，照搬即引入外部 API 依赖，与 Marguerite 本地优先冲突，须替换。
- **来源：** 仓库页 https://github.com/openclaw/clawhub ；Releases https://github.com/openclaw/clawhub/releases（0.28.0，2026-12-09）

---

### 3.4 方向四：端侧小模型 + 本地语音 + 隐私编程智能体（D 路）

#### 3.4.1 Moondream —— m87-labs/moondream（端侧小视觉语言模型）

- **仓库：** https://github.com/m87-labs/moondream
- **Star / Fork（2026-12-12 抓取）：** Star 10,184 / Fork 801；Watchers 61；Commits 322；创建于 2023-12-29；默认分支 main；当前提交 `6eccfceaf1aaff804a67cd157193a6f744fa2bdc`
- **许可证：代码仓库 Apache-2.0（OSI 开源）。** 仓库页明确标注 `License: Apache License 2.0 (Apache-2.0)`，根目录有 `LICENSE` 文件。
- **最近活跃时间：未核实到精确日期。** 本次打开的 commits 页文本未显示提交日期（只显示提交标题与哈希），故不编造日期。只能确定仓库未归档、仍在维护，README 仍以 Moondream 2B / 0.5B 为主线。
- **它是干嘛的（以 README 为准）：** “a tiny vision language model that kicks ass and runs anywhere”，高效开源视觉语言模型，体积小、可跑在多种设备上。提供两个变体：Moondream 2B（通用图像理解：caption、VQA、目标检测）与 Moondream 0.5B（为边缘设备优化的蒸馏目标）。可本地运行，也可走云端；另有 `recipes/`（如 promptable video redaction、内容审核、注视检测）。
- **值得借鉴的设计点：**
  - **端侧形态与体积：** 2B 主力 + 0.5B 边缘档两档，0.5B 明确写为“distillation target for edge devices”；二手资料称 FP16 约 5.2GB 显存、另有 llama.cpp 移植，但这两点本次未在仓库页原文中核实，仅供参考。
  - **能力组合独特：** 同一模型覆盖 caption / query / detect / point 四种模式（图像描述、视觉问答、目标检测、指物定位），对 Marguerite 的 Video 模式（分镜/镜头理解、画面元素定位）与 Office 模式（文档、图表、截图理解）都有直接复用价值。
  - **中文支持：未核实。** README 未提中文；未找到中文评测或中文权重说明，须另行实测，不可默认可用。
- **与 Marguerite 哪个模块相关：** Video 模式（视频/分镜画面理解、镜头元素定位）、Office 模式（截图/文档图像理解）、本地优先 + BYOK（离线视觉理解，不依赖云端 VLM）、Mallow 桌宠（看屏/看图能力，如识别用户屏幕内容再回应）。
- **许可红线：**
  - **必须分代看，切勿混用：Moondream 1/2 的代码与权重为 Apache-2.0，可商用；Moondream 3 完全不同。** HF 上 `moondream/moondream3-preview` 的 `LICENSE.md` 明确写：权重为 **Business Source License 1.1 + Additional Use Grant（No Third-Party Service）**，Change Date 为首次公开发布后 2 年、届时转为 Apache-2.0；未获另行协议前，不得把模型作为付费托管 API / 托管服务 / 付费 SDK 出售给第三方（与 M87 Labs 付费版竞争的用途）。另有二手资料称 Moondream 3.1（2026-07-07）改用 Moondream Model License 1.0、托管云已于 2026-11-13 关闭、公司被 Prime Intellect 收购——该段未在官方页逐条核实，仅作风险提示。
  - **结论：** 只用 Moondream 2B / 0.5B 走 Apache-2.0 路线；Moondream 3/3.1 不要直接引入 Marguerite 的付费产品或对外服务，须先拿到书面商业许可或等转 Apache-2.0。
- **来源：** 仓库页 https://github.com/m87-labs/moondream ；LICENSE https://github.com/m87-labs/moondream/blob/main/LICENSE（仓库页根目录列出 `LICENSE` 文件，本次未逐行打开该文件文本）；Moondream 3 权重许可（HF）https://huggingface.co/moondream/moondream3-preview/blob/main/LICENSE.md

#### 3.4.2 Kokoro-82M —— hexgrad/kokoro（本地 TTS 推理库，82M 参数）

- **仓库：** https://github.com/hexgrad/kokoro（推理库；权重在 HF `hexgrad/Kokoro-82M`）
- **Star / Fork（2026-12-12 抓取）：** Star 10,741 / Fork 1,231；Watchers 76；Commits 71；创建于 2025-01-10；默认分支 main；当前提交 `dfb907a02bba8152ca444717ca5d78747ccb4bec`；Releases 0、Tags 0
- **许可证：代码库 Apache-2.0（OSI 开源）**，仓库页明确标注；权重亦为 Apache-2.0（README 原文：“With Apache-licensed weights, Kokoro can be deployed anywhere from production environments to personal projects”）。**但须分别记：** 推理代码、权重、依赖三者许可不同，见红线。
- **最近活跃时间：最后提交 2025-08-06**（commits 页首条 “Enable Python 3.13 (#244)” 与 “Bugfix/crash loading voice (#248)”，日期 2025-08-06；此前为 2025-07-26）。**即主库已约 4 个月无新提交，处于低活跃/维护放缓状态**，但模型本身已定型（v1.0 发布于 2025-01-27）。
- **它是干嘛的（以 README 为准）：** Kokoro-82M 的推理库（`pip install kokoro`），82M 参数的开源权重 TTS 模型，“despite its lightweight architecture, it delivers comparable quality to larger models while being significantly faster and more cost-efficient”。`KPipeline` 按语言码选管线、按音色名选音色，输出 24kHz 音频，可逐句生成并写 WAV。
- **值得借鉴的设计点：**
  - **端侧体积与本地链路：** 仅 82M 参数；社区 GGUF 版 `kokoro-82m-q8_0.gguf` 134.78 MiB、F16 版 156.14 MiB（HF `simonfxr/kokoro.cpp-GGUF` 页，二手来源），另有 LiteRT 单文件包 295 MB、峰值内存约 0.35GB（HF `litert-community/Kokoro-82M` 页，二手来源）——**GGUF/LiteRT 的具体数字本次未在 hexgrad/kokoro 仓库页核实**，只作选型线索。主链路为 PyTorch + `misaki` G2P，另有 `kokoro.js`（WASM/JS）目录，适合桌面端先以 ONNX/GGUF 形态集成，而非直接绑 PyTorch。
  - **中文支持：明确支持普通话。** README 高级用法列出 `'z' => Mandarin Chinese: pip install misaki[zh]`，并给出中文示例句。另有 8 种语言、54 个音色（v1.0，HF 模型卡，二手来源）。
  - **对 Marguerite 的价值：** Mallow 桌宠的本地语音（不用云端 TTS、无按字符计费）、Video 模式旁白/配音、Office 模式朗读。82M 体积是“桌宠常驻语音”最现实的档位之一。
- **与 Marguerite 哪个模块相关：** Mallow 桌宠（本地发声）、Video 模式（旁白/音效配音链路的上游语音）、本地优先 + BYOK（离线 TTS，零云端调用）、生态造血（语音不产生持续云端成本）。
- **许可红线：**
  - 代码 Apache-2.0、权重 Apache-2.0，可借鉴思路、可引用代码、可商用部署。
  - **依赖陷阱：** README 明确依赖 `espeak-ng`（用于英文 OOD 回退及部分非英文语言）；HF 模型卡注明“GPLv3 dependency in espeak-ng”，推理代码本身 MIT（源自 StyleTTS2）。**若把 espeak-ng 随 Marguerite 闭源发行，须单独做 GPL 合规评估（或改用 LiteRT 版自带 G2P、避开 espeak-ng——该替代方案本次未在官方仓库核实，只作方向提示）。**
  - 另注意 HF 模型卡提醒有假冒网站（kokorottsai_com、kokorotts_net 等），只从官方 HF / GitHub 取权重。
- **来源：** 仓库页 https://github.com/hexgrad/kokoro ；LICENSE https://github.com/hexgrad/kokoro/blob/main/LICENSE（仓库页根目录列出 `LICENSE` 文件）；权重 HF 页 https://huggingface.co/hexgrad/Kokoro-82M ；GGUF 版（社区，二手）https://huggingface.co/simonfxr/kokoro.cpp-GGUF

#### 3.4.3 sherpa-onnx —— k2-fsa/sherpa-onnx（本地语音全家桶运行时，与 Kokoro 互补）

- **仓库：** https://github.com/k2-fsa/sherpa-onnx
- **Star / Fork（2026-12-12 抓取）：** Star 16,583 / Fork 2,002；Watchers 121；Commits 2,383；Releases 201、Tags 204；创建于 2022-09-01；默认分支 master；当前提交 `7fd561790ecf1a9f112e1e495ba87c200d3cd44f`
- **许可证：Apache-2.0（OSI 开源）**，仓库页明确标注，根目录有 `LICENSE` 文件。
- **最近活跃时间：** 仓库页当前提交后仍有大量提交；第三方同步页（Ecosyste.ms）记录 Last Pushed **2026-11-20T08:28:15Z**；本次打开的 releases 页顶部为 v2.0.4 之后的版本（涉及 PR #4281–#4393，如 ZipVoice、Kokoro 标点修复、Rust API 扩展），commits 页首条为 “Add Modelship to 'Projects using sherpa-onnx' (#4459)”。**精确的最新提交/发布日期在抓取文本中未显示日期，故只写下限 2026-11-20，之后仍在活跃为有 PR 编号佐证但日期未核实。**
- **它是干嘛的（以 README 为准）：** “Speech-to-text, text-to-speech, speaker diarization, speech enhancement, source separation, and VAD using next-gen Kaldi with onnxruntime without Internet connection”，支持嵌入式、Android、iOS、HarmonyOS、树莓派、RISC-V、RK NPU、Ascend NPU、x86_64 服务器、WebSocket 服务/客户端，支持 12 种编程语言。README 明确：“This repository supports running the following functions **locally**”——ASR（流式/非流式）、TTS、说话人分离/识别/验证、语种识别、音频标签、VAD、语音增强、关键词唤醒、声源分离、强制对齐。
- **值得借鉴的设计点：**
  - **本地链路最完整：** 一个 C++ + ONNX Runtime 运行时同时覆盖 STT + TTS + VAD + 说话人分离，不用为每个能力各接一个 Python 服务；Python 包约 11MB 核心轮子（第三方教程称 `sherpa-onnx-core` 约 11MB，二手来源），CPU 即可跑，RTF 可到 0.02–0.05（第三方教程实测值，未在仓库页核实）。
  - **与 Marguerite 技术栈高度契合：** README 明确支持 **Rust**（12 种语言之一）、**Tauri**（单独列出 Supported frameworks：Tauri，含 `tauri-examples/` 目录与预编译 Tauri demo）、WASM；Rust API 近期仍在扩展（如 Rust 离线说话人分离进度回调、Rust API 的 serde 支持）。这意味着可直接以 Rust 绑定接进 Marguerite 的 Rust 核心 + Tauri 桌面端，而不必另起 Python sidecar。
  - **中文支持：强。** README 的 HF Spaces 表列出：Zipformer 中英实时识别、Paraformer 中英、Paraformer-large 中英粤、SenseVoice 中英韩日粤、WenetSpeech 训练的中文件 Zipformer、TeleSpeech 多方言、Matcha 中文 TTS、ZipVoice 中英变声/克隆。预训练模型表亦列 `sherpa-onnx-streaming-zipformer-bilingual-zh-en-2023-02-20`（中英）、`sherpa-onnx-streaming-zipformer-zh-14M-2023-02-23`（中文，适合 Cortex A7 CPU）。
  - **与 Kokoro 的关系：** sherpa-onnx 是运行时框架，Kokoro 是可装进它的 TTS 模型之一——releases 页多处提到 Kokoro（如 “Fix Kokoro trailing punctuation”、“Add English Piper/Kokoro lexicon generator”）。两者不重复：Kokoro 解决“音色/音质”，sherpa-onnx 解决“STT+TTS+VAD 的统一本地运行时”。
  - **音效方向：** 本仓库**没有**神经网络音效生成（text-to-SFX）能力；声源分离/音频标签可作视频后期辅助，但 Video 模式的 SFX 生成须另找方案（见附录 C 中的 Woosh / Earshot）。
- **与 Marguerite 哪个模块相关：** 本地优先 + BYOK（核心语音层：离线 STT/TTS/VAD）、Mallow 桌宠（语音唤醒、本地对话、说话人识别）、Video 模式（字幕生成、强制对齐词级时间戳、语音增强）、Coding/Office 模式（语音输入、会议/语音转文字）。
- **许可红线：**
  - **框架代码 Apache-2.0，可借鉴、可引用、可商用。**
  - **模型权重须逐个核查：** sherpa-onnx 本身是运行时，不自带权重；每个预训练模型（Zipformer、Paraformer、SenseVoice、Whisper、Kokoro、Matcha 等）各有自己的模型卡与许可证，README 未统一担保。本次未逐个打开模型 LICENSE，**接入任一模型前必须先读其模型卡许可**（例如部分模型可能为非商业或需署名）。另有个别模型在 releases 说明中被标注 CC-BY-4.0（如 PocketTTS），须按模型逐个确认。
- **来源：** 仓库页 https://github.com/k2-fsa/sherpa-onnx ；LICENSE https://github.com/k2-fsa/sherpa-onnx/blob/master/LICENSE（仓库页根目录列出 `LICENSE` 文件）；预训练模型总览（README 内链）https://k2-fsa.github.io/sherpa/onnx/pretrained_models/online-transducer/index.html ；Tauri 示例目录 https://github.com/k2-fsa/sherpa-onnx/tree/master/tauri-examples

#### 3.4.4 OpenCode —— anomalyco/opencode（隐私优先本地编程智能体 + 审批机制）

- **仓库：** https://github.com/anomalyco/opencode（原 `sst/opencode`，现已迁移至 anomalyco 组织，旧地址重定向）
- **Star / Fork（2026-12-12 抓取）：** Star 232,516 / Fork 31,870；Watchers 882；Commits 24,728；Releases 916、Tags 1,192；创建于 2025-04-30；默认分支 dev；当前提交 `3db2609c0ae54ce8df5301ec43bc7d99aa80d17a`
- **许可证：MIT（OSI 开源）**，仓库页明确标注，根目录有 `LICENSE` 文件。
- **最近活跃时间：** 非常活跃。Releases 页顶部为 `opencode-native` 预览版（Rust 编写的终端客户端，内含 opencode 2.5.1 服务端）；第三方复核（2026-12-04）钉住 v2.4.4（发布于 2026-12-03 00:37 UTC，npm `@opencode/cli@2.4.4`，MIT，含 npm provenance），v2.4.3 发布于 2026-11-29。**Releases 页抓取文本未显示各版本日期，故 v2.4.4/v2.4.3 的日期以该第三方复核为准，未在官方 releases 页逐条核实日期。**
- **它是干嘛的（以 README 为准）：** “The open source AI coding agent”，终端 UI + 桌面 App（Beta）+ Web 配对（`opencode pair`）三形态。内置两个 agent：**build**（默认，全权限开发）与 **plan**（只读分析/探索，默认拒绝文件编辑、bash 须先问权限），另有 general 子 agent。支持 75+ provider（经 AI SDK）与任意 OpenAI 兼容服务。
- **值得借鉴的设计点（重点：审批与安全机制）：**
  - **三态审批 + 通配规则（官方权限文档已核实）：** 每条权限规则落为 `allow`（直接跑）/ `ask`（等用户决定）/ `deny`（直接拦）。V1 文档示例：`permission: {"*": "ask", "bash": "allow", "edit": "deny"}`，bash 可按命令模式细分（如 `"git *": "allow", "rm *": "deny"`，last-match-wins）。V2 文档（`opencode.ai/docs/permissions`）改为有序 `permissions` 数组，每条含 `action` / `resource` / `effect` 三字段；**无规则匹配时默认 `ask`**；多资源操作中任一 `deny` 即否决、任一 `ask` 即提问；已保存的 `always` 批准为项目级 allow 规则，**永不覆盖已配置的 `deny`**；另有硬 deny 策略层，可把 allow/ask 再翻转为 deny。
  - **审批交互：** `ask` 时客户端可选 once（仅此次）/ always（保存为项目规则）/ reject（拒绝本次及同会话其余待批请求）。另有 `doom_loop`（同一工具调用重复 3 次即触发）与 `external_directory`（触碰工作区外路径）两类安全守卫。
  - **默认策略须注意（V1 与 V2 口径不同）：** V1 文档称多数权限默认 allow，`.env` 读取默认 deny（`*.env` / `*.env.*` deny，`*.env.example` allow）；第三方复核称 V2 官方 SECURITY.md 仍写“本地 agent 不做沙箱”、默认策略为 allow *（仅 `.env` 读取须问）。**V2 基础策略的完整原文本次未完整读到，故只写“默认偏宽松，必须显式收紧”，不写断言式默认值。**
  - **plan/build 双 agent 是 Marguerite 可直接抄的设计：** 先以 plan（只读）出方案、用户确认后再切 build 执行，等价于“改动前确认 + diff 复核”的两段式门禁；另有 `--auto` 模式（自动批准非 deny 请求，deny 仍强制执行），须默认关闭。
  - **本地模型链路（BYOK/本地优先）：** 支持 Ollama / LM Studio / llama.cpp / vLLM 等 OpenAI 兼容本地服务（在 `opencode.json` 中配 `provider` + `baseURL` + 模型 ID，如 Ollama `http://localhost:11434/v1`、LM Studio `http://127.0.0.1:1234/v1`；另有社区 `local` provider 插件可运行时探测本地模型）。工具调用弱的本地小模型须把 `num_ctx` 调到 16k–32k（第三方教程建议，未在官方文档核实）。另有桌面 App（macOS/Windows/Linux）与 Rust 原生终端客户端 `opencode-native`（预览版），与 Marguerite 的桌面端形态可对照。
  - **MCP：** 支持 MCP 服务器连接（V2.4.4 称“版本化 MCP skill 可免问运行”，同时收紧了工作区沙箱约束——该条为第三方复核转述，未在官方 changelog 逐条核实）。
- **与 Marguerite 哪个模块相关：** Coding 模式（核心参考：本地编程智能体 + 审批）、协作方舟（plan→build 两段式可作为“需求分析→开发→测试→验收”中“开发前审批”的模板）、MCP（MCP 服务器接入与 skill 审批）、本地优先 + BYOK（Ollama/LM Studio 本地模型链路，与 Marguerite 的 BYOK 路线一致）。
- **许可红线：**
  - **代码 MIT，可借鉴思路、可引用代码、可商用（含闭源发行，须保留 MIT 声明）。**
  - **模型与密钥不在 MIT 范围内：** 接入的模型（云端或本地权重）各有自己的许可与计费；OpenCode Zen 等免费模型可能记录/训练提示词（第三方文档提醒，须读其条款）。本地 Ollama 模型须另查权重许可。
  - **安全红线（须如实写进汇总）：** OpenCode 官方 SECURITY.md 明确本地 agent **不做沙箱**；默认策略偏宽松；第三方复核（2026-12-04）还提到 CVE-2026-22813（Web UI Markdown 渲染脚本注入可链式调用 PTY 执行命令）与 CVE-2026-22812（本地 HTTP 服务无鉴权 + 宽松 CORS）——**两 CVE 本次未在官方 advisory 页逐条核实，只作风险提示**。Marguerite 若借鉴，必须默认 `*": "ask"`、显式 deny 危险命令（`rm *`、`git clean`、`git reset --hard`、推送/部署类命令）、关闭 `--auto`、限制 `external_directory`，不能照搬默认配置。
- **来源：** 仓库页 https://github.com/anomalyco/opencode ；LICENSE https://github.com/anomalyco/opencode/blob/dev/LICENSE（仓库页根目录列出 `LICENSE` 文件）；官方权限文档 V2 https://opencode.ai/docs/permissions ；官方权限文档 V1 https://opencode.ai/v1/docs/permissions/ ；README（build/plan 双 agent）https://github.com/anomalyco/opencode/blob/dev/README.md

---

### 3.5 方向五：长任务断点续跑 / 检查点恢复 + 个人开发者项目管理 Skill（E 路）

#### 3.5.1 Restate —— restatedev/restate（事件日志重放式持久化执行）

- **仓库：** https://github.com/restatedev/restate
- **Star / Fork：** 4,817 Star / 261 Fork（2026-12-11 21:57 UTC 仓库页实测；创建于 2023-01-04，共 4,960 提交、98 个 Release）
- **许可证：⚠️ 源码可见 / 自定义许可，不是 OSI 开源。** 仓库页 License 栏显示 "Other (NOASSERTION)"；已直接打开 LICENSE 文件核实为 **Business Source License 1.1（BSL 1.1）**：Licensor 为 Restate Software, Inc. / Restate GmbH；附加使用授权（Additional Use Grant）明确禁止用作“Public Restate Platform Service”（即不能向第三方提供可直接调用 Restate API 的托管平台服务）；Change Date 为发布后 4 年，Change License 为 Apache-2.0。LICENSE 原文第 71–75 行自述："The Business Source License … is not an Open Source license." 各语言 SDK 的许可证本轮未逐个核实（二手资料称 TypeScript SDK 为 MIT，见附录 B）。
- **最近活跃：** 仓库 Releases 页首条为 **v1.8.0**（含 Virtual Queues 默认开启、CLI 改为脚本/CI/智能体友好、Service Protocol v7 默认启用等）；多家二手核查页称最新稳定版为 **v1.8.1（2026-10-21）**，热修复 v1.8.1-hotfix.3 发布于 2026-11-20，v1.8.2-preview.1 预发布标签为 2026-12-02。v1.8.1 的日期存在官方页与二手页口径差异，见附录 B。
- **它是干嘛的：** 用 Rust 写的单体二进制服务端 + 多语言 SDK（TypeScript、Java/Kotlin、Python、Go、Rust），把“分布式系统里常见的构建块做成持久化版本”：持久化函数、持久化 RPC/队列、持久化 Promise 与定时器、带键状态（Virtual Object）。README 原话："Restate provides a distributed durable version of your everyday building blocks"，用例包括持久化 AI 智能体、Workflows-as-Code、微服务编排、事件处理、异步任务。
- **值得借鉴的设计点（对照 Marguerite 长任务机制）：**
  - **Journal（执行日志）是恢复机制的核心**：服务端记录每次调用、每步结果与副作用；崩溃后重放 journal，跳过已完成步骤、从断点精确续跑，不重复执行、不重复副作用。官方文档原话："Restate tracks every step … in a journal … replays the journal, skipping completed steps and resuming from exactly where it left off."
  - **状态与执行进度同写**：Virtual Object 的 K/V 状态更新与执行步骤一起记入 journal，"State is never out of sync with the execution"——这正是 Marguerite 长任务“断点续跑后状态不漂移”最需要的语义，比“只存检查点快照”更严。
  - **挂起零成本**：等 Promise/Future（例如等人审批）时用户代码挂起、进程可释放，恢复时由 promise 解析唤醒；另有 Durable Promise/Timer、幂等键去重、Sagas 补偿模式（失败时撤销已做操作）。
  - **可观测性**：内置 UI/CLI 可检查每次调用的 journal 与重试，自动生成 OpenTelemetry 追踪；v1.8.0 的 CLI 新增 `invocations journal`（检查并解码 journal）、`--json` 与 `--dry-run/--yes`，明确面向“脚本、CI 与 AI 智能体”。
  - **与 LangGraph/DBOS 的形态差异**：不是应用内嵌的检查点库，而是一个独立的 journal 服务（服务端在调用方与业务服务之间像反向代理/消息代理），SDK 只是薄状态机；业务代码写法几乎不变，靠 `ctx` 对象接入。
- **与 Marguerite 哪个模块相关：** 协作方舟的长任务断点续跑（最直接）；Video 模式的长链路后期任务（脚本→分镜→镜头生成→剪辑，多步、耗时、易中断）；Coding/Office 模式的多步智能体任务；本地优先 + BYOK——Restate 可自托管单二进制部署，不强制走云端，与 Marguerite“服务器能不买就不买、本地优先”相容（但需注意其 BSL 许可限制，见下）。
- **许可红线：** 服务端 BSL 1.1 **不是开源许可**。可以借鉴思路（journal 重放、状态与进度同写、挂起语义、补偿模式这些思想不受许可限制）；**不能把 Restate 服务端代码搬进 Marguerite 闭源发行**；自托管部署供 Marguerite 自身使用在附加授权的明确许可范围内（生产部署、内部部署均明确允许），但**不得基于它向第三方提供可直接调用 Restate API 的托管平台服务**（例如把 Marguerite 官网做成“用户直接提交 Restate 工作流”的公开平台就会踩线，须加抽象层——LICENSE 原文明确写了 GUI/DSL/专有 API 抽象层例外，但边界需法务确认）。各版本 4 年后才转为 Apache-2.0。SDK 若确为 MIT 则引用 SDK 代码相对宽松，但本轮未核实。
- **来源：** 仓库页 https://github.com/restatedev/restate ；LICENSE（BSL 1.1 全文）https://github.com/restatedev/restate/blob/main/LICENSE ；Releases（v1.8.0）https://github.com/restatedev/restate/releases ；持久化执行机制文档 https://github.com/restatedev/docs-restate/blob/HEAD/docs/foundations/key-concepts.mdx

#### 3.5.2 Trigger.dev —— triggerdotdev/trigger.dev（检查点恢复式持久化执行，CRIU 进程快照）

- **仓库：** https://github.com/triggerdotdev/trigger.dev
- **Star / Fork：** **16,946 Star / 1,575 Fork**（2026-12-11 21:57 UTC 仓库页实测；创建于 2022-11-30，共 9,574 提交、736 个 Release）
- **许可证：✅ OSI 开源，Apache-2.0。** 仓库页 License 栏与 README 徽章一致，LICENSE 文件为 Apache License 2.0（Copyright 2023 Trigger.dev）。可商用、可改、可分发，需保留声明。注意：CRIU 检查点能力在文档中标注为 Cloud-only，自托管版不包含该能力（见下）。
- **最近活跃：** **v4.9.7，发布于 2026-12-11**（官方 changelog，Published: 2026-12-11T12:00:00Z；前序 v4.9.6 为 2026-12-10、v4.9.5 为 2026-12-09，发布节奏极密）。v4.9.7 内容：CLI 要求 Node.js 22.22+、`envvars` API 透出 Secret Proxy 变量、部署扫尾修复（一次部署释放所有等待该版本的 run）、会话等待可直接拿到唤醒消息。
- **它是干嘛的：** 用 TypeScript 写后台任务与 AI 智能体的开源平台。README 原话："Trigger.dev is the open-source platform for building AI workflows in TypeScript. Long-running tasks with retries, queues, LLM observability, and elastic scaling." 任务无超时上限；自带重试、队列、幂等、LLM 可观测性、实时流、Human-in-the-loop（waitpoint）、MCP Server 与 agent skills；可托管云端或 Docker/Helm 自托管。
- **值得借鉴的设计点（对照 Marguerite 长任务机制）：**
  - **检查点恢复（Checkpoint-resume），与 Restate 的重放是另一条路线**：代码无需确定性要求；Cloud 端用 **CRIU（Checkpoint/Restore in Userspace）** 对整个容器进程做快照（内存、CPU 寄存器、打开的文件描述符），长等待（`wait.for`、`triggerAndWait`、waitpoint token 等待）时立即检查点并释放并发槽、**等待期间不计费**。这对 Marguerite 的“长任务挂起等人审批/等模型返回”是最省成本的语义。
  - **Waitpoint = 人工审批原语**：在关键决策点以 token 挂起任务，不阻塞工作流；v4.9.7 又修了“被唤醒的会话等待直接拿到唤醒消息”——对应协作方舟“验收门”的挂起/恢复语义。
  - **版本与运行绑定（Atomic deployments + version skew protection）**：每次运行钉在触发它的那个部署版本上，部署新版不影响已在跑的任务；v4.9.7 还修了部署时“扫尾只扫第一批、其余等待的 run 最多等一小时”的 bug。Marguerite 桌面端发版频繁，长任务跨版本续跑正需要这条。
  - **每 run 全链路追踪**：每个 run 有完整 trace 与日志、LLM 调用以 span 形式进 trace（含模型、token、成本、延迟）；还有 TRQL（类 SQL 查询语言）查运行数据、健康报告（Flow/Execution/Liveness 三段 verdict）。
  - **AI 智能体一等公民**：`chat.agent()` 一个任务即一段多轮对话，survives 刷新、部署与崩溃；并自带 MCP Server 与 Skills（教任意编码智能体写任务）。这与 Marguerite 的 MCP 预置目录思路同构。
- **与 Marguerite 哪个模块相关：** 协作方舟长任务机制（最直接，尤其“检查点+人工验收门+跨版本续跑”三件套）；Video 模式长耗时渲染/生成任务（无超时、队列、重试）；MCP 预置目录（它的 MCP Server 与 Skills 设计可参照）；官网/后端任务队列（自托管可用，但注意 CRIU 检查点是 Cloud-only，自托管只能用其任务/重试/队列语义）。
- **许可红线：** Apache-2.0，**思路与代码均可借鉴/引用**，可商用、可改、可闭源分发（保留 Apache 声明与 NOTICE 要求）。红线只有两点：一是 CRIU 进程快照能力是 Trigger.dev Cloud 的托管能力、**不在开源自托管版里**，照抄需自己实现 CRIU 集成；二是托管云端有 SaaS 计费与数据驻留问题，Marguerite 本地优先路线应以自托管或“只借鉴语义、自己实现”为主，不要把核心长任务绑到它家云上。
- **来源：** 仓库页 https://github.com/triggerdotdev/trigger.dev ；官方 changelog（v4.9.7，2026-12-11）https://trigger.dev/changelog/v4-9-7 ；三引擎架构对比（CRIU、重放 vs 检查点、许可对照表）https://vercel.com/i/inngest-vs-triggerdev-vs-temporal ；另一篇 2026 年对比（Trigger.dev 16,849 Star、Apache-2.0、等待超 5 秒即检查点且不计费）https://agentpedia.codes/blog/temporal-vs-inngest-vs-trigger-dev-vs-restate-agents-2026

#### 3.5.3 GitHub Spec Kit —— github/spec-kit（规格驱动开发 SDD）

- **仓库：** https://github.com/github/spec-kit
- **Star / Fork：** **155,168 Star / 13,924 Fork**（2026-12-11 21:57 UTC 仓库页实测；创建于 2025-08-21，共 2,628 提交、253 个 Release）
- **许可证：✅ OSI 开源，MIT。** 仓库页 License 栏为 MIT，README 末尾亦写 "Spec Kit is MIT licensed"。可商用、可改、可闭源分发。
- **最近活跃：** **v1.5.0，发布于 2026-12-09**（第三方核查页一致：v1.5.0 Dec 9, 2026；v1.1.0 在 10 月 2 日，至 v1.5.0 共 26 个版本，发布极频）。v1.5.0 为维护性版本：废弃 Windows PowerShell 5.1、澄清“工作流恢复协调（workflow resume coordination）”文档、修 checklist 生成与 plan 设置。仓库页“Last Updated: 2 days ago”与之吻合。
- **它是干嘛的：** GitHub 官方的开源工具包，给 AI 编码智能体提供结构化流程、可复用模板与有文档记录的结果。README 原话："Spec Kit is an open source toolkit that gives AI coding agents structured processes, reusable templates, and documented outcomes." 核心是**规格驱动开发（SDD）**：先写规格，再转技术方案、任务清单，最后实现并收敛；另有修 Bug、想法评估两条独立流程，均可扩展或自带流程。
- **值得借鉴的设计点（对照 Marguerite 协作方舟）：**
  - **Constitution（宪法）→ Specify → Plan → Tasks → Implement → Converge 六步闭环**：每个功能先立一次项目宪法（不可协商的质量/测试/可维护性原则），再按功能重复 specify/plan/tasks/implement/converge；`/speckit-implement` 与 `/speckit-converge` 循环跑，直到 converge 报告 `Converged` 才算完。**收敛判定（converge）就是协作方舟最缺的“验收门”的现成形态**，可直接映射为“方向制定→需求分析→开发→测试→验收”的门控。
  - **规格即唯一事实来源**：`spec.md`（目标与需求）、`plan.md`（技术方案）、`tasks/`（可独立实现与验证的小任务单元）、`constitution.md`（项目原则）全部是版本控制下的 Markdown，放在 `.specify/` 目录；智能体任何时候都能回查，不靠聊天记录。这正是协作方舟“文件化工作日志”应有的落盘形态。
  - **修 Bug 与想法评估是独立流程，不是 SDD 的附庸**：修 Bug（assess→fix→test，最终裁决只有 `verified` / `partial` / `failed` 三档）；想法评估（intake→research→define→shape→decide，最终 `go` / `needs-clarification` / `kill`，停掉并写清理由也被算作有用结果）。Marguerite 协作方舟可照搬“裁决档位有限、可审计”这一点，避免验收流于口头。
  - **可组合机制而非单一流程**：Extension（加命令/质量门/完整流程）、Preset（强制组织或监管标准）、Workflow（自动化提示词/命令/门控/shell 任务）、Workflow overlay（不 fork 就能改已装工作流）、Bundle（打包给角色/团队的整套配置）、Catalog（社区与私有组件源，可自托管、支持离线/防火墙内使用）。**离线与自托管 catalog 尤其契合 Marguerite 本地优先 + BYOK**。
  - **工作流恢复已被当作一等功能**：v1.5.0 的 changelog 明确提到“澄清工作流恢复协调”文档，v1.4.4 曾修“resume-stuck-running：先持久化恢复状态再写日志”——说明长任务断点续跑在它内部是真实踩过坑的机制，不是口号。
  - **多智能体兼容**：通过 `specify init --integration` 支持 Copilot、Claude、Gemini、Cursor、Codex、Windsurf 等 30+ 智能体；需要 Python 3.11+ 与 uv，Windows 默认 PowerShell 7+。
- **与 Marguerite 哪个模块相关：** **协作方舟（最直接，几乎是同构参考实现）**；Coding 模式（把“需求→开发→测试→验收”沉淀为 Skill/文件化工作流）；生态造血（它的 Extension/Preset/Bundle/Catalog 机制就是 skillsHub“市场抽成、创作者拿大头”的现成参照：社区组件需自行审查代码，README 明确写 catalog 清单“不是审计或背书”）；本地优先 + BYOK（自托管 catalog、离线可用）。
- **许可红线：** MIT，**思路与代码均可自由借鉴/引用**，可商用、可闭源分发，只需保留 MIT 声明。唯一注意点：社区 catalog 里的第三方组件各自有许可、且官方明确不背书，Marguerite 若做 skillsHub 式市场，须沿用它的做法——上架前审查组件源码与许可，不能照单全收。
- **来源：** 仓库页 https://github.com/github/spec-kit ；Releases（v1.5.0）https://github.com/github/spec-kit/releases ；SDD 方法论总纲：仓库根目录 `spec-driven.md`（https://github.com/github/spec-kit/blob/main/spec-driven.md）；方法论解析（四阶段门控 Specify/Plan/Tasks/Implement）https://visualstudiomagazine.com/articles/2025/09/03/github-open-sources-kit-for-spec-driven-ai-development.aspx

#### 3.5.4 Beads —— gastownhall/beads（给编码智能体的持久化记忆 / 图式 issue 追踪器）

- **仓库：** https://github.com/gastownhall/beads（⚠️ 已迁移：原地址 https://github.com/steveyegge/beads 打开后重定向到 gastownhall/beads；安装脚本现为 `https://raw.githubusercontent.com/gastownhall/beads/main/scripts/install.sh`）
- **Star / Fork：** **29,585 Star / 1,996 Fork**（2026-12-11 21:57 UTC 仓库页实测；创建于 2025-10-12，共 11,726 提交、116 个 Release；Go 写成，约 93% Go）
- **许可证：✅ OSI 开源，MIT。** 仓库页 License 栏为 MIT；另有 `THIRD_PARTY_LICENSES` 文件。底层存储用 Dolt（版本化 SQL 数据库），Dolt 自身的许可证本轮未核实（见附录 B）。
- **最近活跃：** **v1.4.0，发布于 2026-12-10**（第三方核查页一致：Last push Dec 10, 2026，Latest release v1.4.0 Dec 10, 2026；90 天内 17 个 release）。v1.4.0 是 1.4 线首个稳定版：要求 Dolt 2.6.0+、扩展实验性 HTTP 后端（`bd connect` / `bd serve`）、加固 `.beads/.env` 安全。注意：**v1.4.0 是单向升级**——旧 store（schema v66/v53）须经操作员明确同意运行 `bd migrate schema` 迁到 v74，且迁移不可逆（只能恢复备份）；且 release notes 明确警告**不要让智能体自行设置 `BD_ALLOW_MIGRATE`**，迁移决定权在操作员。
- **它是干嘛的：** 为 AI 编码智能体做的分布式图式 issue 追踪器（`bd` 命令行）。README 原话："Beads provides a persistent, structured memory for coding agents. It replaces messy markdown plans with a dependency-aware graph, allowing agents to handle long-horizon tasks without losing context." 解决智能体的“50 First Dates”失忆问题：每次会话醒来都不记得昨天做了什么。
- **值得借鉴的设计点（对照 Marguerite 协作方舟与长任务机制）：**
  - **依赖图就是任务分解**：4 种依赖（blocks、related、parent-child、discovered-from）把 issue 串成链；`bd ready` 只列出“无未解决阻塞”的可认领任务，`bd update --claim` 原子认领（设负责人 + in_progress），`bd close` 关闭后自动释放被阻塞的任务。Epic→Task→Sub-task 用层级 ID（`bd-a3f8` / `bd-a3f8.1` / `bd-a3f8.1.1`）。这比 Markdown 待办清单多了一个关键能力：**智能体自己能算出“下一步该干什么”，不用人每次指定**。
  - **Git 即数据库**：issue 以 JSONL 存在 `.beads/` 里随 git 版本化、分支、合并；本地 SQLite 缓存做快速查询（约 10ms）；现改为 Dolt 驱动（可版本化的 SQL、单元格级合并、原生分支、经 Dolt remote 同步），多机多智能体共享同一份任务状态。哈希 ID（`bd-a1b2`）防多智能体/多分支合并冲突。**文件化 + 可查询 + 可合并**，正是协作方舟“文件化工作日志 + 可视化进度面板”的存储层参照。
  - **记忆原语**：`bd remember "一条项目洞察"` 存持久化项目事实，`bd prime` 在新会话开始时注入工作流上下文与记忆；另有语义“记忆衰减”（compaction，把已关闭旧任务摘要压缩以省上下文窗口）。对应 Marguerite 智能体跨会话不断点：**任务状态与项目记忆分开存、各有读写原语**。
  - **审计轨迹**：每个 issue 有完整审计链，智能体可重建跨多会话的复杂操作；`bd show` 可看详情与审计记录。对应协作方舟“可视化进度面板”的问责需求。
  - **多智能体协调**：Agent Mail（实时多智能体协调）、消息 issue 类型与线程化、受保护分支支持、Stealth 模式（本地用、不提交进主仓库，适合个人在共享项目里用）、Contributor/Maintainer 角色区分。
  - **与长任务恢复的结合点**：Beads 本身不管“执行中途崩溃续跑”（那是 Restate/Trigger.dev 的事），但它解决了另一半问题——**崩溃后智能体醒来如何知道“做到哪了、下一步是什么”**。两者互补：执行层 journal + 任务层依赖图。
- **与 Marguerite 哪个模块相关：** **协作方舟（最直接）**；Coding 模式（任务分解、认领、验收状态机）；Mallow 桌宠与三模式的跨会话记忆（`bd remember` / `bd prime` 的记忆原语可参照）；生态造血（它是 Gas Town / Gas City 多智能体编排的底座，展示了“任务图谱”如何长成生态）。
- **许可红线：** MIT，**思路与代码均可自由借鉴/引用**，可商用、可闭源分发。注意两点：一是它明确标注 **Alpha 状态**（1.0 之前 API 可能变），且 v1.4.0 的单向 schema 迁移是真实运维成本，Marguerite 若借鉴其存储设计，应把“迁移须操作员明确同意、智能体不得自行迁移”写进规则；二是 Dolt 依赖的许可证未核实，若直接复用其 Dolt 存储后端须先核对 Dolt 许可。
- **来源：** 仓库页（重定向后）https://github.com/gastownhall/beads ；Releases（v1.4.0）https://github.com/gastownhall/beads/releases ；README（功能、命令、层级与工作流）见仓库页正文；旧版研究笔记（二手，v0.9.x 时期，部分已过时）https://github.com/patforna/auto-task/blob/HEAD/docs/research/2026-03-06-beads-yegge.md

---

## 4. 对 Marguerite 桌面端的启示与落地清单

### 4.1 Marguerite 现状对照（本文依据的已知事实）

Rust 核心 + Tauri 桌面端 + 网站 + App；Video/Coding/Office 三模式；Mallow 桌宠（24 态真动效视频已上服务器）；协作方舟项目管理 Skill 系统（方向制定→需求分析→开发→测试→验收，文件化工作日志 + 可视化进度面板）；MCP 预置目录 44 项；本地优先 + BYOK；生态自持造血（Pro 卖便利、skillsHub 市场抽成 10–15%、分享即获客）；产品锚点是可下载、安装、打开的成品；官网开屏、视频、开发故事、雏菊与山间小屋等品牌元素只能增强不能移除。

### 4.2 P0 清单（先做，价值高、成本低、贴合现有方向）

- **P0-1 协作方舟采用 Spec Kit 式 SDD 闭环 + Beads 式依赖图任务状态机。** 落地形态：每个功能先立 `constitution.md`（不可协商的质量/测试/可维护性原则），再按功能重复 specify → plan → tasks → implement → converge；converge 收敛判定（报告 `Converged` 才算完）就是方舟的“验收门”；任务状态用依赖图（blocks / related / parent-child / discovered-from）存成可版本化的文件（`.specify/` + `.beads/` 形态），`bd ready` 式“智能体自己算出下一步该干什么”；修 Bug 与想法评估用有限裁决档位（verified / partial / failed；go / needs-clarification / kill），可审计、不流于口头。前置条件：先定方舟的目录结构与文件格式（Markdown + frontmatter），再写 Skill。验证方法：在一个真实小功能上全程跑通六步闭环，检查 converge 报告与任务图是否一致。
- **P0-2 长任务检查点语义：本地文件检查点 + 人工审批挂起 + 状态与进度同写。** 落地形态：借鉴 MAF 的 `FileCheckpointStorage`（检查点落本地 JSON，可暂停数周等审批、崩溃后从检查点恢复）+ Trigger.dev 的 waitpoint（关键决策点以 token 挂起任务，不阻塞工作流）+ Restate 的“状态与执行进度同写进 journal”（断点续跑后状态不漂移）；执行层 journal 与任务层依赖图互补（一个管“执行到哪了”，一个管“下一步是什么”）。前置条件：先定检查点格式（本地 JSON 文件）与挂起/唤醒原语。验证方法：模拟崩溃后从断点续跑，验证已完成步骤不重复执行、状态与进度一致。
- **P0-3 Mallow 桌宠接真实 Agent 事件 + 主动但克制的提醒边界。** 落地形态：借鉴 KuroCat 的 Agent 状态气泡（写代码/思考/等你确认/完工/报错四态叠显，需审批或完工时亮灯 + 提示音）与 OpenCode 的 plan→build 两段式审批（先只读出方案、用户确认后再执行）；Mallow 的思考/工作/完成/出错只接真实信号；主动提醒照搬 ReMe Proactive Runtime 的边界——桌宠可以主动提醒，但行动权始终在用户/主智能体手里（只读兴趣主题、不自行上网、不发通知、不改知识库）。前置条件：Agent 事件总线先有真实事件源。验证方法：跑一个真实多步任务，检查 Mallow 状态切换与真实事件一一对应、无伪造状态。
- **P0-4 技能系统底座：SKILL.md 渐进披露 + lockfile 锁定 + 审计前置。** 落地形态：借鉴 anthropics/skills 的三段式渐进披露（启动只加载 name+description 名片 → 任务匹配读全文 → 执行才加载 scripts/references）与 `SKILL.md` + `scripts/` + `references/` + `assets/` 文件夹结构；借鉴 vercel-labs/skills 的 `skills-lock.json`（每技能 SHA-256 computedHash + 来源 commit，`--frozen-lockfile` 精确恢复）；借鉴其安全审计前置（第三方技能默认要过审，`--bypass-audit` 绕过须显式确认，绝不能静默安装）。前置条件：先定 Skill 目录结构与 frontmatter 字段（name、description 必填）。验证方法：安装一个第三方技能，验证锁文件 hash 可复现、审计绕过须显式确认。
- **P0-5 本地语音链路：sherpa-onnx 统一运行时 + Kokoro-82M 桌宠音色。** 落地形态：以 sherpa-onnx（C++ + ONNX Runtime，支持 Rust 与 Tauri 示例目录）作 STT + TTS + VAD + 说话人分离的统一本地运行时，直接以 Rust 绑定接进 Rust 核心，不另起 Python sidecar；Kokoro-82M（82M 参数、明确支持普通话）作 Mallow 桌宠常驻语音与 Video 旁白。**前置条件（必须先做）：** ① Kokoro 的 espeak-ng GPLv3 依赖做合规评估，或改用 LiteRT 版自带 G2P（该替代方案未核实）；② sherpa-onnx 的每个预训练模型接入前先读其模型卡许可（框架 Apache-2.0 不等于模型可商用）。验证方法：在 Noah 的真实音频上实测中文识别与合成质量、延迟与 CPU 占用。

### 4.3 P1 清单（本轮可排期）

- **P1-1 多智能体编排：CrewAI 角色三元组 + Hierarchical manager + Flows 确定性兜底；MAF Magentic 作总协调人算法参考。** 落地形态：方舟的角色卡映射为 role / goal / backstory 三元组（JSON 声明式定义，桌面端可视化编辑）；层级流程自动设 manager 智能体（规划、委派、验证）；关键链路用事件驱动 Flow（结构化状态、条件分支）兜底；采纳 MAF“编排 vs 工作流”二分法——自主编排只用在值得放手的地方，合规/生产链路用开发者定义的图工作流。前置条件：P0-1 的 SDD 闭环先落地。验证方法：在 Mallow Hotline 式多角色任务上跑通“经理—执行者—验收”三层。
- **P1-2 长期记忆：ReMe 文件即记忆 + Mem0 ADD-only 事实提取。** 落地形态：记忆就是带 frontmatter 与 wikilink 的普通 Markdown（`session/` → `daily/` → `digest/` 三层，`auto_dream` 睡眠式巩固 + 效用式剪枝，`digest/procedure/` 安放方舟经验资产）；事实提取用 Mem0 的 ADD-only（只追加不覆写）+ 实体链接 + 时间感知检索。**注意：** Mem0 图记忆已在 v3 从开源版移除（第三方核查），不要默认自带；LoCoMo/LongMemEval 分数为托管平台口径，不要说成开源版成绩。验证方法：跑两周真实使用，检查用户能直接打开记忆文件核对 Mallow 记住了什么、错记能否手动修正。
- **P1-3 MCP 预置目录：命名空间所有权验证 + 只存元数据 + 分层安全。** 落地形态：借鉴 MCP Registry——发布 `io.github.<user>/<server>` 须 GitHub 身份或 OIDC，域名命名空间须 DNS/HTTP 质询（不做中心化人工审核，改为“域名/GitHub 身份即所有权”）；注册表只存元数据、不托管代码；安全分层：官方注册表查身份 + OSV 恶意软件检查，本地再做沙箱/审计。Marguerite 自研的 MCP 服务器可上官方 Registry 获得分发（免费获客）。前置条件：先定 server.json 元数据模型。验证方法：上架一个自研 MCP，验证身份验证与元数据校验流程。
- **P1-4 编程智能体审批：OpenCode 三态审批 + 默认 ask + deny 优先。** 落地形态：每条权限规则落为 allow / ask / deny，支持通配规则与按命令模式细分（如 `"git *": "allow", "rm *": "deny"`，last-match-wins）；无规则匹配时默认 `ask`；多资源操作中任一 `deny` 即否决；已保存的 `always` 批准永不覆盖已配置的 `deny`；Coding 模式默认 `*": "ask"`，显式 deny 危险命令（`rm *`、`git clean`、`git reset --hard`、推送/部署类命令），关闭 `--auto`，限制 `external_directory`。**注意：** OpenCode 官方 SECURITY.md 明确本地 agent 不做沙箱、默认策略偏宽松，绝不能照搬默认配置；两 CVE（CVE-2026-22813、CVE-2026-22812）为第三方复核转述，未在官方 advisory 页逐条核实，只作风险提示。验证方法：在 Coding 模式跑真实改动任务，验证危险命令必被拦截、审批交互（once/always/reject）可用。
- **P1-5 端侧视觉：Moondream 2B/0.5B 作 Video/Office 画面理解。** 落地形态：2B 主力 + 0.5B 边缘档两档，同一模型覆盖 caption / query / detect / point 四种模式（图像描述、视觉问答、目标检测、指物定位），服务 Video 模式分镜/镜头理解与 Office 模式截图/文档图像理解。**注意：** 只用 Moondream 1/2 的 Apache-2.0 路线；Moondream 3/3.1 走 BSL 1.1 + No Third-Party Service，不要引入付费产品或对外服务；中文支持未核实，须实测。验证方法：在 Noah 的真实截图/分镜上实测四种模式与中文问答质量。
- **P1-6 UI 动效：Magic UI 复制粘贴式组件 + 玻璃拟态 token。** 落地形态：组件源码直接落进项目、可自由改（不整库依赖、不拖垮包体积），文本特效、背景光束/网格、卡片悬停、Marquee、Dock、Bento Grid 服务三模式视觉与 Mallow 状态过渡动效；主题 Token + 玻璃拟态（`backdrop-filter` + 饱和度 + 分层阴影）作仪表盘玻璃卡片的落地参考。**注意：** 只用 MIT 免费组件；Magic UI Pro（$199 付费许可）不可免费拿、不可转售/再分发。验证方法：在一个仪表盘页面落地 3–5 个组件，检查包体积增量与动效帧率。

### 4.4 P2 清单（观察清单，不排期）

- **P2-1 Jan 的三层模型路由与全平台出包对照。** 本地引擎 + 云厂商 + BYOK 三层并存、`localhost:1337` 本地 API、Microsoft Store/Flathub/.exe/.dmg/.deb/AppImage 全平台安装包，是 Marguerite“可下载、安装、打开的成品”最直接的对标。**前置条件：** 先直接读 Jan 的 LICENSE 原文确认 Apache-2.0 与“酌情署名”请求（GitHub 检测显示 Other，本次未逐行核对）。
- **P2-2 ClawHub 式技能市场完整形态。** 版本化发布（changelog + 标签）、pin 安装冻结、改名/合并不断链（旧 slug 重定向别名）、“声明即契约，扫描即验真”（frontmatter 声明所需环境变量与二进制，安全分析对照检查）——等 skillsHub 到量再做。**注意：** 本次核实的四个开源技能项目无一在 README 写明抽成或付费上架比例，skillsHub 若要定 10–15% 抽成，目前没有开源对标可抄，须另行调研商业市场或按既定策略自行定价；ClawHub 向量搜索依赖 OpenAI embeddings + Convex 云，须换成本地向量方案。
- **P2-3 Trigger.dev CRIU 进程快照。** 检查点恢复语义（长等待立即检查点并释放并发槽、等待期间不计费）值得借鉴，但 CRIU 能力是 Trigger.dev Cloud 的托管能力、不在开源自托管版里，照抄需自己实现 CRIU 集成。
- **P2-4 Ai00-X 架构对照。** Agent 分工表（个人助手/Code/Cowork/自定义）、混合推理路由（RWKV 本地 + 远程自动回退）、overlay/underlay 两层桌宠形态，与 Marguerite 重合度极高，但社区仅 5 Star、成熟度低，只作架构参考，不引入依赖。
- **P2-5 Restate BSL 服务端。** 只借鉴 journal 重放思想（状态与进度同写、挂起零成本、Sagas 补偿），不引入代码；若要持久化执行服务，优先看 Apache-2.0 的 Trigger.dev 自托管形态。

### 4.5 不适用项（明确不做，及原因）

- **Restate 服务端代码**（BSL 1.1）：不是开源许可；不能搬进 Marguerite 闭源发行；不得基于它向第三方提供可直接调用 Restate API 的托管平台服务。
- **Moondream 3/3.1**（BSL 1.1 + No Third-Party Service）：不得用于付费产品或对外服务；只用 1/2 代的 Apache-2.0 路线。
- **Magic UI Pro**（$199 付费许可）：不在 MIT 仓库内，不可免费拿、不可转售/再分发。
- **CrewAI AMP Suite**（商业控制面）：独立商业产品，不在 MIT 范围内。
- **MAF 恶意包 1.26.1/1.26.2**（PYSEC-2026-4388、MAL-2026-20101，含窃取凭据代码）：采用 MAF 必须钉死版本号并校验哈希，绝不浮动安装；不得把事件前的 Star 数当作当前数引用。
- **ClawHub 向量搜索**（OpenAI embeddings + Convex 云）：与本地优先冲突，须换成本地向量方案。
- **Kokoro 的 espeak-ng 依赖**（GPLv3）：随闭源发行须单独做 GPL 合规评估，或改用 LiteRT 版自带 G2P（替代方案未核实）。
- **Mem0 图记忆**：已在 v3 从开源版移除（第三方核查），不要默认自带；LoCoMo/LongMemEval 分数为托管平台口径。
- **Beads 的 Alpha 状态与单向迁移**：1.0 之前 API 可能变；v1.4.0 的 schema 迁移不可逆，智能体不得自行设置 `BD_ALLOW_MIGRATE`；Dolt 依赖许可未核实。
- **chatboxai/chatbox**（GPL-3.0 + Electron）：copyleft 要求衍生发行同样开源，与 Marguerite 闭源/商业化路线冲突，且非 Tauri/Rust。
- **Inngest 服务端**（SSPL v1.0）：源码可见、不是 OSI 开源，与闭源发行方向有许可冲突风险。
- **claude-task-master**：许可证不明（MIT + Commons Clause，限制出售），且最后推送 2026-04-28，已停滞约 7 个月。
- **桌面宠物美术资产**（KuroCat 的猫形象/皮肤/音效）：未逐项核查许可，不要直接搬运；只借鉴机制与代码结构。
- **anthropics/skills 无许可文件的技能**：不得直接复制粘贴；整库不要当作 Apache-2.0 引用。
- **sherpa-onnx 各预训练模型权重**：框架 Apache-2.0 不等于模型可商用，接入任一模型前必须先读其模型卡许可。

### 4.6 许可红线（执行检查表，任何“参考某项目实现”的任务开工前先过一遍）

1. 先分三类再动手：OSI 开源（MIT/Apache-2.0/GPL-3.0 等）/ 源码可见或自定义许可（BSL 1.1、Kanana Open License 等）/ 专有。**“源码可见”不等于“开源”**；BSL 1.1 自述不是开源许可。
2. 代码许可 ≠ 模型/权重许可 ≠ 美术资产许可：Moondream（代码 Apache-2.0，3 代权重 BSL 1.1）、Kokoro（代码与权重 Apache-2.0，依赖 espeak-ng GPLv3）、sherpa-onnx（框架 Apache-2.0，模型各查各的）、KuroCat（代码 MIT，猫形象/皮肤/音效另查）须分别核对。
3. Copyleft（GPL-3.0/AGPL）代码不得并入闭源发行；chatboxai/chatbox、Inngest 服务端（SSPL）同理。
4. 引用开源代码须保留版权与许可声明；Apache-2.0 修改处留声明；MIT 保留声明。
5. 采用 MAF 必须钉死版本号并校验哈希（1.26.1/1.26.2 为恶意包）；任何依赖都不要浮动安装。
6. 借鉴“思路”不受许可限制，但“复制代码/权重/美术资产”受许可限制；拿不准时只借鉴思路。
7. 第三方技能/MCP 上架前审查源码与许可（Spec Kit、ClawHub、MCP Registry 的做法）；社区清单“不是审计或背书”。
8. 遥测默认关闭或明确告知（CrewAI 默认开启匿名遥测；vercel-labs/skills、ClawHub 均可关）。
9. Jan 的 LICENSE 原文、anthropics/skills 各技能的 LICENSE、Restate 各 SDK 的许可、Beads 的 Dolt 许可、Moondream 3.1 的许可变更——引用代码前逐个直接读原文确认。
10. 技能市场的抽成比例目前没有开源对标可抄，定价须另行决策，不可声称“按某开源项目惯例”。

---

## 附录 A：全部来源链接清单

### A.1 仓库页（20 个收录项目）

- https://github.com/janhq/jan
- https://github.com/qianyiai/KuroCat
- https://github.com/cgisky1980/AI00-X
- https://github.com/magicuidesign/magicui
- https://github.com/crewAIInc/crewAI
- https://github.com/microsoft/agent-framework
- https://github.com/mem0ai/mem0
- https://github.com/agentscope-ai/ReMe
- https://github.com/anthropics/skills
- https://github.com/vercel-labs/skills
- https://github.com/modelcontextprotocol/registry
- https://github.com/openclaw/clawhub
- https://github.com/m87-labs/moondream
- https://github.com/hexgrad/kokoro
- https://github.com/k2-fsa/sherpa-onnx
- https://github.com/anomalyco/opencode
- https://github.com/restatedev/restate
- https://github.com/triggerdotdev/trigger.dev
- https://github.com/github/spec-kit
- https://github.com/gastownhall/beads

### A.2 关键文档与 LICENSE 链接

- Jan LICENSE 性质二手核查：https://github.com/tortuvshin/open-apps/blob/HEAD/content/records/jan.md 、https://counttext.net/ai-tools/jan-install-and-first-chat/
- Magic UI 文档：https://magicui.design/docs ；Pro 定价二手核查：https://saaspic.com/tools/magicui/
- CrewAI 发布记录：https://machinenotes.com/releases/crewai ；官方 Changelog：https://docs.crewai.com/edge/en/changelog
- MAF 综述：https://www.hivebook.wiki/wiki/microsoft-agent-framework-unified-successor-to-semantic-kernel-autogen ；Star 统计报告：https://www.aiagentsinfo.com/reports/ai-agent-framework-github-stats-december-2026 ；Magentic 细节：https://github.com/delzubu/agent_framework/blob/HEAD/docs/research/planning_agents/04_microsoft_agent_framework.md
- Mem0 核查页：https://aiagentmemory.org/articles/what-is-mem0-ai/ ；版本对照：https://www.xerj.org/compare/mcp-memory-service-vs-mem0-2026
- ReMe 论文：https://arxiv.org/html/2512.10696v1/ ；文档站：https://reme.agentscope.io
- anthropics/skills 转 Apache-2.0 的 PR：https://github.com/anthropics/skills/pull/2146 ；提交页：https://github.com/anthropics/skills/commits/main
- vercel-labs/skills LICENSE：https://github.com/vercel-labs/skills/blob/main/LICENSE ；Releases：https://github.com/vercel-labs/skills/releases
- MCP Registry LICENSE：https://github.com/modelcontextprotocol/registry/blob/main/LICENSE ；Releases：https://github.com/modelcontextprotocol/registry/releases
- ClawHub Releases：https://github.com/openclaw/clawhub/releases
- Moondream LICENSE：https://github.com/m87-labs/moondream/blob/main/LICENSE ；Moondream 3 权重许可（HF）：https://huggingface.co/moondream/moondream3-preview/blob/main/LICENSE.md
- Kokoro LICENSE：https://github.com/hexgrad/kokoro/blob/main/LICENSE ；权重 HF 页：https://huggingface.co/hexgrad/Kokoro-82M ；GGUF 版（社区，二手）：https://huggingface.co/simonfxr/kokoro.cpp-GGUF
- sherpa-onnx LICENSE：https://github.com/k2-fsa/sherpa-onnx/blob/master/LICENSE ；预训练模型总览：https://k2-fsa.github.io/sherpa/onnx/pretrained_models/online-transducer/index.html ；Tauri 示例：https://github.com/k2-fsa/sherpa-onnx/tree/master/tauri-examples
- OpenCode LICENSE：https://github.com/anomalyco/opencode/blob/dev/LICENSE ；官方权限文档 V2：https://opencode.ai/docs/permissions ；V1：https://opencode.ai/v1/docs/permissions/ ；README：https://github.com/anomalyco/opencode/blob/dev/README.md
- Restate LICENSE（BSL 1.1 全文）：https://github.com/restatedev/restate/blob/main/LICENSE ；Releases：https://github.com/restatedev/restate/releases ；持久化执行机制文档：https://github.com/restatedev/docs-restate/blob/HEAD/docs/foundations/key-concepts.mdx
- Trigger.dev 官方 changelog（v4.9.7，2026-12-11）：https://trigger.dev/changelog/v4-9-7 ；三引擎架构对比：https://vercel.com/i/inngest-vs-triggerdev-vs-temporal ；另一篇 2026 年对比：https://agentpedia.codes/blog/temporal-vs-inngest-vs-trigger-dev-vs-restate-agents-2026
- Spec Kit Releases：https://github.com/github/spec-kit/releases ；SDD 方法论总纲：https://github.com/github/spec-kit/blob/main/spec-driven.md ；方法论解析：https://visualstudiomagazine.com/articles/2025/09/03/github-open-sources-kit-for-spec-driven-ai-development.aspx
- Beads Releases：https://github.com/gastownhall/beads/releases ；旧版研究笔记（二手，v0.9.x 时期，部分已过时）：https://github.com/patforna/auto-task/blob/HEAD/docs/research/2026-03-06-beads-yegge.md

---

## 附录 B：未核实项清单

### B.1 A 路（桌面壳 / 桌宠 / UI）

1. **Jan 的 LICENSE 原文**：未直接打开 https://github.com/janhq/jan/blob/main/LICENSE 逐行核对；目前依据是 README 的“Apache 2.0”表述 + 两家二手核查对 LICENSE 正文的描述（Apache 2.0 + Copyright 2025 Menlo Research + 酌情署名请求）。商用引用代码前须由 Noah/法务直接读 LICENSE 原文确认。
2. **各项目确切最后提交日期**：仓库页抓取未显示提交日期。Jan 最后提交约 2026-11-23、Magic UI 最后推送 2026-11-02、Ai00-X 发布于 2026-12-07、KuroCat 最新版 v5.2.3 的发布日期，均为二手来源或 README 所示，未在仓库页直接核实。
3. **Ai00-X 与 KuroCat 的实际可运行性**：只读了 README/仓库页，未克隆、未安装、未运行；Ai00-X 的“RWKV 本地 + 远程自动回退是否真跑通”、KuroCat 的“MCP 10 工具与 Agent 状态气泡是否如 README 所示工作”均未验证，引用的功能描述以 README 为准。
4. **Magic UI 的组件清单细节**：README 很短，未逐个打开 magicui.design 的组件文档核对 150+ 组件的具体清单与玻璃拟态相关组件（如 Dock/Bento Grid/背景特效）的 API；只确认了库的定位、技术栈与 MIT 许可。
5. **KuroCat 的美术资产许可**：未逐项核查其 6 款猫咪、皮肤、饰品、音效的许可来源；本文只建议借鉴机制与代码结构，不建议直接搬运美术资产。

### B.2 B 路（多智能体编排 / 长期记忆）

1. **四项目的精确最后提交日期**：未打开各仓库 commits 页；活跃度以最新发布日期 + 第三方最近推送记录为准（CrewAI 1.15.51 2026-12-08；MAF 1.27.0 2026-12-08 二手；Mem0 ts-v3.3.1 2026-09-25 二手；ReMe 最后推送 2026-12-10 二手）。
2. **MAF 当前 Star 真实值**：GitHub 计数在 2026 年 11 月事件后被重置，本次抓取显示 294，但事件前 API 读数约 14,539–14,719；1.27.0（2026-12-08）为二手来源，未在仓库 releases 页逐条核对。
3. **Mem0 图记忆移除**：“v3 开源版移除图记忆、改为托管平台 Custom 专属”仅见于第三方核查页（2026-12-11），未在 Mem0 迁移指南原文中逐字核对。
4. **Mem0 本地模型支持细节**：README 只写“支持多种 LLM”、默认 gpt-5-mini + text-embedding-3-small；Ollama/本地嵌入的具体配置未核实。
5. **CrewAI 记忆后端细节**：README 仅提及 memory / knowledge / checkpointing，未深入阅读其短期/长期/实体记忆实现；对话型 Agent 的审批机制细节引自第三方解读文章（已注明实验性质）。
6. **MAF Magentic 的 Task/Progress Ledger 细节**：引自第三方研究笔记（delzubu），非微软官方文档原文；官方 README 只确认了五种编排模式与 checkpointing/HITL 的存在。
7. **ReMe 的 benchmark 成绩**（LongMemEval 89.4%、HoMe 提升、BEAM 等）均为仓库 README 自述，未独立复现；ReMe 与同名 ACL 论文的“三机制”在代码中的对应关系未逐行核对。
8. **LICENSE 全文**：四项目许可类型均以仓库页 GitHub 元数据 + 根目录 `LICENSE` 文件存在 + README 声明三重核实，但未逐字通读 LICENSE 全文；CAMEL“仅供研究”的表述仅见于 PyPI 页面片段，其 LICENSE 未打开。
9. **未通读任何仓库的全部代码**：所有设计点均来自 README 与官方文档，未做代码审计；“值得借鉴”指设计思路层面，不构成引入依赖的推荐。

### B.3 C 路（技能系统 / MCP / 市场）

1. **vercel-labs/skills 的精确最后提交日期**：commits 页本次抓取未返回日期字段；仅能确认截至 2026-12-11 仍在高频提交（PR 号至 #3031、59 个 Release）。不可代填日期。
2. **modelcontextprotocol/registry 的精确最后提交日期**：同上，commits 页未返回日期；仅能确认最新 Release 为 v1.8.25 且 2026-12-11 仍在发布。不可代填日期。
3. **openclaw/clawhub 的精确最后推送日期**：Releases 页确认 0.28.0 发布于 2026-12-09；二手快照称最后推送 2026-12-06，但该日期与 0.28.0 的 2026-12-09 不一致（可能为不同分支/快照口径），以 Release 日期为准，推送日期不作断言。
4. **anthropics/skills 中 doc-coauthoring 等个别技能的许可状态**：二手资料提到个别技能无许可文件，本次未逐个打开全部技能文件夹核实；本文只断言了“多数 Apache-2.0 + 四文档技能已转 Apache-2.0”，其余技能须用前逐个查其文件夹内的 LICENSE。
5. **skills.sh 的技能总量**：二手资料说法冲突极大（60,000+、600,000+、84,000+ 均有出现，统计口径不同），本次未打开 skills.sh 核实，不引用任何总量数字。
6. **任何技能市场的抽成比例**：本次核实的四个开源项目中，**无一在 README/仓库页写明抽成或付费上架比例**（mcp.so 的 $39、MCP Market 的 $29 均为二手文章中的一次性上架费，非抽成，且未核实原文）。skillsHub 若要定 10–15% 抽成，目前没有开源对标可抄，须另行调研商业市场（或按 Marguerite 既定策略自行定价）。
7. **ClawHub 的后端部署成本与本地化代价**：其 README 明确后端为 Convex 云 + OpenAI embeddings + GitHub OAuth；改为纯本地（本地向量 + 本地账本）的工作量本次未评估，不可直接说“能平移”。

### B.4 D 路（端侧模型 / 语音 / 编程智能体）

1. **Moondream 最后提交/发布日期**：本次打开的 commits 页文本未显示日期，未核实；只确定仓库未归档、当前提交哈希为 `6eccfceaf1aaff804a67cd157193a6f744fa2bdc`。
2. **Moondream 中文能力**：README 未提中文，未找到中文评测或中文权重说明；是否可用中文问答/中文 caption 须实测。
3. **Moondream 2B/0.5B 的 FP16 显存（约 5.2GB）与 llama.cpp 移植**：仅见于二手文章，未在仓库页原文核实。
4. **Kokoro GGUF/LiteRT 的具体体积与速度**：Q8_0 134.78 MiB、F16 156.14 MiB、LiteRT 295 MB/峰值 0.35GB 均来自 HF 社区页（二手来源），未在 hexgrad/kokoro 仓库页核实；主库 2025-08-06 后无新提交，但社区 fork/ONNX 移植是否活跃未逐个核实。
5. **Kokoro espeak-ng 的 GPL 合规细节**：只核实到“espeak-ng 为 GPLv3 依赖”这一事实；是否构成 Marguerite 闭源发行的传染风险、LiteRT 自带 G2P 能否完全替代，未做法律核实。
6. **sherpa-onnx 精确最新提交/发布日期**：只核实到 Ecosyste.ms 的 Last Pushed 2026-11-20 与 releases 页 PR 编号（#4281–#4459）；抓取文本未显示日期，故未给出精确的最新日期。
7. **sherpa-onnx 各预训练模型的许可证**：未逐个打开模型卡核实；接入 Zipformer/Paraformer/SenseVoice/Whisper/Kokoro/Matcha 等任一模型前须先读其模型卡。
8. **sherpa-onnx 的 RTF/延迟数字（0.02–0.05、11MB 核心轮子）**：来自第三方教程实测，未在仓库页核实。
9. **OpenCode V2 基础默认策略的完整原文**：V1 文档的默认 allow/.env deny 已核实；V2 文档的“无规则匹配时 ask”已核实，但基础策略全文在抓取中被截断，未完整读到；V2.4.4（2026-12-03）与 v2.4.3（2026-11-29）的日期来自第三方复核，未在官方 releases 页逐条核实日期。
10. **OpenCode CVE-2026-22813 / CVE-2026-22812**：来自 2026-12-04 第三方复核，未在官方 advisory/SECURITY 页逐条核实；Moondream 3.1 改用 Moondream Model License 1.0、托管云关闭、被收购等消息亦为二手转述，未在官方页逐条核实。
11. **音效方向无正式收录**：本次 4 个项目未覆盖神经网络音效生成（text-to-SFX）；Woosh/Earshot/audio.cpp 均因许可、成熟度或未核实而排除，Video 模式的本地 SFX 生成仍是缺口，须另起一路专项调研。

### B.5 E 路（长任务恢复 / 项目管理 Skill）

1. **Restate 最新稳定版口径差异**：打开的官方 Releases 页首条为 v1.8.0；多家二手核查页称最新稳定版为 v1.8.1（2026-10-21），热修复 v1.8.1-hotfix.3 发布于 2026-11-20，v1.8.2-preview.1 标签为 2026-12-02。二手页之间一致，但未在官方 Releases 页首屏看到 v1.8.1，需以官方页为准复核。
2. **Restate 各语言 SDK 的许可证**：仅二手资料称 TypeScript SDK 为 MIT，未逐个打开 SDK 仓库核实；引用 SDK 代码前须先核对。
3. **Trigger.dev 的 4 个 CVE**：仅见 Threads 二手汇总（称 2026-12-05 公开披露、最高 6.9 分、SSO 端点内存耗尽问题在 4.8.6 修复），未核对 GitHub Security Advisory 的具体编号与受影响版本范围。
4. **Beads 的 Dolt 依赖许可证**：未核实；直接复用其 Dolt 存储后端前须先核对 Dolt 许可。
5. **Beads v1.4.0 的最后推送日期**：v1.4.0 发布于 2026-12-10 有多家二手页一致佐证，但“Last push Dec 10, 2026”本身来自二手核查页，未在官方仓库页看到逐日提交日期。
6. **Spec Kit 与 Marguerite Rust/Tauri 栈的实际集成深度**：本轮只读了 README 与方法论，未实测 `specify init` 在 Rust/Tauri 项目里的表现；其 Windows 支持依赖 PowerShell 7+，与 Marguerite 的 Windows 清单需另行对齐。
7. **各项目 Star/Fork 数为抓取瞬间值**：均以 2026-12-11 21:57 UTC 仓库页为准，之后会变动；引用时请注明抓取时间。
8. **旧版 Beads 警告已过时**：早期搜索片段中 README 曾警告 v0.9.x 多工作流数据丢失/重复 bug，现版本已到 v1.4.0（哈希 ID、多 worker 支持），旧警告不应再作为当前版本的结论引用。

---

## 附录 C：已排除的弱相关项目

### C.1 A 路排除

- **DennyWanye/deskpet**：概念极贴近（Tauri 2 + Live2D 桌宠 + VAD→ASR→LLM→TTS + 5 态 supervisor 气泡），但仓库页仅 2 Star / 0 Fork、提交历史只有 1 次提交（疑似 squash 后单次推送）、主体代码为 **BUSL-1.1**（源码可见、非 OSI 开源，2030-05-27 才转 Apache-2.0，且禁与原作付费版竞争的托管/嵌入服务），另捆绑的 Live2D Cubism Core 与 Hiyori 模型为 Live2D 专有许可、且当前仅支持 NVIDIA GPU（CUDA-only）。思路可参考，代码不可直接搬，成熟度与许可均弱于 KuroCat/Ai00-X，故排除。
- **ItkalNagaratna/lucid-ui**：玻璃拟态组件库方向对口（React + Vite + Tailwind + Framer Motion、实时主题定制器），但仅 1 Star / 0 Fork、19 次提交，README 称 MIT 却**根目录无 LICENSE 文件**，许可无法核实，故排除；玻璃方向改收 Magic UI。
- **chatboxai/chatbox**：约 42.7k Star、GPL-3.0、最新 Release v1.24.4（2026-11-12），但它是 **Electron**（非 Tauri/Rust）桌面客户端，且 GPL-3.0 copyleft 会要求 Marguerite 衍生发行同样开源，与闭源/商业化路线冲突，故排除。
- **Tosuke-sama/DesktopFriends**：Tauri 1.6 + Vue 3 + Live2D 桌宠，Timemap 主动日程 + 本地心跳让宠物主动发起互动的思路很好，但桌面端仅 macOS、移动端为 Android，且未在仓库页核实 Star/许可/活跃度，成熟度与跨平台均弱于 KuroCat，故排除。
- **Panzer-Jack/Copiwaifu 与 ChanceYu/CoPet**：均为 Tauri 2 + Live2D 桌宠、能把 Agent 状态（思考/工具调用/完成/待确认）映射为宠物反应，思路与 Mallow 高度相关；但 Copiwaifu 仅 macOS，CoPet 仅 43 Star、最后更新 2026-07-15，均弱于 KuroCat，故排除。
- **nesdesignco/Glassmorphism-Admin-Panel-UI**：玻璃拟态管理面板（Next.js 16 + Tailwind + shadcn/ui + Framer Motion，含 GlassCard/GlassButton/GlassModal 与 4 档玻璃预设），但本质是**静态后台模板站**（课程/训练营管理），非可复用的组件库/设计系统，按任务要求排除。
- **Typhon0/aurora-dashboard**：玻璃拟态设计系统思路好（`.surface-glass`、CSS 变量 Token、明暗主题），但它是 Home Assistant 智能家居专属仪表盘，场景过窄，故排除。
- **Aceternity UI**：动画/玻璃拟态组件影响力大，但**无公开 GitHub 仓库**，适用的是 Aceternity 自有许可（免费可用、不可再分发组件/源码、不可做模板/市场售卖），不是 MIT（多家二手来源曾误标 MIT），故排除；同类需求改收 MIT 的 Magic UI。
- **mihaibc/PrivacyCopilot / sheridiany/lynx / Fangyuan025/Chaty**：均为 Tauri/Rust 本地优先 AI 助手壳，方向对口，但 Star/社区与文档完整度均远低于 Jan，且未逐个核实 LICENSE 与活跃度，故排除，未计入正选。
- **abdey53/Data-Visualization_Dashboard、Freak644/Glassy_DashBoard**：前者是 Flask + SQL Server 数据可视化作业型项目，后者是 Chrome 新标签页扩展，均非桌面端可复用的组件库/设计系统，故排除。

### C.2 B 路排除

- **microsoft/autogen**：2026-11-20 已被微软归档，README 明确“不再维护、不建议生产使用”，继任者为 MAF（本次已收录）；只作历史参考，不收录。
- **openai/swarm**：须纠正一个常见说法：GitHub 上 **Archived: No（并未正式归档）**，但 README 已声明“现由 OpenAI Agents SDK 取代”，最后提交 2026-04-15、无任何 Release，22,275 Star（2026-12-11 核查）；实验/教育性质、已被取代，故排除。
- **FoundationAgents/MetaGPT（原 geekan/MetaGPT）**：SOP“软件公司”思想仍有价值，但据 2026-08 第三方核查，开源主线基本停滞（main 最后提交 2026-01-21，最新 tag v0.8.2 为 2025-03-09），团队重心已转到商业产品 Atoms（原 MGX/mgx.dev）；作为“活项目”不收录，SOP 思想可由 CrewAI 的角色流程覆盖。
- **camel-ai/camel**：Apache-2.0、约 17.9k Star、仍活跃（v0.2.9x），但其 README/PyPI 带有“仅供研究使用（intended solely for research use）”的表述，许可意图存在模糊空间；且核心是双智能体角色扮演研究框架，生产编排价值不如 CrewAI/MAF，故排除。
- **modelscope/agentscope**：阿里 AgentScope Python 框架，活跃（v2.0.13，2026-12-08），但编排能力与 CrewAI/MAF 大面积重叠，其记忆能力又由同门 ReMe（已收录）覆盖；为控制篇幅排除，非质量原因。
- **Neocher/self-evolving-hypergraph-memory**：搜索中遇到，自称 8 项独有能力、“0/8 与 Mem0/Letta/Zep 重叠”，但为个人仓库、版本号快速迭代（v6.28.1）、能力宣称无独立验证；排除（未核实、小众）。
- **SleepyLGod/agent-memory**：声明式长程记忆框架，附 LOCOMO/LongMemEval 评测器，有研究价值但规模与采用度不明，未深入核实；排除。
- **kyegomez/swarms**：企业级多智能体编排框架，搜索中遇到；未逐项核实其当前状态与许可，且与 CrewAI/MAF 方向重复，本次未展开；排除（scope 原因）。

### C.3 C 路排除

- **vercel-labs/agent-skills（35,820 Star / 3,135 Fork，本次已打开核实，README 末尾注明 MIT）**：内容本身优质（web-design-guidelines、react-best-practices 等 8 个技能），但它是 vercel-labs/skills CLI 的配套内容库，与项目 2 同一厂商、同一生态，无独立的注册/分发机制，为避免重复收录而排除；其“每次改动发不可变 Release + 技能发现索引”的做法已记入项目 2 的借鉴点。
- **agentskills/agentskills（28,082 Star / 2,135 Fork，Apache-2.0 代码 / CC-BY-4.0 文档，本次已打开核实）**：Agent Skills 的规范与文档库，不是可安装的技能实现也不是市场；其渐进披露三段式已分别写入项目 1 与规范引用，不单独占一个收录名额。
- **mcp.so / MCP Market / Glama**：搜索中多次出现的大型 MCP 目录（mcp.so 约 20,733 个服务器、MCP Market 约 55,745 个服务器，均为二手比较文章 2026-11-20 / 2026-11-15 的数字），但它们是网站型目录、未找到对应的开源仓库可核实 Star/许可证/提交，mcp.so 另有 $39 一次性 Premium 上架费、MCP Market 有 $29 快速通道与“出售技能”的说法——因无仓库可核实，排除，只作背景。
- **The-Swarm-Corporation/swarms-skills**：Swarms Marketplace 的技能与插件（README 称可搜索、发布、评价 AI agent/prompt/tool/MCP，走 `https://swarms.world/mcp` 与 REST API，需 Swarms API Key），与“技能市场抽成”主题相关，但本次未打开其仓库页核实 Star/许可证/活跃度，且其变现走中心化 API Key 而非开源注册表，相关度与可核实性均不足，排除。
- **broomva/skills**：124 个技能的 monorepo，MIT，仅 7 Star / 1 Fork，规模与影响力过小，排除。
- **BretFisher/skills、duvoai/skills**：均为个人/厂商的技能合集（DevOps、Duvo 平台专用），无通用的注册/市场机制，属于“技能内容”而非“技能系统”，排除。
- **Smithery**：多篇二手文章称其 MCP 代理与托管身份已于 2026-10-31 终止、站点转向 Arcade；已停运的服务不收录。
- **openai/skills**：二手资料称其 Codex 技能目录现已标记 deprecated，且与禁收清单中的 openai/codex 主题重叠，排除。

### C.4 D 路排除

- **SmolVLM / SmolVLM2（HuggingFaceTB）**：256M/500M/2.2B 三档、Apache-2.0、支持视频理解，质量本可入选；排除原因：它没有独立的 GitHub 代码仓库（模型发布在 HF Hub，推理代码在 transformers / mlx-vlm 中），不符合本次“收录 GitHub 仓库项目”的口径，且与 Moondream 在“端侧 VLM”上重叠。
- **Aider（Aider-AI/aider）**：终端结对编程、Apache-2.0、支持 Ollama 等本地模型；排除原因：审批模型弱于 OpenCode——据第三方安全审计，其改动默认 auto-commit、无独立的 diff 接受提示，`--yes-always` 可一键关闭全部确认门，且无 OpenCode 式的 allow/ask/deny 逐命令规则；本次方向 3 已由 OpenCode 覆盖，Aider 不再重复收录。
- **Piper TTS（rhasspy/piper）**：轻量本地 TTS；排除原因：功能已被 sherpa-onnx 覆盖（sherpa-onnx 直接支持 Piper VITS 模型），单独收录重复；且本次未打开其仓库页逐项核实星数与最近提交。
- **faster-whisper（SYSTRAN/faster-whisper）**：仅 STT；排除原因：与已覆盖的 whisper.cpp 方向重叠，且 sherpa-onnx 已内置 Whisper ASR，单独收录价值低。
- **Woosh（Sony AI 音效，Apache-2.0 代码）**：文本/视频转音效的开源工具包；排除原因：模型权重为 **CC-BY-NC（非商业）**，与 Marguerite 的商业化/生态造血冲突，且需本地 CUDA GPU 才能实用，星数仅约 388，未达到本次质量门槛。
- **Earshot（Leonxlnx/earshot，MIT）**：代码合成 UI/动效音效的 CLI+MCP，本地 CPU 可跑；排除原因：非神经网络生成（252 个预置音色库拼合）、本次未打开其仓库页核实星数与最近提交，音质与覆盖面未经核实，不宜作为正式推荐。
- **audio.cpp（0xShug0）**：纯 C++ 音频推理引擎（TTS/ASR/变声/音乐/音效，Apache-2.0），形态很契合；排除原因：2026-06 才发布、单维护者起源、API 稳定性与长期维护未经验证，本次只作观察名单，不正式收录。
- **Cline / Continue.dev**：均有审批机制的编程助手；排除原因：Cline 以 VS Code 插件形态为主、与 Marguerite 的 Rust/Tauri 桌面端集成路径不如 OpenCode 的独立 CLI/服务+桌面 App 直接；Continue 本次未逐项打开仓库页核实星数、许可与最近活跃，故不收录、不编造数字。

### C.5 E 路排除

- **Temporal（temporalio/temporal）**：与 Restate 同属事件历史重放形态，生态最大、SDK 最多（Go/Java/Python/TypeScript/.NET/Ruby/PHP/Rust），MIT 许可；但部署与确定性约束重，本轮 Restate + Trigger.dev 已覆盖“重放 vs 检查点”两种形态，不再重复收录（依据为 Vercel 对比表，未打开其仓库页核实星数）。
- **Inngest**：事件驱动 step 函数、每步持久化检查点的思路本与 Marguerite 很贴，但**服务端为 SSPL v1.0，源码可见、不是 OSI 开源**（SDK 为 Apache-2.0），与 Marguerite 闭源发行方向有许可冲突风险，排除（依据为 Vercel 对比表与 2026 年对比文章）。
- **eyaltoledano/claude-task-master（Taskmaster）**：PRD→任务分解→MCP/CLI 的任务管理系统，方向很贴，但**许可证不明**：GitHub 无 SPDX 标识，LICENSE 文本为 MIT + Commons Clause（限制出售）；且最后推送为 2026-04-28，已停滞约 7 个月；许可模糊 + 停更，排除。
- **GSD（get-shit-done）**：'讨论→计划→执行→验证→交付'的个人开发者工作流，方向很贴，但原仓库 gsd-build/get-shit-done 已归档、现迁至 open-gsd/gsd-core，另有多个 fork（0Shard、daviluisjs 等），本轮未打开 canonical 仓库核实，暂不收录。
- **vibehat/claude-task-manager**：自述 Under Active Development 的早期项目，只是 Task Master 的 UI 层，无独立任务模型，排除。
- **steveyegge/gastown（Gas Town）**：Beads 上层的多智能体编排层，与 Beads 重叠，本轮未打开核实，排除。
- **Hatchet**：对比文章中列为重放形态的同类引擎，未打开核实，排除。
- **cmu-lib/ai_evaluation_framework_tool 的 durable-workflows SKILL.md**：只是方法论 Skill 文档（决策树 + “每次任务后必须检查点”的硬门），非可运行产品，排除；但其“检查点纪律”清单可作协作方舟规则参考。

## 补充（2026-12-12）

另有一篇第四篇视频专项补充文档 `~/workspace/marguerite-inspiration/evoflow-supplement-video-libtv-2026-12-12.md`：吸收 Noah 用豆包做 Marguerite 发布宣传片的经验（营销思维框架、11 镜脚本、两段生成提示词的 playbook 提炼与豆包链路公开核实），深研 LibTV，核实 Codex/Qoder CN/Trae/Cursor/WorkBuddy 的视频能力，补充即梦、可灵、海螺、Vidu、PixVerse、Runway、Luma、OiiOii 八个视频平台与分镜画布工具，并以 text-to-SFX 专节填补本文附录 B 第 11 条的音效缺口（本地主力 MOSS-SoundEffect v2.0 Apache-2.0、Earshot 改判收录、audio.cpp 成熟度更新、Woosh 许可说法修正），逐条对照见第四篇 §7，Marguerite Video 模式 P0/P1/P2 落地清单见第四篇 §8。
