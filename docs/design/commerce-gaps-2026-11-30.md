# 商业化缺口清单（2026-11-30 七小时冲刺·商业化分路）

> 核查基准：`muse-bridge` 分支头 `b6b06c4e`（2026-11-30）。
> 核查方式：只读。GitHub 连接器 `get_file_contents` 逐文件直读
> `website/` 目录清单与 `license-tiers.json`、`account.html`、`account.js`、
> `control.html`、`activate.html`、`checkout.html`、`license.html`、
> `license.js`、`site-config.js`、`site-auth.js` 的文件头与正文片段，
> 对照本地已有的 `GAP-AUDIT.md` 与 `WEBSITE-AUDIT.md`。
> **方法限制（必须先说明）**：本次读取中 GitHub 连接器在最后一次调用
> 返回 HTTP 429，此后按规则停止向 GitHub 发任何新请求；因此以下结论
> 只以“已读到的原文 + 两份本地盘点”为准：
> - `workbench/` 未读到，§5 记为未核实；
> - `webui/` 里与许可 / 用量相关的视图未逐文件核实，§5 记为未核实；
> - `server/` 的接口实现状态未核实——凡写“接口不存在 / 未部署”，
>   都是指“前端页面如此呈现、且没有已读到的后端证据”，不是全仓穷举结论。

## 1. 本次补齐的部分（staging 文件，见 TEST-REPORT.md）

| # | 补齐 | 文件 | 状态 |
|---|---|---|---|
| 1 | 个人用量页（新页）：只读 `/api/v1/account/usage`，401 / 404 / 空态 / 字段缺失全部如实显示，不补假数据 | `website/usage.html`、`website/usage.js` | 前端完成；接口已实现（§2.1） |
| 2 | 账户页加用量入口：只加链接卡片，不动三个账户接口与 `account.js`，不在本页补用量计数 | `website/account.html`（staging 补丁版） | 前端完成；推送时与分支版 diff 合并 |
| 3 | 控制台接口状态小部件：只显示 7 个同源接口的 HTTP 状态与一句话说明，不展示业务数据 | `website/ops-status.js` | 前端完成；需在 `control.html` 加两行接入（§3） |
| 4 | 桌面端许可状态卡片（props-only）：不发请求、不调 Tauri 命令、不读本地文件；未传字段写“未返回”，未知状态写“未知状态” | `webui/src/components/marguerite/LicenseStatus.vue` + `LicenseStatus.test.ts` | 前端完成；host 接线与 i18n 补键待定（§2.5、§4） |
| 5 | 用量接口约定稿（给后端） | `docs/design/commerce-usage-api-contract-2026-11-30.md` | 约定稿；接口已实现（`server/app/account_api.py:97-98`） |
| 6 | i18n 键表（给完整检出补键用） | `docs/design/commerce-i18n-keys-2026-11-30.md` | 键表；未补进仓库 locale 文件 |

## 2. 做不了的部分（需后端 / 支付通道 / 真实数据）

### 2.1 用量接口已实现（原“本身不存在”已过时）

- 已实现：`GET /api/v1/account/usage` 已有后端实现（`server/app/account_api.py:97-98`，`@router.get("/account/usage")`，只读；数据来源 `mt_quota_balances` 当期行，见接口约定稿）。
- 仍待定：用量口径细节（按什么计、周期是自然月还是滚动 30 天、`limit` 从哪来）见接口约定稿 §4，仍需 Noah / 后端定夺。
- `usage.html` 在接口未部署时显示“用量接口未部署（HTTP 404）”仍是正确行为；已部署后直接显示真实用量，不要为了“好看”补示例数据。

### 2.2 真实支付通道没有接线

- 现状（已读原文）：`checkout.html` 的金额只由市场接口的 `price_cents`
  与 `currency` 渲染，支付渠道取自接口返回的可用渠道，没有可用渠道时
  给替代路径；`license.js` 的下单链路是
  `GET /api/v1/auth/session → POST /api/v1/auth/refresh（取 csrf_token）
  → POST /api/v1/orgs/{org_id}/orders（带 Idempotency-Key 与 X-CSRF-Token）
  → POST /api/v1/org…`。这些都是前端约定的流程，后端与支付服务商
  （PSP）的真实状态本次未核实。
- 缺什么：支付服务商签约与密钥、真实可用的支付渠道列表、订单创建后
  的回调 / 对账、退款与发票流程。
- 需要谁：Noah（选支付服务商、签约）+ 后端（接支付回调、订单状态机）。
- 前端能做的已做完：结算页与档位页不写价格字面量、不伪造“支付成功”。

### 2.3 真实订单 / 许可数据不存在于前端

- 现状：`account.html` 的三块数据只来自三个同源账户接口；接口未部署时
  如实显示状态码。前端没有任何种子数据、示例订单或假许可。
- 缺什么：已部署的后端 + 真实订单；许可签发（`activate.html` 的激活
  流程依赖后台签出许可令牌与同步令牌）需要后端密钥与设备指纹绑定逻辑。
- 需要谁：后端（部署 + 种子 / 真实数据）。

### 2.4 运营后台（`/admin/login`）的后端

- 现状（已读）：`control.html` 是四个入口的索引页（运营后台、账户与
  已购权益、目录与许可接口、API 售卖与桌面端）；`account.html` 里留了
  “进入管理员登录 → /admin/login”链接。管理后台本身的页面与接口
  本次未读到，后端状态未核实。
- 缺什么：管理员登录后的真实运营能力（订单处理、生态上架审核、API
  配置、退款、公告 / 活动配置）。
- 需要谁：后端 + Noah（运营权限模型：谁能进后台、能改什么）。
- 前端能做的已做完：`ops-status.js` 让控制台一眼看到 7 个接口是否可用，
  但这只是“状态表”，不是运营后台本身。

### 2.5 桌面端许可数据的来源未定

- 现状：`LicenseStatus.vue` 是 props-only 卡片，host 必须传入许可数据；
  host 从哪里读许可（官网账户接口？本地许可文件？Tauri 命令？），
  本次未核实——`webui/` 与 `core/src/`（除 lib.rs 外）不在本次已读范围，
  且 GitHub 429 阻止了进一步检索。
- 缺什么：一个已定的桌面端许可读取源 + host 接线（在哪个视图挂载、
  何时刷新、401 时跳登录还是只显示未登录）。
- 需要谁：桌面端 / core 负责人 + Noah（许可在桌面端的刷新与吊销策略）。

## 3. `control.html` 接入 `ops-status.js` 的方法（两行，推送时做）

`control.html` 本次没有出 staging 补丁版——原因：本次只读到了它的文件头
与盘点摘要，没有读到全文，盲改有把现有入口改坏的风险。接入方法如下，
在完整检出上核对行号后实施：

```html
<!-- 在控制台“接口状态”分区里加一个容器（位置由推送者按 control.html 现有结构定） -->
<div data-ops-status></div>

<!-- 与其他脚本并列加载；容器不存在时脚本什么都不做，可安全先行部署 -->
<script src="ops-status.js" defer></script>
```

检查的 7 个接口：`/api/license-tiers`、`/api/plans`、
`/api/v1/auth/session`（公开只读）、`/api/v1/account/orders`、
`/api/v1/account/licenses`、`/api/v1/account/devices`、
`/api/v1/account/usage`（需登录）。只显示 HTTP 状态与一句话说明，
不展示业务数据；401 是“需登录”，404 是“接口未部署”。

## 4. 推送前清单（在完整检出 / Windows 本机上做，VM 上不做）

1. `account.html`：把 staging 补丁版与分支版逐行 diff，确认除用量入口
   卡片外无其他差异，再合并；不要直接覆盖（分支版可能已有他人改动）。
2. `usage.html` / `usage.js` / `ops-status.js`：新增文件，确认部署包
   原样携带 `website/`（见 LOGIN-DEPLOYMENT-CHECKLIST.md §4 的做法），
   上线后 `curl -sI` 逐个确认 200。
3. `control.html`：按 §3 接入 `ops-status.js`，核对现有四个入口不动。
4. i18n：按 `commerce-i18n-keys-2026-11-30.md` 把 `license.status.*`
   补进六个 locale 文件（ja/fr/de/es 初译需复核）。
5. 在完整检出上跑：`npm run typecheck`、架构守卫、
   `npm run test:unit -- src/components/marguerite/LicenseStatus.test.ts`、
   `scripts/verify.sh --website`、官网链接检查、本地静态服务器预览
   （usage.html 的 401 / 404 / 空态 / 有数据四种状态，见 TEST-REPORT.md §4）。
6. 山间小屋、首页无账户入口注释、第 4 支视频等既有约束照旧，不受本次
   改动影响；本次未动 `index.html`、`license-tiers.json`（只读导出物）、
   `pricing.js`、`main.js`、`styles.css`。

## 5. 本次未核实（不要当作已确认）

1. `workbench/`：工作台的付费 / 许可 / 用量 / 运营面未读到——GitHub
   连接器 429 后停止请求，需另起一次只读核查。
2. `webui/` 许可 / 用量相关视图：除本次新增的 `LicenseStatus.vue` 外，
   是否已有其他许可 / 用量视图未核实（search_code 不可用 + 429）。
3. `server/`：全部同源接口（`/api/license-tiers`、`/api/plans`、
   `/api/v1/auth/session`、`/api/v1/account/*`、`/api/v1/orgs/*/orders`、
   市场接口）的实现状态未核实；`/api/v1/account/usage` 现已实现
   （`server/app/account_api.py:97-98`），“接口未部署”的说法对它已过时；
   其余接口以“前端页面如此约定”为准。
4. 支付通道、`/admin/login` 后台、许可签发密钥：均未核实实现状态。
5. 仓库级 `npm run typecheck` / `test:unit` / 架构守卫 / 全量门禁：
   均未跑（见 TEST-REPORT.md 未验证项）。
