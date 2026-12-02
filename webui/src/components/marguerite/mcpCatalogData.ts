/**
 * mcpCatalogData.ts - preconfigured MCP directory data.
 *
 * Data decision (2026-12-02, MCP P0): the full 44 items, matching
 * docs/design/mcp-catalog-2026-11-29.md item for item (42 third-party
 * services + 2 built-in local items; 25 verified, 7 guide, 12 pending).
 * This is NOT a "curated 12" subset. The 2026-11-29 audit note saying the
 * component only had 12 items is outdated.
 *
 * i18n: every user-facing string lives in the locale files under
 * mcp.catalog.items.<id>.{name,description,scopes,auth}; this module only
 * carries key references, so no Chinese is hardcoded here. Category and
 * region labels resolve through mcp.catalog.category* / mcp.catalog.region*
 * in McpCatalog.vue. Names are brand names, translated per locale like any
 * other catalog copy.
 *
 * local-skill-router (L2) is documented here and in the catalog doc only;
 * it has no implementation or live-test record in the repo (unlike L1
 * stock-agent, which was live-tested 2026-11-29). Its "verified" status
 * means "built-in Skill entry confirmed", not "implemented and tested".
 *
 * This module is pure data + types; it makes no network requests.
 */
export type McpStatus = 'verified' | 'guide' | 'pending'
export type McpCategory = 'social' | 'office' | 'email' | 'food' | 'ride'
export type McpRegion = 'cn' | 'us' | 'global'

export interface McpCatalogItem {
  id: string
  nameKey: string
  category: McpCategory
  region: McpRegion
  descriptionKey: string
  scopesKey: string
  authKey: string
  /** Only for items whose region label does not follow the region mapping
   *  (global items split across regionGlobal/regionGeneric/regionBuiltin,
   *  and zomato, whose label is "United States / India"). */
  regionLabelKey?: string
  docsUrl?: string
  status: McpStatus
}

export const DEFAULT_ITEMS: McpCatalogItem[] = [
  {
    id: 'x', nameKey: 'mcp.catalog.items.x.name', category: 'social',
    region: 'us',
    descriptionKey: 'mcp.catalog.items.x.description',
    scopesKey: 'mcp.catalog.items.x.scopes',
    authKey: 'mcp.catalog.items.x.auth',
    docsUrl: 'https://api.x.com/mcp', status: 'verified',
  },
  {
    id: 'meta-ads-whatsapp', nameKey: 'mcp.catalog.items.meta-ads-whatsapp.name', category: 'social',
    region: 'us',
    descriptionKey: 'mcp.catalog.items.meta-ads-whatsapp.description',
    scopesKey: 'mcp.catalog.items.meta-ads-whatsapp.scopes',
    authKey: 'mcp.catalog.items.meta-ads-whatsapp.auth',
    docsUrl: 'https://mcp.facebook.com/ads', status: 'verified',
  },
  {
    id: 'meta-natural', nameKey: 'mcp.catalog.items.meta-natural.name', category: 'social',
    region: 'us',
    descriptionKey: 'mcp.catalog.items.meta-natural.description',
    scopesKey: 'mcp.catalog.items.meta-natural.scopes',
    authKey: 'mcp.catalog.items.meta-natural.auth',
    status: 'pending',
  },
  {
    id: 'tiktok', nameKey: 'mcp.catalog.items.tiktok.name', category: 'social',
    region: 'global',
    regionLabelKey: 'mcp.catalog.regionGlobal',
    descriptionKey: 'mcp.catalog.items.tiktok.description',
    scopesKey: 'mcp.catalog.items.tiktok.scopes',
    authKey: 'mcp.catalog.items.tiktok.auth',
    status: 'pending',
  },
  {
    id: 'linkedin', nameKey: 'mcp.catalog.items.linkedin.name', category: 'social',
    region: 'us',
    descriptionKey: 'mcp.catalog.items.linkedin.description',
    scopesKey: 'mcp.catalog.items.linkedin.scopes',
    authKey: 'mcp.catalog.items.linkedin.auth',
    status: 'pending',
  },
  {
    id: 'youtube', nameKey: 'mcp.catalog.items.youtube.name', category: 'social',
    region: 'us',
    descriptionKey: 'mcp.catalog.items.youtube.description',
    scopesKey: 'mcp.catalog.items.youtube.scopes',
    authKey: 'mcp.catalog.items.youtube.auth',
    status: 'pending',
  },
  {
    id: 'douyin', nameKey: 'mcp.catalog.items.douyin.name', category: 'social',
    region: 'cn',
    descriptionKey: 'mcp.catalog.items.douyin.description',
    scopesKey: 'mcp.catalog.items.douyin.scopes',
    authKey: 'mcp.catalog.items.douyin.auth',
    docsUrl: 'https://developer.open-douyin.com/docs/resource/zh-CN/dop/ability/mcp-service/mcp-service-desc', status: 'verified',
  },
  {
    id: 'xiaohongshu', nameKey: 'mcp.catalog.items.xiaohongshu.name', category: 'social',
    region: 'cn',
    descriptionKey: 'mcp.catalog.items.xiaohongshu.description',
    scopesKey: 'mcp.catalog.items.xiaohongshu.scopes',
    authKey: 'mcp.catalog.items.xiaohongshu.auth',
    status: 'pending',
  },
  {
    id: 'wechat', nameKey: 'mcp.catalog.items.wechat.name', category: 'social',
    region: 'cn',
    descriptionKey: 'mcp.catalog.items.wechat.description',
    scopesKey: 'mcp.catalog.items.wechat.scopes',
    authKey: 'mcp.catalog.items.wechat.auth',
    status: 'pending',
  },
  {
    id: 'weibo-bilibili', nameKey: 'mcp.catalog.items.weibo-bilibili.name', category: 'social',
    region: 'cn',
    descriptionKey: 'mcp.catalog.items.weibo-bilibili.description',
    scopesKey: 'mcp.catalog.items.weibo-bilibili.scopes',
    authKey: 'mcp.catalog.items.weibo-bilibili.auth',
    status: 'pending',
  },
  {
    id: 'feishu', nameKey: 'mcp.catalog.items.feishu.name', category: 'office',
    region: 'cn',
    descriptionKey: 'mcp.catalog.items.feishu.description',
    scopesKey: 'mcp.catalog.items.feishu.scopes',
    authKey: 'mcp.catalog.items.feishu.auth',
    docsUrl: 'https://open.feishu.cn', status: 'verified',
  },
  {
    id: 'dingtalk', nameKey: 'mcp.catalog.items.dingtalk.name', category: 'office',
    region: 'cn',
    descriptionKey: 'mcp.catalog.items.dingtalk.description',
    scopesKey: 'mcp.catalog.items.dingtalk.scopes',
    authKey: 'mcp.catalog.items.dingtalk.auth',
    docsUrl: 'https://open.dingtalk.com/document/ai-dev/dingtalk-server-api-mcp-overview', status: 'verified',
  },
  {
    id: 'wecom', nameKey: 'mcp.catalog.items.wecom.name', category: 'office',
    region: 'cn',
    descriptionKey: 'mcp.catalog.items.wecom.description',
    scopesKey: 'mcp.catalog.items.wecom.scopes',
    authKey: 'mcp.catalog.items.wecom.auth',
    docsUrl: 'https://work.weixin.qq.com/nl/index/aicli', status: 'verified',
  },
  {
    id: 'tencent-docs', nameKey: 'mcp.catalog.items.tencent-docs.name', category: 'office',
    region: 'cn',
    descriptionKey: 'mcp.catalog.items.tencent-docs.description',
    scopesKey: 'mcp.catalog.items.tencent-docs.scopes',
    authKey: 'mcp.catalog.items.tencent-docs.auth',
    docsUrl: 'https://docs.qq.com/open/document/mcp/', status: 'verified',
  },
  {
    id: 'wps', nameKey: 'mcp.catalog.items.wps.name', category: 'office',
    region: 'cn',
    descriptionKey: 'mcp.catalog.items.wps.description',
    scopesKey: 'mcp.catalog.items.wps.scopes',
    authKey: 'mcp.catalog.items.wps.auth',
    docsUrl: 'https://open.wps.cn/documents/app-integration-dev/mcp-server/introduction', status: 'verified',
  },
  {
    id: 'yuque', nameKey: 'mcp.catalog.items.yuque.name', category: 'office',
    region: 'cn',
    descriptionKey: 'mcp.catalog.items.yuque.description',
    scopesKey: 'mcp.catalog.items.yuque.scopes',
    authKey: 'mcp.catalog.items.yuque.auth',
    docsUrl: 'https://github.com/yuque/yuque-mcp-server', status: 'verified',
  },
  {
    id: 'tencent-meeting', nameKey: 'mcp.catalog.items.tencent-meeting.name', category: 'office',
    region: 'cn',
    descriptionKey: 'mcp.catalog.items.tencent-meeting.description',
    scopesKey: 'mcp.catalog.items.tencent-meeting.scopes',
    authKey: 'mcp.catalog.items.tencent-meeting.auth',
    docsUrl: 'https://cloud.tencent.com/document/product/1095/133826', status: 'guide',
  },
  {
    id: 'notion', nameKey: 'mcp.catalog.items.notion.name', category: 'office',
    region: 'us',
    descriptionKey: 'mcp.catalog.items.notion.description',
    scopesKey: 'mcp.catalog.items.notion.scopes',
    authKey: 'mcp.catalog.items.notion.auth',
    docsUrl: 'https://mcp.notion.com/mcp', status: 'verified',
  },
  {
    id: 'slack', nameKey: 'mcp.catalog.items.slack.name', category: 'office',
    region: 'us',
    descriptionKey: 'mcp.catalog.items.slack.description',
    scopesKey: 'mcp.catalog.items.slack.scopes',
    authKey: 'mcp.catalog.items.slack.auth',
    docsUrl: 'https://mcp.slack.com/mcp', status: 'verified',
  },
  {
    id: 'github', nameKey: 'mcp.catalog.items.github.name', category: 'office',
    region: 'us',
    descriptionKey: 'mcp.catalog.items.github.description',
    scopesKey: 'mcp.catalog.items.github.scopes',
    authKey: 'mcp.catalog.items.github.auth',
    docsUrl: 'https://api.githubcopilot.com/mcp/', status: 'verified',
  },
  {
    id: 'tencent-skillhub', nameKey: 'mcp.catalog.items.tencent-skillhub.name', category: 'office',
    region: 'cn',
    descriptionKey: 'mcp.catalog.items.tencent-skillhub.description',
    scopesKey: 'mcp.catalog.items.tencent-skillhub.scopes',
    authKey: 'mcp.catalog.items.tencent-skillhub.auth',
    docsUrl: 'https://skillhub.tencent.com/skills', status: 'verified',
  },
  {
    id: 'aliyun-skills', nameKey: 'mcp.catalog.items.aliyun-skills.name', category: 'office',
    region: 'cn',
    descriptionKey: 'mcp.catalog.items.aliyun-skills.description',
    scopesKey: 'mcp.catalog.items.aliyun-skills.scopes',
    authKey: 'mcp.catalog.items.aliyun-skills.auth',
    docsUrl: 'https://skills.aliyun.com/', status: 'verified',
  },
  {
    id: 'gmail', nameKey: 'mcp.catalog.items.gmail.name', category: 'email',
    region: 'us',
    descriptionKey: 'mcp.catalog.items.gmail.description',
    scopesKey: 'mcp.catalog.items.gmail.scopes',
    authKey: 'mcp.catalog.items.gmail.auth',
    docsUrl: 'https://gmailmcp.googleapis.com/mcp/v1', status: 'verified',
  },
  {
    id: 'microsoft-365', nameKey: 'mcp.catalog.items.microsoft-365.name', category: 'email',
    region: 'us',
    descriptionKey: 'mcp.catalog.items.microsoft-365.description',
    scopesKey: 'mcp.catalog.items.microsoft-365.scopes',
    authKey: 'mcp.catalog.items.microsoft-365.auth',
    docsUrl: 'https://github.com/microsoft/mcp', status: 'guide',
  },
  {
    id: 'qq-mail', nameKey: 'mcp.catalog.items.qq-mail.name', category: 'email',
    region: 'cn',
    descriptionKey: 'mcp.catalog.items.qq-mail.description',
    scopesKey: 'mcp.catalog.items.qq-mail.scopes',
    authKey: 'mcp.catalog.items.qq-mail.auth',
    docsUrl: 'https://github.com/Tencent/AgentlyMail', status: 'guide',
  },
  {
    id: 'imap-generic', nameKey: 'mcp.catalog.items.imap-generic.name', category: 'email',
    region: 'global',
    regionLabelKey: 'mcp.catalog.regionGeneric',
    descriptionKey: 'mcp.catalog.items.imap-generic.description',
    scopesKey: 'mcp.catalog.items.imap-generic.scopes',
    authKey: 'mcp.catalog.items.imap-generic.auth',
    status: 'pending',
  },
  {
    id: 'mcdonalds-cn', nameKey: 'mcp.catalog.items.mcdonalds-cn.name', category: 'food',
    region: 'cn',
    descriptionKey: 'mcp.catalog.items.mcdonalds-cn.description',
    scopesKey: 'mcp.catalog.items.mcdonalds-cn.scopes',
    authKey: 'mcp.catalog.items.mcdonalds-cn.auth',
    docsUrl: 'https://open.mcd.cn/mcp/doc', status: 'verified',
  },
  {
    id: 'luckin', nameKey: 'mcp.catalog.items.luckin.name', category: 'food',
    region: 'cn',
    descriptionKey: 'mcp.catalog.items.luckin.description',
    scopesKey: 'mcp.catalog.items.luckin.scopes',
    authKey: 'mcp.catalog.items.luckin.auth',
    docsUrl: 'http://open.lkcoffee.com', status: 'verified',
  },
  {
    id: 'meituan-paotui', nameKey: 'mcp.catalog.items.meituan-paotui.name', category: 'food',
    region: 'cn',
    descriptionKey: 'mcp.catalog.items.meituan-paotui.description',
    scopesKey: 'mcp.catalog.items.meituan-paotui.scopes',
    authKey: 'mcp.catalog.items.meituan-paotui.auth',
    docsUrl: 'https://github.com/meituan/MT-Paotui-For-Client', status: 'guide',
  },
  {
    id: 'meituan-waimai', nameKey: 'mcp.catalog.items.meituan-waimai.name', category: 'food',
    region: 'cn',
    descriptionKey: 'mcp.catalog.items.meituan-waimai.description',
    scopesKey: 'mcp.catalog.items.meituan-waimai.scopes',
    authKey: 'mcp.catalog.items.meituan-waimai.auth',
    status: 'pending',
  },
  {
    id: 'eleme', nameKey: 'mcp.catalog.items.eleme.name', category: 'food',
    region: 'cn',
    descriptionKey: 'mcp.catalog.items.eleme.description',
    scopesKey: 'mcp.catalog.items.eleme.scopes',
    authKey: 'mcp.catalog.items.eleme.auth',
    status: 'pending',
  },
  {
    id: 'uber-eats', nameKey: 'mcp.catalog.items.uber-eats.name', category: 'food',
    region: 'us',
    descriptionKey: 'mcp.catalog.items.uber-eats.description',
    scopesKey: 'mcp.catalog.items.uber-eats.scopes',
    authKey: 'mcp.catalog.items.uber-eats.auth',
    docsUrl: 'https://ubereats.com/mcp', status: 'guide',
  },
  {
    id: 'doordash', nameKey: 'mcp.catalog.items.doordash.name', category: 'food',
    region: 'us',
    descriptionKey: 'mcp.catalog.items.doordash.description',
    scopesKey: 'mcp.catalog.items.doordash.scopes',
    authKey: 'mcp.catalog.items.doordash.auth',
    status: 'pending',
  },
  {
    id: 'zomato', nameKey: 'mcp.catalog.items.zomato.name', category: 'food',
    region: 'us',
    regionLabelKey: 'mcp.catalog.items.zomato.regionLabel',
    descriptionKey: 'mcp.catalog.items.zomato.description',
    scopesKey: 'mcp.catalog.items.zomato.scopes',
    authKey: 'mcp.catalog.items.zomato.auth',
    docsUrl: 'https://mcp-server.zomato.com', status: 'verified',
  },
  {
    id: 'mixue', nameKey: 'mcp.catalog.items.mixue.name', category: 'food',
    region: 'cn',
    descriptionKey: 'mcp.catalog.items.mixue.description',
    scopesKey: 'mcp.catalog.items.mixue.scopes',
    authKey: 'mcp.catalog.items.mixue.auth',
    docsUrl: 'http://open.alipay.com', status: 'guide',
  },
  {
    id: 'didi', nameKey: 'mcp.catalog.items.didi.name', category: 'ride',
    region: 'cn',
    descriptionKey: 'mcp.catalog.items.didi.description',
    scopesKey: 'mcp.catalog.items.didi.scopes',
    authKey: 'mcp.catalog.items.didi.auth',
    docsUrl: 'https://mcp.didichuxing.com/', status: 'verified',
  },
  {
    id: 'amap', nameKey: 'mcp.catalog.items.amap.name', category: 'ride',
    region: 'cn',
    descriptionKey: 'mcp.catalog.items.amap.description',
    scopesKey: 'mcp.catalog.items.amap.scopes',
    authKey: 'mcp.catalog.items.amap.auth',
    docsUrl: 'https://developer.amap.com/api/mcp-server', status: 'verified',
  },
  {
    id: 'baidu-map', nameKey: 'mcp.catalog.items.baidu-map.name', category: 'ride',
    region: 'cn',
    descriptionKey: 'mcp.catalog.items.baidu-map.description',
    scopesKey: 'mcp.catalog.items.baidu-map.scopes',
    authKey: 'mcp.catalog.items.baidu-map.auth',
    docsUrl: 'https://mcp.map.baidu.com/mcp', status: 'verified',
  },
  {
    id: 'tencent-map', nameKey: 'mcp.catalog.items.tencent-map.name', category: 'ride',
    region: 'cn',
    descriptionKey: 'mcp.catalog.items.tencent-map.description',
    scopesKey: 'mcp.catalog.items.tencent-map.scopes',
    authKey: 'mcp.catalog.items.tencent-map.auth',
    docsUrl: 'https://mcp.map.qq.com/mcp', status: 'verified',
  },
  {
    id: 'uber', nameKey: 'mcp.catalog.items.uber.name', category: 'ride',
    region: 'us',
    descriptionKey: 'mcp.catalog.items.uber.description',
    scopesKey: 'mcp.catalog.items.uber.scopes',
    authKey: 'mcp.catalog.items.uber.auth',
    docsUrl: 'https://mcp.uber.com/claude/rides-3p/mcp', status: 'verified',
  },
  {
    id: 'lyft', nameKey: 'mcp.catalog.items.lyft.name', category: 'ride',
    region: 'us',
    descriptionKey: 'mcp.catalog.items.lyft.description',
    scopesKey: 'mcp.catalog.items.lyft.scopes',
    authKey: 'mcp.catalog.items.lyft.auth',
    status: 'pending',
  },
  {
    id: 'fliggy-flyai', nameKey: 'mcp.catalog.items.fliggy-flyai.name', category: 'ride',
    region: 'cn',
    descriptionKey: 'mcp.catalog.items.fliggy-flyai.description',
    scopesKey: 'mcp.catalog.items.fliggy-flyai.scopes',
    authKey: 'mcp.catalog.items.fliggy-flyai.auth',
    docsUrl: 'https://github.com/alibaba-flyai/flyai-skill', status: 'guide',
  },
  {
    id: 'stock-agent', nameKey: 'mcp.catalog.items.stock-agent.name', category: 'office',
    region: 'global',
    regionLabelKey: 'mcp.catalog.regionBuiltin',
    descriptionKey: 'mcp.catalog.items.stock-agent.description',
    scopesKey: 'mcp.catalog.items.stock-agent.scopes',
    authKey: 'mcp.catalog.items.stock-agent.auth',
    status: 'verified',
  },
  {
    id: 'local-skill-router', nameKey: 'mcp.catalog.items.local-skill-router.name', category: 'office',
    region: 'global',
    regionLabelKey: 'mcp.catalog.regionBuiltin',
    descriptionKey: 'mcp.catalog.items.local-skill-router.description',
    scopesKey: 'mcp.catalog.items.local-skill-router.scopes',
    authKey: 'mcp.catalog.items.local-skill-router.auth',
    status: 'verified',
  },
]
