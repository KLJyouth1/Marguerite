package app.marguerite.phone.ui

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.ExpandLess
import androidx.compose.material.icons.rounded.ExpandMore
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material.icons.rounded.Warning
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import app.marguerite.phone.AppModel
import app.marguerite.phone.DesktopRead
import app.marguerite.phone.GatewayRpc
import app.marguerite.phone.JVal
import app.marguerite.phone.RpcPhase
import app.marguerite.phone.RpcResult
import app.marguerite.phone.chatFailureView
import app.marguerite.phone.detail
import app.marguerite.phone.fmtTime
import app.marguerite.phone.label
import app.marguerite.phone.now
import kotlinx.coroutines.launch

/**
 * 桌面定时任务 · 只读：挂在任务页里的独立分区（不新增路由、不新增页面）。
 *
 * 只发两条 **Observe** 方法，默认配对即可调；**一条写操作都不发**（`cron.create` /
 * `cron.update` / `cron.remove` / `cron.run` 是 Command 档，本分区不碰）：
 *  - `cron.list` → `core/src/gateway/methods.rs:3245`（`ScheduleStore::open_default().all()`，只读）
 *  - `cron.runs` → `core/src/gateway/methods.rs:3554`（同一张台账 `filter(|r| r.fired)`，只读）
 * 两条都在 `core/src/node/scope_map.rs` 的 Observe 档（`:99` / `:123`），且都在
 * `RUST_FIRST_METHODS`（methods.rs:823 / :828）里，所以形状恒为下面这两份 Rust 回包。
 *
 * 形状依据（2026-12-15 实读 core 源码，逐字段对齐，不是猜的）：
 *  - `cron.list` 回**裸数组**（methods.rs:3299 `Value::Array(items)`），行字段见 :3267-3296；
 *    帧层是 `{"type":"res","ok":true,"payload":[...]}`（protocol.rs:1141），而手机端
 *    `Rpc.kt:119` 只在 payload 是**对象**时取它（`f.obj("payload") ?: f`）—— 数组 payload
 *    落到手机手里就是**整帧**，所以解析必须同时认「裸数组」与「帧里的 payload 数组」。
 *  - `cron.runs` 回 `{"items":[{id, session, message, agentId, agent_id, fired_at_ms}]}`
 *    （methods.rs:3560-3562），`fired_at_ms` 是台账的 `next_fire_ms`，**不是**投递回执时间。
 *  - 读库失败两条都回 `{"ok":false,"error":{"code":"cron.db_error","message":…}}`
 *    （methods.rs:3302 / :3565）；`ok_frame`（protocol.rs:1109-1139）把它提升成帧级失败并
 *    **保留原始 payload**，所以真实业务码要从 `RpcResult.ServerError.payload` 里读回来。
 *
 * 三条纪律（与 `DesktopSessions.kt` 同）：
 *  1. 字段缺失 / null / 类型不对一律 null → 界面写「未知」，绝不补 0、绝不默认成功态；
 *  2. 形状无法识别时不得当成「桌面没有定时任务」，也不得崩溃（`shapeKnown=false`）；
 *  3. 「已回读」只由真实成功回执支撑（见 [desktopCronSyncLine]），任何分支都不得写「在线 / 已同步」。
 *
 * 与本机提醒的边界：本机提醒（`reminders/ReminderStore.kt` + AlarmManager）与桌面定时任务
 * 是**两本独立台账**——本机提醒不会同步到桌面，桌面定时任务也不会在这台手机上响铃。
 */

/** 本分区最多展示的行数；超出部分如实报总数，不假装「只有这么多」。 */
private const val CRON_ROWS_SHOWN = 5

// ---------- 数据层（纯解析，不碰网络、不写任何状态） ----------

/** `cron.list` 的一行：字段名逐个对齐 methods.rs:3267-3296。 */
data class DesktopCronJob(
    val id: String,
    /** `name` 与 `message` 在 core 里同值（methods.rs:3269 / :3272 都是 `r.message`）。 */
    val name: String?,
    val message: String?,
    val session: String?,
    val agentId: String?,
    /** 回包里到底有没有 `agentId` / `agent_id` 字段（区分「没这个字段」与「明确为 null」）。 */
    val agentIdReported: Boolean,
    /** `enabled` 在 core 里恒为 `!fired`（methods.rs:3270）；只解析、不渲染。 */
    val enabled: Boolean?,
    val fired: Boolean?,
    /** RFC3339（methods.rs:3275）；只解析、不渲染（与 `next_fire_ms` 同源，避免两个时刻打架）。 */
    val nextRun: String?,
    /** 桌面**本机时区**渲染值（runner.rs:67）；只解析、不渲染（手机时区可能不同）。 */
    val nextRunLocal: String?,
    val catchUpPolicy: String?,
    /** `last_run` / `lastStatus` 由 `fired` 推导（methods.rs:3280-3281），不是投递回执 → 只解析、不渲染。 */
    val lastRun: String?,
    val lastStatus: String?,
    val payloadKind: String?,
    val scheduleKind: String?,
    /** `schedule_raw.to_string()`（methods.rs:3286）：原样字符串，可能是 "0"，不得改写。 */
    val scheduleRaw: String?,
    /** `trigger.kind`（methods.rs:3289）；`trigger.value` 在 core 里是 JSON 数字，不按文本解析。 */
    val triggerKind: String?,
    val createdAtMs: Long?,
    val nextFireMs: Long?,
    val source: String?,
)

/** `cron.runs` 的一行：字段名逐个对齐 methods.rs:3560。 */
data class DesktopCronRun(
    val id: String,
    val session: String?,
    val message: String?,
    val agentId: String?,
    val agentIdReported: Boolean,
    /** 台账的 `next_fire_ms`（methods.rs:3560），**不是**实际投递时刻。 */
    val firedAtMs: Long?,
)

data class DesktopCronListSnapshot(
    val rows: List<DesktopCronJob>,
    /** false = 回包里没有可识别的定时任务数组；不得当成「桌面没有定时任务」。 */
    val shapeKnown: Boolean,
    /** 回包里无法识别的行数（不是对象 / 没有 id）：如实报数，不静默丢。 */
    val unparsedRows: Int,
    val fetchedAtMs: Long,
)

data class DesktopCronRunsSnapshot(
    val rows: List<DesktopCronRun>,
    /** false = 回包里没有可识别的 `items` 数组；不得当成「还没有触发记录」。 */
    val shapeKnown: Boolean,
    val unparsedRows: Int,
    val fetchedAtMs: Long,
)

// ---------- 字段读取（防御：形状未知一律 null，绝不抛） ----------

private fun JVal.fieldOrNull(key: String): JVal? = opt(key)?.takeIf { it !is JVal.JNull }

private fun JVal.strOrNull(key: String): String? = fieldOrNull(key)?.asStr()

private fun JVal.numOrNull(key: String): Long? = when (val v = fieldOrNull(key)) {
    is JVal.JNum -> v.v.toLong()
    is JVal.JStr -> v.v.trim().toLongOrNull()
    else -> null
}

private fun JVal.boolOrNull(key: String): Boolean? = fieldOrNull(key)?.asBool()

private fun JVal.objOrNull(key: String): JVal.JObj? = fieldOrNull(key) as? JVal.JObj

private fun JVal.reported(key: String): Boolean = opt(key) != null

private fun parseCronJob(item: JVal): DesktopCronJob? {
    val obj = item as? JVal.JObj ?: return null
    val id = obj.strOrNull("id")?.takeIf { it.isNotBlank() } ?: return null
    return DesktopCronJob(
        id = id,
        name = obj.strOrNull("name"),
        message = obj.strOrNull("message"),
        session = obj.strOrNull("session"),
        agentId = obj.strOrNull("agentId") ?: obj.strOrNull("agent_id"),
        agentIdReported = obj.reported("agentId") || obj.reported("agent_id"),
        enabled = obj.boolOrNull("enabled"),
        fired = obj.boolOrNull("fired"),
        nextRun = obj.strOrNull("next_run"),
        nextRunLocal = obj.strOrNull("next_run_local"),
        catchUpPolicy = obj.strOrNull("catch_up_policy"),
        lastRun = obj.strOrNull("last_run"),
        lastStatus = obj.strOrNull("lastStatus"),
        payloadKind = obj.strOrNull("payloadKind") ?: obj.strOrNull("payload_kind"),
        scheduleKind = obj.strOrNull("scheduleKind") ?: obj.strOrNull("schedule_kind"),
        scheduleRaw = obj.strOrNull("scheduleRaw") ?: obj.strOrNull("schedule_raw"),
        triggerKind = obj.objOrNull("trigger")?.strOrNull("kind"),
        createdAtMs = obj.numOrNull("created_at_ms"),
        nextFireMs = obj.numOrNull("next_fire_ms"),
        source = obj.strOrNull("source"),
    )
}

private fun parseCronRun(item: JVal): DesktopCronRun? {
    val obj = item as? JVal.JObj ?: return null
    val id = obj.strOrNull("id")?.takeIf { it.isNotBlank() } ?: return null
    return DesktopCronRun(
        id = id,
        session = obj.strOrNull("session"),
        message = obj.strOrNull("message"),
        agentId = obj.strOrNull("agentId") ?: obj.strOrNull("agent_id"),
        agentIdReported = obj.reported("agentId") || obj.reported("agent_id"),
        firedAtMs = obj.numOrNull("fired_at_ms"),
    )
}

/**
 * `cron.list` 回包 → 快照。
 * 只认两种形态：裸数组（core 的 `Value::Array`）与整帧里的 `payload` 数组（手机端 `Rpc.kt:119`
 * 对数组 payload 取不到对象、于是回退整帧）。其余一律 `shapeKnown=false`，行列表为空但
 * **不代表桌面没有定时任务**；数组里无法识别的行计入 [DesktopCronListSnapshot.unparsedRows]。
 */
fun parseDesktopCronList(payload: JVal, fetchedAtMs: Long): DesktopCronListSnapshot {
    val items: List<JVal> = when (payload) {
        is JVal.JArr -> payload.items
        is JVal.JObj -> (payload.fieldOrNull("payload") as? JVal.JArr)?.items
        else -> null
    } ?: return DesktopCronListSnapshot(emptyList(), false, 0, fetchedAtMs)
    val rows = ArrayList<DesktopCronJob>()
    var unparsed = 0
    for (item in items) {
        val row = parseCronJob(item)
        if (row == null) unparsed++ else rows.add(row)
    }
    return DesktopCronListSnapshot(rows, true, unparsed, fetchedAtMs)
}

/** `cron.runs` 回包 → 快照。只认 `{items:[…]}`（methods.rs:3562）；其余一律形状未知。 */
fun parseDesktopCronRuns(payload: JVal, fetchedAtMs: Long): DesktopCronRunsSnapshot {
    val root = payload as? JVal.JObj
    val items = (root?.fieldOrNull("items") as? JVal.JArr)?.items
        ?: return DesktopCronRunsSnapshot(emptyList(), false, 0, fetchedAtMs)
    val rows = ArrayList<DesktopCronRun>()
    var unparsed = 0
    for (item in items) {
        val row = parseCronRun(item)
        if (row == null) unparsed++ else rows.add(row)
    }
    return DesktopCronRunsSnapshot(rows, true, unparsed, fetchedAtMs)
}

/**
 * 业务失败信封：`ok:false` 时把**真实** code/message 读出来。
 * `cron.list` / `cron.runs` 的读库失败把 code/message 嵌在 `error` **对象**里
 * （methods.rs:3302 / :3565），而 `ok_frame` 提升到帧级时只认字符串 code → 帧上只剩
 * `INTERNAL` + 通用文案；真实业务码必须从这里读回来，不得只报帧级码。
 */
fun cronPayloadFailure(payload: JVal): Pair<String, String>? {
    val root = payload as? JVal.JObj ?: return null
    if (root.boolOrNull("ok") != false) return null
    val error = root.opt("error")
    val errorObj = error as? JVal.JObj
    val code = errorObj?.strOrNull("code") ?: root.strOrNull("code") ?: "UNKNOWN"
    val message = errorObj?.strOrNull("message") ?: (error as? JVal.JStr)?.v ?: root.strOrNull("message") ?: ""
    return code to message
}

/** 一次 RPC 结果 → [DesktopRead]：帧级失败、业务失败、形状未知三种分开，不许合成「已读」。 */
fun <T> desktopCronReadSource(result: RpcResult, parse: (JVal) -> T): DesktopRead<T> = when (result) {
    is RpcResult.Ok -> {
        val failure = cronPayloadFailure(result.payload)
        if (failure != null) DesktopRead.Failed(failure.first, failure.second)
        else DesktopRead.Ok(parse(result.payload))
    }
    is RpcResult.ServerError -> {
        val inner = cronPayloadFailure(result.payload)
        if (inner != null) DesktopRead.Failed(inner.first, inner.second) else DesktopRead.Failed(result.code, result.message)
    }
    RpcResult.AuthRejected -> DesktopRead.Failed("UNAUTHORIZED", "")
    RpcResult.Unreachable -> DesktopRead.Failed("UNREACHABLE", "")
}

// ---------- 诚实口径（纯函数，JVM 单测直接断言） ----------

/**
 * 相位闸门：通道不是 READY 时**一行桌面定时任务都不许画**（旧回包冒充当前状态就是假就绪）。
 * 与 `ui/Mcp.kt` 的 `gatewayRowsVisible` / `DesktopSessions.kt` 的 `desktopSessionsVisible` 同一纪律。
 */
fun desktopCronVisible(phase: RpcPhase): Boolean = phase == RpcPhase.READY

/** 文本字段展示：null = 桌面没给，写「未知」；空串是桌面真给的值，原样标出，不编造内容。 */
fun desktopCronText(value: String?, fallback: String = "未知（桌面未上报）"): String = when {
    value == null -> fallback
    value.isBlank() -> "（桌面给的是空文本）"
    else -> value
}

/**
 * 时间展示：null 写「未知」；≤0 不渲染成 1970（`fmtTime` 对 ≤0 直接回空串）。
 * 数据层仍原样保留服务端真给的 0（见 [DesktopCronJob.nextFireMs]）。
 */
fun desktopCronTimeText(ms: Long?): String = when {
    ms == null -> "未知（桌面未上报）"
    ms <= 0L -> "未知（桌面给的时刻无效，不能渲染成日期）"
    else -> fmtTime(ms, "MM月dd日 HH:mm:ss")
}

/** `fired` 三态：已触发 / 未触发 / 未知（桌面未上报）。 */
fun desktopCronFiredLabel(fired: Boolean?): String = when (fired) {
    true -> "已触发"
    false -> "未触发"
    null -> "未知（桌面未上报 fired）"
}

/** bot 归属：`agentId` 缺失 = 未知；明确为 null = 桌面标记为无归属（mod.rs:128-130）。 */
fun desktopCronOwnerLabel(reported: Boolean, agentId: String?): String = when {
    !reported -> "未知（回包里没有 agentId 字段）"
    agentId == null -> "无（桌面标记为无 bot 归属）"
    agentId.isBlank() -> "（桌面给的是空文本）"
    else -> agentId
}

/** 触发方式：`scheduleKind` 的词表（methods.rs:3256-3266）；原值原样回显，不改写、不补 0。 */
fun desktopCronScheduleLabel(kind: String?, raw: String?): String {
    val value = when {
        raw == null -> "未知"
        raw.isBlank() -> "（空）"
        else -> raw
    }
    return when (kind) {
        null -> "未知（桌面未上报 scheduleKind，原值 $value）"
        "after" -> "延迟 $value 秒后触发一次"
        "at" -> "指定时刻触发一次（原值 $value）"
        "every" -> "每 $value 秒循环一次"
        else -> "$kind（未识别的触发方式，原值 $value）"
    }
}

/** 定时任务行第二行：状态 + 触发方式 + 下次触发，逐格「未知」兜底。 */
fun desktopCronJobLine(job: DesktopCronJob): String = listOf(
    "状态 " + desktopCronFiredLabel(job.fired),
    "触发方式 " + desktopCronScheduleLabel(job.scheduleKind, job.scheduleRaw),
    "下次触发 " + desktopCronTimeText(job.nextFireMs),
).joinToString(" · ")

/** 定时任务行第三行：会话 + 归属 + 创建 + 来源，逐格「未知」兜底。 */
fun desktopCronJobMetaLine(job: DesktopCronJob): String = listOf(
    "会话 " + desktopCronText(job.session),
    "归属 " + desktopCronOwnerLabel(job.agentIdReported, job.agentId),
    "创建 " + desktopCronTimeText(job.createdAtMs),
    "来源 " + desktopCronText(job.source),
).joinToString(" · ")

/** 触发记录行：会话 + 归属 + 台账记录时刻（**不是**实际投递时刻）。 */
fun desktopCronRunLine(run: DesktopCronRun): String = listOf(
    "会话 " + desktopCronText(run.session),
    "归属 " + desktopCronOwnerLabel(run.agentIdReported, run.agentId),
    "记录时刻 " + desktopCronTimeText(run.firedAtMs),
).joinToString(" · ")

/**
 * 「已回读」类断言的唯一口径：只有两个来源都真的读到可识别形状才写「已回读」；
 * 通道未就绪、尚未读取、本次未全部成功一律写清状态 + 最近一次成功回执时间（从未成功过就如实写）。
 * 任何分支都不得出现「在线 / 已同步」。
 */
fun desktopCronSyncLine(
    phase: RpcPhase,
    list: DesktopRead<DesktopCronListSnapshot>,
    runs: DesktopRead<DesktopCronRunsSnapshot>,
    lastSuccessAtMs: Long,
): String {
    val last = if (lastSuccessAtMs > 0) fmtTime(lastSuccessAtMs, "MM月dd日 HH:mm:ss") else "从未成功过"
    return when {
        phase != RpcPhase.READY -> "通道未就绪（${phase.label()}）· 最近一次成功回执：$last"
        list is DesktopRead.Pending && runs is DesktopRead.Pending -> "尚未取得桌面定时任务回执 · 最近一次成功回执：$last"
        list is DesktopRead.Ok && runs is DesktopRead.Ok && list.value.shapeKnown && runs.value.shapeKnown ->
            "已回读 · 本次回执 " + fmtTime(maxOf(list.value.fetchedAtMs, runs.value.fetchedAtMs), "MM月dd日 HH:mm:ss")
        else -> "本次读取未全部成功 · 最近一次成功回执：$last"
    }
}

// ---------- 回读器（状态机；发送面只有两条 Observe 方法） ----------

/** 回读的两条只读方法；单测注入脚本化实现覆盖四种失败与「没发出去」。 */
interface DesktopCronSource {
    suspend fun list(): RpcResult
    suspend fun runs(): RpcResult
}

/** 唯一发送面：只发 `cron.list` / `cron.runs`，写操作一条都不发。 */
class GatewayDesktopCronSource(private val rpc: GatewayRpc) : DesktopCronSource {
    override suspend fun list(): RpcResult = rpc.invokeForModel("cron.list", JVal.EMPTY_OBJ, 10_000)
    override suspend fun runs(): RpcResult = rpc.invokeForModel("cron.runs", JVal.EMPTY_OBJ, 10_000)
}

class DesktopCronReader(private val source: DesktopCronSource) {
    var list by mutableStateOf<DesktopRead<DesktopCronListSnapshot>>(DesktopRead.Pending); private set
    var runs by mutableStateOf<DesktopRead<DesktopCronRunsSnapshot>>(DesktopRead.Pending); private set
    var busy by mutableStateOf(false); private set
    /** 最近一次「两个来源都真的读到可识别形状」的时间；0 = 从未成功过。 */
    var lastSuccessAtMs by mutableStateOf(0L); private set

    /**
     * 回读桌面定时任务。权限不足 / 方法不开放 / 令牌失效 / 网关不可达四种失败一律只记
     * [DesktopRead.Failed]（code 原样），**绝不清设备凭据、绝不写回旧数据**。
     * 通道中途断开 / 被拒后 `cron.runs` **没有发出去**，记 [DesktopRead.Skipped] 而不是「已失败」或「已读」。
     */
    suspend fun refresh() {
        busy = true
        try {
            val listResult = source.list()
            val listRead = desktopCronReadSource(listResult) { parseDesktopCronList(it, now()) }
            val channelGone = when (listResult) {
                RpcResult.Unreachable -> "通道已断开，后续方法未发出"
                RpcResult.AuthRejected -> "令牌被网关拒绝，后续方法未发出"
                else -> null
            }
            val runsRead: DesktopRead<DesktopCronRunsSnapshot> = if (channelGone != null) {
                DesktopRead.Skipped(channelGone)
            } else {
                desktopCronReadSource(source.runs()) { parseDesktopCronRuns(it, now()) }
            }
            list = listRead
            runs = runsRead
            if (listRead is DesktopRead.Ok && runsRead is DesktopRead.Ok &&
                listRead.value.shapeKnown && runsRead.value.shapeKnown
            ) {
                lastSuccessAtMs = now()
            }
        } finally {
            busy = false
        }
    }

    /** 作废当前回执（相位非 READY 时由分区调用）：旧回包不得继续冒充当前状态。 */
    fun invalidate() {
        list = DesktopRead.Pending
        runs = DesktopRead.Pending
    }
}

// ---------- 分区（挂在既有任务页里，不新增路由 / 页面） ----------

/** 本分区真的能执行的错误动作入口（其余只给如实说明，不画按钮）。 */
private val CRON_ERROR_ENTRIES: Set<ErrorActionEntry> = setOf(
    ErrorActionEntry.OPEN_PAIRING,
    ErrorActionEntry.OPEN_GATEWAY_ADDRESS,
)

@Composable
fun DesktopCronSection(model: AppModel, nav: Navigator) {
    val mq = LocalMq.current
    val scope = rememberCoroutineScope()
    val rpc = model.rpc
    var expanded by remember { mutableStateOf(false) }
    val reader = remember(rpc) { DesktopCronReader(GatewayDesktopCronSource(rpc)) }
    val rowsVisible = desktopCronVisible(rpc.phase)

    // 相位非 READY 时作废旧回执（状态侧第二道）；渲染侧另有 rowsVisible 闸门。
    LaunchedEffect(rpc.phase) { if (!desktopCronVisible(rpc.phase)) reader.invalidate() }

    Column(Modifier.fillMaxWidth().padding(horizontal = SpaceLg)) {
        MqCard(tone = mq.surfaceAlt, padding = SpaceMd) {
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                Column(Modifier.weight(1f)) {
                    Text("桌面定时任务 · 只读", style = MaterialTheme.typography.titleSmall, color = mq.text)
                    Spacer(Modifier.height(SpaceHairline))
                    Text(
                        "回读桌面网关的定时任务台账，不改桌面状态、不发起任何写操作。" +
                            "本机提醒与桌面定时任务是两本独立台账：本机提醒不会同步到桌面，" +
                            "桌面定时任务也不会在这台手机上响铃。",
                        style = MaterialTheme.typography.labelMedium, color = mq.textFaint,
                    )
                }
                IconButton(onClick = { expanded = !expanded }) {
                    Icon(
                        if (expanded) Icons.Rounded.ExpandLess else Icons.Rounded.ExpandMore,
                        if (expanded) "收起桌面定时任务" else "展开桌面定时任务",
                        tint = mq.accent,
                    )
                }
            }
            if (expanded) {
                Spacer(Modifier.height(SpaceSmPlus))
                Text(
                    desktopCronSyncLine(rpc.phase, reader.list, reader.runs, reader.lastSuccessAtMs),
                    style = MaterialTheme.typography.labelSmall, color = mq.textFaint,
                )
                Spacer(Modifier.height(SpaceSm))
                GhostButton(
                    if (reader.list is DesktopRead.Pending) "读取桌面定时任务" else "重新读取",
                    { scope.launch { reader.refresh() } },
                    Modifier.fillMaxWidth(),
                    icon = Icons.Rounded.Refresh,
                    enabled = !reader.busy,
                )
                Spacer(Modifier.height(SpaceSmPlus))
                if (reader.busy) {
                    BusyRow("正在读取 cron.list / cron.runs…")
                    Spacer(Modifier.height(SpaceSm))
                }
                if (!rowsVisible) {
                    // 通道没就绪：一行都不画（不沿用旧回包），只写真实原因 + 重试入口。
                    DesktopCronBlocked(
                        reason = rpc.statusText.ifEmpty { rpc.phase.detail() },
                        phase = rpc.phase,
                        plan = ErrorGuidanceActions.planForBlocked(rpc.lastContractError, model.desktop.credentialPresent),
                        onRetry = { scope.launch { reader.refresh() } },
                        onPair = { nav.go(Route.Pairing) },
                    )
                } else {
                    val listState = reader.list
                    val runsState = reader.runs
                    DesktopCronListBlock(listState, reader.lastSuccessAtMs)
                    DesktopCronRunsBlock(runsState, reader.lastSuccessAtMs)
                    val failedCode = when {
                        listState is DesktopRead.Failed -> listState.code
                        runsState is DesktopRead.Failed -> runsState.code
                        else -> null
                    }
                    if (failedCode != null) {
                        ErrorActionRow(
                            plan = ErrorGuidanceActions.planForGatewayCode(failedCode),
                            supported = CRON_ERROR_ENTRIES,
                            onEntry = { entry ->
                                when (entry) {
                                    ErrorActionEntry.OPEN_PAIRING, ErrorActionEntry.OPEN_GATEWAY_ADDRESS -> nav.go(Route.Pairing)
                                    else -> {}
                                }
                            },
                        )
                        Spacer(Modifier.height(SpaceSm))
                        GhostButton("重试", { scope.launch { reader.refresh() } }, Modifier.fillMaxWidth(), icon = Icons.Rounded.Refresh)
                    }
                    Text(
                        "触发记录只列桌面台账里已触发的一次性提醒；循环提醒恒不出现在这里，所以它不是全部运行历史。",
                        style = MaterialTheme.typography.labelSmall, color = mq.textFaint,
                    )
                }
            }
        }
        Spacer(Modifier.height(SpaceMd))
    }
}

/** 通道没就绪时的说明卡：一行定时任务都不画，只有真实原因 + 重试入口。 */
@Composable
private fun DesktopCronBlocked(reason: String, phase: RpcPhase, plan: ErrorActionPlan, onRetry: () -> Unit, onPair: () -> Unit) {
    val mq = LocalMq.current
    MqCard(tone = mq.surfaceAlt, padding = SpaceMd) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Icon(Icons.Rounded.Warning, null, Modifier.size(18.dp), tint = if (phase == RpcPhase.RPC_UNAUTHORIZED) Amber else Red)
            Spacer(Modifier.width(SpaceSm))
            Text("桌面定时任务未接通 · " + phase.label(), style = MaterialTheme.typography.titleSmall, color = mq.text)
        }
        Spacer(Modifier.height(SpaceXsPlus))
        Text(reason, style = MaterialTheme.typography.bodySmall, color = mq.textSoft)
        Spacer(Modifier.height(SpaceSm))
        // 权限不足 / 方法不开放 / 网关不可达都不得引导重新配对：只有凭据失效的 guidance 才给这个入口。
        ErrorActionRow(
            plan = plan,
            supported = CRON_ERROR_ENTRIES,
            onEntry = { entry ->
                when (entry) {
                    ErrorActionEntry.OPEN_PAIRING, ErrorActionEntry.OPEN_GATEWAY_ADDRESS -> onPair()
                    else -> {}
                }
            },
        )
        Spacer(Modifier.height(SpaceSm))
        GhostButton("重试", onRetry, Modifier.fillMaxWidth(), icon = Icons.Rounded.Refresh)
    }
}

@Composable
private fun DesktopCronBlockShell(title: String, body: @Composable () -> Unit) {
    val mq = LocalMq.current
    MqCard(tone = mq.surfaceAlt, padding = SpaceMd) {
        Text(title, style = MaterialTheme.typography.titleSmall, color = mq.text)
        Spacer(Modifier.height(SpaceXsPlus))
        body()
    }
    Spacer(Modifier.height(SpaceSm))
}

/** 读取失败 / 未读 / 没发出去：三态各自如实说，四态文案由 `chatFailureView` 统一呈现。 */
@Composable
private fun DesktopCronStateLine(state: DesktopRead<*>, lastSuccessAtMs: Long) {
    val mq = LocalMq.current
    when (state) {
        is DesktopRead.Ok<*> -> Unit
        is DesktopRead.Pending -> Text("尚未读取；点上方按钮取得回执。", style = MaterialTheme.typography.bodySmall, color = mq.textSoft)
        is DesktopRead.Skipped -> Text("未读取：" + state.reason, style = MaterialTheme.typography.bodySmall, color = mq.textSoft)
        is DesktopRead.Failed -> {
            val view = chatFailureView(state.code, state.message, false, lastSuccessAtMs)
            Text(view.title, style = MaterialTheme.typography.labelMedium, color = mq.text)
            Spacer(Modifier.height(SpaceHairline))
            Text(view.body, style = MaterialTheme.typography.bodySmall, color = mq.textSoft)
        }
    }
}

@Composable
private fun DesktopCronListBlock(state: DesktopRead<DesktopCronListSnapshot>, lastSuccessAtMs: Long) {
    val mq = LocalMq.current
    DesktopCronBlockShell("定时任务 · cron.list") {
        when (state) {
            is DesktopRead.Ok -> {
                val snapshot = state.value
                when {
                    !snapshot.shapeKnown -> Text(
                        "桌面回包里没有可识别的定时任务数组（形状未知），未渲染任何行。",
                        style = MaterialTheme.typography.bodySmall, color = mq.textSoft,
                    )
                    snapshot.rows.isEmpty() -> Text(
                        "桌面台账里没有定时任务（本次回执的数组为空）。",
                        style = MaterialTheme.typography.bodySmall, color = mq.textSoft,
                    )
                    else -> {
                        snapshot.rows.takeLast(CRON_ROWS_SHOWN).forEach { job ->
                            DesktopCronJobCard(job)
                            Spacer(Modifier.height(SpaceSm))
                        }
                        if (snapshot.rows.size > CRON_ROWS_SHOWN) {
                            Text(
                                "仅显示本次回执中的 $CRON_ROWS_SHOWN 条（按桌面回包顺序取末尾 $CRON_ROWS_SHOWN 条）；桌面本次共回执 ${snapshot.rows.size} 条。",
                                style = MaterialTheme.typography.labelSmall, color = mq.textFaint,
                            )
                            Spacer(Modifier.height(SpaceXsPlus))
                        }
                        if (snapshot.unparsedRows > 0) {
                            Text(
                                "另有 ${snapshot.unparsedRows} 行无法识别（形状未知），未渲染。",
                                style = MaterialTheme.typography.labelSmall, color = mq.textFaint,
                            )
                        }
                    }
                }
            }
            else -> DesktopCronStateLine(state, lastSuccessAtMs)
        }
    }
}

@Composable
private fun DesktopCronRunsBlock(state: DesktopRead<DesktopCronRunsSnapshot>, lastSuccessAtMs: Long) {
    val mq = LocalMq.current
    DesktopCronBlockShell("触发记录 · cron.runs") {
        when (state) {
            is DesktopRead.Ok -> {
                val snapshot = state.value
                when {
                    !snapshot.shapeKnown -> Text(
                        "桌面回包里没有可识别的 items 数组（形状未知），未渲染任何行。",
                        style = MaterialTheme.typography.bodySmall, color = mq.textSoft,
                    )
                    snapshot.rows.isEmpty() -> Text(
                        "桌面台账里还没有触发记录（本次回执的 items 数组为空）。",
                        style = MaterialTheme.typography.bodySmall, color = mq.textSoft,
                    )
                    else -> {
                        snapshot.rows.takeLast(CRON_ROWS_SHOWN).forEach { run ->
                            DesktopCronRunCard(run)
                            Spacer(Modifier.height(SpaceSm))
                        }
                        if (snapshot.rows.size > CRON_ROWS_SHOWN) {
                            Text(
                                "仅显示本次回执中的 $CRON_ROWS_SHOWN 条（按桌面回包顺序取末尾 $CRON_ROWS_SHOWN 条）；桌面本次共回执 ${snapshot.rows.size} 条。",
                                style = MaterialTheme.typography.labelSmall, color = mq.textFaint,
                            )
                            Spacer(Modifier.height(SpaceXsPlus))
                        }
                        if (snapshot.unparsedRows > 0) {
                            Text(
                                "另有 ${snapshot.unparsedRows} 行无法识别（形状未知），未渲染。",
                                style = MaterialTheme.typography.labelSmall, color = mq.textFaint,
                            )
                        }
                    }
                }
            }
            else -> DesktopCronStateLine(state, lastSuccessAtMs)
        }
    }
}

@Composable
private fun DesktopCronJobCard(job: DesktopCronJob) {
    val mq = LocalMq.current
    MqCard(tone = mq.surface, padding = SpaceMd) {
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.Top) {
            Column(Modifier.weight(1f)) {
                Text(desktopCronText(job.message, "未知（桌面未上报 message）"), style = MaterialTheme.typography.titleSmall, color = mq.text, maxLines = 1)
                Spacer(Modifier.height(SpaceHairline))
                Text(job.id, style = MaterialTheme.typography.labelSmall, color = mq.textFaint, maxLines = 1)
                Spacer(Modifier.height(SpaceXs))
                Text(desktopCronJobLine(job), style = MaterialTheme.typography.labelSmall, color = mq.textSoft)
                Text(desktopCronJobMetaLine(job), style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
            }
            Spacer(Modifier.width(SpaceSm))
            Tag("桌面 · 只读")
        }
    }
}

@Composable
private fun DesktopCronRunCard(run: DesktopCronRun) {
    val mq = LocalMq.current
    MqCard(tone = mq.surface, padding = SpaceMd) {
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.Top) {
            Column(Modifier.weight(1f)) {
                Text(desktopCronText(run.message, "未知（桌面未上报 message）"), style = MaterialTheme.typography.titleSmall, color = mq.text, maxLines = 1)
                Spacer(Modifier.height(SpaceHairline))
                Text(run.id, style = MaterialTheme.typography.labelSmall, color = mq.textFaint, maxLines = 1)
                Spacer(Modifier.height(SpaceXs))
                Text(desktopCronRunLine(run), style = MaterialTheme.typography.labelSmall, color = mq.textSoft)
            }
            Spacer(Modifier.width(SpaceSm))
            Tag("桌面 · 只读")
        }
    }
}
