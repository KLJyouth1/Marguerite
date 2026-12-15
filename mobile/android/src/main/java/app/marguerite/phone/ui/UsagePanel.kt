package app.marguerite.phone.ui

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import app.marguerite.phone.AccountSessionManager
import app.marguerite.phone.CategoryUsage
import app.marguerite.phone.CloudStatus
import app.marguerite.phone.CloudUsageHttp
import app.marguerite.phone.UsageApi
import app.marguerite.phone.UsageCache
import app.marguerite.phone.UsageCategory
import app.marguerite.phone.UsageFailure
import app.marguerite.phone.UsageFailureKind
import app.marguerite.phone.UsageLedger
import app.marguerite.phone.UsageMetrics
import app.marguerite.phone.UsageRead
import app.marguerite.phone.UsageSummary
import app.marguerite.phone.fmtTime

/**
 * 账户页内的分类消耗面板。
 *
 * 数据层（`UsageApi`）只保证「没给的就是 null」；本文件负责把这些 null 诚实地说出来，
 * 并且不新增路由：面板挂在账户页里按分区展示。
 *
 * 诚实三态（逐条有测试）：
 * 1. 未登录 / 401 / 403 → 「需要重新登录」，即使缓存里有旧值也不回放；
 * 2. 网络或服务端暂时不可用且有缓存 → 显示数据，但必须标「来自缓存 · 取数时间」与实时失败原因；
 * 3. 接口没给 → 「暂无用量记录」/「接口未返回汇总用量」/「接口未返回该字段」/「接口未返回该分类」，
 *    任何一处都不补 0（服务端真给的 0 保持 0）。
 *
 * 「未分类」永远单独成栏，不并入「其他」。
 */

const val USAGE_NO_RECORDS = "暂无用量记录"
const val USAGE_MISSING_TOTALS = "接口未返回汇总用量"
const val USAGE_MISSING_FIELD = "接口未返回该字段"
const val USAGE_MISSING_CATEGORY = "接口未返回该分类"
const val USAGE_RELOGIN_TITLE = "需要重新登录"

enum class UsageReloginReason { NOT_SIGNED_IN, UNAUTHORIZED, FORBIDDEN }

/** 一个接口（账面或汇总）读数在界面上的状态。 */
sealed interface UsageBlockState<out T> {
    data object Loading : UsageBlockState<Nothing>
    data class NeedsRelogin(val reason: UsageReloginReason) : UsageBlockState<Nothing>
    data class Live<out T>(val value: T, val fetchedAtMs: Long) : UsageBlockState<T>
    data class Cached<out T>(val value: T, val fetchedAtMs: Long, val liveFailure: UsageFailure) : UsageBlockState<T>
    data class Failed(val failure: UsageFailure) : UsageBlockState<Nothing>
}

/**
 * 只有这些失败允许回放缓存：它们说明「这次没问成」。
 * 其余（401/403/404/报文畸形/其它 4xx）都是服务端给了明确答复，
 * 回放旧值会掩盖权限、组织或接口变化。
 */
private val CACHE_REPLAYABLE_FAILURES = setOf(
    UsageFailureKind.CONNECT_REFUSED,
    UsageFailureKind.TIMEOUT,
    UsageFailureKind.DNS,
    UsageFailureKind.TLS,
    UsageFailureKind.BAD_URL,
    UsageFailureKind.NETWORK,
    UsageFailureKind.SERVER,
)

/** 读数 → 面板状态。401/403 的守卫在这里：无论有没有缓存都回「需要重新登录」，且不回放缓存。 */
fun <T> usageBlockOf(read: UsageRead<T>?): UsageBlockState<T> = when (read) {
    null -> UsageBlockState.Loading
    is UsageRead.Failed -> authOrFailed(read.failure)
    is UsageRead.FromCache -> when {
        read.liveFailure.kind == UsageFailureKind.UNAUTHORIZED ->
            UsageBlockState.NeedsRelogin(UsageReloginReason.UNAUTHORIZED)
        read.liveFailure.kind == UsageFailureKind.FORBIDDEN ->
            UsageBlockState.NeedsRelogin(UsageReloginReason.FORBIDDEN)
        read.liveFailure.kind in CACHE_REPLAYABLE_FAILURES ->
            UsageBlockState.Cached(read.value, read.fetchedAtMs, read.liveFailure)
        else -> UsageBlockState.Failed(read.liveFailure)
    }
    is UsageRead.Live -> UsageBlockState.Live(read.value, read.fetchedAtMs)
}

/** 没有缓存可回放时的落点：401/403 仍是「需要重新登录」，其余给出分类后的失败原因。 */
private fun authOrFailed(failure: UsageFailure): UsageBlockState<Nothing> = when (failure.kind) {
    UsageFailureKind.UNAUTHORIZED -> UsageBlockState.NeedsRelogin(UsageReloginReason.UNAUTHORIZED)
    UsageFailureKind.FORBIDDEN -> UsageBlockState.NeedsRelogin(UsageReloginReason.FORBIDDEN)
    else -> UsageBlockState.Failed(failure)
}

data class UsagePanelState(
    val ledger: UsageBlockState<UsageLedger>,
    val summary: UsageBlockState<UsageSummary>,
    val orgId: String = "",
)

// ── 文案（纯函数）───────────────────────────────────────────────────────────

fun usageFailureCopy(failure: UsageFailure): String {
    val base = when (failure.kind) {
        UsageFailureKind.CONNECT_REFUSED -> "无法连接官网服务（连接被拒绝）"
        UsageFailureKind.TIMEOUT -> "官网服务响应超时"
        UsageFailureKind.DNS -> "官网域名解析失败"
        UsageFailureKind.TLS -> "官网安全连接（TLS）失败"
        UsageFailureKind.BAD_URL -> "官网地址无效"
        UsageFailureKind.NETWORK -> "网络不可用"
        UsageFailureKind.UNAUTHORIZED -> "登录已失效（HTTP 401）"
        UsageFailureKind.FORBIDDEN -> "当前账户无权读取用量（HTTP 403）"
        UsageFailureKind.NOT_FOUND -> "当前组织下没有可读取的用量（非成员或组织不存在）"
        UsageFailureKind.SERVER -> "官网服务出错（HTTP ${failure.httpStatus}）"
        UsageFailureKind.MALFORMED_RESPONSE -> "官网返回的用量报文无法解析；这不是“暂无用量记录”"
        UsageFailureKind.OTHER -> "读取用量失败（HTTP ${failure.httpStatus}）"
    }
    return if (failure.serverCode.isBlank()) base else "$base（${failure.serverCode}）"
}

fun usageReloginCopy(reason: UsageReloginReason): String = when (reason) {
    UsageReloginReason.NOT_SIGNED_IN -> "尚未登录官网，用量需要登录后才能读取；本机工作台不受影响。"
    UsageReloginReason.UNAUTHORIZED -> "官网登录已失效（HTTP 401）。重新登录后才能读取用量；本面板不会回放缓存的旧用量。"
    UsageReloginReason.FORBIDDEN -> "当前账户无权读取用量（HTTP 403）。重新登录或切换账户后再试；本面板不会回放缓存的旧用量。"
}

fun usageNumberText(value: Long?, unit: String? = null): String = when {
    value == null -> USAGE_MISSING_FIELD
    unit.isNullOrBlank() -> value.toString()
    else -> "$value $unit"
}

fun usageText(value: String?): String = value?.takeIf { it.isNotBlank() } ?: USAGE_MISSING_FIELD

fun usageFetchedAtText(ms: Long): String = fmtTime(ms).ifBlank { "未知" }

/** 只在 Live / Cached 下有意义；其余状态返回空串。 */
fun usageProvenanceText(state: UsageBlockState<*>): String = when (state) {
    is UsageBlockState.Live -> "实时读取 · 取数时间 ${usageFetchedAtText(state.fetchedAtMs)}"
    is UsageBlockState.Cached ->
        "来自缓存 · 取数时间 ${usageFetchedAtText(state.fetchedAtMs)} · 实时读取失败：${usageFailureCopy(state.liveFailure)}"
    else -> ""
}

fun usageCategoryLabel(category: UsageCategory): String = when (category) {
    UsageCategory.CONVERSATION -> "对话"
    UsageCategory.TASK -> "任务"
    UsageCategory.MCP -> "MCP"
    UsageCategory.OTHER -> "其他"
    UsageCategory.UNCLASSIFIED -> "未分类"
}

fun usageEventCountText(metrics: UsageMetrics): String = usageNumberText(metrics.eventCount)

fun usageAmountText(metrics: UsageMetrics): String = when {
    metrics.usageAmount != null -> usageNumberText(metrics.usageAmount, metrics.usageUnit)
    metrics.knownUsageAmount != null ->
        "${usageNumberText(metrics.knownUsageAmount, metrics.usageUnit)}（仅已知事件 · 覆盖 ${metrics.usageCoverage ?: "未标注"}）"
    else -> USAGE_MISSING_FIELD
}

fun usageCreditsText(metrics: UsageMetrics): String = when {
    metrics.credits != null -> usageNumberText(metrics.credits, metrics.creditsUnit)
    metrics.knownCredits != null ->
        "${usageNumberText(metrics.knownCredits, metrics.creditsUnit)}（仅已知事件 · 覆盖 ${metrics.creditsCoverage ?: "未标注"}）"
    else -> USAGE_MISSING_FIELD
}

fun usageCoverageText(metrics: UsageMetrics): String? {
    val parts = buildList {
        metrics.usageCoverage?.let { add("覆盖 $it") }
        metrics.usageKnownEvents?.let { add("已知事件 $it") }
        metrics.usageUnknownEvents?.let { add("未知事件 $it") }
    }
    return parts.takeIf { it.isNotEmpty() }?.joinToString(" · ")
}

// ── 渲染 ───────────────────────────────────────────────────────────────────

@Composable
fun UsagePanel(state: UsagePanelState, modifier: Modifier = Modifier) {
    val mq = LocalMq.current
    Column(modifier.fillMaxWidth()) {
        SectionLabel("分类用量")
        Spacer(Modifier.height(SpaceSm))
        UsageBlockCard(
            title = "当期账面",
            subtitle = "按账户全部组织合计（该接口不按组织过滤）",
            block = state.ledger,
            tag = "usage-ledger",
        ) { ledger -> UsageLedgerBody(ledger) }
        Spacer(Modifier.height(SpaceMd))
        UsageBlockCard(
            title = "分类消耗",
            subtitle = if (state.orgId.isBlank()) "该接口按组织过滤；当前未选择组织" else "仅当前组织 ${state.orgId}",
            block = state.summary,
            tag = "usage-summary",
        ) { summary -> UsageSummaryBody(summary) }
        Spacer(Modifier.height(SpaceSm))
        Text(
            "两个接口口径不同：当期账面汇总该账户的全部组织；分类消耗只统计当前组织，非成员或组织不存在时接口返回 404，本面板会如实显示原因。",
            style = MaterialTheme.typography.labelSmall,
            color = mq.textFaint,
        )
    }
}

@Composable
private fun <T> UsageBlockCard(
    title: String,
    subtitle: String,
    block: UsageBlockState<T>,
    tag: String,
    body: @Composable (T) -> Unit,
) {
    val mq = LocalMq.current
    MqCard(tone = mq.surface, modifier = Modifier.testTag(tag)) {
        Text(title, style = MaterialTheme.typography.titleSmall, color = mq.text)
        Text(subtitle, style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
        Spacer(Modifier.height(SpaceSm))
        when (block) {
            UsageBlockState.Loading -> Row(verticalAlignment = Alignment.CenterVertically) {
                // 系统动画关闭时不启动无限旋转的进度环，直接落静态终态（确定态进度环）。
                if (rememberReduceMotion()) {
                    CircularProgressIndicator(
                        progress = { 0f },
                        modifier = Modifier.size(16.dp).testTag("usage-loading"),
                        strokeWidth = 2.dp,
                        color = mq.accent,
                    )
                } else {
                    CircularProgressIndicator(
                        Modifier.size(16.dp).testTag("usage-loading"),
                        strokeWidth = 2.dp,
                        color = mq.accent,
                    )
                }
                Spacer(Modifier.width(SpaceSm))
                Text("正在读取用量…", style = MaterialTheme.typography.bodySmall, color = mq.textSoft)
            }
            is UsageBlockState.NeedsRelogin -> {
                StatusChip(USAGE_RELOGIN_TITLE, Amber)
                Spacer(Modifier.height(SpaceXsPlus))
                Text(usageReloginCopy(block.reason), style = MaterialTheme.typography.bodySmall, color = mq.textSoft)
            }
            is UsageBlockState.Failed -> {
                StatusChip("读取失败", Red)
                Spacer(Modifier.height(SpaceXsPlus))
                Text(usageFailureCopy(block.failure), style = MaterialTheme.typography.bodySmall, color = mq.textSoft)
            }
            is UsageBlockState.Live -> {
                Text(usageProvenanceText(block), style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
                Spacer(Modifier.height(SpaceSm))
                body(block.value)
            }
            is UsageBlockState.Cached -> {
                StatusChip("来自缓存", Amber)
                Spacer(Modifier.height(SpaceXsPlus))
                Text(usageProvenanceText(block), style = MaterialTheme.typography.labelSmall, color = Amber)
                Spacer(Modifier.height(SpaceSm))
                body(block.value)
            }
        }
    }
}

@Composable
private fun UsageLedgerBody(ledger: UsageLedger) {
    val mq = LocalMq.current
    if (!ledger.hasRecords) {
        Text(
            USAGE_NO_RECORDS,
            style = MaterialTheme.typography.bodySmall,
            color = mq.textSoft,
            modifier = Modifier.testTag("usage-ledger-empty"),
        )
        return
    }
    ledger.items.forEach { item ->
        Text(usageText(item.label), style = MaterialTheme.typography.bodyMedium, color = mq.text)
        KeyValueRow("分项已用", usageNumberText(item.used, item.unit))
        KeyValueRow("分项额度", usageNumberText(item.limit, item.unit))
        KeyValueRow("分项剩余", usageNumberText(item.remaining, item.unit))
        KeyValueRow("分项更新于", usageText(item.updatedAt))
        item.credits?.let { credits ->
            KeyValueRow("分项积分已用", usageNumberText(credits.used, credits.unit))
            KeyValueRow("分项积分额度", usageNumberText(credits.limit, credits.unit))
            KeyValueRow("分项积分剩余", usageNumberText(credits.remaining, credits.unit))
        }
        Spacer(Modifier.height(SpaceSm))
    }
    HorizontalDivider(color = mq.line)
    Spacer(Modifier.height(SpaceSm))
    Text("当期汇总", style = MaterialTheme.typography.titleSmall, color = mq.text)
    val totals = ledger.totals
    if (totals == null) {
        Text(USAGE_MISSING_TOTALS, style = MaterialTheme.typography.bodySmall, color = mq.textSoft)
    } else {
        val unit = totals.unit ?: ledger.unit
        KeyValueRow("合计已用（consumed）", usageNumberText(totals.used, unit))
        KeyValueRow("合计额度（granted）", usageNumberText(totals.limit, unit))
        KeyValueRow("合计剩余", usageNumberText(totals.remaining, unit))
    }
    KeyValueRow("周期起", usageText(ledger.periodStart))
    KeyValueRow("周期止", usageText(ledger.periodEnd))
    KeyValueRow("重置时间", usageText(ledger.resetsAt))
    Spacer(Modifier.height(SpaceSm))
    Text("积分折算", style = MaterialTheme.typography.titleSmall, color = mq.text)
    val credits = ledger.credits
    if (credits == null) {
        KeyValueRow("积分折算", USAGE_MISSING_FIELD)
    } else {
        KeyValueRow("积分已用", usageNumberText(credits.used, credits.unit))
        KeyValueRow("积分额度", usageNumberText(credits.limit, credits.unit))
        KeyValueRow("积分剩余", usageNumberText(credits.remaining, credits.unit))
        credits.basis?.takeIf { it.isNotBlank() }?.let {
            Text(it, style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
        }
    }
}

@Composable
private fun UsageSummaryBody(summary: UsageSummary) {
    val mq = LocalMq.current
    val totals = summary.totals
    if (totals == null) {
        Text(
            USAGE_MISSING_TOTALS,
            style = MaterialTheme.typography.bodySmall,
            color = mq.textSoft,
            modifier = Modifier.testTag("usage-summary-no-totals"),
        )
        summary.totalsReason?.takeIf { it.isNotBlank() }?.let {
            Text("原因：$it", style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
        }
    } else {
        Text("当期汇总", style = MaterialTheme.typography.titleSmall, color = mq.text)
        KeyValueRow("事件数", usageEventCountText(totals))
        KeyValueRow("用量", usageAmountText(totals))
        KeyValueRow("积分", usageCreditsText(totals))
        usageCoverageText(totals)?.let {
            Text(it, style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
        }
    }
    Spacer(Modifier.height(SpaceSmPlus))
    UsageCategory.ALL.forEach { category ->
        UsageCategoryRow(category, summary.category(category))
    }
    summary.categories.filter { it.category == null }.forEach { row ->
        UsageUnknownCategoryRow(row)
    }
}

@Composable
private fun UsageCategoryRow(category: UsageCategory, row: CategoryUsage?) {
    val mq = LocalMq.current
    Column(Modifier.fillMaxWidth().testTag("usage-category-${category.wire}")) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(usageCategoryLabel(category), style = MaterialTheme.typography.titleSmall, color = mq.text)
            if (category == UsageCategory.UNCLASSIFIED) {
                Spacer(Modifier.width(SpaceSm))
                Tag("单独统计，不并入「其他」")
            }
        }
        if (row == null) {
            Text(USAGE_MISSING_CATEGORY, style = MaterialTheme.typography.bodySmall, color = mq.textSoft)
        } else {
            row.explanation?.takeIf { it.isNotBlank() }?.let {
                Text(it, style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
            }
            KeyValueRow("事件数", usageEventCountText(row.metrics))
            KeyValueRow("用量", usageAmountText(row.metrics))
            KeyValueRow("积分", usageCreditsText(row.metrics))
            usageCoverageText(row.metrics)?.let {
                Text(it, style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
            }
        }
        Spacer(Modifier.height(SpaceSmPlus))
    }
}

/** 服务端未来新增的分类：不丢弃、不并进五类，单独列出并如实标注。 */
@Composable
private fun UsageUnknownCategoryRow(row: CategoryUsage) {
    val mq = LocalMq.current
    Column(Modifier.fillMaxWidth().testTag("usage-category-unknown-${row.wireCategory}")) {
        Text("${row.wireCategory}（服务端新增分类）", style = MaterialTheme.typography.titleSmall, color = mq.text)
        KeyValueRow("事件数", usageEventCountText(row.metrics))
        KeyValueRow("用量", usageAmountText(row.metrics))
        KeyValueRow("积分", usageCreditsText(row.metrics))
        Spacer(Modifier.height(SpaceSmPlus))
    }
}

// ── 接线 ───────────────────────────────────────────────────────────────────

/**
 * 读数状态机：未登录不发任何请求；登录后先给明确加载态，再按 [usageBlockOf] 的三态落地。
 * 账面接口忽略 org_id（按全部组织汇总），所以固定传空串；分类汇总必须带组织 id。
 */
@Composable
fun rememberUsagePanelState(api: UsageApi, orgId: String, signedIn: Boolean): UsagePanelState {
    var state by remember(api, orgId, signedIn) {
        mutableStateOf(UsagePanelState(UsageBlockState.Loading, UsageBlockState.Loading, orgId))
    }
    LaunchedEffect(api, orgId, signedIn) {
        if (!signedIn) {
            val relogin = UsageBlockState.NeedsRelogin(UsageReloginReason.NOT_SIGNED_IN)
            state = UsagePanelState(relogin, relogin, orgId)
            return@LaunchedEffect
        }
        state = UsagePanelState(UsageBlockState.Loading, UsageBlockState.Loading, orgId)
        val ledger = usageBlockOf(api.loadLedger(""))
        val summary = usageBlockOf(api.loadSummary(orgId))
        state = UsagePanelState(ledger, summary, orgId)
    }
    return state
}

/** 生产接线：缓存隔离键必须含站点与用户；令牌只经 [CloudUsageHttp] 注入，本层不接触。 */
@Composable
fun UsagePanelSection(
    cloud: AccountSessionManager,
    status: CloudStatus,
    site: String,
    cache: UsageCache = UsageCache.None,
) {
    val userId = status.identity?.userId.orEmpty()
    val api = remember(cloud, site, userId, cache) {
        UsageApi(CloudUsageHttp(cloud), scope = "$site\u0000$userId", cache = cache)
    }
    UsagePanel(rememberUsagePanelState(
        api = api,
        orgId = status.identity?.selectedOrgId.orEmpty(),
        signedIn = status.identity != null && !status.needsReconnect,
    ))
}
