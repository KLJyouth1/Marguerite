package app.marguerite.phone.ui

import android.content.Context
import android.content.Intent
import androidx.compose.runtime.Composable
import androidx.compose.ui.platform.ComposeView
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import app.marguerite.phone.AccountIdentity
import app.marguerite.phone.AppModel
import app.marguerite.phone.CloudFailure
import app.marguerite.phone.CloudPhase
import app.marguerite.phone.CloudStatus
import app.marguerite.phone.KeyBridge
import app.marguerite.phone.MainActivity
import app.marguerite.phone.OfficialAccount
import app.marguerite.phone.PrivateStore
import org.junit.Assert.assertEquals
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
 * 官网外跳的文案边界（Task 1.7）。
 *
 * 购买与开通留在官网（支付链路在 Web），所以外跳能力一条都不能少；但文案必须说清两件事：
 *  1. 「Pro 与权益」只说「在官网开通与查看价格；已开通的权益以账户页为准」，不得暗示应用内可管理权益；
 *  2. 每一个外跳入口都要在点击前或提示里写明会打开浏览器，不得让人以为在应用内完成。
 * 把文案改回「档位、价格与开通状态」或去掉浏览器说明，这里的用例会判红。
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class OfficialSiteJumpCopyTest {
    private class JceKeyBridge : KeyBridge {
        private val keys = linkedMapOf<String, SecretKey>()
        override fun getOrCreate(alias: String): SecretKey = keys.getOrPut(alias) {
            KeyGenerator.getInstance("AES").apply { init(256) }.generateKey()
        }
        override fun delete(alias: String) { keys.remove(alias) }
    }

    @get:Rule
    val compose = createAndroidComposeRule<MainActivity>()

    private val site = OfficialAccount.SITE
    private val repoRoot = File("../../").canonicalFile

    private fun source(rel: String): String =
        File(repoRoot, "mobile/android/src/main/java/app/marguerite/phone/$rel").readText()

    private fun render(content: @Composable () -> Unit) {
        val activity = compose.activity
        activity.runOnUiThread {
            val view = ComposeView(activity)
            activity.setContentView(view)
            view.setContent { MargueriteTheme(theme = "light") { content() } }
        }
        compose.waitForIdle()
    }

    private fun marketModel(): AppModel {
        val activity = compose.activity
        val prefs = activity.getSharedPreferences("site-jump-${System.nanoTime()}", Context.MODE_PRIVATE)
        return AppModel(prefs, PrivateStore(activity, JceKeyBridge()))
    }

    private fun renderAccount(
        status: CloudStatus,
        onOpenWebsite: (String) -> Unit,
        onSelectOrg: (String) -> Unit = {},
    ) {
        render {
            AccountCenterContent(
                status = status,
                legacy = LegacyDeviceUi(),
                desktopPaired = false,
                desktopNeedsReauth = false,
                desktopLastSyncMs = 0L,
                desktopNotice = "",
                site = site,
                onLogin = { _, _ -> true },
                onLogout = {},
                onRefreshEntitlement = {},
                onRefreshSession = {},
                onRepair = {},
                onSelectOrg = onSelectOrg,
                onLegacyForget = {},
                onOpenWebsite = onOpenWebsite,
                onOpenPairing = {},
            )
        }
    }

    private fun assertTextAbsent(text: String, substring: Boolean = false) {
        val nodes = compose.onAllNodesWithText(text, substring = substring).fetchSemanticsNodes()
        assertTrue("不应再出现「$text」", nodes.isEmpty())
    }

    @Test fun proRowStatesTheWebsiteBoundaryInsteadOfImplyingInAppManagement() {
        val model = marketModel()
        render { MarketScreen(model, Navigator()) }
        compose.onNodeWithText("Pro 与权益").assertExists()
        compose.onNodeWithText("在官网开通与查看价格；已开通的权益以账户页为准").assertExists()
        assertTextAbsent("档位、价格与开通状态")
        compose.onNodeWithText("这三项都会用浏览器打开官网页面；应用内不办理开通，也不展示价格。").assertExists()
        compose.onNodeWithText("在浏览器打开商城页面").assertExists()
        assertTextAbsent("打开商城页面")
    }

    @Test fun everyOfficialJumpStillOpensTheBrowserAndSaysSo() {
        val model = marketModel()
        val nav = Navigator()
        render { MarketScreen(model, nav) }
        listOf(
            "在浏览器打开商城页面" to "$site/market.html",
            "Pro 与权益" to "$site/pro.html",
            "生态" to "$site/ecosystem.html",
            "下载桌面端" to "$site/download.html",
        ).forEach { (label, url) ->
            compose.onNodeWithText(label).performScrollTo().performClick()
            compose.runOnIdle {
                val intent = shadowOf(compose.activity).nextStartedActivity
                assertEquals("外跳能力不得被删掉：$label", Intent.ACTION_VIEW, intent?.action)
                assertEquals("外跳目标不得漂移：$label", url, intent?.dataString)
            }
        }
        assertEquals("跳转后的提示必须点明浏览器", "已在浏览器打开", nav.snack)
    }

    @Test fun accountWebsiteEntriesAnnounceTheBrowserAndKeepTheirTargets() {
        val opened = mutableListOf<String>()
        renderAccount(
            status = CloudStatus(phase = CloudPhase.LOCAL_ONLY, failure = CloudFailure.EMAIL_NOT_VERIFIED),
            onOpenWebsite = opened::add,
        )
        compose.onNodeWithText("这两项会用浏览器打开官网页面；应用内不办理注册与找回密码。").assertExists()
        compose.onNodeWithText("在浏览器打开官网完成邮箱验证").performScrollTo().assertExists()
        assertTextAbsent("打开官网完成邮箱验证")

        compose.onNodeWithText("注册新账户").performScrollTo().performClick()
        compose.onNodeWithText("忘记密码（官网）").performScrollTo().performClick()
        compose.onNodeWithText("在浏览器打开官网完成邮箱验证").performScrollTo().performClick()
        assertEquals(
            listOf("$site/account/?mode=register", "$site/account/", "$site/account/"),
            opened,
        )
    }

    @Test fun manageAccountEntryAnnouncesTheBrowser() {
        val opened = mutableListOf<String>()
        renderAccount(
            status = CloudStatus(phase = CloudPhase.ONLINE, identity = AccountIdentity("user-1", "user@example.test")),
            onOpenWebsite = opened::add,
        )
        compose.onNodeWithText("在浏览器管理官网账户与登录会话").performScrollTo().assertExists()
        assertTextAbsent("在官网管理账户与登录会话")
        compose.onNodeWithText("在浏览器管理官网账户与登录会话").performScrollTo().performClick()
        assertEquals(listOf("$site/account/"), opened)
    }

    @Test fun everyOfficialJumpLineInPagesKeepsItsBrowserHint() {
        // 源码层兜底：Pages.kt 里每个 openUrl 调用行都必须带「浏览器」字样，
        // 免得以后新加一个外跳入口又写成「在应用内完成」。账户页那四处由上面的渲染用例钉住。
        val jumpLines = source("ui/Pages.kt").lines().filter { it.contains("openUrl(context") }
        assertEquals("Pages.kt 里应当正好有四个官网外跳入口", 4, jumpLines.size)
        jumpLines.forEach { line ->
            assertTrue("外跳入口的文案/提示必须写明浏览器：$line", line.contains("浏览器"))
        }
    }
}
