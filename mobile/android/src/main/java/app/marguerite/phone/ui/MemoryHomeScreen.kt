package app.marguerite.phone.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Description
import androidx.compose.material.icons.rounded.Favorite
import androidx.compose.material.icons.rounded.Handshake
import androidx.compose.material.icons.rounded.Lightbulb
import androidx.compose.material.icons.rounded.PushPin
import androidx.compose.material.icons.rounded.Tune
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.unit.dp
import app.marguerite.phone.AppModel
import app.marguerite.phone.MemoryTags

// ─────────────────────────────────────────────────────────────────────────────
// MemoryHomeScreen — 四支柱之「记忆」tab（视觉调研 2026-12-02 图 4 muse.ai 记忆面板）。
// 文件夹式分类总览 + 规则生成的摘要叙事（不联网、不编造：计数与最近一条都来自本机台账）。
// 点文件夹 → MemoryAll(tag) 全量列表；「全部」入口在摘要卡。
// ─────────────────────────────────────────────────────────────────────────────

private data class MemoryFolder(val tag: String, val icon: ImageVector, val hint: String)

private val folders = listOf(
    MemoryFolder("事实", Icons.Rounded.Description, "记住的客观信息"),
    MemoryFolder("偏好", Icons.Rounded.Tune, "你的习惯与口味"),
    MemoryFolder("承诺", Icons.Rounded.Handshake, "答应过的事"),
    MemoryFolder("灵感", Icons.Rounded.Lightbulb, "还没变成任务的想法"),
    MemoryFolder("情绪", Icons.Rounded.Favorite, "心情与状态"),
)

@Composable
fun MemoryHomeScreen(model: AppModel, nav: Navigator) {
    val mq = LocalMq.current
    val memories = model.memories
    val pinned = memories.count { it.pinned }
    val last = memories.maxByOrNull { it.created }
    val topTag = MemoryTags.maxByOrNull { t -> memories.count { it.tag == t } }
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState())) {
        TopBar("记忆", subtitle = "${memories.size} 条 · 只在本机")
        Column(Modifier.fillMaxWidth().padding(horizontal = SpaceLg)) {
            // 摘要叙事：规则生成，全部数字可核对。
            MqCard {
                Text("摘要", style = MaterialTheme.typography.titleSmall, color = mq.text)
                Spacer(Modifier.height(SpaceXsPlus))
                Text(
                    if (memories.isEmpty()) "我还什么都没记住。在会话里说「记住…」，或在这里点添加。"
                    else "我替你记住了 ${memories.size} 件事" +
                        (topTag?.let { "，其中「$it」最多（${memories.count { m -> m.tag == it }} 条）" } ?: "") +
                        (last?.let { "。最近一条是「${it.text.take(24)}${if (it.text.length > 24) "…" else ""}」" } ?: "") +
                        (if (pinned > 0) "。$pinned 条被你置顶，我会优先想起它们。" else ""),
                    style = MaterialTheme.typography.bodyMedium, color = mq.textSoft,
                )
                Spacer(Modifier.height(SpaceSmPlus))
                Text(
                    "查看全部 ${memories.size} 条",
                    style = MaterialTheme.typography.labelLarge, color = mq.accent,
                    modifier = Modifier.clickableNoRipple { nav.go(Route.MemoryAll()) },
                )
            }
            Spacer(Modifier.height(SpaceLg))
            Text("全部", style = MaterialTheme.typography.titleSmall, color = mq.text)
            Spacer(Modifier.height(SpaceSmPlus))
            // 文件夹网格：5 类 + 置顶，两列。
            val cells = folders.map { f -> Triple(f.tag, f.icon, memories.count { it.tag == f.tag }) } +
                Triple("置顶", Icons.Rounded.PushPin, pinned)
            cells.chunked(2).forEach { row ->
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(SpaceMd)) {
                    row.forEach { (tag, icon, count) ->
                        MqCard(
                            modifier = Modifier.weight(1f),
                            onClick = { nav.go(Route.MemoryAll(if (tag == "置顶") "全部" else tag)) },
                        ) {
                            Icon(icon, null, Modifier.size(22.dp), tint = mq.accent)
                            Spacer(Modifier.height(SpaceSm))
                            Text(tag, style = MaterialTheme.typography.titleSmall, color = mq.text)
                            Spacer(Modifier.height(SpaceHairline))
                            Text("$count 条", style = MaterialTheme.typography.labelMedium, color = mq.textFaint)
                        }
                    }
                    if (row.size == 1) Spacer(Modifier.weight(1f))
                }
                Spacer(Modifier.height(SpaceMd))
            }
            Spacer(Modifier.height(SpaceXs))
            // 记忆不止本机数据库：你授权的文件夹也算「我记得的地方」。没授权就写未授权，不冒充空目录。
            SafRootsCard(model, nav)
            Spacer(Modifier.height(SpaceXl))
        }
    }
}
