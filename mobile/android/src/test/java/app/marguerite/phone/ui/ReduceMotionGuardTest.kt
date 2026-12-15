package app.marguerite.phone.ui

import android.content.Context
import android.provider.Settings
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.snapshots.Snapshot
import androidx.compose.ui.platform.ComposeView
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.unit.dp
import app.marguerite.phone.AppModel
import app.marguerite.phone.CloudPhase
import app.marguerite.phone.CloudStatus
import app.marguerite.phone.KeyBridge
import app.marguerite.phone.MainActivity
import app.marguerite.phone.PrivateStore
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey

/**
 * reduced-motion 守卫：系统「动画时长」被关到 0 时，任何站点都不得启动无限动画，直接落终态。
 *
 * 判据不用墙钟：把测试时钟固定住（[androidx.compose.ui.test.MainTestClock.autoAdvance] = false），
 * 再数「推进时钟期间发生的全局快照写次数」—— 无限动画每帧都会写一次相位状态，静态终态一次都不写。
 * 分两段推进是为了证明它**仍在继续**（无限），而不是一次性动画的尾巴。
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class ReduceMotionGuardTest {
    @get:Rule
    val compose = createAndroidComposeRule<MainActivity>()

    private class JceKeyBridge : KeyBridge {
        private val keys = linkedMapOf<String, SecretKey>()
        override fun getOrCreate(alias: String): SecretKey = keys.getOrPut(alias) {
            KeyGenerator.getInstance("AES").apply { init(256) }.generateKey()
        }
        override fun delete(alias: String) { keys.remove(alias) }
    }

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

    private fun assertNoInfiniteAnimation(site: String, windowMs: Long = 1_000, content: @Composable () -> Unit) {
        compose.mainClock.autoAdvance = false
        render { CompositionLocalProvider(LocalReduceMotion provides true) { content() } }
        val first = writesWhileAdvancing(windowMs)
        val second = writesWhileAdvancing(windowMs)
        assertEquals("$site：动画关闭时不得启动无限动画（第一段写次数）", 0, first)
        assertEquals("$site：动画关闭时不得启动无限动画（第二段写次数）", 0, second)
    }

    private fun assertStillAnimating(site: String, windowMs: Long = 1_000, content: @Composable () -> Unit) {
        compose.mainClock.autoAdvance = false
        render { CompositionLocalProvider(LocalReduceMotion provides false) { content() } }
        val first = writesWhileAdvancing(windowMs)
        val second = writesWhileAdvancing(windowMs)
        assertTrue("$site：动画开启时相位必须随测试时钟推进（第一段写次数=$first）", first > 0)
        assertTrue("$site：动画开启时必须是无限动画（第二段仍在推进，写次数=$second）", second > 0)
    }

    private val petals = listOf(
        PetalState("due", "到期", 1, true, null, ""),
        PetalState("check", "待核验", 2, true, null, ""),
        PetalState("cal", "日程", 0, false, null, ""),
    )

    // ── 动画关闭：不启动无限动画，直接落终态 ──────────────────────────────
    @Test fun mallowAvatarStartsNoInfiniteAnimationWhenAnimationsAreOff() =
        assertNoInfiniteAnimation("MallowAvatar") { MallowAvatar(64.dp, MallowState.IDLE) }

    @Test fun mallowFigureTypingStartsNoInfiniteAnimationWhenAnimationsAreOff() =
        assertNoInfiniteAnimation("MallowFigure(TYPING)") {
            MallowFigure(96.dp, MallowState.WORKING, MallowPose.TYPING)
        }

    @Test fun otterWindowStartsNoInfiniteAnimationWhenAnimationsAreOff() =
        assertNoInfiniteAnimation("OtterWindow") {
            OtterWindow(36.dp, MallowState.IDLE, MallowPose.HALF, null) {}
        }

    @Test fun petalDaisyStartsNoInfiniteAnimationWhenAnimationsAreOff() =
        assertNoInfiniteAnimation("PetalDaisy") { PetalDaisy(petals, 96.dp) }

    @Test fun typingDotsStartNoInfiniteAnimationWhenAnimationsAreOff() =
        assertNoInfiniteAnimation("TypingDots") { TypingDots() }

    @Test fun petalCelebrationStartsNoInfiniteAnimationWhenAnimationsAreOff() =
        assertNoInfiniteAnimation("PetalCelebration") { PetalCelebration() }

    // 启动页 1.2s 后才开始淡出；窗口压在 400ms，避免把一次性淡出动画算进来。
    @Test fun cloudseaSplashStartsNoInfiniteAnimationWhenAnimationsAreOff() =
        assertNoInfiniteAnimation("CloudseaSplash", windowMs = 400) { CloudseaSplash() }

    // ── 动画开启：行为与现状一致，仍是无限动画 ──────────────────────────────
    @Test fun mallowAvatarStillAnimatesWhenAnimationsAreOn() =
        assertStillAnimating("MallowAvatar") { MallowAvatar(64.dp, MallowState.IDLE) }

    @Test fun mallowFigureTypingStillAnimatesWhenAnimationsAreOn() =
        assertStillAnimating("MallowFigure(TYPING)") {
            MallowFigure(96.dp, MallowState.WORKING, MallowPose.TYPING)
        }

    @Test fun otterWindowStillAnimatesWhenAnimationsAreOn() =
        assertStillAnimating("OtterWindow") {
            OtterWindow(36.dp, MallowState.IDLE, MallowPose.HALF, null) {}
        }

    @Test fun petalDaisyStillAnimatesWhenAnimationsAreOn() =
        assertStillAnimating("PetalDaisy") { PetalDaisy(petals, 96.dp) }

    @Test fun typingDotsStillAnimateWhenAnimationsAreOn() =
        assertStillAnimating("TypingDots") { TypingDots() }

    @Test fun petalCelebrationStillAnimatesWhenAnimationsAreOn() =
        assertStillAnimating("PetalCelebration") { PetalCelebration() }

    @Test fun cloudseaSplashStillAnimatesWhenAnimationsAreOn() =
        assertStillAnimating("CloudseaSplash", windowMs = 400) { CloudseaSplash() }

    // ── 单一真源：真的读系统设置（不显式指定时） ───────────────────────────
    @Test fun systemAnimatorScaleZeroStopsInfiniteAnimations() {
        val context = RuntimeEnvironment.getApplication()
        Settings.Global.putFloat(context.contentResolver, Settings.Global.ANIMATOR_DURATION_SCALE, 0f)
        compose.mainClock.autoAdvance = false
        render { MallowAvatar(64.dp, MallowState.IDLE) }
        assertEquals("系统动画关到 0 时不得启动无限动画", 0, writesWhileAdvancing(1_000))
        assertEquals("系统动画关到 0 时不得启动无限动画（第二段）", 0, writesWhileAdvancing(1_000))
    }

    @Test fun systemAnimatorScaleOneKeepsInfiniteAnimations() {
        val context = RuntimeEnvironment.getApplication()
        Settings.Global.putFloat(context.contentResolver, Settings.Global.ANIMATOR_DURATION_SCALE, 1f)
        compose.mainClock.autoAdvance = false
        render { MallowAvatar(64.dp, MallowState.IDLE) }
        assertTrue("系统动画开启时相位必须随测试时钟推进", writesWhileAdvancing(1_000) > 0)
        assertTrue("系统动画开启时必须是无限动画", writesWhileAdvancing(1_000) > 0)
    }

    // ── Material3 不确定态进度环（内部就是无限动画）：账户登录 / 用量读取两处 ──────
    @Test fun accountLoginProgressStartsNoInfiniteAnimationWhenAnimationsAreOff() =
        assertNoInfiniteAnimation("AccountCenter(login-progress)") {
            AccountCenterContent(
                status = CloudStatus(phase = CloudPhase.AUTHENTICATING),
                legacy = LegacyDeviceUi(),
                desktopPaired = false,
                desktopNeedsReauth = false,
                desktopLastSyncMs = 0L,
                desktopNotice = "",
                site = "https://account.example.test",
                onLogin = { _, _ -> true },
                onLogout = {},
                onRefreshEntitlement = {},
                onRefreshSession = {},
                onRepair = {},
                onSelectOrg = {},
                onLegacyForget = {},
                onOpenWebsite = {},
                onOpenPairing = {},
            )
        }

    @Test fun usageLoadingProgressStartsNoInfiniteAnimationWhenAnimationsAreOff() =
        assertNoInfiniteAnimation("UsagePanel(usage-loading)") {
            UsagePanel(UsagePanelState(UsageBlockState.Loading, UsageBlockState.Loading))
        }

    @Test fun accountLoginProgressStillAnimatesWhenAnimationsAreOn() =
        assertStillAnimating("AccountCenter(login-progress)") {
            AccountCenterContent(
                status = CloudStatus(phase = CloudPhase.AUTHENTICATING),
                legacy = LegacyDeviceUi(),
                desktopPaired = false,
                desktopNeedsReauth = false,
                desktopLastSyncMs = 0L,
                desktopNotice = "",
                site = "https://account.example.test",
                onLogin = { _, _ -> true },
                onLogout = {},
                onRefreshEntitlement = {},
                onRefreshSession = {},
                onRepair = {},
                onSelectOrg = {},
                onLegacyForget = {},
                onOpenWebsite = {},
                onOpenPairing = {},
            )
        }

    @Test fun usageLoadingProgressStillAnimatesWhenAnimationsAreOn() =
        assertStillAnimating("UsagePanel(usage-loading)") {
            UsagePanel(UsagePanelState(UsageBlockState.Loading, UsageBlockState.Loading))
        }

    // ── 生活渠道链路：本身没有任何无限动画（钉住，防止以后悄悄加进来） ───────
    @Test fun lifeScreenPathStartsNoInfiniteAnimation() {
        val context = RuntimeEnvironment.getApplication()
        context.getSharedPreferences("marguerite", Context.MODE_PRIVATE)
            .edit().putBoolean("onboarded", true).putBoolean("ritual_seen_v1", true).commit()
        val prefs = context.getSharedPreferences("reduce-motion-guard", Context.MODE_PRIVATE)
        prefs.edit().clear().putBoolean("onboarded", true).commit()
        val model = AppModel(prefs, PrivateStore(context, JceKeyBridge()))
        val nav = Navigator().apply { go(Route.Life) }
        compose.mainClock.autoAdvance = false
        render { LifeScreen(model, nav) }
        assertEquals("LifeScreen 链路不得存在无限动画", 0, writesWhileAdvancing(1_000))
        assertEquals("LifeScreen 链路不得存在无限动画（第二段）", 0, writesWhileAdvancing(1_000))
    }
}
