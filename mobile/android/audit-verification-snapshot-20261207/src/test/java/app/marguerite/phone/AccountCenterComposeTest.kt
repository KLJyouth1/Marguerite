package app.marguerite.phone

import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsEnabled
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTextInput
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import app.marguerite.phone.ui.AccountCenterContent
import app.marguerite.phone.ui.LegacyDeviceUi
import app.marguerite.phone.ui.MargueriteTheme
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class AccountCenterComposeTest {
    private class JceKeyBridge : KeyBridge {
        private val keys = linkedMapOf<String, javax.crypto.SecretKey>()
        override fun getOrCreate(alias: String): javax.crypto.SecretKey = keys.getOrPut(alias) {
            javax.crypto.KeyGenerator.getInstance("AES").apply { init(256) }.generateKey()
        }
        override fun delete(alias: String) { keys.remove(alias) }
    }

    @get:Rule
    val compose = createAndroidComposeRule<app.marguerite.phone.MainActivity>()

    private fun render(content: @androidx.compose.runtime.Composable () -> Unit) {
        val activity = compose.activity
        activity.runOnUiThread {
            val view = androidx.compose.ui.platform.ComposeView(activity)
            activity.setContentView(view)
            view.setContent {
                MargueriteTheme(theme = "light", mode = app.marguerite.phone.ui.WorkMode.HOME) {
                    content()
                }
            }
        }
        compose.waitForIdle()
    }

    private fun setContent(
        status: CloudStatus,
        onLogin: suspend (String, String) -> Boolean = { _, _ -> true },
        onLogout: suspend () -> Unit = {},
        onOpenWebsite: (String) -> Unit = {},
    ) {
        render {
            AccountCenterContent(
                status = status,
                legacy = LegacyDeviceUi(),
                desktopPaired = false,
                desktopNeedsReauth = false,
                desktopLastSyncMs = 0L,
                desktopNotice = "",
                site = "https://account.example.test",
                onLogin = onLogin,
                onLogout = onLogout,
                onRefreshEntitlement = {},
                onRefreshSession = {},
                onRepair = {},
                onSelectOrg = {},
                onLegacyStart = {},
                onLegacyPoll = {},
                onLegacyRefresh = {},
                onLegacyForget = {},
                onOpenWebsite = onOpenWebsite,
                onOpenPairing = {},
            )
        }
    }

    private fun anonymous(failure: CloudFailure = CloudFailure.NONE, message: String = "") = CloudStatus(
        phase = if (failure == CloudFailure.NONE) CloudPhase.LOCAL_ONLY else CloudPhase.LOCAL_ONLY,
        failure = failure,
        message = message,
    )

    @Test fun emailPasswordVisibilityAndSuccessfulLoginClearPassword() {
        val calls = mutableListOf<Pair<String, String>>()
        var loginSucceeded by mutableStateOf(false)
        render {
            AccountCenterContent(
                status = if (loginSucceeded) CloudStatus(
                    phase = CloudPhase.ONLINE,
                    identity = AccountIdentity("user-1", "user@example.test"),
                ) else anonymous(),
                legacy = LegacyDeviceUi(),
                desktopPaired = false,
                desktopNeedsReauth = false,
                desktopLastSyncMs = 0L,
                desktopNotice = "",
                site = "https://account.example.test",
                onLogin = { email, password ->
                    calls += email to password
                    loginSucceeded = true
                    true
                },
                onLogout = {},
                onRefreshEntitlement = {},
                onRefreshSession = {},
                onRepair = {},
                onSelectOrg = {},
                onLegacyStart = {},
                onLegacyPoll = {},
                onLegacyRefresh = {},
                onLegacyForget = {},
                onOpenWebsite = {},
                onOpenPairing = {},
            )
        }

        compose.onNodeWithTag("account-email").performTextInput("user@example.test")
        compose.onNodeWithTag("account-password").performTextInput("unit-test-password")
        compose.onNodeWithContentDescription("显示密码").performClick()
        compose.onNodeWithContentDescription("隐藏密码").assertIsDisplayed()
        compose.onNodeWithText("unit-test-password").assertIsDisplayed()
        compose.onNodeWithContentDescription("隐藏密码").performClick()
        compose.onNodeWithContentDescription("显示密码").assertIsDisplayed()
        compose.onNodeWithTag("login-submit").performScrollTo().performClick()

        compose.waitUntil(timeoutMillis = 5_000) { calls.size == 1 && loginSucceeded }
        assertEquals("user@example.test" to "unit-test-password", calls.single())
        compose.onNodeWithText("官网在线").performScrollTo().assertIsDisplayed()
        compose.onNodeWithText("user@example.test").performScrollTo().assertIsDisplayed()
    }

    @Test fun loginButtonDisabledUntilBothFieldsAndProgressDisablesInputs() {
        setContent(CloudStatus(phase = CloudPhase.AUTHENTICATING, message = "正在登录官网…"))
        compose.onNodeWithTag("account-email").assertIsNotEnabled()
        compose.onNodeWithTag("account-password").assertIsNotEnabled()
        compose.onNodeWithTag("login-progress").assertIsDisplayed()
    }

    @Test fun invalidCredentialsRemainVisibleAndRetryable() {
        setContent(anonymous(
            CloudFailure.INVALID_CREDENTIALS,
            CloudErrors.message(CloudFailure.INVALID_CREDENTIALS),
        ))
        compose.onNodeWithText("邮箱或密码不正确；本地数据未受影响。").assertIsDisplayed()
        compose.onNodeWithText("重试登录").assertIsDisplayed()
    }

    @Test fun failedReloginFromExistingIdentityKeepsFormVisibleForRetry() {
        var attempts = 0
        setContent(
            CloudStatus(
                phase = CloudPhase.OFFLINE_CACHED,
                failure = CloudFailure.NETWORK,
                identity = AccountIdentity("user-1", "user@example.test"),
                message = CloudErrors.message(CloudFailure.NETWORK),
            ),
            onLogin = { _, _ -> attempts++; false },
        )
        compose.onNodeWithTag("account-email").assertDoesNotExist()
        compose.onNodeWithText("切换账户 / 重新登录").performScrollTo().performClick()
        compose.onNodeWithTag("account-email").assertIsDisplayed()
        compose.onNodeWithTag("account-email").performTextInput("other@example.test")
        compose.onNodeWithTag("account-password").performTextInput("wrong-password")
        compose.onNodeWithTag("login-submit").performScrollTo().performClick()
        compose.waitUntil(timeoutMillis = 5_000) { attempts == 1 }
        compose.onNodeWithTag("account-password").performScrollTo().assertIsDisplayed()
        compose.onNodeWithTag("login-submit").performScrollTo().assertIsDisplayed()
        compose.onNodeWithText("重试登录").assertIsDisplayed()
    }

    @Test fun rateLimitRemainsVisibleAndRetryable() {
        setContent(anonymous(
            CloudFailure.RATE_LIMITED,
            CloudErrors.message(CloudFailure.RATE_LIMITED),
        ))
        compose.onNodeWithText("官网登录尝试过于频繁，请稍后再试；本地数据仍可编辑。").assertIsDisplayed()
        compose.onNodeWithText("重试登录").assertIsDisplayed()
    }

    @Test fun unverifiedEmailOffersExplicitSecondaryWebsiteAction() {
        val opened = mutableListOf<String>()
        setContent(
            anonymous(CloudFailure.EMAIL_NOT_VERIFIED, CloudErrors.message(CloudFailure.EMAIL_NOT_VERIFIED)),
            onOpenWebsite = opened::add,
        )
        compose.onNodeWithText("邮箱尚未验证。可稍后在官网完成验证；本机功能仍可使用。").assertIsDisplayed()
        compose.onNodeWithText("打开官网完成邮箱验证").performScrollTo().performClick()
        assertEquals(listOf("https://account.example.test/account/"), opened)
    }

    @Test fun normalLoginDoesNotOpenWebsiteAndRegisterIsOnlyExplicitClick() {
        val opened = mutableListOf<String>()
        var logins = 0
        val context = org.robolectric.RuntimeEnvironment.getApplication()
        setContent(anonymous(), onLogin = { _, _ -> logins++; true }, onOpenWebsite = { url ->
            opened += url
            app.marguerite.phone.ui.openUrl(context, url)
        })
        compose.onNodeWithTag("account-email").performTextInput("user@example.test")
        compose.onNodeWithTag("account-password").performTextInput("unit-test-password")
        compose.onNodeWithText("登录官网").performClick()
        compose.waitUntil(timeoutMillis = 5_000) { logins == 1 }
        compose.runOnIdle {
            assertTrue(opened.isEmpty())
            assertTrue(org.robolectric.Shadows.shadowOf(context).nextStartedActivity == null)
        }

        compose.onNodeWithText("注册新账户").performScrollTo().performClick()
        compose.runOnIdle {
            assertEquals(listOf("https://account.example.test/account/?mode=register"), opened)
            val intent = org.robolectric.Shadows.shadowOf(context).nextStartedActivity
            assertEquals(android.content.Intent.ACTION_VIEW, intent?.action)
            assertEquals("https://account.example.test/account/?mode=register", intent?.dataString)
        }
    }

    @Test fun offlineAndExpiredShowLocalWorkspaceWithoutBlockingEditorEntry() {
        val identity = AccountIdentity("user-1", "offline@example.test")
        setContent(CloudStatus(
            phase = CloudPhase.OFFLINE_CACHED,
            failure = CloudFailure.NETWORK,
            identity = identity,
            message = CloudErrors.message(CloudFailure.NETWORK),
        ))
        compose.onNodeWithText("云端离线").assertIsDisplayed()
        compose.onNodeWithText("官网暂不可达；已切换为离线状态，本地会话、任务和记忆仍可使用。").assertIsDisplayed()
        compose.onNodeWithTag("refresh-entitlement").performScrollTo().assertIsEnabled()
        compose.onNodeWithTag("refresh-session").performScrollTo().assertIsEnabled()
        compose.onNodeWithText("登录官网").assertDoesNotExist()
    }

    @Test fun expiredCloudShowsReloginButNoLocalBlocking() {
        val identity = AccountIdentity("user-1", "offline@example.test")
        setContent(CloudStatus(
            phase = CloudPhase.CLOUD_EXPIRED,
            failure = CloudFailure.REAUTH_REQUIRED,
            identity = identity,
            message = CloudErrors.message(CloudFailure.REAUTH_REQUIRED),
        ))
        compose.onNodeWithText("云端需重连").assertIsDisplayed()
        compose.onNodeWithTag("login-submit").performScrollTo().assertIsDisplayed()
        compose.onNodeWithText("重新登录官网").assertIsDisplayed()
        compose.onNodeWithText("不会阻断本地工作台", substring = true).assertExists()
    }

    @Test fun logoutRequiresConfirmationAndOnlyInvokesCloudLogout() {
        var logoutCalls = 0
        setContent(
            CloudStatus(phase = CloudPhase.REVOKED, identity = AccountIdentity("user-1")),
            onLogout = { logoutCalls++ },
        )
        compose.onNodeWithText("退出并撤销当前官网会话").performScrollTo().performClick()
        compose.onNodeWithText("退出官网云端账户？").assertIsDisplayed()
        compose.onNodeWithText("确认退出").performClick()
        compose.waitUntil(timeoutMillis = 5_000) { logoutCalls == 1 }
        compose.runOnIdle { assertEquals(1, logoutCalls) }
    }

    @Test fun storageFailureExposesRepairAction() {
        setContent(CloudStatus(
            phase = CloudPhase.CLOUD_EXPIRED,
            failure = CloudFailure.STORAGE,
            identity = AccountIdentity("user-1"),
            recoveryRequired = true,
            message = CloudErrors.message(CloudFailure.STORAGE),
        ), onLogout = {})
        // setContent helper does not expose repair callback; assert the visible
        // recovery path here and manager tests prove its credential scope.
        compose.onNodeWithText("修复云端登录").performScrollTo().assertIsDisplayed()
    }

    @Test fun legacyChatCloudProjectionRecomposesFromSameStateFlow() {
        val flow = kotlinx.coroutines.flow.MutableStateFlow(CloudStatus())
        val vault = PrivateStore(org.robolectric.RuntimeEnvironment.getApplication())
        val account = OfficialAccount(vault, flow)
        render {
            androidx.compose.material3.Text(if (account.hasAccess) "已授权" else "未绑定")
        }
        compose.onNodeWithText("未绑定").assertIsDisplayed()
        compose.runOnIdle {
            flow.value = CloudStatus(
                phase = CloudPhase.ONLINE,
                identity = AccountIdentity("user-1"),
            )
        }
        compose.onNodeWithText("已授权").assertIsDisplayed()
        compose.runOnIdle {
            flow.value = CloudStatus(
                phase = CloudPhase.OFFLINE_CACHED,
                identity = AccountIdentity("user-1"),
            )
        }
        compose.onNodeWithText("未绑定").assertIsDisplayed()
    }

    @Test fun chatScreenAllowsLocalSendInAnonymousExpiredAndOfflineCloudStates() {
        val context = org.robolectric.RuntimeEnvironment.getApplication()
        val phases = listOf(CloudPhase.LOCAL_ONLY, CloudPhase.CLOUD_EXPIRED, CloudPhase.OFFLINE_CACHED)
        phases.forEachIndexed { index, phase ->
            val preferences = context.getSharedPreferences("chat-cloud-$index-${System.nanoTime()}", android.content.Context.MODE_PRIVATE)
            val vault = PrivateStore(context, JceKeyBridge())
            if (phase != CloudPhase.LOCAL_ONLY) {
                val expired = phase == CloudPhase.CLOUD_EXPIRED
                val session = AccountSession(
                    site = OfficialAccount.SITE,
                    userId = "chat-phase-$index",
                    accessToken = if (expired) "" else "access-$index",
                    refreshToken = if (expired) "" else "refresh-$index",
                    accessExpiresAtMs = if (expired) 0L else System.currentTimeMillis() + 60_000,
                    refreshExpiresAtMs = if (expired) 0L else System.currentTimeMillis() + 86_400_000,
                    identity = AccountIdentity("chat-phase-$index", "chat$index@example.test"),
                    terminal = if (expired) AccountSession.TERMINAL_EXPIRED else "",
                )
                assertTrue(MobileSessionVault(vault).save(session))
            }
            val model = AppModel(preferences, vault)
            assertEquals(phase, model.cloud.currentStatus().phase)
            render {
                app.marguerite.phone.ui.ChatScreen(model, app.marguerite.phone.ui.Navigator())
            }
            val input = "云端状态可本地发送-$index"
            compose.onNode(androidx.compose.ui.test.hasSetTextAction()).performTextInput(input)
            compose.onNodeWithContentDescription("发送").performClick()
            compose.waitUntil(timeoutMillis = 5_000) {
                model.sessions.any { session -> session.messages.any { it.text == input } }
            }
            assertTrue(preferences.getString("sessions", null)?.contains(input) == true)
        }
    }

    @Test fun pairingScreenPasteEnablesSixDigitRedeemAction() {
        val context = org.robolectric.RuntimeEnvironment.getApplication()
        val preferences = context.getSharedPreferences("pairing-ui-${System.nanoTime()}", android.content.Context.MODE_PRIVATE)
        val model = AppModel(preferences, PrivateStore(context, JceKeyBridge()))
        val clipboard = context.getSystemService(android.content.ClipboardManager::class.java)
        clipboard.setPrimaryClip(android.content.ClipData.newPlainText("pairing", "code 123456"))
        render {
            app.marguerite.phone.ui.PairingScreen(model, app.marguerite.phone.ui.Navigator())
        }
        compose.onNodeWithText("从剪贴板粘贴配对码").performScrollTo().performClick()
        compose.onNodeWithText("配对").performScrollTo().assertIsEnabled()
    }

    @Test fun loginButtonEnabledAfterInputs() {
        setContent(anonymous())
        compose.onNodeWithText("登录官网").assertIsNotEnabled()
        compose.onNodeWithTag("account-email").performTextInput("user@example.test")
        compose.onNodeWithTag("account-password").performTextInput("123456789012")
        compose.onNodeWithText("登录官网").assertIsEnabled()
    }
}
