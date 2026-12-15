# 蜜罐自动封禁闭环（2026-12-11）

> 目标：把「注册表单蜜罐命中」从一次性 400 拒绝，接成可取证、可自动封禁、可解封的闭环；
> 同时修正反代后的真实 IP 解析，让 IP 封禁在生产（Nginx → 回环上游）真实生效。

## 1. 调研与取舍（动工前定向调研）

| 参考 | 结论 | 采用/不采用 |
|---|---|---|
| fail2ban 落地实践（findtime / maxretry / bantime、递进封禁、ignoreip 白名单）<br>https://m.freebuf.com/news/474462.html<br>https://www.cnbugs.com/post-8228.html | 窗口内阈值触发、首犯 1h → 再犯 24h → 第三次 7 天；**必须**有白名单与本机排除，避免把自己关在门外 | **采用**：复用既有 `DefenseEngine` 的同一套阶梯与 allowlist；内部地址/非法 IP 永不封禁 |
| CAPTCHA alternatives / 蜜罐字段实践<br>https://m.geetest.com/en/article/top-captcha-alternatives-bot-protection | 蜜罐适合低风险表单 spam；误报主要来自自动填充，阈值不宜取 1 | **采用**：窗口内阈值 2（`DefenseConfig.honeypot_threshold`），留一次误触余量；**不采用**验证码（需要第三方密钥与前端改造） |
| Nginx 反代真实 IP 与 XFF 伪造<br>https://m.php.cn/faq/2661449.html<br>https://m.php.cn/faq/2505983.html | 只可信 TCP 对端；最外层用 `$remote_addr` 写 `X-Real-IP`；后端不得对公网对端采信任何转发头 | **采用**：仅当对端是回环/内网时读 `X-Real-IP`，其次取 XFF 最后一跳；公网对端一律用对端地址 |

## 2. 实现（代码事实）

- `server/app/superbrain/defense.py`
  - `DefenseConfig.honeypot_threshold = 2`（窗口复用 `ip_fail_window`，默认 10 分钟）。
  - `DefenseEngine.record_abuse_signal(ip, reason)`：与登录失败共用 IP 窗口与封禁阶梯；
    非法 IP、内部地址、allowlist 不入账；重复命中已封禁 IP 不重复计分。
- `server/app/multitenant/api.py`
  - `client_ip()`：信任链解析（回环/内网对端 → `X-Real-IP` / XFF 末跳；公网对端 → 只用对端）。
  - `_defense_blocked(ip)` / `_observe_abuse(ip, reason)`：均 fail-open（引擎故障不影响认证语义）。
  - `/auth/register`：封禁期 403 `IP_BLOCKED`；蜜罐命中记一次滥用信号后仍返回通用 400。
  - `/auth/login`：封禁期同样 403 `IP_BLOCKED`（与注册同一口径）。
- `deploy/baota/nginx-site.conf.example`：所有反代 location 增加
  `proxy_set_header X-Real-IP $remote_addr;`（并把 XFF 补齐），建立可信边界。

## 3. 边界与未覆盖

- 封禁状态在进程内存（与既有 `DefenseEngine` 同构）。多 worker 部署时各 worker 各自计数；
  当前生产按单 worker systemd 部署，成立；扩多 worker 需把封禁表落库再评估。
- 管理后台登录（`extended.py`）仍走自己的账号维度锁；本次不改其口径。
- 已签发的 refresh token 不走封禁检查（避免共享 NAT 用户被登出）；令牌撤销仍由既有机制负责。
- 生产 Nginx 需要同步 `X-Real-IP` 头后本特性才真正识别公网客户端；仓库只提供示例配置，
  线上变更需单独执行 `nginx -t` + reload 并留回滚。

## 4. 测试

`server/tests/test_honeypot_autoban.py`（4 例，全部通过）：
1. 两次蜜罐命中 → 封禁 → 注册/登录均 403；
2. 回环地址命中 3 次永不封禁；
3. 内网对端透传 `X-Real-IP` 被采信并封禁真实客户端；
4. 公网对端伪造 `X-Real-IP` 不被采信，封禁落在真实对端。
