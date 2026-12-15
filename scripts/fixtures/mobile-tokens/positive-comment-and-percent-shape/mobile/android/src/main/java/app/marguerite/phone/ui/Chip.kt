package app.marguerite.phone.ui

import androidx.compose.foundation.clip
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Shapes
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp

// 正例（防「判据过宽」）：
// 1) 命名色常量现在有判据了：界面里必须引用 Theme.kt 令牌区起的名字（这里是 PureWhite），
//    直接写 `Color.White` 会判红（见 negative-named-color-outside-token-region）；
// 2) `RoundedCornerShape(50)` 是百分比圆角（无 .dp 字面量），不在本判据内；
// 3) `statusColor(` / `SolidColor(` 这类标识符后缀不是裸色值；
// 4) Shapes(...) 定义内部的 dp 圆角是合法的。
val mqShapes = Shapes(medium = RoundedCornerShape(20.dp))

fun statusColor(status: String): Color = if (status == "ok") PureWhite else Strike

fun chip(): Modifier = Modifier.clip(RoundedCornerShape(50))
