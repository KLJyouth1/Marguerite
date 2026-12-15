package app.marguerite.phone.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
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
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Add
import androidx.compose.material.icons.rounded.Delete
import androidx.compose.material.icons.rounded.Link
import androidx.compose.material.icons.rounded.Science
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilterChip
import androidx.compose.material3.FilterChipDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import app.marguerite.phone.AppModel
import app.marguerite.phone.Evidence
import app.marguerite.phone.EvidenceKinds
import app.marguerite.phone.Trust
import app.marguerite.phone.fmtTime
import app.marguerite.phone.newId
import app.marguerite.phone.now

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun EvidenceScreen(model: AppModel, nav: Navigator) {
    val mq = LocalMq.current
    val context = LocalContext.current
    var filter by remember { mutableStateOf("全部") }
    var adding by remember { mutableStateOf(false) }
    var open by remember { mutableStateOf<Evidence?>(null) }
    val list = model.evidence.filter { filter == "全部" || it.trust == filter }.sortedBy { Trust.all.indexOf(it.trust) }
    Column(Modifier.fillMaxSize()) {
        TopBar("证据", trailing = { IconButton(onClick = { adding = true }) { Icon(Icons.Rounded.Add, "添加证据", tint = mq.accent) } })
        Row(Modifier.fillMaxWidth().padding(horizontal = 20.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            listOf("全部").forEach { f -> FilterChip(selected = filter == f, onClick = { filter = f }, label = { Text("全部 ${model.evidence.size}", style = MaterialTheme.typography.labelMedium) }, colors = FilterChipDefaults.filterChipColors(containerColor = mq.surface, labelColor = mq.textSoft, selectedContainerColor = mq.accent, selectedLabelColor = mq.onAccent)) }
        }
        Row(Modifier.fillMaxWidth().padding(horizontal = 20.dp, vertical = 6.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Trust.all.forEach { f ->
                val n = model.evidence.count { it.trust == f }
                FilterChip(selected = filter == f, onClick = { filter = f }, label = { Text("$f $n", style = MaterialTheme.typography.labelMedium) },
                    colors = FilterChipDefaults.filterChipColors(containerColor = mq.surface, labelColor = trustColor(f), selectedContainerColor = trustColor(f).copy(alpha = 0.25f), selectedLabelColor = trustColor(f)))
            }
        }
        val pending = model.evidence.filter { it.trust == Trust.CHECK }
        if (pending.isNotEmpty()) VerifyInbox(pending, onDecide = { e, trust -> model.updateEvidence(e.copy(trust = trust)) }, onOpen = { open = it })
        if (list.isEmpty()) EmptyState(Icons.Rounded.Science, if (model.evidence.isEmpty()) "证据库是空的" else "没有「$filter」的证据", "每条结论都该能翻回原文。把来源、快照和结论一起放进来。", Modifier.padding(top = 40.dp), action = { GhostButton("添加证据", { adding = true }, icon = Icons.Rounded.Add) })
        else LazyColumn(Modifier.fillMaxSize(), contentPadding = androidx.compose.foundation.layout.PaddingValues(start = 20.dp, end = 20.dp, top = 6.dp, bottom = 24.dp)) {
            items(list, key = { it.id }) { e ->
                MqCard(onClick = { open = e }, padding = 14.dp) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Tag(e.kind, color = mq.accent); Spacer(Modifier.weight(1f)); StatusChip(e.trust, trustColor(e.trust))
                    }
                    Spacer(Modifier.height(8.dp))
                    Text(e.title, style = MaterialTheme.typography.titleSmall, color = mq.text, maxLines = 2)
                    if (e.note.isNotBlank()) { Spacer(Modifier.height(4.dp)); Text(e.note, style = MaterialTheme.typography.bodySmall, color = mq.textSoft, maxLines = 2) }
                    Spacer(Modifier.height(6.dp))
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        if (e.url.isNotBlank()) { Icon(Icons.Rounded.Link, null, Modifier.size(13.dp), tint = mq.textFaint); Spacer(Modifier.width(4.dp)); Text(hostOf(e.url), style = MaterialTheme.typography.labelSmall, color = mq.textFaint, maxLines = 1, modifier = Modifier.weight(1f, fill = false)); Spacer(Modifier.width(10.dp)) }
                        Text(fmtTime(e.created, "MM月dd日 HH:mm"), style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
                    }
                }
                Spacer(Modifier.height(8.dp))
            }
        }
    }
    if (adding) EvidenceEditorSheet(model, null) { adding = false }
    open?.let { e -> EvidenceEditorSheet(model, e, onDelete = { model.removeEvidence(e.id); open = null }) { open = null } }
}

fun hostOf(url: String): String = try { android.net.Uri.parse(url).host ?: url.take(30) } catch (e: Exception) { url.take(30) }

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun EvidenceEditorSheet(model: AppModel, existing: Evidence?, onDelete: (() -> Unit)? = null, onDismiss: () -> Unit) {
    val mq = LocalMq.current
    val context = LocalContext.current
    var title by remember { mutableStateOf(existing?.title ?: "") }
    var url by remember { mutableStateOf(existing?.url ?: "") }
    var kind by remember { mutableStateOf(existing?.kind ?: "网页") }
    var trust by remember { mutableStateOf(existing?.trust ?: Trust.CHECK) }
    var note by remember { mutableStateOf(existing?.note ?: "") }
    var confirm by remember { mutableStateOf(false) }
    ModalBottomSheet(onDismissRequest = onDismiss, sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true), containerColor = mq.surface) {
        Column(Modifier.fillMaxWidth().verticalScroll(rememberScrollState()).padding(horizontal = 24.dp).padding(bottom = 40.dp)) {
            Text(if (existing == null) "添加证据" else "证据详情", style = MaterialTheme.typography.headlineSmall, color = mq.text)
            Spacer(Modifier.height(16.dp))
            MqField(title, { title = it }, label = "标题", placeholder = "这条来源说明了什么")
            Spacer(Modifier.height(10.dp))
            MqField(url, { url = it }, label = "链接（可选）", placeholder = "https://…")
            if (existing != null && url.isNotBlank()) { Spacer(Modifier.height(8.dp)); GhostButton("打开原文", { try { context.startActivity(android.content.Intent(android.content.Intent.ACTION_VIEW, android.net.Uri.parse(url))) } catch (e: Exception) { } }, Modifier.fillMaxWidth(), icon = Icons.Rounded.Link) }
            Spacer(Modifier.height(14.dp))
            Text("类型", style = MaterialTheme.typography.labelSmall, color = mq.textFaint); Spacer(Modifier.height(6.dp))
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.horizontalScrollRow()) { EvidenceKinds.forEach { k -> FilterChip(selected = kind == k, onClick = { kind = k }, label = { Text(k, style = MaterialTheme.typography.labelMedium) }, colors = chipColors(mq)) } }
            Spacer(Modifier.height(14.dp))
            Text("可信度", style = MaterialTheme.typography.labelSmall, color = mq.textFaint); Spacer(Modifier.height(6.dp))
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.horizontalScrollRow()) { Trust.all.forEach { k -> FilterChip(selected = trust == k, onClick = { trust = k }, label = { Text(k, style = MaterialTheme.typography.labelMedium) }, colors = FilterChipDefaults.filterChipColors(containerColor = mq.surfaceAlt, labelColor = trustColor(k), selectedContainerColor = trustColor(k).copy(alpha = 0.25f), selectedLabelColor = trustColor(k))) } }
            Spacer(Modifier.height(14.dp))
            MqField(note, { note = it }, label = "备注 / 摘录 / 结论", placeholder = "这段来源支持哪条结论，页码或段落", singleLine = false, minLines = 3, maxLines = 8)
            Spacer(Modifier.height(18.dp))
            PrimaryButton("保存", {
                val e = (existing ?: Evidence(newId(), "", "", kind, trust, "", now())).copy(title = title.trim(), url = url.trim(), kind = kind, trust = trust, note = note.trim())
                if (existing == null) model.addEvidence(e) else model.updateEvidence(e)
                onDismiss()
            }, enabled = title.isNotBlank())
            if (onDelete != null) { Spacer(Modifier.height(10.dp)); GhostButton("删除证据", { confirm = true }, Modifier.fillMaxWidth(), icon = Icons.Rounded.Delete, color = Red) }
        }
    }
    if (confirm) ConfirmDialog("删除证据", "「${existing?.title}」会从证据库移除，无法恢复。", onConfirm = { onDelete?.invoke() }, onDismiss = { confirm = false })
}

@Composable
fun chipColors(mq: Mq) = FilterChipDefaults.filterChipColors(containerColor = mq.surfaceAlt, labelColor = mq.textSoft, selectedContainerColor = mq.accent, selectedLabelColor = mq.onAccent)

@Composable
fun Modifier.horizontalScrollRow(): Modifier = this.fillMaxWidth().horizontalScroll(rememberScrollState())


@Composable
fun EvidenceCardSmall(e: Evidence) { Tag(e.kind); Spacer(Modifier.width(6.dp)); Text(e.title, style = MaterialTheme.typography.bodySmall, color = LocalMq.current.text) }

/** 核验收件箱：Strike 橙只给待核验，这里就是它的家。一条两下：核实 / 存疑，都不丢。 */
@Composable
fun VerifyInbox(pending: List<Evidence>, onDecide: (Evidence, String) -> Unit, onOpen: (Evidence) -> Unit) {
    val mq = LocalMq.current
    MqCard(tone = mq.surfaceAlt) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Box(Modifier.size(8.dp).background(Strike, CircleShape)); Spacer(Modifier.width(8.dp))
            Text("核验收件箱 · ${pending.size}", style = MaterialTheme.typography.titleSmall, color = mq.text)
            Spacer(Modifier.weight(1f))
            Text("核过才算数", style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
        }
        Spacer(Modifier.height(4.dp))
        Text("每条结论都要翻回原文看一眼。核实的进「已核验」，拿不准的进「存疑」，都不丢。", style = MaterialTheme.typography.bodySmall, color = mq.textSoft)
        pending.take(3).forEach { e ->
            Spacer(Modifier.height(10.dp))
            Row(
                Modifier.fillMaxWidth().clip(RoundedCornerShape(CornerTile)).background(mq.surface).clickableNoRipple { onOpen(e) }.padding(horizontal = 12.dp, vertical = 8.dp),
                verticalAlignment = Alignment.CenterVertically
            ) {
                Column(Modifier.weight(1f)) {
                    Text(e.title, style = MaterialTheme.typography.bodyMedium, color = mq.text, maxLines = 1)
                    Text(listOf(e.kind, hostOf(e.url)).filter { it.isNotBlank() }.joinToString(" · "), style = MaterialTheme.typography.labelSmall, color = mq.textFaint, maxLines = 1)
                }
                Spacer(Modifier.width(8.dp))
                Text("存疑", style = MaterialTheme.typography.labelSmall, color = Amber, modifier = Modifier.clip(RoundedCornerShape(50)).background(Amber.copy(alpha = 0.14f)).clickableNoRipple { onDecide(e, Trust.LOW) }.padding(horizontal = 10.dp, vertical = 6.dp))
                Spacer(Modifier.width(6.dp))
                Text("核实", style = MaterialTheme.typography.labelSmall, color = Green, modifier = Modifier.clip(RoundedCornerShape(50)).background(Green.copy(alpha = 0.14f)).clickableNoRipple { onDecide(e, Trust.HIGH) }.padding(horizontal = 10.dp, vertical = 6.dp))
            }
        }
        if (pending.size > 3) {
            Spacer(Modifier.height(8.dp))
            Text("还有 ${pending.size - 3} 条，按「待核验」筛选看全部", style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
        }
    }
    Spacer(Modifier.height(12.dp))
}
