# MCP 真实 OAuth 接入设计（2026-11-30）

> 状态：设计 + 代码框架，未推送，未联调，未实测。
> 依据：第 12 批诚实状态机（`04471bd8`，`webui/src/composables/useMcpAuthorization.ts`），
> 状态 `authorized` 至今没有任何代码路径能写入。本批第一次给出让它被合法写入的条件，
> 并给出从有沙箱的滴滴、麦当劳先开始的落地路径。
> 核查日期：**2026-11-30**。所有官方来源见 §9；凡写“无公开入口”的，都是核查结论，不是猜测。

## 0. 最重要的核查结论：滴滴与麦当劳都没有公开的用户 OAuth 授权码流程

2026-11-30 核实结果（来源见 §9）：

| 服务 | 公开的鉴权方式 | 有无 OAuth 授权码 + PKCE 公开入口 | 沙箱 |
|---|---|---|---|
| 滴滴出行（DiDi MCP） | 个人 MCP Key，放在 URL 查询参数 `?key=YOUR_MCP_KEY`；控制台由个人滴滴账号登录后激活 | **无**。官方 MCP 文档只字未提 authorize / token 端点、scope、redirect_uri。滴滴开放平台企业版（DDES）用的是 OAuth 2.0 **client_credentials** + 每请求签名（Client ID / Client Secret / Sign Key），面向企业应用，不面向个人用户授权码流程，无 PKCE | 有。调试端点 `https://mcp.didichuxing.com/mcp-servers-sandbox?key=YOUR_MCP_KEY`，返回 Mock 数据，不产生真实订单 |
| 麦当劳中国（McDonald's China MCP） | 控制台直接签发的 MCP Token，`Authorization: Bearer <token>`；手机号验证登录后在控制台点“激活”申请 | **无**。Token 由控制台直接签发，没有公开的 authorize / token / refresh / revoke 端点，没有 scope 体系 | 无独立沙箱端点；同一套 Token + 同一台服务器，先用只读工具（优惠、活动日历查询）验证，再决定是否启用下单 |

这意味着本批任务书里“设计真实 OAuth 接入流程，从有沙箱的滴滴、麦当劳先开始”
必须拆成两条路，缺一不可，**不许把其中一条说成另一条**：

- **A 路（现实路径，滴滴 / 麦当劳现在就能走）**：“控制台签发凭证 + keyring 存放 +
  只读核查”。用户在服务方官方控制台完成身份验证（滴滴个人账号登录 / 麦当劳手机号验证），
  服务方签发凭证；Marguerite 只做三件事：安全存放、沙箱只读核查、按权限分级调用与撤销。
  这不是 OAuth 授权码流程，文档与 UI 里一律不写“OAuth 授权”，写“沙箱授权（控制台签发凭证）”。
- **B 路（框架路径，留给未来）**：标准 OAuth 2.0 授权码 + PKCE 全流程的代码框架
  （`useMcpOAuth.ts`）。端点全部是占位符常量，只有哪天某家服务方真的公开了
  authorize / token 端点、且 Noah 完成商务 / 开发者资质接洽后，才把占位符换成真地址。
  框架先行，是为了让 `authorized` 的写入条件、回调处理、token 生命周期管理只写一次，
  不因服务方不同而各写一套。

**`authorized` 首次被合法写入的条件（两条路共用，缺一不可）：**

1. 凭证已在 OS keyring 里（A 路是控制台签发的 Key/Token；B 路是 OAuth 换到的 access_token），
   且凭证本身不在 localStorage、不在日志、不在聊天记录里；
2. 用该凭证成功完成一次**只读核查调用**（滴滴：沙箱端点 `tools/list` 或 `taxi_estimate` 成功；
   麦当劳：只读工具如优惠 / 活动日历查询成功；B 路：token 端点返回后调一次服务方
   `userinfo` 或等价只读端点成功），且核查通过的权限范围与本地记录的范围一致。

只有同时满足这两条，`markAuthorizedAfterVerification()` 才写 `authorized`。
任何一条不满足，状态停在 `sandbox-pending` / `awaiting-provider`，`canCallService()` 继续返回 false。

## 1. 全流程（B 路：标准 OAuth 授权码 + PKCE）

```
用户点“请求授权”
  → requested（只记录请求本身，时间 + 范围文案，不发请求）
  → 用户点“去官方授权”
  → 生成 code_verifier（43–128 字符，RFC 7636）、code_challenge（S256）、
    state（≥128 bit 随机）、nonce（≥128 bit 随机）
  → verifier + state + nonce 只存内存（本次授权会话对象），绝不写 localStorage
  → 构造授权 URL（§2），系统浏览器打开
  → awaiting-provider（已打开官方授权页，等待在服务方完成）
  → 服务方回调 marguerite://oauth/callback?code=…&state=…（§3）
  → 校验 state（不匹配则丢弃本次回调，不改状态，记审计事件）
  → 用 code + verifier 向 token 端点换 token（POST，后端 / Rust 侧发，见 §6）
  → 换到 token → 存 OS keyring（§7）→ 一次只读核查（§8）
  → 核查通过 → authorized（首次合法写入，见 §0）
  → 核查失败 → 按 §8 的错误表处理，绝不写 authorized
```

用户在服务方点“拒绝”时，回调带 `error=access_denied` → `denied`（§8）。
用户在 Marguerite 内点“撤销”时，`revoked` + 立即删 keyring 凭证 + 调撤销端点（若有）。

A 路的流程与之平行，只是第 2–5 步换成“打开官方控制台 → 用户登录并激活 Key/Token →
用户把凭证交给 Marguerite（粘贴一次即进 keyring，内存清零）→ 沙箱只读核查”：

```
requested →（点“开始沙箱授权”）→ sandbox-pending（UI 说明：待 Noah 提供沙箱账号）
  → 用户在控制台拿到 Key/Token → 交给 Marguerite → 进 keyring
  → 沙箱只读核查通过 → 仍是 sandbox-pending（沙箱 ≠ 生产授权）
  → 用户确认切生产 → 生产只读核查通过 → authorized
```

沙箱核查通过**不**写 `authorized`——这是第 12 批就定下的红线，本批不改。
生产首次下单前须再确认一次（第 12 批设计文档 §4 第 3 条）。

## 2. 授权 URL 构造（B 路）

只用已核实的标准参数（RFC 6749 §4.1.1、RFC 7636 §4.3、OpenID Connect Core §3.1.2.1）。
构造器见 `webui/src/composables/useMcpOAuth.ts` 的 `buildAuthorizationUrl()`，
harness 断言：`response_type=code`、`client_id`、`redirect_uri`、`scope`、
`state`、`code_challenge`、`code_challenge_method=S256`、`nonce` 齐全，
且 URL 里**没有任何 `client_secret` / `token` / `key` 参数**。

- `client_id`：占位符常量 `__MARGUERITE_OAUTH_CLIENT_ID__`，真实值由 Noah 在服务方
  开发者控制台创建应用后填入配置（不进仓库、不进代码、不进聊天）。
- `redirect_uri`：`marguerite://oauth/callback`（见 §3 定案）。
- `scope`：见 §4 的映射表；多值用空格连接，逐项取自服务方公开文档，文档里没有的 scope 不编。
- `state` / `nonce`：`crypto.getRandomValues` 生成，base64url 编码；state 校验见 §5。

## 3. 回调地址方案：定自定义协议 `marguerite://oauth/callback`

二选一的决定：**用自定义协议，不用本地回环**。理由：

| 维度 | 自定义协议 `marguerite://oauth/callback`（定案） | 本地回环 `http://127.0.0.1:<port>/oauth/callback`（备选） |
|---|---|---|
| 桌面端适配 | Tauri 官方 deep-link 插件的标准做法；单实例应用接住回调后直接把 code 交给已运行的授权会话，无需新开窗口 | 需起一个本地 HTTP 监听，随机端口要处理占用、防火墙弹窗、多实例冲突 |
| 服务方登记 | 大多数开放平台接受自定义协议作桌面应用 redirect_uri；登记一次即可 | redirect_uri 必须逐一登记固定端口，端口被占就全断；部分平台不接受非 https 回调 |
| 安全 | 协议由操作系统注册到 Marguerite，别的本地应用抢注会弹系统级冲突提示，可被发现 | 回环端口上任何本地进程都可能抢先监听，存在 code 被截获的窗口 |
| 风险 | 若某服务方只接受 https 回调（如部分企业平台），此方案不可用 | 此时改走回环 + 固定端口登记 |

**备选触发条件**：服务方明确拒绝登记自定义协议时，改走本地回环，
端口固定为 `127.0.0.1:18731`（与 Marguerite 后端 `127.0.0.1:18800` 错开，
见部署包约定），redirect_uri 由 provider 配置决定，代码不硬编码
（`useMcpOAuth.ts` 的 `OAuthProviderConfig.redirectUri` 字段就是干这个的）。

实现落点（本批只写骨架，不实现）：Tauri 侧注册 `marguerite://` 协议
（`tauri-plugin-deep-link`），回调到达后由 Rust 命令 `mcp_oauth_handle_callback`
把 `code` / `state` / `error` 交给前端授权会话；前端**绝不**直接信任 URL 里的参数，
先过 §5 的 state 校验。

**A 路（滴滴 / 麦当劳）不需要回调地址**：凭证由用户在控制台签发后手动交给
Marguerite，不存在服务方回跳浏览器的步骤。McpView 里“开始沙箱授权”入口
点下后只做状态流转（`sandbox-pending → awaiting-provider`）+ 展示待提供沙箱账号的说明，
不发任何请求、不打开任何外部页面（见 §10）。

## 4. scope 与 Marguerite 权限项的逐项映射

滴滴与麦当劳**没有公开的 scope 体系**（Key/Token 是控制台签发的一整块凭证，
权限由服务方控制台的“接口权限包”或账号本身决定，不由 scope 字符串表达）。
因此映射表分两层写，**不编造任何 scope 字符串**：

### 4.1 Marguerite 权限项（本地门禁的唯一口径）

| Marguerite 权限项 | 含义 | 默认 | 写操作确认 |
|---|---|---|---|
| `read.estimate` | 只读：估价 / 菜单 / 优惠 / 门店查询 | 授权后默认开 | — |
| `read.orders` | 只读：订单 / 行程 / 积分查询 | 授权后默认开 | — |
| `write.order` | 写：创建订单（打车下单 / 点餐下单） | 授权后默认**关**，首次使用时单独开 | 每次下单前单独确认 |
| `write.cancel` | 写：取消订单 | 授权后默认**关** | 每次取消前单独确认 |
| `write.redeem` | 写：领券 / 积分兑换 / 抽奖 | 授权后默认**关** | 每次操作前单独确认 |

### 4.2 逐服务映射（只写核实过的工具，不编 scope）

**滴滴（DiDi MCP，工具名来自官方开发者文档，2026-11-30 核实）：**

| 工具 | Marguerite 权限项 | 备注 |
|---|---|---|
| `taxi_estimate`（车型与价格预估） | `read.estimate` | 只读核查就用它；返回 `traceId` 供下单用 |
| `taxi_generate_ride_app_link`（生成 App 内下单深度链接） | `read.estimate` | 用户在滴滴 App 内完成下单，Marguerite 不直接下单 |
| 地图 / 路线规划 / 周边搜索 | `read.estimate` | 只读 |
| `taxi_create_order`（创建订单） | `write.order` | 依赖 `taxi_estimate` 的 `traceId`，有时效性；每次下单前单独确认 |
| 取消订单 / 查询订单 / 司机位置 | `write.cancel` / `read.orders` | 取消每次单独确认 |

**麦当劳中国（工具名来自官方 GitHub 仓库 `m-china/mcd-mcp-server` README，2026-11-30 核实）：**

| 工具 | Marguerite 权限项 | 备注 |
|---|---|---|
| 活动日历查询、优惠券查询、菜单查询、附近门店 | `read.estimate` | 只读核查就用这类工具 |
| 我的券、我的积分、历史订单、收货地址列表 | `read.orders` | 读个人会员数据，须在授权范围文案里明示 |
| `create-order`（创建订单并返回支付链接） | `write.order` | 只返回支付链接，Marguerite 不代付；每次下单前单独确认 |
| `cancel-order` 撤单 | `write.cancel` | 每次单独确认 |
| `mall-create-order` 积分兑换、`draw-lottery` 积分抽奖、`auto-bind-coupons` 一键领券 | `write.redeem` | 涉及积分扣减，默认关 |

**B 路（未来标准 OAuth 服务）**：scope 字符串逐项取自该服务方公开文档，
一对一登记进 `OAuthProviderConfig.scopeMap`（`useMcpOAuth.ts`），
Marguerite 权限项 → scope 的映射关系写进配置、不写进业务代码；
文档里没有的 scope 不编，服务方没给的权限不显示为“已授权”。

### 4.3 分服务、分权限、可撤销

- 授权记录的粒度是 **（服务，权限项）**，不是“服务已授权”一句话：
  `McpAuthRecord`（第 12 批）记整条范围文案；本批新增 `grantedPermissions`（权限项数组）
  与 `revokedPermissions`（已撤销的权限项），只存权限项名字符串，不存凭证。
- 撤销分两档：**撤某一项**（如只关 `write.order`，只读继续可用）与**撤整个服务**
  （`revoke()`，本地立即停用 + 删 keyring 凭证，见 §6）。
- 撤销立即生效：本地门禁 `canCallService()` 与工具级门禁同时以最新记录为准；
  已发出的调用不追回（已产生的订单/费用无法由撤销抹掉，UI 必须明示这一点）。

## 5. state / nonce 防 CSRF

- `state`：每次授权会话唯一，`crypto.getRandomValues` 32 字节 → base64url；
  生成后只存**本次授权会话的内存对象**（`OAuthSession`），不写 localStorage、不写日志。
- 回调到达时：`state` 必须与会话里的值**恒定时间比较**（逐字节比对，不用 `===` 短路语义之外的花招；
  框架里用 `timingSafeEqualStrings()`，见 `useMcpOAuth.ts`）。
  - 不匹配 → **丢弃本次回调，不改状态机**，记一条审计事件
    `oauth_callback_state_mismatch`（只记时间与服务，不记 code/state 值），
    UI 提示“授权回调校验失败，请重新发起授权”。
  - 匹配 → 继续换 token；换完立即销毁会话里的 verifier/state/nonce（一次性使用）。
- `nonce`：B 路若服务方返回 `id_token`，校验其 `nonce` 声明与会话一致；
  A 路无 id_token，不用 nonce。
- 回调里若带 `error`（如 `access_denied`、`invalid_scope`），**先校验 state 再处理 error**，
  顺序不可颠倒（否则攻击者可用伪造的拒绝回调把用户状态写成 `denied`）。

## 6. token 交换 / 刷新 / 撤销（请求函数骨架）

骨架在 `useMcpOAuth.ts`（`exchangeCodeForToken` / `refreshAccessToken` /
`revokeToken`）与 Rust 命令骨架 `mcp_oauth_keyring.rs` 里。共同规则：

- **token 交换必须由 Rust 侧（或本地后端）发，不由前端页面直接发**：
  桌面应用没有 client_secret 可言时用 PKCE 公共客户端（无 secret）；
  一旦服务方要求 client_secret，secret 只进 keyring、只在 Rust 侧使用，
  永远不出现在前端代码、URL、日志里。本批骨架把交换函数写成
  “前端准备参数 → 调 Tauri 命令 → Rust 侧发请求”的形状，`fetch` 调用本身留 TODO。
- `grant_type=authorization_code`：参数 `code`、`code_verifier`、`redirect_uri`、
  `client_id`；**不带 `client_secret`**（公共客户端）。
- 刷新：`grant_type=refresh_token`；刷新失败（`invalid_grant`）→ 凭证失效，
  状态记 `revoked`（见 §8），提示重新授权；刷新成功 → 新 token 进 keyring，旧 token 删掉。
- 撤销：若服务方有 revocation 端点，调 `revocation`（`token` + `token_type_hint`）；
  滴滴 / 麦当劳**无公开撤销端点**，撤销 = 本地删 keyring 凭证 + 用户去官方控制台吊销/重新生成
  （McpView 的撤销说明里必须写这一句，不许写“已通知服务方撤销”）。
- 所有 token 端点地址都是占位符常量（`__OAUTH_TOKEN_ENDPOINT__`），
  **只有核实过的地址才能写进代码**。本批核实过的真实地址只有两家 MCP 服务器地址
  （不是 OAuth 端点，见 §9），已写进 `MCP_SERVICE_ENDPOINTS`：
  滴滴生产 / 调试、麦当劳 `https://mcp.mcd.cn`。
  未核实的地址一律写占位符 + `TODO`，不许把“看起来像”的地址编进代码。

## 7. token 存放：OS keyring，绝不进 localStorage

- **唯一存放处**：OS keyring——Windows Credential Manager、macOS Keychain、
  Linux Secret Service（经 `keyring` crate / `tauri-plugin-keyring`）。
  Rust 命令骨架 `mcp_oauth_keyring.rs` 只写命令签名与注释，
  真实 keyring 调用留 `TODO`，注明需 Windows 上补实现与测试。
- **localStorage 只存元数据**（第 12 批现状不变）：服务 id、服务名、状态、范围文案、
  权限项、过期时间戳（`expiresAt`，只有时间没有 token）、流转历史。
  **token、refresh_token、MCP Key、client_secret 绝不进 localStorage、
  sessionStorage、日志、聊天记录、仓库、错误上报。**
- 内存持有：token 只在单次调用期间存在于内存变量里，用完即清零（尽力而为；
  JS 无法保证彻底清零，文档如实写这一点，不夸大）。
- 服务名（keyring 条目名）格式：`marguerite-mcp-<serviceId>`，与
  McpView 现有“env 不进浏览器存储”的做法一致。
- 换电脑 / 重装后 keyring 丢失 → 状态回落到 `not-requested`，
  不从任何备份里“恢复”出 token（没有备份，就这么定）。

## 8. 错误与拒绝处理：与现有状态机一一对应

| 情形 | 状态机结果 | UI 文案要点 | 是否可重试 |
|---|---|---|---|
| 用户在服务方点拒绝（回调 `error=access_denied`，state 校验通过） | `denied` | “你已在服务方拒绝授权；Marguerite 不会再尝试调用” | 可重新请求 |
| 用户在服务方点拒绝但 state 校验失败 | **不改状态**（防伪造） | “授权回调校验失败，请重新发起授权” | 可重新请求 |
| 回调缺 `code` / 缺 `state` | 不改状态，记审计事件 | “授权回调缺少必要参数” | 可重新请求 |
| token 交换失败（网络 / 5xx / `invalid_grant`） | 保持 `awaiting-provider` | 原样显示错误码与简述，不编原因 | 可重试 |
| 只读核查失败 401（凭证无效 / 过期） | `revoked`（凭证失效） | “凭证已失效，请重新授权” | 重新走授权 |
| 只读核查失败 403（范围被拒） | `denied` | “服务方拒绝了所请求的范围” | 可重新请求（改范围） |
| 只读核查失败 429（限流，麦当劳每 Token 每分钟 600 次） | 保持原状态 | “请求过于频繁，稍后再试” | 退避后重试 |
| 只读核查失败（网络错误） | 保持原状态 | “网络未通，未改变授权状态” | 可重试 |
| 用户在 Marguerite 内点“放弃” | `denied` | 现状不变 | 可重新请求 |
| 用户在 Marguerite 内点“撤销”（任何非终态） | `revoked` + 删 keyring 凭证 | “已撤销；本地凭证已删除。如需服务方侧吊销，请去官方控制台操作” | 可重新请求 |
| 沙箱只读核查通过 | **仍是 `sandbox-pending`** | “沙箱验证通过；仍不是生产授权” | — |
| 生产只读核查通过 | **`authorized`（首次合法写入）** | “已授权（已验证）” | — |
| 终态（`denied` / `revoked` / `not-wired`）上的任何流转调用 | 空操作（第 12 批规则不变） | — | 重新请求后重走流程 |

非法跃迁一律拒绝（返回 `null`，不改状态、不追加历史）：
`not-requested → authorized`、`sandbox-pending → authorized`（无核查）、
`denied → authorized`、`revoked → authorized`、`not-wired → authorized`、
`requested → authorized`（无核查）。harness 逐条断言（见 DECISION.md）。

## 9. 沙箱与生产环境隔离

- 滴滴：生产与调试是**两个端点**（`mcp-servers` / `mcp-servers-sandbox`），
  共用同一把 MCP Key；代码里环境是显式参数（`environment: 'sandbox' | 'production'`），
  默认 `sandbox`，切生产必须经用户在 UI 上显式确认（按钮文案写“切换到生产（真实订单与费用）”）。
- 麦当劳：无独立沙箱端点，隔离靠**工具分级**：沙箱阶段只调只读工具；
  `create-order` 等写工具在沙箱阶段被本地门禁拦下（`write.order` 未授予），
  与“沙箱先行”同效。文档如实写“无独立沙箱端点”，不许写“麦当劳沙箱端点”。
- 凭证隔离：沙箱与生产**共用同一把 Key/Token 时**，本地记录必须标明当前环境
  （`environment` 字段），且生产调用前再确认一次；若服务方日后发了分环境的凭证，
  keyring 条目名加环境后缀（`marguerite-mcp-<serviceId>-<environment>`）。
- 费用边界：滴滴生产下单产生真实行程与费用、取消可能产生取消费；
  麦当劳 `create-order` 只返回支付链接、不代付。两句话必须出现在生产确认文案里。

## 10. 前端接线（本批范围）

只做 UI 与状态流转，**不发任何请求**：

- McpView 授权状态面板里，`sandbox-pending` 的行新增“开始沙箱授权”按钮
  （`data-testid="mcp-auth-start-sandbox-oauth"`），仅滴滴 / 麦当劳出现
  （以 `MCP_SANDBOX_GUIDES[serviceId]` 存在为准，与现有沙箱按钮同一条件）。
- 点下后：`sandbox-pending → awaiting-provider`（经 `useMcpAuthorization` 新增的
  `markSandboxOAuthStarted()`，只允许从 `sandbox-pending` 进入，其他状态返回 `null`），
  同时该行下方显示 `mcp.auth.sandboxOAuthPending` 说明：
  “沙箱授权待 Noah 提供沙箱账号：请在滴滴 / 麦当劳官方控制台完成登录并激活
  MCP Key / Token 后再继续。本版本不发任何请求、不打开外部页面。”
- 该说明出现后，行内原有“去官方授权 / 放弃 / 撤销”按钮保持可用；
  “开始沙箱授权”按钮在 `awaiting-provider` 状态下不再出现（防重复进入）。
- i18n：新增 `mcp.auth.startSandboxOAuth` / `mcp.auth.sandboxOAuthPending`，
  en 与 zh-Hans 写正式译文；ja / fr / de / es 暂用英文占位并标注 TODO 待翻译
  （见 `webui/src/locales/mcp-oauth-keys.json`），不编造非母语译文。

## 11. 合规与法务待确认项（未确认，不许写成已确认）

1. 滴滴 MCP 服务条款：Pro 版个人 Key 的使用范围、是否允许桌面助手代持 Key、
   Key 不得共享/转售的条款原文、违规后果（封号/封 Key）。
2. 麦当劳 MCP 服务协议：Token 绑定个人会员账号后，桌面助手代操作（如下单、领券）
   是否在协议允许范围内；代他人下单是否被禁止；积分/优惠券操作的归属。
3. 下单前二次确认的法律意义：确认文案是否构成用户对“真实费用”的知情同意；
   取消取消费用的告知是否充分。
4. 未成年人与支付：`create-order` 只返支付链接、不代付——支付环节在谁的界面完成、
   是否需要额外确认，待产品定。
5. 数据与隐私：只读核查会读到个人会员数据（订单、积分、地址列表），
   授权范围文案必须逐项明示；核查结果只记“通过/失败”与时间，不记业务数据。
6. 日志与审计：授权流转历史（localStorage）不得含任何凭证值；keyring 读写失败
   只记错误码，不记凭证。
7. 企业版 DDES：若日后走滴滴企业版 OAuth（client_credentials），需企业资质、
   应用审核、IP 白名单与接口权限包申请，属商务接洽，不在本批范围。

## 12. 不在本批范围

- 真实 OAuth 联调（无公开端点可调）。
- keyring 真实实现（Rust 侧只写骨架，Windows 上补实现与测试）。
- 滴滴 / 麦当劳沙箱账号的申请与实测（须 Noah 提供沙箱账号）。
- McpView 既有 6 + 4 个测试之外的回归（仓库级 `npm run typecheck` /
  `test:unit` 仍需在完整检出上跑，见 Windows 清单）。
- 第 12 批测试里“store 没有任何把状态写成 authorized 的入口”那条断言：
  本批新增了受守卫的 `markAuthorizedAfterVerification()`，该断言需随新行为更新
  （新断言：入口存在，但无核查证据时拒绝写入；见 harness）。
