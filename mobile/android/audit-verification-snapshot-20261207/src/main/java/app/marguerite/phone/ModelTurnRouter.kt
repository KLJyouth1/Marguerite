package app.marguerite.phone

import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeout
import org.json.JSONArray
import org.json.JSONObject

/** Raw RPC frame read while waiting for a terminal desktop event. */
data class RpcEventFrame(val event: String, val payload: JVal.JObj)

/**
 * Extends the existing single RPC channel with an event waiter. Calls remain
 * serialized by GatewayRpc's invoke lock; waitForEvent must not be used while
 * holding that lock (it reads directly from the same channel after chat.send).
 */
class DesktopChatBridge(private val rpc: GatewayRpc) {
    suspend fun listModels(): Result<List<DesktopModel>> = withContext(Dispatchers.IO) {
        when (val result = rpc.invokeForModel("models.profiles.list", JVal.EMPTY_OBJ)) {
            is RpcResult.Ok -> {
                if (!result.payload.bool("ok", true)) {
                    return@withContext Result.failure(IllegalStateException(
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
                        capabilities = o.obj("effectiveCapabilities")?.fields?.keys?.toList() ?: emptyList(),
                    )
                }
                Result.success(rows)
            }
            is RpcResult.ServerError -> Result.failure(IllegalStateException("${result.code}: ${result.message}"))
            RpcResult.AuthRejected -> Result.failure(IllegalStateException("桌面 RPC 未授权：当前配对设备令牌不能驱动 /ws，需要桌面端开放受控 RPC 或签发网关主令牌。"))
            RpcResult.Unreachable -> Result.failure(IllegalStateException(rpc.statusText))
        }
    }

    suspend fun activateProfile(id: String): Result<Unit> = withContext(Dispatchers.IO) {
        when (val result = rpc.invokeForModel("models.profiles.set_active", JVal.obj("id" to JVal.str(id)))) {
            is RpcResult.Ok -> if (result.payload.bool("ok", true)) Result.success(Unit)
                else Result.failure(IllegalStateException(result.payload.str("error").ifBlank { "桌面端未确认模型激活" }))
            is RpcResult.ServerError -> Result.failure(IllegalStateException("${result.code}: ${result.message}"))
            RpcResult.AuthRejected -> Result.failure(IllegalStateException("桌面 RPC 未授权，无法切换模型。"))
            RpcResult.Unreachable -> Result.failure(IllegalStateException(rpc.statusText))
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
        val accepted = withContext(Dispatchers.IO) { rpc.invokeForModel("chat.send", params, 30_000) }
        when (accepted) {
            is RpcResult.ServerError -> return DesktopTurnResult.Failure(accepted.code, accepted.message, false)
            RpcResult.AuthRejected -> return DesktopTurnResult.Failure("UNAUTHORIZED", "桌面 RPC 未授权；未发送对话。", false)
            RpcResult.Unreachable -> return DesktopTurnResult.Failure("UNREACHABLE", rpc.statusText, false)
            is RpcResult.Ok -> {
                val taskId = accepted.payload.str("task_id").ifBlank { accepted.payload.str("taskId") }
                val actualSession = accepted.payload.str("sessionKey").ifBlank { sessionKey }
                val event = withContext(Dispatchers.IO) {
                    rpc.awaitTerminalEvent(actualSession, taskId, timeoutMs)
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

data class DesktopModel(
    val id: String,
    val label: String,
    val provider: String,
    val modelId: String,
    val kind: String,
    val active: Boolean,
    val capabilities: List<String>,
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
    ) : TurnOutcome()
    data class Failure(
        val code: String,
        val message: String,
        /** True only when desktop accepted a turn; retry must not blindly duplicate it. */
        val accepted: Boolean = false,
        val source: ModelSource = ModelSource.CUSTOM,
    ) : TurnOutcome()
}

class ModelTurnRouter(
    private val model: AppModel,
    private val rpc: GatewayRpc,
    private val openAi: OpenAiChatClient = OpenAiChatClient(),
) {
    private val desktop = DesktopChatBridge(rpc)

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

    suspend fun run(request: TurnRequest): TurnOutcome {
        return when (request.selection.source) {
            ModelSource.LOCAL_RULE -> TurnOutcome.Local(Brain.respond(
                model, request.userText, app.marguerite.phone.ui.WorkMode.entries.firstOrNull {
                    it.key == model.workMode.key
                } ?: app.marguerite.phone.ui.WorkMode.HOME,
            ))
            ModelSource.CUSTOM -> runCustom(request)
            ModelSource.OFFICIAL -> runOfficial(request)
            ModelSource.DESKTOP -> runDesktop(request)
            ModelSource.LEGACY -> TurnOutcome.Failure("MODEL_UNKNOWN", "这条历史消息没有模型来源；请重新选择本机规则、自定义或桌面模型后再发送。")
        }
    }

    private suspend fun runCustom(request: TurnRequest): TurnOutcome {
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
        return try {
            val completion = withTimeout(75_000) {
                openAi.chat(stored, apiKey, headers, request.history)
            }
            TurnOutcome.Success(
                completion.text, ModelSource.CUSTOM, stored.modelId,
                completion.requestId,
                "自定义端点 · 供应商直接计费，不计入官网分类账单" +
                    completion.model.takeIf { it.isNotBlank() }?.let { " · 返回模型 $it" }.orEmpty(),
            )
        } catch (e: kotlinx.coroutines.TimeoutCancellationException) {
            TurnOutcome.Failure("TIMEOUT", "自定义模型总等待超过 75 秒；未取得完整回复，可重试。", source = ModelSource.CUSTOM)
        } catch (e: CancellationException) {
            throw e
        } catch (e: ModelClientError) {
            TurnOutcome.Failure(e.code, e.safeMessage, source = ModelSource.CUSTOM)
        } catch (e: Exception) {
            TurnOutcome.Failure("NETWORK", "自定义模型调用失败；异常正文可能含端点信息，因此未回显。", source = ModelSource.CUSTOM)
        }
    }

    private suspend fun runOfficial(request: TurnRequest): TurnOutcome {
        val status = relayStatus()
        if (!status.ok) {
            return TurnOutcome.Failure(status.code, status.message, source = ModelSource.OFFICIAL)
        }
        val allowed = status.discoveredModelIds
        if (allowed.isNotEmpty() && request.selection.modelId !in allowed) {
            return TurnOutcome.Failure("RELAY_MODEL_NOT_ALLOWED",
                "服务端 relay 白名单不包含 ${request.selection.modelId}；目录 allowed 不能覆盖 relay 白名单。",
                source = ModelSource.OFFICIAL)
        }
        val body = JSONObject()
            .put("model", request.selection.modelId)
            .put("stream", false)
            .put("messages", JSONArray().also { a ->
                request.history.forEach { m -> a.put(JSONObject().put("role", m.role).put("content", m.content)) }
            })
        val orgId = model.cloud.currentIdentity()?.selectedOrgId.orEmpty()
        val result = model.cloud.authorizedHttp(
            "/api/v1/relay/chat/completions", "POST", body, timeoutMs = 75_000, orgId = orgId,
        )
        val reply = result.reply
        if (!result.ok) {
            val code = OpenAiCompatible.providerCode(reply)
            val classified = if (reply.status == 0) OpenAiCompatible.classify(reply, "官网 relay") else null
            val message = when {
                code == "RELAY_STREAM_UNSUPPORTED" -> "官网 relay 当前只支持非流式；APP 已使用非流式，但服务端仍拒绝。"
                code == "RELAY_MODEL_NOT_PRICED" -> "该模型尚未在官网 relay 定价，服务端拒绝调用；目录价格不等于 relay 积分定价。"
                code == "RELAY_QUOTA_THROTTLED" || code == "RELAY_DEGRADED_USE_BYOK" -> "官网配额/降级裁决未放行（$code）；请稍后重试或改用自定义端点。"
                code == "RELAY_MODEL_NOT_ALLOWED" -> "该模型不在 relay 真实调用白名单；目录 allowed 不代表可调用。"
                classified != null -> classified.safeMessage
                else -> "官网 relay 调用失败（HTTP ${reply.status}${if (code.isEmpty()) "" else ", $code"}）；未生成助手回复。"
            }
            return TurnOutcome.Failure(code.ifBlank { "RELAY_HTTP_${reply.status}" }, message, source = ModelSource.OFFICIAL)
        }
        return try {
            val completion = OpenAiCompatible.parseCompletion(reply)
            TurnOutcome.Success(completion.text, ModelSource.OFFICIAL, request.selection.modelId,
                completion.requestId, "官网 relay · 对话用量由服务端真实记录")
        } catch (e: ModelClientError) {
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
            return TurnOutcome.Failure(
                "DESKTOP_ACTIVATE_FAILED",
                activated.exceptionOrNull()?.message ?: "桌面模型激活失败；未发送。",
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
