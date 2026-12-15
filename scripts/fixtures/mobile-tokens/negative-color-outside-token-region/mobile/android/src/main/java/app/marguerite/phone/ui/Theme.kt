package app.marguerite.phone.ui

import androidx.compose.material3.darkColorScheme
import androidx.compose.ui.graphics.Color

val Ink = Color(0xFF0B0E14)
val BrandBlue = Color(0xFF1A56DB)

// 负例：令牌定义区到此为止，下面两处内联色值必须判红（未命名的裸值）。
val darkScheme = darkColorScheme(
    primary = BrandBlue,
    primaryContainer = Color(0xFF1E3A8A),
)

val darkMq = listOf(Ink, Color(0xFFE3ECFF))
