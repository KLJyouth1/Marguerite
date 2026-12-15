package app.marguerite.phone.video

import android.content.Context
import android.content.Intent
import android.graphics.PixelFormat
import android.graphics.drawable.GradientDrawable
import android.os.Build
import android.provider.Settings
import android.view.Gravity
import android.view.MotionEvent
import android.view.View
import android.view.WindowManager
import android.widget.LinearLayout
import android.widget.TextView
import androidx.core.content.ContextCompat
import kotlin.math.abs

/**
 * 视频调研悬浮球。只有系统真实允许 SYSTEM_ALERT_WINDOW 且投屏服务已建立时才添加视图。
 * 两个主动作分别是「识别当前这一屏」与「批量模式」；另有停止和拖动，不替用户滑动屏幕。
 */
object VideoResearchOverlay {
    @Volatile private var root: View? = null

    fun canDraw(ctx: Context): Boolean = runCatching { Settings.canDrawOverlays(ctx) }.getOrDefault(false)

    fun settingsIntent(ctx: Context): Intent = Intent(
        Settings.ACTION_MANAGE_OVERLAY_PERMISSION,
        android.net.Uri.parse("package:${ctx.packageName}"),
    ).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)

    fun show(service: VideoResearchService) {
        if (!canDraw(service)) {
            VideoResearchMonitor.update { it.copy(lastMessage = "未获得悬浮窗权限，悬浮球未显示；可在 App 内使用识别按钮") }
            return
        }
        if (root != null) return
        val manager = service.getSystemService(WindowManager::class.java) ?: return
        val density = service.resources.displayMetrics.density
        val padding = (10 * density).toInt()
        val smallPadding = (7 * density).toInt()

        val container = LinearLayout(service).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setPadding(padding, smallPadding, padding, smallPadding)
            background = GradientDrawable().apply {
                cornerRadius = 18f * density
                setColor(ContextCompat.getColor(service, app.marguerite.phone.R.color.brand_ink))
                alpha = 238
            }
        }
        val handle = text(service, "移动", smallPadding).apply {
            alpha = 0.72f
            contentDescription = "拖动悬浮球"
        }
        val single = text(service, "识别当前这一屏", padding)
        val batch = text(service, "批量模式", padding)
        val stop = text(service, "停止", padding)
        single.setOnClickListener { service.onFloatingAction(VideoResearchService.ACTION_CAPTURE_SINGLE) }
        batch.setOnClickListener { service.onFloatingAction(VideoResearchService.ACTION_TOGGLE_BATCH) }
        stop.setOnClickListener { service.onFloatingAction(VideoResearchService.ACTION_STOP) }
        container.addView(handle)
        container.addView(single)
        container.addView(batch)
        container.addView(stop)

        val type = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            WindowManager.LayoutParams.TYPE_APPLICATION_OVERLAY
        } else {
            @Suppress("DEPRECATION")
            WindowManager.LayoutParams.TYPE_PHONE
        }
        val params = WindowManager.LayoutParams(
            WindowManager.LayoutParams.WRAP_CONTENT,
            WindowManager.LayoutParams.WRAP_CONTENT,
            type,
            WindowManager.LayoutParams.FLAG_NOT_FOCUSABLE or
                WindowManager.LayoutParams.FLAG_NOT_TOUCH_MODAL,
            PixelFormat.TRANSLUCENT,
        ).apply {
            gravity = Gravity.TOP or Gravity.START
            x = (12 * density).toInt()
            y = (96 * density).toInt()
        }
        attachDrag(handle, container, manager, params)
        try {
            manager.addView(container, params)
            root = container
        } catch (error: Exception) {
            VideoResearchMonitor.update {
                it.copy(lastMessage = "悬浮球添加失败：${error.message ?: error.javaClass.simpleName}；App 内按钮仍可使用")
            }
        }
    }

    private fun text(context: Context, value: String, horizontalPadding: Int): TextView =
        TextView(context).apply {
            text = value
            textSize = 12f
            setTextColor(ContextCompat.getColor(context, android.R.color.white))
            setPadding(horizontalPadding, 0, horizontalPadding, 0)
            isClickable = true
            isFocusable = true
        }

    private fun attachDrag(
        handle: View,
        container: View,
        manager: WindowManager,
        params: WindowManager.LayoutParams,
    ) {
        var initialX = 0
        var initialY = 0
        var touchX = 0f
        var touchY = 0f
        handle.setOnTouchListener { view, event ->
            when (event.actionMasked) {
                MotionEvent.ACTION_DOWN -> {
                    initialX = params.x
                    initialY = params.y
                    touchX = event.rawX
                    touchY = event.rawY
                    true
                }
                MotionEvent.ACTION_MOVE -> {
                    val dx = event.rawX - touchX
                    val dy = event.rawY - touchY
                    if (abs(dx) > 2 || abs(dy) > 2) {
                        params.x = initialX + dx.toInt()
                        params.y = initialY + dy.toInt()
                        runCatching { manager.updateViewLayout(container, params) }
                    }
                    true
                }
                else -> false
            }
        }
    }

    fun hide(context: Context) {
        val view = root ?: return
        root = null
        val manager = context.getSystemService(WindowManager::class.java) ?: return
        runCatching { manager.removeView(view) }
    }
}
