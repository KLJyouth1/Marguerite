package app.marguerite.phone

import android.content.Context
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import java.io.OutputStream
import java.net.InetAddress
import java.net.ServerSocket
import java.nio.charset.StandardCharsets
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey

/**
 * 供应商面契约的**接线**取证：真 [ModelTurnRouter] + 真 [OpenAiChatClient] / [SseHttp]，
 * 上游是本机回环假服务（[LoopbackUpstream] / [LoopbackSseUpstream]），按真实请求计数。
 *
 * 钉的五件事：
 *  1. 自定义端点的上游 401/403 落 `PROVIDER_CREDENTIAL_REJECTED`，与设备令牌失效可区分，且不引导重新配对；
 *  2. 上游 429 是 `BACKOFF` 档，但对话回合**非幂等**，因此本轮只发一次请求（没有自动重发）；
 *  3. 上游 5xx / 不可达 / 形状不可识别 / 空正文各自落到自己的供应商条目；
 *  4. 增量流中断**保留已输出正文**，契约给出原因与可重试性，且不补发请求；
 *  5. 官网 relay 失败同样落供应商族（它的 401 是官网账号会话，不是设备令牌）。
 *
 * 夹具自身的错（没起监听 / 写帧失败）会体现在断言消息里，不把坏夹具当产品缺陷。
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class ProviderErrorWiringTest {

    private class Bridge : KeyBridge {
        private val keys = linkedMapOf<String, SecretKey>()
        override fun getOrCreate(alias: String): SecretKey = keys.getOrPut(alias) {
            KeyGenerator.getInstance("AES").apply { init(256) }.generateKey()
        }
        override fun delete(alias: String) { keys.remove(alias) }
    }

    private fun appModel(): AppModel {
        val context = RuntimeEnvironment.getApplication()
        val prefs = context.getSharedPreferences("provider-wiring-${System.nanoTime()}", Context.MODE_PRIVATE)
        return AppModel(prefs, PrivateStore(context, Bridge()))
    }

    private fun saveCustom(model: AppModel, port: Int): CustomModel {
        model.customModels.setRiskAcknowledged(true)
        return model.customModels.saveDraft(CustomModelDraft(
            displayName = "Provider upstream",
            baseUrl = "http://127.0.0.1:$port/v1",
            modelId = "m1",
            apiKey = "synthetic-key",
        ), "local").getOrThrow()
    }

    private fun request(session: Session, saved: CustomModel, text: String = "你好") = TurnRequest(
        session = session,
        userText = text,
        history = listOf(ChatModelMessage("user", text)),
        selection = ModelSelection(ModelSource.CUSTOM, "m1", saved.id, "Provider upstream"),
        ownerUserId = "local",
        requestId = "req-1",
    )

    private fun write(out: OutputStream, text: String) {
        out.write(text.toByteArray(StandardCharsets.UTF_8))
        out.flush()
    }

    private fun chunk(text: String): String =
        "data: {\"choices\":[{\"delta\":{\"content\":\"$text\"}}]}\n\n"

    /** 一次自定义回合的真实结果：outcome + 契约投影 + 上游真实收到的请求数。 */
    private data class Run(val outcome: TurnOutcome, val error: ContractError?, val requests: Int)

    private suspend fun runCustomAgainst(status: Int, body: String): Run {
        val upstream = LoopbackUpstream()
        upstream.responder = { LoopbackUpstream.Response(status, body) }
        return try {
            val model = appModel()
            val saved = saveCustom(model, upstream.port)
            val session = model.newSession("s")
            val outcome = model.modelRouter.run(request(session, saved))
            Run(outcome, model.modelRouter.lastContractError, upstream.requests.size)
        } finally { upstream.close() }
    }

    // ---------- 1. 供应商凭据 vs 设备令牌 ----------

    @Test fun customUpstream401ProjectsProviderCredentialAndNeverAsksForRepair() = runBlocking {
        val upstream = LoopbackUpstream()
        upstream.responder = {
            LoopbackUpstream.Response(401, """{"error":{"code":"invalid_api_key","message":"secret should not be echoed"}}""")
        }
        try {
            val model = appModel()
            val saved = saveCustom(model, upstream.port)
            val session = model.newSession("s")
            val outcome = model.modelRouter.run(request(session, saved))
            assertTrue(outcome is TurnOutcome.Failure)
            // 既有呈现口径一个字节没动。
            assertEquals("AUTH", (outcome as TurnOutcome.Failure).code)

            val error = model.modelRouter.lastContractError
            assertNotNull("供应商失败必须留下契约投影", error)
            assertEquals("PROVIDER_CREDENTIAL_REJECTED", error!!.code)
            assertEquals("PROVIDER_CREDENTIAL_REJECTED", error.reason)
            assertEquals(ErrorRetry.MANUAL, error.retry)
            assertNotEquals("供应商凭据不得引导重新配对", ErrorGuidance.REPAIR_PAIRING, error.guidance)

            // 与设备令牌失效可区分：码、reason、guidance 三者都不同。
            val device = ErrorContract.classifyRpc("chat.send", RpcResult.AuthRejected)!!
            assertEquals("AUTH_CREDENTIAL_REJECTED", device.code)
            assertEquals("DEVICE_CREDENTIAL_REJECTED", device.reason)
            assertNotEquals(device.code, error.code)
            assertNotEquals(device.reason, error.reason)
            assertEquals(ErrorGuidance.REPAIR_PAIRING, device.guidance)

            // 上游原文 / 供应商码不得进 metadata；网关来源的键不得出现。
            assertFalse(error.metadata.containsKey("gateway_code"))
            assertFalse(error.metadata.containsKey("gateway_retryable"))
            assertFalse(error.metadata.values.any { it.contains("invalid_api_key") || it.contains("secret should not be echoed") })
            assertEquals("401", error.metadata["http_status"])
            assertEquals("custom.chat", error.metadata["method"])

            // 供应商失败不得碰设备配对状态，也不得写任何会话行。
            assertFalse("供应商错误不得标记设备配对失效", model.desktop.pairingInvalid)
            assertEquals(RpcPhase.IDLE, model.rpc.phase)
            assertEquals(emptyList<Message>(), model.sessions.single().messages)
            assertEquals(1, upstream.requests.size)
        } finally { upstream.close() }
    }

    // ---------- 2. 429：BACKOFF 档，但非幂等回合只发一次 ----------

    @Test fun customUpstream429IsBackoffButTheNonIdempotentTurnIsNeverResent() = runBlocking {
        val run = runCustomAgainst(429, """{"error":{"code":"rate_limit_exceeded"}}""")
        assertTrue(run.outcome is TurnOutcome.Failure)
        assertEquals("RATE_LIMITED", (run.outcome as TurnOutcome.Failure).code)
        val error = run.error
        assertNotNull(error)
        assertEquals("PROVIDER_THROTTLED", error!!.code)
        assertEquals("PROVIDER_RATE_LIMIT_EXCEEDED", error.reason)
        assertEquals(ErrorRetry.BACKOFF, error.retry)
        assertTrue(ErrorRetryGate.autoRetryAllowed(error, idempotent = true))
        assertFalse(
            "供应商对话回合非幂等：429 即使是 BACKOFF 也不得自动重发",
            ErrorRetryGate.autoRetryAllowed(error, idempotent = false),
        )
        assertEquals("429", error.metadata["http_status"])
        assertEquals("本轮只发了一次请求（没有自动重发）", 1, run.requests)
    }

    // ---------- 3. 5xx / 不可达 / 形状 / 空正文 ----------

    @Test fun customUpstream5xxMapsToItsOwnProviderServerStates() = runBlocking {
        val internalError = runCustomAgainst(500, """{"error":{"code":"internal"}}""")
        assertEquals("SERVER", (internalError.outcome as TurnOutcome.Failure).code)
        assertEquals("PROVIDER_SERVER_ERROR", internalError.error!!.code)
        assertEquals("PROVIDER_INTERNAL_ERROR", internalError.error!!.reason)
        assertEquals(ErrorRetry.MANUAL, internalError.error!!.retry)

        val unavailableError = runCustomAgainst(503, """{"error":{"code":"overloaded"}}""")
        assertEquals("SERVER", (unavailableError.outcome as TurnOutcome.Failure).code)
        assertEquals("PROVIDER_UNAVAILABLE", unavailableError.error!!.code)
        assertEquals("PROVIDER_TEMPORARILY_UNAVAILABLE", unavailableError.error!!.reason)
        assertEquals(ErrorRetry.BACKOFF, unavailableError.error!!.retry)
        // 两个 5xx 状态必须可区分，不许塌缩成一条。
        assertNotEquals(internalError.error!!.code, unavailableError.error!!.code)
    }

    @Test fun customUpstreamUnreachableProjectsProviderTransportAndNeverAsksForRepair() = runBlocking {
        val probe = ServerSocket(0, 1, InetAddress.getByName("127.0.0.1"))
        val deadPort = probe.localPort
        probe.close()
        val model = appModel()
        val saved = saveCustom(model, deadPort)
        val session = model.newSession("s")
        val outcome = model.modelRouter.run(request(session, saved))
        assertTrue(outcome is TurnOutcome.Failure)
        val error = model.modelRouter.lastContractError
        assertNotNull("上游不可达必须留下契约投影", error)
        assertEquals("PROVIDER_UNREACHABLE", error!!.code)
        assertTrue("供应商族 reason：${error.reason}", error.reason.startsWith("PROVIDER_"))
        assertEquals(ErrorSurface.TRANSPORT, error.surface)
        assertNotEquals(ErrorGuidance.REPAIR_PAIRING, error.guidance)
        assertEquals(emptyList<Message>(), model.sessions.single().messages)
    }

    @Test fun unrecognizedUpstreamShapeProjectsProviderShapeAndIsNeverRetried() = runBlocking {
        val run = runCustomAgainst(200, "not-json-at-all")
        assertTrue(run.outcome is TurnOutcome.Failure)
        assertEquals("PROTOCOL", (run.outcome as TurnOutcome.Failure).code)
        val error = run.error!!
        assertEquals("PROVIDER_RESPONSE_SHAPE_UNRECOGNIZED", error.code)
        assertEquals(ErrorRetry.NEVER, error.retry)
        assertEquals(ErrorSurface.REQUEST, error.surface)
        // 与网关面同名字样必须不同码。
        assertNotEquals(ErrorContract.classifyGatewayCode("SHAPE_UNKNOWN").code, error.code)
    }

    @Test fun emptyUpstreamReplyProjectsProviderEmptyReply() = runBlocking {
        val upstream = LoopbackSseUpstream()
        upstream.responder = {
            LoopbackSseUpstream.Response(200, "text/event-stream") { out -> write(out, "data: [DONE]\n\n") }
        }
        try {
            val model = appModel()
            val saved = saveCustom(model, upstream.port)
            val session = model.newSession("s")
            val outcome = model.modelRouter.run(request(session, saved))
            assertTrue(outcome is TurnOutcome.Failure)
            assertEquals("EMPTY_REPLY", (outcome as TurnOutcome.Failure).code)
            val error = model.modelRouter.lastContractError!!
            assertEquals("PROVIDER_EMPTY_REPLY", error.code)
            assertEquals("PROVIDER_COMPLETED_WITHOUT_TEXT", error.reason)
            assertEquals(ErrorRetry.MANUAL, error.retry)
            assertEquals(ErrorGuidance.VERIFY_BEFORE_RESEND, error.guidance)
            assertEquals(ErrorSurface.TURN, error.surface)
            assertEquals(emptyList<Message>(), model.sessions.single().messages)
        } finally { upstream.close() }
    }

    // ---------- 4. 增量流中断：正文保留 + 原因 + 可重试性 ----------

    @Test fun sseInterruptionKeepsDeliveredTextAndProjectsAnInterruptedContract() = runBlocking {
        val upstream = LoopbackSseUpstream()
        upstream.responder = {
            LoopbackSseUpstream.Response(200, "text/event-stream", abortAfterWrite = true) { out ->
                write(out, chunk("前半段"))
                Thread.sleep(60)
                write(out, chunk("后半段"))
                Thread.sleep(300)
            }
        }
        try {
            val model = appModel()
            val saved = saveCustom(model, upstream.port)
            val session = model.newSession("s")
            val outcome = model.modelRouter.run(request(session, saved))
            assertTrue("硬断必须按中断处理，实际是 $outcome", outcome is TurnOutcome.Interrupted)
            val interrupted = outcome as TurnOutcome.Interrupted
            // 已输出的正文必须原样保留。
            assertTrue("已输出正文必须保留：${interrupted.text}", interrupted.text.isNotEmpty())
            assertTrue("已输出正文必须保留：${interrupted.text}", interrupted.text.startsWith("前半段"))
            assertTrue(interrupted.accepted)
            assertTrue(interrupted.retryable)

            val error = model.modelRouter.lastContractError
            assertNotNull("流中断必须留下契约投影", error)
            assertEquals("PROVIDER_STREAM_INTERRUPTED", error!!.code)
            assertTrue("供应商族中断原因：${error.reason}", error.reason.startsWith("PROVIDER_STREAM_"))
            assertEquals(ErrorRetry.MANUAL, error.retry)
            assertEquals(ErrorGuidance.VERIFY_BEFORE_RESEND, error.guidance)
            assertEquals(ErrorSurface.TURN, error.surface)
            assertNotEquals(ErrorGuidance.REPAIR_PAIRING, error.guidance)
            // 中断后绝不自动补发：上游只收到一次请求。
            assertEquals(1, upstream.requests.size)
        } finally { upstream.close() }
    }

    // ---------- 5. 官网 relay：401 是官网账号会话，不是设备令牌 ----------

    @Test fun officialRelayFailureProjectsProviderFamilyAndNeverAsksForRepair() = runBlocking {
        val model = appModel()
        val session = model.newSession("s")
        val outcome = model.modelRouter.run(TurnRequest(
            session = session,
            userText = "你好",
            history = listOf(ChatModelMessage("user", "你好")),
            selection = ModelSelection(ModelSource.OFFICIAL, "m1", "", "官网模型"),
            ownerUserId = "local",
            requestId = "req-1",
        ))
        assertTrue(outcome is TurnOutcome.Failure)
        val error = model.modelRouter.lastContractError
        assertNotNull("relay 失败必须留下供应商面契约投影", error)
        assertTrue("供应商族 code：${error!!.code}", error.code.startsWith("PROVIDER_"))
        assertNotNull(ErrorContract.entryOf(error.code, error.reason))
        assertNotEquals("官网 relay 的失败不得引导重新配对", ErrorGuidance.REPAIR_PAIRING, error.guidance)
        // 本机没有官网会话 → relay 状态探针以 401 拒绝：这是官网账号凭据，不是设备令牌。
        assertEquals("PROVIDER_CREDENTIAL_REJECTED", error.code)
        assertNotEquals(ErrorContract.classifyRpc("chat.send", RpcResult.AuthRejected)!!.code, error.code)
        assertFalse(model.desktop.pairingInvalid)
        assertEquals(emptyList<Message>(), model.sessions.single().messages)
    }
}
