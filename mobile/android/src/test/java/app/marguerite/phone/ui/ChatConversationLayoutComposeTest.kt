package app.marguerite.phone.ui

import android.content.Context
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.ComposeView
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.test.SemanticsNodeInteraction
import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.hasSetTextAction
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithContentDescription
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.dp
import androidx.core.graphics.Insets
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import app.marguerite.phone.AppModel
import app.marguerite.phone.KeyBridge
import app.marguerite.phone.MainActivity
import app.marguerite.phone.Message
import app.marguerite.phone.PrivateStore
import app.marguerite.phone.chatFailureView
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey

/**
 * 会话页重做的**真实几何**验收（Robolectric + Compose 语义树）。
 *
 * 钉住：窄屏无横向溢出、长文本换行、输入区不被底栏遮挡、操作行按需出现、键盘可见时底栏收起、
 * 以及「排版重做没有改动诚实口径」（四态失败文案 + 来源行仍在）。
 *
 * 边界：这是软件渲染下的语义布局证据，**不是**真机验收——不覆盖物理屏幕裁切、真实 IME 动画、
 * 手势惯性与 GPU 渲染。
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class ChatConversationLayoutComposeTest {
    private class JceKeyBridge : KeyBridge {
        private val keys = linkedMapOf<String, SecretKey>()
        override fun getOrCreate(alias: String): SecretKey = keys.getOrPut(alias) {
            KeyGenerator.getInstance("AES").apply { init(256) }.generateKey()
        }
        override fun delete(alias: String) { keys.remove(alias) }
    }

    @get:Rule
    val compose = createAndroidComposeRule<MainActivity>()

    private var composeView: ComposeView? = null

    private data class Viewport(val widthDp: Int, val heightDp: Int)

    private fun appModel(name: String): AppModel {
        val context = RuntimeEnvironment.getApplication()
        val prefs = context.getSharedPreferences("chat-layout-$name-${System.nanoTime()}", Context.MODE_PRIVATE)
        prefs.edit().clear()
            .putBoolean("onboarded", true)
            .putString("theme", "light")
            .putString("userName", "验收用户")
            .putString("assistantName", "玛格丽特")
            .commit()
        return AppModel(prefs, PrivateStore(context, JceKeyBridge()))
    }

    private fun seed(model: AppModel, messages: List<Message>) {
        val session = model.newSession("排版验收会话")
        messages.forEach { model.appendMessage(session.id, it) }
    }

    private fun setAppContent(model: AppModel, viewport: Viewport) {
        val activity = compose.activity
        activity.runOnUiThread {
            val view = ComposeView(activity)
            composeView = view
            activity.setContentView(view)
            view.setContent {
                val baseDensity = LocalDensity.current
                CompositionLocalProvider(LocalDensity provides Density(baseDensity.density, 1f)) {
                    Box(Modifier.size(viewport.widthDp.dp, viewport.heightDp.dp).testTag(VIEWPORT_TAG)) {
                        MargueriteApp(model)
                    }
                }
            }
        }
        compose.waitForIdle()
    }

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

    private fun openChat() {
        compose.onNodeWithContentDescription("会话").performClick()
        compose.waitForIdle()
    }

    private fun viewportBounds() = compose.onNodeWithTag(VIEWPORT_TAG).fetchSemanticsNode().boundsInWindow

    private fun assertHorizontallyInside(node: SemanticsNodeInteraction, label: String) {
        val root = viewportBounds()
        val bounds = node.fetchSemanticsNode().boundsInWindow
        val tolerance = 1.5f
        assertTrue(
            "$label 在视口内横向溢出：node=$bounds viewport=$root",
            bounds.width > 0f && bounds.left >= root.left - tolerance && bounds.right <= root.right + tolerance,
        )
    }

    private fun assertFullyInside(node: SemanticsNodeInteraction, label: String) {
        val root = viewportBounds()
        val bounds = node.fetchSemanticsNode().boundsInWindow
        val tolerance = 1.5f
        assertTrue(
            "$label 没有完整位于视口内：node=$bounds viewport=$root",
            bounds.width > 0f && bounds.height > 0f &&
                bounds.left >= root.left - tolerance && bounds.top >= root.top - tolerance &&
                bounds.right <= root.right + tolerance && bounds.bottom <= root.bottom + tolerance,
        )
    }

    private fun dispatchIme(visible: Boolean, heightPx: Int) {
        val view = composeView ?: error("尚未渲染任何 ComposeView")
        val insets = WindowInsetsCompat.Builder()
            .setVisible(WindowInsetsCompat.Type.ime(), visible)
            .setInsets(WindowInsetsCompat.Type.ime(), Insets.of(0, 0, 0, if (visible) heightPx else 0))
            .build()
        compose.runOnUiThread { ViewCompat.dispatchApplyWindowInsets(view, insets) }
        compose.waitForIdle()
    }

    private companion object {
        const val VIEWPORT_TAG = "chat-layout-viewport"
        const val LONG_REPLY = "排版重做的长回复：消息区必须可滚动且不被输入区遮挡。" +
            "这段文字刻意写得很长，用来证明窄屏下正文按可用宽度换行，而不是横向溢出到屏幕之外。" +
            "会话页的层级是外壳、顶栏、消息区、结果卡片、来源行、输入区与快捷动作，各层不再互相挤压。"
        const val SHORT_REPLY = "好"
    }

    @Test fun narrowViewportKeepsLongReplyAndComposerInsideViewport() {
        val model = appModel("narrow")
        seed(
            model,
            listOf(
                Message("user", "帮我把会话页排版重做一遍", 1_700_000_000_000L),
                Message("assistant", LONG_REPLY, 1_700_000_000_001L, sourceKey = "local_rule"),
            ),
        )
        setAppContent(model, Viewport(320, 640))
        openChat()

        assertHorizontallyInside(compose.onNodeWithText(LONG_REPLY), "长回复正文")
        assertHorizontallyInside(compose.onNodeWithText("帮我把会话页排版重做一遍"), "用户气泡正文")
        assertFullyInside(compose.onNode(hasSetTextAction()), "输入区")
    }

    @Test fun longReplyWrapsWithinReadingTrack() {
        val model = appModel("wrap")
        seed(
            model,
            listOf(
                Message("assistant", SHORT_REPLY, 1_700_000_000_000L, sourceKey = "local_rule"),
                Message("assistant", LONG_REPLY, 1_700_000_000_001L, sourceKey = "local_rule"),
            ),
        )
        setAppContent(model, Viewport(320, 640))
        openChat()

        val shortHeight = compose.onNodeWithText(SHORT_REPLY).fetchSemanticsNode().boundsInWindow.height
        val longNode = compose.onNodeWithText(LONG_REPLY)
        val longBounds = longNode.fetchSemanticsNode().boundsInWindow
        assertTrue(
            "长回复必须换行而不是压成一行：short=$shortHeight long=${longBounds.height}",
            longBounds.height > shortHeight * 2f,
        )
        assertHorizontallyInside(longNode, "长回复正文")
    }

    @Test fun operationRowAppearsOnlyOnLatestMessage() {
        val model = appModel("on-demand")
        seed(
            model,
            listOf(
                Message("user", "第一条用户消息", 1_700_000_000_000L),
                Message("assistant", "第一条助理回复", 1_700_000_000_001L, sourceKey = "local_rule"),
                Message("user", "第二条用户消息", 1_700_000_000_002L),
            ),
        )
        setAppContent(model, Viewport(390, 844))
        openChat()

        // 三条消息都在视口内且都未展开：只有最新一条带操作行，历史消息不占位。
        compose.onNodeWithText("第一条助理回复").assertExists()
        compose.onNodeWithText("第二条用户消息").assertExists()
        compose.onAllNodesWithText("复制").assertCountEquals(1)
        compose.onAllNodesWithText("删会话").assertCountEquals(1)
        compose.onAllNodesWithText("重发").assertCountEquals(1)
    }

    @Test fun selectedHistoryMessageExpandsToCopyResendAndDelete() {
        // 直接渲染一条历史用户消息：未展开不占位；点选 / 长按后复制 / 重发 / 删会话三项都出现；再点收起。
        var selected by mutableStateOf(false)
        render {
            Column {
                MessageBubble(
                    Message("user", "历史用户消息", 1_700_000_000_000L),
                    availableWidthDp = 320,
                    actions = chatMessageActions(
                        role = "user",
                        isLastMessage = false,
                        turnRunning = false,
                        hasText = true,
                        selected = selected,
                    ),
                    onToggleSelect = { selected = !selected },
                    onCopy = {},
                    onDelete = {},
                )
            }
        }
        compose.onAllNodesWithText("复制").assertCountEquals(0)
        compose.onAllNodesWithText("重发").assertCountEquals(0)
        compose.onAllNodesWithText("删会话").assertCountEquals(0)

        // 点选展开：三项能力一项不少。
        compose.onNodeWithText("历史用户消息").performClick()
        compose.waitForIdle()
        compose.onAllNodesWithText("复制").assertCountEquals(1)
        compose.onAllNodesWithText("重发").assertCountEquals(1)
        compose.onAllNodesWithText("删会话").assertCountEquals(1)

        // 再点收起：回到不占位。
        compose.onNodeWithText("历史用户消息").performClick()
        compose.waitForIdle()
        compose.onAllNodesWithText("复制").assertCountEquals(0)
        compose.onAllNodesWithText("重发").assertCountEquals(0)
        compose.onAllNodesWithText("删会话").assertCountEquals(0)
    }

    @Test fun chatListHistoryMessageBecomesOperableOnTap() {
        val model = appModel("expand-list")
        seed(
            model,
            listOf(
                Message("user", "第一条用户消息", 1_700_000_000_000L),
                Message("assistant", "第一条助理回复", 1_700_000_000_001L, sourceKey = "local_rule"),
                Message("user", "第二条用户消息", 1_700_000_000_002L),
            ),
        )
        setAppContent(model, Viewport(390, 844))
        openChat()

        compose.onAllNodesWithText("复制").assertCountEquals(1)
        compose.onAllNodesWithText("删会话").assertCountEquals(1)

        // 点选真实列表里的一条历史消息 → 该条的操作行出现（复制 / 删会话各多一行）。
        compose.onNodeWithText("第一条助理回复").performClick()
        compose.waitForIdle()
        compose.onAllNodesWithText("复制").assertCountEquals(2)
        compose.onAllNodesWithText("删会话").assertCountEquals(2)
        compose.onAllNodesWithText("重发").assertCountEquals(1)
    }

    @Test fun expandedHistoryMessageShowsNoBlindResendWhenFailureCardOwnsRetry() {
        render {
            Column {
                MessageBubble(
                    Message("user", "历史用户消息", 1_700_000_000_000L),
                    availableWidthDp = 320,
                    actions = chatMessageActions(
                        role = "user",
                        isLastMessage = false,
                        turnRunning = false,
                        hasText = true,
                        failureCardPending = true,
                        selected = true,
                    ),
                    onCopy = {},
                    onDelete = {},
                )
            }
        }
        // 展开后复制 / 删会话都在，但失败卡在场时不得出现盲目重发（accepted 语义）。
        compose.onAllNodesWithText("复制").assertCountEquals(1)
        compose.onAllNodesWithText("删会话").assertCountEquals(1)
        compose.onAllNodesWithText("重发").assertCountEquals(0)
        compose.onNodeWithText("历史用户消息").assertExists()
    }

    @Test fun composerSitsAboveFloatingDockAndIsNeverOccluded() {
        val model = appModel("dock")
        seed(model, listOf(Message("assistant", LONG_REPLY, 1_700_000_000_000L, sourceKey = "local_rule")))
        setAppContent(model, Viewport(360, 640))
        openChat()

        val composer = compose.onNode(hasSetTextAction()).fetchSemanticsNode().boundsInWindow
        val dock = compose.onNodeWithContentDescription("会话").fetchSemanticsNode().boundsInWindow
        assertTrue(
            "输入区被悬浮底栏遮挡：composer=$composer dock=$dock",
            composer.bottom <= dock.top + 1.5f,
        )
        assertFullyInside(compose.onNode(hasSetTextAction()), "输入区")
    }

    @Test fun keyboardVisibleCollapsesFloatingDock() {
        val model = appModel("ime")
        seed(model, listOf(Message("assistant", SHORT_REPLY, 1_700_000_000_000L, sourceKey = "local_rule")))
        setAppContent(model, Viewport(360, 640))
        openChat()

        // 键盘未弹出：五个页签的底栏在场。
        listOf("Today", "会话", "任务", "记忆", "Mallow").forEach { label ->
            compose.onNodeWithContentDescription(label).assertExists()
        }

        dispatchIme(visible = true, heightPx = 260)

        // 键盘弹出：底栏收起（否则输入区会被底栏顶起，与键盘之间留一段空隙）。
        listOf("Today", "会话", "任务", "记忆", "Mallow").forEach { label ->
            compose.onAllNodesWithContentDescription(label).assertCountEquals(0)
        }
        assertFullyInside(compose.onNode(hasSetTextAction()), "键盘弹出后的输入区")
    }

    @Test fun keyboardVisibleKeepsComposerAndSendButtonFullyVisible() {
        val model = appModel("ime-send")
        seed(model, listOf(Message("assistant", SHORT_REPLY, 1_700_000_000_000L, sourceKey = "local_rule")))
        setAppContent(model, Viewport(360, 640))
        openChat()

        dispatchIme(visible = true, heightPx = 260)

        // 软键盘弹出后：输入区与发送按钮都必须完整留在视口内（不被键盘或底栏遮挡）。
        assertFullyInside(compose.onNode(hasSetTextAction()), "键盘弹出后的输入区")
        assertFullyInside(compose.onNodeWithContentDescription("发送"), "键盘弹出后的发送按钮")
    }

    @Test fun failureFourStatesAndSourceLineStillRender() {
        val states = listOf(
            chatFailureView("SCOPE_MISSING", "raw", accepted = false, lastSuccessAtMs = 0L),
            chatFailureView("DEVICE_METHOD_NOT_ALLOWED", "raw", accepted = false, lastSuccessAtMs = 0L),
            chatFailureView("UNAUTHORIZED", "raw", accepted = false, lastSuccessAtMs = 0L),
            chatFailureView("UNREACHABLE", "raw", accepted = false, lastSuccessAtMs = 1_700_000_000_000L),
        )
        states.forEach { view ->
            render {
                Column {
                    FailedTurnBubble(detail = view.body, view = view, onRetry = {}, onCancel = {}, onAction = {})
                }
            }
            compose.onNodeWithText(view.title).assertExists()
            compose.onNodeWithText(view.body).assertExists()
            compose.onNodeWithText("重试本轮").assertExists()
            compose.onNodeWithText("关闭").assertExists()
        }

        // accepted 语义：桌面已接受本轮时不得盲目重试，按钮必须写「核对后重发」。
        val accepted = chatFailureView("RESULT_UNCONFIRMED", "桌面已接受本轮", accepted = true, lastSuccessAtMs = 0L)
        render {
            Column {
                FailedTurnBubble(detail = accepted.body, view = accepted, onRetry = {}, onCancel = {}, onAction = {})
            }
        }
        compose.onNodeWithText("核对后重发").assertExists()

        // 来源行诚实标注仍在（本机规则 / 历史消息来源未记录）。
        render {
            Column {
                MessageBubble(
                    Message("assistant", SHORT_REPLY, 1_700_000_000_000L, sourceKey = "local_rule"),
                    availableWidthDp = 320,
                    actions = chatMessageActions("assistant", isLastMessage = true, turnRunning = false, hasText = true),
                    sourceLabel = app.marguerite.phone.messageSource(
                        Message("assistant", SHORT_REPLY, 1_700_000_000_000L, sourceKey = "local_rule"),
                    )?.label(),
                    onCopy = {},
                    onDelete = {},
                )
            }
        }
        compose.onNodeWithText("本机规则").assertExists()
        compose.onNodeWithText("助理").assertExists()
    }

    @Test fun messageBubbleWithoutActionsRendersNoOperationRow() {
        render {
            Column {
                MessageBubble(
                    Message("assistant", SHORT_REPLY, 1_700_000_000_000L, sourceKey = "local_rule"),
                    availableWidthDp = 320,
                    actions = chatMessageActions("assistant", isLastMessage = false, turnRunning = false, hasText = true),
                    sourceLabel = "本机规则",
                    onCopy = {},
                    onDelete = {},
                )
            }
        }
        compose.onAllNodesWithText("复制").assertCountEquals(0)
        compose.onAllNodesWithText("删会话").assertCountEquals(0)
        compose.onAllNodesWithText("重发").assertCountEquals(0)
        // 正文仍在（历史消息只是不占操作行，不是被吞掉）。
        compose.onNodeWithText(SHORT_REPLY).assertExists()
        assertEquals(1, compose.onAllNodesWithText("本机规则").fetchSemanticsNodes().size)
    }
}
