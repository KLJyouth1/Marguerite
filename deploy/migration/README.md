# 官网迁移手册

两包分别面向 Linux x86-64 glibc 和 Windows x64 NTFS，包含官网、FastAPI、管理台、SQLite、离线 wheels、Astral 的 python-build-standalone 项目官方 CPython 3.11 发行包，以及 Caddy 项目官方标准构建。vendor 中保留上游原包及随附许可。runtime-inventory.json 记录每份原包的版本化来源和 SHA-256。安装依赖可离线，自动 HTTPS 签发和续期需要联网。

## 放置文件

从 `dist/single-domain/` 选择目标平台 ZIP，与可信渠道提供的同目录 SHA256SUMS 比对。管理员解压到全新且仅管理员可写的版本目录。Linux 使用 `/srv/marguerite/releases/<发行标识>`，Windows 使用受保护的 NTFS `site\releases\<发行标识>`。版目录及其父目录必须允许守护账号遍历，静态资源和程序须可读。公网文档根不可指向 site、releases 或 shared。包内 SHA256SUMS 对应解压原始内容，wheel-inventory.json 列出依赖来源及许可位置，官网第三方声明在 website/THIRD_PARTY_NOTICES.md。

在版本目录执行对应的一条命令，将域名和邮箱换成实际值。Linux 需要 systemd、iproute2 和 root，Windows 需要管理员 64 位 PowerShell 5.1、LocalAccounts 模块和系统 tar.exe。默认 existing-proxy 复用已有宝塔/Nginx 的 HTTPS 站点。独占新机将模式改为 standalone 即登记 Caddy。末尾端口供后端回环监听使用，可换为空闲高端口。

### Linux

```sh
sudo sh setup.sh site.example.org owner@example.org existing-proxy 18800
```

### Windows PowerShell

```powershell
.\setup.ps1 -Domain site.example.org -AdminEmail owner@example.org -Mode existing-proxy -Port 18800
```

首次安装在目标机生成随机管理员口令、会话密钥、网关密钥、隐私盐、Ed25519 签名密钥和管理员二次密钥。管理员将 `shared/owner.password` 与 `shared/owner.key` 分别移入独立安全存储。已有 shared 仅用于 configure，中断时封存现场后核对，避免覆盖旧库。填写 shared/.env 的真实 SMTP 参数，由管理员邮箱注册验证。支付需另配商户凭据。

## 同源域名

将域名的 A 记录及已配置的 AAAA 记录指向代理主机，将公网 TCP 80/443 转发至 Caddy，允许出站 HTTPS。prepare 只在文件缺失时生成本版 Caddyfile 和 proxy.location.conf。Caddy 使用该域名自动申请和续期证书，网页、API 与管理台共用同一 HTTPS 源，应用仅监听 127.0.0.1:18800。

安装器只登记下次启动的守护。Linux 应用使用专用无登录账户，Caddy 使用 systemd 动态账户和 `/var/lib/marguerite-https` 保存证书。Windows 使用本机普通账户 MrgSiteApp 和独立的 MrgSiteTLS，以 Limited 权限执行开机任务。域策略需允许任务账户批处理登录，Caddy 证书保存在该账户配置文件中。

安装时读取 TCP 监听表。端口、同名守护或当前版本指针冲突时，请保留原服务并选择其他端口或按升级流程切换。监听表是瞬时状态，实际启用前请再次确认。已有宝塔选择 existing-proxy，由站主将生成的 proxy.location.conf 合并进该域名的现有 HTTPS 配置。

已有宝塔时，由站点所有者从宝塔官方渠道自行安装、授权并管理面板和插件。迁移包只提供站点代理片段。用面板为已有站点配置域名和证书，先备份现有规则，再在 HTTPS server 内人工合并 proxy.location.conf，保留自定义规则。在这一模式只启用应用守护，Windows 注册时加 `-BackendOnly`，Linux 只安装和启动 site-app.service。80/443 由面板原代理持有。

## 从旧宝塔迁入

先暂停写入并停止旧站全部写进程。在私有通道传输完整 `.env`、`data/`（含 SQLite 及同名 WAL、SHM 文件、原管理员密钥）、`uploads/`、自定义外部存储和证书。在目标机创建与版本目录同级布局 `site/shared/` 并恢复这些文件。Linux 只授权专用账户，目录 0700、机密文件 0600。Windows 先移除继承并仅向服务账户和 SYSTEM 授权，再写入机密。目标路径上的 DATABASE_URL 设为 `sqlite:///` 拼接 `shared/data/site.db` 的绝对路径（Windows 盘符使用正斜杠）。

逐项重定位 UPLOAD_DIR、MARKET_UPLOAD_DIR、CAMPAIGNS_JSON_FILE、LICENSE_TIERS_JSON_FILE 和商户证书路径到新机的绝对路径。自定义 pages.json 放回版本目录 config/。保留原口令哈希、管理员二次密钥、签名密钥、隐私盐与会话密钥。SITE_BASE_URL 设为实际 HTTPS 源，MARGUERITE_ENV 设为 production，MT_MAIL_MODE 设为 smtp，COOKIE_SECURE 设为 true。检查 ADMIN_EMAIL 与管理账户一致。用本版本虚拟环境执行 `python prepare.py configure 你的域名`，再配置代理。跨机迁入后核对 DNS 与支付平台登记的回调域名。

## 升级与回滚

1. 在新版本目录解压并执行该平台的 install 脚本。保留旧版本、旧虚拟环境和旧代理配置。
2. 暂停对外写入，停止旧应用及后台任务。将整个 shared 和站外自定义存储做同一时点的冷备份，保留 ACL。Linux 可用 `cp -a shared snapshots/<唯一标识>`（预先创建私有 snapshots），Windows 可用 `robocopy shared snapshots\<唯一标识> /E /COPYALL`（返回码 8 及以上表示失败）。备份目录须为空并位于站点根之外的受控目录，示例 snapshots 可替换成绝对路径。
3. 新版本执行 configure，切换服务管理器程序、工作目录和代理配置。以后由运维显式启动，新版后端首次加载会迁移数据库。保留维护窗口直至决定接收写入。
4. 回滚时停止新版进程，把当前 shared 改名封存，完整恢复升级前快照和旧 ACL，切回旧版本的程序、工作目录、域名代理与证书。不要让旧程序直接打开已经迁移的新库。若新版已接受写入，先保存新增订单、许可和上传记录并制定对账方案，恢复快照会回到备份时点。
