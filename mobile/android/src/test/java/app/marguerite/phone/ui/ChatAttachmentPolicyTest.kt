package app.marguerite.phone.ui

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

/**
 * 会话输入区附件的纯规则契约（不依赖 Compose / Android）。
 *
 * 钉住：增删 / 去重 / 上限；以及**随消息发出去的那一行说明里绝不能出现 URI、文件名或任何字节**——
 * 这是「附件本体不上传」这条隐私事实的机械判据。
 */
class ChatAttachmentPolicyTest {
    private fun image(uri: String, name: String = "小票.jpg") =
        ChatAttachment(uri, name, "image/jpeg", ChatAttachmentSource.GALLERY)

    private fun file(uri: String, name: String = "工资单.pdf") =
        ChatAttachment(uri, name, "application/pdf", ChatAttachmentSource.FILE)

    @Test fun addKeepsEveryAttachmentDeduplicatesByUriAndRespectsTheCap() {
        var list = emptyList<ChatAttachment>()
        list = ChatAttachmentPolicy.add(list, image("content://a"))
        list = ChatAttachmentPolicy.add(list, file("content://b"))
        assertEquals(2, list.size)

        list = ChatAttachmentPolicy.add(list, image("content://a", "重复.jpg"))
        assertEquals("同一个 URI 不得重复进列表", 2, list.size)
        assertEquals("小票.jpg", list.first().name)

        repeat(ChatAttachmentPolicy.MAX + 2) { list = ChatAttachmentPolicy.add(list, file("content://extra-$it")) }
        assertEquals("一次最多带 ${ChatAttachmentPolicy.MAX} 个附件", ChatAttachmentPolicy.MAX, list.size)
    }

    @Test fun removeDropsOnlyTheGivenUri() {
        val list = listOf(image("content://a"), file("content://b"), image("content://c"))
        val next = ChatAttachmentPolicy.remove(list, "content://b")
        assertEquals(listOf("content://a", "content://c"), next.map { it.uri })
        assertEquals("移除不得动其它附件", list.size, ChatAttachmentPolicy.remove(list, "content://不存在").size)
    }

    @Test fun outgoingNoteCarriesCountsAndTypesButNeverUriNameOrBytes() {
        val list = listOf(
            image("content://media/external/images/media/42", "星巴克小票.jpg"),
            file("content://com.example.documents/document/7", "工资单.pdf"),
        )
        val note = ChatAttachmentPolicy.outgoingNote(list)
        assertTrue("说明必须写明数量与类型：$note", note.contains("1 张图片") && note.contains("1 个文件"))
        assertFalse("说明里不得出现 URI：$note", note.contains("content://"))
        assertFalse("说明里不得出现文件名：$note", note.contains("星巴克小票") || note.contains("工资单"))
        assertTrue("说明必须如实写明附件本体没有随消息上传：$note", note.contains("没有随消息上传"))
    }

    @Test fun composeKeepsTheDraftAndAppendsTheNoteOnlyWhenAttachmentsExist() {
        assertEquals("你好", ChatAttachmentPolicy.compose("  你好  ", emptyList()))
        assertEquals("", ChatAttachmentPolicy.compose("   ", emptyList()))

        val one = listOf(image("content://a"))
        assertEquals(ChatAttachmentPolicy.outgoingNote(one), ChatAttachmentPolicy.compose("   ", one))

        val both = ChatAttachmentPolicy.compose("看看这张", one)
        assertTrue("草稿必须保留在前面：$both", both.startsWith("看看这张\n"))
        assertTrue("说明必须接在草稿后面：$both", both.endsWith(ChatAttachmentPolicy.outgoingNote(one)))
    }

    @Test fun attachmentAndVoiceHelpersReferenceNoNetworkType() {
        val root = File("../../").canonicalFile
        listOf(
            "mobile/android/src/main/java/app/marguerite/phone/ui/ChatAttachments.kt",
            "mobile/android/src/main/java/app/marguerite/phone/ui/ChatVoiceInput.kt",
        ).forEach { relative ->
            val text = File(root, relative).readText()
            listOf("java.net", "Http.call", "authorizedHttp", "HttpURLConnection", "URL(", "OkHttp", "openConnection").forEach { banned ->
                assertFalse("$relative 不得引用网络类型 $banned", text.contains(banned))
            }
        }
    }
}
