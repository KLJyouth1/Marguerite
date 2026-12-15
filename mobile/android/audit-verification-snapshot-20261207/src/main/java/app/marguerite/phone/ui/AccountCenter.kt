package app.marguerite.phone.ui

import androidx.compose.foundation.layout.Arrangement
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
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.OpenInNew
import androidx.compose.material.icons.rounded.Visibility
import androidx.compose.material.icons.rounded.VisibilityOff
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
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
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.unit.dp
import app.marguerite.phone.CloudFailure
import app.marguerite.phone.CloudStatus
import app.marguerite.phone.fmtTime
import kotlinx.coroutines.launch

data class LegacyDeviceUi(
    val authorized: Boolean = false,
    val hasAccess: Boolean = false,
    val userCode: String = "",
    val deadline: Long = 0L,
    val busy: Boolean = false,
    val message: String = "",
)

@Composable
fun cloudToneColor(tone: CloudTone) = when (tone) {
    CloudTone.OK -> Green
    CloudTone.WARN -> Amber
    CloudTone.OFF -> Red
    CloudTone.BUSY -> LocalMq.current.accent
    CloudTone.NEUTRAL -> LocalMq.current.textFaint
}

@Composable
fun CloudStatusChip(status: CloudStatus) {
    val copy = cloudStatusCopy(status)
    StatusChip(copy.badge, cloudToneColor(copy.tone))
}

@Composable
fun AccountCenterContent(
    status: CloudStatus,
    legacy: LegacyDeviceUi,
    desktopPaired: Boolean,
    desktopNeedsReauth: Boolean,
    desktopLastSyncMs: Long,
    desktopNotice: String,
    site: String,
    onLogin: suspend (email: String, password: String) -> Boolean,
    onLogout: suspend () -> Unit,
    onRefreshEntitlement: suspend () -> Unit,
    onRefreshSession: suspend () -> Unit,
    onRepair: () -> Unit,
    onSelectOrg: (String) -> Unit,
    onLegacyStart: suspend () -> Unit,
    onLegacyPoll: suspend () -> Unit,
    onLegacyRefresh: suspend () -> Unit,
    onLegacyForget: () -> Unit,
    onOpenWebsite: (String) -> Unit,
    onOpenPairing: () -> Unit,
    modelsSection: (@Composable () -> Unit)? = null,
) {
    val mq = LocalMq.current
    val scope = rememberCoroutineScope()
    val copy = cloudStatusCopy(status)
    val desktop = desktopStatusCopy(desktopPaired, desktopNeedsReauth, desktopLastSyncMs, desktopNotice)
    var email by remember(status.identity?.userId) { mutableStateOf(status.identity?.email.orEmpty()) }
    // Password intentionally uses remember, not rememberSaveable: it must not be
    // copied into the Android saved-instance-state bundle or ordinary prefs.
    var password by remember { mutableStateOf("") }
    var passwordVisible by remember { mutableStateOf(false) }
    var action by remember { mutableStateOf<String?>(null) }
    var confirmLogout by remember { mutableStateOf(false) }
    var keepLoginFormAfterFailure by remember { mutableStateOf(false) }
    val busy = action != null || status.phase == app.marguerite.phone.CloudPhase.AUTHENTICATING ||
        status.phase == app.marguerite.phone.CloudPhase.REFRESHING
    val loginBusy = action == "login" || status.phase == app.marguerite.phone.CloudPhase.AUTHENTICATING

    fun runAction(name: String, block: suspend () -> Unit) {
        if (action != null) return
        action = name
        scope.launch {
            try {
                block()
            } finally {
                action = null
            }
        }
    }

    fun submitLogin() {
        if (email.isBlank() || password.isEmpty() || busy) return
        runAction("login") {
            val ok = onLogin(email.trim(), password)
            if (ok) {
                password = ""
                keepLoginFormAfterFailure = false
            } else {
                keepLoginFormAfterFailure = true
            }
        }
    }

    Column(
        Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(horizontal = 20.dp),
    ) {
        Spacer(Modifier.height(10.dp))
        Text(
            "登录官网后可读取真实权益与模型目录；不登录也能使用本机工作台。云端失效不会阻断本地会话、任务、记忆、证据、草稿和设置。",
            style = MaterialTheme.typography.bodySmall, color = mq.textSoft,
        )
        Spacer(Modifier.height(16.dp))

        SectionLabel("官网移动账户"); Spacer(Modifier.height(8.dp))
        MqCard(tone = mq.surfaceAlt) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                StatusChip(copy.badge, cloudToneColor(copy.tone))
                Spacer(Modifier.weight(1f))
                if (loginBusy) {
                    CircularProgressIndicator(
                        Modifier.size(18.dp).testTag("login-progress"),
                        strokeWidth = 2.dp,
                        color = mq.accent,
                    )
                    Spacer(Modifier.width(8.dp))
                    Text("正在登录…", style = MaterialTheme.typography.labelSmall, color = mq.textSoft)
                }
            }
            Spacer(Modifier.height(12.dp))
            Text(copy.title, style = MaterialTheme.typography.titleMedium, color = mq.text)
            if (status.identity != null) {
                Spacer(Modifier.height(6.dp))
                Text(
                    listOf(status.identity.displayName, status.identity.email)
                        .filter { it.isNotBlank() }.joinToString(" · "),
                    style = MaterialTheme.typography.bodySmall, color = mq.textSoft,
                )
                Text(
                    "用户 ${status.identity.userId}" +
                        if (status.identity.selectedOrgId.isNotBlank()) " · 当前组织 ${status.identity.selectedOrgId}" else "",
                    style = MaterialTheme.typography.labelSmall, color = mq.textFaint,
                )
            }
            Spacer(Modifier.height(8.dp))
            Text(copy.detail, style = MaterialTheme.typography.bodySmall, color = mq.textSoft)

            if (status.identity?.memberships?.isNotEmpty() == true) {
                Spacer(Modifier.height(10.dp))
                Text("组织（切换后重新读取该组织缓存）", style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
                Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    status.identity.memberships.forEach { org ->
                        FilterChip(
                            selected = org.orgId == status.identity.selectedOrgId,
                            onClick = { onSelectOrg(org.orgId) },
                            enabled = !busy,
                            label = {
                                Text(
                                    listOf(org.orgName.ifBlank { org.orgId }, org.role)
                                        .filter { it.isNotBlank() }.joinToString(" · "),
                                )
                            },
                        )
                    }
                }
            }

            status.entitlement?.let { snapshot ->
                Spacer(Modifier.height(10.dp))
                Text(
                    "上次成功权益快照：${fmtTime(snapshot.fetchedAtMs)} · 仅作离线缓存，不代表当前最新权益。",
                    style = MaterialTheme.typography.labelSmall, color = mq.textFaint,
                )
            }
            if (copy.pendingLocalChanges > 0) {
                Spacer(Modifier.height(6.dp))
                Text(
                    "有 ${copy.pendingLocalChanges} 项本机修改尚未取得真实云同步回执；它们仍保留在本机，不能视为已同步。",
                    style = MaterialTheme.typography.bodySmall, color = Amber,
                )
            }

            if (copy.showLoginForm || keepLoginFormAfterFailure) {
                Spacer(Modifier.height(16.dp))
                OutlinedTextField(
                    value = email,
                    onValueChange = { email = it.take(254) },
                    modifier = Modifier.fillMaxWidth().testTag("account-email"),
                    label = { Text("邮箱") },
                    placeholder = { Text("you@example.com") },
                    singleLine = true,
                    enabled = !loginBusy,
                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Email, imeAction = ImeAction.Next),
                    shape = androidx.compose.foundation.shape.RoundedCornerShape(CornerControl),
                    colors = accountFieldColors(),
                )
                Spacer(Modifier.height(10.dp))
                OutlinedTextField(
                    value = password,
                    onValueChange = { password = it.take(1024) },
                    modifier = Modifier.fillMaxWidth().testTag("account-password"),
                    label = { Text("密码") },
                    singleLine = true,
                    enabled = !loginBusy,
                    visualTransformation = if (passwordVisible) VisualTransformation.None else PasswordVisualTransformation(),
                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Password, imeAction = ImeAction.Done),
                    keyboardActions = KeyboardActions(onDone = { submitLogin() }),
                    trailingIcon = {
                        IconButton(onClick = { passwordVisible = !passwordVisible }) {
                            Icon(
                                if (passwordVisible) Icons.Rounded.VisibilityOff else Icons.Rounded.Visibility,
                                contentDescription = if (passwordVisible) "隐藏密码" else "显示密码",
                            )
                        }
                    },
                    shape = androidx.compose.foundation.shape.RoundedCornerShape(CornerControl),
                    colors = accountFieldColors(),
                )
                Spacer(Modifier.height(12.dp))
                PrimaryButton(
                    when {
                        loginBusy -> "正在登录…"
                        status.needsReconnect -> "重新登录官网"
                        status.failure != CloudFailure.NONE -> "重试登录"
                        else -> "登录官网"
                    },
                    onClick = ::submitLogin,
                    modifier = Modifier.testTag("login-submit"),
                    enabled = email.isNotBlank() && password.isNotEmpty() && !loginBusy,
                )
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    TextButton(onClick = { onOpenWebsite("$site/account/?mode=register") }) {
                        Text("注册新账户")
                    }
                    TextButton(onClick = { onOpenWebsite("$site/account/") }) {
                        Text("忘记密码（官网）")
                    }
                }
                if (copy.showEmailVerificationHelp) {
                    GhostButton(
                        "打开官网完成邮箱验证",
                        { onOpenWebsite("$site/account/") },
                        Modifier.fillMaxWidth(),
                        icon = Icons.AutoMirrored.Rounded.OpenInNew,
                    )
                    Spacer(Modifier.height(8.dp))
                    Text(
                        "验证邮件中的一次性链接才会完成验证；本应用不会把登录失败当成已验证。验证后可返回重试。",
                        style = MaterialTheme.typography.labelSmall, color = mq.textFaint,
                    )
                }
            } else {
                Spacer(Modifier.height(14.dp))
                PrimaryButton(
                    if (status.failure != CloudFailure.NONE) "重试并刷新权益" else "刷新官网权益",
                    { runAction("entitlement", onRefreshEntitlement) },
                    modifier = Modifier.testTag("refresh-entitlement"),
                    enabled = !busy && copy.canRefresh,
                )
                Spacer(Modifier.height(10.dp))
                GhostButton(
                    "刷新云端会话",
                    { runAction("session", onRefreshSession) },
                    Modifier.fillMaxWidth().testTag("refresh-session"),
                    enabled = !busy && copy.canRefresh,
                )
                Spacer(Modifier.height(10.dp))
                GhostButton(
                    "切换账户 / 重新登录",
                    { keepLoginFormAfterFailure = true },
                    Modifier.fillMaxWidth(),
                    enabled = !busy,
                )
                Spacer(Modifier.height(10.dp))
                GhostButton(
                    "在官网管理账户与登录会话",
                    { onOpenWebsite("$site/account/") },
                    Modifier.fillMaxWidth(),
                    icon = Icons.AutoMirrored.Rounded.OpenInNew,
                )
            }

            if (copy.canRepair) {
                Spacer(Modifier.height(10.dp))
                GhostButton("修复云端登录", onRepair, Modifier.fillMaxWidth(), color = Amber)
            }
            if (status.identity != null || status.phase != app.marguerite.phone.CloudPhase.LOCAL_ONLY) {
                Spacer(Modifier.height(10.dp))
                GhostButton(
                    if (action == "logout") "正在退出…" else "退出并撤销当前官网会话",
                    { confirmLogout = true },
                    Modifier.fillMaxWidth(),
                    color = Red,
                )
            }
            Spacer(Modifier.height(10.dp))
            Text(
                "密码仅用于向固定官网 $site 发起本次登录；不会写入本地偏好或日志。access/refresh 由 AndroidKeyStore 加密保存。",
                style = MaterialTheme.typography.labelSmall, color = mq.textFaint,
            )
        }

        if (modelsSection != null) {
            Spacer(Modifier.height(20.dp))
            modelsSection()
        }

        Spacer(Modifier.height(20.dp))
        SectionLabel("官网设备授权 · 旧流程迁移备选"); Spacer(Modifier.height(8.dp))
        MqCard(tone = mq.surface) {
            Text(
                "这是历史 activation/设备码授权，和上方移动邮箱会话是两套凭据。清除它不会退出移动登录；移动登录也不会自动把旧设备令牌当成 Bearer access token。",
                style = MaterialTheme.typography.bodySmall, color = mq.textSoft,
            )
            if (legacy.authorized && !legacy.hasAccess) {
                if (legacy.userCode.isNotBlank()) {
                    Spacer(Modifier.height(12.dp))
                    Text(legacy.userCode, style = MaterialTheme.typography.headlineMedium, color = mq.accent)
                    Text("有效期至 ${fmtTime(legacy.deadline)}", style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
                }
                Spacer(Modifier.height(12.dp))
                PrimaryButton(
                    "在官网批准此设备（用户主动打开）",
                    { onOpenWebsite("$site/account/?device=" + android.net.Uri.encode(legacy.userCode)) },
                    enabled = legacy.userCode.isNotBlank(),
                    icon = Icons.AutoMirrored.Rounded.OpenInNew,
                )
                Spacer(Modifier.height(8.dp))
                GhostButton(
                    "已批准，领取旧设备权益",
                    { runAction("legacy-poll", onLegacyPoll) },
                    Modifier.fillMaxWidth(),
                    enabled = !busy && !legacy.busy,
                )
            } else if (legacy.hasAccess) {
                Spacer(Modifier.height(12.dp))
                StatusChip("旧设备授权仍保留", Amber)
                if (legacy.message.isNotBlank()) {
                    Spacer(Modifier.height(8.dp))
                    Text(legacy.message, style = MaterialTheme.typography.bodySmall, color = mq.textSoft)
                }
                Spacer(Modifier.height(10.dp))
                GhostButton(
                    "刷新旧设备权益",
                    { runAction("legacy-refresh", onLegacyRefresh) },
                    Modifier.fillMaxWidth(),
                    enabled = !busy && !legacy.busy,
                )
            } else {
                Spacer(Modifier.height(12.dp))
                GhostButton(
                    "申请旧设备码授权",
                    { runAction("legacy-start", onLegacyStart) },
                    Modifier.fillMaxWidth(),
                    enabled = !busy && !legacy.busy,
                )
            }
            if (legacy.message.isNotBlank() && !legacy.hasAccess) {
                Spacer(Modifier.height(8.dp))
                Text(legacy.message, style = MaterialTheme.typography.bodySmall, color = Strike)
            }
            if (legacy.authorized) {
                Spacer(Modifier.height(8.dp))
                TextButton(onClick = onLegacyForget, enabled = !busy) {
                    Text("清除旧设备授权记录", color = Red)
                }
            }
        }

        Spacer(Modifier.height(20.dp))
        SectionLabel("桌面网关配对"); Spacer(Modifier.height(8.dp))
        MqCard(tone = mq.surface) {
            StatusChip(desktop.badge, cloudToneColor(desktop.tone))
            Spacer(Modifier.height(10.dp))
            Text(desktop.title, style = MaterialTheme.typography.titleSmall, color = mq.text)
            Spacer(Modifier.height(4.dp))
            Text(desktop.detail, style = MaterialTheme.typography.bodySmall, color = mq.textSoft)
            Spacer(Modifier.height(12.dp))
            GhostButton("管理桌面配对与撤销", onOpenPairing, Modifier.fillMaxWidth())
        }

        Spacer(Modifier.height(24.dp))
        Text(
            "同步边界：权益刷新只更新官网快照，不代表会话、任务或记忆已云同步。当前版本没有业务数据云同步成功回执时，会明确保留“未同步/待确认”状态。",
            style = MaterialTheme.typography.labelSmall, color = mq.textFaint,
        )
        Spacer(Modifier.height(32.dp))
    }

    if (confirmLogout) {
        AlertDialog(
            onDismissRequest = { if (!busy) confirmLogout = false },
            containerColor = mq.surface,
            title = { Text("退出官网云端账户？") },
            text = {
                Text(
                    "将清除本机移动 access/refresh 凭据并请求官网撤销当前会话。桌面配对、旧设备授权和本地会话/任务/记忆均不会因此删除；官网不可达时撤销可能未确认。",
                    color = mq.textSoft,
                )
            },
            confirmButton = {
                TextButton(onClick = {
                    confirmLogout = false
                    keepLoginFormAfterFailure = false
                    runAction("logout", onLogout)
                }) { Text("确认退出", color = Red) }
            },
            dismissButton = { TextButton(onClick = { confirmLogout = false }) { Text("取消") } },
        )
    }
}

@Composable
private fun accountFieldColors() = OutlinedTextFieldDefaults.colors(
    focusedContainerColor = LocalMq.current.surfaceAlt,
    unfocusedContainerColor = LocalMq.current.surfaceAlt,
    disabledContainerColor = LocalMq.current.surfaceAlt,
    focusedBorderColor = LocalMq.current.accent,
    unfocusedBorderColor = LocalMq.current.line,
    focusedLabelColor = LocalMq.current.accent,
    unfocusedLabelColor = LocalMq.current.textSoft,
    focusedTextColor = LocalMq.current.text,
    unfocusedTextColor = LocalMq.current.text,
    cursorColor = LocalMq.current.accent,
)

@Composable
fun PairingCloudSummary(status: CloudStatus, onManage: () -> Unit) {
    val mq = LocalMq.current
    val copy = cloudStatusCopy(status)
    MqCard(tone = mq.surfaceAlt) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            StatusChip(copy.badge, cloudToneColor(copy.tone))
            Spacer(Modifier.weight(1f))
            TextButton(onClick = onManage) { Text("管理官网账户") }
        }
        Spacer(Modifier.height(8.dp))
        Text(copy.title, style = MaterialTheme.typography.titleSmall, color = mq.text)
        Text(copy.detail, style = MaterialTheme.typography.bodySmall, color = mq.textSoft)
        Spacer(Modifier.height(6.dp))
        Text(
            "官网云端状态与桌面配对独立；撤销桌面凭据不会退出官网，反之亦然。本地工作台始终可用。",
            style = MaterialTheme.typography.labelSmall, color = mq.textFaint,
        )
    }
}

fun isDesktopReauthNotice(notice: String): Boolean =
    notice.startsWith("桌面配对凭据已失效")
