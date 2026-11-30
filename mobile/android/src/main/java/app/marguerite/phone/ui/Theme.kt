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
val PaperAlt = Color(0xFFEEF1F6)
val PaperLine = Color(0xFFDCE2EC)
val PaperText = Color(0xFF141A26)
val PaperTextSoft = Color(0xFF55607A)
val PaperTextFaint = Color(0xFF8A94AB)

data class Mq(
    val ground: Color, val surface: Color, val surfaceAlt: Color, val line: Color,
    val text: Color, val textSoft: Color, val textFaint: Color,
    val accent: Color, val onAccent: Color, val accentSoft: Color, val petal: Color, val strike: Color, val blue: Color, val dark: Boolean
)
val darkMq = Mq(Ink, InkSurface, InkSurfaceAlt, InkLine, InkText, InkTextSoft, InkTextFaint, BlueBright, Ink, Color(0xFF1E3A8A), Petal, Strike, BlueBright, true)
val lightMq = Mq(Paper, PaperCard, PaperAlt, PaperLine, PaperText, PaperTextSoft, PaperTextFaint, BrandBlue, Color.White, Color(0xFFE3ECFF), BrandBlue, Strike, BrandBlue, false)
val LocalMq = staticCompositionLocalOf { darkMq }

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
fun MargueriteTheme(theme: String, content: @Composable () -> Unit) {
    val dark = when (theme) { "dark" -> true; "light" -> false; else -> isSystemInDarkTheme() }
    val mq = if (dark) darkMq else lightMq
    val scheme: ColorScheme = if (dark) darkColorScheme(
        primary = mq.accent, onPrimary = mq.onAccent, primaryContainer = Color(0xFF1E3A8A), onPrimaryContainer = Petal,
        secondary = Color(0xFF8FB4FF), onSecondary = Ink, secondaryContainer = InkSurfaceAlt, onSecondaryContainer = InkText,
        tertiary = Strike, onTertiary = Color.White,
        background = mq.ground, onBackground = mq.text, surface = mq.surface, onSurface = mq.text,
        surfaceVariant = mq.surfaceAlt, onSurfaceVariant = mq.textSoft, outline = mq.line, outlineVariant = InkLine,
        error = Red, onError = Ink, errorContainer = Color(0xFF3B1416)
    ) else lightColorScheme(
        primary = mq.accent, onPrimary = mq.onAccent, primaryContainer = Color(0xFFE3ECFF), onPrimaryContainer = Color(0xFF0F2A66),
        secondary = Color(0xFF4F6FB8), onSecondary = Color.White, secondaryContainer = PaperAlt, onSecondaryContainer = PaperText,
        tertiary = Strike, onTertiary = Color.White,
        background = mq.ground, onBackground = mq.text, surface = mq.surface, onSurface = mq.text,
        surfaceVariant = mq.surfaceAlt, onSurfaceVariant = mq.textSoft, outline = mq.line, outlineVariant = PaperLine,
        error = Color(0xFFB42318)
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
    CompositionLocalProvider(LocalMq provides mq) {
        MaterialTheme(
            colorScheme = scheme,
            typography = MqType.typography,
            shapes = Shapes(extraSmall = RoundedCornerShape(10.dp), small = RoundedCornerShape(14.dp), medium = RoundedCornerShape(20.dp), large = RoundedCornerShape(26.dp), extraLarge = RoundedCornerShape(36.dp)),
            content = content
        )
    }
}

val Typography.mqLabel: TextStyle get() = labelSmall
