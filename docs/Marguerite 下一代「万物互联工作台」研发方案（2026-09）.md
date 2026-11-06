# Marguerite 下一代「万物互联工作台」研发方案（2026\-09）

**文档用途：**供研发小组协作批注与任务认领。本文是市场竞品、IoT 生态、无障碍特殊人群、GitHub 灵感四份调研的综合决策层；事实与数字见各章内链接。规划日期 2026\-09\-28。**本轮只规划不改代码、不提交、不停运行中的网关。**

# 执行摘要与定位

把 Marguerite 从「能操控电脑的本地 Agent 工作台」升级为**「本地优先、可治理、能操控数字与物理世界的个人智能体操作系统」**：一台回环网关，向下通过统一设备总线连接家居、车、手机与工业设备，向上用 MCP \+ A2A 接入工具与其它 agent，横向用 3D 岛屿工作空间与桌宠做可视化，纵向用审批队列与 fail\-closed 保证安全。

核心判断：市场存在一个「开源 \+ 本地优先 \+ 真桌面操控 \+ 可视化工作台」四位一体的空位，且没有任何竞品同时把「真物理设备操控、3D 空间可视化、组织级审批治理、跨会话记忆图谱」做在一个本地桌面产品里。Marguerite 已具备四入口、computer\_use、Three\.js 3D 岛屿、双引擎审批队列（R54/R57）、仅回环监听、离线可运行等底座，本方案在此之上补齐设备总线、协议双向化与无障碍一等公民能力。

本方案拆解为 **8 个可并行任务包（WP1–WP8）**，关键路径为 WP1（设备总线）→ WP2（MCP/A2A 双向）→ GA 的 A2A 生态，以及 WP1 → WP8（设备危险分级）→ 设备危险操作上线。

# 市场与趋势

全球 AI Agent 市场 2025 年约 70–83 亿美元、2026 年约 90–120 亿美元，主流机构预测未来数年 CAGR 40%–47%；保守口径增速约一半，差异来自「Agent 市场」是否包含聊天机器人与企业嵌入式 AI。中国企业级智能体市场 2025 年约 212 亿元，2026 年预计翻倍至约 449 亿元。

|机构|2025 规模|2026 预测|CAGR|来源|
|---|---|---|---|---|
|Fortune Business Insights|80\.3 亿美元|117\.8 亿美元|46\.61%|[fortunebusinessinsights\.com](https://www.fortunebusinessinsights.com/ai-agents-market-111574)|
|The Business Research Company|82\.9 亿美元|120\.6 亿美元|45\.5%|[thebusinessresearchcompany\.com](https://www.thebusinessresearchcompany.com/report/ai-agents-global-market-report)|
|MarkNtel Advisors|76 亿美元|109 亿美元|47\.13%|[marknteladvisors\.com](https://www.marknteladvisors.com/research-library/ai-agent-market.html)|
|360iResearch（保守）|71\.2 亿美元|88\.1 亿美元|24\.95%|[360iresearch\.com](https://www.360iresearch.com/library/intelligence/ai-agents)|
|证券时报（中国企业级）|212 亿元|约 449 亿元|约 107%|[stcn\.com](https://www.stcn.com/article/detail/3952045.html)|

**2026 年协议已定标：**MCP（工具接入）\+ A2A（agent 互操作）并入 Linux 基金会 AAIF。MCP 月下载约 9700 万、公开 server 9400\+；A2A 满一周年时已有 150\+ 组织在生产环境使用。来源：[presenc\.ai](https://presenc.ai/research/a2a-vs-mcp-agent-communication-2026)、[Linux Foundation 公告](https://www.linuxfoundation.org/press/a2a-protocol-surpasses-150-organizations-lands-in-major-cloud-platforms-and-sees-enterprise-production-use-in-first-year)。

**政企硬门槛：**调研显示 67% 企业选择「公有云训练 \+ 私有化部署」混合模式，金融/政务等强监管行业私有化需求已超 70%。来源：[腾讯云开发者社区](https://cloud.tencent.com/developer/article/2748912)、[掘金行业研究](https://juejin.cn/post/7666021309982277666)。

# 竞品对比矩阵

评级：● 强/原生，◐ 部分/需配置，○ 弱/不支持。价格为 2026\-09 公开档。

|产品|定位|本地桌面/物理设备操控|开源|自托管/离线|可视化/治理|主要短板|
|---|---|---|---|---|---|---|
|**Manus**|云端通用 Agent|○ 云端虚拟电脑，不碰本地|○|○|任务回放 / 沙箱|数据在云端；归属仍在变动|
|**ChatGPT agent**|消费级通用 Agent|○ 远程虚拟电脑|○|○|任务回放 / 远程沙箱|纯云、付费档|
|**Claude Code**|终端编程 Agent|● 桌面 computer use（默认关）|○|○|审批 diff|Anthropic 模型锁定|
|**Cline**|开源编程 Agent 运行时|● Desktop 原生桌面会话|●|● BYOK/本地模型|逐步骤批准|**最直接威胁**：1100 万安装、偏编码，无 3D/设备总线|
|**Open Interpreter**|开源桌面 Agent|● 本地代码/浏览器/文档|● Apache 2\.0|● 本地模型无遥测|桌面文档编辑器|**次威胁**：Rust\+开源模型，无治理与可视化|
|**OpenHands**|开源软件工程师|● Docker 沙箱内执行|● MIT|●|Web GUI|不操作用户本机桌面|
|**Dify / Coze / n8n**|企业编排工作流|○ 服务端，不做桌面|◐|● 社区版|● 画布 \+ RBAC/SSO|不做个人桌面执行器|
|**LangGraph**|有状态多 Agent 框架|○ 框架层|●|●|● HITL 断点|代码优先、学习曲线陡|
|**Home Assistant**|开源智能家居 OS|● 直接控家庭 IoT|●|● 全本地可离线|仪表盘 \+ 语音|垂直在智能家居，不做通用桌面|

**格局一句话：**云端派（Manus/ChatGPT agent/Grok）不碰本地机器；编程派（Claude Code/Cline/OpenHands）锁在代码；企业派（Dify/Coze/n8n）不做桌面执行；隐私端侧派（HA/Open Interpreter/Cline 本地模型）没有一家同时做全「真桌面操控 \+ 可视化工作台 \+ 审批治理 \+ 长期记忆」。

# 万物互联专章：IoT 协议与设备总线分层

## 协议与生态现状

Matter 已演进到 1\.6（2026\-06，支持多生态 Joint Fabric），第三方目录追踪 3800\+ 款设备、200\+ 品牌；但 Matter 本身不给 Agent 开放 API，Agent 操控现实路径是接入一个已在跑的 controller（Home Assistant / Apple/Google/Alexa fabric）。非 Matter 设备（Zigbee/Z\-Wave/BLE）可经 Matter Bridge 收拢。来源：[CSA Matter 1\.6](https://csa-iot.org/newsroom/matter-1-6-enables-more-intuitive-setup-multi-ecosystem-experiences-and-context-driven-control/)、[mattercatalog\.com](https://mattercatalog.com/what-is-matter)。

对本地优先的回环网关，最现实的南向/北向通道是 **MQTT \+ WebSocket \+ REST over LAN**：MQTT 在 HA 44% 活跃安装中在用；WebSocket 是 Agent 订阅设备状态事件的自然通道。Home Assistant 是唯一「已把自己暴露成 REST/WS/MCP、且本地优先」的聚合层——接 HA 一次接入，背后 2500\+ 集成、1000\+ 品牌全部可达。来源：[HA MCP Server](https://www.home-assistant.io/integrations/mcp_server/)、[ha\-mcp 87\+ tools](https://glama.ai/mcp/servers/homeassistant-ai/ha-mcp)。

|接入对象|优先级|传输|判断|
|---|---|---|---|
|**Home Assistant**|第一|REST \+ WS \+ MCP|ROI 最高第一步：本地优先、离线可用、官方 MCP、2500\+ 集成，与回环铁律同构|
|**MCP 双向**|第一|stdio / Streamable HTTP|既是 client（接外部 server）也把设备总线暴露成 server，融入 9400\+ server 生态|
|**MQTT broker**|第一|TCP 发布/订阅|自研/ESPHome 设备南向通道，不依赖厂商云|
|米家 / 小米|次|经 HA 间接 / 云 OAuth|国内量大；无中枢网关则走云、token 须加密|
|Tesla Fleet API|次|云 \+ 车队私钥签名|唯一正式开放「控车」API 的主流车厂；指令须签名、fail\-closed|
|Modbus / OPC\-UA / ROS2|远期期权|工业/机器人|消费级优先级低；ROS message→MCP tool 已被 RoboNeuron 验证|
|HomeKit / 鸿蒙 / Google Home|不直连|—|对桌面 agent 裸连封闭，应经 HA 收拢|

## 统一设备总线分层

物理世界接入做成与现有 Rust 网关平行的设备适配层，能力描述复用 MCP 的 tool/resource 原语，危险等级作为扩展元数据挂在 tool 上：

# 特殊人群与特殊场景

无障碍与适老作为一等公民，而非事后配色优化。每类落到具体功能与代码层：

|人群/场景|具体功能|落点/标准|
|---|---|---|
|**视障**|全局 aria\-label/role 注入；流式输出区 aria\-live 节流播报（审批/错误用 assertive）；屏幕阅读器模式把 3D 画布换成文字状态卡；Alt\+空格语音全程操作；字号三档（14/18/22px）\+ 纯黑高对比开关|webui/src/components/a11y/；WCAG 1\.1\.1 / 1\.4\.3|
|**听障**|视觉提醒中心（常驻横幅 \+ 任务栏图标脉冲）；实时字幕面板（说话人用颜色 \+ 姓名标签）；错误必有图标 \+ 文字 \+ 修复按钮|右上角事件列表；WCAG 1\.4\.1|
|**肢体障碍**|全键盘可达 \+ 跳到主区/侧栏/审批队列；易点模式目标 ≥44×44px；所有拖拽提供等价按钮；dwell clicking 悬停即点开关|WCAG 2\.5\.7 拖拽 / 2\.5\.8 目标 24px|
|**老年人（长辈模式）**|侧栏只留 3 入口（说话/昨天的文件/叫孩子帮忙）；字号 20px 起、行高 1\.8、按钮 60px；方言大字麦克风；危险操作二次确认 \+ 常驻撤销；6 位协助码子女只读远程代点（双人确认）|views/ElderMode\.vue；适老规范主要文字 ≥18dp、可点区 ≥48–60dp|
|**儿童（少儿模式）**|沙箱只读写「儿童工作区」、禁全局装包与白名单外联网；少儿导师人格；家长 PIN 设时长 \+ 周报；无内购/社交/广告|sandbox 面向儿童硬边界|
|**神经多样性（ADHD/自闭）**|专注模式 F9 只留当前对话；感官友好开关包（关动效/声音/彩色背景）；大任务自动展开 checklist 进度条；每屏只一个主按钮|WCAG 2\.3\.3 可关动效|
|**色盲/色弱**|颜色绝不单独承载信息（状态 = 图标 \+ 文字 \+ 颜色）；色觉安全主题（ok 改蓝青、danger 加斜纹）；图表/3D 用线型/纹理区分系列；非文本对比 ≥3:1|WCAG 1\.4\.1 A / 1\.4\.11 AA；蓝\(\#60A5FA\)\+橙本身相对安全，风险在红绿状态对|
|**离线/弱网/低配**|三档模型自动降级（本地 Qwen3 量化优先）；写操作落 SQLite 同步队列、恢复自动重试；轻量模式关 3D/毛玻璃/逐 token 渲染；内存占用可见|沿用 invariant §3\.3 离线回显与 §3\.8 多层缓存|
|**政企内网/国产化**|气隙模式（出站白名单只允许本机）；审计 JSONL 可导出 CSV；三架构构建（x86/ARM64/LoongArch，麒麟 V10 / 统信 UOS）；RBAC 三角色|GA 前麒麟/Orca 真机实测；WebKitGTK AT\-SPI 有已知缺陷|
|**安全关键/紧急**|高危动作默认暂停等批准、超时 fail\-closed；Esc×2 全局紧急停止 \+ 自动回滚；危险边界白名单（禁访某盘/目录）；不直接控医疗设备/工业 PLC|沿用 PlanGate/CompletionGate 与原子回滚|

合规依据：[WCAG 2\.2](https://www.w3.org/WAI/standards-guidelines/wcag/new-in-22/)、[工信部适老化规范](https://www.gov.cn/zhengce/zhengceku/2021-04/13/content_5599225.htm)、[GB/T 37668\-2019](https://std.samr.gov.cn/gb/search/gbDetailed?id=91890A0DA54C80C6E05397BE0A0A065D)。方言 ASR 用 Fun\-ASR\-Nano / Qwen3\-ASR / sherpa\-onnx 离线包。

# 缺口地图 G1–G8 与差异化创新

|\#|市场缺口|Marguerite 已有底座可卡位|时机|
|---|---|---|---|
|**G1**|开源 \+ 本地优先 \+ 真桌面操控 \+ 可视化工作台四位一体是空位|四入口、computer\_use、3D 岛屿、审批队列|现在（核心）|
|**G2**|企业「员工桌面执行器 \+ 组织级治理」层缺位|仅回环、审批队列、沙箱、原子回滚|现在|
|**G3**|跨会话长期记忆/个人知识图谱无产品化对标|Hebbian synapse 共现图、多层记忆|现在（差异化）|
|**G4**|3D/空间化 Agent 工作台无人做|Three\.js 岛屿 \+ 桌宠|现在（品牌差异）|
|**G5**|协议中立的本地桌面底座缺事实标准|已用 ACP，需原生 MCP\+A2A|现在|
|**G6**|「agent 操控物理世界」缺 LAN 优先、危险分级总线|网关 \+ PlanGate 审批|现在（万物互联核心）|
|**G7**|视障/适老/方言/儿童在 Agent 产品里几乎没人做|i18n、computer\_use、TTS 基础|现在（口碑）|
|**G8**|工业 IIoT / 车 / 具身机器人开放接口早期|总线 adapter 架构|未来（期权）|

**差异化「我们是唯一」：**

- 唯一把「真物理设备操控 \+ 3D 空间可视化 \+ 组织级审批治理 \+ 跨会话记忆图谱」做在一个本地桌面产品里。

- 设备危险四级分级 L0 只读 / L1 自动 / L2 审批 / L3 人确认——把 PlanGate 从「操作文件」扩展到「操作物理世界」，开锁/动车/动机械臂默认 fail\-closed。

- 无障碍与适老作为一等公民：色觉安全主题 \+ 状态图标冗余 \+ aria\-live 流式播报 \+ 长辈极简模式 \+ 离线方言 ASR。

- 记忆即资产：Hebbian 共现图 \+ 「家庭记忆 MCP」，把 agent 从「会话失忆」变成「越用越懂你家」。

- 双引擎审批队列合并已是护城河（R54/R57），扩展到跨引擎设备裁决。

# 六层目标架构

|层|职责与组件|
|---|---|
|**L6 多端交互层**|CLI / TUI / Tauri 桌面 / Web 控制台 / 移动遥控；3D 岛屿 \+ 桌宠；长辈 / 少儿 / 专注 / 高对比 / 色觉安全主题|
|**L5 安全治理层**|PlanGate（宪法 C1–C4）\+ CompletionGate；设备危险 L0–L3；跨引擎审批合并；审计日志；RBAC|
|**L4 记忆认知层**|感官 / 短期 / 长期 / 跨项目 \+ Hebbian synapse；家庭记忆 MCP；个人知识图谱召回进岛屿|
|**L3 Agent 编排协作层**|Orchestrator \+ 子代理 / 团队；Bloom 三段锚定；并行扇出；A2A agent 卡片；元\-harness|
|**L2 统一工具协议总线**|Capability Schema（tool/resource 原语）；MCP client \+ server 双向；A2A well\-known 卡片|
|**L1 设备互联接入层**|可插拔 adapter：Home Assistant\(REST/WS/MCP\) / MQTT / 像素 computer\_use / 无障碍树 UI 层 / ADB 手机；远期 Modbus / OPC\-UA / Tesla / ROS2|
|**L0 传输与安全底座**|仅 127\.0\.0\.1 网关；LAN 出向；凭证加密隔离存储|

# 8 个并行任务包 WP1–WP8

|WP|负责人角色|状态|代码落点|
|---|---|---|---|
|WP1 设备互联总线|设备总线工程师|已完成（mqtt\.rs\+发现白名单，12 单测；未真连 broker）|core/src/devices/|
|WP2 MCP/A2A 双向化|协议网关工程师|已完成（mcp\_router\+a2a 原语，16 单测；未真连外部 server）|core/src/mcp/、core/src/serve/a2a/|
|WP3 操控双轨增强|操控系统工程师|软失败占位（windows crate 缺 Win32\_UI\_Accessibility feature，未新增强依赖；3 单测钉住不假装接通）|core/src/desktop\_automation/|
|WP4 无障碍与适老适幼|无障碍设计师|已完成（4 新文件\+10 vitest 通过）|webui/src/components/a11y/、webui/src/composables/|
|WP5 离线/政企内网|离线/政企工程师|已完成（airgap\+导出\+11 新单测）|core/src/audit\_store/、core/src/config/|
|WP6 3D 多端交互|3D 多端工程师|已完成（useDevicesPanel\+DeviceIslandNode，16 单测；未真接 three 场景）|webui/src/three/、gui/src\-tauri/|
|WP7 家庭记忆与知识图谱|记忆系统工程师|已完成（home\_memory\+3 单测）|core/src/memory/|
|WP8 设备权限与治理|安全治理工程师|已完成（device\_perms 判定\+PendingMerge，11 单测；未接线到 devices\.call）|core/src/guard/、core/src/permissions/|

## WP1 设备接入总线（核心，最早启动）

|**目标**|打通 Home Assistant，做第一个物理世界 adapter；定义统一 Capability Schema 与危险等级。|
|---|---|
|**接口契约**|- Rust 模块 `core/src/devices/`：`DeviceRegistry`（已登记 id → 能力描述）、`Adapter` trait（`list_entities / call_service / subscribe_events`）。<br>- Capability JSON Schema：`{ id, name, domain(light/switch/lock/climate…), read:bool, write:bool, hazard_level:0|1|2|3, transport:local|cloud, last_seen }`。<br>- RPC：`devices.list` / `devices.call` / `devices.subscribe`（WS 事件 `device.state_changed`）。<br>- HA adapter：REST 取状态 \+ WebSocket 订阅；token 走现有 credential 加密存储。|
|**依赖**|无（可立即并行）。|
|**代码落点**|`core/src/devices/{mod,registry,adapter_ha}.rs`；网关路由注册到现有 19 路由旁；control\-center 新增「设备」岛建筑。|
|**验收**|接真实 HA 实例后 `devices.list` 返回灯/开关实体；`devices.call` 开关灯返回 ok；危险等级自动标注（lock=2）；`verify.sh --core` 全绿；新增集成测试 20\+。|

## WP2 MCP/A2A 双向化

|**目标**|内部设备总线既当 MCP client（接外部 server）又暴露为 MCP server；实现 A2A agent 卡片发现。|
|---|---|
|**接口契约**|- MCP server 把 `devices.*` 暴露成 tool。<br>- A2A `/.well-known/agent-card.json`（技能/认证/能力：流式/文件/工具）。|
|**依赖**|**WP1**（Capability Schema 定义完）。|
|**代码落点**|`core/src/mcp/`（已有）新增 device 桥；`core/src/serve/a2a/`。|
|**验收**|外部 MCP client 能调用 Marguerite 控灯；A2A 名片可被另一 agent 拉取；MCP 工具策略仍走 ExactOnly（invariant §3\.8，近似命中会丢工具调用）。|

## WP3 计算机操控双轨增强

|**目标**|在现有像素 patch 网格 computer\_use 之上，增加「无障碍树 UI 结构」通道，提升稳定性并省 token。|
|---|---|
|**接口契约**|`computer_use.snapshot(mode:"pixels"|"a11y")`；a11y 模式回结构化控件树（role/name/ref）；ref 稳定可重试。|
|**依赖**|无（独立）。|
|**代码落点**|`core/src/computer_use/` 新增 a11y backend（Windows UIA / macOS NSAccessibility / Linux AT\-SPI）。|
|**验收**|对真实应用 a11y 模式能定位并点击按钮；像素模式保留；视觉模型未配置时仍 VISION\_UNAVAILABLE 软失败。|

## WP4 无障碍与特殊人群第一梯队

|**目标**|WCAG 2\.2 AA 硬指标落地 \+ 长辈模式框架。|
|---|---|
|**接口契约**|- 主题 token 扩展 `--hazard` 图标/纹理冗余；`aria-live` 节流播报组件。<br>- `voice.command.*` RPC 一组（ASR/TTS provider 可插拔）。<br>- 长辈模式 layout。|
|**依赖**|无（前端为主，可立即并行）。|
|**代码落点**|`webui/src/themes/`（色觉安全主题）、`webui/src/components/a11y/`、`webui/src/views/ElderMode.vue`。|
|**验收**|axe 扫描零 A 级违规；状态去颜色依赖；焦点对比 ≥3:1；目标尺寸 ≥24px；长辈模式 3 入口；`npm run test:unit` 不回退。|

## WP5 离线/隐私/政企

|**目标**|气隙模式、审计日志、弱网同步队列、三架构构建准备。|
|---|---|
|**接口契约**|`audit.write(actor, action, target, result)` JSONL；网络出站白名单；同步队列 SQLite。|
|**依赖**|无。|
|**代码落点**|`core/src/audit/`、`core/src/config/`（气隙开关）；`scripts/package_app.cmd` 增 x86/ARM64 target。|
|**验收**|气隙模式开启后无任何出站连接；审计可导出 CSV；弱网下写操作排队可恢复；麒麟/UOS 真机实测列入 GA 前。|

## WP6 多端与 3D 交互升级

|**目标**|3D 岛屿新增「设备岛」（灯/传感器可视化）、移动端只读遥控、子女远程协助码。|
|---|---|
|**接口契约**|设备状态事件驱动进岛屿（复用现有事件总线零轮询）；协助通道 WebRTC 只读投屏（默认关、双人确认）。|
|**依赖**|**WP1**（设备数据）、**WP4**（无障碍基线）。|
|**代码落点**|`webui/src/three/` 新增 device island builder；`gui/src-tauri/` 协助通道插件。|
|**验收**|岛屿上灯能随设备状态变色；协助码可只读投屏；开启需双确认。|

## WP7 记忆与认知升级

|**目标**|家庭记忆 MCP（记住设备/资产/习惯）\+ 个人知识图谱召回进岛屿。|
|---|---|
|**接口契约**|`memory.home.*` RPC；Hebbian synapse 扩展设备/场景节点；岛屿「记忆召回」建筑可视化共现。|
|**依赖**|无（可复用现有 memory/synapse\.rs）。|
|**代码落点**|`core/src/memory/`、`pyengine/`。|
|**验收**|agent 能记住「我家玄关灯睡前关」类事实并在召回图可视化；不引入深度神经网络（保持现有 Hebbian 路线）。|

## WP8 治理与权限模型

|**目标**|设备危险 L0–L3 落到 PlanGate；企业 RBAC 三角色；跨引擎设备审批合并。|
|---|---|
|**接口契约**|`permission.device_level(entity, action)`；角色 admin/dev/viewer；审批卡片扩展「危险设备操作」模板。|
|**依赖**|**WP1**（设备注册）。|
|**代码落点**|`core/src/guard/approval_registry.rs`、`core/src/permissions/`。|
|**验收**|开锁默认 L2 审批、超时 fail\-closed；跨引擎审批合并可见；RBAC 按角色过滤会话。|

# 工作流依赖与并行关系

|任务包|前置依赖|并行关系|
|---|---|---|
|**WP1 设备总线**|无|第 1 周启动；下游 WP2 / WP6 / WP8|
|**WP2 MCP/A2A 双向**|WP1|关键路径 → GA 的 A2A 生态|
|**WP6 3D 设备岛**|WP1 \+ WP4|设备事件驱动进岛屿|
|**WP8 设备权限 L0–L3**|WP1|关键路径 → 设备危险操作上线|
|**WP3 操控双轨**|无|全程独立并行，不阻塞|
|**WP4 无障碍一梯队**|无|前端独立；为 WP6 供无障碍基线|
|**WP5 离线/隐私/审计**|无|全程独立并行，不阻塞|
|**WP7 记忆/家庭记忆**|无|全程独立并行，不阻塞|

**调度要点：**第 1 周即可并行启动 WP1、WP3、WP4、WP5、WP7；WP2/WP6/WP8 等 WP1 的 Capability Schema。关键路径 **WP1 → WP2 → GA 的 A2A 生态** 与 **WP1 → WP8 → 设备危险操作上线**；WP3/WP4/WP5/WP7 全程不阻塞。

# 里程碑路线图

|阶段|周|交付物|对应 WP|
|---|---|---|---|
|**MVP**|第 1–8 周|HA adapter \+ Capability schema \+ L0–L3 权限 \+ 无障碍 A 级全绿 \+ a11y 操控原型|WP1 / WP3 / WP4 / WP8|
|**Beta**|第 9–20 周|MCP 双向 \+ A2A 卡片 \+ 气隙/审计/同步队列 \+ 家庭记忆 \+ 长辈模式 \+ 3D 设备岛 \+ 子女远程协助|WP2 / WP5 / WP6 / WP7|
|**GA 及以后**|第 21 周起|三架构（麒麟/统信）构建 \+ Orca 实测 \+ 少儿模式 \+ 方言 ASR 包 \+ MQTT/Tesla/ROS2 adapter 期权|远期期权|

# 安全合规章（设备操控专项）

1. **回环铁律不破：**统一网关永远只听 127\.0\.0\.1；设备控制出向仅限 LAN（192\.168/10\.x）；任何云端设备 API（米家/Tesla）须 UI 显式标注「数据离网」并经用户授权。

2. **凭证加密隔离：**HA long token、米家 token、Tesla 车队私钥全部走现有 credential 加固，绝不明文落配置（对齐 R52 config 写锁）。

3. **危险分级 fail\-closed：**L3（开锁/动车/动机械臂/燃气水电）默认人在回路、超时按拒绝；L2 走审批队列；L1 自动；L0 只读。物理致动不做无人值守。

4. **id 不接受路径：**设备接口只接受已登记 entity id，拒绝路径参数（对齐 R56 artifacts 安全模型），防任意读取与 DNS rebinding。

5. **跨引擎审批合并：**Rust 进程与 pyengine 侧车审批队列必须合并快照、裁决可转发（对齐 R54/R57），禁止「侧车抬起的审批点了没反应」。

6. **物理边界声明：**不直接控制医疗设备/工业 PLC；首次进入相关能力弹窗告知「需人工复核」。

7. **审计留痕：**谁/何时/读了哪个设备/下发了什么指令，全量 JSONL 落盘可导出。

# GitHub 灵感清单

星标为 2026\-09\-28 实时实测，均为开源项目。

|仓库|星标|链接|可落地做法|
|---|---|---|---|
|**homeassistant\-ai/ha\-mcp**|4866★|[glama\.ai](https://glama.ai/mcp/servers/homeassistant-ai/ha-mcp)|WP1 HA 对接范式，87\+ 工具|
|**lahfir/agent\-desktop**|1685★|[github\.com](https://github.com/lahfir/agent-desktop)|WP3 无障碍树（UIA/AT\-SPI）操控路线，ref 稳定可重试|
|**omnigent\-ai/omnigent**|10300★|[github\.com](https://github.com/omnigent-ai/omnigent)|元\-harness 可插拔、策略治理前置 → WP3/WP8|
|**SolaceLabs/solace\-agent\-mesh**|4922★|[github\.com](https://github.com/SolaceLabs/solace-agent-mesh)|事件驱动多 agent mesh、A2A\+MCP，零轮询（与现有一致）|
|**casdoor/casdoor**|14479★|[github\.com](https://github.com/casdoor/casdoor)|WP8 Agent\-first IAM（OAuth/OIDC/MFA/WebAuthn）权限模型参考|
|**skalesapp/skales**|1920★|[github\.com](https://github.com/skalesapp/skales)|跨平台个人 agent（A2A\+MCP\+computer use\+本地 Ollama），终极形态参照系|
|**reolink/reolink\-cli**|103★|[github\.com](https://github.com/reolink/reolink-cli)|厂商亲出 LAN\-only CLI\+MCP → 总线优先本地协议|
|**mr\-tbot/mesh\-api**|176★|[github\.com](https://github.com/mr-tbot/mesh-api)|LoRa mesh 离网 \+ MCP 应急 GPS 告警 → WP7 离线应急叙事|
|**impactjo/home\-memory**|77★|[github\.com](https://github.com/impactjo/home-memory)|MCP server 记住房屋资产/清单 → WP7 家庭记忆 MCP|
|**humanlayer/12\-factor\-agents**|26419★|[github\.com](https://github.com/humanlayer/12-factor-agents)|12 条生产级 LLM 软件原则作工程实践对照清单|

---

**沿用 Marguerite 铁律：**不删减现有功能，只能多不能少；每改一个路由三处同步（当前 19 个路由）；`bash scripts/verify.sh --clean --all` 全绿才算完成，\[SKIP\] 不算通过；离线可运行、跨 await 用 Arc\<Mutex\<T\>\>、CLI 用 ASCII 标记无 emoji。欢迎在各章节直接加评论认领 WP。

> （注：部分内容由豆包工作 AI 生成）
