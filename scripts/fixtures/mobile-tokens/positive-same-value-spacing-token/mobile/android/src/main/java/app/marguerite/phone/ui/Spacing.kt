package app.marguerite.phone.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp

// 正例（防「判据 7 过宽 / 判据坏死」）：
// 1) 四个间距载体引用令牌名 → 不判红；
// 2) 无同值令牌的裸 dp（14 / 18 / 3 / 40）→ 不判红（它们要视觉决策，不归本判据）；
// 3) 载体之外的裸 dp（Modifier.size(6.dp)，最近外层是尺寸语义）→ 不判红；
// 4) 注释里的裸 dp 不算代码。
fun gap(): Any = Spacer(Modifier.height(SpaceXsPlus))

fun column(): Any = Column(verticalArrangement = Arrangement.spacedBy(SpaceSmPlus)) {}

fun chip(): Any = Modifier.padding(horizontal = SpaceLg, vertical = SpaceXsPlus)

fun listGutter(): Any = PaddingValues(start = SpaceLg, end = SpaceLg, top = SpaceXsPlus, bottom = SpaceXl)

fun halfStepWithoutToken(): Any = Spacer(Modifier.height(14.dp))

fun wideGutter(): Any = Modifier.padding(horizontal = 18.dp, vertical = 3.dp)

fun looseColumn(): Any = Column(verticalArrangement = Arrangement.spacedBy(40.dp)) {}

fun iconSize(): Any = Modifier.size(6.dp)

// fun commented(): Any = Spacer(Modifier.height(6.dp))
