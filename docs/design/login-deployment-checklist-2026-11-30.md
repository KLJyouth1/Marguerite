# login.html 部署收录确认清单（检查方法文档，不改代码）

> 分支：`muse-bridge`，核查时分支头 `b6b06c4e`（McpCatalog 接线，2026-11-30）
> 核查方式：只读。GitHub 连接器 `get_file_contents` 直读原文，未克隆、未推送、未改仓库。
> 本文件只写“在完整检出 / 部署环境下如何确认”，本身不是部署操作；所有命令都在 Noah 的完整检出或部署机上跑，VM 上不跑、不验证。 <!-- WALL-CLAIM-OK: 设计稿内部的范围表述，非实现覆盖率结论；实现完成度以 verify.sh 门禁实测为准 -->
> 红线：首页不放账户入口（`website/index.html:78` 注释）；登录页不新造登录接口、不假登录。

## 1. 结论先行

| 项 | 结论（以分支原文为准） |
|---|---|
| `website/login.html` 在分支上存在 | 是。292 行，SHA `c4f82bcd6fd56b0628150b7dc4a9ffeda38ec65529a5f5b7d025369d6dccff3f`（头 `e6b8157d` 实测；写稿时 `b6b06c4e` 的 SHA 为 `cf8852f07f12959da137cefea5ebf8a53641e18b`，文件此后有改动，行数未变） |
| 与 `account.html` 入口一致 | 是。见 §3：两边都指向 `/account/?mode=login` / `register`，登录态都只由 `GET /api/v1/auth/session` 判定 |
| 已确认被静态托管收录、可访问 | **未确认**。这是部署层面的事，只读核查看不到部署结果，必须按 §4 在部署环境逐项跑 |
| 站内可达性 | **已有两处入口**：`account.html:60`“先去登录”+ 首页页脚“站内”栏 `index.html:477`“登录 / 注册”（A4，`bd1826e3`）。主导航仍无入口（`index.html:78` 注释，约束）；见 §5。 |

## 2. login.html 自身是什么（确认时别把它当成别的页）

- 性质：**视觉稿 + 真实入口**，不是独立登录实现。官网此前没有独立登录页，登录/注册是页头挂件（`website/site-auth.js` 渲染）。
- 两个表单（`login.html:115` 登录、`login.html:134` 注册）都是 `action="/account/" method="get"`，带 `mode=login / register` 隐藏字段；提交后进入现有账户入口，登录态由 `GET /api/v1/auth/session` 判定。本页不保存密码、不做假登录、没有写死账号（`login.html:164` 表单注记原文如此）。
- 自包含程度高：CSS 全内嵌，不依赖 `styles.css` / `main.js`；页脚雏菊是 `assets/brand-bloom.js` 全文原样内嵌（`login.html:245` 起）；**不加载 `site-auth.js`**。因此静态托管检查时，它即使脱离整站也能单独渲染——但这不等于“已收录”，收录看的是部署包里有没有它、URL 通不通。
- 页头有“← 返回首页”回链 `index.html`；页内“忘记密码”指向 `/account/?mode=login`（`login.html:131`）。

## 3. 与 account.html 入口一致性（原文对照表）

| 检查点 | `login.html` 原文 | 对照方原文 | 一致？ |
|---|---|---|---|
| 登录入口 | 表单 `action="/account/"` + `mode=login`（`:115`）；注记 `/account/?mode=login`（`:164`） | `site-auth.js:26` `GUEST` 第一项 `{ href: '/account/?mode=login' }` | 是 |
| 注册入口 | 表单 `action="/account/"` + `mode=register`（`:134`）；注记 `/account/?mode=register`（`:164`） | `site-auth.js:27` `{ href: '/account/?mode=register' }` | 是 |
| 会话判定 | “登录态由 `GET /api/v1/auth/session` 判定”（`:164`、`:228`） | `site-auth.js:101` `SESSION_ENDPOINT = '/api/v1/auth/session'`；未登录也返回 200 + `{ authenticated:false, user:null }` | 是 |
| 反向链接 | `account.html:60` “先去登录”→ `login.html` | `account.html:60` 原文：“未登录时接口返回 401，本页显示登录引导而不是错误堆栈；`<a href="login.html">先去登录</a>`” | 是（全站唯一一处） |
| 首页入口 | 页脚有，主导航无。`index.html:477` 页脚“登录 / 注册”静态链接（A4，`bd1826e3`）；主导航仍无 | `site-auth.js` 头注释：“首页不放账户入口，也不引用本脚本”；`index.html:78` 注释已改为“首页主导航不放账户入口（登录 / 注册 / 个人中心不进主导航）。账户仍可到达：页脚「站内」栏的一条静态链接（login.html）” | 是（主导航没有是约束；页脚有是 A4 落地） |

## 4. 部署收录确认清单（在完整检出 / 部署机上跑）

### 4.1 分支与部署包层面

| # | 步骤 | 预期结果 | 不通过时说明什么 |
|---|---|---|---|
| 1 | 完整检出 `muse-bridge`，确认 `website/login.html` 存在 | 文件在，行数 292，内容与上表 SHA 一致 | 分支不对、检出不完整、或文件被误删 |
| 2 | 确认部署包原样携带 `website/` | 部署包里有 `website/login.html`，与检出逐字节一致 | 部署脚本漏文件、用了旧包、或有第二份页面源。口径来源：`website/README.md`——“`website/` 是唯一页面源；部署包原样携带 `website/`，nginx 直接托管，没有 `static/` 副本；GitHub Pages 工作流已删除” |
| 3 | 确认没有第二份 `login.html`（如 `static/` 副本、旧构建产物） | 全部署包只此一份 | 有副本会出现“改了一处、线上还是旧的”的幽灵问题，先删副本再谈收录 |

### 4.2 HTTP 可访问性（部署机 / 预发布环境）

| # | 步骤 | 预期结果 |
|---|---|---|
| 4 | `curl -sI https://<官网域名>/login.html` | `200`，`Content-Type: text/html`，无 301/302 跳到别处（尤其不得跳回首页或 `/account/`） |
| 5 | `curl -s https://<官网域名>/login.html \| head` | 首行 `<!DOCTYPE html>`，含 `<title>登录 / 注册 — Marguerite</title>` |
| 6 | 同上，检查表单 | 含 `action="/account/"` 与 `mode=login` / `mode=register` 两个表单；含“本页不保存密码、不做假登录”注记 |
| 7 | `curl -sI https://<官网域名>/account.html` | `200`；其正文含 `href="login.html"`（§3 的反向链接在部署后仍在） |
| 8 | 访客态打开 `/account/?mode=login` 与 `/account/?mode=register` | 正常到达账户入口（不 404）；未登录时 `account.html` 显示登录引导、不显示错误堆栈 |
| 9 | `curl -s https://<官网域名>/api/v1/auth/session`（访客） | 200 + 访客态（`site-auth.js` 口径：未登录也返回 200 + `{ authenticated:false, user:null }`）；后端不可达时页面不谎报登录态 |

### 4.3 站内链接与门禁

| # | 步骤 | 预期结果 |
|---|---|---|
| 10 | 在完整检出上跑官网链接检查（`scripts/verify.sh --website`，见 Windows 清单） | 全站链接无坏链；`login.html` 不在坏链表里，也不产生“目标越过 website 根目录”的违规（注：`site-auth.js` 头注释写明官网内部链接门禁只校 HTML 文件，静态写 `/account/` 绝对链接会违规——`login.html` 的表单 `action="/account/"` 是表单提交目标，不是静态超链接，核查时按门禁原文区分，不要误判） |
| 11 | 本地静态服务器预览（`python -m http.server` 之类，在 `website/` 目录起） | `http://localhost:8000/login.html` 渲染正常；登录/注册双面板切换、密码可见切换、表单校验提示正常；提交跳到 `/account/?mode=…`（本地无后端时会 404/失败——这是预期的，**不要**因此判定登录页坏了；后端行为看 §4.2 第 9 步） |
| 12 | 页脚雏菊 | 滚动到页脚，雏菊逐瓣绽放；减少动效时静态显示。花本身不得改（`styles.css:2071-2101` 口径） |

## 5. 缺什么：目前仍未收录 / 未打通的点（写清，不补）

1. **部署收录本身未验证**（最大缺口）。只读核查只能证明文件在分支上，不能证明部署包带了它、线上能打开。必须跑 §4.2，拿到 200 才算收录。
2. **站内入口已补齐**：除 `account.html:60`“先去登录”外，首页页脚“站内”栏已加“登录 / 注册”静态链接（`index.html:477`，A4，`bd1826e3`）。按 GAP-AUDIT A4，收录做法二选一，实际选了页脚方案（`site-auth.js` 账户菜单方案未用）。首页主导航绝不能加（仍是约束）。
3. **无 sitemap/robots 层面的收录确认**：本次只读核查未确认官网是否有 sitemap、是否列入 `login.html`。§4 未把它列为必过项——登录页是否进 sitemap 由 Noah 定（登录页进搜索引擎收录本身有利有弊）；若决定进，部署后补查 sitemap 含该 URL。
4. **本地静态预览未做**：需完整检出 + 视频/接口环境，VM 上未跑（见 TEST-REPORT.md 未验证项）。

## 6. 不做的事（红线重申）

- 不把 `login.html` 的内嵌 JS/CSS 当成对 `site-auth.js` / `styles.css` 的替换；推送时只合入视觉改动部分，受保护代码以仓库原文件为准。
- 不新造登录接口、不写死账号、不做假登录；不碰 `index.html:78` 的首页无账户入口注释。
- 不凭空造黑色小屋：`login.html` 页脚只有雏菊，没有小屋，这是对的——小屋只存在于品牌片画面里（`website/assets/video/clip-promo-bg.mp4` 约 11–23 秒“山顶加冕”段，对应原片 78–90 秒，`website/main.js:805-806` 注释印证；2026-11-29 18:44 第二轮追查已定位），页脚从来没有小屋。视频本身绝不能动。
