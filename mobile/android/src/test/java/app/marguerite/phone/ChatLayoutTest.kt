package app.marguerite.phone.ui

import app.marguerite.phone.Message
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * Task 8 的纯 JVM 布局契约：只验证数值/索引/key/文本分块，不证明真实 Compose 几何、
 * IME inset、手势或截图；这些仍需 Compose 布局测试或设备证据。
 *
 * 2026-12-13 会话页重做：旧的 chatContentMetrics / chatBubbleMaxWidthDp 已从生产代码删除
 * （它们只被本文件钉住、不再被任何调用点使用）。下面两条用例**改写为钉住新策略**
 * chatLayoutMetrics / chatBubbleWidthDp，断言条数与判别力不变（仍是逐值相等 + 不溢出不变式）。
 */
class ChatLayoutTest {
    @Test fun contentMetrics_phoneAndWideTracks() {
        val small = chatLayoutMetrics(360)
        assertEquals(360, small.trackWidthDp)
        assertEquals(16, small.gutterDp)
        assertEquals(328, small.listContentWidthDp)

        val largePhone = chatLayoutMetrics(412)
        assertEquals(412, largePhone.trackWidthDp)
        assertEquals(16, largePhone.gutterDp)
        assertEquals(380, largePhone.listContentWidthDp)

        val wide = chatLayoutMetrics(820)
        assertEquals(760, wide.trackWidthDp)
        assertEquals(24, wide.gutterDp)
        assertEquals(712, wide.listContentWidthDp)

        val tablet = chatLayoutMetrics(1280)
        assertEquals(760, tablet.trackWidthDp)
        assertTrue(tablet.trackWidthDp < 820)
    }

    @Test fun bubbleMaxWidths_neverExceedAvailableAndKeepWideLongContentReadable() {
        val phoneAvailable = chatLayoutMetrics(360).listContentWidthDp
        val user = chatBubbleWidthDp(phoneAvailable, fromUser = true)
        val assistant = chatBubbleWidthDp(phoneAvailable, fromUser = false)
        assertTrue(user in 1..phoneAvailable)
        assertTrue(assistant in user..phoneAvailable)
        // 旧实现的 0.86 用户气泡挤压已随旧函数删除：窄屏下用户气泡用满可用宽。
        assertEquals(phoneAvailable, user)
        assertEquals(phoneAvailable, assistant)

        val wideAvailable = chatLayoutMetrics(820).listContentWidthDp
        assertEquals(712, wideAvailable)
        assertEquals(620, chatBubbleWidthDp(wideAvailable, fromUser = true))
        assertEquals(680, chatBubbleWidthDp(wideAvailable, fromUser = false))
        assertTrue(chatBubbleWidthDp(0, false) == 0)
    }

    @Test fun listItemIndices_includeGuideOverviewAndStreaming() {
        val empty = chatListItems(true, overviewInConversation = false, messageRows = 0, streaming = false)
        assertTrue(empty.showEmptyGuide)
        assertTrue(empty.showOverview)
        assertEquals(2, empty.count)
        assertEquals(1, empty.lastIndex)

        val nonEmpty = chatListItems(false, overviewInConversation = false, messageRows = 14, streaming = false)
        assertFalse(nonEmpty.showEmptyGuide)
        assertFalse(nonEmpty.showOverview)
        assertEquals(14, nonEmpty.count)
        assertEquals(13, nonEmpty.lastIndex)

        val opened = chatListItems(false, overviewInConversation = true, messageRows = 14, streaming = true)
        assertEquals(16, opened.count)
        assertEquals(15, opened.lastIndex)
        assertEquals(opened.count - 1, opened.lastIndex)

        assertFalse(chatListItems(false, false, 0, false).let { it.showOverview || it.showEmptyGuide })

        val dismissedEmpty = chatListItems(true, false, 0, false, overviewDismissedInEmpty = true)
        assertTrue(dismissedEmpty.showEmptyGuide)
        assertFalse(dismissedEmpty.showOverview)
        assertEquals(1, dismissedEmpty.count)

        val failed = chatListItems(false, false, 14, streaming = false, failed = true)
        assertEquals(15, failed.count)
        assertEquals(14, failed.lastIndex)
        assertEquals(1, failed.failedCount)
    }

    @Test fun stableKeys_surviveAppendAndDisambiguateExactDuplicates() {
        val first = Message("user", "same", 1000L)
        val second = Message("assistant", "reply", 2000L)
        val rows = chatRows(listOf(first, second), nowMs = 2000L)
        val keys = chatRowStableKeys(rows)
        assertEquals(rows.size, keys.size)
        assertEquals(keys.toSet().size, keys.size)

        val appended = chatRows(listOf(first, second, Message("assistant", "next", 3000L)), nowMs = 3000L)
        val appendedKeys = chatRowStableKeys(appended)
        assertEquals(keys, appendedKeys.take(keys.size))

        val duplicateRows = chatRows(listOf(first, first.copy()), nowMs = 1000L)
        val duplicateKeys = chatRowStableKeys(duplicateRows)
        assertEquals(3, duplicateKeys.size)
        assertNotEquals(duplicateKeys[1], duplicateKeys[2])
    }

    @Test fun followPolicy_pausesOnDragAndOnlyResumesAtEnd() {
        assertFalse(ChatFollowPolicy.afterUserDragStart())
        assertFalse(ChatFollowPolicy.afterLayout(atListEnd = false, following = false))
        // 程序滚动尚未到底时保留 following，才能继续完成首屏/新消息揭示。
        assertTrue(ChatFollowPolicy.afterLayout(atListEnd = false, following = true))
        assertTrue(ChatFollowPolicy.afterLayout(atListEnd = true, following = false))
        assertFalse(ChatFollowPolicy.shouldRevealNewContent(following = false, itemCount = 12))
        assertTrue(ChatFollowPolicy.shouldRevealNewContent(following = true, itemCount = 12))
        assertFalse(ChatFollowPolicy.shouldRevealNewContent(following = true, itemCount = 0))
    }

    @Test fun textBlocks_separateClosedCodeAndTableButPreserveUnclosedCode() {
        val text = "before\n```kotlin\nval x = 1\n```\nafter\n\n| A | B |\n| --- | --- |\n| 1 | 2 |\nend"
        val blocks = chatTextBlocks(text)
        assertTrue(blocks.any { it is ChatTextBlock.Code && it.text == "val x = 1" && it.language == "kotlin" })
        assertTrue(blocks.any { it is ChatTextBlock.Table && it.text.contains("| 1 | 2 |") })
        assertTrue(blocks.filterIsInstance<ChatTextBlock.Body>().joinToString("\n") { it.text }.contains("before"))
        assertTrue(blocks.filterIsInstance<ChatTextBlock.Body>().joinToString("\n") { it.text }.contains("end"))

        val unclosed = "hello\n```\nstill typing"
        val unclosedBlocks = chatTextBlocks(unclosed)
        assertEquals(1, unclosedBlocks.size)
        assertEquals(ChatTextBlock.Body(unclosed), unclosedBlocks.single())
    }

    @Test fun textBlocks_plainLongLinkStaysBodyForWrapping() {
        val link = "https://example.com/" + "a".repeat(300)
        val blocks = chatTextBlocks(link)
        assertEquals(listOf(ChatTextBlock.Body(link)), blocks)
    }
}
