package app.marguerite.phone.handoff

import android.content.Intent
import android.net.Uri
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class HandoffIntentsTest {
    @Test fun textSend_isPlainSendAndDoesNotTargetOnlyWeChat() {
        val intent = HandoffIntents.textSend("交接内容")
        assertEquals(Intent.ACTION_SEND, intent.action)
        assertEquals("text/plain", intent.type)
        assertEquals("交接内容", intent.getStringExtra(Intent.EXTRA_TEXT))
        // 不 setPackage：微信、企业微信和其他应用都必须能出现在选择器。
        assertEquals(null, intent.`package`)
    }

    @Test fun imageSend_usesImageMimeAndGrantsRead() {
        val uri = Uri.parse("content://app.marguerite.phone.files/artifacts/a.png")
        val intent = HandoffIntents.imageSend(uri, "图注")
        assertEquals(Intent.ACTION_SEND, intent.action)
        assertEquals("image/*", intent.type)
        assertEquals(uri, intent.getParcelableExtra(Intent.EXTRA_STREAM))
        assertEquals("图注", intent.getStringExtra(Intent.EXTRA_TEXT))
        assertTrue(intent.flags and Intent.FLAG_GRANT_READ_URI_PERMISSION != 0)
    }

    @Test fun chooser_wrapsSendInsteadOfDirectlyLaunchingWeChat() {
        val chooser = HandoffIntents.chooser(HandoffIntents.textSend("x"))
        assertEquals(Intent.ACTION_CHOOSER, chooser.action)
        val nested = chooser.getParcelableExtra<Intent>(Intent.EXTRA_INTENT)
        assertNotNull(nested)
        assertEquals(Intent.ACTION_SEND, nested!!.action)
    }

    @Test fun sms_isSendToSmstoAndNeverSendSmsAction() {
        val intent = HandoffIntents.sms("+86 138-0000-0000", "稍后确认")
        assertEquals(Intent.ACTION_SENDTO, intent.action)
        assertEquals("smsto", intent.data?.scheme)
        assertEquals("+86 138-0000-0000", intent.data?.schemeSpecificPart)
        assertEquals("稍后确认", intent.getStringExtra("sms_body"))
        assertFalse(intent.action == "android.intent.action.SEND_SMS")
    }

    @Test fun dial_isDialOnly() {
        val intent = HandoffIntents.dial("10086")
        assertEquals(Intent.ACTION_DIAL, intent.action)
        assertEquals("tel:10086", intent.data.toString())
        assertFalse(intent.action == Intent.ACTION_CALL)
    }

    @Test fun phoneNumber_rejectsUssdAndControlCharacters() {
        assertEquals("10086", HandoffIntents.checkedPhoneNumber(" 10086 "))
        assertThrows(IllegalArgumentException::class.java) { HandoffIntents.checkedPhoneNumber("*#*#" + "4636" + "#*#*") }
        assertThrows(IllegalArgumentException::class.java) { HandoffIntents.checkedPhoneNumber("10086;BEGIN,SECRET") }
        assertThrows(IllegalArgumentException::class.java) { HandoffIntents.checkedPhoneNumber("12") }
    }

    @Test fun financeGuard_blocksRedPacketTransferAndPaymentCode() {
        assertEquals(BlockedKind.RED_PACKET, FinanceGuard.blockedKind("帮我发个红包给张三"))
        assertEquals(BlockedKind.TRANSFER, FinanceGuard.blockedKind("转账 100 元"))
        assertEquals(BlockedKind.PAYMENT_CODE, FinanceGuard.blockedKind("打开付款码"))
        assertEquals(null, FinanceGuard.blockedKind("查询订单到哪了"))
    }

    @Test fun financeContent_isRefusedAtEveryTextBearingExternalIntentBoundary() {
        // 即使某个调用方绕过卡片映射，也不能把资金指令交给系统分享器、短信或图片图注。
        assertThrows(IllegalArgumentException::class.java) { HandoffIntents.textSend("帮我转账给李四") }
        assertThrows(IllegalArgumentException::class.java) { HandoffIntents.sms("10086", "发个红包") }
        assertThrows(IllegalArgumentException::class.java) {
            HandoffIntents.imageSend(Uri.parse("content://app.marguerite.phone.files/a.jpg"), "出示付款码")
        }
        assertThrows(IllegalArgumentException::class.java) { HandoffIntents.requireFinancialContentAllowed("收款码") }
    }
}
