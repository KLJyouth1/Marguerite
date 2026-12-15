package app.marguerite.phone

import android.content.Context
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import java.nio.charset.StandardCharsets
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey

/**
 * SSE 429 的 `Retry-After` 在**生产路径**上的端到端取证：真 [ModelTurnRouter] + 真 [OpenAiChatClient] +
 * 真 [SseHttp]，上游是本机回环假服务（[LoopbackSseUpstream]），按真实请求计数。
 *
 * 钉的四件事：
 *  1. 429 带 `Retry-After: 30` 时，`router.lastContractError` 的冻结键 `retry_after_seconds` 必须是 30；
 *  2. 头缺失时该键保持为空，绝不编造；
 *  3. 头不是非负秒数（HTTP-date）时同样不猜；
 *  4. 投影只读：上游只收到一次请求（不重试、不自动重发），metadata 只用冻结键、不回显上游原文。
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class ProviderRetryAfterWiringTest {

    private class Bridge : KeyBridge {
        private val keys = linkedMapOf<String, SecretKey>()
        override fun getOrCreate(alias: String): SecretKey = keys.getOrPut(alias) {
            KeyGenerator.getInstance("AES").apply { init(256) }.generateKey()
        }
        override fun delete(alias: String) { keys.remove(alias) }
    }

    private fun appModel(): AppModel {
        val context = RuntimeEnvironment.getApplication()
        val prefs = context.getSharedPreferences("retry-after-wiring-${System.nanoTime()}", Context.MODE_PRIVATE)
        return AppModel(prefs, PrivateStore(context, Bridge()))
    }

    private fun saveCustom(model: AppModel, port: Int): CustomModel {
        model.customModels.setRiskAcknowledged(true)
        return model.customModels.saveDraft(CustomModelDraft(
            displayName = "Retry-After upstream",
            baseUrl = "http://127.0.0.1:$port/v1",
            modelId = "m1",
            apiKey = "synthetic-key",
        ), "local").getOrThrow()
    }

    private fun request(session: Session, saved: CustomModel, text: String = "你好") = TurnRequest(
        session = session,
        userText = text,
        history = listOf(ChatModelMessage("user", text)),
        selection = ModelSelection(ModelSource.CUSTOM, "m1", saved.id, "Retry-After upstream"),
        ownerUserId = "local",
        requestId = "req-1",
    )

    /** 一次自定义回合的真实结果：outcome + 路由留下的契约投影 + 上游真实收到的请求数。 */
    private data class Run(val outcome: TurnOutcome, val error: ContractError?, val requests: Int)

    private suspend fun runAgainst(status: Int, headers: Map<String, String>): Run {
        val upstream = LoopbackSseUpstream()
        upstream.responder = {
            LoopbackSseUpstream.Response(status, "application/json", headers) { out ->
                out.write(
                    """{"error":{"code":"rate_limit_exceeded","message":"upstream raw text"}}"""
                        .toByteArray(StandardCharsets.UTF_8),
                )
                out.flush()
            }
        }
        return try {
            val model = appModel()
            val saved = saveCustom(model, upstream.port)
            val session = model.newSession("s")
            val outcome = model.modelRouter.run(request(session, saved))
            Run(outcome, model.modelRouter.lastContractError, upstream.requests.size)
        } finally { upstream.close() }
    }

    @Test fun sse429RetryAfterReachesTheRoutersContractError() = runBlocking {
        val run = runAgainst(429, mapOf("Retry-After" to "30"))
        assertTrue("429 必须判失败，实际是 ${run.outcome}", run.outcome is TurnOutcome.Failure)
        // 既有呈现口径一个字节没动。
        assertEquals("RATE_LIMITED", (run.outcome as TurnOutcome.Failure).code)

        val error = run.error
        assertNotNull("生产路径必须留下契约投影", error)
        assertEquals("PROVIDER_THROTTLED", error!!.code)
        assertEquals("PROVIDER_RATE_LIMIT_EXCEEDED", error.reason)
        assertEquals(ErrorRetry.BACKOFF, error.retry)
        assertEquals(
            "生产路径上 429 的 Retry-After 必须落到冻结键 retry_after_seconds",
            "30",
            error.metadata["retry_after_seconds"],
        )
        assertEquals("429", error.metadata["http_status"])
        assertEquals("custom.chat", error.metadata["method"])
        assertTrue("metadata 只能用冻结键", error.metadata.keys.all { it in ErrorContract.METADATA_KEYS })
        assertFalse("供应商面不得带网关来源的键", error.metadata.containsKey("gateway_code"))
        assertFalse("供应商面不得带网关来源的键", error.metadata.containsKey("gateway_retryable"))
        assertFalse(
            "不得回显上游原文：${error.metadata}",
            error.metadata.values.any { it.contains("rate_limit_exceeded") || it.contains("upstream raw text") },
        )
        assertEquals("只读投影：本轮只发了一次请求（没有重试、没有自动重发）", 1, run.requests)
        // 429 是 BACKOFF，但对话回合非幂等：投影不得因此放行自动重发。
        assertFalse(ErrorRetryGate.autoRetryAllowed(error, idempotent = false))
    }

    @Test fun sse429WithoutRetryAfterLeavesTheKeyEmpty() = runBlocking {
        val run = runAgainst(429, emptyMap())
        assertTrue(run.outcome is TurnOutcome.Failure)
        val error = run.error
        assertNotNull("生产路径必须留下契约投影", error)
        assertEquals("PROVIDER_THROTTLED", error!!.code)
        assertFalse(
            "头缺失时不得编造秒数：${error.metadata}",
            error.metadata.containsKey("retry_after_seconds"),
        )
        assertEquals("429", error.metadata["http_status"])
        assertEquals(1, run.requests)
    }

    @Test fun sse429WithHttpDateRetryAfterIsNeverGuessed() = runBlocking {
        val run = runAgainst(429, mapOf("Retry-After" to "Wed, 21 Oct 2015 07:28:00 GMT"))
        assertTrue(run.outcome is TurnOutcome.Failure)
        val error = run.error
        assertNotNull("生产路径必须留下契约投影", error)
        assertEquals("PROVIDER_THROTTLED", error!!.code)
        assertFalse(
            "非秒数（HTTP-date）不得被猜成秒数：${error.metadata}",
            error.metadata.containsKey("retry_after_seconds"),
        )
        assertEquals(1, run.requests)
    }
}
