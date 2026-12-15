package app.marguerite.phone.ui

import android.Manifest
import android.content.Context
import android.content.ContextWrapper
import android.content.Intent
import android.os.Build
import android.provider.Settings
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.Image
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
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Add
import androidx.compose.material.icons.rounded.Alarm
import androidx.compose.material.icons.rounded.Apps
import androidx.compose.material.icons.rounded.BatteryFull
import androidx.compose.material.icons.rounded.CalendarMonth
import androidx.compose.material.icons.rounded.Contacts
import androidx.compose.material.icons.rounded.Folder
import androidx.compose.material.icons.rounded.History
import androidx.compose.material.icons.rounded.Info
import androidx.compose.material.icons.rounded.MyLocation
import androidx.compose.material.icons.rounded.Mic
import androidx.compose.material.icons.rounded.Notifications
import androidx.compose.material.icons.rounded.OpenInNew
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material.icons.rounded.Sms
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import androidx.core.graphics.drawable.toBitmap
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import androidx.lifecycle.LifecycleOwner
import app.marguerite.phone.AppModel
import app.marguerite.phone.AppUsage
import app.marguerite.phone.CapAction
import app.marguerite.phone.CapabilityRow
import app.marguerite.phone.InstalledAppReport
import app.marguerite.phone.ManualGrantRow
import app.marguerite.phone.PermLedger
import app.marguerite.phone.PermProbe
import app.marguerite.phone.PermState
import app.marguerite.phone.PermSummary
import app.marguerite.phone.RootStat
import app.marguerite.phone.Saf
import app.marguerite.phone.SAF_ASK_KEY
import app.marguerite.phone.appDetailsIntent
import app.marguerite.phone.appNotificationSettings
import app.marguerite.phone.capabilitySnapshot
import app.marguerite.phone.canRequest
import app.marguerite.phone.fmtTime
import app.marguerite.phone.installedApps
import app.marguerite.phone.isGreen
import app.marguerite.phone.labelZh
import app.marguerite.phone.lastKnownLocation
import app.marguerite.phone.launchOrDefault
import app.marguerite.phone.manualGrants
import app.marguerite.phone.manualGuideSteps
import app.marguerite.phone.orphanRoots
import app.marguerite.phone.permSummary
import app.marguerite.phone.phoneBrand
import app.marguerite.phone.PhoneBrand
import app.marguerite.phone.putFileRootRecord
import app.marguerite.phone.readRoots
import app.marguerite.phone.removeFileRootRecord
import app.marguerite.phone.requestCurrentLocation
import app.marguerite.phone.scheduleAlarmProof
import app.marguerite.phone.sendTestNotification
import app.marguerite.phone.settingsIntent
import app.marguerite.phone.sizeText
import app.marguerite.phone.topUsageToday
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/**
 * 系统授权中心（#15）。
 *
 * 这一页存在的理由只有一条：以前「已连接」是画在屏幕上的，现在每一项都得向系统现问现答。
 * 所以：
 *  - 状态全部来自 [capabilitySnapshot]（checkSelfPermission / shouldShowRequestPermissionRationale /
 *    AppOps / canScheduleExactAlarms / persistedUriPermissions / activeNotifications），UI 自己不算状态；
 *  - 慢读数（SAF 递归遍历、应用枚举、今日用量）走 Dispatchers.IO，没查完之前显示「正在核对…」，
 *    绝不先把 0 或空列表当结论；
 *  - 每行下面的「试一试」是真调用：定位取一次真实读数、通知发一条真通知再回读系统活动通知数、
 *    闹钟排一次真 alarm 并由 Receiver 落触发证据。做不到就写明原因。
 *
 * 品牌口径：沿用 AppChrome / Ui.kt 的卡片、chip、按钮与配色 token，不新起一套样式；
 * 分类法（闹钟 / 使用时长 / 日历 / 通讯录 / 文件系统 / 位置 / 通知 / 短信 / 麦克风）按安卓自身的能力命名。
 */
private enum class PcTab(val label: String) { CAPS("系统能力"), GUIDE("手动开启"), ROOTS("我的文件夹"), APPS("应用") }

@Composable
fun PermissionCenterScreen(model: AppModel, nav: Navigator) {
    val mq = LocalMq.current
    val context = LocalContext.current
    val prefs = model.prefs

    var tab by remember { mutableStateOf(PcTab.CAPS) }
    var tick by remember { mutableStateOf(0) }              // 任何可能改变系统状态的动作之后 +1
    val resumeTick = rememberResumeTick()                   // 从系统设置/最近任务回屏也重查
    var busy by remember { mutableStateOf(true) }
    var rows by remember { mutableStateOf<List<CapabilityRow>>(emptyList()) }
    var roots by remember { mutableStateOf<List<RootStat>>(emptyList()) }
    var orphans by remember { mutableStateOf<List<String>>(emptyList()) }
    var usage by remember { mutableStateOf<List<AppUsage>?>(null) }
    var apps by remember { mutableStateOf<InstalledAppReport?>(null) }
    var trials by remember { mutableStateOf(mapOf<String, String>()) }
    var revoking by remember { mutableStateOf<RootStat?>(null) }
    var onlyLaunchable by remember { mutableStateOf(true) }
    var shownApps by remember { mutableStateOf(24) }
    // 手动开启（没有系统弹窗、要用户自己去设置里翻的那几项）+ APP 内引导弹窗。
    var manualRows by remember { mutableStateOf<List<ManualGrantRow>>(emptyList()) }
    var guiding by remember { mutableStateOf<ManualGrantRow?>(null) }
    val brand = remember { phoneBrand() }

    // 弹框与设置页都用 launcher：回来的那一刻必然重查，不依赖「用户自己回来刷新」。
    val askMany = rememberLauncherForActivityResult(ActivityResultContracts.RequestMultiplePermissions()) { tick++ }
    val treePicker = rememberLauncherForActivityResult(ActivityResultContracts.StartActivityForResult()) { res ->
        val uri = Saf.persist(context, res.data)
        trials = if (uri == null) trials + ("files" to "没有拿到目录授权（你取消了，或系统没给）")
        else {
            val label = Saf.displayName(context, uri) ?: uri.substringAfterLast('%').take(24)
            putFileRootRecord(prefs, uri, label)
            trials + ("files" to "已加入「$label」，正在真实遍历…")
        }
        tick++
    }
    val settingsBack = rememberLauncherForActivityResult(ActivityResultContracts.StartActivityForResult()) { tick++ }

    fun openSettings(intent: Intent, noteKey: String = "settings") {
        try {
            settingsBack.launch(intent)
        } catch (e: Exception) {
            // 部分定制 ROM 没有对应的设置页：如实说，并退回应用信息页。
            val fell = launchOrDefault(context, appDetailsIntent(context.packageName))
            trials = trials + ("settings:$noteKey" to if (fell) "本机没有这个系统设置页，已改开「应用信息」页" else "本机找不到任何设置入口")
            tick++
        }
    }

    LaunchedEffect(tick, resumeTick, tab) {
        busy = true
        val data = withContext(Dispatchers.IO) {
            val r = readRoots(context, prefs)
            val u = if (PermProbe.usageAccessEnabled(context)) topUsageToday(context) else null
            val a = if (tab == PcTab.APPS && apps == null) installedApps(context) else apps
            Triple(r, u, a)
        }
        roots = data.first
        usage = data.second
        apps = data.third
        orphans = orphanRoots(context, prefs)
        rows = capabilitySnapshot(context, prefs, data.first, data.second, data.third)
        manualRows = manualGrants(context)
        busy = false
    }

    fun perform(row: CapabilityRow, action: CapAction) {
        when (action) {
            CapAction.REQUEST -> {
                val perms = runtimePermissionsFor(row.key)
                if (perms.isEmpty()) {
                    nav.snack = "${row.title} 不是运行时权限，去系统设置里开"
                    openSettings(appDetailsIntent(context.packageName), row.key)
                } else {
                    PermLedger.markRequested(context, *perms)
                    askMany.launch(perms)
                }
            }
            // 媒体库三件套：一次弹框申请图片/视频/音频（≤32 回落旧存储权限），回来后逐类重查。
            CapAction.REQUEST_MEDIA -> {
                val perms = PermProbe.mediaRequestPermissions(context)
                PermLedger.markRequested(context, *perms)
                askMany.launch(perms)
            }
            // 后台位置在 Android 10+ 不能靠弹框申请，只能进「权限」页选「始终允许」。
            CapAction.REQUEST_BACKGROUND -> {
                PermLedger.markRequested(context, Manifest.permission.ACCESS_BACKGROUND_LOCATION)
                PermLedger.markSentToSettings(context, "location_background")
                openSettings(appDetailsIntent(context.packageName), row.key)
            }
            CapAction.OPEN_TREE -> {
                PermLedger.markRequested(context, SAF_ASK_KEY)
                treePicker.launch(Saf.openIntent())
            }
            CapAction.USAGE_SETTINGS -> openSettings(settingsIntent(Settings.ACTION_USAGE_ACCESS_SETTINGS), row.key)
            CapAction.EXACT_ALARM_SETTINGS ->
                openSettings(settingsIntent(Settings.ACTION_REQUEST_SCHEDULE_EXACT_ALARM, context.packageName), row.key)
            CapAction.BATTERY_SETTINGS -> openSettings(settingsIntent(Settings.ACTION_IGNORE_BATTERY_OPTIMIZATION_SETTINGS), row.key)
            CapAction.APP_SETTINGS -> openSettings(appDetailsIntent(context.packageName), row.key)
            CapAction.LOCATION_SETTINGS -> openSettings(settingsIntent(Settings.ACTION_LOCATION_SOURCE_SETTINGS), row.key)
            CapAction.NOTIFY_SETTINGS -> openSettings(appNotificationSettings(context), row.key)
        }
    }

    fun runTrial(row: CapabilityRow) {
        when (row.key) {
            "notification" -> {
                val r = sendTestNotification(context)
                trials = trials + (row.key to when {
                    r.shown -> "已投递，系统回读到 ${r.activeCount} 条活动通知"
                    else -> "没投出去：${r.reason ?: "未知原因"}"
                })
                tick++
            }
            "alarm" -> {
                val at = scheduleAlarmProof(context)
                trials = trials + (row.key to if (at == null) "排期失败：AlarmManager 没接受这次调用"
                else "已排 ${fmtTime(at, "HH:mm:ss")}（${if (PermProbe.exactAlarmEnabled(context)) "精确档" else "宽松档，可能晚几分钟" }）；到点看通知栏，真响了这里会写触发时间")
                tick++
            }
            "location" -> {
                val last = lastKnownLocation(context)
                trials = trials + (row.key to (last?.let {
                    "缓存读数 ${it.coordinate} · ${it.accuracyText} · ${fmtTime(it.atMs, "HH:mm:ss")}" + if (it.fresh) "" else "（偏旧）"
                } ?: "系统没有缓存位置"))
                val started = requestCurrentLocation(context) { r ->
                    trials = trials + (row.key to (r?.let { "实时读数 ${it.coordinate} · ${it.accuracyText}" }
                        ?: "15 秒内没取到（GPS/网络定位没出结果，或系统定位开关关着）"))
                    tick++
                }
                if (!started) {
                    trials = trials + (row.key to "没能发起定位：先给位置权限，或打开系统定位开关")
                    tick++
                }
            }
            "usage" -> {
                // 清空读数再重算：期间快照行会写「正在统计今日用量…」，不会留下旧数字冒充新结果。
                trials = trials - row.key
                usage = null
                tick++
            }
            "files" -> { tab = PcTab.ROOTS }
            else -> Unit
        }
    }

    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(horizontal = SpaceLg)) {
        TopBar(
            "系统授权",
            subtitle = "每一项都向系统现问现答：读得到才算已授权",
            onBack = { nav.pop() },
            trailing = {
                IconButton(onClick = { tick++ }) {
                    Icon(Icons.Rounded.Refresh, "重新核对", tint = if (busy) mq.textFaint else mq.textSoft)
                }
            },
        )
        Spacer(Modifier.height(SpaceXsPlus))

        Row(horizontalArrangement = Arrangement.spacedBy(SpaceSm), modifier = Modifier.horizontalScrollRow()) {
            PcTab.values().forEach { t ->
                FilterChip(
                    selected = tab == t,
                    onClick = { tab = t; tick++ },
                    label = { Text(t.label, style = MaterialTheme.typography.labelLarge) },
                    colors = chipColors(mq),
                )
            }
        }
        Spacer(Modifier.height(SpaceSmPlus))

        when (tab) {
            PcTab.CAPS -> CapabilitiesTab(
                rows = rows, busy = busy, trials = trials, onAction = ::perform, onTrial = ::runTrial,
            )
            PcTab.GUIDE -> ManualGrantsTab(
                rows = manualRows, busy = busy, brand = brand,
                onGuide = { guiding = it },
                onJump = { row ->
                    val intent = row.intent
                    if (intent == null) nav.snack = "${row.title} 在这台系统上没有可跳转的设置页"
                    else {
                        PermLedger.markSentToSettings(context, row.key)
                        openSettings(intent, row.key)
                    }
                },
            )
            PcTab.ROOTS -> RootsTab(
                roots = roots, orphans = orphans, busy = busy, notice = trials["files"],
                onAdd = { PermLedger.markRequested(context, SAF_ASK_KEY); treePicker.launch(Saf.openIntent()) },
                onRevoke = { revoking = it },
                onOpen = { openSettings(appDetailsIntent(context.packageName)) },
            )
            PcTab.APPS -> AppsTab(context, apps, onlyLaunchable, shownApps, busy, onFilter = { onlyLaunchable = it }, onMore = { shownApps += 24 })
        }

        Spacer(Modifier.height(SpaceMd))
        if (revoking != null) {
            val target = revoking!!
            ConfirmDialog(
                "收回「${target.label}」的读取授权？",
                body = "收回后系统立即停止把该目录的读权限交给我们，本页和记忆/文件页的计数会同步消失。要重新授权需要再选一次目录。",
                onConfirm = {
                    Saf.release(context, target.uri)
                    removeFileRootRecord(prefs, target.uri)
                    val gone = target.uri !in Saf.persisted(context)
                    trials = trials + ("files" to if (gone) "已收回「${target.label}」（系统持久授权列表里已不含它）"
                        else "已调用收回，但系统仍列出该目录 —— 请以系统设置为准")
                    revoking = null
                    tick++
                },
                onDismiss = { revoking = null },
            )
        }
        Spacer(Modifier.height(SpaceXxl))
    }
    val guidingRow = guiding
    if (guidingRow != null) {
        GuideDialog(
            row = guidingRow,
            brand = brand,
            onJump = {
                guiding = null
                val intent = guidingRow.intent
                if (intent == null) nav.snack = "${guidingRow.title} 在这台系统上没有可跳转的设置页"
                else {
                    PermLedger.markSentToSettings(context, guidingRow.key)
                    openSettings(intent, guidingRow.key)
                }
            },
            onDismiss = { guiding = null },
        )
    }
}

// ── 手动开启（没有系统弹窗的授权）：真实状态 + 按品牌的 APP 内引导 ────────────────

@Composable
private fun ManualGrantsTab(
    rows: List<ManualGrantRow>,
    busy: Boolean,
    brand: PhoneBrand,
    onGuide: (ManualGrantRow) -> Unit,
    onJump: (ManualGrantRow) -> Unit,
) {
    val mq = LocalMq.current
    if (rows.isEmpty()) {
        MqCard(tone = mq.surfaceAlt) {
            Text(if (busy) "正在向系统核对手动授权的状态…" else "没读到状态", style = MaterialTheme.typography.bodySmall, color = mq.textSoft)
        }
        Spacer(Modifier.height(SpaceMd))
    }
    val green = rows.count { it.state == PermState.GRANTED }
    val unreadable = rows.count { it.state == null }
    MqCard {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text("已开启 $green / ${rows.size}", style = MaterialTheme.typography.titleMedium, color = if (green > 0) Green else mq.text)
            Spacer(Modifier.width(SpaceSmPlus))
            Text(if (busy) "核对中…" else "以系统读数为准", style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
        }
        Spacer(Modifier.height(SpaceXsPlus))
        Text(
            "这几项系统不会弹框，只能你自己去设置里开。$unreadable 项系统根本没有可读开关，" +
                "所以只写「系统不提供读数」，不给绿勾也不给红叉。",
            style = MaterialTheme.typography.bodySmall, color = mq.textSoft,
        )
        Spacer(Modifier.height(SpaceXsPlus))
        Text("识别到的手机品牌：${brand.label}（只用于给出去哪儿开的路径，不影响状态判定）", style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
    }
    Spacer(Modifier.height(SpaceMd))
    rows.forEach { row ->
        ManualGrantCard(row, onGuide, onJump)
        Spacer(Modifier.height(SpaceMd))
    }
}

@Composable
private fun ManualGrantCard(row: ManualGrantRow, onGuide: (ManualGrantRow) -> Unit, onJump: (ManualGrantRow) -> Unit) {
    val mq = LocalMq.current
    val tint = capTint(row.key)
    MqCard {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Box(Modifier.size(44.dp).clip(RoundedCornerShape(CornerSmall)).background(tint.copy(alpha = if (mq.dark) 0.22f else 0.14f)), contentAlignment = Alignment.Center) {
                Icon(manualIcon(row.key), null, Modifier.size(21.dp), tint = tint)
            }
            Spacer(Modifier.width(SpaceMd))
            Column(Modifier.weight(1f)) {
                Text(row.title, style = MaterialTheme.typography.titleSmall, color = mq.text)
                Text(row.blurb, style = MaterialTheme.typography.bodySmall, color = mq.textSoft)
            }
            if (row.state == null) StatusChip("读不到", mq.textFaint)
            else StatusChip(row.state.labelZh(), stateColor(row.state, mq))
        }
        if (row.readout.isNotEmpty()) {
            Spacer(Modifier.height(SpaceSm))
            row.readout.forEach { ReadoutLine(it) }
        }
        Spacer(Modifier.height(SpaceMd))
        Row(horizontalArrangement = Arrangement.spacedBy(SpaceSm), modifier = Modifier.horizontalScrollRow()) {
            GhostButton("怎么开", { onGuide(row) }, icon = Icons.Rounded.Info)
            GhostButton("直接去设置", { onJump(row) }, icon = Icons.Rounded.OpenInNew)
        }
    }
}

/** APP 内引导弹窗：按品牌给出具体路径 + 一个跳转按钮；跳过去做完回屏会自动重查。 */
@Composable
private fun GuideDialog(row: ManualGrantRow, brand: PhoneBrand, onJump: () -> Unit, onDismiss: () -> Unit) {
    val mq = LocalMq.current
    androidx.compose.material3.AlertDialog(
        onDismissRequest = onDismiss,
        containerColor = mq.surface,
        titleContentColor = mq.text,
        title = { Text("怎么开「${row.title}」") },
        text = {
            Column {
                Text("你的手机：${brand.label}", style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
                Spacer(Modifier.height(SpaceSm))
                manualGuideSteps(row.key, brand).forEachIndexed { i, step ->
                    Row(Modifier.padding(vertical = SpaceXs), verticalAlignment = Alignment.Top) {
                        Text("${i + 1}.", style = MaterialTheme.typography.bodySmall, color = mq.accent, modifier = Modifier.width(20.dp))
                        Text(step, style = MaterialTheme.typography.bodySmall, color = mq.textSoft, modifier = Modifier.weight(1f))
                    }
                }
                Spacer(Modifier.height(SpaceSm))
                Text(
                    "点「去设置」会直接跳到对应页面（跳不到时自动退回应用信息页）。开完回到这一页，状态会重新向系统核对。",
                    style = MaterialTheme.typography.labelSmall, color = mq.textFaint,
                )
            }
        },
        confirmButton = {
            androidx.compose.material3.TextButton(onClick = onJump) { Text("去设置", color = mq.accent) }
        },
        dismissButton = {
            androidx.compose.material3.TextButton(onClick = onDismiss) { Text("先不弄", color = mq.textSoft) }
        },
    )
}

private fun manualIcon(key: String): ImageVector = when (key) {
    "overlay" -> Icons.Rounded.Apps
    "battery" -> Icons.Rounded.BatteryFull
    "notify_channel" -> Icons.Rounded.Notifications
    "exact_alarm" -> Icons.Rounded.Alarm
    "background_run" -> Icons.Rounded.History
    else -> Icons.Rounded.Refresh
}

// ── 系统能力行：全部来自 capabilitySnapshot（含麦克风），UI 不自己加行 ──────────────

@Composable
private fun CapabilitiesTab(
    rows: List<CapabilityRow>,
    busy: Boolean,
    trials: Map<String, String>,
    onAction: (CapabilityRow, CapAction) -> Unit,
    onTrial: (CapabilityRow) -> Unit,
) {
    val mq = LocalMq.current
    if (rows.isEmpty()) {
        MqCard(tone = mq.surfaceAlt) {
            Text(if (busy) "正在向系统核对各项能力的状态…" else "没读到状态", style = MaterialTheme.typography.bodySmall, color = mq.textSoft)
        }
        Spacer(Modifier.height(SpaceMd))
    }
    val green = rows.count { it.state.isGreen() }
    MqCard {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text("已授权 $green / ${rows.size}", style = MaterialTheme.typography.titleMedium, color = if (green > 0) Green else mq.text)
            Spacer(Modifier.width(SpaceSmPlus))
            Text(if (busy) "核对中…" else "以系统读数为准", style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
        }
        Spacer(Modifier.height(SpaceXsPlus))
        Text(
            "这个数只统计系统真的允许的项目；「受限」和「已授权」分开算，被降级的一律不计入。",
            style = MaterialTheme.typography.bodySmall, color = mq.textSoft,
        )
    }
    Spacer(Modifier.height(SpaceMd))
    rows.forEach { row ->
        CapabilityCard(row, trials[row.key], trials["settings:${row.key}"], onAction, onTrial)
        Spacer(Modifier.height(SpaceMd))
    }
    StateLegend()
}

@Composable
private fun CapabilityCard(
    row: CapabilityRow,
    trial: String?,
    settingsNote: String?,
    onAction: (CapabilityRow, CapAction) -> Unit,
    onTrial: (CapabilityRow) -> Unit,
) {
    val mq = LocalMq.current
    val tint = capTint(row.key)
    val color = stateColor(row.state, mq)
    MqCard {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Box(Modifier.size(44.dp).clip(RoundedCornerShape(CornerSmall)).background(tint.copy(alpha = if (mq.dark) 0.22f else 0.14f)), contentAlignment = Alignment.Center) {
                Icon(capIcon(row.key), null, Modifier.size(21.dp), tint = tint)
            }
            Spacer(Modifier.width(SpaceMd))
            Column(Modifier.weight(1f)) {
                Text(row.title, style = MaterialTheme.typography.titleSmall, color = mq.text)
                Text(row.blurb, style = MaterialTheme.typography.bodySmall, color = mq.textSoft)
            }
            StatusChip(row.state.labelZh(), color)
        }
        if (!row.declared) {
            Spacer(Modifier.height(SpaceSm))
            Text("清单里没声明这项权限，代码里的申请不会生效。", style = MaterialTheme.typography.labelSmall, color = Red)
        }
        if (row.readout.isNotEmpty()) {
            Spacer(Modifier.height(SpaceSm))
            row.readout.forEach { ReadoutLine(it) }
        }
        trial?.let {
            Spacer(Modifier.height(SpaceXsPlus))
            Row(verticalAlignment = Alignment.Top) {
                Icon(Icons.Rounded.Info, null, Modifier.size(14.dp), tint = BlueBright)
                Spacer(Modifier.width(SpaceXsPlus))
                Text(it, style = MaterialTheme.typography.bodySmall, color = BlueBright)
            }
        }
        settingsNote?.let {
            Spacer(Modifier.height(SpaceXs))
            Text(it, style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
        }
        val actions = row.actions.filter { !(it == CapAction.EXACT_ALARM_SETTINGS && Build.VERSION.SDK_INT < 31) }
        val showRequest = actions.contains(CapAction.REQUEST) && row.state.canRequest()
        val needsSettings = actions.contains(CapAction.REQUEST) && !row.state.canRequest()
        if (actions.isNotEmpty() || trialLabel(row.key) != null) {
            Spacer(Modifier.height(SpaceMd))
            Column(verticalArrangement = Arrangement.spacedBy(SpaceXsPlus)) {
                Row(horizontalArrangement = Arrangement.spacedBy(SpaceSm), modifier = Modifier.horizontalScrollRow()) {
                    if (showRequest) GhostButton("申请", { onAction(row, CapAction.REQUEST) })
                    // 弹框再也出不来（永久拒绝/受限）时给一个「去系统设置」，同时不再重复挂一个「应用信息页」。
                    if (needsSettings) GhostButton("去系统设置", { onAction(row, CapAction.APP_SETTINGS) })
                    actions.filter { it != CapAction.REQUEST && !(needsSettings && it == CapAction.APP_SETTINGS) }.forEach { a ->
                        GhostButton(actionLabel(a), { onAction(row, a) })
                    }
                }
                trialLabel(row.key)?.let { label ->
                    Row(horizontalArrangement = Arrangement.spacedBy(SpaceSm), verticalAlignment = Alignment.CenterVertically) {
                        GhostButton(label, { onTrial(row) }, icon = Icons.Rounded.OpenInNew)
                    }
                }
            }
        }
    }
}

@Composable
private fun ReadoutLine(text: String) {
    val mq = LocalMq.current
    Row(Modifier.padding(vertical = SpaceHairline), verticalAlignment = Alignment.Top) {
        Box(Modifier.size(5.dp).clip(CircleShape).background(mq.textFaint))
        Spacer(Modifier.width(SpaceSm))
        Text(text, style = MaterialTheme.typography.bodySmall, color = mq.textSoft, modifier = Modifier.weight(1f, fill = false))
    }
}

@Composable
private fun StateLegend() {
    val mq = LocalMq.current
    MqCard(tone = mq.surfaceAlt) {
        Text("状态怎么读", style = MaterialTheme.typography.titleSmall, color = mq.text)
        Spacer(Modifier.height(SpaceSm))
        PermState.values().forEach { s ->
            Row(Modifier.padding(vertical = SpaceXs), verticalAlignment = Alignment.CenterVertically) {
                StatusChip(s.labelZh(), stateColor(s, mq))
                Spacer(Modifier.width(SpaceSmPlus))
                Text(legendText(s), style = MaterialTheme.typography.bodySmall, color = mq.textSoft, modifier = Modifier.weight(1f, fill = false))
            }
        }
        Spacer(Modifier.height(SpaceSm))
        Text(
            "「未申请」是按本机记账判断的：安卓没有 API 能回答「有没有问过用户」，我们只记自己弹过的框。" +
                "所以重装或清数据后这一项会回到未申请，这不是谎报，也不会因此给你绿勾。",
            style = MaterialTheme.typography.labelSmall, color = mq.textFaint,
        )
        Spacer(Modifier.height(SpaceXsPlus))
        Text(
            "所有读数都发生在本机：位置/联系人/短信/日历/相册的读取结果只在 APP 内给你看，不进网络请求体；" +
                "你自己把其中内容粘进对话或交接卡时，那条才会发出去。",
            style = MaterialTheme.typography.labelSmall, color = mq.textFaint,
        )
    }
}

private fun legendText(s: PermState): String = when (s) {
    PermState.NOT_ASKED -> "还没申请过，现在申请会弹系统框"
    PermState.GRANTED -> "系统真的允许，读得到数据"
    PermState.DENIED -> "被拒过一次，再申请还会弹框"
    PermState.PERMANENTLY_DENIED -> "再弹不出框，只能去系统设置里改"
    PermState.RESTRICTED -> "名义上给了，但被降级或总开关关着"
}

// ── 我的文件夹（SAF 多根 + 真实遍历）────────────────────────────────────────────

@Composable
private fun RootsTab(
    roots: List<RootStat>,
    orphans: List<String>,
    busy: Boolean,
    notice: String?,
    onAdd: () -> Unit,
    onRevoke: (RootStat) -> Unit,
    onOpen: () -> Unit,
) {
    val mq = LocalMq.current
    MqCard {
        Text("存储访问框架（SAF）", style = MaterialTheme.typography.titleSmall, color = mq.text)
        Spacer(Modifier.height(SpaceXsPlus))
        Text(
            "不是运行时权限：你亲手挑哪个目录，系统就把那个目录的读权限交给我们，可以多个，也能随时收回。" +
                "下面的计数是对目录做一次真实递归数出来的，不是猜的。",
            style = MaterialTheme.typography.bodySmall, color = mq.textSoft,
        )
        Spacer(Modifier.height(SpaceMd))
        Row(horizontalArrangement = Arrangement.spacedBy(SpaceSm), verticalAlignment = Alignment.CenterVertically) {
            GhostButton("添加一个文件夹", onAdd, icon = Icons.Rounded.Add)
            Text("已授权 ${roots.size} 个目录", style = MaterialTheme.typography.labelSmall, color = if (roots.isEmpty()) mq.textFaint else Green)
        }
        notice?.let { Spacer(Modifier.height(SpaceSm)); Text(it, style = MaterialTheme.typography.bodySmall, color = BlueBright) }
    }
    if (orphans.isNotEmpty()) {
        Spacer(Modifier.height(SpaceMd))
        MqCard(tone = Red.copy(alpha = if (mq.dark) 0.14f else 0.10f)) {
            Text("有 ${orphans.size} 个目录的授权已经不在了", style = MaterialTheme.typography.titleSmall, color = mq.text)
            Spacer(Modifier.height(SpaceXsPlus))
            Text("多半是你在系统设置里撤销的。这类目录一律按「未授权」处理，不会继续显示成已连接。", style = MaterialTheme.typography.bodySmall, color = mq.textSoft)
            Spacer(Modifier.height(SpaceSmPlus))
            GhostButton("去应用设置看一眼", onOpen)
        }
    }
    if (roots.isEmpty() && orphans.isEmpty()) {
        Spacer(Modifier.height(SpaceMd))
        EmptyState(
            Icons.Rounded.Folder, "还没有已授权的文件夹",
            if (busy) "正在核对系统持久授权列表…" else "加一个之后，记忆与文件页就能真的读到里面的内容；不授权就只显示「未授权」，不会给你一个空列表冒充「0 个文件」。",
        )
    }
    roots.forEach { r ->
        Spacer(Modifier.height(SpaceMd))
        RootCard(r, onRevoke)
    }
}

@Composable
private fun RootCard(root: RootStat, onRevoke: (RootStat) -> Unit) {
    val mq = LocalMq.current
    val ok = root.walk.reachable
    MqCard {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Box(Modifier.size(40.dp).clip(RoundedCornerShape(CornerBadge)).background((if (ok) Green else Red).copy(alpha = 0.16f)), contentAlignment = Alignment.Center) {
                Icon(Icons.Rounded.Folder, null, Modifier.size(19.dp), tint = if (ok) Green else Red)
            }
            Spacer(Modifier.width(SpaceMd))
            Column(Modifier.weight(1f)) {
                Text(root.label, style = MaterialTheme.typography.titleSmall, color = mq.text, maxLines = 1)
                Text(root.uri.substringBeforeLast('/').take(46), style = MaterialTheme.typography.labelSmall, color = mq.textFaint, maxLines = 1)
            }
            StatusChip(if (ok) "读得到" else "读不到", if (ok) Green else Red)
        }
        Spacer(Modifier.height(SpaceSmPlus))
        Row(horizontalArrangement = Arrangement.spacedBy(SpaceMd)) {
            RootMetric("条目", root.countText)
            RootMetric("体积", root.sizeText())
            RootMetric("目录", if (ok) "${root.walk.dirs}" else "—")
        }
        if (root.walk.truncated) {
            Spacer(Modifier.height(SpaceSm))
            Text("超过 ${Saf.WALK_CAP} 项就停在那儿计数，显示为「${Saf.WALK_CAP}+」，不谎报总数。", style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
        }
        Spacer(Modifier.height(SpaceMd))
        GhostButton("收回这个目录的授权", { onRevoke(root) }, color = Red)
    }
}

@Composable
private fun RootMetric(key: String, value: String) {
    val mq = LocalMq.current
    Column {
        Text(value, style = MaterialTheme.typography.titleSmall, color = mq.text)
        Text(key, style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
    }
}

// ── 应用枚举 ───────────────────────────────────────────────────────────────────

@Composable
private fun AppsTab(
    context: Context,
    report: InstalledAppReport?,
    onlyLaunchable: Boolean,
    shown: Int,
    busy: Boolean,
    onFilter: (Boolean) -> Unit,
    onMore: () -> Unit,
) {
    val mq = LocalMq.current
    val pm = context.packageManager
    MqCard {
        Text("应用可见性", style = MaterialTheme.typography.titleSmall, color = mq.text)
        Spacer(Modifier.height(SpaceXsPlus))
        Text(
            if (report == null) (if (busy) "正在枚举…" else "还没枚举")
            else "本机读到 ${report.total} 个应用（${report.userCount} 个非系统），其中 ${report.launchableCount} 个可启动。" +
                if (report.seesNonLaunchable) "我们能看到不可启动的组件，说明 QUERY_ALL_PACKAGES 生效。"
                else "只看到可启动项 —— 疑似受 Android 11+ 包可见性过滤，这个数不是全量。",
            style = MaterialTheme.typography.bodySmall, color = mq.textSoft,
        )
        Spacer(Modifier.height(SpaceSmPlus))
        Row(horizontalArrangement = Arrangement.spacedBy(SpaceSm)) {
            FilterChip(selected = onlyLaunchable, onClick = { onFilter(!onlyLaunchable) }, label = { Text("仅可启动", style = MaterialTheme.typography.labelMedium) }, colors = chipColors(mq))
        }
        Spacer(Modifier.height(SpaceXsPlus))
        Text("点某个应用直接打开它在系统里的「应用信息」页。", style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
    }
    if (report == null) return
    val list = if (onlyLaunchable) report.all.filter { it.launchable } else report.all
    Spacer(Modifier.height(SpaceMd))
    MqCard(padding = 8.dp) {
        if (list.isEmpty()) Text("没有符合条件的应用。", style = MaterialTheme.typography.bodySmall, color = mq.textSoft, modifier = Modifier.padding(SpaceMd))
        list.take(shown).forEach { app ->
            Row(
                Modifier.fillMaxWidth().clip(RoundedCornerShape(CornerSmall)).clickableNoRipple {
                    launchOrDefault(context, appDetailsIntent(app.packageName))
                }.padding(horizontal = SpaceSmPlus, vertical = SpaceSm),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Box(Modifier.size(34.dp).clip(RoundedCornerShape(CornerExtraSmall)).background(mq.surfaceAlt), contentAlignment = Alignment.Center) {
                    val bmp = remember(app.packageName) {
                        runCatching { pm.getApplicationIcon(app.packageName).toBitmap(56, 56).asImageBitmap() }.getOrNull()
                    }
                    if (bmp != null) Image(bmp, null, Modifier.size(30.dp), contentScale = ContentScale.Crop)
                    else Icon(Icons.Rounded.Apps, null, Modifier.size(16.dp), tint = mq.textFaint)
                }
                Spacer(Modifier.width(SpaceSmPlus))
                Column(Modifier.weight(1f)) {
                    Text(app.label, style = MaterialTheme.typography.bodyMedium, color = mq.text, maxLines = 1)
                    Text(app.packageName, style = MaterialTheme.typography.labelSmall, color = mq.textFaint, maxLines = 1)
                }
                Tag(if (app.system) "系统" else "用户", color = if (app.system) mq.textFaint else Green)
            }
        }
        if (list.size > shown) {
            Spacer(Modifier.height(SpaceXsPlus))
            GhostButton("再显示 24 个（共 ${list.size}）", onMore, modifier = Modifier.padding(horizontal = SpaceXs))
        }
    }
}

// ── 小工具 ─────────────────────────────────────────────────────────────────────

/**
 * ON_RESUME 重查：从系统设置里手动撤销权限、从最近任务切回来，回屏必然重问一遍系统，
 * 绿灯不会停留在旧读数上。走 ContextWrapper 往上找 LifecycleOwner（MainActivity 就是），
 * 不依赖 lifecycle-runtime-compose（本工程未声明该依赖）。
 */
@Composable
private fun rememberResumeTick(): Int {
    val context = LocalContext.current
    var tick by remember { mutableStateOf(0) }
    val owner = remember(context) {
        generateSequence(context) { (it as? ContextWrapper)?.baseContext }
            .firstOrNull { it is LifecycleOwner } as? LifecycleOwner
    }
    DisposableEffect(owner) {
        val host = owner ?: return@DisposableEffect onDispose { }
        val observer = LifecycleEventObserver { _, event -> if (event == Lifecycle.Event.ON_RESUME) tick++ }
        host.lifecycle.addObserver(observer)
        onDispose { host.lifecycle.removeObserver(observer) }
    }
    return tick
}


/**
 * 给别的页面（成果文件 / 记忆）用的授权目录读数：后台遍历，没查完返回 null，
 * 调用方必须显示「正在核对…」而不是 0 个文件。
 */
@Composable
fun rememberSafRoots(model: AppModel, watch: Any? = Unit): List<RootStat>? {
    val context = LocalContext.current
    val resumeTick = rememberResumeTick()
    var roots by remember(model, context) { mutableStateOf<List<RootStat>?>(null) }
    LaunchedEffect(watch, context, resumeTick) {
        roots = withContext(Dispatchers.IO) { runCatching { readRoots(context, model.prefs) }.getOrDefault(emptyList()) }
    }
    return roots
}

/**
 * 文件 / 记忆页里的 SAF 卡片：有授权就报真实计数，没有就明写「未授权」，
 * 不给一个空列表冒充「0 个文件」。
 */
@Composable
fun SafRootsCard(model: AppModel, nav: Navigator, modifier: Modifier = Modifier) {
    val mq = LocalMq.current
    val context = LocalContext.current
    var tick by remember { mutableStateOf(0) }
    val roots = rememberSafRoots(model, tick)
    val picker = rememberLauncherForActivityResult(ActivityResultContracts.StartActivityForResult()) { res ->
        val uri = Saf.persist(context, res.data)
        if (uri != null) putFileRootRecord(model.prefs, uri, Saf.displayName(context, uri) ?: uri.substringAfterLast('%').take(24))
        tick++
    }
    MqCard(modifier) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Icon(Icons.Rounded.Folder, null, Modifier.size(20.dp), tint = if (!roots.isNullOrEmpty()) Green else mq.textFaint)
            Spacer(Modifier.width(SpaceSmPlus))
            Text("外部文件夹（SAF）", style = MaterialTheme.typography.titleSmall, color = mq.text, modifier = Modifier.weight(1f))
            Text(
                when {
                    roots == null -> "正在核对…"
                    roots.isEmpty() -> "未授权"
                    else -> "${roots.size} 个目录"
                },
                style = MaterialTheme.typography.labelMedium,
                color = if (roots != null && roots.isNotEmpty()) Green else mq.textFaint,
            )
        }
        Spacer(Modifier.height(SpaceSm))
        if (roots == null) {
            Text("正在向系统读持久授权列表，查完之前不报数字。", style = MaterialTheme.typography.bodySmall, color = mq.textSoft)
        } else if (roots.isEmpty()) {
            Text("你还没挑过目录，所以这里一个文件都不显示 —— 不是「没有文件」，是「还没授权」。", style = MaterialTheme.typography.bodySmall, color = mq.textSoft)
        } else {
            roots.take(3).forEach { r ->
                Row(Modifier.padding(vertical = SpaceXs), verticalAlignment = Alignment.CenterVertically) {
                    Text(r.label, style = MaterialTheme.typography.bodySmall, color = mq.text, maxLines = 1, modifier = Modifier.weight(1f, fill = false))
                    Spacer(Modifier.width(SpaceSmPlus))
                    Text("${r.countText} · ${r.sizeText()}", style = MaterialTheme.typography.labelSmall, color = if (r.walk.reachable) mq.textSoft else Amber)
                }
            }
            if (roots.size > 3) Text("…另有 ${roots.size - 3} 个目录", style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
        }
        Spacer(Modifier.height(SpaceSmPlus))
        Row(horizontalArrangement = Arrangement.spacedBy(SpaceSm)) {
            GhostButton(if (roots.isNullOrEmpty()) "选择一个文件夹" else "再加一个", {
                PermLedger.markRequested(context, SAF_ASK_KEY)
                picker.launch(Saf.openIntent())
            }, icon = Icons.Rounded.Add)
            GhostButton("管理授权", { nav.go(Route.Permissions) })
        }
    }
}


/**
 * 给 Today / Profile / Settings 用的授权摘要：内部含 ContentResolver 计数，走 Dispatchers.IO，
 * 查完之前返回 null（调用方显示「正在向系统核对…」，而不是先给一个 0 或绿勾）。
 */
@Composable
fun rememberPermSummary(model: AppModel): PermSummary? {
    val context = LocalContext.current
    val resumeTick = rememberResumeTick()
    var summary by remember(model, context) { mutableStateOf<PermSummary?>(null) }
    LaunchedEffect(context, resumeTick) {
        summary = withContext(Dispatchers.IO) { runCatching { permSummary(context, model.prefs) }.getOrNull() }
    }
    return summary
}

/** 每行「申请」到底要哪些运行时权限；特殊访问（闹钟/使用时长/SAF）不在这里，走系统设置。 */
private fun runtimePermissionsFor(key: String): Array<String> = when (key) {
    "calendar" -> arrayOf(Manifest.permission.READ_CALENDAR)
    "contacts" -> arrayOf(Manifest.permission.READ_CONTACTS)
    "sms" -> arrayOf(Manifest.permission.READ_SMS)
    "microphone" -> arrayOf(Manifest.permission.RECORD_AUDIO)
    "location" -> arrayOf(Manifest.permission.ACCESS_FINE_LOCATION, Manifest.permission.ACCESS_COARSE_LOCATION)
    "notification" -> if (Build.VERSION.SDK_INT >= 33) arrayOf(Manifest.permission.POST_NOTIFICATIONS) else emptyArray()
    else -> emptyArray()
}

private fun actionLabel(a: CapAction): String = when (a) {
    CapAction.REQUEST -> "申请"
    CapAction.REQUEST_MEDIA -> "申请媒体权限（照片/视频/音频）"
    CapAction.REQUEST_BACKGROUND -> "始终允许（去设置）"
    CapAction.OPEN_TREE -> "选择文件夹"
    CapAction.USAGE_SETTINGS -> "使用情况访问设置"
    CapAction.EXACT_ALARM_SETTINGS -> "精确闹钟设置"
    CapAction.BATTERY_SETTINGS -> "忽略电池优化"
    CapAction.APP_SETTINGS -> "应用信息页"
    CapAction.LOCATION_SETTINGS -> "系统定位开关"
    CapAction.NOTIFY_SETTINGS -> "通知设置"
}

private fun trialLabel(key: String): String? = when (key) {
    "notification" -> "发一条测试通知（回读系统通知数）"
    "alarm" -> "排一次 20 秒后的真实提醒"
    "location" -> "读一次当前位置"
    "usage" -> "重新统计今日用量"
    else -> null
}

private fun capIcon(key: String): ImageVector = when (key) {
    "alarm" -> Icons.Rounded.Alarm
    "usage" -> Icons.Rounded.History
    "calendar" -> Icons.Rounded.CalendarMonth
    "contacts" -> Icons.Rounded.Contacts
    "files" -> Icons.Rounded.Folder
    "location" -> Icons.Rounded.MyLocation
    "microphone" -> Icons.Rounded.Mic
    "notification" -> Icons.Rounded.Notifications
    "sms" -> Icons.Rounded.Sms
    else -> Icons.Rounded.Apps
}

private fun capTint(key: String): Color = when (key) {
    "alarm" -> Strike
    "usage" -> BlueBright
    "calendar" -> BlueBright
    "contacts" -> BrandBlue
    "files" -> BrandBlue
    "location" -> Green
    "microphone" -> BlueBright
    "notification" -> Green
    "sms" -> Amber
    else -> BrandBlue
}

private fun stateColor(s: PermState, mq: Mq): Color = when (s) {
    PermState.GRANTED -> Green
    PermState.RESTRICTED -> Amber
    PermState.DENIED -> Amber
    PermState.PERMANENTLY_DENIED -> Red
    PermState.NOT_ASKED -> mq.textFaint
}
