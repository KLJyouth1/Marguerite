package app.marguerite.phone

import android.content.Context
import kotlinx.coroutines.runBlocking
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import org.robolectric.shadows.ShadowLog
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class SessionEncryptionTest {
    private class JceKeyBridge : KeyBridge {
        val keys = linkedMapOf<String, SecretKey>()
        val deleted = mutableListOf<String>()
        override fun getOrCreate(alias: String): SecretKey = keys.getOrPut(alias) {
            KeyGenerator.getInstance("AES").apply { init(256) }.generateKey()
        }
        override fun delete(alias: String) {
            keys.remove(alias)
            deleted += alias
        }
    }

    private class FailingKeyBridge(private val delegate: KeyBridge? = null) : KeyBridge {
        var failReads = false
        var failDeletes = false
        override fun getOrCreate(alias: String): SecretKey {
            if (failReads) throw IllegalStateException("simulated Keystore failure")
            return delegate?.getOrCreate(alias)
                ?: throw IllegalStateException("simulated Keystore failure")
        }
        override fun delete(alias: String) {
            if (failDeletes) throw IllegalStateException("simulated Keystore delete failure")
            delegate?.delete(alias)
                ?: throw IllegalStateException("simulated Keystore delete failure")
        }
    }

    @Before fun clearSealedPrefs() {
        // Robolectric keeps one application context per class; isolate the fixed
        // production preference file between tests while preserving production code.
        prefs("sealed").edit().clear().commit()
    }

    private fun context(): Context = RuntimeEnvironment.getApplication()
    private fun prefs(name: String) = context().getSharedPreferences(name, Context.MODE_PRIVATE)

    private fun authPayload(): JSONObject {
        val membership = JSONObject()
            .put("org_id", "org-1")
            .put("role", "owner")
            .put("org_name", "加密测试组织")
            .put("org_kind", "organization")
        return JSONObject()
            .put("access_token", "plaintext_access_must_not_be_persisted")
            .put("refresh_token", "plaintext_refresh_must_not_be_persisted")
            .put("access_expires_at_ms", System.currentTimeMillis() + 1_800_000)
            .put("refresh_expires_at_ms", System.currentTimeMillis() + 86_400_000)
            .put("user", JSONObject().put("id", "user-encryption").put("email", "private@example.test"))
            .put("memberships", org.json.JSONArray().put(membership))
    }

    @Test fun loginWritesOnlySealedFieldsAndRestartReadsThemWithoutNetwork() = runBlocking {
        val bridge = JceKeyBridge()
        val vault = PrivateStore(context(), bridge)
        val businessPrefs = prefs("encryption-business")
        val manager = AccountSessionManager(
            vault,
            "https://account.example.test",
            SharedPreferencesCloudSnapshotStore(businessPrefs),
            SharedPreferencesPendingMutationStore(businessPrefs),
            transport = { _, _, _, _, _ -> Http.Reply(200, authPayload()) },
        )

        val login = manager.login("private@example.test", "plaintext_password_must_not_be_persisted", "unit")
        assertTrue(login.ok)
        assertEquals(SecretReadStatus.OK, vault.readSecret(MobileSessionVault.fieldKey("access_token")).status)
        assertEquals(
            "plaintext_access_must_not_be_persisted",
            vault.readSecret(MobileSessionVault.fieldKey("access_token")).value,
        )

        val sealedRaw = prefs("sealed").all.entries.joinToString("\n") { "${it.key}=${it.value}" }
        assertFalse(sealedRaw.contains("plaintext_access_must_not_be_persisted"))
        assertFalse(sealedRaw.contains("plaintext_refresh_must_not_be_persisted"))
        assertFalse(sealedRaw.contains("plaintext_password_must_not_be_persisted"))
        assertFalse(sealedRaw.contains("private@example.test"))
        assertFalse(sealedRaw.contains("加密测试组织"))
        assertTrue(sealedRaw.contains("mt.session.v3.access_token"))

        var networkCalls = 0
        val restored = AccountSessionManager(
            vault,
            "https://account.example.test",
            SharedPreferencesCloudSnapshotStore(businessPrefs),
            SharedPreferencesPendingMutationStore(businessPrefs),
            transport = { _, _, _, _, _ -> networkCalls += 1; Http.Reply(500, null) },
        )
        assertEquals(CloudPhase.OFFLINE_CACHED, restored.currentStatus().phase)
        assertEquals("user-encryption", restored.currentIdentity()?.userId)
        assertEquals(0, networkCalls)
        assertFalse(ShadowLog.getLogs().any {
            it.msg?.contains("plaintext_access") == true ||
                it.msg?.contains("plaintext_refresh") == true ||
                it.msg?.contains("plaintext_password") == true
        })
    }

    @Test fun keystoreFailureDegradesWithRecoveryGuidanceAndDoesNotClearBusinessPreferences() {
        val business = prefs("keystore-failure-business")
        business.edit()
            .putString("sessions", "local-session-json")
            .putString("tasks", "local-task-json")
            .putString("drafts", "local-draft")
            .commit()
        val failingBridge = FailingKeyBridge(JceKeyBridge())
        val seedVault = PrivateStore(context(), failingBridge)
        assertTrue(MobileSessionVault(seedVault).save(AccountSession(
            site = "https://account.example.test",
            userId = "user-encryption",
            accessToken = "access",
            refreshToken = "refresh",
            accessExpiresAtMs = System.currentTimeMillis() + 60_000,
            refreshExpiresAtMs = System.currentTimeMillis() + 86_400_000,
            identity = AccountIdentity("user-encryption"),
        )))
        failingBridge.failReads = true
        failingBridge.failDeletes = true
        val vault = PrivateStore(context(), failingBridge)
        val manager = AccountSessionManager(
            vault,
            "https://account.example.test",
            SharedPreferencesCloudSnapshotStore(business),
            SharedPreferencesPendingMutationStore(business),
        )

        assertEquals(CloudPhase.CLOUD_EXPIRED, manager.currentStatus().phase)
        assertEquals(CloudFailure.STORAGE, manager.currentStatus().failure)
        assertTrue(manager.currentStatus().recoveryRequired)
        assertTrue(manager.currentStatus().message.contains("修复云端登录"))
        assertFalse(manager.repairCloudLogin())
        assertTrue(manager.currentStatus().recoveryRequired)
        assertEquals("local-session-json", business.getString("sessions", null))
        assertEquals("local-task-json", business.getString("tasks", null))
        assertEquals("local-draft", business.getString("drafts", null))
    }

    @Test fun corruptedCiphertextIsCloudExpiredAndRepairDoesNotTouchBusinessData() {
        val bridge = JceKeyBridge()
        val vault = PrivateStore(context(), bridge)
        val business = prefs("corrupt-ciphertext-business")
        business.edit().putString("tasks", "local-task-json").commit()
        assertTrue(MobileSessionVault(vault).save(AccountSession(
            site = "https://account.example.test",
            userId = "user-corrupt",
            accessToken = "access",
            refreshToken = "refresh",
            accessExpiresAtMs = System.currentTimeMillis() + 60_000,
            refreshExpiresAtMs = System.currentTimeMillis() + 86_400_000,
            identity = AccountIdentity("user-corrupt"),
        )))
        val sealedPrefs = prefs("sealed")
        val key = MobileSessionVault.fieldKey("refresh_token")
        assertTrue(sealedPrefs.contains(key))
        sealedPrefs.edit().putString(key, "aa.bb").commit()

        val manager = AccountSessionManager(
            vault,
            "https://account.example.test",
            SharedPreferencesCloudSnapshotStore(business),
            SharedPreferencesPendingMutationStore(business),
        )

        assertEquals(CloudPhase.CLOUD_EXPIRED, manager.currentStatus().phase)
        assertEquals(CloudFailure.STORAGE, manager.currentStatus().failure)
        assertTrue(manager.currentStatus().message.contains("修复云端登录"))
        assertTrue(manager.repairCloudLogin())
        assertEquals("local-task-json", business.getString("tasks", null))
    }

    @Test fun repairDeletesOnlyMtAliasAndLeavesDesktopAndLegacyDeviceRecords() {
        val bridge = JceKeyBridge()
        val vault = PrivateStore(context(), bridge)
        assertTrue(vault.writeBatch(mapOf(
            MobileSessionVault.fieldKey("access_token") to "mt-access",
            "account" to "legacy-device-activation",
            "desktopToken" to "desktop-pairing",
        )))
        val manager = AccountSessionManager(
            vault,
            "https://account.example.test",
            SharedPreferencesCloudSnapshotStore(prefs("alias-business")),
            SharedPreferencesPendingMutationStore(prefs("alias-business")),
        )

        assertTrue(manager.repairCloudLogin())

        assertTrue(bridge.deleted.contains("phone.account.v1"))
        assertFalse(bridge.deleted.contains("phone.workspace.v1"))
        assertEquals(SecretReadStatus.MISSING, vault.readSecret(MobileSessionVault.fieldKey("access_token")).status)
        assertEquals("legacy-device-activation", vault.read("account"))
        assertEquals("desktop-pairing", vault.read("desktopToken"))
    }
}
