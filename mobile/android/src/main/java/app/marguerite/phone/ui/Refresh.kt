package app.marguerite.phone.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp

// ─────────────────────────────────────────────────────────────────────────────
// Refresh.kt — 手机端的版式原语（与 webui console-refresh.css 同一套语义）。
//
// 纪律：
//   · 颜色只读 LocalMq，不就地写 Color(...)；
//   · 圆角只引用 Theme.kt 的 Corner* 令牌，不写 RoundedCornerShape(N.dp)；
//   · 间距只引用 Theme.kt 的 Space* 令牌；
//   · 字号只走 MqType.typography，不新增 sp 字面量。
// 这样 check-mobile-tokens.py 与品牌面积纪律都不会被本文件破坏。
// ─────────────────────────────────────────────────────────────────────────────

/** 描边宽度：1dp 的具名入口，避免各屏写裸值。 */
private val HairlineBorder: Dp = SpaceHairline / 2

/**
 * 章节头：编号 + 标题 + 可选导语。
 * 与 webui 的 `.view-section__head` 同构：编号用强调色，标题用 titleLarge。
 */
@Composable
fun MqSectionHeader(
    no: String,
    title: String,
    take: String? = null,
    modifier: Modifier = Modifier,
) {
    val mq = LocalMq.current
    Column(modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(SpaceXs)) {
        Text(no, style = MaterialTheme.typography.labelSmall, color = mq.accent)
        Text(title, style = MaterialTheme.typography.titleLarge, color = mq.text)
        if (take != null) {
            Text(take, style = MaterialTheme.typography.bodyMedium, color = mq.textSoft)
        }
    }
}

/**
 * 表面卡：固定走「底 + 描边 + 圆角令牌 + 统一内边距」的组合，
 * 让不同屏幕的卡片不再各写一套 padding / shape。
 */
@Composable
fun MqSurfaceCard(
    modifier: Modifier = Modifier,
    tone: Color? = null,
    content: @Composable ColumnScope.() -> Unit,
) {
    val mq = LocalMq.current
    Column(
        modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(CornerCard))
            .background(tone ?: mq.surface)
            .border(HairlineBorder, mq.line, RoundedCornerShape(CornerCard))
            .padding(SpaceLg),
        verticalArrangement = Arrangement.spacedBy(SpaceSm),
        content = content,
    )
}

/**
 * 空状态：诚实口径——只写「没有什么」，不画假数据。
 */
@Composable
fun MqEmptyState(
    title: String,
    body: String? = null,
    modifier: Modifier = Modifier,
) {
    val mq = LocalMq.current
    Column(
        modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(CornerCard))
            .border(HairlineBorder, mq.line, RoundedCornerShape(CornerCard))
            .padding(SpaceXl),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(SpaceSm),
    ) {
        Text(title, style = MaterialTheme.typography.titleMedium, color = mq.text, textAlign = TextAlign.Center)
        if (body != null) {
            Text(body, style = MaterialTheme.typography.bodyMedium, color = mq.textSoft, textAlign = TextAlign.Center)
        }
    }
}

/**
 * 提示块：左侧强调条 + 标题 + 正文。tone 决定强调条颜色（默认用 accent）。
 */
@Composable
fun MqCallout(
    title: String,
    body: String,
    modifier: Modifier = Modifier,
    tone: Color? = null,
) {
    val mq = LocalMq.current
    Row(
        modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(CornerControl))
            .background(mq.surfaceAlt)
            .padding(SpaceMd),
        horizontalArrangement = Arrangement.spacedBy(SpaceMd),
    ) {
        Box(
            Modifier
                .width(SpaceXs)
                .height(SpaceXxl)
                .clip(RoundedCornerShape(CornerHairline))
                .background(tone ?: mq.accent),
        )
        Column(verticalArrangement = Arrangement.spacedBy(SpaceXs)) {
            Text(title, style = MaterialTheme.typography.titleSmall, color = mq.text)
            Text(body, style = MaterialTheme.typography.bodyMedium, color = mq.textSoft)
        }
    }
}

/** 徽章：胶囊形 + 描边，用于状态与口径标注。 */
@Composable
fun MqBadge(
    text: String,
    modifier: Modifier = Modifier,
    tone: Color? = null,
) {
    val mq = LocalMq.current
    Box(
        modifier
            .clip(RoundedCornerShape(CornerPill))
            .border(HairlineBorder, tone ?: mq.line, RoundedCornerShape(CornerPill))
            .padding(horizontal = SpaceSm, vertical = SpaceHairline),
    ) {
        Text(text, style = MaterialTheme.typography.labelSmall, color = tone ?: mq.textSoft)
    }
}

/** 统计砖：大号数值 + 说明小字，用于概览区。 */
@Composable
fun MqStatTile(
    value: String,
    label: String,
    modifier: Modifier = Modifier,
) {
    val mq = LocalMq.current
    Column(
        modifier
            .clip(RoundedCornerShape(CornerTile))
            .background(mq.surfaceAlt)
            .padding(SpaceMd),
        verticalArrangement = Arrangement.spacedBy(SpaceHairline),
    ) {
        Text(value, style = MaterialTheme.typography.headlineSmall, color = mq.text)
        Text(label, style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
    }
}

/** 章节之间的标准留白，避免各屏自己写 Spacer 高度。 */
@Composable
fun MqSectionGap(modifier: Modifier = Modifier) {
    Spacer(modifier.height(SpaceXl))
}
