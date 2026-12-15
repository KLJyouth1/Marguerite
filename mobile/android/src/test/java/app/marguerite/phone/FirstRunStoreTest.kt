package app.marguerite.phone

import android.content.Context
import androidx.datastore.core.DataStore
import androidx.datastore.preferences.core.Preferences
import androidx.datastore.preferences.core.edit
import androidx.datastore.preferences.core.stringPreferencesKey
import app.marguerite.phone.ui.RITUAL_PREFERENCE_KEY
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.flow.first
import org.junit.After
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import java.io.File

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class FirstRunStoreTest {
    @get:Rule
    val folder = TemporaryFolder()

    private lateinit var scope: CoroutineScope
    private lateinit var dataStore: DataStore<Preferences>
    private lateinit var legacy: android.content.SharedPreferences
    private lateinit var dataFile: File

    @Before fun setUp() {
        scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
        dataFile = File(folder.root, "first_run.preferences_pb")
        legacy = RuntimeEnvironment.getApplication()
            .getSharedPreferences("task115-first-run-${System.nanoTime()}", Context.MODE_PRIVATE)
    }

    @After fun tearDown() { scope.cancel() }

    private fun openStore(file: File = dataFile): FirstRunStore {
        dataStore = FirstRunState.createDataStore(scope) { file }
        return FirstRunStore(dataStore, legacy)
    }

    @Test fun freshInstallShowsRitualOnceAndMarkIsDurable() = runBlocking {
        val store = openStore()
        assertFalse(store.resolvedSeen())
        store.markSeen()
        assertTrue(store.resolvedSeen())

        scope.cancel()
        scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
        val reopened = openStore()
        assertTrue("DataStore 标记必须跨实例保留", reopened.resolvedSeen())
    }

    @Test fun upgradedOnboardedUserDoesNotSeeRitualEvenWithoutOldRitualKey() = runBlocking {
        legacy.edit().clear().putBoolean("onboarded", true).commit()
        val store = openStore()
        assertTrue(store.resolvedSeen())
        assertTrue("迁移结果应写入 DataStore", store.resolvedSeen())
    }

    @Test fun oldRitualSeenKeyAloneAlsoMigrates() = runBlocking {
        legacy.edit().clear().putBoolean(RITUAL_PREFERENCE_KEY, true).commit()
        assertTrue(openStore().resolvedSeen())
    }

    @Test fun explicitFalseInDataStoreWinsOverLegacyOnboarded() = runBlocking {
        legacy.edit().clear().putBoolean("onboarded", true).commit()
        dataStore = FirstRunState.createDataStore(scope) { dataFile }
        dataStore.edit { it[FirstRunState.RITUAL_SEEN] = false }
        val store = FirstRunStore(dataStore, legacy)
        assertFalse(store.resolvedSeen())
    }

    @Test fun wrongTypeInStateKeyFallsBackToLegacyWithoutCrash() = runBlocking {
        legacy.edit().clear().putBoolean("onboarded", true).commit()
        val store = openStore()
        dataStore.edit { it[stringPreferencesKey(RITUAL_STATE_KEY)] = "not-a-boolean" }
        assertTrue(store.resolvedSeen())
        assertTrue("同名坏类型应被移除并回填为 Boolean", store.resolvedSeen())
        assertTrue(dataStore.data.first()[FirstRunState.RITUAL_SEEN] == true)
    }

    @Test fun corruptedPreferencesFileUsesLegacyUpgradeState() = runBlocking {
        dataFile.writeBytes(byteArrayOf(0x00, 0x01, 0x02, 0x7f, 0x10, 0x20, 0x30))
        legacy.edit().clear().putBoolean("onboarded", true).commit()
        assertTrue(openStore().resolvedSeen())
    }

    @Test fun pureMigrationDistinguishesUnknownInvalidAndExplicitFalse() {
        assertFalse(resolveRitualSeen(null, false, false))
        assertTrue(resolveRitualSeen(null, true, false))
        assertTrue(resolveRitualSeen(null, false, true))
        assertFalse(resolveRitualSeen(false, true, true))
        assertTrue(resolveRitualSeen(true, false, false))
        assertTrue("损坏值不能让升级用户重播", resolveRitualSeen("broken", false, true))
        assertFalse("无老用户证据的损坏值可安全按全新安装处理", resolveRitualSeen("broken", false, false))
    }
}
