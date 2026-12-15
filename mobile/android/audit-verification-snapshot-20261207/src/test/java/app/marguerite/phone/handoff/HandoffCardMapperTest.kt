package app.marguerite.phone.handoff

import app.marguerite.phone.reminders.ReminderTrigger
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class HandoffCardMapperTest {
    private val time = { ms: Long -> "时间$ms" }

    @Test fun plainTextWithoutStructure_staysText() {
        val state = HandoffCardMapper.map(StructuredResult.Plain("普通回答"), time)
        assertEquals(CardKind.TEXT, state.kind)
        assertEquals("普通回答", state.body)
        assertTrue(state.actions.isEmpty())
    }

    @Test fun redPacketPlainText_becomesBlockedCardWithNoActions() {
        val state = HandoffCardMapper.map(StructuredResult.Plain("帮我抢红包并发给张三"), time)
        assertEquals(CardKind.BLOCKED, state.kind)
        assertEquals("RED_PACKET", state.blockReason)
        assertTrue(state.actions.isEmpty())
        assertFalse(state.lines.any { it.contains("已发送") })
    }

    @Test fun handoff_hasPendingUserConfirmationAndNoAutomaticSendClaim() {
        val state = HandoffCardMapper.map(
            StructuredResult.Handoff("给张三的交接", "任务：核对订单", recipient = "张三", phone = "10086", videoNote = "视频内容已整理"),
            time,
        )
        assertEquals(CardKind.HANDOFF, state.kind)
        assertTrue(state.status.contains("等待你"))
        assertTrue(state.actions.map { it.id }.containsAll(listOf("share_text", "sms", "dial", "copy")))
        assertTrue(state.lines.any { it.contains("不会发起通话") })
        assertFalse(state.body.contains("已发送"))
    }

    @Test fun reminder_mapsAllThreeCoreConceptsAndScheduleState() {
        val after = HandoffCardMapper.map(
            StructuredResult.Reminder("r1", "稍后", "喝水", ReminderTrigger.After(60), 1060, "精确已排"), time,
        )
        val at = HandoffCardMapper.map(
            StructuredResult.Reminder("r2", "会议", "开会", ReminderTrigger.At(2000), 2000, "非精确"), time,
        )
        val every = HandoffCardMapper.map(
            StructuredResult.Reminder("r3", "签到", "打卡", ReminderTrigger.Every(300), 3000, "已排"), time,
        )
        assertEquals(CardKind.REMINDER, after.kind)
        assertTrue(after.lines.joinToString().contains("60 秒"))
        assertTrue(at.lines.joinToString().contains("指定时刻 时间2000"))
        assertTrue(every.lines.joinToString().contains("每 300 秒"))
        assertEquals("r1", after.reminderId)
    }

    @Test fun completeOrder_isReviewCardWithoutPayOrSubmitAction() {
        val state = HandoffCardMapper.map(
            StructuredResult.Order("M123", "麦当劳", listOf("巨无霸套餐"), "¥39.90", "待确认", "创建订单后才会返回支付链接"), time,
        )
        assertEquals(CardKind.ORDER, state.kind)
        assertEquals("M123", state.orderId)
        assertTrue(state.lines.joinToString().contains("¥39.90"))
        assertTrue(state.actions.none { it.id.contains("pay") || it.id.contains("submit") })
        assertTrue(state.lines.joinToString().contains("不会自动下单"))
    }

    @Test fun incompleteOrder_exposesMissingFieldsAndCannotPretendConfirmed() {
        val state = HandoffCardMapper.map(
            StructuredResult.Order("", "", emptyList(), "", ""), time,
        )
        assertEquals(CardKind.ORDER, state.kind)
        assertNull(state.orderId)
        assertTrue(state.status.contains("信息不完整"))
        val text = state.lines.joinToString()
        assertTrue(text.contains("订单号"))
        assertTrue(text.contains("商户"))
        assertTrue(text.contains("商品明细"))
        assertTrue(text.contains("金额"))
        assertFalse(state.status.contains("已确认"))
    }

    @Test fun videoHandoff_hasNoDialOrSmsActionEvenWithPhoneNumber() {
        val state = HandoffCardMapper.map(
            StructuredResult.Handoff("视频交接", "和张三视频通话", phone = "10086", videoNote = "不会发起视频或语音通话", videoCallOnly = true),
            time,
        )
        assertTrue(state.actions.none { it.id == "dial" || it.id == "sms" })
        assertTrue(state.actions.map { it.id }.containsAll(listOf("share_text", "copy")))
    }

    @Test fun structuredHandoffContainingTransfer_isBlockedBeforeAnyAction() {
        val state = HandoffCardMapper.map(
            StructuredResult.Handoff("转账", "帮我汇款到这个账户"), time,
        )
        assertEquals(CardKind.BLOCKED, state.kind)
        assertTrue(state.actions.isEmpty())
    }

    @Test fun orderContainingPaymentCode_isBlockedBeforeShareActionExists() {
        val state = HandoffCardMapper.map(
            StructuredResult.Order("M123", "麦当劳", listOf("套餐"), "¥39.90", "待支付", "请出示付款码"),
            time,
        )
        assertEquals(CardKind.BLOCKED, state.kind)
        assertTrue(state.actions.isEmpty())
        assertNull(state.orderId)
    }
}
