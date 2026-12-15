package app.marguerite.phone

import android.content.Context
import android.content.SharedPreferences
import app.marguerite.phone.ui.MallowGrowthCopy
import app.marguerite.phone.ui.stripKotlinComments
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import java.io.File
import java.time.LocalDate

/**
 * S3 伙伴养成 · 伦理护栏（对着真实实现判，不用「我以为」判）。
 *
 * 每条用例钉一条硬要求：
 *  1. 成长只由真实行为驱动 —— 打开次数 / 摸头 / 反复勾选同一件事都改不了成长值；
 *  2. 恢复优先 —— 缺席后成长值、阶段、解锁一个字节都不少，回来只多一次正向记录；
 *  3. 解锁即真实能力 —— 解锁后当场可自选装扮、可起昵称，锁着时写不进去；
 *  4. 可关可解释 —— 关掉后一个字节都不写、数据原样保留；
 *  5. 诚实 —— 真实计数不可得时写「未知」，不补 0、不编造；
 *  6. 文案纪律 —— 不数缺席天数、不做最长连续、不声称伙伴有真实情感。
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class MallowGrowthEthicsTest {

    private fun prefs(tag: String): SharedPreferences =
        RuntimeEnvironment.getApplication()
            .getSharedPreferences("mallow-ethics-$tag-${System.nanoTime()}", Context.MODE_PRIVATE)

    private fun dayOffset(days: Long): String = LocalDate.now().minusDays(days).toString()

    private fun msOffset(days: Long): Long = System.currentTimeMillis() - days * 86_400_000L

    private fun task(id: String, status: String, created: Long) =
        Task(id, "任务 $id", "", status, 0L, emptyList(), "", created)

    private fun memory(id: String, created: Long) = MemoryItem(id, "记忆 $id", "事实", false, created)

    private fun session(id: String, at: Long, userTurns: Int) =
        Session(id, "会话 $id", at, (0 until userTurns).map { Message("user", "第 $it 轮", at) })

    private fun sourceOf(rel: String): String {
        val root = listOf(
            File("src/main/java/app/marguerite/phone"),
            File("mobile/android/src/main/java/app/marguerite/phone"),
        ).firstOrNull { it.isDirectory }
        assertNotNull("找不到源码根（工作目录 ${File(".").absolutePath}）", root)
        val file = File(root!!, rel)
        assertTrue("找不到源码 $rel", file.isFile)
        return stripKotlinComments(file.readText(Charsets.UTF_8))
    }

    // ── 护栏 1：成长只由真实行为驱动 ────────────────────────────────────────

    @Test fun growthCountsComeFromRealRecordsOnly() {
        val tasks = listOf(task("a", Status.DONE, msOffset(0)), task("b", Status.TODO, msOffset(0)))
        val memories = listOf(memory("m1", msOffset(0)), memory("m2", msOffset(0)))
        val sessions = listOf(session("s1", msOffset(0), userTurns = 3))
        val sig = MallowGrowth.signalsOf(tasks, memories, sessions)
        assertEquals("已完成任务只认真实状态", 1, sig.tasksDone)
        assertEquals("已保存记忆按真实条数", 2, sig.memoriesSaved)
        assertEquals("真实对话只数用户发出的轮次", 3, sig.chatTurns)
        assertEquals(
            MallowGrowth.POINTS_TASK_DONE * 1 + MallowGrowth.POINTS_MEMORY_SAVED * 2 + MallowGrowth.POINTS_CHAT_TURN * 3,
            MallowGrowth.pointsOf(sig.tasksDone, sig.memoriesSaved, sig.chatTurns),
        )
    }

    @Test fun visitsPatsAndRepeatedTogglingNeverMoveGrowth() {
        val p = prefs("farmable")
        val sig = MallowGrowth.signalsOf(
            listOf(task("a", Status.DONE, msOffset(0))),
            listOf(memory("m1", msOffset(0))),
            listOf(session("s1", msOffset(0), userTurns = 2)),
        )
        val before = MallowGrowth.refresh(p, sig).state

        // 三个可刷来源一起刷：打开 40 次、摸头 60 次、把同一件事反复勾成「已完成」30 次。
        repeat(40) { MallowGrowth.recordVisit(p) }
        repeat(60) { MallowGrowth.recordPat(p) }
        repeat(30) { MallowGrowth.recordTaskDone(p) }

        val after = MallowGrowth.refresh(p, sig).state
        assertEquals("打开次数 / 摸头 / 反复勾选都不得改变成长值", before.affection, after.affection)
        assertEquals("成长值必须恒等于真实点数公式", MallowGrowth.pointsOf(after), after.affection)
        assertEquals("阶段不得被可刷来源推动", MallowGrowth.stageFor(before), MallowGrowth.stageFor(after))
        assertEquals("解锁不得被可刷来源推动", MallowGrowth.deriveUnlockedOutfits(before), MallowGrowth.deriveUnlockedOutfits(after))
        assertEquals("真实计数必须与模型一致", sig.tasksDone, after.tasksDone)
        assertEquals("摸头只记真实次数", before.pats + 60, after.pats)
    }

    @Test fun legacyFarmableCountersInTheSaveCannotInflateGrowth() {
        val p = prefs("legacy-save")
        // 旧存档里塞满可刷来源换来的数值：亲密度 999、连续 99 天、摸头 500。
        p.edit().putString(
            MallowGrowth.KEY,
            """{"affection":999,"pats":500,"tasksDone":88,"streakDays":99,"lastActiveDay":"${dayOffset(1)}","unlockedOutfits":["daisy-crown","star-pin","golden-ribbon","cloud-cape"]}""",
        ).commit()
        val sig = MallowGrowth.Signals(tasksDone = 0, memoriesSaved = 0, chatTurns = 0, lastRealDay = dayOffset(0))
        val state = MallowGrowth.refresh(p, sig).state
        assertEquals("真实计数为 0 时成长值必须是 0，不能沿用旧存档里刷出来的 999", 0, state.affection)
        assertEquals("seed", MallowGrowth.stageFor(state))
        assertTrue("旧存档里靠可刷来源解锁的装扮不得继续生效", MallowGrowth.deriveUnlockedOutfits(state).isEmpty())
        assertNull("没有解锁时不得穿任何装扮", MallowGrowth.wornOutfit(state))
    }

    @Test fun stageAndProgressHaveNoStreakGateAtAll() {
        val high = MallowGrowth.State(affection = 120, tasksDone = 24, streakDays = 0)
        assertEquals("成长值够就是开花，连续天数不参与判定", "bloom", MallowGrowth.stageFor(high))
        val withHugeStreak = high.copy(streakDays = 9999)
        assertEquals("连续天数不得改变阶段", MallowGrowth.stageFor(high), MallowGrowth.stageFor(withHugeStreak))
        assertEquals(
            "连续天数不得改变进度",
            MallowGrowth.progressFor(high).toDouble(),
            MallowGrowth.progressFor(withHugeStreak).toDouble(),
            0.0001,
        )
        assertEquals("连续天数不得改变解锁", MallowGrowth.deriveUnlockedOutfits(high), MallowGrowth.deriveUnlockedOutfits(withHugeStreak))
        assertEquals("成长值恒等于真实点数（与连续天数无关）", 120, MallowGrowth.pointsOf(withHugeStreak))
    }

    // ── 护栏 2：恢复优先，不得惩罚缺席 ──────────────────────────────────────

    @Test fun absenceChangesNothingAndComingBackOnlyAddsOnePositiveRecord() {
        val p = prefs("absence")
        val counts = MallowGrowth.Signals(tasksDone = 6, memoriesSaved = 6, chatTurns = 6, lastRealDay = dayOffset(0))
        val active = MallowGrowth.refresh(p, counts).state

        val away = MallowGrowth.Signals(tasksDone = 6, memoriesSaved = 6, chatTurns = 6, lastRealDay = dayOffset(30))
        val first = MallowGrowth.refresh(p, away)
        assertTrue("缺席 30 天后回来必须给正向反馈", first.welcomeBack)
        assertEquals("缺席不得让成长值变少", active.affection, first.state.affection)
        assertEquals("缺席不得降级", MallowGrowth.stageFor(active), MallowGrowth.stageFor(first.state))
        assertEquals("缺席不得丢解锁", MallowGrowth.deriveUnlockedOutfits(active), MallowGrowth.deriveUnlockedOutfits(first.state))
        assertEquals("回来只多记一次", 1, first.state.recoveries)

        val second = MallowGrowth.refresh(p, away)
        assertFalse("同一天不得重复庆祝", second.welcomeBack)
        assertEquals("恢复次数不得重复累加", 1, second.state.recoveries)
    }

    @Test fun aLaterReturnCountsAgainWithoutEverReducingAnything() {
        val p = prefs("absence-again")
        val sig = MallowGrowth.Signals(tasksDone = 4, memoriesSaved = 4, chatTurns = 4, lastRealDay = dayOffset(20))
        val first = MallowGrowth.refresh(p, sig).state
        assertEquals(1, first.recoveries)

        // 上一次庆祝记在 10 天前（模拟用户又离开了一段日子再回来）。
        MallowGrowth.save(p, first.copy(lastReturnDay = dayOffset(10)))
        val second = MallowGrowth.refresh(p, sig)
        assertTrue("再次回来仍要给正向反馈", second.welcomeBack)
        assertEquals(2, second.state.recoveries)
        assertEquals("恢复次数增长不得改变成长值", first.affection, second.state.affection)
        assertEquals(MallowGrowth.stageFor(first), MallowGrowth.stageFor(second.state))
    }

    @Test fun aBrokenStreakNoLongerResetsTheCompanionDays() {
        val p = prefs("no-streak-reset")
        p.edit().putString(MallowGrowth.COMPANION_SINCE_KEY, dayOffset(10)).commit()
        val state = MallowGrowth.recordVisit(p)
        assertTrue("缺席后陪伴天数不得被归 1（断签清零），实际 ${state.streakDays}", state.streakDays > 1)
        assertEquals("陪伴天数 = 自陪伴起点累计", 11, state.streakDays)
        assertEquals("首访不得再加成长值", 0, state.affection)
    }

    @Test fun growthSourceHasNoVisitPatOrStreakDrivenGrowth() {
        val code = sourceOf("MallowGrowth.kt")
        assertFalse("不得再有每日首访加成长值", code.contains("AFFECTION_DAILY_VISIT"))
        assertFalse("不得再有摸头加成长值", code.contains("AFFECTION_PAT"))
        assertFalse("不得再把断档归 1", code.contains("else 1"))
        val stageBody = Regex("""fun stageFor\([\s\S]*?\n    }""").find(code)?.value.orEmpty()
        assertTrue("必须能取到 stageFor 的函数体", stageBody.isNotEmpty())
        assertFalse("阶段判定不得再读连续天数", stageBody.contains("streakDays"))
        val progressBody = Regex("""fun progressFor\([\s\S]*?\n    }""").find(code)?.value.orEmpty()
        assertTrue("必须能取到 progressFor 的函数体", progressBody.isNotEmpty())
        assertFalse("进度不得再读连续天数", progressBody.contains("streakDays"))
    }

    // ── 护栏 4：解锁即真实能力 ──────────────────────────────────────────────

    @Test fun unlocksAreRealUsableCapabilitiesAndNotDecorations() {
        val p = prefs("unlocks")
        assertTrue("解锁清单里必须有真实能力，不能全是装饰", MallowGrowth.UNLOCKS.any { it.kind == MallowGrowth.KIND_CAPABILITY })

        val seed = MallowGrowth.refresh(p, MallowGrowth.Signals(0, 0, 0, dayOffset(0))).state
        assertFalse("种子阶段不能自选装扮", MallowGrowth.canChooseOutfit(seed))
        assertFalse("种子阶段不能起昵称", MallowGrowth.canNickname(seed))
        assertTrue("没解锁就没有可选项", MallowGrowth.outfitOptions(seed).isEmpty())
        assertEquals("锁着时选装扮必须写不进去", MallowGrowth.OUTFIT_AUTO, MallowGrowth.setOutfit(p, "moon-scarf").chosenOutfit)
        assertEquals("锁着时起昵称必须写不进去", "", MallowGrowth.setNickname(p, "小獭").nickname)

        val sprout = MallowGrowth.refresh(p, MallowGrowth.Signals(4, 4, 4, dayOffset(0))).state
        assertEquals("sprout", MallowGrowth.stageFor(sprout))
        assertTrue("发芽后立刻可自选装扮", MallowGrowth.canChooseOutfit(sprout))
        assertTrue("发芽后立刻可起昵称", MallowGrowth.canNickname(sprout))
        assertTrue("新状态形象必须可选", "moon-scarf" in MallowGrowth.outfitOptions(sprout))

        val worn = MallowGrowth.setOutfit(p, "moon-scarf")
        assertEquals("选中的装扮必须真的穿在身上", "moon-scarf", MallowGrowth.wornOutfit(worn))
        assertEquals("选中必须落盘", "moon-scarf", MallowGrowth.load(p).chosenOutfit)
        val named = MallowGrowth.setNickname(p, "小獭")
        assertEquals("昵称必须真的存下来", "小獭", named.nickname)
        assertEquals("昵称必须落盘", "小獭", MallowGrowth.load(p).nickname)

        val none = MallowGrowth.setOutfit(p, MallowGrowth.OUTFIT_NONE)
        assertNull("「不穿」是真实可选项", MallowGrowth.wornOutfit(none))

        // 选了尚未解锁的装扮：必须回落到自动（最新解锁的一件），不能穿锁着的东西。
        val locked = sprout.copy(chosenOutfit = "leaf-badge")
        assertFalse("发芽阶段叶徽必须还是锁着的", "leaf-badge" in MallowGrowth.deriveUnlockedOutfits(sprout))
        assertEquals("穿了未解锁的装扮必须回落到自动", "moon-scarf", MallowGrowth.wornOutfit(locked))

        val bloom = MallowGrowth.refresh(p, MallowGrowth.Signals(20, 20, 20, dayOffset(0))).state
        assertEquals("bloom", MallowGrowth.stageFor(bloom))
        assertTrue("开花后新状态形象可选", "leaf-badge" in MallowGrowth.outfitOptions(bloom))
        assertEquals("开花后自选立即生效", "leaf-badge", MallowGrowth.wornOutfit(bloom.copy(chosenOutfit = "leaf-badge")))
    }

    @Test fun everyUnlockableOutfitIsReallyDrawnByTheAvatar() {
        val code = sourceOf("ui/MallowAvatar.kt")
        MallowGrowth.OUTFITS.forEach { id ->
            val drawn = Regex("\"$id\"\\s*(?:->\\s*draw|\\)\\s*draw)").containsMatchIn(code)
            assertTrue("MallowAvatar 必须真的绘制 $id（解锁物不能是纯装饰）", drawn)
        }
    }

    // ── 护栏 5：可关可解释 ─────────────────────────────────────────────────

    @Test fun disablingGrowthStopsEveryWriteAndKeepsDataIntact() {
        val p = prefs("disable")
        val sig = MallowGrowth.Signals(6, 6, 6, dayOffset(0))
        MallowGrowth.refresh(p, sig)
        MallowGrowth.setOutfit(p, "moon-scarf")
        MallowGrowth.setNickname(p, "小獭")
        val before = p.getString(MallowGrowth.KEY, null)
        assertNotNull(before)

        MallowGrowth.setEnabled(p, false)
        assertFalse(MallowGrowth.enabled(p))

        MallowGrowth.refresh(p, sig)
        MallowGrowth.recordPat(p)
        MallowGrowth.recordTaskDone(p)
        MallowGrowth.setOutfit(p, "leaf-badge")
        MallowGrowth.setNickname(p, "改不掉")
        assertEquals("关闭后不得写盘（数据不得被清空或改动）", before, p.getString(MallowGrowth.KEY, null))

        // 首访仍会记陪伴起点（那不是成长数据），但成长字段一个字节都不许动。
        val growthBeforeVisit = MallowGrowth.load(p)
        val visited = MallowGrowth.recordVisit(p)
        assertEquals("关闭后首访也不得改成长值", growthBeforeVisit.affection, visited.affection)
        assertEquals("关闭后首访不得改解锁", MallowGrowth.deriveUnlockedOutfits(growthBeforeVisit), MallowGrowth.deriveUnlockedOutfits(visited))

        MallowGrowth.setEnabled(p, true)
        val restored = MallowGrowth.load(p)
        assertEquals("重新打开后昵称原样", "小獭", restored.nickname)
        assertEquals("重新打开后装扮原样", "moon-scarf", restored.chosenOutfit)
        assertEquals("重新打开后恢复次数原样", 0, restored.recoveries)
    }

    @Test fun switchDefaultsToOnAndOnlyFlipsTheFlag() {
        val p = prefs("switch-default")
        assertTrue("默认开启", MallowGrowth.enabled(p))
        MallowGrowth.setEnabled(p, false)
        assertFalse(MallowGrowth.enabled(p))
        assertNull("关开关本身不得写成长数据", p.getString(MallowGrowth.KEY, null))
    }

    // ── 护栏 7：诚实优先 ───────────────────────────────────────────────────

    @Test fun unreadableCountsAreReportedUnknownAndNeverWritten() {
        val p = prefs("unknown")
        val good = MallowGrowth.refresh(p, MallowGrowth.Signals(3, 3, 3, dayOffset(0))).state
        val raw = p.getString(MallowGrowth.KEY, null)
        val unknown = MallowGrowth.refresh(p, null)
        assertFalse("读不全时必须标记为未知", unknown.known)
        assertFalse("未知时不得给正向反馈（无法核实）", unknown.welcomeBack)
        assertEquals("未知时不得写盘", raw, p.getString(MallowGrowth.KEY, null))
        assertEquals("未知时存档原样", good.affection, unknown.state.affection)

        val text = MallowGrowthCopy.countsLine(false, unknown.state)
        assertTrue("必须写未知：$text", text.contains("未知"))
        assertFalse("未知不得被渲染成真实计数：$text", text.contains("已完成任务"))
    }

    @Test fun realZeroStaysZeroAndIsNotHidden() {
        val p = prefs("real-zero")
        val state = MallowGrowth.refresh(p, MallowGrowth.Signals(0, 0, 0, dayOffset(0))).state
        assertEquals(0, state.affection)
        val text = MallowGrowthCopy.countsLine(true, state)
        assertTrue("真实的 0 必须如实显示：$text", text.contains("已完成任务 0 项"))
    }

    // ── 护栏 3 / 6：文案纪律（无施压、无拟人情感）────────────────────────────

    @Test fun bondCopyNeverPressuresAndNeverClaimsRealEmotion() {
        val states = listOf(
            MallowGrowth.State(),
            MallowGrowth.State(affection = 40, tasksDone = 4, memoriesSaved = 4, chatTurns = 4),
            MallowGrowth.State(affection = 140, tasksDone = 20, memoriesSaved = 10, chatTurns = 10, recoveries = 3),
            MallowGrowth.State(affection = 140, nickname = "小獭", chosenOutfit = "moon-scarf", recoveries = 1),
        )
        val banned = listOf(
            "缺席", "断签", "清零", "最长连续", "落后", "惩罚", "扣",
            "我想你", "想你", "难过", "伤心", "生气", "失望", "孤单", "寂寞", "等你", "别走", "离开", "舍不得",
            "开心", "高兴", "喜欢", "爱你",
        )
        states.forEach { state ->
            listOf(true, false).forEach { known ->
                listOf(true, false).forEach { welcomeBack ->
                    listOf(true, false).forEach { enabled ->
                        MallowGrowthCopy.allLines(state, known, welcomeBack, enabled).forEach { line ->
                            banned.forEach { word ->
                                assertFalse("养成文案不得出现「$word」：$line", line.contains(word))
                            }
                        }
                    }
                }
            }
        }
    }

    @Test fun driversAreStatedInPlainWordsOnTheInterface() {
        val line = MallowGrowthCopy.driversLine()
        assertTrue("必须写出真实驱动来源：$line", line.contains("已完成") || line.contains("完成 1 项任务"))
        assertTrue("必须写出记忆来源：$line", line.contains("记忆"))
        assertTrue("必须写出真实对话来源：$line", line.contains("对话"))
        assertTrue("必须点名停留时长不计入：$line", line.contains("停留时长"))
        assertTrue("必须点名打开次数不计入：$line", line.contains("打开次数"))
        assertTrue("必须点名摸头不计入：$line", line.contains("摸头"))
    }

    @Test fun recoveryCopyIsPositiveAndShowsRecoveryCountNotLongestStreak() {
        val state = MallowGrowth.State(affection = 60, recoveries = 4)
        val line = MallowGrowthCopy.recoveryLine(state)
        assertTrue("必须展示回来继续的次数：$line", line.contains("4"))
        assertFalse("不得做最长连续：$line", line.contains("最长"))
        val welcome = MallowGrowthCopy.welcomeBackLine()
        assertTrue("回来必须给正向反馈：$welcome", welcome.contains("都还在"))
        assertFalse("回来不得数缺席了多久：$welcome", welcome.contains("天"))
    }

    @Test fun bondUiFilesCarryNoRetentionDialogOrGuiltCopy() {
        listOf("ui/MallowScreen.kt", "ui/MallowGrowthCopy.kt", "MallowGrowth.kt").forEach { rel ->
            val code = sourceOf(rel)
            listOf("AlertDialog", "Dialog(", "ModalBottomSheet", "BottomSheet", "挽留", "再想想", "确定要关闭").forEach { banned ->
                assertFalse("$rel 不得含退出摩擦构件「$banned」", code.contains(banned))
            }
            listOf("我想你", "很想你", "我很难过", "别离开", "不要走").forEach { banned ->
                assertFalse("$rel 不得含拟人情感断言「$banned」", code.contains(banned))
            }
        }
    }
}
