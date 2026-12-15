<!-- 本分册由 docs/agents/04-gotchas.md 按主题拆出（拆分日 2026-11-01；原册 127636 B / 1044 行，超「分册 ≤ 32 KiB」约定 4 倍）。
     哨兵行以下的正文是从原文件**逐字节搬运**的条目，一字未改；每条上方 `<!-- source: ... -->` 记录其在原文件里的行区间。
     新增同主题的坑请写进本册，不要写回 04-gotchas.md —— 它现在只是索引。 -->

## 4.x 已知坑 · 分册：双引擎与审批面（安全响应头 / 审批队列与 REST 面 / 会话键 / 事件标记 / 权限矩阵）

<!-- ==== BODY: 以下正文逐字节搬运自 docs/agents/04-gotchas.md（2026-11-01 快照）==== -->
<!-- source: 04-gotchas.md L53-70 -->
- **🛡️ 同一份控制台，两个引擎，只有一边下发安全响应头**（R53 实测）。`/control` 由 **Rust** 网关托管
  （真机 18801），但 CSP / `X-Frame-Options` / `nosniff` / `Referrer-Policy` **只在 pyengine** 的
  `SecurityHeadersMiddleware` 里下发 —— Rust 侧一个都没有。于是 `webui/e2e/preview-origin-csp.spec.ts`
  拿到的是**空 CSP**（`Received string: ""`），而它钉的正是「控制台允许隔离的 localhost 预览源、
  其余一律收紧」这条安全边界。**判据**：别搜关键词就下「断言过期」的结论 —— 该文案在
  `pyengine/src/opensquilla/gateway/middleware.py` 里一直存在（我第一遍只搜了 `webui/`，差点误判成
  「文案全仓消失 = 断言过期」）。✅ 已修：`core/src/gateway/server.rs` 新增 `CONTROL_UI_CSP` +
  `control_ui_security_headers_layer`（挂在 router 最外层，覆盖静态托管与 SPA fallback 两条产出路径），
  判定口径逐条对齐 pyengine `_is_control_ui_request`（GET/HEAD、at-or-below `/control`、排除
  `/api`/`/ws`/`/health*`）；`control_ui.enabled` 在 Rust 侧没有该字段，按 `enabled = true` 处理。
  跨实现守卫 `test_control_ui_security_headers_match_pyengine_middleware`（`include_str!` 解析 Python
  源码里的 CSP 拼接 + 三个头，逐字比对；**变异实测**：把 Rust 的 `frame-src` 改成 `'none'` → 判红并
  同时打印两侧全文）。真机复核：`/control/` 四个头齐备、`/api/health` 一个都没有；headless 探针
  （`%TEMP%\csp_violation_probe.cjs`）在 `/control/`、`/control/settings`、`/control/chat` 三个路由上
  **securitypolicyviolation 事件为 0**（页面照常渲染 2000+ 节点）→ CSP 没有把控制台打坏。
  ⚠️ 同一现象的另一面（**已由 R54 处理**）：控制台加载即打 13 个 501。其中审批那 8 条已修（见下一条——
  它不是噪声，是**功能坏掉**）；剩 `GET /api/system/update`（3）与 `POST /api/elevated-mode`（2）待前端按能力降级。

<!-- source: 04-gotchas.md L71-96 -->
- **🚨 控制台点「允许」曾经永远不生效 —— 审批的 REST 面只有 pyengine 有**（R54 实测定位 + 已修）。
  `/control` 由 **Rust** 网关托管，抬升审批的 `chat.send` / 链式执行器也是 **Rust**（挂起项注册进
  `guard::approval_registry`），但 WebUI 的审批卡片**只通过 REST** 做快照与裁决
  （`useChatApprovals.ts` 的 `fetchSnapshot` → `GET /api/approvals`、`resolveApproval` →
  `POST /api/approvals/resolve`；推送才走 WS `session.event.approval`）。而 Rust 网关对
  `/api/approvals*` 一律回 **501**（只有 pyengine `app.py` 实现了这几条）—— 于是**「允许」按钮
  打不通**，链式执行器只能等审批超时按 fail-closed 判失败，功能等于坏掉（`approval_registry.rs`
  头注释还把 `/api/approvals` 列为 WebUI 的三条裁决链路之一 = 文档承诺了、代码没兑现）。
  ✅ 已修：新增 `core/src/gateway/approvals.rs`（`GET /api/approvals` 快照 + `POST /api/approvals/resolve`），
  契约按 pyengine `api_approvals / api_approvals_resolve` 对齐；写接口照 pyengine `_same_origin` 做**同源校验**
  （带 `Origin` 必须与请求 authority 同源，且 authority 必须是回环 —— 第二条挡 DNS rebinding；无 `Origin`
  的 curl/桌面客户端放行），拒绝时回 pyengine 同款 `403 {"code":"FORBIDDEN_ORIGIN"}`。
  注册表新增只读 `pending_snapshots()` / 门控新增 `live_pending()`（**不能**用消费式的 `outcome()` 做列表查询，
  那会把待裁决项判掉）。
  **证据**：真机 18801 → `GET` 200 `{"pending":[],"mode":"prompt",…}`（此前 501）、未知 id 404、跨源 403、
  同源 Origin 放行、缺 id 400；`chain/executor.rs::approval_survives_console_rest_round_trip` 跑**真实 HTTP
  往返**——执行器抬升审批 → 后台任务拉快照拿 id → POST 裁决 → 断言步骤**真的执行成功**。
  **变异实测**：摘掉路由 → 该用例 `审批挂起后在 6s 内未被快照暴露`、HTTP 用例 `快照应 200: HTTP/1.1 501`（有牙）。
  ⚠️ 诚实边界：快照只覆盖**本进程**（Rust 引擎）的队列；侧车自己的审批队列归 pyengine 的 `/api/approvals`，
  双引擎同在时两侧互不可见，跨队列合并/未命中转发**尚未实现**。
  ⚠️ 仍未修的两个 501（同一现象的剩余部分）：`GET /api/system/update`（更新横幅）、`POST /api/elevated-mode`
  （pyengine 的按会话提权开关，Rust 引擎没有这个概念）—— 这两条该由**前端**按能力降级，而不是在 Rust 里造语义。
  ✅ **R57 更正**：这两个死调用前端**已经**在正确降级（`useChatElevatedMode` 把 403/404/405/501 一律当「本部署不支持」
  并永久闩锁、同时清掉 localStorage 里的假开关；`UpdateBanner` 对 `!response.ok` 直接 return，真通道是注入的
  `#Marguerite-data[data-update]`）。它们是**噪声**，不是缺陷 —— 不要再按缺陷去「修」。

<!-- source: 04-gotchas.md L97-111 -->
- **🔗 两侧审批队列各说各话：侧车抬起的审批「卡片推得到、点『允许』什么也不发生」**（R57 实测定位 + 已修）。
  双引擎下 Rust 引擎与侧车**各有一份审批队列**（Rust 在 `guard::approval_registry`，侧车在它的 `ApprovalQueue`），
  而控制台只连 Rust 网关。实测（隔离双引擎网关，**等侧车就绪后**）：经 `exec.approval.request` 造出一条真实的
  **侧车侧**挂起审批 → `GET /api/approvals` 回 **`pending: []`** → `POST /api/approvals/resolve` 回 **404**
  「approval is missing or does not match」→ 复查侧车队列仍是 `pending: true, resolved: false`：
  **用户点了「允许」，审批原地不动**。
  ✅ 已修：`gateway/approvals.rs` 快照**合并**两侧（`merge_pending` 按 id 去重，本进程在前），裁决时本进程未命中就
  **转发**给侧车 `/api/approvals/resolve`（带共享 token；2s 拉快照 / 5s 转发，侧车不可用则回自己的 404 ——
  绝不假装成功，也不把界面挂住）。
  **证据**：同一探针（`%TEMP%\cross_queue_approval_probe.cjs`）修后 —— `rustSnapshotPending: 1`、`resolveStatus: 200`、
  侧车回包 `{"approved":true,"resolved":true,"resolution":"approved"}`、复查侧车队列 `pending:false, resolved:true`
  （两个不同 approval id 各复现一次）。守卫：`merge_pending_keeps_both_queues_without_duplicating_ids`、
  `forward_resolve_returns_none_when_sidecar_is_unreachable`。
  ⚠️ 探针坑：侧车 boot 可长达 ~90s，**不等它「不再回 Rust 的 NOT_IMPLEMENTED」就测，测到的是纯 Rust 模式**。

<!-- source: 04-gotchas.md L112-161 -->
- **🔁 同一族的第三面：状态查询被转给了「不持有它的那一侧」——审批卡片重连后自己折叠**（R65 定位 + 已修）。
  `exec.approval.status` / `plugin.approval.status` 在 `PY_ENGINE_PREFIXES` 里（`method` 前缀 `exec.approval.`），
  而 Rust 网关**没有**任何 `approval.status` 处理分支 → 一座**Rust 抬起的**挂起审批，其状态探测被代理到侧车；
  侧车队列对它一无所知，如实回 `found: false`。前端 `statusResolution` 把 `found:false` 解读为**终态**
  `unavailable`（`useChatApprovals.ts`），`applyApprovalStatus` 又是单调的（`if (!current?.resolution)` 才写），
  于是卡片永久折叠成「审批已不可用」——**用户再也点不了「允许」**，只能等超时 fail-closed。
  触发条件很窄但真实：页面**重连**（`_state === 'connected'`）后的恢复扫描会为每条未决中断探一次状态。
  **变异证据**（本轮实测）：把 `methods.rs` 的拦截改成 `if false && …` →
  `dispatch_answers_status_for_rust_raised_approval` 立刻判红，报的正是线上症状
  `RpcError { code: "SIDECAR_STARTING", message: "exec.approval.status 依赖 Python 引擎，它仍在启动中…" }`。
  ✅ 已修两处：
  1. **内核侧**（持有方作答）：`gateway/approvals.rs` 新增 `registry_status`（先查本进程注册表，命中回
     `found/pending:true`，**超时项不答**——`pending_snapshots()` 已按 `live_pending()` 过滤；`plugin.` 命名空间
     一律不越界作答；`deadline` 如实 `null`，因为 `PendingApproval` 只有单调 `Instant`）+ `missing_status`
     （与 pyengine `approval_lookup_status_rpc_payload` 的缺省分支**逐字段同形**）；`methods.rs` 在
     `chat.clarify` 拦截之后、`PY_FIRST_METHODS` / `is_python_method` **之前**插入
     「本进程未命中 → 转发侧车 → 两侧皆无才回缺省」的 forward-on-miss。
  2. **前端侧**（少做一次多余的事）：`handleConnectionState` 原来在**首次连接**也跑
     `reconcileLocalApprovalStatuses` —— 而首次连接的快照（`hydrateApprovals` 刚拉到的那份）才是更新的事实，
     再扫一遍只会把裁决权交给不持有该 id 的队列。现改为 `sawDisconnect` 门控：只有**真的断过**才扫。
  守卫：`registry_status_answers_only_for_live_local_exec_approvals`、`registry_status_ignores_timed_out_pending`、
  `missing_status_matches_the_pyengine_lookup_shape`、`dispatch_answers_status_for_rust_raised_approval`（路线级，
  经真实 `methods::dispatch`），以及前端 `useChatApprovals.contracts.test.ts` 新增的
  「首次连接不扫状态队列」用例（变异：去掉门控即红，报出它多发的那次 `exec.approval.status` 调用）。
  ⚠️ 这是 R54 / R56 / R57 / R61 同族的**又一个实例**，共同模式：**某一侧对某个 id 的「不知道」被当成了另一侧的「不存在」**。
  新加任何 `*.approval.*` RPC 时，先回答「谁持有这条数据、谁有权回答『没有』」。
  ⚠️ 与已知偶发的关系：`webui/e2e/approval-card.spec.ts` 的 live 用例曾偶发红过一次（点「允许」后等不到 outcome 行）。
  机制上这条缺陷**恰好能产生同样现象**：该用例的审批快照是 `page.route` 假造的，id 不属于任何一侧；
  修复前页面加载即触发状态扫描 → 转发侧车 → `found:false` → 卡片在点击前就被判终态折叠（点击自然等不到 → 断言红）。
  修复后首次连接不再扫描，且内核对自己的 id 必定作答。⚠️ R65 当轮**未复现**该偶发（只跑了单测层），所以没有把它记为「根因已证」。
  ✅ **2026-10-28 补记：该偶发已确定性复现，且根因是另一条独立缺陷**（R65 的修复没有覆盖它）——
  `useChatSessionSubscription.ts::applySubscriptionSnapshot` 在
  `isStreaming && !hasActiveInterrupt && !liveTaskSnapshot` 时调用 `resetStreamLiveTurnState()` 清掉整条 live turn，
  **却不重挂审批/澄清帧**。而**点击「允许」会让 `hasActiveInterrupt` 立刻变 false**：只要订阅快照在这次点击之后落地，
  已裁决的结果行连同整条气泡一起被抹掉 → 页面回落到「暂无消息」，而顶部角标仍报「1 approvals pending」。
  与 `onLiveSnapshot` 路径的不对称正是证据：`useChatRpcEventHandlers.ts::restoreLiveTurnSnapshot` 重置后**有**
  `options.reappendInterruptFrames?.()`（注释写着「卡片会消失」），订阅路径漏了这一步。
  ✅ 修法：`useChatSessionSubscription` 选项新增 `reappendInterruptFrames?`，在 `resetStreamLiveTurnState()` **之后**调用；
  `ChatView.vue` 因 `chatApprovals` 晚于订阅创建，先挂转发壳、创建后接上 `chatApprovals.appendPendingInterrupts`（它重挂的是
  `approvalEntries` 全部条目，含已裁决的结果行；fold 按 id 去重，重挂幂等）。
  守卫：单测「re-appends interrupt records when an authoritative idle snapshot clears a stale live turn」
  （变异：去掉那次调用 → `expected "vi.fn()" to be called 1 times, but got 0 times`）；
  e2e「a late authoritative idle snapshot keeps the approved outcome row」——用 `page.routeWebSocket` +
  `connectToServer()` 转发帧、只把 `sessions.messages.subscribe` / `sessions.messages.snapshot` 的**响应**压后 2s
  （2s < `SESSION_SNAPSHOT_BUDGET_MS` 3s，所以是「晚到」不是「丢失」），让裁决**必定**早于权威空闲快照落地。
  ⚠️ **不要用 CDP `Network.emulateNetworkConditions` 复现这条**：实测它**不影响 WebSocket 帧**（加了 300ms 延迟的版本
  在「修复被禁用」的构建上照样通过，是个假绿）。变异实测（禁用那次调用 + 上述 2s 压后）：红出来的断言与门禁现场**逐字节同形**
  （找不到 `approval-outcome`、`region "Chat conversation": No messages yet.`、`status: 1 approvals pending`）。
  修复后 `approval-card.spec.ts` 9 passed / 2 skipped，整层 **97 passed ≥ 基线 96**（棘轮 95 → **96**）。

<!-- source: 04-gotchas.md L173-190 -->
- **🔌 会话键请求头改了一半 —— 每次按会话取附件/产物都 404**（R55 实测定位 + 已修）。
  控制台把会话键放在**请求头**里：`webui/src/utils/chat/attachmentAccess.ts` 在发请求前会删掉所有含
  `token`/`session` 的查询参数（`CREDENTIAL_QUERY_KEYS`），所以 URL 携带的键必然被丢弃。品牌改名把
  src/ 的头改成了 `x-Marguerite-session-key`（15+ 处），而 **pyengine 的四个读取点只认旧名
  `x-opensquilla-session-key`**（`attachments.py` / `artifacts.py`×2 / `artifact_preview.py`）→
  每个按会话鉴权的下载都解析成「没有会话」并回 **404**。e2e 侧同时有 4 处断言还在用旧名
  （`attachment-drag-upload` / `artifact-card`×3），即**两边都以为对方还叫旧名**。
  ✅ 已修：新增 `pyengine/src/opensquilla/gateway/session_key.py::request_session_key()` 作为唯一解析入口
  （品牌名头 → 旧名头 → 查询参数；头优先是刻意的——URL 里的凭据会进日志/Referer），四个读取点全部改用它；
  e2e 的 4 处断言改成品牌名。
  **判据**：`pyengine/tests/unit/gateway/test_session_key_header_contract.py` 三件事——①真机路由用**品牌名头**
  能 200 下载（修复前 404，实测红）②解析优先级真值表 ③**跨实现源码守卫**：控制台 HEAD 发的头名必须落在网关
  接受清单里（前端再改名就会在这里红）。e2e 侧 `e2e/brand-keys.guard.spec.ts` 新增同向守卫：扫 `src/` 得出
  实际发送的头名，任何 spec 断言了别的拼写就精确报出行号。**变异实测**：把 spec 改回旧名 →
  `attachment-drag-upload.spec.ts:439 … → src/ sends x-marguerite-session-key`。
  ⚠️ 教训：`brand-keys.guard.spec.ts` 里原本把 `x-opensquilla-session-key` 写在「仍然正确、别乱改」的
  白名单注释里（写着「15 uses in src/」），**那条注释已过期**，反而护着群里最旧的用法 —— 白名单注释也会腐烂。

<!-- source: 04-gotchas.md L955-965 -->
- **📡 复用别人家的 `kind` 发事件，必须同时带「我是谁」的标记**（2026-10-31 产线接线实测 + 已修）。
  `line.run` 为了**不新增事件名**（新增要先补进 `types/rpc.ts` 的 `RpcEventMap`，那里已落后于真实订阅面），
  直接复用了编排的 `kind:"orchestration"` + 同一套相位词表。后果不是报错而是**双重呈现 + 标签说谎**：
  `composables/chat/useOrchestrationRuns.ts` 只看 `kind`，`run_started` 就建一条泳道，且
  `form` 缺省兜底成 `'swarm'` ⇒ 一条 panel 产线在对话流里同时长出「表单=swarm 的编排卡」和它自己的回执卡。
  ✅ 后端在 `publish_frame` 里钉 `engine:"line"`，前端在**入口**（`handleFrame`）按引擎排除，
  不在渲染层猜 `runId` 前缀（前缀是会改的字符串，引擎归属是契约）。
  ⚠️ 反过来 `useTeamBoard` **故意不过滤**：同一批帧也喂进 `member_registry::observe`，
  只滤事件流会让实时看板比它的快照还空 —— 过滤与否取决于两侧是否同源，不是"能滤就滤"。
  **通用判据：任何"借用既有事件 kind"的实现，落地前先问消费方有几个、各自的缺省兜底会把这个新形状解释成什么。**

<!-- source: 04-gotchas.md L966-980 -->
- **🔓 权限矩阵的 `Confirm` 格必须吃 RPC 层的 `confirmed=true`，否则确认弹窗是安慰剂**（2026-10-31 产线真机 + 已修）。
  `gate_form`（`gateway/orchestrate.rs`）把形态映射成授权等级后交给 `PermissionMatrix::check(user_mode, autonomy, confirmed)`，
  但矩阵里 **`Plan × Mutating` 和 `MinimalDoIt × Mutating` 两格无视 `trusted`**（只有 `DoIt × HighAutonomy` 认这把钥匙），
  于是它们恒回 `Confirm`。产线阶段 → 形态的映射把 `solo` 判成 `SubAgent` = `Mutating` ⇒
  **默认档位 `standard_plan` 下任何产线永远发不出去**：用户点了「确认派单」，弹窗关闭、回执不出、
  只把闸门理由当 toast 弹回来（重复追问叠了三层 toast）。这不是"确认流程没做好"，是**没有任何用户动作能满足的判据**。
  ✅ 已修：`gate_form` 增加 `MatrixDecision::Confirm { .. } if confirmed => Ok(())` ——
  钥匙落在 **RPC 边界**而不是矩阵内部：矩阵的 `trusted` 语义是 `guard::trust` 的会话级记忆，
  改它会把工具派发的授权面一起放宽（同型先例见 `guard/permission_matrix.rs` 里"参数级信任静默失效"那条注释）。
  `Deny` 格**不吃**这把钥匙（档位纪律不由一次确认改写），由 `gate_form_confirmation_is_a_key_not_a_placebo`
  与 `line.rs::confirmation_opens_the_confirm_cells_but_never_a_deny` 分别钉住"确认有效"和"确认不改纪律"。
  ⚠️ **新增任何"需要人工确认"的 RPC 时，实测路径必须走完确认之后那一步**：只看"弹窗出现"就签收，
  等于把安慰剂当药。判据：同一个请求 `confirmed=true` 发两次，第二次必须落到真实执行（或真实执行失败的理由），
  不能落回 `*_CONFIRM_REQUIRED`。

<!-- source: 04-gotchas.md L1001-1012 -->
- **🤝 setup 期同步读 `supportsMethod` ⇒ hello 帧晚到就永久空目录**（2026-10-31 产线真机 + 已修）。
  `stores/rpc.ts` 的 `_state` 处理器把 `state` 置为 `connected` 时先清 `methods=[]`，真正的方法表要等
  **随后一帧 hello** 的 `features.methods` 才填上；`gateway/protocol.rs` 那侧也是连上后分帧下发。
  `catalog.ts` 的 `available = computed(() => rpc.supportsMethod('line.catalog'))` 若没有任何响应式依赖
  被后续写过（computed 无依赖 ⇒ **永久缓存第一次的值**），setup 期那一次 `store.load()` 扑空就再不会重来：
  同一条产线刷新两次，一次形状与预设齐全、一次整套目录空掉还挂着"目录不可用"，
  而 `line.preflight`/`line.run` 照常工作 —— 局部可用掩盖了整块缺失，最难查的那种。
  ✅ 已修：`useLineWorkflow.ts:527` 补 `watch(catalogAvailable, …)`，可用性翻正且目录仍空时重载一次并补预演。
  ⚠️ 两条可复用的：① 依赖"能力是否被声明"的 store 加载，**必须挂在可用性翻转上重试**，不能只做 setup 期一次；
  ② 写这类单测时 mock 的 `supportsMethod` 必须**返回真响应式源**（`ref`），返回 `vi.fn()` 常量会让 computed
  缓存成常量，测试"永远通过"却什么都没测（本轮把 `useLineWorkflow.test.ts` 的 rpc mock 改成共享 `ref` 才测出这条）。

