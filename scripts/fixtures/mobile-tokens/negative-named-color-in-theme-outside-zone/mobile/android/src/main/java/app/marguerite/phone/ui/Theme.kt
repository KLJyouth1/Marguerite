package app.marguerite.phone.ui

import androidx.compose.foundation.background
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color

val Ink = Color(0xFF0B0E14)

val PureWhite = Color.White

// 负例：Theme.kt 不是整文件豁免 —— 令牌段与 Mq/darkColorScheme/lightColorScheme 装配之外
// （这里是普通函数体）出现命名色常量，同样判红。
fun scrim(): Modifier = Modifier.background(Color.Black.copy(alpha = 0.18f))
