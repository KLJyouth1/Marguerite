package app.marguerite.phone.ui

import androidx.compose.foundation.layout.padding
import androidx.compose.ui.unit.dp

// 正例（防「判据过宽 / 判据坏死」）：
// 1) 引用间距令牌的页面级边距不判红；
// 2) 带 vertical 的组合写法不在判据 6 的精确模式内（组件内部小间距不误伤）；
// 3) `PaddingValues(start = …, end = …)` 写法不在判据 6 范围内；
// 4) 逐行显式豁免标记 `// token-allow: <理由>` 生效（同行 / 上一行两种写法）；
// 5) 注释里的裸 dp 不算代码。
fun pageRoot(): Any = Modifier.padding(horizontal = SpaceLg)

fun sheetRoot(): Any = Modifier.padding(horizontal = SpaceXl)

fun chip(): Any = Modifier.padding(horizontal = 10.dp, vertical = 6.dp)

fun listGutter(): Any = PaddingValues(start = 20.dp, end = 20.dp, bottom = 24.dp)

fun exemptedSameLine(): Any = Modifier.padding(horizontal = 20.dp) // token-allow: 启动页刻意的大留白，令牌阶梯里没有这一档

fun exemptedAbove(): Any =
    // token-allow: 该处由画布尺寸推出，换成栅格令牌会改变构图
    Modifier.padding(horizontal = 36.dp)

// fun commented(): Any = Modifier.padding(horizontal = 20.dp)
