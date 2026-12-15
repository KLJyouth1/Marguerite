package app.marguerite.phone

import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.Build
import android.os.IBinder
import android.os.PowerManager
import androidx.core.app.NotificationCompat
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch

/**
 * 常驻链路：前台服务每 45s 走一次 /api/phone/progress 心跳（复用 Net.kt 的
 * DesktopLink 会话语义——同一设备令牌、同一进度落盘键），断线自动下一拍重试。
 * UI 与服务的状态经由 [BridgeCtl] 双向同步：服务真实在跑才算「已开启」，
 * 启动失败 / 被系统杀掉都会如实反映。
 */
object BridgeCtl {
    const val PREF_KEY = "bridgeServiceOn"
    const val HEARTBEAT_MS = 45_000L

    var running by mutableStateOf(false); internal set
    var lastBeat by mutableStateOf(0L); internal set
    var lastError by mutableStateOf(""); internal set
    var consecutiveFails by mutableStateOf(0); internal set
    var lastProgressText by mutableStateOf(""); internal set

    /** 开关持久意图（用户点了才算「想开」）；running 只反映真实运行态。 */
    fun desired(ctx: Context): Boolean = ctx.getSharedPreferences("marguerite", Context.MODE_PRIVATE).getBoolean(PREF_KEY, false)

    fun start(ctx: Context) {
        ctx.getSharedPreferences("marguerite", Context.MODE_PRIVATE).edit().putBoolean(PREF_KEY, true).apply()
        val i = Intent(ctx, BridgeService::class.java).setAction(BridgeService.ACTION_START)
        try {
            if (Build.VERSION.SDK_INT >= 26) ctx.startForegroundService(i) else ctx.startService(i)
        } catch (e: Exception) {
            // FGS 启动被系统拒绝（如后台限制）：撤掉意图并如实报错，不假装在跑。
            ctx.getSharedPreferences("marguerite", Context.MODE_PRIVATE).edit().putBoolean(PREF_KEY, false).apply()
            lastError = "前台服务启动失败：${e.message ?: e.javaClass.simpleName}"
        }
    }

    fun stop(ctx: Context) {
        ctx.getSharedPreferences("marguerite", Context.MODE_PRIVATE).edit().putBoolean(PREF_KEY, false).apply()
        try { ctx.stopService(Intent(ctx, BridgeService::class.java)) } catch (e: Exception) { }
        if (!BridgeCtl.running) BridgeCtl.lastError = ""
    }
}

/**
 * 电池白名单引导：状态只读系统真值（isIgnoringBatteryOptimizations），
 * 跳转申请后仍未授予就如实显示「未授予」，不写「已优化」这类粉饰文案。
 */
object BatteryCtl {
    fun ignoring(ctx: Context): Boolean = try {
        val pm = ctx.getSystemService(PowerManager::class.java) ?: return false
        pm.isIgnoringBatteryOptimizations(ctx.packageName)
    } catch (e: Exception) { false }

    fun requestIntent(ctx: Context): Intent? = try {
        Intent(android.provider.Settings.ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS)
            .setData(android.net.Uri.parse("package:" + ctx.packageName))
    } catch (e: Exception) { null }

    fun openAllIntent(): Intent = Intent(android.provider.Settings.ACTION_IGNORE_BATTERY_OPTIMIZATION_SETTINGS)

    fun label(ctx: Context): String = if (ignoring(ctx)) "已加入白名单" else "未授予（后台心跳可能被系统休眠压缩）"
}

class BridgeService : Service() {
    companion object {
        const val ACTION_START = "app.marguerite.phone.bridge.START"
        const val ACTION_STOP = "app.marguerite.phone.bridge.STOP"
        const val CHANNEL = "bridge"
        const val NOTIFY_ID = 4701
    }

    private var scope: CoroutineScope? = null
    private var job: Job? = null

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        if (intent?.action == ACTION_STOP) { shutdown(); return START_NOT_STICKY }
        becomeForeground()
        if (job == null) loop()
        return START_STICKY
    }

    /** API 34：必须声明 FGS 类型；dataSync 与 manifest 的 foregroundServiceType 一致。 */
    private fun becomeForeground() {
        ensureChannel()
        val open = PendingIntent.getActivity(this, NOTIFY_ID, Intent(this, MainActivity::class.java).putExtra("open", "connections"), PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE)
        val n = NotificationCompat.Builder(this, CHANNEL)
            .setSmallIcon(android.R.drawable.ic_menu_rotate)
            .setContentTitle("Marguerite · 桌面链路")
            .setContentText(BridgeCtl.lastProgressText.ifEmpty { "心跳待命" })
            .setOngoing(true).setContentIntent(open).build()
        try {
            if (Build.VERSION.SDK_INT >= 34) startForeground(NOTIFY_ID, n, ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC)
            else if (Build.VERSION.SDK_INT >= 29) startForeground(NOTIFY_ID, n, ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC)
            else startForeground(NOTIFY_ID, n)
        } catch (e: Exception) {
            BridgeCtl.lastError = "前台通知挂不上：${e.message ?: e.javaClass.simpleName}"
            BridgeCtl.running = false
            stopSelf()
        }
    }

    private fun ensureChannel() {
        if (Build.VERSION.SDK_INT < 26) return
        val nm = getSystemService(NotificationManager::class.java) ?: return
        if (nm.getNotificationChannel(CHANNEL) == null) nm.createNotificationChannel(NotificationChannel(CHANNEL, "桌面链路", NotificationManager.IMPORTANCE_LOW))
    }

    private fun loop() {
        val s = CoroutineScope(Dispatchers.Default)
        scope = s
        job = s.launch {
            val model = AppModel(getSharedPreferences("marguerite", Context.MODE_PRIVATE), PrivateStore(this@BridgeService))
            BridgeCtl.running = true
            while (isActive) {
                beat(model)
                delay(BridgeCtl.HEARTBEAT_MS)
            }
        }
    }

    /** 一次心跳：走 DesktopLink 的同一份令牌与会话；结果原样反映到通知与 [BridgeCtl]。 */
    private suspend fun beat(model: AppModel) {
        if (!model.desktop.paired) {
            BridgeCtl.lastError = "尚未配对，心跳暂停。"
            BridgeCtl.running = true
            BridgeCtl.lastProgressText = "尚未配对"
            refreshNote("尚未配对：先在连接页完成配对")
            return
        }
        val ok = model.desktop.refresh()
        BridgeCtl.lastBeat = now()
        if (ok) {
            BridgeCtl.consecutiveFails = 0
            BridgeCtl.lastError = ""
            BridgeCtl.lastProgressText = model.desktop.progressText()
            refreshNote(model.desktop.progressText())
        } else {
            BridgeCtl.consecutiveFails += 1
            BridgeCtl.lastError = model.desktop.notice.ifEmpty { "心跳失败（第 ${BridgeCtl.consecutiveFails} 次），下一拍自动重试。" }
            BridgeCtl.lastProgressText = "心跳失败，重试中"
            refreshNote("心跳失败（连续 ${BridgeCtl.consecutiveFails} 次），重试中")
        }
    }

    private fun refreshNote(text: String) {
        if (!BridgeCtl.running) return
        val open = PendingIntent.getActivity(this, NOTIFY_ID, Intent(this, MainActivity::class.java).putExtra("open", "connections"), PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE)
        try {
            val nm = getSystemService(NotificationManager::class.java) ?: return
            nm.notify(NOTIFY_ID, NotificationCompat.Builder(this, CHANNEL)
                .setSmallIcon(android.R.drawable.ic_menu_rotate)
                .setContentTitle("Marguerite · 桌面链路")
                .setContentText(text).setOngoing(true).setContentIntent(open).build())
        } catch (e: Exception) { /* 通知权限被关：服务继续跑，页面里如实显示通知状态 */ }
    }

    private fun shutdown() {
        job?.cancel(); job = null
        scope?.cancel(); scope = null
        BridgeCtl.running = false
        stopForeground(STOP_FOREGROUND_REMOVE)
        stopSelf()
    }

    override fun onDestroy() {
        shutdown()
        super.onDestroy()
    }
}