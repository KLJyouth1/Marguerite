package app.marguerite.phone.ui

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

/**
 * 动效时长令牌契约（2026-12-14 迁移）。
 *
 * 迁移口径：界面里的 33 处 `tween(<数字>)` 全部换成 Theme.kt 的具名令牌，
 * **数值逐处不变、只换来源**。`scripts/check-mobile-tokens.py` 判据 5 能拦住
 * 「有人把时长写回裸数值」，但拦不住「有人把令牌的值改了」—— 那种改动编译照过、
 * 视觉照偏，门禁读数照样是 0。本测试就是钉住后者：值一动就红。
 *
 * 口径与 AppPaletteContractTest 一致：只读源码文本，不构造颜色、不写 dp 圆角，
 * 因此本文件自身不会给那道门禁添裸值。
 */
class MotionTokenContractTest {
    private val repoRoot = File("../../").canonicalFile
    private val uiDir = File(repoRoot, "mobile/android/src/main/java/app/marguerite/phone/ui")
    private val theme = File(uiDir, "Theme.kt").readText()

    /** 迁移前各调用点的实测毫秒值；令牌只许换来源，不许改数值。 */
    private val migrated = mapOf(
        "MotionExitFast" to 120,
        "MotionTabExit" to 140,
        "MotionFast" to 160,
        "MotionFadeIn" to 200,
        "MotionQuick" to 220,
        "MotionBase" to 240,
        "MotionDock" to 260,
        "MotionSlide" to 280,
        "MotionEnter" to 300,
        "MotionEnterSlide" to 360,
        "MotionReveal" to 420,
        "MotionSplashFade" to 450,
        "MotionHop" to 700,
        "MotionBreatheBusy" to 1100,
        "MotionTypingDots" to 1200,
        "MotionFx" to 1800,
        "MotionBreatheIdle" to 2400,
        "MotionPulse" to 2600,
        "MotionSway" to 3200,
        "MotionGazeB" to 3700,
        "MotionBlink" to 4200,
        "MotionDrift" to 5200,
        "MotionEar" to 5800,
    )

    private fun declaredMillis(name: String): Int? =
        Regex("(?m)^val\\s+$name\\s*=\\s*(\\d+)\\s*$").find(theme)?.groupValues?.get(1)?.toInt()

    @Test fun motionTokensKeepMigratedValues() {
        migrated.forEach { (name, millis) ->
            val declared = declaredMillis(name)
            assertTrue("Theme.kt 缺少动效时长令牌 $name", declared != null)
            assertEquals("令牌 $name 的毫秒值被改动（迁移口径是只换来源、不改时长）", millis, declared)
        }
    }

    @Test fun everyReferencedMotionTokenIsDeclared() {
        val reference = Regex("(?<![A-Za-z0-9_])Motion[A-Z][A-Za-z0-9_]*")
        val referenced = uiDir.listFiles { file -> file.isFile && file.extension == "kt" && file.name != "Theme.kt" }
            ?.flatMap { file -> reference.findAll(file.readText()).map { it.value }.toList() }
            ?.toSet()
            ?: emptySet()
        assertTrue("ui/ 下没有任何文件引用动效时长令牌 —— 迁移被整体回退了", referenced.isNotEmpty())
        referenced.forEach { name ->
            assertTrue("界面引用了 Theme.kt 中不存在的动效时长令牌 $name", declaredMillis(name) != null)
        }
    }
}
