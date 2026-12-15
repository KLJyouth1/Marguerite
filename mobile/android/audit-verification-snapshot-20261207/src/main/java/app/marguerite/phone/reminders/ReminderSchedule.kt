package app.marguerite.phone.reminders

/** 与 core schedule 对齐的三种触发；秒在进入 Android 层前统一做溢出与正数校验。 */
sealed interface ReminderTrigger {
    data class After(val seconds: Long) : ReminderTrigger
    data class At(val tsMs: Long) : ReminderTrigger
    data class Every(val intervalSeconds: Long) : ReminderTrigger

    val kind: String
        get() = when (this) {
            is After -> "after"
            is At -> "at"
            is Every -> "every"
        }

    fun ruleValue(): Long = when (this) {
        is After -> seconds
        is At -> tsMs
        is Every -> intervalSeconds
    }
}

/** core 的固定间隔下限是 300 秒，不允许把高频提醒伪装成定时器。 */
const val MIN_EVERY_INTERVAL_SECONDS = 300L

sealed class ScheduleCalculation {
    data class Valid(val nextFireMs: Long) : ScheduleCalculation()
    data class Invalid(val reason: String) : ScheduleCalculation()
}

/**
 * 纯时间规则，不读取系统时钟、不依赖 Android，便于固定时间单测。
 *
 * after/at 必须严格位于未来；every 从 now + interval 起算。重复触发后的下一期
 * 用原锚点推进到严格大于 now 的最近时刻，而不是逐期补播所有错过的周期。
 */
object ReminderSchedule {
    fun initialNextFire(trigger: ReminderTrigger, nowMs: Long): ScheduleCalculation {
        return when (trigger) {
            is ReminderTrigger.After -> {
                if (trigger.seconds <= 0) return ScheduleCalculation.Invalid("after 必须大于 0 秒")
                addSeconds(nowMs, trigger.seconds)
            }
            is ReminderTrigger.At -> {
                if (trigger.tsMs <= nowMs) ScheduleCalculation.Invalid("at 必须是未来时刻")
                else ScheduleCalculation.Valid(trigger.tsMs)
            }
            is ReminderTrigger.Every -> {
                if (trigger.intervalSeconds < MIN_EVERY_INTERVAL_SECONDS) {
                    ScheduleCalculation.Invalid("every 间隔不得低于 $MIN_EVERY_INTERVAL_SECONDS 秒")
                } else addSeconds(nowMs, trigger.intervalSeconds)
            }
        }
    }

    /**
     * 重复提醒触发 / 开机重排时计算下一锚点。
     * 若当前锚点仍在未来则原样保留；若已过期，推进到第一个 > now 的锚点。
     */
    fun nextEveryAnchor(anchorMs: Long, intervalSeconds: Long, nowMs: Long): ScheduleCalculation {
        if (intervalSeconds < MIN_EVERY_INTERVAL_SECONDS) {
            return ScheduleCalculation.Invalid("every 间隔不得低于 $MIN_EVERY_INTERVAL_SECONDS 秒")
        }
        if (anchorMs > nowMs) return ScheduleCalculation.Valid(anchorMs)
        val intervalMs = try {
            Math.multiplyExact(intervalSeconds, 1000L)
        } catch (_: ArithmeticException) {
            return ScheduleCalculation.Invalid("间隔超出可表示范围")
        }
        val elapsed = nowMs - anchorMs
        val periods = elapsed / intervalMs
        return try {
            ScheduleCalculation.Valid(Math.addExact(anchorMs, Math.multiplyExact(periods + 1, intervalMs)))
        } catch (_: ArithmeticException) {
            ScheduleCalculation.Invalid("下一次提醒超出可表示范围")
        }
    }

    private fun addSeconds(nowMs: Long, seconds: Long): ScheduleCalculation {
        if (seconds > Long.MAX_VALUE / 1000L) return ScheduleCalculation.Invalid("秒数过大，无法换算")
        return try {
            ScheduleCalculation.Valid(Math.addExact(nowMs, Math.multiplyExact(seconds, 1000L)))
        } catch (_: ArithmeticException) {
            ScheduleCalculation.Invalid("提醒时刻超出可表示范围")
        }
    }
}
