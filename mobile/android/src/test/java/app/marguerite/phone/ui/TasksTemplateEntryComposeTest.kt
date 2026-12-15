package app.marguerite.phone.ui

import android.content.Context
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import app.marguerite.phone.AppModel
import app.marguerite.phone.KeyBridge
import app.marguerite.phone.MainActivity
import app.marguerite.phone.PrivateStore
import app.marguerite.phone.Status
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey

/**
 * S6 任务页接线：模板入口存在且默认收起；点开后四个模板的五段式齐全；
 * 每条任务都带本机执行结果；批量排提醒入口在定时任务区。
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class TasksTemplateEntryComposeTest {
    private class JceKeyBridge : KeyBridge {
        private val keys = linkedMapOf<String, SecretKey>()
        override fun getOrCreate(alias: String): SecretKey = keys.getOrPut(alias) {
            KeyGenerator.getInstance("AES").apply { init(256) }.generateKey()
        }
        override fun delete(alias: String) { keys.remove(alias) }
    }

    @get:Rule
    val compose = createAndroidComposeRule<MainActivity>()

    private fun appModel(name: String): AppModel {
        val context = RuntimeEnvironment.getApplication()
        val prefs = context.getSharedPreferences("s6-templates-$name", Context.MODE_PRIVATE)
        prefs.edit().clear().putBoolean("onboarded", true).putString("theme", "light").commit()
        return AppModel(prefs, PrivateStore(context, JceKeyBridge()))
    }

    private fun render(content: @androidx.compose.runtime.Composable () -> Unit) {
        val activity = compose.activity
        activity.runOnUiThread {
            val view = androidx.compose.ui.platform.ComposeView(activity)
            activity.setContentView(view)
            view.setContent { MargueriteTheme(theme = "light", content = content) }
        }
        compose.waitForIdle()
    }

    @Test fun templateEntryExistsCollapsedAndOpensFiveSectionCards() {
        val model = appModel("entry")
        val nav = Navigator()
        render { TasksScreen(model, nav) }

        compose.onNodeWithContentDescription("定时任务模板").assertIsDisplayed()
        // 默认收起：不得改动既有首屏布局，也不渲染任何模板卡。
        compose.onNodeWithText("今日邮件速览").assertDoesNotExist()

        compose.onNodeWithContentDescription("定时任务模板").performClick()
        compose.waitForIdle()

        reminderTemplates.forEach { template -> compose.onNodeWithText(template.title).assertExists() }
        assertEquals(4, compose.onAllNodesWithText("用途").fetchSemanticsNodes().size)
        assertEquals(4, compose.onAllNodesWithText("触发周期").fetchSemanticsNodes().size)
        assertEquals(4, compose.onAllNodesWithText("会发生什么").fetchSemanticsNodes().size)
        assertEquals(4, compose.onAllNodesWithText("怎么改或删").fetchSemanticsNodes().size)
        compose.onNodeWithText("把 4 个模板都排上").assertExists()
        compose.onNodeWithContentDescription("收起定时任务模板").assertExists()
    }

    @Test fun everyTaskRowCarriesItsLocalExecutionState() {
        val model = appModel("state")
        val due = System.currentTimeMillis() + 3_600_000L
        val raw = JSONObject()
            .put("id", "s6-state-task")
            .put("title", "带提醒时刻的任务")
            .put("project", "")
            .put("status", Status.TODO)
            .put("due", due)
            .put("steps", JSONArray())
            .put("note", "")
            .put("created", 1L)
            .put("reminded", false)
        model.prefs.edit().putString("tasks", JSONArray().put(raw).toString()).commit()
        val restored = AppModel(model.prefs, model.vault)
        val nav = Navigator()
        render { TasksScreen(restored, nav) }

        // 设了时刻但没拿到系统排期回执 → 待你确认；不得显示成「已完成」或「已跳过」。
        compose.onNodeWithText("待你确认").assertExists()
        compose.onNodeWithText("已完成").assertDoesNotExist()
        compose.onNodeWithText("已跳过").assertDoesNotExist()
        // 执行结果一览必须真的画在页面上，且未知单独成桶。
        compose.onNodeWithText(executionOverviewLine(listOf(ExecutionState.AwaitingConfirmation))).assertExists()
        // 批量排提醒入口在定时任务区，条数如实。
        compose.onNodeWithText("批量排本机提醒（1 条）").assertExists()
    }
}
