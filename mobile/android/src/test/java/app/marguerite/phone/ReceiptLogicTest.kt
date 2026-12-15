package app.marguerite.phone

import app.marguerite.phone.data.ReceiptBuilder
import app.marguerite.phone.data.ReceiptEntity
import app.marguerite.phone.data.ReceiptFields
import app.marguerite.phone.data.ReceiptLineEntity
import app.marguerite.phone.data.ReceiptText
import app.marguerite.phone.ocr.DocumentScan
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.time.LocalDateTime
import java.time.ZoneId

/** 存单与文档扫描的纯逻辑单测：字段抽取、全文表达式、内容哈希、发票/日志文本、透视几何。全部跑在 JVM 上。 */
class ReceiptLogicTest {
    private val zone: ZoneId = ZoneId.systemDefault()
    private fun ts(month: Int, day: Int, hour: Int, minute: Int): Long =
        LocalDateTime.of(2026, month, day, hour, minute).atZone(zone).toInstant().toEpochMilli()

    private val ocrText = """
        星巴克咖啡（望京店）
        单号：SB-20261204-0087
        2026/12/04 10:15
        拿铁 大杯      ¥38.00
        合计：¥38.00
    """.trimIndent()

    private fun build(raw: String = ocrText, confidence: Float = 0.924f, createdAt: Long = ts(12, 4, 10, 15)) =
        ReceiptBuilder.build(
            id = "id-1",
            createdAt = createdAt,
            seq = 1,
            sourceApp = "系统截图",
            device = "Pixel 7 · Android 14",
            rawText = raw,
            ocrLines = raw.lines(),
            ocrConfidence = confidence,
            attachmentUri = "content://media/external/images/media/42",
            tags = listOf("截图", "系统截图"),
            operator = "本机用户",
        )

    @Test fun fields_extractMerchantAmountDateAndSerial() {
        val fields = ReceiptFields.extract(ocrText, ocrText.lines())
        assertEquals(listOf("商户", "金额", "日期", "单号"), fields.map { it.label })
        assertEquals("星巴克咖啡（望京店）", fields[0].value)
        assertEquals("¥38.00", fields[1].value)
        assertEquals("2026-12-04", fields[2].value)
        assertEquals("SB-20261204-0087", fields[3].value)
    }

    @Test fun fields_neverInventWhatIsNotThere() {
        val fields = ReceiptFields.extract("随便一段没有金额也没有日期的话", listOf("随便一段没有金额也没有日期的话"))
        assertTrue(fields.none { it.label == "金额" })
        assertTrue(fields.none { it.label == "日期" })
        assertTrue(fields.none { it.label == "单号" })
    }

    @Test fun receipt_carriesHonestConfidenceAndFieldCoverage() {
        val (receipt, lines) = build()
        assertEquals(4, receipt.fieldHits)
        assertEquals(ReceiptFields.LABELS.size, receipt.fieldTotal)
        assertEquals(0.924f, receipt.ocrConfidence, 0.0001f)
        assertEquals("¥38.00", receipt.total)
        assertEquals("星巴克咖啡（望京店）", receipt.title)
        assertEquals("R-20261204-0001", receipt.serial)
        // 明细 = 4 个结构化字段 + 1 行原文摘要
        assertEquals(5, lines.size)
        assertEquals("原文摘要", lines.last().label)
    }

    @Test fun confidenceLabel_saysUnreportedInsteadOfZero() {
        val (unreported, _) = build(confidence = -1f)
        assertEquals("模型未上报 · 字段 4/4", ReceiptText.confidenceLabel(unreported))
        val (reported, _) = build(confidence = 0.5f)
        assertEquals("50.0% · 字段 4/4", ReceiptText.confidenceLabel(reported))
    }

    @Test fun invoice_hasHeaderDetailAndFooter() {
        val (receipt, lines) = build()
        val sealed = receipt.copy(contentHash = ReceiptText.contentHash(receipt, lines))
        val text = ReceiptText.invoice(sealed, lines)
        for (key in listOf("编号", "时间", "来源 App", "设备", "置信度", "明细", "合计", "内容哈希", "操作人")) {
            assertTrue("发票样式缺 $key", text.contains(key))
        }
        assertTrue(text.contains(sealed.serial))
        assertTrue(text.contains(sealed.contentHash))
        assertTrue(text.contains("星巴克咖啡（望京店）"))
        // 表头 5 行 + 标题 3 行 + 分隔 2 行 + 明细标题 1 行 + 5 行明细 + 页脚 3 行 + 收尾 1 行
        assertEquals(20, text.trimEnd().lines().size)
    }

    @Test fun log_isOneEventPerLineAndCarriesEveryField() {
        val (receipt, lines) = build()
        val sealed = receipt.copy(contentHash = ReceiptText.contentHash(receipt, lines))
        val rows = ReceiptText.log(sealed, lines).trimEnd().lines()
        // CREATE + 每条明细一行 + SEAL
        assertEquals(lines.size + 2, rows.size)
        assertTrue(rows.first().contains("RECEIPT_CREATE"))
        assertTrue(rows.first().contains("serial=R-20261204-0001"))
        assertTrue(rows.first().contains("ocr_conf=0.924"))
        assertTrue(rows.first().contains("attachment=content://media/external/images/media/42"))
        assertTrue(rows.last().contains("RECEIPT_SEAL"))
        assertTrue(rows.last().contains("hash=sha256:"))
        // 值里不许有空白：一行一条事件，字段得能按 key=value 切开
        rows.drop(1).dropLast(1).forEach { row ->
            assertTrue(row.contains("RECEIPT_LINE"))
            assertTrue(row.substringAfter("RECEIPT_LINE ").split(" ").all { it.contains("=") })
        }
    }

    @Test fun contentHash_changesWhenAnyFieldChanges() {
        val (receipt, lines) = build()
        val base = ReceiptText.contentHash(receipt, lines)
        assertTrue(base.startsWith("sha256:"))
        assertEquals(64, base.removePrefix("sha256:").length)
        val mutations = listOf<(ReceiptEntity) -> ReceiptEntity>(
            { it.copy(id = it.id + "X") },
            { it.copy(serial = it.serial + "X") },
            { it.copy(createdAt = it.createdAt + 1) },
            { it.copy(sourceApp = "别的来源") },
            { it.copy(device = "别的设备") },
            { it.copy(title = "别的标题") },
            { it.copy(ocrConfidence = 0.1f) },
            { it.copy(fieldHits = it.fieldHits - 1) },
            { it.copy(fieldTotal = it.fieldTotal + 1) },
            { it.copy(tags = it.tags + ",新标签") },
            { it.copy(total = "999.00") },
            { it.copy(operator = "别的操作人") },
            { it.copy(rawText = it.rawText + " ") },
            { it.copy(attachmentUri = it.attachmentUri + "&x=1") },
            { it.copy(sourceUri = "content://different/1") },
        )
        mutations.forEachIndexed { index, mutate ->
            assertNotEquals("第 $index 个业务字段未进入内容哈希", base, ReceiptText.contentHash(mutate(receipt), lines))
        }
        assertNotEquals(base, ReceiptText.contentHash(receipt, lines + ReceiptLineEntity(receipt.id, 99, "多余", "一行")))
        assertEquals(base, ReceiptText.contentHash(receipt.copy(contentHash = "别的"), lines))
    }

    @Test fun ftsMatch_splitsCjkAndKeepsTokensSafe() {
        assertEquals("\"星\"* AND \"巴\"* AND \"克\"*", ReceiptText.ftsMatch("星巴克"))
        assertEquals("\"38\"* AND \"sb\"*", ReceiptText.ftsMatch("38 SB"))
        assertNull(ReceiptText.ftsMatch("   "))
        assertNull(ReceiptText.ftsMatch("\"';--"))
        // 索引侧同样逐字拆开，查「巴克」这种子串才命中
        assertTrue(ReceiptText.ftsIndex("星巴克").split(" ").containsAll(listOf("星", "巴", "克")))
    }

    // ── 文档扫描：合成一张「暗底 + 亮纸」图，验证四角检测与透视映射 ──────────────

    private fun paperImage(width: Int, height: Int, quad: List<DocumentScan.P>): IntArray {
        val pixels = IntArray(width * height) { DocumentScan.pack(30, 30, 30) }
        for (y in 0 until height) {
            for (x in 0 until width) {
                if (inside(DocumentScan.P(x.toFloat(), y.toFloat()), quad)) pixels[y * width + x] = DocumentScan.pack(232, 232, 228)
            }
        }
        return pixels
    }

    private fun inside(p: DocumentScan.P, quad: List<DocumentScan.P>): Boolean {
        var positive = 0
        var negative = 0
        for (i in quad.indices) {
            val a = quad[i]
            val b = quad[(i + 1) % quad.size]
            val cross = (b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x)
            if (cross > 0) positive++ else if (cross < 0) negative++
        }
        return positive == 0 || negative == 0
    }

    @Test fun documentScan_findsTheFourCornersOfPaperOnDarkBackground() {
        val truth = listOf(
            DocumentScan.P(40f, 20f), DocumentScan.P(160f, 30f), DocumentScan.P(150f, 120f), DocumentScan.P(30f, 110f),
        )
        val pixels = paperImage(200, 150, truth)
        val quad = DocumentScan.detect(pixels, 200, 150)
        assertTrue("没检测到纸面", quad != null)
        val found = quad!!.points
        truth.indices.forEach { i ->
            assertEquals("角 $i 的 x 偏了", truth[i].x, found[i].x, 2.5f)
            assertEquals("角 $i 的 y 偏了", truth[i].y, found[i].y, 2.5f)
        }
        assertTrue(DocumentScan.isUsable(quad, 200, 150))
        val (outWidth, outHeight) = DocumentScan.targetSize(quad)
        assertTrue(outWidth > 100 && outHeight > 80)
    }

    @Test fun documentScan_saysSoWhenThereIsNoPaper() {
        val flat = IntArray(200 * 150) { DocumentScan.pack(30, 30, 30) }
        assertNull(DocumentScan.detect(flat, 200, 150))
    }

    @Test fun documentScan_homographyMapsOutputCornersBackToSource() {
        val src = listOf(
            DocumentScan.P(40f, 20f), DocumentScan.P(160f, 30f), DocumentScan.P(150f, 120f), DocumentScan.P(30f, 110f),
        )
        val dst = listOf(DocumentScan.P(0f, 0f), DocumentScan.P(200f, 0f), DocumentScan.P(200f, 150f), DocumentScan.P(0f, 150f))
        val coefficients = DocumentScan.homography(dst, src)
        src.indices.forEach { i ->
            val mapped = DocumentScan.mapPoint(coefficients, dst[i].x, dst[i].y)
            assertEquals(src[i].x, mapped.x, 0.01f)
            assertEquals(src[i].y, mapped.y, 0.01f)
        }
    }

    @Test fun documentScan_rectifyKeepsPaperAndDropsBackground() {
        val truth = listOf(
            DocumentScan.P(40f, 20f), DocumentScan.P(160f, 30f), DocumentScan.P(150f, 120f), DocumentScan.P(30f, 110f),
        )
        val pixels = paperImage(200, 150, truth)
        val quad = DocumentScan.detect(pixels, 200, 150)!!
        val (outWidth, outHeight) = DocumentScan.targetSize(quad)
        val rectified = DocumentScan.rectify(pixels, 200, 150, quad, outWidth, outHeight)
        assertEquals(outWidth * outHeight, rectified.size)
        // 校正后四角都该是纸面（亮），中心也是纸面
        val corner = rectified[0]
        assertTrue((corner shr 16 and 0xFF) > 200)
        val center = rectified[(outHeight / 2) * outWidth + outWidth / 2]
        assertTrue((center shr 16 and 0xFF) > 200)
    }

    @Test fun enhance_stretchesTheHistogramRange() {
        val dull = IntArray(64) { DocumentScan.pack(120 + it % 10, 120 + it % 10, 120 + it % 10) }
        val stretched = DocumentScan.enhance(dull)
        val values = stretched.map { (it shr 16) and 0xFF }
        assertTrue(values.min() <= 5)
        assertTrue(values.max() >= 250)
    }
}
