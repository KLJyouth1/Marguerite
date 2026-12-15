package app.marguerite.phone.ui

import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.graphics.Bitmap
import android.hardware.camera2.CameraManager
import android.net.Uri
import android.os.Build
import android.provider.OpenableColumns
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.text.style.TextOverflow
import app.marguerite.phone.data.ReceiptBuilder
import app.marguerite.phone.data.ReceiptFiles
import app.marguerite.phone.data.ReceiptStore
import app.marguerite.phone.data.ReceiptStores
import app.marguerite.phone.newId
import app.marguerite.phone.now
import app.marguerite.phone.ocr.OcrText
import app.marguerite.phone.ocr.OfflineOcr
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/**
 * 会话输入区的附件：相册图片 / 系统相机拍照 / 任意文件。
 *
 * 边界（与隐私说明同源，不许各写一套）：
 *  - 附件本体（图片与文件字节）只以本机 `content://` URI 存在，**不进入任何网络请求体**；
 *  - 随消息发出去的只有一行附件说明（数量与类型），不含 URI、文件名与字节；
 *  - 票据图片可以一键送进既有 A2 链路（本机 OCR → 存单），存单只写本机 SQLite。
 */
enum class ChatAttachmentSource { GALLERY, CAMERA, FILE }

data class ChatAttachment(
    val uri: String,
    val name: String,
    val mime: String,
    val source: ChatAttachmentSource,
) {
    val isImage: Boolean get() = mime.startsWith("image/")
    val kindLabel: String get() = if (isImage) "图片" else "文件"
    val sourceLabel: String get() = when (source) {
        ChatAttachmentSource.GALLERY -> "相册"
        ChatAttachmentSource.CAMERA -> "拍照"
        ChatAttachmentSource.FILE -> "文件"
    }
}

/** 附件清单的纯规则：增删、去重、上限，以及「随消息发出去的那一行说明」。 */
object ChatAttachmentPolicy {
    const val MAX = 4

    fun add(list: List<ChatAttachment>, next: ChatAttachment): List<ChatAttachment> =
        if (list.size >= MAX || list.any { it.uri == next.uri }) list else list + next

    fun remove(list: List<ChatAttachment>, uri: String): List<ChatAttachment> =
        list.filterNot { it.uri == uri }

    /**
     * 随消息发出去的说明文字。刻意只写数量与类型：URI、文件名与字节都不得出现在这里，
     * 否则「附件本体不上传」这条事实就不成立了。
     */
    fun outgoingNote(list: List<ChatAttachment>): String {
        if (list.isEmpty()) return ""
        val images = list.count { it.isImage }
        val files = list.size - images
        val parts = buildList {
            if (images > 0) add("$images 张图片")
            if (files > 0) add("$files 个文件")
        }
        return "【附件】本轮附 ${parts.joinToString("、")}；附件本体只留在这台手机，没有随消息上传。"
    }

    fun compose(text: String, list: List<ChatAttachment>): String {
        val note = outgoingNote(list)
        val base = text.trim()
        return when {
            note.isEmpty() -> base
            base.isEmpty() -> note
            else -> base + "\n" + note
        }
    }
}

/** 读一个附件的名字与类型（IO），以及拍照要用的 FileProvider 授权动作。 */
object ChatAttachments {
    /**
     * 拍照入口的预检：系统声明有相机（FEATURE_CAMERA_ANY）、真的有能接 IMAGE_CAPTURE 的 Activity，
     * **并且** CameraManager 至少报出一个实际相机设备。
     *
     * 三项都要现问现答、任一不成立就不发 Intent：实测（AVD，`hw.camera.back/front=none`）上
     * `pm list features` 仍声明 camera、`query-activities` 仍返回 com.android.camera2，
     * 但 `dumpsys media.camera` 的相机设备数是 **0** —— 只看前两项会把 Intent 发给一个没有相机可用的
     * 系统相机，它起手就崩（ArrayIndexOutOfBoundsException: length=0; index=0）并连带把本应用踢回桌面，
     * 而应用自身既没崩也没给出任何失败提示。
     *
     * [cameraDevices] 是可注入接缝：默认读真实的 `CameraManager.getCameraIdList()`，单测可脚本化。
     */
    fun cameraAvailable(
        context: Context,
        cameraDevices: (Context) -> Int = { ctx -> cameraDeviceCount(ctx) },
    ): Boolean {
        val pm = context.packageManager
        if (!pm.hasSystemFeature(PackageManager.FEATURE_CAMERA_ANY)) return false
        if (pm.resolveActivity(Intent(android.provider.MediaStore.ACTION_IMAGE_CAPTURE), 0) == null) return false
        return cameraDevices(context) > 0
    }

    /** 实际相机设备数；读不到（服务缺失 / CameraAccessException）一律按 0 处理，绝不冒充有相机。 */
    private fun cameraDeviceCount(context: Context): Int {
        val manager = context.getSystemService(CameraManager::class.java) ?: return 0
        return runCatching { manager.cameraIdList.size }.getOrDefault(0)
    }

    /** 拍照没成时的三种如实反馈（成功路径不产生任何文案，也绝不伪造附件）。 */
    const val NO_CAMERA_NOTE = "本机没有可用的相机；请改用相册图片或选文件"
    const val CAPTURE_CANCELED_NOTE = "没有拍成：相机已取消，没有加入附件；可以改用相册图片或选文件"
    const val CAPTURE_LAUNCH_FAILED_NOTE = "打不开系统相机，没有加入附件；请改用相册图片或选文件"

    suspend fun read(context: Context, uri: Uri, source: ChatAttachmentSource): ChatAttachment? =
        withContext(Dispatchers.IO) {
            val raw = uri.toString()
            if (raw.isBlank()) return@withContext null
            val resolver = context.contentResolver
            val mime = runCatching { resolver.getType(uri) }.getOrNull().orEmpty()
            val name = runCatching {
                resolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { cursor ->
                    if (cursor.moveToFirst() && !cursor.isNull(0)) cursor.getString(0) else null
                }
            }.getOrNull() ?: uri.lastPathSegment ?: "附件"
            ChatAttachment(raw, name, mime, source)
        }

    /** 拍照前把输出 URI 授权给本机每一个能接 IMAGE_CAPTURE 的应用（与存单页同一条做法）。 */
    fun grantCapture(context: Context, uri: Uri) {
        val cameras = context.packageManager.queryIntentActivities(
            Intent(android.provider.MediaStore.ACTION_IMAGE_CAPTURE), 0,
        )
        cameras.forEach { info ->
            runCatching {
                context.grantUriPermission(
                    info.activityInfo.packageName,
                    uri,
                    Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION,
                )
            }
        }
    }

    fun releaseCapture(context: Context, uri: Uri) {
        runCatching {
            context.revokeUriPermission(
                uri,
                Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION,
            )
        }
    }
}

/**
 * 票据图片 → 既有 OCR / 存单链路。
 *
 * 只复用 A2 的公开 API（OfflineOcr / ReceiptFiles / ReceiptBuilder / ReceiptStore），
 * 不改存单库本身；读不到图、附件复制失败都如实返回，不保存无附件的存单。
 */
object ChatReceiptImport {
    const val SOURCE_APP = "会话附件"

    sealed interface Result {
        data class Saved(val serial: String, val title: String) : Result
        data class Duplicate(val serial: String) : Result
        data object ReadFailed : Result
        data object AttachmentFailed : Result
        data class Failed(val message: String) : Result
    }

    suspend fun import(
        context: Context,
        uri: Uri,
        sourceUri: String = uri.toString(),
        store: ReceiptStore = ReceiptStores.shared(context.applicationContext),
        decode: (Context, Uri) -> Bitmap? = { ctx, target -> OfflineOcr.decodeScaled(ctx, target) },
        recognize: suspend (Bitmap) -> OcrText = { OfflineOcr.recognize(it) },
        attach: (Context, Uri, String) -> String? = { ctx, source, id -> ReceiptFiles.copyOriginal(ctx, source, id) },
    ): Result = withContext(Dispatchers.IO) {
        val existing = store.bySourceUri(sourceUri)
        if (existing != null) return@withContext Result.Duplicate(existing.serial)
        try {
            val bitmap = decode(context, uri) ?: return@withContext Result.ReadFailed
            val ocr = recognize(bitmap)
            val id = newId()
            val attachment = attach(context, uri, id)
                ?: return@withContext Result.AttachmentFailed
            val built = ReceiptBuilder.build(
                id = id,
                createdAt = now(),
                sourceApp = SOURCE_APP,
                device = "${Build.MANUFACTURER} ${Build.MODEL} · Android ${Build.VERSION.RELEASE}",
                rawText = ocr.text,
                ocrLines = ocr.lines,
                ocrConfidence = ocr.confidence,
                attachmentUri = attachment,
                sourceUri = sourceUri,
                tags = listOf("截图", SOURCE_APP),
                operator = "本机用户",
            )
            val saved = store.save(built.first, built.second)
            if (saved.id != id) {
                ReceiptFiles.deleteArtifacts(context, attachment)
                Result.Duplicate(saved.serial)
            } else {
                Result.Saved(saved.serial, saved.title)
            }
        } catch (error: CancellationException) {
            throw error
        } catch (error: Exception) {
            Result.Failed(error.message ?: error.javaClass.simpleName)
        }
    }
}

/** 发送前的附件条：每个附件可见、可移除；图片可一键进存单。 */
@Composable
internal fun ChatAttachmentStrip(
    attachments: List<ChatAttachment>,
    busyUri: String?,
    note: String,
    onRemove: (String) -> Unit,
    onScan: (ChatAttachment) -> Unit,
    modifier: Modifier = Modifier,
) {
    val mq = LocalMq.current
    Column(modifier, verticalArrangement = Arrangement.spacedBy(SpaceXs)) {
        attachments.forEach { item ->
            Row(
                Modifier.fillMaxWidth().clip(RoundedCornerShape(CornerChip)).background(mq.surfaceAlt)
                    .padding(horizontal = SpaceSm, vertical = SpaceXs),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(
                    "${item.kindLabel} · ${item.sourceLabel}",
                    style = MaterialTheme.typography.labelSmall, color = mq.textFaint,
                )
                Spacer(Modifier.width(SpaceXs))
                Text(
                    item.name,
                    style = MaterialTheme.typography.bodySmall, color = mq.text,
                    maxLines = 1, overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f),
                )
                if (item.isImage) {
                    Text(
                        if (busyUri == item.uri) "识别中…" else "识别成存单",
                        style = MaterialTheme.typography.labelSmall, color = mq.accent,
                        modifier = Modifier.clickableNoRipple { if (busyUri == null) onScan(item) }
                            .padding(horizontal = SpaceXs, vertical = SpaceSm),
                    )
                }
                Text(
                    "移除",
                    style = MaterialTheme.typography.labelSmall, color = Red,
                    modifier = Modifier.clickableNoRipple { onRemove(item.uri) }
                        .padding(horizontal = SpaceXs, vertical = SpaceSm),
                )
            }
        }
        if (note.isNotBlank()) {
            Text(note, style = MaterialTheme.typography.labelSmall, color = mq.textSoft)
        }
    }
}
