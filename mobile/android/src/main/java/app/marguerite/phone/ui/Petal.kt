package app.marguerite.phone.ui

import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.drawscope.rotate
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import app.marguerite.phone.Evidence
import app.marguerite.phone.MemoryItem
import app.marguerite.phone.Status
import app.marguerite.phone.Task
import app.marguerite.phone.Trust
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import kotlin.math.atan2
import kotlin.math.cos
import kotlin.math.hypot
import kotlin.math.min
import kotlin.math.roundToInt
import kotlin.math.sin

// ─────────────────────────────────────────────────────────────────────────────
// 「安静雏菊」——把品牌标记变成仪表盘。
//
// 六瓣各盯一件真实的事：到期 / 进行 / 待核验 / 日程 / 桌面 / 灵感。
// 亮瓣 = 今天需要你亲自看一眼；六瓣全暗 = 「今天很安静」，只剩花心。
// 这是 Marguerite 自己的东西：不开红色警告，不堆角标，用花开几分说事。
// Strike 橙仍然只给「待核验」那一瓣（与 trustColor 一致）。
// ─────────────────────────────────────────────────────────────────────────────

/** 亮瓣呼吸相位；系统动画关闭时不启动无限动画，直接停在起始帧（终态）。 */
@Composable
private fun petalBreath(): Float {
    if (rememberReduceMotion()) return 0f
    val transition = rememberInfiniteTransition(label = "petal")
    val breath by transition.animateFloat(0f, 1f, infiniteRepeatable(tween(MotionPulse, easing = FastOutSlowInEasing), RepeatMode.Reverse), label = "breath")
    return breath
}

@Composable
fun PetalDaisy(petals: List<PetalState>, size: Dp, modifier: Modifier = Modifier, onPetal: ((PetalState) -> Unit)? = null) {
    val mq = LocalMq.current
    val breath = petalBreath()
    val litCount = petals.count { it.lit }
    val description = if (litCount == 0) "安静雏菊，今天没有要你看的事"
    else "安静雏菊，$litCount 瓣要你看：" + petals.filter { it.lit }.joinToString("、") { it.label }
    Canvas(
        modifier.size(size).semantics { contentDescription = description }
            .then(if (onPetal == null) Modifier else Modifier.pointerInput(petals) {
                detectTapGestures { pos ->
                    val w = this.size.width.toFloat()
                    val h = this.size.height.toFloat()
                    val dx = pos.x - w / 2f
                    val dy = pos.y - h / 2f
                    val r = hypot(dx, dy)
                    if (r >= min(w, h) * 0.2f) {
                        var deg = Math.toDegrees(atan2(dy.toDouble(), dx.toDouble())) + 90.0
                        if (deg < 0) deg += 360.0
                        val idx = (deg / 60.0).roundToInt() % 6
                        petals.getOrNull(idx)?.let(onPetal)
                    }
                }
            })
    ) {
        val s = min(this.size.width, this.size.height)
        val c = Offset(s / 2f, s / 2f)
        val petalW = s * 0.205f
        val petalH = s * 0.40f
        val dim = if (mq.dark) mq.textFaint.copy(alpha = 0.38f) else mq.petal.copy(alpha = 0.55f)
        repeat(6) { i ->
            val p = petals.getOrNull(i)
            val lit = p?.lit == true
            val reach = if (lit) 1f + 0.04f * breath else 0.94f
            val color = when {
                !lit -> dim
                p?.key == "check" -> Strike.copy(alpha = 0.72f + 0.28f * breath)
                else -> mq.accent.copy(alpha = 0.62f + 0.38f * breath)
            }
            rotate(60f * i, pivot = c) {
                val left = c.x - petalW / 2f
                val top = c.y - s * 0.47f * reach
                drawRoundRect(color, topLeft = Offset(left, top), size = Size(petalW, petalH), cornerRadius = CornerRadius(petalW / 2f))
            }
        }
        drawPath(hexPath(c, s * 0.145f), mq.surface)
        drawPath(hexPath(c, s * 0.105f), mq.strike)
    }
}

/** 首页卡片：雏菊 + 一句话 + 亮瓣清单。 */
@Composable
fun QuietDaisyCard(petals: List<PetalState>, onPetal: (PetalState) -> Unit, modifier: Modifier = Modifier) {
    val mq = LocalMq.current
    val lit = petals.filter { it.lit }
    MqCard(modifier, tone = if (mq.dark) mq.surfaceAlt else mq.accentSoft, padding = 16.dp) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            PetalDaisy(petals, 96.dp) { onPetal(it) }
            Spacer(Modifier.width(SpaceLg))
            Column(Modifier.weight(1f)) {
                Text(if (lit.isEmpty()) "今天很安静" else "${lit.size} 瓣要你看", style = MaterialTheme.typography.titleLarge, color = mq.text)
                Spacer(Modifier.height(SpaceXs))
                Text(
                    if (lit.isEmpty()) "花心亮着就够了。想记点什么，或者去会话里说一句。" else lit.joinToString(" · ") { "${it.label} ${it.count}" },
                    style = MaterialTheme.typography.bodySmall, color = mq.textSoft
                )
            }
        }
        if (lit.isNotEmpty()) {
            Spacer(Modifier.height(SpaceMd))
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(SpaceXsPlus)) {
                lit.take(3).forEach { p ->
                    val color = if (p.key == "check") Strike else mq.accent
                    Text(
                        "${p.label} ${p.count} ›", style = MaterialTheme.typography.labelSmall, color = color,
                        modifier = Modifier.clip(RoundedCornerShape(50)).background(color.copy(alpha = if (mq.dark) 0.16f else 0.12f))
                            .clickableNoRipple { onPetal(p) }.padding(horizontal = SpaceSmPlus, vertical = SpaceXsPlus)
                    )
                }
            }
            if (lit.size > 3) {
                Spacer(Modifier.height(SpaceXsPlus))
                Text("还有 " + lit.drop(3).joinToString("、") { it.label }, style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
            }
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
fun Modifier.dayPhaseBg(mq: Mq, nowMs: Long = System.currentTimeMillis()): Modifier {
    if (mq.dark) return this.background(mq.ground)
    val tint = when (dayPhase(nowMs)) {
        DayPhase.DAWN -> DayPhaseDawn
        DayPhase.NOON -> DayPhaseNoon
        DayPhase.DUSK -> DayPhaseDusk
        DayPhase.NIGHT -> mq.ground
    }
    return this.background(Brush.verticalGradient(0f to tint, 0.6f to mq.ground))
}

// 「晨昏纸面」——对话页的底色跟本地时段走：清晨偏冷蓝，午后暖纸，傍晚暖桃，
// 夜里回到纯纸。只在亮色主题叠一层，暗色永远是 Ink，
// 这样 Ink 70% 的配比不被破坏，页面却会随一天慢慢变。
// ─────────────────────────────────────────────────────────────────────────────

@Composable
fun DaySeparator(label: String) {
    val mq = LocalMq.current
    Row(Modifier.fillMaxWidth().padding(vertical = SpaceSmPlus), verticalAlignment = Alignment.CenterVertically) {
        Box(Modifier.weight(1f).height(1.dp).background(mq.line))
        Text(label, Modifier.padding(horizontal = SpaceMd), style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
        Box(Modifier.weight(1f).height(1.dp).background(mq.line))
    }
}

/** 三点错相位呼吸的相位；系统动画关闭时不启动无限动画，直接停在起始帧（终态）。 */
@Composable
private fun typingPhase(): Float {
    if (rememberReduceMotion()) return 0f
    val transition = rememberInfiniteTransition(label = "typing")
    val phase by transition.animateFloat(0f, 1f, infiniteRepeatable(tween(MotionTypingDots, easing = LinearEasing)), label = "p")
    return phase
}

/** 打字态：三点错相位呼吸（约 1.2s 一轮），代替静态的「…」。 */
@Composable
fun TypingDots(modifier: Modifier = Modifier) {
    val mq = LocalMq.current
    val phase = typingPhase()
    Row(modifier, horizontalArrangement = Arrangement.spacedBy(SpaceXsPlus), verticalAlignment = Alignment.CenterVertically) {
        repeat(3) { i ->
            val f = (phase - i * 0.2f + 1f) % 1f
            val s = 0.5f - 0.5f * cos(f * 2f * Math.PI.toFloat())
            Box(Modifier.size(7.dp + 4.dp * s).clip(CircleShape).background(mq.accent.copy(alpha = 0.35f + 0.6f * s)))
        }
    }
}
