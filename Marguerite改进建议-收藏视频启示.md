# 从 50 条抖音收藏反推 Marguerite 改进建议

> 数据来源：个人主页「收藏 → 视频」最新 50 条（按时间倒序），原始提炼见 `抖音收藏50条提炼.md` / `douyin-favorites-raw.json`。
> 方法：先把 50 条聚成 7 类，再逐条对照仓库现有视图与模块，只提「现状没有 / 做得薄」的增强项，不重复造已有页面。
> 现状基线：WebUI 已有 `/agents` `/fleet` `/team-board` `/skills`(SkillsChannelsHub) `/plugins` `/market` `/mcp` `/harness` `/evolve` `/capabilities-hub` `/expert-center` `/usage`；桌面端为纯 Tauri 壳（托盘、agent-layer 置顶悬浮层、pet/task/conversation 浮窗、recovery、licensing 已具备）。

---

## 一、智能体（Agent）板块

### A1. 外部 Agent 聚合面板（Agent Hub）　【P0】
- **来源**：#3 Ekko Studio（一个平台管理 21 个 Agent：Codex / Claude Code / Cursor / DSH / Qwen Code / Kimi Code / TRAE CLI，版本、托管、更新一页看清）；#30 免费额度接入 Claude Code；#46 pachat（多 Agent 协作派活）。
- **现状**：`/agents` 管自有 agent，`/mcp` 管 MCP，`/fleet` 是机群——但没有「本机已装的外部 CLI Agent」统一登记台。
- **建议**：做一张 Agent 卡片墙：自动探测本机已安装的外部 Agent，显示版本号、连接/鉴权状态、默认模型、最近活动；提供「一键复制接入命令」「标记已接入」「检查更新」。把散乱的外部工具收敛成一个可清点的清单，对标 Ekko Studio 的「21 个阵容」。
- **落点**：增强 `AgentsView` 或新增 Agent Hub 视图；数据源走既有 RPC，不新增公网契约。

### A2. 任务权限档位显式化（新手渐进提权）　【P1】
- **来源**：#16 所罗门同学《DSH 从0到1教程》——四种模式（标准/PTC/极简/创造）+ 三档权限（Read Only / Workspace Write / Full Access），新手先 Read Only 跑通再提权。
- **现状**：治理层已有 PlanGate / CompletionGate 与权限概念，但发起任务时前端没有把「本次任务权限档位」做成显式可选。
- **建议**：派任务时给出权限档位选择器，默认 Read Only；提权需显式确认并留痕，每次任务的档位写进会话记录。降低新手「一上来 Full Access 不敢点」的门槛。
- **落点**：Chat 发起流程 + 任务元数据；与现有 PlanGate 共用判断，不另立权限体系。

### A3. 工单式派活与回执看板　【P1】
- **来源**：#46 pachat（AI 当可外派员工、群聊派活）；#19 深深聊玩法（子代理分工：素材/搭建/评审，评审环节对照检查）。
- **现状**：`team/` 以 DAG / debate / formation 图编排为主，偏「流程结构」，缺「谁领了、做到哪、交没交」的工单视角。
- **建议**：补一个看板列：派发 → 认领 → 执行中 → 待验收 → 已交付；每条工单带回执产物与验收勾选，负责人 agent 头像可见。
- **落点**：`TeamBoardView` 增强，复用 `core/src/team/` 的 executor / routing。

### A4. 角色流水线模板库　【P2】
- **来源**：#19（GPT Image 出风格指南 → 定标准 → 批量素材 → Codex 子代理分工 → Three.js 搭场，五步分工）；#47 赋范AI说（FDE 从 LLM Wiki 到企业交付的练项目路径）。
- **现状**：`orchestration/member_registry` 能注册成员，但没有可复用的「角色编排模板」。
- **建议**：固化几套一键起团队的模板：调研→初稿→评审→交付；素材生产→场景搭建→质量评审；技术调研→方案→落地。模板里写清每个角色职责与交接物。
- **落点**：orchestration 模板 + AgentsView 「从模板建队」入口。

### A5. 内置 AI / 开源雷达周报　【P2】
- **来源**：#9 白光star 开源雷达(11/23)、#44 开源雷达(11/22)、#43 产品君《一周AI大事 11/22》——这是 50 条里最高频的收藏类型（4 条）。
- **现状**：工作台无信息订阅面。
- **建议**：一个定时 skill/任务，每周聚合 GitHub trending 与主流模型发布，生成中文简报到工作台信息面板；无网/无 Key 时降级为手动触发，遵守「离线可运行」不变量。
- **落点**：新 skill + Overview/信息面板；与官网 W3 共用内容源。

---

## 二、Skills 板块

### S1. 本地 FFmpeg / 多媒体工具集 Skill　【P0】
- **来源**：#27 恩宁《AI自动剪视频开源Top3》——ffmpeg-skill（给 Agent 装 42 个本地 FFmpeg 工具：剪切、去静音、横转竖、卡拉OK字幕、响度标准化，全程本地、自己检查时长/分辨率/音频）；AutoClip（长播客/课程自动转竖屏切片、自带字幕封面）；HyperFrames（写 HTML 动画渲染 MP4）。
- **现状**：仓库已有 `media-gen-pipeline` / `video-edit-pipeline` / `video-superresolution` / `comfyui-pipeline`，但缺「本地剪辑工具封装」这一类。
- **建议**：补一个本地 FFmpeg 工具 skill：常用剪辑动作命令化、本地运行、改完自检参数；再附「长视频转竖屏切片」能力。与现有生成类 pipeline 互补，不重复。
- **落点**：`skills/` 新增 yaml + core skill 桥接；遵守本地运行、不上传。

### S2. 优秀 Skill 范例库 + 一键派生　【P1】
- **来源**：#15 在北极狂欢（手写 14000 字 skill，豆包2.5 直出画面，科幻/开放世界/修仙体系设定）；#22 Kyrie（PPT首页神级 Skill，透视错觉开场）。
- **现状**：有 SkillsView 与 skill-creator，但高质量样板分散、新人从头写。
- **建议**：把内置高质量 skill（media-gen / video-edit 等）标为「范例」，支持一键复制为新 skill 再改写，范例附带「好在哪里」的批注。
- **落点**：SkillsView 增加范例分组与「派生」按钮。

### S3. 竞赛 / 汇报 PPT Skill　【P1】
- **来源**：#5 阿构PPT（大厂高逻辑架构图 PPT）；#10 佑泽学长（挑战杯/乡村振兴竞赛汇报 PPT）；#22（透视错觉 PPT 首页）。
- **背景**：用户正在备 2026 Qoder 高校创造力大赛，PPT 是高频刚需。
- **建议**：面向竞赛汇报的 PPT skill：逻辑架构图、开场视觉钩子、模板套用，产出可直接用于项目汇报。
- **落点**：新 skill，衔接现有文档/演示能力。

### S4. AI 拉片 / 素材替换 / Motion 动效 Skill　【P2】
- **来源**：#14 GemHunter（一分钟做百万博主同款科普视频，OiiOii Motion 动画）；#25 Lala罐头（不会 AE 做高级动效、一键替换素材）；#31 Kiki（AI 拉片复刻电影级镜头）。
- **建议**：把「拉片复刻镜头 / 素材替换 / Motion 动画」封装成可复用 skill，明确输入素材与输出规格。
- **落点**：新 skill，与 S1 形成「生成—剪辑—动效」链条。

---

## 三、桌面端（Tauri 壳）板块

### D1. 文件拖入即任务附件 / 进工作区　【P1】
- **来源**：通用效率；现状 `tauri.conf.json` 里 `dragDropEnabled: false`。
- **建议**：开启拖拽，拖入的文件自动落入工作区或作为当前任务附件，避免先手动复制路径。
- **落点**：`gui/src-tauri` 拖拽事件 + webui 接收。

### D2. 托盘常驻 + 长任务完成桌面通知　【P0】
- **来源**：#42 FredTalk（AI 全自动发片、后台跑批）；现状已有 `tray_menu.rs` 托盘基础。
- **建议**：托盘菜单显示进行中任务列表、一键唤起主窗；长任务/agent 完工时发系统通知（标题+产物摘要），不用盯着窗口等。
- **落点**：tray_menu 扩展 + 通知权限；保持回环、不碰公网。

### D3. 全局热键唤起迷你输入　【P2】
- **来源**：桌面助手通用交互；现有 agent-layer / conversation-float 已具备悬浮层基础。
- **建议**：注册全局热键呼出迷你输入框，不落主窗也能快速派一条任务；再次按热键收起。
- **落点**：tauri global shortcut + 复用 conversation-float。

### D4. 会话成本 / 用量角标　【P2】
- **来源**：#42（算清一期 3–5 分钟视频花多少钱）；现状 `UsageView` 已有用量统计。
- **建议**：桌面端悬浮角标显示本次会话 token 消耗与估算成本，给「算账」视角，详细仍在 UsageView。
- **落点**：悬浮层 + 既有用量 RPC。

---

## 四、官网（website 静态站）板块

### W1. 一键复制 + 下载分流 + 迷你可玩 Demo　【P0】
- **来源**：#8 TikTok for Business（站内链路，用户不出站即转化）。
- **现状**：静态站有 download / product / pro，转化路径偏长。
- **建议**：hero 区放可复制的安装命令（点一下复制）、按系统自动分流下载；可加一个交互式迷你命令流预览，让访客不装软件也能「摸到」产品。
- **落点**：`index.html` hero + `download.html`；纯静态，不碰回环网关。

### W2. 竞品定位对比表 + 真实证据墙　【P1】
- **来源**：#38 糯米鱼丸「真实场景代入」的设计方法（做旧/细节/打光让东西不假）。
- **现状**：有 product / ecosystem / pro 页，但缺横向定位对比与证据展示。
- **建议**：加一张 vs Claude Code / Cursor / DSH 的定位对比表（本地优先、四端同源、可验证、无账号）；配真实截图/录屏/changelog 证据区，避免空泛形容词。
- **落点**：product.html 或新对比页。

### W3. 「每周 AI/开源雷达」内容栏目　【P2】
- **来源**：#9 / #43 / #44（雷达类是收藏最高频题材，也天然是获客内容）。
- **建议**：field-notes / blog 开周期性雷达栏目，复用 A5 的周报内容源，既养内容也展示团队跟踪前沿的姿态。
- **落点**：field-notes.html / 新栏目模板。

### W4. Skill / Agent 生态橱窗　【P2】
- **来源**：#3（21 个 Agent 阵容展示）；现状 `market.html` 已存在。
- **建议**：把内置 skill、可接入外部 Agent、MCP 做成可浏览橱窗，每条带截图 + 一句话用途，让访客看到「装完能干什么」。
- **落点**：增强 market.html。

---

## 五、优先级路线图

| 优先级 | 项目 |
|---|---|
| **P0（先做，投入小、贴高频）** | A1 外部Agent聚合面板 · S1 本地FFmpeg剪辑skill · D2 托盘通知 · W1 一键复制/下载分流 |
| **P1（第二批）** | A2 权限档位 · A3 工单派活看板 · S2 范例库派生 · S3 竞赛PPT skill · D1 文件拖入 · W2 对比表+证据墙 |
| **P2（有余力再做）** | A4 角色流水线模板 · A5 雷达周报 · S4 拉片动效skill · D3 全局热键 · D4 成本角标 · W3 雷达栏目 · W4 生态橱窗 |

## 六、明确不做（守住定位与不变量）

- **不做公网监听 / 云中继 / 账号体系**：违反「WebUI/ACP 仅 127.0.0.1」不变量，本地优先是核心卖点。
- **不做抖音自动发布 / 投放**：#42 只借「成本核算」视角，不引入内容发布链路。
- **不重复新建已有页面**：Agents / TeamBoard / Fleet / Market / Plugins / MCP / Harness / Evolve 只增强、不另起炉灶。
- **不动 liquid-glass 主题世界层**：任何 UI 改动先过 §3.2 的 5 项检查与 5 条主题守卫。
