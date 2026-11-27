# 官网交付口径

## 页面入口

- `control.html`：后台、账户、公开目录/许可接口与已购权益的索引页；后台和账户是真实同源入口，API 为只读目录接口。
- `works.html#wall`：Three.js 作品墙；目录来自 `/api/eco/catalog?kind=work`，评价来自 `/api/eco/listings/{id}`，发布评价走 `/api/eco/reviews`。
- `games.html`：官方游戏与玩家市集分开陈列；官方卡是静态维护，玩家列表只读同源目录，不混入官方示例条目。
- 页脚雏菊由 `assets/brand-bloom.js` 在页脚进入视口时逐瓣展开，样式在 `styles.css` 与 `assets/ecosystem/ecosystem.css`。

## 首屏证据边界

`scripts/evidence/final-first-screen-diff.json` 中的 `diffPixelsExcludingBanner=0` 来自同海报、停用主动效的受控 A/B，只能证明版式未位移，**不证明视频播放行为未变**。不得把它描述为逐像素视频播放证据。

## 本次改造不包含的能力

本次静态官网改造不新增支付、订单、发票、兑换核销或预登记提交实现；这些能力存在时由 `server/` 的同源后台提供，页面只读取其真实返回值。市场页的空态不等于已可交易，价格与权益以 `/api/license-tiers` 为准，页面不保存静态价格副本。

## 组织成员边界

成员数按自然人成员数计：≤20 人（含 20）归小型组织；>20 人归企业；不按账号数/席位浮动，也不按并发数。

## 活动横幅的数据来源

单官网（2026-11-14）之后，活动横幅在页面运行时直接读同源 `/api/campaigns?page=…&scope=all`，不再有构建期导出文件，也不再有 `example=false/true` 双态：

- 接口成功：用后台真有的字段（id/title/start/end/scope/visible_pages/note）渲染；后台没有描述、CTA 与折扣，缺字段就不渲染。
- 接口失败：保留页面原有静态公告，不伪造活动，也不显示「示例内容」。
- 本地 `file://` 预览：不探测接口，保留静态公告。

## 单一部署与单一页面源

- `website/` 是唯一页面源；部署包原样携带 `website/`，nginx 直接托管，没有 `static/` 副本。
- GitHub Pages 工作流已删除，不再维护第二条部署面。
- `styles.css` 是唯一样式表；原 `design-system.css` 已合并进 `styles.css` 并删除。
- `index.en.html` 只保留一个跳转入口，防止旧链接 404；英文首页正文已随单官网上线移除。
- `site-config.js`、`campaigns.json`、`license-tiers.json` 现在只服务于 `scripts/` 的解析与一致性门禁，页面不再加载它们。

## 档位文件是只读导出物，禁止手改

`website/license-tiers.json` 不是手写配置：

- **唯一真源**：后台数据库 `license_tiers`（`features` / `feature_keys` / 价格 / 成员边界 / 额度 / 速率 / 模型白名单 / 资产可见性 / 渠道类型 / 密钥上限）。
- **生成**：`python scripts/gen-website-tiers.py --write`；只校验不写：`--check`（与源不一致 exit 1）。
- **权益文案不是第二份**：`included` 直接取后台 `features`，`limits` / `paid_addons` 由 `feature_keys` 的差集派生；中文权益名只维护在生成器的 `KEY_LABELS` 一处。
- **门禁**：`python scripts/check-tier-consistency.py --db server/data/site.db`（已接入 `verify.sh --website`），逐档逐字段比对「真值 / `server/data/license-tiers.json` / `website/license-tiers.json`」，红即阻断。
- **现已知红**：服务端导出物 `server/data/license-tiers.json` 缺 7 项权益字段（额度/速率/并发/模型白名单/资产可见性/渠道类型/密钥上限），责任方为服务端导出脚本（另有人修）。修好前本门禁保持红色，禁止用容差、默认值或删检查让它变绿。
