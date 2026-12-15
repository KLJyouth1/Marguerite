package app.marguerite.phone.video

import android.content.Context
import android.net.Uri
import app.marguerite.phone.data.ReceiptBuilder
import app.marguerite.phone.data.ReceiptFiles
import app.marguerite.phone.data.ReceiptStores
import app.marguerite.phone.newId
import app.marguerite.phone.now
import app.marguerite.phone.ocr.OfflineOcr
import kotlinx.coroutines.CancellationException

/**
 * MediaProjection 拒绝后的真实降级通道：只读复用 A2 的 OfflineOcr / ReceiptFiles /
 * ReceiptBuilder / ReceiptStores 公开 API，不修改 A2 文件。
 *
 * 这里沿用普通截图存单字段抽取；视频帧专用的结构化要点只用于投屏帧。
 * 原图复制或私有附件写入失败时不保存无附件存单，也不把失败报成成功。
 */
object VideoImageImport {
    sealed interface Result {
        data class Saved(val serial: String) : Result
        data class Duplicate(val serial: String) : Result
        data class Blocked(val reasons: List<String>) : Result
        data object ReadFailed : Result
        data object AttachmentFailed : Result
        data class Failed(val message: String) : Result
    }

    suspend fun import(ctx: Context, uri: Uri, sourceApp: String, sourceUri: String): Result =
        kotlinx.coroutines.withContext(kotlinx.coroutines.Dispatchers.IO) {
            val store = ReceiptStores.shared(ctx.applicationContext)
            val existing = store.bySourceUri(sourceUri)
            if (existing != null) return@withContext Result.Duplicate(existing.serial)

            try {
                val bitmap = OfflineOcr.decodeScaled(ctx, uri) ?: return@withContext Result.ReadFailed
                val ocr = OfflineOcr.recognize(bitmap)
                val blocked = SensitiveGuard.inspect(ocr.text)
                if (blocked.isNotEmpty()) return@withContext Result.Blocked(blocked)
                val id = newId()
                val attachment = ReceiptFiles.copyOriginal(ctx, uri, id)
                    ?: return@withContext Result.AttachmentFailed
                val built = ReceiptBuilder.build(
                    id = id,
                    createdAt = now(),
                    sourceApp = sourceApp,
                    device = "${android.os.Build.MANUFACTURER} ${android.os.Build.MODEL} · Android ${android.os.Build.VERSION.RELEASE}",
                    rawText = ocr.text,
                    ocrLines = ocr.lines,
                    ocrConfidence = ocr.confidence,
                    attachmentUri = attachment,
                    sourceUri = sourceUri,
                    tags = listOf(VideoReceipts.FALLBACK_TAG, "截图", sourceApp),
                    operator = "本机用户",
                )
                try {
                    val saved = store.save(built.first, built.second)
                    if (saved.id != id) {
                        ReceiptFiles.deleteArtifacts(ctx, attachment)
                        Result.Duplicate(saved.serial)
                    } else {
                        Result.Saved(saved.serial)
                    }
                } catch (error: Exception) {
                    ReceiptFiles.deleteArtifacts(ctx, attachment)
                    Result.Failed(error.message ?: error.javaClass.simpleName)
                }
            } catch (error: CancellationException) {
                throw error
            } catch (error: Exception) {
                Result.Failed("读取或 OCR 失败：${error.message ?: error.javaClass.simpleName}")
            }
        }
}
