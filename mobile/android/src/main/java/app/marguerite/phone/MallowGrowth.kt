package app.marguerite.phone

import android.content.SharedPreferences
import org.json.JSONArray
import org.json.JSONObject
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneId
import java.time.temporal.ChronoUnit

// ─────────────────────────────────────────────────────────────────────────────
// MallowGrowth — 手机端 Mallow 养成（S3 · 伙伴养成，带伦理护栏）。
//
// 2026-12-15 修复：旧实现违反 S3 护栏 ——
//   ① 每日首访 +3 亲密度 = 打开次数驱动；摸头无上限可刷（10 次解锁装扮）= 可刷来源；
//   ② 断档把 streakDays 归 1 = 断签清零；
//   ③ 阶段要「连续天数」门槛，缺席会从「开花」降回「发芽」= 惩罚缺席；
//   ④ 解锁物全是纯装饰，没有一项是真实可用能力。
// 现在：
//   · 成长值只由**真实行为**推得：已完成任务 / 已保存记忆 / 真实对话轮次（[pointsOf]）；
//     停留时长、打开次数、摸头都不计入。
//   · 没有任何连续天数门槛，也没有任何随时间衰减的量：缺席不会让成长值、阶段或解锁少一分。
//   · 回来只做正向反馈（[refresh] 记一次「回来继续」），不显示缺席天数、不做最长连续。
//   · 解锁的是**真实能力**：可自选装扮、可起昵称（[UNLOCKS] 里 kind = capability 的两项），
//     外加真实绘制在形象上的状态形象（[OUTFITS]）。
//   · 一键关闭（[enabled]）：关闭后不再写盘，数据一个字节都不变，其余页面不受影响。
//
// 与桌面 webui `useMallowGrowth.ts` **已分叉**（本轮不得改 webui）：存储键仍同名
// `marguerite.mallow.growth.v1`，但驱动来源、阶段判定、连续天数语义、解锁集合与
// progressFor 口径都不同。两端各自本地存档、不跨端同步，所以不会互相覆盖，
// 但**不得再声称两端同语义**。
// ─────────────────────────────────────────────────────────────────────────────

object MallowGrowth {
    const val KEY = "marguerite.mallow.growth.v1"
    /** 陪伴起点（角色页「从 X 起陪伴」）：首次 recordVisit 时落一次，不再改。 */
    const val COMPANION_SINCE_KEY = "mallow.companionSince"
    /** 养成总开关（默认开）。关闭只影响呈现与写盘，不清任何数据。 */
    const val KEY_ENABLED = "mallow.growth.enabled"

    // 真实行为权重（唯一真源；界面文案由 MallowGrowthCopy 从这里生成，不散落魔法数字）。
    const val POINTS_TASK_DONE = 5
    const val POINTS_MEMORY_SAVED = 3
    const val POINTS_CHAT_TURN = 1

    // 阶段阈值：只看成长值，没有任何连续天数门槛（所以缺席不可能降级）。
    const val SPROUT_POINTS = 30
    const val BLOOM_POINTS = 100

    /** 至少一整天没有任何真实行为才算「回来」；只用于正向反馈，不影响成长值。 */
    const val RETURN_GAP_DAYS = 2

    const val OUTFIT_AUTO = "auto"
    const val OUTFIT_NONE = "none"
    const val NICKNAME_MAX = 16

    /** 全部状态形象（含本轮新增的两件真实绘制件）。 */
    val OUTFITS = listOf("daisy-crown", "star-pin", "moon-scarf", "golden-ribbon", "cloud-cape", "leaf-badge")
    val SPROUT_OUTFITS = listOf("daisy-crown", "star-pin", "moon-scarf")
    val BLOOM_OUTFITS = listOf("golden-ribbon", "cloud-cape", "leaf-badge")

    const val KIND_OUTFIT = "outfit"
    const val KIND_CAPABILITY = "capability"
    const val CAPABILITY_OUTFIT_CHOICE = "outfit-choice"
    const val CAPABILITY_NICKNAME = "nickname"

    /**
     * 解锁清单（单一真源）：kind=outfit 是真实绘制在形象上的状态形象；
     * kind=capability 是真实可用的自定义能力 —— 解锁物不是纯装饰，也没有付费墙。
     */
    data class Unlock(val id: String, val kind: String, val stage: String)

    val UNLOCKS = listOf(
        Unlock("daisy-crown", KIND_OUTFIT, "sprout"),
        Unlock("star-pin", KIND_OUTFIT, "sprout"),
        Unlock("moon-scarf", KIND_OUTFIT, "sprout"),
        Unlock(CAPABILITY_OUTFIT_CHOICE, KIND_CAPABILITY, "sprout"),
        Unlock(CAPABILITY_NICKNAME, KIND_CAPABILITY, "sprout"),
        Unlock("golden-ribbon", KIND_OUTFIT, "bloom"),
        Unlock("cloud-cape", KIND_OUTFIT, "bloom"),
        Unlock("leaf-badge", KIND_OUTFIT, "bloom"),
    )

    /** 真实行为计数：只来自模型里的真实记录，不是可刷的计数器。 */
    data class Signals(
        val tasksDone: Int,
        val memoriesSaved: Int,
        val chatTurns: Int,
        /** 最近一次真实行为的本地日期；没有任何真实行为时为空串。 */
        val lastRealDay: String,
    )

    data class State(
        /** 成长值：恒等于 [pointsOf]（已完成任务 / 已保存记忆 / 真实对话轮次），不由事件累加。 */
        val affection: Int = 0,
        /** 摸头次数：只作真实计数，不参与成长与解锁。 */
        val pats: Int = 0,
        val tasksDone: Int = 0,
        /** 陪伴连续天数：自陪伴起点累计，缺席不清零；不参与任何成长判定。 */
        val streakDays: Int = 0,
        val lastActiveDay: String = "",
        /** 持久化的解锁快照（读档兼容用；实际解锁一律走 [deriveUnlockedOutfits]）。 */
        val unlockedOutfits: List<String> = emptyList(),
        val memoriesSaved: Int = 0,
        val chatTurns: Int = 0,
        val chosenOutfit: String = OUTFIT_AUTO,
        val nickname: String = "",
        /** 回来继续的次数（恢复优先：比恢复次数，不比最长连续）。 */
        val recoveries: Int = 0,
        val lastRealDay: String = "",
        val lastReturnDay: String = "",
    )

    /** Mallow 页要渲染的全部真相：存档 + 真实计数是否可读 + 这次是否刚回来。 */
    data class Readout(val state: State, val known: Boolean, val welcomeBack: Boolean)

    // ── 开关 ────────────────────────────────────────────────────────────────

    fun enabled(prefs: SharedPreferences): Boolean = prefs.getBoolean(KEY_ENABLED, true)

    fun setEnabled(prefs: SharedPreferences, value: Boolean) {
        prefs.edit().putBoolean(KEY_ENABLED, value).apply()
    }

    // ── 真实行为 → 成长值 ───────────────────────────────────────────────────

    fun pointsOf(tasksDone: Int, memoriesSaved: Int, chatTurns: Int): Int =
        tasksDone * POINTS_TASK_DONE + memoriesSaved * POINTS_MEMORY_SAVED + chatTurns * POINTS_CHAT_TURN

    fun pointsOf(s: State): Int = pointsOf(s.tasksDone, s.memoriesSaved, s.chatTurns)

    /** 从模型里的真实记录取计数：已完成任务、已保存记忆、用户真实发出的对话轮次。 */
    fun signalsOf(tasks: List<Task>, memories: List<MemoryItem>, sessions: List<Session>): Signals {
        var latest = 0L
        tasks.forEach { if (it.created > latest) latest = it.created }
        memories.forEach { if (it.created > latest) latest = it.created }
        sessions.forEach { session ->
            if (session.updated > latest) latest = session.updated
            session.messages.forEach { if (it.time > latest) latest = it.time }
        }
        return Signals(
            tasksDone = tasks.count { it.status == Status.DONE },
            memoriesSaved = memories.size,
            chatTurns = sessions.sumOf { session -> session.messages.count { it.role == "user" } },
            lastRealDay = if (latest > 0L) dayOf(latest) else "",
        )
    }

    // ── 阶段 / 进度 / 解锁 ─────────────────────────────────────────────────

    fun stageFor(s: State): String = when {
        s.affection >= BLOOM_POINTS -> "bloom"
        s.affection >= SPROUT_POINTS -> "sprout"
        else -> "seed"
    }

    fun stageLabel(stage: String): String = when (stage) {
        "sprout" -> "发芽"
        "bloom" -> "开花"
        else -> "种子"
    }

    fun stageRank(stage: String): Int = when (stage) {
        "bloom" -> 2
        "sprout" -> 1
        else -> 0
    }

    /** 到下一阶段的进度 0–1：只看成长值，所以它永远不会因为缺席而回退。 */
    fun progressFor(s: State): Float = when (stageFor(s)) {
        "bloom" -> 1f
        "sprout" -> ((s.affection - SPROUT_POINTS).toFloat() / (BLOOM_POINTS - SPROUT_POINTS).toFloat()).coerceIn(0f, 1f)
        else -> (s.affection.toFloat() / SPROUT_POINTS.toFloat()).coerceIn(0f, 1f)
    }

    /** 到下一阶段还差多少成长值（bloom 为 0）。 */
    fun pointsToNextStage(s: State): Int = when (stageFor(s)) {
        "bloom" -> 0
        "sprout" -> (BLOOM_POINTS - s.affection).coerceAtLeast(0)
        else -> (SPROUT_POINTS - s.affection).coerceAtLeast(0)
    }

    /** 按阶段推导应解锁的装扮：纯派生，不读存档里的历史解锁（不保留可刷来源换来的解锁）。 */
    fun deriveUnlockedOutfits(s: State): List<String> {
        val rank = stageRank(stageFor(s))
        return OUTFITS.filter { id ->
            UNLOCKS.any { it.id == id && it.kind == KIND_OUTFIT && stageRank(it.stage) <= rank }
        }
    }

    fun isUnlocked(s: State, id: String): Boolean {
        val unlock = UNLOCKS.firstOrNull { it.id == id } ?: return false
        return stageRank(stageFor(s)) >= stageRank(unlock.stage)
    }

    fun canChooseOutfit(s: State): Boolean = isUnlocked(s, CAPABILITY_OUTFIT_CHOICE)

    fun canNickname(s: State): Boolean = isUnlocked(s, CAPABILITY_NICKNAME)

    /** 可选装扮：自动 / 不穿 / 每一件已解锁的装扮。 */
    fun outfitOptions(s: State): List<String> =
        if (!canChooseOutfit(s)) emptyList() else listOf(OUTFIT_AUTO, OUTFIT_NONE) + deriveUnlockedOutfits(s)

    /** 当前穿戴：用户选的那件优先；没选（或选了未解锁的）就自动穿最新解锁的一件。 */
    fun wornOutfit(s: State): String? {
        val unlocked = deriveUnlockedOutfits(s)
        return when (s.chosenOutfit) {
            OUTFIT_NONE -> null
            OUTFIT_AUTO, "" -> unlocked.lastOrNull()
            else -> if (s.chosenOutfit in unlocked) s.chosenOutfit else unlocked.lastOrNull()
        }
    }

    /** 既有调用点（首页 / 会话 / Mallow 页）统一走它：现在返回的是「当前穿戴的装扮」。 */
    fun latestOutfit(s: State): String? = wornOutfit(s)

    // ── 读写 ────────────────────────────────────────────────────────────────

    private fun dayOf(ms: Long): String =
        Instant.ofEpochMilli(ms).atZone(ZoneId.systemDefault()).toLocalDate().toString()

    private fun today(): String = dayOf(System.currentTimeMillis())

    private fun gapDays(from: String, to: String): Int? {
        if (from.isBlank() || to.isBlank()) return null
        return runCatching { ChronoUnit.DAYS.between(LocalDate.parse(from), LocalDate.parse(to)).toInt() }.getOrNull()
    }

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
            val chosen = o.optString("chosenOutfit", OUTFIT_AUTO)
            State(
                affection = nonNeg(o.optInt("affection", -1).takeIf { it >= 0 }),
                pats = nonNeg(o.optInt("pats", -1).takeIf { it >= 0 }),
                tasksDone = nonNeg(o.optInt("tasksDone", -1).takeIf { it >= 0 }),
                streakDays = nonNeg(o.optInt("streakDays", -1).takeIf { it >= 0 }),
                lastActiveDay = o.optString("lastActiveDay", ""),
                unlockedOutfits = outfits,
                memoriesSaved = nonNeg(o.optInt("memoriesSaved", -1).takeIf { it >= 0 }),
                chatTurns = nonNeg(o.optInt("chatTurns", -1).takeIf { it >= 0 }),
                chosenOutfit = if (chosen == OUTFIT_AUTO || chosen == OUTFIT_NONE || chosen in OUTFITS) chosen else OUTFIT_AUTO,
                nickname = o.optString("nickname", "").take(NICKNAME_MAX),
                recoveries = nonNeg(o.optInt("recoveries", -1).takeIf { it >= 0 }),
                lastRealDay = o.optString("lastRealDay", ""),
                lastReturnDay = o.optString("lastReturnDay", ""),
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
            .put("memoriesSaved", s.memoriesSaved)
            .put("chatTurns", s.chatTurns)
            .put("chosenOutfit", s.chosenOutfit)
            .put("nickname", s.nickname)
            .put("recoveries", s.recoveries)
            .put("lastRealDay", s.lastRealDay)
            .put("lastReturnDay", s.lastReturnDay)
        prefs.edit().putString(KEY, o.toString()).apply()
    }

    // ── 入口：Mallow 页对账真实行为 + 恢复优先 ──────────────────────────────

    /**
     * 把真实行为计数对账进存档（幂等），并判定这次是否「缺席后回来」。
     *
     * - [sig] 为 null：本机数据读不全（损坏提示），**不写盘、不补 0、不猜**，界面写「未知」。
     * - 养成已关闭：不写盘，数据保持原样。
     * - 回来只记一次「回来继续」并给正向反馈；成长值 / 阶段 / 解锁一个字节都不因此改变。
     */
    fun refresh(prefs: SharedPreferences, sig: Signals?): Readout {
        val current = load(prefs)
        if (sig == null) return Readout(current, known = false, welcomeBack = false)
        if (!enabled(prefs)) return Readout(current, known = true, welcomeBack = false)
        val day = today()
        val gap = gapDays(sig.lastRealDay, day)
        val returning = gap != null && gap >= RETURN_GAP_DAYS && current.lastReturnDay != day
        val counted = current.copy(
            tasksDone = sig.tasksDone,
            memoriesSaved = sig.memoriesSaved,
            chatTurns = sig.chatTurns,
            lastRealDay = sig.lastRealDay,
            recoveries = if (returning) current.recoveries + 1 else current.recoveries,
            lastReturnDay = if (returning) day else current.lastReturnDay,
        )
        val next = counted.copy(affection = pointsOf(counted))
        save(prefs, next)
        return Readout(next, known = true, welcomeBack = returning)
    }

    // ── 真实自定义能力（解锁后立即可用）────────────────────────────────────

    fun setOutfit(prefs: SharedPreferences, id: String): State {
        val s = load(prefs)
        if (!enabled(prefs)) return s
        if (id !in outfitOptions(s)) return s
        val next = s.copy(chosenOutfit = id)
        save(prefs, next)
        return next
    }

    fun setNickname(prefs: SharedPreferences, raw: String): State {
        val s = load(prefs)
        if (!enabled(prefs) || !canNickname(s)) return s
        val next = s.copy(nickname = raw.trim().take(NICKNAME_MAX))
        save(prefs, next)
        return next
    }

    // ── 既有调用点（首页 / 任务页）─────────────────────────────────────────

    /**
     * 每日首访：只记陪伴起点与陪伴天数（= 自陪伴起点累计，缺席不清零）。
     * **不再加成长值**：打开次数不是成长来源。
     */
    fun recordVisit(prefs: SharedPreferences): State {
        val day = today()
        val stored = prefs.getString(COMPANION_SINCE_KEY, null)
        if (stored == null) prefs.edit().putString(COMPANION_SINCE_KEY, day).apply()
        val s = load(prefs)
        val since = stored ?: day
        val days = gapDays(since, day)?.let { it + 1 } ?: s.streakDays
        if (s.lastActiveDay == day && s.streakDays == days) return s
        val next = s.copy(lastActiveDay = day, streakDays = days)
        save(prefs, next)
        return next
    }

    /** 摸头：只记真实次数，**不参与成长与解锁**（可无限刷的量不得驱动养成）；关闭时不写盘。 */
    fun recordPat(prefs: SharedPreferences): State {
        val s = load(prefs)
        if (!enabled(prefs)) return s
        val next = s.copy(pats = s.pats + 1)
        save(prefs, next)
        return next
    }

    /**
     * 完成任务：成长值恒等于 [pointsOf]，这里只把计数 +1 后重算 ——
     * 反复把同一件事勾成「已完成」不会凭空多出成长值（Mallow 页的 [refresh] 会按真实数据对账）。
     */
    fun recordTaskDone(prefs: SharedPreferences): State {
        val s = load(prefs)
        if (!enabled(prefs)) return s
        val counted = s.copy(tasksDone = s.tasksDone + 1)
        val next = counted.copy(affection = pointsOf(counted))
        save(prefs, next)
        return next
    }
}
