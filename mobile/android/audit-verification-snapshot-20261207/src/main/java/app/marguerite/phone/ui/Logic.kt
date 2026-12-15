package app.marguerite.phone.ui

import app.marguerite.phone.Evidence
import app.marguerite.phone.MemoryItem
import app.marguerite.phone.Message
import app.marguerite.phone.Status
import app.marguerite.phone.Task
import app.marguerite.phone.Trust
import app.marguerite.phone.fmtTime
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

// ── 首开仪式「晨光序章」（五幕时间轴）──────────────────────────────────────────
// 纯函数拆在这里，边界由 LogicTest 钉死；Ritual.kt 只负责按相位作画。

/** 首开仪式的五幕：云海苏醒 / 雏菊绽放 / 花瓣与光 / 承诺 / 抵达。 */
enum class RitualPhase { DAWN, AWAKEN, GREET, PROMISE, ARRIVE }

/**
 *  elapsedMs → 幕别。边界 0 / 3000 / 6500 / 9500 / 12500，总时长 13500ms：
 * [0, 3000) DAWN · [3000, 6500) AWAKEN · [6500, 9500) GREET · [9500, 12500) PROMISE · [12500, ∞) ARRIVE。
 */
fun ritualPhaseFor(elapsedMs: Long): RitualPhase = when {
    elapsedMs < 3_000L -> RitualPhase.DAWN
    elapsedMs < 6_500L -> RitualPhase.AWAKEN
    elapsedMs < 9_500L -> RitualPhase.GREET
    elapsedMs < 12_500L -> RitualPhase.PROMISE
    else -> RitualPhase.ARRIVE
}

// ── 首页快捷区「工作台与账户」入口表（#13 / ACCEPTANCE C-2 · C-4 修复）────────────
//
// 1.3.0 四支柱 IA 把底栏第 5 格从「我的」换成 Mallow 之后，Route.Me 全仓没有一处 nav.go，
// 连带 Profile 里的 Skills / MCP 目录 / 成果文件 / 生态商城一起变成孤儿页（页面与单测都真实，
// 但用户走不到）。这里把这批孤儿路由显式列成一张纯数据表：
// Home.kt 按它渲染瓷贴，LogicTest 钉住「四个孤儿目标一个都不能少」——漏一条就红。
// 底栏五支柱与四模式入口都不动，所以这是「补入口」，不是「改 IA」。

/** 一个首页快捷入口：key 给单测与图标映射用，label 是屏上文案。 */
data class QuickEntry(val key: String, val label: String, val route: Route)

/** 首页快捷区第二行（工作台与账户）：Me / Skills / MCP / 生活渠道，顺序即渲染顺序。 */
fun homeMoreEntries(): List<QuickEntry> = listOf(
    QuickEntry("me", "我的", Route.Me),
    QuickEntry("skills", "技能与 MCP", Route.Skills),
    QuickEntry("mcp", "MCP 服务器", Route.Mcp),
    QuickEntry("life", "生活渠道", Route.Life),
)

/** 孤儿路由的收口清单：单测拿它和 [homeMoreEntries] 对账，不接受「以后再补」。 */
val orphanRoutesToBridge: List<String> = listOf("me", "skills", "mcp", "life")

// ── 今日概览（对话页的概览卡 / 详情弹窗 / 下载文件共用）──────────────────────────

/** 今日概览的计数：全部来自本机台账，卡片、弹窗和导出文件读同一份。 */
data class OverviewCounts(val done: Int, val open: Int, val check: Int, val memories: Int)

fun overviewCounts(tasks: List<Task>, evidence: List<Evidence>, memories: List<MemoryItem>): OverviewCounts = OverviewCounts(
    done = tasks.count { it.status == Status.DONE },
    open = tasks.count { it.status != Status.DONE },
    check = evidence.count { it.trust == Trust.CHECK },
    memories = memories.size,
)

/** 导出文件名，例如「Marguerite-今日概览-1202-1520.md」。 */
fun overviewFileName(nowMs: Long): String = "Marguerite-今日概览-" + fmtTime(nowMs, "MMdd-HHmm") + ".md"

/** 今日概览导出为 Markdown。没有条目的分段写「（暂无）」，不补造内容。 */
fun overviewMarkdown(tasks: List<Task>, evidence: List<Evidence>, memories: List<MemoryItem>, nowMs: Long): String {
    val c = overviewCounts(tasks, evidence, memories)
    val oneLine = { s: String -> s.replace('\n', ' ').replace('\r', ' ') }
    fun section(builder: StringBuilder, title: String, items: List<String>) {
        builder.appendLine("## $title").appendLine()
        (if (items.isEmpty()) listOf("（暂无）") else items).forEach { builder.appendLine(it) }
        builder.appendLine()
    }
    return buildString {
        appendLine("# 今日概览").appendLine()
        appendLine("生成于 ${fmtTime(nowMs, "yyyy年M月d日 HH:mm")} · 数据来自 Marguerite 手机端的本机台账。").appendLine()
        appendLine("## 计数").appendLine()
        appendLine("- 已完成任务：${c.done} 件")
        appendLine("- 未完成任务：${c.open} 件")
        appendLine("- 待核验证据：${c.check} 条")
        appendLine("- 记忆：${c.memories} 条")
        appendLine()
        section(this, "待核验证据", evidence.filter { it.trust == Trust.CHECK }.sortedBy { it.created }.map { "- ${oneLine(it.title)}（${it.kind}）" })
        section(this, "未完成任务", tasks.filter { it.status != Status.DONE }.sortedWith(compareBy({ it.due <= 0 }, { it.due }))
            .map { "- ${oneLine(it.title)}" + if (it.due > 0) " · 截止 ${fmtTime(it.due, "M月d日 HH:mm")}" else "" })
        section(this, "已完成任务", tasks.filter { it.status == Status.DONE }.sortedByDescending { it.created }.map { "- ${oneLine(it.title)}" })
        section(this, "最近记住的", memories.sortedByDescending { it.created }.take(20).map { "- ${oneLine(it.text)}（${it.tag}）" })
    }
}
