package app.marguerite.phone.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Settings
import androidx.compose.material.icons.rounded.AccountCircle
import androidx.compose.material.icons.rounded.Extension
import androidx.compose.material.icons.rounded.Info
import androidx.compose.material.icons.rounded.LocalFlorist
import androidx.compose.material.icons.rounded.Person
import androidx.compose.material3.FilterChip
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.unit.dp
import app.marguerite.phone.AppModel
import app.marguerite.phone.MallowGrowth
import app.marguerite.phone.RpcPhase
import app.marguerite.phone.mcpSubtitle
import app.marguerite.phone.skillsSubtitle
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.time.temporal.ChronoUnit

// ─────────────────────────────────────────────────────────────────────────────
// MallowScreen — 四支柱之「Mallow」角色/陪伴页（视觉调研 2026-12-02 图 7 muse.ai 角色页）。
// 渐变头 + 状态头像 + 养成卡 + 动态/日记双 tab + 设置入口。
// 动态 = 近 7 天真实事件（建任务/记记忆），日记 = 置顶记忆；不编造活动。
//
// 养成卡（S3）遵守伦理护栏：成长值只由真实行为推得并当场写明驱动来源；缺席回来只给
// 正向反馈，不清零、不降级、不数缺席天数；解锁的是真实可用的能力（自选装扮、昵称）；
// 关闭入口就在这张卡上，关闭后不再写盘，数据原样保留，也没有任何挽留弹层。
// ─────────────────────────────────────────────────────────────────────────────

@Composable
fun MallowScreen(model: AppModel, nav: Navigator) {
    val mq = LocalMq.current
    val since = model.prefs.getString(MallowGrowth.COMPANION_SINCE_KEY, null)
    var tab by remember { mutableStateOf("动态") }
    val zone = ZoneId.systemDefault()
    val today = LocalDate.now(zone)
    val days = since?.let {
        runCatching { ChronoUnit.DAYS.between(LocalDate.parse(it), today) }.getOrNull()
    }

    // 养成（S3）：真实计数对账 + 恢复优先。关闭时一律不写盘，数据一个字节都不变。
    var enabled by remember { mutableStateOf(MallowGrowth.enabled(model.prefs)) }
    val signals = remember(model.tasks, model.memories, model.sessions, model.localStorageWarning) {
        if (model.localStorageWarning.isBlank()) MallowGrowth.signalsOf(model.tasks, model.memories, model.sessions) else null
    }
    var readout by remember {
        mutableStateOf(MallowGrowth.Readout(MallowGrowth.load(model.prefs), known = signals != null, welcomeBack = false))
    }
    LaunchedEffect(enabled, signals) {
        readout = if (enabled) MallowGrowth.refresh(model.prefs, signals)
        else MallowGrowth.Readout(MallowGrowth.load(model.prefs), known = signals != null, welcomeBack = false)
    }
    val growth = readout.state
    var nicknameDraft by remember(growth.nickname) { mutableStateOf(growth.nickname) }

    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState())) {
        // 渐变头（云海晨光 / 夜景，装饰面）：柔化版，尾部渐隐到底色，无硬边。
        Box(
            Modifier.fillMaxWidth().background(cloudseaHero(mq.dark)).padding(vertical = SpaceXl),
            contentAlignment = Alignment.Center,
        ) {
            Column(horizontalAlignment = Alignment.CenterHorizontally) {
                MallowAvatar(84.dp, MallowState.IDLE, outfit = if (enabled) MallowGrowth.latestOutfit(growth) else null)
                Spacer(Modifier.height(SpaceSmPlus))
                Text(
                    growth.nickname.ifBlank { model.assistantName },
                    style = MaterialTheme.typography.headlineSmall, color = mq.text,
                )
                Spacer(Modifier.height(SpaceXs))
                Text(
                    if (since != null && days != null) "从 $since 起陪伴你 · 第 ${days + 1} 天"
                    else "今天刚开始陪伴你",
                    style = MaterialTheme.typography.bodySmall, color = mq.textSoft,
                )
            }
        }
        Column(Modifier.fillMaxWidth().padding(horizontal = SpaceLg)) {
            Spacer(Modifier.height(SpaceLg))
            // 养成卡放在最前面：关闭入口必须显眼，不得被长长的动态列表埋掉。
            MallowGrowthCard(
                growth = growth,
                known = readout.known,
                welcomeBack = readout.welcomeBack,
                enabled = enabled,
                nicknameDraft = nicknameDraft,
                onNickname = { raw ->
                    nicknameDraft = raw.take(MallowGrowth.NICKNAME_MAX)
                    readout = readout.copy(state = MallowGrowth.setNickname(model.prefs, nicknameDraft))
                },
                onOutfit = { id -> readout = readout.copy(state = MallowGrowth.setOutfit(model.prefs, id)) },
                onToggle = { next ->
                    MallowGrowth.setEnabled(model.prefs, next)
                    enabled = next
                },
            )
            Spacer(Modifier.height(SpaceLg))
            // 动态头像展示位（独立展示位）：页头那颗仍是装扮形象（MallowAvatar），这里只放随包状态片，
            // 状态由真实事实驱动，零控件；减少动效 / 视频不可用时只剩首帧静态图。
            MallowDynamicStage(signal = rememberMallowStageSignal(model))
            Spacer(Modifier.height(SpaceLg))
            // 动态 / 日记 segmented。
            Row(
                Modifier.fillMaxWidth().clip(RoundedCornerShape(CornerPill)).background(mq.surfaceAlt).padding(SpaceXs),
            ) {
                listOf("动态", "日记").forEach { t ->
                    Box(
                        Modifier.weight(1f).clip(RoundedCornerShape(CornerPill))
                            .background(if (tab == t) mq.surface else Clear)
                            .clickableNoRipple { tab = t }
                            .padding(vertical = SpaceSm),
                        contentAlignment = Alignment.Center,
                    ) {
                        Text(t, style = MaterialTheme.typography.labelLarge, color = if (tab == t) mq.text else mq.textFaint)
                    }
                }
            }
            Spacer(Modifier.height(SpaceLg))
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
                        Spacer(Modifier.height(SpaceSm))
                        list.forEach { (_, kind, text) ->
                            MqCard(tone = mq.surfaceAlt, padding = 14.dp) {
                                Text("$kind · $text", style = MaterialTheme.typography.bodyMedium, color = mq.text)
                            }
                            Spacer(Modifier.height(SpaceSm))
                        }
                        Spacer(Modifier.height(SpaceSm))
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
                        Spacer(Modifier.height(SpaceSm))
                    }
                }
            }
            Spacer(Modifier.height(SpaceLg))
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
            // 账号页会登录官网读权益与用量（AccountCenter），所以这里不能写「只在本机」这类绝对断言。
            RowAction(Icons.Rounded.AccountCircle, "账号与用量", "登录官网读权益与用量 · 不登录也能用本机功能", { nav.go(Route.Account) })
            RowAction(Icons.Rounded.Info, "关于", "版本与许可", { nav.go(Route.About) })
            Spacer(Modifier.height(SpaceXl))
        }
    }
}

/**
 * 养成卡：阶段与进度、真实计数、驱动来源、回来继续次数、已解锁的真实能力，
 * 以及一个就在卡上的关闭开关（没有任何挽留弹层）。
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun MallowGrowthCard(
    growth: MallowGrowth.State,
    known: Boolean,
    welcomeBack: Boolean,
    enabled: Boolean,
    nicknameDraft: String,
    onNickname: (String) -> Unit,
    onOutfit: (String) -> Unit,
    onToggle: (Boolean) -> Unit,
) {
    val mq = LocalMq.current
    MqCard {
        if (enabled && known) {
            Text(MallowGrowthCopy.stageLine(growth), style = MaterialTheme.typography.titleSmall, color = mq.text)
            Spacer(Modifier.height(SpaceSm))
            Box(Modifier.fillMaxWidth().height(SpaceXs).clip(RoundedCornerShape(CornerHairline)).background(mq.line)) {
                Box(
                    Modifier.fillMaxWidth(MallowGrowth.progressFor(growth)).height(SpaceXs)
                        .clip(RoundedCornerShape(CornerHairline)).background(mq.accent),
                )
            }
            Spacer(Modifier.height(SpaceSm))
            Text(MallowGrowthCopy.nextStageLine(growth), style = MaterialTheme.typography.bodySmall, color = mq.textSoft)
            Spacer(Modifier.height(SpaceXs))
            Text(MallowGrowthCopy.countsLine(true, growth), style = MaterialTheme.typography.bodySmall, color = mq.textSoft)
            Spacer(Modifier.height(SpaceXs))
            Text(MallowGrowthCopy.recoveryLine(growth), style = MaterialTheme.typography.bodySmall, color = mq.textSoft)
            if (welcomeBack) {
                Spacer(Modifier.height(SpaceXs))
                Text(MallowGrowthCopy.welcomeBackLine(), style = MaterialTheme.typography.bodyMedium, color = mq.text)
            }
            Spacer(Modifier.height(SpaceSm))
            Text(MallowGrowthCopy.unlockLine(growth), style = MaterialTheme.typography.bodySmall, color = mq.textSoft)
            Spacer(Modifier.height(SpaceSm))
            if (MallowGrowth.canChooseOutfit(growth)) {
                Text(MallowGrowthCopy.outfitSectionTitle(), style = MaterialTheme.typography.labelMedium, color = mq.textFaint)
                Spacer(Modifier.height(SpaceXs))
                FlowRow(
                    horizontalArrangement = Arrangement.spacedBy(SpaceSm),
                    verticalArrangement = Arrangement.spacedBy(SpaceXs),
                ) {
                    MallowGrowth.outfitOptions(growth).forEach { id ->
                        FilterChip(
                            selected = growth.chosenOutfit == id,
                            onClick = { onOutfit(id) },
                            label = { Text(MallowGrowthCopy.outfitLabel(id)) },
                            colors = chipColors(mq),
                        )
                    }
                }
            } else {
                Text(MallowGrowthCopy.outfitLockedReason(), style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
            }
            Spacer(Modifier.height(SpaceSm))
            if (MallowGrowth.canNickname(growth)) {
                MqField(
                    nicknameDraft, onNickname,
                    label = MallowGrowthCopy.nicknameFieldLabel(),
                    singleLine = true, maxLines = 1,
                )
            } else {
                Text(MallowGrowthCopy.nicknameLockedReason(), style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
            }
        } else if (enabled) {
            Text(MallowGrowthCopy.unknownNote(), style = MaterialTheme.typography.bodySmall, color = mq.textSoft)
        } else {
            Text(MallowGrowthCopy.disabledNote(), style = MaterialTheme.typography.bodyMedium, color = mq.text)
        }
        Spacer(Modifier.height(SpaceMd))
        // 「它由什么驱动」必须明写在界面上，且要点名不计入的可刷来源。
        Text(MallowGrowthCopy.driversLine(), style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
        Spacer(Modifier.height(SpaceSm))
        RowAction(
            Icons.Rounded.LocalFlorist,
            MallowGrowthCopy.toggleTitle(enabled),
            MallowGrowthCopy.toggleSubtitle(enabled),
            { onToggle(!enabled) },
        ) {
            Switch(
                checked = enabled,
                onCheckedChange = onToggle,
                colors = SwitchDefaults.colors(checkedTrackColor = mq.accent, checkedThumbColor = mq.onAccent),
            )
        }
    }
}
