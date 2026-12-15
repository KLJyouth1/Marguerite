package app.marguerite.phone.ui

import androidx.compose.ui.graphics.Color

// 负例：非 Theme.kt 文件里任何 Color(...) 构造都必须判红。
fun badgeColor(): Color = Color(0xFF8A94AB)

fun glow(): Color = androidx.compose.ui.graphics.Color(0xFF34D399)
