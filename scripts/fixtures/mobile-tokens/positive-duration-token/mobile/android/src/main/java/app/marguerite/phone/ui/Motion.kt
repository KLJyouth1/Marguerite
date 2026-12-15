package app.marguerite.phone.ui

import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween

// 正例（防「判据过宽」）：
// 1) 引用令牌名的时长不判红；
// 2) 命名常量 / 变量实参（tween(loopMs)、delayMillis = delay）不判红 —— 判的是写死的数值；
// 3) repeatable(iterations = 3) 的次数不是时长，不判红（叶子规格名单刻意不含 repeatable）；
// 4) spring 引用具名物理常量不判红。
fun fade(): Any = tween(MotionBase)

fun stagger(delay: Int): Any = tween(MotionFast, delayMillis = delay)

fun loop(loopMs: Int): Any = tween(loopMs)

fun loop3(): Any = repeatable(iterations = 3, animation = tween(MotionBase))

fun springSpec(): Any = spring(dampingRatio = Spring.DampingRatioNoBouncy, stiffness = Spring.StiffnessMedium)
