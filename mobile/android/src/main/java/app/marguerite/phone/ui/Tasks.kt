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
import androidx.compose.material.icons.rounded.ExpandLess
import androidx.compose.material.icons.rounded.ExpandMore
import androidx.compose.material.icons.rounded.Notifications
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material.icons.rounded.Schedule
import androidx.compose.material.icons.rounded.SendToMobile
import androidx.compose.material.icons.rounded.Visibility
import androidx.compose.material.icons.rounded.Warning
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
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.unit.dp
import app.marguerite.phone.AppModel
import app.marguerite.phone.ChatFailureView
import app.marguerite.phone.DesktopRead
import app.marguerite.phone.DesktopSessionDetail
import app.marguerite.phone.DesktopSessionRow
import app.marguerite.phone.MallowGrowth
import app.marguerite.phone.Reminders
import app.marguerite.phone.RpcPhase
import app.marguerite.phone.Status
import app.marguerite.phone.Step
import app.marguerite.phone.Task
import app.marguerite.phone.Trust
import app.marguerite.phone.chatFailureView
import app.marguerite.phone.desktopCountText
import app.marguerite.phone.desktopDeliveryLabel
import app.marguerite.phone.desktopReceiptTerminalLabel
import app.marguerite.phone.desktopRunStatusLabel
import app.marguerite.phone.desktopSessionRowLine
import app.marguerite.phone.desktopSessionStateLine
import app.marguerite.phone.desktopSessionsSyncLine
import app.marguerite.phone.desktopSessionsVisible
import app.marguerite.phone.desktopText
import app.marguerite.phone.desktopTimeText
import app.marguerite.phone.desktopVerificationLabel
import app.marguerite.phone.detail
import app.marguerite.phone.fmtDate
import app.marguerite.phone.fmtTime
import app.marguerite.phone.label
import app.marguerite.phone.newId
import app.marguerite.phone.now
import kotlinx.coroutines.launch
import java.time.Instant
import java.time.ZoneId

/** 桌面会话分区最多展示的行数；超出部分如实报总数，不假装「只有这么多」。 */
private const val DESKTOP_ROWS_SHOWN = 5

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun TasksScreen(model: AppModel, nav: Navigator) {
    val mq = LocalMq.current
    val context = LocalContext.current
    var filter by remember { mutableStateOf("全部") }
    var adding by remember { mutableStateOf(false) }
    // 模板入口默认收起：不改变任务页既有首屏布局，点开才展开。
    var templatesOpen by remember { mutableStateOf(false) }
    var batchReport by remember { mutableStateOf<BatchReport?>(null) }
    var evidenceTick by remember { mutableStateOf(0) }
    val filters = listOf("全部") + Status.all
    val list = model.tasks.filter { filter == "全部" || it.status == filter }.sortedWith(compareBy({ it.status == Status.DONE }, { it.due <= 0 }, { it.due }))
    Column(Modifier.fillMaxSize()) {
        TopBar("任务", trailing = {
            Row {
                IconButton(onClick = { templatesOpen = !templatesOpen }) {
                    Icon(Icons.Rounded.Schedule, if (templatesOpen) "收起定时任务模板" else "定时任务模板", tint = mq.accent)
                }
                IconButton(onClick = { nav.go(Route.Handoff) }) {
                    Icon(Icons.Rounded.SendToMobile, "交接卡与提醒", tint = mq.accent)
                }
                IconButton(onClick = { adding = true }) { Icon(Icons.Rounded.Add, "新建任务", tint = mq.accent) }
            }
        })
        if (templatesOpen) {
            ReminderTemplatesSection(
                onNotice = { nav.snack = it },
                onChanged = { evidenceTick++ },
            )
            Spacer(Modifier.height(SpaceSm))
        }
        // 定时任务区（视觉调研 2026-12-02 图 5）：带截止日的任务即定时提醒，
        // 如实标「单次」——本机暂无循环任务模型，不假装支持 cron。
        val scheduled = model.tasks.filter { it.due > 0 && it.status != Status.DONE }.sortedBy { it.due }
        if (scheduled.isNotEmpty()) {
            Column(Modifier.fillMaxWidth().padding(horizontal = SpaceLg)) {
                Text("定时任务", style = MaterialTheme.typography.titleSmall, color = mq.text)
                Spacer(Modifier.height(SpaceSm))
                MqCard(padding = 14.dp) {
                    scheduled.take(5).forEach { t ->
                        Row(Modifier.fillMaxWidth().padding(vertical = SpaceXsPlus), verticalAlignment = Alignment.CenterVertically) {
                            Icon(Icons.Rounded.Schedule, null, Modifier.size(16.dp), tint = mq.textFaint)
                            Spacer(Modifier.width(SpaceSm))
                            Text(t.title, style = MaterialTheme.typography.bodyMedium, color = mq.text, modifier = Modifier.weight(1f), maxLines = 1)
                            Spacer(Modifier.width(SpaceSm))
                            Text(fmtTime(t.due, "M/d HH:mm"), style = MaterialTheme.typography.labelMedium, color = mq.textFaint)
                        }
                    }
                }
                Spacer(Modifier.height(SpaceSm))
                // 批量排本机提醒：逐项给结果，部分失败时成功的项保留，失败项带真实原因。
                GhostButton(
                    "批量排本机提醒（${scheduled.size} 条）",
                    {
                        val report = armTaskReminders(context, scheduled, model.notifications)
                        report.succeeded.forEach { ok ->
                            model.tasks.firstOrNull { it.id == ok.id }?.let { t -> model.updateTask(t.copy(reminded = true)) }
                        }
                        batchReport = report
                        evidenceTick++
                        nav.snack = report.summaryLine()
                    },
                    Modifier.fillMaxWidth(),
                    icon = Icons.Rounded.Notifications,
                )
                batchReport?.let {
                    Spacer(Modifier.height(SpaceSm))
                    BatchReportCard(it)
                }
                Spacer(Modifier.height(SpaceMd))
            }
        }
        // 为你推荐（规则驱动，读真实状态；点 + 建一条对应任务）。
        val recs = buildList {
            if (model.tasks.any { it.status != Status.DONE }) add(Triple("每日优先事项简报", "从待办里整理最重要的几件，早上推给你。", "每日优先事项简报"))
            if (model.evidence.any { it.trust == Trust.CHECK }) add(Triple("待核验证据检查", "找出仍待核验的证据，逐条确认或补材料。", "待核验证据检查"))
            if (model.memories.any { it.tag == "灵感" }) add(Triple("灵感变任务", "把还没落地的灵感挑一条变成任务。", "灵感变任务"))
        }
        if (recs.isNotEmpty()) {
            Column(Modifier.fillMaxWidth().padding(horizontal = SpaceLg)) {
                Text("为你推荐", style = MaterialTheme.typography.titleSmall, color = mq.text)
                Spacer(Modifier.height(SpaceSm))
                recs.forEach { (title, desc, taskTitle) ->
                    MqCard(tone = mq.surfaceAlt, padding = 14.dp) {
                        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                            Column(Modifier.weight(1f)) {
                                Text(title, style = MaterialTheme.typography.bodyMedium, color = mq.text)
                                Spacer(Modifier.height(SpaceHairline))
                                Text(desc, style = MaterialTheme.typography.labelMedium, color = mq.textFaint)
                            }
                            IconButton(onClick = {
                                model.addTask(Task(newId(), taskTitle, "", Status.TODO, 0, emptyList(), "来自推荐", now()))
                                nav.snack = "已建任务：$taskTitle"
                            }) { Icon(Icons.Rounded.Add, "添加", tint = mq.accent) }
                        }
                    }
                    Spacer(Modifier.height(SpaceSm))
                }
                Spacer(Modifier.height(SpaceXsPlus))
            }
        }
        // 执行结果一览：未知单独成桶，不补 0、不并入完成或失败。
        val states = remember(model.tasks, evidenceTick) {
            model.tasks.map { t -> taskExecutionState(t, taskExecutionEvidence(context, t), now()) }
        }
        Text(
            executionOverviewLine(states),
            style = MaterialTheme.typography.labelSmall,
            color = mq.textFaint,
            modifier = Modifier.fillMaxWidth().padding(horizontal = SpaceLg),
        )
        Spacer(Modifier.height(SpaceSm))
        Row(Modifier.fillMaxWidth().testTag("task-status-filters").padding(horizontal = SpaceLg).horizontalScrollRow(), horizontalArrangement = Arrangement.spacedBy(SpaceSm)) {
            filters.forEach { f ->
                val on = f == filter
                val count = if (f == "全部") model.tasks.size else model.tasks.count { it.status == f }
                FilterChip(
                    selected = on, onClick = { filter = f }, label = { Text("$f $count", style = MaterialTheme.typography.labelMedium) },
                    colors = FilterChipDefaults.filterChipColors(containerColor = mq.surface, labelColor = mq.textSoft, selectedContainerColor = mq.accent, selectedLabelColor = mq.onAccent)
                )
            }
        }
        Spacer(Modifier.height(SpaceSmPlus))
        if (list.isEmpty()) {
            EmptyState(Icons.Rounded.Check, if (filter == "全部") "还没有任务" else "没有「$filter」的任务", "在会话里说「提醒我…」，或者点右上角新建。", Modifier.padding(top = SpaceXxl), action = { GhostButton("新建任务", { adding = true }, icon = Icons.Rounded.Add) })
            // 本机任务为空时桌面会话分区仍然可达（否则这台机器上永远看不到它）。
            DesktopSessionsSection(model, nav)
            DesktopCronSection(model, nav)
        } else LazyColumn(Modifier.fillMaxSize(), contentPadding = androidx.compose.foundation.layout.PaddingValues(start = SpaceLg, end = SpaceLg, top = SpaceXs, bottom = SpaceXl)) {
            items(list, key = { it.id }) { t ->
                // 每条任务都带本机执行结果：进行中 / 已完成 / 失败（带原因）/ 已跳过 / 待你确认 / 未知。
                val evidence = remember(t, evidenceTick) { taskExecutionEvidence(context, t) }
                Column(Modifier.fillMaxWidth()) {
                    TaskRow(t) { nav.go(Route.TaskDetail(t.id)) }
                    Spacer(Modifier.height(SpaceXs))
                    ExecutionStateLine(taskExecutionState(t, evidence, now()))
                }
                Spacer(Modifier.height(SpaceSm))
            }
            // 桌面会话分区挂在任务列表**末尾**：不改动本机任务行的位置与列表高度
            // （放在列表上方会把本机任务行挤出视口，任务页的既有可达性用例会红）。
            item { DesktopSessionsSection(model, nav) }
            // 桌面定时任务（只读）同样挂在末尾：只发 cron.list / cron.runs 两条 Observe 方法。
            item { DesktopCronSection(model, nav) }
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
        Column(Modifier.fillMaxWidth().verticalScroll(rememberScrollState()).padding(horizontal = SpaceXl).padding(bottom = SpaceXxl)) {
            Text(if (existing == null) "新建任务" else "编辑任务", style = MaterialTheme.typography.headlineSmall, color = mq.text)
            Spacer(Modifier.height(SpaceLg))
            MqField(title, { title = it }, label = "标题", placeholder = "要做什么")
            Spacer(Modifier.height(SpaceSmPlus))
            MqField(project, { project = it }, label = "所属项目（可选）", placeholder = "例如：Marguerite 官网")
            Spacer(Modifier.height(SpaceMd))
            Row(horizontalArrangement = Arrangement.spacedBy(SpaceSmPlus)) {
                GhostButton(if (due > 0) fmtTime(due) else "设提醒时间", { pickDateTime(context, due) { due = it } }, Modifier.weight(1f), icon = Icons.Rounded.Schedule)
                if (due > 0) GhostButton("清除", { due = 0 }, Modifier.weight(1f))
            }
            Spacer(Modifier.height(SpaceMd))
            Text("状态", style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
            Spacer(Modifier.height(SpaceXsPlus))
            Row(horizontalArrangement = Arrangement.spacedBy(SpaceSm)) {
                Status.all.forEach { s -> FilterChip(selected = status == s, onClick = { status = s }, label = { Text(s, style = MaterialTheme.typography.labelMedium) }, colors = FilterChipDefaults.filterChipColors(containerColor = mq.surfaceAlt, labelColor = mq.textSoft, selectedContainerColor = mq.accent, selectedLabelColor = mq.onAccent)) }
            }
            Spacer(Modifier.height(SpaceMd))
            Text("步骤", style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
            steps.forEachIndexed { i, s ->
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Text(s.text, style = MaterialTheme.typography.bodyMedium, color = mq.text, modifier = Modifier.weight(1f).padding(vertical = SpaceSm))
                    IconButton(onClick = { steps = steps.filterIndexed { j, _ -> j != i } }) { Icon(Icons.Rounded.Close, "移除", Modifier.size(18.dp), tint = mq.textFaint) }
                }
            }
            Row(verticalAlignment = Alignment.CenterVertically) {
                MqField(stepDraft, { stepDraft = it }, modifier = Modifier.weight(1f), placeholder = "加一个步骤，回车确认", singleLine = true, maxLines = 1)
                Spacer(Modifier.width(SpaceSm))
                IconButton(onClick = { if (stepDraft.isNotBlank()) { steps = steps + Step(stepDraft.trim(), false); stepDraft = "" } }) { Icon(Icons.Rounded.Add, "添加步骤", tint = mq.accent) }
            }
            Spacer(Modifier.height(SpaceSmPlus))
            MqField(note, { note = it }, label = "备注", placeholder = "上下文、链接、依赖", singleLine = false, minLines = 3, maxLines = 6)
            Spacer(Modifier.height(SpaceLg))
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
    Row(Modifier.fillMaxWidth().padding(start = if (onBack == null) SpaceLg else SpaceXsPlus, end = SpaceSmPlus, top = SpaceSmPlus, bottom = SpaceXsPlus), verticalAlignment = Alignment.CenterVertically) {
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
    if (task == null) { Column(Modifier.fillMaxSize()) { TopBar("任务", onBack = { nav.pop() }); EmptyState(Icons.Rounded.Check, "任务不存在", "可能已被删除。", Modifier.padding(top = SpaceXxl)) }; return }
    val t = task
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(horizontal = SpaceLg)) {
        TopBar("任务", subtitle = if (t.project.isNotBlank()) t.project else null, onBack = { nav.pop() }, trailing = { IconButton(onClick = { editing = true }) { Icon(Icons.Rounded.Edit, "编辑", tint = mq.accent) } })
        Spacer(Modifier.height(SpaceXsPlus))
        Row(verticalAlignment = Alignment.CenterVertically) {
            ProgressRing(t.progress, 64.dp)
            Spacer(Modifier.width(SpaceLg))
            Column {
                Text(t.title, style = MaterialTheme.typography.headlineSmall, color = mq.text)
                Spacer(Modifier.height(SpaceXsPlus)); Row { StatusChip(t.status, statusColor(t.status)); Spacer(Modifier.width(SpaceSm)); if (t.due > 0) StatusChip(fmtTime(t.due), if (t.due < now() && t.status != Status.DONE) Red else mq.textSoft) }
            }
        }
        Spacer(Modifier.height(SpaceLg))
        Row(horizontalArrangement = Arrangement.spacedBy(SpaceSmPlus)) {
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
        Spacer(Modifier.height(SpaceXl))
        if (t.steps.isEmpty()) SectionLabel("步骤") else SectionLabel("步骤 · ${t.steps.count { it.done }}/${t.steps.size}")
        Spacer(Modifier.height(SpaceSm))
        if (t.steps.isEmpty()) Text("没有拆步骤。点右上角编辑可以加。", style = MaterialTheme.typography.bodySmall, color = mq.textSoft)
        t.steps.forEachIndexed { i, s ->
            Row(Modifier.fillMaxWidth().clip(RoundedCornerShape(CornerControl)).background(mq.surface).clickableNoRipple { model.updateTask(t.copy(steps = t.steps.mapIndexed { j, x -> if (j == i) x.copy(done = !x.done) else x })) }.padding(horizontal = SpaceMd, vertical = SpaceXs), verticalAlignment = Alignment.CenterVertically) {
                Checkbox(checked = s.done, onCheckedChange = { d -> model.updateTask(t.copy(steps = t.steps.mapIndexed { j, x -> if (j == i) x.copy(done = d) else x })) }, colors = CheckboxDefaults.colors(checkedColor = mq.accent, uncheckedColor = mq.textFaint, checkmarkColor = mq.onAccent))
                Text(s.text, style = MaterialTheme.typography.bodyMedium, color = if (s.done) mq.textFaint else mq.text)
            }
            Spacer(Modifier.height(SpaceXsPlus))
        }
        Spacer(Modifier.height(SpaceMd))
        SectionLabel("备注")
        Spacer(Modifier.height(SpaceSm))
        MqCard(tone = mq.surfaceAlt) { Text(t.note.ifBlank { "—" }, style = MaterialTheme.typography.bodySmall, color = mq.textSoft) }
        Spacer(Modifier.height(SpaceMd))
        SectionLabel("信息")
        Spacer(Modifier.height(SpaceXsPlus))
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
        Spacer(Modifier.height(SpaceXl))
        GhostButton("删除任务", { confirmDelete = true }, Modifier.fillMaxWidth(), icon = Icons.Rounded.Delete, color = Red)
        Spacer(Modifier.height(SpaceXxl))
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

// ---------- 桌面会话 · 只读（桌面网关回读分区） ----------

/**
 * 桌面会话 · 只读：挂在任务页里的独立分区（不新增路由、不新增页面）。
 *
 * 与本机任务严格分开：这里的每一行都来自桌面网关 `sessions.list` 的回执，本机任务仍是下方既有列表。
 * 通道不是 READY 时**一行都不画**，只写真实原因与重试入口（不沿用旧回包）；失败四态
 * （权限不足 / 方法不开放 / 令牌失效 / 网关不可达）由 `chatFailureView` 统一呈现 ——
 * 权限不足绝不清设备凭据、绝不引导重新配对。
 */
@Composable
fun DesktopSessionsSection(model: AppModel, nav: Navigator) {
    val mq = LocalMq.current
    val scope = rememberCoroutineScope()
    val rpc = model.rpc
    var expanded by remember { mutableStateOf(false) }
    var selectedKey by remember { mutableStateOf("") }
    val snapshot = rpc.desktopSessions
    val failure = rpc.desktopSessionsFailure
    val rowsVisible = desktopSessionsVisible(rpc.phase)

    Column(Modifier.fillMaxWidth().padding(horizontal = SpaceLg)) {
        MqCard(tone = mq.surfaceAlt, padding = 14.dp) {
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                Column(Modifier.weight(1f)) {
                    Text("桌面会话 · 只读", style = MaterialTheme.typography.titleSmall, color = mq.text)
                    Spacer(Modifier.height(SpaceHairline))
                    Text(
                        "回读桌面网关的会话与终态，不改动桌面状态；下方仍是本机任务，两者无关。",
                        style = MaterialTheme.typography.labelMedium, color = mq.textFaint,
                    )
                }
                IconButton(onClick = { expanded = !expanded }) {
                    Icon(
                        if (expanded) Icons.Rounded.ExpandLess else Icons.Rounded.ExpandMore,
                        if (expanded) "收起桌面会话" else "展开桌面会话",
                        tint = mq.accent,
                    )
                }
            }
            if (expanded) {
                Spacer(Modifier.height(SpaceSmPlus))
                Text(
                    desktopSessionsSyncLine(rpc.phase, snapshot, rpc.desktopSessionsLastSuccess),
                    style = MaterialTheme.typography.labelSmall, color = mq.textFaint,
                )
                Spacer(Modifier.height(SpaceSm))
                GhostButton(
                    if (snapshot == null) "读取桌面会话" else "重新读取",
                    { selectedKey = ""; scope.launch { rpc.refreshDesktopSessions() } },
                    Modifier.fillMaxWidth(),
                    icon = Icons.Rounded.Refresh,
                    enabled = !rpc.desktopSessionsBusy,
                )
                Spacer(Modifier.height(SpaceSmPlus))
                if (rpc.desktopSessionsBusy) {
                    BusyRow("正在读取 sessions.list…")
                    Spacer(Modifier.height(SpaceSm))
                }
                if (!rowsVisible) {
                    // 通道没就绪：一行都不画（不沿用旧回包），只写真实原因 + 重试入口。
                    DesktopSessionsBlocked(
                        reason = rpc.statusText.ifEmpty { rpc.phase.detail() },
                        phase = rpc.phase,
                        plan = ErrorGuidanceActions.planForBlocked(rpc.lastContractError, model.desktop.credentialPresent),
                        onRetry = { scope.launch { rpc.refreshDesktopSessions() } },
                        onPair = { nav.go(Route.Pairing) },
                    )
                } else {
                    if (failure != null) {
                        DesktopFailureCard(
                            view = chatFailureView(failure.code, failure.message, false, rpc.desktopSessionsLastSuccess),
                            plan = ErrorGuidanceActions.planForGatewayCode(failure.code),
                            onRetry = { scope.launch { rpc.refreshDesktopSessions() } },
                            onRepair = { nav.go(Route.Pairing) },
                        )
                        Spacer(Modifier.height(SpaceSm))
                    }
                    when {
                        snapshot == null -> if (failure == null && !rpc.desktopSessionsBusy) {
                            Text("尚未读取桌面会话；点上方按钮取得回执。", style = MaterialTheme.typography.bodySmall, color = mq.textSoft)
                        }
                        !snapshot.shapeKnown -> Text(
                            "桌面回包里没有可识别的 sessions 数组（形状未知），未渲染任何行。" + snapshot.error,
                            style = MaterialTheme.typography.bodySmall, color = mq.textSoft,
                        )
                        snapshot.rows.isEmpty() -> Text(
                            if (snapshot.payloadOk == false) "桌面会话库读取失败：${snapshot.error.ifBlank { "桌面未给出原因" }}；本次没有可显示的会话。"
                            else "桌面没有会话（本次回执的 sessions 数组为空）。",
                            style = MaterialTheme.typography.bodySmall, color = mq.textSoft,
                        )
                        else -> {
                            snapshot.rows.take(DESKTOP_ROWS_SHOWN).forEach { row ->
                                DesktopSessionRowCard(row, selected = row.key == selectedKey) {
                                    val next = if (selectedKey == row.key) "" else row.key
                                    selectedKey = next
                                    if (next.isNotEmpty()) scope.launch { rpc.loadDesktopSessionDetail(next) }
                                }
                                Spacer(Modifier.height(SpaceSm))
                            }
                            if (snapshot.rows.size > DESKTOP_ROWS_SHOWN) {
                                Text(
                                    "仅显示最近 $DESKTOP_ROWS_SHOWN 条；桌面本次共回执 ${snapshot.rows.size} 条。",
                                    style = MaterialTheme.typography.labelSmall, color = mq.textFaint,
                                )
                                Spacer(Modifier.height(SpaceXsPlus))
                            }
                            if (snapshot.unparsedRows > 0) {
                                Text(
                                    "另有 ${snapshot.unparsedRows} 行无法识别（形状未知），未渲染。",
                                    style = MaterialTheme.typography.labelSmall, color = mq.textFaint,
                                )
                                Spacer(Modifier.height(SpaceXsPlus))
                            }
                        }
                    }
                    if (selectedKey.isNotEmpty()) {
                        val detail = rpc.desktopDetail
                        when {
                            snapshot == null || snapshot.rows.none { it.key == selectedKey } -> Text(
                                "选中的会话已不在本次回执里，详情不再显示。",
                                style = MaterialTheme.typography.bodySmall, color = mq.textSoft,
                            )
                            rpc.desktopDetailBusy -> BusyRow("正在读取 sessions.get / sessions.timeline / task.receipt…")
                            detail != null && detail.key == selectedKey -> DesktopSessionDetailPanel(detail, rpc.desktopSessionsLastSuccess)
                            else -> Text("尚未读取该会话的详情。", style = MaterialTheme.typography.bodySmall, color = mq.textSoft)
                        }
                    }
                }
            }
        }
        Spacer(Modifier.height(SpaceMd))
    }
}

/** 本分区真的能执行的错误动作入口（其余只给如实说明，不画按钮）。 */
private val DESKTOP_ERROR_ENTRIES: Set<ErrorActionEntry> = setOf(
    ErrorActionEntry.OPEN_PAIRING,
    ErrorActionEntry.OPEN_GATEWAY_ADDRESS,
)

/** 通道没就绪时的说明卡：一行会话都不画，只有真实原因 + 重试入口；补救入口由契约 guidance 决定。 */
@Composable
private fun DesktopSessionsBlocked(reason: String, phase: RpcPhase, plan: ErrorActionPlan, onRetry: () -> Unit, onPair: () -> Unit) {
    val mq = LocalMq.current
    MqCard(tone = mq.surfaceAlt, padding = 12.dp) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Icon(Icons.Rounded.Warning, null, Modifier.size(18.dp), tint = if (phase == RpcPhase.RPC_UNAUTHORIZED) Amber else Red)
            Spacer(Modifier.width(SpaceSm))
            Text("桌面会话未接通 · " + phase.label(), style = MaterialTheme.typography.titleSmall, color = mq.text)
        }
        Spacer(Modifier.height(SpaceXsPlus))
        Text(reason, style = MaterialTheme.typography.bodySmall, color = mq.textSoft)
        Spacer(Modifier.height(SpaceSm))
        // 权限不足 / 方法不开放 / 网关不可达都不得引导重新配对：只有凭据失效的 guidance 才给这个入口。
        ErrorActionRow(
            plan = plan,
            supported = DESKTOP_ERROR_ENTRIES,
            onEntry = { entry ->
                when (entry) {
                    ErrorActionEntry.OPEN_PAIRING, ErrorActionEntry.OPEN_GATEWAY_ADDRESS -> onPair()
                    else -> {}
                }
            },
        )
        Spacer(Modifier.height(SpaceSm))
        GhostButton("重试", onRetry, Modifier.fillMaxWidth(), icon = Icons.Rounded.Refresh)
    }
}

/** 读取失败卡：四态文案来自 `chatFailureView`；动作入口来自契约 guidance（只有凭据失效才给重新配对）。 */
@Composable
private fun DesktopFailureCard(view: ChatFailureView, plan: ErrorActionPlan, onRetry: () -> Unit, onRepair: () -> Unit) {
    val mq = LocalMq.current
    MqCard(tone = mq.surfaceAlt, padding = 12.dp) {
        Text(view.title, style = MaterialTheme.typography.titleSmall, color = mq.text)
        Spacer(Modifier.height(SpaceXs))
        Text(view.body, style = MaterialTheme.typography.bodySmall, color = mq.textSoft)
        Spacer(Modifier.height(SpaceSm))
        ErrorActionRow(
            plan = plan,
            supported = DESKTOP_ERROR_ENTRIES,
            onEntry = { entry ->
                when (entry) {
                    ErrorActionEntry.OPEN_PAIRING, ErrorActionEntry.OPEN_GATEWAY_ADDRESS -> onRepair()
                    else -> {}
                }
            },
        )
        Spacer(Modifier.height(SpaceSm))
        GhostButton("重试", onRetry, Modifier.fillMaxWidth(), icon = Icons.Rounded.Refresh)
    }
}

@Composable
private fun DesktopSessionRowCard(row: DesktopSessionRow, selected: Boolean, onClick: () -> Unit) {
    val mq = LocalMq.current
    MqCard(tone = if (selected) mq.surface else mq.surfaceAlt, padding = 12.dp, onClick = onClick) {
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.Top) {
            Column(Modifier.weight(1f)) {
                Text(desktopText(row.title, "未知（桌面未上报标题）"), style = MaterialTheme.typography.titleSmall, color = mq.text, maxLines = 1)
                Spacer(Modifier.height(SpaceHairline))
                Text(row.key, style = MaterialTheme.typography.labelSmall, color = mq.textFaint, maxLines = 1)
                Spacer(Modifier.height(SpaceXs))
                Text(desktopSessionRowLine(row), style = MaterialTheme.typography.labelSmall, color = mq.textSoft)
                Text(desktopSessionStateLine(row), style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
            }
            Spacer(Modifier.width(SpaceSm))
            Tag("桌面 · 只读")
        }
    }
}

/** 单个会话详情：三个来源各自如实报状态（读到 / 真实失败 / 没发出去 / 未读），互不掩盖。 */
@Composable
private fun DesktopSessionDetailPanel(detail: DesktopSessionDetail, lastSuccessAtMs: Long) {
    val mq = LocalMq.current
    Column(Modifier.fillMaxWidth()) {
        SectionLabel("会话详情 · 桌面回读（只读）")
        Spacer(Modifier.height(SpaceXsPlus))
        val meta = detail.meta
        DesktopSourceBlock("元信息 · sessions.get", meta, lastSuccessAtMs) {
            if (meta is DesktopRead.Ok) {
                val m = meta.value
                KeyValueRow("标题", desktopText(m.title, "未知（桌面未上报）"))
                KeyValueRow("会话键", m.key)
                KeyValueRow("来源面", desktopText(m.surface))
                KeyValueRow("消息数", desktopCountText(m.messageCount))
                KeyValueRow("创建", desktopTimeText(m.createdAtMs))
                KeyValueRow("更新", desktopTimeText(m.updatedAtMs))
                KeyValueRow("运行态", desktopRunStatusLabel(m.runStatus))
                KeyValueRow("项目路径", desktopText(m.projectPath))
            }
        }
        val timeline = detail.timeline
        DesktopSourceBlock("执行时间轴 · sessions.timeline", timeline, lastSuccessAtMs) {
            if (timeline is DesktopRead.Ok) {
                val t = timeline.value
                KeyValueRow("事件数（全会话）", desktopCountText(t.totalEvents))
                KeyValueRow("本次返回", desktopCountText(t.scopeReturned))
                KeyValueRow("是否为空", when (t.empty) { true -> "是（桌面未记录任何事件）"; false -> "否"; null -> "未知" })
                KeyValueRow(
                    "重跑能力",
                    when (t.rerun) {
                        true -> "可用"
                        false -> "不可用（" + desktopText(t.rerunReason, "桌面未给出原因") + "）"
                        null -> "未知"
                    },
                )
                KeyValueRow("事件来源", desktopText(t.busSource))
                t.events.take(8).forEach { e ->
                    Text(
                        desktopTimeText(e.tsMs) + " · " + desktopText(e.kind) + " · " + desktopText(e.status) + " · " + desktopText(e.label),
                        style = MaterialTheme.typography.labelSmall, color = mq.textSoft,
                    )
                }
            }
        }
        val receipt = detail.receipt
        DesktopSourceBlock("交付回执 · task.receipt", receipt, lastSuccessAtMs) {
            if (receipt is DesktopRead.Ok) {
                val r = receipt.value
                KeyValueRow("终态", desktopReceiptTerminalLabel(r.terminalStatus))
                KeyValueRow("交付", desktopDeliveryLabel(r.deliveryStatus))
                KeyValueRow(
                    "验证",
                    desktopVerificationLabel(r.verificationStatus) + "（通过 " + desktopCountText(r.passedChecks) + " / 共 " + desktopCountText(r.totalChecks) + "）",
                )
                KeyValueRow(
                    "时间窗",
                    when (r.scopeDegraded) {
                        true -> "未提供时间窗（按整个会话聚合）"
                        false -> "按回合时间窗"
                        null -> "未知"
                    },
                )
                KeyValueRow("工具调用", desktopCountText(r.counts?.toolCalls))
                KeyValueRow("工具失败", desktopCountText(r.counts?.toolFailures))
                KeyValueRow("工具结果未知", desktopCountText(r.counts?.toolUnknown))
                KeyValueRow("文件改动", desktopCountText(r.counts?.changes))
                KeyValueRow("产物", desktopCountText(r.counts?.artifacts))
                KeyValueRow(
                    "未证实项",
                    when (val u = r.unattested) {
                        null -> "未知（桌面未上报）"
                        else -> if (u.isEmpty()) "无" else u.joinToString("、")
                    },
                )
            }
        }
    }
}

@Composable
private fun DesktopSourceBlock(title: String, state: DesktopRead<*>, lastSuccessAtMs: Long, content: @Composable () -> Unit) {
    val mq = LocalMq.current
    MqCard(tone = mq.surfaceAlt, padding = 12.dp) {
        Text(title, style = MaterialTheme.typography.titleSmall, color = mq.text)
        Spacer(Modifier.height(SpaceXsPlus))
        when (state) {
            is DesktopRead.Ok<*> -> content()
            is DesktopRead.Pending -> Text("未读取。", style = MaterialTheme.typography.bodySmall, color = mq.textSoft)
            is DesktopRead.Skipped -> Text("未读取：" + state.reason, style = MaterialTheme.typography.bodySmall, color = mq.textSoft)
            is DesktopRead.Failed -> {
                val view = chatFailureView(state.code, state.message, false, lastSuccessAtMs)
                Text(view.title, style = MaterialTheme.typography.labelMedium, color = mq.text)
                Spacer(Modifier.height(SpaceHairline))
                Text(view.body, style = MaterialTheme.typography.bodySmall, color = mq.textSoft)
            }
        }
    }
    Spacer(Modifier.height(SpaceSm))
}
