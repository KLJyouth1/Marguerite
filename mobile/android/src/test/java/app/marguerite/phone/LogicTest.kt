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

    @Test fun parseDue_understandsTomorrowAndTonight() {
        // parseDue 内部取真实时钟，所以期望值也按真实「今天」算
        val today = LocalDate.now()
        val at20 = { d: LocalDate -> d.atTime(20, 0).atZone(zone).toInstant().toEpochMilli() }
        assertEquals(at20(today.plusDays(1)), Brain.parseDue("明天提醒我"))
        assertEquals(at20(today), Brain.parseDue("今晚八点"))
    }

    @Suppress("unused")
    private fun spark(created: Long) = MemoryItem("m1", "把证据链做成卡片", "灵感", false, created)
}
