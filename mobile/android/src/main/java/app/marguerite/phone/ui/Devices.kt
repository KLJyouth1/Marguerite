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
import app.marguerite.phone.ContractError
import app.marguerite.phone.DeviceSelf
import app.marguerite.phone.PermSummary
import app.marguerite.phone.RpcPhase
import app.marguerite.phone.fmtTime
import app.marguerite.phone.label
import app.marguerite.phone.now
import app.marguerite.phone.roleDetailOf
import app.marguerite.phone.roleLabelOf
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
                // 契约档位暂停期：服务还在，但这一拍一个请求都没发 —— 不得只写「运行中」。
                BridgeCtl.running && BridgeCtl.pausedByContract -> "运行中 · 心跳已暂停（契约档位，不发请求）"
                BridgeCtl.running -> "运行中"
                BridgeCtl.lastError.isNotEmpty() -> BridgeCtl.lastError
                else -> "未开启"
            },
            "最后心跳" to if (beat > 0) fmtTime(beat, "MM月dd日 HH:mm:ss") else "未知（常驻链路没开或还没跳）",
            "权限健康度" to (perm?.label ?: "正在向系统核对…"),
        ),
    )
}

/** 失败类别的短标签：只说「发生了什么」，不猜「为什么」；完整原因在「配对诊断」行。 */
private fun failKindLabel(kind: String): String = when (kind) {
    "refused" -> "连不上：网关没在监听"
    "timeout" -> "连上了但没应答（超时）"
    "dns" -> "地址解析失败"
    "tls" -> "TLS 握手失败"
    "bad_url" -> "网关地址无效"
    "network" -> "网络不可用"
    "unauthorized" -> "配对凭据失效"
    "unauthorized_without_credential" -> "网关以 401 拒绝（请求未带设备令牌）"
    "forbidden" -> "网关拒绝（权限不足）"
    "not_found" -> "接口不存在（版本不匹配）"
    "server" -> "网关内部错误"
    "other" -> "请求失败"
    else -> "未知错误"
}

private fun failKindTone(kind: String): DeviceTone = when (kind) {
    "timeout", "server", "network", "other" -> DeviceTone.WARN
    else -> DeviceTone.OFF
}

/**
 * 桌面网关读数：配对态、心跳真实结果、进度与 RPC 通道；电量/网络手机读不到。
 *
 * 纪律（对应设计文档硬约束 9「状态以执行侧事件为准」）：
 * 「在线」只在**最近一拍心跳真的成功**时给出。网关被杀掉之后，下一拍失败必须立刻把
 * 标签翻成真实原因（拒绝连接 / 超时 / 凭据失效），不许靠 lastBeat 的新鲜度继续显示在线。
 * 常驻链路没开时手机根本没有在探测，所以只能写「无法确认」，不许写在线也不许写离线。
 */
/**
 * RPC 通道被挡住时的「在线」格口径：`UNREACHABLE` / `RPC_UNAUTHORIZED` 时**不得**凭 HTTP 心跳断言在线，
 * 只如实写通道状态 + 最近一次心跳时间。其它相位返回 null，既有诚实口径不受影响。
 */
fun desktopRpcBlockedCopy(phase: RpcPhase, lastBeat: Long): String? = when (phase) {
    RpcPhase.UNREACHABLE, RpcPhase.RPC_UNAUTHORIZED -> {
        val beatText = if (lastBeat > 0) fmtTime(lastBeat, "MM月dd日 HH:mm:ss") else "未知（没有成功过）"
        "RPC 通道：${phase.label()} · 最近一次心跳 $beatText（以通道状态为准，不据此判定连通）"
    }
    else -> null
}

/**
 * 桌面在线域（心跳轴）的三态，供只读这一域的界面用：
 * true = 常驻链路在跑且最近一拍心跳成功且新鲜；false = 最近一拍真的失败；
 * null = 未知（没配对 / 常驻链路没开 / 还没拍过 / 心跳已过期）。
 *
 * 纪律：任务进度（/api/phone/progress 的 percent）**不参与**判定——进度是另一条状态域，
 * 不可得时只能写未知，不得据此断言桌面在线或离线。
 */
fun desktopLinkState(
    paired: Boolean,
    beating: Boolean,
    beatOk: Boolean,
    attempt: Long,
    beat: Long,
    nowMs: Long,
): Boolean? = when {
    !paired -> null
    beating && beatOk && beat > 0 && nowMs - beat < BridgeCtl.HEARTBEAT_MS * 2 -> true
    beating && !beatOk && attempt > 0 -> false
    else -> null
}

fun readDesktopDevice(model: AppModel): DeviceReading {
    val d = model.desktop
    val beat = BridgeCtl.lastBeat
    val attempt = BridgeCtl.lastAttempt
    val beatOk = BridgeCtl.lastBeatOk
    val beating = BridgeCtl.running
    // 「配对已失效」以持久化标记为唯一权威口径：失效后既不得显示已配对，也不得显示在线；
    // 它与「未配对」（本机根本没有令牌）必须可区分。
    val pairingInvalid = d.pairingInvalid
    val fresh = beat > 0 && now() - beat < BridgeCtl.HEARTBEAT_MS * 2
    // 只有「常驻链路在跑 + 最近一拍失败 + 真的试过」才算链路失败。
    val linkFailed = beating && !beatOk && attempt > 0
    // RPC 通道不可达 / 未授权时，心跳再新鲜也不能拿来断言在线（两条通道各自如实）。
    val rpcBlocked = desktopRpcBlockedCopy(model.rpc.phase, beat)
    val online = when {
        rpcBlocked != null -> rpcBlocked
        pairingInvalid -> "配对已失效，需重新签发配对码"
        !d.paired -> "未配对"
        linkFailed -> failKindLabel(d.lastFailKind)
        beating && beatOk && fresh -> "在线（心跳新鲜）"
        beating && beatOk -> "心跳已过期"
        beating -> "已配对 · 等待首拍"
        d.lastSync > 0 -> "已配对 · 常驻链路未开启（无法确认桌面是否在线）"
        else -> "已配对 · 尚未同步过"
    }
    val tone = when {
        rpcBlocked != null -> DeviceTone.OFF
        pairingInvalid -> DeviceTone.OFF
        !d.paired -> DeviceTone.OFF
        linkFailed -> failKindTone(d.lastFailKind)
        beating && beatOk && fresh -> DeviceTone.OK
        beating && beatOk -> DeviceTone.WARN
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
            "最后成功心跳" to if (beat > 0) fmtTime(beat, "MM月dd日 HH:mm:ss") else "未知（没有成功过）",
            "最后一次试连" to if (attempt > 0) fmtTime(attempt, "MM月dd日 HH:mm:ss") + (if (beatOk) " · 成功" else " · 失败") else "未知（还没试过）",
            "失败原因" to when {
                linkFailed -> d.notice.ifBlank { BridgeCtl.lastError.ifBlank { "未知" } }
                beating && beatOk -> "无（最近一拍成功）"
                else -> "未知（没在探测或还没拍过，不能断言没有失败）"
            },
            "上次进度回读" to if (d.lastSync > 0) fmtTime(d.lastSync, "MM月dd日 HH:mm:ss") else "未知",
            "任务进度" to if (pairingInvalid) "配对已失效；旧进度已停止更新，需重新配对后真实回读" else d.progressText(),
            "配对状态" to when {
                !d.credentialPresent -> "未配对（本机没有设备令牌）"
                pairingInvalid -> "已失效（令牌仍保留在本机，需在桌面端重新签发配对码）"
                else -> "已配对（令牌加密保存在本机）"
            },
            "配对诊断" to d.notice.ifBlank {
                when {
                    pairingInvalid -> "需重新配对"
                    beating && beatOk -> "暂无错误（最近一拍成功）"
                    else -> "未知（还没有任何探测结果）"
                }
            },
            // 下一步只读契约 guidance（唯一映射），不手写判断；没有契约投影时不猜。
            "下一步" to nextStepRow(d.lastContractError),
            "官网云端" to cloudStatusCopy(model.cloud.currentStatus()).badge +
                "（与桌面配对独立；不代表桌面在线）",
            "RPC 通道" to when (model.rpc.phase) {
                RpcPhase.READY -> "已就绪（${model.rpc.methods.size} 个方法）"
                else -> model.rpc.statusText
            },
            "本机档位" to deviceRoleRow(BridgeCtl.self),
        ),
    )
}

private data class Battery(val percent: Int, val levelText: String, val chargeText: String)

/** 下一步：只读契约 guidance 的如实说明（ErrorGuidanceActions 是唯一映射）；没有投影时写未知，不猜。 */
private fun nextStepRow(error: ContractError?): String {
    val note = error?.let { errorActionNote(ErrorGuidanceActions.planFor(it).entry) }.orEmpty()
    return when {
        note.isNotEmpty() -> note
        error != null -> "未知（本次失败没有给出下一步）"
        else -> "未知（还没有任何探测结果）"
    }
}

/**
 * 本机档位：只读握手回报的 scopes。没有握手就没有档位——
 * 不根据「能调到哪些方法」反推，也不根据配对时的选择猜测。
 */
private fun deviceRoleRow(self: DeviceSelf?): String = when {
    self == null -> "未上报（本轮尚未握手，无法确认档位）"
    self.isOwner -> "本机 owner（本地连接）"
    else -> "${roleLabelOf(self.scopes)} · ${roleDetailOf(self.scopes)}"
}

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
                .padding(horizontal = SpaceLg).padding(bottom = SpaceXxl),
        ) {
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                Column(Modifier.weight(1f)) {
                    Text("设备状态", style = MaterialTheme.typography.headlineSmall, color = mq.text)
                    Spacer(Modifier.height(SpaceHairline))
                    Text("读数现问现答 · 读不到的写未知", style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
                }
                Box(
                    Modifier.size(44.dp).clip(CircleShape).background(mq.surfaceAlt).clickableNoRipple { tick++ },
                    contentAlignment = Alignment.Center,
                ) { Icon(Icons.Rounded.Refresh, "重新读数", Modifier.size(20.dp), tint = mq.textSoft) }
            }
            Spacer(Modifier.height(SpaceMd))
            val list = listOfNotNull(phone, desktop)
            if (list.isEmpty()) {
                MqCard(tone = mq.surfaceAlt) {
                    Text("正在向系统与网关读数…", style = MaterialTheme.typography.bodySmall, color = mq.textSoft)
                }
            }
            list.forEach { r ->
                DeviceCard(r)
                Spacer(Modifier.height(SpaceMd))
            }
            Spacer(Modifier.height(SpaceXs))
            MqCard(tone = mq.surfaceAlt) {
                Text("读不到什么", style = MaterialTheme.typography.titleSmall, color = mq.text)
                Spacer(Modifier.height(SpaceXsPlus))
                Text(
                    "桌面端的电量与网络不在手机可读范围内，所以那两格固定写「未知」；" +
                        "「在线」只在最近一拍心跳真的成功时才给——网关被杀掉后，下一拍失败会立刻显示真实原因" +
                        "（拒绝连接 / 超时 / 凭据失效）。常驻链路没开时手机根本没在探测，只写「无法确认」，不猜。" +
                        "RPC 通道不可达或未授权时同样不写在线，只显示通道状态与最近一次心跳。",
                    style = MaterialTheme.typography.bodySmall, color = mq.textSoft,
                )
                Spacer(Modifier.height(SpaceSmPlus))
                Row(horizontalArrangement = Arrangement.spacedBy(SpaceSm)) {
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
            Spacer(Modifier.width(SpaceMd))
            Column(Modifier.weight(1f)) {
                Text(r.title, style = MaterialTheme.typography.titleSmall, color = mq.text)
                Text(r.subtitle, style = MaterialTheme.typography.labelSmall, color = mq.textFaint, maxLines = 1)
            }
            StatusChip(r.online, color)
        }
        Spacer(Modifier.height(SpaceSmPlus))
        r.rows.forEach { (k, v) ->
            Row(Modifier.fillMaxWidth().padding(vertical = SpaceXs), verticalAlignment = Alignment.Top) {
                Text(k, style = MaterialTheme.typography.bodySmall, color = mq.textSoft, modifier = Modifier.width(84.dp))
                Text(v, style = MaterialTheme.typography.bodySmall, color = mq.text, modifier = Modifier.weight(1f))
            }
        }
    }
}

private fun deviceIcon(title: String): ImageVector =
    if (title == "本机") Icons.Rounded.PhoneAndroid else Icons.Rounded.Devices
