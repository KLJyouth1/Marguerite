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
import androidx.compose.material.icons.rounded.Settings
import androidx.compose.material.icons.rounded.AccountCircle
import androidx.compose.material.icons.rounded.Extension
import androidx.compose.material.icons.rounded.Info
import androidx.compose.material.icons.rounded.Person
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.unit.dp
import app.marguerite.phone.AppModel
import app.marguerite.phone.MallowGrowth
import app.marguerite.phone.RpcPhase
import app.marguerite.phone.Status
import app.marguerite.phone.mcpSubtitle
import app.marguerite.phone.skillsSubtitle
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.time.temporal.ChronoUnit

// ─────────────────────────────────────────────────────────────────────────────
// MallowScreen — 四支柱之「Mallow」角色/陪伴页（视觉调研 2026-12-02 图 7 muse.ai 角色页）。
// 渐变头 + 状态头像 + 陪伴起点 + 动态/日记双 tab + 成长摘要 + 设置入口。
// 动态 = 近 7 天真实事件（建任务/记记忆），日记 = 置顶记忆；不编造活动。
// ─────────────────────────────────────────────────────────────────────────────

@Composable
fun MallowScreen(model: AppModel, nav: Navigator) {
    val mq = LocalMq.current
    val growth = remember { MallowGrowth.load(model.prefs) }
    val since = model.prefs.getString(MallowGrowth.COMPANION_SINCE_KEY, null)
    var tab by remember { mutableStateOf("动态") }
    val zone = ZoneId.systemDefault()
    val today = LocalDate.now(zone)
    val days = since?.let {
        runCatching { ChronoUnit.DAYS.between(LocalDate.parse(it), today) }.getOrNull()
    }
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState())) {
        // 渐变头（云海晨光 / 夜景，装饰面）：柔化版，尾部渐隐到底色，无硬边。
        Box(
            Modifier.fillMaxWidth().background(cloudseaHero(mq.dark)).padding(vertical = 28.dp),
            contentAlignment = Alignment.Center,
        ) {
            Column(horizontalAlignment = Alignment.CenterHorizontally) {
                MallowAvatar(84.dp, MallowState.IDLE, outfit = MallowGrowth.latestOutfit(growth))
                Spacer(Modifier.height(10.dp))
                Text(model.assistantName, style = MaterialTheme.typography.headlineSmall, color = mq.text)
                Spacer(Modifier.height(4.dp))
                Text(
                    if (since != null && days != null) "从 $since 起陪伴你 · 第 ${days + 1} 天"
                    else "今天刚开始陪伴你",
                    style = MaterialTheme.typography.bodySmall, color = mq.textSoft,
                )
            }
        }
        Column(Modifier.fillMaxWidth().padding(horizontal = 20.dp)) {
            Spacer(Modifier.height(16.dp))
            // 动态 / 日记 segmented。
            Row(
                Modifier.fillMaxWidth().clip(RoundedCornerShape(CornerPill)).background(mq.surfaceAlt).padding(4.dp),
            ) {
                listOf("动态", "日记").forEach { t ->
                    Box(
                        Modifier.weight(1f).clip(RoundedCornerShape(CornerPill))
                            .background(if (tab == t) mq.surface else androidx.compose.ui.graphics.Color.Transparent)
                            .clickableNoRipple { tab = t }
                            .padding(vertical = 8.dp),
                        contentAlignment = Alignment.Center,
                    ) {
                        Text(t, style = MaterialTheme.typography.labelLarge, color = if (tab == t) mq.text else mq.textFaint)
                    }
                }
            }
            Spacer(Modifier.height(16.dp))
            if (tab == "动态") {
                val weekAgo = System.currentTimeMillis() - 7L * 86_400_000L
                val events = (
                    model.tasks.filter { it.created >= weekAgo }.map {
                        Triple(it.created, "建任务", it.title)
                    } + model.memories.filter { it.created >= weekAgo }.map {
                        Triple(it.created, "记记忆", it.text.take(30))
                    }
                    ).sortedByDescending { it.first }
                if (events.isEmpty()) {
                    MqCard { Text("近 7 天没有新动态。去会话里说点什么，或建一个任务。", style = MaterialTheme.typography.bodyMedium, color = mq.textSoft) }
                } else {
                    events.groupBy {
                        Instant.ofEpochMilli(it.first).atZone(zone).toLocalDate()
                    }.forEach { (day, list) ->
                        Text(
                            when (day) {
                                today -> "今天"
                                today.minusDays(1) -> "昨天"
                                else -> day.format(DateTimeFormatter.ofPattern("M 月 d 日"))
                            },
                            style = MaterialTheme.typography.labelLarge, color = mq.textFaint,
                        )
                        Spacer(Modifier.height(8.dp))
                        list.forEach { (_, kind, text) ->
                            MqCard(tone = mq.surfaceAlt, padding = 14.dp) {
                                Text("$kind · $text", style = MaterialTheme.typography.bodyMedium, color = mq.text)
                            }
                            Spacer(Modifier.height(8.dp))
                        }
                        Spacer(Modifier.height(8.dp))
                    }
                }
            } else {
                val pinned = model.memories.filter { it.pinned }.sortedByDescending { it.created }
                if (pinned.isEmpty()) {
                    MqCard { Text("还没有置顶记忆。在记忆列表里置顶一条，它会出现在这里。", style = MaterialTheme.typography.bodyMedium, color = mq.textSoft) }
                } else {
                    pinned.forEach { m ->
                        MqCard(tone = mq.surfaceAlt, padding = 14.dp) {
                            Text(m.text, style = MaterialTheme.typography.bodyMedium, color = mq.text)
                        }
                        Spacer(Modifier.height(8.dp))
                    }
                }
            }
            Spacer(Modifier.height(16.dp))
            // 成长摘要（与 Home 养成卡同源数据）。
            MqCard {
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    Text(
                        "Mallow · ${MallowGrowth.stageLabel(MallowGrowth.stageFor(growth))}",
                        style = MaterialTheme.typography.titleSmall, color = mq.text,
                    )
                    Spacer(Modifier.weight(1f))
                    Text(
                        "亲密度 ${growth.affection} · 连续 ${growth.streakDays} 天",
                        style = MaterialTheme.typography.labelMedium, color = mq.textSoft,
                    )
                }
                Spacer(Modifier.height(8.dp))
                Box(Modifier.fillMaxWidth().height(6.dp).clip(RoundedCornerShape(CornerHairline)).background(mq.line)) {
                    Box(
                        Modifier.fillMaxWidth(MallowGrowth.progressFor(growth)).height(6.dp)
                            .clip(RoundedCornerShape(CornerHairline)).background(mq.accent),
                    )
                }
            }
            Spacer(Modifier.height(16.dp))
            // 第二组入口（#13 / C-2 修复）：Mallow 是底栏第 5 格，1.3.0 用它顶掉「我的」之后，
            // Profile 簇（我的 / Skills / MCP）在这页也没有落点。这里补两条常驻行，
            // 与首页快捷区那一行互为冗余，任何一条被后续 IA 调整拿掉都不会再把页面变成孤儿。
            RowAction(Icons.Rounded.Person, "我的", "账户 · 桌面配对 · 成果文件 · 设置", { nav.go(Route.Me) })
            val rpc = model.rpc
            RowAction(
                Icons.Rounded.Extension, "Skills 与 MCP",
                if (rpc.phase == RpcPhase.READY) "${skillsSubtitle(rpc.phase, rpc.skills)} · ${mcpSubtitle(rpc.phase, rpc.servers)}"
                else skillsSubtitle(rpc.phase, rpc.skills),
                { nav.go(Route.Skills) },
            )
            RowAction(Icons.Rounded.Settings, "设置", "主题 / 通知 / 桌面配对", { nav.go(Route.Settings) })
            RowAction(Icons.Rounded.AccountCircle, "账号与用量", "本机模式 · 只在本机", { nav.go(Route.Account) })
            RowAction(Icons.Rounded.Info, "关于", "版本与许可", { nav.go(Route.About) })
            Spacer(Modifier.height(24.dp))
        }
    }
}
