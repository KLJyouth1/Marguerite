package app.marguerite.phone.ui

import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.ui.graphics.Color

val Ink = Color(0xFF0B0E14)

// 正例：时长只许在动效时长令牌区声明（顶层 `val Motion… = …` 的极大连续段）。
// 1) 纯数值档位声明合法；
// 2) 令牌区里直接用规格构造写数值也合法（含多行声明的续行）；
// 3) 段内允许空行与注释行。
val MotionFast = 160
val MotionBase = 240

// 多行声明：续行仍属同一条令牌声明，不因换行被判成「令牌区之外」。
val MotionRevealSpec = tween(
    420,
    easing = LinearEasing,
)

val MotionSpringSpec = spring(dampingRatio = 0.5f, stiffness = 300f)
