package app.marguerite.phone

import android.content.Context
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTextInput
import app.marguerite.phone.ui.AccountCenterContent
import app.marguerite.phone.ui.LegacyDeviceUi
import app.marguerite.phone.ui.MargueriteTheme
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey

/**
 * 设备绑定/权益激活必须全应用内完成：旧设备码激活已退役，
 * 任何 UI 路径都不得再把用户送到官网批准设备，也不得再产生新的激活令牌。
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class LegacyActivationRetirementTest {
    private companion object {
        const val SITE = "https://account.example.test"
        const val LEGACY_RECORD_KEY = "account"
    }

    private class RecordingKeyBridge : KeyBridge {
        val keys = linkedMapOf<String, SecretKey>()
        val requested = mutableListOf<String>()
        val deleted = mutableListOf<String>()
        override fun getOrCreate(alias: String): SecretKey {
            requested += alias
            return keys.getOrPut(alias) { KeyGenerator.getInstance("AES").apply { init(256) }.generateKey() }
        }
        override fun delete(alias: String) {
            deleted += alias
            keys.remove(alias)
        }
    }

    @get:Rule
    val compose = createAndroidComposeRule<MainActivity>()

    @Before fun clearSealedPrefs() {
        // Robolectric 在同一类里复用同一个 application context；固定的生产偏好文件名
        // 必须在用例之间清空，否则会读到上一个用例留下的密封记录。
        sealedPrefs().edit().clear().commit()
    }

    private fun context(): Context = RuntimeEnvironment.getApplication()
    private fun sealedPrefs() = context().getSharedPreferences("sealed", Context.MODE_PRIVATE)
    private fun prefs(name: String) = context().getSharedPreferences(name, Context.MODE_PRIVATE)

    private fun render(content: @androidx.compose.runtime.Composable () -> Unit) {
        val activity = compose.activity
        activity.runOnUiThread {
            val view = androidx.compose.ui.platform.ComposeView(activity)
            activity.setContentView(view)
            view.setContent { MargueriteTheme(theme = "light") { content() } }
        }
        compose.waitForIdle()
    }

    private fun legacyRecordJson(): String = JSONObject()
        .put("site", SITE)
        .put("access", "legacy_activation_token_must_not_survive_migration")
        .put("device_code", "legacy-device-code")
        .put("user_code", "LEGACY1")
        .put("deadline", 1L)
        .toString()

    private fun authPayload(): JSONObject = JSONObject()
        .put("access_token", "mt_access_after_migration")
        .put("refresh_token", "mt_refresh_after_migration")
        .put("access_expires_at_ms", System.currentTimeMillis() + 1_800_000)
        .put("refresh_expires_at_ms", System.currentTimeMillis() + 86_400_000)
        .put("user", JSONObject().put("id", "user-migration").put("email", "migrate@example.test"))
        .put("memberships", org.json.JSONArray().put(JSONObject()
            .put("org_id", "org-1")
            .put("role", "owner")
            .put("org_name", "迁移测试组织")
            .put("org_kind", "organization")))

    @Test fun legacyTokenStateRendersNoWebsiteApprovalEntryAndOffersInAppLoginMigration() {
        val opened = mutableListOf<String>()
        render {
            AccountCenterContent(
                status = CloudStatus(phase = CloudPhase.LOCAL_ONLY),
                legacy = LegacyDeviceUi(hasLegacyAccess = true),
                desktopPaired = false,
                desktopNeedsReauth = false,
                desktopLastSyncMs = 0L,
                desktopNotice = "",
                site = SITE,
                onLogin = { _, _ -> true },
                onLogout = {},
                onRefreshEntitlement = {},
                onRefreshSession = {},
                onRepair = {},
                onSelectOrg = {},
                onLegacyForget = {},
                onOpenWebsite = { opened += it },
                onOpenPairing = {},
            )
        }

        compose.onNodeWithText("在官网批准此设备（用户主动打开）").assertDoesNotExist()
        compose.onAllNodesWithText("批准", substring = true).assertCountEquals(0)
        compose.onAllNodesWithText("申请旧设备码授权").assertCountEquals(0)
        compose.onAllNodesWithText("领取旧设备权益").assertCountEquals(0)
        compose.onAllNodesWithText("刷新旧设备权益").assertCountEquals(0)
        compose.onNodeWithTag("legacy-migrate").performScrollTo().assertIsDisplayed()

        compose.onNodeWithTag("legacy-migrate").performClick()
        compose.onNodeWithTag("account-email").performScrollTo().assertIsDisplayed()
        compose.runOnIdle { assertTrue("迁移入口不得打开任何官网页面", opened.isEmpty()) }
    }

    @Test fun legacyTokenNeverRendersAuthorizedOrOnlineState() {
        render {
            AccountCenterContent(
                status = CloudStatus(phase = CloudPhase.LOCAL_ONLY),
                legacy = LegacyDeviceUi(hasLegacyAccess = true),
                desktopPaired = false,
                desktopNeedsReauth = false,
                desktopLastSyncMs = 0L,
                desktopNotice = "",
                site = SITE,
                onLogin = { _, _ -> true },
                onLogout = {},
                onRefreshEntitlement = {},
                onRefreshSession = {},
                onRepair = {},
                onSelectOrg = {},
                onLegacyForget = {},
                onOpenWebsite = {},
                onOpenPairing = {},
            )
        }

        compose.onNodeWithText("本机模式").assertExists()
        compose.onNodeWithText("旧激活记录待迁移").performScrollTo().assertExists()
        compose.onAllNodesWithText("已授权", substring = true).assertCountEquals(0)
        compose.onNodeWithText("官网在线").assertDoesNotExist()
    }

    @Test fun inAppLoginMigrationClearsLegacyActivationAndKeepsLocalBusinessData() {
        val bridge = RecordingKeyBridge()
        val vault = PrivateStore(context(), bridge)
        val business = prefs("legacy-migration-business")
        val expected = mapOf(
            "sessions" to """[{"id":"s1","title":"本地会话"}]""",
            "tasks" to """[{"id":"t1","title":"本地任务"}]""",
            "memories" to """[{"id":"m1","text":"本地记忆"}]""",
            "evidence" to """[{"id":"e1","title":"本地证据"}]""",
            "receipts" to """[{"id":"r1","merchant":"本地存单"}]""",
            "reminders" to """[{"id":"rm1","title":"本地提醒"}]""",
            "customModels" to """[{"id":"c1","modelId":"local-model"}]""",
        )
        business.edit().apply { expected.forEach { (key, value) -> putString(key, value) } }.commit()
        assertTrue(vault.write(LEGACY_RECORD_KEY, legacyRecordJson()))

        @Suppress("DEPRECATION")
        val legacy = OfficialAccount(vault)
        assertTrue(legacy.hasLegacyAccess)

        val manager = AccountSessionManager(
            vault,
            SITE,
            SharedPreferencesCloudSnapshotStore(business),
            SharedPreferencesPendingMutationStore(business),
            transport = { _, _, _, _, _ -> Http.Reply(200, authPayload()) },
        )
        val opened = mutableListOf<String>()

        render {
            val status by manager.status.collectAsState()
            AccountCenterContent(
                status = status,
                legacy = LegacyDeviceUi(hasLegacyAccess = legacy.hasLegacyAccess),
                desktopPaired = false,
                desktopNeedsReauth = false,
                desktopLastSyncMs = 0L,
                desktopNotice = "",
                site = SITE,
                onLogin = { email, password -> manager.login(email, password, "unit").ok },
                onLogout = {},
                onRefreshEntitlement = {},
                onRefreshSession = {},
                onRepair = {},
                onSelectOrg = {},
                onLegacyForget = legacy::forget,
                onOpenWebsite = { opened += it },
                onOpenPairing = {},
            )
        }

        compose.onNodeWithTag("legacy-migrate").performScrollTo().performClick()
        compose.onNodeWithTag("account-email").performTextInput("migrate@example.test")
        compose.onNodeWithTag("account-password").performTextInput("unit-test-password")
        compose.onNodeWithTag("login-submit").performScrollTo().performClick()

        compose.waitUntil(timeoutMillis = 5_000) { !legacy.hasLegacyAccess }

        assertFalse(legacy.hasLegacyAccess)
        assertEquals(SecretReadStatus.MISSING, vault.readSecret(LEGACY_RECORD_KEY).status)
        assertFalse(sealedPrefs().contains(LEGACY_RECORD_KEY))
        // 新链路会话必须落盘，且与旧记录互不覆盖。
        assertEquals(SecretReadStatus.OK, vault.readSecret(MobileSessionVault.fieldKey("access_token")).status)
        assertEquals("user-migration", manager.currentIdentity()?.userId)
        // 本地业务数据一条都不能少。
        expected.forEach { (key, value) -> assertEquals(value, business.getString(key, null)) }
        compose.runOnIdle { assertTrue("迁移过程不得打开官网", opened.isEmpty()) }
        compose.onNodeWithText("官网在线").performScrollTo().assertIsDisplayed()
    }

    @Test fun deviceCodeStartAndPollAreNotReachableOnOfficialAccount() {
        @Suppress("DEPRECATION")
        val methods = OfficialAccount::class.java.declaredMethods.map { it.name }.toSet()
        assertFalse("start 仍可被调用，会产生新的设备码激活请求", methods.contains("start"))
        assertFalse("poll 仍可被调用，会领取新的激活令牌", methods.contains("poll"))
        assertFalse("refresh 仍可被调用，会用旧令牌继续读取权益", methods.contains("refresh"))
        @Suppress("DEPRECATION")
        val annotationNames = OfficialAccount::class.java.annotations.map { it.toString() }
        assertTrue("保留的只读迁移类必须标注 @Deprecated", annotationNames.any { it.contains("Deprecated") })
    }

    @Test fun legacyRecordAndMobileSessionShareOnePreferencesFileButUseDifferentKeystoreAliases() {
        val bridge = RecordingKeyBridge()
        val vault = PrivateStore(context(), bridge)

        bridge.requested.clear()
        assertTrue(vault.write(LEGACY_RECORD_KEY, legacyRecordJson()))
        assertEquals(listOf("phone.workspace.v1"), bridge.requested)

        bridge.requested.clear()
        assertTrue(vault.write(MobileSessionVault.fieldKey("access_token"), "mt-access-value"))
        assertEquals(listOf("phone.account.v1"), bridge.requested)

        val sealed = sealedPrefs()
        assertTrue("新旧两条链路共用 sealed 偏好文件", sealed.contains(LEGACY_RECORD_KEY))
        assertTrue(sealed.contains(MobileSessionVault.fieldKey("access_token")))
        assertTrue(vault.read(LEGACY_RECORD_KEY).contains("legacy_activation_token_must_not_survive_migration"))
        assertEquals("mt-access-value", vault.read(MobileSessionVault.fieldKey("access_token")))
        assertEquals(
            listOf("phone.workspace.v1", "phone.account.v1"),
            bridge.keys.keys.toList(),
        )
        assertFalse(bridge.keys.keys.first() == bridge.keys.keys.last())
    }
}
