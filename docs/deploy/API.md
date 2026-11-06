# 官网 API 契约

所有响应均为 UTF-8 JSON，下载接口除外。错误结构为 `{"ok":false,"code":"...","error":"..."}`。公开读接口无需鉴权；管理接口接受 `Authorization: Bearer <ADMIN_TOKEN>` 或后台 session cookie。session 的写操作还必须带 `X-Admin-CSRF`。

## 公开接口

### `GET /api/health`

```json
{"status":"ok","version":"1.0.0","db":"ok","time":"2026-11-03T15:00:00+08:00"}
```

DB 不可用时 HTTP 503，`status=error`、`db=unavailable`。

### `GET /api/campaigns?at=2026-11-15T12:00:00+08:00&page=/index.html&scope=all`

- `at` 可省略，默认服务器当前 +08:00 时间；显式值必须精确到秒并使用 `+08:00`。
- 窗口为 `[start,end]`；过期和未来活动在 SQL/过滤阶段排除。
- `scope=individual` 返回 individual + all；organization 同理；all 不做受众限制。
- `page` 必须出现在活动的 `visible_pages`。

```json
[{"id":"site-example-2026-11","title":"官网活动示例","start":"2026-11-01T00:00:00+08:00","end":"2026-12-31T23:59:59+08:00","page":"/index.html","visible_pages":["/index.html"],"scope":"all","note":"示例，待所有者确认"}]
```

### `GET /api/license-tiers`

事实来源：`license_tiers` 表（初始值来自 `db/seed.sql`），不是前端 `pricing.config.json`。返回个人非商用、个人商用、小型组织（自然人成员 ≤20，含 20）、企业（自然人成员 >20）四档；`price` 为 CNY 展示价，企业待定档为 `null`。它与 `admin_users.admin_role` 的 owner/reviewer/operator 完全分离，互不推导，也不含支付或客户端激活语义。

### `GET /api/assets?kind=&license=&min_kernel=&page=1&page_size=20`

只返回 `approved` 资产；过滤为精确匹配；无数据返回 `[]`。`page_size` 1–100。

### `GET /api/assets/{id}`

返回元数据与 `download_url`；pending/rejected 返回 404。

### `GET /api/assets/{id}/download`

先重算磁盘 SHA256，与库内不一致返回 409 `ASSET_HASH_MISMATCH`。成功响应带：

```text
Content-Disposition: attachment; filename=...
X-Content-SHA256: <64 lowercase hex>
X-Content-Type-Options: nosniff
```

### 申请与试用展示记录

- `POST /api/applications`：`{"email":"user@example.com","reason":"..."}` → 201 `{id,status:"pending"}`。同邮箱或同 IP 每 24 小时最多 3 次，超限 429 `APPLICATION_RATE_LIMITED`。
- `POST /api/trials/redeem`：`{"code":"...","email":"user@example.com"}` → 201 active 试用记录（14 天）。一次性、7 天有效、可吊销；已用/吊销 409，过期 410。该记录**不是客户端许可证，不提供激活校验接口**。
- `POST /api/email/consent`：追加 subscribed 事件。
- `GET /api/unsubscribe/{token}`：追加 unsubscribed 事件，不覆盖历史。

### 支付预留

- `POST /api/payments/wechat/orders`
- `POST /api/payments/wechat/notify`

参数未填全时均返回 503 `PAYMENT_NOT_CONFIGURED`；填全后仍返回 501 `PAYMENT_NOT_IMPLEMENTED`，绝不返回交易成功。

## 管理鉴权

### `POST /api/admin/login`

```json
{"password":"首次启动随机口令"}
```

成功设置 `marguerite_admin_session`（HttpOnly、SameSite=Lax；生产 Secure）并返回 `csrf_token`。cookie 只持高熵随机 ID，SQLite `admin_sessions` 保存其 SHA256 键、管理员、CSRF、过期时间、吊销时间、IP 与 UA；登出写 `revoked_at` 后立即失效。口令只存 PBKDF2-SHA256 摘要。

- `GET /api/admin/session`：检查 session 并返回当前 CSRF。
- `POST /api/admin/logout`：需要 CSRF，清除 cookie。

## 活动与授权管理

- `GET/POST /api/admin/campaigns`
- `PUT/DELETE /api/admin/campaigns/{id}`
- `PUT /api/admin/license-tiers/{id}`

活动创建示例：

```json
{"id":"campaign-1","title":"活动","start":"2026-11-01T00:00:00+08:00","end":"2026-12-01T00:00:00+08:00","visible_pages":["/index.html","/index.en.html"],"scope":"individual","note":"示例"}
```

校验：`end > start`、显式 +08:00、scope 枚举、页面在 `config/pages.json`、id 唯一。写操作同步 `data/campaigns.json` 或 `data/license-tiers.json`。

## 资产审核与统计

- `POST /api/admin/assets`：multipart 字段 `metadata`（JSON）与 `file`。上限 200 MiB，扩展名 `.marguerite-bundle`/`.zip`；拒绝路径穿越、ZIP 内绝对路径/穿越、`<script>`、绝对本地路径；重复 id 409。
- `GET /api/admin/assets`：审核队列。
- `POST /api/admin/assets/{id}/review`：`{"status":"approved","note":"..."}` 或 rejected。
- `GET /api/stats/summary`：`assets_total`、`downloads_total`、`campaigns_active`，`source:"sqlite"`。
- `GET /api/admin/downloads`：最近 200 条真实下载，IP/UA 为加盐摘要。

metadata 示例：

```json
{"id":"case-1","kind":"case","license":"MIT","min_kernel":"0.2.20","name":"示例","version":"1.0.0","description":"测试用"}
```

## SMTP

- `GET/PUT /api/admin/smtp`：host、port、tls、username、password、from_address、reply_to；GET 只返回 `password_configured`，不回显密码。
- `POST /api/admin/email/send`：`{"type":"registration_verification|review_notification|invite|marketing","recipient":"...","data":{}}`。
- `GET /api/admin/email/logs`：时间、类型、收件人、结果、失败原因。

未配置返回 503 `SMTP_NOT_CONFIGURED` 并落失败记录。营销邮件要求当前 subscribed 且自动加入退订链接。

## 微信支付参数

- `GET/PUT /api/admin/payment`：mchid、appid、api_v3_key、cert_path、cert_serial、notify_url；密钥不回显。仅参数预留，不实现交易。

## 申请审核、邀请码与审计

- `GET /api/admin/applications`
- `POST /api/admin/applications/{id}/review`：approved 自动生成一次性邀请码；rejected 不发码。
- `GET /api/admin/invites`
- `POST /api/admin/invites/{code}/revoke`
- `GET /api/admin/trials`
- `GET /api/admin/audit`：最近 200 条追加式管理审计。
