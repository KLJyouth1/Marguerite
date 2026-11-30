/**
 * mcpCatalogData.ts — preconfigured MCP directory data (staging, 2026-11-29).
 *
 * Split out of McpCatalog.vue: <script setup> cannot contain ES module
 * exports, and defineProps() cannot reference locally declared variables
 * (both were compile errors in the component as pushed in 59d1acbc).
 * This module is pure data + types; it makes no network requests.
 */
export type McpStatus = 'verified' | 'guide' | 'pending'
export type McpCategory = 'social' | 'office' | 'email' | 'food' | 'ride'
export type McpRegion = 'cn' | 'us' | 'global'

export interface McpCatalogItem {
  id: string
  name: string
  category: McpCategory
  categoryLabel: string
  region: McpRegion
  regionLabel: string
  description: string
  scopes: string
  auth: string
  docsUrl?: string
  status: McpStatus
}

/**
 * 默认数据：完整 44 项，与 docs/design/mcp-catalog-2026-11-29.md 一致
 * （第三方 42 项 + 内置本地 2 项；25 已核实、7 指南、12 待核实）。
 * 12 项“待核实”保持禁用态、不得写成可连接。
 * 服务名 / 描述 / 权限范围仍是中文硬编码（留待后续 i18n）。
 * 本组件不发起任何网络请求、不执行授权，“请求授权”只发出事件，
 * 由宿主按 AUTHORIZATION-FLOW.md 接管。
 */
export const DEFAULT_ITEMS: McpCatalogItem[] = [
  {
    id: 'x', name: 'X', category: 'social', categoryLabel: '社交',
    region: 'us', regionLabel: '美国',
    description: '读帖、搜索、趋势；可发布文章；有只读模式。',
    scopes: '读帖/搜索、发布（逐项勾选）',
    auth: '自有 X 开发者应用 OAuth，按量计费',
        docsUrl: 'https://api.x.com/mcp', status: 'verified',
  },
  {
    id: 'meta-ads-whatsapp', name: 'Meta — 广告 / WhatsApp Business', category: 'social', categoryLabel: '社交',
    region: 'us', regionLabel: '美国',
    description: '广告报表与投放（新建为暂停态）；WhatsApp 业务消息、模板。',
    scopes: '广告报表与投放；WhatsApp 业务消息、模板',
    auth: 'OAuth / 业务账号授权',
        docsUrl: 'https://mcp.facebook.com/ads', status: 'verified',
  },
  {
    id: 'meta-natural', name: 'Meta — Facebook / Instagram / Threads（自然发帖）', category: 'social', categoryLabel: '社交',
    region: 'us', regionLabel: '美国',
    description: 'Meta 官方只有广告、开发者工具、WhatsApp Business，没有自然发帖 MCP。',
    scopes: '不预置发帖',
    auth: '无官方入口',
    status: 'pending',
  },
  {
    id: 'tiktok', name: 'TikTok（自然内容）', category: 'social', categoryLabel: '社交',
    region: 'global', regionLabel: '中美',
    description: '只有 TikTok for Business（广告）官方 MCP；自然内容无官方 MCP。',
    scopes: '不预置；广告投放另走 TikTok for Business 审批',
    auth: '无官方入口',
    status: 'pending',
  },
  {
    id: 'linkedin', name: 'LinkedIn（自然发帖）', category: 'social', categoryLabel: '社交',
    region: 'us', regionLabel: '美国',
    description: '只有 LinkedIn Hiring Pro（招聘）官方连接器；自然发帖无官方 MCP。',
    scopes: '不预置发帖；招聘投递另行审批',
    auth: '无官方入口',
    status: 'pending',
  },
  {
    id: 'youtube', name: 'YouTube', category: 'social', categoryLabel: '社交',
    region: 'us', regionLabel: '美国',
    description: '无官方 MCP。',
    scopes: '不预置；只做只读搜索引导',
    auth: '无官方入口',
    status: 'pending',
  },
  {
    id: 'douyin', name: '抖音开放平台', category: 'social', categoryLabel: '社交',
    region: 'cn', regionLabel: '中国',
    description: '内容/数据类只读能力（以平台文档为准）。',
    scopes: '内容/数据只读',
    auth: '开放平台应用授权',
        docsUrl: 'https://developer.open-douyin.com/docs/resource/zh-CN/dop/ability/mcp-service/mcp-service-desc', status: 'verified',
  },
  {
    id: 'xiaohongshu', name: '小红书', category: 'social', categoryLabel: '社交',
    region: 'cn', regionLabel: '中国',
    description: '无官方 MCP；只有社区封装（扫码登录，可发布）。',
    scopes: '不预置；社区版不作为出厂项',
    auth: '无官方入口',
    status: 'pending',
  },
  {
    id: 'wechat', name: '微信', category: 'social', categoryLabel: '社交',
    region: 'cn', regionLabel: '中国',
    description: '无官方 MCP（微信本体）；企业微信见办公类；微信读书为 Skill。',
    scopes: '不预置微信个人账号操作',
    auth: '无官方入口',
    status: 'pending',
  },
  {
    id: 'weibo-bilibili', name: '微博 / Bilibili', category: 'social', categoryLabel: '社交',
    region: 'cn', regionLabel: '中国',
    description: '未找到官方 MCP。',
    scopes: '不预置',
    auth: '无官方入口',
    status: 'pending',
  },
  {
    id: 'feishu', name: '飞书 / Lark', category: 'office', categoryLabel: '效率办公',
    region: 'cn', regionLabel: '中国',
    description: '消息、日程、待办、文档、多维表格、审批。',
    scopes: '消息收发、日程、待办、文档读写（逐项勾选）',
    auth: 'OAuth / 官方 CLI 授权',
        docsUrl: 'https://open.feishu.cn', status: 'verified',
  },
  {
    id: 'dingtalk', name: '钉钉', category: 'office', categoryLabel: '效率办公',
    region: 'cn', regionLabel: '中国',
    description: '消息、DING、日历、待办、通讯录、审批。',
    scopes: '消息、DING、日历、待办、通讯录、审批',
    auth: 'OAuth / 企业授权',
        docsUrl: 'https://open.dingtalk.com/document/ai-dev/dingtalk-server-api-mcp-overview', status: 'verified',
  },
  {
    id: 'wecom', name: '企业微信', category: 'office', categoryLabel: '效率办公',
    region: 'cn', regionLabel: '中国',
    description: '消息、文档、日程、会议、通讯录（小团队范围先行）。',
    scopes: '消息、文档、日程、会议、通讯录',
    auth: '企业授权 / CLI 授权',
        docsUrl: 'https://work.weixin.qq.com/nl/index/aicli', status: 'verified',
  },
  {
    id: 'tencent-docs', name: '腾讯文档', category: 'office', categoryLabel: '效率办公',
    region: 'cn', regionLabel: '中国',
    description: '文档创建/编辑、知识库、AI PPT。',
    scopes: '文档创建/编辑、知识库、AI PPT',
    auth: 'OAuth',
        docsUrl: 'https://docs.qq.com/open/document/mcp/', status: 'verified',
  },
  {
    id: 'wps', name: 'WPS', category: 'office', categoryLabel: '效率办公',
    region: 'cn', regionLabel: '中国',
    description: '文档读写（以平台文档为准）。',
    scopes: '文档读写',
    auth: 'OAuth / 开放平台',
        docsUrl: 'https://open.wps.cn/documents/app-integration-dev/mcp-server/introduction', status: 'verified',
  },
  {
    id: 'yuque', name: '语雀', category: 'office', categoryLabel: '效率办公',
    region: 'cn', regionLabel: '中国',
    description: '知识库读写。',
    scopes: '知识库读写',
    auth: 'API Token / OAuth',
        docsUrl: 'https://github.com/yuque/yuque-mcp-server', status: 'verified',
  },
  {
    id: 'tencent-meeting', name: '腾讯会议', category: 'office', categoryLabel: '效率办公',
    region: 'cn', regionLabel: '中国',
    description: '会议创建/日程（以文档为准）。',
    scopes: '会议创建/日程',
    auth: 'OAuth',
        docsUrl: 'https://cloud.tencent.com/document/product/1095/133826', status: 'guide',
  },
  {
    id: 'notion', name: 'Notion', category: 'office', categoryLabel: '效率办公',
    region: 'us', regionLabel: '美国',
    description: '工作区搜索、页面/数据库读写；部分搜索需 Business/Enterprise。',
    scopes: '工作区搜索、页面/数据库读写',
    auth: 'OAuth',
        docsUrl: 'https://mcp.notion.com/mcp', status: 'verified',
  },
  {
    id: 'slack', name: 'Slack', category: 'office', categoryLabel: '效率办公',
    region: 'us', regionLabel: '美国',
    description: '消息搜索与收发、频道、文件、成员。',
    scopes: '消息读写（需工作区管理员审批客户端）',
    auth: 'OAuth',
        docsUrl: 'https://mcp.slack.com/mcp', status: 'verified',
  },
  {
    id: 'github', name: 'GitHub', category: 'office', categoryLabel: '效率办公',
    region: 'us', regionLabel: '美国',
    description: '仓库/代码/Issue/PR 读写；默认建议只读。',
    scopes: '仓库/代码/Issue/PR 读写',
    auth: 'OAuth / PAT；/readonly 只读端点',
        docsUrl: 'https://api.githubcopilot.com/mcp/', status: 'verified',
  },
  {
    id: 'tencent-skillhub', name: '腾讯 SkillHub', category: 'office', categoryLabel: '效率办公',
    region: 'cn', regionLabel: '中国',
    description: '技能发现与安装引导（Skill，非 MCP 本身）。',
    scopes: '技能发现与安装引导',
    auth: '平台账号',
        docsUrl: 'https://skillhub.tencent.com/skills', status: 'verified',
  },
  {
    id: 'aliyun-skills', name: '阿里云 Agent Skills', category: 'office', categoryLabel: '效率办公',
    region: 'cn', regionLabel: '中国',
    description: '技能发现与安装引导（Skill，非 MCP 本身）。',
    scopes: '技能发现与安装引导',
    auth: '平台账号',
        docsUrl: 'https://skills.aliyun.com/', status: 'verified',
  },
  {
    id: 'gmail', name: 'Gmail', category: 'email', categoryLabel: '邮箱',
    region: 'us', regionLabel: '美国',
    description: '搜索、读信、管理标签、建草稿。官方 MCP 没有发送工具。',
    scopes: '读信、建草稿；不含发送',
    auth: '自有 Google Cloud OAuth；需加入 Workspace Developer Preview',
        docsUrl: 'https://gmailmcp.googleapis.com/mcp/v1', status: 'verified',
  },
  {
    id: 'microsoft-365', name: 'Microsoft 365 / Outlook', category: 'email', categoryLabel: '邮箱',
    region: 'us', regionLabel: '美国',
    description: '邮件创建/回复/语义搜索、日历增删改；发送行为以微软文档为准，使用前重核。预览版不建议生产使用。',
    scopes: '邮件创建/回复/语义搜索、日历增删改',
    auth: 'Entra OAuth；需 Microsoft 365 Copilot 许可证',
        docsUrl: 'https://github.com/microsoft/mcp', status: 'guide',
  },
  {
    id: 'qq-mail', name: 'QQ 邮箱', category: 'email', categoryLabel: '邮箱',
    region: 'cn', regionLabel: '中国',
    description: '邮件读写引导（Skill，非 MCP）。',
    scopes: '邮件读写引导',
    auth: '邮箱授权（以仓库说明为准）',
        docsUrl: 'https://github.com/Tencent/AgentlyMail', status: 'guide',
  },
  {
    id: 'imap-generic', name: '其他 IMAP 邮箱', category: 'email', categoryLabel: '邮箱',
    region: 'global', regionLabel: '通用',
    description: '无厂商官方 MCP；社区方案为自托管。',
    scopes: '不预置；仅在用户明确要求时以自托管方案引导，并警告凭据风险',
    auth: 'IMAP 账号密码 / 应用专用密码',
    status: 'pending',
  },
  {
    id: 'mcdonalds-cn', name: '麦当劳中国', category: 'food', categoryLabel: '点餐外卖',
    region: 'cn', regionLabel: '中国',
    description: '麦麦日历、优惠领取、点餐下单；支付跳回 App 完成。',
    scopes: '优惠查询、点餐下单（写操作，每次确认）',
    auth: '扫码登录后申请 MCP Token（Bearer）',
        docsUrl: 'https://open.mcd.cn/mcp/doc', status: 'verified',
  },
  {
    id: 'luckin', name: '瑞幸咖啡', category: 'food', categoryLabel: '点餐外卖',
    region: 'cn', regionLabel: '中国',
    description: '查门店、选品、匹配优惠券、下单取餐码；仅到店自取，支付扫码完成。',
    scopes: '门店/商品查询、下单（写操作，每次确认）',
    auth: '登录后复制 Token（约保留一个月）',
        docsUrl: 'http://open.lkcoffee.com', status: 'verified',
  },
  {
    id: 'meituan-paotui', name: '美团 — 跑腿 / 红包助手', category: 'food', categoryLabel: '点餐外卖',
    region: 'cn', regionLabel: '中国',
    description: '跑腿帮取/帮送/帮买（费用预览 + 两步确认）；红包领取；没有找到点外卖的官方 Skill。',
    scopes: '跑腿帮取/帮送/帮买、红包领取',
    auth: '本人账号授权',
        docsUrl: 'https://github.com/meituan/MT-Paotui-For-Client', status: 'guide',
  },
  {
    id: 'meituan-waimai', name: '美团外卖（点餐）', category: 'food', categoryLabel: '点餐外卖',
    region: 'cn', regionLabel: '中国',
    description: '未找到面向个人的点外卖官方 MCP/Skill。',
    scopes: '不预置点餐能力，不伪造',
    auth: '无官方入口',
    status: 'pending',
  },
  {
    id: 'eleme', name: '饿了么', category: 'food', categoryLabel: '点餐外卖',
    region: 'cn', regionLabel: '中国',
    description: '未找到官方 MCP。',
    scopes: '不预置',
    auth: '无官方入口',
    status: 'pending',
  },
  {
    id: 'uber-eats', name: 'Uber Eats', category: 'food', categoryLabel: '点餐外卖',
    region: 'us', regionLabel: '美国',
    description: '目录收录 ubereats.com/mcp；端点未逐项核实；消费者端以社区浏览器自动化封装为主，不预置。',
    scopes: '浏览餐厅/下单（以目录与实际授权为准）',
    auth: '目录收录为准，端点未逐项核实',
        docsUrl: 'https://ubereats.com/mcp', status: 'guide',
  },
  {
    id: 'doordash', name: 'DoorDash', category: 'food', categoryLabel: '点餐外卖',
    region: 'us', regionLabel: '美国',
    description: '无官方 MCP。社区封装需账号密码直连，不作为预置项。',
    scopes: '不预置',
    auth: '无官方入口',
    status: 'pending',
  },
  {
    id: 'zomato', name: 'Zomato', category: 'food', categoryLabel: '点餐外卖',
    region: 'us', regionLabel: '美国 / 印度',
    description: '搜餐厅、建购物车、下单、跟踪、二维码支付。',
    scopes: '搜餐厅、建购物车、下单、跟踪、二维码支付',
    auth: 'OAuth / 平台授权',
        docsUrl: 'https://mcp-server.zomato.com', status: 'verified',
  },
  {
    id: 'mixue', name: '蜜雪冰城', category: 'food', categoryLabel: '点餐外卖',
    region: 'cn', regionLabel: '中国',
    description: 'AI 点单、领券。',
    scopes: 'AI 点单、领券',
    auth: '支付宝 AI 开放平台授权',
        docsUrl: 'http://open.alipay.com', status: 'guide',
  },
  {
    id: 'didi', name: '滴滴出行', category: 'ride', categoryLabel: '打车出行',
    region: 'cn', regionLabel: '中国',
    description: '估价、叫车、查单、取消；或只生成回 App 下单的链接（默认推荐）。',
    scopes: '估价（只读）、行程查询（只读）、直接下单（写操作，默认不勾）',
    auth: 'MCP Key（写在 URL 里即凭据，勿入日志）',
        docsUrl: 'https://mcp.didichuxing.com/', status: 'verified',
  },
  {
    id: 'amap', name: '高德地图', category: 'ride', categoryLabel: '打车出行',
    region: 'cn', regionLabel: '中国',
    description: '地理编码、POI、路径规划、天气；打车/导航给唤端链接回 App。',
    scopes: '地理编码、POI、路径规划、天气',
    auth: '应用 Key',
        docsUrl: 'https://developer.amap.com/api/mcp-server', status: 'verified',
  },
  {
    id: 'baidu-map', name: '百度地图', category: 'ride', categoryLabel: '打车出行',
    region: 'cn', regionLabel: '中国',
    description: '地理编码、POI、路线、天气路况。',
    scopes: '地理编码、POI、路线、天气路况',
    auth: '开放平台 AK',
        docsUrl: 'https://mcp.map.baidu.com/mcp', status: 'verified',
  },
  {
    id: 'tencent-map', name: '腾讯地图', category: 'ride', categoryLabel: '打车出行',
    region: 'cn', regionLabel: '中国',
    description: '地理编码、POI、路线、沿途搜索（高级接口付费）。',
    scopes: '地理编码、POI、路线、沿途搜索',
    auth: 'WebServiceAPI Key + 配额',
        docsUrl: 'https://mcp.map.qq.com/mcp', status: 'verified',
  },
  {
    id: 'uber', name: 'Uber', category: 'ride', categoryLabel: '打车出行',
    region: 'us', regionLabel: '美国',
    description: '实时估价与比价；叫车动作交回官方 Uber App。',
    scopes: '估价/比价（只读）',
    auth: 'OAuth（Uber 开发者应用；request 特权 scope 需审批）',
        docsUrl: 'https://mcp.uber.com/claude/rides-3p/mcp', status: 'verified',
  },
  {
    id: 'lyft', name: 'Lyft', category: 'ride', categoryLabel: '打车出行',
    region: 'us', regionLabel: '美国',
    description: '无可达官方 MCP。社区封装为浏览器自动化，且 ToS 禁止未授权自动化访问。',
    scopes: '不预置',
    auth: '无官方入口',
    status: 'pending',
  },
  {
    id: 'fliggy-flyai', name: '飞猪 FlyAI（旅行）', category: 'ride', categoryLabel: '打车出行',
    region: 'cn', regionLabel: '中国',
    description: '机票/酒店/门票查询，结果附预订链接（只查询，不代付）。',
    scopes: '机票/酒店/门票查询',
    auth: '无 Key 可用，配 Key 更丰富',
        docsUrl: 'https://github.com/alibaba-flyai/flyai-skill', status: 'guide',
  },
  {
    id: 'stock-agent', name: 'stock-agent（行情，本地）', category: 'office', categoryLabel: '效率办公',
    region: 'global', regionLabel: '内置',
    description: '本地 stdio MCP，8 个只读行情工具，无下单工具。',
    scopes: '行情/信号只读',
    auth: '本地进程，无账号',
    status: 'verified',
  },
  {
    id: 'local-skill-router', name: 'local-skill-router（聚合技能，本地）', category: 'office', categoryLabel: '效率办公',
    region: 'global', regionLabel: '内置',
    description: '内置分类路由技能：办公 / 研究 / 开发 / 媒体四类，推荐候选并说明来源与匹配理由。不是 MCP，是 Skill。',
    scopes: '只读推荐',
    auth: '无',
    status: 'verified',
  },
]
