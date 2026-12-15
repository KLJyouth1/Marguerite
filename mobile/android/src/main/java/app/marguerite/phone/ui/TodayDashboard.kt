package app.marguerite.phone.ui

import android.content.Context
import android.content.SharedPreferences
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.FactCheck
import androidx.compose.material.icons.rounded.AddTask
import androidx.compose.material.icons.rounded.EditNote
import androidx.compose.material.icons.rounded.Forum
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material.icons.rounded.Tune
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilterChip
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.semantics.progressBarRangeInfo
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import app.marguerite.phone.AppModel
import app.marguerite.phone.CloudStatus
import app.marguerite.phone.CloudUsageHttp
import app.marguerite.phone.DesktopReadFailure
import app.marguerite.phone.DesktopSessionsSnapshot
import app.marguerite.phone.Life
import app.marguerite.phone.MemoryItem
import app.marguerite.phone.OfficialAccount
import app.marguerite.phone.RpcPhase
import app.marguerite.phone.Status
import app.marguerite.phone.Task
import app.marguerite.phone.UsageApi
import app.marguerite.phone.UsageLedger
import app.marguerite.phone.desktopSessionsVisible
import app.marguerite.phone.fmtTime
import app.marguerite.phone.label
import app.marguerite.phone.now
import app.marguerite.phone.reminders.ReminderStore
import kotlinx.coroutines.launch
import org.json.JSONArray

// ─────────────────────────────────────────────────────────────────────────────
// Today 仪表盘（S1 · 聚合化 / 可视化 / 图形化 / 个性化）
//
// 架构纪律（对应规格 §三）：
//  1. 数据层只读真源：任务/记忆来自 AppModel 本机台账；日程来自授权后的系统日历；
//     提醒来自 A4 本机台账；消耗来自官网 `/api/v1/account/usage`；桌面会话来自桌面网关
//     `sessions.list` 的只读回读。这里不产生任何新数据源，也不缓存「看起来像」的数。
//  2. 领域层用可判定的联合类型表达状态：[DashState] 的 Loading / Ready / Empty / Unavailable。
//     「不可得」是独立状态，既不是 Empty 也不是 0 —— 不可得一律写原因，绝不补 0。
//  3. 呈现层只消费领域状态：空态 / 未知态 / 读取态统一走 [DashStateBlock]，页面不自行拼装。
//  4. 个性化层（面板显隐 + 两档密度）只影响呈现，不改数据。
//
// 诚实性铁律：任何不可得的量必须显示「未知」类文案。未登录 → 消耗写「需要重新登录」；
// 未配对 → 桌面会话写「未配对」；日历未授权 → 日程写「还没授权日历」而不是「今天没有日程」。
// ─────────────────────────────────────────────────────────────────────────────

/** 仪表盘面板。wide = 占满一行；calm = 「平静概览」档保留的大卡。 */
enum class TodayPanel(val label: String, val wide: Boolean, val calm: Boolean) {
    TIMELINE("日程与提醒", wide = true, calm = false),
    TILES("计数瓦片", wide = true, calm = true),
    UP_NEXT("Up next", wide = false, calm = true),
    COMPLETION("任务完成环", wide = false, calm = true),
    DONE("已完成", wide = false, calm = true),
    QUICK("快捷动作", wide = true, calm = false),
}

/** 两档密度：平静概览（少量大卡）↔ 全部面板（完整网格）。 */
enum class DashboardDensity(val label: String) { CALM("平静概览"), FULL("全部面板") }

/** 面板显隐 + 密度档位；只影响呈现，不改任何数据。 */
data class DashboardPrefsState(
    val hidden: Set<TodayPanel> = DashboardPrefs.DEFAULT_HIDDEN,
    val density: DashboardDensity = DashboardDensity.FULL,
)

/** 面板显隐与密度的持久化（SharedPreferences，与 AppModel.prefs 同一个文件）。 */
object DashboardPrefs {
    const val KEY_HIDDEN = "dashboard.hidden.v1"
    const val KEY_DENSITY = "dashboard.density.v1"

    /**
     * 默认隐藏「快捷动作」：页面下方已有一张固定的快捷动作卡，重复渲染同一组按钮没有意义；
     * 需要把它置顶时在设置里打开即可（默认显隐只是呈现选择，不删任何能力）。
     */
    val DEFAULT_HIDDEN: Set<TodayPanel> = setOf(TodayPanel.QUICK)

    fun load(prefs: SharedPreferences): DashboardPrefsState {
        val hidden = prefs.getStringSet(KEY_HIDDEN, null)
            ?.mapNotNull { name -> TodayPanel.entries.firstOrNull { it.name == name } }
            ?.toSet()
            ?: DEFAULT_HIDDEN
        val density = prefs.getString(KEY_DENSITY, null)
            ?.let { raw -> DashboardDensity.entries.firstOrNull { it.name == raw } }
            ?: DashboardDensity.FULL
        return DashboardPrefsState(hidden, density)
    }

    fun save(prefs: SharedPreferences, state: DashboardPrefsState) {
        prefs.edit()
            .putStringSet(KEY_HIDDEN, state.hidden.map { it.name }.toSet())
            .putString(KEY_DENSITY, state.density.name)
            .apply()
    }

    fun toggle(state: DashboardPrefsState, panel: TodayPanel): DashboardPrefsState =
        state.copy(hidden = if (panel in state.hidden) state.hidden - panel else state.hidden + panel)

    fun withDensity(state: DashboardPrefsState, density: DashboardDensity): DashboardPrefsState =
        state.copy(density = density)
}

// ---------- 布局（随可见面板数动态重排）----------

sealed interface DashRow {
    data class Wide(val panel: TodayPanel) : DashRow
    data class Two(val first: TodayPanel, val second: TodayPanel) : DashRow
}

/** 当前可见面板（稳定顺序 = 枚举声明顺序）。 */
fun visiblePanels(state: DashboardPrefsState): List<TodayPanel> =
    TodayPanel.entries.filter { it !in state.hidden }

/** 密度过滤后的面板：平静概览只保留少量大卡。 */
fun panelsFor(state: DashboardPrefsState): List<TodayPanel> =
    visiblePanels(state).filter { state.density == DashboardDensity.FULL || it.calm }

/**
 * 布局重排：全部面板档把窄面板两两并排（奇数个时最后一个占满一行），宽面板独占一行；
 * 平静概览档一律一张大卡一行。隐藏任一面板都会改变行结构 —— 这就是「动态重排」。
 */
fun dashboardRows(panels: List<TodayPanel>, density: DashboardDensity): List<DashRow> {
    val effective = panels.filter { density == DashboardDensity.FULL || it.calm }
    val rows = ArrayList<DashRow>()
    var pending: TodayPanel? = null
    effective.forEach { panel ->
        if (density == DashboardDensity.CALM || panel.wide) {
            pending?.let { rows += DashRow.Wide(it) }
            pending = null
            rows += DashRow.Wide(panel)
        } else if (pending == null) {
            pending = panel
        } else {
            val first = pending!!
            rows += DashRow.Two(first, panel)
            pending = null
        }
    }
    pending?.let { rows += DashRow.Wide(it) }
    return rows
}

fun dashboardRows(state: DashboardPrefsState): List<DashRow> = dashboardRows(visiblePanels(state), state.density)

// ---------- 领域状态（不可得是独立状态，不是 Empty、也不是 0）----------

enum class DashUnavailableKind { NOT_SIGNED_IN, NOT_PAIRED, NOT_AUTHORIZED, NOT_READ, NOT_RETURNED, FAILED }

sealed interface DashState<out T> {
    data object Loading : DashState<Nothing>
    data class Ready<T>(val value: T, val note: String = "") : DashState<T>
    /** 真的没有（来源可读、已授权、已回读）。 */
    data class Empty(val reason: String) : DashState<Nothing>
    /** 不可得：未登录 / 未配对 / 未授权 / 尚未读取 / 接口没给 / 读取失败。绝不补 0。 */
    data class Unavailable(val reason: String, val detail: String, val kind: DashUnavailableKind) : DashState<Nothing>
}

data class TileValue(val text: String, val note: String = "")

data class CompletionValue(val done: Int, val total: Int) {
    /** total > 0 才有意义；调用方必须先判 Empty（本层不产出「没有分母的 0%」）。 */
    val fraction: Float get() = if (total <= 0) 0f else done.toFloat() / total.toFloat()
}

/** Up next 倒计时环的口径：未来 24 小时内的逼近程度。 */
const val UP_NEXT_HORIZON_MS = 24L * 60L * 60L * 1000L

data class UpNextValue(val title: String, val atMs: Long, val msUntil: Long, val source: AgendaSource) {
    val fraction: Float get() = (1f - msUntil.toFloat() / UP_NEXT_HORIZON_MS.toFloat()).coerceIn(0f, 1f)
}

enum class AgendaSource(val label: String) { CALENDAR("日程"), REMINDER("提醒"), TASK("任务") }

/** 日历事件（由 Life.events 的真实读取映射而来）。 */
data class AgendaEntry(val title: String, val atMs: Long, val location: String? = null)

/** 本机提醒（由 ReminderStore 的真实台账映射而来）。 */
data class ReminderEntry(val id: String, val title: String, val nextFireMs: Long, val enabled: Boolean)

data class TimelineItem(val source: AgendaSource, val title: String, val atMs: Long, val note: String = "")

// ---------- 纯函数：三态构建（每一条都有 JVM 单测）----------

/** 任务瓦片：未完成数。没有任务时是 Empty，不是 0。 */
fun tasksTile(tasks: List<Task>): DashState<TileValue> {
    if (tasks.isEmpty()) return DashState.Empty("本机还没有任务；在会话里说「提醒我…」，或点「新建任务」。")
    val open = tasks.count { it.status != Status.DONE }
    return DashState.Ready(TileValue("$open", "未完成 $open · 共 ${tasks.size}"))
}

/** 记忆瓦片：本机记忆台账条数。 */
fun memoriesTile(memories: List<MemoryItem>): DashState<TileValue> =
    if (memories.isEmpty()) DashState.Empty("还没有记忆；在会话里说「记一下…」。")
    else DashState.Ready(TileValue("${memories.size}", "本机记忆台账"))

/**
 * 消耗瓦片：只读官网 `/api/v1/account/usage` 的当期账面。
 * 未登录 / 401 / 403 一律「需要重新登录」；接口没给的字段写「接口未返回…」，绝不补 0。
 *
 * 口径说明：官网用量接口只提供**当期**账面（period_start ~ period_end），没有按日数据，
 * 所以这里如实写「当期消耗」，不写「今日消耗」。
 */
fun usageTile(block: UsageBlockState<UsageLedger>): DashState<TileValue> = when (block) {
    UsageBlockState.Loading -> DashState.Loading
    is UsageBlockState.NeedsRelogin -> DashState.Unavailable(
        USAGE_RELOGIN_TITLE,
        usageReloginCopy(block.reason),
        DashUnavailableKind.NOT_SIGNED_IN,
    )
    is UsageBlockState.Failed -> DashState.Unavailable(
        "读取失败",
        usageFailureCopy(block.failure),
        DashUnavailableKind.FAILED,
    )
    is UsageBlockState.Live -> ledgerTile(block.value, usageProvenanceText(block))
    is UsageBlockState.Cached -> ledgerTile(block.value, usageProvenanceText(block))
}

private fun ledgerTile(ledger: UsageLedger, provenance: String): DashState<TileValue> {
    if (!ledger.hasRecords) return DashState.Empty("暂无用量记录：接口返回的当期账本里没有分项。")
    val totals = ledger.totals ?: return DashState.Unavailable(
        USAGE_MISSING_TOTALS,
        "当期账面没有 totals 字段；不补 0。$provenance",
        DashUnavailableKind.NOT_RETURNED,
    )
    val used = totals.used ?: return DashState.Unavailable(
        USAGE_MISSING_FIELD,
        "totals.used 缺失；不补 0。$provenance",
        DashUnavailableKind.NOT_RETURNED,
    )
    val unit = totals.unit ?: ledger.unit
    val period = if (ledger.hasPeriod) "周期 ${ledger.periodStart} ~ ${ledger.periodEnd}" else "接口未返回周期"
    return DashState.Ready(TileValue(usageNumberText(used, unit), "$period · $provenance"))
}

/**
 * 桌面会话瓦片：只读分区。未配对写「未配对」；通道未就绪 / 尚未读取 / 形状未知一律不可得，
 * 绝不把「读不到」写成「0 个会话」。
 */
fun desktopSessionsTile(
    paired: Boolean,
    phase: RpcPhase,
    snapshot: DesktopSessionsSnapshot?,
    failure: DesktopReadFailure?,
    busy: Boolean,
): DashState<TileValue> = when {
    !paired -> DashState.Unavailable(
        "未配对",
        "桌面会话来自配对桌面网关的只读回读；本机没有配对凭据时读不到。",
        DashUnavailableKind.NOT_PAIRED,
    )
    busy -> DashState.Loading
    !desktopSessionsVisible(phase) -> DashState.Unavailable(
        "通道未就绪",
        "RPC 通道当前是「${phase.label()}」；通道没就绪时一行桌面会话都不画，也不沿用旧回包。",
        DashUnavailableKind.NOT_READ,
    )
    snapshot == null -> if (failure != null) DashState.Unavailable(
        "读取失败",
        "sessions.list 失败（${failure.code}）${failure.message}",
        DashUnavailableKind.FAILED,
    ) else DashState.Unavailable(
        "尚未读取",
        "还没有发起 sessions.list 回读。",
        DashUnavailableKind.NOT_READ,
    )
    !snapshot.shapeKnown -> DashState.Unavailable(
        "回包形状未知",
        "桌面回包里没有可识别的 sessions 数组；不得当成「桌面没有会话」。${snapshot.error}",
        DashUnavailableKind.FAILED,
    )
    snapshot.rows.isEmpty() -> if (snapshot.payloadOk == false) DashState.Unavailable(
        "桌面会话库读取失败",
        snapshot.error.ifBlank { "桌面未给出原因" },
        DashUnavailableKind.FAILED,
    ) else DashState.Empty("桌面没有会话（本次回执的 sessions 数组为空）。")
    else -> DashState.Ready(
        TileValue(
            "${snapshot.rows.size}",
            buildString {
                append(if (snapshot.degraded == true) "降级回执" else "已回读")
                append(" · ")
                append(fmtTime(snapshot.fetchedAtMs, "MM月dd日 HH:mm"))
                if (snapshot.unparsedRows > 0) append(" · 另有 ${snapshot.unparsedRows} 行无法识别")
            },
        ),
    )
}

/** 任务完成环：没有任务就没有分母 → Empty，不画 0%。 */
fun completionState(tasks: List<Task>): DashState<CompletionValue> {
    if (tasks.isEmpty()) return DashState.Empty("还没有任务：完成环没有分母，不画 0%。")
    val done = tasks.count { it.status == Status.DONE }
    return DashState.Ready(CompletionValue(done, tasks.size), "已完成 $done / 共 ${tasks.size}")
}

/**
 * 「已完成」条：本机台账**不记录完成时间**，所以只列状态为「已完成」的任务，
 * 不写「今天完成」。
 */
fun doneBarState(tasks: List<Task>): DashState<List<Task>> {
    if (tasks.isEmpty()) return DashState.Empty("还没有任务。")
    val done = tasks.filter { it.status == Status.DONE }.sortedByDescending { it.created }
    if (done.isEmpty()) return DashState.Empty("还没有已完成的任务。")
    return DashState.Ready(done, "本机台账不记录完成时间，这里只列状态为「已完成」的任务，不写「今天完成」。")
}

/** 日程/提醒/任务时间线（今天）。区分「还没有」与「还没授权」。 */
fun timelineState(
    dayStartMs: Long,
    dayEndMs: Long,
    calendarGranted: Boolean,
    events: List<AgendaEntry>,
    reminders: DashState<List<ReminderEntry>>,
    tasks: List<Task>,
): DashState<List<TimelineItem>> {
    val items = ArrayList<TimelineItem>()
    if (calendarGranted) {
        events.filter { it.atMs >= dayStartMs && it.atMs < dayEndMs }
            .forEach { items += TimelineItem(AgendaSource.CALENDAR, it.title, it.atMs, it.location.orEmpty()) }
    }
    if (reminders is DashState.Ready) {
        reminders.value.filter { it.enabled && it.nextFireMs >= dayStartMs && it.nextFireMs < dayEndMs }
            .forEach { items += TimelineItem(AgendaSource.REMINDER, it.title, it.nextFireMs) }
    }
    tasks.filter { it.status != Status.DONE && it.due >= dayStartMs && it.due < dayEndMs }
        .forEach { items += TimelineItem(AgendaSource.TASK, it.title, it.due) }

    if (items.isEmpty()) {
        if (!calendarGranted) return DashState.Unavailable(
            "还没授权日历",
            "日历未授权，今天有没有日程读不到；提醒与任务里也没有今天的事项。",
            DashUnavailableKind.NOT_AUTHORIZED,
        )
        val broken = reminders as? DashState.Unavailable
        if (broken != null) return DashState.Unavailable(broken.reason, broken.detail, broken.kind)
        return DashState.Empty("今天还没有安排：授权的日历、提醒与任务里都没有今天的事项。")
    }
    val sorted = items.sortedBy { it.atMs }
    val sources = sorted.map { it.source.label }.distinct().joinToString("、")
    val note = buildString {
        append("共 ${sorted.size} 项 · 来自 $sources")
        if (!calendarGranted) append(" · 日历未授权，日程部分读不到")
        val broken = reminders as? DashState.Unavailable
        if (broken != null) append(" · 提醒读不到：${broken.reason}")
    }
    return DashState.Ready(sorted, note)
}

/** Up next：最近的一件未来事项 + 倒计时环。来源不可得时写未知，不写「没有安排」。 */
fun upNextState(
    nowMs: Long,
    calendarGranted: Boolean,
    events: List<AgendaEntry>,
    reminders: DashState<List<ReminderEntry>>,
    tasks: List<Task>,
): DashState<UpNextValue> {
    val candidates = ArrayList<UpNextValue>()
    if (calendarGranted) {
        events.filter { it.atMs > nowMs }.forEach {
            candidates += UpNextValue(it.title, it.atMs, it.atMs - nowMs, AgendaSource.CALENDAR)
        }
    }
    if (reminders is DashState.Ready) {
        reminders.value.filter { it.enabled && it.nextFireMs > nowMs }.forEach {
            candidates += UpNextValue(it.title, it.nextFireMs, it.nextFireMs - nowMs, AgendaSource.REMINDER)
        }
    }
    tasks.filter { it.status != Status.DONE && it.due > nowMs }.forEach {
        candidates += UpNextValue(it.title, it.due, it.due - nowMs, AgendaSource.TASK)
    }
    val next = candidates.minByOrNull { it.atMs }
    if (next != null) return DashState.Ready(next, "环 = 未来 24 小时内的逼近程度")
    if (!calendarGranted) return DashState.Unavailable(
        "未知",
        "日历未授权，无法确认接下来有没有安排。",
        DashUnavailableKind.NOT_AUTHORIZED,
    )
    val broken = reminders as? DashState.Unavailable
    if (broken != null) return DashState.Unavailable(broken.reason, broken.detail, broken.kind)
    return DashState.Empty("接下来没有安排：日历、提醒与任务里都没有未来的事项。")
}

// ---------- 文案（纯函数；任何分支都不得把不可得渲染成 0）----------

fun tileText(state: DashState<TileValue>): String = when (state) {
    DashState.Loading -> "读取中"
    is DashState.Ready -> state.value.text
    is DashState.Empty -> "还没有"
    is DashState.Unavailable -> state.reason
}

fun tileNote(state: DashState<TileValue>): String = when (state) {
    DashState.Loading -> "正在读取真实数据…"
    is DashState.Ready -> state.value.note
    is DashState.Empty -> state.reason
    is DashState.Unavailable -> state.detail
}

fun countdownText(msUntil: Long): String {
    val minutes = (msUntil / 60_000L).coerceAtLeast(0L)
    return when {
        minutes < 1L -> "不到 1 分钟"
        minutes < 60L -> "还有 $minutes 分钟"
        else -> "还有 ${minutes / 60L} 小时 ${minutes % 60L} 分"
    }
}

// ---------- 输入装配（真实来源）----------

data class DashboardInputs(
    val nowMs: Long,
    val dayStartMs: Long,
    val dayEndMs: Long,
    val calendarGranted: Boolean,
    val events: List<AgendaEntry>,
    val reminders: DashState<List<ReminderEntry>>,
    val tasks: List<Task>,
    val memories: List<MemoryItem>,
    val usage: UsageBlockState<UsageLedger>,
    val desktopPaired: Boolean,
    val rpcPhase: RpcPhase,
    val desktopSessions: DesktopSessionsSnapshot?,
    val desktopFailure: DesktopReadFailure?,
    val desktopBusy: Boolean,
)

class DashboardActions(
    val onNewTask: () -> Unit = {},
    val onNewMemory: () -> Unit = {},
    val onNewSession: () -> Unit = {},
    val onOpenEvidence: () -> Unit = {},
    val onRefresh: () -> Unit = {},
    val onCustomize: () -> Unit = {},
)

/**
 * 提醒台账的可读性预检：ReminderStore.all() 在台账损坏时会返回空集并另存原文，
 * 空集不能当成「还没有提醒」，所以先按同一套字段规则验一遍。
 */
private fun reminderLedgerReadable(raw: String): Boolean {
    return try {
        val array = JSONArray(raw)
        var ok = true
        for (i in 0 until array.length()) {
            val item = array.optJSONObject(i) ?: return false
            if (item.optString("kind") !in setOf("after", "at", "every")) ok = false
            if (item.optString("id").isBlank()) ok = false
        }
        ok
    } catch (e: Exception) {
        false
    }
}

/** 与 ReminderStore 的私有键同名；键若改名只会失去损坏预检，不会影响真实读取。 */
private const val REMINDER_RECORDS_KEY = "records"

fun readReminders(context: Context): DashState<List<ReminderEntry>> {
    return try {
        val prefs = context.getSharedPreferences(ReminderStore.PREFS, Context.MODE_PRIVATE)
        val raw = prefs.getString(REMINDER_RECORDS_KEY, null)
        if (raw != null && !reminderLedgerReadable(raw)) {
            return DashState.Unavailable(
                "提醒台账无法解析",
                "本机提醒台账不是可读的结构；原文已另存备份。本次不显示任何提醒，也不把读不到写成「还没有提醒」。",
                DashUnavailableKind.FAILED,
            )
        }
        val records = ReminderStore(context).all()
        DashState.Ready(
            records.map { ReminderEntry(it.id, it.title, it.nextFireMs, it.enabled) },
            "本机 AlarmManager 投影台账，未同步到 core cron",
        )
    } catch (e: Exception) {
        DashState.Unavailable(
            "提醒读取失败",
            "读取本机提醒台账时出错：${e.javaClass.simpleName}",
            DashUnavailableKind.FAILED,
        )
    }
}

/** 消耗读数：未登录不发任何请求；登录后只读当期账面。 */
@Composable
private fun rememberDashboardUsage(
    model: AppModel,
    status: CloudStatus,
    refreshKey: Int,
): UsageBlockState<UsageLedger> {
    val site = OfficialAccount.SITE
    val userId = status.identity?.userId.orEmpty()
    val signedIn = status.identity != null && !status.needsReconnect
    val api = remember(model.cloud, site, userId) {
        UsageApi(CloudUsageHttp(model.cloud), scope = "$site\u0000$userId")
    }
    var state by remember(api, signedIn, refreshKey) {
        mutableStateOf<UsageBlockState<UsageLedger>>(UsageBlockState.Loading)
    }
    LaunchedEffect(api, signedIn, refreshKey) {
        if (!signedIn) {
            state = UsageBlockState.NeedsRelogin(UsageReloginReason.NOT_SIGNED_IN)
            return@LaunchedEffect
        }
        state = UsageBlockState.Loading
        state = usageBlockOf(api.loadLedger(""))
    }
    return state
}

@Composable
fun rememberDashboardInputs(model: AppModel, refreshKey: Int = 0): DashboardInputs {
    val context = LocalContext.current
    val cloud by model.cloud.status.collectAsState()
    val rpc = model.rpc
    val tasks = model.tasks
    val memories = model.memories
    val nowMs = now()
    val dayStart = Life.dayStart(nowMs)
    val dayEnd = dayStart + 86_400_000L
    val calendarGranted = Life.granted(context, android.Manifest.permission.READ_CALENDAR)
    val events = if (calendarGranted) {
        Life.events(context, dayStart, dayEnd).map { AgendaEntry(it.title, it.begin, it.location) }
    } else {
        emptyList()
    }
    val reminders = remember(tasks) { readReminders(context) }
    val usage = rememberDashboardUsage(model, cloud, refreshKey)
    // 只读回读：通道就绪且本机有配对凭据时才发起一次；失败只留痕，不写回旧数据。
    LaunchedEffect(model.desktop.paired, rpc.phase) {
        if (model.desktop.paired && rpc.phase == RpcPhase.READY && rpc.desktopSessions == null && !rpc.desktopSessionsBusy) {
            rpc.refreshDesktopSessions()
        }
    }
    return DashboardInputs(
        nowMs = nowMs,
        dayStartMs = dayStart,
        dayEndMs = dayEnd,
        calendarGranted = calendarGranted,
        events = events,
        reminders = reminders,
        tasks = tasks,
        memories = memories,
        usage = usage,
        desktopPaired = model.desktop.paired,
        rpcPhase = rpc.phase,
        desktopSessions = rpc.desktopSessions,
        desktopFailure = rpc.desktopSessionsFailure,
        desktopBusy = rpc.desktopSessionsBusy,
    )
}

// ---------- 呈现层 ----------

private const val TIMELINE_MAX = 6
private const val DONE_MAX = 6

/** 空态 / 未知态 / 读取态的固定组件：页面不自行拼装。Ready 由调用方渲染。 */
@Composable
fun DashStateBlock(state: DashState<*>, modifier: Modifier = Modifier) {
    val mq = LocalMq.current
    when (state) {
        is DashState.Ready -> Unit
        DashState.Loading -> Text(
            "正在读取真实数据…",
            style = MaterialTheme.typography.bodySmall,
            color = mq.textSoft,
            modifier = modifier,
        )
        is DashState.Empty -> Text(
            state.reason,
            style = MaterialTheme.typography.bodySmall,
            color = mq.textSoft,
            modifier = modifier,
        )
        is DashState.Unavailable -> Column(modifier, verticalArrangement = Arrangement.spacedBy(SpaceXs)) {
            Text(state.reason, style = MaterialTheme.typography.titleSmall, color = Amber)
            Text(state.detail, style = MaterialTheme.typography.bodySmall, color = mq.textSoft)
        }
    }
}

/** 环：减少动效时直接落终态，不启动动画（系统与应用内开关同源）。 */
@Composable
fun DashRing(fraction: Float, size: Dp, stroke: Dp, color: Color, modifier: Modifier = Modifier) {
    val mq = LocalMq.current
    val target = fraction.coerceIn(0f, 1f)
    // 减少动效时连动画状态都不建：既不逐帧写快照，也不播入场。
    val animated = if (rememberReduceMotion()) target else rememberRingProgress(target)
    Box(
        modifier.size(size).semantics {
            // 环本身只是画出来的弧：不挂语义，读屏只能读到一个不可读的圆。
            // 报的是终值（target），不是动画中间值，所以读屏读出的就是真实进度。
            progressBarRangeInfo = ProgressBarRangeInfo(target, 0f..1f)
        },
        contentAlignment = Alignment.Center,
    ) {
        Canvas(Modifier.size(size)) {
            val strokePx = stroke.toPx()
            val r = (this.size.minDimension - strokePx) / 2f
            val c = Offset(this.size.width / 2f, this.size.height / 2f)
            drawCircle(mq.line, r, c, style = Stroke(strokePx))
            drawArc(
                color,
                -90f,
                360f * animated,
                false,
                topLeft = Offset(c.x - r, c.y - r),
                size = Size(2 * r, 2 * r),
                style = Stroke(strokePx, cap = StrokeCap.Round),
            )
        }
    }
}

/** 环的入场进度：从 0 走到目标值，时长走既有动效令牌。 */
@Composable
private fun rememberRingProgress(target: Float): Float {
    val anim = remember { androidx.compose.animation.core.Animatable(0f) }
    LaunchedEffect(target) { anim.animateTo(target, androidx.compose.animation.core.tween(MotionReveal)) }
    return anim.value
}

@Composable
private fun DashTile(label: String, state: DashState<TileValue>, modifier: Modifier = Modifier) {
    val mq = LocalMq.current
    val valueStyle = if (state is DashState.Ready) {
        MaterialTheme.typography.headlineSmall
    } else {
        MaterialTheme.typography.titleSmall
    }
    val valueColor = when (state) {
        is DashState.Ready -> mq.text
        is DashState.Unavailable -> Amber
        else -> mq.textSoft
    }
    Column(
        modifier
            .clip(RoundedCornerShape(CornerTile))
            .background(mq.surfaceAlt)
            .padding(SpaceMd),
        verticalArrangement = Arrangement.spacedBy(SpaceHairline),
    ) {
        Text(tileText(state), style = valueStyle, color = valueColor, maxLines = 2)
        Text(label, style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
        val note = tileNote(state)
        if (note.isNotBlank()) {
            Text(note, style = MaterialTheme.typography.labelSmall, color = mq.textSoft, maxLines = 3)
        }
    }
}

/**
 * 计数瓦片的最小宽度：宽屏按它多排几列。取 140dp 是因为窄屏（320–390dp）在卡片内边距之后
 * 只剩 290–330dp，恰好两列；宽屏（平板 / 折叠屏展开）才有余量排到三列以上。
 */
private val TileMinWidth = 140.dp

/**
 * 计数瓦片列数 = [androidx.compose.foundation.lazy.grid.GridCells.Adaptive] 的非懒加载等价
 * （同样按「最小宽度 + 间距」算），但下限锁 2 —— 窄屏行为不得回退（原来固定 2×2）。
 *
 * 不用 LazyVerticalGrid：瓦片面板嵌在首页的纵向滚动 Column 里，懒加载网格在无限高度约束下
 * 会直接崩；这里用 BoxWithConstraints + weight 行实现同一个自适应口径。
 */
fun tileColumns(width: Dp, minTileWidth: Dp = TileMinWidth, spacing: Dp = SpaceSm): Int =
    ((width + spacing) / (minTileWidth + spacing)).toInt().coerceAtLeast(2)

@Composable
private fun TilesPanel(inputs: DashboardInputs, modifier: Modifier = Modifier) {
    val mq = LocalMq.current
    val tiles = listOf<@Composable (Modifier) -> Unit>(
        { m -> DashTile("未完成任务", tasksTile(inputs.tasks), m) },
        { m -> DashTile("当期消耗", usageTile(inputs.usage), m) },
        {
            m -> DashTile(
                "桌面会话",
                desktopSessionsTile(
                    inputs.desktopPaired,
                    inputs.rpcPhase,
                    inputs.desktopSessions,
                    inputs.desktopFailure,
                    inputs.desktopBusy,
                ),
                m,
            )
        },
        { m -> DashTile("记忆条数", memoriesTile(inputs.memories), m) },
    )
    MqCard(modifier.testTag("dash-panel-${TodayPanel.TILES.name}"), padding = SpaceLg) {
        SectionLabel(TodayPanel.TILES.label)
        Spacer(Modifier.height(SpaceSm))
        BoxWithConstraints(Modifier.fillMaxWidth()) {
            val columns = tileColumns(maxWidth)
            tiles.chunked(columns).forEachIndexed { rowIndex, row ->
                if (rowIndex > 0) Spacer(Modifier.height(SpaceSm))
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(SpaceSm)) {
                    row.forEach { tile -> tile(Modifier.weight(1f)) }
                    // 末行不足时补等权占位，瓦片宽度与其它行保持一致。
                    repeat(columns - row.size) { Spacer(Modifier.weight(1f)) }
                }
            }
        }
        Spacer(Modifier.height(SpaceSm))
        Text(
            "消耗口径：官网用量接口只给当期账面，没有按日数据，所以这里不写「今日消耗」。",
            style = MaterialTheme.typography.labelSmall,
            color = mq.textFaint,
        )
    }
}

@Composable
private fun TimelinePanel(state: DashState<List<TimelineItem>>, modifier: Modifier = Modifier) {
    val mq = LocalMq.current
    MqCard(modifier.testTag("dash-panel-${TodayPanel.TIMELINE.name}"), padding = SpaceLg) {
        SectionLabel(TodayPanel.TIMELINE.label)
        Spacer(Modifier.height(SpaceSm))
        when (state) {
            is DashState.Ready -> {
                state.value.take(TIMELINE_MAX).forEach { item ->
                    Row(
                        Modifier.fillMaxWidth().padding(vertical = SpaceXs),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Text(fmtTime(item.atMs, "HH:mm"), style = MaterialTheme.typography.labelMedium, color = mq.accent)
                        Spacer(Modifier.width(SpaceMd))
                        Column(Modifier.weight(1f)) {
                            Text(item.title, style = MaterialTheme.typography.bodyMedium, color = mq.text, maxLines = 2)
                            if (item.note.isNotBlank()) {
                                Text(item.note, style = MaterialTheme.typography.labelSmall, color = mq.textFaint, maxLines = 1)
                            }
                        }
                        Spacer(Modifier.width(SpaceSm))
                        Tag(item.source.label)
                    }
                }
                if (state.value.size > TIMELINE_MAX) {
                    Text(
                        "仅显示前 $TIMELINE_MAX 项，共 ${state.value.size} 项。",
                        style = MaterialTheme.typography.labelSmall,
                        color = mq.textFaint,
                    )
                }
                Spacer(Modifier.height(SpaceXs))
                Text(state.note, style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
            }
            else -> DashStateBlock(state)
        }
    }
}

@Composable
private fun UpNextPanel(state: DashState<UpNextValue>, modifier: Modifier = Modifier) {
    val mq = LocalMq.current
    MqCard(modifier.testTag("dash-panel-${TodayPanel.UP_NEXT.name}"), padding = SpaceLg) {
        SectionLabel(TodayPanel.UP_NEXT.label)
        Spacer(Modifier.height(SpaceSm))
        when (state) {
            is DashState.Ready -> {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    DashRing(state.value.fraction, 56.dp, SpaceXs, mq.accent)
                    Spacer(Modifier.width(SpaceMd))
                    Column(Modifier.weight(1f)) {
                        Text(state.value.title, style = MaterialTheme.typography.titleSmall, color = mq.text, maxLines = 2)
                        Text(countdownText(state.value.msUntil), style = MaterialTheme.typography.bodySmall, color = mq.textSoft)
                        Text(
                            "${state.value.source.label} · ${fmtTime(state.value.atMs, "MM月dd日 HH:mm")}",
                            style = MaterialTheme.typography.labelSmall,
                            color = mq.textFaint,
                        )
                    }
                }
                Spacer(Modifier.height(SpaceXs))
                Text(state.note, style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
            }
            else -> DashStateBlock(state)
        }
    }
}

@Composable
private fun CompletionPanel(state: DashState<CompletionValue>, modifier: Modifier = Modifier) {
    val mq = LocalMq.current
    MqCard(modifier.testTag("dash-panel-${TodayPanel.COMPLETION.name}"), padding = SpaceLg) {
        SectionLabel(TodayPanel.COMPLETION.label)
        Spacer(Modifier.height(SpaceSm))
        when (state) {
            is DashState.Ready -> Row(verticalAlignment = Alignment.CenterVertically) {
                DashRing(state.value.fraction, 56.dp, SpaceXs, mq.accent)
                Spacer(Modifier.width(SpaceMd))
                Column(Modifier.weight(1f)) {
                    Text("${state.value.done}/${state.value.total}", style = MaterialTheme.typography.headlineSmall, color = mq.text)
                    Text(state.note, style = MaterialTheme.typography.labelSmall, color = mq.textSoft)
                }
            }
            else -> DashStateBlock(state)
        }
    }
}

@Composable
private fun DonePanel(state: DashState<List<Task>>, modifier: Modifier = Modifier) {
    val mq = LocalMq.current
    MqCard(modifier.testTag("dash-panel-${TodayPanel.DONE.name}"), padding = SpaceLg) {
        SectionLabel(TodayPanel.DONE.label)
        Spacer(Modifier.height(SpaceSm))
        when (state) {
            is DashState.Ready -> {
                Row(
                    Modifier.fillMaxWidth().horizontalScrollRow(),
                    horizontalArrangement = Arrangement.spacedBy(SpaceSm),
                ) {
                    state.value.take(DONE_MAX).forEach { t ->
                        Text(
                            t.title,
                            style = MaterialTheme.typography.labelMedium,
                            color = mq.text,
                            maxLines = 1,
                            modifier = Modifier
                                .clip(RoundedCornerShape(CornerChip))
                                .background(mq.surfaceAlt)
                                .padding(horizontal = SpaceSm, vertical = SpaceXs),
                        )
                    }
                }
                if (state.value.size > DONE_MAX) {
                    Text(
                        "仅显示前 $DONE_MAX 项，共 ${state.value.size} 项。",
                        style = MaterialTheme.typography.labelSmall,
                        color = mq.textFaint,
                    )
                }
                Spacer(Modifier.height(SpaceXs))
                Text(state.note, style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
            }
            else -> DashStateBlock(state)
        }
    }
}

@Composable
private fun QuickPanel(actions: DashboardActions, modifier: Modifier = Modifier) {
    MqCard(modifier.testTag("dash-panel-${TodayPanel.QUICK.name}"), padding = SpaceLg) {
        SectionLabel(TodayPanel.QUICK.label)
        Spacer(Modifier.height(SpaceSm))
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(SpaceSm)) {
            QuickAction(Icons.Rounded.AddTask, "新建任务", Modifier.weight(1f), actions.onNewTask)
            QuickAction(Icons.Rounded.EditNote, "记一条", Modifier.weight(1f), actions.onNewMemory)
            QuickAction(Icons.AutoMirrored.Rounded.FactCheck, "加证据", Modifier.weight(1f), actions.onOpenEvidence)
            QuickAction(Icons.Rounded.Forum, "新会话", Modifier.weight(1f), actions.onNewSession)
        }
        Spacer(Modifier.height(SpaceSm))
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(SpaceSm)) {
            GhostButton("刷新读数", actions.onRefresh, Modifier.weight(1f), icon = Icons.Rounded.Refresh)
            GhostButton("自定义面板", actions.onCustomize, Modifier.weight(1f), icon = Icons.Rounded.Tune)
        }
    }
}

@Composable
fun DashboardPanel(
    panel: TodayPanel,
    inputs: DashboardInputs,
    actions: DashboardActions,
    modifier: Modifier = Modifier,
) {
    when (panel) {
        TodayPanel.TIMELINE -> TimelinePanel(
            timelineState(
                inputs.dayStartMs,
                inputs.dayEndMs,
                inputs.calendarGranted,
                inputs.events,
                inputs.reminders,
                inputs.tasks,
            ),
            modifier,
        )
        TodayPanel.TILES -> TilesPanel(inputs, modifier)
        TodayPanel.UP_NEXT -> UpNextPanel(
            upNextState(inputs.nowMs, inputs.calendarGranted, inputs.events, inputs.reminders, inputs.tasks),
            modifier,
        )
        TodayPanel.COMPLETION -> CompletionPanel(completionState(inputs.tasks), modifier)
        TodayPanel.DONE -> DonePanel(doneBarState(inputs.tasks), modifier)
        TodayPanel.QUICK -> QuickPanel(actions, modifier)
    }
}

/** 入场：减少动效时直接落终态，不播入场动画。 */
@Composable
private fun DashReveal(index: Int, content: @Composable () -> Unit) {
    if (rememberReduceMotion()) content() else StaggeredReveal(index, content = content)
}

/** Today 仪表盘：按可见面板与密度重排后渲染。 */
@Composable
fun TodayDashboard(
    model: AppModel,
    nav: Navigator,
    prefsState: DashboardPrefsState,
    onNewTask: () -> Unit,
    onNewMemory: () -> Unit,
    onCustomize: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val scope = rememberCoroutineScope()
    var refreshKey by remember { mutableStateOf(0) }
    val inputs = rememberDashboardInputs(model, refreshKey)
    val actions = DashboardActions(
        onNewTask = onNewTask,
        onNewMemory = onNewMemory,
        onNewSession = { model.newSession("与 ${model.assistantName} 的对话"); nav.go(Route.Chat) },
        onOpenEvidence = { nav.go(Route.Evidence) },
        onRefresh = { refreshKey++; scope.launch { model.rpc.refreshDesktopSessions() } },
        onCustomize = onCustomize,
    )
    val rows = dashboardRows(prefsState)
    Column(modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(SpaceMd)) {
        rows.forEachIndexed { index, row ->
            key(row) {
                DashReveal(index) {
                    when (row) {
                        is DashRow.Wide -> DashboardPanel(row.panel, inputs, actions, Modifier.fillMaxWidth())
                        is DashRow.Two -> Row(
                            Modifier.fillMaxWidth(),
                            horizontalArrangement = Arrangement.spacedBy(SpaceMd),
                        ) {
                            DashboardPanel(row.first, inputs, actions, Modifier.weight(1f))
                            DashboardPanel(row.second, inputs, actions, Modifier.weight(1f))
                        }
                    }
                }
            }
        }
    }
}

private fun panelHint(panel: TodayPanel): String = when (panel) {
    TodayPanel.TIMELINE -> "今天的日程、提醒与到期任务按时间排成一条线"
    TodayPanel.TILES -> "未完成任务 / 当期消耗 / 桌面会话 / 记忆条数"
    TodayPanel.UP_NEXT -> "最近一件未来事项的倒计时环"
    TodayPanel.COMPLETION -> "已完成 / 全部任务的完成环"
    TodayPanel.DONE -> "状态为「已完成」的任务条"
    TodayPanel.QUICK -> "页面下方已有固定的快捷动作卡，默认关闭以免重复"
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun DashboardSettingsSheet(
    state: DashboardPrefsState,
    onChange: (DashboardPrefsState) -> Unit,
    onDismiss: () -> Unit,
) {
    val mq = LocalMq.current
    ModalBottomSheet(
        onDismissRequest = onDismiss,
        sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true),
        containerColor = mq.surface,
    ) {
        DashboardSettingsContent(state, onChange)
    }
}

/** 设置内容（不含弹层容器）：密度两档 + 面板显隐开关。 */
@Composable
fun DashboardSettingsContent(
    state: DashboardPrefsState,
    onChange: (DashboardPrefsState) -> Unit,
    modifier: Modifier = Modifier,
) {
    val mq = LocalMq.current
    Column(
        modifier
            .fillMaxWidth()
            .verticalScroll(rememberScrollState())
            .padding(horizontal = SpaceLg)
            .padding(bottom = SpaceXxl),
        verticalArrangement = Arrangement.spacedBy(SpaceMd),
    ) {
        Text("自定义仪表盘", style = MaterialTheme.typography.headlineSmall, color = mq.text)
        Text("密度", style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
        Row(horizontalArrangement = Arrangement.spacedBy(SpaceSm)) {
            DashboardDensity.entries.forEach { density ->
                FilterChip(
                    selected = state.density == density,
                    onClick = { onChange(DashboardPrefs.withDensity(state, density)) },
                    label = { Text(density.label) },
                    colors = chipColors(mq),
                )
            }
        }
        Text("面板", style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
        TodayPanel.entries.forEach { panel ->
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                Column(Modifier.weight(1f)) {
                    Text(panel.label, style = MaterialTheme.typography.titleSmall, color = mq.text)
                    Text(panelHint(panel), style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
                }
                Switch(
                    checked = panel !in state.hidden,
                    onCheckedChange = { onChange(DashboardPrefs.toggle(state, panel)) },
                    colors = SwitchDefaults.colors(checkedTrackColor = mq.accent, checkedThumbColor = mq.onAccent),
                    modifier = Modifier.testTag("dash-toggle-${panel.name}"),
                )
            }
        }
        Text(
            "平静概览只保留少量大卡（计数瓦片 / Up next / 完成环 / 已完成）；全部面板恢复完整网格。显隐与密度随时可改，会记在本机。",
            style = MaterialTheme.typography.labelSmall,
            color = mq.textFaint,
        )
    }
}
