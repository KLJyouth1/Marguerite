package app.marguerite.phone

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import java.nio.charset.StandardCharsets

/**
 * SSE 拒绝路径的 `Retry-After` 取证：真 [SseHttp.open] 打本机回环假上游（[LoopbackSseUpstream]）。
 *
 * 钉的三件事：
 *  1. 429 带 `Retry-After` 时拒绝结果带出真实秒数，契约 metadata 的冻结键 `retry_after_seconds` 被填上；
 *  2. 头缺失时保持为空，绝不编造数值；
 *  3. 头不是非负秒数（HTTP-date）时同样不猜。
 *
 * 投影只读：不重试、不自动重发（上游只收到一次请求），也不改任何流式 / 回退行为。
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class SseRetryAfterTest {

    private fun rejected(status: Int, headers: Map<String, String>): StreamOpen.Rejected {
        val upstream = LoopbackSseUpstream()
        upstream.responder = {
            LoopbackSseUpstream.Response(
                status = status,
                contentType = "application/json",
                headers = headers,
            ) { out ->
                out.write("""{"error":{"code":"rate_limit_exceeded"}}""".toByteArray(StandardCharsets.UTF_8))
                out.flush()
            }
        }
        return try {
            val opened = SseHttp.open(
                "http://127.0.0.1:${upstream.port}/v1/chat/completions",
                "unit-key",
                JSONObject().put("model", "m1").put("stream", true),
                5_000,
                emptyMap(),
            )
            assertTrue("非 event-stream 的拒绝响应必须走 Rejected，实际是 $opened", opened is StreamOpen.Rejected)
            assertEquals("拒绝路径不得重试或自动重发", 1, upstream.requests.size)
            opened as StreamOpen.Rejected
        } finally {
            upstream.close()
        }
    }

    @Test fun sseRejectionWithRetryAfterFillsTheFrozenMetadataKey() {
        val rejected = rejected(429, mapOf("Retry-After" to "30"))
        assertEquals(429, rejected.status)
        assertEquals("拒绝路径必须抓到真实的 Retry-After 秒数", 30L, rejected.retryAfterSeconds ?: -1L)

        val error = rejected.contractError("custom.chat")
        assertEquals("PROVIDER_THROTTLED", error.code)
        assertEquals("PROVIDER_RATE_LIMIT_EXCEEDED", error.reason)
        assertEquals(ErrorRetry.BACKOFF, error.retry)
        assertEquals("30", error.metadata["retry_after_seconds"])
        assertEquals("429", error.metadata["http_status"])
        assertEquals("custom.chat", error.metadata["method"])
        assertTrue("metadata 只能用冻结键", error.metadata.keys.all { it in ErrorContract.METADATA_KEYS })
        assertFalse("供应商面不得带网关来源的键", error.metadata.containsKey("gateway_code"))
        assertFalse("不得回显上游原文", error.metadata.values.any { it.contains("rate_limit_exceeded") })
        // 429 是 BACKOFF，但对话回合非幂等：投影不得因此放行自动重发。
        assertFalse(ErrorRetryGate.autoRetryAllowed(error, idempotent = false))
    }

    @Test fun sseRejectionWithoutRetryAfterLeavesMetadataEmpty() {
        val rejected = rejected(429, emptyMap())
        assertNull("头缺失时不得编造秒数", rejected.retryAfterSeconds)
        val error = rejected.contractError("custom.chat")
        assertFalse(
            "头缺失时 metadata 不得出现 retry_after_seconds",
            error.metadata.containsKey("retry_after_seconds"),
        )
        assertEquals("PROVIDER_THROTTLED", error.code)
    }

    @Test fun sseRejectionWithNonNumericRetryAfterIsNeverGuessed() {
        val rejected = rejected(429, mapOf("Retry-After" to "Wed, 21 Oct 2015 07:28:00 GMT"))
        assertNull("非秒数（HTTP-date）不得被猜成秒数", rejected.retryAfterSeconds)
        assertFalse(
            "猜出来的秒数不得进 metadata",
            rejected.contractError("custom.chat").metadata.containsKey("retry_after_seconds"),
        )
    }
}
