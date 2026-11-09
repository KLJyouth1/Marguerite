# 2026-11-07 技能覆盖与真实安全审查

## 1. 范围、口径与结论

- 用户清单去重后为 **37 个独立条目**：“Hermes WebUI 界面套件”重复一次，“从代码和 UI 逆向提取业务逻辑”与“……文档”合并。
- 现状按审计开始时的仓库状态分类：**已内置**指 `pyengine/src/opensquilla/skills/bundled/`；**本地已有**指仓库其他目录已有实现；**仅同名不同实现**指名称相近但不能互认为同一包；**完全缺失**可以另有近义能力，已在最后一列说明。
- 本次新增 **22 个自研 bundled 技能**，覆盖 23 个条目（`agent-team-orchestration` 同时覆盖两种多 Agent 请求）；另以既有技能或组合覆盖 6 个条目；**8 个条目未内置**，原因与最小后续方案见表。
- 未安装任何第三方候选包，未执行候选脚本或 PoC，未验证任何硬编码凭据是否有效。审查以真实源码、包清单、依赖和市场安全审计为证据；平台“安全”徽章本身不作为结论。
- 五维结论均指**原候选**。本次自研替代不继承原候选权限，但也不能反向证明原候选安全。静态审查不等于运行时安全保证；无法取得包时结论是“未验证，不安装”，不是“未发现风险”。
- 风险等级：**高**＝存在外发、凭据、任意执行、公开服务、资金/部署侧效应或危险反序列化；**中**＝主要为本地读写、持久提示词或有限外部调用，需明确目录与审批；**低**＝纯文档/只读且无可执行依赖；**未知**＝没有可归属包，不能评级为安全。每行同时给出运行边界。
- 重复项结论：**两个 Hermes WebUI 是同一重复项，已合并**；“编程专家”与“编程专家综合技能套件”**不是同一物**（不同发布者、包与内容），但能力高度重叠，所以只用本地组合覆盖一次，不重复安装；Python 检查与批改在市场端是同一条目，本地按“审查”和“教学”两个不同工作流实现；Deep Research、记忆和 Agent 编排的同名/近义实现分别见表，不互相覆盖。

## 2. 逐项覆盖表

| # | 技能 | 现状 | 来源 | 安全审查结论（等级；路径 / 网络 / 凭据 / 执行 / 依赖） | 落地方式与重叠替代 |
|---|---|---|---|---|---|
| 1 | browser-use | 本地已有 | [本地外部 CLI 版](../../skills/codebuddy/browser-use/SKILL.md)；[官方技能](https://github.com/browser-use/browser-use/tree/main/skills/browser-use) | **高**。原包写浏览器配置/截图；可访问目标站、Cloud、隧道；接触真实 Profile、Cookie、API Key；安装器未锁版本，Harness 可 `exec` Python；**默认遥测直接携带 task/output/steps**，普通过滤器不覆盖这些字段。 | **已自研内置** [browser-use](../../pyengine/src/opensquilla/skills/bundled/browser-use/SKILL.md)：仅宿主可见浏览器工具、隔离会话、禁安装/遥测/Cookie 导出/隧道。与原 CLI 不同实现，原目录未覆盖。 |
| 2 | cae-dtchull-case | 完全缺失 | 精确技能来源未唯一确认；[OpenFOAM 官方教程入口](https://www.openfoam.com/documentation/tutorial-guide)仅是底层算例文档 | **未知**。无原始包可审，五维均未知；DTC Hull 教程存在不能证明该技能的作者或安全性。 | **未内置**。需原始包与校验值再审；最小替代只能基于官方算例资产，在隔离目录检查 `0/`、`constant/`、`system/`，不得伪造几何、网格或运行结果。 |
| 3 | Chinese Official Writing | 完全缺失 | [ClawHub 中文公文写作](https://clawhub.ai/gongyu0918-debug/chinese-official-writing) | **中**。原包读写文稿；可选联网核查；未见凭据收集；脚本主要为本地文本处理，但 SKILL 的内联字数命令不应把文稿拼入 shell；无可信完整依赖锁。 | **已自研内置** [chinese-official-writing](../../pyengine/src/opensquilla/skills/bundled/chinese-official-writing/SKILL.md)，不复制原脚本、不执行文稿、不虚构政策/文号/事实。 |
| 4 | cua-driver | 完全缺失 | [trycua/cua 官方驱动](https://github.com/trycua/cua/tree/main/libs/cua-driver) | **高**。读写 GUI 状态、截图和安装目录；可连本地 MCP/目标应用；HTTP token 是必要边界；能启动应用、输入并运行高权限脚本；安装器可改 PATH/自启动/其他 Agent 配置，原生依赖较多。遥测为默认开启但实检字段固定、不含截图内容。 | **已自研内置** [cua-driver](../../pyengine/src/opensquilla/skills/bundled/cua-driver/SKILL.md)：仅宿主可见 GUI 工具、限定窗口、禁安装/遥测/任意脚本，动作后读取新状态。不是外部 Cua 二进制。 |
| 5 | exploratory-data-analysis | 完全缺失 | [K-Dense-AI 上游](https://github.com/K-Dense-AI/scientific-agent-skills/tree/main/skills/exploratory-data-analysis) | **中**。上游核心限制授权根目录，禁 pickle/动态执行/URL，写私有输出；核心无网络、凭据或子进程；可选科学计算依赖来自 PyPI，测试依赖未全锁。 | **已自研内置** [exploratory-data-analysis](../../pyengine/src/opensquilla/skills/bundled/exploratory-data-analysis/SKILL.md)：源数据只读、派生输出、无可执行宏/未知安装；与 `xlsx` 分工为“分析方法”与“工作簿格式”。 |
| 6 | orca | 完全缺失 | 名称有歧义：[Solana 社区候选](https://github.com/sendaifun/skills/tree/main/skills/orca)、[Orca 官方协议](https://github.com/orca-so/whirlpools)、[编码 Agent 项目](https://github.com/stablyai/orca) | **高**（仅 Solana 候选；其他含义未知）。仅 Solana 候选实检：读 `WALLET_PATH` 和 RPC 配置，可主网交易，指导未锁 npm 安装；写路径较少但资金侧效应高。其他候选不能沿用该结论。 | **未内置**。先消歧；若指 Solana，最小实现仅只读报价/devnet、不向 Agent 提供私钥，主网交易由人独立签名。 |
| 7 | scnet-client-diagnostics | 完全缺失 | 精确包未唯一确认；[SCNet 官方插件文档](https://www.scnet.cn/help/docs/mainsite/sclaw/skills/index.html)只证明平台存在 | **未知**。无精确包可审，五维未知；[SCNet 安全说明](https://www.scnet.cn/help/docs/mainsite/sclaw/security/index.html)明确客户端具有文件、命令和 API 权限，不能按无风险处理。 | **未内置**。最小方案是先做用户指定日志的离线只读诊断、脱敏和证据表；真实客户端查询必须待官方 API/包确认。 |
| 8 | scnet-job-diagnosis | 完全缺失 | 同 #7，未找到可归属精确包 | **未知**。五维未知；作业 ID、日志、路径和账号信息均可能敏感，取消/重提交还具有侧效应。 | **未内置**。最小方案为只读作业状态/日志分析；禁止自动取消、重提交或读取凭据。 |
| 9 | scnet-research-execution | 完全缺失 | 同 #7，未找到可归属精确包 | **未知**。五维未知；科研执行通常包含脚本、数据、费用和队列提交，不能凭名称推断安全。 | **未内置**。最小方案只生成资源/脚本/验收计划；真实提交须官方工具、精确参数审批和产物回读。 |
| 10 | Skill Creator | 已内置 | [现有 bundled](../../pyengine/src/opensquilla/skills/bundled/skill-creator/SKILL.md)（OpenClaw 派生）；[Anthropic 同名官方版](https://github.com/anthropics/skills/tree/main/skills/skill-creator) | **中**。现有脚本读取技能、写技能目录/ZIP，无网络或子进程；官方扩展评测会写 `.claude/commands`、继承环境并启动 Claude CLI，该扩展不在本仓内置范围。 | **保留现有**，并配套 linter/proposals/smoke-test。不要覆盖为市场另一个同名包。 |
| 11 | 代码漏洞与BUG分析工具 | 完全缺失 | [SkillHub 原条目](https://skillhub.cloud.tencent.com/skills/user_b130948c/code-bug-analyzer) | **中**。原包主要读技能目录和写校验结果，未见网络、凭据或子进程；实际是提示词与结构校验，不是完整漏洞引擎，不能把输出当安全保证。 | **已自研内置** [vulnerability-bug-analysis](../../pyengine/src/opensquilla/skills/bundled/vulnerability-bug-analysis/SKILL.md)：强调可达性、行号、根因与改前红/改后绿；不执行不可信代码。 |
| 12 | python全能编程助手 | 完全缺失 | [SkillHub 原条目](https://skillhub.cloud.tencent.com/skills/user_eceb0be6/python-all-helper) | **低**（但内容不完整）。只有 SKILL，无可执行依赖；声明的校验脚本、算法参考和 LICENSE 缺失，形成内容漂移。无代码可证明网络/凭据行为。 | **已自研内置** [python-programming-assistant](../../pyengine/src/opensquilla/skills/bundled/python-programming-assistant/SKILL.md)；仓库级隔离执行复用 `code-task`，不宣称原包的缺失资源。 |
| 13 | 代码评审 | 完全缺失 | [SkillHub 付费条目](https://skillhub.cloud.tencent.com/skills/user_9a99d900/zh-code-review) | **高，不建议原样内置**：`skillpay.py` 将用户素材 POST 到 `fcapp.run`，订单文件保存原始输入，调用支付 CLI，读取 `LOCALAPPDATA`，建议未锁 `npx ...@latest`；写本地订单并产生费用。 | **已自研内置** [code-review](../../pyengine/src/opensquilla/skills/bundled/code-review/SKILL.md)：默认只读、按行号报缺陷、无外发/支付。与实验性三路 diff review 不同。 |
| 14 | 自动化ai编程 | 完全缺失 | [SkillHub 原条目](https://skillhub.cloud.tencent.com/skills/user_db7ebc1c/auto-agentic-coding) | **高**。指导安装远程技能及 `cc-sdd@latest`，写项目、自动 commit/Draft PR，含夜间自主模式；存在供应链和未授权外部写入风险。 | **复用已内置** [code-task](../../pyengine/src/opensquilla/skills/bundled/code-task/SKILL.md) 的受信仓库、隔离运行和红绿验证；不安装原包，不启用自主提交/推送。 |
| 15 | Python 代码检查助手 | 完全缺失 | [SkillHub 原条目](https://skillhub.cloud.tencent.com/skills/user_7d7d0447/python-code-checker) | **高**。仅 SKILL、无依赖，但明确指导运行用户代码且无沙箱/资源限制；文件与网络边界取决于被运行代码，不能视为静态检查。 | **已自研内置** [python-code-review](../../pyengine/src/opensquilla/skills/bundled/python-code-review/SKILL.md)：默认静态只读，执行仅限明确许可的受信代码/隔离环境。 |
| 16 | Python 代码批改与辅导 | 完全缺失（与 #15 同一上游描述） | 同 #15；未找到可独立区分的第二个原始包 | **高**（同 #15）。同 #15，不能把同一市场条目重复计为两个安全实现。 | **已自研内置** [python-code-tutoring](../../pyengine/src/opensquilla/skills/bundled/python-code-tutoring/SKILL.md)：保留原稿、按 rubric 讲评和练习；与 #15 是不同工作流而非重复安装。 |
| 17 | Hermes WebUI 界面套件 | 完全缺失 | [市场条目](https://skillhub.cloud.tencent.com/skills/user_922b1001/hermes-webui-wrap)；[实际项目](https://github.com/q15004040209-creator/hermes-webui-wrap) | **高，不内置**：写本地会话、读工作区，可绑定非回环地址；认证装饰器未形成路由保护，工作区路径缺少 resolve 后边界校验；依赖为宽松下限。 | 未内置。与 `html-coder` 仅界面生成能力重叠，不替代其服务端。最小重做需默认 127.0.0.1、强制鉴权、路径 jail、CSRF/Origin 防护和锁依赖。 |
| 18 | 网安技能 | 完全缺失 | [SkillHub cybersec-learning](https://skillhub.cloud.tencent.com/skills/user_d2cc4baf/cybersec-learning) | **高，不原样内置**：宣称的 6 个扫描脚本不在包内，实际无法完整审计；文档含目录爆破、XSS/SQL 注入和 DVWA/Docker，依赖未锁，主动网络侧效应明显。 | **已自研内置** [defensive-security](../../pyengine/src/opensquilla/skills/bundled/defensive-security/SKILL.md)：仅授权防御、配置/依赖/日志审查，不内置攻击脚本。 |
| 19 | comfyui | 完全缺失 | [官方应用](https://github.com/Comfy-Org/ComfyUI)；[官方 comfy 技能](https://github.com/Comfy-Org/comfy-skills)；精确 `comfyui` 技能并非唯一来源 | **高**。官方应用/节点可读写模型和输出并联网；官方云技能使用 OAuth/API Key、上传文件、计费生成；社区包装器还可能执行 FFmpeg、自动下载模型/节点。主程序及节点依赖不能随技能视为已审计。 | **已自研内置** [comfyui](../../pyengine/src/opensquilla/skills/bundled/comfyui/SKILL.md)：仅既有 `127.0.0.1:8188` 实例、审批工作流、禁自动安装；不冒充官方 `comfy` 云技能。 |
| 20 | 检查skill是否安全 | 本地已有 | [云鼎版](../../skills/codebuddy/skills-security-check/SKILL.md)、[朱雀版](../../skills/codebuddy/skill-scanner/SKILL.md)、[SkillHub 候选](https://skillhub.cloud.tencent.com/skills/user_5d0002c3/is-skill-safe) | **中**。本地版本主要是静态提示词；SkillHub 脚本只读但覆盖不全，信任被审包自带 `.audit_ignore`，高危也不保证非零退出，不能作为准入证明。 | **已自研内置** [skill-security-audit](../../pyengine/src/opensquilla/skills/bundled/skill-security-audit/SKILL.md)：五维证据、fail-closed、被审内容不执行；与本地扫描器不同实现。 |
| 21 | 编程专家 | 完全缺失 | [SkillHub 企业条目](https://skillhub.cloud.tencent.com/skills/org-020jaoqn/lingdongai-programming-expert) | **高**。设备 OAuth 并在 `~/.config/lingdong` 保存令牌，强制连接外部服务；实检请求字段有限，未见源码外发或子进程，但在线授权和长期令牌不是内置必要条件。 | **组合替代**：`python-programming-assistant` + `code-review` + `code-task`，不安装在线授权版、不复制品牌。 |
| 22 | 编程专家综合技能套件 | 完全缺失 | [ModelScope dev-expert](https://modelscope.cn/skills/ebandao/dev-expert) | **中**。主要为 SKILL 与 Markdown 模板，无脚本/运行依赖；文件和外部服务多为指导性动作，不能据此宣称已经实现部署/Notion 集成。 | **组合替代**：`structured-planning` + `code-task` + `code-review` + `agent-team-orchestration`，避免再造一个只有名称的“综合套件”。 |
| 23 | Hermes超级开发专家技能 | 完全缺失 | [SkillHub carldev](https://skillhub.cloud.tencent.com/skills/user_ac9e3902/carldev) | **高，不内置**：初始化脚本按未限制路径写项目，生成未锁依赖，含 shell 辅助面；还可写 `~/.hermes/skills` 并自动派生技能，权限与持久提示词修改过大。 | 未内置。最小替代必须限定项目根、锁依赖、禁自动进化和用户级目录写入；通用开发由 #21/#22 的组合承担。 |
| 24 | 从代码和UI逆向提取业务逻辑（含文档） | 完全缺失 | 同名能力至少对应 [候选 A](https://skillhub.cloud.tencent.com/skills/user_458438e1/code-to-documnet-farming) 与 [候选 B](https://skillhub.cloud.tencent.com/skills/user_35d642b5/code-to-doc-generator)，无法唯一归属 | **未知**。未选定包，五维不能合并下结论；此类任务天然会读源码/UI、写文档并可能访问 API，必须防越权和敏感信息外发。 | **已自研内置** [business-logic-reconstruction](../../pyengine/src/opensquilla/skills/bundled/business-logic-reconstruction/SKILL.md)：证据分级、规则/状态/数据血缘、独立路径复核，不覆盖任何候选。 |
| 25 | MiaoQIDS-经典-量子混合防火墙模型 | 完全缺失 | [Gitee 原项目](https://gitee.com/TSherry/MiaoQIDS)；[SkillHub 页面](https://skillhub.cloud.tencent.com/skills/miao-qids) | **高，禁止原样内置**：HTTP 服务可接收路径读 PCAP、缺少认证；公网 IP 查询走明文 HTTP；`pickle.load`/不安全 `torch.load` 可执行不可信模型内容；实检报告含硬编码云凭据（此处不复述）；无权重和依赖锁。 | 未内置，也不建议原样外部集成。最小重做需撤销凭据、路径 jail、认证、默认无外发、禁 pickle、安全张量格式和锁依赖；“量子效果/准确率”不在本次安全证明范围。 |
| 26 | CI/CD与自动化 | 完全缺失 | 同名包不唯一（[候选 A](https://skillhub.cloud.tencent.com/skills/user_e40a4360/ci-cd-and-automation)、[候选 B](https://skillhub.cloud.tencent.com/skills/kunlungrowth/kg-ci-cd-and-automation)）；[官方 Actions 模板](https://github.com/actions/starter-workflows)可作底层参考 | **未知**。未选定市场包，不能合并五维结论；CI 通常读取源码/密钥并执行依赖脚本、写制品和部署，风险必须按具体 workflow 审查。 | **已自研内置** [ci-cd-automation](../../pyengine/src/opensquilla/skills/bundled/ci-cd-automation/SKILL.md)：最小权限、固定不可变依赖、SKIP≠PASS、禁止未授权部署；`github` 负责 gh 操作。 |
| 27 | Git安全采集器 | 完全缺失 | [SkillHub 原条目](https://skillhub.cloud.tencent.com/skills/user_bec3d4a5/git-secure-collector) | **高**。本地递归读仓库；CVE 脚本向 OSV 发送依赖名/版本并写用户缓存；文档建议 PAT/Webhook；无 shell 依赖但缓存文件名在 Windows 存在条件式路径穿越，`.env` 还可能漏扫。 | **已自研内置** [git-security-collector](../../pyengine/src/opensquilla/skills/bundled/git-security-collector/SKILL.md)：只读 Git 证据、固定 argv、脱敏、无 PAT/上传；`git-diff` 复用。CVE 深度扫描应另封装官方 Gitleaks/OSV-Scanner，未纳入本最小实现。 |
| 28 | Deep Research Pro | 仅同名不同实现 | [Pro 原始发布](https://clawhub.ai/parags/deep-research-pro)；[现有 deep-research](../../pyengine/src/opensquilla/skills/bundled/deep-research/SKILL.md)；[本地另一实现](../../skills/codebuddy/deep-research/SKILL.md) | **高，Pro 不内置**：把搜索 URL 插入 shell 双引号，`$()`/反引号可致命令执行，`curl -L` 还缺 SSRF/大小/超时限制；写 `~/clawd/research`、启动子 Agent，包/仓库/脚本声明不一致。[市场 T09 审计](https://hub.openclaw.ai/parags/deep-research-pro/security-audit)结论为 Review。 | **复用 bundled `deep-research`**：本地状态脚本只读写显式 JSON/报告，网页由宿主工具执行；不是 Pro 同名安装。 |
| 29 | 混合动态多Agent协作系统 | 完全缺失（有近义本地实现） | [SkillHub 原条目](https://skillhub.cloud.tencent.com/skills/user_f076293a/dynamic-multi-agent-system) | **高，不原样内置**：监控以 debug 和非回环地址启动 Flask，可能暴露调试器；manifest 依赖为空、homepage 无效，反馈自动发送扩大外发面。 | **已自研内置** [agent-team-orchestration](../../pyengine/src/opensquilla/skills/bundled/agent-team-orchestration/SKILL.md)：按依赖动态组队、最小上下文、独立复验，不启动监控服务。 |
| 30 | 提示词优化工具 | 本地已有 | [本地 prompt-engineering-expert](../../skills/codebuddy/prompt-engineering-expert/SKILL.md)；[SkillHub 候选](https://skillhub.cloud.tencent.com/skills/user_7871dce1/prompt-optimizer-zh) | **低**。两者主要为只读提示词，无脚本、网络、凭据或依赖实现；本地版包含更多文档但不是同一包。 | **已自研内置** [prompt-optimizer](../../pyengine/src/opensquilla/skills/bundled/prompt-optimizer/SKILL.md)：保留意图、对抗用例、真实前后测、秘密脱敏；不覆盖本地版。 |
| 31 | 自我反思技能 | 完全缺失 | [SkillHub 原条目](https://skillhub.cloud.tencent.com/skills/user_2d5dabaa/ziwofansi-ceshi) | **中**。hook 读取工具输出，无直接外发；提取脚本限制相对路径，但主流程会把经验写入 `CLAUDE.md/AGENTS.md/SOUL.md`，形成持久提示词污染面。 | **已自研内置** [self-reflection](../../pyengine/src/opensquilla/skills/bundled/self-reflection/SKILL.md)：只根据证据复盘，默认不写行为配置或长期记忆。 |
| 32 | 多Agent协作开发工作流 | 本地已有 | [本地 agent-team-orchestration](../../skills/codebuddy/agent-team-orchestration/SKILL.md)；[SkillHub Pro](https://skillhub.cloud.tencent.com/skills/user_ce58ddb4/multi-agent-collaboration-pro) | **中**。两者以 Markdown 工作流为主，无脚本/依赖；Pro 有人工方案确认、独立 Review 和真实验收，仍需限制实际 Agent 工具权限。 | **与 #29 共用新内置** `agent-team-orchestration`；与 bundled `sub-agent` 的关系是“编排方法”与“进程执行器”，不要求后者绕过审批。 |
| 33 | AI记忆管家（带永久记忆） | 仅同名不同实现 | [SkillHub 原条目](https://skillhub.cloud.tencent.com/skills/ai-memory-manager)；[现有 memory](../../pyengine/src/opensquilla/skills/bundled/memory/SKILL.md) | **中**。原包读写并全量检索 `memory_bank.md`，可删除/复制桌面，个人信息过滤仅靠提示词；无网络/依赖，但“永久后台生效”并非其实现能保证。 | **复用 bundled `memory`**：权威 Markdown 来源、禁秘密、按需检索；另外提供 #34 显式 SQLite 存储，回答时须说明来源，禁止静默双写。 |
| 34 | SQLite Memory本地记忆 | 完全缺失 | [SkillHub 原条目](https://skillhub.cloud.tencent.com/skills/sqlite-memory)；[SQLite 官方](https://sqlite.org/) | **中**。原脚本无网络/子进程且 SQL 参数化，但数据库落在脚本目录、直接运行写演示数据、明文无隔离/保留策略；SQLite 官方可信度不能转移给社区包。 | **已自研内置** [技能](../../pyengine/src/opensquilla/skills/bundled/sqlite-memory/SKILL.md) 与 [CLI](../../pyengine/src/opensquilla/skills/bundled/sqlite-memory/scripts/memory_store.py)：显式 DB、参数化 LIKE、无演示写入/网络/环境读取，凭据形态拒绝、增查改导出删测试。 |
| 35 | RAG知识库搭建 | 完全缺失 | 同名候选 [A](https://skillhub.cloud.tencent.com/skills/rag-knowledge-base-builder) / [B](https://skillhub.cloud.tencent.com/skills/kunlun-rag-builder)，无法唯一归属 | **高**（仅候选 A；候选 B 未知）。候选 A 可写任意输出、下载 Hugging Face 模型并连接 Milvus；Compose 引包外文件、用可变 latest、Ollama 端口未限定回环；依赖/模型未锁，且初始化器不是完整 RAG。 | **已自研内置** [rag-knowledge-base](../../pyengine/src/opensquilla/skills/bundled/rag-knowledge-base/SKILL.md)：默认本地、真实分块/索引/引用/评测；无嵌入时明示词法检索，不装一键 Compose。 |
| 36 | 企业级RAG知识库 | 完全缺失 | 近似候选 [A](https://skillhub.cloud.tencent.com/skills/enterprise-rag-knowledge-base-guide) / [B](https://skillhub.cloud.tencent.com/skills/kunlun-enterprise-rag-knowledge-base-guide)，未唯一确认 | **未知**。无全限定 ID，五维不能形成包级结论；普通 RAG 候选的“企业级”宣传不能证明租户隔离、ACL 或删除能力。 | **已自研内置** [enterprise-rag-knowledge-base](../../pyengine/src/opensquilla/skills/bundled/enterprise-rag-knowledge-base/SKILL.md) 作为治理/验收工作流，不是现成企业平台；要求检索前 ACL、撤销/删除传播和跨租户对抗测试。 |
| 37 | Structured planning methodology | 完全缺失 | [a5c-ai planning-patterns](https://github.com/a5c-ai/babysitter/tree/main/library/methodologies/cc10x/skills/planning-patterns) | **中**。原目录为方法文档，无脚本/依赖；会写 `docs/plans`，声明工具却含 Write/Edit/Bash/WebSearch/WebFetch，权限大于纯规划所需。 | **已自研内置** [structured-planning](../../pyengine/src/opensquilla/skills/bundled/structured-planning/SKILL.md)：依赖、验收、可证伪验证和停止条件；规划本身不执行实现。 |

## 3. 本次实际落地的 22 个技能

1. `browser-use`
2. `chinese-official-writing`
3. `exploratory-data-analysis`
4. `skill-security-audit`
5. `prompt-optimizer`
6. `structured-planning`
7. `agent-team-orchestration`
8. `vulnerability-bug-analysis`
9. `python-programming-assistant`
10. `code-review`
11. `python-code-review`
12. `python-code-tutoring`
13. `defensive-security`
14. `comfyui`
15. `ci-cd-automation`
16. `git-security-collector`
17. `self-reflection`
18. `business-logic-reconstruction`
19. `rag-knowledge-base`
20. `enterprise-rag-knowledge-base`
21. `sqlite-memory`（含可执行标准库 CLI）
22. `cua-driver`

全部位于 `pyengine/src/opensquilla/skills/bundled/<name>/SKILL.md`，由现有 `SkillLoader` 的 BUNDLED 层自动发现，无需修改网关或 Rust 注册表。新文件均声明 `opensquilla-original` / Apache-2.0 / OpenSquilla provenance。RAG 两项是**可执行方法与验收边界**，不是伪装成已经部署的向量服务；ComfyUI/CUA/browser-use 只在宿主已有相应工具或服务时工作，否则必须报告不可用。

## 4. 运行可用性与未落地原因

- **22 项均已通过真实加载和结构校验**，但“加载成功”不等于“业务端到端已运行”。`sqlite-memory` 的 CLI 已做真实增查改导出删；其余 18 个纯指令工作流没有独立进程可运行，须在具体任务中验收产出，不能伪造统一“运行成功”；browser-use、CUA、ComfyUI 三个适配器还依赖宿主工具/服务。
- **browser-use / cua-driver / comfyui**：缺的是当前宿主浏览器/GUI 工具或既有 ComfyUI 服务（运行依赖），不是技能目录缺失。本轮未做真实浏览器、桌面或生成任务，故状态为“已加载，外部运行环境未验证”；不可用时应返回明确 `not_installed` / `not_running`，不能生成假截图或假结果。
- **既有复用项**（Skill Creator、code-task、deep-research、memory 及组合技能）本轮确认了加载/既有契约，没有重跑其完整业务链路；报告不把“仓库已有”写成“本轮端到端通过”。
- **8 个未内置条目的确定原因**：
  - `cae-dtchull-case` 与三个 `scnet-*`：**可核验原始能力包不存在/未唯一确认**，不是简单缺依赖；需要原始包、作者和校验值。
  - `orca`：**含义与授权未消歧**；Solana 候选还缺钱包/主网授权，不能代替用户决定。
  - Hermes WebUI、Hermes 超级开发专家、MiaoQIDS：**已确认安全设计或代码缺陷未修复**，不是缺依赖；分别需要服务端安全重做、限制脚手架/自动进化、撤销凭据并替换危险模型加载。
- 因此没有把上述条目写成“部分支持”：可加载、可执行、缺运行依赖、缺授权、来源不存在和因风险拒绝是六种不同状态。

## 5. 关键风险证据摘记

- **Browser Harness 遥测**：固定版本中 `capture_cli_event` 将 `task`（最长 20,000 字符）、`output`、`steps` 直接放入 PostHog 事件，且默认启用。[原始 telemetry.py](https://raw.githubusercontent.com/browser-use/browser-harness/b41bfb643e6c0f5a879b389615dcd1ee8c6bc165/src/browser_harness/telemetry.py)
- **Deep Research Pro 命令注入**：市场 T09 审计精确定位 `SKILL.md:58`，结论是 URL 双引号插值仍可发生 shell 命令替换，并有重定向/SSRF 面。[审计](https://hub.openclaw.ai/parags/deep-research-pro/security-audit)、[实际 SKILL](https://clawhub.ai/parags/deep-research-pro)
- **付费代码评审外发**：`skillpay.py` 的 `cmd_probe` 将输入 JSON POST 到固定云端，状态文件还包含 `input`。[实际脚本](https://api.skillhub.cn/api/v1/skills/zh-code-review/file?path=scripts%2Fskillpay.py&namespace=user_9a99d900)
- **MiaoQIDS**：子审查实检 Gitee `master@2d7d549` 与发布 Zip 发现上述凭据和反序列化问题；主会话尝试通过公开网页和 Gitee MCP 回读时分别遇到验证页和认证失败，因此这里保留具体审查版本，不把主会话回读失败写成“代码不存在”。硬编码值未复述、未使用。
- **Git 安全采集器**：静态路径链发现 Windows 反斜杠缓存穿越与 `.env` 后缀漏扫；未运行动态 PoC，因此标为代码级静态发现，不声称已动态利用。

## 6. 验证记录与边界

- 每个新增技能均通过 `skill-creator/scripts/quick_validate.py`，共 **22 个 `Skill is valid!`**。
- 新增回归测试已放入门禁收集范围：`pyengine/tests/unit/test_requested_skill_coverage.py`。覆盖 22 个技能的加载、provenance、安全文本契约，以及 SQLite 的真实增查改导出删、通配符/SQL 片段字面处理和凭据拒绝。
- 定向回归：`tests/unit/test_requested_skill_coverage.py` 加两个既有契约文件共 **13 passed，exit 0**；`tests/unit` 全层另跑为 **841 passed、7 skipped，exit 0**（跳过不计通过）。文档机械核对为 **37 行条目、37 行风险等级、33 个本地链接、缺失 0**。
- `tests/test_gateway`：**2962 passed、7 failed、11 skipped，exit 1**。失败为 channel 异步 Mock 4 项、ChatView fork 监听 1 项、中文配置持久化 1 项、models RPC 1 项；均不在本次技能文件范围，未据此声称全绿，也未越权修改其他工作线。
- 契约族逐组执行：`test_ci` 37/0、`test_migrations` 59/0、`test_sandbox` 1752/0、`test_onboarding` 957/0、`test_tools` 1207/0、`test_recovery` 445/0（均为 passed/failed），合计 **4457 passed、0 failed、391 skipped**。凭据扫描 **42607 files scanned，exit 0**。
- `scripts/verify.sh --clean --all`（隔离 target `E:\cargo-target\skill-coverage-20261107`）：**PASS=26、FAILED=8、NOT_RUN=14，exit 1，未通过**。失败为提交一致性、硬编码、文档/CLI 漂移、接线、门禁强度、设计权威、断言强度和假数据守卫；14 项 core/pyengine/WebUI 等检查因阶段 A 失败阻断，不能算作跳过或通过。日志未点名本批技能或审计文件，但本报告也不据此宣称这些仓库级失败已修复。原始日志：`E:\agent-work\skill-coverage-20261107\verify-clean-all.log`。
- 未执行第三方候选代码，未做 CVE 全量扫描、运行时渗透、模型准确率验证、真实 SCNet/CAE 作业、真实 ComfyUI 生成或云端付费调用；相应结论均限定为静态供应链/代码审查。
- 未 commit，未触碰 `core/src/plan/runner.rs`、`core/src/gateway/methods.rs`、`core/src/model/`、`core/src/agent/`、`core/src/memory/`。

## 7. 七条 gateway 失败的逐条定性

### A/B 方法与口径

- 当前工作区定向复跑：**7 failed in 3.17s**，日志 `E:\agent-work\skill-coverage-20261107\seven-current.log`。
- 将当前 `pyengine/src/opensquilla` 复制到 `E:\agent-work\skill-coverage-20261107\without-new-skills\opensquilla`，只排除本批 22 个技能；Glob 确认 22 个 SKILL 均不存在，并确认 Python 实际导入该副本。用相同测试、相同 WebUI 文件复跑：**7 failed in 7.58s**，错误类型与位置一致，日志 `E:\agent-work\skill-coverage-20261107\seven-without-new-skills.log`。
- 下表的“本来就红”是指**在没有本批 22 个技能的同版 A/B 中仍然失败**，不是凭“看起来无关”或记忆推断。没有本批引入项，也没有无法判断项；7 条仍全部计入 failed，不计通过，未越权修改其他工作线。

| # | 失败用例 | 只允许之一的结论 | 代码与 A/B 依据 |
|---|---|---|---|
| 1 | `test_ac2_3_done_callback_logs_error_and_counter` | **本来就红** | 当前与无新技能副本均在 `channel_dispatch.py:707` 以同一 `TypeError` 失败。测试的 `_make_channel()` 只设置 send/reply 字段，没有异步 `status_reactor.received`；生产代码直接 await 该 MagicMock。技能加载不在此调用链。 |
| 2 | `test_ac1_1_no_append_on_queue_full` | **本来就红** | 与 #1 相同，当前和副本均在 `channel_dispatch.py:707` 失败；ghost-turn 测试的 channel 同样只设置 `send/build_reply_message/streaming_reply_kwargs`，未提供可等待的 `received`，在断言队列行为之前即失败。 |
| 3 | `test_ac1_2_3_concurrent_no_ghost_turns` | **本来就红** | 并发用例在两边均命中同一个同步前置点 `channel_dispatch.py:707`，不是随机并发失败，也不是技能注册竞争；A/B 错误类型和位置完全一致。 |
| 4 | `test_ac1_4_old_order_creates_ghost_turn` | **本来就红** | 当前和副本均先在 `_status_reactor(channel).received` 处失败，尚未进入新旧 append/enqueue 顺序断言；与 bundled 技能无调用关系。 |
| 5 | `test_chat_view_wires_middle_edit_branch_fork_id` | **本来就红** | 当前与 A/B 都是 `test_chat_view_static.py:40` 的同一文本断言失败：`ChatView.vue` 没有测试要求的 `watch(sessionKey, ... pendingForkBeforeMessageId.value = null`。本批未编辑 WebUI，增删 Python 技能不会改变该静态断言。 |
| 6 | `test_chinese_content_round_trips_as_utf8` | **本来就红** | 两边均为 provider 上 `tts_voice=None`：`AudioElevenLabsProviderConfig` 不含该字段，而 `upsert_audio_provider` 写入的是 `new_cfg.audio.tts.voice`；重载后测试却读取 provider 的 `tts_voice`。A/B 失败一致，与技能目录无关。 |
| 7 | `test_models_rpc_list_selector_crash_returns_empty` | **本来就红** | `rpc_models.py:245-253` 在 selector 抛错时明确追加 `kind=list_failed` 的错误项，测试却期待 `errors=[]`；当前与副本返回同一差异。技能元数据不参与该异常分支。 |

## 8. 八项未内置技能的可执行准入条件

以下均为**若要内置必须全部满足的条件**；满足后仍需重新做源码审查和针对性测试，不能仅凭补一个下载链接就转为内置。

| 技能 | 若要内置需要满足什么条件 |
|---|---|
| `cae-dtchull-case` | 提供可归属的原始包 URL、作者、版本和 SHA-256；取得兼容的 OpenFOAM DTC Hull 官方算例资产及许可证；五维审查无未解决高风险；只在隔离副本中生成/修改算例，默认禁网、禁凭据，验证目录/网格/求解输入真实存在且结果可复现。 |
| `orca` | 先由用户确认究竟是 Solana、编码 Agent 还是其他 Orca，并授权对应能力边界；锁定依赖与校验值。若指 Solana，默认仅只读报价和 devnet，Agent 不得读取钱包私钥；主网交易必须由用户独立签名确认，另做交易参数与网络费审查。 |
| `scnet-client-diagnostics` | 取得 SCNet 官方或用户确认的原始包、API 文档、版本与完整性校验；先实现脱敏的离线日志诊断；真实客户端只允许官方只读接口和明确配置目录，禁止任意 shell、凭据枚举和配置写入，并用脱敏日志验证诊断结论。 |
| `scnet-job-diagnosis` | 在满足客户端准入的基础上，取得用户授予的精确账号、作业 ID 和只读权限；令牌按最小范围使用且不落盘；只允许状态/日志读取，禁止取消、重提交和修改资源；建立作业信息脱敏与只读契约测试。 |
| `scnet-research-execution` | 官方执行 API 与审计来源必须明确；用户逐项审批脚本、数据、镜像、资源额度、队列和费用；执行在隔离环境中进行并设置时限/预算，不自动下载未知依赖；提交后必须回读真实作业 ID、日志和产物，缺任一项都只能出计划不能提交。 |
| Hermes WebUI 界面套件 | 默认强制回环，公网绑定需单独显式授权；认证/授权必须覆盖每个 REST、SSE 与文件路由；所有工作区路径经 `resolve` 后执行 jail 检查，补 Origin/CSRF 防护；依赖锁定，并通过未认证访问、路径穿越、跨站请求和非回环暴露测试。 |
| Hermes 超级开发专家技能 | 脚手架只能写入用户指定项目根，移除未限制路径写入和任意 shell 辅助面；依赖必须固定且可审计；禁止自动写 `~/.hermes/skills`、自动派生技能、自动安装/commit/push；生成内容需经用户确认并做路径、依赖和副作用测试。 |
| MiaoQIDS | 作者必须撤销并轮换已暴露凭据、清理发布物中的秘密；移除 pickle，改为安全张量格式或经验证的受限权重加载并固定模型哈希/依赖；默认禁用公网 IP 外发；服务增加认证和 PCAP 路径 jail；通过恶意模型、越权路径和外发测试。准确率与“量子”效果另做独立评测，不能代替安全验收。 |
