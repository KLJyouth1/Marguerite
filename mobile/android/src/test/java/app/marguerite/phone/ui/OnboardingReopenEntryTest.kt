package app.marguerite.phone.ui

import android.content.Context
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.ComposeView
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.hasSetTextAction
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTextClearance
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.dp
import app.marguerite.phone.AppModel
import app.marguerite.phone.KeyBridge
import app.marguerite.phone.MainActivity
import app.marguerite.phone.PrivateStore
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
 * 设置页「重新查看引导」入口（2026-12-14 · 上一轮引导改造唯一没做完的一条）。
 *
 * 判据对着真实渲染出来的界面与真实落盘的偏好判，不对着源码字面判：
 *  - 设置页必须有可见入口与一句大白话副文案；
 *  - 点它之后「已完成」必须变回未完成**并且落盘**（重启后引导仍会重新出现）；
 *  - 重开后必须带着已填的称呼 / 助理名 / 方向回来，而不是清空重来；
 *  - 重开后再跳过也不许丢数据，也不许把草稿写进去。
 *
 * 变异对照：去掉这行入口、只改内存不落盘、重开时清空已填答案，对应用例都必须判红。
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class OnboardingReopenEntryTest {
    private class JceKeyBridge : KeyBridge {
        private val keys = linkedMapOf<String, SecretKey>()
        override fun getOrCreate(alias: String): SecretKey = keys.getOrPut(alias) {
            KeyGenerator.getInstance("AES").apply { init(256) }.generateKey()
        }
        override fun delete(alias: String) { keys.remove(alias) }
    }

    @get:Rule
    val compose = createAndroidComposeRule<MainActivity>()

    private val savedName = "阿树"
    private val savedAssistant = "雏菊"
    private val savedPurposes = setOf("研究调研")

    /** 已经走完引导、答案都已落盘的用户。 */
    private fun onboardedModel(tag: String): AppModel {
        val context = RuntimeEnvironment.getApplication()
        val prefs = context.getSharedPreferences("onboarding-reopen-$tag-${System.nanoTime()}", Context.MODE_PRIVATE)
        prefs.edit().clear()
            .putBoolean("onboarded", true)
            .putString("theme", "light")
            .putString("userName", savedName)
            .putString("assistantName", savedAssistant)
            .putStringSet("purposes", savedPurposes)
            .commit()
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

    /** 走真实入口：底栏 Mallow → 设置 → 重新查看引导。 */
    private fun openSettingsAndTapReopen() {
        compose.onNodeWithContentDescription("Mallow").performClick()
        compose.waitForIdle()
        compose.onNodeWithText("设置").performScrollTo().performClick()
        compose.waitForIdle()
        compose.onNodeWithText("重新查看引导").performScrollTo().performClick()
        compose.waitForIdle()
    }

    @Test fun settingsShowsTheReopenEntryAndClickingItPersistsNotOnboarded() {
        val model = onboardedModel("entry")
        render { SettingsScreen(model, Navigator()) }

        // 入口在设置页的滚动内容里：先滚到它，再判「可见」——判的是用户真的看得到、点得到。
        compose.onNodeWithText("重新查看引导").performScrollTo()
        compose.waitForIdle()
        compose.onNodeWithText("重新查看引导").assertIsDisplayed()
        compose.onNodeWithText("跳过之后也能回来补").assertIsDisplayed()

        compose.onNodeWithText("重新查看引导").performClick()
        compose.waitForIdle()

        assertFalse("点入口后必须回到未完成", model.onboarded)
        assertFalse("未完成必须落盘", model.prefs.getBoolean("onboarded", true))
        val restarted = AppModel(model.prefs, model.vault)
        assertFalse("重启后仍必须是未完成（引导会重新出现）", restarted.onboarded)
        assertEquals("重开不得丢称呼", savedName, restarted.userName)
        assertEquals("重开不得丢助理名", savedAssistant, restarted.assistantName)
        assertEquals("重开不得丢方向", savedPurposes, restarted.purposes)
    }

    @Test fun reopenedGuideComesBackWithTheSavedAnswers() {
        val model = onboardedModel("answers")
        render { MargueriteApp(model) }
        openSettingsAndTapReopen()

        assertFalse("点入口后引导必须重新出现", model.onboarded)
        compose.onNodeWithText("跳过").assertIsDisplayed()
        compose.onNodeWithText(onboardingProgressLabel(1, ONBOARDING_STEPS)).assertIsDisplayed()
        compose.onNodeWithText("你好，我是$savedAssistant").assertIsDisplayed()

        // 第 2 步：称呼输入框必须带着已填答案回来，而不是空的。
        compose.onNodeWithText("继续").performClick()
        compose.waitForIdle()
        val field = compose.onNode(hasSetTextAction()).fetchSemanticsNode()
        assertEquals(
            "重开后称呼必须带着已填答案回来",
            savedName,
            field.config[SemanticsProperties.EditableText]?.text,
        )

        // 末页：起始提示词必须由已填的称呼与方向推出来。
        repeat(ONBOARDING_STEPS - 2) {
            compose.onNodeWithText("继续").performClick()
            compose.waitForIdle()
        }
        compose.onNodeWithText("准备好了，$savedName。").assertIsDisplayed()
        compose.onNodeWithText(onboardingStarterPrompt(savedName, savedPurposes)).assertIsDisplayed()
    }

    @Test fun skippingTheReopenedGuideKeepsTheSavedAnswers() {
        val model = onboardedModel("skip")
        render { MargueriteApp(model) }
        openSettingsAndTapReopen()

        compose.onNodeWithText("继续").performClick()
        compose.waitForIdle()
        compose.onNode(hasSetTextAction()).performTextClearance()
        compose.onNode(hasSetTextAction()).performTextInput("草稿里的新名字")
        compose.waitForIdle()
        compose.onNodeWithText("跳过").performClick()
        compose.waitForIdle()

        assertTrue("重开后再跳过必须回到已完成", model.onboarded)
        assertEquals("再跳过不得把草稿写进去", savedName, model.userName)
        assertEquals("再跳过不得改助理名", savedAssistant, model.assistantName)
        assertEquals("再跳过不得改方向", savedPurposes, model.purposes)
        val restarted = AppModel(model.prefs, model.vault)
        assertTrue("再跳过必须落盘为已完成", restarted.onboarded)
        assertEquals("再跳过不得丢称呼", savedName, restarted.userName)
        assertEquals("再跳过不得丢助理名", savedAssistant, restarted.assistantName)
        assertEquals("再跳过不得丢方向", savedPurposes, restarted.purposes)
    }
}
