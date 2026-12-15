package app.marguerite.phone

import android.content.SharedPreferences
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import java.net.URI
import java.security.MessageDigest
import java.util.UUID

/** Non-secret provider configuration. API keys live only in [EncryptedStore]. */
data class CustomModel(
    val id: String,
    val displayName: String,
    val baseUrl: String,
    val modelId: String,
    val enabled: Boolean = true,
    val headers: Map<String, String> = emptyMap(),
    val createdAtMs: Long = 0L,
    val updatedAtMs: Long = 0L,
    val lastTestAtMs: Long = 0L,
    val lastTestOk: Boolean? = null,
    val lastTestDetail: String = "",
    val ownerUserId: String = "",
) {
    fun secretName(): String = "custom_model_key.$ownerUserId.$id"
    fun headersSecretName(): String = "custom_model_headers.$ownerUserId.$id"

    fun toConfigJson(): JSONObject = JSONObject()
        .put("schema", CustomModelStore.SCHEMA)
        .put("id", id)
        .put("display_name", displayName)
        .put("base_url", baseUrl)
        .put("model_id", modelId)
        .put("enabled", enabled)
        // Header values can contain credentials; only names are non-secret config.
        .put("header_names", JSONArray(headers.keys.toList()))
        .put("created_at_ms", createdAtMs)
        .put("updated_at_ms", updatedAtMs)
        .put("last_test_at_ms", lastTestAtMs)
        .put("last_test_ok", lastTestOk ?: JSONObject.NULL)
        .put("last_test_detail", lastTestDetail)
        .put("owner_user_id", ownerUserId)

    companion object {
        fun fromJson(o: JSONObject): CustomModel? {
            val id = o.optString("id").trim()
            val base = o.optString("base_url").trim()
            val model = o.optString("model_id").trim()
            if (id.isEmpty() || base.isEmpty() || model.isEmpty()) return null
            val headers = LinkedHashMap<String, String>()
            // v1 interim builds may have plain values; store loading migrates them
            // into encrypted storage and removes the ordinary JSON field.
            o.optJSONObject("headers")?.let { headersJson ->
                val names = headersJson.names()
                if (names != null) {
                    for (i in 0 until names.length()) {
                        val name = names.optString(i)
                        val value = headersJson.optString(name)
                        if (name.isNotBlank() && value.isNotEmpty()) headers[name] = value
                    }
                }
            }
            o.optJSONArray("header_names")?.let { names ->
                for (i in 0 until names.length()) {
                    val name = names.optString(i)
                    if (name.isNotBlank()) headers.putIfAbsent(name, "")
                }
            }
            return CustomModel(
                id = id,
                displayName = o.optString("display_name").ifBlank { model },
                baseUrl = base,
                modelId = model,
                enabled = o.optBoolean("enabled", true),
                headers = headers,
                createdAtMs = o.optLong("created_at_ms", 0L),
                updatedAtMs = o.optLong("updated_at_ms", 0L),
                lastTestAtMs = o.optLong("last_test_at_ms", 0L),
                lastTestOk = if (o.isNull("last_test_ok") || !o.has("last_test_ok")) null else o.optBoolean("last_test_ok"),
                lastTestDetail = o.optString("last_test_detail", ""),
                ownerUserId = o.optString("owner_user_id", ""),
            )
        }
    }
}

data class CustomModelDraft(
    val id: String? = null,
    val displayName: String = "",
    val baseUrl: String = "",
    val modelId: String = "",
    val apiKey: String = "",
    val apiKeyConfigured: Boolean = false,
    val clearApiKey: Boolean = false,
    val enabled: Boolean = true,
    /** One per line: Name: value. Authorization/Host/etc are rejected. */
    val headersText: String = "",
)

sealed class ModelClientError(
    val code: String,
    val safeMessage: String,
    val httpStatus: Int = 0,
    val retryAfterSeconds: Long? = null,
) : Exception(safeMessage) {
    class InvalidUrl(message: String = "Base URL 无效；仅允许 HTTPS，或明确配置的本机回环 HTTP。") :
        ModelClientError("INVALID_URL", message)
    object Dns : ModelClientError("DNS", "DNS 解析失败：请检查域名、网络或代理设置。")
    object Tls : ModelClientError("TLS", "TLS 握手/证书校验失败：请检查证书、系统时间与代理；不要关闭校验。")
    object Timeout : ModelClientError("TIMEOUT", "连接或读取超时；本轮未取得完整回复，可重试。")
    object Network : ModelClientError("NETWORK", "无法连接模型端点；请检查网络、base URL 和端口。")
    object Redirect : ModelClientError("REDIRECT", "端点返回重定向；为避免凭据被转发，APP 不自动跟随，请填写最终 URL。")
    class Unauthorized(status: Int = 401) : ModelClientError("AUTH", if (status == 401) "API Key 无效或未授权（401）。" else "端点拒绝访问（403），请检查 Key 权限、模型权限与组织状态。", status)
    class NotFound(status: Int = 404, resource: String = "路径或模型") : ModelClientError("NOT_FOUND", "${resource}不存在（HTTP 404）；请核对 base URL 是否包含 /v1、模型 ID 和接口版本。", status)
    class RateLimited(retryAfter: Long?) : ModelClientError("RATE_LIMITED", "上游限流（429）${if (retryAfter != null) "，建议 ${retryAfter} 秒后重试" else ""}；本轮未生成回复。", 429, retryAfter)
    class BadRequest(status: Int, providerCode: String) : ModelClientError("BAD_REQUEST", "上游拒绝请求（HTTP $status${if (providerCode.isBlank()) "" else ", $providerCode"}）；请检查模型 ID、消息格式、上下文长度或账户状态。", status)
    class Server(status: Int, providerCode: String) : ModelClientError("SERVER", "模型服务暂时不可用（HTTP $status${if (providerCode.isBlank()) "" else ", $providerCode"}）；未生成可冒充成功的回复。", status)
    class Protocol(detail: String = "响应不是合法的 OpenAI Chat Completions JSON，或缺少 choices[0].message.content。") :
        ModelClientError("PROTOCOL", detail)
    class EmptyReply : ModelClientError("EMPTY_REPLY", "上游返回了成功状态，但回复内容为空；未写入伪造 assistant 消息。")
    class Cancelled : ModelClientError("CANCELLED", "本轮已取消；已接收内容按实际完整度保留，未把取消当成模型成功。")
    class Quota(providerCode: String) : ModelClientError("QUOTA", "上游余额/配额不足${if (providerCode.isBlank()) "" else "（$providerCode）"}；请在供应商侧处理。", 402)
    class Unknown(status: Int, providerCode: String) : ModelClientError("HTTP_$status", "模型调用失败（HTTP $status${if (providerCode.isBlank()) "" else ", $providerCode"}）。", status)
}

/**
 * 供应商错误 → 契约投影（**只做决策与观测**）。
 *
 * 纪律：不改任何既有抛出、`code`、文案或呈现 —— `ModelClientError.code` 仍是 UI 的既有口径；
 * 上游原文 / 供应商码 / 响应体永不进契约 metadata（[ErrorContract.providerMetadata] 只放冻结键）。
 * HTTP 状态在场时以状态为准（401/403 → 供应商凭据，与设备令牌失效不同码）；
 * 状态不在场时按传输类 code 归类；两者都不认识就「认不出来」，永不猜成可重试。
 */
fun ModelClientError.contractError(method: String): ContractError = when {
    code == "PROTOCOL" -> ErrorContract.classifyProviderShape(method)
    code == "EMPTY_REPLY" -> ErrorContract.classifyProviderEmptyReply(method)
    httpStatus > 0 -> ErrorContract.classifyProviderHttp(httpStatus, null, method, retryAfterSeconds)
    code == "TIMEOUT" -> ErrorContract.classifyProviderHttp(0, Http.TransportError.TIMEOUT, method)
    code == "DNS" -> ErrorContract.classifyProviderHttp(0, Http.TransportError.DNS, method)
    code == "TLS" -> ErrorContract.classifyProviderHttp(0, Http.TransportError.TLS, method)
    code == "INVALID_URL" -> ErrorContract.classifyProviderHttp(0, Http.TransportError.BAD_URL, method)
    code == "NETWORK" -> ErrorContract.classifyProviderHttp(0, Http.TransportError.NETWORK, method)
    code == "REDIRECT" -> ErrorContract.classifyProviderRequestRejected(method)
    else -> ErrorContract.classifyProviderUnclassified(method)
}

data class ModelTestResult(
    val ok: Boolean,
    val code: String,
    val message: String,
    val discoveredModelIds: List<String> = emptyList(),
    val httpStatus: Int = 0,
)

data class ChatModelMessage(val role: String, val content: String)

data class ChatCompletion(
    val text: String,
    val requestId: String = "",
    val model: String = "",
    val usage: JSONObject? = null,
)

typealias ModelHttpTransport = suspend (
    url: String,
    method: String,
    bearer: String,
    body: JSONObject?,
    timeoutMs: Int,
    headers: Map<String, String>,
) -> Http.Reply

/**
 * OpenAI-compatible endpoint rules. base URL may be either https://host/v1 or
 * a host root; root gets /v1 exactly like the desktop client. Loopback HTTP is
 * allowed only for 127.0.0.1/localhost/[::1], and requires explicit risk consent.
 */
object OpenAiCompatible {
    const val RISK_ACK = "I_UNDERSTAND_CUSTOM_ENDPOINT_RISK"

    fun normalizeBaseUrl(raw: String, riskAcknowledged: Boolean = false): String {
        val value = raw.trim().trimEnd('/')
        if (value.isEmpty()) throw ModelClientError.InvalidUrl("请填写 Base URL，例如 https://api.example.com/v1。")
        val uri = try {
            URI(value)
        } catch (e: Exception) {
            throw ModelClientError.InvalidUrl()
        }
        val scheme = uri.scheme?.lowercase()
        val host = uri.host?.lowercase() ?: throw ModelClientError.InvalidUrl()
        if (uri.userInfo != null || uri.query != null || uri.fragment != null) {
            throw ModelClientError.InvalidUrl("Base URL 不得包含用户信息、查询参数或片段。")
        }
        if (scheme == "http" && !isLoopback(host)) {
            throw ModelClientError.InvalidUrl("公网自定义端点必须使用 HTTPS；本机回环 HTTP 需明确确认风险。")
        }
        if (scheme == "http" && !riskAcknowledged) {
            throw ModelClientError.InvalidUrl("本机明文 HTTP 仅用于可信回环开发服务；请勾选风险确认后保存。")
        }
        if (scheme != "https" && scheme != "http") throw ModelClientError.InvalidUrl()
        if (uri.path?.contains("../") == true) throw ModelClientError.InvalidUrl()
        return value
    }

    fun isLoopback(host: String): Boolean =
        host == "127.0.0.1" || host == "localhost" || host == "::1" || host == "[::1]"

    fun chatUrl(baseUrl: String): String =
        if (baseUrl.endsWith("/v1")) "$baseUrl/chat/completions" else "$baseUrl/v1/chat/completions"

    fun modelsUrl(baseUrl: String): String =
        if (baseUrl.endsWith("/v1")) "$baseUrl/models" else "$baseUrl/v1/models"

    fun parseHeaders(raw: String): Map<String, String> {
        val out = LinkedHashMap<String, String>()
        raw.lineSequence().map { it.trim() }.filter { it.isNotEmpty() }.forEachIndexed { index, line ->
            val separator = line.indexOf(':')
            if (separator <= 0) throw ModelClientError.InvalidUrl("可选请求头第 ${index + 1} 行应为 Name: value。")
            val name = line.substring(0, separator).trim()
            val value = line.substring(separator + 1).trim()
            if (!name.matches(Regex("[!#$%&'*+.^_`|~0-9A-Za-z-]+")) || value.isEmpty()) {
                throw ModelClientError.InvalidUrl("可选请求头第 ${index + 1} 行名称或值无效。")
            }
            if (Http.isProtectedHeader(name)) {
                throw ModelClientError.InvalidUrl("请求头 $name 受保护；API Key 请填在专用密钥栏，不能覆盖 Authorization。")
            }
            if (out.size >= 20) throw ModelClientError.InvalidUrl("可选请求头最多 20 行。")
            out[name] = value.take(2048)
        }
        return out
    }

    fun headersToText(headers: Map<String, String>): String =
        headers.entries.joinToString("\n") { "${it.key}: ${it.value}" }

    fun providerCode(reply: Http.Reply): String {
        reply.json?.let { json ->
            json.optString("code").takeIf { it.isNotBlank() }?.let { return it.take(100) }
            json.optJSONObject("error")?.let { error ->
                error.optString("code").takeIf { it.isNotBlank() }?.let { return it.take(100) }
                error.optString("type").takeIf { it.isNotBlank() }?.let { return it.take(100) }
            }
        }
        return ""
    }

    fun classify(reply: Http.Reply, notFoundResource: String = "路径或模型"): ModelClientError {
        val code = providerCode(reply)
        if (reply.status in 300..399) return ModelClientError.Redirect
        return when {
            reply.status == 0 -> when (reply.transportError) {
                Http.TransportError.DNS -> ModelClientError.Dns
                Http.TransportError.TLS -> ModelClientError.Tls
                Http.TransportError.TIMEOUT -> ModelClientError.Timeout
                Http.TransportError.BAD_URL -> ModelClientError.InvalidUrl()
                else -> ModelClientError.Network
            }
            reply.status == 401 || reply.status == 403 -> ModelClientError.Unauthorized(reply.status)
            reply.status == 402 -> ModelClientError.Quota(code)
            reply.status == 404 -> ModelClientError.NotFound(reply.status, notFoundResource)
            reply.status == 429 -> ModelClientError.RateLimited(reply.retryAfterSeconds)
            reply.status in 400..499 -> ModelClientError.BadRequest(reply.status, code)
            reply.status >= 500 -> ModelClientError.Server(reply.status, code)
            else -> ModelClientError.Unknown(reply.status, code)
        }
    }

    fun parseModels(reply: Http.Reply): List<String> {
        if (reply.status !in 200..299) throw classify(reply, "模型列表路径")
        val json = reply.json ?: throw ModelClientError.Protocol("模型列表不是合法 JSON；无法确认可用模型。")
        val data = json.optJSONArray("data") ?: throw ModelClientError.Protocol("模型列表缺少 data 数组；不把它当成空列表或连接成功证明。")
        val ids = ArrayList<String>()
        for (i in 0 until data.length()) {
            val o = data.optJSONObject(i) ?: continue
            val id = o.optString("id").trim()
            if (id.isNotEmpty()) ids.add(id)
        }
        if (ids.isEmpty()) throw ModelClientError.Protocol("模型列表为空或缺少 data[].id；未据此启用任何模型。")
        return ids
    }

    fun parseCompletion(reply: Http.Reply): ChatCompletion {
        if (reply.status !in 200..299) throw classify(reply, "对话路径或模型")
        val raw = reply.body.trim()
        if (raw.isEmpty()) throw ModelClientError.Protocol("上游返回空响应体，不能视为有效回复。")
        val json = reply.json ?: throw ModelClientError.Protocol()
        val choices = json.optJSONArray("choices") ?: throw ModelClientError.Protocol()
        if (choices.length() == 0) throw ModelClientError.EmptyReply()
        val choice = choices.optJSONObject(0) ?: throw ModelClientError.Protocol()
        val message = choice.optJSONObject("message")
        val content = message?.opt("content")
        val text = when (content) {
            is String -> content
            is JSONArray -> {
                // Some compatible servers return [{type:"text",text:"..."}].
                val parts = ArrayList<String>()
                for (i in 0 until content.length()) {
                    val part = content.optJSONObject(i)
                    if (part?.optString("type") == "text") parts += part.optString("text")
                }
                parts.joinToString("")
            }
            else -> ""
        }
        if (text.isBlank()) throw ModelClientError.EmptyReply()
        return ChatCompletion(
            text = text,
            requestId = json.optString("id").ifBlank { json.optString("request_id") },
            model = json.optString("model"),
            usage = json.optJSONObject("usage")?.let { JSONObject(it.toString()) },
        )
    }

    fun completionBody(modelId: String, messages: List<ChatModelMessage>, stream: Boolean = false): JSONObject = JSONObject()
        .put("model", modelId)
        .put("stream", stream)
        .put("messages", JSONArray().also { array ->
            messages.forEach { m ->
                array.put(JSONObject().put("role", m.role).put("content", m.content))
            }
        })
}

/**
 * 「该端点已知不支持增量」的短期标记：命中时本轮直接走整段请求，不再多发一次必败的 `stream:true`。
 *
 * 纪律：
 * - 只记 `customId` + 拒绝时间 + 端点指纹，**不存任何密钥、令牌或原始 URL**；
 * - 持久化（跨重启仍生效）且带时间戳；TTL 到期即失效、必须重新探测，**绝不永久锁死**；
 * - 只对「该端点确实拒绝增量」生效：抖动、超时、5xx、鉴权失败一律不落标记；
 * - 重新探测拿到真正的增量流时立即清除标记（端点可能已恢复支持）。
 */
interface StreamSupportMemory {
    fun refusesIncremental(customId: String, baseUrl: String): Boolean
    fun markRefused(customId: String, baseUrl: String)
    fun forget(customId: String)

    /** 没有持久化载体的调用点（连接测试等一次性探测）用：永不命中、永不落标记。 */
    object None : StreamSupportMemory {
        override fun refusesIncremental(customId: String, baseUrl: String): Boolean = false
        override fun markRefused(customId: String, baseUrl: String) = Unit
        override fun forget(customId: String) = Unit
    }
}

/** 标记落在普通 Preferences（与模型配置同库），不碰加密存储 —— 它本来就不含任何机密。 */
class PrefsStreamSupportMemory(
    private val prefs: SharedPreferences,
    private val nowMs: () -> Long = ::now,
    private val ttlMs: Long = TTL_MS,
) : StreamSupportMemory {
    private data class Mark(val markedAtMs: Long, val endpoint: String)

    override fun refusesIncremental(customId: String, baseUrl: String): Boolean {
        val mark = read()[customId] ?: return false
        val age = nowMs() - mark.markedAtMs
        // 端点换过、时间戳在未来（时钟被回调）或已过 TTL：一律当作没标记，绝不永久锁死。
        return mark.endpoint.isNotEmpty() &&
            mark.endpoint == endpointFingerprint(baseUrl) &&
            age in 0 until ttlMs
    }

    override fun markRefused(customId: String, baseUrl: String) {
        val fingerprint = endpointFingerprint(baseUrl)
        if (fingerprint.isEmpty()) return
        val now = nowMs()
        // 顺手清掉已过期的条目，标记表不会无声增长。
        val next = read().filterValues { now - it.markedAtMs in 0 until ttlMs }.toMutableMap()
        next[customId] = Mark(now, fingerprint)
        write(next)
    }

    override fun forget(customId: String) {
        val current = read()
        if (!current.containsKey(customId)) return
        write(current - customId)
    }

    private fun read(): Map<String, Mark> {
        val raw = try { prefs.getString(KEY, null) } catch (e: Exception) { null } ?: return emptyMap()
        return try {
            val json = JSONObject(raw)
            val names = json.names() ?: return emptyMap()
            val out = LinkedHashMap<String, Mark>()
            for (i in 0 until names.length()) {
                val id = names.optString(i)
                val mark = json.optJSONObject(id) ?: continue
                if (id.isNotBlank()) out[id] = Mark(mark.optLong("at", 0L), mark.optString("ep", ""))
            }
            out
        } catch (e: Exception) {
            // 标记读不出来只意味着「少省一次试错」，绝不能让对话失败。
            emptyMap()
        }
    }

    private fun write(marks: Map<String, Mark>) {
        val json = JSONObject()
        marks.forEach { (id, mark) -> json.put(id, JSONObject().put("at", mark.markedAtMs).put("ep", mark.endpoint)) }
        try {
            prefs.edit().putString(KEY, json.toString()).commit()
        } catch (e: Exception) {
            // 写不进去就退回「每轮重新探测」，不改变本轮的任何真实结果。
        }
    }

    companion object {
        const val KEY = "mt.custom.stream_refused.v1"
        const val TTL_MS = 24 * 60 * 60 * 1000L

        /** 端点指纹：SHA-256 前 16 位十六进制；原始 URL 不回存，端点换了标记自然失效。 */
        internal fun endpointFingerprint(baseUrl: String): String = try {
            MessageDigest.getInstance("SHA-256")
                .digest(baseUrl.trim().lowercase().toByteArray(Charsets.UTF_8))
                .take(8)
                .joinToString("") { "%02x".format(it) }
        } catch (e: Exception) {
            ""
        }
    }
}

class OpenAiChatClient(
    private val transport: ModelHttpTransport = defaultModelTransport,
    private val timeoutMs: Int = 60_000,
    private val streamTransport: StreamTransport = SseHttp.defaultTransport,
    private val streamSupport: StreamSupportMemory = StreamSupportMemory.None,
) {
    companion object {
        val defaultModelTransport: ModelHttpTransport = { url, method, bearer, body, timeout, headers ->
            withContext(Dispatchers.IO) {
                Http.call(url, method, bearer, body, timeout, headers)
            }
        }

        /** 这些状态码在 stream:true 下只说明「这个端点不吃增量」，因此回退到整段请求而不是判失败。 */
        private val STREAM_REFUSED_STATUSES = setOf(400, 405, 422, 501)
    }

    suspend fun testModels(model: CustomModel, apiKey: String, headers: Map<String, String>): ModelTestResult {
        return try {
            val reply = transport(OpenAiCompatible.modelsUrl(model.baseUrl), "GET", apiKey, null, 20_000, headers)
            val ids = OpenAiCompatible.parseModels(reply)
            ModelTestResult(true, "OK", "连接与 /models 读取成功，共 ${ids.size} 个模型；这不等于每个模型都有对话权限。", ids, reply.status)
        } catch (e: ModelClientError) {
            ModelTestResult(false, e.code, e.safeMessage, httpStatus = e.httpStatus)
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            val classified = ModelClientError.Network
            ModelTestResult(false, classified.code, classified.safeMessage)
        }
    }

    suspend fun chat(model: CustomModel, apiKey: String, headers: Map<String, String>, messages: List<ChatModelMessage>): ChatCompletion {
        val reply = transport(
            OpenAiCompatible.chatUrl(model.baseUrl),
            "POST",
            apiKey,
            OpenAiCompatible.completionBody(model.modelId, messages),
            timeoutMs,
            headers,
        )
        return OpenAiCompatible.parseCompletion(reply)
    }

    /**
     * 优先请求 `stream:true` 并逐片解析 SSE；端点不给增量时回退到整段返回
     * （[StreamTurn.Replayed]，界面必须照实标注），中断时保留已输出正文（[StreamTurn.Interrupted]）。
     * 硬失败（鉴权 / 限流 / 协议）抛 [ModelClientError]，由调用方按既有四态呈现。
     */
    suspend fun chatStreaming(
        model: CustomModel,
        apiKey: String,
        headers: Map<String, String>,
        messages: List<ChatModelMessage>,
        received: DeltaAccumulator = DeltaAccumulator(),
        onDelta: (suspend (String) -> Unit)? = null,
    ): StreamTurn {
        val url = OpenAiCompatible.chatUrl(model.baseUrl)
        val fallback: suspend (String) -> StreamTurn = { reason ->
            val reply = transport(
                url, "POST", apiKey, OpenAiCompatible.completionBody(model.modelId, messages), timeoutMs, headers,
            )
            StreamTurn.Replayed(OpenAiCompatible.parseCompletion(reply), reason)
        }
        if (streamSupport.refusesIncremental(model.id, model.baseUrl)) {
            // 命中短期标记：端点此前已明确拒绝增量，本轮直接整段请求，省掉一次必败的 stream:true。
            return fallback("此前已明确拒绝增量请求，本轮不再重试")
        }
        val opened = streamTransport(
            url, apiKey, OpenAiCompatible.completionBody(model.modelId, messages, stream = true), timeoutMs, headers,
        )
        return when (opened) {
            // 传输层失败与是否增量无关：交给整段请求，由它给出可分类的失败。不落标记。
            is StreamOpen.Transport -> fallback("连接失败（${opened.error}）")
            is StreamOpen.Rejected -> when {
                opened.status in 200..299 -> {
                    // 端点忽略了 stream:true 直接回整段 JSON：就地解析，不重复请求、不重复计费。
                    val reply = Http.Reply(opened.status, streamJsonOrNull(opened.body), body = opened.body)
                    val parsed = try {
                        OpenAiCompatible.parseCompletion(reply)
                    } catch (e: ModelClientError) {
                        null
                    }
                    if (parsed != null) StreamTurn.Replayed(parsed, "端点未返回增量数据")
                    else fallback("端点未返回增量数据")
                }
                opened.status in STREAM_REFUSED_STATUSES -> {
                    val turn = fallback("HTTP ${opened.status}")
                    // 只有整段请求真的成功才落标记：400/422 也可能是模型 ID、上下文长度的问题，与增量无关。
                    if (turn is StreamTurn.Replayed) streamSupport.markRefused(model.id, model.baseUrl)
                    turn
                }
                else -> throw OpenAiCompatible.classify(
                    // 拒绝响应里真实存在的 `Retry-After` 必须带进分类：否则 429 的 `retry_after_seconds`
                    // 在生产路径上会凭空消失。头缺失 / 不是非负秒数时它是 null，绝不编造，也不重试、不重发。
                    Http.Reply(
                        opened.status,
                        streamJsonOrNull(opened.body),
                        body = opened.body,
                        retryAfterSeconds = opened.retryAfterSeconds,
                    ),
                    "对话路径或模型",
                )
            }
            is StreamOpen.Opened -> {
                // 端点真的给出了增量流：标记必须清除，否则端点恢复支持后仍会被跳过。
                streamSupport.forget(model.id)
                readStreamFrames(
                    opened = opened,
                    received = received,
                    onDelta = onDelta,
                    onMalformed = { e ->
                        if (received.isEmpty) fallback("增量帧无法解析（${e.message}）")
                        else StreamTurn.Interrupted(
                            received.snapshot(), "STREAM_PROTOCOL", "增量帧无法解析（${e.message}）", true,
                        )
                    },
                    onTransport = { e ->
                        if (received.isEmpty) fallback("增量流在传输中断开（${e.javaClass.simpleName}）")
                        else StreamTurn.Interrupted(
                            received.snapshot(), "STREAM_INTERRUPTED", "增量流在传输中断开（${e.javaClass.simpleName}）", true,
                        )
                    },
                    fallback = fallback,
                )
            }
        }
    }
}

class CustomModelStore(
    private val prefs: SharedPreferences,
    private val secrets: EncryptedStore,
    private val nowMs: () -> Long = ::now,
) {
    companion object {
        const val SCHEMA = 1
        private const val KEY = "mt.custom.models.v1"
        private const val RISK_KEY = "mt.custom.risk_ack.v1"
    }

    var storageWarning by mutableStateOf("")
        private set
    var models by mutableStateOf(load())
        private set

    /** 「已知不支持增量」标记的持久化载体：与模型配置同库，只存 id + 时间戳 + 端点指纹。 */
    val streamSupport: StreamSupportMemory by lazy { PrefsStreamSupportMemory(prefs, nowMs) }

    private fun load(): List<CustomModel> {
        val raw = try { prefs.getString(KEY, null) } catch (e: Exception) {
            storageWarning = "自定义模型配置无法读取；未清空原数据，请检查 Preferences。"
            return emptyList()
        } ?: return emptyList()
        return try {
            val array = JSONArray(raw)
            val parsed = (0 until array.length()).mapNotNull { index ->
                try { array.optJSONObject(index)?.let(CustomModel::fromJson) }
                catch (e: Exception) { null }
            }
            // One-time migration of the interim plaintext header-value field.
            val plain = parsed.filter { it.headers.values.any(String::isNotEmpty) }
            if (plain.isNotEmpty()) {
                val migrated = parsed.map { model ->
                    if (model.headers.values.none(String::isNotEmpty)) {
                        readEncryptedHeaders(model)?.let { model.copy(headers = it) } ?: model
                    } else model
                }
                if (persist(migrated)) {
                    plain.forEach { model ->
                        secrets.writeBatch(mapOf(model.headersSecretName() to JSONObject(model.headers).toString()))
                    }
                }
                migrated
            } else {
                parsed.map { model -> readEncryptedHeaders(model)?.let { model.copy(headers = it) } ?: model }
            }
        } catch (e: Exception) {
            storageWarning = "自定义模型配置 JSON 损坏，已暂停覆盖并保留原文。"
            emptyList()
        }
    }

    private fun readEncryptedHeaders(model: CustomModel): Map<String, String>? {
        val read = secrets.readSecret(model.headersSecretName())
        if (read.status != SecretReadStatus.OK || read.value.isBlank()) return null
        return try {
            val json = JSONObject(read.value)
            val out = LinkedHashMap<String, String>()
            val names = json.names() ?: return emptyMap()
            for (i in 0 until names.length()) {
                val name = names.optString(i)
                val value = json.optString(name)
                if (name.isNotBlank() && value.isNotEmpty()) out[name] = value
            }
            out
        } catch (e: Exception) {
            storageWarning = "自定义模型 ${model.displayName} 的附加请求头无法解密；请编辑重新输入。"
            null
        }
    }

    fun headersFor(model: CustomModel): Map<String, String> = readEncryptedHeaders(model) ?: emptyMap()

    fun modelsForUser(userId: String): List<CustomModel> = models.filter { it.ownerUserId == userId }

    fun apiKey(model: CustomModel): SecretRead = secrets.readSecret(model.secretName())

    /** Empty user means the explicit local-only owner, never another account. */
    fun ownerKey(userId: String?): String = userId?.takeIf { it.isNotBlank() } ?: "local"

    fun saveDraft(draft: CustomModelDraft, ownerUserId: String, existing: CustomModel? = null): Result<CustomModel> {
        return try {
            val base = OpenAiCompatible.normalizeBaseUrl(draft.baseUrl, riskAcknowledged())
            val modelId = draft.modelId.trim()
            if (modelId.isEmpty()) return Result.failure(IllegalArgumentException("模型 ID 不能为空"))
            if (modelId.length > 300) return Result.failure(IllegalArgumentException("模型 ID 过长"))
            val name = draft.displayName.trim().ifBlank { modelId }
            if (name.length > 120) return Result.failure(IllegalArgumentException("显示名过长"))
            val headers = OpenAiCompatible.parseHeaders(draft.headersText)
            val id = draft.id ?: existing?.id ?: UUID.randomUUID().toString().replace("-", "").take(12)
            val previous = models.firstOrNull { it.id == id && it.ownerUserId == ownerUserId }
            val timestamp = nowMs()
            val model = CustomModel(
                id = id,
                displayName = name,
                baseUrl = base,
                modelId = modelId,
                enabled = draft.enabled,
                headers = headers,
                createdAtMs = previous?.createdAtMs ?: timestamp,
                updatedAtMs = timestamp,
                lastTestAtMs = previous?.lastTestAtMs ?: 0L,
                lastTestOk = previous?.lastTestOk,
                lastTestDetail = previous?.lastTestDetail ?: "",
                ownerUserId = ownerUserId,
            )
            val secretWrites = LinkedHashMap<String, String>()
            if (draft.apiKey.isNotEmpty()) secretWrites[model.secretName()] = draft.apiKey
            secretWrites[model.headersSecretName()] = JSONObject(headers).toString()
            if (secretWrites.isNotEmpty() && !secrets.writeBatch(secretWrites)) {
                return Result.failure(IllegalStateException("API Key/请求头未能写入 AndroidKeyStore；配置未保存。"))
            }
            if (previous != null && draft.clearApiKey) {
                if (!secrets.removeSecrets(listOf(model.secretName()))) {
                    return Result.failure(IllegalStateException("旧 API Key 未能从加密存储移除；配置未保存。"))
                }
            }
            val next = models.filterNot { it.id == id && it.ownerUserId == ownerUserId } + model
            if (!persist(next)) {
                // Best effort rollback of a newly written key; old config remains authoritative.
                if (previous == null && draft.apiKey.isNotEmpty()) secrets.removeSecrets(listOf(model.secretName()))
                return Result.failure(IllegalStateException("模型配置写入 Preferences 失败；未把它当成已保存。"))
            }
            models = next
            Result.success(model)
        } catch (e: ModelClientError) {
            Result.failure(IllegalArgumentException(e.safeMessage))
        } catch (e: Exception) {
            Result.failure(IllegalArgumentException(e.message ?: "保存失败"))
        }
    }

    fun setEnabled(model: CustomModel, enabled: Boolean): Boolean = update(model.copy(enabled = enabled, updatedAtMs = nowMs()))

    fun recordTest(model: CustomModel, result: ModelTestResult) {
        update(model.copy(
            lastTestAtMs = nowMs(),
            lastTestOk = result.ok,
            lastTestDetail = "${result.code}: ${result.message}",
            updatedAtMs = nowMs(),
        ))
    }

    fun delete(model: CustomModel): Boolean {
        val next = models.filterNot { it.id == model.id && it.ownerUserId == model.ownerUserId }
        if (!persist(next)) return false
        models = next
        // Config deletion is visible even if key cleanup fails; surface that residue.
        if (!secrets.removeSecrets(listOf(model.secretName(), model.headersSecretName()))) {
            storageWarning = "模型配置已删除，但加密 API Key/请求头未能全部清除；请检查 KeyStore 后重试。"
            return false
        }
        return true
    }

    private fun update(model: CustomModel): Boolean {
        val next = models.map { if (it.id == model.id && it.ownerUserId == model.ownerUserId) model else it }
        if (!persist(next)) return false
        models = next
        return true
    }

    private fun persist(next: List<CustomModel>): Boolean {
        return try {
            val raw = JSONArray(next.map { it.toConfigJson() }).toString()
            prefs.edit().putString(KEY, raw).commit()
        } catch (e: Exception) {
            false
        }
    }

    fun riskAcknowledged(): Boolean = prefs.getBoolean(RISK_KEY, false)
    fun setRiskAcknowledged(value: Boolean) { prefs.edit().putBoolean(RISK_KEY, value).commit() }

    /** Removes only this user's custom providers and keys; caller invokes only on explicit user action. */
    fun clearUser(userId: String): Boolean {
        val target = modelsForUser(userId)
        val next = models.filterNot { it.ownerUserId == userId }
        if (!persist(next)) return false
        models = next
        target.forEach { secrets.removeSecrets(listOf(it.secretName(), it.headersSecretName())) }
        return true
    }

}
