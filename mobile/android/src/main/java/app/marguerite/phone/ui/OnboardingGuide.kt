package app.marguerite.phone.ui

import app.marguerite.phone.Purposes

/**
 * 首次引导的可判定片段（2026-12-14 首开体验修复）。
 *
 * 进度文案与起始提示词都是纯函数，界面只负责把它们摆出来：
 *  - 进度必须同时给出「第 N 步 / 共 M 步」与剩余时间量级，用户才知道还剩多久；
 *  - 起始提示词只能由用户**已经填过**的信息推出来；什么都没填（跳过）时一律中性默认，
 *    不编造姓名与偏好。
 */

/** 引导总步数（与 Onboarding 的 pager 页数同源）。 */
internal const val ONBOARDING_STEPS = 6

/** 每一步的量级估计（秒）：只读页约 15 秒，是量级不是承诺。 */
private const val ONBOARDING_SECONDS_PER_STEP = 15

/** 中性默认起始提示词：什么都没选、什么都没填时用它。 */
internal const val ONBOARDING_NEUTRAL_STARTER = "先跟我说说你今天最想搞定的一件事，我帮你拆成第一步。"

/**
 * 首次使用前的一句诚实预期：擅长什么、不擅长什么、内容都可以改和重做。
 * 只给一句（不是一堵免责声明墙），也不写无范围限定的绝对断言。
 */
internal const val ONBOARDING_HONEST_NOTE = "我擅长记录、提醒和把事跟完，不擅长深度研究与执行；写下的内容都能改，也能重做。"

/** 走到第 [step] 步（1-based）时还剩多少秒。 */
internal fun onboardingRemainingSeconds(step: Int, total: Int = ONBOARDING_STEPS): Int =
    (total - step + 1).coerceAtLeast(1) * ONBOARDING_SECONDS_PER_STEP

/** 「第 N 步 / 共 M 步 · 约 X」；剩余量级满一分钟按分钟向上取整，不足一分钟写秒。 */
internal fun onboardingProgressLabel(step: Int, total: Int = ONBOARDING_STEPS): String {
    val seconds = onboardingRemainingSeconds(step, total)
    val magnitude = if (seconds >= 60) "约 ${(seconds + 59) / 60} 分钟" else "约 $seconds 秒"
    return "第 $step 步 / 共 $total 步 · $magnitude"
}

/**
 * 引导结束时的起始提示词，与用户已填信息一致。
 * 姓名留空就不带称呼；方向按 [Purposes] 的固定顺序取第一个已选项，没选就是中性默认。
 */
internal fun onboardingStarterPrompt(name: String, chosen: Set<String>): String {
    val who = name.trim()
    val lead = if (who.isEmpty()) "" else "$who，"
    val body = when (Purposes.firstOrNull { it in chosen }) {
        "项目助理" -> "帮我把手上最要紧的一件事拆成三步，今天先做第一步。"
        "生活助理" -> "帮我把今天要记的事列三条，先从最要紧的那条开始。"
        "研究调研" -> "我想先弄清一个题目：帮我列出该查的三个来源和要问的问题。"
        "日程与提醒" -> "帮我把明天要做的事排个先后，并提醒我第一件。"
        "文件与成果" -> "帮我把一份材料整理成要点清单，先给我结构。"
        else -> ONBOARDING_NEUTRAL_STARTER
    }
    return lead + body
}

/** 引导结束（含跳过）后落到主界面时带过去的那句：把起始提示词直接摆在用户面前。 */
internal fun onboardingLandingNotice(name: String, chosen: Set<String>): String =
    "先从这条开始：" + onboardingStarterPrompt(name, chosen)
