# 新模型与开源工具评估集成设计

- 日期：2026-11-30
- 基于桥 head：`2050b2cefe6c1455f0d7c7445dadba1cb58192be`（`docs(finance): 记账主体已定为公司`）
- 实施员 F 交付：五项开源的 guardian 适配器 + 本主设计文档；只写 staging，不推送
- 关联交付：实施员 D（Fara-7B）、实施员 E（GELab-Zero）——两节只写核实与评估，实施细节见其交付
- 状态：设计 + 骨架代码已完成；未在服务器上跑过，未接通任何外部服务

---

## §0 总表：7 项逐项结论

| # | 项目 | 结论 | 一句话理由 |
|---|------|------|-----------|
| 1 | 微软 Fara-7B（computer use 小模型） | 有条件接 | 7B 可本地跑；WebVoyager 73.5% 是厂商自述（含重试，独立复核仅 62%，不可对外引用）；官方标注实验性，须按 D 的交付做弹窗增强 |
| 2 | 阶跃星辰 GELab-Zero（GUI Agent + 部署基建） | 有条件接 | 4B GUI Agent，只能以后端服务化形态接入（字面“内置、脱离桌面端运行”做不到）；Android World 75.86 是 Pass@3，ScreenSpot-V2 90.5 查无出处已停用；实施细节见 E 的交付 |
| 3 | google/adk-go | 不接（Go 运行时） | Apache-2.0 可商用，但大管家是 Python 标准库运行时，语言不匹配；ADK 思想参考 Python 版 |
| 4 | TrendRadar | 有条件接（外部服务形态） | GPL-3.0，不可随闭源发行；只调外部 MCP Server，分析类只读工具先行 |
| 5 | Skyvern | 有条件接（外部服务形态） | AGPL-3.0，不可随闭源发行；只调外部 Skyvern Server，且须显式关闭 telemetry |
| 6 | BettaFish 微舆 | 不接代码，只借鉴范式 | GPL-2.0 + 主动爬取社媒合规风险高 + 2026-10 后维护放缓；多 Agent 分析范式可学，爬虫不复用 |
| 7 | strix | 接 | Apache-2.0，可商用；CLI 包装 + 范围守卫 + Noah 批，已落地 `tools_strix.py` |

总原则：**copyleft 代码一律不进 Marguerite 代码库、不随闭源发行**；
合规形态只有两种——独立部署的外部服务 + API/MCP 调用，或商业授权
（须法务确认）。“接”不等于“已接通”：除 strix 是本地 CLI 包装外，
其余外部服务在 staging 里默认全部是 `not_connected`。

---

## §1 Fara-7B（微软，computer use 小模型）

### 核实摘要

- 2026-11-24 发布，7B 参数，面向 computer use（电脑操作）；许可：代码 MIT（LICENSE 已亲读全文），权重 MIT 见于博客 + HF 元数据 + 模型卡，但权重仓内无独立 LICENSE 文件（404），商用前留档确认。
- WebVoyager 73.5% vs GPT-4o 65.1%：数字出自博客 Table 1，但为**厂商自述**（含重试；独立复核仅 62%；对照是提示词版 GPT-4o，原生 OpenAI CUA 是 70.9%），**不可对外引用**。
- 可本地跑（官方路线 vLLM + GPU，BF16 权重约 16.58 GB）；官方明确标注实验性，须沙箱运行，关键点必须停下等用户确认。
- 时效：Fara1.5 已发布（4B/9B/27B），Fara-7B 是上一代；不要把 Fara1.5 的数字混进来。
- Noah 的想法：用户启用 Computer Use 能力时，自动调用客户端内所有
  computer-use skill 和 tool；且在用户计算机环境配置符合模型部署运行
  条件时，优美弹窗提示是否采用这款模型进行增强与节省计费。

### 集成设计（评估部分）

- 定位：**本地增强选项，不是默认模型**。Computer Use 能力启用时才
  出现；是否采用由用户在弹窗里决定，不静默切换模型。
- 弹窗触发条件（缺一不可）：① 用户已启用 Computer Use 能力；
  ② 本机环境检测通过（显存 / 磁盘 / 运行时满足 7B 本地部署下限）；
  ③ 未采用过且未明确拒绝过（拒绝后不再反复弹）。
- 弹窗内容须诚实：写明是实验性模型、本地运行、预期节省的是中转
  计费、以及回退路径（效果不佳时一键切回原模型）。
- 与计费的关系：本地跑不走中转站、不扣积分；这一点要在弹窗与
  账单口径里写清，避免用户误以为“本地也要扣积分”。
- 风险：实验性模型在真实桌面操作上的失误率、误操作风险高于成熟
  模型；Computer Use 的每一步高风险操作仍须走现有审批分级，
  不能因为“本地小模型”就放宽审批。

### 实施细节（实施员 D 已交付，见 staging 内 D 的文件）

- `server/app/guardian/contract.py`（完整新版本）：新增 `computer_use`
  能力标志——`CapabilityNeed.computer_use` 与 `CapabilityFlags.computer_use`
  两个独立字段。关键点：Fara-7B 的工具调用是文本内嵌的 `computer_use`
  JSON（XML 包裹，11 个动作），不是标准 OpenAI function calling，
  因此 `tool_use` 必须为 False，同时用 `computer_use=True` 单独标明；
  调用方绝不能因 `tool_use=False` 就把它当成“不能操作电脑”，也绝不
  能因 `computer_use=True` 就给它发标准 function calling 参数。
  若不加这个标志，调用前校验会把 Fara-7B 误判为“不能调工具”，
  computer-use 任务永远通不过 `check_call`。
- `server/app/guardian/registry.py`（完整新版本）：文末新增
  `build_fara_7b_records()` 与 `register_fara_7b_local(registry)`——
  provider `local-fara`（OpenAI 兼容协议，本机 vLLM 端点
  `http://127.0.0.1:5000`，`credential_ref` 留空，本地 vLLM 无需
  API 密钥）；model `fara-7b`（`microsoft/Fara-7B`，显示名
  “Fara-7B（本地实验性）”，vision/thinking/json_mode=True，
  tool_use=False，streaming=False，context_window=128000，
  max_output_tokens=0（未知，按约定写 0，不编造），computer_use=True；
  快照时间 2026-11-30，来源为博客 + 模型卡 + 代码仓 URL；
  price_snapshot 留空——本地推理不消耗积分，无上游价，留空是正常状态）；
  角色组 `computer-use` → `fara-7b`（仅当该角色未指向其他模型时才设）。
  `register_fara_7b_local()` 幂等：已存在时不重复注册、不抛错、不覆盖。
- D 的改动说明：`server/app/guardian/CHANGES-fara-7b.md`；自检：
  `server/app/guardian/fara_7b_selfcheck.py`（纯标准库，注册后
  `check_call` 通过、快照未过期、重复注册不抛错）。
- D 明确不把 WebVoyager 73.5% 写进注册表（厂商自述，不可对外引用）。
- 弹窗增强（Noah 想法里的“优美弹窗提示是否采用”）**已交付**：`webui/src/composables/useComputerUseLocalModel.ts`（环境检测三档 + 启用流程，523 行）与 `webui/src/components/marguerite/FaraLocalModelPrompt.vue`（242 行，三选一：采用本地模型 / 继续用云端模型 / 不再提示；偏好存 `marguerite.computer-use.fara-prompt.v1`；文案写清本地推理不消耗积分、实验性须沙箱、关键点仍需人工确认，不引用任何基准分数）；激活清单 `webui/src/composables/computerUseSkills.ts`（9 项：本地 5 项已激活，WebAppTester 与 device_control.rs 14 命令诚实标 not-wired，专用 skill pack 与大管家侧 computer-use 工具注册标 missing）；测试：Python 自检 34/34、vitest 24/24、tsc --strict 0 报错。**剩余未做的是宿主接线**：BrowserControlPanel「开始控制」入口尚未调用 `enableComputerUse()`，`onAdoptLocalModel` 回调与 `checkCommandInPath` / `checkDiskFreeGb` 尚未接 Tauri 命令或后端探测（均留了注入点，默认诚实返回未接线/未核实），见 §9。

---

## §2 GELab-Zero（阶跃星辰，GUI Agent + 部署基建 + 评测集）

### 核实摘要

- 2026-11-29 开源：4B GUI Agent + 部署基建 + AndroidDaily 评测集；许可：代码 MIT、权重 Apache 2.0、依赖的 YADB 是 LGPL v3（集成时须法务复核 YADB 的使用方式）。
- Android World 75.86 是 **Pass@3** 分数（Pass@1 仅 63.9）；**ScreenSpot-V2 90.5 查无出处，已停用**（论文实为 93.6）；“4B 多项同尺寸最优”不成立（只有 VisualWebBench 90.7 一项全表第一；AndroidDaily 端到端第一是 UI-TARS-1.5 的 56.64%，4B 是 49.06%）。以上均为仓库/论文自述，未独立核实，不可对外引用。
- Noah 的想法：内置到 App 内，让 App 在脱离桌面端的情况下也能正常运行。**按仓库现状字面意义上做不到**：仓库无 Android 客户端/APK、无端侧推理；推理与 Agent 运行时在电脑上（Python 3.12+、Ollama 或 vLLM），手机只是经 ADB 被操作的对象。唯一可行的形态是**后端服务化**。

### 集成设计（评估部分）

- 定位：**App 端 Android 真机操控能力（后端服务化形态）**。电脑跑推理
  + ADB 控手机，App 前端只发任务、看轨迹；不是字面意义上的“内置、
  脱离桌面端运行、端侧推理”——仓库无此形态，任何把面板写成“已内置、
  可离线运行”的文案都是假的，本次实现已逐处排除。有桌面端时仍以
  桌面端能力为主，不重复造两套操作链路。
- 4B 体量是关键：端侧可跑是它相对 Fara-7B 的差异化价值；但端侧
  推理的延迟、发热与电量成本须在真机上实测后才能写进承诺。
- 评测分数（Android World / ScreenSpot-V2）是实验室分数，不等于
  Marguerite 真实界面上的成功率；上线前须用 Marguerite 自己的
  App 界面做一轮实测，分数只作选型参考。
- 部署基建与 AndroidDaily 评测集一并评估：部署基建决定 App 内
  置成本，评测集决定以后回归测试能不能复用——这两项的价值不亚于
  模型本身。

### 实施细节（实施员 E 已交付，见 staging 内 E 的文件）

- 后端骨架包 `workbench/backend/marguerite_workbench/gelab/`（`__init__`、
  `config.py`、`mcp.py`、`router.py`、`service.py`、`tasks.py`、
  `selfcheck.py`，测试 `tests/test_gelab.py`）：App 端 GELab-Zero 骨架。
- 挂接（最小改动，见 `workbench/api-patch-gelab.md`）：
  `workbench/backend/marguerite_workbench/api.py` +2 行
  （`include_router(gelab_router)`）；新增端点
  `GET /api/gelab/status`（三档状态探测 not_configured / unreachable /
  ready）、`POST /api/gelab/tasks`（任务提交骨架：未就绪 →
  not_connected；就绪 → queued 占位，未执行）、`GET /api/gelab/tasks`
  （内存队列占位列表，进程重启即丢）、`GET /api/gelab/mcp`
  （GUI-MCP 客户端配置状态，不发 MCP 请求）、`GET /api/gelab/model`
  （模型卡片，已核实事实）。
- 前端：`workbench/frontend/src/api/gelab.ts`（新建，三个调用
  `getGelabStatus` / `submitGelabTask` / `getGelabMcp`，与 client.ts
  同一套 `API_BASE` 约定；合入仓库时把方法搬进 `api` 对象、类型搬进
  `types/contract.ts`）；`workbench/frontend/src/registry.ts`（完整新
  版本 84 → 87 行：PanelId 加 `'gelab'`，PANELS 加一条
  “Android 操控 · GELab-Zero · 真机操控（骨架）”，`panelRegistry` 加
  `gelab: GelabPanel`，图标复用现成 `'cpu'`）。
- 状态诚实：未就绪时端点返回 not_connected，不伪造执行；任务提交
  就绪后也只是 queued 占位，未执行。

---

## §3 strix——接（已落地）

### 核实

- Apache-2.0，78,331★（2026-11-30 当日仓库页读数），极度活跃。
- 容器内跑 AI 渗透测试代理：Python CLI + Docker 沙箱，首次运行拉
  约 2GB 镜像，需 LLM API key；每次扫描烧模型 token 较多。
- 只能测自己拥有或获授权的系统（合规红线，与许可无关）。

### 结论：接

Apache-2.0 允许商用、修改与分发；Marguerite 只调其 CLI、不复制
其代码，许可上干净。价值明确：给安全守护（agent-security）一个
可执行的渗透测试手段，补上“只检测与建议”之外的验证能力。

### 集成方式（已实现）

- 新文件 `server/app/guardian/tools_strix.py`：
  - `build_strix_command` 只构造命令参数列表（Docker 沙箱形态默认
    目标只读挂载 `:ro`，或本地 CLI 形态），**绝不执行**；
  - `validate_target` 范围守卫：授权清单（Noah 填的路径 / 主机
    白名单）默认空 = 全部拒绝；外部 URL、带 scheme 的目标、未在
    清单内的路径与主机一律拒绝；
  - `request_scan` 三态诚实返回：`not_configured` / `rejected` /
    `ready_to_execute`（命令已构造，待 Noah 批后在受控环境手动执行）；
  - `parse_scan_output` 只摘录、不下“通过/安全”结论，空输出标
    `empty` 不编造“0 漏洞”；
  - `estimate_token_cost_note` 不编数字，只给成本口径（跑之前任务单
    写明模型与预算上限，跑完按实际用量记账）；
  - `strix_tool_record` 返回 tools.py 注册用的 ToolRecord：风险等级
    DESTRUCTIVE、姿态 IN_THE_LOOP、仅允许调用者 agent-security。
- 修改 `server/app/guardian/agents.py`（完整新版本在 staging）：
  agent-security 的 tools 增加 `strix-pentest`；tools_excluded 增加
  “未授权目标扫描”。其余 8 个子智能体一字未动（自检逐项对照）。
- API key 只存引用（环境变量名 / 密钥台账键），绝不写明文。

### 待做

- Noah 填授权清单（路径 / 主机白名单）并钉死 Docker 镜像名与模型
  （模块内 `STRIX_DOCKER_IMAGE` 目前是占位名，部署前按上游文档核对）。
- 在服务器上跑一次真实扫描演练（须 Noah 批），核对命令形态与输出解析。

---

## §4 Skyvern——有条件接（外部服务形态）

### 核实

- AGPL-3.0，23,565★（2026-11-30 当日仓库页读数），Python。
- 视觉模型 + 浏览器自动化：Playwright 兼容 SDK，`page.act /
  .extract / .validate`；支持接管本地 Chrome（CDP）、可接 MCP。
- 反 bot 能力只在云端版，开源自部署版没有。
- 默认开启 telemetry（匿名使用统计上报），须显式关闭，与本地优先冲突。

### 结论：有条件接

条件三条，缺一不可：① 独立部署 Skyvern Server，只调 HTTP API，
不复制、不内置；② 部署时显式关闭 telemetry 并留档；
③ 法务确认 AGPL 调用形态。反 bot 不作任何承诺（自部署版没有）。

### 集成方式（骨架已实现，默认未接通）

- 新文件 `server/app/guardian/tools_skyvern.py`：HTTP 客户端骨架，
  `build_act_request` / `build_extract_request` / `build_validate_request`
  只构造请求（方法 / URL / 请求头 / 请求体），绝不发送；
  `status()` 默认 `not_connected`；telemetry 未确认关闭时
  `check_ready()` 直接挡住接通；api-key 只存引用。
- **不改 agents.py**：待外部服务接通、telemetry 关闭确认、法务确认
  后，再把工具挂进子智能体 allow-list（候选：agent-daily-ops /
  agent-media-ops 的浏览器操作类任务，须另行评估）。
- 使用边界：只操作 Noah 自己的任务页面；不接管他人账号、不绕过
  登录态、不抽他人账号内数据、不绕过付费墙。

### 待做

- 部署 Skyvern Server + 关闭 telemetry + 法务确认 + 探测演练后挂接。

---

## §5 TrendRadar——有条件接（外部服务形态）

### 核实

- GPL-3.0，63,969★（2026-11-30 当日仓库页读数），高度活跃。
- 聚合 35+ 平台热点 + RSS + 关键词过滤 + MCP Server；推送支持微信 /
  飞书 / 钉钉 / Telegram / 邮件等。
- 数据源依赖第三方 newsnow 项目 API（newsnow 中断则对应平台热点断供）。
- 工具数量口径须诚实说明：任务核实口径称 MCP Server 有“13 种 AI 对话
  分析工具”；但第三方 MCP 目录 Glama 在 2026-09-29 的实测计分为
  **27 个工具**（检索 / 分析 / 通知 / 配置 / 存储 / 文章阅读多组）。
  两者差的是统计口径（分析类子集 vs 全部工具）。本骨架的
  `ANALYSIS_TOOLS` 是 13 个分析检索类工具（名字取自 Glama 公开清单），
  其中 `search_rss` 因与 `search_news` 功能重叠未列入；
  权威清单以接通时 MCP `tools/list` 的实际返回为准。

### 结论：有条件接

条件：① 独立部署 TrendRadar MCP Server，只调 MCP，不复制、不内置；
② 法务确认 GPL 调用形态；③ 数据源健康监测就绪。先行开放只读分析
工具；写操作（触发爬取、发推送、生成报告、远端同步）默认不开放。

### 集成方式（骨架已实现，默认未接通）

- 新文件 `server/app/guardian/tools_trendradar.py`：MCP 客户端配置骨架，
  `build_mcp_call` 只构造 `tools/call` 请求，绝不发送；
  `ANALYSIS_TOOLS` 13 个只读分析工具放行构造，`WRITE_TOOLS`
  （trigger_crawl、send_notification、generate_summary_report、
  sync_from_remote、resolve_date_range）与清单外工具一律拒绝；
  `build_query` 供舆情监督查品牌词 / 风险词热点（天数限 1–30）；
  `status()` 默认 `not_connected`，并随状态返回 newsnow 上游风险提示。
- **不改 agents.py**：待接通 + 法务确认 + 数据源监测就绪后，再把
  只读分析工具挂进 agent-opinion（舆情监督）的 allow-list。
- 推送渠道走 TrendRadar 自身配置，不经 Marguerite 代发；Marguerite
  只读分析结果。

### 待做

- 部署 MCP Server + 法务确认 + `tools/list` 实测复核 13 个工具清单
  + newsnow 健康监测 + 挂接 agent-opinion。

---

## §6 BettaFish 微舆——不接代码，只借鉴范式

### 核实

- GPL-2.0，42,810★（2026-11-30 当日仓库页读数）。
- 多 Agent 舆情分析：Query / Media / Insight / Report 四 Agent +
  论坛辩论式协作 + 结构化报告。
- 核心是主动爬取社媒：合规与平台 ToS 风险高。
- 2026 年 10 月后无新 commit，维护放缓。

### 结论：不接代码，只借鉴范式

三条理由各是否决项：① GPL-2.0 copyleft，不可随闭源发行；
② 主动爬取社媒与 Marguerite“只走官方 / 合规渠道”的舆情口径冲突
（agent-opinion 的设计是固定关键词 + 七个监测渠道 + Google Alerts
兜底，只监测、不定性、不回应）；③ 维护放缓，接进来等于接一个
没人修的上游。

### 借鉴什么（设计，不写代码）

- 可学的范式：**多 Agent 分工 + 辩论式协作 + 结构化报告**——Query
  （提什么问题）、Media（收什么材料）、Insight（提炼什么判断）、
  Report（写成什么报告）四角色分工，以及“先各自分析、再辩论
  对齐、最后出结构化报告”的流程。这个范式可以落到 agent-opinion
  的工作流里（采集 → 处理 → 决策 → 执行四段管线内增加一轮
  “多视角交叉复核”），不用 BettaFish 一行代码。
- 不学的东西：爬虫实现（数据源走官方 / 合规渠道）、论坛辩论的
  具体提示词与代码结构（按 Marguerite 自己的管控口径重写）。
- 若将来舆情量大到需要自动化分析，优先评估合规数据源 + 自研
  分析流程，而不是回头接 BettaFish。

---

## §7 adk-go——不接 Go 运行时，ADK 思想参考 Python 版

### 核实

- Apache-2.0，9,030★（2026-11-30 当日仓库页读数）。Go 版 ADK：
  构建 / 评估 / 部署 agent 服务，模型无关、部署无关，A2A 协议。
- 大管家是 **Python 标准库运行时**（`server/app/guardian/` 全部是
  Python 纯标准库模块：contract、registry、adapters、fallback、
  probe、memory、tools、audit、review、orchestrator、agents、douyin）。
- ADK 另有 Python 版（google/adk-python，约 20,900★）。

### 结论：不接 Go 运行时

语言不匹配是决定性理由：为一个 Go 版 ADK 在 Python 运行时里另起
Go 服务，等于多维护一套运行时、部署与监控，只为用一套本就有
Python 版的思想。Apache-2.0 本身不是障碍——障碍是语言与运维成本。

### 参考什么（设计，不写代码）

- ADK 思想值得参考的部分：agent 的构建 / 评估 / 部署三分法、
  模型无关与部署无关的抽象、A2A 协议的跨 agent 协作形态。
  这些思想对照大管家现有结构看：tools.py 的注册表 ≈ ADK 的
  工具注册思想；agents.py 的 9 子智能体定义 ≈ ADK 的 agent 定义；
  orchestrator 的任务单与审批分级 ≈ ADK 的部署与管控思想。
  参考时只取思想、不引代码、不加依赖。
- 要 ADK 思想应优先看 **google/adk-python**（Python 版），而不是
  在 Python 运行时里接 Go 版；Python 版的评估是后续可选工作，
  本次不展开。

---

## §8 许可总纠正：Noah 说法之误与星数过时表

### 纠正 1：Noah“上面模型都是 Apache 2.0 或 MIT”的说法是错的

5 项中只有 **2 项 Apache-2.0**（adk-go、strix），**没有 1 项是 MIT**；
其余 3 项全是 copyleft：TrendRadar GPL-3.0、Skyvern AGPL-3.0、
BettaFish GPL-2.0。**copyleft 代码不能改后随 Marguerite 闭源发行**，
合规路径只能是独立服务 + API/MCP 调用，或商业授权，须法务确认。

（Fara-7B 是 MIT：代码仓 LICENSE 已亲读全文，权重 MIT 见于博客 +
HF 元数据 + 模型卡，但权重仓内无独立 LICENSE 文件，商用前留档确认。
GELab-Zero 的许可已按 E 的交付核实：代码 MIT、权重 Apache 2.0、
依赖的 YADB 是 LGPL v3——集成时须法务复核 YADB 的使用方式，不可
当作 MIT/Apache 无条件使用。）

### 纠正 2：Noah 给的 4 个星数全部过时偏低

星数均为 2026-11-30 当日仓库页读数（实施员 F 核实）：

| 项目 | Noah 给的星数 | 2026-11-30 当日读数 | 许可（当日核实） |
|------|--------------|-------------------|----------------|
| google/adk-go | —（未给） | 9,030★ | Apache-2.0 |
| TrendRadar | 32.7k★ | 63,969★ | GPL-3.0 |
| Skyvern | 19.1k★ | 23,565★ | AGPL-3.0 |
| BettaFish 微舆 | 29.9k★ | 42,810★ | GPL-2.0 |
| strix | 14.6k★ | 78,331★ | Apache-2.0 |

Noah 给的 4 个星数全部偏低，其中 strix 相差 5 倍以上（14.6k → 78.3k）。
星数只反映热度，不反映许可与合规；选型时许可优先于星数。

### 许可合规总表（五项开源）

| 项目 | 许可 | 能否随 Marguerite 闭源发行 | 合规形态 |
|------|------|--------------------------|---------|
| adk-go | Apache-2.0 | 可以（须保留声明） | 本次不接（语言不匹配） |
| strix | Apache-2.0 | 可以（须保留声明；本模块只调 CLI） | 已接：CLI 包装 |
| TrendRadar | GPL-3.0 | **不可以** | 独立服务 + MCP 调用，或商业授权 |
| Skyvern | AGPL-3.0 | **不可以** | 独立服务 + API 调用，或商业授权 |
| BettaFish | GPL-2.0 | **不可以** | 不接代码，只借鉴范式 |

---

## §9 诚实边界与遗留

### 诚实边界（本次交付的硬性事实）

- strix 除外，Skyvern 与 TrendRadar 在 staging 里默认全部是
  `not_connected`：没有真实服务地址、没有真实凭证、没有发过一次
  真实请求。任何界面都应直接展示模块 `status()` 的返回，不另编状态。
- 本次交付的三个新模块与 agents.py 改动**只构造、不执行**：
  strix 只构造命令、Skyvern / TrendRadar 只构造请求；执行须 Noah
  批后由监督者或调用方在受控环境另行做。
- Fara-7B（§1）与 GELab-Zero（§2）的实施细节已按 D/E 的最终交付写进
  本文档（总协调员已复核：弹窗、激活清单、GELab 骨架均已交付）；
  剩余未做的是宿主接线与后续验证，见遗留第 1 项。
- TrendRadar 的“13 个工具”与 Glama 实测 27 个工具的口径差已在 §5
  写明；权威清单以接通时 `tools/list` 实测为准。
- `STRIX_DOCKER_IMAGE` 在模块内是占位名，部署前须按上游文档核对
  真实镜像名；strix 首次运行拉约 2GB 镜像，离线环境跑不起来。
- 星数与许可是 2026-11-30 当日读数与核实结论；上游随时会变，
  推送前总协调员可复核一次。

### 遗留（待 Noah / 总协调员 / 后续任务）

1. Fara-7B 弹窗已交付（见 §1），剩余是**宿主接线**：BrowserControlPanel
   「开始控制」入口尚未调用 `enableComputerUse()`；`onAdoptLocalModel`
   回调、`checkCommandInPath` / `checkDiskFreeGb` 尚未接 Tauri 命令或后端
   探测；专用 computer-use skill pack 与大管家侧 computer-use 工具注册
   仍缺失——以上须后续任务补。
2. 法务确认：TrendRadar（GPL-3.0）、Skyvern（AGPL-3.0）的
   “独立服务 + 调用”形态，以及 BettaFish 范式借鉴的边界。
3. Noah 填 strix 授权清单（路径 / 主机白名单）+ 钉死 Docker 镜像名
   与扫描模型 + 一次真实扫描演练（须 Noah 批）。
4. Skyvern Server 部署 + telemetry 显式关闭确认 + 探测演练后挂接。
5. TrendRadar MCP Server 部署 + `tools/list` 实测复核 + newsnow
   健康监测 + 挂接 agent-opinion。
6. BettaFish 多 Agent 范式落到 agent-opinion 工作流（后续设计任务）。
7. ADK Python 版（google/adk-python）是否参考，是后续可选评估。
8. 本次全部文件只在 staging，未推送；推送由总协调员统一做。
9. 未在服务器上跑过、未在真机浏览器看过：仓库级 typecheck /
   py_compile 以外（本机 py_compile 与自检已过）的验证待 Windows
   本机与服务器环境。

### 本次交付文件清单（staging 内，按仓库相对路径镜像）

| 文件 | 性质 | 行数 |
|------|------|------|
| `server/app/guardian/tools_strix.py` | 新建 | 239 行 |
| `server/app/guardian/tools_skyvern.py` | 新建 | 149 行 |
| `server/app/guardian/tools_trendradar.py` | 新建 | 168 行 |
| `server/app/guardian/agents.py` | 修改（完整新版本） | 193 行 |
| `server/app/guardian/tools.py` | 未改动引用副本（与桥上 blob SHA 一致，供自检独立运行） | 236 行 |
| `server/app/guardian/selfcheck_opensource.py` | 新建（自检） | 220 行 |
| `docs/design/new-models-opensource-2026-11-30.md` | 新建（本文档） | 412 行 |

注：同一 staging 目录内还有实施员 D 的 Fara-7B 文件（`contract.py`、
`registry.py`、`fara_7b_selfcheck.py`、`CHANGES-fara-7b.md`、
`webui/src/composables/computerUseSkills.ts`、`useComputerUseLocalModel.ts`、
`useComputerUseLocalModel.test.ts`、`webui/src/components/marguerite/
FaraLocalModelPrompt.vue`）与实施员 E 的 GELab-Zero 文件
（`workbench/backend/marguerite_workbench/gelab/` 包 7 文件 +
`tests/test_gelab.py`、`workbench/frontend/src/features/GelabPanel.tsx`、
`gelabStatus.ts`、`GelabPanel.test.tsx`、`workbench/frontend/src/api/
gelab.ts`、`workbench/frontend/src/registry.ts`）；本文档 §1/§2 引用了
它们，总协调员已逐项复核并随本文档一起推送。`CHANGES-fara-7b.md`
与 `workbench/api-patch-gelab.md` 是合入工作笔记，不随本次推送。

自检：`python3 server/app/guardian/selfcheck_opensource.py` ——
44/44 通过（strix 15、Skyvern 6、TrendRadar 9、agents + 注册表 14）。
