package app.marguerite.phone.ui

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
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.rotate
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp

// ─────────────────────────────────────────────────────────────────────────────
// MallowAvatar — 仿 muse 的动态状态头像（Mallow 为形象）。
//
// 状态全集与 webui DollCompanion / workbench MallowApp 的 15 态对齐：
//   idle listening thinking working done error celebrating
//   looking puzzled dozing petted proud shy greeting attentive
// 手机端只由**真实信号**驱动（thinking=回复生成中、working=任务进行、dozing=深夜、
// error=操作失败、done=任务刚完成），没有信号的状态绝不凭空摆拍（诚实纪律）。
//
// 形象是简笔 Mallow：圆头 + 两耳 + 腮红 + 点眼 + 弧嘴；working 时出现笔记本
// 与交替敲击的双臂（「在笔记本上打字的 Mallow」）。纯 Canvas 矢量，无位图。
// ─────────────────────────────────────────────────────────────────────────────

/** Mallow 15 态（与桌面端 DollState 全集同名同义）。 */
enum class MallowState {
    IDLE, LISTENING, THINKING, WORKING, DONE, ERROR, CELEBRATING,
    LOOKING, PUZZLED, DOZING, PETTED, PROUD, SHY, GREETING, ATTENTIVE,
}

// 色板（与 webui DollCompanion 的 --doll-* 一致；裸色只出现在本绘制层，
// 不进 MaterialTheme 正文色，与 AppChrome 装饰令牌同纪律）。
private val BodyColor = Color(0xFFFBEED9)
private val BlushColor = Color(0xFFF4A7B8)
private val AccentColor = Color(0xFFE58AA0)
private val AccentSoftColor = Color(0xFFFDE3EA)
private val InkColor = Color(0xFF3D2C2E)
private val WhiteColor = Color(0xFFFFFFFF)
private val NotebookColor = Color(0xFFDCE9F5)
private val NotebookEdgeColor = Color(0xFFB9A46B)

/** 动态状态头像：[state] 驱动动画；[size] 为整体（含头顶耳朵）边长；
 *  [outfit] 为养成解锁装扮（daisy-crown/star-pin/golden-ribbon/cloud-cape，与 webui 同集）。 */
@Composable
fun MallowAvatar(size: Dp, state: MallowState, modifier: Modifier = Modifier, outfit: String? = null) {
    val transition = rememberInfiniteTransition(label = "mallow")
    // 呼吸：idle/attentive 缓；working/celebrating 更快更有劲。
    val breatheSpec = when (state) {
        MallowState.WORKING, MallowState.CELEBRATING, MallowState.PETTED ->
            infiniteRepeatable<Float>(tween(1100, easing = LinearEasing), RepeatMode.Reverse)
        else -> infiniteRepeatable<Float>(tween(2400, easing = LinearEasing), RepeatMode.Reverse)
    }
    val breathe by transition.animateFloat(0.96f, 1.02f, breatheSpec, label = "breathe")
    // 眨眼：约 4s 一轮，闭合相位极短（180ms 等效）。
    val blinkPhase by transition.animateFloat(
        0f, 1f, infiniteRepeatable(tween(4000, easing = LinearEasing)), label = "blink",
    )
    val blink = blinkPhase > 0.955f
    // 打字手：working 时左右臂交替（0↔1 方波近似）。
    val typing by transition.animateFloat(
        0f, 1f, infiniteRepeatable(tween(240, easing = LinearEasing), RepeatMode.Reverse), label = "typing",
    )
    // 弹跳：done/celebrating。
    val hop by transition.animateFloat(
        0f, 1f, infiniteRepeatable(tween(700, easing = LinearEasing), RepeatMode.Restart), label = "hop",
    )
    // 漂浮点：thinking。
    val dots by transition.animateFloat(
        0f, 1f, infiniteRepeatable(tween(1600, easing = LinearEasing), RepeatMode.Restart), label = "dots",
    )
    // Zzz：dozing。
    val zzz by transition.animateFloat(
        0f, 1f, infiniteRepeatable(tween(2600, easing = LinearEasing), RepeatMode.Restart), label = "zzz",
    )

    Box(modifier.size(size)) {
        val state0 = state
        Canvas(Modifier.size(size)) {
            val w = this.size.width
            val h = this.size.height
            when (state0) {
                MallowState.DONE, MallowState.CELEBRATING, MallowState.PETTED ->
                    translate(top = -hop * hop * h * 0.07f) { drawMallow(this, w, h, breathe, blink, state0, outfit) }
                else -> drawMallow(this, w, h, breathe, blink, state0, outfit)
            }
            when (state0) {
                MallowState.THINKING -> drawThinkingDots(this, w, h, dots)
                MallowState.DOZING -> drawZzz(this, w, h, zzz)
                MallowState.PUZZLED -> drawQuestionMark(this, w, h)
                else -> {}
            }
        }
    }
}

/** 主体：按状态调整姿态后绘制简笔 Mallow；[outfit] 装扮随养成解锁穿戴。 */
private fun drawMallow(scope: DrawScope, w: Float, h: Float, breathe: Float, blink: Boolean, state: MallowState, outfit: String?) = with(scope) {
    val cx = w / 2f
    val headR = w * 0.30f
    val headCy = h * 0.40f
    val bodyW = w * 0.34f
    val bodyH = h * 0.22f
    val bodyCy = h * 0.74f

    // 姿态系数。
    val headTilt = when (state) {
        MallowState.THINKING, MallowState.PUZZLED -> -9f
        MallowState.LISTENING, MallowState.LOOKING -> 6f
        MallowState.SHY -> 12f
        MallowState.ERROR -> 0f
        else -> 0f
    }
    val earDrop = when (state) {
        MallowState.ERROR, MallowState.SHY -> 0.42f   // 耳朵耷拉
        MallowState.LISTENING, MallowState.GREETING -> -0.10f // 耳朵竖起
        else -> 0f
    }
    val bodyLift = when (state) {
        MallowState.ERROR -> h * 0.03f                // 整体下沉
        MallowState.DOZING -> h * 0.05f
        else -> 0f
    }
    val eyeOpen = when (state) {
        MallowState.DOZING -> 0.12f
        MallowState.PETTED, MallowState.SHY -> 0.35f  // 眯眼笑
        else -> 1f
    }
    val mouthSmile = when (state) {
        MallowState.DONE, MallowState.CELEBRATING, MallowState.PETTED, MallowState.GREETING, MallowState.PROUD -> 1f
        MallowState.ERROR -> -0.6f
        MallowState.PUZZLED -> -0.2f
        else -> 0.4f
    }

    // working：先画笔记本（在最底层、身体之前），Mallow 坐在它后面。
    if (state == MallowState.WORKING) drawNotebook(scope, w, h)

    // 云披：身体之后的披风层（先画，被身体遮出领口）。
    if (outfit == "cloud-cape") {
        drawOval(
            color = AccentSoftColor,
            topLeft = Offset(cx - bodyW * 0.72f, bodyCy - bodyH * 0.55f),
            size = Size(bodyW * 1.44f, bodyH * 1.5f),
        )
    }

    translate(top = bodyLift) {
        // 身体（呼吸作用在身体纵向）。
        scale(1f, breathe, pivot = Offset(cx, bodyCy + bodyH / 2f)) {
            drawRoundRect(
                color = BodyColor,
                topLeft = Offset(cx - bodyW / 2f, bodyCy - bodyH / 2f),
                size = Size(bodyW, bodyH),
                cornerRadius = CornerRadius(bodyW * 0.35f, bodyH * 0.5f),
            )
            // 领口点缀。
            drawCircle(AccentColor, radius = bodyW * 0.09f, center = Offset(cx, bodyCy + bodyH * 0.10f))
        }

        // working：双臂在笔记本上交替敲击（「在笔记本上打字的 Mallow」）。
        if (state == MallowState.WORKING) drawArms(scope, w, h, breathe)

        // 头（带姿态倾斜）。
        rotate(headTilt, pivot = Offset(cx, headCy)) {
            // 耳朵（左/右，可耷拉/竖起）。
            drawEar(scope, cx - headR * 0.78f, headCy - headR * 0.78f, headR * 0.30f, -0.35f + earDrop)
            drawEar(scope, cx + headR * 0.78f, headCy - headR * 0.78f, headR * 0.30f, 0.35f - earDrop)
            // 头。
            drawCircle(BodyColor, radius = headR, center = Offset(cx, headCy))
            // 刘海一撮。
            drawCircle(AccentSoftColor, radius = headR * 0.22f, center = Offset(cx - headR * 0.12f, headCy - headR * 0.72f))
            // 腮红。
            drawCircle(BlushColor, radius = headR * 0.16f, center = Offset(cx - headR * 0.55f, headCy + headR * 0.28f))
            drawCircle(BlushColor, radius = headR * 0.16f, center = Offset(cx + headR * 0.55f, headCy + headR * 0.28f))
            // 眼睛（blink 时闭成短横线；eyeOpen 控制睁幅）。
            drawEyes(scope, cx, headCy, headR, blink, eyeOpen)
            // 嘴（弧线，smile 决定方向）。
            drawMouth(scope, cx, headCy + headR * 0.42f, headR * 0.22f, mouthSmile)
        }
        // 装扮（头饰/颈饰）随养成解锁穿戴，与 webui DollCompanion outfits 同集。
        when (outfit) {
            "daisy-crown" -> drawDaisyCrown(scope, cx, headCy - headR * 0.92f, headR * 0.30f)
            "star-pin" -> drawStarPin(scope, cx + headR * 0.62f, headCy - headR * 0.55f, headR * 0.22f)
            "golden-ribbon" -> drawGoldenRibbon(scope, cx, headCy + headR * 0.95f, headR * 0.34f)
            else -> {}
        }
    }
}

/** 雏菊冠：头顶六瓣小白花 + 金心。 */
private fun drawDaisyCrown(scope: DrawScope, cx: Float, cy: Float, r: Float) = with(scope) {
    for (i in 0 until 6) {
        val a = Math.toRadians((i * 60).toDouble())
        val px = cx + (kotlin.math.cos(a) * r * 0.62f).toFloat()
        val py = cy + (kotlin.math.sin(a) * r * 0.62f).toFloat()
        drawCircle(WhiteColor, radius = r * 0.42f, center = Offset(px, py))
    }
    drawCircle(Color(0xFFF2C94C), radius = r * 0.34f, center = Offset(cx, cy))
}

/** 星徽：头侧五角星（简化为四向尖角 + 中心）。 */
private fun drawStarPin(scope: DrawScope, cx: Float, cy: Float, r: Float) = with(scope) {
    val path = Path()
    for (i in 0 until 10) {
        val a = Math.toRadians((i * 36 - 90).toDouble())
        val rad = if (i % 2 == 0) r else r * 0.45f
        val px = cx + (kotlin.math.cos(a) * rad).toFloat()
        val py = cy + (kotlin.math.sin(a) * rad).toFloat()
        if (i == 0) path.moveTo(px, py) else path.lineTo(px, py)
    }
    path.close()
    drawPath(path, color = AccentColor)
}

/** 金缎：颈下蝴蝶结（两翼 + 结）。 */
private fun drawGoldenRibbon(scope: DrawScope, cx: Float, cy: Float, r: Float) = with(scope) {
    val gold = Color(0xFFD9A441)
    val goldDeep = Color(0xFFB9822E)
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
    drawPath(left, color = gold)
    drawPath(right, color = gold)
    drawCircle(goldDeep, radius = r * 0.34f, center = Offset(cx, cy))
}

/** 单耳：椭圆，rotate 表达耷拉/竖起。 */
private fun drawEar(scope: DrawScope, x: Float, y: Float, r: Float, rotateDeg: Float) = with(scope) {
    rotate(rotateDeg, pivot = Offset(x, y)) {
        drawOval(
            color = BodyColor,
            topLeft = Offset(x - r * 0.62f, y - r * 1.35f),
            size = Size(r * 1.24f, r * 1.7f),
        )
        drawOval(
            color = AccentSoftColor,
            topLeft = Offset(x - r * 0.34f, y - r * 1.05f),
            size = Size(r * 0.68f, r * 1.1f),
        )
    }
}

/** 双眼：点眼 + 高光；blink/eyeOpen 压扁为线。 */
private fun drawEyes(scope: DrawScope, cx: Float, cy: Float, headR: Float, blink: Boolean, eyeOpen: Float) = with(scope) {
    val open = if (blink) 0.12f else eyeOpen
    val eyeR = headR * 0.13f
    for (dx in listOf(-headR * 0.42f, headR * 0.42f)) {
        val c = Offset(cx + dx, cy + headR * 0.02f)
        if (open > 0.25f) {
            drawOval(
                color = InkColor,
                topLeft = Offset(c.x - eyeR, c.y - eyeR * open),
                size = Size(eyeR * 2f, eyeR * 2f * open),
            )
            if (open > 0.8f) {
                drawCircle(WhiteColor, radius = eyeR * 0.30f, center = Offset(c.x + eyeR * 0.30f, c.y - eyeR * 0.30f))
            }
        } else {
            // 闭眼：短横线。
            drawLine(
                color = InkColor,
                start = Offset(c.x - eyeR * 0.9f, c.y),
                end = Offset(c.x + eyeR * 0.9f, c.y),
                strokeWidth = headR * 0.07f,
                cap = StrokeCap.Round,
            )
        }
    }
}

/** 嘴：弧线；smile>0 上扬、<0 下垂。 */
private fun drawMouth(scope: DrawScope, cx: Float, cy: Float, r: Float, smile: Float) = with(scope) {
    val lift = r * smile
    val path = Path().apply {
        moveTo(cx - r, cy - lift)
        quadraticBezierTo(cx, cy + lift, cx + r, cy - lift)
    }
    drawPath(path, color = InkColor, style = androidx.compose.ui.graphics.drawscope.Stroke(width = r * 0.22f, cap = StrokeCap.Round))
}

/** 笔记本：底座 + 屏幕微光（working 态专属）。 */
private fun drawNotebook(scope: DrawScope, w: Float, h: Float) = with(scope) {
    val cx = w / 2f
    val nbW = w * 0.52f
    val nbH = h * 0.16f
    val nbTop = h * 0.66f
    // 键盘底座。
    drawRoundRect(
        color = NotebookColor,
        topLeft = Offset(cx - nbW / 2f, nbTop),
        size = Size(nbW, nbH),
        cornerRadius = CornerRadius(nbH * 0.22f),
    )
    drawRoundRect(
        color = NotebookEdgeColor,
        topLeft = Offset(cx - nbW / 2f, nbTop + nbH),
        size = Size(nbW, nbH * 0.22f),
        cornerRadius = CornerRadius(nbH * 0.10f),
    )
    // 键盘键帽（两排点）。
    val rows = 2
    val cols = 8
    for (row in 0 until rows) {
        for (col in 0 until cols) {
            val kw = nbW / (cols + 1f)
            drawRoundRect(
                color = InkColor.copy(alpha = 0.16f),
                topLeft = Offset(cx - nbW / 2f + kw * (col + 0.5f), nbTop + nbH * (0.24f + row * 0.36f)),
                size = Size(kw * 0.62f, nbH * 0.26f),
                cornerRadius = CornerRadius(nbH * 0.06f),
            )
        }
    }
}

/** 打字双臂：左右手交替落在键盘上。working 态专属。 */
private fun drawArms(scope: DrawScope, w: Float, h: Float, typing: Float) = with(scope) {
    val cx = w / 2f
    val handR = w * 0.045f
    val keyboardY = h * 0.70f
    // 左手相位 0↔1、右手反相；抬手=离键盘、落手=贴键盘。
    val leftLift = (1f - typing) * h * 0.022f
    val rightLift = typing * h * 0.022f
    for ((dx, lift) in listOf(-w * 0.16f to leftLift, w * 0.16f to rightLift)) {
        val c = Offset(cx + dx, keyboardY - lift)
        drawCircle(AccentColor, radius = handR, center = c)
        drawCircle(BodyColor, radius = handR * 0.55f, center = Offset(c.x, c.y - handR * 0.2f))
    }
}

/** thinking：右侧三个漂移点（循环浮现-上移-淡出）。 */
private fun drawThinkingDots(scope: DrawScope, w: Float, h: Float, phase: Float) = with(scope) {
    val baseX = w * 0.80f
    val baseY = h * 0.20f
    val r = w * 0.026f
    for (i in 0 until 3) {
        val t = (phase + i * 0.33f) % 1f
        val alpha = (1f - t).coerceIn(0f, 1f)
        drawCircle(
            color = InkColor.copy(alpha = alpha * 0.7f),
            radius = r,
            center = Offset(baseX + i * r * 1.6f, baseY - t * h * 0.10f),
        )
    }
}

/** dozing：右上角 Zzz 三阶漂浮。 */
private fun drawZzz(scope: DrawScope, w: Float, h: Float, phase: Float) = with(scope) {
    val baseX = w * 0.76f
    val baseY = h * 0.18f
    for (i in 0 until 3) {
        val t = (phase + i * 0.33f) % 1f
        val alpha = (1f - t).coerceIn(0f, 1f)
        val s = (0.5f + i * 0.28f) * w * 0.06f
        drawTextLikeZ(baseX + t * w * 0.10f, baseY - t * h * 0.14f - i * h * 0.08f, s, alpha)
    }
}

/** 用两段折线画「Z」。 */
private fun DrawScope.drawTextLikeZ(x: Float, y: Float, s: Float, alpha: Float) {
    val ink = InkColor.copy(alpha = alpha * 0.8f)
    drawLine(ink, Offset(x - s, y), Offset(x + s, y), strokeWidth = s * 0.28f, cap = StrokeCap.Round)
    drawLine(ink, Offset(x + s, y), Offset(x - s, y + s), strokeWidth = s * 0.28f, cap = StrokeCap.Round)
    drawLine(ink, Offset(x - s, y + s), Offset(x + s, y + s), strokeWidth = s * 0.28f, cap = StrokeCap.Round)
}

/** puzzled：头顶「?」——用三点+弧近似，不引字体依赖。 */
private fun drawQuestionMark(scope: DrawScope, w: Float, h: Float) = with(scope) {
    val x = w * 0.74f
    val y = h * 0.16f
    val r = w * 0.035f
    // 弯钩（三段短线近似问号弯）。
    drawLine(InkColor.copy(alpha = 0.75f), Offset(x - r, y + r), Offset(x - r, y - r * 0.4f), strokeWidth = r * 0.5f, cap = StrokeCap.Round)
    drawLine(InkColor.copy(alpha = 0.75f), Offset(x - r, y - r * 0.4f), Offset(x, y - r), strokeWidth = r * 0.5f, cap = StrokeCap.Round)
    drawLine(InkColor.copy(alpha = 0.75f), Offset(x, y - r), Offset(x + r, y + r * 0.2f), strokeWidth = r * 0.5f, cap = StrokeCap.Round)
    // 点。
    drawCircle(InkColor.copy(alpha = 0.75f), radius = r * 0.42f, center = Offset(x + r * 0.2f, y + r * 2.1f))
}
