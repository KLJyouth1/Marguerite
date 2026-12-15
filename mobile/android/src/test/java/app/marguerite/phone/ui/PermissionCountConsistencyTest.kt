package app.marguerite.phone.ui

import android.content.Context
import app.marguerite.phone.capabilitySnapshot
import app.marguerite.phone.isGreen
import app.marguerite.phone.permSummary
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import java.io.File

/**
 * 权限计数的三处一致性（主会话裁决 2）。
 *
 * 授权中心渲染的行、Permissions.kt 的 `permSummary` 摘要、Profile / Onboarding 的文案项数
 * 必须同源 —— 都来自 `capabilitySnapshot` 的真实行数，谁也不许写死一个数字。
 * 写死数字的写法（"8 项系统能力"、把 total 钉成常量）会让这里的用例判红。
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class PermissionCountConsistencyTest {
    private val context: Context = RuntimeEnvironment.getApplication()
    private val repoRoot = File("../../").canonicalFile
    private val phoneDir = File(repoRoot, "mobile/android/src/main/java/app/marguerite/phone")

    private fun source(rel: String): String = File(phoneDir, rel).readText()

    /** 「${…total…} 项」：项数由快照的 total 插值而来。 */
    private val interpolatedCount = Regex("""\$\{[^}]*\btotal\b[^}]*\}\s*项""")

    private fun freshPrefs(): android.content.SharedPreferences =
        context.getSharedPreferences("count-consistency", Context.MODE_PRIVATE).also { it.edit().clear().commit() }

    @Test fun summaryTotalEqualsTheRealSnapshotRowCount() {
        val prefs = freshPrefs()
        val rows = capabilitySnapshot(context, prefs)
        val summary = permSummary(context, prefs)
        assertEquals("摘要总数必须等于快照行数", rows.size, summary.total)
        assertEquals("绿勾只数 GRANTED", rows.count { it.state.isGreen() }, summary.green)
        assertEquals("受限数与快照一致", rows.count { it.state == app.marguerite.phone.PermState.RESTRICTED }, summary.restricted)
        assertTrue("快照必须包含麦克风这一行", rows.any { it.key == "microphone" })
    }

    @Test fun permissionCenterNeverHardcodesACapabilityCount() {
        val center = source("ui/PermissionCenter.kt")
        assertFalse("授权中心的能力页不得写死「核对 N 项能力」", Regex("""核对\s*\d+\s*项能力""").containsMatchIn(center))
        assertTrue("授权中心的已授权计数必须用真实行数", center.contains("已授权 \$green / \${rows.size}"))
        assertFalse("授权中心不得在快照之外自己追加能力行", center.contains("+ microphoneCapabilityRow(context)"))
    }

    @Test fun profileAndOnboardingDeriveTheCountFromTheSnapshot() {
        val profile = source("ui/Profile.kt")
        val onboarding = source("ui/Onboarding.kt")
        assertFalse("Profile 不得写死项数", Regex("""\d+\s*项系统能力""").containsMatchIn(profile))
        assertTrue("Profile 的项数必须来自真实快照的 total", interpolatedCount.containsMatchIn(profile))
        assertFalse("Onboarding 不得写死项数", Regex("""等\s*\d+\s*项""").containsMatchIn(onboarding))
        assertTrue("Onboarding 的项数必须来自真实快照的 total", interpolatedCount.containsMatchIn(onboarding))
    }
}
