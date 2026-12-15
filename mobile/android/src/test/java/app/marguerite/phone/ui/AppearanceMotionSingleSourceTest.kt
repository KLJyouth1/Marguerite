package app.marguerite.phone.ui

import android.content.Context
import android.provider.Settings
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.snapshots.Snapshot
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.ComposeView
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.unit.dp
import app.marguerite.phone.MainActivity
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/**
 * 应用内「减少动效」开关是**单一真源**：既有的无限动画站点（经 [rememberReduceMotion]）与
 * 新的设置行读的是同一个 [AppearanceStore] 实例；系统要求减少时，应用内开关不得把动效改回开启。
 *
 * 判据不用墙钟：固定测试时钟后数「推进时钟期间发生的全局快照写次数」——
 * 无限动画每帧写一次相位，静态终态一次都不写。
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class AppearanceMotionSingleSourceTest {
    @get:Rule
    val compose = createAndroidComposeRule<MainActivity>()

    private fun render(content: @Composable () -> Unit) {
        val activity = compose.activity
        activity.runOnUiThread {
            val view = ComposeView(activity)
            activity.setContentView(view)
            view.setContent { MargueriteTheme("light") { content() } }
        }
    }

    /** 推进测试时钟 [millis] 毫秒，返回期间发生的全局快照写次数。 */
    private fun writesWhileAdvancing(millis: Long): Int {
        var writes = 0
        val handle = Snapshot.registerGlobalWriteObserver { writes++ }
        try {
            compose.mainClock.advanceTimeBy(millis)
        } finally {
            handle.dispose()
        }
        return writes
    }

    private fun systemAnimatorScale(value: Float) {
        Settings.Global.putFloat(compose.activity.contentResolver, Settings.Global.ANIMATOR_DURATION_SCALE, value)
    }

    private val petals = listOf(
        PetalState("due", "到期", 1, true, null, ""),
        PetalState("check", "待核验", 2, true, null, ""),
    )

    // ── 应用内开关打开：既有动效站点全部落终态（没有任何显式 LocalReduceMotion 覆盖）──
    @Test fun appSwitchStopsInfiniteAnimationsAtExistingSites() {
        systemAnimatorScale(1f)
        val store = AppearanceStore.of(compose.activity)
        assertFalse("夹具前提：开关默认关闭", store.reduceMotion)
        store.applyReduceMotion(true)

        compose.mainClock.autoAdvance = false
        render { MallowAvatar(64.dp, MallowState.IDLE) }
        assertEquals("MallowAvatar：应用内开关打开时不得启动无限动画", 0, writesWhileAdvancing(1_000))
        assertEquals("MallowAvatar：第二段同样不得有写", 0, writesWhileAdvancing(1_000))

        render { TypingDots() }
        assertEquals("TypingDots：应用内开关打开时不得启动无限动画", 0, writesWhileAdvancing(1_000))

        render { PetalDaisy(petals, 96.dp) }
        assertEquals("PetalDaisy：应用内开关打开时不得启动无限动画", 0, writesWhileAdvancing(1_000))
    }

    // ── 两边都没要求减少：行为与现状一致，仍是无限动画 ─────────────────────────
    @Test fun appSwitchOffAndSystemDefaultKeepsInfiniteAnimations() {
        systemAnimatorScale(1f)
        val store = AppearanceStore.of(compose.activity)
        store.applyReduceMotion(false)

        compose.mainClock.autoAdvance = false
        render { MallowAvatar(64.dp, MallowState.IDLE) }
        assertTrue("两边都没要求减少时相位必须随测试时钟推进", writesWhileAdvancing(1_000) > 0)
        assertTrue("并且必须是无限动画（第二段仍在推进）", writesWhileAdvancing(1_000) > 0)
    }

    // ── 系统已要求减少：应用内开关关着也必须减少（开关不得覆盖系统）──────────────
    @Test fun systemDemandWinsOverAppSwitchOff() {
        systemAnimatorScale(0f)
        val store = AppearanceStore.of(compose.activity)
        store.applyReduceMotion(false)
        assertFalse("夹具前提：应用内开关是关的", store.reduceMotion)

        compose.mainClock.autoAdvance = false
        render { MallowAvatar(64.dp, MallowState.IDLE) }
        assertEquals("系统要求减少动效时，应用内开关不得把动效改回开启", 0, writesWhileAdvancing(1_000))
        assertEquals("系统要求减少动效时，第二段同样不得有写", 0, writesWhileAdvancing(1_000))
    }

    // ── 设置行：写的是同一个真源，开完既有动效站点当场落终态 ───────────────────
    @Test fun settingsRowsTogglePersistsAndDrivesAnimationSites() {
        systemAnimatorScale(1f)
        val activity = compose.activity
        val store = AppearanceStore.of(activity)
        assertFalse("夹具前提：开关默认关闭", store.reduceMotion)

        render { AppearanceSettingsRows() }
        compose.onNodeWithText("减少动效").assertExists()
        compose.onNodeWithText("跟随壁纸配色").assertExists()
        compose.onNodeWithText("关掉界面里一直循环播放的动画（头像、进度环、进场动效）。", substring = true).assertExists()
        compose.onNodeWithText("品牌蓝和强调橙不会被改掉", substring = true).assertExists()

        compose.onNodeWithText("减少动效").performClick()
        compose.waitForIdle()
        assertTrue("设置行必须改的是同一个真源", store.reduceMotion)
        assertTrue(
            "设置行必须落盘",
            activity.getSharedPreferences(AppearancePrefs.FILE, Context.MODE_PRIVATE)
                .getBoolean(AppearancePrefs.KEY_REDUCE_MOTION, false),
        )

        compose.mainClock.autoAdvance = false
        render { MallowAvatar(64.dp, MallowState.IDLE) }
        assertEquals("设置行打开后，既有动效站点不得启动无限动画", 0, writesWhileAdvancing(1_000))
    }

    // ── 动态取色：真实渲染后品牌锚点仍在 ─────────────────────────────────────
    @Test fun dynamicColorKeepsBrandAnchorsInRenderedTheme() {
        val activity = compose.activity
        val dynamic = dynamicSchemeOrNull(activity, dark = false)
        assertNotNull("夹具前提：Android 12 及以上应当取得到系统动态配色", dynamic)
        var primary: Color? = null
        var onPrimary: Color? = null
        var tertiary: Color? = null
        var secondary: Color? = null
        activity.runOnUiThread {
            val view = ComposeView(activity)
            activity.setContentView(view)
            view.setContent {
                MargueriteTheme("light", dynamicColor = true) {
                    val scheme = MaterialTheme.colorScheme
                    primary = scheme.primary
                    onPrimary = scheme.onPrimary
                    tertiary = scheme.tertiary
                    secondary = scheme.secondary
                }
            }
        }
        compose.waitForIdle()
        assertEquals("渲染后品牌主色不得被动态取色覆盖", brandLightScheme.primary, primary)
        assertEquals("渲染后品牌主色上的前景色不得被覆盖", brandLightScheme.onPrimary, onPrimary)
        assertEquals("渲染后强调色不得被动态取色覆盖", brandLightScheme.tertiary, tertiary)
        assertEquals("非品牌角色应当来自动态配色", dynamic!!.secondary, secondary)
    }

    @Test fun dynamicColorOffByDefaultKeepsBrandScheme() {
        val activity = compose.activity
        var primary: Color? = null
        var secondary: Color? = null
        activity.runOnUiThread {
            val view = ComposeView(activity)
            activity.setContentView(view)
            view.setContent {
                MargueriteTheme("light") {
                    primary = MaterialTheme.colorScheme.primary
                    secondary = MaterialTheme.colorScheme.secondary
                }
            }
        }
        compose.waitForIdle()
        assertEquals("默认关闭时必须是品牌主色", brandLightScheme.primary, primary)
        assertEquals("默认关闭时必须是品牌次色", brandLightScheme.secondary, secondary)
    }
}
