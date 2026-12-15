package app.marguerite.phone.ui

import androidx.compose.ui.graphics.Color
import org.junit.Assert.assertTrue
import org.junit.Test
import kotlin.math.pow

/**
 * 对比度契约（P0）：直接按令牌色值实算 WCAG 2.1 对比度，浅色 / 深色两套都必须达标。
 *
 * 判据（不可为了好看而调低）：
 *  · 文本 4.5:1 —— `textFaint` 与琥珀（「不可得」的原因）落在 surface / surfaceAlt 上；
 *  · 非文本 3:1 —— `line`（环底轨 / 描边）落在 surface 上。
 *
 * 口径与 scripts/check-mobile-tokens.py 一致：本文件不构造颜色、不写色值字面量，
 * 全部从 Theme.kt 的令牌读，所以既不会给那道门禁添裸值，也不会和令牌漂移。
 * 变异自证：把 Theme.kt 的令牌改回修复前的值，这里的用例必须红。
 */
class ContrastTokenContractTest {
    private companion object {
        const val TEXT = 4.5
        const val NON_TEXT = 3.0
    }

    private fun channel(v: Float): Double {
        val x = v.toDouble()
        return if (x <= 0.03928) x / 12.92 else ((x + 0.055) / 1.055).pow(2.4)
    }

    private fun luminance(c: Color): Double =
        0.2126 * channel(c.red) + 0.7152 * channel(c.green) + 0.0722 * channel(c.blue)

    private fun contrast(a: Color, b: Color): Double {
        val la = luminance(a)
        val lb = luminance(b)
        return (maxOf(la, lb) + 0.05) / (minOf(la, lb) + 0.05)
    }

    private fun assertMeets(what: String, actual: Double, threshold: Double) {
        assertTrue("$what = ${"%.2f".format(actual)}:1，低于要求的 $threshold:1", actual >= threshold)
    }

    // ── 最弱一档正文：文本 4.5:1 ─────────────────────────────────────────────

    @Test fun textFaintMeetsTextContrastInDarkTheme() {
        assertMeets("深色 textFaint on surface", contrast(darkMq.textFaint, darkMq.surface), TEXT)
        assertMeets("深色 textFaint on surfaceAlt", contrast(darkMq.textFaint, darkMq.surfaceAlt), TEXT)
    }

    @Test fun textFaintMeetsTextContrastInLightTheme() {
        assertMeets("浅色 textFaint on surface", contrast(lightMq.textFaint, lightMq.surface), TEXT)
        assertMeets("浅色 textFaint on surfaceAlt", contrast(lightMq.textFaint, lightMq.surfaceAlt), TEXT)
    }

    // ── 琥珀（「不可得」的原因 / 警示）：文本 4.5:1 ───────────────────────────

    @Test fun amberMeetsTextContrastInDarkTheme() {
        assertMeets("深色 Amber on surface", contrast(AmberDark, darkMq.surface), TEXT)
        assertMeets("深色 Amber on surfaceAlt", contrast(AmberDark, darkMq.surfaceAlt), TEXT)
    }

    @Test fun amberMeetsTextContrastInLightTheme() {
        assertMeets("浅色 Amber on surface", contrast(AmberLight, lightMq.surface), TEXT)
        assertMeets("浅色 Amber on surfaceAlt", contrast(AmberLight, lightMq.surfaceAlt), TEXT)
    }

    // ── 环底轨 / 描边：非文本 3:1 ────────────────────────────────────────────

    @Test fun lineMeetsNonTextContrastInDarkTheme() {
        assertMeets("深色 line on surface", contrast(darkMq.line, darkMq.surface), NON_TEXT)
    }

    @Test fun lineMeetsNonTextContrastInLightTheme() {
        assertMeets("浅色 line on surface", contrast(lightMq.line, lightMq.surface), NON_TEXT)
    }
}
