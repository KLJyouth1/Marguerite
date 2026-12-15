package app.marguerite.phone.ui

import app.marguerite.phone.Message
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * 会话页重做后的排版策略契约（纯 JVM，不依赖 Compose / Android）。
 *
 * 钉住三件事：
 *  1. 边距落在 Theme.kt 的 Space 栅格上，窄屏不溢出；
 *  2. 气泡宽度窄屏不溢出、宽屏不过度拉伸；
 *  3. 操作行**按需展开**——未展开时历史消息不占位；点选 / 长按后复制 / 重发 / 删会话三项一项不少，
 *     且重发仍遵守 accepted 语义（失败卡在场时不得出现盲目重发）。
 *
 * 与 [ChatLayoutTest] 的关系：那一组把原先钉旧函数（已删除）的两条用例改写为钉新策略，
 * 判别力不变；本文件补的是新策略的边界（栅格档位、多宽度、负输入、按需展开与 accepted）。
 */
class ChatLayoutPolicyTest {
    /** Theme.kt 的 Space 阶梯：2 / 4 / 8 / 12 / 16 / 24 / 32。 */
    private val spaceLadder = listOf(2, 4, 8, 12, 16, 24, 32)

    @Test fun guttersStayOnTokenLadderAndNeverOverflowNarrowScreens() {
        listOf(280, 320, 360, 412, 599, 600, 819, 820, 1280).forEach { width ->
            val metrics = chatLayoutMetrics(width)
            assertTrue("屏宽 $width 的边距 ${metrics.gutterDp} 不在 Space 栅格上", metrics.gutterDp in spaceLadder)
            assertTrue("屏宽 $width 的阅读轨 ${metrics.trackWidthDp} 超过屏宽", metrics.trackWidthDp <= width)
            assertTrue("屏宽 $width 的内容宽 ${metrics.listContentWidthDp} 溢出", metrics.listContentWidthDp in 1..metrics.trackWidthDp)
            assertEquals(
                "内容宽必须等于阅读轨减两侧边距",
                metrics.trackWidthDp - metrics.gutterDp * 2,
                metrics.listContentWidthDp,
            )
        }

        // 窄屏给足呼吸空间（16dp = SpaceLg），宽屏回到 SpaceXl；阅读轨仍封顶 760dp。
        assertEquals(ChatGutter.PHONE_DP, chatLayoutMetrics(360).gutterDp)
        assertEquals(ChatGutter.PHONE_DP, chatLayoutMetrics(412).gutterDp)
        assertEquals(ChatGutter.WIDE_DP, chatLayoutMetrics(820).gutterDp)
        assertEquals(ChatBreakpoints.READING_TRACK_DP, chatLayoutMetrics(1280).trackWidthDp)

        // 0 宽（极窄或异常读数）不得算出负内容宽。
        assertEquals(0, chatLayoutMetrics(0).listContentWidthDp)
    }

    @Test fun bubbleWidthNeverExceedsAvailableAndIsCappedOnWideScreens() {
        listOf(1, 120, 288, 328, 336, 480, 599, 600, 712, 1024).forEach { available ->
            listOf(true, false).forEach { fromUser ->
                val bubble = chatBubbleWidthDp(available, fromUser)
                assertTrue("可用宽 $available 下气泡 $bubble 溢出", bubble in 0..available)
            }
        }

        // 窄屏：两种角色都能用满可用宽，不再有 0.86 的用户气泡挤压。
        val phone = chatLayoutMetrics(360).listContentWidthDp
        assertEquals(phone, chatBubbleWidthDp(phone, fromUser = true))
        assertEquals(phone, chatBubbleWidthDp(phone, fromUser = false))

        // 宽屏：按角色封顶，长行不横向拉满整条阅读轨。
        val wide = chatLayoutMetrics(820).listContentWidthDp
        assertEquals(ChatBubbleCap.USER_DP, chatBubbleWidthDp(wide, fromUser = true))
        assertEquals(ChatBubbleCap.ASSISTANT_DP, chatBubbleWidthDp(wide, fromUser = false))
        assertTrue(chatBubbleWidthDp(wide, fromUser = true) < chatBubbleWidthDp(wide, fromUser = false))

        assertEquals(0, chatBubbleWidthDp(0, fromUser = false))
        assertEquals(0, chatBubbleWidthDp(-40, fromUser = true))
    }

    @Test fun latestMessageIndexIgnoresDaySeparators() {
        val rows = chatRows(
            listOf(
                Message("user", "第一句", 1_700_000_000_000L),
                Message("assistant", "第一答", 1_700_000_000_001L),
                Message("user", "隔天再问", 1_700_086_400_000L),
            ),
            nowMs = 1_700_086_400_000L,
        )
        assertTrue("两条自然日必须各插一个日期分隔", rows.count { it is ChatRow.Day } == 2)
        assertEquals(rows.indexOfLast { it is ChatRow.Msg }, chatLastMessageIndex(rows))
        assertEquals(-1, chatLastMessageIndex(emptyList()))
        assertEquals(-1, chatLastMessageIndex(listOf(ChatRow.Day("今天"))))
    }

    @Test fun operationRowAppearsOnlyForLatestMessageWithExecutableActions() {
        // 历史消息未展开：一律不占位（旧的固定 4 段每条都带 48dp 操作行）。
        val history = chatMessageActions(role = "assistant", isLastMessage = false, turnRunning = false, hasText = true)
        assertFalse("历史消息未展开时不得出现操作行", history.showRow)
        assertEquals(0, history.actionCount)

        val historyUser = chatMessageActions(role = "user", isLastMessage = false, turnRunning = false, hasText = true)
        assertFalse("历史用户消息未展开时同样不占位", historyUser.showRow)
        assertFalse(historyUser.canResend)

        // 最新一条：确有可执行动作才出现。
        val latestAssistant = chatMessageActions(role = "assistant", isLastMessage = true, turnRunning = false, hasText = true)
        assertTrue(latestAssistant.showRow)
        assertTrue(latestAssistant.canCopy)
        assertTrue(latestAssistant.canDelete)
        assertFalse("助理消息没有重发", latestAssistant.canResend)
        assertEquals(2, latestAssistant.actionCount)

        val latestUser = chatMessageActions(role = "user", isLastMessage = true, turnRunning = false, hasText = true)
        assertTrue(latestUser.showRow)
        assertTrue(latestUser.canResend)
        assertEquals(3, latestUser.actionCount)

        // 没有可执行动作（空正文）就不占位——展开也一样。
        val empty = chatMessageActions(role = "assistant", isLastMessage = true, turnRunning = false, hasText = false)
        assertFalse("没有可执行动作时不得占位", empty.showRow)
        assertEquals(0, empty.actionCount)
        val emptySelected = chatMessageActions(
            role = "assistant", isLastMessage = false, turnRunning = false, hasText = false, selected = true,
        )
        assertFalse("展开也没有可执行动作时仍不占位", emptySelected.showRow)

        // 有轮次在跑：重发不可执行（不画一个点了没反应的按钮）。
        val running = chatMessageActions(role = "user", isLastMessage = true, turnRunning = true, hasText = true)
        assertFalse(running.canResend)
        assertTrue(running.canCopy)
    }

    @Test fun selectedHistoryMessageExpandsToCopyResendAndDelete() {
        // 按需展开：历史消息点选 / 长按后，复制 / 重发 / 删会话三项能力一项不少。
        val expandedUser = chatMessageActions(
            role = "user", isLastMessage = false, turnRunning = false, hasText = true, selected = true,
        )
        assertTrue("历史用户消息展开后必须出现操作行", expandedUser.showRow)
        assertTrue(expandedUser.canCopy)
        assertTrue("历史用户消息的重发必须恢复可用", expandedUser.canResend)
        assertTrue(expandedUser.canDelete)
        assertEquals(3, expandedUser.actionCount)

        val expandedAssistant = chatMessageActions(
            role = "assistant", isLastMessage = false, turnRunning = false, hasText = true, selected = true,
        )
        assertTrue(expandedAssistant.showRow)
        assertTrue(expandedAssistant.canCopy)
        assertTrue(expandedAssistant.canDelete)
        assertFalse("助理消息没有重发", expandedAssistant.canResend)
        assertEquals(2, expandedAssistant.actionCount)

        // 展开不改变「没有可执行动作就不占位」的纪律。
        val expandedEmpty = chatMessageActions(
            role = "assistant", isLastMessage = false, turnRunning = false, hasText = false, selected = true,
        )
        assertFalse(expandedEmpty.showRow)
        assertEquals(0, expandedEmpty.actionCount)
    }

    @Test fun failureCardOwnsRetrySoMessageRowNeverOffersBlindResend() {
        // 失败轮在场时，重试入口只在失败卡里（它才认 accepted 语义），
        // 消息行不得再给一个盲目重发——**展开后也一样**。
        val pending = chatMessageActions(
            role = "user",
            isLastMessage = true,
            turnRunning = false,
            hasText = true,
            failureCardPending = true,
        )
        assertFalse("失败卡在场时消息行不得出现重发", pending.canResend)
        assertTrue(pending.canCopy)

        val pendingExpanded = chatMessageActions(
            role = "user",
            isLastMessage = false,
            turnRunning = false,
            hasText = true,
            failureCardPending = true,
            selected = true,
        )
        assertTrue("展开后复制 / 删会话仍在", pendingExpanded.showRow && pendingExpanded.canCopy && pendingExpanded.canDelete)
        assertFalse("展开后仍不得出现盲目重发（accepted 语义）", pendingExpanded.canResend)

        val defaultPending = chatMessageActions(role = "user", isLastMessage = true, turnRunning = false, hasText = true)
        assertTrue("默认（无失败卡）仍可重发", defaultPending.canResend)

        // 轮次在跑时展开同样不得给重发。
        val runningExpanded = chatMessageActions(
            role = "user", isLastMessage = false, turnRunning = true, hasText = true, selected = true,
        )
        assertFalse(runningExpanded.canResend)
    }
}
