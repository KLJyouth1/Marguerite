package app.marguerite.phone.ui

import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

/**
 * 接线契约：设置页「外观」必须真的挂上动效 / 取色两行。
 *
 * 动效站点与设置行在 [AppearanceMotionSingleSourceTest] 里是直接渲染 `AppearanceSettingsRows()` 验证的；
 * 这里钉住「用户从设置页走得到它」—— 否则那两行就是一段没人调用的死代码。
 * 口径与 AppPaletteContractTest 一致：只读源码文本，不构造颜色、不写 dp 圆角。
 */
class AppearanceSettingsWiringTest {
    private val repoRoot = File("../../").canonicalFile
    private val profile = File(repoRoot, "mobile/android/src/main/java/app/marguerite/phone/ui/Profile.kt").readText()

    @Test fun settingsScreenRendersAppearanceRows() {
        assertTrue(
            "SettingsScreen 里必须挂上 AppearanceSettingsRows()，否则外观设置行没有入口",
            Regex("""fun\s+SettingsScreen[\s\S]*?AppearanceSettingsRows\(\)""").containsMatchIn(profile),
        )
    }

    @Test fun settingsScreenExplainsThemeModeInPlainWords() {
        assertTrue(
            "主题模式必须用大白话说明它影响什么",
            profile.contains("决定 APP 用浅色还是深色外观"),
        )
    }
}
