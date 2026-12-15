package app.marguerite.phone.ui

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

/**
 * 首页养成文案的诚实性契约（S3 新规则）。
 *
 * 养成已改成「成长值 = 已完成任务×5 + 已保存记忆×3 + 真实对话轮次×1」，
 * `streakDays` 也已改成「陪伴天数、缺席不清零」。首页仍显示旧文案就等于在骗用户：
 *  · 「亲密度 X · 连续 N 天」—— 两个指标名都已不成立；
 *  · 「装扮还没解锁：多摸头、完成任务、天天来。」—— 摸头与天天来**都不计入**成长。
 *
 * 判据只读源码文本（剥掉注释、保留字符串），因此不会给令牌门禁添裸值。
 * 变异自证：把这两处文案改回原文，这里的用例必须红。
 */
class HomeCopyContractTest {
    private val repoRoot = File("../../").canonicalFile
    private val home = File(repoRoot, "mobile/android/src/main/java/app/marguerite/phone/ui/Home.kt").readText()

    /** 剥掉行注释与块注释；字符串原样保留 —— 判的是会说出口的文案，不是代码注释。 */
    private fun stripComments(text: String): String {
        val out = StringBuilder(text.length)
        var i = 0
        var state = "code"
        while (i < text.length) {
            val c = text[i]
            when (state) {
                "code" -> when {
                    text.startsWith("//", i) -> { state = "line"; i += 2 }
                    text.startsWith("/*", i) -> { state = "block"; i += 2 }
                    text.startsWith("\"\"\"", i) -> { out.append("\"\"\""); state = "raw"; i += 3 }
                    c == '"' -> { out.append(c); state = "string"; i++ }
                    else -> { out.append(c); i++ }
                }
                "line" -> { if (c == '\n') { out.append(c); state = "code" }; i++ }
                "block" -> {
                    if (text.startsWith("*/", i)) { state = "code"; i += 2 } else { if (c == '\n') out.append(c); i++ }
                }
                "string" -> {
                    out.append(c)
                    when {
                        c == '\\' && i + 1 < text.length -> { out.append(text[i + 1]); i += 2 }
                        c == '"' -> { state = "code"; i++ }
                        else -> i++
                    }
                }
                else -> { // raw
                    if (text.startsWith("\"\"\"", i)) { out.append("\"\"\""); state = "code"; i += 3 } else { out.append(c); i++ }
                }
            }
        }
        return out.toString()
    }

    private val code = stripComments(home)

    private fun mallowCard(): String {
        assertTrue("Home.kt 里找不到 Mallow 养成卡（HomeCard.MALLOW ->）", code.contains("HomeCard.MALLOW ->"))
        assertTrue("Home.kt 里找不到养成卡边界（HomeCard.PLAN ->）", code.contains("HomeCard.PLAN ->"))
        return code.substringAfter("HomeCard.MALLOW ->").substringBefore("HomeCard.PLAN ->")
    }

    @Test fun retiredDriversAreGoneFromHomeCopy() {
        assertFalse("首页文案仍把「摸头」说成成长来源", code.contains("摸头"))
        assertFalse("首页文案仍把「天天来」说成成长来源", code.contains("天天来"))
    }

    @Test fun mallowSummaryUsesTheNewMetricNames() {
        val card = mallowCard()
        assertTrue("摘要行必须改说「成长值」", card.contains("成长值"))
        assertTrue("摘要行必须改说「陪伴」天数（缺席不清零，不再是连续）", card.contains("陪伴"))
        assertFalse("摘要行不得再显示已不存在的「亲密度」", card.contains("亲密度"))
        assertFalse("摘要行不得再显示已不存在的「连续」天数", card.contains("连续"))
    }

    @Test fun lockedOutfitCopyNamesOnlyRealDrivers() {
        val card = mallowCard()
        assertTrue("未解锁文案必须点名真实驱动：任务", card.contains("任务"))
        assertTrue(
            "未解锁文案必须点名真实驱动：记忆或对话",
            card.contains("记忆") || card.contains("对话"),
        )
        assertFalse("未解锁文案不得再提「摸头」", card.contains("摸头"))
        assertFalse("未解锁文案不得再提「天天来」", card.contains("天天来"))
    }
}
