package app.marguerite.phone.ui

import android.content.Context
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.assertHasClickAction
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.hasSetTextAction
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.dp
import app.marguerite.phone.AppModel
import app.marguerite.phone.KeyBridge
import app.marguerite.phone.MainActivity
import app.marguerite.phone.MemoryTags
import app.marguerite.phone.Message
import app.marguerite.phone.PrivateStore
import app.marguerite.phone.Status
import app.marguerite.phone.Step
import app.marguerite.phone.Task
import org.json.JSONArray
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
 * Task 1.14 TR-1.14.2 / 旧 work_mode 升级的 Compose 层验证。
 *
 * 视口由测试根节点精确约束，字体缩放通过 Compose Density 注入；断言使用语义节点的真实
 * 布局边界、滚动动作和点击动作。它能发现 Compose 测量溢出、主操作离屏/不可点击和旧数据
 * 入口断开，但**不是真机验收**：不覆盖物理屏幕裁切、真实系统字体设置、手势惯性、 IME
 * insets、无障碍服务或 GPU 渲染，也不把软件绘制像素等同于真机视觉效果。
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class Task114ResponsiveComposeTest {
    private class JceKeyBridge : KeyBridge {
        private val keys = linkedMapOf<String, SecretKey>()
        override fun getOrCreate(alias: String): SecretKey = keys.getOrPut(alias) {
            KeyGenerator.getInstance("AES").apply { init(256) }.generateKey()
        }
        override fun delete(alias: String) { keys.remove(alias) }
    }

    @get:Rule
    val compose = createAndroidComposeRule<MainActivity>()

    private var observedFontScale = 0f

    private data class Viewport(val widthDp: Int, val heightDp: Int, val fontScale: Float) {
        val label: String get() = "${widthDp}x${heightDp}dp/font-$fontScale"
    }

    private fun appModel(name: String): AppModel {
        val context = RuntimeEnvironment.getApplication()
        val prefs = context.getSharedPreferences("task114-responsive-$name-${System.nanoTime()}", Context.MODE_PRIVATE)
        prefs.edit().clear()
            .putBoolean("onboarded", true)
            .putString("theme", "light")
            .putString("userName", "验收用户")
            .putString("assistantName", "玛格丽特")
            .commit()
        return AppModel(prefs, PrivateStore(context, JceKeyBridge()))
    }

    private fun seedContent(model: AppModel) {
        model.addTask(Task(
            id = "responsive-task",
            title = "小屏也要能打开的旧项目任务",
            project = "旧官网项目",
            status = Status.DOING,
            due = 0L,
            steps = listOf(Step("旧步骤：核对项目与备注", false)),
            note = "旧备注：升级后仍应可查看",
            created = 1L,
        ))
        model.addMemory("旧记忆：五支柱升级后仍可检索", "事实")
        val session = model.newSession("旧项目会话")
        model.appendMessage(session.id, Message("user", "旧用户消息：不要丢失项目上下文", 2L))
        model.appendMessage(session.id, Message("assistant", "旧助手消息：任务、项目与会话都还在", 3L))
    }

    private fun setAppContent(model: AppModel, viewport: Viewport) {
        observedFontScale = 0f
        val activity = compose.activity
        activity.runOnUiThread {
            val composeView = androidx.compose.ui.platform.ComposeView(activity)
            activity.setContentView(composeView)
            composeView.setContent {
                val baseDensity = LocalDensity.current
                CompositionLocalProvider(
                    LocalDensity provides Density(baseDensity.density, viewport.fontScale),
                ) {
                    Box(
                        Modifier
                            .size(viewport.widthDp.dp, viewport.heightDp.dp)
                            .testTag("task114-viewport"),
                    ) {
                        MargueriteApp(model)
                        androidx.compose.runtime.SideEffect {
                            observedFontScale = viewport.fontScale
                        }
                    }
                }
            }
        }
        compose.waitForIdle()
        compose.runOnIdle { assertEquals("测试字体缩放未生效", viewport.fontScale, observedFontScale, 0.001f) }
    }

    private fun assertInsideViewport(
        matcher: androidx.compose.ui.test.SemanticsNodeInteraction,
        viewport: Viewport,
        label: String,
    ) {
        matcher.assertIsDisplayed()
        val root = compose.onNodeWithTag("task114-viewport").fetchSemanticsNode().boundsInWindow
        val bounds = matcher.fetchSemanticsNode().boundsInWindow
        val tolerance = 1.5f
        assertTrue(
            "$label 在 ${viewport.label} 下没有完整位于测试视口内：node=$bounds viewport=$root",
            bounds.width > 0f && bounds.height > 0f &&
                bounds.left >= root.left - tolerance && bounds.top >= root.top - tolerance &&
                bounds.right <= root.right + tolerance && bounds.bottom <= root.bottom + tolerance,
        )
    }

    private fun clickDock(label: String, viewport: Viewport) {
        val node = compose.onNodeWithContentDescription(label)
        assertInsideViewport(node, viewport, "底栏 $label")
        node.assertHasClickAction().performClick()
        compose.waitForIdle()
    }

    private fun verifyFivePillars(viewport: Viewport) {
        listOf("Today", "会话", "任务", "记忆", "Mallow").forEach { label ->
            assertInsideViewport(compose.onNodeWithContentDescription(label), viewport, "底栏 $label")
        }
        assertEquals(5, tabs.size)
        assertEquals(5, tabs.map { it.first::class }.distinct().size)
    }

    private fun verifyPrimaryDestinations(model: AppModel, viewport: Viewport) {
        setAppContent(model, viewport)
        verifyFivePillars(viewport)

        // Today：四个快捷入口位于首页滚动内容中，滚动后必须完整可见、可点。
        listOf("新建任务", "记一条", "加证据", "新会话").forEach { label ->
            compose.onNodeWithText(label).performScrollTo()
            assertInsideViewport(compose.onNodeWithText(label), viewport, "Today/$label")
            compose.onNodeWithText(label).assertHasClickAction()
        }

        clickDock("任务", viewport)
        compose.onNodeWithText("任务").assertIsDisplayed()
        assertInsideViewport(compose.onNodeWithContentDescription("新建任务"), viewport, "任务/新建任务")
        compose.onNodeWithText("旧项目任务", substring = true).performScrollTo()
        compose.onNodeWithText("旧项目任务", substring = true).assertIsDisplayed()

        clickDock("记忆", viewport)
        (MemoryTags + "置顶").forEach { tag ->
            compose.onNodeWithText(tag).performScrollTo()
            assertInsideViewport(compose.onNodeWithText(tag), viewport, "记忆文件夹/$tag")
        }
        compose.onNodeWithText("查看全部 1 条").performScrollTo()
        assertInsideViewport(compose.onNodeWithText("查看全部 1 条"), viewport, "记忆/查看全部")
        compose.onNodeWithText("查看全部 1 条").performClick()
        compose.waitForIdle()
        compose.onNodeWithText("旧记忆：五支柱升级后仍可检索").performScrollTo()
        assertInsideViewport(
            compose.onNodeWithText("旧记忆：五支柱升级后仍可检索"),
            viewport,
            "记忆/旧记忆正文",
        )
        compose.onNodeWithContentDescription("返回").performClick()
        compose.waitForIdle()

        clickDock("Mallow", viewport)
        compose.onNodeWithText("设置").performScrollTo()
        assertInsideViewport(compose.onNodeWithText("设置"), viewport, "Mallow/设置")
        compose.onNodeWithText("设置").performClick()
        compose.waitForIdle()
        compose.onNodeWithContentDescription("返回").assertIsDisplayed().performClick()
        compose.waitForIdle()
        verifyFivePillars(viewport)

        clickDock("会话", viewport)
        val input = compose.onNode(hasSetTextAction())
        input.performTextInput("响应式输入草稿")
        assertInsideViewport(input, viewport, "会话/输入框")
        assertInsideViewport(compose.onNodeWithContentDescription("添加"), viewport, "会话/添加")
        assertInsideViewport(compose.onNodeWithContentDescription("发送"), viewport, "会话/发送")
        assertInsideViewport(compose.onNodeWithContentDescription("会话管理，共 1 段"), viewport, "会话/管理")
        assertInsideViewport(compose.onNodeWithContentDescription("选择当前会话模型"), viewport, "会话/模型")
        assertInsideViewport(compose.onNodeWithContentDescription("设备状态：仅本机"), viewport, "会话/设备")
    }

    private fun verifyLegacyUpgrade(legacyMode: String, viewport: Viewport) {
        val context = RuntimeEnvironment.getApplication()
        val prefs = context.getSharedPreferences(
            "task114-legacy-$legacyMode-${System.nanoTime()}",
            Context.MODE_PRIVATE,
        )
        prefs.edit().clear()
            .putBoolean("onboarded", true)
            .putString("theme", "light")
            .putString("work_mode", legacyMode)
            .commit()
        val first = AppModel(prefs, PrivateStore(context, JceKeyBridge()))
        seedContent(first)

        // 旧会话 JSON 没有 model 字段；移除新字段后再由新 AppModel 解析，模拟跨版本重启。
        val sessions = JSONArray(prefs.getString("sessions", "[]"))
        for (i in 0 until sessions.length()) sessions.getJSONObject(i).remove("model")
        assertTrue(prefs.edit().putString("sessions", sessions.toString()).commit())

        val restarted = AppModel(prefs, PrivateStore(context, JceKeyBridge()))
        assertEquals(legacyMode, restarted.prefs.getString("work_mode", null))
        assertEquals(1, restarted.tasks.size)
        assertEquals("旧官网项目", restarted.tasks.single().project)
        assertEquals(listOf("旧用户消息：不要丢失项目上下文", "旧助手消息：任务、项目与会话都还在"), restarted.sessions.single().messages.map { it.text })

        setAppContent(restarted, viewport)
        verifyFivePillars(viewport)

        clickDock("任务", viewport)
        compose.onNodeWithText("小屏也要能打开的旧项目任务").performClick()
        compose.waitForIdle()
        compose.onNodeWithText("旧官网项目").performScrollTo()
        assertInsideViewport(compose.onNodeWithText("旧官网项目"), viewport, "旧任务项目/$legacyMode")
        compose.onNodeWithText("旧步骤：核对项目与备注").performScrollTo()
        assertInsideViewport(
            compose.onNodeWithText("旧步骤：核对项目与备注"),
            viewport,
            "旧任务步骤/$legacyMode",
        )
        compose.onNodeWithText("旧备注：升级后仍应可查看").performScrollTo()
        assertInsideViewport(
            compose.onNodeWithText("旧备注：升级后仍应可查看"),
            viewport,
            "旧任务备注/$legacyMode",
        )
        // 种子任务是「进行中」，主按钮按 TaskDetailScreen 的状态分支应为「标记完成」。
        compose.onNodeWithText("标记完成").performScrollTo()
        assertInsideViewport(compose.onNodeWithText("标记完成"), viewport, "旧任务主操作/$legacyMode")
        compose.onNodeWithContentDescription("返回").performClick()
        compose.waitForIdle()

        clickDock("会话", viewport)
        compose.waitUntil(timeoutMillis = 5_000) {
            runCatching { compose.onNodeWithText("旧助手消息：任务、项目与会话都还在").assertIsDisplayed() }.isSuccess
        }
        assertInsideViewport(
            compose.onNodeWithText("旧助手消息：任务、项目与会话都还在"),
            viewport,
            "旧会话最后一条消息/$legacyMode",
        )
        val input = compose.onNode(hasSetTextAction())
        assertInsideViewport(input, viewport, "旧会话输入框/$legacyMode")
        input.performTextInput("升级后仍可输入")

        clickDock("记忆", viewport)
        compose.onNodeWithText("查看全部 1 条").performScrollTo()
        compose.onNodeWithText("查看全部 1 条").performClick()
        compose.waitForIdle()
        compose.onNodeWithText("旧记忆：五支柱升级后仍可检索").performScrollTo().assertIsDisplayed()
        compose.onNodeWithContentDescription("返回").performClick()
        compose.waitForIdle()

        clickDock("Mallow", viewport)
        compose.onNodeWithText("设置").performScrollTo().assertIsDisplayed()

        // 会话管理弹窗放在最后检查：Robolectric 的 BottomSheet 退出动画/返回分发
        // 不作为本任务的导航验收代理；这里只验证旧会话确实进入管理列表。
        clickDock("会话", viewport)
        compose.onNodeWithContentDescription("会话管理，共 1 段").performClick()
        compose.waitForIdle()
        compose.onNodeWithText("共 1 段 · 置顶 0 段").assertIsDisplayed()
        compose.onAllNodesWithText("旧项目会话").assertCountEquals(2)
        assertEquals(legacyMode, restarted.prefs.getString("work_mode", null))
    }

    @Test fun width320Font1PrimaryContentAndActionsRemainReachable() {
        val model = appModel("320-font1").also(::seedContent)
        verifyPrimaryDestinations(model, Viewport(320, 640, 1f))
    }

    @Test fun width390Font1PrimaryContentAndActionsRemainReachable() {
        val model = appModel("390-font1").also(::seedContent)
        verifyPrimaryDestinations(model, Viewport(390, 844, 1f))
    }

    @Test fun landscape640x360Font1PrimaryContentAndActionsRemainReachable() {
        val model = appModel("landscape-font1").also(::seedContent)
        verifyPrimaryDestinations(model, Viewport(640, 360, 1f))
    }

    @Test fun width320Font2PrimaryContentAndActionsRemainReachable() {
        val model = appModel("320-font2").also(::seedContent)
        verifyPrimaryDestinations(model, Viewport(320, 640, 2f))
    }

    @Test fun width390Font2PrimaryContentAndActionsRemainReachable() {
        val model = appModel("390-font2").also(::seedContent)
        verifyPrimaryDestinations(model, Viewport(390, 844, 2f))
    }

    @Test fun landscape640x360Font2PrimaryContentAndActionsRemainReachable() {
        val model = appModel("landscape-font2").also(::seedContent)
        verifyPrimaryDestinations(model, Viewport(640, 360, 2f))
    }

    @Test fun legacyOfficeWorkModeRestartKeepsPillarsProjectsTasksSessionsAndMemory() {
        verifyLegacyUpgrade("office", Viewport(320, 640, 2f))
    }

    @Test fun legacyVideoWorkModeRestartKeepsPillarsProjectsTasksSessionsAndMemory() {
        verifyLegacyUpgrade("video", Viewport(320, 640, 2f))
    }

    @Test fun legacyCodingWorkModeRestartKeepsPillarsProjectsTasksSessionsAndMemory() {
        verifyLegacyUpgrade("coding", Viewport(320, 640, 2f))
    }
}
