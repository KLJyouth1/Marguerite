package app.marguerite.phone

import android.content.Context
import androidx.test.core.app.ApplicationProvider
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class CustomModelStoreTest {
    private class JceBridge : KeyBridge {
        private val keys = linkedMapOf<String, SecretKey>()
        override fun getOrCreate(alias: String): SecretKey = keys.getOrPut(alias) {
            KeyGenerator.getInstance("AES").apply { init(256) }.generateKey()
        }
        override fun delete(alias: String) { keys.remove(alias) }
    }

    private fun prefs(): android.content.SharedPreferences = ApplicationProvider.getApplicationContext<Context>()
        .getSharedPreferences("custom-${System.nanoTime()}", Context.MODE_PRIVATE)

    private fun store(bridge: EncryptedStore, prefs: android.content.SharedPreferences = prefs()) =
        CustomModelStore(prefs, bridge, nowMs = { 1234L })

    private fun draft(name: String = "Local test", key: String = "unit-secret-key") = CustomModelDraft(
        displayName = name,
        baseUrl = "https://provider.example.test/v1",
        modelId = "model-a",
        apiKey = key,
        headersText = "X-Workspace: private-header-value",
    )

    @Test fun crudEncryptsKeyAndHeaderValuesRestartsAndIsolatesOwners() {
        val bridge = PrivateStore(ApplicationProvider.getApplicationContext(), JceBridge())
        val preferences = prefs()
        val store = store(bridge, preferences)
        val created = store.saveDraft(draft(), "user-a").getOrThrow()
        assertEquals(1, store.modelsForUser("user-a").size)
        assertEquals(0, store.modelsForUser("user-b").size)

        val rawConfig = preferences.getString("mt.custom.models.v1", "")
        assertFalse(rawConfig!!.contains("unit-secret-key"))
        assertFalse(rawConfig.contains("private-header-value"))
        assertTrue(rawConfig.contains("X-Workspace")) // names are non-secret; values are encrypted
        assertTrue(rawConfig.contains("header_names"))
        assertEquals("unit-secret-key", bridge.read(created.secretName()))
        assertTrue(bridge.read(created.headersSecretName()).contains("private-header-value"))

        // Simulated process restart: new store reads ordinary config and decrypts secrets.
        val restarted = store(bridge, preferences)
        val loaded = restarted.modelsForUser("user-a").single()
        assertEquals(created.id, loaded.id)
        assertEquals("https://provider.example.test/v1", loaded.baseUrl)
        assertEquals("X-Workspace", loaded.headers.keys.single())
        assertEquals("private-header-value", restarted.headersFor(loaded)["X-Workspace"])

        val edited = restarted.saveDraft(
            draft(name = "Renamed").copy(id = loaded.id, apiKey = "", apiKeyConfigured = true),
            "user-a", loaded,
        ).getOrThrow()
        assertEquals("Renamed", edited.displayName)
        assertEquals("unit-secret-key", bridge.read(edited.secretName()))
        assertTrue(restarted.setEnabled(edited, false))
        assertFalse(restarted.modelsForUser("user-a").single().enabled)
    }

    @Test fun deleteRemovesConfigAndBothSecretsAndOtherOwnerUntouched() {
        val bridge = PrivateStore(ApplicationProvider.getApplicationContext(), JceBridge())
        val store = store(bridge)
        val a = store.saveDraft(draft(), "user-a").getOrThrow()
        val b = store.saveDraft(draft(name = "B"), "user-b").getOrThrow()
        assertTrue(store.delete(a))
        assertEquals(emptyList<CustomModel>(), store.modelsForUser("user-a"))
        assertEquals(1, store.modelsForUser("user-b").size)
        assertEquals(SecretReadStatus.MISSING, bridge.readSecret(a.secretName()).status)
        assertEquals(SecretReadStatus.MISSING, bridge.readSecret(a.headersSecretName()).status)
        assertEquals("unit-secret-key", bridge.read(b.secretName()))
    }

    @Test fun publicHttpAndProtectedAuthorizationHeadersAreRejectedBeforeSave() {
        val bridge = PrivateStore(ApplicationProvider.getApplicationContext(), JceBridge())
        val store = store(bridge)
        val http = store.saveDraft(draft().copy(baseUrl = "http://remote.example.test/v1"), "user-a")
        assertTrue(http.isFailure)
        assertTrue(http.exceptionOrNull()!!.message!!.contains("HTTPS"))
        val auth = store.saveDraft(draft().copy(headersText = "Authorization: Bearer malicious"), "user-a")
        assertTrue(auth.isFailure)
        assertTrue(auth.exceptionOrNull()!!.message!!.contains("受保护"))
        assertTrue(store.models.isEmpty())
    }

    @Test fun corruptedConfigIsNotOverwrittenOnLoad() {
        val bridge = PrivateStore(ApplicationProvider.getApplicationContext(), JceBridge())
        val preferences = prefs()
        preferences.edit().putString("mt.custom.models.v1", "{not-json").commit()
        val store = store(bridge, preferences)
        assertTrue(store.models.isEmpty())
        assertTrue(store.storageWarning.contains("损坏"))
        assertEquals("{not-json", preferences.getString("mt.custom.models.v1", null))
    }
}
