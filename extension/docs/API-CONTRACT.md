# 超脑扩展 ↔ 后端接口约定（已落地口径）

> 扩展只调 `https://marguerite.gxggm.com/api/superbrain/*`（见 `lib/api.ts` 的 `API_BASE`）。
> 本文件按**服务端真实实现**（`server/app/superbrain/alerts_api.py` / `alerts.py` / `kill_switch.py`）
> 逐条标注：✅ 已实现（扩展已接线）、⛔ 服务端未部署（扩展不发请求，UI 显式标注「服务端未提供该接口」）。
> 任一接口 404 / 非 2xx / 响应无法解析时，对应区域显示未接通或未部署，**绝不编造状态**。

## 认证

- 管理台 owner 会话：`fetch(..., { credentials: 'include' })`，扩展不申请 `cookies` 权限、不读 cookie。
  用于 `/status`、`/alerts`、`/kill-switch/*`（服务端均为 `require_roles("owner")`）。
- 短期扩展 token：由管理台 `POST /api/superbrain/tokens` 发放（见下），扩展只存 `chrome.storage.session`
  （随浏览器会话失效），请求头 `Authorization: Bearer <token>`。
  **该 token 只用于 `GET /api/superbrain/extension/status`**（服务端 `require_extension_token`）。
- 设备绑定：每个请求都带 `x-superbrain-device: <设备 id>`。设备 id 存 `chrome.storage.local`，
  首次请求生成随机 UUID，不硬编码；服务端 `extension_tokens.py` 据此做设备一致性校验。
- token 只能调 `/api/superbrain/*`，不能调用户/财务/支付接口；管理台可一键吊销，卸载扩展即失效。

## 已实现（✅ 扩展已接线）

| 方法与路径 | 用途 | 鉴权 | 扩展侧落点 |
|---|---|---|---|
| `GET /api/superbrain/extension/status` | 扩展只读状态：`kill_switch_mode` / `defense_effective_mode` / `alerts_unacknowledged` / `due_escalations` / `mail_delivers` / `device_id` | 扩展 token + `x-superbrain-device` | 有 token 时 `api.getStatus()` |
| `GET /api/superbrain/status` | 管理台总览：`kill_switch{...}` / 邮件状态 / `alerts_unacknowledged` / `alerts_total` / `abnormal_timeline` / `tokens_active` / `due_escalations` | owner 会话 | 无 token 时 `api.getStatus()` |
| `GET /api/superbrain/alerts` | 告警列表：`{ alerts: [{ key, name, service, severity: page\|ticket\|info, root_cause, created_at, acknowledged_at, ... }], abnormal_timeline, false_positive_log }` | owner 会话 | `api.getAlerts()`，客户端按 `acknowledged_at` 过滤已确认项 |
| `POST /api/superbrain/kill-switch/stop-defense` | 停掉全部自动防御（防御器回 `log_only`），body `{ reason }` | owner 会话 | `api.setKillSwitch(true)` |
| `POST /api/superbrain/kill-switch/resume` | 恢复常态，body `{ reason }` | owner 会话 | `api.setKillSwitch(false)` |

### 形状适配（纯函数，`lib/api.ts`）

服务端不返回 `overall` / `probes` / `updatedAt`，扩展不猜：

- `overall` 恒为 `unknown`，UI 显示「未知（服务端未提供）」。
- `killSwitchOn` 由 `kill_switch_mode`（`normal` / `defense_stopped` / `manual`）或 `defense_stopped` 推导；
  `defense_stopped` / `manual` 时 UI 标注「自动防御已停（log_only）」或「已接管」，而非「异常」。
- 告警：`severity` page→critical、ticket→warning、info→info；`id`←`key`；`title`←`name`；
  `summary`←`root_cause`；`createdAt`←`created_at`。
- 服务端实际计数（`alerts_unacknowledged` / `abnormal_timeline` / `due_escalations`）原样展示，不加工。

### kill-switch 映射依据

见 `server/app/superbrain/kill_switch.py`：

- 开启（停掉自动防御）→ `POST /kill-switch/stop-defense`，模式 `defense_stopped`，`defense_effective_mode=log_only`。
- 关闭（恢复自动防御）→ `POST /kill-switch/resume`，模式 `normal`。
- `POST /kill-switch/takeover`（接管：所有动作需人工确认）为独立动作，本扩展暂不暴露。
- 扩展侧该动作默认能力关闭，且必须在 UI 二次确认（`confirmed=true`）后才发送。

## 服务端未部署（⛔ 扩展已删除调用，UI 显式标注）

以下路径在仓库后端**无实现**（全仓检索仅命中扩展自身文档），扩展不再调用、不发请求、不伪造结果：

| 方法与路径 | 原用途 | UI 表现 |
|---|---|---|
| `GET /approvals` | 审批队列 | 审批页显示「服务端未提供该接口」+ 禁用按钮 |
| `POST /approvals/{id}/approve` | 批准审批项 | 同上 |
| `POST /approvals/{id}/reject` | 驳回审批项 | 同上 |
| `POST /actions/{id}/trigger` | 触发已批准的维护动作 | 状态页/规则页显示未部署 + 禁用按钮 |
| `POST /fixes/{id}/approve` | 批准修复草稿 | 修复草稿页显示未部署 + 禁用按钮 |
| `GET /timeline` | 健康时间线 | 时间线页 / popup「最近动作」显示未部署 |
| `GET /audit` | 服务端审计读取 | 不调用；审计页只展示本地记录 |
| `POST /audit` | 扩展动作写服务端审计 | 不调用；`recordAudit()` 只写本地只读记录（`synced=false`） |
| `POST /kill-switch`（`{enabled}`） | 旧版开/关 | 已改为上表真实三档端点 |

## 管理台分发的 token 端点（服务端已实现，扩展只消费）

| 方法与路径 | 用途 |
|---|---|
| `POST /api/superbrain/tokens` | 签发扩展 token（明文只返回一次），body `{ device_id, device_label, ttl_hours }` |
| `GET /api/superbrain/tokens` | 列出 token |
| `POST /api/superbrain/tokens/{id}/revoke` | 吊销单个 token |
| `POST /api/superbrain/tokens/revoke-all` | 吊销全部 token |

## 管理台供管理员下载 zip 的后端端点（对接说明，后端是另一路在做）

> 本节只写对接说明，不编造后端接口。扩展侧不实现、不调用该端点。

- 需求（Noah 已定）：所有管理员可从管理台后台获取扩展 zip；分发为自托管 zip，开发者模式加载，不上 Chrome Web Store。
- 期望后端一路提供（建议，具体路径由后端定）：
  1. 一个管理员可见的下载入口，例如管理台“超脑”分区内的“下载扩展”按钮，指向一个受限下载端点
     （仅 owner/管理员可访问，返回最新发布的 zip + `SHA-256` 校验值 + 版本号）。
  2. 发布流程：扩展发布者（见 `DISTRIBUTION.md`）把 `marguerite-superbrain-extension-<版本>.zip` 与
     `SHA256SUMS.txt` 交给后端一路或直接放到服务器指定目录；后端只做托管与鉴权，不改 zip 内容。
  3. 版本号来源：以扩展 `package.json` / `wxt.config.ts` 的 `version` 为准；每次发布递增，
     并在管理台展示当前版本与哈希清单，管理员下载后可自行核对。
- 在后端端点就绪前，管理员通过本仓库的 `DISTRIBUTION.md` 手动分发 zip（见发布哈希清单一节）。
