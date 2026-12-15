# X 免费福利与开源灵感调研 —— 给 Marguerite 的启示

> 调研时间：2026-12-09。研究方法：网页搜索 + 只读打开公开页面/仓库 README，未登录、未填表、未注册任何账号。
> 口径：“已打开核实”指本次实际打开过该页面；“未直接核实”指只看了搜索摘要或二手汇总，数字以官网实时页面为准。
> 对象：Noah，桂林信息科技学院在读，独立开发者，项目 Marguerite（桌面 AI 助手：视频/编程/办公三模式 + Mallow 桌宠 + skillsHub 技能市场 + 预置 MCP 目录）。
> 已在进行中、本清单不再重复展开：GitHub 学生包申请、Azure for Students、Modal 部署（绑卡留到 12 月 15 日）、百度千帆/AI Studio 两条路线。

---

## 一、薅羊毛清单

### 1.1 免费 AI API / Token 额度

| 福利 | 能领到什么 | 条件 | 截止 | 链接 | 能否直接领 | 需 Noah 做什么 |
|---|---|---|---|---|---|---|
| 智谱 BigModel GLM Flash | Flash 系列（GLM-4.7-Flash 等）输入/输出/缓存免费调用；新用户 2000 万 Token 的说法各口径不一，未核实 | 注册账号，需手机号 | 无明确截止日 | 掘金汇总（官网定价页未直接打开）https://juejin.cn/post/7712288731890679862 | 能，免绑卡，大陆直连 | 注册后以官网定价页确认免费模型清单 |
| 硅基流动 SiliconFlow | 9B 及以下主流开源模型永久免费调用；新用户赠金约 ¥14–16（说法不一） | 注册即可；免费模型需完成身份验证 | 无明确截止日 | 掘金汇总（官网定价页未直接打开）https://juejin.cn/post/7712288731890679862 | 能，免绑卡，需实名，大陆可用 | 以 https://siliconflow.cn/pricing 实时标注为准 |
| 阿里云百炼 | ①学生 ¥300 无门槛抵扣金（1 年有效）；②每模型 100 万 Token（90 天，仅华北 2 北京地域部分新模型） | 中国高校在读，需学信网学生认证 + 阿里云实名 | 抵扣金 1 年；每模型 100 万 Token 自开通/模型发布起 90 天 | 阿里云开发者社区投稿（非官网活动页）https://developer.aliyun.com/article/1793153 | 能，免绑卡，需实名+学信网 | 注意控制台“免费额度用完即停”开关默认关闭，耗尽后会转按量付费，须手动开 |
| Groq 免费档 | gpt-oss-120b/20b、qwen3-27b 各 30 次/分钟、1000 次/天、20 万 Token/天；Whisper 每天最高 2000 次/8 小时音频 | 注册即可 | 免费档未写过期日 | 仅搜索摘要，官网限流页未直接打开 | 免费档免绑卡；大陆直连未核实 | 接入前以 Groq 官网限流页为准 |
| Cloudflare Workers AI | 每天 10,000 Neurons 免费，UTC 00:00 重置；超限后请求直接失败、不自动扣费 | 任何 Cloudflare 账号 | 无明确截止日 | 仅搜索摘要，定价页未直接打开 | 绑卡情况未核实；大陆可用性未核实 | 接入前以 Workers AI 定价页为准 |

### 1.2 免费云算力 / 云服务额度

| 福利 | 能领到什么 | 条件 | 截止 | 链接 | 能否直接领 | 需 Noah 做什么 |
|---|---|---|---|---|---|---|
| Azure for Students | $100 额度（12 个月内用完）+ 25+ 服务免费 + 65+ 始终免费服务（如 B1/B2 虚拟机各 750 小时/月）；在读可按年续订 | 年满 18 岁、全日制在读于可授予学位的高校；须学校邮箱验证学籍 | 无固定活动截止日；额度自开通起 12 个月 | 官网已打开 https://azure.microsoft.com/zh-cn/free/students | 免绑卡；桂林学校邮箱能否被微软识别未核实 | 先确认学校邮箱（向信息中心/辅导员要），再申请 |
| Google Cloud 免费试用 | 新用户 $300 欢迎赠金（90 天）+ 20+ 产品始终免费层（如 Cloud Run 每月 200 万请求、e2-micro 每月 1 台） | 从未成为 Google Cloud/Maps/Firebase 付费用户、从未注册过免费试用 | 自注册起 90 天，不可暂停/延长 | 官网文档已打开 https://docs.cloud.google.com/free/docs/free-cloud-features?hl=zh-cn | 须绑卡（仅验证，冻结 $0–$1）；2026-11-16 起注册/升级的赠金不能用于 Gemini/Vertex AI；不能给虚拟机加 GPU；大陆访问受限未核实 | 须他本人绑卡；对 Marguerite 性价比有限（不能用于 Gemini、不能加 GPU） |
| Modal Starter | 每月 $30 免费算力（CPU/GPU/内存按秒计费；约 7.6 小时 H100 或约 50 小时 T4，仅参考换算）+ 3 席位、250 容器、10 GPU 并发、1 TiB/月免费出站流量 | 注册即可，每月循环 | 无明确截止日 | 官网已打开 https://modal.com/pricing | 绑卡要求未直接核实（多处称须账上有付款方式）；Model API 的 Token 从第一次请求就计费，不在 $30 额度内 | 部署代码已备好；绑卡留到 12 月 15 日提醒后由他本人办 |
| 百度 AI Studio（进行中） | 每天 8 算力点 ≈ 16 小时 V100 16GB；新用户奖励 100 点（90 天有效） | 需实名 + 填完善信息表单 | 长期每日 | 之前已核实、路线 A 进行中 | 免绑卡，需实名 | 由他本人填完善信息表单后继续部署 |
| 百度千帆（进行中） | 新用户 17 个预置模型各 100 万 Token/3 个月，OpenAI 兼容 | 需实名认证并开通按量后付费（开通本身不付款，免费额度先抵扣） | 3 个月 | 之前已核实、路线 B 进行中 | API Key 已建；免费额度未领到，卡在实名 | 由他本人完成实名并开通按量后付费 |

### 1.3 免费 SaaS 高级档 / 开发者福利（多在 GitHub 学生包内）

| 福利 | 能领到什么 | 条件 | 截止 | 链接 | 能否直接领 | 需 Noah 做什么 |
|---|---|---|---|---|---|---|
| GitHub Student Developer Pack（总入口，最优先） | 在读期间 GitHub Pro、Copilot Student、Codespaces Pro；Azure $100；JetBrains 学生订阅每年续；Heroku $13/月×24 个月；Namecheap .me 域名 1 年 + SSL 1 年；.TECH 域名 1 年；Notion Education；1Password 2 年；MongoDB $50 + 免费认证；Sentry、BrowserStack、Termius、DataCamp、Boot.dev、FrontendMasters、Educative、Datadog、Stripe $25、Clerk 等 | 年满 13 岁、在读学位/文凭项目、有个人 GitHub 账号；凭学校邮箱或带日期的学生证/课表/成绩单/在读证明验证 | 学生验证有效期 2 年，到期重验；各合作方期限各算 | 官网已打开 https://education.github.com/pack | GitHub 侧免绑卡；大陆可用；部分合作方激活时可能另要卡 | 用桂林学校带日期证明申请，不要用旧的台湾学校信息；注意文档写明“验证按学校单独定制”，桂林校是否要求学校邮箱未核实，以表单实际要求为准 |
| JetBrains 学生包 | 全部 JetBrains IDE 学生订阅（IntelliJ IDEA Ultimate、PyCharm Professional、WebStorm、CLion、GoLand、Rider、DataGrip 等），每年续期；另有 AI Pro 试用、Academy 课程 | 全日制在读、学制 1 年以上；凭大学邮箱、ISIC/ITIC 卡或 GitHub 学生包验证 | 每次授权 1 年，在读可续；仅限非商业教育用途，不可用于商业项目 | https://www.jetbrains.com/academy/student-pack/（本次抓取仅标题，正文缺失；细节来自搜索摘要） | 搜索摘要称无需信用卡；大陆可用 | 以官网申请页实时内容为准 |
| Notion Education | Plus 档全部功能 + 更多 AI 回复、更长页面历史 | GitHub 学生验证通过后领取 | 在读期间 | https://education.github.com/pack | 免绑卡；大陆可用性未核实 | 通过学生包领取 |
| Heroku | 每月 $13 平台额度，连续 24 个月，共 $312 | GitHub 学生验证通过后领取 | 24 个月 | https://education.github.com/pack | GitHub 侧免卡；Heroku 自身激活是否需绑卡未核实 | 通过学生包领取 |
| 1Password | 免费 2 年，含开发者工具 | GitHub 学生验证 | 2 年 | https://education.github.com/pack | 包页未写绑卡要求，未核实 | 通过学生包领取 |
| MongoDB Atlas | $50 额度 + Compass、MongoDB University 及价值 $150 的免费认证 | GitHub 学生验证 | 包页未写额度有效期，未核实 | https://education.github.com/pack | 未核实 | 通过学生包领取 |
| MLH Fellowship 2027 春季班 | 12 周全远程开源项目 + 导师 + 职业培训；教育津贴仅部分项目有，金额官网未公布 | 18 岁以上、每周 20 小时、英语流利、至少熟练一门语言、能按 ET/PT/GMT/IST 在线、居住在非禁运国家；在读与非在读均可 | Spring 2027：2027-01-25 至 2027-04-16，每周一/三/五；滚动录取、“开班前几周截止”；2027-01-04 截止日仅见第三方汇总，官网打开页未写 | 官网已打开 https://fellowship.mlh.com/programs/web3-engineering | 申请免费、无需绑卡 | 地区风险：第三方称 MLH FAQ 有“为何不对印度/APAC 开放”一问，称 APAC（含中国）无对口招聘客户；但申请表又写所有地区截止 2027-01-04。冲突未在官网核实，投递前务必先发邮件 fellowship@mlh.io 确认中国大陆是否可申 |

### 1.4 三条待核实说法的结论

| 说法 | 结论 | 依据 |
|---|---|---|
| 一年 X Ultra 免费 | ❌ 假 / 无依据 | xAI 定价：Ultra $200/月，年付 $2,000/年（付 10 个月用 12 个月），不是免费一年。2024 年 X 曾给部分大号免费 Premium，那是旧事。来源：https://aistoreplus.com/en/blog/x-subscription-plans-grok-cursor-x-premium/（该文引 xAI 定价页 2026-10-22 核对）。真福利是 1 个月 X Premium（$30 档），见 MLH 一条。 |
| Manus 10 万积分 | ⭕ 部分真，但香港限定 + 已近截止，大陆基本不适用 | 香港 App Store“今日 App”活动：新老用户可领 100,000 积分，72 小时内用完；活动期 2026-12-07 09:00 至 2026-12-10 09:00 UTC；仅限香港。墨西哥同类活动已过期。来源：https://www.aipromonow.com/en/promos/manus-hong-kong-app-of-the-day-100000-credits（manus.im 官网活动页本身未打开）。不要用改区/VPN 等手段冒充香港用户领取。 |
| MLH 免费 Premium | ⭕ 部分真，但不是 Fellowship、不是 Ultra、不是一年 | 实为 MLH Global Hack Week（本期 Open Source Week）合作方福利：免费 1 个月 X Premium（$30/月档），含 Grok Build/Bot/Chat/API 及 X Premium 权益。条件：MLH 账号注册满 30 天、GitHub 绑定 MLH 满 30 天、已验证手机号、完成本期活动注册与签到；等 MLH 发“Get free partner offers”邮件，点专属链接兑换；兑换时必须绑定付款方式，首月 $0，之后 $30/月，须记得取消。截止：2026-12-10 18:00 UTC。限制：多名用户反映“+86 手机号没法用”“没收到邮件”“只优惠 33%/五折”等；Noah 若 MLH 账号是新注册的，满 30 天这一条就不满足，本期基本赶不上。来源：https://www.nodeseek.com/post-1111873-1、https://linux.do/t/topic/3317822 |

### 1.5 免费域名

> Noah 已有主域名 gxggm.com；is-a.dev 的 PR 已备好、eu.org 已申请过——这两个不重复列为新机会（见末尾新进展）。

| 机会 | 能拿到什么 | 免费期 | 续费价（坑） | 条件 | 链接 | 能否直接领 | 需 Noah 做什么 |
|---|---|---|---|---|---|---|---|
| Namecheap .me（GitHub 学生包）⭐最值得领 | 1 个 `.me` 域名 + 1 张 SSL 证书 | 均为 1 年 | ⚠️ 第 2 年起 $23.98/年（注册首年 $10.98），自动续费会直接扣；到期前不想要须手动取消/转出 | 须先通过 GitHub 学生验证 | https://education.github.com/pack；价格页 https://www.namecheap.com/domains/registration/cctld/me/ | 绑卡未核实，以结账页为准 | 先过学生验证；立即在日历上标第 11 个月取消自动续费或转出 |
| .TECH get.tech（GitHub 学生包） | 1 个标准 `.tech` 域名 | 1 年 | 未核实（第三方称约 $40+/年，该数字未核实） | 须 GitHub 学生验证 | https://education.github.com/pack | 绑卡未核实 | 通过学生包领取 |
| Name.com（GitHub 学生包） | `.live`、`.studio`、`.software`、`.app`、`.dev` 等 25+ 后缀中任选其一 | 未核实（大概率 1 年，页面没写） | 未核实 | 须 GitHub 学生验证；账户须含唯一地址，否则可能被判重复申请 | https://education.github.com/pack | 绑卡未核实 | 通过学生包领取 |
| .pp.ua（乌克兰 NIC.UA） | `名字.pp.ua`（3–63 字符） | 每次 1 年 | 注册与续费均为 0.00 ₴；但续费窗口很窄（只能到期前 60 天内续，且须重新手机激活）；过期后 28 天优先续费期，之后付费恢复 996 UAH（约 ¥170）且不保证恢复 | 官网原文“乌克兰公民与公司、其他国家居民均可注册”；须有能收短信的有效手机号，注册/续费/改资料都要在 5 天内凭短信码（或 Telegram @ppuabot）激活；WHOIS 完全公开、无隐私保护；每 30 天每手机号最多 3 个 | https://nic.ua/en/domains/.pp.ua | 绑卡说法不一：价格页未提绑卡，但帮助页称免费订单须先验证邮箱并绑一张支付卡作身份核验（不扣费），以结账页为准；+86 能否收短信未核实 | 适合实验项目，不适合做主力品牌 |
| PublicFreeSuffix | `名字.bg5.net` / `.is-a.si` / `.nastu.net` / `.us.mw` / `.fs.kg` / `.pfsdns.org` 任选其一；自带全记录类型 DNS、免费 SSL | 官网写“自 2025-01-01 上线以来一直免费；无年费、无试用期”；但 30 天内未部署内容会被回收 | $0，无续费 | ⚠️ 官网首页只写“任何有 GitHub 账号的人，注册后验证 GitHub 资料即可”；但其 GitHub README 写明 GitHub 账号须满 2 年。Noah 账号注册于 2025-08-27，到 2026-12 未满 2 年——如该条款属实，他现在领不到，须控制台实际验证时确认 | https://publicfreesuffix.org/ | 绑卡未核实；须 GitHub 验证 | 先别排期；如条款属实要到 2027-08-27 才符合 |
| js.org | `项目名.js.org` | 官网未写有效期，无年费 | $0 | 很严：页面须“与 JavaScript 有明确关联、内容充实”；仅用 JS 写了个站、个人主页/作品集会被拒，须是 JS 库、工具、文档这类 JS 生态项目。流程：先建 GitHub Pages 加 CNAME，再向 js-org/js.org 提 PR，约 24 小时生效 | https://js.org/ | 不需要绑卡 | Marguerite 如用其 JS 相关工具/文档站申请才合适，拿来做个人主页不行 |
| is-a-good.dev | `名字.is-a-good.dev` | 未核实 | 未核实 | 面向开发者；注册方式（搜索结果显示为向 is-a-good-dev/register 提 PR，另有 docs 站与 CLI）未在官网核实；另有搜索结果称“不接受 Netlify 托管的站、闲置会被清理”，同样未核实 | https://is-a-good.dev/ | 未核实 | 信息最少，排最后 |
| DigitalPlat FreeDomain | `名字.dpdns.org` / `.us.kg` / `.qzz.io` / `.xx.kg` / `.qd.je`；可接 Cloudflare 等自选 DNS | 未核实（仓库页只写“免费注册”） | 未核实 | 仓库页未写资格限制；通过其 Dashboard 注册 | https://github.com/DigitalPlatDev/FreeDomain（内含 Dashboard 链接 dash.domain.digitalplat.org，该页未打开） | 未核实；注意仓库页安全提示：旧 Telegram 账号/群已被盗号，不要信 Telegram 上的消息，只认 GitHub 仓库与 Dashboard | 实验/备用子域首选 |
| ClouDNS 免费区 | 免费 DNS 托管（不是建站主机）：1 个 DNS zone、50 条记录、每月 50 万次查询、4 台单播 DNS 服务器、1 个邮件转发、1 个动态 DNS 主机，标注“Free Forever” | 永久免费（DNS 服务本身） | $0；付费档 Premium DNS $2.95/月起（仅对照） | 邮箱注册即可；免费后缀具体是哪两个（第三方称 2026 年仍是 `.abrdns.com` 与 `.cloud-ip.cc`，且会轮换）未在官网首页核实，以建 zone 时下拉框为准 | https://www.cloudns.net/ | 绑卡未核实 | 免费 DNS 托管用，不直接给域名 |
| Hostinger / Bluehost / Squarespace / Wix 等“买 hosting 送首年域名” | 买年付 hosting 或建站套餐，送 1 个标准域名（.com 等）首年免费 | 仅首年 1 年 | ⚠️ 续费：Hostinger .com $19.99/年、Bluehost $23.99/年、Squarespace $20/年、GoDaddy/HostGator $22.99/年（来自 Namechk 对比页 2026-10 核价，非各家官网价目页）；hosting 本身才是大头（Hostinger Premium $2.49/月须一次付 48 个月，续费 $10.99/月；Bluehost $3.99/月 36 个月，续费 $9.99/月） | 须付费购买对应套餐；Bluehost 须 90 天内领取、Wix 须 60 天内兑换，逾期作废 | https://www.namechk.com/domain-names/free/（对比页；各家官网价目页未逐一打开） | 须绑卡；大陆用户是否支持国内卡/支付宝未核实 | 别碰：域名“免费”约值 $11–13，hosting 才是大头；Noah 已有服务器，只为域名买 hosting 是亏的 |
| Gravatar 自定义域名 | 1 个自定义域名（如 `名字.link`），指向 Gravatar 个人资料页，可作 Bluesky 用户名；含免费 SSL | 首年免费 | 未核实（官网只写“之后按标准续费价”，该页未打开；第三方称约 $9+/年起，未核实） | 有 Gravatar 账号即可；每人每资料限 1 个；官网明确“暂不支持接入已在别处注册的域名”“域名可随时转出” | https://gravatar.com/custom-domains | 绑卡未核实 | 关键限制：只能展示 Gravatar 个人主页，不能指向自己的网站/服务器（第三方核查称免费域名无 DNS 管理，官网页未写此条，标记为未核实但高度可能）——对 Marguerite 项目本身无用，只适合个人名片 |

**域名类已排除 / 新进展：**
- **Freenom（.tk/.ml/.ga/.cf/.gq）：已死。** 2023 年 3 月停新注册，2024 年 2 月退出域名业务，不要再找。
- **eu.org：新进展，非新机会。** 官网 https://nic.eu.org/ 仍可访问，仍写“自 1996 年免费”。但第三方追踪站 2026-12-03 复核后已将其从“可领”列表移入归档：2023 年之后除偶尔清积压外基本不再批新申请，等待以月/年计、无法规划。Noah 之前已申请过，无需重申；不要对它抱时间预期。
- **is-a.dev：** 官网 https://is-a.dev/ 正常，仍免费，另新推 `.is-a.bot` 子域——按要求不作新机会展开，Noah 的 PR 已备好，走原计划即可。

**域名排序建议：** 1）最值得领：GitHub 学生包 Namecheap `.me`（唯一真顶级域，但第 11 个月记得取消自动续费或转出）；2）次选：`.pp.ua`（注册续费真 $0，代价是手机号激活、WHOIS 公开、续费窗口窄，适合实验项目）；3）实验/备用子域：DigitalPlat > js.org（仅限 JS 生态项目）> is-a-good.dev（信息最少）；4）PublicFreeSuffix 先别排期（GitHub 满 2 年条款如属实，要到 2027-08-27）；5）别碰：为拿域名买 hosting；Gravatar 域名只能做个人名片。

### 1.6 薅羊毛优先级（仅基于已核实内容）

1. **先办 GitHub 学生包**（用桂林学校带日期证明）→ 顺手领 JetBrains、Copilot、Azure $100、Notion、Heroku、Namecheap `.me`。
2. **再办 Azure for Students $100**（免绑卡，12 个月）与**阿里云百炼学生 ¥300**（需实名+学信网）。
3. **日常开发 API 兜底**：智谱 Flash + 硅基流动 9B 以下免费区（大陆直连），Groq/Cloudflare 作海外补充——但后两者官网页本次未直接打开，接入前以官网限流页为准。
4. **Modal $30/月**可作 GPU 备用，但须先确认绑卡要求与本人国际卡情况；Google Cloud $300 须绑卡且不能用于 Gemini/Vertex AI、不能加 GPU，性价比对 Marguerite 有限。
5. **三条说法**：X Ultra 一年免费是假的；Manus 10 万是香港限定且将过期；MLH 免费 Premium 是 1 个月 $30 档、需满 30 天+绑支付方式，本期 Noah 大概率赶不上，勿为此去刷号/改区/借手机号。

---

## 二、Marguerite 优化启示方案

> 来源：12 个开源仓库，全部已实际打开 README 核实。局限：本次未能直接打开 X（x.com）时间线，帖子层面的发现来自网页搜索结果，结论以仓库 README 为准；其中几个仓库非常新（2026 年 8–12 月创建、个位数 Star），质量与维护持续性未经长期验证，已标注。
> 许可红线：MIT/Apache-2.0 的项目可自由学、自由改；FFMontage（GPL-3.0）与 Cherry Studio（AGPL-3.0）只学设计、不搬代码进闭源发行；ghostcut-ai 许可证未核实，引用前先确认。

### 2.1 视频模式

**启示 1：视频 Agent 接口按“理解→计划→验证→渲染”四步做，返回结构化 JSON，不要让模型直接拼 FFmpeg 命令**
- 来源：https://github.com/jdilla1277/moviestar（Apache-2.0；AI Agent 专用剪辑 CLI，Python + FFmpeg）
- 做法：Agent 交互循环四步——理解（加载视频、转写语音、按需看帧）→ 编辑（按 transcript 或时间码找片段，建非破坏性编辑计划）→ 验证（校验 spec、看单帧截图、试运行导出）→ 渲染（从验证过的计划导出），每一步返回结构化 JSON；编辑计划是非破坏性的（可检查、可撤销、可重渲染）；渲染是确定性的（同样输入+同样计划=同样输出，渲染路径里没有隐藏模型调用、没有随机性）。这正是 Marguerite“脚本→分镜→镜头生成→剪辑”工业级画布缺的那层：一个确定性的、可审的编辑计划对象。另抄它的 `doctor` 自检命令：视频模式启动时自检 FFmpeg/模型/依赖，缺什么一次性报清；“渲染前先验”做成产品交互：先出单帧截图/试运行给用户确认，再全量渲染。

**启示 2：在 Agent 意图与 FFmpeg 命令之间加一层声明式时间线 AST/DAG，可校验、可可视化、可 dry-run**
- 来源：https://github.com/farshidrezaei/vidonex（MIT；Go 声明式视频合成引擎 + 桌面 Studio）
- 做法：视频合成当成编译问题——AST → DAG → 优化 Pass → FFmpeg 命令；用有理数做时间数学（零帧漂移）；类型安全的 DAG 与流校验，提前拦住滤镜图 pad 不匹配这类错；YAML 声明式工程文件可作为 Marguerite 视频项目的保存格式（脚本→分镜→镜头→时间线全部落成一份可版本管理、可复用的 YAML）；`--dry-run` 只看编译出的 FFmpeg 命令不渲染；实时 Mermaid DAG 流程图检查器把“剪辑计划”以图形方式展示给用户。它的“同一引擎三种形态”（SDK/CLI/桌面）对应 Marguerite 的桌面端 + MCP + 云端渲染，架构上可参考。

**启示 3：视频后期产品形态对标 Tauri 2 + 内置 FFmpeg + 内置 MCP Server + 沙箱插件**
- 来源：https://github.com/IsselSaizo/FFMontage（GPL-3.0；4 Star，2026-10-26 创建，v0.6.0 Beta——只学设计、不搬代码）
- 做法：桌面端内置 MCP，Agent 通过工具调剪辑而不是拼命令；插件就是一个带 `plugin.json` 的文件夹，跑在无文件/FFmpeg 访问权的 iframe 沙箱里，特效用声明式描述 FFmpeg 滤镜，只有白名单滤镜能通过，Rust 再校验一次完整滤镜图；安装前展示权限、从 GitHub 安装时校验 SHA-256；连内置特效自己也是走同一套插件 API 的 `core` 插件（skillsHub/插件市场的安全模型可参照）。另抄两条硬性规则写进视频模式：“导出永远用原始文件、代理只用于预览”、“导出命令先校验再执行、日志留底”。细节可学：blade、ripple/roll/slip/slide 四种修剪、JKL 穿梭、磁吸时间线、In/Out 点、多时间线（Episodes）、`silencedetect` 一键切静音段、两遍响度归一化（-14/-16/-23 LUFS）、快捷键预设（Premiere/DaVinci/CapCut 三套）。

**启示 4：自动粗剪按“索引→决策→确定性渲染”三段式做，B-roll 匹配分三档、加防重复规则**
- 来源：https://github.com/himuvai47/ghostcut-ai（许可证未核实；3 Star，仅 2 次提交——只借鉴思路，不直接依赖）
- 做法：Agent 1 素材索引（本地视觉模型 Qwen2.5-VL 7B 看素材、镜头检测、抽代表帧、建 JSONL/SQLite 可搜索索引，含人脸元数据 `no_face`/`face_visible`/`uncertain`）→ Agent 2 剪辑决策（Whisper 对齐旁白、定视觉节拍、语义检索配 B-roll、生成 `timeline.json`）→ Agent 3 渲染（纯 FFmpeg、确定性、不用模型，GPU 检测、失败回 CPU、中间缓存、成片 QC 与时长校验）。B-roll 匹配三档：Literal（必须精确的画面）、Thematic（大致相关即可）、Brand Filler（旁白太抽象时用同品牌/同主题的好看空镜填，不硬配错画面）；防重复机制（精确复用、邻近源片段、语义近重复、源视频轮换、视觉家族复用）；素材索引一次建成可复用，不用每支视频重分析；全程本地（Ollama + Qwen + nomic-embed-text + whisper.cpp + FFmpeg），素材不出本机。这套“三档 B-roll 匹配与防重复规则”是 Marguerite“脚本→分镜→镜头”链路里“选镜头”这一步最缺的编辑逻辑；人脸元数据对口播/解说类视频有用。

### 2.2 编程模式

**启示 5：编程模式核心工作流按 spec 五阶段 + 人工确认门设计——这就是“协作方舟”的执行骨架**
- 来源：https://github.com/kevinlin/skills（MIT；5 Star，很新；11 个技能覆盖软件交付全生命周期）
- 做法：`spec-coding` 五阶段 spec 驱动开发（确认目标 → 写 EARS 格式需求 → 设计文档 → 任务规划 → 逐个执行），每阶段之间有人类确认门，Agent 不能自己跑完；产出物固定落到 `docs/specs/{feature}/`，成为后续技能的输入。另抄：`spec-lint`/`spec-compact` 一对“文档保鲜”技能——lint 检查孤儿 spec、死链、命名漂移、过期 TODO，核心是反向一致性（设计是否还覆盖需求、计划是否还覆盖设计），可做成 Marguerite 的“项目健康度”功能定期扫一遍；compact 在交付后把实施细节剥掉，只留 durable 的决策与上下文。`meeting-recap`（本地转写+说话人分离做会议纪要，独立 verifier 子 Agent 逐条核对再发布）可做进办公模式。技能统一结构（`SKILL.md` + `references/` + `agents/` + `scripts/`，frontmatter 声明 `version`，`versions.json` 集中管版本）可作为 skillsHub 的上架规范模板。

**启示 6：给用户项目“一键装规则”——AGENTS.md 为唯一 canonical 源，其他文件由它生成，从根上防漂移**
- 来源：https://github.com/Shreyash-Ghatage/awesome-agentic-AI-coding-template（MIT；3 Star；多 Agent 编码规则模板）
- 做法：同一套规则同步生成给 Claude Code（`CLAUDE.md` + `.claude/rules/` + subagents + skills）、Copilot（`.github/copilot-instructions.md` + prompts + 按路径 scoped 的 instructions）、Cursor/Codex（`AGENTS.md`）、Kilo Code、Gemini/Antigravity（`GEMINI.md` + `.agent/rules/` + workflows），AGENTS.md 为 canonical 文件，其他是它的指针，避免多份拷贝漂移。规则分层：常驻指令 + 路径级规则（只在相关文件进上下文时加载）+ 技能（16 个：brainstorming、systematic-debugging、qa-audit、doc-audit、feature-delivery、release-readiness、hotfix、skill-creator……）+ 工作流 + Git hooks 质量门（pre-commit/commit-msg）。防漂移工具链：`[FILL:]` 占位符标记所有定制点（grep 可扫）；`project-context.json` 做 canonical 项目元数据，`check-agent-context-sync.py` 校验四个 Agent 指令文件里关键值一致；`check-all.sh` 一键跑全部检查；`setup-repo` 技能可让 Agent 读代码库后自动填好全部 8 个指令文件。它的 16 个技能清单（特别是 `qa-audit` 九阶段安全+稳健审计、`doc-audit` 文档漂移检测、`release-readiness` 发布门禁）可直接丰富 Marguerite 编程模式的预置技能。

**启示 7：本地用量统计做进设置页——token 与费用全程本地、不上传**
- 来源：https://github.com/kevinlin/skills（同上；`agent-insights` 与 `agent-cost`）
- 做法：本地扫描 Claude Code/Copilot/Cursor/Codex 等的会话日志，生成 HTML 使用报告和按 API 价折算的成本报告，全程本地、不上传。Marguerite 设置页加一页用量统计：用户能看到自己各模型花了多少 token、多少钱，且数据不出本机。

### 2.3 办公模式

**启示 8：办公技能按 Tier 0 基础能力 + Tier 1 应用技能分层；PPT 流水线照搬“统一入口 → 强制大纲 → 多出口 → VLM 质检”**
- 来源：https://github.com/OpenSenseNova/SenseNova-Skills（MIT；6149 Star；商汤开源办公技能库，Marguerite 办公模式最接近的参照）
- 做法：Tier 0 是基础能力（如 `sn-image-base`：文生图、改图、识图、文本优化，统一走 `sn_agent_runner.py`），Tier 1 是应用技能（如 `sn-infographic` 调用 Tier 0 组合出成品），基础能力可复用、可组合——不要把所有逻辑塞进一个大技能。PPT 是三条流水线：`sn-ppt-entry` 统一入口（解析 PDF/DOCX/MD/TXT，产出 `task_pack.json` + `info_pack.json` 分发）→ `sn-ppt-story` 强制先出可编辑的 `outline.md`（明确规定“不可跳过、不可手写”）→ 三种出口模式：标准模式（样式规范→大纲→素材规划→VLM 质检→逐页 HTML→审阅→导出 PPTX）、dazzle 动态模式（单文件 1280×720 动态 HTML 演讲稿）、creative 模式（每页一张 16:9 全页 PNG 再拼 PPTX）；另有 `sn-ppt-doctor`（只报告环境问题、不写配置）与 `sn-ppt-workbench`（浏览器里可视化微调已生成的 HTML 演讲稿，不直接改源文件）——用户改 PPT 不应只靠对话。信息图技能 `sn-infographic`：87 种布局 × 66 种风格可选，VLM 打分 + 多轮生成 + 质量排序。Excel 技能很工程化：`sn-da-excel-workflow` 多表读取、超 1 万行自动转 Parquet、清洗、跨表聚合；`sn-da-large-file-analysis` 用流式读（openpyxl read_only + iter_rows）处理大文件。`Proactive Agent` 技能（2026-10-09 新增）接 OpenClaw Gateway，被接受的建议在原会话继续执行——不是一次性问答，而是持续跟进项目的 Agent。`sn-image-to-layers`（把一张图拆成可编辑图层+合成预览，还能导出可编辑 PPTX）是差异化亮点，可列为后续技能。注意成本：技能代码 MIT 开源可学，但它默认调 SenseNova 模型 API（要 Key、要付费），Marguerite 借鉴架构即可，底层模型保持 BYOK/可换。

### 2.4 Mallow（桌宠与交互）

**启示 9：每次任务结束出一份一屏报告（做完没、要你点什么、欠了什么债、能不能关），而不是甩一堆日志**
- 来源：https://github.com/kharmanskyi/open-steps（MIT；795 Star，含中文 README；8 个面向非技术用户的“白话技能包”）
- 做法：8 个技能成闭环：`os-whats-next`（从已验证事项里挑下一件）→ `os-step-by-step`（把需要用户动手的事写成编号步骤，Agent 先自己试完，只问真正需要人的）→ `os-done-or-not`（一屏报告：做完没、要你做什么、新增了什么技术债、能不能关掉）→ `os-check-work`（不信任别的会话的报告，逐条对着实际核查）→ `os-what-could-go-wrong`（预演失败：假设决策已失败倒推原因，用没参与过的全新 Agent 做）→ `os-say-simple`（把任何工程黑话重写成白话，坏消息单独成行不藏段落里）→ `os-big-picture`（维护一份 `BIG-PICTURE.md`：产品是什么、每个功能做到哪、哪些没人用了、排队事项是什么，还能按你确认后开 ticket）。这是 Marguerite 最该抄的一个：Noah 的用户群很多是非技术用户，桌面端每次任务结束都应出一份 `os-done-or-not` 式的一屏报告。把 `os-what-could-go-wrong`（预演失败）做成 Marguerite 在执行删除、购买、发版、迁移等不可逆操作前的强制关卡。`os-big-picture` 的 `BIG-PICTURE.md` 思想可直接用于 Marguerite 的项目记忆：每个项目一份“现状总览”常驻文件，Agent 每会话先读它再动手，解决“换会话就失忆”。Hooks 机制：会话开始时自动注入路由表和上一份报告，会话结束有真实工作时自动索要报告——“做完自动汇报”不是靠提示词而是靠钩子保证。

**启示 10：Mallow 的性格、说话方式、桌宠行为写成一份可版本管理的人格文件，而不是散在代码里**
- 来源：https://github.com/openclaw/openclaw（MIT；约 395,915 Star；见 2.6）
- 做法：仓库自带 `soul.md`（助手人格文件）。Mallow 同理：一份人格文件管性格、语气、桌宠行为与各状态台词，改性格只改文件、可版本管理、可随主题切换。

**启示 11：桌面端交互补 Quick Assistant 浮窗与主题市场**
- 来源：https://github.com/CherryHQ/cherry-studio（AGPL-3.0；54,278 Star；见 2.6，只学设计、不搬代码）
- 做法：Quick Assistant（快速助手浮窗）、多标签页与分离窗口、窗口置顶、划词翻译、浅色/深色主题 + 自定义 CSS、主题市场（社区主题）。其中 Quick Assistant 与主题市场最贴合 Mallow 桌宠的气质。

### 2.5 skillsHub / MCP（技能市场与插件机制）

**启示 12：skillsHub 的目录模型照抄三档来源 + 瘦身预设 + 安装前扫描 + 版本钉死**
- 来源：https://github.com/beginwithu/agent-skills（MIT；创建于 2026-12-01，13 Star，43 次提交——很新，质量未验证）
- 做法：从 37 个 MIT/Apache-2.0 仓库收集 1148 个可安装的 `SKILL.md`，附可搜索网页目录与 `CATALOG.md`，覆盖 Claude Code、Cursor、Codex、Gemini CLI、Antigravity。每个技能分 `official`（微软、Cloudflare、Stripe、Supabase 等厂商仓库）、`curated`、`community` 三档来源，来源、同步日期、上游 commit SHA 钉死在 `manifest.json`/`SOURCES.md`，可溯源、可更新；技能分三档来源 + 每个技能标体积（行数/KiB）、是否含可执行脚本、来源与同步时间——这是 skillsHub 从“堆列表”升级为“可信市场”的关键字段。“瘦身预设”设计：不建议全量安装，而是 4–6 个技能一组的小预设（如 `preset-core-swe`），并明确写出“超过 10 个激活技能会撑爆上下文、描述互相抢触发优先级”；给 Marguerite 的视频/编程/办公三个模式各做一个 4–6 技能的官方预设，一键装、避免上下文爆炸。安全机制：`scripts/validate-skills.py` 在每次提交时做静态检查——YAML frontmatter 解析、LICENSE 核对、拒绝 symlink、5 MiB 上限、Python AST 扫描 `eval`/`os.system`/`pickle` 等危险调用、扫描隐藏 Unicode 与提示词注入字符串；安装器支持 `--info` 预览技能体积/重叠警告/自带脚本、支持 `--status` 查漂移、`--update` 刷新。把这套 validate 思路搬进 skillsHub 审核流水线，并给每个技能一个“已扫描”徽章。

**启示 13：预置 MCP 目录的选品池与分类法直接用策展清单；补 MCP 可视化管理页与多 MCP 聚合入口**
- 来源：https://github.com/metatool-ai/awesome-mcp-servers（MIT；注意：这是 fork，本页显示仅 7 Star，权威上游未核实，引用时以清单内容为准）
- 做法：按 30+ 类别组织、每条标注语言（Python/TypeScript/Go/Rust/C#/Java）、范围（云端/本地）、操作系统（macOS/Windows/Linux）、是否官方实现，一眼能判断“能不能在 Marguerite 桌面端跑”——是 Marguerite 预置 MCP 目录最省事的骨架。优先从中挑视频（`burningion/video-editing-mcp`、`samuelgursky/davinci-resolve-mcp`）、编码（`oraios/serena` 基于语言服务器的符号化编码 Agent、`wonderwhy-er/DesktopCommanderMCP`）、中文生态（`34892002/bilibili-mcp-js` B 站搜索 MCP）三类补齐；另有 `microsoft/playwright-mcp`（官方浏览器自动化）、聚合器 `PipedreamHQ/pipedream`（2500+ API）。清单里 `MetaMCP`（带 GUI 的 MCP 连接管理）与 `pluggedin-mcp-proxy`（多 MCP 合并为一个接口 + 调试 playground）提示了 Marguerite 该补的两个能力：MCP 连接的可视化管理页，以及多 MCP 聚合为一个入口（避免每个 Server 各自配置）。注意：清单内各条目未逐个打开核实其各自仓库。

**启示 14：插件沙箱模型——声明式特效 + 白名单滤镜 + 安装前亮权限 + SHA-256 校验**
- 来源：https://github.com/IsselSaizo/FFMontage（同 2.1 启示 3；GPL-3.0，只学设计）
- 做法：见启示 3 的插件系统设计。skillsHub/插件市场的安全模型可参照：声明式能力描述 + 白名单 + 安装前展示权限 + 从 GitHub 安装时校验 SHA-256；连内置能力自己也走同一套插件 API。

### 2.6 通用架构与桌面端

**启示 15：架构对标本地 Gateway + 可插拔模型 + tools/skills/plugins 三层扩展；三模式做成 Gateway 之上的模式插件**
- 来源：https://github.com/openclaw/openclaw（MIT；约 395,915 Star，83,128 Fork，139,108 次提交；由独立非营利基金会管理，无付费层、无托管服务、无代币）
- 做法：一个本地 Gateway 是会话、工具、事件、渠道连接的控制面；Control UI、CLI、TUI 都连它；同一套 Gateway 在笔记本上是个人助手、在服务器上是多人部署，区别只在配置不在代码。架构原则写进文档：受信 Gateway、不可信执行、策略由代码强制；模型与 Agent 框架（Claude、Codex、本地模型）都是可插拔插件，换模型不用改其他东西。扩展分三层：tools、skills、plugins，并有官方市场 ClawHub 分发；新能力“通常属于插件”，而不是塞进核心。安全与隐私是产品特性：状态、记忆、凭据全在用户硬件上；DM 渠道默认陌生人需配对批准；工具默认在宿主上跑，沙箱需显式配置；更新检查与匿名统计可关，且文档写明“发了什么、怎么关”。Marguerite 的三模式（视频/编程/办公）可做成 Gateway 之上的模式插件，而非三个独立应用。安全叙事值得学：把“数据不出本机、凭据本地存、不可逆操作要配对/批准、遥测可关且写明发了什么”写进产品文档与设置页，这是独立开发者建立信任最便宜的方式。注意体量：139K 提交的 monorepo 是多年社区积累，Marguerite 不应照搬规模，只取架构分层。

**启示 16：桌面端交互对标清单——Agent 独立工作区、定时任务、Quick Assistant、本地知识库、多模型同屏对比**
- 来源：https://github.com/CherryHQ/cherry-studio（AGPL-3.0；54,278 Star，5,350 Fork，11,482 次提交，300 个 Release；只学交互与功能边界，不搬代码）
- 做法：Agent 是“一等公民”：每个 Agent 有自己的指令、工作区、模型、工具权限；能操作文件、跑命令、用浏览器与电脑自动化工具；可定时运行、可接消息平台。知识库做得很完整：本地从文件/文件夹/网页建库，支持 PDF、Office 文档、图片、OCR，检索结果可用于对话与 Agent 工作流；对话历史与知识库存本机，支持本地与 WebDAV 备份——知识库是 Marguerite 办公模式缺的一块，可直接对标它的功能边界。桌面体验细节：多标签页与分离窗口、窗口置顶、Quick Assistant 浮窗、划词翻译、浅色/深色主题 + 自定义 CSS、主题市场。模型层中立：接 OpenAI、Anthropic、Gemini 等云厂商，也接 Ollama/LM Studio 本地模型；多模型同屏对比回答；富文本渲染（Markdown、代码高亮、公式、Mermaid 图、对话导出）。另有 Mini Apps（用网页工具）、Unified Gateway（把配置好的模型开放给其他应用）。且它是中国团队做的产品，中文文档完善，对大陆用户习惯的覆盖（如微信生态、中文 OCR）值得留意。

**综合优先级（按落地价值排序）：**
1. 最优先抄：`open-steps` 的任务结束一屏报告 + `os-what-could-go-wrong` 不可逆操作预演；`kevinlin/skills` 的 spec 五阶段+人工确认门（即“协作方舟”的执行骨架）；`SenseNova-Skills` 的 Tier 0/Tier 1 分层与 PPT 三段流水线（办公模式）。
2. 视频模式：接口层学 `moviestar`（结构化 JSON 工具 + 非破坏性编辑计划 + 渲染前验证），合成层学 `vidonex`（声明式 AST/DAG + dry-run），产品形态学 `FFMontage`（Tauri + 内置 FFmpeg + 内置 MCP + 沙箱插件），自动粗剪学 `ghostcut-ai`（索引→决策→确定性渲染，三档 B-roll 匹配）。
3. 技能市场：目录与安全模型学 `beginwithu/agent-skills`（三档来源、瘦身预设、安装前扫描、版本钉死）；上架规范学 `kevinlin/skills`（统一目录结构 + 版本声明）；规则模板学 `awesome-agentic-AI-coding-template`（AGENTS.md 为唯一源 + 一致性校验）。
4. 桌面端与 MCP：架构对标 `openclaw`（本地 Gateway + 可插拔模型 + 三层扩展），交互对标 `cherry-studio`（Agent 工作区、Quick Assistant、主题市场、本地知识库），MCP 选品池用 `awesome-mcp-servers` 的分类法。
5. 许可红线：MIT/Apache-2.0 的 8 个可自由学、自由改；FFMontage（GPL-3.0）与 Cherry Studio（AGPL-3.0）只学设计、不搬代码；ghostcut-ai 许可证未核实，引用前先确认。

---

## 三、未核实 / 待确认事项

### 3.1 福利类（领用前须以官网实时页面为准）

- 智谱 BigModel、硅基流动、Groq、Cloudflare Workers AI 的官网定价/限流页本次未直接打开，额度与免费模型清单以官网为准。
- 阿里云百炼 ¥300 学生抵扣金：来源是阿里云开发者社区用户投稿（2026-12-03），非阿里云官网活动页本身；¥300 能否抵百炼以结算页实际勾选为准。
- JetBrains 学生包官网页本次抓取仅标题、正文缺失，细节来自搜索摘要；以官网申请页实时内容为准。
- MLH Fellowship：2027-01-04 截止日仅见第三方汇总，官网打开页未写；APAC（含中国）是否可申存在冲突说法，未在官网 FAQ 页直接核实——投递前务必先发邮件 fellowship@mlh.io 确认。
- MLH 免费 Premium：Noah 的 MLH 账号注册时间未知（是否满 30 天）；+86 手机号可用性多用户反映有问题。
- Manus 10 万积分：manus.im 官网活动页本身未打开，官方领取条件、是否需香港 App Store 账号未核实；且活动至 2026-12-10 09:00 UTC 截止，时间已过/将过。
- GitHub 学生验证：桂林信息科技学院是否属于“须用学校邮箱”的情况未核实，以表单实际要求为准；Azure for Students 的学校邮箱识别同样未核实。
- Modal 绑卡要求未直接核实（官网定价页打开文本未写，多处称须账上有付款方式）；Google Cloud 免费试用大陆访问受限未核实。
- X Ultra 一年免费：无官方依据，已判定为假；不要再追。

### 3.2 域名类

- .TECH、Name.com 的续费价与免费期未核实；Namecheap `.me` 领免费是否要绑卡未核实。
- .pp.ua：+86 手机号能否收短信未核实；免费订单是否真要绑卡以结账页为准（价格页与帮助页说法不一）。
- PublicFreeSuffix：GitHub 账号须满 2 年的条款来自其 README（本次未直接打开该仓库页），官网首页只说有 GitHub 账号即可——以控制台实际验证为准。
- is-a-good.dev：免费期、注册细则未核实；DigitalPlat FreeDomain：有效期/续费未核实；ClouDNS 免费后缀是哪两个未在官网核实；Gravatar 自定义域名续费价与“无 DNS 管理只能指 Gravatar 主页”的限制未在官网核实。
- eu.org：第三方追踪站称 2023 年后基本不再批新申请，Noah 之前已申请过，无需重申。

### 3.3 开源项目类

- 本次未能直接打开 X（x.com）时间线，帖子层面的发现来自网页搜索结果，结论以仓库 README 为准；X 上可能还有更多优质项目未覆盖。
- 很新的小仓库质量与维护持续性未经长期验证：beginwithu/agent-skills（2026-12-01 创建，13 Star）、FFMontage（4 Star，2026-10-26 创建）、ghostcut-ai（3 Star，仅 2 次提交）、kevinlin/skills（5 Star，很新）、awesome-agentic-AI-coding-template（3 Star）。
- ghostcut-ai 许可证未在 README 顶部标明，引用前需确认。
- metatool-ai/awesome-mcp-servers 是 fork（本页仅 7 Star），权威上游归属未核实；清单内各 MCP 条目未逐个打开核实其各自仓库。
- 搜索结果中见到但未核实、未列入正文：`zhuyansen/geo-seo-skills`（GEO/SEO 技能）、`tolkonepiu/best-of-mcp-servers`（560 个 MCP 的排名清单）、`zidongliu11` 的中国企业办公 Agent Skills（数电票解析+飞书/钉钉/企微推送，掘金文章中链接被截断未获完整地址）。

### 3.4 其他待 Noah 定的事

- 本文档只做研究和整理，未提交任何表单、未注册任何账号。领取步骤等 Noah 看完清单再定；绑卡/实名/手机号类操作一律由他本人办。
- GitHub 学生包是总入口，建议最先办；办之前先确认桂林学校带日期证明文件（学生证/在读证明/课表/成绩单）已备好，不要用旧的台湾学校信息。
- 两个开源计划申请（Grok for Builders、OpenAI Codex for OSS）已提交，正在等审核结果，每日早上查邮箱盯守；Claude for OSS 未交成、Vercel 申请已关闭（见另行汇报）。

---

## 附：本次实际打开过的链接

**福利类（12 个）：** https://education.github.com/pack 、https://azure.microsoft.com/zh-cn/free/students 、https://docs.cloud.google.com/free/docs/free-cloud-features?hl=zh-cn 、https://modal.com/pricing 、https://www.jetbrains.com/academy/student-pack/（仅标题）、https://developer.aliyun.com/article/1793153 、https://juejin.cn/post/7712288731890679862 、https://fellowship.mlh.com/programs/web3-engineering 、https://aistoreplus.com/en/blog/x-subscription-plans-grok-cursor-x-premium/ 、https://www.aipromonow.com/en/promos/manus-hong-kong-app-of-the-day-100000-credits 、https://www.nodeseek.com/post-1111873-1 、https://linux.do/t/topic/3317822

**域名类（14 个）：** https://education.github.com/pack 、https://docs.github.com/en/education/about-github-education/github-education-for-students/apply-to-github-education-as-a-student 、https://www.namecheap.com/domains/registration/cctld/me/ 、https://publicfreesuffix.org/ 、https://js.org/ 、https://is-a.dev/ 、https://is-a-good.dev/ 、https://github.com/DigitalPlatDev/FreeDomain 、https://nic.ua/en/domains/.pp.ua 、https://nic.eu.org/ 、https://bricksub.com/en/d/eu-org-free-domain/ 、https://www.cloudns.net/ 、https://gravatar.com/custom-domains 、https://www.namechk.com/domain-names/free/

**开源项目类（12 个）：** https://github.com/beginwithu/agent-skills 、https://github.com/kharmanskyi/open-steps 、https://github.com/kevinlin/skills 、https://github.com/OpenSenseNova/SenseNova-Skills 、https://github.com/IsselSaizo/FFMontage 、https://github.com/jdilla1277/moviestar 、https://github.com/farshidrezaei/vidonex 、https://github.com/himuvai47/ghostcut-ai 、https://github.com/Shreyash-Ghatage/awesome-agentic-AI-coding-template 、https://github.com/openclaw/openclaw 、https://github.com/CherryHQ/cherry-studio 、https://github.com/metatool-ai/awesome-mcp-servers

---

## 补充调研（2026-12-09 晚）：按主题方向

> 方法与口径：Noah 按 8 个方向 + 新增第 9 方向指定调研；截图线索优先核实。每个项目标注核实方式：“已打开 README 核实”= 实际打开过仓库/官网；“搜索结果核实”= 只在搜索结果或转载中见到，未直接打开原文；“未核实/未找到”= 明确写出，不编。Star 数为 2026-12-09 打开时页面数字。
> 许可红线补充：n8n 是 fair-code（非 OSI 开源许可），只学思路、不搬代码；context-mode 是 ELv2（非 OSI），插件免费、托管服务付费；dinggao 免费 12 件称 MIT，但仓库元数据显示 Other，以仓库内 LICENSE 文件文本为准。

### 方向一：智能体约束

**karpathy/autoresearch**（MIT，101,767 Star，已打开 README 核实）——https://github.com/karpathy/autoresearch
让 AI 智能体在一块 GPU 上自主做 LLM 训练研究：给它一个精简版单 GPU nanochat 训练实现，让它通宵改代码、训练、看结果。核心机制只有 3 个文件：`prepare.py`（固定不改）、`train.py`（智能体唯一可改的文件）、`program.md`（人写的智能体指令，相当于轻量 skill）。每次训练固定 5 分钟，以验证集 `val_bpb` 为唯一指标，变好就留、变差就扔，约每小时 12 次实验。README 明确说这不是通用“打分表”框架，而是针对训练实验的闭环。
对 Marguerite 的启示：落到通用架构 / 协作方舟。可借鉴“单文件可改 + 单一指标 + 固定预算 + 留/扔”的实验闭环，做 Marguerite 智能体的自我改进与评估 harness：让智能体改某模块后跑固定测试/指标，达标才保留，比无约束自由改代码安全得多。

**addyosmani/agent-skills**（MIT，123,723 Star，已打开 README 核实）——https://github.com/addyosmani/agent-skills
给 AI 编程智能体用的生产级工程 skill 包，把资深工程师的工作流与质量关写成智能体能稳定执行的步骤。共 26 个 skill，覆盖完整生命周期 DEFINE → PLAN → BUILD → VERIFY → REVIEW → SHIP，配 10 条斜杠命令。关键是两道“自我怀疑”关：`doubt-driven-development`（CLAIM → EXTRACT → DOUBT → RECONCILE → STOP，对每个非 trivial 决策做对抗性复核）和 `constraint-driven-development`（先定质量基线写进 CONSTRAINTS.md，并抓智能体为求变绿而静默检查、跳过测试的行为），另有 TDD、代码评审、上下文工程等 skill。
对 Marguerite 的启示：落到通用架构 / 协作方舟 / 编程。这是最缺的一环：先写 spec 再写代码、每步可验证、合入前过评审关。两道自我怀疑关可直接做成 Marguerite 内置默认工作流，防止智能体自信地交付错误或未完成的功能——与 Noah“绝不伪装完成”的质量门完全同构。

**google-gemini/demolab 的 deep-research**（Apache-2.0，6,169 Star，已打开 README 核实）——https://github.com/google-gemini/demolab
并行派多个子智能体独立搜索、核查一手来源、合成带引用的报告，盲测中评委 90% 以上更喜欢带该 skill 的输出。注意截图说的“多个 AI 同时开工、互相核对”只对应其中 `deep-research` 一个 skill，不是整个仓库（全库只有 3 个 skill）。
对 Marguerite 的启示：落到办公 / 编程。并行子智能体 + 事实核对可做办公模式深度研究与编程模式调研的模板；“正确但没用”的答案要被事实核对与引用要求拦下。

### 方向二：工程

**mksglu/context-mode**（ELv2，非 OSI 开源许可，35,281 Star，已打开 README 核实）——https://github.com/mksglu/context-mode
本地插件，把工具输出挡在编程智能体的上下文窗口之外，支持 Claude Code、Codex、Gemini CLI 等 11 个智能体，零遥测、数据只存本机。机制：Hook 在工具执行前拦截大输出（如超 16,384 B 的整文件读取、curl、WebFetch），改走沙箱里的 `ctx_execute`（智能体写一小段脚本在沙箱里读数据，只有脚本打印的结果进上下文）；完整输出分块存入本机 SQLite FTS5 索引，用 `ctx_search`（BM25 + RRF 融合）按需取回。基准：在 ≥10 KB 的 36 行样本上，中位节省 99.4% 的上下文字节；长会话压缩后用 ≤2,048 B 快照 + `ctx_resume` 恢复。注意它与“帮你记住项目上下文”是两回事：记忆靠 Gateway Memory（托管服务），插件本身只做输出外置与检索。另有独立的付费托管服务 Context Mode Gateway，插件本身免费。
对 Marguerite 的启示：落到通用架构 / 编程。本地优先 + BYOK 路线下，上下文与 Token 成本是核心瓶颈；“沙箱执行 + 本地索引 + 按需取回”可直接做成 Marguerite 的上下文管理器，让长会话、跑测试、读大日志不再撑爆窗口。

**Graphify-Labs/graphify**（Apache-2.0，158,965 Star，已打开 README 核实）——https://github.com/Graphify-Labs/graphify
把代码库（含文档、SQL Schema、配置、PDF）变成可查询的知识图谱的 skill / CLI，口号是“查询图谱，而不是 grep 文件”。代码用 tree-sitter 做本地确定性 AST 解析，不用 LLM、不建向量库、不上传代码；每条边标注 `EXTRACTED`（源码中明确存在）或 `INFERRED`（由 Graphify 推断），可区分读到的与猜到的。一次 `/graphify .` 产出 `graph.html`（可点击的交互图）、`GRAPH_REPORT.md`、`graph.json`，支持 `query` / `path` / `explain`（如查两个概念间的最短路径）。支持约 40 种语言；基准 LOCOMO recall@10 为 0.497，代码建图消耗 0 个 LLM 积分。
对 Marguerite 的启示：落到编程 / 通用架构。Marguerite 代码库已大（Rust 核心 + 桌面/App/官网/服务端），新智能体接手时靠读文件很慢；图谱可做 Marguerite 的“代码地图”——改共享组件前先查调用者、查 bug 时追踪端点到存储的路径、给协作方舟提供跨会话可复用的项目上下文。也可以启发 skillsHub 的索引方式：先建图再问，而不是全文塞进上下文。

**google-gemini/gemini-cli**（Apache-2.0，109,819 Star，已打开 README 核实）——https://github.com/google-gemini/gemini-cli
把 Gemini 请进终端的开源 AI 智能体：查询与编辑大型代码库、从 PDF/图片/草图生成新应用、自然语言排障、用 MCP 服务器扩展能力、可非交互跑脚本。支持 Google 登录（OAuth）、Gemini API Key、Vertex AI 三种认证；`GEMINI.md` 提供持久上下文，检查点可保存/恢复会话，沙箱执行与受信任文件夹控制策略；MCP 配置在 `~/.gemini/settings.json`；非交互模式便于脚本与 CI 调用。**重要变动（README 顶部声明）：2026-06-18 起免费个人与 Google AI Pro/Ultra 已迁移到 Antigravity CLI，Gemini CLI 现只面向 Gemini Code Assist 标准版/企业版与 Code Assist for GitHub 的组织用户，且未针对 Gemini 4+ 调优、不宜用来跑模型基准。** 截图说的“本地就能跑检索”不准确——它仍是调用云端 Gemini 的终端智能体，不是本地模型。
对 Marguerite 的启示：落到 MCP / 编程 / 通用架构。MCP 客户端 + 沙箱 + `GEMINI.md` 式持久上下文 + JSON 流式输出这套架构可借鉴；但不要把它当免费路线——个人免费用户应看 Antigravity CLI。另可对照其 MCP 配置方式设计 Marguerite 的预置 MCP 目录。

### 方向三：多智能体并行

**Antigravity PixelBots（@de1lymoon 12 智能体版）——原帖与提示词文件未找到，内容仅以截图为准**
截图可见：12 个像素智能体分三队——个人事务队 01 Nibb（scout，每天找 5 个链接）、02 Quill（research）、03 Kip（inbox，12 封邮件、3 份草稿）、04 Pell（planner）；开发队 05 Toro（coder，在自己分支上编码）、06 Bloop（designer，界面遵循设计规范）、07 Vexa（reviewer，以全新视角审阅每一处差异）、08 Dax（data，数字自动变可视化图表）；发布队 09 Plix（writer，更新日志自动生成）、10 Zuzu（tester，指出具体出错的那一行）、11 Mox（security，发布前扫描密钥和凭证）、12 Rumo（shipper，所有人确认没问题才发布）。机制：Antigravity CLI、模型 Gemini 4 Neon (Medium)、路径 `~/agents/pixel-team`、提示词文件 `pixelbots.md`、BOARD.HTML 实时看板（12 agents、3 teams，状态 waiting / needs you / done）、交接规则 one owner per task（每任务仅一位负责人）、唤醒流程是粘贴 `pixelbots.md`、说 "Wake the team"。每人一个任务、每人一个 12×12 pixel SVG 像素头像。
**必须分开的另一件事（已打开页面核实）：Google 官方泄露版 PixelBots**（TestingCatalog 2026-12-06 拆包发现）：最新 Antigravity 客户端隐藏实现，200 个具名像素头像；侧栏分 Personal Agents / Team Agents；每行显示头像、名字、目标、状态；三色 Aurora / Ember / Ice；约 10 种动画；状态标签 Working / Idle / Stalled / Failed / Needs attention；Settings > Appearance 下有 "Agent emotes" 开关；尚无画廊/选择器/编辑器；无人展示过可用的创建、执行或协作演示；Google 未官宣上线时间、资格与正式名称。**这版没有任何 Nibb / Toro / Rumo，也没有三队分工，不要与 de1lymoon 版混淆。** 另有一个无关第三方 `pixel-agents-hq/pixel-agents`（Claude Code 像素办公室，MIT，约 11K Star），不要当成它。
**可核实的最近似官方机制：Antigravity `/swarm`**（LLMs Blog 详解已打开核实，https://www.llms.blog/posts/antigravity-swarm-preview-multi-agent）：当前对话成为协调员（coordinator），负责拆分、派活、汇报；每个 worker 有干净上下文 + 公开简报（拥有什么、不能碰什么、“完成”的标准）；共享看板是只追加（append-only）消息板，所有人用 `@名字` / `@组` / `@all` 沟通，不私聊；空闲成员零 token 消耗，被 @ 时唤醒；验证员 `@verifier`（通常每 2–4 个 worker 配 1 个）读 diff、跑测试，把问题发回给对应的 worker；看板视图 Board / Members / Graph；CLI 用 `/swarm board` 或 Alt+S 打开看板。`/swarm` 仅 Google AI Pro / Ultra 套餐可用；Neon 2026-11-18 发布，定位“快速、高判断力编排者，指挥并行 Hydrogen 子智能体”；每个 worker 都是独立智能体，耗配额比单对话快得多。
对 Marguerite 的启示（落到任务编排 / 发布流水线 / 看板 / skillsHub / Mallow）：①“一任务一负责人 + 显式交接”写进任务模型：交接必须是一次带上下文的显式移交（做到哪、卡在哪、下一步是什么），每个 worker 的简报写清拥有什么、禁止碰什么、“完成”的验收标准；②把“发布”做成关口：测试通过 → 安全扫描（密钥/凭证）→ 独立审阅 → 全员确认 → 才能 ship，每一步都要有可验证的产物；③一个实时看板，状态只有三种且其中一种是“需要你”：智能体卡住、缺信息、缺授权时状态翻成“需要你”并推送给 Noah，而不是静默重试或假装完成；④团队定义收敛成一个文件，一句话唤醒：`pixelbots.md` 本质是“团队即文件”，正是 skillsHub 应该卖的形态——每个智能体 = 一个技能包（名字、描述、可用工具、模型、权限、交接规则），可先做一个“Mallow 小队”技能包；⑤Mallow 团队化人格：一娃多态 → 一队多娃，给每个子智能体固定像素头像 + 固定名字 + 固定性格，头像动画与真实状态绑定（工作中、卡住、等用户、完成庆祝）；⑥按“个人事务 / 开发 / 发布”三队切分，恰好映射 Marguerite 的办公 / 编程 / 发布三线；另注意成本教训：多智能体并行必须配额度上限与“空闲零消耗”（被 @ 才唤醒），否则烧穿用户模型额度。

**demolab deep-research**（见方向一）：并行子智能体独立搜索、互相核对事实、合成带引用的报告，是多智能体并行的另一形态，可作办公模式深度研究与编程模式调研的模板。

### 方向四：剪辑（视频剪辑）——核心案例：Serena 木瓜的 Gemini 4 Neon + Google Flow 商业片打法

**来源说明：X 原文未直接打开**（子 agent 无 live 浏览器，X 未在搜索结果中返回可直接打开的原文链接）。以下细节以任务提供的截图 + 英文复述页 CWYZ（https://cwyz.com/projects/gemini-4-neon-google-flow-tvc-commercial-pipeline-en，2026-12-07 发布）为准；凡官网可核实的数字，均已另行打开官方帮助页核对并标注。

**三层分工**（核心思想：别让一个视频模型从头生成到尾；让每个工具只干它拿 100 分的那一环；饮料/食品类 TVC 最怕 Logo 变形、文字乱码、剪辑踩不准鼓点）：总导演 Gemini 4 Neon（在 Antigravity 内：拆参考片、查品牌官网资料、操作浏览器、写代码、逐帧验片，不直接生成视频帧——Neon 本身是纯文本输出模型）；第 1 层 4K 静帧 + 抠图（锁死品牌视觉：品牌 Logo、冰块分层、俯拍画面，目标 0 缺字、0 变形，不负责动态）；第 2 层 Google Flow（Veo 3.1 - Fast）拍“肉片”（只拍 5 段 2 秒核心素材：液体飞溅、奶油波浪、特写切割、配料翻滚等高光瞬间，白送真实原生音效，不拍全片、不拍长镜头、不负责文字）；第 3 层代码精确合片（按鼓点自动拼板模板、文字擦除、三栏分解，用 Remotion + FFmpeg 工程合成，替代 AE，100% 稳定可复现，不用时间线手拖）。成果口径：3 天做出 5 条 9:16 竖版商业片（喜茶、霸王茶姬、茶百道、瑞幸、Manner），单条约 22 秒、50fps，全程没开过一次 AE；Neon 在花任何视频积分之前，先把约 70% 的品牌识别度锁死。跨品类验证：已有他人按此法复现 22 秒高奢香水片。

**5 步实操路线**：① 逐帧拆解参考片（产出分镜拆解表：每镜时长、画面描述、转场方式、音乐卡点时间戳）；② 查官网、静帧定调（产出锁定的品牌视觉包：4K 静帧 + 分层抠图 + 字体对照表 + 配色/构图规范，验收标准 Logo 不变形、文字 0 缺字、0 乱码，在花视频积分前完成）；③ 浏览器托管 Google Flow（在 Antigravity 内置浏览器中登录 Flow，Neon 自动完成建项目、选模型、切换画幅、填提示词、生成、下载；产出 5 段核心动态素材每段取 2 秒高光切片 + 每段自带原生音效）；④ 12 帧垫片 + 代码合片（“12 帧垫片”细节未核实，不要按字面脑补；产出可重复运行的合成工程 + 50fps 成片，换品牌/产品时只换静帧包与 5 段肉片，模板与代码不动）；⑤ 封装成专属 Skill（输入一句话如品牌名 + 产品 + 参考片链接，输出成片；内含分镜模板、品牌锁定检查清单、Flow 提示词模板、合成工程模板、验片门禁；Serena 本人的 Skill 是否公开、有无仓库链接：本次搜索未找到，只能按方法论自行重建，不能声称复刻了她的 Skill）。

**免费额度与 Veo 3.1 Fast 核实结论（以官网为准）：**
- Google Flow 免费额度属实（官方帮助页已打开核实，https://support.google.com/flow/answer/16526234）：无论是否订阅，每天 50 个 Google Flow 积分；订阅额外月度积分 Plus +200/月、Pro +1,000/月、Ultra $100 档 +10,000/月、Ultra $200 档 +25,000/月；每日积分不结转，当天不用完作废；非订阅者高峰时段约 UTC 14:00–17:00（北京时间 22:00–次日 01:00）可能无法生成视频；所有 Flow 输出均含不可见 SynthID 水印。
- **Veo 3.1 Fast 已于 2026-12-05 从 Google Flow 退役**（官方模型页 2026-12-09 已打开核实，https://support.google.com/flow/answer/16352836：当前只列 Gemini Omni Flash 1.2 与 Veo 3.1 Lite，全文无 Veo 3.1 Fast、Veo 3.1 Quality 字样；多家第三方一致引述官方原文“On December 5, 2026, Veo 3.1 Fast, Veo 3.1 Quality, and Omni Flash 1.1 will be retired”，高度可信但未在官方页亲眼看到退役原文，建议有浏览器权限的 agent 再当面复核一次）。Serena 长文发于 12 月 7 日——其方法论发表时，文中核心模型 Fast 在 Flow 内已不可用（Fast 在 Google Cloud API 侧仍有 `veo-3.1-fast-generate-001`，按秒计费，不走 Flow 积分）。退役前积分价（第三方引述，与官方积分页旧版快照一致）：Fast 4/6/8 秒 20 积分/次，Quality 8 秒 100 积分，Lite 10 积分/次。退役后复现应优先评估 Gemini Omni Flash 1.2（按秒计费，720p 3 积分/秒）或 Veo 3.1 Lite（10 积分/次，720p），Omni 1.2 支持视频编辑与延长（Lite 不支持）。
- 成本验算：Flow 按“次”收费，不按秒；“5 段 2 秒”在 Flow 里不存在 2 秒档，实际是生成 4–8 秒片段、只取其中 2 秒高光切片。5 段 Fast 一次成功、零重抽 = 100 积分（恰好等于 Serena 上限，是其说法的最佳情况）；平均每段重抽 1 次 = 200 积分；每天免费 50 积分只够 2 段 Fast（40 积分）或 5 段 Lite。**诚实表述应为：“50–100 赠送积分/条”是零重抽/混用 Lite 时的下限，不是期望成本；真实预算应按“每段 2–3 次抽卡”计，Fast 路线约 200–300 积分/条。** 外包 ¥3–8 万的对比与 Seedance 2.5 反复抽卡贵的说法，未找到可核实的公开报价来源，列为 Serena 单方说法，未核实。
- **Gemini 4 Neon 是什么（已核实）**：2026-11-18 在 Antigravity 应用、CLI、IDE 扩展中上线；Gemini 4 三档中间档（Carbon 最深、Neon 日常编码与 agent 工作、Hydrogen 最快）；Antigravity 内上下文窗口最高 512K tokens；思考分 Low / Medium / High（默认）/ Extra 四档；Orchestrator (Neon) 是同一对话内双模型分工——Neon 做规划与复核，Hydrogen 做代码编辑、装包、跑测试。准入门槛（官方表已打开核实）：免费版与 Google AI Plus 不含 Neon；付费 Google AI Pro 与 Ultra 含 Neon 与 Orchestrator (Neon)。**Neon 不是视频生成模型**（输出类型只有文本），它的价值是“导演 + 程序员”。
- **对 Noah 的适用性提醒（大陆不可用 Gemini）**：Gemini 在中国大陆个人账号不可用（官方地区列表中中国大陆标注为仅 Workspace 机构/学校账号可用，个人 Gmail 不支持；API / AI Studio 可用国家列表不含中国大陆）；Flow 与 Veo 同样受此限制，且 Flow 免费额度的前提是能登录 Google 账号并访问 Flow。不要为 Marguerite 的大陆用户默认这条路可用。可行的 Marguerite 路线是“方法论照搬、模型层替换”：分层管线、静帧锁定、肉片切片、代码合片、Skill 封装五件事都不依赖 Google；只有导演模型与动态生成模型需要换成国内/本地模型（导演：Qwen、DeepSeek、Kimi；动态：可灵、即梦、海螺、Seedance、通义万相；开源本地：Wan 2.2、LTX-2.5；每家计价与商用授权不同，接入前逐家核实）。建议优先级：先做代码合片 + 静帧锁定（零海外依赖）→ 再接国内动态模型 → 最后把导演 Agent 做成模型无关接口。

对 Marguerite 视频模式的具体启示：① 把视频模式改成显式的三层管线（导演 Agent → 静帧锁定 → 动态素材 → 代码合成），每层有独立输入、输出与验收门禁，上一层不通过不准烧下一层的钱；② 静帧先行：把“品牌/角色锁定”做成第一道硬门禁（Mallow 娃娃形象 + 品牌字 + 界面元素；生成 4K 主视觉静帧并分层抠图；字体对照表先在静帧上渲染验收；Mallow 一致性检查，漂移超阈值打回——正好收敛 v3 视频已暴露的角色漂移教训）；③ 动态素材只拍“肉片”：只为全片 3–5 个高光时刻生成短动态，其余镜头用静帧 + 代码动效补齐；把预算模型做进产品（项目开始前先算动态切片数 × 单价 × 预期重抽次数并展示给用户），免费档给 Lite 级草稿切片、Pro 给高清肉片额度；④ 代码合片是最该抄的一层：分镜表（含每镜时间戳与鼓点）→ Remotion + FFmpeg 合成工程，同一份工程可重复运行、换素材不换代码，且合成工程本身就是可随 Skill 进 skillsHub 的交付物；这一层完全不受 Gemini 限制，应作为视频模式第一个不依赖任何海外服务的闭环先做；⑤ 逐帧验片 + QA 门禁产品化：静帧门（Logo/文字/Mallow 一致性自动比对）、动态门（切片首尾帧连续性、黑场/花屏/多余道具检测）、成片门（鼓点对齐度、字幕时间轴、分辨率/帧率/静音检查），任一门禁失败自动打回重做并记入成本账本；⑥ 把整条路线封装成 skillsHub 的第一个视频 Skill——“一句话出片”（输入一句话，输出分镜表 + 视觉锁定包 + 5 段肉片提示词 + 合成工程 + 成片；内含分镜模板、锁定检查清单、肉片提示词模板、合成代码模板、QA 门禁清单、成本预算表；发布时提供两套后端配置——海外版与大陆版，同一 Skill、两套模型映射）；⑦ 成本控制写进产品界面：项目开始前展示预算、生成中实时扣费、预算不足时自动建议降级策略；产品文案不得把“50–100 积分/条”写成承诺价，应写“一次成功约 X，重抽一次 +Y”的区间价。

### 方向五：智能体的调教（提示词/人格调教）

**google-gemini/gemini-skills**（Apache-2.0，5,210 Star，已打开 README 核实）——https://github.com/google-gemini/gemini-skills
补 Gemini API / SDK 知识的 skill 库，解决模型训练截止后不知道自家新 API 与最佳实践的问题。共 5 个 skill：`gemini-api-dev`（文本/多轮/流式/函数调用/结构化输出/图像/语音/托管智能体/Deep Research 等，含 Python 与 TypeScript SDK）、`gemini-api-cli`（Shell 调用 API）、`gemini-live-api-dev`（实时双向音视频流）、`gemini-omni-flash-api`（视频编辑与首尾帧过渡）、`genie-4-live-world`（实时 3D 世界生成）。官方评估：加 skill 后生成正确 API 代码的比例，Gemini 3 Flash 为 87%、Gemini 3.1 Pro 为 96%。安装走 `npx skills add google-gemini/gemini-skills`，也支持 Claude Code、Cursor、Codex、Antigravity。README 底部免责：这不是 Google 官方支持的产品。
对 Marguerite 的启示：落到 skillsHub（最直接）与视频 / Mallow。它是 skillsHub 应有的形态范本：一个 skill = 一份带最新用法、边界与反模式的 Markdown，而非把全部知识塞进提示词。`gemini-omni-flash-api` 可启发视频模式的视频编辑 skill，`gemini-live-api-dev` 可启发 Mallow 的实时语音交互。

**karpathy/autoresearch 的 program.md**（见方向一）：人写的智能体指令相当于轻量 skill——调教智能体最有效的方式是把指令写成一份可版本管理的文件，而不是每次临场拼提示词。Marguerite 的 Mallow 人格文件、模式指令都应走这条路。

**PixelBots 的 pixelbots.md**（截图来源，未在网上找到原文）：12 个角色的定义、职责、交接规则全在一份 markdown 里，唤醒就是粘贴它 + 说一句话——“团队即文件”是提示词调教的最高形态，见方向三。

### 方向六：多智能体的协助

**PixelBots 交接与看板**（见方向三）：one owner per task（每任务仅一位负责人，交接即所有权转移，不是多人同时改同一任务）；BOARD.HTML 实时看板状态 waiting / needs you / done，其中 `needs you` 是关键设计——智能体卡住时不静默失败，而是把状态翻成“需要人类”，等人介入。其余细节（handoff 文件格式、交接时传什么上下文、状态由谁写回看板）未核实，截图之外无公开说明。
**Antigravity `/swarm` 的协助机制**（已打开页面核实）：协调员拆分派活、自己不做具体技术活；共享看板只追加、不私聊；验证员 `@verifier` 每 2–4 个 worker 配 1 个，读 diff、跑测试，把问题发回给对应的 worker；成员配额耗尽会暂停，配额恢复后不会自动重启，须人工发帖、换模型或点名它。
**demolab deep-research**（见方向一）：多子智能体独立搜索后合成带引用的报告，是“协助出共识”的另一形态。
对 Marguerite 的启示：落到任务编排 / 协作方舟 / 看板。协助机制的三件套——显式交接（带上下文移交 + 签收）、独立验证员（读 diff、跑测试、问题发回给对应的人）、需要你的状态（卡住就翻给人，不静默失败）——应做成 Marguerite 多智能体协作的默认协议。

### 方向七：各种工具和插件

**n8n-io/n8n**（fair-code：Sustainable Use License + n8n Enterprise License，GitHub 页面 License 栏显示 Other/NOASSERTION；213,605 Star，已打开 README 核实）——https://github.com/n8n-io/n8n
“AI 智能体与工作流自动化平台”：可视化画布 + 自定义代码（JavaScript/Python/npm 包）结合，自托管或云端运行，号称 1,500+ 集成、9,000+ 工作流模板；核心卖点是 AI 原生（多步智能体、工作流里接自己的数据/模型/工具、人工审批、完整可观测性）、模型不锁定（OpenAI/Anthropic/Google/开源模型可切换）。机制：节点式有向工作流，触发器 → 处理节点 → 输出；节点可视化拖拽，也可写代码；自托管一条 Docker 命令即跑。仓库 topics 里已有 `mcp`、`mcp-client`、`mcp-server`。
对 Marguerite 的启示：落到办公模式 / MCP 目录。①“工作流画布”是办公模式最值得抄的形态：用户说“每天早上汇总邮件、生成日报、发到群里”，Marguerite 可把这类重复劳动沉淀为可保存、可复用的可视化工作流，而不是每次靠临场对话拼装；模板库本身就是获客与留存工具。② MCP 目录可直接对标 n8n 的集成市场：学“连接器即货架”，并给每个连接器配一键启用的官方模板。③ 人工审批节点值得借鉴：涉及发邮件、付款、下单等不可逆操作时，工作流中插一个“等用户点确认”的节点。④ 许可红线：源码可见、可自托管、可自己加节点，但商业使用有限制，不能像 MIT/Apache 项目那样自由拿去闭源商用；只借鉴产品形态，不搬代码入库。

**sindresorhus/awesome**（CC0-1.0，549,978 Star，已打开 README 核实）——https://github.com/sindresorhus/awesome
本身不含任何代码，只是一个按主题分类的“awesome 清单的清单”：平台、编程语言、前端/后端、计算机科学、大数据、数据库、安全、硬件、商业、工作、去中心化系统等几十个大类，每个条目链向一个细分领域的 awesome 仓库。机制：人工策展 + 社区投稿，只有经过筛选的高质量清单才能入选，靠“总目录 → 子清单 → 具体项目”三级导航解决“找工具无从下手”的问题；另有 awesome.re 短域名直达。PR 目前暂时关闭（作者在清理积压）。
对 Marguerite 的启示：落到 skillsHub。① skillsHub 的策展标准可直接抄 awesome 的模式：设准入门槛（有 README、有示例、有维护者），再按“视频/编程/办公”三模式分子目录，做成“Marguerite 的 awesome 总目录”，是生态冷启动最便宜的做法。② Marguerite 成熟后可投稿到对应子清单（如 awesome-electron、awesome-rust），是零成本获客渠道。③ 可作为内置“找灵感”能力：用户说“帮我找个做 X 的开源工具”时，优先查 awesome 体系而非全网瞎搜。

**google-gemini/gemini-cli 的 MCP 配置**（见方向二）：MCP 客户端 + 沙箱 + `GEMINI.md` 式持久上下文 + JSON 流式输出，可对照设计 Marguerite 的预置 MCP 目录。

**Sprytix 帖子：Google 机器人技术栈 10 个仓库——原帖未直接找到，转载存在两个并行的“10 个仓库”版本，需拆开说**
- A 版——机器人版（与配图“Gemini 4 — Robotics Engineering / 10 skills / one board you build”对应，转载复核帖给出）：gemini-robotics-sdk（场景理解）、MuJoCo（物理仿真）、OpenCV（目标/人脸检测）、LeRobot（模仿学习）、Navigation2（建图避障）、PythonRobotics（路径规划算法）、SO-ARM100（开源机械臂）、berkeley-humanoid-lite（开源人形机器人）、Arduino-FOC（精确电机控制）、ROS 2（把以上串起来的骨架）。另有一份学习路线版 10 仓（Arduino IDE、i2cdevlib、MicroPython、SimpleFOC、arduino-esp32、Klipper、OpenCV、ROS 2、SLAM Toolbox、SO-ARM100）。
- B 版——Gemini 4 工具版（“第 1 个是 Gemini CLI”属于这一版，与机器人无关）：Gemini CLI、OpenCode、Gemini API Cookbook、Gemini Skills、Google ADK、Gen AI Python SDK、Gen AI JavaScript SDK、Conductor、Gemini CLI Security、LiteLLM。
- 三处说法未核实/不准确：①“企业复制得花 300 万美元以上”在检索到的转载中未见任何佐证，属帖子文案说法；② 配图转载文案写的是“10 skills, 10 open-source repos”，未见“8 Google repos”的佐证，且 A 版 10 仓里真正 Google/DeepMind 出品的只有 gemini-robotics-sdk 与 MuJoCo 两三个，其余是社区/高校项目，“整套来自 Google DeepMind、TensorFlow 和 MediaPipe”不准确（TensorFlow、MediaPipe 未出现在任何一版清单里）；③“Gemini 4”各变体分工在不同转载中自相矛盾（一说 Carbon 规划/Neon 写代码/Hydrogen 高频命令，另一说 Neon 规划/Hydrogen 构建/Carbon 检查），且复核帖明确指出这是 hype 澄清——软件免费但硬件不免费、从仿真到真机要数月而非一个周末。
- 与 Agent skill 有关的部分（已打开仓库核实）：gemini-skills（见方向五），skill 不是模型微调，而是“一份带步骤、带代码范式、带避坑规则的上下文包”，在任务触发时才加载；其目录结构（`skills/<名>/SKILL.md` + 评估数据）可直接作为 skillsHub 的 skill 格式参考。`gemini-live-api-dev` 与 Mallow Hotline 相关（实时双向音视频流 + 语音活动检测 + 函数调用，正是电话语音智能体那条链路需要的形态，可作技术参考；但比赛仍用 Twilio 自带 STT/TTS，见既定路线，不动）。
- 机器人硬件部分对纯软件桌面助手参考有限：MuJoCo（仿真）、ROS 2（机器人骨架）、SO-ARM100（机械臂硬件）、Arduino-FOC（电机控制）等与视频/编程/办公三模式基本无交集；唯一沾边的是 OpenCV（可用于桌面端的屏幕理解/图像识别参考）与 LeRobot 的“示教—模仿”思想（可类比为“看用户操作一次就学会自动化流程”的录制回放功能，值得记一笔，但优先级低）。警惕 viral 清单的包装：Marguerite 对外宣传时不要学这种说法；引用时应写清每个仓库的真实来源与许可。

**8 个仓库清单其余 6 个（搜索结果核实，未直接打开 README，各 2–3 句）：**
- XiaomingX/ai-money-maker-handbook（AI 搞钱手册，Apache-2.0，约 9.2k Star）：https://github.com/XiaomingX/ai-money-maker-handbook ——中文内容库，收录 AI 副业案例与方法（短视频、自媒体、独立开发、卖工具、跨境等），核心原则是“内容换流量、卖工具、低成本试错、积累长期资产”。对 Noah 最直接：Fiverr/Gumroad 路线可按它的案例库逐条对照筛一遍，但它只是案例合集、不是收入保证。
- Usagi-org/ai-goofish-monitor（闲鱼智能监控，MIT，约 21.7k Star）：https://github.com/Usagi-org/ai-goofish-monitor ——基于 Playwright + 多模态大模型监控闲鱼上新，按关键词/价格/地区/自然语言需求筛商品，命中后经 ntfy/企微/Bark/Telegram/Webhook 推送，带 Web 管理界面与 Docker 部署。对 Marguerite 的启示是“监控 + AI 研判 + 推送”这条 agent 范式可复用到其他场景（如监控比赛报名、监控降价）；但它需自备 LLM Key 与闲鱼登录态，且 README 明确警告高频抓取可能触发风控、违反平台条款。
- lukasz-madon/awesome-remote-job（全球远程工作指南，作者已放弃全部版权，类 CC0，55,000+ Star）：https://github.com/lukasz-madon/awesome-remote-job ——收录 230+ 家真正远程办公的公司（“remote DNA”标准）、远程招聘板、面试/法律财务/搬家补贴等资源，偏技术岗。对 Noah 的意义在找远程兼职/实习：可按它的招聘板与公司清单投递，但多数岗位面向有经验者且以海外为主，在校生直接命中率有限，更适合当作长期求职地图。
- AZeC4/TelegramGroup（Telegram 资源导航，约 24.1k Star，许可未确认）：https://github.com/AZeC4/TelegramGroup ——号称收录 10,000+ Telegram 群组、频道与机器人，按技术/软件/AI 等分类，并附官网 dianbaodaohang.com。与 Marguerite 的关系很弱：可用来找 AI 与开发者社群、观察同类产品讨论，但 README 明确写“严禁中国大陆用户使用”，且群组质量未经核实，广告与失效群多，仅作外围参考。
- paperswithbacktest/awesome-systematic-trading（量化交易资源库，约 15.0k Star，许可未确认）：https://github.com/paperswithbacktest/awesome-systematic-trading ——收录 136 个量化库与回测框架（vnpy、Zipline、backtrader 等，标注了哪些已停更）、40+ 篇带可运行 Python 代码的学术策略、55 本书、22 个视频，作者团队还实测复现了 4,843 篇论文（中位夏普 0.37）。与 Marguerite 基本无关；对 Noah 个人而言可当作“量化是条需要本金与风控的路”的参考，不建议在校生拿生活费实盘。
- awesomedata/awesome-public-datasets（全球公开数据集，MIT，80,753 Star）：https://github.com/awesomedata/awesome-public-datasets ——按农业、生物、气候、地理、金融等主题收录约 650 个高质量公开数据源（多数免费、少数收费），README 由 apd-core 自动生成。对 Marguerite 的价值在“演示与测试数据”：视频/办公模式需要示例数据时可从这里取真实公开数据集，比编假数据可信；也可作为 skillsHub 里“数据分析类 skill”的素材来源。

### 方向八：UI 与设计

**demolab 的 gemini-frontend-design**（Apache-2.0，见方向一）：做网站/应用前端设计（含开屏、布局、配色、字体、动效），用户偏好率 67%（对无 skill）/ 75%（对流行第三方 skill）；另有 `nano-banana-parallax`（用 Nano Banana 3 的原生透明通道做滚动视差叙事站）。对 Marguerite 的启示：可直接参考来打磨官网与仪表盘；注意全库只有 3 个 skill，宜作参考而非照搬。

**DaisyUI**（MIT，43,148 Star，已打开官网与仓库核实）——https://daisyui.com/ 、https://github.com/saadeghi/daisyui
Tailwind CSS 的插件，不是独立框架：给 Tailwind 加语义组件类名（`btn`、`card`、`toggle` 等），不用为每个元素堆几十个 utility class；纯 CSS、零 JS，不自带 JS 包，交互靠原生 HTML。用法：`npm i -D daisyui@latest`，在 CSS 里写 `@import "tailwindcss"; @plugin "daisyui";`（daisyUI 5 + Tailwind CSS 4）。组件规模：官网写明 68 个组件、600+ 工具类（含 button、card、modal、chat、dock、drawer、loading、skeleton、toast、timeline、rating、steps 等）；主题可用主题生成器自定义，颜色会应用到全部组件（本次打开的首页未列出内置主题总数，不写 35 个的数字）。
是否适合 Marguerite：**有条件适合，不是只凭名字**。适合的前提是桌面端/官网前端已经在用或愿意引入 Tailwind CSS 4——Tauri 前端是 Webview，技术上完全能装；官网同样能装；纯 CSS 无 JS 对桌面端性能友好，体积小。品牌契合是真实加分：名字 daisy（雏菊）与 Marguerite 的雏菊主题天然贴合，logo 就是 🌼，主题系统可用 CSS 变量定制一套“奶油+琥珀”的 Marguerite 主题，一改 `data-theme` 全站换色（含深色模式）。但要明说三点不足：① 若 Marguerite 前端不是 Tailwind 栈，引入成本大于收益，不要只为名字硬上；② 它是通用扁平风，不自带雏菊动效、Mallow 形象或任何品牌插画，雏菊动效仍要自己做；③ 纯 CSS 意味着复杂交互件与无障碍逻辑要自己补 JS，且组件源码不在你仓库里（与 shadcn 的复制源码模式不同），深度定制不如 shadcn 自由。结论：Tailwind 栈就值得试，尤其官网与管理后台；非 Tailwind 栈则跳过。

**shadcn/ui**（MIT，130,345 Star，已打开文档与仓库核实）——https://ui.shadcn.com/docs 、https://github.com/shadcn-ui/ui
官方定位“这不是组件库，而是教你建自己的组件库”——复制源码模式：CLI 把组件源码（含 Radix/Base UI 无障碍原语 + Tailwind）拷进你自己的仓库，你拥有并可任意改。文档列出 50+ 组件（Button、Dialog、Sidebar、Command、Data Table、Toast、Chart 等）。能直接装进 Tauri/官网（React 前端），且是 Tauri 圈的事实标准搭配之一；不是 npm 依赖包，升级要手动同步。
对 Marguerite 的启示：最适合做桌面端主界面骨架：三模式布局的 Sidebar/Tabs/Dialog/Command 面板、skillsHub 的表格与筛选、设置页表单。无障碍与键盘交互现成，比 DaisyUI 更适合“工作-ready 的桌面应用”。与 DaisyUI 二选一即可，不必两个都装；若更看重“源码在自己手里、可深度改成 Marguerite 风格”，选 shadcn。

**Web Awesome**（MIT，1,426 Star，已打开仓库核实）——https://github.com/shoelace-style/webawesome/
框架无关的 Web Components 库（基于 Lit），`<wa-button>` 这类原生自定义元素，CDN 两行或 npm 引入即用，官方深色主题、可 CSS 定制、注重无障碍；免费版含数十个组件，Pro 版另有更多主题与组件。由 Font Awesome 团队维护、持续更新（星数尚低是因新仓库）。轻量方向本想核 Pico.css，但搜索核查显示其仓库已归档、v2.1.1 为最终版不再维护，故改选仍在维护的 Web Awesome。
对 Marguerite 的启示：最适合官网轻量页面与内嵌小部件：不引入 React/Tailwind 也能快速搭出一致的按钮、对话框、提示；或作为桌面端里某个独立 Webview 小窗的组件。星数与生态远小于前两者，选型时以“轻量够用”为标准，不宜当桌面端主组件库。

### 方向九：动效、元素与组件、按钮设计

**★ dinggao（定稿）——本方向优先线索，直接可用性最高**（官网与仓库均已打开核实）——https://dinggao.design/ 、https://github.com/VaneAi888/dinggao-ui
作者核实：仓库 README 作者栏自称 Vane（韦恩 Vane），7 年商业视觉设计经验，X 为 @VaneAILab，GitHub 为 VaneAi888；官网首页亦写 “Curated by Vane 7-Year Commercial Visual Designer · Creator of vane-gpt-image-skills”。一个“AI 只打草稿、设计师定稿”的动效成品库，主打 60fps、零依赖单文件 HTML、WebGL2 液态玻璃 + Canvas 2D。每件可在线试玩、一键复制源码或“AI Rebuild Pack”（源码 + 设计约束：色彩边界、间距、动效曲线），粘贴进 Gemini / Claude Code / Codex / Grok Build / Antigravity 等，让 AI 按原样移植到 React、Vue、Next.js、Tailwind；口号是反 AI 通病——紫蓝渐变、霓虹外发光、毛玻璃一个味。
实际形态（已打开核实）：官网首页只展示 10 件精选免费；免费开源的 12 件（仓库 README 逐件列出）为：① WebGL2 液态玻璃悬浮 Dock、② 光学镜面光命令栏、③ 液态玻璃分段胶囊（Segmented Capsule）、④ 精密阻尼表盘（270°、60 刻度）、⑤ 液态玻璃轨道放大镜、⑥ 灵动岛液态变形、⑦ 双液滴光学 SDF 透镜、⑧ 精密磁吸游标 scrubber、⑨ 液态玻璃流体开关（Fluid Toggle，速度拉伸开关）、⑩ 3D 陀螺光学共振器、⑪ 液态玻璃变形操作胶囊（Morphing Action Pill）、⑫ 3D 谐波微点波场。**开关只有第 9 件 1 个；没有传统滑块和通用按钮合集**——最接近滑块的是表盘/scrubber 这类仪器式控件。它不是通用按钮库，是高端液态玻璃/光学动效成品集。
件数出入，必须说清：**任务说的 126 件是旧数**。仓库 README（2026-12-04 建库）写“126 件成品：12 免费 + 114 Pro”；而本次打开的官网首页已写“172 finals live，本周新增 42 件；12 免费 + 160 Pro”，定价区亦写 160 Pro。两者同一天抓取却不一致，说明库在快速增长，以官网当前数字为准，126 已过时。
能否直接拿代码、许可与使用条件：能，但只限 12 件免费。每件是约 12–22KB 的单文件 `index.html`，零运行时依赖，双击即可以 60fps 运行；仓库含 `LICENSE`（MIT），README 明确“MIT 仅适用于仓库内 12 件免费组件，114+ Pro 件与每周更新属另行商业许可，不在开源范围内”。注意：GitHub 仓库元数据显示 License 为 Other（NOASSERTION），与 README 内称 MIT 不一致——以仓库内 LICENSE 文件文本为准，商用前建议再读一遍该文件。其余 160 件 Pro 在官网可免费在线试玩，但拿源码与 AI Rebuild Pack 要付费：$9/月、$39/年、或 $49 一次性 Founding Lifetime（首页标价，首 100 席、80/100 剩余，之后恢复 $129）；Pro 含“个人与商业免署名许可，禁转售/再分发为竞品库”。免费档无需登录。
对 Marguerite 的直接可用性：Tauri 桌面端是 Webview，单文件 HTML 的 WebGL2/Canvas 动效可直接嵌入或让 AI 移植为 React/Tailwind 组件，无需装重型库。具体落点：① 桌面端模式切换用 ③ 分段胶囊（视频/编程/办公三模式切换，正好是分段控件）；② 设置页开关直接用 ⑨ 流体开关，替换 AI 生成的通用开关，配 Mallow 的奶油+琥珀色时需把默认冷蓝光学高亮（#38BDF8→#2563EB）改掉，否则与品牌色冲突；③ 主操作按钮参考 ⑪ 变形操作胶囊的弹簧 overshoot；④ 官网 Hero/下载页用 ① 悬浮 Dock 或 ⑫ 波场做装饰动效。限制：液态玻璃风偏冷峻、科技感，与 Mallow 的暖奶油娃娃气质不完全同调，只宜用在控件与官网点缀，不宜整站照搬；WebGL2 在老设备/弱显卡上要做降级。帖子提到的“5 条设计判断”，本次打开的官网首页与仓库 README 中均未找到逐条列出的内容，可能是帖子正文，未核实，不编造。
附带核实：Vane 的 GPT Image Skills（同一作者）——https://github.com/VaneAi888/vane-gpt-image-skills（MIT，1,976 Star，已打开 README 核实）：仓库真实存在，创建于 2026-11-05，README 中文标题“GPT Image 2.6 好玩又能用的开源玩法合集”。共 7 个 Skill：照片转动图表情包（12 画风、6 主题、默认 16 张）、电影级海报（36 版式）、书页里的电影、微信红包封面、宠物新年写真、小红书图文、百变封面设计师（99 风格）。用法是克隆后 `python3 scripts/install_skills.py --all`，装进 Codex 等支持 Skill 的助手，用 `$skill名` 调用；出图依赖助手自身的图像生成工具（可能付费），GIF 还需 Python Pillow/FFmpeg。1.9k 星的说法属实（本次打开为 1,976 星）。与动效/按钮无直接关系，别当动效库用；可用处在内容侧：Mallow 表情包、官网/社交宣传海报、小红书图文——例如用“照片转动图表情包”玩法给 Mallow 做一套动态表情贴纸，或用海报 Skill 做比赛宣传图。

**Motion（原 Framer Motion）**（MIT，36,240 Star，已打开仓库核实）——https://github.com/motiondivision/motion
Framer Motion 改名后的独立项目，混合引擎（JS + 原生浏览器 API），自称 120fps、GPU 加速，含手势、弹簧、布局过渡、滚动联动、时间轴；450+ 官方示例可复制。核心免费，Motion+（示例源码、性能审计等）另收费。React、JavaScript、Vue 三端：`npm install motion`（React 用 `motion/react`），另有 Vue 版 `motion-v`。
对 Marguerite 的启示：最适合做 Mallow 状态切换过渡（待机→思考→工作→完成/出错，用弹簧+布局动画做 200–350ms 的柔和过渡，与已定 200–350ms 过渡时长吻合）、三模式切换的布局动画、官网 Hero 入场与滚动动效、skillsHub 卡片的悬停/展开。体积与能力兼顾，是本方向首选的通用动效引擎。

**Anime.js（v5）**（MIT，75,611 Star，已打开仓库核实）——https://github.com/juliangarnier/anime
轻量 JS 动画引擎，同一 API 可动 CSS 属性、SVG、DOM 属性与 JS 对象，现为 v5（ES 模块 `import { animate, stagger } from 'animejs'`），还支持 WebGL/WebGPU/Canvas2D 对象与可视化编辑器。
对 Marguerite 的启示：最适合 SVG 动效——官网页脚雏菊动效（花瓣绽放、旋转、描边生长）、Mallow 的 SVG 微表情（眨眼、腮红、笑眼曲线）、加载动效（菊瓣旋转/描边进度）。不像 Motion 那样擅长 React 组件挂载/布局动画，两者可并存：Motion 管组件过渡，Anime.js 管 SVG/装饰动效。

**Auto-Animate（FormKit）**（MIT，14,009 Star，已打开仓库核实）——https://github.com/formkit/auto-animate
零配置、即插即用的过渡工具——给父容器加一行代码，子元素的增删、移动就自动有平滑过渡。支持 React、Vue、Solid 等，`npm install @formkit/auto-animate`，约 2–3KB。
对 Marguerite 的启示：最适合列表类动效：skillsHub 技能列表筛选/排序、聊天消息流增删、任务清单、官网的 FAQ/手风琴展开。不适合编排时间轴、SVG 变形或 Mallow 状态机那种精细动效。建议作为“先让界面不生硬”的零成本第一步，再叠加 Motion 做重点动效。

**Uiverse / Galaxy**（MIT，15,605 Star，已打开仓库核实）——https://github.com/uiverse-io/galaxy
社区共创的开源 UI 元素合集，仓库按 Buttons、Cards、Loaders、Inputs、Toggle-switches 等分目录，每个元素是独立的 HTML/CSS 或 Tailwind 代码，可复制粘贴；网站 uiverse.io 可在线预览与筛选。仓库自述 3,000+ 元素（网站称 7,000+，以仓库 README 的 3,000+ 为准）。
对 Marguerite 的启示：最适合按钮灵感库与快速取材：三模式主按钮、Mallow 互动按钮、官网 CTA，可从中挑 2–3 个合 Marguerite 气质的（如柔和渐变、微阴影、按压回弹）改色后定型为规范按钮，而不是每个按钮各用一种风格。加载动效（loaders 目录）亦可直接借鉴。注意它是元素合集不是设计系统，质量参差、多数缺无障碍处理（焦点态、ARIA 常缺失），要挑着用、自己补。

**Magic UI**（MIT，24,125 Star，已打开仓库核实）——https://github.com/magicuidesign/magicui
面向落地页的动画组件库，基于 Tailwind + Motion（原 Framer Motion），以 shadcn registry 方式复制源码进项目（无运行时包依赖）。含 Shimmer Button（流光按钮）、Rainbow Button、Pulsating Button、Ripple Button、Number Ticker、Marquee、Animated Beam、Bento Grid、Confetti 等。
对 Marguerite 的启示：最适合官网营销面：下载页主 CTA 用 Shimmer Button、数据统计用 Number Ticker、功能区用 Bento Grid + Marquee；桌面端内慎用——流光/彩虹效果过艳会破坏工作模式的克制感，只宜在庆祝态（如任务完成、Mallow 庆祝）配 Confetti/Shimmer 做一次性点缀。

**UI Snippets：92 个免费按钮片段**（页面未标明开源许可，属免费复制粘贴的代码片段站，非 GitHub 开源仓库；已打开页面核实）——https://webdevpuneet.com/ui-snippets/buttons/
92 个按钮的纯 HTML/CSS/原生 JS 片段合集，可导出 React/Vue/Angular/Tailwind。含 Button Group（主/次/幽灵/危险四态共用 `.btn` 基类）、Loading Button（三态机：idle→loading→success）、Ripple、Magnetic（磁吸）、霓虹辉光、Confetti、社交登录、徽章 chips，以及 Hold-to-Confirm、长按径向填充、Cooldown Ring 等。商用前以页面声明为准，本次只作设计参考与片段来源，不当作开源库引用。
对 Marguerite 的启示：最适合补齐按钮状态机：AI 任务提交按钮用 Loading Button 的 idle/loading/success 三态、删除等危险操作用 Hold-to-Confirm（防误删）、Mallow 互动按钮参考 Magnetic/Jelly Press 的按压回弹。另有“Proximity Glow Button”（靠近才亮）可作桌面端主 CTA 的微交互参考。

**本方向最值得先试的 3 个**：① dinggao 免费 12 件（MIT）——唯一同时命中“反 AI 通用风 + 可直接拿源码 + 零依赖 + 60fps”的一家，且分段胶囊正好对应三模式切换、流体开关正好对应设置页开关；先试 ③ 分段胶囊、⑨ 流体开关、⑪ 变形操作胶囊三件，改掉冷蓝色、换成奶油+琥珀再落地；Pro 160 件先只在线试玩，不付费。② Motion——通用动效引擎，Mallow 状态切换、三模式布局动画、官网入场动效都靠它；MIT、生态最大、Tauri React 前端即装即用。③ DaisyUI（前提：前端是 Tailwind 栈）——68 组件 + 主题系统能最快统一桌面端与官网的视觉，名字与雏菊品牌天然贴合，可定制 Marguerite 专属主题；若前端不是 Tailwind 栈，则把第 3 名换成 shadcn/ui（源码在自己手里，更适合桌面应用骨架）。
一句话总结：动效引擎选 Motion、点睛动效抄 dinggao 免费件、组件底座二选一（Tailwind 栈用 DaisyUI、否则用 shadcn），按钮不要各处拼凑——从 Uiverse/Magic UI/UI Snippets 各取一两种定型后全站统一。

### 本次补充优先级小结

1. **最优先抄**：mksglu/context-mode 的上下文管理器（成本与本地优先同构）+ addyosmani/agent-skills 的自我怀疑质量关（与“绝不伪装完成”同构）；Serena 的三层视频管线（视频模式最直接参照，尤其代码合片 + 静帧锁定零海外依赖）；PixelBots 的多智能体分工与交接（“团队即文件”+ 一任务一负责人 + 需要你看板）。
2. **第二梯队**：dinggao 免费 12 件 + Motion（动效底座）；Graphify 的代码地图；gemini-skills 的 skill 形态范本；n8n 的工作流画布与模板库。
3. **第三梯队**：DaisyUI/shadcn 二选一（取决于前端是否 Tailwind 栈）；demolab 的 deep-research 与前端设计 skill；autoresearch 的自我评分实验闭环；Sprytix 机器人栈只取 skill 机制与 OpenCV/LeRobot 思想，硬件部分不碰；8 仓库清单其余 6 个只作外围参考（赚钱手册对照 Fiverr/Gumroad 路线、远程工作指南当长期求职地图、公开数据集当演示数据来源）。

### 本次补充未核实 / 未找到清单

- de1lymoon 的 PixelBots 原始 X 帖子与 `pixelbots.md` 原文未找到（多轮定向搜索无命中）；BOARD.HTML 与 handoff 交接规则原文未核实；Google 泄露版 PixelBots 仍是未官宣的实验功能（无画廊/选择器/编辑器、无可用演示），引用时须注明“未发布、未官宣”。
- Serena 的 Skill 公开仓库未找到（只能按方法论自行重建）；“12 帧垫片”具体含义未核实；“5 项物理护栏 + 3 道盲审 QA 门”具体条目未核实；外包 ¥3–8 万与 Seedance 2.5 抽卡成本的对比口径未核实；Neon API 定价（第三方引述 $3/$15 每百万 tokens）未在官网直接打开核实；国内各视频模型（可灵、即梦、海螺、Seedance、万相）的现行价格与商用授权条款未核实。
- Veo 3.1 Fast 退役：官方模型页 12-09 打开已无 Fast/Quality，多家第三方一致引述同一退役原文与同一日期（2026-12-05），高度可信但未在官方页亲眼看到退役原文，建议有浏览器权限的 agent 再当面复核一次。
- dinggao：“5 条设计判断”在官网与仓库 README 中均未找到；件数 126 是旧数，官网现写 172 finals live；仓库 License 元数据 Other（NOASSERTION）与 README 称 MIT 不一致，以仓库内 LICENSE 文件文本为准，商用前再读一遍。
- AZeC4/TelegramGroup 与 paperswithbacktest/awesome-systematic-trading 的许可未确认；8 仓库清单其余 6 个为搜索结果核实、未直接打开 README。
- Sprytix X 原帖未直接找到；“300 万美元”“8 Google repos”两处说法无佐证；TensorFlow、MediaPipe 未出现在任一版清单里。
- 本次补充只做研究和整理，未提交任何表单、未注册任何账号；绑卡/实名/手机号类操作一律由 Noah 本人办。
