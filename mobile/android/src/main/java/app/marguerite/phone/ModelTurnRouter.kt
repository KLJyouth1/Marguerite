package app.marguerite.phone

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeout
import org.json.JSONArray
import org.json.JSONObject

/** Raw RPC frame read while waiting for a terminal desktop event. */
data class RpcEventFrame(val event: String, val payload: JVal.JObj)

/** 契约 metadata 里的供应商路径标识（ASCII 标识，不是 UI 文案；与网关方法名不同族）。 */
internal const val PROVIDER_METHOD_CUSTOM_CHAT = "custom.chat"
internal const val PROVIDER_METHOD_RELAY_CHAT = "relay.chat"
internal const val PROVIDER_METHOD_RELAY_STATUS = "relay.status"

/**
 * 桌面 RPC 失败：带上真实 code，让对话层把「档位不足 / 方法不开放 / 令牌失效 / 不可达」
 * 分开呈现，而不是一律塌缩成「激活失败」。
 */
class DesktopRpcFailure(val code: String, override val message: String) : IllegalStateException(message)

/** 桌面 RPC 的最小面：真实实现是 [GatewayRpc]；单测注入脚本化实现以覆盖四种失败。 */
interface DesktopRpcGateway {
    val statusText: String
    suspend fun invokeForModel(method: String, params: JVal, timeoutMs: Long): RpcResult
    suspend fun awaitTerminalEvent(sessionKey: String, taskId: String, timeoutMs: Long): DesktopTerminalEvent
}

class GatewayRpcDesktopGateway(private val rpc: GatewayRpc) : DesktopRpcGateway {
    override val statusText: String get() = rpc.statusText
    override suspend fun invokeForModel(method: String, params: JVal, timeoutMs: Long): RpcResult =
        rpc.invokeForModel(method, params, timeoutMs)
    override suspend fun awaitTerminalEvent(sessionKey: String, taskId: String, timeoutMs: Long): DesktopTerminalEvent =
        rpc.awaitTerminalEvent(sessionKey, taskId, timeoutMs)
}

/**
 * Extends the existing single RPC channel with an event waiter. Calls remain
 * serialized by GatewayRpc's invoke lock; waitForEvent must not be used while
 * holding that lock (it reads directly from the same channel after chat.send).
 */
class DesktopChatBridge(private val gateway: DesktopRpcGateway) {
    constructor(rpc: GatewayRpc) : this(GatewayRpcDesktopGateway(rpc))

    suspend fun listModels(): Result<List<DesktopModel>> = withContext(Dispatchers.IO) {
        when (val result = gateway.invokeForModel("models.profiles.list", JVal.EMPTY_OBJ, 10_000)) {
            is RpcResult.Ok -> {
                if (!result.payload.bool("ok", true)) {
                    return@withContext Result.failure(DesktopRpcFailure(
                        "DESKTOP_PROFILE_LIST_FAILED",
                        result.payload.str("error").ifBlank { "桌面模型档案读取失败" },
                    ))
                }
                val rows = result.payload.arr("profiles").mapNotNull { it.asObj() }.mapNotNull { o ->
                    val id = o.str("id").trim()
                    val model = o.str("model").trim()
                    if (id.isEmpty() || model.isEmpty()) null else DesktopModel(
                        id = id,
                        label = o.str("label").ifBlank { model },
                        provider = o.str("provider"),
                        modelId = model,
                        kind = o.str("kind"),
                        active = o.bool("active"),
                        capabilities = effectiveCapabilityFlags(o),
                    )
                }
                Result.success(rows)
            }
            is RpcResult.ServerError -> Result.failure(DesktopRpcFailure(result.code, desktopProfileRpcError(result.code, result.message)))
            // 设备令牌**可以**驱动 /ws（逐方法按 NodeScope 判定）；被拒只说明令牌失效 / 已撤销 / 已换发。
            RpcResult.AuthRejected -> Result.failure(DesktopRpcFailure("UNAUTHORIZED", rpcErrorText("UNAUTHORIZED", "")))
            RpcResult.Unreachable -> Result.failure(DesktopRpcFailure("UNREACHABLE", gateway.statusText))
        }
    }

    suspend fun activateProfile(id: String): Result<Unit> = withContext(Dispatchers.IO) {
        when (val result = gateway.invokeForModel("models.profiles.set_active", JVal.obj("id" to JVal.str(id)), 10_000)) {
            is RpcResult.Ok -> if (result.payload.bool("ok", true)) Result.success(Unit)
                else Result.failure(DesktopRpcFailure(
                    "DESKTOP_ACTIVATE_FAILED",
                    result.payload.str("error").ifBlank { "桌面端未确认模型激活" },
                ))
            is RpcResult.ServerError -> Result.failure(DesktopRpcFailure(result.code, desktopProfileRpcError(result.code, result.message)))
            RpcResult.AuthRejected -> Result.failure(DesktopRpcFailure("UNAUTHORIZED", rpcErrorText("UNAUTHORIZED", "")))
            RpcResult.Unreachable -> Result.failure(DesktopRpcFailure("UNREACHABLE", gateway.statusText))
        }
    }

    suspend fun sendAndWait(sessionKey: String, message: String, requestId: String, timeoutMs: Long): DesktopTurnResult {
        val params = JVal.obj(
            "sessionKey" to JVal.str(sessionKey),
            "message" to JVal.str(message),
            "clientRequestId" to JVal.str(requestId),
            "clientMessageId" to JVal.str(requestId),
            "queueMode" to JVal.str("followup"),
            "_source" to JVal.obj("client" to JVal.str("marguerite-android")),
        )
        val accepted = withContext(Dispatchers.IO) { gateway.invokeForModel("chat.send", params, 30_000) }
        when (accepted) {
            is RpcResult.ServerError -> return DesktopTurnResult.Failure(accepted.code, accepted.message, false)
            RpcResult.AuthRejected -> return DesktopTurnResult.Failure("UNAUTHORIZED", "桌面 RPC 未授权；未发送对话。", false)
            RpcResult.Unreachable -> return DesktopTurnResult.Failure("UNREACHABLE", gateway.statusText, false)
            is RpcResult.Ok -> {
                val taskId = accepted.payload.str("task_id").ifBlank { accepted.payload.str("taskId") }
                val actualSession = accepted.payload.str("sessionKey").ifBlank { sessionKey }
                val event = withContext(Dispatchers.IO) {
                    gateway.awaitTerminalEvent(actualSession, taskId, timeoutMs)
                }
                return when (event) {
                    is DesktopTerminalEvent.Done -> DesktopTurnResult.Success(event.text, event.requestId)
                    is DesktopTerminalEvent.Error -> DesktopTurnResult.Failure(event.code, event.message, true)
                    DesktopTerminalEvent.Timeout -> DesktopTurnResult.Failure(
                        "RESULT_UNCONFIRMED",
                        "桌面已接受本轮，但在 ${timeoutMs / 1000} 秒内没有返回终态；它可能仍在运行。请在桌面会话中核对结果后重试，避免重复发送。",
                        true,
                    )
                    DesktopTerminalEvent.Disconnected -> DesktopTurnResult.Failure(
                        "RESULT_UNCONFIRMED",
                        "桌面通道在等待回复时断开；本轮是否完成尚未确认，请勿当作失败重试而重复执行。",
                        true,
                    )
                }
            }
        }
    }
}

/**
 * core 的 8 个模态布尔键（`core/src/model/registry.rs` 的 `ModelCapabilities`）；
 * 口径与 webui `MultimodalCapabilitiesPanel.vue` 的 `FlagKey` / `autoSummary` 逐键一致。
 *
 * `declared` 是「用户是否显式声明过本结构」的元标志，`*_endpoint` / `*_params` 是端点与参数
 * 覆盖 —— 三者都不是能力，永不进这张表。
 */
internal val DESKTOP_CAPABILITY_FLAGS = listOf(
    "text",
    "image_input",
    "image_output",
    "video_output",
    "video_end_frame",
    "video_reference_subject",
    "audio_input",
    "audio_output",
)

/**
 * 解析档案的 `effectiveCapabilities`：
 * - 能力 = 白名单 8 键中**值为 `true`** 的那些；`false` / 缺失 / 非布尔一律不计入；
 * - 字段缺失、不是对象、或形状不可识别（8 键里连一个布尔值都没有）→ `null`（**未知**）；
 * - 8 键全 `false` → **空列表**（确认为无任何能力）。
 *
 * `null` 与空列表语义不同，不得互相退化：把「没读到」说成「确认没有」会让下游把未知当结论。
 */
internal fun effectiveCapabilityFlags(profile: JVal.JObj): List<String>? {
    val caps = profile.obj("effectiveCapabilities") ?: return null
    if (DESKTOP_CAPABILITY_FLAGS.none { caps.opt(it) is JVal.JBool }) return null
    return DESKTOP_CAPABILITY_FLAGS.filter { caps.opt(it)?.asBool() == true }
}

data class DesktopModel(
    val id: String,
    val label: String,
    val provider: String,
    val modelId: String,
    val kind: String,
    val active: Boolean,
    /** `null` = 未知（字段缺失 / 不是对象 / 形状不可识别）；空列表 = 确认为无任何能力。 */
    val capabilities: List<String>?,
)

sealed class DesktopTurnResult {
    data class Success(val text: String, val requestId: String) : DesktopTurnResult()
    data class Failure(val code: String, val message: String, val accepted: Boolean) : DesktopTurnResult()
}

sealed class DesktopTerminalEvent {
    data class Done(val text: String, val requestId: String) : DesktopTerminalEvent()
    data class Error(val code: String, val message: String) : DesktopTerminalEvent()
    object Timeout : DesktopTerminalEvent()
    object Disconnected : DesktopTerminalEvent()
}

data class TurnRequest(
    val session: Session,
    val userText: String,
    val history: List<ChatModelMessage>,
    val selection: ModelSelection,
    val ownerUserId: String,
    val requestId: String,
)

sealed class TurnOutcome {
    data class Local(val reply: Brain.Reply) : TurnOutcome()
    data class Success(
        val text: String,
        val source: ModelSource,
        val modelId: String,
        val requestId: String = "",
        val detail: String = "",
        /** True only when the text really arrived incrementally; a whole-response replay is false. */
        val streamed: Boolean = false,
    ) : TurnOutcome()
    data class Failure(
        val code: String,
        val message: String,
        /** True only when desktop accepted a turn; retry must not blindly duplicate it. */
        val accepted: Boolean = false,
        val source: ModelSource = ModelSource.CUSTOM,
    ) : TurnOutcome()
    /** 增量流中断：已收到的正文必须保留，失败卡按 accepted 语义呈现。 */
    data class Interrupted(
        val text: String,
        val code: String,
        val message: String,
        val accepted: Boolean = true,
        val retryable: Boolean = true,
        val source: ModelSource = ModelSource.CUSTOM,
        val modelId: String = "",
        val detail: String = "",
    ) : TurnOutcome()
}

/** 官网 relay 的请求体：永远非流式（服务端对 stream:true 直接回 400 RELAY_STREAM_UNSUPPORTED）。 */
internal fun officialRelayBody(modelId: String, messages: List<ChatModelMessage>): JSONObject = JSONObject()
    .put("model", modelId)
    .put("stream", false)
    .put("messages", JSONArray().also { a ->
        messages.forEach { m -> a.put(JSONObject().put("role", m.role).put("content", m.content)) }
    })

/** 官网 relay 失败文案：服务端 code 原样带出，RELAY_STREAM_UNSUPPORTED 必须如实说「本轮不是增量」。 */
internal fun officialRelayFailureMessage(code: String, reply: Http.Reply): String {
    val classified = if (reply.status == 0) OpenAiCompatible.classify(reply, "官网 relay") else null
    return when {
        code == "RELAY_STREAM_UNSUPPORTED" -> "官网 relay 当前只支持非流式；APP 已使用非流式，但服务端仍拒绝。"
        code == "RELAY_MODEL_NOT_PRICED" -> "该模型尚未在官网 relay 定价，服务端拒绝调用；目录价格不等于 relay 积分定价。"
        code == "RELAY_QUOTA_THROTTLED" || code == "RELAY_DEGRADED_USE_BYOK" -> "官网配额/降级裁决未放行（$code）；请稍后重试或改用自定义端点。"
        code == "RELAY_MODEL_NOT_ALLOWED" -> "该模型不在 relay 真实调用白名单；目录 allowed 不代表可调用。"
        classified != null -> classified.safeMessage
        else -> "官网 relay 调用失败（HTTP ${reply.status}${if (code.isEmpty()) "" else ", $code"}）；未生成助手回复。"
    }
}

class ModelTurnRouter(
    private val model: AppModel,
    private val rpc: GatewayRpc,
    private val openAi: OpenAiChatClient? = null,
    private val desktop: DesktopChatBridge = DesktopChatBridge(rpc),
) {

    /**
     * 默认客户端必须挂上持久化的「已知不支持增量」标记：否则拒绝增量的端点每轮都要多发一次
     * 必败的 `stream:true`（多一次往返，还可能被计费）。显式注入的客户端保持原样，不隐式改变既有夹具语义。
     */
    private val customClient: OpenAiChatClient by lazy {
        openAi ?: OpenAiChatClient(streamSupport = model.customModels.streamSupport)
    }

    /**
     * 最近一次 `run()` 产生的**供应商面**契约投影（`code` / `reason` / `retry` / `guidance` / `surface`
     * 冻结口径）；本轮没有供应商面失败即为 null。
     *
     * 只做决策与观测：**不改**任何既有 outcome 形状、code、文案、流式或路由行为。
     * 供应商错误永不引导重新配对（设备令牌与供应商 API Key 是两回事）。
     */
    var lastContractError by mutableStateOf<ContractError?>(null); private set

    suspend fun relayStatus(): ModelTestResult {
        val orgId = model.cloud.currentIdentity()?.selectedOrgId.orEmpty()
        val result = model.cloud.authorizedHttp("/api/v1/relay/status", "GET", orgId = orgId)
        val json = result.reply.json
        if (!result.ok || json == null) {
            return ModelTestResult(false, "RELAY_STATUS_UNAVAILABLE",
                "无法读取官网 relay 状态（HTTP ${result.reply.status}）；目录 allowed 不代表对话已接通。",
                httpStatus = result.reply.status)
        }
        val enabled = json.optBoolean("enabled", false)
        val configured = json.optBoolean("configured", false) || json.optBoolean("upstream_configured", false)
        val budget = json.optBoolean("budget_approved", false)
        val allowed = json.optJSONArray("allowed_models")?.let { a ->
            (0 until a.length()).map { a.optString(it) }.filter(String::isNotBlank)
        } ?: emptyList()
        val missing = buildList {
            if (!enabled) add("RELAY_DISABLED（服务端模型转发未开启）")
            if (!configured) add("RELAY_NOT_CONFIGURED（上游未配置）")
            if (!budget) add("RELAY_BUDGET_NOT_APPROVED（试点预算未批准）")
        }
        return if (missing.isEmpty()) ModelTestResult(true, "OK",
            "官网 relay 状态已明确返回开启；最终模型白名单、定价、配额和余额仍以每次真实调用为准。",
            allowed, result.reply.status)
        else ModelTestResult(false, missing.first().substringBefore('（'),
            missing.joinToString("；") + "。手机端没有可替代的官网对话 URL，因此不会发送必败请求或伪造回复。",
            allowed, result.reply.status)
    }

    suspend fun run(request: TurnRequest, onDelta: (suspend (String) -> Unit)? = null): TurnOutcome {
        // 每次 run 的供应商面投影从 null 起算：本轮没有供应商面失败就是 null，不留上一轮的旧投影。
        lastContractError = null
        return when (request.selection.source) {
            ModelSource.LOCAL_RULE -> TurnOutcome.Local(Brain.respond(model, request.userText))
            ModelSource.CUSTOM -> runCustom(request, onDelta)
            ModelSource.OFFICIAL -> runOfficial(request)
            ModelSource.DESKTOP -> runDesktop(request)
            ModelSource.LEGACY -> TurnOutcome.Failure("MODEL_UNKNOWN", "这条历史消息没有模型来源；请重新选择本机规则、自定义或桌面模型后再发送。")
        }
    }

    private suspend fun runCustom(request: TurnRequest, onDelta: (suspend (String) -> Unit)?): TurnOutcome {
        val selection = request.selection
        val stored = model.customModels.models.firstOrNull {
            it.id == selection.customId && it.ownerUserId == request.ownerUserId && it.enabled
        } ?: return TurnOutcome.Failure("CUSTOM_MODEL_MISSING", "所选自定义模型已删除、停用或不属于当前账户；未发送请求。")
        val secret = model.customModels.apiKey(stored)
        val apiKey = when (secret.status) {
            SecretReadStatus.OK -> secret.value
            // Keyless local servers are valid; a missing record is not an error.
            SecretReadStatus.MISSING -> ""
            SecretReadStatus.CORRUPT -> return TurnOutcome.Failure(
                "API_KEY_CORRUPT", "API Key 密文无法解密（CORRUPT）；请编辑重新输入 Key，未删除任何会话。",
                source = ModelSource.CUSTOM,
            )
            SecretReadStatus.UNAVAILABLE -> return TurnOutcome.Failure(
                "API_KEY_UNAVAILABLE", "AndroidKeyStore 当前不可用；请检查系统密钥库后重试。",
                source = ModelSource.CUSTOM,
            )
        }
        val headers = model.customModels.headersFor(stored)
        // 已收到的增量正文：即使本轮被取消/超时，也必须能原样带出去。
        val received = DeltaAccumulator()
        return try {
            val turn = withTimeout(75_000) {
                customClient.chatStreaming(stored, apiKey, headers, request.history, received, onDelta)
            }
            val billing = "自定义端点 · 供应商直接计费，不计入官网分类账单"
            when (turn) {
                is StreamTurn.Streamed -> TurnOutcome.Success(
                    text = turn.text,
                    source = ModelSource.CUSTOM,
                    modelId = stored.modelId,
                    requestId = turn.requestId,
                    detail = billing +
                        turn.model.takeIf { it.isNotBlank() }?.let { " · 返回模型 $it" }.orEmpty() +
                        if (turn.skippedFrames > 0) " · 跳过 ${turn.skippedFrames} 个无法解析的分片" else "",
                    streamed = true,
                )
                is StreamTurn.Replayed -> TurnOutcome.Success(
                    text = turn.completion.text,
                    source = ModelSource.CUSTOM,
                    modelId = stored.modelId,
                    requestId = turn.completion.requestId,
                    detail = billing +
                        turn.completion.model.takeIf { it.isNotBlank() }?.let { " · 返回模型 $it" }.orEmpty() +
                        " · " + ReplyDelivery.replayNote(turn.reason),
                    streamed = false,
                )
                is StreamTurn.Interrupted -> {
                    lastContractError = turn.contractError(PROVIDER_METHOD_CUSTOM_CHAT)
                    TurnOutcome.Interrupted(
                        text = turn.text,
                        code = turn.code,
                        message = interruptedMessage(turn),
                        accepted = true,
                        retryable = turn.retryable,
                        source = ModelSource.CUSTOM,
                        modelId = stored.modelId,
                        detail = "$billing · 增量输出中断，已保留已收到的正文",
                    )
                }
            }
        } catch (e: kotlinx.coroutines.TimeoutCancellationException) {
            val partial = received.snapshot()
            if (partial.isNotEmpty()) {
                lastContractError =
                    ErrorContract.classifyProviderStreamInterrupted("TIMEOUT", PROVIDER_METHOD_CUSTOM_CHAT)
                TurnOutcome.Interrupted(
                    text = partial,
                    code = "TIMEOUT",
                    message = "增量输出中断：自定义模型总等待超过 75 秒。已保留已收到的 ${partial.length} 个字符，" +
                        "未补写任何未收到的内容。上游已接受本轮，重试前请先核对，避免重复发送。",
                    accepted = true,
                    retryable = true,
                    source = ModelSource.CUSTOM,
                    modelId = stored.modelId,
                    detail = "自定义端点 · 增量输出中断，已保留已收到的正文",
                )
            } else {
                lastContractError =
                    ErrorContract.classifyProviderHttp(0, Http.TransportError.TIMEOUT, PROVIDER_METHOD_CUSTOM_CHAT)
                TurnOutcome.Failure("TIMEOUT", "自定义模型总等待超过 75 秒；未取得完整回复，可重试。", source = ModelSource.CUSTOM)
            }
        } catch (e: CancellationException) {
            throw e
        } catch (e: ModelClientError) {
            lastContractError = e.contractError(PROVIDER_METHOD_CUSTOM_CHAT)
            TurnOutcome.Failure(e.code, e.safeMessage, source = ModelSource.CUSTOM)
        } catch (e: Exception) {
            lastContractError =
                ErrorContract.classifyProviderHttp(0, Http.TransportError.NETWORK, PROVIDER_METHOD_CUSTOM_CHAT)
            TurnOutcome.Failure("NETWORK", "自定义模型调用失败；异常正文可能含端点信息，因此未回显。", source = ModelSource.CUSTOM)
        }
    }

    /** 中断文案必须同时给出原因、已保留多少、以及能不能重试。 */
    private fun interruptedMessage(turn: StreamTurn.Interrupted): String = buildString {
        append("增量输出中断：").append(turn.reason).append("。")
        append("已保留已收到的 ").append(turn.text.length).append(" 个字符，未补写任何未收到的内容。")
        append(
            if (turn.retryable) "上游已接受本轮并可能已计费，重试前请先核对，避免重复发送。"
            else "本轮不可直接重试，请先检查端点。",
        )
    }

    private suspend fun runOfficial(request: TurnRequest): TurnOutcome {
        val status = relayStatus()
        if (!status.ok) {
            lastContractError =
                ErrorContract.classifyProviderHttp(status.httpStatus, null, PROVIDER_METHOD_RELAY_STATUS)
            return TurnOutcome.Failure(status.code, status.message, source = ModelSource.OFFICIAL)
        }
        val allowed = status.discoveredModelIds
        if (allowed.isNotEmpty() && request.selection.modelId !in allowed) {
            lastContractError = ErrorContract.classifyProviderRequestRejected(PROVIDER_METHOD_RELAY_CHAT)
            return TurnOutcome.Failure("RELAY_MODEL_NOT_ALLOWED",
                "服务端 relay 白名单不包含 ${request.selection.modelId}；目录 allowed 不能覆盖 relay 白名单。",
                source = ModelSource.OFFICIAL)
        }
        val body = officialRelayBody(request.selection.modelId, request.history)
        val orgId = model.cloud.currentIdentity()?.selectedOrgId.orEmpty()
        val result = model.cloud.authorizedHttp(
            "/api/v1/relay/chat/completions", "POST", body, timeoutMs = 75_000, orgId = orgId,
        )
        val reply = result.reply
        if (!result.ok) {
            val code = OpenAiCompatible.providerCode(reply)
            lastContractError = ErrorContract.classifyProviderHttp(
                reply.status, reply.transportError, PROVIDER_METHOD_RELAY_CHAT, reply.retryAfterSeconds,
            )
            return TurnOutcome.Failure(
                code.ifBlank { "RELAY_HTTP_${reply.status}" },
                officialRelayFailureMessage(code, reply),
                source = ModelSource.OFFICIAL,
            )
        }
        return try {
            val completion = OpenAiCompatible.parseCompletion(reply)
            TurnOutcome.Success(completion.text, ModelSource.OFFICIAL, request.selection.modelId,
                completion.requestId, "官网 relay · 对话用量由服务端真实记录")
        } catch (e: ModelClientError) {
            lastContractError = e.contractError(PROVIDER_METHOD_RELAY_CHAT)
            TurnOutcome.Failure(e.code, e.safeMessage, source = ModelSource.OFFICIAL)
        }
    }

    private suspend fun runDesktop(request: TurnRequest): TurnOutcome {
        if (!request.selection.acknowledgeDesktopSwitch) {
            return TurnOutcome.Failure("DESKTOP_SWITCH_NOT_ACKNOWLEDGED",
                "尚未确认切换桌面活动模型；为避免改变桌面正在进行的工作，本轮未发送。", source = ModelSource.DESKTOP)
        }
        val activated = desktop.activateProfile(request.selection.customId)
        if (activated.isFailure) {
            // 激活失败的真实 code 必须原样带出：档位不足 / 方法不开放 / 令牌失效 / 不可达
            // 四种状态在对话里要能分开，塌缩成 DESKTOP_ACTIVATE_FAILED 就分不开了。
            val cause = activated.exceptionOrNull()
            return TurnOutcome.Failure(
                (cause as? DesktopRpcFailure)?.code ?: "DESKTOP_ACTIVATE_FAILED",
                cause?.message ?: "桌面模型激活失败；未发送。",
                source = ModelSource.DESKTOP,
            )
        }
        val result = desktop.sendAndWait(
            "android:${request.session.id}", request.userText, request.requestId, 180_000,
        )
        return when (result) {
            is DesktopTurnResult.Success -> if (result.text.isBlank()) {
                TurnOutcome.Failure("EMPTY_REPLY", "桌面完成事件没有正文；未写入伪造回复。", true, ModelSource.DESKTOP)
            } else TurnOutcome.Success(result.text, ModelSource.DESKTOP, request.selection.modelId,
                result.requestId, "桌面模型 · 经真实 chat.send；桌面活动档案已切换为 ${request.selection.displayName}")
            is DesktopTurnResult.Failure -> TurnOutcome.Failure(result.code, result.message, result.accepted, ModelSource.DESKTOP)
        }
    }
}

/**
 * Pure history mapper: only real prior user/assistant text, never action meta or
 * failed drafts. [replaceTrailingUser] is used by retry, where the original user
 * row is already persisted and must not be sent twice.
 */
fun buildModelHistory(
    session: Session,
    currentUserText: String,
    maxMessages: Int = 20,
    replaceTrailingUser: Boolean = false,
): List<ChatModelMessage> {
    val source = if (replaceTrailingUser && session.messages.lastOrNull()?.role == "user" &&
        session.messages.lastOrNull()?.text == currentUserText
    ) {
        session.messages.dropLast(1)
    } else {
        session.messages
    }
    val rows = source.filter { it.role == "user" || it.role == "assistant" }
        .takeLast(maxMessages)
        .map { ChatModelMessage(it.role, it.text) }
    return rows + ChatModelMessage("user", currentUserText)
}

fun currentOwnerUserId(model: AppModel): String =
    model.customModels.ownerKey(model.cloud.currentIdentity()?.userId)
