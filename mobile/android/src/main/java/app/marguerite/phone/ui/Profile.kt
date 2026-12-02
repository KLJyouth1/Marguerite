package app.marguerite.phone.ui

import android.content.Intent
import android.net.Uri
import androidx.compose.foundation.background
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
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.AccountCircle
import androidx.compose.material.icons.rounded.ContentCopy
import androidx.compose.material.icons.rounded.DesktopWindows
import androidx.compose.material.icons.rounded.Extension
import androidx.compose.material.icons.rounded.FolderOpen
import androidx.compose.material.icons.rounded.Groups
import androidx.compose.material.icons.rounded.Info
import androidx.compose.material.icons.rounded.Link
import androidx.compose.material.icons.rounded.Memory
import androidx.compose.material.icons.rounded.OpenInNew
import androidx.compose.material.icons.rounded.PhoneAndroid
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material.icons.rounded.Storefront
import androidx.compose.material.icons.rounded.Usb
import androidx.compose.material.icons.rounded.WorkspacePremium
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.rounded.ChevronRight
import androidx.compose.material.icons.rounded.Notifications
import androidx.compose.material.icons.rounded.Settings
import androidx.compose.material.icons.rounded.Delete
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import app.marguerite.phone.AppModel
import app.marguerite.phone.BuildConfig
import app.marguerite.phone.OfficialAccount
import app.marguerite.phone.fmtTime
import app.marguerite.phone.now
import kotlinx.coroutines.launch

@Composable
fun ProfileScreen(model: AppModel, nav: Navigator) {
    val mq = LocalMq.current
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(horizontal = 20.dp)) {
        Spacer(Modifier.height(12.dp))
        Row(verticalAlignment = Alignment.CenterVertically) {
            // app-ui §1.7：虹彩珍珠环头像（环 3dp + 白缝 2dp，虹彩只在环上）
            AppAvatarRing(72.dp) {
                Box(Modifier.fillMaxSize().background(mq.accent), contentAlignment = Alignment.Center) { Text(model.userName.take(1).ifBlank { "M" }, style = MaterialTheme.typography.headlineMedium, color = mq.onAccent) }
            }
            Spacer(Modifier.width(16.dp))
            Column(Modifier.weight(1f)) {
                Text(model.userName.ifBlank { "未命名" }, style = MaterialTheme.typography.headlineSmall, color = mq.text)
                Spacer(Modifier.height(4.dp))
                Text("助理 · ${model.assistantName}", style = MaterialTheme.typography.bodyMedium, color = mq.textSoft)
            }
            Column(horizontalAlignment = Alignment.End) {
                if (model.account.hasAccess) StatusChip("官网已授权", Green) else StatusChip("本机模式", mq.textSoft)
                Spacer(Modifier.height(6.dp)); if (model.desktop.paired) StatusChip("桌面已配对", mq.accent)
            }
        }
        Spacer(Modifier.height(22.dp))
        SectionLabel("账户与权益"); Spacer(Modifier.height(8.dp))
        MqCard(tone = mq.surfaceAlt, onClick = { nav.go(Route.Account) }) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Icon(Icons.Rounded.WorkspacePremium, null, Modifier.size(22.dp), tint = if (model.account.hasAccess) Green else mq.accent)
                Spacer(Modifier.width(12.dp))
                Column(Modifier.weight(1f)) {
                    Text(if (model.account.hasAccess) "官网设备已授权" else "未绑定官网账户", style = MaterialTheme.typography.titleSmall, color = mq.text)
                    Text(if (model.account.hasAccess) model.account.message.lineSequence().firstOrNull() ?: "" else "申请设备码，在官网批准后领取权益。", style = MaterialTheme.typography.bodySmall, color = mq.textSoft, maxLines = 2)
                }
                Icon(Icons.Rounded.ChevronRight, null, Modifier.size(18.dp), tint = mq.textFaint)
            }
        }
        Spacer(Modifier.height(22.dp))
        SectionLabel("工作台"); Spacer(Modifier.height(4.dp))
        MqCard(tone = mq.surface, padding = 6.dp) {
            RowAction(Icons.Rounded.DesktopWindows, "桌面配对", if (model.desktop.paired) "已配对 · ${fmtTime(model.desktop.lastSync)}" else "未配对 · 用 USB 转发连桌面", { nav.go(Route.Pairing) })
            androidx.compose.material3.HorizontalDivider(color = mq.line, modifier = Modifier.padding(start = 70.dp))
            RowAction(Icons.Rounded.Memory, "记忆", "${model.memories.size} 条 · 置顶 ${model.memories.count { it.pinned }}", { nav.go(Route.MemoryAll()) })
            androidx.compose.material3.HorizontalDivider(color = mq.line, modifier = Modifier.padding(start = 70.dp))
            RowAction(Icons.Rounded.Extension, "Skills 与 MCP", "启用 ${model.enabledSkills.size} 个技能 · ${model.mcpServers.size} 个 MCP", { nav.go(Route.Skills) })
            androidx.compose.material3.HorizontalDivider(color = mq.line, modifier = Modifier.padding(start = 70.dp))
            RowAction(Icons.Rounded.FolderOpen, "成果文件", "${app.marguerite.phone.Artifacts.list(LocalContext.current).size} 个文件", { nav.go(Route.Files) })
        }
        Spacer(Modifier.height(12.dp))
        SectionLabel("生态与协作"); Spacer(Modifier.height(4.dp))
        MqCard(tone = mq.surface, padding = 6.dp) {
            RowAction(Icons.Rounded.Storefront, "生态商城", "技能、资产与 Pro 能力", { nav.go(Route.Market) })
            androidx.compose.material3.HorizontalDivider(color = androidx.compose.material3.MaterialTheme.colorScheme.outline, modifier = Modifier.padding(start = 70.dp))
            RowAction(Icons.Rounded.Groups, "团队与企业", "${model.members.size} 位成员", { nav.go(Route.Team) })
        }
        Spacer(Modifier.height(12.dp))
        SectionLabel("本机"); Spacer(Modifier.height(4.dp))
        MqCard(tone = mq.surface, padding = 6.dp) {
            RowAction(Icons.Rounded.PhoneAndroid, "生活渠道", "日历、通讯录、短信、相册", { nav.go(Route.Life) })
            androidx.compose.material3.HorizontalDivider(color = mq.line, modifier = Modifier.padding(start = 70.dp))
            RowAction(Icons.Rounded.Settings, "设置", "外观、称呼、通知、数据", { nav.go(Route.Settings) })
            androidx.compose.material3.HorizontalDivider(color = mq.line, modifier = Modifier.padding(start = 70.dp))
            RowAction(Icons.Rounded.Info, "关于 Marguerite", "版本 ${BuildConfig.VERSION_NAME}", { nav.go(Route.About) })
        }
        Spacer(Modifier.height(32.dp))
    }
}


fun openUrl(context: android.content.Context, url: String): Boolean = try { context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(url)).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)); true } catch (e: Exception) { false }

@Composable
fun PairingScreen(model: AppModel, nav: Navigator) {
    val mq = LocalMq.current
    val scope = rememberCoroutineScope()
    val clipboard = LocalClipboardManager.current
    val d = model.desktop
    var code by remember { mutableStateOf("") }
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(horizontal = 20.dp)) {
        TopBar("桌面配对", subtitle = "手机看进度，桌面端做研究", onBack = { nav.pop() })
        Spacer(Modifier.height(8.dp))
        if (d.paired) {
            MqCard(tone = mq.surfaceAlt) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    val pct = d.progress?.percent?.let { it / 100f }
                    if (pct != null) ProgressRing(pct, 72.dp) else Box(Modifier.size(72.dp).clip(CircleShape).background(mq.accent.copy(alpha = 0.15f)), contentAlignment = Alignment.Center) { Icon(Icons.Rounded.DesktopWindows, null, Modifier.size(30.dp), tint = mq.accent) }
                    Spacer(Modifier.width(16.dp))
                    Column { Text("桌面已配对", style = MaterialTheme.typography.titleMedium, color = mq.text); Spacer(Modifier.height(4.dp)); Text(d.progressText(), style = MaterialTheme.typography.bodySmall, color = mq.textSoft); Text("上次同步 ${fmtTime(d.lastSync)}", style = MaterialTheme.typography.labelSmall, color = mq.textFaint) }
                }
                Spacer(Modifier.height(14.dp))
                Row(horizontalArrangement = androidx.compose.foundation.layout.Arrangement.spacedBy(10.dp)) {
                    GhostButton("刷新", { scope.launch { d.refresh() } }, Modifier.weight(1f), icon = Icons.Rounded.Refresh)
                    GhostButton("撤销配对", { scope.launch { d.revoke() } }, Modifier.weight(1f))
                }
            }
        } else {
            MqCard(tone = mq.surfaceAlt) {
                Text("输入桌面端签发的六位配对码", style = MaterialTheme.typography.titleMedium, color = mq.text)
                Spacer(Modifier.height(14.dp))
                MqField(code, { code = it.filter { c -> c.isDigit() }.take(6) }, label = "配对码", placeholder = "000000", singleLine = true, maxLines = 1)
                Spacer(Modifier.height(14.dp))
                PrimaryButton("配对", { scope.launch { d.redeem(code) } }, enabled = code.length == 6 && !d.busy, icon = Icons.Rounded.Usb)
                Spacer(Modifier.height(12.dp))
                GhostButton("测试连接", { scope.launch { d.probe() } }, Modifier.fillMaxWidth(), icon = Icons.Rounded.PhoneAndroid)
            }
        }
        if (d.notice.isNotEmpty()) { Spacer(Modifier.height(12.dp)); Text(d.notice, style = MaterialTheme.typography.bodySmall, color = Strike) }
        Spacer(Modifier.height(24.dp))
        SectionLabel("怎么配对"); Spacer(Modifier.height(8.dp))
        MqCard(tone = mq.surface) {
            StepLine("1", "在桌面端打开「会话」页，点「手机配对」，签发一个六位码。")
            StepLine("2", "用 USB 连接电脑，在电脑上执行端口转发，让手机能访问桌面网关：")
            Row(Modifier.fillMaxWidth().clip(RoundedCornerShape(12.dp)).background(mq.surfaceAlt).clickableNoRipple { clipboard.setText(AnnotatedString("adb reverse tcp:18790 tcp:18790")); nav.snack = "命令已复制" }.padding(horizontal = 12.dp, vertical = 10.dp), verticalAlignment = Alignment.CenterVertically) {
                Text("adb reverse tcp:18790 tcp:18790", style = MaterialTheme.typography.bodySmall, color = mq.accent, modifier = Modifier.weight(1f))
                Icon(Icons.Rounded.ContentCopy, "复制", Modifier.size(16.dp), tint = mq.textSoft)
            }
            StepLine("3", "回到这里输入配对码。配对只传进度，桌面端随时可以撤销。")
        }
        Spacer(Modifier.height(18.dp))
        MqCard(tone = mq.surface) { KeyValueRow("网关地址", d.origin); KeyValueRow("凭据", "仅保存在本机加密存储，不上传") }
        Spacer(Modifier.height(32.dp))
    }
}

@Composable
fun StepLine(n: String, text: String) {
    val mq = LocalMq.current
    Row(Modifier.padding(vertical = 6.dp)) {
        Box(Modifier.size(24.dp).clip(CircleShape).background(mq.accent.copy(alpha = 0.16f)), contentAlignment = Alignment.Center) { Text(n, style = MaterialTheme.typography.labelSmall, color = mq.accent) }
        Spacer(Modifier.width(12.dp))
        Text(text, style = MaterialTheme.typography.bodySmall, color = mq.textSoft, modifier = Modifier.weight(1f))
    }
}

@Composable
fun AccountScreen(model: AppModel, nav: Navigator) {
    val mq = LocalMq.current
    val scope = rememberCoroutineScope()
    val context = LocalContext.current
    val a = model.account
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(horizontal = 20.dp)) {
        TopBar("账户与权益", subtitle = "授权由官网处理：${OfficialAccount.SITE}", onBack = { nav.pop() })
        Spacer(Modifier.height(10.dp))
        MqCard(tone = mq.surfaceAlt) {
            when {
                !a.authorized -> {
                    Text("尚未绑定", style = MaterialTheme.typography.titleMedium, color = mq.text)
                    Spacer(Modifier.height(6.dp))
                    Text("申请一个设备码，到官网登录并批准后，这台手机就能读取你的档位与权益。令牌只发给上面的官网地址。", style = MaterialTheme.typography.bodySmall, color = mq.textSoft)
                    Spacer(Modifier.height(14.dp))
                    PrimaryButton("申请官网设备授权", { scope.launch { a.start() } }, enabled = !a.busy)
                }
                !a.hasAccess -> {
                    Text("设备码", style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
                    Text(a.userCode, style = MaterialTheme.typography.displayMedium, color = mq.accent, modifier = Modifier.fillMaxWidth(), textAlign = TextAlign.Center)
                    Text("有效期至 ${fmtTime(a.deadline)}", style = MaterialTheme.typography.labelSmall, color = mq.textFaint, modifier = Modifier.fillMaxWidth(), textAlign = TextAlign.Center)
                    Spacer(Modifier.height(14.dp))
                    PrimaryButton("在官网批准此设备", { openUrl(context, "${OfficialAccount.SITE}/account/?device=" + Uri.encode(a.userCode)) }, icon = Icons.Rounded.OpenInNew)
                    Spacer(Modifier.height(10.dp))
                    GhostButton("已批准，领取权益", { scope.launch { a.poll() } }, Modifier.fillMaxWidth())
                }
                else -> {
                    Row(verticalAlignment = Alignment.CenterVertically) { StatusChip("官网已授权", Green); Spacer(Modifier.weight(1f)); Text("权益到期 " + fmtTime(a.deadline), style = MaterialTheme.typography.labelSmall, color = mq.textFaint) }
                    Spacer(Modifier.height(12.dp))
                    Text(a.message.ifBlank { "尚未读取权益。" }, style = MaterialTheme.typography.bodySmall, color = mq.textSoft)
                    Spacer(Modifier.height(14.dp))
                    PrimaryButton("刷新官网权益", { scope.launch { a.refresh() } }, enabled = !a.busy)
                    Spacer(Modifier.height(10.dp))
                    GhostButton("在官网管理或撤销设备", { openUrl(context, "${OfficialAccount.SITE}/account/") }, Modifier.fillMaxWidth(), icon = Icons.Rounded.OpenInNew)
                }
            }
            if (a.message.isNotEmpty() && !a.hasAccess) { Spacer(Modifier.height(10.dp)); Text(a.message, style = MaterialTheme.typography.bodySmall, color = Strike) }
            if (a.authorized) { Spacer(Modifier.height(10.dp)); GhostButton("清除本机授权信息", { a.forget() }, Modifier.fillMaxWidth(), color = Red) }
        }
        Spacer(Modifier.height(20.dp))
        SectionLabel("说明"); Spacer(Modifier.height(6.dp))
        Text("· 设备授权走官网的设备码流程，手机不会保存你的官网密码。\n· 档位、价格与权益以账户中心实际开通状态为准。\n· 官网接口不可达时会保持未绑定，不会把「连不上」当成「没权益」。", style = MaterialTheme.typography.bodySmall, color = mq.textSoft)
        Spacer(Modifier.height(32.dp))
    }
}

@Composable
fun SettingsScreen(model: AppModel, nav: Navigator) {
    val mq = LocalMq.current
    val context = LocalContext.current
    var user by remember { mutableStateOf(model.userName) }
    var assistant by remember { mutableStateOf(model.assistantName) }
    var confirm by remember { mutableStateOf(false) }
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(horizontal = 20.dp)) {
        TopBar("设置", onBack = { nav.pop() })
        Spacer(Modifier.height(10.dp))
        SectionLabel("称呼"); Spacer(Modifier.height(8.dp))
        MqCard {
            MqField(user, { user = it.take(24) }, label = "你的称呼"); Spacer(Modifier.height(10.dp))
            MqField(assistant, { assistant = it.take(16) }, label = "助理的名字"); Spacer(Modifier.height(14.dp))
            PrimaryButton("保存", { model.rename(user, assistant); nav.snack = "已保存" }, enabled = user.isNotBlank() && assistant.isNotBlank())
        }
        Spacer(Modifier.height(18.dp))
        SectionLabel("外观"); Spacer(Modifier.height(8.dp))
        MqCard {
            Row(horizontalArrangement = androidx.compose.foundation.layout.Arrangement.spacedBy(8.dp)) {
                listOf("system" to "跟随系统", "dark" to "深色", "light" to "浅色").forEach { (k, label) ->
                    FilterChip(selected = model.theme == k, onClick = { model.applyTheme(k) }, label = { Text(label) }, colors = chipColors(mq))
                }
            }
        }
        Spacer(Modifier.height(18.dp))
        SectionLabel("通知"); Spacer(Modifier.height(8.dp))
        MqCard {
            RowAction(Icons.Rounded.Notifications, "任务提醒", if (model.notifications) "到点发通知" else "已关闭", { model.applyNotifications(!model.notifications) }) { Switch(checked = model.notifications, onCheckedChange = { model.applyNotifications(it) }, colors = SwitchDefaults.colors(checkedTrackColor = mq.accent, checkedThumbColor = mq.onAccent)) }
        }
        Spacer(Modifier.height(18.dp))
        SectionLabel("桌面网关"); Spacer(Modifier.height(8.dp))
        MqCard { KeyValueRow("地址", model.desktop.origin); KeyValueRow("方式", "USB 端口转发（adb reverse），仅回环地址可用明文") }
        Spacer(Modifier.height(18.dp))
        SectionLabel("数据"); Spacer(Modifier.height(8.dp))
        MqCard(tone = mq.surface, padding = 6.dp) {
            RowAction(Icons.Rounded.Delete, "清除本机数据", "任务、证据、记忆、会话、配对与授权全部清空", { confirm = true }, destructive = true)
        }
        Spacer(Modifier.height(32.dp))
    }
    if (confirm) ConfirmDialog("清除本机数据", "会删除这台手机上的全部 Marguerite 数据并回到开屏引导，无法恢复。", onConfirm = {
        model.prefs.edit().clear().commit(); model.vault.write("account", ""); model.vault.write("desktopToken", "")
        android.os.Process.killProcess(android.os.Process.myPid())
    }, onDismiss = { confirm = false })
}

@Composable
fun AboutScreen(model: AppModel, nav: Navigator) {
    val mq = LocalMq.current
    val context = LocalContext.current
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(horizontal = 20.dp)) {
        TopBar("关于", onBack = { nav.pop() })
        Spacer(Modifier.height(20.dp))
        Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.Center) {
            AppAvatarRing(116.dp) { Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) { DaisyMark(96.dp) } }
        }
        Spacer(Modifier.height(16.dp))
        Text("Marguerite", style = MaterialTheme.typography.headlineMedium, color = mq.text, modifier = Modifier.fillMaxWidth(), textAlign = TextAlign.Center)
        Text("手机端 ${BuildConfig.VERSION_NAME}", style = MaterialTheme.typography.bodySmall, color = mq.textSoft, modifier = Modifier.fillMaxWidth(), textAlign = TextAlign.Center)
        Spacer(Modifier.height(24.dp))
        MqCard {
            KeyValueRow("官网", ""); Text("https://kljyouth1.github.io/Marguerite/", style = MaterialTheme.typography.bodySmall, color = mq.accent, modifier = Modifier.clickableNoRipple { openUrl(context, "https://kljyouth1.github.io/Marguerite/") })
            KeyValueRow("官网接口（设备授权）", OfficialAccount.SITE)
            KeyValueRow("包名", BuildConfig.APPLICATION_ID)
            KeyValueRow("桌面网关", model.desktop.origin)
        }
        Spacer(Modifier.height(14.dp))
        MqCard { Text("本应用是 Marguerite 的手机端：记录、提醒、证据与桌面进度。深度研究、写作与执行在桌面端完成。", style = MaterialTheme.typography.bodySmall, color = mq.textSoft) }
        Spacer(Modifier.height(32.dp))
    }
}
