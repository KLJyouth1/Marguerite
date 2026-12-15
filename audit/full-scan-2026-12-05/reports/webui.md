# webui 审计报告

> 审计对象：`webui/`（D:\Downloads\Marguerite，分支 `muse-bridge`，HEAD `55c28b78`）
> 审计方式：**只读**。未修改仓库代码/配置/文档；未运行 cargo/npm/pytest/verify.sh/构建；未做任何 git checkout/restore/stash/clean。
> 本报告是本次唯一写入的文件：`audit/full-scan-2026-12-05/reports/webui.md`。

## 1. 范围与方法

- scope 清单：`audit/full-scan-2026-12-05/scopes/webui.txt`，**2177 个文件全部存在**，合计 **122.4 MB**。
- 文件构成：`webui/src` 1862（.ts 1426 / .vue 432 / .js 61 等，src 内文本文件合计 **507,933 行**）、`webui/public` 165（82.6 MB，其中 `public/play/riftstrike` 60.1 MB）、`webui/e2e` 80（71 个 *.spec.ts）、`webui/scripts` 46、其余 locale/配置/媒体 24。
- src 细分：非测试文本 1029 个；测试文件（.test./.spec.）**754** 个；`components` 下非测试 .vue 325 个；`views` 60 个；`composables` 407 个文件；`stores` 19 个；`api` 11 个；`router` 20 个。
- 路由：`sharedRoutes` 57 条、`webRoutes` 4 条、`desktopRoutes` 3 条 + `index.ts` 4 条别名/兜底；`keepAlive: true` 路由 **26 条、23 个不同缓存 key**。
- 覆盖分档（如实）：
  - **deep 40**：完整读过主体逻辑/契约（rpc 客户端与 store、路由全部、关键 composable、ErrorBoundary/GatewayFailureBanner、i18n/rpc 守卫脚本等）。
  - **medium 26**：读过接口/结构/关键段（ChatView、useChatHistory、useChatRenderedMessages、SettingsDialog、CodingWorkspace、SshCollabView、BrowserCockpitView 等）。
  - **scan-only 2111**：仅机器扫描或目录级判断（e2e 71 spec、locales 6 份 x 11151 key、public 二进制、themes 60 文件、studio/design 大部分组件等）。
  - **未读内容但已统计**：0（2177 个路径全部做过类型/行数/大小/引用统计；但“统计过”不等于“读过”）。
- 使用的手法（均可复核，脚本未落盘）：
  1. `read`/`grep` 逐文件读关键段；`git diff --stat/--numstat`、`git status --porcelain` 看未提交面（webui **290 文件 +12,006/−4,201 行**，另 49 个未跟踪文件/目录）。
  2. 全 src 正则扫描：`setInterval/setTimeout/addEventListener/WebSocket/EventSource`、`v-html/innerHTML/eval`、`localStorage/sessionStorage`、`TODO/FIXME/未实现/not-wired`、`supportsMethod(`。
  3. i18n 结构对账：6 个 locale 扁平化后逐 key 比对；反向扫描 t('x') 字面量（7494 个 key，0 个缺字典）；模板 CJK 与脚本 CJK 分别统计。
  4. 路由/能力对账：`SUPPORTED_METHODS`（core/src/gateway/protocol.rs）、Python `scopes.py`、Rust dispatch 臂三集合求差；常量形式 `supportsMethod` 逐个解析。
  5. 组件接线图：按 `import ... from '*.vue'` 构建 432 个组件的入边，找“无任何 import”的组件；再扫模板里出现但脚本未引用的 PascalCase 标签。
  6. 与门禁脚本对读：`webui/scripts/check-rpc-contract.mjs`、`check-i18n.mjs`、`check-chat-security.mjs`、`check-architecture.mjs`、根 `scripts/verify.sh`（webui/e2e 段）、`scripts/check-silent-failures.mjs` + 基线。

## 2. 结论摘要（≤10 条，按严重度）

1. **P0：0 条**（未发现可复现的崩溃/数据损坏/安全事故级前端缺陷）。前端在 XSS、token 存储、重连/超时、定时器清理上的实际工程水平高于同规模项目均值。
2. **P1（4 条）**：① 设置「高级」页 **3 个面板在模板里被引用但从未 import**（Vue 运行时解析失败→静默空白）；② 编程模式 `TestResultsTable` 同样未 import，且 `/modes/coding` 仍是硬编码假项目演示壳（真实接线层 394 行未挂载）；③ `meta.drafts.list` 未在 `SUPPORTED_METHODS` 声明 → 草稿恢复功能**永远不触发**（门禁只扫字面量，漏掉常量门控）；④ ChatView 的“跨路由保留”RPC 全局订阅在卸载时**故意不解除**，而 KeepAlive 上限 12 < 23 个缓存 key → 每次驱逐后回访都会新增一份订阅并留住整份消息闭包（无界内存增长）。
3. **P2（9 条）**：`SandboxView`（362 行 + 4 个测试）无任何路由；动态 import 失败无任何用户可见反馈（部署换版后点导航静默无反应）；聊天历史缓存对含 base64 附件的消息做 `JSON.parse(JSON.stringify())` 深拷贝（内存放大且丢 File）；整段历史每轮结束重算 markdown（缓存仅 500 条）；19 处硬编码中文 toast（i18n 守卫只查模板不查脚本字符串）；26 个 .vue 组件无任何 import（治理/实时用量/设备控制等能力被埋没）；SSH 远程网关允许 http/ws 明文；RiftStrike 51 个废弃构建包 29.8 MB 会随 `public/` 进安装包；`BrowserCockpitView` iframe 无 URL scheme 白名单（同源隔离待验证）。
4. **P3（8 条）**：三条常驻轮询——桌面端 license 15s 刷新、`GatewayFailureBanner` 连接后仍 5s 打 `/api/health`、VmConsole 5s 轮询 `sandbox.provider.capabilities`；e2e 71 个 spec 仅 18 个进 `--all` 门禁（53 个从未在完成声明里跑过，含 2 个 `expect(true)` 的 tmp 探针）；静默 catch 基线 **574 处**；`vitest-report.json` 是 2026-08-10 的旧产物仍入库（1.03 MB）连同 `color-hits2.txt`/.workbuddy/memory/3 个 *_tmp.py/_patrol.mjs 硬编码 D:/ 路径等脚手架残留；孤儿 `useVideoPipeline` 仍宣称“packs.execute 在 core 未实现”（实际早已实现）；artifact 预览 iframe 的 `allow-same-origin` 值未核实（安全硬化待验证）。
5. 正面结论（有证据）：**定时器/监听器清理基本无懈可击**——60 处 `setInterval` 仅 1 处无 `clearInterval`（模块级单例，见 §5）；6 个 three.js 渲染场景全部 `dispose()`+cancelAnimationFrame；RPC 重连有抖动退避（0.8–15s，绝不 0ms）、401/retryable=false 停连并给横幅、断线 outbox 上限 200、心跳/pong/tick 三重看门狗；长会话列表 **50 行阈值虚拟滚动**；token 只放 sessionStorage，URL ?token= 用后即抹；15 处 v-html 全部经 DOMPurify 或先转义；无 eval/new Function/EventSource。

## 3. 发现清单

| ID | 严重度 | 类别 | 位置 | 证据 | 对长期运行的影响 | 建议修复 |
|---|---|---|---|---|---|---|
| WEBUI-UI-01 | **P1** | 未接线/静默缺失 | `webui/src/components/settings/SettingsDialog.vue:248-250` | 模板使用 `<RecentActivityPanel />`、`<BudgetPanel />`、`<TaskCostPanel />`；该文件 import 区（313-355）**没有这三个 import**，全仓也无 `app.component(...)` 全局注册、vite 仅 vue() 插件（`webui/vite.config.ts`）。这三个 .vue 本身存在（各带测试） | 用户打开 设置→高级，最近活动/预算阈值/任务成本三块 UI **静默为空白**（生产无 warning），且无任何错误提示；与“面板已有单测”形成假绿 | 补 3 行 import；并加一条守卫：扫描模板 PascalCase 标签必须在脚本中有引用（见 §8-1） |
| WEBUI-UI-02 | **P1** | 未接线/演示壳 | `webui/src/components/marguerite/CodingWorkspace.vue:278,425-452`；`webui/src/components/coding/codingWorkspaceBridge.ts:1-18` | `<TestResultsTable :summary="testSummary" />`（278）无 import（import 区 355-361 无该组件）；`defaultProjects()` 返回 3 个硬编码项目（~/projects/marguerite-android 等）与假文件内容；394 行的真实接线层 `codingWorkspaceBridge.ts` **无任何 import**（全仓唯一引用是自己） | 编程模式的“测试结果表”永远不渲染；项目/文件树是演示数据，用户无法从该页操作真实仓库；真实网关能力（workspace.file.*/sandbox.terminal.*）已写好但被埋没 | 补 import；把 CodingWorkspace 切到 codingWorkspaceBridge（或删除演示壳并如实标 not-wired） |
| WEBUI-RPC-01 | **P1** | 能力门控失效 | `webui/src/composables/chat/useChatMetaDraftRecovery.ts:8,38`；`core/src/gateway/protocol.rs:757`；`pyengine/src/opensquilla/gateway/scopes.py:353`、`rpc_meta_runs.py:1011`；`webui/scripts/check-rpc-contract.mjs:26` | 前端 `supportsMethod(META_DRAFTS_LIST_METHOD)` 用常量门控；SUPPORTED_METHODS 只有 `meta.drafts.discard`（757），**没有 meta.drafts.list**；侧车已实现（rpc_meta_runs.py:1011）并登记 scope。守卫正则只匹配 supportsMethod('字面量')，常量写成 supportsMethod(VAR) 即绕过 | features.methods 永不包含该方法 → useChatMetaDraftRecovery 直接返回空 → **跨刷新草稿恢复永远不执行**（服务器草稿仍在，但用户看到草稿“丢了”）；同类风险：**93 个 Python 已实现方法未进 SUPPORTED_METHODS**（cron.add/meta.runs.*/sandbox.tokens.*/plans.cancelRun 等），任何按名字门控的入口都会永假 | 在 protocol.rs 补 meta.drafts.list；守卫支持常量解析（或反向守卫：scopes.py 方法必须⊆SUPPORTED_METHODS，逐组豁免） |
| WEBUI-MEM-01 | **P1** | 无界内存/订阅泄漏 | `webui/src/views/ChatView.vue:4132-4134,4288-4289,5349-5351,5566-5570`；`webui/src/components/AppRouterView.vue:9`；`webui/src/router/sharedRoutes.ts` | 注释明说 globalRpcUnsub **deliberately never torn down**；onUnmounted 只 `void globalRpcUnsub`（5570）；KeepAlive :max="12"（AppRouterView.vue:9）而带 keepAlive 的路由有 26 条/**23 个不同缓存 key** | 正常浏览 13+ 个带缓存的页面就会 LRU 驱逐 ChatView；再回聊天页时新建一份全局订阅，旧订阅仍挂在 RpcClient._listeners 上，闭包持有旧组件整份 messages（可能上千条、含 html 字符串）→ 每次“驱逐→回访”泄漏一份聊天历史，且 artifact.updated 等同会话事件会双处理器。24/7 桌面端会累积到 OOM | 把跨路由订阅提升为 App 级单例（放 App.vue/main.ts），或至少 onUnmounted 时 globalRpcUnsub?.()；同时把 KeepAlive max 与 keepAlive 路由数对齐或只保留真正需要的 3-5 个 |
| WEBUI-MEM-02 | P2 | 内存放大/数据形态丢失 | `webui/src/composables/chat/chatHistoryCache.ts:15-21,48`；`webui/src/utils/chat/attachments.ts:156-163`；`webui/src/types/chat.ts:26-31` | 缓存写入 `clone()=JSON.parse(JSON.stringify(value))`（19-21），上限只有“条数≤3000/会话、≤8 会话”（15-16,48），**无字节上限**；DisplayAttachment 同时保留 data（base64）、dataUrl（again base64）、非图片还有 downloadData；localFile: File 经 JSON 序列化后变成 {}（instanceof File 判据失效，见 attachmentAccess.ts:94 与 attachments.ts:224） | 用户粘 1 张 4 MB 图 = 单条消息内 ~8 MB base64，缓存 clone 再翻倍；切会话时缓存命中会深拷贝一次（再翻倍）→ 数张图即可让 WebView 堆涨数百 MB；同时“已上传未落盘”的 staged 附件在同页切换后只能退化到服务端 URL | 缓存只存“可重建的最小 msg 字段”（排除 base64 与 File）；或对附件摘要化（sha+name+size），需要时再拉；加总字节预算与 LRU |
| WEBUI-PERF-01 | P2 | 长会话性能 | `webui/src/composables/chat/useChatRenderedMessages.ts:392-400`；`webui/src/utils/chat/toParts.ts:125`；`webui/src/composables/chat/useChatTextRendering.ts:10,281-309` | renderedMessages 计算属性对每条 assistant 消息调用 toParts(..., renderMarkdown)，toParts 内 `html: renderMarkdown(msg.text)`；markdown 缓存 MARKDOWN_CACHE_MAX = 500 且按 FIFO 淘汰；该计算属性还读 isStreaming（293）与 interruptState（399），每轮开始/结束、每次审批状态变化都会整体重算 | 会话超过 500 条后，每条新消息/每轮收口都会把 500 条之外的历史重新 parse+sanitize；1000–2000 条时单次收口可产生秒级主线程卡顿（**待验证**：DevTools Performance 录 2000 条会话的 turn end，数 renderMarkdown 调用次数） | 按消息 id 缓存渲染结果（WeakMap 或版本号+LRU），只重算脏消息；或把 isStreaming 依赖从整个 computed 中拆出 |
| WEBUI-ROUTE-01 | P2 | 有 view 没路由 | `webui/src/views/SandboxView.vue:11` | 文件头自称“本视图不接路由（由协调者注册）”；`router/*.ts` 中不存在任何 sandbox 路由（全 router 目录 grep 无命中）；配套 views/sandbox/{cardModel,pickLogic,rng,schedule}.test.ts 全绿但 UI 不可达 | 362 行“微缩沙盘”可视化 + 4 个测试文件长期不可达，无人发现；属于“做完但没接线” | 注册路由（并进导航或设置目的地卡），或删除并删除测试，避免假覆盖 |
| WEBUI-ROUTE-02 | P2 | 错误无 UI（白屏边界） | `webui/src/router/index.ts:117-119`；`webui/src/components/AppRouterView.vue:2` | router.onError 只 clearPrimedSessionBootstrapAdmission()；全仓无 app.config.errorHandler、无 window.onunhandledrejection UI 处理（appControl.ts:430 只是巡检钩子）；ErrorBoundary 只能捕获已挂载视图的渲染异常，捕获不到 `() => import('@/views/X.vue')` 的 chunk 加载失败 | 网关换版/清缓存/断网重连后，旧页面点侧栏导航会**静默失败**（URL 不变、无 toast、无日志 UI），用户只能手动刷新；桌面端长时间不重启时必现 | router.onError 里识别 chunk load 失败并 location.reload() 或展示“版本已更新，请刷新”；补 app.config.errorHandler 到全局 toast |
| WEBUI-I18N-01 | P2 | i18n 缺口（用户可见乱语种） | `webui/src/views/chat/useChatUsageActions.ts:66-69,83-88`；`webui/src/components/sessions/SessionInspectDrawer.vue:364-410`；`webui/src/views/TaskWorkspaceView.vue:65,71`；`webui/src/views/ChannelsView.vue:1758`；`webui/src/views/ExpertCenterView.vue:711,715`；`webui/src/design/store.ts:549,569,611,965` | 扫描全 src 得到 **19 处 pushToast/notify(...中文...)**（上面 7 个文件）；而 i18n 守卫 check-i18n.mjs:243-258 的硬编码 CJK 只扫 .vue 的 <template>，且基线只有 **4 个文件/34 行**（webui/scripts/i18n-cjk-baseline.json） | 英/日/法/德/西语用户点“压缩上下文/回滚/打开产物”等动作时，**稳定收到中文 toast**；i18n 门禁全绿，属于“门禁看得见的都绿、看不见的照旧” | 这 19 处改走 t()；把 CJK 守卫扩到 .ts 的字符串字面量（先建基线，只降不升） |
| WEBUI-ORPHAN-01 | P2 | 被埋没的能力/死代码 | 见 §4 清单（26 个 .vue 无任何 import） | 以 import 边为准统计 432 个非测试 .vue：**26 个零入边**。其中 components/governance/{BlueprintCard,ReviewCard,RoleRouteTable}.vue 对应 api/governance.ts 里 **8 个 blueprint/review 函数无调用方**（reviewGet/reviewList/blueprintAnalyze/Draft/Get/List/Approve/Reject/Revise，85-198）；usage/LiveRunStats.vue 是 usage.runLive 唯一消费方（api/liveRun.ts），其孤儿化使实时运行看板能力整体不呈现 | 治理蓝图/红队评审、实时长任务看板、设备控制面板等已实现能力对用户不可见；API 与测试继续维护，成本照付、收益为零 | 逐项决定“接线或删除”；治理类若暂不上，删除 api/governance.ts 未用函数以免误导“已实现” |
| WEBUI-SEC-01 | P2 | 凭据明文传输 | `webui/src/utils/remoteGateway.ts:39-42`；`webui/src/views/SshCollabView.vue:447-462` | 远程团队网关只校验 http/https/ws/wss，**允许 http/ws**；applyRemote 把 token 写 sessionStorage 并让整站重连到该地址（location.assign('/control/chat')） | 内网/公网远程网关场景下，WS 握手 token 与全部 RPC 走明文；中间人可直接窃取团队网关凭据并注入响应 | 非 loopback 强制 https/wss（或明确“仅内网”二次确认 + 提示）；resolveRemoteEndpoints 返回 insecure:true 时 UI 阻断 |
| WEBUI-SEC-02 | P2（待验证） | iframe 隔离 | `webui/src/views/BrowserCockpitView.vue:106,299-302` | iframe `:src="iframeActive"` 直接取用户输入（iframeActive.value = iframeUrl.value.trim()，无 scheme 白名单），sandbox="allow-scripts allow-same-origin allow-forms allow-popups"；网关 CSP frame-src 'self' blob: http://*.localhost:*（core/src/gateway/server.rs:1827）允许同源页面进框 | 若同源下存在任何可渲染的用户 HTML（如 /control 下的静态产物），框内页面与主控制台**同源**，可读写 sessionStorage['marguerite.wsToken'] 并操作父页 → 控制台接管。当前入口需用户手动粘贴 URL，故定 P2 | 输入 scheme 白名单（只 http/https）+ 非 *.localhost 目标去掉 allow-same-origin；对 javascript:/data: 显式拒绝 |
| WEBUI-BUILD-01 | P2 | 构建/发布体积 | `webui/public/play/riftstrike/assets/`（55 个文件，31.4 MB） | public/play/riftstrike/index.html 只引用 4 个文件（index-DfQEAU9k.js / react-DdvnfLPw.js / three-BqEQ_siq.js / index-UKB2tPdm.css）；其余 **51 个是历史构建残留，合计 29.8 MB**；vite build 会把 public/ 原样拷入 dist，scripts/package_app.cmd 只复制 webui/dist | 安装包/每次发布白背 ~30 MB 死文件；仓库 clone 与 CI 缓存也持续变重（public/play/riftstrike 总计 60.1 MB） | 构建前清理或用脚本校验“index.html 引用集 = assets 目录集合”；把游戏改成独立发布物而不是 public 静态目录 |
| WEBUI-POLL-01 | P3 | 常驻轮询 | `webui/src/composables/desktopLicenseSync.ts:15,46-51` | POLL_INTERVAL_MS = 15_000，window.setInterval 常驻；失败时每 15s console.warn（37-39）；模块级 installed 单例，无停止入口 | 桌面端离线/授权服务异常时一天 5760 次请求 + 5760 条 warn；无退避/失败冷却 | 失败指数退避；连续失败 N 次后暂停，等用户打开 LicensePanel 再恢复 |
| WEBUI-POLL-02 | P3 | 常驻轮询 | `webui/src/components/GatewayFailureBanner.vue:139-147,230-238` | scheduleHealthProbe 成功后 finally 里固定 5_000 再探，healthPollingStopped 只在 unmount 置真；横幅本身只在 state!=='connected' && elapsed>=8s 才显示（65-69），**连接正常后探测也不停** | 整个应用生命周期每 5s 一次 /api/health（约 1.7 万次/天），长期运行无意义网络与网关日志 | 连上后停探（watch(rpc.state)），断线再启动；或退避到 60s |
| WEBUI-POLL-03 | P3 | 常驻轮询 | `webui/src/views/VmConsoleView.vue:57-65`；`webui/src/stores/vm.ts:441-444,385-434` | 页面每 5s vm.refresh()；refresh() 无条件 `void refreshBoundary()` → sandbox.provider.capabilities RPC；vmApiAvailable 为 false 时 vm 自身直接 return，只剩这一条 RPC | 只要停在该页，每 5s 一次 RPC（Rust 侧 docker 探测有 60s 缓存，但 RPC/日志/序列化仍白跑）；页面切走才停 | 边界探针只在挂载/手动刷新时跑，或与 vm 轮询解耦并设 60s |
| WEBUI-TEST-01 | P3 | 门禁覆盖缺口 | `scripts/verify.sh:1093-1112,1127,1133`；`webui/e2e/` | --all 只跑 WEBUI_E2E_GREEN 的 **18 个 spec**（基线 111 例），而 webui/e2e 共 **71 个 spec** → **53 个从不进门禁**（其中大量 test.skip(!LIVE) 与“需造数据”分支）；另有 e2e/tmp-404-probe.spec.ts:19、e2e/tmp-design-probe.spec.ts:17 两个 expect(true).toBe(true) 的空断言探针被提交 | “完成声明”只覆盖 25% 的 e2e 文件；聊天/侧栏/桌面端等高风险 spec 长期无门禁（且 2 个 tmp 探针永远绿，稀释信号） | 把 tmp-* 删除或移出 e2e；按季度把 backlog 文件逐个转绿；LIVE 类改成 mock 网关可跑的确定性用例 |
| WEBUI-DEBT-01 | P3 | 质量债（静默失败） | `scripts/silent-failures-baseline.json`；`webui/src/**` | 基线含 **416 条/574 次**已知“捕获后不提示也不上报”（empty-catch 240、silent-catch 310、silent-promise-catch 24），generatedAt 2026-11-30；verify.sh 的 webui 类型检查会跑该守卫 | 只有“新增”被拦；574 处旧账仍在，排障时“点了没反应/无错误”会持续出现，且基线规模掩盖真实增长 | 每迭代清 10-20 处并收紧基线；优先清 stores/app.ts(12)、stores/rpc.ts(9)、lib/rpc.ts(8) |
| WEBUI-DEBT-02 | P3 | 陈旧产物/脚手架 | `webui/vitest-report.json`；`webui/color-hits2.txt`；`webui/.workbuddy/memory/*.md`；`webui/scripts/{brace_check_tmp.py,check_knowledge_card_tmp.py,insert_card_i18n.py}`；`webui/scripts/_patrol.mjs:8` | vitest-report.json mtime **2026-08-10**、1.03 MB、3059 例（与当前 754 个测试文件/未提交 1.2 万行无关）；color-hits2.txt 是 3121 B 的颜色审计输出；.workbuddy/memory 是 2026-08-13/14 的 agent 会话记忆；3 个 *_tmp.py 自称“一次性辅助工具”；_patrol.mjs 默认输出写死 D:/Downloads/Marguerite/artifacts/... | 仓库里混入个人路径与一次性产物；vitest-report.json 会被误当“最近一次测试全绿”的证据（实际是 4 个月前） | 删除或移入 artifacts/（已被 gitignore）；CI 产物不入库；_patrol.mjs 改环境变量必填 |
| WEBUI-DEBT-03 | P3 | 陈旧能力宣称 | `webui/src/composables/useVideoPipeline.ts:16-18,155,243-248` | 文件头与失败文案仍写“packs.execute RPC 在 core 未实现”，但 packs.execute 早在 protocol.rs:374 声明、methods.rs:991 真实分派；generateState 恒为 'not-wired'（155），requestGenerate() 恒失败（243）；该模块只有测试引用（无生产消费者） | 误导后续维护者“RPC 不存在”；若有人复用该状态机，会把已实现能力继续标成未接线 | 删除该孤儿模块（生产用 useVideoGeneration 已走真实 packs.execute），或修正文案并接线 |
| WEBUI-DEBT-04 | P3 | 安全硬化（待验证） | `webui/src/components/workbench/ArtifactPreviewPanel.vue:159-170`；`webui/src/utils/workbench/artifactPreview.ts:113-139` | artifact 预览 iframe 已带 `:sandbox="htmlSandbox"` 且 markdown 走 DOMPurify + 原生 DOM 双白名单（**未见可利用 XSS**）；但 `htmlSandbox` 常量定义在本次未读到，`allow-same-origin` 是否包含未确认 | 若 sandbox 含 allow-same-origin，需与“独立预览源”设计（CSP 注释里的 http://p-<token>.localhost）成对确认；否则用户 HTML 产物可能读到控制台源 | 待验证：读 ArtifactPreviewPanel.vue 的 htmlSandbox 常量与 preview-origin-csp.spec.ts 的断言；确认预览源始终为独立 origin |

（P0：0 条；P1：4 条；P2：9 条；P3：8 条；合计 21 条，按严重度排序，未凑数。）


## 4. 半成品 / 未接线清单

### 4.1 无任何 import 的 .vue（432 个非测试组件中的 26 个，按入边统计）
`components/Card.vue`、`QuantumMarguerite.vue`、`a11y/StatusLiveRegion.vue`、`chat/ChatModelIndicator.vue`、`chat/TurnChangeSummary.vue`、`governance/BlueprintCard.vue`、`governance/ReviewCard.vue`、`governance/RoleRouteTable.vue`、`island/DeviceIslandNode.vue`、`marguerite/AuditLedger.vue`、`marguerite/BrowserControlPanel.vue`、`marguerite/DeviceControlBar.vue`、`marguerite/FaraLocalModelPrompt.vue`、`marguerite/FullAuthorizationToggle.vue`、`marguerite/LicenseStatus.vue`、`marguerite/PhoneControlPanel.vue`、`marguerite/TaskHeartbeatBar.vue`、`marguerite/TestResultsTable.vue`、`marguerite/WebAppTester.vue`、`settings/BudgetPanel.vue`、`settings/RecentActivityPanel.vue`、`settings/TaskCostPanel.vue`、`setup/SetupPresetCard.vue`、`skills/SkillCard.vue`、`splash/MargheritaCrest.vue`、`usage/LiveRunStats.vue`、`workbench/BrowserPreviewPanel.vue`、`views/SandboxView.vue`。
（注：`BudgetPanel/RecentActivityPanel/TaskCostPanel` 是“模板引用但未 import”，见 WEBUI-UI-01；其余是彻底无入边。）

### 4.2 明确的“未接线/等待后端”能力（代码自述 + 证据）
- **设备控制**：`useDeviceControl.ts:508,597,635` 直接返回“设备控制未接线：后端命令尚未实现”；`DeviceControlBar.vue:215` 同口径 backendWired=false；`AuditLedger.vue`（363 行，设计见 `docs/design/device-control-2026-11-30.md §4.5`）与 `FullAuthorizationToggle.vue` 均无入边。
- **浏览器控制**：`BrowserControlPanel.vue:208` 默认未接线；`WebAppTester.vue:177` runState='not-wired'，无 runner 注入。
- **本地 VM**：`stores/vm.ts:9-15` 明说网关无 vm.*（本审计确认 SUPPORTED_METHODS 无 vm.status），/vm-console 是“等待网关”诚实态（设计可接受，但它是**已上线路由**，用户会看到整页等待）。
- **视频生成**：生产链 `useVideoGeneration.ts` 已走 packs.execute，但脚本/音频/剪辑三类节点无执行器（NO_EXECUTOR，143-145）；孤儿 `useVideoPipeline` 恒 not-wired（见 WEBUI-DEBT-03）。
- **协作方舟（Ark）执行器**：`capabilities/packs/arkExecutor.ts:22-24` 明说不走 packs.execute（core 无 ark 处理器）；registry 中 6 个 ark 包 `missing: 'packs.execute 的 ark-* 执行器（阶段 4 联调）'`（`ark.ts:66,120,174,226,279`）。
- **Governance（红队盲审/蓝图门）**：RPC 与组件都在（`api/governance.ts`、`components/governance/*`），但 **8 个导出无调用方**，组件无入边 → 能力整体不可达。
- **工作台原生表面**：`workbench/browserItems.ts:42` 注释“当前桌面壳未实现原生表面命令”。
- **编程模式真实接线层**：`components/coding/codingWorkspaceBridge.ts` 394 行、自带完整错误信封与注释，**零消费者**（未跟踪文件，git status 显示 ?? webui/src/components/coding/）。
- **桌面 License 状态面板**：`components/marguerite/LicenseStatus.vue` 无入边（设置里另有 settings/LicensePanel.vue 在用）。

### 4.3 未提交工作区里的半成品信号（只读观察，不做价值判断）
- webui 未提交 diff：**290 个文件、+12,006/−4,201 行**；最大改动集中在 `studio/components/StudioCanvas.vue`（+1014/−691）、5 份 locale（各 +735~774）、`views/StudioView.vue`（+500/−204）、`studio/model.ts`（+296）、`ChatComposer.vue`（+231/−134）。
- 未跟踪（??）49 项，包含整套 Studio EDL/候选对比/版本回滚面板、VM 控制台、手机配对、BackgroundTaskTab/TaskBriefCard、`features/formation/{GroupPanel,groupApi}`、`components/coding/`、`components/engine/`、`components/vm/`、`stores/vm.ts`、`views/VmConsoleView.vue` 等——**其中 components/coding/codingWorkspaceBridge.ts 零消费者**（4.2），其余新组件已挂载（抽样 BackgroundTaskTab→RightSidebar、TaskBriefCard→ChatView、PhonePairingPanel→SettingsDialog、GroupPanel→FormationView、studio/*→StudioView）。
- 结论：未提交面**不是“废弃分支”**，而是活跃演进；但它让 `vitest-report.json`（4 个月前）与 README 中的测试数彻底失真，**不能作为任何“已验证”证据**。

## 5. 长期运行稳定性专项

### 5.1 定时器 / 监听器 / 订阅
- **setInterval 清理：60 处，仅 1 处无 clearInterval**：`composables/desktopLicenseSync.ts`（模块级单例，安装一次→设计上常驻，见 WEBUI-POLL-01）。其余 59 处全部在 onUnmounted/onBeforeUnmount/onScopeDispose 或关闭回调里清理（抽样核对：GatewayFailureBanner:240-244、ChatView:2655、useChatStallWatchdog:399+414、useChatSidebarPanels:314-335、useAgentsData:44-45、SessionsLedger:252、AttentionLayer:75,162）。
- **addEventListener：203 处，仅 7 个文件无 removeEventListener**：其中 6 个是“单例/一次性 DOM 节点”（useBgm.ts 单例 audio、shell/boot/watchdog.ts 自停等）；TextPart.vue 的 3 处绑在 v-html 每次重建的按钮上，随节点回收，不构成 document 级泄漏。
- **WebSocket**：仅 2 处——lib/rpc.ts:617（有完整代数/心跳/退避/停止语义，见下）与 SshCollabView.vue:373（探测 socket 有 8s 超时与 finish 收尾）。无 EventSource。
- **KeepAlive 订阅**：见 WEBUI-MEM-01（唯一确认的泄漏面）。
- **three.js**：13 个引入 three 的模块中 6 个渲染场景（DeviceTwinScene、Island3D、IslandGameScene、world3d/scene、ridgeScene、SandboxScene）全部同时具备 dispose() 与 cancelAnimationFrame；其余为纯构建函数。
- **结论：未见“定时器/Listener 泄漏”，见 1 条“订阅泄漏”。**

### 5.2 网关不可用 / 断线 / 401 / 500 / 超时
- **WebSocket 断线**：有指数退避+抖动（0.8→x1.7→≤15s，lib/rpc.ts:1056-1078）、断线 outbox（≤200 条，439-494）、连接回收时只读方法白名单重放（≤2 次，878-889）、ping/pong 20s 与 tick 看门狗（981-1047）、seq 断档即换代（1002-1028）。**401 / retryable=false 会停掉自动重连并保留原因**（924-947），由 GatewayFailureBanner 展示并提供重连/重启/看日志（GatewayFailureBanner.vue:65-69,208-228）。
- **loading 永挂**：抽样的 useRpcCall（useRpc.ts:88-134，finally 复位）、Sessions 列表（useSessions.ts:1148-1176，有界重试 1/3/8s）、历史恢复（useChatHistoryRecovery.ts:59-118，有界退避且“重试中不复位预算”）均在 finally 复位；**未发现“永久 loading”路径**。
- **无限重试**：未发现；历史重试、会话重试、RPC 重连、sidecar 启动重试（lib/rpc.ts:291-316，≤6 次/≈24s）全部有上界。
- **REST 401**：GatewayFailureBanner.vue:71-97 专门用 /api/approvals 探“health 200 但 REST 401”的分裂态；缺 token 时 401 只 console.warn，不刷 UI 错误（设计取舍）。
- **例外**：chunk 加载失败无 UI（WEBUI-ROUTE-02）。

### 5.3 流式渲染增长 / 大列表
- **虚拟滚动已实现**：ChatMessageList.vue:186-198，阈值 50 行，useDynamicWindow 实测行高 + 上下 spacer；短会话全量渲染。长会话 DOM 不随消息数线性增长（正面结论）。
- **流式合并渲染**：useChatStream.ts:584-636 用 rAF 合并 + 33ms 下限 + 隐藏页 250ms 兜底，避免逐 token 重渲染；单条消息增量 append（565-578）。
- **仍存在的增长面**：① 消息数组本身不裁剪（只由历史分页决定，最多 3000 条进缓存上限，见 WEBUI-MEM-02）；② 历史渲染 O(n) 重算（WEBUI-PERF-01）。
- **流空闲超时**：默认 630s（useChatStream.ts:40），且审批等待时暂停（712-727），结束时会 push 一条超时错误行（699-705），不会静默卡死。

### 5.4 状态：持久化 / 竞态 / 乐观回滚
- 持久化：shellLayout 带 version:1 与迁移（stores/shellLayout.ts:57-73,200-232）；workspaceMode 有旧 key 迁移+失败留痕（172-185）；rpc 的 WS URL 在 localStorage、token 在 sessionStorage（stores/rpc.ts:96-107）。
- 竞态：历史加载有 historyRequestSeq 代数守卫（useChatHistory.ts:629,679,687）；市场目录有 request === listRequest 守卫（market/useMarketCatalog.ts:221-234）；AgentMemory/ContentSearch 有 seq !== requestSeq 守卫；消息合并有 mergeSessionsList 容忍缺失（useSessions.ts:1111-1146）。
- 乐观更新：审批 append-only + 幂等（useChatApprovals.ts:542,782）、路由反馈有显式 rollback（useChatRouteFeedback.ts:70-100）、Design store 有 rollbackOps（design/store.ts:587-611）、计划回滚走 plans.rollback 且保留历史修订（useChatPlans.ts:672-690）。**未发现“乐观更新失败不回滚”的路径**。
- 例外：useRpcCall 对标记 retryable 的错误**不判幂等**就重放一次（useRpc.ts:115-129，注释自认），但当前 17 个调用点都是读方法（我扫描 useRpcCall/useRequest 全部调用点，无写方法），属“潜在坑”而非现状缺陷。

### 5.5 安全面
- **XSS**：15 处 v-html 全部有消毒链——assistant markdown → marked + DOMPurify（useChatTextRendering.ts:83-176,299-302，且 hook 里限制 class/src/align/URI）；TextPart 的 code 装饰只 createElement/textContent；ansiToHtml 先转义（workbench/ansi.ts:34-39）；FTS 片段先 HTML 转义再注入 <mark>（utils/searchSnippet.ts:7-15）；artifact markdown 走 DOMPurify + 原生 DOM 二次白名单（utils/workbench/artifactPreview.ts:87-139）。**未发现可利用 v-html**。
- **token**：只在 sessionStorage（stores/rpc.ts:79,104）；?token= 深链用后即 history.replaceState 抹掉（84-88）；分享/导出明确禁止携带 token（check-chat-security.mjs 对 useChatMarkdownExport/ChatArtifactList 的断言）。
- **外链**：window.open 3 处全部 noopener,noreferrer（SupportDiagnosticsMenu:194、artifactAccess:256、RiftStrikeView:88）；markdown 外链强制 target=_blank + rel（useChatTextRendering.ts:149-156）。
- **iframe**：RiftStrike 是同源自带游戏（无 sandbox，因需要指针锁定/localStorage；供应链而非远程风险，P3 级）；BrowserCockpit 见 WEBUI-SEC-02。
- **结论：无 P0/P1 安全发现；2 条 P2 硬化项。**

## 6. 测试与门禁缺口

1. **e2e 覆盖 18/71**：verify.sh --all 只跑 WEBUI_E2E_GREEN 18 个文件（111 例基线、2 例 skip 上限），53 个 spec 从未进入完成声明（WEBUI-TEST-01）。2 个 tmp-* 空断言探针仍在目录里。
2. **单元测试规模与新鲜度**：src 内 754 个测试文件；vitest-report.json 记录 3059 例全绿但是 **2026-08-10** 的产物；本次未运行测试（禁令），**无法证明当前 12,006 行未提交改动 + 49 个未跟踪项仍全绿**。这是本次审计最大的证据空白。
3. **i18n 门禁**：6 个 locale key 完全对齐（各 11151 key），en/zh 泄漏检查、未定义 key 扫描都在；**但硬编码 CJK 只扫 .vue 模板**（check-i18n.mjs:243-258），脚本里的 19 处中文 toast 与 shellCopy 等数据表不在守卫范围。
4. **RPC 契约门禁**：正向（supportsMethod 字面量 ⊆ SUPPORTED_METHODS）、反向（声明 ⊆ 实现）、双实现白名单都做了，强于多数项目；**盲区是常量门控**（实测漏掉 meta.drafts.list）与“Python 已实现但未声明”（93 条）。
5. **组件接线门禁**：不存在。模板引用未 import 的组件（WEBUI-UI-01/02）能通过 vue-tsc（strictTemplates 未开）与全部单测。建议补守卫（§8-1）。
6. **架构/安全门禁**：check-architecture.mjs（平台全局、live-turn 分层墙）、check-chat-security.mjs（artifact token、导出、附件 URL、DOMPurify 绕过）都在 npm run typecheck 链上，属有效门禁。
7. **静默失败门禁**：scripts/check-silent-failures.mjs + 574 条基线，机制正确（只降不升），但基数过大。
8. **构建**：npm run build = typecheck + build:artifact（含 4 个 dist 后校验），流水线完整；本次**未运行**，无法确认当前源码可构建（见 §7）。

## 7. 未覆盖边界

- **未运行任何命令**（硬约束）：typecheck/build/unit/e2e 全部未跑；因此“当前工作区是否可通过 vue-tsc 与 3059 例单测”**未验证**。验证方法：`cd webui && npm run typecheck && npm run test:unit`（按 BRIEF 不应由审计执行）。
- **754 个测试文件**只做了“未使用 import/only/skip”机器扫描，未逐个审测试质量（是否只测 mock、断言强度）。
- **themes/ 60 个文件、studio/ 63、design/ 26、features/ 47、workbench/ 27、island/ 30+** 只做了引用/模式扫描；RiftStrike 60 MB 游戏源码（55 个压缩 bundle）与 public 二进制（图片/字体/视频/GLB/HDR）未阅读。
- **6 份 locale 共 66,906 条译文**：只做了 key 对齐与“与 en 相同值”统计（de 695 / es 508 / fr 661 / ja 343；多为专有名词/技术词，未见明显漏翻），未做逐条语义/语气审校。
- **e2e 53 个未进门禁的 spec**：只统计了 test.skip 条件，未读断言内容。
- **webui/scripts 46 个脚本**：读了 5 个核心守卫（rpc/i18n/architecture/index-injection/chat-security）+ verify-dist、scan-cjk 片段；其余 30+ 个（对比度/主题/色彩/审计注入脚本）未读。
- **App.vue（2954 行）**只读了定时器/生命周期/错误接线相关段落，未逐段审 2954 行模板与脚本。
- **views/ChatView.vue（6015 行）**读了约 10% 关键段（生命周期、订阅、草稿、历史、发送接线），未审全部 60+ 控制器装配。
- **components/chat/ChatComposer.vue（3123 行）**、views/SkillsView.vue（2733）、views/CronView.vue（2525）、composables/setup/useSetupCatalog.ts（3913）等大文件仅结构扫描。
- **api/governance.ts 等 11 个 API 模块**读了导出与调用方统计，未逐行审请求/错误处理。
- **跨 scope 交叉验证有限**：meta.drafts.list 的结论依赖 core/protocol.rs 与 pyengine/scopes.py；其余“后端未实现”判断基于前端自述与 SUPPORTED_METHODS，未逐个下钻 Rust/Python 实现。

## 8. 建议的下一步（按 ROI 排序，≤10）

1. **加“组件接线”守卫**（半天，收益最高）：扫描每个 .vue 的根模板，PascalCase 标签必须在脚本中被引用或在白名单（RouterLink 等）；同时把 strictTemplates: true 打开。立刻能锁死 WEBUI-UI-01/02 这类“测过的组件从不渲染”。
2. **修 4 条 P1**：补 SettingsDialog 3 个 import（含单测覆盖 Advanced 分区渲染）；补 CodingWorkspace 的 TestResultsTable 决定（接线或删）；protocol.rs 补 meta.drafts.list；把 ChatView 全局订阅提升为 App 级单例并清理 KeepAlive 上限/路由清单。
3. **把 93 个 Python 已实现方法按组纳入 SUPPORTED_METHODS 或显式登记豁免**，并把守卫扩展到常量/反向集合。这是“能力已实现但 UI 永远看不到”的批量根因。
4. **给 router.onError 加“版本已更新，请刷新”兜底 + 全局 app.config.errorHandler 转 toast**；顺手把 ErrorBoundary 的覆盖边界写进注释。
5. **历史渲染与缓存重构**：消息渲染结果按 id 缓存；history cache 只存可重建字段、排除 base64/File、加字节预算。可同时解 WEBUI-MEM-02 与 WEBUI-PERF-01。
6. **清 29.8 MB 废弃 RiftStrike bundle**，并加“index.html 引用集 == assets 集”校验；public/ 二进制总量纳入发布审查。
7. **清理死代码（26 个孤儿组件 + 8 个 governance API）**：先按“接线/删除”二分，删除的同步删测试；useVideoPipeline 一并处理。
8. **i18n 收口**：19 处中文 toast 改 t()；把 CJK 守卫扩到脚本字符串（基线起步）；shellCopy 按注释补齐 6 语言或如实降级标注。
9. **轮询治理**：license 15s 加失败退避；health 探测连上即停；VM 边界探针挂载/手动触发。三项合并可显著降低长期后台请求与日志噪声。
10. **e2e backlog 逐季转绿**：删 2 个 tmp 探针；优先把 sessions-hub / sidebar / chat / session-race / interaction-recovery 转成确定性用例纳入 --all；同时把 vitest-report.json 从仓库移除，改由 CI 产物承接。

---

### 附：本次审计的“可复现数字”清单
- scope 2177 文件 / 122.4 MB；src 文本 507,933 行；测试 754 文件。
- 60 setInterval（1 处无 clear）；203 addEventListener（7 文件无 remove）；2 new WebSocket；0 EventSource。
- 15 v-html；5 innerHTML=；0 eval；0 new Function。
- 6 locale 各 11,151 key（完全对齐）；源内 7,494 个 t() 字面量 key，缺字典 0；19 处中文 toast 硬编码。
- 26 个无 import 的 .vue；4 个模板引用未 import 的组件（SettingsDialog×3、CodingWorkspace×1）。
- SUPPORTED_METHODS 596 条；Python scopes 307 条；**93 条 Python 方法未声明**；字面量 rpc.call 59 个全部有实现。
- 71 个 e2e spec，进门禁 18，未进门禁 53；2 个 expect(true) 探针。
- public/play/riftstrike/assets 55 个文件，仅 4 个被 index.html 引用，51 个废弃 29.8 MB。
- 静默 catch 基线 416 条 / 574 次。
- 未提交：webui 290 文件 +12,006/−4,201；未跟踪 49 项。

