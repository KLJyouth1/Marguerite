package app.marguerite.phone

import android.app.Activity
import android.app.AlarmManager
import android.app.AppOpsManager
import android.app.NotificationManager
import android.app.usage.UsageStatsManager
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.SharedPreferences
import android.content.pm.ApplicationInfo
import android.content.pm.PackageManager
import android.location.Location
import android.location.LocationListener
import android.location.LocationManager
import android.net.Uri
import android.os.Build
import android.os.Looper
import android.os.Process
import android.provider.CalendarContract
import android.provider.ContactsContract
import android.provider.DocumentsContract
import android.provider.MediaStore
import android.provider.Settings
import android.provider.Telephony
import androidx.core.app.ActivityCompat
import androidx.core.content.ContextCompat
import org.json.JSONArray
import org.json.JSONObject
import java.util.concurrent.atomic.AtomicBoolean

/**
 * 系统授权的真实状态机（#15）。
 *
 * 纪律只有一条：**状态必须由系统 API 读出来，读不出来就不给绿。**
 * 五态语义（授权中心底部有图例，不靠猜）：
 *  - NOT_ASKED           我们从来没为这项弹过框（用 [PermLedger] 记账区分「没问过」和「问过被拒」）
 *  - GRANTED             系统说可以（运行时权限过 checkSelfPermission，特殊访问过 AppOps / canScheduleExactAlarms）
 *  - DENIED              用户拒过一次，系统还会再弹（shouldShowRequestPermissionRationale == true）
 *  - PERMANENTLY_DENIED  再弹不出框了（勾了「不再询问」，或特殊访问开关没打开），只能去系统设置里改
 *  - RESTRICTED          名义上给了但被降级：系统定位总开关关着、只给了粗略位置、照片只给了「你选的那几张」、
 *                        AppOps 把已授予的权限挡在门外、App 通知总开关被关
 */
enum class PermState { NOT_ASKED, GRANTED, DENIED, PERMANENTLY_DENIED, RESTRICTED }

/**
 * 申请点记账。Android 没有「用户是否被问过这项权限」的系统 API，
 * 所以「未申请 / 已拒绝 / 永久拒绝」的分界只能由我们自己记一笔（本机 prefs，不上传）。
 * 这条记账是可核对的：只有真的把请求交给系统之前才写，没弹过框就不可能凭空变成「已拒绝」。
 */
object PermLedger {
    private const val PREFS = "marguerite"
    private const val PREFIX = "perm_asked:"
    private const val SETTINGS_PREFIX = "perm_sent_settings:"

    private fun prefs(ctx: Context): SharedPreferences = ctx.getSharedPreferences(PREFS, Context.MODE_PRIVATE)

    /** 在把权限交给系统弹框**之前**调用。 */
    fun markRequested(ctx: Context, vararg keys: String) {
        val e = prefs(ctx).edit()
        keys.forEach { e.putBoolean("$PREFIX$it", true) }
        e.apply()
    }

    fun requested(ctx: Context, key: String): Boolean = prefs(ctx).getBoolean("$PREFIX$key", false)

    /** 特殊访问类没有弹框，「跳转过系统设置页」是它的等价「问过」信号。 */
    fun markSentToSettings(ctx: Context, key: String) { prefs(ctx).edit().putBoolean("$SETTINGS_PREFIX$key", true).apply() }
    fun sentToSettings(ctx: Context, key: String): Boolean = prefs(ctx).getBoolean("$SETTINGS_PREFIX$key", false)
}

object PermProbe {

    fun granted(ctx: Context, permission: String): Boolean =
        ContextCompat.checkSelfPermission(ctx, permission) == PackageManager.PERMISSION_GRANTED

    /** 运行时权限五态。 */
    fun runtime(ctx: Context, permission: String, askKey: String = permission): PermState {
        if (granted(ctx, permission)) return refineGranted(ctx, permission)
        val rationale = ctx is Activity && ActivityCompat.shouldShowRequestPermissionRationale(ctx, permission)
        return when {
            rationale -> PermState.DENIED
            PermLedger.requested(ctx, askKey) -> PermState.PERMANENTLY_DENIED
            else -> PermState.NOT_ASKED
        }
    }

    /** 已授权时再用 AppOps 复核「给了但被系统挡掉」；拿不到 AppOps（<29 / 无该 op）时如实算已授权。 */
    private fun refineGranted(ctx: Context, permission: String): PermState {
        val op = when (permission) {
            android.Manifest.permission.READ_CALENDAR -> AppOpsManager.OPSTR_READ_CALENDAR
            android.Manifest.permission.READ_CONTACTS -> AppOpsManager.OPSTR_READ_CONTACTS
            android.Manifest.permission.READ_SMS -> AppOpsManager.OPSTR_READ_SMS
            android.Manifest.permission.ACCESS_FINE_LOCATION -> AppOpsManager.OPSTR_FINE_LOCATION
            else -> null
        } ?: return PermState.GRANTED
        return if (appOpsBlocked(ctx, op) == true) PermState.RESTRICTED else PermState.GRANTED
    }

    /** AppOps 是否把这项挡掉了（MODE_IGNORED / MODE_ERRORED）。API 29 以下拿不到 → null。 */
    fun appOpsBlocked(ctx: Context, op: String): Boolean? {
        if (Build.VERSION.SDK_INT < 29) return null
        return try {
            val aom = ctx.getSystemService(AppOpsManager::class.java) ?: return null
            val mode = aom.unsafeCheckOpNoThrow(op, Process.myUid(), ctx.packageName)
            mode == AppOpsManager.MODE_IGNORED || mode == AppOpsManager.MODE_ERRORED
        } catch (e: Exception) { null }
    }

    /** 特殊访问类（使用时长 / 精确闹钟）：只有开与关；没开时按「是否跳转过」区分未申请与永久拒绝。 */
    fun special(ctx: Context, key: String, enabled: Boolean): PermState = when {
        enabled -> PermState.GRANTED
        PermLedger.sentToSettings(ctx, key) || PermLedger.requested(ctx, key) -> PermState.PERMANENTLY_DENIED
        else -> PermState.NOT_ASKED
    }

    // ── 逐项 ────────────────────────────────────────────────────────────────────

    fun exactAlarmEnabled(ctx: Context): Boolean {
        val am = ctx.getSystemService(AlarmManager::class.java) ?: return false
        return if (Build.VERSION.SDK_INT >= 31) runCatching { am.canScheduleExactAlarms() }.getOrDefault(false) else true
    }

    /**
     * 本 App 自己排着的、还没到的最早提醒（读 prefs 里的任务表，与 Reminders.Boot 重排的是同一份真源）。
     * 说明：`AlarmManager.getNextAlarmClock()` 是 @SystemApi（公开 android.jar 里没有），
     * 第三方读不到系统全局下一个闹钟，所以这里只报「我们排下的」，不冒充「系统里排着的」。
     */
    fun nextOwnAlarmMs(ctx: Context, prefs: SharedPreferences): Long? {
        val migrationDone = ctx.getSharedPreferences("a4_reminder_migration", Context.MODE_PRIVATE)
            .getBoolean("legacy_tasks_migrated_v1", false)
        val legacy = if (migrationDone) null else try {
            val raw = prefs.getString("tasks", "[]") ?: "[]"
            val a = JSONArray(raw)
            var best = Long.MAX_VALUE
            for (i in 0 until a.length()) {
                val t = a.optJSONObject(i) ?: continue
                val due = t.optLong("due", 0L)
                if (due > now() && t.optString("status") != Status.DONE && t.optBoolean("reminded") && due < best) best = due
            }
            if (best == Long.MAX_VALUE) null else best
        } catch (e: Exception) { null }
        val a4 = runCatching {
            app.marguerite.phone.reminders.ReminderStore(ctx).all()
                .filter { it.enabled && it.nextFireMs > now() }
                .minOfOrNull { it.nextFireMs }
        }.getOrNull()
        return listOfNotNull(legacy, a4).minOrNull()
    }

    fun usageAccessEnabled(ctx: Context): Boolean {
        val aom = ctx.getSystemService(AppOpsManager::class.java) ?: return false
        return try {
            val mode = if (Build.VERSION.SDK_INT >= 29)
                aom.unsafeCheckOpNoThrow(AppOpsManager.OPSTR_GET_USAGE_STATS, Process.myUid(), ctx.packageName)
            else aom.checkOpNoThrow(AppOpsManager.OPSTR_GET_USAGE_STATS, Process.myUid(), ctx.packageName)
            mode == AppOpsManager.MODE_ALLOWED
        } catch (e: Exception) { false }
    }

    /** 通知：33+ 看运行时权限，所有版本都要看 App 的通知总开关与渠道重要级。 */
    fun notifications(ctx: Context): NotificationAccess {
        val nm = ctx.getSystemService(NotificationManager::class.java)
        val needsRuntime = Build.VERSION.SDK_INT >= 33
        val permOk = !needsRuntime || granted(ctx, android.Manifest.permission.POST_NOTIFICATIONS)
        val switchOn = nm?.areNotificationsEnabled() ?: false
        val channel = if (Build.VERSION.SDK_INT >= 26) runCatching {
            nm?.getNotificationChannel(Reminders.CHANNEL)
                ?: nm?.getNotificationChannel(app.marguerite.phone.reminders.ReminderScheduler.LEGACY_CHANNEL)
        }.getOrNull() else null
        val importance = channel?.importance ?: -1
        val state = when {
            !permOk -> runtime(ctx, android.Manifest.permission.POST_NOTIFICATIONS, "notifications")
            !switchOn -> PermState.PERMANENTLY_DENIED
            channel == null -> PermState.RESTRICTED
            importance <= NotificationManager.IMPORTANCE_MIN -> PermState.RESTRICTED
            else -> PermState.GRANTED
        }
        return NotificationAccess(state, permOk, switchOn, channel?.id, importance, channel?.name?.toString())
    }

    /** 照片：34+ 允许「只给你挑的那几张」，那是真实的受限态，既不算已授权也不算没授权。 */
    fun media(ctx: Context): MediaAccess {
        val full = if (Build.VERSION.SDK_INT >= 33) android.Manifest.permission.READ_MEDIA_IMAGES else android.Manifest.permission.READ_EXTERNAL_STORAGE
        if (granted(ctx, full)) return MediaAccess(refineGranted(ctx, full), false)
        if (Build.VERSION.SDK_INT >= 34 && granted(ctx, android.Manifest.permission.READ_MEDIA_VISUAL_USER_SELECTED))
            return MediaAccess(PermState.RESTRICTED, true)
        return MediaAccess(runtime(ctx, full), false)
    }

    /**
     * 媒体库三件套（图片/视频/音频）的逐类真实状态。≤32 没有细分权限，
     * 统一回落旧 READ_EXTERNAL_STORAGE（manifest 里 maxSdk 32 卡死），如实标成「旧存储权限」。
     */
    fun mediaBreakdown(ctx: Context): List<Pair<String, PermState>> =
        if (Build.VERSION.SDK_INT >= 33) {
            val m = media(ctx)
            listOf(
                ("照片" + if (m.partialAllowed) "（仅选中的那些）" else "") to m.state,
                "视频" to runtime(ctx, android.Manifest.permission.READ_MEDIA_VIDEO),
                "音频" to runtime(ctx, android.Manifest.permission.READ_MEDIA_AUDIO),
            )
        } else listOf("存储·照片/视频/音频（旧权限）" to runtime(ctx, android.Manifest.permission.READ_EXTERNAL_STORAGE))

    /** 「申请媒体权限」真正要交给系统的弹框清单（33+ 三件套；老系统旧存储权限）。 */
    fun mediaRequestPermissions(ctx: Context): Array<String> =
        if (Build.VERSION.SDK_INT >= 33)
            arrayOf(android.Manifest.permission.READ_MEDIA_IMAGES, android.Manifest.permission.READ_MEDIA_VIDEO, android.Manifest.permission.READ_MEDIA_AUDIO)
        else arrayOf(android.Manifest.permission.READ_EXTERNAL_STORAGE)

    /** 位置：只给粗略、后台被单独关掉、或系统定位总开关没开 → 受限。 */
    fun location(ctx: Context): LocationAccess {
        val fine = granted(ctx, android.Manifest.permission.ACCESS_FINE_LOCATION)
        val coarse = granted(ctx, android.Manifest.permission.ACCESS_COARSE_LOCATION)
        val background = granted(ctx, android.Manifest.permission.ACCESS_BACKGROUND_LOCATION)
        val lm = ctx.getSystemService(LocationManager::class.java)
        val providersOn = runCatching {
            lm != null && (lm.isProviderEnabled(LocationManager.GPS_PROVIDER) || lm.isProviderEnabled(LocationManager.NETWORK_PROVIDER))
        }.getOrDefault(false)
        val state = when {
            !fine && !coarse -> runtime(ctx, android.Manifest.permission.ACCESS_FINE_LOCATION, "location")
            !providersOn -> PermState.RESTRICTED
            !fine -> PermState.RESTRICTED
            !background && backgroundAsked(ctx) -> PermState.RESTRICTED
            else -> PermState.GRANTED
        }
        return LocationAccess(state, fine, coarse, background, providersOn)
    }

    private fun backgroundAsked(ctx: Context): Boolean = PermLedger.requested(ctx, android.Manifest.permission.ACCESS_BACKGROUND_LOCATION)

    /** 开机重排是否真的注册进系统：用系统自己的广播解析验，而不是读我们自己的 manifest 字符串。 */
    fun bootReceiverRegistered(ctx: Context): Boolean {
        val cls = "app.marguerite.phone.reminders.ReminderScheduler\$BootReceiver"
        return runCatching {
            ctx.packageManager.queryBroadcastReceivers(Intent(Intent.ACTION_BOOT_COMPLETED), PackageManager.MATCH_DISABLED_COMPONENTS)
                .any { it.activityInfo?.packageName == ctx.packageName && it.activityInfo?.name == cls }
        }.getOrDefault(false)
    }

    /**
     * 包里真实声明的 FileProvider authority（分享用它，不要凭记忆拼字符串）。
     * 优先 `<包名>.files`；没有就退而取任何以 `.files` 结尾的 provider，
     * 这样验收包（applicationId 加了后缀）也不会因为占位符没被替换而炸。
     */
    fun fileProviderAuthority(ctx: Context): String? {
        val providers = runCatching {
            ctx.packageManager.getPackageInfo(ctx.packageName, PackageManager.GET_PROVIDERS).providers
        }.getOrNull() ?: return null
        val names = providers.mapNotNull { it.authority }
        val preferred = ctx.packageName + ".files"
        return names.firstOrNull { it == preferred } ?: names.firstOrNull { it.endsWith(".files") }
    }

    /** FileProvider 是否真声明了（authority 必须与 Artifacts.shareIntent 用出来的一致，否则分享必炸）。 */
    fun fileProviderDeclared(ctx: Context): Boolean = fileProviderAuthority(ctx) != null

    /** manifest 里到底有没有声明这项权限（授权中心读安装包本身，杜绝「文档说有、包里没有」）。 */
    fun manifestHas(ctx: Context, permission: String): Boolean = runCatching {
        ctx.packageManager.getPackageInfo(ctx.packageName, PackageManager.GET_PERMISSIONS)
            .requestedPermissions?.contains(permission) == true
    }.getOrDefault(false)
}

data class NotificationAccess(
    val state: PermState, val permissionOk: Boolean, val switchOn: Boolean,
    val channelId: String?, val importance: Int, val channelName: String?,
) {
    val importanceLabel: String get() = when {
        channelId == null -> "渠道未建立"
        importance >= NotificationManager.IMPORTANCE_HIGH -> "高（会横幅弹出）"
        importance == NotificationManager.IMPORTANCE_DEFAULT -> "默认"
        importance == NotificationManager.IMPORTANCE_LOW -> "低（不响）"
        importance == NotificationManager.IMPORTANCE_MIN -> "最低"
        else -> "无重要级（不会提示）"
    }
}

data class MediaAccess(val state: PermState, val partialAllowed: Boolean)
data class LocationAccess(val state: PermState, val fine: Boolean, val coarse: Boolean, val background: Boolean, val providersOn: Boolean)

// ── 位置读数 ────────────────────────────────────────────────────────────────────

data class LocationReading(val provider: String, val latitude: Double, val longitude: Double, val accuracyM: Float, val atMs: Long, val fresh: Boolean) {
    val coordinate: String get() = "%.5f, %.5f".format(latitude, longitude)
    val accuracyText: String get() = if (accuracyM >= 0) "±${"%.0f".format(accuracyM)} m" else "精度未知"
}

/** 是否已经有权读位置（授权中心用它决定要不要显示读数区）。 */
fun canReadLocation(ctx: Context): Boolean = PermProbe.location(ctx).let { it.fine || it.coarse }

/** 缓存里最新的一条真实位置（跨 provider 取最新）。没有就返回 null，不编一个 0,0。 */
fun lastKnownLocation(ctx: Context): LocationReading? {
    if (!canReadLocation(ctx)) return null
    val lm = ctx.getSystemService(LocationManager::class.java) ?: return null
    val names: List<String> = runCatching { lm.allProviders?.toList() ?: emptyList() }.getOrDefault(emptyList())
    var best: Location? = null
    for (n in names) {
        val l = runCatching { lm.getLastKnownLocation(n) }.getOrNull() ?: continue
        if (best == null || l.time > best.time) best = l
    }
    val b = best ?: return null
    return LocationReading(b.provider ?: "未知来源", b.latitude, b.longitude, if (b.hasAccuracy()) b.accuracy else -1f, b.time, now() - b.time < 10 * 60_000L)
}

/**
 * 真去要一次当前位置（单次监听，15s 后自动摘掉监听器）。
 * 返回 false 表示条件不满足（没权限或没开 provider），此时不会伪造读数。
 */
fun requestCurrentLocation(ctx: Context, onResult: (LocationReading?) -> Unit): Boolean {
    val access = PermProbe.location(ctx)
    if (!access.fine && !access.coarse) { onResult(null); return false }
    val lm = ctx.getSystemService(LocationManager::class.java) ?: run { onResult(null); return false }
    val provider = when {
        runCatching { lm.isProviderEnabled(LocationManager.GPS_PROVIDER) }.getOrDefault(false) -> LocationManager.GPS_PROVIDER
        runCatching { lm.isProviderEnabled(LocationManager.NETWORK_PROVIDER) }.getOrDefault(false) -> LocationManager.NETWORK_PROVIDER
        else -> null
    }
    if (provider == null) { onResult(null); return false }
    val done = AtomicBoolean(false)
    val handler = android.os.Handler(Looper.getMainLooper())
    // 用显式 object 而不是 SAM 转换：API 26~28 的 LocationListener 还有多个抽象方法，
    // lambda 只实现一个会在老系统上抛 AbstractMethodError。
    val listener = object : LocationListener {
        override fun onLocationChanged(location: Location) {
            if (!done.compareAndSet(false, true)) return
            runCatching { lm.removeUpdates(this) }
            handler.removeCallbacksAndMessages(null)
            onResult(LocationReading(location.provider ?: provider, location.latitude, location.longitude, if (location.hasAccuracy()) location.accuracy else -1f, now(), true))
        }
        override fun onStatusChanged(p: String?, status: Int, extras: android.os.Bundle?) {}
        override fun onProviderEnabled(p: String) {}
        override fun onProviderDisabled(p: String) {}
    }
    return try {
        lm.requestLocationUpdates(provider, 0L, 0f, listener, Looper.getMainLooper())
        handler.postDelayed({
            if (done.compareAndSet(false, true)) {
                runCatching { lm.removeUpdates(listener) }
                onResult(lastKnownLocation(ctx))
            }
        }, 15_000L)
        true
    } catch (e: SecurityException) { onResult(null); false }
}

// ── 使用时长读数 ─────────────────────────────────────────────────────────────────

data class AppUsage(val packageName: String, val label: String, val foregroundMs: Long, val lastUsedMs: Long)

/** 今天各应用的前台时长 Top N。没拿到特殊访问返回 null（与「拿到了但今天没用过」的空列表区分开）。 */
fun topUsageToday(ctx: Context, limit: Int = 8): List<AppUsage>? {
    if (!PermProbe.usageAccessEnabled(ctx)) return null
    val usm = ctx.getSystemService(UsageStatsManager::class.java) ?: return null
    val stats = runCatching { usm.queryUsageStats(UsageStatsManager.INTERVAL_DAILY, Life.dayStart(), now()) }.getOrNull() ?: return null
    val pm = ctx.packageManager
    return stats.filter { it.totalTimeInForeground > 0 }.sortedByDescending { it.totalTimeInForeground }.take(limit)
        .map { AppUsage(it.packageName, appLabel(pm, it.packageName), it.totalTimeInForeground, it.lastTimeUsed) }
}

fun appLabel(pm: PackageManager, pkg: String): String =
    runCatching { pm.getApplicationLabel(pm.getApplicationInfo(pkg, 0)).toString() }.getOrDefault(pkg)

fun durationText(ms: Long): String {
    val totalMin = ms / 60000L
    val h = totalMin / 60; val m = totalMin % 60
    return when {
        ms <= 0 -> "不足 1 分钟"
        h > 0 -> "$h 小时 $m 分"
        else -> "$m 分钟"
    }
}

// ── 已安装应用枚举（连接应用页的 Android tab）────────────────────────────────────

data class InstalledApp(val packageName: String, val label: String, val system: Boolean, val launchable: Boolean)

/**
 * 真枚举 + 一个诚实的可见性判定：Android 11+ 有应用可见性过滤，
 * 拿不到 QUERY_ALL_PACKAGES 时只能看到「可启动 + `<queries>` 命中」的那批。
 * 判据是可核对的事实：可见集合是否明显大于可启动集合（[seesNonLaunchable]）。
 */
data class InstalledAppReport(val all: List<InstalledApp>, val launchableCount: Int, val seesNonLaunchable: Boolean) {
    val total: Int get() = all.size
    val userCount: Int get() = all.count { !it.system }
}

fun installedApps(ctx: Context): InstalledAppReport {
    val pm = ctx.packageManager
    val launchable: Set<String> = runCatching {
        pm.queryIntentActivities(Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_LAUNCHER), 0)
            .mapNotNull { it.activityInfo?.packageName }.toSet()
    }.getOrDefault(emptySet())
    val installed: List<ApplicationInfo> = runCatching { pm.getInstalledApplications(PackageManager.MATCH_DISABLED_COMPONENTS) }.getOrDefault(emptyList())
    val rows = installed.map {
        InstalledApp(it.packageName, runCatching { pm.getApplicationLabel(it).toString() }.getOrDefault(it.packageName), (it.flags and ApplicationInfo.FLAG_SYSTEM) != 0, it.packageName in launchable)
    }.sortedWith(compareByDescending<InstalledApp> { it.launchable }.thenBy { it.label.lowercase() })
    return InstalledAppReport(rows, launchable.size, rows.size > launchable.size + 2)
}

fun appDetailsIntent(pkg: String): Intent =
    Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.parse("package:$pkg")).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)

// ── SAF 文件夹：真授权、真计数、真撤销 ───────────────────────────────────────────

object Saf {
    /** 单个根目录最多访问多少个条目；超过就报 truncated，UI 显示「2000+」而不是谎报总数。 */
    const val WALK_CAP = 2000
    const val DEPTH_CAP = 6

    /** 真源永远是系统的持久授权列表，不是我们自己的记账。 */
    fun persisted(ctx: Context): List<String> = runCatching {
        ctx.contentResolver.persistedUriPermissions.filter { it.isReadPermission }.map { it.uri.toString() }
    }.getOrDefault(emptyList())

    /** OpenDocumentTree 返回的 intent 带 URI，必须显式持久化才跨重启有效。 */
    fun persist(ctx: Context, data: Intent?): String? {
        val uri = data?.data ?: return null
        if (!DocumentsContract.isTreeUri(uri)) return null
        return try {
            ctx.contentResolver.takePersistableUriPermission(uri, Intent.FLAG_GRANT_READ_URI_PERMISSION)
            uri.toString()
        } catch (e: Exception) { null }
    }

    /** 撤销：调用之后系统列表里就真没有它了（下一次回屏读到的是少了的根目录）。 */
    fun release(ctx: Context, uri: String) {
        val u = runCatching { Uri.parse(uri) }.getOrNull() ?: return
        runCatching { ctx.contentResolver.releasePersistableUriPermission(u, Intent.FLAG_GRANT_READ_URI_PERMISSION) }
    }

    fun openIntent(): Intent = Intent(Intent.ACTION_OPEN_DOCUMENT_TREE).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)

    fun displayName(ctx: Context, uri: String): String? {
        val u = runCatching { Uri.parse(uri) }.getOrNull() ?: return null
        val docId = runCatching { DocumentsContract.getTreeDocumentId(u) }.getOrNull() ?: return null
        val self = DocumentsContract.buildDocumentUriUsingTree(u, docId)
        return try {
            ctx.contentResolver.query(self, arrayOf(DocumentsContract.Document.COLUMN_DISPLAY_NAME), null, null, null)?.use { c ->
                if (c.moveToFirst()) c.getString(0) else null
            }
        } catch (e: Exception) { null }
    }

    /**
     * 递归数文件。走纯框架的 SAF 树 API（DocumentsContract），不碰裸路径、不新增依赖。
     * `reachable=false` 表示读不到（被撤销 / 提供方挂了）—— 这是「未授权」，不是「0 个文件」。
     * 空目录是 reachable=true 且 files=0，两者必须分得开。
     */
    data class Walk(val files: Int, val dirs: Int, val bytes: Long, val truncated: Boolean, val reachable: Boolean)

    fun walk(ctx: Context, uri: String): Walk {
        val u = runCatching { Uri.parse(uri) }.getOrNull() ?: return Walk(0, 0, 0, false, false)
        val rootId = runCatching { DocumentsContract.getTreeDocumentId(u) }.getOrNull() ?: return Walk(0, 0, 0, false, false)
        var files = 0; var dirs = 0; var bytes = 0L; var visited = 0; var reachable = false
        val queue = ArrayDeque<Pair<String, Int>>()
        queue.add(rootId to 0)
        while (queue.isNotEmpty()) {
            val (id, depth) = queue.removeFirst()
            val childUri = DocumentsContract.buildChildDocumentsUriUsingTree(u, id)
            val cursor = try {
                ctx.contentResolver.query(childUri, arrayOf(DocumentsContract.Document.COLUMN_DOCUMENT_ID, DocumentsContract.Document.COLUMN_MIME_TYPE, DocumentsContract.Document.COLUMN_SIZE), null, null, null)
            } catch (e: Exception) { return Walk(files, dirs, bytes, false, reachable) }
            if (cursor == null) return Walk(files, dirs, bytes, false, reachable)
            cursor.use { c ->
                reachable = true
                val idIdx = c.getColumnIndex(DocumentsContract.Document.COLUMN_DOCUMENT_ID)
                val mimeIdx = c.getColumnIndex(DocumentsContract.Document.COLUMN_MIME_TYPE)
                val sizeIdx = c.getColumnIndex(DocumentsContract.Document.COLUMN_SIZE)
                while (c.moveToNext()) {
                    if (++visited > WALK_CAP) return Walk(files, dirs, bytes, true, true)
                    val mime = if (mimeIdx >= 0) c.getString(mimeIdx) else null
                    if (mime == DocumentsContract.Document.MIME_TYPE_DIR) {
                        dirs++
                        if (depth + 1 < DEPTH_CAP) c.getString(idIdx)?.let { queue.add(it to depth + 1) }
                    } else {
                        files++
                        if (sizeIdx >= 0) bytes += c.getLong(sizeIdx).coerceAtLeast(0L)
                    }
                }
            }
        }
        return Walk(files, dirs, bytes, false, reachable)
    }

    /** 根目录下的前 N 个条目（列文件用，不做递归）。 */
    fun listTop(ctx: Context, uri: String, limit: Int = 40): List<Pair<String, Long>> {
        val u = runCatching { Uri.parse(uri) }.getOrNull() ?: return emptyList()
        val rootId = runCatching { DocumentsContract.getTreeDocumentId(u) }.getOrNull() ?: return emptyList()
        val out = ArrayList<Pair<String, Long>>()
        try {
            ctx.contentResolver.query(DocumentsContract.buildChildDocumentsUriUsingTree(u, rootId),
                arrayOf(DocumentsContract.Document.COLUMN_DISPLAY_NAME, DocumentsContract.Document.COLUMN_SIZE), null, null, null)?.use { c ->
                val nIdx = c.getColumnIndex(DocumentsContract.Document.COLUMN_DISPLAY_NAME)
                val sIdx = c.getColumnIndex(DocumentsContract.Document.COLUMN_SIZE)
                while (c.moveToNext() && out.size < limit) out.add((if (nIdx >= 0) c.getString(nIdx) ?: "(未命名)" else "(未命名)") to (if (sIdx >= 0) c.getLong(sIdx) else 0L))
            }
        } catch (e: Exception) { }
        return out
    }
}

/** 一个已授权目录的完整读数：标签（prefs 记录）+ 真实遍历结果。 */
data class RootStat(val uri: String, val label: String, val walk: Saf.Walk) {
    val countText: String get() = when {
        !walk.reachable -> "读不到（可能已撤销）"
        walk.truncated -> "${Saf.WALK_CAP}+ 项"
        walk.files == 0 && walk.dirs == 0 -> "空目录"
        else -> "${walk.files} 文件 · ${walk.dirs} 目录"
    }
}

fun RootStat.sizeText(): String = if (!walk.reachable) "—" else humanBytes(walk.bytes)

fun humanBytes(n: Long): String = when {
    n < 1024 -> "$n B"
    n < 1024 * 1024 -> "%.1f KB".format(n / 1024.0)
    n < 1024L * 1024 * 1024 -> "%.1f MB".format(n / 1024.0 / 1024)
    else -> "%.2f GB".format(n / 1024.0 / 1024 / 1024)
}

/**
 * 对每个已持久化的根目录做一次真实遍历（IO 操作，务必在后台线程调用）。
 * 顺手把目录名落到 prefs，下次进页面先显示标签再补计数。
 */
fun readRoots(ctx: Context, prefs: SharedPreferences): List<RootStat> {
    val recorded = fileRootRecords(prefs)
    return Saf.persisted(ctx).map { uri ->
        val label = recorded[uri] ?: Saf.displayName(ctx, uri) ?: uri.substringAfterLast('%').take(24)
        if (recorded[uri] == null) putFileRootRecord(prefs, uri, label)
        RootStat(uri, label, Saf.walk(ctx, uri))
    }
}

const val KEY_FILE_ROOTS = "file_roots"

/** prefs 里的目录记录（只存 uri → label；真源仍是系统持久授权列表）。 */
fun fileRootRecords(prefs: SharedPreferences): Map<String, String> {
    val raw = prefs.getString(KEY_FILE_ROOTS, null) ?: return emptyMap()
    return try {
        val a = JSONArray(raw); val m = LinkedHashMap<String, String>()
        for (i in 0 until a.length()) { val o = a.getJSONObject(i); m[o.getString("uri")] = o.optString("label") }
        m
    } catch (e: Exception) { emptyMap() }
}

fun putFileRootRecord(prefs: SharedPreferences, uri: String, label: String) = writeRootRecords(prefs, LinkedHashMap(fileRootRecords(prefs)).apply { this[uri] = label })

fun removeFileRootRecord(prefs: SharedPreferences, uri: String) = writeRootRecords(prefs, LinkedHashMap(fileRootRecords(prefs)).apply { remove(uri) })

private fun writeRootRecords(prefs: SharedPreferences, map: Map<String, String>) {
    val a = JSONArray()
    map.forEach { (k, v) -> a.put(JSONObject().put("uri", k).put("label", v)) }
    prefs.edit().putString(KEY_FILE_ROOTS, a.toString()).apply()
}

/** 记账里有、系统授权里没有 = 用户已从系统设置撤销，UI 要如实标出来而不是当成已连接。 */
fun orphanRoots(ctx: Context, prefs: SharedPreferences): List<String> {
    val live = Saf.persisted(ctx).toSet()
    return fileRootRecords(prefs).keys.filter { it !in live }
}

// ── 真实计数（区分「没授权」和「授权了但是空的」）────────────────────────────────

fun contactCount(ctx: Context): Int? = if (!PermProbe.granted(ctx, android.Manifest.permission.READ_CONTACTS)) null else runCatching {
    ctx.contentResolver.query(ContactsContract.Contacts.CONTENT_URI, arrayOf(ContactsContract.Contacts._ID), null, null, null)?.use { it.count }
}.getOrNull()

fun smsCount(ctx: Context): Int? = if (!PermProbe.granted(ctx, android.Manifest.permission.READ_SMS)) null else runCatching {
    ctx.contentResolver.query(Telephony.Sms.CONTENT_URI, arrayOf(Telephony.Sms._ID), null, null, null)?.use { it.count }
}.getOrNull()

fun eventCountToday(ctx: Context): Int? = if (!PermProbe.granted(ctx, android.Manifest.permission.READ_CALENDAR)) null else runCatching {
    val start = Life.dayStart()
    val uri = CalendarContract.Instances.CONTENT_URI.buildUpon().appendPath(start.toString()).appendPath((start + 86_400_000L).toString()).build()
    ctx.contentResolver.query(uri, arrayOf(CalendarContract.Instances._ID), null, null, null)?.use { it.count }
}.getOrNull()

/**
 * 照片数。34+ 只给了「你选的那几张」时，MediaStore 会自动过滤，返回的就是选中数 ——
 * 文案要写成「选中 N 张」，不能写成「相册 N 张」。
 */
fun photoCount(ctx: Context): Int? {
    val access = PermProbe.media(ctx)
    return when (access.state) {
        PermState.NOT_ASKED, PermState.DENIED, PermState.PERMANENTLY_DENIED -> null
        else -> runCatching {
            ctx.contentResolver.query(MediaStore.Images.Media.EXTERNAL_CONTENT_URI, arrayOf(MediaStore.Images.Media._ID), null, null, null)?.use { it.count }
        }.getOrNull()
    }
}

// ── 闹钟：真实触发证据 ───────────────────────────────────────────────────────────

const val KEY_ALARM_LOG = "alarm_log"

/** 最近一次真实触发（Receiver 落进 prefs 的），没有就 null。 */
fun lastAlarmFire(prefs: SharedPreferences): Long? {
    val raw = prefs.getString(KEY_ALARM_LOG, null) ?: return null
    return try { JSONArray(raw).optJSONObject(0)?.optLong("fired", 0L)?.takeIf { it > 0 } } catch (e: Exception) { null }
}

/** 排一次「delayMs 之后真的会响」的测试提醒，返回排期时刻（null = 没排上，UI 就得说没排上）。 */
fun scheduleAlarmProof(ctx: Context, delayMs: Long = 20_000L): Long? = try {
    val at = now() + delayMs
    if (Reminders.schedule(ctx, PROOF_TASK_ID, "授权中心测试提醒", at)) at else null
} catch (e: Exception) { null }

const val PROOF_TASK_ID = "perm-proof"
fun isProofAlarm(taskId: String): Boolean = taskId == PROOF_TASK_ID

// ── 测试通知：发完回读系统 activeNotifications 当证据 ─────────────────────────────

data class TestNotifyResult(val shown: Boolean, val activeCount: Int, val reason: String?)

fun sendTestNotification(ctx: Context): TestNotifyResult {
    val nm = ctx.getSystemService(NotificationManager::class.java) ?: return TestNotifyResult(false, 0, "这台设备没有通知服务")
    val access = PermProbe.notifications(ctx)
    if (!access.permissionOk) return TestNotifyResult(false, 0, "缺少 POST_NOTIFICATIONS 运行时权限")
    if (!access.switchOn) return TestNotifyResult(false, 0, "本 App 的通知总开关在系统设置里是关的")
    Reminders.ensureChannel(ctx)
    val id = (now() % 100000).toInt()
    return try {
        val n = androidx.core.app.NotificationCompat.Builder(ctx, Reminders.CHANNEL)
            .setSmallIcon(android.R.drawable.ic_dialog_info)
            .setContentTitle("Marguerite · 授权自检")
            .setContentText("这条由系统真实投递，能看到就说明提醒通道是通的")
            .setAutoCancel(true)
            .build()
        nm.notify(id, n)
        val active = runCatching { nm.activeNotifications.size }.getOrDefault(0)
        TestNotifyResult(active > 0, active, if (active == 0) "已提交，但系统回读为空（可能被免打扰/静音挡掉）" else null)
    } catch (e: Exception) { TestNotifyResult(false, 0, e.javaClass.simpleName) }
}

// ── 授权中心的数据形状 ───────────────────────────────────────────────────────────

/** 每行能做什么，由 UI 映射到具体 launcher；这里不放 lambda，避免状态判定混进 UI。 */
enum class CapAction { REQUEST, REQUEST_MEDIA, REQUEST_BACKGROUND, OPEN_TREE, USAGE_SETTINGS, EXACT_ALARM_SETTINGS, BATTERY_SETTINGS, APP_SETTINGS, LOCATION_SETTINGS, NOTIFY_SETTINGS }

fun PermState.labelZh(): String = when (this) {
    PermState.NOT_ASKED -> "未申请"
    PermState.GRANTED -> "已授权"
    PermState.DENIED -> "已拒绝"
    PermState.PERMANENTLY_DENIED -> "永久拒绝"
    PermState.RESTRICTED -> "受限"
}

fun PermState.canRequest(): Boolean = this == PermState.NOT_ASKED || this == PermState.DENIED

/** 只有 GRANTED 才能画绿；其余一律非绿。这条规则只在这里定义一次。 */
fun PermState.isGreen(): Boolean = this == PermState.GRANTED

data class CapabilityRow(
    val key: String,
    val title: String,
    val blurb: String,
    val state: PermState,
    /** manifest 是否真声明了这项（从安装包里读，不是从文档里读）。没声明 = 永远不可能授权。 */
    val declared: Boolean,
    val readout: List<String>,
    val actions: List<CapAction>,
)

fun settingsIntent(action: String, pkg: String? = null): Intent {
    val i = Intent(action).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
    if (pkg != null) i.data = Uri.parse("package:$pkg")
    return i
}

fun appNotificationSettings(ctx: Context): Intent {
    val i = Intent(Settings.ACTION_APP_NOTIFICATION_SETTINGS).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
    return if (Build.VERSION.SDK_INT >= 26) i.putExtra(Settings.EXTRA_APP_PACKAGE, ctx.packageName) else i
}

/** 深链兜底：目标页不存在时回退到应用详情，而不是把崩溃甩给用户。 */
fun launchOrDefault(ctx: Context, primary: Intent, pkg: String = ctx.packageName): Boolean =
    runCatching { ctx.startActivity(primary); true }.getOrDefault(runCatching { ctx.startActivity(appDetailsIntent(pkg)); true }.getOrDefault(false))

/**
 * 麦克风（会话语音输入）一行。
 *
 * 状态只来自 [PermProbe.runtime] —— 它内部就是 ContextCompat.checkSelfPermission 的现问现答，
 * 与其余 8 项同一套五态口径；没有真实回读就拿不到 GRANTED，界面也就画不出绿勾。
 * 清单没声明时 [CapabilityRow.declared] 为 false，界面如实标红，而不是假装可以申请。
 *
 * 这一行在 [capabilitySnapshot] 里，所以 `permSummary` 的「已授权 x / 总数」与授权中心看到的是同一份。
 */
fun microphoneCapabilityRow(ctx: Context): CapabilityRow {
    val permission = android.Manifest.permission.RECORD_AUDIO
    val state = PermProbe.runtime(ctx, permission)
    return CapabilityRow(
        key = "microphone",
        title = "麦克风",
        blurb = "会话输入区的语音输入；点麦克风时才申请",
        state = state,
        declared = PermProbe.manifestHas(ctx, permission),
        readout = listOf(
            if (state.isGreen()) "系统已允许录音；识别由系统 SpeechRecognizer 完成，APP 不保存音频"
            else "未授权时点麦克风会先向系统申请这项权限",
            "录音文件保存与回放：未实现",
        ),
        actions = listOf(CapAction.REQUEST, CapAction.APP_SETTINGS),
    )
}

/**
 * 八项能力的唯一快照入口。便宜判定在 onResume 直接跑；
 * [roots] / [usageTop] / [apps] 是后台线程算出来的慢读数，传 null 表示「还没查完」——
 * 那时对应行写「正在核对…」，绝不先把 0 或空列表当成结论。
 */
fun capabilitySnapshot(
    ctx: Context,
    prefs: SharedPreferences,
    roots: List<RootStat>? = null,
    usageTop: List<AppUsage>? = null,
    apps: InstalledAppReport? = null,
): List<CapabilityRow> {
    val liveRoots = Saf.persisted(ctx)
    val records = fileRootRecords(prefs)
    val loc = PermProbe.location(ctx)
    val notif = PermProbe.notifications(ctx)
    val exact = PermProbe.exactAlarmEnabled(ctx)
    val usage = PermProbe.usageAccessEnabled(ctx)
    val rows = listOf(
        CapabilityRow("alarm", "闹钟", "到点真能把提醒弹出来", PermProbe.special(ctx, "alarm", exact),
            declared = PermProbe.manifestHas(ctx, android.Manifest.permission.SCHEDULE_EXACT_ALARM),
            readout = listOfNotNull(
                lastAlarmFire(prefs)?.let { "上次真实触发 ${fmtTime(it)}" },
                PermProbe.nextOwnAlarmMs(ctx, prefs)?.let { "我们排着下一个 ${fmtTime(it)}" },
                if (PermProbe.bootReceiverRegistered(ctx)) "开机重排已注册" else "开机重排未注册",
                if (!exact) "没给精确闹钟时只能走系统合并的宽松档，可能晚几分钟" else null,
            ),
            actions = listOf(CapAction.EXACT_ALARM_SETTINGS, CapAction.BATTERY_SETTINGS, CapAction.APP_SETTINGS)),
        CapabilityRow("usage", "使用时长", "今天哪个应用花时间最多", PermProbe.special(ctx, "usage", usage),
            declared = PermProbe.manifestHas(ctx, android.Manifest.permission.PACKAGE_USAGE_STATS),
            readout = if (!usage) listOf("未授权，读不到任何使用数据")
            else usageTop?.let { if (it.isEmpty()) listOf("今天还没有应用使用记录") else it.take(3).map { u -> "${u.label} ${durationText(u.foregroundMs)}" } }
                ?: listOf("正在统计今日用量…"),
            actions = listOf(CapAction.USAGE_SETTINGS, CapAction.APP_SETTINGS)),
        CapabilityRow("calendar", "日历", "今天的安排", PermProbe.runtime(ctx, android.Manifest.permission.READ_CALENDAR),
            declared = PermProbe.manifestHas(ctx, android.Manifest.permission.READ_CALENDAR),
            readout = listOfNotNull(eventCountToday(ctx)?.let { "今天 $it 个日程" }, "写回日历：未实现"),
            actions = listOf(CapAction.REQUEST, CapAction.APP_SETTINGS)),
        CapabilityRow("contacts", "通讯录", "按名字找到人", PermProbe.runtime(ctx, android.Manifest.permission.READ_CONTACTS),
            declared = PermProbe.manifestHas(ctx, android.Manifest.permission.READ_CONTACTS),
            readout = listOfNotNull(contactCount(ctx)?.let { "$it 位联系人" }),
            actions = listOf(CapAction.REQUEST, CapAction.APP_SETTINGS)),
        CapabilityRow("files", "文件与媒体", "你挑的文件夹我只读；媒体库逐项现问", filesState(ctx, liveRoots, roots),
            declared = true,
            readout = (if (liveRoots.isEmpty()) listOf("还没有已授权目录")
            else roots?.let { rs -> rs.take(4).map { "${it.label} · ${it.countText}" } + if (rs.size > 4) listOf("…另有 ${rs.size - 4} 个目录") else emptyList() }
                ?: liveRoots.map { "已连接：${records[it] ?: it.substringAfterLast('%').take(24)}" }) +
                // 媒体库三件套逐项真实态：照片已接读取；视频/音频只有状态，功能没做就明写「未实现」。
                PermProbe.mediaBreakdown(ctx).map { (name, st) ->
                    "媒体库·$name：${st.labelZh()}" + (if (st == PermState.GRANTED && (name == "视频" || name == "音频")) "（读取功能未实现）" else "")
                } +
                // 分享通道也是「文件系统」能力的一部分：没声明 FileProvider 时导出会失败，如实说。
                listOf(if (PermProbe.fileProviderDeclared(ctx)) "分享通道（FileProvider）已声明" else "分享通道未声明：成果文件分享会失败"),
            actions = listOf(CapAction.OPEN_TREE, CapAction.REQUEST_MEDIA)),
        CapabilityRow("location", "位置", "把事和地点对上", loc.state,
            declared = PermProbe.manifestHas(ctx, android.Manifest.permission.ACCESS_FINE_LOCATION),
            readout = listOfNotNull(
                if (!loc.providersOn) "系统定位总开关未打开" else null,
                if (loc.fine && loc.coarse && !loc.background) "只允许使用期间，后台不采" else null,
                if (!loc.fine && loc.coarse) "只拿到粗略位置" else null,
            ),
            actions = buildList { add(CapAction.REQUEST); if (loc.fine || loc.coarse) { add(CapAction.REQUEST_BACKGROUND); add(CapAction.LOCATION_SETTINGS) } }),
        CapabilityRow("notification", "通知", "所有提醒的出口", notif.state,
            declared = PermProbe.manifestHas(ctx, android.Manifest.permission.POST_NOTIFICATIONS),
            readout = listOfNotNull(
                if (notif.channelId != null) "渠道「${notif.channelName ?: notif.channelId}」· ${notif.importanceLabel}" else "渠道未建立",
                if (!notif.switchOn) "系统里本 App 的通知总开关已关" else null,
            ),
            actions = if (Build.VERSION.SDK_INT >= 33) listOf(CapAction.REQUEST, CapAction.NOTIFY_SETTINGS) else listOf(CapAction.NOTIFY_SETTINGS, CapAction.APP_SETTINGS)),
        CapabilityRow("sms", "短信", "只读，用来说明上下文", PermProbe.runtime(ctx, android.Manifest.permission.READ_SMS),
            declared = PermProbe.manifestHas(ctx, android.Manifest.permission.READ_SMS),
            readout = listOfNotNull(smsCount(ctx)?.let { "$it 条（读取结果只在本机展示、不进网络请求；你粘进对话的那条会发出）" }),
            actions = listOf(CapAction.REQUEST, CapAction.APP_SETTINGS)),
        microphoneCapabilityRow(ctx),
    )
    // 应用枚举挂在「文件系统」行下面：它靠的是 QUERY_ALL_PACKAGES / <queries>，属于同一类可见性授权。
    val withApps = if (apps == null) rows else rows.map { r ->
        if (r.key != "files") r else r.copy(readout = r.readout + "可见应用 ${apps.total} 个（${apps.userCount} 个非系统）" + if (apps.seesNonLaunchable) "" else " · 只见可启动项，疑受可见性过滤")
    }
    return withApps
}

/**
 * 文件系统能力没有运行时权限，只有 SAF 持久授权：
 * 有目录 = 已授权；没目录但打开过选择器 = 已拒绝；从没打开 = 未申请；
 * 有目录但后台遍历发现全都读不到 = 受限（系统给了、provider 拿不出内容）。
 */
private fun filesState(ctx: Context, live: List<String>, walked: List<RootStat>?): PermState = when {
    walked != null && walked.isNotEmpty() && walked.all { !it.walk.reachable } -> PermState.RESTRICTED
    live.isNotEmpty() -> PermState.GRANTED
    PermLedger.requested(ctx, SAF_ASK_KEY) -> PermState.DENIED
    else -> PermState.NOT_ASKED
}

/** SAF 没有运行时弹框，「打开过目录选择器」就是它的「问过」信号。 */
const val SAF_ASK_KEY = "saf"

/** 绿勾计数：只数真的 GRANTED，其它状态一律不计。 */
fun connectedCount(ctx: Context, prefs: SharedPreferences): Int = permSummary(ctx, prefs).green

/**
 * 给 Today / Profile / Settings 用的轻量摘要：会做 ContentResolver 计数，**必须在后台线程调用**。
 * [restricted] 是「给了但被降级」（总开关关掉、只给粗略位置、只选了部分照片…），
 * 这些一律不计进 [green]，否则就是拿黄灯冒充绿灯。
 */
data class PermSummary(val green: Int, val restricted: Int, val denied: Int, val total: Int) {
    val label: String get() = "已授权 $green / $total" +
        (if (restricted > 0) " · 受限 $restricted" else "") +
        (if (denied > 0) " · 未通过 $denied" else "")
}

fun permSummary(ctx: Context, prefs: SharedPreferences): PermSummary {
    val rows = capabilitySnapshot(ctx, prefs)
    return PermSummary(
        green = rows.count { it.state.isGreen() },
        restricted = rows.count { it.state == PermState.RESTRICTED },
        denied = rows.count { it.state == PermState.DENIED || it.state == PermState.PERMANENTLY_DENIED },
        total = rows.size,
    )
}

/**
 * Reminders.Receiver 触发时落的证据账（本机 prefs，最多 20 条）。
 * 授权中心的「上次真实触发」读它——比「我们调用过 set()」强，因为它证明系统真的回调了。
 */
fun writeAlarmLog(ctx: Context, taskId: String, plannedAt: Long) {
    val p = ctx.getSharedPreferences("marguerite", Context.MODE_PRIVATE)
    val prev = try { JSONArray(p.getString(KEY_ALARM_LOG, "[]") ?: "[]") } catch (e: Exception) { JSONArray() }
    val out = JSONArray().put(JSONObject().put("fired", now()).put("planned", plannedAt).put("taskId", taskId))
    for (i in 0 until prev.length().coerceAtMost(19)) out.put(prev.getJSONObject(i))
    p.edit().putString(KEY_ALARM_LOG, out.toString()).apply()
}

fun alarmLogCount(ctx: Context): Int = try {
    JSONArray(ctx.getSharedPreferences("marguerite", Context.MODE_PRIVATE).getString(KEY_ALARM_LOG, "[]") ?: "[]").length()
} catch (e: Exception) { 0 }

// ── 没有系统弹窗、必须用户自己去设置里翻的授权 ──────────────────────────────────

/** 手机品牌：只用来给「去哪儿开」的具体路径文案，不参与任何状态判定。 */
enum class PhoneBrand(val label: String) {
    XIAOMI("小米 / Redmi"), HUAWEI("华为"), HONOR("荣耀"),
    OPPO("OPPO / 一加 / 真我"), VIVO("vivo / iQOO"), OTHER("其它安卓"),
}

fun phoneBrand(): PhoneBrand = when (Build.MANUFACTURER.trim().lowercase()) {
    "xiaomi", "redmi", "poco" -> PhoneBrand.XIAOMI
    "huawei" -> PhoneBrand.HUAWEI
    "honor" -> PhoneBrand.HONOR
    "oppo", "realme", "oneplus" -> PhoneBrand.OPPO
    "vivo", "iqoo" -> PhoneBrand.VIVO
    else -> PhoneBrand.OTHER
}

/**
 * 一项「要用户自己去设置里开」的授权。
 * [state] 为 null 表示系统根本没有可读的开关（自启动 / 后台运行这类）——
 * UI 必须写「系统不提供读数」，既不给绿勾也不给红叉。
 */
data class ManualGrantRow(
    val key: String,
    val title: String,
    val blurb: String,
    val state: PermState?,
    val readout: List<String>,
    val intent: Intent?,
)

/** 六项手动授权的唯一快照入口：状态全部现问现答。 */
fun manualGrants(ctx: Context): List<ManualGrantRow> {
    val overlayOn = runCatching { Settings.canDrawOverlays(ctx) }.getOrDefault(false)
    val overlayDeclared = PermProbe.manifestHas(ctx, android.Manifest.permission.SYSTEM_ALERT_WINDOW)
    val batteryOn = BatteryCtl.ignoring(ctx)
    val notif = PermProbe.notifications(ctx)
    val exact = PermProbe.exactAlarmEnabled(ctx)
    val bootOk = PermProbe.bootReceiverRegistered(ctx)
    return listOf(
        ManualGrantRow(
            key = "overlay",
            title = "悬浮窗",
            blurb = "视频调研投屏时显示「识别当前屏 / 批量 / 停止」悬浮球；未授权时仍可在 App 内操作",
            state = PermProbe.special(ctx, "overlay", overlayOn),
            readout = listOf(
                if (overlayOn) "系统已允许本 App 绘制悬浮窗" else "系统未允许本 App 绘制悬浮窗",
                if (overlayDeclared) "清单已声明 SYSTEM_ALERT_WINDOW" else "清单没声明 SYSTEM_ALERT_WINDOW，这项永远开不了",
            ),
            intent = settingsIntent(Settings.ACTION_MANAGE_OVERLAY_PERMISSION, ctx.packageName),
        ),
        ManualGrantRow(
            key = "battery",
            title = "电池优化白名单",
            blurb = "不加白名单，后台心跳会被系统休眠压缩，提醒可能晚到",
            state = PermProbe.special(ctx, "battery", batteryOn),
            readout = listOf(BatteryCtl.label(ctx)),
            intent = BatteryCtl.requestIntent(ctx) ?: BatteryCtl.openAllIntent(),
        ),
        ManualGrantRow(
            key = "notify_channel",
            title = "提醒通知渠道",
            blurb = "所有到点提醒都走这一个渠道；渠道被降级就只剩静默通知",
            state = notif.state,
            readout = listOfNotNull(
                if (notif.channelId != null) "渠道「${notif.channelName ?: notif.channelId}」· ${notif.importanceLabel}" else "渠道未建立",
                if (!notif.switchOn) "系统里本 App 的通知总开关是关的" else null,
                if (notif.permissionOk) null else "缺少 POST_NOTIFICATIONS 运行时权限（这一项有系统弹窗，去「系统能力」页申请）",
            ),
            intent = if (Build.VERSION.SDK_INT >= 26)
                Intent(Settings.ACTION_CHANNEL_NOTIFICATION_SETTINGS)
                    .putExtra(Settings.EXTRA_APP_PACKAGE, ctx.packageName)
                    .putExtra(Settings.EXTRA_CHANNEL_ID, Reminders.CHANNEL)
                    .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            else appNotificationSettings(ctx),
        ),
        ManualGrantRow(
            key = "exact_alarm",
            title = "精确闹钟",
            blurb = "不给精确闹钟时提醒只能走系统合并的宽松档，可能晚几分钟",
            state = if (Build.VERSION.SDK_INT < 31) PermState.GRANTED else PermProbe.special(ctx, "alarm", exact),
            readout = listOf(
                if (exact) "AlarmManager 允许排精确闹钟" else "AlarmManager 不允许排精确闹钟",
                if (Build.VERSION.SDK_INT < 31) "Android 11 及以下没有这个开关" else "Android 12+ 是特殊访问，需要在设置里打开",
            ),
            intent = if (Build.VERSION.SDK_INT >= 31)
                settingsIntent(Settings.ACTION_REQUEST_SCHEDULE_EXACT_ALARM, ctx.packageName) else null,
        ),
        ManualGrantRow(
            key = "background_run",
            title = "后台运行与自启动",
            blurb = "各品牌自己的省电策略；系统没有可读开关，只能由你在设置里确认",
            state = null,
            readout = listOf("系统不提供「自启动 / 后台活动」的可读状态，这里不给绿勾也不给红叉"),
            intent = appDetailsIntent(ctx.packageName),
        ),
        ManualGrantRow(
            key = "boot",
            title = "开机重排提醒",
            blurb = "重启后把没触发的提醒重新排进 AlarmManager",
            state = if (bootOk) PermState.GRANTED else PermState.RESTRICTED,
            readout = listOf(
                if (bootOk) "开机广播接收器已在系统里注册" else "开机广播接收器没注册上：重启后提醒不会重排",
            ),
            intent = appDetailsIntent(ctx.packageName),
        ),
    )
}

/** 按品牌给出「具体点哪儿」；文案是路径指引，不代替系统判定。 */
fun manualGuideSteps(key: String, brand: PhoneBrand): List<String> = when (key) {
    "overlay" -> when (brand) {
        PhoneBrand.XIAOMI -> listOf("设置 → 应用设置 → 应用管理 → Marguerite", "进入「其他权限」", "打开「显示在其他应用上层」")
        PhoneBrand.HUAWEI, PhoneBrand.HONOR -> listOf("设置 → 应用 → 应用管理 → Marguerite", "进入「权限」", "打开「悬浮窗」")
        PhoneBrand.OPPO -> listOf("设置 → 应用管理 → Marguerite", "进入「权限」", "打开「悬浮窗」")
        PhoneBrand.VIVO -> listOf("设置 → 应用与通知 → 权限管理 → Marguerite", "打开「悬浮窗」")
        PhoneBrand.OTHER -> listOf("设置 → 应用 → Marguerite", "进入「权限」或「特殊应用权限」", "打开「显示在其他应用上层 / 悬浮窗」")
    }
    "battery" -> when (brand) {
        PhoneBrand.XIAOMI -> listOf("设置 → 应用设置 → 应用管理 → Marguerite", "进入「省电策略」", "选「无限制」")
        PhoneBrand.HUAWEI, PhoneBrand.HONOR -> listOf("设置 → 应用 → 应用管理 → Marguerite", "进入「耗电管理」", "允许「后台活动」，并把应用启动管理改成手动管理后三项全开")
        PhoneBrand.OPPO -> listOf("设置 → 电池 → 应用耗电管理 → Marguerite", "允许「后台运行」与「自启动」")
        PhoneBrand.VIVO -> listOf("设置 → 电池 → 后台高耗电", "找到 Marguerite 并允许后台高耗电")
        PhoneBrand.OTHER -> listOf("设置 → 应用 → Marguerite → 电池", "把「后台活动限制」关掉，或选「无限制」")
    }
    "notify_channel" -> when (brand) {
        PhoneBrand.XIAOMI -> listOf("设置 → 应用设置 → 应用管理 → Marguerite → 通知管理", "打开「允许通知」", "把提醒渠道设成「重要」并允许横幅")
        PhoneBrand.HUAWEI, PhoneBrand.HONOR -> listOf("设置 → 应用 → 应用管理 → Marguerite → 通知", "打开「允许通知」", "允许横幅与锁屏通知")
        PhoneBrand.OPPO -> listOf("设置 → 通知与状态栏 → 应用通知 → Marguerite", "打开通知", "允许横幅与锁屏通知")
        PhoneBrand.VIVO -> listOf("设置 → 应用与通知 → 应用通知 → Marguerite", "打开通知", "允许横幅与锁屏通知")
        PhoneBrand.OTHER -> listOf("设置 → 应用 → Marguerite → 通知", "打开「允许通知」", "把提醒渠道的重要级调到「默认」以上")
    }
    "exact_alarm" -> when (brand) {
        PhoneBrand.XIAOMI -> listOf("设置 → 应用设置 → 应用管理 → Marguerite", "进入「其他权限」", "打开「闹钟和提醒」")
        PhoneBrand.HUAWEI, PhoneBrand.HONOR -> listOf("设置 → 应用 → 应用管理 → Marguerite", "进入「权限」", "打开「闹钟和提醒」")
        PhoneBrand.OPPO -> listOf("设置 → 应用管理 → Marguerite", "进入「权限」", "打开「闹钟和提醒」")
        PhoneBrand.VIVO -> listOf("设置 → 应用与通知 → 权限管理 → Marguerite", "打开「闹钟和提醒」")
        PhoneBrand.OTHER -> listOf("设置 → 应用 → 特殊应用权限 → 闹钟和提醒", "找到 Marguerite 并打开")
    }
    "background_run" -> when (brand) {
        PhoneBrand.XIAOMI -> listOf("设置 → 应用设置 → 应用管理 → Marguerite", "打开「自启动」")
        PhoneBrand.HUAWEI, PhoneBrand.HONOR -> listOf("设置 → 应用 → 应用启动管理 → Marguerite", "关掉「自动管理」", "手动打开「允许自动启动」「允许关联启动」「允许后台活动」")
        PhoneBrand.OPPO -> listOf("设置 → 应用管理 → Marguerite", "打开「允许自启动」与「允许关联启动」")
        PhoneBrand.VIVO -> listOf("设置 → 应用与通知 → 权限管理 → 自启动", "找到 Marguerite 并打开")
        PhoneBrand.OTHER -> listOf("在系统设置里找「自启动管理」或「后台管理」", "把 Marguerite 设为允许")
    }
    else -> listOf("这一项由清单声明 + 系统广播注册决定，不需要额外设置", "如果重启后提醒没重排，去「系统能力」页看闹钟那一行")
}
