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

// 负例：四个间距载体里「有同值令牌却仍写裸 dp」的站点必须判红（判据 7）。
// 四种载体各一处：Spacer(6) / spacedBy(10) / padding(10) / PaddingValues(6)。
// 同时放两处对照，它们不归本判据、不得被报出：
// 无同值令牌的裸 dp（14）与载体之外的裸 dp（Modifier.size(10.dp)）。
fun gap(): Any = Spacer(Modifier.height(6.dp))

fun column(): Any = Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {}

fun chip(): Any = Modifier.padding(horizontal = SpaceLg, vertical = 10.dp)

fun listGutter(): Any = PaddingValues(start = SpaceLg, end = 6.dp, bottom = SpaceXl)

fun noTokenValue(): Any = Spacer(Modifier.height(14.dp))

fun iconSize(): Any = Modifier.size(10.dp)
