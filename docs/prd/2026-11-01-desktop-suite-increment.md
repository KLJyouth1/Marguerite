# PRD · 桌面套件增量（4 条改造线）

| 项 | 值 |
|---|---|
| 文档 | 增量 PRD（非全量重写） |
| 日期 | 2026-11-01 |
| 语言 | 中文（界面文案 6 语言齐平：de/en/es/fr/ja/zh-Hans） |
| 技术栈 | 既有栈增量：Rust core + Tauri 壳 + webui(Vue3) 出货产物；不新增框架 |
| 项目名 | `marguerite_desktop_suite_increment` |
| 原始需求 | 在已有桌宠浮窗与插件系统之上，补齐「代码审查报告」「小程序开发」两个插件、「任务悬浮球浮窗闭环」、「系统注册表登记」四条能力；一切以**在场性**（用户不用切窗口就知道 Agent 在干什么）为落点。 |

---

## 0. 前提：在场性审计事实（不改写、不推翻）

| # | 事实 | 结论 |
|---|---|---|
| F1 | `plugins/manifests/*.plugin.json` 共 17 个（DSH 系），加载器在 `core/src/plugins/`（`manifest.rs` 支持 `capabilities/hooks/slash_commands/subagents/skills/dependencies/events/entry/activation/permissions/mcp`） | 插件**机制**可用；缺 `code_review` / `mini_program` 两个插件（全文 grep 无实现） |
| F2 | `gui/src-tauri/src/lib.rs:566` `PET_OVERLAY_LABEL = "pet-overlay"` + `WebviewWindowBuilder`（create/show/hide/destroy 齐备） | 浮窗**能力**可用；「任务悬浮球」无独立窗口、无闭环（`core/src/agent/tool_catalog.rs:176` 只在提示词里声明"任务悬浮球"存在 → **模型知道、链路没接线**） |
| F3 | `grep -rniE "reg add\|HKEY_\|RegistryKey\|winreg" gui/src-tauri/src core/src scripts` → **0 命中** | 注册表登记完全未实现 |
| F4 | RPC 分发 `core/src/gateway/methods.rs`（`SUPPORTED_METHODS` ~475 条声明）、契约守卫 `webui/scripts/check-rpc-contract.mjs`、传输 `/ws` JSON-RPC（仅 127.0.0.1 + token） | 新增能力一律走 RPC；不准在 `gui/src`(React) 里做功能 |

**必须复用、不准重造的底座**：`context/continuity.rs`（上下文接续）· `agent/team.rs::converge_debate`（辩论收敛）· `memory/flyhash.rs` + `memory/tiered.rs`（稀疏/分层记忆）· `agent/tool_cycle.rs::CircuitBreaker`（长任务熔断）· `gateway/session_changes.rs::file_changes`（**已产出文件级 diff**，线 A 的数据源）· `codeintel/`（符号/索引）· `model/llm.rs`+`model/router.rs`（模型调用与路由）· `gateway/methods.rs` 分派臂。

---

## 1. 产品目标（3 条）

1. **改动看得见**：用户不必自己翻 diff —— 任意会话结束后能拿到一份结构化审查报告，问题可定位到 `file:line` 且能一键修复。
2. **任务不离视线**：任意窗口下都能看到「有几个任务在跑」，点一下就回到对话并可直接新建/跳转结果 —— 消灭「切窗口才知道 Agent 在干什么」。
3. **能力可被系统识别**：应用安装/首启即在系统侧留下可查标识（标识 + 版本 + 安装路径），可关、可清、无残留。

---

## 2. 用户故事

| 线 | 用户故事 |
|---|---|
| A 代码审查 | **作为**刚让 Agent 改完一处业务的开发者，**我想要**在会话里直接点「生成审查报告」，**以便**我在提交前看清改了哪些文件、哪几处有风险、哪几处能被自动修好。 |
| A 代码审查 | **作为**代码复核者，**我想要**每条问题都带 severity 与现成补丁，**以便**我只审有争议的那几条，而不是从头读 diff。 |
| B 小程序 | **作为**不会配脚手架的运营/产品，**我想要**一句话生成可运行的小程序工程（微信/抖音/支付宝任一），**以便**我先看效果再谈需求。 |
| B 小程序 | **作为**小程序开发者，**我想要**生成后能预览、按报错自动修复、最后一键上传，**以便**不离开工作台就把小版本发出去。 |
| C 任务悬浮球 | **作为**同时派了 3 个任务的多任务用户，**我想要**一个常驻小浮球显示进行中数量并在完成时提醒，**以便**我不再逐个窗口找进度。 |
| C 任务悬浮球 | **作为**正在别处写代码的用户，**我想要**点浮球就弹出一个居中的对话浮窗（不打断当前应用），**以便**我能顺手追加一句指令或新建任务。 |
| D 注册表 | **作为**在受管企业机器上装软件的用户，**我想要**软件在 HKCU 下留有标识/版本/路径且我能在设置里一键清除，**以便**合规盘点时我拿得出证据、也能彻底不留痕。 |

---

## 3. 需求池

> 验收一律落到「命令 / 断言」。RPC 断言基准：`core` 内 `dispatch_sync(&c, "<method>", &json!({..}))` 单测（与 `methods.rs:2871` 现有 pet 单测同风格），外加 `webui/scripts/check-rpc-contract.mjs` 契约守卫、`python scripts/ws_full_health.py` 全量握手探针。

### 线 A · 插件「代码审查报告」（P0）

| ID | 优先级 | 需求（EARS） | 验收（可测断言） | 预估改动面 |
|---|---|---|---|---|
| A1 | **P0** | **当** 会话存在改动且用户触发审查，**系统应** 返回结构化审查结果：每个问题含 `file/line/severity/rule/message/suggestion/fix_patch`，**使得** 前端可逐条渲染并可一键修。 | `dispatch_sync("review.diff", {"session":"<k>"})` → `ok==true`；`issues` 为数组，且 `issues.iter().all(\|i\| i.file!="" && i.line>0 && matches!(i.severity,"error"\|"warn"\|"info") && i.fix_patch 是合法 unified diff 或为空)`；`stats.files_changed` 与 `sessions.fileChanges` 同会话返回的 `changes.len()` **相等**（同一数据源，防双份真相）。 | `core/src/review/mod.rs`(新, ~450 行) + `gateway/methods.rs` 臂 + `gateway/protocol.rs` 声明；复用 `session_changes::file_changes` + `codeintel` |
| A2 | **P0** | **当** 用户选中若干 `issue_id` 点「一键修复」，**系统应** 在沙箱内应用对应 `fix_patch` 并回传逐条结果（`applied/skipped/failed` + 原因），**使得** 失败项有据可查。 | `"review.applyFix"` → `ok==true` 且 `applied+skipped+failed == 请求 ids 数`；对 `applied` 中每项，`git apply --check <patch>` 退出码 0（补丁**先验**校验通过才计入 applied）；`"review.applyFix"` 传入不存在的 id → `ok==false, code=="NOT_FOUND"`，且工作区 `git status --porcelain` 前后一致（无副作用）。 | 同上 + `core/src/review/apply.rs`(~200 行)；写盘走既有 sandbox/审批链，绕开需在 PR 说明 |
| A3 | **P0** | **当** 插件清单加载，**系统应** 暴露 `/review` 斜杠命令与 `review.done` 事件，**使得** 审查能力以插件形态可插拔且不污染核心目录。 | `plugins/manifests/dsh-code-review.plugin.json` 存在且 `serde` 反序列化为 `PluginManifest` 成功（复用 `plugins::manifest` 既有单测）；`dependencies` 含 `dsh-harness-core`；`marguerite` 启动后 `/review` 在命令表中可见（`dispatch_sync("commands.list")` 含 `"/review"`）。 | 1 个 manifest(~60 行) + 命令表注册(~20 行) |
| A4 | P1 | **当** 用户在 webui 打开审查面板，**系统应** 提供「生成报告 / 问题列表（按 severity 排序）/ 全选修复 / 导出 Markdown」四要素，文案 6 语言齐平。 | `webui/src/locales/{de,en,es,fr,ja,zh-Hans}.json` 中 `review.*` key 数量**完全相等**（`jq 'keys\|map(select(startswith("review.")))\|length'` 六份一致）；`npm run typecheck` 通过；`check-rpc-contract.mjs` 无「幽灵声明」。 | `webui/src/views/**`(~350 行) + 6 份 locale 各 +18 行 |

### 线 C · 任务悬浮球浮窗闭环（P0）

| ID | 优先级 | 需求（EARS） | 验收（可测断言） | 预估改动面 |
|---|---|---|---|---|
| C1 | **P0** | **当** 用户开启「任务悬浮球」，**系统应** 创建**独立** Tauri 窗口（`label="task-ball"`，无边框、`always_on_top`、不进任务栏），**使得** 它不依附于主窗口存活。 | `dispatch_sync("taskBall.show",{})` → `{ok:true, created:true, label:"task-ball"}`；重复调用 → `created:false`（幂等）；`"taskBall.status"` → `{exists:true, ...}`；`"taskBall.hide"` → 之后 `status.exists==false`。窗口参数与 `PET_OVERLAY_LABEL` **同构**（同一 `WebviewWindowBuilder` 路径，`lib.rs:625` 风格）。 | `gui/src-tauri/src/lib.rs`(~120 行，新增常量+3 个 op) + `core/src/gateway/protocol.rs`+`methods.rs`(6 条声明/臂) |
| C2 | **P0** | **当** 用户点击浮球，**系统应** 唤起居中的对话浮窗并聚焦，**使得** 用户零切换即可继续对话。 | `"taskBall.focusConversation"` → `{ok:true, label:"conversation-float", focused:true}`；再次调用窗口 `created==false` 但 `focused==true`（复用而非重建）；浮球 webview 的入口 URL 含 `surface=task-ball`（`assert!(pet_overlay_url_style_url.contains("surface=task-ball"))` 可单测）。 | 同 C1 + webui 新增 `surface` 路由(~180 行) |
| C3 | **P0** | **当** 用户从浮球新建任务，**系统应** 复用既有会话创建链路落地一个任务，并把「进行中数量」回写到浮球角标，**使得** 角标数字与真实任务数一致。 | `"taskBall.status"` 的 `pending` 与 `dispatch_sync("sessions.list")` 中 `status=="running"` 条数**相等**；`"taskBall.createTask",{title}` → `ok:true` 且返回值含新建 `session` 键，该键随后出现在 `sessions.list`；错误入参（空 title）→ `ok:false, code=="INVALID_REQUEST"`。 | `core/src/gateway/task_ball.rs`(新, ~220 行) 复用 `sessions.create` |
| C4 | **P0** | **当** 某任务结束（成功/失败/熔断），**系统应** 在浮球上给出提醒并可直达结果，**使得** 用户点提醒即落在该会话的回执页。 | 任务结束事件经既有事件总线广播后，浮球状态 `status.notifications` 长度 +1 且元素含 `session`；`"taskBall.openResult",{session}` → `{ok:true, method:"task.receipt"}` 并把该会话标记已读（再次 `status.notifications` 不含该项）。熔断态（`CircuitBreaker` 触发）也要产出一条 `notifications` 元素，且 `severity=="warn"`。 | `core/src/gateway/task_ball.rs`(+~120 行) + 事件订阅(~40 行) |
| C5 | P1 | **当** 用户不需要，**系统应** 可在设置页永久关闭浮球且不残留窗口/定时器。 | `config.get` 含 `taskBall.enabled`；置 `false` 并重启网关后，`taskBall.status` → `{exists:false, enabled:false}` 且 `gui` 进程内无 `task-ball` 窗口（`lib.rs` 单测断言）。6 语言 `settings.taskBall.*` key 齐平。 | 设置页(~120 行) + 6 份 locale 各 +6 行 |

### 线 B · 插件「小程序开发」（P1 / 上传落 P2）

| ID | 优先级 | 需求（EARS） | 验收（可测断言） | 预估改动面 |
|---|---|---|---|---|
| B1 | P1 | **当** 用户给出「一句话需求 + 平台（wechat/douyin/alipay）」，**系统应** 产出可直接打开的小程序工程（模板可跑、`app.json` 与平台字段正确），**使得** 无需人工补文件。 | `"miniapp.scaffold",{platform,brief}` → `ok:true`，`files[]` 含 `app.json`/`project.config.json`(wechat) 或平台等价物；`root` 下 `node --check` 递归 JS 全通过；同一 brief 重跑 → 不覆盖已存在文件（`overwritten==[]`）。 | `core/src/miniapp/scaffold.rs`(~500 行) + `templates/miniapp/{wechat,douyin,alipay}/`(~3×12 文件) + manifest |
| B2 | P1 | **当** 工程生成后，**系统应** 能做「预览/诊断/按报错修复」闭环，**使得** 报错被消解而不是被忽略。 | `"miniapp.diagnose",{root}` → `issues[]` 每项含 `file/line/rule`；`"miniapp.fix"` 后同一 `diagnose` 的 `issues.len()` **严格减少**（防假修复）；诊断器自身不依赖网络（离线跑，`--offline` 断言）。 | ~350 行 + 规则集 |
| B3 | P2 | **当** 用户提供平台凭证并确认上传，**系统应** 调起平台 CLI 上传并回传 `version/体验码`，**使得** 发布可审计。 | **本轮不验收**（环境无平台凭证与开发者工具 CLI，按约束 1 不得声称完成）。验收前提：`微信开发者工具 cli` / 抖音 / 支付宝 CLI 可用 + 凭证注入，`"miniapp.upload"` 返回 `{ok:true, version, qrcode_url}` 且失败时 `code` 可枚举。 | 待确认（见风险 3） |

### 线 D · 系统注册表登记（P1，本体便宜、价值中等）

| ID | 优先级 | 需求（EARS） | 验收（可测断言） | 预估改动面 |
|---|---|---|---|---|
| D1 | P1 | **当** 应用安装或首启且开关开启，**系统应** 只在 **HKCU** 写入 `Software\Marguerite`（`AppId/Version/InstallPath` 三项），**不得** 写 HKLM、**不得** 写 `Run` 自启项，**使得** 合规可查且不构成驻留。 | `reg query "HKCU\Software\Marguerite"` 退出码 0 且三值存在、`InstallPath` 等于实际可执行目录（断言 `fs::canonicalize` 一致）；`reg query "HKLM\Software\Marguerite"` 退出码 **1**；`reg query "HKCU\Software\Microsoft\Windows\CurrentVersion\Run" /v Marguerite` 退出码 **1**。 | `core/src/platform/registry.rs`(新, ~180 行) + `winreg` 依赖（`[target.'cfg(windows)']` 门控）+ 3 条 RPC |
| D2 | P1 | **当** 用户关闭开关或执行卸载，**系统应** 干净移除该键并回传结果，**使得** 不留空壳。 | `"registry.unregister"` → `{ok:true, removed:true}`，随后 `reg query "HKCU\Software\Marguerite"` 退出码 1；幂等：二次调用 `{ok:true, removed:false, reason:"ABSENT"}`；设置页开关 `registry.enabled` 置 false 后再首启，键**不再出现**。 | 卸载脚本 `installer/`(~30 行) + 设置页(~80 行) + 6 语言 key |

---

## 4. 优先级裁定（P0 只留 2 条线）

| 线 | 判定 | 理由 |
|---|---|---|
| A 代码审查 | **P0** | 数据源已在仓库内（`session_changes::file_changes` + `codeintel`），零外部依赖；纯 Rust + webui 可在本轮闭环；可用 `dispatch_sync` 单测 + `git apply --check` 做**确定性**验收，天然满足「无证据不得声称完成」。用户价值密度最高（每次改完代码都用得上）。 |
| C 任务悬浮球 | **P0** | 审计指出的是**断链**而非缺能力 —— `PET_OVERLAY_LABEL` 的 `WebviewWindowBuilder` 已跑通同类窗口，本轮只需「新 label + RPC 接线 + 事件回传」，属接线工作，改动面最小；且它是「在场性」这条产品主线的核心缺口，A 的产出（审查完成）正好需要 C 的提醒通道来送达。 |
| B 小程序 | **P1**（上传 P2） | 三平台模板 + 预览/上传依赖微信/抖音/支付宝开发者工具 CLI 与开放平台凭证，**当前环境不可验证**，与约束 1 直接冲突；强行列 P0 会导致交付无法出具证据。先做「生成 + 离线诊断/修复」这一可验证的一半。 |
| D 注册表 | **P1** | 本体是最便宜的一条（3 个 RPC + 一个模块），但验收必须走完「打包 → 静默安装 → 卸载残留」全周期，链路长度远超 A/C；且对用户价值是**合规性**而非日常效率。建议本轮之后立即接（可与 A/C 并行认领，不与 P0 争带宽）。 |

---

## 5. 约束（写死，评审时逐条对照）

1. **无新鲜证据不得声称完成**：权威门禁 `bash scripts/verify.sh --clean --all`（27 项），`[SKIP]` **不算**通过。
2. **RPC 双写**：任何新方法必须同时改 `core/src/gateway/protocol.rs` 的 `SUPPORTED_METHODS` 与 `core/src/gateway/methods.rs` 分派臂，否则 `check-rpc-contract.mjs` 判「幽灵声明」（前端入口静默消失）。
3. **文案 6 语言齐平**：`de/en/es/fr/ja/zh-Hans` 六份同加，键数量必须相等（已有守卫在 `verify.sh` 内）。
4. **禁 `git checkout/restore/stash`**；工作区长期有他人未提交改动 → 每次改动**最小 scope**，不碰无关文件。
5. **桌面能力必须走 gateway RPC**：出货 UI 是 `webui/dist`；改 `gui/src` 下的 React **无效**。允许改 `gui/src-tauri/src/*.rs`（窗口/注册表宿主侧），其行为须由 RPC 触发并可断言。
6. 线 A/C 的模型调用走既有 `model/llm.rs` + `model/router.rs`，不自建 HTTP 客户端；长任务必须挂 `tool_cycle::CircuitBreaker`。

---

## 6. 风险与待确认（3 条）

| # | 风险 / 待确认 | 缓解 | 待确认问题 |
|---|---|---|---|
| R1 | **审查结论的确定性**：若问题识别全靠模型，输出不稳定，「一键修复」会打出坏补丁。 | 两级策略：规则类（未使用导入、危险 API、明显 panic、clippy 级）**确定性命中**；语义类才走模型。**任何 `fix_patch` 必须先过 `git apply --check` 才计入 `applied`**，否则降级为 `skipped + reason`。 | 语义类问题的 severity 分界由谁定标？（建议本轮只出 `warn/info`，不出 `error`） |
| R2 | **多窗口的 Windows 差异**：`task-ball` / `conversation-float` 用「透明 + 无边框 + 置顶」组合，在 DWM、多显示器、全屏应用下有平台坑，可能挡住用户操作。 | 明确红线：**不做点击穿透**、**不置顶于全屏独占应用之上**、只跟随主显示器；窗口异常时 `taskBall.show` 返回错误而不是静默不出现。 | 是否接受「浮球在任务栏也占一格（可关闭）」？建议默认**不占**任务栏。 |
| R3 | **注册表被读成「驻留」**：往注册表写东西在受管环境会被安全审计拦。 | 只写 HKCU、绝不写 `Run` 自启、默认开关值需拍板、并提供一键清除 + 卸载清理；上线前过 `check-secrets.py` 与安全自查。 | 默认值取「安装时写、首启也补写」还是「默认关闭由用户显式开启」？（建议：**默认关闭**，设置项文案写明写入位置） |

---

## 7. 交付判定（Definition of Done，逐线）

| 线 | DoD |
|---|---|
| A | `review.diff` / `review.applyFix` 单测绿；`dsh-code-review.plugin.json` 可加载；webui 审查面板可点通；`check-rpc-contract.mjs` 通过；六份 locale 键数相等；`verify.sh --clean --all` 无新增 FAIL/SKIP。 |
| C | `taskBall.*` 6 条 RPC 单测绿（含幂等、角标一致性、熔断告警）；`gui/src-tauri` 窗口单测断言 label；设置开关可关；`verify.sh` 绿。 |
| B1/B2 | `miniapp.scaffold` 三平台各产一份可 `node --check` 的工程；`diagnose → fix → diagnose` 问题数严格下降。 |
| D | `reg query` 三断言（HKCU 有 / HKLM 无 / Run 无）+ 卸载后 `reg query` 退 1。 |
