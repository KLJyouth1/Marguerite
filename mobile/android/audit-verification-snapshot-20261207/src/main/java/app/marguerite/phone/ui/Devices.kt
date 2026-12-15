package app.marguerite.phone.ui

import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.net.ConnectivityManager
import android.net.NetworkCapabilities
import android.os.BatteryManager
import android.os.Build
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Devices
import androidx.compose.material.icons.rounded.PhoneAndroid
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import app.marguerite.phone.AppModel
import app.marguerite.phone.BridgeCtl
import app.marguerite.phone.PermSummary
import app.marguerite.phone.RpcPhase
import app.marguerite.phone.fmtTime
import app.marguerite.phone.now
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlin.math.roundToInt

// ─────────────────────────────────────────────────────────────────────────────
// Devices.kt — 「设备状态」抽屉（APP 2.0 聊天页顶部右区）。
//
// 纪律：每一格都是现问现答的读数。系统不给的字段一律写「未知」，绝不拿 0 或编造的数字
// 冒充「已连接」。目前能读到的设备只有两类：本机（这部手机）与桌面网关；
// 桌面端的电量/网络手机读不到，所以那两格永远是「未知」——这是事实，不是缺陷。
// ─────────────────────────────────────────────────────────────────────────────

enum class DeviceTone { OK, WARN, OFF, UNKNOWN }

/** 一台设备的读数卡：标题 + 副标题 + 在线判定 + 若干「字段 → 值」。 */
data class DeviceReading(
    val title: String,
    val subtitle: String,
    val online: String,
    val tone: DeviceTone,
    val rows: List<Pair<String, String>>,
)

/** 本机读数：电量/充电/网络/系统/型号/常驻链路心跳/权限健康度，全部走系统 API。 */
fun readPhoneDevice(ctx: Context, perm: PermSummary?): DeviceReading {
    val battery = readBattery(ctx)
    val beat = BridgeCtl.lastBeat
    val online = when {
        battery.percent < 0 -> "运行中（电量读不到）"
        else -> "运行中"
    }
    return DeviceReading(
        title = "本机",
        subtitle = "${Build.MANUFACTURER} ${Build.MODEL}".trim(),
        online = online,
        tone = DeviceTone.OK,
        rows = listOf(
            "电量" to battery.levelText,
            "充电" to battery.chargeText,
            "网络" to readNetwork(ctx),
            "系统" to "Android ${Build.VERSION.RELEASE}（API ${Build.VERSION.SDK_INT}）",
            "常驻链路" to when {
                BridgeCtl.running -> "运行中"
                BridgeCtl.lastError.isNotEmpty() -> BridgeCtl.lastError
                else -> "未开启"
            },
            "最后心跳" to if (beat > 0) fmtTime(beat, "MM月dd日 HH:mm:ss") else "未知（常驻链路没开或还没跳）",
            "权限健康度" to (perm?.label ?: "正在向系统核对…"),
        ),
    )
}

/** 桌面网关读数：配对态、心跳新鲜度、进度与 RPC 通道；电量/网络手机读不到。 */
fun readDesktopDevice(model: AppModel): DeviceReading {
    val d = model.desktop
    val beat = BridgeCtl.lastBeat
    val needsReauth = isDesktopReauthNotice(d.notice)
    val fresh = beat > 0 && now() - beat < BridgeCtl.HEARTBEAT_MS * 2
    val online = when {
        needsReauth -> "配对凭据失效，请重新配对"
        !d.paired -> "未配对"
        fresh -> "在线（心跳新鲜）"
        beat > 0 -> "心跳已过期"
        d.lastSync > 0 -> "已配对 · 本轮没有心跳"
        else -> "已配对 · 尚未同步过"
    }
    val tone = when {
        needsReauth -> DeviceTone.OFF
        !d.paired -> DeviceTone.OFF
        fresh -> DeviceTone.OK
        beat > 0 -> DeviceTone.WARN
        else -> DeviceTone.UNKNOWN
    }
    return DeviceReading(
        title = "桌面网关",
        subtitle = d.origin,
        online = online,
        tone = tone,
        rows = listOf(
            "电量" to "未知（桌面端不上报，手机读不到）",
            "网络" to "未知（桌面端不上报，手机读不到）",
            "最后心跳" to if (beat > 0) fmtTime(beat, "MM月dd日 HH:mm:ss") else "未知",
            "上次进度回读" to if (d.lastSync > 0) fmtTime(d.lastSync, "MM月dd日 HH:mm:ss") else "未知",
            "任务进度" to if (needsReauth) "凭据已失效；旧进度已清除，需重新配对后真实回读" else d.progressText(),
            "配对诊断" to d.notice.ifBlank { if (needsReauth) "需重新配对" else "暂无错误" },
            "官网云端" to cloudStatusCopy(model.cloud.currentStatus()).badge +
                "（与桌面配对独立；不代表桌面在线）",
            "RPC 通道" to when (model.rpc.phase) {
                RpcPhase.READY -> "已就绪（${model.rpc.methods.size} 个方法）"
                else -> model.rpc.statusText
            },
        ),
    )
}

private data class Battery(val percent: Int, val levelText: String, val chargeText: String)

/** 电量：读系统的粘性广播；拿不到就写未知，不返回 0。 */
private fun readBattery(ctx: Context): Battery {
    val intent = runCatching {
        ctx.registerReceiver(null, IntentFilter(Intent.ACTION_BATTERY_CHANGED))
    }.getOrNull()
        ?: return Battery(-1, "未知（读不到系统电量广播）", "未知")
    val level = intent.getIntExtra(BatteryManager.EXTRA_LEVEL, -1)
    val scale = intent.getIntExtra(BatteryManager.EXTRA_SCALE, -1)
    val status = intent.getIntExtra(BatteryManager.EXTRA_STATUS, -1)
    val percent = if (level >= 0 && scale > 0) (level * 100f / scale).roundToInt() else -1
    val charge = when (status) {
        BatteryManager.BATTERY_STATUS_CHARGING -> "充电中"
        BatteryManager.BATTERY_STATUS_FULL -> "已充满"
        BatteryManager.BATTERY_STATUS_DISCHARGING -> "未充电"
        BatteryManager.BATTERY_STATUS_NOT_CHARGING -> "未充电"
        else -> "未知"
    }
    return Battery(percent, if (percent < 0) "未知" else "$percent%", charge)
}

/** 网络：只看当前活动网络的能力；没连上写「未连接」，读不到写「未知」。 */
private fun readNetwork(ctx: Context): String {
    val cm = ctx.getSystemService(ConnectivityManager::class.java) ?: return "未知（没有连接服务）"
    val active = runCatching { cm.activeNetwork }.getOrNull() ?: return "未连接"
    val caps = runCatching { cm.getNetworkCapabilities(active) }.getOrNull() ?: return "未知（读不到网络能力）"
    return when {
        caps.hasTransport(NetworkCapabilities.TRANSPORT_WIFI) -> "Wi‑Fi"
        caps.hasTransport(NetworkCapabilities.TRANSPORT_CELLULAR) -> "蜂窝"
        caps.hasTransport(NetworkCapabilities.TRANSPORT_ETHERNET) -> "有线"
        caps.hasTransport(NetworkCapabilities.TRANSPORT_VPN) -> "VPN"
        else -> "已连接（类型未知）"
    }
}

private fun toneColor(tone: DeviceTone, mq: Mq): Color = when (tone) {
    DeviceTone.OK -> Green
    DeviceTone.WARN -> Amber
    DeviceTone.OFF -> Red
    DeviceTone.UNKNOWN -> mq.textFaint
}

/** 设备状态抽屉：两台设备逐格读数 + 一条「读不到什么」的说明。 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun DeviceStatusSheet(model: AppModel, nav: Navigator, onDismiss: () -> Unit) {
    val mq = LocalMq.current
    val context = LocalContext.current
    val perm = rememberPermSummary(model)
    var tick by remember { mutableStateOf(0) }
    var phone by remember { mutableStateOf<DeviceReading?>(null) }
    var desktop by remember { mutableStateOf<DeviceReading?>(null) }
    LaunchedEffect(tick, perm) {
        val p = withContext(Dispatchers.IO) { runCatching { readPhoneDevice(context, perm) }.getOrNull() }
        phone = p
        desktop = readDesktopDevice(model)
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
                    Text("设备状态", style = MaterialTheme.typography.headlineSmall, color = mq.text)
                    Spacer(Modifier.height(2.dp))
                    Text("读数现问现答 · 读不到的写未知", style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
                }
                Box(
                    Modifier.size(44.dp).clip(CircleShape).background(mq.surfaceAlt).clickableNoRipple { tick++ },
                    contentAlignment = Alignment.Center,
                ) { Icon(Icons.Rounded.Refresh, "重新读数", Modifier.size(20.dp), tint = mq.textSoft) }
            }
            Spacer(Modifier.height(14.dp))
            val list = listOfNotNull(phone, desktop)
            if (list.isEmpty()) {
                MqCard(tone = mq.surfaceAlt) {
                    Text("正在向系统与网关读数…", style = MaterialTheme.typography.bodySmall, color = mq.textSoft)
                }
            }
            list.forEach { r ->
                DeviceCard(r)
                Spacer(Modifier.height(12.dp))
            }
            Spacer(Modifier.height(4.dp))
            MqCard(tone = mq.surfaceAlt) {
                Text("读不到什么", style = MaterialTheme.typography.titleSmall, color = mq.text)
                Spacer(Modifier.height(6.dp))
                Text(
                    "桌面端的电量与网络不在手机可读范围内，所以那两格固定写「未知」；" +
                        "常驻链路没开时「最后心跳」也是未知。要让心跳跳起来，去连接页把常驻链路打开。",
                    style = MaterialTheme.typography.bodySmall, color = mq.textSoft,
                )
                Spacer(Modifier.height(10.dp))
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    GhostButton("连接设备", { onDismiss(); nav.go(Route.Pairing) })
                    GhostButton("系统授权", { onDismiss(); nav.go(Route.Permissions) })
                }
            }
        }
    }
}

@Composable
private fun DeviceCard(r: DeviceReading) {
    val mq = LocalMq.current
    val color = toneColor(r.tone, mq)
    MqCard {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Box(
                Modifier.size(42.dp).clip(CircleShape).background(color.copy(alpha = if (mq.dark) 0.20f else 0.14f)),
                contentAlignment = Alignment.Center,
            ) { Icon(deviceIcon(r.title), null, Modifier.size(20.dp), tint = color) }
            Spacer(Modifier.width(12.dp))
            Column(Modifier.weight(1f)) {
                Text(r.title, style = MaterialTheme.typography.titleSmall, color = mq.text)
                Text(r.subtitle, style = MaterialTheme.typography.labelSmall, color = mq.textFaint, maxLines = 1)
            }
            StatusChip(r.online, color)
        }
        Spacer(Modifier.height(10.dp))
        r.rows.forEach { (k, v) ->
            Row(Modifier.fillMaxWidth().padding(vertical = 4.dp), verticalAlignment = Alignment.Top) {
                Text(k, style = MaterialTheme.typography.bodySmall, color = mq.textSoft, modifier = Modifier.width(84.dp))
                Text(v, style = MaterialTheme.typography.bodySmall, color = mq.text, modifier = Modifier.weight(1f))
            }
        }
    }
}

private fun deviceIcon(title: String): ImageVector =
    if (title == "本机") Icons.Rounded.PhoneAndroid else Icons.Rounded.Devices
