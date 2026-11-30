# 用量 API 与 MCP 授权落地说明（2026-11-30）

> 本文档是 `usage-mcp` 一批的落地记录。两档都按“能落地”做了真实实现；
> 没有编造的用量数字，没有伪造的已授权状态，没有真实凭证。
> 已推送（`04471bd8`，2026-11-30 02:49 UTC）。仓库级 `npm run typecheck` / 全量门禁仍需在完整检出或 Windows 本机上跑。

## 0. 背景与结论

- 商业化分路已推（`f17d9fa0`）：`website/usage.js` 只读 `GET /api/v1/account/usage`，
  按约定稿 `docs/design/commerce-usage-api-contract-2026-11-30.md` 形状 A 渲染，
  缺字段逐格“接口未返回该字段”，不补 0、不补示例数据。
- 本批之前缺口（`commerce-gaps-2026-11-30.md`）：用量接口本身不存在；MCP 真实
  授权流程未接线（只显示“已记录”提示）。
- 本批核查结论：**server/ 里已有真实计量数据源**，因此用量 API 按约定稿真实
  实现，不写计划文档。MCP 真实 OAuth 仍未接线，但授权请求从“已记录”提示改
  为诚实状态机 + 前端接线，状态持久化到本地。

## 1. 用量 API：真实实现（第 1 档）

### 数据源（均已在 muse-bridge 上逐文件核实，head `836e8f64`）

- 账面：`mt_quota_balances`（`server/app/multitenant/migrations/001_init.sql`），
  `(org_id, unit, period_start_ms)`，`unit ∈ {token, edg_cache}`，
  `granted / consumed / soft_limit / hard_limit / overage_policy`。
- 扣减：`QuotaService.consume`（`server/app/multitenant/quota.py`），带
  `usage_id` 幂等与硬上限；`consumed` 是网关真实计量的结果。
- 周期：`period_bounds`（day/week/month，Asia/Shanghai UTC+8，无夏令时）。
- 归属：`mt_memberships (org_id, user_id, role)`；登录主体 `current_identity`
  未登录时 401 `UNAUTHORIZED`（与前端 401 处理一致）。
- 路由挂载：`server/app/main.py` 以 `prefix="/api/v1"` 挂载 `account_router`，
  因此 `account_api.py` 里的 `@router.get("/account/usage")` 即
  `GET /api/v1/account/usage`，与 `usage.js` 请求的地址完全一致。

### 实现：`server/app/account_api.py`（整文件，相对分支只改这一文件）

- 新增端点 `GET /account/usage`，模块 docstring 由 3 端点改为 4 端点。
- 只读：只有 SELECT，**绝不调用 `ensure_period`**（GET 绝不以读操作触发额度授予；
  无 entitlement 的组织返回空分项，而不是 409 `QUOTA_NOT_CONFIGURED`）。
- 口径（与 `/api/v1/me/overview` 的 `available = max(0, granted - consumed)` 一致）：
  - `items`：每条当期账面行一条，`used = consumed`、`limit = granted`、
    `remaining = max(0, granted - consumed)`；`unit` 原样返回 `tokens` /
    `edg_cache`（`token` 对外显示为 `tokens`，与约定稿一致）；`label` 为
    “Token 用量” / “缓存用量（EDG）”，多组织时追加 `· {org_id}`；
    `updated_at` 为账面 `updated_at_ms` 的业务时区 ISO 时间。
  - `totals`：**只汇总 token 单元**（跨组织求和）；没有 token 行时不返回
    `totals`，前端按约定显示“接口未返回汇总用量”，不补 0。
  - 周期：`period_start` / `period_end` 取账面起止的业务时区日期
    （`period_end` 是周期内最后一天，因 `period_end_ms` 是左闭右开的下周期起点，
    减 1ms 再取日期）；`resets_at` 是下周期起点的准确时刻。
  - 没有当期账面行：`items: []` 且不返回 `totals` / 周期字段（与本文件其他
    端点“没有数据时返回空列表而不是 404”一致）。
  - **分项没有 `model` 字段**：计量账本（`mt_metering_ledger`）只有
    `traffic_class` / `source_id`，没有按模型拆分的用量；缺失就省略，
    前端逐格写“接口未返回该字段”，不编造模型名。
- 权限：只读当前登录主体所属组织（`mt_memberships` 按 `user_id` 过滤，
  `ORDER BY org_id`），跨组织天然不可达；不接受任何“查谁”的参数。

### 测试：`server/tests/test_account_usage.py`（9 个，新增）

按 `test_account_selfservice.py` 的既有范式（`client` 夹具 + 临时 sqlite 库 +
`AuthService.register` + 会话 cookie + 直接插表），覆盖：

1. 未登录 → 401 `UNAUTHORIZED`；
2. 无账面行 → 200、`items == []`、无 `totals` / 周期字段；
3. token + edg_cache 行 → totals / items / 周期 / resets_at 全部正确，且
   `model` 字段不存在；
4. 只有 edg_cache 行 → 无 `totals`；
5. 过期周期行不计入当期；
6. 只读：两次 GET 后 `mt_quota_balances` 行数不变、`mt_quota_ledger` 无新增行；
7. 两用户各自只看到自己组织的用量；
8. 多组织 token totals 跨组织求和，分项 label 带组织 id；
9. `granted < consumed` 的历史冲正场景下 `remaining` 钳在 0（与 `/me/overview` 同口径）。

### 验证结果（仓库自有测试方式）

- 环境：把 `muse-bridge` 的 `server/` 树经 GitHub 连接器取到
  `/tmp/marguerite-server`（连接器路由，未用 git clone），装
  `server/requirements.txt` 的钉死版本（fastapi 0.159.1 / starlette 1.9.0 /
  pytest 9.1.1），在该副本上把本批两个文件覆盖进去跑 pytest。
- `tests/test_account_usage.py`：**9 passed**。
- 回归：`tests/test_account_usage.py tests/test_account_selfservice.py`：
  **18 passed**。
- 全量：`pytest tests -q --ignore=tests/multitenant`（`requirements.txt` 里
  “期望 76 passed”已过时，本次共 331 个用例）：
  **328 passed，3 failed**（330 秒）。3 个失败与本批无关，且已做原版对照：
  `test_pages_whitelist_rebuilt_from_live_site`（`website/*.html` 不在
  scratch 副本里，live 集合为空）、
  `test_nginx_is_rendered_from_single_site_base_url`（`deploy/baota/scripts/
  render_nginx.py` 不在副本里）、
  `test_offline_bundle_contains_required_pages_and_signing_dependencies`
  （`deploy/baota/marguerite-site-*.zip` 不在副本里）——把 `account_api.py`
  换回分支原版、去掉本批测试文件后重跑，**3 个失败一模一样**，证实是
  scratch 副本只取了 `server/` 树所致，与用量接口无关。完整日志在
  `~/workspace/marguerite-push-2026-11-30/usage-mcp-full-suite.log`
  （不在推送目录内）。
- 注意：`/tmp` 是 512 MB tmpfs，第一次全量跑中途因 pytest 临时目录
  （422 MB）写满而中断（`OSError: [Errno 28]`，与测试本身无关）；
  已清缓存并改用 workspace 下的 `--basetemp` 重跑。

## 2. MCP 授权：诚实状态机 + 前端接线（第 2 档）

依据 `docs/design/mcp-authorization-flow-2026-11-29.md` §0 / §4：
默认未授权；状态由一次真实核查驱动，不由“用户点过按钮”推断；写操作每次确认；
可撤销且立即生效；凭据不进日志/聊天/仓库；沙箱先行（滴滴、麦当劳）。

### 实现

- `webui/src/composables/useMcpAuthorization.ts`（新增，模块级单例 store）：
  - 状态：`not-requested → requested → awaiting-provider → denied / revoked`；
    `requested → sandbox-pending`（仅滴滴 `didi`、麦当劳中国 `mcdonalds-cn`）；
    `not-wired`（目录项本身待核实、无可用授权入口）。
  - **`authorized` 只在类型里保留，本版本没有任何代码路径写入它**：
    没有真实核查调用（只读接口 / token 有效期），就永远不显示“已授权”。
    `canCallService(serviceId)` 只有 `authorized` 才返回 true，因此本版本对
    一切服务都返回 false——“不凭空调用未授权的服务”的执行点。
  - 持久化：localStorage，键 `marguerite.mcp.authorization.v1`，
    `{version: 1, records}`；每次变更写时间戳、请求时的范围文案与完整流转历史
    （审计用）；损坏的本地记录丢弃重建，不抛错、不伪造状态。
  - 沙箱指引（只有数据，没有凭据、不发起请求）：滴滴 →
    `https://mcp.didichuxing.com/`（先走调试/沙箱端点；MCP Key 写在 URL 里即凭据，
    只进系统钥匙串）；麦当劳中国 → `https://open.mcd.cn/mcp/doc`（扫码登录后申请
    MCP Token Bearer，只进系统钥匙串）。两处都带警告文案
    “沙箱，未接真实 OAuth：本版本不做任何真实核查，走完沙箱步骤也不会显示‘已授权’”。
  - 终态规则：`denied` / `not-wired` / `revoked` 是终态，`deny` / `revoke`
    对终态是空操作；终态后可重新请求（重新走官方授权）。
- `webui/src/views/McpView.vue`（整文件，相对分支的改动）：
  - `onCatalogAuthorizationRequest` 不再只写“已记录”提示：查 `DEFAULT_ITEMS`
    拿到目录项后经 store 记录请求（时间 + 范围），同时保留原有
    `mcp.page.catalogRequestRecorded` 提示（原有 6 个测试不断言失效）。
  - 新增授权状态面板（`data-testid="mcp-auth-states"`）：每行显示服务名、
    状态徽标（`mcp.auth.status.*`）、更新时间、请求时的范围文案；操作按钮：
    去官方授权（打开 docsUrl，同时记 `awaiting-provider`）、沙箱指引
    （仅滴滴/麦当劳，记 `sandbox-pending`）、放弃、撤销；沙箱行另有
    `mcp.auth.sandboxNote` 提示。样式沿用既有 `.mcp-note` / `.mcp-badge` 模式。
  - 第 ⑤ 分区注释同步更新：说明状态机与“不显示已授权”的原因。
- i18n：`mcp.auth.*` 共 13 个键（8 个状态 + openProvider / openSandbox /
  deny / revoke / sandboxNote），补进 6 个 locale 文件
  （`webui/src/locales/{en,zh-Hans,ja,fr,de,es}.json`，相对分支只加
  `mcp.auth`，其余键逐字节不变，已脚本校验）。ja/fr/de/es 译文沿用 A2
  前例，需母语复核。
- `webui/src/components/marguerite/mcpCatalogData.ts` / `McpCatalog.vue` 未改动：
  目录数据与“只发出 `request-authorization` 事件”的行为保持原样。

### 测试

- `webui/src/composables/useMcpAuthorization.test.ts`（新增，17 个）：
  默认未授权；请求只记录请求本身（时间/范围/历史/持久化）；重复请求不产生
  第二条历史；待核实项记 `not-wired`；损坏的本地记录丢弃重建；打开官方页
  ≠ 完成；滴滴/麦当劳可进沙箱、终点是 `sandbox-pending` 且带警告；无沙箱
  指引的服务进不了沙箱；`deny` / `revoke` 流转与终态空操作；撤销后可重新请求；
  **“绝不伪造已授权”一组**：走完全部 7 条可达流转，`canCallService` 始终 false，
  状态永不为 `authorized`，且 store 上不存在 `setAuthorized` /
  `markAuthorized` / `grantAuthorization` 入口。
- `webui/src/views/McpView.test.ts`（整文件，原有 6 个测试原样保留，新增 4 个）：
  请求滴滴后面板出现 `requested` 行（含真实 scopes 文案、更新时间、本地持久化），
  无 RPC、无“已授权”；滴滴进沙箱后为 `sandbox-pending` 且有沙箱提示；
  高德地图无沙箱按钮；放弃/撤销流转且撤销态经 localStorage 重载后仍在。

### 验证结果（独立 harness）

- harness：`/tmp/verify-usage-mcp`，复用
  `~/workspace/marguerite-sprint-7h/design/harness/node_modules`；
  staging 文件以符号链接挂入，`McpCatalog.vue` / `mcpCatalogData.ts` 用分支
  上的真实文件（未改动），`Icon` / `EmptyState` / `ControlSwitch` /
  `stores/rpc` / `composables/useConfirm` / `vue-i18n` 为同签名桩
  （测试里 `vue-i18n`、`@/stores/rpc`、`@/composables/useConfirm` 仍由
  `McpView.test.ts` 的 `vi.mock` 覆盖）。
- vitest：**27 passed**（composable 17 + McpView 10）。
- vue-tsc：**0 报错**。
- 与先前批次相同：以上是独立 harness 的数字，仓库级 `npm run typecheck` /
  `test:unit` 仍需在完整检出上跑（见 Windows 清单）。

## 3. 文件清单（全部在 `~/workspace/marguerite-push-2026-11-30/usage-mcp/`，按仓库相对路径）

| 仓库相对路径 | 说明 |
|---|---|
| `server/app/account_api.py` | 整文件：新增 `GET /account/usage`（只读） |
| `server/tests/test_account_usage.py` | 新增：9 个契约测试 |
| `webui/src/composables/useMcpAuthorization.ts` | 新增：授权诚实状态机 |
| `webui/src/composables/useMcpAuthorization.test.ts` | 新增：17 个测试 |
| `webui/src/views/McpView.vue` | 整文件：状态面板 + store 接线 |
| `webui/src/views/McpView.test.ts` | 整文件：原有 6 个 + 新增 4 个 |
| `webui/src/locales/{en,zh-Hans,ja,fr,de,es}.json` | 整文件：各加 `mcp.auth` 13 键 |
| `docs/design/usage-api-mcp-authorization-2026-11-30.md` | 本文件 |

## 4. 仍需 Noah / 后端做的事（逐项）

1. **按模型拆分的用量**：`mt_metering_ledger` 只有 `traffic_class` /
   `source_id`，没有按模型拆分的用量；用量页分项的 `model` 格目前按约定
   显示“接口未返回该字段”。要出按模型用量，需后端在计量写入处记录模型
   （写入口径与是否回溯历史数据由后端定），前端不改口径。
2. **用量口径的最终确认**：本批按账面 `granted / consumed` 实现；
   若 Noah 要按“请求数”而非 token 计、或按日历月之外的周期切分，
   需在 `period_bounds` 与 `QuotaService` 侧改口径，本接口只读账面。
3. **真实 OAuth 授权**：`authorized` 状态目前不可达。接通需：
   各服务真实 OAuth 流程 + 一次只读核查调用（核查通过才写 `authorized`），
   再由核查函数调用 `canCallService` 的门禁。建议先做有沙箱的滴滴、
   麦当劳（流程文档 §8），生产首次下单前须再确认一次；法律侧确认各服务的
   注册/使用协议文本与美团备案表述。
4. **沙箱实测**：滴滴调试端点与麦当劳 Token 申请流程需在真实沙箱账号
   上走通（只读调用验证），且在真机上核对 Android/iOS 权限分级弹窗与
   撤销立即生效；本批只做了指引文案与状态机，未做任何真实调用。
5. **ops 后台**：`control.html` 的 `ops-status.js` 集成仍按
   `commerce-gaps-2026-11-30.md` 待办（本批未做）。
6. **仓库级验证**：推送后在完整检出上跑 `npm run typecheck` /
   `test:unit` 与 `server` 全量 pytest（本批的 9/18 与 27/27 均来自
   独立 harness / scratch 副本，见 §1 / §2；ja/fr/de/es 的 `mcp.auth.*`
   译文需复核）。
