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

/** app-ui §2 `--app-gradient`：168deg 四 stop（纵向近似），装饰面专用。 */
val AppScreenGradient = Brush.verticalGradient(listOf(AppSky, AppMist, AppLavender, AppCream))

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

/**
 * 按工作台模式取 hero 渐变（1.4.0 · 交付 A）。
 *
 * HOME 直接返回上面两个云海柔化渐变（逐字节同色，首页外观不变）；
 * 片场 / 工程台 / 书斋 用 [ModeSpec.heroBrush] —— 构图完全相同
 * （0 / 0.46 / 0.72 / 渐隐透明），换的只是颜色，所以切模式时不会出现「另一种版式」。
 *
 * 需要逐帧过渡的调用点（Home 的 hero）不要用这个函数，改成对 [ModeSpec.heroColors]
 * 的三个 stop 各自 `animateColorAsState` 再拼 Brush——Brush 本身不是可插值的动画类型。
 */
fun cloudseaHero(dark: Boolean, mode: WorkMode): Brush =
    if (mode == WorkMode.HOME) cloudseaHero(dark) else specOf(mode).heroBrush(dark)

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
