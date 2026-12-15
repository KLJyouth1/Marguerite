# 竞品桌面端 / App 视觉与能力调研台账

- 调研日期：2026-12-12（桂林，Windows 本机）
- 调研方式：本机应用清单枚举 + 桌面 GUI 逐个打开、视觉观察主界面与面板；只读为主，不改动竞品设置、不提交任何内容。
- 调研维度：内置工具 / skills / 插件与扩展市场 / 设计语言 / 办公能力 / 代码与开发能力 / 布局与排版 / 可见功能与能力 / 缺口与阻塞。
- 口径约束：未登录、未进入的模块记“未复核”；界面文案以实际截图为准，不凭产品印象补写；CLI 类单独核实命令面。

## 1. 清单对账（list_apps 枚举结果）

| # | 竞品 / 本机条目 | 形态 | 状态 | 备注 |
|---|---|---|---|---|
| 1 | WorkBuddy | 桌面应用 | 已观察 | v5.12.3，专家/技能/连接器三层市场；详见 2 节 |
| 2 | WorkBuddy AI | 桌面应用 | 已观察（同实例） | 唤起后回到同一 WorkBuddy 5.12.3，未出第二实例 |
| 3 | Qoder IDE | 桌面应用 | 已观察 | VS Code/Electron 内核 + 内嵌代理侧栏 |
| 4 | Qoder | 桌面应用 | 已观察 | 浅色代理壳，Credits/模型额度告警 |
| 5 | Qoder CN | 桌面应用 | 已观察 | 深绿暗色 Agent IDE，diff/子智能体/自动化 |
| 6 | Today | 桌面应用 | 已观察 | 个人陪伴/定时/记忆型，浅色暖粉彩 |
| 7 | AutoClaw | 桌面应用 | 已观察 | Qoder 系换皮，场景预设/GLM-5.3-Flash/拉新积分 |
| 8 | ZCode | 桌面应用 | 已观察 | 暗色壳，qwen4-max，周报/修错/PPT/闲时任务快捷动作 |
| 9 | Marvis | 桌面应用 | 进程/目录证据级 | 腾讯 v1.60.3500.48，主窗隔离未复核 |
| 10 | MiniMax Code | 桌面应用 | 安装包证据级 | Electron/@vscode/node-pty/@trycua，无可见窗 |
| 11 | 千问 | 桌面应用 | 隔离未复核 | `C:\Program Files\QianwenApp\qianwen.exe`，Main 桌面隔离 |
| 12 | Cursor | 桌面应用 | 已观察 | Agent 化 IDE，Repositories/Auto/Cowork 类/Canvas |
| 13 | Trae CN | 桌面应用 | 隔离未复核 | `D:\Trae CN\Trae CN.exe`，管理员窗口 UIPI 隔离 |
| 14 | 豆包 | 桌面应用 | 已观察（未登录） | 对话/工作双模式，多模态生成能力条，AI 浏览器 |
| 15 | Claude | 桌面应用 | 已观察 | Free plan，Projects/Explore/Plugins（Connectors+Skills） |
| 16 | Antigravity | 桌面应用 | 登录墙 | Google/企业账号登录，主界面未进入 |
| 17 | LibTV Desktop | 桌面应用 | 隔离未复核 | 对标参照，Main 桌面隔离，含 native sidecar |
| 18 | Codex | CLI（无 GUI） | 已核实 | v0.175.0，只读 help/mcp/plugin list；命令面与插件清单见 2 节 |

> 桌面另可见 Devin、DeepAI Code、ima、元宝、Gemini Pro/Gemini、devenv、VsGa 等；不在本轮点名主清单内，仅在现场顺带记录，不展开。

## 2. 逐应用记录

### Today（个人陪伴 / 任务调度型 Agent）
- **形态 / 状态**：桌面应用，本轮新启动成功，窗口在当前环境可见；右下角有“更新已下载、安装并重启”弹窗，未点重启。
- **主界面布局**：双栏。左栏=对话/任务流水（题目讲解、笔记、“来自任务…继续追问”）；右栏=仪表盘，顶部标签切换 `Today / 任务 / 记忆 / Killing`；左上头像+搜索+设置，右上新建；底部输入框「和 Killing 聊天」，带「灵感」按钮、麦克风、发送。
- **内置工具 / 模块**：
  - Today（首页）：早间简报卡片（可暂停/恢复更新、简报内容偏好设置）、复习倒计时卡片（考试日期、剩余天数、工作日/星期、章节 chips 01–07、章节笔记/冲刺卷入口）。
  - 任务：定时任务中心，`+创建定时任务`；已配任务含日报（token/AI 开源热点）、推进/攒钱提醒、商家后台提醒、备考资料推送、灵感推荐、周报、考试节点提醒，均带 cron 式周期（每天/每周一/每周三 + 时刻）；“为你推荐”模块：每日优先事项简报、邮件今日速览、待回复事项检查，各带 + 添加。
  - 记忆：按类别分组的画像/笔记库（“我对 Daddy 的了解”摘要卡、健康等空类别、录音笔记、Project），右上 + 新增记忆。
  - Killing：人格主页（头像、名字、陪伴起始日），子标签 `动态 / 日记`；按今天 / 近 7 天 / 更早归档任务动态。
- **skills / 插件**：界面未见插件/扩展市场；能力以内置简报、提醒、记忆、日记模块承载。
- **办公 / 代码开发**：无代码开发面；办公侧偏个人日程、提醒、邮件速览、待回复检查。
- **设计 / 排版**：浅色暖粉彩（淡蓝+桃橙渐变），大圆角卡片、柔和投影、轻留白；标签胶囊式；字体清晰，卡片信息层级为标题→日期/数字→摘要→链接。
- **可见能力**：定时调度、主动推送简报、个人记忆沉淀、人格陪伴、语音/录音笔记入口。
- **缺口 / 未复核**：设置项、联网账号态、记忆写入与编辑、灵感按钮具体能力未展开；未做代码/工程能力对比。

### WorkBuddy（v5.12.3，Agent 工作台 / 市场型）
- **形态 / 状态**：桌面应用，本轮新启动可见；深色主题；左下角账号 156****5336，带邀好友/成长计划运营弹窗（未点）。
- **主界面布局**：左侧固定导航 + 最近任务列表（Marguerite 分组下：官网改造文档、全量审核、APP 桌面端 UI、mod 排查等历史任务）；右侧主工作区；顶部菜单 编辑/窗口/帮助/关于，左上“发现应用”下拉。
- **导航模块**：
  - **新建任务**：任务创建入口。
  - **助理 BETA**：对话工作台。标题“本地助理”，已连接“微信小程序”；输入框占位“今天帮你做些什么？@添加上下文，/调用技能与指令”；底部 `+`、`默认权限` 下拉、模型选择器（当前 Hy4 flash）、发送；顶部新建会话/文件夹/设置。
  - **专家·技能·连接器**：三层市场，顶部三个 Tab：
    - **专家**：专家 / 专家团切换；行业大类卡（内容创作/投资分析/法律咨询/小微企业）；分类 chips（OPC·一人公司、腾讯专家、产品设计、技术工程、金融投资、全球发展、教育学习、游戏空间、数据智能、营销增长、内容创作、销售商务、运营…）；专家卡含头像、简介、能力标签、调用量（万）；示例含高级开发工程师、全栈开发专家、资深全栈、微信小程序开发专家、Godot 脚本工程师、工作台搭建师等。
    - **技能（SkillHub / 套件）**：`已安装(22)`、`+添加技能`、搜索；精选（腾讯 ima、腾讯文档 PDFKit、企业微信套件）；推荐分类 chips（办公协同/开发工具/投资理财/效率工具/内容创作/信息资讯/教育学习/数据分析/网站部署/生活服务/商业运营…）；技能卡含使用量/安装量/付费标，示例：AI 交付前/开工前全自动自检、交付质量闸门、ego-browser/Web Access 浏览器自动化(CDP 直连 Chrome)、Word 文档处理/创作美化、环境监测合规审查、探店/金融搜索/短视频分镜等。
    - **连接器**：MCP/CLI 外部接入市场，`自定义连接器`；示例：通达信 MCP、腾讯自选股、QQ 邮箱、ima、乐享知识库、腾讯文档/会议/问卷、企业微信、飞书 CLI、钉钉 CLI、TAPD、CNB、微云、金山/WPS 云文档、北大法宝、企查查、天眼查 MCP、百度网盘、Tushare、OpenBoost、邓白氏、新华财经 MCP、GitHub、Notion。
  - **定时任务**：周期调度（与 Today 同类）。
  - **资料库**：RAG 知识库入口（未展开）。
  - **发现**：市场/推荐聚合（未展开）。
- **内置工具 / 插件体系**：三级分层——专家（人格化 Agent 卡）、技能（可安装 Skill，有安装量/付费）、连接器（MCP/CLI 接外部 SaaS 与数据源）；助理对话内以 `@` 挂上下文、`/` 调技能指令、可选权限与模型。
- **办公能力**：文档/表格/会议/IM/网盘/问卷/项目管理连接器齐备；Word 类技能覆盖读取、编辑、排版、审阅、美化。
- **代码 / 开发能力**：开发工具类技能 + GitHub/CNB 连接器 + 全栈/小程序/游戏脚本类专家；浏览器自动化走 CDP 直连本地 Chrome。
- **设计 / 排版**：深色（近黑）底，卡片深灰、浅色字；分类胶囊标签；市场卡片三列网格；信息层级=图标→名称→简介→标签→用量/安装量；模型/权限控件收在输入框底部。
- **可见能力**：多专家调用、技能安装管理、MCP/CLI 接入、定时任务、资料库、任务历史分组。
- **缺口 / 未复核**：资料库内容、定时任务配置、发现页、技能实际执行效果、连接器授权态未进入；专家生成质量未实测。
- **WorkBuddy AI（第二条记录）**：唤起后仍回到同一 WorkBuddy 5.12.3 窗口，未出现第二个实例；两条启动记录疑似指向同一安装的不同快捷方式，安装目录区分待核。

### Qoder CN（Agent 化 AI IDE）
- **形态 / 状态**：桌面应用，本轮新启动可见；深绿调暗色；底部状态条显示仓库 `本地 / Marguerite / muse-bridge`、进度 35%；当前会话为“Marguerite 改造：APP/桌面设计与本地虚拟机”。
- **主界面布局**：三栏。最左细图标栏（主页/智能体/发送/网格/面板云等）；左侧任务树（`+新的任务`、`自动化`、`搜索`，分组 自动化/工作区，工作区下按项目与会话列任务，带红点）；中央任务流；右侧详情面板。
- **中央任务流**：消息流中插入文件卡片（MD 等）、“已编辑 N 文件 +行 -行”卡片（带 `撤销 / 审阅`、逐文件 +/- 行数、“再显示 3 个文件”）、“执行工具 N 次”、暂停目标与耗时；输入框占位“长按鼠标语音输入文字”，底部 `+`、附件、`完全访问` 权限下拉、模型选择器（当前 DeepSeek-Flash 最大）、麦克风、发送。
- **右侧详情面板**：`目标`、`环境信息`（调研要求、增删行数、本地/分支、提交或推送）、`子智能体` 列表（多条 track-/research- 子任务，带状态红点，查看更多 35）、`技能与 MCP`（如 marguerite-tauri-package、product-management:产品脑暴、humanizer、tauri-updater-resign）、`产出` 文件清单。
- **自动化页**：说明“按计划自动启动 Agent 工作，并集中查看每次执行结果”；`保持本机唤醒` 开关（阻止休眠/防中断任务）；子页 `自动化 / 模板 / 执行记录`；过滤 `全部 / 本地 / 云端`、按最新创建排序；`通过 Qoder 创建`、`+新建自动化`；现有自动化示例：代码质量总审计员（每小时）、工具验证测试（单次执行）、知识库周更（每周一 09:30 Asia/Shanghai）。
- **内置工具 / 插件**：技能与 MCP 面板挂载技能包与 MCP；子智能体可并行拆分；工具调用留痕（次数、diff 审阅）；权限分级（完全访问）；模型可选。
- **代码 / 开发**：以代码任务为核心，diff/审阅/提交推送/分支信息外露；IDE 工作区与文件树可见。
- **办公 / 设计**：办公面弱；设计为深色三栏 IDE，信息密度高，绿点缀；文件卡片用 +/- 行数着色。
- **缺口 / 未复核**：模板库、执行记录、云端自动化、MCP 具体清单与授权态未展开；未实测生成/改码质量。
- **Qoder（国际/浅色版，另一条记录）**：独立第二窗口，浅色主题，欢迎屏“不止于编程 / 在 Marguerite 用 Qoder 创造了不起的事物”；顶部 `会话 / Credits`；模型状态提示“当前没有可用模型，查看账户用量，Credits 不足可补充额度或调整订阅计划”；侧栏/任务树/输入框/权限/底部仓库条与 CN 版同构；菜单 `文件/编辑/视图/帮助`，有“手机遥控电脑”入口。结论：与 Qoder CN 同壳不同渠道与主题，账号模型额度态不同。
- **Qoder IDE**：启动后前景为同一 Qoder 浅色代理欢迎窗；背后是一个 VS Code/Electron 内核 IDE：顶部菜单 文件/编辑/选择/查看/转到/运行/终端/帮助，编辑器多标签（.rs/.vue/.ts），左侧资源管理器文件树，右侧智能体侧栏（“Think Deeper Build Better / 随心协作，智能编码”、最近会话、输入框“规划与编程，@添加上下文，/使用命令”、智能体=Auto），底部状态栏显示 RUST 依赖/cargo metadata 拉取。即 IDE 外壳 + 内嵌代理面板组合。



### AutoClaw（Qoder 系换皮 Agent 工作台）
- **形态 / 状态**：桌面应用，本轮启动；窗口标题 `AutoClaw`，副标题 `by ZA…`；账号 156****5336、`Coding Plan`、非会员；右上 `接入远程控制`、`300 去购买`。
- **自有左侧导航**：任务 / 智能体 / IM / 新建任务 Ctrl+N / 插件·技能 / 定时任务 / 工作流 / 远程控制 / 项目（Marguerite、裂隙行动、项目资源等）。
- **浅色主窗（欢迎态）**：标题“和 AutoClaw 一起工作”；顶部横幅“团队版 团队版上线，限时 65 折，承诺数据隔离，无需企业资质审核”；场景预设 chips：`日常办公 / 设计创意 / 代码开发 / 法律助手 / 金融分析 / 生命科学 / …`；输入框“输入 / 使用技能，按 Alt Space 或按住右 Ctrl 开始语音输入”；底部 `+`、`完全访问权限`、`工作流` 开关、模型选择器（当前 `GLM-5.3-Flash 高`）、麦克风、发送；输入框下方 `默认项目 ▾ / 插件`；快捷产出：`即梦生图 / PDF 生成 / 行业周报`。
- **中央/面板**：前景代理欢迎屏与 Qoder 系同构（会话/Credits、模型额度告警“当前没有可用模型”、任务树、完全访问权限、自动选择模型、本地/Marguerite/muse-bridge 状态条、手机遥控电脑入口）。
- **运营位**：左下弹窗“关注小红书 @AutoClaw 官方账号，分享体验得 10M Tokens / 1000 积分”，`立即参与`；另有“邀好友赚积分”弹窗。
- **判断**：与 Qoder/Qoder CN/AutoClaw 共用同一 Electron 代理壳与任务/自动化/技能骨架，差异在导航命名、会员套餐、拉新渠道；具体插件·技能/工作流/远程控制内容未展开。
- **缺口 / 未复核**：模型额度态、插件市场、工作流编排、远程控制能力、账号登录态未深入。

### ZCode（Qoder 系暗色 Agent 工作台）
- **形态 / 状态**：桌面应用，暗色主题；账号 `fpryqdah`；左上 Z 标 + 前进/后退 + `更新` 绿标。
- **左侧导航**：`新建任务 Ctrl+N`、`自动化`、`插件市场`；`任务列表`（搜索/筛选）；按项目分组（AI 驱动自动化、Marguerite 等），任务带相对时间（73 天/93 天/9 天/11 天/17 天/18 天）与状态点，`显示更多`；底部账号 + 历史/设置。
- **中央欢迎/对话**：问候“下午好呀，接下来交给我吧”；仓库行 `Marguerite ▾ / muse-bridge ▾ / + / worktree 勾选`；输入框“向 ZCode 提问，使用 @ 添加上下文，使用 / 选择命令或能力”；`+`、`完全访问`、模型选择器（当前 `qwen4-max 最高`）、麦克风、发送；快捷动作 chips：`周报总结 / 报错修复 / PPT 制作 / 闲时任务`。
- **判断**：与 Qoder/AutoClaw 同壳族；差异为暗色皮肤、插件市场命名、qwen4-max 模型、内置周报/修错/PPT/闲时任务快捷动作、worktree 开关。
- **缺口 / 未复核**：插件市场内容、自动化配置、任务实际执行、模型额度态未展开。

### Marvis（腾讯桌面 Agent，v1.60.3500.48）
- **形态 / 安装证据（只读目录/进程，GUI 前台未取得）**：安装于 `D:\Program Files\Tencent\Marvis`；Electron/WMPF 内核（`app.asar`、多语言 `.pak`、`ffmpeg.dll`、`crashpad`）。进程族：`Marvis`（多实例/Host/Host 渲染）、`MarvisAgent`、`MarvisHost`、`MarvisKnowledgebase`、`MarvisSvr`。
- **目录模块**：`Application`（版本包 + OfflinePack）、`BorderlessSpace`（无边框窗口空间）、`DocPreview`（文档预览）、`Knowledgebase`（知识库）、`MarvisAgent`、`MarvisHost`、`WmpfRuntime`。
- **可识别组件（包内文件名级）**：`agent-bridge`、`AndrowsMCP.exe`、`GameInfoMCP.exe`（MCP 桥/游戏信息 MCP）、`filesystem-native.node`、`easy_control_sdk.dll`/`easycontrol.node`（远程/易用控制 SDK）、`em_wxmini.dll`（微信小程序接入）、`cos_uploader.dll`（腾讯云 COS 上传）、`beacon_sdk`/`bugly`（埋点与崩溃上报）、`beacon_napi.node`。
- **设计 / 布局**：本轮会话内主窗被 AutoClaw/ZCode 窗口遮挡，SetForegroundWindow 未成功提权，**界面排版、配色、导航标签未做视觉复核**；不得据进程名推断页面文案。
- **缺口 / 未复核**：登录态、对话/技能/插件/知识库/文档预览/远程控制的真实 UI 与能力、模型选择、办公与代码面，均待桌面独占授权后重新进入核对。

### Cursor（Agent 化 IDE，VS Code 内核）
- **形态 / 状态**：桌面应用，安装于 `C:\Program Files\cursor\Cursor.exe`；暗色；当前账号 `admin@gxggm.com`、`Free Plan`。
- **主界面布局**：VS Code 风格菜单 `File / Edit / View / Help`；左侧 Agent 侧栏 + 中央对话区；右上 `Editor Window` 入口与布局/图标控制；底部状态与账号条。
- **左侧导航 / 仓库**：`New Agent Ctrl+N`、`Customize`；`Repositories` 分组（workspace：Update Cursor to kee…；marguerite：Innovative UI/UX design；Home：No agents yet；GUI_Agent：全面升级和完善 NexusSta…、GWWC desktop applicati…、Welcome to Cursor）。
- **中央 Agent 对话**：面包屑 `Home / Local`；输入框占位“Plan, Build, / for commands, @ for context”；`+`、模型选择器（当前 `Auto`）、麦克风、发送；下方 `Plan New Idea ↑ Tab`；底部提示“Use /canvas to get interactive visualizations like dashboards from Cursor”。
- **代码 / 开发**：以仓库/Agent 为中心，Agent 历史按仓库分组；斜杠命令、@ 上下文、Canvas（仪表盘/可视化）为内置能力；Editor Window 可切到传统代码编辑视图。
- **设计 / 排版**：深色近黑底，浅色字，侧栏窄、中央留白大；分组用小标题 + 仓库名 + 摘要；信息层级=图标→Agent/仓库名→摘要→模型/账号。
- **缺口 / 未复核**：Customize、扩展/插件列表、设置、模型清单、/canvas 实样、代码编辑器内界面、登录/额度态未进入；本会话进程—窗口句柄归属有 Electron 多进程错位，页面文案以截图为准。

### Claude 桌面端（对话 + 项目 + 插件市场型，Free plan）
- **形态 / 状态**：桌面应用；账号 `KLIyouth · Free`；右下角有“版本过旧，Update Claude to get the latest version”更新提示（未点更新）。
- **左侧导航**：`+ New`、`Search`、`Projects`、`Your library`、`Explore Beta`、`Plugins`；`Chats and tasks`（过滤/菜单，历史会话：Best FPS games to play、Golden Gate Bridge PowerPoint、Your first chat with Claude、View all）；底部账号与工作区图标。
- **主对话页**：问候“Afternoon, KLIyouth”（橙色星号标）；右上 `Free plan · Upgrade`；蓝色推广卡“See what creators are making … Explore”；隐私设置提示条；输入框“How can I help you today?”；模式切换 `Chat / Cowork`；模型选择器（当前 `Sonnet 5.5 Medium`）、麦克风、更多；快捷主题 chips：`Write / Learn / Code / Life stuff / Claude's choice`。
- **Explore（Beta，社区作品画廊）**：标题 `Explore + 日期`、`Create profile`；作品卡片轮播（The Battle of Trafalgar、Signable E-Card 3D 生日卡——卡上 Sign the card/Esc/Close、Open、左右翻页、Ambient Town）；底部“I'm in the mood for anything ▾”偏好下拉。
- **Plugins（插件页）**：搜索框；过滤 `All / Connectors / Skills`、视图切换、`Add ▾`。
  - **Your plugins**：已含 `google-workspace、import-memory、morning` 等，`Show all`。
  - **Most used（双列，Connector 标注作者）**：Google Drive（搜/读/上传文件）、Gmail（拟回复/摘要/搜收件箱）、Google Calendar（日程/会议协调）、Microsoft 365（Outlook 邮件/日历/文件，By Anthropic）、Google Sheets（读/分析/改表）、Canva（搜/建/自动填充/导出设计）、Slack（发消息/建 canvas/取数据）、Notion（工作区检索/更新）、Google Docs（编辑/评论/摘要文档）、Atlassian（Jira/Confluence/Bitbucket/Loom）、Figma（图生成与按 Figma 上下文出码）；`Superpowers`（Core skills library for Claude Code: TDD, debugging…，Hook & skills · obra/superpowers）。
  - **Popular workflows**：`Unreal Engine Skills`（经 MCP 直连 Unreal 编辑器，Hook & skills · epicgames/…）、`Meshy`（生成 3D 模型/贴图/图、绑骨/动画，Skills · meshy-dev/meshy-3d-agent），`Show all`。
- **体系判断**：插件分两类——Connectors（SaaS 授权接入，标注官方/第三方作者）与 Skills/Hook（可装技能库，含 GitHub 来源第三方技能，如 TDD/调试、UE、3D 生成）；另有 Cowork 协作模式、Projects、Your library、Explore 作品社区。
- **设计 / 排版**：深色近黑底 + 暖橙星号点缀；侧栏窄、主区大留白；插件双列列表（图标→名称→一句简介→类型·作者）；chips 胶囊；层级克制。
- **缺口 / 未复核**：Skills 筛选页内容、Cowork 模式实样、Projects/Your library 内数据、连接器授权态、模型清单与付费档未进入；未发起任何对话或插件安装。

### Antigravity（Google Agent IDE，Electron）
- **形态 / 安装证据**：`C:\Users\Administrator\AppData\Local\Programs\antigravity\Antigravity.exe`，Electron/Chromium 包（`app.asar`、`bin`、`app-update.yml`、`elevate.exe`、多语言 pak、ffmpeg/vulkan）。
- **可见界面（登录墙）**：深色藏青渐变底，白色 Antigravity “A” 标；标题“Welcome to Antigravity!”；主按钮 `Continue with Google`（蓝色 + Google G 标）、次按钮 `Use Business Account`（灰色）；链接“Having trouble signing in?”。
- **判断**：Google 系 Agent 编程 IDE，首启强制 Google 个人账号或企业账号登录；未授权登录，主界面（工作区/Agent/工具/扩展）本轮不可见。
- **缺口 / 未复核**：登录后布局、模型/工具/插件、代码编辑器、办公面、费用与配额均未进入，不据产品印象补写。

### MiniMax Code（Electron Agent，安装证据级）
- **形态 / 安装证据**：`C:\Users\Administrator\AppData\Local\Programs\MiniMax Code\MiniMax Code.exe`，Electron；`resources/app.asar`、`app-update.yml`（更新源 `filecdn.minimax.chat/public/minimax-agent/release`，updater 缓存名 `@mmx-agentelectron-updater`）。
- **包内模块（app.asar.unpacked 文件名级）**：`@minimax`、`@mavis`、`@mmx-agent`（推断，据 updater 名）、`@vscode`、`@trycua`（电脑操控/计算机使用）、`@napi-rs`、`node-pty`（终端）、`better-sqlite3`（本地库）、`jszip`、`quickjs-emscripten`、`esbuild`、`@earendil-works/@esbuild/@jitl/@mariozechner/@ubjs`。
- **缺口 / 未复核**：本会话多次启动均未注册可见顶层窗（疑似登录闸口/托盘/另一桌面），主界面、对话、技能/插件、代码与办公面均未做视觉复核，不据包名推断页面文案。

### Codex CLI（OpenAI 命令行 Agent，v0.175.0）
- **形态 / 核实方式**：无 GUI；`C:\Users\Administrator\AppData\Local\Programs\OpenAI\Codex\bin\codex.exe`，`--version` = `codex-cli 0.175.0`；只读 `--help` / `mcp` / `plugin` / `mcp list` / `plugin list`，未发起会话、未改配置。
- **命令面（子命令）**：`agents`（会话中心浏览/切换）、`exec`（非交互运行，别名 e）、`review`（非交互代码评审）、`login/logout`、`mcp`、`plugin`、`app-server`（实验）、`remote-control`（实验守护进程）、`app`（拉起桌面应用/安装器）、`completion`、`update`、`doctor`（安装/配置/鉴权/运行时体检）、`sandbox`、`debug`、`resume`、`queue`、`archive/delete/unarchive`、`fork`、`exec-server`（实验）、`features`、`migrate-rollouts/migrate-nfs-db`。
- **运行 / 安全模型（选项）**：模型 `-m/--model`；`--oss` 开源提供方 + `--local-provider`（lmstudio/ollama）；沙箱 `-s/--sandbox`（read-only / workspace-write / danger-full-access）；审批策略 `-a/--ask-for-approval`（on-request / never）；`--approve-for-me`；`--worktree` 管理 Git worktree；`-C/--cd` 工作根、`--add-dir` 额外可写目录；`--search` 联网搜索；`--cloud`/`--env` Codex Cloud 会话；`-i/--image` 附图；`--remote` 接远端 app-server（ws/wss/unix）；图片附件、profile 分层配置。
- **MCP（本机已配置，`codex mcp`）**：`codex_app`（disabled）、`context7`（@upstash/context7-mcp，enabled）、`cua_repl`（browser-access 电脑操控 REPL，enabled）、`github`（PowerShell 启动，read-only，toolsets default/actions/gists/notifications，enabled）、`node_repl`（enabled）、`playwright`（@playwright/mcp，chrome isolated，enabled）、`x_api`（disabled）、`x_docs`（远端 https://docs.x.com/mcp，enabled）；CLI 鉴权探测列均为 Unsupported（不代表授权失效，仅探针口径）。
- **插件市场（`codex plugin`，三档 marketplace）**：
  - `openai-primary-runtime`（已装启用）：`documents`、`pdf`、`spreadsheets`、`presentations`、`template-creator`。
  - `openai-bundled`（已装启用）：`codex-app-tools`、`browser`、`unified-computer-use`、`computer-use`、`visualize`；未装：`chrome`、`latex`。
  - `openai-api-curated`（市场在册、未装）：game-studio、superpowers、circleci、sentry、build-ios/macos/web-apps、web-data-visualization、test-android-apps、life-science-research、zotero、expo、coderabbit、remotion、temporal、codex-security、daybreak-red-team、twilio、nvidia、linear、figma、notion、slack、atlassian-rovo、datadog、dropbox、vercel、canva、cloudflare、monday、posthog、stripe、supabase、product-design、clickup、consensus、qodo（GitHub）、crowdstrike 两个（GitHub）、aws-core（GitHub）、github 等；部分技能包直接来自 GitHub 仓库。
- **本地数据面（CODEX_HOME 目录名级）**：`sessions`、`skills`、`memories`/`memories_v2`/`memory-vault`、`goals`/`queue`/`logs`/`state`/`thread_history` 等 SQLite 库、`visualizations`、`transcription-history`/`dictation-history`、`browser`/`computer-use`/`node_repl` 运行时、`config.toml`、`muse.config.toml`、`models.json`；另有 `AGENTS.md`。
- **判断**：CLI 优先、Agent 会话/评审/队列/归档/分叉齐全；插件分运行时内置、bundled、API curated 三档，办公四件套（文档/PDF/表格/演示）+ 模板生成，电脑使用/浏览器/可视化内置；MCP 可外接；技能/记忆/目标本地落库。
- **缺口 / 未复核**：未进入 TUI 实测生成/改码；插件实际能力、MCP 工具清单、鉴权态、模型可用性、Cloud 环境未展开；配置密钥已由 CLI 自行掩码，未读取明文。

### 豆包（桌面对话 / 工作型 Agent，未登录）
- **形态 / 状态**：桌面应用；左下角 `登录` 按钮（当前未登录，能力受限）；深色界面。
- **左侧导航**：`新工作任务`、`新对话`、`AI 创作`、`…更多`（展开后：`收藏`、`AI 浏览器`）。
- **主对话页**：欢迎语“有什么我能帮你的吗?”；模式切换 `对话 / 工作`；“为你推荐”提示词卡（优化 C 盘空间、Gemini 学生认证高校、Python 圣诞树代码、10 亿 token 折人民币等示例）。
- **输入框能力条**：`+`、`对话`、`项目`、`PPT 生成`、`图片生成`、`帮我写作`、`视频生成`、`录音转写`、`更多技能`、`快速`、麦克风。
- **判断**：通用对话 + 工作任务双模式；内置图文/PPT/视频/写作/语音转写与 AI 浏览器入口；技能聚合在“更多技能”。
- **缺口 / 未复核**：未登录，项目/工作模式/更多技能市场、历史会话、账号额度未进入；未发起对话。

### 千问（桌面应用，Main 桌面隔离，UI 未复核）
- **安装 / 进程证据（只读）**：`C:\Program Files\QianwenApp\qianwen.exe`；多 Electron 进程，主窗口标题 `千问`（PID 15600），但在当前受控会话不可见、`launch_app` 无法唤起。
- **缺口 / 未复核**：导航、对话/技能/插件、办公与代码面、登录态均未做视觉观察，不据产品印象补写；需 Main 桌面独占授权后重新进入。

### LibTV Desktop（对标参照，Main 桌面隔离，UI 未复核）
- **安装 / 进程证据（只读）**：`C:\Users\Administrator\AppData\Local\Programs\LibTV Desktop\LibTV Desktop.exe`；原生旁路 `resources\native\libtv-sidecar.exe`；主窗口标题 `LibTV`（PID 30928），当前会话不可见。
- **缺口 / 未复核**：界面布局、工具/插件、功能能力待授权后复核。

### Trae CN（管理员权限窗口，UIPI 隔离，UI 未复核）
- **安装 / 进程证据（只读）**：`D:\Trae CN\Trae CN.exe`；主窗口标题 `TRAE CN [管理员]`（PID 18020），以提权身份运行；当前非提权会话被 UIPI 隔离，无法提窗/点击。
- **缺口 / 未复核**：需同等管理员会话或用户在本机授权后，再观察其 Agent/编辑器/插件与开发能力。

## 3. 横向对标小结

### 3.1 已取得视觉证据的样本分组
- **A. 个人陪伴 / 对话型**：Today、豆包、Claude。
- **B. Agent 工作台 / 市场型**：WorkBuddy、AutoClaw、ZCode、Qoder CN、Qoder、Qoder IDE。
- **C. Agent 化代码 IDE**：Cursor、Qoder IDE（VS Code 内核 + 代理侧栏）；Trae CN 同属此类但窗口隔离未观察。
- **D. CLI / 工具链**：Codex CLI。
- **E. 登录墙 / 安装证据级 / 隔离未复核**：Antigravity（Google 登录墙）、MiniMax Code（进程/包结构，无可见窗）、Marvis（腾讯，进程/目录证据）、千问、LibTV Desktop、Trae CN（Main/管理员隔离）。

### 3.2 分维度对比（仅记截图/命令面已见事实）

| 维度 | 已观察到的做法 | 代表样本 |
|---|---|---|
| **内置工具** | 对话/任务流为主，工具调用留痕（执行次数、diff、撤销/审阅）；部分内置周报/修错/PPT/闲时任务快捷动作；Codex 内置评审、沙箱、队列、归档、分叉、体检 | Qoder CN、ZCode、Cursor、Codex |
| **Skills / 技能** | 可安装技能库，标注来源与作者；含 Hook & skills 形态；第三方技能来自 GitHub 或市场目录；WorkBuddy 有专家（人格化 Agent）+ 技能两层 | WorkBuddy、Claude（Superpowers/UE/Meshy）、Codex（curated 市场） |
| **插件 / 连接器** | 普遍分两类：Connector/MCP/CLI 接外部 SaaS 与数据源；技能/插件可装卸；MCP 可本地命令或远端 HTTP 接入 | Claude（Connectors）、WorkBuddy（连接器）、Codex（mcp + plugin 三档市场）、Qoder CN（技能与 MCP 面板） |
| **办公能力** | 多靠连接器/技能覆盖文档、表格、PPT、邮件、日历、IM、网盘、项目管理；原生办公套件少见；Codex 内置 documents/pdf/spreadsheets/presentations/template-creator；豆包内置 PPT/图片/写作/视频/语音转写 | Codex、豆包、Claude、WorkBuddy |
| **代码 / 开发** | Agent IDE 外露仓库分组、文件 diff、审阅、提交/分支、子智能体并行、worktree；CLI 提供沙箱等级、审批策略、worktree、额外可写目录、远端/Cloud 会话 | Cursor、Qoder CN、Qoder IDE、Codex |
| **布局 / 排版** | 主流深色近黑底 + 窄侧栏 + 大留白；IDE 三栏高密度；对话型双栏/居中卡片；分类胶囊标签、双列市场卡片；Today 为浅色暖粉彩、大圆角柔投影；AutoClaw/Qoder 有浅色主题 | 全样本 |
| **调度 / 自动化** | 定时任务/周期 Agent/云端自动化/防休眠唤醒；CLI 有会话队列与远端守护；Claude 主界面未见定时入口 | Today、WorkBuddy、Qoder CN、ZCode、AutoClaw、Codex |
| **多模态 / 生活助手** | 豆包图文/视频/写作/语音转写；Today 个人记忆、陪伴、提醒、日记；Claude Explore 社区作品画廊；**已观察桌面样本中未见把“音频生成与剪辑”作为一等能力，也未见配套手机生活助手 APP 与桌面端联动的形态** | 豆包、Today、Claude |
| **商业模式可见面** | Free plan / Credits / Coding Plan / 会员升级 / 积分体系 / 邀好友与小红书拉新 / 团队版折扣；额度不足即提示补额度或调订阅 | Claude、AutoClaw、ZCode、Qoder、Antigravity |

### 3.3 关键判断与 Marguerite 机会点（基于本次已观察面，不含未实测的质量/性能结论）
1. **样本能力分布呈“单端偏科”**：代码 IDE 强在工程与 diff 留痕；对话型强在问答与多模态生成；工作台型强在任务编排与技能/连接器市场；CLI 强在工具链与安全模型。**尚未在已观察样本里见到“编程 + 办公 + 音频生成与剪辑 + 配套生活助手 APP”四合一的单一产品。**
2. **音频生成与剪辑是显性空档**：除通用“视频生成/图片生成/写作/转写”外，音频剪辑、配音、配乐、音轨处理在本轮竞品输入框与能力条中均未作为一等能力出现；可作为 Marguerite 的差异化卖点。
3. **可对标的成熟范式（建议对齐而非重复造轮子）**：
   - 插件/连接器双层市场：连接器接 SaaS/数据源，技能层可装卸、标注来源；
   - 定时自动化 + 子智能体并行 + 工具调用/diff 留痕 + 审阅撤销；
   - 本地记忆库/会话历史/项目分组；worktree 与多分支工作区；
   - 免费档 + 订阅/额度分层，清晰的权限与沙箱等级。
4. **设计语言可借鉴区间**：深色高对比适合工程场景，浅色暖留白适合办公/生活场景；Marguerite 四能力线可考虑分区主题，避免 IDE 高密度挤压生活助手场景。
5. **本次未覆盖、需补测的点**：所有登录墙与隔离应用的真实主界面；技能/连接器实际安装与执行效果；生成/改码质量；模型清单与配额；音频类竞品（本轮清单未含专业音频工具）。

### 3.4 调研阻塞与口径
- **会话隔离**：Main 桌面独占授权未取得，PIP 会话看不到在 Main 已运行的千问、LibTV Desktop；Trae CN 为管理员窗口，受 UIPI 隔离；以上仅登记安装路径/进程，未做 UI 复核。
- **登录闸口**：Antigravity 需 Google/企业账号；豆包、Claude（Free）、Qoder 系/AutoClaw/ZCode 部分处于未登录或额度不足态，市场内容与可调用模型以登录后为准。
- **未实测**：未发起对话、未安装插件、未提交代码；所有“能力”均来自可见界面文案、命令帮助与安装包文件名，不代表实际生成质量或线上在线状态。
- **证据留痕**：逐条界面观察见上节；Codex MCP/插件清单来自只读 `mcp list` / `plugin list` 输出；密钥字段已由 CLI 自行掩码，未读取明文。
