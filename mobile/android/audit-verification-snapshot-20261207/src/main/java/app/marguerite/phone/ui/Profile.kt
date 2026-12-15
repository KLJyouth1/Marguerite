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
import androidx.compose.material.icons.rounded.PhoneAndroid
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material.icons.automirrored.rounded.ReceiptLong
import androidx.compose.material.icons.rounded.Storefront
import androidx.compose.material.icons.rounded.VideoLibrary
import androidx.compose.material.icons.automirrored.rounded.SendToMobile
import androidx.compose.material.icons.rounded.Usb
import androidx.compose.material.icons.rounded.VerifiedUser
import androidx.compose.material.icons.rounded.WorkspacePremium
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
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
import app.marguerite.phone.BuiltInSkills
import app.marguerite.phone.OfficialAccount
import app.marguerite.phone.RpcPhase
import app.marguerite.phone.fmtTime
import app.marguerite.phone.mcpSubtitle
import app.marguerite.phone.now
import app.marguerite.phone.skillsSubtitle
import kotlinx.coroutines.launch

@Composable
fun ProfileScreen(model: AppModel, nav: Navigator) {
    val mq = LocalMq.current
    val cloud by model.cloud.status.collectAsState()
    val cloudCopy = cloudStatusCopy(cloud)
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(horizontal = 20.dp)) {
        // 这页从 1.3.0 起不再是底栏 tab（第 5 格给了 Mallow），所以按子路由补一条带返回的顶栏：
        // 首页快捷区「我的」瓷贴 nav.go(Route.Me) 进来后，底栏会隐藏，没有这根返回键就成了死胡同。
        TopBar("我的", subtitle = "账户 · 桌面配对 · Skills 与 MCP · 本机数据", onBack = { nav.pop() })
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
                CloudStatusChip(cloud)
                Spacer(Modifier.height(6.dp))
                StatusChip(
                    desktopStatusCopy(
                        model.desktop.paired,
                        isDesktopReauthNotice(model.desktop.notice),
                        model.desktop.lastSync,
                        model.desktop.notice,
                    ).badge,
                    if (model.desktop.paired) mq.accent else mq.textFaint,
                )
            }
        }
        Spacer(Modifier.height(22.dp))
        SectionLabel("账户与权益"); Spacer(Modifier.height(8.dp))
        MqCard(tone = mq.surfaceAlt, onClick = { nav.go(Route.Account) }) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Icon(Icons.Rounded.WorkspacePremium, null, Modifier.size(22.dp), tint = cloudToneColor(cloudCopy.tone))
                Spacer(Modifier.width(12.dp))
                Column(Modifier.weight(1f)) {
                    Text(cloudCopy.title, style = MaterialTheme.typography.titleSmall, color = mq.text)
                    Text(
                        cloudCopy.detail.lineSequence().firstOrNull().orEmpty() +
                            if (cloudCopy.pendingLocalChanges > 0) " · ${cloudCopy.pendingLocalChanges} 项本地修改未确认云同步" else "",
                        style = MaterialTheme.typography.bodySmall, color = mq.textSoft, maxLines = 2,
                    )
                }
                Icon(Icons.Rounded.ChevronRight, null, Modifier.size(18.dp), tint = mq.textFaint)
            }
        }
        Spacer(Modifier.height(22.dp))
        SectionLabel("工作台"); Spacer(Modifier.height(4.dp))
        MqCard(tone = mq.surface, padding = 6.dp) {
            RowAction(
                Icons.Rounded.DesktopWindows,
                "桌面配对",
                desktopStatusCopy(
                    model.desktop.paired,
                    isDesktopReauthNotice(model.desktop.notice),
                    model.desktop.lastSync,
                    model.desktop.notice,
                ).let { copy ->
                    if (model.desktop.paired && model.desktop.lastSync > 0L)
                        "${copy.badge} · 最近回读 ${fmtTime(model.desktop.lastSync)}"
                    else copy.detail.lineSequence().firstOrNull().orEmpty()
                },
                { nav.go(Route.Pairing) },
            )
            androidx.compose.material3.HorizontalDivider(color = mq.line, modifier = Modifier.padding(start = 70.dp))
            RowAction(Icons.Rounded.Memory, "记忆", "${model.memories.size} 条 · 置顶 ${model.memories.count { it.pinned }}", { nav.go(Route.MemoryAll()) })
            androidx.compose.material3.HorizontalDivider(color = mq.line, modifier = Modifier.padding(start = 70.dp))
            // 计数口径跟着通道状态走：没连上网关就只报本机清单，并直说未同步。
            RowAction(Icons.Rounded.Extension, "Skills 与 MCP",
                if (model.rpc.phase == RpcPhase.READY) "${skillsSubtitle(model.rpc.phase, model.rpc.skills)} · ${mcpSubtitle(model.rpc.phase, model.rpc.servers)}"
                else "本机启用 ${model.enabledSkills.size}/${BuiltInSkills.size} 项 · 未连接网关，未同步到桌面端",
                { nav.go(Route.Skills) })
            androidx.compose.material3.HorizontalDivider(color = mq.line, modifier = Modifier.padding(start = 70.dp))
            RowAction(Icons.Rounded.FolderOpen, "成果文件", "${app.marguerite.phone.Artifacts.list(LocalContext.current).size} 个文件", { nav.go(Route.Files) })
            androidx.compose.material3.HorizontalDivider(color = mq.line, modifier = Modifier.padding(start = 70.dp))
            RowAction(Icons.AutoMirrored.Rounded.ReceiptLong, "存单库", "截图与文档本机识别 · 发票样式 + 日志格式", { nav.go(Route.Receipts) })
            androidx.compose.material3.HorizontalDivider(color = mq.line, modifier = Modifier.padding(start = 70.dp))
            RowAction(Icons.Rounded.VideoLibrary, "视频调研", "逐次授权投屏抓帧 · 本机 OCR 生成要点存单", { nav.go(Route.VideoResearch) })
            androidx.compose.material3.HorizontalDivider(color = mq.line, modifier = Modifier.padding(start = 70.dp))
            RowAction(Icons.AutoMirrored.Rounded.SendToMobile, "交接卡", "文本 / 图片 / 短信 / 拨号，由你确认后手动发出", { nav.go(Route.Handoff) })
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
            // 授权摘要要走后台：它含联系人/短信/日历的真实计数，压在主线程上会掉帧。
            val perm = rememberPermSummary(model)
            RowAction(Icons.Rounded.VerifiedUser, "系统授权", perm?.label ?: "正在向系统核对…", { nav.go(Route.Permissions) })
            androidx.compose.material3.HorizontalDivider(color = mq.line, modifier = Modifier.padding(start = 70.dp))
            RowAction(Icons.Rounded.Settings, "设置", "外观、称呼、通知、数据", { nav.go(Route.Settings) })
            androidx.compose.material3.HorizontalDivider(color = mq.line, modifier = Modifier.padding(start = 70.dp))
            RowAction(Icons.Rounded.Info, "关于 Marguerite", "版本 ${BuildConfig.VERSION_NAME}", { nav.go(Route.About) })
        }
        Spacer(Modifier.height(32.dp))
    }
}


fun openUrl(context: android.content.Context, url: String): Boolean = try { context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(url)).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)); true } catch (e: Exception) { false }

fun normalizePairingCode(raw: String): String = raw.filter { it.isDigit() }.take(6)

@Composable
fun PairingScreen(model: AppModel, nav: Navigator) {
    val mq = LocalMq.current
    val scope = rememberCoroutineScope()
    val clipboard = LocalClipboardManager.current
    val cloud by model.cloud.status.collectAsState()
    val d = model.desktop
    var code by remember { mutableStateOf("") }
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(horizontal = 20.dp)) {
        TopBar("桌面配对", subtitle = "手机看进度，桌面端做研究", onBack = { nav.pop() })
        Spacer(Modifier.height(8.dp))
        PairingCloudSummary(cloud, onManage = { nav.go(Route.Account) })
        Spacer(Modifier.height(14.dp))
        if (d.paired) {
            MqCard(tone = mq.surfaceAlt) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    val pct = d.progress?.percent?.let { it / 100f }
                    if (pct != null) ProgressRing(pct, 72.dp) else Box(Modifier.size(72.dp).clip(CircleShape).background(mq.accent.copy(alpha = 0.15f)), contentAlignment = Alignment.Center) { Icon(Icons.Rounded.DesktopWindows, null, Modifier.size(30.dp), tint = mq.accent) }
                    Spacer(Modifier.width(16.dp))
                    Column { Text("桌面已配对", style = MaterialTheme.typography.titleMedium, color = mq.text); Spacer(Modifier.height(4.dp)); Text(d.progressText(), style = MaterialTheme.typography.bodySmall, color = mq.textSoft); Text("上次真实进度回读 " + if (d.lastSync > 0) fmtTime(d.lastSync) else "尚未成功", style = MaterialTheme.typography.labelSmall, color = mq.textFaint) }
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
                MqField(code, { code = normalizePairingCode(it) }, label = "配对码", placeholder = "000000", singleLine = true, maxLines = 1)
                Spacer(Modifier.height(8.dp))
                GhostButton(
                    "从剪贴板粘贴配对码",
                    {
                        val pasted = clipboard.getText()?.text.orEmpty()
                        code = normalizePairingCode(pasted)
                        if (code.length != 6) nav.snack = "剪贴板中未找到有效六位配对码"
                    },
                    Modifier.fillMaxWidth(),
                    icon = Icons.Rounded.ContentCopy,
                )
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
            Row(Modifier.fillMaxWidth().clip(RoundedCornerShape(CornerTile)).background(mq.surfaceAlt).clickableNoRipple { clipboard.setText(AnnotatedString("adb reverse tcp:18790 tcp:18790")); nav.snack = "命令已复制" }.padding(horizontal = 12.dp, vertical = 10.dp), verticalAlignment = Alignment.CenterVertically) {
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
    val context = LocalContext.current
    val status by model.cloud.status.collectAsState()
    val legacy = model.account
    val desktop = model.desktop
    Column(Modifier.fillMaxSize()) {
        TopBar("账户与设备", subtitle = "移动登录 · 旧设备授权 · 桌面配对", onBack = { nav.pop() })
        AccountCenterContent(
            status = status,
            legacy = LegacyDeviceUi(
                authorized = legacy.authorized,
                hasAccess = legacy.hasLegacyAccess,
                userCode = legacy.userCode,
                deadline = legacy.deadline,
                busy = legacy.busy,
                message = legacy.message,
            ),
            desktopPaired = desktop.paired,
            desktopNeedsReauth = isDesktopReauthNotice(desktop.notice),
            desktopLastSyncMs = desktop.lastSync,
            desktopNotice = desktop.notice,
            site = OfficialAccount.SITE,
            onLogin = { email, password ->
                model.cloud.login(email, password, "Marguerite Android").ok
            },
            onLogout = { model.cloud.logout() },
            onRefreshEntitlement = { model.cloud.syncEntitlement() },
            onRefreshSession = { model.cloud.refreshNow() },
            onRepair = { model.cloud.repairCloudLogin() },
            onSelectOrg = model.cloud::selectOrg,
            onLegacyStart = { legacy.start() },
            onLegacyPoll = { legacy.poll() },
            onLegacyRefresh = { legacy.refresh() },
            onLegacyForget = legacy::forget,
            onOpenWebsite = { url ->
                if (!openUrl(context, url)) nav.snack = "无法打开浏览器；请手动访问 $url"
            },
            onOpenPairing = { nav.go(Route.Pairing) },
            modelsSection = {
                val identity = status.identity
                val owner = model.customModels.ownerKey(identity?.userId)
                val selectedOrg = identity?.selectedOrgId.orEmpty()
                val catalog = app.marguerite.phone.catalogSnapshot(
                    status.catalog, identity?.userId.orEmpty(), selectedOrg, status.entitlement,
                )
                val entitlement = status.entitlement?.takeIf { it.userId == identity?.userId && it.orgId == selectedOrg }
                    ?.payload?.let { app.marguerite.phone.parseEntitlement(it, selectedOrg) }
                ModelsAndEntitlementSection(
                    status = status,
                    catalog = catalog,
                    entitlement = entitlement,
                    customModels = model.customModels.modelsForUser(owner),
                    ownerUserId = owner,
                    store = model.customModels,
                    busy = status.phase == app.marguerite.phone.CloudPhase.AUTHENTICATING ||
                        status.phase == app.marguerite.phone.CloudPhase.REFRESHING,
                    onSyncCatalog = { model.cloud.syncCatalog() },
                    onSyncEntitlement = { model.cloud.syncEntitlement() },
                    onSelectOfficial = { item ->
                        val session = model.currentSession()
                        model.setSessionModel(session.id, app.marguerite.phone.ModelSelection(
                            source = app.marguerite.phone.ModelSource.OFFICIAL,
                            modelId = item.id,
                            displayName = item.displayName,
                        ))
                        nav.snack = "已为当前会话选择 ${item.displayName}；发送前会重新检查 relay 真实就绪状态。"
                    },
                    onSelectCustom = { item ->
                        val session = model.currentSession()
                        model.setSessionModel(session.id, app.marguerite.phone.ModelSelection(
                            source = app.marguerite.phone.ModelSource.CUSTOM,
                            modelId = item.modelId,
                            customId = item.id,
                            displayName = item.displayName,
                        ))
                        nav.snack = "已为当前会话选择自定义模型 ${item.displayName}。"
                    },
                    onSelectLocal = {
                        val session = model.currentSession()
                        model.setSessionModel(session.id, app.marguerite.phone.ModelSelection())
                        nav.snack = "当前会话已切换为本机规则。"
                    },
                    onCheckRelay = { model.modelRouter.relayStatus() },
                    onManageDesktop = { nav.go(Route.Pairing) },
                    onNotice = { nav.snack = it },
                )
            },
        )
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
            fun setTaskNotifications(enabled: Boolean) {
                model.applyNotifications(enabled)
                if (enabled) {
                    var restored = 0
                    model.tasks.forEach { task ->
                        val armed = task.due > now() && task.status != app.marguerite.phone.Status.DONE &&
                            app.marguerite.phone.Reminders.schedule(context, task.id, task.title, task.due)
                        if (armed) restored++
                        if (task.reminded != armed) model.updateTask(task.copy(reminded = armed))
                    }
                    nav.snack = "已恢复 $restored 条未来任务提醒"
                } else {
                    app.marguerite.phone.reminders.ReminderScheduler.cancelTaskReminders(context)
                    model.tasks.filter { it.reminded }.forEach { model.updateTask(it.copy(reminded = false)) }
                    nav.snack = "已撤销所有任务闹钟；交接卡的独立提醒不受影响"
                }
            }
            RowAction(Icons.Rounded.Notifications, "任务提醒", if (model.notifications) "到点发通知" else "已关闭", { setTaskNotifications(!model.notifications) }) {
                Switch(checked = model.notifications, onCheckedChange = ::setTaskNotifications, colors = SwitchDefaults.colors(checkedTrackColor = mq.accent, checkedThumbColor = mq.onAccent))
            }
        }
        Spacer(Modifier.height(18.dp))
        SectionLabel("系统授权"); Spacer(Modifier.height(8.dp))
        MqCard {
            val perm = rememberPermSummary(model)
            RowAction(Icons.Rounded.VerifiedUser, "8 项系统能力", perm?.label ?: "正在向系统核对…", { nav.go(Route.Permissions) })
            Spacer(Modifier.height(6.dp))
            Text(
                "绿灯只在系统真说「允许」时才亮：闹钟看 canScheduleExactAlarms、使用时长看 AppOps 特殊访问、" +
                    "文件夹看系统持久授权列表、通知会回读活动通知数。被降级的一律标「受限」，不算已授权。",
                style = MaterialTheme.typography.bodySmall, color = mq.textSoft,
            )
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
            KeyValueRow("官网", ""); Text(OfficialAccount.SITE, style = MaterialTheme.typography.bodySmall, color = mq.accent, modifier = Modifier.clickableNoRipple { openUrl(context, OfficialAccount.SITE) })
            KeyValueRow("官网接口（设备授权）", OfficialAccount.SITE)
            KeyValueRow("包名", BuildConfig.APPLICATION_ID)
            KeyValueRow("桌面网关", model.desktop.origin)
        }
        Spacer(Modifier.height(14.dp))
        MqCard { Text("本应用是 Marguerite 的手机端：记录、提醒、证据与桌面进度。深度研究、写作与执行在桌面端完成。", style = MaterialTheme.typography.bodySmall, color = mq.textSoft) }
        Spacer(Modifier.height(32.dp))
    }
}
