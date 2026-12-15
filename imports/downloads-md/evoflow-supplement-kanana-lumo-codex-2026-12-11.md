# 补充调研：Kanana-2-o-1.3b × Lumo Code × Codex/Claude Code × MAI Code 2.1 × 语音与复用 —— 给 Marguerite 桌面端

> 核实时间：**2026-12-12 北京时间**（各路抓取时间为 2026-12-11 21:27–21:29 UTC，即北京时间 2026-12-12 05:27–05:29）
> 方法：只读调研。6 路并行：截图项目逐项核实（Kanana、Lumo Code、Codex/Claude Code、MAI Code 2.1、Gemini Transcribe/Claude Explore/OpenAI 下线）+ 更多相关项目补充。GitHub、Hugging Face、官方博客与文档均通过公开 web 搜索与页面文本读取核实。**没有克隆、下载、安装、运行任何东西，没有改动任何仓库。**
> 覆盖声明：凡写“未核实”即本次未找到可信原文，不推断、不编造。数字均注明来源与口径；二手转述一律标注。
> 许可前置（全文最高优先级）：**“源码可见”不等于“开源”**。本文区分三类——OSI 开源许可（MIT/Apache-2.0/GPL-3.0 等）、源码可见/自定义许可（Kanana Open License、Gemma Terms、PolyForm 等）、专有（Claude Code、MAI Code、GPT-6.2 等）。Marguerite 是要商业化的产品，任何“借鉴”都以不复制受限代码、不违反许可为前提，详见 §4.6。
> 本文档是《EvoFlow × 玻璃拟态 × Higgsfield 调研文档》的补充篇（旧文档：`~/workspace/marguerite-inspiration/evoflow-glassmorphism-higgsfield-2026-12-11.md`），单独成篇，不重复旧文档内容。
> 文档语言：简体中文。截图上方的 Muse 玩偶头像水印是 Muse App 的界面元素，不是内容，已忽略。

---

## 1. 总览

### 1.1 六张截图各是什么

| 编号 | 文件 | 内容（截图可见） | 在本文中的角色 |
|---|---|---|---|
| 图 5 | `1000103680_5_1kpq.jpg` | 信息流三条：(1) Codex CLI v0.177.0 卡片（turboai.dev，December 11, 2026）“keep live output when switching conversations, Cloud / plugins, Vim counts”；(2) Kakao 开源 1.3B 端侧全模态模型 Kanana-2-o-1.3b 帖，附韩文性能对比柱状图（对手 LFM3-Omni-2B、HyperCLOVAX-SEED-Omni-8B、Raon-Speech-9B）；(3) Proton 开源 Lumo Code 标题（仅标题可见） | Codex、Kanana、Lumo 的来源帖 |
| 图 6 | `1000103681_6_ukf8.jpg` | (1) Kanana 柱状图（续）；(2) Lumo Code 全文：能读代码、改文件、跑命令和测试，每处改动都先给用户看，默认 Lumo 2.0 Max，也能通过 Ollama 或 LM Studio 跑本地模型，或换 Anthropic/OpenAI 模型；(3) Gemini Transcribe 1 帖：Google 12 月 10 日发布了 Gemini Transcribe 1 与 Gemini Transcribe（后半截被截断） | Lumo、Gemini Transcribe 的来源帖 |
| 图 7 | `1000103679_7_3ucp.jpg` | (1) 顶部半可见帖：“三封验证码”，15:14 第一封、15:20 第二封、15:23 最新一封验证码，带“立即开始”按钮；(2) Codex 0.177 切会话保留实时输出全文；(3) 底部 Kakao 帖（部分可见） | Codex 的来源帖；“三封验证码”只作未核实线索 |
| 图 8 | `1000103677_8_by41.jpg` | (1) 顶部半可见：Artificial Analysis 给 MAI Code 2.1 打出 53 分，与 Codex 中的 GPT-6.2 Astra 持平，很快会进 GitHub Copilot 和 Microsoft Foundry，现在还无法直接用（部分文字被 Muse 玩偶水印遮挡）；(2) Claude Code 2.1.345 全文：断掉的工作流按 p 续跑，npm 旧版问题修复，配 emergent.fm 卡片（github.com，10 Dec 2026） | MAI、Claude Code 的来源帖 |
| 图 9 | `1000103678_9_2hke.jpg` | “动态”信息流：(1) MAI Code 2.1 每任务 0.52 美元、追平 GPT-6.2 Astra 全文；(2) Claude Code 2.1.345 按 p 续跑（下半截被截断） | MAI、Claude Code 的复核帖 |
| 图 10 | `1000103682_10_ifrz.jpg` | (1) 顶部半可见：12 月 8 日 Abheesht Tripathi 文章，OpenAI 关闭一批旧模型（gpt-5、gpt-5-mini/nano、gpt-5-pro、o3 等），文末提到 GPT-6-luna；(2) Claude 推出 Explore，同事做的应用可直接复用（“Make your own”给私人副本，公开页面不用登录也能逛）；(3) ChatGPT 网页版与 Codex Web 故障已修复（OpenAI 状态页） | OpenAI 下线、Claude Explore、故障通知的来源帖 |

### 1.2 一句话总览

本批截图的核心线索是三条主线：**端侧化**（Kanana 1.3B 全模态、MiniCPM-V、Gemma 3n——小模型离线看图听音）、**隐私与审批**（Lumo Code、apogee、Privateer——改动前审批 + 本地模型 + BYOK）、**不断点**（Codex 会话保持、Claude 工作流按 p 续跑、DBOS/LangGraph 检查点——长任务中断后不从头来）。外加两条辅助线：**语音转文字**（Gemini Transcribe 1、FunASR、whisper.cpp）与**复用分发**（Claude Explore、bolt.diy、Dyad）。性价比坐标由 MAI Code 2.1（53 分、$0.52/任务）与 Qwen3-Coder-Next、DeepSeek-V4 提供。

---

## 2. 截图项目逐项核实

### 2.1 Kanana-2-o-1.3b（Kakao 端侧全模态模型）

**事实摘要**

- **发布：** Kakao，**2026-12-11**（韩国时间）发布权重并同步发表技术博客《자체 멀티모달 기술을 하나로, 온디바이스 옴니모달 AI 모델 Kanana-2-o-1.3b 개발기》。模型卡 News 栏写明 `2026/12/11：Released the kanana-2-o-1.3b model weights`。
  - 依据：<https://huggingface.co/kakaocorp/kanana-2-o-1.3b>；博客：<https://tech.kakao.com/posts/853>（本次抓取只返回标题与发布时间，正文未取到，博客细节引自英文转载，已标注为二手）
- **定位：** Kanana-2-o 系列（omnimodal 系列）。输入文字 / 图像 / 音频，**只输出文字**，不支持语音回复与图像生成。
- **参数量：** 名义 1.3B，**实际总计约 1.53B**（含编码器）：语言模型 kanana-2-1.3b-instruct 1.29B；视觉编码器 kanana-2-vision-encoder-tiny 98.7M；视觉投影器 2×2 patch merger（MLP）6.8M；音频编码器 kanana-2-audio-encoder-tiny 122M；音频投影器 1-D C-Abstractor 11M。视觉与音频编码器均为 Kakao 自研。
  - 依据：同上模型卡
- **发布渠道：** Hugging Face（唯一官方发布渠道）：<https://huggingface.co/kakaocorp/kanana-2-o-1.3b>，含三个分支：`main`（BF16 全量）、`w4a16`（4-bit 量化版）、`dflash2`（约 259M 的 DFlash2 推测解码草稿模型）。**未找到 Kanana-2-o-1.3b 的独立 GitHub 仓库**；能查到的只有旧的 Kanana 系列总仓 <https://github.com/kakao/kanana>（内容为 Kanana 1.5，2025 年建仓，与本次发布无关）。建模代码、vLLM 插件 `vllm/`、启动脚本 `serve.sh` 随 Hugging Face 仓库发布。
- **许可证：Kanana Open License Agreement（自定义许可，非 OSI 开源许可）。** 权重与随仓代码均受同一份 LICENSE 约束，未见 Apache-2.0 / MIT。
  - 依据：<https://huggingface.co/kakaocorp/kanana-2-o-1.3b/blob/main/LICENSE>
- **评测构成（已按模型卡表格逐项计数核实，共 52 项、6 组）：** 文本 15 项；通用视觉 17 项；韩语视觉 4 项（KoNET、KoOCRBench、KoEntity、MIA-Bench-Ko）；通用音频 12 项；韩语音频 3 项（KVoiceBench、KMMAU、KoALa）；全模态 1 项（OmniBench）。另有自研多人 ASR 基准（与 Gemini-3.8-Flash 对比）不计入 52 项。**全部为厂商自测，尚无第三方独立复现。** 方法论：无 † 号分数由 Kakao 在同一环境自测；带 † 号的对手分数引自对手方报告或基准论文；KoNET 改用 `gpt-6.1-terra` 而非官方默认裁判 `gpt-4o-mini`。
- **截图柱状图 6 个平均分核实结果：**
  - 韩语图像 **74.1**：可复算，(60.20 + 93.36 + 68.70 + 73.93) / 4 = 74.05，属实；比 HyperCLOVAX-SEED-Omni-8B（61.0）高 13.1 分。
  - 韩语音频 **65.6**：可复算，(50.00 + 76.32 + 70.60) / 3 = 65.64，属实。**纠正：任务简报里转述的截图数值“65.8”应为误读，官方数为 65.6**；仅比 Raon-Speech-9B（65.3）高 0.3 分。
  - 文本 50.7、图像 54.3、音频 73.5、视听觉问答 43.5：**官方文字表中没有这 4 个平均分**，只存在于柱状图图片中；社交平台截图 OCR 转述与之一致，但属二手转述。其中视听觉问答 43.5 与表内 OmniBench 43.52 四舍五入一致，可间接佐证；其余三项因量纲混杂（MT-Bench 为 10 分制、其余多为百分制）无法用表内数字复算。
  - “击败 8B/9B 对手”的说法**只在韩语图像与韩语音频两个平均分上成立**，且韩语音频仅赢 0.3 分。单项上它多处落败：MMLU 57.81 vs LFM3-Omni-2B 61.43；OmniBench 43.52 vs 46.32；BFCL-v3 多轮 10.13 vs 14.50；KoNET 60.20 vs HyperCLOVAX-SEED-Omni-8B 68.91；KVoiceBench 50.00 vs Raon-Speech-9B 66.62。领先的单项包括 KoMT-Bench 6.64 vs 5.01、OCRBench 84.10 vs 80.60、KoOCRBench 93.36 vs 54.25、韩语 ASR KsponSpeech clean 字错率 7.31% vs 27.47%、LibriSpeech clean 词错率 2.26% vs 2.59%。
- **能否本地跑：**
  - 官方推理方式**只有 vLLM（GPU 服务器路线）**：vLLM 0.34.0 + 随仓插件，`bash serve.sh --gpu 0 --port 8000`，暴露 OpenAI 兼容接口；另有 WebSocket 流式 STT 端点。上下文：官方 vLLM 启动命令设 `--max-model-len 32768`。
  - 体积：BF16 约 3.06 GB；W4A16 4-bit 量化版约 1.16 GB（该体积数字出自 Kakao 技术博客的英文转载，模型卡文字部分未写 GB 数）。支持流式 STT 与韩英互译、最多 7 人 / 最长 20 分钟的多人转写（带说话人标签与时间戳）、文字或语音触发的工具调用（标准 OpenAI `tools` 接口）。
  - **官方未提供 Transformers 直接加载、llama.cpp、MLX、ONNX 或任何手机端 runtime；未给出任何手机型号、内存占用、延迟或功耗数字。** “能在手机上跑”是定位宣称；DFlash2 加速 1.6–4.8 倍是在 A100 GPU 服务器上用 vLLM 测的，不代表手机表现。第三方 GGUF / MLX 量化版已出现，但均为**纯文本版（视觉与音频编码器被去掉）**，失去全模态能力，且非官方发布。
- **中文能力：未核实，且官方表述偏向否定。** 模型卡明确定位为“a compact model for Korean and English”，Limitations 一节原话：“Performance on languages other than Korean and English has not been evaluated and may be poor.”（韩语、英语以外语言未经评估、可能很差）。Kanana-2 大模型系列虽支持 6 种语言（含中文），但那是另一系列，不能套用到 Kanana-2-o-1.3b 上。中文文本、中文 OCR、中文语音均无官方评测数字。

**许可证结论（直接影响 Marguerite）：** 不是 OSI 开源许可。Kanana Open License Agreement 要点：授予非独占、全球、不可转让、免版税的有限许可，允许下载、复制、修改、再分发与做衍生品，但须遵守 Kakao《负责任 AI 指南》，再分发须附 LICENSE、标明修改、附 NOTICE 文件并在网站/界面/文档显著位置标注 **“Powered by Kanana”**，用其产出训练新模型时新模型名须加 Kanana 前缀。**第 4.1 条是关键限制，三类行为须另行取得 Kakao 的单独商业许可（且是否授予由 Kakao 自行决定）：** (i) 通过 API / 云平台向第三方提供或转售访问；(ii) 作为系统集成或本地部署方案的一部分向第三方提供或转售；(iii) **嵌入到提供给第三方的端侧（on-device）产品中**。第 4.2 条明确：除上述三类外，自己开发与运营自有服务无需商业许可。准据法为韩国法律，争议在首尔仲裁。
- **对 Marguerite 的直接含义：** 把它作为可选后端跑在自己的服务器上供自有服务调用，大致落在 4.2 条的免费范围；但**把它打包进发给用户的桌面端 / App 里（典型的 on-device 嵌入第三方产品）正好撞上 4.1(iii)，须先拿到 Kakao 的单独商业许可**，且能否拿到由 Kakao 自行决定。未获许可前不得将其作为 Marguerite 的内置离线模型发行。

**与 Marguerite 的相关度：中等偏低。** 它验证了 1.5B 量级单模型同时看图、听音、读文并做工具调用的可行形态：1.16 GB 的 4-bit 体积与 OpenAI 兼容的 vLLM 服务形态，与 Marguerite“本地优先 + BYOK”路线在架构上是同构的——多人转写、流式字幕与语音工具调用是现成的功能对标，对 Video 模式（口播/会议素材转写）、Office 模式（文档 OCR 与会议纪要）有参照价值，对 Mallow 桌宠则是“听懂语音指令再看屏幕”的低成本交互原型。但硬伤有三条：第一，语言——只为韩语与英语优化，中文能力官方明确“未经评估、可能很差”，而 Marguerite 的用户首先是中文用户；第二，许可——嵌进桌面端/App 属于须另行谈判的商业许可场景，与 Marguerite 闭源发行计划直接冲突；第三，能力与落地——1.3B 底座通用推理与代码能力偏弱（MMLU 57.81、MBPP 66.14），只出文字、不出语音，官方又只给 GPU 服务器的 vLLM 路线、没有桌面/手机端官方 runtime。结论：列入灵感库持续观察（等中文评测、第三方复现与官方端侧 runtime 出现后再评估），不排期接入。

### 2.2 Lumo Code（Proton 隐私编程智能体）

**事实摘要**

- **发布：** Proton 官方博客《Lumo Code and API: Private AI for coding and building》发布于 **2026-12-10T10:53:49**，同日推出 Lumo Code 与 Lumo API，称两者最初是 Proton 内部团队自用工具，现向公众开放。
  - 依据：<https://proton.me/blog/lumo-code-api>
- **仓库：** **ProtonLumo/lumo-code**，公开仓库，默认分支 `main`，创建于 **2026-12-10T10:27:51Z**，抓取时共 2 个提交、130 星、8 个复刻，当前提交 `c2d697cda58e03c1d4749429618475aa187084ae`（星数与提交数为抓取瞬间快照，会变）。
  - 依据：<https://github.com/ProtonLumo/lumo-code>
- **形态：** 仓库为 Rust 项目；产品是**终端编码智能体**，不是图形桌面应用。官方博客称其可在 Zed 及其他支持 Agent Client Protocol（ACP）的编辑器中作为编码智能体使用。开发者文档站：<https://developer.proton.me/>，下设入门、登录与计划、权限模式、私有仓库、隐私模式、复核与验证、CI、编辑器、MCP 等指南。
- **功能机制：** 在项目文件夹内启动，描述需求；它读相关文件、做编辑、跑命令和测试，并边做边展示工作过程。用途示例：跨代码库追踪回归、升级依赖并修复随之出现的问题、实现功能。作用域边界：只能在启动时所在的项目文件夹内读写；命令以启动用户的权限运行，因此跑命令前会先询问。项目知识：读取 `AGENTS.md`（若项目已有则读 `CLAUDE.md`），在记忆文件中保存项目笔记，按需加载 Skills；`lumo insights` 可回顾近期会话、把教训存入记忆。钩子（hooks）可在编辑后跑格式化工具，或在工具运行前做检查；权限规则可禁止推送代码等动作。集成：通过 MCP 连接 Slack、Atlassian、GitHub、Sentry、Proton Mail 等，也可自加 MCP 服务器；已在 Lumo Desktop 中建好的 MCP 连接也可复用。Hunting 模式监视已连接工具中的错误追踪、看板、日志、失败的 CI 与工单，按来源与严重度阈值在 Slack、邮件或桌面提醒；开启修复时，在独立检出中准备补丁、跑测试、在 GitLab 上开草稿合并请求，**永不自行合并**，由用户决定发什么。脚本与 CI：可用单条提示词命令行运行，输出纯文本或 JSON。
  - 依据：同上官方博客；<https://developer.proton.me/lumo-code/guides>
- **“每处改动都先给用户看”的审批机制（最权威来源：官方开发者文档《Permission modes and approvals》<https://developer.proton.me/lumo-code/guides/permissions>）：**
  - 四种模式（`shift+tab` 切换，或 `/mode` / `lumo --mode plan`）：`ask`（默认：读文件是、改文件先问、跑命令先问）、`auto-edit`（改文件是、跑命令先问）、`plan`（只读探索模式）、`yolo`（全放行）。官方建议 `yolo` 只用于易恢复的项目（如干净的 git 检出）。
  - 逐项询问时：改文件前展示 diff，跑命令前展示确切命令；按 `y` / 回车为仅本次允许，`a` 为本会话内允许该工具，`n` / `Esc` 为拒绝，智能体会被告知并继续做其他事。
  - **始终要问的危险命令**：在所有模式（含 `yolo`、含已按 `a`）下都必问，且无“始终允许”选项，包括递归删除（`rm -rf`）、换用户执行（`sudo`、`doas`）、下载后管道进 shell（`curl … | sh`）、改写 git 历史或丢弃工作（`git push --force`、`git reset --hard`、`git clean -fdx`、`git checkout .`）、磁盘与权限工具（`dd`、`mkfs`、`chmod 777`）。请求会说明为何询问。
  - **外部内容污染后升级**：一旦会话读过网页、MCP 工具结果、网络命令输出或 Lumo 网页搜索结果，本会话余下时间（含恢复会话）对跑命令、取 URL、调用非只读 MCP 工具、改文件都要重新询问，即使在 `auto-edit` / `yolo` 下、即使已按 `a`；无人值守运行（`lumo -p` 等）下这类调用直接拒绝。唯一例外是逐字取回已抓取页面中出现的链接，最多 20 次。
  - **规则文件**：`~/.lumo/permissions.json`（全局）或 `.lumo/permissions.json`（单项目），可写 `allow` / `ask` / `deny` 规则，工具名如 `filesystem__fs_write`、`bash__run`、`mcp-github__*`；优先级为 `deny` 最高，其次为 `plan` 模式拒绝非读操作、改 Lumo 自身设置与始终要问的命令，再次为 `ask`，最后为 `allow`。项目文件的 `allow` 规则须先运行 `lumo trust` 检查信任后才生效，`ask` / `deny` 可直接生效；项目钩子、MCP 服务器与 Hunt 设置同理。
  - **事后复核**：按 `Ctrl+R` 可按文件逐个查看本会话全部改动，支持统一或并排 diff，可对单行写评论并把反馈发回智能体再改一轮。
  - **可验证记录**：每会话保留哈希链式签名活动记录，运行 `lumo verify` 可检查记录是否被篡改、文件是否仍与智能体留下的状态一致。
  - **沙箱**：官方明确建议在沙箱（容器/虚拟机/开发容器/一次性机器或独立用户）中运行，尤其在 `yolo` 模式、不可信代码或机器存有凭据时；审批与检查只是安全网，不是边界，Lumo Code 本身不创建沙箱，以启动用户的权限运行。
  - 与 Claude Code 的异同（只写查到的）：Proton 官方博客仅在隐私语境中点名 Claude Code 与 OpenAI Codex 为“美国编码智能体”，称使用它们可能把产品背后的思考交给提供方并受美国政府数据请求约束，未给出与 Claude Code 审批机制的逐项对比。第三方实测文章称 Lumo Code 的 `y` / `a` 批准、过长 diff 须先展开才能批准、命令逐条展示等流程“Claude Code 用户会觉得熟悉”，差异主要在默认模型路径与隐私设计，而非审批交互本身（第三方说法，非官方口径）。
- **模型链路：**
  - 默认模型 **Lumo 2.0 Max**，运行在 Proton 位于瑞士与欧盟的基础设施上，受欧洲隐私法保护；请求永不用于训练；保存到 Lumo 账号的会话使用零访问加密，Proton 也读不到。**Proton 官方博客未说明 Lumo 2.0 Max 的基底模型，也未声称是 Proton 从零自训的模型。** 基底为智谱 Zhipu AI 的 GLM-5.3 开放权重模型、Proton 仅做少量提速优化的说法，来自 Proton 机器学习与 AI 工程总监 Eamonn Maguire 接受 The New Stack 采访时的表述，经多家二手报道转述，应视为“有出处的报道”，不是 Proton 官方博客确认的规格。
  - 换 Anthropic / OpenAI 模型（走 API Key）：官方博客称可接 Anthropic 或 OpenAI 的模型，Lumo Code 会按不同模型家族调整提示词与工具调用。首次运行 `lumo` 时可选“用自己的 API Key”，提供方列表为 Claude（Anthropic）、OpenAI、OpenRouter，或本机 Ollama / LM Studio；粘贴的密钥在 macOS 进 Keychain，在 Linux 与 Windows 进仅本人可读的 `~/.lumo/secrets.json`；若已设置 `ANTHROPIC_API_KEY` / `OPENAI_API_KEY` / `OPENROUTER_API_KEY` 环境变量，则优先用环境变量且不保存。之后 `/model` 换模型，`lumo setup` 换提供方，`lumo --provider <name>` 只换单次运行。
  - 换提供方后隐私边界随之改变：发往其他提供方的请求不经过 U2L 加密，直接发给该提供方，按该提供方的条款决定保留时长与是否用于训练；每条请求都带有消息与智能体读取的代码文件，因此安装向导会建议开启隐私保护，但官方承认它不能拦住所有内容。
  - Ollama / LM Studio 本地模型：官方博客称可通过 Ollama 或 LM Studio 跑本地模型；本地模型不需要密钥，也**不需要 Proton 账号**，无账号时会话只保存在本机。GitHub README 补充：支持任意 OpenAI 兼容端点，包括 OpenAI、OpenRouter、Ollama、LM Studio 等。第三方实测称在未登录 Proton 账号的情况下，用 Ollama 本地模型完成了真实改代码、跑测试的过程（第三方佐证）。
  - 隐私设计（官方依据与边界）：请求在用户电脑上加密后发往 Lumo 的欧洲推理服务器，包括消息、读取的代码、工具调用及其结果、图片；中间环节无法读取；推理服务器不保留对话日志；请求永不用于训练；保存到账号的会话用零访问加密。关键限定——**不是端到端加密**：开发者私有仓库指南明确写道，模型必须读到请求才能回答，因此这属于用户到 Lumo（U2L）加密，Proton 也不称之为端到端加密；`--no-u2l` 可关闭（仅供调试，启动屏会警告）。可选隐私模式：在请求离机前，把邮箱、电话、卡号、API Key 及用户指定的词替换为占位符，收到回复后再还原；也可由本机模型识别人名与地名；该模式对第三方模型也生效，但第三方自身的处理政策仍适用。本地明文短板（官方自述）：`~/.lumo/sessions/` 下的会话文件与改动前文件副本（`~/.lumo/blobs/`）为纯文本，仅靠本机文件权限保护；Linux 与 Windows 下的登录凭据在仅本人可读的 `~/.lumo/credentials.json` 中，macOS 在 Keychain 中。账号同步控制：`lumo --no-sync`（单次）、`LUMO_NO_SYNC=1`（全部）或用 API Key 运行，可使会话不上账号。
- **价格与可用性：**
  - 软件本身免费安装，但使用须带 API Key。官方博客计划表脚注原文：“Lumo Code requires an API key. Bring your own from a supported provider, or use a Lumo API key with Ultra.”
  - Proton 账号是否必需：分路径。用 Proton 托管的 Lumo 模型须登录 Proton 账号并持有含 Lumo API 的计划；用自己的第三方 Key 或本地模型则按开发者指南不需要 Proton 账号。首次运行 `lumo` 时由用户在两种路径中选择，可用 `lumo setup` 重新选择。
  - 含 Lumo API 的计划（开发者指南）：Lumo Ultra、Lumo Professional、Proton Workspace Premium、Proton Visionary；组织席位亦可。Lumo Plus 单独或作为附加包均不含 API；免费计划或 Plus 用户在登录 Lumo 路径时会被引导到 Ultra，或改用自己的 API Key。
  - 官方博客公布的消费档（年付口径，美元）：Free $0、Basic 自 $9.99/月、Plus 自 $19.99/月、Ultra 自 $39.99/月；Ultra 含每月 $50 API 额度；Visionary 得 Ultra 全部功能但每月 API 额度为 $5（博客计划段原文）；Professional 与 Workspace Premium 每用户每月 $5；额外额度自 $20 起购。
  - 官方博客公布的 API 按量价（每百万 token，美元，抓取到的官方博客版本）：Lumo Lite 输入 $0.25、缓存输入 $0.03、输出 $1；Lumo Max 输入 $1.50、缓存输入 $0.30、输出 $5。包含额度先扣、当月过期；购买额度有效期 12 个月；用 Lumo API Key 的 Lumo Code 请求从同一余额扣。
  - 平台：macOS、Windows、Linux 三平台终端工具。安装方式：macOS（Apple Silicon 或 Intel）与 Linux（x86_64 或 arm64）用 `curl … install.sh`，Windows（x64，或 ARM 经模拟）用 PowerShell `irm … install.ps1`；安装器校验 SHA-256，装到 `~/.local/bin` 或 Windows 的 `%LOCALAPPDATA%\Programs\lumo`；Linux 构建为静态二进制；`lumo update` 更新。
  - Lumo API 本身：OpenAI 兼容端点，支持聊天补全、流式、多轮对话、视觉与工具调用；仪表盘可创建密钥、设过期、撤销，并查看调用与 token 用量。
- **截图中的版本号“0.2.1？”未核实。** 本次打开的官方博客与 GitHub README 均未声明当前版本号；README 仅以 `LUMO_VERSION=0.2.0` 作示例。第三方信息互相矛盾：AUR 包标 0.6.1-1，另一篇第三方实测称其运行的是 0.6.4。0.2.1 既未在官方来源确认，也无法用第三方互相印证，**应视为未核实**。

**许可证结论：** 客户端代码 **GPL-3.0，是 OSI 认可的开源许可证**（GitHub 仓库元数据与多家报道均标为 GNU General Public License v3.0；AUR 包信息标为 `GPL-3.0-only`）。但代码与模型必须区分：开源的是 Lumo Code 终端智能体客户端代码，不包括 Proton 的推理服务器、不包括 Lumo 2.0 Max 模型本身（基底据二手报道为 GLM-5.3 开放权重模型，但“开放权重”不等于模型训练数据与训练代码开源，Proton 官方博客也未公布模型许可证）。Lumo API 服务端是否开源：官方博客称“把 Lumo Code 与 Lumo API 做成开源并向公众提供”，但本次核实只找到 Lumo Code 一个公开仓库，未找到 Lumo API 服务端的公开仓库或许可证，**不能认定 API 服务端已开源**。实际可复现性有重大保留：GitHub README《Building from source》一节明确写道，目前尚无法从该仓库自行构建，因为它依赖 Proton 内部 Rust 注册表中的 crate（`spedri`、`proton-foundation-search` 及 Proton 的加密 crate），外部无法访问；Proton 称计划近期发布这些 crate，届时再补构建说明。在此之前，只能运行官方预构建二进制，审计只能读代码、不能独立复现构建。
- **对 Marguerite 的直接含义：** GPL-3.0 为强 copyleft 许可证，若把 Lumo Code 代码直接并入 Marguerite 并分发，须遵守 GPL-3.0 的源码提供与同许可证要求；只借鉴其权限模式、diff 复核、签名记录等设计思路而不复制代码，则不在此限，但仍须以法务确认为准。

**与 Marguerite 的相关度：高（设计参考），低（直接集成）。** 最有参考价值的不是它的模型，而是它把“隐私优先 + 本地优先 + BYOK”做成一套可落地的默认配置：默认走 Proton 瑞士与欧盟托管的 Lumo 2.0 Max，同时允许一键切换到 Anthropic / OpenAI / OpenRouter 的自带 Key，或完全离线的 Ollama / LM Studio 本地模型，且换提供方时明确告知隐私边界随之改变；这与 Marguerite“本地优先 + BYOK”的路线方向一致，可作为 Coding 模式的模型切换与隐私提示文案的参照。更值得直接借鉴的是它的审批与复核设计：默认 `ask` 模式逐项展示 diff 与确切命令、`plan` 只读模式、`yolo` 模式、危险命令在任何模式下都必问、外部内容污染后全会话重新审批、`deny` 优先于 `allow` 的规则文件、项目配置须 `lumo trust` 才能放行 `allow` 规则、事后 `Ctrl+R` 按文件 diff 复核加行级评论、以及哈希链签名会话记录供 `lumo verify` 验证，这些都比一句笼统的“改动前审批”更完整，且多数是设计层面的思路，可在不复制 GPL-3.0 代码的前提下吸收进 Marguerite 的 Coding 模式。局限同样明显：第一，Lumo Code 是终端 CLI 智能体，不是桌面图形应用，Marguerite 若要把它作为 Coding 模式，需要自己做图形界面、ACP 或命令行桥接，不能直接“搬一个桌面端”；第二，它的隐私承诺只在走 Proton 自家模型时成立，换第三方模型即回到该提供方的政策，本地模型才真正不出本机，而默认的 Lumo 2.0 Max 仍须把代码发往 Proton 服务器（虽经 U2L 加密、无日志、不训练，但明确不是端到端加密），且基底模型据报道为第三方开放权重模型、编码能力又无公开基准，Marguerite 不能只凭“隐私”标签就把它当作主力模型；第三，GPL-3.0 强 copyleft 与“目前无法从源码构建”的现实，意味着 Marguerite 只能读其设计、不能直接并入其代码，更不能把它当作可独立复现的开源依赖。

### 2.3 Codex CLI v0.177.0（OpenAI）

**事实摘要**

- **版本与发布日期：0.177.0，2026-12-11。** OpenAI 官方 changelog 将其列在 2026-12-11 条目下，安装命令为 `npm install -g @openai/codex@0.177.0`。同日另有补丁版 0.177.1（也在 2026-12-11），其官方 changelog 条目只有安装命令与 GitHub 链接、无功能说明；另有 0.176.1 同日发布。因此 0.177.0 是当日的功能版，不是当日最新版。
  - 依据：<https://developers.openai.com/codex/changelog>
  - “00:32 UTC”这一精确时刻未见于官方 changelog 正文，是多家第三方转述的 GitHub 发布时间（如 <https://www.turboai.dev/blog/codex-cli-v0-177-0> 的配套分析称 11 December 2026, 00:32 UTC），按“官方日期已核实、精确到分钟未直接核实”处理。另注：本次直接打开 <https://github.com/openai/codex/releases/tag/rust-v0.177.0> 返回 403，未能直接读到 GitHub 发布页原文。
- **会话切换保留实时输出：真实机制是本地 TUI 视图保持 + Cloud 线程复用，不是官方 changelog 已证实的“云端任务在后台继续跑”。** 官方原文只有一句：“Switch between conversations, side chats, and Command Center tasks while preserving live output and editor state.”（#66555、#66565、#66586、#66599）。四个 PR 的标题进一步说明机制：#66555 “Keep live TUI thread views when switching conversations”、#66565 “Keep live TUI thread views for side chats”、#66586 “Keep live TUI task views across Command Center switches”、#66599 “Reuse live Cloud threads when switching views in the TUI”。即：切换时 TUI 不销毁/重载当前会话的实时输出视图与编辑器状态（草稿、光标、排队中的输入），Cloud 会话切换视图时复用已有 live 线程而非重新加载。官方 changelog 没有写“离开期间模型继续生成、回来时已推进到某处”，也没有写“切换会暂停任务”。第三方解读（如“离开时回复继续流式传输”）属于推断，未核实，不应作为事实引用。turboai 的转述与官方一致，仅写“live thread views stay rendered…Cloud threads are reused…rather than reloaded”。
- **`/plugins` 在 Cloud 里的真实含义：仅“搜索已装 ChatGPT 插件 + 用自动补全提及”，官方 changelog 未说“在 CLI 里运行/安装插件”。** 官方原文：“Search installed ChatGPT plugins with `/plugins` in Cloud and mention them using autocomplete.”（#66558、#66567、#66589）。三 PR 标题分别是：#66558 “Add an account plugin catalog for the Cloud picker”、#66567 “Enable mentions for installed plugins in Codex Cloud”、#66589 “Show installed ChatGPT plugins in Cloud `/plugins`”。即新增的是发现层（按账号拉取已装插件目录）与提及层（在 composer 里自动补全、提交为插件引用，重新提交时提及不丢失）。它不等于在本地 CLI 里执行插件，也不等于可以安装新插件；插件本身的执行仍在 Cloud/ChatGPT 一侧，此前 Codex 网页端已支持用 @ 提及已装插件（第三方教程，2026-11-20），0.177.0 的 changelog 本身未说明执行路径是否改变。注意区分：这是 ChatGPT 插件（账号级），不是 Codex 自身的 Agent Plugins（`plugin.json` hooks，0.175.0 已有）。
- **Vim counts：Vim 模式支持数字前缀重复。** 官方原文：“Use numeric counts such as `3w` and `2dd` in Vim mode, alongside new `P`, `X`, and `S` bindings.”（#66562、#66588）。即 `3w`＝向前移 3 个词、`2dd`＝删 2 行这类“次数 × 动作”语义，另新增普通模式 `P`、`X`、`S` 绑定。官方未展开三键的具体行为，按原文只列键名。
- **同版其他值得注意的点（官方 changelog）：** Dot 会话中显示自动化审核卡片与任务状态；OpenTelemetry 信号可经已有凭据的托管网关导出；项目指令加载超时放宽到 5 分钟；恢复 worker 时保留工作区元数据的沙箱保护。相关修复：自动压缩期间发出的 steering 消息能到达下一次模型请求；编辑并重新提交旧提示时插件提及会被保留；转向输入与附件会带入 turn metadata。

**许可证结论：Codex CLI 是 Apache-2.0，开源。** 仓库为 `openai/codex`（Rust CLI + SDK + app server）。结论依据：npm 元数据 `license = Apache-2.0`、PyPI 页注明“The package is licensed under the repository Apache License 2.0”并链接到仓库 LICENSE 文件、多家对照文章一致认定 Apache-2.0（<https://pypi.org/project/openai-codex/0.177.1/>；<https://parallel.ai/articles/codex-vs-claude-code>）。但本次未直接打开仓库 LICENSE 文件原文（GitHub 发布页亦 403），故标注为“多源一致、未读 LICENSE 原文”。注意范围：Apache-2.0 只覆盖 CLI/SDK/app server，模型、Codex Cloud 服务与 IDE 扩展不在开源范围内。

**与 Marguerite 的相关度：** 可直接学的都是“状态与断点”层面的模式，不依赖对方的云：Codex 的做法提示桌面端应在切换会话/模式时把每个任务的实时输出缓冲、编辑器草稿、排队输入按任务分别保留、切回时原样恢复，而不是销毁重建，这对三模式（Video/Coding/Office）间来回切换与 Mallow 的状态显示是直接可用的体验改进。不适用的是云端部分：Codex 的 `/plugins` 是 ChatGPT 账号 + Codex Cloud 的能力，Marguerite 本地优先 + BYOK 路线下没有对应的账号插件目录可接，只能学“插件目录 + 自动补全提及”的交互形态，不能照搬其后端。

### 2.4 Claude Code 2.1.345（Anthropic）

**事实摘要**

- **版本与发布日期：2.1.345，2026-12-10。** 官方 changelog 首页即为 2026-12-10 条目；GitHub 发布页原文亦列出全部改动。
  - 依据：<https://code.claude.com/docs/en/changelog>；<https://github.com/anthropics/claude-code/releases/tag/v2.1.345>
  - 精确时刻有来源差异：第三方 issue 镜像记录 GitHub Published 为 2026-12-10T22:04:55Z，另有第三方按 npm 注册表记录为同日 19:01 UTC。报告以官方 changelog 的“2026-12-10”为准，时分不作定论。emergent.fm 卡片标题与内容与官方一致：“Claude Code 2.1.345 resumes workflows and fixes npm installs…press p in /workflows to resume a workflow that failed or was stopped, and agents that already finished don't run again…npm installs on Node.js 18 and 20 were getting 2.1.197, a June version; unpinned installs now get the current release.”（<https://emergent.fm/?category=coding-agents&sort=latest>）
  - 补充（第三方，非官方 changelog 正文）：截至 2026-12-11，2.1.345 在 npm 上挂在 `next` 标签，`latest` 仍是 2.1.341；2.1.342–2.1.344 未发布。
- **`/workflows` 按 p 续跑：官方 changelog 只有一句话，未在 changelog 内说明检查点实现；重放规则见官方工作流文档。** 官方 changelog 原文：“Added a way to resume workflows that failed or that you stopped: press `p` in `/workflows`. Agents that had finished don’t run again”。官方工作流文档对“哪些智能体重新跑”的重放规则是这样写的（描述的是 relaunch/续跑的通用逻辑，未明确标注为 2.1.345 的 p 路径）：
  - 工作流是 JS 脚本，运行时在后台执行，中间结果存在脚本变量里；运行时会跟踪每个智能体的结果，这正是“同一会话内可续跑”的基础；脚本与运行结果保存在该会话在 `~/.claude/projects/` 下的目录里，云端会话则随会话历史保存，VM 回收后仍可恢复。
  - 按启动顺序重放：已完成的智能体返回已保存的结果；第一个提示与上一轮不同的智能体（因改了脚本或上游结果变了）会重新跑，且其后的全部智能体都重新跑，即使它们之前已完成。
  - 停止时还在跑的智能体重跑；失败的智能体重新跑，且其后启动的全部智能体都重新跑（单个智能体按 `x` 停止算作失败）；在用量上限处失败的（2.1.318+）重新跑，已完成的返回已保存结果。
  - 确定性是重放的前提：脚本内 `Date.now()`、`Math.random()`、无参 `new Date()` 会抛错，以保证重放时产生相同的 `agent()` 调用序列；时间戳应经 `args` 传入。
  - 退出会话后运行不会自行继续，需用 `claude --resume` 恢复会话再请 Claude 重新发起；若找不到已保存结果，报错 `nothing to resume`，不会静默重开。
  - 依据：<https://code.claude.com/docs/en/workflows>
  - 注意一个口径差异：本次抓取的官方文档“Resume after a pause”一节仍写“暂停的按 p 恢复；已停止的请 Claude 用同一脚本重新发起”，而 2.1.345 changelog 说失败/已停止的也可按 p 恢复。可能的原因是文档尚未同步更新，也可能是 p 在失败/停止场景下的入口与暂停场景不完全相同——以 changelog 为准认定“p 可续跑失败/已停止”，以文档为准认定“重放时已完成智能体返回保存结果”的规则，二者如何精确衔接未核实。
- **npm 旧版问题：官方只写症状与结果，根因（engines 字段）是第三方用 npm 注册表核实的。** 官方原文：“Fixed `npm install` on Node.js 18 and 20 installing 2.1.197, a version from June: unless you pin a version, you now get the current one”。根因（第三方核实）：2.1.197（2026-06-30 发布）声明 `engines.node >=18.0.0`，而 2.1.198 至 2.1.341 声明 Node.js 22+，于是 Node 18/20 上不指定版本的 npm 安装会回落到最后一个兼容的 2.1.197；2.1.345 把声明改回 `>=18.0.0`。
  - 依据：<https://runtarmac.com/blog/claude-code-npm-old-version/>
  - 重要提醒：因 2.1.345 当时仍在 `next` 标签（见上），“不锁定版本就能装到当前版”在 `latest` 标签指向 2.1.341 的当天并不直接等同于“plain `npm install -g @anthropic-ai/claude-code` 立即得到 2.1.345”；要拿到 2.1.345 需用 `@next` 或钉住 `@2.1.345`。此为第三方核实的标签状态，非官方 changelog 正文。
- **同版其他改动（官方 changelog，供对照）：** `/release-notes` 改名 `/changelog`（可搜索、显示自上次更新以来的内容，旧名仍可用）；计划模式、自动记忆、自动模式审批规则变化；自托管 runner 多项破坏性变更；52 项修复、共 105 项改动（第三方统计，官方 changelog 未在正文给总数）。

**许可证结论：Claude Code 是专有（Proprietary），不是开源。** 公开仓库为 `anthropics/claude-code`，但其 LICENSE.md 全文只有一句：“© Anthropic PBC. All rights reserved. Use is subject to Anthropic's Commercial Terms of Service.”GitHub 不识别其为开源许可，npm 元数据为 `SEE LICENSE IN README.md`。含义：仓库公开≠可自由复制、修改、再分发；只能按 Anthropic 条款使用二进制，借鉴其 changelog/文档中的做法可以，抄其源码/实现不可。另有第三方指出该仓库主要放 changelog、插件、示例与 issue 跟踪，不含 CLI 完整源码——此点为第三方说法，未直接核实。

**与 Marguerite 的相关度：** Claude 的做法给协作方舟提供了长任务管理的骨架——把任务拆成有顺序、可重放的步骤，每步结果持久化保存，续跑时只重跑失败步及其下游、已完成步直接返回保存结果，并用“禁随机/禁取当前时间”保证重放确定性，失败步后全部下游重跑的规则也值得直接照搬为 Marguerite 任务检查点的默认语义。Mallow 状态机可与之对齐：任务的“运行中/已暂停/失败/已完成/续跑中”应有明确的持久化状态，而不是只靠内存中的 UI 状态，这样重启、切换模式、崩溃后都能恢复到同一状态。不适用的是云端与许可两部分：Claude 的工作流续跑依赖 Anthropic 的云端会话保存与订阅，且 Claude Code 本身是专有软件、源码不可抄，只能学文档中公开的重放规则，Marguerite 自己的检查点应落在本地 Rust 核心 + 本地持久化（如任务结果、步骤状态、脚本/参数快照）上实现，跨设备同步如需做也应走 Marguerite 自己的服务器/同步机制，而非假定有对方的云端会话能力。

### 2.5 MAI Code 2.1 / GPT-6.2 Astra / Artificial Analysis 评分

**事实摘要**

- **Artificial Analysis Coding Agent Index：53 分属实，但须看分项与口径。** 官方对比页直接列出：GitHub Copilot / MAI Code 2.1 (Max)，Coding Agent Index **53**，FrontierCode-AA 2.0 **39**、Terminal-Bench 4.1 **54**、SWE-Atlas-QnA-AA **68**，每任务成本 **$0.52**、每任务 **37.2 分钟**、**10.4M tokens**。精确值 53.5，四舍五入为 53。
  - 依据：<https://artificialanalysis.ai/agents/coding-agents/comparisons/copilot-cli-vs-kimi-code-cli>
  - 另见 Artificial Analysis 官方 LinkedIn 转述：“Microsoft's MAI Code 2.1 scores 53 on the Coding Agent Index in GitHub Copilot CLI, up 14 points from MAI Code 2 and level with GPT-6.2 Astra in Codex.”（<https://www.linkedin.com/company/artificial-analysis/>）
- **基准构成（官方方法页，Coding Agent Index v2.1）：三项等权平均，共 322 个任务，每任务 3 次尝试，失败/拒答计 0 分。** FrontierCode-AA 2.0：132 题，软件工程（真实仓库改动，LLM 评委打分）；Terminal-Bench 4.1：66 题，终端操作，pass@1；SWE-Atlas-QnA-AA：124 题，仓库问答，pass@1。
  - 依据：<https://artificialanalysis.ai/methodology/coding-agents-benchmarking>
- **分项（据 AA 页面数据转引的 Sulat 复核表，与官方对比页一致）：** MAI Code 2.1 为 39.2 / 53.5 / 67.7，三项平均 53.5；MAI Code 2 为 39.0（33.7 / 26.8 / 56.5）。因此 14 分提升主要来自终端（26.8%→53.5%）和仓库问答（56.5%→67.7%），FrontierCode 仅 33.7%→39.2%。
  - 依据：<https://news.sulat.com/2026/12/11/microsoft-mai-code-2-1-artificial-analysis/>
- **排名“第 6”基本属实，但有口径细节：** Microsoft AI 称“6th position”。按 AA 默认榜单，排在 MAI Code 2.1 前面的是 Gemini 4 Neon（58.6）、Claude Fable 5.2（58.5）、Claude Opus 5.5（58.2）、Claude Sonnet 5.5（56.3）、Muse Wonder Full（54.5），共 5 个，故为第 6。但 AA 页面数据另有一行 GitHub Copilot Fusion（60 分，$4.13/任务）不在默认榜单内；若计入该行，名次口径会不同。汇报时应写“默认榜单第 6”，不要只写“第 6”。Neowin 亦称其“ahead of Gemini 4 Hydrogen and Kimi K3.1 Pro…still trails Gemini 4 Neon, Claude Fable 5.2, and Claude Opus 5.5”（<https://www.neowin.net/news/microsofts-new-mai-code-21-matches-gpt-62-astras-performance-at-a-fraction-of-the-cost/>）。
- **满分问题：** 该指数是三项百分制成绩的等权平均，量表为 0–100，但官方方法页未将其表述为“满分 100 的考试分”；应表述为“53.5（百分制平均）”，不要写“53/100 分”以外的引申。
- **“与 GPT-6.2 Astra 持平”属实，但只是总分持平。** GPT-6.2 Astra（Codex，max）同样为 **53.5**，分项为 FrontierCode **41.7**、Terminal-Bench **63.6**、SWE-Atlas-QnA **55.1**。能力结构并不相同：MAI Code 2.1 仓库问答领先 Astra 约 12.6 个百分点（67.7% vs 55.1%），但终端落后约 10.1 个百分点（53.5% vs 63.6%），FrontierCode 落后 2.5 个百分点。另据 AA 数据，MAI Code 2.1 每任务 **208 步、37.2 分钟、10.4M tokens**，Astra 为 **51 步、25.1 分钟、约 4.7M tokens**——同分但 Astra 更快、步骤更少。**不同 harness 的比较：** MAI Code 2.1 跑在 GitHub Copilot CLI，Astra 跑在 Codex；指数比较的是“模型 + harness”的组合，不是纯模型本身。
- **“每任务 $0.52”：是 AA 的成本估算，不是 2.1 的官方价目表。** AA 给出 MAI Code 2.1 每任务 **$0.52**；GPT-6.2 Astra 同口径为 **$5.12**，约 9.8 倍，故“约十分之一成本”成立。**计价口径：按 MAI Code 2 的促销价算的，不是 2.1 的定价。** AA 采用的费率为输入 **$0.50 / 百万 tokens**、缓存输入 **$0.025 / 百万**、输出 **$2.50 / 百万**。该费率来自 GitHub Copilot 上 MAI Code 2 的促销价，**2027-05-17 到期后翻倍为 $1.00 / $0.05 / $5.00**，按同量 tokens 折算约 **$1.04/任务**（此为二次计算，非 AA 原文）。
  - 费率与到期日来源：<https://www.infoworld.com/article/4250152/microsoft-launches-mai-code-2-models-to-challenge-openai-and-anthropic-in-ai-coding.html>；<https://www.neowin.net/news/microsofts-new-mai-code-21-matches-gpt-62-astras-performance-at-a-fraction-of-the-cost/>
  - 成本低的关键是缓存：Sulat 按 AA token 量复算，每任务约 10.32M 输入 tokens 中约 98% 命中缓存（缓存输入约 $0.25、新输入约 $0.11、输出约 $0.16），合计约 $0.521。也就是说，低价高度依赖“长会话反复读同一上下文 + 极低缓存价”，不能直接理解为“模型本身便宜 10 倍”。AA 榜单上它仍是默认榜单每任务成本最低的一档，但须同时注明促销价与无公开 API。
- **MAI Code 2.1 是什么：** 微软自研的编程模型，MAI 即 Microsoft AI 的模型家族品牌。官方站点为 microsoft.ai，MAI Code 2 的开发者栏为 Microsoft Corporation；微软官方称“MAI Code 2 and MAI Code 2 Flash form the MAI Code 2 family of Microsoft agentic coding models”，两者“由微软从零预训练与后训练”。
  - 依据：<https://microsoft.ai/pdf/MAI-Code-2-And-MAI-Code-2-Flash-Model-Card.pdf?v=2>；<https://microsoft.ai/models/mai-code-2/>
  - 家谱：2026 年 6 月 Build 发布的 MAI Code 1（首个专为 GitHub 工作负载调优的编码模型）→ MAI Code 1 Flash → MAI Code 1.1 Flash（8 月）→ 2026-11-17 Ignite 发布的 **MAI Code 2 / MAI Code 2 Flash** → 2026-12-10 公布的 **MAI Code 2.1**（2 的小版本升级，非全新一代）。
  - MAI Code 2（非 2.1）的官方参数（仅作背景，不可直接套用于 2.1）：MoE 解码器 + 视觉编码器，Code 2 为 77B active、约 2.8T 总参数，1M tokens 上下文；Flash 为 12B active。2.1 的参数量、上下文、模型卡均未找到（见附录 B）。
  - 定位与局限（微软官方对 Code 2 家族的表述）：面向日常企业编码、多文件实现、仓库推理、深度调试与 UI；“明确尚未针对基础科学研究与超长 horizon 智能体工作调优”。模型卡还提示长会话可能重复调工具、偏离指令、验证不充分。
- **当前可用状态（截至 2026-12-11 核实当日）：MAI Code 2.1 不能直接用。** AA 页面将其标记为“No publicly available API”；GitHub 支持模型列表只有 MAI Code 2 / MAI Code 2 Flash，没有 2.1；OpenRouter 也没有 MAI 模型（据 Sulat 2026-12-11 核查）。Neowin 亦写：“Microsoft plans to make the model available to developers at a later date but has not announced a specific release date.”MAI Code 2 / 2 Flash 可用：2026-11-17 起在 GitHub Copilot 内可用（Code 2 限 Pro/Pro+/Max/Business/Enterprise，Flash 还覆盖 Free/Student）；Code 2 Flash 另有 Microsoft Foundry 有限预览。微软 Ignite 官方亦称编码模型将进入 GitHub、Windows、Foundry、OpenRouter、Vercel 等，但未给 2.1 的具体日期。
- **“很快会进 GitHub Copilot 和 Microsoft Foundry”：有微软官方说法，但无时间表。** 有官方来源，但只是社交媒体帖文，不是博客/文档中的日期承诺。Microsoft AI 于 2026-12-10 发帖：“MAI Code 2.1 hits AA Coding Index at 6th position. On par with GPT 6.2 Astra at 1/10th the cost per task… We're bringing it to developers through GitHub Copilot and Microsoft Foundry…”（引自 Sulat 与 Neowin 转引；Microsoft AI LinkedIn 同日亦有相同表述）。微软 CEO Mustafa Suleyman 同日亦转发称“on par with GPT Astra 6.2…costs 10x less”。**无时间表：** 未找到微软官方博客、GitHub Changelog 或 Foundry 文档给出 2.1 上线的具体日期；“very soon / soon”无日期对应。截至本次核实（2026-12-11），**尚未进入 Copilot 或 Foundry**。注意区分：“MAI Code 2 Flash 已在 Foundry 有限预览”是 11 月 Ignite 时的事实，不等于“MAI Code 2.1 已进 Foundry”。
- **GPT-6.2 Astra 是什么：是 OpenAI 的模型，已公开可用。** OpenAI 于 **2026-11-17** 发布 GPT-6.2 Astra 与 GPT-6.2 Sol；当日即在 ChatGPT Work 与 Codex 向 Plus、Pro、Enterprise、Edu 用户开放，开发者可通过 API 调用 `gpt-6.2-astra` / `gpt-6.2-sol`，并提供 Ultrafast 模式。在 Codex 里的角色：Astra 是 OpenAI 的旗舰档（frontier），面向“最难的项目”，覆盖专业工作、科研、幻灯片/网站/3D 设计与高难度编码；Sol 是日常高效档。OpenAI 称 Astra 在 Agents' Last Exam 上比 GPT-6 Astra（max）高 5.2 分、每任务成本不到一半；在网络安全方面称其为“迄今最强的模型”，ExploitBench Internal Port 比 GPT-6 Astra 高 22 分。API 定价（OpenAI 公告原文）：Astra 输入 **$8.00 / 百万**、输出 **$40.00 / 百万**；Sol 为 **$2.00 / $10.00**。
  - 依据：<https://community.openai.com/t/gpt-6-2-astra-and-sol-are-now-available/1417531>（OpenAI 官方社区发布的公告全文镜像）
  - **“GPT-6”相关说法有官方来源：** GPT-6、GPT-6.1、GPT-6.2 均是 OpenAI 官方命名（2026 年 9 月 GPT-6 Astra、11 月 GPT-6.2 Astra/Sol），不是媒体杜撰。但须注意：GPT-6.2 发布时**未进入普通 Chat 对话**，只在 ChatGPT Work、Codex 与 API；11 月 23 日起才有 GPT-6.2 Sol 的聊天标签 rollout（Astra 是否同步进普通聊天未核实）。

**许可证 / 可用性结论：**
- **MAI Code 2 / 2.1：闭源专有模型，未见开源许可证。** 微软提供的是 Copilot / Foundry 内的托管使用，以及面向企业的 MAI Licensed Weights（授权权重、企业自有 Azure 内定制），不是 MIT/Apache 等开源发行；本次核实未找到 2.1 的模型卡、权重下载或开源许可。Marguerite 不能直接下载、内置或再分发其权重；只能等其进入 Copilot/Foundry 或第三方 API 后走 BYOK/托管调用，且须遵守微软与 GitHub 的使用条款与 Copilot 订阅/用量计费。
- **GPT-6.2 Astra：闭源专有，OpenAI API 付费可用。** 可通过 OpenAI API（`gpt-6.2-astra`）以 BYOK 方式接入 Marguerite 桌面端，但须付费（$8/$40 每百万 tokens）、遵守 OpenAI 使用政策，且为云端依赖，不符合 Marguerite“本地优先”的离线要求，只能作为可选云端模型之一。
- **Artificial Analysis 数据本身：** 榜单与方法页可公开引用，但其底层 FrontierCode 任务未公开；成本数字是基于公开价目与实测 token 量的估算，不构成任何一方的报价承诺。

**与 Marguerite 的相关度：** 性价比信号值得记一笔，但现阶段不能作为选型依据。MAI Code 2.1 的真正启示不是“53 分”本身，而是分项结构：它在仓库问答（67.7%）上追平 Gemini 4 Neon、领先 Astra，恰好对应 Marguerite Coding 模式最常用的“读仓库、答问题、定位 bug”场景；而在终端操作（53.5% vs Astra 63.6%）和多文件落地上仍落后，且每任务 208 步、37 分钟，说明它是用“多步 + 缓存”换低价的路线——对 Marguerite 而言，这意味着若未来接入，必须同时考核“每任务成本、步数、耗时、缓存命中率”四项，不能只看总分与单价；促销价 2027-05-17 后翻倍，也提醒不要把 $0.52 写进长期成本模型。可借鉴的是方法论而非模型本身：AA 的“模型 + harness”评分提醒我们，Marguerite 的 Coding 智能体质量取决于模型与本地工具链（终端、文件编辑、测试回路）的配合，选型时应以“在 Marguerite 自己的 harness 里跑真实仓库任务”为准；同时可把“仓库问答强、终端弱”作为路由依据——简单问答/审查走便宜模型，终端重活走更强的模型。不可直接用的是 MAI Code 2.1 本身：截至 2026-12-11 它无公开 API、不在 Copilot 模型列表、不能 BYOK，且为微软闭源云端模型，与 Marguerite“本地优先 + BYOK、可离线”的路线不兼容；GPT-6.2 Astra 虽可通过 OpenAI API 接入，但 $8/$40 的定价与云端依赖使其只适合作为高端可选档，而非默认编码模型。建议把 MAI Code 2.1 列入“等待上线后复测”的观察清单，待其进入 Copilot/Foundry 并有正式价目与 API 后，再与 GPT-6.2 Sol、Claude、Gemini 等在 Marguerite harness 内做同任务对比。

### 2.6 Gemini Transcribe 1 / Transcribe Live 1（Google 语音转文字）

**事实摘要**

- **发布日期与发布内容：2026-12-10，Google 一次发布两个模型。** `gemini-transcribe-1`（录音文件批量转写），`gemini-transcribe-live-1`（实时流式转写）。截图中后半截被截断的应为 Live 1。
  - 依据：Google AI Studio 官方更新日志 2026-12-10 条目，<https://aistudio.google.com/docs/changelog?hl=pl>（本次直接打开核实）；另见 <https://www.eweek.com/news/google-gemini-transcribe-1-live-1/>
- **与旧版的区别：前代为 Gemini 3.5 Transcribe（2026-08-26 发布），新版为直接替代升级。** 官方 changelog 称 Transcribe 1 是 `gemini-3.5-transcribe` 的 drop-in upgrade；Live 1 是 `gemini-3.5-transcribe-live` 的 drop-in upgrade。前代官方说法（blog.google，2026-08-26）：流式 WER 4.0%、非流式 2.6%。
  - 依据：<https://blog.google/innovation-and-ai/models-and-research/gemini-models/gemini-3-5-transcribe/>
- **Transcribe 1（批量）能力：** 单次最长 8 小时录音；词级时间戳；15 分钟以内录音可分最多 8 位说话人；最多 1,000 个自定义词汇；最多 93 种语言；支持 Smart transcription 与语音编辑（`source_text`）。约比前代快 30%（批量处理）。
- **Transcribe Live 1（实时）能力：** 走 Gemini Live API；88 种语言；针对 8kHz / 16kHz 电话音频与嘈杂环境优化；更低轮次延迟；最多 1,000 个自定义词汇；多轮语音编辑，会话最长 10 分钟。
- **准确率官方说法：** Transcribe 1 非流式 WER 2.2%，前代 2.6%（Artificial Analysis 口径）；Live 1 流式 WER 2.6%，前代流式为 4.0%，并在 Voice Arena 流式排名第一（WER 与实体准确率）。注意：这是基准测试数字，不是用户自己音频的保证；FLEURS 25 种主要语言中 19 种低于 5%。
  - 依据：<https://www.eweek.com/news/google-gemini-transcribe-1-live-1/>；<https://www.digitaltrends.com/home-theater/gooogles-new-transcription-ai-models-will-make-sure-gemini-hears-you-right-and-youtubes-captions-arent-a-mess/>；<https://pandromeda.com/ai/gemini-transcribe-1-and-transcribe-live-1-whats-new>
- **定价与 API 可用性：** 付费档：Transcribe 1 为每 100 万 token 音频输入 $1.25 / 文本输出 $7.50，约 $0.0032/分钟、约 $0.19/小时；比前代低 37%。Live 1 约 $0.38/小时（$2.50 / $15.00 每 100 万 token）。入口：Gemini API 与 Google AI Studio；Transcribe 1 走 Interactions API 与 `generateContent` API；Live 1 走 Live API。已同步用于 Gemini 应用与 YouTube 自动字幕（据 Digital Trends 转述）。
  - 依据：AI Studio changelog（价格）；<https://www.eweek.com/news/google-gemini-transcribe-1-live-1/>（每小时估算）；<https://orbiorbi.com/news/en/gemini-transcribe-eight-hour-recordings/>
- **中文支持：官方语言列表本次未直接打开核实。** 二手转述称官方转写语言列表包含普通话与粤语，支持自动语言检测（<https://orbiorbi.com/news/en/gemini-transcribe-eight-hour-recordings/>）。见附录 B 第 1 条。

**与 Marguerite 的相关度：** 语音转文字是本批截图里对 Marguerite 最直接的一项。Transcribe 1 的批量能力（8 小时单次、词级时间戳、8 人说话人分离、1,000 自定义词汇、约 $0.19/小时）正好对应 Video 模式的字幕生成与剪辑对齐（时间戳可直接用于剪辑点与字幕条），以及 Office 模式的会议记录（说话人分离 + 自定义术语可覆盖人名、项目名与信创术语）；Live 1 则对应实时语音助手与通话场景。但 Marguerite 的路线是本地优先 + BYOK，Google 模型在中国大陆不可用、且须走用户自己的 API Key 与付费档，因此只能作为 BYOK 可选项之一，不能作为默认内置能力；中文实测效果在接入前必须用 Noah 自己的录音先测，基准 WER 不能直接当产品指标。

### 2.7 Claude Explore（Anthropic artifact 发现与复用）

**事实摘要**

- **上线时间：2026-12-09，Beta，网页端与桌面端。** Anthropic 官方 X 账号 @claudeai 2026-12-09 发帖：“Introducing Explore, a new page in Claude for finding artifacts people share and making your own version.”（经多家媒体转引）
  - 依据：<https://techcrunch.com/2026/12/09/claudes-new-explore-page-will-let-you-find-artifacts-created-by-your-colleagues/>（本次直接打开，发布 2026-12-09T19:00:00Z）；<https://www.digitaltrends.com/computing/anthropics-new-explore-page-turns-claude-into-a-showroom-for-homemade-ai-apps/>
- **是什么：发现并复用他人用 Claude 做的 artifact（仪表盘、任务跟踪器、计算器、小应用等）的页面。** Artifact 功能本身 2024 年推出，Explore 解决“好东西难被找到、重复造轮子”的问题。
- **“Make your own” 复用机制（已核实核心规则）：**
  - 点 “Make your own”，Claude 给你一份私人副本，原件归原作者、你的副本在分享前保持私人；之后用自然语言对话告诉 Claude 要改什么，无需写代码（例如把任务跟踪器改成另一团队的审批流程）。
  - 组织内页面只显示你已有权限访问的内容；发布 artifact 时勾选 “Show on Explore” 才会在组织内可被发现；管理员可置顶常用 artifact。
  - 从组织外复制时需确认来源与权限；Anthropic 提示副本可能包含原 artifact 的文件与你能看到的已保存数据，分享前应先去掉敏感内容；Anthropic 明确表示“未验证公开页上所有 artifact 的行为”，连接账号前应先检查其可访问范围。
  - 依据：同上 TechCrunch；<https://www.aitrove.ai/blog/claude-explore-artifacts-library-beta-2026>；<https://www.theaireport.ai/articles/anthropic-launch-explore-skills-gap>
- **公开页面免登录访问范围：** 公开页 `claude.ai/explore`（Everyone 标签）任何人无需登录即可浏览；内容为 Anthropic 精选的小型展览式合集，首批来自 Anthropic 员工与受邀创作者，非开放投稿流。但要制作自己的副本需要 Claude 账号（任何套餐均可，含免费版，据二手转述）；组织内页面（Your org）仅限 Team / Enterprise。公开页与公开个人主页在欧盟与英国不可用；移动 App 暂不支持；HIPAA-ready 组织暂不可用。
  - 依据：同上 TechCrunch；<https://9to5mac.com/2026/12/09/anthropic-launches-explore-for-sharing-claude-tools-at-work/>；<https://botgadgets.com/news/claude-explore-beta-artifacts/>
- **分类与示例：** 公开页分 team tools / creative tools / personal tools 三类，另有浏览全部的选项。已核实的示例：Team Zine、Team Standup、Kudos Garden、Holiday Party Invite & RSVP、Hackathon HQ（团队类）；Noise Lab、Brightloom、Letterhand 等（创意类）；Garden Planner 等（个人类）。
  - 依据：<https://botgadgets.com/news/claude-explore-beta-artifacts/>；同上 TechCrunch
- **公司页规则与收费：** 公司页仅限 Team 与 Enterprise 客户；Team 默认开启，Enterprise 须由所有者手动开启。未找到 Explore 单独收费的说明；Ultra 订阅者可认领用户名、设立公开个人主页（`claude.ai/u/用户名`），这是 Ultra 的附加权益，不是 Explore 本身的标价。
- **与 artifact 分享机制的关系：** 2024 年起用户已可发布与 remix artifact，但难发现；Explore 是发现层，不改变“谁能打开一件 artifact”的权限规则，只改变“谁能找到它”。同时，artifact 可使用实时数据、在 artifact 内向 Claude 提问，并可安装为 Mac / Windows 独立应用（据 Anthropic 官方说法转述）。
- **截图配图的三件示例未核实：** 截图配图显示的 “The courier app”、“Signable E-Card”、“Ambient Town” 未在本次打开的来源中找到，未核实其是否存在、属于哪个分类。

**与 Marguerite 的相关度：** 启示不在功能本身，而在分发机制：它证明了“私人副本 + 对话改动 + 组织内发现 + 公开精选展览”这套组合比开放式应用商店更适合小工具生态——Marguerite 的 skillsHub 若照搬公开市场容易变成无人维护的货架，若照抄 Explore 的做法（团队内默认可见、可一键复制为私人副本、用自然语言改、不动原件、管理员置顶、公开页只放精选且明确标注未验证）则更贴合“用户生产内容、分享即获客、生态自持造血”的既定路线；同时要吸取其安全提示：复用他人的 skill / artifact 前必须明示其可访问的数据与权限，绝不能静默继承。

### 2.8 OpenAI 旧模型下线与 GPT-6 说法（含故障简记）

**事实摘要**

- **下线清单与日期（API，官方下线页）：2026-12-11 停服 6 个模型家族，通知日期均为 2026-06-11（提前 6 个月）。**

  | 停服模型（含 dated snapshot） | 官方推荐替代 |
  |---|---|
  | `gpt-5`、`gpt-5-2025-08-07` | `gpt-6.2-sol` |
  | `gpt-5-mini`、`gpt-5-mini-2025-08-07` | `gpt-6.1-terra` |
  | `gpt-5-nano`、`gpt-5-nano-2025-08-07` | `gpt-6-luna` |
  | `gpt-5-pro`、`gpt-5-pro-2025-10-06` | `gpt-6.2-sol`（`reasoning.mode: pro`，Responses API） |
  | `o3`、`o3-2025-04-16` | `gpt-6.2-sol` |
  | `o3-pro`、`o3-pro-2025-06-10` | `gpt-6.2-sol`（`reasoning.mode: pro`，Responses API） |

  锁定 dated snapshot 不能延命；微调模型随基础模型同日停服。
  - 依据：OpenAI 官方下线页 <https://developers.openai.com/api/docs/deprecations>（本次未直接打开该页正文，以上表格为多篇 2026-12-11 当日逐行核对该页的独立报道一致转述）；<https://dev.to/paullovelace/openai-shuts-down-gpt-5-and-o3-in-the-api-today-the-migration-map-and-price-changes-2cdf>；<https://dev.to/zealot2002/gpt-5-and-o3-are-marked-shut-down-today-the-deprecations-table-still-says-deprecated-and-the-hfl>；<https://referencesource.org/reports/model-pin-census/>
- **下线不是只换模型名：** `gpt-6.2-sol` 拒绝 `reasoning effort: none`（GPT-5 允许）；`gpt-6.1-terra` 的工具调用要求 Responses API；`gpt-6-luna` 在 Chat Completions 中仅当 `reasoning_effort: none` 时支持函数调用，内置工具建议走 Responses API。价格变动（每 100 万 token 输入/输出）：`gpt-5` $1.25/$10 → `gpt-6.2-sol` $2/$10；`gpt-5-mini` $0.25/$2 → `gpt-6.1-terra` $1/$5；`gpt-5-nano` $0.05/$0.40 → `gpt-6-luna` $0.10/$0.50。
- **后续下线日历（同一官方下线页）：** 2027-01-06：`tts-1`、`tts-1-hd`、`gpt-4o-mini-tts` 停服，替代 `gpt-realtime-2.1-mini`。2027-01-14：`gpt-4o`、`gpt-4o-mini`、`gpt-4.1`、`gpt-4.1-mini` 的 dated snapshot 停服，全部替代 `gpt-6-luna`；通知日期 2026-10-14。2027-01-20：实时/音频模型；2027-02-26：`whisper-1`。细节见附录 B。
  - 依据：<https://dev.to/abheesht_builds/gpt-4o-and-gpt-41-api-shutdown-on-14-jan-2027-exact-ids-gpt-6-luna-and-what-breaks-43ae>；<https://cortexflow.tech/blog/fix-n8n-openai-models-retire-jan-feb-2027/>
- **GPT-6 / GPT-6-luna 有无官方来源：有，但只是模型 ID 与替代关系，不是独立的“GPT-6 发布”传言。** `gpt-6-luna`、`gpt-6.1-terra`、`gpt-6.2-sol` 均作为官方推荐替代出现在 OpenAI 下线页；GPT-6.2 Astra / Sol 于 2026-11-17 发布（OpenAI 官方发布，据多家媒体转述），Sol 定价 $2/$10 每 100 万 token。
  - 依据：<https://9to5mac.com/2026/11/17/openai-upgrades-chatgpt-and-codex-with-new-gpt-6-2-astra-and-sol-models/>；<https://cryptobriefing.com/openai-shuts-down-gpt-5-o3-gpt-6-2-sol/>
  - 截图所述“12 月 8 日 Abheesht Tripathi 的文章文末提到 GPT-6-luna”：该作者在 dev.to 的账号为 abheesht_builds，其 GPT-4o 下线文章（<https://dev.to/abheesht_builds/gpt-4o-and-gpt-41-api-shutdown-on-14-jan-2027-exact-ids-gpt-6-luna-and-what-breaks-43ae>）确实以 `gpt-6-luna` 为替代，但本次未找到标题/日期完全吻合的 12 月 8 日那篇原文，见附录 B。
- **ChatGPT 与 Codex Web 故障（简要，官方状态页）：已修复。** 事件 “Elevated errors with ChatGPT web and Codex Web”，状态页标记 Resolved / Degraded performance；影响 ChatGPT 网页端对话、Dots、Projects、GPTs、Pages、Space、Sites、管理控制台、文件下载，以及 ChatGPT Work 与 Codex Web；2026-12-10 04:40（状态页所示时间）宣布已解决、错误率恢复正常。同日另有一宗 “Elevated errors with Codex and ChatGPT conversations”，状态页标记 Resolved，2026-12-10 22:27（状态页所示时间）宣布恢复正常。根因未公开。
  - 依据：<https://status.openai.com/incidents/01M9FMQASSJSZ0Q3SJ4NW2ZMPN>（本次直接打开核实）；<https://status.openai.com/incidents/01M9HNXJMJS7GX6CTBV93TCCWH>

**与 Marguerite 的相关度：** 模型下线是对 BYOK 选型的直接提醒：OpenAI 六个月通知期一到即停服，且替代不只是换模型名（推理参数、工具调用入口、价格都变），`gpt-5` / `o3` 已于 2026-12-11 停服，`gpt-4o` / `gpt-4.1` 快照定于 2027-01-14 停服。Marguerite 若在任何默认配置、文档示例或代码中写死模型 ID，必须改为可配置的模型映射表 + 下线日历提醒，并在切换时做真实调用回归，而不能只改字符串；同时本地模型与多厂商 BYOK 仍是抗下线的根本，单一厂商的模型代际更替不应让桌面端某天突然不可用。

---

## 3. 更多相关项目补充

以下项目均不在截图中，由本次调研在 6 个方向上另行查找，每个都有可验证的来源链接；找不到的如实写“未找到”。已避开的项目：EvovexAI/EvoFlow、Kakao Kanana-2-o-1.3b、Proton Lumo Code、Codex CLI、Claude Code、MAI Code 2.1、Gemini Transcribe、Claude Explore。

### 3.1 方向一：端侧小多模态模型（1–2B 级、能看图听音、可离线跑）

#### 3.1.1 MiniCPM-V 4.7 1B（配 MiniCPM-V-Apps 端侧 Demo）

- **一句话定位：** 面壁智能 MiniCPM-V 家族的 1B 级视觉语言模型，配 iOS / Android / HarmonyOS 三端离线 Demo，走 llama.cpp。
- **链接：** <https://github.com/OpenBMB/MiniCPM-V-Apps>
- **许可证：⚠️ 须分开看**——Demo 仓库本次抓取 GitHub 显示为 `Other (NOASSERTION)`，虽有 LICENSE 文件但未被识别为 OSI 许可证，**不能直接写成“Apache 2.0 开源”**；模型权重据二手来源（quidproquo.cc 2026-11-23 文章）称 Apache 2.0，本次未直接核实权重卡原文，复用前须点开权重卡核对。
- **关键事实：** README 明确“runs the MiniCPM-V family fully on-device”“running fully locally via llama.cpp”；支持列表含 MiniCPM-V 4.7 1B（dense）与 35B-A3B MoE、MiniCPM5-1B/2B、VoxCPM2（TTS）、MiniCPM-OCR 1.0；硬件表：MiniCPM-V 4.7 1B 用 Q4_K_M，LLM 文件约 0.7 GB + mmproj 约 1.1 GB，总下载约 1.8 GB，建议设备内存 ≥4 GB。
  - 依据：同上仓库 README（2026-12-11 抓取）
- **与 Marguerite 的相关度：** 最贴合“本地优先 + BYOK”与桌面/App 双端：1B 量级可在普通设备离线跑视觉理解（截图、文档、视频帧），可作 Coding 模式看 UI/报错截图、Office 模式读文档图表、Video 模式看分镜的端侧视觉底座；三端 Demo（含 HarmonyOS）对 Marguerite 的 App 形态有直接参考价值。局限：MiniCPM-V 本身是视觉模型，**不含音频输入**，听音需另配 §3.4 的 ASR 或上 9.4B 的 MiniCPM-o 4.5（超出 1–2B 范围）。

#### 3.1.2 Gemma 3n E2B（Google，有效参数约 2B）

- **一句话定位：** Google 的移动端优先原生多模态模型，文本、图像、音频、视频输入，文本输出，为端侧设计。
- **链接：** <https://ai-tldr.dev/models/gemma-3n/>（另见 Simon Willison 的 Gemma 笔记页 <https://simonwillison.net/tags/gemma/>；本次未取得官方博客直链，故以可验证的第三方整理页为来源，官方权重页须另行核对）
- **许可证：⚠️ 不是 OSI 开源**——Gemma Terms of Use（开放权重，允许负责任的商业使用，但附带 Gemma 条款限制）；不要写成 Apache/MIT。另据二手资料，下一代 Gemma 4 已改 Apache 2.0，但 Gemma 3n 本身不是。
- **关键事实：** E2B 原始参数约 5B、有效参数约 2B（MatFormer 嵌套结构），E4B 约 8B 原始/约 4B 有效；E2B 内存占用约 2 GB；上下文 32K；支持 140+ 语言文本，音频编码 6.25 tokens/秒；2025-06-26 正式发布。
  - 依据：同上 ai-tldr 页（核对 3 个来源，2026-06-18）及 Simon Willison 引用的 Google 开发者指南
- **与 Marguerite 的相关度：** 本方向唯一同时满足“1–2B 有效参数 + 看图 + 听音 + 离线”的候选，可作 Mallow 桌宠的端侧“眼睛+耳朵”（听语音指令、看屏幕内容），且 2 GB 内存门槛对桌面端友好。代价是许可证非 OSI、权重需接受 Gemma 条款（gated 下载），且 Ollama 版据称当时尚不支持图像/音频输入，落地须验证所选运行时是否真的打通多模态输入。

> 本方向的诚实说明：严格意义的“1–2B 内看图 + 听音 + 离线 + OSI 开源四项全满足的单一模型”**未找到**。MiniCPM-V 4.7 1B 与 SmolVLM2 2.2B（Apache 2.0，视觉/视频，Hugging Face 模型卡 `HuggingFaceTB/SmolVLM2-2.2B-Instruct`）均为视觉为主、无音频输入；Gemma 3n E2B 满足前三项但许可证是 Gemma Terms（非 OSI）。务实组合是“视觉小模型 + §3.4 的 ASR”分开接，或接受 9.4B 的 MiniCPM-o 4.5。

### 3.2 方向二：隐私优先的本地编程智能体

#### 3.2.1 apogee

- **一句话定位：** Go 编写的终端编程智能体，专为本地 LLM（llama.cpp / Ollama / LM Studio / vLLM）设计，操作系统级沙箱围栏。
- **链接：** <https://github.com/airiclenz/apogee>
- **许可证：** MIT（OSI 开源），GitHub 与 README 均标 MIT。
- **关键事实：** README 自述“built for local LLMs…so your code never leaves your machine: no API key, no cloud, works offline”，也支持任意 OpenAI 兼容端点；四档自主模式（Plan 只读 → Ask-Before → Allow-Edits → Auto），Auto 档命令受操作系统围栏约束（Linux landlock/bwrap、macOS seatbelt、Windows 受限 token），围栏兜不住时改为每次命令前询问；支持 MCP、子智能体、会话；单静态二进制，Windows/macOS/Linux amd64+arm64。
  - 依据：同上仓库 README（2026-12-11 抓取，仓库创建 2026-06-22）
- **与 Marguerite 的相关度：** 与 Marguerite 的 Rust 核心 + 本地优先路线气质最像：Go 单二进制思路可借鉴为 Coding 模式的本地智能体形态；“小模型也能干活”的 7 条兜底 guard（修坏工具调用、断循环、重试空回复等）对 Marguerite 用本地小模型跑 Coding 任务有直接参考价值；四档审批模式可直接映射为 Marguerite 的“改动前审批”分级。⚠️ 成熟度风险：本次抓取仅 14 星、2026-06-22 才创建，属极早期项目，借鉴设计可以，依赖它要谨慎。

#### 3.2.2 Privateer（基于 Pi 的隐私优先发行版）

- **一句话定位：** 以 Pi 编程智能体为底座的隐私优先、安全默认发行版，BYO 模型，本地 Ollama 可无 key 运行。
- **链接：** <https://github.com/privateer-agent/privateer-agent>（官网 <https://privateer.pro/cli>）
- **许可证：** MIT（OSI 开源），官网 FAQ 明确 “Yes. MIT licensed, on GitHub”。
- **关键事实：** README 自述“every action the agent takes passes through a safe-by-default permission gate”，每次编辑、Shell 命令、网络调用都在运行前分类并设门，破坏性命令即使在无人值守运行中仍被拦截；支持 OpenRouter/Anthropic/OpenAI/Google/xAI/Groq/Mistral/DeepSeek/Qwen、本地 Ollama 及任意 OpenAI 兼容端点（LM Studio、vLLM、llama.cpp），`/model` 可中途换模型；另有 TEE 可验证推理（NEAR AI / Tinfoil）与端侧 PII 门（个人数据外发到未验证模型前告警）。
  - 依据：同上仓库 README（搜索抓取）与官网
- **与 Marguerite 的相关度：** “改动前审批 + 本地模型 + BYOK”三点全中，且权限门设计（所有工具调用统一过门、MCP 工具也逐个过门）正是 Marguerite Coding 模式需要的审批范式；TEE/PII 门对 Marguerite 强调隐私的卖点有借鉴意义。注意：底层 Pi 本身据第三方评测“无内置权限系统、默认继承启动者全部权限”，Privateer 的价值正在于补了这层门，引用时不要把 Pi 的特性与 Privateer 的混淆。

### 3.3 方向三：工作流断点续跑 / 检查点机制

#### 3.3.1 DBOS Transact（Python 版）

- **一句话定位：** 以 Postgres 为底座的轻量持久化工作流库，给普通函数加注解即获得检查点与自动恢复，无需外部编排器。
- **链接：** <https://github.com/DBOS-project/dbos-transact-py>
- **许可证：** MIT（OSI 开源），GitHub 仓库页与 README 均标 MIT。
- **关键事实：** README 原文：“DBOS workflows make your program durable by checkpointing its state in Postgres. If your program ever fails, when it restarts all your workflows will automatically resume from the last completed step.”另有持久化队列、定时、通知、Saga 补偿与“从指定步骤重启工作流（fork_workflow）”能力。
  - 依据：同上仓库 README（2026-12-11 抓取）
- **与 Marguerite 的相关度：** 协作方舟的长任务（多步视频管线、批量文档处理、长代码重构）最需要的就是“中断后不从头来 + 已完成的步骤不重复执行”；DBOS 的“步骤结果缓存、重放时跳过已完成步骤”语义可直接作为协作方舟检查点设计参考。⚠️ 栈不匹配：须 Postgres，而 Marguerite 服务器现用 MySQL，桌面端本地更适合 SQLite 方案；且本次抓取该仓库星数显示异常低（3 星），与第三方聚合页所称 1.7K 星矛盾，**星数不可引用**，只采信 README 的功能描述。

#### 3.3.2 LangGraph 检查点（Checkpointers）+ 中断（Interrupts）

- **一句话定位：** LangChain 的有状态智能体图编排框架，检查点是其一等公民机制，支撑人机回环、时间旅行与容错。
- **链接：** <https://docs.langchain.com/oss/javascript/langgraph/checkpointers>（检查点）与 <https://docs.langchain.com/oss/python/langgraph/interrupts>（中断）
- **许可证：** MIT（OSI 开源），多个第三方核查页一致称仓库为 MIT；LangSmith 托管部署另收费，框架本身免费。
- **关键事实：** 官方文档：“A checkpointer saves a snapshot of graph state at each super-step, organized into threads”；用途四项：人机回环（检查、打断、批准）、记忆、时间旅行（回放/分叉）、容错（节点失败后从上一个成功步骤重启，含 pending writes 不重跑已成功节点）；`interrupt()` 暂停后状态由检查点保存，用同一 `thread_id` + `Command(resume=…)` 恢复；后端有 InMemorySaver（重启丢失）、SqliteSaver（本地开发）、PostgresSaver（生产）。
  - 依据：同上两页官方文档
- **与 Marguerite 的相关度：** 比 DBOS 更贴合 Marguerite：SqliteSaver 可直接用于桌面端本地持久化（无需 Postgres 服务），`thread_id` 即“任务游标”的设计可照搬为协作方舟的断点续跑键；`interrupt()` 的审批暂停语义与 §3.2 的“改动前审批”是同一机制的两面，可合起来做“审批即检查点”。注意：LangGraph 是 Python/TS 框架，Marguerite 的 Rust 核心若要借鉴，只能借鉴语义与状态模型，不宜直接依赖。

### 3.4 方向四：语音转文字（本地可跑、中文支持好）

#### 3.4.1 FunASR（ModelScope）

- **一句话定位：** 阿里 ModelScope 的工业级离线/流式/端侧语音识别工具包，中文为强项，附 VAD、标点、说话人、情感与音频事件管线。
- **链接：** <https://github.com/modelscope/FunASR>
- **许可证：** 工具包 MIT（OSI 开源）；⚠️ **模型权重许可证另算**，README 明确 “Model licenses are separate from the toolkit's MIT license”，仓库另有 MODEL_LICENSE 文件，各 checkpoint 须逐个核对。
- **关键事实：** README 自述 “Industrial speech recognition toolkit for offline, streaming, and edge deployment”；模型动物园：Fun-ASR-Nano 800M（中/英/日 + 中国方言与口音，需 GPU）、Fun-ASR-MLT-Nano 800M（31 语言，独立 checkpoint，勿与基础版混淆）、SenseVoiceSmall 234M（中/英/日/韩/粤 + 情感与音频事件，可 CPU）、Paraformer-zh 220M（流式）；另有 llama.cpp/GGUF 路径可在无 Python、无 GPU 的 CPU/端侧跑；可起 OpenAI 兼容本地服务与 MCP 服务。仓库 21,284 星（2026-12-11 抓取）。
  - 依据：同上仓库 README
- **与 Marguerite 的相关度：** 中文支持是本方向最强的开源候选，直接服务 Mallow 的语音输入、Video 模式的字幕/转写、Office 模式的会议记录；SenseVoiceSmall 的 CPU 可跑性与 GGUF 端侧路径最贴合 Marguerite 本地优先；“工具包 MIT、权重另算”的拆分也提醒 Marguerite 在引入时须把代码许可与权重许可分开标注。

#### 3.4.2 whisper.cpp（ggml-org）

- **一句话定位：** OpenAI Whisper 的纯 C/C++ 移植，无 PyTorch 依赖，完全离线，桌面/移动/嵌入式/WASM 全覆盖。
- **链接：** <https://github.com/ggml-org/whisper.cpp>
- **许可证：** MIT（OSI 开源），代码与 Whisper 权重均据称 MIT（第三方核查页称仓库元数据为 MIT；具体权重文件须以所下载的 ggml 模型卡为准）。
- **关键事实：** README 自述纯 C/C++、无依赖、Apple Silicon 一等公民（NEON/Accelerate/Metal/Core ML），支持 CUDA、Vulkan、ROCm、OpenVINO 等后端与 macOS/iOS/Android/Linux/Windows/WASM/树莓派；内存表：tiny 约 75 MiB 磁盘/约 273 MB 内存，large 约 2.9 GiB 磁盘/约 3.9 GB 内存；支持 99 种语言（含中文）、VAD。
  - 依据：同上仓库 README（经搜索结果抓取）与 x-cmd/HotRepo 核查页
- **与 Marguerite 的相关度：** 对 Rust + Tauri 的 Marguerite 而言，C/C++ 核心 + C 风格 API 是最易集成的形态（可作桌面端内嵌转写引擎，无需 Python 运行时）；与 FunASR 形成互补：FunASR 中文更强，whisper.cpp 通用性与可嵌入性更强、生态（llama.cpp 同源 ggml）更贴合。局限：小模型的多语言准确率弱于 large-v3，中文长尾效果须在 Noah 的真实音频上实测，不宜只凭“99 语言”下结论。

### 3.5 方向五：artifact / 小应用分享复用机制

#### 3.5.1 bolt.diy（StackBlitz Bolt.new 的开源版）

- **一句话定位：** 开源 AI 开发者工作台：用任意 LLM 提示、运行、编辑并部署全栈 Web 应用，浏览器内 WebContainers 即时运行。
- **链接：** <https://github.com/stackblitz-labs/bolt.diy>
- **许可证：** 项目本身 MIT（OSI 开源）；⚠️ **所依赖的 WebContainers API 另有商业许可条款**，README 原文：“bolt.diy is open-source under the MIT License. It utilizes the WebContainers API, which has specific commercial licensing terms for enterprise deployment.”——企业级生产部署须另谈 StackBlitz 商业许可，原型/个人使用除外。
- **关键事实：** README 自述 “Prompt, run, edit, and deploy full-stack web applications using any LLM you want!”；支持 Ollama 等本地模型（BYO Key）；可部署到 Netlify/Vercel/GitHub Pages；约 20.2K 星（第三方核查页，2026-12-10）。
  - 依据：同上仓库 README 与 opensourcedrop/selfhostmap 核查页
- **与 Marguerite 的相关度：** 最接近“别人做的东西一键变成自己的、可二次编辑”的开源实现形态：生成物是真实可运行的全栈工程（可装包、跑后端、改代码），而非一次性 HTML 片段；BYO 模型与 Marguerite 的 BYOK 一致；其“提示 → 运行 → 编辑 → 部署 → 分享链接”闭环可直接作为 Marguerite Office/Video 模式下“把生成的小应用/页面变成可分享、可复用的 artifact”的产品参考。局限：分享主要靠部署链接与导出代码，没有“公开画廊里一键 remix 别人的作品”这种社区机制。

#### 3.5.2 Dyad（本地桌面 AI 应用构建器）

- **一句话定位：** 跑在自己电脑上的 Electron 桌面 AI 应用构建器，用自己的 Key/本地模型把一句话变成可运行的 Web 应用，代码落盘为普通 Git 仓库。
- **链接：** <https://github.com/dyad-sh/dyad>
- **许可证：⚠️ 开核（open core），不是整体 OSI 开源**——核心在 Apache 2.0 之外，`src/pro` 目录为 Functional Source License 1.1（FSL-1.1，允许除“提供与 Dyad 竞争的商业产品/服务”外的使用，两年后转为 Apache 2.0）；Pro 档另有 $20/月订阅。引用时必须写清这一拆分，不要只写 Apache 2.0。
- **关键事实：** 官网/文档自述本地 Electron 桌面应用、macOS/Windows（Linux 实验性），支持 Gemini/Claude/OpenAI/Ollama/LM Studio 等自带 Key 或本地模型；每次 AI 改动须用户批准，代码保存为本地标准 Git 仓库（通常在 ~/dyad-apps/），可导出部署到 Vercel、接 Supabase/Neon；约 22.6K 星、最新 v1.25.0（2026-12-07，第三方核查页）。
  - 依据：dyad.sh 文档（经 selfhostmap/runany 核查页转引）与 GitHub 仓库
- **与 Marguerite 的相关度：** 形态上与 Marguerite 桌面端最像（Electron/Tauri 桌面壳 + 本地落盘 + BYOK + 改动前审批），是“桌面端 artifact 工坊”最直接的对标物；其“生成物即本地 Git 仓库、可随时切回 IDE 继续改”的设计，正是 Marguerite 生态造血需要的复用机制——用户做的东西不是锁在云端的快照，而是能带走、能二次编辑、能再分享的真实工程。局限同 3.5.1：无公开 remix 画廊。

> 本方向的诚实说明：严格意义的“公开社区画廊 + 一键 remix 别人作品”在开源项目里本次**未找到**理想对应——v0、Lovable 等具备该机制的产品均为专有。bolt.diy 与 Dyad 解决的是“生成物可运行、可编辑、可带走、可部署”这一半，社区 remix 那一半仍缺。

### 3.6 方向六：编程模型性价比（开源权重 / 低成本推理）

#### 3.6.1 Qwen3-Coder-Next（阿里，80B 总参数 / 仅 3B 激活）

- **一句话定位：** 为编程智能体与本地开发而生的超稀疏 MoE 代码模型，以 3B 激活参数打出接近前沿的编程成绩。
- **链接：** <https://github.com/QwenLM/Qwen3-Coder/raw/refs/heads/main/qwen3_coder_next_tech_report.pdf>（官方技术报告 PDF；模型卡为 Hugging Face `Qwen/Qwen3-Coder-Next`）
- **许可证：** Apache 2.0（OSI 开源），技术报告与多个核查页一致；可商用。
- **关键事实（厂商自述，须标注）：** 技术报告表 3：SWE-Bench Verified 70.6%（SWE-Agent 脚手架，300 回合上限），另 SWE-Bench Pro 44.3、Terminal-Bench 2.0 36.2；80B 总参数、每 token 仅激活约 3B（512 专家中取 10 + 1 共享），原生上下文 262K（YaRN 可扩至 1M）；价格为二手来源：DashScope/OpenRouter 约 $0.11/百万输入 tokens、$0.80/百万输出 tokens，**须以 DashScope 官方定价页为准**，本次未直接核实官方价目。
  - 依据：同上官方技术报告 PDF（2026-02-03）与 dev.to/qwen-ai.com 核查文
- **与 Marguerite 的相关度：** 性价比路线的标杆：3B 激活意味着单张 24GB 显卡 + 内存 offload 即可本地跑（据二手评测），与 Marguerite “本地优先 + BYOK、不用堆算力”的总前提完全一致；70.6% 的 SWE-Bench Verified 说明本地小激活模型已能承担 Coding 模式的大量任务，可作为 Marguerite 默认本地编程模型的首选候选。注意：70.6% 是“模型 + SWE-Agent 脚手架”的联合成绩，不是裸模型分数，换脚手架会变。

#### 3.6.2 DeepSeek-V4-Pro / V4-Flash（DeepSeek，MIT 开源权重）

- **一句话定位：** DeepSeek 迄今最大的开源权重系列，Pro 1.6T 总参数/49B 激活，Flash 284B/13B 激活，1M 上下文，主打“前沿级编程能力 + 零头价格”。
- **链接：** <https://lightning.ai/blog/deepseekv4comparison>（Lightning AI 对比文，转引官方技术报告与定价）与 <http://benchr.org/articles/deepseek-review>（独立评测文，注明厂商分数未独立复现）
- **许可证：** MIT（OSI 开源），权重在 Hugging Face 与 ModelScope 可下载；无收入上限、无品牌附加条款（据多方核查页一致说法）。
- **关键事实（全部为厂商自述 + 二手转引，须标注）：** V4-Pro SWE-Bench Verified 80.6%（Max 推理模式，厂商技术报告/模型卡），与 Claude Opus 4.6 的 80.8% 仅差 0.2 个百分点；V4-Flash 79.0%；价格在不同二手来源间**存在冲突**：Lightning 文称 V4-Pro 输出 $3.48/百万、Flash $0.28/百万，另有来源称 V4-Pro 非高峰 $0.66 输入/$1.98 输出、Flash $0.14/$0.28——**本次未直接核实 DeepSeek 官方 API 定价页，任何单一价格都不应直接采用，须以官方定价页为准**；另据 benchr，V4 发布时标注为 Preview，分数截至 2026-05 下旬尚未被独立复现。
  - 依据：同上两链接
- **与 Marguerite 的相关度：** 若只看“性能/价格比”，这是目前开源权重里最有冲击力的选项：80.6% 的编程成绩配 MIT 许可，适合作为 Marguerite Coding 模式的云端高性价比默认档（BYOK 调用官方 API），或在有算力时自托管；Flash 档则适合高频、低成本的批量任务。风险有三：其一价格口径混乱，须先定官方价；其二 1.6T 权重下载约 865 GB（据 devtake），自托管门槛极高，桌面端本地跑不现实；其三 Preview 标签与未独立复现的分数，宣传口径须写“厂商自述”。

---

## 4. 对 Marguerite 桌面端的启示与落地清单

### 4.1 P0（先做，决定产品不翻车）

**P0-1 模型映射表 + 下线日历：把写死的模型 ID 全部改成可配置映射。**
- 落地形态：桌面端与后端共用一份模型映射表（逻辑名 → 各厂商当前模型 ID + 备用 ID + 下线日期 + 替代 ID），下线前 30 天在界面提醒；切换模型时跑真实调用回归，不只改字符串。
- 依据：§2.8（OpenAI 六个月通知期一到即停服，`gpt-5`/`o3` 已于 2026-12-11 停服，`gpt-4o`/`gpt-4.1` 快照定于 2027-01-14 停服，且替代不只是换名：推理参数、工具调用入口、价格都变）。
- 前置条件：梳理现有代码、文档示例与默认配置里所有写死的模型 ID 清单。
- 验证方法：任选一个映射项改指向替代模型，真实调用回归通过；下线提醒在测试日期下能触发。

**P0-2 任务检查点语义：步骤结果持久化 + 已完成步不重跑 + 失败步及下游重跑。**
- 落地形态：协作方舟的长任务拆成有顺序、可重放的步骤，每步结果落本地持久化（桌面端优先 SQLite）；续跑时只重跑失败步及其下游，已完成步直接返回保存结果；重放确定性规则：步骤内禁随机、禁取当前时间（时间戳经参数传入）。
- 依据：§2.4（Claude Code 2.1.345 按 p 续跑与官方工作流文档的重放规则）、§3.3（LangGraph 检查点 + 中断、DBOS 步骤结果缓存）。
- 前置条件：定义任务状态机（运行中/已暂停/失败/已完成/续跑中）与本地持久化格式；Mallow 状态机与之对齐（任务状态持久化，不只靠内存 UI 状态）。
- 验证方法：构造一个三步任务，在第二步后杀掉进程/重启，续跑后第一步不重跑、第二步及下游重跑，最终结果一致。

**P0-3 改动前审批分级：四档模式 + 危险命令永远必问 + 外部内容污染后重新审批。**
- 落地形态：Coding 模式审批四档（只读探索 / 逐项问 / 自动改文件但命令先问 / 全放行），危险命令（递归删除、换用户执行、下载后管道进 shell、改写 git 历史、磁盘与权限工具）在任何模式下都必问且无“始终允许”；会话一旦读过网页、MCP 结果或网络命令输出，余下时间对写操作与命令重新审批；`deny` 规则优先于 `allow`；项目级放行规则须经信任确认才生效；事后按文件 diff 复核（支持行级评论再改一轮）；会话记录哈希链签名可验证。
- 依据：§2.2（Lumo Code 权限模式与《Permission modes and approvals》）、§3.2（apogee 四档模式与 OS 围栏、Privateer 全量权限门）。
- 前置条件：权限规则文件格式设计（全局 + 单项目）、危险命令清单定稿。
- 验证方法：逐项用例——yolo 模式下 `rm -rf` 仍拦截；读过网页后 auto-edit 模式下写文件重新询问；`deny` 规则覆盖 `allow`。

**P0-4 会话/模式切换状态保持：切走不丢，切回原样。**
- 落地形态：三模式（Video/Coding/Office）与会话间切换时，按任务分别保留实时输出缓冲、编辑器草稿、排队输入，切回时原样恢复，不销毁重建；Mallow 的状态显示与任务状态同步。
- 依据：§2.3（Codex CLI 0.177.0“切换会话时保留实时输出与编辑器状态”；机制是本地 TUI 视图保持 + Cloud 线程复用——Marguerite 只取本地一半，不取云端一半）。
- 前置条件：各任务的状态快照机制（输出缓冲、草稿、排队输入）先有统一结构。
- 验证方法：同一任务在三个模式间来回切换三次，输出、草稿、排队输入与切换前一致。

### 4.2 P1（本轮可排期）

**P1-1 端侧视觉底座候选：MiniCPM-V 4.7 1B（截图/文档/视频帧离线理解）。**
- 落地形态：Coding 模式看 UI/报错截图、Office 模式读文档图表、Video 模式看分镜的端侧视觉能力，先以独立验证原型跑通 llama.cpp 路径。
- 依据：§3.1.1（1B 量级、Q4_K_M 约 1.8 GB、建议内存 ≥4 GB、三端 Demo）。
- 前置条件：许可证复核——Demo 仓库为 NOASSERTION、权重 Apache 2.0 的说法来自二手来源，须点开权重卡原文核对；确认不含音频输入，听音另配 §3.4。
- 验证方法：用 Noah 的真实截图/文档做问答准确率实测，不只跑官方示例。

**P1-2 中文语音转写本地链路：FunASR（SenseVoiceSmall / Paraformer-zh）与 whisper.cpp 二选一实测。**
- 落地形态：Mallow 的语音输入、Video 模式的字幕/转写、Office 模式的会议记录，先在桌面端内嵌其一；另一条作对照。
- 依据：§3.4（FunASR 中文最强、SenseVoiceSmall 可 CPU、GGUF 端侧路径；whisper.cpp 纯 C/C++、最易集成进 Rust + Tauri、无需 Python 运行时）。
- 前置条件：FunASR 须把工具包 MIT 与权重许可分开核对（逐个 checkpoint）；whisper.cpp 须以所下载的 ggml 模型卡为准。
- 验证方法：用 Noah 的真实中文录音（含口音、术语、混合中英）测 WER 与延迟，基准数字不作产品指标。

**P1-3 技能市场复用机制：按 Claude Explore 的做法做 skillsHub 的发现与复用层。**
- 落地形态：团队内默认可见、可一键复制为私人副本、用自然语言改、不动原件、管理员置顶、公开页只放精选且明确标注未验证；复用他人的 skill / artifact 前必须明示其可访问的数据与权限，绝不能静默继承。
- 依据：§2.7（Explore 的“私人副本 + 对话改动 + 组织内发现 + 公开精选展览”组合与安全提示）。
- 前置条件：skillsHub 数据模型支持“副本/来源/权限”字段；公开精选的审核流程先定。
- 验证方法：复用一条他人 skill 全流程（发现 → 复制 → 改动 → 分享），权限提示全程可见。

**P1-4 模型性价比路由：按任务类型路由便宜/强模型，考核四项指标。**
- 落地形态：简单问答/审查走便宜模型，终端重活走更强的模型；路由决策同时考核每任务成本、步数、耗时、缓存命中率四项，不只看总分与单价；促销价到期日进成本模型。
- 依据：§2.5（MAI Code 2.1 仓库问答强、终端弱，208 步/37 分钟/$0.52 依赖 98% 缓存命中与 2027-05-17 到期的促销价）、§3.6（Qwen3-Coder-Next 3B 激活 70.6%、DeepSeek-V4 80.6% 配 MIT 许可）。
- 前置条件：用量计量（token、步数、耗时、缓存命中率）先落地；Qwen3-Coder-Next 与 DeepSeek-V4 的官方价目须逐项核对（本次价格为二手/冲突口径）。
- 验证方法：同任务多模型对比跑分，输出四项指标对照表后再定默认路由。

**P1-5 隐私边界提示：模型切换时明确告知数据去向。**
- 落地形态：Coding 模式切换模型提供方时，界面明确告知“代码发往哪里、对方保留多久、是否用于训练”；本地模型才真正不出本机；U2L 加密不得宣传为端到端加密；可选隐私模式（离机前替换邮箱、电话、卡号、API Key 等）在请求层实现。
- 依据：§2.2（Lumo Code 换提供方后隐私边界随之改变、U2L 不是端到端加密、隐私模式与本地明文短板）。
- 前置条件：各提供方隐私条款梳理成表；隐私模式的占位符还原须覆盖回复全链路。
- 验证方法：切换三次提供方，提示文案与实际去向一致；隐私模式开启后日志与会话中无明文敏感信息。

**P1-6 语音转写 BYOK 可选项：Gemini Transcribe 1 只作可选云端模型，不默认内置。**
- 落地形态：Video 模式字幕生成与 Office 模式会议记录的云端转写可选项之一，用户自带 API Key 与付费档；界面明确标注中国大陆不可用。
- 依据：§2.6（批量 8 小时、词级时间戳、8 人说话人分离、1,000 自定义词汇、约 $0.19/小时；Live 1 实时 88 语言、电话音频优化）。
- 前置条件：中文实测（普通话/粤语、方言、混合中英）须用 Noah 自己的录音先测；免费档可用性未核实，不得承诺。
- 验证方法：同一段中文录音跑 Gemini Transcribe 1 与 §3.4 的本地链路，对照 WER、时间戳精度与成本。

### 4.3 P2（观察清单，不排期）

**P2-1 端侧多模态原型观察：Kanana-2-o-1.3b 列入灵感库持续观察。**
- 条件：等中文评测、第三方复现与官方端侧 runtime 出现后再评估；若需端侧多模态原型，优先找中文能力已验证、许可为 Apache/MIT 的同类小模型做对照。
- 依据：§2.1（中文未评估、许可 4.1(iii) 撞发行、只有 vLLM 服务器路线）。

**P2-2 桌面 artifact 工坊参考：bolt.diy / Dyad 的“生成物即本地工程”。**
- 条件：产品形态决策后再议；核心是“生成物即本地 Git 仓库、可随时切回 IDE 继续改、可带走、可再分享”，不是锁在云端的快照。
- 依据：§3.5（bolt.diy 全栈工程 + BYO 模型；Dyad 本地落盘 + 改动前审批；两者均无公开 remix 画廊，社区那一半仍缺）。

**P2-3 MAI Code 2.1 观察清单：等待上线后复测。**
- 条件：待其进入 Copilot/Foundry 并有正式价目与 API 后，再与 GPT-6.2 Sol、Claude、Gemini 等在 Marguerite harness 内做同任务对比。
- 依据：§2.5（截至 2026-12-11 无公开 API、不在 Copilot 模型列表、不能 BYOK）。

**P2-4 私有化部署与 TEE/PII 门参考：Privateer 的远期隐私卖点。**
- 条件：隐私合规需求明确后再议；TEE 可验证推理与端侧 PII 门可作 Marguerite 强调隐私的卖点参考。
- 依据：§3.2.2。

### 4.4 不适用项（明确不做）

| 项 | 原因 |
|---|---|
| MAI Code 2.1 本身直接接入 | 截至 2026-12-11 无公开 API、不在 Copilot 模型列表、不能 BYOK；微软闭源云端模型，与“本地优先 + BYOK、可离线”不兼容 |
| Kanana-2-o-1.3b 打包进桌面端/App 发行 | 许可第 4.1(iii) 条：嵌入提供给第三方的端侧产品须另行取得 Kakao 的单独商业许可，能否拿到由 Kakao 自行决定 |
| Gemini Transcribe 1 作默认内置转写 | Google 模型在中国大陆不可用、须用户自带 Key 与付费档；中文实测未做，只能作 BYOK 可选项 |
| GPT-6.2 Astra 作默认编码模型 | 闭源专有，$8/$40 每百万 tokens，云端依赖，只适合高端可选档 |
| Claude Code 源码照搬 | 专有许可，仓库公开≠可自由复制、修改、再分发；只能学文档中公开的重放规则 |
| Lumo Code 代码直接并入 Marguerite | GPL-3.0 强 copyleft，且目前无法从源码构建（依赖 Proton 内部 crate）；只能借鉴设计思路 |
| Codex `/plugins` 的后端照搬 | ChatGPT 账号 + Codex Cloud 的能力，Marguerite 没有对应的账号插件目录；只能学“插件目录 + 自动补全提及”的交互形态 |
| 把“源码可见”等同于“开源” | Kanana、Gemma Terms、Dyad 的 FSL-1.1 部分、bolt.diy 的 WebContainers 条款均有独立限制，引用时必须写清拆分 |

### 4.5 易错纠正（本次核实中发现的三处常见误读）

1. **截图“65.8”是误读**：Kanana 韩语音频官方平均分为 65.6（可复算），不是 65.8；且仅比 Raon-Speech-9B（65.3）高 0.3 分。
2. **“53 分第 6 名”是默认榜单口径**：AA 页面另有一行 GitHub Copilot Fusion（60 分）不在默认榜单内，若计入则名次不同；应写“默认榜单第 6”。
3. **“$0.52/任务”不是模型本身便宜 10 倍**：它是 AA 基于 MAI Code 2 促销价（2027-05-17 到期后翻倍）的估算，且 98% 的输入 tokens 命中缓存；脱离缓存与促销价谈成本是误导。

### 4.6 许可红线执行检查表

| 项目 | 许可类别 | Marguerite 可否直接用 | 红线 |
|---|---|---|---|
| Kanana-2-o-1.3b | 自定义许可（Kanana Open License，非 OSI） | 否（嵌入发行须 Kakao 单独商业许可） | 4.1(iii)；再分发须附 LICENSE、标明修改、附 NOTICE、“Powered by Kanana” |
| Lumo Code 客户端 | GPL-3.0（OSI，强 copyleft） | 代码不可直接并入；设计思路可借鉴 | 并入并分发须遵守 GPL-3.0 源码提供与同许可要求；目前无法从源码构建 |
| Codex CLI | Apache-2.0（OSI） | CLI/SDK/app server 部分可按 Apache-2.0 用 | 模型、Codex Cloud 服务与 IDE 扩展不在开源范围内 |
| Claude Code | 专有 | 不可复制源码；文档中的做法可借鉴 | 仓库公开≠开源 |
| MAI Code 2 / 2.1 | 闭源专有 | 不可下载/内置/再分发权重 | 只能等 Copilot/Foundry 或第三方 API 后走 BYOK/托管调用 |
| GPT-6.2 Astra/Sol | 闭源专有 | 仅可 BYOK 调用 OpenAI API | 付费、云端依赖 |
| Gemini Transcribe 1/Live 1 | 专有 API 服务 | 仅可 BYOK 可选项 | 大陆不可用、须自带 Key 与付费档 |
| Claude Explore | 专有服务 | 机制可借鉴，服务本身不可复制 | 公开页 artifact 未验证，复用前须明示权限 |
| MiniCPM-V-Apps | 仓库 NOASSERTION（权重据称 Apache 2.0，未核实） | 须先点开权重卡原文复核 | 不可直接写成“Apache 2.0 开源” |
| Gemma 3n | Gemma Terms（非 OSI） | 须接受条款（gated 下载） | 不可写成 Apache/MIT |
| apogee / Privateer | MIT（OSI） | 可按 MIT 用 | 注意 apogee 仅 14 星、极早期 |
| DBOS Transact / LangGraph | MIT（OSI） | 语义与状态模型可借鉴 | LangGraph 是 Python/TS 框架，Rust 核心只能借鉴语义；DBOS 须 Postgres，与现有 MySQL 栈不匹配 |
| FunASR | 工具包 MIT；权重另算 | 工具包可用；权重逐个核对 | 代码许可与权重许可分开标注 |
| whisper.cpp | MIT（OSI） | 可按 MIT 用 | 具体权重文件以所下载的 ggml 模型卡为准 |
| bolt.diy | MIT；WebContainers API 另有商业条款 | 原型/个人可用；企业级生产部署须另谈 | 不要只写 MIT |
| Dyad | 开核：核心 Apache 2.0 + `src/pro` FSL-1.1 | 须写清拆分 | FSL-1.1 禁止提供与 Dyad 竞争的商业产品/服务，两年后转 Apache 2.0 |
| Qwen3-Coder-Next | Apache 2.0（OSI） | 可按 Apache-2.0 用 | 70.6% 是“模型 + 脚手架”联合成绩；价格须以官方价目为准 |
| DeepSeek-V4-Pro/Flash | MIT（OSI） | 权重可按 MIT 用 | 价格口径冲突，须以官方定价页为准；Preview 标签，分数未独立复现；自托管门槛极高 |

---

## 附录 A 来源链接清单

### A.1 截图项目官方来源

- Kanana-2-o-1.3b 模型卡：<https://huggingface.co/kakaocorp/kanana-2-o-1.3b>
- Kanana-2-o-1.3b 许可证：<https://huggingface.co/kakaocorp/kanana-2-o-1.3b/blob/main/LICENSE>
- Kakao 技术博客：<https://tech.kakao.com/posts/853>
- Kanana 旧总仓：<https://github.com/kakao/kanana>
- Lumo Code 官方博客：<https://proton.me/blog/lumo-code-api>
- Lumo Code 仓库：<https://github.com/ProtonLumo/lumo-code>
- Lumo Code 开发者文档：<https://developer.proton.me/>（指南索引 <https://developer.proton.me/lumo-code/guides>；权限模式 <https://developer.proton.me/lumo-code/guides/permissions>；登录与计划 <https://developer.proton.me/lumo-code/guides/sign-in-and-plans>；私有仓库 <https://developer.proton.me/lumo-code/guides/private-repositories>）
- Codex CLI 官方 changelog：<https://developers.openai.com/codex/changelog>
- Codex CLI 0.177.0 转述：<https://www.turboai.dev/blog/codex-cli-v0-177-0>
- Claude Code 官方 changelog：<https://code.claude.com/docs/en/changelog>
- Claude Code v2.1.345 发布页：<https://github.com/anthropics/claude-code/releases/tag/v2.1.345>
- Claude Code 工作流文档：<https://code.claude.com/docs/en/workflows>
- Claude Code npm 旧版根因：<https://runtarmac.com/blog/claude-code-npm-old-version/>
- emergent.fm 卡片：<https://emergent.fm/?category=coding-agents&sort=latest>
- Artificial Analysis 对比页：<https://artificialanalysis.ai/agents/coding-agents/comparisons/copilot-cli-vs-kimi-code-cli>
- Artificial Analysis 方法页：<https://artificialanalysis.ai/methodology/coding-agents-benchmarking>
- Artificial Analysis LinkedIn：<https://www.linkedin.com/company/artificial-analysis/>
- MAI Code 2 模型卡：<https://microsoft.ai/pdf/MAI-Code-2-And-MAI-Code-2-Flash-Model-Card.pdf?v=2>
- MAI Code 2 模型页：<https://microsoft.ai/models/mai-code-2/>
- GPT-6.2 发布公告：<https://community.openai.com/t/gpt-6-2-astra-and-sol-are-now-available/1417531>
- Gemini Transcribe AI Studio changelog：<https://aistudio.google.com/docs/changelog?hl=pl>
- Gemini 3.5 Transcribe 官方博客：<https://blog.google/innovation-and-ai/models-and-research/gemini-models/gemini-3-5-transcribe/>
- Claude Explore 报道：<https://techcrunch.com/2026/12/09/claudes-new-explore-page-will-let-you-find-artifacts-created-by-your-colleagues/>；<https://www.digitaltrends.com/computing/anthropics-new-explore-page-turns-claude-into-a-showroom-for-homemade-ai-apps/>；<https://9to5mac.com/2026/12/09/anthropic-launches-explore-for-sharing-claude-tools-at-work/>；<https://botgadgets.com/news/claude-explore-beta-artifacts/>；<https://www.aitrove.ai/blog/claude-explore-artifacts-library-beta-2026>
- OpenAI 官方下线页：<https://developers.openai.com/api/docs/deprecations>
- OpenAI 状态页：<https://status.openai.com/incidents/01M9FMQASSJSZ0Q3SJ4NW2ZMPN>；<https://status.openai.com/incidents/01M9HNXJMJS7GX6CTBV93TCCWH>

### A.2 截图项目二手/转述来源

- Sulat 复核表：<https://news.sulat.com/2026/12/11/microsoft-mai-code-2-1-artificial-analysis/>
- Neowin：<https://www.neowin.net/news/microsofts-new-mai-code-21-matches-gpt-62-astras-performance-at-a-fraction-of-the-cost/>
- InfoWorld（MAI Code 2 费率与到期日）：<https://www.infoworld.com/article/4250152/microsoft-launches-mai-code-2-models-to-challenge-openai-and-anthropic-in-ai-coding.html>
- Microsoft AI LinkedIn：<https://ca.linkedin.com/company/microsoft-ai>
- Ignite 会议页：<https://ignite.microsoft.com/en-US/sessions/BRK279>；<https://ignite.microsoft.com/en-US/sessions/1787856611685001EYbD-1791588120693001CWDZ>
- Kanana 韩媒报道：<https://biz.heraldcorp.com/article/10966362>
- Kanana 技术博客英文转载：<https://www.techlist.io/en/posts/6cdb052f7a7eed8db42e36784d1df5dea389fdc2/>
- Lumo Code 第三方实测：<https://computingforgeeks.com/install-lumo-code-linux/>；<https://datanorth.ai/news/proton-lumo-code-coding-agent>；<https://thesiliconledger.com/software/proton-launches-lumo-code-an-open-source-ai-coding-agent-built-for-privacy>；<https://aur.archlinux.org/packages/lumo-code-bin>
- Codex vs Claude Code 对照：<https://parallel.ai/articles/codex-vs-claude-code>；<https://www.treq.dev/compare/claude-code-vs-codex-cli/>；<https://codelifter.com/forum/posts/is-claude-code-open-source/>；<https://pypi.org/project/openai-codex/0.177.1/>
- Claude Code 第三方更新记录：<https://dev.classmethod.jp/en/articles/20261211-cc-updates-v2-1-345/>；<https://www.vandeblaak.com/blog/friday-claude-code-nieuws-2026-12-11/?lang=en>
- Gemini Transcribe 转述：<https://www.eweek.com/news/google-gemini-transcribe-1-live-1/>；<https://www.digitaltrends.com/home-theater/gooogles-new-transcription-ai-models-will-make-sure-gemini-hears-you-right-and-youtubes-captions-arent-a-mess/>；<https://pandromeda.com/ai/gemini-transcribe-1-and-transcribe-live-1-whats-new>；<https://orbiorbi.com/news/en/gemini-transcribe-eight-hour-recordings/>
- OpenAI 下线转述：<https://dev.to/paullovelace/openai-shuts-down-gpt-5-and-o3-in-the-api-today-the-migration-map-and-price-changes-2cdf>；<https://dev.to/zealot2002/gpt-5-and-o3-are-marked-shut-down-today-the-deprecations-table-still-says-deprecated-and-the-hfl>；<https://referencesource.org/reports/model-pin-census/>；<https://dev.to/abheesht_builds/gpt-4o-and-gpt-41-api-shutdown-on-14-jan-2027-exact-ids-gpt-6-luna-and-what-breaks-43ae>；<https://cortexflow.tech/blog/fix-n8n-openai-models-retire-jan-feb-2027/>；<https://9to5mac.com/2026/11/17/openai-upgrades-chatgpt-and-codex-with-new-gpt-6-2-astra-and-sol-models/>；<https://cryptobriefing.com/openai-shuts-down-gpt-5-o3-gpt-6-2-sol/>

### A.3 更多相关项目来源

- MiniCPM-V-Apps：<https://github.com/OpenBMB/MiniCPM-V-Apps>
- Gemma 3n：<https://ai-tldr.dev/models/gemma-3n/>；<https://simonwillison.net/tags/gemma/>
- apogee：<https://github.com/airiclenz/apogee>
- Privateer：<https://github.com/privateer-agent/privateer-agent>；<https://privateer.pro/cli>
- DBOS Transact：<https://github.com/DBOS-project/dbos-transact-py>
- LangGraph 检查点：<https://docs.langchain.com/oss/javascript/langgraph/checkpointers>；中断：<https://docs.langchain.com/oss/python/langgraph/interrupts>
- FunASR：<https://github.com/modelscope/FunASR>
- whisper.cpp：<https://github.com/ggml-org/whisper.cpp>
- bolt.diy：<https://github.com/stackblitz-labs/bolt.diy>
- Dyad：<https://github.com/dyad-sh/dyad>
- Qwen3-Coder-Next 技术报告：<https://github.com/QwenLM/Qwen3-Coder/raw/refs/heads/main/qwen3_coder_next_tech_report.pdf>
- DeepSeek-V4 对比与评测：<https://lightning.ai/blog/deepseekv4comparison>；<http://benchr.org/articles/deepseek-review>

---

## 附录 B 未核实项清单

### B.1 Kanana-2-o-1.3b

1. 截图柱状图的文本 50.7、图像 54.3、音频 73.5 三个平均分：官方文字表中无此数字，无法复算，仅有社交平台截图 OCR 转述佐证。
2. Kakao 技术博客（tech.kakao.com/posts/853）正文细节：本次抓取只返回标题与发布时间，正文未取到；W4A16 体积、量化方法（QAT + offKD）、DFlash2 加速比、实时字幕延迟（有转载称韩语实时转写字错率 9.06%、延迟 1.22 秒，待官方原文核对）均引自二手转载，未与官方原文逐句核对。
3. 任何手机端实测数据：具体机型、内存占用、首 token 延迟、续航、发热——官方未公布。
4. 中文能力：无官方评测；中文语音识别、中文 OCR、中文问答的实际表现均未核实。
5. Kanana-2-o-1.3b 的独立 GitHub 仓库：检索未发现，暂定为不存在，但不能 100% 排除 Kakao 另有未索引的仓库。
6. 官方 Transformers / llama.cpp / MLX / ONNX 支持：模型卡只给 vLLM 路线，其余均无官方说明；第三方 GGUF/MLX 版为非官方且仅文本。
7. 许可证模板上的发布日期 2025-07-17 与本次 2026-12-11 发布的关系：LICENSE 文件本身未注明是否专用于本版本，按第 2.4 条各版本许可独立适用，须以本仓库 LICENSE 为准。

### B.2 Lumo Code

8. 截图中的版本号“0.2.1？”未核实：官方博客与 GitHub README 均未声明当前版本号；第三方信息互相矛盾（AUR 包标 0.6.1-1，另一篇第三方实测称其运行的是 0.6.4）。
9. Lumo 2.0 Max 的基底模型、参数规模、训练细节未在官方博客确认：GLM-5.3 的说法仅来自 Proton 高管接受媒体采访的二手转述；参数、上下文长度、基准成绩均未查到官方数字。
10. 编码能力基准未核实：Proton 未公布 Lumo 2.0 Max 或 Lumo Code 对 Claude Code / Codex 的公开基准对比；多家二手报道称 Proton 内部做过对比但未发表，第三方也未发表独立测试。
11. API 价格存在版本冲突，未完全核实：本次抓取的官方博客为 Lite $0.25 / $0.03 / $1、Max $1.50 / $0.30 / $5；但多家转载与二手文章引用的数字为 Lite $0.40 / $0.05 / $1.50、Max $2.00 / $0.50 / $6.00，且 Visionary 月额度在不同段落有 $5 与 $25 两种说法。应以当前官方博客与定价页实时显示为准，付费前须重新打开官方定价页核对。
12. 免费档能否用 Lumo Code，官方口径不一致，未核实：官方博客计划表把 Lumo Code 列在 Free 档下并加脚注“须自带 API Key”；开发者指南则称 Free / Plus 在 Lumo 路径下会被引导到 Ultra 或改用自己的 Key；二手报道还指出定价页 FAQ、计划对比表与 Lumo Code 产品页三处说法不同。结论只能是：免费使用须走自带 Key 或本地模型，Proton 托管模型须付费计划；Free 档的准确表述以官方定价页实时显示为准。
13. Lumo API 服务端开源情况未核实：未找到其仓库或许可证。
14. 中国大陆可用性未核实：官方材料未说明 Lumo Code、Lumo API 或 Proton 账号在中国大陆的访问、支付与合规情况；Proton 服务在大陆的可用性须另行实测，不可推断。
15. 与 Marguerite 相关的集成细节未核实：如 Lumo Code 的 ACP 协议版本、MCP 服务器清单的完整列表、Rust 代码中权限检查的具体实现，均未在本次只读调研中逐行审读仓库源码（任务要求不克隆、不下载），只依据官方文档与 README 的文字描述。

### B.3 Codex CLI / Claude Code

16. Codex 0.177.0 GitHub 发布页原文：直接打开返回 403，未读到；00:32 UTC 的精确发布时间、PR 正文细节均未直接核实。
17. Codex 会话切换时，后台任务是否继续生成、切换后输出是否实时追赶：官方 changelog 未写，第三方解读不一，未核实。
18. Codex `/plugins` 提及插件后，插件在 Cloud 侧的实际调用方式、是否产生额外费用、是否支持本地 CLI 会话：官方 changelog 未写，未核实。
19. Codex Vim 模式新增 `P`、`X`、`S` 三键的具体行为：官方只列键名，未核实。
20. Claude 2.1.345 的 p 续跑在失败/已停止场景下的完整交互（是否直接在 `/workflows` 内完成、有无确认步骤、是否仍需 Claude 重新发起）：changelog 一句话与工作流文档的旧表述存在口径差异，未核实。
21. Claude 工作流“检查点”的底层存储格式、跨会话/跨设备是否可用、失败智能体中间产物（文件改动）如何处理：官方文档只写“跟踪每个智能体结果、保存在会话目录”，细节未核实。
22. Claude npm 修复的 engines 字段变化、2.1.345 的 `next`/`latest` 标签状态：为第三方用 npm 注册表核实，非官方 changelog 正文；标签状态会随时间变化，需以安装时实测为准。
23. 两仓库 LICENSE 文件原文：本次均未直接打开仓库根目录 LICENSE/LICENSE.md 原文核对，结论基于 npm/PyPI 与多家对照文章的一致表述。
24. emergent.fm 卡片配图的“10 Dec 2026”与 GitHub 22:04:55Z、npm 19:01 UTC 三个时间口径不一致：以官方 changelog 日期 2026-12-10 为准，时分未定论。

### B.4 MAI Code 2.1 / GPT-6.2 Astra

25. MAI Code 2.1 的模型卡、参数量、上下文窗口、推理档位、正式价目表与发布说明——未找到，微软官方目前只有 2.1 的社交媒体帖文，无 2.1 专页/模型卡。
26. MAI Code 2.1 进入 GitHub Copilot / Microsoft Foundry 的具体日期、是否与 AA 测试的构建一致、届时定价是否沿用 Code 2 促销价——未核实，无官方日期。
27. MAI Code 2.1 在 OpenRouter / Vercel / Hermes / OpenCode / Kilo 等第三方渠道的上线时间——未核实；截至 2026-12-11，OpenRouter 无 MAI 模型（据 Sulat 核查，未独立复核 OpenRouter 全量列表）。
28. GPT-6.2 Astra 是否已进入普通 ChatGPT 对话标签、Codex CLI 的最低版本要求之外的细节、以及中国大陆地区的可用性——未核实（本次只确认 Work/Codex/API 的发布口径）。
29. AA 榜单中 GPT-6.2 Astra 每任务 $5.12 的精确构成（token 量拆分）——仅见 Sulat 转引 AA 页面数据，未在 AA 官方正文页直接看到该行；总分 53.5 与 $0.52 已由 AA 官方对比页直接证实，$5.12 列为“转引，需以 AA 页面数据为准”。
30. “第 6 名”若计入 Copilot Fusion（60 分）后的名次——AA 默认榜单不含 Fusion 行，故按默认榜单为第 6；若把 Fusion 计入则为第 7，该口径差异已在正文注明，未见 AA 官方对此的解释。

### B.5 Gemini Transcribe / Claude Explore / OpenAI 下线

31. Gemini Transcribe 1 中文支持细节未核实：仅有二手转述称官方语言列表含普通话与粤语，本次未直接打开 Google 官方支持语言列表；中文（尤其方言、混合中英、专业术语）的实际 WER 未核实。
32. Gemini Transcribe 1 的 Google 官方博客原文链接未找到：本次以 AI Studio 官方 changelog 为准；DeepMind 公告标题据转述为 “Accurate, robust transcription for real-world audio”（2026-12-10），其原文 URL 未核实。
33. Gemini 免费档可用性未核实：官方 changelog 只写付费档价格；免费档能否用 Transcribe 1 / Live 1、免费额度与速率限制未核实。
34. Claude Explore 的 Anthropic 官方新闻稿原文未直接打开：本次以 @claudeai 2026-12-09 帖文转述、TechCrunch 与多家媒体为准；Anthropic 帮助中心关于“副本包含原文件与可见数据”“公开页 artifact 权限限制（如不能提问、不能用联网应用、不能下载/保存）”等细节为二手转述，未直接打开帮助页核实。
35. Claude Explore 截图中的三件示例未核实：截图配图显示的 “The courier app”、“Signable E-Card”、“Ambient Town” 未在本次打开的来源中找到，未核实其是否存在、属于哪个分类。
36. Claude Explore 是否对个人免费用户收取额外费用未核实：未找到单独标价；仅核实“制作副本需 Claude 账号、任何套餐均可（据二手转述）”与“Ultra 可认领用户名”。
37. OpenAI 官方下线页正文本次未直接打开：清单与替代关系为多篇 2026-12-11 当日逐行核对该页的报道一致转述；2027-01-20、2027-02-26（`whisper-1`）等后续日期的完整清单未逐项核实。
38. 截图所述“12 月 8 日 Abheesht Tripathi 的文章”原文未核实：未找到标题与日期完全吻合的那篇；仅核实同一作者的 GPT-4o 下线文章确实以 `gpt-6-luna` 为替代。
39. **“三封验证码”帖子未核实：** 截图顶部半可见，称 15:14 第一封、15:20 第二封、15:23 最新一封验证码，内容不完整，无法判断是哪个服务、发给谁、是否与 Noah 有关——不猜测，不作任何推断。
40. OpenAI 故障的根因未核实：状态页只写“已确认原因并部署修复”，未公开具体根因、受影响用户数与地域分布；两宗同日事件的时区表述在不同来源中不一致（状态页时间 vs UTC 换算），本次只按状态页原文记录，不自行换算。

### B.6 更多相关项目补充

41. MiniCPM-V-Apps 仓库许可证显示为 NOASSERTION、权重 Apache 2.0 的说法来自二手来源，须点开权重卡原文复核；Dyad 的 FSL-1.1 与 bolt.diy 的 WebContainers 商业条款在商用前须由 Noah/法务确认。
42. Gemma 3n 的官方博客直链未取得，本次以第三方整理页为准，官方权重页须另行核对；Ollama 版是否打通图像/音频输入未核实。
43. DBOS Transact 仓库星数显示异常（本次抓取 3 星，与第三方聚合页所称 1.7K 星矛盾），星数不可引用。
44. Qwen3-Coder-Next 的 $0.11/$0.80 价格为二手来源，须以 DashScope 官方定价页为准；DeepSeek-V4 的价格在二手来源间冲突，须以 DeepSeek 官方 API 定价页为准；两处价格在写入任何正式材料前须逐项核对。
45. DeepSeek-V4 发布时标注为 Preview，分数截至 2026-05 下旬尚未被独立复现；1.6T 权重下载约 865 GB 的说法来自二手来源。
46. 严格意义的“1–2B 内看图 + 听音 + 离线 + OSI 开源四项全满足的单一模型”未找到；严格意义的“开源的公开画廊 + 一键 remix 别人作品社区机制”未找到（v0、Lovable 均为专有）。

---

## 附录 C 实际读过的文件/页面清单

本次调研为只读 web 核实，未克隆、下载、安装、运行任何东西，未逐行审读任何仓库源码。以下为各路实际打开核实的页面/文件（按方向，含抓取时间均为 2026-12-11 21:27–21:29 UTC，即北京时间 2026-12-12 05:27–05:29）：

- **截图核实（主智能体直接读图）：** `~/workspace/user/files/` 下 6 张截图全部逐张读图核实：1000103680_5_1kpq.jpg、1000103681_6_ukf8.jpg、1000103679_7_3ucp.jpg、1000103677_8_by41.jpg、1000103678_9_2hke.jpg、1000103682_10_ifrz.jpg。
- **Kanana 路：** Hugging Face 模型卡 <https://huggingface.co/kakaocorp/kanana-2-o-1.3b>（含 LICENSE 全文）、Kakao 技术博客 <https://tech.kakao.com/posts/853>（仅标题与发布时间）、旧总仓 <https://github.com/kakao/kanana>、韩媒报道 <https://biz.heraldcorp.com/article/10966362>、英文转载 <https://www.techlist.io/en/posts/6cdb052f7a7eed8db42e36784d1df5dea389fdc2/>。
- **Lumo Code 路：** Proton 官方博客 <https://proton.me/blog/lumo-code-api>、仓库 <https://github.com/ProtonLumo/lumo-code>（含 README《Building from source》一节）、开发者文档站 <https://developer.proton.me/> 及权限/登录/私有仓库三篇指南、第三方实测 <https://computingforgeeks.com/install-lumo-code-linux/>、AUR 包页 <https://aur.archlinux.org/packages/lumo-code-bin>。
- **Codex/Claude Code 路：** OpenAI 官方 changelog <https://developers.openai.com/codex/changelog>、turboai 转述 <https://www.turboai.dev/blog/codex-cli-v0-177-0>、Claude Code 官方 changelog <https://code.claude.com/docs/en/changelog>、发布页 <https://github.com/anthropics/claude-code/releases/tag/v2.1.345>、工作流文档 <https://code.claude.com/docs/en/workflows>、npm 根因 <https://runtarmac.com/blog/claude-code-npm-old-version/>、emergent.fm 卡片页、PyPI <https://pypi.org/project/openai-codex/0.177.1/>、对照文 <https://parallel.ai/articles/codex-vs-claude-code>。注：Codex GitHub 发布页直接打开返回 403，未读到原文。
- **MAI Code 路：** Artificial Analysis 对比页与方法页、官方 LinkedIn、Sulat 复核表、Neowin、InfoWorld、Microsoft AI LinkedIn、Ignite 会议页、MAI Code 2 模型卡与模型页、OpenAI 官方社区公告。
- **Gemini/Explore/下线 路：** Google AI Studio changelog（直接打开）、Gemini 3.5 Transcribe 官方博客、TechCrunch / Digital Trends / 9to5Mac / BotGadgets / AITrove（Claude Explore）、OpenAI 状态页两宗事件（直接打开）、dev.to 下线转述多篇。
- **更多项目补充路：** 上述 §3 各项目的 GitHub 仓库 README 与官方文档页（MiniCPM-V-Apps、apogee、Privateer、DBOS Transact、LangGraph 检查点/中断文档、FunASR、whisper.cpp、bolt.diy、Dyad、Qwen3-Coder-Next 技术报告 PDF、DeepSeek-V4 对比与评测文）、Gemma 3n 第三方整理页 <https://ai-tldr.dev/models/gemma-3n/>。
- **未逐行审读：** 任何仓库的源码文件均未逐行审读（任务要求不克隆、不下载）；Lumo Code 的 ACP 协议版本、MCP 服务器完整清单、Rust 权限检查实现，DBOS/LangGraph 的实现代码，FunASR/whisper.cpp 的内部实现，均未深读，只依据官方文档与 README 的文字描述。

---

## 补充（2026-12-12）

另有一篇第三篇补充调研文档 `~/workspace/marguerite-inspiration/evoflow-supplement-github-more-2026-12-11.md`：在 GitHub 上真实搜索并逐项核实了 20 个新项目（Jan、KuroCat、Ai00-X、Magic UI、CrewAI、Microsoft Agent Framework、Mem0、ReMe、anthropics/skills、vercel-labs/skills、MCP Registry、ClawHub、Moondream、Kokoro、sherpa-onnx、OpenCode、Restate、Trigger.dev、Spec Kit、Beads），覆盖桌面壳与桌宠、多智能体编排与长期记忆、技能系统与市场、端侧模型与本地语音、长任务恢复与项目管理 Skill 五个方向，给出 Marguerite 桌面端的 P0/P1/P2 落地清单与许可红线，附录 C 列出已排除的弱相关项目。
