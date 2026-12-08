# Nginx 加固 + Coraza 影子模式：部署说明

> 部署包在仓库外，不要猜测仓库里的 nginx 配置路径。本说明只讲“把
> `nginx-superbrain.conf.example` 的内容并入服务器真实站点配置”的步骤。
> 不动线上服务器是本次任务的红线：以下步骤只在部署窗口由负责部署的人
> 执行，本次不执行、不推送。

## 1. 前置检查（缺一即停）

- 确认服务器上 Nginx 版本与 Coraza 连接器的安装方式
  （`coraza-proxy` 独立进程或 `ngx_http_coraza_module` 模块，二选一，
  以服务器实际安装为准；不要按本文件反推服务器的安装方式）。
- 确认 OWASP CRS 已放到服务器本地（建议 `/etc/coraza/crs/`），版本 pin 死
  （示例写 4.x，实际以服务器上的版本为准），版本号记入仓库
  （规则版本化：改 CRS 版本 = 改规则，要 Noah 审批）。
- 确认后端在跑（默认 `127.0.0.1:18800`），确认域名证书有效。

## 2. 并入步骤

1. 备份服务器上真实的站点配置文件（`cp 站点.conf 站点.conf.bak.YYYYMMDD`）。
2. 把 `.example` 里 §1（TLS/安全头/请求限制）、§2（限流 zone）、§3
   （Coraza 影子模式）并入站点配置的 `server{}` 块；`server_tokens off`
   放 `http` 块（只设一次）。
3. `location /api/auth/login` 单独挂 `login` 限流 zone；支付回调、管理台
   保存、GitHub webhook 三个关键端点的 location 按 §4 示例补齐代理头。
4. `nginx -t` 校验通过后再 `nginx -s reload`；校验不过立即回滚到 `.bak`。
5. 验证：正常请求 200；故意触发一条 CRS 规则的请求（如登录接口带
   `?q=<script>`）在影子模式下**仍返回正常结果**（只记不拦），同时
   `/var/log/nginx/coraza-audit.log` 里出现该条命中记录。

## 3. 影子期运行（14 天）

- 每天复核 Coraza 审计日志：统计被检请求总数、命中数、误报数；
  关键端点（登录、支付回调、管理台保存、GitHub webhook）的命中单独统计。
- 误报判定口径：命中但属于正常业务请求（经人工确认）即误报；
  误报率 = 误报数 / 被检请求数。
- 影子期结束前不要动 `SecRuleEngine` 的值；任何规则调整（升/降 paranoia、
  关单条规则、换 CRS 版本）都要 Noah 审批并记入仓库。

## 4. 切 enforce 的门槛（三条同时满足，缺一不可）

1. 近 7 天误报率 < 0.1%（按被检请求计）；
2. 关键端点（登录、支付回调、管理台保存、GitHub webhook）近 7 天零误报；
3. 影子期累计被检请求 ≥ 10,000 次。

同时满足后：Noah 审批 → 把 `SecRuleEngine DetectionOnly` 改为 `On` →
`nginx -t` → reload → 盯 1 小时日志，误报抬头立即回滚到 DetectionOnly。

## 5. 回滚

- 任何一步出问题：恢复 `.bak` 配置，`nginx -t && nginx -s reload`。
- 切 enforce 后误报抬头：先回 `DetectionOnly`（不停服务），再复核规则。
