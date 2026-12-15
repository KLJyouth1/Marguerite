package app.marguerite.phone.ui

import android.content.Context
import androidx.compose.ui.test.assert
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.hasScrollAction
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import app.marguerite.phone.AppModel
import app.marguerite.phone.KeyBridge
import app.marguerite.phone.PrivateStore
import app.marguerite.phone.MainActivity
import app.marguerite.phone.Status
import app.marguerite.phone.Trust
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey

/** Task 1.14 子页面返回与筛选条的可组合语义；不替代真机手势、窄屏和字体检查。 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class Task114NavigationComposeTest {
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
        val prefs = context.getSharedPreferences("task114-nav-$name", Context.MODE_PRIVATE)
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

    @Test fun evidenceScreenHasWorkingVisibleBackButton() {
        val model = appModel("evidence-back")
        val nav = Navigator().apply { go(Route.Evidence) }
        render { EvidenceScreen(model, nav) }

        compose.onNodeWithContentDescription("返回").assertIsDisplayed().performClick()
        compose.waitForIdle()
        assertEquals(Route.Home, nav.current)
        assertFalse(nav.pop())
    }

    @Test fun evidenceTrustFiltersKeepAllChipsAndExposeScrollAction() {
        val model = appModel("evidence-filters")
        val nav = Navigator()
        render { EvidenceScreen(model, nav) }

        compose.onNodeWithTag("evidence-trust-filters").assert(hasScrollAction())
        compose.onNodeWithText("全部 0").assertExists()
        Trust.all.forEach { trust -> compose.onNodeWithText("$trust 0").assertExists() }
    }

    @Test fun taskStatusFiltersKeepAllChipsAndExposeScrollAction() {
        val model = appModel("task-filters")
        val nav = Navigator()
        render { TasksScreen(model, nav) }

        compose.onNodeWithTag("task-status-filters").assert(hasScrollAction())
        compose.onNodeWithText("全部 0").assertExists()
        Status.all.forEach { status -> compose.onNodeWithText("$status 0").assertExists() }
    }

    @Test fun connectionsNotificationOpensPairingWithWorkingBackToChat() {
        val model = appModel("notification-connections-ui")
        render {
            MargueriteApp(model, openTarget = "connections", openGeneration = 1)
        }

        compose.onNodeWithText("桌面配对").assertIsDisplayed()
        compose.onNodeWithContentDescription("返回").assertIsDisplayed().performClick()
        compose.waitForIdle()
        compose.onNodeWithContentDescription("选择当前会话模型").assertIsDisplayed()
        compose.onNodeWithContentDescription("Today").assertIsDisplayed()
    }

    @Test fun unknownNotificationTargetStaysHomeAndShowsHonestSnackbar() {
        val model = appModel("notification-unknown-ui")
        render {
            MargueriteApp(model, openTarget = "not-a-route", openGeneration = 1)
        }

        compose.waitUntil(timeoutMillis = 5_000) {
            runCatching {
                compose.onNodeWithText("无法打开这条通知的目标页面").assertExists()
            }.isSuccess
        }
        compose.onNodeWithContentDescription("Today").assertIsDisplayed()
        compose.onNodeWithText("桌面配对").assertDoesNotExist()
    }

    @Test fun legacyTaskProjectNoteAndStepsRemainReachableFromTaskList() {
        val model = appModel("legacy-task-ui")
        val raw = JSONObject()
            .put("id", "ui-legacy-task")
            .put("title", "旧项目里的可点击任务")
            .put("project", "旧项目可到达")
            .put("status", Status.DOING)
            .put("due", 0L)
            .put("steps", JSONArray().put(JSONObject().put("text", "旧步骤仍可见").put("done", false)))
            .put("note", "旧备注仍可见")
            .put("created", 1L)
        model.prefs.edit().putString("tasks", JSONArray().put(raw).toString()).commit()
        val restored = AppModel(model.prefs, model.vault)
        assertEquals(1, restored.tasks.single().steps.size)
        assertEquals("旧步骤仍可见", restored.tasks.single().steps.single().text)
        render { MargueriteApp(restored, openTarget = "tasks", openGeneration = 1) }
        compose.onNodeWithText("旧项目里的可点击任务").performClick()
        compose.waitForIdle()
        compose.onNodeWithText("旧项目可到达").assertIsDisplayed()
        compose.onNodeWithText("旧步骤仍可见").performScrollTo().assertIsDisplayed()
        compose.onNodeWithText("旧备注仍可见").performScrollTo().assertIsDisplayed()
        compose.onNodeWithContentDescription("返回").performClick()
        compose.waitForIdle()
        compose.onNodeWithText("旧项目里的可点击任务").assertIsDisplayed()
    }
}
