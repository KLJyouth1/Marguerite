package app.marguerite.phone.ui

import android.content.ActivityNotFoundException
import android.content.Intent
import android.net.Uri
import android.os.Build
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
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
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.ReceiptLong
import androidx.compose.material.icons.rounded.CameraAlt
import androidx.compose.material.icons.rounded.DeleteOutline
import androidx.compose.material.icons.rounded.DocumentScanner
import androidx.compose.material.icons.rounded.Download
import androidx.compose.material.icons.rounded.Image
import androidx.compose.material.icons.rounded.OpenInNew
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalLifecycleOwner
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.unit.dp
import app.marguerite.phone.Life
import app.marguerite.phone.data.ReceiptBuilder
import app.marguerite.phone.data.ReceiptEntity
import app.marguerite.phone.data.ReceiptFiles
import app.marguerite.phone.data.ReceiptFilter
import app.marguerite.phone.data.ReceiptLineEntity
import app.marguerite.phone.data.ReceiptStores
import app.marguerite.phone.data.ReceiptText
import app.marguerite.phone.newId
import app.marguerite.phone.now
import app.marguerite.phone.ocr.DocumentScan
import app.marguerite.phone.ocr.OfflineOcr
import app.marguerite.phone.shot.ScreenshotWatcher
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.File

private val WINDOWS = listOf("全部", "今天", "近 7 天")

private fun deviceLabel(): String = "${Build.MANUFACTURER} ${Build.MODEL} · Android ${Build.VERSION.RELEASE}"

/**
 * 存单库（A2）：搜索 + 分类（标签 / 时间 / 来源）+ 发票样式详情 + 日志导出。
 *
 * 图片只在本机解码、识别、复制到应用私有目录；没有上传调用。原始 MediaStore/SAF URI
 * 只用于去重，展示与后续读取优先使用本应用的 FileProvider 附件。
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ReceiptsScreen(nav: Navigator) {
    val mq = LocalMq.current
    val context = LocalContext.current
    val lifecycleOwner = LocalLifecycleOwner.current
    val scope = rememberCoroutineScope()
    val store = remember { ReceiptStores.shared(context) }

    var text by remember { mutableStateOf("") }
    var tag by remember { mutableStateOf<String?>(null) }
    var source by remember { mutableStateOf<String?>(null) }
    var window by remember { mutableStateOf(0) }
    var refresh by remember { mutableStateOf(0) }
    var rows by remember { mutableStateOf<List<ReceiptEntity>>(emptyList()) }
    var tags by remember { mutableStateOf<List<String>>(emptyList()) }
    var sources by remember { mutableStateOf<List<String>>(emptyList()) }
    var opened by remember { mutableStateOf<ReceiptEntity?>(null) }
    var openedLines by remember { mutableStateOf<List<ReceiptLineEntity>>(emptyList()) }
    var busy by remember { mutableStateOf(false) }
    var note by remember { mutableStateOf("") }
    var scanning by remember { mutableStateOf(false) }
    var watching by remember { mutableStateOf(false) }
    var pendingCamera by remember { mutableStateOf<Uri?>(null) }
    var lastSeen by remember { mutableStateOf(now() - 10 * 60_000L) }
    var importQueue by remember { mutableStateOf<List<PendingImport>>(emptyList()) }
    var permissionTick by remember { mutableStateOf(0) }

    DisposableEffect(lifecycleOwner) {
        val observer = LifecycleEventObserver { _, event ->
            if (event == Lifecycle.Event.ON_RESUME) permissionTick++
        }
        lifecycleOwner.lifecycle.addObserver(observer)
        onDispose { lifecycleOwner.lifecycle.removeObserver(observer) }
    }

    LaunchedEffect(text, tag, source, window, refresh) {
        val from = when (window) {
            1 -> Life.dayStart()
            2 -> now() - 7 * 86_400_000L
            else -> null
        }
        rows = withContext(Dispatchers.IO) { store.query(ReceiptFilter(text, tag, source, from, null)) }
        tags = withContext(Dispatchers.IO) { store.tags() }
        sources = withContext(Dispatchers.IO) { store.sources() }
    }

    // 串行消费导入任务：OCR 内存峰值可控，编号也不会因并发 UI 计数撞车。
    // 只观察队首：处理途中追加任务不会重启 LaunchedEffect、取消正在跑的 OCR。
    LaunchedEffect(Unit) {
        androidx.compose.runtime.snapshotFlow { importQueue.firstOrNull() }
            .collect { next ->
                if (next == null) return@collect
                busy = true
                try {
                    val duplicate = withContext(Dispatchers.IO) { store.bySourceUri(next.sourceUri) }
                    if (duplicate != null) {
                        note = "这张图已在存单 ${duplicate.serial} 中，未重复入库"
                    } else {
                        val result = importOne(context, store, next)
                        note = when (result) {
                            is ImportResult.Saved -> "已生成存单 ${result.receipt.serial} · 全文引擎 ${store.ftsEngine}" +
                                if (next.asDocument && !result.scanned) " · 没找到纸张边缘，按原图存单" else ""
                            ImportResult.ReadFailed -> "读不到这张图，未生成存单"
                            ImportResult.AttachmentCopyFailed -> "OCR 已完成，但私有附件复制失败，未保存无本地附件的存单；请检查存储空间后重试"
                        }
                        if (result is ImportResult.Saved) {
                            refresh++
                            opened = result.receipt
                            openedLines = result.lines
                        }
                    }
                } catch (e: Exception) {
                    note = "识别失败：${e.message ?: e.javaClass.simpleName}；可重新选图再试"
                } finally {
                    busy = false
                    importQueue = importQueue.drop(1)
                }
            }
    }

    fun enqueue(uri: Uri, sourceApp: String, asDocument: Boolean, sourceUri: String = uri.toString()) {
        if (uri == Uri.EMPTY) return
        importQueue = importQueue + PendingImport(uri, sourceApp, asDocument, sourceUri)
    }

    val requestImages = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
        permissionTick++
        if (granted) watching = true
        note = if (granted) "相册读取已授权，可点「导入截图」回查" else "未授予完整相册权限；仍可用「选图识别」选择单张图片"
    }
    // 从系统设置返回时 recomposition 读取真实授权；没权限就不能把监听开关画成开启。
    val canReadShots = remember(permissionTick) { ScreenshotWatcher.hasImageAccess(context) }
    LaunchedEffect(canReadShots) { if (!canReadShots) watching = false }

    val picker = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri != null) {
            runCatching {
                context.contentResolver.takePersistableUriPermission(uri, Intent.FLAG_GRANT_READ_URI_PERMISSION)
            }
            enqueue(uri, "手动导入", scanning)
        }
    }

    val camera = rememberLauncherForActivityResult(ActivityResultContracts.TakePicture()) { ok ->
        val uri = pendingCamera
        pendingCamera = null
        if (uri != null) {
            runCatching {
                context.revokeUriPermission(
                    uri,
                    Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION,
                )
            }
        }
        if (ok && uri != null) enqueue(uri, "本机拍照", scanning, uri.toString())
    }

    val exportLog = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("text/plain")) { target ->
        val receipt = opened
        val lines = openedLines
        if (target != null && receipt != null) {
            scope.launch {
                try {
                    val text = ReceiptText.log(receipt, lines)
                    val privateCopy = withContext(Dispatchers.IO) {
                        ReceiptFiles.exportLog(context, receipt.serial, text)
                    }
                    withContext(Dispatchers.IO) {
                        context.contentResolver.openOutputStream(target, "wt")?.use { it.write(text.toByteArray(Charsets.UTF_8)) }
                            ?: error("系统没有打开导出目标")
                    }
                    note = "日志已导出；本机副本 ${privateCopy.name}（${privateCopy.length()} 字节），未上传"
                } catch (e: Exception) {
                    note = "导出失败：${e.message ?: e.javaClass.simpleName}"
                }
            }
        }
    }

    // MediaStore 变化监听（全部版本）+ Android 14 的 ScreenCaptureCallback。
    DisposableEffect(watching, context) {
        if (!watching) return@DisposableEffect onDispose { }
        val observer = ScreenshotWatcher.observe(context) {
            scope.launch {
                val shots = withContext(Dispatchers.IO) { ScreenshotWatcher.recent(context, lastSeen) }
                if (shots.isNotEmpty()) {
                    lastSeen = shots.maxOf { it.addedMs } + 1000L
                    shots.reversed().forEach { enqueue(Uri.parse(it.uri), "系统截图", false) }
                }
            }
        }
        val activity = context as? android.app.Activity
        val callback = if (Build.VERSION.SDK_INT >= 34 && activity != null) {
            ScreenshotWatcher.registerCapture(activity, { it.run() }) {
                scope.launch {
                    val shots = withContext(Dispatchers.IO) { ScreenshotWatcher.recent(context, lastSeen) }
                    shots.maxByOrNull { it.addedMs }?.let {
                        lastSeen = it.addedMs + 1000L
                        enqueue(Uri.parse(it.uri), "系统截图", false)
                    }
                }
            }
        } else null
        onDispose {
            ScreenshotWatcher.stop(context, observer)
            if (Build.VERSION.SDK_INT >= 34 && activity != null && callback != null) {
                ScreenshotWatcher.unregisterCapture(activity, callback)
            }
        }
    }

    Column(Modifier.fillMaxSize()) {
        TopBar("存单库", subtitle = "截图与文档只在本机识别与保存", onBack = { nav.pop() })
        Column(Modifier.padding(horizontal = SpaceLg)) {
            MqField(text, { text = it }, label = "全文搜索", placeholder = "商户 / 金额 / 单号 / 原文")
            Spacer(Modifier.height(SpaceSmPlus))
            Row(horizontalArrangement = Arrangement.spacedBy(SpaceSm), modifier = Modifier.horizontalScrollRow()) {
                WINDOWS.forEachIndexed { index, label ->
                    FilterChip(selected = window == index, onClick = { window = index }, label = { Text(label, style = MaterialTheme.typography.labelMedium) }, colors = chipColors(mq))
                }
            }
            if (tags.isNotEmpty()) {
                Spacer(Modifier.height(SpaceXsPlus))
                Row(horizontalArrangement = Arrangement.spacedBy(SpaceSm), modifier = Modifier.horizontalScrollRow()) {
                    tags.forEach { candidate ->
                        FilterChip(selected = tag == candidate, onClick = { tag = if (tag == candidate) null else candidate }, label = { Text(candidate, style = MaterialTheme.typography.labelMedium) }, colors = chipColors(mq))
                    }
                }
            }
            if (sources.isNotEmpty()) {
                Spacer(Modifier.height(SpaceXsPlus))
                Row(horizontalArrangement = Arrangement.spacedBy(SpaceSm), modifier = Modifier.horizontalScrollRow()) {
                    sources.forEach { candidate ->
                        FilterChip(selected = source == candidate, onClick = { source = if (source == candidate) null else candidate }, label = { Text(candidate, style = MaterialTheme.typography.labelMedium) }, colors = chipColors(mq))
                    }
                }
            }
            Spacer(Modifier.height(SpaceSmPlus))
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text("文档扫描", style = MaterialTheme.typography.bodySmall, color = mq.textSoft)
                Spacer(Modifier.width(SpaceXsPlus))
                Switch(checked = scanning, onCheckedChange = { scanning = it }, colors = SwitchDefaults.colors(checkedTrackColor = mq.accent, checkedThumbColor = mq.onAccent))
                Spacer(Modifier.weight(1f))
                Text("监听截图", style = MaterialTheme.typography.bodySmall, color = mq.textSoft)
                Spacer(Modifier.width(SpaceXsPlus))
                Switch(checked = watching, onCheckedChange = { enable ->
                    if (enable && !canReadShots) {
                        requestImages.launch(Life.imagePermission)
                    }
                    // 授权回调/系统回读后再打开；拒绝时保持关闭，不伪装成正在监听。
                    if (!enable) watching = false else if (canReadShots) watching = true
                }, colors = SwitchDefaults.colors(checkedTrackColor = mq.accent, checkedThumbColor = mq.onAccent))
            }
            Spacer(Modifier.height(SpaceSm))
            Row(horizontalArrangement = Arrangement.spacedBy(SpaceSm)) {
                GhostButton("选图识别", { picker.launch(arrayOf("image/*")) }, Modifier.weight(1f), icon = Icons.Rounded.Image)
                GhostButton("导入截图", {
                    if (!canReadShots) {
                        requestImages.launch(Life.imagePermission)
                    } else {
                        scope.launch {
                            // 手动导入始终回查最近 20 张；已入库的 URI 会在队列里幂等跳过。
                            val shots = withContext(Dispatchers.IO) { ScreenshotWatcher.recent(context, 0L, limit = 20) }
                            if (shots.isEmpty()) {
                                note = "系统截图册没有读到截图；可改用「选图识别」"
                            } else {
                                lastSeen = shots.maxOf { it.addedMs } + 1000L
                                shots.reversed().forEach { enqueue(Uri.parse(it.uri), "系统截图", false) }
                            }
                        }
                    }
                }, Modifier.weight(1f), icon = Icons.Rounded.Download)
            }
            Spacer(Modifier.height(SpaceSm))
            Row(horizontalArrangement = Arrangement.spacedBy(SpaceSm)) {
                GhostButton("拍照", {
                    val id = newId()
                    val uri = ReceiptFiles.createCapture(context, id)
                    if (uri == null) note = "相机附件目录不可用" else {
                        val cameraIntent = Intent(android.provider.MediaStore.ACTION_IMAGE_CAPTURE)
                        val cameras = context.packageManager.queryIntentActivities(cameraIntent, 0)
                        cameras.forEach { info ->
                            context.grantUriPermission(
                                info.activityInfo.packageName,
                                uri,
                                Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION,
                            )
                        }
                        pendingCamera = uri
                        camera.launch(uri)
                    }
                }, Modifier.weight(1f), icon = Icons.Rounded.CameraAlt)
                GhostButton("清除筛选", { text = ""; tag = null; source = null; window = 0 }, Modifier.weight(1f), icon = Icons.Rounded.DocumentScanner)
            }
            if (busy || importQueue.size > 1) {
                Spacer(Modifier.height(SpaceSm))
                Text("正在本机识别… 剩余 ${importQueue.size} 张", style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
            }
            if (note.isNotBlank()) { Spacer(Modifier.height(SpaceXsPlus)); Text(note, style = MaterialTheme.typography.labelSmall, color = mq.textSoft) }
            Spacer(Modifier.height(SpaceSmPlus))
        }
        if (rows.isEmpty()) {
            EmptyState(Icons.AutoMirrored.Rounded.ReceiptLong, "还没有存单", "导入截图、拍照或选择文档照片，本机 OCR 之后会生成带置信度的存单。", Modifier.padding(top = SpaceXl))
        } else {
            LazyColumn(Modifier.fillMaxSize(), contentPadding = androidx.compose.foundation.layout.PaddingValues(start = SpaceLg, end = SpaceLg, bottom = SpaceXl)) {
                items(rows, key = { it.id }) { receipt ->
                    MqCard(onClick = {
                        opened = receipt
                        scope.launch { openedLines = withContext(Dispatchers.IO) { store.linesOf(receipt.id) } }
                    }, padding = 14.dp) {
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            Tag(receipt.serial, color = mq.accent)
                            Spacer(Modifier.weight(1f))
                            StatusChip(ReceiptText.confidenceLabel(receipt), if (receipt.ocrConfidence < 0f) mq.textFaint else Green)
                        }
                        Spacer(Modifier.height(SpaceSm))
                        Text(receipt.title, style = MaterialTheme.typography.titleSmall, color = mq.text, maxLines = 2)
                        Spacer(Modifier.height(SpaceXs))
                        Text(listOf(ReceiptText.invoiceTimeOf(receipt.createdAt), receipt.sourceApp, "合计 ${receipt.total}").joinToString(" · "), style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
                        if (receipt.tags.isNotBlank()) {
                            Spacer(Modifier.height(SpaceXsPlus))
                            Text(ReceiptText.tagsOf(receipt).joinToString(" ") { "#$it" }, style = MaterialTheme.typography.labelSmall, color = mq.accent)
                        }
                    }
                    Spacer(Modifier.height(SpaceSm))
                }
            }
        }
    }

    opened?.let { receipt ->
        var editTags by remember(receipt.id) { mutableStateOf(receipt.tags) }
        var confirmDelete by remember(receipt.id) { mutableStateOf(false) }
        /** 外跳失败必须在本面板里看得见：原来的 note 写在面板背后的页面上，等于没有反馈。 */
        var attachNote by remember(receipt.id) { mutableStateOf("") }
        ModalBottomSheet(
            onDismissRequest = { opened = null },
            sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true),
            containerColor = mq.surface,
        ) {
            Column(Modifier.fillMaxWidth().verticalScroll(rememberScrollState()).padding(horizontal = SpaceXl).padding(bottom = SpaceXxl)) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Icon(Icons.AutoMirrored.Rounded.ReceiptLong, null, Modifier.size(20.dp), tint = mq.accent)
                    Spacer(Modifier.width(SpaceSm))
                    Text("存单 ${receipt.serial}", style = MaterialTheme.typography.headlineSmall, color = mq.text)
                }
                Spacer(Modifier.height(SpaceMd))
                MqCard(tone = mq.surfaceAlt) {
                    KeyValueRow("编号", receipt.serial)
                    KeyValueRow("时间", ReceiptText.invoiceTimeOf(receipt.createdAt))
                    KeyValueRow("来源 App", receipt.sourceApp)
                    KeyValueRow("设备", receipt.device)
                    KeyValueRow("置信度", ReceiptText.confidenceLabel(receipt))
                }
                Spacer(Modifier.height(SpaceSmPlus))
                MqCard(tone = mq.surfaceAlt) {
                    Text("明细", style = MaterialTheme.typography.titleSmall, color = mq.text)
                    Spacer(Modifier.height(SpaceXsPlus))
                    if (openedLines.isEmpty()) Text("（无明细）", style = MaterialTheme.typography.bodySmall, color = mq.textSoft)
                    openedLines.forEach { line ->
                        Row(Modifier.fillMaxWidth().padding(vertical = SpaceXs)) {
                            Text(line.idx.toString().padStart(2), style = MaterialTheme.typography.labelSmall, color = mq.textFaint, modifier = Modifier.width(28.dp))
                            Text(line.label, style = MaterialTheme.typography.bodySmall, color = mq.textSoft, modifier = Modifier.width(84.dp))
                            Text(line.value, style = MaterialTheme.typography.bodySmall, color = mq.text, modifier = Modifier.weight(1f))
                        }
                    }
                }
                Spacer(Modifier.height(SpaceSmPlus))
                MqCard(tone = mq.surfaceAlt) {
                    KeyValueRow("合计", receipt.total)
                    KeyValueRow("内容哈希", receipt.contentHash)
                    KeyValueRow("操作人", receipt.operator)
                    KeyValueRow("附件", receipt.attachmentUri.ifBlank { "无" })
                }
                Spacer(Modifier.height(SpaceSmPlus))
                OutlinedTextField(
                    value = editTags,
                    onValueChange = { editTags = it },
                    label = { Text("标签（逗号分隔）") },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth(),
                )
                Row(horizontalArrangement = Arrangement.spacedBy(SpaceSm)) {
                    TextButton(onClick = {
                        scope.launch {
                            val updated = withContext(Dispatchers.IO) {
                                store.updateTags(receipt.id, editTags.split(',', '，'))
                            }
                            if (updated != null) {
                                opened = updated
                                note = "标签已保存，内容哈希已重新封存"
                                refresh++
                            }
                        }
                    }, modifier = Modifier.weight(1f)) { Text("保存标签") }
                    TextButton(onClick = {
                        // 失败只写本面板的 attachNote：原来的 note 落在面板背后的页面上，等于没有反馈。
                        attachNote = if (receipt.attachmentUri.isBlank()) {
                            "这张存单没有附件 URI"
                        } else {
                            try {
                                val view = Intent(Intent.ACTION_VIEW).setDataAndType(Uri.parse(receipt.attachmentUri), "image/*")
                                    .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
                                context.startActivity(view)
                                ""
                            } catch (_: ActivityNotFoundException) {
                                "本机没有能查看该图片的应用；附件 URI 已保留，请手动访问 ${receipt.attachmentUri}"
                            } catch (e: Exception) {
                                "打不开附件：${e.message ?: e.javaClass.simpleName}；请手动访问 ${receipt.attachmentUri}"
                            }
                        }
                    }, modifier = Modifier.weight(1f)) {
                        Icon(Icons.Rounded.OpenInNew, null, Modifier.size(16.dp)); Spacer(Modifier.width(SpaceXs)); Text("查看原图")
                    }
                }
                if (attachNote.isNotBlank()) {
                    Spacer(Modifier.height(SpaceXsPlus))
                    Text(attachNote, style = MaterialTheme.typography.labelSmall, color = mq.textSoft)
                }
                Spacer(Modifier.height(SpaceSmPlus))
                Text("发票样式文本", style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
                Spacer(Modifier.height(SpaceXsPlus))
                Box(Modifier.fillMaxWidth().clip(RoundedCornerShape(CornerTile)).background(mq.surfaceAlt).padding(SpaceMd)) {
                    Text(ReceiptText.invoice(receipt, openedLines), style = MaterialTheme.typography.bodySmall, color = mq.text, fontFamily = FontFamily.Monospace)
                }
                Spacer(Modifier.height(SpaceSmPlus))
                Text("日志格式（一行一条事件）", style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
                Spacer(Modifier.height(SpaceXsPlus))
                Box(Modifier.fillMaxWidth().clip(RoundedCornerShape(CornerTile)).background(mq.surfaceAlt).padding(SpaceMd)) {
                    Text(ReceiptText.log(receipt, openedLines), style = MaterialTheme.typography.bodySmall, color = mq.text, fontFamily = FontFamily.Monospace)
                }
                Spacer(Modifier.height(SpaceMd))
                GhostButton("导出日志文本", {
                    exportLog.launch("Marguerite-${receipt.serial}.log")
                }, Modifier.fillMaxWidth(), icon = Icons.Rounded.Download)
                Spacer(Modifier.height(SpaceSm))
                if (!confirmDelete) {
                    GhostButton("删除这张存单", { confirmDelete = true }, Modifier.fillMaxWidth(), icon = Icons.Rounded.DeleteOutline, color = Red)
                } else {
                    Text("删除后不可恢复；只删除本应用私有附件，不动系统相册原图。", style = MaterialTheme.typography.labelSmall, color = Red)
                    Spacer(Modifier.height(SpaceXsPlus))
                    Row(horizontalArrangement = Arrangement.spacedBy(SpaceSm)) {
                        TextButton(onClick = { confirmDelete = false }, modifier = Modifier.weight(1f)) { Text("取消") }
                        TextButton(onClick = {
                            scope.launch {
                                withContext(Dispatchers.IO) {
                                    store.delete(receipt.id)
                                    ReceiptFiles.deleteArtifacts(context, receipt.attachmentUri)
                                }
                                opened = null
                                note = "存单已删除，系统相册原图未动"
                                refresh++
                            }
                        }, modifier = Modifier.weight(1f)) { Text("确认删除", color = Red) }
                    }
                }
            }
        }
    }
}

private data class PendingImport(
    val uri: Uri,
    val sourceApp: String,
    val asDocument: Boolean,
    val sourceUri: String,
)

private sealed interface ImportResult {
    data class Saved(val receipt: ReceiptEntity, val lines: List<ReceiptLineEntity>, val scanned: Boolean) : ImportResult
    data object ReadFailed : ImportResult
    data object AttachmentCopyFailed : ImportResult
}

private suspend fun importOne(
    context: android.content.Context,
    store: app.marguerite.phone.data.ReceiptStore,
    pending: PendingImport,
): ImportResult = withContext(Dispatchers.IO) {
    val id = newId()
    val bitmap = OfflineOcr.decodeScaled(context, pending.uri) ?: return@withContext ImportResult.ReadFailed
    val scanned = if (pending.asDocument) DocumentScan.scan(bitmap) else null
    val ocr = OfflineOcr.recognize(scanned ?: bitmap)
    val attachment = when {
        scanned != null -> ReceiptFiles.saveScan(context, "scan-$id.jpg", scanned)
        else -> ReceiptFiles.copyOriginal(context, pending.uri, id)
    } ?: return@withContext ImportResult.AttachmentCopyFailed
    val built = ReceiptBuilder.build(
        id = id,
        createdAt = now(),
        sourceApp = pending.sourceApp,
        device = deviceLabel(),
        rawText = ocr.text,
        ocrLines = ocr.lines,
        ocrConfidence = ocr.confidence,
        attachmentUri = attachment,
        sourceUri = pending.sourceUri,
        tags = listOf(if (pending.asDocument) "文档扫描" else "截图", pending.sourceApp),
        operator = "本机用户",
    )
    val saved = store.save(built.first, built.second)
    ImportResult.Saved(saved, built.second, scanned != null)
}
