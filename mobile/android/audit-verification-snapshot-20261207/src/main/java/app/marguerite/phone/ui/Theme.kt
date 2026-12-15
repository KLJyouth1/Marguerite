package app.marguerite.phone.ui

import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.tween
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
import androidx.compose.runtime.getValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.graphics.Color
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
val Amber = Color(0xFFFBBF24)
val Red = Color(0xFFF87171)

val InkSurface = Color(0xFF121722)
val InkSurfaceAlt = Color(0xFF1A2130)
val InkLine = Color(0xFF26304A)
val InkText = Color(0xFFE9F0FF)
val InkTextSoft = Color(0xFFA9B3C8)
val InkTextFaint = Color(0xFF6B7690)
val PaperCard = Color(0xFFFFFFFF)
val PaperAlt = Color(0xFFE4EBF6)
val PaperLine = Color(0xFFDCE2EC)
val PaperText = Color(0xFF141A26)
val PaperTextSoft = Color(0xFF55607A)
val PaperTextFaint = Color(0xFF8A94AB)

// Material ColorScheme 补齐：原先内联在 darkMq / lightMq / colorScheme 里的裸值。
val BlueDeep = Color(0xFF1E3A8A)
val BlueWash = Color(0xFFE3ECFF)
val BlueSoft = Color(0xFF8FB4FF)
val BlueMuted = Color(0xFF4F6FB8)
val BlueInk = Color(0xFF0F2A66)
val RedDeep = Color(0xFF3B1416)
val RedInk = Color(0xFFB42318)

// app-ui §2 macaron 装饰令牌：只做大面积背景 / 光池 / 环，不做正文色。
val AppSky = Color(0xFFAECDE8)
val AppLavender = Color(0xFFC9B9E6)
val AppSand = Color(0xFFE6D3B3)
val AppCream = Color(0xFFF5F1EA)
val AppMist = Color(0xFFDCE9F5)
val AppIrisMint = Color(0xFFBFE3D2)
val AppIrisPink = Color(0xFFECC9D8)

// app-visual-refresh §2 云海令牌：晨光三段 + 夜景三段 + 浅色卡片投影。
val CsSkyTop = Color(0xFFA9C6E8)
val CsSkyMid = Color(0xFFE9F0FF)
val CsHorizon = Color(0xFFF7E3B0)
val CsGold = Color(0xFFE8B96A)
val CsLavender = Color(0xFFCBB8E6)
val CsPetalPink = Color(0xFFEFA8BC)
val CsDaisyHeart = Color(0xFFF2B705)
val CardShadow = Color(0xFF8FA9CC)
val CsNightTop = Color(0xFF1C2740)
val CsNightMid = Color(0xFF25324D)
val CsNightHorizon = Color(0xFF57485A)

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

// 片场（视频）模式：琥珀 + 暖棕，浅色暖米、深色直接进暗场。
val VideoAccent = Color(0xFFB26A12)
val VideoAccentNight = Color(0xFFF0A64A)
val VideoAccentSoft = Color(0xFFFAE7CB)
val VideoAccentSoftNight = Color(0xFF4A3417)
val VideoPetal = Color(0xFFF3CE93)
val VideoPetalNight = Color(0xFFB07E39)
val VideoCanvas = Color(0xFFFAEFE0)
val VideoCanvasNight = Color(0xFF171310)
val VideoHeroTop = Color(0xFFF6E3C4)
val VideoHeroMid = Color(0xFFFBF2E4)
val VideoHeroMidNight = Color(0xFF241C15)
val VideoHeroGlowNight = Color(0xFF8A5A1E)
val VideoPerforation = Color(0xFFEFD9B6)
val VideoPerforationDark = Color(0xFF7A4E12)

// 工程台（编程）模式：薄荷 + 冷灰蓝。
val CodingAccent = Color(0xFF0E8F6B)
val CodingAccentSoft = Color(0xFFD6F1E6)
val CodingAccentSoftNight = Color(0xFF14332B)
val CodingPetal = Color(0xFFA9DCC8)
val CodingPetalNight = Color(0xFF2F7D64)
val CodingBlue = Color(0xFF2A7FA8)
val CodingCanvas = Color(0xFFEAF2F5)
val CodingCanvasNight = Color(0xFF0E1A1C)
val CodingHeroTop = Color(0xFFD9E8EE)
val CodingHeroMid = Color(0xFFEDF4F6)
val CodingHeroGlow = Color(0xFF8FD3BC)
val CodingHeroMidNight = Color(0xFF15272A)
val CodingHeroGlowNight = Color(0xFF1F5B49)

// 书斋（办公）模式：棕褐主强调 + 墨蓝副色，纸米底。
val OfficeAccent = Color(0xFF96562A)
val OfficeAccentNight = Color(0xFFE0B377)
val OfficeAccentSoft = Color(0xFFEFE2CE)
val OfficeAccentSoftNight = Color(0xFF3D3222)
val OfficePetalNight = Color(0xFF9A8055)
val OfficeBlue = Color(0xFF1E4FA3)
val OfficeCanvas = Color(0xFFF6EFE1)
val OfficeCanvasNight = Color(0xFF1B1813)
val OfficeHeroTop = Color(0xFFF2E7D3)
val OfficeHeroMid = Color(0xFFFAF5EB)
val OfficeHeroGlow = Color(0xFFD8BE93)
val OfficeHeroMidNight = Color(0xFF262019)
val OfficeHeroGlowNight = Color(0xFF6B573A)
val OfficeMarginLine = Color(0xFFB4553F)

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

data class Mq(
    val ground: Color, val surface: Color, val surfaceAlt: Color, val line: Color,
    val text: Color, val textSoft: Color, val textFaint: Color,
    val accent: Color, val onAccent: Color, val accentSoft: Color, val petal: Color, val strike: Color, val blue: Color, val dark: Boolean
)
val darkMq = Mq(Ink, InkSurface, InkSurfaceAlt, InkLine, InkText, InkTextSoft, InkTextFaint, BlueBright, Ink, BlueDeep, Petal, Strike, BlueBright, true)
val lightMq = Mq(Paper, PaperCard, PaperAlt, PaperLine, PaperText, PaperTextSoft, PaperTextFaint, BrandBlue, Color.White, BlueWash, BrandBlue, Strike, BrandBlue, false)
val LocalMq = staticCompositionLocalOf { darkMq }

/**
 * 按工作台模式换装（1.4.0 · 交付 A）。
 *
 * 只动「强调层」：accent / onAccent / accentSoft / petal / blue。
 * 正文与底色（ground / surface / surfaceAlt / line / text*）与 strike（花心橙，面积 ≤4%）
 * 一律保持——换模式是换房间的灯，不是换纸。HOME 原样返回，所以未接线的调用点零变化。
 */
fun mqFor(base: Mq, mode: WorkMode): Mq {
    if (mode == WorkMode.HOME) return base
    val spec = specOf(mode)
    return base.copy(
        accent = spec.accentFor(base.dark),
        onAccent = if (base.dark) base.onAccent else spec.accentOn,
        accentSoft = spec.softFor(base.dark),
        petal = spec.petalFor(base.dark),
        blue = spec.blueTone,
    )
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

@Composable
fun MargueriteTheme(theme: String, mode: WorkMode = WorkMode.HOME, content: @Composable () -> Unit) {
    val dark = when (theme) { "dark" -> true; "light" -> false; else -> isSystemInDarkTheme() }
    val base = if (dark) darkMq else lightMq
    // 换模式时不硬切：把强调层的四个色各自做一次 tween，整棵树读到的 LocalMq 就是过渡中的值，
    // 所以 Home 的 hero、底栏选中块、会话页气泡会一起慢慢变，而不是闪一下。
    val dressed = mqFor(base, mode)
    val accent by animateColorAsState(dressed.accent, tween(420), label = "modeAccent")
    val accentSoft by animateColorAsState(dressed.accentSoft, tween(420), label = "modeAccentSoft")
    val petal by animateColorAsState(dressed.petal, tween(420), label = "modePetal")
    val blue by animateColorAsState(dressed.blue, tween(420), label = "modeBlue")
    val mq = dressed.copy(accent = accent, accentSoft = accentSoft, petal = petal, blue = blue)
    val scheme: ColorScheme = if (dark) darkColorScheme(
        primary = mq.accent, onPrimary = mq.onAccent, primaryContainer = BlueDeep, onPrimaryContainer = Petal,
        secondary = BlueSoft, onSecondary = Ink, secondaryContainer = InkSurfaceAlt, onSecondaryContainer = InkText,
        tertiary = Strike, onTertiary = Color.White,
        background = mq.ground, onBackground = mq.text, surface = mq.surface, onSurface = mq.text,
        surfaceVariant = mq.surfaceAlt, onSurfaceVariant = mq.textSoft, outline = mq.line, outlineVariant = InkLine,
        error = Red, onError = Ink, errorContainer = RedDeep
    ) else lightColorScheme(
        primary = mq.accent, onPrimary = mq.onAccent, primaryContainer = BlueWash, onPrimaryContainer = BlueInk,
        secondary = BlueMuted, onSecondary = Color.White, secondaryContainer = PaperAlt, onSecondaryContainer = PaperText,
        tertiary = Strike, onTertiary = Color.White,
        background = mq.ground, onBackground = mq.text, surface = mq.surface, onSurface = mq.text,
        surfaceVariant = mq.surfaceAlt, onSurfaceVariant = mq.textSoft, outline = mq.line, outlineVariant = PaperLine,
        error = RedInk
    )
    val view = LocalView.current
    if (!view.isInEditMode) {
        SideEffect {
            val window = (view.context as? android.app.Activity)?.window ?: return@SideEffect
            val controller = WindowCompat.getInsetsController(window, view)
            controller.isAppearanceLightStatusBars = !dark
            controller.isAppearanceLightNavigationBars = !dark
        }
    }
    CompositionLocalProvider(LocalMq provides mq, LocalWorkMode provides mode) {
        MaterialTheme(
            colorScheme = scheme,
            typography = MqType.typography,
            shapes = Shapes(extraSmall = RoundedCornerShape(CornerExtraSmall), small = RoundedCornerShape(CornerSmall), medium = RoundedCornerShape(CornerMedium), large = RoundedCornerShape(CornerLarge), extraLarge = RoundedCornerShape(CornerExtraLarge)),
            content = content
        )
    }
}

val Typography.mqLabel: TextStyle get() = labelSmall
