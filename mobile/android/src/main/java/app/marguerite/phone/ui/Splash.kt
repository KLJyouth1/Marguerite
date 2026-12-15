package app.marguerite.phone.ui

import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.rotate
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.text.style.TextAlign
import app.marguerite.phone.R
import androidx.compose.ui.unit.dp
import java.util.Random
import kotlin.math.PI
import kotlin.math.sin
import kotlinx.coroutines.delay

// ─────────────────────────────────────────────────────────────────────────────
// CloudseaSplash — APP 启动页（docs/design/app-visual-refresh-2026-11-30.md §9）。
//
// 对齐 B 路 Splash 组件契约：64dp 雏菊缓旋 + 品牌名 + 底部金色微光条；
// 只按时间淡出（1.2s 后开始 450ms 淡出、1.65s 卸载）；不读引擎状态、
// 不写连接文案。云海渐变背景与 AppChrome.kt 同一令牌真源。
//
// 2026-12-02 回归用户增强：静态渐变换成「地平线光池 + 双层云缓慢横移 + 6 片
// 花瓣自顶飘落」，只求短时长内的“活”，位移刻意小；ANIMATOR_DURATION_SCALE==0
// 时不挂动画层，维持原静态版。
// ─────────────────────────────────────────────────────────────────────────────

/** 微光条扫过的单程时长；与桌面端 .cs-shimmer 同节奏（2.2s 循环）。 */
private const val SHIMMER_LOOP_MS = 2200

/** 动画关闭时微光条停住的亮度（= 动画起始帧）。 */
private const val SHIMMER_GLOW_REST = 0.25f

/** 微光条亮度相位；系统动画关闭时不启动无限动画，直接停在起始帧（终态）。 */
@Composable
private fun shimmerGlow(): Float {
    if (rememberReduceMotion()) return SHIMMER_GLOW_REST
    val shimmer = rememberInfiniteTransition(label = "shimmer")
    val glow by shimmer.animateFloat(
        0.25f, 0.95f,
        infiniteRepeatable(tween(SHIMMER_LOOP_MS, easing = LinearEasing), RepeatMode.Reverse),
        label = "glow",
    )
    return glow
}

/** 启动页云层横移一整段所需时长（1.65s 窗口内只走完其中一小截）。 */
private const val SPLASH_DRIFT_MS = 9000

@Composable
fun CloudseaSplash(modifier: Modifier = Modifier) {
    val reduce = rememberReduceMotion()
    var mounted by remember { mutableStateOf(true) }
    var fading by remember { mutableStateOf(false) }
    LaunchedEffect(Unit) {
        delay(1200)
        fading = true
        delay(450)
        mounted = false
    }
    val alpha by animateFloatAsState(
        targetValue = if (fading) 0f else 1f,
        animationSpec = tween(MotionSplashFade),
        label = "splash-fade",
    )
    if (!mounted) return
    val glow = shimmerGlow()
    Box(
        modifier
            .fillMaxSize()
            .alpha(alpha)
            .background(CloudseaGradient),
        contentAlignment = Alignment.Center,
    ) {
        // 静态地平线光池（对齐 Today hero 构图，动画关闭时也在）。
        SplashDawnGlow(Modifier.matchParentSize())
        // 「活」层：双层云缓移 + 花瓣飘落；动画关闭即整层不挂。
        if (!reduce) SplashAlive(Modifier.matchParentSize())
        Column(horizontalAlignment = Alignment.CenterHorizontally) {
            // 64dp 雏菊：缓旋呼吸（DaisyMark 自带 2.8s 呼吸，够「缓」）
            DaisyMark(64.dp)
            Spacer(Modifier.height(SpaceMd))
            androidx.compose.foundation.Image(
                painter = androidx.compose.ui.res.painterResource(R.drawable.brand_wordmark_dark),
                contentDescription = "Marguerite",
                modifier = Modifier.width(240.dp),
                contentScale = ContentScale.Fit,
            )
            Spacer(Modifier.height(SpaceXl))
            // 金色微光条：亮段呼吸（纯装饰，节奏与桌面端 .cs-shimmer 同源）
            Box(
                Modifier
                    .width(160.dp)
                    .height(3.dp)
                    .background(PureWhite.copy(alpha = glow), RoundedCornerShape(50)),
            )
            Spacer(Modifier.height(SpaceSmPlus))
            Text(
                "六个智能体，一朵雏菊",
                style = MaterialTheme.typography.labelMedium,
                color = CsSkyMid,
                textAlign = TextAlign.Center,
            )
        }
    }
}

/** 底部地平线暖光池：静态，给整屏一点纵深，与晨昏纪律一致。 */
@Composable
private fun SplashDawnGlow(modifier: Modifier = Modifier) {
    Canvas(modifier) {
        val c = Offset(size.width / 2f, size.height * 0.88f)
        val r = size.width * 0.62f
        drawCircle(
            brush = Brush.radialGradient(listOf(CsHorizon.copy(alpha = 0.20f), CsHorizon.copy(alpha = 0f)), center = c, radius = r),
            radius = r, center = c,
        )
    }
}

/** 单片启动页飘落花瓣（固定种子，构图可复现）。 */
private class SplashPetal(val fx: Float, val phase: Float, val r: Float, val sway: Float, val spin: Float)

/** 双层云缓慢横移 + 6 片低透明度花瓣自顶飘落；时长内位移刻意很小。 */
@Composable
private fun SplashAlive(modifier: Modifier = Modifier) {
    val t = rememberInfiniteTransition(label = "splash-alive")
    val drift by t.animateFloat(
        0f, 1f, infiniteRepeatable(tween(SPLASH_DRIFT_MS, easing = LinearEasing), RepeatMode.Restart), label = "drift",
    )
    val fall by t.animateFloat(
        0f, 1f, infiniteRepeatable(tween(MotionDrift, easing = LinearEasing), RepeatMode.Restart), label = "fall",
    )
    val petals = remember {
        val rnd = Random(31415L)
        List(6) { i ->
            SplashPetal(
                fx = 0.08f + 0.84f * i / 5f + rnd.nextFloat() * 0.04f,
                phase = i / 6f + rnd.nextFloat() * 0.08f,
                r = 5f + rnd.nextFloat() * 4f,
                sway = 6f + rnd.nextFloat() * 9f,
                spin = rnd.nextFloat() * 360f,
            )
        }
    }
    Canvas(modifier) {
        val w = size.width
        val h = size.height
        // 云两层：后层更慢更淡；短窗口内各漂移 5% / 8% 屏宽，只图「活」。
        drawSplashPuff(0.18f + drift * 0.05f, 0.62f, 0.62f, 0.16f, 0.08f)
        drawSplashPuff(0.78f + drift * 0.04f, 0.70f, 0.70f, 0.18f, 0.08f)
        drawSplashPuff(0.05f + drift * 0.08f, 0.80f, 0.74f, 0.20f, 0.11f)
        drawSplashPuff(0.62f + drift * 0.07f, 0.88f, 0.68f, 0.19f, 0.11f)
        // 花瓣：自顶飘落，透明度压在 0.3 以下，不与 64dp 雏菊抢戏。
        petals.forEachIndexed { i, p ->
            val prog = (fall + p.phase) % 1f
            val x = p.fx * w + sin(prog * (PI * 2).toFloat() + p.spin) * p.sway * density
            val y = -p.r * density * 1.4f + prog * (h + p.r * density * 2.8f)
            val a = ((1f - prog).coerceIn(0.35f, 1f)) * 0.3f
            translate(left = x, top = y) {
                rotate(p.spin + prog * 140f) {
                    drawRoundRect(
                        color = if (i % 3 == 0) CsPetalPink else PureWhite,
                        topLeft = Offset(-p.r * density * 0.45f, -p.r * density),
                        size = Size(p.r * density * 0.9f, p.r * density * 2f),
                        cornerRadius = androidx.compose.ui.geometry.CornerRadius(p.r * density * 0.45f),
                        alpha = a,
                    )
                }
            }
        }
    }
}

private fun DrawScope.drawSplashPuff(fx: Float, fy: Float, rw: Float, rh: Float, alpha: Float) {
    val cx = ((fx % 1.4f) - 0.2f) * size.width
    val cy = fy * size.height
    val rx = rw * size.width
    val ry = rh * size.height
    drawOval(
        brush = Brush.radialGradient(
            listOf(PureWhite.copy(alpha = alpha), PureWhite.copy(alpha = 0f)),
            center = Offset(cx, cy), radius = maxOf(rx, ry),
        ),
        topLeft = Offset(cx - rx, cy - ry), size = Size(rx * 2f, ry * 2f),
    )
}
