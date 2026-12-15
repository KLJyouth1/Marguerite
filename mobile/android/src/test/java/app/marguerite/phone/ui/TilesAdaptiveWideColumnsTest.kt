package app.marguerite.phone.ui

import androidx.compose.ui.platform.ComposeView
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import app.marguerite.phone.MainActivity
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/**
 * 计数瓦片的列数自适应契约（宽屏侧）：窗口 900dp 时列数必须增加，四张瓦片排成一行。
 *
 * 窗口宽度用 Robolectric 的 qualifiers 真正放大（`+w900dp-h700dp`）—— 不用 `requiredWidth`：
 * 超出窗口的节点在 Robolectric 下报出的边界不可信，窗口内才可信。
 *
 * 变异自证：把 TilesPanel 改回固定 2×2，这两条用例都必须红。
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], qualifiers = "+w900dp-h700dp")
class TilesAdaptiveWideColumnsTest {
    @get:Rule
    val compose = createAndroidComposeRule<MainActivity>()

    private fun renderTiles() {
        val activity = compose.activity
        activity.runOnUiThread {
            val view = ComposeView(activity)
            activity.setContentView(view)
            view.setContent {
                MargueriteTheme("light") {
                    DashboardPanel(TodayPanel.TILES, tilesInputs(), DashboardActions())
                }
            }
        }
        compose.waitForIdle()
    }

    @Test fun wideWindowAddsColumns() {
        renderTiles()

        val columns = renderedTileColumns(compose)
        assertTrue("宽屏（900dp）列数必须多于 2，实际 $columns", columns > 2)
    }

    @Test fun wideWindowPutsAllFourTilesInOneRow() {
        renderTiles()

        assertEquals("宽屏（900dp）四张瓦片应排成一行", 4, renderedTileColumns(compose))
    }
}
