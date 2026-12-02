# 滴滴 / 麦当劳沙箱账号激活与只读核查（sandbox-accounts.md）

- 日期：2026-11-30
- 核查日期：**2026-11-30**（官方入口按当日核实结果写；凡写“未核实”的，是当日未核实或核查失败过的项，不得读成已确认）
- 状态：**待办 —— 需 Noah 用自己的账号在官方控制台激活凭证后才能核查。没有账号就没有任何真实核查可做，不得谎称跑过。**
- 依据：`delegated/mcp-oauth/DECISION.md`（§2 证据、§4 遗留风险）、`delegated/mcp-oauth/docs/design/mcp-oauth-flow-2026-11-30.md`（§0、§8、§9）、`delegated/DECISIONS.md` §2
- 诚实红线：本文档只出现占位符（`<SANDBOX_KEY>`、`<MCD_TOKEN>` 等），绝无真实密钥、token 或账号。

## 0. 最重要的前提：两家都没有公开的用户 OAuth 授权码流程

| 服务 | 公开的鉴权方式 | 有无 OAuth 授权码 + PKCE 公开入口 | 沙箱 |
|---|---|---|---|
| 滴滴出行（DiDi MCP） | 个人 MCP Key，放 URL 查询参数 `?key=<KEY>`；个人滴滴账号登录开发者控制台后激活 | **无**。官方 MCP 文档只字未提 authorize / token 端点、scope、redirect_uri。滴滴开放平台企业版（DDES）是 OAuth 2.0 **client_credentials** + 每请求签名（Client ID / Client Secret / Sign Key），面向企业应用，不面向个人用户授权码流程，无 PKCE | **有**。调试端点 `https://mcp.didichuxing.com/mcp-servers-sandbox?key=<KEY>`，返回 Mock 数据，不产生真实订单 |
| 麦当劳中国（McDonald's China MCP） | 控制台直接签发的 MCP Token，`Authorization: Bearer <TOKEN>`；手机号验证登录后在控制台点“激活”申请 | **无**。Token 由控制台直接签发，没有公开的 authorize / token / refresh / revoke 端点，没有 scope 体系 | **无独立沙箱端点**。同一套 Token + 同一台服务器，先用只读工具（优惠、活动日历查询）验证，再决定是否启用写操作 |

因此本文档不写“OAuth 授权”，一律写“沙箱授权（控制台签发凭证）”。Marguerite 只做三件事：安全存放（OS keyring）、沙箱只读核查、按权限分级调用与撤销。

## 1. 滴滴沙箱账号激活步骤（2026-11-30 已核实）

官方入口（2026-11-30 爬取核实）：

- MCP 服务主页：`https://mcp.didichuxing.com/`（真实存在；Pro 版适合独立开发者，Pro+ 版企业用户联系 `mcp@didiglobal.com`）
- 生产端点：`https://mcp.didichuxing.com/mcp-servers?key=<YOUR_MCP_KEY>`
- 调试/沙箱端点：`https://mcp.didichuxing.com/mcp-servers-sandbox?key=<YOUR_MCP_KEY>`（Mock 数据，不产生真实订单）
- 传输：Streamable HTTP，JSON-RPC 2.0

激活步骤（须 Noah 本人用自己的滴滴账号操作，代理不得代建账号）：

1. 打开 `https://mcp.didichuxing.com/`，用**个人滴滴账号**登录开发者控制台。
2. 在控制台激活 / 领取个人 MCP Key（Pro 版面向独立开发者；若控制台提示需企业资质或 Pro+，则走企业版路径 —— 见 §1.1）。
3. 复制 Key 后**立即按 §3 交接**（只进 OS keyring，不进仓库、不进文档、不贴进聊天记录）。
4. 先用沙箱端点（`mcp-servers-sandbox`）做只读核查（§4.1），核查通过后仍停在 `sandbox-pending`，**不写 `authorized`**；切生产前须 Noah 再确认一次，并用生产端点重做一次只读核查。

### 1.1 企业版路径（仅当个人版走不通时）

- 入口：滴滴开放平台企业版文档 `opendocs.xiaojukeji.com/version2024`（2026-11-30 搜索核实）。
- 方式：OAuth 2.0 **client_credentials** + 每请求签名（Client ID / Client Secret / Sign Key），面向企业应用，需创建应用、应用上线、接口权限包申请。
- 注意：这不是个人用户授权码流程，无 PKCE；须商务接洽（企业资质 + 应用审核）。是否走企业版由 Noah 定夺，本文档不代定。

### 1.2 未核实项（滴滴）

- 控制台里 MCP Key 的具体菜单路径（“激活”按钮的精确位置）当日未逐屏核实 —— 以控制台实际界面为准，本文档不编造点击路径。
- Pro 版 Key 是否有调用量上限 / 有效期，当日未核实 —— 以控制台展示与官方文档为准。

## 2. 麦当劳中国沙箱账号激活步骤（2026-11-30 已核实，部分未核实）

官方入口（2026-11-30 多方来源交叉核实：官方 GitHub 仓库 `m-china/mcd-mcp-server` README、hostedmcp.org、LobeHub、2026-10/11 媒体报道）：

- 申请页：`https://open.mcd.cn/mcp`
- 服务器：`https://mcp.mcd.cn`（官方 README 写法）
- 传输：Streamable HTTP；每 Token 每分钟最多 600 次请求（超限 429）

激活步骤（须 Noah 本人用自己的手机号操作，代理不得代建账号）：

1. 打开 `https://open.mcd.cn/mcp`，手机号验证登录。
2. 进控制台，点“激活”申请 MCP Token，同意服务协议，一键复制。
3. 复制 Token 后**立即按 §3 交接**（只进 OS keyring，不进仓库、不进文档、不贴进聊天记录）。
4. 先用只读工具做核查（§4.2：活动日历查询、优惠券查询、菜单查询、附近门店查询）；核查通过后仍停在 `sandbox-pending`，**不写 `authorized`**；启用写操作（下单/取消/领券）前须 Noah 再确认一次，并重做一次生产只读核查。

### 2.1 未核实项（麦当劳，必须在核查前复核）

| 未核实项 | 现状 | 核查前动作 |
|---|---|---|
| `https://open.mcd.cn/mcp/doc` 文档页 | 本次直接抓取失败一次，按指令未重试；结论以官方 GitHub README 与多方转载为准 | **核查前须在浏览器里复核该文档页**（尤其 Token 申请步骤与撤销/重新生成入口是否存在） |
| 服务器地址的路径后缀 | 两个并存写法：`https://mcp.mcd.cn`（官方 README）与 `https://mcp.mcd.cn/mcp-servers/mcd-mcp`（LobeHub 转载） | 核查前先调 `tools/list` 试前者；若 404 再试后者，并把实测结果记下来，不要猜 |
| Token 撤销 / 重新生成入口 | 当日未核实是否存在 | 以控制台实际界面与复核后的文档页为准；若无撤销入口，须在记录里写明“未找到撤销入口”，不得写“可撤销” |
| 只读工具的精确工具名 | 官方 README 只列出 33 个工具的类别（只读：活动日历、优惠、菜单、门店、我的券/积分、历史订单；写：`create-order` 只返支付链接不代付、`cancel-order`、`mall-create-order`、`draw-lottery`、`auto-bind-coupons`），具体工具名字符串以 `tools/list` 返回为准 | 核查时以 `tools/list` 的返回为准（§4.2），不得凭记忆写工具名 |

## 3. 凭证交接模板（只写字段名与交接方式，绝不写真实凭证值）

### 3.1 交接原则

- 凭证只进 **OS keyring**（Windows Credential Manager / macOS Keychain / Linux Secret Service），**绝不进 localStorage、仓库、文档、聊天记录、截图**。
- keyring 条目名格式：`marguerite-mcp-<serviceId>`；沙箱与生产分凭证时加环境后缀：`marguerite-mcp-<serviceId>-<environment>`（`serviceId` 如 `didi` / `mcdonalds-cn`，`environment` 如 `sandbox` / `production`）。
- 交接方式：Noah 在官方控制台复制凭证后，**临场一次性粘贴**进 Marguerite 授权会话（或 keyring 写入界面），粘贴后内存清零；不得经由聊天消息、邮件、共享文档中转。
- ⚠️ 现状缺口：Rust 侧 keyring 命令（`mcp_oauth_store_token` / `get` / `delete` / `has`）目前**只有签名与注释的骨架**，真实 `keyring` 调用、lib.rs 注册、capability allowlist 放行都需在 Windows 上补实现与测试；**未实现前前端不得调用 keyring 命令**，骨架调用一律报未接线、不许静默成功。因此在 keyring 实现补完之前，凭证交接只能是“Noah 临场提供、只放内存、当次核查用完即丢弃”，不得声称“已存入 keyring”。 <!-- WALL-CLAIM-OK: 设计稿内部的范围表述，非实现覆盖率结论；实现完成度以 verify.sh 门禁实测为准 -->

### 3.2 交接记录表（逐项填写，只记元数据）

| 字段 | 填写内容（示例为占位符） |
|---|---|
| 服务 | `didi` / `mcdonalds-cn`（二选一） |
| 环境 | `sandbox` / `production` |
| 凭证类型 | 滴滴：个人 MCP Key（URL `?key=` 参数）；麦当劳：控制台签发 Bearer Token |
| 凭证值 | **此处永远留空。只写“已交接 / 未交接”，绝不写值。** |
| keyring 条目名 | `marguerite-mcp-<serviceId>-<environment>`（按 §3.1 格式） |
| 是否已存入 keyring | 是 / 否（否时写原因，如“keyring 实现未补，临场内存持有”） |
| 交接日期 | `YYYY-MM-DD` |
| 交接人 | Noah（须为账号本人） |
| 凭证来源 | 官方控制台（滴滴 `mcp.didichuxing.com` / 麦当劳 `open.mcd.cn/mcp`） |
| 有效期 / 备注 | 以控制台展示为准；未知写“未核实” |

### 3.3 撤销与轮换（交接时一并确认）

- 撤销分两档：**撤某一项权限**（如只关 `write.order`，只读继续可用）与**撤整个服务**（删除 keyring 条目 + 服务方侧吊销）。
- 麦当劳 Token 的撤销/重新生成入口当日未核实（§2.1）—— 交接时若控制台无撤销入口，须在上表备注里写明，并由 Noah 决定是否接受该风险。
- 轮换：凭证泄露或过期时，Noah 在官方控制台重新签发，按 §3.2 重新交接，旧条目删除；轮换流程在 keyring 实现补完前只由 Noah 本人执行。

## 4. 只读核查命令与通过标准

> 通用规则：核查只调**只读**工具；写操作（下单/取消/领券/积分兑换）默认关闭，每次单独确认，核查阶段绝不调用。核查命令里的凭证一律用占位符表示，执行时由 Noah 临场替换，**替换后的命令不得保存进文档或 shell 历史文件**（建议现敲现用，或用完立即 `Clear-History` / 关闭会话）。

### 4.1 滴滴沙箱只读核查

**核查 1 —— 沙箱端点连通 + `tools/list`：**

```powershell
$env:DIDI_SANDBOX_KEY = "<SANDBOX_KEY>"
curl.exe -s -X POST "https://mcp.didichuxing.com/mcp-servers-sandbox?key=$env:DIDI_SANDBOX_KEY" `
  -H "Content-Type: application/json" `
  -H "Accept: application/json, text/event-stream" `
  -d '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"marguerite-smoke","version":"0.1.0"}}}'
```

- 预期：HTTP 200，返回含 `result.serverInfo` 的 JSON-RPC 响应（或 `text/event-stream` 帧内含该响应）；随后用同一会话调 `tools/list`：

```powershell
curl.exe -s -X POST "https://mcp.didichuxing.com/mcp-servers-sandbox?key=$env:DIDI_SANDBOX_KEY" `
  -H "Content-Type: application/json" `
  -H "Accept: application/json, text/event-stream" `
  -d '{"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}'
```

- 预期：返回工具清单，含 `taxi_estimate`（车型与价格预估）等只读工具；**清单以实际返回为准**，本文档不编造完整工具名表。
- 失败排查：401 → Key 无效/过期，重新走 §1 激活；404 → 端点路径有变，以官方文档复核为准；连接超时 → 检查网络与代理（注意：系统代理曾把 127.0.0.1 回环劫成 502，核查时确认代理设置不拦截该域名）。

**核查 2 —— 只读工具 `taxi_estimate`（估价，不下单）：**

```powershell
curl.exe -s -X POST "https://mcp.didichuxing.com/mcp-servers-sandbox?key=$env:DIDI_SANDBOX_KEY" `
  -H "Content-Type: application/json" `
  -H "Accept: application/json, text/event-stream" `
  -d '{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"taxi_estimate","arguments":<ARGUMENTS>}}'
```

- `<ARGUMENTS>`：**以核查 1 返回的 `taxi_estimate` 的 `inputSchema` 为准填写**（起终点等字段名当日未核实，不得凭记忆编造）。沙箱返回 Mock 数据，不产生真实订单。
- 预期：HTTP 200，`result` 内含估价结果（含 `traceId` 供日后下单用 —— 仅记录 `traceId` 存在与否，不记录其值进文档）；不产生任何订单。
- 失败排查：`tools/call` 报参数错误 → 对照 `inputSchema` 逐字段核对；报 429 → 退避后重试（沙箱限流阈值未核实）。

**通过标准（滴滴沙箱）：** 核查 1 与核查 2 均返回 HTTP 200 且结果结构符合 `tools/list` / `taxi_estimate` 的 schema；全程无真实订单产生。**通过后状态仍为 `sandbox-pending`，不写 `authorized`** —— 这是第 12 批就定下的红线。

### 4.2 麦当劳只读核查

**核查 1 —— 连通 + `tools/list`：**

```powershell
$env:MCD_TOKEN = "<MCD_TOKEN>"
curl.exe -s -X POST "https://mcp.mcd.cn" `
  -H "Content-Type: application/json" `
  -H "Accept: application/json, text/event-stream" `
  -H "Authorization: Bearer $env:MCD_TOKEN" `
  -d '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"marguerite-smoke","version":"0.1.0"}}}'
```

- 预期：HTTP 200，返回含 `result.serverInfo` 的 JSON-RPC 响应。随后调 `tools/list`（同上，把 URL 与 `Authorization` 头保持一致）。
- 失败排查：404 → 试另一写法 `https://mcp.mcd.cn/mcp-servers/mcd-mcp`（§2.1 未核实项），并把实测结果记下来；401 → Token 无效/过期，重新走 §2 激活；429 → 每 Token 每分钟 600 次上限，退避后重试。

**核查 2 —— 只读工具（优惠 / 活动日历 / 菜单 / 门店查询，任选其一）：**

```powershell
curl.exe -s -X POST "https://mcp.mcd.cn" `
  -H "Content-Type: application/json" `
  -H "Accept: application/json, text/event-stream" `
  -H "Authorization: Bearer $env:MCD_TOKEN" `
  -d '{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"<READONLY_TOOL_NAME>","arguments":<ARGUMENTS>}}'
```

- `<READONLY_TOOL_NAME>` 与 `<ARGUMENTS>`：**以核查 1 返回的 `tools/list` 为准**（类别为活动日历查询、优惠券查询、菜单查询、附近门店查询之一；精确工具名字符串当日未核实，不得凭记忆写）。
- 预期：HTTP 200，返回只读查询结果；不产生订单、不领券、不兑换积分。
- 失败排查：同核查 1；工具名不存在 → 以 `tools/list` 返回为准重填。

**通过标准（麦当劳）：** 核查 1 与核查 2 均返回 HTTP 200 且结果结构符合 schema；全程无订单、无领券、无积分变动。**通过后状态仍为 `sandbox-pending`，不写 `authorized`**。麦当劳无独立沙箱端点，隔离靠工具分级 —— 沙箱阶段只调只读工具是唯一的隔离手段，违反即停。

### 4.3 核查失败状态表（两家通用）

| 核查结果 | 状态变化 | 界面文案 | 下一步 |
|---|---|---|---|
| 只读核查失败 401（凭证无效/过期） | `revoked`（凭证失效） | “凭证已失效，请重新授权” | 重新走 §1 / §2 激活 |
| 只读核查失败 403（范围被拒） | `denied` | “服务方拒绝了所请求的范围” | 可重新请求（改范围） |
| 只读核查失败 429（限流） | 保持原状态 | “请求过于频繁，稍后再试” | 退避后重试 |
| 只读核查失败（网络错误） | 保持原状态 | “网络未通，未改变授权状态” | 可重试 |
| 沙箱只读核查通过 | **仍是 `sandbox-pending`** | “沙箱验证通过；仍不是生产授权” | 等 Noah 确认切生产 |
| 生产只读核查通过 | **`authorized`（首次合法写入）** | “已授权（已验证）” | 按权限分级启用调用 |

> `authorized` 首次合法写入条件（缺一不可）：凭证已在 OS keyring + 一次只读核查通过；唯一入口 `markAuthorizedAfterVerification()`，其余跃迁一律拒绝。以下跃迁永远非法：`not-requested → authorized`、`sandbox-pending → authorized`（无核查）、`requested → authorized`（无核查）。

### 4.4 清理（核查完必做）

```powershell
Remove-Item Env:\DIDI_SANDBOX_KEY -ErrorAction SilentlyContinue
Remove-Item Env:\MCD_TOKEN -ErrorAction SilentlyContinue
Clear-History -ErrorAction SilentlyContinue
```

- 新开会话核查 `Get-ChildItem Env:` 不再出现上述变量；核查命令（含替换后凭证的版本）不得保存进任何文件。

## 5. 权限分级（核查通过后才能谈调用，核查阶段不启用）

| 本地权限项 | 含义 | 默认 |
|---|---|---|
| `read.estimate` | 只读：估价 / 菜单 / 优惠 / 门店查询 | 授权后默认开 |
| `read.orders` | 只读：订单 / 行程 / 积分查询 | 授权后默认开 |
| `write.order` | 写：下单（滴滴 `taxi_create_order` 依赖 `taxi_estimate` 的 `traceId`，有时效性；麦当劳 `create-order` 只返支付链接不代付） | 默认关，每次单独确认 |
| `write.cancel` | 写：取消订单 | 默认关，每次单独确认 |
| `write.redeem` | 写：领券 / 积分兑换（麦当劳 `draw-lottery`、`auto-bind-coupons`） | 默认关，每次单独确认 |

- scope 不编造：两家无公开 scope 体系，权限用上表本地权限项 + 工具级门禁表达；官方文档里没有的 scope 字符串不写。
- 法务待确认（7 项，见 `mcp-oauth-flow-2026-11-30.md` §11）：滴滴 Pro 版 Key 代持范围、麦当劳 Token 代操作（下单/领券）是否在协议允许范围内、下单前二次确认的知情同意效力、个人会员数据的读取明示等 —— 确认前不得对真实用户开放写操作。

## 6. 待 Noah 提供的部分（未提供则本项为待办）

| 待提供项 | 用途 | 未提供时的状态 |
|---|---|---|
| 滴滴个人 MCP Key（沙箱） | §4.1 核查 | **本项待办，不得跑** |
| 麦当劳 MCP Token | §4.2 核查 | **本项待办，不得跑** |
| 切生产的确认（沙箱通过后） | 生产只读核查 + `authorized` 写入 | 沙箱通过也只能停在 `sandbox-pending` |
| 法务 7 项确认 | 写操作开放 | 确认前写操作默认关 |

## 7. 记录模板（跑完填写，附在总清单后）

- 执行日期 / 执行人：
- 服务与环境（`didi-sandbox` / `mcdonalds-cn`）：
- 凭证交接（§3.2 表是否已填；keyring 是否已存入）：
- 核查 1 结果（HTTP 状态 + 是否含 `serverInfo` / 工具清单摘要）：
- 核查 2 结果（工具名 + HTTP 状态 + 是否只读）：
- 状态变化（是否仍为 `sandbox-pending`）：
- 未通过项与下一步：
