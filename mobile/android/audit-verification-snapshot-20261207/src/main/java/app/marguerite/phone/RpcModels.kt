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
    "UNAUTHORIZED" -> "网关拒绝了本次连接凭证（UNAUTHORIZED）：设备令牌只能走 /api/phone/*，不能驱动 RPC 面。"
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
    else -> if (message.isBlank()) "网关返回错误（$code）" else "$code: $message"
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
    RpcPhase.RPC_UNAUTHORIZED -> "设备令牌无法驱动 RPC 面——网关只接受主令牌（服务端缺口，已上报排期）。"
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