package app.marguerite.phone.ui

import androidx.compose.ui.graphics.Color

// 正例（防「判据过宽」）：注释里的色值不算裸值 —— 判的是代码，不是注释。
// （video 琥珀 #f5a524 / coding 薄荷 #34d399 / office 墨蓝 #1e4fa3 / home 桃粉 #e58aa0）
val Ink = Color(0xFF0B0E14)
/* 块注释里的 #F56600 同样不算 */
val Strike = Color(0xFFF56600)
// 别名声明同样属于令牌声明：命名色常量只许出现在令牌区，界面引用名字。
val PureWhite = Color.White

val LocalMq = staticCompositionLocalOf { Ink }
