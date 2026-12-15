package app.marguerite.phone

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.runInterruptible
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import java.io.BufferedInputStream
import java.io.ByteArrayOutputStream
import java.io.Closeable
import java.io.IOException
import java.io.InputStream
import java.net.HttpURLConnection
import java.net.URL

/**
 * 自定义 OpenAI 兼容端点的 SSE 增量通道，以及「回复到底是怎么到屏幕上的」如实口径。
 *
 * 纪律：
 * - 只有真的逐片收到正文才算增量送达；端点不支持时回退到整段返回，界面必须照实写「整段返回后回放」；
 * - 中断时已收到的正文一律保留，不补写、不伪装成完整回复；
 * - 传输层只用 JDK/Android 自带的 [HttpURLConnection]，不引入任何新依赖。
 */

/** 一个已派发的 SSE 事件；多行 `data:` 已按线格式用换行拼好。 */
data class SseEvent(val data: String, val event: String = "")

/** 帧不合规（单行或单事件超过上限）；调用方据此决定回退还是按中断保留已输出内容。 */
class SseProtocolException(message: String) : Exception(message)

/**
 * 增量 SSE 帧读取器：按字节拼行、按空行派发事件。
 *
 * 关键点：行在**字节**层拼完之后才按 UTF-8 解码，所以一个多字节字符或一行 JSON 被 TCP 切在中间
 * 也不会被解码成乱码；注释行与未知字段行按线格式忽略（畸形行跳过），超长帧判错。
 */
class SseFrameReader(source: InputStream, private val maxEventChars: Int = MAX_EVENT_CHARS) : Closeable {
    private val input = BufferedInputStream(source)
    private val line = ByteArrayOutputStream(256)
    private val data = StringBuilder()
    private var dataLines = 0
    private var eventName = ""
    private var firstLine = true

    /** 下一个事件；流结束且没有待派发事件时返回 null。 */
    fun next(): SseEvent? {
        while (true) {
            val raw = readLine() ?: return if (data.isNotEmpty()) dispatch() else null
            if (raw.isEmpty()) {
                if (data.isNotEmpty()) return dispatch()
                eventName = ""
                dataLines = 0
                data.setLength(0)
                continue
            }
            if (raw.startsWith(":")) continue
            val colon = raw.indexOf(':')
            val field = if (colon < 0) raw else raw.substring(0, colon)
            var value = if (colon < 0) "" else raw.substring(colon + 1)
            if (value.startsWith(" ")) value = value.substring(1)
            when (field) {
                "data" -> {
                    if (dataLines > 0) data.append('\n')
                    dataLines++
                    data.append(value)
                    if (data.length > maxEventChars) {
                        throw SseProtocolException("单个事件超过 $maxEventChars 字符上限")
                    }
                }
                "event" -> eventName = value
                else -> Unit
            }
        }
    }

    private fun dispatch(): SseEvent {
        val event = SseEvent(data.toString(), eventName)
        data.setLength(0)
        dataLines = 0
        eventName = ""
        return event
    }

    private fun readLine(): String? {
        line.reset()
        var b = input.read()
        if (b < 0) return null
        while (b >= 0 && b != '\n'.code) {
            if (line.size() >= maxEventChars) throw SseProtocolException("单行超过 $maxEventChars 字节上限")
            line.write(b)
            b = input.read()
        }
        var bytes = line.toByteArray()
        if (bytes.isNotEmpty() && bytes[bytes.size - 1] == '\r'.code.toByte()) {
            bytes = bytes.copyOf(bytes.size - 1)
        }
        var text = String(bytes, Charsets.UTF_8)
        if (firstLine) {
            firstLine = false
            if (text.startsWith("\uFEFF")) text = text.substring(1)
        }
        return text
    }

    override fun close() {
        runCatching { input.close() }
    }

    companion object {
        const val MAX_EVENT_CHARS = 1 shl 20
    }
}

/** 一个 `data:` 分片里真正携带的东西。 */
data class StreamChunk(val text: String, val requestId: String, val model: String, val finished: Boolean)

/**
 * 解析一个 OpenAI 兼容的增量分片；不是合法 JSON 对象时返回 null
 * （调用方计数并跳过，绝不把畸形分片当成正文）。
 */
fun openAiStreamChunk(payload: String): StreamChunk? {
    val json = try {
        JSONObject(payload)
    } catch (e: Exception) {
        return null
    }
    val choice = json.optJSONArray("choices")?.optJSONObject(0)
    val content = choice?.optJSONObject("delta")?.opt("content")
    val text = when (content) {
        is String -> content
        is JSONArray -> {
            val parts = ArrayList<String>()
            for (i in 0 until content.length()) {
                val part = content.optJSONObject(i)
                if (part?.optString("type") == "text") parts += part.optString("text")
            }
            parts.joinToString("")
        }
        else -> ""
    }
    val finished = choice != null && choice.has("finish_reason") && !choice.isNull("finish_reason")
    return StreamChunk(text, json.optString("id"), json.optString("model"), finished)
}

/** 已收到的增量正文（线程安全）：取消/超时也要能把它带出去。 */
class DeltaAccumulator {
    private val lock = Any()
    private val text = StringBuilder()

    fun append(delta: String): String = synchronized(lock) {
        text.append(delta)
        text.toString()
    }

    fun snapshot(): String = synchronized(lock) { text.toString() }

    val isEmpty: Boolean get() = synchronized(lock) { text.isEmpty() }
}

/** 打开增量流的结果。 */
sealed class StreamOpen {
    /** 2xx 且 Content-Type 是 text/event-stream；[body] 读完即由 [close] 释放连接。 */
    class Opened(
        val status: Int,
        val contentType: String,
        val body: InputStream,
        private val release: () -> Unit = {},
    ) : StreamOpen(), Closeable {
        override fun close() {
            runCatching { body.close() }
            runCatching { release() }
        }
    }

    /**
     * 端点没有给出可读的增量流（非 2xx / 非 event-stream）；带上有界响应体供回退判断。
     * [retryAfterSeconds] 是拒绝响应里真实存在的 `Retry-After` 秒数；头缺失或不是非负秒数时为 null，绝不编造。
     */
    data class Rejected(
        val status: Int,
        val contentType: String,
        val body: String,
        val retryAfterSeconds: Long? = null,
    ) : StreamOpen()

    data class Transport(val error: Http.TransportError) : StreamOpen()
}

typealias StreamTransport = suspend (
    url: String,
    bearer: String,
    body: JSONObject,
    timeoutMs: Int,
    headers: Map<String, String>,
) -> StreamOpen

/** 增量请求的真实传输层：不跟随重定向、不让自定义头覆盖受保护头（与 [Http.call] 同纪律）。 */
object SseHttp {
    const val MAX_REJECTED_BYTES = 256 * 1024

    val defaultTransport: StreamTransport = { url, bearer, body, timeoutMs, headers ->
        withContext(Dispatchers.IO) { open(url, bearer, body, timeoutMs, headers) }
    }

    fun open(
        url: String,
        bearer: String,
        body: JSONObject,
        timeoutMs: Int,
        headers: Map<String, String>,
    ): StreamOpen {
        var conn: HttpURLConnection? = null
        var handed = false
        return try {
            val connection = URL(url).openConnection() as HttpURLConnection
            conn = connection
            connection.instanceFollowRedirects = false
            connection.connectTimeout = timeoutMs
            connection.readTimeout = timeoutMs
            connection.useCaches = false
            connection.requestMethod = "POST"
            connection.setRequestProperty("Accept", "text/event-stream")
            if (bearer.isNotEmpty()) connection.setRequestProperty("Authorization", "Bearer $bearer")
            headers.forEach { (name, value) ->
                if (name.isNotBlank() && !Http.isProtectedHeader(name)) connection.setRequestProperty(name, value)
            }
            connection.doOutput = true
            connection.setRequestProperty("Content-Type", "application/json")
            connection.outputStream.use { it.write(body.toString().toByteArray(Charsets.UTF_8)) }
            val code = connection.responseCode
            val contentType = connection.getHeaderField("Content-Type").orEmpty()
            if (code in 200..299 && contentType.lowercase().contains("text/event-stream")) {
                handed = true
                StreamOpen.Opened(code, contentType, connection.inputStream) { connection.disconnect() }
            } else {
                val stream = if (code in 200..299) connection.inputStream else connection.errorStream
                StreamOpen.Rejected(
                    code,
                    contentType,
                    readBounded(stream, MAX_REJECTED_BYTES),
                    parseRetryAfterSeconds(connection.getHeaderField("Retry-After")),
                )
            }
        } catch (e: java.net.ConnectException) {
            StreamOpen.Transport(Http.TransportError.CONNECT_REFUSED)
        } catch (e: java.net.SocketTimeoutException) {
            StreamOpen.Transport(Http.TransportError.TIMEOUT)
        } catch (e: java.net.UnknownHostException) {
            StreamOpen.Transport(Http.TransportError.DNS)
        } catch (e: javax.net.ssl.SSLException) {
            StreamOpen.Transport(Http.TransportError.TLS)
        } catch (e: java.net.MalformedURLException) {
            StreamOpen.Transport(Http.TransportError.BAD_URL)
        } catch (e: Exception) {
            StreamOpen.Transport(Http.TransportError.NETWORK)
        } finally {
            if (!handed) conn?.disconnect()
        }
    }

    private fun readBounded(stream: InputStream?, limit: Int): String {
        if (stream == null) return ""
        return stream.use { s ->
            val buf = ByteArrayOutputStream()
            val tmp = ByteArray(4096)
            while (true) {
                val n = s.read(tmp)
                if (n < 0) break
                if (buf.size() + n > limit) {
                    val remaining = limit - buf.size()
                    if (remaining > 0) buf.write(tmp, 0, remaining)
                    break
                }
                buf.write(tmp, 0, n)
            }
            buf.toString("UTF-8")
        }
    }

    /** `Retry-After` → 非负秒数；与 [Http.call] 的非流式口径一致（只认秒数，头缺失 / HTTP-date 一律 null）。 */
    private fun parseRetryAfterSeconds(raw: String?): Long? = raw?.trim()?.toLongOrNull()?.takeIf { it >= 0 }
}

/** 有界响应体 → JSON 对象（不是对象就如实返回 null）。 */
internal fun streamJsonOrNull(raw: String): JSONObject? =
    if (raw.trim().startsWith("{")) try { JSONObject(raw) } catch (e: Exception) { null } else null

/** 一轮自定义模型调用的真实送达形态。 */
sealed class StreamTurn {
    /** 真·增量：分片逐个交给了调用方。 */
    data class Streamed(val text: String, val requestId: String, val model: String, val skippedFrames: Int) : StreamTurn()

    /** 端点没有给出增量返回：已改用整段返回，[reason] 是如实原因。 */
    data class Replayed(val completion: ChatCompletion, val reason: String) : StreamTurn()

    /** 增量流中断：已收到的正文必须保留。 */
    data class Interrupted(val text: String, val code: String, val reason: String, val retryable: Boolean) : StreamTurn()
}

/**
 * 增量中断 → 供应商面契约投影（原因取自流式通道的真实中断码）。
 *
 * 纪律：只读投影，**不改**任何流式 / 回退 / 保留正文的行为；已输出的正文仍由调用方原样带出去。
 */
fun StreamTurn.Interrupted.contractError(method: String): ContractError =
    ErrorContract.classifyProviderStreamInterrupted(code, method)

/**
 * 拒绝路径 → 供应商面契约投影（拒绝响应里真实存在的 `Retry-After` 只进 metadata 的冻结键
 * `retry_after_seconds`；头缺失或不是非负秒数时 metadata 保持为空，绝不编造数值）。
 *
 * 纪律：只读投影，**不改**任何流式 / 回退 / 保留正文的行为，不重试、不自动重发。
 */
fun StreamOpen.Rejected.contractError(method: String): ContractError =
    ErrorContract.classifyProviderHttp(status, null, method, retryAfterSeconds)

/**
 * 送达方式的如实口径。回放绝不能被标成增量；因此回放文案里**不出现「流式」二字**，
 * 只说「整段返回后回放」。
 */
object ReplyDelivery {
    const val LIVE_LABEL = "流式接收中"
    const val REPLAY_LABEL = "整段返回后回放"

    fun streamBubbleLabel(streamed: Boolean): String = if (streamed) LIVE_LABEL else REPLAY_LABEL

    fun replayNote(reason: String): String =
        "该端点未提供增量返回（$reason）；以下是整段返回后回放，不是实时输出"
}

/**
 * 增量中断的失败呈现：沿用既有四态 [chatFailureView]，但 accepted 语义来自本轮真实情况。
 * 这里不传 accepted 给 [chatFailureView]，是因为它的 accepted 尾注写死了「桌面已接受本轮」——
 * 自定义端点不是桌面，套用会变成假话；中断原因与是否可重试写在 [message] 里。
 */
fun streamInterruptedView(
    code: String,
    message: String,
    accepted: Boolean,
    lastSuccessAtMs: Long,
): ChatFailureView = chatFailureView(code, message, accepted = false, lastSuccessAtMs = lastSuccessAtMs)
    .copy(accepted = accepted)

/** 读取增量流的阻塞循环；取消优先于中断判定（超时/离开页面由调用方用 [DeltaAccumulator] 保留正文）。 */
internal suspend fun readStreamFrames(
    opened: StreamOpen.Opened,
    received: DeltaAccumulator,
    onDelta: (suspend (String) -> Unit)?,
    onMalformed: suspend (SseProtocolException) -> StreamTurn,
    onTransport: suspend (IOException) -> StreamTurn,
    fallback: suspend (String) -> StreamTurn,
): StreamTurn {
    var requestId = ""
    var modelId = ""
    var done = false
    var finished = false
    var skipped = 0
    try {
        opened.use {
            val reader = SseFrameReader(opened.body)
            while (true) {
                val event = runInterruptible { reader.next() } ?: break
                val payload = event.data.trim()
                if (payload.isEmpty()) continue
                if (payload == "[DONE]") {
                    done = true
                    break
                }
                val chunk = openAiStreamChunk(payload)
                if (chunk == null) {
                    skipped++
                    continue
                }
                if (chunk.requestId.isNotEmpty()) requestId = chunk.requestId
                if (chunk.model.isNotEmpty()) modelId = chunk.model
                if (chunk.finished) finished = true
                if (chunk.text.isNotEmpty()) {
                    // 先落进累加器再通知：没有回调时正文也必须留着（中断/回退都要用到）。
                    val cumulative = received.append(chunk.text)
                    onDelta?.invoke(cumulative)
                }
            }
        }
    } catch (e: SseProtocolException) {
        currentCoroutineContext().ensureActive()
        return onMalformed(e)
    } catch (e: IOException) {
        currentCoroutineContext().ensureActive()
        return onTransport(e)
    }
    val text = received.snapshot()
    if (done || finished) {
        if (text.isBlank()) throw ModelClientError.EmptyReply()
        return StreamTurn.Streamed(text, requestId, modelId, skipped)
    }
    // 既没有 [DONE] 也没有 finish_reason：连接提前结束，按中断保留已输出内容；一个字都没有就回退。
    if (text.isEmpty()) return fallback("增量流没有产出正文")
    return StreamTurn.Interrupted(text, "STREAM_TRUNCATED", "增量流没有收到结束标记就结束了", true)
}
