package app.marguerite.phone.ui

import app.marguerite.phone.DesktopReadFailure
import app.marguerite.phone.DesktopSessionRow
import app.marguerite.phone.DesktopSessionsSnapshot
import app.marguerite.phone.MemoryItem
import app.marguerite.phone.RpcPhase
import app.marguerite.phone.Status
import app.marguerite.phone.Task
import app.marguerite.phone.UsageFailure
import app.marguerite.phone.UsageFailureKind
import app.marguerite.phone.UsageLedger
import app.marguerite.phone.UsageLedgerItem
import app.marguerite.phone.UsageLedgerTotals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * Today 仪表盘（S1）的领域层：每个面板在「有数据 / 无数据 / 不可得」三种输入下的状态与文案。
 *
 * 诚实性铁律在这里钉死：**不可得是独立状态，不得渲染成 0，也不得塌缩成「还没有」**。
 * 把任一不可得分支改成 0，本文件的用例必须红（变异验证见交付记录）。
 */
class TodayDashboardStateTest {
    private companion object {
        /** 独立成值的 0（"0"、"共 0 项"），不误伤 "10:00"、"401" 这类含 0 的合法文本。 */
        val STANDALONE_ZERO = Regex("(^|[^0-9])0([^0-9]|$)")
        const val NOW = 1_700_000_000_000L
        const val DAY = 86_400_000L
    }

    private fun task(id: String, status: String = Status.TODO, due: Long = 0L, created: Long = 1L) =
        Task(id, "任务 $id", "", status, due, emptyList(), "", created)

    private fun memory(id: String) = MemoryItem(id, "记忆 $id", "事实", false, 1L)

    private fun ledgerItem(label: String, used: Long?) =
        UsageLedgerItem(label, used, null, null, "tokens", null, null)

    private fun ledger(
        items: List<UsageLedgerItem>,
        totals: UsageLedgerTotals?,
        periodStart: String? = null,
        periodEnd: String? = null,
    ) = UsageLedger(items, totals, null, "tokens", periodStart, periodEnd, null)

    private fun desktopRow(key: String) = DesktopSessionRow(
        key = key, title = null, surface = null, sessionKind = null, messageCount = null,
        updatedAtMs = null, runStatus = null, terminalStatus = null, attemptKnown = null,
        failureCode = null, failureMessage = null, lastTaskId = null, lastTaskStatus = null,
        startedAtMs = null, finishedAtMs = null, projectPath = null,
    )

    private fun snapshot(
        rows: List<DesktopSessionRow>,
        shapeKnown: Boolean = true,
        payloadOk: Boolean? = true,
        degraded: Boolean? = false,
        error: String = "",
    ) = DesktopSessionsSnapshot(rows, shapeKnown, 0, payloadOk, degraded, error, NOW)

    private fun assertNotZero(text: String, where: String) {
        assertFalse("$where：不可得/空态不得渲染成 0：$text", text.trim() == "0")
        assertFalse("$where：不可得/空态的数值位不得是 0：$text", STANDALONE_ZERO.containsMatchIn(text))
    }

    private fun assertUnavailable(state: DashState<*>, reason: String, where: String) {
        assertTrue("$where：必须是不可得状态，实际=$state", state is DashState.Unavailable)
        assertEquals("$where：原因文案", reason, (state as DashState.Unavailable).reason)
    }

    // ── 任务 / 记忆瓦片 ────────────────────────────────────────────────────

    @Test fun tasksTile_reportsRealOpenCountAndEmptyIsNotZero() {
        val ready = tasksTile(listOf(task("a"), task("b", Status.DONE), task("c", Status.DOING)))
        assertTrue(ready is DashState.Ready)
        assertEquals("2", tileText(ready))

        val empty = tasksTile(emptyList())
        assertTrue("没有任务必须是空态而不是 0", empty is DashState.Empty)
        assertEquals("还没有", tileText(empty))
        assertNotZero(tileText(empty), "任务瓦片空态")
        assertTrue(tileNote(empty).contains("还没有任务"))
    }

    @Test fun memoriesTile_reportsRealCountAndEmptyIsNotZero() {
        assertEquals("2", tileText(memoriesTile(listOf(memory("a"), memory("b")))))
        val empty = memoriesTile(emptyList())
        assertTrue(empty is DashState.Empty)
        assertNotZero(tileText(empty), "记忆瓦片空态")
    }

    // ── 消耗瓦片（官网当期账面）────────────────────────────────────────────

    @Test fun usageTile_notSignedInSaysReloginAndNeverZero() {
        val state = usageTile(UsageBlockState.NeedsRelogin(UsageReloginReason.NOT_SIGNED_IN))
        assertUnavailable(state, USAGE_RELOGIN_TITLE, "未登录")
        assertEquals("需要重新登录", tileText(state))
        assertNotZero(tileText(state), "未登录消耗")
    }

    @Test fun usageTile_unauthorizedAndForbiddenAlsoSayRelogin() {
        listOf(UsageReloginReason.UNAUTHORIZED, UsageReloginReason.FORBIDDEN).forEach { reason ->
            val state = usageTile(UsageBlockState.NeedsRelogin(reason))
            assertUnavailable(state, USAGE_RELOGIN_TITLE, "登录失效($reason)")
            assertNotZero(tileText(state), "登录失效消耗($reason)")
        }
    }

    @Test fun usageTile_failureIsUnavailableNotZero() {
        val state = usageTile(UsageBlockState.Failed(UsageFailure(UsageFailureKind.CONNECT_REFUSED)))
        assertUnavailable(state, "读取失败", "读取失败")
        assertNotZero(tileText(state), "读取失败消耗")
    }

    @Test fun usageTile_emptyLedgerIsEmptyNotZero() {
        val state = usageTile(UsageBlockState.Live(ledger(emptyList(), null), NOW))
        assertTrue("接口回了空账本才是空态", state is DashState.Empty)
        assertEquals("还没有", tileText(state))
        assertNotZero(tileText(state), "空账本")
        assertTrue(tileNote(state).contains(USAGE_NO_RECORDS))
    }

    @Test fun usageTile_missingTotalsAndMissingFieldStayUnavailable() {
        val noTotals = usageTile(UsageBlockState.Live(ledger(listOf(ledgerItem("Token", 5L)), null), NOW))
        assertUnavailable(noTotals, USAGE_MISSING_TOTALS, "缺 totals")
        assertNotZero(tileText(noTotals), "缺 totals")

        val noUsed = usageTile(
            UsageBlockState.Live(
                ledger(listOf(ledgerItem("Token", 5L)), UsageLedgerTotals(null, null, null, "tokens")),
                NOW,
            ),
        )
        assertUnavailable(noUsed, USAGE_MISSING_FIELD, "缺 totals.used")
        assertNotZero(tileText(noUsed), "缺 totals.used")
    }

    @Test fun usageTile_keepsServerZeroAndReportsPeriod() {
        val state = usageTile(
            UsageBlockState.Live(
                ledger(
                    listOf(ledgerItem("Token", 0L)),
                    UsageLedgerTotals(0L, 100L, 100L, "tokens"),
                    "2026-12-01",
                    "2026-12-31",
                ),
                NOW,
            ),
        )
        assertTrue(state is DashState.Ready)
        assertEquals("服务端真给的 0 必须原样保留", "0 tokens", tileText(state))
        assertTrue(tileNote(state).contains("2026-12-01"))
    }

    @Test fun usageTile_cachedReadIsLabelledNotSilentlyLive() {
        val state = usageTile(
            UsageBlockState.Cached(
                ledger(listOf(ledgerItem("Token", 12L)), UsageLedgerTotals(12L, 100L, 88L, "tokens")),
                NOW,
                UsageFailure(UsageFailureKind.NETWORK),
            ),
        )
        assertTrue(state is DashState.Ready)
        assertEquals("12 tokens", tileText(state))
        assertTrue(tileNote(state).contains("来自缓存"))
    }

    // ── 桌面会话瓦片（只读回读分区）────────────────────────────────────────

    @Test fun desktopSessionsTile_notPairedSaysNotPaired() {
        val state = desktopSessionsTile(false, RpcPhase.IDLE, null, null, false)
        assertUnavailable(state, "未配对", "未配对")
        assertEquals("未配对", tileText(state))
        assertNotZero(tileText(state), "未配对桌面会话")
    }

    @Test fun desktopSessionsTile_channelNotReadyOrUnreadIsUnavailable() {
        val blocked = desktopSessionsTile(true, RpcPhase.UNREACHABLE, snapshot(listOf(desktopRow("k"))), null, false)
        assertUnavailable(blocked, "通道未就绪", "通道未就绪")
        assertNotZero(tileText(blocked), "通道未就绪")

        val unread = desktopSessionsTile(true, RpcPhase.READY, null, null, false)
        assertUnavailable(unread, "尚未读取", "尚未读取")
        assertNotZero(tileText(unread), "尚未读取")

        val failed = desktopSessionsTile(true, RpcPhase.READY, null, DesktopReadFailure("UNREACHABLE", "", NOW), false)
        assertUnavailable(failed, "读取失败", "读取失败")
        assertNotZero(tileText(failed), "读取失败")

        val busy = desktopSessionsTile(true, RpcPhase.READY, null, null, true)
        assertTrue("读取中必须是加载态", busy is DashState.Loading)
        assertNotZero(tileText(busy), "读取中")
    }

    @Test fun desktopSessionsTile_unknownShapeIsNotEmptyDesktop() {
        val state = desktopSessionsTile(true, RpcPhase.READY, snapshot(emptyList(), shapeKnown = false), null, false)
        assertUnavailable(state, "回包形状未知", "形状未知")
        assertNotZero(tileText(state), "形状未知")
    }

    @Test fun desktopSessionsTile_realEmptyAndRealCountStayHonest() {
        val empty = desktopSessionsTile(true, RpcPhase.READY, snapshot(emptyList()), null, false)
        assertTrue("桌面真的回了空数组才是空态", empty is DashState.Empty)
        assertNotZero(tileText(empty), "桌面真的没有会话")

        val degraded = desktopSessionsTile(
            true,
            RpcPhase.READY,
            snapshot(emptyList(), payloadOk = false, error = "DB 读失败"),
            null,
            false,
        )
        assertUnavailable(degraded, "桌面会话库读取失败", "降级回执")

        val rows = desktopSessionsTile(true, RpcPhase.READY, snapshot(listOf(desktopRow("a"), desktopRow("b"))), null, false)
        assertTrue(rows is DashState.Ready)
        assertEquals("2", tileText(rows))
    }

    // ── 任务完成环 / 已完成条 ──────────────────────────────────────────────

    @Test fun completionRing_withoutTasksIsEmptyNotZeroPercent() {
        val state = completionState(emptyList())
        assertTrue("没有任务就没有分母", state is DashState.Empty)
        assertTrue((state as DashState.Empty).reason.contains("不画 0%"))
    }

    @Test fun completionRing_reportsRealRatio() {
        val state = completionState(listOf(task("a", Status.DONE), task("b"), task("c")))
        assertTrue(state is DashState.Ready)
        val value = (state as DashState.Ready).value
        assertEquals(1, value.done)
        assertEquals(3, value.total)
        assertEquals(1f / 3f, value.fraction, 0.0001f)

        val noneDone = completionState(listOf(task("a")))
        assertTrue("真的 0 件完成是有信息量的断言", noneDone is DashState.Ready)
        assertEquals(0f, (noneDone as DashState.Ready).value.fraction, 0.0001f)
    }

    @Test fun doneBar_listsDoneTasksAndNeverClaimsToday() {
        assertTrue(doneBarState(emptyList()) is DashState.Empty)
        assertTrue(doneBarState(listOf(task("a"))) is DashState.Empty)

        val state = doneBarState(listOf(task("a", Status.DONE, created = 1L), task("b", Status.DONE, created = 9L), task("c")))
        assertTrue(state is DashState.Ready)
        assertEquals(listOf("任务 b", "任务 a"), (state as DashState.Ready).value.map { it.title })
        assertTrue(state.note.contains("不记录完成时间"))
        assertTrue("不得声称是今天完成的", state.note.contains("不写「今天完成」"))
    }

    // ── 时间线 ─────────────────────────────────────────────────────────────

    @Test fun timeline_mergesCalendarRemindersAndTasksInTimeOrder() {
        val dayStart = NOW
        val state = timelineState(
            dayStartMs = dayStart,
            dayEndMs = dayStart + DAY,
            calendarGranted = true,
            events = listOf(AgendaEntry("周会", dayStart + 3 * 3_600_000L, "会议室")),
            reminders = DashState.Ready(listOf(ReminderEntry("r1", "吃药", dayStart + 3_600_000L, true))),
            tasks = listOf(task("t1", due = dayStart + 2 * 3_600_000L)),
        )
        assertTrue(state is DashState.Ready)
        val items = (state as DashState.Ready).value
        assertEquals(listOf("吃药", "任务 t1", "周会"), items.map { it.title })
        assertEquals(listOf(AgendaSource.REMINDER, AgendaSource.TASK, AgendaSource.CALENDAR), items.map { it.source })
    }

    @Test fun timeline_withoutCalendarPermissionIsUnavailableNotEmpty() {
        val state = timelineState(NOW, NOW + DAY, calendarGranted = false, emptyList(), DashState.Ready(emptyList()), emptyList())
        assertUnavailable(state, "还没授权日历", "日历未授权")
        assertNotZero((state as DashState.Unavailable).reason, "日历未授权")
    }

    @Test fun timeline_withPermissionAndNothingTodayIsEmpty() {
        val state = timelineState(NOW, NOW + DAY, calendarGranted = true, emptyList(), DashState.Ready(emptyList()), emptyList())
        assertTrue(state is DashState.Empty)
        assertTrue((state as DashState.Empty).reason.contains("今天还没有安排"))
    }

    @Test fun timeline_unreadableRemindersAreUnavailable() {
        val broken = DashState.Unavailable("提醒台账无法解析", "原文已备份", DashUnavailableKind.FAILED)
        val state = timelineState(NOW, NOW + DAY, calendarGranted = true, emptyList(), broken, emptyList())
        assertUnavailable(state, "提醒台账无法解析", "提醒不可读")
    }

    @Test fun timeline_partialSourcesAreDisclosedInTheNote() {
        val state = timelineState(
            NOW,
            NOW + DAY,
            calendarGranted = false,
            emptyList(),
            DashState.Ready(emptyList()),
            listOf(task("t1", due = NOW + 3_600_000L)),
        )
        assertTrue(state is DashState.Ready)
        assertTrue((state as DashState.Ready).note.contains("日历未授权"))
    }

    // ── Up next ────────────────────────────────────────────────────────────

    @Test fun upNext_picksTheEarliestFutureItemAndComputesFraction() {
        val state = upNextState(
            nowMs = NOW,
            calendarGranted = true,
            events = listOf(AgendaEntry("周会", NOW + 6 * 3_600_000L)),
            reminders = DashState.Ready(listOf(ReminderEntry("r1", "吃药", NOW + 3_600_000L, true))),
            tasks = listOf(task("t1", due = NOW + 12 * 3_600_000L)),
        )
        assertTrue(state is DashState.Ready)
        val value = (state as DashState.Ready).value
        assertEquals("吃药", value.title)
        assertEquals(AgendaSource.REMINDER, value.source)
        assertEquals(3_600_000L, value.msUntil)
        assertTrue("越近环越满", value.fraction > 0.8f)
    }

    @Test fun upNext_withoutCalendarPermissionIsUnknownNotNothingScheduled() {
        val state = upNextState(NOW, calendarGranted = false, emptyList(), DashState.Ready(emptyList()), emptyList())
        assertUnavailable(state, "未知", "日历未授权的 Up next")
    }

    @Test fun upNext_withAllSourcesAndNothingFutureIsEmpty() {
        val state = upNextState(NOW, calendarGranted = true, emptyList(), DashState.Ready(emptyList()), emptyList())
        assertTrue(state is DashState.Empty)
        assertTrue((state as DashState.Empty).reason.contains("接下来没有安排"))
    }

    @Test fun upNext_ignoresPastAndDisabledItems() {
        val state = upNextState(
            nowMs = NOW,
            calendarGranted = true,
            events = listOf(AgendaEntry("已过", NOW - 3_600_000L)),
            reminders = DashState.Ready(listOf(ReminderEntry("r1", "已停用", NOW + 3_600_000L, false))),
            tasks = listOf(task("done", Status.DONE, due = NOW + 3_600_000L)),
        )
        assertTrue("过期 / 停用 / 已完成的事项都不算下一件", state is DashState.Empty)
    }

    // ── 文案：不可得永不渲染成 0 ───────────────────────────────────────────

    @Test fun unavailableNeverRendersAsZero() {
        val unavailable = listOf(
            usageTile(UsageBlockState.NeedsRelogin(UsageReloginReason.NOT_SIGNED_IN)),
            usageTile(UsageBlockState.Failed(UsageFailure(UsageFailureKind.TIMEOUT))),
            desktopSessionsTile(false, RpcPhase.IDLE, null, null, false),
            desktopSessionsTile(true, RpcPhase.UNREACHABLE, null, null, false),
            desktopSessionsTile(true, RpcPhase.READY, null, null, false),
            desktopSessionsTile(true, RpcPhase.READY, snapshot(emptyList(), shapeKnown = false), null, false),
        )
        unavailable.forEach { state ->
            assertTrue("夹具必须是不可得状态：$state", state is DashState.Unavailable)
            assertNotZero(tileText(state), "不可得瓦片")
            assertNotEquals("不可得不得退化成空态文案", "还没有", tileText(state))
        }
    }

    @Test fun everyUnavailableKindHasADistinctHonestReason() {
        val reasons = listOf(
            usageTile(UsageBlockState.NeedsRelogin(UsageReloginReason.NOT_SIGNED_IN)),
            desktopSessionsTile(false, RpcPhase.IDLE, null, null, false),
            timelineState(NOW, NOW + DAY, false, emptyList(), DashState.Ready(emptyList()), emptyList()),
            upNextState(NOW, false, emptyList(), DashState.Ready(emptyList()), emptyList()),
        ).map { (it as DashState.Unavailable).reason }
        assertEquals("四种不可得的原因必须互不相同", reasons.size, reasons.distinct().size)
        assertTrue(reasons.contains(USAGE_RELOGIN_TITLE))
        assertTrue(reasons.contains("未配对"))
        assertTrue(reasons.contains("还没授权日历"))
        assertTrue(reasons.contains("未知"))
    }

    @Test fun countdownText_isHonestAboutUnits() {
        assertEquals("不到 1 分钟", countdownText(30_000L))
        assertEquals("还有 5 分钟", countdownText(5 * 60_000L))
        assertEquals("还有 2 小时 5 分", countdownText((2 * 60 + 5) * 60_000L))
        assertEquals("不到 1 分钟", countdownText(-5_000L))
    }

    // ── 布局：显隐与密度 ───────────────────────────────────────────────────

    @Test fun defaultPrefsHideOnlyTheDuplicateQuickPanel() {
        val state = DashboardPrefsState()
        assertEquals(setOf(TodayPanel.QUICK), state.hidden)
        assertEquals(DashboardDensity.FULL, state.density)
        assertFalse(TodayPanel.QUICK in visiblePanels(state))
    }

    @Test fun everyVisiblePanelAppearsExactlyOnceInFullDensity() {
        val state = DashboardPrefsState(hidden = emptySet(), density = DashboardDensity.FULL)
        val rows = dashboardRows(state)
        val rendered = rows.flatMap { row ->
            when (row) {
                is DashRow.Wide -> listOf(row.panel)
                is DashRow.Two -> listOf(row.first, row.second)
            }
        }
        assertEquals("每个可见面板必须正好渲染一次", TodayPanel.entries.size, rendered.size)
        assertEquals(TodayPanel.entries.toSet(), rendered.toSet())
    }

    @Test fun fullDensityPacksNarrowPanelsTwoPerRow() {
        val rows = dashboardRows(TodayPanel.entries.toList(), DashboardDensity.FULL)
        assertEquals(
            listOf(
                DashRow.Wide(TodayPanel.TIMELINE),
                DashRow.Wide(TodayPanel.TILES),
                DashRow.Two(TodayPanel.UP_NEXT, TodayPanel.COMPLETION),
                DashRow.Wide(TodayPanel.DONE),
                DashRow.Wide(TodayPanel.QUICK),
            ),
            rows,
        )
    }

    @Test fun hidingAPanelReflowsTheRows() {
        val all = dashboardRows(DashboardPrefsState(hidden = emptySet()))
        val withoutCompletion = dashboardRows(DashboardPrefsState(hidden = setOf(TodayPanel.COMPLETION)))
        val withoutBothNarrow = dashboardRows(
            DashboardPrefsState(hidden = setOf(TodayPanel.COMPLETION, TodayPanel.DONE)),
        )
        val withoutTiles = dashboardRows(DashboardPrefsState(hidden = setOf(TodayPanel.TILES)))

        assertNotEquals("隐藏面板必须改变布局", all, withoutCompletion)
        assertNotEquals("隐藏面板必须改变布局", all, withoutTiles)
        assertTrue(
            "隐藏完成环后，Up next 必须改与「已完成」并排",
            withoutCompletion.contains(DashRow.Two(TodayPanel.UP_NEXT, TodayPanel.DONE)),
        )
        assertFalse(
            "被隐藏的面板不得出现在任何一行里",
            withoutCompletion.any { row ->
                when (row) {
                    is DashRow.Wide -> row.panel == TodayPanel.COMPLETION
                    is DashRow.Two -> row.first == TodayPanel.COMPLETION || row.second == TodayPanel.COMPLETION
                }
            },
        )
        assertTrue(
            "只剩一个窄面板时它必须独占一行",
            withoutBothNarrow.contains(DashRow.Wide(TodayPanel.UP_NEXT)),
        )
        assertTrue("只剩一个窄面板时不得再出现并排行", withoutBothNarrow.none { it is DashRow.Two })
        assertFalse(
            "被隐藏的面板不得出现在任何一行里",
            withoutTiles.any { row ->
                when (row) {
                    is DashRow.Wide -> row.panel == TodayPanel.TILES
                    is DashRow.Two -> row.first == TodayPanel.TILES || row.second == TodayPanel.TILES
                }
            },
        )
    }

    @Test fun calmDensityKeepsOnlyLargeCardsAndNeverPairs() {
        val rows = dashboardRows(DashboardPrefsState(hidden = emptySet(), density = DashboardDensity.CALM))
        assertTrue("平静概览不得并排", rows.none { it is DashRow.Two })
        val panels = rows.map { (it as DashRow.Wide).panel }
        assertEquals(
            listOf(TodayPanel.TILES, TodayPanel.UP_NEXT, TodayPanel.COMPLETION, TodayPanel.DONE),
            panels,
        )
        assertFalse("平静概览不保留完整网格的时间线", panels.contains(TodayPanel.TIMELINE))
    }

    @Test fun densitySwitchChangesThePanelSet() {
        val full = panelsFor(DashboardPrefsState(hidden = emptySet(), density = DashboardDensity.FULL))
        val calm = panelsFor(DashboardPrefsState(hidden = emptySet(), density = DashboardDensity.CALM))
        assertEquals(TodayPanel.entries.toList(), full)
        assertTrue(calm.size < full.size)
        assertTrue(calm.all { it.calm })
    }

    @Test fun toggleAndDensityChangesArePure() {
        val state = DashboardPrefsState(hidden = setOf(TodayPanel.QUICK))
        val shown = DashboardPrefs.toggle(state, TodayPanel.QUICK)
        val hiddenAgain = DashboardPrefs.toggle(shown, TodayPanel.QUICK)
        assertEquals(setOf(TodayPanel.QUICK), state.hidden)
        assertFalse(TodayPanel.QUICK in shown.hidden)
        assertEquals(state.hidden, hiddenAgain.hidden)

        val calm = DashboardPrefs.withDensity(state, DashboardDensity.CALM)
        assertEquals(DashboardDensity.FULL, state.density)
        assertEquals(DashboardDensity.CALM, calm.density)
    }
}
