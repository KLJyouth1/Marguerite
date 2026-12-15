package app.marguerite.phone.ui

import app.marguerite.phone.MainActivity
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** Task 1.15: 首开仪式不得劫持系统返回；跳过必须仍可结束仪式。 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class Task115RitualSystemBackTest {
    @get:Rule
    val compose = createAndroidComposeRule<MainActivity>()

    private fun renderRitual(onFinished: () -> Unit) {
        val activity = compose.activity
        activity.runOnUiThread {
            val view = androidx.compose.ui.platform.ComposeView(activity)
            activity.setContentView(view)
            view.setContent {
                MargueriteTheme(theme = "light") {
                    DawnRitual(onFinished = onFinished)
                }
            }
        }
        compose.waitForIdle()
    }

    @Test fun systemBackFinishesRitualWithoutFinishingActivity() {
        var finished = 0
        renderRitual { finished++ }

        compose.activity.runOnUiThread { compose.activity.onBackPressedDispatcher.onBackPressed() }
        compose.waitUntil(timeoutMillis = 3_000) { finished == 1 }

        compose.runOnIdle {
            assertEquals(1, finished)
            assertFalse("返回应先关闭仪式，而不是直接退出 Activity", compose.activity.isFinishing)
        }
    }

    @Test fun absoluteDeadlineFinishesEvenWhenFrameCallbacksStop() {
        assertEquals(false, ritualDeadlineReached(13_999L, 14_000L))
        assertEquals(true, ritualDeadlineReached(14_000L, 14_000L))
        assertEquals(true, ritualDeadlineReached(Long.MAX_VALUE, 14_000L))
        var calls = 0
        val finish = ritualFinishOnce { calls++ }
        finish()
        finish()
        assertEquals(1, calls)
    }

    @Test fun watchdogCompletesAndCancelsFrameLoopWhenFrameCallbackNeverReturns() {
        kotlinx.coroutines.runBlocking {
            var finished = 0
            var frameCancelled = false
            superviseRitual(
                frameLoop = {
                    try {
                        kotlinx.coroutines.awaitCancellation()
                    } finally {
                        frameCancelled = true
                    }
                },
                watchdog = { /* 模拟绝对截止已到，不等真实 14 秒 */ },
                onFinished = { finished++ },
            )
            assertEquals(1, finished)
            assertEquals(true, frameCancelled)
        }
    }

    @Test fun visibleSkipStillFinishesRitual() {
        var finished = 0
        renderRitual { finished++ }

        compose.onNodeWithText("跳过").performClick()
        compose.waitUntil(timeoutMillis = 3_000) { finished == 1 }

        compose.runOnIdle { assertEquals(1, finished) }
    }
}
