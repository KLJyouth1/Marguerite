package app.marguerite.phone

/**
 * 分类用量数据层（只读；不含任何 UI）。
 *
 * 服务端事实（APP 侧只读，不改服务端）：
 * - `GET /api/v1/account/usage`：当期账面（granted/consumed、周期起止、积分折算）。
 *   没有当期账面行时只返回 `items: []`，并且**不返回** `totals` / `credits` / 周期字段。
 * - `GET /api/v1/account/usage/summary`：分类汇总；缺失指标保留 null，并给出覆盖事件数与原因。
 * - 分类真源是 `server/app/multitenant/usage_events.py` 的
 *   `CATEGORIES = ("conversation", "task", "mcp", "other", "unclassified")`。
 *
 * 诚实口径（逐条实现、逐条有测试）：
 * 1. 接口没给的东西一律是 null：所有数值字段都是 `Long?`，本层没有「缺省填 0」的位置。
 *    空账本表现为 [UsageLedger.hasRecords] == false 且 [UsageLedger.totals] == null，
 *    UI 必须显示「暂无用量记录」「接口未返回汇总用量」。
 * 2. 服务端为 null 的指标保持 null；服务端真给的 0 保持 0。
 * 3. [UsageCategory.UNCLASSIFIED] 永远单独计数，不并入 other。
 * 4. 失败按 [UsageFailureKind] 分类，连接拒绝 / 超时 / DNS / TLS / 401 / 403 / 5xx 互不塌缩。
 *
 * 令牌纪律：本层不持有、不读取、不落盘任何令牌。Bearer 由调用方经 [UsageAuthorizedHttp]
 * 注入（生产接线是 `AccountSessionManager.authorizedHttp`）。缓存只保存服务端返回体原文，
 * 并带取数时间；结果用 [UsageSource] 标明本次读数来自实时还是缓存。
 */

/** 服务端 `usage_events.CATEGORIES` 的五类；wire 值必须与服务端逐字一致。 */
enum class UsageCategory(val wire: String) {
    CONVERSATION("conversation"),
    TASK("task"),
    MCP("mcp"),
    OTHER("other"),
    UNCLASSIFIED("unclassified");

    companion object {
        val ALL: List<UsageCategory> = entries.toList()

        fun fromWire(value: String): UsageCategory? = entries.firstOrNull { it.wire == value }
    }
}

/** 积分折算块（账面汇总与 token 分项共用）。服务端没给就整体为 null。 */
data class UsageCredits(
    val used: Long?,
    val limit: Long?,
    val remaining: Long?,
    val unit: String?,
    val basis: String?,
)

data class UsageLedgerItem(
    val label: String?,
    val used: Long?,
    val limit: Long?,
    val remaining: Long?,
    val unit: String?,
    val updatedAt: String?,
    /** 只有 token 分项带积分子对象；edg_cache 分项为 null。 */
    val credits: UsageCredits?,
)

data class UsageLedgerTotals(
    val used: Long?,
    val limit: Long?,
    val remaining: Long?,
    val unit: String?,
)

data class UsageLedger(
    val items: List<UsageLedgerItem>,
    /** null = 接口未返回汇总用量（没有 token 账面行时服务端不给 totals），不得补 0。 */
    val totals: UsageLedgerTotals?,
    /** null = 接口未返回积分折算块。 */
    val credits: UsageCredits?,
    val unit: String?,
    val periodStart: String?,
    val periodEnd: String?,
    val resetsAt: String?,
) {
    /** false ⇒ UI 必须显示「暂无用量记录」，不得显示 0。 */
    val hasRecords: Boolean get() = items.isNotEmpty()
    /** false ⇒ UI 必须显示「接口未返回汇总用量」，不得补 0。 */
    val hasTotals: Boolean get() = totals != null
    val hasCredits: Boolean get() = credits != null
    val hasPeriod: Boolean get() = periodStart != null && periodEnd != null
}

/** 一个 token 分项（如 prompt_tokens）：amount 只在全部事件已知时才有。 */
data class UsageTokenComponent(
    val amount: Long?,
    val knownAmount: Long?,
    val coverage: String?,
)

/** 服务端只给汇总行（totals）带 token 分项；分类行没有该字段，故整体为 null。 */
data class UsageTokenBreakdown(
    val prompt: UsageTokenComponent,
    val cached: UsageTokenComponent,
    val completion: UsageTokenComponent,
    val total: UsageTokenComponent,
)

data class UsageShare(
    val basis: String?,
    val numerator: Long?,
    val denominator: Long?,
    val basisPoints: Long?,
    val reason: String?,
)

data class UsageCurrencyAmount(
    val currency: String?,
    val knownAmountMinor: Long?,
    val amountKnownEvents: Long?,
)

/** 金额按币种分别汇总，服务端绝不把不同币种直接相加。 */
data class UsageAmounts(
    val amountMinor: Long?,
    val knownAmountMinor: Long?,
    val currency: String?,
    val knownByCurrency: List<UsageCurrencyAmount>,
    val coverage: String?,
    val knownEvents: Long?,
    val unknownEvents: Long?,
    val reason: String?,
    val aggregation: String?,
)

/**
 * 服务端 `_metric_dict` 的形状：所有指标可空，null 一律保持 null。
 * `usageAmount` / `credits` 只在覆盖完整时才有值，`known*` 只汇总已知事件。
 */
data class UsageMetrics(
    val eventCount: Long?,
    val usageUnit: String?,
    val usageAmount: Long?,
    val knownUsageAmount: Long?,
    val usageCoverage: String?,
    val usageKnownEvents: Long?,
    val usageUnknownEvents: Long?,
    val credits: Long?,
    val knownCredits: Long?,
    val creditsUnit: String?,
    val creditsCoverage: String?,
    val updatedAtMs: Long?,
    val updatedAt: String?,
    val tokenBreakdown: UsageTokenBreakdown?,
    val share: UsageShare?,
    val amounts: UsageAmounts?,
)

data class CategoryUsage(
    /** 服务端原样的分类名；不在五类之内时 [category] 为 null，但行仍保留，不静默丢弃。 */
    val wireCategory: String,
    val category: UsageCategory?,
    val explanation: String?,
    val metrics: UsageMetrics,
)

data class UsageDataQuality(
    val unclassifiedEvents: Long?,
    val missingModelEvents: Long?,
    val unknownModelEvents: Long?,
    val priceMissingEvents: Long?,
    val explanation: String?,
)

data class UsageSummary(
    val schemaVersion: String?,
    /** null = 接口未返回汇总用量（服务端用 totals_reason 说明原因）。 */
    val totals: UsageMetrics?,
    val totalsReason: String?,
    /** 服务端实际返回的分类行；缺类不补行、不补 0。 */
    val categories: List<CategoryUsage>,
    val dataQuality: UsageDataQuality?,
) {
    fun category(category: UsageCategory): CategoryUsage? =
        categories.firstOrNull { it.category == category }

    val presentCategories: List<UsageCategory> get() = UsageCategory.ALL.filter { category(it) != null }

    /** 五类中服务端没给行的分类；UI 必须显示「接口未返回该分类」而不是 0。 */
    val missingCategories: List<UsageCategory> get() = UsageCategory.ALL.filter { category(it) == null }

    /** unclassified 永远独立计数，不并入 other。 */
    val unclassified: CategoryUsage? get() = category(UsageCategory.UNCLASSIFIED)

    val hasTotals: Boolean get() = totals != null
}

enum class UsageFailureKind {
    CONNECT_REFUSED,
    TIMEOUT,
    DNS,
    TLS,
    BAD_URL,
    NETWORK,
    UNAUTHORIZED,
    FORBIDDEN,
    NOT_FOUND,
    SERVER,
    /** HTTP 2xx 但返回体不是可解析的账本 / 汇总报文；不得当作「暂无用量记录」。 */
    MALFORMED_RESPONSE,
    OTHER,
}

/** 只保留分类所需的最小事实：不含响应体，因此不可能夹带令牌。 */
data class UsageFailure(
    val kind: UsageFailureKind,
    val httpStatus: Int = 0,
    val transport: Http.TransportError? = null,
    val serverCode: String = "",
) {
    companion object {
        fun of(reply: Http.Reply): UsageFailure = UsageFailure(
            kind = classify(reply.status, reply.transportError),
            httpStatus = reply.status,
            transport = reply.transportError,
            serverCode = serverCodeOf(reply.body),
        )

        /**
         * 沿用 `Net.kt` 的失败分类纪律：网关没在监听（refused）、连上了但没应答（timeout）、
         * 域名解析不出（dns）必须分开；401（重新登录）与 403（权限）也必须分开。
         */
        fun classify(status: Int, transport: Http.TransportError?): UsageFailureKind = when {
            status == 0 -> when (transport) {
                Http.TransportError.CONNECT_REFUSED -> UsageFailureKind.CONNECT_REFUSED
                Http.TransportError.TIMEOUT -> UsageFailureKind.TIMEOUT
                Http.TransportError.DNS -> UsageFailureKind.DNS
                Http.TransportError.TLS -> UsageFailureKind.TLS
                Http.TransportError.BAD_URL -> UsageFailureKind.BAD_URL
                else -> UsageFailureKind.NETWORK
            }
            status == 401 -> UsageFailureKind.UNAUTHORIZED
            status == 403 -> UsageFailureKind.FORBIDDEN
            status == 404 -> UsageFailureKind.NOT_FOUND
            status in 500..599 -> UsageFailureKind.SERVER
            else -> UsageFailureKind.OTHER
        }

        private fun serverCodeOf(body: String): String {
            val root = Json.parseOrNull(body) as? JVal.JObj ?: return ""
            root.opt("code").strOrNull()?.takeIf { it.isNotBlank() }?.let { return it }
            val error = root.opt("error") as? JVal.JObj ?: return ""
            return error.opt("code").strOrNull()?.takeIf { it.isNotBlank() } ?: ""
        }
    }
}

enum class UsageSource { LIVE, CACHE }

/**
 * 一次读取的结果。[valueOrNull] 为 null 只表示「本次没有数据」，永远不是 0。
 * [source] 与 [fetchedAtMs] 标明读数来自实时还是缓存、缓存写入于何时。
 */
sealed interface UsageRead<out T> {
    val source: UsageSource?
    val fetchedAtMs: Long?
    val valueOrNull: T?
    val failureOrNull: UsageFailure?

    data class Live<out T>(val value: T, override val fetchedAtMs: Long) : UsageRead<T> {
        override val source: UsageSource get() = UsageSource.LIVE
        override val valueOrNull: T get() = value
        override val failureOrNull: UsageFailure? get() = null
    }

    data class FromCache<out T>(
        val value: T,
        override val fetchedAtMs: Long,
        val liveFailure: UsageFailure,
    ) : UsageRead<T> {
        override val source: UsageSource get() = UsageSource.CACHE
        override val valueOrNull: T get() = value
        override val failureOrNull: UsageFailure get() = liveFailure
    }

    data class Failed<out T>(val failure: UsageFailure) : UsageRead<T> {
        override val source: UsageSource? get() = null
        override val fetchedAtMs: Long? get() = null
        override val valueOrNull: T? get() = null
        override val failureOrNull: UsageFailure get() = failure
    }
}

data class UsageCacheKey(val scope: String, val endpoint: String, val orgId: String)

/** 只缓存服务端返回体原文与取数时间；不含任何请求头或令牌。 */
data class UsageCacheEntry(val key: UsageCacheKey, val fetchedAtMs: Long, val body: String)

interface UsageCache {
    fun read(key: UsageCacheKey): UsageCacheEntry?
    fun write(entry: UsageCacheEntry): Boolean

    /** 不缓存：读永远未命中；写是空操作，返回 false 表示什么都没存。 */
    object None : UsageCache {
        override fun read(key: UsageCacheKey): UsageCacheEntry? = null
        override fun write(entry: UsageCacheEntry): Boolean = false
    }
}

class InMemoryUsageCache : UsageCache {
    private val entries = LinkedHashMap<UsageCacheKey, UsageCacheEntry>()

    override fun read(key: UsageCacheKey): UsageCacheEntry? = entries[key]

    override fun write(entry: UsageCacheEntry): Boolean {
        entries[entry.key] = entry
        return true
    }
}

/** 带鉴权的只读入口。本层只传路径与组织 id，令牌由实现方负责。 */
interface UsageAuthorizedHttp {
    suspend fun get(path: String, orgId: String): Http.Reply
}

/** 生产接线：复用 `AccountSessionManager.authorizedHttp` 取 Bearer，本层不接触令牌。 */
class CloudUsageHttp(private val cloud: AccountSessionManager) : UsageAuthorizedHttp {
    override suspend fun get(path: String, orgId: String): Http.Reply =
        cloud.authorizedHttp(path, "GET", orgId = orgId).reply
}

/**
 * 纯解析器：输入服务端返回体原文，输出结构；报文形状不对（缺 `items` / `categories`、
 * 不是 JSON 对象）时返回 null，调用方据此判 MALFORMED_RESPONSE，而不是当作「没有数据」。
 */
object UsageParser {
    private val TOKEN_COMPONENTS = listOf("prompt_tokens", "cached_tokens", "completion_tokens", "total_tokens")

    fun parseLedger(body: String): UsageLedger? {
        val root = Json.parseOrNull(body) as? JVal.JObj ?: return null
        val rows = (root.opt("items") as? JVal.JArr)?.items?.map { it as? JVal.JObj ?: return null }
            ?: return null
        return UsageLedger(
            items = rows.map(::ledgerItem),
            totals = (root.opt("totals") as? JVal.JObj)?.let(::ledgerTotals),
            credits = (root.opt("credits") as? JVal.JObj)?.let(::credits),
            unit = root.opt("unit").strOrNull(),
            periodStart = root.opt("period_start").strOrNull(),
            periodEnd = root.opt("period_end").strOrNull(),
            resetsAt = root.opt("resets_at").strOrNull(),
        )
    }

    fun parseSummary(body: String): UsageSummary? {
        val root = Json.parseOrNull(body) as? JVal.JObj ?: return null
        val rows = (root.opt("categories") as? JVal.JArr)?.items?.map { it as? JVal.JObj ?: return null }
            ?: return null
        return UsageSummary(
            schemaVersion = root.opt("schema_version").strOrNull(),
            totals = (root.opt("totals") as? JVal.JObj)?.let(::metrics),
            totalsReason = root.opt("totals_reason").strOrNull(),
            categories = rows.map(::categoryRow),
            dataQuality = (root.opt("data_quality") as? JVal.JObj)?.let(::dataQuality),
        )
    }

    private fun ledgerItem(o: JVal.JObj) = UsageLedgerItem(
        label = o.opt("label").strOrNull(),
        used = o.opt("used").numOrNull(),
        limit = o.opt("limit").numOrNull(),
        remaining = o.opt("remaining").numOrNull(),
        unit = o.opt("unit").strOrNull(),
        updatedAt = o.opt("updated_at").strOrNull(),
        credits = (o.opt("credits") as? JVal.JObj)?.let(::credits),
    )

    private fun ledgerTotals(o: JVal.JObj) = UsageLedgerTotals(
        used = o.opt("used").numOrNull(),
        limit = o.opt("limit").numOrNull(),
        remaining = o.opt("remaining").numOrNull(),
        unit = o.opt("unit").strOrNull(),
    )

    private fun credits(o: JVal.JObj) = UsageCredits(
        used = o.opt("used").numOrNull(),
        limit = o.opt("limit").numOrNull(),
        remaining = o.opt("remaining").numOrNull(),
        unit = o.opt("unit").strOrNull(),
        basis = o.opt("basis").strOrNull(),
    )

    private fun categoryRow(o: JVal.JObj): CategoryUsage {
        val wire = o.opt("category").strOrNull().orEmpty()
        return CategoryUsage(
            wireCategory = wire,
            category = UsageCategory.fromWire(wire),
            explanation = o.opt("explanation").strOrNull(),
            metrics = metrics(o),
        )
    }

    private fun metrics(o: JVal.JObj) = UsageMetrics(
        eventCount = o.opt("event_count").numOrNull(),
        usageUnit = o.opt("usage_unit").strOrNull(),
        usageAmount = o.opt("usage_amount").numOrNull(),
        knownUsageAmount = o.opt("known_usage_amount").numOrNull(),
        usageCoverage = o.opt("usage_coverage").strOrNull(),
        usageKnownEvents = o.opt("usage_known_events").numOrNull(),
        usageUnknownEvents = o.opt("usage_unknown_events").numOrNull(),
        credits = o.opt("credits").numOrNull(),
        knownCredits = o.opt("known_credits").numOrNull(),
        creditsUnit = o.opt("credits_unit").strOrNull(),
        creditsCoverage = o.opt("credits_coverage").strOrNull(),
        updatedAtMs = o.opt("updated_at_ms").numOrNull(),
        updatedAt = o.opt("updated_at").strOrNull(),
        tokenBreakdown = tokenBreakdown(o),
        share = (o.opt("share") as? JVal.JObj)?.let(::share),
        amounts = (o.opt("amounts") as? JVal.JObj)?.let(::amounts),
    )

    private fun tokenBreakdown(o: JVal.JObj): UsageTokenBreakdown? {
        if (TOKEN_COMPONENTS.none { o.has(it) || o.has("known_$it") }) return null
        fun component(field: String) = UsageTokenComponent(
            amount = o.opt(field).numOrNull(),
            knownAmount = o.opt("known_$field").numOrNull(),
            coverage = o.opt("${field}_coverage").strOrNull(),
        )
        return UsageTokenBreakdown(
            prompt = component("prompt_tokens"),
            cached = component("cached_tokens"),
            completion = component("completion_tokens"),
            total = component("total_tokens"),
        )
    }

    private fun share(o: JVal.JObj) = UsageShare(
        basis = o.opt("basis").strOrNull(),
        numerator = o.opt("numerator").numOrNull(),
        denominator = o.opt("denominator").numOrNull(),
        basisPoints = o.opt("basis_points").numOrNull(),
        reason = o.opt("reason").strOrNull(),
    )

    private fun amounts(o: JVal.JObj): UsageAmounts? {
        val rows = (o.opt("known_by_currency") as? JVal.JArr)?.items
            ?.map { it as? JVal.JObj ?: return null }
            ?: emptyList()
        return UsageAmounts(
            amountMinor = o.opt("amount_minor").numOrNull(),
            knownAmountMinor = o.opt("known_amount_minor").numOrNull(),
            currency = o.opt("currency").strOrNull(),
            knownByCurrency = rows.map {
                UsageCurrencyAmount(
                    currency = it.opt("currency").strOrNull(),
                    knownAmountMinor = it.opt("known_amount_minor").numOrNull(),
                    amountKnownEvents = it.opt("amount_known_events").numOrNull(),
                )
            },
            coverage = o.opt("amount_coverage").strOrNull(),
            knownEvents = o.opt("amount_known_events").numOrNull(),
            unknownEvents = o.opt("amount_unknown_events").numOrNull(),
            reason = o.opt("amount_reason").strOrNull(),
            aggregation = o.opt("aggregation").strOrNull(),
        )
    }

    private fun dataQuality(o: JVal.JObj) = UsageDataQuality(
        unclassifiedEvents = o.opt("unclassified_events").numOrNull(),
        missingModelEvents = o.opt("missing_model_events").numOrNull(),
        unknownModelEvents = o.opt("unknown_model_events").numOrNull(),
        priceMissingEvents = o.opt("price_missing_events").numOrNull(),
        explanation = o.opt("explanation").strOrNull(),
    )
}

class UsageApi(
    private val http: UsageAuthorizedHttp,
    /** 缓存隔离键：必须含站点与用户（如 "$site\u0000$userId"），避免跨账户复用返回体。 */
    private val scope: String,
    private val cache: UsageCache = UsageCache.None,
    private val clock: () -> Long = ::now,
) {
    companion object {
        const val LEDGER_PATH = "/api/v1/account/usage"
        const val SUMMARY_PATH = "/api/v1/account/usage/summary"
    }

    suspend fun loadLedger(orgId: String = ""): UsageRead<UsageLedger> =
        load(LEDGER_PATH, orgId, UsageParser::parseLedger)

    suspend fun loadSummary(orgId: String = ""): UsageRead<UsageSummary> =
        load(SUMMARY_PATH, orgId, UsageParser::parseSummary)

    private suspend fun <T> load(
        path: String,
        orgId: String,
        parse: (String) -> T?,
    ): UsageRead<T> {
        val key = UsageCacheKey(scope, path, orgId)
        val reply = http.get(path, orgId)
        if (reply.status !in 200..299) return cachedOrFailure(key, parse, UsageFailure.of(reply))
        val parsed = parse(reply.body)
            ?: return cachedOrFailure(key, parse, UsageFailure(UsageFailureKind.MALFORMED_RESPONSE, reply.status))
        val at = clock()
        // 写缓存失败只影响「下次离线有没有旧数据可读」，不改变本次实时结果。
        cache.write(UsageCacheEntry(key, at, reply.body))
        return UsageRead.Live(parsed, at)
    }

    private fun <T> cachedOrFailure(
        key: UsageCacheKey,
        parse: (String) -> T?,
        failure: UsageFailure,
    ): UsageRead<T> {
        val entry = cache.read(key) ?: return UsageRead.Failed(failure)
        val parsed = parse(entry.body) ?: return UsageRead.Failed(failure)
        return UsageRead.FromCache(parsed, entry.fetchedAtMs, failure)
    }
}

private fun JVal?.numOrNull(): Long? = (this as? JVal.JNum)?.v?.toLong()

private fun JVal?.strOrNull(): String? = (this as? JVal.JStr)?.v
