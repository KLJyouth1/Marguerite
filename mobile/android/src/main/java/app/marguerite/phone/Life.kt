package app.marguerite.phone

import android.Manifest
import android.app.AlarmManager
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.provider.CalendarContract
import android.provider.ContactsContract
import android.provider.Telephony
import androidx.core.app.NotificationCompat
import androidx.core.content.ContextCompat
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneId

/** On-device life channels: contacts / calendar / SMS / photos. Read only after explicit runtime permission. */
object Life {
    data class Contact(val name: String, val phone: String?)
    data class Event(val title: String, val begin: Long, val end: Long, val location: String?)
    data class Sms(val address: String, val body: String, val date: Long)
    data class Photo(val uri: String, val date: Long)

    fun granted(ctx: Context, permission: String): Boolean = ContextCompat.checkSelfPermission(ctx, permission) == PackageManager.PERMISSION_GRANTED
    val imagePermission: String get() = if (Build.VERSION.SDK_INT >= 33) Manifest.permission.READ_MEDIA_IMAGES else Manifest.permission.READ_EXTERNAL_STORAGE

    fun contacts(ctx: Context, query: String = "", limit: Int = 200): List<Contact> {
        if (!granted(ctx, Manifest.permission.READ_CONTACTS)) return emptyList()
        val out = ArrayList<Contact>()
        val proj = arrayOf(ContactsContract.CommonDataKinds.Phone.DISPLAY_NAME, ContactsContract.CommonDataKinds.Phone.NUMBER)
        val selection: String?; val args: Array<String>?
        if (query.isBlank()) { selection = null; args = null } else { selection = ContactsContract.CommonDataKinds.Phone.DISPLAY_NAME + " LIKE ?"; args = arrayOf("%$query%") }
        ctx.contentResolver.query(ContactsContract.CommonDataKinds.Phone.CONTENT_URI, proj, selection, args, ContactsContract.CommonDataKinds.Phone.DISPLAY_NAME + " ASC")?.use { c ->
            while (c.moveToNext() && out.size < limit) out.add(Contact(c.getString(0) ?: "", c.getString(1)))
        }
        return out
    }
    fun events(ctx: Context, fromMs: Long, toMs: Long, limit: Int = 50): List<Event> {
        if (!granted(ctx, Manifest.permission.READ_CALENDAR)) return emptyList()
        val out = ArrayList<Event>()
        val uri = CalendarContract.Instances.CONTENT_URI.buildUpon().appendPath(fromMs.toString()).appendPath(toMs.toString()).build()
        val proj = arrayOf(CalendarContract.Instances.TITLE, CalendarContract.Instances.BEGIN, CalendarContract.Instances.END, CalendarContract.Instances.EVENT_LOCATION)
        ctx.contentResolver.query(uri, proj, null, null, CalendarContract.Instances.BEGIN + " ASC")?.use { c ->
            while (c.moveToNext() && out.size < limit) out.add(Event(c.getString(0) ?: "(无标题)", c.getLong(1), c.getLong(2), c.getString(3)))
        }
        return out
    }
    fun sms(ctx: Context, limit: Int = 60): List<Sms> {
        if (!granted(ctx, Manifest.permission.READ_SMS)) return emptyList()
        val out = ArrayList<Sms>()
        val proj = arrayOf(Telephony.Sms.ADDRESS, Telephony.Sms.BODY, Telephony.Sms.DATE)
        ctx.contentResolver.query(Telephony.Sms.CONTENT_URI, proj, null, null, Telephony.Sms.DATE + " DESC")?.use { c ->
            while (c.moveToNext() && out.size < limit) out.add(Sms(c.getString(0) ?: "", c.getString(1) ?: "", c.getLong(2)))
        }
        return out
    }
    fun photos(ctx: Context, limit: Int = 120): List<Photo> {
        if (!granted(ctx, imagePermission)) return emptyList()
        val out = ArrayList<Photo>()
        ctx.contentResolver.query(android.provider.MediaStore.Images.Media.EXTERNAL_CONTENT_URI, arrayOf(android.provider.MediaStore.Images.Media._ID, android.provider.MediaStore.Images.Media.DATE_ADDED), null, null, android.provider.MediaStore.Images.Media.DATE_ADDED + " DESC")?.use { c ->
            val idIdx = c.getColumnIndex(android.provider.MediaStore.Images.Media._ID); val dIdx = c.getColumnIndex(android.provider.MediaStore.Images.Media.DATE_ADDED)
            while (c.moveToNext() && out.size < limit) out.add(Photo(Uri.withAppendedPath(android.provider.MediaStore.Images.Media.EXTERNAL_CONTENT_URI, c.getLong(idIdx).toString()).toString(), c.getLong(dIdx) * 1000L))
        }
        return out
    }
    fun dayStart(ms: Long = now()): Long = Instant.ofEpochMilli(ms).atZone(ZoneId.systemDefault()).toLocalDate().atStartOfDay(ZoneId.systemDefault()).toInstant().toEpochMilli()
}

/**
 * 旧任务提醒的兼容门面。新排期统一进入 [app.marguerite.phone.reminders.ReminderScheduler]，
 * 使用 A4 的稳定 id、降级、触发去重与开机恢复；本类不再维护第二套调度规则。
 *
 * [Receiver] 仅为升级前已经交给 AlarmManager 的旧 PendingIntent 保留；新闹钟不会指向它。
 * [Boot] 不再单独注册 BOOT_COMPLETED，旧任务由 A4 BootReceiver 一次性迁移，避免双重启广播各排一次。
 */
object Reminders {
    const val CHANNEL = app.marguerite.phone.reminders.ReminderScheduler.CHANNEL
    class Receiver : BroadcastReceiver() {
        override fun onReceive(ctx: Context, intent: Intent) {
            val title = intent.getStringExtra("title") ?: return
            val id = intent.getIntExtra("id", title.hashCode())
            // 真实触发证据：系统把广播送进来才算数（授权中心读这条，而不是读「我们调用过 set()」）。
            writeAlarmLog(ctx, intent.getStringExtra("taskId") ?: title, intent.getLongExtra("planned", 0L))
            ensureChannel(ctx)
            val open = PendingIntent.getActivity(ctx, id, Intent(ctx, MainActivity::class.java).putExtra("open", "tasks"), PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE)
            val n = NotificationCompat.Builder(ctx, CHANNEL).setSmallIcon(android.R.drawable.ic_dialog_info)
                .setContentTitle("Marguerite · 提醒").setContentText(title).setAutoCancel(true).setContentIntent(open).build()
            try { ctx.getSystemService(NotificationManager::class.java).notify(id, n) } catch (e: Exception) { }
        }
    }
    class Boot : BroadcastReceiver() {
        override fun onReceive(ctx: Context, intent: Intent) {
            if (intent.action != Intent.ACTION_BOOT_COMPLETED && intent.action != Intent.ACTION_MY_PACKAGE_REPLACED) return
            app.marguerite.phone.reminders.ReminderScheduler.restoreAfterBoot(ctx)
        }
    }
    fun ensureChannel(ctx: Context) = app.marguerite.phone.reminders.ReminderScheduler.ensureChannel(ctx)

    /** 精确权限关闭或 ROM 拒绝时由 A4 自动降级；只有 AlarmManager 接受才返回 true。 */
    fun schedule(ctx: Context, taskId: String, title: String, at: Long): Boolean {
        cancelLegacyAlarm(ctx, taskId)
        val id = app.marguerite.phone.reminders.ReminderScheduler.TASK_ID_PREFIX + taskId
        val result = app.marguerite.phone.reminders.ReminderScheduler.scheduleOneShot(ctx, id, title, title, at)
        return result is app.marguerite.phone.reminders.ReminderScheduler.Result.Accepted
    }

    fun cancel(ctx: Context, taskId: String) {
        cancelLegacyAlarm(ctx, taskId)
        val id = app.marguerite.phone.reminders.ReminderScheduler.TASK_ID_PREFIX + taskId
        app.marguerite.phone.reminders.ReminderScheduler.cancel(ctx, id)
        app.marguerite.phone.reminders.ReminderStore(ctx).remove(id)
    }

    /** 只撤销旧版本留在系统里的 PendingIntent，不碰 A4 闹钟。 */
    internal fun cancelLegacyAlarm(ctx: Context, taskId: String) {
        val pi = PendingIntent.getBroadcast(ctx, taskId.hashCode(), Intent(ctx, Receiver::class.java), PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE)
        ctx.getSystemService(AlarmManager::class.java)?.cancel(pi)
    }
}

/** Artifact store: files the user imported into the app's private folder, shared through FileProvider. */
object Artifacts {
    fun dir(ctx: Context): File = File(ctx.filesDir, "artifacts").also { it.mkdirs() }
    fun list(ctx: Context): List<Artifact> = dir(ctx).listFiles()?.filter { it.isFile }?.map { Artifact(it.name, it.length(), it.lastModified(), it.absolutePath) }?.sortedByDescending { it.time } ?: emptyList()
    fun import(ctx: Context, uri: Uri): String? {
        val name = ctx.contentResolver.query(uri, null, null, null, null)?.use { c -> if (c.moveToFirst()) c.getString(c.getColumnIndexOrThrow(android.provider.OpenableColumns.DISPLAY_NAME)) else null } ?: "import-${newId()}"
        val safe = name.replace(Regex("[^\\p{L}\\p{N}._ -]"), "_")
        val target = File(dir(ctx), if (File(dir(ctx), safe).exists()) "${newId()}-$safe" else safe)
        ctx.contentResolver.openInputStream(uri)?.use { input -> target.outputStream().use { input.copyTo(it) } } ?: return null
        return target.name
    }
    fun shareIntent(ctx: Context, path: String): Intent {
        // authority 从包里真实声明里取，不是拼字符串：拼错时 FileProvider 只会抛一句没有信息量的
        // "Couldn't find meta-data"，这里提前给出能看懂的原因。
        val authority = PermProbe.fileProviderAuthority(ctx)
            ?: throw IllegalArgumentException("FileProvider 未在清单里声明，分享不可用")
        val uri = androidx.core.content.FileProvider.getUriForFile(ctx, authority, File(path))
        return Intent(Intent.ACTION_SEND).setType("*/*").putExtra(Intent.EXTRA_STREAM, uri).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
    }
}
