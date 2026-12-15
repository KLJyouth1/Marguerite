package app.marguerite.phone

import java.net.URI

/**
 * MCP 预置目录（muse 推送，单一事实源桌面端
 * `webui/src/components/marguerite/mcpCatalogData.ts` 的 44 项目录）。
 *
 * 诚实边界（与桌面同纪律）：
 * - 桌面目录条目只收录 verified / guide；pending「待核实」不上手机。
 *   OFFICIAL 是单独的官方运行时预设，用 needs_key 表示待授权诊断，不冒充 verified。
 * - docsUrl 是文档链接而非可连端点——只有 endpoint 已核实的条目才预填 URL；
 *   其余条目仍须用户按文档自行获取，绝不伪造「一键连上」。
 * - 其他 MCP 的授权与执行仍在桌面网关侧；官方预设只在手机端直接做
 *   initialize / tools/list 只读诊断，不发送 tools/call，也不执行交易。
 */
data class McpPreset(
    val name: String,
    val category: String,
    val description: String,
    val scopes: String,
    val docsUrl: String?,
    val status: String,
    /** 可直接填入 MCP 客户端的端点；null 表示需按文档获取，绝不拿 docsUrl 冒充。 */
    val endpoint: String? = null,
    /** 官方 Key 是会话内输入，不代表已授权、已连接或已完成诊断。 */
    val keyRequired: Boolean = false,
    val applyUrl: String? = null,
    val manageUrl: String? = null,
    val requiredScopes: List<String> = emptyList(),
    val connected: Boolean = false,
)

object McpPresets {
    /** 选中预设时只带已核实 endpoint；没有 endpoint 的 guide 保持空白，绝不拿文档页冒充服务器。 */
    fun editorUrl(name: String): String = ALL.firstOrNull { it.name == name }?.endpoint.orEmpty()

    /**
     * 站点 base URL 与 OfficialAccount 使用同一个 BuildConfig 来源；测试注入的 localhost、
     * 子路径或 CI 域名均可，不在源码写死生产域名。保留部署子路径，丢弃查询与 fragment。
     */
    val SITE_ORIGIN: String? = runCatching {
        val uri = URI(BuildConfig.SITE_BASE_URL.trim())
        val loopback = uri.scheme == "http" && uri.host == "127.0.0.1"
        if ((uri.scheme == "https" || loopback) && uri.host != null &&
            uri.userInfo == null && uri.query == null && uri.fragment == null
        ) {
            val basePath = uri.rawPath.orEmpty().trimEnd('/')
            uri.scheme + "://" + uri.rawAuthority + basePath
        } else {
            null
        }
    }.getOrNull()

    val OFFICIAL: McpPreset = officialPreset(SITE_ORIGIN)

    /** origin 缺失时只给相对路径占位，不编造生产域名，也不能把相对地址当成可直连 endpoint。 */
    fun officialPreset(origin: String?): McpPreset {
        val prefix = origin?.trim()?.trimEnd('/').orEmpty()
        val siteConfigured = prefix.isNotBlank()
        return McpPreset(
            name = "Marguerite Official",
            category = "研究 / 金融",
            description = "官方 A 股研究：真实行情/指标、策略回测与隔离的模拟盘持仓回读；不接券商、不执行真实委托。Key 需自行申请，未诊断未连接。" +
                if (siteConfigured) "" else "当前未配置绝对站点地址，仅提供相对路径占位，不能直接发起网络诊断。",
            scopes = "默认 market.read、account.read；backtest.run、paper.trade 需单独审核授予",
            docsUrl = "$prefix/mcp.html",
            // needs_key 是授权/诊断状态，不把目录的 verified/guide 语义混成第四种核实级别。
            status = "needs_key",
            endpoint = "$prefix/api/mcp/v1",
            keyRequired = true,
            applyUrl = "$prefix/mcp-apply.html",
            manageUrl = "$prefix/account/",
            requiredScopes = listOf("market.read", "account.read"),
        )
    }

    val ALL: List<McpPreset> = listOf(
    OFFICIAL,
    McpPreset("X", "社交", "读帖、搜索、趋势；可发布文章；有只读模式。", "读帖/搜索、发布（逐项勾选）", "https://api.x.com/mcp", "verified"),
    McpPreset("Meta — 广告 / WhatsApp Business", "社交", "广告报表与投放（新建为暂停态）；WhatsApp 业务消息、模板。", "广告报表与投放；WhatsApp 业务消息、模板", "https://mcp.facebook.com/ads", "verified"),
    McpPreset("抖音开放平台", "社交", "内容/数据类只读能力（以平台文档为准）。", "内容/数据只读", "https://developer.open-douyin.com/docs/resource/zh-CN/dop/ability/mcp-service/mcp-service-desc", "verified"),
    McpPreset("飞书 / Lark", "效率办公", "消息、日程、待办、文档、多维表格、审批。", "消息收发、日程、待办、文档读写（逐项勾选）", "https://open.feishu.cn", "verified"),
    McpPreset("钉钉", "效率办公", "消息、DING、日历、待办、通讯录、审批。", "消息、DING、日历、待办、通讯录、审批", "https://open.dingtalk.com/document/ai-dev/dingtalk-server-api-mcp-overview", "verified"),
    McpPreset("企业微信", "效率办公", "消息、文档、日程、会议、通讯录（小团队范围先行）。", "消息、文档、日程、会议、通讯录", "https://work.weixin.qq.com/nl/index/aicli", "verified"),
    McpPreset("腾讯文档", "效率办公", "文档创建/编辑、知识库、AI PPT。", "文档创建/编辑、知识库、AI PPT", "https://docs.qq.com/open/document/mcp/", "verified"),
    McpPreset("WPS", "效率办公", "文档读写（以平台文档为准）。", "文档读写", "https://open.wps.cn/documents/app-integration-dev/mcp-server/introduction", "verified"),
    McpPreset("语雀", "效率办公", "知识库读写。", "知识库读写", "https://github.com/yuque/yuque-mcp-server", "verified"),
    McpPreset("腾讯会议", "效率办公", "会议创建/日程（以文档为准）。", "会议创建/日程", "https://cloud.tencent.com/document/product/1095/133826", "guide"),
    McpPreset("Notion", "效率办公", "工作区搜索、页面/数据库读写；部分搜索需 Business/Enterprise。", "工作区搜索、页面/数据库读写", "https://mcp.notion.com/mcp", "verified"),
    McpPreset("Slack", "效率办公", "消息搜索与收发、频道、文件、成员。", "消息读写（需工作区管理员审批客户端）", "https://mcp.slack.com/mcp", "verified"),
    McpPreset("GitHub", "效率办公", "仓库/代码/Issue/PR 读写；默认建议只读。", "仓库/代码/Issue/PR 读写", "https://api.githubcopilot.com/mcp/", "verified"),
    McpPreset("腾讯 SkillHub", "效率办公", "技能发现与安装引导（Skill，非 MCP 本身）。", "技能发现与安装引导", "https://skillhub.tencent.com/skills", "verified"),
    McpPreset("阿里云 Agent Skills", "效率办公", "技能发现与安装引导（Skill，非 MCP 本身）。", "技能发现与安装引导", "https://skills.aliyun.com/", "verified"),
    McpPreset("Gmail", "邮箱", "搜索、读信、管理标签、建草稿。官方 MCP 没有发送工具。", "读信、建草稿；不含发送", "https://gmailmcp.googleapis.com/mcp/v1", "verified"),
    McpPreset("Microsoft 365 / Outlook", "邮箱", "邮件创建/回复/语义搜索、日历增删改；发送行为以微软文档为准，使用前重核。预览版不建议生产使用。", "邮件创建/回复/语义搜索、日历增删改", "https://github.com/microsoft/mcp", "guide"),
    McpPreset("QQ 邮箱", "邮箱", "邮件读写引导（Skill，非 MCP）。", "邮件读写引导", "https://github.com/Tencent/AgentlyMail", "guide"),
    // 2026-12-04 核对官方文档 https://open.mcd.cn/mcp/doc：接入地址 https://mcp.mcd.cn，
    // Streamable HTTP + Authorization: Bearer <MCP Token>。当前没有 Token，不能标 verified
    // 或声称已连通；选择预设时预填已核实 URL，Token 仍须用户自行申请并填写。
    McpPreset("麦当劳中国", "点餐外卖", "官方文档核实：活动日历、麦麦省领券、点餐/订单与商城工具；创建订单返回支付链接。Streamable HTTP + Bearer Token，须自行申请授权，未配置未连通。", "查询、领券、创建/取消订单等；写操作逐项确认，不代支付", "https://open.mcd.cn/mcp/doc", "guide", "https://mcp.mcd.cn"),
    McpPreset("瑞幸咖啡", "点餐外卖", "查门店、选品、匹配优惠券、下单取餐码；仅到店自取，支付扫码完成。", "门店/商品查询、下单（写操作，每次确认）", "http://open.lkcoffee.com", "verified"),
    McpPreset("美团 — 跑腿 / 红包助手", "点餐外卖", "跑腿帮取/帮送/帮买（费用预览 + 两步确认）；红包领取；没有找到点外卖的官方 Skill。", "跑腿帮取/帮送/帮买、红包领取", "https://github.com/meituan/MT-Paotui-For-Client", "guide"),
    McpPreset("Uber Eats", "点餐外卖", "目录收录 ubereats.com/mcp；端点未逐项核实；消费者端以社区浏览器自动化封装为主，不预置。", "浏览餐厅/下单（以目录与实际授权为准）", "https://ubereats.com/mcp", "guide"),
    McpPreset("Zomato", "点餐外卖", "搜餐厅、建购物车、下单、跟踪、二维码支付。", "搜餐厅、建购物车、下单、跟踪、二维码支付", "https://mcp-server.zomato.com", "verified"),
    McpPreset("蜜雪冰城", "点餐外卖", "AI 点单、领券。", "AI 点单、领券", "http://open.alipay.com", "guide"),
    McpPreset("滴滴出行", "打车出行", "估价、叫车、查单、取消；或只生成回 App 下单的链接（默认推荐）。", "估价（只读）、行程查询（只读）、直接下单（写操作，默认不勾）", "https://mcp.didichuxing.com/", "verified"),
    McpPreset("高德地图", "打车出行", "地理编码、POI、路径规划、天气；打车/导航给唤端链接回 App。", "地理编码、POI、路径规划、天气", "https://developer.amap.com/api/mcp-server", "verified"),
    McpPreset("百度地图", "打车出行", "地理编码、POI、路线、天气路况。", "地理编码、POI、路线、天气路况", "https://mcp.map.baidu.com/mcp", "verified"),
    McpPreset("腾讯地图", "打车出行", "地理编码、POI、路线、沿途搜索（高级接口付费）。", "地理编码、POI、路线、沿途搜索", "https://mcp.map.qq.com/mcp", "verified"),
    McpPreset("Uber", "打车出行", "实时估价与比价；叫车动作交回官方 Uber App。", "估价/比价（只读）", "https://mcp.uber.com/claude/rides-3p/mcp", "verified"),
    McpPreset("飞猪 FlyAI（旅行）", "打车出行", "机票/酒店/门票查询，结果附预订链接（只查询，不代付）。", "机票/酒店/门票查询", "https://github.com/alibaba-flyai/flyai-skill", "guide"),
    McpPreset("stock-agent（行情，本地）", "效率办公", "本地 stdio MCP，8 个只读行情工具，无下单工具。", "行情/信号只读", null, "verified"),
    McpPreset("local-skill-router（聚合技能，本地）", "效率办公", "内置分类路由技能：办公 / 研究 / 开发 / 媒体四类，推荐候选并说明来源与匹配理由。不是 MCP，是 Skill。", "只读推荐", null, "verified")
    )
}
