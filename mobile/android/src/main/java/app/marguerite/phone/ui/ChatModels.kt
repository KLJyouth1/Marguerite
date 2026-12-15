package app.marguerite.phone.ui

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.FilterChip
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import app.marguerite.phone.AppModel
import app.marguerite.phone.CatalogSnapshotView
import app.marguerite.phone.DesktopModel
import app.marguerite.phone.ModelSelection
import app.marguerite.phone.ModelSource
import app.marguerite.phone.catalogSnapshot
import app.marguerite.phone.currentOwnerUserId
import kotlinx.coroutines.launch

@Composable
fun ChatModelPickerDialog(
    model: AppModel,
    sessionId: String,
    onDismiss: () -> Unit,
    onOpenAccountModels: () -> Unit,
) {
    val mq = LocalMq.current
    val scope = rememberCoroutineScope()
    val owner = currentOwnerUserId(model)
    val identity = model.cloud.currentIdentity()
    val cloudStatus = model.cloud.status.value
    val catalog: CatalogSnapshotView? = catalogSnapshot(
        cloudStatus.catalog, identity?.userId.orEmpty(), identity?.selectedOrgId.orEmpty(), cloudStatus.entitlement,
    )
    var desktopModels by remember { mutableStateOf<List<DesktopModel>>(emptyList()) }
    var desktopError by remember { mutableStateOf("") }
    var loadingDesktop by remember { mutableStateOf(false) }
    var pendingDesktop by remember { mutableStateOf<DesktopModel?>(null) }
    val current = model.sessions.firstOrNull { it.id == sessionId }?.modelSelection ?: ModelSelection()

    fun choose(selection: ModelSelection) {
        model.setSessionModel(sessionId, selection)
        onDismiss()
    }

    AlertDialog(
        onDismissRequest = onDismiss,
        containerColor = mq.surface,
        title = { Text("当前会话模型") },
        text = {
            Column(Modifier.fillMaxWidth().verticalScroll(rememberScrollState())) {
                Text(
                    "当前：${current.source.label}" + if (current.modelId.isNotBlank()) " · ${current.modelId}" else "",
                    style = MaterialTheme.typography.bodySmall, color = mq.textSoft,
                )
                Spacer(Modifier.height(SpaceSmPlus))
                Text("本机", style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
                ModelChoiceRow(
                    title = "本机规则",
                    subtitle = "确定性的记事/任务/证据回答；不冒充大模型",
                    selected = current.source == ModelSource.LOCAL_RULE,
                    onClick = { choose(ModelSelection()) },
                )
                Spacer(Modifier.height(SpaceSm))
                Text("官网权益目录（allowed 不等于可调用）", style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
                if (catalog == null) {
                    Text("无当前账户/组织缓存；请到账户页同步。", style = MaterialTheme.typography.bodySmall, color = mq.textSoft)
                } else {
                    catalog.models.filter { it.allowed && it.available != false }.take(12).forEach { item ->
                        ModelChoiceRow(
                            title = item.displayName,
                            subtitle = "${item.id} · ${item.contextLabel() ?: "上下文未返回"} · 发送前检查 relay",
                            selected = current.source == ModelSource.OFFICIAL && current.modelId == item.id,
                            onClick = {
                                choose(ModelSelection(ModelSource.OFFICIAL, item.id, displayName = item.displayName))
                            },
                        )
                    }
                    if (catalog.models.none { it.allowed && it.available != false }) {
                        Text("目录没有 allowed=true 且未标记 available=false 的模型；锁定项请到账户页查看真实原因。",
                            style = MaterialTheme.typography.bodySmall, color = Amber)
                    }
                }
                Spacer(Modifier.height(SpaceSm))
                Text("自定义 OpenAI 兼容端点", style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
                val customs = model.customModels.modelsForUser(owner).filter { it.enabled }
                if (customs.isEmpty()) Text("当前账户空间尚无已启用自定义模型；可在账户页新增。", style = MaterialTheme.typography.bodySmall, color = mq.textSoft)
                customs.forEach { item ->
                    ModelChoiceRow(
                        title = item.displayName,
                        subtitle = "${item.modelId} · 供应商直接计费",
                        selected = current.source == ModelSource.CUSTOM && current.customId == item.id,
                        onClick = {
                            choose(ModelSelection(ModelSource.CUSTOM, item.modelId, item.id, item.displayName))
                        },
                    )
                }
                Spacer(Modifier.height(SpaceSm))
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Text("桌面模型", style = MaterialTheme.typography.labelSmall, color = mq.textFaint, modifier = Modifier.weight(1f))
                    TextButton(
                        enabled = !loadingDesktop,
                        onClick = {
                            loadingDesktop = true
                            scope.launch {
                                val bridge = app.marguerite.phone.DesktopChatBridge(model.rpc)
                                bridge.listModels().fold(
                                    onSuccess = { desktopModels = it; desktopError = "" },
                                    onFailure = { desktopError = it.message ?: "桌面模型读取失败" },
                                )
                                loadingDesktop = false
                            }
                        },
                    ) { Text(if (loadingDesktop) "读取中…" else "读取桌面档案") }
                }
                if (desktopError.isNotBlank()) Text(desktopError, style = MaterialTheme.typography.bodySmall, color = Amber)
                desktopModels.forEach { item ->
                    ModelChoiceRow(
                        title = item.label + if (item.active) "（桌面当前活动）" else "",
                        subtitle = "${item.provider} · ${item.modelId} · 选择会切换桌面活动模型",
                        selected = current.source == ModelSource.DESKTOP && current.customId == item.id,
                        onClick = { pendingDesktop = item },
                    )
                }
                Spacer(Modifier.height(SpaceSmPlus))
                TextButton(onClick = { onDismiss(); onOpenAccountModels() }) { Text("管理权益、自定义端点与诊断") }
            }
        },
        confirmButton = { TextButton(onClick = onDismiss) { Text("关闭") } },
    )

    pendingDesktop?.let { item ->
        AlertDialog(
            onDismissRequest = { pendingDesktop = null },
            containerColor = mq.surface,
            title = { Text("切换桌面活动模型？") },
            text = {
                Text(
                    "手机端将调用 models.profiles.set_active 把桌面全局活动档案切换为 ${item.label}（${item.modelId}），" +
                        "可能影响桌面正在进行的工作。对话通过真实 chat.send 执行；若未取得终态，会显示“结果未确认”，不会伪造回复。",
                    color = mq.textSoft,
                )
            },
            confirmButton = {
                TextButton(onClick = {
                    choose(ModelSelection(
                        source = ModelSource.DESKTOP,
                        modelId = item.modelId,
                        customId = item.id,
                        displayName = item.label,
                        acknowledgeDesktopSwitch = true,
                    ))
                    pendingDesktop = null
                }) { Text("确认切换并选择") }
            },
            dismissButton = { TextButton(onClick = { pendingDesktop = null }) { Text("取消") } },
        )
    }
}

@Composable
private fun ModelChoiceRow(title: String, subtitle: String, selected: Boolean, onClick: () -> Unit) {
    val mq = LocalMq.current
    Row(
        Modifier.fillMaxWidth().padding(vertical = SpaceXs),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        FilterChip(selected = selected, onClick = onClick, label = { Text(title) })
        Spacer(Modifier.padding(horizontal = SpaceXs))
        Text(subtitle, style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
    }
}
