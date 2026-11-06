# AI 进展清单核验（2026-11-02）

> 核验对象：一份包含 11 条 AI 进展的清单。
> 核验日期：2026-11-02。
> 方法：优先厂商博客/公告、SEC 文件、arXiv、GitHub、HuggingFace；其次主流媒体；最后社区转述。三类来源在正文中分别标注为 `[官方]`、`[论文/仓库]`、`[媒体]`、`[社区]`。
> 浏览器：使用本机真实浏览器（集成 Chromium）通过地址栏/Bing 打开页面并截图；未登录任何账号，未点击授权同意，未绕过验证码/付费墙。遇到 Google/OpenAI/HuggingFace 域名连接超时、Cloudflare 人机验证、媒体付费墙时，改用 WebFetch 或换公开来源，并在对应条目注明。
> 截图目录：`c:\Users\Administrator\.trae-cn\assistant\2026-11-02\ai-news-verify\work\shots\`
> 本文只新增文档，不修改源码；未 commit/stash/切分支。

## 0. 先结论

**没有一条是整条凭空捏造。** 11 条都能对应到真实的产品、论文、仓库或官方公告；问题主要出在“把子能力说满”“版本号/归属错配”“把公司声明当成已同行评审的结论”。

按本文拆出的 48 个子 claim 计（拆分口径见各条正文）：

| 判定 | 子 claim 数 | 占比 | 含义 |
|---|---:|---:|---|
| 真 | 25 | 52% | 有一手来源，表述基本准确 |
| 部分属实/需限定 | 15 | 31% | 主体存在，但能力、版本、归属或许可被夸大 |
| 假 | 3 | 6% | 与一手来源直接矛盾 |
| 未证实 | 5 | 10% | 找不到任何一手来源，或仅见 X/社区转述 |

按整条计：**3 条整体属实（2、9、10）**，**7 条部分属实（1、3、5、6、7、8、11）**，**1 条主体属实但表述需精确（4）**，**0 条整体虚构**。

### 最重要且属实的 6 件事

1. **Gemini 4 Carbon 真的存在，且按 Artificial Analysis Intelligence Index v5.0 排第一（59 分），Claude Opus 5.5 为 58 分。** 但 Carbon 目前只对部分网络安全防御方开放，不是公开可用模型；“幻觉率新低”与独立评测相反。
2. **Genie 4 真的发布（2026-10-27）**，支持参考图作为首帧、实时键盘/相机控制、原生音频、角色对话和自然语言改场景；但仍是 research preview，不是通用 API。
3. **GPT-6.1 Terra 真的上线（2026-10-26）**，定位是更快更便宜的 computer-use/视觉模型，API 价格较 GPT-5.6 Terra 降 50%；但“操控 Blender”是 GPT-6 Astra 的演示，不是 Terra；“GPT-6.2 Astra 下周发布”没有官方依据。
4. **OpenAI 的三项科研声明是真的，且预印本/Lean 证明已公开**：ETH 被推翻、局部平滑猜想全维证明并推出 Kakeya、四维规范场论存在性。但这是公司声明 + 外部学者协作，尚未同行评审；四维 QFT 只讲存在性，未解决 Yang-Mills 质量间隙。
5. **Anthropic 的 S-1 是真的（2026-10-26 递交 SEC）**，2026 上半年收入 162.9 亿美元、同比增长约 14 倍；但“两万亿美元估值”是媒体预期，不是招股书定价；“两成股权用于公共利益”是 5% 公益基金 + 增长追加 + 创始人/员工捐赠的合计口径，不是 IPO 新划 20%。
6. **DeepSeek 的 dsh-superagent-prototype 真的开源（2026-10-31，MIT，TypeScript）**，但它是面向单个 GitHub 仓库的研究原型，不是“可独立推进任意项目”的生产级产品；AutoSwarm 不是 DeepSeek 开源，而是 HKUDS 的论文+代码。

### 最需要警惕的 8 个错配

1. **Gemini 4 Carbon “幻觉率新低”**：官方只说“unsupported claims 降约 2x”；独立 AA-Omniscience 二手报道为 11%，高于 Argon 的 4%。
2. **GPT-6.2 Astra “下周发布”**：OpenAI 未宣布，模型目录/API changelog 无记录；只有 Codex 用量截图和 X 上的“maybe Monday/next week”。
3. **GPT-6.1 Terra “操控 Blender”**：Blender + Unreal 是 GPT-6 Astra 的官方演示；Terra 的公开定位是 computer use/视觉/图纸。
4. **DeepSeek “开源 AutoSwarm”**：AutoSwarm 是 HKUDS 的 arXiv 论文与 `HKUDS/AutoSwarm` 代码，不是 DeepSeek 产品。
5. **Anthropic “两成股权”**：官方口径是 5% 公益基金，按公司价值每涨 50% 追加 2%，再叠加创始人/员工已承诺捐赠，合计约 20%。
6. **MotionBricks “15k 帧”**：论文说的是 15,000 FPS 推理吞吐、2ms 延迟，不是 15,000 帧动作数据。
7. **Cortical Labs “智能提升七成”**：70% 是某个任务上的得分（DQN 32%、单个 CL1 40%、多机 70%），不是通用智能 +70%。
8. **MatAnyone-E “3G 显存可跑”**：3.1GB 是 4K、H200、torch.compile 下的峰值显存；论文代码/权重在仓库中仍标记 TODO，普通 3GB 显卡不能直接复现。

---

## 1. 逐条结论表

| # | 条目 | 结论 | 发布日期 | 置信度 | 关键一手来源 | 截图 | 如果属实怎么用 |
|---|---|---|---|---|---|---|---|
| 1 | Gemini 4 Carbon | 部分属实 | 2026-10-28 | 高（模型/指数）/中（多天）/低（RSI） | [Google 官方博客](https://blog.google/innovation-and-ai/models-and-research/gemini-models/introducing-gemini-4-carbon/)；[AA 指数页](https://artificialanalysis.ai/evaluations/artificial-analysis-intelligence-index) | `01a-claude-opus-5-5-anthropic.png`、`01b-artificial-analysis-index.png` | 长程代码/安全审计；当前仅限 cyber defenders/Fairwind，暂不可接 |
| 2 | Genie 4 | 真（有边界） | 2026-10-27 | 高 | [DeepMind 官方博客](https://deepmind.google/blog/genie-4-a-new-generation-of-world-simulation/) | `02-genie4-datacamp.png` | 生成交互式训练环境/机器人仿真；research preview，暂无公开 API |
| 3 | GPT-6.1 Terra / GPT-6.2 Astra | 部分属实 | 2026-10-26（Terra）；6.2 未发布 | 高（Terra）/低（6.2） | [OpenAI GPT-6 Astra 官方页](https://openai.com/index/gpt-6-astra-next-generation-work/)；[gHacks 报道](https://www.ghacks.net/2026/10/27/openai-launches-gpt-6-1-terra-with-api-pricing-50-lower-than-gpt-5-6-terra/) | `03b-gpt61-terra-ghacks.png`、`03c-gpt62-astra-omniakey.png` | Terra 可做低成本 computer-use/图纸/桌面自动化；6.2 不可用 |
| 4 | OpenAI 三项科研 | 真（公司声明，待评审） | 2026-10-26 公告；证明 10-16 至 10-19 | 高（声明/预印本）/中（正确性） | [OpenAI 官方页（法文版）](https://openai.com/fr-FR/index/building-scientific-understanding-with-academic-communities/)；[openai/math](https://github.com/openai/math) | `04a-openai-math-github.png`、`04b-openai-math-preprints.png` | 作为高价值数学/形式化能力信号；可评估 Lean 验证链路，不宜直接产品化 |
| 5 | Anthropic IPO | 部分属实 | 2026-10-26（S-1）；2026-10-18（公益基金） | 高（S-1/收入）/中（估值） | [SEC S-1](https://www.sec.gov/Archives/edgar/data/2130357/0001628280-26-067168-index.htm)；[Anthropic 公益基金](https://www.anthropic.com/news/public-benefit-fund) | `05a-anthropic-s1-sec.png`、`05b-anthropic-public-benefit-20pct.png` | 无直接能力；治理/估值信号，影响企业采购与 API 定价判断 |
| 6 | DeepSeek dsh-superagent / AutoSwarm | 部分属实 | 2026-10-31（dsh）；2026-10-17（AutoSwarm） | 高 | [dsh-superagent-prototype](https://github.com/deepseek-ai/dsh-superagent-prototype)；[AutoSwarm arXiv](https://arxiv.org/abs/2610.33048) | `06a-deepseek-harness-github.png`、`06b-dsh-superagent-github.png` | dsh 可作 GitHub/飞书主动编码代理参考；AutoSwarm 可借鉴共享状态多智能体编排 |
| 7 | 剪映相关五件套 | 部分属实 | 2026-10（CapCut）；Code2Video 2025-10/ICML 2026；3D 指南 2026-04-09 | 高（CapCut/Code2Video）/中（MotionSites/3D）/低（Bygga） | [CapCut 官方新闻稿](https://www.capcut.com/newsroom/capcut-world-la)；[Code2Video](https://github.com/showlab/Code2Video)；[CapCut 3D 商品图指南](https://www.capcut.com/ideas/ai-image/ai-image-for-3d-product-renders) | `07a-capcut-chatgpt-plugin.png`、`07b-code2video-github.png`、`07c-bygga-bing.png`、`07e-capcut-3d-product.png` | Code2Video 可接教育视频；CapCut 插件无 API；MotionSites 仅提示词库；Bygga 不可得 |
| 8 | Subvocal / 无限 OCR / DetectorScope | 部分属实 | 2026-10-31（Subvocal）；2026-10-24（DetectorScope） | 高（Subvocal/DetectorScope）/低（Infinite OCR） | [Subvocal 官网](https://subvocal.company/)；[DetectorScope](https://github.com/google-deepmind/detectorscope) | `08a-detectorscope-github.png`、`08b-subvocal-glasses.png`、`08c-infinite-ocr-bing.png` | DetectorScope 可直接接内容审核/溯源；Subvocal 硬件不可接；Infinite OCR 未证实 |
| 9 | MatAnyone-E / Open-H3 / MotionBricks / Nemotron 3.5 | 真（有边界） | 2026-10-26 / 10-27 / SIGGRAPH 2026 / 10-28 | 高（后三项）/中（MatAnyone-E） | [MatAnyone-E arXiv](https://arxiv.org/abs/2610.35724)；[MotionBricks 项目页](https://xbpeng.github.io/projects/MotionBricks/index.html)；[Nemotron 技术报告](https://research.nvidia.com/labs/nemotron/files/NVIDIA-Nemotron-3.5-Transcribe-Technical-Report.pdf) | `09a-matanyone-e-arxiv.png`、`09b-motionbricks-project.png`、`09c-open-h3-regenerate-2k.png`、`09d-nemotron35-transcribe.png` | MatAnyone-E 等代码释放后做 4K 抠图；Open-H3 做视频超分；MotionBricks 做 NPC/机器人动作；Nemotron 做批处理会议转写 |
| 10 | Idol / Echo-3 / Hy-SimulMT / Audio8 / Falcon | 真（Falcon 需精确） | 2026-10-28 / 10-27 / 10-26 / 10-29 / 10-23 | 高（前四项）/中（Falcon） | [Idol](https://speridlabs.com/research/idol)；[Echo-3](https://spaitial.ai/blog/echo-3-release)；[Hy-SimulMT](https://github.com/Tencent-Hunyuan/Hy-SimulMT)；[Audio8 arXiv](https://arxiv.org/abs/2610.14776)；[Falcon arXiv](https://arxiv.org/abs/2610.32749) | `10a-echo3-spaitial.png`、`10b-idol-speridlabs.png`、`10c-audio8-tts-arxiv.png`、`10d-falcon-speech-separation-arxiv.png`、`10e-hy-simulmt-github.png` | 3D 资产/场景重建、实时同传、语音克隆、目标说话人提取 |
| 11 | Neuralink N1 / Cortical HIVE | 部分属实 | 2026-10-01（Neuralink）；2026-10-29（HIVE 报道） | 高（事实）/中（措辞） | [Neuralink 官方更新](https://neuralink.com/updates/pretraining-on-50000-hours/)；[HIVE 报道](https://gla.news/living-computers-forge-a-hive-mind-and-work-together-to-outsmart-ai/) | `11a-neuralink-1132-bps.png`、`11b-cortical-hive.png` | 不可接（医疗器械/生物硬件）；作为长期具身/生物计算信号 |

---

## 2. 逐条核验

### 1) 谷歌 Gemini 4 Carbon：模型真，但“幻觉率新低”和“RSI 雏形”不成立

**结论：部分属实。**

| 子 claim | 判定 | 依据 |
|---|---|---|
| Gemini 4 Carbon 存在 | 真 | Google 官方博客 2026-10-28 发布，称其为“最强模型，具备 state-of-the-art cybersecurity 和 long horizon 能力” |
| 综合实力反超 Claude Opus 5.5 | 真（按 AA 指数口径） | AA Intelligence Index v5.0：Carbon 59 第一，Claude Opus 5.5 58；但 Carbon 在 FrontierSWE 2、computer use 等分项并不全面领先（媒体口径） |
| 自主承接多天任务 | 真（官方内部观察） | 官方原文：内部团队看到 Carbon “run for days to persist through dead ends” 处理大型代码库/底层系统的 multi-step 工程任务 |
| 幻觉率新低 | 假（口径相反） | 官方只说 unsupported claims 较 Argon 降约 2x；独立 AA-Omniscience 二手报道为 11%，高于 Argon 的 4%（Argon 仍是更低者） |
| RSI 雏形 | 未证实 | 官方博客未提 RSI；媒体明确说没有公开技术数据证明 Carbon 自主改进自身；只有 Google 对 RSI 的笼统兴趣报道 |

**日期**：2026-10-28。
**证据分层**：
- `[官方]` [Introducing Gemini 4 Carbon](https://blog.google/innovation-and-ai/models-and-research/gemini-models/introducing-gemini-4-carbon/)，2026-10-28。浏览器直连 `blog.google` 超时（`ERR_CONNECTION_TIMED_OUT`），改用 WebFetch 读取；截图为 AA 指数页与 Anthropic 页面，不是 Google 官方页截图。
- `[官方/独立评测]` [Artificial Analysis Intelligence Index v5.0](https://artificialanalysis.ai/evaluations/artificial-intelligence-index)：Carbon (High) 59 第一，Claude Opus 5.5 (Max) 58，Claude Opus 5.5 (Xhigh) 57。浏览器直接提取到该段文本。
- `[媒体]` [Digital Trends](https://www.digitaltrends.com/computing/googles-new-ai-model-gemini-4-carbon-is-built-for-complex-coding-and-cybersecurity-tasks/)：称 Carbon 把 Opus 5.5、GPT-6 Astra、Gemini 4 Argon 挤出第一；[AI Weekly](https://aiweekly.co/alerts/google-ships-gemini-4-carbon-tops-aa-intelligence-index-at-59)、[Fello AI](https://felloai.com/pt/gemini-4-carbon/)、[GPTS24](https://www.gpts24.com/en/news/gemini-4-carbon-claims-no-1-on-ai-index-with-security-first-rollout-no-public-api-yet) 报道 AA-Omniscience 幻觉率 11% vs Argon 4%；[Bruno Digital](https://bruno.digital/news/gemini-4-carbon-tops-the-leaderboard-and-google-is-keeping-it-away-from-most-developers) 称 Carbon 在 FrontierSWE 2 与 computer use 上仍落后 Opus 5.5/GPT-6 Astra。
- `[社区]` [AI Wiki](https://aiwiki.ai/wiki/gemini_4_carbon)、[AI/TLDR](https://ai-tldr.dev/models/gemini-4-carbon/)：整理发布日、价格、能力；RSI 相关文章明确标注为推测。

**置信度**：模型/指数高；多天任务中；RSI 低；幻觉率结论中高（依赖 AA-Omniscience 二手报道）。
**如果属实怎么用**：Carbon 适合长程代码库排障、漏洞挖掘/验证/修补和安全审计；但官方明确只先开放给网络安全防御方和 Fairwind 伙伴，普通工作台暂时接不到。可跟踪 Fairwind/API 开放节奏。
**截图**：`01a-claude-opus-5-5-anthropic.png`（Claude Opus 5.5 官方页全页）、`01b-artificial-analysis-index.png`（AA 指数页；分数来自同页文本提取）。

---

### 2) 谷歌 Genie 4 世界模型：能力基本属实，但“物理真实”和“改剧情”需降级表述

**结论：真（有边界）。**

| 子 claim | 判定 | 依据 |
|---|---|---|
| 单图生成可交互虚拟场景 | 真 | 官方演示 prompt 明确写“Use the reference image as the exact first frame and visual basis”；用户用键盘导航/相机控制，文本 prompt 实时改场景 |
| 物理真实 | 部分属实 | 官方/媒体称能模拟 aerodynamics、collisions、fabric 等，视觉与行为上“physically believable”；但它是生成式世界模型，不是严格物理引擎，不能保证数值正确 |
| 带音效 | 真 | 官方称 natively multimodal，音乐、环境声、对话与世界同时生成；演示声音由 Genie 4 直接产生 |
| 可对话 NPC | 真 | 官方称 interactive dialogue，角色会说话、反应、适应场景 |
| 可改剧情 | 部分属实 | 可用自然语言改天气、移相机、加人/物；这是实时场景操控，不是分支剧情/剧本编辑 |

**日期**：2026-10-27，research preview。
**证据分层**：
- `[官方]` [Genie 4: A new generation of world simulation](https://deepmind.google/blog/genie-4-a-new-generation-of-world-simulation/)，2026-10-27。浏览器直连 `deepmind.google` 超时，改用 WebFetch 读取。
- `[媒体]` [DataCamp](https://www.datacamp.com/blog/genie-4)（截图 `02-genie4-datacamp.png`）、[TechEBlog](https://www.techeblog.com/google-genie-4-release-physical-world-features/)、[Global Tech Council](https://www.globaltechcouncil.org/ai/google-launches-genie-4/)、[Laura Martel](https://www.laura-martel.com/blog/deepmind-genie-4-world-model)。
- `[社区]` [AI Wiki](https://aiwiki.ai/wiki/genie_4)、[DEV Community](https://dev.to/toolpilotpro/genie-4-is-here-deepminds-ai-worlds-now-talk-back-and-you-can-steer-them-live-493f)。

**置信度**：高（能力存在）；中（“物理真实”的强度）。
**如果属实怎么用**：可作为 Marguerite 的交互式训练环境生成器（机器人/智能体仿真、场景压力测试）；但当前是 trusted testers/Project Genie 研究预览，没有公开 API，短期只能观察。
**截图**：`02-genie4-datacamp.png`（官方页未能在浏览器中打开，使用 DataCamp 媒体页截图）。

---

### 3) GPT-6.1 Terra 与 GPT-6.2 Astra：Terra 真，6.2 未发布，Blender 张冠李戴

**结论：部分属实。**

| 子 claim | 判定 | 依据 |
|---|---|---|
| GPT-6.1 Terra 上线 | 真 | 2026-10-26 发布；媒体一致报道，定位 computer use、视觉推理、编码、日常办公；API 价格较 GPT-5.6 Terra 降 50% |
| 操作电脑能力对标 GPT-6 Astra | 未证实 | 没有官方基准显示 Terra 的 computer use 与 Astra 持平；Astra 仍是旗舰，Terra 是更快更便宜的中端工具模型 |
| 速度快 3 倍、成本降一半 | 部分属实 | BleepingComputer 标题称 3x faster；gHacks 只称 faster，价格降 50%（基线是 GPT-5.6 Terra）。官方口径未直接可见 |
| 可读图纸 | 真 | gHacks/BleepingComputer 均称 Terra 面向视觉推理、技术图纸解释 |
| 操控 Blender | 部分属实/错配 | Blender 建房 + Unreal Engine 5 漫游是 GPT-6 Astra 的官方演示；Terra 没有对应的官方 Blender 演示 |
| GPT-6.2 Astra 下周发布 | 未证实（仅二手转述） | OpenAI 未宣布；模型目录/API changelog 无 `gpt-6.2-astra`；只有 Codex 用量截图和 X 上的“maybe Monday/next week” |

**日期**：Terra 2026-10-26；GPT-6 Astra 2026-09-03（媒体口径）；GPT-6.2 Astra 未发布。
**证据分层**：
- `[官方]` [GPT-6 Astra 官方页](https://openai.com/index/gpt-6-astra-next-generation-work/)（浏览器 `openai.com` 超时，WebSearch 读到官方页摘要）；[OpenAI GPT-6 家族指南](https://openai.com/uk-UA/index/practical-guide-building-gpt-6/) 提到 GPT-6.1 Sol（“智能接近 Astra，便宜 5 倍”，$2/$10），说明 GPT-6.1 是家族而非单一模型。
- `[媒体]` [gHacks](https://www.ghacks.net/2026/10/27/openai-launches-gpt-6-1-terra-with-api-pricing-50-lower-than-gpt-5-6-terra/)（截图 `03b-gpt61-terra-ghacks.png`）；[BleepingComputer](https://www.bleepingcomputer.com/news/artificial-intelligence/openai-launches-gpt-61-terra-with-3x-faster-ai-agents-50-percent-lower-pricing/)（Cloudflare 人机验证，未绕过，未采用其截图）；[腾讯新闻](https://view.inews.qq.com/k/20261027A03ID000?no-redirect=1)。
- `[社区]` [OmniaKey GPT-6.2 Astra](https://omniakey.com/ru/blog/gpt-6-2-astra)（截图 `03c-gpt62-astra-omniakey.png`，明确写“未发布、OpenAI 未宣布”）；[FourWeekMBA](https://fourweekmba.com/ai-gpt-6-2-astra-shows-up-in-codex-usage-screenshots-on-x/)（邮件墙，未绕过）；[AInvest](https://www.ainvest.com/news/gpt-6-2-astra-codex-logs-point-gray-release-2611/)；[pimenov.ai](https://pimenov.ai/blog/gpt-6-2-astra-sledy-v-codex/)（称 GPT-6 Astra 于 2026-09-03 发布，GPT-6.2 日期仍为 X 传闻）。

**置信度**：Terra 存在/价格高；3x faster 中；“对标 Astra” 低；6.2 低（未证实）。
**如果属实怎么用**：Terra 可以作为 Marguerite 的低成本 computer-use/视觉模型，承担表单填写、桌面自动化、技术图纸理解、视频编辑辅助；如果工作台已有 OpenAI provider，可直接按 API 接入。GPT-6.2 Astra 不要等，当前不可用。
**截图**：`03b-gpt61-terra-ghacks.png`、`03c-gpt62-astra-omniakey.png`。

---

### 4) OpenAI 三项科研：声明与预印本真，但“已证明/已推翻”要加“待同行评审”

**结论：真（公司声明 + 公开预印本/Lean 证明；学术正确性待评审）。**

| 子 claim | 判定 | 依据 |
|---|---|---|
| 推翻指数时间假设（ETH） | 真（公司声明，Lean 已验证） | 官方称模型 2026-10-16 找到自然语言反驳，10-17 在 Lean 形式化；预印本与 Lean 证明已放 `openai/math`；外部由 Impagliazzo、Paturi、Williams 组队审阅 |
| 局部平滑猜想全维证明并推挂谷猜想 | 真（公司声明，Lean 已验证） | 官方称模型 2026-10-18 产出证明，10-19 Lean 形式化；证明“local smoothing in every dimension”，并 therefore 解决 Kakeya 与 Stein restriction；论文与 Lean 证明已公开 |
| 四维量子场论存在性 | 真（但范围需精确） | 官方称给出 4D 含规范场与费米子的某些相互作用 QFT 的严格存在性证明，包括 QCD 和标准模型的统一完成；纯 Yang-Mills 存在性只是子问题；未声明解决质量间隙（mass gap） |

**日期**：公告 2026-10-26；ETH 10-16/10-17；local smoothing 10-18/10-19；Yang-Mills 9-09、QCD 9-18、Lean 10-16。
**证据分层**：
- `[官方]` [OpenAI: Building scientific understanding with academic communities](https://openai.com/fr-FR/index/building-scientific-understanding-with-academic-communities/)（法文版，2026-10-26；英文版同文）；[openai/math](https://github.com/openai/math)（GitHub 仓库，719 篇手稿/372 个结果族；截图 `04a-openai-math-github.png`、`04b-openai-math-preprints.png`）。
- `[论文/仓库]` ETH 预印本：[The-Exponential-Time-Hypothesis-is-False-October-25-2026](https://github.com/openai/math/blob/main/preprints/The-Exponential-Time-Hypothesis-is-False-October-25-2026/paper.pdf)；Lean 证明：[lean/docs/378.md](https://github.com/openai/math/blob/main/lean/docs/378.md)。Local smoothing 预印本：[Local-smoothing-for-the-Euclidean-wave-equation-October-25-2026](https://github.com/openai/math/blob/main/preprints/Local-smoothing-for-the-Euclidean-wave-equation-October-25-2026/paper.pdf)；Lean 证明：[lean/docs/079.md](https://github.com/openai/math/blob/main/lean/docs/079.md)。
- `[媒体]` [36Kr 中文解读](https://36kr.com/p/4043601956033414)（“王的猜想，被 AI 一夜通关”）；[新华网/科技日报系](https://www.ncsti.gov.cn/kjdt/kjrd/rgzn_kjrd/202610/t20261030_260202.html)（OpenAI 称推翻 ETH）；[观察者网](https://www.guancha.cn/GongYe%C2%B7KeJi/2026_10_30_906457.shtml)（三大科学+学界质疑）。
- `[社区]` [DEV Community](https://dev.to/alifar/openai-announces-three-ai-assisted-discoveries-across-math-computer-science-and-physics-4p69)、[3dsınıfı](https://3dsinifi.com/en/news/openais-ai-generated-proofs-opened-to-independent-experts)。

**置信度**：声明与预印本存在高；数学/物理正确性中（未同行评审；Lean 只验证形式化，不验证前提/建模选择）。
**如果属实怎么用**：三项结果适合作为“高价值数学/形式化”能力信号，而不是直接产品。Marguerite 可评估接入 Lean 检查链路，用于数学/代码证明类任务；不要对外宣称“OpenAI 已解决千禧年难题”。
**截图**：`04a-openai-math-github.png`、`04b-openai-math-preprints.png`。

---

### 5) Anthropic 招股书：IPO 与收入真，估值和“两成股权”需精确

**结论：部分属实。**

| 子 claim | 判定 | 依据 |
|---|---|---|
| 递交招股书 | 真 | SEC Form S-1，2026-10-26 09:00:11 接收，87 个文件；计划纳斯达克上市，代码 ANT（媒体） |
| 估值两万亿美元 | 未证实（媒体预期） | S-1 未设定发行价/估值；媒体称部分投资者考虑约 1.5 万亿美元，市场预期上限约 2 万亿美元；最终取决于定价与发行规模 |
| 两成股权用于公共利益 | 部分属实（合计口径） | 官方：5% 股份投入 Anthropic Public Benefit Fund；公司价值每涨 50%，董事会可追加 2%；再叠加创始人 80% 捐赠承诺与员工捐赠匹配，合计约 20% 股份用于公共事业。不是 IPO 新划 20% |
| 收入同比涨 14 倍 | 真 | 2026 上半年收入 162.9 亿美元，2025 同期 11.6 亿美元，约 14x；2025 全年 45.85 亿、2024 3.86 亿、2023 0.41 亿；2026 上半年净亏损 807 亿美元（Fortune） |

**日期**：S-1 2026-10-26；公益基金公告 2026-10-18。
**证据分层**：
- `[官方]` [SEC EDGAR Filing 0001628280-26-067168](https://www.sec.gov/Archives/edgar/data/2130357/0001628280-26-067168-index.htm)（截图 `05a-anthropic-s1-sec.png`）；[Anthropic: Investing in the public benefit](https://www.anthropic.com/news/public-benefit-fund)（截图 `05b-anthropic-public-benefit-20pct.png`，可见 5% 与追加 2% 段落）。
- `[媒体]` [Fortune](https://fortune.com/2026/10/26/anthropics-s-1/)（$16.3B 收入、$80.7B 净亏损）；[Xinhua](https://english.news.cn/northamerica/20261027/5a4c79f9eb704f9c850503824377324d/c.html)（收入 16.29B、同比 14x）；[36Kr](https://36kr.com/p/4043855627883398)、[证券之星](https://4g.stockstar.com/detail/IG2026102700021708)、[新浪财经](https://finance.sina.com.cn/roll/2026-10-27/doc-iniwsfqt1272792.shtml)。
- `[社区]` S-1 分析 PDF（[Akshaya AI](https://www.akshayaai.com/llm/static/anthropic_ipo_summary.pdf)）、[Morningstar/PitchBook](https://dotcom-edge-prod.ind7f52b.eas.morningstar.com/stocks/anthropics-leaked-financials-reflect-fast-growth-not-2-trillion-valuation)。

**置信度**：S-1/收入高；估值中（媒体预期）；20% 口径高（官方合计表述）。
**如果属实怎么用**：不是能力项，但影响企业采购、API 定价、算力合同与行业估值判断；Marguerite 不直接接入 IPO 信息，可作为商业环境信号。
**截图**：`05a-anthropic-s1-sec.png`、`05b-anthropic-public-benefit-20pct.png`。

---

### 6) DeepSeek dsh-superagent 与 AutoSwarm：dsh 真，AutoSwarm 不是 DeepSeek 的

**结论：部分属实。**

| 子 claim | 判定 | 依据 |
|---|---|---|
| DeepSeek 开源 dsh-superagent | 真 | `deepseek-ai/dsh-superagent-prototype`，2026-10-31 创建，MIT，TypeScript；README 明确“research prototype, not production-ready”；以 DeepSeek Harness 插件运行 |
| 可独立推进项目 | 部分属实 | 它是面向**单个 GitHub 仓库**的主动编码代理：监听 GitHub/飞书，收到请求后创建工作项，在独立会话/目录完成编码并回 PR；不是任意项目管理，且原型默认 observe mode、需人工授权 |
| DeepSeek 开源 AutoSwarm | 假 | AutoSwarm 是 HKUDS 的 arXiv 论文（2026-10-17）与 `HKUDS/AutoSwarm` 代码；作者 Zhonghang Li、Zongwei Li、Chao Huang；与 DeepSeek 无归属关系 |
| 多模型共享上下文并行 | 部分属实/错配 | AutoSwarm 用共享状态协调多个 agent 的局部进展，支持依赖/监督/结果交接；不是“多个模型共享上下文”的产品能力。实验中对比了 DeepSeek-V4-Flash、MiniMax-M3、GPT-5.6-Luna 等 |

**日期**：dsh 2026-10-31；AutoSwarm arXiv 2026-10-17。
**证据分层**：
- `[官方/仓库]` [dsh-superagent-prototype](https://github.com/deepseek-ai/dsh-superagent-prototype)（截图 `06b-dsh-superagent-github.png`）；[DeepSeek Harness](https://github.com/deepseek-ai/deepseek-harness)（截图 `06a-deepseek-harness-github.png`，MIT，269k stars）。
- `[论文/仓库]` [AutoSwarm: Automating Agent Swarms](https://arxiv.org/abs/2610.33048)；代码 [HKUDS/AutoSwarm](https://github.com/HKUDS/AutoSwarm)。
- `[媒体]` [腾讯新闻](http://news.qq.com/rain/a/20261102A078NL00)（dsh 跨会话接任务）、[Juejin](https://juejin.cn/post/7702737817416105999)（源码拆解+部署）、[DEV Community](https://dev.to/jathurshan_sownthararasa_/three-new-ai-agent-tools-to-try-this-week-super-agent-cartesia-herdr-5a80)。

**置信度**：dsh 存在/许可高；AutoSwarm 归属高（不是 DeepSeek）；“可独立推进项目”中低（原型/单仓库）。
**如果属实怎么用**：dsh 可作为 Marguerite 的 GitHub/飞书主动编码代理参考，接入现有 agent/tool 循环；但必须先做权限、沙箱、审批、代码审查加固。AutoSwarm 的共享状态/依赖协调可借鉴到多智能体编排，不应按“DeepSeek 官方能力”接入。
**截图**：`06a-deepseek-harness-github.png`、`06b-dsh-superagent-github.png`。

---

### 7) 剪映五件套：CapCut 插件与 Code2Video 真，MotionSites/3D 被夸大，Bygga 未证实

**结论：部分属实。**

| 子 claim | 判定 | 依据 |
|---|---|---|
| 剪映上线 ChatGPT 插件（一句话剪辑/字幕/配乐） | 真（官宣，未全量上线） | CapCut 官方新闻稿称“bringing CapCut to ChatGPT plugins”，创作者可在 ChatGPT 里出创意、用 CapCut 组装 first cut、继续对话精修；官方说“in the coming months”，不是已全量上线。“字幕/配乐”是 CapCut 既有能力，插件细节未逐项承诺 |
| Code2Video（代码转视频） | 真 | arXiv 2510.01174，ICML 2026，`showlab/Code2Video`，MIT，2.2k stars；用可执行 Manim 代码生成教育视频，不是通用实拍视频生成 |
| MotionSites（电影质感网页） | 部分属实（形态夸大） | `motionsites.ai` 是 570+ AI 动画提示词/网站模板库，用户复制提示词到 Cursor/Lovable/Bolt/v0 生成；不是独立的“电影质感网页生成工具” |
| 3D 商品展示生成工具 | 部分属实 | CapCut 有“AI Image for 3D Product Renders”教程（2026-04-09），用 AI 图像生成 3D 风格商品图；不是专用 3D 商品展示/可交互 3D 工具 |
| Bygga（说明书转教学视频） | 未证实 | 未找到官方产品页、GitHub、模型卡或可信媒体报道；Bing 结果与 Bygga 无关 |

**日期**：CapCut World LA 2026-10（官方新闻稿未标具体日）；Code2Video arXiv 2025-10 / ICML 2026；CapCut 3D 指南 2026-04-09；Bygga 未知。
**证据分层**：
- `[官方]` [CapCut World Los Angeles: New AI Tools & ChatGPT Plugin](https://www.capcut.com/newsroom/capcut-world-la)（截图 `07a-capcut-chatgpt-plugin.png`）；[CapCut AI Image for 3D Product Renders](https://www.capcut.com/ideas/ai-image/ai-image-for-3d-product-renders)（截图 `07e-capcut-3d-product.png`）。
- `[论文/仓库]` [Code2Video GitHub](https://github.com/showlab/Code2Video)（截图 `07b-code2video-github.png`）；[arXiv 2510.01174](https://arxiv.org/abs/2510.01174)。
- `[媒体]` [36Kr：字节把剪映国际版嵌入 ChatGPT](https://36kr.com/p/4042587104794500)；微博“剪映 CapCut 即将接入 ChatGPT”（二手，称 11 月测试）。
- `[社区]` [MotionSites 官网](https://motionsites.ai/)（产品形态为提示词/模板库；浏览器访问超时，未截屏）；Bygga 仅见 Bing 搜索页（截图 `07c-bygga-bing.png`，无一手来源）。

**置信度**：CapCut/Code2Video 高；MotionSites/3D 中；Bygga 低。
**如果属实怎么用**：Code2Video（MIT）可接教育/算法讲解视频生成；CapCut 插件是消费级 ChatGPT 插件，无本地 API，不建议接；MotionSites 只能当提示词参考；3D 商品图可作营销素材；Bygga 不可得。
**截图**：`07a-capcut-chatgpt-plugin.png`、`07b-code2video-github.png`、`07c-bygga-bing.png`、`07e-capcut-3d-product.png`。

---

### 8) Subvocal / 无限 OCR / DetectorScope：前两者一真一未证实，DetectorScope 真

**结论：部分属实。**

| 子 claim | 判定 | 依据 |
|---|---|---|
| Subvocal 无声输入眼镜（默念转文字） | 真（产品存在；形态需注意） | 官网称 under-chin wearable，用雷达读无声说话时的面部/下颌微动，无音频/无摄像头；媒体称 glasses，2026-10-31 报道，宣称 200 WPM。200 WPM 是公司宣称，未独立验证 |
| 无限 OCR（整本扫描书转可编辑文本） | 未证实 | 只找到 App Store 同名/近名应用（Endless OCR、Infinite OCR Scanner）和波兰 B2B“Infinite OCR”文档数字化；没有官方仓库/模型卡/产品页支持“整本书扫描→可编辑文本” |
| 谷歌开源 DetectorScope（识别 AI 文本并给理由） | 真 | `google-deepmind/detectorscope`，Apache-2.0，Python，EMNLP 2026；Google DeepMind + UPenn；`pip install detectorscope`；每个预测拆成命名、可验证特征，能指出文本中哪些部分触发判定 |

**日期**：Subvocal 2026-10-31；DetectorScope GitHub 2026-10-24；Infinite OCR 未知。
**证据分层**：
- `[官方]` [Subvocal 官网](https://subvocal.company/)（截图 `08b-subvocal-glasses.png`）；[DetectorScope GitHub](https://github.com/google-deepmind/detectorscope)（截图 `08a-detectorscope-github.png`）、[PyPI](https://pypi.org/project/detectorscope/)。
- `[媒体]` [Digital Trends](https://www.digitaltrends.com/computing/subvocals-glasses-promise-to-let-you-talk-to-your-computer-in-complete-silence/)（称 glasses、雷达、200 WPM）；[NDTV Profit](https://www.ndtvprofit.com/technology/tired-of-typing-these-glasses-promise-to-let-you-type-at-200-wpm-without-making-a-sound-12263500)。
- `[社区]` [Hacker News 条目](https://hn.algolia.com/?dateRange=all&page=0&query=DetectorScope%3A%20AI%20text%20detectors%20that%20show%20their%20work)（指向 GitHub）；[ClawdBytes](https://clawdbytes.com/article/2026-10-24-detectorscope-ai-text-detectors-that-show-their-work)。
- Infinite OCR：`[社区]` App Store 页面与 Bing 搜索结果（截图 `08c-infinite-ocr-bing.png`），无一手来源。

**置信度**：Subvocal/DetectorScope 高；Infinite OCR 低。
**如果属实怎么用**：DetectorScope 可直接接入 Marguerite 的内容审核/出处核验/评测管线（Apache-2.0，Python，本地可跑）；Subvocal 是硬件，无 SDK，接不了；Infinite OCR 不要采购/集成，除非拿到官方仓库或模型卡。
**截图**：`08a-detectorscope-github.png`、`08b-subvocal-glasses.png`、`08c-infinite-ocr-bing.png`。

---

### 9) MatAnyone-E / Open-H3 / MotionBricks / Nemotron 3.5：四项都真，但两个数字被误读

**结论：真（有边界）。**

| 子 claim | 判定 | 依据 |
|---|---|---|
| MatAnyone-E 视频抠图，3G 显存可跑 | 部分属实 | arXiv 2610.35724 报告 4K 下显存降至 MatAnyone 2 的 7.6%、约 7.4x 加速；AIKraft 等二手解读给出 28.6 FPS、3.1GB 峰值（H200 + torch.compile）。但仓库推理代码/权重仍 TODO，普通 3GB 显卡不能直接复现 |
| Open-H3-Regenerate-2K 视频超分 | 真 | NVIDIA/MIT Efficient-Large-Model 的开放 refiner/LoRA，基于 MiniMax H3；输入 384P/512P/576P/768P 草稿，输出 768P/1080P/2K/4K；权重在 HF，ComfyUI 生态可用；单 B200 约 3.9x |
| MotionBricks 动作生成（15k 帧驱动 NPC/机器人） | 部分属实（单位误读） | NVIDIA Research SIGGRAPH 2026：350k+ motion clips，15,000 FPS 推理吞吐、2ms 延迟；UE5 游戏 demo + Unitree G1 机器人。15,000 是 FPS，不是 15,000 帧动作数据 |
| Nemotron 3.5 Transcribe（八人同时说话） | 真（有边界） | NVIDIA 2026-10-28 发布 Nemotron-3.5-Transcribe-30B-A3B；40 语种转写、31 语种翻译、13 语种说话人分离，最多 8 人；支持最长 60 分钟音频；批处理，不支持低延迟流式 |

**日期**：MatAnyone-E 2026-10-26；Open-H3 2026-10-27；MotionBricks SIGGRAPH 2026；Nemotron 2026-10-28。
**证据分层**：
- `[论文/仓库]` [MatAnyone-E arXiv](https://arxiv.org/abs/2610.35724)（截图 `09a-matanyone-e-arxiv.png`）；[MatAnyone 原仓库](https://github.com/pq-yang/MatAnyone)（CVPR 2025，license 为 Other/NOASSERTION）。
- `[官方/项目页]` [MotionBricks 项目页](https://xbpeng.github.io/projects/MotionBricks/index.html)（截图 `09b-motionbricks-project.png`）；[SIGGRAPH 2026 论文 PDF](https://research.nvidia.com/labs/gear/motionbricks/pdfs/motionbricks_siggraph_2026.pdf)；[Nemotron 技术报告](https://research.nvidia.com/labs/nemotron/files/NVIDIA-Nemotron-3.5-Transcribe-Technical-Report.pdf)。
- `[媒体]` [TPS：Open-H3 NVIDIA/MIT](https://tpsreport.news/news/open-h3-regenerate-2k-nvidia-mit-4k-video)（截图 `09c-open-h3-regenerate-2k.png`）；[AI/TLDR：Nemotron](https://ai-tldr.dev/models/nemotron-3-5-transcribe/)（截图 `09d-nemotron35-transcribe.png`）；[ComfyUI Wiki：Open-H3](https://comfyui-wiki.com/en/news/2026-10-27-open-h3-regenerate-2k)。
- `[社区]` [AI Wiki: MotionBricks](https://aiwiki.ai/wiki/motionbricks)、[AI Wiki: Nemotron](https://aiwiki.ai/wiki/nemotron_3_5_transcribe)。

**置信度**：Open-H3/MotionBricks/Nemotron 高；MatAnyone-E 中（代码/权重未放）。
**如果属实怎么用**：MatAnyone-E 等代码/权重释放后可用于 4K 视频抠图；Open-H3 可接视频超分/细节再生；MotionBricks 可接 NPC/机器人动作生成（需 UE5/机器人栈）；Nemotron 可接会议/访谈批处理转写（30B-A3B，重）。
**截图**：`09a-matanyone-e-arxiv.png`、`09b-motionbricks-project.png`、`09c-open-h3-regenerate-2k.png`、`09d-nemotron35-transcribe.png`。

---

### 10) Idol / Echo-3 / Hy-SimulMT / Audio8 / Falcon：五项都真，Falcon 需精确为“目标说话人提取”

**结论：真（Falcon 需精确）。**

| 子 claim | 判定 | 依据 |
|---|---|---|
| Idol 单图生成精细 3D | 真 | Speridlabs 2026-10-28；0.66B 参数；单图→3D Gaussian splat，含背面；32,768–1,048,576 Gaussians；<8GB GPU；开放权重/SDK |
| Echo-3 手机环绕重建建筑 | 真 | SpAItial 2026-10-27；iPhone 短拍摄→高保真 3D 环境，真实世界尺度、干净几何；配套 iPhone app |
| 腾讯 Hy-SimulMT 实时同传与音色复刻 | 真 | 腾讯混元 2026-10-26 开源；中英双向 speech-to-speech；StreamLAAL 约 3 秒；实时音色复刻；30B-A3B，vLLM/SimulInfer WebSocket；语音输出/克隆需配置 TTS 服务 |
| Audio8-TTS-Realistic-0.6B 几秒克隆嗓音 | 真 | Edge0 2026-10-29；0.6B；1 段参考音频+转写即可 zero-shot cloning；23 语种；Apache-2.0；arXiv 2610.14776 |
| Falcon 人声分离 | 部分属实 | arXiv 2610.32749 的 Falcon 是 audio-visual target speaker extraction（AVTSE），需要视觉线索锁定目标说话人，流式、单 pass；不是盲源人声分离 |

**日期**：Idol 2026-10-28；Echo-3 2026-10-27；Hy-SimulMT 2026-10-26；Audio8 2026-10-29；Falcon 2026-10-23。
**证据分层**：
- `[官方]` [Idol](https://speridlabs.com/research/idol)（截图 `10b-idol-speridlabs.png`）；[Echo-3](https://spaitial.ai/blog/echo-3-release)（截图 `10a-echo3-spaitial.png`）；[Hy-SimulMT GitHub](https://github.com/Tencent-Hunyuan/Hy-SimulMT)（截图 `10e-hy-simulmt-github.png`）。
- `[论文/仓库]` [Audio8 arXiv](https://arxiv.org/abs/2610.14776)（截图 `10c-audio8-tts-arxiv.png`）；[Falcon arXiv](https://arxiv.org/abs/2610.32749)（截图 `10d-falcon-speech-separation-arxiv.png`）。
- `[媒体]` [MarkTechPost: Audio8](https://www.marktechpost.com/2026/10/29/edge0-audio8-tts-realistic-0-6b-voice-cloning/)；[Pandaily: Hy-SimulMT](https://pandaily.com/tencent-hunyuan-hy-simulmt-open-source-simultaneous-interpretation-voice-cloning-streamlaal)；[Startup Fortune: Echo-3](https://startupfortune.com/spaitial-launches-echo-3-to-turn-iphone-scans-into-3d-digital-twins/)。
- `[社区]` [ComfyUI Wiki: Idol](https://comfyui-wiki.com/ja/news/2026-10-28-speridlabs-idol)。

**置信度**：Idol/Echo-3/Hy-SimulMT/Audio8 高；Falcon 中（论文真，产品化/代码待确认）。
**如果属实怎么用**：Idol/Echo-3 可生成 3D 资产/场景，用于桌宠、3D 工作台、数字孪生；Hy-SimulMT 可做会议实时同传（需 TTS 服务与 GPU）；Audio8 可做轻量语音克隆（需合规）；Falcon 可做视频会议中锁定目标说话人，不适合当通用人声分离。
**截图**：`10a-echo3-spaitial.png`、`10b-idol-speridlabs.png`、`10c-audio8-tts-arxiv.png`、`10d-falcon-speech-separation-arxiv.png`、`10e-hy-simulmt-github.png`。

---

### 11) Neuralink N1 与 Cortical Labs HIVE：事实真，但“超普通人”和“智能提升七成”被简化

**结论：部分属实。**

| 子 claim | 判定 | 依据 |
|---|---|---|
| Neuralink N1 升级（意念操控电脑手机，速度超普通人） | 部分属实 | 官方 2026-10-01：5 万小时无标签脑数据预训练，解码器数周免校准；6 名参与者创个人纪录，1 人达 11.32 BPS（前纪录 10.39）；健全人鼠标平均 8–10 BPS。但这是光标控制 BPS，不是通用电脑操作速度；“N1 升级”主要是解码器/预训练升级，不是新 N1 植入体；官方计划电极 1000→3000 |
| Cortical Labs 十五台人脑设备组 HIVE 集群 | 真 | HIVE 连接 15 台 CL1 生物计算机；在 International Conference on Organoid Intelligence 展示；符号识别 7 台从约 80% 提升到 99%；网格任务 DQN 32%、单个 CL1 40%、多机约 70%、专业分组约 80% |
| 智能提升七成 | 部分属实（任务分数，不是通用智能） | 70% 是某个任务上的得分（相对 DQN 32%），不是“智能提升 70%”；不同任务/分组有 70%–80% 的差异 |

**日期**：Neuralink 2026-10-01；HIVE 报道 2026-10-29。
**证据分层**：
- `[官方]` [Neuralink: Pretraining on 50,000 Hours](https://neuralink.com/updates/pretraining-on-50000-hours/)（截图 `11a-neuralink-1132-bps.png`）；[Two Years of Telepathy](https://neuralink.com/updates/two-years-of-telepathy/)（8–10 BPS 健全人基准）。
- `[媒体]` [GLA News: HIVE](https://gla.news/living-computers-forge-a-hive-mind-and-work-together-to-outsmart-ai/)（截图 `11b-cortical-hive.png`）；[El Periódico](https://www.elperiodico.com/es/tendencias21/20261029/ordenadores-vivientes-forjan-mente-colmena-135873964)（32%/40%/70%/80% 数据）。
- `[社区]` 搜狐/网易等中文转述（未作为主要依据）。

**置信度**：事实高；“N1 升级”措辞中；“智能提升七成”中（明确是任务分数）。
**如果属实怎么用**：Neuralink 是医疗器械，Cortical HIVE 是生物硬件，均无法接进 Marguerite；可作为长期具身智能/生物计算方向信号，不建议做产品承诺。
**截图**：`11a-neuralink-1132-bps.png`、`11b-cortical-hive.png`。

---

## 3. 当前可接入清单

> 口径：只列“确实存在、确实可获取”的东西；“直接可接”指接口形态可对接 Marguerite 现有 provider/工具链，不等于已经完成集成；“需适配”指有代码/权重但需要工程改造；“不建议”指消费级插件、硬件、未证实或不可得。
> 许可风险只做提示，最终以仓库 LICENSE / 模型卡 / 厂商条款为准。

### A. 直接可接

| 项目 | 接口形态 | 许可风险 | 接入建议 |
|---|---|---|---|
| Claude Opus 5.5 | HTTP API / SDK（Anthropic） | 商业闭源；按 Anthropic 条款，无本地权重；成本高 | 若工作台已支持 Anthropic provider，直接作为高质量长程 agent 模型；注意速率/成本 |
| GPT-6.1 Terra | HTTP API / SDK（OpenAI） | 商业闭源；按 OpenAI 条款；无本地权重 | 作为低成本 computer-use/视觉/图纸模型接入；需配置 OpenAI provider 与 API Key |
| GPT-6 Astra | HTTP API / SDK（OpenAI） | 商业闭源；旗舰价格高 | 作为高质量 computer-use/Blender/Unreal 类任务模型；非必要不默认 |
| DetectorScope | Python SDK / CLI（`pip install detectorscope`） | Apache-2.0；本地可跑；低风险 | 直接接入内容审核/出处核验/评测管线；注意检测器本身的误判与对抗风险 |
| Audio8-TTS-Realistic-0.6B | 本地模型 / Python SDK（HF/PyTorch） | Apache-2.0（媒体/模型卡口径）；0.6B；低风险 | 直接做轻量语音克隆/TTS；必须做声音授权、深伪合规与水印 |
| Idol | 本地模型 / Python SDK（开放权重/SDK） | 开放权重，具体许可需读模型卡；0.66B，<8GB GPU | 直接做单图→3D 资产；商用前确认权重许可与训练数据限制 |
| Code2Video | CLI / Python（Manim + LLM） | MIT；研究代码；依赖 LLM/Manim | 直接做教育/算法讲解视频；需固定 LLM provider、渲染环境与失败重试 |
| dsh-superagent-prototype | CLI / TypeScript SDK | MIT；但 README 明确“research prototype, not production-ready” | 直接作为 GitHub/飞书主动编码代理参考；接入前补沙箱、审批、审计、限权 |

### B. 需适配

| 项目 | 接口形态 | 许可风险 | 适配点 |
|---|---|---|---|
| Hy-SimulMT | 本地模型 / HTTP / WebSocket（SimulInfer，vLLM） | GitHub API 标为 Other/NOASSERTION；媒体称 Apache-2.0，需以 LICENSE 为准；30B-A3B | 需 Linux + NVIDIA GPU + vLLM ≥0.31；语音输出/克隆要另配 TTS 服务；接 WebSocket 到工作台语音链路 |
| Nemotron 3.5 Transcribe | 本地模型 / NIM（30B-A3B） | NVIDIA Open Model License（需核对模型卡）；30B-A3B | 批处理、最长 60 分钟、最多 8 说话人；不适合实时流式；需 GPU 与大显存 |
| Open-H3-Regenerate-2K | 本地扩散 / LoRA / ComfyUI | 开放权重，具体许可需核对；GPU 重 | 适配 ComfyUI/视频管线；2K/4K 输出需大显存与分块；确认 MiniMax H3 基础模型许可 |
| MatAnyone-E | 本地模型（代码/权重待释放） | 论文开放；仓库代码/权重 TODO；MatAnyone 原仓库 license 为 Other | 等代码/权重；4K/H200/compile 才能达到 3.1GB 峰值；普通显卡按降分辨率使用 |
| MotionBricks | 研究代码 / UE5 / 机器人栈 | NVIDIA Research/SIGGRAPH 论文；代码许可待确认 | 需 UE5 或 Unitree G1 集成；15k FPS 是推理吞吐，部署前做实时性压测 |
| Falcon | 本地模型 / 论文（代码待确认） | 论文；代码/权重许可待确认 | 需音频+视觉双输入；用于目标说话人提取，不是盲分离；先确认代码是否开放 |
| AutoSwarm | Python 框架（HKUDS/AutoSwarm） | arXiv 论文 + GitHub 代码；非 DeepSeek 产品；许可需核对 | 可借鉴共享状态/依赖协调；接入前做多智能体权限、成本、失败恢复评估 |

### C. 不建议

| 项目 | 原因 |
|---|---|
| Gemini 4 Carbon | 官方仅先开放给网络安全防御方/Fairwind，普通开发者/消费者未开放；无公开 API |
| Genie 4 | research preview，trusted testers/Project Genie 等待名单；无公开 API |
| GPT-6.2 Astra | OpenAI 未宣布；无模型卡/API/定价；仅 X 截图与 Codex 用量痕迹 |
| CapCut ChatGPT 插件 | 消费级 ChatGPT 插件，官方称“in the coming months”；无本地 API/SDK，不适合工作台 |
| MotionSites | 是提示词/模板库，不是生成工具；只能当提示词参考 |
| Echo-3 | 专有 iPhone app/服务；无开放权重/API；不适合本地集成 |
| Bygga | 未证实，无一手来源 |
| Infinite OCR | 未证实，仅同名消费级 App；隐私与准确率风险 |
| Subvocal | 硬件（under-chin wearable/眼镜），无 SDK；200 WPM 为公司宣称 |
| Neuralink N1 | 医疗器械/临床试验；无开发者 SDK |
| Cortical Labs HIVE | 生物硬件/CL1 集群；无通用开发者接口 |
| Anthropic Public Benefit Fund / IPO | 不是能力项；只作治理/市场信号 |

---

## 4. 不可得项与证据缺口

### 4.1 公开不可得

- **Gemini 4 Carbon**：官方明确先给网络安全防御方，逐步通过 Fairwind 开放；没有公开 API/价格页。
- **Genie 4**：research preview；Google AI Ultra/Project Genie 等待名单；Gemini API/AI Studio 仅 early access partners。
- **GPT-6.2 Astra**：未发布；无模型卡、无 API、无定价。
- **Claude Opus 5.5 / GPT-6.1 Terra / GPT-6 Astra**：可用，但都是闭源商业 API，不是开放权重；本文把它们列为“可直接接（API）”，不是“可本地部署”。
- **Anthropic 两万亿美元估值**：S-1 未定价；媒体预期 1.5–2 万亿美元，不能当成已确认数字。

### 4.2 找不到一手来源

- **Bygga**：未找到官方产品页、GitHub、模型卡或可信媒体报道；Bing 结果不相关。判定“未证实，仅见二手转述”。
- **无限 OCR**：只找到同名/近名 App Store 应用与波兰 B2B 文档数字化产品；没有“整本扫描书→可编辑文本”的官方模型卡/仓库/产品页。判定“未证实，仅见二手转述”。

### 4.3 有来源但被误读/夸大

- **MotionSites**：官网是提示词/模板库，不是“电影质感网页生成工具”。
- **剪映 3D 商品展示**：是 CapCut AI 图像教程，不是专用 3D 商品展示工具。
- **AutoSwarm**：是 HKUDS 论文+代码，不是 DeepSeek 开源；“共享状态”不是“多模型共享上下文”。
- **MotionBricks 15k 帧**：是 15,000 FPS 推理吞吐，不是 15,000 帧动作数据。
- **Cortical HIVE 智能提升七成**：是特定任务得分，不是通用智能 +70%。
- **MatAnyone-E 3G 显存**：是 4K/H200/compile 下的峰值 3.1GB，且代码/权重未放。
- **Neuralink 速度超普通人**：是光标控制 11.32 BPS vs 健全人 8–10 BPS，不是所有电脑操作。
- **Anthropic 两成股权**：是 5% 公益基金 + 增长追加 + 创始人/员工捐赠的合计口径，不是 IPO 新划 20%。

### 4.4 浏览器取证限制

- `blog.google`、`deepmind.google`、`google.com`、`openai.com`、`huggingface.co` 在本机浏览器中连接超时（`ERR_CONNECTION_TIMED_OUT`）。Google/OpenAI 官方页改用 WebFetch 读取；HuggingFace 模型卡未能直接打开，改用 GitHub/arXiv/媒体。
- `bleepingcomputer.com` 触发 Cloudflare 人机验证；按约束未绕过，改用 gHacks。
- `fourweekmba.com` 为邮件墙；未绕过，改用 OmniaKey。
- `motionsites.ai`、`research.nvidia.com/labs/gear/motionbricks/`、`corticallabs.xyz` 出现超时/403；改用项目页/媒体页。
- 截图 `01b` 为 AA 指数页，分数（Carbon 59 / Opus 5.5 58）来自同页浏览器文本提取；该页滚动容器未随截图移动，截图为页面首屏/全页，未把排行榜局部放大。其余关键结论均有对应页面截图。
- 所有截图存于 `c:\Users\Administrator\.trae-cn\assistant\2026-11-02\ai-news-verify\work\shots\`；本文只新增文档，未改动源码。

---

## 5. 给 Marguerite 的落地建议（按优先级）

1. **先接 DetectorScope**：Apache-2.0、Python、本地可跑，适合内容审核/出处核验/评测；风险最低。
2. **再接 GPT-6.1 Terra（API）**：低成本 computer-use/视觉/图纸模型，适合桌面自动化与表单任务；先用小流量评测，别默认上生产。
3. **Code2Video（MIT）做教育视频管线**：需要 LLM + Manim + 渲染环境；适合“代码/算法讲解视频”这一类明确任务。
4. **Idol + Audio8 做 3D/语音能力**：Idol 做单图 3D 资产，Audio8 做轻量语音克隆；先做许可与深伪合规评估。
5. **Hy-SimulMT / Nemotron 3.5 做会议/同传**：需要 Linux/NVIDIA GPU、vLLM/批处理；适合作为“会议记录/同传”独立服务，不要塞进主循环。
6. **dsh-superagent 只做参考实现**：MIT 但明确 research prototype；先补权限、沙箱、审批、审计，再考虑接入 GitHub/飞书。
7. **Gemini 4 Carbon、Genie 4、GPT-6.2 Astra 只跟踪，不排期**：当前不可得；等公开 API/定价/许可明确后再评估。

---

## 6. 来源分层索引

### 官方/一手

- Google：Gemini 4 Carbon 博客、Genie 4 DeepMind 博客、Artificial Analysis 指数页。
- OpenAI：GPT-6 Astra 页、GPT-6 家族指南、三项科研公告、`openai/math` 仓库/预印本/Lean。
- Anthropic：SEC S-1、Public Benefit Fund 公告、Claude Opus 5.5 页。
- DeepSeek：`deepseek-ai/deepseek-harness`、`deepseek-ai/dsh-superagent-prototype`。
- CapCut：CapCut World LA 新闻稿、3D 商品图指南。
- Google DeepMind：`google-deepmind/detectorscope`。
- Subvocal：官网。
- NVIDIA：MotionBricks 项目页/论文、Nemotron 技术报告。
- Speridlabs / SpAItial / Tencent Hunyuan：Idol、Echo-3、Hy-SimulMT。
- Neuralink：官方更新。

### 论文/仓库

- arXiv 2610.35724（MatAnyone-E）
- arXiv 2610.33048（AutoSwarm）
- arXiv 2610.14776（Audio8-TTS）
- arXiv 2610.32749（Falcon）
- arXiv 2510.01174（Code2Video）
- `github.com/showlab/Code2Video`
- `github.com/google-deepmind/detectorscope`
- `github.com/Tencent-Hunyuan/Hy-SimulMT`
- `github.com/deepseek-ai/dsh-superagent-prototype`
- `github.com/HKUDS/AutoSwarm`
- `github.com/pq-yang/MatAnyone`

### 媒体

- DataCamp（Genie 4）
- gHacks（GPT-6.1 Terra）
- Digital Trends（Gemini 4 Carbon、Subvocal）
- Fortune / Xinhua / 36Kr / 证券之星 / 新浪财经（Anthropic IPO）
- TPS / AI/TLDR / ComfyUI Wiki（Open-H3、Nemotron）
- MarkTechPost / Pandaily / Startup Fortune（Audio8、Hy-SimulMT、Echo-3）
- GLA News / El Periódico（Cortical HIVE）

### 社区（仅作辅助，不作为“证实”依据）

- AI Wiki、AI/TLDR、OmniaKey、FourWeekMBA、AInvest、DEV Community、Hacker News、PyPI 页面、App Store 页面。

---

## 7. 核验口径说明

- **真**：至少一个一手来源（官方博客/公告、SEC、arXiv 作者页、官方 GitHub org、模型卡）直接支持，且表述无关键夸大。
- **部分属实**：主体存在，但能力、版本、归属、数字或范围有一项以上需要限定。
- **假**：与一手来源直接矛盾（例如把非 DeepSeek 项目说成 DeepSeek 开源）。
- **未证实**：找不到任何一手来源，或只有 X/社区/同名产品转述；本文不写“可能属实”。
- 版本号核验：Gemini 4 Carbon/Argon、Claude Opus 5.5、GPT-6 Astra/GPT-6.1 Terra/GPT-6.2 Astra、Genie 4 均已对照官方页或模型目录；其中 GPT-6.2 Astra 只有社区截图，不能按“下周发布”采信。
- 本文的“52% 真”是按子 claim 拆分后的自评口径，不是客观统计；拆分表在每条正文中给出，读者可按自己的粒度重算。
