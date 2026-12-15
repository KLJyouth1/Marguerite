package app.marguerite.phone.video

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.graphics.Bitmap
import android.graphics.PixelFormat
import android.hardware.display.DisplayManager
import android.hardware.display.VirtualDisplay
import android.media.Image
import android.media.ImageReader
import android.media.projection.MediaProjection
import android.media.projection.MediaProjectionManager
import android.os.Build
import android.os.Handler
import android.os.HandlerThread
import android.os.IBinder
import android.os.SystemClock
import android.util.DisplayMetrics
import android.view.WindowManager
import androidx.core.content.ContextCompat
import androidx.core.content.IntentCompat
import app.marguerite.phone.newId
import java.nio.ByteBuffer
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.cancelChildren
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.launch

/**
 * 视频调研前台服务。
 *
 * Android 14 启动顺序（顺序错会抛 SecurityException）：
 * Activity 拿到本次 MediaProjection 授权结果 → startForegroundService →
 * onStartCommand 立即 startForeground(type=mediaProjection) → getMediaProjection →
 * 注册 Callback → 创建 VirtualDisplay。每次开始都使用当次系统授权结果，不缓存复用。
 *
 * 采集只在用户启动的会话中进行；批量模式最快 1fps，且画面未变化时不送 OCR。
 * 本服务没有手势注入、自动滚动、自动打开应用或无障碍调用。
 */
class VideoResearchService : Service() {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    private lateinit var handlerThread: HandlerThread
    private lateinit var handler: Handler
    private lateinit var processor: VideoFrameProcessor
    private val throttle = CaptureThrottle()
    private val textDeduplicator = OcrFrameDeduplicator()

    private var projection: MediaProjection? = null
    private var projectionCallback: MediaProjection.Callback? = null
    private var virtualDisplay: VirtualDisplay? = null
    private var imageReader: ImageReader? = null
    private var latestBitmap: Bitmap? = null
    private var previousSample: ByteArray? = null

    private var processing = false
    private var batch = false
    private var singleRequested = false
    private var singleScheduled = false
    private var batchScheduled = false
    private var sessionId = ""
    private var stopped = false
    private var width = 1
    private var height = 1
    private var densityDpi = 1

    override fun onBind(intent: Intent?): IBinder? = null

    /** 悬浮球属于当前已激活服务，直接在主线程执行，避免后台 startService/FGS 限制。 */
    fun onFloatingAction(action: String) {
        handler.post {
            when (action) {
                ACTION_STOP -> finishStop()
                ACTION_CAPTURE_SINGLE -> if (projection != null) requestSingle()
                ACTION_TOGGLE_BATCH -> if (projection != null) toggleBatch()
            }
        }
    }

    override fun onCreate() {
        super.onCreate()
        handlerThread = HandlerThread("video-research-capture").also { it.start() }
        handler = Handler(handlerThread.looper)
        processor = VideoFrameProcessor(applicationContext, textDeduplicator)
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        when (intent?.action) {
            ACTION_STOP -> {
                stopResearch()
                stopForeground(STOP_FOREGROUND_REMOVE)
                stopSelf()
                return START_NOT_STICKY
            }
            ACTION_CAPTURE_SINGLE -> {
                if (projection != null) requestSingle()
                else VideoResearchMonitor.update {
                    it.copy(lastMessage = "投屏尚未建立，请回到 Marguerite 的视频调研页重新授权")
                }
                return START_NOT_STICKY
            }
            ACTION_TOGGLE_BATCH -> {
                if (projection == null) {
                    VideoResearchMonitor.update {
                        it.copy(lastMessage = "投屏尚未建立；请在 App 内授权后再使用批量模式")
                    }
                } else {
                    toggleBatch()
                }
                return START_NOT_STICKY
            }
        }

        if (intent == null) {
            stopSelf()
            return START_NOT_STICKY
        }
        val resultCode = intent.getIntExtra(EXTRA_RESULT_CODE, 0)
        @Suppress("DEPRECATION")
        val data = IntentCompat.getParcelableExtra(intent, EXTRA_RESULT_DATA, Intent::class.java)
        if (resultCode == 0 || data == null) {
            failAndStop("缺少本次系统投屏授权结果，未开始抓帧")
            return START_NOT_STICKY
        }

        batch = intent.getBooleanExtra(EXTRA_BATCH, false)
        sessionId = newId()
        stopped = false
        VideoResearchMonitor.reset(batch)
        try {
            startAsMediaProjectionForeground()
        } catch (error: Exception) {
            failAndStop("前台服务启动被系统拒绝：${error.message ?: error.javaClass.simpleName}")
            return START_NOT_STICKY
        }

        val manager = getSystemService(MediaProjectionManager::class.java)
        if (manager == null) {
            failAndStop("本机没有 MediaProjectionManager，未开始抓帧")
            return START_NOT_STICKY
        }

        try {
            val mediaProjection = manager.getMediaProjection(resultCode, data)
            if (mediaProjection == null) {
                failAndStop("系统未返回 MediaProjection；请重新授权")
                return START_NOT_STICKY
            }
            projection = mediaProjection
            val callback = object : MediaProjection.Callback() {
                override fun onStop() {
                    handler.post {
                        if (!stopped) {
                            VideoResearchMonitor.update {
                                it.copy(phase = VideoPhase.IDLE, lastMessage = "系统已结束投屏，采集停止")
                            }
                        }
                        finishStop()
                    }
                }
            }
            projectionCallback = callback
            // 必须在 createVirtualDisplay 前注册，系统回收投屏时才能及时释放图像通道。
            mediaProjection.registerCallback(callback, handler)
            createVirtualDisplay(mediaProjection)
            VideoResearchMonitor.update {
                it.copy(
                    phase = VideoPhase.CAPTURING,
                    lastMessage = if (batch) "批量采集中；最快 1 帧/秒，仅识别变化画面" else "投屏已建立；点悬浮球或等待首屏识别",
                )
            }
            if (!batch) requestSingle()
            if (android.provider.Settings.canDrawOverlays(this)) {
                VideoResearchOverlay.show(this)
            }
        } catch (error: Exception) {
            failAndStop("投屏建立失败：${error.message ?: error.javaClass.simpleName}")
        }
        return START_NOT_STICKY
    }

    private fun toggleBatch() {
        if (batch) {
            finishStop()
            return
        }
        batch = true
        VideoResearchMonitor.update {
            it.copy(batch = true, lastMessage = "批量模式已开启；画面变化且距上帧至少 1 秒才识别")
        }
        handler.post { maybeCaptureBatch(SystemClock.elapsedRealtime(), force = true) }
    }

    private fun startAsMediaProjectionForeground() {
        createNotificationChannel()
        val notification = buildNotification()
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            startForeground(
                NOTIFICATION_ID,
                notification,
                ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PROJECTION,
            )
        } else {
            @Suppress("DEPRECATION")
            startForeground(NOTIFICATION_ID, notification)
        }
    }

    private fun createNotificationChannel() {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O) return
        val manager = getSystemService(NotificationManager::class.java) ?: return
        val channel = NotificationChannel(
            CHANNEL_ID,
            "视频调研采集",
            NotificationManager.IMPORTANCE_LOW,
        ).apply {
            description = "投屏期间显示采集状态与停止入口；不播放声音"
            setShowBadge(false)
        }
        manager.createNotificationChannel(channel)
    }

    private fun buildNotification(): Notification {
        val launchIntent = packageManager.getLaunchIntentForPackage(packageName)
        val contentIntent = if (launchIntent == null) null else PendingIntent.getActivity(
            this,
            0,
            launchIntent,
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )
        val stopIntent = PendingIntent.getService(
            this,
            1,
            Intent(this, VideoResearchService::class.java).setAction(ACTION_STOP),
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )
        val builder = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            Notification.Builder(this, CHANNEL_ID)
        } else {
            @Suppress("DEPRECATION")
            Notification.Builder(this)
        }
        builder
            .setSmallIcon(android.R.drawable.ic_menu_view)
            .setContentTitle("Marguerite 视频调研")
            .setContentText(if (batch) "本机识别变化画面，最快每秒 1 帧" else "正在采集当前屏幕；可随时停止")
            .setOngoing(true)
            .setOnlyAlertOnce(true)
            .setContentIntent(contentIntent)
            .addAction(android.R.drawable.ic_menu_close_clear_cancel, "停止", stopIntent)
        return builder.build()
    }

    private fun createVirtualDisplay(mediaProjection: MediaProjection) {
        val metrics = DisplayMetrics()
        @Suppress("DEPRECATION")
        (getSystemService(WindowManager::class.java) ?: error("没有 WindowManager")).defaultDisplay.getRealMetrics(metrics)
        val sourceWidth = metrics.widthPixels.coerceAtLeast(1)
        val sourceHeight = metrics.heightPixels.coerceAtLeast(1)
        densityDpi = metrics.densityDpi
        val scale = MAX_EDGE.toFloat() / maxOf(sourceWidth, sourceHeight)
        width = if (scale < 1f) (sourceWidth * scale).toInt().coerceAtLeast(1) else sourceWidth
        height = if (scale < 1f) (sourceHeight * scale).toInt().coerceAtLeast(1) else sourceHeight

        val reader = ImageReader.newInstance(width, height, PixelFormat.RGBA_8888, 2)
        imageReader = reader
        reader.setOnImageAvailableListener({ available ->
            val image = runCatching { available.acquireLatestImage() }.getOrNull()
            if (image == null) return@setOnImageAvailableListener
            val bitmap = runCatching { imageToBitmap(image, width, height) }.getOrNull()
            image.close()
            if (bitmap != null) onFrame(bitmap)
        }, handler)

        virtualDisplay = mediaProjection.createVirtualDisplay(
            "Marguerite 视频调研",
            width,
            height,
            densityDpi,
            DisplayManager.VIRTUAL_DISPLAY_FLAG_AUTO_MIRROR,
            reader.surface,
            null,
            handler,
        )
    }

    private fun imageToBitmap(image: Image, expectedWidth: Int, expectedHeight: Int): Bitmap? {
        val plane = image.planes.firstOrNull() ?: return null
        val buffer = plane.buffer ?: return null
        val pixelStride = plane.pixelStride
        val rowStride = plane.rowStride
        if (pixelStride <= 0 || rowStride <= 0) return null
        val rowWidth = rowStride / pixelStride
        if (rowWidth < expectedWidth || expectedHeight <= 0) return null
        val rowBytes = expectedWidth * pixelStride
        val packed = ByteBuffer.allocateDirect(rowBytes * expectedHeight)
        buffer.rewind()
        for (row in 0 until expectedHeight) {
            buffer.position(row * rowStride)
            val limit = buffer.position() + rowBytes
            buffer.limit(limit)
            packed.put(buffer)
            buffer.limit(buffer.capacity())
        }
        packed.flip()
        val bitmap = Bitmap.createBitmap(expectedWidth, expectedHeight, Bitmap.Config.ARGB_8888)
        bitmap.copyPixelsFromBuffer(packed)
        return bitmap
    }

    private fun onFrame(bitmap: Bitmap) {
        if (stopped) {
            bitmap.recycle()
            return
        }
        latestBitmap?.takeIf { it !== bitmap && !it.isRecycled }?.recycle()
        latestBitmap = bitmap
        val now = SystemClock.elapsedRealtime()
        if (singleRequested) {
            scheduleSingleIfNeeded(now)
        } else if (batch && !processing) {
            if (throttle.due(now)) maybeCaptureBatch(now, force = false) else scheduleBatch(now)
        }
    }

    /** ImageReader 不会恰好每 1 秒来一帧；节流剩余时间到点后主动检查最后一帧。 */
    private fun scheduleBatch(now: Long) {
        if (!batch || batchScheduled || processing || singleRequested || stopped) return
        val remaining = throttle.remainingMs(now)
        if (remaining <= 0L) {
            maybeCaptureBatch(SystemClock.elapsedRealtime(), force = false)
            return
        }
        batchScheduled = true
        handler.postDelayed({
            batchScheduled = false
            if (batch && !processing && !singleRequested) {
                maybeCaptureBatch(SystemClock.elapsedRealtime(), force = false)
            }
        }, remaining + 10L)
    }

    private fun requestSingle() {
        singleRequested = true
        handler.post { scheduleSingleIfNeeded(SystemClock.elapsedRealtime()) }
    }

    private fun scheduleSingleIfNeeded(now: Long) {
        if (!singleRequested || singleScheduled || processing) return
        val latest = latestBitmap
        if (latest == null || latest.isRecycled) return
        val remaining = throttle.remainingMs(now)
        if (remaining > 0L) {
            singleScheduled = true
            handler.postDelayed({
                singleScheduled = false
                scheduleSingleIfNeeded(SystemClock.elapsedRealtime())
            }, remaining + 10L)
            return
        }
        takeAndProcess(force = true)
    }

    private fun maybeCaptureBatch(now: Long, force: Boolean) {
        if (!batch || processing || singleRequested) return
        val bitmap = latestBitmap ?: return
        // force 只绕过“画面未变化”，任何入口都不能绕过 1 秒最小间隔。
        if (!throttle.due(now)) {
            scheduleBatch(now)
            return
        }
        // 直接从 Bitmap 取像素只发生在候选帧；先缩小采样，避免每帧复制整块屏幕。
        val current = sampleFromBitmap(bitmap) ?: return
        if (!force && !SceneChange.isChanged(previousSample, current)) return
        previousSample = current
        takeAndProcess(force = false)
    }

    private fun sampleFromBitmap(bitmap: Bitmap): ByteArray? = runCatching {
        val sampleWidth = SceneChange.GRID
        val sampleHeight = SceneChange.GRID
        val scaled = Bitmap.createScaledBitmap(bitmap, sampleWidth, sampleHeight, true)
        val pixels = IntArray(sampleWidth * sampleHeight)
        scaled.getPixels(pixels, 0, sampleWidth, 0, 0, sampleWidth, sampleHeight)
        if (scaled !== bitmap) scaled.recycle()
        SceneChange.sampleLuma(pixels, sampleWidth, sampleHeight)
    }.getOrNull()

    private fun takeAndProcess(force: Boolean) {
        val bitmap = latestBitmap ?: return
        latestBitmap = null
        processing = true
        throttle.markCaptured(SystemClock.elapsedRealtime())
        if (force) singleRequested = false
        val mode = if (force) VideoCaptureMode.SINGLE else VideoCaptureMode.BATCH
        val capturedAt = System.currentTimeMillis()
        VideoResearchMonitor.update { it.copy(ocrFrames = it.ocrFrames + 1, lastMessage = "正在本机 OCR 与敏感检查…") }
        scope.launch {
            try {
                val result = processor.process(bitmap, capturedAt, sessionId, mode)
                currentCoroutineContext().ensureActive()
                handler.post {
                    if (stopped) return@post
                    processing = false
                    applyResult(result)
                    when {
                        singleRequested -> scheduleSingleIfNeeded(SystemClock.elapsedRealtime())
                        batch && latestBitmap != null -> scheduleBatch(SystemClock.elapsedRealtime())
                    }
                }
            } finally {
                if (!bitmap.isRecycled) bitmap.recycle()
            }
        }
    }

    private fun applyResult(result: VideoProcessResult) {
        VideoResearchMonitor.update { state ->
            when (result) {
                is VideoProcessResult.Saved -> state.copy(
                    savedCount = state.savedCount + 1,
                    lastSerial = result.receipt.serial,
                    lastMessage = "已生成视频要点存单 ${result.receipt.serial}；图片与文字仅存本机",
                )
                is VideoProcessResult.Duplicate -> state.copy(
                    duplicateCount = state.duplicateCount + 1,
                    lastMessage = "这张图已在存单 ${result.receipt.serial} 中，未重复保存",
                )
                VideoProcessResult.DuplicateText -> state.copy(
                    duplicateCount = state.duplicateCount + 1,
                    lastMessage = "OCR 文字与上一帧相同，未重复入库",
                )
                is VideoProcessResult.Blocked -> state.copy(
                    blockedCount = state.blockedCount + 1,
                    lastMessage = "检测到${result.reasons.joinToString("、")}，已阻断；未保存截图或 OCR 原文",
                )
                VideoProcessResult.Empty -> state.copy(
                    emptyCount = state.emptyCount + 1,
                    lastMessage = "本帧没有识别到可保存文字",
                )
                is VideoProcessResult.Failed -> state.copy(lastMessage = result.message)
            }
        }
    }

    private fun failStart(message: String) {
        VideoResearchMonitor.update {
            it.copy(phase = VideoPhase.ERROR, lastMessage = message)
        }
    }

    private fun failAndStop(message: String) {
        stopResearch()
        failStart(message)
        stopForeground(STOP_FOREGROUND_REMOVE)
        stopSelf()
    }

    private fun finishStop() {
        stopResearch()
        stopForeground(STOP_FOREGROUND_REMOVE)
        stopSelf()
    }

    private fun stopResearch() {
        if (stopped) return
        val wasActive = projection != null || virtualDisplay != null || processing
        stopped = true
        scope.coroutineContext[kotlinx.coroutines.Job]?.cancelChildren()
        processing = false
        VideoResearchOverlay.hide(this)
        handler.removeCallbacksAndMessages(null)
        runCatching { virtualDisplay?.release() }
        virtualDisplay = null
        runCatching { imageReader?.close() }
        imageReader = null
        projectionCallback?.let { callback -> runCatching { projection?.unregisterCallback(callback) } }
        projectionCallback = null
        runCatching { projection?.stop() }
        projection = null
        latestBitmap?.takeIf { !it.isRecycled }?.recycle()
        latestBitmap = null
        previousSample = null
        if (wasActive) {
            VideoResearchMonitor.update {
                it.copy(phase = VideoPhase.IDLE, lastMessage = "投屏已停止；已保存的要点存单仍保留在本机")
            }
        }
    }

    override fun onDestroy() {
        stopResearch()
        scope.cancel()
        if (::handlerThread.isInitialized) handlerThread.quitSafely()
        @Suppress("DEPRECATION")
        stopForeground(true)
        super.onDestroy()
    }

    companion object {
        private const val NOTIFICATION_ID = 3107
        private const val CHANNEL_ID = "video_research_capture"
        private const val MAX_EDGE = 1280

        const val ACTION_START = "app.marguerite.phone.video.START"
        const val ACTION_STOP = "app.marguerite.phone.video.STOP"
        const val ACTION_CAPTURE_SINGLE = "app.marguerite.phone.video.CAPTURE_SINGLE"
        const val ACTION_TOGGLE_BATCH = "app.marguerite.phone.video.TOGGLE_BATCH"
        const val EXTRA_RESULT_CODE = "result_code"
        const val EXTRA_RESULT_DATA = "result_data"
        const val EXTRA_BATCH = "batch"

        fun start(ctx: Context, resultCode: Int, data: Intent, batch: Boolean) {
            val intent = Intent(ctx, VideoResearchService::class.java)
                .setAction(ACTION_START)
                .putExtra(EXTRA_RESULT_CODE, resultCode)
                .putExtra(EXTRA_RESULT_DATA, data)
                .putExtra(EXTRA_BATCH, batch)
            ContextCompat.startForegroundService(ctx, intent)
        }

        fun sendAction(ctx: Context, action: String) {
            val intent = Intent(ctx, VideoResearchService::class.java).setAction(action)
            // 这些是已建立会话的控制动作；服务不存在时直接投递，不触发 FGS 启动超时。
            ctx.startService(intent)
        }

        fun stop(ctx: Context) {
            sendAction(ctx, ACTION_STOP)
        }
    }
}
