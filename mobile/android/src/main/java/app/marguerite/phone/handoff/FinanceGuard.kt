package app.marguerite.phone.handoff

/**
 * 资金动作安全闸：只识别需要阻断的红包 / 转账请求。
 *
 * 外发交接场景采用失败关闭：分享、短信等文本只要含红包 / 转账 / 付款码等资金词，
 * 就展示阻断卡并交由用户在官方 App 自行处理，不生成资金类 Intent。Brain 前置闸
 * 只拦截明确的外部渠道交接，普通咨询、记忆、自我提醒和桌面交接仍进入对话。
 */
object FinanceGuard {
    private val MONEY_TRANSFER = Regex("红包|转账|汇款|代付|收款码|付款码")
    private val OUTBOUND_CONTEXT = Regex(
        "发给|发送|分享|转发|转交|交接|通过(微信|企业微信|短信|信息|邮件)|用(微信|企业微信|短信|邮件)|" +
            "微信(上|里|群|好友|发给|发送|转账|发红包)|短信发|拨号|拨打|打电话|" +
            "发个?红包\\s*(给|到|至)|" +
            "(帮我|请|替我|我要|我想|现在|立即|马上)[^。！？]{0,16}(转账|汇款)[^。！？]{0,12}(给|到|至)",
    )
    private val EXTERNAL_CHANNEL = Regex("微信|企业微信|短信|朋友圈|QQ|邮件|邮箱")
    private val DESKTOP_OR_AI_HANDOFF = Regex(
        "(发给|发送给|交给|交接给|同步到|传到|分享|发到|交接)[^。！？]{0,16}" +
            "(桌面|电脑|AI|人工智能|Marguerite|(?<!文件传输)助手)",
    )
    private val QUESTION_OR_GUIDE = Regex(
        "怎么|怎样|如何|为什么|是什么|多少|手续费|限额|多久|查询|查一下|介绍|规则|安全吗|可靠吗|" +
            "记住|记下|记录|备忘|提醒我|待办|任务",
    )

    fun blockedKind(text: String): BlockedKind? {
        val normalized = text.trim()
        if (normalized.isEmpty()) return null
        return when {
            "红包" in normalized -> BlockedKind.RED_PACKET
            Regex("转账|汇款").containsMatchIn(normalized) -> BlockedKind.TRANSFER
            Regex("代付|收款码|付款码").containsMatchIn(normalized) -> BlockedKind.PAYMENT_CODE
            else -> null
        }
    }

    /**
     * 是否是「现在就通过外部渠道交接资金内容」的请求，而不是向 AI 咨询、记忆或给自己提醒。
     * 仅命中资金词不够：用户问「微信转账手续费」或说「记住明天转账」时必须能正常发给 Brain。
     */
    fun isExplicitOutboundRequest(text: String): Boolean {
        if (blockedKind(text) == null) return false
        // 「如何打开/怎么使用」是操作咨询；记忆与自我提醒也不是立即外发。
        if (QUESTION_OR_GUIDE.containsMatchIn(text)) return false
        // 没有明确外部渠道时，发给桌面 / 电脑 / AI 是 Brain 内部或跨端任务交接。
        // 「微信文件传输助手」含微信，不能因「助手」二字被当成 AI 放行。
        if (!EXTERNAL_CHANNEL.containsMatchIn(text) && DESKTOP_OR_AI_HANDOFF.containsMatchIn(text)) return false
        return OUTBOUND_CONTEXT.containsMatchIn(text)
    }

    fun blockMessage(kind: BlockedKind): String = when (kind) {
        BlockedKind.RED_PACKET -> "不能替你发、抢或领取红包，也不会打开红包跳转。请在官方社交或支付 App 内自行核对。"
        BlockedKind.TRANSFER -> "不能替你转账、汇款，也不会生成转账跳转。收款人和金额请在官方银行或支付 App 内再次核对。"
        BlockedKind.PAYMENT_CODE -> "不能替你代付或出示收款 / 付款码。请在官方支付 App 内自行确认，避免资金损失。"
    }
}

enum class BlockedKind { RED_PACKET, TRANSFER, PAYMENT_CODE }
