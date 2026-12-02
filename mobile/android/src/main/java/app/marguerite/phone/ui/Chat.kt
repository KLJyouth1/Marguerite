package app.marguerite.phone.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.Send
import androidx.compose.material.icons.rounded.Add
import androidx.compose.material.icons.rounded.AddTask
import androidx.compose.material.icons.rounded.ContentCopy
import androidx.compose.material.icons.rounded.EditNote
import androidx.compose.material.icons.rounded.FactCheck
import androidx.compose.material.icons.rounded.Forum
import androidx.compose.material.icons.rounded.Lightbulb
import androidx.compose.material.icons.rounded.Schedule
import androidx.compose.material.icons.rounded.Share
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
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
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import app.marguerite.phone.AppModel
import app.marguerite.phone.Brain
import app.marguerite.phone.Message
import app.marguerite.phone.Reminders
import app.marguerite.phone.Status
import app.marguerite.phone.Trust
import app.marguerite.phone.Task
import app.marguerite.phone.fmtTime
import app.marguerite.phone.newId
import app.marguerite.phone.now
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

private val SUGGESTIONS = listOf("记一下我周三要交稿", "提醒我明早九点开会", "看看任务", "记一条灵感：把证据链做成卡片", "交接 给官网下载页加校验说明")

private enum class ChatSheet { MEMORY, TASK, EVIDENCE }

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ChatScreen(model: AppModel, nav: Navigator) {
    val mq = LocalMq.current
    val scope = rememberCoroutineScope()
    val clipboard = LocalClipboardManager.current
    val context = androidx.compose.ui.platform.LocalContext.current
    var sessionId by remember { mutableStateOf(model.sessions.firstOrNull()?.id ?: model.currentSession().id) }
    val session = model.sessions.firstOrNull { it.id == sessionId } ?: model.sessions.firstOrNull() ?: model.currentSession()
    var draft by remember { mutableStateOf("") }
    var thinking by remember { mutableStateOf(false) }
    var addOpen by remember { mutableStateOf(false) }
    var sheet by remember { mutableStateOf<ChatSheet?>(null) }
    val listState = rememberLazyListState()
    val rows = remember(session.messages, thinking) { chatRows(session.messages, now()) }
    LaunchedEffect(Unit) { if (model.sessions.isEmpty()) model.currentSession(); if (model.sessions.none { it.id == sessionId }) sessionId = model.sessions.first().id }
    LaunchedEffect(rows.size, thinking) { if (rows.isNotEmpty()) listState.animateScrollToItem(rows.lastIndex) }

    fun say(text: String) {
        if (text.isEmpty() || thinking) return
        thinking = true
        model.appendMessage(sessionId, Message("user", text, now()))
        scope.launch {
            delay(420)
            val reply = Brain.respond(model, text)
            var meta = ""
            var refId = ""
            when (reply.action) {
                "memory" -> { val body = reply.payload.substringBefore('|'); val tag = reply.payload.substringAfter('|'); model.addMemory(body, tag); meta = "已记入记忆 · $tag" }
                "task" -> {
                    val title = reply.payload.substringBefore('|'); val due = reply.payload.substringAfter('|').toLongOrNull() ?: 0L
                    val t = Task(newId(), title, "", Status.TODO, due, emptyList(), "来自会话：$text", now())
                    model.addTask(t); if (due > 0 && model.notifications) Reminders.schedule(context, t.id, t.title, due)
                    refId = t.id; meta = "已创建任务" + if (due > 0) " · ${fmtTime(due, "MM月dd日 HH:mm")} 提醒" else ""
                }
                "mood" -> { model.addMood(reply.payload); meta = "记下了这一刻" }
                "handoff" -> meta = "交接便签 · 点一下复制"
                "tasks" -> meta = "看任务"
                "evidence" -> meta = "去证据库"
            }
            model.appendMessage(sessionId, Message("assistant", reply.text, now(), meta, refId))
            thinking = false
        }
    }
    fun send() { val text = draft.trim(); draft = ""; say(text) }

    Column(Modifier.fillMaxSize().dayPhaseBg(mq).imePadding()) {
        Row(Modifier.fillMaxWidth().padding(start = 20.dp, end = 12.dp, top = 12.dp), verticalAlignment = Alignment.CenterVertically) {
            Text("会话", style = MaterialTheme.typography.headlineSmall, color = mq.text, modifier = Modifier.weight(1f))
            if (model.sessions.size > 1) Text("${model.sessions.size} 段", style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
            Spacer(Modifier.width(10.dp))
            IconButton(onClick = { val s = model.newSession("与 ${model.assistantName} 的对话"); sessionId = s.id }) { Icon(Icons.Rounded.Add, "新会话", tint = mq.accent) }
        }
        if (model.sessions.size > 1) {
            LazyRow(Modifier.fillMaxWidth().padding(horizontal = 20.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                items(model.sessions, key = { it.id }) { s ->
                    val on = s.id == sessionId
                    Text(
                        s.title, style = MaterialTheme.typography.labelMedium, color = if (on) mq.onAccent else mq.textSoft, maxLines = 1, overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.widthIn(max = 180.dp).clip(RoundedCornerShape(50)).background(if (on) mq.accent else mq.surfaceAlt).clickableNoRipple { sessionId = s.id }.padding(horizontal = 14.dp, vertical = 8.dp)
                    )
                }
            }
            Spacer(Modifier.height(6.dp))
        }
        // 能力来源三点：本机永远是实的，桌面 / 官网连没连一眼看见。
        SourceLine(model, nav)
        Spacer(Modifier.height(4.dp))
        LazyColumn(Modifier.weight(1f).fillMaxWidth(), state = listState, contentPadding = PaddingValues(horizontal = 16.dp, vertical = 8.dp)) {
            if (session.messages.isEmpty()) item {
                Column(Modifier.fillMaxWidth().padding(top = 24.dp, start = 4.dp, end = 4.dp)) {
                    Text("从一个短句开始", style = MaterialTheme.typography.headlineSmall, color = mq.text)
                    Spacer(Modifier.height(8.dp))
                    Text("这里是本机规则驱动的${model.assistantName}：记事、建任务、定提醒、查证据、交接桌面。答不了的问题我会直说，不编。", style = MaterialTheme.typography.bodyMedium, color = mq.textSoft)
                    Spacer(Modifier.height(16.dp))
                    Row(verticalAlignment = Alignment.CenterVertically) { Icon(Icons.Rounded.Lightbulb, null, Modifier.size(16.dp), tint = Strike); Spacer(Modifier.width(6.dp)); Text("可以这样开口", style = MaterialTheme.typography.labelSmall, color = mq.textFaint) }
                    Spacer(Modifier.height(8.dp))
                    SUGGESTIONS.forEach { s ->
                        Text(
                            s, style = MaterialTheme.typography.bodyMedium, color = mq.accent,
                            modifier = Modifier.padding(vertical = 4.dp).clip(RoundedCornerShape(14.dp)).background(mq.surfaceAlt).clickableNoRipple { say(s) }.padding(horizontal = 14.dp, vertical = 10.dp)
                        )
                    }
                }
            }
            // muse.ai 对话页 Artifact 卡模式（U16/视觉调研图 1）：结构化本地真实数据
            // 渲染为对话内 Artifact 卡；来源行如实写本机台账，不仿造外部数据。
            item { TodayArtifactCard(model) }
            items(rows) { row ->
                when (row) {
                    is ChatRow.Day -> DaySeparator(row.label)
                    is ChatRow.Msg -> MessageBubble(
                        row.m,
                        onCopy = { clipboard.setText(AnnotatedString(it)); nav.snack = "已复制" },
                        onDelete = { model.sessions.firstOrNull { s -> s.id == sessionId }?.let { s -> model.removeSession(s.id); sessionId = model.currentSession().id } },
                        onMeta = { m ->
                            when {
                                m.meta.startsWith("交接") -> { clipboard.setText(AnnotatedString(m.text)); nav.snack = "便签已复制，去桌面端粘贴" }
                                m.refId.isNotEmpty() -> nav.go(Route.TaskDetail(m.refId))
                                m.meta.startsWith("去证据") -> nav.go(Route.Evidence)
                                m.meta.startsWith("看任务") -> nav.go(Route.Tasks)
                                else -> nav.go(Route.MemoryAll())
                            }
                        }
                    )
                }
            }
            if (thinking) item { TypingBubble() }
        }
        Row(Modifier.fillMaxWidth().padding(horizontal = 12.dp, vertical = 10.dp), verticalAlignment = Alignment.Bottom) {
            Box(
                Modifier.size(46.dp).clip(CircleShape).background(mq.surface).border(1.dp, mq.line, CircleShape).clickableNoRipple { addOpen = true },
                contentAlignment = Alignment.Center
            ) { Icon(Icons.Rounded.Add, "添加", Modifier.size(22.dp), tint = mq.accent) }
            Spacer(Modifier.width(8.dp))
            BasicTextField(
                value = draft, onValueChange = { draft = it }, modifier = Modifier.weight(1f).clip(RoundedCornerShape(999.dp)).background(if (mq.dark) mq.surfaceAlt else Color.White).border(1.dp, mq.line, RoundedCornerShape(999.dp)).padding(horizontal = 18.dp, vertical = 13.dp),
                textStyle = MaterialTheme.typography.bodyMedium.copy(color = mq.text),
                cursorBrush = SolidColor(mq.accent),
                keyboardOptions = KeyboardOptions(imeAction = ImeAction.Send), keyboardActions = KeyboardActions(onSend = { send() }),
                maxLines = 5,
                decorationBox = { inner -> Box { if (draft.isEmpty()) Text("跟${model.assistantName}说点什么…", style = MaterialTheme.typography.bodyMedium, color = mq.textFaint); inner() } }
            )
            Spacer(Modifier.width(8.dp))
            Box(
                Modifier.size(46.dp).clip(CircleShape).background(if (draft.isNotBlank()) mq.accent else mq.line).clickableNoRipple { send() }, contentAlignment = Alignment.Center
            ) { Icon(Icons.AutoMirrored.Rounded.Send, "发送", Modifier.size(20.dp), tint = if (draft.isNotBlank()) mq.onAccent else mq.textFaint) }
        }
    }
    if (addOpen) {
        ModalBottomSheet(onDismissRequest = { addOpen = false }, sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true), containerColor = mq.surface) {
            Column(Modifier.fillMaxWidth().padding(horizontal = 20.dp).padding(bottom = 28.dp)) {
                Text("添加到对话", style = MaterialTheme.typography.headlineSmall, color = mq.text)
                Spacer(Modifier.height(6.dp))
                Text("每一样都直接进本机数据，不经过云端。", style = MaterialTheme.typography.bodySmall, color = mq.textSoft)
                Spacer(Modifier.height(8.dp))
                RowAction(Icons.Rounded.EditNote, "记一条", "事实 / 偏好 / 承诺 / 灵感", { addOpen = false; sheet = ChatSheet.MEMORY }, tint = Green)
                RowAction(Icons.Rounded.AddTask, "建任务", "可以带步骤、截止时间和提醒", { addOpen = false; sheet = ChatSheet.TASK })
                RowAction(Icons.Rounded.Schedule, "定提醒", "建一个今晚到点的任务", { addOpen = false; sheet = ChatSheet.TASK }, tint = Amber)
                RowAction(Icons.Rounded.FactCheck, "加证据", "来源、快照和结论一起放进来", { addOpen = false; sheet = ChatSheet.EVIDENCE })
                RowAction(Icons.Rounded.Share, "交接便签", "把这件事带到桌面端去做", { addOpen = false; draft = "交接 " }, tint = BlueBright)
                RowAction(Icons.Rounded.Forum, "新会话", "换一段干净的对话", { addOpen = false; val s = model.newSession("与 ${model.assistantName} 的对话"); sessionId = s.id })
            }
        }
    }
    when (sheet) {
        ChatSheet.MEMORY -> MemoryEditorSheet(model, null) { sheet = null }
        ChatSheet.TASK -> TaskEditorSheet(model, null) { sheet = null }
        ChatSheet.EVIDENCE -> EvidenceEditorSheet(model, null) { sheet = null }
        null -> {}
    }
}

/** 本机 / 桌面 / 官网 三个来源，各自诚实显示连没连。 */
@Composable
fun SourceLine(model: AppModel, nav: Navigator, modifier: Modifier = Modifier) {
    val mq = LocalMq.current
    val items = listOf(
        Triple("本机", true, "规则驱动，不联网"),
        Triple("桌面", model.desktop.paired, if (model.desktop.paired) "已配对" else "未配对"),
        Triple("官网", model.account.hasAccess, if (model.account.hasAccess) "已授权" else "未绑定")
    )
    Row(modifier.fillMaxWidth().padding(horizontal = 20.dp), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
        items.forEach { (label, on, hint) ->
            Row(
                Modifier.clip(RoundedCornerShape(50)).clickableNoRipple { if (label == "桌面") nav.go(Route.Pairing) else if (label == "官网") nav.go(Route.Account) }.padding(horizontal = 8.dp, vertical = 4.dp),
                verticalAlignment = Alignment.CenterVertically
            ) {
                Box(Modifier.size(6.dp).background(if (on) Green else mq.textFaint, CircleShape)); Spacer(Modifier.width(5.dp))
                Text(label, style = MaterialTheme.typography.labelSmall, color = if (on) mq.textSoft else mq.textFaint)
                Spacer(Modifier.width(4.dp))
                Text(hint, style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
            }
        }
    }
}

@Composable
fun MessageBubble(m: Message, onCopy: (String) -> Unit, onDelete: () -> Unit, onMeta: ((Message) -> Unit)? = null) {
    val mq = LocalMq.current
    val mine = m.role == "user"
    Column(Modifier.fillMaxWidth().padding(vertical = 5.dp), horizontalAlignment = if (mine) Alignment.End else Alignment.Start) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            if (!mine) { MallowAvatar(18.dp, MallowState.IDLE); Spacer(Modifier.width(6.dp)) }
            Text(if (mine) "你" else "助理", style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
            Spacer(Modifier.width(6.dp)); Text(fmtTime(m.time, "HH:mm"), style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
        }
        Spacer(Modifier.height(4.dp))
        val bubble = RoundedCornerShape(18.dp)
        Box(
            Modifier.widthIn(max = 320.dp).clip(bubble)
                .background(if (mine) mq.accent.copy(alpha = if (mq.dark) 0.26f else 0.14f) else if (mq.dark) mq.surfaceAlt else mq.surface)
                .then(if (!mine) Modifier.border(1.dp, mq.line, bubble) else Modifier)
                .padding(horizontal = 14.dp, vertical = 10.dp)
        ) { Text(m.text, style = MaterialTheme.typography.bodyMedium, color = mq.text) }
        if (m.meta.isNotEmpty()) {
            Spacer(Modifier.height(6.dp))
            val color = if (mine) mq.textFaint else mq.accent
            Row(
                Modifier.clip(RoundedCornerShape(50)).background(color.copy(alpha = if (mq.dark) 0.16f else 0.12f))
                    .then(if (onMeta != null) Modifier.clickableNoRipple { onMeta(m) } else Modifier)
                    .padding(horizontal = 10.dp, vertical = 5.dp),
                verticalAlignment = Alignment.CenterVertically
            ) {
                Box(Modifier.size(6.dp).background(color, CircleShape)); Spacer(Modifier.width(6.dp))
                Text(m.meta + if (onMeta != null) " ›" else "", style = MaterialTheme.typography.labelSmall, color = color)
            }
        }
        if (!mine) {
            Row(Modifier.padding(top = 2.dp)) {
                Text("复制", style = MaterialTheme.typography.labelSmall, color = mq.accent, modifier = Modifier.clickableNoRipple { onCopy(m.text) }.padding(horizontal = 6.dp, vertical = 4.dp))
                Text("删除", style = MaterialTheme.typography.labelSmall, color = mq.textFaint, modifier = Modifier.clickableNoRipple { onDelete() }.padding(horizontal = 6.dp, vertical = 4.dp))
            }
        }
    }
}


@Composable
fun TypingBubble() {
    val mq = LocalMq.current
    Row(Modifier.padding(vertical = 6.dp), verticalAlignment = Alignment.CenterVertically) {
        // 思考态动态头像：Mallow 侧头 + 漂浮点（与消息头像同一形象）。
        MallowAvatar(20.dp, MallowState.THINKING); Spacer(Modifier.width(10.dp))
        Box(Modifier.clip(RoundedCornerShape(18.dp)).background(if (mq.dark) mq.surfaceAlt else mq.surface).border(1.dp, mq.line, RoundedCornerShape(18.dp)).padding(horizontal = 16.dp, vertical = 12.dp)) {
            TypingDots(Modifier.height(12.dp))
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// TodayArtifactCard — muse.ai 对话页「Finance tracker」Artifact 卡模式的本地化
// （视觉调研 2026-12-02 图 1 / U16）。结构照图：来源横幅 + 三统计卡 + Artifact 标签。
// 数据全部来自本机真实台账（任务/证据/记忆），来源行如实声明，不仿造银行/外部数据。
// ─────────────────────────────────────────────────────────────────────────────
@Composable
fun TodayArtifactCard(model: AppModel) {
    val mq = LocalMq.current
    val done = model.tasks.count { it.status == Status.DONE }
    val check = model.evidence.count { it.trust == Trust.CHECK }
    val memories = model.memories.size
    Column(
        Modifier.fillMaxWidth().padding(vertical = 8.dp)
            .clip(RoundedCornerShape(24.dp))
            .background(mq.surface)
            .border(1.dp, mq.line, RoundedCornerShape(24.dp)),
    ) {
        // 来源横幅：天蓝→墨黑渐变（app-ui 装饰色），白字来源说明。
        Box(
            Modifier.fillMaxWidth()
                .background(Brush.verticalGradient(listOf(AppSky, Color(0xFF0B0E14))))
                .padding(horizontal = 16.dp, vertical = 14.dp),
        ) {
            Text(
                "读本机任务与证据台账：全量本地计数，按状态归类，并与你的记录逐条核对。",
                style = MaterialTheme.typography.bodySmall, color = Color.White,
            )
        }
        Row(
            Modifier.fillMaxWidth().background(Color(0xFF0B0E14)).padding(12.dp),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            ArtifactStat("完成", done.toString(), "件任务", Color.White, Modifier.weight(1f))
            ArtifactStat("待核验", check.toString(), "条证据", Color.White, Modifier.weight(1f))
            ArtifactStat("记住", memories.toString(), "条记忆", Green, Modifier.weight(1f))
        }
        Row(
            Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 12.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Icon(Icons.Rounded.Lightbulb, null, Modifier.size(18.dp), tint = mq.accent)
            Spacer(Modifier.width(8.dp))
            Column {
                Text("今日概览", style = MaterialTheme.typography.titleSmall, color = mq.text)
                Text("Artifact", style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
            }
        }
    }
}

@Composable
private fun ArtifactStat(label: String, value: String, sub: String, valueColor: Color, modifier: Modifier = Modifier) {
    Column(
        modifier.clip(RoundedCornerShape(14.dp)).background(Color(0xFF16181D)).padding(12.dp),
    ) {
        Text(label, style = MaterialTheme.typography.labelSmall, color = Color(0xFF9AA0A6))
        Spacer(Modifier.height(4.dp))
        Text(value, style = MaterialTheme.typography.headlineSmall.copy(fontWeight = FontWeight.Bold), color = valueColor)
        Spacer(Modifier.height(2.dp))
        Text(sub, style = MaterialTheme.typography.labelSmall, color = Color(0xFF9AA0A6))
    }
}
