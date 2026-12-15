package app.marguerite.phone.ui

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.OutlinedTextField
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Block
import androidx.compose.material.icons.rounded.Call
import androidx.compose.material.icons.rounded.ContentCopy
import androidx.compose.material.icons.rounded.Image
import androidx.compose.material.icons.rounded.Notifications
import androidx.compose.material.icons.rounded.ReceiptLong
import androidx.compose.material.icons.rounded.Send
import androidx.compose.material.icons.rounded.Share
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import app.marguerite.phone.Artifacts
import app.marguerite.phone.fmtTime
import app.marguerite.phone.handoff.CardAction
import app.marguerite.phone.handoff.CardKind
import app.marguerite.phone.handoff.CardState
import app.marguerite.phone.handoff.HandoffCardMapper
import app.marguerite.phone.handoff.HandoffIntents
import app.marguerite.phone.handoff.LaunchResult
import app.marguerite.phone.handoff.StructuredResult
import app.marguerite.phone.handoff.userMessage
import app.marguerite.phone.handoff.FinanceGuard
import app.marguerite.phone.handoff.StructuredMessageParser
import app.marguerite.phone.reminders.ReminderScheduler
import app.marguerite.phone.reminders.ReminderTrigger
import app.marguerite.phone.reminders.ReminderStore
import app.marguerite.phone.newId
import android.net.Uri
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.File
import java.io.IOException

/** 交接图片的 SAF 读取与私有目录复制；调用方在主线程等待结果，文件 IO 全部在 IO 调度器。 */
object HandoffImageCopier {
    suspend fun copy(context: Context, uri: Uri): File {
        var target: File? = null
        return try {
            withContext(Dispatchers.IO) {
                val destination = File(
                    Artifacts.dir(context.applicationContext),
                    "handoff-${System.currentTimeMillis()}-${newId()}.jpg",
                ).also { target = it }
                context.contentResolver.openInputStream(uri)?.use { input ->
                    destination.outputStream().use { output -> input.copyTo(output) }
                } ?: throw IOException("无法读取所选图片")
                destination
            }
        } catch (error: Exception) {
            // 包括 CancellationException 与切回主线程时的取消：在 IO 中删除未交付文件后原样抛出。
            // NonCancellable 只用于这一小段必要清理，不继续读取或更新 UI。
            withContext(Dispatchers.IO + NonCancellable) { target?.delete() }
            throw error
        }
    }
}

/**
 * 交接台：只把用户已经确认的内容交给系统分享器/短信/拨号盘。
 * 不读取微信聊天记录、不自动发送、不调用无障碍，也不伪造「已送达/已读」。
 */
@Composable
fun HandoffDeskScreen(nav: Navigator) {
    val context = LocalContext.current
    val scope = androidx.compose.runtime.rememberCoroutineScope()
    var imageImportJob by remember { mutableStateOf<Job?>(null) }
    var title by rememberSaveable { mutableStateOf("给同事的交接") }
    var body by rememberSaveable { mutableStateOf("") }
    var recipient by rememberSaveable { mutableStateOf("") }
    var phone by rememberSaveable { mutableStateOf("") }
    var imagePath by rememberSaveable { mutableStateOf<String?>(null) }
    var reminderSeconds by rememberSaveable { mutableStateOf("300") }
    var reminderKind by rememberSaveable { mutableStateOf("after") }
    var reminderAtMs by rememberSaveable { mutableStateOf(0L) }
    var reminderResult by remember { mutableStateOf<StructuredResult.Reminder?>(null) }
    val imagePicker = rememberLauncherForActivityResult(ActivityResultContracts.GetContent()) { uri ->
        if (uri == null) return@rememberLauncherForActivityResult
        imageImportJob?.cancel()
        imageImportJob = scope.launch {
            try {
                val target = HandoffImageCopier.copy(context, uri)
                imagePath = target.absolutePath
                nav.snack = "图片已复制到应用私有交接目录，可经 FileProvider 分享"
            } catch (e: CancellationException) {
                // 页面销毁或用户改选新图：不更新旧状态、不显示失败；残缺文件已在 IO 中清理。
                throw e
            } catch (e: Exception) {
                imagePath = null
                nav.snack = "图片读取失败（${e.javaClass.simpleName}），未设置分享图片"
            }
        }
    }
    val blocked = FinanceGuard.blockedKind(title + "\n" + body)
    val preview = StructuredResult.Handoff(
        title = title.trim().ifBlank { "交接卡" },
        body = body.trim(),
        recipient = recipient.trim(),
        phone = phone.trim(),
        imagePath = imagePath,
        videoNote = StructuredMessageParser.videoNoteFor(title + "\n" + body),
        videoCallOnly = StructuredMessageParser.videoNoteFor(title + "\n" + body) != null,
    )
    Column(Modifier.fillMaxSize()) {
        TopBar("交接卡", subtitle = "由你核对内容后，在系统选择器里手动发送", onBack = { nav.pop() })
        Column(
            Modifier.verticalScroll(rememberScrollState()).padding(horizontal = SpaceLg).padding(bottom = SpaceXl),
            verticalArrangement = Arrangement.spacedBy(SpaceSmPlus),
        ) {
            MqCard(tone = LocalMq.current.surfaceAlt) {
                Text("不会自动发送", style = MaterialTheme.typography.titleSmall, color = LocalMq.current.text)
                Spacer(Modifier.height(SpaceXsPlus))
                Text(
                    "分享文本会打开系统应用选择器；短信只打开编写页；拨号只打开拨号盘。" +
                    "红包、转账等资金指令会被阻断，不生成跳转。",
                    style = MaterialTheme.typography.bodySmall,
                    color = LocalMq.current.textSoft,
                )
            }
            OutlinedTextField(
                value = title, onValueChange = { title = it },
                label = { Text("卡片标题") }, singleLine = true,
                modifier = Modifier.fillMaxWidth(),
            )
            OutlinedTextField(
                value = body, onValueChange = { body = it },
                label = { Text("交接内容（任务、结论、待确认项）") },
                minLines = 5, modifier = Modifier.fillMaxWidth(),
            )
            OutlinedTextField(
                value = recipient, onValueChange = { recipient = it },
                label = { Text("接收对象（可选，仅写进卡片）") }, singleLine = true,
                modifier = Modifier.fillMaxWidth(),
            )
            OutlinedTextField(
                value = phone, onValueChange = { phone = it },
                label = { Text("手机号（可选，仅用于打开短信/拨号盘）") }, singleLine = true,
                keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Phone),
                modifier = Modifier.fillMaxWidth(),
            )
            GhostButton(
                if (imagePath == null) "选择图片一起交接" else "已选图片 · 重新选择",
                { imagePicker.launch("image/*") },
                icon = Icons.Rounded.Image,
            )
            if (blocked != null) {
                StructuredResultCard(result = StructuredResult.Plain(title + "\n" + body), onNotice = { nav.snack = it })
            } else if (body.isNotBlank() || imagePath != null) {
                StructuredResultCard(result = preview, onNotice = { nav.snack = it })
            } else {
                Text("可只选择图片交接；填写文字后会同时生成文本与图片分享。", style = MaterialTheme.typography.bodySmall, color = LocalMq.current.textFaint)
            }
            MqCard(tone = LocalMq.current.surfaceAlt) {
                Text("本机提醒", style = MaterialTheme.typography.titleSmall, color = LocalMq.current.text)
                Spacer(Modifier.height(SpaceXsPlus))
                Text("after=秒后；at=指定时间；every=固定间隔（最低 300 秒）。精确权限关闭或 ROM 拒绝时降级为非精确提醒。", style = MaterialTheme.typography.bodySmall, color = LocalMq.current.textSoft)
                Spacer(Modifier.height(SpaceSm))
                Row(horizontalArrangement = Arrangement.spacedBy(SpaceSm)) {
                    listOf("after" to "秒后", "at" to "指定时间", "every" to "循环").forEach { (kind, label) ->
                        androidx.compose.material3.FilterChip(
                            selected = reminderKind == kind,
                            onClick = { reminderKind = kind },
                            label = { Text(label) },
                            colors = chipColors(LocalMq.current),
                        )
                    }
                }
                if (reminderKind != "at") {
                    Spacer(Modifier.height(SpaceSm))
                    OutlinedTextField(
                        value = reminderSeconds,
                        onValueChange = { reminderSeconds = it.filter(Char::isDigit) },
                        label = { Text(if (reminderKind == "after") "多少秒后" else "间隔秒数（≥300）") },
                        singleLine = true,
                        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number),
                        modifier = Modifier.fillMaxWidth(),
                    )
                } else {
                    Spacer(Modifier.height(SpaceSm))
                    GhostButton(
                        if (reminderAtMs > 0) fmtTime(reminderAtMs, "yyyy年MM月dd日 HH:mm") else "选择提醒日期与时间",
                        { pickDateTime(context, reminderAtMs) { reminderAtMs = it } },
                        icon = Icons.Rounded.Notifications,
                    )
                }
                Spacer(Modifier.height(SpaceSmPlus))
                PrimaryButton("排提醒", {
                    val message = body.trim().ifBlank { title.trim() }
                    val seconds = reminderSeconds.toLongOrNull()
                    val trigger = when (reminderKind) {
                        "after" -> ReminderTrigger.After(seconds ?: 0L)
                        "every" -> ReminderTrigger.Every(seconds ?: 0L)
                        else -> ReminderTrigger.At(reminderAtMs)
                    }
                    val id = newId()
                    when (val scheduled = ReminderScheduler.register(context, id, title.trim().ifBlank { "交接提醒" }, message, trigger)) {
                        is ReminderScheduler.Result.Rejected -> nav.snack = "提醒未排：${scheduled.reason}"
                        is ReminderScheduler.Result.Accepted -> {
                            reminderResult = StructuredResult.Reminder(id, title, message, trigger, scheduled.nextFireMs, scheduled.message)
                            nav.snack = scheduled.message
                        }
                    }
                }, icon = Icons.Rounded.Notifications)
                reminderResult?.let { reminder ->
                    Spacer(Modifier.height(SpaceSmPlus))
                    StructuredResultCard(
                        result = reminder,
                        onNotice = { nav.snack = it },
                        onReminderCancelled = { reminderResult = null },
                    )
                }
            }
        }
    }
}

/** 聊天结构化解析入口；纯规则在 handoff 包，便于 JVM 单测。 */
object StructuredCards {
    const val HANDOFF_PREFIX = "【手机交接】"
    const val ORDER_PREFIX = app.marguerite.phone.handoff.StructuredMessageParser.ORDER_PREFIX
    const val BLOCKED_META_PREFIX = "资金阻断:"
    const val BLOCKED_USER_META = "资金外发已阻断"

    fun fromMessage(message: app.marguerite.phone.Message): StructuredResult? {
        return when (message.role) {
            // 被拦截的用户原话保留为普通气泡；阻断说明由紧随其后的 assistant 卡承载，避免重复两张阻断卡。
            "user" -> if (message.meta == BLOCKED_USER_META) null
                else app.marguerite.phone.handoff.StructuredMessageParser.fromUserText(message.text)
            "assistant" -> if (message.meta.startsWith(BLOCKED_META_PREFIX)) StructuredResult.Plain(message.text)
                else app.marguerite.phone.handoff.StructuredMessageParser.fromAssistantText(message.text, message.meta)
            else -> null
        }
    }
}

/**
 * A4 卡片 UI。只接收结构化结果与真实回调；未接线的宿主可以只渲染、不显示动作，
 * 避免出现点了没反应的按钮。默认 onNotice 由宿主接到 snackbar。
 */
@Composable
fun StructuredResultCard(
    result: StructuredResult,
    modifier: Modifier = Modifier,
    onNotice: (String) -> Unit = {},
    onReminderCancelled: (String) -> Unit = {},
) {
    val state = HandoffCardMapper.map(result) { fmtTime(it, "yyyy年MM月dd日 HH:mm") }
    if (state.kind == CardKind.TEXT) {
        Text(state.lines.firstOrNull().orEmpty(), style = MaterialTheme.typography.bodyMedium)
        return
    }
    val context = LocalContext.current
    val mq = LocalMq.current
    // 取消后立即移除动作区；不把「已调用 cancel」误写成core台账也已删除。
    var cancelled by remember(state.reminderId) { mutableStateOf(false) }
    var opened by remember(state.body) { mutableStateOf(false) }
    val visibleActions = if (cancelled) state.actions.filterNot { it.id == "cancel_reminder" } else state.actions
    val status = if (opened && state.kind == CardKind.HANDOFF) "已交接，等待你确认" else state.status
    val isBlocked = state.kind == CardKind.BLOCKED
    val headerColor = when (state.kind) {
        CardKind.BLOCKED -> Red
        CardKind.ORDER -> Amber
        CardKind.REMINDER -> mq.accent
        else -> Green
    }
    val icon = when (state.kind) {
        CardKind.BLOCKED -> Icons.Rounded.Block
        CardKind.ORDER -> Icons.Rounded.ReceiptLong
        CardKind.REMINDER -> Icons.Rounded.Notifications
        else -> Icons.Rounded.Send
    }
    MqCard(modifier = modifier, tone = if (isBlocked) mq.surfaceAlt else null, padding = 16.dp) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Icon(icon, null, Modifier.size(22.dp), tint = headerColor)
            Spacer(Modifier.width(SpaceSmPlus))
            Column(Modifier.weight(1f)) {
                Text(state.title, style = MaterialTheme.typography.titleSmall, color = mq.text)
                Text(status, style = MaterialTheme.typography.labelSmall, color = headerColor)
            }
        }
        Spacer(Modifier.height(SpaceSmPlus))
        state.lines.forEach { line ->
            Text(line, style = MaterialTheme.typography.bodySmall, color = mq.textSoft)
            Spacer(Modifier.height(SpaceXs))
        }
        if (visibleActions.isNotEmpty()) {
            Spacer(Modifier.height(SpaceSm))
            Row(horizontalArrangement = Arrangement.spacedBy(SpaceSm), modifier = Modifier.fillMaxWidth()) {
                visibleActions.take(2).forEach { action ->
                    CardActionButton(
                        action = action,
                        state = state,
                        result = result,
                        context = context,
                        onNotice = onNotice,
                        onReminderCancelled = onReminderCancelled,
                        onCancelled = { cancelled = true },
                        onOpened = { opened = true },
                        modifier = Modifier.weight(1f),
                    )
                }
            }
            val remaining = visibleActions.drop(2)
            if (remaining.isNotEmpty()) {
                Spacer(Modifier.height(SpaceSm))
                Row(horizontalArrangement = Arrangement.spacedBy(SpaceSm), modifier = Modifier.fillMaxWidth()) {
                    remaining.forEach { action ->
                        CardActionButton(
                            action = action,
                            state = state,
                            result = result,
                            context = context,
                            onNotice = onNotice,
                            onReminderCancelled = onReminderCancelled,
                            onCancelled = { cancelled = true },
                            onOpened = { opened = true },
                            modifier = Modifier.weight(1f),
                        )
                    }
                }
            }
        }
    }
}

@Composable
private fun CardActionButton(
    action: CardAction,
    state: CardState,
    result: StructuredResult,
    context: Context,
    onNotice: (String) -> Unit,
    onReminderCancelled: (String) -> Unit,
    onCancelled: () -> Unit,
    onOpened: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val icon = when (action.id) {
        "copy", "copy_order" -> Icons.Rounded.ContentCopy
        "share_image" -> Icons.Rounded.Image
        "sms" -> Icons.Rounded.Send
        "dial" -> Icons.Rounded.Call
        "cancel_reminder" -> Icons.Rounded.Notifications
        else -> Icons.Rounded.Share
    }
    GhostButton(
        text = action.label,
        onClick = {
            when (action.id) {
                "copy", "copy_order" -> {
                    try {
                        HandoffIntents.requireFinancialContentAllowed(state.body)
                        copyText(context, state.body, onNotice)
                    } catch (e: IllegalArgumentException) {
                        onNotice(e.message ?: "资金内容已阻断，未复制。")
                    }
                }
                "share_text", "share_order" -> {
                    val launched = HandoffIntents.launch(context, HandoffIntents.chooser(HandoffIntents.textSend(state.body)))
                    if (launched == LaunchResult.OPENED) onOpened()
                    onNotice(if (launched == LaunchResult.OPENED) "已打开系统分享；请选择微信、企业微信或其他应用并亲自确认。" else launched.userMessage())
                }
                "share_image" -> {
                    val path = (result as? StructuredResult.Handoff)?.imagePath
                    if (path.isNullOrBlank()) {
                        onNotice("图片路径为空，未打开分享。")
                    } else {
                        try {
                            val intent = HandoffIntents.imageSend(context, path, state.body)
                            val launched = HandoffIntents.launch(context, HandoffIntents.chooser(intent))
                            if (launched == LaunchResult.OPENED) onOpened()
                            onNotice(if (launched == LaunchResult.OPENED) "已打开图片分享；发送与否由你确认。" else launched.userMessage())
                        } catch (e: Exception) {
                            onNotice("图片无法交给 FileProvider：${e.javaClass.simpleName}；未打开分享。")
                        }
                    }
                }
                "sms" -> {
                    val number = (result as? StructuredResult.Handoff)?.phone.orEmpty()
                    try {
                        val launched = HandoffIntents.launch(context, HandoffIntents.sms(number, state.body))
                        if (launched == LaunchResult.OPENED) onOpened()
                        onNotice(if (launched == LaunchResult.OPENED) "已打开短信编写页，等待你确认发送。" else launched.userMessage())
                    } catch (e: IllegalArgumentException) {
                        onNotice(e.message ?: "电话号码无效，未打开短信。")
                    }
                }
                "dial" -> {
                    val number = (result as? StructuredResult.Handoff)?.phone.orEmpty()
                    try {
                        val launched = HandoffIntents.launch(context, HandoffIntents.dial(number))
                        if (launched == LaunchResult.OPENED) onOpened()
                        onNotice(if (launched == LaunchResult.OPENED) "已打开拨号盘；是否拨出由你决定。" else launched.userMessage())
                    } catch (e: IllegalArgumentException) {
                        onNotice(e.message ?: "电话号码无效，未打开拨号盘。")
                    }
                }
                "cancel_reminder" -> {
                    val id = state.reminderId.orEmpty()
                    if (id.isBlank()) {
                        onNotice("提醒 id 缺失，未取消。")
                    } else {
                        ReminderScheduler.cancel(context, id)
                        app.marguerite.phone.reminders.ReminderStore(context).remove(id)
                        onCancelled()
                        onReminderCancelled(id)
                        onNotice("已取消本机 AlarmManager 提醒并删除本机记录；未同步或删除 core cron 台账。")
                    }
                }
            }
        },
        modifier = modifier,
        icon = icon,
        color = if (action.id == "cancel_reminder") Red else null,
    )
}

private fun copyText(context: Context, text: String, onNotice: (String) -> Unit) {
    val manager = context.getSystemService(ClipboardManager::class.java)
    if (manager == null) {
        onNotice("系统剪贴板不可用，未复制。")
        return
    }
    manager.setPrimaryClip(ClipData.newPlainText("Marguerite 交接卡", text))
    onNotice("已复制；需你手动粘贴并确认发送。")
}
