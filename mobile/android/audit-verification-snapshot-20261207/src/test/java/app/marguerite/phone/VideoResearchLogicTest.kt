package app.marguerite.phone

import app.marguerite.phone.video.CaptureThrottle
import app.marguerite.phone.video.OcrFrameDeduplicator
import app.marguerite.phone.video.SceneChange
import app.marguerite.phone.video.SensitiveGuard
import app.marguerite.phone.video.VideoCaptureMode
import app.marguerite.phone.video.VideoNoteExtractor
import app.marguerite.phone.video.VideoReceipts
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** A3 纯逻辑单测：不依赖 Android 设备，也不等待真实时间；时钟全部显式注入。 */
class VideoResearchLogicTest {
    @Test fun throttle_firstFrameAllowedAndIntervalNeverBelowOneFps() {
        val throttle = CaptureThrottle()
        assertTrue(throttle.due(10_000))
        assertEquals(0L, throttle.remainingMs(10_000))
        throttle.markCaptured(10_000)
        assertFalse(throttle.due(10_999))
        assertEquals(1L, throttle.remainingMs(10_999))
        assertTrue(throttle.due(11_000))
        assertEquals(0L, throttle.remainingMs(11_000))
    }

    @Test fun throttle_rejectsFasterThanOneFpsConfiguration() {
        val error = runCatching { CaptureThrottle(999L) }.exceptionOrNull()
        assertNotNull(error)
        assertTrue(error is IllegalArgumentException)
    }

    @Test fun sceneChange_identicalAndTinyNoiseDoNotTriggerButLocalBlockDoes() {
        val width = SceneChange.GRID
        val height = SceneChange.GRID
        val flat = IntArray(width * height) { SceneChange.packGray(24) }
        val before = SceneChange.sampleLuma(flat, width, height)
        assertFalse(SceneChange.isChanged(before, before.copyOf()))

        val tiny = flat.copyOf()
        tiny[0] = SceneChange.packGray(120)
        val tinySample = SceneChange.sampleLuma(tiny, width, height)
        assertFalse("单格变化低于整屏阈值，不应触发 OCR", SceneChange.isChanged(before, tinySample))

        val block = flat.copyOf()
        for (y in 0 until 6) for (x in 0 until 6) block[y * width + x] = SceneChange.packGray(220)
        val blockSample = SceneChange.sampleLuma(block, width, height)
        val difference = SceneChange.compare(before, blockSample)
        assertTrue(difference.changedCellRatio >= 0.03f)
        assertTrue(SceneChange.isChanged(before, blockSample))
        assertTrue(SceneChange.isChanged(null, before))
    }

    @Test fun ocrDeduplicator_ignoresWhitespaceBlankAndEvictsOldEntries() {
        val dedup = OcrFrameDeduplicator(maxEntries = 2)
        assertTrue(dedup.isDuplicate("   "))
        assertFalse(dedup.isDuplicate("第一帧\n文字"))
        assertTrue(dedup.isDuplicate(" 第一帧文字 "))
        assertFalse(dedup.isDuplicate("第二帧"))
        assertFalse(dedup.isDuplicate("第三帧"))
        // 容量为 2：最早的「第一帧文字」已被淘汰，再次出现按新内容处理。
        assertFalse(dedup.isDuplicate("第一帧文字"))
        assertTrue(dedup.isDuplicate("第三帧"))
        dedup.forget("第三帧")
        assertFalse("保存失败撤回登记后，同文字应允许重试", dedup.isDuplicate("第三帧"))
    }

    @Test fun noteExtractor_onlyUsesRecognizedLinesAndClassifiesThem() {
        val ocr = """
            首页
            第一步：打开设置
            2026年12月4日
            建议先核对价格
            这是一个普通要点
            00:12
        """.trimIndent()
        val note = VideoNoteExtractor.extract(ocr)
        assertEquals(listOf("第一步：打开设置"), note.steps)
        assertEquals(listOf("2026年12月4日"), note.numbers)
        assertEquals(listOf("建议先核对价格"), note.actions)
        assertEquals(listOf("这是一个普通要点"), note.points)
        assertEquals("第一步：打开设置", note.title)
        assertFalse(note.points.contains("首页"))
        assertFalse(note.points.contains("00:12"))
        assertEquals(ocr, note.rawText)
    }

    @Test fun sensitiveGuard_blocksCategoriesWithoutEchoingSecrets() {
        val samples = mapOf(
            "密码/口令" to "请输入支付密码完成验证",
            "短信/动态验证码" to "验证码：123456，请勿告诉他人",
            "银行卡/支付账号" to "银行卡号 6222021234567890123",
            "身份证号" to "身份证号 11010519900307123X",
            "手机号" to "联系电话 13812345678",
            "卡片安全码" to "CVV 123",
        )
        samples.forEach { (category, text) ->
            val reasons = SensitiveGuard.inspect(text)
            assertTrue("$category 未被阻断：$reasons", reasons.contains(category))
            assertFalse(reasons.joinToString().contains(Regex("\\d{6,}")))
        }
        assertTrue(SensitiveGuard.inspect("普通的视频要点：第一步打开设置，然后确认订单").isEmpty())
        assertTrue(SensitiveGuard.inspect("验 证 码 123456").contains("短信/动态验证码"))
        assertTrue(SensitiveGuard.inspect("13812345678").contains("手机号"))
        assertTrue(SensitiveGuard.inspect("6222021234567890123").contains("银行卡/支付账号"))
    }

    @Test fun receiptBuild_blockedAndEmptyHaveNoSideEffectPayload() {
        val blocked = VideoReceipts.build(
            id = "v1", createdAt = 1L, sessionId = "s1", mode = VideoCaptureMode.SINGLE,
            device = "test", rawText = "请输入密码", ocrLines = listOf("请输入密码"),
            ocrConfidence = -1f, attachmentUri = "content://private/v1.jpg",
        )
        assertTrue(blocked is VideoReceipts.Result.Blocked)
        assertEquals(listOf("密码/口令"), (blocked as VideoReceipts.Result.Blocked).reasons)
        assertTrue(VideoReceipts.build(
            id = "v2", createdAt = 1L, sessionId = "s1", mode = VideoCaptureMode.SINGLE,
            device = "test", rawText = " \n ", ocrLines = emptyList(),
            ocrConfidence = -1f, attachmentUri = "",
        ) is VideoReceipts.Result.Empty)
    }

    @Test fun receiptBuild_mapsStructuredPointsAndHonestConfidence() {
        val raw = """
            第一步：打开设置
            价格 199 元
            建议先核对规格
            这是视频里的普通要点
        """.trimIndent()
        val result = VideoReceipts.build(
            id = "v3", createdAt = 1_700_000_000_000L, sessionId = "session-xyz",
            mode = VideoCaptureMode.BATCH, device = "Pixel 测试机",
            rawText = raw, ocrLines = raw.lines(), ocrConfidence = 0.81f,
            attachmentUri = "content://app.marguerite.phone.files/receipts/video-v3.jpg",
        )
        assertTrue(result is VideoReceipts.Result.Saved)
        val saved = result as VideoReceipts.Result.Saved
        assertEquals("视频调研", saved.entity.sourceApp)
        assertEquals("第一步：打开设置", saved.entity.title)
        assertEquals(0.81f, saved.entity.ocrConfidence, 0.0001f)
        assertEquals(4, saved.entity.fieldHits)
        assertEquals(4, saved.entity.fieldTotal)
        assertEquals("—", saved.entity.total)
        assertTrue(saved.entity.tags.contains("视频调研"))
        assertTrue(saved.entity.tags.contains("批量变化帧"))
        assertTrue(saved.lines.any { it.label == "会话" && it.value == "session-xyz" })
        assertTrue(saved.lines.any { it.label == "要点" && it.value == "这是视频里的普通要点" })
        assertTrue(saved.lines.any { it.label == "原文摘要" })
        assertTrue(saved.lines.all { it.receiptId == "v3" })
        assertEquals(saved.lines.size, saved.lines.map { it.idx }.distinct().size)
    }
}
