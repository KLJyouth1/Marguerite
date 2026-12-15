package app.marguerite.phone.ui

import androidx.compose.foundation.background
import androidx.compose.ui.Modifier

// 正例：界面代码只引用令牌名（PureWhite / PureBlack / Clear），不再直接写命名色常量。
fun petal(): Modifier = Modifier.background(PureWhite)

fun scrim(): Modifier = Modifier.background(PureBlack.copy(alpha = 0.18f))

fun tabGap(): Modifier = Modifier.background(Clear)
