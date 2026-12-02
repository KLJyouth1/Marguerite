package app.marguerite.phone.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp

// ─────────────────────────────────────────────────────────────────────────────
// AppChrome.kt — app-ui / app-visual-refresh 设计稿的 Compose 装饰令牌与组件。
//
// 单一事实源：
//   docs/design/app-ui/DESIGN.md §2（macaron --app-* 令牌）
//   docs/design/app-visual-refresh-2026-11-30.md §2（云海 --cs-* 色板）
// 设计稿明确：这些色只做「大面积背景 / 光池 / 环」，不做正文色；
// 品牌 Ink / Paper / Petal / Blue / Strike 的面积纪律（Strike ≤4%）保持不变。
// 当前落点：HomeScreen 顶部云海 hero、启动页、Profile/About 虹彩头像环。
// ─────────────────────────────────────────────────────────────────────────────

// app-ui §2 令牌（与 webui/src/themes/macaron/tokens.css 逐值一致）
val AppSky = Color(0xFFAECDE8)
val AppLavender = Color(0xFFC9B9E6)
val AppSand = Color(0xFFE6D3B3)
val AppCream = Color(0xFFF5F1EA)
val AppMist = Color(0xFFDCE9F5)
val AppIrisMint = Color(0xFFBFE3D2)
val AppIrisPink = Color(0xFFECC9D8)

// app-visual-refresh §2 云海令牌（与 cloudsea-tokens.css 逐值一致）
val CsSkyTop = Color(0xFFA9C6E8)
val CsSkyMid = Color(0xFFE9F0FF)
val CsHorizon = Color(0xFFF7E3B0)
val CsGold = Color(0xFFE8B96A)
val CsLavender = Color(0xFFCBB8E6)
val CsPetalPink = Color(0xFFEFA8BC)
val CsDaisyHeart = Color(0xFFF2B705)

/** app-ui §2 `--app-gradient`：168deg 四 stop（纵向近似），装饰面专用。 */
val AppScreenGradient = Brush.verticalGradient(listOf(AppSky, AppMist, AppLavender, AppCream))

/** 云海 §2 晨光渐变：天空 → 地平线金，HomeScreen 顶部 hero 装饰带。 */
val CloudseaGradient = Brush.verticalGradient(listOf(CsSkyTop, CsSkyMid, CsHorizon))

/** app-ui §2 `--app-avatar-ring`：conic 六 stop 低饱和珍珠环（起点差异视觉等价）。 */
val AppAvatarRingBrush = Brush.sweepGradient(
    0.00f to AppIrisMint,
    0.17f to AppLavender,
    0.33f to AppSky,
    0.50f to AppSand,
    0.67f to AppIrisPink,
    0.84f to AppIrisMint,
    1.00f to AppLavender,
)

/**
 * app-ui §1.7 圆形虹彩头像：环宽 3dp + 白缝 2dp + 正圆内容。
 * 虹彩只在环上（验收 #7）；`size` 为含环总径（设计稿 --app-avatar-size: 72px）。
 */
@Composable
fun AppAvatarRing(
    size: Dp,
    modifier: Modifier = Modifier,
    content: @Composable () -> Unit,
) {
    Box(
        modifier
            .size(size)
            .clip(CircleShape)
            .background(AppAvatarRingBrush),
        contentAlignment = Alignment.Center,
    ) {
        // 白缝：环与内容之间的 2dp 隔断（--app-avatar-gap）
        Box(
            Modifier
                .size(size - 6.dp)
                .clip(CircleShape)
                .background(Color.White),
        ) {
            Box(
                Modifier
                    .padding(2.dp)
                    .size(size - 10.dp)
                    .clip(CircleShape),
                contentAlignment = Alignment.Center,
            ) { content() }
        }
    }
}
