package app.marguerite.phone.ui

import android.content.Context
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Notifications
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import app.marguerite.phone.now
import app.marguerite.phone.reminders.ReminderRecord
import app.marguerite.phone.reminders.ReminderScheduler
import app.marguerite.phone.reminders.ReminderStore
import app.marguerite.phone.reminders.ReminderTrigger

// ── S6 定时任务模板（本机侧）──────────────────────────────────────────────────
//
// 纪律：模板只生成**本机提醒**。它不会替你读邮件、读日历、查账单，也不会同步到桌面或云端 ——
// 没有的能力一句都不许暗示；每张卡片的「会发生什么」都必须把这条边界写出来。

private const val DAY_SECONDS = 86_400L
private const val WEEK_SECONDS = 7 * DAY_SECONDS
private const val MONTH_SECONDS = 30 * DAY_SECONDS

/** 模板提醒在 A4 台账里的 id 前缀；同一模板重复排期只更新同一个闹钟，不产生第二条。 */
const val TEMPLATE_ID_PREFIX = "tpl:"

/**
 * 模板五段式：标题 / 一句话用途 / 触发周期 / 会发生什么 / 怎么改或删。
 * 措辞用大白话，且不得声称不存在的能力。
 */
data class ReminderTemplate(
    val key: String,
    val title: String,
    val purpose: String,
    val cadence: String,
    val whatHappens: String,
    val howToChange: String,
    val trigger: ReminderTrigger,
    val reminderMessage: String,
) {
    val reminderId: String get() = TEMPLATE_ID_PREFIX + key

    /** 标题之外的四个小标题及其正文；单测按它对账，缺一段就红。 */
    fun sections(): List<Pair<String, String>> = listOf(
        "用途" to purpose,
        "触发周期" to cadence,
        "会发生什么" to whatHappens,
        "怎么改或删" to howToChange,
    )
}

/** 四个模板：今日邮件速览 / 今日会议准备 / 订阅扣费检查 / 每周健康训练。 */
val reminderTemplates: List<ReminderTemplate> = listOf(
    ReminderTemplate(
        key = "mail-digest",
        title = "今日邮件速览",
        purpose = "每天提醒你把邮箱过一遍，别让要紧的邮件压着。",
        cadence = "从你启用那一刻起，每 24 小时提醒一次。本机提醒只能按间隔算，不能指定「每天 8 点」。",
        whatHappens = "到点在这台手机上弹一条通知，提醒你现在去看邮箱。它不会替你读邮件、不会生成摘要，也不会同步到桌面或云端。",
        howToChange = "再点一次「排本机提醒」就按新的时间重排；点「取消这条提醒」就删掉。改动只影响这台手机。",
        trigger = ReminderTrigger.Every(DAY_SECONDS),
        reminderMessage = "该看今天的邮件了。这只是本机提醒，不会替你读邮箱。",
    ),
    ReminderTemplate(
        key = "meeting-prep",
        title = "今日会议准备",
        purpose = "每天提醒你把今天的会议提前过一遍，别到点才现找材料。",
        cadence = "从你启用那一刻起，每 24 小时提醒一次。本机提醒只能按间隔算，不能指定钟点。",
        whatHappens = "到点在这台手机上弹一条通知，提醒你把今天的会议要点列出来。它不会读你的日历、不会查出会议时间，也不会同步到桌面或云端。",
        howToChange = "再点一次「排本机提醒」就按新的时间重排；点「取消这条提醒」就删掉。改动只影响这台手机。",
        trigger = ReminderTrigger.Every(DAY_SECONDS),
        reminderMessage = "把今天的会议提前过一遍。这只是本机提醒，不会读你的日历。",
    ),
    ReminderTemplate(
        key = "subscription-check",
        title = "订阅扣费检查",
        purpose = "定期提醒你检查订阅扣费，别让自动续费悄悄溜走。",
        cadence = "从你启用那一刻起，每 30 天提醒一次。本机提醒只能按间隔算，不能指定钟点。",
        whatHappens = "到点在这台手机上弹一条通知，提醒你翻一遍订阅和账单。它不会查你的账单、不会自动取消订阅，也不会同步到桌面或云端。",
        howToChange = "再点一次「排本机提醒」就按新的时间重排；点「取消这条提醒」就删掉。改动只影响这台手机。",
        trigger = ReminderTrigger.Every(MONTH_SECONDS),
        reminderMessage = "该检查订阅扣费了。这只是本机提醒，不会替你查账单。",
    ),
    ReminderTemplate(
        key = "weekly-training",
        title = "每周健康训练",
        purpose = "每周提醒你把这一周的训练排出来，别等到周末才想起来。",
        cadence = "从你启用那一刻起，每 7 天提醒一次。本机提醒只能按间隔算，不能指定星期几几点。",
        whatHappens = "到点在这台手机上弹一条通知，提醒你安排本周训练。它不会记录你的运动数据、不会替你排训练计划，也不会同步到桌面或云端。",
        howToChange = "再点一次「排本机提醒」就按新的时间重排；点「取消这条提醒」就删掉。改动只影响这台手机。",
        trigger = ReminderTrigger.Every(WEEK_SECONDS),
        reminderMessage = "该安排这一周的训练了。这只是本机提醒，不会替你排训练计划。",
    ),
)

/**
 * 用一个模板排一条本机提醒。
 * 逐项结果：系统接受 = 成功（附真实回执文案，回执里写明未同步到 core 台账）；
 * 被拒 = 失败（附系统给的真实原因）。
 */
fun createTemplateReminder(
    context: Context,
    template: ReminderTemplate,
    nowMs: Long = now(),
): BatchItemResult = when (
    val scheduled = ReminderScheduler.register(
        context,
        template.reminderId,
        template.title,
        template.reminderMessage,
        template.trigger,
        nowMs,
    )
) {
    is ReminderScheduler.Result.Accepted -> BatchItemResult.Ok(template.reminderId, template.title, scheduled.message)
    is ReminderScheduler.Result.Rejected -> BatchItemResult.Failed(template.reminderId, template.title, scheduled.reason)
}

/** 一次把全部模板排上：逐项给结果，部分失败时成功的项必须保留。 */
fun createAllTemplateReminders(context: Context, nowMs: Long = now()): BatchReport = runBatch(
    items = reminderTemplates,
    idOf = { it.reminderId },
    labelOf = { it.title },
    attempt = { createTemplateReminder(context, it, nowMs) },
)

/** 取消一条模板提醒：撤销本机闹钟并删掉本机台账记录；不声称动了 core 台账。 */
fun cancelTemplateReminder(context: Context, template: ReminderTemplate) {
    ReminderScheduler.cancel(context, template.reminderId)
    ReminderStore(context).remove(template.reminderId)
}

@Composable
fun ReminderTemplatesSection(onNotice: (String) -> Unit, onChanged: () -> Unit = {}) {
    val mq = LocalMq.current
    val context = LocalContext.current
    var report by remember { mutableStateOf<BatchReport?>(null) }
    var tick by remember { mutableStateOf(0) }
    val records = remember(tick) { ReminderStore(context).all() }
    val byId = remember(records) { records.associateBy { it.id } }

    Column(Modifier.fillMaxWidth().padding(horizontal = SpaceLg)) {
        MqCard(tone = mq.surfaceAlt, padding = SpaceMd) {
            Text("定时任务模板", style = MaterialTheme.typography.titleSmall, color = mq.text)
            Spacer(Modifier.height(SpaceXs))
            Text(
                "选一个模板，就在这台手机上排一条循环提醒。模板不会替你读邮件、读日历或查账单，也不会同步到桌面或云端。",
                style = MaterialTheme.typography.bodySmall,
                color = mq.textSoft,
            )
            Spacer(Modifier.height(SpaceSm))
            GhostButton(
                "把 ${reminderTemplates.size} 个模板都排上",
                {
                    val next = createAllTemplateReminders(context)
                    report = next
                    tick++
                    onChanged()
                    onNotice(next.summaryLine())
                },
                Modifier.fillMaxWidth(),
                icon = Icons.Rounded.Notifications,
            )
        }
        Spacer(Modifier.height(SpaceSm))
        reminderTemplates.forEach { template ->
            ReminderTemplateCard(
                template = template,
                record = byId[template.reminderId],
                onArm = {
                    val item = createTemplateReminder(context, template)
                    report = BatchReport(listOf(item))
                    tick++
                    onChanged()
                    onNotice(
                        when (item) {
                            is BatchItemResult.Ok -> "已排本机提醒：${template.title}"
                            is BatchItemResult.Failed -> "没排上：${item.reason}"
                            is BatchItemResult.Unknown -> "结果未知：${item.reason}"
                        },
                    )
                },
                onCancel = {
                    cancelTemplateReminder(context, template)
                    tick++
                    onChanged()
                    onNotice("已取消本机提醒：${template.title}；只影响这台手机。")
                },
            )
            Spacer(Modifier.height(SpaceSm))
        }
        report?.let {
            Spacer(Modifier.height(SpaceSm))
            BatchReportCard(it)
        }
    }
}

@Composable
private fun ReminderTemplateCard(
    template: ReminderTemplate,
    record: ReminderRecord?,
    onArm: () -> Unit,
    onCancel: () -> Unit,
) {
    val mq = LocalMq.current
    val context = LocalContext.current
    MqCard(padding = SpaceMd) {
        Text(template.title, style = MaterialTheme.typography.titleSmall, color = mq.text)
        Spacer(Modifier.height(SpaceXs))
        template.sections().forEach { (label, body) ->
            Text(label, style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
            Text(body, style = MaterialTheme.typography.bodySmall, color = mq.textSoft)
            Spacer(Modifier.height(SpaceXs))
        }
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(SpaceSm),
        ) {
            GhostButton(
                if (record == null) "排本机提醒" else "重新排本机提醒",
                onArm,
                Modifier.weight(1f),
                icon = Icons.Rounded.Notifications,
            )
            if (record != null) {
                GhostButton("取消这条提醒", onCancel, Modifier.weight(1f), color = Red)
            }
        }
        if (record != null) {
            Spacer(Modifier.height(SpaceSm))
            ExecutionStateLine(reminderExecutionState(record, reminderExecutionEvidence(context, record), now()))
        }
    }
}
