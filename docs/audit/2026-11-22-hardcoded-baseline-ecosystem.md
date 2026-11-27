# 2026-11-22 硬编码基线登记（生态域 / 动效 / 回环判定）

## 结论

- 本次门禁新增命中 51 条，按 `(file, line_pattern)` 去重后为 45 条。
- 失效基线 5 条：4 条是工作树内新增后又被删除（连同 add 记录撤销），1 条进入 HEAD 的条目按 prune 释放。
- 基线条目 955 → 995，`baseline_cap` 同步为 995；到期日 2026-12-22。
- 逐条复核结论：全部是协议边界、业务反作弊阈值、视觉动效节奏或本机地址判定；没有把可部署端点/密钥/支付账号写成默认值。

## 新增条目（逐条）

| 文件 | 行 | 类型 | 字面量 | 审计结论 |
| --- | ---: | --- | --- | --- |
| `core/src/assistant/proactive.rs` | 925 | magic | `1` | 自然日推进的 1 天常量；时间单位换算，不是可配置阈值。 |
| `server/app/account_static/account.js` | 1114 | magic | `0` | 账号页空态表格索引的零值基线；数组/切片起点，不是可配置项。 |
| `server/app/admin_static/admin.js` | 526 | url | `https://upstream.example/v1` | 管理台“上游地址”输入框的示例占位，不参与任何真实请求。 |
| `server/app/admin_static/console-nav.js` | 317 | magic | `70` | 按 2026-11-22 门禁逐条复核：属于协议/业务/视觉常量，非部署配置；登记后到期复核。 |
| `server/app/admin_static/index.html` | 201 | url | `https://api.hyperswitch.io` | 支付渠道配置输入框的示例占位；部署时由管理员填写真实域名。 |
| `server/app/admin_static/index.html` | 197 | url | `https://域名/api/payments/alipay/callback` | 支付渠道配置输入框的示例占位；部署时由管理员填写真实域名。 |
| `server/app/admin_static/index.html` | 191 | url | `https://域名/api/payments/wechat/callback` | 支付渠道配置输入框的示例占位；部署时由管理员填写真实域名。 |
| `server/app/ecosystem/api.py` | 145 | magic | `100` | 客户端完整性分满分基线，属于反作弊协议边界。 |
| `server/app/ecosystem/api.py` | 184 | magic | `24` | 生态目录分页默认值/上限，属于接口契约，不是部署配置。 |
| `server/app/ecosystem/api.py` | 184 | magic | `60` | 生态目录分页默认值/上限，属于接口契约，不是部署配置。 |
| `server/app/ecosystem/api.py` | 143 | magic | `7200` | 对局时长上限 2 小时（防刷分校验），属于游戏结算协议边界。 |
| `server/app/ecosystem/db.py` | 72 | domain | `example.com` | 旧演示数据清理的匹配串（example.com / marguerite.local），不是运行端点。 |
| `server/app/ecosystem/db.py` | 96 | domain | `marguerite.local` | 旧演示数据清理的匹配串（example.com / marguerite.local），不是运行端点。 |
| `server/app/ecosystem/service.py` | 1213 | magic | `0` | 生态域对局结算/反作弊/分页的协议上限与阈值；属于业务规则，不暴露为部署配置。 |
| `server/app/ecosystem/service.py` | 623 | ip | `0.0.0.0` | 外部链接 SSRF 防护的本机地址判定表，属于安全协议常量。 |
| `server/app/ecosystem/service.py` | 464 | magic | `1` | 生态域对局结算/反作弊/分页的协议上限与阈值；属于业务规则，不暴露为部署配置。 |
| `server/app/ecosystem/service.py` | 1254 | magic | `100` | 生态域对局结算/反作弊/分页的协议上限与阈值；属于业务规则，不暴露为部署配置。 |
| `server/app/ecosystem/service.py` | 1197 | magic | `10000000` | 生态域对局结算/反作弊/分页的协议上限与阈值；属于业务规则，不暴露为部署配置。 |
| `server/app/ecosystem/service.py` | 1216 | magic | `12` | 生态域对局结算/反作弊/分页的协议上限与阈值；属于业务规则，不暴露为部署配置。 |
| `server/app/ecosystem/service.py` | 623 | ip | `127.0.0.1` | 外部链接 SSRF 防护的本机地址判定表，属于安全协议常量。 |
| `server/app/ecosystem/service.py` | 1218 | magic | `200000` | 生态域对局结算/反作弊/分页的协议上限与阈值；属于业务规则，不暴露为部署配置。 |
| `server/app/ecosystem/service.py` | 461 | magic | `24` | 生态域对局结算/反作弊/分页的协议上限与阈值；属于业务规则，不暴露为部署配置。 |
| `server/app/ecosystem/service.py` | 1198 | magic | `3` | 生态域对局结算/反作弊/分页的协议上限与阈值；属于业务规则，不暴露为部署配置。 |
| `server/app/ecosystem/service.py` | 1214 | magic | `30` | 生态域对局结算/反作弊/分页的协议上限与阈值；属于业务规则，不暴露为部署配置。 |
| `server/app/ecosystem/service.py` | 1198 | magic | `500` | 生态域对局结算/反作弊/分页的协议上限与阈值；属于业务规则，不暴露为部署配置。 |
| `server/app/ecosystem/service.py` | 1216 | magic | `60` | 生态域对局结算/反作弊/分页的协议上限与阈值；属于业务规则，不暴露为部署配置。 |
| `server/app/ecosystem/service.py` | 1196 | magic | `7200` | 生态域对局结算/反作弊/分页的协议上限与阈值；属于业务规则，不暴露为部署配置。 |
| `website/assets/ecosystem/ecosystem.css` | 1371 | magic | `0.2s` | 生态页动效时长，视觉节奏常量，不是网络或部署参数。 |
| `website/assets/ecosystem/ecosystem.css` | 1394 | magic | `1.15s` | 生态页动效时长，视觉节奏常量，不是网络或部署参数。 |
| `website/assets/ecosystem/ecosystem.css` | 141 | magic | `160ms` | 生态页动效时长，视觉节奏常量，不是网络或部署参数。 |
| `website/assets/ecosystem/ecosystem.css` | 293 | magic | `180ms` | 生态页动效时长，视觉节奏常量，不是网络或部署参数。 |
| `website/assets/ecosystem/ecosystem.css` | 1132 | magic | `220ms` | 生态页动效时长，视觉节奏常量，不是网络或部署参数。 |
| `website/assets/ecosystem/ecosystem.css` | 462 | magic | `240ms` | 生态页动效时长，视觉节奏常量，不是网络或部署参数。 |
| `website/assets/ecosystem/ecosystem.css` | 1394 | magic | `55ms` | 生态页动效时长，视觉节奏常量，不是网络或部署参数。 |
| `website/assets/ecosystem/ecosystem.css` | 1141 | magic | `700ms` | 生态页动效时长，视觉节奏常量，不是网络或部署参数。 |
| `website/assets/ecosystem/ecosystem.js` | 843 | magic | `180` | 生态搜索输入防抖 180ms，交互节奏常量。 |
| `website/assets/ecosystem/ecosystem.js` | 290 | magic | `26` | 生态关系图节点半径（SVG 几何），视觉常量。 |
| `website/assets/nav/nav.js` | 401 | magic | `0` | 关闭移动菜单的 0ms 延迟，用于让点击事件先完成冒泡。 |
| `website/assets/nav/nav.js` | 304 | magic | `1024` | 导航移动端断点 1024px，响应式布局常量。 |
| `website/assets/nav/nav.js` | 228 | magic | `80` | 导航悬停意图延迟 80ms，交互节奏常量。 |
| `website/styles.css` | 1977 | magic | `55ms` | 页脚雏菊绽放的 55ms 逐片延迟，视觉节奏常量。 |
| `webui/src/utils/remoteGateway.ts` | 65 | ip | `0.0.0.0` | 回环地址判定表：0.0.0.0/127.0.0.1 用于识别本机网关，不是可配置端点。 |
| `webui/src/utils/remoteGateway.ts` | 65 | ip | `127.0.0.1` | 回环地址判定表：0.0.0.0/127.0.0.1 用于识别本机网关，不是可配置端点。 |
| `webui/src/views/SshCollabView.vue` | 367 | magic | `8000` | SSH 协作 WebSocket 握手超时 8000ms，交互协议常量。 |
| `webui/src/views/SshCollabView.vue` | 21 | domain | `sshCollab.tabs.local` | i18n 键名含 .local，被域名正则误判；不是网络域名。 |

## 失效条目

| 文件 | 字面量 | 处理 |
| --- | --- | --- |
| `server/app/account_static/account.js` | `5` | 删除工作树 add 记录（未进入 HEAD） |
| `server/app/account_static/account.js` | `http://www.w3.org/2000/svg` | 删除工作树 add 记录（未进入 HEAD） |
| `server/app/admin_static/admin.js` | `https://api.deepseek.com` | 删除工作树 add 记录（未进入 HEAD） |
| `website/main.js` | `60` | prune（HEAD 条目） |
| `website/market.html` | `https://schema.org` | 删除工作树 add 记录（未进入 HEAD） |

## 2026-11-22 复核补充（服务端经济参数重构后）

- `server/app/ecosystem/service.py` 的 7 条临时基线（`10000000`、`12`、`200000`、`3`、`30`、`500`、`7200`）在源码改为 `eco_settings` 单一真源后不再作为裸字面量出现；这 7 条未进入 HEAD，连同其 add 记录一并撤销，净释放 7 个额度。
- 新增 3 条：`server/app/admin_static/admin.js` 的 `100`/`10000` 是经济公式说明中的展示文案；`server/app/multitenant/auth.py` 的 `1` 是验证邮件重发冷却提示的最小秒数下限。三者都是展示/交互常量，不是可部署端点或密钥，按到期复核登记。
- 复核后基线条目 995 → 991，`baseline_cap` 保持 995；净变化为负，未抬高上限。

## 2026-11-22 再次复核（管理台界面改写后）

- 管理台 `server/app/admin_static/admin.js` 在 21:54 的界面改写后，`check-hardcoded-values.py` 复扫不再对 `100`、`10000` 产生命中。
- 这两条只存在于工作树，从未进入 HEAD；按同文件既有做法撤销工作树 `add` 记录并移除条目，不补造 `prune` 历史。
- 源码里仍能读到分/元换算（`/ 100`、`* 100`）与积分 bp 满值 `10000` 的业务含义；它们没有被改写成部署地址、密钥或支付账号，本次释放只表示门禁不再把它们计为裸字面量。
- 基线条目 991 → 989，`baseline_cap` 保持 995；本次净变化为负，没有用新增豁免掩盖债务。

## 2026-11-26 复核（对话页 P0–P3 改动后）

- `webui/src/components/chat/RightSidebar.vue`：右侧栏改为覆盖式抽屉，滑入统一 `240ms`，组件内 `200ms` 命中归零（grep 0 处），故移除该豁免条目并补 `prune` 记录。
- `webui/src/views/BrowserCockpitView.vue`：冷启动不再预填假默认网址，目标改为从路由 query / props / `workspace.status` 推导，`https://example.com` 命中归零（grep 0 处），同样移除条目并补 `prune`。
- 两条都是「豁免失效」而非「新增豁免」，净变化为负，未放宽门禁。

## 复核边界

- 本文件只证明这些字面量不是“应当外置的部署配置”，不证明它们永远不需要抽成常量。
- 生态域的对局上限/反作弊阈值属于产品规则，若后续要做运营配置，应迁到设置表并同步删除这里的基线。
- 页面动效时长属于设计令牌候选，若设计系统统一收口，应由设计令牌门禁接管。
