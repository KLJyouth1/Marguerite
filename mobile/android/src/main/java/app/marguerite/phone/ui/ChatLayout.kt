package app.marguerite.phone.ui

import kotlin.math.min

/** 宽屏阅读轨阈值与宽度均为 dp 纯数值，便于 JVM 单测，不依赖 Compose/Android。 */
object ChatBreakpoints {
    const val WIDE_SCREEN_DP = 820
    const val READING_TRACK_DP = 760
}

// ── 会话页重做（2026-12-13）：边距 / 气泡 / 操作行全部走可测的纯策略 ───────────────
//
// 现状八条「局促」约束里，与排版数值直接相关的三条（阅读轨 12dp 边距、气泡 560dp/0.86 上限、
// 每条消息固定 4 段含 48dp 操作行）在这里被拆成三组纯函数，Compose 侧只负责按读数取令牌：
//   · chatLayoutMetrics —— 边距对齐 Theme.kt 的 Space 栅格（窄屏 SpaceLg / 宽屏 SpaceXl）；
//   · chatBubbleWidthDp —— 窄屏不溢出（永不超过可用宽）、宽屏不过度拉伸（620 / 680 封顶）；
//   · chatMessageActions —— 操作行按需出现（最新一条自动显示；历史消息点选 / 长按后展开）。
// 旧的 chatContentMetrics / chatBubbleMaxWidthDp（12 / 20 / 24 边距 + 560 上限 + 0.86 用户气泡挤压）
// 已随本次重做删除：它们不再被生产代码调用，留着只会让测试钉住死代码、给出假保障。

/** 会话页边距：窄屏 16dp（SpaceLg）、宽屏 24dp（SpaceXl），都是 Theme.kt 的间距令牌档位。 */
object ChatGutter {
    const val PHONE_DP = 16
    const val WIDE_DP = 24
}

data class ChatLayoutMetrics(
    val screenWidthDp: Int,
    val trackWidthDp: Int,
    val gutterDp: Int,
) {
    /** 列表去掉左右边距后，消息内容实际可用的宽度。 */
    val listContentWidthDp: Int
        get() = (trackWidthDp - gutterDp * 2).coerceAtLeast(0)
}

/** 阅读轨：宽屏封顶 760dp 并居中，窄屏用满屏宽；左右边距取 [ChatGutter] 的令牌档位。 */
fun chatLayoutMetrics(screenWidthDp: Int): ChatLayoutMetrics {
    val width = screenWidthDp.coerceAtLeast(0)
    val wide = width >= ChatBreakpoints.WIDE_SCREEN_DP
    val track = if (wide) min(width, ChatBreakpoints.READING_TRACK_DP) else width
    val gutter = if (wide) ChatGutter.WIDE_DP else ChatGutter.PHONE_DP
    return ChatLayoutMetrics(width, track, gutter)
}

/** 宽屏气泡封顶：用户 620dp、助理 680dp——长行不至于横向拉满整条阅读轨。 */
object ChatBubbleCap {
    const val USER_DP = 620
    const val ASSISTANT_DP = 680
}

/**
 * 气泡最大宽度：窄屏不溢出（结果永不超过可用宽，0 宽得 0），宽屏不过度拉伸（按角色封顶）。
 * 用户气泡靠右对齐与配色区分，不再吃掉 14% 宽度（旧实现的 0.86 挤压已随旧函数删除）。
 */
fun chatBubbleWidthDp(availableWidthDp: Int, fromUser: Boolean): Int {
    val available = availableWidthDp.coerceAtLeast(0)
    val cap = if (fromUser) ChatBubbleCap.USER_DP else ChatBubbleCap.ASSISTANT_DP
    return min(cap, available)
}

/** rows 里最后一条消息的下标；没有消息行时为 -1。 */
fun chatLastMessageIndex(rows: List<ChatRow>): Int = rows.indexOfLast { it is ChatRow.Msg }

/**
 * 一条消息的操作行是否占位。
 *
 * 旧布局每条消息固定 4 段（名称行 / 气泡 / meta chip / 48dp 操作行），操作行是最大的纵向成本。
 * 现在**按需展开**而不是砍能力：
 *  · 最新一条且确有可执行动作时自动显示；
 *  · 历史消息不占位，但点选 / 长按该条后展开，复制 / 重发 / 删会话三项能力一条不少。
 */
data class ChatMessageActions(
    val showRow: Boolean,
    val canCopy: Boolean,
    val canResend: Boolean,
    val canDelete: Boolean,
) {
    val actionCount: Int
        get() = (if (canCopy) 1 else 0) + (if (canResend) 1 else 0) + (if (canDelete) 1 else 0)
}

fun chatMessageActions(
    role: String,
    isLastMessage: Boolean,
    turnRunning: Boolean,
    hasText: Boolean,
    failureCardPending: Boolean = false,
    selected: Boolean = false,
): ChatMessageActions {
    val canCopy = hasText
    // 失败轮的「重试本轮 / 核对后重发」由 FailedTurnBubble 独占：桌面已接受本轮（accepted）时
    // 绝不能在消息行里再给一个盲目重发入口，所以失败卡在场时消息行不再出现重发。
    val canResend = role == "user" && !turnRunning && !failureCardPending
    val showRow = (isLastMessage || selected) && (canCopy || canResend)
    return ChatMessageActions(
        showRow = showRow,
        canCopy = showRow && canCopy,
        canResend = showRow && canResend,
        canDelete = showRow,
    )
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
