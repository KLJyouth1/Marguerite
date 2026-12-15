package app.marguerite.phone.ui

import androidx.compose.material3.darkColorScheme
import androidx.compose.ui.graphics.Color

// 正例：命名色常量只许落在令牌区。
// 1) 别名声明 `val X = Color.White|Black|Transparent` 本身就是令牌声明，落在极大连续令牌段内；
// 2) `Mq(...)` / `darkColorScheme(...)` 这类令牌装配调用的跨度内允许命名色常量。
val Ink = Color(0xFF0B0E14)
val PureWhite = Color.White
val PureBlack = Color.Black
val Clear = Color.Transparent

val lightMq = Mq(Ink, Color.White)

val scheme = darkColorScheme(onTertiary = Color.White)
