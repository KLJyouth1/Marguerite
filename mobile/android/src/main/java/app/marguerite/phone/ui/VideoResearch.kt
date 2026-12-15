package app.marguerite.phone.ui

import android.app.Activity
import android.content.Context
import android.content.Intent
import android.media.projection.MediaProjectionManager
import android.provider.Settings
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Image
import androidx.compose.material.icons.rounded.LiveTv
import androidx.compose.material.icons.rounded.PhotoLibrary
import androidx.compose.material.icons.rounded.StopCircle
import androidx.compose.material.icons.rounded.Apps
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalLifecycleOwner
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import app.marguerite.phone.Life
import app.marguerite.phone.PermProbe
import app.marguerite.phone.data.ReceiptStores
import app.marguerite.phone.shot.ScreenshotWatcher
import app.marguerite.phone.video.VideoImageImport
import app.marguerite.phone.video.VideoPhase
import app.marguerite.phone.video.VideoResearchMonitor
import app.marguerite.phone.video.VideoResearchOverlay
import app.marguerite.phone.video.VideoReceipts
import app.marguerite.phone.video.VideoResearchService
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/**
 * A3 视频调研页。
 *
 * 不改 A2：投屏帧经 VideoFrameProcessor 映射为 ReceiptEntity / ReceiptLineEntity，
 * 直接使用 ReceiptStores.shared(ctx).save。页面展示真实服务状态与本机视频存单计数。
 *
 * 入口已接入 Route.VideoResearch，并可从「我的 → 视频调研」进入；
 * 存单库与系统授权中心分别通过 onOpenReceipts / onOpenPermissionCenter 接入现有路由。
 */
@Composable
fun VideoResearchScreen(
    onBack: (() -> Unit)? = null,
    onOpenReceipts: (() -> Unit)? = null,
    onOpenPermissionCenter: (() -> Unit)? = null,
) {
    val context = LocalContext.current
    val lifecycleOwner = LocalLifecycleOwner.current
    val status by VideoResearchMonitor.status.collectAsState()
    var overlayAllowed by remember { mutableStateOf(VideoResearchOverlay.canDraw(context)) }
    var notificationsAllowed by remember { mutableStateOf(PermProbe.notifications(context).permissionOk) }
    var note by remember { mutableStateOf("") }
    var receiptCount by remember { mutableStateOf("读取中") }
    var pendingBatch by remember { mutableStateOf(false) }
    var refresh by remember { mutableStateOf(0) }
    var importing by remember { mutableStateOf(false) }
    val scope = androidx.compose.runtime.rememberCoroutineScope()

    fun importImages(uris: List<android.net.Uri>, sourceApp: String) {
        if (uris.isEmpty()) return
        importing = true
        scope.launch {
            val outcomes = StringBuilder()
            uris.forEach { uri ->
                val result = VideoImageImport.import(context, uri, sourceApp, uri.toString())
                val text = when (result) {
                    is VideoImageImport.Result.Saved -> "已保存 ${result.serial}"
                    is VideoImageImport.Result.Duplicate -> "已存在 ${result.serial}，未重复保存"
                    is VideoImageImport.Result.Blocked -> "检测到${result.reasons.joinToString("、")}，未保存该图片或识别文本"
                    VideoImageImport.Result.ReadFailed -> "有图片读不到，未生成存单"
                    VideoImageImport.Result.AttachmentFailed -> "有图片的私有附件保存失败，未保存无图存单"
                    is VideoImageImport.Result.Failed -> "保存失败：${result.message}"
                }
                outcomes.append(text).append('；')
            }
            note = outcomes.toString().trimEnd('；')
            importing = false
            refresh++
        }
    }

    DisposableEffect(lifecycleOwner) {
        val observer = LifecycleEventObserver { _, event ->
            if (event == Lifecycle.Event.ON_RESUME) {
                overlayAllowed = VideoResearchOverlay.canDraw(context)
                notificationsAllowed = PermProbe.notifications(context).permissionOk
                refresh++
            }
        }
        lifecycleOwner.lifecycle.addObserver(observer)
        onDispose { lifecycleOwner.lifecycle.removeObserver(observer) }
    }

    LaunchedEffect(refresh, status.savedCount) {
        receiptCount = withContext(Dispatchers.IO) {
            runCatching {
                VideoReceipts.researchReceipts(ReceiptStores.shared(context)).size.toString()
            }.getOrElse { "读取失败" }
        }
    }

    val pickImage = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri != null) {
            runCatching {
                context.contentResolver.takePersistableUriPermission(
                    uri,
                    Intent.FLAG_GRANT_READ_URI_PERMISSION,
                )
            }
            importImages(listOf(uri), "相册选图")
        }
    }
    val requestImages = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
        if (granted) {
            scope.launch {
                val shots = withContext(Dispatchers.IO) { ScreenshotWatcher.recent(context, 0L, limit = 12) }
                if (shots.isEmpty()) note = "系统截图册没有读到截图；可改用相册选图"
                else importImages(shots.asReversed().map { android.net.Uri.parse(it.uri) }, "系统截图")
            }
        } else {
            note = "未获得完整照片权限；仍可用「相册选图」选择单张图片，不需要媒体库全量授权"
        }
    }

    val projectionManager = remember { context.getSystemService(MediaProjectionManager::class.java) }
    val requestProjection = rememberLauncherForActivityResult(
        ActivityResultContracts.StartActivityForResult(),
    ) { result ->
        val data = result.data
        if (result.resultCode != Activity.RESULT_OK || data == null) {
            note = "未获得本次投屏授权，没有抓取任何屏幕帧。可改用现有截图导入或相册选图。"
            VideoResearchMonitor.update {
                it.copy(phase = VideoPhase.IDLE, lastMessage = "投屏授权被拒绝或已取消；未开始采集")
            }
            return@rememberLauncherForActivityResult
        }
        val batch = pendingBatch
        pendingBatch = false
        runCatching {
            // 必须先让 Service 进入 mediaProjection 前台状态，再由它 getMediaProjection。
            VideoResearchService.start(context, result.resultCode, data, batch)
            note = "系统授权结果已交给前台服务；是否真正开始以服务状态为准。"
        }.onFailure { error ->
            note = "无法启动投屏前台服务：${error.message ?: error.javaClass.simpleName}"
            VideoResearchMonitor.update { it.copy(phase = VideoPhase.ERROR, lastMessage = note) }
        }
    }

    Column(Modifier.fillMaxSize()) {
        TopBar("视频调研", subtitle = "每次投屏均需你明确同意；OCR、要点与图片只在本机处理", onBack = onBack)
        Column(
            Modifier
                .verticalScroll(rememberScrollState())
                .padding(horizontal = SpaceLg)
                .padding(bottom = SpaceXl),
            verticalArrangement = Arrangement.spacedBy(SpaceSmPlus),
        ) {
            MqCard(tone = LocalMq.current.surfaceAlt) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    StatusChip(
                        when (status.phase) {
                            VideoPhase.CAPTURING -> if (status.batch) "批量采集中" else "投屏已建立"
                            VideoPhase.STARTING -> "正在启动"
                            VideoPhase.STOPPING -> "正在停止"
                            VideoPhase.ERROR -> "启动异常"
                            VideoPhase.IDLE -> "未在投屏"
                        },
                        when (status.phase) {
                            VideoPhase.CAPTURING -> Green
                            VideoPhase.ERROR -> Red
                            VideoPhase.STARTING, VideoPhase.STOPPING -> Amber
                            VideoPhase.IDLE -> LocalMq.current.textFaint
                        },
                    )
                    Spacer(Modifier.weight(1f))
                    Text(
                        "视频存单 $receiptCount",
                        style = MaterialTheme.typography.labelSmall,
                        color = LocalMq.current.textSoft,
                    )
                }
                Spacer(Modifier.height(SpaceSm))
                Text(status.lastMessage, style = MaterialTheme.typography.bodySmall, color = LocalMq.current.text)
                if (status.ocrFrames > 0 || status.savedCount > 0) {
                    Spacer(Modifier.height(SpaceXsPlus))
                    Text(
                        "本次：识别 ${status.ocrFrames} 帧 · 新存 ${status.savedCount} · 去重 ${status.duplicateCount} · " +
                            "敏感阻断 ${status.blockedCount} · 无文字 ${status.emptyCount}",
                        style = MaterialTheme.typography.labelSmall,
                        color = LocalMq.current.textFaint,
                    )
                }
                if (status.lastSerial.isNotBlank()) {
                    Text(
                        "最近存单 ${status.lastSerial}",
                        style = MaterialTheme.typography.labelSmall,
                        color = LocalMq.current.accent,
                    )
                }
            }

            PrimaryButton(
                if (status.capturing) "再识别当前这一屏" else "授权并识别当前这一屏",
                onClick = {
                    if (status.capturing) {
                        VideoResearchService.sendAction(context, VideoResearchService.ACTION_CAPTURE_SINGLE)
                    } else {
                        val manager = projectionManager
                        if (manager == null) {
                            note = "本机不支持 MediaProjection；请使用下方截图导入或相册选图。"
                        } else {
                            pendingBatch = false
                            requestProjection.launch(manager.createScreenCaptureIntent())
                        }
                    }
                },
                icon = Icons.Rounded.LiveTv,
            )
            Row(horizontalArrangement = Arrangement.spacedBy(SpaceSmPlus)) {
                GhostButton(
                    if (status.batch) "停止批量并结束投屏" else "授权并开启批量模式",
                    onClick = {
                        if (status.capturing) {
                            VideoResearchService.sendAction(context, VideoResearchService.ACTION_TOGGLE_BATCH)
                        } else {
                            val manager = projectionManager
                            if (manager == null) {
                                note = "本机不支持 MediaProjection；批量模式不可用，可使用截图导入。"
                            } else {
                                pendingBatch = true
                                requestProjection.launch(manager.createScreenCaptureIntent())
                            }
                        }
                    },
                    modifier = Modifier.weight(1f),
                    icon = Icons.Rounded.Apps,
                )
                if (status.capturing) {
                    GhostButton(
                        "停止",
                        { VideoResearchService.stop(context) },
                        modifier = Modifier.weight(1f),
                        icon = Icons.Rounded.StopCircle,
                        color = Red,
                    )
                }
            }
            Text(
                "批量模式最快 1 帧/秒；画面未变化或 OCR 文字重复时不重复入库。不会自动滚动、不会自动打开抖音，也不使用无障碍服务。",
                style = MaterialTheme.typography.labelSmall,
                color = LocalMq.current.textFaint,
            )

            MqCard {
                Text("悬浮球与通知", style = MaterialTheme.typography.titleSmall, color = LocalMq.current.text)
                Spacer(Modifier.height(SpaceXsPlus))
                Text(
                    if (overlayAllowed) "悬浮窗已获系统允许；投屏建立后显示「识别当前这一屏」「批量模式」。"
                    else "悬浮窗未获系统允许，因此不会显示悬浮球；投屏与 App 内按钮不受影响。",
                    style = MaterialTheme.typography.bodySmall,
                    color = if (overlayAllowed) Green else Amber,
                )
                if (!overlayAllowed) {
                    Text(
                        "请到系统设置为 Marguerite 打开「显示在其他应用上层」。品牌路径可在授权中心查看；未打开前不显示悬浮球。",
                        style = MaterialTheme.typography.labelSmall,
                        color = LocalMq.current.textSoft,
                    )
                    Spacer(Modifier.height(SpaceSm))
                    GhostButton(
                        "打开悬浮窗设置",
                        {
                            runCatching { context.startActivity(VideoResearchOverlay.settingsIntent(context)) }
                                .onFailure { note = "系统设置页打不开，可从授权中心按品牌路径手动开启" }
                        },
                        Modifier.fillMaxWidth(),
                        icon = Icons.Rounded.Apps,
                    )
                }
                if (!notificationsAllowed) {
                    Spacer(Modifier.height(SpaceSm))
                    Text(
                        "通知权限未开启：Android 14 仍要求 mediaProjection 前台服务及通知栏停止入口。请先允许通知；若系统拒绝启动，本页会显示真实错误。",
                        style = MaterialTheme.typography.labelSmall,
                        color = Amber,
                    )
                    Spacer(Modifier.height(SpaceXsPlus))
                    GhostButton(
                        "打开应用通知设置",
                        { openNotificationSettings(context) },
                        Modifier.fillMaxWidth(),
                    )
                }
                TextButton(onClick = {
                    if (onOpenPermissionCenter != null) onOpenPermissionCenter()
                    else note = "宿主尚未接入授权中心路由；可直接在本页打开系统设置，或从现有「系统授权」页查看"
                }) { Text("查看授权中心的真实状态") }
            }

            MqCard {
                Text("投屏被拒或不想共享整屏？", style = MaterialTheme.typography.titleSmall, color = LocalMq.current.text)
                Spacer(Modifier.height(SpaceXsPlus))
                Text(
                    "可直接选图或回查最近截图，复用 A2 的本地 OCR 与存单库；也可打开存单库使用拍照和文档扫描。视频页不会绕过本次投屏授权。",
                    style = MaterialTheme.typography.bodySmall,
                    color = LocalMq.current.textSoft,
                )
                Spacer(Modifier.height(SpaceSm))
                Row(horizontalArrangement = Arrangement.spacedBy(SpaceSm)) {
                    GhostButton(
                        if (importing) "正在本机识别…" else "相册选图",
                        { if (!importing) pickImage.launch(arrayOf("image/*")) },
                        Modifier.weight(1f),
                        icon = Icons.Rounded.Image,
                    )
                    GhostButton(
                        "导入最近截图",
                        {
                            if (ScreenshotWatcher.hasImageAccess(context)) {
                                scope.launch {
                                    val shots = withContext(Dispatchers.IO) {
                                        ScreenshotWatcher.recent(context, 0L, limit = 12)
                                    }
                                    if (shots.isEmpty()) note = "系统截图册没有读到截图；可改用相册选图"
                                    else importImages(shots.asReversed().map { android.net.Uri.parse(it.uri) }, "系统截图")
                                }
                            } else {
                                requestImages.launch(Life.imagePermission)
                            }
                        },
                        Modifier.weight(1f),
                        icon = Icons.Rounded.PhotoLibrary,
                    )
                }
                TextButton(onClick = {
                    if (onOpenReceipts != null) onOpenReceipts()
                    else note = "宿主尚未接入存单库路由；本页选图与截图导入已可直接生成存单，拍照/文档扫描需从现有存单库进入"
                }) { Text("打开完整存单库（拍照 / 文档扫描）") }
            }

            if (note.isNotBlank()) {
                StatusChip("需要注意", Amber)
                Text(note, style = MaterialTheme.typography.bodySmall, color = LocalMq.current.textSoft)
            }
            Text(
                "隐私边界：识别到密码、验证码、银行卡/支付账号、身份证、手机号或卡片安全码时，本帧在保存附件与数据库之前阻断。" +
                    "规则是本地启发式检查，不能保证识别所有敏感信息；识别结果仍需人工复核。",
                style = MaterialTheme.typography.labelSmall,
                color = LocalMq.current.textFaint,
            )
            Text(
                "视频要点会写入现有存单库：投屏单来源为「视频调研」，相册/截图降级单带「视频调研降级」标记；" +
                    "本页计数合并这两类并按存单去重。返回后可从「我的 → 存单库」查看全部记录。",
                style = MaterialTheme.typography.labelSmall,
                color = LocalMq.current.textFaint,
            )
        }
    }
}

private fun openNotificationSettings(context: Context) {
    val intent = Intent(Settings.ACTION_APP_NOTIFICATION_SETTINGS)
        .putExtra(Settings.EXTRA_APP_PACKAGE, context.packageName)
        .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
    runCatching { context.startActivity(intent) }
}
