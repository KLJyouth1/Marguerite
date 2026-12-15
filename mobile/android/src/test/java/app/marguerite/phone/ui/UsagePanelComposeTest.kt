package app.marguerite.phone.ui

import android.content.Context
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.ComposeView
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.assert
import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.hasAnyDescendant
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithTag
import app.marguerite.phone.AccountIdentity
import app.marguerite.phone.AppModel
import app.marguerite.phone.CloudPhase
import app.marguerite.phone.CloudStatus
import app.marguerite.phone.Http
import app.marguerite.phone.InMemoryUsageCache
import app.marguerite.phone.KeyBridge
import app.marguerite.phone.MainActivity
import app.marguerite.phone.PrivateStore
import app.marguerite.phone.UsageApi
import app.marguerite.phone.UsageAuthorizedHttp
import app.marguerite.phone.UsageFailure
import app.marguerite.phone.UsageFailureKind
import app.marguerite.phone.UsageLedger
import app.marguerite.phone.UsageParser
import app.marguerite.phone.UsageRead
import app.marguerite.phone.UsageSummary
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey

/**
 * 分类消耗面板的诚实性测试。夹具逐字段镜像服务端：
 * - `server/app/account_api.py` 的 `/account/usage`；
 * - `server/app/multitenant/usage_events.py` 的 `_metric_dict` 与 `query_events`（`/account/usage/summary`）。
 * 断言里的 null 是服务端真会给的形状；服务端真给的 0（other 分类）必须保持 0。
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class UsagePanelComposeTest {
    private companion object {
        const val SCOPE = "https://account.example.test\u0000user-1"
        const val ORG = "org-1"
        const val T0 = 1_765_771_200_000L
        /** 独立成值的 0（"0"、"0 tokens"、"已知事件 0"），不误伤 "10:00"、"401" 这类含 0 的合法文本。 */
        val STANDALONE_ZERO = Regex("(^|[^0-9])0([^0-9]|$)")
    }

    @get:Rule
    val compose = createAndroidComposeRule<MainActivity>()

    private class FakeGateway : UsageAuthorizedHttp {
        val calls = mutableListOf<Pair<String, String>>()
        var respond: (String) -> Http.Reply = { Http.Reply(500, null) }

        override suspend fun get(path: String, orgId: String): Http.Reply {
            calls += path to orgId
            return respond(path)
        }
    }

    private class JceKeyBridge : KeyBridge {
        private val keys = linkedMapOf<String, SecretKey>()
        override fun getOrCreate(alias: String): SecretKey = keys.getOrPut(alias) {
            KeyGenerator.getInstance("AES").apply { init(256) }.generateKey()
        }
        override fun delete(alias: String) { keys.remove(alias) }
    }

    // ── 夹具 ───────────────────────────────────────────────────────────────

    private val LEDGER_FULL = """
    {
      "items": [
        {
          "label": "Token 用量", "used": 123456, "limit": 1000000, "remaining": 876544,
          "unit": "tokens", "updated_at": "2026-12-15T12:00:00+08:00",
          "credits": {"used": 62, "limit": 500, "remaining": 438, "unit": "credits"}
        },
        {
          "label": "缓存用量（EDG）", "used": 100, "limit": 5000, "remaining": 4900,
          "unit": "edg_cache", "updated_at": "2026-12-15T12:00:00+08:00"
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

    private val LEDGER_EMPTY = """{"items": []}"""

    private val LEDGER_NULL_FIELDS = """
    {
      "items": [
        {"label": "Token 用量", "used": null, "limit": null, "remaining": null, "unit": "tokens", "updated_at": null}
      ]
    }
    """.trimIndent()

    private val SUMMARY_EMPTY = """
    {
      "schema_version": "usage-events/v1",
      "totals": null,
      "totals_reason": "no_matching_usage_events",
      "categories": []
    }
    """.trimIndent()

    private val SUMMARY_NULL_FIELDS = """
    {
      "schema_version": "usage-events/v1",
      "totals": null,
      "totals_reason": "no_matching_usage_events",
      "categories": [
        {
          "category": "mcp", "event_count": null, "usage_unit": "tokens",
          "usage_amount": null, "known_usage_amount": null, "usage_coverage": null,
          "credits": null, "known_credits": null, "credits_unit": "credits", "credits_coverage": null
        }
      ]
    }
    """.trimIndent()

    private val SUMMARY_FIVE = """
    {
      "schema_version": "usage-events/v1",
      "totals": {
        "event_count": 7, "usage_unit": "tokens",
        "usage_amount": null, "known_usage_amount": 500, "usage_coverage": "partial",
        "usage_known_events": 4, "usage_unknown_events": 3,
        "credits": null, "known_credits": 2, "credits_unit": "credits", "credits_coverage": "partial"
      },
      "categories": [
        {
          "category": "conversation", "explanation": "有会话或对话上下文的模型调用",
          "event_count": 2, "usage_unit": "tokens",
          "usage_amount": 300, "known_usage_amount": 300, "usage_coverage": "complete",
          "usage_known_events": 2, "usage_unknown_events": 0,
          "credits": null, "known_credits": 2, "credits_unit": "credits", "credits_coverage": "partial"
        },
        {
          "category": "task", "explanation": "有关联 task/run 上下文的模型调用",
          "event_count": 1, "usage_unit": "tokens",
          "usage_amount": 200, "known_usage_amount": 200, "usage_coverage": "complete",
          "usage_known_events": 1, "usage_unknown_events": 0,
          "credits": null, "known_credits": null, "credits_unit": "credits", "credits_coverage": "none"
        },
        {
          "category": "mcp", "explanation": "有 MCP server/tool 上下文的模型调用",
          "event_count": 1, "usage_unit": "tokens",
          "usage_amount": null, "known_usage_amount": null, "usage_coverage": "none",
          "usage_known_events": 0, "usage_unknown_events": 1,
          "credits": null, "known_credits": null, "credits_unit": "credits", "credits_coverage": "none"
        },
        {
          "category": "other", "explanation": "已明确不属于对话、任务或 MCP 的其他用量",
          "event_count": 1, "usage_unit": "tokens",
          "usage_amount": 0, "known_usage_amount": 0, "usage_coverage": "complete",
          "usage_known_events": 1, "usage_unknown_events": 0,
          "credits": null, "known_credits": null, "credits_unit": "credits", "credits_coverage": "none"
        },
        {
          "category": "unclassified", "explanation": "历史记录或缺少可信业务上下文，尚未归类",
          "event_count": 2, "usage_unit": "tokens",
          "usage_amount": null, "known_usage_amount": null, "usage_coverage": "none",
          "usage_known_events": 0, "usage_unknown_events": 2,
          "credits": null, "known_credits": null, "credits_unit": "credits", "credits_coverage": "none"
        }
      ],
      "data_quality": {
        "unclassified_events": 2, "missing_model_events": 1,
        "unknown_model_events": 1, "price_missing_events": 5,
        "explanation": "未知用量、模型或价格均保留 null"
      }
    }
    """.trimIndent()

    private val SUMMARY_TWO = """
    {
      "schema_version": "usage-events/v1",
      "totals": {
        "event_count": 3, "usage_unit": "tokens",
        "usage_amount": 500, "known_usage_amount": 500, "usage_coverage": "complete",
        "usage_known_events": 3, "usage_unknown_events": 0,
        "credits": null, "known_credits": 2, "credits_unit": "credits", "credits_coverage": "partial"
      },
      "categories": [
        {
          "category": "conversation", "event_count": 2, "usage_unit": "tokens",
          "usage_amount": 300, "known_usage_amount": 300, "usage_coverage": "complete",
          "usage_known_events": 2, "usage_unknown_events": 0,
          "credits": null, "known_credits": 2, "credits_unit": "credits", "credits_coverage": "partial"
        },
        {
          "category": "task", "event_count": 1, "usage_unit": "tokens",
          "usage_amount": 200, "known_usage_amount": 200, "usage_coverage": "complete",
          "usage_known_events": 1, "usage_unknown_events": 0,
          "credits": null, "known_credits": null, "credits_unit": "credits", "credits_coverage": "none"
        }
      ]
    }
    """.trimIndent()

    private val SUMMARY_UNKNOWN_CATEGORY = """
    {
      "schema_version": "usage-events/v1",
      "totals": {
        "event_count": 1, "usage_unit": "tokens",
        "usage_amount": 42, "known_usage_amount": 42, "usage_coverage": "complete",
        "usage_known_events": 1, "usage_unknown_events": 0,
        "credits": null, "known_credits": null, "credits_unit": "credits", "credits_coverage": "none"
      },
      "categories": [
        {
          "category": "agent", "event_count": 1, "usage_unit": "tokens",
          "usage_amount": 42, "known_usage_amount": 42, "usage_coverage": "complete",
          "usage_known_events": 1, "usage_unknown_events": 0,
          "credits": null, "known_credits": null, "credits_unit": "credits", "credits_coverage": "none"
        }
      ]
    }
    """.trimIndent()

    private fun ledgerOf(body: String): UsageLedger = requireNotNull(UsageParser.parseLedger(body))

    private fun summaryOf(body: String): UsageSummary = requireNotNull(UsageParser.parseSummary(body))

    private fun <T> live(value: T, at: Long = T0): UsageBlockState<T> = UsageBlockState.Live(value, at)

    // ── 断言工具 ───────────────────────────────────────────────────────────

    private fun render(content: @Composable () -> Unit) {
        val activity = compose.activity
        activity.runOnUiThread {
            val view = ComposeView(activity)
            activity.setContentView(view)
            view.setContent { MargueriteTheme(theme = "light") { content() } }
        }
        compose.waitForIdle()
    }

    private fun assertTextPresent(text: String, substring: Boolean = false) {
        val nodes = compose.onAllNodesWithText(text, substring = substring).fetchSemanticsNodes()
        assertTrue("应显示「$text」", nodes.isNotEmpty())
    }

    private fun assertTextAbsent(text: String, substring: Boolean = false) {
        val nodes = compose.onAllNodesWithText(text, substring = substring).fetchSemanticsNodes()
        assertTrue("不应显示「$text」，实际命中 ${nodes.size} 个节点", nodes.isEmpty())
    }

    private fun allTexts(): List<String> = compose.onAllNodes(
        SemanticsMatcher.keyIsDefined(SemanticsProperties.Text),
        useUnmergedTree = true,
    ).fetchSemanticsNodes().flatMap { node ->
        node.config[SemanticsProperties.Text].map { it.text }
    }

    private fun assertNoZeroFill(reason: String) {
        val offending = allTexts().filter { STANDALONE_ZERO.containsMatchIn(it) }
        assertTrue("$reason；出现 0 填充：$offending", offending.isEmpty())
    }

    // ── 状态机（纯函数）────────────────────────────────────────────────────

    @Test fun usageBlockOfNeverReplaysCacheForAuthFailures() {
        val ledger = ledgerOf(LEDGER_FULL)
        val unauthorized = UsageFailure(UsageFailureKind.UNAUTHORIZED, 401)
        val forbidden = UsageFailure(UsageFailureKind.FORBIDDEN, 403)

        assertEquals(
            UsageBlockState.NeedsRelogin(UsageReloginReason.UNAUTHORIZED),
            usageBlockOf(UsageRead.FromCache(ledger, T0, unauthorized)),
        )
        assertEquals(
            UsageBlockState.NeedsRelogin(UsageReloginReason.FORBIDDEN),
            usageBlockOf(UsageRead.FromCache(ledger, T0, forbidden)),
        )
        assertEquals(
            UsageBlockState.NeedsRelogin(UsageReloginReason.UNAUTHORIZED),
            usageBlockOf(UsageRead.Failed<UsageLedger>(unauthorized)),
        )
        // 服务端给了明确答复（404 / 报文畸形）时同样不回放旧值。
        assertTrue(
            usageBlockOf(UsageRead.FromCache(ledger, T0, UsageFailure(UsageFailureKind.NOT_FOUND, 404)))
                is UsageBlockState.Failed,
        )
        assertTrue(
            usageBlockOf(UsageRead.FromCache(ledger, T0, UsageFailure(UsageFailureKind.MALFORMED_RESPONSE, 200)))
                is UsageBlockState.Failed,
        )
        // 网络 / 服务端暂时不可用才回放缓存，且必须带取数时间与实时失败原因。
        val cached = usageBlockOf(UsageRead.FromCache(ledger, T0, UsageFailure(UsageFailureKind.CONNECT_REFUSED)))
        assertTrue(cached is UsageBlockState.Cached)
        cached as UsageBlockState.Cached
        assertEquals(T0, cached.fetchedAtMs)
        assertEquals(UsageFailureKind.CONNECT_REFUSED, cached.liveFailure.kind)
        assertTrue(usageBlockOf(UsageRead.Live(ledger, T0)) is UsageBlockState.Live)
        assertTrue(usageBlockOf(null as UsageRead<UsageLedger>?) is UsageBlockState.Loading)
    }

    // ── 无数据 / 缺字段：不得补 0 ──────────────────────────────────────────

    @Test fun emptyLedgerAndSummaryRenderNoDataInsteadOfZeroFill() {
        render {
            UsagePanel(UsagePanelState(live(ledgerOf(LEDGER_EMPTY)), live(summaryOf(SUMMARY_EMPTY)), ORG))
        }

        assertTextPresent(USAGE_NO_RECORDS)
        assertTextPresent(USAGE_MISSING_TOTALS)
        assertTextPresent(USAGE_MISSING_CATEGORY)
        assertNoZeroFill("无数据时不得出现 0 填充")
    }

    @Test fun nullFieldsRenderInterfaceNotReturnedInsteadOfZero() {
        render {
            UsagePanel(UsagePanelState(live(ledgerOf(LEDGER_NULL_FIELDS)), live(summaryOf(SUMMARY_NULL_FIELDS)), ORG))
        }

        assertTextPresent(USAGE_MISSING_FIELD)
        assertTextPresent(USAGE_MISSING_TOTALS)
        assertNoZeroFill("null 字段不得被渲染成 0")
    }

    @Test fun missingCategoriesRenderNotReturnedInsteadOfZero() {
        render {
            UsagePanel(UsagePanelState(UsageBlockState.Loading, live(summaryOf(SUMMARY_TWO)), ORG))
        }

        compose.onAllNodesWithText(USAGE_MISSING_CATEGORY).assertCountEquals(3)
        compose.onNodeWithTag("usage-category-mcp").assertExists()
        compose.onNodeWithTag("usage-category-other").assertExists()
        compose.onNodeWithTag("usage-category-unclassified").assertExists()
    }

    // ── 401 / 403：重新登录态，不回放缓存 ──────────────────────────────────

    @Test fun unauthorizedOrForbiddenNeverRendersCachedData() {
        val cachedLedger = UsageRead.FromCache(ledgerOf(LEDGER_FULL), T0, UsageFailure(UsageFailureKind.UNAUTHORIZED, 401))
        val cachedSummary = UsageRead.FromCache(summaryOf(SUMMARY_FIVE), T0, UsageFailure(UsageFailureKind.FORBIDDEN, 403))
        render {
            UsagePanel(UsagePanelState(usageBlockOf(cachedLedger), usageBlockOf(cachedSummary), ORG))
        }

        assertTextPresent(USAGE_RELOGIN_TITLE)
        assertTextAbsent("来自缓存")
        assertTextAbsent("123456", substring = true)
        assertTextAbsent(USAGE_NO_RECORDS)
    }

    @Test fun notSignedInShowsReloginAndMakesNoRequest() {
        val gateway = FakeGateway()
        val api = UsageApi(gateway, SCOPE)

        render { UsagePanel(rememberUsagePanelState(api, ORG, signedIn = false)) }

        assertTextPresent(USAGE_RELOGIN_TITLE)
        assertTrue("未登录不得发起任何请求：${gateway.calls}", gateway.calls.isEmpty())
    }

    @Test fun warmCachePlusUnauthorizedShowsReloginInsteadOfCachedNumbers() {
        val gateway = FakeGateway().apply { respond = { Http.Reply(200, null, body = LEDGER_FULL) } }
        val cache = InMemoryUsageCache()
        var attempt by mutableStateOf(0)
        render {
            val api = remember(attempt) { UsageApi(gateway, SCOPE, cache) { T0 } }
            UsagePanel(rememberUsagePanelState(api, ORG, signedIn = true))
        }
        // 先证明缓存确实被这次成功读取写热了。
        assertTextPresent("123456 tokens")

        compose.runOnIdle {
            gateway.respond = { Http.Reply(401, null, body = """{"code": "UNAUTHORIZED"}""") }
            attempt = 1
        }
        compose.waitForIdle()

        assertTextPresent(USAGE_RELOGIN_TITLE)
        assertTextAbsent("123456", substring = true)
        assertTextAbsent("来自缓存")
    }

    // ── 缓存：必须标来源与取数时间 ─────────────────────────────────────────

    @Test fun networkFailureWithCacheShowsCacheProvenanceAndFetchTime() {
        val cached = UsageRead.FromCache(
            ledgerOf(LEDGER_FULL),
            T0,
            UsageFailure(UsageFailureKind.CONNECT_REFUSED),
        )
        render {
            UsagePanel(UsagePanelState(usageBlockOf(cached), UsageBlockState.Loading, ORG))
        }

        assertTextPresent("来自缓存")
        assertTextPresent("取数时间", substring = true)
        assertTextPresent("无法连接官网服务（连接被拒绝）", substring = true)
        assertTextPresent("123456 tokens")
        assertTextPresent("正在读取用量…")
    }

    // ── 未分类独立成栏 ─────────────────────────────────────────────────────

    @Test fun unclassifiedIsItsOwnRowAndNeverMergedIntoOther() {
        render {
            UsagePanel(UsagePanelState(UsageBlockState.Loading, live(summaryOf(SUMMARY_FIVE)), ORG))
        }

        compose.onNodeWithTag("usage-category-unclassified").assertExists()
        compose.onNodeWithTag("usage-category-other").assertExists()
        compose.onNodeWithTag("usage-category-unclassified").assert(hasAnyDescendant(hasText("未分类")))
        // 未分类自己 2 个事件、other 自己 1 个事件：没有被合并。
        compose.onNodeWithTag("usage-category-unclassified").assert(hasAnyDescendant(hasText("2")))
        compose.onNodeWithTag("usage-category-other").assert(hasAnyDescendant(hasText("1")))
        // 服务端真给的 0 保持 0；未分类的 null 保持「接口未返回该字段」。
        compose.onNodeWithTag("usage-category-other").assert(hasAnyDescendant(hasText("0 tokens")))
        compose.onNodeWithTag("usage-category-unclassified").assert(hasAnyDescendant(hasText(USAGE_MISSING_FIELD)))
        assertTextPresent("单独统计，不并入「其他」")
    }

    @Test fun unknownCategoryRowIsShownInsteadOfDropped() {
        render {
            UsagePanel(UsagePanelState(UsageBlockState.Loading, live(summaryOf(SUMMARY_UNKNOWN_CATEGORY)), ORG))
        }

        compose.onNodeWithTag("usage-category-unknown-agent").assertExists()
        assertTextPresent("agent（服务端新增分类）")
        assertTextPresent("42 tokens")
    }

    // ── 失败原因：分类不塌缩，401 不显示成网络错误 ─────────────────────────

    @Test fun failuresRenderDistinctReasonsAndAuthIsNotShownAsNetworkError() {
        render {
            UsagePanel(UsagePanelState(
                UsageBlockState.Failed(UsageFailure(UsageFailureKind.NOT_FOUND, 404)),
                UsageBlockState.Failed(UsageFailure(UsageFailureKind.MALFORMED_RESPONSE, 200)),
                ORG,
            ))
        }
        assertTextPresent("当前组织下没有可读取的用量（非成员或组织不存在）")
        assertTextPresent("官网返回的用量报文无法解析", substring = true)
        assertTextAbsent("网络不可用")
        assertTextAbsent(USAGE_NO_RECORDS)

        render {
            UsagePanel(UsagePanelState(
                usageBlockOf(UsageRead.Failed<UsageLedger>(UsageFailure(UsageFailureKind.UNAUTHORIZED, 401))),
                UsageBlockState.Loading,
                ORG,
            ))
        }
        assertTextPresent(USAGE_RELOGIN_TITLE)
        assertTextAbsent("网络不可用")
    }

    @Test fun loadingStateIsExplicit() {
        render {
            UsagePanel(UsagePanelState(UsageBlockState.Loading, UsageBlockState.Loading, ORG))
        }

        compose.onAllNodesWithTag("usage-loading").assertCountEquals(2)
        assertTextPresent("正在读取用量…")
    }

    // ── 接线：面板挂在账户页内，不新增路由 ─────────────────────────────────

    @Test fun accountCenterRendersUsageSectionInPlace() {
        render {
            AccountCenterContent(
                status = CloudStatus(
                    phase = CloudPhase.ONLINE,
                    identity = AccountIdentity("user-1", "user@example.test"),
                ),
                legacy = LegacyDeviceUi(),
                desktopPaired = false,
                desktopNeedsReauth = false,
                desktopLastSyncMs = 0L,
                desktopNotice = "",
                site = "https://account.example.test",
                onLogin = { _, _ -> true },
                onLogout = {},
                onRefreshEntitlement = {},
                onRefreshSession = {},
                onRepair = {},
                onSelectOrg = {},
                onLegacyForget = {},
                onOpenWebsite = {},
                onOpenPairing = {},
                usageSection = {
                    UsagePanel(UsagePanelState(live(ledgerOf(LEDGER_FULL)), live(summaryOf(SUMMARY_FIVE)), ORG))
                },
            )
        }

        assertTextPresent("当期账面")
        assertTextPresent("分类消耗")
        assertTextPresent("未分类")
        compose.onNodeWithTag("usage-ledger").assertExists()
        compose.onNodeWithTag("usage-summary").assertExists()
    }

    /** 真实账户页（AccountScreen 调用点）必须真的把面板挂上去：只测可选槽位不算接线证据。 */
    @Test fun accountScreenRendersUsagePanelAtTheRealCallSite() {
        val context = RuntimeEnvironment.getApplication()
        val preferences = context.getSharedPreferences(
            "usage-panel-account-screen-${System.nanoTime()}",
            Context.MODE_PRIVATE,
        )
        val model = AppModel(preferences, PrivateStore(context, JceKeyBridge()))

        render { AccountScreen(model, Navigator()) }

        compose.onNodeWithTag("usage-ledger").assertExists()
        compose.onNodeWithTag("usage-summary").assertExists()
        assertTextPresent("分类用量")
        // 未登录：面板如实显示「需要重新登录」，不发起请求、不编造任何用量数字。
        assertTextPresent(USAGE_RELOGIN_TITLE)
    }
}
