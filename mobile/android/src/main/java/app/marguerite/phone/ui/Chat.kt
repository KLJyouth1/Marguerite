package app.marguerite.phone.ui

import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.combinedClickable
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
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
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
import androidx.compose.material.icons.rounded.AttachFile
import androidx.compose.material.icons.rounded.AutoAwesome
import androidx.compose.material.icons.rounded.CameraAlt
import androidx.compose.material.icons.rounded.Download
import androidx.compose.material.icons.rounded.EditNote
import androidx.compose.material.icons.automirrored.rounded.FactCheck
import androidx.compose.material.icons.rounded.Forum
import androidx.compose.material.icons.rounded.Image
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
import androidx.compose.runtime.collectAsState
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
import app.marguerite.phone.BridgeCtl
import app.marguerite.phone.ChatFailureAction
import app.marguerite.phone.ChatFailureView
import app.marguerite.phone.CloudPhase
import app.marguerite.phone.ContractError
import app.marguerite.phone.MallowGrowth
import app.marguerite.phone.Message
import app.marguerite.phone.MessageSourceCodec
import app.marguerite.phone.ModelSelection
import app.marguerite.phone.ModelSource
import app.marguerite.phone.Reminders
import app.marguerite.phone.ReplyDelivery
import app.marguerite.phone.TurnOutcome
import app.marguerite.phone.TurnRequest
import app.marguerite.phone.buildModelHistory
import app.marguerite.phone.chatFailureView
import app.marguerite.phone.currentOwnerUserId
import app.marguerite.phone.streamInterruptedView
import app.marguerite.phone.data.ReceiptFiles
import app.marguerite.phone.Session
import app.marguerite.phone.Status
import app.marguerite.phone.Trust
import app.marguerite.phone.Task
import app.marguerite.phone.fmtTime
import app.marguerite.phone.newId
import app.marguerite.phone.now
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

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
fun ChatScreen(
    model: AppModel,
    nav: Navigator,
    // 拍照输出 URI 的来源：默认走真实 FileProvider。JVM 单测里 Robolectric 的临时 dataDir 下
    // FileProvider 解析不到配置根（实测 "Failed to find configured root that contains …"），
    // 「取消 / 外跳失败必须给出失败反馈」这两条分支因此需要一个可注入的来源才能被取证。
    captureOutput: (Context, String) -> Uri? = { ctx, id -> ReceiptFiles.createCapture(ctx, id) },
) {
    val mq = LocalMq.current
    val scope = rememberCoroutineScope()
    val clipboard = LocalClipboardManager.current
    val context = androidx.compose.ui.platform.LocalContext.current
    val density = androidx.compose.ui.platform.LocalDensity.current
    // 只用于键盘高度变化时触发跟随；实际 padding 由外壳层的 imePadding 按祖先已消费 inset 求差值，
    // 避免与 Scaffold/Nav.kt 的 padding 叠加。
    val bottomInset = with(density) { WindowInsets.ime.getBottom(density).toDp() }
    var sessionId by remember { mutableStateOf(model.sessions.firstOrNull()?.id ?: model.currentSession().id) }
    val session = model.sessions.firstOrNull { it.id == sessionId } ?: model.sessions.firstOrNull() ?: model.currentSession()
    var draft by remember { mutableStateOf("") }
    var thinking by remember { mutableStateOf(false) }
    var failedInput by remember(sessionId) { mutableStateOf<String?>(null) }
    var failureDetail by remember(sessionId) { mutableStateOf("") }
    // 失败按 code 呈现四态（档位不足 / 方法不开放 / 令牌失效 / 网关不可达），不再直接渲染服务端原文。
    var failureView by remember(sessionId) { mutableStateOf<ChatFailureView?>(null) }
    // 动作入口由契约 guidance 决定（ErrorGuidanceActions 是唯一映射）；只有桌面网关面的失败才投影。
    var failurePlan by remember(sessionId) { mutableStateOf<ErrorActionPlan?>(null) }
    // 真·打字机：streamText 是「已经呈现出来的那段」，null = 没有回复在跑。
    // 完整回复只在这轮结束时落一次盘（见 say 的 finally），避免每 tick 重写整份 sessions JSON。
    var streamText by remember { mutableStateOf<String?>(null) }
    // 本轮正文是不是真的逐片到达：真增量才标「流式接收中」，整段返回一律标「整段返回后回放」。
    var liveDelivery by remember { mutableStateOf(true) }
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
    // 输入区附件：发送前可见、可移除；附件本体只留本机 URI，不进任何网络请求体。
    var attachments by remember { mutableStateOf<List<ChatAttachment>>(emptyList()) }
    var pendingCapture by remember { mutableStateOf<Uri?>(null) }
    var attachmentNote by remember { mutableStateOf("") }
    var scanningUri by remember { mutableStateOf<String?>(null) }
    val voice = remember(context) { ChatVoiceController(context) }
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
    // 附件只在发送前存在于输入区：可见、可移除；本体只留本机 URI。
    fun addAttachment(uri: Uri, source: ChatAttachmentSource) {
        scope.launch {
            val next = ChatAttachments.read(context, uri, source)
            if (next == null) {
                attachmentNote = "读不到这个附件，没有加入"
                return@launch
            }
            val before = attachments.size
            attachments = ChatAttachmentPolicy.add(attachments, next)
            attachmentNote = when {
                attachments.size > before -> ""
                attachments.any { it.uri == next.uri } -> "这个附件已经在列表里"
                else -> "一次最多带 ${ChatAttachmentPolicy.MAX} 个附件"
            }
        }
    }
    // 票据图片一键进既有 OCR / 存单链路：存单只写本机 SQLite，附件只存本机 URI。
    fun scanToReceipt(target: ChatAttachment) {
        scanningUri = target.uri
        attachmentNote = "正在本机识别…"
        scope.launch {
            val result = ChatReceiptImport.import(context, Uri.parse(target.uri))
            scanningUri = null
            attachmentNote = when (result) {
                is ChatReceiptImport.Result.Saved -> "已生成存单 ${result.serial}（${result.title}），只写在本机"
                is ChatReceiptImport.Result.Duplicate -> "这张图已在存单 ${result.serial} 里，没有重复入库"
                ChatReceiptImport.Result.ReadFailed -> "读不到这张图，没有生成存单"
                ChatReceiptImport.Result.AttachmentFailed -> "识别完成，但本机附件复制失败，没有保存存单"
                is ChatReceiptImport.Result.Failed -> "识别失败：${result.message}"
            }
        }
    }
    val galleryPicker = rememberLauncherForActivityResult(ActivityResultContracts.PickVisualMedia()) { uri ->
        if (uri != null) addAttachment(uri, ChatAttachmentSource.GALLERY)
    }
    val filePicker = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri != null) {
            runCatching {
                context.contentResolver.takePersistableUriPermission(uri, Intent.FLAG_GRANT_READ_URI_PERMISSION)
            }
            addAttachment(uri, ChatAttachmentSource.FILE)
        }
    }
    val cameraLauncher = rememberLauncherForActivityResult(ActivityResultContracts.TakePicture()) { ok ->
        val uri = pendingCapture
        pendingCapture = null
        if (uri != null) ChatAttachments.releaseCapture(context, uri)
        if (ok && uri != null) {
            addAttachment(uri, ChatAttachmentSource.CAMERA)
        } else {
            // 取消 / 没拍成：如实说出失败并给出可执行的下一步，绝不静默，也绝不伪造一个附件。
            attachmentNote = ChatAttachments.CAPTURE_CANCELED_NOTE
        }
    }
    val listState = rememberLazyListState()
    // 官网账户域只读真实相位：不拿「是否在线」去推断「是否已绑定 / 已授权」。
    val cloud by model.cloud.status.collectAsState()
    val rows = remember(session.messages) { chatRows(session.messages, now()) }
    val rowKeys = remember(rows) { chatRowStableKeys(rows) }
    // 操作行按需出现只需要知道「哪一条是最新消息」，不必在每条消息里各算一次。
    val lastMessageIndex = remember(rows) { chatLastMessageIndex(rows) }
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
        failureView = null
        failurePlan = null
        // 发送/重发是用户明确要跟进的新轮次，即使刚才正在翻历史也回到末端。
        autoFollow = true
        // 上一条还在逐字爬就先收尾再起新的 —— 同一时刻永远只有一个回复在跑（单飞锁语义不变）。
        streamJob?.cancel()
        streamText = null
        liveDelivery = true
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
            // 真增量已经到过屏幕的那段：被取消（离开页面 / 起新轮次）时也要原样留下。
            var liveText = ""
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
                ), onDelta = { cumulative ->
                    // 增量分片来自 IO 线程；回到 UI 线程再写 Compose 状态，顺序与到达顺序一致。
                    withContext(Dispatchers.Main.immediate) {
                        liveText = cumulative
                        if (turn == myTurn && sid == sessionId) streamText = cumulative
                    }
                })
                when (outcome) {
                    is TurnOutcome.Failure -> {
                        // 四态由 code 决定；权限不足不得清凭据、不得引导重新配对，只有令牌失效才引导重新配对。
                        val view = chatFailureView(
                            code = outcome.code,
                            message = outcome.message,
                            accepted = outcome.accepted,
                            lastSuccessAtMs = maxOf(BridgeCtl.lastBeat, model.desktop.lastSync),
                        )
                        failureView = view
                        // 动作入口只由契约 guidance 决定（ErrorGuidanceActions 是唯一映射）：桌面网关面按
                        // 冻结网关码投影；供应商 / 自定义端点面读本轮真实的供应商契约投影。
                        failurePlan = chatFailurePlan(
                            outcome.source, outcome.code, model.modelRouter.lastContractError,
                        )
                        failureDetail = view.body
                        if (turn == myTurn && sid == sessionId) failedInput = text
                        nav.snack = view.title
                        return@launch
                    }
                    is TurnOutcome.Interrupted -> {
                        // 已收到的正文逐片呈现过、也必须落盘；失败卡按 accepted 语义出现（核对后重发）。
                        repliedAt = now()
                        full = outcome.text
                        source = outcome.source
                        sourceModelId = outcome.modelId
                        meta = outcome.detail
                        liveDelivery = true
                        val view = streamInterruptedView(
                            code = outcome.code,
                            message = outcome.message,
                            accepted = outcome.accepted,
                            lastSuccessAtMs = maxOf(BridgeCtl.lastBeat, model.desktop.lastSync),
                        )
                        failureView = view
                        // 中断同样是供应商面失败：下一步同样由契约 guidance 决定（核对后重发 / 稍后重试）。
                        failurePlan = chatFailurePlan(
                            outcome.source, outcome.code, model.modelRouter.lastContractError,
                        )
                        failureDetail = view.body
                        if (turn == myTurn && sid == sessionId) failedInput = text
                        nav.snack = view.title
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
                        liveDelivery = false
                    }
                    is TurnOutcome.Success -> {
                        repliedAt = now()
                        full = outcome.text
                        source = outcome.source
                        sourceModelId = outcome.modelId
                        meta = outcome.detail
                        liveDelivery = outcome.streamed
                    }
                }
                // 真增量已经逐片到过屏幕：不再按节奏回放第二遍，也不补一个假的打字机。
                if (!liveDelivery) {
                    val tick = streamDelay(full.length)
                    var i = 0
                    streamText = ""
                    while (i < full.length) {
                        i = (i + streamStep(full.length - i)).coerceAtMost(full.length)
                        streamText = full.substring(0, i)
                        delay(tick)
                    }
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
                    failureView = null
                    failurePlan = null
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
                // 增量被取消（离开页面 / 起新轮次）时，已经到过屏幕的正文同样不能凭空消失；
                // 来源按本轮真实选择写，不冒用默认的本机规则。
                if (!committed && full.isEmpty() && liveText.isNotEmpty()) runCatching {
                    model.appendMessage(sid, Message(
                        role = "assistant", text = liveText, time = now(),
                        meta = MessageSourceCodec.encode(selection, "增量输出被取消，已保留已收到的正文"),
                        sourceKey = selection.source.key, sourceModelId = selection.modelId,
                    ))
                }
                if (turn == myTurn) { streamText = null; thinking = false }
            }
        }
    }
    // 附件不随消息上传字节：随对话发出去的只有一行说明（数量与类型），这段文字与输入一样会进 relay / 自定义端点 / 桌面网关。
    fun send() {
        val text = ChatAttachmentPolicy.compose(draft.trim(), attachments)
        draft = ""; attachments = emptyList(); attachmentNote = ""; promptsExpanded = false
        say(text)
    }
    fun pickPrompt(p: String) { draft = ""; promptsExpanded = false; say(p) }
    fun toggleOverview() {
        if (isEmptySession) {
            overviewDismissedInEmpty = !overviewDismissedInEmpty
            if (overviewDismissedInEmpty) overviewInConversation = false
        } else {
            overviewInConversation = !overviewInConversation
        }
    }

    // 中性画布底色以极低透明度叠在时段底色上，不随任何旧模式变化。
    val canvasTint = mq.ground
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
            // 外壳层只补键盘：status / navigation 两侧已由 Nav.kt 的 Scaffold `padding` +
            // `consumeWindowInsets(padding)` 消费掉，这里再叠 statusBarsPadding / navigationBarsPadding
            // 是重复占位。输入区只被键盘顶起，不被底栏顶起。
            // ⚠️ 依赖：ChatScreen 只在 MargueriteApp 的 Scaffold 内渲染；脱离 Scaffold 单独渲染时
            // 状态栏 / 导航栏内边距会丢失（那种场景需要自己补 statusBarsPadding / navigationBarsPadding）。
            .imePadding(),
    ) {
        val metrics = chatLayoutMetrics(maxWidth.value.toInt())
        val contentPadding = metrics.gutterDp.dp
        Column(
            Modifier.widthIn(max = metrics.trackWidthDp.dp).fillMaxSize().align(Alignment.TopCenter),
        ) {
            // 顶栏只保留一行 48dp 的会话/设备入口（由图标按钮自身高度决定，不再额外 heightIn 56dp）。
            Row(
                Modifier.fillMaxWidth().padding(horizontal = SpaceXs),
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
                Spacer(Modifier.width(SpaceXs))
                Column(
                    Modifier.weight(1f).clip(RoundedCornerShape(CornerSmall)).clickableNoRipple { brandExpanded = !brandExpanded }.padding(horizontal = SpaceXs, vertical = SpaceHairline),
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
                        append(cloudStatusCopy(cloud).badge)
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
                    Modifier.fillMaxWidth().padding(horizontal = SpaceMd, vertical = SpaceXs),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    CapsuleAction(
                        icon = Icons.Rounded.Forum,
                        label = "会话管理",
                        hint = "${model.sessions.size} 段",
                        onClick = { manageOpen = true },
                        modifier = Modifier.weight(1f),
                    )
                    Spacer(Modifier.width(SpaceMd))
                    OtterWindow(
                        size = 120.dp,
                        state = otterState,
                        pose = otterPose,
                        outfit = MallowGrowth.latestOutfit(growth),
                        onClick = { nav.go(Route.Mallow) },
                    )
                    Spacer(Modifier.width(SpaceMd))
                    CapsuleAction(
                        icon = Icons.Rounded.Devices,
                        label = "设备状态",
                        hint = if (model.desktop.paired) "本机 · 桌面" else "仅本机",
                        onClick = { devicesOpen = true },
                        modifier = Modifier.weight(1f),
                    )
                }
                Row(Modifier.fillMaxWidth().padding(horizontal = SpaceXl), verticalAlignment = Alignment.CenterVertically) {
                    Text(
                        session.title, style = MaterialTheme.typography.titleSmall, color = mq.text,
                        maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f),
                    )
                }
                SourceLine(model, nav, Modifier.padding(top = SpaceXs))
                Row(Modifier.fillMaxWidth().padding(horizontal = SpaceLg, vertical = SpaceHairline), verticalAlignment = Alignment.CenterVertically) {
                    Text(
                        if (showOverviewCard) "今日卡已放入消息流" else "今日卡已隐藏",
                        style = MaterialTheme.typography.labelSmall, color = mq.textSoft,
                        modifier = Modifier.weight(1f),
                    )
                    Text(
                        if (showOverviewCard) "隐藏" else "显示今日卡",
                        style = MaterialTheme.typography.labelSmall, color = mq.accent,
                        modifier = Modifier.clickableNoRipple { toggleOverview() }.padding(horizontal = SpaceSm, vertical = SpaceSm),
                    )
                    Text(
                        "查看明细",
                        style = MaterialTheme.typography.labelSmall, color = mq.accent,
                        modifier = Modifier.clickableNoRipple { overviewOpen = true }.padding(horizontal = SpaceSm, vertical = SpaceSm),
                    )
                }
            }
            // 消息区：可滚动的内容层。底边留 SpaceLg，最后一条与输入区之间不再靠 18dp 裸值。
            LazyColumn(
                Modifier.weight(1f).fillMaxWidth(),
                state = listState,
                contentPadding = PaddingValues(start = contentPadding, end = contentPadding, top = SpaceSm, bottom = SpaceLg),
            ) {
                if (isEmptySession) item(key = "chat-empty-guide") {
                    Column(Modifier.fillMaxWidth().padding(top = SpaceXl, start = SpaceXs, end = SpaceXs, bottom = SpaceSm)) {
                        Text("云海里从一个短句开始", style = MaterialTheme.typography.headlineSmall, color = mq.text)
                        Spacer(Modifier.height(SpaceSm))
                        Text(HOME_EMPTY_STATE_LINE, style = MaterialTheme.typography.bodyMedium, color = mq.textSoft)
                        Spacer(Modifier.height(SpaceSm))
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            Icon(Icons.Rounded.Lightbulb, null, Modifier.size(16.dp), tint = mq.accent)
                            Spacer(Modifier.width(SpaceXs))
                            Text("可以这样开口 ↓", style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
                        }
                    }
                }
                if (showOverviewCard) item(key = "chat-today-artifact") {
                    // 今日卡只在空会话或用户主动打开时进入消息流；数字仍来自本机真实台账。
                    Box(Modifier.padding(vertical = SpaceXs)) {
                        TodayArtifactCard(model, onOpen = { overviewOpen = true }, onDownload = { exportOverview() })
                    }
                }
                itemsIndexed(
                    items = rows,
                    key = { index, row -> sessionId to rowKeys[index] },
                ) { index, row ->
                    when (row) {
                        is ChatRow.Day -> DaySeparator(row.label)
                        is ChatRow.Msg -> {
                            val displayMessage = row.m.copy(meta = MessageSourceCodec.actionMeta(row.m.meta))
                            val structured = remember(row.m.text, row.m.meta) { StructuredCards.fromMessage(displayMessage) }
                            // 操作行按需展开：最新一条自动显示；历史消息不占位，
                            // 点选 / 长按该条后展开（复制 / 重发 / 删会话一项不少）。
                            // 失败轮的重试入口归 FailedTurnBubble（accepted 语义不许在这里被绕过）。
                            var selected by remember(row.m.role, row.m.time, row.m.text) { mutableStateOf(false) }
                            val actions = chatMessageActions(
                                role = row.m.role,
                                isLastMessage = index == lastMessageIndex,
                                turnRunning = thinking,
                                hasText = row.m.text.isNotEmpty(),
                                failureCardPending = failedInput != null,
                                selected = selected,
                            )
                            if (structured != null) {
                                Column(Modifier.fillMaxWidth().messageSelectable { selected = !selected }) {
                                    app.marguerite.phone.messageSource(row.m)?.let { marker ->
                                        Text(marker.label(), style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
                                    }
                                    StructuredResultCard(
                                        result = structured,
                                        onNotice = { nav.snack = it },
                                        modifier = Modifier.fillMaxWidth().padding(vertical = SpaceXs),
                                    )
                                    MessageOperationRow(
                                        actions = actions,
                                        onCopy = { clipboard.setText(AnnotatedString(row.m.text)); nav.snack = "已复制" },
                                        onResend = { say(row.m.text, appendUser = false) },
                                        onDelete = { pendingDeleteSession = session },
                                    )
                                }
                            } else {
                                MessageBubble(
                                    row.m.copy(meta = MessageSourceCodec.actionMeta(row.m.meta)),
                                    availableWidthDp = metrics.listContentWidthDp,
                                    actions = actions,
                                    onToggleSelect = { selected = !selected },
                                    sourceLabel = app.marguerite.phone.messageSource(row.m)?.label()
                                        ?: if (row.m.role == "assistant" && row.m.sourceKey.isBlank() && row.m.meta.isBlank()) "历史消息（来源未记录）" else null,
                                    onCopy = { clipboard.setText(AnnotatedString(it)); nav.snack = "已复制" },
                                    onDelete = { pendingDeleteSession = session },
                                    onResend = { text -> say(text, appendUser = false) },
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
                    if (partial.isNullOrEmpty()) TypingBubble() else StreamBubble(partial, liveDelivery)
                }
                val failedText = failedInput
                if (failedText != null && !thinking) item(key = "chat-failed-turn") {
                    FailedTurnBubble(
                        detail = failureDetail,
                        view = failureView,
                        plan = failurePlan,
                        onRetry = { say(failedText, appendUser = false) },
                        onCancel = { failedInput = null; failureDetail = ""; failureView = null; failurePlan = null },
                        onAction = { action ->
                            when (action) {
                                ChatFailureAction.OPEN_DEVICE_STATUS -> devicesOpen = true
                                ChatFailureAction.OPEN_PAIRING -> nav.go(Route.Pairing)
                                ChatFailureAction.NONE -> {}
                            }
                        },
                        onEntry = { entry ->
                            when (entry) {
                                ErrorActionEntry.OPEN_DEVICE_STATUS -> devicesOpen = true
                                ErrorActionEntry.OPEN_PAIRING, ErrorActionEntry.OPEN_GATEWAY_ADDRESS -> nav.go(Route.Pairing)
                                else -> {}
                            }
                        },
                    )
                }
            }
            if (isEmptySession || promptsExpanded) {
                PromptSuggestionStrip(
                    onPick = { pickPrompt(it) },
                    modifier = Modifier.fillMaxWidth().padding(horizontal = contentPadding),
                )
                Spacer(Modifier.height(SpaceSm))
            }
            // 输入区：与消息区分层，底边不再被悬浮底栏顶起（底栏在键盘可见时由 Nav.kt 收起）。
            Column(
                Modifier.fillMaxWidth().onSizeChanged { composerHeightPx = it.height }
                    .padding(horizontal = contentPadding, vertical = SpaceSm),
            ) {
                // 语音状态的如实说明只在非空闲时出现；附件条只在有附件时出现。
                ChatVoiceStatusRow(voice, draft, Modifier.fillMaxWidth())
                if (attachments.isNotEmpty()) {
                    ChatAttachmentStrip(
                        attachments = attachments,
                        busyUri = scanningUri,
                        note = attachmentNote,
                        onRemove = { attachments = ChatAttachmentPolicy.remove(attachments, it) },
                        onScan = { scanToReceipt(it) },
                        modifier = Modifier.fillMaxWidth(),
                    )
                } else if (attachmentNote.isNotBlank()) {
                    Text(attachmentNote, style = MaterialTheme.typography.labelSmall, color = mq.textSoft)
                }
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.Bottom) {
                    Box(
                        Modifier.size(46.dp).lifted(CircleShape).clip(CircleShape).background(mq.surface).clickableNoRipple { addOpen = true },
                        contentAlignment = Alignment.Center,
                    ) { Icon(Icons.Rounded.Add, "添加", Modifier.size(22.dp), tint = mq.accent) }
                    if (!isEmptySession) {
                        Spacer(Modifier.width(SpaceXs))
                        Box(
                            Modifier.size(46.dp).clip(CircleShape)
                                .then(if (promptsExpanded) Modifier.background(mq.accentSoft) else Modifier)
                                .clickableNoRipple { promptsExpanded = !promptsExpanded },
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
                    Spacer(Modifier.width(SpaceSm))
                    BasicTextField(
                        value = draft, onValueChange = { draft = it },
                        modifier = Modifier.weight(1f).heightIn(min = 46.dp).lifted(RoundedCornerShape(CornerPill)).clip(RoundedCornerShape(CornerPill)).background(if (mq.dark) mq.surfaceAlt else mq.surface).padding(horizontal = SpaceLg, vertical = SpaceMd),
                        textStyle = MaterialTheme.typography.bodyMedium.copy(color = mq.text),
                        cursorBrush = SolidColor(mq.accent),
                        keyboardOptions = KeyboardOptions(imeAction = ImeAction.Send), keyboardActions = KeyboardActions(onSend = { send() }),
                        maxLines = 5,
                        decorationBox = { inner -> Box { if (draft.isEmpty()) Text(homeComposerHint(model.assistantName), style = MaterialTheme.typography.bodyMedium, color = mq.textFaint); inner() } }
                    )
                    Spacer(Modifier.width(SpaceSm))
                    ChatVoiceInput(controller = voice, draft = draft, onTranscript = { draft = it })
                    Spacer(Modifier.width(SpaceXs))
                    val sendable = draft.isNotBlank() || attachments.isNotEmpty()
                    Box(
                        Modifier.size(46.dp).clip(CircleShape).background(if (sendable) mq.accent else mq.line).clickableNoRipple { send() }, contentAlignment = Alignment.Center
                    ) { Icon(Icons.AutoMirrored.Rounded.Send, "发送", Modifier.size(20.dp), tint = if (sendable) mq.onAccent else mq.textFaint) }
                }
            }
        }
    }
    if (addOpen) {
        ModalBottomSheet(onDismissRequest = { addOpen = false }, sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true), containerColor = mq.surface) {
            Column(Modifier.fillMaxWidth().verticalScroll(rememberScrollState()).padding(horizontal = SpaceLg).padding(bottom = SpaceXl)) {
                Text("添加到对话", style = MaterialTheme.typography.headlineSmall, color = mq.text)
                Spacer(Modifier.height(SpaceXsPlus))
                Text("每一样都直接进本机数据，不经过云端。", style = MaterialTheme.typography.bodySmall, color = mq.textSoft)
                Spacer(Modifier.height(SpaceSm))
                RowAction(Icons.Rounded.EditNote, "记一条", "事实 / 偏好 / 承诺 / 灵感", { addOpen = false; sheet = ChatSheet.MEMORY }, tint = Green)
                RowAction(Icons.Rounded.AddTask, "建任务", "可以带步骤、截止时间和提醒", { addOpen = false; sheet = ChatSheet.TASK })
                RowAction(Icons.Rounded.Schedule, "定提醒", "建一个今晚到点的任务", { addOpen = false; sheet = ChatSheet.TASK }, tint = Amber)
                RowAction(Icons.AutoMirrored.Rounded.FactCheck, "加证据", "来源、快照和结论一起放进来", { addOpen = false; sheet = ChatSheet.EVIDENCE })
                RowAction(Icons.Rounded.Share, "交接便签", "把这件事带到桌面端去做", { addOpen = false; draft = "交接 " }, tint = BlueBright)
                RowAction(Icons.Rounded.Forum, "新会话", "换一段干净的对话", { addOpen = false; val s = model.newSession("与 ${model.assistantName} 的对话"); sessionId = s.id })
                Spacer(Modifier.height(SpaceXsPlus))
                Text(
                    "附件本体只留在这台手机；发送时只把一行说明文字（数量与类型）带进消息。",
                    style = MaterialTheme.typography.labelSmall, color = mq.textFaint,
                )
                RowAction(Icons.Rounded.Image, "相册图片", "选一张图片，发送前可移除", {
                    addOpen = false
                    galleryPicker.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly))
                })
                RowAction(Icons.Rounded.CameraAlt, "拍照", "用系统相机拍一张，只留本机", {
                    addOpen = false
                    // 预检不过就不发 Intent：系统声明没相机、没有能接 IMAGE_CAPTURE 的应用、或实际相机设备数为 0 时，
                    // 发了也只会让系统相机崩溃并连带把本应用踢回桌面（实测 AVD）。
                    if (!ChatAttachments.cameraAvailable(context)) {
                        attachmentNote = ChatAttachments.NO_CAMERA_NOTE
                    } else {
                        val uri = captureOutput(context, newId())
                        if (uri == null) {
                            attachmentNote = "相机附件目录不可用，没能开始拍照"
                        } else {
                            ChatAttachments.grantCapture(context, uri)
                            pendingCapture = uri
                            try {
                                cameraLauncher.launch(uri)
                            } catch (_: ActivityNotFoundException) {
                                pendingCapture = null
                                ChatAttachments.releaseCapture(context, uri)
                                attachmentNote = ChatAttachments.CAPTURE_LAUNCH_FAILED_NOTE
                            }
                        }
                    }
                }, tint = Amber)
                RowAction(Icons.Rounded.AttachFile, "选文件", "任何文件，只记本机 URI", {
                    addOpen = false
                    filePicker.launch(arrayOf("*/*"))
                }, tint = BlueBright)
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

/** 状态光晕呼吸相位；系统动画关闭时不启动无限动画，直接停在起始帧（终态）。 */
@Composable
private fun otterPulse(): Float {
    if (rememberReduceMotion()) return 0f
    val transition = rememberInfiniteTransition(label = "otterWindow")
    val pulse by transition.animateFloat(
        0f, 1f, infiniteRepeatable(tween(MotionPulse, easing = LinearEasing), RepeatMode.Reverse), label = "pulse",
    )
    return pulse
}

/**
 * 圆形玻璃窗：虹彩珍珠环 + 白缝 + 内盘渐变 + 左上高光，外圈一圈随状态呼吸的光晕。
 * 窗里是 Mallow 的半身（待机）或打字工作位（正在生成回复 / 有任务进行中）。
 */
@Composable
internal fun OtterWindow(size: Dp, state: MallowState, pose: MallowPose, outfit: String?, onClick: () -> Unit) {
    val mq = LocalMq.current
    val pulse = otterPulse()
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
            .padding(horizontal = SpaceSm, vertical = SpaceMd),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(SpaceXs),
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
                .padding(horizontal = SpaceLg).padding(bottom = SpaceXxl),
        ) {
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                Column(Modifier.weight(1f)) {
                    Text("会话管理", style = MaterialTheme.typography.headlineSmall, color = mq.text)
                    Spacer(Modifier.height(SpaceHairline))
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
            Spacer(Modifier.height(SpaceMd))
            MqField(
                value = query, onValueChange = { query = it },
                placeholder = "搜索标题或对话内容",
            )
            Spacer(Modifier.height(SpaceMd))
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
                                modifier = Modifier.weight(1f).clip(RoundedCornerShape(CornerSmall)).background(mq.surface).padding(horizontal = SpaceSmPlus, vertical = SpaceSm),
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
                Spacer(Modifier.height(SpaceSmPlus))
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
    // 官网一格按真实相位说话：已登录但云端不可用/已过期时不得被写成「未绑定」。
    val cloud by model.cloud.status.collectAsState()
    val items = listOf(
        Triple("本机", true, "规则驱动，不联网"),
        Triple("桌面", model.desktop.paired, if (model.desktop.paired) "已配对" else "未配对"),
        Triple("官网", cloud.phase == CloudPhase.ONLINE, cloudStatusCopy(cloud).badge)
    )
    Row(modifier.fillMaxWidth().padding(horizontal = SpaceXl), horizontalArrangement = Arrangement.spacedBy(SpaceMd)) {
        items.forEach { (label, on, hint) ->
            Row(
                Modifier.clip(RoundedCornerShape(50)).clickableNoRipple { if (label == "桌面") nav.go(Route.Pairing) else if (label == "官网") nav.go(Route.Account) }.padding(horizontal = SpaceSm, vertical = SpaceXs),
                verticalAlignment = Alignment.CenterVertically
            ) {
                Box(Modifier.size(6.dp).background(if (on) Green else mq.textFaint, CircleShape)); Spacer(Modifier.width(SpaceXs))
                Text(label, style = MaterialTheme.typography.labelSmall, color = if (on) mq.textSoft else mq.textFaint)
                Spacer(Modifier.width(SpaceXs))
                Text(hint, style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
            }
        }
    }
}

/**
 * 按需展开入口：点选或长按切换该条消息的操作行。
 * 点击与长按语义都注册（读屏也能触发），不画涟漪——与本页其他入口一致。
 */
@OptIn(ExperimentalFoundationApi::class)
private fun Modifier.messageSelectable(onToggle: () -> Unit): Modifier = this.combinedClickable(
    interactionSource = null,
    indication = null,
    onClick = onToggle,
    onLongClick = onToggle,
)

@Composable
fun MessageBubble(
    m: Message,
    availableWidthDp: Int,
    actions: ChatMessageActions,
    onCopy: (String) -> Unit,
    onDelete: () -> Unit,
    onMeta: ((Message) -> Unit)? = null,
    onResend: (String) -> Unit = {},
    onToggleSelect: () -> Unit = {},
    sourceLabel: String? = null,
) {
    val mq = LocalMq.current
    val mine = m.role == "user"
    // 气泡宽度来自列表真实可用宽（chatLayoutMetrics 给出），不再每条消息再套一层 BoxWithConstraints。
    val bubbleMax = chatBubbleWidthDp(availableWidthDp, mine).dp
    Column(
        Modifier.fillMaxWidth().padding(vertical = SpaceSm),
        horizontalAlignment = if (mine) Alignment.End else Alignment.Start,
    ) {
        // 名称行兼来源行：头像 / 角色 / 来源 / 时间。来源标签如实标注，窄屏过长时省略号收尾。
        // 同时是按需展开入口：点选或长按这一行（或气泡）即展开该条的操作行。
        Row(
            Modifier.messageSelectable(onToggleSelect),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            if (!mine) { MallowAvatar(18.dp, MallowState.IDLE); Spacer(Modifier.width(SpaceXs)) }
            Text(if (mine) "你" else "助理", style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
            if (!mine && sourceLabel != null) {
                Spacer(Modifier.width(SpaceXs))
                Text(sourceLabel, style = MaterialTheme.typography.labelSmall, color = mq.accent, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
            Spacer(Modifier.width(SpaceXs)); Text(fmtTime(m.time, "HH:mm"), style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
        }
        Spacer(Modifier.height(SpaceXs))
        val bubble = RoundedCornerShape(CornerBubble)
        Column(
            Modifier.widthIn(max = bubbleMax)
                .then(if (!mine) Modifier.lifted(bubble, 6.dp) else Modifier)
                .clip(bubble)
                // 承载文字的层必须是实底：用户气泡用 accentSoft 令牌（100% 实底），不再用 14%/26% 的半透明叠色。
                .background(if (mine) mq.accentSoft else if (mq.dark) mq.surfaceAlt else mq.surface)
                .messageSelectable(onToggleSelect)
                .padding(horizontal = SpaceLg, vertical = SpaceMd),
        ) {
            SelectionContainer {
                Column(verticalArrangement = Arrangement.spacedBy(SpaceXs)) {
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
            Spacer(Modifier.height(SpaceXs))
            val color = if (mine) mq.textSoft else mq.accent
            Row(
                // 11px 元信息层不低于 92% 实底：chip 底用 surfaceAlt 令牌，不再用 12%/16% 半透明。
                Modifier.clip(RoundedCornerShape(50)).background(mq.surfaceAlt)
                    .then(if (onMeta != null) Modifier.clickableNoRipple { onMeta(m) } else Modifier)
                    .padding(horizontal = SpaceMd, vertical = SpaceXs),
                verticalAlignment = Alignment.CenterVertically
            ) {
                Box(Modifier.size(6.dp).background(color, CircleShape)); Spacer(Modifier.width(SpaceXs))
                Text(m.meta + if (onMeta != null) " ›" else "", style = MaterialTheme.typography.labelSmall, color = color)
            }
        }
        // 操作行按需出现：历史消息不占位；最新一条确有可执行动作时才画这一行。
        MessageOperationRow(
            actions = actions,
            onCopy = { onCopy(m.text) },
            onResend = { onResend(m.text) },
            onDelete = onDelete,
        )
    }
}

/** 操作行只在 [ChatMessageActions.showRow] 为真时出现；出现时仍保 48dp 触控高度。 */
@Composable
fun MessageOperationRow(actions: ChatMessageActions, onCopy: () -> Unit, onResend: () -> Unit, onDelete: () -> Unit) {
    if (!actions.showRow) return
    val mq = LocalMq.current
    Row(Modifier.padding(top = SpaceHairline), verticalAlignment = Alignment.CenterVertically) {
        if (actions.canCopy) {
            Text("复制", style = MaterialTheme.typography.labelSmall, color = mq.accent, modifier = Modifier.heightIn(min = 48.dp).clickableNoRipple(onCopy).padding(horizontal = SpaceMd, vertical = SpaceMd))
        }
        if (actions.canResend) {
            Text(
                "重发",
                style = MaterialTheme.typography.labelSmall,
                color = mq.accent,
                modifier = Modifier.heightIn(min = 48.dp).clickableNoRipple(onResend).padding(horizontal = SpaceMd, vertical = SpaceMd),
            )
        }
        // 当前持久化模型只有整段会话删除；这里明确写“删会话”，不伪装成单条消息删除。
        if (actions.canDelete) {
            Text("删会话", style = MaterialTheme.typography.labelSmall, color = mq.textFaint, modifier = Modifier.heightIn(min = 48.dp).clickableNoRipple(onDelete).padding(horizontal = SpaceMd, vertical = SpaceMd))
        }
    }
}

@Composable
private fun MessageCodeBlock(text: String, language: String?) {
    val mq = LocalMq.current
    val shape = RoundedCornerShape(CornerChip)
    Column(
        Modifier.fillMaxWidth().padding(vertical = SpaceHairline).clip(shape)
            .background(if (mq.dark) Ink else mq.surfaceAlt)
            .padding(SpaceMd),
    ) {
        if (!language.isNullOrBlank()) {
            Text(language, style = MaterialTheme.typography.labelSmall, color = mq.textFaint, maxLines = 1)
            Spacer(Modifier.height(SpaceXs))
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
        Modifier.fillMaxWidth().padding(vertical = SpaceHairline).clip(shape)
            .background(if (mq.dark) Ink else mq.surfaceAlt)
            .padding(SpaceMd),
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


/**
 * 会话失败气泡的 guidance 投影（[ErrorGuidanceActions] 是唯一映射，这里**不**另写码表）：
 *  - 桌面网关面：按冻结网关码投影，四态呈现与既有入口一个字节未动；
 *  - 供应商 / 自定义端点面：读本轮真实的供应商契约投影（[ModelTurnRouter.lastContractError]），
 *    供应商错误**永不**要求重新配对（设备令牌与供应商 API Key 是两回事）；
 *  - 本轮没有契约投影：不猜，保持 null。
 */
internal fun chatFailurePlan(
    source: ModelSource,
    code: String,
    contractError: ContractError?,
): ErrorActionPlan? = when {
    source == ModelSource.DESKTOP -> ErrorGuidanceActions.planForGatewayCode(code)
    contractError != null -> ErrorGuidanceActions.planFor(contractError)
    else -> null
}

/**
 * 失败轮的四态呈现（档位不足 / 方法不开放 / 令牌失效 / 网关不可达）。
 * 文案与 accepted 语义全部来自 [chatFailureView]，这里只负责按需画出动作；
 * [plan] 给出时，动作入口一律由契约 guidance 决定（[ErrorGuidanceActions] 是唯一映射），
 * 手机端做不到的只如实说明、不画按钮。
 * internal 而非 private：会话页排版测试要直接渲染四态，钉住「排版重做没有改动诚实口径」。
 */
@Composable
internal fun FailedTurnBubble(
    detail: String = "",
    view: ChatFailureView? = null,
    plan: ErrorActionPlan? = null,
    onRetry: () -> Unit,
    onCancel: () -> Unit = {},
    onAction: (ChatFailureAction) -> Unit = {},
    onEntry: (ErrorActionEntry) -> Unit = {},
) {
    val mq = LocalMq.current
    Column(Modifier.fillMaxWidth().padding(vertical = SpaceSm)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Box(Modifier.size(6.dp).background(Red, CircleShape))
            Spacer(Modifier.width(SpaceSm))
            Column(Modifier.weight(1f)) {
                if (view != null) {
                    Text(view.title, style = MaterialTheme.typography.titleSmall, color = mq.text)
                    Spacer(Modifier.height(SpaceHairline))
                }
                Text(
                    if (detail.isBlank()) "本轮未完成，已保留已有内容；未生成伪造 assistant 回复。" else detail,
                    style = MaterialTheme.typography.bodySmall,
                    color = mq.textSoft,
                )
                val note = plan?.let { errorActionNote(it.entry) }.orEmpty()
                if (note.isNotEmpty()) {
                    Spacer(Modifier.height(SpaceHairline))
                    Text(note, style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
                }
            }
        }
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) {
            // 可行动入口：设备状态（看本机档位 / 最后成功心跳）或配对页，两者都是本页真实存在的动作。
            if (plan == null) {
                if (view != null && view.action != ChatFailureAction.NONE) {
                    Text(
                        view.actionLabel,
                        style = MaterialTheme.typography.labelLarge,
                        color = mq.accent,
                        modifier = Modifier.heightIn(min = 48.dp).clickableNoRipple { onAction(view.action) }.padding(horizontal = SpaceMd, vertical = SpaceMd),
                    )
                }
            } else {
                errorActionEntries(plan, CHAT_ERROR_ENTRIES).forEach { entry ->
                    Text(
                        errorActionLabel(entry),
                        style = MaterialTheme.typography.labelLarge,
                        color = mq.accent,
                        modifier = Modifier.heightIn(min = 48.dp).clickableNoRipple { onEntry(entry) }.padding(horizontal = SpaceMd, vertical = SpaceMd),
                    )
                }
            }
            Text(
                "关闭",
                style = MaterialTheme.typography.labelLarge,
                color = mq.textFaint,
                modifier = Modifier.heightIn(min = 48.dp).clickableNoRipple(onCancel).padding(horizontal = SpaceMd, vertical = SpaceMd),
            )
            Text(
                if (view?.accepted == true) "核对后重发" else "重试本轮",
                style = MaterialTheme.typography.labelLarge,
                color = mq.accent,
                modifier = Modifier.heightIn(min = 48.dp).clickableNoRipple(onRetry).padding(horizontal = SpaceMd, vertical = SpaceMd),
            )
        }
    }
}

/** 会话页真的能执行的错误动作入口：设备状态抽屉与配对页都在本页真实存在。 */
private val CHAT_ERROR_ENTRIES: Set<ErrorActionEntry> = setOf(
    ErrorActionEntry.OPEN_PAIRING,
    ErrorActionEntry.OPEN_GATEWAY_ADDRESS,
    ErrorActionEntry.OPEN_DEVICE_STATUS,
)

@Composable
fun TypingBubble() {
    val mq = LocalMq.current
    Row(Modifier.padding(vertical = SpaceSm), verticalAlignment = Alignment.CenterVertically) {
        // 思考态动态头像：Mallow 侧头 + 漂浮点（与消息头像同一形象）。
        MallowAvatar(20.dp, MallowState.THINKING); Spacer(Modifier.width(SpaceMd))
        Box(Modifier.lifted(RoundedCornerShape(CornerBubble), 6.dp).clip(RoundedCornerShape(CornerBubble)).background(if (mq.dark) mq.surfaceAlt else mq.surface).padding(horizontal = SpaceLg, vertical = SpaceMd)) {
            TypingDots(Modifier.height(SpaceMd))
        }
    }
}

/**
 * 正在呈现中的气泡：正文用已经到达的那段，末尾一条品牌色光标。
 * 标签如实区分两种送达：真增量写「流式接收中」，整段返回后的本地回放写「整段返回后回放」，
 * 回放绝不冒充增量。它不是台账里的消息 —— 走完才由 say() 落一条完整的 assistant 消息。
 */
@Composable
fun StreamBubble(text: String, streamed: Boolean = true) {
    val mq = LocalMq.current
    val shape = RoundedCornerShape(CornerBubble)
    Column(Modifier.fillMaxWidth().padding(vertical = SpaceSm)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            MallowAvatar(20.dp, MallowState.THINKING)
            Spacer(Modifier.width(SpaceMd))
            Text(ReplyDelivery.streamBubbleLabel(streamed), style = MaterialTheme.typography.labelSmall, color = mq.accent)
        }
        Spacer(Modifier.height(SpaceXs))
        Box(
            Modifier.fillMaxWidth().padding(start = SpaceXxl).lifted(shape, 6.dp).clip(shape)
                .background(if (mq.dark) mq.surfaceAlt else mq.surface).padding(horizontal = SpaceLg, vertical = SpaceMd)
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
    val shape = RoundedCornerShape(CornerSheet)
    // 卡片只保留一层外壳：横幅 / 统计 / 页脚三段各自一段内边距，不再叠一层 8dp 外框内边距。
    Column(
        Modifier.fillMaxWidth()
            .lifted(shape)
            .clip(shape)
            .background(mq.surface)
            .clickableNoRipple(onOpen),
    ) {
        // 来源横幅：天蓝→墨黑渐变（app-ui 装饰色），白字来源说明。
        Box(
            Modifier.fillMaxWidth()
                .background(Brush.verticalGradient(listOf(AppSky, Ink)))
                .padding(horizontal = SpaceLg, vertical = SpaceMd),
        ) {
            Text(
                "读本机任务与证据台账：全量本地计数，按状态归类，并与你的记录逐条核对。",
                style = MaterialTheme.typography.bodySmall, color = WhiteColor,
            )
        }
        Row(
            Modifier.fillMaxWidth().background(Ink).padding(SpaceMd),
            horizontalArrangement = Arrangement.spacedBy(SpaceSm),
        ) {
            ArtifactStat("完成", counts.done.toString(), "件任务", WhiteColor, Modifier.weight(1f))
            ArtifactStat("待核验", counts.check.toString(), "条证据", WhiteColor, Modifier.weight(1f))
            ArtifactStat("记住", counts.memories.toString(), "条记忆", Green, Modifier.weight(1f))
        }
        Row(
            Modifier.fillMaxWidth().padding(horizontal = SpaceLg, vertical = SpaceMd),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Icon(Icons.Rounded.Lightbulb, null, Modifier.size(18.dp), tint = mq.accent)
            Spacer(Modifier.width(SpaceSm))
            Column(Modifier.weight(1f)) {
                Text("今日概览", style = MaterialTheme.typography.titleSmall, color = mq.text)
                Text("Artifact · 点开看明细", style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
            }
            // 圆形下载按钮：把今日概览存成 Markdown 文件。
            Box(
                Modifier.size(38.dp).clip(CircleShape).background(mq.accentSoft).clickableNoRipple(onDownload),
                contentAlignment = Alignment.Center,
            ) { Icon(Icons.Rounded.Download, "下载今日概览", Modifier.size(20.dp), tint = mq.accent) }
            Spacer(Modifier.width(SpaceXs))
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
        Column(Modifier.fillMaxWidth().verticalScroll(rememberScrollState()).padding(horizontal = SpaceLg).padding(bottom = SpaceXxl)) {
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                Column(Modifier.weight(1f)) {
                    Text("今日概览", style = MaterialTheme.typography.headlineSmall, color = mq.text)
                    Spacer(Modifier.height(SpaceHairline))
                    Text("生成于 ${fmtTime(now(), "HH:mm")} · 数字来自本机台账", style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
                }
                // 圆形下载按钮
                Box(
                    Modifier.size(48.dp).clip(CircleShape).background(mq.accent).clickableNoRipple(onDownload),
                    contentAlignment = Alignment.Center,
                ) { Icon(Icons.Rounded.Download, "下载今日概览", Modifier.size(22.dp), tint = mq.onAccent) }
            }
            Spacer(Modifier.height(SpaceMd))
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(SpaceSm)) {
                OverviewTile("已完成", counts.done, "件任务", mq.text, Modifier.weight(1f))
                OverviewTile("待核验", counts.check, "条证据", Strike, Modifier.weight(1f))
                OverviewTile("记住", counts.memories, "条记忆", if (mq.dark) Green else GreenDeep, Modifier.weight(1f))
            }
            Spacer(Modifier.height(SpaceMd))
            SectionLabel("待核验证据 · ${counts.check} 条", Modifier.padding(top = SpaceSm)) {
                Text("去核验 ›", style = MaterialTheme.typography.labelSmall, color = mq.accent, modifier = Modifier.clickableNoRipple { go(Route.Evidence) }.padding(SpaceXs))
            }
            OverviewList(if (pending.isEmpty()) emptyList() else pending.take(5).map { it.title })
            SectionLabel("未完成任务 · ${counts.open} 件", Modifier.padding(top = SpaceMd)) {
                Text("去看任务 ›", style = MaterialTheme.typography.labelSmall, color = mq.accent, modifier = Modifier.clickableNoRipple { go(Route.Tasks) }.padding(SpaceXs))
            }
            OverviewList(if (open.isEmpty()) emptyList() else open.take(5).map { it.title + if (it.due > 0) " · " + fmtTime(it.due, "M月d日 HH:mm") else "" })
            SectionLabel("已完成任务 · ${counts.done} 件", Modifier.padding(top = SpaceMd))
            OverviewList(if (done.isEmpty()) emptyList() else done.take(5).map { it.title })
            SectionLabel("最近记住的 · ${counts.memories} 条", Modifier.padding(top = SpaceMd)) {
                Text("全部记忆 ›", style = MaterialTheme.typography.labelSmall, color = mq.accent, modifier = Modifier.clickableNoRipple { go(Route.MemoryAll()) }.padding(SpaceXs))
            }
            OverviewList(if (memories.isEmpty()) emptyList() else memories.take(5).map { it.text })
            Spacer(Modifier.height(SpaceSmPlus))
            Text("下载后得到一份 Markdown 文件，内容与这里的明细一致。", style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
        }
    }
}

@Composable
private fun OverviewTile(label: String, value: Int, unit: String, valueColor: Color, modifier: Modifier = Modifier) {
    val mq = LocalMq.current
    val shape = RoundedCornerShape(CornerBubble)
    Column(modifier.lifted(shape).clip(shape).background(mq.surface).padding(SpaceMd)) {
        Text(label, style = MaterialTheme.typography.labelSmall, color = mq.textSoft)
        Spacer(Modifier.height(SpaceXs))
        Text(value.toString(), style = MaterialTheme.typography.headlineSmall.copy(fontWeight = FontWeight.Bold), color = valueColor)
        Text(unit, style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
    }
}

/** 明细列表：白卡里逐行列出；没有条目时只写一行「暂无」。 */
@Composable
private fun OverviewList(items: List<String>) {
    val mq = LocalMq.current
    if (items.isEmpty()) {
        Text("暂无", style = MaterialTheme.typography.bodySmall, color = mq.textFaint, modifier = Modifier.padding(start = SpaceXs, top = SpaceXs))
        return
    }
    val shape = RoundedCornerShape(CornerBubble)
    Column(Modifier.fillMaxWidth().lifted(shape).clip(shape).background(mq.surface).padding(horizontal = SpaceLg, vertical = SpaceHairline)) {
        items.forEachIndexed { i, text ->
            if (i > 0) Box(Modifier.fillMaxWidth().height(1.dp).background(mq.line.copy(alpha = 0.55f)))
            Row(Modifier.fillMaxWidth().padding(vertical = SpaceSm), verticalAlignment = Alignment.CenterVertically) {
                Box(Modifier.size(6.dp).background(mq.accent, CircleShape))
                Spacer(Modifier.width(SpaceSmPlus))
                Text(text, style = MaterialTheme.typography.bodyMedium, color = mq.text)
            }
        }
    }
}

@Composable
private fun ArtifactStat(label: String, value: String, sub: String, valueColor: Color, modifier: Modifier = Modifier) {
    Column(
        modifier.clip(RoundedCornerShape(CornerSmall)).background(ArtifactTileBg).padding(SpaceMd),
    ) {
        Text(label, style = MaterialTheme.typography.labelSmall, color = ArtifactTileLabel)
        Spacer(Modifier.height(SpaceXs))
        Text(value, style = MaterialTheme.typography.headlineSmall.copy(fontWeight = FontWeight.Bold), color = valueColor)
        Spacer(Modifier.height(SpaceHairline))
        Text(sub, style = MaterialTheme.typography.labelSmall, color = ArtifactTileLabel)
    }
}
