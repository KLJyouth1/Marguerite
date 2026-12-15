package app.marguerite.phone.ui

import androidx.compose.foundation.clip
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp

// 负例：Shapes(...) 定义之外的 dp 圆角必须判红（哪怕数值与令牌档位相同）。
val primaryShape = RoundedCornerShape(20.dp)

fun button(): Modifier = Modifier.clip(RoundedCornerShape(18.dp))

fun pill(topStart: androidx.compose.ui.unit.Dp): Modifier =
    Modifier.clip(RoundedCornerShape(topStart = topStart, bottomEnd = 16.dp))
