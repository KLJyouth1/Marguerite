package app.marguerite.phone.ui

import android.content.Context
import androidx.compose.runtime.Composable
import androidx.compose.ui.platform.ComposeView
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import app.marguerite.phone.AccountIdentity
import app.marguerite.phone.CachedCloudSnapshot
import app.marguerite.phone.CloudPhase
import app.marguerite.phone.CloudStatus
import app.marguerite.phone.CustomModelStore
import app.marguerite.phone.EncryptedStore
import app.marguerite.phone.EntitlementView
import app.marguerite.phone.MainActivity
import app.marguerite.phone.ModelTestResult
import app.marguerite.phone.OfficialAccount
import app.marguerite.phone.OrgMembership
import app.marguerite.phone.SecretRead
import app.marguerite.phone.SecretReadStatus
import app.marguerite.phone.fmtTime
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import java.io.File

/**
 * 账户页权益展示的钉子（Task 1.3）。
 *
 * 权益区块分两处渲染，缺任何一处都会被这里的用例判红：
 *  - 账户页本体（[AccountCenterContent]）：组织切换 + 「上次成功权益快照」的来源说明；
 *  - 账户页挂载的 [ModelsAndEntitlementSection]：当前档位 / 到期时间 / 可用能力，
 *    权益不可得时写「尚未同步」，接口没返回的字段写「未返回」，一律不补 0。
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class AccountEntitlementSurfaceTest {
    private class MemorySecrets : EncryptedStore {
        private val values = linkedMapOf<String, String>()
        override val recoveryRequired: Boolean = false
        override fun readSecret(name: String): SecretRead =
            values[name]?.let { SecretRead(it, SecretReadStatus.OK) } ?: SecretRead("", SecretReadStatus.MISSING)
        override fun writeBatch(values: Map<String, String>): Boolean { this.values.putAll(values); return true }
        override fun removeSecrets(names: Collection<String>): Boolean { names.forEach { values.remove(it) }; return true }
        override fun resetEncryption(namePrefix: String): Boolean = true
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

    private fun assertTextAbsent(text: String, substring: Boolean = false) {
        val nodes = compose.onAllNodesWithText(text, substring = substring).fetchSemanticsNodes()
        assertTrue("不应出现「$text」", nodes.isEmpty())
    }

    /** 夹具必须在组合之外建好：CustomModelStore 构造时会写状态，组合期间写状态会让 Compose 运行时判红。 */
    private fun newStore(): CustomModelStore {
        val activity = compose.activity
        val prefs = activity.getSharedPreferences("entitlement-surface", Context.MODE_PRIVATE)
        return CustomModelStore(prefs, MemorySecrets())
    }

    @Composable
    private fun EntitlementSection(entitlement: EntitlementView?, store: CustomModelStore) {
        ModelsAndEntitlementSection(
            status = CloudStatus(phase = CloudPhase.ONLINE, identity = AccountIdentity("user-1", "user@example.test")),
            catalog = null,
            entitlement = entitlement,
            customModels = emptyList(),
            ownerUserId = "user-1",
            store = store,
            busy = false,
            onSyncCatalog = {},
            onSyncEntitlement = {},
            onSelectOfficial = {},
            onSelectCustom = {},
            onSelectLocal = {},
            onCheckRelay = { ModelTestResult(false, "NOT_CALLED", "本用例不触发 relay") },
            onManageDesktop = {},
            onNotice = {},
        )
    }

    private fun renderAccount(status: CloudStatus, onSelectOrg: (String) -> Unit) {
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
                onOpenWebsite = {},
                onOpenPairing = {},
            )
        }
    }

    @Test fun entitlementSnapshotShowsTierPeriodEndAndFeatures() {
        val endsAt = 1_800_000_000_000L
        val store = newStore()
        render {
            EntitlementSection(
                EntitlementView(
                    tierId = "pro",
                    tierName = "Pro 档",
                    planCode = "plan-pro",
                    features = listOf("官网模型", "云端同步"),
                    currentPeriodEndsAtMs = endsAt,
                    orgId = "org-1",
                    raw = JSONObject(),
                ),
                store,
            )
        }
        compose.onNodeWithText("Pro 档 · plan-pro").assertExists()
        compose.onNodeWithText("组织 org-1").assertExists()
        compose.onNodeWithText("当前账期/权益结束：${fmtTime(endsAt)}").assertExists()
        compose.onNodeWithText("功能项：官网模型、云端同步").assertExists()
    }

    @Test fun missingEntitlementSaysNotSyncedInsteadOfZero() {
        val store = newStore()
        render { EntitlementSection(null, store) }
        compose.onNodeWithText("权益详情尚未同步；缓存缺失时不会把未知当成无权益或零用量。").assertExists()
        assertTextAbsent("当前账期/权益结束", substring = true)
    }

    @Test fun fieldsTheApiDidNotReturnAreStatedNotGuessed() {
        val store = newStore()
        render {
            EntitlementSection(
                EntitlementView(
                    tierId = "",
                    tierName = "",
                    planCode = "",
                    features = emptyList(),
                    currentPeriodEndsAtMs = null,
                    orgId = "",
                    raw = JSONObject(),
                ),
                store,
            )
        }
        compose.onNodeWithText("档位未返回").assertExists()
        compose.onNodeWithText("当前账期/权益结束：接口未返回，不猜测到期时间").assertExists()
        // 功能项为空时必须显式写「接口未返回功能项」：既不补 0，也不编一个「无功能」。
        compose.onNodeWithText("接口未返回功能项").assertExists()
        assertTextAbsent("功能项：", substring = true)
        assertTextAbsent("无功能", substring = true)
    }

    @Test fun accountCenterShowsOrgSwitchAndTheSnapshotProvenance() {
        val selected = mutableListOf<String>()
        renderAccount(
            status = CloudStatus(
                phase = CloudPhase.ONLINE,
                identity = AccountIdentity(
                    userId = "user-1",
                    email = "user@example.test",
                    memberships = listOf(
                        OrgMembership("org-1", "owner", "组织一", "organization"),
                        OrgMembership("org-2", "member", "组织二", "organization"),
                    ),
                    selectedOrgId = "org-1",
                ),
                entitlement = CachedCloudSnapshot(
                    CachedCloudSnapshot.SCHEMA, site, "user-1", "org-1", "entitlement",
                    1_800_000_000_000L, JSONObject(),
                ),
            ),
            onSelectOrg = selected::add,
        )
        compose.onNodeWithText("组织一 · owner").performScrollTo().assertExists()
        compose.onNodeWithText("组织二 · member").performScrollTo().performClick()
        assertEquals("切换组织必须真的把 orgId 交给调用方", listOf("org-2"), selected)
        compose.onNodeWithText("上次成功权益快照", substring = true).performScrollTo().assertExists()
    }

    @Test fun accountCenterInventsNoSnapshotWhenEntitlementIsMissing() {
        renderAccount(
            status = CloudStatus(phase = CloudPhase.ONLINE, identity = AccountIdentity("user-1", "user@example.test")),
            onSelectOrg = {},
        )
        assertTextAbsent("上次成功权益快照", substring = true)
    }

    @Test fun accountPageStillWiresTheEntitlementSurfaceAtTheRealCallSite() {
        val profile = source("ui/Profile.kt")
        val models = source("ui/Models.kt")
        assertTrue("账户页必须真的挂上权益区块", profile.contains("modelsSection = {"))
        assertTrue("账户页必须真的渲染 ModelsAndEntitlementSection", profile.contains("ModelsAndEntitlementSection("))
        assertTrue("档位必须显示，缺值时写未返回", models.contains("e.tierName.ifBlank { e.tierId.ifBlank { \"档位未返回\" } }"))
        assertTrue("到期时间必须显示", models.contains("当前账期/权益结束："))
        assertTrue("接口未返回到期时间时不得猜测", models.contains("接口未返回，不猜测到期时间"))
        assertTrue("可用能力必须显示", models.contains("功能项："))
        assertTrue(
            "权益不可得时必须写明未同步，不得补 0",
            models.contains("权益详情尚未同步；缓存缺失时不会把未知当成无权益或零用量。"),
        )
    }
}
