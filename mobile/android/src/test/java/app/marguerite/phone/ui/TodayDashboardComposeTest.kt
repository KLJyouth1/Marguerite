package app.marguerite.phone.ui

import android.content.Context
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.snapshots.Snapshot
import androidx.compose.ui.platform.ComposeView
import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import app.marguerite.phone.AppModel
import app.marguerite.phone.DesktopReadFailure
import app.marguerite.phone.DesktopSessionRow
import app.marguerite.phone.DesktopSessionsSnapshot
import app.marguerite.phone.KeyBridge
import app.marguerite.phone.MainActivity
import app.marguerite.phone.MemoryItem
import app.marguerite.phone.PrivateStore
import app.marguerite.phone.RpcPhase
import app.marguerite.phone.Status
import app.marguerite.phone.Task
import app.marguerite.phone.UsageLedger
import app.marguerite.phone.UsageLedgerItem
import app.marguerite.phone.UsageLedgerTotals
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
 * Today 仪表盘的呈现层：每个面板在「有数据 / 无数据 / 不可得」三种输入下真的渲染成什么。
 *
 * 重点判据：**不可得不得渲染成 0**（把未知改成 0，这里的用例必须红）；
 * 显隐切换与密度切换真的改变渲染出来的面板集合；偏好改动真的落盘。
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class TodayDashboardComposeTest {
    private companion object {
        const val T0 = 1_700_000_000_000L
        const val DAY = 86_400_000L
        const val HOUR = 3_600_000L
    }

    private class JceKeyBridge : KeyBridge {
        private val keys = linkedMapOf<String, SecretKey>()
        override fun getOrCreate(alias: String): SecretKey = keys.getOrPut(alias) {
            KeyGenerator.getInstance("AES").apply { init(256) }.generateKey()
        }
        override fun delete(alias: String) { keys.remove(alias) }
    }

    @get:Rule
    val compose = createAndroidComposeRule<MainActivity>()

    private fun newModel(): AppModel {
        val context = RuntimeEnvironment.getApplication()
        val prefs = context.getSharedPreferences("today-dashboard-${System.nanoTime()}", Context.MODE_PRIVATE)
        prefs.edit().clear().putBoolean("onboarded", true).putString("theme", "light").commit()
        return AppModel(prefs, PrivateStore(context, JceKeyBridge()))
    }

    private fun render(content: @Composable () -> Unit) {
        val activity = compose.activity
        activity.runOnUiThread {
            val view = ComposeView(activity)
            activity.setContentView(view)
            view.setContent { MargueriteTheme("light") { content() } }
        }
        compose.waitForIdle()
    }

    private fun renderWithoutWaiting(content: @Composable () -> Unit) {
        val activity = compose.activity
        activity.runOnUiThread {
            val view = ComposeView(activity)
            activity.setContentView(view)
            view.setContent { MargueriteTheme("light") { content() } }
        }
    }

    private fun writesWhileAdvancing(millis: Long): Int {
        var writes = 0
        val handle = Snapshot.registerGlobalWriteObserver { writes++ }
        try {
            compose.mainClock.advanceTimeBy(millis)
        } finally {
            handle.dispose()
        }
        return writes
    }

    private fun task(id: String, status: String = Status.TODO, due: Long = 0L, created: Long = 1L) =
        Task(id, "任务 $id", "", status, due, emptyList(), "", created)

    private fun desktopRow(key: String) = DesktopSessionRow(
        key = key, title = null, surface = null, sessionKind = null, messageCount = null,
        updatedAtMs = null, runStatus = null, terminalStatus = null, attemptKnown = null,
        failureCode = null, failureMessage = null, lastTaskId = null, lastTaskStatus = null,
        startedAtMs = null, finishedAtMs = null, projectPath = null,
    )

    private fun inputs(
        tasks: List<Task> = emptyList(),
        memories: List<MemoryItem> = emptyList(),
        usage: UsageBlockState<UsageLedger> = UsageBlockState.NeedsRelogin(UsageReloginReason.NOT_SIGNED_IN),
        desktopPaired: Boolean = false,
        rpcPhase: RpcPhase = RpcPhase.IDLE,
        desktopSessions: DesktopSessionsSnapshot? = null,
        desktopFailure: DesktopReadFailure? = null,
        desktopBusy: Boolean = false,
        calendarGranted: Boolean = false,
        events: List<AgendaEntry> = emptyList(),
        reminders: DashState<List<ReminderEntry>> = DashState.Ready(emptyList()),
        nowMs: Long = T0,
    ) = DashboardInputs(
        nowMs = nowMs,
        dayStartMs = nowMs,
        dayEndMs = nowMs + DAY,
        calendarGranted = calendarGranted,
        events = events,
        reminders = reminders,
        tasks = tasks,
        memories = memories,
        usage = usage,
        desktopPaired = desktopPaired,
        rpcPhase = rpcPhase,
        desktopSessions = desktopSessions,
        desktopFailure = desktopFailure,
        desktopBusy = desktopBusy,
    )

    private fun ledgerWithTotals(used: Long) = UsageLedger(
        items = listOf(UsageLedgerItem("Token 用量", used, null, null, "tokens", null, null)),
        totals = UsageLedgerTotals(used, 1_000_000L, 1_000_000L - used, "tokens"),
        credits = null,
        unit = "tokens",
        periodStart = "2026-12-01",
        periodEnd = "2026-12-31",
        resetsAt = null,
    )

    // ── 计数瓦片：不可得不得渲染成 0 ───────────────────────────────────────

    @Test fun tilesShowReloginAndNotPairedInsteadOfZero() {
        render { DashboardPanel(TodayPanel.TILES, inputs(), DashboardActions()) }

        compose.onNodeWithText("需要重新登录").assertExists()
        compose.onNodeWithText("未配对").assertExists()
        compose.onAllNodesWithText("还没有").assertCountEquals(2)
        compose.onAllNodesWithText("0").assertCountEquals(0)
        compose.onNodeWithText("未完成任务").assertExists()
        compose.onNodeWithText("当期消耗").assertExists()
        compose.onNodeWithText("桌面会话").assertExists()
        compose.onNodeWithText("记忆条数").assertExists()
    }

    @Test fun tilesShowRealNumbersWhenEverySourceIsAvailable() {
        val snapshot = DesktopSessionsSnapshot(
            rows = listOf(desktopRow("a"), desktopRow("b")),
            shapeKnown = true,
            unparsedRows = 0,
            payloadOk = true,
            degraded = false,
            error = "",
            fetchedAtMs = T0,
        )
        render {
            DashboardPanel(
                TodayPanel.TILES,
                inputs(
                    tasks = listOf(task("a"), task("b", Status.DONE), task("c")),
                    memories = listOf(MemoryItem("m1", "记忆", "事实", false, 1L), MemoryItem("m2", "记忆", "事实", false, 2L), MemoryItem("m3", "记忆", "事实", false, 3L)),
                    usage = UsageBlockState.Live(ledgerWithTotals(1234L), T0),
                    desktopPaired = true,
                    rpcPhase = RpcPhase.READY,
                    desktopSessions = snapshot,
                ),
                DashboardActions(),
            )
        }

        compose.onNodeWithText("1234 tokens").assertExists()
        compose.onAllNodesWithText("2").assertCountEquals(2)
        compose.onNodeWithText("3").assertExists()
        compose.onNodeWithText("需要重新登录").assertDoesNotExist()
        compose.onNodeWithText("未配对").assertDoesNotExist()
    }

    @Test fun tilesKeepServerZeroAsARealReading() {
        render {
            DashboardPanel(
                TodayPanel.TILES,
                inputs(usage = UsageBlockState.Live(ledgerWithTotals(0L), T0)),
                DashboardActions(),
            )
        }
        compose.onNodeWithText("0 tokens").assertExists()
    }

    // ── 时间线 / Up next / 完成环 / 已完成 ─────────────────────────────────

    @Test fun timelineSaysNotAuthorizedInsteadOfNothingScheduled() {
        render { DashboardPanel(TodayPanel.TIMELINE, inputs(), DashboardActions()) }
        compose.onNodeWithText("还没授权日历").assertExists()
        compose.onAllNodesWithText("0").assertCountEquals(0)
    }

    @Test fun timelineRendersRealItemsWithTheirSources() {
        render {
            DashboardPanel(
                TodayPanel.TIMELINE,
                inputs(
                    calendarGranted = true,
                    events = listOf(AgendaEntry("周会", T0 + 3 * HOUR, "会议室")),
                    reminders = DashState.Ready(listOf(ReminderEntry("r1", "吃药", T0 + HOUR, true))),
                    tasks = listOf(task("t1", due = T0 + 2 * HOUR)),
                ),
                DashboardActions(),
            )
        }
        compose.onNodeWithText("周会").assertExists()
        compose.onNodeWithText("吃药").assertExists()
        compose.onNodeWithText("任务 t1").assertExists()
        compose.onNodeWithText("日程").assertExists()
        compose.onNodeWithText("提醒").assertExists()
        compose.onNodeWithText("还没授权日历").assertDoesNotExist()
    }

    @Test fun upNextShowsCountdownAndUnknownWhenCalendarIsNotGranted() {
        render {
            DashboardPanel(
                TodayPanel.UP_NEXT,
                inputs(
                    calendarGranted = true,
                    reminders = DashState.Ready(listOf(ReminderEntry("r1", "吃药", T0 + HOUR, true))),
                ),
                DashboardActions(),
            )
        }
        compose.onNodeWithText("吃药").assertExists()
        compose.onNodeWithText("还有 1 小时 0 分").assertExists()

        render { DashboardPanel(TodayPanel.UP_NEXT, inputs(), DashboardActions()) }
        compose.onNodeWithText("未知").assertExists()
        compose.onAllNodesWithText("0").assertCountEquals(0)
    }

    @Test fun completionRingShowsRatioAndRefusesFakeZeroPercent() {
        render {
            DashboardPanel(
                TodayPanel.COMPLETION,
                inputs(tasks = listOf(task("a", Status.DONE), task("b"), task("c"))),
                DashboardActions(),
            )
        }
        compose.onNodeWithText("1/3").assertExists()

        render { DashboardPanel(TodayPanel.COMPLETION, inputs(), DashboardActions()) }
        compose.onNodeWithText("还没有任务：完成环没有分母，不画 0%。").assertExists()
    }

    @Test fun doneBarListsDoneTasks() {
        render {
            DashboardPanel(
                TodayPanel.DONE,
                inputs(tasks = listOf(task("a", Status.DONE), task("b"))),
                DashboardActions(),
            )
        }
        compose.onNodeWithText("任务 a").assertExists()
        compose.onNodeWithText("任务 b").assertDoesNotExist()
    }

    // ── 显隐与密度：渲染出来的面板集合真的变了 ─────────────────────────────

    @Test fun hidingAPanelRemovesItFromTheRenderedDashboard() {
        val model = newModel()
        render {
            TodayDashboard(model, Navigator(), DashboardPrefsState(hidden = emptySet()), {}, {}, {})
        }
        TodayPanel.entries.forEach { panel ->
            compose.onNodeWithTag("dash-panel-${panel.name}").assertExists()
        }

        render {
            TodayDashboard(
                model,
                Navigator(),
                DashboardPrefsState(hidden = setOf(TodayPanel.QUICK, TodayPanel.TIMELINE)),
                {},
                {},
                {},
            )
        }
        compose.onNodeWithTag("dash-panel-QUICK").assertDoesNotExist()
        compose.onNodeWithTag("dash-panel-TIMELINE").assertDoesNotExist()
        compose.onNodeWithTag("dash-panel-TILES").assertExists()
    }

    @Test fun calmDensityDropsTheFullGridPanels() {
        val model = newModel()
        render {
            TodayDashboard(
                model,
                Navigator(),
                DashboardPrefsState(hidden = emptySet(), density = DashboardDensity.CALM),
                {},
                {},
                {},
            )
        }
        compose.onNodeWithTag("dash-panel-TILES").assertExists()
        compose.onNodeWithTag("dash-panel-UP_NEXT").assertExists()
        compose.onNodeWithTag("dash-panel-COMPLETION").assertExists()
        compose.onNodeWithTag("dash-panel-DONE").assertExists()
        compose.onNodeWithTag("dash-panel-TIMELINE").assertDoesNotExist()
        compose.onNodeWithTag("dash-panel-QUICK").assertDoesNotExist()
    }

    // ── 设置入口：改完真的落盘 ─────────────────────────────────────────────

    @Test fun todayPageExposesTheDashboardSettingsEntry() {
        val model = newModel()
        render { HomeScreen(model, Navigator()) }

        compose.onNodeWithContentDescription("自定义仪表盘").performClick()
        compose.waitForIdle()
        compose.onNodeWithText("自定义仪表盘").assertExists()
        compose.onNodeWithText("平静概览").assertExists()
    }

    @Test fun settingsContentPersistsDensityAndVisibility() {
        val model = newModel()
        val state = androidx.compose.runtime.mutableStateOf(DashboardPrefs.load(model.prefs))
        render {
            DashboardSettingsContent(
                state = state.value,
                onChange = { next ->
                    state.value = next
                    DashboardPrefs.save(model.prefs, next)
                },
            )
        }

        compose.onNodeWithText("平静概览").performScrollTo().performClick()
        compose.waitForIdle()
        assertEquals(DashboardDensity.CALM, DashboardPrefs.load(model.prefs).density)

        compose.onNodeWithTag("dash-toggle-${TodayPanel.QUICK.name}").performScrollTo().performClick()
        compose.waitForIdle()
        assertTrue(
            "打开开关后快捷动作面板必须从隐藏集合里移除",
            TodayPanel.QUICK !in DashboardPrefs.load(model.prefs).hidden,
        )
    }

    // ── 动效：减少动效时环直接落终态 ───────────────────────────────────────

    @Test fun dashboardRingStartsNoAnimationWhenReducedMotionIsOn() {
        val ready = inputs(
            calendarGranted = true,
            reminders = DashState.Ready(listOf(ReminderEntry("r1", "吃药", T0 + HOUR, true))),
        )
        compose.mainClock.autoAdvance = false
        renderWithoutWaiting {
            CompositionLocalProvider(LocalReduceMotion provides true) {
                DashboardPanel(TodayPanel.UP_NEXT, ready, DashboardActions())
            }
        }
        assertEquals("减少动效时不得启动环动画（第一段）", 0, writesWhileAdvancing(1_000))
        assertEquals("减少动效时不得启动环动画（第二段）", 0, writesWhileAdvancing(1_000))
    }

    @Test fun dashboardRingStillAnimatesWhenMotionIsAllowed() {
        val ready = inputs(
            calendarGranted = true,
            reminders = DashState.Ready(listOf(ReminderEntry("r1", "吃药", T0 + HOUR, true))),
        )
        compose.mainClock.autoAdvance = false
        renderWithoutWaiting {
            CompositionLocalProvider(LocalReduceMotion provides false) {
                DashboardPanel(TodayPanel.UP_NEXT, ready, DashboardActions())
            }
        }
        assertTrue("动效开启时环必须走动画", writesWhileAdvancing(1_000) > 0)
    }
}
