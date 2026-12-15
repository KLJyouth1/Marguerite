# Marguerite 开源灵感落地计划书

> 编制时间：2026-12-09。来源：《X 免费福利与开源灵感调研 —— 给 Marguerite 的启示》（`x-freebies-and-oss-2026-12-09.md`），12 个开源仓库全部已实际打开 README 核实。
> 本计划书只写“做什么、怎么做、做到什么算成”，不写空话；所有数字、链接均来自已核实来源，未核实的项单独列在第八节。
> 许可红线：MIT / Apache-2.0 的项目可自由学、自由改；FFMontage（GPL-3.0）与 Cherry Studio（AGPL-3.0）只学设计、不搬代码进闭源发行；ghostcut-ai 许可证未核实，引用前先确认。

---

## 一、目标与总原则

**目标**：把 12 个开源项目的可复用做法，分三阶段落进 Marguerite 的视频 / 编程 / 办公三模式、Mallow 桌宠、skillsHub 技能市场与预置 MCP 目录，让产品更接近“温柔而能干、工业级可用、生态自持造血”。

**总原则**（Noah 已定的，不可违反）：

1. **成品为锚**：每项以“可下载、安装、打开、核心流程跑通”为完成标准；编译通过、推上桥都不等于完成。
2. **生态自持造血**：公司不是大厂，没有冗余算力。路线是本地优先 + BYOK（算力零成本）、用户生产内容（内容零成本）、分享即获客（获客零成本）；造血靠 Pro 卖便利、skillsHub 市场抽成（平台 10–15%，创作者拿大头）、以后团队版 / 企业版。
3. **诚实闭环**：每条链路入口 → 操作 → 后端 / 能力 → 结果 → 反馈 → 状态更新都走得通；断掉的要么修通，要么诚实标成“未实现 / 待 Windows / 待 Noah”，绝不伪装完成；前端不许调不存在的后端接口。
4. **只学设计，不搬代码**：GPL / AGPL 项目只借鉴交互与架构，不把代码搬进 Marguerite 闭源发行；MIT / Apache-2.0 的可自由用，但要保留声明。
5. **不追规模**：openclaw（139K 提交）、cherry-studio（11K 提交）是多年社区积累，Marguerite 只取架构分层与功能边界，不照搬体量。

---

## 二、现状基线（2026-12-09，诚实版）

| 模块 | 现状 |
|---|---|
| 视频模式 | 工业级后期画布规划已定（脚本 → 分镜 → 镜头生成 → 剪辑、角色一致、单镜头重生成）；缺确定性的、可审的编辑计划对象，缺“渲染前先验”交互 |
| 编程模式 | 三端开发环境规划已定；缺 spec 驱动的工作流、缺项目健康度检查、缺本地用量统计 |
| 办公模式 | OfficeStudio 已接通 office-docs 包，可出真实内容；缺 PPT 流水线、缺本地知识库、缺大文件流式处理 |
| Mallow | 24 态 v3 视频进行中（本计划书编制时 44/48 段已验）；SVG 15 态 + 微表情已落地；性格与台词散在代码里，无人格文件；无任务结束一屏报告 |
| skillsHub / MCP | 预置 MCP 目录 44 项（42 第三方 + 2 内置）；缺可信市场字段（来源、同步时间、扫描徽章）、缺瘦身预设、缺安装前安全扫描 |
| 协作方舟 | 概念与 Skill 系统规划已定（企业级项目管理经验沉淀为 Skill）；缺可执行的 spec 工作流骨架 |
| 超脑 / 大管家 | Phase 1+2 已实施，扩展 zip 已出包；其余 8 个 Agent 诚实标注“未接通” |
| 交付 | 尚无经核实的、可下载安装的成品安装包；Windows 本机验证与出包待 Noah 本机完成 |

---

## 三、来源仓库总表

| # | 仓库 | 许可 | 规模参考 | 学什么 |
|---|---|---|---|---|
| 1 | open-steps（kharmanskyi/open-steps） | MIT | 795 Star，含中文 README | 任务结束一屏报告、不可逆操作预演、BIG-PICTURE.md 项目记忆 |
| 2 | kevinlin/skills | MIT | 5 Star，很新 | spec 五阶段 + 人工确认门、文档保鲜、本地用量统计 |
| 3 | SenseNova-Skills（OpenSenseNova） | MIT | 6,149 Star | Tier 0/Tier 1 分层、PPT 三段流水线、Excel 大文件流式处理 |
| 4 | moviestar（jdilla1277/moviestar） | Apache-2.0 | AI 剪辑 CLI | 理解→计划→验证→渲染四步、结构化 JSON、非破坏性编辑计划 |
| 5 | vidonex（farshidrezaei/vidonex） | MIT | Go 合成引擎 | 声明式时间线 AST/DAG、dry-run、YAML 工程文件 |
| 6 | FFMontage（IsselSaizo/FFMontage） | GPL-3.0，只学设计 | 4 Star，v0.6.0 Beta | Tauri + 内置 FFmpeg + 内置 MCP + 沙箱插件、导出硬规则 |
| 7 | ghostcut-ai（himuvai47/ghostcut-ai） | 未核实 | 3 Star，仅 2 次提交 | 自动粗剪三段式、三档 B-roll 匹配、防重复规则 |
| 8 | awesome-agentic-AI-coding-template | MIT | 3 Star | AGENTS.md 唯一源、多 Agent 指令同步、一致性校验 |
| 9 | beginwithu/agent-skills | MIT | 13 Star，2026-12-01 创建 | 技能目录三档来源、瘦身预设、安装前扫描、版本钉死 |
| 10 | awesome-mcp-servers（metatool-ai fork） | MIT | fork，上游未核实 | MCP 选品池分类法、可视化管理、聚合入口 |
| 11 | openclaw | MIT | 约 395,915 Star | 本地 Gateway + 可插拔模型 + 三层扩展、soul.md 人格文件 |
| 12 | cherry-studio（CherryHQ） | AGPL-3.0，只学设计 | 54,278 Star | Agent 工作区、Quick Assistant、主题市场、本地知识库 |

---

## 四、实施路线

### 第一阶段：速赢（1–2 周）——先让“做完”看得见、“做事”有章法

#### P0-1 任务结束一屏报告 + 不可逆操作预演（来源：open-steps）

- **目标**：桌面端每次任务结束出一份一屏报告，不再甩一堆日志；删除、购买、发版、迁移等不可逆操作前强制预演失败。
- **任务**：
  1. 新增报告组件：一屏四行——做完没、要你做什么、新增了什么技术债、能不能关掉；任务结束自动弹出，写入任务记录。
  2. 新增预演关卡：不可逆操作执行前，跑一次“假设已失败，倒推原因”检查清单，由未参与决策的视角复核，列出最可能失败的 3 个点与回滚办法；用户确认后才执行。
  3. 会话钩子：会话开始自动注入路由表与上一份报告；会话结束有真实工作时自动索要报告（靠钩子保证，不靠提示词）。
  4. 白话重写：工程黑话自动转白话，坏消息单独成行、不藏段落里。
- **验收标准**：任一任务结束 1 秒内出一屏报告；不可逆操作无预演记录则无法执行；非技术用户读报告无障碍（抽 3 名真实用户读得懂）。
- **依赖**：无。**许可**：MIT，可自由用。

#### P0-2 spec 五阶段 + 人工确认门：协作方舟的执行骨架（来源：kevinlin/skills）

- **目标**：编程模式与协作方舟共用一套 spec 驱动工作流，Agent 不能自己跑完，阶段之间必须有人确认。
- **任务**：
  1. 落 `spec-coding` 五阶段：确认目标 → EARS 格式需求 → 设计文档 → 任务规划 → 逐个执行；每阶段结束停在确认门，等用户点头再进下一阶段。
  2. 产出物固定落到 `docs/specs/{feature}/`，成为后续技能的输入；跨会话可续。
  3. 落 `spec-lint` / `spec-compact` 一对文档保鲜技能：lint 定期扫孤儿 spec、死链、命名漂移、过期 TODO，做反向一致性检查（设计是否还覆盖需求、计划是否还覆盖设计）；compact 在交付后剥掉实施细节，只留 durable 的决策与上下文。
  4. 做成 Marguerite 的“项目健康度”功能：定期扫一遍，出健康分与待修清单。
- **验收标准**：一个真实功能从 spec 走到交付全程留痕；lint 能扫出至少 3 类真实漂移；compact 后文档减半但决策不丢。
- **依赖**：P0-5（项目记忆文件）。**许可**：MIT。

#### P0-3 AGENTS.md 为唯一源 + 一致性校验（来源：awesome-agentic-AI-coding-template）

- **目标**：同一套规则同步生成给各 Agent，不再多份拷贝漂移。
- **任务**：
  1. 定 AGENTS.md 为 canonical 文件；Claude Code、Copilot、Cursor/Codex、Gemini/Antigravity 的指令文件只做指针，由它生成。
  2. 规则分层：常驻指令 + 路径级规则（只在相关文件进上下文时加载）+ 技能 + 工作流 + Git hooks 质量门。
  3. 落防漂移工具链：`[FILL:]` 占位符标记所有定制点（grep 可扫）；`project-context.json` 做 canonical 项目元数据；校验脚本检查各 Agent 指令文件关键值一致；一键跑全部检查。
  4. 把它的 16 个技能清单里最有用的三项（`qa-audit` 九阶段安全 + 稳健审计、`doc-audit` 文档漂移检测、`release-readiness` 发布门禁）引进编程模式预置技能。
- **验收标准**：改一处规则，四份指令文件校验全过；`[FILL:]` 零残留可一键扫出。
- **依赖**：无。**许可**：MIT。

#### P0-4 本地用量统计进设置页（来源：kevinlin/skills 的 agent-insights / agent-cost）

- **目标**：用户在设置页看到自己各模型花了多少 token、多少钱，数据全程本地、不上传。
- **任务**：本地扫描各 Agent 会话日志，生成按模型、按会话、按日的用量与费用折算（按 API 价），做成设置页一页；提供导出；默认关闭上传，文案写明“数据不出本机”。
- **验收标准**：一次真实会话的用量在设置页可查，与账单口径一致；断网可用。
- **依赖**：无。**许可**：MIT。

#### P0-5 项目记忆：每项目一份 BIG-PICTURE.md（来源：open-steps 的 os-big-picture）

- **目标**：解决“换会话就失忆”——Agent 每会话先读现状总览再动手。
- **任务**：每个项目一份常驻文件：产品是什么、每个功能做到哪、哪些没人用了、排队事项是什么；每会话开始自动读，每会话结束按确认更新；支持用户确认后开 ticket。
- **验收标准**：新会话 Agent 不问已写明的事实；连续三会话无重复提问。
- **依赖**：无。**许可**：MIT。

#### P0-6 上下文管理器：沙箱执行 + 本地索引 + 按需取回（来源：mksglu/context-mode，补充调研最优先）

- **目标**：长会话、跑测试、读大日志不再撑爆上下文窗口；Token 成本降下来，且数据不出本机。
- **任务**：
  1. Hook 在工具执行前拦截大输出（如超 16 KB 的整文件读取、curl、长日志），改走沙箱执行：智能体写一小段脚本在沙箱里读数据，只有脚本打印的结果进上下文。
  2. 完整输出分块存入本机 SQLite 全文索引，按需取回（BM25 + RRF 融合检索）。
  3. 长会话压缩：用 ≤2 KB 快照 + 恢复命令续跑，而不是把整段历史塞进新会话。
  4. 明确边界：输出外置与检索不等于项目记忆；记忆仍走 P0-5 的 BIG-PICTURE.md。
- **验收标准**：一次读 100 KB 日志的任务，进上下文的字节数降 90% 以上；长会话续跑后不丢关键决策；断网可用。
- **依赖**：无。**许可**：ELv2（非 OSI 开源许可；插件免费，托管服务另付费）——只借鉴机制，不搬代码。

#### P0-7 自我怀疑质量关：先定基线，再写代码（来源：addyosmani/agent-skills，补充调研最优先）

- **目标**：把“绝不伪装完成”做成默认工作流，而不是靠提示词提醒。
- **任务**：
  1. 落 `doubt-driven-development`：对每个非 trivial 决策做对抗性复核（主张 → 抽取证据 → 怀疑 → 调和 → 停止），复核记录随代码一起留痕。
  2. 落 `constraint-driven-development`：先定质量基线写进 CONSTRAINTS.md（测试必须跑、覆盖率下限、禁止静默跳过检查），并抓智能体为求变绿而静默检查、跳过测试的行为——一经发现即打回。
  3. 与 P0-2 的 spec 五阶段接合：spec → 计划 → 构建 → 验证 → 评审 → 发布，每步可验证，合入前过评审关。
- **验收标准**：一次真实功能从 spec 走到发布全程留痕；故意埋一个“跳过测试求变绿”的行为能被基线检查抓住；评审关拦住至少一处真实缺陷。
- **依赖**：P0-2。**许可**：MIT。

---

### 第二阶段：模式深化（3–6 周）——视频、办公、编程各补最缺的一层

#### P1-1 视频 Agent 接口：理解 → 计划 → 验证 → 渲染（来源：moviestar）

- **目标**：给视频模式加一层确定性的、可审的编辑计划对象；模型不再直接拼 FFmpeg 命令。
- **任务**：
  1. Agent 交互循环四步：理解（加载视频、转写语音、按需看帧）→ 编辑（按 transcript 或时间码找片段，建非破坏性编辑计划）→ 验证（校验 spec、看单帧截图、试运行导出）→ 渲染（从验证过的计划导出），每一步返回结构化 JSON。
  2. 编辑计划非破坏性：可检查、可撤销、可重渲染；渲染确定性：同样输入 + 同样计划 = 同样输出，渲染路径无隐藏模型调用、无随机性。
  3. `doctor` 自检命令：视频模式启动时自检 FFmpeg / 模型 / 依赖，缺什么一次性报清。
  4. “渲染前先验”做成产品交互：先出单帧截图 / 试运行给用户确认，再全量渲染。
- **验收标准**：同一计划两次渲染逐帧一致；用户能在渲染前看到并改掉一处错误；缺依赖时一次报清不报错一半。
- **依赖**：P1-2（时间线对象）。**许可**：Apache-2.0。

#### P1-2 声明式时间线 AST / DAG + dry-run（来源：vidonex）

- **目标**：视频合成当成编译问题，可校验、可可视化、可 dry-run。
- **任务**：
  1. 时间线模型：AST → DAG → 优化 Pass → FFmpeg 命令；有理数时间数学（零帧漂移）；类型安全的 DAG 与流校验，提前拦滤镜图 pad 不匹配这类错。
  2. YAML 声明式工程文件作为视频项目保存格式（脚本 → 分镜 → 镜头 → 时间线全落一份文件，可版本管理、可复用）。
  3. `--dry-run` 只看编译出的 FFmpeg 命令不渲染；实时 Mermaid DAG 流程图检查器，把剪辑计划图形化展示给用户。
  4. 同一引擎三种形态预留接口：SDK / CLI / 桌面，对应 Marguerite 的桌面端 + MCP + 云端渲染。
- **验收标准**：一份 YAML 在三台机器渲染结果一致；pad 不匹配在编译期被拦住；dry-run 输出的命令可直接人工复核。
- **依赖**：P1-1。**许可**：MIT。

#### P1-3 PPT 三段流水线 + Tier 分层（来源：SenseNova-Skills，办公模式范本）

- **目标**：办公模式的 PPT 生成从“一次对话出稿”升级为“统一入口 → 强制大纲 → 多出口 → VLM 质检”的流水线。
- **任务**：
  1. 技能分层：Tier 0 基础能力（文生图、改图、识图、文本优化，统一走一个 runner）+ Tier 1 应用技能（调用 Tier 0 组合出成品），基础能力可复用、可组合，不把逻辑塞进一个大技能。
  2. PPT 流水线：统一入口（解析 PDF / DOCX / MD / TXT，产出任务包 + 信息包分发）→ 强制先出可编辑的 `outline.md`（不可跳过、不可手写）→ 三种出口：标准模式（样式规范 → 大纲 → 素材规划 → VLM 质检 → 逐页 HTML → 审阅 → 导出 PPTX）、动态模式（单文件 1280×720 动态 HTML 演讲稿）、创意模式（每页一张 16:9 全页 PNG 再拼 PPTX）。
  3. 配套工具：`doctor`（只报告环境问题、不写配置）与可视化微调台（浏览器里微调已生成的 HTML 演讲稿，不直接改源文件）——用户改 PPT 不只靠对话。
  4. Excel 技能工程化：多表读取、超 1 万行自动转 Parquet、清洗、跨表聚合；大文件流式读（read_only + iter_rows）。
  5. 信息图技能：布局 × 风格可选，VLM 打分 + 多轮生成 + 质量排序。
- **验收标准**：同一份大纲三种出口各出一份可用成品；VLM 质检能拦住一处真实版式错误；1 万行以上 Excel 不卡死。
- **依赖**：P0-2（spec 流程可用于 PPT 需求确认）。**许可**：MIT（代码可学；它默认调 SenseNova 模型 API 要 Key 要付费，Marguerite 只借鉴架构，底层模型保持 BYOK / 可换）。

#### P1-4 自动粗剪三段式 + 三档 B-roll 匹配（来源：ghostcut-ai）

- **目标**：补上“脚本 → 分镜 → 镜头”链路里“选镜头”这一步最缺的编辑逻辑。
- **任务**：
  1. 三段式：素材索引（本地视觉模型看素材、镜头检测、抽代表帧、建 JSONL / SQLite 可搜索索引，含人脸元数据 `no_face` / `face_visible` / `uncertain`）→ 剪辑决策（Whisper 对齐旁白、定视觉节拍、语义检索配 B-roll、生成 `timeline.json`）→ 渲染（纯 FFmpeg、确定性、不用模型，GPU 检测、失败回 CPU、中间缓存、成片 QC 与时长校验）。
  2. B-roll 匹配三档：Literal（必须精确的画面）、Thematic（大致相关即可）、Brand Filler（旁白太抽象时用同品牌 / 同主题的好看空镜填，不硬配错画面）。
  3. 防重复机制：精确复用、邻近源片段、语义近重复、源视频轮换、视觉家族复用。
  4. 素材索引一次建成可复用，不用每支视频重分析；全程本地，素材不出本机。
- **验收标准**：一支 3 分钟口播视频自动粗剪可用，B-roll 无硬配错画面；同一素材二次剪辑不用重建索引。
- **依赖**：P1-1、P1-2。**许可**：未核实——先确认许可证再引用、再依赖。

#### P1-5 插件沙箱模型：声明式特效 + 白名单滤镜 + 安装前亮权限（来源：FFMontage，只学设计）

- **目标**：视频模式的插件与特效有安全模型，特效可装、不可乱来。
- **任务**：
  1. 插件 = 带 `plugin.json` 的文件夹，跑在无文件 / FFmpeg 访问权的 iframe 沙箱里；特效用声明式描述 FFmpeg 滤镜，只有白名单滤镜能通过，Rust 再校验一次完整滤镜图。
  2. 安装前展示权限；从 GitHub 安装时校验 SHA-256；连内置特效自己也走同一套插件 API（`core` 插件）。
  3. 两条硬性规则写进视频模式：“导出永远用原始文件、代理只用于预览”、“导出命令先校验再执行、日志留底”。
  4. 细节清单（按需做）：blade、ripple / roll / slip / slide 四种修剪、JKL 穿梭、磁吸时间线、In / Out 点、多时间线、`silencedetect` 一键切静音段、两遍响度归一化（-14 / -16 / -23 LUFS）、快捷键预设（Premiere / DaVinci / CapCut 三套）。
- **验收标准**：一个恶意插件拿不到文件系统；白名单外滤镜被拦；导出日志可追溯。
- **依赖**：P1-2。**许可**：GPL-3.0——只学设计，不搬代码。

#### P1-6 Serena 三层视频管线：静帧锁定 + 肉片切片 + 代码合片 + Skill 封装（来源：Serena 木瓜 Gemini 4 Neon + Google Flow 打法，补充调研视频模式核心）

- **目标**：视频模式从“一个提示词直出一条片”改成显式的三层管线；最贵的动态生成只占 3–5 个高光切片，其余 70% 的品牌信息在零视频成本的静帧层锁死；成片可复现、可换品牌复用。
- **任务**：
  1. 管线分层：导演 Agent（拆参考片 / 写分镜 / 查资料 / 定风格）→ 静帧锁定 → 动态素材 → 代码合成，每层有独立输入、输出与验收门禁，上一层不通过不准烧下一层的钱；导演 Agent 做成模型无关接口（Qwen / DeepSeek / Kimi / 本地模型可插拔，不写死 Gemini）。
  2. 静帧先行：生成 4K 主视觉静帧并分层抠图（角色层 / 道具层 / 背景层分开存）；字体对照表先在静帧上渲染验收，0 缺字、0 变形才放行；Mallow 一致性检查（同静帧包内多角度、多表情同模同色，漂移超阈值打回），收敛 v3 视频已暴露的角色漂移教训。
  3. 动态素材只拍“肉片”：只为全片 3–5 个高光时刻生成短动态（每段取 2–3 秒可用切片），其余镜头用静帧 + 代码动效（平移、缩放、视差、粒子）补齐；把预算模型做进产品（项目开始前先算动态切片数 × 单价 × 预期重抽次数并展示给用户），免费档给 Lite 级草稿切片、Pro 给高清肉片额度。
  4. 代码合片：分镜表（含每镜时间戳与鼓点）→ Remotion + FFmpeg 合成工程，按鼓点拼板、文字擦除、三栏分解，同一份工程可重复运行、换素材不换代码；这一层完全不受 Gemini 限制，作为视频模式第一个不依赖任何海外服务的闭环先做。
  5. QA 门禁产品化：静帧门（Logo/文字/Mallow 一致性自动比对）、动态门（切片首尾帧连续性、黑场/花屏/多余道具检测）、成片门（鼓点对齐度、字幕时间轴、分辨率/帧率/静音检查），任一门禁失败自动打回重做并记入成本账本。
  6. 封装成 skillsHub 的第一个视频 Skill——“一句话出片”：输入一句话（品牌 / 产品 / 参考片链接 / 时长 / 画幅），输出分镜表 + 视觉锁定包 + 5 段肉片提示词 + 合成工程 + 成片；发布时提供两套后端配置——海外版（Gemini + Flow）与大陆版（Qwen + 国内视频模型），同一 Skill、两套模型映射。
- **验收标准**：一条 22 秒成片按管线跑通，动态切片 ≤5 段；换品牌只换静帧包与肉片、模板与代码不动；任一门禁失败能自动打回；成本账本与实际扣费一致；产品文案写区间价（“一次成功约 X，重抽一次 +Y”），不把“50–100 积分/条”写成承诺价。
- **依赖**：P1-1、P1-2。**许可**：方法论自行重建（Serena 本人的 Skill 未找到公开仓库，不能声称复刻）；Remotion 与 FFmpeg 均为开源。**时效警告**：Veo 3.1 Fast 已于 2026-12-05 从 Google Flow 退役，复现须走 Gemini Omni Flash 1.2 或 Veo 3.1 Lite 并重新验算成本；Gemini 在大陆个人账号不可用，导演与动态层须换国内/本地模型（可灵、即梦、海螺、Seedance、通义万相；每家计价与商用授权接入前逐家核实）。

#### P1-7 代码地图：查询图谱，而不是 grep 文件（来源：Graphify-Labs/graphify）

- **目标**：新智能体接手 Marguerite 大代码库时，先查图再动手；改共享组件前先知调用者，查 bug 时追踪端点到存储的路径。
- **任务**：
  1. 代码用 tree-sitter 做本地确定性 AST 解析建图（不用 LLM、不建向量库、不上传代码）；每条边标注 `EXTRACTED`（源码中明确存在）或 `INFERRED`（推断），区分读到的与猜到的。
  2. 一次建图产出可点击交互图、关键概念报告、完整图谱 JSON；支持查两个概念间的最短路径。
  3. 接入协作方舟：图谱作为跨会话可复用的项目上下文，与 P0-5 的 BIG-PICTURE.md 互补；也可启发 skillsHub 的索引方式（先建图再问）。
- **验收标准**：一次真实重构前，图谱能列出全部调用者；一次真实 bug 定位，路径追踪端点到存储不超过 3 跳；建图 0 LLM 积分。
- **依赖**：无。**许可**：Apache-2.0。

#### P1-8 自我评分实验闭环：单文件可改 + 单一指标 + 固定预算（来源：karpathy/autoresearch）

- **目标**：给 Marguerite 智能体一个自我改进与评估 harness：改完跑固定测试/指标，达标才保留。
- **任务**：
  1. 借鉴“单文件可改 + 单一指标 + 固定预算 + 留/扔”闭环：每次实验只改一个文件、跑固定时长/固定指标，变好就留、变差就扔。
  2. 人写的指令文件（相当于轻量 skill）定死实验规则，智能体不能改规则、只能改目标文件。
  3. 实验记录可复现：每次实验的指标、改动、结论留痕。
- **验收标准**：一次真实模块优化走完闭环，指标提升可复现；一次变差的改动被自动扔掉。
- **依赖**：P0-2、P0-7。**许可**：MIT。

---

### 第三阶段：生态与桌面（6–12 周）——让技能市场可信、让桌面端可留

#### P2-1 skillsHub 目录模型：三档来源 + 瘦身预设 + 安装前扫描（来源：beginwithu/agent-skills）

- **目标**：skillsHub 从“堆列表”升级为“可信市场”。
- **任务**：
  1. 每个技能分 `official`（厂商仓库）、`curated`、`community` 三档来源；来源、同步日期、上游 commit SHA 钉死在 manifest，可溯源、可更新。
  2. 每个技能标体积（行数 / KiB）、是否含可执行脚本、来源与同步时间。
  3. 瘦身预设：不建议全量安装，4–6 个技能一组的小预设；给视频 / 编程 / 办公三个模式各做一个官方预设，一键装；明确写出“超过 10 个激活技能会撑爆上下文、描述互相抢触发优先级”。
  4. 安全机制：提交时静态检查——YAML frontmatter 解析、LICENSE 核对、拒绝 symlink、5 MiB 上限、Python AST 扫描 `eval` / `os.system` / `pickle` 等危险调用、扫描隐藏 Unicode 与提示词注入字符串；安装器支持 `--info` 预览（体积 / 重叠警告 / 自带脚本）、`--status` 查漂移、`--update` 刷新；每个技能一个“已扫描”徽章。
  5. 上架规范模板：统一目录结构（`SKILL.md` + `references/` + `agents/` + `scripts/`，frontmatter 声明 `version`，`versions.json` 集中管版本），照 kevinlin/skills 的做法。
- **验收标准**：市场每个技能可溯源到上游 commit；一个含 `eval` 的恶意技能在提交时被拦；三个模式预设一键装完上下文不爆炸。
- **依赖**：P0-3（上架规范与 AGENTS.md 同源）。**许可**：MIT（注：该仓库很新，2026-12-01 创建，13 Star，质量未经长期验证，先小规模试点再全量）。

#### P2-2 MCP 选品池与可视化管理（来源：awesome-mcp-servers）

- **目标**：预置 MCP 目录从 44 项扩到有分类、有标注、有管理的选品池。
- **任务**：
  1. 按 30+ 类别组织选品池，每条标注语言（Python / TypeScript / Go / Rust / C# / Java）、范围（云端 / 本地）、操作系统（macOS / Windows / Linux）、是否官方实现，一眼判断“能不能在 Marguerite 桌面端跑”。
  2. 优先补三类：视频（video-editing-mcp、davinci-resolve-mcp）、编码（serena 基于语言服务器的符号化编码 Agent、DesktopCommanderMCP）、中文生态（B 站搜索 MCP）；另有 playwright-mcp（官方浏览器自动化）、Pipedream（2,500+ API 聚合器）。
  3. 补两个能力：MCP 连接的可视化管理页（参考 MetaMCP 的带 GUI 管理），以及多 MCP 聚合为一个入口（参考 pluggedin-mcp-proxy，避免每个 Server 各自配置）。
- **验收标准**：目录每条可判断能否在桌面端跑；新增 3 类 MCP 各至少 1 个真实跑通；管理页可开关、可删、可看状态。
- **依赖**：无。**许可**：MIT（注：该页是 fork，本页仅 7 Star，权威上游未核实；清单内各条目须逐个打开核实各自仓库后再上架）。

#### P2-3 架构分层：本地 Gateway + 可插拔模型 + 三层扩展（来源：openclaw）

- **目标**：三模式做成 Gateway 之上的模式插件，而非三个独立应用；换模型不用改其他东西。
- **任务**：
  1. 一个本地 Gateway 做会话、工具、事件、渠道连接的控制面；Control UI、CLI、TUI 都连它；同一套 Gateway 在笔记本上是个人助手、在服务器上是多人部署，区别只在配置不在代码。
  2. 架构原则写进文档：受信 Gateway、不可信执行、策略由代码强制；模型与 Agent 框架（Claude、Codex、本地模型）都是可插拔插件。
  3. 扩展分三层：tools、skills、plugins，并有官方市场分发；新能力“通常属于插件”，而不是塞进核心。
  4. 安全叙事写进产品文档与设置页：状态、记忆、凭据全在用户硬件上；DM 渠道默认陌生人需配对批准；工具默认在宿主上跑，沙箱需显式配置；更新检查与匿名统计可关，且文档写明“发了什么、怎么关”。
- **验收标准**：换一个模型不用改模式代码；一个新能力以插件形态接入，不动核心；设置页能看到并关闭全部遥测。
- **依赖**：P0-2、P2-1。**许可**：MIT。

#### P2-4 桌面端交互对标清单（来源：cherry-studio，只学设计）

- **目标**：补桌面端最缺的四块：Agent 工作区、Quick Assistant、本地知识库、多模型同屏对比。
- **任务**：
  1. Agent 一等公民：每个 Agent 有自己的指令、工作区、模型、工具权限；能操作文件、跑命令、用浏览器与电脑自动化工具；可定时运行、可接消息平台。
  2. 本地知识库：本地从文件 / 文件夹 / 网页建库，支持 PDF、Office 文档、图片、OCR，检索结果可用于对话与 Agent 工作流；对话历史与知识库存本机，支持本地与 WebDAV 备份。
  3. 桌面体验细节：多标签页与分离窗口、窗口置顶、Quick Assistant 浮窗、划词翻译、浅色 / 深色主题 + 自定义 CSS、主题市场。
  4. 模型层中立：接云厂商，也接 Ollama / LM Studio 本地模型；多模型同屏对比回答；富文本渲染（Markdown、代码高亮、公式、Mermaid 图、对话导出）。
- **验收标准**：知识库建成后可在对话中检索引用；Quick Assistant 浮窗可用；双模型同屏对比出结果。
- **依赖**：P2-3。**许可**：AGPL-3.0——只学交互与功能边界，不搬代码。

#### P2-5 Mallow 人格文件 + Quick Assistant + 主题市场（来源：openclaw 的 soul.md、cherry-studio）

- **目标**：Mallow 的性格、说话方式、桌宠行为写成一份可版本管理的人格文件；桌宠交互补浮窗与主题。
- **任务**：
  1. 一份人格文件管性格、语气、桌宠行为与各状态台词，改性格只改文件、可版本管理、可随主题切换；思考 / 工作 / 完成 / 出错只接真实 Agent 事件（已有规则不变）。
  2. Quick Assistant 浮窗：随时唤起、不打断当前工作。
  3. 主题市场：社区主题可装可换，Mallow 换装（视频琥珀贝雷帽、编程薄荷耳机、办公墨蓝领结）走主题机制。
- **验收标准**：改一句台词只改人格文件，不动代码；浮窗与主题市场可用。
- **依赖**：P0-1（报告组件复用）。**许可**：MIT / AGPL-3.0 设计参考。

#### P2-6 多智能体小队：团队即文件 + 一任务一负责人 + 需要你看板（来源：Antigravity PixelBots @de1lymoon、Antigravity /swarm，补充调研多智能体核心）

- **目标**：把 Marguerite 的多智能体协作从“一个笼统的 AI 助手”升级为“具名小队 + 显式交接 + 实时看板”。
- **任务**：
  1. 团队即文件：每个智能体 = 一个技能包（名字、描述、可用工具、模型、权限、交接规则），收敛成一份 markdown，一句话唤醒即加载整队；先做一个“Mallow 小队”技能包（视频/编程/办公三模式下常用的角色各 3–4 个），后续 skillsHub 市场卖的就是这类可安装、可组合的团队包。
  2. 一任务一负责人 + 显式交接：每个任务在同一时刻只有一个 owner，交接必须是一次带上下文的显式移交（做到哪、卡在哪、下一步是什么），下一任签收；每个 worker 的简报写清拥有什么、禁止碰什么、“完成”的验收标准；交接做成须审批/可审计的事件，与 Mallow 状态只接真实信号的原则一致。
  3. 独立验证员：每 2–4 个 worker 配 1 个 verifier，读 diff、跑测试，把问题发回给对应的 worker（不是发给所有人）。
  4. 实时看板：状态只有三种——waiting / needs you / done；`needs you` 是最有价值的一态（智能体卡住、缺信息、缺授权时翻成“需要你”并推送给 Noah，不静默重试、不假装完成）；看板每行固定四列：头像、名字、当前任务、状态；Board / Members / Graph 三视图作参考。
  5. 发布关口：测试通过 → 安全扫描（密钥/凭证）→ 独立审阅 → 全员确认 → 才能 ship，每一步都要有可验证的产物（测试报告、扫描结果、diff 审阅记录）。
  6. Mallow 团队化人格：一娃多态 → 一队多娃，给每个子智能体固定像素头像（12×12 SVG 像素画即可，成本极低）+ 固定名字 + 固定性格，头像动画与真实状态绑定（工作中、卡住、等用户、完成庆祝）；Mallow 仍是主角，各子智能体是它的“小队变体”，不是另起品牌。
  7. 成本护栏：多智能体并行配额度上限与“空闲零消耗”（被 @ 才唤醒），否则烧穿用户模型额度。
- **验收标准**：一次跨模式任务走完“分工 → 交接 → 验证 → 发布”全程留痕；一次智能体卡住正确翻成 needs you 并推送；一次发布缺任一步产物即被拦下；小队技能包一句话可加载。
- **依赖**：P0-1、P0-2、P2-1。**许可**：MIT / 官方机制借鉴。**诚实说明**：de1lymoon 原帖与 `pixelbots.md` 原文未在网上找到，本项以截图 + Antigravity 官方 `/swarm` 机制为准；Google 泄露版 PixelBots 是未官宣实验功能，引用时注明“未发布、未官宣”。

#### P2-7 办公工作流画布与模板库（来源：n8n-io/n8n）

- **目标**：把办公模式的重复劳动沉淀为可保存、可复用的可视化工作流；模板库本身成为获客与留存工具。
- **任务**：
  1. 节点式有向工作流：触发器 → 处理节点（可调外部 API、数据库、AI 模型）→ 输出；节点可视化拖拽，也可写代码。
  2. 官方模板库：给每个连接器配一键启用的官方模板（如“收到客户邮件 → 摘要 → 写进文档”）；用户说“每天早上汇总邮件、生成日报、发到群里”时直接套模板，不用每次临场对话拼装。
  3. 人工审批节点：涉及发邮件、付款、下单等不可逆操作时，工作流中插一个“等用户点确认”的节点，与现有审批机制同构。
  4. MCP 目录对标集成市场：学“连接器即货架”，每个连接器配模板与启用状态。
- **验收标准**：3 条真实办公工作流（邮件汇总、日报生成、群发）可保存、可复用、可定时跑；一次不可逆操作被审批节点拦下等确认。
- **依赖**：P2-2。**许可**：fair-code（Sustainable Use License + 企业许可，非 OSI 开源许可）——只借鉴产品形态，不搬代码入库。

#### P2-8 动效与组件底座：引擎 + 点睛动效 + 二选一组件库（来源：Motion、dinggao、DaisyUI、shadcn/ui，补充调研第 9 方向）

- **目标**：桌面端与官网的动效与组件有统一底座，不再每个按钮各用一种风格；Mallow 状态切换有 200–350ms 的柔和过渡。
- **任务**：
  1. 动效引擎选 Motion（MIT）：Mallow 状态切换过渡（弹簧+布局动画，200–350ms，与已定时长吻合）、三模式切换的布局动画、官网 Hero 入场与滚动动效、skillsHub 卡片的悬停/展开。
  2. SVG 动效用 Anime.js（MIT）：官网页脚雏菊动效（花瓣绽放、旋转、描边生长）、Mallow 的 SVG 微表情（眨眼、腮红、笑眼曲线）、加载动效（菊瓣旋转/描边进度）；与 Motion 并存（Motion 管组件过渡，Anime.js 管 SVG/装饰动效）。
  3. 列表动效先上 Auto-Animate（MIT，约 2–3KB）：给父容器加一行代码，skillsHub 列表筛选/排序、聊天消息流、任务清单自动有平滑过渡，作为“先让界面不生硬”的零成本第一步。
  4. 点睛动效抄 dinggao 免费 12 件（称 MIT，以仓库内 LICENSE 文件文本为准）：先试 ③ 分段胶囊（视频/编程/办公三模式切换）、⑨ 流体开关（设置页开关）、⑪ 变形操作胶囊（主操作按钮弹簧 overshoot）三件，改掉默认冷蓝色、换成奶油+琥珀再落地；官网 Hero/下载页用 ① 悬浮 Dock 或 ⑫ 波场做装饰动效；Pro 160 件先只在线试玩，不付费；液态玻璃风只宜用在控件与官网点缀，不宜整站照搬（与 Mallow 暖奶油气质不完全同调），WebGL2 在老设备上做降级。
  5. 组件底座二选一：前端是 Tailwind 栈用 DaisyUI（MIT，68 组件，主题系统可定制“奶油+琥珀” Marguerite 主题，一改 `data-theme` 全站换色；名字与雏菊品牌天然贴合是真实加分，但它不自带雏菊动效与 Mallow 形象）；否则用 shadcn/ui（MIT，复制源码模式，源码在自己手里，更适合桌面应用骨架与无障碍）；不必两个都装。
  6. 按钮状态机定型：从 Uiverse / Magic UI / UI Snippets 各取一两种定型后全站统一；AI 任务提交按钮用 Loading Button 的 idle/loading/success 三态，删除等危险操作用 Hold-to-Confirm（防误删），Mallow 互动按钮参考 Magnetic/Jelly Press 的按压回弹；官网营销面可用 Magic UI 的 Shimmer Button / Number Ticker / Bento Grid，桌面端内慎用流光效果。
- **验收标准**：Mallow 状态切换过渡 200–350ms 柔和无跳变；三模式切换用分段胶囊、设置页开关用流体开关（改色后）；全站按钮不超过 2 种规范样式；官网与桌面端视觉统一换一套主题即生效。
- **依赖**：P2-5（主题市场）。**许可**：MIT 为主；dinggao 免费件以仓库 LICENSE 文本为准，Pro 件另行商业许可，不在开源范围内。

---

## 五、时间线与里程碑

| 阶段 | 周期 | 里程碑（做到什么算成） |
|---|---|---|
| 第一阶段 速赢 | 1–2 周 | 一屏报告上线；spec 五阶段跑通一个真实功能；AGENTS.md 唯一源校验全过；用量统计页可用；BIG-PICTURE.md 在 3 个项目落地；上下文管理器让一次 100 KB 日志读取进上下文降 90% 以上；自我怀疑质量关抓住一次“跳过测试求变绿” |
| 第二阶段 模式深化 | 3–6 周 | 视频编辑计划对象 + YAML 工程文件可用；PPT 三段流水线三种出口各出一份成品；自动粗剪一支 3 分钟口播可用；插件沙箱拦住一次真实攻击测试；Serena 三层管线跑通一条 22 秒成片（动态切片 ≤5 段）；代码地图一次重构列出全部调用者；自我评分闭环一次变差改动被自动扔掉 |
| 第三阶段 生态与桌面 | 6–12 周 | skillsHub 每个技能可溯源 + 扫描徽章；MCP 管理页可用；Gateway 分层换模型不改模式代码；知识库 + Quick Assistant 上线；多智能体小队一次跨模式任务全程留痕；3 条办公工作流可保存复用定时跑；动效底座落地（Mallow 切换 200–350ms、分段胶囊、流体开关、按钮不超过 2 种规范） |
| 全程 | 持续 | 每阶段结束按第七节验收门验收；任一阶段验收不过，不进下一阶段 |

**排期说明**：周期是单人 + AI 协作的估计，Noah 本人环节（实名、绑卡、审批、Windows 本机验证与出包）不计入；每阶段的具体开工顺序由 Noah 定，本计划书只给优先级建议：最先做 P0-1、P0-2、P0-6、P0-7、P1-3、P1-6。

---

## 六、验收门与诚实约束

1. **成品门**：每项完成 = 在目标环境真实跑通（编译 → 运行 → 验证 → 出包 → 交付），自检通过不等于能跑，推上桥不等于有产品。
2. **闭环门**：每条链路入口 → 操作 → 后端 / 能力 → 结果 → 反馈 → 状态更新全走通；断掉的修通或诚实标“未实现 / 待 Windows / 待 Noah”，绝不伪装。
3. **许可门**：GPL / AGPL 代码零搬运；MIT / Apache-2.0 保留声明；ghostcut-ai 先确认许可证再依赖。
4. **数据门**：用量统计、知识库、Mallow 养成数据全程本地；遥测默认可关且写明发了什么。
5. **回归门**：每阶段结束跑一次全量自检（现有 106 项测试基线 + 本阶段新增测试），不通过不进下一阶段。

---

## 七、风险与不做清单

| 风险 | 应对 |
|---|---|
| 很新的小仓库质量未经长期验证（beginwithu 13 Star、FFMontage 4 Star、ghostcut-ai 3 Star、kevinlin/skills 5 Star） | 先小规模试点，跑通再全量；关键路径不只依赖一家 |
| ghostcut-ai 许可证未核实 | 先确认许可证再引用、再依赖；确认前只借鉴思路 |
| awesome-mcp-servers 是 fork，上游未核实；清单条目未逐个核实 | 上架前逐个打开各自仓库核实 |
| X 时间线未能直接打开，帖子层面可能还有更多优质项目未覆盖 | 本计划书第一版覆盖已核实的 12 个；补充调研新增 20+ 个来源，见附录补充链接；de1lymoon 原帖仍未找到 |
| Veo 3.1 Fast 已退役、Gemini 大陆不可用 | P1-6 复现须走 Omni Flash 1.2 或 Veo 3.1 Lite 并重新验算成本；导演与动态层换国内/本地模型；Fast 退役原文建议有浏览器权限的 agent 再当面复核一次 |
| dinggao 件数与许可口径不一致 | 件数以官网当前 172 为准（126 已过时）；免费件许可以仓库内 LICENSE 文件文本为准，商用前再读一遍；Pro 件另行商业许可 |
| n8n 是 fair-code、context-mode 是 ELv2 | 只借鉴产品形态与机制，不搬代码入库；ghostcut-ai 许可证仍待确认 |
| 规模诱惑：照搬 openclaw / cherry-studio 体量 | 只取分层与功能边界；每项验收以“跑通”为标准，不以“像它”为标准 |
|  breadth over closure（开新路、旧链路不闭合） | 每阶段验收不过不进下一阶段；Noah 的“先把已有链路逐条跑通”优先于开新项 |

**不做**：不搬 GPL / AGPL 代码；不做假数据、假按钮、假完成；不伪造下载量与用户量；不替 Noah 实名、绑卡、代签。

---

## 八、待 Noah 定的事

1. **开工顺序**：建议最先做 P0-1（一屏报告）、P0-2（spec 五阶段）、P1-3（PPT 流水线），是否同意，或另有优先项。
2. **ghostcut-ai 许可证**：确认前 P1-4 只做思路借鉴；是否接受先缓一缓。
3. **MCP 选品**：P2-2 的三类（视频、编码、中文生态）是否按建议挑，或他有指定要补的 MCP。
4. **人力与排期**：三阶段周期是估计，是否按 1–2 / 3–6 / 6–12 周排，或先只做第一阶段看效果。
5. **学生包与免费额度**：本计划书不管领取，只管落地；GitHub 学生包、Azure、百炼等领取步骤见调研文档第一部分，等他看完再定。
6. **Serena 路线模型替换**：Veo 3.1 Fast 已于 2026-12-05 从 Google Flow 退役，P1-6 复现须走 Gemini Omni Flash 1.2 或 Veo 3.1 Lite 并重新验算成本；Gemini 在大陆个人账号不可用，导演与动态层换国内/本地模型的映射（Qwen/DeepSeek/可灵/即梦/海螺等）是否按计划书建议，还是他有指定模型。
7. **PixelBots 原文**：de1lymoon 原帖与 `pixelbots.md` 原文未在网上找到，P2-6 以截图 + 官方 `/swarm` 机制为准；如需原文，请他在浏览器里直接打开 @de1lymoon 的 X 主页时间线查找，或确认是否按现有材料开工。
8. **dinggao Pro 是否付费**：计划书只要求先试免费 12 件、Pro 只在线试玩；$49 一次性 Founding Lifetime（首 100 席）是否买，由他定，不替他付费。
9. **组件底座二选一**：DaisyUI 还是 shadcn/ui，取决于前端是否 Tailwind 栈——请他确认桌面端/官网前端栈，或由执行 agent 先核实再定。
10. **n8n 与 context-mode 的许可**：n8n 是 fair-code、context-mode 是 ELv2，两者只借鉴产品形态与机制、不搬代码入库，是否接受；ghostcut-ai 许可证仍待确认（见第 2 条）。

---

## 附录：来源链接（12 个，全部本次已打开核实）

- https://github.com/kharmanskyi/open-steps
- https://github.com/kevinlin/skills
- https://github.com/OpenSenseNova/SenseNova-Skills
- https://github.com/jdilla1277/moviestar
- https://github.com/farshidrezaei/vidonex
- https://github.com/IsselSaizo/FFMontage
- https://github.com/himuvai47/ghostcut-ai
- https://github.com/Shreyash-Ghatage/awesome-agentic-AI-coding-template
- https://github.com/beginwithu/agent-skills
- https://github.com/metatool-ai/awesome-mcp-servers
- https://github.com/openclaw/openclaw
- https://github.com/CherryHQ/cherry-studio

**补充调研来源（2026-12-09 晚，核实方式见调研文档补充节；凡标“搜索结果核实”的未直接打开原文）：**
- https://github.com/karpathy/autoresearch
- https://github.com/google-gemini/demolab
- https://github.com/google-gemini/gemini-skills
- https://github.com/addyosmani/agent-skills
- https://github.com/mksglu/context-mode
- https://github.com/Graphify-Labs/graphify
- https://github.com/google-gemini/gemini-cli
- https://github.com/n8n-io/n8n
- https://github.com/sindresorhus/awesome
- https://github.com/XiaomingX/ai-money-maker-handbook
- https://github.com/Usagi-org/ai-goofish-monitor
- https://github.com/lukasz-madon/awesome-remote-job
- https://github.com/AZeC4/TelegramGroup
- https://github.com/paperswithbacktest/awesome-systematic-trading
- https://github.com/awesomedata/awesome-public-datasets
- https://dinggao.design/ 、https://github.com/VaneAi888/dinggao-ui 、https://github.com/VaneAi888/vane-gpt-image-skills
- https://github.com/motiondivision/motion
- https://github.com/juliangarnier/anime
- https://github.com/formkit/auto-animate
- https://daisyui.com/ 、https://github.com/saadeghi/daisyui
- https://ui.shadcn.com/docs 、https://github.com/shadcn-ui/ui
- https://github.com/shoelace-style/webawesome/
- https://github.com/uiverse-io/galaxy
- https://github.com/magicuidesign/magicui
- https://webdevpuneet.com/ui-snippets/buttons/
- https://www.testingcatalog.com/google-is-working-on-pixelbots-new-ai-agents-for-antigravity/
- https://www.llms.blog/posts/antigravity-swarm-preview-multi-agent
- https://support.google.com/flow/answer/16526234
- https://support.google.com/flow/answer/16352836
- https://cwyz.com/projects/gemini-4-neon-google-flow-tvc-commercial-pipeline-en

> 调研原文档：`x-freebies-and-oss-2026-12-09.md`（薅羊毛清单与 16 条启示原文）。
