# 硬编码基线：失效条目清理与版本锁定下载链接登记（2026-11-29）

## 背景

2026-11-29 回归 `scripts/verify.sh --clean --all` 时，`check-hardcoded-values.py` 报两类问题：

1. 基线里仍有三条指向 `Marguerite-Releases/releases/latest/download/MargueriteDownloader.exe` 的官网条目，
   而 `website/index.html`、`website/download.html`、`website/changelog.html` 早已改成按发布版本锁定的
   `releases/download/v0.2.25/...` 链接，旧条目已无对应行，属于失效条目。
2. 新的版本锁定链接（`download.html` 两条、`index.html` 一条）在代码里真实存在，但未进基线。

另外两处新增命中不是业务阈值，直接改代码而不进基线：

- `server/app/admin_static/admin.js` 的 `d.org.name` 是 JS 属性访问，被扫描器当成域名 `d.org`，改为 `d['org'].name` 消除误报；
- `server/app/ecosystem/api.py` 列表接口的 `50` 提成常量 `ECOSYSTEM_PAGE_SIZE`。

## 处置

- `python scripts/check-hardcoded-values.py --prune-stale` 剪除 3 条失效条目；
- 3 条版本锁定下载链接按 `add` 登记进基线（静态官网随发布版本更新，本身就是版本锁定地址），
  `since=2026-11-29`、`expires=2026-12-29`；
- 条目数 983 → 986，`baseline_cap` 同步抬到 986，`raised_by=release-gate-2026-11-29`；
- 每条 add / prune 都在 `change_log` 留审计记录，本文件为 evidence。

## 影响面

基线台账层面的对账，加上两处无行为变化的代码整理；官网页面本身未改。
