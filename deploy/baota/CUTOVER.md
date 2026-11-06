# 官网不断站切换预案

> 当前事实基线：GitHub Pages 正在发布主仓库 `master` 根目录的 `website/`，项目页为 `https://kljyouth1.github.io/Marguerite/`；Pages 未绑定自定义域名，目标域名当前未解析。本预案不改变这些事实，只给出切换顺序。
>
> **迁移完成前，Pages 是唯一在线的官网。** GitHub Pages 只承载静态页；后台、授权接口、SMTP 与微信支付预留必须运行在服务器。部署包的 `static/` 由服务器 nginx 直接托管，不依赖 Pages；`app/` 与 `db/` 提供后端和 SQLite 数据层。迁移验证完成后才可以停用 Pages。

## 0. 两条路径共同前置条件

- 先读 `DEPLOY.md` 第 0 节。大陆服务器必须先完成 ICP 备案；备案未完成时只能做本机、内网、IP 或临时子域验收，不能宣称目标域名已可对公网提供网站。
- 全程保留 Pages 为 public，直到路径 A 的公网验证全部通过。**路径 B 期间不要转 private，否则现有官网会 404。**
- 以下 `<目标域名>` 始终取服务器 `.env` 的 `SITE_BASE_URL`，不要另写第二份域名配置。
- 在部署目录解析后续命令使用的域名：

```bash
cd /www/wwwroot/marguerite-site
DOMAIN="$(.venv/bin/python -c 'from app.config import Settings; from urllib.parse import urlsplit; print(urlsplit(Settings().site_base_url).hostname)')"
printf 'target=%s\n' "$DOMAIN"
```

## 路径 A（推荐）：域名就绪后切换，全程不断站

### A1. 配 DNS，Pages 保持在线

在域名服务商处为目标子域添加以下**一种**记录：

| 记录 | 主机记录 | 记录值形态 | 用途 |
|---|---|---|---|
| A | 目标子域前缀（例如 `www` 就填 `www`） | `<服务器公网 IPv4>` | 直接指向部署服务器 |
| CNAME | 目标子域前缀 | `<服务器或上游主机名>` | 指向已有主机名；不要同时保留冲突的 A 记录 |

不要编造或照抄示例 IP。保存后验证真实解析：

```bash
dig +short A "$DOMAIN"
dig +short CNAME "$DOMAIN"
```

Windows 可用 `Resolve-DnsName "$DOMAIN"`。结果必须指向本次服务器或预期 CNAME；未生效就停在原处，Pages 继续服务，不进入 HTTPS 与切换步骤。

### A2. 部署服务器三件套

```bash
cd /www/wwwroot/marguerite-site
sha256sum -c SHA256SUMS
bash install.sh
bash start.sh
bash smoke.sh
```

通过标准：`SHA256SUMS` 全部 OK，`SMOKE_SUMMARY pass=7 fail=0 total=7`，退出码均为 0。nginx 直接托管 `static/`，同一站点的 `/api/` 与 `/admin/` 反代到 FastAPI，SQLite 初始化在 `data/site.db`。

### A3. 签发 HTTPS 并做公网验证

DNS 已指向服务器后，在宝塔站点「SSL」使用 Let's Encrypt 签发目标域名证书，或上传已有有效证书，然后强制 HTTPS。证书签发前不要停 Pages。

```bash
curl -fsS "https://${DOMAIN}/api/health"
curl -fsSI "https://${DOMAIN}/index.html"
curl -fsSI "https://${DOMAIN}/admin/"
curl -fsSL "https://kljyouth1.github.io/Marguerite/index.html" -o /tmp/pages-index.html
sha256sum static/index.html /tmp/pages-index.html
```

通过标准：健康接口含 `"status":"ok"` 与 `"db":"ok"`；静态页与后台均为有效 HTTPS；两个 `index.html` 的 SHA256 相同；`bash smoke.sh` 仍为 7/7。

### A4. 完成切换与回滚

只有 A1–A3 全部通过，才可在仓库 Pages 设置中停用 Pages 或转 private。迁移完成后，Pages 可以停用，官网静态页、后台与数据层均由服务器承担。

**回滚到 Pages：**立即把 Pages 恢复为 public/重新启用；在 DNS 把目标子域改为 `CNAME → kljyouth1.github.io.`，并在 Pages 设置中恢复该自定义域名与 HTTPS。验证 `curl -fsSI "https://${DOMAIN}/index.html"` 后，再停止服务器站点。若暂时不配置 Pages 自定义域名，则移除目标子域记录并公告退回 `https://kljyouth1.github.io/Marguerite/`，不要让目标域名悬空。

## 路径 B：域名未就绪，Pages 继续顶着

### B1. 不动现有官网，只准备服务器

**此时不要转 private，否则 `https://kljyouth1.github.io/Marguerite/` 会 404。** Pages 继续是唯一在线官网，服务器只做预验收。

有两种预验收方式：

1. **直接 IP（仅 HTTP 功能验证）**：无需 DNS 记录。使用安全组/防火墙仅开放必要来源，执行 `bash install.sh && bash start.sh && bash smoke.sh`。裸 IP 不申请目标域名证书，不做正式 HTTPS 切换。
2. **临时子域（可验证 HTTPS）**：添加 `A：临时子域前缀 → <服务器公网 IPv4>`，或 `CNAME：临时子域前缀 → <服务器或上游主机名>`。解析生效后，在宝塔为**临时子域**签发 Let's Encrypt 证书。临时子域只用于测试，不替换 `.env` 里的正式目标域名权威值；nginx 可另建临时 server 块。

### B2. 验证命令

直接 IP：

```bash
cd /www/wwwroot/marguerite-site
bash smoke.sh
curl -fsS -H "Host: ${DOMAIN}" "http://<服务器公网 IPv4>/api/health"
curl -fsSI -H "Host: ${DOMAIN}" "http://<服务器公网 IPv4>/index.html"
```

临时子域：

```bash
dig +short A <临时子域>
curl -fsS "https://<临时子域>/api/health"
curl -fsSI "https://<临时子域>/index.html"
```

通过只表示服务器预验收完成，**不表示目标域名已经上线**。目标域名未解析、备案未完成或正式 HTTPS 未验证时，验收必须停在「服务器预验收通过，未切换」。

### B3. 回滚一步

删除临时子域 DNS 记录或在宝塔停用临时站点；直接 IP 验证则停止临时 Python 项目/关闭临时防火墙放行。Pages 从始至终未改，仍是在线官网，无需恢复操作。之后按路径 A 从 DNS 检查继续。
