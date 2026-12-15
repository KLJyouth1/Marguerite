package app.marguerite.phone.reminders

import android.app.PendingIntent
import android.content.Context
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class ReminderSchedulerTest {
    private val now = 1_700_000_000_000L
    private val record = ReminderRecord(
        id = "r1", title = "测试", message = "内容",
        trigger = ReminderTrigger.At(now + 60_000), createdAtMs = now, nextFireMs = now + 60_000,
    )
    private val pending = PendingIntent.getBroadcast(
        RuntimeEnvironment.getApplication(), 1,
        android.content.Intent("test"), PendingIntent.FLAG_IMMUTABLE,
    )

    private class FakeGateway(
        private val exactAllowed: Boolean,
        private val throwOnExact: Boolean = false,
    ) : ReminderScheduler.AlarmGateway {
        var exactCalls = 0
        var inexactCalls = 0
        override fun canScheduleExact() = exactAllowed
        override fun setExact(atMs: Long, intent: PendingIntent) {
            exactCalls++
            if (throwOnExact) throw SecurityException("ROM 拒绝精确闹钟")
        }
        override fun setInexact(atMs: Long, intent: PendingIntent) { inexactCalls++ }
    }

    @Test fun missingManifestReceiver_failsClosedBeforeAlarmCall() {
        val gateway = FakeGateway(true)
        val result = ReminderScheduler.scheduleWithGateway(record, now, false, true, gateway, pending)
        assertTrue(result is ReminderScheduler.Result.Rejected)
        assertEquals(0, gateway.exactCalls + gateway.inexactCalls)
    }

    @Test fun exactAllowed_usesExactAndReportsNoDegradation() {
        val gateway = FakeGateway(true)
        val result = ReminderScheduler.scheduleWithGateway(record, now, true, true, gateway, pending)
        val accepted = result as ReminderScheduler.Result.Accepted
        assertTrue(accepted.exact)
        assertFalse(accepted.degraded)
        assertTrue("排期成功也必须说明 core 台账未同步：${accepted.message}", accepted.message.contains("仅本机"))
        assertEquals(1, gateway.exactCalls)
        assertEquals(0, gateway.inexactCalls)
    }

    @Test fun exactPermissionOff_usesInexactAndMarksDegraded() {
        val gateway = FakeGateway(false)
        val result = ReminderScheduler.scheduleWithGateway(record, now, true, true, gateway, pending)
        val accepted = result as ReminderScheduler.Result.Accepted
        assertFalse(accepted.exact)
        assertTrue(accepted.degraded)
        assertTrue(accepted.message.contains("非精确"))
        assertEquals(1, gateway.inexactCalls)
    }

    @Test fun exactSetThrowsSecurityException_fallsBackOnceToInexact() {
        val gateway = FakeGateway(true, throwOnExact = true)
        val result = ReminderScheduler.scheduleWithGateway(record, now, true, true, gateway, pending)
        val accepted = result as ReminderScheduler.Result.Accepted
        assertFalse(accepted.exact)
        assertTrue(accepted.degraded)
        assertEquals(1, gateway.exactCalls)
        assertEquals(1, gateway.inexactCalls)
    }

    @Test fun expiredOneShot_isRejectedRatherThanScheduledInThePast() {
        val expired = record.copy(nextFireMs = now)
        val gateway = FakeGateway(true)
        val result = ReminderScheduler.scheduleWithGateway(expired, now, true, true, gateway, pending)
        assertTrue(result is ReminderScheduler.Result.Rejected)
        assertEquals(0, gateway.exactCalls + gateway.inexactCalls)
    }

    @Test fun boot_migratesLegacyTasksOnce_withoutRevivingDoneOrUnarmedTasks() {
        val context = RuntimeEnvironment.getApplication()
        context.getSharedPreferences(ReminderStore.PREFS, Context.MODE_PRIVATE).edit().clear().commit()
        context.getSharedPreferences("a4_reminder_migration", Context.MODE_PRIVATE).edit().clear().commit()
        val taskPrefs = context.getSharedPreferences("marguerite", Context.MODE_PRIVATE)
        fun task(id: String, status: String = app.marguerite.phone.Status.TODO, reminded: Boolean = true, note: String = "") =
            app.marguerite.phone.Task(
                id, id, "", status, now + 60_000, emptyList(), note, now - 60_000, reminded,
            )
        val legacy = listOf(
            task("armed"),
            task("chat-created", reminded = false, note = "来自会话：提醒我开会"),
            task("unarmed", reminded = false),
            task("done", status = app.marguerite.phone.Status.DONE),
        )
        taskPrefs.edit().putString(
            "tasks",
            org.json.JSONArray(legacy.map { it.toJson() }).toString(),
        ).putBoolean("notifications", true).commit()

        val first = ReminderScheduler.restoreAfterBoot(context, now)
        assertEquals(2, first.scheduled)
        assertEquals(emptyList<String>(), first.errors)
        assertEquals(setOf("task:armed", "task:chat-created"), ReminderStore(context).all().map { it.id }.toSet())

        // 迁移完成后再出现的旧 JSON 条目不回灌；新代码直接写 A4 台账。
        taskPrefs.edit().putString(
            "tasks",
            org.json.JSONArray(listOf(task("late-old")).map { it.toJson() }).toString(),
        ).commit()
        ReminderScheduler.restoreAfterBoot(context, now)
        assertEquals(
            setOf("task:armed", "task:chat-created"),
            ReminderStore(context).all().map { it.id }.toSet(),
        )
        ReminderScheduler.cancel(context, "task:armed")
        ReminderScheduler.cancel(context, "task:chat-created")
        val store = ReminderStore(context)
        store.remove("task:armed")
        store.remove("task:chat-created")
        taskPrefs.edit().remove("tasks").commit()
        context.getSharedPreferences("a4_reminder_migration", Context.MODE_PRIVATE).edit().clear().commit()
    }

    @Test fun manifest_hasA4Boot_andLegacyBootIsNotRegisteredForSecondSchedule() {
        val context = RuntimeEnvironment.getApplication()
        assertEquals(ReminderScheduler.ReceiverState.READY, ReminderScheduler.receiverAvailability(context))
        val legacyBoot = android.content.ComponentName(context, "app.marguerite.phone.Reminders\$Boot")
        try {
            context.packageManager.getReceiverInfo(legacyBoot, 0)
            throw AssertionError("旧 Reminders.Boot 不应再注册开机广播")
        } catch (_: android.content.pm.PackageManager.NameNotFoundException) {
            // 预期：唯一 BootReceiver 是 A4。
        }
    }

    @Test fun manifestReceiver_isDiscoverable_andRealRegisterPersistsOnlyAfterAcceptance() {
        val context = RuntimeEnvironment.getApplication()
        assertEquals(ReminderScheduler.ReceiverState.READY, ReminderScheduler.receiverAvailability(context))
        val id = "real-register-probe"
        ReminderScheduler.cancel(context, id)
        ReminderStore(context).remove(id)
        val before = System.currentTimeMillis()
        val result = ReminderScheduler.register(
            context, id, "真实注册探针", "只排期不发送",
            ReminderTrigger.At(before + 120_000), before,
        )
        val accepted = result as ReminderScheduler.Result.Accepted
        assertEquals(before + 120_000, accepted.nextFireMs)
        val stored = ReminderStore(context).all().single { it.id == id }
        assertEquals(before + 120_000, stored.nextFireMs)
        ReminderScheduler.cancel(context, id)
        ReminderStore(context).remove(id)
    }
}
