package app.marguerite.phone.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.FilterChip
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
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
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.unit.dp
import app.marguerite.phone.CatalogSnapshotView
import app.marguerite.phone.CloudStatus
import app.marguerite.phone.CustomModel
import app.marguerite.phone.CustomModelDraft
import app.marguerite.phone.CustomModelStore
import app.marguerite.phone.EntitlementView
import app.marguerite.phone.ModelSource
import app.marguerite.phone.ModelTestResult
import app.marguerite.phone.OfficialModel
import app.marguerite.phone.OpenAiChatClient
import app.marguerite.phone.OpenAiCompatible
import app.marguerite.phone.catalogSnapshot
import app.marguerite.phone.filterOfficialModels
import app.marguerite.phone.fmtTime
import app.marguerite.phone.parseEntitlement
import kotlinx.coroutines.launch

/**
 * 官网目录 chip 的计数口径：目录不可得（未登录 / 未同步 / 无当前账户组织缓存）时**不得**写 0——
 * 0 是「网关真的回了空目录」的有信息量断言，没读到就是未知。
 */
internal fun officialCatalogChipLabel(catalog: CatalogSnapshotView?): String =
    if (catalog == null) "官网 未知（未同步）" else "官网 ${catalog.models.size}"

@Composable
fun ModelsAndEntitlementSection(
    status: CloudStatus,
    catalog: CatalogSnapshotView?,
    entitlement: EntitlementView?,
    customModels: List<CustomModel>,
    ownerUserId: String,
    store: CustomModelStore,
    busy: Boolean,
    onSyncCatalog: suspend () -> Unit,
    onSyncEntitlement: suspend () -> Unit,
    onSelectOfficial: (OfficialModel) -> Unit,
    onSelectCustom: (CustomModel) -> Unit,
    onSelectLocal: () -> Unit,
    onCheckRelay: suspend () -> ModelTestResult,
    onManageDesktop: () -> Unit,
    onNotice: (String) -> Unit,
) {
    val mq = LocalMq.current
    val scope = rememberCoroutineScope()
    var query by remember { mutableStateOf("") }
    var group by remember { mutableStateOf("official") }
    var editor by remember { mutableStateOf<CustomModel?>(null) }
    var showEditor by remember { mutableStateOf(false) }
    var testingId by remember { mutableStateOf<String?>(null) }
    var syncing by remember { mutableStateOf<String?>(null) }
    var relayCheck by remember { mutableStateOf<ModelTestResult?>(null) }
    val client = remember { OpenAiChatClient() }

    SectionLabel("模型与权益 · 官网 / 自定义 / 桌面本机"); Spacer(Modifier.height(SpaceSm))
    MqCard(tone = mq.surface) {
        Text(
            "目录 allowed 只表示当前档位展示/权益标记，不等于 relay 已配置或该模型能对话。" +
                "官网调用会另外检查 relay 开关、真实白名单、定价、预算与配额；自定义调用不消耗官网额度。",
            style = MaterialTheme.typography.bodySmall, color = mq.textSoft,
        )
        Spacer(Modifier.height(SpaceSmPlus))
        entitlement?.let { e ->
            Text(
                listOf(e.tierName.ifBlank { e.tierId.ifBlank { "档位未返回" } }, e.planCode)
                    .filter { it.isNotBlank() }.joinToString(" · "),
                style = MaterialTheme.typography.titleSmall, color = mq.text,
            )
            if (e.orgId.isNotBlank()) Text("组织 ${e.orgId}", style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
            Text(
                "当前账期/权益结束：" + (e.currentPeriodEndsAtMs?.let { fmtTime(it) } ?: "接口未返回，不猜测到期时间"),
                style = MaterialTheme.typography.bodySmall, color = mq.textSoft,
            )
            Text(if (e.features.isNotEmpty()) "功能项：${e.features.joinToString("、")}" else "接口未返回功能项", style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
        } ?: Text("权益详情尚未同步；缓存缺失时不会把未知当成无权益或零用量。", style = MaterialTheme.typography.bodySmall, color = mq.textSoft)

        catalog?.let { c ->
            Spacer(Modifier.height(SpaceSm))
            Text(
                "目录快照：${fmtTime(c.fetchedAtMs)} · 账户 ${c.accountUserId} · 组织 ${c.orgId.ifBlank { "未指定" }}" +
                    " · 档位 ${c.tierId.ifBlank { "未返回" }}；这是上次成功缓存，不是当前最新权益。",
                style = MaterialTheme.typography.labelSmall, color = mq.textFaint,
            )
        }
        Spacer(Modifier.height(SpaceSmPlus))
        Row(horizontalArrangement = Arrangement.spacedBy(SpaceSm)) {
            FilterChip(selected = group == "official", onClick = { group = "official" }, label = { Text(officialCatalogChipLabel(catalog)) })
            FilterChip(selected = group == "custom", onClick = { group = "custom" }, label = { Text("自定义 ${customModels.size}") })
            FilterChip(selected = group == "desktop", onClick = { group = "desktop" }, label = { Text("桌面/本机") })
        }
        Spacer(Modifier.height(SpaceSmPlus))
        Row(horizontalArrangement = Arrangement.spacedBy(SpaceSm)) {
            TextButton(
                enabled = !busy && syncing == null && status.identity != null,
                onClick = {
                    syncing = "catalog"
                    scope.launch {
                        onSyncCatalog()
                        syncing = null
                    }
                },
            ) { Text(if (syncing == "catalog") "同步中…" else "同步模型目录") }
            TextButton(
                enabled = !busy && syncing == null && status.identity != null,
                onClick = {
                    syncing = "entitlement"
                    scope.launch {
                        onSyncEntitlement()
                        syncing = null
                    }
                },
            ) { Text(if (syncing == "entitlement") "同步中…" else "同步权益") }
        }
        if (status.identity == null) {
            Text("登录后才能读取当前账户/组织目录；未登录仍可使用本机规则和已保存的自定义端点。", style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
        }
    }

    Spacer(Modifier.height(SpaceSmPlus))
    if (group == "official") {
        MqField(query, { query = it.take(120) }, label = "搜索名称 / ID / 能力", modifier = Modifier.testTag("model-search"))
        Spacer(Modifier.height(SpaceSm))
        val models = filterOfficialModels(catalog?.models ?: emptyList(), query)
        if (catalog == null) {
            ModelEmptyHint("没有当前账户与组织的目录快照。请联网登录后同步；不会展示其他账户的缓存。")
        } else if (models.isEmpty()) {
            ModelEmptyHint("没有匹配的已发布模型。")
        }
        models.forEach { model ->
            OfficialModelCard(
                model = model,
                onSelect = { onSelectOfficial(model) },
            )
            Spacer(Modifier.height(SpaceSm))
        }
        GhostButton(
            if (relayCheck == null) "读取官网 relay 真实就绪状态" else "relay：${relayCheck?.code}",
            {
                syncing = "relay"
                scope.launch {
                    relayCheck = onCheckRelay()
                    syncing = null
                }
            },
            Modifier.fillMaxWidth(),
            enabled = status.identity != null && syncing == null,
        )
        relayCheck?.let { result ->
            Spacer(Modifier.height(SpaceXsPlus))
            Text(result.message, style = MaterialTheme.typography.bodySmall, color = if (result.ok) Green else Amber)
            if (result.discoveredModelIds.isNotEmpty()) {
                Text("relay 白名单：${result.discoveredModelIds.joinToString("、")}", style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
            }
        }
    } else if (group == "custom") {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text("仅显示当前账户空间（$ownerUserId）的配置；Key 和请求头值只存加密区。",
                style = MaterialTheme.typography.labelSmall, color = mq.textFaint, modifier = Modifier.weight(1f))
            TextButton(onClick = { editor = null; showEditor = true }) { Text("新增") }
        }
        if (customModels.isEmpty()) ModelEmptyHint("还没有自定义 OpenAI 兼容端点。可填写 https://…/v1、模型 ID 和 API Key；本机回环 HTTP 需明确风险确认。")
        customModels.forEach { model ->
            CustomModelCard(
                model = model,
                testing = testingId == model.id,
                onSelect = { onSelectCustom(model) },
                onEdit = { editor = model; showEditor = true },
                onToggle = { store.setEnabled(model, !model.enabled) },
                onDelete = {
                    if (store.delete(model)) onNotice("已删除 ${model.displayName} 的配置与加密密钥。")
                    else onNotice(store.storageWarning.ifBlank { "删除未完整成功，请检查存储。" })
                },
                onTest = {
                    testingId = model.id
                    scope.launch {
                        val keyRead = store.apiKey(model)
                        val key = if (keyRead.status == app.marguerite.phone.SecretReadStatus.OK) keyRead.value else ""
                        val headers = store.headersFor(model)
                        val result = client.testModels(model, key, headers)
                        store.recordTest(model, result)
                        onNotice(result.message)
                        testingId = null
                    }
                },
            )
            Spacer(Modifier.height(SpaceSm))
        }
    } else {
        MqCard(tone = mq.surfaceAlt) {
            Text("桌面/本机模型", style = MaterialTheme.typography.titleSmall, color = mq.text)
            Spacer(Modifier.height(SpaceXsPlus))
            Text(
                "从桌面 models.profiles.list 读取档案。选择并发送前必须确认：手机端会调用 models.profiles.set_active，" +
                    "这会改变桌面进程的全局活动模型；对话经 chat.send 和真实终态事件回读。" +
                    "当前配对设备令牌可以驱动 /ws，但每个方法都按本机权限档位（观察者 / 协作者 / 操作者）逐个判定；" +
                    "档位不足或未授权时会显示真实原因。",
                style = MaterialTheme.typography.bodySmall, color = mq.textSoft,
            )
            Spacer(Modifier.height(SpaceSmPlus))
            GhostButton("查看桌面模型与连接状态", onManageDesktop, Modifier.fillMaxWidth())
        }
        Spacer(Modifier.height(SpaceSm))
        MqCard(tone = mq.surface) {
            Text("本机规则", style = MaterialTheme.typography.titleSmall, color = mq.text)
            Text("不联网、不调用大模型；记事、任务、提醒、证据和确定的本机回答始终可用。", style = MaterialTheme.typography.bodySmall, color = mq.textSoft)
            Spacer(Modifier.height(SpaceSm))
            PrimaryButton("在当前会话使用本机规则", onSelectLocal)
        }
    }
    store.storageWarning.takeIf { it.isNotBlank() }?.let {
        Spacer(Modifier.height(SpaceSm)); Text(it, style = MaterialTheme.typography.bodySmall, color = Amber)
    }

    if (showEditor) {
        CustomModelEditor(
            existing = editor,
            hasStoredKey = editor?.let { store.apiKey(it).status == app.marguerite.phone.SecretReadStatus.OK } == true,
            riskAcknowledged = store.riskAcknowledged(),
            onAcknowledgeRisk = store::setRiskAcknowledged,
            onDismiss = { showEditor = false },
            onSave = { draft ->
                val result = store.saveDraft(draft, ownerUserId, editor)
                result.fold(
                    onSuccess = {
                        showEditor = false
                        onNotice("已保存 ${it.displayName}；保存成功不代表连接测试通过。")
                    },
                    onFailure = { onNotice(it.message ?: "保存失败") },
                )
            },
        )
    }
}

@Composable
private fun OfficialModelCard(model: OfficialModel, onSelect: () -> Unit) {
    val mq = LocalMq.current
    MqCard(tone = if (model.allowed) mq.surface else mq.surfaceAlt, padding = 14.dp) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f)) {
                Text(model.displayName, style = MaterialTheme.typography.titleSmall, color = mq.text)
                Text(model.id, style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
            }
            StatusChip(if (model.allowed) "档位 allowed" else "已锁定", if (model.allowed) Green else Amber)
        }
        val context = model.contextLabel()
        if (context != null) Text(context, style = MaterialTheme.typography.bodySmall, color = mq.textSoft)
        if (model.capabilities.isNotEmpty()) Text("能力：${model.capabilities.joinToString("、")}", style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
        Text(model.priceLabel() ?: "价格未返回；不估算金额或积分。", style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
        Text(
            "倍率：" + (model.rateMultiplier?.toString() ?: "目录未返回，不猜测") +
                " · 锁定原因：" + (if (model.allowed) "当前 allowed=true" else model.lockReason ?: "接口未返回具体原因"),
            style = MaterialTheme.typography.labelSmall, color = mq.textFaint,
        )
        Text(
            when (model.available) {
                false -> "available=false：目录标记为不可用，不能选择发送。"
                null -> "available 未返回；是否可调用以 relay 状态与真实请求裁决为准。"
                true -> "available=true 仅是目录发布状态，不代表 relay 已放行对话。"
            },
            style = MaterialTheme.typography.labelSmall,
            color = if (model.available == false) Amber else mq.textFaint,
        )
        Spacer(Modifier.height(SpaceSm))
        Row(horizontalArrangement = Arrangement.spacedBy(SpaceSm)) {
            TextButton(onClick = onSelect, enabled = model.allowed && model.available != false && model.id.isNotBlank()) {
                Text(when {
                    model.available == false -> "目录不可用"
                    !model.allowed -> "已锁定"
                    else -> "用于当前会话"
                })
            }
        }
    }
}

@Composable
private fun CustomModelCard(
    model: CustomModel,
    testing: Boolean,
    onSelect: () -> Unit,
    onEdit: () -> Unit,
    onToggle: () -> Unit,
    onDelete: () -> Unit,
    onTest: () -> Unit,
) {
    val mq = LocalMq.current
    MqCard(tone = mq.surface, padding = 14.dp) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f)) {
                Text(model.displayName, style = MaterialTheme.typography.titleSmall, color = mq.text)
                Text("${model.modelId} · ${model.baseUrl}", style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
            }
            StatusChip(if (model.enabled) "已启用" else "已停用", if (model.enabled) Green else mq.textFaint)
        }
        model.lastTestAtMs.takeIf { it > 0 }?.let {
            Text(
                "上次测试 ${fmtTime(it)}：${if (model.lastTestOk == true) "成功" else "失败"} · ${model.lastTestDetail}",
                style = MaterialTheme.typography.labelSmall,
                color = if (model.lastTestOk == true) Green else Amber,
            )
        }
        Text("费用由你的供应商直接结算，不写入官网分类账单。", style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
        Spacer(Modifier.height(SpaceSm))
        Row(horizontalArrangement = Arrangement.spacedBy(SpaceXs)) {
            TextButton(onClick = onSelect, enabled = model.enabled) { Text("选择") }
            TextButton(onClick = onTest, enabled = !testing) { Text(if (testing) "测试中…" else "测试 /models") }
            TextButton(onClick = onEdit) { Text("编辑") }
            TextButton(onClick = onToggle) { Text(if (model.enabled) "停用" else "启用") }
            TextButton(onClick = onDelete) { Text("删除", color = Red) }
        }
    }
}

@Composable
private fun ModelEmptyHint(text: String) {
    val mq = LocalMq.current
    MqCard(tone = mq.surfaceAlt, padding = 14.dp) {
        Text(text, style = MaterialTheme.typography.bodySmall, color = mq.textSoft)
    }
}

@Composable
fun CustomModelEditor(
    existing: CustomModel?,
    hasStoredKey: Boolean,
    riskAcknowledged: Boolean,
    onAcknowledgeRisk: (Boolean) -> Unit,
    onDismiss: () -> Unit,
    onSave: (CustomModelDraft) -> Unit,
) {
    val mq = LocalMq.current
    var name by remember(existing?.id) { mutableStateOf(existing?.displayName.orEmpty()) }
    var baseUrl by remember(existing?.id) { mutableStateOf(existing?.baseUrl.orEmpty()) }
    var modelId by remember(existing?.id) { mutableStateOf(existing?.modelId.orEmpty()) }
    var apiKey by remember { mutableStateOf("") }
    var clearApiKey by remember { mutableStateOf(false) }
    var headers by remember(existing?.id) { mutableStateOf(OpenAiCompatible.headersToText(existing?.headers.orEmpty())) }
    var enabled by remember(existing?.id) { mutableStateOf(existing?.enabled ?: true) }
    var localHttpRisk by remember(existing?.id) { mutableStateOf(riskAcknowledged) }
    var error by remember { mutableStateOf("") }
    AlertDialog(
        onDismissRequest = onDismiss,
        containerColor = mq.surface,
        title = { Text(if (existing == null) "新增自定义模型" else "编辑自定义模型") },
        text = {
            Column(Modifier.fillMaxWidth().verticalScroll(rememberScrollState())) {
                Text("仅支持 OpenAI Chat Completions 兼容协议。Key 与请求头值只写 AndroidKeyStore；不回显完整 Key。",
                    style = MaterialTheme.typography.bodySmall, color = mq.textSoft)
                Spacer(Modifier.height(SpaceSm))
                OutlinedTextField(name, { name = it.take(120) }, label = { Text("显示名") }, singleLine = true)
                Spacer(Modifier.height(SpaceSm))
                OutlinedTextField(
                    baseUrl, { baseUrl = it.take(500); error = "" },
                    label = { Text("Base URL（https://…/v1）") }, singleLine = true,
                    modifier = Modifier.testTag("custom-base-url"),
                )
                Spacer(Modifier.height(SpaceSm))
                OutlinedTextField(modelId, { modelId = it.take(300) }, label = { Text("模型 ID") }, singleLine = true)
                Spacer(Modifier.height(SpaceSm))
                OutlinedTextField(
                    apiKey, { apiKey = it.take(4096) },
                    label = { Text(if (hasStoredKey) "新 API Key（留空保留）" else "API Key（本机免鉴权可留空）") },
                    singleLine = true,
                    visualTransformation = PasswordVisualTransformation(),
                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Password),
                    modifier = Modifier.testTag("custom-api-key"),
                )
                if (hasStoredKey && apiKey.isEmpty()) {
                    TextButton(onClick = { clearApiKey = !clearApiKey }) {
                        Text(if (clearApiKey) "将在保存时清除已存 Key" else "清除已存 API Key", color = Red)
                    }
                }
                Spacer(Modifier.height(SpaceSm))
                OutlinedTextField(
                    headers, { headers = it.take(8000) },
                    label = { Text("可选请求头，每行 Name: value") },
                    minLines = 2, maxLines = 5,
                )
                Row(verticalAlignment = Alignment.CenterVertically) {
                    FilterChip(selected = enabled, onClick = { enabled = !enabled }, label = { Text(if (enabled) "已启用" else "已停用") })
                    Spacer(Modifier.width(SpaceSm))
                    FilterChip(selected = localHttpRisk, onClick = {
                        localHttpRisk = !localHttpRisk
                        onAcknowledgeRisk(localHttpRisk)
                    }, label = { Text("确认本机 HTTP 风险") })
                }
                if (error.isNotBlank()) Text(error, color = Red, style = MaterialTheme.typography.bodySmall)
            }
        },
        confirmButton = {
            TextButton(onClick = {
                try {
                    OpenAiCompatible.parseHeaders(headers)
                    if (baseUrl.startsWith("http://") && !localHttpRisk) {
                        error = "本机回环 HTTP 也需要明确勾选风险确认；公网 HTTP 一律拒绝。"
                        return@TextButton
                    }
                    onSave(CustomModelDraft(
                        id = existing?.id,
                        displayName = name,
                        baseUrl = baseUrl,
                        modelId = modelId,
                        apiKey = apiKey,
                        apiKeyConfigured = hasStoredKey,
                        clearApiKey = clearApiKey && apiKey.isEmpty(),
                        enabled = enabled,
                        headersText = headers,
                    ))
                } catch (e: app.marguerite.phone.ModelClientError) {
                    error = e.safeMessage
                }
            }) { Text("保存") }
        },
        dismissButton = { TextButton(onClick = onDismiss) { Text("取消") } },
    )
}
