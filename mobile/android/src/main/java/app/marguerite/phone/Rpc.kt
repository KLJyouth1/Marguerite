package app.marguerite.phone

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/**
 * 网关 JSON-RPC v3 通道（/ws）。帧契约逐字对齐 core/src/gateway/protocol.rs：
 * 服务端先发 {type:"event",event:"connect.challenge"}，客户端回
 * {type:"req",method:"connect",params:{minProtocol,maxProtocol,auth:{token}}}；
 * 成功得 HelloOk（features.methods = 服务端支持面），token 不符回 UNAUTHORIZED。
 *
 * 配对凭证：/ws 握手同时认**网关主令牌**与**设备令牌**（core `server.rs::await_connect`
 * → `device_principal_for`）；设备令牌的连接按 `node/scope_map.rs` 逐方法过 NodeScope，
 * 未登记的方法一律拒绝。因此 `sandbox.status` / `workspace.status` 这类 Observe 方法
 * 在默认设备作用域下可调，写操作则可能回 `SCOPE_MISSING` / `DEVICE_METHOD_NOT_ALLOWED`。
 * 这些拒绝都要如实展示，不得在 UI 上伪装成已同步。
 */
sealed class RpcResult {
    data class Ok(val payload: JVal) : RpcResult()
    /** 帧级/业务级失败（res.ok=false），code/message 原样带出。 */
    data class ServerError(val code: String, val message: String, val payload: JVal) : RpcResult()
    /** connect 握手被拒（UNAUTHORIZED）：令牌无效 / 已被吊销 / 已换发。设备令牌本身是能驱动 RPC 面的。 */
    object AuthRejected : RpcResult()
    /** 连不上 / 通道断开 / 超时：不猜原因。 */
    object Unreachable : RpcResult()
}

/**
 * 通道状态机（纯逻辑，注入 [RpcPipe] 即可在 JVM 单测脚本化整场对话）。
 * 线程约定：同一时刻只允许一个调用方驱动（GatewayRpc 里用 Mutex 串行化）。
 */
class RpcChannel(private val pipe: RpcPipe, private val token: String, private val clientName: String = "marguerite-android") {
    private var seq = 0
    private val pendingEvents = ArrayDeque<RpcEventFrame>()
    @Volatile var methods: List<String> = emptyList(); private set

    sealed class Handshake {
        data class Hello(val methods: List<String>, val tickMs: Long, val self: DeviceSelf?) : Handshake()
        /** 服务端明确回 error 帧（UNAUTHORIZED / INVALID_REQUEST…）。 */
        data class Rejected(val code: String, val message: String) : Handshake()
        /** 通道断开或超时，没拿到任何判决。 */
        data class Broken(val reason: String) : Handshake()
    }

    private fun nextId(): String = "r${++seq}"

    /** 握手：等 challenge → 发 connect → 等 HelloOk。 */
    fun handshake(readTimeoutMs: Long = 8000): Handshake {
        // 1) 等 connect.challenge（服务端可能先发 tick/其他事件，逐帧忽略）。
        val deadline = System.currentTimeMillis() + readTimeoutMs
        var sawChallenge = false
        while (!sawChallenge) {
            val left = deadline - System.currentTimeMillis()
            if (left <= 0) return Handshake.Broken("等待 connect.challenge 超时")
            val line = pipe.read(left) ?: return Handshake.Broken("通道在握手中断开")
            val f = Json.parseOrNull(line) as? JVal.JObj ?: continue
            if (f.str("type") == "event" && f.str("event") == "connect.challenge") sawChallenge = true
        }
        // 2) connect req（字段名与 parse_connect_params 一致）。
        val id = nextId()
        val frame = JVal.obj(
            "type" to JVal.str("req"),
            "id" to JVal.str(id),
            "method" to JVal.str("connect"),
            "params" to JVal.obj(
                "minProtocol" to JVal.num(3),
                "maxProtocol" to JVal.num(3),
                "client" to JVal.obj("name" to JVal.str(clientName)),
                "auth" to JVal.obj("token" to JVal.str(token)),
            ),
        )
        if (!pipe.write(Json.write(frame))) return Handshake.Broken("发送 connect 失败")
        // 3) 等 id 匹配的 res：ok=true 是 HelloOk；ok=false 带 code 即判决。
        while (true) {
            val left = deadline - System.currentTimeMillis()
            if (left <= 0) return Handshake.Broken("等待 connect 应答超时")
            val line = pipe.read(left) ?: return Handshake.Broken("等待 connect 应答时断开")
            val f = Json.parseOrNull(line) as? JVal.JObj ?: continue
            if (f.str("type") != "res" || f.str("id") != id) continue
            if (f.bool("ok")) {
                val ms = f.obj("features")?.arr("methods")?.mapNotNull { it.asStr() } ?: emptyList()
                val tick = f.obj("policy")?.intLoose("tick_interval_ms")?.toLong() ?: 30_000L
                // 身份如实回报：设备令牌拿 kind=device + scopes，本地 owner 拿 kind=local。
                val self = parseDeviceSelf(f.obj("auth")?.obj("principal"))
                methods = ms
                return Handshake.Hello(ms, tick, self)
            }
            val e = rpcErrorFrameError(f)
            return Handshake.Rejected(e?.code ?: "UNKNOWN", e?.message ?: "握手被拒绝")
        }
    }

    /** 一次业务调用：req → 等 id 匹配的 res；期间自动回 JSON 层 ping、忽略事件帧。 */
    fun call(method: String, params: JVal, timeoutMs: Long = 10_000): RpcResult {
        val id = nextId()
        val frame = JVal.obj(
            "type" to JVal.str("req"),
            "id" to JVal.str(id),
            "method" to JVal.str(method),
            "params" to params,
        )
        if (!pipe.write(Json.write(frame))) return RpcResult.Unreachable
        val deadline = System.currentTimeMillis() + timeoutMs
        while (true) {
            val left = deadline - System.currentTimeMillis()
            if (left <= 0) return RpcResult.Unreachable
            val line = pipe.read(left) ?: return RpcResult.Unreachable
            val f = Json.parseOrNull(line) as? JVal.JObj ?: continue
            when (f.str("type")) {
                "ping" -> pipe.write("""{"type":"pong"}""")
                "event" -> {
                    val payload = f.obj("payload") ?: JVal.EMPTY_OBJ
                    pendingEvents.addLast(RpcEventFrame(f.str("event"), payload))
                }
                "res" -> if (f.str("id") == id) {
                    if (f.bool("ok")) return RpcResult.Ok(f.obj("payload") ?: f)
                    val e = rpcErrorFrameError(f)
                    val code = e?.code ?: "UNKNOWN"
                    if (code == "UNAUTHORIZED") return RpcResult.AuthRejected
                    return RpcResult.ServerError(code, e?.message ?: "调用失败", f.obj("payload") ?: JVal.EMPTY_OBJ)
                }
            }
        }
    }

    /** Read the next event frame; response frames for unrelated calls are ignored. */
    fun nextEvent(timeoutMs: Long = 10_000): RpcEventFrame? {
        pendingEvents.removeFirstOrNull()?.let { return it }
        val deadline = System.currentTimeMillis() + timeoutMs
        while (true) {
            val left = deadline - System.currentTimeMillis()
            if (left <= 0) return null
            val line = pipe.read(left) ?: return null
            val f = Json.parseOrNull(line) as? JVal.JObj ?: continue
            when (f.str("type")) {
                "ping" -> pipe.write("""{"type":"pong"}""")
                "event" -> {
                    val payload = f.obj("payload") ?: JVal.EMPTY_OBJ
                    return RpcEventFrame(f.str("event"), payload)
                }
            }
        }
    }

    fun close() = pipe.close()
}

/** ws:// 地址推导：http→ws、https→wss，端口沿用（adb reverse 场景即 127.0.0.1:18790）。 */
fun wsUrlFrom(origin: String): String {
    val trimmed = origin.trimEnd('/')
    return when {
        trimmed.startsWith("https://") -> "wss://" + trimmed.removePrefix("https://") + "/ws"
        trimmed.startsWith("http://") -> "ws://" + trimmed.removePrefix("http://") + "/ws"
        trimmed.startsWith("ws://") || trimmed.startsWith("wss://") -> trimmed.trimEnd('/') + "/ws"
        else -> "ws://" + trimmed + "/ws"
    }
}

/**
 * UI 与 RPC 通道之间的桥：持有可观察状态，负责连接复用、缓存与乐观更新回滚。
 * 一切绿勾/计数只在真实 res 帧到达后才更新；失败一律落到 lastError + 诚实 phase。
 */
class GatewayRpc(private val model: AppModel) {
    var phase by mutableStateOf(RpcPhase.IDLE); private set
    var statusText by mutableStateOf(RpcPhase.IDLE.detail()); private set
    var methods by mutableStateOf(listOf<String>()); private set
    var lastSync by mutableStateOf(0L)

    var servers by mutableStateOf(listOf<McpRow>()); private set
    var catalog by mutableStateOf(listOf<McpCatalogEntry>()); private set
    var serverTools by mutableStateOf(mapOf<String, McpServerTools>()); private set
    var skills by mutableStateOf(listOf<SkillRow>()); private set
    var busy by mutableStateOf(false); private set

    var grants by mutableStateOf(parseGrantMap(model.vault.read(KEY_GRANTS))); private set

    /**
     * 最近一次 RPC 结果的契约投影（`code` / `reason` / `retry` / `metadata` 冻结口径）；成功即 null。
     * 只做决策与观测用，**不改任何既有呈现**（四态文案仍由 `chatFailureView` / `rpcErrorText` 负责）。
     */
    var lastContractError by mutableStateOf<ContractError?>(null); private set

    private var channel: RpcChannel? = null
    private val lock = Any()

    companion object {
        const val KEY_GRANTS = "mcpGrants"
        /** 桌面会话单次回读上限（core `sessions_list` 读 `limit`，上限 200）。 */
        const val DESKTOP_SESSION_LIMIT = 20

        internal fun matchesTerminalEvent(frame: RpcEventFrame, sessionKey: String, taskId: String): Boolean {
            val p = frame.payload
            val eventSession = p.str("session_key").ifBlank { p.str("key") }
            val eventTask = p.str("task_id").ifBlank { p.str("turn_id") }
            if (eventSession.isNotBlank() && eventSession != sessionKey) return false
            if (taskId.isNotBlank() && eventTask.isNotBlank() && eventTask != taskId) return false
            return frame.event == "session.event.done" || frame.event == "chat.done" || frame.event == "session.event.error"
        }
    }

    /** 只有握手成功且服务端在 features.methods 里列出该方法才算「支持」；未连接一律 false。 */
    fun supports(method: String): Boolean = phase == RpcPhase.READY && methods.contains(method)

    /** 建立/复用通道。非阻塞语义由调用方（viewModel 协程）承担；返回 false = 当前不可用。 */
    private fun ensureChannel(): Boolean {
        channel?.let { return true }
        val d = model.desktop
        // 凭据在场就值得握手：失效标记不销毁令牌，被标记后仍要如实拿到网关的判决（而不是谎称「尚未配对」）。
        if (!d.credentialPresent) {
            phase = RpcPhase.IDLE
            statusText = "尚未配对：先在「连接设备」完成配对，再尝试 RPC 通道。"
            return false
        }
        phase = RpcPhase.CONNECTING
        statusText = RpcPhase.CONNECTING.detail()
        return try {
            val pipe = WsSocket.connect(wsUrlFrom(d.origin), 4000)
            val ch = RpcChannel(pipe, d.token)
            when (val hs = ch.handshake()) {
                is RpcChannel.Handshake.Hello -> {
                    channel = ch
                    methods = hs.methods
                    BridgeCtl.self = hs.self
                    phase = RpcPhase.READY
                    statusText = RpcPhase.READY.detail()
                    // 握手成功 = 网关真的接受了这份令牌：失效标记跟着真实回执清掉（与 HTTP 路径同一口径）。
                    d.clearPairingInvalid()
                    true
                }
                is RpcChannel.Handshake.Rejected -> {
                    ch.close()
                    channel = null
                    BridgeCtl.self = null
                    phase = if (hs.code == "UNAUTHORIZED") RpcPhase.RPC_UNAUTHORIZED else RpcPhase.UNREACHABLE
                    statusText = if (hs.code == "UNAUTHORIZED") RpcPhase.RPC_UNAUTHORIZED.detail() else "握手被拒绝（${hs.code}）：${hs.message}"
                    // 与 HTTP 401 同一口径：落「配对已失效」标记、绝不清令牌；权限不足（SCOPE_MISSING 等）不算凭据失效。
                    if (hs.code == "UNAUTHORIZED") d.markPairingInvalid()
                    false
                }
                is RpcChannel.Handshake.Broken -> {
                    ch.close()
                    channel = null
                    phase = RpcPhase.UNREACHABLE
                    statusText = RpcPhase.UNREACHABLE.detail() + "（${hs.reason}）"
                    false
                }
            }
        } catch (e: Exception) {
            channel = null
            phase = RpcPhase.UNREACHABLE
            statusText = RpcPhase.UNREACHABLE.detail() + "（${e.message ?: e.javaClass.simpleName}）"
            false
        }
    }

    /** 结果驱动的连接失效：Unreachable/AuthRejected 后旧通道不再复用。 */
    private fun dropChannelIf(r: RpcResult) {
        if (r === RpcResult.Unreachable) {
            synchronized(lock) {
                channel?.close()
                channel = null
                if (phase == RpcPhase.READY) {
                    phase = RpcPhase.UNREACHABLE
                    statusText = RpcPhase.UNREACHABLE.detail()
                }
                // 通道一断，桌面会话的旧回包与旧详情一律作废：不得让它们继续冒充当前状态。
                desktopSessions = null
                desktopDetail = null
            }
        } else if (r === RpcResult.AuthRejected) {
            synchronized(lock) {
                channel?.close()
                channel = null
                phase = RpcPhase.RPC_UNAUTHORIZED
                statusText = RpcPhase.RPC_UNAUTHORIZED.detail()
                desktopSessions = null
                desktopDetail = null
                // 与 HTTP 401 同一口径：落「配对已失效」标记、绝不清令牌。
                model.desktop.markPairingInvalid()
            }
        }
    }

    /** 发起调用（含 ensure）；线程外统一在 IO 上跑。 */
    private suspend fun invoke(method: String, params: JVal, timeoutMs: Long = 10_000): RpcResult = withContext(Dispatchers.IO) {
        synchronized(lock) {
            if (!ensureChannel()) {
                val denied = when (phase) {
                    RpcPhase.RPC_UNAUTHORIZED -> RpcResult.AuthRejected
                    else -> RpcResult.Unreachable
                }
                lastContractError = ErrorContract.classifyRpc(method, denied)
                return@withContext denied
            }
            val ch = channel
            if (ch == null) {
                lastContractError = ErrorContract.classifyRpc(method, RpcResult.Unreachable)
                return@withContext RpcResult.Unreachable
            }
            val r = ch.call(method, params, timeoutMs)
            dropChannelIf(r)
            lastContractError = ErrorContract.classifyRpc(method, r)
            r
        }
    }

    internal suspend fun invokeForModel(method: String, params: JVal, timeoutMs: Long = 10_000): RpcResult =
        invoke(method, params, timeoutMs)

    /**
     * Wait for a terminal turn event. The caller's chat.send response has already
     * been consumed; only matching session/task IDs can complete this turn.
     */
    internal suspend fun awaitTerminalEvent(sessionKey: String, taskId: String, timeoutMs: Long): DesktopTerminalEvent {
        val deadline = System.currentTimeMillis() + timeoutMs
        return withContext(Dispatchers.IO) {
            var outcome: DesktopTerminalEvent? = null
            synchronized(lock) {
                val ch = channel
                if (ch == null) {
                    outcome = DesktopTerminalEvent.Disconnected
                }
                while (outcome == null) {
                    val left = deadline - System.currentTimeMillis()
                    if (left <= 0) {
                        outcome = DesktopTerminalEvent.Timeout
                        break
                    }
                    val frame = try { ch!!.nextEvent(left) } catch (e: Exception) { null }
                    if (frame == null) {
                        if (System.currentTimeMillis() >= deadline) {
                            outcome = DesktopTerminalEvent.Timeout
                        } else {
                            dropChannelIf(RpcResult.Unreachable)
                            outcome = DesktopTerminalEvent.Disconnected
                        }
                        break
                    }
                    val p = frame.payload
                    val eventTask = p.str("task_id").ifBlank { p.str("turn_id") }
                    if (!matchesTerminalEvent(frame, sessionKey, taskId)) continue
                    when (frame.event) {
                        "session.event.done", "chat.done" -> {
                            val text = p.str("text_snapshot").ifBlank { p.str("text") }
                            outcome = if (text.isNotBlank()) {
                                DesktopTerminalEvent.Done(text, eventTask)
                            } else {
                                DesktopTerminalEvent.Error("EMPTY_REPLY", "桌面完成事件没有正文；未写入伪造回复。")
                            }
                        }
                        "session.event.error" -> outcome = DesktopTerminalEvent.Error(
                            p.str("code").ifBlank { "DESKTOP_TURN_FAILED" },
                            p.str("message").ifBlank { "桌面模型本轮失败；未生成 assistant 消息。" },
                        )
                    }
                }
            }
            outcome ?: DesktopTerminalEvent.Disconnected
        }
    }

    // ---------- 桌面会话（只读回读；默认 Observe 档即可调） ----------

    /**
     * `sessions.list` 的最近一次回读。通道非 READY / 读取失败时一律置 null：
     * 旧回包不得继续冒充当前状态（渲染侧另有 [desktopSessionsVisible] 闸门，这里是状态侧的第二道）。
     */
    var desktopSessions by mutableStateOf<DesktopSessionsSnapshot?>(null); private set
    var desktopSessionsBusy by mutableStateOf(false); private set
    var desktopSessionsFailure by mutableStateOf<DesktopReadFailure?>(null); private set
    /** 最近一次真实成功回执（帧 ok 且 payload 未自报失败）；0 = 从未成功过。 */
    var desktopSessionsLastSuccess by mutableStateOf(0L); private set
    var desktopDetail by mutableStateOf<DesktopSessionDetail?>(null); private set
    var desktopDetailBusy by mutableStateOf(false); private set

    /**
     * 回读桌面会话列表。权限不足 / 方法不开放 / 令牌失效 / 网关不可达四种失败一律只记
     * [desktopSessionsFailure]（code 原样），**绝不清设备凭据、绝不写回旧数据**。
     *
     * 降级特例：`sessions_list` 在会话库读失败时回 `{ok:false, degraded:true, error, sessions:[台账兜底]}`，
     * 而 `ok_frame` 会把它提升成帧级失败 —— 台账行仍是真的，必须从 `ServerError.payload` 里读出来并标降级，
     * 既不能当成「桌面没有会话」，也不能算成功回执。
     */
    suspend fun refreshDesktopSessions(): RpcResult {
        desktopSessionsBusy = true
        try {
            val r = invoke("sessions.list", JVal.obj("limit" to JVal.num(DESKTOP_SESSION_LIMIT)))
            when (r) {
                is RpcResult.Ok -> {
                    val snapshot = parseDesktopSessions(r.payload, now())
                    desktopSessions = snapshot
                    val failure = desktopPayloadFailure(r.payload)
                    desktopSessionsFailure = if (failure != null) DesktopReadFailure(failure.first, failure.second, now()) else null
                    if (failure == null && snapshot.payloadOk != false) desktopSessionsLastSuccess = now()
                }
                is RpcResult.ServerError -> {
                    val snapshot = parseDesktopSessions(r.payload, now())
                    if (snapshot.shapeKnown) {
                        desktopSessions = snapshot.copy(payloadOk = false, error = snapshot.error.ifBlank { r.message })
                    } else {
                        desktopSessions = null
                    }
                    desktopSessionsFailure = DesktopReadFailure(r.code, r.message, now())
                }
                RpcResult.AuthRejected -> {
                    desktopSessions = null
                    desktopSessionsFailure = DesktopReadFailure("UNAUTHORIZED", "", now())
                }
                RpcResult.Unreachable -> {
                    desktopSessions = null
                    desktopSessionsFailure = DesktopReadFailure("UNREACHABLE", "", now())
                }
            }
            return r
        } finally {
            desktopSessionsBusy = false
        }
    }

    /**
     * 单个会话的终态回读：`sessions.get`（元信息）+ `sessions.timeline`（执行时间轴）+
     * `task.receipt`（交付回执）。三个来源各自如实报状态；通道中途断开/被拒后，
     * 后续方法**没有发出去**，记 [DesktopRead.Skipped] 而不是「已失败」或「已读」。
     */
    suspend fun loadDesktopSessionDetail(key: String): DesktopSessionDetail {
        desktopDetailBusy = true
        desktopDetail = null
        try {
            var channelGone: String? = null
            suspend fun <T> read(method: String, params: JVal, parse: (JVal) -> T?): DesktopRead<T> {
                val gone = channelGone
                if (gone != null) return DesktopRead.Skipped(gone)
                val r = invoke(method, params)
                when (r) {
                    RpcResult.Unreachable -> channelGone = "通道已断开，后续方法未发出"
                    RpcResult.AuthRejected -> channelGone = "令牌被网关拒绝，后续方法未发出"
                    else -> Unit
                }
                return desktopReadSource(r, parse)
            }
            val meta = read("sessions.get", JVal.obj("key" to JVal.str(key))) { parseDesktopSessionMeta(it) }
            val timeline = read(
                "sessions.timeline",
                JVal.obj("session" to JVal.str(key), "limit" to JVal.num(DESKTOP_SESSION_LIMIT)),
            ) { parseDesktopTimeline(it) }
            val receipt = read("task.receipt", JVal.obj("sessionKey" to JVal.str(key))) { parseDesktopReceipt(it) }
            val detail = DesktopSessionDetail(key, meta, timeline, receipt, now())
            desktopDetail = detail
            return detail
        } finally {
            desktopDetailBusy = false
        }
    }

    // ---------- MCP ----------

    /** 拉取 servers + status + tools 三张表并合并；任一步失败都如实留在错误态。 */
    suspend fun refreshMcp(): RpcResult {
        busy = true
        try {
            val list = invoke("mcp.servers.list", JVal.EMPTY_OBJ)
            if (list !is RpcResult.Ok) return list
            val (rows, cat) = parseMcpServers(list.payload)
            val status = invoke("mcp.servers.status", JVal.EMPTY_OBJ)
            val tools = invoke("mcp.tools.list", JVal.EMPTY_OBJ)
            servers = if (status is RpcResult.Ok) mergeMcpHealth(rows, parseMcpStatus(status.payload)) else rows
            catalog = cat
            if (tools is RpcResult.Ok) {
                val (_, byServer) = parseToolsList(tools.payload)
                serverTools = byServer
                // tools.list 的 per-server count 更贴近「现在真的枚举到了几个」。
                servers = servers.map { r -> byServer[r.name]?.let { t -> if (t.ok) r.copy(toolCount = t.tools.size) else r } ?: r }
            }
            lastSync = now()
            return list
        } finally {
            busy = false
        }
    }

    /** 乐观切换 + 失败回滚：UI 先见到状态，网关拒绝时立刻恢复并带出错误码。 */
    suspend fun setServerEnabled(name: String, enabled: Boolean): RpcResult {
        val snapshot = servers
        servers = snapshot.map { if (it.name == name) it.copy(enabled = enabled) else it }
        val r = invoke("mcp.servers.setEnabled", JVal.obj("name" to JVal.str(name), "enabled" to JVal.bool(enabled)))
        if (r is RpcResult.Ok) {
            // 响应就是最新的 servers.list；运行时状态刚被本次调用改动，重新问一次 status。
            val (rows, cat) = parseMcpServers(r.payload)
            catalog = cat
            val toggled = rows.map { if (it.name == name) it.copy(health = McpHealth.NOT_STARTED, toolCount = null) else it }
            servers = toggled
            val status = invoke("mcp.servers.status", JVal.EMPTY_OBJ)
            if (status is RpcResult.Ok) servers = mergeMcpHealth(toggled, parseMcpStatus(status.payload))
        } else {
            servers = snapshot
        }
        return r
    }

    suspend fun addServer(name: String, url: String, command: String, args: List<String>, env: Map<String, String>): RpcResult {
        val params = LinkedHashMap<String, JVal>()
        params["name"] = JVal.str(name)
        if (url.isNotEmpty()) params["url"] = JVal.str(url)
        if (command.isNotEmpty()) params["command"] = JVal.str(command)
        if (args.isNotEmpty()) params["args"] = JVal.arr(args.map { JVal.str(it) })
        if (env.isNotEmpty()) params["env"] = JVal.obj(*env.map { (k, v) -> k to JVal.str(v) }.toTypedArray())
        val r = invoke("mcp.servers.add", JVal.JObj(params))
        if (r is RpcResult.Ok) {
            val (rows, cat) = parseMcpServers(r.payload)
            servers = rows
            catalog = cat
        }
        return r
    }

    suspend fun removeServer(name: String): RpcResult {
        val r = invoke("mcp.servers.remove", JVal.obj("name" to JVal.str(name)))
        if (r is RpcResult.Ok) {
            val (rows, cat) = parseMcpServers(r.payload)
            servers = rows
            catalog = cat
            serverTools = serverTools.filterKeys { it != name }
        }
        return r
    }

    /** mcp.servers.probe：真实连一次并回工具清单；错误码原样进 UI。 */
    suspend fun probeServer(name: String): RpcResult {
        val r = invoke("mcp.servers.probe", JVal.obj("name" to JVal.str(name)))
        if (r is RpcResult.Ok) {
            val tools = r.payload.arr("tools").mapNotNull { it.asStr() }
            serverTools = serverTools + (name to McpServerTools(name, r.payload.bool("ok", true), tools, r.payload.str("error")))
            servers = servers.map { if (it.name == name) it.copy(toolCount = tools.size, health = if (r.payload.bool("ok", true)) McpHealth.READY else it.health) else it }
        }
        return r
    }

    // ---------- skills ----------

    suspend fun refreshSkills(): RpcResult {
        busy = true
        try {
            val r = invoke("skills.list", JVal.EMPTY_OBJ)
            if (r is RpcResult.Ok) {
                skills = parseSkillsList(r.payload)
                lastSync = now()
            }
            return r
        } finally {
            busy = false
        }
    }

    suspend fun getSkill(name: String): RpcResult =
        invoke("skills.get", JVal.obj("name" to JVal.str(name)))

    suspend fun setSkillEnabled(name: String, enabled: Boolean): RpcResult {
        val snapshot = skills
        skills = snapshot.map { if (it.name == name) it.copy(enabled = enabled) else it }
        val r = invoke("skills.setEnabled", JVal.obj("name" to JVal.str(name), "enabled" to JVal.bool(enabled)))
        if (r is RpcResult.Ok && !r.payload.bool("ok", true)) skills = snapshot // {ok:false,code:…} 被帧层放行时也回滚
        if (r !is RpcResult.Ok) skills = snapshot
        return r
    }

    /** skills.install：identifier 仅接受 http(s) URL（core 行为），source 固定 "url"。 */
    suspend fun installSkill(identifier: String): RpcResult = invoke(
        "skills.install",
        JVal.obj("identifier" to JVal.str(identifier), "source" to JVal.str("url")),
    ).also { if (it is RpcResult.Ok) refreshSkills() }

    /** skills.create：{name, description, prompt_template, triggers}，与 core 参数名一致。 */
    suspend fun createSkill(name: String, description: String, promptTemplate: String, triggers: List<String>): RpcResult = invoke(
        "skills.create",
        JVal.obj(
            "name" to JVal.str(name),
            "description" to JVal.str(description),
            "prompt_template" to JVal.str(promptTemplate),
            "triggers" to JVal.arr(triggers.map { JVal.str(it) }),
        ),
    ).also { if (it is RpcResult.Ok) refreshSkills() }

    // ---------- sandbox.status（运行环境/隔离后端的真实读数） ----------

    /** null = 还没读过；非 null 且 reachable=false 表示读过但失败。UI 只认这两种真实态。 */
    var sandbox by mutableStateOf<SandboxStatusProbe?>(null); private set
    var sandboxBusy by mutableStateOf(false); private set

    /**
     * 读 `sandbox.status`（无参数）。失败也写回一条 reachable=false 的探针，
     * 让卡片能显示「未知（未接通）」+ 可执行提示，而不是沿用上一次的绿。
     *
     * 重试口径由 [ErrorRetryGate] 独家判定：`sandbox.status` 是**幂等只读**，所以只有
     * `retry=BACKOFF`（传输不可达 / 限流 / 网关暂时不可用）才会退避重试一次；
     * 权限不足、令牌失效、参数被拒等 `MANUAL` / `NEVER` 一律不重试。
     */
    suspend fun refreshSandboxStatus(): RpcResult {
        sandboxBusy = true
        try {
            val r = ErrorRetryGate.run(
                idempotent = true,
                maxAttempts = 2,
                classify = { result -> ErrorContract.classifyRpc("sandbox.status", result) },
                attempt = { invoke("sandbox.status", JVal.EMPTY_OBJ) },
            )
            sandbox = when (r) {
                is RpcResult.Ok -> parseSandboxStatus(r.payload, now())
                is RpcResult.ServerError -> failedSandboxStatus(rpcErrorText(r.code, r.message), now())
                RpcResult.AuthRejected -> failedSandboxStatus(
                    "设备令牌被网关拒绝（UNAUTHORIZED）；请在桌面端重新签发配对码后再试。", now(),
                )
                RpcResult.Unreachable -> failedSandboxStatus(
                    "连不上桌面网关（${model.desktop.origin}）；确认桌面端在运行、USB 端口转发已建立。", now(),
                )
            }
            return r
        } finally {
            sandboxBusy = false
        }
    }

    // ---------- 工具粒度授权（仅本机持久化，绝不假装写到了服务端） ----------

    fun grantOf(server: String, tool: String): Grant = grants[grantKey(server, tool)] ?: Grant.UNSET

    fun setGrant(server: String, tool: String, grant: Grant) {
        val next = LinkedHashMap(grants)
        val key = grantKey(server, tool)
        if (grant == Grant.UNSET) next.remove(key) else next[key] = grant
        grants = next
        model.vault.write(KEY_GRANTS, serializeGrantMap(next))
    }

    /** 配对撤销/更换后调用：旧通道作废，状态清零。 */
    fun reset(reason: String) {
        synchronized(lock) {
            channel?.close()
            channel = null
        }
        methods = emptyList()
        servers = emptyList()
        catalog = emptyList()
        serverTools = emptyMap()
        skills = emptyList()
        sandbox = null
        // 重新配对 / 撤销后旧桌面会话回执作废：新配对必须重新取得回执，不得沿用上一段的行。
        desktopSessions = null
        desktopSessionsFailure = null
        desktopSessionsLastSuccess = 0L
        desktopDetail = null
        lastContractError = null
        phase = RpcPhase.IDLE
        statusText = reason
    }
}
