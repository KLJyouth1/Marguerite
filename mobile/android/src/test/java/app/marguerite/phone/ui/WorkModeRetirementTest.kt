package app.marguerite.phone.ui

import android.content.Context
import android.graphics.Bitmap
import android.graphics.Canvas
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.assertIsDisplayed
import app.marguerite.phone.AppModel
import app.marguerite.phone.Brain
import app.marguerite.phone.KeyBridge
import app.marguerite.phone.ModelSelection
import app.marguerite.phone.ModelSource
import app.marguerite.phone.PrivateStore
import app.marguerite.phone.ChatModelMessage
import app.marguerite.phone.TurnOutcome
import app.marguerite.phone.TurnRequest
import app.marguerite.phone.MainActivity
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import org.json.JSONArray
import org.json.JSONObject
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey

/**
 * Task 1.14 剩余边界：APP 不恢复桌面工作台模式。
 *
 * 旧版本写在 SharedPreferences 里的 work_mode 可以继续留在原处（不借迁移删用户数据），
 * 但不能再进入主题、底栏、首页或会话回复。这里刻意不引用 WorkMode：实现删除模式规格后，
 * 同一组升级行为断言仍应原样成立。
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class WorkModeRetirementTest {
    private class JceKeyBridge : KeyBridge {
        private val keys = linkedMapOf<String, SecretKey>()
        override fun getOrCreate(alias: String): SecretKey = keys.getOrPut(alias) {
            KeyGenerator.getInstance("AES").apply { init(256) }.generateKey()
        }
        override fun delete(alias: String) { keys.remove(alias) }
    }

    @get:Rule
    val compose = createAndroidComposeRule<MainActivity>()

    private fun appModel(name: String, legacyWorkMode: String?): AppModel {
        val context = RuntimeEnvironment.getApplication()
        val prefs = context.getSharedPreferences("work-mode-retirement-$name", Context.MODE_PRIVATE)
        prefs.edit().clear()
            .putBoolean("onboarded", true)
            .putString("theme", "light")
            .apply { if (legacyWorkMode != null) putString("work_mode", legacyWorkMode) }
            .commit()
        return AppModel(prefs, PrivateStore(context, JceKeyBridge()))
    }

    @Test fun dockHasExactlyFivePillarsAndNoModeDestinations() {
        assertEquals(
            listOf("Today", "会话", "任务", "记忆", "Mallow"),
            tabs.map { it.third },
        )
        assertEquals(5, tabs.map { it.first::class }.distinct().size)
    }

    @Test fun everyLegacyModeValueLeavesDockInNeutralBrandColors() {
        listOf("office", "video", "coding").forEach { legacyMode ->
            val model = appModel("dock-$legacyMode", legacyMode)
            val activity = compose.activity
            activity.runOnUiThread {
                val view = androidx.compose.ui.platform.ComposeView(activity)
                activity.setContentView(view)
                view.setContent { MargueriteApp(model) }
            }
            compose.waitForIdle()
            compose.onNodeWithContentDescription("Today").assertIsDisplayed()

            val view = activity.window.decorView
            check(view.width > 0 && view.height > 0) { "Compose 视图尚未完成布局：${view.width}x${view.height}" }
            val bitmap = Bitmap.createBitmap(view.width, view.height, Bitmap.Config.ARGB_8888)
            activity.runOnUiThread {
                // 软件绘制确保 Robolectric 下也执行 Compose 显示列表，不依赖截图 API 的窗口重绘。
                view.setLayerType(android.view.View.LAYER_TYPE_SOFTWARE, null)
                view.draw(Canvas(bitmap))
            }
            val pixels = IntArray(bitmap.width * bitmap.height)
            bitmap.getPixels(pixels, 0, bitmap.width, 0, 0, bitmap.width, bitmap.height)
            val brandBlue = BrandBlue.toArgb()
            val legacyAccents = listOf(0xFF96562A, 0xFFB26A12, 0xFF0E8F6B)
                .map { it.toInt() }
            assertTrue(
                "旧 $legacyMode 偏好不应把 APP 强调色染成工作台模式色；期望存在 BrandBlue=" +
                    "#${Integer.toHexString(brandBlue)}，实际颜色=" +
                    pixels.distinct().sortedByDescending { color -> pixels.count { it == color } }
                        .take(16).map { Integer.toHexString(it) },
                pixels.any { it == brandBlue } && pixels.none { it in legacyAccents },
            )
        }
    }

    @Test fun legacyOfficePreferenceDoesNotChangeLocalRuleReply() = runBlocking {
        val model = appModel("reply", "office")
        val session = model.newSession("旧模式升级会话")
        val request = TurnRequest(
            session = session,
            userText = "你好",
            history = listOf(ChatModelMessage("user", "你好")),
            selection = ModelSelection(ModelSource.LOCAL_RULE),
            ownerUserId = "local",
            requestId = "legacy-work-mode-reply",
        )

        val outcome = model.modelRouter.run(request)
        assertTrue(outcome is TurnOutcome.Local)
        val actual = (outcome as TurnOutcome.Local).reply
        assertEquals(Brain.respond(model, "你好"), actual)
        assertEquals("office", model.prefs.getString("work_mode", null))
    }

    @Test fun rawLegacyTasksAndSessionsJsonUpgradeWithoutRewritingFieldsOrWorkMode() {
        val context = RuntimeEnvironment.getApplication()
        val prefs = context.getSharedPreferences("work-mode-retirement-raw-json", Context.MODE_PRIVATE)
        prefs.edit().clear().putBoolean("onboarded", true).putString("theme", "light").commit()

        val rawTasks = JSONArray()
            .put(JSONObject()
                .put("id", "raw-legacy-task")
                .put("title", "原始旧 JSON 任务")
                .put("project", "旧官网项目")
                .put("status", "进行中")
                .put("due", 123456789L)
                .put("steps", JSONArray().put(JSONObject().put("text", "原始步骤甲").put("done", true)))
                .put("note", "原始备注：保留")
                .put("created", 11L))
            .put(JSONObject()
                .put("id", "raw-projectless-task")
                .put("title", "无项目旧任务")
                .put("status", "待办")
                .put("due", 0L)
                .put("steps", JSONArray())
                .put("note", "第二条备注")
                .put("created", 12L))
        val rawSessions = JSONArray().put(JSONObject()
            .put("id", "raw-legacy-session")
            .put("title", "无 model 字段的旧会话")
            .put("updated", 22L)
            .put("messages", JSONArray()
                .put(JSONObject().put("role", "user").put("text", "旧用户消息").put("time", 20L))
                .put(JSONObject().put("role", "assistant").put("text", "旧助手消息").put("time", 21L))))
        val rawTasksJson = rawTasks.toString()
        val rawSessionsJson = rawSessions.toString()
        assertTrue(prefs.edit()
            .putString("work_mode", "video")
            .putString("tasks", rawTasksJson)
            .putString("sessions", rawSessionsJson)
            .commit())

        val first = AppModel(prefs, PrivateStore(context, JceKeyBridge()))
        assertRawLegacyData(first)
        assertEquals(rawTasksJson, prefs.getString("tasks", null))
        assertEquals(rawSessionsJson, prefs.getString("sessions", null))
        val restarted = AppModel(prefs, PrivateStore(context, JceKeyBridge()))
        assertRawLegacyData(restarted)
        assertEquals(rawTasksJson, prefs.getString("tasks", null))
        assertEquals(rawSessionsJson, prefs.getString("sessions", null))
        assertEquals("video", prefs.getString("work_mode", null))
        assertEquals("video", restarted.prefs.getString("work_mode", null))
    }

    private fun assertRawLegacyData(model: AppModel) {
        assertEquals(2, model.tasks.size)
        val withProject = model.tasks.single { it.id == "raw-legacy-task" }
        assertEquals("原始旧 JSON 任务", withProject.title)
        assertEquals("旧官网项目", withProject.project)
        assertEquals("进行中", withProject.status)
        assertEquals(123456789L, withProject.due)
        assertEquals("原始备注：保留", withProject.note)
        assertEquals(11L, withProject.created)
        assertEquals(1, withProject.steps.size)
        assertEquals("原始步骤甲", withProject.steps.single().text)
        assertTrue(withProject.steps.single().done)
        val withoutProject = model.tasks.single { it.id == "raw-projectless-task" }
        assertEquals("", withoutProject.project)
        assertEquals("第二条备注", withoutProject.note)

        val session = model.sessions.single()
        assertEquals("raw-legacy-session", session.id)
        assertEquals("无 model 字段的旧会话", session.title)
        assertEquals(22L, session.updated)
        assertEquals(listOf("旧用户消息", "旧助手消息"), session.messages.map { it.text })
        assertEquals(listOf("user", "assistant"), session.messages.map { it.role })
        assertEquals(ModelSource.LOCAL_RULE, session.modelSelection.source)
        assertEquals("", model.localStorageWarning)
    }

    @Test fun retiringModeDoesNotEraseLegacyTaskProjectOrSessionOnRestart() {
        val model = appModel("data-upgrade", "video")
        model.addTask(app.marguerite.phone.Task(
            id = "legacy-task",
            title = "旧模式留下的任务",
            project = "旧项目",
            status = app.marguerite.phone.Status.DOING,
            due = 0L,
            steps = listOf(app.marguerite.phone.Step("保留步骤", false)),
            note = "保留备注",
            created = 1L,
        ))
        val session = model.newSession("旧项目会话")
        model.appendMessage(session.id, app.marguerite.phone.Message("user", "不要删除这段历史", 2L))

        val restarted = AppModel(
            model.prefs,
            PrivateStore(RuntimeEnvironment.getApplication(), JceKeyBridge()),
        )
        val task = restarted.tasks.single()
        assertEquals("旧模式留下的任务", task.title)
        assertEquals("旧项目", task.project)
        assertEquals("保留备注", task.note)
        assertEquals("保留步骤", task.steps.single().text)
        val restoredSession = restarted.sessions.single()
        assertEquals("旧项目会话", restoredSession.title)
        assertEquals("不要删除这段历史", restoredSession.messages.single().text)
        assertEquals("video", restarted.prefs.getString("work_mode", null))
    }
}
