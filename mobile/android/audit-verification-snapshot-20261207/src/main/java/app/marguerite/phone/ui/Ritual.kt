package app.marguerite.phone.ui

import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.rotate
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import java.util.Random
import kotlin.math.PI
import kotlin.math.cos
import kotlin.math.hypot
import kotlin.math.min
import kotlin.math.sin

// ─────────────────────────────────────────────────────────────────────────────
// Ritual.kt — 首开仪式「晨光序章」（docs/design/2026-12-02-three-surfaces-upgrade-plan）。
//
// 仅首次冷启动播一次（"marguerite" 首选项里的 ritual_seen_v1 由 MainActivity 读写，
// 不依赖 AppModel 字段）。总时长约 13.5s，五幕时间轴的边界是 Logic.kt 的纯函数
// ritualPhaseFor（LogicTest 钉边界），本文件只按 elapsed 作画：
//   幕1 云海苏醒（0–3s）    夜空→晨曦渐变上移、双层云视差漂移、星星淡出、金色光尘
//   幕2 雏菊绽放（3–6.5s）  10 瓣逐瓣 spring 式展开、花心金光呼吸
//   幕3 花瓣与光（6.5–9.5s）雏菊轻颤撒 ≤12 片花瓣，Mallow 自光晕浮现并挥手
//   幕4 承诺（9.5–12.5s）   Mallow 收小到右上角，逐行淡入欢迎语
//   幕5 抵达（12.5–13.5s）  与 Today 同款云海渐变交叉淡出，onFinished 交回主界面
//
// 品牌纪律：只用 AppChrome.kt 的云海令牌色系（只读引用）；无位图，全 Canvas 矢量；
// 动效「温柔克制」；系统动画关闭（ANIMATOR_DURATION_SCALE == 0）时直接落终帧。
// ─────────────────────────────────────────────────────────────────────────────

/** MainActivity 用来标记「已播过首开仪式」的首选项键。 */
const val RITUAL_PREFERENCE_KEY = "ritual_seen_v1"

/** 仪式总时长（毫秒），与 ritualPhaseFor 的末段边界衔接。 */
const val RITUAL_TOTAL_MS = 13_500L

private const val ACT1_MS = 3_000L   // 云海苏醒
private const val ACT2_MS = 6_500L   // 雏菊绽放
private const val ACT3_MS = 9_500L   // 花瓣与光
private const val ACT4_MS = 12_500L  // 承诺
private const val EXIT_FADE_MS = 380L
private const val TAU = 6.2832f

// 夜空渐变 [NightSkyTop] / [NightSkyMid] / [DawnGold] 与花瓣色 [PetalWhite]、花心高光 [RitualHeartGlow]
// 都定义在 Theme.kt 的令牌定义区。

/** 系统「动画时长」被关到 0：仪式直接落终帧（等于无仪式），页面动效退化为静态。 */
@Composable
fun rememberReduceMotion(): Boolean {
    val context = LocalContext.current
    return remember {
        runCatching {
            android.provider.Settings.Global.getFloat(
                context.contentResolver, android.provider.Settings.Global.ANIMATOR_DURATION_SCALE, 1f,
            ) == 0f
        }.getOrDefault(false)
    }
}

// ── 时间轴小工具（纯数学，不起协程以外的任何异步）─────────────────────────────

private fun seg(elapsedMs: Long, startMs: Long, durMs: Long): Float =
    ((elapsedMs - startMs).toFloat() / durMs.toFloat()).coerceIn(0f, 1f)

private fun ramp(t: Float, lo: Float, hi: Float): Float = ((t - lo) / (hi - lo)).coerceIn(0f, 1f)

private fun easeOut(t: Float): Float { val u = 1f - t; return 1f - u * u * u }

private fun easeInOut(t: Float): Float = t * t * (3f - 2f * t)

/** 近似 spring 的回弹收敛（0→略过冲→1），用于逐瓣展开与浮现。 */
private fun easeOutBack(t: Float): Float {
    if (t <= 0f) return 0f
    if (t >= 1f) return 1f
    val c1 = 1.70158f
    val c3 = c1 + 1f
    val p = t - 1f
    return 1f + c3 * p * p * p + c1 * p * p
}

/** 「上移 + 淡入」的一次性入场层（由 elapsed 驱动，随帧平滑，不做整页重放）。 */
private fun Modifier.lineIn(elapsedMs: Long, startMs: Long, durMs: Long): Modifier = graphicsLayer {
    val t = seg(elapsedMs, startMs, durMs)
    alpha = t
    translationY = (1f - easeOut(t)) * 24f
}

// ── 粒子规格（固定种子，构图可复现）──────────────────────────────────────────

private class StarSpec(val fx: Float, val fy: Float, val r: Float, val tw: Float)
private class DustSpec(val fx: Float, val fy: Float, val r: Float, val rise: Float)
private class PuffSpec(val fx: Float, val fy: Float, val rw: Float, val rh: Float)
private class BurstSpec(
    val startMs: Long, val ang: Float, val speed: Float, val size: Float,
    val spin0: Float, val spinRate: Float, val wob: Float, val tint: Boolean,
)
private class CelebrSpec(
    val fx: Float, val phase: Float, val size: Float, val sway: Float,
    val spin0: Float, val spinRate: Float,
)

/** 单位花瓣路径：基部在原点、尖端朝 -y，绘制时 scale/rotate 定位。 */
private val UnitPetal: Path = Path().apply {
    moveTo(0f, -0.14f)
    cubicTo(0.34f, -0.42f, 0.24f, -0.92f, 0f, -1f)
    cubicTo(-0.24f, -0.92f, -0.34f, -0.42f, 0f, -0.14f)
    close()
}

private fun DrawScope.drawPetalAt(x: Float, y: Float, r: Float, rotDeg: Float, color: Color, alpha: Float) {
    if (alpha <= 0.01f || r <= 0f) return
    translate(left = x, top = y) {
        rotate(rotDeg) {
            scale(r, pivot = Offset.Zero) { drawPath(UnitPetal, color, alpha = alpha) }
        }
    }
}

// ── 首开仪式主入口 ──────────────────────────────────────────────────────────

@Composable
fun DawnRitual(onFinished: () -> Unit) {
    val instant = rememberReduceMotion()
    if (instant) {
        // 动画被关闭：直接落终帧——不作画，立刻交回主界面。
        LaunchedEffect(Unit) { onFinished() }
        return
    }

    // 唯一的时钟：每帧读 withFrameNanos 推进 elapsed，全片按它做纯函数式插值；
    // 不在组合期起线程，协程只此一个（LaunchedEffect）。
    var elapsed by remember { mutableLongStateOf(0L) }
    var exitAt by remember { mutableLongStateOf(-1L) }
    LaunchedEffect(Unit) {
        var start = -1L
        var done = false
        while (!done) {
            withFrameNanos { t ->
                if (start < 0L) start = t
                val e = (t - start) / 1_000_000L
                elapsed = if (e > RITUAL_TOTAL_MS) RITUAL_TOTAL_MS else e
            }
            val e = elapsed
            if (e >= RITUAL_TOTAL_MS) done = true
            val s = exitAt
            if (s >= 0L && e >= s + EXIT_FADE_MS) done = true
        }
        onFinished()
    }

    val ms = elapsed
    val dark = isSystemInDarkTheme()
    val phase = ritualPhaseFor(ms)
    val p1 = seg(ms, 0L, ACT1_MS)                  // 夜→晨
    val lineFade1 = 1f - seg(ms, ACT1_MS - 400L, 400L)
    val petalGrowth = remember { FloatArray(10) }
    for (i in 0 until 10) petalGrowth[i] = seg(ms, ACT1_MS + i * 120L, 450L)
    val daisyIn = seg(ms, ACT1_MS, 650L)
    val daisyOut = seg(ms, 7600L, 700L)            // 幕3 后段雏菊让位给 Mallow
    val daisyAlpha = (daisyIn - daisyOut).coerceIn(0f, 1f) * (1f - seg(ms, ACT3_MS, 600L))
    val mallowIn = seg(ms, 6900L, 800L)
    val bubbleIn = seg(ms, 7200L, 500L)
    val bubbleOut = seg(ms, ACT3_MS, 400L)
    val pM = if (phase.ordinal >= RitualPhase.PROMISE.ordinal) seg(ms, ACT3_MS, 900L) else 0f
    val arrive = seg(ms, ACT4_MS, RITUAL_TOTAL_MS - ACT4_MS)
    val waveV = if (ms in 7300L..8900L) seg(ms, 7300L, 1600L) else -1f
    val skipA = if (exitAt < 0L) 1f else (1f - seg(ms, exitAt, EXIT_FADE_MS)).coerceIn(0f, 1f)

    // 粒子/云层构图：固定种子，重组不重排（remember 只在组合期取值，合法）。
    val stars = remember {
        val rnd = Random(20261202L)
        List(14) { StarSpec(rnd.nextFloat(), rnd.nextFloat() * 0.6f, 1.1f + rnd.nextFloat() * 1.7f, rnd.nextFloat() * TAU) }
    }
    val dust = remember {
        val rnd = Random(91042L)
        List(10) { DustSpec(rnd.nextFloat(), 0.35f + rnd.nextFloat() * 0.6f, 1.1f + rnd.nextFloat() * 1.6f, 0.45f + rnd.nextFloat() * 0.8f) }
    }
    val cloudBack = remember {
        val rnd = Random(33101L)
        List(3) { PuffSpec(rnd.nextFloat(), 0.52f + rnd.nextFloat() * 0.12f, 0.5f + rnd.nextFloat() * 0.24f, 0.13f + rnd.nextFloat() * 0.05f) }
    }
    val cloudFront = remember {
        val rnd = Random(40927L)
        List(3) { PuffSpec(rnd.nextFloat(), 0.70f + rnd.nextFloat() * 0.16f, 0.55f + rnd.nextFloat() * 0.3f, 0.15f + rnd.nextFloat() * 0.06f) }
    }
    val burst = remember {
        List(12) { i ->
            val r = Random(555_000L + i)
            BurstSpec(
                startMs = 6780L + i * 70L,
                ang = ((0.12f + 0.76f * r.nextFloat()) * PI).toFloat(),   // 朝下与两侧流出
                speed = 0.5f + r.nextFloat() * 0.5f,
                size = 8f + r.nextFloat() * 6f,
                spin0 = r.nextFloat() * 360f,
                spinRate = (r.nextFloat() - 0.5f) * 320f,
                wob = 0.8f + r.nextFloat() * 1.4f,
                tint = i % 4 == 0,
            )
        }
    }

    Box(Modifier.fillMaxSize().alpha(skipA)) {
        // 幕1＋通用地基：夜空→晨曦渐变、星星、双层视差云、金色光尘。
        Canvas(Modifier.fillMaxSize()) {
            val w = size.width
            val h = size.height
            val horizonY = lerp(0.98f, 0.55f, p1)
            drawRect(
                Brush.verticalGradient(
                    0f to lerp(NightSkyTop, CsSkyTop, p1),
                    (horizonY * 0.6f).coerceAtMost(0.94f) to lerp(NightSkyMid, CsSkyMid, p1),
                    horizonY to DawnGold,
                    1f to lerp(NightSkyMid.copy(alpha = 0.9f), CsHorizon, p1),
                ),
            )
            // 星星：≤14 粒固定种子，前 2s 淡出，带轻微闪烁。
            val starA = 1f - seg(ms, 400L, 1600L)
            if (starA > 0.01f) {
                stars.forEach { sp ->
                    val tw = 0.65f + 0.35f * sin(ms.toFloat() / 260f + sp.tw)
                    drawCircle(
                        color = Color.White,
                        radius = sp.r * density,
                        center = Offset(sp.fx * w, sp.fy * h),
                        alpha = starA * tw * 0.9f,
                    )
                }
            }
            // 双层云（视差）：后层慢、前层快；低透明度径向渐变大椭圆。
            drawCloudLayer(cloudBack, ms, w, h, speedFraction = 26_000f, puffAlpha = 0.10f, tint = lerp(Color.White, CsHorizon, p1 * 0.7f))
            drawCloudLayer(cloudFront, ms, w, h, speedFraction = 15_000f, puffAlpha = 0.16f, tint = lerp(Color.White, CsHorizon, p1 * 0.7f))
            // 金色光尘：缓慢上浮（只在仪式前中段出现）。
            val dustA = (1f - seg(ms, ACT2_MS, 1500L)) * 0.55f
            if (dustA > 0.01f) {
                dust.forEach { d ->
                    val travel = (ms * d.rise * 0.045f) % (h * 0.55f)
                    val x = d.fx * w + sin(ms.toFloat() / 900f + d.fx * TAU) * w * 0.012f
                    val y = d.fy * h - travel
                    drawCircle(CsGold, radius = d.r * density, center = Offset(x, y), alpha = dustA * 0.5f)
                }
            }
        }

        // 幕2/幕3：180dp 雏菊，居中、可轻颤、随 Mallow 出现而让位。
        if (daisyAlpha > 0.01f) {
            Canvas(Modifier.fillMaxSize().alpha(daisyAlpha)) {
                val jitter = sin((ms - 6520f) / 70f) * 3.2f * (1f - seg(ms, 6500L, 520L))
                val grow = if (phase == RitualPhase.AWAKEN) p1 else 1f // 幕2 期间整体微涨
                drawRitualDaisy(
                    center = Offset(size.width / 2f, size.height / 2f),
                    radius = 180.dp.toPx() / 2f,
                    growth = petalGrowth,
                    tilt = jitter,
                    glow = 0.5f + 0.5f * sin(ms.toFloat() / 1400f * PI.toFloat()),
                    extra = grow * 0.03f,
                )
            }
        }

        // 幕3：雏菊轻颤后撒出的花瓣（≤12 片，与 cs-petals 纪律一致）。
        if (ms >= 6700L && ms < 11500L) {
            Canvas(Modifier.fillMaxSize()) {
                val w = size.width
                val h = size.height
                val ox = w / 2f
                val oy = h / 2f
                val maxDist = hypot(w, h) * 0.62f
                burst.forEach { sp ->
                    val t = seg(ms, sp.startMs, 2400L)
                    if (t <= 0f) return@forEach
                    val dist = maxDist * sp.speed * easeOut(t)
                    val x = ox + cos(sp.ang) * dist + sin(t * TAU * sp.wob + sp.spin0) * w * 0.02f
                    val y = oy + sin(sp.ang) * dist + t * t * h * 0.16f
                    val a = (1f - ramp(t, 0.72f, 1f)) * 0.8f
                    drawPetalAt(x, y, sp.size * density, sp.spin0 + t * sp.spinRate, if (sp.tint) CsPetalPink else Color.White, a)
                }
            }
        }

        // 幕3/幕4：Mallow 自光晕浮现（scale 0.9→1 + 淡入），幕4 收小移到右上角。
        if (ms >= ACT2_MS) {
            BoxWithConstraints(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                val inA = easeOut(mallowIn)
                val sizeFrac = (0.34f - 0.20f * easeInOut(pM)).coerceAtLeast(0.13f)
                val avatarSize: Dp = maxWidth * sizeFrac
                val startX = (maxWidth - avatarSize) / 2f
                val startY = (maxHeight - avatarSize) / 2f + 10.dp
                val endX = maxWidth - avatarSize - 12.dp
                val endY = 22.dp
                Box(
                    Modifier
                        .align(Alignment.TopStart)
                        .offset(x = lerpDp(startX, endX, easeInOut(pM)), y = lerpDp(startY, endY, easeInOut(pM)))
                        .size(avatarSize)
                        .graphicsLayer {
                            alpha = inA
                            scaleX = 0.9f + 0.1f * inA
                            scaleY = 0.9f + 0.1f * inA
                        },
                    contentAlignment = Alignment.Center,
                ) {
                    // 光晕：花心同族金，随浮现扩散一次。
                    Canvas(Modifier.matchParentSize()) {
                        val c = center
                        val gr = this.size.minDimension * (0.62f + 0.06f * sin(ms.toFloat() / 3800f * TAU))
                        drawCircle(
                            brush = Brush.radialGradient(
                                listOf(CsDaisyHeart.copy(alpha = 0.26f * inA), CsDaisyHeart.copy(alpha = 0f)),
                                center = c, radius = gr,
                            ),
                            radius = gr, center = c,
                        )
                    }
                    MallowAvatar(avatarSize, MallowState.IDLE, wave = waveV)
                }
            }
        }

        // 文案层（逐字采用规格给定文本，不改写）。
        if (phase == RitualPhase.DAWN) {
            Text(
                "夜里最后一颗星还在，云海已经开始发亮。",
                style = MaterialTheme.typography.titleMedium,
                color = RitualDawnText,
                textAlign = TextAlign.Center,
                modifier = Modifier.align(Alignment.BottomCenter).fillMaxWidth()
                    .padding(horizontal = 36.dp, vertical = 120.dp)
                    .lineIn(ms, 700L, 900L).alpha(lineFade1),
            )
        }
        if (phase == RitualPhase.AWAKEN || ms in ACT2_MS..7300L) {
            Text(
                "一朵雏菊，正为你慢慢睁开眼。",
                style = MaterialTheme.typography.titleMedium,
                color = Ink.copy(alpha = 0.82f),
                textAlign = TextAlign.Center,
                modifier = Modifier.align(Alignment.BottomCenter).fillMaxWidth()
                    .padding(horizontal = 36.dp, vertical = 128.dp)
                    .lineIn(ms, 3500L, 800L).alpha(1f - seg(ms, 7000L, 300L)),
            )
        }
        if (ms in 7100L..10100L) {
            // 气泡：Mallow 的第一句问候。
            Box(
                Modifier
                    .align(Alignment.Center)
                    .offset(x = 92.dp, y = (-86).dp)
                    .graphicsLayer { alpha = min(bubbleIn, 1f - bubbleOut) }
                    .clip(RoundedCornerShape(CornerBubble))
                    .background(Color.White.copy(alpha = 0.94f))
                    .padding(horizontal = 14.dp, vertical = 10.dp),
            ) {
                Text("嗨——往后的日子，换我陪你。", style = MaterialTheme.typography.bodyMedium, color = Ink, textAlign = TextAlign.Center)
            }
        }
        if (ms >= ACT3_MS - 250L && ms < RITUAL_TOTAL_MS) {
            // 幕4：大标题 + 三行承诺 + 小字，每行错 350ms 淡入。
            Column(
                Modifier.align(Alignment.Center).fillMaxWidth()
                    .offset(y = (-18).dp - 34.dp * pM),
                horizontalAlignment = Alignment.CenterHorizontally,
            ) {
                Text(
                    "你好，我是玛格丽特。",
                    style = MaterialTheme.typography.headlineLarge,
                    color = Ink,
                    modifier = Modifier.lineIn(ms, 9800L, 500L),
                )
                Spacer(Modifier.height(22.dp))
                listOf("替你记住", "替你跟着", "替你把事做完").forEachIndexed { i, line ->
                    Text(
                        line,
                        style = MaterialTheme.typography.titleLarge,
                        color = lerp(Ink, CsGold, 0.34f),
                        modifier = Modifier.lineIn(ms, 10150L + i * 350L, 480L),
                    )
                    Spacer(Modifier.height(10.dp))
                }
                Spacer(Modifier.height(6.dp))
                Text(
                    "再晚，都有人等你回家。",
                    style = MaterialTheme.typography.bodyMedium,
                    color = Ink.copy(alpha = 0.62f),
                    modifier = Modifier.lineIn(ms, 11350L, 520L),
                )
            }
        }

        // 幕5：与 Today 首页同款的云海渐变交叉淡出（深色对夜景，避免闪白）。
        if (arrive > 0.001f) {
            val cover = if (dark) {
                Brush.verticalGradient(listOf(CsNightTop, CsNightMid, CsNightHorizon))
            } else {
                CloudseaGradient
            }
            Box(Modifier.fillMaxSize().alpha(easeInOut(arrive)).background(cover))
        }

        // 任意时刻可跳过：点一下进入 380ms 平滑退场，然后交回主界面。
        Text(
            "跳过",
            style = MaterialTheme.typography.labelLarge,
            color = Color.White.copy(alpha = 0.88f),
            modifier = Modifier.align(Alignment.BottomCenter).padding(bottom = 44.dp)
                .clip(RoundedCornerShape(50))
                .background(Color.Black.copy(alpha = 0.18f))
                .clickableNoRipple { if (exitAt < 0L) exitAt = elapsed }
                .padding(horizontal = 24.dp, vertical = 10.dp),
        )
    }
}

// ── 作画细节 ────────────────────────────────────────────────────────────────

/** 一层视差云：整体按 elapsed 横向缓移，椭圆出屏后从另一侧接回。 */
private fun DrawScope.drawCloudLayer(specs: List<PuffSpec>, ms: Long, w: Float, h: Float, speedFraction: Float, puffAlpha: Float, tint: Color) {
    val span = w * 1.8f
    val shift = ms * (w / speedFraction)
    specs.forEach { p ->
        val cx = (((p.fx * span + shift) % span) - w * 0.4f)
        val cy = p.fy * h
        val rx = p.rw * w
        val ry = p.rh * h
        val brush = Brush.radialGradient(
            listOf(tint.copy(alpha = puffAlpha), tint.copy(alpha = 0f)),
            center = Offset(cx, cy), radius = maxOf(rx, ry),
        )
        drawOval(brush, topLeft = Offset(cx - rx, cy - ry), size = Size(rx * 2f, ry * 2f))
    }
}

/** 仪式雏菊：10 瓣自花心逐瓣展开，花心金光呼吸扩散（全 Canvas 自绘，不复用位图）。 */
private fun DrawScope.drawRitualDaisy(center: Offset, radius: Float, growth: FloatArray, tilt: Float, glow: Float, extra: Float) {
    val n = growth.size
    rotate(tilt, pivot = center) {
        for (i in 0 until n) {
            val g = growth[i]
            if (g <= 0.002f) continue
            val s = easeOutBack(g) * radius * (1f + extra)
            rotate(360f / n * i, pivot = center) {
                translate(left = center.x, top = center.y) {
                    // 白色花瓣，偶数瓣带一点花瓣粉，避免整片死白。
                    val petalColor = if (i % 4 == 3) CsPetalPink else PetalWhite
                    drawPetalAt(0f, 0f, s, 0f, petalColor, (g * 0.96f).coerceIn(0f, 1f))
                }
            }
        }
    }
    // 花心：金色圆盘 + 呼吸扩散的光晕。
    val heartR = radius * 0.16f
    drawCircle(
        brush = Brush.radialGradient(
            listOf(CsDaisyHeart.copy(alpha = 0.5f * glow), CsDaisyHeart.copy(alpha = 0f)),
            center = center, radius = heartR * (2.2f + glow),
        ),
        radius = heartR * (2.2f + glow), center = center,
    )
    drawCircle(CsDaisyHeart, radius = heartR, center = center, alpha = growth.firstOrNull()?.coerceIn(0.2f, 1f) ?: 0.2f)
    drawCircle(RitualHeartGlow, radius = heartR * 0.45f, center = center, alpha = 0.85f)
}

// ── 可复用：轻量花瓣粒子（Onboarding 末页庆祝也用它，cs-petals ≤12 纪律）────

@Composable
fun PetalCelebration(modifier: Modifier = Modifier, count: Int = 10, seed: Long = 4242L, loopMs: Int = 5600) {
    val reduce = rememberReduceMotion()
    val transition = rememberInfiniteTransition(label = "celebrate")
    val loop by transition.animateFloat(
        0f, 1f, infiniteRepeatable(tween(loopMs, easing = LinearEasing), RepeatMode.Restart), label = "loop",
    )
    val specs = remember(count, seed) {
        List(count.coerceIn(1, 12)) { i ->
            val r = Random(seed + i * 31L)
            CelebrSpec(
                fx = r.nextFloat(),
                phase = i.toFloat() / count.coerceAtLeast(1) + r.nextFloat() * 0.08f,
                size = 8f + r.nextFloat() * 7f,
                sway = 10f + r.nextFloat() * 22f,
                spin0 = r.nextFloat() * 360f,
                spinRate = (r.nextFloat() - 0.5f) * 240f,
            )
        }
    }
    Canvas(modifier) {
        val w = size.width
        val h = size.height
        specs.forEachIndexed { i, sp ->
            // 动画关闭时停在一张散开的静态构图，不再循环。
            val prog = if (reduce) 0.3f + i * 0.05f else (loop + sp.phase) % 1f
            val x = sp.fx * w + sin(prog * TAU + sp.spin0) * sp.sway * density
            val y = -sp.size * density * 1.2f + prog * (h + sp.size * density * 2.4f)
            val a = min(ramp(prog, 0f, 0.08f), 1f - ramp(prog, 0.8f, 1f)) * 0.5f
            drawPetalAt(x, y, sp.size * density, sp.spin0 + prog * sp.spinRate, if (i % 3 == 0) CsPetalPink else Color.White, a)
        }
    }
}

private fun lerpDp(start: Dp, stop: Dp, fraction: Float): Dp =
    Dp(lerp(start.value, stop.value, fraction))

private fun lerp(start: Float, stop: Float, fraction: Float): Float = start + (stop - start) * fraction.coerceIn(0f, 1f)
