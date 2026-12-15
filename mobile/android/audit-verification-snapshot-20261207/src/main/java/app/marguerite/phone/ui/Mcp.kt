package app.marguerite.phone.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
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
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Add
import androidx.compose.material.icons.rounded.Bolt
import androidx.compose.material.icons.rounded.CheckCircle
import androidx.compose.material.icons.rounded.ChevronRight
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.Dns
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material.icons.rounded.Terminal
import androidx.compose.material.icons.rounded.Visibility
import androidx.compose.material.icons.rounded.Warning
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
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
import androidx.compose.ui.unit.dp
import app.marguerite.phone.AppModel
import app.marguerite.phone.Grant
import app.marguerite.phone.LOCAL_ONLY_BADGE
import app.marguerite.phone.McpCatalogEntry
import app.marguerite.phone.McpHealth
import app.marguerite.phone.McpRow
import app.marguerite.phone.McpServer
import app.marguerite.phone.RpcPhase
import app.marguerite.phone.RpcResult
import app.marguerite.phone.detail
import app.marguerite.phone.label
import app.marguerite.phone.mcpSubtitle
import app.marguerite.phone.methodBadge
import app.marguerite.phone.now
import app.marguerite.phone.rpcErrorText
import app.marguerite.phone.toolCountLabel
import kotlinx.coroutines.launch

// MCP 目录页：数据全部来自 mcp.servers.list / status / tools.list 实时返回。
// 未连接（RPC 未授权 / 不可达）时不画任何绿勾——列表区直接显示错误态与重试。

@Composable
private fun healthColor(h: McpHealth): androidx.compose.ui.graphics.Color {
    val mq = LocalMq.current
    return when (h) {
        McpHealth.READY -> Green
        McpHealth.NOT_STARTED -> BlueBright
        McpHealth.NOT_READY -> Amber
        McpHealth.FAILED -> Red
        McpHealth.UNKNOWN -> mq.textFaint
    }
}

/** RPC 页共用的通道状态条：阶段名 + 真实原因 + 上次同步时间 + 重试按钮。 */
@Composable
fun RpcBanner(model: AppModel, onRetry: () -> Unit) {
    val mq = LocalMq.current
    val rpc = model.rpc
    val tone = when (rpc.phase) {
        RpcPhase.READY -> Green
        RpcPhase.RPC_UNAUTHORIZED -> Amber
        RpcPhase.UNREACHABLE -> Red
        RpcPhase.CONNECTING -> BlueBright
        RpcPhase.IDLE -> mq.textFaint
    }
    MqCard(tone = mq.surfaceAlt, padding = 12.dp) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Icon(if (rpc.phase == RpcPhase.READY) Icons.Rounded.CheckCircle else Icons.Rounded.Warning, null, Modifier.size(18.dp), tint = tone)
            Spacer(Modifier.width(8.dp))
            Text("RPC 通道 · " + rpc.phase.label(), style = MaterialTheme.typography.titleSmall, color = mq.text)
            Spacer(Modifier.weight(1f))
            if (!rpc.busy) GhostButton("重试", onRetry, icon = Icons.Rounded.Refresh)
        }
        Spacer(Modifier.height(6.dp))
        Text(rpc.statusText.ifEmpty { rpc.phase.detail() }, style = MaterialTheme.typography.bodySmall, color = mq.textSoft)
        if (rpc.lastSync > 0) {
            Spacer(Modifier.height(4.dp))
            Text("上次同步 ${app.marguerite.phone.fmtTime(rpc.lastSync, "HH:mm:ss")}", style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
        }
    }
}

// ---------- MCP 目录页 ----------

@Composable
fun McpCatalogScreen(model: AppModel, nav: Navigator) {
    val mq = LocalMq.current
    val scope = rememberCoroutineScope()
    val rpc = model.rpc
    var toolsFor by remember { mutableStateOf<McpRow?>(null) }
    var addOpen by remember { mutableStateOf(false) }
    var prefill by remember { mutableStateOf<McpCatalogEntry?>(null) }
    var opError by remember { mutableStateOf("") }
    LaunchedEffect(Unit) { val r = rpc.refreshMcp(); if (r !is RpcResult.Ok) opError = resultErrorText(r) }
    Column(Modifier.fillMaxSize()) {
        TopBar("MCP 服务器", subtitle = mcpSubtitle(rpc.phase, rpc.servers), onBack = { nav.pop() },
            trailing = { IconButton(onClick = { addOpen = true }) { Icon(Icons.Rounded.Add, "添加", tint = if (rpc.supports("mcp.servers.add")) mq.accent else mq.textFaint) } })
        LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(start = 20.dp, end = 20.dp, top = 4.dp, bottom = 24.dp)) {
            item { RpcBanner(model, onRetry = { opError = ""; scope.launch { val r = rpc.refreshMcp(); if (r !is RpcResult.Ok) opError = resultErrorText(r) } }); Spacer(Modifier.height(12.dp)) }
            if (rpc.busy) { item { BusyRow("正在读取 mcp.servers.list / status / tools.list…"); Spacer(Modifier.height(12.dp)) } }
            if (opError.isNotEmpty()) { item { ErrorCard(opError) { opError = "" } } }
            // 通道没起来就到此为止：列表一律留空，不拿本机草稿冒充网关状态。
            if (rpc.phase != RpcPhase.READY && !rpc.busy) {
                item { RpcBlockedState(model, nav, onRetry = { opError = ""; scope.launch { val r = rpc.refreshMcp(); if (r !is RpcResult.Ok) opError = resultErrorText(r) } }); Spacer(Modifier.height(12.dp)) }
            }
            if (rpc.servers.isEmpty() && rpc.phase == RpcPhase.READY && !rpc.busy) {
                item { EmptyState(Icons.Rounded.Dns, "网关里还没有 MCP 服务器", "桌面端配好后回到这里点「添加」，或直接写进网关配置。") }
            }
            items(rpc.servers, key = { it.name }) { s ->
                McpRowCard(model, s, busy = rpc.busy, onTools = { toolsFor = s }, onError = { opError = it })
                Spacer(Modifier.height(8.dp))
            }
            if (rpc.catalog.isNotEmpty()) {
                item { Spacer(Modifier.height(10.dp)); SectionLabel("网关目录（可安装）"); Spacer(Modifier.height(8.dp)) }
                items(rpc.catalog, key = { it.name }) { c ->
                    CatalogCard(c, configured = rpc.servers.any { it.name == c.name }) { prefill = c; addOpen = true }
                    Spacer(Modifier.height(8.dp))
                }
            }
        }
    }
    if (toolsFor != null) McpToolsSheet(model, toolsFor!!.name, onDismiss = { toolsFor = null })
    if (addOpen) McpAddSheet(model, prefill = prefill, onDismiss = { addOpen = false; prefill = null }, onError = { opError = it })
}

internal fun resultErrorText(r: RpcResult): String = when (r) {
    is RpcResult.Ok -> ""
    RpcResult.AuthRejected -> RpcPhase.RPC_UNAUTHORIZED.detail()
    RpcResult.Unreachable -> RpcPhase.UNREACHABLE.detail()
    is RpcResult.ServerError -> rpcErrorText(r.code, r.message)
}

@Composable
internal fun ErrorCard(text: String, onDismiss: () -> Unit) {
    val mq = LocalMq.current
    MqCard(tone = mq.surfaceAlt, padding = 12.dp) {
        Row(verticalAlignment = Alignment.Top) {
            Icon(Icons.Rounded.Close, null, Modifier.size(16.dp).padding(top = 2.dp), tint = Red)
            Spacer(Modifier.width(8.dp))
            Text(text, style = MaterialTheme.typography.bodySmall, color = mq.text, modifier = Modifier.weight(1f))
            IconButton(onClick = onDismiss, modifier = Modifier.size(24.dp)) { Icon(Icons.Rounded.Close, "关闭", Modifier.size(14.dp), tint = mq.textFaint) }
        }
    }
    Spacer(Modifier.height(8.dp))
}

@Composable
private fun McpRowCard(model: AppModel, s: McpRow, busy: Boolean, onTools: () -> Unit, onError: (String) -> Unit) {
    val mq = LocalMq.current
    val scope = rememberCoroutineScope()
    var confirmDelete by remember(s.name) { mutableStateOf(false) }
    val rpc = model.rpc
    MqCard(padding = 12.dp) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Icon(Icons.Rounded.Dns, null, Modifier.size(20.dp), tint = healthColor(s.health))
            Spacer(Modifier.width(10.dp))
            Column(Modifier.weight(1f)) {
                Text(s.name, style = MaterialTheme.typography.titleSmall, color = mq.text)
                Text("${s.transport} · ${s.source} · v${s.version}", style = MaterialTheme.typography.bodySmall, color = mq.textSoft, maxLines = 1)
            }
            StatusChip(s.health.label(), healthColor(s.health))
            Switch(
                checked = s.enabled,
                enabled = !busy && rpc.supports("mcp.servers.setEnabled"),
                onCheckedChange = { on -> scope.launch { val r = rpc.setServerEnabled(s.name, on); if (r !is RpcResult.Ok) onError(resultErrorText(r)) } },
                colors = SwitchDefaults.colors(checkedTrackColor = mq.accent, checkedThumbColor = mq.onAccent),
            )
        }
        Row(verticalAlignment = Alignment.CenterVertically) {
            val tools = rpc.serverTools[s.name]
            val count = s.toolCount ?: tools?.tools?.size
            Text(
                when {
                    count != null -> toolCountLabel(count) + (tools?.error?.takeIf { it.isNotEmpty() }?.let { " · 该服务器枚举失败：$it" } ?: "")
                    tools?.error?.isNotEmpty() == true -> "工具枚举失败：${tools.error}"
                    else -> "工具数未上报"
                },
                style = MaterialTheme.typography.labelSmall, color = mq.textFaint,
            )
            Spacer(Modifier.weight(1f))
            GhostButton("工具", onTools, icon = Icons.Rounded.Terminal)
            Spacer(Modifier.width(6.dp))
            if (rpc.supports("mcp.servers.remove")) GhostButton("移除", { confirmDelete = true }, icon = Icons.Rounded.Close, color = Red)
        }
        // 删除确认就地展开：不弹新层，取消就回到列表；只有网关真删成功才让行消失。
        if (confirmDelete) {
            Spacer(Modifier.height(10.dp))
            HorizontalDivider(color = mq.line)
            Spacer(Modifier.height(10.dp))
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text("从网关移除「${s.name}」？桌面端会删掉这台服务器的配置。", style = MaterialTheme.typography.bodySmall, color = mq.text, modifier = Modifier.weight(1f))
                Spacer(Modifier.width(8.dp))
                GhostButton("取消", { confirmDelete = false })
                Spacer(Modifier.width(6.dp))
                GhostButton(
                    "确认移除",
                    { scope.launch { val r = rpc.removeServer(s.name); if (r !is RpcResult.Ok) onError(resultErrorText(r)); confirmDelete = false } },
                    icon = Icons.Rounded.Close, color = Red,
                )
            }
        }
    }
}

// ---------- 网关目录（mcp.servers.list 的 catalog 段） ----------

@Composable
private fun CatalogCard(c: McpCatalogEntry, configured: Boolean, onClick: () -> Unit) {
    val mq = LocalMq.current
    MqCard(padding = 12.dp, onClick = onClick) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Icon(Icons.Rounded.Bolt, null, Modifier.size(20.dp), tint = mq.accent)
            Spacer(Modifier.width(10.dp))
            Column(Modifier.weight(1f)) {
                Text(c.title, style = MaterialTheme.typography.titleSmall, color = mq.text)
                if (c.description.isNotEmpty()) Text(c.description, style = MaterialTheme.typography.bodySmall, color = mq.textSoft, maxLines = 2)
                Spacer(Modifier.height(6.dp))
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Tag("档位 " + c.tier)
                    Spacer(Modifier.width(6.dp))
                    // countBasis=unmeasured 时不能写成「0 个工具」：那是没测，不是没有。
                    Tag(if (c.toolsCount != null) toolCountLabel(c.toolsCount) else "工具数未实测（${c.countBasis}）")
                    if (configured) { Spacer(Modifier.width(6.dp)); Tag("已配置", color = Green) }
                }
            }
            Icon(Icons.Rounded.ChevronRight, null, Modifier.size(18.dp), tint = mq.textFaint)
        }
        if (c.docsUrl.isNotEmpty()) {
            Spacer(Modifier.height(6.dp))
            Text("文档 ${c.docsUrl}（地址请按文档自行获取，目录不给可连端点）", style = MaterialTheme.typography.labelSmall, color = mq.textFaint, maxLines = 2)
        }
    }
}

// ---------- 添加服务器 ----------

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun McpAddSheet(model: AppModel, prefill: McpCatalogEntry?, onDismiss: () -> Unit, onError: (String) -> Unit) {
    val mq = LocalMq.current
    val scope = rememberCoroutineScope()
    val rpc = model.rpc
    val canAdd = rpc.supports("mcp.servers.add")
    var name by remember { mutableStateOf(prefill?.name ?: "") }
    var url by remember { mutableStateOf("") }
    var command by remember { mutableStateOf("") }
    var args by remember { mutableStateOf("") }
    var envKeys by remember { mutableStateOf("") }
    var saving by remember { mutableStateOf(false) }
    ModalBottomSheet(onDismissRequest = onDismiss, sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true), containerColor = mq.surface) {
        Column(Modifier.fillMaxWidth().padding(horizontal = 24.dp).padding(bottom = 40.dp)) {
            Text(if (prefill == null) "添加 MCP 服务器" else "添加「${prefill.title}」", style = MaterialTheme.typography.headlineSmall, color = mq.text)
            Spacer(Modifier.height(6.dp))
            Text(
                if (canAdd) "写入网关（mcp.servers.add）：保存后由桌面网关真正拉起，本页读回的状态就是网关的状态。" else "当前通道写不到网关（${rpc.phase.label()}）——现在保存只会留在本机，界面会如实标注。",
                style = MaterialTheme.typography.bodySmall, color = mq.textSoft,
            )
            Spacer(Modifier.height(14.dp))
            MqField(name, { name = it }, label = "名称", placeholder = "例如：filesystem", singleLine = true)
            Spacer(Modifier.height(10.dp))
            MqField(url, { url = it }, label = "HTTP/SSE 地址", placeholder = "https://… 或 http://127.0.0.1:…", singleLine = true)
            Spacer(Modifier.height(10.dp))
            MqField(command, { command = it }, label = "命令（stdio 才填）", placeholder = "npx", singleLine = true)
            Spacer(Modifier.height(10.dp))
            MqField(args, { args = it }, label = "参数（空格分隔）", placeholder = "-y some-mcp", singleLine = true)
            Spacer(Modifier.height(10.dp))
            MqField(envKeys, { envKeys = it }, label = "环境变量名（逗号分隔，值不上传）", placeholder = "API_KEY, BASE_URL", singleLine = true)
            Spacer(Modifier.height(16.dp))
            if (saving) BusyRow()
            else PrimaryButton(
                "保存",
                {
                    saving = true
                    val argList = args.trim().split(' ').filter { it.isNotEmpty() }
                    val envMap = envKeys.split(',', '，').map { it.trim() }.filter { it.isNotEmpty() }.associateWith { "" }
                    scope.launch {
                        if (canAdd) {
                            val r = rpc.addServer(name.trim(), url.trim(), command.trim(), argList, envMap)
                            saving = false
                            if (r is RpcResult.Ok) onDismiss() else onError(resultErrorText(r))
                        } else {
                            // 写不到网关就明确落本机，绝不假装已添加成功。
                            model.setMcp(model.mcpServers.filterNot { it.name == name.trim() } + McpServer(name.trim(), url.trim(), if (command.isNotEmpty()) "STDIO" else "HTTP", true))
                            saving = false
                            onError(LOCAL_ONLY_BADGE)
                            onDismiss()
                        }
                    }
                },
                enabled = name.isNotBlank() && (url.isNotBlank() || command.isNotBlank()),
            )
        }
    }
}

/** 加载态：由 GatewayRpc.busy 驱动，不是装饰动画。 */
@Composable
fun BusyRow(text: String = "正在读取网关…") {
    val mq = LocalMq.current
    MqCard(tone = mq.surfaceAlt, padding = 12.dp) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Icon(Icons.Rounded.Refresh, null, Modifier.size(16.dp), tint = BlueBright)
            Spacer(Modifier.width(8.dp))
            Text(text, style = MaterialTheme.typography.bodySmall, color = mq.textSoft)
        }
    }
}

// ---------- 工具清单与本机授权 ----------

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun McpToolsSheet(model: AppModel, server: String, onDismiss: () -> Unit) {
    val mq = LocalMq.current
    val scope = rememberCoroutineScope()
    val rpc = model.rpc
    var probing by remember { mutableStateOf(false) }
    var sheetError by remember { mutableStateOf("") }
    val entry = rpc.serverTools[server]
    ModalBottomSheet(onDismissRequest = onDismiss, sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true), containerColor = mq.surface) {
        Column(Modifier.fillMaxWidth().padding(horizontal = 20.dp).padding(bottom = 40.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Column(Modifier.weight(1f)) {
                    Text("$server · 工具", style = MaterialTheme.typography.headlineSmall, color = mq.text)
                    Text(
                        when {
                            entry == null -> "网关还没上报这台的工具清单（没枚举过或没启动）。"
                            !entry.ok -> "枚举失败：${entry.error.ifEmpty { "网关未给出原因" }}"
                            else -> "网关实时上报 ${entry.tools.size} 个工具。"
                        },
                        style = MaterialTheme.typography.bodySmall, color = mq.textSoft,
                    )
                }
                if (rpc.supports("mcp.servers.probe")) {
                    GhostButton(
                        if (probing) "探测中" else "探测",
                        {
                            probing = true; sheetError = ""
                            scope.launch { val r = rpc.probeServer(server); probing = false; if (r !is RpcResult.Ok) sheetError = resultErrorText(r) }
                        },
                        icon = Icons.Rounded.Visibility,
                    )
                }
            }
            Spacer(Modifier.height(10.dp))
            if (sheetError.isNotEmpty()) { ErrorCard(sheetError) { sheetError = "" } }
            Text("下面的允许/拒绝只写在本机（Android Keystore 密封存储）：网关侧没有对应的授权方法，所以这里不代表桌面端已生效。", style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
            Spacer(Modifier.height(10.dp))
            if (probing) { BusyRow("正在让网关连一次这台服务器…"); Spacer(Modifier.height(10.dp)) }
            when {
                entry == null -> EmptyState(Icons.Rounded.Terminal, "工具清单未上报", "先点「探测」让网关现在连一次，或在桌面端启动这台服务器后再回来。")
                !entry.ok -> EmptyState(Icons.Rounded.Warning, "枚举失败", entry.error.ifEmpty { "网关返回失败但没给原因。" })
                entry.tools.isEmpty() -> EmptyState(Icons.Rounded.Terminal, "这台服务器上报 0 个工具", "0 是网关的真实回答，不是没读到。")
                else -> entry.tools.forEach { t ->
                    val grant = rpc.grantOf(server, t)
                    Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.fillMaxWidth().padding(vertical = 6.dp)) {
                        Text(t, style = MaterialTheme.typography.bodyMedium, color = mq.text, modifier = Modifier.weight(1f), maxLines = 2)
                        GrantChip(grant == Grant.ALLOWED, "允许") { rpc.setGrant(server, t, if (grant == Grant.ALLOWED) Grant.UNSET else Grant.ALLOWED) }
                        Spacer(Modifier.width(6.dp))
                        GrantChip(grant == Grant.DENIED, "拒绝", danger = true) { rpc.setGrant(server, t, if (grant == Grant.DENIED) Grant.UNSET else Grant.DENIED) }
                    }
                    HorizontalDivider(color = mq.line)
                }
            }
            Spacer(Modifier.height(16.dp))
            PrimaryButton("关闭", onDismiss)
        }
    }
}

@Composable
private fun GrantChip(on: Boolean, text: String, danger: Boolean = false, onClick: () -> Unit) {
    val mq = LocalMq.current
    val tone = if (!on) mq.textFaint else if (danger) Red else Green
    Text(
        text, style = MaterialTheme.typography.labelMedium, color = tone,
        modifier = Modifier.clip(RoundedCornerShape(CornerExtraSmall))
            .background(if (on) tone.copy(alpha = 0.14f) else mq.surfaceAlt)
            .clickableNoRipple(onClick)
            .padding(horizontal = 10.dp, vertical = 6.dp),
    )
}

// ---------- Skills（skills.list / skills.setEnabled） ----------

/**
 * 网关侧真实技能清单：行数据全部来自 skills.list，开关只在网关声明支持时可点。
 * 不支持时禁用开关并标注「当前网关版本不支持」，不做本地写入冒充同步。
 */
@Composable
fun SkillsGatewayList(model: AppModel, onError: (String) -> Unit) {
    val mq = LocalMq.current
    val scope = rememberCoroutineScope()
    val rpc = model.rpc
    val canToggle = rpc.supports("skills.setEnabled")
    rpc.skills.forEach { s ->
        MqCard(padding = 12.dp) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Icon(Icons.Rounded.Bolt, null, Modifier.size(20.dp), tint = if (s.enabled) Green else mq.textFaint)
                Spacer(Modifier.width(10.dp))
                Column(Modifier.weight(1f)) {
                    Text(s.name, style = MaterialTheme.typography.titleSmall, color = mq.text)
                    Text(
                        listOfNotNull(
                            s.description.ifEmpty { null },
                            "层级 ${s.layer}",
                            if (s.status == "未上报") null else "状态 ${s.status}",
                        ).joinToString(" · "),
                        style = MaterialTheme.typography.bodySmall, color = mq.textSoft, maxLines = 2,
                    )
                }
                Switch(
                    checked = s.enabled,
                    enabled = !rpc.busy && canToggle,
                    onCheckedChange = { on -> scope.launch { val r = rpc.setSkillEnabled(s.name, on); if (r !is RpcResult.Ok) onError(resultErrorText(r)) } },
                    colors = SwitchDefaults.colors(checkedTrackColor = mq.accent, checkedThumbColor = mq.onAccent),
                )
            }
            Spacer(Modifier.height(6.dp))
            Text(
                methodBadge(rpc.phase == RpcPhase.READY, canToggle) + if (s.filePath.isNotEmpty()) " · ${s.filePath}" else "",
                style = MaterialTheme.typography.labelSmall, color = if (canToggle && rpc.phase == RpcPhase.READY) mq.textFaint else Amber,
            )
        }
        Spacer(Modifier.height(8.dp))
    }
}

/** 网关不可用时技能区能做的事只有一件：把原因说清楚，并给出下一步。 */
@Composable
fun RpcBlockedState(model: AppModel, nav: Navigator, onRetry: () -> Unit) {
    val mq = LocalMq.current
    val rpc = model.rpc
    MqCard(tone = mq.surfaceAlt, padding = 14.dp) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Icon(Icons.Rounded.Warning, null, Modifier.size(18.dp), tint = if (rpc.phase == RpcPhase.RPC_UNAUTHORIZED) Amber else Red)
            Spacer(Modifier.width(8.dp))
            Text("技能与 MCP 需要 RPC 通道", style = MaterialTheme.typography.titleSmall, color = mq.text)
        }
        Spacer(Modifier.height(6.dp))
        Text(rpc.statusText.ifEmpty { rpc.phase.detail() }, style = MaterialTheme.typography.bodySmall, color = mq.textSoft)
        Spacer(Modifier.height(12.dp))
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            GhostButton("重试", onRetry, Modifier.weight(1f), icon = Icons.Rounded.Refresh)
            if (!model.desktop.paired) GhostButton("去配对", { nav.go(Route.Pairing) }, Modifier.weight(1f), icon = Icons.Rounded.Visibility)
            else GhostButton("MCP 服务器", { nav.go(Route.Mcp) }, Modifier.weight(1f), icon = Icons.Rounded.Dns)
        }
    }
}