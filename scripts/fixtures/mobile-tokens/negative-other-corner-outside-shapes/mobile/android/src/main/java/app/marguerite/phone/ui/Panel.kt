package app.marguerite.phone.ui

import androidx.compose.foundation.shape.AbsoluteRoundedCornerShape
import androidx.compose.foundation.shape.CutCornerShape
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.unit.dp

// 负例：判据 2 只认 `RoundedCornerShape(`，下面三种写法此前一律逃逸。
// 1) 切角形状根本没进视野；
// 2) `AbsoluteRoundedCornerShape` 因「前一个字符不是标识符」约束被整串漏掉；
// 3) `CornerRadius(N.dp)` 是 drawRoundRect 的几何圆角，同样无人判。
val cut = CutCornerShape(12.dp)

val absolute = AbsoluteRoundedCornerShape(8.dp)

fun roundedRect(): CornerRadius = CornerRadius(6.dp, 6.dp)

val qualified = androidx.compose.foundation.shape.CutCornerShape(10.dp)
