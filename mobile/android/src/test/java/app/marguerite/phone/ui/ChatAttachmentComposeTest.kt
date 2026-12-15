package app.marguerite.phone.ui

import android.content.Context
import android.graphics.Bitmap
import android.net.Uri
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.ComposeView
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.dp
import app.marguerite.phone.AppModel
import app.marguerite.phone.KeyBridge
import app.marguerite.phone.MainActivity
import app.marguerite.phone.Message
import app.marguerite.phone.PrivateStore
import app.marguerite.phone.data.ReceiptFilter
import app.marguerite.phone.data.ReceiptStores
import app.marguerite.phone.ocr.OcrText
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import java.io.ByteArrayInputStream
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey

/**
 * 会话输入区附件的可见 / 可移除，以及「票据图片 → 既有 OCR / 存单链路 → 可回读存单」。
 *
 * 边界（如实标注）：
 *  - [ChatReceiptImport.import] 的 decode / recognize / attach 三个入口在这里被注入：
 *    ML Kit 的 bundled 模型与 Bitmap 解码无法在 JVM 上运行；Robolectric 的临时 dataDir 下
 *    FileProvider 找不到配置根（实测 "Failed to find configured root that contains …"），真实附件复制必失败。
 *    建单、落库、回读、去重仍是**真实**实现（真 Room + 真 FTS5）。
 *  - 附件条与输入区入口是 Compose 语义树上的证据，不是真机验收。
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class ChatAttachmentComposeTest {
    private class JceKeyBridge : KeyBridge {
        private val keys = linkedMapOf<String, SecretKey>()
        override fun getOrCreate(alias: String): SecretKey = keys.getOrPut(alias) {
            KeyGenerator.getInstance("AES").apply { init(256) }.generateKey()
        }
        override fun delete(alias: String) { keys.remove(alias) }
    }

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

    private fun appModel(name: String): AppModel {
        val context = RuntimeEnvironment.getApplication()
        val prefs = context.getSharedPreferences("chat-attachments-$name-${System.nanoTime()}", Context.MODE_PRIVATE)
        prefs.edit().clear()
            .putBoolean("onboarded", true)
            .putString("theme", "light")
            .putString("userName", "验收用户")
            .putString("assistantName", "玛格丽特")
            .commit()
        return AppModel(prefs, PrivateStore(context, JceKeyBridge()))
    }

    private fun setAppContent(model: AppModel) {
        val activity = compose.activity
        activity.runOnUiThread {
            val view = ComposeView(activity)
            activity.setContentView(view)
            view.setContent {
                val baseDensity = LocalDensity.current
                CompositionLocalProvider(LocalDensity provides Density(baseDensity.density, 1f)) {
                    Box(Modifier.size(390.dp, 844.dp)) { MargueriteApp(model) }
                }
            }
        }
        compose.waitForIdle()
    }

    private fun openChat() {
        compose.onNodeWithContentDescription("会话").performClick()
        compose.waitForIdle()
    }

    private val ticket = ChatAttachment("content://a", "小票.jpg", "image/jpeg", ChatAttachmentSource.GALLERY)
    private val payslip = ChatAttachment("content://b", "工资单.pdf", "application/pdf", ChatAttachmentSource.FILE)

    @Test fun stripShowsEveryAttachmentAndRemoveDropsTheRightOne() {
        var list by mutableStateOf(listOf(ticket, payslip))
        render {
            ChatAttachmentStrip(
                attachments = list,
                busyUri = null,
                note = "",
                onRemove = { uri -> list = ChatAttachmentPolicy.remove(list, uri) },
                onScan = {},
            )
        }

        compose.onNodeWithText("小票.jpg").assertExists()
        compose.onNodeWithText("工资单.pdf").assertExists()
        compose.onAllNodesWithText("移除").assertCountEquals(2)
        // 只有图片给「识别成存单」入口；文件没有这条能力就不画。
        compose.onAllNodesWithText("识别成存单").assertCountEquals(1)

        compose.onAllNodesWithText("移除")[0].performClick()
        compose.waitForIdle()

        compose.onAllNodesWithText("小票.jpg").assertCountEquals(0)
        compose.onNodeWithText("工资单.pdf").assertExists()
        compose.onAllNodesWithText("移除").assertCountEquals(1)
    }

    @Test fun tappingReceiptScanReportsTheImageAttachment() {
        var scanned: ChatAttachment? = null
        render {
            ChatAttachmentStrip(
                attachments = listOf(ticket),
                busyUri = null,
                note = "",
                onRemove = {},
                onScan = { scanned = it },
            )
        }

        compose.onNodeWithText("识别成存单").performClick()
        compose.waitForIdle()

        assertEquals("content://a", scanned?.uri)
        assertEquals("小票.jpg", scanned?.name)
    }

    @Test fun receiptImageGoesThroughOcrIntoAReadableReceipt() = runBlocking {
        val context = RuntimeEnvironment.getApplication()
        val store = ReceiptStores.inMemory(context)
        try {
            val uri = Uri.parse("content://app.marguerite.phone.test/ticket.jpg")
            shadowOf(context.contentResolver).registerInputStreamSupplier(uri) {
                ByteArrayInputStream("fake-ticket-bytes".toByteArray(Charsets.UTF_8))
            }
            val ocr = OcrText(
                "星巴克咖啡（望京店）\n单号：SB-20261204-0087\n2026/12/04 10:15\n合计：¥38.00",
                listOf("星巴克咖啡（望京店）", "单号：SB-20261204-0087", "2026/12/04 10:15", "合计：¥38.00"),
                0.9f,
            )
            val decode: (Context, Uri) -> Bitmap? = { _, _ -> Bitmap.createBitmap(8, 8, Bitmap.Config.ARGB_8888) }
            // 真机上附件复制走 ReceiptFiles.copyOriginal；Robolectric 的临时 dataDir 下 FileProvider 找不到配置根
            // （实测 IllegalArgumentException: Failed to find configured root that contains …），
            // 所以这里注入一个本机 content:// URI，其余（建单 / 落库 / 回读 / 去重）都是真实实现。
            val attach: (Context, Uri, String) -> String? = { _, _, id ->
                "content://app.marguerite.phone.files/receipts/source-$id.jpg"
            }

            val result = ChatReceiptImport.import(
                context, uri, sourceUri = uri.toString(), store = store,
                decode = decode, recognize = { ocr }, attach = attach,
            )
            assertTrue("票据图片必须生成存单：$result", result is ChatReceiptImport.Result.Saved)
            val saved = result as ChatReceiptImport.Result.Saved
            assertTrue("存单编号必须真实分配：${saved.serial}", saved.serial.startsWith("R-"))

            val readBack = store.bySourceUri(uri.toString())
            assertNotNull("存单必须能按来源 URI 回读", readBack)
            assertEquals(saved.serial, readBack!!.serial)
            assertEquals("星巴克咖啡（望京店）", readBack.title)
            assertEquals("¥38.00", readBack.total)
            assertTrue("附件只存本机 URI：${readBack.attachmentUri}", readBack.attachmentUri.startsWith("content://"))
            assertEquals(listOf(readBack.id), store.query(ReceiptFilter(text = "星巴克")).map { it.id })
            assertTrue("明细必须落库", store.linesOf(readBack.id).isNotEmpty())

            val again = ChatReceiptImport.import(
                context, uri, sourceUri = uri.toString(), store = store,
                decode = decode, recognize = { ocr }, attach = attach,
            )
            assertTrue("同一张图不得重复入库：$again", again is ChatReceiptImport.Result.Duplicate)
            assertEquals(1, store.all().size)
        } finally {
            store.close()
        }
    }

    @Test fun chatInputAreaOffersMicAndGalleryCameraFile() {
        val model = appModel("entries")
        val session = model.newSession("附件入口验收")
        model.appendMessage(session.id, Message("user", "已有消息", 1_700_000_000_000L))
        setAppContent(model)
        openChat()

        compose.onNodeWithContentDescription("语音输入").assertExists()
        compose.onNodeWithContentDescription("添加").performClick()
        compose.waitForIdle()

        compose.onNodeWithText("相册图片").assertExists()
        compose.onNodeWithText("拍照").assertExists()
        compose.onNodeWithText("选文件").assertExists()
    }
}
