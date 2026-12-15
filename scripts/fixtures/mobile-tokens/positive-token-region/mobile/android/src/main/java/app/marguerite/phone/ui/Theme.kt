package app.marguerite.phone.ui

import androidx.compose.material3.Shapes
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp

// 正例：色值全部落在顶层 `val X = Color(...)` 令牌定义区内，圆角全部落在 Shapes(...) 定义内。
val Ink = Color(0xFF0B0E14)
val Paper = Color(0xFFEEF3FA)
val BrandBlue = Color(0xFF1A56DB)

val LocalMq = staticCompositionLocalOf { Ink }

val mqShapes = Shapes(
    extraSmall = RoundedCornerShape(10.dp),
    small = RoundedCornerShape(14.dp),
)
