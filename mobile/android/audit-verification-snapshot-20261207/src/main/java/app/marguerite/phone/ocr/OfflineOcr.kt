package app.marguerite.phone.ocr

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.net.Uri
import com.google.mlkit.vision.common.InputImage
import com.google.mlkit.vision.text.Text
import com.google.mlkit.vision.text.TextRecognition
import com.google.mlkit.vision.text.chinese.ChineseTextRecognizerOptions
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlin.coroutines.resume
import kotlin.coroutines.resumeWithException

/** 一次本地 OCR 的结果。confidence 是模型上报的行置信度均值；模型没上报就是 -1，不写 0。 */
data class OcrText(val text: String, val lines: List<String>, val confidence: Float)

/**
 * 离线 OCR（A2）。
 *
 * 用的是 ML Kit 的 **bundled** 文本识别：中文 + 拉丁模型随 APK 一起下发
 * （`assets/mlkit-google-ocr-models/…/Hani_ctc` 与 `Latn_ctc`），识别时不需要联网、
 * 也不需要 Google Play 服务在线拉模型。图片字节只在本进程里解码成 Bitmap，不写网络。
 */
object OfflineOcr {

    /** 模型与识别器首次用到才建（lazy），常驻内存但不抢启动时间；不开 largeHeap。 */
    private val recognizer by lazy {
        TextRecognition.getClient(ChineseTextRecognizerOptions.Builder().build())
    }

    /** 解码并按长边限幅：整张 4000×3000 的截图直接进模型会吃掉几十兆堆，容易 OOM。 */
    fun decodeScaled(ctx: Context, uri: Uri, maxEdge: Int = 1600): Bitmap? {
        val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        ctx.contentResolver.openInputStream(uri)?.use { BitmapFactory.decodeStream(it, null, bounds) } ?: return null
        if (bounds.outWidth <= 0 || bounds.outHeight <= 0) return null
        var sample = 1
        while (bounds.outWidth / sample > maxEdge || bounds.outHeight / sample > maxEdge) sample *= 2
        val options = BitmapFactory.Options().apply { inSampleSize = sample }
        return ctx.contentResolver.openInputStream(uri)?.use { BitmapFactory.decodeStream(it, null, options) }
    }

    suspend fun recognize(ctx: Context, uri: Uri): OcrText {
        val bitmap = decodeScaled(ctx, uri) ?: throw IllegalArgumentException("读不到这张图：$uri")
        return recognize(bitmap)
    }

    suspend fun recognize(bitmap: Bitmap): OcrText = suspendCancellableCoroutine { continuation ->
        recognizer.process(InputImage.fromBitmap(bitmap, 0))
            .addOnSuccessListener { text -> if (continuation.isActive) continuation.resume(text.toOcrText()) }
            .addOnFailureListener { error -> if (continuation.isActive) continuation.resumeWithException(error) }
    }

    private fun Text.toOcrText(): OcrText {
        val lines = textBlocks.flatMap { it.lines }
        val texts = lines.map { it.text.trim() }.filter { it.isNotEmpty() }
        // 只认模型真报出来的置信度：NaN、0 或越界都算「没上报」。
        val reported = lines.map { it.confidence }.filter { !it.isNaN() && it > 0f && it <= 1f }
        val mean = if (reported.isEmpty()) -1f else reported.average().toFloat()
        return OcrText(text, texts, mean)
    }
}
