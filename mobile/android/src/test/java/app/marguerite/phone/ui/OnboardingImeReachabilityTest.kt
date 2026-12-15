package app.marguerite.phone.ui

import android.content.Context
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.ComposeView
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsNotDisplayed
import androidx.compose.ui.test.hasSetTextAction
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.dp
import androidx.core.graphics.Insets
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import app.marguerite.phone.AppModel
import app.marguerite.phone.KeyBridge
import app.marguerite.phone.MainActivity
import app.marguerite.phone.PrivateStore
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey

/**
 * 引导第 4 页在软键盘弹出时的可达性（模拟机取证缺陷 3）。
 *
 * 实测：键盘未收起时，相册行与「系统授权」链接不可见，按一次 BACK 收起键盘后才完整 ——
 * 也就是「内容被键盘挡住且无法到达」。这里把键盘真实地派发成 window insets，再钉住两件事：
 *  1. 夹具确实复现了遮挡（最后两行此刻不在视口里）；
 *  2. 每一行与「系统授权」链接都仍然能被滚到并完整显示。
 * 把页内容的滚动能力去掉，这里的用例会判红。
 *
 * 边界：这是 Robolectric + Compose 语义树上的可达性证据，**不是**真机 IME 验收。
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class OnboardingImeReachabilityTest {
    private class JceKeyBridge : KeyBridge {
        private val keys = linkedMapOf<String, SecretKey>()
        override fun getOrCreate(alias: String): SecretKey = keys.getOrPut(alias) {
            KeyGenerator.getInstance("AES").apply { init(256) }.generateKey()
        }
        override fun delete(alias: String) { keys.remove(alias) }
    }

    @get:Rule
    val compose = createAndroidComposeRule<MainActivity>()

    private var composeView: ComposeView? = null

    private fun model(name: String): AppModel {
        val context = RuntimeEnvironment.getApplication()
        val prefs = context.getSharedPreferences("onboarding-ime-$name-${System.nanoTime()}", Context.MODE_PRIVATE)
        prefs.edit().clear()
            .putString("theme", "light")
            .putString("userName", "验收用户")
            .putString("assistantName", "玛格丽特")
            .commit()
        return AppModel(prefs, PrivateStore(context, JceKeyBridge()))
    }

    private fun renderOnboarding(model: AppModel) {
        val activity = compose.activity
        activity.runOnUiThread {
            val view = ComposeView(activity)
            composeView = view
            activity.setContentView(view)
            view.setContent {
                val base = LocalDensity.current
                CompositionLocalProvider(LocalDensity provides Density(base.density, 1f)) {
                    MargueriteTheme("light") {
                        Box(Modifier.size(390.dp, 844.dp)) { Onboarding(model, activity, Navigator()) }
                    }
                }
            }
        }
        compose.waitForIdle()
    }

    /** 走真实入口翻到第 4 页：第 1 页必须先有称呼才能继续。 */
    private fun goToPermissionsPage() {
        compose.onNodeWithText("继续").performClick()
        compose.waitForIdle()
        compose.onNode(hasSetTextAction()).performTextInput("验收用户")
        compose.waitForIdle()
        repeat(3) {
            compose.onNodeWithText("继续").performClick()
            compose.waitForIdle()
        }
        compose.onNodeWithText("需要时再问我").assertExists()
    }

    private fun dispatchIme(heightDp: Int) {
        val view = composeView ?: error("尚未渲染任何 ComposeView")
        val density = compose.activity.resources.displayMetrics.density
        val insets = WindowInsetsCompat.Builder()
            .setVisible(WindowInsetsCompat.Type.ime(), true)
            .setInsets(WindowInsetsCompat.Type.ime(), Insets.of(0, 0, 0, (heightDp * density).toInt()))
            .build()
        compose.runOnUiThread { ViewCompat.dispatchApplyWindowInsets(view, insets) }
        compose.waitForIdle()
    }

    @Test fun keyboardVisibleKeepsEveryPermissionRowAndTheSystemGrantLinkReachable() {
        val model = model("page4")
        renderOnboarding(model)
        goToPermissionsPage()

        dispatchIme(heightDp = 300)

        // 夹具必须真的复现遮挡：键盘弹出后，最后两行不在视口里（这正是实测缺陷）。
        compose.onNodeWithText("相册").assertIsNotDisplayed()
        compose.onNodeWithText("系统授权", substring = true).assertIsNotDisplayed()

        // 每一行都仍能滚到并完整显示 —— 不允许出现「被挡住且无法到达」。
        listOf("通知", "日历", "通讯录", "短信", "相册").forEach { label ->
            compose.onNodeWithText(label).performScrollTo()
            compose.waitForIdle()
            compose.onNodeWithText(label).assertIsDisplayed()
        }
        val link = compose.onNodeWithText("系统授权", substring = true)
        link.performScrollTo()
        compose.waitForIdle()
        link.assertIsDisplayed()
    }
}
