package app.marguerite.phone.ui

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

/**
 * APP 装饰色板契约（2026-12-13 裁决：紫粉渐变按「顶级大众审美」退役）。
 *
 * 守卫三件事，全部静态可判：
 *  1. 薰衣草 / 虹彩粉令牌不再被声明或引用；
 *  2. 装饰色板里不再出现紫 / 粉色值（含夜景地平线此前的紫灰）；
 *  3. 头像环首尾同色（conic 在 360° 处无接缝），且只引用仍存在的令牌。
 *
 * 口径与 scripts/check-mobile-tokens.py 一致：只读源码文本，不构造颜色，
 * 因此本文件自身不会给那道门禁添裸值。
 */
class AppPaletteContractTest {
    private val repoRoot = File("../../").canonicalFile
    private val theme = File(repoRoot, "mobile/android/src/main/java/app/marguerite/phone/ui/Theme.kt").readText()
    private val chrome = File(repoRoot, "mobile/android/src/main/java/app/marguerite/phone/ui/AppChrome.kt").readText()

    private fun declares(source: String, name: String): Boolean =
        Regex("""(?m)^\s*(?:private |internal |public )?val\s+$name\s*=\s*Color\s*\(""").containsMatchIn(source)

    @Test fun retiredPurplePinkTokensAreGone() {
        listOf("AppLavender", "AppIrisPink", "CsLavender").forEach { name ->
            assertFalse("Theme.kt 仍声明已退役令牌 $name", declares(theme, name))
            assertFalse("AppChrome.kt 仍引用已退役令牌 $name", chrome.contains(name))
        }
    }

    @Test fun decorativePaletteHasNoPurplePinkValues() {
        listOf("0xFFC9B9E6", "0xFFECC9D8", "0xFFCBB8E6", "0xFF57485A").forEach { value ->
            assertFalse("Theme.kt 仍含紫/粉色值 $value", theme.contains(value, ignoreCase = true))
            assertFalse("AppChrome.kt 仍含紫/粉色值 $value", chrome.contains(value, ignoreCase = true))
        }
    }

    @Test fun avatarRingIsClosedAndOnlyUsesLivingTokens() {
        val ring = Regex("""val\s+AppAvatarRingBrush\s*=\s*Brush\.sweepGradient\(([\s\S]*?)\n\)""")
            .find(chrome)
            ?.groupValues
            ?.get(1)
        assertTrue("未找到 AppAvatarRingBrush 定义", ring != null)

        val stops = Regex("""to\s+([A-Za-z_][A-Za-z0-9_]*)""").findAll(ring!!).map { it.groupValues[1] }.toList()
        assertTrue("头像环至少三段色停，实际 ${stops.size}", stops.size >= 3)
        assertTrue("头像环首尾同色（360° 处无接缝）：${stops.first()} != ${stops.last()}", stops.first() == stops.last())
        stops.forEach { name ->
            assertTrue("头像环引用了 Theme.kt 中不存在的令牌 $name", declares(theme, name))
        }
    }

    @Test fun screenGradientOnlyUsesLivingTokens() {
        // 只取 listOf(...) 里的色停：整段表达式里还有 Brush / verticalGradient / listOf 这些
        // 构造名，它们不是令牌，按标识符一刀切会把它们也算成「不存在的令牌」。
        val stops = Regex("""val\s+AppScreenGradient\s*=\s*Brush\.verticalGradient\(\s*listOf\(([^)]*)\)""")
            .find(chrome)
            ?.groupValues
            ?.get(1)
            ?.split(",")
            ?.map { it.trim() }
            ?.filter { it.isNotEmpty() }
            ?: emptyList()
        assertTrue("未找到 AppScreenGradient 的 listOf 色停", stops.isNotEmpty())
        assertTrue("屏底渐变至少两段，实际 ${stops.size}", stops.size >= 2)
        stops.forEach { name ->
            assertTrue("屏底渐变引用了 Theme.kt 中不存在的令牌 $name", declares(theme, name))
        }
    }
}
