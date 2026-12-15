package app.marguerite.phone.ui

import androidx.compose.foundation.layout.padding
import androidx.compose.ui.unit.dp

// 负例：页面/容器级裸 dp 水平边距必须判红（哪怕数值与某个令牌档位同值）。
// 四种写法各一处：与令牌同值（20）、令牌阶梯里没有的档位（28）、多行写法（24），
// 以及把标记写进字符串字面量（骗不到豁免）。
fun pageRoot(): Any = Modifier.padding(horizontal = 20.dp)

fun wideRoot(): Any = Modifier.padding(horizontal = 28.dp)

fun multiline(): Any =
    Modifier
        .padding(
            horizontal = 24.dp
        )

val note = "// token-allow: 写在字符串字面量里的标记不算豁免"
fun stringMarker(): Any = Modifier.padding(horizontal = 16.dp)
