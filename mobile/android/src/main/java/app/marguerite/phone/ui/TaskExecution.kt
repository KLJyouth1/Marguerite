package app.marguerite.phone.ui

import android.content.Context
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import app.marguerite.phone.Reminders
import app.marguerite.phone.Status
import app.marguerite.phone.Task
import app.marguerite.phone.now
import app.marguerite.phone.reminders.ReminderRecord
import app.marguerite.phone.reminders.ReminderScheduler
import app.marguerite.phone.reminders.ReminderStore

// ── S6 执行力（本机侧）：执行结果可见 + 批量逐项结果 ───────────────────────────
//
// 纪律：
// 1. 「已跳过」≠「已完成」（借鉴 Airflow：skipped 不是 success）。只有真实完成信号
//    （任务被标记完成 / 提醒真的触发且通知真的可见）才允许显示「已完成」。
// 2. 不可得必须显示「未知」：不得补 0、不得编造「未执行 / 失败 / 完成」。
// 3. 批量操作逐项给结果（AIP-193）：任何一项失败或抛错都不影响其它项，成功的项必须保留，
//    失败项必须带原因。
// 4. 这里只读既有台账（Task / ReminderStore / 投递记录），**不新增任何持久化字段**。

/** 一条任务 / 提醒在本机的执行结果。六态互斥且各自可判定。 */
sealed interface ExecutionState {
    /** 进行中：已排进本机闹钟等待触发，或任务本身正在进行。 */
    data object Running : ExecutionState
    /** 已完成：任务被标记完成，或提醒真的触发且通知真的展示出来。 */
    data object Done : ExecutionState
    /** 失败且带原因：原因来自真实记录（投递错误 / 重排被拒 / 系统未确认通知可见）。 */
    data class Failed(val reason: String) : ExecutionState
    /** 已跳过：时刻过了但本机从没排上或从没响过，或提醒被停用且从未触发。它不是完成。 */
    data object Skipped : ExecutionState
    /** 待你确认：设了时间却没拿到系统排期回执，或这条还什么都没开始。 */
    data object AwaitingConfirmation : ExecutionState
    /** 未知：台账 / 投递记录读不到，或证据不足以判定。 */
    data object Unknown : ExecutionState
}

fun executionStateLabel(state: ExecutionState): String = when (state) {
    ExecutionState.Running -> "进行中"
    ExecutionState.Done -> "已完成"
    is ExecutionState.Failed -> "失败"
    ExecutionState.Skipped -> "已跳过"
    ExecutionState.AwaitingConfirmation -> "待你确认"
    ExecutionState.Unknown -> "未知"
}

fun executionStateDetail(state: ExecutionState): String = when (state) {
    ExecutionState.Running -> "已排进本机闹钟，正在等系统触发。"
    ExecutionState.Done -> "本机这一条已经执行完成。"
    is ExecutionState.Failed -> "失败原因：${state.reason}"
    ExecutionState.Skipped -> "这一条没有执行：时刻过了但本机从没排上或从没响过，它不算完成。"
    ExecutionState.AwaitingConfirmation -> "本机还没有任何执行动作，需要你确认。"
    ExecutionState.Unknown -> "本机没有可读的记录，无法判断；不补 0、不编造。"
}

/** 状态徽标颜色只取主题令牌，不写裸色。 */
@Composable
fun executionStateColor(state: ExecutionState): Color {
    val mq = LocalMq.current
    return when (state) {
        ExecutionState.Running -> BlueBright
        ExecutionState.Done -> Green
        is ExecutionState.Failed -> Red
        ExecutionState.Skipped -> Amber
        ExecutionState.AwaitingConfirmation -> mq.textSoft
        ExecutionState.Unknown -> mq.textFaint
    }
}

/**
 * 本机执行证据：全部读自既有台账，不新增持久化字段。
 *
 * [readable] false = 台账或投递记录读不到 → 一律「未知」，不得补 0。
 * [armed] 是否拿到过系统排期回执（Task.reminded 或 A4 台账里有这条记录）。
 * [firedAtMs] 本机投递记录里最近一次真实触发时刻；0 = 本机没有触发记录。
 * [shown] 通知是否真的可见；null = 不可得。
 * [failureReason] 真实失败原因（投递错误 / 重排被拒）；空 = 没有失败记录。
 */
data class ExecutionEvidence(
    val readable: Boolean,
    val armed: Boolean,
    val firedAtMs: Long,
    val shown: Boolean?,
    val failureReason: String,
)

/** 被判定的那一条是什么：任务（带状态）或纯提醒（没有任务状态）。 */
data class ExecutionInput(
    val status: String?,
    val dueMs: Long,
    val enabled: Boolean = true,
)

fun taskExecutionInput(task: Task): ExecutionInput = ExecutionInput(task.status, task.due, true)

fun reminderExecutionInput(record: ReminderRecord): ExecutionInput =
    ExecutionInput(null, record.nextFireMs, record.enabled)

/**
 * 判定优先级（顺序即语义，后面的规则不得盖住前面的真实事实）：
 *
 * 1. 有真实失败记录 → 失败（带原因），不被「已完成」盖住；
 * 2. 任务已标记完成 → 已完成（任务状态来自可读的本机任务台账，与提醒台账无关）；
 * 3. 提醒台账 / 投递记录读不到 → 未知（不补 0、不编造）；
 * 4. 本机真的触发过 → 通知可见=已完成 / 通知不可见=失败（带原因）/ 可见性不可得=未知；
 * 5. 提醒被停用且从未触发 → 已跳过；
 * 6. 任务标为阻塞 → 失败（没有记录原因时如实说明「本机没有记录原因」）；
 * 7. 时刻已过：从未排上=已跳过；排上过但本机没有触发记录=未知（不编造响没响）；
 * 8. 时刻未到：已排上=进行中；没拿到回执=待你确认；
 * 9. 任务进行中 → 进行中；其余 → 待你确认。
 */
fun executionStateOf(input: ExecutionInput, evidence: ExecutionEvidence, nowMs: Long): ExecutionState {
    if (evidence.failureReason.isNotBlank()) return ExecutionState.Failed(evidence.failureReason)
    if (input.status == Status.DONE) return ExecutionState.Done
    if (!evidence.readable) return ExecutionState.Unknown
    if (evidence.firedAtMs > 0L) return when (evidence.shown) {
        true -> ExecutionState.Done
        false -> ExecutionState.Failed("通知没有展示出来（系统未确认可见）")
        null -> ExecutionState.Unknown
    }
    if (!input.enabled) return ExecutionState.Skipped
    if (input.status == Status.BLOCKED) return ExecutionState.Failed("已标为阻塞；本机没有记录具体原因")
    if (input.dueMs > 0L && input.dueMs <= nowMs) {
        return if (!evidence.armed) ExecutionState.Skipped else ExecutionState.Unknown
    }
    if (input.dueMs > 0L) {
        return if (evidence.armed) ExecutionState.Running else ExecutionState.AwaitingConfirmation
    }
    if (input.status == Status.DOING) return ExecutionState.Running
    return ExecutionState.AwaitingConfirmation
}

fun taskExecutionState(task: Task, evidence: ExecutionEvidence, nowMs: Long): ExecutionState =
    executionStateOf(taskExecutionInput(task), evidence, nowMs)

fun reminderExecutionState(record: ReminderRecord, evidence: ExecutionEvidence, nowMs: Long): ExecutionState =
    executionStateOf(reminderExecutionInput(record), evidence, nowMs)

/**
 * 执行结果一览：未知单独成桶并写明「不计入完成或失败」。
 * 变异防线：把未知并进任何一桶都会让本行读数变假。
 */
fun executionOverviewLine(states: List<ExecutionState>): String {
    if (states.isEmpty()) return "本机没有可统计的条目。"
    val done = states.count { it == ExecutionState.Done }
    val running = states.count { it == ExecutionState.Running }
    val failed = states.count { it is ExecutionState.Failed }
    val skipped = states.count { it == ExecutionState.Skipped }
    val waiting = states.count { it == ExecutionState.AwaitingConfirmation }
    val unknown = states.count { it == ExecutionState.Unknown }
    val tail = if (unknown > 0) "；未知项不计入完成或失败。" else "。"
    return "已完成 $done · 进行中 $running · 失败 $failed · 已跳过 $skipped · 待你确认 $waiting · 未知 $unknown$tail"
}

// ── 批量操作：逐项给结果，不整批失败（AIP-193）────────────────────────────────

/** 单项结果。成功 / 失败（带原因）/ 未知（不可得）三态互斥。 */
sealed interface BatchItemResult {
    val id: String
    val label: String

    data class Ok(override val id: String, override val label: String, val note: String) : BatchItemResult
    data class Failed(override val id: String, override val label: String, val reason: String) : BatchItemResult
    data class Unknown(override val id: String, override val label: String, val reason: String) : BatchItemResult
}

data class BatchReport(val results: List<BatchItemResult>) {
    val succeeded: List<BatchItemResult.Ok> get() = results.filterIsInstance<BatchItemResult.Ok>()
    val failed: List<BatchItemResult.Failed> get() = results.filterIsInstance<BatchItemResult.Failed>()
    val unknown: List<BatchItemResult.Unknown> get() = results.filterIsInstance<BatchItemResult.Unknown>()

    fun summaryLine(): String = buildString {
        append("共 ${results.size} 项：成功 ${succeeded.size} 项 · 失败 ${failed.size} 项 · 未知 ${unknown.size} 项")
        if (failed.isNotEmpty()) append("；失败项各自带原因，成功的项已保留。")
        if (unknown.isNotEmpty()) append("；未知项不计入成功或失败。")
    }
}

/**
 * 逐项执行：任何一项失败或抛错都只影响它自己，**绝不整批中止**；
 * 成功的项原样保留，失败项必须带原因，抛错的项如实记成失败并带上异常类名。
 * id 与 label 以入参为准，单项实现不能改写自己那条的归属。
 */
fun <T> runBatch(
    items: List<T>,
    idOf: (T) -> String,
    labelOf: (T) -> String,
    attempt: (T) -> BatchItemResult,
): BatchReport = BatchReport(
    items.map { item ->
        val id = idOf(item)
        val label = labelOf(item)
        val raw = try {
            attempt(item)
        } catch (e: Exception) {
            BatchItemResult.Failed(id, label, "执行时出错：${e.javaClass.simpleName}")
        }
        when (raw) {
            is BatchItemResult.Ok -> raw.copy(id = id, label = label)
            is BatchItemResult.Failed -> raw.copy(id = id, label = label)
            is BatchItemResult.Unknown -> raw.copy(id = id, label = label)
        }
    },
)

// ── 本机执行证据读取（只读既有台账）────────────────────────────────────────────

/** 投递记录由 reminders/ReminderScheduler.kt 写入；这里只读，键名漂移由单测对账。 */
private const val DELIVERY_PREFS = "a4_reminder_delivery"
private const val CORRUPT_KEY = "records.corrupt"

private fun deliveryEvidence(context: Context, reminderId: String): ExecutionEvidence {
    val ledger = context.getSharedPreferences(ReminderStore.PREFS, Context.MODE_PRIVATE)
    val delivery = context.getSharedPreferences(DELIVERY_PREFS, Context.MODE_PRIVATE)
    val shown = if (delivery.contains("last_shown_$reminderId")) {
        delivery.getBoolean("last_shown_$reminderId", false)
    } else {
        null
    }
    val reasons = listOf(
        delivery.getString("last_error_$reminderId", "").orEmpty(),
        delivery.getString("last_rearm_error_$reminderId", "").orEmpty(),
    )
    return ExecutionEvidence(
        // 台账被判定损坏后 ReminderStore.all() 会返回空集；那不是「没有提醒」，是读不到。
        readable = !ledger.contains(CORRUPT_KEY),
        armed = false,
        firedAtMs = delivery.getLong("last_fire_$reminderId", 0L),
        shown = shown,
        failureReason = reasons.firstOrNull { it.isNotBlank() }.orEmpty(),
    )
}

/** 任务侧证据：排期回执来自 Task.reminded 或 A4 台账里那条 task: 记录。 */
fun taskExecutionEvidence(context: Context, task: Task): ExecutionEvidence {
    val reminderId = ReminderScheduler.TASK_ID_PREFIX + task.id
    val base = deliveryEvidence(context, reminderId)
    if (!base.readable) return base
    val armed = task.reminded || ReminderStore(context).all().any { it.id == reminderId }
    return base.copy(armed = armed)
}

/** 提醒侧证据：台账里有记录 = 曾经被系统接受过排期（register 只在 Accepted 时落账）。 */
fun reminderExecutionEvidence(context: Context, record: ReminderRecord): ExecutionEvidence {
    val base = deliveryEvidence(context, record.id)
    return base.copy(armed = true)
}

// ── 批量排本机提醒（逐项给结果）───────────────────────────────────────────────

/**
 * 给一条带截止时刻的任务排本机提醒。
 * 逐项结果：系统接受=成功（附真实回执文案）；被拒=失败（附系统给的真实原因）；
 * 应用内提醒开关关闭时不排，如实记失败并写明原因，不假装排上了。
 */
fun armTaskReminder(
    context: Context,
    task: Task,
    remindersEnabled: Boolean,
    nowMs: Long = now(),
): BatchItemResult {
    if (!remindersEnabled) {
        return BatchItemResult.Failed(task.id, task.title, "应用内提醒开关是关的，没有排提醒")
    }
    // 与单条编辑走同一条通道：先撤销旧版本遗留的 PendingIntent，避免两个接收器各响一次。
    Reminders.cancelLegacyAlarm(context, task.id)
    val reminderId = ReminderScheduler.TASK_ID_PREFIX + task.id
    return when (val scheduled = ReminderScheduler.scheduleOneShot(context, reminderId, task.title, task.title, task.due, nowMs)) {
        is ReminderScheduler.Result.Accepted -> BatchItemResult.Ok(task.id, task.title, scheduled.message)
        is ReminderScheduler.Result.Rejected -> BatchItemResult.Failed(task.id, task.title, scheduled.reason)
    }
}

/** 批量排提醒：逐项给结果，部分失败时成功的项必须保留。 */
fun armTaskReminders(
    context: Context,
    tasks: List<Task>,
    remindersEnabled: Boolean,
    nowMs: Long = now(),
): BatchReport = runBatch(
    items = tasks,
    idOf = { it.id },
    labelOf = { it.title },
    attempt = { armTaskReminder(context, it, remindersEnabled, nowMs) },
)

// ── 呈现（只用既有组件与令牌）─────────────────────────────────────────────────

@Composable
fun ExecutionStateLine(state: ExecutionState, modifier: Modifier = Modifier) {
    val mq = LocalMq.current
    Column(modifier.fillMaxWidth()) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            StatusChip(executionStateLabel(state), executionStateColor(state))
        }
        Spacer(Modifier.height(SpaceXs))
        Text(executionStateDetail(state), style = MaterialTheme.typography.labelSmall, color = mq.textSoft)
    }
}

@Composable
fun BatchReportCard(report: BatchReport, modifier: Modifier = Modifier) {
    val mq = LocalMq.current
    MqCard(modifier = modifier, tone = mq.surfaceAlt, padding = SpaceMd) {
        Text("批量结果 · 逐项", style = MaterialTheme.typography.titleSmall, color = mq.text)
        Spacer(Modifier.height(SpaceXs))
        Text(report.summaryLine(), style = MaterialTheme.typography.labelMedium, color = mq.textSoft)
        Spacer(Modifier.height(SpaceSm))
        report.results.forEach { item ->
            val (badge, color, line) = when (item) {
                is BatchItemResult.Ok -> Triple("成功", Green, item.note)
                is BatchItemResult.Failed -> Triple("失败", Red, item.reason)
                is BatchItemResult.Unknown -> Triple("未知", mq.textFaint, item.reason)
            }
            Row(
                Modifier.fillMaxWidth().padding(vertical = SpaceXs),
                verticalAlignment = Alignment.Top,
            ) {
                StatusChip(badge, color)
                Spacer(Modifier.width(SpaceSm))
                Text(
                    item.label + "：" + line,
                    style = MaterialTheme.typography.bodySmall,
                    color = mq.textSoft,
                    modifier = Modifier.weight(1f),
                )
            }
        }
    }
}
