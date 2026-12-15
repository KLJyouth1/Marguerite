package app.marguerite.phone.data

import android.content.Context
import android.graphics.Bitmap
import android.net.Uri
import androidx.core.content.FileProvider
import androidx.room.Dao
import androidx.room.Database
import androidx.room.Entity
import androidx.room.Index
import androidx.room.Insert
import androidx.room.OnConflictStrategy
import androidx.room.PrimaryKey
import androidx.room.Query
import androidx.room.SkipQueryVerification
import androidx.room.Room
import androidx.room.RoomDatabase
import androidx.sqlite.SQLiteConnection
import androidx.sqlite.driver.bundled.BundledSQLiteDriver
import androidx.sqlite.execSQL
import app.marguerite.phone.PermProbe
import java.io.File
import java.io.FileOutputStream
import java.security.MessageDigest
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.util.Locale
import java.util.concurrent.atomic.AtomicReference

/**
 * 存单库（A2）：Room 存取 + FTS5 全文索引。
 *
 * 隐私边界（方案「硬边界」第 4 条）：照片与截图永不出设备 —— 这里的 attachmentUri 只存本机
 * `content://`（MediaStore / SAF / 本应用 FileProvider），本文件不引用任何网络类型；
 * OCR 文本与存单正文只落本机 SQLite。
 */
@Entity(tableName = "receipts", indices = [Index(value = ["sourceUri"], unique = true)])
data class ReceiptEntity(
    @PrimaryKey val id: String,
    val serial: String,
    val createdAt: Long,
    val sourceApp: String,
    val device: String,
    val title: String,
    /** OCR 行置信度均值；模型未上报时为 -1，绝不写 0 冒充「0% 置信」。 */
    val ocrConfidence: Float,
    /** 结构化字段命中数 / 字段总数（见 [ReceiptFields.LABELS]）。 */
    val fieldHits: Int,
    val fieldTotal: Int,
    val tags: String,
    val total: String,
    val contentHash: String,
    val operator: String,
    val rawText: String,
    val attachmentUri: String,
    /** 系统相册/SAF 的原始 URI；导入成功后用于幂等去重。自有 FileProvider 附件可为空。 */
    val sourceUri: String? = null,
)

@Entity(tableName = "receipt_lines", primaryKeys = ["receiptId", "idx"])
data class ReceiptLineEntity(
    val receiptId: String,
    val idx: Int,
    val label: String,
    val value: String,
)

/** 检索条件：全文 + 标签 + 来源 + 时间窗，四个维度可任意组合。 */
data class ReceiptFilter(
    val text: String = "",
    val tag: String? = null,
    val source: String? = null,
    val from: Long? = null,
    val to: Long? = null,
)

@Dao
interface ReceiptDao {
    @Insert(onConflict = OnConflictStrategy.REPLACE)
    fun upsert(receipt: ReceiptEntity)

    @Insert(onConflict = OnConflictStrategy.REPLACE)
    fun upsertLines(lines: List<ReceiptLineEntity>)

    @Query("DELETE FROM receipt_lines WHERE receiptId = :id")
    fun deleteLines(id: String)

    @Query("DELETE FROM receipts WHERE id = :id")
    fun delete(id: String)

    // FTS 虚表不是 Room 实体：跳过编译期 SQL 校验，运行时仍由同一个 Bundled 驱动执行。
    @SkipQueryVerification
    @Query("DELETE FROM receipt_fts WHERE receipt_id = :id")
    fun deleteFts(id: String)

    @SkipQueryVerification
    @Query("INSERT INTO receipt_fts(receipt_id, title, body) VALUES (:id, :title, :body)")
    fun insertFts(id: String, title: String, body: String)

    @Query("SELECT * FROM receipts ORDER BY createdAt DESC, id DESC")
    fun all(): List<ReceiptEntity>

    @Query("SELECT * FROM receipts WHERE id = :id")
    fun byId(id: String): ReceiptEntity?

    @Query("SELECT * FROM receipt_lines WHERE receiptId = :id ORDER BY idx ASC")
    fun linesOf(id: String): List<ReceiptLineEntity>

    @Query("SELECT DISTINCT sourceApp FROM receipts ORDER BY sourceApp ASC")
    fun sources(): List<String>

    @Query("SELECT serial FROM receipts WHERE serial LIKE :prefix")
    fun serialsLike(prefix: String): List<String>

    @Query("SELECT * FROM receipts WHERE sourceUri = :uri LIMIT 1")
    fun bySourceUri(uri: String): ReceiptEntity?

    /**
     * 组合检索。match 为空时调用方传 null，FTS 子查询条件随之放行；tag 的逗号边界由
     * `',' || tags || ','` 保证，用户输入里的 % / _ 不会被当成 LIKE 通配符。
     * FTS 虚表不是 Room 实体，因此跳过编译期校验，但 SQL 仍是静态、参数全部绑定。
     */
    @SkipQueryVerification
    @Query(
        "SELECT receipts.* FROM receipts WHERE " +
            "(:match IS NULL OR receipts.id IN (SELECT receipt_id FROM receipt_fts WHERE receipt_fts MATCH :match)) " +
            "AND (:tag IS NULL OR instr(',' || receipts.tags || ',', ',' || :tag || ',') > 0) " +
            "AND (:source IS NULL OR receipts.sourceApp = :source) " +
            "AND (:from IS NULL OR receipts.createdAt >= :from) " +
            "AND (:to IS NULL OR receipts.createdAt <= :to) " +
            "ORDER BY receipts.createdAt DESC, receipts.id DESC",
    )
    fun search(match: String?, tag: String?, source: String?, from: Long?, to: Long?): List<ReceiptEntity>
}

@Database(entities = [ReceiptEntity::class, ReceiptLineEntity::class], version = 2, exportSchema = false)
abstract class ReceiptDatabase : RoomDatabase() {
    abstract fun dao(): ReceiptDao

    companion object {
        /** v1 → v2 只加可空来源列与唯一索引，不删除存单或明细。 */
        val MIGRATION_1_2 = object : androidx.room.migration.Migration(1, 2) {
            override fun migrate(connection: SQLiteConnection) {
                connection.execSQL("ALTER TABLE receipts ADD COLUMN sourceUri TEXT")
                connection.execSQL("CREATE UNIQUE INDEX IF NOT EXISTS index_receipts_sourceUri ON receipts(sourceUri)")
            }
        }
    }
}

/** 存单库的读写口。ftsEngine 是实测到的全文引擎（fts5 / fts4），不是愿望值。 */
class ReceiptStore internal constructor(
    private val db: ReceiptDatabase,
    private val engine: AtomicReference<String>,
) {
    private val dao = db.dao()

    val ftsEngine: String get() = engine.get()

    /** 落库并封存内容哈希；FTS5 行与主表在同一个事务里同生共死。 */
    fun save(receipt: ReceiptEntity, lines: List<ReceiptLineEntity>): ReceiptEntity {
        var sealed = receipt
        db.runInTransaction {
            val source = receipt.sourceUri
            val existing = if (source.isNullOrBlank()) null else dao.bySourceUri(source)
            if (existing != null && existing.id != receipt.id) {
                // 唯一索引兜底：重复导入返回旧单，绝不能 REPLACE 成新 id 后留下旧 FTS 行。
                sealed = existing
                return@runInTransaction
            }
            // 同日编号在写事务里分配，不能先在 UI 数一遍再 +1：并发导入会撞号。
            if (receipt.serial.isBlank()) {
                val day = ReceiptText.serialDay(receipt.createdAt)
                val prefix = "R-$day-"
                val max = dao.serialsLike("$prefix%").mapNotNull { serial ->
                    serial.removePrefix(prefix).toIntOrNull()
                }.maxOrNull() ?: 0
                sealed = sealed.copy(serial = ReceiptText.serialOf(receipt.createdAt, max + 1))
            }
            sealed = sealed.copy(contentHash = ReceiptText.contentHash(sealed, lines))
            dao.upsert(sealed)
            dao.deleteLines(sealed.id)
            if (lines.isNotEmpty()) dao.upsertLines(lines)
            dao.deleteFts(sealed.id)
            dao.insertFts(
                sealed.id,
                ReceiptText.ftsIndex(sealed.title),
                ReceiptText.ftsIndex(ReceiptText.ftsBody(sealed, lines)),
            )
        }
        return sealed
    }

    fun bySourceUri(uri: String): ReceiptEntity? = dao.bySourceUri(uri)

    /** 标签是用户可改的业务字段：改完必须重算哈希并重建 FTS，不能只更新一列。 */
    fun updateTags(id: String, tags: List<String>): ReceiptEntity? {
        val current = dao.byId(id) ?: return null
        val lines = dao.linesOf(id)
        return save(current.copy(tags = ReceiptText.normalizeTags(tags)), lines)
    }

    fun delete(id: String) {
        db.runInTransaction {
            dao.deleteLines(id)
            dao.delete(id)
            dao.deleteFts(id)
        }
    }

    fun all(): List<ReceiptEntity> = dao.all()

    fun byId(id: String): ReceiptEntity? = dao.byId(id)

    fun linesOf(id: String): List<ReceiptLineEntity> = dao.linesOf(id)

    fun sources(): List<String> = dao.sources()

    fun tags(): List<String> = dao.all().flatMap { ReceiptText.tagsOf(it) }.distinct().sorted()

    fun close() = db.close()

    /** 全文 + 分类组合检索。全文部分走 FTS 的 MATCH，其余走普通谓词。 */
    fun query(filter: ReceiptFilter): List<ReceiptEntity> =
        dao.search(ReceiptText.ftsMatch(filter.text), filter.tag, filter.source, filter.from, filter.to)
}

object ReceiptStores {
    private const val NAME = "receipts.db"

    @Volatile private var sharedInstance: ReceiptStore? = null

    /** UI 共用同一个数据库连接；避免页面往返时重复打开，或在导入途中关闭旧连接。 */
    fun shared(ctx: Context): ReceiptStore = sharedInstance ?: synchronized(this) {
        sharedInstance ?: open(ctx.applicationContext).also { sharedInstance = it }
    }

    fun open(ctx: Context): ReceiptStore {
        val engine = AtomicReference(NONE)
        val db = Room.databaseBuilder(ctx, ReceiptDatabase::class.java, NAME)
            .setDriver(BundledSQLiteDriver())
            .addMigrations(ReceiptDatabase.MIGRATION_1_2)
            .addCallback(ftsCallback(engine))
            .build()
        return ReceiptStore(db, engine)
    }

    /** 单测用：内存库，用完即弃。 */
    fun inMemory(ctx: Context): ReceiptStore {
        val engine = AtomicReference(NONE)
        val db = Room.inMemoryDatabaseBuilder(ctx, ReceiptDatabase::class.java)
            .setDriver(BundledSQLiteDriver())
            .addCallback(ftsCallback(engine))
            .allowMainThreadQueries()
            .build()
        return ReceiptStore(db, engine)
    }

    private const val NONE = "none"

    private fun ftsCallback(engine: AtomicReference<String>) = object : RoomDatabase.Callback() {
        override fun onCreate(connection: SQLiteConnection) { engine.set(createFts(connection)) }
        override fun onOpen(connection: SQLiteConnection) {
            if (engine.get() == NONE) engine.set(createFts(connection))
        }
    }

    /**
     * 建全文虚表。FTS5 在 SQLite 3.20+ 才有，老设备（API 26/27 的系统 SQLite）建不出来时退到 FTS4，
     * 引擎名如实记在 [ReceiptStore.ftsEngine]，不假装自己是 FTS5。两种引擎的 MATCH 语法一致。
     */
    internal fun createFts(connection: SQLiteConnection): String {
        try {
            connection.execSQL("CREATE VIRTUAL TABLE IF NOT EXISTS receipt_fts USING fts5(receipt_id UNINDEXED, title, body)")
        } catch (e: Exception) {
            connection.execSQL("CREATE VIRTUAL TABLE IF NOT EXISTS receipt_fts USING fts4(receipt_id, title, body)")
        }
        // IF NOT EXISTS 对已存在的 FTS4 表是空操作；必须读真实定义，不能因 FTS5 语句
        // 没抛异常就把旧 FTS4 库报成 fts5。
        val definition = connection.prepare(
            "SELECT sql FROM sqlite_master WHERE type = 'table' AND name = 'receipt_fts'",
        ).use { statement ->
            if (statement.step() && !statement.isNull(0)) statement.getText(0) else ""
        }
        return if (definition.lowercase(Locale.ROOT).contains("using fts5")) "fts5" else "fts4"
    }

}

/** 存单的两种文本形态：发票样式（给人看）与日志格式（给审计/导出）。全部是纯函数，可离线单测。 */
object ReceiptText {
    val zone: ZoneId = ZoneId.systemDefault()
    private val invoiceTime: DateTimeFormatter = DateTimeFormatter.ofPattern("yyyy-MM-dd HH:mm:ss")
    private val logTime: DateTimeFormatter = DateTimeFormatter.ofPattern("yyyy-MM-dd'T'HH:mm:ssXXX")
    private val serialDay: DateTimeFormatter = DateTimeFormatter.ofPattern("yyyyMMdd")
    private const val RULE = "--------------------------------------------------"
    private const val EDGE = "=================================================="

    fun serialDay(createdAt: Long): String = serialDay.format(Instant.ofEpochMilli(createdAt).atZone(zone))

    fun serialOf(createdAt: Long, seq: Int): String =
        "R-" + serialDay(createdAt) + "-" + seq.toString().padStart(4, '0')

    fun invoiceTimeOf(ms: Long): String = invoiceTime.format(Instant.ofEpochMilli(ms).atZone(zone))

    fun logTimeOf(ms: Long): String = logTime.format(Instant.ofEpochMilli(ms).atZone(zone))

    fun tagsOf(receipt: ReceiptEntity): List<String> = receipt.tags.split(',').map { it.trim() }.filter { it.isNotEmpty() }

    fun normalizeTags(tags: List<String>): String =
        tags.map { it.replace(',', ' ').trim() }.filter { it.isNotEmpty() }.distinct().joinToString(",")

    /** 置信度读数：模型没上报就说没上报，不拿 0% 充数。 */
    fun confidenceLabel(receipt: ReceiptEntity): String =
        if (receipt.ocrConfidence < 0f) "模型未上报 · 字段 ${receipt.fieldHits}/${receipt.fieldTotal}"
        else String.format(Locale.US, "%.1f%% · 字段 %d/%d", receipt.ocrConfidence * 100f, receipt.fieldHits, receipt.fieldTotal)

    private fun confidenceToken(receipt: ReceiptEntity): String =
        if (receipt.ocrConfidence < 0f) "unreported" else String.format(Locale.US, "%.3f", receipt.ocrConfidence)

    /** 内容哈希：把表头与明细拼成规范串后取 SHA-256，任何一个字段被改都会变。 */
    fun contentHash(receipt: ReceiptEntity, lines: List<ReceiptLineEntity>): String {
        // 长度前缀而不是分隔符：字段值里出现任何字符都不会让两串不同内容拼成同一串。
        val canonical = buildString {
            field(this, receipt.id)
            field(this, receipt.serial)
            field(this, receipt.createdAt.toString())
            field(this, receipt.sourceApp)
            field(this, receipt.device)
            field(this, receipt.title)
            field(this, receipt.ocrConfidence.toString())
            field(this, receipt.fieldHits.toString())
            field(this, receipt.fieldTotal.toString())
            field(this, receipt.tags)
            field(this, receipt.total)
            field(this, receipt.operator)
            field(this, receipt.rawText)
            field(this, receipt.attachmentUri)
            field(this, receipt.sourceUri ?: "")
            lines.forEach {
                field(this, it.receiptId)
                field(this, it.idx.toString())
                field(this, it.label)
                field(this, it.value)
            }
        }
        val digest = MessageDigest.getInstance("SHA-256").digest(canonical.toByteArray(Charsets.UTF_8))
        return "sha256:" + digest.joinToString("") { String.format(Locale.US, "%02x", it) }
    }

    /**
     * 全文索引文本：CJK 逐字拆开（unicode61 分词器不切中文，整词查会漏），其余按原样留。
     * 这样「星巴克」与「巴克」都能命中，代价是索引里中文变长 —— 存单文本短，可以接受。
     */
    fun ftsIndex(text: String): String {
        val sb = StringBuilder(text.length * 2)
        for (ch in text) {
            if (isCjk(ch)) sb.append(' ').append(ch).append(' ')
            else sb.append(if (ch.isLetterOrDigit()) ch else ' ')
        }
        return sb.toString()
    }

    private fun isCjk(ch: Char): Boolean {
        val code = ch.code
        return (code in 0x4E00..0x9FFF) || (code in 0x3400..0x4DBF) || (code in 0xF900..0xFAFF) ||
            (code in 0x3040..0x30FF) || (code in 0xAC00..0xD7AF)
    }

    /** 把用户输入变成安全的 FTS5 MATCH 表达式；没有可用词元时返回 null（调用方退回全量）。 */
    fun ftsMatch(raw: String): String? {
        val tokens = ftsIndex(raw).split(' ').filter { it.isNotBlank() }
            .map { it.lowercase(Locale.ROOT) }.distinct()
        if (tokens.isEmpty()) return null
        return tokens.joinToString(" AND ") { "\"$it\"*" }
    }

    fun ftsBody(receipt: ReceiptEntity, lines: List<ReceiptLineEntity>): String = buildString {
        append(receipt.tags).append(' ').append(receipt.sourceApp).append(' ').append(receipt.rawText)
        lines.forEach { append(' ').append(it.label).append(' ').append(it.value) }
    }

    private fun token(value: String): String = value.replace(Regex("\\s+"), "_")

    private fun field(sb: StringBuilder, value: String) { sb.append(value.length).append(':').append(value) }

    private fun row(key: String, value: String): String = key.padEnd(12) + value

    /** 发票样式：表头（编号/时间/来源 App/设备/置信度）+ 明细行 + 页脚（合计/内容哈希/操作人）。 */
    fun invoice(receipt: ReceiptEntity, lines: List<ReceiptLineEntity>): String = buildString {
        appendLine(EDGE)
        appendLine("                Marguerite 存单")
        appendLine(EDGE)
        appendLine(row("编号", receipt.serial))
        appendLine(row("时间", invoiceTimeOf(receipt.createdAt)))
        appendLine(row("来源 App", receipt.sourceApp))
        appendLine(row("设备", receipt.device))
        appendLine(row("置信度", confidenceLabel(receipt)))
        appendLine(RULE)
        appendLine("明细")
        if (lines.isEmpty()) appendLine("  （无明细）")
        lines.forEach { appendLine("  " + it.idx.toString().padStart(2) + "  " + it.label.padEnd(8) + it.value) }
        appendLine(RULE)
        appendLine(row("合计", receipt.total))
        appendLine(row("内容哈希", receipt.contentHash))
        appendLine(row("操作人", receipt.operator))
        appendLine(EDGE)
    }

    /** 日志格式：一行一条事件，字段是 `key=value`，值里的空白折成下划线，便于 grep 与审计。 */
    fun log(receipt: ReceiptEntity, lines: List<ReceiptLineEntity>): String {
        val at = logTimeOf(receipt.createdAt)
        return buildString {
            appendLine(
                "$at RECEIPT_CREATE id=${receipt.id} serial=${receipt.serial} source=${token(receipt.sourceApp)} " +
                    "device=${token(receipt.device)} ocr_conf=${confidenceToken(receipt)} " +
                    "fields=${receipt.fieldHits}/${receipt.fieldTotal} lines=${lines.size} " +
                    "attachment=${receipt.attachmentUri.ifBlank { "none" }}",
            )
            lines.forEach { appendLine("$at RECEIPT_LINE idx=${it.idx} label=${token(it.label)} value=${token(it.value)}") }
            appendLine("$at RECEIPT_SEAL serial=${receipt.serial} total=${token(receipt.total)} hash=${receipt.contentHash} operator=${token(receipt.operator)}")
        }
    }
}

/** OCR 文本 → 结构化字段。纯正则 + 启发式，不调模型、不出设备。 */
object ReceiptFields {
    val LABELS = listOf("商户", "金额", "日期", "单号")

    data class Field(val label: String, val value: String)

    private val AMOUNT_LABELLED = Regex(
        "(?:合计|总计|应付|实付|实收|金额|小计|total|amount|sum)\\s*[:：]?\\s*([¥￥$])?\\s*([0-9]+(?:[.,][0-9]{1,2})?)",
        RegexOption.IGNORE_CASE,
    )
    private val AMOUNT_CURRENCY = Regex("([¥￥$])\\s*([0-9]+(?:[.,][0-9]{1,2})?)")
    private val DATE = Regex("(20[0-9]{2})\\s*[-/年.]\\s*([0-9]{1,2})\\s*[-/月.]\\s*([0-9]{1,2})")
    private val SERIAL = Regex(
        "(?:单号|订单号|流水号|票据号|票号|编号|no\\.?)\\s*[:：]?\\s*([A-Za-z0-9][A-Za-z0-9-]{5,})",
        RegexOption.IGNORE_CASE,
    )
    private val MERCHANT_LABELLED = Regex("^(?:商户|商家|收款方|卖家|店铺|merchant)\\s*[:：]\\s*(.+)$", RegexOption.IGNORE_CASE)

    fun extract(rawText: String, lines: List<String> = rawText.lines()): List<Field> {
        val out = ArrayList<Field>()
        merchant(rawText, lines)?.let { out += Field("商户", it) }
        amount(rawText)?.let { out += Field("金额", it) }
        date(rawText)?.let { out += Field("日期", it) }
        serial(rawText)?.let { out += Field("单号", it) }
        return out
    }

    private fun amount(text: String): String? {
        val labelled = AMOUNT_LABELLED.find(text)
        if (labelled != null) return (labelled.groupValues[1]) + labelled.groupValues[2]
        val currency = AMOUNT_CURRENCY.find(text) ?: return null
        return currency.groupValues[1] + currency.groupValues[2]
    }

    private fun date(text: String): String? {
        val match = DATE.find(text) ?: return null
        val (y, m, d) = match.destructured
        return "$y-${m.padStart(2, '0')}-${d.padStart(2, '0')}"
    }

    private fun serial(text: String): String? = SERIAL.find(text)?.groupValues?.get(1)

    private fun merchant(text: String, lines: List<String>): String? {
        lines.firstOrNull { MERCHANT_LABELLED.containsMatchIn(it.trim()) }
            ?.let { return MERCHANT_LABELLED.find(it.trim())?.groupValues?.get(1)?.trim() }
        return lines.firstOrNull { looksLikeMerchant(it) }?.trim()
    }

    private fun looksLikeMerchant(line: String): Boolean {
        val text = line.trim()
        if (text.length < 2 || text.length > 24) return false
        if (DATE.containsMatchIn(text) || AMOUNT_CURRENCY.containsMatchIn(text)) return false
        if (text.none { it.isLetter() }) return false
        return true
    }
}

/** 截图 OCR 结果 → 存单（表头 + 明细）。seq 由调用方给（同日序号），哈希在落库时封存。 */
object ReceiptBuilder {
    fun build(
        id: String,
        createdAt: Long,
        seq: Int = 0,
        sourceApp: String,
        device: String,
        rawText: String,
        ocrLines: List<String>,
        ocrConfidence: Float,
        attachmentUri: String,
        sourceUri: String? = null,
        tags: List<String>,
        operator: String,
    ): Pair<ReceiptEntity, List<ReceiptLineEntity>> {
        val fields = ReceiptFields.extract(rawText, ocrLines)
        val lines = ArrayList<ReceiptLineEntity>()
        fields.forEachIndexed { index, field -> lines += ReceiptLineEntity(id, index + 1, field.label, field.value) }
        val flat = rawText.replace(Regex("\\s+"), " ").trim()
        if (flat.isNotEmpty()) {
            lines += ReceiptLineEntity(id, lines.size + 1, "原文摘要", if (flat.length > 80) flat.take(80) + "…" else flat)
        }
        val title = fields.firstOrNull { it.label == "商户" }?.value
            ?: ocrLines.firstOrNull { it.isNotBlank() }?.trim()?.take(24)
            ?: "截图存单"
        val receipt = ReceiptEntity(
            id = id,
            serial = if (seq > 0) ReceiptText.serialOf(createdAt, seq) else "",
            createdAt = createdAt,
            sourceApp = sourceApp,
            device = device,
            title = title,
            ocrConfidence = ocrConfidence,
            fieldHits = fields.size,
            fieldTotal = ReceiptFields.LABELS.size,
            tags = ReceiptText.normalizeTags(tags),
            total = fields.firstOrNull { it.label == "金额" }?.value ?: "—",
            contentHash = "",
            operator = operator,
            rawText = rawText,
            attachmentUri = attachmentUri,
            sourceUri = sourceUri,
        )
        return receipt to lines
    }
}

/** 存单的本地落盘：扫描件与导出日志都写在应用私有目录，只经 FileProvider 给本机看，不上传。 */
object ReceiptFiles {
    fun dir(ctx: Context): File = File(ctx.filesDir, "receipts").also { it.mkdirs() }

    private fun safeName(value: String): String =
        value.replace(Regex("[^A-Za-z0-9._-]"), "_").ifBlank { "receipt" }

    fun exportLog(ctx: Context, serial: String, text: String): File =
        File(dir(ctx), "${safeName(serial)}.log").also { it.writeText(text, Charsets.UTF_8) }

    fun saveScan(ctx: Context, name: String, bitmap: Bitmap): String? {
        val file = File(dir(ctx), safeName(name))
        FileOutputStream(file).use {
            if (!bitmap.compress(Bitmap.CompressFormat.JPEG, 92, it)) return null
        }
        return uriFor(ctx, file)?.toString()
    }

    /** 把用户选中的原图字节原样复制进应用私有目录，之后查看附件不再依赖原相册授权。 */
    fun copyOriginal(ctx: Context, source: Uri, id: String): String? = runCatching {
        val mime = ctx.contentResolver.getType(source)?.lowercase(Locale.ROOT).orEmpty()
        val extension = when {
            mime.contains("png") -> "png"
            mime.contains("webp") -> "webp"
            mime.contains("gif") -> "gif"
            mime.contains("heic") || mime.contains("heif") -> "heic"
            else -> "jpg"
        }
        val file = File(dir(ctx), "source-${safeName(id)}.$extension")
        ctx.contentResolver.openInputStream(source)?.use { input ->
            FileOutputStream(file).use { output -> input.copyTo(output) }
        } ?: return null
        if (file.length() <= 0L) {
            file.delete()
            return null
        }
        uriFor(ctx, file)?.toString()
    }.getOrNull()

    fun createCapture(ctx: Context, id: String): Uri? {
        val file = File(dir(ctx), "capture-${safeName(id)}.jpg")
        return uriFor(ctx, file)
    }

    fun uriFor(ctx: Context, file: File): Uri? {
        val authority = PermProbe.fileProviderAuthority(ctx) ?: return null
        return runCatching { FileProvider.getUriForFile(ctx, authority, file) }.getOrNull()
    }

    fun deleteArtifacts(ctx: Context, attachmentUri: String) {
        if (!attachmentUri.startsWith("content://")) return
        runCatching {
            val uri = Uri.parse(attachmentUri)
            // 只删本应用 FileProvider 下的文件；MediaStore/SAF/其他 provider 原图绝不动。
            if (uri.authority != PermProbe.fileProviderAuthority(ctx)) return
            val segments = uri.pathSegments
            if (segments.size != 2 || segments[0] != "receipts") return
            val name = segments[1]
            if (name.isBlank() || name == "." || name == ".." || name.contains('/')) return
            File(dir(ctx), name).delete()
        }
    }
}
