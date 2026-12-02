# Marguerite 预置 MCP 目录（staging，2026-11-29）

> 目的：出厂即内置、分类清晰的 MCP 清单，覆盖中国与美国主流服务。
> 本文件是**设计稿 + 核查记录**，不是已接线的承诺。
> 核查方法：只读公开资料（厂商官方文档 / 开放平台 / 2026-11 月的第三方核对文章），
> 没有调用任何真实服务，没有索取或使用任何真实凭据，没有做真实授权、没有实测下单。
> 核查日期：2026-11-29。厂商入口经常变动，上线前必须逐项重核。

## 口径定稿（2026-12-02，MCP P0）

- **组件数据是完整 44 项，不是“精选 12 条”。** `webui/src/components/marguerite/mcpCatalogData.ts`
  的 `DEFAULT_ITEMS` 与本文逐项一致：第三方 42 项（社交 10、办公 12、邮箱 4、外卖 9、
  出行 7）+ 内置本地 2 项；25 已核实、7 指南、12 待核实。2026-11-29 盘点所说的
  “组件数据只有 12 条”已过期（当时组件尚未拆出完整数据），以本文与组件的 44 项为准。
- **i18n：** 目录文案（标题/筛选/状态/汇总）与 44 项的服务名、描述、权限范围、认证方式
  全部走 `mcp.catalog.*`（六语言齐全），组件与数据文件内不再留中文硬编码；分类/地区
  标签走 `mcp.catalog.category*` / `region*`。
- **local-skill-router（L2）只在文档里，未落地。** 本条目描述的是内置 Skill 的设计
  （分类路由：办公 / 研究 / 开发 / 媒体），与 L1 stock-agent 不同：L1 有 2026-11-29
  的实调记录（`trade_links("600519.SH")`），L2 没有实调记录（2026-12-02 核查结论：
  仓库内只有本文与组件里的条目描述）。条目的“已核实”仅指“内置 Skill 条目内容已确认”，
  不代表已实现、已实测。实现与实测之前，不得把 L2 写成已可用的功能。

## 状态定义（全文统一）

| 状态 | 含义 |
|---|---|
| ✅ 已核实官方入口 | 在厂商官方文档 / 开放平台上找到 MCP 或等效官方接入入口，链接可定位 |
| 🟡 指南 | 官方入口存在，但只覆盖部分能力，或需要企业资质、预览计划、特定客户端；以指南 + 跳转为主 |
| ⏳ 待核实 | 未找到官方 MCP 入口，或只有第三方/社区封装；**不预置为可用服务，不伪造已授权状态** |

## 原则（与 MEMORY.md 的 MCP 要求一致）

1. 分服务、分权限、可撤销、范围明确；不凭空调用未授权的服务。
2. 支付、下单、发消息、删除等写操作，**每次明确确认**，不做静默自动执行。
3. 第三方封装（浏览器自动化、扫码 Cookie、账号密码直连）**不作为预置项**，
   尤其不用账号密码直连的社区封装（DoorDash / Lyft 的社区版即属此类）。
4. 中国服务注意合规边界：美团跑腿 Skill 的免责声明要求调用方 AI 助手
   在中国大陆完成安全备案；各家以其注册与使用协议为准。

---

## 1. 社交（Social）

| # | 服务 | 地区 | 官方入口 / 文档 | 认证方式 | 权限范围（设计） | 状态 |
|---|---|---|---|---|---|---|
| S1 | X（原 Twitter） | 美国 | `https://api.x.com/mcp`（官方 MCP，另有 `ads-api.x.com/mcp` 广告） | 自有 X 开发者应用 OAuth，按量计费 | 读帖/搜索/用户/趋势；发布文章；只读模式可关闭发帖工具 | ✅ 已核实官方入口 |
| S2 | Meta — 广告 / WhatsApp Business | 美国 | `https://mcp.facebook.com/ads`；WhatsApp Business Tools MCP（Meta 开发者文档） | OAuth / 业务账号授权 | 广告报表与投放（新建为暂停态）；WhatsApp 业务消息、模板 | ✅ 已核实官方入口 |
| S3 | Meta — Facebook / Instagram / Threads（自然发帖） | 美国 | 无自然发帖官方 MCP（Meta 官方只有广告、开发者工具、WhatsApp Business 三个） | — | **不预置发帖能力**；如需发帖只能走用户自有 Meta 应用 + 官方 Graph/Threads API，另行审批 | ⏳ 待核实（无官方入口） |
| S4 | TikTok（自然内容） | 美国/中国 | 只有 TikTok for Business（广告）官方 MCP；自然内容无官方 MCP | — | 不预置；广告投放另走 TikTok for Business 审批 | ⏳ 待核实（无官方入口） |
| S5 | LinkedIn（自然发帖） | 美国 | 只有 LinkedIn Hiring Pro（招聘）官方连接器；自然发帖无官方 MCP | — | 不预置发帖；招聘投递另行审批 | ⏳ 待核实（无官方入口） |
| S6 | YouTube | 美国 | 无官方 MCP | — | 不预置；只做只读搜索引导 | ⏳ 待核实（无官方入口） |
| S7 | 抖音开放平台 | 中国 | `https://developer.open-douyin.com/docs/resource/zh-CN/dop/ability/mcp-service/mcp-service-desc` | 开放平台应用授权 | 内容/数据类只读能力（以平台文档为准） | ✅ 已核实官方入口 |
| S8 | 小红书 | 中国 | 无官方 MCP；只有社区 `xpzouying/xiaohongshu-mcp`（扫码登录，可发布） | 社区版：扫码 Cookie | **不预置**；社区版不作为出厂项 | ⏳ 待核实（仅社区版） |
| S9 | 微信 | 中国 | 无官方 MCP（微信本体）；企业微信见办公类 W3；微信读书为 Skill | — | 不预置微信个人账号操作 | ⏳ 待核实（无官方入口） |
| S10 | 微博 / Bilibili | 中国 | 未找到官方 MCP | — | 不预置 | ⏳ 待核实（无官方入口） |

**社交小结：** 10 项中 ✅ 3 项（X、Meta 广告/WhatsApp、抖音开放平台），⏳ 7 项。
社交是官方 MCP 覆盖最弱的一类：主流平台基本不开放自然发帖 MCP，
目录必须如实标出，不能把“能发帖”写成已具备的能力。

---

## 2. 效率办公（Productivity & Office）

| # | 服务 | 地区 | 官方入口 / 文档 | 认证方式 | 权限范围（设计） | 状态 |
|---|---|---|---|---|---|---|
| P1 | 飞书 / Lark | 中国 | `https://open.feishu.cn`；官方 CLI `https://github.com/larksuite/cli`（MIT，2500+ API：消息/日历/文档/多维表格/邮箱/任务/会议） | OAuth / 官方 CLI 授权 | 消息收发、日程、待办、文档、多维表格、审批 | ✅ 已核实官方入口 |
| P2 | 钉钉 | 中国 | `https://open.dingtalk.com/document/ai-dev/dingtalk-server-api-mcp-overview`；官方 CLI 已开源（Apache-2.0） | OAuth / 企业授权 | 消息、DING、日历、待办、通讯录、审批 | ✅ 已核实官方入口 |
| P3 | 企业微信 | 中国 | `https://work.weixin.qq.com/nl/index/aicli`；官方 CLI `https://github.com/WecomTeam/wecom-cli` | 企业授权 / CLI 授权 | 消息、文档、日程、会议、通讯录（小团队范围先行） | ✅ 已核实官方入口 |
| P4 | 腾讯文档 | 中国 | `https://docs.qq.com/open/document/mcp/` | OAuth | 文档创建/编辑、知识库、AI PPT | ✅ 已核实官方入口 |
| P5 | WPS | 中国 | `https://open.wps.cn/documents/app-integration-dev/mcp-server/introduction` | OAuth / 开放平台 | 文档读写（以平台文档为准） | ✅ 已核实官方入口 |
| P6 | 语雀 | 中国 | `https://github.com/yuque/yuque-mcp-server`（官方仓库） | API Token / OAuth | 知识库读写 | ✅ 已核实官方入口 |
| P7 | 腾讯会议 | 中国 | `https://cloud.tencent.com/document/product/1095/133826` | OAuth | 会议创建/日程（以文档为准） | 🟡 指南 |
| P8 | Notion | 美国 | `https://mcp.notion.com/mcp`（官方托管） | OAuth | 工作区搜索、页面/数据库读写；部分搜索需 Business/Enterprise | ✅ 已核实官方入口 |
| P9 | Slack | 美国 | `https://mcp.slack.com/mcp`（官方托管） | OAuth；工作区管理员审批每个客户端 | 消息搜索/收发、频道、文件、成员、画布 | ✅ 已核实官方入口 |
| P10 | GitHub | 美国 | `https://api.githubcopilot.com/mcp/`（官方）；本地版 `github/github-mcp-server` | OAuth / PAT；`/readonly` 只读端点 | 仓库/代码/Issue/PR 读写；默认建议只读 | ✅ 已核实官方入口 |
| P11 | 腾讯 SkillHub | 中国 | `https://skillhub.tencent.com/skills` | 平台账号 | 技能发现与安装引导（Skill，非 MCP 本身） | ✅ 已核实官方入口 |
| P12 | 阿里云 Agent Skills | 中国 | `https://skills.aliyun.com/` | 平台账号 | 技能发现与安装引导（Skill，非 MCP 本身） | ✅ 已核实官方入口 |

**办公小结：** 12 项中 ✅ 11 项，🟡 1 项（腾讯会议）。这是覆盖最完整的一类，
中美办公套件基本都有官方入口。

---

## 3. 邮箱（Email）

| # | 服务 | 地区 | 官方入口 / 文档 | 认证方式 | 权限范围（设计） | 状态 |
|---|---|---|---|---|---|---|
| E1 | Gmail / Google Workspace | 美国 | `https://gmailmcp.googleapis.com/mcp/v1`（Google 官方，Developer Preview；另有 Drive/Docs/Sheets/Calendar 各一） | 自有 Google Cloud OAuth 客户端；需加入 Workspace Developer Preview | 搜索/读信、管理标签、建草稿；**无发送工具**——发送必须由用户在 Gmail 里按发送，或另走有发送能力的连接器并每次确认 | ✅ 已核实官方入口 |
| E2 | Microsoft 365 / Outlook | 美国 | Microsoft Work IQ MCP（Mail/Calendar，预览版）；另有 `github.com/microsoft/mcp` 官方目录 | Entra OAuth；需 Microsoft 365 Copilot 许可证；预览版不建议生产使用 | 邮件创建/回复/语义搜索、日历增删改；发送行为以微软文档为准，使用前重核 | 🟡 指南 |
| E3 | QQ 邮箱 | 中国 | Skill：`https://github.com/Tencent/AgentlyMail`（腾讯官方仓库，Skill，非 MCP） | 邮箱授权（以仓库说明为准） | 邮件读写引导 | 🟡 指南 |
| E4 | 其他 IMAP 邮箱 | 通用 | 无厂商官方 MCP；社区 `mcp-email-server` 等为自托管方案 | IMAP 账号密码 / 应用专用密码 | **不预置**；仅在用户明确要求时，以自托管方案引导，并警告凭据风险 | ⏳ 待核实（仅社区方案） |

**邮箱小结：** 4 项中 ✅ 1 项，🟡 2 项，⏳ 1 项。
关键诚实点：Google 官方 Gmail MCP **不能发送**，不要把“代发邮件”写成 Gmail MCP 的能力。

---

## 4. 点餐外卖（Food Delivery）

| # | 服务 | 地区 | 官方入口 / 文档 | 认证方式 | 权限范围（设计） | 状态 |
|---|---|---|---|---|---|---|
| F1 | 麦当劳中国 | 中国 | `https://open.mcd.cn/mcp/doc`（官方 MCP） | 扫码登录后申请 MCP Token（Bearer） | 麦麦日历、优惠查询与领取、点餐下单；支付跳回 App 完成 | ✅ 已核实官方入口 |
| F2 | 瑞幸咖啡 | 中国 | `http://open.lkcoffee.com`；MCP 端点 `https://gwmcp.lkcoffee.com/order/user/mcp` | 登录后复制 Token（登录态约保留一个月） | 查门店/商品、匹配优惠券、选品、下单、取餐码；支付扫码完成，仅到店自取 | ✅ 已核实官方入口 |
| F3 | 美团 — 跑腿 / 红包助手 | 中国 | Skill：`https://github.com/meituan/MT-Paotui-For-Client`；MCP 列表 `https://developer.meituan.com/ai-hub/mcp-list`（10 个 MCP 多为商家侧） | 本人账号授权 | 跑腿帮取/帮送/帮买（费用预览 + 两步确认）；红包领取；**没有找到点外卖的官方 Skill** | 🟡 指南 |
| F4 | 美团外卖（点餐） | 中国 | 未找到面向个人的点外卖官方 MCP/Skill | — | **不预置点餐能力**，不伪造 | ⏳ 待核实（无官方入口） |
| F5 | 饿了么 | 中国 | 未找到官方 MCP | — | 不预置 | ⏳ 待核实（无官方入口） |
| F6 | Uber Eats | 美国 | Claude 目录收录 `ubereats.com/mcp`；另有商家侧 Manager 入口 | 目录收录为准，端点未逐项核实 | 浏览餐厅/下单（以目录与实际授权为准）；消费者端以社区浏览器自动化封装为主，**不预置** | 🟡 指南 |
| F7 | DoorDash | 美国 | **无官方 MCP**（developer.doordash.com 全站无 MCP；只有社区封装，如 `@striderlabs/mcp-doordash`，需账号密码/浏览器自动化） | 社区版：邮箱+密码 | **不预置**；社区版账号密码直连风险高，不作为出厂项 | ⏳ 待核实（无官方入口） |
| F8 | Zomato | 美国/印度 | 官方 MCP：`mcp-server.zomato.com`（生产端点，ChatGPT/Claude 目录收录） | OAuth / 平台授权 | 搜餐厅、建购物车、下单、跟踪、二维码支付 | ✅ 已核实官方入口 |
| F9 | 蜜雪冰城 | 中国 | 支付宝 AI 开放平台首批品牌 `http://open.alipay.com` | 支付宝 AI 开放平台授权 | AI 点单、领券 | 🟡 指南 |

**外卖小结：** 9 项中 ✅ 3 项（麦当劳、瑞幸、Zomato），🟡 3 项，⏳ 3 项。
中国最强的两个外卖入口（美团外卖、饿了么）目前都没有面向个人的官方点餐 MCP，
这是目录里必须写明的缺口，不能用商家侧 MCP 或社区封装冒充。

---

## 5. 打车出行（Ride-hailing & Maps）

| # | 服务 | 地区 | 官方入口 / 文档 | 认证方式 | 权限范围（设计） | 状态 |
|---|---|---|---|---|---|---|
| R1 | 滴滴出行 | 中国 | `https://mcp.didichuxing.com/mcp-servers?key=<KEY>`（生产）；调试 `…/mcp-servers-sandbox`；官网 `https://mcp.didichuxing.com/` | MCP Key（API Key，写在 URL 里即凭据，勿入日志/截图） | 估价、直接下单 `taxi_create_order`、查单、取消；或只生成回 App 下单链接 `taxi_generate_ride_app_link`（默认推荐后者） | ✅ 已核实官方入口 |
| R2 | 高德地图 | 中国 | `https://developer.amap.com/api/mcp-server`（官方 MCP） | 应用 Key | 地理编码、POI、路径规划、天气；打车/导航给唤端链接回 App | ✅ 已核实官方入口 |
| R3 | 百度地图 | 中国 | `https://mcp.map.baidu.com/mcp?ak=<AK>`；仓库 `baidu-maps/mcp` | 开放平台 AK | 地理编码、POI、路线、天气路况 | ✅ 已核实官方入口 |
| R4 | 腾讯地图 | 中国 | `https://mcp.map.qq.com/mcp?key=<KEY>` | WebServiceAPI Key + 配额 | 地理编码、POI、路线、沿途搜索（高级接口付费） | ✅ 已核实官方入口 |
| R5 | Uber | 美国 | `https://mcp.uber.com/claude/rides-3p/mcp`（官方连接器收录，Claude 目录） | OAuth（Uber 开发者应用；`request` 特权 scope 需 Uber 审批） | 实时估价、比价、车型详情；**叫车动作交回官方 Uber App**，不在目录内承诺直接下单 | ✅ 已核实官方入口 |
| R6 | Lyft | 美国 | **无可达官方 MCP**（developer.lyft.com 需企业合作，无 MCP 提及；Lyft 自身 OAuth 元数据里出现过 `lyft_rider_mcp.read` scope，但无公开端点） | — | **不预置**；社区浏览器自动化封装（Playwright + 账号）不作为出厂项，且 Lyft ToS 禁止未授权自动化访问 | ⏳ 待核实（无官方入口） |
| R7 | 飞猪 FlyAI（旅行） | 中国 | `https://github.com/alibaba-flyai/flyai-skill`（Skill，MIT） | 无 Key 可用，配 Key 更丰富 | 机票/酒店/门票查询，结果附预订链接（只查询，不代付） | 🟡 指南 |

**出行小结：** 7 项中 ✅ 5 项，🟡 1 项，⏳ 1 项（Lyft）。

---

## 6. 内置本地 MCP（Marguerite 自有，不依赖第三方账号）

| # | 服务 | 说明 | 认证 | 权限范围 | 状态 |
|---|---|---|---|---|---|
| L1 | stock-agent（行情） | 本地 stdio MCP，8 个工具：`get_kline`、`get_signal`、`scan_watchlist`、`get_latest_signals`、`trade_links`、`search_news`、`multi_factor_rank`、`stress_test`。已在 2026-11-29 实调 `trade_links("600519.SH")` 返回 4 个行情链接。**无下单工具**。`multi_factor_rank` / `stress_test` 另需 3 个 WorkBuddy 模块，未列入发行清单前不承诺可用。 | 本地进程，无账号 | 只读行情/信号；扫描会更新本地库 | ✅ 已核实（本地实调） |
| L2 | local-skill-router（聚合技能） | 内置分类路由技能：办公 / 研究 / 开发 / 媒体四类，推荐候选并说明来源与匹配理由。不是 MCP，是 Skill。 | 无 | 只读推荐 | ✅ 已核实（内置） |

---

## 总计

| 类别 | 总数 | ✅ 已核实官方入口 | 🟡 指南 | ⏳ 待核实 |
|---|---:|---:|---:|---:|
| 社交 | 10 | 3 | 0 | 7 |
| 效率办公 | 12 | 11 | 1 | 0 |
| 邮箱 | 4 | 1 | 2 | 1 |
| 点餐外卖 | 9 | 3 | 3 | 3 |
| 打车出行 | 7 | 5 | 1 | 1 |
| **合计（第三方服务）** | **42** | **23** | **7** | **12** |
| 内置本地 | 2 | 2 | 0 | 0 |
| **总计** | **44** | **25** | **7** | **12** |

**上线前必须重核的 12 个待核实项：** S3–S6、S8–S10、E4、F4、F5、F7、R6。
其中 S3/S4/S5/S6、F7、R6 已有较强证据表明厂商**没有**官方 MCP，
重核的目的是确认厂商是否新发布，而不是假设它们已经有了。

## 资料来源（核查用，2026-11-29）

- Marguerite 内部报告：Hello_Trae_AI.md（滴滴、麦当劳、腾讯 SkillHub、阿里云 Agent Skills、stock-agent 8 工具的核对记录）。
- 第三方核对文章（只读文档，未实测下单）：
  - hebbmind《让 agent 叫车、点咖啡、订机票：10 家国内服务的官方 MCP 与 Skill，逐个核对后的结果》（2026-11-03）
  - haowenji《国内 App 集体拥抱 AI Agent！盘点 17 个官方 Skill/MCP》
  - babadidi《国内 55 个服务已开放官方 MCP / Skill》
  - awesome-china-mcp（GitHub，2026-11-05 文档复核）
  - unabyss / elvex / autoesta《官方 MCP 服务器核对》（2026-10）
  - embedsocia / omnisocials《社交 MCP 指南》（2026-11-24：无主流社交平台官方自然发帖 MCP）
  - workinsiders / commandmail《Gmail 与 Outlook MCP》（2026-11：Gmail 官方无发送工具；Work IQ 需 Copilot 许可证）
  - supergood / apis.io《DoorDash 无官方 MCP》
  - rolocache / apis.io《Lyft 无可达官方 MCP》
