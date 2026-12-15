package app.marguerite.phone

import app.marguerite.phone.data.ReceiptFilter
import app.marguerite.phone.data.ReceiptStores
import app.marguerite.phone.video.VideoCaptureMode
import app.marguerite.phone.video.VideoReceipts
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config

/** 验证 A3 不改 A2 也能真正落入现有 Room + FTS，并能从视频来源检索回读。 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class VideoReceiptStoreTest {
    private lateinit var store: app.marguerite.phone.data.ReceiptStore

    @Before fun setUp() {
        store = ReceiptStores.inMemory(RuntimeEnvironment.getApplication())
    }

    @After fun tearDown() {
        store.close()
    }

    @Test fun researchCount_includesGalleryAndScreenshotFallbackWithoutDoubleCounting() {
        fun saveImport(
            id: String,
            sourceApp: String,
            tags: List<String>,
            sourceUri: String,
        ): String {
            val rawText = "视频调研计数样本 $id"
            val built = app.marguerite.phone.data.ReceiptBuilder.build(
                id = id,
                createdAt = 1_700_000_000_000L,
                sourceApp = sourceApp,
                device = "Robolectric · Android 14",
                rawText = rawText,
                ocrLines = rawText.lines(),
                ocrConfidence = -1f,
                attachmentUri = "content://app.marguerite.phone.files/receipts/$id.jpg",
                sourceUri = sourceUri,
                tags = tags,
                operator = "本机用户",
            )
            return store.save(built.first, built.second).id
        }

        val projection = VideoReceipts.build(
            id = "video-count-projection",
            createdAt = 1_700_000_000_001L,
            sessionId = "session-count",
            mode = VideoCaptureMode.SINGLE,
            device = "Robolectric · Android 14",
            rawText = "第一步：核对视频调研计数",
            ocrLines = listOf("第一步：核对视频调研计数"),
            ocrConfidence = -1f,
            attachmentUri = "content://app.marguerite.phone.files/receipts/video-count-projection.jpg",
        ) as VideoReceipts.Result.Saved
        store.save(projection.entity, projection.lines)

        val galleryFallback = saveImport(
            "video-count-gallery",
            "相册选图",
            listOf("视频调研降级", "截图", "相册选图"),
            "content://media/gallery/video-count-gallery",
        )
        val screenshotFallback = saveImport(
            "video-count-screenshot",
            "系统截图",
            listOf("视频调研降级", "截图", "系统截图"),
            "content://media/screenshots/video-count-screenshot",
        )
        val overlapping = saveImport(
            "video-count-overlap",
            VideoReceipts.TAG,
            listOf(VideoReceipts.TAG, "视频调研降级"),
            "content://media/gallery/video-count-overlap",
        )
        // 普通存单库导入也可能使用相同 sourceApp，不能仅凭相册/截图来源计入。
        saveImport(
            "ordinary-gallery",
            "相册选图",
            listOf("截图", "相册选图"),
            "content://media/gallery/ordinary-gallery",
        )
        saveImport(
            "ordinary-screenshot",
            "系统截图",
            listOf("截图", "系统截图"),
            "content://media/screenshots/ordinary-screenshot",
        )
        // 精确匹配不得把近似来源名或近似标签误算为 A3 降级单。
        saveImport(
            "near-match",
            "视频调研备份",
            listOf("视频调研降级复核"),
            "content://media/gallery/near-match",
        )

        val counted = VideoReceipts.researchReceipts(store).map { it.id }
        assertEquals(
            setOf(projection.entity.id, galleryFallback, screenshotFallback, overlapping),
            counted.toSet(),
        )
        assertEquals("同一存单同时命中来源与标签时只能计数一次", 4, counted.size)
        assertEquals(7, store.all().size)
    }

    @Test fun videoNote_savesToExistingStoreAndSearchFindsChinesePoints() {
        val raw = "第一步：打开设置\n建议核对视频里的价格\n普通要点：本机保存"
        val built = VideoReceipts.build(
            id = "video-room-1",
            createdAt = 1_700_000_000_000L,
            sessionId = "session-room",
            mode = VideoCaptureMode.SINGLE,
            device = "Robolectric · Android 14",
            rawText = raw,
            ocrLines = raw.lines(),
            ocrConfidence = -1f,
            attachmentUri = "content://app.marguerite.phone.files/receipts/video-room-1.jpg",
        ) as VideoReceipts.Result.Saved
        val saved = store.save(built.entity, built.lines)
        assertTrue(saved.serial.startsWith("R-"))
        assertEquals("视频调研", saved.sourceApp)
        assertEquals(built.lines.size, store.linesOf(saved.id).size)
        assertEquals(listOf(saved.id), store.query(ReceiptFilter(text = "核对")).map { it.id })
        assertEquals(listOf(saved.id), store.query(ReceiptFilter(source = "视频调研")).map { it.id })
        assertEquals(1, store.query(ReceiptFilter(tag = "视频调研")).size)
    }
}
