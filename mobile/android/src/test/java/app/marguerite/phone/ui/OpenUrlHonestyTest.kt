package app.marguerite.phone.ui

import android.content.ActivityNotFoundException
import android.content.Context
import android.content.ContextWrapper
import android.content.Intent
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.platform.ComposeView
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.test.filterToOne
import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import app.marguerite.phone.AppModel
import app.marguerite.phone.KeyBridge
import app.marguerite.phone.MainActivity
import app.marguerite.phone.OfficialAccount
import app.marguerite.phone.PrivateStore
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import java.io.File
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey

/**
 * 外跳的诚实性（Task 3.7）。
 *
 * `openUrl` 本来就返回成功与否，所以每一个调用点都必须按真实返回值分支：
 *  1. 打不开时给出失败提示与可执行的下一步（手动访问该 URL），**绝不允许**提示成功；
 *  2. 成功时提示保持诚实（只说「已在浏览器打开」，不做更绝对的断言），外跳能力与目标一个都不许少。
 * 把任何一处改回「忽略返回值 + 无条件成功提示」，这里的用例会判红。
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class OpenUrlHonestyTest {
    private class JceKeyBridge : KeyBridge {
        private val keys = linkedMapOf<String, SecretKey>()
        override fun getOrCreate(alias: String): SecretKey = keys.getOrPut(alias) {
            KeyGenerator.getInstance("AES").apply { init(256) }.generateKey()
        }
        override fun delete(alias: String) { keys.remove(alias) }
    }

    /** 本机没有任何应用能接 ACTION_VIEW：startActivity 抛 ActivityNotFoundException，与真机无浏览器同构。 */
    private class NoBrowserContext(base: Context) : ContextWrapper(base) {
        override fun startActivity(intent: Intent) { throw ActivityNotFoundException("本机没有浏览器") }
    }

    @get:Rule
    val compose = createAndroidComposeRule<MainActivity>()

    private val site = OfficialAccount.SITE
    private val repoRoot = File("../../").canonicalFile

    private fun render(content: @Composable () -> Unit) {
        val activity = compose.activity
        activity.runOnUiThread {
            val view = ComposeView(activity)
            activity.setContentView(view)
            view.setContent { MargueriteTheme(theme = "light") { content() } }
        }
        compose.waitForIdle()
    }

    /** 同一个页面，但 LocalContext 换成「任何外跳都打不开」的壳。 */
    private fun renderWithoutBrowser(content: @Composable () -> Unit) {
        val activity = compose.activity
        val noBrowser = NoBrowserContext(activity)
        activity.runOnUiThread {
            val view = ComposeView(activity)
            activity.setContentView(view)
            view.setContent {
                MargueriteTheme(theme = "light") {
                    CompositionLocalProvider(LocalContext provides noBrowser) { content() }
                }
            }
        }
        compose.waitForIdle()
    }

    /** 夹具必须在组合之外建好：构造期间写状态会让 Compose 运行时判红。 */
    private fun newModel(): AppModel {
        val activity = compose.activity
        val prefs = activity.getSharedPreferences("open-url-honesty-${System.nanoTime()}", Context.MODE_PRIVATE)
        return AppModel(prefs, PrivateStore(activity, JceKeyBridge()))
    }

    private val marketEntries = listOf(
        "在浏览器打开商城页面" to "$site/market.html",
        "Pro 与权益" to "$site/pro.html",
        "生态" to "$site/ecosystem.html",
        "下载桌面端" to "$site/download.html",
    )

    @Test fun pagesJumpsStateTheFailureAndTheManualUrlWhenNoBrowserCanOpenIt() {
        val model = newModel()
        val nav = Navigator()
        renderWithoutBrowser { MarketScreen(model, nav) }
        marketEntries.forEach { (label, url) ->
            compose.onNodeWithText(label).performScrollTo().performClick()
            compose.waitForIdle()
            assertEquals(
                "打不开时必须提示失败并给出可执行的下一步：$label",
                "无法打开浏览器；请手动访问 $url",
                nav.snack,
            )
            assertTrue("打不开时绝不允许出现成功提示：$label", !nav.snack.contains("已在浏览器打开"))
            compose.runOnIdle {
                assertNull("打不开时不得真的发出外跳：$label", shadowOf(compose.activity).nextStartedActivity)
            }
        }
    }

    @Test fun pagesJumpsStillOpenTheBrowserWithUnchangedTargetsWhenOneIsAvailable() {
        val model = newModel()
        val nav = Navigator()
        render { MarketScreen(model, nav) }
        marketEntries.forEach { (label, url) ->
            compose.onNodeWithText(label).performScrollTo().performClick()
            compose.runOnIdle {
                val intent = shadowOf(compose.activity).nextStartedActivity
                assertEquals("外跳能力不得被删掉：$label", Intent.ACTION_VIEW, intent?.action)
                assertEquals("外跳目标不得漂移：$label", url, intent?.dataString)
            }
        }
        assertEquals("成功提示必须保持诚实", "已在浏览器打开", nav.snack)
        assertTrue("成功路径不得出现失败提示", !nav.snack.contains("无法打开浏览器"))
    }

    @Test fun aboutWebsiteLinkStatesTheFailureInsteadOfSilentlyDoingNothing() {
        val model = newModel()
        val nav = Navigator()
        renderWithoutBrowser { AboutScreen(model, nav) }
        compose.onAllNodesWithText(site).filterToOne(hasClickAction()).performScrollTo().performClick()
        compose.waitForIdle()
        assertEquals(
            "关于页官网链接打不开时必须提示失败并给出可执行的下一步",
            "无法打开浏览器；请手动访问 $site",
            nav.snack,
        )
    }

    @Test fun everyOpenUrlCallSiteBranchesOnTheRealResult() {
        val mainDir = File(repoRoot, "mobile/android/src/main/java/app/marguerite/phone")
        val callSites = mutableListOf<Triple<String, Int, String>>()
        mainDir.walkTopDown().filter { it.isFile && it.extension == "kt" }.forEach { file ->
            file.readLines().forEachIndexed { index, line ->
                if (line.contains("openUrl(") && !line.contains("fun openUrl(")) {
                    callSites += Triple(file.name, index + 1, line)
                }
            }
        }
        assertEquals("外跳入口一个都不能少：商城四项 + 账户页一处 + 关于页一处", 6, callSites.size)
        callSites.forEach { (name, line, text) ->
            assertTrue("$name:$line 必须按 openUrl 的真实返回值分支：$text", text.contains("if (!openUrl("))
            assertTrue(
                "$name:$line 失败时必须写出可执行的下一步：$text",
                text.contains("无法打开浏览器") && text.contains("请手动访问"),
            )
            if (text.contains("已在浏览器打开")) {
                assertTrue("$name:$line 成功提示只许出现在失败分支之后：$text", text.contains("else"))
            }
        }
    }
}
