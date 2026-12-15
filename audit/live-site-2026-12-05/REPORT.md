# 线上官网只读巡检（2026-12-05）

> 方法：Playwright headless，1440×1000 与 390×844，11 个公开页面，22 张全页截图（`audit/live-site-2026-12-05/shots/`；`D:\temp` 会被 `MargueriteDiskHygiene` 计划任务清掉，故落仓库）。未登录、未提交、未写站点。

## 0. 结论

1. **无横向溢出、无 JS 报错**：22 页全部 `overflowX=false`，`pageerror=0`。
2. **首页信息密度低**：整页约 4,381px（1440 宽），六个 section 的中文字符数约 128 / 73 / 199 / 73 / 55 / 204；标题与短句多，缺少「给谁用、怎么开始、凭什么信」的展开。用户「该多的地方不多」的判断成立。
3. **微字号过低（已修）**：导航序号 8.5px、移动端英文 8px、移动端副注 10px、两处 9px（`website/assets/nav/nav.css`）→ 统一 11px / 11.5px；线上控制台三套 CSS 同步抬到 ≥11px（见 §3）。`check-design-authority.py` PASS。
4. **账户控制台导航 01 / 03 / 04 不是缺陷**：`server/app/admin_static/console-nav.js:63-64` 对普通账户锁定「02 运营」目录（需管理员口令 + 168 位密钥两因子），所以可见编号跳号。属设计选择；若要视觉连续可重排编号，但不该按 bug 处理。
5. **MCP 页与生产状态不一致风险**：`/mcp.html` 宣传「官方接口」，但 2026-12-05 探测 `/mcp`、`/api/v1/mcp`、`/mcp/v1`、`/official-mcp` 全 404；页面有「可用工具以申请页为准」的兜底，仍可能被读成已上线。官方 MCP 上线前应加「内测/候补」状态或从导航隐藏。
6. **申请页标题线上陈旧**：`https://marguerite.gxggm.com/mcp-apply.html` 返回 `<title>登录 / 注册 — Marguerite</title>`，仓库 `website/mcp-apply.html` 正确标题为「申请官方 MCP · Marguerite」→ 生产是旧部署，需要重新部署。
7. **MCP 页面入口不可发现**：`mcp.html` 未被任何导航或页面链接（仅 `mcp-apply.html` 反向链回），属孤岛页。
8. **首页标题孤儿换行（已修并复核）**：1440 宽 `text-wrap:balance` 后为两行 7/7 字：「三个数字，都能」/「在仓库里数出来」，无单字尾行。
9. **账户未登录态是登录门**：`/account/` 未登录只显示登录/创建账户表单（无侧栏），登录后才是带侧栏的个人中心；截图评审需区分登录前后。

## 1. 逐页读数（摘要）

| 页面 | 1440 | 390 | <12px 可见文本 | 备注 |
|---|---|---|---|---|
| `/` | 200，无溢出 | 200，无溢出 | 20（截断到 20） | 6 段，正文极稀 |
| `/download.html` | 200 | 200 | 20 | 下载入口已指向 `/downloads/latest/*` |
| `/login.html?mode=register` | 200 | 200 | 0 | 个人/组织切换已存在，组织字段默认 hidden |
| `/account/` | 200 | 200 | 20 | 未登录=登录门 |
| `/mcp.html` | 200 | 200 | 6 | scope 标签 11px；孤岛页 |
| `/mcp-apply.html` | 200 | 200 | 0 | 线上 title 陈旧 |
| `/license.html` | 200 | 200 | 20 | |
| `/docs.html` | 200 | 200 | 20 | |
| `/ecosystem.html` | 200 | 200 | 20 | |
| `/market.html` | 200 | 200 | 8 | 跳转到生态市场 |
| `/pro.html` | 200 | 200 | 20 | |

## 2. 建议（按性价比）

1. 首页补三块真实信息（不新增未验证宣称）：谁适合用（角色卡）、三步开始（下载→配置模型→首个任务）、可验证证据（README 已有计数/门禁事实，带出处）；同时压缩装饰段高度，目标页面高度降 15–25%。
2. `mcp.html` 在官方 MCP 真正上线前：加「候补/内测」状态徽标；上线后改为「可用」；并接入导航或首页入口，避免孤岛。
3. 重新部署 `mcp-apply.html` 与 `mcp-claim.html`，复核标题与 HTTP 200。
4. 任何站点改动后跑 `node scripts/capture-website-evidence.cjs` 刷新 `docs/design/assets/website/*`；正式证据需设置 `EVIDENCE_API_BASE` 指向真实后台。

## 3. 本轮已实施（含真实读数）

| 改动 | 位置 | 验证 |
|---|---|---|
| 导航微字号 8/8.5/9/10px → 11/11.5px | `website/assets/nav/nav.css` | 本地计算样式 11px；`small<11` 归零 |
| 标题 `text-wrap:balance` | `website/styles.css:220` | 两行 7/7 字，无孤儿行 |
| 控制台导航字号 15 处 7.5–10.5px → 11px | `server/app/admin_static/console-nav.css` | `small<11=0`；CSS 解析 113 rules |
| 账户中心字号 3 处 10px → 11px | `server/app/account_static/account.css` | `small<11=0`；CSS 解析 369 rules（账户侧栏 202 行是 2026-12-04 既有工作，不是本轮） |
| 运营后台字号 23 处 9–10.5px → 11px | `server/app/admin_static/admin.css` | `small<11=0`；CSS 解析 344 rules |
| 证据刷新 | `docs/design/assets/website/*` | 见 §4 |

CSS 解析复核：5 张表全部加载成功（1070 / 102 / 113 / 369 / 344 条规则），0 console error。

### 证据捕获的 9 个 FAIL 说明

`node scripts/capture-website-evidence.cjs` 无后台时 EXIT 1：5 个视口的 `consoleErrors=1`（`/api/health` 404）、离线探针、生态/资产/产品页与 7 个产品态探针失败。这是静态预览的**诚实 404**（工具注释明确：未设 `EVIDENCE_API_BASE` 就返回 404 并写入证据），且此前日志已是同样的 9 个失败 —— 非本轮引入。正式取证应设置 `EVIDENCE_API_BASE` 指向真实后台后重跑。

## 4. 门禁真实退出码（2026-12-05）

| 命令 | 退出码 |
|---|---|
| `python scripts/check-website-authority.py --require-evidence --self-test` | 0（本次最终复跑） |
| `python scripts/check-website-links.py` | 0（667 内链 / 0 broken） |
| `python scripts/check-website-prices.py` | 0（0 硬编码价格） |
| `python scripts/check-pricing-config.py` | 0 |
| `python scripts/check-tier-consistency.py` | 0 |
| `python scripts/check-design-authority.py` | 0（14 pass / 0 regression） |
| `git diff --check`（全部改动 CSS） | 0 |
| `node scripts/capture-website-evidence.cjs` | 1（静态预览 9 项，见上） |

`check-website-platform-sync` 暂缓：platform 包正在并行改造，完成后同步再跑。

## 5. 未做 / 边界

- 未登录后台/账户内部页，未执行任何写操作；管理端设计另行评审。
- 未改首页信息架构（建议见 §2.1，需内容决策）。
- 控制台三套 CSS 的提字号需部署后做一次真实浏览器截图复核（本地只做了 CSS 解析与声明扫描）。
- 截图评审基于 2026-12-05 线上版本；若当日稍后有部署，需重截。
