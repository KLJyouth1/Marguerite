package app.marguerite.phone.ui

import androidx.compose.foundation.shape.AbsoluteRoundedCornerShape
import androidx.compose.foundation.shape.CutCornerShape
import androidx.compose.material3.Shapes
import androidx.compose.ui.geometry.CornerRadius

// 正例（防「判据过宽」）：
// 1) 引用令牌名的圆角不判红；
// 2) 按画布尺寸算出的像素圆角（CornerRadius(petalW / 2f)）不判红 —— 判的是写死的 dp，不是所有 CornerRadius；
// 3) Shapes(...) 定义跨度内的 dp 圆角仍然合法。
val cut = CutCornerShape(CornerChip)

val absolute = AbsoluteRoundedCornerShape(CornerSmall)

fun roundedRect(petalW: Float): CornerRadius = CornerRadius(petalW / 2f)

val shapes = Shapes(extraSmall = CutCornerShape(CornerExtraSmall))
