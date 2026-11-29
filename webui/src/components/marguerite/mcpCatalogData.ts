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
 * Staging 默认数据：与 MCP-CATALOG.md 一致的代表性子集（每类 2–3 项），
 * 完整 44 项见 MCP-CATALOG.md。本组件不发起任何网络请求、不执行授权，
 * “请求授权”只发出事件，由宿主按 AUTHORIZATION-FLOW.md 接管。
 */
export const DEFAULT_ITEMS: McpCatalogItem[] = [
  {
    id: 'didi', name: '滴滴出行', category: 'ride', categoryLabel: '打车出行',
    region: 'cn', regionLabel: '中国',
    description: '估价、叫车、查单、取消；或只生成回 App 下单的链接（默认推荐）。',
    scopes: '估价（只读）、行程查询（只读）、直接下单（写操作，默认不勾）',
    auth: 'MCP Key（写在 URL 里即凭据，勿入日志）',
    docsUrl: 'https://mcp.didichuxing.com/', status: 'verified',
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
    id: 'feishu', name: '飞书 / Lark', category: 'office', categoryLabel: '效率办公',
    region: 'cn', regionLabel: '中国',
    description: '消息、日程、待办、文档、多维表格、审批。',
    scopes: '消息收发、日程、待办、文档读写（逐项勾选）',
    auth: 'OAuth / 官方 CLI 授权',
    docsUrl: 'https://open.feishu.cn', status: 'verified',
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
    id: 'slack', name: 'Slack', category: 'office', categoryLabel: '效率办公',
    region: 'us', regionLabel: '美国',
    description: '消息搜索与收发、频道、文件、成员。',
    scopes: '消息读写（需工作区管理员审批客户端）',
    auth: 'OAuth',
    docsUrl: 'https://mcp.slack.com/mcp', status: 'verified',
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
    id: 'x', name: 'X', category: 'social', categoryLabel: '社交',
    region: 'us', regionLabel: '美国',
    description: '读帖、搜索、趋势；可发布文章；有只读模式。',
    scopes: '读帖/搜索、发布（逐项勾选）',
    auth: '自有 X 开发者应用 OAuth，按量计费',
    docsUrl: 'https://api.x.com/mcp', status: 'verified',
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
    id: 'lyft', name: 'Lyft', category: 'ride', categoryLabel: '打车出行',
    region: 'us', regionLabel: '美国',
    description: '无可达官方 MCP。社区封装为浏览器自动化，且 ToS 禁止未授权自动化访问。',
    scopes: '不预置',
    auth: '无官方入口',
    status: 'pending',
  },
  {
    id: 'instagram', name: 'Instagram / Facebook（自然发帖）', category: 'social', categoryLabel: '社交',
    region: 'us', regionLabel: '美国',
    description: 'Meta 官方只有广告、开发者工具、WhatsApp Business，没有自然发帖 MCP。',
    scopes: '不预置发帖',
    auth: '无官方入口',
    status: 'pending',
  },
  {
    id: 'stock-agent', name: 'stock-agent（行情，本地）', category: 'office', categoryLabel: '效率办公',
    region: 'global', regionLabel: '内置',
    description: '本地 stdio MCP，8 个只读行情工具，无下单工具。',
    scopes: '行情/信号只读',
    auth: '本地进程，无账号',
    status: 'verified',
  },
]
