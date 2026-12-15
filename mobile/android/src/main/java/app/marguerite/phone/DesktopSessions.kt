package app.marguerite.phone

/**
 * 桌面会话 · 只读回读的数据层：纯解析 + 诚实口径，不碰网络、不写任何状态。
 *
 * 形状依据（2026-12-14 实读 core 源码，逐字段对齐，不是猜的）：
 *  - `sessions.list`     → `core/src/gateway/sessions.rs::sessions_list`（DB + context 台账双轨合并）
 *  - `sessions.get`      → `core/src/gateway/sessions.rs::sessions_get` / `session_item`
 *  - `sessions.timeline` → `core/src/gateway/session_timeline.rs::timeline`
 *  - `task.receipt`      → `core/src/gateway/task_receipt.rs::task_receipt`
 *  - 帧层提升：payload 里 `ok:false` 会被 `core/src/gateway/protocol.rs::ok_frame` 提升成外层
 *    `ok:false`（`error.code` / `error.message` + 原始 `payload`）。所以业务失败在手机端是
 *    [RpcResult.ServerError]，而 `sessions_list` 的降级回包（DB 读失败、只剩台账兜底行）仍能从
 *    `ServerError.payload` 里读到真实行 —— 必须如实渲染并标降级，不得当成「桌面没有会话」。
 *
 * 三条纪律：
 *  1. 字段缺失 / null / 类型不对一律 null → 界面写「未知」，绝不补 0、绝不默认成功态；
 *  2. 形状无法识别时不得当成「桌面没有会话」，也不得崩溃（`shapeKnown=false`）；
 *  3. 「已回读 / 已同步」只由真实成功回执支撑（见 [desktopSessionsSyncLine]）。
 */

private const val UNKNOWN = "未知"

// ---------- 读取结果 ----------

/**
 * 单个来源的读取结果。四态分开：没读 / 读到 / 真实失败 / **没发出去**。
 * 通道中途断开时后续方法根本没有请求过，写成「已失败」或「已读」都是编造。
 */
sealed class DesktopRead<out T> {
    /** 还没读。 */
    object Pending : DesktopRead<Nothing>()

    data class Ok<T>(val value: T) : DesktopRead<T>()

    /** 真实失败：code 原样保留，交给 [chatFailureView] 渲染四态。 */
    data class Failed(val code: String, val message: String) : DesktopRead<Nothing>()

    /** 通道在本次回读中途断开或被拒：这个方法没有发出去。 */
    data class Skipped(val reason: String) : DesktopRead<Nothing>()
}

/** 一次读取的失败记录（code/message 原样，UI 只做呈现）。 */
data class DesktopReadFailure(val code: String, val message: String, val atMs: Long)

// ---------- sessions.list ----------

/**
 * `sessions.list` 的一行。字段名对齐 `sessions_list` 的行对象；
 * 任何字段缺失 / null / 类型不对都留 null（界面写「未知」），**不补 0、不默认成功态**。
 */
data class DesktopSessionRow(
    val key: String,
    val title: String?,
    val surface: String?,
    val sessionKind: String?,
    val messageCount: Int?,
    val updatedAtMs: Long?,
    val runStatus: String?,
    val terminalStatus: String?,
    val attemptKnown: Boolean?,
    val failureCode: String?,
    val failureMessage: String?,
    val lastTaskId: String?,
    val lastTaskStatus: String?,
    val startedAtMs: Long?,
    val finishedAtMs: Long?,
    val projectPath: String?,
)

data class DesktopSessionsSnapshot(
    val rows: List<DesktopSessionRow>,
    /** false = 回包里没有可识别的 `sessions` 数组；不得当成「桌面没有会话」。 */
    val shapeKnown: Boolean,
    /** 回包里无法识别的行数（不是对象 / 没有会话键）：如实报数，不静默丢。 */
    val unparsedRows: Int,
    /** payload 的 `ok`；null = 字段缺失。 */
    val payloadOk: Boolean?,
    val degraded: Boolean?,
    val error: String,
    val fetchedAtMs: Long,
)

/** 单个会话的详情：三个来源各自如实报状态，互不掩盖。 */
data class DesktopSessionDetail(
    val key: String,
    val meta: DesktopRead<DesktopSessionMeta>,
    val timeline: DesktopRead<DesktopTimelineView>,
    val receipt: DesktopRead<DesktopReceiptView>,
    val loadedAtMs: Long,
)

// ---------- 字段读取（防御：形状未知一律 null，绝不抛） ----------

private fun JVal.fieldOrNull(key: String): JVal? = opt(key)?.takeIf { it !is JVal.JNull }

private fun JVal.textOrNull(key: String): String? = fieldOrNull(key)?.asStr()?.trim()?.takeIf { it.isNotEmpty() }

private fun JVal.numOrNull(key: String): Long? = when (val v = fieldOrNull(key)) {
    is JVal.JNum -> v.v.toLong()
    is JVal.JStr -> v.v.trim().toLongOrNull()
    else -> null
}

private fun JVal.countOrNull(key: String): Int? = numOrNull(key)?.toInt()

private fun JVal.boolOrNull(key: String): Boolean? = fieldOrNull(key)?.asBool()

/** 毫秒时间戳：≤0 是 core 解析失败后的兜底值（`rfc3339_to_ms` 失败返回 0），按未知处理，不渲染成 1970。 */
private fun JVal.msOrNull(key: String): Long? = numOrNull(key)?.takeIf { it > 0L }

private fun JVal.objOrNull(key: String): JVal.JObj? = fieldOrNull(key) as? JVal.JObj

private fun parseRow(item: JVal): DesktopSessionRow? {
    val obj = item as? JVal.JObj ?: return null
    val key = obj.textOrNull("key") ?: obj.textOrNull("sessionKey") ?: obj.textOrNull("session") ?: return null
    val failure = obj.objOrNull("failure")
    val lastTask = obj.objOrNull("lastTask")
    return DesktopSessionRow(
        key = key,
        title = obj.textOrNull("title") ?: obj.textOrNull("summary"),
        surface = obj.textOrNull("surface"),
        sessionKind = obj.textOrNull("sessionKind"),
        messageCount = obj.countOrNull("messageCount"),
        updatedAtMs = obj.msOrNull("updatedAt") ?: obj.msOrNull("lastActiveAt"),
        runStatus = obj.textOrNull("runStatus") ?: obj.textOrNull("status"),
        terminalStatus = obj.textOrNull("terminalStatus"),
        attemptKnown = obj.boolOrNull("attemptKnown"),
        failureCode = failure?.textOrNull("code"),
        failureMessage = failure?.textOrNull("message"),
        lastTaskId = lastTask?.textOrNull("taskId"),
        lastTaskStatus = lastTask?.textOrNull("status"),
        startedAtMs = obj.msOrNull("startedAtMs"),
        finishedAtMs = obj.msOrNull("finishedAtMs"),
        projectPath = obj.textOrNull("projectPath"),
    )
}

/**
 * `sessions.list` 回包 → 快照。
 * 形状未知（payload 不是对象 / 没有 `sessions` 数组 / `sessions` 不是数组）时 `shapeKnown=false`，
 * 行列表为空但**不代表桌面没有会话**；数组里无法识别的行计入 [DesktopSessionsSnapshot.unparsedRows]。
 */
fun parseDesktopSessions(payload: JVal, fetchedAtMs: Long): DesktopSessionsSnapshot {
    val root = payload as? JVal.JObj
        ?: return DesktopSessionsSnapshot(emptyList(), false, 0, null, null, "", fetchedAtMs)
    val items = (root.opt("sessions") as? JVal.JArr)?.items
        ?: return DesktopSessionsSnapshot(
            emptyList(), false, 0,
            root.boolOrNull("ok"), root.boolOrNull("degraded"), root.textOrNull("error").orEmpty(), fetchedAtMs,
        )
    val rows = ArrayList<DesktopSessionRow>()
    var unparsed = 0
    for (item in items) {
        val row = parseRow(item)
        if (row == null) unparsed++ else rows.add(row)
    }
    return DesktopSessionsSnapshot(
        rows = rows,
        shapeKnown = true,
        unparsedRows = unparsed,
        payloadOk = root.boolOrNull("ok"),
        degraded = root.boolOrNull("degraded"),
        error = root.textOrNull("error").orEmpty(),
        fetchedAtMs = fetchedAtMs,
    )
}

// ---------- sessions.get ----------

data class DesktopSessionMeta(
    val key: String,
    val title: String?,
    val surface: String?,
    val sessionKind: String?,
    val messageCount: Int?,
    val createdAtMs: Long?,
    val updatedAtMs: Long?,
    val runStatus: String?,
    val projectPath: String?,
)

/** `{ok:true, session:{...}}`；没有可识别的 `session` 对象时返回 null（形状未知，不得编造）。 */
fun parseDesktopSessionMeta(payload: JVal): DesktopSessionMeta? {
    val root = payload as? JVal.JObj ?: return null
    val session = root.objOrNull("session") ?: return null
    val key = session.textOrNull("key") ?: session.textOrNull("sessionKey") ?: session.textOrNull("session") ?: return null
    return DesktopSessionMeta(
        key = key,
        title = session.textOrNull("title") ?: session.textOrNull("summary"),
        surface = session.textOrNull("surface"),
        sessionKind = session.textOrNull("sessionKind"),
        messageCount = session.countOrNull("messageCount"),
        createdAtMs = session.msOrNull("createdAt"),
        updatedAtMs = session.msOrNull("updatedAt"),
        runStatus = session.textOrNull("runStatus") ?: session.textOrNull("status"),
        projectPath = session.textOrNull("projectPath"),
    )
}

// ---------- sessions.timeline ----------

data class DesktopTimelineEvent(
    val kind: String?,
    val lane: String?,
    val status: String?,
    val label: String?,
    val tsMs: Long?,
    val source: String?,
)

data class DesktopTimelineView(
    val session: String?,
    val events: List<DesktopTimelineEvent>,
    /** false = 回包里没有可识别的 `events` 数组。 */
    val shapeKnown: Boolean,
    val totalEvents: Int?,
    val scopeReturned: Int?,
    val scopeTruncated: Boolean?,
    val empty: Boolean?,
    val rerun: Boolean?,
    val rerunReason: String?,
    val busSource: String?,
    val busEvents: Int?,
)

fun parseDesktopTimeline(payload: JVal): DesktopTimelineView? {
    val root = payload as? JVal.JObj ?: return null
    val items = (root.opt("events") as? JVal.JArr)?.items ?: return null
    val scopeTotals = root.objOrNull("scopeTotals")
    val totals = root.objOrNull("totals")
    val capabilities = root.objOrNull("capabilities")
    val sources = root.objOrNull("sources")
    return DesktopTimelineView(
        session = root.textOrNull("session"),
        events = items.map { item ->
            val e = item as? JVal.JObj
            DesktopTimelineEvent(
                kind = e?.textOrNull("kind"),
                lane = e?.textOrNull("lane"),
                status = e?.textOrNull("status"),
                label = e?.textOrNull("label"),
                tsMs = e?.msOrNull("ts"),
                source = e?.textOrNull("source"),
            )
        },
        shapeKnown = true,
        totalEvents = totals?.countOrNull("events"),
        scopeReturned = scopeTotals?.countOrNull("returned"),
        scopeTruncated = scopeTotals?.boolOrNull("truncated"),
        empty = root.boolOrNull("empty"),
        rerun = capabilities?.boolOrNull("rerun"),
        rerunReason = capabilities?.textOrNull("rerunReason"),
        busSource = sources?.textOrNull("eventBus"),
        busEvents = sources?.countOrNull("busEvents"),
    )
}

// ---------- task.receipt ----------

data class DesktopReceiptCounts(
    val userTurns: Int?,
    val assistantTurns: Int?,
    val toolCalls: Int?,
    val toolFailures: Int?,
    val toolUnknown: Int?,
    val changes: Int?,
    val artifacts: Int?,
    val artifactsPresent: Int?,
)

data class DesktopReceiptView(
    val sessionKey: String?,
    val terminalStatus: String?,
    val deliveryStatus: String?,
    val verificationStatus: String?,
    val passedChecks: Int?,
    val totalChecks: Int?,
    val scopeDegraded: Boolean?,
    val scopeNote: String?,
    /** null = 字段缺失 / 不是数组；空列表 = 桌面明确回了「没有未证实项」。 */
    val unattested: List<String>?,
    val counts: DesktopReceiptCounts?,
)

fun parseDesktopReceipt(payload: JVal): DesktopReceiptView? {
    val root = payload as? JVal.JObj ?: return null
    // `task.receipt` 的成功回包恒带 `terminalStatus`；没有它就认不出这是回执，不得当成「已交付」。
    if (!root.has("terminalStatus")) return null
    val delivery = root.objOrNull("delivery")
    val verification = root.objOrNull("verification")
    val scope = root.objOrNull("scope")
    val counts = root.objOrNull("counts")
    val unattested = (root.opt("unattested") as? JVal.JArr)?.items?.mapNotNull { (it as? JVal.JObj)?.textOrNull("code") }
    return DesktopReceiptView(
        sessionKey = root.objOrNull("session")?.textOrNull("key"),
        terminalStatus = root.textOrNull("terminalStatus"),
        deliveryStatus = delivery?.textOrNull("status"),
        verificationStatus = verification?.textOrNull("status"),
        passedChecks = verification?.countOrNull("passedChecks"),
        totalChecks = verification?.countOrNull("totalChecks"),
        scopeDegraded = scope?.boolOrNull("degraded"),
        scopeNote = scope?.textOrNull("note"),
        unattested = unattested,
        counts = counts?.let {
            DesktopReceiptCounts(
                userTurns = it.countOrNull("userTurns"),
                assistantTurns = it.countOrNull("assistantTurns"),
                toolCalls = it.countOrNull("toolCalls"),
                toolFailures = it.countOrNull("toolFailures"),
                toolUnknown = it.countOrNull("toolUnknown"),
                changes = it.countOrNull("changes"),
                artifacts = it.countOrNull("artifacts"),
                artifactsPresent = it.countOrNull("artifactsPresent"),
            )
        },
    )
}

// ---------- 诚实口径（纯函数，JVM 单测直接断言） ----------

/**
 * 相位闸门：通道不是 READY 时**一行桌面会话都不许画**（旧回包冒充当前状态就是假就绪）。
 * 与 `ui/Mcp.kt` 的 `gatewayRowsVisible` 同一纪律。
 */
fun desktopSessionsVisible(phase: RpcPhase): Boolean = phase == RpcPhase.READY

/**
 * 「已回读」类断言的唯一口径：只有真实成功回执才写「已回读」；
 * 降级回执、通道未就绪、尚未读取一律写清状态 + 最近一次成功回执时间（从未成功过就如实写）。
 * 任何分支都不得出现「在线 / 已同步」。
 */
fun desktopSessionsSyncLine(phase: RpcPhase, snapshot: DesktopSessionsSnapshot?, lastSuccessAtMs: Long): String {
    val last = if (lastSuccessAtMs > 0) fmtTime(lastSuccessAtMs, "MM月dd日 HH:mm:ss") else "从未成功过"
    return when {
        phase != RpcPhase.READY -> "通道未就绪（${phase.label()}）· 最近一次成功回执：$last"
        snapshot == null -> "尚未取得桌面会话回执 · 最近一次成功回执：$last"
        snapshot.payloadOk == false || snapshot.degraded == true ->
            "本次为降级回执（${snapshot.error.ifBlank { "桌面未给出原因" }}）· 最近一次成功回执：$last"
        else -> "已回读 · 本次回执 ${fmtTime(snapshot.fetchedAtMs, "MM月dd日 HH:mm:ss")}"
    }
}

/** 文本字段展示：null = 桌面没给，写「未知」。 */
fun desktopText(value: String?, fallback: String = "未知（桌面未上报）"): String = value?.takeIf { it.isNotBlank() } ?: fallback

/** 计数展示：null 写「未知」而不是 0（0 是「真的报了 0」的有信息量断言）。 */
fun desktopCountText(count: Int?): String = if (count == null) UNKNOWN else count.toString()

/** 时间展示：null / ≤0 写「未知」，不渲染成 1970。 */
fun desktopTimeText(ms: Long?): String = if (ms == null || ms <= 0L) UNKNOWN else fmtTime(ms, "MM月dd日 HH:mm:ss")

/** `sessions.list` 行的运行态词表（`apply_run_fields` 的 `runStatus`）；未知取值原样回显，不塌缩成成功态。 */
fun desktopRunStatusLabel(raw: String?): String = when (raw) {
    null -> "未知（桌面未上报运行态）"
    "running" -> "运行中"
    "idle" -> "空闲"
    "succeeded" -> "已完成"
    "failed" -> "失败"
    "timeout" -> "超时"
    "cancelled" -> "已取消"
    "partial" -> "部分完成"
    "interrupted" -> "中断"
    "unknown" -> "未知（桌面标记为 unknown）"
    else -> "$raw（未识别的运行态取值）"
}

/** 列表行的回合终态词表（`turn_view` 的 `terminalStatus`）。 */
fun desktopTurnTerminalLabel(raw: String?): String = when (raw) {
    null -> "未知（桌面未给出终态）"
    "failed" -> "失败"
    "timeout" -> "超时"
    "cancelled" -> "已取消"
    "partial" -> "部分完成"
    "interrupted" -> "中断"
    else -> "$raw（未识别的终态取值）"
}

/** `task.receipt` 的终态词表（与列表行的回合终态**不是同一套词**，不许混用）。 */
fun desktopReceiptTerminalLabel(raw: String?): String = when (raw) {
    null -> "未知（桌面未给出终态）"
    "verified" -> "已验证"
    "accepted_unverified" -> "人工接受（未验证）"
    "failed" -> "失败"
    "unverified" -> "未验证"
    else -> "$raw（未识别的终态取值）"
}

fun desktopDeliveryLabel(raw: String?): String = when (raw) {
    null -> "未知（桌面未上报）"
    "delivered" -> "已交付"
    "not_delivered" -> "未交付"
    else -> "$raw（未识别的交付取值）"
}

fun desktopVerificationLabel(raw: String?): String = when (raw) {
    null -> "未知（桌面未上报）"
    "passed" -> "已通过（机器验证）"
    "failed" -> "失败"
    "unverified" -> "未验证"
    "unknown" -> "未知（桌面标记为 unknown）"
    else -> "$raw（未识别的验证取值）"
}

/** 列表行第二行：来源面 + 消息数 + 更新时间，逐格「未知」兜底。 */
fun desktopSessionRowLine(row: DesktopSessionRow): String = listOf(
    "桌面 · " + desktopText(row.surface),
    "消息 " + desktopCountText(row.messageCount),
    "更新 " + desktopTimeText(row.updatedAtMs),
).joinToString(" · ")

/** 列表行第三行：运行态 + 回合终态 + 回合记录 + 失败原因；未知就写未知，绝不写「正常」。 */
fun desktopSessionStateLine(row: DesktopSessionRow): String {
    val parts = ArrayList<String>()
    parts += "运行态 " + desktopRunStatusLabel(row.runStatus)
    parts += "终态 " + desktopTurnTerminalLabel(row.terminalStatus)
    when (row.attemptKnown) {
        false -> parts += "无回合记录"
        null -> parts += "回合记录未知"
        true -> Unit
    }
    if (row.failureCode != null || row.failureMessage != null) {
        parts += "失败 " + listOfNotNull(row.failureCode, row.failureMessage).joinToString("：")
    }
    return parts.joinToString(" · ")
}

/**
 * 防御性第二道：帧层放行（`ok:true`）但 payload 自己写了 `ok:false` 的网关。
 * 当前 core 用 `ok_frame` 把这种情况提升成帧级失败，这里只防旧版本 / 非 conforming 网关。
 */
fun desktopPayloadFailure(payload: JVal): Pair<String, String>? {
    val root = payload as? JVal.JObj ?: return null
    if (root.boolOrNull("ok") != false) return null
    val code = root.textOrNull("code") ?: "UNKNOWN"
    val message = root.textOrNull("error") ?: root.textOrNull("message").orEmpty()
    return code to message
}

/** 一次 RPC 结果 → [DesktopRead]：帧级失败、业务失败、形状未知三种分开，不许合成「已读」。 */
fun <T> desktopReadSource(result: RpcResult, parse: (JVal) -> T?): DesktopRead<T> = when (result) {
    is RpcResult.Ok -> {
        val failure = desktopPayloadFailure(result.payload)
        when {
            failure != null -> DesktopRead.Failed(failure.first, failure.second)
            else -> parse(result.payload)?.let { DesktopRead.Ok(it) }
                ?: DesktopRead.Failed("SHAPE_UNKNOWN", "桌面回包的形状无法识别（缺少必要字段），未渲染任何内容。")
        }
    }
    is RpcResult.ServerError -> DesktopRead.Failed(result.code, result.message)
    RpcResult.AuthRejected -> DesktopRead.Failed("UNAUTHORIZED", "")
    RpcResult.Unreachable -> DesktopRead.Failed("UNREACHABLE", "")
}
