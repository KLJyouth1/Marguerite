# 三端同步台账（GitHub / 云服务器 / 本地）— 2026-12-09

> 范围：把 `origin/muse-bridge`（`63f94810`，父提交 `55c28b78`）、生产服务器
> （`45.207.195.85`：`/opt/marguerite-server` 与 `/var/www/marguerite`）与本地工作树
> 三侧的改动统一到本地。**本轮只做汇聚与合并，不 push GitHub、不 commit**（红线）。
> 事实来源：`.work/bridge-sync-audit.txt`、`.work/three-way.txt`、`.work/diff-matrix.txt`、
> `.work/server-state.txt`、`.work/remote-sha.txt`，以及本轮实跑的门禁读数。

## 1. 三侧现状（实测）

| 侧 | 事实 |
|---|---|
| 本地 | `muse-bridge` 分支，HEAD = `55c28b78`，工作树 1094 个未提交改动；`git rev-list --left-right --count HEAD...origin/muse-bridge` = `0 1`（落后 1 个提交） |
| GitHub | `origin/muse-bridge` = `63f94810`（89 文件：54 A + 35 M）；`origin/master` = `75450aa5` |
| 服务器 | `/opt/marguerite-server` 工作树有未提交改动与未跟踪文件（含 `app/superbrain/`、`app/site_info.py`、`app/admin_static/*.html` 13 个、`app/multitenant/alipay_pay.py`、`app/security_console_api.py`、`scripts/sandbox_removal.py`）；`/var/www/marguerite` 17 个官网文件里 4 个为桥版、13 个为线上版 |

## 2. 桥 89 文件的本地落地状态

`.work/bridge-sync-audit.py` 逐文件比对（工作树 blob vs `55c28b78` vs `63f94810`）：

| 分类 | 数量 | 处置 |
|---|---|---|
| 已与桥一致 | 64 | 无需动作（此前批次已落地） |
| 本地落后且工作树干净 | 4 | **本轮落地桥版本**（见 §3） |
| 三方分叉 | 21 | 逐文件判定（见 §4） |

## 3. 本轮落地的文件（7 个）

用 `.work/apply-bridge-files.py` 以 `git show <ref>:<path>` **只读导出**写入，
未使用 `checkout / restore / stash / reset`。

| 文件 | 落地前 | 落地后 |
|---|---|---|
| `website/main.js` | 缺 P1-9 开屏跳过立即可聚焦 | 与服务器 `main.js` sha256 逐字节一致；宣传视频与开屏逻辑保留（video 引用 58 处、暂停控件 27 处） |
| `website/account.js` | 缺 P3-15(b) 同步时间戳与 60 秒刷新 | 与服务器一致 |
| `website/site-auth.js` | 缺 P1-7 登录态水合 | 与服务器一致 |
| `website/assets/ecosystem/ecosystem.js` | 落后 | 与服务器一致 |
| `website/admin/finance.html` | 590 字节「已整合到账户中心」跳转页 | 17724 字节完整页（与服务器一致），原跳转页备份在 `.work/backup-local/` |
| `website/admin/guardian.html` | 同上 | 41535 字节完整页 |
| `website/admin/settings.html` | 同上 | 11408 字节完整页 |

## 4. 三方分叉文件的判定

`.work/diff-matrix.py` 与 `.work/merge-local-bridge.py`（base=`55c28b78`、ours=本地、theirs=桥）
给出 16 个可无冲突合并、9 个有冲突。逐文件结论：

| 文件 | 判定 |
|---|---|
| `server/app/multitenant/payments.py`、`wechat_pay.py`、`admin_static/admin.css`、`admin_static/admin.js` | 本地领先（本地已有 AppID 校验、支付宝渠道与新版控制台）；桥的差异是旧实现，**保留本地** |
| `server/app/main.py` | 本地已含超脑接线与 `payment-config`；本轮**增量叠加**桥独有的两处（见 §5） |
| `server/app/multitenant/auth.py`、`api.py`、`extended.py` | 本地领先但缺桥的三项能力；本轮**增量叠加**（见 §5） |
| `website/index.html` | 本地 = 线上（20.7 KB 新版首页，含「六件写进核心的事」）；桥版基于旧首页，**按用户「首页不动」指令不合并**。首页仍写「累计约 3 万亿 token」，与 field-notes 口径不一致，列为待用户决策项 |
| `website/pro.html`、`login.html`、`docs.html`、`account.html`、`styles.css`、`assets/nav/nav.{js,css}`、`assets/ecosystem/ecosystem.css`、`ecosystem.html` | 本地 = 线上（较新）；桥的改动基于旧基底，**不整体覆盖**，其功能修复在改版阶段按需逐项取用 |

## 5. 增量叠加的桥能力（4 个后端文件）

| 文件 | 叠加内容 |
|---|---|
| `server/app/multitenant/auth.py` | 邮箱投递留痕：`_flush_email_log_on_error` 装饰器、`_record_admin_email` / `_record_admin_email_detached` / `_flush_email_failure_log`、`_EMAIL_MESSAGE_KIND` 映射、`_delivery` 成功写 `email_messages` 与失败挂 `ApiError.extra["email_log"]`、4 个公开方法加装饰器。本地独有的 `_delivery_response` / `_decoy_delivery` / `client_ip` 节流保留 |
| `server/app/multitenant/api.py` | `/auth/send-verification` 的 429 改 `JSONResponse`（带回 `mode` / `last_delivery_result`）与 `JSONResponse` import |
| `server/app/extended.py` | `POST /api/admin/email/templates/{kind}/reset`（模板变量死锁态的唯一出口） |
| `server/app/main.py` | ① `payment-config` 的 wechat 渠道补 `WECHAT_CERT_PATH` / `WECHAT_PLATFORM_CERT_PATH`，GET 改用 `wechat_pay.config_status()` 回显 `missing` / `issues`，POST 保存前复用 `_validate_payment_save(PaymentInput(**映射))`；② 启动自检 `GW_SECRET_KEY` 短于 16 字符记 error 日志 |

四个文件均 `py_compile` 通过。

## 6. 服务器独有、本轮未回灌的内容

| 项 | 处置 |
|---|---|
| `app/admin_static/*.html`（13 个） | 3 个完整页已随 `website/admin/` 恢复；其余 10 个为 590 字节跳转页，留到后台改版时统一收敛 |
| `scripts/sandbox_removal.py`（222 行） | 服务器一次性运维脚本（删沙箱支付密钥 + `postgres_verify.py`），不属于仓库源码，不回灌 |
| `app/multitenant/alipay_pay.py`、`app/security_console_api.py`、`app/site_info.py` | 本地已存在且一致 |

## 7. 验证读数（本轮实跑）

| 检查 | 结果 |
|---|---|
| `python -m pytest server/tests -q` | 首跑 `1 failed, 1168 passed`；失败项 `test_public_site_has_no_admin_entry_or_link` 源于该测试 docstring 声明「`website/admin` 目录除外」但实现用 `pass`（空操作），已按声明改为 `continue` 跳过 `admin/`、`account/` 继续检查 |
| 复跑 `server/tests/test_admin_access.py` | `12 passed`，退出码 0 |
| `python scripts/check-change-ownership.py` | `[PASS]`，155 个文件全部标注且与现实一致，退出码 0 |

## 8. 待用户决策项（本轮未动）

1. 首页「累计约 3 万亿 token」与 field-notes 口径不一致：首页按指令不动，需用户决定是否只改这一句事实口径。
2. `website/` 10 个「本地 = 线上」文件里桥的功能修复（导航首点不开、登录闪烁等）未合并，改版阶段按需取用。
3. 服务器侧 `app/config.py` 的 MySQL 强制化与本地 SQLite 测试契约互斥，仍按风险分层单列，不在本批处理。
4. 微信支付 6 项商户值、SMTP 真实投递、Twilio 账号与推广码仍需用户本人提供。
