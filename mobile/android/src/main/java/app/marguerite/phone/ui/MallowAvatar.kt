package app.marguerite.phone.ui

import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.rotate
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.cos
import kotlin.math.min
import kotlin.math.sin

// ─────────────────────────────────────────────────────────────────────────────
// MallowAvatar — 水獭 Mallow 的分层骨骼绘制（2.0）。
//
// 状态全集与 webui DollCompanion / workbench MallowApp 的 15 态对齐：
//   idle listening thinking working done error celebrating
//   looking puzzled dozing petted proud shy greeting attentive
// 手机端只由**真实信号**驱动（thinking=回复生成中、working=任务进行、dozing=深夜、
// error=操作失败、done=任务刚完成），没有信号的状态绝不凭空摆拍（诚实纪律）。
//
// 形象是迪士尼/皮克斯取向的水獭：分层矢量骨骼 —— 尾 → 后肢 → 躯干 → 头（耳/吻/眼/嘴）
// → 前肢 → 装扮 → 特效，每层各自带渐变、柔影与边缘高光，骨骼参数（呼吸、眨眼、眼球、
// 耳与尾的滞后跟随、敲键双臂）由一组无限动画驱动。纯 Canvas，无位图、无 .riv。
//
// 三种姿态：[MallowPose.FULL] 全身（含尾巴与后肢）、[MallowPose.HALF] 半身（圆形顶窗用）、
// [MallowPose.TYPING] 打字工作位（桌面 + 键盘 + 交替敲击双臂 + 键位涟漪）。
// ─────────────────────────────────────────────────────────────────────────────

/** Mallow 15 态（与桌面端 DollState 全集同名同义）。 */
enum class MallowState {
    IDLE, LISTENING, THINKING, WORKING, DONE, ERROR, CELEBRATING,
    LOOKING, PUZZLED, DOZING, PETTED, PROUD, SHY, GREETING, ATTENTIVE,
}

/** 取景姿态：全身 / 半身 / 打字工作位。 */
enum class MallowPose { FULL, HALF, TYPING }

// 色板全部来自 Theme.kt 的令牌定义区：
// 水獭分层 [OtterFur] / [OtterFurLight] / [OtterFurDark] / [OtterBelly] / [OtterMuzzle] /
// [OtterNose] / [OtterEye] / [OtterPaw] / [OtterTail] / [OtterTongue] / [OtterShadow]；
// 表情与特效 [BlushColor] / [AccentColor] / [AccentSoftColor] / [InkColor] / [WhiteColor] /
// [NotebookColor] / [NotebookEdgeColor] / [MallowCrownHeart] / [MallowRibbonGold] /
// [MallowRibbonGoldDeep] / [Green] / [BlueBright] / [Red] —— 只在本绘制层用，不进正文色。

private const val TAU = (PI * 2).toFloat()

/**
 * 动态状态头像：[state] 驱动表情与动画；[size] 为整体边长；
 * [outfit] 为养成解锁装扮（daisy-crown/star-pin/moon-scarf/golden-ribbon/cloud-cape/leaf-badge；
 * 手机端已比 webui 多两件，**不再与 webui 同集**）；
 * [wave] 为「首开仪式」一次性招手进度（0..1 生效，默认 -1 完全不改变既有调用）。
 *
 * 既有调用点一字不改：尺寸够大才给全身，太小（消息气泡里的 18–20dp 头像）只给半身，
 * 保证小尺寸下仍然读得出脸。
 */
@Composable
fun MallowAvatar(size: Dp, state: MallowState, modifier: Modifier = Modifier, outfit: String? = null, wave: Float = -1f) {
    MallowFigure(size, state, defaultPoseFor(size, state), modifier, outfit, wave)
}

/** 指定姿态的完整入口（圆形顶窗用它在半身与打字位之间切换）。 */
@Composable
fun MallowFigure(
    size: Dp,
    state: MallowState,
    pose: MallowPose,
    modifier: Modifier = Modifier,
    outfit: String? = null,
    wave: Float = -1f,
) {
    val detail = size >= 28.dp
    val rig = rememberMallowRig(state)
    Box(modifier.size(size)) {
        Canvas(Modifier.size(size)) {
            drawMallowCharacter(this, pose, state, outfit, wave, rig, detail)
        }
    }
}

/**
 * 骨骼参数的一次采样。系统动画关闭时不启动无限动画，直接落终态（见 [restRig]）；
 * 动画开启时规格与相位起点与既有实现完全一致。
 */
@Composable
private fun rememberMallowRig(state: MallowState): Rig {
    if (rememberReduceMotion()) return restRig()
    val transition = rememberInfiniteTransition(label = "mallow")
    val lively = state == MallowState.WORKING || state == MallowState.CELEBRATING ||
        state == MallowState.PETTED || state == MallowState.GREETING
    // 呼吸：待机缓、干活快。
    val breathe by transition.animateFloat(
        0f, 1f,
        infiniteRepeatable(tween(if (lively) MotionBreatheBusy else MotionBreatheIdle, easing = LinearEasing), RepeatMode.Reverse),
        label = "breathe",
    )
    // 眨眼：约 4.2s 一轮，闭合只占极短一段（相位后段）。
    val blinkPhase by transition.animateFloat(
        0f, 1f, infiniteRepeatable(tween(MotionBlink, easing = LinearEasing)), label = "blink",
    )
    // 眼球：两个不同周期叠加成「看一眼停一下」的扫视，而不是匀速摆动。
    val gazeA by transition.animateFloat(
        -1f, 1f, infiniteRepeatable(tween(MotionDrift, easing = FastOutSlowInEasing), RepeatMode.Reverse), label = "gazeA",
    )
    val gazeB by transition.animateFloat(
        -1f, 1f, infiniteRepeatable(tween(MotionGazeB, easing = FastOutSlowInEasing), RepeatMode.Reverse), label = "gazeB",
    )
    // 身体轻摆：尾巴与耳朵都读它，但各自滞后一拍（secondary motion）。
    val sway by transition.animateFloat(
        -1f, 1f, infiniteRepeatable(tween(MotionSway, easing = FastOutSlowInEasing), RepeatMode.Reverse), label = "sway",
    )
    val tailPhase by transition.animateFloat(
        0f, 1f, infiniteRepeatable(tween(MotionPulse, easing = LinearEasing)), label = "tail",
    )
    // 耳朵偶尔抖一下。
    val earPhase by transition.animateFloat(
        0f, 1f, infiniteRepeatable(tween(MotionEar, easing = LinearEasing)), label = "ear",
    )
    // 敲键：左右手反相。
    val typing by transition.animateFloat(
        0f, 1f, infiniteRepeatable(tween(MotionQuick, easing = LinearEasing), RepeatMode.Reverse), label = "typing",
    )
    // 弹跳：done / celebrating / petted。
    val hop by transition.animateFloat(
        0f, 1f, infiniteRepeatable(tween(MotionHop, easing = LinearEasing)), label = "hop",
    )
    // 特效相位（漂浮点 / Zzz / 星星 / 爱心）。
    val fx by transition.animateFloat(
        0f, 1f, infiniteRepeatable(tween(MotionFx, easing = LinearEasing)), label = "fx",
    )
    return Rig(
        breathe = 0.97f + 0.05f * breathe,
        blink = blinkAmount(blinkPhase),
        gazeX = gazeA * 0.6f + gazeB * 0.4f,
        gazeY = gazeB * 0.5f - gazeA * 0.3f,
        sway = sway,
        typing = typing,
        hop = if (state == MallowState.DONE || state == MallowState.CELEBRATING || state == MallowState.PETTED) hop else 0f,
        tail = tailPhase,
        ear = earTwitch(earPhase),
        fx = fx,
    )
}

/** 动画关闭时的终态：各相位停在起始帧（等于动画第一帧），布局与可读性不变。 */
private fun restRig(): Rig = Rig(
    breathe = 0.97f,
    blink = blinkAmount(0f),
    gazeX = 0f,
    gazeY = 0f,
    sway = 0f,
    typing = 0f,
    hop = 0f,
    tail = 0f,
    ear = earTwitch(0f),
    fx = 0f,
)

/** 尺寸决定默认取景：小头像只给半身，大头像给全身，干活时换成打字位。 */
private fun defaultPoseFor(size: Dp, state: MallowState): MallowPose = when {
    size < 56.dp -> MallowPose.HALF
    state == MallowState.WORKING -> MallowPose.TYPING
    else -> MallowPose.FULL
}

/** 骨骼参数：一次采样，供所有图层共用。 */
private class Rig(
    val breathe: Float,
    val blink: Float,
    val gazeX: Float,
    val gazeY: Float,
    val sway: Float,
    val typing: Float,
    val hop: Float,
    val tail: Float,
    val ear: Float,
    val fx: Float,
)

/** 15 态 → 表情参数。全部是「这个状态该长什么样」的一次性映射，不含任何随机。 */
private class Expr(
    val headTilt: Float,
    val earDrop: Float,
    val eyeOpen: Float,
    val browTilt: Float,
    val browLift: Float,
    val smile: Float,
    val mouthOpen: Float,
    val blush: Float,
    val squash: Float,
    val lookX: Float,
    val lookY: Float,
    val armRaise: Float,
)

private fun expressionFor(state: MallowState): Expr = when (state) {
    MallowState.IDLE -> Expr(0f, 0f, 1f, 0f, 0f, 0.45f, 0f, 0.5f, 0f, 0f, 0f, 0f)
    MallowState.LISTENING -> Expr(7f, -0.15f, 1.06f, 0f, 0.5f, 0.3f, 0f, 0.5f, 0f, 0.35f, -0.1f, 0f)
    MallowState.THINKING -> Expr(-9f, 0f, 0.9f, 10f, 0.2f, 0.05f, 0f, 0.4f, 0f, -0.5f, -0.55f, 0f)
    MallowState.WORKING -> Expr(0f, 0f, 0.84f, -6f, 0f, 0.35f, 0f, 0.4f, 0f, 0f, 0.6f, 0f)
    MallowState.DONE -> Expr(4f, -0.1f, 1f, 0f, 0.6f, 1f, 0.35f, 0.7f, 0f, 0f, 0f, 0.4f)
    MallowState.ERROR -> Expr(0f, 0.55f, 0.76f, 16f, 0.1f, -0.7f, 0.15f, 0.2f, 0.6f, 0f, 0.2f, 0f)
    MallowState.CELEBRATING -> Expr(-5f, -0.2f, 0.3f, 0f, 0.6f, 1f, 0.6f, 0.9f, 0f, 0f, -0.1f, 1f)
    MallowState.LOOKING -> Expr(6f, -0.1f, 1.1f, 0f, 0.4f, 0.25f, 0f, 0.45f, 0f, 0.8f, 0f, 0f)
    MallowState.PUZZLED -> Expr(-12f, 0.1f, 1f, 18f, 0.1f, -0.25f, 0f, 0.35f, 0f, 0.3f, -0.3f, 0f)
    MallowState.DOZING -> Expr(14f, 0.5f, 0.06f, 0f, 0f, 0.15f, 0f, 0.6f, 0.8f, 0f, 0.4f, 0f)
    MallowState.PETTED -> Expr(8f, 0.35f, 0.28f, 0f, 0.3f, 1f, 0.2f, 1f, 0.3f, 0f, 0f, 0f)
    MallowState.PROUD -> Expr(-6f, -0.15f, 0.5f, 0f, 0.5f, 0.9f, 0.1f, 0.7f, 0f, 0f, -0.2f, 0.3f)
    MallowState.SHY -> Expr(13f, 0.45f, 0.45f, 8f, 0f, 0.5f, 0f, 1f, 0.2f, -0.5f, 0.5f, 0f)
    MallowState.GREETING -> Expr(-4f, -0.2f, 1f, 0f, 0.5f, 1f, 0.45f, 0.8f, 0f, 0f, 0f, 0.6f)
    MallowState.ATTENTIVE -> Expr(3f, -0.12f, 1.1f, 0f, 0.5f, 0.3f, 0f, 0.45f, 0f, 0f, 0f, 0f)
}

/** 眨眼闭合量：相位落在 0.93–0.99 之间时闭合，两端各留一点过渡。 */
private fun blinkAmount(phase: Float): Float = when {
    phase < 0.92f -> 0f
    phase < 0.945f -> (phase - 0.92f) / 0.025f
    phase < 0.975f -> 1f
    else -> ((1f - phase) / 0.025f).coerceIn(0f, 1f)
}

/** 耳朵抖动：每轮只在中段抖一下。 */
private fun earTwitch(phase: Float): Float {
    val t = (phase - 0.6f) / 0.12f
    return if (t < 0f || t > 1f) 0f else sin(t * TAU * 2f) * (1f - t)
}

// ─────────────────────────────────────────────────────────────────────────────
// 骨架总装
// ─────────────────────────────────────────────────────────────────────────────

private fun drawMallowCharacter(
    scope: DrawScope,
    pose: MallowPose,
    state: MallowState,
    outfit: String?,
    wave: Float,
    rig: Rig,
    detail: Boolean,
) = with(scope) {
    val w = this.size.width
    val h = this.size.height
    val u = min(w, h)
    val cx = w / 2f
    val e = expressionFor(state)
    val hopLift = rig.hop * (1f - rig.hop) * 4f * h * 0.06f
    val greetNod = if (wave >= 0f) 5f * sin(wave * TAU * 2f) else 0f
    val typingNow = pose == MallowPose.TYPING ||
        (state == MallowState.WORKING && pose == MallowPose.HALF)

    // 地面柔影：弹起时变小变淡（影子不跟着离地）。
    if (pose != MallowPose.HALF) {
        val k = 1f - rig.hop * (1f - rig.hop) * 4f * 0.35f
        softShadow(Offset(cx, h * 0.935f), u * 0.36f * k, u * 0.045f * k, 0.26f * k)
    }

    translate(top = hopLift) {
        // 云披在躯干之后（先画，被身体遮出领口）。
        if (outfit == "cloud-cape") drawCloudCape(cx, h, u, pose)

        when (pose) {
            MallowPose.FULL -> {
                drawTail(Offset(cx + u * 0.13f, h * 0.80f), u * 0.30f, -18f, u * 0.105f, rig)
                drawFeet(cx, h * 0.885f, u * 0.135f, u * 0.085f, rig)
                drawTorso(cx, h * 0.50f, h * 0.875f, u * 0.165f, u * 0.245f, rig, e, detail)
                drawHead(cx, h * 0.335f, u * 0.295f, u * 0.25f, e, rig, state, outfit, greetNod, detail)
                drawArms(cx, u * 0.175f, h * 0.585f, h * 0.745f, u, rig, e, typingNow, wave)
            }
            MallowPose.HALF -> {
                drawTorso(cx, h * 0.60f, h * 1.04f, u * 0.27f, u * 0.37f, rig, e, detail)
                drawHead(cx, h * 0.40f, u * 0.365f, u * 0.31f, e, rig, state, outfit, greetNod, detail)
                if (typingNow) drawDesk(cx, h * 0.86f, u * 0.46f, u * 0.16f, rig, detail)
                drawArms(cx, u * 0.27f, h * 0.76f, if (typingNow) h * 0.87f else h * 0.97f, u, rig, e, typingNow, wave)
            }
            MallowPose.TYPING -> {
                drawTail(Offset(cx + u * 0.13f, h * 0.74f), u * 0.26f, -14f, u * 0.095f, rig)
                drawTorso(cx, h * 0.46f, h * 0.82f, u * 0.175f, u * 0.255f, rig, e, detail)
                drawHead(cx, h * 0.30f, u * 0.285f, u * 0.24f, e, rig, state, outfit, greetNod, detail)
                drawDesk(cx, h * 0.775f, u * 0.46f, u * 0.20f, rig, detail)
                drawArms(cx, u * 0.175f, h * 0.55f, h * 0.755f, u, rig, e, true, wave)
                drawTypingPage(cx + u * 0.33f, h * 0.14f, u * 0.22f, rig)
            }
        }
    }

    // 特效层不随身体弹跳（它们本来就在「外面」）。
    when (state) {
        MallowState.THINKING -> drawThinkingDots(cx + u * 0.30f, h * 0.16f, u, rig.fx)
        MallowState.DOZING -> drawZzz(cx + u * 0.26f, h * 0.16f, u, rig.fx)
        MallowState.PUZZLED -> drawQuestionMark(cx + u * 0.28f, h * 0.15f, u)
        MallowState.CELEBRATING, MallowState.DONE -> drawSparkles(cx, h * 0.34f, u, rig.fx, state == MallowState.CELEBRATING)
        MallowState.PETTED -> drawHearts(cx, h * 0.22f, u, rig.fx)
        MallowState.ERROR -> drawSweat(cx + u * 0.27f, h * 0.26f, u, rig.fx)
        else -> {}
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// 图层：柔影 / 尾 / 后肢 / 躯干 / 头 / 前肢 / 桌面 / 装扮 / 特效
// ─────────────────────────────────────────────────────────────────────────────

/** 柔影：三层递减的椭圆叠出软边（不引 blur，低版本也能画）。 */
private fun DrawScope.softShadow(center: Offset, rx: Float, ry: Float, alpha: Float) {
    for (i in 0 until 3) {
        val k = 1f - i * 0.22f
        drawOval(
            color = OtterShadow.copy(alpha = alpha * (0.34f + i * 0.2f)),
            topLeft = Offset(center.x - rx * k, center.y - ry * k),
            size = Size(rx * 2f * k, ry * 2f * k),
        )
    }
}

/** 尾巴：粗锥形，角度读的是「身体轻摆的上一拍」（滞后 = 跟随运动）。 */
private fun DrawScope.drawTail(base: Offset, len: Float, restDeg: Float, thick: Float, rig: Rig) {
    val lag = sin((rig.tail * TAU) - 0.9f)
    val deg = restDeg + lag * 16f - rig.sway * 5f
    val rad = deg * PI.toFloat() / 180f
    val mid = Offset(base.x + cos(rad) * len * 0.55f, base.y + sin(rad) * len * 0.55f - len * 0.12f)
    val tip = Offset(base.x + cos(rad) * len, base.y + sin(rad) * len - len * 0.34f)
    val path = Path().apply {
        moveTo(base.x, base.y)
        quad(base.x - len * 0.05f, base.y + len * 0.30f, mid.x, mid.y)
        quad(mid.x + len * 0.12f, mid.y - len * 0.10f, tip.x, tip.y)
    }
    drawPath(path, color = OtterTail, style = Stroke(width = thick, cap = StrokeCap.Round))
    drawPath(path, color = OtterFurLight.copy(alpha = 0.35f), style = Stroke(width = thick * 0.34f, cap = StrokeCap.Round))
    drawCircle(OtterFurLight, radius = thick * 0.46f, center = tip)
}

/** 后肢：两只圆脚掌 + 三枚趾垫。 */
private fun DrawScope.drawFeet(cx: Float, y: Float, spread: Float, r: Float, rig: Rig) {
    for (side in listOf(-1f, 1f)) {
        val c = Offset(cx + side * spread, y + rig.sway * side * r * 0.10f)
        drawOval(
            brush = Brush.verticalGradient(listOf(OtterPaw, OtterFurDark), c.y - r * 0.7f, c.y + r * 0.7f),
            topLeft = Offset(c.x - r * 1.05f, c.y - r * 0.66f),
            size = Size(r * 2.1f, r * 1.32f),
        )
        for (i in -1..1) {
            drawCircle(OtterBelly.copy(alpha = 0.85f), radius = r * 0.17f, center = Offset(c.x + i * r * 0.42f, c.y + r * 0.18f))
        }
    }
}

/** 躯干：梨形（肩窄腹宽），径向渐变给出体积，胸口一块浅色腹斑。 */
private fun DrawScope.drawTorso(
    cx: Float, top: Float, bottom: Float, halfTop: Float, halfBottom: Float,
    rig: Rig, e: Expr, detail: Boolean,
) {
    val squash = 1f - e.squash * 0.06f
    val swayX = rig.sway * halfTop * 0.10f
    scale(1f / squash, rig.breathe * squash, pivot = Offset(cx, bottom)) {
        val path = Path().apply {
            moveTo(cx - halfTop, top + (bottom - top) * 0.22f)
            quad(cx - halfTop * 0.92f, top, cx, top)
            quad(cx + halfTop * 0.92f, top, cx + halfTop, top + (bottom - top) * 0.22f)
            quad(cx + halfBottom * 1.12f, top + (bottom - top) * 0.62f, cx + halfBottom + swayX, bottom - (bottom - top) * 0.10f)
            quad(cx + halfBottom * 0.72f, bottom, cx, bottom)
            quad(cx - halfBottom * 0.72f, bottom, cx - halfBottom + swayX, bottom - (bottom - top) * 0.10f)
            quad(cx - halfBottom * 1.12f, top + (bottom - top) * 0.62f, cx - halfTop, top + (bottom - top) * 0.22f)
            close()
        }
        drawPath(
            path,
            brush = Brush.radialGradient(
                listOf(OtterFurLight, OtterFur, OtterFurDark),
                center = Offset(cx - halfBottom * 0.35f, top + (bottom - top) * 0.28f),
                radius = (bottom - top) * 1.05f,
            ),
        )
        // 腹斑。
        drawOval(
            brush = Brush.verticalGradient(
                listOf(OtterBelly, OtterMuzzle),
                top + (bottom - top) * 0.30f,
                bottom,
            ),
            topLeft = Offset(cx - halfBottom * 0.52f + swayX * 0.5f, top + (bottom - top) * 0.30f),
            size = Size(halfBottom * 1.04f, (bottom - top) * 0.66f),
        )
        if (detail) {
            // 边缘高光（左上受光）。
            drawArc(
                color = WhiteColor.copy(alpha = 0.22f),
                startAngle = 190f, sweepAngle = 62f, useCenter = false,
                topLeft = Offset(cx - halfBottom * 0.98f, top + (bottom - top) * 0.16f),
                size = Size(halfBottom * 1.96f, (bottom - top) * 0.80f),
                style = Stroke(width = halfTop * 0.09f, cap = StrokeCap.Round),
            )
        }
    }
}

/** 云披：身体之后的一圈柔边披风。 */
private fun DrawScope.drawCloudCape(cx: Float, h: Float, u: Float, pose: MallowPose) {
    val top = if (pose == MallowPose.HALF) h * 0.66f else h * 0.50f
    val tall = if (pose == MallowPose.HALF) h * 0.42f else h * 0.40f
    val wide = if (pose == MallowPose.HALF) u * 0.86f else u * 0.62f
    drawOval(
        brush = Brush.verticalGradient(listOf(AccentSoftColor, AccentColor.copy(alpha = 0.55f)), top, top + tall),
        topLeft = Offset(cx - wide / 2f, top),
        size = Size(wide, tall),
    )
}

/** 头：耳 → 头 → 吻 → 鼻 → 嘴 → 腮红 → 眼 → 眉 → 须。整体随姿态倾斜。 */
private fun DrawScope.drawHead(
    cx: Float, cy: Float, rx: Float, ry: Float,
    e: Expr, rig: Rig, state: MallowState, outfit: String?, nod: Float, detail: Boolean,
) {
    rotate(e.headTilt + nod + rig.sway * 2.2f, pivot = Offset(cx, cy + ry * 0.9f)) {
        // 耳：小而圆，长在头两侧偏上；角度 = 耷拉 + 抖动 + 身体摆动的滞后。
        val earDeg = e.earDrop * 34f + rig.ear * 10f - rig.sway * 5f
        drawEar(Offset(cx - rx * 0.84f, cy - ry * 0.56f), rx * 0.27f, -18f + earDeg)
        drawEar(Offset(cx + rx * 0.84f, cy - ry * 0.56f), rx * 0.27f, 18f - earDeg)

        // 头：宽椭圆 + 径向渐变。
        drawOval(
            brush = Brush.radialGradient(
                listOf(OtterFurLight, OtterFur, OtterFurDark),
                center = Offset(cx - rx * 0.32f, cy - ry * 0.42f),
                radius = rx * 1.55f,
            ),
            topLeft = Offset(cx - rx, cy - ry),
            size = Size(rx * 2f, ry * 2f),
        )
        // 头顶一撮毛。
        val tuft = Path().apply {
            moveTo(cx - rx * 0.20f, cy - ry * 0.92f)
            quad(cx - rx * 0.06f, cy - ry * 1.28f, cx + rx * 0.06f, cy - ry * 0.98f)
            quad(cx + rx * 0.16f, cy - ry * 1.22f, cx + rx * 0.24f, cy - ry * 0.90f)
            close()
        }
        drawPath(tuft, color = OtterFur)
        if (detail) {
            drawArc(
                color = WhiteColor.copy(alpha = 0.26f),
                startAngle = 196f, sweepAngle = 58f, useCenter = false,
                topLeft = Offset(cx - rx * 0.96f, cy - ry * 0.96f),
                size = Size(rx * 1.92f, ry * 1.92f),
                style = Stroke(width = rx * 0.055f, cap = StrokeCap.Round),
            )
        }

        // 吻部：浅色椭圆 + 鼻 + 嘴。
        val muzzleCy = cy + ry * 0.34f
        drawOval(
            brush = Brush.verticalGradient(listOf(OtterMuzzle, OtterBelly), muzzleCy - ry * 0.30f, muzzleCy + ry * 0.30f),
            topLeft = Offset(cx - rx * 0.52f, muzzleCy - ry * 0.30f),
            size = Size(rx * 1.04f, ry * 0.62f),
        )
        drawNose(Offset(cx, muzzleCy - ry * 0.10f), rx * 0.17f)
        drawMouth(cx, muzzleCy + ry * 0.02f, rx * 0.26f, e, detail)

        // 腮红。
        val blush = BlushColor.copy(alpha = 0.30f + 0.45f * e.blush)
        drawOval(blush, Offset(cx - rx * 0.80f, cy + ry * 0.14f), Size(rx * 0.30f, ry * 0.20f))
        drawOval(blush, Offset(cx + rx * 0.50f, cy + ry * 0.14f), Size(rx * 0.30f, ry * 0.20f))

        // 眼与眉。
        val lookX = (e.lookX + rig.gazeX * 0.45f).coerceIn(-1f, 1f)
        val lookY = (e.lookY + rig.gazeY * 0.45f).coerceIn(-1f, 1f)
        for (side in listOf(-1f, 1f)) {
            val ec = Offset(cx + side * rx * 0.42f, cy - ry * 0.10f)
            drawEye(ec, rx * 0.155f, ry * 0.21f, e, rig, state, lookX, lookY, side)
            drawBrow(Offset(ec.x, ec.y - ry * 0.36f - e.browLift * ry * 0.10f), rx * 0.17f, e.browTilt * side, ry)
        }

        // 胡须。
        if (detail) {
            for (side in listOf(-1f, 1f)) {
                for (i in 0 until 3) {
                    val y0 = muzzleCy - ry * 0.06f + i * ry * 0.09f
                    drawLine(
                        color = OtterMuzzle.copy(alpha = 0.78f),
                        start = Offset(cx + side * rx * 0.44f, y0),
                        end = Offset(cx + side * rx * (0.78f + i * 0.04f), y0 + (i - 1) * ry * 0.08f + rig.sway * ry * 0.03f),
                        strokeWidth = rx * 0.022f,
                        cap = StrokeCap.Round,
                    )
                }
            }
        }

        // 头饰 / 颈饰随养成解锁穿戴。
        when (outfit) {
            "daisy-crown" -> drawDaisyCrown(cx, cy - ry * 0.96f, rx * 0.26f)
            "star-pin" -> drawStarPin(cx + rx * 0.62f, cy - ry * 0.56f, rx * 0.20f)
            "golden-ribbon" -> drawGoldenRibbon(cx, cy + ry * 0.96f, rx * 0.32f)
            "moon-scarf" -> drawMoonScarf(cx, cy + ry * 0.98f, rx * 0.34f)
            "leaf-badge" -> drawLeafBadge(cx - rx * 0.62f, cy - ry * 0.56f, rx * 0.20f)
            else -> {}
        }
    }
}

/** 单耳：圆耳 + 浅色内耳，rotate 表达耷拉/竖起/抖动。 */
private fun DrawScope.drawEar(at: Offset, r: Float, deg: Float) {
    rotate(deg, pivot = at) {
        drawCircle(OtterFur, radius = r, center = at)
        drawCircle(OtterFurDark.copy(alpha = 0.30f), radius = r * 0.96f, center = Offset(at.x, at.y + r * 0.10f))
        drawCircle(OtterFur, radius = r * 0.90f, center = at)
        drawCircle(AccentSoftColor.copy(alpha = 0.85f), radius = r * 0.55f, center = Offset(at.x, at.y + r * 0.06f))
    }
}

/** 鼻：圆角三角 + 一道高光。 */
private fun DrawScope.drawNose(at: Offset, r: Float) {
    val path = Path().apply {
        moveTo(at.x - r, at.y - r * 0.42f)
        quad(at.x, at.y - r * 0.86f, at.x + r, at.y - r * 0.42f)
        quad(at.x + r * 0.72f, at.y + r * 0.46f, at.x, at.y + r * 0.62f)
        quad(at.x - r * 0.72f, at.y + r * 0.46f, at.x - r, at.y - r * 0.42f)
        close()
    }
    drawPath(path, color = OtterNose)
    drawOval(WhiteColor.copy(alpha = 0.35f), Offset(at.x - r * 0.46f, at.y - r * 0.52f), Size(r * 0.52f, r * 0.26f))
}

/** 嘴：鼻下一竖 + 左右两弧（ω 形）；smile 决定弧向，open 决定张嘴。 */
private fun DrawScope.drawMouth(cx: Float, cy: Float, r: Float, e: Expr, detail: Boolean) {
    val lift = r * 0.52f * e.smile
    drawLine(OtterNose, Offset(cx, cy - r * 0.42f), Offset(cx, cy + r * 0.06f), strokeWidth = r * 0.14f, cap = StrokeCap.Round)
    if (e.mouthOpen > 0.12f) {
        // 张嘴：深色口腔 + 舌头。
        val openH = r * (0.35f + 0.75f * e.mouthOpen)
        val path = Path().apply {
            moveTo(cx - r * 0.86f, cy + r * 0.04f - lift * 0.4f)
            quad(cx, cy + r * 0.30f, cx + r * 0.86f, cy + r * 0.04f - lift * 0.4f)
            quad(cx + r * 0.60f, cy + openH, cx, cy + openH)
            quad(cx - r * 0.60f, cy + openH, cx - r * 0.86f, cy + r * 0.04f - lift * 0.4f)
            close()
        }
        drawPath(path, color = OtterNose)
        drawOval(OtterTongue, Offset(cx - r * 0.36f, cy + openH * 0.52f), Size(r * 0.72f, openH * 0.46f))
    } else {
        for (side in listOf(-1f, 1f)) {
            val path = Path().apply {
                moveTo(cx, cy + r * 0.06f)
                quad(cx + side * r * 0.30f, cy + r * 0.50f + lift, cx + side * r * 0.74f, cy + r * 0.10f - lift * 0.5f)
            }
            drawPath(path, color = OtterNose, style = Stroke(width = r * 0.14f, cap = StrokeCap.Round))
        }
        if (detail && e.smile > 0.6f) {
            // 小虎牙：笑起来露一点。
            drawOval(WhiteColor, Offset(cx - r * 0.24f, cy + r * 0.16f), Size(r * 0.12f, r * 0.16f))
            drawOval(WhiteColor, Offset(cx + r * 0.12f, cy + r * 0.16f), Size(r * 0.12f, r * 0.16f))
        }
    }
}

/** 眼：眼白 + 瞳孔（随视线偏移）+ 双高光 + 上眼睑；闭合时画弧线。 */
private fun DrawScope.drawEye(
    at: Offset, rx: Float, ry: Float, e: Expr, rig: Rig, state: MallowState,
    lookX: Float, lookY: Float, side: Float,
) {
    val closed = (rig.blink).coerceAtLeast(1f - e.eyeOpen).coerceIn(0f, 1f)
    if (closed > 0.6f) {
        // 闭眼：开心向上拱、困倦向下弯、其余平线。
        val bend = when {
            state == MallowState.DOZING -> ry * 0.42f
            state == MallowState.CELEBRATING || state == MallowState.PETTED ||
                state == MallowState.PROUD || state == MallowState.SHY -> -ry * 0.42f
            else -> 0f
        }
        val path = Path().apply {
            moveTo(at.x - rx, at.y)
            quad(at.x, at.y + bend, at.x + rx, at.y)
        }
        drawPath(path, color = OtterEye, style = Stroke(width = rx * 0.30f, cap = StrokeCap.Round))
        return
    }
    val open = (1f - closed).coerceIn(0.18f, 1f)
    val h = ry * open
    drawOval(WhiteColor, Offset(at.x - rx, at.y - h), Size(rx * 2f, h * 2f))
    // 瞳孔：位置跟着视线走，尺寸略小于眼白。
    val pr = rx * 0.74f
    val pc = Offset(at.x + lookX * (rx - pr) * 0.85f, at.y + lookY * (h - pr * open) * 0.75f)
    drawOval(OtterEye, Offset(pc.x - pr, pc.y - pr * open), Size(pr * 2f, pr * 2f * open))
    // 高光：主高光在右上，副高光在左下。
    drawCircle(WhiteColor, radius = pr * 0.34f, center = Offset(pc.x + pr * 0.34f, pc.y - pr * 0.36f * open))
    drawCircle(WhiteColor.copy(alpha = 0.72f), radius = pr * 0.16f, center = Offset(pc.x - pr * 0.36f, pc.y + pr * 0.34f * open))
    // 上眼睑：压住眼睛上半，角度跟表情走。
    val lid = (1f - open) * ry * 0.9f + (if (state == MallowState.WORKING) ry * 0.12f else 0f)
    if (lid > 0.5f) {
        val path = Path().apply {
            moveTo(at.x - rx * 1.12f, at.y - h * 1.02f)
            lineTo(at.x + rx * 1.12f, at.y - h * 1.02f)
            quad(at.x, at.y - h + lid, at.x - rx * 1.12f, at.y - h * 1.02f)
            close()
        }
        drawPath(path, color = OtterFur)
    }
    // 眼眶下缘一道浅影，让眼睛「陷」进毛里。
    drawArc(
        color = OtterFurDark.copy(alpha = 0.28f),
        startAngle = 20f, sweepAngle = 140f, useCenter = false,
        topLeft = Offset(at.x - rx * 1.05f, at.y - h * 1.02f),
        size = Size(rx * 2.1f, h * 2.04f),
        style = Stroke(width = rx * 0.12f, cap = StrokeCap.Round),
    )
    // 眼尾一点点上挑的睫毛线（外眼角）。
    drawLine(
        color = OtterEye.copy(alpha = 0.75f),
        start = Offset(at.x + side * rx * 0.96f, at.y - h * 0.52f),
        end = Offset(at.x + side * rx * 1.28f, at.y - h * 0.86f),
        strokeWidth = rx * 0.13f,
        cap = StrokeCap.Round,
    )
}

/** 眉：短弧，角度表达担心/专注，抬高表达惊讶。 */
private fun DrawScope.drawBrow(at: Offset, half: Float, tiltDeg: Float, ry: Float) {
    rotate(tiltDeg, pivot = at) {
        val path = Path().apply {
            moveTo(at.x - half, at.y + ry * 0.03f)
            quad(at.x, at.y - ry * 0.07f, at.x + half, at.y + ry * 0.03f)
        }
        drawPath(path, color = OtterFurDark, style = Stroke(width = half * 0.26f, cap = StrokeCap.Round))
    }
}

/** 前肢：肩 → 手的粗线 + 手掌圆；打字时左右手反相落在键盘上。 */
private fun DrawScope.drawArms(
    cx: Float, shoulderX: Float, shoulderY: Float, handY: Float, u: Float,
    rig: Rig, e: Expr, typing: Boolean, wave: Float,
) {
    val armW = u * 0.085f
    val handR = u * 0.058f
    for (side in listOf(-1f, 1f)) {
        val shoulder = Offset(cx + side * shoulderX, shoulderY)
        // 抬手（庆祝/完成）：手往上举。
        val raise = e.armRaise
        val typingLift = if (typing) (if (side < 0f) 1f - rig.typing else rig.typing) * u * 0.035f else 0f
        val idleSwing = if (!typing) rig.sway * side * u * 0.02f else 0f
        var hand = Offset(
            cx + side * (shoulderX + u * (0.085f + raise * 0.04f)) + idleSwing,
            handY - typingLift - raise * u * 0.30f,
        )
        if (raise > 0.5f) hand = Offset(cx + side * (shoulderX + u * 0.14f), shoulderY - u * 0.20f * raise)
        // 仪式招手：右臂自肩抬起、来回挥三下（透明度进出淡入淡出）。
        val waving = wave >= 0f && side > 0f
        if (waving) {
            val swing = sin(wave * TAU * 3f) * 0.5f
            val angle = -1.15f + swing
            val len = u * 0.24f
            hand = Offset(shoulder.x + cos(angle) * len, shoulder.y + sin(angle) * len)
        }
        val alpha = if (waving) min(1f, min(wave * 5f, (1f - wave) * 5f)).coerceIn(0f, 1f) else 1f
        val path = Path().apply {
            moveTo(shoulder.x, shoulder.y)
            quad(
                (shoulder.x + hand.x) / 2f + side * u * 0.03f,
                (shoulder.y + hand.y) / 2f + u * 0.02f,
                hand.x, hand.y,
            )
        }
        drawPath(path, color = OtterFur.copy(alpha = alpha), style = Stroke(width = armW, cap = StrokeCap.Round))
        drawPath(path, color = OtterFurDark.copy(alpha = 0.22f * alpha), style = Stroke(width = armW * 0.30f, cap = StrokeCap.Round))
        drawCircle(OtterPaw.copy(alpha = alpha), radius = handR, center = hand)
        drawCircle(OtterBelly.copy(alpha = 0.80f * alpha), radius = handR * 0.42f, center = Offset(hand.x, hand.y + handR * 0.12f))
    }
}

/** 桌面 + 键盘 + 键位涟漪（打字位与半身打字共用）。 */
private fun DrawScope.drawDesk(cx: Float, top: Float, half: Float, tall: Float, rig: Rig, detail: Boolean) {
    // 桌沿。
    drawRoundRect(
        color = NotebookEdgeColor,
        topLeft = Offset(cx - half * 1.04f, top + tall * 0.72f),
        size = Size(half * 2.08f, tall * 0.42f),
        cornerRadius = CornerRadius(tall * 0.16f, tall * 0.16f),
    )
    // 键盘底座。
    drawRoundRect(
        brush = Brush.verticalGradient(listOf(NotebookColor, NotebookColor.copy(alpha = 0.86f)), top, top + tall * 0.8f),
        topLeft = Offset(cx - half, top),
        size = Size(half * 2f, tall * 0.80f),
        cornerRadius = CornerRadius(tall * 0.22f, tall * 0.22f),
    )
    // 键帽：两排；被敲到的那一格压下去并泛起一圈涟漪。
    val rows = 2
    val cols = 7
    val kw = half * 2f / (cols + 1f)
    for (row in 0 until rows) {
        for (col in 0 until cols) {
            val pressed = (row == 0 && col == 2 && rig.typing < 0.5f) || (row == 0 && col == 4 && rig.typing >= 0.5f)
            val press = if (pressed) (1f - abs(rig.typing - 0.5f) * 2f).coerceIn(0f, 1f) else 0f
            val kx = cx - half + kw * (col + 0.5f)
            val ky = top + tall * (0.16f + row * 0.34f) + press * tall * 0.04f
            drawRoundRect(
                color = if (pressed) AccentColor.copy(alpha = 0.55f) else InkColor.copy(alpha = 0.18f),
                topLeft = Offset(kx, ky),
                size = Size(kw * 0.66f, tall * 0.24f),
                cornerRadius = CornerRadius(tall * 0.06f, tall * 0.06f),
            )
            if (pressed && detail) {
                drawCircle(
                    color = AccentColor.copy(alpha = 0.30f * (1f - press)),
                    radius = kw * (0.35f + 0.45f * press),
                    center = Offset(kx + kw * 0.33f, ky + tall * 0.12f),
                    style = Stroke(width = kw * 0.08f),
                )
            }
        }
    }
}

/** 打字位右上角的小纸页：行随敲键一行行长出来（是「正在写」的可见信号）。 */
private fun DrawScope.drawTypingPage(x: Float, y: Float, w: Float, rig: Rig) {
    val h = w * 0.78f
    drawRoundRect(
        color = WhiteColor.copy(alpha = 0.92f),
        topLeft = Offset(x - w / 2f, y - h / 2f),
        size = Size(w, h),
        cornerRadius = CornerRadius(w * 0.12f, w * 0.12f),
    )
    val lines = 4
    for (i in 0 until lines) {
        val grow = ((rig.fx * lines) - i).coerceIn(0f, 1f)
        if (grow <= 0f) continue
        val len = w * (0.70f - (i % 2) * 0.16f) * grow
        drawRoundRect(
            color = InkColor.copy(alpha = 0.34f),
            topLeft = Offset(x - w * 0.36f, y - h * 0.32f + i * h * 0.19f),
            size = Size(len, h * 0.075f),
            cornerRadius = CornerRadius(h * 0.04f, h * 0.04f),
        )
    }
}

/** 雏菊冠：头顶六瓣小白花 + 金心。 */
private fun DrawScope.drawDaisyCrown(cx: Float, cy: Float, r: Float) {
    for (i in 0 until 6) {
        val a = i * 60f * PI.toFloat() / 180f
        drawCircle(WhiteColor, radius = r * 0.42f, center = Offset(cx + cos(a) * r * 0.62f, cy + sin(a) * r * 0.62f))
    }
    drawCircle(MallowCrownHeart, radius = r * 0.34f, center = Offset(cx, cy))
}

/** 星徽：头侧五角星。 */
private fun DrawScope.drawStarPin(cx: Float, cy: Float, r: Float) {
    val path = Path()
    for (i in 0 until 10) {
        val a = (i * 36 - 90) * PI.toFloat() / 180f
        val rad = if (i % 2 == 0) r else r * 0.45f
        val px = cx + cos(a) * rad
        val py = cy + sin(a) * rad
        if (i == 0) path.moveTo(px, py) else path.lineTo(px, py)
    }
    path.close()
    drawPath(path, color = MallowCrownHeart)
}

/** 金缎：颈下蝴蝶结（两翼 + 结）。 */
private fun DrawScope.drawGoldenRibbon(cx: Float, cy: Float, r: Float) {
    val left = Path().apply {
        moveTo(cx, cy)
        lineTo(cx - r * 1.3f, cy - r * 0.6f)
        lineTo(cx - r * 1.1f, cy + r * 0.6f)
        close()
    }
    val right = Path().apply {
        moveTo(cx, cy)
        lineTo(cx + r * 1.3f, cy - r * 0.6f)
        lineTo(cx + r * 1.1f, cy + r * 0.6f)
        close()
    }
    drawPath(left, color = MallowRibbonGold)
    drawPath(right, color = MallowRibbonGold)
    drawCircle(MallowRibbonGoldDeep, radius = r * 0.34f, center = Offset(cx, cy))
}

/** 月白围巾：颈下一圈柔边围巾 + 一条垂下的尾（解锁后真实穿戴，不是贴图）。 */
private fun DrawScope.drawMoonScarf(cx: Float, cy: Float, r: Float) {
    drawOval(
        brush = Brush.verticalGradient(listOf(NotebookColor, BlueBright.copy(alpha = 0.78f)), cy - r * 0.45f, cy + r * 0.45f),
        topLeft = Offset(cx - r * 1.12f, cy - r * 0.40f),
        size = Size(r * 2.24f, r * 0.80f),
    )
    drawRoundRect(
        color = BlueBright.copy(alpha = 0.92f),
        topLeft = Offset(cx + r * 0.30f, cy + r * 0.06f),
        size = Size(r * 0.46f, r * 1.02f),
        cornerRadius = CornerRadius(r * 0.20f, r * 0.20f),
    )
    drawLine(
        color = WhiteColor.copy(alpha = 0.55f),
        start = Offset(cx - r * 0.80f, cy - r * 0.06f),
        end = Offset(cx + r * 0.80f, cy - r * 0.06f),
        strokeWidth = r * 0.10f,
        cap = StrokeCap.Round,
    )
}

/** 叶徽：头侧一枚小叶（解锁后真实穿戴，不是贴图）。 */
private fun DrawScope.drawLeafBadge(cx: Float, cy: Float, r: Float) {
    val path = Path().apply {
        moveTo(cx, cy - r)
        quad(cx + r * 0.92f, cy - r * 0.18f, cx, cy + r)
        quad(cx - r * 0.92f, cy - r * 0.18f, cx, cy - r)
        close()
    }
    drawPath(path, color = Green)
    drawLine(
        color = OtterFurDark.copy(alpha = 0.55f),
        start = Offset(cx, cy - r * 0.68f),
        end = Offset(cx, cy + r * 0.78f),
        strokeWidth = r * 0.13f,
        cap = StrokeCap.Round,
    )
}

// ─────────────────────────────────────────────────────────────────────────────
// 特效层
// ─────────────────────────────────────────────────────────────────────────────

/** thinking：右侧三个漂移点（循环浮现-上移-淡出）。 */
private fun DrawScope.drawThinkingDots(baseX: Float, baseY: Float, u: Float, phase: Float) {
    val r = u * 0.026f
    for (i in 0 until 3) {
        val t = (phase + i * 0.33f) % 1f
        val alpha = (1f - t).coerceIn(0f, 1f)
        drawCircle(InkColor.copy(alpha = alpha * 0.7f), radius = r, center = Offset(baseX + i * r * 1.6f, baseY - t * u * 0.10f))
    }
}

/** dozing：右上角 Zzz 三阶漂浮。 */
private fun DrawScope.drawZzz(baseX: Float, baseY: Float, u: Float, phase: Float) {
    for (i in 0 until 3) {
        val t = (phase + i * 0.33f) % 1f
        val alpha = (1f - t).coerceIn(0f, 1f)
        val s = (0.5f + i * 0.28f) * u * 0.06f
        drawZ(baseX + t * u * 0.10f, baseY - t * u * 0.14f - i * u * 0.08f, s, alpha)
    }
}

private fun DrawScope.drawZ(x: Float, y: Float, s: Float, alpha: Float) {
    val ink = InkColor.copy(alpha = alpha * 0.8f)
    drawLine(ink, Offset(x - s, y), Offset(x + s, y), strokeWidth = s * 0.28f, cap = StrokeCap.Round)
    drawLine(ink, Offset(x + s, y), Offset(x - s, y + s), strokeWidth = s * 0.28f, cap = StrokeCap.Round)
    drawLine(ink, Offset(x - s, y + s), Offset(x + s, y + s), strokeWidth = s * 0.28f, cap = StrokeCap.Round)
}

/** puzzled：头顶「?」——用折线近似，不引字体依赖。 */
private fun DrawScope.drawQuestionMark(x: Float, y: Float, u: Float) {
    val r = u * 0.035f
    val ink = InkColor.copy(alpha = 0.75f)
    drawLine(ink, Offset(x - r, y + r), Offset(x - r, y - r * 0.4f), strokeWidth = r * 0.5f, cap = StrokeCap.Round)
    drawLine(ink, Offset(x - r, y - r * 0.4f), Offset(x, y - r), strokeWidth = r * 0.5f, cap = StrokeCap.Round)
    drawLine(ink, Offset(x, y - r), Offset(x + r, y + r * 0.2f), strokeWidth = r * 0.5f, cap = StrokeCap.Round)
    drawCircle(ink, radius = r * 0.42f, center = Offset(x + r * 0.2f, y + r * 2.1f))
}

/** celebrating / done：头两侧的星星一闪一闪。 */
private fun DrawScope.drawSparkles(cx: Float, cy: Float, u: Float, phase: Float, many: Boolean) {
    val spots = if (many) listOf(-0.42f to -0.22f, 0.44f to -0.16f, -0.30f to 0.10f, 0.34f to 0.14f) else listOf(-0.40f to -0.18f, 0.42f to -0.12f)
    spots.forEachIndexed { i, (dx, dy) ->
        val t = (phase + i * 0.25f) % 1f
        val k = sin(t * PI.toFloat()).coerceIn(0f, 1f)
        val r = u * (0.030f + 0.022f * k)
        val c = Offset(cx + dx * u, cy + dy * u - t * u * 0.04f)
        drawFourStar(c, r, MallowCrownHeart.copy(alpha = 0.35f + 0.65f * k))
    }
}

private fun DrawScope.drawFourStar(c: Offset, r: Float, color: Color) {
    val path = Path().apply {
        moveTo(c.x, c.y - r)
        quad(c.x + r * 0.18f, c.y - r * 0.18f, c.x + r, c.y)
        quad(c.x + r * 0.18f, c.y + r * 0.18f, c.x, c.y + r)
        quad(c.x - r * 0.18f, c.y + r * 0.18f, c.x - r, c.y)
        quad(c.x - r * 0.18f, c.y - r * 0.18f, c.x, c.y - r)
        close()
    }
    drawPath(path, color = color)
}

/** petted：头顶飘起的两颗小爱心。 */
private fun DrawScope.drawHearts(cx: Float, cy: Float, u: Float, phase: Float) {
    for (i in 0 until 2) {
        val t = (phase + i * 0.5f) % 1f
        val alpha = (1f - t).coerceIn(0f, 1f)
        val r = u * (0.030f + 0.012f * i)
        val c = Offset(cx + (if (i == 0) -0.16f else 0.18f) * u + sin(t * TAU) * u * 0.02f, cy - t * u * 0.16f)
        drawHeart(c, r, AccentColor.copy(alpha = alpha * 0.9f))
    }
}

private fun DrawScope.drawHeart(c: Offset, r: Float, color: Color) {
    val path = Path().apply {
        moveTo(c.x, c.y + r * 0.9f)
        cubicTo(c.x - r * 1.5f, c.y - r * 0.2f, c.x - r * 0.6f, c.y - r * 1.2f, c.x, c.y - r * 0.35f)
        cubicTo(c.x + r * 0.6f, c.y - r * 1.2f, c.x + r * 1.5f, c.y - r * 0.2f, c.x, c.y + r * 0.9f)
        close()
    }
    drawPath(path, color = color)
}

/** error：额角一滴汗。 */
private fun DrawScope.drawSweat(x: Float, y: Float, u: Float, phase: Float) {
    val t = phase % 1f
    val alpha = (1f - t).coerceIn(0f, 1f)
    val r = u * 0.028f
    val c = Offset(x, y + t * u * 0.06f)
    val path = Path().apply {
        moveTo(c.x, c.y - r * 1.5f)
        quad(c.x + r * 1.1f, c.y + r * 0.2f, c.x, c.y + r)
        quad(c.x - r * 1.1f, c.y + r * 0.2f, c.x, c.y - r * 1.5f)
        close()
    }
    drawPath(path, color = BlueBright.copy(alpha = 0.75f * alpha))
}

/** 二次贝塞尔的短名（Compose 1.7 起 Path 自带 quadraticTo）。 */
private fun Path.quad(cx: Float, cy: Float, x: Float, y: Float) {
    quadraticTo(cx, cy, x, y)
}
