package app.marguerite.phone.ui

import androidx.compose.runtime.Composable
import androidx.compose.ui.platform.ComposeView
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.test.hasProgressBarRangeInfo
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.unit.dp
import app.marguerite.phone.MainActivity
import app.marguerite.phone.RpcPhase
import app.marguerite.phone.Status
import app.marguerite.phone.Task
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/**
 * 环的无障碍语义契约：读屏必须能读出进度（当前值 / 最小 / 最大），而不是一个不可读的圆。
 *
 * 变异自证：把 DashRing 里的 `progressBarRangeInfo` 去掉，这里三条用例都必须红。
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class DashRingSemanticsTest {
    @get:Rule
    val compose = createAndroidComposeRule<MainActivity>()

    private fun render(content: @Composable () -> Unit) {
        val activity = compose.activity
        activity.runOnUiThread {
            val view = ComposeView(activity)
            activity.setContentView(view)
            view.setContent { MargueriteTheme("light") { content() } }
        }
        compose.waitForIdle()
    }

    @Test fun ringAnnouncesItsProgress() {
        render { val mq = LocalMq.current; DashRing(0.5f, 56.dp, SpaceXs, mq.accent) }

        compose.onNode(hasProgressBarRangeInfo(ProgressBarRangeInfo(0.5f, 0f..1f))).assertExists()
    }

    @Test fun ringClampsFractionsOutsideZeroToOne() {
        render { val mq = LocalMq.current; DashRing(1.4f, 56.dp, SpaceXs, mq.accent) }

        compose.onNode(hasProgressBarRangeInfo(ProgressBarRangeInfo(1f, 0f..1f))).assertExists()
    }

    @Test fun completionPanelRingAnnouncesTheRealFraction() {
        val tasks = listOf(
            Task("a", "任务 a", "", Status.DONE, 0L, emptyList(), "", 1L),
            Task("b", "任务 b", "", Status.TODO, 0L, emptyList(), "", 2L),
            Task("c", "任务 c", "", Status.TODO, 0L, emptyList(), "", 3L),
        )
        val inputs = DashboardInputs(
            nowMs = 1_700_000_000_000L,
            dayStartMs = 1_700_000_000_000L,
            dayEndMs = 1_700_000_000_000L + 86_400_000L,
            calendarGranted = false,
            events = emptyList(),
            reminders = DashState.Ready(emptyList()),
            tasks = tasks,
            memories = emptyList(),
            usage = UsageBlockState.NeedsRelogin(UsageReloginReason.NOT_SIGNED_IN),
            desktopPaired = false,
            rpcPhase = RpcPhase.IDLE,
            desktopSessions = null,
            desktopFailure = null,
            desktopBusy = false,
        )
        render { DashboardPanel(TodayPanel.COMPLETION, inputs, DashboardActions()) }

        compose.onNode(hasProgressBarRangeInfo(ProgressBarRangeInfo(1f / 3f, 0f..1f))).assertExists()
    }
}
