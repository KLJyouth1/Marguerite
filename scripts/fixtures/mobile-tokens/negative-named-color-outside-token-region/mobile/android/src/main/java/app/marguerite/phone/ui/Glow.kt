package app.marguerite.phone.ui

import androidx.compose.foundation.background
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color

// 负例：界面文件里的命名色常量必须判红（绕过主题令牌，深色模式下不跟随）。
// 四种写法各一处：短名、全透明、链式 copy(alpha=…)、全限定。
fun gap(): Modifier = Modifier.background(Color.White)

fun tabBg(): Modifier = Modifier.background(Color.Transparent)

fun scrim(): Modifier = Modifier.background(Color.Black.copy(alpha = 0.18f))

fun ring(): Modifier = Modifier.background(androidx.compose.ui.graphics.Color.White)
