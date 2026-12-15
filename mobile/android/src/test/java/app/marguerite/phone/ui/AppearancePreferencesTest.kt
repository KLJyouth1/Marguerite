package app.marguerite.phone.ui

import android.content.Context
import androidx.compose.material3.lightColorScheme
import app.marguerite.phone.AppModel
import app.marguerite.phone.KeyBridge
import app.marguerite.phone.PrivateStore
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey

/**
 * 个性化层（主题 / 动效 / 取色）偏好的纯逻辑与持久化契约。
 *
 * 判据不用墙钟、不依赖真实设备：全部走本机偏好文件的真实读写 + 重启回读（新实例 / 新 AppModel）。
 * 品牌锚点用「伪造的动态配色」验证 —— 它必然与品牌色不同，
 * 所以「动态取色不得覆盖品牌主色与强调色」这条断言不会因为碰巧同色而空转。
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class AppearancePreferencesTest {
    private class JceKeyBridge : KeyBridge {
        private val keys = linkedMapOf<String, SecretKey>()
        override fun getOrCreate(alias: String): SecretKey = keys.getOrPut(alias) {
            KeyGenerator.getInstance("AES").apply { init(256) }.generateKey()
        }
        override fun delete(alias: String) { keys.remove(alias) }
    }

    private fun prefs(name: String) =
        RuntimeEnvironment.getApplication().getSharedPreferences(name, Context.MODE_PRIVATE)

    private fun secrets(): PrivateStore =
        PrivateStore(RuntimeEnvironment.getApplication(), JceKeyBridge())

    // ── 应用内主题模式：三选一 + 持久化 + 重启回读 ───────────────────────────
    @Test fun themeModeDefaultsToSystemAndSurvivesRestart() {
        val preferences = prefs("appearance-theme")
        val model = AppModel(preferences, secrets())
        assertEquals("默认必须跟随系统", "system", model.theme)

        model.applyTheme("dark")
        assertEquals("dark", model.theme)
        assertEquals("切换必须落盘，否则重启就丢", "dark", preferences.getString("theme", null))
        assertEquals("重启后必须回读深色", "dark", AppModel(preferences, secrets()).theme)

        model.applyTheme("light")
        assertEquals("light", preferences.getString("theme", null))
        assertEquals("重启后必须回读浅色", "light", AppModel(preferences, secrets()).theme)

        model.applyTheme("system")
        assertEquals("system", preferences.getString("theme", null))
        assertEquals("重启后必须回读跟随系统", "system", AppModel(preferences, secrets()).theme)
    }

    @Test fun onlyExplicitModesOverrideSystemTheme() {
        assertTrue("显式深色必须压过系统浅色", resolveDark("dark", systemDark = false))
        assertFalse("显式浅色必须压过系统深色", resolveDark("light", systemDark = true))
        assertTrue("跟随系统：系统深色就是深色", resolveDark("system", systemDark = true))
        assertFalse("跟随系统：系统浅色就是浅色", resolveDark("system", systemDark = false))
        assertTrue("未知模式不得猜成浅色，必须跟随系统", resolveDark("weird", systemDark = true))
    }

    // ── 应用内「减少动效」：默认关 + 持久化 + 重启回读 ─────────────────────────
    @Test fun reduceMotionDefaultsToOffAndSurvivesRestart() {
        val preferences = prefs("appearance-motion")
        val store = AppearanceStore(preferences)
        assertFalse("应用内减少动效默认必须关闭", store.reduceMotion)

        store.applyReduceMotion(true)
        assertTrue(store.reduceMotion)
        assertTrue("必须写进本机偏好", preferences.getBoolean(AppearancePrefs.KEY_REDUCE_MOTION, false))
        assertTrue("重启后必须回读", AppearanceStore(preferences).reduceMotion)

        store.applyReduceMotion(false)
        assertFalse("关闭同样必须落盘", preferences.getBoolean(AppearancePrefs.KEY_REDUCE_MOTION, true))
        assertFalse("重启后必须回读关闭", AppearanceStore(preferences).reduceMotion)
    }

    // ── 应用内「跟随壁纸配色」：默认关 + 持久化 + 重启回读 ─────────────────────
    @Test fun dynamicColorDefaultsToOffAndSurvivesRestart() {
        val preferences = prefs("appearance-dynamic")
        val store = AppearanceStore(preferences)
        assertFalse("动态取色默认必须关闭", store.dynamicColor)

        store.applyDynamicColor(true)
        assertTrue("必须写进本机偏好", preferences.getBoolean(AppearancePrefs.KEY_DYNAMIC_COLOR, false))
        assertTrue("重启后必须回读", AppearanceStore(preferences).dynamicColor)

        store.applyDynamicColor(false)
        assertFalse("重启后必须回读关闭", AppearanceStore(preferences).dynamicColor)
    }

    // ── 单一真源：系统要求减少时，应用内开关永远不能把动效改回开启 ──────────────
    @Test fun appSwitchCanOnlyAddReductionAndNeverOverridesSystem() {
        assertTrue(
            "系统已要求减少动效时，应用内开关关着也必须是减少",
            resolveReduceMotion(systemRequestsReduce = true, appRequestsReduce = false),
        )
        assertTrue("应用内开关打开时必须减少", resolveReduceMotion(false, true))
        assertTrue("两边都要求减少时必须减少", resolveReduceMotion(true, true))
        assertFalse("两边都没要求时才动效全开", resolveReduceMotion(false, false))
    }

    @Test fun everyReaderSharesOneStoreInstance() {
        val preferences = prefs("appearance-single")
        val first = AppearanceStore.of(preferences)
        val second = AppearanceStore.of(preferences)
        assertSame("同一份本机偏好只许有一个实例（否则就是两个真源）", first, second)
        first.applyReduceMotion(true)
        assertTrue("写一处、其它读取方必须看到同一份状态", second.reduceMotion)
    }

    // ── 动态取色不得覆盖品牌主色与强调色 ─────────────────────────────────────
    @Test fun dynamicColorKeepsBrandPrimaryAndAccent() {
        val dynamic = lightColorScheme(
            primary = AppSky, onPrimary = AppSand, primaryContainer = AppMist, onPrimaryContainer = AppCream,
            tertiary = CsGold, onTertiary = CsPetalPink,
            secondary = AppIrisMint, onSecondary = AppCream, background = AppCream, surface = AppMist,
        )
        val merged = dynamic.withBrandAnchors(brandLightScheme)
        assertEquals("品牌主色不得被动态取色覆盖", brandLightScheme.primary, merged.primary)
        assertEquals("品牌主色上的前景色不得被覆盖", brandLightScheme.onPrimary, merged.onPrimary)
        assertEquals("品牌主色容器不得被覆盖", brandLightScheme.primaryContainer, merged.primaryContainer)
        assertEquals("品牌主色容器上的前景色不得被覆盖", brandLightScheme.onPrimaryContainer, merged.onPrimaryContainer)
        assertEquals("强调色不得被动态取色覆盖", brandLightScheme.tertiary, merged.tertiary)
        assertEquals("强调色上的前景色不得被覆盖", brandLightScheme.onTertiary, merged.onTertiary)
        // 非品牌角色必须真的来自动态配色：证明不是「整张表偷偷回落成品牌色」。
        assertEquals("非品牌角色应当由动态取色接管", AppIrisMint, merged.secondary)
        assertEquals("非品牌角色应当由动态取色接管", AppCream, merged.background)
    }

    @Test
    @Config(sdk = [30])
    fun dynamicColorIsUnavailableBelowAndroid12() {
        assertFalse("Android 12 以下必须如实报告不支持", dynamicColorSupported())
        assertNull("不支持时不得硬取系统动态配色", dynamicSchemeOrNull(RuntimeEnvironment.getApplication(), dark = false))
    }
}
