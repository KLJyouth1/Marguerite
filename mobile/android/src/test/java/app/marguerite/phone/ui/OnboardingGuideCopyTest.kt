package app.marguerite.phone.ui

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * 首次引导的可判定片段：进度文案、起始提示词、诚实预期那句。
 *
 * 全部对着 [onboardingProgressLabel] / [onboardingStarterPrompt] / [ONBOARDING_HONEST_NOTE] 的真实输出判，
 * 不对着「我以为会输出什么」判：把进度里的剩余量级拿掉、把起始提示词改回编造偏好，
 * 这里的用例会判红。
 */
class OnboardingGuideCopyTest {

    @Test fun progressLabelCarriesStepCountAndRemainingMagnitude() {
        val label = onboardingProgressLabel(1, ONBOARDING_STEPS)
        assertTrue("进度必须写明当前步与总步数：$label", label.contains("第 1 步 / 共 6 步"))
        assertTrue("进度必须给出剩余时间量级：$label", label.contains("约"))
        assertTrue("剩余量级必须带时间单位：$label", label.contains("分钟") || label.contains("秒"))
    }

    @Test fun everyStepReportsItsOwnNumberAndAShrinkingRemainingMagnitude() {
        val steps = 1..ONBOARDING_STEPS
        steps.forEach { step ->
            val label = onboardingProgressLabel(step, ONBOARDING_STEPS)
            assertTrue("第 $step 步必须写明自己的步数：$label", label.contains("第 $step 步 / 共 $ONBOARDING_STEPS 步"))
            assertTrue("第 $step 步必须给出剩余量级：$label", label.contains("约"))
        }
        val seconds = steps.map { onboardingRemainingSeconds(it, ONBOARDING_STEPS) }
        assertEquals("剩余时间必须随步数递减", seconds.sortedDescending(), seconds)
        assertTrue("最后一步也必须给出量级", onboardingProgressLabel(ONBOARDING_STEPS, ONBOARDING_STEPS).contains("约"))
    }

    @Test fun starterIsNeutralWhenNothingWasFilled() {
        assertEquals(ONBOARDING_NEUTRAL_STARTER, onboardingStarterPrompt("", emptySet()))
        assertEquals("空白称呼等同没填", ONBOARDING_NEUTRAL_STARTER, onboardingStarterPrompt("   ", emptySet()))
        assertEquals("填了称呼只多一个称呼，其余仍是中性默认", "阿树，" + ONBOARDING_NEUTRAL_STARTER, onboardingStarterPrompt("阿树", emptySet()))
    }

    @Test fun starterFollowsWhatTheUserActuallyFilled() {
        val research = onboardingStarterPrompt("", setOf("研究调研"))
        assertFalse("选了方向就不能再退回中性默认", research == ONBOARDING_NEUTRAL_STARTER)
        assertTrue("研究方向的起始提示词必须谈来源：$research", research.contains("来源"))
        assertEquals(
            "多个方向按 Purposes 固定顺序取值，结果可复现",
            onboardingStarterPrompt("", setOf("项目助理")),
            onboardingStarterPrompt("", setOf("研究调研", "项目助理")),
        )
        assertTrue("填了称呼就必须带上：", onboardingStarterPrompt("阿树", setOf("日程与提醒")).startsWith("阿树，"))
    }

    @Test fun honestExpectationIsOneSentenceWithoutAbsoluteClaims() {
        val note = ONBOARDING_HONEST_NOTE
        assertTrue("必须说清擅长什么", note.contains("擅长"))
        assertTrue("必须说清不擅长什么", note.contains("不擅长"))
        assertTrue("必须说清内容可以改", note.contains("改"))
        assertTrue("必须说清内容可以重做", note.contains("重做"))
        assertEquals("只给一句，不是一堵墙", 1, note.count { it == '。' })
        assertTrue("一句不能写成一堵墙（${note.length} 字）", note.length <= 60)
        listOf("只在本机", "不上传", "不会发送", "仅保存在本机", "绝对", "永远", "一定不会").forEach { banned ->
            assertFalse("诚实预期不得出现无范围限定的绝对断言：$banned", note.contains(banned))
        }
    }

    @Test fun landingNoticePutsTheStarterInFrontOfTheUser() {
        assertEquals("先从这条开始：$ONBOARDING_NEUTRAL_STARTER", onboardingLandingNotice("", emptySet()))
        assertTrue(onboardingLandingNotice("阿树", setOf("日程与提醒")).contains("阿树，"))
    }
}
