package app.marguerite.phone.ui

import android.Manifest
import android.content.pm.PackageManager
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Add
import androidx.compose.material.icons.rounded.Bolt
import androidx.compose.material.icons.rounded.CalendarMonth
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.Contacts
import androidx.compose.material.icons.rounded.Delete
import androidx.compose.material.icons.rounded.ChevronRight
import androidx.compose.material.icons.rounded.Dns
import androidx.compose.material.icons.rounded.Download
import androidx.compose.material.icons.rounded.Description
import androidx.compose.material.icons.rounded.OpenInNew
import androidx.compose.material.icons.rounded.Extension
import androidx.compose.material.icons.rounded.Groups
import androidx.compose.material.icons.rounded.Lightbulb
import androidx.compose.material.icons.rounded.Notifications
import androidx.compose.material.icons.rounded.PhotoLibrary
import androidx.compose.material.icons.rounded.PushPin
import androidx.compose.material.icons.rounded.Search
import androidx.compose.material.icons.rounded.Share
import androidx.compose.material.icons.rounded.Sms
import androidx.compose.material.icons.rounded.Storefront
import androidx.compose.material.icons.rounded.UploadFile
import androidx.compose.material.icons.rounded.WorkspacePremium
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import app.marguerite.phone.AppModel
import app.marguerite.phone.Artifact
import app.marguerite.phone.Artifacts
import app.marguerite.phone.BuiltInSkills
import app.marguerite.phone.LOCAL_ONLY_BADGE
import app.marguerite.phone.Life
import app.marguerite.phone.McpPresets
import app.marguerite.phone.McpServer
import app.marguerite.phone.Member
import app.marguerite.phone.MemoryTags
import app.marguerite.phone.RpcPhase
import app.marguerite.phone.RpcResult
import app.marguerite.phone.fmtTime
import app.marguerite.phone.mcpSubtitle
import app.marguerite.phone.now
import app.marguerite.phone.skillsSubtitle
import kotlinx.coroutines.launch

// ---------- Memory（全量列表；文件夹总览在 MemoryHomeScreen） ----------
@Composable
fun MemoryAllScreen(model: AppModel, nav: Navigator, initialTag: String = "全部") {
    val mq = LocalMq.current
    var query by remember { mutableStateOf("") }
    var tag by remember { mutableStateOf(initialTag) }
    var adding by remember { mutableStateOf(false) }
    val list = model.memories.filter { (tag == "全部" || it.tag == tag) && (query.isBlank() || it.text.contains(query, true)) }.sortedWith(compareByDescending<app.marguerite.phone.MemoryItem> { it.pinned }.thenByDescending { it.created })
    Column(Modifier.fillMaxSize()) {
        TopBar("记忆", subtitle = "${model.memories.size} 条 · 只在本机", onBack = { nav.pop() }, trailing = { IconButton(onClick = { adding = true }) { Icon(Icons.Rounded.Add, "添加", tint = mq.accent) } })
        Row(Modifier.padding(horizontal = SpaceLg), verticalAlignment = Alignment.CenterVertically) {
            Box(Modifier.weight(1f).clip(RoundedCornerShape(CornerControl)).background(mq.surfaceAlt).padding(horizontal = SpaceMd, vertical = SpaceSmPlus)) {
                androidx.compose.foundation.text.BasicTextField(value = query, onValueChange = { query = it }, singleLine = true, textStyle = MaterialTheme.typography.bodyMedium.copy(color = mq.text), modifier = Modifier.fillMaxWidth(), cursorBrush = androidx.compose.ui.graphics.SolidColor(mq.accent), decorationBox = { inner -> Box { if (query.isEmpty()) Text("搜索记忆", style = MaterialTheme.typography.bodyMedium, color = mq.textFaint); inner() } })
            }
            Spacer(Modifier.width(SpaceSm)); Icon(Icons.Rounded.Search, null, Modifier.size(20.dp), tint = mq.textFaint)
        }
        Row(modifier = Modifier.padding(horizontal = SpaceLg, vertical = SpaceSm).horizontalScrollRow(), horizontalArrangement = Arrangement.spacedBy(SpaceSm)) {
            (listOf("全部") + MemoryTags).forEach { t -> FilterChip(selected = tag == t, onClick = { tag = t }, label = { Text(t, style = MaterialTheme.typography.labelMedium) }, colors = chipColors(mq)) }
        }
        if (list.isEmpty()) EmptyState(Icons.Rounded.Lightbulb, "没有记忆", "在会话里说「记一下…」，或者点右上角添加。", Modifier.padding(top = SpaceXxl))
        else LazyColumn(Modifier.fillMaxSize(), contentPadding = androidx.compose.foundation.layout.PaddingValues(start = SpaceLg, end = SpaceLg, top = SpaceXs, bottom = SpaceXl)) {
            items(list, key = { it.id }) { m ->
                MqCard(padding = 14.dp) {
                    Row(verticalAlignment = Alignment.Top) {
                        Column(Modifier.weight(1f)) {
                            Row { Tag(m.tag, color = mq.accent); Spacer(Modifier.width(SpaceSm)); Text(fmtTime(m.created, "MM月dd日 HH:mm"), style = MaterialTheme.typography.labelSmall, color = mq.textFaint) }
                            Spacer(Modifier.height(SpaceXsPlus)); Text(m.text, style = MaterialTheme.typography.bodyMedium, color = mq.text)
                        }
                        IconButton(onClick = { model.updateMemory(m.copy(pinned = !m.pinned)) }) { Icon(Icons.Rounded.PushPin, "置顶", Modifier.size(18.dp), tint = if (m.pinned) Strike else mq.textFaint) }
                        IconButton(onClick = { model.removeMemory(m.id) }) { Icon(Icons.Rounded.Close, "删除", Modifier.size(18.dp), tint = mq.textFaint) }
                    }
                }
                Spacer(Modifier.height(SpaceSm))
            }
        }
    }
    if (adding) MemoryEditorSheet(model, null) { adding = false }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun MemoryEditorSheet(model: AppModel, existing: app.marguerite.phone.MemoryItem?, onDismiss: () -> Unit) {
    val mq = LocalMq.current
    var text by remember { mutableStateOf(existing?.text ?: "") }
    var tag by remember { mutableStateOf(existing?.tag ?: "事实") }
    ModalBottomSheet(onDismissRequest = onDismiss, sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true), containerColor = mq.surface) {
        Column(Modifier.fillMaxWidth().padding(horizontal = SpaceXl).padding(bottom = SpaceXxl)) {
            Text("记一条", style = MaterialTheme.typography.headlineSmall, color = mq.text); Spacer(Modifier.height(SpaceLg))
            MqField(text, { text = it }, label = "内容", placeholder = "一个事实、一个偏好、一个承诺…", singleLine = false, minLines = 3, maxLines = 6)
            Spacer(Modifier.height(SpaceMd))
            Row(horizontalArrangement = Arrangement.spacedBy(SpaceSm), modifier = Modifier.horizontalScrollRow()) { MemoryTags.forEach { t -> FilterChip(selected = tag == t, onClick = { tag = t }, label = { Text(t, style = MaterialTheme.typography.labelMedium) }, colors = chipColors(mq)) } }
            Spacer(Modifier.height(SpaceLg))
            PrimaryButton("记住", { if (existing == null) model.addMemory(text, tag) else model.updateMemory(existing.copy(text = text.trim(), tag = tag)); onDismiss() }, enabled = text.isNotBlank())
        }
    }
}

// ---------- Skills & MCP ----------
//
// 这一屏的数据分两层，界面上必须分开写清楚来源：
//  · 网关层：Rpc.kt 的 skills.list / skills.setEnabled 与 mcp.servers.*——只有真拿到
//    res 帧才画绿勾、报计数（见 GatewayRpc 的 phase/supports 语义）。
//  · 本机层：BuiltInSkills 的开关（model.enabledSkills）与 model.mcpServers。网关没有
//    对应的同步方法（或通道没起来）时，这些改动只存在手机里，界面一律挂 LOCAL_ONLY_BADGE，
//    绝不写成「已同步到桌面端」。
/**
 * 网关技能区标题：只有通道就绪才写「实时」——通道没连上时列表是上次回包，写「实时」就是沿用旧状态。
 */
internal fun gatewaySkillsSectionLabel(phase: RpcPhase): String =
    if (phase == RpcPhase.READY) "网关技能 · skills.list 实时" else "网关技能 · 上次回读（通道未连接，非实时）"

@Composable
fun SkillsScreen(model: AppModel, nav: Navigator) {
    val mq = LocalMq.current
    val scope = rememberCoroutineScope()
    val rpc = model.rpc
    var presetsOpen by remember { mutableStateOf(false) }
    var presetDraft by remember { mutableStateOf<String?>(null) }
    var opError by remember { mutableStateOf("") }
    fun refreshAll() {
        opError = ""
        scope.launch {
            val s = rpc.refreshSkills()
            rpc.refreshMcp()
            if (s !is RpcResult.Ok) opError = resultErrorText(s)
        }
    }
    LaunchedEffect(Unit) { rpc.refreshSkills().also { if (it !is RpcResult.Ok) opError = resultErrorText(it) }; rpc.refreshMcp() }
    Column(Modifier.fillMaxSize()) {
        TopBar("Skills 与 MCP", subtitle = skillsSubtitle(rpc.phase, rpc.skills), onBack = { nav.pop() },
            trailing = { IconButton(onClick = { nav.go(Route.Mcp) }) { Icon(Icons.Rounded.Dns, "MCP 服务器", tint = if (rpc.phase == RpcPhase.READY) mq.accent else mq.textFaint) } })
        LazyColumn(Modifier.fillMaxSize(), contentPadding = androidx.compose.foundation.layout.PaddingValues(start = SpaceLg, end = SpaceLg, top = SpaceXs, bottom = SpaceXl)) {
            item { RpcBanner(model, onRetry = { refreshAll() }); Spacer(Modifier.height(SpaceMd)) }
            if (rpc.busy) { item { BusyRow("正在读取 skills.list 与 mcp.servers.list…"); Spacer(Modifier.height(SpaceMd)) } }
            if (opError.isNotEmpty()) { item { ErrorCard(opError) { opError = "" }; Spacer(Modifier.height(SpaceXs)) } }
            if (rpc.phase != RpcPhase.READY && !rpc.busy) {
                item { RpcBlockedState(model, nav, onRetry = { refreshAll() }); Spacer(Modifier.height(SpaceMd)) }
            }
            if (rpc.skills.isNotEmpty()) {
                item {
                    SectionLabel(gatewaySkillsSectionLabel(rpc.phase))
                    Spacer(Modifier.height(SpaceXs))
                    Text("下面每一行都由桌面网关返回；开关是否可用取决于 skills.setEnabled 是否出现在握手的 features.methods 里。", style = MaterialTheme.typography.bodySmall, color = mq.textSoft)
                    Spacer(Modifier.height(SpaceSm))
                }
                item { SkillsGatewayList(model, onError = { opError = it }) }
            } else if (rpc.phase == RpcPhase.READY && !rpc.busy) {
                item { EmptyState(Icons.Rounded.Bolt, "网关没有扫描到技能", "skills.list 返回空列表：把技能放进桌面端 skills 目录后回到这里点重试。"); Spacer(Modifier.height(SpaceMd)) }
            }
            item {
                SectionLabel("MCP 服务器") { Text("全部列表", style = MaterialTheme.typography.labelSmall, color = mq.accent, modifier = Modifier.clickableNoRipple { nav.go(Route.Mcp) }) }
                Spacer(Modifier.height(SpaceSm))
                MqCard(padding = 12.dp, onClick = { nav.go(Route.Mcp) }) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Icon(Icons.Rounded.Dns, null, Modifier.size(20.dp), tint = if (rpc.phase == RpcPhase.READY) Green else mq.textFaint)
                        Spacer(Modifier.width(SpaceMd))
                        Column(Modifier.weight(1f)) {
                            Text("网关 MCP 状态", style = MaterialTheme.typography.titleSmall, color = mq.text)
                            Text(mcpSubtitle(rpc.phase, rpc.servers), style = MaterialTheme.typography.bodySmall, color = mq.textSoft)
                        }
                        Icon(Icons.Rounded.ChevronRight, null, Modifier.size(18.dp), tint = mq.textFaint)
                    }
                }
                Spacer(Modifier.height(SpaceSm))
                MqCard(padding = 12.dp, onClick = { presetsOpen = true }) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Box(Modifier.size(38.dp).clip(RoundedCornerShape(CornerTile)).background(mq.accent.copy(alpha = 0.15f)), contentAlignment = Alignment.Center) { Icon(Icons.Rounded.Dns, null, Modifier.size(18.dp), tint = mq.accent) }
                        Spacer(Modifier.width(SpaceMd))
                        Column(Modifier.weight(1f)) {
                            // 计数直接取目录长度，不再手写数字（写死就会和 McpPresets 漂移）。
                            Text("MCP 预置目录（${McpPresets.ALL.size} 项）", style = MaterialTheme.typography.titleSmall, color = mq.text)
                            Text("本机维护的服务清单，选中后预填名称及已核实 endpoint；文档链接仅作查阅，写入网关要在上面的 MCP 页完成。", style = MaterialTheme.typography.bodySmall, color = mq.textSoft)
                        }
                        Icon(Icons.Rounded.ChevronRight, null, Modifier.size(18.dp), tint = mq.textFaint)
                    }
                }
                Spacer(Modifier.height(SpaceMd))
                SectionLabel("本机技能清单")
                Spacer(Modifier.height(SpaceXs))
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Text("${model.enabledSkills.size}/${BuiltInSkills.size} 本机启用", style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
                    Spacer(Modifier.width(SpaceSm))
                    Tag(LOCAL_ONLY_BADGE, color = Amber)
                }
                Spacer(Modifier.height(SpaceSm))
            }
            BuiltInSkills.groupBy { it.group }.forEach { (group, skills) ->
                item(key = "g-$group") { Text(group, style = MaterialTheme.typography.labelSmall, color = mq.textFaint, modifier = Modifier.padding(top = SpaceSmPlus, bottom = SpaceXs)) }
                items(skills, key = { it.key }) { s ->
                    MqCard(padding = 12.dp) {
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            Box(Modifier.size(38.dp).clip(RoundedCornerShape(CornerTile)).background(mq.accent.copy(alpha = 0.15f)), contentAlignment = Alignment.Center) { Icon(Icons.Rounded.Extension, null, Modifier.size(18.dp), tint = mq.accent) }
                            Spacer(Modifier.width(SpaceMd))
                            Column(Modifier.weight(1f)) { Text(s.name, style = MaterialTheme.typography.titleSmall, color = mq.text); Text(s.desc, style = MaterialTheme.typography.bodySmall, color = mq.textSoft) }
                            Switch(checked = s.key in model.enabledSkills, onCheckedChange = { on -> model.setSkills(if (on) model.enabledSkills + s.key else model.enabledSkills - s.key) }, colors = SwitchDefaults.colors(checkedTrackColor = mq.accent, checkedThumbColor = mq.onAccent))
                        }
                    }
                    Spacer(Modifier.height(SpaceSm))
                }
            }
            if (model.mcpServers.isNotEmpty()) {
                item {
                    SectionLabel("本机 MCP 草稿") { Tag(LOCAL_ONLY_BADGE, color = Amber) }
                    Spacer(Modifier.height(SpaceSm))
                }
                items(model.mcpServers, key = { it.name }) { s ->
                    MqCard(padding = 12.dp) {
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            Icon(Icons.Rounded.Dns, null, Modifier.size(20.dp), tint = mq.textFaint); Spacer(Modifier.width(SpaceMd))
                            Column(Modifier.weight(1f)) { Text(s.name, style = MaterialTheme.typography.titleSmall, color = mq.text); Text("${s.transport} · " + s.url.ifBlank { "未填地址" }, style = MaterialTheme.typography.bodySmall, color = mq.textSoft, maxLines = 1) }
                            Switch(checked = s.enabled, onCheckedChange = { on -> model.setMcp(model.mcpServers.map { if (it.name == s.name) it.copy(enabled = on) else it }) }, colors = SwitchDefaults.colors(checkedTrackColor = mq.accent, checkedThumbColor = mq.onAccent))
                            IconButton(onClick = { model.setMcp(model.mcpServers.filter { it.name != s.name }) }) { Icon(Icons.Rounded.Close, "删除", Modifier.size(18.dp), tint = mq.textFaint) }
                        }
                    }
                    Spacer(Modifier.height(SpaceSm))
                }
            }
        }
    }
    if (presetDraft != null) McpEditorSheet(model, onDismiss = { presetDraft = null }, presetName = presetDraft)
    if (presetsOpen) McpPresetsSheet(onDismiss = { presetsOpen = false }, onPick = { presetsOpen = false; presetDraft = it })
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun McpPresetsSheet(onDismiss: () -> Unit, onPick: (String) -> Unit) {
    val mq = LocalMq.current
    val verified = McpPresets.ALL.count { it.status == "verified" }
    val guide = McpPresets.ALL.count { it.status != "verified" }
    ModalBottomSheet(onDismissRequest = onDismiss, sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true), containerColor = mq.surface) {
        Column(Modifier.fillMaxWidth().padding(horizontal = SpaceLg).padding(bottom = SpaceXxl)) {
            Text("MCP 预置目录", style = MaterialTheme.typography.headlineSmall, color = mq.text)
            Spacer(Modifier.height(SpaceXsPlus))
            // 计数来自 McpPresets.ALL 实跑，不再写死文案。
            Text("本机目录共 ${McpPresets.ALL.size} 项（$verified 项已核实 / $guide 项仅指南），源自桌面端 44 项总目录；pending 条目不上手机。选定后预填名称与已核实地址；没有 endpoint 的条目仍需按文档获取。预填不等于已授权或已连通，授权与执行都在桌面端完成。", style = MaterialTheme.typography.bodySmall, color = mq.textSoft)
            Spacer(Modifier.height(SpaceXs))
            Text("这里显示的是本机清单，与网关目录（mcp.servers.list 的 catalog 段）是两回事。", style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
            Spacer(Modifier.height(SpaceMd))
        }
        LazyColumn(contentPadding = androidx.compose.foundation.layout.PaddingValues(start = SpaceLg, end = SpaceLg, bottom = SpaceXxl)) {
            items(McpPresets.ALL, key = { it.name }) { p ->
                MqCard(padding = 12.dp, onClick = { onPick(p.name) }) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Column(Modifier.weight(1f)) {
                            Text(p.name, style = MaterialTheme.typography.titleSmall, color = mq.text)
                            Text(p.description, style = MaterialTheme.typography.bodySmall, color = mq.textSoft, maxLines = 2)
                            Spacer(Modifier.height(SpaceXs))
                            Row { Tag(p.category); Spacer(Modifier.width(SpaceXsPlus)); Tag(if (p.status == "verified") "已核实" else "指南") }
                        }
                        Icon(Icons.Rounded.ChevronRight, null, Modifier.size(18.dp), tint = mq.textFaint)
                    }
                }
                Spacer(Modifier.height(SpaceSm))
            }
        }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun McpEditorSheet(model: AppModel, onDismiss: () -> Unit, presetName: String? = null) {
    val mq = LocalMq.current
    val scope = rememberCoroutineScope()
    val rpc = model.rpc
    var name by remember { mutableStateOf(presetName ?: "") }
    var url by remember { mutableStateOf(McpPresets.editorUrl(presetName ?: "")) }
    var transport by remember { mutableStateOf("HTTP") }
    var saving by remember { mutableStateOf(false) }
    var err by remember { mutableStateOf("") }
    val canAdd = rpc.supports("mcp.servers.add")
    // 这个入口只收 name+url，stdio 需要的 command/args 在 MCP 页填；拿不到就别写网关，免得落一条残缺配置。
    val writeGateway = canAdd && transport != "STDIO" && url.isNotBlank()
    ModalBottomSheet(onDismissRequest = onDismiss, sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true), containerColor = mq.surface) {
        Column(Modifier.fillMaxWidth().padding(horizontal = SpaceXl).padding(bottom = SpaceXxl)) {
            Text("添加 MCP 服务器", style = MaterialTheme.typography.headlineSmall, color = mq.text); Spacer(Modifier.height(SpaceXsPlus))
            Text(
                when {
                    writeGateway -> "保存会调用网关 mcp.servers.add，列表由网关回读。"
                    canAdd && transport == "STDIO" -> "STDIO 需要命令与参数，请到「MCP 服务器」页添加；这里保存只留本机（$LOCAL_ONLY_BADGE）。"
                    else -> "通道当前写不到网关：保存只留在本机（$LOCAL_ONLY_BADGE）。"
                },
                style = MaterialTheme.typography.bodySmall, color = if (writeGateway) mq.textSoft else Amber,
            )
            Spacer(Modifier.height(SpaceMd))
            MqField(name, { name = it }, label = "名称", placeholder = "例如：filesystem"); Spacer(Modifier.height(SpaceSmPlus))
            MqField(url, { url = it }, label = "地址", placeholder = "https://… 或 http://127.0.0.1:…"); Spacer(Modifier.height(SpaceMd))
            Row(horizontalArrangement = Arrangement.spacedBy(SpaceSm)) { listOf("HTTP", "SSE", "STDIO").forEach { t -> FilterChip(selected = transport == t, onClick = { transport = t }, label = { Text(t) }, colors = chipColors(mq)) } }
            Spacer(Modifier.height(SpaceLg))
            if (err.isNotEmpty()) { ErrorCard(err) { err = "" } }
            if (saving) {
                BusyRow(if (writeGateway) "正在写入网关 mcp.servers.add…" else "正在存到本机…")
            } else PrimaryButton(
                if (writeGateway) "保存到网关" else "只保存到本机",
                {
                    saving = true
                    scope.launch {
                        if (writeGateway) {
                            val r = rpc.addServer(name.trim(), url.trim(), "", emptyList(), emptyMap())
                            saving = false
                            if (r is RpcResult.Ok) onDismiss() else err = resultErrorText(r)
                        } else {
                            model.setMcp(model.mcpServers.filterNot { it.name == name.trim() } + McpServer(name.trim(), url.trim(), transport, true))
                            saving = false
                            err = LOCAL_ONLY_BADGE
                            onDismiss()
                        }
                    }
                },
                enabled = name.isNotBlank(),
            )
        }
    }
}

// ---------- Market / ecosystem ----------
@Composable
fun MarketScreen(model: AppModel, nav: Navigator) {
    val mq = LocalMq.current
    val context = LocalContext.current
    val site = app.marguerite.phone.OfficialAccount.SITE
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(horizontal = SpaceLg)) {
        TopBar("生态商城", subtitle = "技能、资产与 Pro 能力", onBack = { nav.pop() })
        Spacer(Modifier.height(SpaceSmPlus))
        MqCard(tone = mq.surfaceAlt) {
            Row(verticalAlignment = Alignment.CenterVertically) { Icon(Icons.Rounded.Storefront, null, Modifier.size(22.dp), tint = mq.accent); Spacer(Modifier.width(SpaceMd)); Column { Text("市场入口", style = MaterialTheme.typography.titleSmall, color = mq.text); Text("资产目录由官网后台提供，手机端只做入口；点下面的按钮会用浏览器打开官网商城页。", style = MaterialTheme.typography.bodySmall, color = mq.textSoft) } }
            Spacer(Modifier.height(SpaceMd))
            GhostButton("在浏览器打开商城页面", { val url = "$site/market.html"; if (!openUrl(context, url)) nav.snack = "无法打开浏览器；请手动访问 $url" }, Modifier.fillMaxWidth(), icon = Icons.Rounded.OpenInNew)
        }
        Spacer(Modifier.height(SpaceMd))
        SectionLabel("官网"); Spacer(Modifier.height(SpaceSm))
        MqCard(tone = mq.surface, padding = 6.dp) {
            RowAction(Icons.Rounded.WorkspacePremium, "Pro 与权益", "在官网开通与查看价格；已开通的权益以账户页为准", { val url = "$site/pro.html"; if (!openUrl(context, url)) nav.snack = "无法打开浏览器；请手动访问 $url" else nav.snack = "已在浏览器打开" })
            androidx.compose.material3.HorizontalDivider(color = mq.line, modifier = Modifier.padding(start = RowActionTextInset))
            RowAction(Icons.Rounded.Extension, "生态", "开源仓库与集成", { val url = "$site/ecosystem.html"; if (!openUrl(context, url)) nav.snack = "无法打开浏览器；请手动访问 $url" else nav.snack = "已在浏览器打开" })
            androidx.compose.material3.HorizontalDivider(color = mq.line, modifier = Modifier.padding(start = RowActionTextInset))
            RowAction(Icons.Rounded.Download, "下载桌面端", "Windows 安装包", { val url = "$site/download.html"; if (!openUrl(context, url)) nav.snack = "无法打开浏览器；请手动访问 $url" else nav.snack = "已在浏览器打开" })
        }
        Spacer(Modifier.height(SpaceSm))
        Text(
            "这三项都会用浏览器打开官网页面；应用内不办理开通，也不展示价格。",
            style = MaterialTheme.typography.labelSmall, color = mq.textFaint,
        )
        Spacer(Modifier.height(SpaceXxl))
    }
}

// ---------- Files ----------
@Composable
fun FilesScreen(model: AppModel, nav: Navigator) {
    val mq = LocalMq.current
    val context = LocalContext.current
    var files by remember { mutableStateOf(Artifacts.list(context)) }
    val picker = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri -> if (uri != null) { val name = Artifacts.import(context, uri); files = Artifacts.list(context); nav.snack = if (name != null) "已导入 $name" else "导入失败" } }
    Column(Modifier.fillMaxSize()) {
        TopBar("成果文件", subtitle = "${files.size} 个文件 · 本机私有目录", onBack = { nav.pop() }, trailing = { IconButton(onClick = { picker.launch(arrayOf("*/*")) }) { Icon(Icons.Rounded.UploadFile, "导入", tint = mq.accent) } })
        // 应用私有目录之外，只有你亲手授权的 SAF 目录才读得到：计数来自真实递归遍历，没授权就写「未授权」。
        Column(Modifier.fillMaxWidth().padding(horizontal = SpaceLg)) { SafRootsCard(model, nav) }
        Spacer(Modifier.height(SpaceMd))
        if (files.isEmpty()) EmptyState(Icons.Rounded.UploadFile, "还没有文件", "导入文档、截图或桌面端导出的成果，随时分享出去。", Modifier.padding(top = SpaceXxl), action = { GhostButton("导入文件", { picker.launch(arrayOf("*/*")) }, icon = Icons.Rounded.UploadFile) })
        else LazyColumn(Modifier.fillMaxSize(), contentPadding = androidx.compose.foundation.layout.PaddingValues(start = SpaceLg, end = SpaceLg, top = SpaceXs, bottom = SpaceXl)) {
            items(files, key = { it.path }) { f ->
                MqCard(padding = 12.dp) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Icon(Icons.Rounded.Description, null, Modifier.size(20.dp), tint = mq.accent); Spacer(Modifier.width(SpaceMd))
                        Column(Modifier.weight(1f)) { Text(f.name, style = MaterialTheme.typography.bodyMedium, color = mq.text, maxLines = 2); Text("${humanSize(f.size)} · ${fmtTime(f.time, "MM月dd日 HH:mm")}", style = MaterialTheme.typography.labelSmall, color = mq.textFaint) }
                        IconButton(onClick = {
                            val why = try { context.startActivity(Artifacts.shareIntent(context, f.path)); null }
                                catch (e: IllegalArgumentException) { e.message ?: "分享通道不可用" }
                                catch (e: Exception) { "没有可用应用打开" }
                            if (why != null) nav.snack = why
                        }) { Icon(Icons.Rounded.Share, "分享", Modifier.size(18.dp), tint = mq.textSoft) }
                        IconButton(onClick = { java.io.File(f.path).delete(); files = Artifacts.list(context) }) { Icon(Icons.Rounded.Delete, "删除", Modifier.size(18.dp), tint = mq.textFaint) }
                    }
                }
                Spacer(Modifier.height(SpaceSm))
            }
        }
    }
}

fun humanSize(n: Long): String = when { n < 1024 -> "$n B"; n < 1024 * 1024 -> "%.1f KB".format(n / 1024.0); n < 1024L * 1024 * 1024 -> "%.1f MB".format(n / 1024.0 / 1024) ; else -> "%.2f GB".format(n / 1024.0 / 1024 / 1024) }

// ---------- Team ----------
@Composable
fun TeamScreen(model: AppModel, nav: Navigator) {
    val mq = LocalMq.current
    var adding by remember { mutableStateOf(false) }
    Column(Modifier.fillMaxSize()) {
        TopBar("团队与企业", subtitle = "本地成员名单；企业权限由官网后台管理", onBack = { nav.pop() }, trailing = { IconButton(onClick = { adding = true }) { Icon(Icons.Rounded.Add, "添加成员", tint = mq.accent) } })
        if (model.members.isEmpty()) EmptyState(Icons.Rounded.Groups, "还没有成员", "把常协作的人加进来，桌面端分工时会用到。", Modifier.padding(top = SpaceXxl), action = { GhostButton("添加成员", { adding = true }, icon = Icons.Rounded.Add) })
        else LazyColumn(Modifier.fillMaxSize(), contentPadding = androidx.compose.foundation.layout.PaddingValues(start = SpaceLg, end = SpaceLg, top = SpaceXs, bottom = SpaceXl)) {
            items(model.members, key = { it.email + it.name }) { m ->
                MqCard(padding = 12.dp) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Box(Modifier.size(36.dp).clip(RoundedCornerShape(50)).background(mq.accent.copy(alpha = 0.16f)), contentAlignment = Alignment.Center) { Text(m.name.take(1), style = MaterialTheme.typography.titleSmall, color = mq.accent) }
                        Spacer(Modifier.width(SpaceMd))
                        Column(Modifier.weight(1f)) { Text(m.name, style = MaterialTheme.typography.titleSmall, color = mq.text); Text("${m.role} · ${m.email}", style = MaterialTheme.typography.bodySmall, color = mq.textSoft) }
                        IconButton(onClick = { model.saveMembers(model.members.filter { it != m }) }) { Icon(Icons.Rounded.Close, "移除", Modifier.size(18.dp), tint = mq.textFaint) }
                    }
                }
                Spacer(Modifier.height(SpaceSm))
            }
        }
    }
    if (adding) MemberEditorSheet(model) { adding = false }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun MemberEditorSheet(model: AppModel, onDismiss: () -> Unit) {
    val mq = LocalMq.current
    var name by remember { mutableStateOf("") }; var role by remember { mutableStateOf("成员") }; var email by remember { mutableStateOf("") }
    ModalBottomSheet(onDismissRequest = onDismiss, sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true), containerColor = mq.surface) {
        Column(Modifier.fillMaxWidth().padding(horizontal = SpaceXl).padding(bottom = SpaceXxl)) {
            Text("添加成员", style = MaterialTheme.typography.headlineSmall, color = mq.text); Spacer(Modifier.height(SpaceLg))
            MqField(name, { name = it }, label = "姓名"); Spacer(Modifier.height(SpaceSmPlus))
            Row(horizontalArrangement = Arrangement.spacedBy(SpaceSm), modifier = Modifier.horizontalScrollRow()) { listOf("成员", "负责人", "审阅者", "管理员").forEach { r -> FilterChip(selected = role == r, onClick = { role = r }, label = { Text(r) }, colors = chipColors(mq)) } }
            Spacer(Modifier.height(SpaceSmPlus))
            MqField(email, { email = it }, label = "邮箱"); Spacer(Modifier.height(SpaceLg))
            PrimaryButton("保存", { model.saveMembers(model.members + Member(name.trim(), role, email.trim())); onDismiss() }, enabled = name.isNotBlank())
        }
    }
}

/** 生活渠道的真实总数（null = 未授权，绝不能显示成 0）。 */
data class LifeTotals(val contacts: Int?, val events: Int?, val sms: Int?, val photos: Int?) {
    fun text(total: Int?, prefix: String, suffix: String): String =
        if (total == null) "未授权" else "$prefix$total$suffix"
}

// ---------- Life channels ----------
@Composable
fun LifeScreen(model: AppModel, nav: Navigator) {
    val mq = LocalMq.current
    val context = LocalContext.current
    var refresh by remember { mutableStateOf(0) }
    var search by remember { mutableStateOf("") }
    val launcher = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { refresh++ }
    val ok = { p: String -> Life.granted(context, p) }
    val contacts = if (ok(Manifest.permission.READ_CONTACTS)) Life.contacts(context, search) else emptyList()
    val events = if (ok(Manifest.permission.READ_CALENDAR)) Life.events(context, Life.dayStart(), Life.dayStart() + 86_400_000L) else emptyList()
    val sms = if (ok(Manifest.permission.READ_SMS)) Life.sms(context) else emptyList()
    val photos = if (ok(Life.imagePermission)) Life.photos(context) else emptyList()
    // 列表都有上限（200/50/60/120），直接把 size 当总数就是谎报。这里另取真实总数，并在截断时说明只列出了前 N 条。
    val media = app.marguerite.phone.PermProbe.media(context)
    val totals = remember(refresh) {
        LifeTotals(
            app.marguerite.phone.contactCount(context),
            app.marguerite.phone.eventCountToday(context),
            app.marguerite.phone.smsCount(context),
            app.marguerite.phone.photoCount(context),
        )
    }
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(horizontal = SpaceLg)) {
        // 口径与隐私说明的「授权后在 APP 内读取的系统数据」一条一致：读取结果不进网络请求体，
        // 但用户自己粘进对话或交接卡的那条会发出去 —— 所以不写「不上传」这类绝对断言。
        TopBar("生活渠道", subtitle = "读取结果只在本机展示、不进网络请求；你粘进对话的那条会发出；随时可收回", onBack = { nav.pop() })
        Spacer(Modifier.height(SpaceSmPlus))
        LifeSection(Icons.Rounded.CalendarMonth, "日历", Manifest.permission.READ_CALENDAR, totals.text(totals.events, "今天 ", " 个日程" + if (events.size >= 50) "（列出前 50）" else ""), launcher) {
            if (events.isEmpty()) Text("今天没有日程。", style = MaterialTheme.typography.bodySmall, color = mq.textSoft) else events.take(5).forEach { e -> Row(Modifier.padding(vertical = SpaceXs)) { Text(fmtTime(e.begin, "HH:mm"), style = MaterialTheme.typography.labelSmall, color = mq.accent); Spacer(Modifier.width(SpaceSmPlus)); Text(e.title + (if (!e.location.isNullOrBlank()) " · ${e.location}" else ""), style = MaterialTheme.typography.bodySmall, color = mq.text) } }
        }
        Spacer(Modifier.height(SpaceMd))
        MqCard {
            LifeHeader(Icons.Rounded.Contacts, "通讯录", Manifest.permission.READ_CONTACTS, launcher, trailingText = totals.text(totals.contacts, "", if (contacts.size >= 200) " 人 · 列出前 200" else " 人"))
            if (ok(Manifest.permission.READ_CONTACTS)) {
                Spacer(Modifier.height(SpaceSm))
                MqField(search, { search = it }, placeholder = "按名字搜索", singleLine = true, maxLines = 1)
                Spacer(Modifier.height(SpaceSm))
                contacts.take(12).forEach { c -> Text("${c.name}  ${c.phone ?: ""}", style = MaterialTheme.typography.bodySmall, color = mq.text, modifier = Modifier.padding(vertical = SpaceXs)) }
                if (contacts.size > 12) Text("…还有 ${contacts.size - 12} 人" + (if (contacts.size >= 200) "（通讯录读取上限 200 条，总数见标题）" else ""), style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
            }
        }
        Spacer(Modifier.height(SpaceMd))
        MqCard {
            LifeHeader(Icons.Rounded.Sms, "短信", Manifest.permission.READ_SMS, launcher, trailingText = totals.text(totals.sms, "共 ", " 条 · 列出最近 ${sms.size} 条"))
            if (ok(Manifest.permission.READ_SMS)) { Spacer(Modifier.height(SpaceSm)); sms.take(8).forEach { s -> Column(Modifier.padding(vertical = SpaceXs)) { Text(s.address + " · " + fmtTime(s.date, "MM月dd日 HH:mm"), style = MaterialTheme.typography.labelSmall, color = mq.accent); Text(s.body, style = MaterialTheme.typography.bodySmall, color = mq.text, maxLines = 2) } } }
        }
        Spacer(Modifier.height(SpaceMd))
        MqCard {
            LifeHeader(Icons.Rounded.PhotoLibrary, "相册", Life.imagePermission, launcher, trailingText = totals.text(totals.photos, "", " 张" + if (media.partialAllowed) "（只授权了你选的那些）" else if (photos.size >= 120) " · 列出前 120" else ""))
            if (ok(Life.imagePermission)) {
                Spacer(Modifier.height(SpaceSm))
                LazyVerticalGrid(GridCells.Fixed(3), modifier = Modifier.fillMaxWidth().height(((photos.size.coerceAtMost(18) + 2) / 3 * 110).dp), horizontalArrangement = Arrangement.spacedBy(SpaceXsPlus), verticalArrangement = Arrangement.spacedBy(SpaceXsPlus), userScrollEnabled = false) {
                    items(photos.take(18), key = { it.uri }) { p -> Box(Modifier.aspectRatio(1f).clip(RoundedCornerShape(CornerExtraSmall)).background(mq.surfaceAlt)) { androidx.compose.foundation.Image(painter = androidx.compose.ui.res.painterResource(android.R.drawable.ic_menu_gallery), contentDescription = null, modifier = Modifier.fillMaxSize(), contentScale = ContentScale.Crop) } }
                }
                Text("缩略图需要图片解码库；此处先显示占位。", style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
            }
        }
        Spacer(Modifier.height(SpaceMd))
        MqCard(tone = mq.surfaceAlt) { Text("隐私：授权后这些内容只在本机读取并向你展示，读取结果不进任何网络请求体；但你自己粘贴进对话或交接卡的那条内容，会随对话或系统分享发出去。关闭权限后立即停止读取。", style = MaterialTheme.typography.bodySmall, color = mq.textSoft) }
        Spacer(Modifier.height(SpaceXxl))
    }
}

@Composable
fun LifeHeader(icon: androidx.compose.ui.graphics.vector.ImageVector, title: String, permission: String, launcher: androidx.activity.result.ActivityResultLauncher<String>, trailingText: String? = null) {
    val mq = LocalMq.current
    val context = LocalContext.current
    Row(verticalAlignment = Alignment.CenterVertically) {
        Icon(icon, null, Modifier.size(20.dp), tint = mq.accent); Spacer(Modifier.width(SpaceSmPlus))
        Text(title, style = MaterialTheme.typography.titleSmall, color = mq.text, modifier = Modifier.weight(1f))
        if (Life.granted(context, permission)) Text(trailingText ?: "已授权", style = MaterialTheme.typography.labelSmall, color = Green) else GhostButton("授权", { launcher.launch(permission) })
    }
}

@Composable
fun LifeSection(icon: androidx.compose.ui.graphics.vector.ImageVector, title: String, permission: String, subtitle: String, launcher: androidx.activity.result.ActivityResultLauncher<String>, body: @Composable () -> Unit) {
    MqCard {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Icon(icon, null, Modifier.size(20.dp), tint = mqColor()); Spacer(Modifier.width(SpaceSmPlus))
            Column(Modifier.weight(1f)) { Text(title, style = MaterialTheme.typography.titleSmall, color = LocalMq.current.text); Text(subtitle, style = MaterialTheme.typography.bodySmall, color = LocalMq.current.textSoft) }
            if (!Life.granted(LocalContext.current, permission)) GhostButton("授权", { launcher.launch(permission) })
        }
        Spacer(Modifier.height(SpaceSm)); body()
    }
}

@Composable
fun mqColor() = LocalMq.current.accent

