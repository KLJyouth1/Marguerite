package app.marguerite.phone.handoff

import app.marguerite.phone.McpPresets
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class StructuredMessageParserTest {
    @Test fun existingHandoffHeading_isRecognized() {
        val text = "已生成交接便签。\n\n【手机交接 · 12月4日 10:00】\n任务：核对订单"
        val result = StructuredMessageParser.fromAssistantText(text, "交接便签 · 点一下复制")
        assertTrue(result is StructuredResult.Handoff)
        assertEquals("任务：核对订单", (result as StructuredResult.Handoff).body)
    }

    @Test fun orderFirstLineMerchantAndMissingValues_areParsedHonestly() {
        val text = """
            【订单核对】麦当劳中国
            订单号：M123
            商品：巨无霸套餐、麦乐鸡
            金额：¥39.90
            状态：待确认
        """.trimIndent()
        val result = StructuredMessageParser.fromAssistantText(text) as StructuredResult.Order
        assertEquals("麦当劳中国", result.merchant)
        assertEquals("M123", result.orderId)
        assertEquals(listOf("巨无霸套餐", "麦乐鸡"), result.items)
        assertEquals("¥39.90", result.total)
    }

    @Test fun orderPlaceholders_becomeMissingInsteadOfFakeValues() {
        val text = "【订单核对】未提供\n订单号：未提供\n商品：未提供\n金额：未提供\n状态：待核对"
        val result = StructuredMessageParser.fromAssistantText(text) as StructuredResult.Order
        assertEquals("", result.merchant)
        assertEquals("", result.orderId)
        assertTrue(result.items.isEmpty())
        assertEquals("", result.total)
        assertEquals("", result.status)
    }

    @Test fun ordinaryMessage_isNotForcedIntoCard() {
        assertNull(StructuredMessageParser.fromAssistantText("这是普通回答", ""))
    }

    @Test fun userChatMessages_passToBrainInsteadOfBeingBlockedOrReplaced() {
        // 资金闸只约束外发交接；用户发给 AI 的普通聊天必须保留原气泡并进入 Brain。
        listOf("帮我转账", "发红包", "打开付款码", "提醒我明天开会").forEach { text ->
            val message = app.marguerite.phone.Message("user", text, 0L)
            assertNull("普通聊天中的资金词不应把消息替换成阻断卡：$text", app.marguerite.phone.ui.StructuredCards.fromMessage(message))
        }
        val video = app.marguerite.phone.ui.StructuredCards.fromMessage(
            app.marguerite.phone.Message("user", "和张三视频通话", 0L),
        )
        assertTrue("既有视频通话安全交接卡应保留", video is StructuredResult.Handoff)
    }

    @Test fun blockedChatTurn_keepsUserBubbleAndRendersOneActionlessAssistantCard() {
        val user = app.marguerite.phone.Message(
            "user", "把转账信息微信发给张三", 1L, app.marguerite.phone.ui.StructuredCards.BLOCKED_USER_META,
        )
        assertNull(app.marguerite.phone.ui.StructuredCards.fromMessage(user))
        val assistant = app.marguerite.phone.Message(
            "assistant", user.text, 2L,
            app.marguerite.phone.ui.StructuredCards.BLOCKED_META_PREFIX + "TRANSFER",
        )
        val result = app.marguerite.phone.ui.StructuredCards.fromMessage(assistant)
        assertTrue(result is StructuredResult.Plain)
        val state = HandoffCardMapper.map(result!!)
        assertEquals(CardKind.BLOCKED, state.kind)
        assertTrue(state.actions.isEmpty())
    }

    @Test fun explicitExternalFinanceHandoff_isBlockedBeforeBrain_butQuestionsAndRemindersPass() {
        listOf(
            "把这段转账说明通过微信发给张三",
            "帮我发红包到微信群",
            "发个红包给张三",
            "微信转账给张三",
            "将付款码截图分享给李四",
            "用短信发送转账信息",
            "交接 转账信息给微信",
            "把转账信息发给微信文件传输助手",
        ).forEach { text ->
            val result = StructuredMessageParser.fromUserText(text)
            assertTrue("明确外发请求应返回阻断数据：$text", result is StructuredResult.Plain)
            val state = HandoffCardMapper.map(result!!)
            assertEquals(CardKind.BLOCKED, state.kind)
            assertTrue(state.actions.isEmpty())
        }

        listOf(
            "帮我转账",
            "帮我打开付款码",
            "微信转账手续费怎么算？",
            "如何打开微信付款码？",
            "记住明天要给张三转账",
            "提醒我下午发红包",
            "我昨天给张三转账了",
            "交接 转账核对给桌面",
            "把转账说明发给电脑",
            "分享转账说明到电脑",
        ).forEach { text ->
            assertNull("咨询、记忆和自我提醒不是立即外发：$text", StructuredMessageParser.fromUserText(text))
        }
    }

    @Test fun mcdonaldsPreset_matchesVerifiedOfficialFactsButRemainsUnauthorizedGuide() {
        val mcd = McpPresets.ALL.single { it.name == "麦当劳中国" }
        assertEquals("https://open.mcd.cn/mcp/doc", mcd.docsUrl)
        assertEquals("guide", mcd.status)
        assertEquals("https://mcp.mcd.cn", mcd.endpoint)
        assertEquals("选择预设后必须带入真实 endpoint，而不是只填名称", "https://mcp.mcd.cn", McpPresets.editorUrl(mcd.name))
        assertEquals("", McpPresets.editorUrl("腾讯会议"))
        assertFalse(mcd.docsUrl == mcd.endpoint)
        assertTrue(mcd.description.contains("Streamable HTTP"))
        assertTrue(mcd.description.contains("Token"))
        assertTrue(mcd.description.contains("未配置未连通"))
    }
}
