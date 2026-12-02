# MCP 真实 OAuth 接入：决定、证据与遗留风险（2026-11-30）

> 本文件是 `delegated/mcp-oauth/` 一批的决定记录。只写流程与代码框架，
> 未推送，未联调，未实测。**没有任何授权已接通，没有任何真实调用发过。**

## 1. 决定摘要

| # | 决定 | 理由 |
|---|---|---|
| D1 | 滴滴 / 麦当劳**没有公开的用户 OAuth 授权码 + PKCE 入口**，如实写“无公开入口、须商务接洽”，不编 authorize / token 端点 | 2026-11-30 核实（见 §2）：滴滴 MCP 用个人 MCP Key（URL 参数），麦当劳用控制台签发的 Bearer Token；两家官方文档均无 authorize / token / refresh / revoke 端点、无 scope 体系 |
| D2 | 拆成两条路：A 路“控制台签发凭证 + keyring 存放 + 只读核查”（现在就能走），B 路“标准 OAuth 授权码 + PKCE 框架”（留给未来，端点全占位符） | 一条路说不清现实；两条路都不许说成对方。A 路不写“OAuth 授权”，写“沙箱授权（控制台签发凭证）” |
| D3 | 回调地址定**自定义协议 `marguerite://oauth/callback`**，本地回环 `http://127.0.0.1:18731/oauth/callback` 只作备选 | Tauri deep-link 标准做法；回环需固定端口登记、有端口抢占与 code 截获窗口。备选触发条件：服务方拒绝登记自定义协议（设计文档 §3） |
| D4 | `authorized` 首次合法写入条件 = **凭证已在 OS keyring + 一次只读核查通过**，缺一不可；唯一入口 `markAuthorizedAfterVerification()`，其余跃迁一律拒绝 | 第 12 批“绝不伪造已授权”红线的延续；沙箱核查通过仍停在 `sandbox-pending`，不写 `authorized` |
| D5 | token 只进 OS keyring（Windows Credential Manager / macOS Keychain / Linux Secret Service），**绝不进 localStorage**；localStorage 只存元数据 | 第 12 批现状（localStorage 只存元数据）不变；Rust 侧只写命令骨架，真实 keyring 调用留 TODO，需 Windows 上补实现与测试 |
| D6 | scope 不编造：两家无公开 scope 体系，权限用 Marguerite 本地权限项（`read.estimate` / `read.orders` / `write.order` / `write.cancel` / `write.redeem`）+ 工具级门禁表达；写操作默认关、每次单独确认 | 官方文档里没有的 scope 字符串不写；写操作（下单/取消/领券/积分兑换）默认关闭 |
| D7 | McpView“开始沙箱授权”入口只做 UI 与状态流转（`sandbox-pending → awaiting-provider` + 待提供沙箱账号说明），**不发任何请求、不打开外部页面** | 任务书明确要求；沙箱账号须 Noah 提供，入口点下后只是等账号，不是开始授权 |
| D8 | 第 12 批测试断言“store 没有任何把状态写成 authorized 的入口”随新行为更新：入口存在，但无只读核查证据时拒绝写入 | 旧断言在当时正确；新入口是受守卫的唯一例外，harness 用 16 个测试锁死守卫行为 |

## 2. 证据（核查日期 2026-11-30）

### 2.1 滴滴

- `https://mcp.didichuxing.com/` 真实存在（2026-11-30 01:50 UTC 爬取）：DiDi MCP 服务，Pro 版适合独立开发者，Pro+ 版企业用户联系 `mcp@didiglobal.com`。
- 官方开发者文档（`mcp.didichuxing.com`，搜索核实）：生产 `https://mcp.didichuxing.com/mcp-servers?key=YOUR_MCP_KEY`；调试/沙箱 `https://mcp.didichuxing.com/mcp-servers-sandbox?key=YOUR_MCP_KEY`（Mock 数据，不产生真实订单）；MCP Key 由个人滴滴账号登录开发者控制台激活；传输 Streamable HTTP，JSON-RPC 2.0。**全文无 authorize / token 端点、无 scope、无 redirect_uri。**
- 滴滴开放平台企业版（`opendocs.xiaojukeji.com/version2024`，2026-11-30 搜索核实）：OAuth 2.0 **client_credentials** + 每请求签名（Client ID / Client Secret / Sign Key），面向企业应用，需创建应用、应用上线、接口权限包申请。**不是个人用户授权码流程，无 PKCE。** 如走企业版，须商务接洽（企业资质 + 应用审核）。

### 2.2 麦当劳中国

- `https://open.mcd.cn/mcp` 真实存在（多方来源交叉核实：官方 GitHub 仓库 `m-china/mcd-mcp-server` README、hostedmcp.org、LobeHub、2026-10/11 媒体报道）。**注意：`https://open.mcd.cn/mcp/doc` 本次直接抓取失败一次，按指令未重试；结论以官方 GitHub 仓库 README 与多方转载为准，文档页本身仍需在浏览器里复核。**
- 申请流程（官方 README）：手机号验证登录 → 控制台 → 点“激活”申请 MCP Token → 同意服务协议 → 一键复制。鉴权 `Authorization: Bearer <token>`，服务器 `https://mcp.mcd.cn`，Streamable HTTP，每 Token 每分钟最多 600 次请求（超限 429）。**无 authorize / token / refresh / revoke 公开端点，无 scope 体系，无独立沙箱端点。**
- 工具（官方 README，33 个）：只读（活动日历、优惠、菜单、门店、我的券/积分、历史订单）与写（`create-order` 只返支付链接不代付、`cancel-order`、`mall-create-order`、`draw-lottery`、`auto-bind-coupons`）。

### 2.3 通用标准

- PKCE 自检向量：RFC 7636 附录 B（verifier `dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk` → challenge `E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM`），harness 已跑过。
- 授权码流程参数：RFC 6749 §4.1.1、RFC 7636 §4.3、OpenID Connect Core §3.1.2.1；撤销：RFC 7009。

## 3. 验证（独立 harness，真实通过数）

- harness：`/tmp/delegated-mcp-oauth/`，复用 `~/workspace/marguerite-sprint-7h/design/harness/node_modules`（vitest 3.0.5 / vue 3.5.13 / @vue/test-utils 2.5.1 / jsdom 26.0.0 / typescript 5.7.3）。McpCatalog.vue / mcpCatalogData.ts 用分支（`muse-bridge`，头 `e6b8157d`）上的真实文件；Icon / EmptyState / ControlSwitch / stores/rpc / useConfirm / vue-i18n 为同签名桩；`crypto.subtle` 由 setup 文件用 Node WebCrypto 补齐（jsdom 自身不提供 subtle）。
- 命令：`cd /tmp/delegated-mcp-oauth && ./node_modules/.bin/vitest run`
- 结果：**68 passed，0 failed（5 个文件）**——
  `useMcpOAuth.test.ts` 20（PKCE 向量、URL 构造、回调解析、骨架未接线报错、已核实地址）、
  `useMcpAuthorization.oauth.test.ts` 16（沙箱授权流转、合法授权路径、6 类非法跃迁拒绝、分权限撤销）、
  `useMcpAuthorization.test.ts` 17（第 12 批原样，全部通过）、
  `McpView.test.ts` 10（第 12 批原样，全部通过）、
  `McpView.oauth.test.ts` 5（新入口接线：出现条件、状态流转、说明文案、零 RPC、按钮不外跳）。
- vue-tsc：`./node_modules/.bin/vue-tsc --noEmit -p tsconfig.json`，**0 报错**（覆盖全部交付源文件；harness 自身的 `vitest.config.ts` / `setup-webcrypto.ts` 因复用 node_modules 里没有 `@types/node` 而被排除在 typecheck 之外，与交付文件无关）。 <!-- WALL-CLAIM-OK: 设计稿内部的范围表述，非实现覆盖率结论；实现完成度以 verify.sh 门禁实测为准 -->
- 过程中修过两个真实问题：① `buildAuthorizationUrl` 对占位符端点曾抛含义不明的 `Invalid URL`，已改为抛 `OAUTH_NOT_WIRED`（3 个测试失败 → 修复后全过）；② `McpView.oauth.test.ts` 一处多余括号导致文件无法解析（已修复）。Rust 骨架未编译（需 Tauri 工程与 Windows 环境，见 §4）。
- 无真实凭证检查：对交付目录 grep 密钥模式，**无真实凭证**；全部密钥类字段均为 `__MARGUERITE_OAUTH_CLIENT_ID__` / `__OAUTH_AUTHORIZE_ENDPOINT__` / `__OAUTH_TOKEN_ENDPOINT__` 占位符。

## 4. 遗留风险（未解决，不许说成已解决）

1. **沙箱账号仍需 Noah 提供**：滴滴 MCP Key 与麦当劳 MCP Token 都须 Noah 用自己的账号在官方控制台激活；没有账号就没有任何真实核查可做。
2. **真实 OAuth 未联调**：两家无公开 OAuth 端点可调；B 路框架的 authorize / token 地址全是占位符，换成真地址的前提是 Noah 完成商务 / 开发者资质接洽并拿到服务方书面确认。
3. **keyring 实现未写**：Rust 四个命令（`mcp_oauth_store_token` / `get` / `delete` / `has`）只有签名与注释，真实 `keyring` 调用、lib.rs 注册、capability allowlist 放行都需在 Windows 上补实现与测试；未实现前前端不得调用。
4. **法务待确认**：滴滴 Pro 版 Key 代持范围、麦当劳 Token 代操作（下单/领券）是否在协议允许范围内、下单前二次确认的知情同意效力、个人会员数据的读取明示，见设计文档 §11，共 7 项。
5. **`open.mcd.cn/mcp/doc` 本次抓取失败**：麦当劳文档页结论以官方 GitHub README 与多方转载为准，仍需在浏览器里复核该文档页（尤其 Token 申请步骤与撤销/重新生成入口是否存在）。
6. **麦当劳服务器地址有两个并存写法**：`https://mcp.mcd.cn`（官方 README）与 `https://mcp.mcd.cn/mcp-servers/mcd-mcp`（LobeHub 转载）；代码只写前者并标注 TODO，联调前须核实路径后缀。
7. **仓库级验证未跑**：`npm run typecheck` / `test:unit` 仍需在完整检出或 Windows 本机上跑；第 12 批测试的“无入口”断言已随新行为更新，合并时须同步更新仓库里的 `useMcpAuthorization.test.ts`（本批的原样 17 个测试是在补丁版文件上跑过的）。
8. **ja / fr / de / es 的两个新 i18n 键暂用英文占位**，需母语复核后才能替换；en / zh-Hans 为正式译文。
9. **内存中的 token 无法保证彻底清零**（JS 限制），设计文档已如实写明，不夸大安全性。
