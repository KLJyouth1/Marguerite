# Marguerite Chrome 扩展（稳定解压目录）

> 两个互相独立的 MV3 扩展：管理员版 `superbrain/`（0.4.2）与用户版 `assistant/`（0.1.2）。
> **版本号、本文件登记、可分发 zip 的 SHA-256、官网下载页四处必须一致**，
> 由 `node extensions/tests/verify-distribution.cjs` 机械核对，任一处漂移即非零退出。

## 两个扩展，两个用途

| 目录 | 版本 | 连接目标 | 用途 |
|---|---|---|---|
| `superbrain/` | 0.4.2 | 管理员后台 + 服务器 `https://marguerite.gxggm.com/api/superbrain/*` | 超脑值班终端：状态、告警确认、kill-switch、审批入口、晨报摘要；0.3.0 起拆成分层架构并新增值班大屏与工具栏弹窗；0.4.0 新增操控台（能力卡 + 动作台 + 浏览器助理）；0.4.1 起 owner-only 动作在没有管理台标签页时先禁用并说明原因（契约 `auth` 字段）；0.4.2 起 AI 回复结构化渲染（结论加粗 / 列表 / 下一步动作行），服务端对话快照同时注入财务、网关用量、防御实测与官网页面聚合 |
| `assistant/` | 0.1.2 | 官网/个人中心 `https://marguerite.gxggm.com/api/superbrain/user/*` | 用户侧栏助手：套餐、下载、设备授权与 MCP 接入说明；0.1.2 起 AI 回复结构化渲染，服务端人设改为「打开页面给按钮、不背能力清单」 |

两套扩展的 `host_permissions` 都只有 `https://marguerite.gxggm.com/*`，不读取其他站点。
两套扩展的界面文案都抽成了词条表（`i18n.js`），默认中文、可切英文，不新增第三语言。

## 权限与暴露资源（逐条复核，2026-12-13）

判定口径：每条权限都要能指到具体调用点；指不到的一律移除。

### 用户版 `assistant/`

| 声明 | 调用点 | 说明 |
|---|---|---|
| `permissions: sidePanel` | `background.js`：`chrome.sidePanel.setPanelBehavior` / `chrome.sidePanel.open` | 工具栏图标打开侧栏 |
| `host_permissions: https://marguerite.gxggm.com/*` | `assistant.js`：`chrome.tabs.query({url})` 与读取当前标签页 `url`；`content_scripts.matches` | 没有它就看不见标签页 URL，也就选不出站点页做同源桥 |
| `web_accessible_resources` | **无（已整段移除）** | 用户版页面侧不引用任何扩展资源（`chrome.runtime.getURL` 全仓 0 处） |

- 已移除 `storage`：`assistant/` 四个源文件里 `chrome.storage` 0 处调用。语言偏好改写扩展页面的 `localStorage`
  （`i18n.js`），不需要权限，也不会写站点页面的存储。
- `chrome.tabs.create` / `sendMessage` / `action.onClicked` / `runtime.getManifest` 都不需要额外权限，未声明。

### 管理员版 `superbrain/`

| 声明 | 调用点 | 说明 |
|---|---|---|
| `permissions: storage` | `background.js`、`sidepanel-muse.js`、`options-muse.js`、`content-scripts/content.js`（`storage.local` / `storage.session`） | 回执、缓存、能力开关与通知策略、设备标识、语言偏好 |
| `permissions: alarms` | `background.js`：`chrome.alarms.create` + `onAlarm` | 每分钟心跳轮询 |
| `permissions: notifications` | `background.js`：`create` / `onClicked` / `clear` | 桌面通知（受静默时段与去重策略约束） |
| `permissions: sidePanel` | `background.js`：`chrome.sidePanel.setPanelBehavior` | 工具栏图标打开侧栏 |
| `host_permissions: https://marguerite.gxggm.com/*` | `sidepanel-muse.js`：`chrome.tabs.query({url: …/admin/*})`；`content_scripts.matches` | 找已登录的管理台标签页做同源代跑 |
| `web_accessible_resources` | `content-scripts/content.js`：`chrome.runtime.getURL("media/mallow-*.png")` | 页面挂件的头像。已从 `media/*.png` × 全站收敛为 **4 个具体文件 × 站点根 `https://marguerite.gxggm.com/*` + `use_dynamic_url: true`**（`minimum_chrome_version` 随之从 116 提到 117） |

- 没有声明 `tabs`：`tabs.create` / `sendMessage` / `action.setBadgeText` 都不需要，标签页 URL 靠上面的站点权限可见。
- `navigator.clipboard.writeText`（复制设备标识）不需要权限，失败时界面给出手动复制提示。
- **为什么 `web_accessible_resources.matches` 不能写 `/admin/*`**：真实 Chromium 148 把它判为非法 match pattern，
  **整包拒载**（扩展根本装不上，不是只影响资源暴露）。CDP `Extensions.loadUnpacked` 的报错原文：
  `Invalid value for 'web_accessible_resources[0]'. Invalid match pattern.`
  同一份 manifest 的 `content_scripts[0].matches` 写 `/admin/*` 是合法的，只有
  `web_accessible_resources` 的 matches 受这条限制；实测站点根 `https://marguerite.gxggm.com/*`
  是浏览器唯一接受的形态（`/admin/*`、`/admin/`、`/admin*`、`/admin/x`、`/*/admin/*`、
  `https://*.gxggm.com/admin/*`、带 `:443`、`http://…`、`/*#*` 全部被拒）。
- **那「只有管理台拿得到资源」的意图怎么保**：`use_dynamic_url: true` 让资源 URL 每次会话随机生成
  （主机名是 UUID，站点页面猜不到），只有注入到 `/admin/*` 的内容脚本能经 `chrome.runtime.getURL` 拿到它；
  站点页面按「扩展 ID + 资源路径」去猜的静态路径会被浏览器真实拒绝
  （控制台原文：`Denying load of chrome-extension://<扩展 ID>/media/mallow-idle.png. Resources must be
  listed in the web_accessible_resources manifest key in order to be loaded by pages outside the extension.`）。
  真实运行时取证见 `node extensions/tests/chrome-runtime.cjs`（fact4 / fact5）。

## 包内死文件（早期构建产物）

判定口径是**机械可达性分析**（不是肉眼粗扫）：从 manifest 声明的入口出发求闭包，闭包之外即死文件。

- 起点：`icons.*`、`action.default_popup` / `default_icon`、`side_panel.default_path`、
  `options_page` / `options_ui.page`、`background.service_worker`、`content_scripts[].js` / `.css`、
  `web_accessible_resources[].resources`，外加浏览器自己要读的 `manifest.json`。
- 引用边：HTML 的 `src=` / `href=`；JS 的 `import … from "./…"`、`import "./…"`、`import("./…")`、
  `importScripts("…")`、`chrome.runtime.getURL("…")`、`new URL("…", import.meta.url)`；CSS 的 `url(…)`；
  另加一条保守兜底 —— 文本里任何能解析成包内真实文件的路径 token（接住 `FRAMES` 表这类间接引用）。
  兜底只会多认活文件，不会把活文件误判成死文件。
- 检测器：`extensions/tests/lib/harness.cjs` 的 `analyzePackageDeadFiles`；两版各一个 `dead-files` 场景，
  断言名与语义见 [`extensions/tests/README.md`](tests/README.md)。

### 当前基线（2026-12-14 实测，0.4.0 操控台接入后复测）：两版均为空

| 包 | 包内文件数 | 可达 | 死文件 |
|---|---|---|---|
| `assistant` | 18 | 18 | **0**（基线为空 = 不许有死文件） |
| `superbrain` | 33 | 33 | **0**（基线为空 = 不许有死文件） |

**已清理（2026-12-14）**：管理员版原先有 9 个死文件——发布目录里混进的早期 WXT 原型
`extension/.output/chrome-mv3/` 构建产物（`popup.html` 整座「岛」：它自己 + 它引用的
`chunks/popup-*.js` / `chunks/modulepreload-polyfill-*.js` / `assets/popup-*.css`；另外两个
无人引用的 `chunks/options-*.js` / `chunks/sidepanel-*.js` 与 `assets/options-*.css` /
`assets/sidepanel-*.css`；以及图标来源说明文档 `icon/README.md`）。发布版的 `sidepanel.html` /
`options.html` 已被手工重写成用 `sidepanel-muse.js` / `options-muse.js`，manifest 也**没有**
`action.default_popup`，所以它们从任何入口都不可达。经用户批准后已从包内删除，
`DEAD_FILE_BASELINE` 同步清空为 `[]`，包内现在必须 **0 死文件**。

**以后若又要登记死文件（基线只许收缩）**：

1. 从包里删除对应文件；
2. 同步从 `extensions/tests/superbrain.harness.cjs` 的 `DEAD_FILE_BASELINE` 删掉对应条目
   （留着会触发 `deadFileBaselineEntriesStillDead` 转红）；
3. `node extensions/tests/verify-distribution.cjs --pack` 重打包，把打印出来的登记块贴回本文件；
4. 更新官网下载页登记的 SHA-256，再跑 `node extensions/tests/verify-distribution.cjs` 与
   `node extensions/tests/run.cjs` 复核。

棘轮：基线之外出现任何新死文件 → `deadFilesWithinBaseline` 立刻转红；基线不许写成通配。
两版基线都为空时，这条断言等价于「包里不许有任何一个死文件」。

## 多屏与分层（0.3.0 起）

管理员版从「侧栏单体脚本」拆成 `lib/` 六个 ES 模块，并新增两个界面：**值班大屏**（独立窗口）与**工具栏弹窗**。
**没有新增任何权限**：`chrome.windows.create` 与 `action.default_popup` 都不需要权限，`sidePanel` 权限原样保留。

### 分层模块（`extensions/superbrain/lib/`）

| 模块 | 职责 | 对外 API（签名级） |
|---|---|---|
| `contract.js` | 拉取 `/capabilities` → `chrome.storage.session` 缓存（TTL 5 分钟）→ 手写形状校验 → 版本比较 → 降级到内置默认契约 | `loadContract({call, storage, now, force})`、`validateContract(raw)`、`compareVersion(a,b)`、`isSupportedVersion(v)`、`actionOf(contract,type)`、`approvalOf(contract,tier)`、`actionLabel(action)`、`actionImpact(action)`、`topAction(contract,supported)`、`contractLabel(result)` |
| `api.js` | token 直连与页面同源代跑收敛成一个 `call`；失败统一落回**既有 7 级错误分级**（`err.*` / `net.*` 词条键） | `call(method, path, body, opts)`、`bridge(type, payload, signal)`、`bridgeRoute(method, path)`、`bridgePayload(route, body)`、`siteJson(path)`、`normalizeStatus(raw)`、`levelOfStatus(status, code)`、`errorMeta(level)`、`errorCardHtml(res, retryOp)`、`readToken()`、`readDeviceId()`、`escapeHtml(v)` |
| `store.js` | 极小可订阅状态仓库 + 纯函数选择器（界面只读 store，缺数据返回 `null`/空数组） | `createStore(initial)`、`selectKpis`、`selectTriage`、`selectProbeHeat`、`selectProbeUptime`、`selectAlertTrend`、`selectDueBacklog`、`selectTopology`、`selectAbnormalTimeline`、`selectTopAlert`、`selectReceipts`、`fmtTime(iso)` |
| `actions.js` | 动作总线：`plan → stage → approve → execute → evidence → receipt` | `createActionBus(opts)`、`plan`、`stage`、`approve`、`execute`、`judge`、`receipt`、`run(bus, type, target, approvalInput)`、`loadReceipts(storage)`、`setContract(bus, contract)`、`SUPPORTED_ACTIONS` |
| `charts.js` | 纯 SVG 图元：sparkline / 柱状 / 面积 / 热力条 / 环形 / 时间线 / 拓扑；不引第三方库 | `sparkline`、`bars`、`area`、`heatstrip`、`donut`、`timeline`、`topology`、`prefersReducedMotion()` |
| `ui.css` | 设计令牌（逐字取自 `brand/web/marguerite-tokens.css` 的 `--mq-*`）+ 三个新界面骨架（大屏 / 弹窗 / 操控台） | — |
| `snapshots.js` | 三张只读快照的归一化与分诊（防御 / 证据链 / 模型预算）；字段名逐字取自服务端，缺字段一律 `null`，不补 0 | `normalizeDefense(raw)`、`normalizeEvidence(raw)`、`normalizeModels(raw)`、`defenseTriage(d)`、`evidenceTriage(e)`、`modelsTriage(m)`、`budgetRatio(used, limit)` |
| `cards.js` | 三张能力卡的 HTML 渲染（操控台与值班大屏**共用同一份实现**，不各写一遍） | `defenseCardHtml(d)`、`evidenceCardHtml(e)`、`modelsCardHtml(m)`、`emptyBox()`、`loadingBox()` |

### 契约、降级与审批分级

- 契约端点 `GET /api/superbrain/capabilities`、时序端点 `GET /api/superbrain/status/series?hours=24` 由服务端另行补齐；
  **服务端没上线时客户端优雅降级**：契约不可达 / 形状不合法 / 版本高于本端支持版本，一律回落到内置默认契约，
  页头如实标注「契约 vN（内置默认）」；时序区块如实显示「暂无数据」，**不编数字**。
- **线上现状（2026-12-15 实测）**：契约 / 时序 / 防御快照 / 模型快照 / **证据链快照**五个端点都已上线并返回 200。
  证据链曾因服务端审计库默认路径（`/opt/marguerite-server/audit.db`）落在 systemd 只读区而 500
  （`sqlite3.OperationalError: unable to open database file`），已用 systemd drop-in 把
  `SUPERBRAIN_AUDIT_DB` / `SUPERBRAIN_EVIDENCE_EXPORT_ROOT` 指到 `/var/lib/marguerite-site/`
  修复（不动 `/etc/marguerite-site.env`、不放宽 `ProtectSystem`）。
  审计库是新建的，所以 `chain.ok=true`、`recent_events` 为空——链条里只有后续新写入的事件。
  `/evidence/chain/verify`、`/retention/policy`、`/incidents/export` 仍是 owner 会话专属（扩展 token 401），
  扩展只走 `owner_or_extension` 的 `/evidence/snapshot`。
- **用户版后端（2026-12-15 实测并补齐）**：`assistant` 0.1.2 的内容脚本会调
  `GET /api/superbrain/user/account` 与 `DELETE /api/superbrain/user/history`，而线上 `user_api.py` 落后本地一代、
  这两条路由不存在（实测 404，账号面板与「清空历史」在生产上是坏的）。已把本地 `user_api.py` 部署上线
  （备份 → sha 校验 → `py_compile` → `import app.main` → 重启 → 健康），五条用户端点匿名全部 **401**（不再是 404），
  管理员端三项快照回归 200；`WEBSITE_DIR` 已配置且事实真源（`license-tiers.json` / `campaigns.json` /
  `mcp.html` / `download.html`）都在官网目录里，对话的事实块读得到真源。
  依赖核对：线上 `multitenant/api.py` 的 `me_overview` / `current_identity` 与本地逐字节一致。
- 审批方式按契约 `tiers` 决定：`read` 免批、`write` 单次确认、`write_high` 与 `browser` **打字确认**
  （必须逐字输入动作 type 才发请求）；客户端另有地板，契约把高危动作标成只读也不认。
- 成功路径必须带外部副作用证据（契约动作声明的 `evidence` token 或响应里的 `evidence.kind`）；
  只有回读、没有证据的一律记「未变更」，不许用回读冒充已执行。
- 回执写进既有的 `sb.receipts`（同一形状、同一 20 条上限），侧栏回执列表与新界面是同一份数据。

### 值班大屏（`dashboard.html` + `dashboard.js`）

- 入口：侧栏页头「打开值班大屏」与弹窗「打开大屏」，都走
  `chrome.windows.create({ url: chrome.runtime.getURL("dashboard.html"), type: "popup", width, height })`。
- 内容：KPI 磁贴（未确认告警 / 待升级 / kill-switch 模式 / 防御实际模式 / 探针在线率 / 最近一次巡检）、
  探针在线率热力条、告警创建 vs 已确认柱状、待升级积压面积图、服务↔探针拓扑、异常时间线、最近回执、版本与契约号。
- 分诊优先：正常项折叠、异常项（含「读不到数据」）展开。
- 数据来自既有只读端点 + 新的 `/status/series`；拓扑只画数据里真有的关联（探针自己声明的 `service`），不按名字猜。
- 时序端点缺失时：热力条 / 柱状 / 面积三个区块如实显示「暂无数据」；
  KPI 的「探针在线率」优先取时序桶，时序没有时回落到 `/extension/status` 里的 `probes`（真实读数，不是编的）。

### 工具栏弹窗（`popup.html` + `popup.js`）

- `manifest.json` 的 `action.default_popup = "popup.html"`（`default_title` 保留）。
- 内容：状态灯一行 + 最紧急一条告警 + 三个入口（打开侧栏 / 打开大屏 / 打开管理台）+ 一个最高优先级动作
  （契约 `actions` 声明顺序里第一条扩展自己支持执行的动作，按 tier 走审批）。

### 侧栏接入方式

侧栏本身（`sidepanel-muse.js`）**没有被重写**：它只多了一个「打开值班大屏」按钮与对应的
`chrome.windows.create` 调用。新界面走 `lib/`；两边共用同一套 7 级错误分级的词条键（`err.*` / `net.*`），
内容脚本新增两条只读桥消息（`sb:page-capabilities`、`sb:page-series`）供无 token 时同源代跑。

## 操控台：能力卡 + 动作台 + 浏览器助理（0.4.0 起）

第三个界面 `hub.html` + `hub.js`（独立窗口，模块脚本，全部走 `lib/` 分层）。
入口三处：侧栏页头「打开操控台」、弹窗「打开操控台」、大屏页头「操控台」，
都走 `chrome.windows.create({ url: chrome.runtime.getURL("hub.html"), type: "popup" })`——**没有新增任何权限**。

### 只读能力卡（聚合）

| 卡片 | 端点 | 读不到时 |
|---|---|---|
| 防御快照 | `GET /defense/snapshot` | 端点缺失 → 「暂无数据」；`connected:false` → 「未接通」（或服务端给的说明） |
| 审计证据链 | `GET /evidence/snapshot` | 同上；链校验不过时如实显示断裂位置 |
| 模型与预算 | `GET /models/snapshot` | 同上；预算占比只在两侧数字都在时才算 |

三张卡在值班大屏上有同一份区块（同一套 `lib/cards.js`），大屏与操控台不会各写一遍。
端点全部是 `owner_or_extension` 的**只读**通道（`defense` / `evidence` 的原始路由只认 owner 会话，扩展 token 进不去）。

### 动作台（操控能力）

- 只列**契约声明、且扩展支持执行**的动作（`lib/actions.js` 的 `ACTION_ROUTES` 白名单）；
  契约里有、扩展不支持的（例如 `cleanup`：要填服务端白名单目录，扩展不给自由文本入口）只渲染说明、不给执行按钮。
- 审批方式按契约 `tiers`：`read` 免批直接跑、`write` 单次确认、`write_high` / `browser` **打字确认**
  （必须逐字输入动作 type）；未过审批前**一个请求都不发**。
- 对象从真实数据里选：`ack_alert` 取未确认告警、`false_positive` 取根因、`unban` 取防御快照里的生效封禁；
  没有可选对象时按钮禁用并说明原因。
- owner-only 的写端点（`/tokens/revoke-all`、`/defense/unban`）直连会 403，
  此时按既有口径**回落页面同源代跑**（管理台会话 + CSRF）；`unban` 的审批人由服务端从已认证身份推导，客户端不带 `approver`。
- 成功与否只看外部副作用证据：服务端明说 `changed:false`、或响应里没有证据字段（`unbanned` / `revoked_count` /
  `false_positive` / `escalated` / `evidence.kind`）一律记「未变更」，不许用回读冒充已执行。

### owner-only 动作：没有管理台标签页时先禁用并说明原因（0.4.1）

线上端到端实测发现的问题：契约把 `run_probe` / `escalate_due` / `revoke_tokens` / `unban` 声明成可执行动作，
但这些端点**只认 owner 会话**（`/agent/actions/read`、`/alerts/escalate-due`、`/tokens/revoke-all`、
`/defense/unban` 都是 `require_roles("owner")`），扩展 token 直连只会拿到 401/403。
0.4.0 把它们渲染成「只读动作，无需审批」，点下去才失败——先让人以为能用、点了才报错，不许再有。

0.4.1 的做法：

- 契约每个动作新增可选字段 `auth`（`owner_or_extension` 可直连 / `owner` 需管理台页面同源代跑）。
  服务端由 `capabilities_api.OWNER_ONLY_ACTIONS` 单一真源生成，测试拿它与**真实路由的鉴权依赖**逐条对账：
  有人把端点收紧却忘了同步清单即判红。
- 扩展按 `auth` 决定：`owner` 且当前没有管理台标签页（`chrome.tabs.query({ url: ADMIN_TAB_PATTERN })` 为空）时，
  按钮**先禁用**并在动作行写明「需要先打开管理台标签页」；有管理台标签页时标注「经管理台页面代跑」。
  浏览器助理同理：没有管理台页面时先说明「助理在已登录的管理台页面上运行」。
- 契约没带 `auth` 的老网关回落到本地表 `CONSOLE_ONLY_ACTIONS`（内置默认契约也走这条）。
- 审批闸之外再加一道：`openApprove` / `execute` 复核一次，没有管理台标签页时**一个请求都不发**。
- **这条判定的边界（如实写明）**：只看「有没有管理台标签页」（与 `lib/api.js` 的桥路径判定完全同一句
  `chrome.tabs.query({ url: ADMIN_TAB_PATTERN })`），**不探测该页面的登录态**——标签页开着但 owner 会话已过期时，
  动作仍可点，点了会如实报「需要登录」。不额外发探测请求是有意的取舍：多一次往返换不来更强的保证，
  反而会让每一轮刷新都慢一截。

### 对话质量：快照聚合 + 结构化渲染（0.4.2 / 0.1.2）

2026-12-15 用户实测截图判出的两类坏答法，根因都在服务端与渲染层，不在模型：

- **超脑助手「只会说不知道」**：`/api/superbrain/agent/chat` 原先只注入 6 个字段的薄快照，
  管理台页面明明展示着成交趋势、余额、订单数与安防态势，模型却看不到，只能答「做不到，把数据发我」。
  现在 `agent_api.py` 在每轮对话时额外注入四个只读区块（取不到就整体省略，绝不给空壳）：
  `财务与运营`（订单/组织/用户计数与金额，口径逐字对齐管理台「商业概览」）、
  `网关用量近30天`（请求数、token、结算与模型 Top5）、`防御实测`（封禁/锁定/事件计数）、
  `官网页面清单`（顶层 `*.html` 路径 + 标题，缓存 10 分钟）。
  人设同步禁止「快照里有数据却让管理员手动喂」的答法。引用溯源新增三个来源：
  商业概览、安防指挥台、官网页面清单（财务/防御按嵌套聚合值精确对账，官网按页面路径对账）。
- **用户版助手拒绝它能做的事**：「打开百度」被答成「我没能力访问浏览器」，其实给一个
  `open_url` 动作按钮即可（用户点击后由扩展打开）。人设现在点名要求：打开/前往类请求
  照常给 ACTIONS 按钮；做不到的部分一句话说明并把能做的部分给出来；禁止把能力清单原样背给用户。
- **纯文本墙**：两版的气泡原先 `textContent` 一坨。现在 AI 回复走轻量结构化渲染
  （`renderRich`：首行「结论短语 —」加粗、连续「- 」行合成列表、「下一步：」独立动作行），
  内容仍全部 `textContent` 注入，不引入任何 HTML 解析；用户与系统气泡保持纯文本。
  夹具新增 `chatRichStructure`（两版）与 `chatMeBubbleStaysPlain`（管理员版）断言。
- **线上复验（2026-12-15 23:3x 实测，一次性 token 用完即吊销）**：真实 Chromium 加载 0.4.2 解压目录打生产网关——
  问「财务健康速览」答出快照真实数字（订单 7 全部 paid、有效权益 7、活跃试用 8、对账 ok 差异 0 条），
  并主动指出「7 单已付金额为 0，收款链路可能没入账」给出查回调日志的下一步；问「官网有没有 MCP 页」
  直接列出 `/mcp.html`、`/mcp-apply.html`、`/mcp-claim.html` 三个页面并挂「官网 · 页面清单」来源。
  两答均为结构化气泡（列表 + `.next` 动作行），控制台零报错。截图里那两类「做不到 / 把数据发我」不再出现。

### 浏览器助理（页面内动手）

| 步骤 | 实现 | 硬规矩 |
|---|---|---|
| 观察 | 内容脚本 `sb:page-observe` | 只列**可见**的可交互元素（上限 60）；密码框标 `secret`、不带值、选项直接禁用 |
| 计划 | `lib/actions.js` 的 `page_observe` / `page_click` / `page_fill` | 这三条是**扩展本地登记**的（契约 v1 没有浏览器动作），界面如实标注「本地登记」 |
| 审批 | `browser` 档 → 打字确认 | 逐字输入 `page_click` / `page_fill` 之前不发出任何消息；打错不执行、且不重置已选项 |
| 执行 | 内容脚本 `sb:page-act` | 执行时**重新解析路径并核对指纹**，对不上就 `STALE` 拒绝；禁用元素不点；密码框不碰；会跳转的控件立即应答并标 `navigating` |
| 验证 | `page_changed` 证据 | 前后各取一次页面读数（URL / 标题 / DOM 规模 / 焦点 / 值 / 禁用 / 选中 / aria-pressed / 文本），任一字段变了才算已执行 |
| 回执 | 与侧栏同一处 `sb.receipts` | 观察（只读）**不写回执**，免得把真正的操作回执挤掉 |

### 多屏联动

- 任何界面写下回执，`chrome.storage.onChanged` 广播 `sb.receipts`，值班大屏与操控台的回执区跟着重画。
- 值班大屏每 60 秒**静默**自刷一次（不打「读取中」，旧读数留到新读数回来再换）；页面不可见时不刷。

### 门禁

- 夹具新增三个场景 `hub` / `hub-degraded` / `assistant` 与两条故障注入
  `hub-snapshot-shape`（快照 `status` 形状被破坏，卡片必须如实反映）、`assistant-act-nochange`（执行后读数没变，必须记「未变更」）。
- 真实运行时取证 `extensions/tests/chrome-runtime.cjs` 的 fact7 增加操控台窗口：真开出窗口 + 快照端点缺失时降级不白屏 + 零未捕获异常。

## 重新加载（修好后必须做一次）

1. 打开 `chrome://extensions`，开启右上角「开发者模式」。
2. **先移除**列表里报错的旧 Marguerite 扩展条目（它们可能指向已删除的旧目录）。
3. 点「加载已解压的扩展程序」，选择：
   - 管理员版：`D:\Downloads\Marguerite\extensions\superbrain`
   - 用户版：`D:\Downloads\Marguerite\extensions\assistant`
4. 打开 https://marguerite.gxggm.com/admin/?view=guardian 登录管理员（两因子），超脑扩展会自动复用管理台会话；
   如需短期 token，在扩展「设置」页填写：**默认只存 `chrome.storage.session`，关闭浏览器即失效**；
   勾选「在这台设备上记住 token」才会写 `chrome.storage.local`。旧版本无条件落盘的副本，
   会在下次启动时被读进本次会话并立刻从磁盘删除。
5. 用户版：登录官网/个人中心后打开侧栏，即可使用 `/api/superbrain/user/*` 会话。

## 可分发的 zip（与解压目录同源）

<!-- DIST:BEGIN 由 verify-distribution.cjs --pack 实测生成；改任一格都会让校验转红 -->
| 扩展目录 | 版本 | zip 文件名 | SHA-256 | 字节 | 文件数 | 官网下载页 |
|---|---|---|---|---|---|---|
| `assistant` | 0.1.2 | `marguerite-assistant-extension-0.1.2-chrome.zip` | `bb30472d9a1dd82e647d20bb668a91ff24d5e8a29dd8d0d524f2bf947c9c67ed` | 656973 | 18 | 有下载链接 |
| `superbrain` | 0.4.2 | `marguerite-superbrain-extension-0.4.2-chrome.zip` | `48113d61e367c8f74d74054d38c4e73cc34abbe922b0002c4565e093d886c5d3` | 960140 | 33 | 只登记校验值（管理后台分发） |
<!-- DIST:END -->

- 产物位置：`extension-dist/`（两份 zip 由 `node extensions/tests/verify-distribution.cjs --pack` 写出）。
- 打包口径：**按当前源码确定性打包**（固定时间戳 1980-01-01、按路径字节序排序、stored 不压缩），
  同一份源码在任何机器上得到同一个 SHA-256；因此「源码改了却没重打包 / 没更新登记值」必然转红。
- 线上文件现状（2026-12-15 23:10 核对）：新包 `…assistant-extension-0.1.2-chrome.zip`（656,973 B）与
  `…superbrain-extension-0.4.2-chrome.zip`（960,140 B）**已上传** `/var/www/marguerite/downloads/`，
  远端 `sha256sum` 回读与登记值逐字一致，公网 HEAD 均 200；旧包 0.1.1 / 0.4.1 仍留在下载目录（未删除）。
- 官网下载页与 BCA 项目页四页已按 0.4.2 / 0.1.2 同步（zip 名 / 字节数 / SHA-256 定点替换 + 整文件替换，
  线上回读 200）；`platform/web/` 镜像已同步（sha 与 website 侧一致）。
- 管理员版不在公开下载页提供入口：只在管理后台「超脑值班 → 扩展 token」卡片分发，下载页只登记校验值。
- 根目录的 `marguerite-extensions-merged-2026-12-11.zip` 是 2026-12-11 的历史合并包（含改版前的源码），
  仅作留档，**不再作为下载来源**。
- `extension-dist/` 里 `marguerite-superbrain-extension-0.2.3-chrome.zip` 是 0.3.0 之前的产物，
  **保留不删**（0.3.0 是分层架构升级后的新包，文件名随版本号变，所以不会覆盖旧产物）。

## 校验

```bash
node extensions/tests/verify-distribution.cjs              # 四处对齐才 exit 0
node extensions/tests/verify-distribution.cjs --pack       # 重打包 + 打印可粘贴的登记块
node extensions/tests/verify-distribution.cjs --self-test # 正例全绿 + 6 个反例转红 + 子进程非零
```

校验内容：manifest 版本号 ↔ 本文件登记 ↔ 下载页登记（文件名里的版本 + SHA-256）↔ 当前源码打包出的
zip 的 SHA-256 / 字节数 / 文件数；`extension-dist/` 里已有产物与重算值一致；manifest 引用的路径
（图标、侧栏、设置页、service worker、内容脚本、暴露资源）全部在包内。
