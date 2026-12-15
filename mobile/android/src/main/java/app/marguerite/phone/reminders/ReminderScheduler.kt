package app.marguerite.phone.reminders

import android.app.AlarmManager
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.util.Log
import androidx.core.app.NotificationCompat
import androidx.core.content.ContextCompat
import android.Manifest
import app.marguerite.phone.MainActivity
import app.marguerite.phone.Status
import app.marguerite.phone.now
import org.json.JSONArray

/**
 * A4 提醒调度器。
 *
 * AlarmReceiver / BootReceiver 已登记在 src/main/AndroidManifest.xml。
 * schedule 仍会在运行时核对组件状态；未声明、被禁用或查询失败时直接拒绝，
 * 避免「AlarmManager 接受了 PendingIntent，但组件不可用、永远不响」的假排期。
 */
object ReminderScheduler {
    const val CHANNEL = "a4_reminders"
    /** 旧任务提醒与 A4 共用渠道；旧渠道 ID 仅用于权限中心兼容读取，不再新建。 */
    const val LEGACY_CHANNEL = "reminders"
    const val ACTION_FIRE = "app.marguerite.phone.a4.action.FIRE"
    const val TASK_ID_PREFIX = "task:"
    const val PROOF_ID_PREFIX = "proof:"
    private const val PREFS_DELIVERY = "a4_reminder_delivery"
    private const val KEY_HANDLED = "handled_keys"
    private const val PREFS_MIGRATION = "a4_reminder_migration"
    private const val KEY_LEGACY_TASKS_DONE = "legacy_tasks_migrated_v1"

    enum class ReceiverState { READY, NOT_DECLARED, DISABLED, QUERY_FAILED }

    sealed class Result {
        data class Accepted(
            val nextFireMs: Long,
            val exact: Boolean,
            val degraded: Boolean,
            val notificationVisible: Boolean,
        ) : Result() {
            val message: String
                get() {
                    val delivery = when {
                        degraded && !notificationVisible -> "提醒已按非精确方式排期；通知也可能不可见，请检查通知权限。"
                        degraded -> "已降级为非精确提醒；系统可能合并或延迟，不承诺准点。"
                        !notificationVisible -> "闹钟已排，但通知权限或总开关未开，到点可能看不到提醒。"
                        else -> "提醒已排，等待系统触发。"
                    }
                    // core 侧 cron.* 已对设备开放，但 APP 尚未发起任何 cron 调用；
                    // 绝不能把 AlarmManager 排期说成 core 台账已同步。
                    return "$delivery 仅本机 AlarmManager 已排期，未同步到 core cron 台账。"
                }
        }

        data class Rejected(val reason: String) : Result()
    }

    /** 小的系统边界，让「精确抛 SecurityException 后降级」可以用假实现单测。 */
    interface AlarmGateway {
        fun canScheduleExact(): Boolean
        fun setExact(atMs: Long, intent: PendingIntent)
        fun setInexact(atMs: Long, intent: PendingIntent)
    }

    private class AndroidAlarmGateway(private val context: Context) : AlarmGateway {
        private val alarmManager = context.getSystemService(AlarmManager::class.java)
        override fun canScheduleExact(): Boolean {
            val am = alarmManager ?: return false
            return if (Build.VERSION.SDK_INT >= 31) {
                runCatching { am.canScheduleExactAlarms() }.getOrDefault(false)
            } else true
        }

        override fun setExact(atMs: Long, intent: PendingIntent) {
            val am = alarmManager ?: throw IllegalStateException("系统没有 AlarmManager")
            am.setExactAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, atMs, intent)
        }

        override fun setInexact(atMs: Long, intent: PendingIntent) {
            val am = alarmManager ?: throw IllegalStateException("系统没有 AlarmManager")
            am.setAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, atMs, intent)
        }
    }

    fun ensureChannel(context: Context) {
        if (Build.VERSION.SDK_INT < 26) return
        val manager = context.getSystemService(NotificationManager::class.java) ?: return
        if (manager.getNotificationChannel(CHANNEL) == null) {
            val channel = NotificationChannel(CHANNEL, "交接与重复提醒", NotificationManager.IMPORTANCE_DEFAULT).apply {
                description = "A4 一次性 / 固定间隔提醒；不代替用户发送微信或付款。"
            }
            manager.createNotificationChannel(channel)
        }
    }

    fun receiverAvailability(context: Context): ReceiverState {
        val component = ComponentName(context, AlarmReceiver::class.java)
        return try {
            @Suppress("DEPRECATION")
            val info = context.packageManager.getReceiverInfo(component, 0)
            if (!info.enabled) ReceiverState.DISABLED else ReceiverState.READY
        } catch (_: PackageManager.NameNotFoundException) {
            ReceiverState.NOT_DECLARED
        } catch (_: Exception) {
            ReceiverState.QUERY_FAILED
        }
    }

    /** 新建提醒：先验证 now/trigger，再落规则；只有系统接受后才返回 Accepted。 */
    fun register(
        context: Context,
        id: String,
        title: String,
        message: String,
        trigger: ReminderTrigger,
        nowMs: Long = now(),
    ): Result {
        if (id.isBlank()) return Result.Rejected("提醒 id 不能为空")
        if (message.isBlank()) return Result.Rejected("提醒内容不能为空")
        val initial = ReminderSchedule.initialNextFire(trigger, nowMs)
        if (initial is ScheduleCalculation.Invalid) return Result.Rejected(initial.reason)
        val next = (initial as ScheduleCalculation.Valid).nextFireMs
        ensureChannel(context)
        val store = ReminderStore(context)
        val record = ReminderRecord(id, title.ifBlank { "Marguerite 提醒" }, message, trigger, nowMs, next)
        val result = schedule(context, record, nowMs)
        if (result is Result.Accepted) store.upsert(record)
        return result
    }

    /** 任务 / 授权自检使用稳定 id：重复保存只更新同一个闹钟，不产生第二条。 */
    fun scheduleOneShot(
        context: Context,
        id: String,
        title: String,
        message: String,
        atMs: Long,
        nowMs: Long = now(),
    ): Result {
        // 同一任务改时间时，先撤销旧 PendingIntent；即使新时刻已过或被拒绝，也不能留下旧闹钟。
        cancel(context, id)
        val record = ReminderRecord(id, title, message, ReminderTrigger.At(atMs), nowMs, atMs)
        val result = schedule(context, record, nowMs)
        val store = ReminderStore(context)
        if (result is Result.Accepted) store.upsert(record) else store.remove(id)
        return result
    }

    fun schedule(context: Context, record: ReminderRecord, nowMs: Long = now()): Result {
        if (!record.enabled) return Result.Rejected("提醒已停用")
        if (record.message.isBlank()) return Result.Rejected("提醒内容不能为空")
        val fireAt = when (record.trigger) {
            is ReminderTrigger.Every -> {
                val calculation = ReminderSchedule.nextEveryAnchor(record.nextFireMs, record.trigger.intervalSeconds, nowMs)
                when (calculation) {
                    is ScheduleCalculation.Invalid -> return Result.Rejected(calculation.reason)
                    is ScheduleCalculation.Valid -> calculation.nextFireMs
                }
            }
            else -> {
                if (record.nextFireMs <= nowMs) return Result.Rejected("提醒时刻已过，未自动补排")
                record.nextFireMs
            }
        }
        val availability = receiverAvailability(context)
        if (availability != ReceiverState.READY) {
            return Result.Rejected(when (availability) {
                ReceiverState.NOT_DECLARED -> "AlarmReceiver 尚未在 AndroidManifest 注册，不能宣称提醒可用"
                ReceiverState.DISABLED -> "AlarmReceiver 已被禁用，提醒未排"
                ReceiverState.QUERY_FAILED -> "无法核实 AlarmReceiver 注册状态，为避免假成功未排期"
                ReceiverState.READY -> ""
            })
        }
        val intent = alarmIntent(context, record.copy(nextFireMs = fireAt))
        val requestCode = requestCode(record.id)
        val pendingIntent = PendingIntent.getBroadcast(
            context, requestCode, intent,
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )
        val exactAllowed = AndroidAlarmGateway(context).canScheduleExact()
        var usedExact = false
        var degraded = false
        try {
            if (exactAllowed) {
                try {
                    AndroidAlarmGateway(context).setExact(fireAt, pendingIntent)
                    usedExact = true
                } catch (_: SecurityException) {
                    // 某些 ROM 即使 canScheduleExactAlarms=true，仍会在 set 时抛安全异常。
                    AndroidAlarmGateway(context).setInexact(fireAt, pendingIntent)
                    degraded = true
                }
            } else {
                AndroidAlarmGateway(context).setInexact(fireAt, pendingIntent)
                degraded = true
            }
        } catch (_: SecurityException) {
            return Result.Rejected("系统拒绝设置闹钟（精确与非精确均未接受）")
        } catch (_: Exception) {
            return Result.Rejected("AlarmManager 未接受排期")
        }
        return Result.Accepted(fireAt, usedExact, degraded, notificationsVisible(context))
    }

    /** 可供单测注入假 AlarmManager 的纯排期决策；不检查 Manifest，由调用方显式给出真实状态。 */
    internal fun scheduleWithGateway(
        record: ReminderRecord,
        nowMs: Long,
        receiverReady: Boolean,
        notificationVisible: Boolean,
        gateway: AlarmGateway,
        pendingIntent: PendingIntent,
    ): Result {
        if (!receiverReady) return Result.Rejected("接收器未就绪，未排期")
        val fireAt = when (record.trigger) {
            is ReminderTrigger.Every -> {
                val calc = ReminderSchedule.nextEveryAnchor(record.nextFireMs, record.trigger.intervalSeconds, nowMs)
                if (calc is ScheduleCalculation.Invalid) return Result.Rejected(calc.reason)
                (calc as ScheduleCalculation.Valid).nextFireMs
            }
            else -> record.nextFireMs
        }
        if (fireAt <= nowMs) return Result.Rejected("提醒时刻已过")
        return try {
            if (gateway.canScheduleExact()) {
                try {
                    gateway.setExact(fireAt, pendingIntent)
                    Result.Accepted(fireAt, true, false, notificationVisible)
                } catch (_: SecurityException) {
                    gateway.setInexact(fireAt, pendingIntent)
                    Result.Accepted(fireAt, false, true, notificationVisible)
                }
            } else {
                gateway.setInexact(fireAt, pendingIntent)
                Result.Accepted(fireAt, false, true, notificationVisible)
            }
        } catch (_: Exception) {
            Result.Rejected("测试网关未接受排期")
        }
    }

    fun cancel(context: Context, id: String) {
        val intent = Intent(context, AlarmReceiver::class.java)
            .setAction(ACTION_FIRE)
            .setData(reminderUri(id))
        val pending = PendingIntent.getBroadcast(
            context, requestCode(id), intent,
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )
        context.getSystemService(AlarmManager::class.java)?.cancel(pending)
    }

    /** 应用内关闭“任务提醒”时，连同已删除任务可能遗留的 task: 前缀台账一起撤销。 */
    fun cancelTaskReminders(context: Context) {
        ReminderStore(context).all()
            .filter { it.id.startsWith(TASK_ID_PREFIX) }
            .forEach { record ->
                cancel(context, record.id)
                ReminderStore(context).remove(record.id)
            }
    }

    fun notificationsVisible(context: Context): Boolean {
        val manager = context.getSystemService(NotificationManager::class.java) ?: return false
        val runtimeGranted = Build.VERSION.SDK_INT < 33 ||
            ContextCompat.checkSelfPermission(context, Manifest.permission.POST_NOTIFICATIONS) == PackageManager.PERMISSION_GRANTED
        val channelEnabled = Build.VERSION.SDK_INT < 26 ||
            manager.getNotificationChannel(CHANNEL)?.let { it.importance != NotificationManager.IMPORTANCE_NONE } != false
        return runtimeGranted && manager.areNotificationsEnabled() && channelEnabled
    }

    internal fun requestCode(id: String): Int {
        // FNV-1a 只用于稳定的 requestCode；碰撞仍由相同 id 更新同一 PendingIntent 的语义约束。
        var hash = -3750763036289557999L
        for (byte in id.toByteArray(Charsets.UTF_8)) {
            hash = hash xor byte.toLong()
            hash *= 1099511628211L
        }
        return hash.toInt()
    }

    private fun reminderUri(id: String): Uri = Uri.parse("marguerite://a4-reminder/$id")

    private fun alarmIntent(context: Context, record: ReminderRecord): Intent {
        return Intent(context, AlarmReceiver::class.java)
            .setAction(ACTION_FIRE)
            .setData(reminderUri(record.id))
            .putExtra("id", record.id)
            .putExtra("title", record.title)
            .putExtra("message", record.message)
            .putExtra("kind", record.trigger.kind)
            .putExtra("value", record.trigger.ruleValue())
            .putExtra("planned", record.nextFireMs)
    }

    private fun markHandled(context: Context, id: String, planned: Long): Boolean {
        val prefs = context.getSharedPreferences(PREFS_DELIVERY, Context.MODE_PRIVATE)
        val key = "$id@$planned"
        val handled = prefs.getStringSet(KEY_HANDLED, emptySet()).orEmpty()
        if (key in handled) return false
        // commit 同步落盘：进程在 onReceive 结束后立刻被杀，也不会因 apply 延迟而重复通知。
        val next = if (handled.size >= 200) setOf(key) else handled + key
        prefs.edit().putStringSet(KEY_HANDLED, next).commit()
        return true
    }

    class AlarmReceiver : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) {
            if (intent.action != ACTION_FIRE) return
            val id = intent.getStringExtra("id") ?: return
            val planned = intent.getLongExtra("planned", 0L)
            if (planned <= 0L || !markHandled(context, id, planned)) return
            app.marguerite.phone.writeAlarmLog(context, id, planned)
            val title = intent.getStringExtra("title") ?: "Marguerite 提醒"
            val message = intent.getStringExtra("message").orEmpty()
            ensureChannel(context)
            val open = PendingIntent.getActivity(
                context, requestCode("open-$id"),
                Intent(context, MainActivity::class.java)
                    .setAction(Intent.ACTION_MAIN)
                    .addCategory(Intent.CATEGORY_LAUNCHER)
                    .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TOP)
                    .putExtra("open", "tasks"),
                PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
            )
            val notification = NotificationCompat.Builder(context, CHANNEL)
                .setSmallIcon(android.R.drawable.ic_dialog_info)
                .setContentTitle(title)
                .setContentText(message)
                .setStyle(NotificationCompat.BigTextStyle().bigText(message))
                .setAutoCancel(true)
                .setContentIntent(open)
                .build()
            val manager = context.getSystemService(NotificationManager::class.java)
            var shown = false
            var error = ""
            try {
                manager?.notify(requestCode(id), notification)
                shown = manager != null && notificationsVisible(context)
            } catch (e: Exception) {
                error = e.javaClass.simpleName
                Log.w("A4Reminder", "通知展示失败 id=$id error=$error", e)
            }
            context.getSharedPreferences(PREFS_DELIVERY, Context.MODE_PRIVATE)
                .edit().putLong("last_fire_$id", now()).putBoolean("last_shown_$id", shown)
                .putString("last_error_$id", error).commit()

            val store = ReminderStore(context)
            val record = store.all().firstOrNull { it.id == id }
            if (record != null && record.trigger is ReminderTrigger.Every) {
                val next = ReminderSchedule.nextEveryAnchor(record.nextFireMs, record.trigger.intervalSeconds, now())
                if (next is ScheduleCalculation.Valid) {
                    val advanced = record.copy(nextFireMs = next.nextFireMs)
                    store.upsert(advanced)
                    val rearmed = schedule(context, advanced)
                    if (rearmed is Result.Rejected) {
                        context.getSharedPreferences(PREFS_DELIVERY, Context.MODE_PRIVATE)
                            .edit().putString("last_rearm_error_$id", rearmed.reason).commit()
                    }
                }
            } else if (record != null) {
                store.upsert(record.copy(enabled = false))
            }
        }
    }

    class BootReceiver : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) {
            if (intent.action != Intent.ACTION_BOOT_COMPLETED && intent.action != Intent.ACTION_MY_PACKAGE_REPLACED) return
            val pending = goAsync()
            try {
                restoreAfterBoot(context)
            } finally {
                pending.finish()
            }
        }
    }

    data class BootReport(
        val scheduled: Int,
        val degraded: Int,
        val expiredOneShot: Int,
        val failed: Int,
        val receiverState: ReceiverState,
        val errors: List<String>,
    )

    /**
     * 开机 / 包更新后重排。过期一次性提醒合并为一条可见的「 missed 」通知，
     * 不逐条补播；every 只推进到下一个未来锚点，不枚举停机期间的积压。
     */
    fun restoreAfterBoot(context: Context, nowMs: Long = now()): BootReport {
        val state = receiverAvailability(context)
        if (state != ReceiverState.READY) {
            return BootReport(0, 0, 0, 0, state, listOf("AlarmReceiver 未就绪，未执行重排"))
        }
        val migrationErrors = migrateLegacyTasks(context, nowMs)
        val records = ReminderStore(context).all().filter { it.enabled }
        var scheduled = 0
        var degraded = 0
        var expired = 0
        var failed = 0
        val errors = mutableListOf<String>()
        val store = ReminderStore(context)
        records.forEach { record ->
            if (record.trigger !is ReminderTrigger.Every && record.nextFireMs <= nowMs) {
                expired++
                store.upsert(record.copy(enabled = false))
                return@forEach
            }
            when (val result = schedule(context, record, nowMs)) {
                is Result.Accepted -> {
                    scheduled++
                    if (result.degraded) degraded++
                    if (result.nextFireMs != record.nextFireMs) store.updateNextFire(record.id, result.nextFireMs)
                }
                is Result.Rejected -> {
                    failed++
                    errors += "${record.id}: ${result.reason}"
                }
            }
        }
        if (expired > 0) showMissedSummary(context, expired)
        return BootReport(scheduled, degraded, expired, failed, state, errors + migrationErrors)
    }

    /** 旧 tasks JSON 中确实排过的任务只迁移一次；返回非致命解析错误，不静默吞掉。 */
    private fun migrateLegacyTasks(context: Context, nowMs: Long): List<String> {
        val migration = context.getSharedPreferences(PREFS_MIGRATION, Context.MODE_PRIVATE)
        if (migration.getBoolean(KEY_LEGACY_TASKS_DONE, false)) return emptyList()
        val prefs = context.getSharedPreferences("marguerite", Context.MODE_PRIVATE)
        val raw = prefs.getString("tasks", "[]") ?: "[]"
        val candidates = try {
            val array = JSONArray(raw)
            buildList<ReminderRecord> {
                for (i in 0 until array.length()) {
                    val task = array.optJSONObject(i) ?: continue
                    val id = task.optString("id")
                    val due = task.optLong("due", 0L)
                    val scheduledInOldVersion = task.optBoolean("reminded") ||
                        // 旧会话建任务曾漏写 reminded，但排期调用确实发生过；按其固定备注识别并迁移，避免遗留旧闹钟双响。
                        task.optString("note").startsWith("来自会话：")
                    if (id.isNotBlank() && due > nowMs && task.optString("status") != Status.DONE && scheduledInOldVersion) {
                        add(ReminderRecord(
                            id = TASK_ID_PREFIX + id,
                            title = task.optString("title", "任务提醒"),
                            message = task.optString("title", "任务提醒"),
                            trigger = ReminderTrigger.At(due),
                            createdAtMs = task.optLong("created", nowMs),
                            nextFireMs = due,
                        ))
                    }
                }
            }
        } catch (e: Exception) {
            Log.e("A4Reminder", "旧 tasks 提醒迁移解析失败，保留原 JSON 待下次重试", e)
            return listOf("旧 tasks 提醒迁移解析失败：${e.javaClass.simpleName}")
        }
        val store = ReminderStore(context)
        val existing = store.all().map { it.id }.toSet()
        candidates.forEach { record ->
            // 无论 A4 台账是否已存在，都撤销旧版本 PendingIntent，防止升级后两个 Receiver 各发一条。
            app.marguerite.phone.Reminders.cancelLegacyAlarm(context, record.id.removePrefix(TASK_ID_PREFIX))
            if (record.id !in existing) {
                // 先落台账，后面的统一循环负责真实排期；若排期被拒，下次启动仍可重试。
                store.upsert(record)
            }
        }
        // 即使本次没有候选也置位：之后新建任务已直接写 A4，不能在每次开机重复扫描旧 JSON。
        migration.edit().putBoolean(KEY_LEGACY_TASKS_DONE, true).commit()
        return emptyList()
    }

    private fun showMissedSummary(context: Context, count: Int) {
        ensureChannel(context)
        val notification = NotificationCompat.Builder(context, CHANNEL)
            .setSmallIcon(android.R.drawable.ic_dialog_info)
            .setContentTitle("Marguerite · 错过的提醒")
            .setContentText("有 $count 条一次性提醒在设备停机期间到期，已合并告知，不逐条补播。")
            .setAutoCancel(true)
            .build()
        try {
            context.getSystemService(NotificationManager::class.java)?.notify(41027, notification)
        } catch (e: Exception) {
            // 通知权限关闭时系统会拒绝；不把这次失败写成「已补发」，但要留下可见系统日志。
            Log.w("A4Reminder", "错过提醒汇总通知展示失败", e)
        }
    }
}
