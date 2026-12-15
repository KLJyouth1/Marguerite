package app.marguerite.phone.ui

import android.content.ActivityNotFoundException
import android.content.Context
import android.content.ContextWrapper
import android.content.Intent
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.platform.ComposeView
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performSemanticsAction
import app.marguerite.phone.AppModel
import app.marguerite.phone.Evidence
import app.marguerite.phone.KeyBridge
import app.marguerite.phone.MainActivity
import app.marguerite.phone.PrivateStore
import app.marguerite.phone.Trust
import app.marguerite.phone.data.ReceiptBuilder
import app.marguerite.phone.data.ReceiptStores
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withContext
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey

/**
 * 外跳失败反馈（Task 3.9）。
 *
 * 证据页「打开原文」原来是空 catch（静默失败），存单页「查看原图」把失败写进面板背后的页面 note
 * （用户根本看不见）。两处都必须按真实结果分支：
 *  1. 打不开时把失败与可执行的下一步说给用户看，绝不静默，也绝不在失败时提示成功；
 *  2. 打得开时外跳能力与目标一个都不能少（ACTION_VIEW + 原目标 + 原类型）。
 * 把任何一处改回「空 catch / 没有失败分支」，这里的用例会判红。
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class ExternalJumpFailureTest {
    private class JceKeyBridge : KeyBridge {
        private val keys = linkedMapOf<String, SecretKey>()
        override fun getOrCreate(alias: String): SecretKey = keys.getOrPut(alias) {
            KeyGenerator.getInstance("AES").apply { init(256) }.generateKey()
        }
        override fun delete(alias: String) { keys.remove(alias) }
    }

    /** 外跳能不能成功由夹具说了算：fail=true 时与「本机没有能接这个 Intent 的应用」同构。 */
    private class ToggleContext(base: Context) : ContextWrapper(base) {
        @Volatile var fail = false
        val started = java.util.Collections.synchronizedList(mutableListOf<Intent>())
        override fun startActivity(intent: Intent) {
            if (fail) throw ActivityNotFoundException("本机没有能接这个 Intent 的应用")
            started += intent
            super.startActivity(intent)
        }
    }

    @get:Rule
    val compose = createAndroidComposeRule<MainActivity>()

    private val evidenceUrl = "https://example.test/paper-1"

    private fun newModel(): AppModel {
        val activity = compose.activity
        val prefs = activity.getSharedPreferences("external-jump-${System.nanoTime()}", Context.MODE_PRIVATE)
        return AppModel(prefs, PrivateStore(activity, JceKeyBridge()))
    }

    private fun render(context: Context, content: @Composable () -> Unit) {
        val activity = compose.activity
        activity.runOnUiThread {
            val view = ComposeView(activity)
            activity.setContentView(view)
            view.setContent {
                MargueriteTheme(theme = "light") {
                    CompositionLocalProvider(LocalContext provides context) { content() }
                }
            }
        }
        compose.waitForIdle()
    }

    private fun evidence() = Evidence("e1", "来源标题", evidenceUrl, "论文", Trust.CHECK, "", 1L)

    @Test fun evidenceOpenOriginalStatesTheFailureAndTheManualUrlInsteadOfSilentlyDoingNothing() {
        val model = newModel()
        val toggle = ToggleContext(compose.activity)
        render(toggle) { EvidenceEditorSheet(model, evidence()) {} }

        // 成功路径：外跳能力与目标一个都不能少。
        compose.onNodeWithText("打开原文").performSemanticsAction(SemanticsActions.OnClick)
        compose.waitForIdle()
        compose.runOnIdle {
            val intent = toggle.started.lastOrNull()
            assertEquals("外跳能力不得被删掉", Intent.ACTION_VIEW, intent?.action)
            assertEquals("外跳目标不得漂移", evidenceUrl, intent?.dataString)
        }
        compose.onNodeWithText("无法打开原文", substring = true).assertDoesNotExist()

        // 失败路径：必须说出失败并给出可执行的下一步，且不得真的发出外跳。
        toggle.fail = true
        compose.onNodeWithText("打开原文").performSemanticsAction(SemanticsActions.OnClick)
        compose.waitForIdle()
        compose.onNodeWithText("无法打开原文；请手动访问 $evidenceUrl").assertExists()
        compose.runOnIdle {
            assertEquals("打不开时不得真的发出外跳", 1, toggle.started.size)
        }
    }

    @Test fun receiptAttachmentJumpStatesTheFailureInTheSheetInsteadOfWritingToTheHiddenNote() {
        val activity = compose.activity
        val title = "外跳失败夹具${System.nanoTime()}"
        val attachment = "content://media/external/images/media/${System.nanoTime()}"
        val raw = "$title\n单号：JUMP-1\n2026/12/14 10:15\n合计：¥1.00"
        val built = ReceiptBuilder.build(
            id = "jump-${System.nanoTime()}",
            createdAt = 1_700_000_000_000L,
            seq = 1,
            sourceApp = "系统截图",
            device = "Pixel 7 · Android 14",
            rawText = raw,
            ocrLines = raw.lines(),
            ocrConfidence = 0.9f,
            attachmentUri = attachment,
            tags = listOf("截图"),
            operator = "本机用户",
        )
        runBlocking {
            withContext(Dispatchers.IO) { ReceiptStores.shared(activity).save(built.first, built.second) }
        }

        val toggle = ToggleContext(activity)
        render(toggle) { ReceiptsScreen(Navigator()) }
        compose.waitUntil(timeoutMillis = 10_000) {
            runCatching { compose.onNodeWithText(title).assertExists() }.isSuccess
        }
        compose.onNodeWithText(title).performSemanticsAction(SemanticsActions.OnClick)
        compose.waitUntil(timeoutMillis = 10_000) {
            runCatching { compose.onNodeWithText("查看原图").assertExists() }.isSuccess
        }

        // 成功路径：ACTION_VIEW + 原附件 URI + 原类型，一个都不能少。
        compose.onNodeWithText("查看原图").performSemanticsAction(SemanticsActions.OnClick)
        compose.waitForIdle()
        compose.runOnIdle {
            val intent = toggle.started.lastOrNull()
            assertEquals("外跳能力不得被删掉", Intent.ACTION_VIEW, intent?.action)
            assertEquals("外跳目标不得漂移", attachment, intent?.dataString)
            assertEquals("外跳类型不得漂移", "image/*", intent?.type)
        }
        compose.onNodeWithText("本机没有能查看该图片的应用", substring = true).assertDoesNotExist()

        // 失败路径：必须在本面板里看得见，并给出可执行的下一步。
        toggle.fail = true
        compose.onNodeWithText("查看原图").performSemanticsAction(SemanticsActions.OnClick)
        compose.waitForIdle()
        compose.onNodeWithText("本机没有能查看该图片的应用；附件 URI 已保留，请手动访问 $attachment").assertExists()
        compose.runOnIdle {
            assertEquals("打不开时不得真的发出外跳", 1, toggle.started.size)
        }
    }
}
