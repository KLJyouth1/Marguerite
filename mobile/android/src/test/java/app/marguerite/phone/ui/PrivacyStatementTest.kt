package app.marguerite.phone.ui

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

/**
 * 隐私说明的诚实性用例。
 *
 * 三条判据：
 *  1. 文案自检 [PrivacyStatement.violations] 为空 —— 不得出现与 relay 上传事实矛盾的绝对断言，
 *     「不上传」必须带范围限定，必需披露（relay 端点、上传、已安装应用枚举、未核实）不能缺；
 *  2. 清单里声明的每一个 uses-permission 都必须在说明里出现 —— 不许漏项；
 *  3. 对话上传的事实与真实代码一致 —— 端点必须真的在 ModelTurnRouter 里。
 */
class PrivacyStatementTest {
    private val repoRoot = File("../../").canonicalFile
    private val manifest = File(repoRoot, "mobile/android/src/main/AndroidManifest.xml").readText()
    private val turnRouter = File(
        repoRoot, "mobile/android/src/main/java/app/marguerite/phone/ModelTurnRouter.kt",
    ).readText()

    private fun declaredPermissions(): List<String> =
        Regex("""<uses-permission\s+android:name="([^"]+)"""")
            .findAll(manifest).map { it.groupValues[1].substringAfterLast('.') }.toList()

    private fun factBody(id: String): String {
        val fact = PrivacyStatement.FACTS.firstOrNull { it.id == id }
        assertTrue("隐私说明必须保留事实 $id", fact != null)
        return fact!!.body
    }

    @Test fun statementHasNoAbsoluteClaimContradictingRelayUpload() {
        assertEquals("隐私说明自检必须为空：${PrivacyStatement.violations()}", emptyList<String>(), PrivacyStatement.violations())
        val text = PrivacyStatement.text()
        assertTrue("必须写明 relay 端点", text.contains("/api/v1/relay/chat/completions"))
        assertTrue("必须写明对话内容会上传", text.contains("上传"))
        assertTrue("必须写明应用列表被枚举", text.contains("QUERY_ALL_PACKAGES") && text.contains("枚举"))
        assertTrue("未核实的部分必须如实标注", text.contains("未核实"))
    }

    @Test fun everyDeclaredPermissionAppearsInTheStatement() {
        val text = PrivacyStatement.text()
        val declared = declaredPermissions()
        assertTrue("清单应至少声明 20 项权限，实际 ${declared.size}", declared.size >= 20)
        declared.forEach { name ->
            assertTrue("隐私说明漏了清单声明的权限 $name", text.contains(name))
        }
    }

    @Test fun relayUploadFactMatchesTheRealCallSite() {
        assertTrue(
            "对话上传端点必须真的存在于 ModelTurnRouter",
            turnRouter.contains("\"/api/v1/relay/chat/completions\""),
        )
        assertTrue(
            "请求体必须包含 messages（对话内容）",
            turnRouter.contains(".put(\"messages\"") || turnRouter.contains("put(\"messages\""),
        )
    }

    @Test fun bannedAbsoluteClaimWouldBeCaught() {
        // 变异对照：把文案改成绝对断言时，同一套自检必须判红。
        val mutated = PrivacyStatement.FACTS.map { fact ->
            if (fact.id == "chat_upload") fact.copy(body = "本应用不上传任何数据，所有数据都只保存在本机。")
            else fact
        }
        val violations = PrivacyStatement.violations(mutated)
        assertTrue("绝对断言必须被判红：$violations", violations.any { it.contains("绝对断言") })
        assertTrue("缺少 relay 披露必须被判红", violations.any { it.contains("缺少必需披露") })
        assertEquals("真实文案自检必须为空", emptyList<String>(), PrivacyStatement.violations())
    }

    @Test fun statementDisclosesAttachmentBoundaryAndVoicePermission() {
        val text = PrivacyStatement.text()
        assertTrue("必须写明附件本体不上传字节", text.contains("附件不上传字节"))
        assertTrue("必须写明随消息发出去的只有一行附件说明", text.contains("只有一行附件说明"))
        assertTrue("必须写明语音识别由系统识别服务完成", text.contains("SpeechRecognizer") && text.contains("语音识别服务"))
        assertTrue("必须写明 RECORD_AUDIO 只在点麦克风时申请", text.contains("RECORD_AUDIO"))
        assertTrue("清单必须真的声明了 RECORD_AUDIO", manifest.contains("android.permission.RECORD_AUDIO"))
        assertEquals("真实文案自检必须为空", emptyList<String>(), PrivacyStatement.violations())
    }

    @Test fun declaredPermissionIsNeverClaimedUndeclared() {
        val text = PrivacyStatement.text()
        val declared = declaredPermissions()
        assertTrue("清单应声明 RECORD_AUDIO", declared.contains("RECORD_AUDIO"))
        declared.forEach { name ->
            assertFalse("说明不得把清单已声明的权限写成未声明：$name", text.contains("没有 $name"))
        }
    }

    @Test fun droppingAttachmentOrVoiceDisclosureWouldBeCaught() {
        // 变异对照：把新增的两条事实整条删掉时，同一套自检必须判红。
        val withoutAttachment = PrivacyStatement.FACTS.filterNot { it.id == "chat_attachment" }
        val attachmentViolations = PrivacyStatement.violations(withoutAttachment)
        assertTrue(
            "漏写附件事实必须被判红：$attachmentViolations",
            attachmentViolations.any { it.contains("缺少必需披露") },
        )
        val withoutVoice = PrivacyStatement.FACTS.filterNot { it.id == "voice_input" }
        val voiceViolations = PrivacyStatement.violations(withoutVoice)
        assertTrue(
            "漏写语音事实必须被判红：$voiceViolations",
            voiceViolations.any { it.contains("缺少必需披露") },
        )
        assertEquals("真实文案自检必须为空", emptyList<String>(), PrivacyStatement.violations())
    }

    @Test fun keyDisclosureSentencesArePinnedSentenceBySentence() {
        // 逐句钉住三处关键披露：整条事实删掉时既有用例已能判红，
        // 但**只删其中一句**（不删整条事实）此前判不出来 —— 这里按事实逐句断言，窄变异必须判红。
        val chatUpload = factBody("chat_upload")
        val attachment = factBody("chat_attachment")
        val voice = factBody("voice_input")

        // ① 对话内容会经官网 relay 上传
        assertTrue(
            "chat_upload 必须写明本轮输入与会话历史 POST 到官网 relay 端点",
            chatUpload.contains("POST 到官网 /api/v1/relay/chat/completions"),
        )
        assertTrue(
            "chat_upload 必须写明请求体里的 messages 就是对话内容、会上传到服务端",
            chatUpload.contains("请求体里的 messages 就是这些对话内容，会上传到服务端"),
        )
        assertTrue(
            "chat_attachment 必须写明随附件发出去的那行说明也会 POST 到官网 relay",
            attachment.contains("这段文字和你的输入一样会 POST 到官网 relay"),
        )
        assertTrue(
            "chat_attachment 必须写明那行说明发往自定义端点或经 /ws 发到桌面网关",
            attachment.contains("发往自定义端点或经 /ws 发到桌面网关"),
        )

        // ② 附件本体不上传字节，随消息只发一行说明
        assertTrue(
            "chat_attachment 必须写明附件本体只以本机 content:// URI 存在这台手机上",
            attachment.contains("附件本体（图片与文件字节）只以本机 content:// URI 存在这台手机上"),
        )
        assertTrue(
            "chat_attachment 必须写明附件不上传字节",
            attachment.contains("附件不上传字节"),
        )
        assertTrue(
            "chat_attachment 必须写明随对话发出去的只有一行附件说明",
            attachment.contains("随对话一起发出去的只有一行附件说明"),
        )
        assertTrue(
            "chat_attachment 必须写明这一行不含 URI、文件名与字节",
            attachment.contains("不含 URI、文件名与字节"),
        )

        // ③ 语音识别由系统服务完成
        assertTrue(
            "voice_input 必须写明识别由系统的 SpeechRecognizer 交给本机的语音识别服务完成",
            voice.contains("识别由系统的 SpeechRecognizer 交给本机的语音识别服务完成"),
        )
        assertTrue(
            "voice_input 必须写明 APP 自身不保存音频",
            voice.contains("APP 自身不保存音频"),
        )
        assertTrue(
            "voice_input 必须写明转写出的文字直接写进输入框",
            voice.contains("转写出的文字直接写进输入框"),
        )

        assertEquals("真实文案自检必须为空", emptyList<String>(), PrivacyStatement.violations())
    }
}
