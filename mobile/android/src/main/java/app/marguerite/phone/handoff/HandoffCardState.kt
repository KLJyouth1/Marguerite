package app.marguerite.phone.handoff

/** 卡片输入：只接受调用方已经给出的结构化数据，不从自由文本里猜订单号或金额。 */
sealed interface StructuredResult {
    data class Handoff(
        val title: String,
        val body: String,
        val recipient: String = "",
        val phone: String = "",
        val imagePath: String? = null,
        val videoNote: String? = null,
        /** 只有明确的视频/语音通话请求才为 true；普通视频素材说明不应隐藏电话动作。 */
        val videoCallOnly: Boolean = false,
    ) : StructuredResult

    data class Reminder(
        val id: String,
        val title: String,
        val message: String,
        val trigger: app.marguerite.phone.reminders.ReminderTrigger,
        val nextFireMs: Long? = null,
        val scheduleState: String = "未排期",
    ) : StructuredResult

    data class Order(
        val orderId: String,
        val merchant: String,
        val items: List<String>,
        val total: String,
        val status: String,
        val paymentHint: String? = null,
    ) : StructuredResult

    /** 未形成可靠结构的结果继续走普通文本，不硬套卡片。 */
    data class Plain(val text: String) : StructuredResult
}

enum class CardKind { TEXT, HANDOFF, REMINDER, ORDER, BLOCKED }

data class CardAction(
    val id: String,
    val label: String,
    val enabled: Boolean = true,
)

data class CardState(
    val kind: CardKind,
    val title: String,
    val lines: List<String>,
    val status: String,
    val body: String = "",
    val actions: List<CardAction> = emptyList(),
    val blockReason: String? = null,
    val orderId: String? = null,
    val reminderId: String? = null,
)

/**
 * 纯数据 → 卡片状态映射。时间格式化由调用方注入，避免映射依赖 Android 时区 API；
 * 这样固定时间、缺字段、红包阻断和普通文本都能直接做 JVM 回归。
 */
object HandoffCardMapper {
    fun map(result: StructuredResult, formatTime: (Long) -> String = { it.toString() }): CardState {
        if (result is StructuredResult.Plain) {
            val blocked = FinanceGuard.blockedKind(result.text)
            if (blocked != null) return blockedCard(blocked)
            return CardState(CardKind.TEXT, "", listOf(result.text), "", body = result.text)
        }
        return when (result) {
            is StructuredResult.Handoff -> {
                val blocked = FinanceGuard.blockedKind(result.body + "\n" + result.title)
                if (blocked != null) return blockedCard(blocked)
                val lines = buildList {
                    add(result.body)
                    if (result.recipient.isNotBlank()) add("接收对象：${result.recipient}（由你在系统选择器中确认）")
                    if (!result.videoNote.isNullOrBlank()) add("视频通话：仅生成交接说明，不会发起通话；${result.videoNote}")
                    if (!result.imagePath.isNullOrBlank()) add("附带图片：分享时需读取已授权的私有图片 Uri")
                    add("不会自动发送，也无法读取对方是否已读或回复。")
                }
                CardState(
                    kind = CardKind.HANDOFF,
                    title = result.title.ifBlank { "交接卡" },
                    lines = lines,
                    status = "已生成，等待你选择应用并确认",
                    body = shareText(result),
                    actions = buildList {
                        add(CardAction("share_text", "分享文本"))
                        if (!result.imagePath.isNullOrBlank()) add(CardAction("share_image", "分享图片"))
                        if (result.phone.isNotBlank() && !result.videoCallOnly) {
                            add(CardAction("sms", "打开短信"))
                            add(CardAction("dial", "打开拨号盘"))
                        }
                        add(CardAction("copy", "复制"))
                    },
                )
            }
            is StructuredResult.Reminder -> {
                val time = result.nextFireMs?.takeIf { it > 0 }?.let(formatTime) ?: "待系统计算"
                val rule = when (val trigger = result.trigger) {
                    is app.marguerite.phone.reminders.ReminderTrigger.After -> "${trigger.seconds} 秒后（相对注册时刻）"
                    is app.marguerite.phone.reminders.ReminderTrigger.At -> "指定时刻 ${formatTime(trigger.tsMs)}"
                    is app.marguerite.phone.reminders.ReminderTrigger.Every -> "每 ${trigger.intervalSeconds} 秒；不补播历史周期"
                }
                CardState(
                    kind = CardKind.REMINDER,
                    title = result.title.ifBlank { "提醒卡" },
                    lines = listOf(result.message, "规则：$rule", "下次：$time", "排期：${result.scheduleState}"),
                    status = result.scheduleState,
                    body = "${result.title}\n${result.message}\n下次：$time",
                    actions = listOf(CardAction("copy", "复制"), CardAction("cancel_reminder", "取消提醒")),
                    reminderId = result.id,
                )
            }
            is StructuredResult.Order -> {
                val orderText = listOf(
                    result.orderId, result.merchant, result.items.joinToString("、"),
                    result.total, result.status, result.paymentHint.orEmpty(),
                ).joinToString("\n")
                val blocked = FinanceGuard.blockedKind(orderText)
                if (blocked != null) return blockedCard(blocked)
                val missing = mutableListOf<String>()
                if (result.orderId.isBlank()) missing += "订单号"
                if (result.merchant.isBlank()) missing += "商户"
                if (result.items.isEmpty()) missing += "商品明细"
                if (result.total.isBlank()) missing += "金额"
                val confirmationReady = missing.isEmpty()
                val lines = buildList {
                    add("商户：${result.merchant.ifBlank { "未提供" }}")
                    add("订单号：${result.orderId.ifBlank { "未提供" }}")
                    add("商品：${if (result.items.isEmpty()) "未提供" else result.items.joinToString("、")}")
                    add("金额：${result.total.ifBlank { "未提供" }}")
                    add("状态：${result.status.ifBlank { "待你核对" }}")
                    if (!result.paymentHint.isNullOrBlank()) add(result.paymentHint)
                    if (!confirmationReady) add("缺少：${missing.joinToString("、")}；不能生成订单确认或支付动作。")
                    else add("这里只做订单信息核对，不会自动下单、支付或取消。")
                }
                CardState(
                    kind = CardKind.ORDER,
                    title = "订单确认卡",
                    lines = lines,
                    status = if (confirmationReady) "信息已列出，请你在官方 App 核对" else "结构化信息不完整，不能确认订单",
                    body = orderText(result),
                    actions = listOf(
                        CardAction("copy_order", "复制订单摘要"),
                        CardAction("share_order", "分享订单摘要"),
                    ),
                    orderId = result.orderId.ifBlank { null },
                )
            }
            is StructuredResult.Plain -> error("Plain 已在前面处理")
        }
    }

    fun blockedCard(kind: BlockedKind): CardState {
        return CardState(
            kind = CardKind.BLOCKED,
            title = "资金操作已阻断",
            lines = listOf(FinanceGuard.blockMessage(kind), "未生成跳转、未打开微信 / 支付宝，也未执行任何自动操作。"),
            status = "已停止，请你自行在官方应用核对",
            blockReason = kind.name,
            actions = emptyList(),
        )
    }

    fun shareText(result: StructuredResult.Handoff): String = buildString {
        append(result.title.ifBlank { "Marguerite 交接卡" }).append('\n')
        append(result.body)
        if (result.recipient.isNotBlank()) {
            append("\n接收对象：").append(result.recipient)
        }
        if (!result.videoNote.isNullOrBlank()) {
            append("\n视频通话说明：").append(result.videoNote)
        }
        append("\n—— 由 Marguerite 生成，需你确认后手动发送")
    }

    fun orderText(result: StructuredResult.Order): String = listOf(
        "【订单核对】${result.merchant.ifBlank { "商户未提供" }}",
        "订单号：${result.orderId.ifBlank { "未提供" }}",
        "商品：${result.items.joinToString("、").ifBlank { "未提供" }}",
        "金额：${result.total.ifBlank { "未提供" }}",
        "状态：${result.status.ifBlank { "待核对" }}",
        result.paymentHint.orEmpty(),
        "不会自动下单、支付或取消。",
    ).filter { it.isNotBlank() }.joinToString("\n")
}
