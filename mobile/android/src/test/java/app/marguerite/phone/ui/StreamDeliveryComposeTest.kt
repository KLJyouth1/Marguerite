package app.marguerite.phone.ui

import androidx.compose.runtime.Composable
import androidx.compose.ui.platform.ComposeView
import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithText
import app.marguerite.phone.MainActivity
import app.marguerite.phone.ReplyDelivery
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/**
 * 送达方式在**界面上**的如实标注：整段返回后的回放必须写「整段返回后回放」，
 * 画面上不得出现任何「流式」字样；只有真增量才写「流式接收中」。
 *
 * 边界：这是软件渲染下的语义树证据，不是真机验收。
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class StreamDeliveryComposeTest {
    @get:Rule
    val compose = createAndroidComposeRule<MainActivity>()

    private var composeView: ComposeView? = null

    private fun render(content: @Composable () -> Unit) {
        val activity = compose.activity
        activity.runOnUiThread {
            val view = ComposeView(activity)
            composeView = view
            activity.setContentView(view)
            view.setContent { MargueriteTheme("light") { content() } }
        }
        compose.waitForIdle()
    }

    @Test fun replayBubbleLabelsWholeReplyAndNeverShowsStreamingWording() {
        render { StreamBubble("整段返回的正文", streamed = false) }
        compose.onNodeWithText(ReplyDelivery.REPLAY_LABEL).assertExists()
        compose.onNode(hasText("整段返回的正文", substring = true)).assertExists()
        // 关键钉子：回放画面上不得出现「流式」字样。
        compose.onAllNodes(hasText("流式", substring = true)).assertCountEquals(0)
    }

    @Test fun liveBubbleLabelsRealIncrementalDelivery() {
        render { StreamBubble("增量正文", streamed = true) }
        compose.onNodeWithText(ReplyDelivery.LIVE_LABEL).assertExists()
        compose.onNode(hasText("增量正文", substring = true)).assertExists()
    }
}
