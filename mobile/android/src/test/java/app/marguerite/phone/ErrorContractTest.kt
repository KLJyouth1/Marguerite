package app.marguerite.phone

import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * 手机端错误契约的契约测试（纯 JVM，不起 Robolectric）。
 *
 * 钉的四件事：
 *  1. `code` / `reason` / `retry`（+ guidance / surface）的**集合与映射冻结** —— 新增、删除、
 *     改任何一个字段都必须在这里红；本文件**不含任何 UI 文案**（文案可以改，它是 UI）。
 *  2. **重试三档各自的行为**由 [ErrorRetryGate] 真实执行：不可重试的不重试、退避重试的才重试
 *     （且只在幂等读上）、需人工的必须给引导。
 *  3. **权限先于存在**：资源面方法上「无权」与「不存在」不得给出可区分的码 / metadata。
 *  4. **既有四态不回退**：能力面上四种失败仍然两两可区分，且与既有 `chatFailureView` 的引导口径对齐。
 */
class ErrorContractTest {

    // ---------- 1. 冻结：条目全集 ----------

    private val frozen: List<ContractEntry> = listOf(
        ContractEntry("AUTH_CREDENTIAL_REJECTED", "DEVICE_CREDENTIAL_REJECTED", ErrorRetry.MANUAL, ErrorGuidance.REPAIR_PAIRING, ErrorSurface.CAPABILITY),
        ContractEntry("AUTH_REQUEST_REJECTED", "REQUEST_CREDENTIAL_REJECTED", ErrorRetry.MANUAL, ErrorGuidance.REPAIR_PAIRING, ErrorSurface.CAPABILITY),
        ContractEntry("PERMISSION_SCOPE_INSUFFICIENT", "DEVICE_SCOPE_INSUFFICIENT", ErrorRetry.MANUAL, ErrorGuidance.UPGRADE_DEVICE_SCOPE, ErrorSurface.CAPABILITY),
        ContractEntry("PERMISSION_METHOD_NOT_OPEN", "METHOD_NOT_OPEN_TO_DEVICE", ErrorRetry.MANUAL, ErrorGuidance.OPERATE_ON_DESKTOP, ErrorSurface.CAPABILITY),
        ContractEntry("RESOURCE_NOT_ACCESSIBLE", "RESOURCE_NOT_ACCESSIBLE", ErrorRetry.MANUAL, ErrorGuidance.OPERATE_ON_DESKTOP, ErrorSurface.RESOURCE_ACCESS),
        ContractEntry("GATEWAY_METHOD_UNSUPPORTED", "METHOD_NOT_SUPPORTED_BY_GATEWAY", ErrorRetry.NEVER, ErrorGuidance.UPGRADE_CLIENT_OR_DESKTOP, ErrorSurface.CAPABILITY),
        ContractEntry("REQUEST_REJECTED", "REQUEST_PARAMETERS_INVALID", ErrorRetry.NEVER, ErrorGuidance.REVIEW_REQUEST, ErrorSurface.REQUEST),
        ContractEntry("REQUEST_THROTTLED", "RATE_LIMIT_EXCEEDED", ErrorRetry.BACKOFF, ErrorGuidance.WAIT_AND_RETRY, ErrorSurface.REQUEST),
        ContractEntry("GATEWAY_UNAVAILABLE", "GATEWAY_TEMPORARILY_UNAVAILABLE", ErrorRetry.BACKOFF, ErrorGuidance.WAIT_AND_RETRY, ErrorSurface.CAPABILITY),
        ContractEntry("GATEWAY_SERVER_ERROR", "GATEWAY_INTERNAL_ERROR", ErrorRetry.MANUAL, ErrorGuidance.WAIT_AND_RETRY, ErrorSurface.CAPABILITY),
        ContractEntry("GATEWAY_UNREACHABLE", "GATEWAY_CONNECT_REFUSED", ErrorRetry.BACKOFF, ErrorGuidance.CHECK_DESKTOP_RUNNING, ErrorSurface.TRANSPORT),
        ContractEntry("GATEWAY_UNREACHABLE", "GATEWAY_TIMEOUT", ErrorRetry.BACKOFF, ErrorGuidance.CHECK_DESKTOP_RUNNING, ErrorSurface.TRANSPORT),
        ContractEntry("GATEWAY_UNREACHABLE", "GATEWAY_NETWORK_FAILURE", ErrorRetry.BACKOFF, ErrorGuidance.CHECK_DESKTOP_RUNNING, ErrorSurface.TRANSPORT),
        ContractEntry("GATEWAY_UNREACHABLE", "GATEWAY_CHANNEL_UNAVAILABLE", ErrorRetry.BACKOFF, ErrorGuidance.CHECK_DESKTOP_RUNNING, ErrorSurface.TRANSPORT),
        ContractEntry("GATEWAY_UNREACHABLE", "GATEWAY_DNS_FAILURE", ErrorRetry.MANUAL, ErrorGuidance.FIX_GATEWAY_ADDRESS, ErrorSurface.TRANSPORT),
        ContractEntry("GATEWAY_UNREACHABLE", "GATEWAY_TLS_FAILURE", ErrorRetry.MANUAL, ErrorGuidance.FIX_GATEWAY_ADDRESS, ErrorSurface.TRANSPORT),
        ContractEntry("GATEWAY_UNREACHABLE", "GATEWAY_ADDRESS_INVALID", ErrorRetry.NEVER, ErrorGuidance.FIX_GATEWAY_ADDRESS, ErrorSurface.TRANSPORT),
        ContractEntry("TURN_RESULT_UNCONFIRMED", "TURN_RESULT_UNCONFIRMED", ErrorRetry.MANUAL, ErrorGuidance.VERIFY_BEFORE_RESEND, ErrorSurface.TURN),
        ContractEntry("TURN_EMPTY_REPLY", "TURN_COMPLETED_WITHOUT_TEXT", ErrorRetry.MANUAL, ErrorGuidance.VERIFY_BEFORE_RESEND, ErrorSurface.TURN),
        ContractEntry("RESPONSE_SHAPE_UNRECOGNIZED", "RESPONSE_SHAPE_UNRECOGNIZED", ErrorRetry.NEVER, ErrorGuidance.UPGRADE_CLIENT_OR_DESKTOP, ErrorSurface.CAPABILITY),
        ContractEntry("PAIRING_REQUIRED", "DEVICE_NOT_PAIRED", ErrorRetry.MANUAL, ErrorGuidance.REPAIR_PAIRING, ErrorSurface.CAPABILITY),
        ContractEntry("GATEWAY_ERROR_UNCLASSIFIED", "GATEWAY_ERROR_UNCLASSIFIED", ErrorRetry.NEVER, ErrorGuidance.REVIEW_REQUEST, ErrorSurface.CAPABILITY),
    )

    /** 供应商面（自定义端点 / 官网 relay）新增条目：与网关码完全独立的一套 code，同样逐字段冻结。 */
    private val providerFrozen: List<ContractEntry> = listOf(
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

    @Test fun contractEntriesAreFrozen() {
        // 新增 / 删除 / 改任一字段（code / reason / retry / guidance / surface）都在这里红。
        assertEquals(frozen + providerFrozen, ErrorContract.ENTRIES)
        // 既有 22 条网关面条目一个字节未变：顺序与每个字段全等。
        assertEquals("既有 22 条网关面条目不得有任何改动", frozen, ErrorContract.ENTRIES.take(22))
        assertEquals(41, ErrorContract.ENTRIES.size)
        assertEquals(27, ErrorContract.codes().size)
        assertEquals(41, ErrorContract.reasons().size)
        // (code, reason) 必须是唯一的键：同一个 reason 不能挂在两个 code 上。
        assertEquals(
            ErrorContract.ENTRIES.size,
            ErrorContract.ENTRIES.map { it.code to it.reason }.distinct().size,
        )
        // 登记查不到就炸：有人绕过 ENTRIES 直接用新 code/reason 时不许悄悄放行。
        (frozen + providerFrozen).forEach { assertNotNull(ErrorContract.entryOf(it.code, it.reason)) }
        // 两族不得共用 code / reason：网关码与供应商码永远是两套。
        assertEquals(
            "网关族与供应商族的 code 集合必须互不相交",
            0,
            frozen.map { it.code }.toSet().intersect(providerFrozen.map { it.code }.toSet()).size,
        )
        assertEquals(
            "网关族与供应商族的 reason 集合必须互不相交",
            0,
            frozen.map { it.reason }.toSet().intersect(providerFrozen.map { it.reason }.toSet()).size,
        )
    }

    @Test fun contractCarriesNoUiCopyAndUiCopyNeverFeedsTheContract() {
        val cjk = Regex("[\\u4e00-\\u9fff]")
        val upperSnake = Regex("[A-Z][A-Z0-9_]*")
        ErrorContract.ENTRIES.forEach { e ->
            assertTrue("code 必须是 UPPER_SNAKE_CASE：${e.code}", e.code.matches(upperSnake))
            assertTrue("reason 必须是 UPPER_SNAKE_CASE：${e.reason}", e.reason.matches(upperSnake))
            assertFalse("契约字段不得含 UI 文案：${e.code}", cjk.containsMatchIn(e.code))
            assertFalse("契约字段不得含 UI 文案：${e.reason}", cjk.containsMatchIn(e.reason))
            assertNotEquals("每条契约都必须给出下一步：${e.code}", ErrorGuidance.NONE, e.guidance)
        }
        assertEquals(
            setOf("gateway_code", "http_status", "transport", "retry_after_seconds", "method", "gateway_retryable"),
            ErrorContract.METADATA_KEYS,
        )
        assertEquals(
            setOf(
                "sessions.get", "sessions.timeline", "task.receipt", "skills.get", "mcp.servers.probe",
                "mcp.servers.setEnabled", "mcp.servers.remove", "skills.setEnabled", "models.profiles.set_active",
            ),
            ErrorContract.RESOURCE_SCOPED_METHODS,
        )
        // 文案与契约解耦：同一网关码配两段完全不同的文案，契约投影必须逐字段相同。
        val a = ErrorContract.classifyRpc("sessions.list", RpcResult.ServerError("SCOPE_MISSING", "文案 A：去升档", JVal.EMPTY_OBJ))!!
        val b = ErrorContract.classifyRpc("sessions.list", RpcResult.ServerError("SCOPE_MISSING", "另一段彻底不同的文案", JVal.EMPTY_OBJ))!!
        assertEquals("文案变了契约不得变", a, b)
    }

    // ---------- 1b. 冻结：网关字符串码 → 契约映射 ----------

    @Test fun gatewayCodesMapToFrozenEntries() {
        val table = listOf(
            Triple("UNAUTHORIZED", "AUTH_CREDENTIAL_REJECTED", "DEVICE_CREDENTIAL_REJECTED") to ErrorRetry.MANUAL,
            Triple("SCOPE_MISSING", "PERMISSION_SCOPE_INSUFFICIENT", "DEVICE_SCOPE_INSUFFICIENT") to ErrorRetry.MANUAL,
            Triple("DEVICE_METHOD_NOT_ALLOWED", "PERMISSION_METHOD_NOT_OPEN", "METHOD_NOT_OPEN_TO_DEVICE") to ErrorRetry.MANUAL,
            Triple("METHOD_NOT_FOUND", "GATEWAY_METHOD_UNSUPPORTED", "METHOD_NOT_SUPPORTED_BY_GATEWAY") to ErrorRetry.NEVER,
            Triple("NOT_FOUND", "RESOURCE_NOT_ACCESSIBLE", "RESOURCE_NOT_ACCESSIBLE") to ErrorRetry.MANUAL,
            Triple("INVALID_REQUEST", "REQUEST_REJECTED", "REQUEST_PARAMETERS_INVALID") to ErrorRetry.NEVER,
            Triple("RATE_LIMITED", "REQUEST_THROTTLED", "RATE_LIMIT_EXCEEDED") to ErrorRetry.BACKOFF,
            Triple("UNAVAILABLE", "GATEWAY_UNAVAILABLE", "GATEWAY_TEMPORARILY_UNAVAILABLE") to ErrorRetry.BACKOFF,
            Triple("INTERNAL", "GATEWAY_SERVER_ERROR", "GATEWAY_INTERNAL_ERROR") to ErrorRetry.MANUAL,
            Triple("UNREACHABLE", "GATEWAY_UNREACHABLE", "GATEWAY_CHANNEL_UNAVAILABLE") to ErrorRetry.BACKOFF,
            Triple("RESULT_UNCONFIRMED", "TURN_RESULT_UNCONFIRMED", "TURN_RESULT_UNCONFIRMED") to ErrorRetry.MANUAL,
            Triple("EMPTY_REPLY", "TURN_EMPTY_REPLY", "TURN_COMPLETED_WITHOUT_TEXT") to ErrorRetry.MANUAL,
            Triple("SHAPE_UNKNOWN", "RESPONSE_SHAPE_UNRECOGNIZED", "RESPONSE_SHAPE_UNRECOGNIZED") to ErrorRetry.NEVER,
        )
        table.forEach { (triple, retry) ->
            val entry = ErrorContract.classifyGatewayCode(triple.first)
            assertEquals("网关码 ${triple.first} 的 code", triple.second, entry.code)
            assertEquals("网关码 ${triple.first} 的 reason", triple.third, entry.reason)
            assertEquals("网关码 ${triple.first} 的 retry", retry, entry.retry)
        }
        // 任意 *_NOT_FOUND 都归资源面（与权限拒绝同码）；大小写不敏感。
        listOf("SESSION_NOT_FOUND", "MCP_SERVER_NOT_FOUND", "mcp_server_not_found").forEach { code ->
            val entry = ErrorContract.classifyGatewayCode(code)
            assertEquals("RESOURCE_NOT_ACCESSIBLE", entry.code)
            assertEquals("RESOURCE_NOT_ACCESSIBLE", entry.reason)
        }
        // 未知码（含数字码）一律 NEVER：绝不把不认识的东西猜成可自动重试。
        listOf("SOMETHING_BRAND_NEW", "2401", "").forEach { code ->
            val entry = ErrorContract.classifyGatewayCode(code)
            assertEquals("GATEWAY_ERROR_UNCLASSIFIED", entry.code)
            assertEquals("GATEWAY_ERROR_UNCLASSIFIED", entry.reason)
            assertEquals(ErrorRetry.NEVER, entry.retry)
        }
    }

    // ---------- 1c. 冻结：HTTP 状态 / 传输层映射 ----------

    @Test fun httpStatusAndTransportMapToFrozenEntries() {
        val table = listOf(
            Quad(0, Http.TransportError.CONNECT_REFUSED, false, "", "GATEWAY_UNREACHABLE", "GATEWAY_CONNECT_REFUSED", ErrorRetry.BACKOFF),
            Quad(0, Http.TransportError.TIMEOUT, false, "", "GATEWAY_UNREACHABLE", "GATEWAY_TIMEOUT", ErrorRetry.BACKOFF),
            Quad(0, Http.TransportError.DNS, false, "", "GATEWAY_UNREACHABLE", "GATEWAY_DNS_FAILURE", ErrorRetry.MANUAL),
            Quad(0, Http.TransportError.TLS, false, "", "GATEWAY_UNREACHABLE", "GATEWAY_TLS_FAILURE", ErrorRetry.MANUAL),
            Quad(0, Http.TransportError.BAD_URL, false, "", "GATEWAY_UNREACHABLE", "GATEWAY_ADDRESS_INVALID", ErrorRetry.NEVER),
            Quad(0, Http.TransportError.NETWORK, false, "", "GATEWAY_UNREACHABLE", "GATEWAY_NETWORK_FAILURE", ErrorRetry.BACKOFF),
            Quad(0, null, false, "", "GATEWAY_UNREACHABLE", "GATEWAY_NETWORK_FAILURE", ErrorRetry.BACKOFF),
            Quad(401, null, true, "", "AUTH_CREDENTIAL_REJECTED", "DEVICE_CREDENTIAL_REJECTED", ErrorRetry.MANUAL),
            Quad(401, null, false, "", "AUTH_REQUEST_REJECTED", "REQUEST_CREDENTIAL_REJECTED", ErrorRetry.MANUAL),
            Quad(403, null, true, "unknown_token", "AUTH_CREDENTIAL_REJECTED", "DEVICE_CREDENTIAL_REJECTED", ErrorRetry.MANUAL),
            Quad(403, null, true, "revoked", "AUTH_CREDENTIAL_REJECTED", "DEVICE_CREDENTIAL_REJECTED", ErrorRetry.MANUAL),
            Quad(403, null, true, "scope_missing", "PERMISSION_SCOPE_INSUFFICIENT", "DEVICE_SCOPE_INSUFFICIENT", ErrorRetry.MANUAL),
            Quad(403, null, true, "no_scope_requested", "PERMISSION_SCOPE_INSUFFICIENT", "DEVICE_SCOPE_INSUFFICIENT", ErrorRetry.MANUAL),
            Quad(404, null, true, "", "GATEWAY_METHOD_UNSUPPORTED", "METHOD_NOT_SUPPORTED_BY_GATEWAY", ErrorRetry.NEVER),
            Quad(500, null, true, "", "GATEWAY_SERVER_ERROR", "GATEWAY_INTERNAL_ERROR", ErrorRetry.MANUAL),
            Quad(502, null, true, "", "GATEWAY_UNAVAILABLE", "GATEWAY_TEMPORARILY_UNAVAILABLE", ErrorRetry.BACKOFF),
            Quad(503, null, true, "", "GATEWAY_UNAVAILABLE", "GATEWAY_TEMPORARILY_UNAVAILABLE", ErrorRetry.BACKOFF),
            Quad(504, null, true, "", "GATEWAY_UNAVAILABLE", "GATEWAY_TEMPORARILY_UNAVAILABLE", ErrorRetry.BACKOFF),
            Quad(418, null, true, "", "GATEWAY_ERROR_UNCLASSIFIED", "GATEWAY_ERROR_UNCLASSIFIED", ErrorRetry.NEVER),
        )
        table.forEach { q ->
            val error = ErrorContract.classifyHttp(
                status = q.status,
                transport = q.transport,
                deviceCredentialSent = q.credentialSent,
                jsonCode = q.jsonCode,
                path = "/api/phone/progress",
            )
            assertEquals("HTTP ${q.status}/${q.transport}/${q.jsonCode} 的 code", q.code, error.code)
            assertEquals("HTTP ${q.status}/${q.transport}/${q.jsonCode} 的 reason", q.reason, error.reason)
            assertEquals("HTTP ${q.status}/${q.transport}/${q.jsonCode} 的 retry", q.retry, error.retry)
        }
        // 传输层不许塌缩成一句「网络异常」：六种传输失败必须给出六个不同的 reason。
        val transportReasons = listOf(
            Http.TransportError.CONNECT_REFUSED, Http.TransportError.TIMEOUT, Http.TransportError.DNS,
            Http.TransportError.TLS, Http.TransportError.BAD_URL, Http.TransportError.NETWORK,
        ).map { ErrorContract.classifyHttp(0, it, false).reason }
        assertEquals(6, transportReasons.distinct().size)
        // 401 带不带设备令牌必须是两个不同的 code（未带凭据的 401 不是本机令牌的判决）。
        assertNotEquals(
            ErrorContract.classifyHttp(401, null, true).code,
            ErrorContract.classifyHttp(401, null, false).code,
        )
        // 403 的凭据口径必须与 DesktopLink 的既有判定同源，不许各写一套。
        assertEquals(DesktopLink.CREDENTIAL_DENY_CODES, ErrorContract.HTTP_CREDENTIAL_DENY_CODES)
    }

    // ---------- 2. 重试三档：真实执行 ----------

    @Test fun neverErrorsAreNeverRetried() = runBlocking {
        val error = ErrorContract.classifyRpc(
            "mcp.servers.add",
            RpcResult.ServerError("INVALID_REQUEST", "参数被拒", JVal.EMPTY_OBJ),
        )!!
        assertEquals(ErrorRetry.NEVER, error.retry)
        assertFalse(ErrorRetryGate.autoRetryAllowed(error, idempotent = true))

        var attempts = 0
        val sleeps = ArrayList<Long>()
        val result = ErrorRetryGate.run(
            idempotent = true,
            maxAttempts = 3,
            sleep = { sleeps += it },
            classify = { error },
            attempt = { attempts++; "failed" },
        )
        assertEquals("不可重试的错误只允许尝试一次", 1, attempts)
        assertTrue("不可重试的错误不得退避等待", sleeps.isEmpty())
        assertEquals("failed", result)
    }

    @Test fun manualErrorsAreNotRetriedAndAlwaysCarryGuidance() = runBlocking {
        val manualCodes = listOf("SCOPE_MISSING", "DEVICE_METHOD_NOT_ALLOWED", "UNAUTHORIZED", "INTERNAL", "RESULT_UNCONFIRMED", "EMPTY_REPLY")
        manualCodes.forEach { gatewayCode ->
            val error = ErrorContract.classifyRpc("chat.send", RpcResult.ServerError(gatewayCode, "raw", JVal.EMPTY_OBJ))!!
            assertEquals("$gatewayCode 必须是需人工介入", ErrorRetry.MANUAL, error.retry)
            assertTrue("$gatewayCode 必须要求用户动作", ErrorRetryGate.requiresUserAction(error))
            assertFalse("$gatewayCode 不得自动重试", ErrorRetryGate.autoRetryAllowed(error, idempotent = true))
            assertNotEquals("$gatewayCode 必须给出引导目标", ErrorGuidance.NONE, error.guidance)
        }

        val error = ErrorContract.classifyRpc("chat.send", RpcResult.ServerError("SCOPE_MISSING", "raw", JVal.EMPTY_OBJ))!!
        var attempts = 0
        val sleeps = ArrayList<Long>()
        ErrorRetryGate.run(
            idempotent = true,
            maxAttempts = 3,
            sleep = { sleeps += it },
            classify = { error },
            attempt = { attempts++; "failed" },
        )
        assertEquals("需人工的错误只允许尝试一次", 1, attempts)
        assertTrue("需人工的错误不得退避等待", sleeps.isEmpty())
    }

    @Test fun onlyBackoffErrorsOnIdempotentReadsAreRetried() = runBlocking {
        val error = ErrorContract.classifyRpc("sandbox.status", RpcResult.Unreachable)!!
        assertEquals(ErrorRetry.BACKOFF, error.retry)
        assertTrue(ErrorRetryGate.autoRetryAllowed(error, idempotent = true))

        // 幂等读：退避重试到 maxAttempts，且等待序列就是 backoffDelayMs。
        var attempts = 0
        val sleeps = ArrayList<Long>()
        ErrorRetryGate.run(
            idempotent = true,
            maxAttempts = 3,
            sleep = { sleeps += it },
            classify = { error },
            attempt = { attempts++; "unreachable" },
        )
        assertEquals(3, attempts)
        assertEquals(listOf(ErrorRetryGate.backoffDelayMs(1), ErrorRetryGate.backoffDelayMs(2)), sleeps)
        assertEquals(listOf(200L, 400L), sleeps)

        // 非幂等调用（写 / 派工）：即使错误是 BACKOFF 也不得自动重试，避免重复执行。
        var writeAttempts = 0
        val writeSleeps = ArrayList<Long>()
        ErrorRetryGate.run(
            idempotent = false,
            maxAttempts = 3,
            sleep = { writeSleeps += it },
            classify = { error },
            attempt = { writeAttempts++; "sent" },
        )
        assertEquals("非幂等调用不得自动重试", 1, writeAttempts)
        assertTrue(writeSleeps.isEmpty())

        // 第二次成功：只多试一次，且只等一次。
        var mixed = 0
        val mixedSleeps = ArrayList<Long>()
        val outcome = ErrorRetryGate.run(
            idempotent = true,
            maxAttempts = 3,
            sleep = { mixedSleeps += it },
            classify = { r: String -> if (r == "ok") null else error },
            attempt = { mixed++; if (mixed == 1) "unreachable" else "ok" },
        )
        assertEquals("ok", outcome)
        assertEquals(2, mixed)
        assertEquals(1, mixedSleeps.size)
    }

    @Test fun backoffScheduleIsMonotonicAndCapped() {
        val delays = (1..8).map { ErrorRetryGate.backoffDelayMs(it) }
        assertEquals(ErrorRetryGate.BASE_DELAY_MS, delays.first())
        assertTrue("退避必须单调不减：$delays", delays.zipWithNext().all { (a, b) -> b >= a })
        assertTrue("退避必须封顶：$delays", delays.all { it <= ErrorRetryGate.MAX_DELAY_MS })
        assertEquals(ErrorRetryGate.MAX_DELAY_MS, delays.last())
        assertEquals(0L, ErrorRetryGate.backoffDelayMs(0))
    }

    @Test fun gatewayRetryableHintCannotPromoteTheContractTier() {
        // 网关自称 retryable=true 也只是 metadata：契约档位不许被抬成自动重试。
        val error = ErrorContract.classifyRpcError("chat.send", RpcError("SCOPE_MISSING", "raw", retryable = true))
        assertEquals(ErrorRetry.MANUAL, error.retry)
        assertFalse(ErrorRetryGate.autoRetryAllowed(error, idempotent = true))
        assertEquals("true", error.metadata["gateway_retryable"])

        val unclassified = ErrorContract.classifyRpcError("chat.send", RpcError("WEIRD_NEW_CODE", "raw", retryable = true))
        assertEquals(ErrorRetry.NEVER, unclassified.retry)
        assertFalse(ErrorRetryGate.autoRetryAllowed(unclassified, idempotent = true))
    }

    // ---------- 3. 先查权限再查存在 ----------

    @Test fun resourceScopedMethodsNeverDistinguishPermissionFromExistence() {
        val denialOrMissing = listOf(
            "SCOPE_MISSING", "DEVICE_METHOD_NOT_ALLOWED", "NOT_FOUND",
            "MCP_SERVER_NOT_FOUND", "SESSION_NOT_FOUND", "TURN_NOT_FOUND",
        )
        ErrorContract.RESOURCE_SCOPED_METHODS.forEach { method ->
            val errors = denialOrMissing.map { code ->
                ErrorContract.classifyRpc(method, RpcResult.ServerError(code, "raw", JVal.EMPTY_OBJ))!!
            }
            assertEquals(
                "方法 $method：权限拒绝与资源不存在必须同码同档",
                1,
                errors.map { Triple(it.code, it.reason, it.retry) }.distinct().size,
            )
            assertEquals("RESOURCE_NOT_ACCESSIBLE", errors.first().code)
            assertEquals("RESOURCE_NOT_ACCESSIBLE", errors.first().reason)
            assertEquals(ErrorRetry.MANUAL, errors.first().retry)
            assertEquals(ErrorSurface.RESOURCE_ACCESS, errors.first().surface)
            // metadata 也不许泄露：不得带原始网关码，且整组 metadata 必须完全一致。
            errors.forEach { assertFalse("$method 的 metadata 不得带 gateway_code", it.metadata.containsKey("gateway_code")) }
            assertEquals("$method 的 metadata 必须两两相同", 1, errors.map { it.metadata }.distinct().size)
        }

        // HTTP 资源面同理：403（无权）与 404（不存在）必须不可区分。
        val forbidden = ErrorContract.classifyHttp(403, null, true, "scope_missing", path = "/api/x/1", resourceScoped = true)
        val missing = ErrorContract.classifyHttp(404, null, true, "", path = "/api/x/1", resourceScoped = true)
        assertEquals(forbidden.code, missing.code)
        assertEquals(forbidden.reason, missing.reason)
        assertEquals(forbidden.retry, missing.retry)
        assertEquals("资源面 metadata 不得泄露 HTTP 状态", forbidden.metadata, missing.metadata)
        assertFalse(forbidden.metadata.containsKey("http_status"))
        assertFalse(forbidden.metadata.containsKey("gateway_code"))

        // 凭据问题不属于存在性泄露面：403 + 凭据码必须仍是 AUTH_CREDENTIAL_REJECTED。
        val credential = ErrorContract.classifyHttp(403, null, true, "revoked", path = "/api/x/1", resourceScoped = true)
        assertEquals("AUTH_CREDENTIAL_REJECTED", credential.code)
    }

    // ---------- 4. 既有四态不回退 ----------

    @Test fun capabilitySurfaceKeepsFourStatesDistinctAndAlignedWithExistingViews() {
        val scope = ErrorContract.classifyRpc("chat.send", RpcResult.ServerError("SCOPE_MISSING", "raw", JVal.EMPTY_OBJ))!!
        val method = ErrorContract.classifyRpc("chat.send", RpcResult.ServerError("DEVICE_METHOD_NOT_ALLOWED", "raw", JVal.EMPTY_OBJ))!!
        val token = ErrorContract.classifyRpc("chat.send", RpcResult.AuthRejected)!!
        val dead = ErrorContract.classifyRpc("chat.send", RpcResult.Unreachable)!!

        assertEquals(4, listOf(scope.code, method.code, token.code, dead.code).distinct().size)
        assertEquals(4, listOf(scope.reason, method.reason, token.reason, dead.reason).distinct().size)
        assertEquals("PERMISSION_SCOPE_INSUFFICIENT", scope.code)
        assertEquals("PERMISSION_METHOD_NOT_OPEN", method.code)
        assertEquals("AUTH_CREDENTIAL_REJECTED", token.code)
        assertEquals("GATEWAY_UNREACHABLE", dead.code)

        // 引导目标与既有四态口径一致：只有令牌失效才引导重新配对。
        assertEquals(ErrorGuidance.REPAIR_PAIRING, token.guidance)
        assertEquals(ErrorGuidance.UPGRADE_DEVICE_SCOPE, scope.guidance)
        assertEquals(ErrorGuidance.OPERATE_ON_DESKTOP, method.guidance)
        assertEquals(ErrorGuidance.CHECK_DESKTOP_RUNNING, dead.guidance)
        listOf(scope, method, dead).forEach {
            assertNotEquals("权限不足 / 方法不开放 / 网关不可达都不得引导重新配对", ErrorGuidance.REPAIR_PAIRING, it.guidance)
        }

        // 既有呈现（未改动）仍给出四种可区分的 kind 与各自的 requiresRepair 口径。
        val views = listOf(
            chatFailureView("SCOPE_MISSING", "raw", false, 0L),
            chatFailureView("DEVICE_METHOD_NOT_ALLOWED", "raw", false, 0L),
            chatFailureView("UNAUTHORIZED", "raw", false, 0L),
            chatFailureView("UNREACHABLE", "raw", false, 0L),
        )
        assertEquals(4, views.map { it.kind }.distinct().size)
        assertEquals(ChatFailureKind.SCOPE_INSUFFICIENT, views[0].kind)
        assertEquals(ChatFailureKind.METHOD_NOT_OPEN, views[1].kind)
        assertEquals(ChatFailureKind.TOKEN_INVALID, views[2].kind)
        assertEquals(ChatFailureKind.GATEWAY_UNREACHABLE, views[3].kind)
        assertTrue(views[2].requiresRepair)
        assertFalse(views[0].requiresRepair)
        assertFalse(views[1].requiresRepair)
        assertFalse(views[3].requiresRepair)

        // 成功就是成功：Ok 不产生任何契约错误。
        assertNull(ErrorContract.classifyRpc("chat.send", RpcResult.Ok(JVal.EMPTY_OBJ)))
    }

    // ---------- 5. metadata 纪律 + 覆盖面自证 ----------

    @Test fun metadataNeverCarriesCopySecretsOrUnknownKeys() {
        val message = "网关原文：设备令牌不能调用 chat.send，请去桌面端升档"
        val samples = listOf(
            ErrorContract.classifyRpc("chat.send", RpcResult.ServerError("SCOPE_MISSING", message, JVal.EMPTY_OBJ))!!,
            ErrorContract.classifyRpc("sessions.get", RpcResult.ServerError("SESSION_NOT_FOUND", message, JVal.EMPTY_OBJ))!!,
            ErrorContract.classifyRpc("chat.send", RpcResult.AuthRejected)!!,
            ErrorContract.classifyRpc("chat.send", RpcResult.Unreachable)!!,
            ErrorContract.classifyRpcError("chat.send", RpcError("RATE_LIMITED", message, retryable = true)),
            ErrorContract.classifyHttp(401, null, true, "revoked", retryAfterSeconds = 30, path = "/api/phone/progress"),
            ErrorContract.classifyHttp(0, Http.TransportError.DNS, false, path = "/api/phone/progress"),
            ErrorContract.notPaired(),
            // 供应商面投影同样受这套 metadata 纪律约束（键集合冻结、不回显原文、不含凭据）。
            ErrorContract.classifyProviderHttp(401, null, "custom.chat"),
            ErrorContract.classifyProviderHttp(429, null, "custom.chat", retryAfterSeconds = 30),
            ErrorContract.classifyProviderHttp(0, Http.TransportError.DNS, "custom.chat"),
            ErrorContract.classifyProviderShape("custom.chat"),
            ErrorContract.classifyProviderEmptyReply("custom.chat"),
            ErrorContract.classifyProviderRequestRejected("relay.chat"),
            ErrorContract.classifyProviderStreamInterrupted("STREAM_TRUNCATED", "custom.chat"),
            ErrorContract.classifyProviderUnclassified("relay.chat"),
        )
        val cjk = Regex("[\\u4e00-\\u9fff]")
        samples.forEach { error ->
            assertTrue("${error.code} 的 metadata 键必须在冻结集合内", error.metadata.keys.all { it in ErrorContract.METADATA_KEYS })
            error.metadata.forEach { (key, value) ->
                assertFalse("$key 不得含 UI 文案：$value", cjk.containsMatchIn(value))
                assertNotEquals("$key 不得等于服务端原文", message, value)
                assertFalse("$key 不得回显服务端原文：$value", value.contains(message))
                assertFalse("$key 不得含凭据", value.contains("token", ignoreCase = true) && key != "gateway_code")
            }
            // 每个投影都必须能在冻结契约里查到（分类器不许产出未登记的 code/reason）。
            assertNotNull(ErrorContract.entryOf(error.code, error.reason))
        }
        assertEquals("PAIRING_REQUIRED", ErrorContract.notPaired().code)
        assertEquals(ErrorRetry.MANUAL, ErrorContract.notPaired().retry)
        assertEquals(ErrorGuidance.REPAIR_PAIRING, ErrorContract.notPaired().guidance)
    }

    private data class Quad(
        val status: Int,
        val transport: Http.TransportError?,
        val credentialSent: Boolean,
        val jsonCode: String,
        val code: String,
        val reason: String,
        val retry: ErrorRetry,
    )
}
