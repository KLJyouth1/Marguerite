package app.marguerite.phone.ui

import androidx.compose.ui.platform.ComposeView
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.unit.dp
import app.marguerite.phone.MainActivity
import app.marguerite.phone.RpcPhase
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/**
 * 计数瓦片的列数自适应契约（窄屏侧）：窄屏必须仍是 2 列 —— 自适应不得让窄屏回退。
 *
 * 列数用真实渲染出来的语义节点左边界去数（同一列的瓦片左边界相同）。
 * 宽屏侧在 [TilesAdaptiveWideColumnsTest]（窗口 900dp）。
 *
 * 变异自证：把 TilesPanel 改回固定 2×2，窄屏用例仍绿，但宽屏用例必须红。
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class TilesAdaptiveColumnsTest {
    @get:Rule
    val compose = createAndroidComposeRule<MainActivity>()

    @Test fun narrowWindowKeepsTwoColumns() {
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

        assertEquals("窄屏（320dp 窗口）必须仍是 2 列", 2, renderedTileColumns(compose))
    }

    // ── 列数公式（GridCells.Adaptive 等价，下限 2）────────────────────────────

    @Test fun columnFormulaMatchesAdaptiveWithAFloorOfTwo() {
        assertEquals(2, tileColumns(280.dp))
        assertEquals(2, tileColumns(288.dp))
        assertEquals(2, tileColumns(328.dp))
        assertEquals(2, tileColumns(358.dp))
        assertTrue("600dp 必须多于 2 列", tileColumns(600.dp) > 2)
        assertTrue("868dp 必须多于 2 列", tileColumns(868.dp) > 2)
    }
}

internal fun tilesInputs() = DashboardInputs(
    nowMs = 1_700_000_000_000L,
    dayStartMs = 1_700_000_000_000L,
    dayEndMs = 1_700_000_000_000L + 86_400_000L,
    calendarGranted = false,
    events = emptyList(),
    reminders = DashState.Ready(emptyList()),
    tasks = emptyList(),
    memories = emptyList(),
    usage = UsageBlockState.NeedsRelogin(UsageReloginReason.NOT_SIGNED_IN),
    desktopPaired = false,
    rpcPhase = RpcPhase.IDLE,
    desktopSessions = null,
    desktopFailure = null,
    desktopBusy = false,
)

internal val tileLabels = listOf("未完成任务", "当期消耗", "桌面会话", "记忆条数")

/** 真实渲染出的列数 = 四张瓦片左边界的去重个数（同一列的瓦片左边界相同）。 */
internal fun renderedTileColumns(
    compose: androidx.compose.ui.test.junit4.AndroidComposeTestRule<*, MainActivity>,
): Int = tileLabels.map {
    compose.onNodeWithText(it).fetchSemanticsNode().boundsInWindow.left
}.distinct().size
