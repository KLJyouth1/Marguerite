package app.marguerite.phone.ui

import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.ColorScheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Shapes
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.remember
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.view.WindowCompat

// Brand palette (brand/spec/palette.json): Ink 70% · Paper 16% · Petal 16% · Blue 10% · Blue bright 10% · Strike <= 4%.
val Ink = Color(0xFF0B0E14)
val Paper = Color(0xFFF7F7F8)
val Petal = Color(0xFFE9F0FF)
val BrandBlue = Color(0xFF1A56DB)
val BlueBright = Color(0xFF60A5FA)
val Strike = Color(0xFFF56600)
val Green = Color(0xFF34D399)
// 琥珀按主题分叉（2026-12-15）：浅色 surface 上原值只有 1.67:1 —— 「不可得」的原因几乎看不见。
// 深色沿用品牌琥珀（on surface 10.74:1）；浅色换成同色相的深琥珀 8A5A00（on surface 5.93:1、
// on surfaceAlt 4.94:1）。两套都按 WCAG 文本 4.5:1 达标，语义不变（仍是「需要注意 / 不可得」）。
val AmberDark = Color(0xFFFBBF24)
val AmberLight = Color(0xFF8A5A00)
val Red = Color(0xFFF87171)

val InkSurface = Color(0xFF121722)
val InkSurfaceAlt = Color(0xFF1A2130)
// 描边 / 环底轨：非文本 3:1 —— 原值在深色 surface 上只有 1.37:1、浅色只有 1.30:1。
val InkLine = Color(0xFF626F8E)
val InkText = Color(0xFFE9F0FF)
val InkTextSoft = Color(0xFFA9B3C8)
// 最弱一档正文：文本 4.5:1 —— 原值在深色 surface / surfaceAlt 上只有 3.94:1 / 3.54:1。
val InkTextFaint = Color(0xFF808CA6)
val PaperCard = Color(0xFFFFFFFF)
val PaperAlt = Color(0xFFE4EBF6)
val PaperLine = Color(0xFF788296)
val PaperText = Color(0xFF141A26)
val PaperTextSoft = Color(0xFF55607A)
// 原值在浅色 surface / surfaceAlt 上只有 3.04:1 / 2.54:1。
val PaperTextFaint = Color(0xFF5C667D)

// Material ColorScheme 补齐：原先内联在 darkMq / lightMq / colorScheme 里的裸值。
val BlueDeep = Color(0xFF1E3A8A)
val BlueWash = Color(0xFFE3ECFF)
val BlueSoft = Color(0xFF8FB4FF)
val BlueMuted = Color(0xFF4F6FB8)
val BlueInk = Color(0xFF0F2A66)
val RedDeep = Color(0xFF3B1416)
val RedInk = Color(0xFFB42318)

// app-ui §2 macaron 装饰令牌：只做大面积背景 / 光池 / 环，不做正文色。
// 2026-12-13：薰衣草（AppLavender）与虹彩粉（AppIrisPink）按「顶级大众审美」退役——
// 屏底与头像环改用 薄荷 / 天蓝 / 晨雾 / 暖砂 的低饱和组合，不再有紫粉渐变。
val AppSky = Color(0xFFAECDE8)
val AppSand = Color(0xFFE6D3B3)
val AppCream = Color(0xFFF5F1EA)
val AppMist = Color(0xFFDCE9F5)
val AppIrisMint = Color(0xFFBFE3D2)

// app-visual-refresh §2 云海令牌：晨光三段 + 夜景三段 + 浅色卡片投影。
// 夜景地平线由紫灰 #57485A 改为暖棕 #5C4B3A：与浅色晨光金同源，去掉紫色调。
val CsSkyTop = Color(0xFFA9C6E8)
val CsSkyMid = Color(0xFFE9F0FF)
val CsHorizon = Color(0xFFF7E3B0)
val CsGold = Color(0xFFE8B96A)
val CsPetalPink = Color(0xFFEFA8BC)
val CsDaisyHeart = Color(0xFFF2B705)
val CardShadow = Color(0xFF8FA9CC)
val CsNightTop = Color(0xFF1C2740)
val CsNightMid = Color(0xFF25324D)
val CsNightHorizon = Color(0xFF5C4B3A)

// Mallow 形象色板（与 webui DollCompanion 的 --doll-* 一致；只在本绘制层用，不进正文色）。
val BodyColor = Color(0xFFFBEED9)
val BlushColor = Color(0xFFF4A7B8)
val AccentColor = Color(0xFFE58AA0)
val AccentSoftColor = Color(0xFFFDE3EA)
val InkColor = Color(0xFF3D2C2E)
val WhiteColor = Color(0xFFFFFFFF)
val NotebookColor = Color(0xFFDCE9F5)
val NotebookEdgeColor = Color(0xFFB9A46B)
val MallowCrownHeart = Color(0xFFF2C94C)
val MallowRibbonGold = Color(0xFFD9A441)
val MallowRibbonGoldDeep = Color(0xFFB9822E)

// 水獭 Mallow 2.0 的分层骨骼色板：毛色三段（受光/固有/背光）+ 腹/吻/鼻/眼/爪垫/尾 + 柔影。
// 全部是低饱和暖棕，刻意避开品牌 strike 的橙色色带 —— 橙色只留给花心（LOGO.md 规则 2）。
val OtterFur = Color(0xFFB07A52)
val OtterFurLight = Color(0xFFE7C9A6)
val OtterFurDark = Color(0xFF7A5038)
val OtterBelly = Color(0xFFF8EAD6)
val OtterMuzzle = Color(0xFFFBF1E4)
val OtterNose = Color(0xFF4A2F28)
val OtterEye = Color(0xFF2B1D1A)
val OtterPaw = Color(0xFF8A5E42)
val OtterTail = Color(0xFF8C5C3E)
val OtterTongue = Color(0xFFF08A8A)
val OtterShadow = Color(0xFF3A2A22)

// 启动仪式：夜空渐变、花瓣白与花心高光。
val NightSkyTop = Color(0xFF0A1020)
val NightSkyMid = Color(0xFF1B2A4A)
val DawnGold = Color(0xFFF7E3B0)
val RitualDawnText = Color(0xFFF3F7FF)
val PetalWhite = Color(0xFFFBFDFF)
val RitualHeartGlow = Color(0xFFF6D77A)

// 晨昏纸面：对话页底色随本地时段走（只在亮色主题叠一层）。
val DayPhaseDawn = Color(0xFFCFE2F7)
val DayPhaseNoon = Color(0xFFEFEADF)
val DayPhaseDusk = Color(0xFFFFD9BC)

// 会话页 Artifact 卡：来源横幅下的统计块。
val GreenDeep = Color(0xFF0E9F6E)
val ArtifactTileBg = Color(0xFF16181D)
val ArtifactTileLabel = Color(0xFF9AA0A6)

// 固定极值色（与主题无关，必须逐像素保持）：纯白 / 纯黑 / 全透明。
// 命名色常量只许出现在本令牌区（check-mobile-tokens.py 判据 3），界面代码一律引用这里的名字，
// 不再直接写 `Color.White` / `Color.Black` / `Color.Transparent` —— 那样会绕过主题令牌，
// 深色模式下不跟随（例如头像环白缝在暗色主题里仍是纯白）。
val PureWhite = Color.White
val PureBlack = Color.Black
val Clear = Color.Transparent

// 圆角档位：Shapes(...) 的五档 + 屏幕里实际用到的补充档。调用点一律引用这里的具名令牌。
val CornerHairline = 3.dp
val CornerChip = 8.dp
val CornerExtraSmall = 10.dp
val CornerTile = 12.dp
val CornerBadge = 13.dp
val CornerSmall = 14.dp
val CornerControl = 16.dp
val CornerBubble = 18.dp
val CornerMedium = 20.dp
val CornerCard = 22.dp
val CornerSheet = 24.dp
val CornerLarge = 26.dp
val CornerDock = 34.dp
val CornerExtraLarge = 36.dp
val CornerPill = 999.dp

// 间距档位（4dp 栅格）：与 webui foundation.css 的 --sp-1..--sp-6 同一阶梯，
// 让屏幕里的 padding / gap / Spacer 不再散落 2/6/10/14 这类半档。
val SpaceHairline = 2.dp
val SpaceXs = 4.dp
val SpaceXsPlus = 6.dp
val SpaceSm = 8.dp
val SpaceSmPlus = 10.dp
val SpaceMd = 12.dp
val SpaceLg = 16.dp
val SpaceXl = 24.dp
val SpaceXxl = 32.dp

// 动效时长档位（毫秒）：全 APP 唯一真源。命名与 Space* / Corner* 同一纪律 ——
// 先在 Theme.kt 起名，调用点引用名字。界面里的 tween / spring / snap / keyframes
// 一律不得再写裸数值（check-mobile-tokens.py 判据 5：令牌区之外出现裸数值时长即判红）。
// 2026-12-14 迁移：33 处调用点 / 23 个档位，逐处数值与迁移前完全一致，只换来源、不改时长。
val MotionExitFast = 120
val MotionTabExit = 140
val MotionFast = 160
val MotionFadeIn = 200
val MotionQuick = 220
val MotionBase = 240
val MotionDock = 260
val MotionSlide = 280
val MotionEnter = 300
val MotionEnterSlide = 360
val MotionReveal = 420
val MotionSplashFade = 450
val MotionHop = 700
val MotionBreatheBusy = 1100
val MotionTypingDots = 1200
val MotionFx = 1800
val MotionBreatheIdle = 2400
val MotionPulse = 2600
val MotionSway = 3200
val MotionGazeB = 3700
val MotionBlink = 4200
val MotionDrift = 5200
val MotionEar = 5800

data class Mq(
    val ground: Color, val surface: Color, val surfaceAlt: Color, val line: Color,
    val text: Color, val textSoft: Color, val textFaint: Color,
    val accent: Color, val onAccent: Color, val accentSoft: Color, val petal: Color, val strike: Color, val blue: Color, val dark: Boolean
)
val darkMq = Mq(Ink, InkSurface, InkSurfaceAlt, InkLine, InkText, InkTextSoft, InkTextFaint, BlueBright, Ink, BlueDeep, Petal, Strike, BlueBright, true)
val lightMq = Mq(Paper, PaperCard, PaperAlt, PaperLine, PaperText, PaperTextSoft, PaperTextFaint, BrandBlue, Color.White, BlueWash, BrandBlue, Strike, BrandBlue, false)
val LocalMq = staticCompositionLocalOf { darkMq }

// ── 琥珀按主题分叉的读入口 ────────────────────────────────────────────────────
//
// [Amber] 仍是全 APP 的唯一读名字（45 处调用点 / 18 个文件），但它现在按主题取值：
// 深色给 [AmberDark]，浅色给 [AmberLight]。为什么不走 LocalMq：调用点里有 5 处位于
// **非 @Composable 的纯函数**（trustColor / cloudToneColor / toneColor / capTint /
// stateColor），做成 @Composable 属性会让它们直接编译不过；而那些文件本轮不在可改范围内。
// [MargueriteTheme] 每次组合开头写入当前主题的琥珀，取值点在组合内读取，
// 所以同一次组合里读到的一定是本主题的值（缺省 = 深色，与 LocalMq 的缺省一致）。
@Volatile
private var themeAmber: Color = AmberDark
val Amber: Color get() = themeAmber

// ── 系统动画开关（reduced motion）——全 APP 唯一真源 ──────────────────────────
//
// 口径与首开仪式一致：系统「动画时长」被关到 0（Settings.Global.ANIMATOR_DURATION_SCALE == 0f）
// 即视为关闭。各无限动画站点一律经 [rememberReduceMotion] 取值，不得各自去读系统设置。
// null = 以系统设置为准；非 null = 显式指定（测试用它搭「动画开 / 关」两种夹具）。
val LocalReduceMotion = staticCompositionLocalOf<Boolean?> { null }

private val reduceMotionProbes = java.util.Collections.synchronizedMap(
    java.util.WeakHashMap<android.content.ContentResolver, Boolean>(),
)

/**
 * 每个 ContentResolver 只探测一次系统设置（进程内通常只有一次真实读取）；
 * 探测失败按「动画开启」处理，绝不因读不到设置而误把界面冻成静态。
 * 用户中途改系统开关需重启 APP 才生效 —— 与旧的「每个组合点 remember 一次」口径一致。
 */
private fun probeSystemReduceMotion(context: android.content.Context): Boolean {
    val resolver = context.contentResolver
    synchronized(reduceMotionProbes) { reduceMotionProbes[resolver] }?.let { return it }
    val probed = runCatching {
        android.provider.Settings.Global.getFloat(
            resolver, android.provider.Settings.Global.ANIMATOR_DURATION_SCALE, 1f,
        ) == 0f
    }.getOrDefault(false)
    synchronized(reduceMotionProbes) { reduceMotionProbes[resolver] = probed }
    return probed
}

/** 系统「动画时长」是否被关到 0（只看系统设置，不含应用内开关）。 */
@Composable
fun rememberSystemReduceMotion(): Boolean {
    val context = LocalContext.current
    return remember(context) { probeSystemReduceMotion(context) }
}

/**
 * 动画站点据此决定是否启动无限动画（关闭时直接落终态）。
 *
 * 唯一判定在 [resolveReduceMotion]：系统要求减少 ∨ 应用内开关打开。
 * 应用内开关只能再减少，不能把系统已关掉的动效改回开启。
 * [LocalReduceMotion] 非 null 时仍然显式指定（测试夹具用它搭「动画开 / 关」两种状态）。
 */
@Composable
fun rememberReduceMotion(): Boolean {
    val explicit = LocalReduceMotion.current
    val system = rememberSystemReduceMotion()
    val app = rememberAppearance().reduceMotion
    return explicit ?: resolveReduceMotion(system, app)
}

object MqType {
 private val base = Typography()
 val typography = Typography(
    displayLarge = base.displayLarge.copy(fontWeight = FontWeight.Bold, letterSpacing = (-0.5).sp),
    displayMedium = base.displayMedium.copy(fontWeight = FontWeight.Bold, letterSpacing = (-0.5).sp),
    headlineLarge = base.headlineLarge.copy(fontWeight = FontWeight.Bold, letterSpacing = (-0.3).sp),
    headlineMedium = base.headlineMedium.copy(fontWeight = FontWeight.Bold, letterSpacing = (-0.2).sp),
    headlineSmall = base.headlineSmall.copy(fontWeight = FontWeight.SemiBold),
    titleLarge = base.titleLarge.copy(fontWeight = FontWeight.SemiBold),
    titleMedium = base.titleMedium.copy(fontWeight = FontWeight.SemiBold),
    titleSmall = base.titleSmall.copy(fontWeight = FontWeight.Medium),
    labelLarge = base.labelLarge.copy(fontWeight = FontWeight.Medium, letterSpacing = 0.2.sp),
    labelMedium = base.labelMedium.copy(fontWeight = FontWeight.Medium, letterSpacing = 0.3.sp),
    labelSmall = base.labelSmall.copy(fontWeight = FontWeight.Medium, letterSpacing = 0.6.sp),
    bodySmall = base.bodySmall.copy(lineHeight = 18.sp),
    bodyMedium = base.bodyMedium.copy(lineHeight = 22.sp)
 )
}

/** 品牌配色（深）：默认配色，也是动态取色开启时品牌锚点的来源。 */
val brandDarkScheme: ColorScheme = darkColorScheme(
    primary = darkMq.accent, onPrimary = darkMq.onAccent, primaryContainer = BlueDeep, onPrimaryContainer = Petal,
    secondary = BlueSoft, onSecondary = Ink, secondaryContainer = InkSurfaceAlt, onSecondaryContainer = InkText,
    tertiary = Strike, onTertiary = Color.White,
    background = darkMq.ground, onBackground = darkMq.text, surface = darkMq.surface, onSurface = darkMq.text,
    surfaceVariant = darkMq.surfaceAlt, onSurfaceVariant = darkMq.textSoft, outline = darkMq.line, outlineVariant = InkLine,
    error = Red, onError = Ink, errorContainer = RedDeep
)

/** 品牌配色（浅）：默认配色，也是动态取色开启时品牌锚点的来源。 */
val brandLightScheme: ColorScheme = lightColorScheme(
    primary = lightMq.accent, onPrimary = lightMq.onAccent, primaryContainer = BlueWash, onPrimaryContainer = BlueInk,
    secondary = BlueMuted, onSecondary = Color.White, secondaryContainer = PaperAlt, onSecondaryContainer = PaperText,
    tertiary = Strike, onTertiary = Color.White,
    background = lightMq.ground, onBackground = lightMq.text, surface = lightMq.surface, onSurface = lightMq.text,
    surfaceVariant = lightMq.surfaceAlt, onSurfaceVariant = lightMq.textSoft, outline = lightMq.line, outlineVariant = PaperLine,
    error = RedInk
)

/**
 * [theme]：应用内主题模式（`"dark"` / `"light"` / 其余跟随系统）。
 * [dynamicColor]：null = 读应用内「跟随壁纸配色」开关；非 null = 显式指定（测试夹具用）。
 * 动态取色只改写非品牌角色，品牌主色与强调色始终来自 [brandDarkScheme] / [brandLightScheme]。
 */
@Composable
fun MargueriteTheme(theme: String, dynamicColor: Boolean? = null, content: @Composable () -> Unit) {
    val context = LocalContext.current
    val appearance = rememberAppearance()
    val dark = resolveDark(theme, isSystemInDarkTheme())
    val mq = if (dark) darkMq else lightMq
    // 琥珀按主题分叉：浅色用深琥珀（on surface 4.5:1），深色沿用品牌琥珀。
    themeAmber = if (dark) AmberDark else AmberLight
    val brand = if (dark) brandDarkScheme else brandLightScheme
    val scheme: ColorScheme = if (dynamicColor ?: appearance.dynamicColor) {
        dynamicSchemeOrNull(context, dark)?.withBrandAnchors(brand) ?: brand
    } else brand
    val view = LocalView.current
    if (!view.isInEditMode) {
        SideEffect {
            val window = (view.context as? android.app.Activity)?.window ?: return@SideEffect
            val controller = WindowCompat.getInsetsController(window, view)
            controller.isAppearanceLightStatusBars = !dark
            controller.isAppearanceLightNavigationBars = !dark
        }
    }
    CompositionLocalProvider(LocalMq provides mq) {
        MaterialTheme(
            colorScheme = scheme,
            typography = MqType.typography,
            shapes = Shapes(extraSmall = RoundedCornerShape(CornerExtraSmall), small = RoundedCornerShape(CornerSmall), medium = RoundedCornerShape(CornerMedium), large = RoundedCornerShape(CornerLarge), extraLarge = RoundedCornerShape(CornerExtraLarge)),
            content = content
        )
    }
}

val Typography.mqLabel: TextStyle get() = labelSmall
