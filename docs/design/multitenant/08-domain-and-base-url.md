# 08 · 域名与地址配置

## 1. 运行时规则

“站点域名 / 对外基址”是现有后台支付设置视图中的可空字段，保存到 `SITE_BASE_URL` 并立即更新当前进程 Settings；不重启、不重新构建、不在启动时校验。允许空、主机名、IPv4/IPv6、端口与路径前缀；非法值只产生后台警告，不能阻止启动。

解析顺序：

1. 配置非空：去掉末尾 `/`；带 `http://` 或 `https://` 时原样使用。未带 scheme 时使用当前请求 scheme 补全；纯路径前缀则接到请求根地址后。
2. 配置为空：从请求 `Host` 与首个合法 `X-Forwarded-Proto`（仅 http/https）推导，不使用任何构建期域名。
3. 生成链接只做字符串/URL 组合，不把配置注入响应头或 nginx `server_name`；nginx 渲染在空/非法值时使用 `_` 占位并提示，不中止应用启动。

无 CORS 中间件即默认同源策略，127.0.0.1 与局域网 IP 可同源访问；不能添加“仅域名白名单”。Cookie 不写 Domain，HTTP 不加 Secure；HTTPS 自动加 Secure。后台与静态资源/API 使用相对路径，使路径前缀经反代去前缀后仍可用。

安全取舍：Host 推导满足本地开发，但公网密码找回链接可能受 Host  poisoning 影响；正式公网应在反代限制 Host，并在后台保存明确基址。该提示不阻止启动。

## 2. 基址快照

| 记录 | 快照字段 | 时点 |
|---|---|---|
| 订单 | `callback_base_url` | provider 下单前；完整 notify URL 由该快照生成并存订单 |
| 邮件 token / 发送记录 | `base_url_snapshot` | 生成验证、找回或退订链接时 |
| 未来 OIDC 登录连接 | `callback_base_url` | 发起授权码流程时；当前未接 OIDC，不宣称已有第三方登录 |

读取待支付订单、重发回调或补单时使用记录内快照；运行时基址变更只影响新订单/新邮件。沙箱回调本身仍按 provider 单号与签名定位，所以改域名不会使旧订单掉单。

## 3. 硬编码盘点与处理口径

2026-11-06 全仓检索 `mg.gxggm.com`：

- 现行官网/服务端：`server/app/config.py:34`、`website/site-config.js:5`；改为空默认/相对路径。
- 生成与部署：`scripts/check-pricing-config.py:182-195` 不再要求绝对 HTTPS 域名；`deploy/baota/scripts/render_nginx.py:13-23` 接受空、IP、端口、路径；相关 `.env.example`、部署说明和测试同步。
- 桌面授权：`gui/src-tauri/src/licensing.rs:22` 及同文件请求点是独立客户端授权通道，且文件有并发改动；本轮不得覆盖他人修改。若未另行接线，最终报告必须把它列为未完成的硬编码边界，不能宣称“全仓清零”。
- `docs/audit/2026-11-04-public-exposure-incident.md` 的命中是历史 NXDOMAIN 证据；`docs/design/2026-11-04-license-channel-contract.md` 是历史设计/当时状态。保留原文，不伪造历史；新配置语义以本文为准。

GitHub 下载地址、模型下载地址和 `kljyouth1.github.io` 是第三方发布/元数据地址，不是待配置的 Marguerite 服务域名，不机械替换。

## 4. UNMETERED 在既有后台的呈现

不新增页面。计量区域遇到 `UNMETERED` 必须显示“未知（存在未计量路径）”与 `UNKNOWN_PARTIAL_COVERAGE`，不能显示 0、0% 或“已节省”；`NOT_EVALUATED` 显示“未接线”，`NATIVE_NO_DECISION` 显示“无 LLM 决策”。空基址、IP、域名和路径前缀只改变 URL 推导，不改变这些状态语义。报表 API 使用相对路径，覆盖率只展示 `host_known_model_tool_rounds` 分母，不暗示插件内部已覆盖。

## 5. 可执行验收

1. 基址为空，以 `Host: 127.0.0.1` 注册、登录、下单：订单 notify URL 必须来自 `http://127.0.0.1/...`，Cookie 无 Domain、无强制 Secure；沙箱 paid 回调到账。
2. 不重启进程，把基址改为带端口/路径的值；新邮件和新订单使用新值。
3. 对第一步创建的仍 pending 的旧订单发送 paid 回调：仍从旧快照读 notify URL，且权益/配额正确到账。
4. 空、非法或填错值启动应用均成功；nginx 渲染不得因此阻断启动。
