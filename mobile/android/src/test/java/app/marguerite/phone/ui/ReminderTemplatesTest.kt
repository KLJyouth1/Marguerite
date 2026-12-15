package app.marguerite.phone.ui

import android.content.Context
import app.marguerite.phone.reminders.ReminderScheduler
import app.marguerite.phone.reminders.ReminderStore
import app.marguerite.phone.reminders.ReminderTrigger
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config

/**
 * S6 定时任务模板（本机侧）。
 *
 * 判据：
 * 1. 四个模板齐全（今日邮件速览 / 今日会议准备 / 订阅扣费检查 / 每周健康训练）；
 * 2. 每个模板五段式齐全（标题 / 一句话用途 / 触发周期 / 会发生什么 / 怎么改或删）；
 * 3. 生成的是**本机提醒**，文案不得声称不存在的能力（读邮件、读日历、查账单、云端执行、同步到桌面）；
 * 4. 批量排模板逐项给结果，成功的项必须真的落在本机台账里。
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class ReminderTemplatesTest {
    private val nowMs = 1_700_000_000_000L

    private fun context(): Context = RuntimeEnvironment.getApplication()

    private fun clearReminderPrefs() {
        context().getSharedPreferences(ReminderStore.PREFS, Context.MODE_PRIVATE).edit().clear().commit()
        context().getSharedPreferences("a4_reminder_delivery", Context.MODE_PRIVATE).edit().clear().commit()
    }

    /** 文案里绝不许出现的「能力宣称」——没有的能力一句都不许暗示。 */
    private val forbiddenClaims = listOf(
        "已同步到桌面",
        "已同步到云端",
        "已同步",
        "云端已执行",
        "已读邮件",
        "已读取邮件",
        "已读日历",
        "已读取日历",
        "已查账单",
        "自动发送",
        "已替你",
    )

    @Test fun fourTemplatesCoverTheTodayCategories() {
        val titles = reminderTemplates.map { it.title }
        listOf("今日邮件速览", "今日会议准备", "订阅扣费检查", "每周健康训练").forEach { expected ->
            assertTrue("缺少模板：$expected（实际：$titles）", titles.contains(expected))
        }
        assertEquals(4, reminderTemplates.size)
        assertEquals("模板 key 不能重复", reminderTemplates.size, reminderTemplates.map { it.key }.toSet().size)
    }

    @Test fun everyTemplateCarriesAllFiveSections() {
        reminderTemplates.forEach { template ->
            assertTrue("${template.key} 缺标题", template.title.isNotBlank())
            val labels = template.sections().map { it.first }
            assertEquals("${template.key} 的五段式小标题不对", listOf("用途", "触发周期", "会发生什么", "怎么改或删"), labels)
            template.sections().forEach { (label, body) ->
                assertTrue("${template.key} 的「$label」不能为空", body.isNotBlank())
            }
        }
    }

    @Test fun templateCopyNeverClaimsCapabilitiesThatDoNotExist() {
        reminderTemplates.forEach { template ->
            val copy = listOf(template.title, template.purpose, template.cadence, template.whatHappens, template.howToChange, template.reminderMessage)
                .joinToString("\n")
            forbiddenClaims.forEach { claim ->
                assertFalse("${template.key} 的文案不得宣称「$claim」：$copy", copy.contains(claim))
            }
        }
    }

    @Test fun templateCopyAlwaysSaysItIsLocalOnly() {
        reminderTemplates.forEach { template ->
            assertTrue(
                "${template.key} 必须明说不会替你做那件事：${template.whatHappens}",
                template.whatHappens.contains("不会"),
            )
            assertTrue(
                "${template.key} 必须明说只在这台手机上：${template.whatHappens}",
                template.whatHappens.contains("这台手机"),
            )
            assertTrue(
                "${template.key} 必须明说不同步到桌面或云端：${template.whatHappens}",
                template.whatHappens.contains("不会同步到桌面或云端"),
            )
            assertTrue(
                "${template.key} 的周期必须如实说明本机只能按间隔算：${template.cadence}",
                template.cadence.contains("间隔"),
            )
        }
    }

    @Test fun everyTemplateTriggerIsALocalInterval() {
        reminderTemplates.forEach { template ->
            val trigger = template.trigger
            assertTrue("${template.key} 必须是固定间隔触发，实际：$trigger", trigger is ReminderTrigger.Every)
            val seconds = (trigger as ReminderTrigger.Every).intervalSeconds
            assertTrue("${template.key} 的间隔不得低于调度下限", seconds >= app.marguerite.phone.reminders.MIN_EVERY_INTERVAL_SECONDS)
        }
        val mail = reminderTemplates.first { it.key == "mail-digest" }
        assertEquals(86_400L, (mail.trigger as ReminderTrigger.Every).intervalSeconds)
        val weekly = reminderTemplates.first { it.key == "weekly-training" }
        assertEquals(7 * 86_400L, (weekly.trigger as ReminderTrigger.Every).intervalSeconds)
        val monthly = reminderTemplates.first { it.key == "subscription-check" }
        assertEquals(30 * 86_400L, (monthly.trigger as ReminderTrigger.Every).intervalSeconds)
    }

    @Test fun creatingFromTemplateArmsALocalReminderOnly() {
        clearReminderPrefs()
        val template = reminderTemplates.first { it.key == "mail-digest" }
        val result = createTemplateReminder(context(), template, nowMs)
        assertTrue("排期被拒时必须给出原因：$result", result is BatchItemResult.Ok)
        val ok = result as BatchItemResult.Ok
        assertEquals(template.reminderId, ok.id)
        assertTrue("回执必须写明仅本机：${ok.note}", ok.note.contains("仅本机"))
        assertTrue("回执必须写明未同步到 core 台账：${ok.note}", ok.note.contains("未同步"))
        forbiddenClaims.forEach { claim -> assertFalse("回执不得宣称「$claim」：${ok.note}", ok.note.contains(claim)) }

        val record = ReminderStore(context()).all().single { it.id == template.reminderId }
        assertEquals(template.title, record.title)
        assertEquals(template.reminderMessage, record.message)
        assertTrue(record.trigger is ReminderTrigger.Every)
        assertEquals(nowMs + 86_400_000L, record.nextFireMs)
        // 记录本身也不得带任何跨端宣称。
        assertFalse(record.message.contains("同步"))
        ReminderScheduler.cancel(context(), template.reminderId)
        clearReminderPrefs()
    }

    @Test fun rearmingTheSameTemplateDoesNotCreateASecondAlarm() {
        clearReminderPrefs()
        val template = reminderTemplates.first { it.key == "meeting-prep" }
        createTemplateReminder(context(), template, nowMs)
        createTemplateReminder(context(), template, nowMs + 10_000L)
        val records = ReminderStore(context()).all().filter { it.id == template.reminderId }
        assertEquals("同一模板重复排期只更新同一个提醒", 1, records.size)
        ReminderScheduler.cancel(context(), template.reminderId)
        clearReminderPrefs()
    }

    @Test fun creatingAllTemplatesGivesPerItemResults() {
        clearReminderPrefs()
        val report = createAllTemplateReminders(context(), nowMs)
        assertEquals(4, report.results.size)
        assertEquals(reminderTemplates.map { it.reminderId }, report.results.map { it.id })
        assertEquals(4, report.succeeded.size)
        assertEquals(0, report.failed.size)
        val stored = ReminderStore(context()).all().map { it.id }.toSet()
        reminderTemplates.forEach { template ->
            assertTrue("${template.key} 必须真的落在本机台账里", stored.contains(template.reminderId))
        }
        reminderTemplates.forEach { ReminderScheduler.cancel(context(), it.reminderId) }
        clearReminderPrefs()
    }

    @Test fun cancellingRemovesTheLocalRecordAndSaysNothingAboutCore() {
        clearReminderPrefs()
        val template = reminderTemplates.first { it.key == "subscription-check" }
        createTemplateReminder(context(), template, nowMs)
        assertTrue(ReminderStore(context()).all().any { it.id == template.reminderId })
        cancelTemplateReminder(context(), template)
        assertFalse(ReminderStore(context()).all().any { it.id == template.reminderId })
        clearReminderPrefs()
    }

    @Test fun templateReminderStateIsVisibleAndHonest() {
        clearReminderPrefs()
        val template = reminderTemplates.first { it.key == "weekly-training" }
        createTemplateReminder(context(), template, nowMs)
        val record = ReminderStore(context()).all().single { it.id == template.reminderId }
        val state = reminderExecutionState(record, reminderExecutionEvidence(context(), record), nowMs)
        assertEquals("已排上但还没到点：进行中", ExecutionState.Running, state)
        assertEquals("进行中", executionStateLabel(state))
        ReminderScheduler.cancel(context(), template.reminderId)
        clearReminderPrefs()
    }
}
