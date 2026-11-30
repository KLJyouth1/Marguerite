package app.marguerite.phone.ui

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
import androidx.compose.material.icons.rounded.AddTask
import androidx.compose.material.icons.rounded.CalendarMonth
import androidx.compose.material.icons.rounded.Forum
import androidx.compose.material.icons.rounded.DesktopWindows
import androidx.compose.material.icons.rounded.EditNote
import androidx.compose.material.icons.rounded.FactCheck
import androidx.compose.material.icons.rounded.Link
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material.icons.rounded.Schedule
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import app.marguerite.phone.AppModel
import app.marguerite.phone.Brain
import app.marguerite.phone.Life
import app.marguerite.phone.Status
import app.marguerite.phone.Trust
import app.marguerite.phone.fmtTime
import app.marguerite.phone.now
import kotlinx.coroutines.launch

@Composable
fun HomeScreen(model: AppModel, nav: Navigator) {
    val mq = LocalMq.current
    val scope = rememberCoroutineScope()
    val context = LocalContext.current
    var quickTask by remember { mutableStateOf(false) }
    var quickMemory by remember { mutableStateOf(false) }
    LaunchedEffect(Unit) { if (model.desktop.paired && now() - model.desktop.lastSync > 30_000) model.desktop.refresh() }
    val openTasks = model.tasks.filter { it.status != Status.DONE }.sortedWith(compareBy({ it.due <= 0 }, { it.due }))
    val doing = openTasks.filter { it.status == Status.DOING }
    val checkCount = model.evidence.count { it.trust == Trust.CHECK }
    val calendarOk = Life.granted(context, android.Manifest.permission.READ_CALENDAR)
    val events = if (calendarOk) Life.events(context, Life.dayStart(), Life.dayStart() + 3 * 86_400_000L) else emptyList()

    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(horizontal = 20.dp)) {
        Spacer(Modifier.height(12.dp))
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            DaisyMark(26.dp)
            Spacer(Modifier.width(10.dp))
            Text(model.assistantName, style = MaterialTheme.typography.labelLarge, color = mq.textSoft)
            Spacer(Modifier.weight(1f))
            if (model.desktop.paired) StatusChip("桌面已配对", Green) else StatusChip("本机模式", mq.textSoft)
        }
        Spacer(Modifier.height(18.dp))
        Text("${model.greeting()}，${model.userName}", style = MaterialTheme.typography.displaySmall, color = mq.text)
        Spacer(Modifier.height(6.dp))
        Text(
            when { doing.isNotEmpty() -> "${doing.size} 件事正在进行" + if (checkCount > 0) "，$checkCount 条证据待核验" else ""; openTasks.isNotEmpty() -> "还有 ${openTasks.size} 件事没做完，先做哪一件？"; else -> "今天还没有安排。记一条想法，或者把桌面配对。" },
            style = MaterialTheme.typography.bodyMedium, color = mq.textSoft
        )
        Spacer(Modifier.height(18.dp))

        // 安静雏菊：六瓣 = 今天要你看的六件事；全暗就是「今天很安静」
        val dayStart0 = Life.dayStart()
        val todayEvents = events.count { it.begin < dayStart0 + 86_400_000L }
        val desktopActive = model.desktop.paired && (model.desktop.progress?.percent ?: 100) < 100
        val petals = attentionOf(model.tasks, model.evidence, model.memories, todayEvents, desktopActive, now())
        QuietDaisyCard(petals, onPetal = { p -> p.route?.let(nav::go) })
        Spacer(Modifier.height(12.dp))
        BriefingCard(Brain.briefing(model, todayEvents), onNoEngine = { nav.snack = "这台设备没有可用的语音引擎，看文字版吧" })
        Spacer(Modifier.height(18.dp))

        // Desktop card
        MqCard(tone = if (mq.dark) mq.surfaceAlt else mq.accentSoft) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Box(Modifier.size(44.dp).clip(RoundedCornerShape(14.dp)).background(mq.accent.copy(alpha = 0.16f)), contentAlignment = Alignment.Center) { Icon(Icons.Rounded.DesktopWindows, null, Modifier.size(22.dp), tint = mq.accent) }
                Spacer(Modifier.width(12.dp))
                Column(Modifier.weight(1f)) {
                    Text(if (model.desktop.paired) "桌面 · ${model.desktop.progress?.state ?: "等待任务"}" else "桌面端", style = MaterialTheme.typography.titleMedium, color = mq.text)
                    Text(if (model.desktop.paired) model.desktop.progressText() else "配对后在这里看任务进度，手机和电脑一起用。", style = MaterialTheme.typography.bodySmall, color = mq.textSoft, maxLines = 2)
                }
                if (model.desktop.paired) {
                    val pct = model.desktop.progress?.percent?.let { it / 100f }
                    if (pct != null) ProgressRing(pct, 46.dp) else Box(Modifier.size(46.dp), contentAlignment = Alignment.Center) { Icon(Icons.Rounded.Refresh, null, Modifier.size(22.dp), tint = mq.accent) }
                }
            }
            Spacer(Modifier.height(14.dp))
            Row {
                if (model.desktop.paired) {
                    GhostButton("刷新进度", { scope.launch { model.desktop.refresh() } }, Modifier.weight(1f), icon = Icons.Rounded.Refresh)
                    Spacer(Modifier.width(10.dp))
                    GhostButton("详情", { nav.go(Route.Pairing) }, Modifier.weight(1f))
                } else GhostButton("去配对", { nav.go(Route.Pairing) }, Modifier.weight(1f), icon = Icons.Rounded.Link)
            }
            if (model.desktop.notice.isNotEmpty()) { Spacer(Modifier.height(10.dp)); Text(model.desktop.notice, style = MaterialTheme.typography.bodySmall, color = Strike) }
        }
        Spacer(Modifier.height(18.dp))

        // Quick actions
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            QuickAction(Icons.Rounded.AddTask, "新建任务", Modifier.weight(1f)) { quickTask = true }
            QuickAction(Icons.Rounded.EditNote, "记一条", Modifier.weight(1f)) { quickMemory = true }
            QuickAction(Icons.Rounded.FactCheck, "加证据", Modifier.weight(1f)) { nav.go(Route.Evidence) }
            QuickAction(Icons.Rounded.Forum, "新会话", Modifier.weight(1f)) { model.newSession("与 ${model.assistantName} 的对话"); nav.go(Route.Chat) }
        }
        Spacer(Modifier.height(26.dp))

        SectionLabel("今天") {
            if (openTasks.isNotEmpty()) Text("全部", style = MaterialTheme.typography.labelSmall, color = mq.accent, modifier = Modifier.clickableNoRipple { nav.go(Route.Tasks) })
        }
        Spacer(Modifier.height(8.dp))
        if (openTasks.isEmpty()) {
            MqCard { Text("还没有任务。点「新建任务」，或者直接在会话里说「提醒我明天交稿」。", style = MaterialTheme.typography.bodySmall, color = mq.textSoft) }
        } else {
            openTasks.take(4).forEach { t -> TaskRow(t) { nav.go(Route.TaskDetail(t.id)) }; Spacer(Modifier.height(8.dp)) }
        }
        Spacer(Modifier.height(18.dp))

        if (checkCount > 0) {
            SectionLabel("待核验 · $checkCount") { Text("去核验", style = MaterialTheme.typography.labelSmall, color = Strike, modifier = Modifier.clickableNoRipple { nav.go(Route.Evidence) }) }
            Spacer(Modifier.height(8.dp))
            model.evidence.filter { it.trust == Trust.CHECK }.take(2).forEach { e ->
                MqCard(tone = mq.surfaceAlt, onClick = { nav.go(Route.Evidence) }) {
                    Text(e.title, style = MaterialTheme.typography.titleSmall, color = mq.text, maxLines = 2)
                    Spacer(Modifier.height(4.dp))
                    Row(verticalAlignment = Alignment.CenterVertically) { Tag(e.kind); Spacer(Modifier.width(8.dp)); StatusChip(Trust.CHECK, Strike) }
                }
                Spacer(Modifier.height(8.dp))
            }
        }

        SectionLabel("日程")
        Spacer(Modifier.height(8.dp))
        if (!calendarOk) {
            MqCard(tone = mq.surfaceAlt, onClick = { nav.go(Route.Life) }) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Icon(Icons.Rounded.CalendarMonth, null, Modifier.size(20.dp), tint = mq.accent)
                    Spacer(Modifier.width(12.dp))
                    Text("授权日历后，这里显示今天的安排。", style = MaterialTheme.typography.bodySmall, color = mq.textSoft)
                }
            }
        } else if (events.isEmpty()) MqCard(tone = mq.surfaceAlt) { Text("接下来三天没有日程。", style = MaterialTheme.typography.bodySmall, color = mq.textSoft) }
        else events.take(3).forEach { e ->
            MqCard(tone = mq.surfaceAlt, padding = 14.dp) {
                Text(fmtTime(e.begin, "MM月dd日 HH:mm") + (if (!e.location.isNullOrBlank()) " · " + e.location else ""), style = MaterialTheme.typography.labelSmall, color = mq.accent)
                Spacer(Modifier.height(4.dp)); Text(e.title, style = MaterialTheme.typography.bodyMedium, color = mq.text)
            }
            Spacer(Modifier.height(8.dp))
        }
        Spacer(Modifier.height(18.dp))

        if (model.memories.isNotEmpty()) {
            SectionLabel("最近记住的") { Text("全部", style = MaterialTheme.typography.labelSmall, color = mq.accent, modifier = Modifier.clickableNoRipple { nav.go(Route.Memory) }) }
            Spacer(Modifier.height(8.dp))
            model.memories.take(2).forEach { m ->
                MqCard(tone = mq.surfaceAlt, onClick = { nav.go(Route.Memory) }) {
                    Text(m.text, style = MaterialTheme.typography.bodyMedium, color = mq.text, maxLines = 3)
                    Spacer(Modifier.height(6.dp)); Row { Tag(m.tag); Spacer(Modifier.width(8.dp)); Text(fmtTime(m.created, "MM月dd日"), style = MaterialTheme.typography.labelSmall, color = mq.textFaint) }
                }
                Spacer(Modifier.height(8.dp))
            }
        }
        Spacer(Modifier.height(32.dp))
    }
    if (quickTask) TaskEditorSheet(model, null) { quickTask = false }
    if (quickMemory) MemoryEditorSheet(model, null) { quickMemory = false }
}

@Composable
fun QuickAction(icon: androidx.compose.ui.graphics.vector.ImageVector, label: String, modifier: Modifier = Modifier, onClick: () -> Unit) {
    val mq = LocalMq.current
    Column(modifier.clip(RoundedCornerShape(18.dp)).background(mq.surface).border(1.dp, mq.line, RoundedCornerShape(18.dp)).clickableNoRipple(onClick).padding(vertical = 14.dp), horizontalAlignment = Alignment.CenterHorizontally) {
        Icon(icon, null, Modifier.size(22.dp), tint = mq.accent)
        Spacer(Modifier.height(8.dp))
        Text(label, style = MaterialTheme.typography.labelSmall, color = mq.text)
    }
}

@Composable
fun TaskRow(t: app.marguerite.phone.Task, onClick: () -> Unit) {
    val mq = LocalMq.current
    val overdue = t.due > 0 && t.due < now() && t.status != Status.DONE
    MqCard(onClick = onClick, padding = 14.dp) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Box(Modifier.size(10.dp).clip(RoundedCornerShape(3.dp)).background(statusColor(t.status)))
            Spacer(Modifier.width(12.dp))
            Column(Modifier.weight(1f)) {
                Text(t.title, style = MaterialTheme.typography.titleSmall, color = mq.text, maxLines = 2)
                Spacer(Modifier.height(4.dp))
                Row(verticalAlignment = Alignment.CenterVertically) {
                    if (t.project.isNotBlank()) { Tag(t.project); Spacer(Modifier.width(8.dp)) }
                    if (t.due > 0) { Icon(Icons.Rounded.Schedule, null, Modifier.size(14.dp), tint = if (overdue) Red else mq.textFaint); Spacer(Modifier.width(3.dp)); Text(fmtTime(t.due), style = MaterialTheme.typography.labelSmall, color = if (overdue) Red else mq.textSoft); Spacer(Modifier.width(8.dp)) }
                    if (t.steps.isNotEmpty()) Text("${t.steps.count { it.done }}/${t.steps.size}", style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
                }
            }
            Spacer(Modifier.width(8.dp)); StatusChip(t.status, statusColor(t.status))
        }
    }
}
