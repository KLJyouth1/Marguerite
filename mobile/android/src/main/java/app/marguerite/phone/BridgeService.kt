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
import kotlin.random.Random

/**
 * 常驻链路：前台服务按退避拍长走 /api/phone/progress 心跳（复用 Net.kt 的
 * DesktopLink 会话语义——同一设备令牌、同一进度落盘键），断线自动下一拍重试。
 * UI 与服务的状态经由 [BridgeCtl] 双向同步：服务真实在跑才算「已开启」，
 * 启动失败 / 被系统杀掉都会如实反映。
 */
object BridgeCtl {
    const val PREF_KEY = "bridgeServiceOn"
    /** 心跳基准间隔（**成功**后的固定拍长）。 */
    const val HEARTBEAT_MS = 45_000L
    /** 失败退避封顶（300s）：无退避的固定 45s 重试会在网关不可达时把电池和网关一起拖垮。 */
    const val HEARTBEAT_MAX_MS = 300_000L
    /** 抖动幅度（±20%）：打散多设备同时重连造成的惊群。 */
    const val HEARTBEAT_JITTER = 0.2
    /** 退避下限：抖动不得把拍长压到比 1s 还短。 */
    const val HEARTBEAT_MIN_MS = 1_000L

    var running by mutableStateOf(false); internal set
    /** 最近一次**成功**心跳的时刻。失败的心跳绝不推进它——否则「心跳新鲜」会冒充「在线」。 */
    var lastBeat by mutableStateOf(0L); internal set
    /** 最近一次心跳**尝试**的时刻（成功与否都推进），用于显示「最后一次试连是什么时候」。 */
    var lastAttempt by mutableStateOf(0L); internal set
    /** 最近一拍是否成功。UI 的「在线」判定必须读它，不能只读 lastBeat 的新鲜度。 */
    var lastBeatOk by mutableStateOf(false); internal set
    var lastError by mutableStateOf(""); internal set
    var consecutiveFails by mutableStateOf(0); internal set
    var lastProgressText by mutableStateOf(""); internal set

    /**
     * 心跳闸门（契约档位）：失败落在 NEVER / MANUAL 档后**不再发请求**，直到解除条件生效。
     * 纯状态机在 [HeartbeatGate]；这里只持有进程级实例，便于 UI 显式解除。
     */
    val heartbeat = HeartbeatGate.Latch()

    /** 心跳是否因契约档位暂停发请求；true 时这一拍一个请求都没发，界面不得显示在线。 */
    var pausedByContract by mutableStateOf(false); internal set

    /**
     * 错误动作入口 / 用户手动刷新：解除契约档位暂停，让下一拍重新发请求。
     * 只解除闸门，不发任何请求 —— 真的发不发仍由 [BridgeService.beat] 按契约判定。
     */
    fun resumeHeartbeat() {
        heartbeat.resume()
        pausedByContract = false
    }

    /**
     * 握手如实回报的连接身份（设备令牌 = `kind:device` + scopes；本地 owner = `kind:local`）。
     * null = 本轮尚未握手成功。UI 的角色档位只能读它，不能猜。
     */
    var self by mutableStateOf<DeviceSelf?>(null); internal set

    /** 开关持久意图（用户点了才算「想开」）；running 只反映真实运行态。 */
    fun desired(ctx: Context): Boolean = ctx.getSharedPreferences("marguerite", Context.MODE_PRIVATE).getBoolean(PREF_KEY, false)

    /**
     * 按连续失败次数算下一拍间隔：45 → 90 → 180 → 300s 封顶，再乘 ±20% 抖动。
     *
     * 成功一次就把 `consecutiveFails` 归零（见 [BridgeService.beat]），因此退避
     * 只在网关确实不可达时增长，恢复后立刻回到基准拍长。
     */
    fun nextDelayMs(consecutiveFails: Int): Long {
        val shift = consecutiveFails.coerceIn(0, 3)
        val base = (HEARTBEAT_MS shl shift).coerceAtMost(HEARTBEAT_MAX_MS)
        val span = (base * HEARTBEAT_JITTER).toLong()
        val delta = if (span > 0L) Random.nextLong(-span, span + 1L) else 0L
        return (base + delta).coerceIn(HEARTBEAT_MIN_MS, HEARTBEAT_MAX_MS)
    }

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

        /** 心跳暂停期写进 [BridgeCtl] 与通知的三处文案。 */
        internal data class PausedCopy(val error: String, val progress: String, val note: String)

        /**
         * 心跳暂停期的文案，按本机凭据真值分两种——两种都暂停心跳、都不显示「已配对 / 在线」：
         * - 本机没有设备令牌 = 从未配对 → 「尚未配对」；
         * - 令牌仍在本机但已被网关判失效 = 配对已失效 → 「配对已失效，需重新签发配对码」。
         *
         * 凭据在场且未失效（已配对）不该暂停，返回 null。分支顺序与设备页「配对状态」一致：
         * 没有凭据就谈不上失效。
         */
        internal fun pausedCopy(credentialPresent: Boolean, pairingInvalid: Boolean): PausedCopy? = when {
            !credentialPresent -> PausedCopy("尚未配对，心跳暂停。", "尚未配对", "尚未配对：先在连接页完成配对")
            pairingInvalid -> PausedCopy("配对已失效，需重新签发配对码，心跳暂停。", "配对已失效", "配对已失效，需重新签发配对码")
            else -> null
        }

        /**
         * 契约档位暂停期的文案：只说「发生了什么 + 怎么解除」，绝不写「重试中」。
         *
         * 契约字段（reason / retry）是 ASCII 标识，原样带出便于核对；文案单向取自契约，
         * **不得被解析回契约**（[HeartbeatGate] 只读结构化投影，不读这里的任何字符串）。
         */
        internal fun contractPausedCopy(error: ContractError?): PausedCopy {
            val reason = error?.reason ?: "UNKNOWN"
            val tier = error?.retry?.name ?: "UNKNOWN"
            return PausedCopy(
                "心跳已暂停：$reason（重试档位 $tier，契约不允许自动重试）。改网关地址、重新配对或手动刷新后才会恢复。",
                "心跳已暂停",
                "心跳已暂停：$reason（档位 $tier），等待处理后恢复",
            )
        }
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
                // 退避 + 抖动：网关不可达时不再固定 45s 硬重试。
                // 契约档位暂停期只做状态检查（不发任何请求），因此按基准拍长醒一次就够。
                delay(
                    if (BridgeCtl.pausedByContract) BridgeCtl.HEARTBEAT_MS
                    else BridgeCtl.nextDelayMs(BridgeCtl.consecutiveFails),
                )
            }
        }
    }

    /** 一次心跳：走 DesktopLink 的同一份令牌与会话；结果原样反映到通知与 [BridgeCtl]。 */
    internal suspend fun beat(model: AppModel) {
        if (!model.desktop.paired) {
            // 暂停条件与行为不变；只是把「从未配对」与「配对已失效」分开说（见 pausedCopy）。
            val copy = pausedCopy(model.desktop.credentialPresent, model.desktop.pairingInvalid) ?: return
            BridgeCtl.lastError = copy.error
            BridgeCtl.running = true
            BridgeCtl.lastBeatOk = false
            BridgeCtl.lastProgressText = copy.progress
            refreshNote(copy.note)
            return
        }
        // 契约档位闸门：NEVER / MANUAL 失败后暂停发请求；解除条件生效前**一个请求都不发**。
        if (!BridgeCtl.heartbeat.shouldSend(HeartbeatGate.epochOf(model.desktop))) {
            val copy = contractPausedCopy(model.desktop.lastContractError)
            BridgeCtl.pausedByContract = true
            BridgeCtl.lastBeatOk = false
            BridgeCtl.lastError = copy.error
            BridgeCtl.lastProgressText = copy.progress
            refreshNote(copy.note)
            return
        }
        val ok = model.desktop.refresh()
        BridgeCtl.lastAttempt = now()
        if (ok) {
            BridgeCtl.heartbeat.onSuccess()
            BridgeCtl.pausedByContract = false
            // 只有成功才推进 lastBeat：网关被杀后，下一拍失败必须立刻把 UI 从「在线」翻下来。
            BridgeCtl.lastBeat = BridgeCtl.lastAttempt
            BridgeCtl.lastBeatOk = true
            BridgeCtl.consecutiveFails = 0
            BridgeCtl.lastError = ""
            BridgeCtl.lastProgressText = model.desktop.progressText()
            refreshNote(model.desktop.progressText())
        } else {
            val error = model.desktop.lastContractError
            // 读契约档位：NEVER / MANUAL → 暂停发请求；BACKOFF → 下一拍退避重试。
            val suspended = BridgeCtl.heartbeat.onFailure(error, HeartbeatGate.epochOf(model.desktop))
            BridgeCtl.pausedByContract = suspended
            BridgeCtl.lastBeatOk = false
            BridgeCtl.consecutiveFails += 1
            if (suspended) {
                val copy = contractPausedCopy(error)
                BridgeCtl.lastError = copy.error
                BridgeCtl.lastProgressText = copy.progress
                refreshNote(copy.note)
            } else {
                BridgeCtl.lastError = model.desktop.notice.ifEmpty { "心跳失败（第 ${BridgeCtl.consecutiveFails} 次），下一拍自动重试。" }
                BridgeCtl.lastProgressText = "心跳失败，重试中"
                refreshNote("心跳失败（连续 ${BridgeCtl.consecutiveFails} 次），重试中")
            }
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