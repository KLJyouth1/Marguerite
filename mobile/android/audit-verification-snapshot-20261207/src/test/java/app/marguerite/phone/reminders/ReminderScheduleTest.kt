package app.marguerite.phone.reminders

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class ReminderScheduleTest {
    private val now = 1_700_000_000_000L

    @Test fun afterAndAt_requireFutureAndComputeExactFireTime() {
        assertEquals(ScheduleCalculation.Valid(now + 90_000), ReminderSchedule.initialNextFire(ReminderTrigger.After(90), now))
        assertEquals(ScheduleCalculation.Valid(now + 1), ReminderSchedule.initialNextFire(ReminderTrigger.At(now + 1), now))
        assertTrue(ReminderSchedule.initialNextFire(ReminderTrigger.After(0), now) is ScheduleCalculation.Invalid)
        assertTrue(ReminderSchedule.initialNextFire(ReminderTrigger.After(-1), now) is ScheduleCalculation.Invalid)
        assertTrue(ReminderSchedule.initialNextFire(ReminderTrigger.At(now), now) is ScheduleCalculation.Invalid)
        assertTrue(ReminderSchedule.initialNextFire(ReminderTrigger.At(now - 1), now) is ScheduleCalculation.Invalid)
    }

    @Test fun every_matchesCoreMinimumAndStartsAfterOneInterval() {
        assertEquals(
            ScheduleCalculation.Valid(now + 300_000),
            ReminderSchedule.initialNextFire(ReminderTrigger.Every(300), now),
        )
        val tooFrequent = ReminderSchedule.initialNextFire(ReminderTrigger.Every(299), now)
        assertTrue(tooFrequent is ScheduleCalculation.Invalid)
        assertTrue((tooFrequent as ScheduleCalculation.Invalid).reason.contains("300"))
    }

    @Test fun every_afterDowntime_advancesToFirstStrictlyFutureAnchorWithoutBacklog() {
        val anchor = now + 60_000
        // 停机跨越 3 个周期：只得到 > 当前时刻的下一个锚点，不返回 3 条积压。
        val result = ReminderSchedule.nextEveryAnchor(anchor, 300, anchor + 900_000)
        assertEquals(ScheduleCalculation.Valid(anchor + 1_200_000), result)
    }

    @Test fun every_keepsFutureAnchorAndHandlesExactBoundary() {
        val anchor = now + 300_000
        assertEquals(ScheduleCalculation.Valid(anchor), ReminderSchedule.nextEveryAnchor(anchor, 300, now))
        // now == anchor 表示这一期已到期，下一期必须严格晚于 now。
        assertEquals(ScheduleCalculation.Valid(anchor + 300_000), ReminderSchedule.nextEveryAnchor(anchor, 300, anchor))
    }

    @Test fun arithmeticOverflow_isRejectedRatherThanWrapped() {
        val result = ReminderSchedule.initialNextFire(ReminderTrigger.At(Long.MAX_VALUE), now)
        assertTrue(result is ScheduleCalculation.Valid)
        val overflow = ReminderSchedule.initialNextFire(ReminderTrigger.After(Long.MAX_VALUE), now)
        assertTrue(overflow is ScheduleCalculation.Invalid)
    }
}
