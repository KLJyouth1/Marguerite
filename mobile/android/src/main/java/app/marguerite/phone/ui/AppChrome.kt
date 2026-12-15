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

// 色值本身已全部收进 Theme.kt 的令牌定义区（app-ui §2 macaron 与云海 §2 两组），
// 本文件只保留「怎么用它们」的渐变与组件，不再就地声明颜色。

/** app-ui §2 `--app-gradient`：168deg 三 stop（纵向近似），装饰面专用。
 *  2026-12-13 起去掉薰衣草中段：天蓝 → 晨雾 → 暖米杏，不再有紫粉过渡。 */
val AppScreenGradient = Brush.verticalGradient(listOf(AppSky, AppMist, AppCream))

/** 云海 §2 晨光渐变：天空 → 地平线金，HomeScreen 顶部 hero 装饰带。 */
val CloudseaGradient = Brush.verticalGradient(listOf(CsSkyTop, CsSkyMid, CsHorizon))

/**
 * 云海柔化版（2026-12-02 参照 muse 手机端截图校准）：地平线金在尾部渐隐到底色，
 * 消除顶部装饰带的硬边。仅用于页面顶部 hero；启动页整屏仍用 [CloudseaGradient]。
 */
val CloudseaGradientSoft = Brush.verticalGradient(
    0.00f to CsSkyTop,
    0.46f to CsSkyMid,
    0.72f to CsHorizon,
    1.00f to CsHorizon.copy(alpha = 0f),
)

// 浅色卡片投影色 [CardShadow] 与云海夜景三段 [CsNightTop] / [CsNightMid] / [CsNightHorizon]
// 同样定义在 Theme.kt 的令牌定义区（深色不能沿用晨光色：装饰层延伸到状态栏之下后，
// 状态栏白色图标与白色正文必须仍落在深色底上）。

/** 深色模式的云海柔化渐变：夜蓝 → 暮色，尾部渐隐到底色。 */
val CloudseaGradientSoftNight = Brush.verticalGradient(
    0.00f to CsNightTop,
    0.46f to CsNightMid,
    0.72f to CsNightHorizon,
    1.00f to CsNightHorizon.copy(alpha = 0f),
)

/** 页面顶部 hero 用的云海渐变：浅色晨光、深色夜景。 */
fun cloudseaHero(dark: Boolean): Brush = if (dark) CloudseaGradientSoftNight else CloudseaGradientSoft

/** app-ui §2 `--app-avatar-ring`：conic 四色闭合珍珠环（首尾同色，360° 处无接缝）。
 *  2026-12-13 起去掉薰衣草与虹彩粉：薄荷 → 天蓝 → 晨雾 → 暖砂 → 回薄荷。 */
val AppAvatarRingBrush = Brush.sweepGradient(
    0.00f to AppIrisMint,
    0.25f to AppSky,
    0.50f to AppMist,
    0.75f to AppSand,
    1.00f to AppIrisMint,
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
                .background(PureWhite),
        ) {
            Box(
                Modifier
                    .padding(SpaceHairline)
                    .size(size - 10.dp)
                    .clip(CircleShape),
                contentAlignment = Alignment.Center,
            ) { content() }
        }
    }
}
