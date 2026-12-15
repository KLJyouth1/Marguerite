package app.marguerite.phone

import kotlinx.coroutines.delay

/**
 * 手机端错误契约（**APP 侧**）：每个错误 = 冻结的 `code` + 冻结的 `reason`（UPPER_SNAKE_CASE）
 * + 结构化 `metadata` + 重试三档 `retry`。
 *
 * 边界（先说清楚不覆盖什么）：
 *  - 契约分**两个互不混用的来源族**：
 *    ① **桌面网关面**（既有 22 条，一个字节未动）：RPC 帧级/业务级失败、握手判决、HTTP 状态与传输层失败、
 *       桌面回合终态（RESULT_UNCONFIRMED / EMPTY_REPLY）与回包形状不可识别；
 *    ② **供应商面**（本轮新增）：自定义端点 / 官网 relay（`ModelTurnRouter` / `CustomModels` / `Sse`）的
 *       上游凭据 / 限流 / 配额 / 5xx / 不可达 / 形状不可识别 / 空正文 / 增量流中断。
 *       两族**永不共用 code**（网关 `AUTH_CREDENTIAL_REJECTED` 与供应商 `PROVIDER_CREDENTIAL_REJECTED`
 *       永远不同码、不同 reason、不同 guidance），供应商错误**永不**引导重新配对。
 *  - 供应商面**不参与**资源面坍缩（`RESOURCE_SCOPED_METHODS` 是网关方法集合，冻结）：上游 401/403 一律是
 *    供应商凭据判决（与既有 `OpenAiCompatible.classify` 同口径），因此供应商面上「403 无权」与「404 不存在」
 *    是可区分的 —— 这是有意的（供应商凭据必须与设备令牌失效可区分）。**本契约不覆盖供应商侧的存在性隐藏**。
 *  - 网关侧是**自定义字符串码**（不是 JSON-RPC 2.0）：本文件只借「错误必须带稳定标识 + 重试档位
 *    必须显式」的思想，**不声称与任何 JSON-RPC / gRPC / RFC 编号对齐**。
 *  - 本契约不改任何既有呈现：`rpcErrorText` / `chatFailureView` / `DesktopLink.kindOf` 的口径与断言
 *    一个字节都没动。契约只负责**决策**（重试档位、引导目标），文案归 UI。
 *
 * 四条纪律：
 *  1. **文案与契约解耦**：契约字段（code / reason / guidance / metadata 键）一律是 ASCII 标识，
 *     不含任何 UI 文案；UI 文案可以随便改，**不得被解析回契约**。
 *  2. **重试语义真实**：只有 `retry = BACKOFF` 且调用是**幂等读**时才允许自动重试；
 *     `MANUAL` 必须给用户引导；`NEVER` 一律不重试。网关回包里的 `retryable` 只是 metadata，
 *     **永远不能**把契约档位抬成自动重试。
 *  3. **先查权限再查存在**：对「按名/按 key 取某个资源」的方法，权限拒绝与资源不存在必须落到
 *     **同一个** code/reason/retry，且 metadata 不得带原始网关码（否则等于把存在性泄露出去）。
 *  4. **供应商回合非幂等**：自定义端点 / 官网 relay 的对话生成会真实计费，所以即使契约档位是
 *     `BACKOFF`（429 / 502·503·504 / 传输失败）也**绝不**自动重发 —— 重试闸门只对幂等读放行。
 */

/** 重试三档：不可重试 / 退避重试 / 需人工介入。 */
enum class ErrorRetry { NEVER, BACKOFF, MANUAL }

/** 错误落在哪一层：决定 metadata 口径与是否存在泄露面。 */
enum class ErrorSurface { CAPABILITY, RESOURCE_ACCESS, TRANSPORT, TURN, REQUEST }

/** 引导目标（结构化，**不是文案**）：每个取值都对应 APP 里真实存在的下一步。 */
enum class ErrorGuidance {
    NONE,
    REPAIR_PAIRING,
    UPGRADE_DEVICE_SCOPE,
    OPERATE_ON_DESKTOP,
    CHECK_DESKTOP_RUNNING,
    FIX_GATEWAY_ADDRESS,
    UPGRADE_CLIENT_OR_DESKTOP,
    VERIFY_BEFORE_RESEND,
    WAIT_AND_RETRY,
    REVIEW_REQUEST,
}

/** 契约条目：`code` + `reason` + `retry` + `guidance` + `surface` 全部冻结。 */
data class ContractEntry(
    val code: String,
    val reason: String,
    val retry: ErrorRetry,
    val guidance: ErrorGuidance,
    val surface: ErrorSurface,
)

/** 一次具体失败的契约投影：冻结字段 + 结构化 metadata（键集合冻结，值不得含文案/密钥）。 */
data class ContractError(
    val code: String,
    val reason: String,
    val retry: ErrorRetry,
    val guidance: ErrorGuidance,
    val surface: ErrorSurface,
    val metadata: Map<String, String> = emptyMap(),
)

object ErrorContract {

    /** metadata 允许出现的键（冻结）：新增键必须同时改契约测试。 */
    val METADATA_KEYS: Set<String> = setOf(
        "gateway_code",
        "http_status",
        "transport",
        "retry_after_seconds",
        "method",
        "gateway_retryable",
    )

    /**
     * 按名/按 key 取资源的方法（冻结）。对这些方法，权限拒绝与资源不存在必须不可区分。
     * 写操作里带资源名的（setEnabled / remove / set_active）同样按资源面处理。
     */
    val RESOURCE_SCOPED_METHODS: Set<String> = setOf(
        "sessions.get",
        "sessions.timeline",
        "task.receipt",
        "skills.get",
        "mcp.servers.probe",
        "mcp.servers.setEnabled",
        "mcp.servers.remove",
        "skills.setEnabled",
        "models.profiles.set_active",
    )

    /** HTTP 403 回包里仍然属于「凭据问题」的 code（与 [DesktopLink.isCredentialFailure] 同一口径）。 */
    val HTTP_CREDENTIAL_DENY_CODES: Set<String> = setOf("unknown_token", "revoked")

    /** 契约条目全集（冻结）。新增 / 删除 / 改任一字段 = 破坏性变更，契约测试必须红。 */
    val ENTRIES: List<ContractEntry> = listOf(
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
        // ---------- 供应商面（自定义端点 / 官网 relay）：与网关码完全独立的一套 code ----------
        // 上游凭据：与设备令牌失效**必须**可区分，且永不引导重新配对（设备凭据与供应商 API Key 是两回事）。
        ContractEntry("PROVIDER_CREDENTIAL_REJECTED", "PROVIDER_CREDENTIAL_REJECTED", ErrorRetry.MANUAL, ErrorGuidance.REVIEW_REQUEST, ErrorSurface.CAPABILITY),
        ContractEntry("PROVIDER_THROTTLED", "PROVIDER_RATE_LIMIT_EXCEEDED", ErrorRetry.BACKOFF, ErrorGuidance.WAIT_AND_RETRY, ErrorSurface.REQUEST),
        ContractEntry("PROVIDER_QUOTA_EXHAUSTED", "PROVIDER_QUOTA_EXHAUSTED", ErrorRetry.MANUAL, ErrorGuidance.REVIEW_REQUEST, ErrorSurface.REQUEST),
        ContractEntry("PROVIDER_REQUEST_REJECTED", "PROVIDER_REQUEST_PARAMETERS_INVALID", ErrorRetry.NEVER, ErrorGuidance.REVIEW_REQUEST, ErrorSurface.REQUEST),
        ContractEntry("PROVIDER_UNAVAILABLE", "PROVIDER_TEMPORARILY_UNAVAILABLE", ErrorRetry.BACKOFF, ErrorGuidance.WAIT_AND_RETRY, ErrorSurface.REQUEST),
        ContractEntry("PROVIDER_SERVER_ERROR", "PROVIDER_INTERNAL_ERROR", ErrorRetry.MANUAL, ErrorGuidance.WAIT_AND_RETRY, ErrorSurface.REQUEST),
        // 上游不可达：六种传输失败六种 reason，不许塌缩成一句「网络异常」（与网关面同纪律）。
        ContractEntry("PROVIDER_UNREACHABLE", "PROVIDER_CONNECT_REFUSED", ErrorRetry.BACKOFF, ErrorGuidance.WAIT_AND_RETRY, ErrorSurface.TRANSPORT),
        ContractEntry("PROVIDER_UNREACHABLE", "PROVIDER_TIMEOUT", ErrorRetry.BACKOFF, ErrorGuidance.WAIT_AND_RETRY, ErrorSurface.TRANSPORT),
        ContractEntry("PROVIDER_UNREACHABLE", "PROVIDER_NETWORK_FAILURE", ErrorRetry.BACKOFF, ErrorGuidance.WAIT_AND_RETRY, ErrorSurface.TRANSPORT),
        ContractEntry("PROVIDER_UNREACHABLE", "PROVIDER_DNS_FAILURE", ErrorRetry.MANUAL, ErrorGuidance.REVIEW_REQUEST, ErrorSurface.TRANSPORT),
        ContractEntry("PROVIDER_UNREACHABLE", "PROVIDER_TLS_FAILURE", ErrorRetry.MANUAL, ErrorGuidance.REVIEW_REQUEST, ErrorSurface.TRANSPORT),
        ContractEntry("PROVIDER_UNREACHABLE", "PROVIDER_ADDRESS_INVALID", ErrorRetry.NEVER, ErrorGuidance.REVIEW_REQUEST, ErrorSurface.TRANSPORT),
        ContractEntry("PROVIDER_RESPONSE_SHAPE_UNRECOGNIZED", "PROVIDER_RESPONSE_SHAPE_UNRECOGNIZED", ErrorRetry.NEVER, ErrorGuidance.REVIEW_REQUEST, ErrorSurface.REQUEST),
        // 上游成功但没有正文 / 增量流中断：上游可能已接受并计费，重发前必须先核对。
        ContractEntry("PROVIDER_EMPTY_REPLY", "PROVIDER_COMPLETED_WITHOUT_TEXT", ErrorRetry.MANUAL, ErrorGuidance.VERIFY_BEFORE_RESEND, ErrorSurface.TURN),
        ContractEntry("PROVIDER_STREAM_INTERRUPTED", "PROVIDER_STREAM_TRUNCATED", ErrorRetry.MANUAL, ErrorGuidance.VERIFY_BEFORE_RESEND, ErrorSurface.TURN),
        ContractEntry("PROVIDER_STREAM_INTERRUPTED", "PROVIDER_STREAM_TRANSPORT_BROKEN", ErrorRetry.MANUAL, ErrorGuidance.VERIFY_BEFORE_RESEND, ErrorSurface.TURN),
        ContractEntry("PROVIDER_STREAM_INTERRUPTED", "PROVIDER_STREAM_PROTOCOL_VIOLATION", ErrorRetry.MANUAL, ErrorGuidance.VERIFY_BEFORE_RESEND, ErrorSurface.TURN),
        ContractEntry("PROVIDER_STREAM_INTERRUPTED", "PROVIDER_STREAM_TIMEOUT", ErrorRetry.MANUAL, ErrorGuidance.VERIFY_BEFORE_RESEND, ErrorSurface.TURN),
        ContractEntry("PROVIDER_ERROR_UNCLASSIFIED", "PROVIDER_ERROR_UNCLASSIFIED", ErrorRetry.NEVER, ErrorGuidance.REVIEW_REQUEST, ErrorSurface.REQUEST),
    )

    private val byKey: Map<Pair<String, String>, ContractEntry> =
        ENTRIES.associateBy { it.code to it.reason }

    /** 契约里查条目；查不到就是「有人绕过登记直接用了新 code/reason」，立刻炸而不是悄悄放行。 */
    fun entryOf(code: String, reason: String): ContractEntry =
        byKey[code to reason]
            ?: error("错误契约里没有登记 ($code, $reason)：新增错误必须先加进 ENTRIES")

    fun codes(): Set<String> = ENTRIES.map { it.code }.toSet()

    fun reasons(): Set<String> = ENTRIES.map { it.reason }.toSet()

    /** 资源面坍缩目标：权限拒绝与资源不存在共用这一条。 */
    private val resourceCollapse: ContractEntry =
        entryOf("RESOURCE_NOT_ACCESSIBLE", "RESOURCE_NOT_ACCESSIBLE")

    /** 网关字符串码 → 契约条目（冻结映射）。未知码一律 NEVER，绝不猜成可重试。 */
    private val gatewayCodeMap: Map<String, ContractEntry> = mapOf(
        "UNAUTHORIZED" to entryOf("AUTH_CREDENTIAL_REJECTED", "DEVICE_CREDENTIAL_REJECTED"),
        "SCOPE_MISSING" to entryOf("PERMISSION_SCOPE_INSUFFICIENT", "DEVICE_SCOPE_INSUFFICIENT"),
        "DEVICE_METHOD_NOT_ALLOWED" to entryOf("PERMISSION_METHOD_NOT_OPEN", "METHOD_NOT_OPEN_TO_DEVICE"),
        "METHOD_NOT_FOUND" to entryOf("GATEWAY_METHOD_UNSUPPORTED", "METHOD_NOT_SUPPORTED_BY_GATEWAY"),
        "NOT_FOUND" to entryOf("RESOURCE_NOT_ACCESSIBLE", "RESOURCE_NOT_ACCESSIBLE"),
        "INVALID_REQUEST" to entryOf("REQUEST_REJECTED", "REQUEST_PARAMETERS_INVALID"),
        "RATE_LIMITED" to entryOf("REQUEST_THROTTLED", "RATE_LIMIT_EXCEEDED"),
        "UNAVAILABLE" to entryOf("GATEWAY_UNAVAILABLE", "GATEWAY_TEMPORARILY_UNAVAILABLE"),
        "INTERNAL" to entryOf("GATEWAY_SERVER_ERROR", "GATEWAY_INTERNAL_ERROR"),
        "UNREACHABLE" to entryOf("GATEWAY_UNREACHABLE", "GATEWAY_CHANNEL_UNAVAILABLE"),
        "RESULT_UNCONFIRMED" to entryOf("TURN_RESULT_UNCONFIRMED", "TURN_RESULT_UNCONFIRMED"),
        "EMPTY_REPLY" to entryOf("TURN_EMPTY_REPLY", "TURN_COMPLETED_WITHOUT_TEXT"),
        "SHAPE_UNKNOWN" to entryOf("RESPONSE_SHAPE_UNRECOGNIZED", "RESPONSE_SHAPE_UNRECOGNIZED"),
    )

    fun classifyGatewayCode(gatewayCode: String): ContractEntry {
        val normalized = gatewayCode.trim().uppercase()
        gatewayCodeMap[normalized]?.let { return it }
        // 任意 *_NOT_FOUND 都是「资源面」：与权限拒绝同码，不泄露存在性。
        if (normalized.endsWith("_NOT_FOUND")) return resourceCollapse
        return entryOf("GATEWAY_ERROR_UNCLASSIFIED", "GATEWAY_ERROR_UNCLASSIFIED")
    }

    /** 资源面坍缩：权限拒绝 / 资源不存在 / 资源面网关码一律落到同一条。 */
    private fun collapseForResource(entry: ContractEntry): ContractEntry = when (entry.code) {
        "PERMISSION_SCOPE_INSUFFICIENT", "PERMISSION_METHOD_NOT_OPEN", "RESOURCE_NOT_ACCESSIBLE" -> resourceCollapse
        else -> entry
    }

    private fun build(entry: ContractEntry, metadata: Map<String, String>): ContractError {
        val safe = metadata.filterKeys { it in METADATA_KEYS }.filterValues { it.isNotBlank() }
        // 资源面不得带原始网关码 / HTTP 状态：带了就把「存在 / 不存在」重新泄露出去。
        val redacted = if (entry.surface == ErrorSurface.RESOURCE_ACCESS) {
            safe - "gateway_code" - "http_status"
        } else {
            safe
        }
        return ContractError(entry.code, entry.reason, entry.retry, entry.guidance, entry.surface, redacted)
    }

    /** 一次 RPC 结果 → 契约错误；成功（Ok）返回 null。 */
    fun classifyRpc(method: String, result: RpcResult): ContractError? = when (result) {
        is RpcResult.Ok -> null
        RpcResult.AuthRejected -> build(
            entryOf("AUTH_CREDENTIAL_REJECTED", "DEVICE_CREDENTIAL_REJECTED"),
            mapOf("method" to method),
        )
        RpcResult.Unreachable -> build(
            entryOf("GATEWAY_UNREACHABLE", "GATEWAY_CHANNEL_UNAVAILABLE"),
            mapOf("method" to method),
        )
        is RpcResult.ServerError -> build(
            collapseForResourceIfNeeded(method, classifyGatewayCode(result.code)),
            mapOf("method" to method, "gateway_code" to result.code),
        )
    }

    /** 带网关 `retryable` 提示的分类：提示只进 metadata，**不得**改变契约档位。 */
    fun classifyRpcError(method: String, error: RpcError): ContractError = build(
        collapseForResourceIfNeeded(method, classifyGatewayCode(error.code)),
        mapOf(
            "method" to method,
            "gateway_code" to error.code,
            "gateway_retryable" to error.retryable.toString(),
        ),
    )

    private fun collapseForResourceIfNeeded(method: String, entry: ContractEntry): ContractEntry =
        if (method in RESOURCE_SCOPED_METHODS) collapseForResource(entry) else entry

    /**
     * 一次 HTTP 失败 → 契约错误。
     *
     * [deviceCredentialSent] 决定 401 是不是「本机设备令牌」的判决：探测 / 配对码兑换被 401 拒绝
     * 不代表本机令牌失效（与 [DesktopLink.fail] 同一口径），两者必须是不同的 code。
     * [resourceScoped] 为 true 时，403（权限）与 404（不存在）坍缩成同一条。
     */
    fun classifyHttp(
        status: Int,
        transport: Http.TransportError?,
        deviceCredentialSent: Boolean,
        jsonCode: String = "",
        retryAfterSeconds: Long? = null,
        path: String = "",
        resourceScoped: Boolean = false,
    ): ContractError {
        val entry = when {
            status == 0 -> when (transport) {
                Http.TransportError.CONNECT_REFUSED -> entryOf("GATEWAY_UNREACHABLE", "GATEWAY_CONNECT_REFUSED")
                Http.TransportError.TIMEOUT -> entryOf("GATEWAY_UNREACHABLE", "GATEWAY_TIMEOUT")
                Http.TransportError.DNS -> entryOf("GATEWAY_UNREACHABLE", "GATEWAY_DNS_FAILURE")
                Http.TransportError.TLS -> entryOf("GATEWAY_UNREACHABLE", "GATEWAY_TLS_FAILURE")
                Http.TransportError.BAD_URL -> entryOf("GATEWAY_UNREACHABLE", "GATEWAY_ADDRESS_INVALID")
                else -> entryOf("GATEWAY_UNREACHABLE", "GATEWAY_NETWORK_FAILURE")
            }
            status == 401 ->
                if (deviceCredentialSent) entryOf("AUTH_CREDENTIAL_REJECTED", "DEVICE_CREDENTIAL_REJECTED")
                else entryOf("AUTH_REQUEST_REJECTED", "REQUEST_CREDENTIAL_REJECTED")
            status == 403 ->
                if (jsonCode.trim().lowercase() in HTTP_CREDENTIAL_DENY_CODES) entryOf("AUTH_CREDENTIAL_REJECTED", "DEVICE_CREDENTIAL_REJECTED")
                else entryOf("PERMISSION_SCOPE_INSUFFICIENT", "DEVICE_SCOPE_INSUFFICIENT")
            status == 404 -> entryOf("GATEWAY_METHOD_UNSUPPORTED", "METHOD_NOT_SUPPORTED_BY_GATEWAY")
            status == 502 || status == 503 || status == 504 -> entryOf("GATEWAY_UNAVAILABLE", "GATEWAY_TEMPORARILY_UNAVAILABLE")
            status in 500..599 -> entryOf("GATEWAY_SERVER_ERROR", "GATEWAY_INTERNAL_ERROR")
            else -> entryOf("GATEWAY_ERROR_UNCLASSIFIED", "GATEWAY_ERROR_UNCLASSIFIED")
        }
        val resolved = if (resourceScoped && (status == 403 || status == 404) &&
            entry.code != "AUTH_CREDENTIAL_REJECTED"
        ) resourceCollapse else entry
        val metadata = LinkedHashMap<String, String>()
        if (path.isNotBlank()) metadata["method"] = path
        metadata["http_status"] = status.toString()
        if (transport != null) metadata["transport"] = transport.name
        if (jsonCode.isNotBlank()) metadata["gateway_code"] = jsonCode
        if (retryAfterSeconds != null) metadata["retry_after_seconds"] = retryAfterSeconds.toString()
        return build(resolved, metadata)
    }

    /** 未配对（没有设备令牌）→ 契约错误；引导用户去配对，绝不自动重试。 */
    fun notPaired(): ContractError = build(
        entryOf("PAIRING_REQUIRED", "DEVICE_NOT_PAIRED"),
        emptyMap(),
    )

    // ---------- 供应商面分类（自定义端点 / 官网 relay） ----------

    /**
     * 供应商面 metadata：**只用冻结键**，且永不写 `gateway_code` / `gateway_retryable`
     * （那两个键只属于网关来源，写进去等于把两族混在一起），也永不回显上游原文 / 供应商码 / 响应体。
     * [method] 是 ASCII 路径标识（如 `custom.chat`），不是 UI 文案。
     */
    private fun providerMetadata(
        method: String,
        status: Int = 0,
        transport: Http.TransportError? = null,
        retryAfterSeconds: Long? = null,
    ): Map<String, String> {
        val metadata = LinkedHashMap<String, String>()
        if (method.isNotBlank()) metadata["method"] = method
        if (status > 0) metadata["http_status"] = status.toString()
        if (transport != null) metadata["transport"] = transport.name
        if (retryAfterSeconds != null) metadata["retry_after_seconds"] = retryAfterSeconds.toString()
        return metadata
    }

    /** 按已登记条目键投影：查不到立刻炸，绕不过登记（与 [entryOf] 同一纪律）。 */
    private fun providerEntry(code: String, reason: String, method: String): ContractError =
        build(entryOf(code, reason), providerMetadata(method))

    /**
     * 一次上游 HTTP 失败 → 契约错误（供应商面）。
     *
     * 401/403 一律是**供应商凭据**判决：与设备令牌失效（`AUTH_CREDENTIAL_REJECTED`）不同码不同 guidance，
     * 且**永不**引导重新配对。429 是 `BACKOFF`，但对话回合非幂等，重试闸门不会自动重发。
     * 2xx 不是 HTTP 失败（形状 / 空正文另有分类），落到这里就是「认不出来」，一律 NEVER。
     */
    fun classifyProviderHttp(
        status: Int,
        transport: Http.TransportError?,
        method: String,
        retryAfterSeconds: Long? = null,
    ): ContractError {
        val entry = when {
            status == 0 -> when (transport) {
                Http.TransportError.CONNECT_REFUSED -> entryOf("PROVIDER_UNREACHABLE", "PROVIDER_CONNECT_REFUSED")
                Http.TransportError.TIMEOUT -> entryOf("PROVIDER_UNREACHABLE", "PROVIDER_TIMEOUT")
                Http.TransportError.DNS -> entryOf("PROVIDER_UNREACHABLE", "PROVIDER_DNS_FAILURE")
                Http.TransportError.TLS -> entryOf("PROVIDER_UNREACHABLE", "PROVIDER_TLS_FAILURE")
                Http.TransportError.BAD_URL -> entryOf("PROVIDER_UNREACHABLE", "PROVIDER_ADDRESS_INVALID")
                else -> entryOf("PROVIDER_UNREACHABLE", "PROVIDER_NETWORK_FAILURE")
            }
            status == 401 || status == 403 -> entryOf("PROVIDER_CREDENTIAL_REJECTED", "PROVIDER_CREDENTIAL_REJECTED")
            status == 402 -> entryOf("PROVIDER_QUOTA_EXHAUSTED", "PROVIDER_QUOTA_EXHAUSTED")
            status == 429 -> entryOf("PROVIDER_THROTTLED", "PROVIDER_RATE_LIMIT_EXCEEDED")
            status in 300..499 -> entryOf("PROVIDER_REQUEST_REJECTED", "PROVIDER_REQUEST_PARAMETERS_INVALID")
            status == 502 || status == 503 || status == 504 -> entryOf("PROVIDER_UNAVAILABLE", "PROVIDER_TEMPORARILY_UNAVAILABLE")
            status in 500..599 -> entryOf("PROVIDER_SERVER_ERROR", "PROVIDER_INTERNAL_ERROR")
            else -> entryOf("PROVIDER_ERROR_UNCLASSIFIED", "PROVIDER_ERROR_UNCLASSIFIED")
        }
        return build(entry, providerMetadata(method, status, transport, retryAfterSeconds))
    }

    /** 上游回包形状无法识别（不是合法 Chat Completions / 缺 choices）→ 契约错误；永不自动重试。 */
    fun classifyProviderShape(method: String): ContractError =
        providerEntry("PROVIDER_RESPONSE_SHAPE_UNRECOGNIZED", "PROVIDER_RESPONSE_SHAPE_UNRECOGNIZED", method)

    /** 上游返回成功状态但没有正文 → 契约错误；上游可能已计费，重发前先核对。 */
    fun classifyProviderEmptyReply(method: String): ContractError =
        providerEntry("PROVIDER_EMPTY_REPLY", "PROVIDER_COMPLETED_WITHOUT_TEXT", method)

    /** 上游拒绝这次请求（参数 / 模型 ID / 路径 / 重定向等）→ 契约错误；永不自动重试。 */
    fun classifyProviderRequestRejected(method: String): ContractError =
        providerEntry("PROVIDER_REQUEST_REJECTED", "PROVIDER_REQUEST_PARAMETERS_INVALID", method)

    /**
     * 增量流中断 → 契约错误；[streamCode] 取自流式通道的真实中断码，四个已知码各自对应一个 reason，
     * **不认识的码不猜**（落到「认不出来」，NEVER）。已输出的正文由调用方原样保留，契约只给原因与重试档位。
     */
    fun classifyProviderStreamInterrupted(streamCode: String, method: String): ContractError =
        when (streamCode.trim().uppercase()) {
            "STREAM_TRUNCATED" -> providerEntry("PROVIDER_STREAM_INTERRUPTED", "PROVIDER_STREAM_TRUNCATED", method)
            "STREAM_INTERRUPTED" -> providerEntry("PROVIDER_STREAM_INTERRUPTED", "PROVIDER_STREAM_TRANSPORT_BROKEN", method)
            "STREAM_PROTOCOL" -> providerEntry("PROVIDER_STREAM_INTERRUPTED", "PROVIDER_STREAM_PROTOCOL_VIOLATION", method)
            "TIMEOUT" -> providerEntry("PROVIDER_STREAM_INTERRUPTED", "PROVIDER_STREAM_TIMEOUT", method)
            else -> providerEntry("PROVIDER_ERROR_UNCLASSIFIED", "PROVIDER_ERROR_UNCLASSIFIED", method)
        }

    /** 供应商面认不出来的失败 → 契约错误；永不自动重试，绝不猜成可重试。 */
    fun classifyProviderUnclassified(method: String): ContractError =
        providerEntry("PROVIDER_ERROR_UNCLASSIFIED", "PROVIDER_ERROR_UNCLASSIFIED", method)
}

/**
 * 重试闸门：**唯一**允许自动重试的入口。
 *
 * - `NEVER` → 不重试；`MANUAL` → 不重试且必须给引导；只有 `BACKOFF` + **幂等读** 才自动重试。
 * - 网关回包里的 `retryable` 永远进不了这个判定（它只是 metadata）。
 * - 非幂等调用（写 / 派工）即使错误是 BACKOFF 也不自动重试 —— 避免重复执行与重复计费。
 */
object ErrorRetryGate {
    const val MAX_ATTEMPTS = 3
    const val BASE_DELAY_MS = 200L
    const val MAX_DELAY_MS = 2_000L

    fun autoRetryAllowed(error: ContractError, idempotent: Boolean): Boolean =
        idempotent && error.retry == ErrorRetry.BACKOFF

    fun requiresUserAction(error: ContractError): Boolean = error.retry == ErrorRetry.MANUAL

    /** 指数退避：第 n 次失败后的等待 = base * 2^(n-1)，封顶 [maxMs]；n < 1 表示没有失败过，不等待。 */
    fun backoffDelayMs(attempt: Int, baseMs: Long = BASE_DELAY_MS, maxMs: Long = MAX_DELAY_MS): Long {
        if (attempt < 1) return 0L
        val shift = (attempt - 1).coerceIn(0, 16)
        val raw = if (shift >= 62) maxMs else baseMs shl shift
        return raw.coerceIn(0L, maxMs)
    }

    /**
     * 按契约档位真实执行：成功即返回；失败只有满足 [autoRetryAllowed] 才退避后再试。
     * [sleep] 可注入，单测据此断言「有没有真的等、等了多久」，不依赖墙钟。
     */
    suspend fun <T> run(
        idempotent: Boolean,
        maxAttempts: Int = MAX_ATTEMPTS,
        sleep: suspend (Long) -> Unit = { delay(it) },
        classify: (T) -> ContractError?,
        attempt: suspend (Int) -> T,
    ): T {
        require(maxAttempts >= 1) { "maxAttempts 至少 1" }
        var n = 1
        var result = attempt(n)
        while (n < maxAttempts) {
            val error = classify(result) ?: return result
            if (!autoRetryAllowed(error, idempotent)) return result
            sleep(backoffDelayMs(n))
            n += 1
            result = attempt(n)
        }
        return result
    }
}
