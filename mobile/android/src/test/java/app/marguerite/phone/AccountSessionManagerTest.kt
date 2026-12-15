package app.marguerite.phone

import android.content.Context
import android.content.SharedPreferences
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import org.robolectric.shadows.ShadowLog
import java.io.IOException

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class AccountSessionManagerTest {
    companion object {
        private const val SITE = "https://account.example.test"
        private const val NOW = 1_764_000_000_000L
        private const val ACCESS = "mt_access_unit_test_secret"
        private const val REFRESH = "mt_refresh_unit_test_secret"
        private const val NEW_ACCESS = "mt_access_rotated_unit_test_secret"
        private const val NEW_REFRESH = "mt_refresh_rotated_unit_test_secret"
        private const val PASSWORD = "mt_password_unit_test_secret"
    }

    private data class Request(
        val url: String,
        val method: String,
        val bearer: String,
        val body: JSONObject?,
    )

    private class MemorySecrets : EncryptedStore {
        val values = linkedMapOf<String, String>()
        val requests = mutableListOf<String>()
        var writeAllowed = true
        var resetAllowed = true
        val readFailures = mutableMapOf<String, SecretReadStatus>()
        var resetCount = 0

        override val recoveryRequired: Boolean get() = readFailures.isNotEmpty()

        override fun readSecret(name: String): SecretRead {
            requests += "read:$name"
            readFailures[name]?.let { return SecretRead("", it) }
            return values[name]?.let { SecretRead(it, SecretReadStatus.OK) }
                ?: SecretRead("", SecretReadStatus.MISSING)
        }

        override fun writeBatch(values: Map<String, String>): Boolean {
            if (!writeAllowed) return false
            for ((name, value) in values) {
                if (value.isEmpty()) this.values.remove(name) else this.values[name] = value
            }
            return true
        }

        override fun removeSecrets(names: Collection<String>): Boolean {
            names.forEach(values::remove)
            return true
        }

        override fun resetEncryption(namePrefix: String): Boolean {
            resetCount += 1
            return resetAllowed
        }
    }

    private fun prefs(name: String = "task2-${System.nanoTime()}"): SharedPreferences =
        RuntimeEnvironment.getApplication().getSharedPreferences(name, Context.MODE_PRIVATE)

    private fun identity(
        userId: String = "user-1",
        selectedOrg: String = "org-1",
        vararg orgs: String = arrayOf("org-1", "org-2"),
    ) = AccountIdentity(
        userId = userId,
        email = "$userId@example.test",
        displayName = "Unit $userId",
        emailVerifiedAtMs = NOW,
        memberships = orgs.mapIndexed { index, org ->
            OrgMembership(org, if (index == 0) "owner" else "member", "Org $org", "organization")
        },
        selectedOrgId = selectedOrg,
    )

    private fun session(
        access: String = ACCESS,
        refresh: String = REFRESH,
        accessExpires: Long = NOW + 60_000,
        refreshExpires: Long = NOW + 86_400_000,
        terminal: String = "",
        userId: String = "user-1",
        selectedOrg: String = "org-1",
    ) = AccountSession(
        site = SITE,
        userId = userId,
        accessToken = access,
        refreshToken = refresh,
        accessExpiresAtMs = accessExpires,
        refreshExpiresAtMs = refreshExpires,
        identity = identity(userId, selectedOrg),
        terminal = terminal,
    )

    private fun authJson(
        access: String = ACCESS,
        refresh: String = REFRESH,
        userId: String = "user-1",
        accessExpires: Long = NOW + 1_800_000,
        refreshExpires: Long = NOW + 7 * 86_400_000,
    ): JSONObject = JSONObject()
        .put("access_token", access)
        .put("refresh_token", refresh)
        .put("token_type", "Bearer")
        .put("expires_in", 1800)
        .put("access_expires_at_ms", accessExpires)
        .put("refresh_expires_at_ms", refreshExpires)
        .put("user", JSONObject()
            .put("id", userId)
            .put("email", "$userId@example.test")
            .put("display_name", "Unit $userId")
            .put("email_verified_at_ms", NOW))
        .put("memberships", identity(userId).toJson().getJSONArray("memberships"))

    private fun manager(
        secrets: MemorySecrets = MemorySecrets(),
        preferences: SharedPreferences = prefs(),
        now: () -> Long = { NOW },
        transport: CloudHttpTransport = { _, _, _, _, _ ->
            throw AssertionError("unexpected network request")
        },
    ): AccountSessionManager = AccountSessionManager(
        secrets = secrets,
        site = SITE,
        snapshots = SharedPreferencesCloudSnapshotStore(preferences),
        pending = SharedPreferencesPendingMutationStore(preferences),
        nowMs = now,
        transport = transport,
    )

    private fun seed(secrets: MemorySecrets, session: AccountSession) {
        check(MobileSessionVault(secrets).save(session))
    }

    private fun businessPrefs(): SharedPreferences = prefs("business-preserved")

    private fun seedBusinessData(preferences: SharedPreferences): Map<String, String> {
        val data = mapOf(
            "sessions" to """[{"id":"s1","title":"本地会话"}]""",
            "tasks" to """[{"id":"t1","title":"本地任务"}]""",
            "memories" to """[{"id":"m1","text":"本地记忆"}]""",
            "evidence" to """[{"id":"e1","title":"本地证据"}]""",
            "draft_docs" to """{"draft":"未发送草稿"}""",
            "settings_json" to """{"theme":"system"}""",
        )
        preferences.edit().apply { data.forEach { (k, v) -> putString(k, v) } }.commit()
        return data
    }

    private fun assertBusinessDataUnchanged(preferences: SharedPreferences, expected: Map<String, String>) {
        expected.forEach { (key, value) -> assertEquals(key, value, preferences.getString(key, null)) }
    }

    @Test fun loginUsesMobileContractPersistsFieldsAndRestoresAsOfflineCachedWithoutNetwork() = runBlocking {
        val secrets = MemorySecrets()
        val requests = mutableListOf<Request>()
        lateinit var manager: AccountSessionManager
        manager = manager(secrets) { url, method, bearer, body, _ ->
            requests += Request(url, method, bearer, body)
            assertEquals(CloudPhase.AUTHENTICATING, manager.currentStatus().phase)
            Http.Reply(200, authJson())
        }

        val result = manager.login(" user@example.test ", PASSWORD, "Android unit")

        assertTrue(result.ok)
        assertEquals(200, result.httpStatus)
        assertEquals(CloudPhase.ONLINE, result.status.phase)
        assertEquals("$SITE/api/v1/auth/mobile/login", requests.single().url)
        assertEquals("POST", requests.single().method)
        assertEquals("", requests.single().bearer)
        assertEquals("user@example.test", requests.single().body?.optString("email"))
        assertEquals(PASSWORD, requests.single().body?.optString("password"))
        assertEquals("Android unit", requests.single().body?.optString("device_name"))
        assertTrue(secrets.values.containsKey(MobileSessionVault.fieldKey("access_token")))
        assertTrue(secrets.values.containsKey(MobileSessionVault.fieldKey("refresh_token")))
        assertTrue(secrets.values.containsKey(MobileSessionVault.fieldKey("access_expires_at_ms")))
        assertTrue(secrets.values.containsKey(MobileSessionVault.fieldKey("refresh_expires_at_ms")))
        assertTrue(secrets.values.containsKey(MobileSessionVault.fieldKey("identity")))
        assertTrue(secrets.values.containsKey(MobileSessionVault.fieldKey("site")))
        assertFalse(manager.currentSessionForTest().toString().contains(ACCESS))
        assertFalse(manager.currentSessionForTest().toString().contains(REFRESH))

        ShadowLog.clear()
        val restored = manager(secrets, preferences = prefs())
        // Use the same snapshot/pending prefs only through a new manager when needed;
        // restart restoration itself must not issue a request.
        assertEquals(CloudPhase.OFFLINE_CACHED, restored.currentStatus().phase)
        assertEquals("user-1", restored.currentIdentity()?.userId)
        assertEquals(ACCESS, restored.currentSessionForTest()?.accessToken)
        assertTrue(ShadowLog.getLogs().none {
            it.msg?.contains(ACCESS) == true || it.msg?.contains(REFRESH) == true ||
                it.throwable?.message?.contains(ACCESS) == true ||
                it.throwable?.message?.contains(REFRESH) == true
        })
    }

    @Test fun login401IsInvalidCredentialsAndDoesNotRevokeAnExistingLocalSession() = runBlocking {
        val secrets = MemorySecrets()
        seed(secrets, session())
        val manager = manager(secrets) { url, _, _, _, _ ->
            assertTrue(url.endsWith("/mobile/login"))
            Http.Reply(401, JSONObject().put("code", "UNAUTHORIZED"))
        }

        val result = manager.login("user@example.test", PASSWORD, "unit")

        assertFalse(result.ok)
        assertEquals(CloudFailure.INVALID_CREDENTIALS, result.status.failure)
        assertEquals(CloudPhase.OFFLINE_CACHED, result.status.phase)
        assertNotNull(manager.currentSessionForTest())
        assertEquals(ACCESS, manager.currentSessionForTest()?.accessToken)
    }

    @Test fun loginTransportExceptionIsReadableNetworkFailureAndDoesNotThrowPassword() = runBlocking {
        val manager = manager(transport = { _, _, _, _, _ ->
            throw IOException("network failed; $PASSWORD")
        })

        val result = manager.login("user@example.test", PASSWORD, "Android unit")

        assertFalse(result.ok)
        assertEquals(CloudFailure.NETWORK, result.status.failure)
        assertEquals(CloudPhase.LOCAL_ONLY, result.status.phase)
        assertTrue(result.status.message.contains("离线"))
        assertFalse(result.status.message.contains(PASSWORD))
    }

    @Test fun expiredAccessRefreshesOnceThenReplaysOriginalRequestWithNewBearer() = runBlocking {
        val secrets = MemorySecrets()
        val preferences = prefs()
        seed(secrets, session(accessExpires = NOW - 1))
        val requests = mutableListOf<Request>()
        val manager = manager(secrets, preferences) { url, method, bearer, body, _ ->
            requests += Request(url, method, bearer, body)
            when {
                url.endsWith("/api/v1/auth/mobile/refresh") ->
                    Http.Reply(200, authJson(NEW_ACCESS, NEW_REFRESH))
                url.startsWith("$SITE/api/v1/auth/me") -> {
                    assertEquals(NEW_ACCESS, bearer)
                    Http.Reply(200, JSONObject().put("user", JSONObject().put("id", "user-1")))
                }
                else -> throw AssertionError(url)
            }
        }

        val result = manager.authorizedHttp("/api/v1/auth/me")

        assertTrue(result.ok)
        assertTrue(result.refreshed)
        assertFalse(result.retried)
        assertEquals(listOf("refresh", "me"), requests.map {
            if (it.url.endsWith("/mobile/refresh")) "refresh" else "me"
        })
        assertEquals(REFRESH, requests[0].body?.optString("refresh_token"))
        assertEquals("", requests[0].bearer)
        assertEquals("GET", requests[1].method)
        assertTrue(requests[1].url.contains("org_id=org-1"))
        assertEquals(NEW_ACCESS, manager.currentSessionForTest()?.accessToken)
        assertEquals(NEW_REFRESH, manager.currentSessionForTest()?.refreshToken)
        assertEquals(CloudPhase.ONLINE, result.status.phase)
    }

    @Test fun concurrent401RequestsShareOneRefreshAndEachReplaysOnce() = runBlocking {
        val secrets = MemorySecrets()
        seed(secrets, session())
        val oldRejected = CompletableDeferred<Unit>()
        val refreshEntered = CompletableDeferred<Unit>()
        val releaseRefresh = CompletableDeferred<Unit>()
        var oldCalls = 0
        var newCalls = 0
        var refreshCalls = 0
        lateinit var manager: AccountSessionManager
        manager = manager(secrets) { url, _, bearer, _, _ ->
            when {
                url.endsWith("/mobile/refresh") -> {
                    refreshCalls += 1
                    assertEquals(CloudPhase.REFRESHING, manager.currentStatus().phase)
                    refreshEntered.complete(Unit)
                    releaseRefresh.await()
                    Http.Reply(200, authJson(NEW_ACCESS, NEW_REFRESH))
                }
                bearer == ACCESS -> {
                    oldCalls += 1
                    if (oldCalls == 2) oldRejected.complete(Unit)
                    Http.Reply(401, JSONObject().put("code", "UNAUTHORIZED"))
                }
                bearer == NEW_ACCESS -> {
                    newCalls += 1
                    Http.Reply(200, JSONObject().put("ok", true))
                }
                else -> throw AssertionError("unexpected bearer")
            }
        }

        val first = async { manager.authorizedHttp("/api/v1/auth/me") }
        val second = async { manager.authorizedHttp("/api/v1/auth/me") }
        withTimeout(5_000) {
            oldRejected.await()
            refreshEntered.await()
        }
        releaseRefresh.complete(Unit)
        val results = withTimeout(5_000) { awaitAll(first, second) }

        assertTrue(results.all { it.ok && it.retried && it.refreshed })
        assertEquals(1, refreshCalls)
        assertEquals(2, oldCalls)
        assertEquals(2, newCalls)
        assertEquals(NEW_REFRESH, manager.currentSessionForTest()?.refreshToken)
    }

    @Test fun expiredPreRefreshStill401DoesNotRefreshTwiceInOneBusinessCall() = runBlocking {
        val secrets = MemorySecrets()
        seed(secrets, session(accessExpires = NOW - 1))
        var refreshCalls = 0
        val manager = manager(secrets) { url, _, _, _, _ ->
            if (url.endsWith("/mobile/refresh")) {
                refreshCalls += 1
                Http.Reply(200, authJson(NEW_ACCESS, NEW_REFRESH))
            } else {
                Http.Reply(401, JSONObject().put("code", "UNAUTHORIZED"))
            }
        }

        val result = manager.authorizedHttp("/api/v1/auth/me")

        assertEquals(1, refreshCalls)
        assertFalse(result.retried)
        assertTrue(result.refreshed)
        assertEquals(CloudPhase.CLOUD_EXPIRED, result.status.phase)
        assertEquals(CloudFailure.REAUTH_REQUIRED, result.status.failure)
        assertNotNull(manager.currentSessionForTest())
        assertTrue(manager.currentSessionForTest()?.terminal.isNullOrEmpty())
    }

    @Test fun second401AfterOneRetryRevokesWithoutSecondRefreshOrDeletingBusinessData() = runBlocking {
        val preferences = businessPrefs()
        val business = seedBusinessData(preferences)
        val secrets = MemorySecrets()
        seed(secrets, session())
        var refreshCalls = 0
        val manager = manager(secrets, preferences) { url, _, bearer, _, _ ->
            when {
                url.endsWith("/mobile/refresh") -> {
                    refreshCalls += 1
                    Http.Reply(200, authJson(NEW_ACCESS, NEW_REFRESH))
                }
                else -> Http.Reply(401, JSONObject().put("code", "UNAUTHORIZED"))
            }
        }

        val result = manager.authorizedHttp("/api/v1/auth/me")

        assertEquals(401, result.reply.status)
        assertTrue(result.retried)
        assertEquals(1, refreshCalls)
        assertEquals(CloudPhase.REVOKED, result.status.phase)
        assertEquals(CloudFailure.REVOKED, result.status.failure)
        assertTrue(result.status.needsReconnect)
        assertTrue(result.status.localDataUsable)
        assertEquals(AccountSession.TERMINAL_REVOKED, manager.currentSessionForTest()?.terminal)
        assertBusinessDataUnchanged(preferences, business)
    }

    @Test fun refresh401OnlyDegradesCloudAndKeepsLocalSessionsTasksMemoriesEvidenceDraftsSettings() = runBlocking {
        val preferences = businessPrefs()
        val business = seedBusinessData(preferences)
        val secrets = MemorySecrets()
        seed(secrets, session())
        val manager = manager(secrets, preferences) { url, _, _, _, _ ->
            if (url.endsWith("/mobile/refresh")) {
                Http.Reply(401, JSONObject().put("code", "UNAUTHORIZED"))
            } else {
                Http.Reply(401, JSONObject().put("code", "UNAUTHORIZED"))
            }
        }

        val result = manager.authorizedHttp("/api/v1/auth/me")

        assertEquals(401, result.reply.status)
        assertEquals(CloudPhase.REVOKED, manager.currentStatus().phase)
        assertTrue(manager.currentStatus().identity != null)
        assertTrue(manager.currentStatus().localDataUsable)
        assertBusinessDataUnchanged(preferences, business)
        assertNull(preferences.getString("desktopToken", null))
    }

    @Test fun transientRefreshFailuresStayOfflineCachedAndExplicitRetryCanRecover() = runBlocking {
        val cases = listOf(
            Triple(503, null as Http.TransportError?, CloudFailure.SERVER),
            Triple(0, Http.TransportError.TIMEOUT, CloudFailure.TIMEOUT),
            Triple(0, Http.TransportError.NETWORK, CloudFailure.NETWORK),
        )
        for ((status, transportError, expectedFailure) in cases) {
            val secrets = MemorySecrets()
            seed(secrets, session())
            var failing = true
            var refreshCalls = 0
            val manager = manager(secrets) { url, _, _, _, _ ->
                assertTrue(url.endsWith("/mobile/refresh"))
                refreshCalls += 1
                if (failing) Http.Reply(status, null, transportError)
                else Http.Reply(200, authJson(NEW_ACCESS, NEW_REFRESH))
            }

            val failed = manager.refreshNow()
            assertFalse(failed.ok)
            assertEquals(expectedFailure, failed.failure)
            assertEquals(CloudPhase.OFFLINE_CACHED, manager.currentStatus().phase)
            assertFalse(manager.currentStatus().needsReconnect)
            assertEquals(REFRESH, manager.currentSessionForTest()?.refreshToken)

            failing = false
            val recovered = manager.refreshNow()
            assertTrue(recovered.ok)
            assertEquals(2, refreshCalls)
            assertEquals(CloudPhase.ONLINE, manager.currentStatus().phase)
        }
    }

    @Test fun expiredRefreshAtRestartIsCloudExpiredAndRequiresReconnectButNotRevoked() {
        val secrets = MemorySecrets()
        val preferences = businessPrefs()
        val business = seedBusinessData(preferences)
        seed(secrets, session(refreshExpires = NOW - 1, accessExpires = NOW - 2))

        val manager = manager(secrets, preferences)

        assertEquals(CloudPhase.CLOUD_EXPIRED, manager.currentStatus().phase)
        assertEquals(CloudFailure.REAUTH_REQUIRED, manager.currentStatus().failure)
        assertTrue(manager.currentStatus().needsReconnect)
        assertEquals(AccountSession.TERMINAL_EXPIRED, manager.currentSessionForTest()?.terminal)
        assertBusinessDataUnchanged(preferences, business)
    }

    @Test fun storageFailureHasVisibleRepairGuidanceAndNeverClearsBusinessData() = runBlocking {
        val preferences = businessPrefs()
        val business = seedBusinessData(preferences)
        val secrets = MemorySecrets()
        seed(secrets, session())
        secrets.readFailures[MobileSessionVault.fieldKey("refresh_token")] = SecretReadStatus.UNAVAILABLE
        var networkCalls = 0
        val manager = manager(secrets, preferences) { _, _, _, _, _ ->
            networkCalls += 1
            Http.Reply(200, JSONObject())
        }

        assertEquals(CloudPhase.CLOUD_EXPIRED, manager.currentStatus().phase)
        assertEquals(CloudFailure.STORAGE, manager.currentStatus().failure)
        assertTrue(manager.currentStatus().recoveryRequired)
        assertTrue(manager.currentStatus().message.contains("修复云端登录"))
        val attempted = manager.authorizedHttp("/api/v1/auth/me")
        assertEquals(CloudFailure.STORAGE, attempted.status.failure)
        assertEquals(0, networkCalls)

        assertTrue(manager.repairCloudLogin())
        assertEquals(1, secrets.resetCount)
        assertEquals(CloudPhase.LOCAL_ONLY, manager.currentStatus().phase)
        assertBusinessDataUnchanged(preferences, business)
    }

    @Test fun wrongSiteSessionIsQuarantinedAndNeverSendsItsBearerToCurrentBuildSite() = runBlocking {
        val secrets = MemorySecrets()
        seed(secrets, session().copy(site = "https://other-site.test"))
        var networkCalls = 0
        val manager = manager(secrets) { _, _, bearer, _, _ ->
            networkCalls += 1
            assertEquals(ACCESS, bearer)
            Http.Reply(200, JSONObject())
        }

        assertEquals(CloudPhase.CLOUD_EXPIRED, manager.currentStatus().phase)
        assertEquals(CloudFailure.SITE_MISMATCH, manager.currentStatus().failure)
        assertTrue(manager.currentStatus().recoveryRequired)
        val result = manager.authorizedHttp("/api/v1/auth/me")
        assertEquals(0, networkCalls)
        assertEquals(CloudFailure.SITE_MISMATCH, result.status.failure)
        assertEquals(0, result.reply.status)
    }

    @Test fun legacyV2SessionMigratesButDeviceActivationRecordIsNeverUsedAsMobileAccess() = runBlocking {
        val secrets = MemorySecrets()
        val legacy = session().copy(site = SITE).toEncryptedJson().toString()
        secrets.values[AccountSessionManager.SESSION_KEY] = legacy
        secrets.values["account"] = JSONObject()
            .put("site", SITE)
            .put("access", "legacy_activation_token_must_not_become_mt_access")
            .put("device_code", "legacy-device-code")
            .toString()

        val manager = manager(secrets)

        assertEquals(CloudPhase.OFFLINE_CACHED, manager.currentStatus().phase)
        assertEquals(ACCESS, manager.currentSessionForTest()?.accessToken)
        assertFalse(secrets.values.containsKey(AccountSessionManager.SESSION_KEY))
        assertTrue(secrets.values.containsKey(MobileSessionVault.fieldKey("access_token")))
        assertTrue(secrets.values.containsKey("account"))
        assertTrue(secrets.values["account"]!!.contains("legacy_activation_token"))

        val anonymousSecrets = MemorySecrets()
        anonymousSecrets.values["account"] = secrets.values["account"]!!
        var calls = 0
        val anonymous = manager(anonymousSecrets) { _, _, _, _, _ ->
            calls += 1
            Http.Reply(200, JSONObject())
        }
        assertEquals(CloudPhase.LOCAL_ONLY, anonymous.currentStatus().phase)
        assertNull(anonymous.currentIdentity())
        val result = anonymous.authorizedHttp("/api/v1/auth/me")
        assertEquals(0, calls)
        assertEquals(401, result.reply.status)
        anonymous.logout()
        assertTrue(anonymousSecrets.values.containsKey("account"))
    }

    @Test fun logoutConfirmsMobileRevocationAndClearsOnlyMtFields() = runBlocking {
        val secrets = MemorySecrets()
        secrets.values["desktopToken"] = "desktop_pairing_secret_must_survive"
        secrets.values["mcpGrants"] = "desktop-grants"
        seed(secrets, session())
        val requests = mutableListOf<Request>()
        val manager = manager(secrets) { url, method, bearer, body, _ ->
            requests += Request(url, method, bearer, body)
            Http.Reply(200, JSONObject().put("revoked", true))
        }

        val result = manager.logout()

        assertTrue(result.ok)
        assertEquals(200, result.httpStatus)
        assertEquals("$SITE/api/v1/auth/mobile/logout", requests.single().url)
        assertEquals(ACCESS, requests.single().bearer)
        assertEquals(CloudPhase.LOCAL_ONLY, manager.currentStatus().phase)
        assertEquals(true, manager.currentStatus().serverLogoutConfirmed)
        assertFalse(secrets.values.keys.any { it.startsWith(MobileSessionVault.V3_PREFIX) })
        assertFalse(secrets.values.containsKey(AccountSessionManager.SESSION_KEY))
        assertEquals("desktop_pairing_secret_must_survive", secrets.values["desktopToken"])
        assertEquals("desktop-grants", secrets.values["mcpGrants"])
    }

    @Test fun logoutThenLoginRestoresMobileSessionWithoutTouchingDesktopCredential() = runBlocking {
        val secrets = MemorySecrets()
        secrets.values["desktopToken"] = "desktop_pairing_secret_must_survive_relogin"
        seed(secrets, session())
        var loginCalls = 0
        val manager = manager(secrets) { url, _, _, _, _ ->
            when {
                url.endsWith("/mobile/logout") -> Http.Reply(200, JSONObject().put("revoked", true))
                url.endsWith("/mobile/login") -> {
                    loginCalls += 1
                    Http.Reply(200, authJson(NEW_ACCESS, NEW_REFRESH))
                }
                else -> throw AssertionError(url)
            }
        }

        assertTrue(manager.logout().ok)
        assertEquals(CloudPhase.LOCAL_ONLY, manager.currentStatus().phase)
        assertNull(manager.currentIdentity())
        assertEquals("desktop_pairing_secret_must_survive_relogin", secrets.values["desktopToken"])
        assertFalse(secrets.values.keys.any { it.startsWith(MobileSessionVault.V3_PREFIX) })

        val login = manager.login("user@example.test", PASSWORD, "Android unit")

        assertTrue(login.ok)
        assertEquals(1, loginCalls)
        assertEquals(CloudPhase.ONLINE, manager.currentStatus().phase)
        assertEquals("user-1", manager.currentIdentity()?.userId)
        assertEquals(NEW_ACCESS, manager.currentSessionForTest()?.accessToken)
        assertEquals("desktop_pairing_secret_must_survive_relogin", secrets.values["desktopToken"])
    }

    @Test fun syncingAnotherOrgPersistsItsSnapshotWithoutReplacingCurrentlySelectedOrgView() = runBlocking {
        val preferences = prefs()
        val store = SharedPreferencesCloudSnapshotStore(preferences)
        store.save(CachedCloudSnapshot(
            schema = CachedCloudSnapshot.SCHEMA,
            site = SITE,
            userId = "user-1",
            orgId = "org-1",
            kind = "entitlement",
            fetchedAtMs = NOW - 1000,
            payload = JSONObject().put("entitlement", JSONObject().put("tier", "current-org")),
        ))
        val secrets = MemorySecrets()
        seed(secrets, session())
        val manager = manager(secrets, preferences) { url, _, _, _, _ ->
            when {
                url.contains("/entitlement") -> Http.Reply(
                    200, JSONObject().put("entitlement", JSONObject().put("tier", "other-org")),
                )
                url.contains("/models/catalog") -> Http.Reply(
                    200, JSONObject().put("models_catalog", org.json.JSONArray()),
                )
                else -> throw AssertionError(url)
            }
        }

        val entitlement = manager.syncEntitlement("org-2")
        val catalog = manager.syncCatalog("org-2")

        assertTrue(entitlement.ok)
        assertTrue(catalog.ok)
        assertEquals("org-1", manager.currentIdentity()?.selectedOrgId)
        assertEquals("org-1", manager.currentStatus().entitlement?.orgId)
        assertEquals("current-org", manager.currentStatus().entitlement?.payload
            ?.optJSONObject("entitlement")?.optString("tier"))
        assertEquals("org-2", store.load(SITE, "user-1", "org-2", "entitlement")?.orgId)
        assertEquals("org-2", store.load(SITE, "user-1", "org-2", "catalog")?.orgId)
    }

    @Test fun snapshotsAndCachedFailuresAreScopedToSiteUserAndSelectedOrg() = runBlocking {
        val preferences = prefs()
        val store = SharedPreferencesCloudSnapshotStore(preferences)
        fun snapshot(user: String, org: String, tier: String, site: String = SITE) = CachedCloudSnapshot(
            schema = CachedCloudSnapshot.SCHEMA,
            site = site,
            userId = user,
            orgId = org,
            kind = "entitlement",
            fetchedAtMs = NOW - 1000,
            payload = JSONObject().put("entitlement", JSONObject().put("tier", tier)),
        )
        store.save(snapshot("user-1", "org-1", "tier-u1-o1"))
        store.save(snapshot("user-1", "org-2", "tier-u1-o2"))
        store.save(snapshot("user-2", "org-1", "tier-u2-o1"))

        val secrets = MemorySecrets()
        seed(secrets, session())
        val manager = manager(secrets, preferences)
        assertEquals("tier-u1-o1", manager.currentStatus().entitlement?.payload
            ?.optJSONObject("entitlement")?.optString("tier"))
        manager.selectOrg("org-2")
        assertEquals("org-2", manager.currentIdentity()?.selectedOrgId)
        assertEquals("tier-u1-o2", manager.currentStatus().entitlement?.payload
            ?.optJSONObject("entitlement")?.optString("tier"))

        val loginTransport: CloudHttpTransport = { url, _, _, _, _ ->
            if (url.endsWith("/mobile/login")) {
                Http.Reply(200, authJson(ACCESS, REFRESH, userId = "user-2"))
            } else {
                Http.Reply(500, null)
            }
        }
        val other = manager(MemorySecrets(), preferences, transport = loginTransport)
        // Login establishes user-2; there must be no fallback to user-1's status/cache.
        assertTrue(other.login("user2@example.test", PASSWORD, "unit").ok)
        assertNull(other.currentStatus().entitlement)
        val failed = other.authorizedHttp("/api/v1/auth/me")
        assertFalse(failed.ok)
        assertNull(failed.status.entitlement)

        assertNull(store.load(SITE, "user-1", "org-1", "catalog"))
        assertNull(store.load("https://other-site.test", "user-1", "org-1", "entitlement"))
        assertNotNull(store.load(SITE, "user-1", "org-1", "entitlement"))
    }
}
