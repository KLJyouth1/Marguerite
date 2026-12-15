package app.marguerite.phone.ui

import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.rotate
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import app.marguerite.phone.Status
import app.marguerite.phone.Trust
import kotlin.math.cos
import kotlin.math.min
import kotlin.math.sin

/** Brand mark: six petals + rounded hexagon core (LOGO.md). Flat colours only, breathing motion optional. */
@Composable
fun DaisyMark(markSize: Dp, modifier: Modifier = Modifier, breathe: Boolean = true, petals: Color? = null, core: Color? = null) {
    val mq = LocalMq.current
    val petalColor = petals ?: mq.petal
    val coreColor = core ?: mq.strike
    val transition = rememberInfiniteTransition(label = "daisy")
    val phase by transition.animateFloat(0f, 1f, infiniteRepeatable(tween(2800, easing = FastOutSlowInEasing), RepeatMode.Reverse), label = "phase")
    Canvas(modifier.size(markSize).semantics { contentDescription = "Marguerite" }) {
        val s = min(this.size.width, this.size.height)
        val c = Offset(s / 2f, s / 2f)
        val reach = if (breathe) 1f + 0.05f * phase else 1f
        val petalW = s * 0.205f
        val petalH = s * 0.40f
        repeat(6) { i ->
            rotate(60f * i, pivot = c) {
                val left = c.x - petalW / 2f
                val top = c.y - s * 0.47f * reach
                drawRoundRect(petalColor, topLeft = Offset(left, top), size = Size(petalW, petalH), cornerRadius = CornerRadius(petalW / 2f))
            }
        }
        fun hex(r: Float): Path {
            val p = Path()
            repeat(6) { i ->
                val a = Math.toRadians((60.0 * i - 90.0))
                val x = c.x + r * cos(a).toFloat(); val y = c.y + r * sin(a).toFloat()
                if (i == 0) p.moveTo(x, y) else p.lineTo(x, y)
            }
            p.close(); return p
        }
        drawPath(hex(s * 0.145f), mq.surface)
        drawPath(hex(s * 0.105f), coreColor)
    }
}

fun DrawScope.hexPath(c: Offset, r: Float): Path {
    val p = Path()
    repeat(6) { i ->
        val a = Math.toRadians((60.0 * i - 90.0))
        val x = c.x + r * cos(a).toFloat(); val y = c.y + r * sin(a).toFloat()
        if (i == 0) p.moveTo(x, y) else p.lineTo(x, y)
    }
    p.close(); return p
}

fun statusColor(status: String): Color = when (status) {
    Status.DOING -> BlueBright
    Status.BLOCKED -> Red
    Status.DONE -> Green
    else -> PaperTextFaint
}
fun trustColor(trust: String): Color = when (trust) {
    Trust.HIGH -> Green
    Trust.MID -> BlueBright
    Trust.LOW -> Amber
    else -> Strike
}

@Composable
fun SectionLabel(text: String, modifier: Modifier = Modifier, trailing: @Composable RowScope.() -> Unit = {}) {
    val mq = LocalMq.current
    Row(modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
        Text(text, style = MaterialTheme.typography.labelSmall, color = mq.textFaint, modifier = Modifier.weight(1f))
        trailing()
    }
}

/**
 * 「浮起白面」的统一处理（2026-12-02 参照 muse 手机端截图）：浅色模式靠雾蓝投影分层、不描边；
 * 深色模式保留 1dp 描边、不加投影。须放在 clip / background 之前，投影才会按形状绘制。
 */
@Composable
fun Modifier.lifted(shape: Shape, elevation: Dp = 10.dp): Modifier {
    val mq = LocalMq.current
    return if (mq.dark) border(1.dp, mq.line, shape)
    else shadow(elevation, shape, clip = false, ambientColor = CardShadow, spotColor = CardShadow)
}

@Composable
fun MqCard(
    modifier: Modifier = Modifier,
    tone: Color? = null,
    onClick: (() -> Unit)? = null,
    padding: Dp = 18.dp,
    content: @Composable ColumnScope.() -> Unit
) {
    val mq = LocalMq.current
    val shape = RoundedCornerShape(CornerSheet)
    // 浅色：白卡浮在雾蓝底色上，靠柔和投影分层（不着色块的无投影）；深色：保留描边。
    val lift = if (!mq.dark && tone == null) Modifier.shadow(10.dp, shape, clip = false, ambientColor = CardShadow, spotColor = CardShadow) else Modifier
    val edge = if (mq.dark) Modifier.border(1.dp, mq.line, shape) else Modifier
    val base = modifier.fillMaxWidth().then(lift).clip(shape).background(tone ?: mq.surface).then(edge)
    Column(
        modifier = (if (onClick != null) base.clickable(onClick = onClick) else base).padding(padding),
        content = content
    )
}

@Composable
fun StatusChip(text: String, color: Color, modifier: Modifier = Modifier) {
    val mq = LocalMq.current
    Row(
        modifier.clip(RoundedCornerShape(50)).background(color.copy(alpha = if (mq.dark) 0.16f else 0.12f)).padding(horizontal = 10.dp, vertical = 5.dp),
        verticalAlignment = Alignment.CenterVertically
    ) {
        Box(Modifier.size(6.dp).background(color, CircleShape)); Spacer(Modifier.width(6.dp))
        Text(text, style = MaterialTheme.typography.labelSmall, color = color)
    }
}

@Composable
fun Tag(text: String, modifier: Modifier = Modifier, color: Color? = null) {
    val mq = LocalMq.current
    Text(
        text, style = MaterialTheme.typography.labelSmall, color = color ?: mq.textSoft,
        modifier = modifier.clip(RoundedCornerShape(CornerChip)).background(mq.surfaceAlt).padding(horizontal = 8.dp, vertical = 4.dp)
    )
}

@Composable
fun ProgressRing(percent: Float, size: Dp = 54.dp, stroke: Dp = 5.dp, color: Color = LocalMq.current.accent, modifier: Modifier = Modifier) {
    val mq = LocalMq.current
    val animated by androidx.compose.animation.core.animateFloatAsState(percent.coerceIn(0f, 1f), label = "ring")
    Box(modifier.size(size), contentAlignment = Alignment.Center) {
        Canvas(Modifier.size(size)) {
            val strokePx = stroke.toPx(); val r = (this.size.minDimension - strokePx) / 2f; val c = Offset(this.size.width / 2f, this.size.height / 2f)
            drawCircle(mq.line, r, c, style = androidx.compose.ui.graphics.drawscope.Stroke(strokePx))
            drawArc(color, -90f, 360f * animated, false, topLeft = Offset(c.x - r, c.y - r), size = Size(2 * r, 2 * r), style = androidx.compose.ui.graphics.drawscope.Stroke(strokePx, cap = androidx.compose.ui.graphics.StrokeCap.Round))
        }
    }
}

@Composable
fun PrimaryButton(text: String, onClick: () -> Unit, modifier: Modifier = Modifier, enabled: Boolean = true, icon: ImageVector? = null) {
    val mq = LocalMq.current
    Button(
        onClick = onClick, enabled = enabled, modifier = modifier.fillMaxWidth().height(54.dp), shape = RoundedCornerShape(CornerBubble),
        colors = ButtonDefaults.buttonColors(containerColor = mq.accent, contentColor = mq.onAccent, disabledContainerColor = mq.line, disabledContentColor = mq.textFaint)
    ) {
        if (icon != null) { Icon(icon, null, Modifier.size(20.dp)); Spacer(Modifier.width(8.dp)) }
        Text(text, style = MaterialTheme.typography.titleMedium)
    }
}

@Composable
fun GhostButton(text: String, onClick: () -> Unit, modifier: Modifier = Modifier, icon: ImageVector? = null, color: Color? = null, enabled: Boolean = true) {
    val mq = LocalMq.current
    OutlinedButton(
        onClick = onClick, enabled = enabled, modifier = modifier.height(48.dp), shape = RoundedCornerShape(CornerControl),
        colors = ButtonDefaults.outlinedButtonColors(
            contentColor = color ?: mq.text,
            disabledContentColor = mq.textFaint,
        ),
        border = BorderStroke(1.dp, if (enabled) mq.line else mq.line.copy(alpha = 0.55f)),
    ) {
        if (icon != null) { Icon(icon, null, Modifier.size(18.dp)); Spacer(Modifier.width(6.dp)) }
        Text(text)
    }
}

@Composable
fun MqField(value: String, onValueChange: (String) -> Unit, modifier: Modifier = Modifier, label: String? = null, placeholder: String? = null, singleLine: Boolean = true, minLines: Int = 1, maxLines: Int = if (singleLine) 1 else 8, enabled: Boolean = true) {
    val mq = LocalMq.current
    OutlinedTextField(
        value = value, onValueChange = onValueChange, modifier = modifier.fillMaxWidth(), label = if (label != null) ({ Text(label) }) else null, placeholder = if (placeholder != null) ({ Text(placeholder, color = mq.textFaint) }) else null,
        singleLine = singleLine, minLines = minLines, maxLines = maxLines, enabled = enabled,
        shape = RoundedCornerShape(CornerControl),
        colors = OutlinedTextFieldDefaults.colors(
            focusedContainerColor = mq.surfaceAlt, unfocusedContainerColor = mq.surfaceAlt, disabledContainerColor = mq.surfaceAlt,
            focusedBorderColor = mq.accent, unfocusedBorderColor = mq.line, focusedLabelColor = mq.accent, unfocusedLabelColor = mq.textSoft,
            focusedTextColor = mq.text, unfocusedTextColor = mq.text, cursorColor = mq.accent
        )
    )
}

@Composable
fun RowAction(icon: ImageVector, title: String, subtitle: String? = null, onClick: () -> Unit, tint: Color? = null, destructive: Boolean = false, trailing: @Composable () -> Unit = {}) {
    val mq = LocalMq.current
    Row(
        Modifier.fillMaxWidth().clip(RoundedCornerShape(CornerBubble)).clickable(onClick = onClick).padding(horizontal = 16.dp, vertical = 14.dp),
        verticalAlignment = Alignment.CenterVertically
    ) {
        Box(Modifier.size(40.dp).clip(RoundedCornerShape(CornerTile)).background((tint ?: if (destructive) Red else mq.accent).copy(alpha = if (mq.dark) 0.16f else 0.12f)), contentAlignment = Alignment.Center) {
            Icon(icon, null, Modifier.size(20.dp), tint = tint ?: if (destructive) Red else mq.accent)
        }
        Spacer(Modifier.width(14.dp))
        Column(Modifier.weight(1f)) {
            Text(title, style = MaterialTheme.typography.titleSmall, color = if (destructive) Red else mq.text)
            if (subtitle != null) Text(subtitle, style = MaterialTheme.typography.bodySmall, color = mq.textSoft, maxLines = 2, overflow = TextOverflow.Ellipsis)
        }
        trailing()
    }
}

@Composable
fun EmptyState(icon: ImageVector, title: String, body: String, modifier: Modifier = Modifier, action: (@Composable () -> Unit)? = null) {
    val mq = LocalMq.current
    Column(modifier.fillMaxWidth().padding(horizontal = 24.dp, vertical = 28.dp), horizontalAlignment = Alignment.CenterHorizontally) {
        Box(Modifier.size(64.dp).clip(CircleShape).background(mq.surfaceAlt), contentAlignment = Alignment.Center) { Icon(icon, null, Modifier.size(28.dp), tint = mq.accent) }
        Spacer(Modifier.height(14.dp))
        Text(title, style = MaterialTheme.typography.titleMedium, color = mq.text)
        Spacer(Modifier.height(6.dp))
        Text(body, style = MaterialTheme.typography.bodySmall, color = mq.textSoft, modifier = Modifier.fillMaxWidth(), textAlign = androidx.compose.ui.text.style.TextAlign.Center)
        if (action != null) { Spacer(Modifier.height(16.dp)); action() }
    }
}

@Composable
fun KeyValueRow(key: String, value: String) {
    val mq = LocalMq.current
    Row(Modifier.fillMaxWidth().padding(vertical = 6.dp), horizontalArrangement = Arrangement.SpaceBetween) {
        Text(key, style = MaterialTheme.typography.bodySmall, color = mq.textSoft)
        Text(value, style = MaterialTheme.typography.bodySmall, color = mq.text, textAlign = androidx.compose.ui.text.style.TextAlign.End, modifier = Modifier.weight(1f).padding(start = 16.dp))
    }
}

@Composable
fun LinkText(text: String, onClick: () -> Unit) {
    val mq = LocalMq.current
    TextButton(onClick = onClick) { Text(text, color = mq.accent, style = MaterialTheme.typography.labelLarge) }
}

@Composable
fun DotSpacer() { val mq = LocalMq.current; Text(" · ", color = mq.textFaint) }

fun Modifier.clickableNoRipple(onClick: () -> Unit): Modifier = this.clickable(indication = null, interactionSource = null) { onClick() }
