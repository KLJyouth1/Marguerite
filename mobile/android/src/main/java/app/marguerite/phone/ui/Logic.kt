package app.marguerite.phone.ui

import app.marguerite.phone.Evidence
import app.marguerite.phone.MemoryItem
import app.marguerite.phone.Message
import app.marguerite.phone.Status
import app.marguerite.phone.Task
import app.marguerite.phone.Trust
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter

// 纯逻辑（不碰 Compose / Android），放在单独文件里方便 JVM 单测（src/test）。

/** 「安静雏菊」的一瓣。lit = 今天需要你亲自看一眼。 */
data class PetalState(
    val key: String,
    val label: String,
    val count: Int,
    val lit: Boolean,
    val route: Route?,
    val line: String,
)

/** 六瓣各盯一件真实的事：到期 / 进行 / 待核验 / 日程 / 桌面 / 灵感。纯函数。 */
fun attentionOf(
    tasks: List<Task>,
    evidence: List<Evidence>,
    ideas: List<MemoryItem>,
    calendarToday: Int,
    desktopActive: Boolean,
    nowMs: Long,
): List<PetalState> {
    val zone = ZoneId.systemDefault()
    val start = Instant.ofEpochMilli(nowMs).atZone(zone).toLocalDate().atStartOfDay(zone).toInstant().toEpochMilli()
    val end = start + 86_400_000L
    val open = tasks.filter { it.status != Status.DONE }
    val due = open.filter { it.due > 0 && it.due < end }
    val overdue = due.count { it.due < nowMs }
    val doing = open.filter { it.status == Status.DOING }
    val check = evidence.filter { it.trust == Trust.CHECK }
    val weekAgo = nowMs - 7 * 86_400_000L
    val spark = ideas.filter { it.tag == "灵感" && it.created >= weekAgo }
    return listOf(
        PetalState("due", "到期", due.size, due.isNotEmpty(), Route.Tasks, if (overdue > 0) "$overdue 件已逾期" else if (due.isNotEmpty()) "今天到期" else "今天没有到期"),
        PetalState("doing", "进行", doing.size, doing.isNotEmpty(), Route.Tasks, if (doing.isEmpty()) "没有在跑的" else "正在做"),
        PetalState("check", "待核验", check.size, check.isNotEmpty(), Route.Evidence, if (check.isEmpty()) "都核过了" else "核过才算数"),
        PetalState("agenda", "日程", calendarToday, calendarToday > 0, Route.Life, if (calendarToday > 0) "今天有安排" else "授权后显示"),
        PetalState("desktop", "桌面", if (desktopActive) 1 else 0, desktopActive, Route.Pairing, if (desktopActive) "桌面在跑任务" else "未连接"),
        PetalState("spark", "灵感", spark.size, spark.isNotEmpty(), Route.MemoryAll(), if (spark.isEmpty()) "" else "还没变成任务"),
    )
}

sealed class ChatRow {
    data class Day(val label: String) : ChatRow()
    data class Msg(val m: Message) : ChatRow()
}

/** 把消息按本地自然日切开，每天第一条前面插一个日期分隔。 */
fun chatRows(messages: List<Message>, nowMs: Long): List<ChatRow> {
    val out = ArrayList<ChatRow>()
    var prevDay = ""
    val zone = ZoneId.systemDefault()
    messages.sortedBy { it.time }.forEach { m ->
        val d = Instant.ofEpochMilli(m.time).atZone(zone).toLocalDate().toString()
        if (d != prevDay) { prevDay = d; out.add(ChatRow.Day(dayLabel(m.time, nowMs))) }
        out.add(ChatRow.Msg(m))
    }
    return out
}

private val WEEKDAYS = listOf("周一", "周二", "周三", "周四", "周五", "周六", "周日")

/** 本地自然日标签：今天 / 昨天 / 「11月29日 周日」。 */
fun dayLabel(ms: Long, nowMs: Long): String {
    val zone = ZoneId.systemDefault()
    val day = Instant.ofEpochMilli(ms).atZone(zone).toLocalDate()
    val today = Instant.ofEpochMilli(nowMs).atZone(zone).toLocalDate()
    if (day == today) return "今天"
    if (day == today.minusDays(1)) return "昨天"
    val date = day.format(DateTimeFormatter.ofPattern(if (day.year == today.year) "M月d日" else "yyyy年M月d日"))
    return "$date ${WEEKDAYS[day.dayOfWeek.value - 1]}"
}

/** 晨昏：清晨 / 午后 / 傍晚 / 夜。 */
enum class DayPhase { DAWN, NOON, DUSK, NIGHT }

fun dayPhase(nowMs: Long): DayPhase {
    val h = Instant.ofEpochMilli(nowMs).atZone(ZoneId.systemDefault()).hour
    return when {
        h < 5 || h >= 21 -> DayPhase.NIGHT
        h < 10 -> DayPhase.DAWN
        h < 16 -> DayPhase.NOON
        else -> DayPhase.DUSK
    }
}
