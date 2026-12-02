package app.marguerite.phone

import android.content.SharedPreferences
import org.json.JSONArray
import org.json.JSONObject
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneId

// ─────────────────────────────────────────────────────────────────────────────
// MallowGrowth — 手机端 Mallow 养成（U57「养成感」）。
//
// 与 webui `useMallowGrowth.ts` **同语义同阈值**：存储键同名
// `marguerite.mallow.growth.v1`（但载体不同：手机 SharedPreferences / 桌面
// localStorage，是两台设备各自的本地存档，不跨端同步——诚实边界）。
// 亲密度来源、阶段阈值、里程碑装扮解锁全部照桌面常量，不散落魔法数字。
// 只由真实事件驱动：摸头 +2、完成任务 +5、每日首访 +3；连续天数按本地日期推。
// 读档损坏/字段非法逐项回落默认值，绝不抛错（与桌面 loadMallowGrowth 同纪律）。
// ─────────────────────────────────────────────────────────────────────────────

object MallowGrowth {
    const val KEY = "marguerite.mallow.growth.v1"
    /** 陪伴起点（角色页「从 X 起陪伴」）：首次 recordVisit 时落一次，不再改。 */
    const val COMPANION_SINCE_KEY = "mallow.companionSince"

    // 亲密度来源。
    const val AFFECTION_PAT = 2
    const val AFFECTION_TASK_DONE = 5
    const val AFFECTION_DAILY_VISIT = 3

    // 阶段阈值：种子 → 发芽 → 开花。
    const val SPROUT_AFFECTION = 30
    const val SPROUT_STREAK_DAYS = 3
    const val BLOOM_AFFECTION = 100
    const val BLOOM_STREAK_DAYS = 7

    // 里程碑装扮（陪伴奖励，不是内购）。
    const val MILESTONE_PATS_DAISY_CROWN = 10
    const val MILESTONE_STREAK_STAR_PIN = 3
    const val MILESTONE_TASKS_GOLDEN_RIBBON = 20

    val OUTFITS = listOf("daisy-crown", "star-pin", "golden-ribbon", "cloud-cape")

    data class State(
        val affection: Int = 0,
        val pats: Int = 0,
        val tasksDone: Int = 0,
        val streakDays: Int = 0,
        val lastActiveDay: String = "",
        val unlockedOutfits: List<String> = emptyList(),
    )

    fun stageFor(s: State): String = when {
        s.affection >= BLOOM_AFFECTION && s.streakDays >= BLOOM_STREAK_DAYS -> "bloom"
        s.affection >= SPROUT_AFFECTION || s.streakDays >= SPROUT_STREAK_DAYS -> "sprout"
        else -> "seed"
    }

    fun stageLabel(stage: String): String = when (stage) {
        "sprout" -> "发芽"
        "bloom" -> "开花"
        else -> "种子"
    }

    /** 到下一阶段进度 0–1（seed 取两条较大者；sprout 取平均；bloom 为 1）。 */
    fun progressFor(s: State): Float {
        val stage = stageFor(s)
        if (stage == "bloom") return 1f
        if (stage == "seed") {
            return maxOf(
                s.affection.toFloat() / SPROUT_AFFECTION,
                s.streakDays.toFloat() / SPROUT_STREAK_DAYS,
            ).coerceIn(0f, 1f)
        }
        return ((s.affection.toFloat() / BLOOM_AFFECTION +
            s.streakDays.toFloat() / BLOOM_STREAK_DAYS) / 2f).coerceIn(0f, 1f)
    }

    /** 按真实计数推导应解锁装扮（只增不减；固定顺序输出）。 */
    fun deriveUnlockedOutfits(s: State): List<String> {
        val seen = LinkedHashSet(s.unlockedOutfits.filter { it in OUTFITS })
        if (s.pats >= MILESTONE_PATS_DAISY_CROWN) seen.add("daisy-crown")
        if (s.streakDays >= MILESTONE_STREAK_STAR_PIN) seen.add("star-pin")
        if (s.tasksDone >= MILESTONE_TASKS_GOLDEN_RIBBON) seen.add("golden-ribbon")
        if (stageFor(s) == "bloom") seen.add("cloud-cape")
        return OUTFITS.filter { it in seen }
    }

    /** 当前应穿戴的最新一件装扮（无解锁则 null）。 */
    fun latestOutfit(s: State): String? = deriveUnlockedOutfits(s).lastOrNull()

    private fun today(): String =
        Instant.ofEpochMilli(System.currentTimeMillis()).atZone(ZoneId.systemDefault()).toLocalDate().toString()

    private fun nonNeg(v: Int?): Int = if (v != null && v >= 0) v else 0

    fun load(prefs: SharedPreferences): State {
        val raw = prefs.getString(KEY, null) ?: return State()
        return try {
            val o = JSONObject(raw)
            val outfits = mutableListOf<String>()
            val arr = o.optJSONArray("unlockedOutfits") ?: JSONArray()
            for (i in 0 until arr.length()) {
                val v = arr.optString(i)
                if (v in OUTFITS && v !in outfits) outfits.add(v)
            }
            State(
                affection = nonNeg(o.optInt("affection", -1).takeIf { it >= 0 }),
                pats = nonNeg(o.optInt("pats", -1).takeIf { it >= 0 }),
                tasksDone = nonNeg(o.optInt("tasksDone", -1).takeIf { it >= 0 }),
                streakDays = nonNeg(o.optInt("streakDays", -1).takeIf { it >= 0 }),
                lastActiveDay = o.optString("lastActiveDay", ""),
                unlockedOutfits = outfits,
            )
        } catch (_: Exception) {
            State()
        }
    }

    fun save(prefs: SharedPreferences, s: State) {
        val o = JSONObject()
            .put("affection", s.affection)
            .put("pats", s.pats)
            .put("tasksDone", s.tasksDone)
            .put("streakDays", s.streakDays)
            .put("lastActiveDay", s.lastActiveDay)
            .put("unlockedOutfits", JSONArray(deriveUnlockedOutfits(s)))
        prefs.edit().putString(KEY, o.toString()).apply()
    }

    /** 每日首访：连续天数按本地日期推（昨天→+1；断档→1；今天→不变），+3 亲密度仅首访。 */
    fun recordVisit(prefs: SharedPreferences): State {
        val s = load(prefs)
        val day = today()
        if (prefs.getString(COMPANION_SINCE_KEY, null) == null) {
            prefs.edit().putString(COMPANION_SINCE_KEY, day).apply()
        }
        if (s.lastActiveDay == day) return s
        val yesterday = LocalDate.parse(day).minusDays(1).toString()
        val streak = if (s.lastActiveDay == yesterday) s.streakDays + 1 else 1
        val next = s.copy(
            affection = s.affection + AFFECTION_DAILY_VISIT,
            streakDays = streak,
            lastActiveDay = day,
        )
        save(prefs, next)
        return next
    }

    /** 摸头：+2 亲密度、pats+1。 */
    fun recordPat(prefs: SharedPreferences): State {
        val s = load(prefs)
        val next = s.copy(affection = s.affection + AFFECTION_PAT, pats = s.pats + 1)
        save(prefs, next)
        return next
    }

    /** 真实完成任务：+5 亲密度、tasksDone+1。 */
    fun recordTaskDone(prefs: SharedPreferences): State {
        val s = load(prefs)
        val next = s.copy(affection = s.affection + AFFECTION_TASK_DONE, tasksDone = s.tasksDone + 1)
        save(prefs, next)
        return next
    }
}
