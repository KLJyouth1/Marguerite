package app.marguerite.phone

import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * 分类用量数据层测试。夹具逐字段镜像服务端：
 * - `server/app/account_api.py` 的 `/account/usage`（含 credits 块与周期字段）；
 * - `server/app/multitenant/usage_events.py` 的 `_metric_dict` / `_share` / `_attach_amounts`
 *   与 `query_events` 的顶层结构（`/account/usage/summary`）。
 * 因此断言里出现的 null / 0 都是服务端真会给的形状，不是本层编的。
 */
class UsageApiTest {
    companion object {
        private const val SCOPE = "https://account.example.test\u0000user-1"
        private const val OTHER_SCOPE = "https://account.example.test\u0000user-2"
        private const val ORG = "org-1"
        private const val T0 = 1_765_771_200_000L
        private const val UPDATED_AT_MS = 1_765_771_200_000L
        private const val UPDATED_AT = "2026-12-15T12:00:00+08:00"
        private const val ROUNDED = "rounded_down_to_basis_points; unknown usage events excluded from denominator"
        private const val UNKNOWN_USAGE = "category_usage_unknown"
        private const val AMOUNT_PARTIAL = "one_or_more_events_have_no_reported_amount"
    }

    private class FakeGateway : UsageAuthorizedHttp {
        val calls = mutableListOf<Pair<String, String>>()
        var respond: (String) -> Http.Reply = { Http.Reply(500, null) }

        override suspend fun get(path: String, orgId: String): Http.Reply {
            calls += path to orgId
            return respond(path)
        }
    }

    private fun api(
        gateway: FakeGateway,
        cache: UsageCache = UsageCache.None,
        scope: String = SCOPE,
        clock: () -> Long = { T0 },
    ) = UsageApi(gateway, scope, cache, clock)

    // ---------------------------------------------------------------- 夹具

    private val EXPLANATIONS = mapOf(
        "conversation" to "有会话或对话上下文的模型调用",
        "task" to "有关联 task/run 上下文的模型调用",
        "mcp" to "有 MCP server/tool 上下文的模型调用",
        "other" to "已明确不属于对话、任务或 MCP 的其他用量",
        "unclassified" to "历史记录或缺少可信业务上下文，尚未归类",
        "agent" to "服务端未来新增的分类",
    )

    private fun json(value: Long?): String = value?.toString() ?: "null"

    private fun json(value: String?): String = value?.let { "\"$it\"" } ?: "null"

    /** 分类行：`_metric_dict` + `explanation` + `_share` + `_attach_amounts`（含服务端平铺的重复字段）。 */
    private fun categoryRow(
        category: String,
        eventCount: Int,
        knownUsageAmount: Long?,
        usageAmount: Long?,
        usageCoverage: String,
        usageKnownEvents: Int,
        usageUnknownEvents: Int,
        shareNumerator: Long?,
        shareDenominator: Long?,
        shareBasisPoints: Long?,
        shareReason: String,
        knownCredits: Long? = null,
        credits: Long? = null,
        creditsCoverage: String = "none",
        amountMinor: Long? = null,
        knownAmountMinor: Long? = null,
        currency: String? = null,
        amountCoverage: String = "none",
        amountKnownEvents: Int = 0,
        amountUnknownEvents: Int = eventCount,
        amountReason: String? = AMOUNT_PARTIAL,
        knownByCurrency: String = "[]",
    ): String = """
    {
      "event_count": $eventCount,
      "usage_unit": "tokens",
      "known_usage_amount": ${json(knownUsageAmount)},
      "usage_amount": ${json(usageAmount)},
      "usage_coverage": "$usageCoverage",
      "usage_known_events": $usageKnownEvents,
      "usage_unknown_events": $usageUnknownEvents,
      "credits": ${json(credits)},
      "known_credits": ${json(knownCredits)},
      "credits_unit": "credits",
      "credits_coverage": "$creditsCoverage",
      "updated_at_ms": $UPDATED_AT_MS,
      "updated_at": "$UPDATED_AT",
      "category": "$category",
      "explanation": "${EXPLANATIONS.getValue(category)}",
      "share": {
        "basis": "known_usage_amount",
        "numerator": ${json(shareNumerator)},
        "denominator": ${json(shareDenominator)},
        "basis_points": ${json(shareBasisPoints)},
        "reason": "$shareReason"
      },
      "amounts": {
        "amount_minor": ${json(amountMinor)},
        "known_amount_minor": ${json(knownAmountMinor)},
        "currency": ${json(currency)},
        "known_by_currency": $knownByCurrency,
        "amount_coverage": "$amountCoverage",
        "amount_known_events": $amountKnownEvents,
        "amount_unknown_events": $amountUnknownEvents,
        "amount_reason": ${json(amountReason)},
        "aggregation": "per_currency_only"
      },
      "amount_minor": ${json(amountMinor)},
      "known_amount_minor": ${json(knownAmountMinor)},
      "currency": ${json(currency)},
      "amount_coverage": "$amountCoverage",
      "amount_reason": ${json(amountReason)}
    }
    """.trimIndent()

    /** 汇总行（带 token 分项；本夹具只覆盖 partial / none 覆盖度，服务端此时顶层 token 数字为 null）。 */
    private fun totalsRow(
        eventCount: Int,
        knownUsageAmount: Long?,
        usageAmount: Long?,
        usageCoverage: String,
        usageKnownEvents: Int,
        usageUnknownEvents: Int,
        knownCredits: Long? = null,
        credits: Long? = null,
        creditsCoverage: String = "none",
        knownPromptTokens: Long? = null,
        knownCachedTokens: Long? = null,
        knownCompletionTokens: Long? = null,
        knownTotalTokens: Long? = null,
        tokenCoverage: String = "none",
        amountMinor: Long? = null,
        knownAmountMinor: Long? = null,
        currency: String? = null,
        amountCoverage: String = "none",
        amountKnownEvents: Int = 0,
        amountUnknownEvents: Int = eventCount,
        amountReason: String? = AMOUNT_PARTIAL,
        knownByCurrency: String = "[]",
    ): String = """
    {
      "event_count": $eventCount,
      "usage_unit": "tokens",
      "known_usage_amount": ${json(knownUsageAmount)},
      "usage_amount": ${json(usageAmount)},
      "usage_coverage": "$usageCoverage",
      "usage_known_events": $usageKnownEvents,
      "usage_unknown_events": $usageUnknownEvents,
      "credits": ${json(credits)},
      "known_credits": ${json(knownCredits)},
      "credits_unit": "credits",
      "credits_coverage": "$creditsCoverage",
      "updated_at_ms": $UPDATED_AT_MS,
      "updated_at": "$UPDATED_AT",
      "prompt_tokens": null,
      "known_prompt_tokens": ${json(knownPromptTokens)},
      "prompt_tokens_coverage": "$tokenCoverage",
      "cached_tokens": null,
      "known_cached_tokens": ${json(knownCachedTokens)},
      "cached_tokens_coverage": "$tokenCoverage",
      "completion_tokens": null,
      "known_completion_tokens": ${json(knownCompletionTokens)},
      "completion_tokens_coverage": "$tokenCoverage",
      "total_tokens": null,
      "known_total_tokens": ${json(knownTotalTokens)},
      "total_tokens_coverage": "$tokenCoverage",
      "amounts": {
        "amount_minor": ${json(amountMinor)},
        "known_amount_minor": ${json(knownAmountMinor)},
        "currency": ${json(currency)},
        "known_by_currency": $knownByCurrency,
        "amount_coverage": "$amountCoverage",
        "amount_known_events": $amountKnownEvents,
        "amount_unknown_events": $amountUnknownEvents,
        "amount_reason": ${json(amountReason)},
        "aggregation": "per_currency_only"
      },
      "amount_minor": ${json(amountMinor)},
      "known_amount_minor": ${json(knownAmountMinor)},
      "currency": ${json(currency)},
      "amount_coverage": "$amountCoverage",
      "amount_reason": ${json(amountReason)}
    }
    """.trimIndent()

    private fun summaryBody(
        rows: List<String>,
        totals: String,
        totalsReason: String = "null",
        dataQuality: String = DATA_QUALITY,
    ): String = """
    {
      "schema_version": "usage-events/v1",
      "filters": {
        "org_id": "$ORG", "period": "2026-12", "period_start_ms": null, "model": null,
        "model_status": null, "category": null, "unit": "token", "start_ms": null,
        "end_ms": null, "user_id": null
      },
      "scope": [{"org_id": "$ORG", "role": "owner"}],
      "data_basis": {
        "source": "mt_usage_events",
        "quota_balance_endpoint": "/api/v1/account/usage",
        "amount_estimation": "not_performed",
        "missing_values": "null_with_reason"
      },
      "totals": $totals,
      "totals_reason": $totalsReason,
      "categories": [${rows.joinToString(",")}],
      "models": [],
      "orgs": [],
      "data_quality": $dataQuality
    }
    """.trimIndent()

    private val DATA_QUALITY = """
    {
      "unclassified_events": 2,
      "missing_model_events": 1,
      "unknown_model_events": 1,
      "price_missing_events": 5,
      "explanation": "未知用量、模型或价格均保留 null；分类占比只基于已知 usage_amount，并显式标记覆盖率。"
    }
    """.trimIndent()

    private val DATA_QUALITY_EMPTY = """
    {
      "unclassified_events": 0,
      "missing_model_events": 0,
      "unknown_model_events": 0,
      "price_missing_events": 0,
      "explanation": "未知用量、模型或价格均保留 null；分类占比只基于已知 usage_amount，并显式标记覆盖率。"
    }
    """.trimIndent()

    private val CONVERSATION_ROW = categoryRow(
        category = "conversation", eventCount = 2,
        knownUsageAmount = 300, usageAmount = 300, usageCoverage = "complete",
        usageKnownEvents = 2, usageUnknownEvents = 0,
        shareNumerator = 300, shareDenominator = 500, shareBasisPoints = 6000, shareReason = ROUNDED,
        knownCredits = 2, credits = null, creditsCoverage = "partial",
    )

    private val TASK_ROW = categoryRow(
        category = "task", eventCount = 1,
        knownUsageAmount = 200, usageAmount = 200, usageCoverage = "complete",
        usageKnownEvents = 1, usageUnknownEvents = 0,
        shareNumerator = 200, shareDenominator = 500, shareBasisPoints = 4000, shareReason = ROUNDED,
        amountMinor = 300, knownAmountMinor = 300, currency = "CNY",
        amountCoverage = "complete", amountKnownEvents = 1, amountUnknownEvents = 0,
        amountReason = null,
        knownByCurrency = """[{"currency": "CNY", "known_amount_minor": 300, "amount_known_events": 1}]""",
    )

    private val MCP_ROW = categoryRow(
        category = "mcp", eventCount = 1,
        knownUsageAmount = null, usageAmount = null, usageCoverage = "none",
        usageKnownEvents = 0, usageUnknownEvents = 1,
        shareNumerator = null, shareDenominator = 500, shareBasisPoints = null, shareReason = UNKNOWN_USAGE,
    )

    private val OTHER_ROW = categoryRow(
        category = "other", eventCount = 1,
        knownUsageAmount = 0, usageAmount = 0, usageCoverage = "complete",
        usageKnownEvents = 1, usageUnknownEvents = 0,
        shareNumerator = 0, shareDenominator = 500, shareBasisPoints = 0, shareReason = ROUNDED,
    )

    private val UNCLASSIFIED_ROW = categoryRow(
        category = "unclassified", eventCount = 2,
        knownUsageAmount = null, usageAmount = null, usageCoverage = "none",
        usageKnownEvents = 0, usageUnknownEvents = 2,
        shareNumerator = null, shareDenominator = 500, shareBasisPoints = null, shareReason = UNKNOWN_USAGE,
    )

    private val FIVE_TOTALS = totalsRow(
        eventCount = 7, knownUsageAmount = 500, usageAmount = null, usageCoverage = "partial",
        usageKnownEvents = 4, usageUnknownEvents = 3,
        knownCredits = 2, credits = null, creditsCoverage = "partial",
        knownPromptTokens = 100, knownCachedTokens = 10, knownCompletionTokens = 20,
        knownTotalTokens = 120, tokenCoverage = "partial",
        knownAmountMinor = 300, amountCoverage = "partial", amountKnownEvents = 1, amountUnknownEvents = 6,
        knownByCurrency = """[{"currency": "CNY", "known_amount_minor": 300, "amount_known_events": 1}]""",
    )

    private val SUMMARY_FIVE = summaryBody(
        rows = listOf(CONVERSATION_ROW, TASK_ROW, MCP_ROW, OTHER_ROW, UNCLASSIFIED_ROW),
        totals = FIVE_TOTALS,
    )

    private val SUMMARY_TWO = summaryBody(
        rows = listOf(CONVERSATION_ROW, TASK_ROW),
        totals = totalsRow(
            eventCount = 3, knownUsageAmount = 500, usageAmount = 500, usageCoverage = "complete",
            usageKnownEvents = 3, usageUnknownEvents = 0,
            knownCredits = 2, credits = null, creditsCoverage = "partial",
            knownAmountMinor = 300, amountCoverage = "partial", amountKnownEvents = 1, amountUnknownEvents = 2,
            knownByCurrency = """[{"currency": "CNY", "known_amount_minor": 300, "amount_known_events": 1}]""",
        ),
        dataQuality = """
        {
          "unclassified_events": 0,
          "missing_model_events": 0,
          "unknown_model_events": 1,
          "price_missing_events": 2,
          "explanation": "未知用量、模型或价格均保留 null；分类占比只基于已知 usage_amount，并显式标记覆盖率。"
        }
        """.trimIndent(),
    )

    private val SUMMARY_NO_EVENTS = summaryBody(
        rows = emptyList(),
        totals = "null",
        totalsReason = "\"no_matching_usage_events\"",
        dataQuality = DATA_QUALITY_EMPTY,
    )

    private val SUMMARY_UNKNOWN_CATEGORY = summaryBody(
        rows = listOf(
            categoryRow(
                category = "agent", eventCount = 1,
                knownUsageAmount = 42, usageAmount = 42, usageCoverage = "complete",
                usageKnownEvents = 1, usageUnknownEvents = 0,
                shareNumerator = 42, shareDenominator = 42, shareBasisPoints = 10000, shareReason = ROUNDED,
            ),
        ),
        totals = totalsRow(
            eventCount = 1, knownUsageAmount = 42, usageAmount = 42, usageCoverage = "complete",
            usageKnownEvents = 1, usageUnknownEvents = 0,
        ),
        dataQuality = DATA_QUALITY_EMPTY,
    )

    private val LEDGER_FULL = """
    {
      "items": [
        {
          "label": "Token 用量",
          "used": 123456,
          "limit": 1000000,
          "remaining": 876544,
          "unit": "tokens",
          "updated_at": "$UPDATED_AT",
          "credits": {"used": 62, "limit": 500, "remaining": 438, "unit": "credits"}
        },
        {
          "label": "缓存用量（EDG）",
          "used": 100,
          "limit": 5000,
          "remaining": 4900,
          "unit": "edg_cache",
          "updated_at": "$UPDATED_AT"
        }
      ],
      "totals": {"used": 123456, "limit": 1000000, "remaining": 876544, "unit": "tokens"},
      "unit": "tokens",
      "credits": {
        "used": 62, "limit": 500, "remaining": 438, "unit": "credits",
        "basis": "按公布换算表折算，仅供展示"
      },
      "period_start": "2026-12-01",
      "period_end": "2026-12-31",
      "resets_at": "2027-01-01T00:00:00+08:00"
    }
    """.trimIndent()

    // ---------------------------------------------------------------- 账面

    @Test fun ledgerWithBalancesParsesItemsTotalsCreditsAndPeriod() = runBlocking {
        val gateway = FakeGateway().apply { respond = { Http.Reply(200, null, body = LEDGER_FULL) } }

        val read = api(gateway).loadLedger(ORG)

        assertEquals(UsageSource.LIVE, read.source)
        assertEquals(T0, read.fetchedAtMs)
        assertNull(read.failureOrNull)
        val ledger = requireNotNull(read.valueOrNull)
        assertTrue(ledger.hasRecords)
        assertTrue(ledger.hasTotals)
        assertTrue(ledger.hasCredits)
        assertTrue(ledger.hasPeriod)
        assertEquals(2, ledger.items.size)
        val token = ledger.items.first { it.unit == "tokens" }
        assertEquals("Token 用量", token.label)
        assertEquals(123456L, token.used)
        assertEquals(1000000L, token.limit)
        assertEquals(876544L, token.remaining)
        assertEquals(UPDATED_AT, token.updatedAt)
        assertEquals(62L, token.credits?.used)
        assertEquals(438L, token.credits?.remaining)
        val cache = ledger.items.first { it.unit == "edg_cache" }
        assertEquals(100L, cache.used)
        assertNull(cache.credits)
        assertEquals(123456L, ledger.totals?.used)
        assertEquals(1000000L, ledger.totals?.limit)
        assertEquals(876544L, ledger.totals?.remaining)
        assertEquals("tokens", ledger.totals?.unit)
        assertEquals(62L, ledger.credits?.used)
        assertEquals(500L, ledger.credits?.limit)
        assertEquals("按公布换算表折算，仅供展示", ledger.credits?.basis)
        assertEquals("2026-12-01", ledger.periodStart)
        assertEquals("2026-12-31", ledger.periodEnd)
        assertEquals("2027-01-01T00:00:00+08:00", ledger.resetsAt)
        assertEquals(listOf(UsageApi.LEDGER_PATH to ORG), gateway.calls)
    }

    @Test fun ledgerWithoutBalanceRowsKeepsNullTotalsCreditsAndPeriodInsteadOfZero() = runBlocking {
        val gateway = FakeGateway().apply { respond = { Http.Reply(200, null, body = """{"items": []}""") } }

        val read = api(gateway).loadLedger(ORG)

        val ledger = requireNotNull(read.valueOrNull)
        assertFalse(ledger.hasRecords)
        assertFalse(ledger.hasTotals)
        assertFalse(ledger.hasCredits)
        assertFalse(ledger.hasPeriod)
        assertTrue(ledger.items.isEmpty())
        assertNull(ledger.totals)
        assertNull(ledger.credits)
        assertNull(ledger.periodStart)
        assertNull(ledger.periodEnd)
        assertNull(ledger.resetsAt)
        // 不得出现伪造 0：空账本里没有任何数值字段是 0。
        val numbers = ledger.items.flatMap { listOf(it.used, it.limit, it.remaining) } + listOf(
            ledger.totals?.used, ledger.totals?.limit, ledger.totals?.remaining,
            ledger.credits?.used, ledger.credits?.limit, ledger.credits?.remaining,
        )
        assertTrue(numbers.all { it == null })
    }

    @Test fun ledgerItemNullNumbersStayNullAndServerZeroStaysZero() = runBlocking {
        val body = """
        {
          "items": [
            {"label": "Token 用量", "used": null, "limit": null, "remaining": null, "unit": "tokens", "updated_at": null},
            {"label": "缓存用量（EDG）", "used": 0, "limit": 5000, "remaining": 5000, "unit": "edg_cache", "updated_at": "$UPDATED_AT"}
          ]
        }
        """.trimIndent()
        val gateway = FakeGateway().apply { respond = { Http.Reply(200, null, body = body) } }

        val ledger = requireNotNull(api(gateway).loadLedger(ORG).valueOrNull)

        val token = ledger.items.first { it.unit == "tokens" }
        assertNull(token.used)
        assertNull(token.limit)
        assertNull(token.remaining)
        assertNull(token.updatedAt)
        assertNull(token.credits)
        // 服务端真给的 0 是事实，不能被洗成 null。
        val cache = ledger.items.first { it.unit == "edg_cache" }
        assertEquals(0L, cache.used)
        assertEquals(5000L, cache.limit)
        assertNull(ledger.totals)
    }

    // ---------------------------------------------------------------- 分类汇总

    @Test fun summaryParsesFiveCategoriesAndKeepsServerNulls() = runBlocking {
        val gateway = FakeGateway().apply { respond = { Http.Reply(200, null, body = SUMMARY_FIVE) } }

        val read = api(gateway).loadSummary(ORG)

        assertEquals(UsageSource.LIVE, read.source)
        assertEquals(listOf(UsageApi.SUMMARY_PATH to ORG), gateway.calls)
        val summary = requireNotNull(read.valueOrNull)
        assertEquals("usage-events/v1", summary.schemaVersion)
        assertEquals(UsageCategory.ALL, summary.presentCategories)
        assertTrue(summary.missingCategories.isEmpty())
        assertEquals(5, summary.categories.size)

        val conversation = requireNotNull(summary.category(UsageCategory.CONVERSATION))
        assertEquals("conversation", conversation.wireCategory)
        assertEquals("有会话或对话上下文的模型调用", conversation.explanation)
        assertEquals(2L, conversation.metrics.eventCount)
        assertEquals("tokens", conversation.metrics.usageUnit)
        assertEquals(300L, conversation.metrics.usageAmount)
        assertEquals(300L, conversation.metrics.knownUsageAmount)
        assertEquals("complete", conversation.metrics.usageCoverage)
        assertEquals(2L, conversation.metrics.usageKnownEvents)
        assertEquals(0L, conversation.metrics.usageUnknownEvents)
        // 服务端 null 的指标保持 null；覆盖不完整时 credits 为 null 而 known_credits 有值。
        assertNull(conversation.metrics.credits)
        assertEquals(2L, conversation.metrics.knownCredits)
        assertEquals("partial", conversation.metrics.creditsCoverage)
        assertEquals(6000L, conversation.metrics.share?.basisPoints)
        assertEquals("known_usage_amount", conversation.metrics.share?.basis)
        assertEquals(ROUNDED, conversation.metrics.share?.reason)
        assertNull(conversation.metrics.tokenBreakdown)
        assertNull(conversation.metrics.amounts?.amountMinor)
        assertEquals("none", conversation.metrics.amounts?.coverage)

        val task = requireNotNull(summary.category(UsageCategory.TASK))
        assertEquals(300L, task.metrics.amounts?.amountMinor)
        assertEquals("CNY", task.metrics.amounts?.currency)
        assertEquals("complete", task.metrics.amounts?.coverage)
        assertNull(task.metrics.amounts?.reason)
        assertEquals(1, task.metrics.amounts?.knownByCurrency?.size)
        assertEquals(300L, task.metrics.amounts?.knownByCurrency?.single()?.knownAmountMinor)

        val mcp = requireNotNull(summary.category(UsageCategory.MCP))
        assertNull(mcp.metrics.usageAmount)
        assertNull(mcp.metrics.knownUsageAmount)
        assertEquals("none", mcp.metrics.usageCoverage)
        assertEquals(1L, mcp.metrics.usageUnknownEvents)
        assertNull(mcp.metrics.share?.basisPoints)
        assertEquals(UNKNOWN_USAGE, mcp.metrics.share?.reason)

        val totals = requireNotNull(summary.totals)
        assertNull(totals.usageAmount)
        assertEquals(500L, totals.knownUsageAmount)
        assertEquals("partial", totals.usageCoverage)
        assertEquals(4L, totals.usageKnownEvents)
        assertEquals(3L, totals.usageUnknownEvents)
        assertNull(totals.credits)
        assertEquals(2L, totals.knownCredits)
        assertNull(totals.tokenBreakdown?.total?.amount)
        assertEquals(120L, totals.tokenBreakdown?.total?.knownAmount)
        assertEquals("partial", totals.tokenBreakdown?.total?.coverage)
        assertEquals(100L, totals.tokenBreakdown?.prompt?.knownAmount)
        assertEquals(10L, totals.tokenBreakdown?.cached?.knownAmount)
        assertEquals(20L, totals.tokenBreakdown?.completion?.knownAmount)
        assertEquals(300L, totals.amounts?.knownAmountMinor)
        assertNull(totals.amounts?.amountMinor)

        val quality = requireNotNull(summary.dataQuality)
        assertEquals(2L, quality.unclassifiedEvents)
        assertEquals(1L, quality.missingModelEvents)
        assertEquals(5L, quality.priceMissingEvents)
    }

    @Test fun summaryMissingCategoriesAreAbsentRowsInsteadOfZero() = runBlocking {
        val gateway = FakeGateway().apply { respond = { Http.Reply(200, null, body = SUMMARY_TWO) } }

        val summary = requireNotNull(api(gateway).loadSummary(ORG).valueOrNull)

        assertEquals(listOf(UsageCategory.CONVERSATION, UsageCategory.TASK), summary.presentCategories)
        assertEquals(
            listOf(UsageCategory.MCP, UsageCategory.OTHER, UsageCategory.UNCLASSIFIED),
            summary.missingCategories,
        )
        assertNull(summary.category(UsageCategory.MCP))
        assertNull(summary.category(UsageCategory.OTHER))
        assertNull(summary.unclassified)
        // 缺类不补行、不补 0。
        assertEquals(2, summary.categories.size)
        assertTrue(summary.categories.none { it.metrics.eventCount == 0L })
    }

    @Test fun unclassifiedIsCountedOnItsOwnAndNeverMergedIntoOther() = runBlocking {
        val gateway = FakeGateway().apply { respond = { Http.Reply(200, null, body = SUMMARY_FIVE) } }

        val summary = requireNotNull(api(gateway).loadSummary(ORG).valueOrNull)

        val other = requireNotNull(summary.category(UsageCategory.OTHER))
        val unclassified = requireNotNull(summary.unclassified)
        assertEquals(1L, other.metrics.eventCount)
        assertEquals(2L, unclassified.metrics.eventCount)
        assertEquals("unclassified", unclassified.wireCategory)
        assertEquals(2L, summary.dataQuality?.unclassifiedEvents)
        // 五类各自独立：分类事件数之和等于服务端 totals（同一 where 分组），unclassified 没有被并进 other。
        assertEquals(7L, summary.categories.sumOf { it.metrics.eventCount ?: 0L })
        assertEquals(7L, summary.totals?.eventCount)
        assertEquals(0L, other.metrics.usageAmount)
        assertNull(unclassified.metrics.usageAmount)
    }

    @Test fun summaryWithoutEventsKeepsNullTotalsWithReasonAndNoRows() = runBlocking {
        val gateway = FakeGateway().apply { respond = { Http.Reply(200, null, body = SUMMARY_NO_EVENTS) } }

        val read = api(gateway).loadSummary(ORG)

        val summary = requireNotNull(read.valueOrNull)
        assertFalse(summary.hasTotals)
        assertNull(summary.totals)
        assertEquals("no_matching_usage_events", summary.totalsReason)
        assertTrue(summary.categories.isEmpty())
        assertEquals(UsageCategory.ALL, summary.missingCategories)
        assertNull(summary.unclassified)
        // 服务端真给的 0 保持 0（data_quality 计数由服务端 `int(... or 0)` 给出）。
        assertEquals(0L, summary.dataQuality?.unclassifiedEvents)
    }

    @Test fun unknownCategoryRowIsPreservedInsteadOfSilentlyDropped() = runBlocking {
        val gateway = FakeGateway().apply { respond = { Http.Reply(200, null, body = SUMMARY_UNKNOWN_CATEGORY) } }

        val summary = requireNotNull(api(gateway).loadSummary(ORG).valueOrNull)

        assertEquals(1, summary.categories.size)
        val row = summary.categories.single()
        assertEquals("agent", row.wireCategory)
        assertNull(row.category)
        assertEquals(42L, row.metrics.usageAmount)
        assertEquals(UsageCategory.ALL, summary.missingCategories)
    }

    // ---------------------------------------------------------------- 失败分类

    @Test fun httpAndTransportFailuresAreClassifiedWithoutCollapsing() = runBlocking {
        val cases = listOf(
            Http.Reply(401, null, body = """{"ok": false, "code": "UNAUTHORIZED", "error": "未登录"}""")
                to UsageFailureKind.UNAUTHORIZED,
            Http.Reply(403, null, body = """{"ok": false, "code": "USAGE_USER_FORBIDDEN", "error": "无权"}""")
                to UsageFailureKind.FORBIDDEN,
            Http.Reply(404, null, body = """{"ok": false, "code": "ORG_NOT_FOUND", "error": "不存在"}""")
                to UsageFailureKind.NOT_FOUND,
            Http.Reply(500, null) to UsageFailureKind.SERVER,
            Http.Reply(503, null) to UsageFailureKind.SERVER,
            Http.Reply(302, null) to UsageFailureKind.OTHER,
            Http.Reply(0, null, Http.TransportError.CONNECT_REFUSED) to UsageFailureKind.CONNECT_REFUSED,
            Http.Reply(0, null, Http.TransportError.TIMEOUT) to UsageFailureKind.TIMEOUT,
            Http.Reply(0, null, Http.TransportError.DNS) to UsageFailureKind.DNS,
            Http.Reply(0, null, Http.TransportError.TLS) to UsageFailureKind.TLS,
            Http.Reply(0, null, Http.TransportError.BAD_URL) to UsageFailureKind.BAD_URL,
            Http.Reply(0, null, Http.TransportError.NETWORK) to UsageFailureKind.NETWORK,
        )

        for ((httpReply, expected) in cases) {
            val gateway = FakeGateway().apply { respond = { httpReply } }

            val read = api(gateway).loadLedger(ORG)

            // 失败不得变成「空账本」：没有值、没有取数时间、没有来源，只有分类后的原因。
            assertNull("失败不能给出数据：$expected", read.valueOrNull)
            assertNull(read.fetchedAtMs)
            assertNull(read.source)
            val failure = requireNotNull(read.failureOrNull)
            assertEquals(expected, failure.kind)
            assertEquals(httpReply.status, failure.httpStatus)
            assertEquals(httpReply.transportError, failure.transport)
        }
    }

    @Test fun failureKeepsServerCodeButNeverTheResponseBody() = runBlocking {
        val flat = FakeGateway().apply {
            respond = {
                Http.Reply(403, null, body = """{"ok": false, "code": "USAGE_USER_FORBIDDEN", "error": "普通成员不能读取其他用户的用量"}""")
            }
        }
        val nested = FakeGateway().apply {
            respond = {
                Http.Reply(422, null, body = """{"error": {"message": "未知用量分类", "type": "invalid_request_error", "code": "USAGE_CATEGORY_INVALID"}}""")
            }
        }

        val flatFailure = requireNotNull(api(flat).loadSummary(ORG).failureOrNull)
        val nestedFailure = requireNotNull(api(nested).loadSummary(ORG).failureOrNull)

        assertEquals(UsageFailureKind.FORBIDDEN, flatFailure.kind)
        assertEquals("USAGE_USER_FORBIDDEN", flatFailure.serverCode)
        assertEquals(UsageFailureKind.OTHER, nestedFailure.kind)
        assertEquals("USAGE_CATEGORY_INVALID", nestedFailure.serverCode)
        assertFalse(flatFailure.toString().contains("普通成员"))
        assertFalse(nestedFailure.toString().contains("未知用量分类"))
    }

    @Test fun malformedBodyIsAFailureInsteadOfAnEmptyResult() = runBlocking {
        val ledgerBodies = listOf(
            "",
            "not json",
            "[]",
            """{"totals": {"used": 1, "limit": 2, "remaining": 1, "unit": "tokens"}}""",
            """{"items": {}}""",
            """{"items": ["not-an-object"]}""",
        )
        for (body in ledgerBodies) {
            val gateway = FakeGateway().apply { respond = { Http.Reply(200, null, body = body) } }
            val read = api(gateway).loadLedger(ORG)
            assertNull("报文 [$body] 不能被当成空账本", read.valueOrNull)
            assertEquals(
                UsageFailureKind.MALFORMED_RESPONSE,
                requireNotNull(read.failureOrNull).kind,
            )
        }

        val summaryGateway = FakeGateway().apply {
            respond = { Http.Reply(200, null, body = """{"schema_version": "usage-events/v1", "totals": null}""") }
        }
        val summaryRead = api(summaryGateway).loadSummary(ORG)
        assertNull(summaryRead.valueOrNull)
        assertEquals(
            UsageFailureKind.MALFORMED_RESPONSE,
            requireNotNull(summaryRead.failureOrNull).kind,
        )
    }

    // ---------------------------------------------------------------- 缓存与令牌

    @Test fun liveReadCachesOnlyServerBodyWithFetchTime() = runBlocking {
        val gateway = FakeGateway().apply { respond = { Http.Reply(200, null, body = LEDGER_FULL) } }
        val cache = InMemoryUsageCache()

        val read = api(gateway, cache).loadLedger(ORG)

        assertEquals(UsageSource.LIVE, read.source)
        val entry = requireNotNull(cache.read(UsageCacheKey(SCOPE, UsageApi.LEDGER_PATH, ORG)))
        assertEquals(LEDGER_FULL, entry.body)
        assertEquals(T0, entry.fetchedAtMs)
        assertEquals(SCOPE, entry.key.scope)
        assertEquals(ORG, entry.key.orgId)
    }

    @Test fun networkFailureFallsBackToCacheMarkedAsCacheWithItsOwnFetchTime() = runBlocking {
        var now = T0
        val cache = InMemoryUsageCache()
        val gateway = FakeGateway().apply { respond = { Http.Reply(200, null, body = LEDGER_FULL) } }
        val usageApi = UsageApi(gateway, SCOPE, cache) { now }
        assertEquals(UsageSource.LIVE, usageApi.loadLedger(ORG).source)

        now = T0 + 60_000
        gateway.respond = { Http.Reply(0, null, Http.TransportError.CONNECT_REFUSED) }
        val read = usageApi.loadLedger(ORG)

        assertEquals(UsageSource.CACHE, read.source)
        assertEquals(T0, read.fetchedAtMs)
        assertEquals(UsageFailureKind.CONNECT_REFUSED, requireNotNull(read.failureOrNull).kind)
        assertEquals(123456L, requireNotNull(read.valueOrNull).totals?.used)
    }

    @Test fun cacheIsIsolatedByScopeOrgAndEndpoint() = runBlocking {
        val cache = InMemoryUsageCache()
        val gateway = FakeGateway().apply { respond = { Http.Reply(200, null, body = LEDGER_FULL) } }
        api(gateway, cache).loadLedger(ORG)
        gateway.respond = { Http.Reply(0, null, Http.TransportError.TIMEOUT) }

        // 换组织、换账户、换端点都必须重新取数，不得复用别人的返回体。
        assertNull(api(gateway, cache).loadLedger("org-2").valueOrNull)
        assertNull(api(gateway, cache, scope = OTHER_SCOPE).loadLedger(ORG).valueOrNull)
        assertNull(api(gateway, cache).loadSummary(ORG).valueOrNull)
        // 同一键仍然命中。
        assertEquals(UsageSource.CACHE, api(gateway, cache).loadLedger(ORG).source)
    }

    @Test fun layerNeverReceivesOrStoresAToken() = runBlocking {
        val gateway = FakeGateway().apply { respond = { Http.Reply(200, null, body = LEDGER_FULL) } }
        val cache = InMemoryUsageCache()

        val read = api(gateway, cache).loadLedger(ORG)

        // 网关只收到路径与组织 id；本层没有令牌字段，缓存与结果里也不会出现令牌。
        assertEquals(listOf(UsageApi.LEDGER_PATH to ORG), gateway.calls)
        val dumped = read.toString() + cache.read(UsageCacheKey(SCOPE, UsageApi.LEDGER_PATH, ORG)).toString()
        assertFalse(dumped.contains("Bearer"))
        assertFalse(dumped.contains("access_token"))
        assertFalse(dumped.contains("refresh_token"))
        assertNotNull(read.valueOrNull)
    }
}
