package app.marguerite.phone.ui

import android.app.DatePickerDialog
import android.app.TimePickerDialog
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
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.ArrowBack
import androidx.compose.material.icons.automirrored.rounded.ArrowForward
import androidx.compose.material.icons.rounded.Add
import androidx.compose.material.icons.rounded.Check
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.ContentCopy
import androidx.compose.material.icons.rounded.Delete
import androidx.compose.material.icons.rounded.Edit
import androidx.compose.material.icons.rounded.Schedule
import androidx.compose.material.icons.rounded.SendToMobile
import androidx.compose.material3.Checkbox
import androidx.compose.material3.CheckboxDefaults
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilterChip
import androidx.compose.material3.FilterChipDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.foundation.background
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.unit.dp
import app.marguerite.phone.AppModel
import app.marguerite.phone.MallowGrowth
import app.marguerite.phone.Reminders
import app.marguerite.phone.Status
import app.marguerite.phone.Step
import app.marguerite.phone.Task
import app.marguerite.phone.Trust
import app.marguerite.phone.fmtDate
import app.marguerite.phone.fmtTime
import app.marguerite.phone.newId
import app.marguerite.phone.now
import java.time.Instant
import java.time.ZoneId

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun TasksScreen(model: AppModel, nav: Navigator) {
    val mq = LocalMq.current
    var filter by remember { mutableStateOf("全部") }
    var adding by remember { mutableStateOf(false) }
    val filters = listOf("全部") + Status.all
    val list = model.tasks.filter { filter == "全部" || it.status == filter }.sortedWith(compareBy({ it.status == Status.DONE }, { it.due <= 0 }, { it.due }))
    Column(Modifier.fillMaxSize()) {
        TopBar("任务", trailing = {
            Row {
                IconButton(onClick = { nav.go(Route.Handoff) }) {
                    Icon(Icons.Rounded.SendToMobile, "交接卡与提醒", tint = mq.accent)
                }
                IconButton(onClick = { adding = true }) { Icon(Icons.Rounded.Add, "新建任务", tint = mq.accent) }
            }
        })
        // 定时任务区（视觉调研 2026-12-02 图 5）：带截止日的任务即定时提醒，
        // 如实标「单次」——本机暂无循环任务模型，不假装支持 cron。
        val scheduled = model.tasks.filter { it.due > 0 && it.status != Status.DONE }.sortedBy { it.due }
        if (scheduled.isNotEmpty()) {
            Column(Modifier.fillMaxWidth().padding(horizontal = 20.dp)) {
                Text("定时任务", style = MaterialTheme.typography.titleSmall, color = mq.text)
                Spacer(Modifier.height(8.dp))
                MqCard(padding = 14.dp) {
                    scheduled.take(5).forEach { t ->
                        Row(Modifier.fillMaxWidth().padding(vertical = 6.dp), verticalAlignment = Alignment.CenterVertically) {
                            Icon(Icons.Rounded.Schedule, null, Modifier.size(16.dp), tint = mq.textFaint)
                            Spacer(Modifier.width(8.dp))
                            Text(t.title, style = MaterialTheme.typography.bodyMedium, color = mq.text, modifier = Modifier.weight(1f), maxLines = 1)
                            Spacer(Modifier.width(8.dp))
                            Text(fmtTime(t.due, "M/d HH:mm"), style = MaterialTheme.typography.labelMedium, color = mq.textFaint)
                        }
                    }
                }
                Spacer(Modifier.height(14.dp))
            }
        }
        // 为你推荐（规则驱动，读真实状态；点 + 建一条对应任务）。
        val recs = buildList {
            if (model.tasks.any { it.status != Status.DONE }) add(Triple("每日优先事项简报", "从待办里整理最重要的几件，早上推给你。", "每日优先事项简报"))
            if (model.evidence.any { it.trust == Trust.CHECK }) add(Triple("待核验证据检查", "找出仍待核验的证据，逐条确认或补材料。", "待核验证据检查"))
            if (model.memories.any { it.tag == "灵感" }) add(Triple("灵感变任务", "把还没落地的灵感挑一条变成任务。", "灵感变任务"))
        }
        if (recs.isNotEmpty()) {
            Column(Modifier.fillMaxWidth().padding(horizontal = 20.dp)) {
                Text("为你推荐", style = MaterialTheme.typography.titleSmall, color = mq.text)
                Spacer(Modifier.height(8.dp))
                recs.forEach { (title, desc, taskTitle) ->
                    MqCard(tone = mq.surfaceAlt, padding = 14.dp) {
                        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                            Column(Modifier.weight(1f)) {
                                Text(title, style = MaterialTheme.typography.bodyMedium, color = mq.text)
                                Spacer(Modifier.height(2.dp))
                                Text(desc, style = MaterialTheme.typography.labelMedium, color = mq.textFaint)
                            }
                            IconButton(onClick = {
                                model.addTask(Task(newId(), taskTitle, "", Status.TODO, 0, emptyList(), "来自推荐", now()))
                                nav.snack = "已建任务：$taskTitle"
                            }) { Icon(Icons.Rounded.Add, "添加", tint = mq.accent) }
                        }
                    }
                    Spacer(Modifier.height(8.dp))
                }
                Spacer(Modifier.height(6.dp))
            }
        }
        Row(Modifier.fillMaxWidth().padding(horizontal = 20.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            filters.forEach { f ->
                val on = f == filter
                val count = if (f == "全部") model.tasks.size else model.tasks.count { it.status == f }
                FilterChip(
                    selected = on, onClick = { filter = f }, label = { Text("$f $count", style = MaterialTheme.typography.labelMedium) },
                    colors = FilterChipDefaults.filterChipColors(containerColor = mq.surface, labelColor = mq.textSoft, selectedContainerColor = mq.accent, selectedLabelColor = mq.onAccent)
                )
            }
        }
        Spacer(Modifier.height(10.dp))
        if (list.isEmpty()) EmptyState(Icons.Rounded.Check, if (filter == "全部") "还没有任务" else "没有「$filter」的任务", "在会话里说「提醒我…」，或者点右上角新建。", Modifier.padding(top = 40.dp), action = { GhostButton("新建任务", { adding = true }, icon = Icons.Rounded.Add) })
        else LazyColumn(Modifier.fillMaxSize(), contentPadding = androidx.compose.foundation.layout.PaddingValues(start = 20.dp, end = 20.dp, top = 4.dp, bottom = 24.dp)) {
            items(list, key = { it.id }) { t -> TaskRow(t) { nav.go(Route.TaskDetail(t.id)) }; Spacer(Modifier.height(8.dp)) }
        }
    }
    if (adding) TaskEditorSheet(model, null, onWarn = { nav.snack = it }) { adding = false }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun TaskEditorSheet(model: AppModel, existing: Task?, onWarn: (String) -> Unit = {}, onDismiss: () -> Unit) {
    val mq = LocalMq.current
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var title by remember { mutableStateOf(existing?.title ?: "") }
    var project by remember { mutableStateOf(existing?.project ?: "") }
    var due by remember { mutableStateOf(existing?.due ?: 0L) }
    var note by remember { mutableStateOf(existing?.note ?: "") }
    var steps by remember { mutableStateOf(existing?.steps ?: emptyList()) }
    var stepDraft by remember { mutableStateOf("") }
    var status by remember { mutableStateOf(existing?.status ?: Status.TODO) }
    ModalBottomSheet(onDismissRequest = onDismiss, sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true), containerColor = mq.surface) {
        Column(Modifier.fillMaxWidth().verticalScroll(rememberScrollState()).padding(horizontal = 24.dp).padding(bottom = 40.dp)) {
            Text(if (existing == null) "新建任务" else "编辑任务", style = MaterialTheme.typography.headlineSmall, color = mq.text)
            Spacer(Modifier.height(16.dp))
            MqField(title, { title = it }, label = "标题", placeholder = "要做什么")
            Spacer(Modifier.height(10.dp))
            MqField(project, { project = it }, label = "所属项目（可选）", placeholder = "例如：Marguerite 官网")
            Spacer(Modifier.height(14.dp))
            Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                GhostButton(if (due > 0) fmtTime(due) else "设提醒时间", { pickDateTime(context, due) { due = it } }, Modifier.weight(1f), icon = Icons.Rounded.Schedule)
                if (due > 0) GhostButton("清除", { due = 0 }, Modifier.weight(1f))
            }
            Spacer(Modifier.height(14.dp))
            Text("状态", style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
            Spacer(Modifier.height(6.dp))
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Status.all.forEach { s -> FilterChip(selected = status == s, onClick = { status = s }, label = { Text(s, style = MaterialTheme.typography.labelMedium) }, colors = FilterChipDefaults.filterChipColors(containerColor = mq.surfaceAlt, labelColor = mq.textSoft, selectedContainerColor = mq.accent, selectedLabelColor = mq.onAccent)) }
            }
            Spacer(Modifier.height(14.dp))
            Text("步骤", style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
            steps.forEachIndexed { i, s ->
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Text(s.text, style = MaterialTheme.typography.bodyMedium, color = mq.text, modifier = Modifier.weight(1f).padding(vertical = 8.dp))
                    IconButton(onClick = { steps = steps.filterIndexed { j, _ -> j != i } }) { Icon(Icons.Rounded.Close, "移除", Modifier.size(18.dp), tint = mq.textFaint) }
                }
            }
            Row(verticalAlignment = Alignment.CenterVertically) {
                MqField(stepDraft, { stepDraft = it }, modifier = Modifier.weight(1f), placeholder = "加一个步骤，回车确认", singleLine = true, maxLines = 1)
                Spacer(Modifier.width(8.dp))
                IconButton(onClick = { if (stepDraft.isNotBlank()) { steps = steps + Step(stepDraft.trim(), false); stepDraft = "" } }) { Icon(Icons.Rounded.Add, "添加步骤", tint = mq.accent) }
            }
            Spacer(Modifier.height(10.dp))
            MqField(note, { note = it }, label = "备注", placeholder = "上下文、链接、依赖", singleLine = false, minLines = 3, maxLines = 6)
            Spacer(Modifier.height(18.dp))
            PrimaryButton("保存", {
                val base = (existing ?: Task(newId(), "", "", Status.TODO, 0L, emptyList(), "", now())).copy(title = title.trim(), project = project.trim(), due = due, note = note.trim(), steps = steps, status = status)
                // reminded 只在 AlarmManager 真的接受这次排期后才置真 —— 通知开关关着或系统拒了都不能算「已设提醒」。
                val wantAlarm = due > 0 && status != Status.DONE && model.notifications
                val armed = if (wantAlarm) Reminders.schedule(context, base.id, base.title, due)
                else { if (existing != null) Reminders.cancel(context, base.id); false }
                val t = base.copy(reminded = armed)
                if (existing == null) model.addTask(t) else model.updateTask(t)
                if (due > 0 && status != Status.DONE && !armed) {
                    onWarn(if (!model.notifications) "任务已存，但提醒没排：应用内提醒开关是关的" else "任务已存，但提醒没排上：系统没接受这次排期")
                }
                onDismiss()
            }, enabled = title.isNotBlank())
        }
    }
}

@Composable
fun TopBar(title: String, subtitle: String? = null, onBack: (() -> Unit)? = null, trailing: @Composable () -> Unit = {}) {
    val mq = LocalMq.current
    Row(Modifier.fillMaxWidth().padding(start = if (onBack == null) 20.dp else 6.dp, end = 10.dp, top = 10.dp, bottom = 6.dp), verticalAlignment = Alignment.CenterVertically) {
        if (onBack != null) IconButton(onClick = onBack) { Icon(Icons.AutoMirrored.Rounded.ArrowBack, "返回", tint = mq.text) }
        Column(Modifier.weight(1f)) {
            Text(title, style = MaterialTheme.typography.headlineSmall, color = mq.text)
            if (subtitle != null) Text(subtitle, style = MaterialTheme.typography.bodySmall, color = mq.textSoft, maxLines = 2)
        }
        trailing()
    }
}

fun pickDateTime(context: android.content.Context, current: Long, onPicked: (Long) -> Unit) {
    val z = Instant.ofEpochMilli(if (current > 0) current else now()).atZone(ZoneId.systemDefault())
    DatePickerDialog(context, { _, y, m, d ->
        TimePickerDialog(context, { _, h, min ->
            onPicked(java.time.LocalDate.of(y, m + 1, d).atTime(h, min).atZone(ZoneId.systemDefault()).toInstant().toEpochMilli())
        }, z.hour, z.minute, true).show()
    }, z.year, z.monthValue - 1, z.dayOfMonth).show()
}

@Composable
fun TaskDetailScreen(model: AppModel, nav: Navigator, id: String) {
    val mq = LocalMq.current
    val context = LocalContext.current
    val clipboard = LocalClipboardManager.current
    val task = model.tasks.firstOrNull { it.id == id }
    var editing by remember { mutableStateOf(false) }
    var confirmDelete by remember { mutableStateOf(false) }
    if (task == null) { Column(Modifier.fillMaxSize()) { TopBar("任务", onBack = { nav.pop() }); EmptyState(Icons.Rounded.Check, "任务不存在", "可能已被删除。", Modifier.padding(top = 40.dp)) }; return }
    val t = task
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(horizontal = 20.dp)) {
        TopBar("任务", subtitle = if (t.project.isNotBlank()) t.project else null, onBack = { nav.pop() }, trailing = { IconButton(onClick = { editing = true }) { Icon(Icons.Rounded.Edit, "编辑", tint = mq.accent) } })
        Spacer(Modifier.height(6.dp))
        Row(verticalAlignment = Alignment.CenterVertically) {
            ProgressRing(t.progress, 64.dp)
            Spacer(Modifier.width(16.dp))
            Column {
                Text(t.title, style = MaterialTheme.typography.headlineSmall, color = mq.text)
                Spacer(Modifier.height(6.dp)); Row { StatusChip(t.status, statusColor(t.status)); Spacer(Modifier.width(8.dp)); if (t.due > 0) StatusChip(fmtTime(t.due), if (t.due < now() && t.status != Status.DONE) Red else mq.textSoft) }
            }
        }
        Spacer(Modifier.height(18.dp))
        Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            if (t.status != Status.DONE) PrimaryButton(if (t.status == Status.DOING) "标记完成" else "开始做", {
                model.updateTask(t.copy(status = if (t.status == Status.DOING) Status.DONE else Status.DOING))
                if (t.status == Status.DOING) {
                    Reminders.cancel(context, t.id)
                    // 真实完成任务 → Mallow 养成 +5 亲密度（U57）。
                    MallowGrowth.recordTaskDone(model.prefs)
                }
            }, Modifier.weight(1f), icon = Icons.Rounded.Check)
            GhostButton("交接桌面", {
                clipboard.setText(AnnotatedString("【手机交接 · ${fmtTime(now())}】\n任务：${t.title}\n项目：${t.project.ifBlank { "—" }}\n状态：${t.status}\n步骤：" + (t.steps.joinToString(" / ") { (if (it.done) "☑ " else "☐ ") + it.text }.ifBlank { "—" }) + "\n备注：${t.note.ifBlank { "—" }}"))
                nav.snack = "交接便签已复制，粘贴到桌面端会话即可"
            }, Modifier.weight(1f), icon = Icons.Rounded.ContentCopy)
        }
        Spacer(Modifier.height(22.dp))
        if (t.steps.isEmpty()) SectionLabel("步骤") else SectionLabel("步骤 · ${t.steps.count { it.done }}/${t.steps.size}")
        Spacer(Modifier.height(8.dp))
        if (t.steps.isEmpty()) Text("没有拆步骤。点右上角编辑可以加。", style = MaterialTheme.typography.bodySmall, color = mq.textSoft)
        t.steps.forEachIndexed { i, s ->
            Row(Modifier.fillMaxWidth().clip(RoundedCornerShape(CornerControl)).background(mq.surface).clickableNoRipple { model.updateTask(t.copy(steps = t.steps.mapIndexed { j, x -> if (j == i) x.copy(done = !x.done) else x })) }.padding(horizontal = 12.dp, vertical = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                Checkbox(checked = s.done, onCheckedChange = { d -> model.updateTask(t.copy(steps = t.steps.mapIndexed { j, x -> if (j == i) x.copy(done = d) else x })) }, colors = CheckboxDefaults.colors(checkedColor = mq.accent, uncheckedColor = mq.textFaint, checkmarkColor = mq.onAccent))
                Text(s.text, style = MaterialTheme.typography.bodyMedium, color = if (s.done) mq.textFaint else mq.text)
            }
            Spacer(Modifier.height(6.dp))
        }
        Spacer(Modifier.height(12.dp))
        SectionLabel("备注")
        Spacer(Modifier.height(8.dp))
        MqCard(tone = mq.surfaceAlt) { Text(t.note.ifBlank { "—" }, style = MaterialTheme.typography.bodySmall, color = mq.textSoft) }
        Spacer(Modifier.height(14.dp))
        SectionLabel("信息")
        Spacer(Modifier.height(6.dp))
        KeyValueRow("创建", fmtDate(t.created))
        KeyValueRow(
            "提醒",
            when {
                t.due <= 0 -> "无"
                !model.notifications -> "通知已关闭，到点不会响"
                !t.reminded -> if (t.due <= now()) "排期已过" else "未确认（没拿到系统排期回执）"
                t.due <= now() -> "已触发 ${fmtTime(t.due)}（以通知栏为准）"
                else -> "已排 ${fmtTime(t.due)}"
            },
        )
        Spacer(Modifier.height(24.dp))
        GhostButton("删除任务", { confirmDelete = true }, Modifier.fillMaxWidth(), icon = Icons.Rounded.Delete, color = Red)
        Spacer(Modifier.height(32.dp))
    }
    if (editing) TaskEditorSheet(model, t, onWarn = { nav.snack = it }) { editing = false }
    if (confirmDelete) ConfirmDialog("删除任务", "「${t.title}」及其步骤、备注会一起删除，无法恢复。", onConfirm = { model.removeTask(t.id); Reminders.cancel(context, t.id); nav.pop() }, onDismiss = { confirmDelete = false })
}

@Composable
fun ConfirmDialog(title: String, body: String, onConfirm: () -> Unit, onDismiss: () -> Unit) {
    val mq = LocalMq.current
    androidx.compose.material3.AlertDialog(
        onDismissRequest = onDismiss, containerColor = mq.surface, titleContentColor = mq.text,
        title = { Text(title) }, text = { Text(body, color = mq.textSoft) },
        confirmButton = { androidx.compose.material3.TextButton(onClick = onConfirm) { Text("删除", color = Red) } },
        dismissButton = { androidx.compose.material3.TextButton(onClick = onDismiss) { Text("取消", color = mq.textSoft) } }
    )
}
