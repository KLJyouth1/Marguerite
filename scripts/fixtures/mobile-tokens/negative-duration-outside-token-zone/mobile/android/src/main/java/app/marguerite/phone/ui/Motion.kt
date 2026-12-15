package app.marguerite.phone.ui

import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween

// 负例：令牌区之外任何裸数值时长都必须判红（哪怕数值与令牌档位相同）。
// 三种写法各一处：位置实参、带后续实参的位置实参、具名物理实参。
fun fade(): Any = tween(260)

fun slide(): Any = tween(240, easing = LinearEasing)

fun springSpec(): Any = spring(dampingRatio = 0.5f, stiffness = 300f)
