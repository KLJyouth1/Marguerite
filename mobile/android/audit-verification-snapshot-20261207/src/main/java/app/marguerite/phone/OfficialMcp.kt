package app.marguerite.phone

import java.io.ByteArrayOutputStream
import java.io.IOException
import java.net.HttpURLConnection
import java.net.SocketTimeoutException
import java.net.URI
import java.net.URL

/** 官方 MCP 诊断的失败阶段；只有 [OK] 允许 UI 显示已连接。 */
enum class McpDiagnosticStage {
    OK,
    NETWORK,
    HTTP_401,
    HTTP_403,
    TIMEOUT,
    PROTOCOL,
    HTTP_OTHER,
    KEY_REQUIRED,
    INVALID_ENDPOINT,
}

enum class McpToolGroup(val label: String) {
    MARKET("行情与指标"),
    BACKTEST("策略回测"),
    PAPER("模拟盘（虚拟资金）"),
    ACCOUNT("当前 Key 与账户"),
    OTHER("其他工具"),
}

data class McpToolCard(
    val toolName: String,
    val description: String,
    val requiredScope: String,
    val readOnly: Boolean,
    val group: McpToolGroup,
)

/**
 * @param errorStage 失败发生在 initialize / tools/list；成功为 null。
 * @param completedThrough 已通过的最后阶段；initialize 失败为 null，tools/list 失败为 initialize。
 */
data class McpDiagnosticResult(
    val stage: McpDiagnosticStage,
    val connected: Boolean,
    val message: String,
    val toolNames: List<String> = emptyList(),
    val cards: List<McpToolCard> = emptyList(),
    val errorStage: String? = null,
    val completedThrough: String? = null,
    val serverName: String = "",
) {
    val ok: Boolean get() = stage == McpDiagnosticStage.OK && connected

    fun toCardModel(): McpDiagnosticCardModel {
        val grouped = cards.groupBy { it.group }
            .toSortedMap(compareBy { it.ordinal })
            .map { (group, tools) -> McpToolGroupSection(group, group.label, tools) }
        return McpDiagnosticCardModel(
            statusText = if (ok) "已完成 MCP 握手与工具列表读取" else message,
            connected = ok,
            errorStage = errorStage,
            toolNames = toolNames,
            sections = grouped,
            showEmptyTools = ok && toolNames.isEmpty(),
        )
    }
}

data class McpToolGroupSection(
    val group: McpToolGroup,
    val title: String,
    val tools: List<McpToolCard>,
)

/** 卡片直接消费的展示模型；不包含 Key，也不把工具可见性写成交易能力或收益承诺。 */
data class McpDiagnosticCardModel(
    val title: String = "Marguerite Official",
    val statusText: String,
    val connected: Boolean,
    val errorStage: String?,
    val toolNames: List<String>,
    val sections: List<McpToolGroupSection>,
    val showEmptyTools: Boolean,
    val sessionNotice: String = "Key 仅作为本次诊断请求的 Bearer 凭据使用，不写入 SharedPreferences；诊断不调用任何交易工具。",
    val disclaimer: String = "行情、回测与模拟盘结果仅供研究，不构成投资建议；模拟盘使用虚拟资金，不接券商、不产生真实委托。",
)

data class McpRequest(
    val url: String,
    val authorization: String,
    val body: String,
    val timeoutMs: Int,
) {
    /** 日志/断言输出请求对象时也不能泄露 Bearer 明文。 */
    override fun toString(): String =
        "McpRequest(url=$url, authorization=[REDACTED], body=$body, timeoutMs=$timeoutMs)"
}

data class McpHttpReply(val status: Int, val body: String) {
    override fun toString(): String = "McpHttpReply(status=$status, body=[REDACTED])"
}

fun interface McpTransport {
    fun post(request: McpRequest): McpHttpReply
}

/**
 * 真实 HTTP 传输：不跟随重定向，避免 Bearer 被转到其他 origin；响应体限 1 MiB。
 * 这里不打印 URL、请求头、请求体、异常或响应体，因为它们可能包含敏感信息。
 */
class HttpUrlConnectionMcpTransport : McpTransport {
    @Throws(IOException::class)
    override fun post(request: McpRequest): McpHttpReply {
        var connection: HttpURLConnection? = null
        return try {
            connection = (URL(request.url).openConnection() as HttpURLConnection).apply {
                requestMethod = "POST"
                instanceFollowRedirects = false
                connectTimeout = request.timeoutMs
                readTimeout = request.timeoutMs
                useCaches = false
                doOutput = true
                setRequestProperty("Content-Type", "application/json; charset=utf-8")
                setRequestProperty("Accept", "application/json")
                if (request.authorization.isNotEmpty()) {
                    setRequestProperty("Authorization", request.authorization)
                }
            }
            connection.outputStream.use { output ->
                output.write(request.body.toByteArray(Charsets.UTF_8))
            }
            val status = connection.responseCode
            val stream = if (status in 200..299) connection.inputStream else connection.errorStream
            val body = stream?.use { input ->
                val output = ByteArrayOutputStream()
                val buffer = ByteArray(4096)
                while (true) {
                    val read = input.read(buffer)
                    if (read < 0) break
                    if (output.size() + read > MAX_RESPONSE_BYTES) {
                        throw IOException("response too large")
                    }
                    output.write(buffer, 0, read)
                }
                output.toString(Charsets.UTF_8.name())
            }.orEmpty()
            McpHttpReply(status, body)
        } finally {
            connection?.disconnect()
        }
    }

    private companion object {
        const val MAX_RESPONSE_BYTES = 1024 * 1024
    }
}

/**
 * 官方 MCP 只读诊断：真实发送 initialize + tools/list，不发送 tools/call。
 *
 * 安全边界：
 * - [apiKey] 只进入 [McpRequest.authorization]，不写入结果、日志或持久化；
 * - 异常 message、HTTP 响应正文和服务端 error.message 都不直接展示，避免回显 Key；
 * - 只有 jsonrpc/id/result.serverInfo 与 result.tools 数组均通过校验才置 connected=true。
 */
object OfficialMcpDiagnostic {
    private const val INITIALIZE = "initialize"
    private const val TOOLS_LIST = "tools/list"
    private const val PROTOCOL_VERSION = "2025-03-26"

    fun diagnosePreset(
        apiKey: String,
        transport: McpTransport = HttpUrlConnectionMcpTransport(),
        timeoutMs: Int = 8_000,
        preset: McpPreset = McpPresets.OFFICIAL,
    ): McpDiagnosticResult {
        val endpoint = preset.endpoint
        if (endpoint.isNullOrBlank() || endpoint.startsWith("/")) {
            return failure(
                McpDiagnosticStage.INVALID_ENDPOINT,
                INITIALIZE,
                null,
                "未配置官网站点的绝对地址，只有相对路径占位，不能直接诊断；请检查 MARGUERITE_SITE_BASE_URL。",
            )
        }
        return diagnose(endpoint, apiKey, transport, timeoutMs)
    }

    fun diagnose(
        endpoint: String,
        apiKey: String,
        transport: McpTransport = HttpUrlConnectionMcpTransport(),
        timeoutMs: Int = 8_000,
    ): McpDiagnosticResult {
        val key = apiKey.trim()
        if (key.isEmpty()) {
            return failure(McpDiagnosticStage.KEY_REQUIRED, INITIALIZE, null, "请先输入官网 MCP Key；未发送网络请求，也未连接。")
        }
        val uri = runCatching { URI(endpoint.trim()) }.getOrNull()
        val loopback = uri?.scheme == "http" && uri.host == "127.0.0.1"
        if (uri == null || (uri.scheme != "https" && !loopback) || uri.host.isNullOrBlank() ||
            uri.userInfo != null || uri.query != null || uri.fragment != null
        ) {
            return failure(
                McpDiagnosticStage.INVALID_ENDPOINT,
                INITIALIZE,
                null,
                "官方 MCP endpoint 无效：只允许 HTTPS（开发环境可用 127.0.0.1 HTTP），且不能携带用户信息、查询参数或 fragment。",
            )
        }
        if (timeoutMs <= 0) {
            return failure(McpDiagnosticStage.INVALID_ENDPOINT, INITIALIZE, null, "诊断超时时间必须大于 0。")
        }

        val initResponse = try {
            transport.post(request(endpoint, key, 1, INITIALIZE, initializeParams(), timeoutMs))
        } catch (e: SocketTimeoutException) {
            return failure(McpDiagnosticStage.TIMEOUT, INITIALIZE, null, "initialize 超时；未连接，也未读取工具列表。请检查网络后重试。")
        } catch (e: IOException) {
            return failure(McpDiagnosticStage.NETWORK, INITIALIZE, null, "initialize 网络失败；未连接，也未读取工具列表。请检查 DNS、网络或站点可用性。")
        } catch (e: RuntimeException) {
            return failure(McpDiagnosticStage.NETWORK, INITIALIZE, null, "initialize 未能完成；未连接。请检查 endpoint 与网络后重试。")
        }

        val initHttpError = httpFailure(initResponse.status, INITIALIZE, null)
        if (initHttpError != null) return initHttpError
        val serverName = parseInitialize(initResponse.body, 1, key)
            ?: return protocolFailure(INITIALIZE, null, "initialize 响应无效：缺少 JSON-RPC 2.0、匹配 id 或 result.serverInfo；未连接。")

        val toolsResponse = try {
            transport.post(request(endpoint, key, 2, TOOLS_LIST, JVal.obj(), timeoutMs))
        } catch (e: SocketTimeoutException) {
            return failure(McpDiagnosticStage.TIMEOUT, TOOLS_LIST, INITIALIZE, "tools/list 超时；initialize 已通过，但工具列表未验证，不能显示完整连接成功。")
        } catch (e: IOException) {
            return failure(McpDiagnosticStage.NETWORK, TOOLS_LIST, INITIALIZE, "tools/list 网络失败；initialize 已通过，但工具列表未验证。")
        } catch (e: RuntimeException) {
            return failure(McpDiagnosticStage.NETWORK, TOOLS_LIST, INITIALIZE, "tools/list 未能完成；工具列表未验证。")
        }

        val toolsHttpError = httpFailure(toolsResponse.status, TOOLS_LIST, INITIALIZE)
        if (toolsHttpError != null) return toolsHttpError
        val tools = parseTools(toolsResponse.body, 2, key)
            ?: return protocolFailure(TOOLS_LIST, INITIALIZE, "tools/list 响应无效：缺少 JSON-RPC 2.0、匹配 id 或 result.tools 数组；不能显示连接成功。")

        val names = tools.map { it.toolName }
        return McpDiagnosticResult(
            stage = McpDiagnosticStage.OK,
            connected = true,
            message = "initialize 与 tools/list 均已通过，发现 ${tools.size} 个工具；实际可调用范围以 Key 的 scope 为准。未执行任何工具或交易。",
            toolNames = names,
            cards = tools,
            errorStage = null,
            completedThrough = TOOLS_LIST,
            serverName = serverName,
        )
    }

    private fun request(
        endpoint: String,
        key: String,
        id: Int,
        method: String,
        params: JVal,
        timeoutMs: Int,
    ): McpRequest {
        val payload = JVal.obj(
            "jsonrpc" to JVal.str("2.0"),
            "id" to JVal.num(id),
            "method" to JVal.str(method),
            "params" to params,
        )
        return McpRequest(
            url = endpoint.trim(),
            authorization = "Bearer $key",
            body = Json.write(payload),
            timeoutMs = timeoutMs,
        )
    }

    private fun initializeParams(): JVal = JVal.obj(
        "protocolVersion" to JVal.str(PROTOCOL_VERSION),
        "capabilities" to JVal.obj(),
        "clientInfo" to JVal.obj(
            "name" to JVal.str("Marguerite Android"),
            "version" to JVal.str(BuildConfig.VERSION_NAME),
        ),
    )

    private fun parseInitialize(body: String, expectedId: Int, key: String): String? {
        val response = validResponse(body, expectedId) ?: return null
        val result = response.obj("result") ?: return null
        val serverInfo = result.obj("serverInfo") ?: return null
        return redact(serverInfo.str("name"), key).takeIf { it.isNotBlank() }
    }

    private fun parseTools(body: String, expectedId: Int, key: String): List<McpToolCard>? {
        val response = validResponse(body, expectedId) ?: return null
        val result = response.obj("result") ?: return null
        // arr() 对缺失字段和类型错误都返回空表，因此这里必须先确认字段真实类型为数组。
        val rawTools = result.opt("tools") as? JVal.JArr ?: return null
        val tools = rawTools.items.map { item ->
            val tool = item as? JVal.JObj ?: return null
            val rawName = tool.str("name")
            if (rawName.isBlank()) return null
            val name = redact(rawName, key)
            val scope = redact(tool.obj("_meta")?.str("required_scope").orEmpty(), key)
            val readOnly = tool.obj("annotations")?.bool("readOnlyHint") ?: false
            McpToolCard(
                toolName = name,
                description = redact(tool.str("description"), key),
                requiredScope = scope,
                readOnly = readOnly,
                group = groupOf(name),
            )
        }
        return tools
    }

    private fun validResponse(body: String, expectedId: Int): JVal.JObj? {
        val response = Json.parseOrNull(body) as? JVal.JObj ?: return null
        if (response.str("jsonrpc") != "2.0") return null
        val id = response.opt("id") as? JVal.JNum ?: return null
        if (id.v != expectedId.toDouble()) return null
        // JSON-RPC error 即使带 result 也不能当成功；显式 null 是协议允许的空 error 成员。
        val rpcError = response.opt("error")
        if (rpcError != null && rpcError !is JVal.JNull) return null
        return response
    }

    private fun groupOf(name: String): McpToolGroup = when {
        name.startsWith("market.") -> McpToolGroup.MARKET
        name.startsWith("backtest.") -> McpToolGroup.BACKTEST
        name.startsWith("paper.") -> McpToolGroup.PAPER
        name.startsWith("account.") -> McpToolGroup.ACCOUNT
        else -> McpToolGroup.OTHER
    }

    private fun redact(value: String, key: String): String =
        if (key.length >= 4) value.replace(key, "[已脱敏]") else value

    private fun httpFailure(status: Int, stage: String, completedThrough: String?): McpDiagnosticResult? {
        if (status in 200..299) return null
        return when (status) {
            401 -> {
                val detail = if (stage == INITIALIZE) "未连接，未继续请求工具列表" else "initialize 已通过，但工具列表未验证，不能显示连接成功"
                failure(
                    McpDiagnosticStage.HTTP_401, stage, completedThrough,
                    "$stage 未通过：Key 无效、缺失或已被吊销（HTTP 401）；$detail。",
                )
            }
            403 -> {
                val detail = if (stage == INITIALIZE) "未连接，未继续请求工具列表" else "initialize 已通过，但工具列表因权限不足未验证"
                failure(
                    McpDiagnosticStage.HTTP_403, stage, completedThrough,
                    "$stage 被拒绝（HTTP 403）：Key 权限或 scope 不足；$detail。",
                )
            }
            408, 504 -> failure(
                McpDiagnosticStage.TIMEOUT, stage, completedThrough,
                "$stage 等待超时（HTTP $status）；未完成诊断。",
            )
            else -> failure(
                McpDiagnosticStage.HTTP_OTHER, stage, completedThrough,
                "$stage 返回 HTTP $status；未连接。响应正文未展示，以免回显敏感信息。",
            )
        }
    }

    private fun protocolFailure(stage: String, completedThrough: String?, message: String): McpDiagnosticResult =
        failure(McpDiagnosticStage.PROTOCOL, stage, completedThrough, message)

    private fun failure(
        stage: McpDiagnosticStage,
        errorStage: String?,
        completedThrough: String?,
        message: String,
    ) = McpDiagnosticResult(
        stage = stage,
        connected = false,
        message = message,
        toolNames = emptyList(),
        cards = emptyList(),
        errorStage = errorStage,
        completedThrough = completedThrough,
    )
}
