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
import androidx.compose.material.icons.rounded.LocalFlorist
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
import app.marguerite.phone.BridgeCtl
import app.marguerite.phone.BuildConfig
import app.marguerite.phone.BuiltInSkills
import app.marguerite.phone.MallowGrowth
import app.marguerite.phone.OfficialAccount
import app.marguerite.phone.RpcPhase
import app.marguerite.phone.fmtTime
import app.marguerite.phone.mcpSubtitle
import app.marguerite.phone.now
import app.marguerite.phone.skillsSubtitle
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

@Composable
fun ProfileScreen(model: AppModel, nav: Navigator) {
    val mq = LocalMq.current
    val cloud by model.cloud.status.collectAsState()
    val cloudCopy = cloudStatusCopy(cloud)
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(horizontal = SpaceLg)) {
        // 这页从 1.3.0 起不再是底栏 tab（第 5 格给了 Mallow），所以按子路由补一条带返回的顶栏：
        // 首页快捷区「我的」瓷贴 nav.go(Route.Me) 进来后，底栏会隐藏，没有这根返回键就成了死胡同。
        TopBar("我的", subtitle = "账户 · 桌面配对 · Skills 与 MCP · 本机数据", onBack = { nav.pop() })
        Spacer(Modifier.height(SpaceMd))
        Row(verticalAlignment = Alignment.CenterVertically) {
            // app-ui §1.7：虹彩珍珠环头像（环 3dp + 白缝 2dp，虹彩只在环上）
            AppAvatarRing(72.dp) {
                Box(Modifier.fillMaxSize().background(mq.accent), contentAlignment = Alignment.Center) { Text(model.userName.take(1).ifBlank { "M" }, style = MaterialTheme.typography.headlineMedium, color = mq.onAccent) }
            }
            Spacer(Modifier.width(SpaceLg))
            Column(Modifier.weight(1f)) {
                Text(model.userName.ifBlank { "未命名" }, style = MaterialTheme.typography.headlineSmall, color = mq.text)
                Spacer(Modifier.height(SpaceXs))
                Text("助理 · ${model.assistantName}", style = MaterialTheme.typography.bodyMedium, color = mq.textSoft)
            }
            Column(horizontalAlignment = Alignment.End) {
                CloudStatusChip(cloud)
                Spacer(Modifier.height(SpaceXsPlus))
                StatusChip(
                    desktopStatusCopy(
                        model.desktop.paired,
                        model.desktop.pairingInvalid || isDesktopReauthNotice(model.desktop.notice),
                        model.desktop.lastSync,
                        model.desktop.notice,
                    ).badge,
                    if (model.desktop.paired) mq.accent else mq.textFaint,
                )
            }
        }
        Spacer(Modifier.height(SpaceXl))
        SectionLabel("账户与权益"); Spacer(Modifier.height(SpaceSm))
        MqCard(tone = mq.surfaceAlt, onClick = { nav.go(Route.Account) }) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Icon(Icons.Rounded.WorkspacePremium, null, Modifier.size(22.dp), tint = cloudToneColor(cloudCopy.tone))
                Spacer(Modifier.width(SpaceMd))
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
        Spacer(Modifier.height(SpaceXl))
        SectionLabel("工作台"); Spacer(Modifier.height(SpaceXs))
        MqCard(tone = mq.surface, padding = 6.dp) {
            RowAction(
                Icons.Rounded.DesktopWindows,
                "桌面配对",
                desktopStatusCopy(
                    model.desktop.paired,
                    model.desktop.pairingInvalid || isDesktopReauthNotice(model.desktop.notice),
                    model.desktop.lastSync,
                    model.desktop.notice,
                ).let { copy ->
                    if (model.desktop.paired && model.desktop.lastSync > 0L)
                        "${copy.badge} · 最近回读 ${fmtTime(model.desktop.lastSync)}"
                    else copy.detail.lineSequence().firstOrNull().orEmpty()
                },
                { nav.go(Route.Pairing) },
            )
            androidx.compose.material3.HorizontalDivider(color = mq.line, modifier = Modifier.padding(start = RowActionTextInset))
            RowAction(Icons.Rounded.Memory, "记忆", "${model.memories.size} 条 · 置顶 ${model.memories.count { it.pinned }}", { nav.go(Route.MemoryAll()) })
            androidx.compose.material3.HorizontalDivider(color = mq.line, modifier = Modifier.padding(start = RowActionTextInset))
            // 计数口径跟着通道状态走：没连上网关就只报本机清单，并直说未同步。
            RowAction(Icons.Rounded.Extension, "Skills 与 MCP",
                if (model.rpc.phase == RpcPhase.READY) "${skillsSubtitle(model.rpc.phase, model.rpc.skills)} · ${mcpSubtitle(model.rpc.phase, model.rpc.servers)}"
                else "本机启用 ${model.enabledSkills.size}/${BuiltInSkills.size} 项 · 未连接网关，未同步到桌面端",
                { nav.go(Route.Skills) })
            androidx.compose.material3.HorizontalDivider(color = mq.line, modifier = Modifier.padding(start = RowActionTextInset))
            RowAction(Icons.Rounded.FolderOpen, "成果文件", "${app.marguerite.phone.Artifacts.list(LocalContext.current).size} 个文件", { nav.go(Route.Files) })
            androidx.compose.material3.HorizontalDivider(color = mq.line, modifier = Modifier.padding(start = RowActionTextInset))
            RowAction(Icons.AutoMirrored.Rounded.ReceiptLong, "存单库", "截图与文档本机识别 · 发票样式 + 日志格式", { nav.go(Route.Receipts) })
            androidx.compose.material3.HorizontalDivider(color = mq.line, modifier = Modifier.padding(start = RowActionTextInset))
            RowAction(Icons.Rounded.VideoLibrary, "视频调研", "逐次授权投屏抓帧 · 本机 OCR 生成要点存单", { nav.go(Route.VideoResearch) })
            androidx.compose.material3.HorizontalDivider(color = mq.line, modifier = Modifier.padding(start = RowActionTextInset))
            RowAction(Icons.AutoMirrored.Rounded.SendToMobile, "交接卡", "文本 / 图片 / 短信 / 拨号，由你确认后手动发出", { nav.go(Route.Handoff) })
        }
        Spacer(Modifier.height(SpaceMd))
        SectionLabel("生态与协作"); Spacer(Modifier.height(SpaceXs))
        MqCard(tone = mq.surface, padding = 6.dp) {
            RowAction(Icons.Rounded.Storefront, "生态商城", "技能、资产与 Pro 能力", { nav.go(Route.Market) })
            androidx.compose.material3.HorizontalDivider(color = androidx.compose.material3.MaterialTheme.colorScheme.outline, modifier = Modifier.padding(start = RowActionTextInset))
            RowAction(Icons.Rounded.Groups, "团队与企业", "${model.members.size} 位成员", { nav.go(Route.Team) })
        }
        Spacer(Modifier.height(SpaceMd))
        SectionLabel("本机"); Spacer(Modifier.height(SpaceXs))
        MqCard(tone = mq.surface, padding = 6.dp) {
            RowAction(Icons.Rounded.PhoneAndroid, "生活渠道", "日历、通讯录、短信、相册", { nav.go(Route.Life) })
            androidx.compose.material3.HorizontalDivider(color = mq.line, modifier = Modifier.padding(start = RowActionTextInset))
            // 授权摘要要走后台：它含联系人/短信/日历的真实计数，压在主线程上会掉帧。
            val perm = rememberPermSummary(model)
            RowAction(Icons.Rounded.VerifiedUser, "系统授权", perm?.label ?: "正在向系统核对…", { nav.go(Route.Permissions) })
            androidx.compose.material3.HorizontalDivider(color = mq.line, modifier = Modifier.padding(start = RowActionTextInset))
            RowAction(Icons.Rounded.Settings, "设置", "外观、称呼、通知、数据", { nav.go(Route.Settings) })
            androidx.compose.material3.HorizontalDivider(color = mq.line, modifier = Modifier.padding(start = RowActionTextInset))
            RowAction(Icons.Rounded.Info, "关于 Marguerite", "版本 ${BuildConfig.VERSION_NAME}", { nav.go(Route.About) })
        }
        Spacer(Modifier.height(SpaceXxl))
    }
}


fun openUrl(context: android.content.Context, url: String): Boolean = try { context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(url)).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)); true } catch (e: Exception) { false }

fun normalizePairingCode(raw: String): String = raw.filter { it.isDigit() }.take(6)

/**
 * 配对页真的能执行的错误动作入口：本页本身就是配对页与网关地址页，
 * 所以只补一条「立即重试」（它同时解除心跳的契约档位暂停）；其余入口如实说明、不画按钮。
 */
private val PAIRING_ERROR_ENTRIES: Set<ErrorActionEntry> = setOf(ErrorActionEntry.RETRY_LATER)

@Composable
fun PairingScreen(model: AppModel, nav: Navigator) {
    val mq = LocalMq.current
    val scope = rememberCoroutineScope()
    val clipboard = LocalClipboardManager.current
    val cloud by model.cloud.status.collectAsState()
    val d = model.desktop
    var code by remember { mutableStateOf("") }
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(horizontal = SpaceLg)) {
        TopBar("桌面配对", subtitle = "手机看进度，桌面端做研究", onBack = { nav.pop() })
        Spacer(Modifier.height(SpaceSm))
        PairingCloudSummary(cloud, onManage = { nav.go(Route.Account) })
        Spacer(Modifier.height(SpaceMd))
        if (d.paired) {
            MqCard(tone = mq.surfaceAlt) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    val pct = d.progress?.percent?.let { it / 100f }
                    if (pct != null) ProgressRing(pct, 72.dp) else Box(Modifier.size(72.dp).clip(CircleShape).background(mq.accent.copy(alpha = 0.15f)), contentAlignment = Alignment.Center) { Icon(Icons.Rounded.DesktopWindows, null, Modifier.size(30.dp), tint = mq.accent) }
                    Spacer(Modifier.width(SpaceLg))
                    Column { Text("桌面已配对", style = MaterialTheme.typography.titleMedium, color = mq.text); Spacer(Modifier.height(SpaceXs)); Text(d.progressText(), style = MaterialTheme.typography.bodySmall, color = mq.textSoft); Text("上次真实进度回读 " + if (d.lastSync > 0) fmtTime(d.lastSync) else "尚未成功", style = MaterialTheme.typography.labelSmall, color = mq.textFaint) }
                }
                Spacer(Modifier.height(SpaceMd))
                Row(horizontalArrangement = androidx.compose.foundation.layout.Arrangement.spacedBy(SpaceSmPlus)) {
                    // 用户手动刷新：解除心跳的契约档位暂停（NEVER / MANUAL 失败后心跳不再发请求）。
                    GhostButton("刷新", { BridgeCtl.resumeHeartbeat(); scope.launch { d.refresh() } }, Modifier.weight(1f), icon = Icons.Rounded.Refresh)
                    GhostButton("撤销配对", { scope.launch { d.revoke() } }, Modifier.weight(1f))
                }
            }
        } else {
            if (d.pairingInvalid) {
                // 失效 ≠ 未配对：令牌仍在本机（绝不被自动销毁），但网关已判它无效，必须重新签发配对码。
                MqCard(tone = mq.surfaceAlt) {
                    Text("配对已失效", style = MaterialTheme.typography.titleMedium, color = mq.text)
                    Spacer(Modifier.height(SpaceXsPlus))
                    Text(
                        "桌面网关拒绝了本机的设备令牌（无效、已被撤销或已换发）。旧令牌仍保留在本机，不会被自动销毁；" +
                            "请在桌面工作台重新签发配对码后重新配对。",
                        style = MaterialTheme.typography.bodySmall, color = mq.textSoft,
                    )
                    Spacer(Modifier.height(SpaceSmPlus))
                    // 用旧令牌重试 = 用户手动刷新：同样解除心跳的契约档位暂停。
                    GhostButton("用旧令牌重试", { BridgeCtl.resumeHeartbeat(); scope.launch { d.refresh() } }, Modifier.fillMaxWidth(), icon = Icons.Rounded.Refresh)
                }
                Spacer(Modifier.height(SpaceMd))
            }
            MqCard(tone = mq.surfaceAlt) {
                Text("输入桌面端签发的六位配对码", style = MaterialTheme.typography.titleMedium, color = mq.text)
                Spacer(Modifier.height(SpaceMd))
                MqField(code, { code = normalizePairingCode(it) }, label = "配对码", placeholder = "000000", singleLine = true, maxLines = 1)
                Spacer(Modifier.height(SpaceSm))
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
                Spacer(Modifier.height(SpaceMd))
                PrimaryButton("配对", { scope.launch { d.redeem(code) } }, enabled = code.length == 6 && !d.busy, icon = Icons.Rounded.Usb)
                Spacer(Modifier.height(SpaceMd))
                GhostButton("测试连接", { scope.launch { d.probe() } }, Modifier.fillMaxWidth(), icon = Icons.Rounded.PhoneAndroid)
            }
        }
        if (d.notice.isNotEmpty()) { Spacer(Modifier.height(SpaceMd)); Text(d.notice, style = MaterialTheme.typography.bodySmall, color = Strike) }
        // 下一步由契约 guidance 决定（ErrorGuidanceActions 是唯一映射）：手机端做不到的只如实说明，不画按钮。
        val plan = d.lastContractError?.let { ErrorGuidanceActions.planFor(it) }
        if (plan != null && plan.entry != ErrorActionEntry.NONE) {
            Spacer(Modifier.height(SpaceMd))
            MqCard(tone = mq.surfaceAlt) {
                Text("下一步", style = MaterialTheme.typography.titleSmall, color = mq.text)
                Spacer(Modifier.height(SpaceXs))
                ErrorActionRow(
                    plan = plan,
                    supported = PAIRING_ERROR_ENTRIES,
                    onEntry = { entry ->
                        when (entry) {
                            ErrorActionEntry.RETRY_LATER -> { BridgeCtl.resumeHeartbeat(); scope.launch { d.refresh() } }
                            else -> {}
                        }
                    },
                )
            }
        }
        Spacer(Modifier.height(SpaceXl))
        SectionLabel("怎么配对"); Spacer(Modifier.height(SpaceSm))
        MqCard(tone = mq.surface) {
            StepLine("1", "在桌面端打开「会话」页，点「手机配对」，签发一个六位码。")
            StepLine("2", "让手机能访问桌面网关，二选一：")
            Row(Modifier.fillMaxWidth().clip(RoundedCornerShape(CornerTile)).background(mq.surfaceAlt).clickableNoRipple { clipboard.setText(AnnotatedString("adb reverse tcp:18790 tcp:18790")); nav.snack = "命令已复制" }.padding(horizontal = SpaceMd, vertical = SpaceSmPlus), verticalAlignment = Alignment.CenterVertically) {
                Text("adb reverse tcp:18790 tcp:18790", style = MaterialTheme.typography.bodySmall, color = mq.accent, modifier = Modifier.weight(1f))
                Icon(Icons.Rounded.ContentCopy, "复制", Modifier.size(16.dp), tint = mq.textSoft)
            }
            StepLine("2b", "或走局域网：在下方把网关地址改成桌面端的 RFC1918 地址。桌面端必须已开启局域网监听（opt-in ∧ 已配对设备 ∧ RFC1918 三条同时成立），否则它会回落回环并在日志写明原因。")
            StepLine("3", "回到这里输入配对码。配对只传进度，桌面端随时可以撤销。")
        }
        Spacer(Modifier.height(SpaceLg))
        var originDraft by remember { mutableStateOf(d.origin) }
        MqCard(tone = mq.surface) {
            // 设备令牌加密存在本机（vault），配对后作为 Bearer 发往你填的桌面网关（/api/phone/progress、/revoke）——
            // 与隐私说明的「桌面配对与常驻链路」一条一致，不能写成「不上传」。
            KeyValueRow("凭据", "加密存在本机；配对后作为 Bearer 发往你填的桌面网关")
            Spacer(Modifier.height(SpaceSmPlus))
            MqField(originDraft, { originDraft = it }, label = "网关地址", placeholder = "http://127.0.0.1:18790", singleLine = true, maxLines = 1)
            Spacer(Modifier.height(SpaceSm))
            // 改网关地址 = FIX_GATEWAY_ADDRESS 的真实入口：保存即解除心跳的契约档位暂停。
            GhostButton("保存网关地址", { d.setOrigin(originDraft); BridgeCtl.resumeHeartbeat(); originDraft = d.origin }, Modifier.fillMaxWidth())
            Spacer(Modifier.height(SpaceXsPlus))
            Text("回环地址用于 USB 端口转发；局域网需填桌面端的 RFC1918 地址。公网地址不要填。", style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
        }
        Spacer(Modifier.height(SpaceXxl))
    }
}

@Composable
fun StepLine(n: String, text: String) {
    val mq = LocalMq.current
    Row(Modifier.padding(vertical = SpaceXsPlus)) {
        Box(Modifier.size(24.dp).clip(CircleShape).background(mq.accent.copy(alpha = 0.16f)), contentAlignment = Alignment.Center) { Text(n, style = MaterialTheme.typography.labelSmall, color = mq.accent) }
        Spacer(Modifier.width(SpaceMd))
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
        TopBar("账户与设备", subtitle = "应用内登录 · 旧激活记录迁移 · 桌面配对", onBack = { nav.pop() })
        AccountCenterContent(
            status = status,
            legacy = LegacyDeviceUi(
                hasLegacyAccess = legacy.hasLegacyAccess,
            ),
            desktopPaired = desktop.paired,
            desktopNeedsReauth = desktop.pairingInvalid || isDesktopReauthNotice(desktop.notice),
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
            usageSection = { UsagePanelSection(cloud = model.cloud, status = status, site = OfficialAccount.SITE) },
        )
    }
}

@Composable
fun SettingsScreen(model: AppModel, nav: Navigator) {
    val mq = LocalMq.current
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var user by remember { mutableStateOf(model.userName) }
    var assistant by remember { mutableStateOf(model.assistantName) }
    var showScope by remember { mutableStateOf(false) }
    var showFinalConfirm by remember { mutableStateOf(false) }
    var outcomes by remember { mutableStateOf<List<WipeOutcome>?>(null) }
    var showPrivacy by remember { mutableStateOf(false) }
    // 伙伴养成开关（S3）：只影响呈现与写盘，关掉后数据原样保留、其余功能不变。
    var growthEnabled by remember { mutableStateOf(MallowGrowth.enabled(model.prefs)) }
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(horizontal = SpaceLg)) {
        TopBar("设置", onBack = { nav.pop() })
        Spacer(Modifier.height(SpaceSmPlus))
        SectionLabel("称呼"); Spacer(Modifier.height(SpaceSm))
        MqCard {
            MqField(user, { user = it.take(24) }, label = "你的称呼"); Spacer(Modifier.height(SpaceSmPlus))
            MqField(assistant, { assistant = it.take(16) }, label = "助理的名字"); Spacer(Modifier.height(SpaceMd))
            PrimaryButton("保存", { model.rename(user, assistant); nav.snack = "已保存" }, enabled = user.isNotBlank() && assistant.isNotBlank())
        }
        Spacer(Modifier.height(SpaceLg))
        SectionLabel("外观"); Spacer(Modifier.height(SpaceSm))
        MqCard {
            Row(horizontalArrangement = androidx.compose.foundation.layout.Arrangement.spacedBy(SpaceSm)) {
                listOf("system" to "跟随系统", "dark" to "深色", "light" to "浅色").forEach { (k, label) ->
                    FilterChip(selected = model.theme == k, onClick = { model.applyTheme(k) }, label = { Text(label) }, colors = chipColors(mq))
                }
            }
            Spacer(Modifier.height(SpaceXs))
            Text(
                "决定 APP 用浅色还是深色外观；选「跟随系统」会随手机的深色模式自动切换。",
                style = MaterialTheme.typography.bodySmall, color = mq.textSoft,
            )
            Spacer(Modifier.height(SpaceSm))
            AppearanceSettingsRows()
        }
        Spacer(Modifier.height(SpaceLg))
        SectionLabel("通知"); Spacer(Modifier.height(SpaceSm))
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
        Spacer(Modifier.height(SpaceLg))
        SectionLabel("陪伴"); Spacer(Modifier.height(SpaceSm))
        MqCard {
            RowAction(
                Icons.Rounded.LocalFlorist,
                MallowGrowthCopy.settingsTitle(),
                MallowGrowthCopy.settingsSubtitle(growthEnabled),
                {
                    growthEnabled = !growthEnabled
                    MallowGrowth.setEnabled(model.prefs, growthEnabled)
                },
            ) {
                Switch(
                    checked = growthEnabled,
                    onCheckedChange = {
                        growthEnabled = it
                        MallowGrowth.setEnabled(model.prefs, it)
                    },
                    colors = SwitchDefaults.colors(checkedTrackColor = mq.accent, checkedThumbColor = mq.onAccent),
                )
            }
            Spacer(Modifier.height(SpaceXs))
            Text(MallowGrowthCopy.driversLine(), style = MaterialTheme.typography.bodySmall, color = mq.textSoft)
        }
        Spacer(Modifier.height(SpaceLg))
        SectionLabel("引导"); Spacer(Modifier.height(SpaceSm))
        MqCard(tone = mq.surface, padding = 6.dp) {
            // 跳过的用户也得有地方回来补：只把「已完成」改回未完成，已填的答案原样留着。
            RowAction(Icons.Rounded.Refresh, "重新查看引导", "跳过之后也能回来补", { model.reopenOnboarding() })
        }
        Spacer(Modifier.height(SpaceLg))
        SectionLabel("系统授权"); Spacer(Modifier.height(SpaceSm))
        MqCard {
            val perm = rememberPermSummary(model)
            // 项数来自真实快照（capabilitySnapshot 的行数），不写死 —— 与授权中心看到的行数同源。
            RowAction(Icons.Rounded.VerifiedUser, perm?.let { "${it.total} 项系统能力" } ?: "系统能力", perm?.label ?: "正在向系统核对…", { nav.go(Route.Permissions) })
            Spacer(Modifier.height(SpaceXsPlus))
            Text(
                "绿灯只在系统真说「允许」时才亮：闹钟看 canScheduleExactAlarms、使用时长看 AppOps 特殊访问、" +
                    "文件夹看系统持久授权列表、通知会回读活动通知数。被降级的一律标「受限」，不算已授权。",
                style = MaterialTheme.typography.bodySmall, color = mq.textSoft,
            )
        }
        Spacer(Modifier.height(SpaceLg))
        SectionLabel("桌面网关"); Spacer(Modifier.height(SpaceSm))
        MqCard { KeyValueRow("地址", model.desktop.origin); KeyValueRow("方式", "USB 端口转发（回环）或局域网（RFC1918，需桌面端 decide_bind 三重与放行）") }
        Spacer(Modifier.height(SpaceLg))
        SectionLabel("数据"); Spacer(Modifier.height(SpaceSm))
        MqCard(tone = mq.surface, padding = 6.dp) {
            RowAction(Icons.Rounded.Delete, "清除本机数据", "先列出将清除与不会清除的范围，再二次确认", { showScope = true }, destructive = true)
            androidx.compose.material3.HorizontalDivider(color = mq.line, modifier = Modifier.padding(start = RowActionTextInset))
            RowAction(Icons.Rounded.VerifiedUser, "隐私说明", "逐项对照清单声明与真实读写、上传代码", { showPrivacy = true })
        }
        Spacer(Modifier.height(SpaceXxl))
    }
    if (showScope) WipeScopeDialog(
        onContinue = { showScope = false; showFinalConfirm = true },
        onDismiss = { showScope = false },
    )
    if (showFinalConfirm) WipeConfirmDialog(
        onConfirm = {
            showFinalConfirm = false
            scope.launch {
                outcomes = withContext(kotlinx.coroutines.Dispatchers.IO) {
                    LocalDataWipe.wipe(context, model.prefs, model.vault)
                }
            }
        },
        onDismiss = { showFinalConfirm = false },
    )
    outcomes?.let { report ->
        WipeResultDialog(report, onRestart = { android.os.Process.killProcess(android.os.Process.myPid()) })
    }
    if (showPrivacy) PrivacyDialog { showPrivacy = false }
}

@Composable
fun AboutScreen(model: AppModel, nav: Navigator) {
    val mq = LocalMq.current
    val context = LocalContext.current
    var showPrivacy by remember { mutableStateOf(false) }
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(horizontal = SpaceLg)) {
        TopBar("关于", onBack = { nav.pop() })
        Spacer(Modifier.height(SpaceXl))
        Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.Center) {
            AppAvatarRing(116.dp) { Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) { DaisyMark(96.dp) } }
        }
        Spacer(Modifier.height(SpaceLg))
        Text("Marguerite", style = MaterialTheme.typography.headlineMedium, color = mq.text, modifier = Modifier.fillMaxWidth(), textAlign = TextAlign.Center)
        Text("手机端 ${BuildConfig.VERSION_NAME}", style = MaterialTheme.typography.bodySmall, color = mq.textSoft, modifier = Modifier.fillMaxWidth(), textAlign = TextAlign.Center)
        Spacer(Modifier.height(SpaceXl))
        MqCard {
            KeyValueRow("官网", ""); Text(OfficialAccount.SITE, style = MaterialTheme.typography.bodySmall, color = mq.accent, modifier = Modifier.clickableNoRipple { val url = OfficialAccount.SITE; if (!openUrl(context, url)) nav.snack = "无法打开浏览器；请手动访问 $url" })
            KeyValueRow("官网接口（应用内登录）", OfficialAccount.SITE)
            KeyValueRow("包名", BuildConfig.APPLICATION_ID)
            KeyValueRow("桌面网关", model.desktop.origin)
        }
        Spacer(Modifier.height(SpaceMd))
        MqCard { Text("本应用是 Marguerite 的手机端：记录、提醒、证据与桌面进度。深度研究、写作与执行在桌面端完成。", style = MaterialTheme.typography.bodySmall, color = mq.textSoft) }
        Spacer(Modifier.height(SpaceMd))
        MqCard(tone = mq.surface, padding = 6.dp) {
            RowAction(Icons.Rounded.VerifiedUser, "隐私说明", "逐项对照清单声明与真实读写、上传代码", { showPrivacy = true })
        }
        Spacer(Modifier.height(SpaceXxl))
    }
    if (showPrivacy) PrivacyDialog { showPrivacy = false }
}
