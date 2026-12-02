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
import app.marguerite.phone.Life
import app.marguerite.phone.McpPresets
import app.marguerite.phone.McpServer
import app.marguerite.phone.Member
import app.marguerite.phone.MemoryTags
import app.marguerite.phone.fmtTime
import app.marguerite.phone.now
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
        Row(Modifier.padding(horizontal = 20.dp), verticalAlignment = Alignment.CenterVertically) {
            Box(Modifier.weight(1f).clip(RoundedCornerShape(16.dp)).background(mq.surfaceAlt).padding(horizontal = 12.dp, vertical = 10.dp)) {
                androidx.compose.foundation.text.BasicTextField(value = query, onValueChange = { query = it }, singleLine = true, textStyle = MaterialTheme.typography.bodyMedium.copy(color = mq.text), modifier = Modifier.fillMaxWidth(), cursorBrush = androidx.compose.ui.graphics.SolidColor(mq.accent), decorationBox = { inner -> Box { if (query.isEmpty()) Text("搜索记忆", style = MaterialTheme.typography.bodyMedium, color = mq.textFaint); inner() } })
            }
            Spacer(Modifier.width(8.dp)); Icon(Icons.Rounded.Search, null, Modifier.size(20.dp), tint = mq.textFaint)
        }
        Row(modifier = Modifier.padding(horizontal = 20.dp, vertical = 8.dp).horizontalScrollRow(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            (listOf("全部") + MemoryTags).forEach { t -> FilterChip(selected = tag == t, onClick = { tag = t }, label = { Text(t, style = MaterialTheme.typography.labelMedium) }, colors = chipColors(mq)) }
        }
        if (list.isEmpty()) EmptyState(Icons.Rounded.Lightbulb, "没有记忆", "在会话里说「记一下…」，或者点右上角添加。", Modifier.padding(top = 40.dp))
        else LazyColumn(Modifier.fillMaxSize(), contentPadding = androidx.compose.foundation.layout.PaddingValues(start = 20.dp, end = 20.dp, top = 4.dp, bottom = 24.dp)) {
            items(list, key = { it.id }) { m ->
                MqCard(padding = 14.dp) {
                    Row(verticalAlignment = Alignment.Top) {
                        Column(Modifier.weight(1f)) {
                            Row { Tag(m.tag, color = mq.accent); Spacer(Modifier.width(8.dp)); Text(fmtTime(m.created, "MM月dd日 HH:mm"), style = MaterialTheme.typography.labelSmall, color = mq.textFaint) }
                            Spacer(Modifier.height(6.dp)); Text(m.text, style = MaterialTheme.typography.bodyMedium, color = mq.text)
                        }
                        IconButton(onClick = { model.updateMemory(m.copy(pinned = !m.pinned)) }) { Icon(Icons.Rounded.PushPin, "置顶", Modifier.size(18.dp), tint = if (m.pinned) Strike else mq.textFaint) }
                        IconButton(onClick = { model.removeMemory(m.id) }) { Icon(Icons.Rounded.Close, "删除", Modifier.size(18.dp), tint = mq.textFaint) }
                    }
                }
                Spacer(Modifier.height(8.dp))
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
        Column(Modifier.fillMaxWidth().padding(horizontal = 24.dp).padding(bottom = 40.dp)) {
            Text("记一条", style = MaterialTheme.typography.headlineSmall, color = mq.text); Spacer(Modifier.height(16.dp))
            MqField(text, { text = it }, label = "内容", placeholder = "一个事实、一个偏好、一个承诺…", singleLine = false, minLines = 3, maxLines = 6)
            Spacer(Modifier.height(14.dp))
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.horizontalScrollRow()) { MemoryTags.forEach { t -> FilterChip(selected = tag == t, onClick = { tag = t }, label = { Text(t, style = MaterialTheme.typography.labelMedium) }, colors = chipColors(mq)) } }
            Spacer(Modifier.height(18.dp))
            PrimaryButton("记住", { if (existing == null) model.addMemory(text, tag) else model.updateMemory(existing.copy(text = text.trim(), tag = tag)); onDismiss() }, enabled = text.isNotBlank())
        }
    }
}

// ---------- Skills & MCP ----------
@Composable
fun SkillsScreen(model: AppModel, nav: Navigator) {
    val mq = LocalMq.current
    var adding by remember { mutableStateOf(false) }
    var presetsOpen by remember { mutableStateOf(false) }
    var presetDraft by remember { mutableStateOf<String?>(null) }
    Column(Modifier.fillMaxSize()) {
        TopBar("Skills 与 MCP", subtitle = "${model.enabledSkills.size} 个技能启用 · ${model.mcpServers.count { it.enabled }} 个 MCP", onBack = { nav.pop() }, trailing = { IconButton(onClick = { adding = true }) { Icon(Icons.Rounded.Add, "添加 MCP", tint = mq.accent) } })
        LazyColumn(Modifier.fillMaxSize(), contentPadding = androidx.compose.foundation.layout.PaddingValues(start = 20.dp, end = 20.dp, top = 4.dp, bottom = 24.dp)) {
            item { Text("技能包在桌面端执行；手机端决定启用哪些，并在配对后同步。", style = MaterialTheme.typography.bodySmall, color = mq.textSoft); Spacer(Modifier.height(12.dp)); SectionLabel("Skills") ; Spacer(Modifier.height(8.dp)) }
            BuiltInSkills.groupBy { it.group }.forEach { (group, skills) ->
                item(key = "g-$group") { Text(group, style = MaterialTheme.typography.labelSmall, color = mq.textFaint, modifier = Modifier.padding(top = 10.dp, bottom = 4.dp)) }
                items(skills, key = { it.key }) { s ->
                    MqCard(padding = 12.dp) {
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            Box(Modifier.size(38.dp).clip(RoundedCornerShape(12.dp)).background(mq.accent.copy(alpha = 0.15f)), contentAlignment = Alignment.Center) { Icon(Icons.Rounded.Extension, null, Modifier.size(18.dp), tint = mq.accent) }
                            Spacer(Modifier.width(12.dp))
                            Column(Modifier.weight(1f)) { Text(s.name, style = MaterialTheme.typography.titleSmall, color = mq.text); Text(s.desc, style = MaterialTheme.typography.bodySmall, color = mq.textSoft) }
                            Switch(checked = s.key in model.enabledSkills, onCheckedChange = { on -> model.setSkills(if (on) model.enabledSkills + s.key else model.enabledSkills - s.key) }, colors = SwitchDefaults.colors(checkedTrackColor = mq.accent, checkedThumbColor = mq.onAccent))
                        }
                    }
                    Spacer(Modifier.height(8.dp))
                }
            }
            item { Spacer(Modifier.height(10.dp)); SectionLabel("MCP 服务器") {
                Text("预置目录", style = MaterialTheme.typography.labelSmall, color = mq.accent, modifier = Modifier.clickableNoRipple { presetsOpen = true })
            }; Spacer(Modifier.height(8.dp))
                MqCard(padding = 12.dp, onClick = { presetsOpen = true }) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Box(Modifier.size(38.dp).clip(RoundedCornerShape(12.dp)).background(mq.accent.copy(alpha = 0.15f)), contentAlignment = Alignment.Center) { Icon(Icons.Rounded.Dns, null, Modifier.size(18.dp), tint = mq.accent) }
                        Spacer(Modifier.width(12.dp))
                        Column(Modifier.weight(1f)) { Text("MCP 预置目录（32 项）", style = MaterialTheme.typography.titleSmall, color = mq.text); Text("社交 / 办公 / 邮件 / 出行等已核实服务，点开预填名称与文档链接", style = MaterialTheme.typography.bodySmall, color = mq.textSoft) }
                        Icon(Icons.Rounded.ChevronRight, null, Modifier.size(18.dp), tint = mq.textFaint)
                    }
                }
                Spacer(Modifier.height(8.dp))
                if (model.mcpServers.isEmpty()) Text("还没有配置 MCP。从预置目录选一个，或直接添加 HTTP/SSE 地址，桌面端会按名称对应。", style = MaterialTheme.typography.bodySmall, color = mq.textSoft); Spacer(Modifier.height(8.dp)) }
            items(model.mcpServers, key = { it.name }) { s ->
                MqCard(padding = 12.dp) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Icon(Icons.Rounded.Dns, null, Modifier.size(20.dp), tint = mq.accent); Spacer(Modifier.width(12.dp))
                        Column(Modifier.weight(1f)) { Text(s.name, style = MaterialTheme.typography.titleSmall, color = mq.text); Text("${s.transport} · " + s.url.ifBlank { "未填地址" }, style = MaterialTheme.typography.bodySmall, color = mq.textSoft, maxLines = 1) }
                        Switch(checked = s.enabled, onCheckedChange = { on -> model.setMcp(model.mcpServers.map { if (it.name == s.name) it.copy(enabled = on) else it }) }, colors = SwitchDefaults.colors(checkedTrackColor = mq.accent, checkedThumbColor = mq.onAccent))
                        IconButton(onClick = { model.setMcp(model.mcpServers.filter { it.name != s.name }) }) { Icon(Icons.Rounded.Close, "删除", Modifier.size(18.dp), tint = mq.textFaint) }
                    }
                }
                Spacer(Modifier.height(8.dp))
            }
        }
    }
    if (adding) McpEditorSheet(model, onDismiss = { adding = false })
    if (presetDraft != null) McpEditorSheet(model, onDismiss = { presetDraft = null }, presetName = presetDraft)
    if (presetsOpen) McpPresetsSheet(onDismiss = { presetsOpen = false }, onPick = { presetsOpen = false; presetDraft = it })
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun McpPresetsSheet(onDismiss: () -> Unit, onPick: (String) -> Unit) {
    val mq = LocalMq.current
    ModalBottomSheet(onDismissRequest = onDismiss, sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true), containerColor = mq.surface) {
        Column(Modifier.fillMaxWidth().padding(horizontal = 20.dp).padding(bottom = 40.dp)) {
            Text("MCP 预置目录", style = MaterialTheme.typography.headlineSmall, color = mq.text)
            Spacer(Modifier.height(6.dp))
            Text("与桌面端目录同源（muse 推送 44 项中的 25 项已核实 + 7 项指南）。选定后只预填名称——地址请按该服务的文档获取；授权与执行都在桌面端完成。", style = MaterialTheme.typography.bodySmall, color = mq.textSoft)
            Spacer(Modifier.height(12.dp))
        }
        LazyColumn(contentPadding = androidx.compose.foundation.layout.PaddingValues(start = 20.dp, end = 20.dp, bottom = 40.dp)) {
            items(McpPresets.ALL, key = { it.name }) { p ->
                MqCard(padding = 12.dp, onClick = { onPick(p.name) }) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Column(Modifier.weight(1f)) {
                            Text(p.name, style = MaterialTheme.typography.titleSmall, color = mq.text)
                            Text(p.description, style = MaterialTheme.typography.bodySmall, color = mq.textSoft, maxLines = 2)
                            Spacer(Modifier.height(4.dp))
                            Row { Tag(p.category); Spacer(Modifier.width(6.dp)); Tag(if (p.status == "verified") "已核实" else "指南") }
                        }
                        Icon(Icons.Rounded.ChevronRight, null, Modifier.size(18.dp), tint = mq.textFaint)
                    }
                }
                Spacer(Modifier.height(8.dp))
            }
        }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun McpEditorSheet(model: AppModel, onDismiss: () -> Unit, presetName: String? = null) {
    val mq = LocalMq.current
    var name by remember { mutableStateOf(presetName ?: "") }; var url by remember { mutableStateOf("") }; var transport by remember { mutableStateOf("HTTP") }
    ModalBottomSheet(onDismissRequest = onDismiss, sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true), containerColor = mq.surface) {
        Column(Modifier.fillMaxWidth().padding(horizontal = 24.dp).padding(bottom = 40.dp)) {
            Text("添加 MCP 服务器", style = MaterialTheme.typography.headlineSmall, color = mq.text); Spacer(Modifier.height(16.dp))
            MqField(name, { name = it }, label = "名称", placeholder = "例如：filesystem"); Spacer(Modifier.height(10.dp))
            MqField(url, { url = it }, label = "地址", placeholder = "https://… 或 http://127.0.0.1:…"); Spacer(Modifier.height(14.dp))
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) { listOf("HTTP", "SSE", "STDIO").forEach { t -> FilterChip(selected = transport == t, onClick = { transport = t }, label = { Text(t) }, colors = chipColors(mq)) } }
            Spacer(Modifier.height(18.dp))
            PrimaryButton("保存", { model.setMcp(model.mcpServers + McpServer(name.trim(), url.trim(), transport, true)); onDismiss() }, enabled = name.isNotBlank() && url.isNotBlank())
        }
    }
}

// ---------- Market / ecosystem ----------
@Composable
fun MarketScreen(model: AppModel, nav: Navigator) {
    val mq = LocalMq.current
    val context = LocalContext.current
    val site = app.marguerite.phone.OfficialAccount.SITE
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(horizontal = 20.dp)) {
        TopBar("生态商城", subtitle = "技能、资产与 Pro 能力", onBack = { nav.pop() })
        Spacer(Modifier.height(10.dp))
        MqCard(tone = mq.surfaceAlt) {
            Row(verticalAlignment = Alignment.CenterVertically) { Icon(Icons.Rounded.Storefront, null, Modifier.size(22.dp), tint = mq.accent); Spacer(Modifier.width(12.dp)); Column { Text("市场入口", style = MaterialTheme.typography.titleSmall, color = mq.text); Text("资产目录由官网后台提供，手机端只做入口。", style = MaterialTheme.typography.bodySmall, color = mq.textSoft) } }
            Spacer(Modifier.height(12.dp))
            GhostButton("打开商城页面", { openUrl(context, "$site/market.html") }, Modifier.fillMaxWidth(), icon = Icons.Rounded.OpenInNew)
        }
        Spacer(Modifier.height(14.dp))
        SectionLabel("官网"); Spacer(Modifier.height(8.dp))
        MqCard(tone = mq.surface, padding = 6.dp) {
            RowAction(Icons.Rounded.WorkspacePremium, "Pro 与权益", "档位、价格与开通状态", { openUrl(context, "$site/pro.html"); nav.snack = "已在浏览器打开" })
            androidx.compose.material3.HorizontalDivider(color = mq.line, modifier = Modifier.padding(start = 70.dp))
            RowAction(Icons.Rounded.Extension, "生态", "开源仓库与集成", { openUrl(context, "$site/ecosystem.html"); nav.snack = "已在浏览器打开" })
            androidx.compose.material3.HorizontalDivider(color = mq.line, modifier = Modifier.padding(start = 70.dp))
            RowAction(Icons.Rounded.Download, "下载桌面端", "Windows 安装包", { openUrl(context, "$site/download.html"); nav.snack = "已在浏览器打开" })
        }
        Spacer(Modifier.height(32.dp))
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
        if (files.isEmpty()) EmptyState(Icons.Rounded.UploadFile, "还没有文件", "导入文档、截图或桌面端导出的成果，随时分享出去。", Modifier.padding(top = 40.dp), action = { GhostButton("导入文件", { picker.launch(arrayOf("*/*")) }, icon = Icons.Rounded.UploadFile) })
        else LazyColumn(Modifier.fillMaxSize(), contentPadding = androidx.compose.foundation.layout.PaddingValues(start = 20.dp, end = 20.dp, top = 4.dp, bottom = 24.dp)) {
            items(files, key = { it.path }) { f ->
                MqCard(padding = 12.dp) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Icon(Icons.Rounded.Description, null, Modifier.size(20.dp), tint = mq.accent); Spacer(Modifier.width(12.dp))
                        Column(Modifier.weight(1f)) { Text(f.name, style = MaterialTheme.typography.bodyMedium, color = mq.text, maxLines = 2); Text("${humanSize(f.size)} · ${fmtTime(f.time, "MM月dd日 HH:mm")}", style = MaterialTheme.typography.labelSmall, color = mq.textFaint) }
                        IconButton(onClick = { try { context.startActivity(Artifacts.shareIntent(context, f.path)) } catch (e: Exception) { nav.snack = "没有可用应用打开" } }) { Icon(Icons.Rounded.Share, "分享", Modifier.size(18.dp), tint = mq.textSoft) }
                        IconButton(onClick = { java.io.File(f.path).delete(); files = Artifacts.list(context) }) { Icon(Icons.Rounded.Delete, "删除", Modifier.size(18.dp), tint = mq.textFaint) }
                    }
                }
                Spacer(Modifier.height(8.dp))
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
        if (model.members.isEmpty()) EmptyState(Icons.Rounded.Groups, "还没有成员", "把常协作的人加进来，桌面端分工时会用到。", Modifier.padding(top = 40.dp), action = { GhostButton("添加成员", { adding = true }, icon = Icons.Rounded.Add) })
        else LazyColumn(Modifier.fillMaxSize(), contentPadding = androidx.compose.foundation.layout.PaddingValues(start = 20.dp, end = 20.dp, top = 4.dp, bottom = 24.dp)) {
            items(model.members, key = { it.email + it.name }) { m ->
                MqCard(padding = 12.dp) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Box(Modifier.size(36.dp).clip(RoundedCornerShape(50)).background(mq.accent.copy(alpha = 0.16f)), contentAlignment = Alignment.Center) { Text(m.name.take(1), style = MaterialTheme.typography.titleSmall, color = mq.accent) }
                        Spacer(Modifier.width(12.dp))
                        Column(Modifier.weight(1f)) { Text(m.name, style = MaterialTheme.typography.titleSmall, color = mq.text); Text("${m.role} · ${m.email}", style = MaterialTheme.typography.bodySmall, color = mq.textSoft) }
                        IconButton(onClick = { model.saveMembers(model.members.filter { it != m }) }) { Icon(Icons.Rounded.Close, "移除", Modifier.size(18.dp), tint = mq.textFaint) }
                    }
                }
                Spacer(Modifier.height(8.dp))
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
        Column(Modifier.fillMaxWidth().padding(horizontal = 24.dp).padding(bottom = 40.dp)) {
            Text("添加成员", style = MaterialTheme.typography.headlineSmall, color = mq.text); Spacer(Modifier.height(16.dp))
            MqField(name, { name = it }, label = "姓名"); Spacer(Modifier.height(10.dp))
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.horizontalScrollRow()) { listOf("成员", "负责人", "审阅者", "管理员").forEach { r -> FilterChip(selected = role == r, onClick = { role = r }, label = { Text(r) }, colors = chipColors(mq)) } }
            Spacer(Modifier.height(10.dp))
            MqField(email, { email = it }, label = "邮箱"); Spacer(Modifier.height(18.dp))
            PrimaryButton("保存", { model.saveMembers(model.members + Member(name.trim(), role, email.trim())); onDismiss() }, enabled = name.isNotBlank())
        }
    }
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
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(horizontal = 20.dp)) {
        TopBar("生活渠道", subtitle = "只在本机读取，不上传；随时可以收回", onBack = { nav.pop() })
        Spacer(Modifier.height(10.dp))
        LifeSection(Icons.Rounded.CalendarMonth, "日历", Manifest.permission.READ_CALENDAR, "今天 ${events.size} 个日程", launcher) {
            if (events.isEmpty()) Text("今天没有日程。", style = MaterialTheme.typography.bodySmall, color = mq.textSoft) else events.take(5).forEach { e -> Row(Modifier.padding(vertical = 4.dp)) { Text(fmtTime(e.begin, "HH:mm"), style = MaterialTheme.typography.labelSmall, color = mq.accent); Spacer(Modifier.width(10.dp)); Text(e.title + (if (!e.location.isNullOrBlank()) " · ${e.location}" else ""), style = MaterialTheme.typography.bodySmall, color = mq.text) } }
        }
        Spacer(Modifier.height(12.dp))
        MqCard {
            LifeHeader(Icons.Rounded.Contacts, "通讯录", Manifest.permission.READ_CONTACTS, launcher, trailingText = if (ok(Manifest.permission.READ_CONTACTS)) "${contacts.size} 人" else null)
            if (ok(Manifest.permission.READ_CONTACTS)) {
                Spacer(Modifier.height(8.dp))
                MqField(search, { search = it }, placeholder = "按名字搜索", singleLine = true, maxLines = 1)
                Spacer(Modifier.height(8.dp))
                contacts.take(12).forEach { c -> Text("${c.name}  ${c.phone ?: ""}", style = MaterialTheme.typography.bodySmall, color = mq.text, modifier = Modifier.padding(vertical = 3.dp)) }
                if (contacts.size > 12) Text("…还有 ${contacts.size - 12} 人", style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
            }
        }
        Spacer(Modifier.height(12.dp))
        MqCard {
            LifeHeader(Icons.Rounded.Sms, "短信", Manifest.permission.READ_SMS, launcher, trailingText = if (ok(Manifest.permission.READ_SMS)) "最近 ${sms.size} 条" else null)
            if (ok(Manifest.permission.READ_SMS)) { Spacer(Modifier.height(8.dp)); sms.take(8).forEach { s -> Column(Modifier.padding(vertical = 3.dp)) { Text(s.address + " · " + fmtTime(s.date, "MM月dd日 HH:mm"), style = MaterialTheme.typography.labelSmall, color = mq.accent); Text(s.body, style = MaterialTheme.typography.bodySmall, color = mq.text, maxLines = 2) } } }
        }
        Spacer(Modifier.height(12.dp))
        MqCard {
            LifeHeader(Icons.Rounded.PhotoLibrary, "相册", Life.imagePermission, launcher, trailingText = if (ok(Life.imagePermission)) "${photos.size} 张" else null)
            if (ok(Life.imagePermission)) {
                Spacer(Modifier.height(8.dp))
                LazyVerticalGrid(GridCells.Fixed(3), modifier = Modifier.fillMaxWidth().height(((photos.size.coerceAtMost(18) + 2) / 3 * 110).dp), horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(6.dp), userScrollEnabled = false) {
                    items(photos.take(18), key = { it.uri }) { p -> Box(Modifier.aspectRatio(1f).clip(RoundedCornerShape(10.dp)).background(mq.surfaceAlt)) { androidx.compose.foundation.Image(painter = androidx.compose.ui.res.painterResource(android.R.drawable.ic_menu_gallery), contentDescription = null, modifier = Modifier.fillMaxSize(), contentScale = ContentScale.Crop) } }
                }
                Text("缩略图需要图片解码库；此处先显示占位。", style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
            }
        }
        Spacer(Modifier.height(12.dp))
        MqCard(tone = mq.surfaceAlt) { Text("隐私：这些内容只用于在本机向你展示和说明上下文，不会发送到桌面端或任何服务器。关闭权限后立即停止读取。", style = MaterialTheme.typography.bodySmall, color = mq.textSoft) }
        Spacer(Modifier.height(32.dp))
    }
}

@Composable
fun LifeHeader(icon: androidx.compose.ui.graphics.vector.ImageVector, title: String, permission: String, launcher: androidx.activity.result.ActivityResultLauncher<String>, trailingText: String? = null) {
    val mq = LocalMq.current
    val context = LocalContext.current
    Row(verticalAlignment = Alignment.CenterVertically) {
        Icon(icon, null, Modifier.size(20.dp), tint = mq.accent); Spacer(Modifier.width(10.dp))
        Text(title, style = MaterialTheme.typography.titleSmall, color = mq.text, modifier = Modifier.weight(1f))
        if (Life.granted(context, permission)) Text(trailingText ?: "已授权", style = MaterialTheme.typography.labelSmall, color = Green) else GhostButton("授权", { launcher.launch(permission) })
    }
}

@Composable
fun LifeSection(icon: androidx.compose.ui.graphics.vector.ImageVector, title: String, permission: String, subtitle: String, launcher: androidx.activity.result.ActivityResultLauncher<String>, body: @Composable () -> Unit) {
    MqCard {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Icon(icon, null, Modifier.size(20.dp), tint = mqColor()); Spacer(Modifier.width(10.dp))
            Column(Modifier.weight(1f)) { Text(title, style = MaterialTheme.typography.titleSmall, color = LocalMq.current.text); Text(subtitle, style = MaterialTheme.typography.bodySmall, color = LocalMq.current.textSoft) }
            if (!Life.granted(LocalContext.current, permission)) GhostButton("授权", { launcher.launch(permission) })
        }
        Spacer(Modifier.height(8.dp)); body()
    }
}

@Composable
fun mqColor() = LocalMq.current.accent

