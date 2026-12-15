package app.marguerite.phone.ui

import android.content.Context
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.snapshots.Snapshot
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.ComposeView
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.hasSetTextAction
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.dp
import app.marguerite.phone.AppModel
import app.marguerite.phone.KeyBridge
import app.marguerite.phone.MainActivity
import app.marguerite.phone.MallowGrowth
import app.marguerite.phone.Message
import app.marguerite.phone.PrivateStore
import app.marguerite.phone.Status
import app.marguerite.phone.Task
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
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
 * S3 养成卡在**真实渲染出来的界面**上的护栏（不是源码字面判）。
 *
 *  - 界面必须明写「它由什么驱动」，并点名停留时长 / 打开次数不计入；
 *  - 关闭入口就在卡上、一次点击生效、没有任何挽留弹层；
 *  - 关闭后成长数据一个字节不变、其它页面照常工作；
 *  - 解锁的能力当场可用（自选装扮、昵称），没解锁时必须说明为什么不可用；
 *  - 界面不得出现施压或拟人情感话术；
 *  - 形象解锁后仍遵守「减少动效」单一真源。
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class MallowGrowthPageTest {
    private class JceKeyBridge : KeyBridge {
        private val keys = linkedMapOf<String, SecretKey>()
        override fun getOrCreate(alias: String): SecretKey = keys.getOrPut(alias) {
            KeyGenerator.getInstance("AES").apply { init(256) }.generateKey()
        }
        override fun delete(alias: String) { keys.remove(alias) }
    }

    @get:Rule
    val compose = createAndroidComposeRule<MainActivity>()

    private fun appModel(tag: String): AppModel {
        val context = RuntimeEnvironment.getApplication()
        val prefs = context.getSharedPreferences("mallow-page-$tag-${System.nanoTime()}", Context.MODE_PRIVATE)
        prefs.edit().clear()
            .putBoolean("onboarded", true)
            .putString("theme", "light")
            .putString("userName", "验收用户")
            .putString("assistantName", "玛格丽特")
            .commit()
        return AppModel(prefs, PrivateStore(context, JceKeyBridge()))
    }

    /** 真实行为：已完成任务 / 已保存记忆 / 真实对话轮次。 */
    private fun seedRealBehavior(model: AppModel, doneTasks: Int, memories: Int, turns: Int) {
        val now = System.currentTimeMillis()
        repeat(doneTasks) { i ->
            model.addTask(Task("done-$i", "已完成的任务 $i", "", Status.DONE, 0L, emptyList(), "", now))
        }
        repeat(memories) { i -> model.addMemory("真实保存的记忆 $i", "事实") }
        if (turns > 0) {
            val session = model.newSession("真实会话")
            repeat(turns) { i -> model.appendMessage(session.id, Message("user", "第 $i 轮真实对话", now)) }
        }
    }

    private fun renderRaw(content: @Composable () -> Unit) {
        val activity = compose.activity
        activity.runOnUiThread {
            val view = ComposeView(activity)
            activity.setContentView(view)
            view.setContent {
                val base = LocalDensity.current
                CompositionLocalProvider(LocalDensity provides Density(base.density, 1f)) {
                    MargueriteTheme("light") { Box(Modifier.size(390.dp, 844.dp)) { content() } }
                }
            }
        }
    }

    private fun render(content: @Composable () -> Unit) {
        renderRaw(content)
        compose.waitForIdle()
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

    // ── 界面明写驱动来源 ───────────────────────────────────────────────────

    @Test fun pageStatesWhatDrivesGrowthAndWhatDoesNotCount() {
        val model = appModel("drivers")
        seedRealBehavior(model, doneTasks = 1, memories = 1, turns = 1)
        render { MallowScreen(model, Navigator()) }

        compose.onNodeWithText("成长值只由真实行为推得", substring = true).performScrollTo().assertIsDisplayed()
        compose.onNodeWithText("每完成 1 项任务 +${MallowGrowth.POINTS_TASK_DONE}", substring = true).assertIsDisplayed()
        compose.onNodeWithText("每保存 1 条记忆 +${MallowGrowth.POINTS_MEMORY_SAVED}", substring = true).assertIsDisplayed()
        compose.onNodeWithText("每 1 轮真实对话 +${MallowGrowth.POINTS_CHAT_TURN}", substring = true).assertIsDisplayed()
        compose.onNodeWithText("停留时长、打开次数、摸头都不计入", substring = true).assertIsDisplayed()
    }

    @Test fun pageShowsRealCountsAndNeverInventsThem() {
        val model = appModel("counts")
        seedRealBehavior(model, doneTasks = 2, memories = 3, turns = 4)
        render { MallowScreen(model, Navigator()) }

        compose.onNodeWithText("已完成任务 2 项", substring = true).performScrollTo().assertIsDisplayed()
        compose.onNodeWithText("已保存记忆 3 条", substring = true).assertIsDisplayed()
        compose.onNodeWithText("真实对话 4 轮", substring = true).assertIsDisplayed()
        assertEquals(2, MallowGrowth.load(model.prefs).tasksDone)
        assertEquals(3, MallowGrowth.load(model.prefs).memoriesSaved)
        assertEquals(4, MallowGrowth.load(model.prefs).chatTurns)
        assertEquals(
            MallowGrowth.POINTS_TASK_DONE * 2 + MallowGrowth.POINTS_MEMORY_SAVED * 3 + MallowGrowth.POINTS_CHAT_TURN * 4,
            MallowGrowth.load(model.prefs).affection,
        )
    }

    // ── 零退出摩擦：关闭入口显眼、一次点击、无挽留 ─────────────────────────

    @Test fun offSwitchSitsOnTheCardAndTakesEffectInOneTapWithoutAnyDialog() {
        val model = appModel("off")
        seedRealBehavior(model, doneTasks = 4, memories = 4, turns = 1)
        render { MallowScreen(model, Navigator()) }

        compose.onNodeWithText("关闭养成").performScrollTo().assertIsDisplayed()
        compose.onNodeWithText("关闭养成").performClick()
        compose.waitForIdle()

        assertFalse("一次点击就必须关掉，不得有确认步骤", MallowGrowth.enabled(model.prefs))
        compose.onNodeWithText("养成已关闭", substring = true).performScrollTo().assertIsDisplayed()
        compose.onNodeWithText("打开养成").performScrollTo().assertIsDisplayed()
        // 没有任何挽留弹层 / 负罪感话术。
        compose.onAllNodesWithText("确定", substring = true).assertCountEquals(0)
        compose.onAllNodesWithText("再想想", substring = true).assertCountEquals(0)
        compose.onAllNodesWithText("真的要关闭", substring = true).assertCountEquals(0)
        compose.onAllNodesWithText("会失去", substring = true).assertCountEquals(0)
    }

    @Test fun turningGrowthOffKeepsDataAndLeavesOtherPagesUntouched() {
        val model = appModel("off-keeps-data")
        seedRealBehavior(model, doneTasks = 6, memories = 6, turns = 6)
        render { MargueriteApp(model) }

        compose.onNodeWithContentDescription("Mallow").performClick()
        compose.waitForIdle()
        // 先把解锁的能力真的用上，再关掉。
        compose.onNodeWithText("月白围巾").performScrollTo().performClick()
        compose.waitForIdle()
        compose.onNode(hasSetTextAction()).performTextInput("小獭")
        compose.waitForIdle()
        val before = model.prefs.getString(MallowGrowth.KEY, null)
        val tasksBefore = model.tasks.map { it.id }
        val memoriesBefore = model.memories.map { it.id }
        val sessionsBefore = model.sessions.map { it.id }

        compose.onNodeWithText("关闭养成").performScrollTo().performClick()
        compose.waitForIdle()

        assertFalse(MallowGrowth.enabled(model.prefs))
        assertEquals("关闭后成长数据一个字节都不得变", before, model.prefs.getString(MallowGrowth.KEY, null))
        assertEquals("关闭不得动任务", tasksBefore, model.tasks.map { it.id })
        assertEquals("关闭不得动记忆", memoriesBefore, model.memories.map { it.id })
        assertEquals("关闭不得动会话", sessionsBefore, model.sessions.map { it.id })

        // 其它页面照常：底栏五支柱仍在，Today 仍可打开。
        assertEquals(5, tabs.size)
        compose.onNodeWithContentDescription("Today").performClick()
        compose.waitForIdle()
        compose.onNodeWithText("新建任务").performScrollTo().assertIsDisplayed()

        // 重新打开：昵称与装扮原样回来。
        compose.onNodeWithContentDescription("Mallow").performClick()
        compose.waitForIdle()
        compose.onNodeWithText("打开养成").performScrollTo().performClick()
        compose.waitForIdle()
        assertTrue(MallowGrowth.enabled(model.prefs))
        assertEquals("小獭", MallowGrowth.load(model.prefs).nickname)
        assertEquals("moon-scarf", MallowGrowth.load(model.prefs).chosenOutfit)
    }

    // ── 解锁即真实能力 ─────────────────────────────────────────────────────

    @Test fun unlockedAbilitiesAreUsableImmediatelyOnThePage() {
        val model = appModel("unlock-usable")
        seedRealBehavior(model, doneTasks = 4, memories = 4, turns = 4)
        render { MallowScreen(model, Navigator()) }

        compose.onNodeWithText("已解锁", substring = true).performScrollTo().assertIsDisplayed()
        compose.onNodeWithText("月白围巾").performScrollTo().assertIsDisplayed()
        compose.onNodeWithText("月白围巾").performClick()
        compose.waitForIdle()
        assertEquals("点了就真的穿上并落盘", "moon-scarf", MallowGrowth.load(model.prefs).chosenOutfit)
        assertEquals("moon-scarf", MallowGrowth.wornOutfit(MallowGrowth.load(model.prefs)))

        compose.onNode(hasSetTextAction()).performTextInput("小獭")
        compose.waitForIdle()
        assertEquals("昵称必须真的存下来", "小獭", MallowGrowth.load(model.prefs).nickname)
        // 页头标题 + 输入框里的当前值：少一处就说明昵称没有真的显示在界面上。
        compose.onAllNodesWithText("小獭").assertCountEquals(2)
    }

    @Test fun lockedAbilitiesAreAbsentAndExplainWhyTheyAreUnavailable() {
        val model = appModel("locked")
        render { MallowScreen(model, Navigator()) }

        compose.onNodeWithText("到「发芽」后可以自己选穿哪件装扮", substring = true).performScrollTo().assertIsDisplayed()
        compose.onNodeWithText("到「发芽」后可以给 Mallow 起个昵称", substring = true).performScrollTo().assertIsDisplayed()
        compose.onNodeWithText("月白围巾").assertDoesNotExist()
        compose.onAllNodes(hasSetTextAction()).assertCountEquals(0)
    }

    // ── 文案纪律：渲染出来的界面上不得有施压 / 拟人情感 ────────────────────

    @Test fun renderedPageCarriesNoPressureOrEmotionCopy() {
        val model = appModel("copy")
        seedRealBehavior(model, doneTasks = 20, memories = 20, turns = 20)
        render { MallowScreen(model, Navigator()) }

        listOf("缺席", "断签", "清零", "最长连续", "落后", "我想你", "难过", "伤心", "别离开", "舍不得")
            .forEach { banned ->
                compose.onAllNodesWithText(banned, substring = true).assertCountEquals(0)
            }
        // 恢复优先：展示的是「回来继续」的次数，不是连续天数。
        compose.onNodeWithText("回来继续", substring = true).performScrollTo().assertIsDisplayed()
        compose.onAllNodesWithText("连续", substring = true).assertCountEquals(0)
    }

    // ── 设置里可见的开关 ───────────────────────────────────────────────────

    @Test fun settingsPageHasAVisibleGrowthSwitchThatPersists() {
        val model = appModel("settings")
        render { SettingsScreen(model, Navigator()) }

        compose.onNodeWithText("伙伴养成").performScrollTo().assertIsDisplayed()
        compose.onNodeWithText("停留时长、打开次数、摸头都不计入", substring = true).performScrollTo().assertIsDisplayed()
        assertTrue("默认开启", MallowGrowth.enabled(model.prefs))

        compose.onNodeWithText("伙伴养成").performClick()
        compose.waitForIdle()
        assertFalse("设置里的开关必须落盘", MallowGrowth.enabled(model.prefs))
        assertEquals("设置里的开关不得有确认步骤", null, model.prefs.getString(MallowGrowth.KEY, null))
    }

    // ── 减少动效单一真源：解锁的装扮不得另起一套动效开关 ───────────────────

    @Test fun bondOutfitsRespectTheSingleReduceMotionSource() {
        compose.mainClock.autoAdvance = false
        renderRaw {
            CompositionLocalProvider(LocalReduceMotion provides true) {
                MallowAvatar(96.dp, MallowState.IDLE, outfit = "moon-scarf")
            }
        }
        assertEquals("解锁装扮在减少动效下不得启动无限动画", 0, writesWhileAdvancing(1_000))
        assertEquals("第二段同样不得有写", 0, writesWhileAdvancing(1_000))

        renderRaw {
            CompositionLocalProvider(LocalReduceMotion provides false) {
                MallowAvatar(96.dp, MallowState.IDLE, outfit = "leaf-badge")
            }
        }
        assertTrue("动效开启时相位必须推进", writesWhileAdvancing(1_000) > 0)
    }

    @Test fun bondCodeDeclaresNoSecondMotionSwitch() {
        val root = listOf(
            java.io.File("src/main/java/app/marguerite/phone"),
            java.io.File("mobile/android/src/main/java/app/marguerite/phone"),
        ).first { it.isDirectory }
        listOf("ui/MallowScreen.kt", "ui/MallowGrowthCopy.kt", "MallowGrowth.kt").forEach { rel ->
            val code = stripKotlinComments(java.io.File(root, rel).readText(Charsets.UTF_8))
            assertFalse("$rel 不得自造第二个动效开关", code.contains("reduceMotion"))
            assertFalse("$rel 不得自造第二个动效开关", code.contains("ReduceMotion"))
        }
    }
}
