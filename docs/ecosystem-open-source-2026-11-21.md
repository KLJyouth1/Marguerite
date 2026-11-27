# Marguerite 生态与交易系统 · 开源选型报告

- 检索日期：2026-11-21
- 时间范围：2016-11-21 至 2026-11-21（近 10 年）
- 检索渠道：GitHub Search API（`gh api search/repositories`，按 star 排序）、GitHub 仓库元数据/许可证接口、Gitee MCP 开源仓库检索
- 配套代码：`server/app/ecosystem/`、`website/ecosystem.html`、`website/games.html`、`website/works.html`、`website/legal.html`
- 结论口径：**能嵌入的只看 MIT / Apache-2.0 / BSD；AGPL / GPL / BSL / 自定义许可证只做独立服务或架构参考，不进入分发包。**

> 说明：本报告不是“把所有开源项目都装进来”。交易、许可、协议、结算属于高风险链路，选型标准是许可证可分发、维护活跃、边界可隔离、能落在现有 Python + Vue + Tauri 技术栈里。Java 系商城（RuoYi / yudao / JooLun / legend-cloud）作为 B2B2C 与多租户的**架构参考**，不直接嵌入。

## 1. 选型结论摘要

| 层 | 结论 | 采用方式 |
|---|---|---|
| 商品与订单 | 保留自研 `ecosystem` 模块；参考 Medusa / Saleor / Vendure 的订单状态机、幂等与结算模型 | 参考实现，不引入运行时 |
| 支付 | 当前保留沙箱；生产优先评估 Hyperswitch（Apache-2.0）或 go-pay / yansongda/pay（微信/支付宝） | 候选集成 |
| 许可与权益 | 继续使用 Ed25519 许可 + 设备绑定 + 安装清单；不引入第三方许可服务器 | 自研保留 |
| 协议同意 | 保留自研“版本 + 正文哈希 + 上下文 + 时间”账本；DocuSeal / Documenso 仅参考 UX | 不嵌入（AGPL） |
| 身份与多租户 | 保留现有 Cookie/Bearer 会话；企业 SSO 评估 Keycloak / Casdoor（Apache-2.0） | 候选集成 |
| 计量与配额 | 评估 OpenMeter（Apache-2.0）；Lago（AGPL-3.0）只可独立部署 | 候选集成 |
| 游戏实时 | 当前 BroadcastChannel + 本机中继；跨设备评估 Nakama（Apache-2.0）或 Colyseus（MIT） | 下一阶段 |
| 3D 资产 | 已接入 Blender 5.2 无头优化；后续可加 glTF-Transform / meshoptimizer / Draco | 已落地一部分 |
| 搜索 | 当前 SQLite LIKE；规模化评估 Meilisearch（MIT core + BSL EE，需拆分许可） | 候选 |
| 分析/实验 | PostHog / GrowthBook / Unleash 均有 EE 或 AGPL 边界，只做独立服务，不进入安装包 | 不嵌入 |
| 供应链安全 | Trivy（Apache-2.0）、Gitleaks（MIT）、CycloneDX（Apache-2.0）接入发布门禁；Semgrep 仅 CLI 使用 | 候选接入 |

## 2. 交易、许可与支付

| 项目 | Star | 许可证 | 近 10 年 | 判断 |
|---|---:|---|---|---|
| [medusajs/medusa](https://github.com/medusajs/medusa) | 37,347 | MIT + EE 例外 | 2020 起 | **参考**订单/履约/模块化边界；EE 目录不得进入分发包 |
| [saleor/saleor](https://github.com/saleor/saleor) | 23,591 | BSD-3-Clause | 2013 起 | **参考** GraphQL 商品模型与多渠道；Python 栈最接近，但整体替换成本高 |
| [vendure-ecommerce/vendure](https://github.com/vendurehq/vendure) | 8,609 | 自定义/双许可，需逐文件核验 | 2018 起 | **仅参考**插件化与订单状态机；不直接嵌入 |
| [bagisto/bagisto](https://github.com/bagisto/bagisto) | 28,392 | MIT | 2018 起 | **参考** B2B2C 多店铺前台信息架构 |
| [spree/spree](https://github.com/spree/spree) | 15,848 | BSD-3-Clause | 2008 起 | **参考** 老牌商城订单/退款边界 |
| [Sylius/Sylius](https://github.com/Sylius/Sylius) | 8,576 | MIT | 2011 起 | **参考** 促销与结算领域模型 |
| [juspay/hyperswitch](https://github.com/juspay/hyperswitch) | 45,857 | Apache-2.0 | 2022 起 | **候选**多支付渠道路由、重试、对账；生产支付优先评估 |
| [go-pay/gopay](https://github.com/go-pay/gopay) | 5,827 | Apache-2.0 | 2019 起 | **候选**微信/支付宝服务端 SDK（Go，需要网关侧独立服务） |
| [yansongda/pay](https://github.com/yansongda/pay) | 5,376 | MIT | 2017 起 | **候选**微信/支付宝 PHP SDK；与 Python 栈不同，需独立服务 |
| [getlago/lago](https://github.com/getlago/lago) | 10,907 | AGPL-3.0 | 2022 起 | **拒绝嵌入**；如需要只能独立部署并隔离 |
| [openmeterio/openmeter](https://github.com/openmeterio/openmeter) | 2,458 | Apache-2.0 | 2023 起 | **候选**用量计量、配额、订阅；适合后续替换自研计数 |

**决策**：本迭代不替换自研订单/许可。原因：现有订单已带幂等键、同意证据、许可令牌、退款吊销、创作者分成与桌面安装清单；引入完整商城会带来第二套用户、第二套订单和许可证冲突。生产支付只保留一个明确缺口：**沙箱之外的真实渠道尚未接入**。

## 3. 身份、协议与合规

| 项目 | Star | 许可证 | 近 10 年 | 判断 |
|---|---:|---|---|---|
| [keycloak/keycloak](https://github.com/keycloak/keycloak) | 37,989 | Apache-2.0 | 2013 起 | **候选**企业 SSO / OIDC / SAML；独立服务 |
| [casdoor/casdoor](https://github.com/casdoor/casdoor) | 14,915 | Apache-2.0 | 2020 起 | **候选**轻量身份门户，中文生态友好 |
| [logto-io/logto](https://github.com/logto-io/logto) | 14,959 | MPL-2.0 | 2021 起 | 候选；MPL 文件级 copyleft，需法务确认 |
| [supertokens/supertokens-core](https://github.com/supertokens/supertokens-core) | 15,344 | 自定义/双许可 | 2020 起 | 仅参考会话轮换与设备管理 |
| [zitadel/zitadel](https://github.com/zitadel/zitadel) | 15,623 | AGPL-3.0 | 2020 起 | **拒绝嵌入**；独立服务才可用 |
| [docusealco/docuseal](https://github.com/docusealco/docuseal) | 19,110 | AGPL-3.0 | 2023 起 | **拒绝嵌入**；参考签署 UX 与证据字段 |
| [documenso/documenso](https://github.com/documenso/documenso) | 15,843 | AGPL-3.0 | 2023 起 | **拒绝嵌入**；参考模板/签署流程 |
| [casbin/casbin](https://github.com/casbin/casbin) | 20,509 | Apache-2.0 | 2017 起 | **候选**RBAC/ABAC 策略引擎；可替换手写角色判断 |
| [openfga/openfga](https://github.com/openfga/openfga) | 6,169 | Apache-2.0 | 2022 起 | **候选**关系型授权；适合多租户细粒度权限 |

**决策**：协议同意不引入第三方电子签。现有“注册 / 购买 / 发布 / 进入游戏”四上下文同意账本已经满足“必须同意才能继续”的产品要求，并且证据字段可审计。电子签平台（DocuSeal/Documenso）只在需要**双方签署合同**时作为独立服务评估。

## 4. 游戏、实时与 3D

| 项目 | Star | 许可证 | 近 10 年 | 判断 |
|---|---:|---|---|---|
| [heroiclabs/nakama](https://github.com/heroiclabs/nakama) | 13,758 | Apache-2.0 | 2017 起 | **候选**权威房间、匹配、排行榜、存储；跨设备联机优先评估 |
| [colyseus/colyseus](https://github.com/colyseus/colyseus) | 7,566 | MIT | 2015 起 | **候选**房间状态同步；Node 侧接入成本低于 Nakama |
| [mrdoob/three.js](https://github.com/mrdoob/three.js) | 119,039 | MIT | 2010 起 | **已使用**渲染引擎 |
| [donmccurdy/glTF-Transform](https://github.com/donmccurdy/glTF-Transform) | 2,090 | MIT | 2018 起 | **候选**GLB 压缩、纹理重采样、Draco/meshopt 管线 |
| [zeux/meshoptimizer](https://github.com/zeux/meshoptimizer) | 8,886 | MIT | 2016 起 | **候选**顶点/索引压缩；可与 glTF-Transform 组合 |
| [google/draco](https://github.com/google/draco) | 7,563 | Apache-2.0 | 2016 起 | 候选；需要客户端解码器，注意首屏体积 |
| [AlSch092/UltimateAntiCheat](https://github.com/AlSch092/UltimateAntiCheat) | 657 | AGPL-3.0 | 2022 起 | **拒绝嵌入**；只参考检测思路 |
| [NoMercy-ac/NoMercy](https://github.com/NoMercy-ac/NoMercy) | 636 | MIT | 2018 起 | 参考反作弊模块划分；不直接用于浏览器游戏 |

**本迭代已落地**：Blender 5.2.2 LTS 无头优化管线。

- 输入：`public/models/v3/*.glb`，18 个模型，10,384,912 字节
- 输出：`public/models/v3-opt/`，12 个模型实际变小，总输出 9,858,900 字节
- 体积节省：约 **5.1%**
- 三角面：静态道具按面数 0.62–0.85 减面；带骨骼/形态键的 `char_hero_skinned` 不减面，保留 8 个动作
- 运行时：`modelUrl()` 优先加载 `v3-opt`，未优化模型回退 `v3`；Playwright 在桌面 Chromium 下验证 12 个优化模型 + 6 个原模型全部 200，零控制台错误。**边界**：只覆盖本机 HTTP 静态加载与控制台，不覆盖移动端、弱网、其他浏览器或渲染正确性
- 清单：`public/models/v3-opt/optimization-manifest.json`

**未做**：重拓扑、重新烘焙法线/AO、骨骼重定向、地图几何重建。这些需要美术人工验收，不能只靠脚本批量替换。

## 5. 搜索、分析、实验与运营

| 项目 | Star | 许可证 | 近 10 年 | 判断 |
|---|---:|---|---|---|
| [meilisearch/meilisearch](https://github.com/meilisearch/meilisearch) | 59,947 | MIT core + BSL EE | 2018 起 | **候选**商品搜索；EE 目录需排除 |
| [typesense/typesense](https://github.com/typesense/typesense) | 27,165 | GPL-3.0 | 2017 起 | **拒绝嵌入**；独立服务才可用 |
| [PostHog/posthog](https://github.com/PostHog/posthog) | 40,995 | MIT core + EE | 2020 起 | 仅独立服务；不进入安装包 |
| [growthbook/growthbook](https://github.com/growthbook/growthbook) | 8,637 | MIT core + EE | 2021 起 | 仅独立服务；实验平台候选 |
| [Unleash/unleash](https://github.com/Unleash/unleash) | 14,339 | AGPL-3.0 | 2014 起 | **拒绝嵌入** |
| [temporalio/temporal](https://github.com/temporalio/temporal) | 24,523 | MIT | 2019 起 | 候选长流程编排（结算、退款、争议） |
| [windmill-labs/windmill](https://github.com/windmill-labs/windmill) | 18,662 | Apache/AGPL/专有混合 | 2022 起 | **拒绝嵌入**；逐文件许可不可控 |
| [aquasecurity/trivy](https://github.com/aquasecurity/trivy) | 39,581 | Apache-2.0 | 2019 起 | **候选**镜像/依赖漏洞扫描 |
| [gitleaks/gitleaks](https://github.com/gitleaks/gitleaks) | 31,228 | MIT | 2018 起 | **候选**密钥扫描，接入发布门禁 |
| [semgrep/semgrep](https://github.com/semgrep/semgrep) | 17,864 | LGPL-2.1 | 2019 起 | 仅 CLI 使用；不链接进产品 |
| [CycloneDX/cyclonedx-cli](https://github.com/CycloneDX/cyclonedx-cli) | 564 | Apache-2.0 | 2020 起 | **候选**生成 SBOM |

## 6. Gitee 中文生态参考

| 项目 | Star | 判断 |
|---|---:|---|
| [ruoyi-vue-pro](https://gitee.com/zhijiantianya/ruoyi-vue-pro) | 111,948 | **架构参考**：多租户、RBAC、支付、商城、CRM 一体化的后台分层 |
| [yudao-cloud](https://gitee.com/zhijiantianya/yudao-cloud) | 73,815 | **架构参考**：Spring Cloud 多租户与工作流 |
| [JooLun-wx](https://gitee.com/joolun/JooLun-wx) | 13,476 | **架构参考**：MIT；B2B2C / S2B2C / SaaS 商城 |
| [legend-cloud](https://gitee.com/legendmall/legend-cloud) | 142 | **架构参考**：B2B2C/S2B2C、供应链 API、多租户 |
| [modellite](https://gitee.com/Ri1035/modellite) | 0 | 参考“浏览器本地减面 + 贴图压缩”交互；成熟度不足，不集成 |

Java 系项目不嵌入的现实原因：技术栈不同（Spring Cloud vs FastAPI）、数据库/迁移体系不同、许可证与商业版边界需要逐文件核验、引入后会形成第二套用户与订单主数据。

## 7. 许可证政策（本项目执行口径）

1. **可直接嵌入**：MIT、Apache-2.0、BSD-2/3-Clause、ISC，且仓库根 LICENSE 与文件头一致。
2. **只能独立服务**：AGPL-3.0、GPL-3.0、SSPL、BUSL，以及带 EE 目录的混合许可。
3. **必须逐文件核验**：Medusa、Meilisearch、PostHog、GrowthBook、Windmill、Vendure、SuperTokens 这类“core + enterprise”或“多许可证”仓库。
4. **不得进入分发包**：任何 AGPL/GPL 代码、EE 目录、演示密钥、第三方付费素材。
5. **发布物必须带 SBOM 与第三方声明**：新增依赖必须更新 `THIRD_PARTY_NOTICES.md` 与 SBOM。

## 8. 下一阶段集成优先级

| 优先级 | 事项 | 采用项目 | 验收 |
|---|---|---|---|
| P0 | 真实支付渠道 | Hyperswitch 或微信/支付宝 SDK 独立服务 | 沙箱→真实回调→对账→退款全链路 |
| P0 | 桌面端自动安装执行器 | 现有 `market.install_url` + 新 `/api/eco/desktop/sync` | 购买后桌面端拉取队列并真实安装/启用 |
| P1 | 商品搜索 | Meilisearch（排除 EE） | 10 万商品下 P95 < 200ms |
| P1 | 跨设备联机 | Nakama 或 Colyseus 独立服务 | 房间、匹配、断线重连、反作弊回执 |
| P1 | 3D 进一步压缩 | glTF-Transform + meshoptimizer | 体积再降 20% 且首屏帧率不降 |
| P2 | 企业 SSO | Keycloak / Casdoor | OIDC 登录、租户映射、角色同步 |
| P2 | 计量与配额 | OpenMeter | 订阅、用量、超额、账单一致 |
| P2 | 供应链门禁 | Trivy + Gitleaks + CycloneDX | 每次发版生成 SBOM 并阻断高危 |

## 9. 本轮实际采用的代码与资产

- **已采用**：Blender 5.2.2 LTS（本机 `E:\Blender Foundation\Blender 5.2`）无头优化管线，产出 12 个优化 GLB。
- **已采用**：three.js（既有）、FastAPI/uvicorn/pydantic（既有）、SQLite 账本与幂等订单（自研）。
- **未新增运行时依赖**：没有为了“用开源”而引入第二套商城、第二套鉴权或 AGPL 服务。
- **未采用**：Medusa/Saleor/Vendure 作为运行时、DocuSeal/Documenso 嵌入、Lago/Zitadel/Unleash 嵌入、Typesense 嵌入。

## 10. 市场与营商环境（简要）

### 10.1 需求侧

- AI 智能体从“聊天”转向“可安装的能力”：技能、插件、连接器、工作流、主题、Agent 需要可发现、可购买、可安装、可更新。
- 独立创作者有作品但缺交付与许可基础设施：外部链接易失效、收款与退款无账本、被盗版后无证据。
- 企业买家需要可审计：谁买了什么、许可到哪台设备、何时退款、谁审核、谁结算。

### 10.2 竞争参照

| 平台 | 强项 | 对本项目的启示 |
|---|---|---|
| GitHub Marketplace / npm | 开发者分发与版本 | 版本、哈希、安装命令必须成为一等公民 |
| Unity Asset Store / Itch.io | 游戏与资产交易 | 游戏专区需要免费/内购/买断与外部链接 |
| Gumroad / Lemon Squeezy | 创作者收款与许可 | 许可、退款、税务与争议必须自动化 |
| OpenAI GPT Store / 飞书应用市场 | 生态流量与审核 | 审核队列、下架、申诉与分成是平台底座 |
| 国内 SaaS 商城（RuoYi/yudao/JooLun） | 多租户、支付、RBAC | 多租户与支付参考，不直接替换现有栈 |

### 10.3 差异化

1. **本地优先 + 桌面端权益**：购买后不是“网盘链接”，而是许可 + 安装队列 + 自动启用。
2. **外部链接交付**：平台不存储、不转存，降低内容分发与版权缓存风险；用哈希与链接状态做争议证据。
3. **协议同意账本**：注册、购买、发布、进入游戏四个上下文强制同意，版本 + 哈希 + 时间可审计。
4. **游戏积分经济**：地图难度与积分入场绑定，收益受单局/每日上限与反作弊约束；积分与游戏货币双向兑换但不可提现。
5. **中文营商环境**：微信/支付宝候选、宝塔一键部署、离线 wheels、国内服务器可落地。

### 10.4 收入模型与单位经济（示例，不含税）

| 收入项 | 规则 | 示例 |
|---|---|---|
| 交易服务费 | 默认 20% | GMV ¥10,000 → 平台 ¥2,000，创作者 ¥8,000 |
| 订阅/企业授权 | 按档位 | 团队版 ¥299/月，企业版按席位 |
| 游戏内购分成 | 与商品同规则 | 内购 ¥1,000 → 平台 ¥200 |
| 精选/推广位 | 明码标价，不影响自然排序 | [TBD] |
| 部署与支持 | 私有化部署、宝塔运维 | [TBD] |

**成本侧**：支付通道费、服务器/带宽、审核人力、客服与争议处理、税务与合规、退款准备金。**关键指标**：支付成功率、退款率、争议率、外部链接失效率、安装成功率、7 日留存、创作者月活、GMV 集中度。

### 10.5 主要风险

| 风险 | 影响 | 缓解 |
|---|---|---|
| 外部链接失效 | 买家无法交付 | 上架校验、48 小时修复义务、下架/退款、哈希证据 |
| 恶意代码 | 用户设备与平台声誉 | 审核、哈希、举报、下架、封禁、许可吊销 |
| 支付合规 | 无法收款/被拒付 | 持牌渠道、沙箱隔离、对账、退款与拒付流程 |
| 积分套利 | 经济系统失衡 | 单局/每日上限、反作弊、设备与账户风控 |
| 冷启动 | 没有供给与需求 | 官方示例商品、创作者招募、精选与分成激励 |
| 单机 SQLite | 规模化受限 | 先单机商业化基线，再迁移 PostgreSQL/Redis |


