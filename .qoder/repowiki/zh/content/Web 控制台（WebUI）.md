# Web 控制台（WebUI）

<cite>
**本文引用的文件**
- [webui/package.json](file://webui/package.json)
- [webui/src/router/index.ts](file://webui/src/router/index.ts)
- [scripts/page-budget.json](file://scripts/page-budget.json)
- [scripts/check-page-budget.py](file://scripts/check-page-budget.py)
- [webui/src/stores/rpc.ts](file://webui/src/stores/rpc.ts)
- [webui/src/lib/rpc.ts](file://webui/src/lib/rpc.ts)
- [webui/src/i18n/index.ts](file://webui/src/i18n/index.ts)
- [scripts/check-tokens-sync.mjs](file://scripts/check-tokens-sync.mjs)
- [platform/web/control.html](file://platform/web/control.html)
- [platform/web/index.html](file://platform/web/index.html)
</cite>

## 目录

1. [简介](#简介)
2. [项目结构与构建](#项目结构与构建)
3. [路由与页面预算管控](#路由与页面预算管控)
4. [RPC 客户端](#rpc-客户端)
5. [国际化](#国际化)
6. [与 Gateway 的真实交互](#与-gateway-的真实交互)
7. [开发者接入步骤](#开发者接入步骤)
8. [常见问题排查](#常见问题排查)
9. [结论](#结论)

---

## 简介

Web 控制台是 Marguerite 的单页前端：通过 Vite 构建静态资源后，由 Gateway 在 `/control/` 下以同域身份提供，并通过 WebSocket JSON-RPC 驱动会话、能力调用与事件推送。

它承担四类职责：

1. 把 Vue、Pinia、vue-i18n、vue-router 组织成可独立测试的控制台。
2. 用 `scripts/page-budget.json` 和对应脚本锁住视图与路由增长。
3. 用 `RpcClient` + `useRpcStore` 处理 token 注入、WS 连接、超时与断线重连。
4. 用 vue-i18n 维护英文优先、按需加载的中英多语言文案。

理解这四个边界，就足够新增页面、新增 RPC 方法或新增 i18n token 而不破坏门禁。

---

## 项目结构与构建

### package.json 中的构建任务

`webui/package.json` 把开发流程收敛为几个命令：

| 脚本 | 作用 |
|---|---|
| `dev` | 启动 Vite 开发服务器 |
| `build` | 先运行架构类型检查，再生产构建 |
| `build:artifact` | 校验欢迎页 i18n → vite build → 归一化产物 → 校验主题包 / 运行时包 → `verify-dist.mjs --write` |
| `verify:dist` | 仅验证已构建产物 |
| `verify:release-dist` | 禁止包含个人版权音乐后再验证 |
| `check:architecture` | 一次性运行 architecture、chat security、颜色、动效、圆角、主题契约、渠道图标 i18n、RPC 契约、index 注入契约、启动画面 i18n / 媒体、状态事件枚举等全部门禁 |
| `typecheck` | 执行 `check:architecture` 后做 `vue-tsc --noEmit` |
| `test:unit` / `test:unit:watch` | 使用 Vitest 运行单元测试 |
| `test:e2e` / `test:e2e:ui` / `test:e2e:debug` | Playwright 端到端测试 |

构建链的先后顺序非常重要：`scripts/check-splash-i18n.mjs`、`scripts/check-theme-bundle.mjs`、`scripts/check-runtime-bundle.mjs` 和 `scripts/verify-dist.mjs` 都在 `vite build` 之后执行，因此它们消费的是最终打包结果。任何把中文硬编码进非 `zh-Hans.json` 的行为，都会在这些脚本或 `check:tokens-sync` 中被发现。

**本节来源**
- [webui/package.json:1-79](file://webui/package.json#L1-L79)

### 静态托管路径

网关把控制台作为静态站点托管在 `/control/` 之下。`router/index.ts` 通过页面根节点 `#Marguerite-data` 上的 `data-base-path` 决定 history 基路径，默认回退到 `/control/`；若已有值则以末尾斜杠补齐，再由 `createWebHistory(basePath)` 生效。

因此：

- `index.html` 必须提供 `#Marguerite-data` 元素及其 `data-base-path`、`data-ws-token`、`data-locale`。
- SPA 内部的 history URL（例如 `/chat/new`）会以 `/control/chat/new` 形式匹配。
- 若容器被移到其它路径，只改 `data-base-path` 即可，无需重新声明路由。

需要注意，`platform/web/control.html` 是**官网生态导航中的控制台入口页**，不是 Web 控制台本体；真正的控制台 Shell 来自 Gateway 注入的同源 index 页面。新增控制台资源时应放在 webui 仓库中由 `vite build` 产出，而不是直接往 `platform/web` 追加 HTML。

```mermaid
flowchart TD
    Start["浏览器请求 /control"] --> Gate["Gateway 返回同源 index.html"]
    Gate --> Base["读取 #Marguerite-data<br/>data-base-path、data-ws-token、data-locale"]
    Base --> Router["createWebHistory(basePath)"]
    Router --> Build["加载 Vite 构建后的 JS/CSS"]
    Build --> App["创建 Vue 应用与全局 Pinia 存储"]
    App --> Init["初始化 i18n、主题、最后访问路由"]
    Init --> WS["useRpcStore.init() 建立 WS 并握手"]
    WS --> Hello["_hello → 下发 policy、auth、methods"]
    Hello --> Route["解析当前路由并渲染视图"]
```

**图示来源**
- [webui/src/router/index.ts:1-119](file://webui/src/router/index.ts#L1-L119)
- [webui/src/stores/rpc.ts:1-380](file://webui/src/stores/rpc.ts#L1-L380)

**本节来源**
- [webui/src/router/index.ts:1-30](file://webui/src/router/index.ts#L1-L30)
- [platform/web/control.html:1-133](file://platform/web/control.html#L1-L133)

---

## 路由与页面预算管控

### 路由组织

控制台路由集中在 `webui/src/router`：

| 文件 | 职责 |
|---|---|
| `index.ts` | 组装共享路由、按平台附加 web/desktop 路由、注册 NotFound、创建 router 实例、注册前置/后置钩子 |
| `sharedRoutes.ts` | 跨平台共享的路由表 |
| `webRoutes.ts` | 仅在具有 `hasWebConfig` 能力的平台上注册 |
| `desktopRoutes.ts` | 仅在桌面 `isDesktop` 为真时注册 |
| `meta.ts` | 共享路由元信息 |
| `chatRoute.ts` | `isChatRouteLocation` 判定，避免 chat 进入时重复订阅 |
| `lastRoute.ts` | 缓存上次的 path，下次启动恢复 |
| `scrollMemory.ts` | 进入 chat 前记录内容滚动位置，返回时恢复 |
| `legacyRedirects.ts` | 清理过期的 channel hash 书签 |

`index.ts` 按能力位拼接路由：

```mermaid
flowchart LR
    Shared["sharedRoutes"] --> Merge["routes 合并"]
    WebCap{"平台.hasWebConfig"} -->|是| Web["webRoutes"]
    WebCap -->|否| SkipWeb["省略 Web 路由"]
    Web --> Merge
    Desktop{"平台.isDesktop"} -->|是| Desk["desktopRoutes"]
    Desktop -->|否| SkipDesk["省略桌面对象路由"]
    Desk --> Merge
    Merge --> CatchAll["/:pathMatch(.*)* → NotFoundView"]
```

**图示来源**
- [webui/src/router/index.ts:14-46](file://webui/src/router/index.ts#L14-L46)

### 首屏标题语义

`routeTitle` 遵循三级降级：

1. 路由 `meta.titleKey` 对应的 i18n token。
2. 根据 route name 推导 `nav.<name>` token。
3. 最后回到 `meta.title` 或兜底 `'Marguerite'`。

只有当 i18n 实际就绪时，`applyRouteTitle` 才会写 `document.title`。这是为了避免首屏语言包尚未完成时，title 先出现英文、语言包加载完再跳成中文。

### 会话引导准入

进入 chat 视图之前，`router.beforeEach` 会调用 `primeSessionBootstrapAdmission()`；离开 chat 或遇到错误时清除该准入标志。目的是让可选 shell RPC 不能抢占 session subscribe / snapshot / history 的串行调度窗口。

### 页面与路由预算

`scripts/check-page-budget.py` 是当前仓库唯一的预算门禁：

1. 扫描 `webui/src/views/*.vue` 获取视图名集合。
2. 扫描 `sharedRoutes.ts`、`desktopRoutes.ts`、`webRoutes.ts` 中所有 `path:` 字面量。
3. 从 `scripts/page-budget.json` 读取 `views` 和 `routes` 两段。
4. 有效上限 = `max` + 已登记且理由非空的 `approved` 条目数。
5. 超出有效上限时失败。
6. 任何不在 `baseline` 或 `approved` 中的新条目报错，要求填写非空理由。
7. `max` 与 `baseline` 只许变好，只能删、不能随意放宽。

`page-budget.json` 的 `views.approved` 与 `routes.approved` 目前登记了设计稿画布、制片台、裂隙行动游戏、Mallow 桌宠、本地虚拟机控制台、模型资产市场、模式页等新增项，每一项都必须说明业务目的与是否占主 rail。

```mermaid
flowchart TD
    ScanViews["扫描 views/*.vue"] --> ScamRoutes["扫描 three router 文件的 path 字面量"]
    ScamRoutes --> Load["加载 page-budget.json"]
    Load --> Calc["effectiveMax = max + approved 数量"]
    Calc --> Count{"actual > effectiveMax ?"}
    Count -->|是| FailMax["FAIL：超过有效上限"]
    Count -->|否| CheckAdded{"是否在 baseline 或 approved？"}
    CheckAdded -->|否| FailName["FAIL：新增未登记理由"]
    CheckAdded -->|是| Done["PASS"]
```

**图示来源**
- [scripts/check-page-budget.py:1-200](file://scripts/check-page-budget.py#L1-L200)
- [scripts/page-budget.json:1-140](file://scripts/page-budget.json#L1-L140)

**本节来源**
- [webui/src/router/index.ts:47-119](file://webui/src/router/index.ts#L47-L119)
- [scripts/page-budget.json:1-140](file://scripts/page-budget.json#L1-L140)
- [scripts/check-page-budget.py:1-200](file://scripts/check-page-budget.py#L1-L200)

---

## RPC 客户端

控制台使用分层结构连接 Gateway：

- `webui/src/stores/rpc.ts`：Pinia store，负责 token 来源、连接生命周期、method 能力查询、调用等待上限。
- `webui/src/lib/rpc.ts`：`RpcClient`，负责序列号、ping/pong tick、outbox、自动重连、心跳、侧车启动期重试。

### token 注入来源

token 优先级如下：

1. URL `?token=` 深链接。
2. `localStorage['marguerite.wsUrl']` 中保存的连接地址。
3. `sessionStorage['marguerite.wsToken']`。
4. 页面根节点的 `#Marguerite-data[data-ws-token]`。

`consumeLinkTokenFromUrl()` 会把深链接 token 写入 `sessionStorage`，并立即替换 URL 去掉 `?token=`。这样 REST 辅助函数可以拿到同一个凭据，避免“WS 握手成功但 `/api/approvals` 等接口报 401”。

`init()` 还会把 gateway 注入的 token 回写到 `sessionStorage`。原因是桌面冷启动时只在内存中读到 token，而大量 REST 辅助函数只看 `sessionStorage['marguerite.wsToken']`。

### 防止重复握手

`stores/rpc.ts` 用模块级变量 `connectedToken` 记录本次加载已经使用过的 token。如果 `applyLinkTokenFromUrl()` 收到的 token 与上一次相同，只清洗地址栏，不再 `disconnect()` + `connect()`。否则会出现：

- 每次带 token 打开页面都触发一次完整 WS 握手。
- `disconnect()` 拒绝所有 in-flight 请求。
- `/channels` 的首载数据偶发失败。
- token 再次出现在地址栏与历史记录中。

### wsUrl 计算

`getDefaultRpcUrl()` 根据当前协议选择 `wss:` 或 `ws:`，然后拼上 `location.host` 和 `/ws`。这是 Gateway 的同源 WS 入口。

### seq 连续性校验与心跳

`lib/rpc.ts` 内部保持：

- `_lastSeq`：最近接收到的消息序号。
- `_lastFrameAt`：最近收到消息的时间。
- `_lastPingAt` / `_lastPongAt`：心跳时间戳。
- `_pingTimer`：定期发送 ping。
- `_pongWatchTimer`：检测 pong 超时。
- `_tickWatchTimer`：检测服务端 tick 超时。

收到任意帧时更新 `_lastSeq` 和 `_lastFrameAt`；如果 seq 不连续或长时间无活动，会触发重连。对 `_gap` 事件，store 层打印 `[RPC] Sequence gap detected:` 告警，供诊断工具定位断流原因。

### 断线重连

`RpcClient` 使用指数退避：

- 初始间隔 800ms。
- 最大间隔约 15000ms。
- 系数 1.7。
- 手工 `resumeReconnect()` 清除停止标记并重试。

若握手返回 `UNAUTHORIZED`，或错误明确携带 `retryable=false`，则停止自动重连，并把 `reconnectHaltedInfo` 暴露给界面显示原因。

### outbox 与幂等保护

断线期间的幂等读型调用默认进入 outbox，最多排队 200 条；连接恢复后按 FIFO 重放。写型调用应传 `queue: false`，交由上层 durable outbox 自行决定是否需要重放。对同一请求因 socket 回收导致的重放，客户端有 `_MAX_REPLAYS = 2` 的上界。

此外，`call()` 外层还有针对 `SIDECAR_STARTING` 的侧车启动期重试：失败不超过 6 次，延迟从 800ms 逐步到 6000ms，总上限约 24 秒，期间不打扰用户。

```mermaid
sequenceDiagram
    participant Store as "useRpcStore"
    participant Client as "RpcClient"
    participant WS as "WebSocket"
    participant GW as "Gateway"

    Store->>Client: "connect(url, token)"
    Client->>WS: "new WebSocket(url)"
    WS-->>Client: "onopen"
    Client->>GW: "等待 connect.challenge"
    GW-->>Client: "event: connect.challenge"
    Client->>GW: "connect request + token"
    GW-->>Client: "_hello: policy/auth/features.methods"
    Store->>Store: "填充 methods/unavailableMethods"
    Store->>Client: "call('xxx', params)"
    Client->>GW: "JSON-RPC req {id, method, params}"
    GW-->>Client: "res / event / _gap"
    alt "断线"
        Client->>Client: "_enQueueOutbox / 指数退避"
        Client->>WS: "重新建立连接"
        Client->>GW: "重放 outbox"
    end
```

**图示来源**
- [webui/src/stores/rpc.ts:1-380](file://webui/src/stores/rpc.ts#L1-L380)
- [webui/src/lib/rpc.ts:1-666](file://webui/src/lib/rpc.ts#L1-L666)

**本节来源**
- [webui/src/stores/rpc.ts:1-380](file://webui/src/stores/rpc.ts#L1-L380)
- [webui/src/lib/rpc.ts:1-666](file://webui/src/lib/rpc.ts#L1-L666)

---

## 国际化

### 语言包结构

i18n 位于 `webui/src/i18n` 和 `webui/src/locales`：

- `i18n/index.ts` 是唯一入口，导出默认 `i18n`、`t`、`isI18nReady`、`whenI18nReady`、`loadLocaleMessages`、`resolveInitialLocale`。
- `en.json` 作为唯一预加载 fallback，保证首次绘制不会出现空洞。
- `zh-Hans.json`、`ja.json`、`fr.json`、`de.json`、`es.json` 通过显式导入映射懒加载。
- 当前受支持语言列表为 `['en', 'zh-Hans', 'ja', 'fr', 'de', 'es']`。

### 初始语言解析顺序

1. `localStorage['marguerite-locale']`。
2. 桌面传入的系统语言。
3. 页面根节点的 `data-locale`。
4. `<html lang>`。
5. `navigator.languages`。
6. 默认英文。

系统语言排在 `data-locale` 前面，因为桌面 Gateway 会注入默认英文 `data-locale`，而真实系统偏好必须覆盖它。

### 为什么中英文经常混排

这个项目长期以英文作为唯一稳定锚点：

- 英文是所有语言的 fallback，缺失键直接返回英文原文。
- `defaultLocale` 和 `fallbackLocale` 都是 `en`。
- router title 的第三级回退就是 `meta.title`，即 `index.ts` 里写的英文字符串。
- 历史代码、组件、测试和门禁大量引用英文 key，而中文翻译文件可能仍在增量补充。
- `check-tokens-sync.mjs` 也体现同样的风格：它是品牌令牌三端同步的门禁，但注释、变量命名、分支判断仍以英文为主。

因此，新增文案应优先写英文 token，中文通过 `zh-Hans.json` 补齐；不能为了临时对齐直接在模板里写死中文。

### i18n token 对齐门禁

`scripts/check-tokens-sync.mjs` 虽然主要校对品牌与字体令牌，但它体现了本项目对“派生文件不得自说自话”的要求：

- 真源是 `design/tokens.json`。
- WebUI dark 主题 CSS、TUI Rust 主题、foundation 字体栈都要与该真源一致。
- 任何语义色主题必须登记，CSS 中出现但未登记的语义词也会被报错。
- 归档的前端不允许悄悄回归。

i18n token 的对齐机制与之类似：新增 token 必须同时出现在目标语言消息对象中，并由 `check:i18n` 或相关门禁保障；不能只加英文再加中文，也不允许手写派生中文。

```mermaid
flowchart LR
    NewText["新增 UI 文案"] --> En["写入 en.json 的 token"]
    En --> Zh["在 zh-Hans.json 写入翻译"]
    En --> Tui["需要时影响 tokens.json 派生"]
    Tui --> Gate["check:architecture / check-tokens-sync"]
    NewText --> Gate
    Gate --> Pass{"全部校验通过？"}
    Pass -->|是| Ship["进入构建与发布"]
    Pass -->|否| Fix["退回补齐 token 或登记异常"]
```

**图示来源**
- [webui/src/i18n/index.ts:1-170](file://webui/src/i18n/index.ts#L1-L170)
- [scripts/check-tokens-sync.mjs:1-200](file://scripts/check-tokens-sync.mjs#L1-L200)

**本节来源**
- [webui/src/i18n/index.ts:1-170](file://webui/src/i18n/index.ts#L1-L170)
- [scripts/check-tokens-sync.mjs:1-200](file://scripts/check-tokens-sync.mjs#L1-L200)

---

## 与 Gateway 的真实交互

SPA 与 Gateway 之间有两类通道：

1. HTTP：`/api/approvals`、`/api/system/update`、附件上传、权限检查等 REST 接口，依赖 `sessionStorage['marguerite.wsToken']` 传递认证上下文。
2. WebSocket JSON-RPC：`/ws` 上行 `req` 帧，下行 `res`、`event`、`_state`、`_hello`、`_reconnect_halted`、`_gap` 等帧。

### 握手阶段

1. 浏览器建立 WS。
2. Gateway 发送 `connect.challenge`。
3. 客户端回复包含 `auth` 的 connect request。
4. Gateway 返回 `_hello`，附带 `policy`、`auth.principal`、`features.methods`。
5. `useRpcStore` 把这些信息放入 Pinia，供 `supportsMethod`、`canManageProjectWorkspaces`、`canChooseProject` 使用。

### 会话驱动方式

控制台不轮询，而是：

- 用 `call()` 发起幂等的 read 请求。
- 用 `subscribe` 类事件订阅会话增量。
- 用 `on('_gap')` 观察 seq 跳变。
- 对可能被 abort 或超时的长请求使用 `signal` 和 timeout。
- 断线期间走 outbox 排队，减少“刚输入的消息没发出去”。

### 能力开关

Gateway 的 `_hello.features.methods` 是前端的能力清单：

- `supportsMethod(method)` 基于该方法名和 `unavailableMethods` 判定。
- 后端可以先注册 RPC，再把未实现的方法加入 `unavailableMethods`，前端据此隐藏按钮或显示“等待网关”，而不会直接抛出难以理解的底层错误。

### 错误分类

`lib/rpc.ts` 区分了几类错误：

| 错误 | 典型表现 | 原因 |
|---|---|---|
| `RpcTimeoutError` | 单个方法提示超时 | `timeoutMs` 到期或 `waitForConnection` 超时 |
| `RpcAbortError` | 调用被主动取消 | `AbortSignal.aborted` |
| `Disconnected` | 所有 in-flight 请求一起失败 | 主动 disconnect、socket 换代、重连回收 |
| `SIDECAR_STARTING` | 启动初期反复失败几次后变成功 | Python 侧车尚未就绪 |
| `UNAUTHORIZED` | 横幅显示具体原因，自动重连停止 | token 无效或会话失效 |
| `Not connected` | 写型调用立刻失败 | `queue: false` 时当前未连接 |

**本节来源**
- [webui/src/stores/rpc.ts:1-380](file://webui/src/stores/rpc.ts#L1-L380)
- [webui/src/lib/rpc.ts:1-666](file://webui/src/lib/rpc.ts#L1-L666)

---

## 开发者接入步骤

### 新增一个控制台页面

1. 在 `webui/src/views` 下新建 `XxxView.vue`。
2. 在 `webui/src/router/sharedRoutes.ts`、`webRoutes.ts` 或 `desktopRoutes.ts` 中增加一行 `path:` 注册。
3. 如果需要本地化，先在 `en.json` 添加 `nav.xxx` 或页面相关 token，再补 `zh-Hans.json`。
4. 在 `scripts/page-budget.json` 的 `routes.approved` 中登记路由，并填写非空理由。
5. 若新增视图属于真正的新能力而非“名称修正”，还需登记 `views.approved`。
6. 运行 `npm run check:architecture` 或 `python scripts/check-page-budget.py`，确认没有“未登记理由”的 FAIL。

注意：`baseline` 与 `max` 只许变好；如果要放宽上限，必须在提交说明中解释为什么容量增长是必要的。

### 新增一个 RPC 方法

1. 在后端注册方法名。
2. 调用方统一经过 `stores/rpc.ts` 的 `call()`。
3. 读型方法保持默认 `queue: true`，让断线时进入 outbox。
4. 有副作用的写型方法传 `queue: false`，让它在未连接时立刻失败。
5. 方法尚未稳定实现时，在后端把它加入 `unavailableMethods`，前端改用 `supportsMethod()` 控制可见性。
6. 若首次调用仍可能遇到侧车启动期 `SIDECAR_STARTING`，不要在上层直接弹窗，因为 `RpcClient.call()` 会自动重试有限次数。
7. 如需超时或主动取消，使用 `RpcCallOptions.timeoutMs` 与 `AbortSignal`。

### 新增 i18n token

1. 在 `webui/src/locales/en.json` 插入英文 token。
2. 在 `zh-Hans.json` 插入中文翻译。
3. 组件中通过 `t('token.key')` 引用；非 setup 模块通过 `@/i18n` 导出的 `t` 引用。
4. 不要硬编码中文字符串，也不要只在中文文件中补齐而忽略英文。
5. 若文案涉及品牌、主题或字体描述，还要检查 `scripts/check-tokens-sync.mjs` 和相关主题契约是否有额外守卫。
6. 新增语言时必须同时更新 `SUPPORTED_LOCALES` 和 `loaders`，否则切换语言会在 `normalizeLocale` 处静默回退。

### 变更 token 或样式令牌

1. 修改 `design/tokens.json`。
2. 运行 `check:architecture`，让 `check-tokens-sync.mjs` 校验 WebUI dark 主题、foundation 字体、TUI 主题是否漂移。
3. 若新增语义主题，必须把主题目录登记进 `semanticByTheme`；否则会报“主题存在但未登记语义色”。

**本节来源**
- [scripts/page-budget.json:1-140](file://scripts/page-budget.json#L1-L140)
- [scripts/check-page-budget.py:1-200](file://scripts/check-page-budget.py#L1-L200)
- [webui/src/i18n/index.ts:1-170](file://webui/src/i18n/index.ts#L1-L170)
- [scripts/check-tokens-sync.mjs:1-200](file://scripts/check-tokens-sync.mjs#L1-L200)
- [webui/src/stores/rpc.ts:1-380](file://webui/src/stores/rpc.ts#L1-L380)

---

## 常见问题排查

### 页面预算超标

**表现：**

- `python scripts/check-page-budget.py` 输出 `[FAIL] 新增路由 xxx 未在 page-budget.json 的 routes.approved 登记理由`。
- `[FAIL] 视图数 ... 超过有效上限`。
- 构建或持续集成标红。

**排查步骤：**

1. 确认新增的是真正的新视图或新 `path:` 字面量。
2. 查看 `scripts/page-budget.json` 对应段的 `max`、`baseline` 和 `approved`。
3. 若确实新增，在相应 `approved` 中登记**非空**理由。
4. 不要靠“删旧加新”来绕开：脚本会检查每个实际存在的名称是否在基线或已批准名单里。
5. 如果视图数量低于 `max`，脚本会输出 `[INFO] ... 可收紧 page-budget.json`，提示下次可以收紧上限。

### token 缺失导致 REST 报 401

**表现：**

- WS 握手成功，页面能进入。
- 控制台出现 `/api/approvals` 等接口 401。
- “Approvals snapshot failed” 之类告警刷屏。

**原因：**

- Gateway 注入的 `data-ws-token` 只会被 `loadConnectionSettings()` 读到，并未自动写入 `sessionStorage`。
- 部分 REST 辅助函数只读取 `sessionStorage['marguerite.wsToken']`。
- `main.ts` 中 `app.use(router)` 早于 `rpcStore.init()`，URL 里的 `?token=` 会在路由 finalize 阶段重新写入地址栏。
- 若不阻止重复握手，会多次握手、拒绝 in-flight 请求并再次暴露 token。

**修复方向：**

- 使用 `consumeLinkTokenFromUrl()` 提取 token、清理地址栏、写回 `sessionStorage`。
- 使用 `connectedToken` 判断“当前 token 已连接”，相同 token 不再断开重连。
- 对隐私模式等不可用 storage 的场景，保留各 REST 调用的注入兜底，并在 console 中留下可排查的记录。

### WS seq 不连续导致断流

**表现：**

- 控制台打印 `[RPC] Sequence gap detected:`。
- 长请求突然失败，或后续事件不再到达。
- 有时伴随“连接已回收”“已断开”错误。

**原因：**

- 上游消息序列不连续，或服务端侧已发生重排、连接回收或调度中断。
- 某个长请求的超时/中止被配置为 reconnect，连带回收整条 socket，使同连接上的其他调用也被拒绝。
- 心跳 ping/pong 或 tick 超时会让客户端认为链路失效。

**处理方向：**

- 检查 `_gap` 日志的具体 detail。
- 确认请求是否误用了 `abortAction: 'reconnect'`。
- 对于只读请求，使用默认的 outbox 排队语义，避免瞬时断网直接丢弃。
- 对写操作设置 `queue: false`，确保连接失效后立即失败，不让上层 outbox 重复触发副作用。
- 若自动重连长期停不下来，检查 `_reconnect_halted` 的 `code` 是否为 `UNAUTHORIZED` 或 `retryable=false`，并通过 `resumeReconnect()` 手动恢复。

### 首页标题跳动

**表现：**

- 页面标题先是英文，随后变成中文。
- 或者始终停留在英文 meta title。

**原因：**

- 语言包尚未就绪时就写了 `document.title`。
- 目标语言已经切换但对应的 locale message chunk 还没注册。

**修复方向：**

- 使用 `isI18nReady()` 控制首次写入。
- 使用 `whenI18nReady()` 等待首屏标题补偿。
- 通过 `loadLocaleMessages(code)` 注册消息，再由 `watch(locale)` 触发 `maybeSettleTitleReady()`。

**本节来源**
- [scripts/check-page-budget.py:1-200](file://scripts/check-page-budget.py#L1-L200)
- [webui/src/stores/rpc.ts:1-380](file://webui/src/stores/rpc.ts#L1-L380)
- [webui/src/lib/rpc.ts:1-666](file://webui/src/lib/rpc.ts#L1-L666)
- [webui/src/i18n/index.ts:1-170](file://webui/src/i18n/index.ts#L1-L170)

---

## 结论

Web 控制台是一套由 Gateway 同源托管、由 Vite 打包、用 Vue 3 组织的单页产品。它的关键约定有三条：

1. 路由与视图的增长受 `scripts/page-budget.json` 严格约束；新增项必须登记理由，`max` 与 `baseline` 只能变好。
2. WS 通信走 `stores/rpc.ts` 与 `lib/rpc.ts`，token 以 `?token=`、`sessionStorage`、`data-ws-token` 的固定优先级注入，重连、outbox、seq、心跳和侧车启动期行为都在这里收敛。
3. 文案必须以英文为默认锚点，通过 vue-i18n 按需加载其它语言；样式与品牌令牌由 `design/tokens.json` 和 `check-tokens-sync.mjs` 统一守卫。

新增页面、RPC 方法和 i18n token 时，只要遵循上述三条约定，就能在本地快速获得门禁反馈，而不是等到部署时才出现空白文案、401、预算越界或断流问题。