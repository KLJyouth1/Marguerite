package app.marguerite.phone.video

import android.content.Context
import android.os.Build
import app.marguerite.phone.data.ReceiptEntity
import app.marguerite.phone.data.ReceiptFiles
import app.marguerite.phone.data.ReceiptStores
import app.marguerite.phone.data.ReceiptStore
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.withContext

/** 投屏会话的真实阶段。只有 VirtualDisplay 创建成功后才进入 CAPTURING。 */
enum class VideoPhase { IDLE, STARTING, CAPTURING, STOPPING, ERROR }

data class VideoResearchStatus(
    val phase: VideoPhase = VideoPhase.IDLE,
    val batch: Boolean = false,
    val ocrFrames: Int = 0,
    val savedCount: Int = 0,
    val duplicateCount: Int = 0,
    val blockedCount: Int = 0,
    val emptyCount: Int = 0,
    val lastSerial: String = "",
    val lastMessage: String = "尚未开始投屏；授权后只在本机识别",
) {
    val capturing: Boolean get() = phase == VideoPhase.CAPTURING
}

object VideoResearchMonitor {
    private val _status = MutableStateFlow(VideoResearchStatus())
    val status: StateFlow<VideoResearchStatus> = _status.asStateFlow()

    fun update(transform: (VideoResearchStatus) -> VideoResearchStatus) {
        _status.update(transform)
    }

    fun reset(batch: Boolean) {
        _status.value = VideoResearchStatus(
            phase = VideoPhase.STARTING,
            batch = batch,
            lastMessage = "正在等待系统投屏服务启动…",
        )
    }
}

sealed interface VideoProcessResult {
    data class Saved(val receipt: ReceiptEntity, val lines: List<app.marguerite.phone.data.ReceiptLineEntity>) : VideoProcessResult
    data class Duplicate(val receipt: ReceiptEntity) : VideoProcessResult
    data object DuplicateText : VideoProcessResult
    data class Blocked(val reasons: List<String>) : VideoProcessResult
    data object Empty : VideoProcessResult
    data class Failed(val message: String) : VideoProcessResult
}

/**
 * 帧识别与存档共用同一条本机路径：先 OCR、再敏感阻断、最后才写图片附件和 Room。
 * 不调用网络 API；Attachment 只通过 A2 的私有目录与 FileProvider 保存。
 */
class VideoFrameProcessor(
    private val context: Context,
    private val deduplicator: OcrFrameDeduplicator? = null,
) {
    private val store: ReceiptStore = ReceiptStores.shared(context.applicationContext)

    suspend fun process(
        bitmap: android.graphics.Bitmap,
        capturedAt: Long,
        sessionId: String,
        mode: VideoCaptureMode,
        sourceUri: String? = null,
    ): VideoProcessResult = withContext(Dispatchers.IO) {
        try {
            if (sourceUri != null) {
                store.bySourceUri(sourceUri)?.let { return@withContext VideoProcessResult.Duplicate(it) }
            }
            val ocr = app.marguerite.phone.ocr.OfflineOcr.recognize(bitmap)
            val id = app.marguerite.phone.newId()
            val built = VideoReceipts.build(
                id = id,
                createdAt = capturedAt,
                sessionId = sessionId,
                mode = mode,
                device = deviceLabel(),
                rawText = ocr.text,
                ocrLines = ocr.lines,
                ocrConfidence = ocr.confidence,
                // 先留空：敏感检查通过后才生成并写入真实附件 URI。
                attachmentUri = "",
            )
            when (built) {
                is VideoReceipts.Result.Blocked -> VideoProcessResult.Blocked(built.reasons)
                VideoReceipts.Result.Empty -> VideoProcessResult.Empty
                is VideoReceipts.Result.Saved -> {
                    if (deduplicator?.isDuplicate(ocr.text) == true) {
                        VideoProcessResult.DuplicateText
                    } else {
                        val attachment = ReceiptFiles.saveScan(context, "video-$id.jpg", bitmap)
                        if (attachment == null) {
                            deduplicator?.forget(ocr.text)
                            return@withContext VideoProcessResult.Failed("私有附件写入失败，未保存无图存单；下一变化帧会重试")
                        }
                        val withAttachment = built.entity.copy(attachmentUri = attachment, sourceUri = sourceUri)
                        try {
                            val saved = store.save(withAttachment, built.lines)
                            if (saved.id != id) {
                                ReceiptFiles.deleteArtifacts(context, attachment)
                                VideoProcessResult.Duplicate(saved)
                            } else {
                                VideoProcessResult.Saved(saved, built.lines)
                            }
                        } catch (error: Exception) {
                            ReceiptFiles.deleteArtifacts(context, attachment)
                            deduplicator?.forget(ocr.text)
                            VideoProcessResult.Failed("存单写入失败：${error.message ?: error.javaClass.simpleName}；下一变化帧会重试")
                        }
                    }
                }
            }
        } catch (error: CancellationException) {
            throw error
        } catch (error: Exception) {
            VideoProcessResult.Failed("本机 OCR 失败：${error.message ?: error.javaClass.simpleName}")
        }
    }

    private fun deviceLabel(): String =
        "${Build.MANUFACTURER} ${Build.MODEL} · Android ${Build.VERSION.RELEASE}"
}
