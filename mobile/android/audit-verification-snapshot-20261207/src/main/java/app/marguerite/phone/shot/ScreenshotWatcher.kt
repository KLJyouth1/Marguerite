package app.marguerite.phone.shot

import android.app.Activity
import android.content.ContentUris
import android.content.Context
import android.database.ContentObserver
import android.net.Uri
import android.os.Handler
import android.os.Looper
import android.os.Build
import android.provider.MediaStore
import androidx.annotation.RequiresApi
import app.marguerite.phone.Life
import java.util.concurrent.Executor

/** 一张截图：本机 MediaStore 的 content URI + 入库时间 + 文件名。 */
data class Shot(val uri: String, val addedMs: Long, val name: String)

/**
 * 截图动作识别（A2）。
 *
 * 两条通道，都是只读：
 * 1. [observe] 在 MediaStore 图片表上挂 ContentObserver —— 任何版本都能用，看到变化再回查新截图；
 * 2. [registerCapture] 用 Android 14 的 `ScreenCaptureCallback` 直接收「用户刚截了屏」的事件，
 *    不用任何权限，也不申请 MediaProjection（那要用户每次同意）。
 *
 * 两条通道都只产出本机 URI，交给上层做本地 OCR 与落库；这里不发一个字节到网络。
 */
object ScreenshotWatcher {
    const val BUCKET = "Screenshots"

    /** Android 14+ 的「仅选中照片」也允许查询用户选中的截图；不能只看完整媒体权限。 */
    fun hasImageAccess(ctx: Context): Boolean = Life.granted(ctx, Life.imagePermission) ||
        (Build.VERSION.SDK_INT >= 34 && Life.granted(ctx, android.Manifest.permission.READ_MEDIA_VISUAL_USER_SELECTED))

    /** 读最近加入的截图（常见 Screenshots/截屏目录）。没有可读照片权限就返回空表，不谎报。 */
    fun recent(ctx: Context, sinceMs: Long, limit: Int = 8): List<Shot> {
        if (!hasImageAccess(ctx)) return emptyList()
        val out = ArrayList<Shot>()
        val projection = arrayOf(
            MediaStore.Images.Media._ID,
            MediaStore.Images.Media.DATE_ADDED,
            MediaStore.Images.Media.DISPLAY_NAME,
        )
        // IS_PENDING=0：媒体库还在写入的截图先不读，否则半张图解码失败且时间戳被推过。
        // 该列 API 29 才有；minSdk 26–28 的媒体库没有 pending 状态，不能引用不存在的列。
        val pendingClause = if (Build.VERSION.SDK_INT >= 29) "AND ${MediaStore.Images.Media.IS_PENDING} = 0" else ""
        val selection = "(${MediaStore.Images.Media.BUCKET_DISPLAY_NAME} = ? " +
            "OR ${MediaStore.Images.Media.BUCKET_DISPLAY_NAME} LIKE '%Screenshot%' " +
            "OR ${MediaStore.Images.Media.BUCKET_DISPLAY_NAME} LIKE '%截屏%' " +
            "OR ${MediaStore.Images.Media.BUCKET_DISPLAY_NAME} LIKE '%截图%') " +
            "AND ${MediaStore.Images.Media.DATE_ADDED} >= ? $pendingClause"
        val args = arrayOf(BUCKET, (sinceMs / 1000L).toString())
        ctx.contentResolver.query(
            MediaStore.Images.Media.EXTERNAL_CONTENT_URI,
            projection,
            selection,
            args,
            "${MediaStore.Images.Media.DATE_ADDED} DESC",
        )?.use { cursor ->
            val idIndex = cursor.getColumnIndexOrThrow(MediaStore.Images.Media._ID)
            val dateIndex = cursor.getColumnIndexOrThrow(MediaStore.Images.Media.DATE_ADDED)
            val nameIndex = cursor.getColumnIndexOrThrow(MediaStore.Images.Media.DISPLAY_NAME)
            while (cursor.moveToNext() && out.size < limit) {
                val uri = ContentUris.withAppendedId(MediaStore.Images.Media.EXTERNAL_CONTENT_URI, cursor.getLong(idIndex))
                out += Shot(uri.toString(), cursor.getLong(dateIndex) * 1000L, cursor.getString(nameIndex) ?: "")
            }
        }
        return out
    }

    /** 挂上图片表变化监听；返回的 observer 由 [stop] 注销。 */
    fun observe(ctx: Context, onChange: () -> Unit): ContentObserver {
        val observer = object : ContentObserver(Handler(Looper.getMainLooper())) {
            override fun onChange(selfChange: Boolean) { onChange() }
        }
        ctx.contentResolver.registerContentObserver(MediaStore.Images.Media.EXTERNAL_CONTENT_URI, true, observer)
        return observer
    }

    fun stop(ctx: Context, observer: ContentObserver) {
        runCatching { ctx.contentResolver.unregisterContentObserver(observer) }
    }

    /** Android 14+：直接订阅「截屏发生了」的系统回调（Activity 上的 API，不需任何权限）。返回 null 表示不支持。 */
    @RequiresApi(34)
    fun registerCapture(activity: Activity, executor: Executor, onCapture: () -> Unit): Activity.ScreenCaptureCallback? {
        val callback = Activity.ScreenCaptureCallback { onCapture() }
        activity.registerScreenCaptureCallback(executor, callback)
        return callback
    }

    @RequiresApi(34)
    fun unregisterCapture(activity: Activity, callback: Activity.ScreenCaptureCallback) {
        runCatching { activity.unregisterScreenCaptureCallback(callback) }
    }
}
