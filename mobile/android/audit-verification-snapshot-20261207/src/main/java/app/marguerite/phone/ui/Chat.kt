package app.marguerite.phone.ui

import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.interaction.DragInteraction
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.ime
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.KeyboardArrowRight
import androidx.compose.material.icons.automirrored.rounded.Send
import androidx.compose.material.icons.rounded.Add
import androidx.compose.material.icons.rounded.AddTask
import androidx.compose.material.icons.rounded.AutoAwesome
import androidx.compose.material.icons.rounded.Download
import androidx.compose.material.icons.rounded.EditNote
import androidx.compose.material.icons.automirrored.rounded.FactCheck
import androidx.compose.material.icons.rounded.Forum
import androidx.compose.material.icons.rounded.Lightbulb
import androidx.compose.material.icons.rounded.Schedule
import androidx.compose.material.icons.rounded.Share
import androidx.compose.material.icons.rounded.Delete
import androidx.compose.material.icons.rounded.Devices
import androidx.compose.material.icons.rounded.Edit
import androidx.compose.material.icons.rounded.PushPin
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.snapshotFlow
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import app.marguerite.phone.AppModel
import app.marguerite.phone.Brain
import app.marguerite.phone.MallowGrowth
import app.marguerite.phone.Message
import app.marguerite.phone.MessageSourceCodec
import app.marguerite.phone.ModelSelection
import app.marguerite.phone.ModelSource
import app.marguerite.phone.Reminders
import app.marguerite.phone.TurnOutcome
import app.marguerite.phone.TurnRequest
import app.marguerite.phone.buildModelHistory
import app.marguerite.phone.currentOwnerUserId
import app.marguerite.phone.Session
import app.marguerite.phone.Status
import app.marguerite.phone.Trust
import app.marguerite.phone.Task
import app.marguerite.phone.fmtTime
import app.marguerite.phone.newId
import app.marguerite.phone.now
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

private enum class ChatSheet { MEMORY, TASK, EVIDENCE }

/**
 * 逐字呈现的节奏：每 tick 追加 2–4 个字符（长回复最多 4），基准间隔 32ms。
 * 回复很长时缩短间隔，保证整段呈现完大概 3 秒上下 —— 是「把已有的字按节奏画出来」，不是假装在等模型。
 */
private const val STREAM_TICK_MS = 32L
private const val STREAM_SOFT_CHARS = 420
private fun streamStep(remaining: Int): Int = when {
    remaining > 500 -> 4
    remaining > 200 -> 3
    else -> 2
}
private fun streamDelay(totalChars: Int): Long =
    if (totalChars <= STREAM_SOFT_CHARS) STREAM_TICK_MS
    else (STREAM_TICK_MS * STREAM_SOFT_CHARS / totalChars).coerceAtLeast(10L)

/** scrollToItem 只保证 item 顶部可见；长消息还需把底边收进 contentPadding 之前。 */
private suspend fun revealLastListItem(state: LazyListState, index: Int) {
    withFrameNanos { }
    val info = state.layoutInfo
    val last = info.visibleItemsInfo.lastOrNull { it.index == index } ?: return
    val contentBottom = info.viewportEndOffset - info.afterContentPadding
    val overflow = last.offset + last.size - contentBottom
    if (overflow > 0) state.dispatchRawDelta(overflow.toFloat())
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ChatScreen(model: AppModel, nav: Navigator) {
    val mq = LocalMq.current
    val mode = LocalWorkMode.current
    val spec = specOf(mode)
    val scope = rememberCoroutineScope()
    val clipboard = LocalClipboardManager.current
    val context = androidx.compose.ui.platform.LocalContext.current
    val density = androidx.compose.ui.platform.LocalDensity.current
    // 只用于键盘高度变化时触发跟随；实际 padding 由 imePadding/navigationBarsPadding
    // 按祖先已消费 inset 求差值，避免与 Scaffold/Nav.kt 的 padding 叠加。
    val bottomInset = with(density) { WindowInsets.ime.getBottom(density).toDp() }
    var sessionId by remember { mutableStateOf(model.sessions.firstOrNull()?.id ?: model.currentSession().id) }
    val session = model.sessions.firstOrNull { it.id == sessionId } ?: model.sessions.firstOrNull() ?: model.currentSession()
    var draft by remember { mutableStateOf("") }
    var thinking by remember { mutableStateOf(false) }
    var failedInput by remember(sessionId) { mutableStateOf<String?>(null) }
    var failureDetail by remember(sessionId) { mutableStateOf("") }
    // 真·打字机：streamText 是「已经呈现出来的那段」，null = 没有回复在跑。
    // 完整回复只在这轮结束时落一次盘（见 say 的 finally），避免每 tick 重写整份 sessions JSON。
    var streamText by remember { mutableStateOf<String?>(null) }
    var streamJob by remember { mutableStateOf<Job?>(null) }
    var turn by remember { mutableStateOf(0) }
    var addOpen by remember { mutableStateOf(false) }
    var sheet by remember { mutableStateOf<ChatSheet?>(null) }
    // 今日概览：卡片点开详情；圆形按钮把概览存成 Markdown 文件（系统「保存到」对话框，不需要存储权限）。
    var overviewOpen by remember { mutableStateOf(false) }
    var overviewText by remember { mutableStateOf<String?>(null) }
    // 顶部三区：左「会话管理」弹窗、右「设备状态」抽屉；中间的圆窗只由真实信号驱动。
    var manageOpen by remember { mutableStateOf(false) }
    var devicesOpen by remember { mutableStateOf(false) }
    var modelPickerOpen by remember { mutableStateOf(false) }
    var brandExpanded by rememberSaveable { mutableStateOf(false) }
    var overviewInConversation by rememberSaveable { mutableStateOf(false) }
    var overviewDismissedInEmpty by rememberSaveable { mutableStateOf(false) }
    var promptsExpanded by rememberSaveable { mutableStateOf(false) }
    var composerHeightPx by remember { mutableStateOf(0) }
    var pendingDeleteSession by remember { mutableStateOf<Session?>(null) }
    val growth = remember { MallowGrowth.load(model.prefs) }
    val saveOverview = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("text/markdown")) { uri ->
        val text = overviewText
        val saved = uri != null && text != null && runCatching {
            context.contentResolver.openOutputStream(uri)?.use { it.write(text.toByteArray(Charsets.UTF_8)) } != null
        }.getOrDefault(false)
        overviewText = null
        nav.snack = if (saved) "今日概览已保存" else "没有保存成功，请换个位置再试"
    }
    fun exportOverview() {
        overviewText = overviewMarkdown(model.tasks, model.evidence, model.memories, now())
        saveOverview.launch(overviewFileName(now()))
    }
    val listState = rememberLazyListState()
    val rows = remember(session.messages) { chatRows(session.messages, now()) }
    val rowKeys = remember(rows) { chatRowStableKeys(rows) }
    val isEmptySession = session.messages.isEmpty()
    val listItems = chatListItems(isEmptySession, overviewInConversation, rows.size, thinking, overviewDismissedInEmpty, failedInput != null)
    val showOverviewCard = listItems.showOverview
    val streamItemCount = listItems.trailingCount
    val lastListItemIndex = listItems.lastIndex
    var autoFollow by remember(sessionId) { mutableStateOf(true) }
    var userDragging by remember(listState) { mutableStateOf(false) }
    LaunchedEffect(Unit) { if (model.sessions.isEmpty()) model.currentSession(); if (model.sessions.none { it.id == sessionId }) sessionId = model.sessions.first().id }
    LaunchedEffect(sessionId) {
        streamJob?.cancel()
        streamText = null
        thinking = false
        autoFollow = true
        if (rows.isNotEmpty() || thinking) listState.scrollToItem(lastListItemIndex)
    }
    // 用户手指一开始拖动就暂停自动跟随；真正回到末端（或拖动结束时已在末端）才恢复。
    LaunchedEffect(listState) {
        launch {
            listState.interactionSource.interactions.collect { interaction ->
                when (interaction) {
                    is DragInteraction.Start -> {
                        userDragging = true
                        autoFollow = ChatFollowPolicy.afterUserDragStart()
                    }
                    is DragInteraction.Stop, is DragInteraction.Cancel -> {
                        userDragging = false
                        if (!listState.canScrollForward) autoFollow = true
                    }
                }
            }
        }
        snapshotFlow { listState.canScrollForward }.collect { canForward ->
            if (!userDragging) autoFollow = ChatFollowPolicy.afterLayout(!canForward, autoFollow)
        }
    }
    LaunchedEffect(sessionId, rows.size, thinking, failedInput != null, bottomInset, composerHeightPx, autoFollow) {
        val messageItemCount = rows.size + streamItemCount
        if (messageItemCount > 0 && ChatFollowPolicy.shouldRevealNewContent(autoFollow, messageItemCount)) {
            listState.animateScrollToItem(lastListItemIndex)
            revealLastListItem(listState, lastListItemIndex)
        }
    }
    // 离开页面同样取消：Compose 作用域会连带取消，但 finally 仍会把已生成的回复落盘。
    DisposableEffect(Unit) { onDispose { streamJob?.cancel() } }
    // 逐字呈现只更新最后一个 item；用户上翻后 autoFollow=false，流式 token 不再强制拉底。
    LaunchedEffect(Unit) {
        snapshotFlow { streamText }.collect { p ->
            if (p != null && autoFollow) {
                val count = listState.layoutInfo.totalItemsCount
                if (count > 0) {
                    listState.scrollToItem(count - 1)
                    revealLastListItem(listState, count - 1)
                }
            }
        }
    }

    fun say(text: String, appendUser: Boolean = true) {
        if (text.isEmpty()) return
        failedInput = null
        failureDetail = ""
        // 发送/重发是用户明确要跟进的新轮次，即使刚才正在翻历史也回到末端。
        autoFollow = true
        // 上一条还在逐字爬就先收尾再起新的 —— 同一时刻永远只有一个回复在跑（单飞锁语义不变）。
        streamJob?.cancel()
        streamText = null
        val myTurn = turn + 1
        turn = myTurn
        // Brain 发送前闸：只阻断明确的微信/短信/分享等资金外发；普通聊天、咨询、记忆与提醒照常进入 Brain。
        val blockedKind = app.marguerite.phone.handoff.FinanceGuard.blockedKind(text)
        if (blockedKind != null && app.marguerite.phone.handoff.FinanceGuard.isExplicitOutboundRequest(text)) {
            thinking = false
            if (appendUser) model.appendMessage(sessionId, Message("user", text, now(), StructuredCards.BLOCKED_USER_META))
            model.appendMessage(
                sessionId,
                Message("assistant", text, now(), StructuredCards.BLOCKED_META_PREFIX + blockedKind.name),
            )
            nav.snack = "资金外发已阻断；请由你本人在官方 App 核对处理。"
            return
        }
        thinking = true
        val sid = sessionId
        if (appendUser) model.appendMessage(sid, Message("user", text, now()))
        streamJob = scope.launch {
            var full = ""
            var meta = ""
            var refId = ""
            var source = ModelSource.LOCAL_RULE
            var sourceModelId = "brain"
            var selection = ModelSelection()
            var repliedAt = 0L
            var committed = false
            try {
                val activeSession = model.sessions.firstOrNull { it.id == sid } ?: session
                selection = activeSession.modelSelection
                val owner = currentOwnerUserId(model)
                val outcome = model.modelRouter.run(TurnRequest(
                    session = activeSession,
                    userText = text,
                    history = buildModelHistory(activeSession, text, replaceTrailingUser = !appendUser),
                    selection = selection,
                    ownerUserId = owner,
                    requestId = "android-$myTurn-${now()}",
                ))
                when (outcome) {
                    is TurnOutcome.Failure -> {
                        failureDetail = outcome.message + "（${outcome.code}）" +
                            if (outcome.accepted) " 桌面已接受，重试前先核对是否仍在运行。" else ""
                        if (turn == myTurn && sid == sessionId) failedInput = text
                        nav.snack = outcome.message
                        return@launch
                    }
                    is TurnOutcome.Local -> {
                        val reply = outcome.reply
                        repliedAt = now()
                        when (reply.action) {
                            "memory" -> { val body = reply.payload.substringBefore('|'); val tag = reply.payload.substringAfter('|'); model.addMemory(body, tag); meta = "已记入记忆 · $tag" }
                            "task" -> {
                                val title = reply.payload.substringBefore('|'); val due = reply.payload.substringAfter('|').toLongOrNull() ?: 0L
                                var t = Task(newId(), title, "", Status.TODO, due, emptyList(), "来自会话：$text", now())
                                val armed = due > 0 && model.notifications && Reminders.schedule(context, t.id, t.title, due)
                                t = t.copy(reminded = armed)
                                model.addTask(t)
                                refId = t.id
                                meta = "已创建任务" + when {
                                    due <= 0 -> ""
                                    armed -> " · ${fmtTime(due, "MM月dd日 HH:mm")} 提醒已排"
                                    !model.notifications -> " · 提醒没排：通知开关是关的"
                                    else -> " · 提醒没排上：系统没接受这次排期"
                                }
                            }
                            "mood" -> { model.addMood(reply.payload); meta = "记下了这一刻" }
                            "handoff" -> meta = "交接便签 · 点一下复制"
                            "tasks" -> meta = "看任务"
                            "evidence" -> meta = "去证据库"
                        }
                        full = reply.text
                        source = ModelSource.LOCAL_RULE
                        sourceModelId = "brain"
                    }
                    is TurnOutcome.Success -> {
                        repliedAt = now()
                        full = outcome.text
                        source = outcome.source
                        sourceModelId = outcome.modelId
                        meta = outcome.detail
                    }
                }
                val tick = streamDelay(full.length)
                var i = 0
                streamText = ""
                while (i < full.length) {
                    i = (i + streamStep(full.length - i)).coerceAtMost(full.length)
                    streamText = full.substring(0, i)
                    delay(tick)
                }
                model.appendMessage(sid, Message(
                    role = "assistant", text = full, time = repliedAt,
                    meta = MessageSourceCodec.encode(selection, meta), refId = refId,
                    sourceKey = source.key, sourceModelId = sourceModelId,
                ))
                committed = true
            } catch (e: kotlinx.coroutines.CancellationException) {
                throw e
            } catch (e: Exception) {
                if (turn == myTurn && sid == sessionId) {
                    failedInput = text
                    failureDetail = "本轮生成异常：${e.javaClass.simpleName}；未写入伪造 assistant 回复，可重试。"
                }
                nav.snack = "本轮生成失败：${e.javaClass.simpleName}。已保留已有内容，可重试本轮。"
            } finally {
                // Only a produced (local or verified model) partial reply is persisted.
                // A transport failure with full empty never creates an assistant message.
                if (!committed && full.isNotEmpty()) runCatching {
                    model.appendMessage(sid, Message(
                        role = "assistant", text = full, time = repliedAt,
                        meta = MessageSourceCodec.encode(selection, meta), refId = refId,
                        sourceKey = source.key, sourceModelId = sourceModelId,
                    ))
                }
                if (turn == myTurn) { streamText = null; thinking = false }
            }
        }
    }
    fun send() { val text = draft.trim(); draft = ""; promptsExpanded = false; say(text) }
    fun pickPrompt(p: String) { draft = ""; promptsExpanded = false; say(p) }
    fun toggleOverview() {
        if (isEmptySession) {
            overviewDismissedInEmpty = !overviewDismissedInEmpty
            if (overviewDismissedInEmpty) overviewInConversation = false
        } else {
            overviewInConversation = !overviewInConversation
        }
    }

    // 画布底色：模式色以极低透明度叠在时段底色上，切换时是渐变过去而不是啪一下换色。
    val canvasTint by animateColorAsState(spec.canvasFor(mq.dark), tween(460), label = "chatCanvasTint")
    // 圆窗里的 Mallow：只由真实信号驱动 —— 正在生成回复 = 在笔记本上敲字（打字工作位），
    // 有任务进行中 = 敲字，深夜 = 打瞌睡，其余待机。没有信号就不摆拍。
    val otterState = when {
        thinking -> MallowState.THINKING
        model.tasks.any { it.status == Status.DOING } -> MallowState.WORKING
        java.time.Instant.ofEpochMilli(now()).atZone(java.time.ZoneId.systemDefault())
            .let { it.hour >= 23 || it.hour < 5 } -> MallowState.DOZING
        else -> MallowState.IDLE
    }
    val otterPose = if (thinking || otterState == MallowState.WORKING) MallowPose.TYPING else MallowPose.HALF
    BoxWithConstraints(
        Modifier.fillMaxSize().dayPhaseBg(mq)
            .background(canvasTint.copy(alpha = if (mq.dark) 0.16f else 0.06f))
            .statusBarsPadding()
            .navigationBarsPadding()
            .imePadding(),
    ) {
        val metrics = chatContentMetrics(maxWidth.value.toInt())
        val contentPadding = metrics.horizontalPaddingDp.dp
        Column(
            Modifier.widthIn(max = metrics.trackWidthDp.dp).fillMaxSize().align(Alignment.TopCenter),
        ) {
            // 默认只保留约 56dp 的会话/设备栏；Mallow 缩为 36dp 状态符号。
            Row(
                Modifier.fillMaxWidth().heightIn(min = 56.dp).padding(horizontal = 4.dp, vertical = 4.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                IconButton(onClick = { manageOpen = true }) {
                    Icon(Icons.Rounded.Forum, "会话管理，共 ${model.sessions.size} 段", Modifier.size(22.dp), tint = mq.accent)
                }
                Box(
                    Modifier.size(48.dp).clip(CircleShape).clickableNoRipple { brandExpanded = !brandExpanded },
                    contentAlignment = Alignment.Center,
                ) {
                    OtterWindow(
                        size = 36.dp,
                        state = otterState,
                        pose = otterPose,
                        outfit = MallowGrowth.latestOutfit(growth),
                        onClick = { brandExpanded = !brandExpanded },
                    )
                }
                Spacer(Modifier.width(4.dp))
                Column(
                    Modifier.weight(1f).clip(RoundedCornerShape(CornerSmall)).clickableNoRipple { brandExpanded = !brandExpanded }.padding(horizontal = 4.dp, vertical = 2.dp),
                ) {
                    Text(
                        session.title, style = MaterialTheme.typography.titleSmall, color = mq.text,
                        maxLines = 1, overflow = TextOverflow.Ellipsis,
                    )
                    val sourceSummary = buildString {
                        append(session.modelSelection.source.label)
                        if (session.modelSelection.modelId.isNotBlank()) {
                            append(" · ")
                            append(session.modelSelection.modelId)
                        }
                        append(" · ")
                        append(if (model.desktop.paired) "桌面已配对" else "桌面未配对")
                        append(" · ")
                        append(if (model.account.hasAccess) "官网在线" else "官网离线/未登录")
                        if (brandExpanded) append(" · 收起详情")
                    }
                    Text(
                        sourceSummary, style = MaterialTheme.typography.labelSmall, color = mq.textFaint,
                        maxLines = 1, overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.clickableNoRipple { modelPickerOpen = true },
                    )
                }
                IconButton(onClick = { modelPickerOpen = true }) {
                    Icon(Icons.Rounded.AutoAwesome, "选择当前会话模型", Modifier.size(20.dp), tint = mq.accent)
                }
                IconButton(onClick = { toggleOverview() }) {
                    Icon(
                        Icons.Rounded.Lightbulb,
                        if (showOverviewCard) "隐藏今日概览卡" else "在对话中显示今日概览卡",
                        Modifier.size(21.dp),
                        tint = if (showOverviewCard) mq.accent else mq.textFaint,
                    )
                }
                IconButton(onClick = { devicesOpen = true }) {
                    Icon(Icons.Rounded.Devices, "设备状态：${if (model.desktop.paired) "桌面已配对" else "仅本机"}", Modifier.size(22.dp), tint = mq.accent)
                }
            }
            if (brandExpanded) {
                // 旧 120dp 圆窗只在用户主动展开后出现，不再挤占每次对话的首屏。
                Row(
                    Modifier.fillMaxWidth().padding(horizontal = 12.dp, vertical = 4.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    CapsuleAction(
                        icon = Icons.Rounded.Forum,
                        label = "会话管理",
                        hint = "${model.sessions.size} 段",
                        onClick = { manageOpen = true },
                        modifier = Modifier.weight(1f),
                    )
                    Spacer(Modifier.width(12.dp))
                    OtterWindow(
                        size = 120.dp,
                        state = otterState,
                        pose = otterPose,
                        outfit = MallowGrowth.latestOutfit(growth),
                        onClick = { nav.go(Route.Mallow) },
                    )
                    Spacer(Modifier.width(12.dp))
                    CapsuleAction(
                        icon = Icons.Rounded.Devices,
                        label = "设备状态",
                        hint = if (model.desktop.paired) "本机 · 桌面" else "仅本机",
                        onClick = { devicesOpen = true },
                        modifier = Modifier.weight(1f),
                    )
                }
                Row(Modifier.fillMaxWidth().padding(horizontal = 20.dp), verticalAlignment = Alignment.CenterVertically) {
                    Text(
                        session.title, style = MaterialTheme.typography.titleSmall, color = mq.text,
                        maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f),
                    )
                    Spacer(Modifier.width(8.dp))
                    ModeBadge(mode)
                }
                SourceLine(model, nav, Modifier.padding(top = 4.dp))
                Row(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 2.dp), verticalAlignment = Alignment.CenterVertically) {
                    Text(
                        if (showOverviewCard) "今日卡已放入消息流" else "今日卡已隐藏",
                        style = MaterialTheme.typography.labelSmall, color = mq.textSoft,
                        modifier = Modifier.weight(1f),
                    )
                    Text(
                        if (showOverviewCard) "隐藏" else "显示今日卡",
                        style = MaterialTheme.typography.labelSmall, color = mq.accent,
                        modifier = Modifier.clickableNoRipple { toggleOverview() }.padding(horizontal = 8.dp, vertical = 8.dp),
                    )
                    Text(
                        "查看明细",
                        style = MaterialTheme.typography.labelSmall, color = mq.accent,
                        modifier = Modifier.clickableNoRipple { overviewOpen = true }.padding(horizontal = 8.dp, vertical = 8.dp),
                    )
                }
            }
            LazyColumn(
                Modifier.weight(1f).fillMaxWidth(),
                state = listState,
                contentPadding = PaddingValues(start = contentPadding, end = contentPadding, top = 6.dp, bottom = 18.dp),
            ) {
                if (isEmptySession) item(key = "chat-empty-guide") {
                    Column(Modifier.fillMaxWidth().padding(top = 20.dp, start = 4.dp, end = 4.dp, bottom = 8.dp)) {
                        Text("${spec.room}里从一个短句开始", style = spec.decorate(MaterialTheme.typography.headlineSmall), color = mq.text)
                        Spacer(Modifier.height(8.dp))
                        Text(spec.emptyStateLine, style = MaterialTheme.typography.bodyMedium, color = mq.textSoft)
                        Spacer(Modifier.height(8.dp))
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            Icon(Icons.Rounded.Lightbulb, null, Modifier.size(16.dp), tint = spec.accentFor(mq.dark))
                            Spacer(Modifier.width(6.dp))
                            Text("可以这样开口 ↓", style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
                        }
                    }
                }
                if (showOverviewCard) item(key = "chat-today-artifact") {
                    // 今日卡只在空会话或用户主动打开时进入消息流；数字仍来自本机真实台账。
                    Box(Modifier.padding(vertical = 6.dp)) {
                        TodayArtifactCard(model, onOpen = { overviewOpen = true }, onDownload = { exportOverview() })
                    }
                }
                itemsIndexed(
                    items = rows,
                    key = { index, row -> sessionId to rowKeys[index] },
                ) { _, row ->
                    when (row) {
                        is ChatRow.Day -> DaySeparator(row.label)
                        is ChatRow.Msg -> {
                            val displayMessage = row.m.copy(meta = MessageSourceCodec.actionMeta(row.m.meta))
                            val structured = remember(row.m.text, row.m.meta) { StructuredCards.fromMessage(displayMessage) }
                            if (structured != null) {
                                app.marguerite.phone.messageSource(row.m)?.let { marker ->
                                    Text(marker.label(), style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
                                }
                                StructuredResultCard(
                                    result = structured,
                                    onNotice = { nav.snack = it },
                                    modifier = Modifier.fillMaxWidth().padding(vertical = 4.dp),
                                )
                                MessageOperationRow(
                                    mine = row.m.role == "user",
                                    canResend = !thinking,
                                    onCopy = { clipboard.setText(AnnotatedString(row.m.text)); nav.snack = "已复制" },
                                    onResend = { say(row.m.text, appendUser = false) },
                                    onDelete = { pendingDeleteSession = session },
                                )
                            } else {
                                MessageBubble(
                                    row.m.copy(meta = MessageSourceCodec.actionMeta(row.m.meta)),
                                    sourceLabel = app.marguerite.phone.messageSource(row.m)?.label()
                                        ?: if (row.m.role == "assistant" && row.m.sourceKey.isBlank() && row.m.meta.isBlank()) "历史消息（来源未记录）" else null,
                                    onCopy = { clipboard.setText(AnnotatedString(it)); nav.snack = "已复制" },
                                    onDelete = { pendingDeleteSession = session },
                                    onResend = { text -> say(text, appendUser = false) },
                                    canResend = !thinking,
                                    onMeta = { m ->
                                        when {
                                            m.meta.startsWith("交接") -> { clipboard.setText(AnnotatedString(m.text)); nav.snack = "便签已复制，去桌面端粘贴" }
                                            m.refId.isNotEmpty() -> nav.go(Route.TaskDetail(m.refId))
                                            m.meta.startsWith("去证据") -> nav.go(Route.Evidence)
                                            m.meta.startsWith("看任务") -> nav.go(Route.Tasks)
                                            else -> nav.go(Route.MemoryAll())
                                        }
                                    },
                                )
                            }
                        }
                    }
                }
                // 正在逐字呈现的那条还没落进台账，单独作为最后一个稳定 item。
                if (thinking) item(key = "chat-streaming-turn") {
                    val partial = streamText
                    if (partial.isNullOrEmpty()) TypingBubble() else StreamBubble(partial)
                }
                val failedText = failedInput
                if (failedText != null && !thinking) item(key = "chat-failed-turn") {
                    FailedTurnBubble(
                        detail = failureDetail,
                        onRetry = { say(failedText, appendUser = false) },
                        onCancel = { failedInput = null; failureDetail = "" },
                    )
                }
            }
            if (isEmptySession || promptsExpanded) {
                ModePromptStrip(
                    mode,
                    onPick = { pickPrompt(it) },
                    modifier = Modifier.fillMaxWidth().padding(horizontal = contentPadding),
                )
                Spacer(Modifier.height(6.dp))
            }
            Row(
                Modifier.fillMaxWidth().onSizeChanged { composerHeightPx = it.height }
                    .padding(horizontal = contentPadding, vertical = 8.dp),
                verticalAlignment = Alignment.Bottom,
            ) {
                Box(
                    Modifier.size(46.dp).lifted(CircleShape).clip(CircleShape).background(mq.surface).clickableNoRipple { addOpen = true },
                    contentAlignment = Alignment.Center,
                ) { Icon(Icons.Rounded.Add, "添加", Modifier.size(22.dp), tint = mq.accent) }
                if (!isEmptySession) {
                    Spacer(Modifier.width(4.dp))
                    Box(
                        Modifier.size(46.dp).clip(CircleShape).background(if (promptsExpanded) mq.accentSoft else Color.Transparent).clickableNoRipple { promptsExpanded = !promptsExpanded },
                        contentAlignment = Alignment.Center,
                    ) {
                        Icon(
                            Icons.Rounded.Lightbulb,
                            if (promptsExpanded) "收起开口建议" else "展开开口建议",
                            Modifier.size(21.dp),
                            tint = if (promptsExpanded) mq.accent else mq.textFaint,
                        )
                    }
                }
                Spacer(Modifier.width(8.dp))
                BasicTextField(
                    value = draft, onValueChange = { draft = it },
                    modifier = Modifier.weight(1f).heightIn(min = 46.dp).lifted(RoundedCornerShape(CornerPill)).clip(RoundedCornerShape(CornerPill)).background(if (mq.dark) mq.surfaceAlt else Color.White).padding(horizontal = 18.dp, vertical = 12.dp),
                    textStyle = MaterialTheme.typography.bodyMedium.copy(color = mq.text),
                    cursorBrush = SolidColor(mq.accent),
                    keyboardOptions = KeyboardOptions(imeAction = ImeAction.Send), keyboardActions = KeyboardActions(onSend = { send() }),
                    maxLines = 5,
                    decorationBox = { inner -> Box { if (draft.isEmpty()) Text(spec.composerHintFor(model.assistantName), style = MaterialTheme.typography.bodyMedium, color = mq.textFaint); inner() } }
                )
                Spacer(Modifier.width(8.dp))
                Box(
                    Modifier.size(46.dp).clip(CircleShape).background(if (draft.isNotBlank()) mq.accent else mq.line).clickableNoRipple { send() }, contentAlignment = Alignment.Center
                ) { Icon(Icons.AutoMirrored.Rounded.Send, "发送", Modifier.size(20.dp), tint = if (draft.isNotBlank()) mq.onAccent else mq.textFaint) }
            }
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
                RowAction(Icons.AutoMirrored.Rounded.FactCheck, "加证据", "来源、快照和结论一起放进来", { addOpen = false; sheet = ChatSheet.EVIDENCE })
                RowAction(Icons.Rounded.Share, "交接便签", "把这件事带到桌面端去做", { addOpen = false; draft = "交接 " }, tint = BlueBright)
                RowAction(Icons.Rounded.Forum, "新会话", "换一段干净的对话", { addOpen = false; val s = model.newSession("与 ${model.assistantName} 的对话"); sessionId = s.id })
            }
        }
    }
    when (sheet) {
        ChatSheet.MEMORY -> MemoryEditorSheet(model, null) { sheet = null }
        ChatSheet.TASK -> TaskEditorSheet(model, null, onWarn = { nav.snack = it }) { sheet = null }
        ChatSheet.EVIDENCE -> EvidenceEditorSheet(model, null) { sheet = null }
        null -> {}
    }
    if (overviewOpen) OverviewSheet(model, nav, onDismiss = { overviewOpen = false }, onDownload = { exportOverview() })
    if (manageOpen) {
        SessionManagerSheet(
            model = model,
            currentId = sessionId,
            onPick = { sessionId = it; manageOpen = false },
            onDismiss = { manageOpen = false },
        )
    }
    if (devicesOpen) DeviceStatusSheet(model, nav, onDismiss = { devicesOpen = false })
    if (modelPickerOpen) ChatModelPickerDialog(
        model = model,
        sessionId = sessionId,
        onDismiss = { modelPickerOpen = false },
        onOpenAccountModels = { nav.go(Route.Account) },
    )
    pendingDeleteSession?.let { target ->
        ConfirmDialog(
            "删除「${target.title}」？",
            body = "这段会话的 ${target.messages.size} 条消息会一起从本机删掉，删掉就找不回来了。",
            onConfirm = {
                model.removeSession(target.id)
                pendingDeleteSession = null
                sessionId = model.currentSession().id
                autoFollow = true
            },
            onDismiss = { pendingDeleteSession = null },
        )
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// 顶部三区的三个零件：圆形玻璃窗 / 胶囊按钮 / 会话管理弹窗
// ─────────────────────────────────────────────────────────────────────────────

/**
 * 圆形玻璃窗：虹彩珍珠环 + 白缝 + 内盘渐变 + 左上高光，外圈一圈随状态呼吸的光晕。
 * 窗里是 Mallow 的半身（待机）或打字工作位（正在生成回复 / 有任务进行中）。
 */
@Composable
private fun OtterWindow(size: Dp, state: MallowState, pose: MallowPose, outfit: String?, onClick: () -> Unit) {
    val mq = LocalMq.current
    val transition = rememberInfiniteTransition(label = "otterWindow")
    val pulse by transition.animateFloat(
        0f, 1f, infiniteRepeatable(tween(2600, easing = LinearEasing), RepeatMode.Reverse), label = "pulse",
    )
    val glow = when (state) {
        MallowState.ERROR -> Red
        MallowState.THINKING, MallowState.WORKING -> BlueBright
        MallowState.DONE, MallowState.CELEBRATING -> Green
        MallowState.DOZING -> mq.textFaint
        else -> mq.accent
    }
    Box(Modifier.size(size).clip(CircleShape).clickableNoRipple(onClick), contentAlignment = Alignment.Center) {
        Canvas(Modifier.matchParentSize()) {
            val c = center
            val r = this.size.minDimension / 2f
            // 状态光晕：随呼吸明暗，状态色只做环，不进正文。
            drawCircle(
                brush = Brush.radialGradient(
                    listOf(glow.copy(alpha = 0.32f + 0.18f * pulse), glow.copy(alpha = 0f)),
                    center = c, radius = r,
                ),
                radius = r, center = c,
            )
            // 玻璃环：虹彩环 → 白缝 → 内盘。
            drawCircle(brush = AppAvatarRingBrush, radius = r * 0.90f, center = c)
            drawCircle(color = mq.surface, radius = r * 0.845f, center = c)
            drawCircle(
                brush = Brush.verticalGradient(
                    listOf(AppMist, mq.surfaceAlt),
                    c.y - r * 0.82f, c.y + r * 0.82f,
                ),
                radius = r * 0.80f, center = c,
            )
            // 玻璃高光：左上一道弧 + 底部一点反光。
            drawArc(
                color = WhiteColor.copy(alpha = 0.60f),
                startAngle = 200f, sweepAngle = 68f, useCenter = false,
                topLeft = Offset(c.x - r * 0.74f, c.y - r * 0.74f),
                size = Size(r * 1.48f, r * 1.48f),
                style = Stroke(width = r * 0.05f, cap = StrokeCap.Round),
            )
            drawArc(
                color = WhiteColor.copy(alpha = 0.22f),
                startAngle = 20f, sweepAngle = 60f, useCenter = false,
                topLeft = Offset(c.x - r * 0.74f, c.y - r * 0.74f),
                size = Size(r * 1.48f, r * 1.48f),
                style = Stroke(width = r * 0.035f, cap = StrokeCap.Round),
            )
        }
        MallowFigure(size * 0.72f, state, pose, outfit = outfit)
    }
}

/** 玻璃胶囊按钮：图标 + 标题 + 一行真实提示。 */
@Composable
private fun CapsuleAction(
    icon: ImageVector,
    label: String,
    hint: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val mq = LocalMq.current
    val shape = RoundedCornerShape(CornerCard)
    Column(
        modifier
            .lifted(shape, 8.dp)
            .clip(shape)
            .background(mq.surface)
            .clickableNoRipple(onClick)
            .padding(horizontal = 8.dp, vertical = 12.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        Icon(icon, label, Modifier.size(22.dp), tint = mq.accent)
        Text(label, style = MaterialTheme.typography.labelLarge, color = mq.text, maxLines = 1)
        Text(hint, style = MaterialTheme.typography.labelSmall, color = mq.textFaint, maxLines = 1)
    }
}

/**
 * 会话管理弹窗：搜索 / 新建 / 置顶 / 重命名 / 删除 / 切换。
 * 数据全部来自 [AppModel.sessions] 与本机 prefs 里的置顶集合；置顶只影响这里的排序。
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun SessionManagerSheet(model: AppModel, currentId: String, onPick: (String) -> Unit, onDismiss: () -> Unit) {
    val mq = LocalMq.current
    var query by remember { mutableStateOf("") }
    var renaming by remember { mutableStateOf<String?>(null) }
    var renameText by remember { mutableStateOf("") }
    var deleting by remember { mutableStateOf<Session?>(null) }
    val pinned = model.pinnedSessions
    val ordered = remember(model.sessions, pinned, query) {
        model.sessions
            .filter { s ->
                query.isBlank() ||
                    s.title.contains(query, ignoreCase = true) ||
                    s.messages.any { it.text.contains(query, ignoreCase = true) }
            }
            .sortedWith(compareByDescending<Session> { it.id in pinned }.thenByDescending { it.updated })
    }
    ModalBottomSheet(
        onDismissRequest = onDismiss,
        sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true),
        containerColor = mq.ground,
    ) {
        Column(
            Modifier.fillMaxWidth().verticalScroll(rememberScrollState())
                .padding(horizontal = 20.dp).padding(bottom = 32.dp),
        ) {
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                Column(Modifier.weight(1f)) {
                    Text("会话管理", style = MaterialTheme.typography.headlineSmall, color = mq.text)
                    Spacer(Modifier.height(2.dp))
                    Text("共 ${model.sessions.size} 段 · 置顶 ${pinned.size} 段", style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
                }
                Box(
                    Modifier.size(44.dp).clip(CircleShape).background(mq.accent).clickableNoRipple {
                        val s = model.newSession("与 ${model.assistantName} 的对话")
                        onPick(s.id)
                    },
                    contentAlignment = Alignment.Center,
                ) { Icon(Icons.Rounded.Add, "新建会话", Modifier.size(22.dp), tint = mq.onAccent) }
            }
            Spacer(Modifier.height(12.dp))
            MqField(
                value = query, onValueChange = { query = it },
                placeholder = "搜索标题或对话内容",
            )
            Spacer(Modifier.height(12.dp))
            if (ordered.isEmpty()) {
                MqCard(tone = mq.surfaceAlt) {
                    Text(
                        if (query.isBlank()) "还没有会话。点右上角的加号新建一段。" else "没有命中「$query」的会话。",
                        style = MaterialTheme.typography.bodySmall, color = mq.textSoft,
                    )
                }
            }
            ordered.forEach { s ->
                val on = s.id == currentId
                val isPinned = s.id in pinned
                MqCard(
                    tone = if (on) mq.accentSoft else null,
                    onClick = { onPick(s.id) },
                    padding = 14.dp,
                ) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        if (renaming == s.id) {
                            BasicTextField(
                                value = renameText, onValueChange = { renameText = it },
                                modifier = Modifier.weight(1f).clip(RoundedCornerShape(CornerSmall)).background(mq.surface).padding(horizontal = 10.dp, vertical = 8.dp),
                                textStyle = MaterialTheme.typography.bodyMedium.copy(color = mq.text),
                                cursorBrush = SolidColor(mq.accent),
                                singleLine = true,
                                keyboardOptions = KeyboardOptions(imeAction = ImeAction.Done),
                                keyboardActions = KeyboardActions(onDone = {
                                    val t = renameText.trim()
                                    if (t.isNotEmpty()) model.renameSession(s.id, t)
                                    renaming = null
                                }),
                            )
                        } else {
                            Column(Modifier.weight(1f)) {
                                Text(s.title, style = MaterialTheme.typography.titleSmall, color = mq.text, maxLines = 1, overflow = TextOverflow.Ellipsis)
                                Text(
                                    "${s.messages.size} 条 · ${if (s.updated > 0) fmtTime(s.updated, "MM月dd日 HH:mm") else "还没聊过"}" +
                                        if (on) " · 当前" else "",
                                    style = MaterialTheme.typography.labelSmall, color = mq.textFaint,
                                )
                            }
                        }
                        IconButton(onClick = { model.togglePinSession(s.id) }) {
                            Icon(Icons.Rounded.PushPin, if (isPinned) "取消置顶" else "置顶", Modifier.size(18.dp), tint = if (isPinned) mq.accent else mq.textFaint)
                        }
                        IconButton(onClick = {
                            if (renaming == s.id) {
                                val t = renameText.trim()
                                if (t.isNotEmpty()) model.renameSession(s.id, t)
                                renaming = null
                            } else {
                                renaming = s.id; renameText = s.title
                            }
                        }) { Icon(Icons.Rounded.Edit, "重命名", Modifier.size(18.dp), tint = mq.textSoft) }
                        IconButton(onClick = { deleting = s }) {
                            Icon(Icons.Rounded.Delete, "删除", Modifier.size(18.dp), tint = Red)
                        }
                    }
                }
                Spacer(Modifier.height(10.dp))
            }
        }
    }
    val target = deleting
    if (target != null) {
        ConfirmDialog(
            "删除「${target.title}」？",
            body = "这段会话的 ${target.messages.size} 条消息会一起从本机删掉，删掉就找不回来了。",
            onConfirm = {
                model.removeSession(target.id)
                deleting = null
                if (model.sessions.none { it.id == currentId }) onPick(model.currentSession().id)
            },
            onDismiss = { deleting = null },
        )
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
fun MessageBubble(
    m: Message,
    onCopy: (String) -> Unit,
    onDelete: () -> Unit,
    onMeta: ((Message) -> Unit)? = null,
    onResend: (String) -> Unit = {},
    canResend: Boolean = true,
    sourceLabel: String? = null,
) {
    val mq = LocalMq.current
    val mine = m.role == "user"
    BoxWithConstraints(Modifier.fillMaxWidth().padding(vertical = 5.dp)) {
        // 宽度来自列表真实约束而非固定 320dp；头像只位于名称行，不额外压缩气泡。
        val available = maxWidth
        val bubbleMax = chatBubbleMaxWidthDp(available.value.toInt(), mine).dp
        Column(Modifier.fillMaxWidth(), horizontalAlignment = if (mine) Alignment.End else Alignment.Start) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                if (!mine) { MallowAvatar(18.dp, MallowState.IDLE); Spacer(Modifier.width(6.dp)) }
                Text(if (mine) "你" else "助理", style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
                if (!mine && sourceLabel != null) {
                    Spacer(Modifier.width(6.dp))
                    Text(sourceLabel, style = MaterialTheme.typography.labelSmall, color = mq.accent, maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
                Spacer(Modifier.width(6.dp)); Text(fmtTime(m.time, "HH:mm"), style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
            }
            Spacer(Modifier.height(4.dp))
            val bubble = RoundedCornerShape(CornerBubble)
            Column(
                Modifier.widthIn(max = bubbleMax)
                    .then(if (!mine) Modifier.lifted(bubble, 6.dp) else Modifier)
                    .clip(bubble)
                    .background(if (mine) mq.accent.copy(alpha = if (mq.dark) 0.26f else 0.14f) else if (mq.dark) mq.surfaceAlt else mq.surface)
                    .padding(horizontal = 14.dp, vertical = 10.dp),
            ) {
                SelectionContainer {
                    Column {
                        chatTextBlocks(m.text).forEach { block ->
                            when (block) {
                                is ChatTextBlock.Body -> Text(
                                    block.text,
                                    style = MaterialTheme.typography.bodyMedium.copy(color = mq.text),
                                )
                                is ChatTextBlock.Code -> MessageCodeBlock(block.text, block.language)
                                is ChatTextBlock.Table -> MessageTableBlock(block.text)
                            }
                        }
                    }
                }
            }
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
            MessageOperationRow(
                mine = mine,
                canResend = canResend,
                onCopy = { onCopy(m.text) },
                onResend = { onResend(m.text) },
                onDelete = onDelete,
            )
        }
    }
}

@Composable
fun MessageOperationRow(mine: Boolean, canResend: Boolean, onCopy: () -> Unit, onResend: () -> Unit, onDelete: () -> Unit) {
    val mq = LocalMq.current
    Row(Modifier.padding(top = 2.dp), verticalAlignment = Alignment.CenterVertically) {
        Text("复制", style = MaterialTheme.typography.labelSmall, color = mq.accent, modifier = Modifier.heightIn(min = 48.dp).clickableNoRipple(onCopy).padding(horizontal = 10.dp, vertical = 12.dp))
        if (mine) {
            Text(
                "重发",
                style = MaterialTheme.typography.labelSmall,
                color = if (canResend) mq.accent else mq.textFaint,
                modifier = Modifier.heightIn(min = 48.dp).clickableNoRipple { if (canResend) onResend() }.padding(horizontal = 10.dp, vertical = 12.dp),
            )
        }
        // 当前持久化模型只有整段会话删除；这里明确写“删会话”，不伪装成单条消息删除。
        Text("删会话", style = MaterialTheme.typography.labelSmall, color = mq.textFaint, modifier = Modifier.heightIn(min = 48.dp).clickableNoRipple(onDelete).padding(horizontal = 10.dp, vertical = 12.dp))
    }
}

@Composable
private fun MessageCodeBlock(text: String, language: String?) {
    val mq = LocalMq.current
    val shape = RoundedCornerShape(CornerChip)
    Column(
        Modifier.fillMaxWidth().padding(vertical = 3.dp).clip(shape)
            .background(if (mq.dark) Ink else mq.surfaceAlt)
            .padding(10.dp),
    ) {
        if (!language.isNullOrBlank()) {
            Text(language, style = MaterialTheme.typography.labelSmall, color = mq.textFaint, maxLines = 1)
            Spacer(Modifier.height(4.dp))
        }
        Text(
            text,
            style = MaterialTheme.typography.bodySmall.copy(fontFamily = androidx.compose.ui.text.font.FontFamily.Monospace),
            color = mq.text,
            softWrap = false,
            modifier = Modifier.horizontalScroll(rememberScrollState()),
        )
    }
}

@Composable
private fun MessageTableBlock(text: String) {
    val mq = LocalMq.current
    val shape = RoundedCornerShape(CornerChip)
    Column(
        Modifier.fillMaxWidth().padding(vertical = 3.dp).clip(shape)
            .background(if (mq.dark) Ink else mq.surfaceAlt)
            .padding(10.dp),
    ) {
        Text(
            text,
            style = MaterialTheme.typography.bodySmall.copy(fontFamily = androidx.compose.ui.text.font.FontFamily.Monospace),
            color = mq.text,
            softWrap = false,
            modifier = Modifier.horizontalScroll(rememberScrollState()),
        )
    }
}


@Composable
private fun FailedTurnBubble(detail: String = "", onRetry: () -> Unit, onCancel: () -> Unit = {}) {
    val mq = LocalMq.current
    Column(Modifier.fillMaxWidth().padding(vertical = 8.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Box(Modifier.size(6.dp).background(Red, CircleShape))
            Spacer(Modifier.width(8.dp))
            Text(
                if (detail.isBlank()) "本轮未完成，已保留已有内容；未生成伪造 assistant 回复。" else detail,
                style = MaterialTheme.typography.bodySmall,
                color = mq.textSoft,
                modifier = Modifier.weight(1f),
            )
        }
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) {
            Text(
                "关闭",
                style = MaterialTheme.typography.labelLarge,
                color = mq.textFaint,
                modifier = Modifier.heightIn(min = 48.dp).clickableNoRipple(onCancel).padding(horizontal = 12.dp, vertical = 12.dp),
            )
            Text(
                "重试本轮",
                style = MaterialTheme.typography.labelLarge,
                color = mq.accent,
                modifier = Modifier.heightIn(min = 48.dp).clickableNoRipple(onRetry).padding(horizontal = 12.dp, vertical = 12.dp),
            )
        }
    }
}

@Composable
fun TypingBubble() {
    val mq = LocalMq.current
    Row(Modifier.padding(vertical = 6.dp), verticalAlignment = Alignment.CenterVertically) {
        // 思考态动态头像：Mallow 侧头 + 漂浮点（与消息头像同一形象）。
        MallowAvatar(20.dp, MallowState.THINKING); Spacer(Modifier.width(10.dp))
        Box(Modifier.lifted(RoundedCornerShape(CornerBubble), 6.dp).clip(RoundedCornerShape(CornerBubble)).background(if (mq.dark) mq.surfaceAlt else mq.surface).padding(horizontal = 16.dp, vertical = 12.dp)) {
            TypingDots(Modifier.height(12.dp))
        }
    }
}

/**
 * 逐字呈现中的气泡（交付 C 的真打字机）：正文用已吐出的那段，末尾一条模式色光标。
 * 它不是台账里的消息 —— 走完才由 say() 落一条完整的 assistant 消息，中途取消也不会留下半截句子。
 */
@Composable
fun StreamBubble(text: String) {
    val mq = LocalMq.current
    val spec = specOf(LocalWorkMode.current)
    val shape = RoundedCornerShape(CornerBubble)
    Column(Modifier.fillMaxWidth().padding(vertical = 6.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            MallowAvatar(20.dp, MallowState.THINKING)
            Spacer(Modifier.width(10.dp))
            Text("正在写", style = MaterialTheme.typography.labelSmall, color = spec.accentFor(mq.dark))
        }
        Spacer(Modifier.height(6.dp))
        Box(
            Modifier.fillMaxWidth().padding(start = 30.dp).lifted(shape, 6.dp).clip(shape)
                .background(if (mq.dark) mq.surfaceAlt else mq.surface).padding(horizontal = 16.dp, vertical = 12.dp)
        ) {
            Text(
                text + "▌",
                style = MaterialTheme.typography.bodyMedium.copy(color = mq.text),
            )
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// TodayArtifactCard — muse.ai 对话页「Finance tracker」Artifact 卡模式的本地化
// （视觉调研 2026-12-02 图 1 / U16）。结构照图：来源横幅 + 三统计卡 + Artifact 标签。
// 数据全部来自本机真实台账（任务/证据/记忆），来源行如实声明，不仿造银行/外部数据。
// ─────────────────────────────────────────────────────────────────────────────
@Composable
fun TodayArtifactCard(model: AppModel, onOpen: () -> Unit = {}, onDownload: () -> Unit = {}) {
    val mq = LocalMq.current
    val counts = overviewCounts(model.tasks, model.evidence, model.memories)
    Column(
        Modifier.fillMaxWidth()
            .lifted(RoundedCornerShape(CornerSheet))
            .clip(RoundedCornerShape(CornerSheet))
            .background(mq.surface)
            .clickableNoRipple(onOpen)
            .padding(vertical = 8.dp),
    ) {
        // 来源横幅：天蓝→墨黑渐变（app-ui 装饰色），白字来源说明。
        Box(
            Modifier.fillMaxWidth()
                .background(Brush.verticalGradient(listOf(AppSky, Ink)))
                .padding(horizontal = 16.dp, vertical = 14.dp),
        ) {
            Text(
                "读本机任务与证据台账：全量本地计数，按状态归类，并与你的记录逐条核对。",
                style = MaterialTheme.typography.bodySmall, color = Color.White,
            )
        }
        Row(
            Modifier.fillMaxWidth().background(Ink).padding(12.dp),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            ArtifactStat("完成", counts.done.toString(), "件任务", Color.White, Modifier.weight(1f))
            ArtifactStat("待核验", counts.check.toString(), "条证据", Color.White, Modifier.weight(1f))
            ArtifactStat("记住", counts.memories.toString(), "条记忆", Green, Modifier.weight(1f))
        }
        Row(
            Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 12.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Icon(Icons.Rounded.Lightbulb, null, Modifier.size(18.dp), tint = mq.accent)
            Spacer(Modifier.width(8.dp))
            Column(Modifier.weight(1f)) {
                Text("今日概览", style = MaterialTheme.typography.titleSmall, color = mq.text)
                Text("Artifact · 点开看明细", style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
            }
            // 圆形下载按钮：把今日概览存成 Markdown 文件。
            Box(
                Modifier.size(38.dp).clip(CircleShape).background(mq.accentSoft).clickableNoRipple(onDownload),
                contentAlignment = Alignment.Center,
            ) { Icon(Icons.Rounded.Download, "下载今日概览", Modifier.size(20.dp), tint = mq.accent) }
            Spacer(Modifier.width(4.dp))
            Icon(Icons.AutoMirrored.Rounded.KeyboardArrowRight, "查看明细", Modifier.size(22.dp), tint = mq.textFaint)
        }
    }
}

/**
 * 今日概览详情弹窗：卡片上的三个数字在这里展开成明细，可以跳到对应页面，也可以存成文件。
 * 列表里的每一条都来自本机台账，没有条目时写「暂无」。
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun OverviewSheet(model: AppModel, nav: Navigator, onDismiss: () -> Unit, onDownload: () -> Unit) {
    val mq = LocalMq.current
    val counts = overviewCounts(model.tasks, model.evidence, model.memories)
    val pending = model.evidence.filter { it.trust == Trust.CHECK }.sortedBy { it.created }
    val open = model.tasks.filter { it.status != Status.DONE }.sortedWith(compareBy({ it.due <= 0 }, { it.due }))
    val done = model.tasks.filter { it.status == Status.DONE }.sortedByDescending { it.created }
    val memories = model.memories.sortedByDescending { it.created }
    fun go(route: Route) { onDismiss(); nav.go(route) }
    ModalBottomSheet(
        onDismissRequest = onDismiss,
        sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true),
        containerColor = mq.ground,
    ) {
        Column(Modifier.fillMaxWidth().verticalScroll(rememberScrollState()).padding(horizontal = 20.dp).padding(bottom = 32.dp)) {
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                Column(Modifier.weight(1f)) {
                    Text("今日概览", style = MaterialTheme.typography.headlineSmall, color = mq.text)
                    Spacer(Modifier.height(2.dp))
                    Text("生成于 ${fmtTime(now(), "HH:mm")} · 数字来自本机台账", style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
                }
                // 圆形下载按钮
                Box(
                    Modifier.size(48.dp).clip(CircleShape).background(mq.accent).clickableNoRipple(onDownload),
                    contentAlignment = Alignment.Center,
                ) { Icon(Icons.Rounded.Download, "下载今日概览", Modifier.size(22.dp), tint = mq.onAccent) }
            }
            Spacer(Modifier.height(14.dp))
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                OverviewTile("已完成", counts.done, "件任务", mq.text, Modifier.weight(1f))
                OverviewTile("待核验", counts.check, "条证据", Strike, Modifier.weight(1f))
                OverviewTile("记住", counts.memories, "条记忆", if (mq.dark) Green else GreenDeep, Modifier.weight(1f))
            }
            Spacer(Modifier.height(12.dp))
            SectionLabel("待核验证据 · ${counts.check} 条", Modifier.padding(top = 8.dp)) {
                Text("去核验 ›", style = MaterialTheme.typography.labelSmall, color = mq.accent, modifier = Modifier.clickableNoRipple { go(Route.Evidence) }.padding(4.dp))
            }
            OverviewList(if (pending.isEmpty()) emptyList() else pending.take(5).map { it.title })
            SectionLabel("未完成任务 · ${counts.open} 件", Modifier.padding(top = 12.dp)) {
                Text("去看任务 ›", style = MaterialTheme.typography.labelSmall, color = mq.accent, modifier = Modifier.clickableNoRipple { go(Route.Tasks) }.padding(4.dp))
            }
            OverviewList(if (open.isEmpty()) emptyList() else open.take(5).map { it.title + if (it.due > 0) " · " + fmtTime(it.due, "M月d日 HH:mm") else "" })
            SectionLabel("已完成任务 · ${counts.done} 件", Modifier.padding(top = 12.dp))
            OverviewList(if (done.isEmpty()) emptyList() else done.take(5).map { it.title })
            SectionLabel("最近记住的 · ${counts.memories} 条", Modifier.padding(top = 12.dp)) {
                Text("全部记忆 ›", style = MaterialTheme.typography.labelSmall, color = mq.accent, modifier = Modifier.clickableNoRipple { go(Route.MemoryAll()) }.padding(4.dp))
            }
            OverviewList(if (memories.isEmpty()) emptyList() else memories.take(5).map { it.text })
            Spacer(Modifier.height(10.dp))
            Text("下载后得到一份 Markdown 文件，内容与这里的明细一致。", style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
        }
    }
}

@Composable
private fun OverviewTile(label: String, value: Int, unit: String, valueColor: Color, modifier: Modifier = Modifier) {
    val mq = LocalMq.current
    val shape = RoundedCornerShape(CornerBubble)
    Column(modifier.lifted(shape).clip(shape).background(mq.surface).padding(12.dp)) {
        Text(label, style = MaterialTheme.typography.labelSmall, color = mq.textSoft)
        Spacer(Modifier.height(4.dp))
        Text(value.toString(), style = MaterialTheme.typography.headlineSmall.copy(fontWeight = FontWeight.Bold), color = valueColor)
        Text(unit, style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
    }
}

/** 明细列表：白卡里逐行列出；没有条目时只写一行「暂无」。 */
@Composable
private fun OverviewList(items: List<String>) {
    val mq = LocalMq.current
    if (items.isEmpty()) {
        Text("暂无", style = MaterialTheme.typography.bodySmall, color = mq.textFaint, modifier = Modifier.padding(start = 4.dp, top = 4.dp))
        return
    }
    val shape = RoundedCornerShape(CornerBubble)
    Column(Modifier.fillMaxWidth().lifted(shape).clip(shape).background(mq.surface).padding(horizontal = 14.dp, vertical = 2.dp)) {
        items.forEachIndexed { i, text ->
            if (i > 0) Box(Modifier.fillMaxWidth().height(1.dp).background(mq.line.copy(alpha = 0.55f)))
            Row(Modifier.fillMaxWidth().padding(vertical = 9.dp), verticalAlignment = Alignment.CenterVertically) {
                Box(Modifier.size(6.dp).background(mq.accent, CircleShape))
                Spacer(Modifier.width(10.dp))
                Text(text, style = MaterialTheme.typography.bodyMedium, color = mq.text)
            }
        }
    }
}

@Composable
private fun ArtifactStat(label: String, value: String, sub: String, valueColor: Color, modifier: Modifier = Modifier) {
    Column(
        modifier.clip(RoundedCornerShape(CornerSmall)).background(ArtifactTileBg).padding(12.dp),
    ) {
        Text(label, style = MaterialTheme.typography.labelSmall, color = ArtifactTileLabel)
        Spacer(Modifier.height(4.dp))
        Text(value, style = MaterialTheme.typography.headlineSmall.copy(fontWeight = FontWeight.Bold), color = valueColor)
        Spacer(Modifier.height(2.dp))
        Text(sub, style = MaterialTheme.typography.labelSmall, color = ArtifactTileLabel)
    }
}
