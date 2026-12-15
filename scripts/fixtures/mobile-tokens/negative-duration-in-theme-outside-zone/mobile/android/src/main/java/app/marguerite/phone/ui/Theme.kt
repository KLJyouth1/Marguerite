package app.marguerite.phone.ui

import androidx.compose.animation.core.tween
import androidx.compose.ui.graphics.Color

val Ink = Color(0xFF0B0E14)

val MotionBase = 240

// 负例：Theme.kt 不是整文件豁免 —— 动效时长令牌段之外（这里是普通函数体）
// 出现裸数值时长，同样判红。
fun pulse(): Any = tween(260)
