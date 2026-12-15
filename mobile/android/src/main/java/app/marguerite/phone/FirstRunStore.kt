package app.marguerite.phone

import android.content.Context
import android.content.SharedPreferences
import androidx.datastore.core.DataStore
import androidx.datastore.core.handlers.ReplaceFileCorruptionHandler
import androidx.datastore.preferences.core.Preferences
import androidx.datastore.preferences.core.booleanPreferencesKey
import androidx.datastore.preferences.core.edit
import androidx.datastore.preferences.core.emptyPreferences
import androidx.datastore.preferences.preferencesDataStore
import app.marguerite.phone.ui.RITUAL_PREFERENCE_KEY
import java.io.IOException
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.flow.catch
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch

/**
 * 首开仪式的独立状态真源。
 *
 * DataStore 只负责新状态；SharedPreferences 中的 ritual_seen_v1 / onboarded 是升级证据。
 * 损坏文件或类型错误不能把升级用户误判成全新安装。显式 false 是本版本写入的“首次未看”，
 * 优先于旧 onboarded，供全新安装与测试使用。
 */
const val RITUAL_STATE_KEY = "ritual_seen_v2"
private val Context.firstRunDataStore by preferencesDataStore(
    name = FirstRunState.FILE_NAME,
    corruptionHandler = ReplaceFileCorruptionHandler(produceNewData = { emptyPreferences() }),
)

class FirstRunStore(
    private val dataStore: DataStore<Preferences>,
    private val legacy: SharedPreferences,
) {
    suspend fun resolvedSeen(): Boolean {
        val stored = try {
            dataStore.data.catch { error ->
                // 单个值类型损坏由 preferences 的迁移/读取层抛出；IO 损坏由 corruption handler 处理。
                if (error is IOException || error is ClassCastException) emit(emptyPreferences()) else throw error
            }.first()[FirstRunState.RITUAL_SEEN]
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (_: Throwable) {
            null
        }
        val seen = resolveRitualSeen(
            stored = stored,
            legacyOnboarded = legacy.getBoolean("onboarded", false),
            legacyRitualSeen = legacy.getBoolean(RITUAL_PREFERENCE_KEY, false),
        )
        // 只在没有显式值时回填；绝不把用户的 false 覆盖成 true。
        if (stored == null && seen) {
            runCatching {
                dataStore.edit { prefs ->
                    // 损坏类型可能让整个 data flow 抛异常；先移除同名键再写 Boolean 完成自愈。
                    prefs.remove(FirstRunState.RITUAL_SEEN)
                    prefs[FirstRunState.RITUAL_SEEN] = true
                }
            }
        }
        return seen
    }

    suspend fun markSeen() {
        dataStore.edit { it[FirstRunState.RITUAL_SEEN] = true }
        // 同步旧键，避免降级到旧版本后每次启动重播（不删除用户其它偏好）。
        legacy.edit().putBoolean(RITUAL_PREFERENCE_KEY, true).apply()
    }

    fun markSeenAsync(scope: CoroutineScope) {
        scope.launch { runCatching { markSeen() } }
    }
}

object FirstRunState {
    val RITUAL_SEEN = booleanPreferencesKey(RITUAL_STATE_KEY)
    const val FILE_NAME = "first_run"

    /** 供测试注入同名键的错误类型；生产只读取 Boolean。 */
    fun createDataStore(scope: CoroutineScope, file: () -> java.io.File): DataStore<Preferences> =
        androidx.datastore.preferences.core.PreferenceDataStoreFactory.create(
            corruptionHandler = ReplaceFileCorruptionHandler(produceNewData = { emptyPreferences() }),
            scope = scope,
            produceFile = file,
        )
}

/** stored=null 表示从未写入或值不可读；非法值按“未知”处理，不能当成 false 重播。 */
fun resolveRitualSeen(stored: Any?, legacyOnboarded: Boolean, legacyRitualSeen: Boolean): Boolean {
    val explicit = stored as? Boolean
    if (explicit != null) return explicit
    return legacyOnboarded || legacyRitualSeen
}

fun firstRunStore(context: Context): FirstRunStore {
    val appContext = context.applicationContext
    return FirstRunStore(appContext.firstRunDataStore, appContext.getSharedPreferences("marguerite", Context.MODE_PRIVATE))
}
