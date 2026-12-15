package app.marguerite.phone.ui

import android.graphics.SurfaceTexture
import android.media.MediaPlayer
import android.net.Uri
import android.view.Surface
import android.view.TextureView
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.compose.ui.zIndex
import app.marguerite.phone.AppModel
import app.marguerite.phone.R
import app.marguerite.phone.RpcPhase
import app.marguerite.phone.Status
import kotlinx.coroutines.delay

// ─────────────────────────────────────────────────────────────────────────────
// MallowDynamicStage — 动态头像展示位（独立展示位，**不替换**装扮形象）。
//
// 装扮形象（ui/MallowAvatar.kt：6 件真实绘制的装扮 + 像素级断言）继续用于页头 / 列表 /
// 解锁预览，一行不改；这里只是另开一个「舞台」放随包发布的状态片（res/raw）。
//
// 三条纪律：
//  1. 状态只由**真实事实**驱动（见 [rememberMallowStageSignal]），不是随机播放；
//     映射不到的一律落中性待机，绝不为「用上某支片」而编造状态（见 [mallowStageClipFor]）。
//  2. 零控件：舞台里没有任何可交互元素 —— 没有播放 / 暂停 / 切段按钮，没有状态选择器，
//     也没有看起来像按钮的字幕条。轮播完全由动画与协程驱动。
//  3. 降级不留空白：首帧静态图永远垫在最底下；减少动效为真、视频不可用、视频还没真的
//     播起来（未就绪）时，舞台里看得见的就只剩这张首帧图。
//
// 视觉：圆角方形（既有 Corner* 令牌）+ 1dp 描边（既有 line 令牌）+ 固定 1:1；片源是纯黑背景，
// 所以黑色是角色舞台的一部分，不是缺陷。
// ─────────────────────────────────────────────────────────────────────────────

/** 真实状态信号：每一项都对应 AppModel 里一个可观察的真实事实，不含随机。 */
enum class MallowStageSignal {
    /** 空闲：没有任何进行中的真实信号。 */
    IDLE,
    /** 还没有任何真实对话（首次见面）。 */
    FIRST_MEET,
    /** 正在等网关 / 桌面回包 —— 对话进行中在 APP 层唯一可观察的真实信号。 */
    AWAITING_REPLY,
    /** 有任务进行中。 */
    WORKING,
    /** 任务刚完成（本页观察到任务状态翻转为已完成）。 */
    CELEBRATING,
    /** 出错：本地数据损坏，或网关通道停在失败相位。 */
    FAILED,
    /** 未知信号：一律落中性待机，不得编造。 */
    UNKNOWN,
}

/**
 * 随包发布的状态片（res/raw）。只打包这 5 支 W 版；**异常态片没有打包**，
 * 所以出错一律落中性待机，而不是编一个「异常表情」。
 */
enum class MallowStageClip(val rawResId: Int) {
    IDLE(R.raw.mallow_idle_w),
    GREETING(R.raw.mallow_greeting_w),
    THINKING(R.raw.mallow_thinking_w),
    WORKING(R.raw.mallow_working_w),
    CELEBRATE(R.raw.mallow_celebrate_w),
}

/** 展示位结构规格：单一真源，测试钉它。 */
object MallowStageSpec {
    /** 叠放的视频层数（双层交叉淡入）。 */
    const val LAYERS = 2

    /** 首帧必须是待机（避免开屏黑闪）。 */
    val FIRST_CLIP = MallowStageClip.IDLE

    /** 状态停留时长（4–6 秒档）：取既有动效时长令牌，不另起一个数。 */
    val DWELL_MS = MotionDrift

    /** 淡入淡出时长（0.6–0.9 秒档）：同样取既有令牌。 */
    val FADE_MS = MotionHop

    /** 「任务刚完成」的庆祝窗口：只在本页观察到翻转时开启，到点自动收回。 */
    const val CELEBRATE_WINDOW_MS = 12_000L
}

/** 测试用的稳定标签（不出现在界面上）。 */
object MallowStageTags {
    const val STACK = "mallow-stage-video-stack"
    const val LAYER = "mallow-stage-video-layer"
    const val POSTER = "mallow-stage-poster"
}

/** 状态信号 → 随包片。映射不到（含未知、出错且没有对应片）一律落中性待机。 */
fun mallowStageClipFor(signal: MallowStageSignal): MallowStageClip = when (signal) {
    MallowStageSignal.IDLE -> MallowStageClip.IDLE
    MallowStageSignal.FIRST_MEET -> MallowStageClip.GREETING
    MallowStageSignal.AWAITING_REPLY -> MallowStageClip.THINKING
    MallowStageSignal.WORKING -> MallowStageClip.WORKING
    MallowStageSignal.CELEBRATING -> MallowStageClip.CELEBRATE
    // 出错：本次没有打包异常态片 → 落中性待机，不编造一个「异常」表情。
    MallowStageSignal.FAILED -> MallowStageClip.IDLE
    // 未知：一律中性待机。
    MallowStageSignal.UNKNOWN -> MallowStageClip.IDLE
}

/**
 * 真实事实 → 状态信号。优先级是确定的（不是随机，也不看心情）：
 * 出错 > 任务刚完成 > 正在等回包 > 有任务进行中 > 首次见面 > 空闲。
 */
fun mallowStageSignal(
    failed: Boolean,
    justCompleted: Boolean,
    awaitingReply: Boolean,
    taskRunning: Boolean,
    firstMeet: Boolean,
): MallowStageSignal = when {
    failed -> MallowStageSignal.FAILED
    justCompleted -> MallowStageSignal.CELEBRATING
    awaitingReply -> MallowStageSignal.AWAITING_REPLY
    taskRunning -> MallowStageSignal.WORKING
    firstMeet -> MallowStageSignal.FIRST_MEET
    else -> MallowStageSignal.IDLE
}

/** 展示位结构计划：层数 / 首帧片 / 目标片 / 停留与淡入淡出时长 / 是否搭视频舞台。 */
data class MallowStagePlan(
    val videoLayers: Int,
    val firstClip: MallowStageClip,
    val targetClip: MallowStageClip,
    val dwellMs: Int,
    val fadeMs: Int,
    val stage: Boolean,
)

/**
 * 减少动效为真、或视频不可用时：**一层视频都不放**，只剩底下的首帧静态图。
 * [stage] 只看减少动效 —— 视频舞台搭不搭与「视频能不能用」无关，
 * 这样「减少动效」与「视频放不出来」在结构上可区分（测试钉得住）。
 */
fun mallowStagePlan(
    signal: MallowStageSignal,
    reduceMotion: Boolean,
    videoAvailable: Boolean,
): MallowStagePlan = MallowStagePlan(
    videoLayers = if (reduceMotion || !videoAvailable) 0 else MallowStageSpec.LAYERS,
    firstClip = MallowStageSpec.FIRST_CLIP,
    targetClip = mallowStageClipFor(signal),
    dwellMs = MallowStageSpec.DWELL_MS,
    fadeMs = MallowStageSpec.FADE_MS,
    stage = !reduceMotion,
)

/** 首帧只有 0 号层可见（首帧片 = 待机），其余层不可见 —— 叠放从「一层可见」起步。 */
fun mallowStageInitialAlpha(slot: Int): Float = if (slot == 0) 1f else 0f

/** 叠放方式：正在淡入的那一层永远叠在最上面；被盖住的那一层保持不透明（交叉淡入不闪黑）。 */
fun mallowStageOnTop(slot: Int, frontSlot: Int): Boolean = slot == frontSlot

/**
 * 一层的最终不透明度 = 轮播给它的 alpha × 就绪度。
 * 视频还没真的播起来（未就绪 / 放不出来）时为 0 —— 露出底下的首帧静态图，绝不留黑场。
 */
fun mallowStageLayerAlpha(alpha: Float, ready: Boolean): Float = if (ready) alpha else 0f

/**
 * 从 AppModel 的真实事实推出状态信号。
 *
 *  · 出错 = 本地数据损坏告警非空，或网关通道停在失败相位（UNREACHABLE / RPC_UNAUTHORIZED）；
 *  · 任务刚完成 = 本页**观察到**任务状态翻转为已完成（进页前就完成的旧任务不算，不补一个假庆祝）；
 *  · 正在等回包 = 网关 / 桌面调用在飞（对话进行中在 APP 层唯一可观察的真实信号）；
 *  · 有任务进行中 = 存在 Status.DOING 的任务；
 *  · 首次见面 = 还没有任何真实对话。
 */
@Composable
fun rememberMallowStageSignal(model: AppModel): MallowStageSignal {
    val doneIds = remember(model.tasks) {
        model.tasks.filter { it.status == Status.DONE }.map { it.id }.toSet()
    }
    var seenDone by remember { mutableStateOf(doneIds) }
    var celebrating by remember { mutableStateOf(false) }
    LaunchedEffect(doneIds) {
        val fresh = doneIds - seenDone
        seenDone = doneIds
        if (fresh.isNotEmpty()) {
            celebrating = true
            delay(MallowStageSpec.CELEBRATE_WINDOW_MS)
            celebrating = false
        }
    }
    return mallowStageSignal(
        failed = model.localStorageWarning.isNotBlank() ||
            model.rpc.phase == RpcPhase.UNREACHABLE ||
            model.rpc.phase == RpcPhase.RPC_UNAUTHORIZED,
        justCompleted = celebrating,
        awaitingReply = model.rpc.busy || model.rpc.desktopSessionsBusy ||
            model.rpc.sandboxBusy || model.rpc.desktopDetailBusy || model.desktop.busy,
        taskRunning = model.tasks.any { it.status == Status.DOING },
        firstMeet = model.sessions.none { it.messages.isNotEmpty() },
    )
}

/**
 * 动态头像展示位：圆角方形舞台 + 1dp 描边 + 固定 1:1，零控件。
 * 底下的首帧静态图永远在；视频层按 [mallowStagePlan] 叠在上面并自动交叉淡入。
 */
@Composable
fun MallowDynamicStage(signal: MallowStageSignal, modifier: Modifier = Modifier) {
    val mq = LocalMq.current
    val reduceMotion = rememberReduceMotion()
    var videoAvailable by remember { mutableStateOf(true) }
    val plan = mallowStagePlan(signal, reduceMotion, videoAvailable)
    val shape = RoundedCornerShape(CornerLarge)
    Box(
        modifier
            .fillMaxWidth()
            .aspectRatio(1f)
            .clip(shape)
            // 片源是纯黑背景：黑色是角色舞台的一部分。
            .background(PureBlack)
            .border(1.dp, mq.line, shape),
    ) {
        // 首帧静态图永远垫在最底下：视频不可用 / 减少动效 / 还没播起来时，它就是全部。
        Image(
            painter = painterResource(R.drawable.mallow_stage_poster),
            contentDescription = null,
            contentScale = ContentScale.Fit,
            modifier = Modifier.fillMaxSize().testTag(MallowStageTags.POSTER),
        )
        if (plan.stage) {
            Box(Modifier.fillMaxSize().testTag(MallowStageTags.STACK)) {
                if (plan.videoLayers > 0) {
                    MallowStageVideoStack(
                        target = plan.targetClip,
                        layers = plan.videoLayers,
                        first = plan.firstClip,
                        dwellMs = plan.dwellMs,
                        fadeMs = plan.fadeMs,
                        onUnavailable = { videoAvailable = false },
                    )
                }
            }
        }
    }
}

/**
 * 双层视频叠放 + 自动交叉淡入轮播。
 *
 * 每拍：把「不可见的那一层」换到最上面并装上当前真实状态对应的片（让它先播起来 = 错开相位）→
 * 停留 [dwellMs] → 上面那层 0→1 淡入（下面那层保持不透明，所以是交叉淡入而不是闪黑）→
 * 被盖住的那层收成 0。首帧那一层是待机片。
 */
@Composable
private fun MallowStageVideoStack(
    target: MallowStageClip,
    layers: Int,
    first: MallowStageClip,
    dwellMs: Int,
    fadeMs: Int,
    onUnavailable: () -> Unit,
) {
    val clips = remember(layers) { mutableStateListOf(*Array(layers) { first }) }
    var frontSlot by remember { mutableIntStateOf(0) }
    val alphas = remember(layers) { List(layers) { Animatable(mallowStageInitialAlpha(it)) } }
    var ready by remember { mutableStateOf(false) }
    val latestTarget by rememberUpdatedState(target)

    LaunchedEffect(layers, ready) {
        // 视频还没真的播起来就不轮播：舞台只剩首帧静态图（不留黑场，也不空转）。
        if (!ready) return@LaunchedEffect
        while (true) {
            val incoming = (frontSlot + 1) % layers
            // 换到最上面：它此刻 alpha 为 0，不可见 → 换序不闪。
            frontSlot = incoming
            // 装片并先播起来（错开相位），可见的那一层不动。
            clips[incoming] = latestTarget
            // 状态停留够久再淡入。
            delay(dwellMs.toLong())
            // 交叉淡入：下面那层保持不透明。
            alphas[incoming].animateTo(1f, tween(fadeMs))
            // 上面那层已经完全盖住，下面那层收成 0（收起时不可见，不闪）。
            alphas[(incoming + 1) % layers].snapTo(0f)
        }
    }

    Box(Modifier.fillMaxSize()) {
        for (slot in 0 until layers) {
            MallowStageVideoLayer(
                clip = clips[slot],
                alpha = alphas[slot].value,
                onTop = mallowStageOnTop(slot, frontSlot),
                onReady = { ready = true },
                onUnavailable = onUnavailable,
            )
        }
    }
}

/**
 * 彻底放掉一层的播放器：停 → 复位 → 释放。任一步失败都不许影响别的层，也不许抛出去。
 */
private fun releaseMallowStagePlayer(player: MediaPlayer) {
    runCatching { player.setOnPreparedListener(null) }
    runCatching { player.setOnErrorListener(null) }
    runCatching { player.stop() }
    runCatching { player.reset() }
    runCatching { player.release() }
}

/**
 * 一层视频：框架 `TextureView` + `MediaPlayer`（不引 ExoPlayer / Coil / Lottie / Rive）。
 *
 * 为什么不用 `VideoView`：它内部是 SurfaceView —— 独立 surface 不服从父容器的圆角裁切，
 * alpha 混合在旧系统上也不可靠，于是交叉淡入会退化成硬切、圆角会变成方角。
 * TextureView 是普通 View：吃 alpha、吃父容器裁切、吃变换，仍是框架组件（零新依赖）。
 *
 * 换片只发生在不可见的那一层；就绪前保持不可见，放不出来就如实回落到底下的首帧静态图。
 */
@Composable
private fun MallowStageVideoLayer(
    clip: MallowStageClip,
    alpha: Float,
    onTop: Boolean,
    onReady: () -> Unit,
    onUnavailable: () -> Unit,
) {
    val context = LocalContext.current
    var player by remember { mutableStateOf<MediaPlayer?>(null) }
    var surface by remember { mutableStateOf<Surface?>(null) }
    var ready by remember { mutableStateOf(false) }
    val latestOnReady by rememberUpdatedState(onReady)
    val latestOnUnavailable by rememberUpdatedState(onUnavailable)

    fun dropPlayer() {
        val current = player
        player = null
        ready = false
        if (current != null) releaseMallowStagePlayer(current)
    }

    AndroidView(
        factory = { ctx ->
            TextureView(ctx).apply {
                // 不透明层会把底下的层吃成黑场：按非不透明合成，alpha 交叉淡入与圆角裁切才真的生效。
                isOpaque = false
                setSurfaceTextureListener(object : TextureView.SurfaceTextureListener {
                    override fun onSurfaceTextureAvailable(st: SurfaceTexture, width: Int, height: Int) {
                        surface = Surface(st)
                    }

                    override fun onSurfaceTextureSizeChanged(st: SurfaceTexture, width: Int, height: Int) = Unit

                    override fun onSurfaceTextureDestroyed(st: SurfaceTexture): Boolean {
                        // surface 没了就必须停并释放：不得泄漏播放器，也不得往死 surface 上画。
                        dropPlayer()
                        runCatching { surface?.release() }
                        surface = null
                        return true
                    }

                    override fun onSurfaceTextureUpdated(st: SurfaceTexture) = Unit
                })
            }
        },
        modifier = Modifier
            .fillMaxSize()
            .zIndex(if (onTop) 1f else 0f)
            .alpha(mallowStageLayerAlpha(alpha, ready))
            .testTag(MallowStageTags.LAYER),
    )
    LaunchedEffect(clip, surface) {
        val target = surface ?: return@LaunchedEffect
        // 换片：先收回不可见，等新片真的就绪再交给轮播。
        dropPlayer()
        val uri = runCatching {
            Uri.parse("android.resource://${context.packageName}/${clip.rawResId}")
        }.getOrNull()
        if (uri == null) {
            latestOnUnavailable()
            return@LaunchedEffect
        }
        val prepared = runCatching {
            val mp = MediaPlayer()
            player = mp
            mp.setSurface(target)
            mp.setDataSource(context, uri)
            mp.isLooping = true
            mp.setOnPreparedListener { preparedPlayer ->
                if (runCatching { preparedPlayer.start() }.isSuccess) {
                    ready = true
                    latestOnReady()
                } else {
                    latestOnUnavailable()
                }
            }
            mp.setOnErrorListener { _, _, _ -> latestOnUnavailable(); true }
            mp.prepareAsync()
        }.isSuccess
        if (!prepared) {
            dropPlayer()
            latestOnUnavailable()
        }
    }
    DisposableEffect(Unit) {
        onDispose {
            dropPlayer()
            runCatching { surface?.release() }
            surface = null
        }
    }
}
