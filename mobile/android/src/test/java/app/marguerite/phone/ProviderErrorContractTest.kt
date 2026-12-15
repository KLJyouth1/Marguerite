package app.marguerite.phone

import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * 供应商面（自定义端点 / 官网 relay）错误契约的纯 JVM 用例（不起 Robolectric，不发任何真实请求）。
 *
 * 钉的五件事：
 *  1. 供应商面条目**逐字段冻结**，且与网关族 code / reason 互不相交；
 *  2. 供应商凭据（上游 401/403）与**设备令牌失效**可区分，且永不引导重新配对；
 *  3. 三档重试真实执行：只有 `BACKOFF` + 幂等读才重试；供应商对话回合**非幂等**，429 也不自动重发；
 *  4. metadata 只用冻结键，且永不回显上游原文 / 供应商码 / 响应体，也永不写网关来源的键；
 *  5. 增量流中断按真实中断码给出原因与可重试性，不认识的码不猜。
 */
class ProviderErrorContractTest {

    private val upperSnake = Regex("[A-Z][A-Z0-9_]*")

    private data class Row(
        val status: Int,
        val transport: Http.TransportError?,
        val code: String,
        val reason: String,
        val retry: ErrorRetry,
        val guidance: ErrorGuidance,
        val surface: ErrorSurface,
    )

    // ---------- 1. 冻结 ----------

    @Test fun providerEntriesAreFrozenFieldByField() {
        val expected = listOf(
            ContractEntry("PROVIDER_CREDENTIAL_REJECTED", "PROVIDER_CREDENTIAL_REJECTED", ErrorRetry.MANUAL, ErrorGuidance.REVIEW_REQUEST, ErrorSurface.CAPABILITY),
            ContractEntry("PROVIDER_THROTTLED", "PROVIDER_RATE_LIMIT_EXCEEDED", ErrorRetry.BACKOFF, ErrorGuidance.WAIT_AND_RETRY, ErrorSurface.REQUEST),
            ContractEntry("PROVIDER_QUOTA_EXHAUSTED", "PROVIDER_QUOTA_EXHAUSTED", ErrorRetry.MANUAL, ErrorGuidance.REVIEW_REQUEST, ErrorSurface.REQUEST),
            ContractEntry("PROVIDER_REQUEST_REJECTED", "PROVIDER_REQUEST_PARAMETERS_INVALID", ErrorRetry.NEVER, ErrorGuidance.REVIEW_REQUEST, ErrorSurface.REQUEST),
            ContractEntry("PROVIDER_UNAVAILABLE", "PROVIDER_TEMPORARILY_UNAVAILABLE", ErrorRetry.BACKOFF, ErrorGuidance.WAIT_AND_RETRY, ErrorSurface.REQUEST),
            ContractEntry("PROVIDER_SERVER_ERROR", "PROVIDER_INTERNAL_ERROR", ErrorRetry.MANUAL, ErrorGuidance.WAIT_AND_RETRY, ErrorSurface.REQUEST),
            ContractEntry("PROVIDER_UNREACHABLE", "PROVIDER_CONNECT_REFUSED", ErrorRetry.BACKOFF, ErrorGuidance.WAIT_AND_RETRY, ErrorSurface.TRANSPORT),
            ContractEntry("PROVIDER_UNREACHABLE", "PROVIDER_TIMEOUT", ErrorRetry.BACKOFF, ErrorGuidance.WAIT_AND_RETRY, ErrorSurface.TRANSPORT),
            ContractEntry("PROVIDER_UNREACHABLE", "PROVIDER_NETWORK_FAILURE", ErrorRetry.BACKOFF, ErrorGuidance.WAIT_AND_RETRY, ErrorSurface.TRANSPORT),
            ContractEntry("PROVIDER_UNREACHABLE", "PROVIDER_DNS_FAILURE", ErrorRetry.MANUAL, ErrorGuidance.REVIEW_REQUEST, ErrorSurface.TRANSPORT),
            ContractEntry("PROVIDER_UNREACHABLE", "PROVIDER_TLS_FAILURE", ErrorRetry.MANUAL, ErrorGuidance.REVIEW_REQUEST, ErrorSurface.TRANSPORT),
            ContractEntry("PROVIDER_UNREACHABLE", "PROVIDER_ADDRESS_INVALID", ErrorRetry.NEVER, ErrorGuidance.REVIEW_REQUEST, ErrorSurface.TRANSPORT),
            ContractEntry("PROVIDER_RESPONSE_SHAPE_UNRECOGNIZED", "PROVIDER_RESPONSE_SHAPE_UNRECOGNIZED", ErrorRetry.NEVER, ErrorGuidance.REVIEW_REQUEST, ErrorSurface.REQUEST),
            ContractEntry("PROVIDER_EMPTY_REPLY", "PROVIDER_COMPLETED_WITHOUT_TEXT", ErrorRetry.MANUAL, ErrorGuidance.VERIFY_BEFORE_RESEND, ErrorSurface.TURN),
            ContractEntry("PROVIDER_STREAM_INTERRUPTED", "PROVIDER_STREAM_TRUNCATED", ErrorRetry.MANUAL, ErrorGuidance.VERIFY_BEFORE_RESEND, ErrorSurface.TURN),
            ContractEntry("PROVIDER_STREAM_INTERRUPTED", "PROVIDER_STREAM_TRANSPORT_BROKEN", ErrorRetry.MANUAL, ErrorGuidance.VERIFY_BEFORE_RESEND, ErrorSurface.TURN),
            ContractEntry("PROVIDER_STREAM_INTERRUPTED", "PROVIDER_STREAM_PROTOCOL_VIOLATION", ErrorRetry.MANUAL, ErrorGuidance.VERIFY_BEFORE_RESEND, ErrorSurface.TURN),
            ContractEntry("PROVIDER_STREAM_INTERRUPTED", "PROVIDER_STREAM_TIMEOUT", ErrorRetry.MANUAL, ErrorGuidance.VERIFY_BEFORE_RESEND, ErrorSurface.TURN),
            ContractEntry("PROVIDER_ERROR_UNCLASSIFIED", "PROVIDER_ERROR_UNCLASSIFIED", ErrorRetry.NEVER, ErrorGuidance.REVIEW_REQUEST, ErrorSurface.REQUEST),
        )
        assertEquals("供应商面条目必须逐字段冻结（顺序与内容）", expected, ErrorContract.ENTRIES.drop(22))
        expected.forEach { e ->
            assertTrue("code 必须是 UPPER_SNAKE_CASE：${e.code}", e.code.matches(upperSnake))
            assertTrue("reason 必须是 UPPER_SNAKE_CASE：${e.reason}", e.reason.matches(upperSnake))
            assertTrue("供应商族 code 必须自带前缀：${e.code}", e.code.startsWith("PROVIDER_"))
            assertTrue("供应商族 reason 必须自带前缀：${e.reason}", e.reason.startsWith("PROVIDER_"))
            assertNotEquals("每条契约都必须给出下一步：${e.code}", ErrorGuidance.NONE, e.guidance)
            assertNotEquals("供应商错误永不引导重新配对：${e.code}", ErrorGuidance.REPAIR_PAIRING, e.guidance)
            assertNotEquals("供应商面不参与资源面坍缩：${e.code}", ErrorSurface.RESOURCE_ACCESS, e.surface)
            assertNotNull(ErrorContract.entryOf(e.code, e.reason))
        }
        assertEquals(11, expected.map { it.code }.distinct().size)
        assertEquals(19, expected.map { it.reason }.distinct().size)
    }

    // ---------- 2. 供应商凭据 vs 设备令牌 ----------

    @Test fun providerCredentialIsDistinguishableFromDeviceTokenAndNeverAsksForRepair() {
        val provider401 = ErrorContract.classifyProviderHttp(401, null, "custom.chat")
        val provider403 = ErrorContract.classifyProviderHttp(403, null, "custom.chat")
        val device = ErrorContract.classifyRpc("chat.send", RpcResult.AuthRejected)!!

        assertEquals("PROVIDER_CREDENTIAL_REJECTED", provider401.code)
        assertEquals("PROVIDER_CREDENTIAL_REJECTED", provider401.reason)
        assertEquals(ErrorRetry.MANUAL, provider401.retry)
        // 上游 401 与 403 是同一个供应商凭据判决（metadata 只如实记下真实状态码）。
        assertEquals(
            "上游 401 与 403 是同一个供应商凭据判决",
            provider401.copy(metadata = emptyMap()),
            provider403.copy(metadata = emptyMap()),
        )
        assertEquals("401", provider401.metadata["http_status"])
        assertEquals("403", provider403.metadata["http_status"])

        // 两类凭据必须可区分：码、reason、guidance 三者都不同。
        assertEquals("AUTH_CREDENTIAL_REJECTED", device.code)
        assertEquals("DEVICE_CREDENTIAL_REJECTED", device.reason)
        assertNotEquals(device.code, provider401.code)
        assertNotEquals(device.reason, provider401.reason)
        assertEquals(ErrorGuidance.REPAIR_PAIRING, device.guidance)
        assertNotEquals("供应商凭据不得引导重新配对", ErrorGuidance.REPAIR_PAIRING, provider401.guidance)

        // 供应商面不得带网关来源的键。
        assertFalse(provider401.metadata.containsKey("gateway_code"))
        assertFalse(provider401.metadata.containsKey("gateway_retryable"))
        assertEquals("401", provider401.metadata["http_status"])
        assertEquals("custom.chat", provider401.metadata["method"])
    }

    // ---------- 3. HTTP / 传输层表 ----------

    @Test fun providerHttpAndTransportMapToFrozenEntries() {
        val table = listOf(
            Row(0, Http.TransportError.CONNECT_REFUSED, "PROVIDER_UNREACHABLE", "PROVIDER_CONNECT_REFUSED", ErrorRetry.BACKOFF, ErrorGuidance.WAIT_AND_RETRY, ErrorSurface.TRANSPORT),
            Row(0, Http.TransportError.TIMEOUT, "PROVIDER_UNREACHABLE", "PROVIDER_TIMEOUT", ErrorRetry.BACKOFF, ErrorGuidance.WAIT_AND_RETRY, ErrorSurface.TRANSPORT),
            Row(0, Http.TransportError.NETWORK, "PROVIDER_UNREACHABLE", "PROVIDER_NETWORK_FAILURE", ErrorRetry.BACKOFF, ErrorGuidance.WAIT_AND_RETRY, ErrorSurface.TRANSPORT),
            Row(0, null, "PROVIDER_UNREACHABLE", "PROVIDER_NETWORK_FAILURE", ErrorRetry.BACKOFF, ErrorGuidance.WAIT_AND_RETRY, ErrorSurface.TRANSPORT),
            Row(0, Http.TransportError.DNS, "PROVIDER_UNREACHABLE", "PROVIDER_DNS_FAILURE", ErrorRetry.MANUAL, ErrorGuidance.REVIEW_REQUEST, ErrorSurface.TRANSPORT),
            Row(0, Http.TransportError.TLS, "PROVIDER_UNREACHABLE", "PROVIDER_TLS_FAILURE", ErrorRetry.MANUAL, ErrorGuidance.REVIEW_REQUEST, ErrorSurface.TRANSPORT),
            Row(0, Http.TransportError.BAD_URL, "PROVIDER_UNREACHABLE", "PROVIDER_ADDRESS_INVALID", ErrorRetry.NEVER, ErrorGuidance.REVIEW_REQUEST, ErrorSurface.TRANSPORT),
            Row(401, null, "PROVIDER_CREDENTIAL_REJECTED", "PROVIDER_CREDENTIAL_REJECTED", ErrorRetry.MANUAL, ErrorGuidance.REVIEW_REQUEST, ErrorSurface.CAPABILITY),
            Row(403, null, "PROVIDER_CREDENTIAL_REJECTED", "PROVIDER_CREDENTIAL_REJECTED", ErrorRetry.MANUAL, ErrorGuidance.REVIEW_REQUEST, ErrorSurface.CAPABILITY),
            Row(402, null, "PROVIDER_QUOTA_EXHAUSTED", "PROVIDER_QUOTA_EXHAUSTED", ErrorRetry.MANUAL, ErrorGuidance.REVIEW_REQUEST, ErrorSurface.REQUEST),
            Row(429, null, "PROVIDER_THROTTLED", "PROVIDER_RATE_LIMIT_EXCEEDED", ErrorRetry.BACKOFF, ErrorGuidance.WAIT_AND_RETRY, ErrorSurface.REQUEST),
            Row(400, null, "PROVIDER_REQUEST_REJECTED", "PROVIDER_REQUEST_PARAMETERS_INVALID", ErrorRetry.NEVER, ErrorGuidance.REVIEW_REQUEST, ErrorSurface.REQUEST),
            Row(404, null, "PROVIDER_REQUEST_REJECTED", "PROVIDER_REQUEST_PARAMETERS_INVALID", ErrorRetry.NEVER, ErrorGuidance.REVIEW_REQUEST, ErrorSurface.REQUEST),
            Row(422, null, "PROVIDER_REQUEST_REJECTED", "PROVIDER_REQUEST_PARAMETERS_INVALID", ErrorRetry.NEVER, ErrorGuidance.REVIEW_REQUEST, ErrorSurface.REQUEST),
            Row(418, null, "PROVIDER_REQUEST_REJECTED", "PROVIDER_REQUEST_PARAMETERS_INVALID", ErrorRetry.NEVER, ErrorGuidance.REVIEW_REQUEST, ErrorSurface.REQUEST),
            Row(302, null, "PROVIDER_REQUEST_REJECTED", "PROVIDER_REQUEST_PARAMETERS_INVALID", ErrorRetry.NEVER, ErrorGuidance.REVIEW_REQUEST, ErrorSurface.REQUEST),
            Row(500, null, "PROVIDER_SERVER_ERROR", "PROVIDER_INTERNAL_ERROR", ErrorRetry.MANUAL, ErrorGuidance.WAIT_AND_RETRY, ErrorSurface.REQUEST),
            Row(501, null, "PROVIDER_SERVER_ERROR", "PROVIDER_INTERNAL_ERROR", ErrorRetry.MANUAL, ErrorGuidance.WAIT_AND_RETRY, ErrorSurface.REQUEST),
            Row(502, null, "PROVIDER_UNAVAILABLE", "PROVIDER_TEMPORARILY_UNAVAILABLE", ErrorRetry.BACKOFF, ErrorGuidance.WAIT_AND_RETRY, ErrorSurface.REQUEST),
            Row(503, null, "PROVIDER_UNAVAILABLE", "PROVIDER_TEMPORARILY_UNAVAILABLE", ErrorRetry.BACKOFF, ErrorGuidance.WAIT_AND_RETRY, ErrorSurface.REQUEST),
            Row(504, null, "PROVIDER_UNAVAILABLE", "PROVIDER_TEMPORARILY_UNAVAILABLE", ErrorRetry.BACKOFF, ErrorGuidance.WAIT_AND_RETRY, ErrorSurface.REQUEST),
            Row(200, null, "PROVIDER_ERROR_UNCLASSIFIED", "PROVIDER_ERROR_UNCLASSIFIED", ErrorRetry.NEVER, ErrorGuidance.REVIEW_REQUEST, ErrorSurface.REQUEST),
        )
        table.forEach { r ->
            val error = ErrorContract.classifyProviderHttp(r.status, r.transport, "custom.chat")
            val tag = "上游 ${r.status}/${r.transport}"
            assertEquals("$tag 的 code", r.code, error.code)
            assertEquals("$tag 的 reason", r.reason, error.reason)
            assertEquals("$tag 的 retry", r.retry, error.retry)
            assertEquals("$tag 的 guidance", r.guidance, error.guidance)
            assertEquals("$tag 的 surface", r.surface, error.surface)
            assertNotNull(ErrorContract.entryOf(error.code, error.reason))
            assertNotEquals("供应商错误永不引导重新配对：$tag", ErrorGuidance.REPAIR_PAIRING, error.guidance)
        }
        // 传输层不许塌缩成一句「网络异常」：六种传输失败必须给出六个不同的 reason。
        val transportReasons = listOf(
            Http.TransportError.CONNECT_REFUSED, Http.TransportError.TIMEOUT, Http.TransportError.DNS,
            Http.TransportError.TLS, Http.TransportError.BAD_URL, Http.TransportError.NETWORK,
        ).map { ErrorContract.classifyProviderHttp(0, it, "custom.chat").reason }
        assertEquals(6, transportReasons.distinct().size)
        // 429 的 Retry-After 只进 metadata，不得改变档位。
        val throttled = ErrorContract.classifyProviderHttp(429, null, "custom.chat", retryAfterSeconds = 30)
        assertEquals("30", throttled.metadata["retry_after_seconds"])
        assertEquals(ErrorRetry.BACKOFF, throttled.retry)
        // 2xx 不是 HTTP 失败：落到这里就是「认不出来」，永不猜成可重试。
        assertEquals(ErrorRetry.NEVER, ErrorContract.classifyProviderHttp(200, null, "custom.chat").retry)
    }

    // ---------- 4. 形状 / 空正文 / 请求被拒 / 未分类 ----------

    @Test fun shapeEmptyRequestAndUnclassifiedAreFrozenAndNeverRetried() {
        val shape = ErrorContract.classifyProviderShape("custom.chat")
        assertEquals("PROVIDER_RESPONSE_SHAPE_UNRECOGNIZED", shape.code)
        assertEquals("PROVIDER_RESPONSE_SHAPE_UNRECOGNIZED", shape.reason)
        assertEquals(ErrorRetry.NEVER, shape.retry)
        assertEquals(ErrorSurface.REQUEST, shape.surface)

        val empty = ErrorContract.classifyProviderEmptyReply("custom.chat")
        assertEquals("PROVIDER_EMPTY_REPLY", empty.code)
        assertEquals("PROVIDER_COMPLETED_WITHOUT_TEXT", empty.reason)
        assertEquals(ErrorRetry.MANUAL, empty.retry)
        assertEquals(ErrorGuidance.VERIFY_BEFORE_RESEND, empty.guidance)
        assertEquals(ErrorSurface.TURN, empty.surface)

        val rejected = ErrorContract.classifyProviderRequestRejected("relay.chat")
        assertEquals("PROVIDER_REQUEST_REJECTED", rejected.code)
        assertEquals(ErrorRetry.NEVER, rejected.retry)
        assertEquals("relay.chat", rejected.metadata["method"])

        val unknown = ErrorContract.classifyProviderUnclassified("relay.chat")
        assertEquals("PROVIDER_ERROR_UNCLASSIFIED", unknown.code)
        assertEquals(ErrorRetry.NEVER, unknown.retry)
        assertEquals("认不出来的东西绝不猜成可自动重试", ErrorRetry.NEVER, unknown.retry)

        // 形状不可识别与网关面同名字样必须不同码：两族永不共用 code。
        assertNotEquals(
            ErrorContract.classifyGatewayCode("SHAPE_UNKNOWN").code,
            shape.code,
        )
    }

    // ---------- 5. 增量流中断 ----------

    @Test fun streamInterruptionKeepsItsRealCauseAndUnknownCodesAreNeverGuessed() {
        val truncated = ErrorContract.classifyProviderStreamInterrupted("STREAM_TRUNCATED", "custom.chat")
        val transport = ErrorContract.classifyProviderStreamInterrupted("STREAM_INTERRUPTED", "custom.chat")
        val protocol = ErrorContract.classifyProviderStreamInterrupted("STREAM_PROTOCOL", "custom.chat")
        val timeout = ErrorContract.classifyProviderStreamInterrupted("TIMEOUT", "custom.chat")
        val known = listOf(truncated, transport, protocol, timeout)

        assertEquals("PROVIDER_STREAM_TRUNCATED", truncated.reason)
        assertEquals("PROVIDER_STREAM_TRANSPORT_BROKEN", transport.reason)
        assertEquals("PROVIDER_STREAM_PROTOCOL_VIOLATION", protocol.reason)
        assertEquals("PROVIDER_STREAM_TIMEOUT", timeout.reason)
        assertEquals("四种中断原因必须互不相同", 4, known.map { it.reason }.distinct().size)
        known.forEach { error ->
            assertEquals("PROVIDER_STREAM_INTERRUPTED", error.code)
            // 上游可能已接受并计费：绝不自动重发，重发前先核对。
            assertEquals(ErrorRetry.MANUAL, error.retry)
            assertEquals(ErrorGuidance.VERIFY_BEFORE_RESEND, error.guidance)
            assertEquals(ErrorSurface.TURN, error.surface)
            assertNotEquals(ErrorGuidance.REPAIR_PAIRING, error.guidance)
        }

        val unknown = ErrorContract.classifyProviderStreamInterrupted("SOMETHING_BRAND_NEW", "custom.chat")
        assertEquals("不认识的流中断码不猜", "PROVIDER_ERROR_UNCLASSIFIED", unknown.code)
        assertEquals(ErrorRetry.NEVER, unknown.retry)

        // 大小写与空白不影响判决。
        assertEquals(truncated.reason, ErrorContract.classifyProviderStreamInterrupted("  stream_truncated ", "custom.chat").reason)

        // 投影不改流式行为：已输出正文与既有字段原样保留。
        val turn = StreamTurn.Interrupted("已收到的正文", "STREAM_TRUNCATED", "增量流没有收到结束标记就结束了", true)
        val projected = turn.contractError("custom.chat")
        assertEquals("PROVIDER_STREAM_INTERRUPTED", projected.code)
        assertEquals("PROVIDER_STREAM_TRUNCATED", projected.reason)
        assertEquals(ErrorRetry.MANUAL, projected.retry)
        assertEquals("已收到的正文", turn.text)
        assertTrue(turn.retryable)
    }

    // ---------- 6. 重试三档真实执行 ----------

    @Test fun onlyBackoffProviderErrorsOnIdempotentReadsAreRetried() = runBlocking {
        val throttled = ErrorContract.classifyProviderHttp(429, null, "custom.chat", retryAfterSeconds = 30)
        assertEquals(ErrorRetry.BACKOFF, throttled.retry)
        assertTrue(ErrorRetryGate.autoRetryAllowed(throttled, idempotent = true))
        assertFalse(
            "供应商对话回合非幂等：即使 429 是 BACKOFF 也不得自动重发",
            ErrorRetryGate.autoRetryAllowed(throttled, idempotent = false),
        )

        // 幂等读（如 /models 连接测试）才退避重试到 maxAttempts。
        var readAttempts = 0
        val readSleeps = ArrayList<Long>()
        ErrorRetryGate.run(
            idempotent = true,
            maxAttempts = 3,
            sleep = { readSleeps += it },
            classify = { throttled },
            attempt = { readAttempts++; "429" },
        )
        assertEquals(3, readAttempts)
        assertEquals(listOf(200L, 400L), readSleeps)

        // 非幂等回合：只发一次，且一次都不等。
        var turnAttempts = 0
        val turnSleeps = ArrayList<Long>()
        ErrorRetryGate.run(
            idempotent = false,
            maxAttempts = 3,
            sleep = { turnSleeps += it },
            classify = { throttled },
            attempt = { turnAttempts++; "429" },
        )
        assertEquals("非幂等回合不得自动重发", 1, turnAttempts)
        assertTrue(turnSleeps.isEmpty())

        // NEVER：请求被拒 / 形状不可识别 / 地址无效 —— 幂等读也不重试。
        listOf(
            ErrorContract.classifyProviderRequestRejected("custom.chat"),
            ErrorContract.classifyProviderShape("custom.chat"),
            ErrorContract.classifyProviderUnclassified("custom.chat"),
            ErrorContract.classifyProviderHttp(0, Http.TransportError.BAD_URL, "custom.chat"),
        ).forEach { never ->
            assertEquals(ErrorRetry.NEVER, never.retry)
            assertFalse(ErrorRetryGate.autoRetryAllowed(never, idempotent = true))
            var attempts = 0
            val sleeps = ArrayList<Long>()
            ErrorRetryGate.run(
                idempotent = true,
                maxAttempts = 3,
                sleep = { sleeps += it },
                classify = { never },
                attempt = { attempts++; "x" },
            )
            assertEquals("${never.reason} 不得重试", 1, attempts)
            assertTrue(sleeps.isEmpty())
        }

        // MANUAL：凭据 / 配额 / 空正文 / 流中断 —— 不重试且必带引导。
        listOf(
            ErrorContract.classifyProviderHttp(401, null, "custom.chat"),
            ErrorContract.classifyProviderHttp(402, null, "custom.chat"),
            ErrorContract.classifyProviderHttp(500, null, "custom.chat"),
            ErrorContract.classifyProviderEmptyReply("custom.chat"),
            ErrorContract.classifyProviderStreamInterrupted("STREAM_TRUNCATED", "custom.chat"),
        ).forEach { manual ->
            assertEquals(ErrorRetry.MANUAL, manual.retry)
            assertTrue(ErrorRetryGate.requiresUserAction(manual))
            assertFalse(ErrorRetryGate.autoRetryAllowed(manual, idempotent = true))
            assertNotEquals(ErrorGuidance.NONE, manual.guidance)
            var attempts = 0
            ErrorRetryGate.run(
                idempotent = true,
                maxAttempts = 3,
                sleep = {},
                classify = { manual },
                attempt = { attempts++; "x" },
            )
            assertEquals("${manual.reason} 不得自动重试", 1, attempts)
        }
    }

    // ---------- 7. metadata 纪律 ----------

    @Test fun providerMetadataStaysInsideTheFrozenKeySetAndNeverEchoesUpstream() {
        val upstreamText = "上游原文：sk-live-SECRET 不得回显，请检查你的 API Key"
        val samples = listOf(
            ErrorContract.classifyProviderHttp(401, null, "custom.chat"),
            ErrorContract.classifyProviderHttp(403, null, "relay.chat"),
            ErrorContract.classifyProviderHttp(429, null, "custom.chat", retryAfterSeconds = 30),
            ErrorContract.classifyProviderHttp(500, null, "custom.chat"),
            ErrorContract.classifyProviderHttp(0, Http.TransportError.DNS, "custom.chat"),
            ErrorContract.classifyProviderShape("custom.chat"),
            ErrorContract.classifyProviderEmptyReply("custom.chat"),
            ErrorContract.classifyProviderRequestRejected("relay.chat"),
            ErrorContract.classifyProviderStreamInterrupted("STREAM_INTERRUPTED", "custom.chat"),
            ErrorContract.classifyProviderUnclassified("relay.status"),
            ModelClientError.Unauthorized(401).contractError("custom.chat"),
            ModelClientError.Quota("insufficient_quota").contractError("custom.chat"),
        )
        val cjk = Regex("[\\u4e00-\\u9fff]")
        samples.forEach { error ->
            assertTrue(
                "${error.code} 的 metadata 键必须在冻结集合内",
                error.metadata.keys.all { it in ErrorContract.METADATA_KEYS },
            )
            // 网关来源的键永不出现在供应商面：两族不混。
            assertFalse("${error.code} 不得带 gateway_code", error.metadata.containsKey("gateway_code"))
            assertFalse("${error.code} 不得带 gateway_retryable", error.metadata.containsKey("gateway_retryable"))
            error.metadata.forEach { (key, value) ->
                assertFalse("$key 不得含 UI 文案：$value", cjk.containsMatchIn(value))
                assertFalse("$key 不得回显上游原文：$value", value.contains(upstreamText))
                assertFalse("$key 不得含密钥前缀：$value", value.contains("sk-"))
                assertFalse("$key 不得含凭据字样：$value", value.contains("token", ignoreCase = true))
                assertFalse("$key 不得回显供应商码：$value", value.contains("insufficient_quota"))
            }
            assertNotNull(ErrorContract.entryOf(error.code, error.reason))
            assertNotEquals(ErrorGuidance.REPAIR_PAIRING, error.guidance)
        }
    }

    // ---------- 8. 既有客户端错误码 → 契约（不改既有 code） ----------

    @Test fun clientErrorsProjectOntoProviderEntriesWithoutChangingTheirOwnCodes() {
        val table = listOf(
            ModelClientError.Unauthorized(401) to "PROVIDER_CREDENTIAL_REJECTED",
            ModelClientError.Unauthorized(403) to "PROVIDER_CREDENTIAL_REJECTED",
            ModelClientError.RateLimited(30L) to "PROVIDER_THROTTLED",
            ModelClientError.Quota("insufficient_quota") to "PROVIDER_QUOTA_EXHAUSTED",
            ModelClientError.NotFound(404, "模型") to "PROVIDER_REQUEST_REJECTED",
            ModelClientError.BadRequest(422, "context_length_exceeded") to "PROVIDER_REQUEST_REJECTED",
            ModelClientError.Server(500, "internal") to "PROVIDER_SERVER_ERROR",
            ModelClientError.Server(503, "overloaded") to "PROVIDER_UNAVAILABLE",
            ModelClientError.Protocol() to "PROVIDER_RESPONSE_SHAPE_UNRECOGNIZED",
            ModelClientError.EmptyReply() to "PROVIDER_EMPTY_REPLY",
            ModelClientError.Timeout to "PROVIDER_UNREACHABLE",
            ModelClientError.Dns to "PROVIDER_UNREACHABLE",
            ModelClientError.Tls to "PROVIDER_UNREACHABLE",
            ModelClientError.InvalidUrl() to "PROVIDER_UNREACHABLE",
            ModelClientError.Network to "PROVIDER_UNREACHABLE",
            ModelClientError.Redirect to "PROVIDER_REQUEST_REJECTED",
            ModelClientError.Cancelled() to "PROVIDER_ERROR_UNCLASSIFIED",
            ModelClientError.Unknown(418, "teapot") to "PROVIDER_REQUEST_REJECTED",
        )
        table.forEach { (error, code) ->
            val projected = error.contractError("custom.chat")
            assertEquals("客户端错误 ${error.code} 的契约 code", code, projected.code)
            assertNotNull(ErrorContract.entryOf(projected.code, projected.reason))
            assertNotEquals("供应商投影永不引导重新配对", ErrorGuidance.REPAIR_PAIRING, projected.guidance)
        }

        // 既有客户端错误码 / 文案口径一个字节都没动：投影是只读旁路，不改任何既有呈现。
        assertEquals("AUTH", ModelClientError.Unauthorized(401).code)
        assertEquals("RATE_LIMITED", ModelClientError.RateLimited(30L).code)
        assertEquals("PROTOCOL", ModelClientError.Protocol().code)
        assertEquals("EMPTY_REPLY", ModelClientError.EmptyReply().code)
        assertEquals("TIMEOUT", ModelClientError.Timeout.code)

        // 传输失败不许塌缩成一句「网络异常」。
        assertEquals("PROVIDER_TIMEOUT", ModelClientError.Timeout.contractError("custom.chat").reason)
        assertEquals("PROVIDER_DNS_FAILURE", ModelClientError.Dns.contractError("custom.chat").reason)
        assertEquals("PROVIDER_TLS_FAILURE", ModelClientError.Tls.contractError("custom.chat").reason)
        assertEquals("PROVIDER_ADDRESS_INVALID", ModelClientError.InvalidUrl().contractError("custom.chat").reason)
        assertEquals("PROVIDER_NETWORK_FAILURE", ModelClientError.Network.contractError("custom.chat").reason)

        val quota = ModelClientError.Quota("insufficient_quota").contractError("custom.chat")
        assertEquals("402", quota.metadata["http_status"])
        assertFalse(quota.metadata.values.any { it.contains("insufficient_quota") })
        val limited = ModelClientError.RateLimited(30L).contractError("custom.chat")
        assertEquals("30", limited.metadata["retry_after_seconds"])
        assertEquals(ErrorRetry.BACKOFF, limited.retry)
    }
}
