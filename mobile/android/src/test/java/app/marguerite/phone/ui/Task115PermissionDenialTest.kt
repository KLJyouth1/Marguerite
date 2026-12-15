package app.marguerite.phone.ui

import android.app.Activity
import app.marguerite.phone.MainActivity
import android.content.Context
import android.content.Intent
import android.Manifest
import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import app.marguerite.phone.AppModel
import app.marguerite.phone.KeyBridge
import app.marguerite.phone.PrivateStore
import app.marguerite.phone.Life
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey

/** Task 1.15 / REQ-APP-05: 不预申请；拒绝不等于授权，也不阻断本地事务。 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class Task115PermissionDenialTest {
    private class JceKeyBridge : KeyBridge {
        private val keys = linkedMapOf<String, SecretKey>()
        override fun getOrCreate(alias: String): SecretKey = keys.getOrPut(alias) {
            KeyGenerator.getInstance("AES").apply { init(256) }.generateKey()
        }
        override fun delete(alias: String) { keys.remove(alias) }
    }

    @get:Rule
    val compose = createAndroidComposeRule<MainActivity>()

    private fun appModel(): AppModel {
        val context = RuntimeEnvironment.getApplication()
        val prefs = context.getSharedPreferences("task115-permission-denial", Context.MODE_PRIVATE)
        prefs.edit().clear().putBoolean("onboarded", true).commit()
        return AppModel(prefs, PrivateStore(context, JceKeyBridge()))
    }

    @Test fun calendarDenialLeavesOtherLocalFeaturesUsableAndNeverClaimsGranted() {
        val context = RuntimeEnvironment.getApplication()
        // 宿主 MainActivity 只作为 Compose 容器；避免共享 "marguerite" 状态让它叠加仪式/启动动画。
        context.getSharedPreferences("marguerite", Context.MODE_PRIVATE)
            .edit().putBoolean("onboarded", true).putBoolean("ritual_seen_v1", true).commit()
        val model = appModel()
        val nav = Navigator().apply { go(Route.Life) }
        compose.activity.runOnUiThread {
            val view = androidx.compose.ui.platform.ComposeView(compose.activity)
            compose.activity.setContentView(view)
            view.setContent { MargueriteTheme("light") { LifeScreen(model, nav) } }
        }
        compose.waitForIdle()

        assertNull("进入生活渠道不应提前弹任何运行时权限", shadowOf(compose.activity).lastRequestedPermission)
        compose.onNodeWithText("读取结果只在本机展示、不进网络请求；你粘进对话的那条会发出；随时可收回").assertExists()

        compose.onAllNodesWithText("授权")[0].performClick()
        compose.waitForIdle()
        val request = shadowOf(compose.activity).lastRequestedPermission
        assertEquals(listOf(Manifest.permission.READ_CALENDAR), request.requestedPermissions.toList())

        val dispatched = compose.activity.activityResultRegistry.dispatchResult(
            request.requestCode,
            Activity.RESULT_CANCELED,
            Intent(),
        )
        assertTrue("测试必须把拒绝结果送进真实 ActivityResultRegistry", dispatched)

        assertFalse(Life.granted(context, Manifest.permission.READ_CALENDAR))
        compose.onAllNodesWithText("已授权").assertCountEquals(0)

        model.addMemory("权限被拒后仍可保存", "事实")
        val session = model.newSession("权限被拒后的本地会话")
        assertEquals(1, model.memories.count { it.text == "权限被拒后仍可保存" })
        assertEquals(session.id, model.sessions.first().id)

        val restored = AppModel(model.prefs, model.vault)
        assertEquals(1, restored.memories.count { it.text == "权限被拒后仍可保存" })
        assertEquals("权限被拒后的本地会话", restored.sessions.first().title)
    }
}
