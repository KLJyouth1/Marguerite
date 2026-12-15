package app.marguerite.phone.ui

import androidx.compose.runtime.SideEffect
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.ComposeView
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import app.marguerite.phone.MainActivity
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/**
 * 琥珀按主题分叉的接线契约：`Amber` 这一个名字在浅色主题下必须给 [AmberLight]、
 * 深色主题下必须给 [AmberDark] —— 否则 45 处调用点里没有任何一处会跟着主题走。
 *
 * 变异自证：把 `MargueriteTheme` 里那行写回删掉（或把两个令牌改成同一个值），这里必须红。
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class ThemeAmberForkTest {
    @get:Rule
    val compose = createAndroidComposeRule<MainActivity>()

    private fun amberIn(theme: String): Color {
        var seen: Color? = null
        val activity = compose.activity
        activity.runOnUiThread {
            val view = ComposeView(activity)
            activity.setContentView(view)
            view.setContent {
                MargueriteTheme(theme) { SideEffect { seen = Amber } }
            }
        }
        compose.waitForIdle()
        return requireNotNull(seen) { "$theme 主题下没有读到 Amber" }
    }

    @Test fun lightThemeResolvesAmberToTheLightToken() {
        assertEquals(AmberLight, amberIn("light"))
    }

    @Test fun darkThemeResolvesAmberToTheBrandToken() {
        assertEquals(AmberDark, amberIn("dark"))
    }

    @Test fun theTwoThemeTokensAreActuallyDifferent() {
        assertNotEquals("浅色 / 深色琥珀必须是两个不同的值，否则等于没有分叉", AmberLight, AmberDark)
    }
}
