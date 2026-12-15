package app.marguerite.phone

/**
 * RPC 报文的纯解析层：输入 [JVal]（Json.kt），输出 UI 可直接渲染的行模型。
 * 字段名逐一对齐 core/src/gateway/mcp.rs / skills.rs 的实际返回与
 * webui/src/views/McpView.vue 的调用面；缺失字段一律给出「未上报」而不是编造。
 */

/** 服务端错误（res.ok=false 的 error 块），code 原样保留供 UI 展示。 */
data class RpcError(val code: String, val message: String, val retryable: Boolean)

fun rpcErrorFrameError(obj: JVal?): RpcError? {
    val e = obj?.obj("error") ?: return null
    // code 可能是数字（Epic A 信封 1404/2401…），字符串与数字都收。
    val code = e.str("code").ifEmpty { e.opt("code")?.asInt()?.toString() ?: "" }.ifEmpty { "UNKNOWN" }
    return RpcError(code, e.str("message"), e.bool("retryable"))
}

/** 错误码 → 诚实中文文案（未知码回显原始 code，不粉饰）。 */
fun rpcErrorText(code: String, message: String): String = when (code) {
    "UNAUTHORIZED" -> "网关拒绝了本次连接凭证（UNAUTHORIZED）：设备令牌无效、已撤销或未配对，请在桌面端重新签发配对码。"
    "NOT_FOUND", "METHOD_NOT_FOUND" -> "网关不支持该方法（$code），桌面端版本可能过旧。"
    "MCP_SERVER_NOT_FOUND" -> "该 MCP 服务不存在（MCP_SERVER_NOT_FOUND）。"
    "MCP_DSN_REQUIRED" -> "该服务需要先配置连接串（MCP_DSN_REQUIRED）。"
    "MCP_PROBE_FAILED" -> "连接测试失败：$message"
    "MCP_ALREADY_EXISTS" -> "同名的 MCP 服务已存在。"
    "SKILL_TOGGLE_FAILED" -> "技能开关写入失败：$message"
    "SKILL_SCAN_FAILED" -> "技能目录扫描失败：$message"
    "CONFIG_LOAD_FAILED" -> "网关配置读取失败：$message"
    "INVALID_REQUEST" -> "请求参数被拒绝：$message"
    "RATE_LIMITED" -> "请求过于频繁，稍后再试（RATE_LIMITED）。"
    // 设备令牌的作用域不足：这是「档位不够」不是「令牌失效」。
    // 绝不能按 401 处理（清令牌/要求重新配对对用户毫无帮助），只能提示去桌面端升档。
    "SCOPE_MISSING" -> "这台设备的权限档位不足以执行该操作。请在桌面工作台把这台设备升档到更高档位（观察者 → 协作者 → 操作者）后重试；配对本身仍然有效。"
    "DEVICE_METHOD_NOT_ALLOWED" -> "该操作不开放给远程设备（设备令牌不得驱动此方法）。请在桌面端直接操作；配对本身仍然有效。"
    else -> if (message.isBlank()) "网关返回错误（$code）" else "$code: $message"
}

/**
 * 桌面模型档案接口的错误文案：保留服务端 code 的安全语义，不把设备作用域拒绝
 * 包成原始 `CODE: message` 后掩盖升档指引；也不扩大设备权限或要求重新配对。
 */
fun desktopProfileRpcError(code: String, message: String): String = rpcErrorText(code, message)

// ---------- 对话失败的四态呈现（纯函数，JVM 单测直接断言） ----------

/**
 * 对话失败的四种可区分状态。权限不足（[SCOPE_INSUFFICIENT] / [METHOD_NOT_OPEN]）与令牌失效
 * （[TOKEN_INVALID]）必须分开：前者**不得**清设备凭据、**不得**引导重新配对，后者才引导重新签发配对码。
 */
enum class ChatFailureKind { SCOPE_INSUFFICIENT, METHOD_NOT_OPEN, TOKEN_INVALID, GATEWAY_UNREACHABLE, OTHER }

/** 可行动入口：每个取值都对应会话页里真实存在的动作，不出现点了没反应的按钮。 */
enum class ChatFailureAction { NONE, OPEN_DEVICE_STATUS, OPEN_PAIRING }

data class ChatFailureView(
    val kind: ChatFailureKind,
    val title: String,
    val body: String,
    val action: ChatFailureAction,
    val actionLabel: String,
    /** 桌面是否已接受本轮；为 true 时重试前必须先核对，不能盲目重发。 */
    val accepted: Boolean,
    /** 只有令牌失效才为 true：权限不足与网关不可达都不得清设备凭据、不得引导重新配对。 */
    val requiresRepair: Boolean,
)

/** 最近一次成功的时间口径：没有成功过就如实写「从未成功过」，不拿旧心跳冒充在线。 */
private fun lastSuccessText(ms: Long): String =
    if (ms > 0) fmtTime(ms, "MM月dd日 HH:mm:ss") else "从未成功过（没有可参考的成功时间）"

/**
 * 失败 code → 会话里呈现的四态文案与可行动入口。
 *
 * 纪律：
 * - 权限不足（SCOPE_MISSING / DEVICE_METHOD_NOT_ALLOWED）只说「去桌面端升档 / 去桌面端直接操作」，
 *   绝不清设备凭据、绝不引导重新配对；
 * - 只有 UNAUTHORIZED 才引导重新签发配对码；
 * - UNREACHABLE 必须写失败 + 最近一次成功时间，不得沿用旧心跳显示在线；
 * - [accepted] 为 true 时保留「桌面已接受，重试前先核对」语义。
 */
fun chatFailureView(
    code: String,
    message: String,
    accepted: Boolean,
    lastSuccessAtMs: Long,
): ChatFailureView {
    val base = when (code) {
        "SCOPE_MISSING" -> ChatFailureView(
            kind = ChatFailureKind.SCOPE_INSUFFICIENT,
            title = "权限档位不足",
            body = "这台设备当前的档位不足以执行这个操作。升档只能在桌面端完成：" +
                "请在桌面工作台「连接设备」里把这台设备升档（观察者 → 协作者 → 操作者），再回来重试。" +
                "当前配对仍然有效，手机端不会清除配对凭据。",
            action = ChatFailureAction.OPEN_DEVICE_STATUS,
            actionLabel = "查看本机档位",
            accepted = accepted,
            requiresRepair = false,
        )
        "DEVICE_METHOD_NOT_ALLOWED" -> ChatFailureView(
            kind = ChatFailureKind.METHOD_NOT_OPEN,
            title = "该方法不对远程设备开放",
            body = "这个方法没有对远程设备开放，需要在桌面端直接操作。" +
                "当前配对仍然有效，手机端不会清除配对凭据。",
            action = ChatFailureAction.OPEN_DEVICE_STATUS,
            actionLabel = "查看设备状态",
            accepted = accepted,
            requiresRepair = false,
        )
        "UNAUTHORIZED" -> ChatFailureView(
            kind = ChatFailureKind.TOKEN_INVALID,
            title = "配对令牌已失效",
            body = "网关拒绝了本机的设备令牌：令牌无效、已被撤销或已换发。" +
                "请在桌面端重新签发配对码，再回来重新配对。",
            action = ChatFailureAction.OPEN_PAIRING,
            actionLabel = "重新配对",
            accepted = accepted,
            requiresRepair = true,
        )
        "UNREACHABLE" -> ChatFailureView(
            kind = ChatFailureKind.GATEWAY_UNREACHABLE,
            title = "网关不可达",
            body = "连不上桌面网关，本轮没有取得结果。最近一次成功：${lastSuccessText(lastSuccessAtMs)}。" +
                "请确认桌面端在运行、USB 端口转发已建立；旧心跳不能证明现在连得上。",
            action = ChatFailureAction.OPEN_DEVICE_STATUS,
            actionLabel = "查看设备状态",
            accepted = accepted,
            requiresRepair = false,
        )
        else -> ChatFailureView(
            kind = ChatFailureKind.OTHER,
            title = "本轮未完成",
            body = message.ifBlank { "本轮没有取得结果。" },
            action = ChatFailureAction.NONE,
            actionLabel = "",
            accepted = accepted,
            requiresRepair = false,
        )
    }
    val tail = buildString {
        if (accepted) append(" 桌面已接受本轮，重试前先核对它是否仍在运行，避免重复发送。")
        if (code.isNotBlank()) append("（$code）")
    }
    return base.copy(body = base.body + tail)
}

// ---------- MCP ----------

/** 运行健康：直接来自 mcp.servers.status 的 status 枚举；null = 没拿到状态，显示「未接通」。 */
enum class McpHealth { READY, NOT_STARTED, NOT_READY, FAILED, UNKNOWN }

fun mcpHealthOf(status: String?): McpHealth = when (status) {
    "ready" -> McpHealth.READY
    "not_started" -> McpHealth.NOT_STARTED
    "not_ready" -> McpHealth.NOT_READY
    "failed" -> McpHealth.FAILED
    else -> McpHealth.UNKNOWN
}

fun McpHealth.label(): String = when (this) {
    McpHealth.READY -> "就绪"
    McpHealth.NOT_STARTED -> "未启动"
    McpHealth.NOT_READY -> "未就绪"
    McpHealth.FAILED -> "失败"
    McpHealth.UNKNOWN -> "未接通"
}

/** 传输形态由行数据推导：有 url 走 HTTP/SSE，有 command 走 STDIO；两者皆无 = 未知。 */
fun mcpTransportLabel(url: String, command: String): String = when {
    url.isNotEmpty() && url.trim().lowercase().endsWith("/sse") -> "SSE"
    url.isNotEmpty() -> "HTTP"
    command.isNotEmpty() -> "STDIO"
    else -> "未知"
}

data class McpRow(
    val name: String,
    val transport: String,
    val version: String,
    val source: String,
    val enabled: Boolean,
    val health: McpHealth,
    val toolCount: Int?,
    val lastError: String,
    val endpoint: String,
    val command: String,
    val args: List<String>,
    val envKeys: List<String>,
    val dsnRequired: Boolean,
    val dsnConfigured: Boolean,
)

data class McpCatalogEntry(
    val name: String,
    val title: String,
    val description: String,
    val version: String,
    val tier: String,
    val toolsCount: Int?,
    val countBasis: String,
    val docsUrl: String,
)

/** mcp.servers.list → 行 + 目录。payload = {ok:true, servers:[...], catalog:[...]}。 */
fun parseMcpServers(payload: JVal): Pair<List<McpRow>, List<McpCatalogEntry>> {
    val catalog = payload.arr("catalog").mapNotNull { c ->
        val id = c.str("id")
        if (id.isEmpty()) return@mapNotNull null
        McpCatalogEntry(
            name = id,
            title = c.str("display", id),
            description = c.arr("domains").mapNotNull { it.asStr() }.joinToString(" / "),
            version = c.obj("pin")?.str("version").orEmpty().ifEmpty { "未上报" },
            tier = c.str("installTier", "未上报"),
            toolsCount = c.opt("toolsCount")?.asInt(),
            countBasis = c.str("countBasis", "unmeasured"),
            docsUrl = c.str("repo"),
        )
    }
    val byId = catalog.associateBy { it.name }
    val rows = payload.arr("servers").mapNotNull { s ->
        val name = s.str("name")
        if (name.isEmpty()) return@mapNotNull null
        val url = s.str("url")
        val command = s.str("command")
        McpRow(
            name = name,
            transport = mcpTransportLabel(url, command),
            version = byId[name]?.version ?: "未上报",
            source = byId[name]?.tier?.takeIf { it.isNotEmpty() && it != "未上报" } ?: "自配",
            enabled = s.bool("enabled", true),
            health = McpHealth.UNKNOWN,
            toolCount = null,
            lastError = "",
            endpoint = url.ifEmpty { command },
            command = command,
            args = s.arr("args").mapNotNull { it.asStr() },
            envKeys = s.arr("env").mapNotNull { it.asStr() },
            dsnRequired = s.bool("dsnRequired"),
            dsnConfigured = s.bool("dsnConfigured"),
        )
    }
    return rows to catalog
}

/** mcp.servers.status → name → 状态行（status/lastError/工具数）。 */
data class McpStatusEntry(val health: McpHealth, val lastError: String, val toolCount: Int?, val statusText: String)

fun parseMcpStatus(payload: JVal): Map<String, McpStatusEntry> {
    val out = LinkedHashMap<String, McpStatusEntry>()
    for (s in payload.arr("servers")) {
        val name = s.str("name")
        if (name.isEmpty()) continue
        out[name] = McpStatusEntry(
            health = mcpHealthOf(s.str("status").takeIf { it.isNotEmpty() }),
            lastError = s.str("lastError"),
            toolCount = s.opt("tools")?.asList()?.size,
            statusText = s.str("statusText"),
        )
    }
    return out
}

/** 把状态合并回配置行；没有状态条目的服务器保持 UNKNOWN（UI 显示「未接通」）。 */
fun mergeMcpHealth(rows: List<McpRow>, status: Map<String, McpStatusEntry>): List<McpRow> =
    rows.map { r ->
        val s = status[r.name] ?: return@map r
        r.copy(health = s.health, lastError = s.lastError, toolCount = s.toolCount)
    }

// ---------- mcp.tools.list ----------

/** 单个工具：来源服务器 + 授权态（本地 Keystore 记录，不代表服务端执行）。 */
data class McpToolRow(val server: String, val tool: String)

/** 一台服务器的工具探测结果：ok=false 时 error 原样带出，不吞。 */
data class McpServerTools(val server: String, val ok: Boolean, val tools: List<String>, val error: String)

fun parseToolsList(payload: JVal): Pair<List<McpToolRow>, Map<String, McpServerTools>> {
    val toolRows = payload.arr("tools").mapNotNull { t ->
        val name = t.str("name")
        if (name.isEmpty()) return@mapNotNull null
        McpToolRow(t.str("server", "未知来源"), name)
    }
    val grouped = LinkedHashMap<String, MutableList<String>>()
    toolRows.forEach { grouped.getOrPut(it.server) { ArrayList() }.add(it.tool) }
    val byServer = LinkedHashMap<String, McpServerTools>()
    for (s in payload.arr("servers")) {
        val name = s.str("name")
        if (name.isEmpty()) continue
        byServer[name] = McpServerTools(
            server = name,
            ok = s.bool("ok"),
            tools = grouped[name] ?: emptyList(),
            error = s.opt("error")?.asStr() ?: "",
        )
    }
    // tools[] 里出现但 servers[] 未列的名字（防御性：不让数据凭空消失）。
    grouped.keys.filter { it !in byServer }.forEach { byServer[it] = McpServerTools(it, true, grouped[it]!!, "") }
    return toolRows to byServer
}

// ---------- skills ----------

data class SkillRow(
    val name: String,
    val description: String,
    val version: String,
    val author: String,
    val status: String,
    val layer: String,
    val kind: String,
    val origin: String,
    val plugin: String,
    val executable: Boolean,
    val triggers: List<String>,
    val filePath: String,
    val enabled: Boolean,
)

/**
 * skills.list → 行模型。停用技能在 disabledSkills 里只有 {name,file_path,enabled:false}，
 * 必须并回来（否则 UI 永远看不到、也就无法重新启用），缺的信息标「未上报」。
 */
fun parseSkillsList(payload: JVal): List<SkillRow> {
    val out = LinkedHashMap<String, SkillRow>()
    for (s in payload.arr("skills")) {
        val name = s.str("name")
        if (name.isEmpty()) continue
        out[name] = SkillRow(
            name = name,
            description = s.str("description_zh").ifEmpty { s.str("description") },
            version = s.str("version", "未上报"),
            author = s.str("author", "未上报"),
            status = s.str("status", "未上报"),
            layer = s.str("layer", "未上报"),
            kind = s.str("kind", "未上报"),
            origin = s.str("origin", "未上报"),
            plugin = s.str("plugin"),
            executable = s.bool("executable"),
            triggers = s.arr("triggers").mapNotNull { it.asStr() },
            filePath = s.str("file_path"),
            enabled = s.bool("enabled", true),
        )
    }
    for (s in payload.arr("disabledSkills")) {
        val name = s.str("name")
        if (name.isEmpty() || out.containsKey(name)) continue
        out[name] = SkillRow(
            name = name, description = "（已停用：扫描时被排除）", version = "未上报", author = "未上报",
            status = "disabled", layer = "未上报", kind = "未上报", origin = "未上报", plugin = "",
            executable = false, triggers = emptyList(), filePath = s.str("file_path"), enabled = false,
        )
    }
    return out.values.toList()
}

/** skills.get 详情：视图字段 + content（prompt 正文）。 */
data class SkillDetail(val row: SkillRow, val content: String)

fun parseSkillGet(payload: JVal): SkillDetail? {
    val name = payload.str("name")
    if (name.isEmpty()) return null
    val row = SkillRow(
        name = name,
        description = payload.str("description_zh").ifEmpty { payload.str("description") },
        version = payload.str("version", "未上报"),
        author = payload.str("author", "未上报"),
        status = payload.str("status", "未上报"),
        layer = payload.str("layer", "未上报"),
        kind = payload.str("kind", "未上报"),
        origin = payload.str("origin", "未上报"),
        plugin = payload.str("plugin"),
        executable = payload.bool("executable"),
        triggers = payload.arr("triggers").mapNotNull { it.asStr() },
        filePath = payload.str("file_path"),
        enabled = payload.bool("enabled", true),
    )
    return SkillDetail(row, payload.str("content"))
}

// ---------- 工具粒度授权（本机记录，Android Keystore 密封存储） ----------

enum class Grant { ALLOWED, DENIED, UNSET }

/** 授权键：`server/tool`，避免不同服务器的同名工具互相串权。 */
fun grantKey(server: String, tool: String): String = "$server/$tool"

fun parseGrantMap(raw: String): Map<String, Grant> {
    if (raw.isBlank()) return emptyMap()
    val out = LinkedHashMap<String, Grant>()
    for (part in raw.split(';')) {
        val kv = part.split('=', limit = 2)
        if (kv.size != 2) continue
        out[kv[0]] = when (kv[1]) {
            "1" -> Grant.ALLOWED
            "0" -> Grant.DENIED
            else -> Grant.UNSET
        }
    }
    return out
}

fun serializeGrantMap(map: Map<String, Grant>): String =
    map.filterValues { it != Grant.UNSET }.entries.joinToString(";") { "${it.key}=${if (it.value == Grant.ALLOWED) "1" else "0"}" }

// ---------- sandbox.status（网关真实回包，设备令牌 Observe 档已开放） ----------

/**
 * `sandbox.status` 的最小投影：字段名对齐 `core/src/gateway/sandbox.rs::sandbox_status`。
 *
 * 诚实边界：该回包**没有**虚拟机生命周期字段（running / stopped）。`isolationState`
 * 报的是 OS 级隔离运行时的安装/就绪状态（ready / not_setup / unavailable / failed），
 * 所以这里不合成 `running` 布尔，也绝不用任务进度去推断它。
 */
data class SandboxStatusProbe(
    /** RPC 是否真的拿到了回包；false 时其余字段为空，reason 写失败原因。 */
    val reachable: Boolean,
    val policy: String,
    val isolation: String,
    val isolationState: String,
    val backend: String,
    val platform: String,
    val reason: String,
    /** 本次读取的时间（ms）；0 = 从未读取。 */
    val checkedAt: Long,
)

fun parseSandboxStatus(payload: JVal, checkedAt: Long): SandboxStatusProbe = SandboxStatusProbe(
    reachable = true,
    policy = payload.str("policy"),
    isolation = payload.str("isolation"),
    isolationState = payload.str("isolationState"),
    backend = payload.str("backend"),
    platform = payload.str("platform"),
    reason = "",
    checkedAt = checkedAt,
)

fun failedSandboxStatus(reason: String, checkedAt: Long): SandboxStatusProbe =
    SandboxStatusProbe(false, "", "", "", "", "", reason, checkedAt)

// ---------- 连接身份（握手 hello.auth.principal，唯一真源） ----------

/**
 * 服务端在 HelloOk 里如实回报的连接身份。设备令牌必须拿到 `kind=device` +
 * `scopes=[...]`，**不得**复用本地 owner 的 `isOwner:true`；否则手机端无法做
 * 角色分级，还会误以为自己是 owner。服务端仍逐方法按 NodeScope 判定。
 */
data class DeviceSelf(
    val isOwner: Boolean,
    val kind: String,
    val deviceId: String,
    val label: String,
    val scopes: List<String>,
)

fun parseDeviceSelf(principal: JVal?): DeviceSelf? {
    principal ?: return null
    val kind = principal.str("kind")
    if (kind.isEmpty()) return null
    return DeviceSelf(
        isOwner = principal.bool("isOwner"),
        kind = kind,
        deviceId = principal.str("deviceId"),
        label = principal.str("label"),
        scopes = principal.arr("scopes").mapNotNull { it.asStr() },
    )
}

/** 角色档位：只由服务端下发的 scopes 推导，不猜。 */
fun roleLabelOf(scopes: List<String>): String = when {
    scopes.isEmpty() -> "未上报"
    "command" in scopes -> "操作者"
    "interact" in scopes -> "协作者"
    "observe" in scopes -> "观察者"
    else -> "未上报"
}

/** 档位说明：把「能做什么 / 不能做什么」说清楚，避免 403 时才让用户猜。 */
fun roleDetailOf(scopes: List<String>): String = when {
    scopes.isEmpty() -> "服务端未回报作用域，无法确认本机档位。"
    "command" in scopes -> "可观察、可对话、可派工（操作者）。"
    "interact" in scopes -> "可观察、可对话；派工与治理操作需在桌面端升档（协作者）。"
    "observe" in scopes -> "只读：可看状态与列表；对话与派工需在桌面端升档（观察者）。"
    else -> "未知作用域组合：${scopes.joinToString("、")}"
}

// ---------- 连接阶段（UI 状态机的单一真源） ----------

enum class RpcPhase { IDLE, CONNECTING, RPC_UNAUTHORIZED, UNREACHABLE, READY }

fun RpcPhase.label(): String = when (this) {
    RpcPhase.IDLE -> "未连接"
    RpcPhase.CONNECTING -> "连接中"
    RpcPhase.RPC_UNAUTHORIZED -> "RPC 未授权"
    RpcPhase.UNREACHABLE -> "网关不可达"
    RpcPhase.READY -> "RPC 已连接"
}

/** 阶段 → 诚实说明文案（不含任何假装成功的措辞）。 */
fun RpcPhase.detail(): String = when (this) {
    RpcPhase.IDLE -> "尚未尝试连接网关 RPC 通道。"
    RpcPhase.CONNECTING -> "正在完成 WebSocket 握手与 connect 认证。"
    RpcPhase.RPC_UNAUTHORIZED -> "网关拒绝了本次连接：设备令牌无效、已被吊销，或已换发新令牌。请在桌面工作台重新签发配对码。"
    RpcPhase.UNREACHABLE -> "连不上网关地址。确认桌面端在运行、USB 端口转发已建立。"
    RpcPhase.READY -> "JSON-RPC 通道已就绪，列表数据来自网关实时返回。"
}

// ---------- UI 计数与徽标的单一真源 ----------
//
// 纪律：任何「N 个启用 / 已连接」都必须来自真实 res 帧回读。phase 不是 READY 时，
// 这里一律返回「未连接」口径，UI 拿不到可以粉饰的字符串。纯函数 → JVM 单测直接断言。

/** MCP 区副标题：只有 READY 才报真实计数，且把「未接通」的行算进总数而不是藏起来。 */
fun mcpSubtitle(phase: RpcPhase, rows: List<McpRow>): String = when {
    phase != RpcPhase.READY -> "未连接 · 数据不落地"
    rows.isEmpty() -> "网关里没有 MCP 服务器"
    else -> "${rows.count { it.enabled }}/${rows.size} 启用 · 网关实时"
}

/** Skills 区副标题：READY 之外一律写本机口径，绝不显示网关计数。 */
fun skillsSubtitle(phase: RpcPhase, rows: List<SkillRow>): String = when {
    phase != RpcPhase.READY -> "未连接 · 显示本机清单"
    rows.isEmpty() -> "网关没有扫描到技能"
    else -> "${rows.count { it.enabled }}/${rows.size} 项网关技能启用 · 实时"
}

/** 本机清单的固定标注——真实启停只存在手机里，不能写成已同步到桌面。 */
const val LOCAL_ONLY_BADGE = "本地暂存，未同步到桌面端"

/**
 * 单个写能力的可用性口径：
 * 未连接 / 网关没这个方法 / 真的能用，三种分开说，绝不把「本地写成功」冒充「桌面端已生效」。
 */
fun methodBadge(connected: Boolean, supported: Boolean): String = when {
    !connected -> "未连接 · 未同步到桌面端"
    !supported -> "当前网关版本不支持"
    else -> "已同步到桌面端"
}

/** 工具数口径：null = 服务端没上报，显示「未上报」而不是 0（0 是有信息量的断言）。 */
fun toolCountLabel(count: Int?): String = if (count == null) "工具数未上报" else "$count 个工具"