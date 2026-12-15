package app.marguerite.phone.ui

import android.Manifest
import android.content.Context
import android.content.pm.PackageManager
import androidx.core.content.ContextCompat
import app.marguerite.phone.CapAction
import app.marguerite.phone.PermLedger
import app.marguerite.phone.PermState
import app.marguerite.phone.capabilitySnapshot
import app.marguerite.phone.isGreen
import app.marguerite.phone.microphoneCapabilityRow
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import java.io.File

/**
 * 权限中心的麦克风一行（Task 3.5）。
 *
 * 纪律与另外 8 项能力同源：状态只来自 ContextCompat.checkSelfPermission 的现问现答
 * （[microphoneCapabilityRow] 走 [app.marguerite.phone.PermProbe.runtime]），
 * 所以这条用例直接拿系统读数对账 —— 未授权时不可能是 GRANTED，也就不可能画绿勾；
 * 把状态写死成 GRANTED 的假绿实现会让 [microphoneStateTracksTheRealSystemReadback] 判红。
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class PermissionCenterMicrophoneTest {
    private val app: android.app.Application = RuntimeEnvironment.getApplication()
    private val context: Context = app
    private val repoRoot = File("../../").canonicalFile

    private fun freshPrefs(): android.content.SharedPreferences =
        context.getSharedPreferences("mic-row-test", Context.MODE_PRIVATE).also { it.edit().clear().commit() }

    private fun centerSource(): String =
        File(repoRoot, "mobile/android/src/main/java/app/marguerite/phone/ui/PermissionCenter.kt").readText()

    @Test fun microphoneStateTracksTheRealSystemReadback() {
        context.getSharedPreferences("marguerite", Context.MODE_PRIVATE).edit().clear().commit()
        shadowOf(app).denyPermissions(Manifest.permission.RECORD_AUDIO)
        val denied = microphoneCapabilityRow(context)
        val systemSaysGranted = ContextCompat.checkSelfPermission(context, Manifest.permission.RECORD_AUDIO) ==
            PackageManager.PERMISSION_GRANTED
        assertFalse("夹具必须真的处于未授权", systemSaysGranted)
        assertEquals("未授权时不得是已授权（假绿）", PermState.NOT_ASKED, denied.state)
        assertFalse("未授权时不得计入绿勾", denied.state.isGreen())

        shadowOf(app).grantPermissions(Manifest.permission.RECORD_AUDIO)
        val granted = microphoneCapabilityRow(context)
        val systemSaysGrantedNow = ContextCompat.checkSelfPermission(context, Manifest.permission.RECORD_AUDIO) ==
            PackageManager.PERMISSION_GRANTED
        assertTrue("夹具必须真的处于已授权", systemSaysGrantedNow)
        assertEquals("真实回读为已授权时才是已授权", PermState.GRANTED, granted.state)
        assertTrue(granted.state.isGreen())
    }

    @Test fun microphoneUsesTheSameFiveStateSemanticsAsTheOtherCapabilities() {
        context.getSharedPreferences("marguerite", Context.MODE_PRIVATE).edit().clear().commit()
        shadowOf(app).denyPermissions(Manifest.permission.RECORD_AUDIO)
        // 申请过又被拒、且系统不再弹框 → 永久拒绝（与日历/通讯录同一套记账分界）。
        PermLedger.markRequested(context, Manifest.permission.RECORD_AUDIO)
        assertEquals(PermState.PERMANENTLY_DENIED, microphoneCapabilityRow(context).state)
        context.getSharedPreferences("marguerite", Context.MODE_PRIVATE).edit().clear().commit()
    }

    @Test fun microphoneRowIsRealDeclaredAndCarriesARequestEntry() {
        shadowOf(app).denyPermissions(Manifest.permission.RECORD_AUDIO)
        val row = microphoneCapabilityRow(context)
        assertEquals("microphone", row.key)
        assertTrue("清单必须真的声明 RECORD_AUDIO", row.declared)
        assertTrue("必须有系统弹框申请入口", CapAction.REQUEST in row.actions)
        assertTrue("未实现的能力必须如实标注", row.readout.any { it.contains("未实现") })
        // 申请入口必须真的把 RECORD_AUDIO 交给系统，而不是弹一个空请求。
        assertTrue(
            "申请入口必须把麦克风映射到 RECORD_AUDIO",
            centerSource().contains("\"microphone\" -> arrayOf(Manifest.permission.RECORD_AUDIO)"),
        )
        val manifest = File(repoRoot, "mobile/android/src/main/AndroidManifest.xml").readText()
        assertTrue("清单必须声明 RECORD_AUDIO", manifest.contains("android.permission.RECORD_AUDIO"))
    }

    @Test fun microphoneRowLivesInTheSingleSnapshotSource() {
        // 麦克风必须在 capabilitySnapshot 里（permSummary 的总数与授权中心同源），UI 不再自己追加一行。
        val rows = capabilitySnapshot(context, freshPrefs())
        assertEquals("快照里必须正好有一行麦克风", 1, rows.count { it.key == "microphone" })
        val source = centerSource()
        assertFalse(
            "授权中心不得在快照之外自己追加能力行（会与 permSummary 的总数漂移）",
            source.contains("+ microphoneCapabilityRow(context)"),
        )
        assertTrue(
            "授权中心必须直接渲染快照行",
            source.contains("rows = capabilitySnapshot(context, prefs, data.first, data.second, data.third)"),
        )
    }
}
