package app.marguerite.phone.reminders

import android.content.Context
import android.util.Log
import org.json.JSONArray
import org.json.JSONObject

/**
 * A4 自己的可弃闹钟投影台账，与旧 tasks 提醒分开存放，避免改共享 Model。
 *
 * 这里保存的是注册规则和原锚点；真正是否已排进系统由 ScheduleResult 决定。
 * core 侧 cron.* 已登记进设备方法白名单（cron.list / cron.runs 需观察者档，
 * cron.create / cron.update / cron.remove / cron.run 需操作者档）。APP 只发起**只读**的
 * cron.list / cron.runs（任务页「桌面定时任务 · 只读」分区），**不发起任何 cron 写调用**，
 * 因此本台账仅是本机 AlarmManager 的投影，不是 core 已落库或已同步的证据；
 * 取消时也不能声称删除了 core 记录。
 */
class ReminderStore(context: Context) {
    private val prefs = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)

    fun all(): List<ReminderRecord> {
        val raw = prefs.getString(KEY, "[]") ?: "[]"
        return try {
            val array = JSONArray(raw)
            buildList {
                for (i in 0 until array.length()) {
                    val item = array.getJSONObject(i)
                    val trigger = when (item.getString("kind")) {
                        "after" -> ReminderTrigger.After(item.getLong("value"))
                        "at" -> ReminderTrigger.At(item.getLong("value"))
                        "every" -> ReminderTrigger.Every(item.getLong("value"))
                        else -> throw IllegalArgumentException("未知提醒 trigger: ${item.optString("kind")}")
                    }
                    val id = item.getString("id")
                    if (id.isBlank()) throw IllegalArgumentException("提醒 id 为空")
                    add(ReminderRecord(
                        id = item.getString("id"),
                        title = item.optString("title", "Marguerite 提醒"),
                        message = item.optString("message"),
                        trigger = trigger,
                        createdAtMs = item.optLong("createdAtMs"),
                        nextFireMs = item.optLong("nextFireMs"),
                        enabled = item.optBoolean("enabled", true),
                    ))
                }
            }
        } catch (e: Exception) {
            // 损坏台账不能让 Boot 广播崩溃：原文另存，日志明确可见；返回空集意味着
            // 本次没有恢复任何提醒，调用方的 BootReport.errors 会记录同一事实。
            Log.e("A4ReminderStore", "提醒台账解析失败，本次返回空集；原文已备份到 $KEY.corrupt", e)
            prefs.edit().putString("$KEY.corrupt", raw).apply()
            emptyList()
        }
    }

    fun upsert(record: ReminderRecord) {
        val next = all().filterNot { it.id == record.id } + record
        save(next)
    }

    fun remove(id: String) = save(all().filterNot { it.id == id })

    fun updateNextFire(id: String, nextFireMs: Long) {
        save(all().map { if (it.id == id) it.copy(nextFireMs = nextFireMs) else it })
    }

    private fun save(records: List<ReminderRecord>) {
        val array = JSONArray()
        records.forEach { record ->
            array.put(JSONObject()
                .put("id", record.id)
                .put("title", record.title)
                .put("message", record.message)
                .put("kind", record.trigger.kind)
                .put("value", record.trigger.ruleValue())
                .put("createdAtMs", record.createdAtMs)
                .put("nextFireMs", record.nextFireMs)
                .put("enabled", record.enabled))
        }
        prefs.edit().putString(KEY, array.toString()).apply()
    }

    companion object {
        const val PREFS = "marguerite_a4_reminders"
        private const val KEY = "records"
    }
}

data class ReminderRecord(
    val id: String,
    val title: String,
    val message: String,
    val trigger: ReminderTrigger,
    val createdAtMs: Long,
    val nextFireMs: Long,
    val enabled: Boolean = true,
)
