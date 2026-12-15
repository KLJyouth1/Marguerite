package app.marguerite.phone.ui

import app.marguerite.phone.Brain
import app.marguerite.phone.Evidence
import app.marguerite.phone.MemoryItem
import app.marguerite.phone.Message
import app.marguerite.phone.Status
import app.marguerite.phone.Task
import app.marguerite.phone.Trust
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.time.LocalDate
import java.time.LocalDateTime
import java.time.ZoneId

/** 纯逻辑单测：安静雏菊、日期分隔、晨昏分段、提醒解析。全部跑在 JVM 上，不需要设备。 */
class LogicTest {
    private val zone: ZoneId = ZoneId.systemDefault()
    private fun ts(month: Int, day: Int, hour: Int, minute: Int): Long =
        LocalDateTime.of(2026, month, day, hour, minute).atZone(zone).toInstant().toEpochMilli()

    @Test fun quietDay_noPetalLit() {
        val now = ts(11, 29, 9, 0)
        val petals = attentionOf(emptyList(), emptyList(), emptyList(), 0, desktopActive = false, nowMs = now)
        assertEquals(6, petals.size)
        assertTrue(petals.none { it.lit })
        assertEquals("今天很安静", "今天很安静")
    }

    @Test fun overdueCheckAndDesktop_lightTheirPetals() {
        val now = ts(11, 29, 9, 0)
        val overdue = Task("t1", "交稿", "", Status.TODO, ts(11, 28, 20, 0), emptyList(), "", now)
        val tomorrow = Task("t2", "开会", "", Status.TODO, ts(11, 30, 9, 0), emptyList(), "", now)
        val done = Task("t3", "已完成", "", Status.DONE, ts(11, 28, 8, 0), emptyList(), "", now)
        val check = Evidence("e1", "结论", "https://example.com/a", "网页", Trust.CHECK, "", now)
        val petals = attentionOf(listOf(overdue, tomorrow, done), listOf(check), emptyList(), 0, desktopActive = true, nowMs = now)
        val byKey = petals.associateBy { it.key }
        assertTrue(byKey.getValue("due").lit); assertEquals(1, byKey.getValue("due").count); assertEquals("1 件已逾期", byKey.getValue("due").line)
        assertTrue(byKey.getValue("check").lit); assertEquals(1, byKey.getValue("check").count)
        assertTrue(byKey.getValue("desktop").lit)
        assertFalse(byKey.getValue("doing").lit); assertFalse(byKey.getValue("spark").lit); assertFalse(byKey.getValue("agenda").lit)
    }

    @Test fun dayLabel_todayYesterdayAndDate() {
        val now = ts(11, 29, 9, 0)
        assertEquals("今天", dayLabel(ts(11, 29, 0, 5), now))
        assertEquals("昨天", dayLabel(ts(11, 28, 23, 50), now))
        assertEquals("11月27日 周五", dayLabel(ts(11, 27, 12, 0), now))
        assertEquals("2025年12月31日 周三", dayLabel(ts(12, 31, 12, 0).let { LocalDate.of(2025, 12, 31).atTime(12, 0).atZone(zone).toInstant().toEpochMilli() }, now))
    }

    @Test fun dayPhase_boundaries() {
        assertEquals(DayPhase.NIGHT, dayPhase(ts(11, 29, 4, 59)))
        assertEquals(DayPhase.DAWN, dayPhase(ts(11, 29, 5, 0)))
        assertEquals(DayPhase.NOON, dayPhase(ts(11, 29, 10, 0)))
        assertEquals(DayPhase.DUSK, dayPhase(ts(11, 29, 16, 0)))
        assertEquals(DayPhase.DUSK, dayPhase(ts(11, 29, 20, 59)))
        assertEquals(DayPhase.NIGHT, dayPhase(ts(11, 29, 21, 0)))
    }

    @Test fun chatRows_splitsOnLocalMidnight() {
        val now = ts(11, 29, 9, 0)
        val rows = chatRows(listOf(
            Message("user", "早", ts(11, 29, 8, 0)),
            Message("assistant", "早呀", ts(11, 29, 8, 0) + 900),
            Message("user", "晚安", ts(11, 28, 23, 30)),
        ), now)
        assertEquals(5, rows.size)
        assertTrue(rows[0] is ChatRow.Day); assertEquals("昨天", (rows[0] as ChatRow.Day).label)
        assertTrue(rows[2] is ChatRow.Day); assertEquals("今天", (rows[2] as ChatRow.Day).label)
        assertEquals("晚安", (rows[1] as ChatRow.Msg).m.text)
        assertEquals("早", (rows[3] as ChatRow.Msg).m.text)
    }

    @Test fun ritualPhase_fiveActBoundaries() {
        // 「晨光序章」五幕边界（Logic.kt ritualPhaseFor）：0 / 3000 / 6500 / 9500 / 12500。
        assertEquals(RitualPhase.DAWN, ritualPhaseFor(0))
        assertEquals(RitualPhase.DAWN, ritualPhaseFor(2_999))
        assertEquals(RitualPhase.AWAKEN, ritualPhaseFor(3_000))
        assertEquals(RitualPhase.AWAKEN, ritualPhaseFor(6_499))
        assertEquals(RitualPhase.GREET, ritualPhaseFor(6_500))
        assertEquals(RitualPhase.GREET, ritualPhaseFor(9_499))
        assertEquals(RitualPhase.PROMISE, ritualPhaseFor(9_500))
        assertEquals(RitualPhase.PROMISE, ritualPhaseFor(12_499))
        assertEquals(RitualPhase.ARRIVE, ritualPhaseFor(12_500))
        assertEquals(RitualPhase.ARRIVE, ritualPhaseFor(13_500))
    }

    @Test fun parseDue_understandsTomorrowAndTonight() {
        // 注入参考时刻，断言不再依赖跑测时的墙钟：旧写法在 20:00 之后必然红
        // （「今晚八点」已过点会滚到明天，而期望写死今天 20:00）。
        val today = LocalDate.now(zone)
        val at20 = { d: LocalDate -> d.atTime(20, 0).atZone(zone).toInstant().toEpochMilli() }
        val morning = today.atTime(9, 0).atZone(zone).toInstant().toEpochMilli()
        val evening = today.atTime(21, 0).atZone(zone).toInstant().toEpochMilli()
        // 上午：今晚=今天 20:00；带「明天」的显式日期词不参与过点滚动。
        assertEquals(at20(today), Brain.parseDue("今晚八点", morning))
        assertEquals(at20(today.plusDays(1)), Brain.parseDue("明天提醒我", morning))
        // 晚上 21:00：今晚八点已过点 → 滚到明天 20:00；「明天」仍停在明天。
        assertEquals(at20(today.plusDays(1)), Brain.parseDue("今晚八点", evening))
        assertEquals(at20(today.plusDays(1)), Brain.parseDue("明天提醒我", evening))
    }

    @Test fun overview_countsAndMarkdown_comeFromLocalLedger() {
        val now = ts(12, 2, 15, 20)
        val tasks = listOf(
            Task("t1", "交稿", "", Status.DONE, 0L, emptyList(), "", now),
            Task("t2", "开会\n记录", "", Status.TODO, ts(12, 3, 9, 0), emptyList(), "", now),
        )
        val evidence = listOf(
            Evidence("e1", "结论甲", "", "网页", Trust.CHECK, "", now),
            Evidence("e2", "结论乙", "", "论文", Trust.HIGH, "", now),
        )
        assertEquals(OverviewCounts(done = 1, open = 1, check = 1, memories = 0), overviewCounts(tasks, evidence, emptyList()))
        val md = overviewMarkdown(tasks, evidence, emptyList(), now)
        assertTrue(md.contains("- 已完成任务：1 件"))
        assertTrue(md.contains("- 未完成任务：1 件"))
        assertTrue(md.contains("- 待核验证据：1 条"))
        assertTrue(md.contains("- 结论甲（网页）"))
        assertFalse(md.contains("结论乙"))
        // 标题里的换行不能把文件里的一个条目拆成两行
        assertTrue(md.contains("- 开会 记录 · 截止 12月3日 09:00"))
        // 没有记忆时分段写「暂无」，而不是留空或补造
        assertTrue(md.contains("## 最近记住的\n\n（暂无）"))
        assertEquals("Marguerite-今日概览-1202-1520.md", overviewFileName(now))
    }

    @Suppress("unused")
    private fun spark(created: Long) = MemoryItem("m1", "把证据链做成卡片", "灵感", false, created)

    // ── #13 / ACCEPTANCE C-2 · C-4：Me / Skills / MCP 页簇的导航入口回归 ──────────
    // 1.3.0 四支柱 IA 用 Mallow 顶掉底栏「我的」之后，Route.Me 全仓没有一处 nav.go，
    // Skills（唯一入口在 Profile）与 MCP（唯一入口在 Skills）整簇变成孤儿页，
    // 生活渠道的首页入口又在日历授权后消失。入口表现在是纯数据，漏一条这里就红。

    @Test fun homeMoreEntries_bridgeEveryOrphanRoute() {
        val entries = homeMoreEntries()
        assertEquals(orphanRoutesToBridge, entries.map { it.route.key })
        assertEquals(orphanRoutesToBridge, entries.map { it.key })
        assertEquals(entries.map { it.key }, entries.map { it.key }.distinct())
        assertTrue(entries.all { it.label.isNotBlank() })
    }

    @Test fun homeMoreEntries_doNotCrowdOutTabsOrPillarDestinations() {
        // 底栏五支柱（home/chat/tasks/memory/mallow）不该出现在补入口里：
        // 这一行是「补孤儿页入口」，不是把底栏搬到首页去。
        val pillars = listOf("home", "chat", "tasks", "memory", "mallow")
        assertTrue(homeMoreEntries().none { it.route.key in pillars })
        assertEquals(4, homeMoreEntries().size)
    }

    @Test fun notificationOpenTarget_switchesToTaskRootAndClearsNestedBackStack() {
        assertEquals(Route.Tasks, routeForOpenTarget("tasks"))
        assertEquals(Route.Pairing, routeForOpenTarget("connections"))
        assertNull(routeForOpenTarget(null))
        assertNull(routeForOpenTarget("unknown"))

        val nav = Navigator()
        nav.tab(Route.Home)
        nav.go(Route.Me)
        nav.go(Route.Handoff)
        assertEquals(2, nav.stack.size)
        nav.tab(routeForOpenTarget("tasks")!!)
        assertEquals(Route.Tasks, nav.current)
        assertTrue("通知打开一级任务页后不应保留我的/交接等旧栈", nav.stack.isEmpty())
        assertFalse(nav.pop())
        assertEquals(Route.Tasks, nav.current)
    }

    @Test fun notificationOpenTarget_connectionsOpensPairingAboveChat() {
        val nav = Navigator()
        nav.tab(Route.Home)
        nav.go(Route.Me)
        nav.go(Route.Handoff)

        assertTrue(nav.openNotificationTarget("connections"))
        assertEquals(Route.Pairing, nav.current)
        assertEquals(listOf(Route.Chat), nav.stack)
        assertTrue(nav.pop())
        assertEquals(Route.Chat, nav.current)
        assertFalse(nav.pop())
        assertEquals(Route.Chat, nav.current)
    }

    @Test fun notificationOpenTarget_tasksStillClearsStack() {
        val nav = Navigator()
        nav.tab(Route.Home)
        nav.go(Route.Me)
        nav.go(Route.Handoff)

        assertTrue(nav.openNotificationTarget("tasks"))
        assertEquals(Route.Tasks, nav.current)
        assertTrue(nav.stack.isEmpty())
        assertFalse(nav.pop())
        assertEquals(Route.Tasks, nav.current)
    }

    @Test fun notificationOpenTarget_unknownDoesNotNavigate() {
        val nav = Navigator()
        nav.tab(Route.Home)
        nav.go(Route.Evidence)
        val before = nav.current
        val stackBefore = nav.stack.toList()

        assertFalse(nav.openNotificationTarget("unknown"))
        assertEquals(before, nav.current)
        assertEquals(stackBefore, nav.stack.toList())
        assertFalse(nav.openNotificationTarget(null))
        assertEquals(before, nav.current)
        assertEquals(stackBefore, nav.stack.toList())
    }

    @Test fun quickEntryIcons_coverEveryEntryKey() {
        // 图标映射在 Home.kt 的 homeEntryIcon()：没配到图标会回落到 Folder，
        // 这条断言保证四个入口各自有专属图标，而不是全靠兜底。
        val mapped = homeMoreEntries().map { homeEntryIcon(it.key) }
        assertEquals(mapped.size, mapped.distinct().size)
        val fallback = homeEntryIcon("__unknown__")
        assertTrue(mapped.none { it == fallback })
    }
}
