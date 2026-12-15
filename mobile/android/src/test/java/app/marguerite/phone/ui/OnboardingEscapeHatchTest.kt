package app.marguerite.phone.ui

import android.content.Context
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.ComposeView
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.hasSetTextAction
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.dp
import app.marguerite.phone.AppModel
import app.marguerite.phone.KeyBridge
import app.marguerite.phone.MainActivity
import app.marguerite.phone.PrivateStore
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey

/**
 * 首开引导的逃生舱与首次成功（2026-12-14）。
 *
 * 判据对着真实渲染出来的引导页判，不对着源码字面判：
 *  - 第 1 步就有清晰可见的「跳过」，每一步都能跳过；跳过后进主界面且不写入任何编造数据；
 *  - 姓名留空也能走完，界面不显示编造的名字；
 *  - 每一步都给出「第 N 步 / 共 M 步」+ 剩余量级；
 *  - 结束（含跳过）后落到起始提示词，跳过时是中性默认；
 *  - 首屏给一句诚实预期。
 *
 * 去掉顶栏的「跳过」、把姓名改回必填、去掉进度文案、去掉起始提示词，对应用例会判红。
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class OnboardingEscapeHatchTest {
    private class JceKeyBridge : KeyBridge {
        private val keys = linkedMapOf<String, SecretKey>()
        override fun getOrCreate(alias: String): SecretKey = keys.getOrPut(alias) {
            KeyGenerator.getInstance("AES").apply { init(256) }.generateKey()
        }
        override fun delete(alias: String) { keys.remove(alias) }
    }

    @get:Rule
    val compose = createAndroidComposeRule<MainActivity>()

    private fun freshModel(tag: String): AppModel {
        val context = RuntimeEnvironment.getApplication()
        val prefs = context.getSharedPreferences("onboarding-escape-$tag-${System.nanoTime()}", Context.MODE_PRIVATE)
        prefs.edit().clear().putString("theme", "light").commit()
        return AppModel(prefs, PrivateStore(context, JceKeyBridge()))
    }

    private fun render(content: @Composable () -> Unit) {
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
        compose.waitForIdle()
    }

    private fun advance() {
        compose.onNodeWithText("继续").performClick()
        compose.waitForIdle()
    }

    @Test fun firstStepAlreadyShowsSkip() {
        val model = freshModel("first")
        val nav = Navigator()
        val activity = compose.activity
        render { Onboarding(model, activity, nav) }
        compose.onNodeWithText("跳过").assertIsDisplayed()
        compose.onNodeWithText(ONBOARDING_HONEST_NOTE).assertIsDisplayed()
    }

    @Test fun everyStepKeepsSkipVisible() {
        val model = freshModel("every")
        val nav = Navigator()
        val activity = compose.activity
        render { Onboarding(model, activity, nav) }
        repeat(ONBOARDING_STEPS) { page ->
            compose.onNodeWithText("跳过").assertIsDisplayed()
            if (page < ONBOARDING_STEPS - 1) advance()
        }
    }

    @Test fun everyStepShowsStepCountAndRemainingMagnitude() {
        val model = freshModel("progress")
        val nav = Navigator()
        val activity = compose.activity
        render { Onboarding(model, activity, nav) }
        repeat(ONBOARDING_STEPS) { page ->
            compose.onNodeWithText(onboardingProgressLabel(page + 1, ONBOARDING_STEPS)).assertIsDisplayed()
            if (page < ONBOARDING_STEPS - 1) advance()
        }
    }

    @Test fun skippingEntersTheAppWithNeutralDefaultsAndLandsOnTheNeutralStarter() {
        val model = freshModel("skip")
        val nav = Navigator()
        val activity = compose.activity
        render { Onboarding(model, activity, nav) }
        advance()
        compose.onNode(hasSetTextAction()).performTextInput("草稿里的名字")
        compose.waitForIdle()
        compose.onNodeWithText("跳过").performClick()
        compose.waitForIdle()

        assertTrue("跳过必须直接进入主界面", model.onboarded)
        assertEquals("跳过不得把草稿里的名字写进去", "", model.userName)
        assertEquals("跳过不得写入任何方向", emptySet<String>(), model.purposes)
        assertEquals("助理名保持中性默认", "玛格丽特", model.assistantName)
        assertNull("跳过不得弹授权框", shadowOf(compose.activity).lastRequestedPermission)
        assertEquals("跳过必须落到中性起始提示词", onboardingLandingNotice("", emptySet()), nav.snack)
        assertTrue("落到的那句必须带中性默认", nav.snack.contains(ONBOARDING_NEUTRAL_STARTER))

        val restored = AppModel(model.prefs, model.vault)
        assertTrue("跳过必须落盘为已完成", restored.onboarded)
        assertEquals("落盘也不得出现编造的名字", "", restored.userName)
    }

    @Test fun blankNameStillCompletesAndShowsNoFabricatedName() {
        val model = freshModel("blank")
        val nav = Navigator()
        val activity = compose.activity
        render { Onboarding(model, activity, nav) }
        repeat(ONBOARDING_STEPS - 1) { advance() }

        compose.onNodeWithText("准备好了，你。").assertIsDisplayed()
        compose.onNodeWithText(ONBOARDING_NEUTRAL_STARTER).assertIsDisplayed()
        compose.onNodeWithText("开始使用").performClick()
        compose.waitForIdle()

        assertTrue("留空姓名也必须能完成", model.onboarded)
        assertEquals("留空就是留空，不得编造名字", "", model.userName)
        assertEquals("末页必须落到中性起始提示词", onboardingLandingNotice("", emptySet()), nav.snack)
    }

    @Test fun finishingLandsOnAStarterThatMatchesWhatWasFilled() {
        val model = freshModel("finish")
        val nav = Navigator()
        val activity = compose.activity
        render { Onboarding(model, activity, nav) }
        advance()
        compose.onNode(hasSetTextAction()).performTextInput("阿树")
        compose.waitForIdle()
        advance()
        advance()
        compose.onNodeWithText("研究调研").performClick()
        compose.waitForIdle()
        advance()
        advance()

        val expected = onboardingStarterPrompt("阿树", setOf("研究调研"))
        compose.onNodeWithText(expected).assertIsDisplayed()
        compose.onNodeWithText("准备好了，阿树。").assertIsDisplayed()
        compose.onNodeWithText("开始使用").performClick()
        compose.waitForIdle()

        assertTrue(model.onboarded)
        assertEquals("阿树", model.userName)
        assertEquals(setOf("研究调研"), model.purposes)
        assertEquals("起始提示词必须与已填信息一致", onboardingLandingNotice("阿树", setOf("研究调研")), nav.snack)
    }

    @Test fun skippingFromTheGuideLandsInTheMainUi() {
        val model = freshModel("app")
        render { MargueriteApp(model) }
        compose.onNodeWithText("跳过").performClick()
        compose.waitForIdle()

        assertTrue("跳过必须直接进入主界面", model.onboarded)
        compose.onNodeWithText("跳过").assertDoesNotExist()
        compose.onNodeWithContentDescription("Today").assertExists()
    }
}
