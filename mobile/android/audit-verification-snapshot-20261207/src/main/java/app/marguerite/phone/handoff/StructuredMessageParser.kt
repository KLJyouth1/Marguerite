package app.marguerite.phone.handoff

/**
 * 只解析带明确结构标记的消息；普通回答返回 null，继续走文本气泡。
 * 订单字段缺失时保留空串，交给 HandoffCardMapper 列出缺项，不能把「未提供」当真实值。
 */
object StructuredMessageParser {
    const val ORDER_PREFIX = "【订单核对】"
    private val HANDOFF_START = Regex("【手机交接[^】]*】")
    private val VIDEO_CALL = Regex("视频通话|视频电话|语音通话")

    fun fromAssistantText(text: String, meta: String = ""): StructuredResult? {
        if (meta.startsWith("交接")) {
            val match = HANDOFF_START.find(text)
            if (match != null) {
                val body = text.substring(match.range.last + 1).trim()
                if (body.isNotEmpty()) {
                    val video = VIDEO_CALL.containsMatchIn(body)
                    return StructuredResult.Handoff(
                        title = "手机交接便签",
                        body = body,
                        videoNote = if (video) "仅生成交接说明，不会发起视频或语音通话" else null,
                        videoCallOnly = video,
                    )
                }
            }
        }
        if (text.startsWith(ORDER_PREFIX)) return parseOrder(text)
        return null
    }

    /**
     * 供主会话在用户消息进入 Brain 前调用：只有明确的外部资金交接请求返回 Plain，
     * 由映射器转无动作阻断卡；普通资金咨询、记忆和提醒仍进入 Brain。
     * 视频 / 语音通话只生成交接卡。其他文本返回 null，不改变原有对话流程。
     */
    fun fromUserText(text: String): StructuredResult? {
        if (text.isBlank()) return null
        if (FinanceGuard.isExplicitOutboundRequest(text)) return StructuredResult.Plain(text)
        videoNoteFor(text)?.let { note ->
            return StructuredResult.Handoff(
                title = "通话交接卡",
                body = text,
                videoNote = note,
                videoCallOnly = true,
            )
        }
        return null
    }

    /** 非空表示这是通话类请求；UI 据此只生成交接说明，不提供拨号 / 短信动作。 */
    fun videoNoteFor(text: String): String? {
        if (text.isBlank() || !VIDEO_CALL.containsMatchIn(text)) return null
        return "不会发起视频或语音通话；请由你与对方在官方 App 中联系"
    }

    private fun parseOrder(text: String): StructuredResult {
        val lines = text.lineSequence().map { it.trim() }.filter { it.isNotEmpty() }.toList()
        fun value(key: String): String {
            val line = lines.firstOrNull { it.startsWith(key) } ?: return ""
            return clean(line.substringAfter('：', ""))
        }
        val first = lines.firstOrNull().orEmpty()
        val merchant = clean(first.substringAfter(ORDER_PREFIX, ""))
            .ifBlank { value("商户：") }
        val items = value("商品：").split("、", "，", ",").map { it.trim() }.filter { it.isNotEmpty() }
        return StructuredResult.Order(
            orderId = value("订单号："),
            merchant = merchant,
            items = items,
            total = value("金额："),
            status = value("状态："),
            paymentHint = lines.firstOrNull { it.contains("支付链接") || it.contains("支付") && !it.startsWith("金额") },
        )
    }

    private fun clean(raw: String): String {
        val value = raw.trim()
        return if (value.isEmpty() || value == "未提供" || value == "—" || value == "待核对") "" else value
    }
}
