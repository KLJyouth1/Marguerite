package app.marguerite.phone.ui

import android.content.Context
import androidx.compose.runtime.Composable
import androidx.compose.ui.platform.ComposeView
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import app.marguerite.phone.AppModel
import app.marguerite.phone.KeyBridge
import app.marguerite.phone.MainActivity
import app.marguerite.phone.PermState
import app.marguerite.phone.PrivateStore
import app.marguerite.phone.manualGrants
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import java.io.File
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey

/**
 * 「手动开启」页的项数来源（Task 3.6）。
 *
 * 这一页的项数只能来自 [manualGrants] 的真实行数。写死「核对 N 项手动授权」会让文案与真实
 * 行数一起漂移（能力页上一轮已把同类写死数字去掉）。查询没完成时 rows 还是空列表，此时报 0
 * 同样是把空列表当结论 —— 所以占位文案不带数字，计数只在真实行数到手后由 `rows.size` 渲染。
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class ManualGrantCountConsistencyTest {
    private class JceKeyBridge : KeyBridge {
        private val keys = linkedMapOf<String, SecretKey>()
        override fun getOrCreate(alias: String): SecretKey = keys.getOrPut(alias) {
            KeyGenerator.getInstance("AES").apply { init(256) }.generateKey()
        }
        override fun delete(alias: String) { keys.remove(alias) }
    }

    @get:Rule
    val compose = createAndroidComposeRule<MainActivity>()

    private val repoRoot = File("../../").canonicalFile
    private val center: String =
        File(repoRoot, "mobile/android/src/main/java/app/marguerite/phone/ui/PermissionCenter.kt").readText()

    private fun render(content: @Composable () -> Unit) {
        val activity = compose.activity
        activity.runOnUiThread {
            val view = ComposeView(activity)
            activity.setContentView(view)
            view.setContent { MargueriteTheme(theme = "light") { content() } }
        }
        compose.waitForIdle()
    }

    @Test fun manualTabNeverHardcodesTheNumberOfManualGrants() {
        assertFalse(
            "手动开启页不得写死「核对 N 项手动授权」",
            Regex("""核对\s*\d+\s*项手动授权""").containsMatchIn(center),
        )
        assertTrue(
            "手动开启页的计数必须用真实行数",
            center.contains("已开启 \$green / \${rows.size}"),
        )
        assertTrue(
            "占位文案在查询完成前不得带数字（rows 为空时报 0 就是把空列表当结论）",
            center.contains("正在向系统核对手动授权的状态…"),
        )
    }

    @Test fun manualTabTotalComesFromTheRealSnapshotRows() {
        val activity = compose.activity
        val prefs = activity.getSharedPreferences("manual-count-${System.nanoTime()}", Context.MODE_PRIVATE)
        val model = AppModel(prefs, PrivateStore(activity, JceKeyBridge()))
        render { PermissionCenterScreen(model, Navigator()) }
        compose.onNodeWithText("手动开启").performScrollTo().performClick()

        val rows = manualGrants(activity)
        val expected = "已开启 ${rows.count { it.state == PermState.GRANTED }} / ${rows.size}"
        compose.waitUntil(timeoutMillis = 15_000) {
            compose.onAllNodesWithText(expected).fetchSemanticsNodes().isNotEmpty()
        }
        assertEquals(
            "页面必须正好渲染一行来自真实快照行数的计数",
            1,
            compose.onAllNodesWithText(expected).fetchSemanticsNodes().size,
        )
    }
}
