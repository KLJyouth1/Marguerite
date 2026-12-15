package app.marguerite.phone

import android.content.Context
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class LocalDataIndependenceTest {
    private class JceKeyBridge : KeyBridge {
        private val keys = linkedMapOf<String, SecretKey>()
        override fun getOrCreate(alias: String): SecretKey = keys.getOrPut(alias) {
            KeyGenerator.getInstance("AES").apply { init(256) }.generateKey()
        }
        override fun delete(alias: String) { keys.remove(alias) }
    }

    @Before fun clearSealedPrefs() {
        prefs("sealed").edit().clear().commit()
    }

    private fun secrets(): PrivateStore = PrivateStore(RuntimeEnvironment.getApplication(), JceKeyBridge())
    private fun prefs(name: String) = RuntimeEnvironment.getApplication()
        .getSharedPreferences(name, Context.MODE_PRIVATE)

    private fun revokedSession() = AccountSession(
        site = OfficialAccount.SITE,
        userId = "local-user",
        accessToken = "",
        refreshToken = "",
        accessExpiresAtMs = 0L,
        refreshExpiresAtMs = 0L,
        identity = AccountIdentity(
            userId = "local-user",
            email = "local@example.test",
            memberships = listOf(OrgMembership("org-local", "owner", "本地组织", "personal")),
            selectedOrgId = "org-local",
        ),
        terminal = AccountSession.TERMINAL_REVOKED,
    )

    @Test fun anonymousExpiredAndOfflineCachedAllAllowSessionEditingWithoutLoginGate() {
        val phases = listOf(CloudPhase.LOCAL_ONLY, CloudPhase.CLOUD_EXPIRED, CloudPhase.OFFLINE_CACHED)
        phases.forEachIndexed { index, expectedPhase ->
            val preferences = prefs("local-phase-$index-${System.nanoTime()}")
            val vault = secrets()
            if (expectedPhase != CloudPhase.LOCAL_ONLY) {
                val terminal = if (expectedPhase == CloudPhase.CLOUD_EXPIRED) {
                    AccountSession.TERMINAL_EXPIRED
                } else {
                    ""
                }
                val session = AccountSession(
                    site = OfficialAccount.SITE,
                    userId = "phase-user-$index",
                    accessToken = if (terminal.isEmpty()) "access" else "",
                    refreshToken = if (terminal.isEmpty()) "refresh" else "",
                    accessExpiresAtMs = if (terminal.isEmpty()) System.currentTimeMillis() + 60_000 else 0L,
                    refreshExpiresAtMs = if (terminal.isEmpty()) System.currentTimeMillis() + 86_400_000 else 0L,
                    identity = AccountIdentity("phase-user-$index", "phase$index@example.test"),
                    terminal = terminal,
                )
                assertTrue(MobileSessionVault(vault).save(session))
            }

            val model = AppModel(preferences, vault)
            assertEquals(expectedPhase, model.cloud.currentStatus().phase)
            assertTrue(model.cloud.currentStatus().localDataUsable)
            val session = model.newSession("本地会话-$index")
            model.appendMessage(session.id, Message("user", "离线可编辑-$index", index + 1L))
            model.renameSession(session.id, "已编辑-$index")

            assertEquals("已编辑-$index", model.sessions.single().title)
            assertEquals("离线可编辑-$index", model.sessions.single().messages.single().text)
            assertEquals(
                "离线可编辑-$index",
                preferences.getString("sessions", null)?.let { org.json.JSONArray(it) }
                    ?.getJSONObject(0)?.getJSONArray("messages")?.getJSONObject(0)?.getString("text"),
            )
        }
    }

    @Test fun revokedCloudAndLogoutNeverBlockOrEraseLocalWorkspaceAndDataSurviveRestart() = runBlocking {
        val preferences = prefs("local-independence-${System.nanoTime()}")
        val vault = secrets()
        assertTrue(MobileSessionVault(vault).save(revokedSession()))
        preferences.edit()
            .putString("draft_composer", "尚未发送的本地草稿")
            .putString("work_mode", "office")
            .putBoolean("notifications", true)
            .commit()

        val model = AppModel(preferences, vault)
        assertEquals(CloudPhase.REVOKED, model.cloud.currentStatus().phase)
        assertTrue(model.cloud.currentStatus().localDataUsable)

        model.addTask(Task(
            "task-local", "离线任务", "", Status.TODO, 0L, emptyList(), "离线备注", 1L,
        ))
        model.addMemory("离线记忆", "事实")
        model.addEvidence(Evidence("evidence-local", "离线证据", "", "网页", Trust.CHECK, "", 1L))
        val session = model.newSession("离线会话")
        model.appendMessage(session.id, Message("user", "离线消息", 2L))
        model.applyTheme("dark")

        assertEquals(1, model.tasks.size)
        assertEquals(1, model.memories.size)
        assertEquals(1, model.evidence.size)
        assertEquals("离线会话", model.sessions.single().title)
        assertEquals("dark", model.theme)
        assertTrue(model.cloud.currentStatus().pendingLocalChanges >= 4)

        val logout = model.cloud.logout()
        assertTrue(logout.ok)
        assertEquals(CloudPhase.LOCAL_ONLY, model.cloud.currentStatus().phase)
        assertEquals(1, model.tasks.size)
        assertEquals(1, model.memories.size)
        assertEquals(1, model.evidence.size)
        assertEquals("离线消息", model.sessions.single().messages.single().text)
        assertEquals("尚未发送的本地草稿", preferences.getString("draft_composer", null))
        assertEquals("office", preferences.getString("work_mode", null))
        assertEquals("dark", preferences.getString("theme", null))

        val restarted = AppModel(preferences, vault)
        assertEquals(CloudPhase.LOCAL_ONLY, restarted.cloud.currentStatus().phase)
        assertEquals("离线任务", restarted.tasks.single().title)
        assertEquals("离线记忆", restarted.memories.single().text)
        assertEquals("离线证据", restarted.evidence.single().title)
        assertEquals("离线消息", restarted.sessions.single().messages.single().text)
        assertEquals("尚未发送的本地草稿", preferences.getString("draft_composer", null))
        assertEquals("dark", restarted.theme)
        assertEquals(4, restarted.cloud.currentStatus().pendingLocalChanges)
    }
}
