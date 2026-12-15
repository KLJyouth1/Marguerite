package app.marguerite.phone.ui

import android.content.Context
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.PlayArrow
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.snapshots.Snapshot
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.ComposeView
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.test.hasSetTextAction
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.unit.dp
import app.marguerite.phone.AppModel
import app.marguerite.phone.KeyBridge
import app.marguerite.phone.MainActivity
import app.marguerite.phone.PrivateStore
import app.marguerite.phone.Status
import app.marguerite.phone.Task
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import java.io.File
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey

/**
 * 动态头像展示位（ui/MallowDynamicStage.kt）的结构与状态映射护栏。
 *
 * **Robolectric 不能播放视频**：本文件只钉「结构 + 映射 + 降级 + 零控件」，
 * **不**把「视频真的在播」写成已验证 —— 真机播放、交叉淡入的实际观感、
 * 以及 SurfaceView 在旧系统上是否吃 alpha / 圆角裁切，都需要设备级取证。
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class MallowDynamicStageTest {
    private class JceKeyBridge : KeyBridge {
        private val keys = linkedMapOf<String, SecretKey>()
        override fun getOrCreate(alias: String): SecretKey = keys.getOrPut(alias) {
            KeyGenerator.getInstance("AES").apply { init(256) }.generateKey()
        }
        override fun delete(alias: String) { keys.remove(alias) }
    }

    @get:Rule
    val compose = createAndroidComposeRule<MainActivity>()

    private val repoRoot = File("../../").canonicalFile

    private fun appModel(tag: String): AppModel {
        val context = RuntimeEnvironment.getApplication()
        val prefs = context.getSharedPreferences("mallow-stage-$tag-${System.nanoTime()}", Context.MODE_PRIVATE)
        prefs.edit().clear().putBoolean("onboarded", true).putString("theme", "light").commit()
        return AppModel(prefs, PrivateStore(context, JceKeyBridge()))
    }

    private fun renderRaw(content: @Composable () -> Unit) {
        val activity = compose.activity
        activity.runOnUiThread {
            val view = ComposeView(activity)
            activity.setContentView(view)
            view.setContent {
                MargueriteTheme("light") { Box(Modifier.size(390.dp)) { content() } }
            }
        }
    }

    private fun render(content: @Composable () -> Unit) {
        renderRaw(content)
        compose.waitForIdle()
    }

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

    private fun specHolds(dwellMs: Int, fadeMs: Int): Boolean =
        dwellMs in 4_000..6_000 && fadeMs in 600..900

    private fun neutralIdleOnly(clip: MallowStageClip): Boolean = clip == MallowStageClip.IDLE

    // ── 打包：只这 5 支，且每一支都真的在包里 ────────────────────────────────

    @Test fun onlyFiveStateClipsArePackagedAndEveryOneOfThemIsReal() {
        val context = RuntimeEnvironment.getApplication()
        assertEquals("只打包 5 支 W 版状态片", 5, MallowStageClip.entries.size)
        mapOf(
            MallowStageClip.IDLE to "mallow_idle_w",
            MallowStageClip.GREETING to "mallow_greeting_w",
            MallowStageClip.THINKING to "mallow_thinking_w",
            MallowStageClip.WORKING to "mallow_working_w",
            MallowStageClip.CELEBRATE to "mallow_celebrate_w",
        ).forEach { (clip, entry) ->
            assertEquals("$clip 必须真的指向 res/raw/$entry", entry, context.resources.getResourceEntryName(clip.rawResId))
        }
        val packed = File(repoRoot, "mobile/android/src/main/res/raw")
            .listFiles { file -> file.isFile && file.extension == "mp4" }
            .orEmpty()
        assertEquals("res/raw 里只许有这 5 支片（不得把 48 支全打包）", 5, packed.size)
        assertTrue(
            "打包体积必须留在 APK 体积门禁（50–80 MB）的余量里，实际 ${packed.sumOf { it.length() }} 字节",
            packed.sumOf { it.length() } < 6_000_000L,
        )
        assertTrue(
            "首帧静态图必须真的在包里",
            File(repoRoot, "mobile/android/src/main/res/drawable-nodpi/mallow_stage_poster.jpg").isFile,
        )
    }

    // ── 结构：层数 / 叠放方式 / alpha 规格 / 首帧为待机 ──────────────────────

    @Test fun stageStacksTwoLayersStartsOnIdleAndCrossfadesWithinSpec() {
        val plan = mallowStagePlan(MallowStageSignal.IDLE, reduceMotion = false, videoAvailable = true)
        assertEquals("叠放两层视频", 2, plan.videoLayers)
        assertEquals("层数只有一个真源", MallowStageSpec.LAYERS, plan.videoLayers)
        assertEquals("首帧必须是待机（避免开屏黑闪）", MallowStageClip.IDLE, plan.firstClip)
        assertEquals("首帧只有 0 号层可见", 1f, mallowStageInitialAlpha(0), 0f)
        assertEquals("其余层首帧不可见", 0f, mallowStageInitialAlpha(1), 0f)
        assertTrue(
            "状态停留必须在 4–6 秒、淡入淡出必须在 0.6–0.9 秒，实际 ${plan.dwellMs} / ${plan.fadeMs}",
            specHolds(plan.dwellMs, plan.fadeMs),
        )
        // 叠放方式：正在淡入的那一层永远叠在最上面，被盖住的那一层保持不透明 → 交叉淡入不闪黑。
        assertTrue("淡入层必须叠在最上面", mallowStageOnTop(slot = 1, frontSlot = 1))
        assertFalse("被盖住的那一层不得叠在上面", mallowStageOnTop(slot = 0, frontSlot = 1))
    }

    @Test fun timingOutsideTheSpecIsRejected() {
        // 变异对照：把停留 / 淡入淡出挪出规格，同一套判据必须判红。
        val plan = mallowStagePlan(MallowStageSignal.IDLE, reduceMotion = false, videoAvailable = true)
        assertTrue(specHolds(plan.dwellMs, plan.fadeMs))
        assertFalse("停留 3 秒必须判红", specHolds(3_000, plan.fadeMs))
        assertFalse("淡入淡出 300ms 必须判红", specHolds(plan.dwellMs, 300))
    }

    @Test fun aLayerStaysInvisibleUntilItReallyPlays() {
        assertEquals("未就绪的层不得盖住底下的首帧静态图", 0f, mallowStageLayerAlpha(1f, ready = false), 0f)
        assertEquals("就绪后按轮播 alpha 显示", 1f, mallowStageLayerAlpha(1f, ready = true), 0f)
        assertEquals("淡入中的层按进度显示", 0.5f, mallowStageLayerAlpha(0.5f, ready = true), 0f)
    }

    // ── 状态映射：真实状态 → 正确的片；未知 / 无对应片 → 中性待机 ─────────────

    @Test fun everyRealSignalMapsToItsClipAndUnknownFallsBackToNeutralIdle() {
        assertEquals(MallowStageClip.IDLE, mallowStageClipFor(MallowStageSignal.IDLE))
        assertEquals(MallowStageClip.GREETING, mallowStageClipFor(MallowStageSignal.FIRST_MEET))
        assertEquals(MallowStageClip.THINKING, mallowStageClipFor(MallowStageSignal.AWAITING_REPLY))
        assertEquals(MallowStageClip.WORKING, mallowStageClipFor(MallowStageSignal.WORKING))
        assertEquals(MallowStageClip.CELEBRATE, mallowStageClipFor(MallowStageSignal.CELEBRATING))
        assertEquals(
            "出错没有打包异常态片 → 落中性待机，不编造一个异常表情",
            MallowStageClip.IDLE,
            mallowStageClipFor(MallowStageSignal.FAILED),
        )
        assertEquals(
            "未知一律落中性待机",
            MallowStageClip.IDLE,
            mallowStageClipFor(MallowStageSignal.UNKNOWN),
        )
        assertNotEquals("不得把未知接到庆祝上", MallowStageClip.CELEBRATE, mallowStageClipFor(MallowStageSignal.UNKNOWN))
        // 变异对照：同一套判据对「未知 → 庆祝」的映射必须判红。
        assertTrue("中性待机判据对当前映射必须成立", neutralIdleOnly(mallowStageClipFor(MallowStageSignal.UNKNOWN)))
        assertFalse("把未知映射到庆祝必须被判红", neutralIdleOnly(MallowStageClip.CELEBRATE))
    }

    @Test fun signalPriorityIsDeterministicAndComesFromRealFactsOnly() {
        assertEquals(MallowStageSignal.IDLE, mallowStageSignal(false, false, false, false, false))
        assertEquals("出错压过一切", MallowStageSignal.FAILED, mallowStageSignal(true, true, true, true, true))
        assertEquals("任务刚完成压过等回包与进行中", MallowStageSignal.CELEBRATING, mallowStageSignal(false, true, true, true, true))
        assertEquals("等回包压过进行中", MallowStageSignal.AWAITING_REPLY, mallowStageSignal(false, false, true, true, true))
        assertEquals("进行中压过首次见面", MallowStageSignal.WORKING, mallowStageSignal(false, false, false, true, true))
        assertEquals(MallowStageSignal.FIRST_MEET, mallowStageSignal(false, false, false, false, true))
    }

    @Test fun signalIsDerivedFromRealModelFacts() {
        val model = appModel("signal")
        var seen: MallowStageSignal? = null
        render { seen = rememberMallowStageSignal(model) }
        assertEquals("还没有任何真实对话 → 首次见面", MallowStageSignal.FIRST_MEET, seen)

        val doing = Task("t-doing", "进行中的任务", "", Status.DOING, 0L, emptyList(), "", 0L)
        model.addTask(doing)
        compose.waitForIdle()
        assertEquals("有任务进行中 → 工作中", MallowStageSignal.WORKING, seen)

        model.updateTask(doing.copy(status = Status.DONE))
        compose.waitForIdle()
        assertEquals("本页观察到任务刚完成 → 庆祝", MallowStageSignal.CELEBRATING, seen)
    }

    // ── 降级：减少动效 / 视频不可用 → 一层视频都不放，首帧静态图仍在 ─────────

    @Test fun reduceMotionOrUnavailableVideoDropsEveryVideoLayerButKeepsTheStillFrame() {
        val off = mallowStagePlan(MallowStageSignal.WORKING, reduceMotion = true, videoAvailable = true)
        assertEquals("减少动效为真时一层视频都不放", 0, off.videoLayers)
        assertFalse("减少动效为真时不搭视频舞台", off.stage)

        val broken = mallowStagePlan(MallowStageSignal.WORKING, reduceMotion = false, videoAvailable = false)
        assertEquals("视频不可用时一层视频都不放", 0, broken.videoLayers)
        assertEquals("降级只换呈现，目标片仍按真实状态给出", MallowStageClip.WORKING, broken.targetClip)
    }

    @Test fun reduceMotionShowsOnlyTheStillFrameAndNoVideoStack() {
        render {
            CompositionLocalProvider(LocalReduceMotion provides true) {
                MallowDynamicStage(MallowStageSignal.WORKING)
            }
        }
        compose.onAllNodesWithTag(MallowStageTags.POSTER).assertCountEquals(1)
        compose.onAllNodesWithTag(MallowStageTags.STACK).assertCountEquals(0)
        compose.onAllNodesWithTag(MallowStageTags.LAYER).assertCountEquals(0)
    }

    @Test fun playingStageKeepsTheStackAndTheStillFrameUnderneath() {
        // 反面读数：动效开着时视频舞台必须在 —— 否则上一条「减少动效下没有舞台」是空判。
        render {
            CompositionLocalProvider(LocalReduceMotion provides false) {
                MallowDynamicStage(MallowStageSignal.IDLE)
            }
        }
        compose.onAllNodesWithTag(MallowStageTags.POSTER).assertCountEquals(1)
        compose.onAllNodesWithTag(MallowStageTags.STACK).assertCountEquals(1)
    }

    @Test fun reduceMotionStartsNoAnimationWrites() {
        compose.mainClock.autoAdvance = false
        renderRaw {
            CompositionLocalProvider(LocalReduceMotion provides true) {
                MallowDynamicStage(MallowStageSignal.CELEBRATING)
            }
        }
        assertEquals("减少动效下不得启动任何动画写（第一段）", 0, writesWhileAdvancing(1_000))
        assertEquals("减少动效下不得启动任何动画写（第二段）", 0, writesWhileAdvancing(1_000))
    }

    // ── 零控件：舞台里没有任何可交互元素，也没有字幕条 ────────────────────────

    @Test fun stageCarriesNoPlaybackControls() {
        render {
            CompositionLocalProvider(LocalReduceMotion provides false) {
                MallowDynamicStage(MallowStageSignal.WORKING)
            }
        }
        compose.onAllNodes(hasClickAction()).assertCountEquals(0)
        compose.onAllNodes(hasSetTextAction()).assertCountEquals(0)
        compose.onAllNodes(SemanticsMatcher.expectValue(SemanticsProperties.Role, Role.Button)).assertCountEquals(0)
        compose.onAllNodes(SemanticsMatcher.keyIsDefined(SemanticsProperties.Text)).assertCountEquals(0)
    }

    @Test fun addingAPlayButtonWouldTurnTheGuardRed() {
        // 变异对照：往展示位里塞一个播放按钮，同一条判据必须抓得到。
        render {
            CompositionLocalProvider(LocalReduceMotion provides false) {
                Box(Modifier.size(390.dp)) {
                    MallowDynamicStage(MallowStageSignal.IDLE)
                    IconButton(onClick = {}) { Icon(Icons.Rounded.PlayArrow, "播放") }
                }
            }
        }
        assertTrue(
            "加一个播放按钮后，零控件判据必须抓得到可交互节点",
            compose.onAllNodes(hasClickAction()).fetchSemanticsNodes().isNotEmpty(),
        )
    }

    @Test fun stageSourceDeclaresNoControlsAndReadsTheSingleMotionSource() {
        val code = stripKotlinComments(
            File(repoRoot, "mobile/android/src/main/java/app/marguerite/phone/ui/MallowDynamicStage.kt")
                .readText(Charsets.UTF_8),
        )
        listOf(
            "clickable", "Button(", "IconButton", "TextButton", "FloatingActionButton",
            "Slider", "onClick", "Random",
        ).forEach { banned ->
            assertFalse("展示位源码不得含「$banned」（零控件 / 不做随机播放）", code.contains(banned))
        }
        assertTrue("必须读应用内「减少动效」单一真源", code.contains("rememberReduceMotion()"))
        assertTrue("叠放层数必须来自结构计划", code.contains("plan.videoLayers"))
    }

    // ── 视频层载体：TextureView + MediaPlayer（不是 VideoView / SurfaceView）──────

    private fun stageSource(): String = stripKotlinComments(
        File(repoRoot, "mobile/android/src/main/java/app/marguerite/phone/ui/MallowDynamicStage.kt")
            .readText(Charsets.UTF_8),
    )

    /**
     * 载体判据：视频层**不得**用 VideoView / SurfaceView（独立 surface 不服从父容器圆角裁切，
     * alpha 混合在旧系统上不可靠 → 交叉淡入退化成硬切、圆角变方角），
     * 且必须真的是 TextureView + MediaPlayer。
     */
    private fun surfaceFreeVideoLayer(code: String): Boolean =
        !code.contains("VideoView") && !code.contains("SurfaceView") &&
            code.contains("TextureView") && code.contains("MediaPlayer")

    /**
     * 释放 / 合成判据：靠 SurfaceTextureListener 绑定，并在 surface 销毁时停并释放播放器；
     * 层必须按非不透明合成，否则淡入时把底下的层吃成黑场。
     */
    private fun releasesPlayerWhenSurfaceGoesAway(code: String): Boolean =
        code.contains("setSurfaceTextureListener") &&
            code.contains("onSurfaceTextureDestroyed") &&
            code.contains("release()") &&
            code.contains("isOpaque = false")

    @Test fun videoLayerIsTextureViewPlusMediaPlayerAndNeverSurfaceBased() {
        val code = stageSource()
        assertTrue("视频层必须是 TextureView + MediaPlayer", surfaceFreeVideoLayer(code))
        // 变异对照：把载体换回 VideoView / SurfaceView，同一套判据必须判红。
        assertFalse("改回 VideoView 必须判红", surfaceFreeVideoLayer(code.replace("TextureView", "VideoView")))
        assertFalse("换成 SurfaceView 必须判红", surfaceFreeVideoLayer(code.replace("TextureView", "SurfaceView")))
        assertFalse("去掉 MediaPlayer 必须判红", surfaceFreeVideoLayer(code.replace("MediaPlayer", "Player")))
    }

    @Test fun videoLayerBindsAndReleasesItsPlayerWithTheSurfaceTexture() {
        val code = stageSource()
        assertTrue("必须绑定 surface 并在 surface 销毁时彻底释放", releasesPlayerWhenSurfaceGoesAway(code))
        assertTrue(
            "alpha 仍由叠放规格给出（交叉淡入不得退化成硬切）",
            code.contains("mallowStageLayerAlpha(alpha, ready)"),
        )
        // 变异对照：把销毁回调换成普通更新回调（= 播放器泄漏），同一套判据必须判红。
        assertFalse(
            "不释放播放器的实现必须判红",
            releasesPlayerWhenSurfaceGoesAway(code.replace("onSurfaceTextureDestroyed", "onSurfaceTextureUpdated")),
        )
        // 变异对照：层保持不透明（淡入时吃成黑场）必须判红。
        assertFalse(
            "不透明层必须判红",
            releasesPlayerWhenSurfaceGoesAway(code.replace("isOpaque = false", "isOpaque = true")),
        )
    }

    @Test fun playingStageStillStacksTwoLayersOnTheStillFrame() {
        // 换了载体之后，叠放两层仍必须在（结构读数；Robolectric 不播放视频，这里不判「真的在播」）。
        render {
            CompositionLocalProvider(LocalReduceMotion provides false) {
                MallowDynamicStage(MallowStageSignal.IDLE)
            }
        }
        compose.onAllNodesWithTag(MallowStageTags.POSTER).assertCountEquals(1)
        compose.onAllNodesWithTag(MallowStageTags.STACK).assertCountEquals(1)
        compose.onAllNodesWithTag(MallowStageTags.LAYER).assertCountEquals(MallowStageSpec.LAYERS)
    }

    // ── 圆角裁切：展示位自己带 clip，视频层搭在它里面 ──────────────────────────

    /** 取某个顶层函数的源码片段（到下一个顶层 `fun ` 为止），用来判「谁把谁包在里面」。 */
    private fun funBody(code: String, header: String): String {
        val start = code.indexOf(header)
        assertTrue("源码里必须能找到 $header", start >= 0)
        val rest = code.substring(start + header.length)
        val next = Regex("(?m)^(?:private |internal )?fun ").find(rest)
        return if (next == null) rest else rest.substring(0, next.range.first)
    }

    /**
     * 圆角裁切判据：展示位自己带 `clip(RoundedCornerShape(CornerLarge))`（既有圆角令牌），
     * 视频叠放必须搭在这个被裁切的展示位**里面**，且视频层载体是 `TextureView`。
     *
     * 裁切为什么写在祖先 Box 上就够（而不是必须挂到 AndroidView 自己的 modifier 链上）：
     * Compose 的 `AndroidView` 是 LayoutNode 节点，`AndroidViewHolder` 用自己 `coreModifier`
     * 里的 `drawBehind` 把 View **画进 Compose 画布**（`AndroidComposeView.drawAndroidView`），
     * 而 `AndroidViewsHandler.dispatchDraw` 是空实现 —— View 内容从不走 View 层级自绘，
     * 所以祖先图层的 `RenderNode.setClipToOutline` 裁得到它（见下一条用例钉住的前提）。
     */
    private fun clipsTheVideoStack(stage: String, layer: String): Boolean =
        stage.contains(".clip(") &&
            stage.contains("RoundedCornerShape(CornerLarge)") &&
            stage.contains("MallowStageVideoStack(") &&
            layer.contains("AndroidView(") &&
            layer.contains("TextureView(")

    @Test fun roundedClipSitsOnTheStageThatContainsTheVideoLayers() {
        val code = stageSource()
        val stage = funBody(code, "fun MallowDynamicStage(")
        val layer = funBody(code, "private fun MallowStageVideoLayer(")

        assertTrue(
            "展示位必须真的裁切、且用既有 CornerLarge 令牌，视频叠放必须搭在它里面",
            clipsTheVideoStack(stage, layer),
        )
        // 变异对照：把裁切整条摘掉 → 同一套判据必须判红。
        assertFalse("摘掉 clip 必须判红", clipsTheVideoStack(stage.replace(".clip(shape)", ""), layer))
        // 变异对照：绕过圆角令牌写裸 dp → 必须判红。
        assertFalse(
            "裸 dp 圆角必须判红",
            clipsTheVideoStack(
                stage.replace("RoundedCornerShape(CornerLarge)", "RoundedCornerShape(24.dp)"),
                layer,
            ),
        )
        // 变异对照：把视频叠放挪出被裁切的展示位 → 必须判红。
        assertFalse(
            "视频叠放脱离被裁切的展示位必须判红",
            clipsTheVideoStack(stage.replace("MallowStageVideoStack(", "VideoStackElsewhere("), layer),
        )
        // 变异对照：换成独立 surface 的载体（不服从父容器裁切）→ 必须判红。
        assertFalse(
            "换成 SurfaceView 载体必须判红",
            clipsTheVideoStack(stage, layer.replace("TextureView(", "SurfaceView(")),
        )
    }

    @Test fun androidViewContentIsDrawnIntoTheComposeCanvasSoTheAncestorClipReachesIt() {
        // 「祖先 clip 裁得到 AndroidView 内容」依赖两个前提，这里钉住它们：
        //  1. AndroidViewHolder 持有自己的 LayoutNode（内容随 Compose 画布绘制，不是 View 层级自绘）；
        //  2. AndroidViewsHandler 自己接管 dispatchDraw（空实现），因此不会绕过 Compose 图层另画一遍。
        // 哪天 Compose 退回「View 层级自绘」，这条判据会红 —— 届时必须重新取证，
        // 而不是继续假设圆角还有效。**本用例不证明圆角真的裁切了**，只证明前提仍成立。
        val holder = Class.forName("androidx.compose.ui.viewinterop.AndroidViewHolder")
        assertEquals(
            "AndroidView 必须持有自己的 LayoutNode（内容随 Compose 画布绘制）",
            "androidx.compose.ui.node.LayoutNode",
            holder.getDeclaredField("layoutNode").type.name,
        )
        val handler = Class.forName("androidx.compose.ui.platform.AndroidViewsHandler")
        assertNotNull(
            "AndroidViewsHandler 必须自己接管 dispatchDraw（不让 View 层级另画一遍）",
            handler.getDeclaredMethod("dispatchDraw", android.graphics.Canvas::class.java),
        )
    }
}
