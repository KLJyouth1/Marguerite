package app.marguerite.phone.video

import app.marguerite.phone.data.ReceiptEntity
import app.marguerite.phone.data.ReceiptFilter
import app.marguerite.phone.data.ReceiptLineEntity
import app.marguerite.phone.data.ReceiptStore
import app.marguerite.phone.data.ReceiptText

/** 视频调研的采集方式。单帧只处理用户明确要求的一屏；批量处理变化后的屏幕文字。 */
enum class VideoCaptureMode(val label: String) {
    SINGLE("单帧识别"),
    BATCH("批量变化帧"),
}

/**
 * 采集节流器。所有进入 OCR 的帧都必须经过这里，最小间隔不允许低于 1000ms，
 * 因此最快也不会超过 1 帧/秒。时间由调用方注入，单测不需要等待真实时钟。
 */
class CaptureThrottle(private val minIntervalMs: Long = 1000L) {
    init {
        require(minIntervalMs >= 1000L) { "视频调研的采集间隔不得低于 1000ms" }
    }

    private var lastCapturedAt: Long? = null

    fun due(nowMs: Long): Boolean {
        val last = lastCapturedAt ?: return true
        return nowMs - last >= minIntervalMs
    }

    fun remainingMs(nowMs: Long): Long {
        val last = lastCapturedAt ?: return 0L
        return (minIntervalMs - (nowMs - last)).coerceAtLeast(0L)
    }

    /** 无论识别成功与否都登记本次尝试，避免失败后以高频重试。 */
    fun markCaptured(nowMs: Long) {
        lastCapturedAt = nowMs
    }
}

data class SceneDifference(
    val meanLumaDelta: Float,
    val changedCellRatio: Float,
)

/**
 * 画面变化检测：把屏幕中心采样成 24×24 灰度格，比较平均亮度差与变化格占比。
 * 这是低成本的预筛，不理解画面语义；局部文字变化也能靠变化格占比被发现。
 */
object SceneChange {
    const val GRID = 24
    private const val PIXEL_DELTA = 18
    private const val MEAN_THRESHOLD = 1.5f
    private const val CHANGED_RATIO_THRESHOLD = 0.03f

    fun sampleLuma(pixels: IntArray, width: Int, height: Int, grid: Int = GRID): ByteArray {
        require(width > 0 && height > 0 && grid > 0) { "采样尺寸必须为正数" }
        require(pixels.size >= width * height) { "像素数组小于画面尺寸" }
        val out = ByteArray(grid * grid)
        var index = 0
        for (gy in 0 until grid) {
            val y = ((gy + 0.5f) * height / grid).toInt().coerceIn(0, height - 1)
            for (gx in 0 until grid) {
                val x = ((gx + 0.5f) * width / grid).toInt().coerceIn(0, width - 1)
                val color = pixels[y * width + x]
                val red = (color shr 16) and 0xFF
                val green = (color shr 8) and 0xFF
                val blue = color and 0xFF
                val luma = (red * 0.299f + green * 0.587f + blue * 0.114f).toInt()
                out[index++] = luma.coerceIn(0, 255).toByte()
            }
        }
        return out
    }

    fun compare(previous: ByteArray, current: ByteArray): SceneDifference {
        require(previous.size == current.size && previous.isNotEmpty()) { "两帧采样尺寸不一致" }
        var total = 0L
        var changed = 0
        for (i in previous.indices) {
            val before = previous[i].toInt() and 0xFF
            val after = current[i].toInt() and 0xFF
            val delta = kotlin.math.abs(before - after)
            total += delta
            if (delta >= PIXEL_DELTA) changed++
        }
        return SceneDifference(
            meanLumaDelta = total.toFloat() / previous.size,
            changedCellRatio = changed.toFloat() / previous.size,
        )
    }

    fun isChanged(previous: ByteArray?, current: ByteArray): Boolean {
        if (previous == null) return true
        val diff = compare(previous, current)
        return diff.meanLumaDelta >= MEAN_THRESHOLD ||
            diff.changedCellRatio >= CHANGED_RATIO_THRESHOLD
    }

    /** 测试与纯逻辑采样共用的灰度像素打包；生产代码使用 Android ARGB_8888。 */
    fun packGray(value: Int): Int {
        val safe = value.coerceIn(0, 255)
        return (0xFF shl 24) or (safe shl 16) or (safe shl 8) or safe
    }
}

/** 跨帧 OCR 去重：只比较去掉空白后的文字，不保存任何识别内容到本类之外。 */
class OcrFrameDeduplicator(private val maxEntries: Int = 128) {
    init {
        require(maxEntries > 0) { "去重容量必须为正数" }
    }

    private val seen = LinkedHashSet<String>()

    /** true 表示空文本或已经出现过；新文本会被登记。 */
    fun isDuplicate(rawText: String): Boolean {
        val key = keyOf(rawText)
        if (key.isEmpty()) return true
        if (!seen.add(key)) return true
        while (seen.size > maxEntries) {
            val iterator = seen.iterator()
            if (iterator.hasNext()) {
                iterator.next()
                iterator.remove()
            }
        }
        return false
    }

    /** OCR 成功但附件/数据库失败时撤回登记，允许下一帧重试同一内容。 */
    fun forget(rawText: String) {
        seen.remove(keyOf(rawText))
    }

    private fun keyOf(rawText: String): String = rawText.replace(Regex("\\s+"), "").trim()
}

/**
 * 敏感内容阻断。只返回原因类别，绝不回传命中的原文或数字，避免二次泄露。
 * 命中后调用方不得保存 OCR 原文、结构化行或截图附件。
 */
object SensitiveGuard {
    private data class Rule(val label: String, val regex: Regex)

    private val rules = listOf(
        Rule(
            "密码/口令",
            Regex(
                "(?:请输入|输入|填写|设置|重置|修改|忘记|验证).{0,8}密码|" +
                    "(?:支付|登录|交易|开机)密码|密码\\s*[:：=]|密码(?:输入框|错误|不正确)|" +
                    "password\\s*[:：=]|enter\\s+(?:your\\s+)?password",
                RegexOption.IGNORE_CASE,
            ),
        ),
        Rule(
            "短信/动态验证码",
            Regex(
                "(?:请输入|输入|填写).{0,8}验证码|验证码\\s*[:：=]?\\s*\\d{4,8}|验证码(?:错误|不正确|输入框)",
                RegexOption.IGNORE_CASE,
            ),
        ),
        Rule(
            "银行卡/支付账号",
            Regex(
                "(?:银行卡号|储蓄卡卡号|信用卡卡号|银行账号|支付账号|收款账号|卡号|账号)" +
                    "\\s*[:：=]?\\s*\\d{12,19}|(?<!\\d)\\d{16,19}(?!\\d)",
                RegexOption.IGNORE_CASE,
            ),
        ),
        Rule(
            "身份证号",
            Regex("(?<!\\d)\\d{6}(?:19|20)\\d{2}(?:0[1-9]|1[0-2])(?:0[1-9]|[12]\\d|3[01])\\d{3}[\\dXx](?!\\d)"),
        ),
        Rule(
            "手机号",
            Regex("(?:手机号|手机号码|联系电话)\\s*[:：=]?\\s*1[3-9]\\d{9}|(?<!\\d)1[3-9]\\d{9}(?!\\d)"),
        ),
        Rule(
            "卡片安全码",
            Regex("(?:CVV|CVC|安全码)\\s*[:：=]?\\s*\\d{3,4}", RegexOption.IGNORE_CASE),
        ),
    )

    fun inspect(rawText: String): List<String> {
        if (rawText.isBlank()) return emptyList()
        val compact = rawText.replace(Regex("[\\s\\u3000]+"), "")
        val candidates = listOf(rawText, compact)
        return rules.mapNotNull { rule ->
            if (candidates.any { rule.regex.containsMatchIn(it) }) rule.label else null
        }.distinct()
    }
}

data class VideoNote(
    val title: String,
    val points: List<String>,
    val steps: List<String>,
    val numbers: List<String>,
    val actions: List<String>,
    val rawText: String,
    val confidence: Float,
)

/** 本地文字整理：只归纳 OCR 确实识别到的句子，不补写视频语音、剧情或结论。 */
object VideoNoteExtractor {
    private const val MAX_ITEMS = 8
    private val whitespace = Regex("\\s+")
    private val leadingBullet = Regex("^[•·▪●\\-—_]+\\s*")
    private val timeOnly = Regex("^\\d{1,2}:\\d{2}(?::\\d{2})?$")
    private val step = Regex(
        "^(?:步骤\\s*[一二三四五六七八九十\\d]+|第\\s*[一二三四五六七八九十\\d]+\\s*步|" +
            "[1-9]\\d*[.、)]|首先|然后|接着|随后|最后)",
    )
    private val action = Regex(
        "建议|需要|记得|务必|应当|应该|可以|别忘了|注意|避免|不要|点击|选择|打开|输入|提交|确认|购买|下单",
    )
    private val uiNoise = setOf(
        "首页", "朋友", "消息", "我", "推荐", "关注", "点赞", "评论", "分享", "收藏", "搜索",
        "返回", "更多", "直播", "同城", "商城", "购物车", "登录", "注册", "跳过", "广告",
        "作者", "标题", "原声", "音乐", "合拍", "拍同款", "不感兴趣", "举报",
    )

    fun extract(rawText: String, ocrLines: List<String> = rawText.lines()): VideoNote {
        val points = ArrayList<String>()
        val steps = ArrayList<String>()
        val numbers = ArrayList<String>()
        val actions = ArrayList<String>()
        val seen = HashSet<String>()
        var firstContent: String? = null

        for (source in ocrLines) {
            val line = clean(source) ?: continue
            if (!seen.add(line)) continue
            if (firstContent == null) firstContent = line
            when {
                step.containsMatchIn(line) -> steps += line
                line.any { it.isDigit() } -> numbers += line
                action.containsMatchIn(line) -> actions += line
                else -> points += line
            }
        }

        val title = firstContent?.take(28) ?: "屏幕文字要点"
        return VideoNote(
            title = title,
            points = points.take(MAX_ITEMS),
            steps = steps.take(MAX_ITEMS),
            numbers = numbers.take(MAX_ITEMS),
            actions = actions.take(MAX_ITEMS),
            rawText = rawText,
            confidence = -1f,
        )
    }

    private fun clean(source: String): String? {
        var line = source.replace(whitespace, " ").trim()
        line = leadingBullet.replace(line, "").trim()
        if (line.length < 2 || timeOnly.matches(line)) return null
        if (line in uiNoise) return null
        if (line.none { it.isLetterOrDigit() }) return null
        return if (line.length > 160) line.take(160) + "…" else line
    }
}

/** 视频要点到 A2 存单公开实体的映射；编号留空，由 ReceiptStore 在事务内分配。 */
object VideoReceipts {
    const val TAG = "视频调研"
    const val FALLBACK_TAG = "视频调研降级"
    private val sectionLabels = listOf("要点", "步骤", "数字", "行动")

    /**
     * 视频页的权威计数口径：投屏单的 sourceApp 是 [TAG]；相册/截图降级单保留其真实
     * sourceApp（与普通存单库导入相同），只能凭写入时的精确标签 [FALLBACK_TAG] 识别。
     * 同一单若同时命中两个条件，按主键去重，不能在并集里计两次。
     */
    fun researchReceipts(store: ReceiptStore): List<ReceiptEntity> {
        val projected = store.query(ReceiptFilter(source = TAG))
        val fallback = store.query(ReceiptFilter(tag = FALLBACK_TAG))
        return (projected + fallback).distinctBy { it.id }
    }

    sealed interface Result {
        data class Saved(val entity: ReceiptEntity, val lines: List<ReceiptLineEntity>) : Result
        data class Blocked(val reasons: List<String>) : Result
        data object Empty : Result
    }

    fun build(
        id: String,
        createdAt: Long,
        sessionId: String,
        mode: VideoCaptureMode,
        device: String,
        rawText: String,
        ocrLines: List<String>,
        ocrConfidence: Float,
        attachmentUri: String,
    ): Result {
        if (rawText.isBlank()) return Result.Empty
        val blocked = SensitiveGuard.inspect(rawText)
        if (blocked.isNotEmpty()) return Result.Blocked(blocked)

        val extracted = VideoNoteExtractor.extract(rawText, ocrLines)
        val note = extracted.copy(confidence = ocrConfidence)
        val rows = ArrayList<Pair<String, String>>()
        note.points.forEach { rows += "要点" to it }
        note.steps.forEach { rows += "步骤" to it }
        note.numbers.forEach { rows += "数字" to it }
        note.actions.forEach { rows += "行动" to it }
        rows += "采集方式" to mode.label
        rows += "会话" to sessionId
        val flat = rawText.replace(whitespace, " ").trim()
        rows += "原文摘要" to if (flat.length > 160) flat.take(160) + "…" else flat

        val lines = rows.mapIndexed { index, pair ->
            ReceiptLineEntity(
                receiptId = id,
                idx = index + 1,
                label = pair.first,
                value = pair.second,
            )
        }
        // fieldHits 表示四类分区中有内容的分区数；fieldTotal 固定为这四类。
        val sectionCounts = listOf(note.points, note.steps, note.numbers, note.actions)
        val receipt = ReceiptEntity(
            id = id,
            serial = "",
            createdAt = createdAt,
            sourceApp = TAG,
            device = device,
            title = note.title,
            ocrConfidence = ocrConfidence,
            fieldHits = sectionCounts.count { it.isNotEmpty() },
            fieldTotal = sectionLabels.size,
            tags = ReceiptText.normalizeTags(listOf(TAG, mode.label, "本机 OCR")),
            total = "—",
            contentHash = "",
            operator = "本机用户",
            rawText = rawText,
            attachmentUri = attachmentUri,
            sourceUri = null,
        )
        return Result.Saved(receipt, lines)
    }

    private val whitespace = Regex("\\s+")
}
