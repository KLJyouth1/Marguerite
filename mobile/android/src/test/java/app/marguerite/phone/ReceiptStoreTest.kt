package app.marguerite.phone

import app.marguerite.phone.data.ReceiptBuilder
import app.marguerite.phone.data.ReceiptEntity
import app.marguerite.phone.data.ReceiptFilter
import app.marguerite.phone.data.ReceiptLineEntity
import app.marguerite.phone.data.ReceiptStores
import app.marguerite.phone.data.ReceiptText
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import java.time.LocalDateTime
import java.time.ZoneId

/**
 * 存单库的离线单测：真的 Room + 真的 FTS5 虚表，跑在 Robolectric 的 Android SQLite 上，不碰设备。
 * 断言的是「检索到底能不能命中」，不是「代码跑过了」。
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
// 生产与测试都通过 BundledSQLiteDriver 使用同一份 SQLite（含 FTS5），不依赖
// Robolectric sqlite4java 或设备系统 SQLite 的编译选项。
class ReceiptStoreTest {
    private val zone: ZoneId = ZoneId.systemDefault()
    private lateinit var store: app.marguerite.phone.data.ReceiptStore

    private fun ts(month: Int, day: Int, hour: Int, minute: Int): Long =
        LocalDateTime.of(2026, month, day, hour, minute).atZone(zone).toInstant().toEpochMilli()

    @Before fun setUp() {
        store = ReceiptStores.inMemory(RuntimeEnvironment.getApplication())
    }

    @After fun tearDown() {
        store.close()
    }

    private fun save(
        id: String,
        raw: String,
        createdAt: Long,
        sourceApp: String = "系统截图",
        tags: List<String> = listOf("截图"),
        confidence: Float = 0.9f,
        sourceUri: String? = null,
    ): ReceiptEntity {
        val built = ReceiptBuilder.build(
            id = id,
            createdAt = createdAt,
            seq = 1,
            sourceApp = sourceApp,
            device = "Pixel 7 · Android 14",
            rawText = raw,
            ocrLines = raw.lines(),
            ocrConfidence = confidence,
            attachmentUri = "content://media/external/images/media/$id",
            sourceUri = sourceUri,
            tags = tags,
            operator = "本机用户",
        )
        return store.save(built.first, built.second)
    }

    private val coffee = """
        星巴克咖啡（望京店）
        单号：SB-20261204-0087
        2026/12/04 10:15
        合计：¥38.00
    """.trimIndent()

    private val taxi = """
        滴滴出行
        单号：DD-20261201-5521
        2026/12/01 21:40
        合计：¥52.50
    """.trimIndent()

    @Test fun save_thenReadBackHeaderAndLines() {
        val saved = save("r1", coffee, ts(12, 4, 10, 15))
        val header = store.byId("r1")
        assertNotNull(header)
        assertEquals(saved.serial, header!!.serial)
        assertEquals("星巴克咖啡（望京店）", header.title)
        assertEquals("¥38.00", header.total)
        assertEquals(4, header.fieldHits)
        assertTrue(header.contentHash.startsWith("sha256:"))
        // 附件只存本机 content URI，没有任何网络地址
        assertTrue(header.attachmentUri.startsWith("content://"))
        val lines: List<ReceiptLineEntity> = store.linesOf("r1")
        assertEquals(5, lines.size)
        assertEquals(listOf("商户", "金额", "日期", "单号", "原文摘要"), lines.map { it.label })
        assertEquals("R-20261204-0001", header.serial)
    }

    @Test fun fts5_searchFindsChineseSubstringAndLatinToken() {
        save("r1", coffee, ts(12, 4, 10, 15))
        save("r2", taxi, ts(12, 1, 21, 40))
        println("FTS_ENGINE=${store.ftsEngine}")
        assertEquals("fts5", store.ftsEngine)
        assertEquals(listOf("r1"), store.query(ReceiptFilter(text = "星巴克")).map { it.id })
        assertEquals(listOf("r1"), store.query(ReceiptFilter(text = "巴克")).map { it.id })
        assertEquals(listOf("r2"), store.query(ReceiptFilter(text = "滴滴")).map { it.id })
        assertEquals(listOf("r1"), store.query(ReceiptFilter(text = "38")).map { it.id })
        assertEquals(listOf("r2"), store.query(ReceiptFilter(text = "DD-20261201")).map { it.id })
        assertEquals(emptyList<String>(), store.query(ReceiptFilter(text = "不存在的词")).map { it.id })
        // 没有可用词元时退回全量，不返回空表骗人
        assertEquals(2, store.query(ReceiptFilter(text = "   ")).size)
    }

    @Test fun filters_tagSourceAndTimeWindowCombine() {
        save("r1", coffee, ts(12, 4, 10, 15), sourceApp = "系统截图", tags = listOf("截图", "餐饮"))
        save("r2", taxi, ts(12, 1, 21, 40), sourceApp = "手动导入", tags = listOf("文档扫描", "出行"))
        assertEquals(listOf("r1"), store.query(ReceiptFilter(tag = "餐饮")).map { it.id })
        assertEquals(listOf("r2"), store.query(ReceiptFilter(tag = "文档扫描")).map { it.id })
        assertEquals(listOf("r2"), store.query(ReceiptFilter(source = "手动导入")).map { it.id })
        assertEquals(listOf("r1"), store.query(ReceiptFilter(from = ts(12, 2, 0, 0))).map { it.id })
        assertEquals(listOf("r2"), store.query(ReceiptFilter(to = ts(12, 2, 0, 0))).map { it.id })
        // 全文 + 分类同时生效
        assertEquals(listOf("r1"), store.query(ReceiptFilter(text = "星巴克", tag = "餐饮")).map { it.id })
        assertEquals(emptyList<String>(), store.query(ReceiptFilter(text = "星巴克", tag = "出行")).map { it.id })
        // tags() 的契约是 String 字典序（按 Unicode 码点），不是手写拼音序或首次出现序。
        assertEquals(listOf("出行", "截图", "文档扫描", "餐饮"), store.tags())
        assertEquals(listOf("手动导入", "系统截图"), store.sources())
    }

    @Test fun delete_removesRowsFromBothTablesAndTheIndex() {
        save("r1", coffee, ts(12, 4, 10, 15))
        store.delete("r1")
        assertEquals(0, store.all().size)
        assertEquals(0, store.linesOf("r1").size)
        assertEquals(emptyList<String>(), store.query(ReceiptFilter(text = "星巴克")).map { it.id })
    }

    @Test fun duplicateSourceUri_returnsOriginalWithoutDuplicateFtsRows() {
        val first = save("r1", coffee, ts(12, 4, 10, 15), sourceUri = "content://media/external/images/media/42")
        val second = save("r2", taxi, ts(12, 4, 10, 16), sourceUri = "content://media/external/images/media/42")
        assertEquals(first.id, second.id)
        assertEquals(first.serial, second.serial)
        assertEquals(1, store.all().size)
        assertEquals(listOf("r1"), store.query(ReceiptFilter(text = "星巴克")).map { it.id })
        assertEquals(emptyList<String>(), store.query(ReceiptFilter(text = "滴滴")).map { it.id })
        assertEquals(1, store.query(ReceiptFilter(text = "星巴克")).size)
    }

    @Test fun updateTags_resealsHashAndUpdatesFts() {
        val first = save("r1", coffee, ts(12, 4, 10, 15), tags = listOf("截图"))
        val updated = store.updateTags("r1", listOf("截图", "餐饮", "复核"))!!
        assertNotEquals(first.contentHash, updated.contentHash)
        assertEquals(listOf("r1"), store.query(ReceiptFilter(tag = "复核")).map { it.id })
        assertTrue(store.byId("r1")!!.contentHash == updated.contentHash)
    }

    @Test fun blankSerial_isAllocatedInsideSaveWithoutDuplicates() {
        val raw = coffee
        fun build(id: String) = ReceiptBuilder.build(
            id = id,
            createdAt = ts(12, 4, 10, 15),
            sourceApp = "系统截图",
            device = "Pixel 7",
            rawText = raw,
            ocrLines = raw.lines(),
            ocrConfidence = 0.9f,
            attachmentUri = "content://local/$id",
            tags = listOf("截图"),
            operator = "本机用户",
        )
        val a = build("auto-a")
        val b = build("auto-b")
        assertTrue(a.first.serial.isBlank())
        val savedA = store.save(a.first, a.second)
        val savedB = store.save(b.first, b.second)
        assertEquals("R-20261204-0001", savedA.serial)
        assertEquals("R-20261204-0002", savedB.serial)
        assertNotEquals(savedA.serial, savedB.serial)
    }

    @Test fun invoiceAndLogSamples_arePrintedFromTheRealStore() {
        val saved = save("r1", coffee, ts(12, 4, 10, 15))
        val lines = store.linesOf("r1")
        println("---- INVOICE SAMPLE ----")
        print(ReceiptText.invoice(saved, lines))
        println("---- LOG SAMPLE ----")
        print(ReceiptText.log(saved, lines))
        println("---- END SAMPLES ----")
        val invoice = ReceiptText.invoice(saved, lines)
        assertTrue(invoice.contains(saved.serial))
        assertTrue(invoice.contains(saved.contentHash))
        assertTrue(invoice.contains("星巴克咖啡（望京店）"))
        val logRows = ReceiptText.log(saved, lines).trimEnd().lines()
        assertEquals(lines.size + 2, logRows.size)
        assertTrue(logRows.first().contains("attachment=content://media/external/images/media/r1"))
    }
}
