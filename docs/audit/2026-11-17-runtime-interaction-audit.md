# 2026-11-17 运行时交互与任务执行可视化审计（测试工程师）

范围：桌面工作台（webui 控制台）+ 官网 + 个人中心 + 官网后台 + APP 端存在性判定。
方法：**只观察取证，零源码改动、零提交、零破坏性操作**。所有结论均来自本轮真实运行时证据（截图 / 控制台原文 / 网络原文 / WS 帧原文），静态推断单独标注。

证据根目录：`D:\Downloads\Marguerite\temp\2026-11-17-runtime-audit\`
（项目经理 2026-11-17 移址：原落点 `artifacts/2026-11-17-runtime-audit/` 会被 `.gitignore:297-303` 的反否定规则重新纳入 git 可见面，已整目录移入被 `/temp/` 规则忽略的 `temp/`，`git check-ignore -v` 确认命中 `.gitignore:171`，`git status` 已不再列出该目录。下文相对路径 `shots/`、`logs/`、`*.json` 均以新根为准；第 89 行引用的界面红字原文保留当时真实路径，不改写。）
- `shots/` 75 张截图（命名含面与视口）
- `sweep_*.json`、`websweep_web.json`、`interact_*.json`、`logs/`（含网关日志）

---

## 1. 本轮实际起起来的运行时

| 组件 | 端口 | 模式 | 状态 | 证据 |
|---|---|---|---|---|
| Python 网关（opensquilla） | 127.0.0.1:18793 | `gateway run`，隔离数据/配置目录，`auth_mode='none'` | **真起，/health 200 `{"ok":true,"status":"live"}`** | `logs/gateway_18793.log` |
| webui Vite dev | localhost:18792 | `npm run dev`，`OPENSQUILLA_GATEWAY_URL=http://127.0.0.1:18793` | **真起**，WS 已连通 | `logs/vite_18792_localhost.log` |
| 官网静态托管 | 127.0.0.1:18795 | `python -m http.server website/` | 真起，index.html 200 | `logs/http_website.log` |
| 个人中心静态托管 | 127.0.0.1:18796 | `python -m http.server server/app/account_static/` | 真起 | `logs/http_account.log` |
| 后台静态托管 | 127.0.0.1:18797 | `python -m http.server server/app/admin_static/` | 真起 | `logs/http_admin.log` |
| **Rust core 网关（桌面端真实后端，18790）** | — | — | **未起 ⇒ 本轮不可评** | `target/` 为空（`find target -maxdepth 3 -name '*.exe'` 无输出）；`cargo build` 属禁用项 |

关键环境事实（E2 实测）：
- `uv run opensquilla gateway run`（`webui/playwright.config.ts:19` 的 `OPENSQUILLA_PLAYWRIGHT_MANAGE_WEBUI=gateway` 模式，cwd=仓库根）→ **exit 2**，`error: Failed to spawn: opensquilla / cause: program not found`。根因：仓库根**没有** `pyproject.toml`（`git ls-files` 根层只有 Cargo 三件），Python 工程在 `pyengine/`。可用入口是 `pyengine/.venv/Scripts/opensquilla.exe`（本轮即用它起网关）。
- 18791 已被并发会话的 `node.exe`（PID 7488，Vite dev）占用；**未触碰、未杀进程**，本轮改用 18792/18793。
- 隔离性核验：`artifacts/.../gw/{config,data,home}` 内 **0 个文件**（`find` 无输出）⇒ 未读写真实 `~/.marguerite`；界面显示的 `deepseek-v4-pro · tokenrhythm` 来自 pyengine 源码内置默认（`grep -rl tokenrhythm pyengine/src` 命中 `cli/main.py` 等），**不是**用户真实凭据。

### 一条必须前置的方法学发现（E2）
用 `--host 127.0.0.1` 起 Vite 时，**所有 RPC 全灭**：`ws://127.0.0.1:18792/ws` 握手 **403**，控制台原文 `waitForConnection timed out after 10000ms`（agents.list / sessions.list / session stream / turn checkpoint 全部超时）。
对照实验（`python websockets` 直连网关）：

| Origin 头 | 结果 |
|---|---|
| 无 Origin | OK |
| `http://127.0.0.1:18793`（同源） | OK |
| `http://127.0.0.1:18792`（跨端口 IP 字面量） | **HTTP 403** |
| `http://localhost:18792`（localhost 主机名） | **OK** |

机制在 `pyengine/src/opensquilla/gateway/origin_guard.py:240-246`：跨端口放行**仅限 `localhost` 主机名**，`127.0.0.1` IP 字面量跨端口一律拒绝；而 `webui/vite.config.ts:87` 的 `/ws` 代理**没有**像 `/api`（82-84 行）那样剥掉 Origin。
⇒ 结论：**按 `npm run dev` 默认（IP 访问）打开控制台，界面永远 DISCONNECTED**，且呈现为一片 RPC 超时——这正是「读起来像产品 bug」的开发者首启陷阱。本轮后续用 `localhost` 主机名访问才拿到连通态。

---

## 2. 覆盖矩阵

| 面 | 是否真渲染 | 是否可发起任务 | 证据路径 |
|---|---|---|---|
| 桌面控制台（webui，连通态） | ✅ 15 条路由全渲染 | ❌ **Send 静默无效**（见 P0-1） | `shots/family_desktop__*.png`、`shots/exec2_send_after_click.png` |
| 导演台/场务 Studio | ✅ | ⚠️ 部分：载入验收用例成功；生成报「Submitted generation job」同时报「Generation unavailable」 | `shots/exec_studio_case_loaded.png`、`exec_studio_after_generate.png` |
| 设计稿/无限画布/分层 | ✅（2 canvas、60 svg、9 层行、完整工具集） | ⚠️ 拖拽未证实生效（ops 与 Undo 无变化） | `shots/exec_design_after_drag.png`、`exec_design_zoomed_out.png` |
| 3D Island | ✅ WebGL 真起（3 canvas，`webgl:true`） | ❌ 无运行数据即空岛；「Full 3D」不是 button（locator count=0） | `shots/exec_island_full3d.png` |
| 电脑操作 Computer Use | ✅ 动作全集渲染 | ⚠️ `desktop.*` 属 Rust 侧 ⇒ 不可评 | `shots/exec_computer_use_run.png` |
| App Control / Browser Cockpit / Terminal | ✅ 渲染 | ❌ Terminal 显示 `Method not found: sandbox.terminal.spawn` | `shots/family_desktop__terminal.png` 等 |
| 官网 15 页 × 2 视口 | ✅ 全部渲染 | n/a | `shots/web_site_*.png`、`websweep_web.json` |
| 个人中心 | ✅ 登录门渲染正常 | ❌ 无后端 API（需 FastAPI + 真实凭据）⇒ 深水区不可评 | `shots/web_account_home_*.png` |
| 官网后台 | ✅ 登录门渲染正常 | ❌ 同上 ⇒ 不可评 | `shots/web_admin_home_*.png` |
| **APP 端** | **未发现可运行客户端** | n/a | 见 §6 |

---

## 3. 缺陷台账（P0 优先）

### P0-1 首次动作即静默失败：Send 与 Enter 都不发任何 RPC，界面零反馈 —— **阻断全部任务族**
- 面：桌面控制台 /chat（新会话、未接模型商）
- 复现：新 profile 打开 `/control/chat` → Esc 关掉首启弹窗 → 输入框填 `Reply with exactly: OK` → Send 按钮 `enabled=true` → 点击。
- 实测（`interact_probe3.json`，截图 `shots/exec2_send_after_click.png`、`exec_chat_002000.png` … `exec_chat_055000.png`）：
  - 点击后 4s 内**没有任何 send 类 WS 帧**（该会话共 45 帧，方法清单里无 `chat.send`/`sessions.send`/`sessions.create`；点击后仅新增无关的 `workspaces.list`、`sandbox.path.list`）；
  - 输入框文本**未被清空**（`taValue` 仍是原文），Enter 发送路径同样 `newFrames: []`；
  - `main` 文本长度 55s 内恒为 **551 字符**（逐字不变），无用户气泡、无排队态、无进度、无耗时、无错误、无 toast（唯一 toast 是无关的升级提示）；
  - 无 Stop/Cancel/Retry 任何控件（`stopOrRetry: []`）。
- 影响：首启用户第一个动作就死在无声处；解释原因的「Connect a model provider」弹窗已被 Esc/点遮罩关掉且不再回来。**这是「影响任务执行与生产」的头号问题。**
- 严重度：P0（阻断）。方向：Send 前置校验失败必须就地内联报错 + 指回接入模型商；草稿不清空但必须可见「为什么没发出去」；无凭据时按钮应 disabled 并给出原因，而不是 enabled 后吞点击。

### P0-2 面板恒空的共同根因：一批 RPC 在当前后端 `METHOD_NOT_FOUND`，界面只留静默降级
- 面：桌面控制台所有页
- WS 帧原文（`interact_chat_exec.json` / `interact_probe6.json`）：
  `mode.get`、`host.exit_evidence`、`escalation.pending`、`context.status`、`media.edit.state`、`capabilities.groups`、`workspace.status`、`sandbox.terminal.spawn`
- 用户可见后果逐条对应：模式胶囊不回填（控制台原文 `[activeMode] mode.get hydration failed: Method not found: mode.get`，**15/15 页命中**）；审批/升级面板（`escalation.pending`）恒空；上下文面板（`context.status`）恒空；**类 PSD 分层编辑态（`media.edit.state`）无法水合**；能力注册中心显示 **「Registry unavailable」**（`/capabilities-hub` 原文，截图 `shots/exec_capabilities_hub.png`）；Terminal 直接把内部方法名甩在界面上：`Method not found: sandbox.terminal.spawn` + `Disconnected`。
- 影响：这是「有实现但界面拿降级空值 / 内部名直漏到界面」的运行时实证。严重度 P0（多族阻断 + 文案纪律）。方向：能力探测一次、按面给「此后端不支持」的**人话**空态与替代路径，禁止把 `method.name` 当用户文案。

### P0-3 Studio 生成态自相矛盾且无执行可视化
- 面：/studio（导演台/场务）
- 实测：点生成后出现 `Submitted generation job jb_5a0e2df038`，**同一屏上方仍是 `Generation unavailable` / `no profile`**；`hasProgress: 0`（无 progressbar 元素），Workflow 只有 `ready/idle` 圆点，无耗时、无阶段进度、无取消/重试。
- 证据：`interact_probe3.json` step `studio-after-generate-clicks`；截图 `shots/exec_studio_after_generate.png`。
- 严重度 P0（虚报提交 = 伪完成路径）。方向：提交与可用性互斥态必须收敛为一个真源；作业要有队列/进度/失败原因/可取消。

### P0-4 界面把本机绝对路径与中文错误一起甩给英文用户
- 面：/studio，红字原文：
  `未找到模型档案：D:\Downloads\Marguerite\artifacts\2026-11-17-runtime-audit\gw\home\.marguerite\models.json（工作台设置里配置一个声明「视频输出」的档案）`
  同行还有 `没有可用档案，未查询配额`。
- 证据：截图 `shots/exec_studio_case_loaded.png`（红色一行清晰可见）。
- 影响：① 泄露用户目录结构/用户名（生产环境即 `C:\Users\<真名>\...`）；② en 界面里出现整句中文；③ 用户无法据此行动。严重度 P0（安全 + i18n + 可行动性）。

### P1-1 官网首屏被 splash 遮罩吃掉点击，跳过按钮 3 秒后才出现且极弱
- 面：`website/index.html`
- 实测（`interact_probe5.json` step `splash-click-interception`，t=600ms）：`.splash-lock` `pointer-events: auto`；主 CTA「看下载与校验」自身中心点的 `elementFromPoint` 返回 **`VIDEO.splash__video`**，`ctaIsTopmostAtItsOwnCentre: false`；画面正中也是 `SPAN.splash__star`。
- 持续时长（`interact_probe4.json`）：1s/3s/6s/**10s** 四个采样点 overlay 均 `opacity=1 / pointer-events=auto`，未自动退场；「跳过」在 ~3s 才可见，尺寸 **55×30px**、字号 **12px**、颜色 `rgb(154,154,164)` on `rgba(8,10,14,.62)`，位于 (1350,834)。
- 影响：新访客前 3 秒点不动任何按钮，之后要找一颗弱对比小药丸；纯黑底 + 高对比白 logo 与目标美学（温暖/轻盈/柔光）相反。严重度 P1（转化 + 首屏交互）。

### P1-2 能力选择器（composer Capabilities）在英文界面里整块中文，且不含 PPT/Word/图片生成入口
- 实测（`interact_probe6.json` step `composer-capabilities-popover`，locale=en-US）：弹层全文中文 —— 规划编排/分析任务/创建方案/执行方案/检查清单/推进执行/并行执行/联网搜索/页面抓取/知识库/记忆召回/命令行/代码执行/文件读写/沙箱隔离/打开页面/网页取证/截图验证/能力扫描/内容审核/审计留存；`hasPPT=false`、`hasWord=false`。
- 影响：① 最常用弹层对 EN 用户完全不可读；② 用户点名的 PPT/Word/图片生成**在主入口不可发现**（`/capabilities-hub` 关键词命中数 **0**，且显示 Registry unavailable）。严重度 P1（可发现性 + i18n）。

### P1-3 设计稿/分层画布的英文界面被中文内容污染，且图标渲染成「用」
- 实测（`interact_probe3.json` step `design-canvas-probe`）：EN 界面里 CJK 串 —— 未命名设计稿、标题、副标题、强调色块、卡片、卡片内色块、卡片正文、多智能体设计稿画布、人机同屏协作、拖动我、或者让智能体改我、所有改动都走；工具栏按钮出现 **3 个独立「用」字按钮**（图标字体回退失败）。
- 375px 截图 `shots/fam_mobile__design.png`：顶栏 `Save versi` + `Export PNG` **文字重叠粘连**、`r21 · 21 opUndo` 串字；LAYERS 行 **5 颗圆形「用」按钮**；升级 toast 压住底部导航。
- 另：`imgEdit: []` —— 画布工具栏里**找不到任何分层编辑动作**（图层/擦除/inpaint/背景/文字层），与用户「类 PSD 分层改图、移走主体、改文字不残留」的目标存在直接缺口。
- 严重度 P1。

### P1-4 鼠标集群（多人/多光标）在真机上是 stale 冻结态
- 实测（`interact_probe6.json` step `design-cursor-and-edit`）：DOM 里确有 `cursor cursor--stale` + `cursor__label 用户-b21t`（坐标 700,500）；拖拽 12 步后**仍是 stale**，`ops` 停在 `r21 · 21 ops`、Undo 仍 `disabled=true`。
- 结论：机制存在（不是「未接线」），但**无活动态呈现、无新鲜度反馈**，且我未能证实直接拖拽生效（可能命中区未覆盖，需人工复核）。严重度 P1（可视化名不副实）/P2（拖拽待复核）。

### P1-5 首启弹窗在每个路由都拦路，且没有「稍后」出口
- 实测：15/15 条路由 `hasModal=true`；弹窗按钮只有 `["Get started","Explore settings"]`（`interact_chat_exec.json` step `first-run-modal`）。`Get started` 会把用户带离当前页；`Explore settings` 同样跳走（我第一版探针因此找不到输入框）。Esc 与点遮罩可关（`escape_closes: true, backdrop_click_closes: true`），关掉后 P0-1 的静默 Send 就完全无提示。
- 严重度 P1。

### P1-6 升级提示把用户指向另一个产品，且版本号自相矛盾
- 实测：状态条 `v0.2.24`，toast 却写 **「Marguerite 0.5.8 is available」**，`View release` 链接 = `https://github.com/opensquilla/opensquilla/releases/tag/v0.5.8`（`interact_chat_exec.json`、多张截图右下角可见）。
- 严重度 P1（品牌/宣称一致性）。

### P1-7 默认开机即向第三方上报安装遥测，与界面「数据只留在本机」的宣称相反
- 网关日志原文（`logs/gateway_18793.log`）：`gateway.install_telemetry skipped_reason=None telemetry_event='install' sent=True uploaded=True endpoint_configured=True`。
- 源码事实（只读核对）：`pyengine/src/opensquilla/observability/install_telemetry.py` —— `DEFAULT_TELEMETRY_ENDPOINT = "https://telemetry.opensquilla.ai/v1/install"`，默认开启，关闭靠 `OPENSQUILLA_TELEMETRY_DISABLED` 或配置 `privacy.disable_network_observability`；稳定安装 ID 来源含 `stable-v2-mac` / `stable-v2-ip`（MAC/IP 派生）。
- 同时首启弹窗写「Runs locally — your data stays on your machine」。
- 严重度 P1（合规/信任）。注：本轮这次上报是我启动网关触发的，属取证副产物，特此如实标注。

### P2 汇总
| ID | 面 | 现象 | 证据 |
|---|---|---|---|
| P2-1 | 控制台所有页 | `GET /api/health` **每 ~5s 一次 404**（30s 内 8 次，间隔 `[40,975,5107,4852,5007,5006,5007]` ms），无退避、无负缓存 | `interact_probe4.json` step `health-poll` |
| P2-2 | /studio 画布面板 | 提示文字被挤成 3 词宽的竖列「Drag empty space to pan · Ctrl+wheel to zoom」；「Reset view」断字成 `Re-set view`；右侧控件截断为 `Se` | 截图 `exec_studio_case_loaded.png` |
| P2-3 | /studio Camera 面板 | `eye level` 与 `Height/Distance/Pitch/Yaw` 大小写不一致；单位 `m` 落在输入框外；Yaw 行被裁在视口外无滚动提示 | 同上 |
| P2-4 | 小点击目标 | 1440 下 /design 17 个、/studio 11 个、/overview 11 个、omnipilot 11 个 <24px 控件；375 下 /design 仍 16 个 | `sweep_*.json` `tinyClickTargets` |
| P2-5 | 无限画布手势可发现性 | 滚轮缩放需 `Ctrl+wheel`，普通滚轮缩放读数恒 `100%`；该手势只写在被截断的竖排提示里 | `interact_probe3.json` step `design-after-wheel-zoom` |
| P2-6 | 深链 | `/control/settings/theme` 不落到外观页，静默渲染 BYOK/Model Service（主题清单需从 Appearance 进） | `interact_probe5.json` step `settings-theme` |
| P2-7 | 官网英文入口 | `index.en.html` 是 1150B 重定向桩（`location.replace('index.html')` + `noindex`），2026-11-14 起英文站整体退役 ⇒ 官网对外只有 zh-CN，而产品 UI 有 6 语言。属**有意决策**，但与「四端闭环 + 国际化」目标存在缺口，且英文访客会闪一帧后落到中文页 | `cat website/index.en.html`、`websweep_web.json`（en_home 渲染结果与 zh 完全一致：txt=2476、cjk=1523、lang=zh-CN） |
| P2-8 | 后台静态资源 | 我把 `admin_static/` 直接当根托管时 `/admin/shared-ui.css` 404 —— 核对后确认是**我的托管路径与 FastAPI `/admin` 挂载（`server/app/main.py:611`）不一致**造成的取证伪影，文件真实存在，非产品缺陷 | `ls server/app/admin_static/`、`server/app/main.py:611-612` |

---

## 4. 11 类任务族逐族结论（运行时）

| 族 | 入口 | 真渲染 | 可发起 | 执行可视化 | 结论 |
|---|---|---|---|---|---|
| 3D | `/island`（主导航**无**链接，需直链/图标栏） | ✅ WebGL 真起 | ❌ | 空岛「No run data yet」；`Full 3D` 非 button | 已实现未验证：需一次真跑任务 |
| 图片生成 | 主入口**未发现**（composer Capabilities 无 image 项；hub Registry unavailable） | — | ❌ | — | **入口不可发现**（P1-2） |
| 图片编辑（类 PSD 分层） | `/editor`（文本编辑器，非分层）；`/design` 有 LAYERS 但 `imgEdit:[]`；`media.edit.state` METHOD_NOT_FOUND | 部分 | ❌ | 无 | **能力缺口 + 后端未接**（P0-2/P1-3） |
| 设计稿 | `/design` | ✅ 工具集完整（Move/Hand/Frame/Rect/Ellipse/Text/Grid/Snap/Undo/Redo/Save version/Export PNG/Export tokens） | ⚠️ 拖拽未证实 | `r21 · 21 ops` 版本/操作计数可见，但无协作新鲜度 | 基本可用，i18n/图标/移动适配坏 |
| 鼠标集群 | `/design` 光标层 | ✅ 有 `cursor--stale`/`cursor__label` | — | **stale 冻结** | 名不副实（P1-4） |
| 无限画布 | `/design` canvas | ✅ 2 canvas | ✅（Ctrl+wheel） | 缩放读数有，但手势不可发现 | 可用，可发现性差（P2-5） |
| 工作流 | `/studio` Workflow 面板（Script→Shot→Prompt→Generate→Asset→Canvas） | ✅ | ⚠️ | 仅 ready/idle 圆点，**无进度/耗时/取消** | 阶段可见、执行不可见（P0-3） |
| 导演台 | `/studio`（Camera/Lens·DOF/Lighting/Blocking/Delivery/Prompt write-back live） | ✅ 载入验收用例成功（1 scene·3 shots） | ⚠️ | 面板齐，无渲染进度 | 结构真在，执行链断 |
| 场务 | `/studio` Blocking 段 | ✅ | ⚠️ | 同上 | 同上 |
| PPT | 未见独立入口；`/capabilities-hub` Registry unavailable；composer 无 PPT 项 | ❌ | ❌ | — | **不可评（缺 Rust core + 凭据）**，但「不可发现」本身是缺陷 |
| Word | 同 PPT | ❌ | ❌ | — | 同上 |
| 电脑操作 | `/computer-use`、`/app-control`、`/browser-cockpit`、`/terminal` | ✅ 全部渲染 | ❌ `desktop.*`/`sandbox.terminal.spawn` 缺失 | Terminal 直接显示内部方法名 | **不可评（Rust 侧缺席）**，降级文案坏 |

---

## 5. 视觉与交互（对照用户美学基准，量化）

在 `/control/settings/theme` 页对 716 个元素取样（`interact_probe5.json` step `token-sample`）：

| 基准要求 | 实测 | 判定 |
|---|---|---|
| 浅天蓝→暖米杏渐变、低饱和马卡龙 | `body` bg `rgb(247,247,248)` 纯灰，`background-image: none`；全页仅 **5** 个元素含 gradient | **不达标** |
| 大面积毛玻璃 | 716 元素中 `backdrop-filter` 非 none 仅 **1** 个；侧栏 `blur: none` | **不达标** |
| 超大圆角、胶囊按钮 | 侧栏 `border-radius: 0px`，卡片/按钮 `10px` | **不达标**（仅顶栏徽章是胶囊） |
| 轻微投影、柔和高光 | 截图可见平面白卡 + 硬分隔线 | 部分 |
| 无硬边无强对比 | 主按钮为高饱和蓝（`New task`/`Import spec`），与纯灰底强对比 | **不达标** |
| 底部悬浮模糊导航栏 | 375px 有底部导航但是**平贴不透明条**，且被升级 toast 压住 | **不达标** |
| 中英文切换 | ✅ **通过**：语言菜单 6 项（English/中文/日本語/Français/Deutsch/Español），切中文后 `document.documentElement.lang="zh-Hans"`，导航全量翻译（新建任务/任务记录/任务工作区/我的文件/市场/图标栏/设置） | **达标**（反向泄漏见 P1-2/P1-3） |
| 溢出/截断 | 1440/768/375 三档 `horizontalOverflow` 全 false；但截断/粘连/断字集中在 /studio、/design（P2-2、P1-3） | 局部坏 |
| 跨端风格一致性 | 控制台（浅灰 + 高饱和蓝）↔ 官网（纯黑 splash + 白 logo + 青绿强调）↔ 个人中心/后台（暗底 + 「账户不是一张收据」文案卡） | **明显割裂** |

---

## 6. APP 端判定（位置扫描后结论，非推断）

- 无 PWA：`/control/manifest.webmanifest`、`/manifest.webmanifest`、`/sw.js`、`/control/sw.js` 四个 URL 全部返回 **200 / 4004 字节**，字节数与 SPA 壳 `index.html` 完全一致 ⇒ 是 Vite 的 SPA fallback，不是真清单；`webui/dist` 内**无** manifest/sw 文件（`ls` 无命中）。
- 无独立移动工程运行时入口；`/control/miniapp` 是「**Mini app studio**」——面向 wechat/douyin/alipay 的小程序**生成器**（产品功能，不是玛格丽特自己的 APP 客户端），且页面自陈「The result stays only until you leave this page」（产物不落盘）。
- 桌面 Tauri 壳本轮未启动（需 cargo 构建，属禁用项）。
⇒ **四端闭环中 APP 端仍缺端**；本轮结论为「未发现可运行 APP 客户端」，非「已验证其体验良好」。

---

## 7. 速度与准确率的运行时信号

1. **路由耗时**：Vite dev 下每条路由 `load` 事件 ≈ 0.8–1.1s（我的探针固定等 4s，已从 `loadMs` 中扣除该基线）；`index.en.html` 重定向后实测 5.7s（含 2.5s 等待）≈ 3.2s，为官网最慢页。
2. **无退避的失败轮询**：`/api/health` 每 ~5s 一次 404（P2-1）⇒ 空转请求 + 控制台噪声，是「面板何时算就绪」判定的隐性延迟源。
3. **一次页面加载发 33 个 RPC**（`interact_probe3.json` before.sentFrames=33），其中至少 5 个必然 `METHOD_NOT_FOUND` ⇒ 首屏串行等待与无效往返。
4. **模型路由降级**（准确率直接相关，网关日志原文）：
   `v4_phase3.deps_missing ... No module named 'joblib'` → `squilla_router.strategy_unavailable` → **`OpenSquilla router fallback active: ... local ML routing is disabled ... using default-tier routing`** → `gateway.squilla_router_preload_failed runtime_error_kind='router_runtime_unavailable'`。
   ⇒ 本机当前就跑在**默认档兜底路由**上，这就是「准确率不高」的一个可复现实证；量具缺失：本轮未见任何路由命中/降级率的界面化指标。
5. **推理档未声明**：composer 的 Reasoning effort 显示 `Undeclared · This model has not declared its thinking levels; choices stay read-only until the contract arrives.` ⇒ 用户无法控制思考深度，质量不可调。

---

## 8. 不可评项与缺失前提

| 项 | 缺什么前提 |
|---|---|
| 11 族「真跑通一次并看产物落盘」 | ① Rust core 网关可执行文件（`target/` 空，`cargo build` 本轮禁用）；② 真实模型凭据（本轮全部置空/假值） |
| PPT / Word 端到端 | 同上 + `capabilities.groups` 可用（现 Registry unavailable） |
| 电脑操作（desktop.\* UIA）、Terminal | Rust core 侧实现（Preview 后端无这些方法） |
| 个人中心/后台 的业务流（登录、配额、订单、危险操作确认） | FastAPI 后端 + 真实/种子凭据 + 数据库；本轮只做静态托管，取到的是登录门真实表现 |
| 官网 404 页表现 | 我用 `http.server` 托管，未命中路径返回的是 Python 默认 404（`Error response`/`lang=en`），**不是** `website/404.html` ⇒ 该页表现本轮不可评 |
| APP 端体验 | 无客户端可运行（见 §6） |

## 9. 未覆盖项（诚实列出）
- `/poker`、`/games`、`/brain`、`/engine`、`/ops`、`/harness`、`/tactics`、`/team-board`、`/review`、`/rules`、`/expert-center`、`/knowledge`、`/island-game`、`/wallpaper`、`/device-twin`、`/pet`、`/ssh-collab`、`/control-center` 等路由未逐条真渲染取证（已覆盖 15 条主任务族路由）。
- 断网/离线表现、长任务中断续跑、审批弹窗实机流程未做（需真跑任务）。
- 官网 `checkout/activate` 的真实下单/激活流未做（不触碰真实支付，按硬约束）。
- 未做视觉回归基线对比（无既有基线可对照）。

## 10. 本轮实际命令与退出码摘要
```
git rev-parse --short HEAD                                   2101092
node --version / npm --version / uv --version / python       v24.11.1 / 11.7.0 / 0.13.1 / 3.14.0
netstat -ano > /tmp/netstat_1117.txt                         NETSTAT_EXIT=0   （18791 被 PID 7488 占用；18792-18796 FREE）
uv run opensquilla --help                                    OSQ_EXIT=2       （program not found）
pyengine/.venv/Scripts/opensquilla.exe gateway --help        GWHELP_EXIT=0
... gateway run --bind 127.0.0.1 --port 18793                后台运行，/health 200 {"ok":true,"status":"live"}
curl http://127.0.0.1:18793/api/health                       HTTP=404  /  /health HTTP=200
python websockets 握手对照（4 组 Origin）                    PYEXIT=0         （见 §1 表）
python -m http.server 18795/18796/18797                      三站 200
node sweep.js   (desktop/tablet/mobile × 路由)               SWEEP_EXIT=0 / tablet_EXIT=0 / mobile_EXIT=0
node interact.js                                             探针 v1（自身缺陷：误点 Explore settings 跳页）
node interact2.js                                            EXIT=0（Send 静默复现）
node probe3.js                                               EXIT=0（send-path / studio / design）
node websweep.js                                             EXIT=0（17 目标 × 2 视口）
node probe4.js                                               EXIT=0（splash 时长 / 轮询 / 语言 / 主题）
node probe5.js                                               EXIT=1→修选择器后 EXIT=0
node probe6.js                                               EXIT=0（island / hub / composer / design 光标）
```
探针副作用声明：`probe5.js` 曾把控制台界面语言切到 `zh-Hans`（仅测试浏览器 profile 的 localStorage，不落仓库）；`probe3/6` 在 Studio 里点击过生成按钮，作业落在隔离数据目录，未写真实 `~/.marguerite`。

## 11. 进程清理状态（本轮结束，已实测确认）
- 已停止并验证端口释放：Python 网关（18793）、Vite dev（18792，node PID 36472/41384）、3 个 `python -m http.server`（18795/18796/18797，PID 13068/37880/27716）。
  复核命令：`netstat -ano > /tmp/netstat_final.txt; echo EXIT=0` ⇒ `18792 FREE / 18793 FREE / 18795 FREE / 18796 FREE / 18797 FREE`。
  杀进程前用 `Get-Process -Id ... | Select Id,ProcessName` 逐个确认归属（2×node + 3×python，均为本轮所起），`taskkill` 五条全部返回 0。
- **未触碰**：并发会话的 node.exe（PID 7488，18791）——清理后仍在 LISTENING，符合「不杀别人进程」约束。
- 仓库零改动（已实测）：本轮**未**对任何被跟踪文件执行写入。`git status --porcelain -- webui/src gui core pyengine/src server website scripts` 现有 **870 条 `M`**，全部是派发时已告知的并发会话脏树（开工实测 1490 条脏路径）遗留，**非本轮产生**；本轮唯一新增的被跟踪路径文件是本文档自身（`?? docs/audit/2026-11-17-runtime-interaction-audit.md`）。未执行 `git add`/`commit`/`push`，未修改任何源码、配置、基线或依赖。
- ⚠️ 给负责人的纠正：`artifacts/` **并非**「被 gitignore、适合放本机证据」。`.gitignore:297-303` 在 `/artifacts/**` 之后又用 `!/artifacts/`、`!/artifacts/**/*.log`、`!/artifacts/**/*.png` 把日志与截图**重新纳入**，实测 `git status --porcelain -- artifacts/2026-11-17-runtime-audit` 返回 `?? artifacts/2026-11-17-runtime-audit/`（可见、会被 `git add -A` 带走）；`git ls-files artifacts` 目前为 0（尚未有人提交）。本轮 90 张截图 + 日志共 17MB 就在这个可见目录里，是否提交/移址请拍板，我不会自行删除证据或改动 `.gitignore`。
  - **项目经理裁决（2026-11-17，已执行）**：选择**移址**而非提交。整目录已 `mv` 到 `temp/2026-11-17-runtime-audit/`（`.gitignore:171` 的 `/temp/` 命中，`git check-ignore -v` 与 `git status --porcelain | grep -c` = 0 双口径确认）。未删除任何证据、未改动 `.gitignore`、未 commit。理由：截图内含本机绝对路径与隔离目录名，不应被并发会话的 `git add -A` 顺走进入发布历史。
