package app.marguerite.phone.ui

import kotlin.math.min

/** 宽屏阅读轨阈值与宽度均为 dp 纯数值，便于 JVM 单测，不依赖 Compose/Android。 */
object ChatBreakpoints {
    const val WIDE_SCREEN_DP = 820
    const val READING_TRACK_DP = 760
}

data class ChatContentMetrics(
    val screenWidthDp: Int,
    val trackWidthDp: Int,
    val horizontalPaddingDp: Int,
) {
    /** LazyColumn 去掉自身水平 padding 后，消息内容实际可用的宽度。 */
    val listContentWidthDp: Int
        get() = (trackWidthDp - horizontalPaddingDp * 2).coerceAtLeast(0)
}

fun chatContentMetrics(screenWidthDp: Int): ChatContentMetrics {
    val width = screenWidthDp.coerceAtLeast(0)
    val wide = width >= ChatBreakpoints.WIDE_SCREEN_DP
    val track = if (wide) min(width, ChatBreakpoints.READING_TRACK_DP) else width
    val horizontal = when {
        wide -> 24
        width >= 600 -> 20
        else -> 12
    }
    return ChatContentMetrics(width, track, horizontal)
}

/**
 * 气泡只设最大宽度、不强制 fillMaxWidth：短消息仍按内容收缩，长消息最多占可用宽度。
 * 用户气泡略窄，给助手长代码/表格留出更多阅读空间。
 */
fun chatBubbleMaxWidthDp(availableWidthDp: Int, fromUser: Boolean): Int {
    val available = availableWidthDp.coerceAtLeast(0)
    val cap = when {
        fromUser && available >= 600 -> 620
        !fromUser && available >= 600 -> 680
        else -> 560
    }
    val fraction = if (fromUser) 0.86f else 1f
    return min(cap, (available * fraction).toInt()).coerceAtMost(available)
}

data class ChatListItems(
    val showEmptyGuide: Boolean,
    val showOverview: Boolean,
    val messageRows: Int,
    val streaming: Boolean,
    val failed: Boolean = false,
) {
    val headerCount: Int get() = (if (showEmptyGuide) 1 else 0) + if (showOverview) 1 else 0
    val streamingCount: Int get() = if (streaming) 1 else 0
    val failedCount: Int get() = if (failed) 1 else 0
    val trailingCount: Int get() = streamingCount + failedCount
    val count: Int get() = headerCount + messageRows + trailingCount
    val lastIndex: Int get() = (count - 1).coerceAtLeast(0)
}

fun chatListItems(
    isEmptySession: Boolean,
    overviewInConversation: Boolean,
    messageRows: Int,
    streaming: Boolean,
    overviewDismissedInEmpty: Boolean = false,
    failed: Boolean = false,
): ChatListItems = ChatListItems(
    showEmptyGuide = isEmptySession,
    showOverview = (isEmptySession && !overviewDismissedInEmpty) || overviewInConversation,
    messageRows = messageRows.coerceAtLeast(0),
    streaming = streaming,
    failed = failed,
)

data class ChatDayStableKey(val label: String, val occurrence: Int)

/** 消息尚无持久化 id；角色 + 时间在追加时稳定，同时间消息再用序号消歧。 */
data class ChatMessageStableKey(
    val role: String,
    val time: Long,
    val textHash: Int,
    val occurrence: Int,
)

/**
 * 为 chatRows 生成稳定 key。排序或追加新消息时，已有消息的 key 不变；
 * 完全相同的两条消息以 occurrence 区分，不会因 key 重复导致 LazyColumn 崩溃。
 */
fun chatRowStableKeys(rows: List<ChatRow>): List<Any> {
    val occurrences = HashMap<String, Int>()
    return rows.map { row ->
        when (row) {
            is ChatRow.Day -> {
                val base = "day:${row.label}"
                val index = occurrences[base] ?: 0
                occurrences[base] = index + 1
                ChatDayStableKey(row.label, index)
            }
            is ChatRow.Msg -> {
                val m = row.m
                val base = "message:${m.role}:${m.time}:${m.text.hashCode()}"
                val index = occurrences[base] ?: 0
                occurrences[base] = index + 1
                ChatMessageStableKey(m.role, m.time, m.text.hashCode(), index)
            }
        }
    }
}

/**
 * 自动跟随只由两类事件改变：用户开始拖动时暂停；滚动到真正的列表末端后恢复。
 * 程序化 animateScrollToItem 不经过 DragInteraction，因此不会把自己误判成用户上翻。
 */
object ChatFollowPolicy {
    fun afterUserDragStart(): Boolean = false

    fun afterLayout(atListEnd: Boolean, following: Boolean): Boolean =
        if (atListEnd) true else following

    fun shouldRevealNewContent(following: Boolean, itemCount: Int): Boolean =
        following && itemCount > 0
}

sealed class ChatTextBlock {
    data class Body(val text: String) : ChatTextBlock()
    data class Code(val text: String, val language: String?) : ChatTextBlock()
    data class Table(val text: String) : ChatTextBlock()
}

private val TABLE_CELL_SEPARATOR = Regex(":?-{3,}:?")

private fun isTableSeparator(line: String): Boolean {
    val trimmed = line.trim()
    if (!trimmed.contains('|')) return false
    val cells = trimmed.trim('|').split('|').map { it.trim() }
    return cells.size >= 2 && cells.all { TABLE_CELL_SEPARATOR.matches(it) }
}

/**
 * 只把 fenced code 与 Markdown 表格从普通正文里分出来，便于横向滚动；
 * 普通段落仍由 Compose 自动换行。未闭合代码栅栏按原文保留，不吞掉用户内容。
 */
fun chatTextBlocks(text: String): List<ChatTextBlock> {
    if (text.isEmpty()) return listOf(ChatTextBlock.Body(""))
    val lines = text.lines()
    val out = ArrayList<ChatTextBlock>()
    val normal = StringBuilder()

    fun flushNormal() {
        if (normal.isNotEmpty()) {
            out.add(ChatTextBlock.Body(normal.toString()))
            normal.setLength(0)
        }
    }

    var i = 0
    while (i < lines.size) {
        val line = lines[i]
        val fence = line.trimStart()
        if (fence.startsWith("```")) {
            var end = i + 1
            while (end < lines.size && !lines[end].trimStart().startsWith("```")) end++
            if (end == lines.size) {
                // 没有闭合：把栅栏前的正文和剩余原文合并保留，不提前拆块、不丢字。
                for (j in i until lines.size) {
                    if (normal.isNotEmpty()) normal.append('\n')
                    normal.append(lines[j])
                }
                i = lines.size
                continue
            }
            flushNormal()
            val language = fence.removePrefix("```").trim().ifBlank { null }
            val code = lines.subList(i + 1, end).joinToString("\n")
            out.add(ChatTextBlock.Code(code, language))
            i = end + 1
            continue
        }
        if (i + 1 < lines.size && line.contains('|') && isTableSeparator(lines[i + 1])) {
            flushNormal()
            val table = ArrayList<String>()
            table.add(line)
            table.add(lines[i + 1])
            i += 2
            while (i < lines.size && lines[i].isNotBlank() && lines[i].contains('|')) {
                table.add(lines[i])
                i++
            }
            out.add(ChatTextBlock.Table(table.joinToString("\n")))
            continue
        }
        if (normal.isNotEmpty()) normal.append('\n')
        normal.append(line)
        i++
    }
    flushNormal()
    return out
}
