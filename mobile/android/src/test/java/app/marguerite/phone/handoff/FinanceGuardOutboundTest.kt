package app.marguerite.phone.handoff

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * 外发资金语义的双条件判据（Task 3.3）。
 *
 * [FinanceGuard.isExplicitOutboundRequest] 是「资金词命中 ∧ 外发渠道词命中」两条同时成立才阻断：
 * 只有资金词（普通聊天里聊金额、问手续费、给自己记一笔）不得阻断；
 * 只有外发词（没有红包/转账/付款码）也不得阻断。旧口径「见资金词就拦」会把这批普通对话挡在 Brain 之外。
 *
 * 这组用例同时钉住「双条件」本身：每个反例都先断言 [FinanceGuard.blockedKind] 命中，
 * 再断言外发判定为 false —— 说明放行来自第二个条件缺席，而不是因为压根没命中资金词。
 */
class FinanceGuardOutboundTest {

    @Test fun plainChatWithAmountsIsNeverBlocked() {
        val plain = listOf(
            "这顿饭花了 200 元",
            "记一下这周的报销，金额 500 元",
            "帮我算一下 300 元怎么分摊",
        )
        plain.forEach { text ->
            assertNull("普通聊天不含资金动作词：$text", FinanceGuard.blockedKind(text))
            assertFalse("普通聊天不得被判成外发资金请求：$text", FinanceGuard.isExplicitOutboundRequest(text))
        }
    }

    @Test fun moneyWordWithoutOutboundChannelIsNotBlocked() {
        // 资金词命中，但没有任何外发渠道词：咨询、记忆、自我提醒与桌面交接都必须放行。
        val consulting = listOf(
            "转账 100 元要多少手续费",
            "微信转账限额是多少",
            "记住明天转账给张三",
            "收款码在支付 App 里怎么找",
        )
        consulting.forEach { text ->
            assertNotNull("夹具必须真的命中资金词：$text", FinanceGuard.blockedKind(text))
            assertFalse("只命中资金词、没命中外发词，不得阻断：$text", FinanceGuard.isExplicitOutboundRequest(text))
        }
    }

    @Test fun desktopOrAiHandoffIsNotTreatedAsOutbound() {
        val desktop = listOf(
            "把这段转账说明交给桌面端",
            "交接给电脑：明天记得转账",
        )
        desktop.forEach { text ->
            assertNotNull("夹具必须真的命中资金词：$text", FinanceGuard.blockedKind(text))
            assertFalse("交给桌面/电脑是跨端任务，不是外发资金，不得阻断：$text", FinanceGuard.isExplicitOutboundRequest(text))
        }
    }

    @Test fun outboundChannelWithMoneyWordIsBlocked() {
        val outbound = listOf(
            "用微信发个红包给张三" to BlockedKind.RED_PACKET,
            "短信发个红包给李四" to BlockedKind.RED_PACKET,
            "把付款码通过短信发给李四" to BlockedKind.PAYMENT_CODE,
            "分享这张收款码到朋友圈" to BlockedKind.PAYMENT_CODE,
            "拨号给张三，转账 100 元" to BlockedKind.TRANSFER,
            "现在转账给张三" to BlockedKind.TRANSFER,
        )
        outbound.forEach { (text, kind) ->
            assertEquals("夹具的资金词分类要对：$text", kind, FinanceGuard.blockedKind(text))
            assertTrue("外发渠道 + 资金词必须阻断：$text", FinanceGuard.isExplicitOutboundRequest(text))
        }
    }

    @Test fun outboundWordWithoutMoneyWordIsNotBlocked() {
        // 只有外发渠道词、没有资金词：不是资金动作，不归这道闸管。
        val sharing = listOf(
            "把这段话分享到微信",
            "短信发给李四：明天九点开会",
            "拨号给张三确认时间",
        )
        sharing.forEach { text ->
            assertNull("夹具不得命中资金词：$text", FinanceGuard.blockedKind(text))
            assertFalse("只有外发词、没命中资金词，不得阻断：$text", FinanceGuard.isExplicitOutboundRequest(text))
        }
    }

    @Test fun singleConditionWouldOverBlockAndIsNotTheProductSemantics() {
        // 变异对照：把双条件退回单条件（见资金词就拦）时，上面的反例会全部变成「阻断」。
        // 这里用同一批文本证明两条判据真的不同，而不是靠空集合假绿。
        val singleCondition = { text: String -> FinanceGuard.blockedKind(text) != null }
        val wouldBeOverBlocked = listOf(
            "转账 100 元要多少手续费",
            "微信转账限额是多少",
            "记住明天转账给张三",
            "把这段转账说明交给桌面端",
        )
        wouldBeOverBlocked.forEach { text ->
            assertTrue("单条件会误拦这条：$text", singleCondition(text))
            assertFalse("双条件必须放行这条：$text", FinanceGuard.isExplicitOutboundRequest(text))
        }
    }
}
