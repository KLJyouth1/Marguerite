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
import app.marguerite.phone.McpDiagnosticResult
import app.marguerite.phone.McpHealth
import app.marguerite.phone.McpPresets
import app.marguerite.phone.McpRow
import app.marguerite.phone.McpServer
import app.marguerite.phone.McpServerTools
import app.marguerite.phone.OfficialMcpDiagnostic
import app.marguerite.phone.RpcPhase
import app.marguerite.phone.RpcResult
import app.marguerite.phone.detail
import app.marguerite.phone.label
import app.marguerite.phone.mcpSubtitle
import app.marguerite.phone.methodBadge
import app.marguerite.phone.now
import app.marguerite.phone.rpcErrorText
import app.marguerite.phone.toolCountLabel
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

// MCP 目录页：数据全部来自 mcp.servers.list / status / tools.list 实时返回。
// 未连接（RPC 未授权 / 不可达）时不画任何绿勾——列表区直接显示错误态与重试。

/** 本页真的能执行的错误动作入口（其余只给如实说明，不画按钮）。 */
private val MCP_ERROR_ENTRIES: Set<ErrorActionEntry> = setOf(
    ErrorActionEntry.OPEN_PAIRING,
    ErrorActionEntry.OPEN_GATEWAY_ADDRESS,
)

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
            Spacer(Modifier.width(SpaceSm))
            Text("RPC 通道 · " + rpc.phase.label(), style = MaterialTheme.typography.titleSmall, color = mq.text)
            Spacer(Modifier.weight(1f))
            if (!rpc.busy) GhostButton("重试", onRetry, icon = Icons.Rounded.Refresh)
        }
        Spacer(Modifier.height(SpaceXsPlus))
        Text(rpc.statusText.ifEmpty { rpc.phase.detail() }, style = MaterialTheme.typography.bodySmall, color = mq.textSoft)
        if (rpc.lastSync > 0) {
            Spacer(Modifier.height(SpaceXs))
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
        LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(start = SpaceLg, end = SpaceLg, top = SpaceXs, bottom = SpaceXl)) {
            item { RpcBanner(model, onRetry = { opError = ""; scope.launch { val r = rpc.refreshMcp(); if (r !is RpcResult.Ok) opError = resultErrorText(r) } }); Spacer(Modifier.height(SpaceMd)) }
            item { OfficialMcpDiagnosticCard(); Spacer(Modifier.height(SpaceMd)) }
            if (rpc.busy) { item { BusyRow("正在读取 mcp.servers.list / status / tools.list…"); Spacer(Modifier.height(SpaceMd)) } }
            if (opError.isNotEmpty()) {
                item {
                    ErrorCard(
                        text = opError,
                        // 动作入口由契约 guidance 决定，不再手写「未配对就去配对」这类判断。
                        plan = ErrorGuidanceActions.planForBlocked(rpc.lastContractError, model.desktop.credentialPresent),
                        supported = MCP_ERROR_ENTRIES,
                        onAction = { entry ->
                            when (entry) {
                                ErrorActionEntry.OPEN_PAIRING, ErrorActionEntry.OPEN_GATEWAY_ADDRESS -> nav.go(Route.Pairing)
                                else -> {}
                            }
                        },
                    ) { opError = "" }
                }
            }
            // 通道没起来就到此为止：列表一律留空，不拿本机草稿冒充网关状态。
            if (!gatewayRowsVisible(rpc.phase) && !rpc.busy) {
                item { RpcBlockedState(model, nav, onRetry = { opError = ""; scope.launch { val r = rpc.refreshMcp(); if (r !is RpcResult.Ok) opError = resultErrorText(r) } }); Spacer(Modifier.height(SpaceMd)) }
            }
            if (rpc.servers.isEmpty() && rpc.phase == RpcPhase.READY && !rpc.busy) {
                item { EmptyState(Icons.Rounded.Dns, "网关里还没有 MCP 服务器", "桌面端配好后回到这里点「添加」，或直接写进网关配置。") }
            }
            // 通道掉线后旧回包不得继续冒充当前状态（健康 chip 仍写「就绪」就是沿用旧状态）。
            if (gatewayRowsVisible(rpc.phase)) {
                items(rpc.servers, key = { it.name }) { s ->
                    McpRowCard(model, s, busy = rpc.busy, onTools = { toolsFor = s }, onError = { opError = it })
                    Spacer(Modifier.height(SpaceSm))
                }
                if (rpc.catalog.isNotEmpty()) {
                    item { Spacer(Modifier.height(SpaceSmPlus)); SectionLabel("网关目录（可安装）"); Spacer(Modifier.height(SpaceSm)) }
                    items(rpc.catalog, key = { it.name }) { c ->
                        CatalogCard(c, configured = rpc.servers.any { it.name == c.name }) { prefill = c; addOpen = true }
                        Spacer(Modifier.height(SpaceSm))
                    }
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

/**
 * 工具数口径：枚举失败 / 网关没上报一律**不写 0**——0 是「这台服务器真的上报了 0 个工具」的有信息量断言。
 * 失败优先于计数：探测或枚举失败留下的空清单不是「0 个工具」。
 */
internal fun mcpToolCountText(row: McpRow, entry: McpServerTools?): String = when {
    entry != null && !entry.ok -> "工具枚举失败：" + entry.error.ifEmpty { "网关未给出原因" }
    row.toolCount != null -> toolCountLabel(row.toolCount)
    entry != null -> toolCountLabel(entry.tools.size)
    else -> "工具数未上报"
}

/**
 * MCP 行的状态副标题 = 工具数口径 + 开关可用性原因。
 * 开关被禁用时必须在同一屏说明原因（未连接 / 当前网关版本不支持），不得只禁用不解释。
 */
internal fun mcpRowStatusText(
    row: McpRow,
    entry: McpServerTools?,
    connected: Boolean,
    supported: Boolean,
): String = mcpToolCountText(row, entry) + " · " + methodBadge(connected, supported)

/**
 * 通道没就绪时不得画网关行：旧回包冒充当前状态就是「沿用旧状态」的假就绪。
 * 页面在非 READY 时已有 [RpcBlockedState] 说明真实原因，列表一律留空。
 */
internal fun gatewayRowsVisible(phase: RpcPhase): Boolean = phase == RpcPhase.READY

@Composable
internal fun ErrorCard(
    text: String,
    plan: ErrorActionPlan? = null,
    supported: Set<ErrorActionEntry> = emptySet(),
    onAction: (ErrorActionEntry) -> Unit = {},
    onDismiss: () -> Unit,
) {
    val mq = LocalMq.current
    MqCard(tone = mq.surfaceAlt, padding = 12.dp) {
        Row(verticalAlignment = Alignment.Top) {
            Icon(Icons.Rounded.Close, null, Modifier.size(16.dp).padding(top = SpaceHairline), tint = Red)
            Spacer(Modifier.width(SpaceSm))
            Text(text, style = MaterialTheme.typography.bodySmall, color = mq.text, modifier = Modifier.weight(1f))
            IconButton(onClick = onDismiss, modifier = Modifier.size(24.dp)) { Icon(Icons.Rounded.Close, "关闭", Modifier.size(14.dp), tint = mq.textFaint) }
        }
        // 动作入口一律由 guidance 决定（ErrorGuidanceActions 是唯一映射）；
        // 只有宿主真的能执行的入口才画按钮（默认一个都不画）。
        if (plan != null && plan.entry != ErrorActionEntry.NONE) {
            Spacer(Modifier.height(SpaceSm))
            ErrorActionRow(plan, supported, onAction)
        }
    }
    Spacer(Modifier.height(SpaceSm))
}

@Composable
private fun McpRowCard(model: AppModel, s: McpRow, busy: Boolean, onTools: () -> Unit, onError: (String) -> Unit) {
    val mq = LocalMq.current
    val scope = rememberCoroutineScope()
    var confirmDelete by remember(s.name) { mutableStateOf(false) }
    val rpc = model.rpc
    val canToggle = rpc.supports("mcp.servers.setEnabled")
    MqCard(padding = 12.dp) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Icon(Icons.Rounded.Dns, null, Modifier.size(20.dp), tint = healthColor(s.health))
            Spacer(Modifier.width(SpaceSmPlus))
            Column(Modifier.weight(1f)) {
                Text(s.name, style = MaterialTheme.typography.titleSmall, color = mq.text)
                Text("${s.transport} · ${s.source} · v${s.version}", style = MaterialTheme.typography.bodySmall, color = mq.textSoft, maxLines = 1)
            }
            StatusChip(s.health.label(), healthColor(s.health))
            Switch(
                checked = s.enabled,
                enabled = !busy && canToggle,
                onCheckedChange = { on -> scope.launch { val r = rpc.setServerEnabled(s.name, on); if (r !is RpcResult.Ok) onError(resultErrorText(r)) } },
                colors = SwitchDefaults.colors(checkedTrackColor = mq.accent, checkedThumbColor = mq.onAccent),
            )
        }
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(
                mcpRowStatusText(s, rpc.serverTools[s.name], rpc.phase == RpcPhase.READY, canToggle),
                style = MaterialTheme.typography.labelSmall, color = mq.textFaint,
            )
            Spacer(Modifier.weight(1f))
            GhostButton("工具", onTools, icon = Icons.Rounded.Terminal)
            Spacer(Modifier.width(SpaceXsPlus))
            if (rpc.supports("mcp.servers.remove")) GhostButton("移除", { confirmDelete = true }, icon = Icons.Rounded.Close, color = Red)
        }
        // 删除确认就地展开：不弹新层，取消就回到列表；只有网关真删成功才让行消失。
        if (confirmDelete) {
            Spacer(Modifier.height(SpaceSmPlus))
            HorizontalDivider(color = mq.line)
            Spacer(Modifier.height(SpaceSmPlus))
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text("从网关移除「${s.name}」？桌面端会删掉这台服务器的配置。", style = MaterialTheme.typography.bodySmall, color = mq.text, modifier = Modifier.weight(1f))
                Spacer(Modifier.width(SpaceSm))
                GhostButton("取消", { confirmDelete = false })
                Spacer(Modifier.width(SpaceXsPlus))
                GhostButton(
                    "确认移除",
                    { scope.launch { val r = rpc.removeServer(s.name); if (r !is RpcResult.Ok) onError(resultErrorText(r)); confirmDelete = false } },
                    icon = Icons.Rounded.Close, color = Red,
                )
            }
        }
    }
}

// ---------- 官方托管 MCP（HTTP JSON-RPC 只读诊断） ----------

/**
 * 官方 MCP 诊断区：endpoint 取自 [McpPresets.OFFICIAL]（BuildConfig 站点地址 + /api/mcp/v1）。
 * Key 只驻留在本 Composable 的内存状态里：不写 SharedPreferences / 数据库 / 日志，也不拼进 URL；
 * 诊断只发 initialize + tools/list，不调用任何工具。
 */
@Composable
private fun OfficialMcpDiagnosticCard() {
    val mq = LocalMq.current
    val scope = rememberCoroutineScope()
    val preset = McpPresets.OFFICIAL
    var state by remember { mutableStateOf(OfficialMcpDiagnosticUiState()) }
    MqCard(padding = 12.dp) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Icon(Icons.Rounded.Bolt, null, Modifier.size(20.dp), tint = mq.accent)
            Spacer(Modifier.width(SpaceSmPlus))
            Column(Modifier.weight(1f)) {
                Text(preset.name, style = MaterialTheme.typography.titleSmall, color = mq.text)
                Text("${preset.category} · 状态 ${preset.status}", style = MaterialTheme.typography.bodySmall, color = mq.textSoft)
            }
            val diagResult = state.result
            StatusChip(
                officialDiagnosticBadge(diagResult),
                when {
                    diagResult == null -> mq.textFaint
                    diagResult.ok -> Green
                    else -> Amber
                },
            )
        }
        Spacer(Modifier.height(SpaceXsPlus))
        Text(preset.description, style = MaterialTheme.typography.bodySmall, color = mq.textSoft)
        Spacer(Modifier.height(SpaceXsPlus))
        Text("诊断端点 ${preset.endpoint ?: "未配置"}", style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
        Spacer(Modifier.height(SpaceSmPlus))
        MqField(
            state.key,
            { state = OfficialMcpDiagnosticLogic.keyChanged(state, it) },
            label = "官网 MCP Key",
            placeholder = "mgmcp_<handle>_<secret>",
            singleLine = true,
            enabled = state.keyEnabled,
        )
        Spacer(Modifier.height(SpaceXsPlus))
        Text("Key 只作为本次诊断的 Bearer 凭据，只驻留内存：不落盘、不进日志、不拼进 URL。", style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
        Spacer(Modifier.height(SpaceSmPlus))
        if (state.diagnosing) {
            BusyRow("正在诊断官方 MCP（initialize → tools/list）…")
        } else {
            PrimaryButton(
                "诊断",
                {
                    val started = OfficialMcpDiagnosticLogic.start(state)
                    state = started
                    val key = started.key
                    scope.launch {
                        val result = withContext(Dispatchers.IO) {
                            OfficialMcpDiagnostic.diagnosePreset(key, preset = preset)
                        }
                        state = OfficialMcpDiagnosticLogic.finish(state, result)
                    }
                },
                enabled = state.canDiagnose,
            )
        }
        val result = state.result
        if (result != null) {
            Spacer(Modifier.height(SpaceSmPlus))
            OfficialMcpResultCard(result)
        }
    }
}

/** 诊断结果卡片：只展示真实阶段、真实工具与边界说明，不回显 Key，也不把可见工具写成交易能力。 */
@Composable
private fun OfficialMcpResultCard(result: McpDiagnosticResult) {
    val mq = LocalMq.current
    val card = result.toCardModel()
    MqCard(tone = mq.surfaceAlt, padding = 12.dp) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Icon(
                if (card.connected) Icons.Rounded.CheckCircle else Icons.Rounded.Warning,
                null, Modifier.size(18.dp), tint = if (card.connected) Green else Amber,
            )
            Spacer(Modifier.width(SpaceSm))
            Text(card.statusText, style = MaterialTheme.typography.titleSmall, color = mq.text, modifier = Modifier.weight(1f))
        }
        Spacer(Modifier.height(SpaceXsPlus))
        Text(officialStageTrace(result), style = MaterialTheme.typography.labelSmall, color = mq.textSoft)
        if (card.errorStage != null) {
            Spacer(Modifier.height(SpaceXs))
            Text("失败阶段 ${card.errorStage}", style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
        }
        if (card.connected && result.serverName.isNotEmpty()) {
            Spacer(Modifier.height(SpaceXs))
            Text("服务端 ${result.serverName}", style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
        }
        Spacer(Modifier.height(SpaceSm))
        if (card.showEmptyTools) {
            Text("当前 Key 的 scope 下没有可见工具：0 是服务端的真实回答，不是没读到。", style = MaterialTheme.typography.bodySmall, color = mq.textSoft)
        }
        card.sections.forEach { section ->
            Spacer(Modifier.height(SpaceSm))
            Text("${section.title} · ${toolCountLabel(section.tools.size)}", style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
            section.tools.forEach { tool ->
                Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.fillMaxWidth().padding(vertical = SpaceXs)) {
                    Column(Modifier.weight(1f)) {
                        Text(tool.toolName, style = MaterialTheme.typography.bodyMedium, color = mq.text, maxLines = 2)
                        if (tool.description.isNotEmpty()) Text(tool.description, style = MaterialTheme.typography.labelSmall, color = mq.textSoft, maxLines = 2)
                    }
                    if (tool.requiredScope.isNotEmpty()) { Tag(tool.requiredScope); Spacer(Modifier.width(SpaceXsPlus)) }
                    Tag(if (tool.readOnly) "只读" else "可写", color = if (tool.readOnly) Green else Amber)
                }
                HorizontalDivider(color = mq.line)
            }
        }
        Spacer(Modifier.height(SpaceSm))
        Text(card.sessionNotice, style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
        Spacer(Modifier.height(SpaceXs))
        Text(card.disclaimer, style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
    }
}

// ---------- 网关目录（mcp.servers.list 的 catalog 段） ----------

@Composable
private fun CatalogCard(c: McpCatalogEntry, configured: Boolean, onClick: () -> Unit) {
    val mq = LocalMq.current
    MqCard(padding = 12.dp, onClick = onClick) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Icon(Icons.Rounded.Bolt, null, Modifier.size(20.dp), tint = mq.accent)
            Spacer(Modifier.width(SpaceSmPlus))
            Column(Modifier.weight(1f)) {
                Text(c.title, style = MaterialTheme.typography.titleSmall, color = mq.text)
                if (c.description.isNotEmpty()) Text(c.description, style = MaterialTheme.typography.bodySmall, color = mq.textSoft, maxLines = 2)
                Spacer(Modifier.height(SpaceXsPlus))
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Tag("档位 " + c.tier)
                    Spacer(Modifier.width(SpaceXsPlus))
                    // countBasis=unmeasured 时不能写成「0 个工具」：那是没测，不是没有。
                    Tag(if (c.toolsCount != null) toolCountLabel(c.toolsCount) else "工具数未实测（${c.countBasis}）")
                    if (configured) { Spacer(Modifier.width(SpaceXsPlus)); Tag("已配置", color = Green) }
                }
            }
            Icon(Icons.Rounded.ChevronRight, null, Modifier.size(18.dp), tint = mq.textFaint)
        }
        if (c.docsUrl.isNotEmpty()) {
            Spacer(Modifier.height(SpaceXsPlus))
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
        Column(Modifier.fillMaxWidth().padding(horizontal = SpaceXl).padding(bottom = SpaceXxl)) {
            Text(if (prefill == null) "添加 MCP 服务器" else "添加「${prefill.title}」", style = MaterialTheme.typography.headlineSmall, color = mq.text)
            Spacer(Modifier.height(SpaceXsPlus))
            Text(
                if (canAdd) "写入网关（mcp.servers.add）：保存后由桌面网关真正拉起，本页读回的状态就是网关的状态。" else "当前通道写不到网关（${rpc.phase.label()}）——现在保存只会留在本机，界面会如实标注。",
                style = MaterialTheme.typography.bodySmall, color = mq.textSoft,
            )
            Spacer(Modifier.height(SpaceMd))
            MqField(name, { name = it }, label = "名称", placeholder = "例如：filesystem", singleLine = true)
            Spacer(Modifier.height(SpaceSmPlus))
            MqField(url, { url = it }, label = "HTTP/SSE 地址", placeholder = "https://… 或 http://127.0.0.1:…", singleLine = true)
            Spacer(Modifier.height(SpaceSmPlus))
            MqField(command, { command = it }, label = "命令（stdio 才填）", placeholder = "npx", singleLine = true)
            Spacer(Modifier.height(SpaceSmPlus))
            MqField(args, { args = it }, label = "参数（空格分隔）", placeholder = "-y some-mcp", singleLine = true)
            Spacer(Modifier.height(SpaceSmPlus))
            MqField(envKeys, { envKeys = it }, label = "环境变量名（逗号分隔，值不上传）", placeholder = "API_KEY, BASE_URL", singleLine = true)
            Spacer(Modifier.height(SpaceLg))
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
            Spacer(Modifier.width(SpaceSm))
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
        Column(Modifier.fillMaxWidth().padding(horizontal = SpaceLg).padding(bottom = SpaceXxl)) {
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
            Spacer(Modifier.height(SpaceSmPlus))
            if (sheetError.isNotEmpty()) { ErrorCard(sheetError) { sheetError = "" } }
            Text("下面的允许/拒绝只写在本机（Android Keystore 密封存储）：网关侧没有对应的授权方法，所以这里不代表桌面端已生效。", style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
            Spacer(Modifier.height(SpaceSmPlus))
            if (probing) { BusyRow("正在让网关连一次这台服务器…"); Spacer(Modifier.height(SpaceSmPlus)) }
            when {
                entry == null -> EmptyState(Icons.Rounded.Terminal, "工具清单未上报", "先点「探测」让网关现在连一次，或在桌面端启动这台服务器后再回来。")
                !entry.ok -> EmptyState(Icons.Rounded.Warning, "枚举失败", entry.error.ifEmpty { "网关返回失败但没给原因。" })
                entry.tools.isEmpty() -> EmptyState(Icons.Rounded.Terminal, "这台服务器上报 0 个工具", "0 是网关的真实回答，不是没读到。")
                else -> entry.tools.forEach { t ->
                    val grant = rpc.grantOf(server, t)
                    Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.fillMaxWidth().padding(vertical = SpaceXsPlus)) {
                        Text(t, style = MaterialTheme.typography.bodyMedium, color = mq.text, modifier = Modifier.weight(1f), maxLines = 2)
                        GrantChip(grant == Grant.ALLOWED, "允许") { rpc.setGrant(server, t, if (grant == Grant.ALLOWED) Grant.UNSET else Grant.ALLOWED) }
                        Spacer(Modifier.width(SpaceXsPlus))
                        GrantChip(grant == Grant.DENIED, "拒绝", danger = true) { rpc.setGrant(server, t, if (grant == Grant.DENIED) Grant.UNSET else Grant.DENIED) }
                    }
                    HorizontalDivider(color = mq.line)
                }
            }
            Spacer(Modifier.height(SpaceLg))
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
            .padding(horizontal = SpaceSmPlus, vertical = SpaceXsPlus),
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
                Spacer(Modifier.width(SpaceSmPlus))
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
            Spacer(Modifier.height(SpaceXsPlus))
            Text(
                methodBadge(rpc.phase == RpcPhase.READY, canToggle) + if (s.filePath.isNotEmpty()) " · ${s.filePath}" else "",
                style = MaterialTheme.typography.labelSmall, color = if (canToggle && rpc.phase == RpcPhase.READY) mq.textFaint else Amber,
            )
        }
        Spacer(Modifier.height(SpaceSm))
    }
}

/** 网关不可用时技能区能做的事只有一件：把原因说清楚，并给出下一步。 */
@Composable
fun RpcBlockedState(model: AppModel, nav: Navigator, onRetry: () -> Unit) {
    val mq = LocalMq.current
    val rpc = model.rpc
    // 补救入口由契约 guidance 决定：只有凭据问题才引导重新配对；地址问题才引导改网关地址；
    // 权限不足 / 方法不开放 / 网关不可达一律不引导重新配对。
    val plan = ErrorGuidanceActions.planForBlocked(rpc.lastContractError, model.desktop.credentialPresent)
    MqCard(tone = mq.surfaceAlt, padding = 14.dp) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Icon(Icons.Rounded.Warning, null, Modifier.size(18.dp), tint = if (rpc.phase == RpcPhase.RPC_UNAUTHORIZED) Amber else Red)
            Spacer(Modifier.width(SpaceSm))
            Text("技能与 MCP 需要 RPC 通道", style = MaterialTheme.typography.titleSmall, color = mq.text)
        }
        Spacer(Modifier.height(SpaceXsPlus))
        Text(rpc.statusText.ifEmpty { rpc.phase.detail() }, style = MaterialTheme.typography.bodySmall, color = mq.textSoft)
        Spacer(Modifier.height(SpaceMd))
        ErrorActionRow(
            plan = plan,
            supported = MCP_ERROR_ENTRIES,
            onEntry = { entry ->
                when (entry) {
                    ErrorActionEntry.OPEN_PAIRING, ErrorActionEntry.OPEN_GATEWAY_ADDRESS -> nav.go(Route.Pairing)
                    else -> {}
                }
            },
        )
        Spacer(Modifier.height(SpaceSm))
        Row(horizontalArrangement = Arrangement.spacedBy(SpaceSm)) {
            GhostButton("重试", onRetry, Modifier.weight(1f), icon = Icons.Rounded.Refresh)
            GhostButton("MCP 服务器", { nav.go(Route.Mcp) }, Modifier.weight(1f), icon = Icons.Rounded.Dns)
        }
    }
}