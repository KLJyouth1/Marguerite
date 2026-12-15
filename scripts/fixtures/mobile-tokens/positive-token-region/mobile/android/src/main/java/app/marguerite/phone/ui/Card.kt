package app.marguerite.phone.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp

// 正例：组件只消费令牌，不自己造色、不自己写 dp 圆角。
fun card(onClick: () -> Unit): Modifier {
    val bg: Color = Paper
    return Modifier
        .background(bg)
        .clickable(onClick = onClick)
        .padding(16.dp)
}
