# 2026-11-17 四端体验与任务执行阻塞 · 项目经理整合台账

性质：**审计轮整合交付**（找问题，不改产品代码）。整合调研员静态审计与测试工程师真机取证两条独立线，
并由项目经理对承重结论逐条复核。本轮**零源码改动、零 commit / push / 发布**；唯一的写入是本族审计文档
与一次证据目录移址（见 §8）。

- 静态线报告：`docs/audit/2026-11-17-four-surface-experience-and-execution-and-execution-audit.md`
  → 正确文件名：`docs/audit/2026-11-17-four-surface-experience-and-execution-audit.md`（51,639 B）
- 真机线报告：`docs/audit/2026-11-17-runtime-interaction-audit.md`（28,452 B）
- 真机证据根：`temp/2026-11-17-runtime-audit/`（90 张截图 + 6 份探针 JSON + 网关/Vite/HTTP 日志，17 MB）

证据档位：**E2** = 本轮真跑过的命令/运行时输出；**E1** = 亲自读过的 path:line 代码证据；**E0** = 推断/沿用文档；**不可评** = 缺前提。

---

## 1. 用户目标与本轮验收口径

目标：找出桌面工作台、APP、官网+个人中心、官网后台四端中**影响任务执行与生产**的问题，其次是交互与功能设计欠缺、
视觉审美不足、处理速度与准确率瓶颈；以竞品为镜，并给出可采纳的高星开源方案。

验收口径：每条问题带面 / 精确位置 / 现象 / 是否阻断生产 / 证据档位 / 复现方式 / 严重度 / 可执行修法；
11 类任务族与四端不得漏项；明确区分「已实现 / 已接通 / 已验证」。

视觉基准（用户给定）：浅天蓝→暖米杏渐变、低饱和马卡龙、大面积毛玻璃、超大圆角与胶囊按钮、细线条图标、
柔光无硬边、iOS 极简治愈轻盈高级感、底部悬浮模糊导航栏。

---

## 2. 已确证的系统性根因（按对生产的影响排序）

### R1 · 事件名被静默拍平 —— 跨族共同根因【E1，两端均已亲自复核｜P0】

这是本轮**最高价值**的发现：它一条就解释了「任务成功/失败/取消不推送」「编排面板不刷新」「只能靠轮询兜底」多个族的现象。

链路三段，逐段核实：

1. 侧车**真的发**终态事件：`pyengine/src/opensquilla/gateway/task_runtime.py:4534`
   `await self._emit(task.envelope.session_key, f"task.{status.value}", payload)`；
   状态枚举 `pyengine/src/opensquilla/session/models.py` `AgentTaskStatus` = queued / running / succeeded / failed /
   cancelled / timeout / abandoned / **budget_exhausted**（8 态）。
   另有 `task.queued`(:1569)、`task.running`(:4319) 两个显式发射点。
2. Rust 网关白名单**只放 2 个**：`core/src/gateway/events.rs:61-75` `PYENGINE_TOP_LEVEL_EVENTS` 含
   `task.queued`、`task.running`，**不含任何终态名**；其余走 `:93` 兜底臂
   `other => format!("session.event.{other}")` ⇒ 线上帧名变成 `session.event.succeeded` / `.failed` / …。
3. 前端**按原名订阅**：`webui/src/composables/useSessionListSubscription.ts:100-117` 订阅
   `task.queued / task.running / task.failed / task.cancelled / task.timeout / task.succeeded`
   ⇒ 后 4 条**永不触发**；`budget_exhausted` 前端连订阅都没有。

同根因的第二处（项目经理复核后**修正了调研员的归因**，见 §3）：
`webui/src/views/FleetView.vue:312-314` 订阅 `models.changed` / `agent.started` / `agent.stopped`。
`agent.started` / `agent.stopped` **确有发射点**（`core/src/gateway/orchestrate.rs:357-370`、`:383-388`），
但 `publish_agent_event`（`orchestrate.rs:626-634`）把它们包成 `EventType::Status` / `EventType::Done` 信封，
经 R1 的兜底臂后线上帧名是 `session.event.status` / `session.event.done` ⇒ **这两条订阅同样永不触发**。
代码注释「webui 事件订阅面可见编排入口」与实际线上名不符。

守卫为什么没报红：`events.rs:237-243` 的跨语言订阅守卫 `WEBUI_SUBSCRIPTIONS` 只嵌
`useChatRpcSubscriptions` + `useChatApprovals` 两个文件，`grep 'task\.failed' core/src/gateway/events.rs` = 0
⇒ 这类缺口**方向性失明**（E1/E2）。

影响：全部 11 族的终态反馈、舰队/编排运行态、任务列表状态推进。
修法方向（S–M）：把终态名纳入白名单（或给 `EventType` 增加显式改名臂），**同时**把守卫的订阅文件集合扩到
全部真实订阅点，并让断言打在**逐字帧名**上（含兜底臂产物）；`agent.*` 要么给独立顶层名，要么前端改订实际帧名。
禁止只改一侧——只改白名单不改守卫，下次改名仍会静默失效。

### R2 · 左栏只有 4 条硬编码入口，34 条 primary 路由不可见【E1/E2｜P0】

`webui/src/router/nav.ts:134` `PRIMARY_RAIL_PATHS = ['/sessions','/task','/artifacts','/market']`，
`:137` `PRIMARY_SIDEBAR_ENTRY_LIMIT = 6`（新建任务 + 4 路由 + 设置）；
`webui/src/router/sharedRoutes.ts` 中 `nav: 'primary'` 实测 **34** 条。
`groupedNav/workNav` 的唯一消费者是 CommandPalette。

后果：用户点名的 **studio（导演台/场务/工作流/图片生成）、design（设计稿/分层改图/鼠标集群/无限画布）、
computer-use（电脑操作）、fleet、island（3D）全部没有常驻入口**；`/graph` 更是 meta 无 group 无 nav
（`sharedRoutes.ts:154`）⇒ 侧栏与命令面板都取不到，完全孤儿。
真机侧印证：图片生成「入口不可发现」、PPT/Word 在 `/capabilities-hub` 关键词命中 0。

修法方向（M）：左栏改为「可配置常驻 + 更多溢出」而非硬编码常量（竞品 Qoder 0.4.9 已这么做）；
`/graph` 补 meta。注意 `primaryRail.test.ts` 是**硬等式**基线（历史上把「减少」也判红），改判据要同批调整，
不得删测试或加 skip。

### R3 · 工作流族「已实现未接通」【E1/E2｜P0】

`grep -c workflow core/src/gateway/methods.rs` = **0**（项目经理复跑，RC=1）；
`WorkflowEngine` 外部消费者 = 0；接线审计 D 轴自证孤儿（workflow 在列）；
`webui/src/studio/components/StudioWorkflowPanel.vue:21-28` 是固定 6 节点线性 `<ol>`；
`studio/model.ts:827-831` 的 `edges` 无 UI 消费者；`plugin_adaptation.json:252` 自记「生产未启用」。
⇒ 无 DAG、无连线、无编排执行，对外「工作流」宣称不成立。

### R4 · 11 族执行可视化系统性缺「百分比 / 耗时 / 统一取消」【E1 + E2｜P0】

| 族 | 入口 | 真机渲染 | 可发起 | 可视化缺口 |
|---|---|---|---|---|
| 3D | `/island`(折叠 Extras) `/island-game` `/device-twin` | ✅ WebGL 真起 | ❌ 空岛无数据 | 进度/耗时/取消/重试全缺；`Full 3D` 非 button |
| 图片生成 | `/studio` 生成节点 | ✅ | ⚠️ 自相矛盾（R8） | 有 status+失败码+重试，缺 % 与耗时 |
| 图片分层改图 | `/design` + LayerTree | 部分 | ❌ | `media.edit.state` METHOD_NOT_FOUND + 工具栏 `imgEdit:[]` |
| 设计稿 | `/design` | ✅ 工具集完整 | ⚠️ | 缺 %/耗时/取消；i18n/图标/移动适配坏 |
| 鼠标集群 | `/design` presence | ✅ 有 `cursor--stale` | — | **冻结在 stale，无新鲜度反馈**（R15） |
| 无限画布 | `/design` + `/studio` **两套视口** | ✅ 2 canvas | ✅ | 需 Ctrl+wheel，手势不可发现；zoom 上限 2 vs scale 无界 |
| 工作流 | `/studio` 线性 6 节点 | ✅ | ⚠️ | 仅 ready/idle 圆点；`model.ts:247` **有 progress 字段但不渲染** |
| 导演台 | `/studio` | ✅ Camera/DOF/Lighting/Blocking | ⚠️ | **零运行态块**，生成链断 |
| 场务 | `/studio`「虚拟场务」 | ✅ | ⚠️ | **零运行态** |
| PPT | `/capabilities-hub`→OfficeWorkbench | ❌ 不可评 | ❌ | 「步骤」是操作引导非进度，易误读为完成；只有 elapsedMs |
| Word | 同上 | ❌ 不可评 | ❌ | 同上 |
| 电脑操作 | `/computer-use`（无 nav） | ✅ 4 页全渲染 | ❌ 不可评 | 缺步骤列表/%/耗时（有停止 + 失败原因专文案） |

「不可评」原因：Rust core 网关未起（`target/` 空、cargo 属本轮禁用项）+ 无模型凭据 ⇒ 端到端产物落盘未验证。
**但「不可发现」本身已是确证缺陷**，与后端是否可用无关。

### R5 · 默认视觉体验与用户美学目标不符【E1 + E2｜P0（体验）】

两条线的结论必须合起来读，否则会得出错误的「缺主题」判断：

- 主题**已存在**：`webui/src/themes/macaron/`（mtime 2026-11-17，暖米杏 `#f5f1ea` + 淡紫蓝 `#436c9b` +
  24–32px 大圆角 + 28px 毛玻璃）。⇒「缺马卡龙/缺毛玻璃主题」的说法**已过期**。
- 但**不是默认、也未成体系**：`themes/registry.ts:58` `BUILTIN_MODES = new Set(['light','dark','system'])`，
  registry / stores / app 内 `grep macaron` = 0（项目经理复核）。
- 真机量化取样 716 个元素：`backdrop-filter` 非 none 仅 **1/716**；gradient 仅 **5/716**，
  body 是纯灰 `rgb(247,247,248)` 无渐变；侧栏圆角 **0px**、卡片/按钮 **10px**；主按钮高饱和蓝硬对比。
- 体系层：`backdrop-filter` 全仓仅 17 文件、14 处取值 `none`；token 化与硬编码 px 双轨；
  `--radius-card` 跨主题 4→24px（6 倍跨度）；暖色渐变只活在 macaron 内，体系内无。
- 375px 顶栏文字**粘连重叠**（`Save versi`+`Export PNG`、`r21 · 21 opUndo`），5 颗图标按钮渲染成汉字「用」；
  `/studio` 画布提示被挤成 3 词宽竖列、`Reset view` 断字 `Re-set`、控件截断成 `Se`、Yaw 行裁出视口。
- 跨端割裂：控制台浅灰蓝 ↔ 官网纯黑 splash 青绿 ↔ 个人中心/后台暗底文案卡；375 底部导航是平贴不透明条且被 toast 压住。
- **通过项**（不要误报）：中英切换真工作，6 语言菜单，切中文后 `lang="zh-Hans"` 导航全量翻译。

修法方向（M–L）：把 macaron 提为默认（或首启推荐）+ 把毛玻璃/圆角/渐变收进跨主题 token 契约，
而不是逐组件刷样式；同时修 375 顶栏与图标字体回退。

### R6 · 首启连接陷阱：按文档 `npm run dev` 用 IP 打开即全灭【E2｜P0（开发者/生产可达性）】

真机对照实验（直连网关 WS）：无 Origin → OK；同源 `http://127.0.0.1:18793` → OK；
跨端口 IP `http://127.0.0.1:18792` → **403**；跨端口主机名 `http://localhost:18792` → OK。
机制：`pyengine/src/opensquilla/gateway/origin_guard.py:240-246` 跨端口放行**仅限 localhost 主机名**；
`webui/vite.config.ts:87` 的 `/ws` 代理**没有**像 `/api`（:82-84）那样剥 Origin。
⇒ 界面表现为一片 `waitForConnection timed out after 10000ms`，看起来像产品坏了。
另：`webui/playwright.config.ts:19` 的 `uv run opensquilla gateway run`（cwd=仓库根）**exit 2 program not found**
——根目录无 `pyproject.toml`，Python 工程在 `pyengine/`，可用入口是 `pyengine/.venv/Scripts/opensquilla.exe`。
⇒ e2e 的 `MANAGE_WEBUI=gateway` 模式当前不可用（这是门禁/文档缺陷，不是产品缺陷）。

### R7 · 一批 RPC `METHOD_NOT_FOUND` → 面板恒空 + 内部方法名直漏界面【E2｜P0】

真机捕获：`mode.get`、`escalation.pending`、`context.status`、`media.edit.state`、`capabilities.groups`、
`workspace.status`、`sandbox.terminal.spawn`；`/capabilities-hub` 显示 "Registry unavailable"。
一次加载发 **33 个 RPC，其中 ≥5 个必失败**。
双重问题：① 能力面恒空；② 错误文案把内部方法名直接甩给终端用户。
注意分面：本轮只起了 Python 侧车网关，**Rust core 未起** ⇒ 其中哪些属「Rust 侧方法缺席」而非真缺陷，
必须在起齐双引擎后重判（见 §5）。

### R8 · `/studio` 生成态自相矛盾 = 伪完成路径【E2｜P0】

同屏既报 `Submitted generation job jb_5a0e2df038` 又报 `Generation unavailable`，`hasProgress:0`，无耗时/取消。
另一条：红字把**本机绝对路径 + 整句中文**甩给英文用户
（`未找到模型档案：D:\…\.marguerite\models.json（…）`）⇒ 隐私 + i18n 双缺陷。

### R9 · 官网首屏 splash 吃掉主 CTA 点击 = 转化阻断【E2｜P0（官网生产）】

`.splash-lock` `pointer-events:auto` 持续 ≥10s；主 CTA 自身中心 `elementFromPoint` 返回 `VIDEO.splash__video`；
「跳过」3s 后才出现，且仅 55×30px / 12px 灰字。

### R10 · 后台危险操作确认覆盖不完整 + 公开挂载单口令【E1｜P0（生产安全）】

`server/app/admin_static/admin.js` 有 confirm：作废卡/吊销/删除/退款/停码/撤销；
**无 confirm**：额度调整、RPM 写入、试用批量到期、批量发卡、套餐 PUT(:867/:1049/:1179)、资产审核、
SMTP/站点/支付配置保存。`admin_static` 以 StaticFiles 公开挂载，`/api/admin/login` 单口令。

### R11 · APP 端不存在（四端闭环缺端）【E2｜P0（目标缺口）】

`git ls-files` 口径 pubspec / capacitor / podspec / AndroidManifest / build.gradle / Package.swift 全 **0**；
PWA manifest / sw.js / vite-plugin-pwa **0**（真机四路探测均返回 SPA 壳）；
`gui/src-tauri/tauri.conf.json:74-77` targets 仅 `["msi","nsis"]`。
⚠️ `/control/miniapp` 是「生成微信/支付宝小程序」的**生成器**，RPC 已真接通，**不是本产品 App，勿误判为缺能力**。
⇒ 现状只有 Windows 桌面 + Web 控制台 + 官网 + 个人中心 + 后台。这是**目标级缺口**，需用户决定路线（PWA / 跨端壳 / 原生）。

### R12 · 官网档位导出物缺设备维度；已停用价目文件仍公开残留【E1，项目经理已修正归因｜P1】

- `website/license-tiers.json` 全文件 `grep -c max_devices` = **0**，而 `server/app/desktop_license.py:244-246`
  真实执行设备限制、`server/app/account_static/index.html:345-347` 真实渲染
  ⇒ 官网看不到、个人中心突然遇到，购买预期与执行不一致。
- **修正**：`license-tiers.json` 头部自述「只读导出物，由 `scripts/gen-website-tiers.py` 从 DB / `/api/license-tiers`
  生成，禁止手改」，且首档 `price:0` 带 `note:"示例值，待所有者确认"`；
  `website/pro-catalog.json` 头部自述「**已停用：pro.js 不再读取本文件**…不得作为报价或权益来源」。
  ⇒ 不是「两套同时生效的矛盾价目」，而是「**已停用价目文件仍公开可抓** + **导出物含待所有者确认的示例值**」。
  修法不是「统一价格」，而是「移除/网关化已停用文件 + 由所有者确认真实价目后重生成导出物」——**价格属业务决策，需用户拍板**。
- 支付落差：`admin.js:1027` 明写 `PAYMENT_NOT_IMPLEMENTED` 不创建订单，而 `server/app/.../extended.py:406-411`
  仍挂微信 orders/notify，`checkout.html`(539 行)+`activate.html`(536 行，:148 引导沙箱下单) 是完整流程页
  ⇒ 真支付路由暴露但未接通。

### R13 · 协作/鼠标集群走轮询，design 另起传输栈【E1 + E2｜P1】

`webui/src/design/sync.ts:2,9,12`：presence 2.5s 轮询、独处退 8s、5s 心跳，注释自认「走轮询而非 WS」因 RateLimit；
`design/api.ts:65-123` 裸 fetch 不走网关 RPC。真机表现为光标**冻结在 `cursor--stale`**、无新鲜度反馈。
⇒ 与其余族的断网重连语义不一致，且「实时协作」宣称无实时保证。

### R14 · 速度与准确率的可复现实证【E2｜P0（准确率）/P1（速度）】

- 网关日志实测：`squilla_router fallback active … local ML routing is disabled … default-tier routing`
  （`joblib` 缺失）⇒ **本机正跑在默认档兜底路由**，这是「准确率不高」的直接可复现实证，不是猜测。
- `/api/health` **每 ~5s 一次 404**（30s 内 8 次，无退避）；一次加载 33 个 RPC ≥5 必失败（R7）。
- `Reasoning effort` 显示 `Undeclared` ⇒ 用户无法调思考深度。
- 全仓非测试 `setInterval(` **62** 处（轮询面广，是延迟与耗电的结构性来源）。
- 竞品对照直击准确率：Qoder 0.2.3 在 Computer Use **执行前校验截图最新 + 窗口一致**并优化取消/超时；
  我方该前置校验**未取证**（不可评）。

### R15 · 源码卫生与守卫盲区【E2/E1｜P1】

- `webui/src/views/` 实测 **7 个 `.tmpdir` 残留**（`.BrowserCockpitView.vue.30984.*.tmpdir/…vue.tmp` 等，
  同一 PID 30984，疑为编辑器原子写残留）；`find -type f` = 130 vs `ls -1` = 102（**两个口径都对**，差在递归）。
- 5 个旧视图无路由指向：`ChannelsView / OverviewView / SandboxView / SkillsView / UsageView.vue`
  （项目经理复核：`grep` 这三个名字在 `webui/src/router/*.ts` 零命中）。
- 接线棘轮**全绿 ≠ 无债**：本轮 `python scripts/audit-wiring.py` → `WIRING_EXIT=0`、declared=524、
  A0/**B0**/C0/**D3**(dev,recovery,workflow)/E5=2/**F1=4**/F3=1/G 全 0；
  但 `scripts/wiring-baseline.json` mtime **2026-11-10** 早于脚本 11-13，B 轴基线被写成空集
  ⇒ 棘轮「只准减」使该轴对**新增**债务同样失去报警。历史「B 轴 9 条」现值 0，**勿再引用旧数**。
- 跨语言订阅守卫只嵌 2 个文件（R1）。

---

## 3. 项目经理复核后推翻 / 修正的成员结论（3 条）

1. **FleetView「三个名不存在 = 死订阅」归因错误，结论部分成立**。
   `models.changed` 有真实广播点（`core/src/gateway/custom_providers.rs:939/961/1062/1124`、`llm_profile.rs`）；
   `agent.started/stopped` 也有发射点（`orchestrate.rs:357-388`），真因是 `publish_agent_event`(:626-634)
   包成 Status/Done 信封后被兜底臂拍平 ⇒ **2 条死订阅，且与 R1 同根因**。
   意义：R1 的影响面从「任务终态」扩大到「编排运行态」，修一处可解两族。
2. **「两套矛盾价目同时公开」降级并改归因**（见 R12）：pro-catalog 已停用且 pro.js 不再读取；
   license-tiers 是禁止手改的生成物且含「示例值待所有者确认」。属 P1 + 需业务拍板，不是 P0 数据矛盾。
3. **两处数字口径差异，不是缺陷**：`views/` 102（`ls -1` 顶层）vs 130（`find -type f` 递归）——两者都对；
   node v24.22.1（宿主环境声明）vs v24.11.1（成员 shell 实测）——PATH 口径不同。
   另：调研员自纠了一次「退出码经管道取」的违规读数，已用 `set -o pipefail` + 重定向复跑取到权威 `WIRING_EXIT=0`（合规）。

---

## 4. 未消解冲突：`/chat` Send / Enter 静默无效【最高优先待判定】

- **真机观察（E2）**：按钮 `enabled=true`、点击成功，45 个 WS 帧里**无任何 send 类方法**，草稿不清空，
  正文 55 秒恒 551 字符，无错误/无进度/无取消重试。证据 `temp/2026-11-17-runtime-audit/shots/exec2_send_after_click.png`、
  `interact_probe3.json`。
- **静态反证（E1，项目经理亲自复核）**：
  - 前端确有调用：`webui/src/composables/chat/useChatSend.ts:1811`、`:2338` `rpc.call('chat.send', params)`；
  - Python 网关**确有该方法**：`pyengine/src/opensquilla/gateway/rpc_chat.py:566`
    `@_d.method("chat.send", scope="operator.write")`、`scopes.py:293` WRITE_SCOPE；
  - 访客策略**不是拦截而是归一化**：`guest_rpc_policy.py:132-148` 对 `chat.send` 改写 sessionKey 并置 noMemoryCapture；
    但 `:125-128` 在 `guest_owner_id` 缺失/不合法时 **raise GuestRpcPolicyError**；
  - `webui/src/stores/rpc.ts:314-336` `call()` **不会静默 no-op**：未初始化即 throw，未连接则
    `waitForConnection(..., {abortAction:'reject', timeoutAction:'reject'})`。
- **裁决**：「发送完全没接」**被证伪**；「发送已通」**也未被证明**。真机现象成立，但根因未定。
  候选（均需探针区分，不得猜）：① 点击未触达 handler（首启模态/焦点/模式门控）；
  ② 访客身份缺失导致 `GuestRpcPolicyError` 被调用方吞掉；③ sessionKey 缺失使上游早退。
- **下一步判定探针（定向、有界）**：在 `/chat` 注入一次带 instrument 的发送——
  记录 handler 是否进入、`rpc.call` 是否被调用、浏览器 console 全量错误、网关日志中 `chat.send` 与
  `GuestRpcPolicyError` 命中；三选一即可定性。**在此之前不得派「接通 chat.send」的施工单**（会去修一个不存在的问题）。
- 无论根因为何，**「静默失败、无任何用户可见反馈」本身已是确证的 UX 缺陷**，可独立立项。

---

## 5. 不可评 / 未覆盖（诚实清单）

**不可评（缺前提）**
- Rust core 网关未起（`target/` 空、本轮禁 cargo）⇒ 桌面端真实后端、PPT/Word/电脑操作/Terminal 端到端、
  产物落盘、R7 中哪些方法属 Rust 侧缺席，全部未验证。
- 无模型凭据 ⇒ 生成/改图/视频产物质量与准确率未测。
- 个人中心/后台深水区需 FastAPI + 凭据 ⇒ 只取证静态页与前端逻辑。
- 7/8 竞品信源未抓取（`docs.trae.cn`、`changelog.qoder.cn/cli`、`/qoderwake`、`qoder.cn/pricing`、
  腾讯云 2781219、`trae.cn/changelog`）；已抓的 `changelog.qoder.cn/app` 单页返回 123,933 单元噪声，
  重抓须限定抽取范围。
- 视觉守卫阈值正文未读（check-webui-colors/motion/radius、check-theme-contract/differentiation/scope、
  check-cross-surface-tokens、audit-contrast.mjs）；`Icon.vue` 无 `stroke-width` 字面 ⇒ 图标线宽不可评；
  `--app-dock-blur` 定义/消费文件未定位 ⇒「底部悬浮模糊导航」只确认 token 存在。
- 所有「通过/现值」门禁数字（60 项 / 76 用例 / e2e 60 spec GREEN 17）本轮未复跑，沿用文档标 **E0**（边界：均为文档转述值，未覆盖本轮实测，不作为现状结论）。

**取证伪影（不得当产品缺陷）**
- 官网 `404.html` 表现被 Python 默认 404 掩盖；`/admin/shared-ui.css` 404 经核对是成员托管路径与
  `server/app/main.py:611` 挂载不一致，**非产品缺陷**。

**未覆盖**
- `/tactics /ops /harness /team-board /review /knowledge /device-twin /pet /ssh-collab` 等 18 条路由未逐条真渲染；
  断网离线、长任务中断续跑、审批弹窗实机、真实下单激活流、视觉回归基线均未做。

**并发热区（引用前需重 stat）**
- `assertion-weakening-allowlist.json`(11-17 15:18)、`design-authority-baseline.json`(11-17 09:32) 今日在写；
  工作树 1490 条脏路径；18791 端口被并发会话 node.exe(PID 7488) 占用，成员未触碰。

---

## 6. 竞品差距与 OSS 候选

**竞品差距 Top5**（信源：`changelog.qoder.cn/app` 抓取成功；其余 7 条不可评）
1. 侧栏自定义 + 「更多」溢出（0.4.9）→ 解 R2。
2. 统一「任务监控」面（0.4.9/0.5.11：视频生成状态、可恢复侧边任务、产出按修改时间排序）→ 解 R4。
3. 「需要我」聚合待响应 + 可直接处理审批（0.5.1）→ 解审批只在 chat 面、各族各自 `approved` 布尔。
4. Computer Use 执行前校验截图最新 + 窗口一致、优化取消/超时（0.2.3）→ 直击 R14 准确率。
5. 一次性 Credits 确认、授权不自动延续到后续消息（0.5.6）→ 我方缺用户侧一次性授权语义。

另 8 条已摘待评：交互式可视化 0.4.7、站点设计画布+标注提改 0.5.5、Word/Excel 打开-编辑-保存闭环 0.5.5/0.5.1、
PPT 模板封面预览 0.5.7、批注 0.3.18、灵动岛顶部进度 0.4.9、产物独立窗口 0.1.6、下一步推荐 0.5.11。

**OSS 候选 Top5**（GitHub API 实测，查询日 2026-11-17；未 clone / 未装依赖）
| repo | ★ | 许可 | 活跃度 | 解什么 |
|---|---|---|---|---|
| `excalidraw/excalidraw` | 135,843 | MIT | 当日 | R13 双视口分叉 + 画布天花板 |
| `langchain-ai/langgraph` | 45,056 | MIT | 当日 | R3 工作流编排语义与执行 |
| `mrdoob/three.js` | 118,719 | MIT | 当日 | 3D 族可视化（已是同类，增量最省） |
| `trycua/cua` | 32,473 | MIT | 当日 | 电脑操作画面与操控 UX |
| `dolanmiu/docx` | 6,003 | MIT | 昨日 | Word 产物闭环 |

**不推荐 / 需法务拍板**：`Flowise`（55,574★ 但 **archived** + NOASSERTION）、`tldraw`（51,452★ NOASSERTION 自定义商用许可）、
`n8n`（210,708★ fair-code，不适宜嵌入）、`microsoft/OmniParser`（25,629★ **代码 CC-BY-4.0 + 权重另有条款**）。
已核但星数较低：`google/model-viewer` 8,341★/Apache-2.0（适合 `/device-twin`，该页自述「教学模拟，未连真实设备」）、
`xlang-ai/OSWorld` 3,265★/Apache-2.0、`simular-ai/Agent-S` 12,992★/Apache-2.0、
`UI-TARS` 11,695★/Apache-2.0 但 last push **2026-01-27**。
`PptxGenJS` 6,391★/MIT 但 last push **2025-11-28**（约一年未动）⇒ PPT 侧采纳需评估维护风险。
纪律：**代码许可 ≠ 权重许可**，逐 revision 核模型卡；不得把竞品营销数字当我方收益。

---

## 7. 下一阶段施工建议（批次与文件所有权，避免并发互相覆盖）

前置：先做 §4 的判定探针（阻塞 B1）。所有批次**不得**放宽基线 / 删测试 / 加 skip；改硬等式基线要同批写明日期与原因。边界：本节均为施工建议，未覆盖实现与验证，落地前需逐项取证。

| 批次 | 范围 | 主责文件（互不重叠） | 验收 |
|---|---|---|---|
| **B0 判定探针** | chat.send 静默失败定性 | 只读 + 临时探针脚本，不改产品码 | 三选一定性 + 退出码 |
| **B1 事件面** | R1：终态名 + `agent.*` 帧名 + 守卫扩面 | `core/src/gateway/events.rs`、`orchestrate.rs::publish_agent_event`、`webui/src/composables/useSessionListSubscription.ts`、`views/FleetView.vue` | 逐字帧名断言（含兜底臂）+ 真机收到终态推送 |
| **B2 可发现性** | R2：左栏可配置 + 溢出、`/graph` meta、能力关键词可搜 | `webui/src/router/nav.ts`、`sharedRoutes.ts`、`App.vue` 左栏、`primaryRail.test.ts` 判据 | 11 族均有常驻或溢出可达入口 |
| **B3 执行可视化** | R4：统一进度/耗时/取消契约 + 各族接入 | `webui/src/studio/*`、`capabilities/packs/OfficeWorkbench.vue`、`views/ComputerUseView.vue`、`views/FleetView.vue` | 每族有 %/耗时/取消/失败原因；`model.ts:247` progress 真渲染 |
| **B4 视觉体系** | R5：macaron 默认化 + token 契约 + 375 顶栏/图标 | `webui/src/themes/*`、`design/*`、`styles/*`、顶栏组件 | 取样 backdrop-filter/gradient/radius 达标；375 无重叠 |
| **B5 连接与错误面** | R6/R7/R8：vite `/ws` 剥 Origin、e2e 网关入口修正、错误文案脱敏与 i18n、studio 矛盾态 | `webui/vite.config.ts`、`webui/playwright.config.ts`、错误呈现组件、`studio` 生成态 | IP 访问可连通；无内部方法名/本机路径/中文直漏 |
| **B6 官网与后台** | R9/R10/R12：splash 不吞 CTA、危险操作确认补全、已停用价目文件处置、设备维度导出 | `website/*`、`server/app/admin_static/admin.js`、`scripts/gen-website-tiers.py` | CTA 首屏可点；危险写操作全 confirm；价目需用户确认后重生成 |
| **B7 工作流与协作** | R3/R13：DAG 编排接通、presence 走 WS | 引擎侧 workflow 方法面 + `studio/StudioWorkflowPanel.vue`、`design/sync.ts`、`design/api.ts` | 有 DAG 与执行态；光标有新鲜度反馈 |
| **B8 速度与准确率** | R14：router fallback 修复（joblib 依赖）、health 404 退避、RPC 失败收敛、Computer Use 前置校验 | 路由/依赖声明、健康检查调用点、computer_use 前置校验 | fallback 日志消失；404 有退避；前置校验有取证 |

需用户拍板（非施工可解）：① APP 端路线（PWA / 跨端壳 / 原生）；② 真实价目与设备限制策略；
③ 支付是否接通真实渠道；④ 后台鉴权是否升级（当前单口令 + 公开挂载）；⑤ OSS 采纳的法务边界（tldraw / OmniParser 权重）。

---

## 8. 本轮风险与已执行的处置

1. **证据外泄风险（已处置）**：成员指出 `artifacts/` 并非全忽略——`.gitignore:297-303` 用
   `!/artifacts/**/*.log`、`!/artifacts/**/*.png` 把日志与截图重新纳入，17MB 证据会被并发会话 `git add -A` 顺走。
   项目经理裁决**移址不提交**：整目录 `mv` 至 `temp/2026-11-17-runtime-audit/`，
   `git check-ignore -v` 命中 `.gitignore:171` `/temp/`，`git status --porcelain | grep -c` = 0 双口径确认。
   未删证据、未改 `.gitignore`、未 commit。真机报告 §证据根与 §纠正条已同步更新。
2. **移动靶风险（未消除）**：工作树 1490 条脏路径 + 并发会话在写（18791 端口占用、两个基线文件今日在写）
   ⇒ 本轮所有静态结论引用前需重 stat；任何权威门禁读数必须在**冻结树**上取，本轮按约束未跑（边界：静态结论均为快照转述，未覆盖冻结树实测）。
3. **进程卫生（已确认）**：成员起的 5 个进程全部停止并验证（18792/18793/18795/18796/18797 → FREE；边界：仅限这 5 个成员进程，并发会话进程未覆盖），
   并发会话 18791 未动；隔离性核验通过（隔离 config/data/home 内 0 文件，未读写真实 `~/.marguerite`，
   界面所示 provider 来自源码内置默认而非用户凭据）。
4. **结论保质期**：本台账是 2026-11-17 快照。R1/R2/R3/R5 的 path:line 已由项目经理当日复核；
   其余成员结论按 E1/E2 标注引用，施工前需重新定位（行号会随并发改动漂移）。