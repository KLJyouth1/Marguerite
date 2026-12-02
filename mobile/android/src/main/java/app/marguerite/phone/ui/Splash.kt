package app.marguerite.phone.ui

import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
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
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.delay

// ─────────────────────────────────────────────────────────────────────────────
// CloudseaSplash — APP 启动页（docs/design/app-visual-refresh-2026-11-30.md §9）。
//
// 对齐 B 路 Splash 组件契约：64dp 雏菊缓旋 + 品牌名 + 底部金色微光条；
// 只按时间淡出（1.2s 后开始 450ms 淡出、1.65s 卸载）；不读引擎状态、
// 不写连接文案。云海渐变背景与 AppChrome.kt 同一令牌真源。
// ─────────────────────────────────────────────────────────────────────────────

/** 微光条扫过的单程时长；与桌面端 .cs-shimmer 同节奏（2.2s 循环）。 */
private const val SHIMMER_LOOP_MS = 2200

@Composable
fun CloudseaSplash(modifier: Modifier = Modifier) {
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
        animationSpec = tween(450),
        label = "splash-fade",
    )
    if (!mounted) return
    val shimmer = rememberInfiniteTransition(label = "shimmer")
    val glow by shimmer.animateFloat(
        0.25f, 0.95f,
        infiniteRepeatable(tween(SHIMMER_LOOP_MS, easing = LinearEasing), RepeatMode.Reverse),
        label = "glow",
    )
    Box(
        modifier
            .fillMaxSize()
            .alpha(alpha)
            .background(CloudseaGradient),
        contentAlignment = Alignment.Center,
    ) {
        Column(horizontalAlignment = Alignment.CenterHorizontally) {
            // 64dp 雏菊：缓旋呼吸（DaisyMark 自带 2.8s 呼吸，够「缓」）
            DaisyMark(64.dp)
            Spacer(Modifier.height(14.dp))
            Text(
                "Marguerite",
                style = MaterialTheme.typography.headlineMedium,
                color = CsGold,
            )
            Spacer(Modifier.height(26.dp))
            // 金色微光条：亮段呼吸（纯装饰，节奏与桌面端 .cs-shimmer 同源）
            Box(
                Modifier
                    .width(160.dp)
                    .height(3.dp)
                    .background(Color.White.copy(alpha = glow), RoundedCornerShape(50)),
            )
            Spacer(Modifier.height(10.dp))
            Text(
                "六个智能体，一朵雏菊",
                style = MaterialTheme.typography.labelMedium,
                color = CsSkyMid,
                textAlign = TextAlign.Center,
            )
        }
    }
}
