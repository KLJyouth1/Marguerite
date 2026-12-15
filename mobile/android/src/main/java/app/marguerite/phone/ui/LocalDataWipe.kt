package app.marguerite.phone.ui

import android.app.NotificationManager
import android.content.Context
import android.content.Intent
import android.content.SharedPreferences
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import app.marguerite.phone.Artifacts
import app.marguerite.phone.BridgeCtl
import app.marguerite.phone.EncryptedStore
import app.marguerite.phone.FirstRunState
import app.marguerite.phone.GatewayRpc
import app.marguerite.phone.MobileSessionVault
import app.marguerite.phone.RITUAL_STATE_KEY
import app.marguerite.phone.Reminders
import app.marguerite.phone.Saf
import app.marguerite.phone.SecretReadStatus
import app.marguerite.phone.data.ReceiptFiles
import app.marguerite.phone.data.ReceiptStores
import app.marguerite.phone.reminders.ReminderScheduler
import app.marguerite.phone.reminders.ReminderStore
import app.marguerite.phone.video.VideoResearchService
import org.json.JSONArray
import java.io.File

/** 清除结果：动作做完了并且**回读为空**才算 CLEARED，不许把「调用过」当成「清掉了」。 */
enum class WipeStatus { CLEARED, UNVERIFIED, FAILED }

data class WipeScopeItem(val id: String, val title: String, val storage: String)

data class WipeOutcome(val scope: WipeScopeItem, val status: WipeStatus, val note: String = "")

/** APP 无权清除、必须如实告诉用户的项；reason 不许为空。 */
data class RetainedItem(val id: String, val title: String, val reason: String)

/**
 * 「清除本机数据」的唯一实现。每一项都先做动作、再回读，报告里只有实测结果。
 *
 * 纪律：
 * - 覆盖范围（[SCOPE]）与实际执行项（[wipe] 的返回）必须一一对应，不许少一项也不许多一项；
 * - 任何一项回读仍有残留，状态就是 [WipeStatus.FAILED] 并写明原因，不静默保留；
 * - 本机没有回读手段的项标 [WipeStatus.UNVERIFIED] 并写明原因，不冒充已核实；
 * - [RETAINED] 里的项 APP 清不掉，必须在确认与结果界面逐条列出。
 */
object LocalDataWipe {
    const val PREFS_MAIN = "marguerite"
    const val PREFS_SEALED = "sealed"
    const val PREFS_DELIVERY = "a4_reminder_delivery"
    const val PREFS_MIGRATION = "a4_reminder_migration"
    private const val CUSTOM_MODEL_KEY_PREFIX = "custom_model_key."
    private const val CUSTOM_MODEL_HEADERS_PREFIX = "custom_model_headers."

    val SCOPE: List<WipeScopeItem> = listOf(
        WipeScopeItem("services", "本机常驻服务", "BridgeService（桌面链路心跳）与 VideoResearchService（投屏抓帧）"),
        WipeScopeItem("reminders", "提醒台账与已排闹钟", "SharedPreferences ${ReminderStore.PREFS} / $PREFS_DELIVERY / $PREFS_MIGRATION；AlarmManager 里按台账逐条撤销"),
        WipeScopeItem("notifications", "已投递的系统通知", "NotificationManager.cancelAll()"),
        WipeScopeItem("receipts_db", "存单库", "Room 数据库 receipts.db：receipts / receipt_lines / receipt_fts"),
        WipeScopeItem("receipt_files", "存单附件与导出", "应用私有目录 files/receipts"),
        WipeScopeItem("artifacts", "导入的成果文件与交接图片", "应用私有目录 files/artifacts"),
        WipeScopeItem("saf_grants", "已授权的文件夹", "系统持久授权列表（SAF persistedUriPermissions）"),
        WipeScopeItem("first_run", "首开标记", "DataStore 文件 files/datastore/${FirstRunState.FILE_NAME}.preferences_pb（$RITUAL_STATE_KEY）；旧键 ritual_seen_v1 / onboarded"),
        WipeScopeItem("business_prefs", "业务数据与设置", "SharedPreferences $PREFS_MAIN：任务/证据/记忆/会话/技能/MCP 列表/情绪/团队/云端快照/待同步标记/权限申请记账/闹钟日志/Mallow 养成等"),
        WipeScopeItem("other_prefs", "其余本机偏好文件", "shared_prefs 目录下除 $PREFS_MAIN 与 $PREFS_SEALED 外的全部 SharedPreferences 文件"),
        WipeScopeItem("cloud_session", "云端登录会话", "加密存储 $PREFS_SEALED 中 ${MobileSessionVault.V3_PREFIX}*（${MobileSessionVault.FIELD_NAMES.size} 个字段）与 ${MobileSessionVault.LEGACY_V2_KEY}；KeyStore 别名 phone.account.v1"),
        WipeScopeItem("desktop_pairing", "桌面配对令牌与旧激活记录", "加密存储 $PREFS_SEALED 中 desktopToken / account；KeyStore 别名 phone.workspace.v1"),
        WipeScopeItem("custom_model_keys", "自定义模型 API Key 与请求头", "加密存储 $PREFS_SEALED 中 $CUSTOM_MODEL_KEY_PREFIX* / $CUSTOM_MODEL_HEADERS_PREFIX*；配置 mt.custom.models.v1 / mt.custom.risk_ack.v1"),
        WipeScopeItem("mcp_grants", "MCP 工具授权", "加密存储 $PREFS_SEALED 中 ${GatewayRpc.KEY_GRANTS}"),
    )

    val RETAINED: List<RetainedItem> = listOf(
        RetainedItem(
            "system_permissions",
            "系统权限与特殊访问授权",
            "通知、日历、通讯录、短信、相册、位置、使用时长、精确闹钟、悬浮窗、电池白名单等授权由系统持有，APP 不能自行撤销；需在「系统设置 → 应用 → Marguerite → 权限」里收回。",
        ),
        RetainedItem(
            "cloud_account",
            "云端账户与云端数据",
            "本次只清本机，不调用任何删除云端账户或云端数据的接口。",
        ),
        RetainedItem(
            "cloud_server_sessions",
            "官网与桌面端上的会话记录",
            "本机令牌已删除，但没有向官网或桌面网关发起撤销请求；若要立即失效，请在官网会话管理或桌面端设备列表里撤销。",
        ),
        RetainedItem(
            "system_originals",
            "系统相册与文件夹里的原图",
            "它们不属于应用私有目录，APP 不删除；APP 只删除自己复制进私有目录的副本。",
        ),
    )

    /** 确认与结果界面共用的范围文案；测试据此钉住「列出的范围 == 实际清除项」。 */
    fun scopeText(): String = buildString {
        appendLine("将清除（${SCOPE.size} 项）：")
        SCOPE.forEach { appendLine("· ${it.title} —— ${it.storage}") }
        appendLine("不会清除（${RETAINED.size} 项）：")
        RETAINED.forEach { appendLine("· ${it.title} —— ${it.reason}") }
    }.trim()

    fun outcomeText(outcomes: List<WipeOutcome>): String = buildString {
        appendLine("清除结果（${outcomes.count { it.status == WipeStatus.CLEARED }}/${outcomes.size} 项回读为空）：")
        outcomes.forEach { o ->
            val label = when (o.status) {
                WipeStatus.CLEARED -> "已清除并回读为空"
                WipeStatus.UNVERIFIED -> "已执行，但本机无法回读"
                WipeStatus.FAILED -> "未清除"
            }
            appendLine("· ${o.scope.title}：$label" + if (o.note.isBlank()) "" else " —— ${o.note}")
        }
        appendLine("不会清除（${RETAINED.size} 项）：")
        RETAINED.forEach { appendLine("· ${it.title} —— ${it.reason}") }
    }.trim()

    fun wipe(context: Context, prefs: SharedPreferences, secrets: EncryptedStore): List<WipeOutcome> {
        val ctx = context.applicationContext

        // ① 先停会往存储里回写状态的服务与闹钟，否则清完还会被它们写回来。
        runCatching { BridgeCtl.stop(ctx) }
        runCatching { ctx.stopService(Intent(ctx, VideoResearchService::class.java)) }
        cancelAlarms(ctx, prefs)
        runCatching { ctx.getSystemService(NotificationManager::class.java)?.cancelAll() }

        // ② 文件与数据库
        clearReceipts(ctx)
        deleteFilesIn(ReceiptFiles.dir(ctx))
        deleteFilesIn(Artifacts.dir(ctx))
        Saf.persisted(ctx).forEach { runCatching { Saf.release(ctx, it) } }
        deleteFirstRunFiles(ctx)

        // ③ 偏好与加密存储（sealed 在最后清，随后删除两个 KeyStore 别名，让任何残留密文不可解密）
        prefs.edit().clear().commit()
        prefsFileNames(ctx).forEach { clearPrefs(ctx, it) }
        val sealedPrefs = ctx.getSharedPreferences(PREFS_SEALED, Context.MODE_PRIVATE)
        runCatching { secrets.removeSecrets(knownSecretNames()) }
        sealedPrefs.edit().clear().commit()
        val accountAliasReset = runCatching { secrets.resetEncryption("mt.") }.getOrDefault(false)
        val workspaceAliasReset = runCatching { secrets.resetEncryption("workspace.") }.getOrDefault(false)

        return SCOPE.map { verify(it, ctx, prefs, secrets, accountAliasReset, workspaceAliasReset) }
    }

    // ── 回读 ────────────────────────────────────────────────────────────────

    private fun verify(
        scope: WipeScopeItem,
        ctx: Context,
        prefs: SharedPreferences,
        secrets: EncryptedStore,
        accountAliasReset: Boolean,
        workspaceAliasReset: Boolean,
    ): WipeOutcome {
        val failed = { reason: String -> WipeOutcome(scope, WipeStatus.FAILED, reason) }
        val cleared = { WipeOutcome(scope, WipeStatus.CLEARED) }
        return when (scope.id) {
            "services" -> if (!BridgeCtl.desired(ctx)) cleared() else failed("常驻链路开关仍为开（bridgeServiceOn）")

            "reminders" -> {
                val ledger = runCatching { ReminderStore(ctx).all() }.getOrDefault(emptyList())
                val leftovers = listOf(ReminderStore.PREFS, PREFS_DELIVERY, PREFS_MIGRATION).filterNot { prefsEmpty(ctx, it) }
                when {
                    ledger.isNotEmpty() -> failed("提醒台账仍有 ${ledger.size} 条")
                    leftovers.isNotEmpty() -> failed("偏好文件未清空：${leftovers.joinToString()}")
                    else -> WipeOutcome(
                        scope, WipeStatus.CLEARED,
                        "系统闹钟已按台账逐条撤销；Android 不提供枚举已注册闹钟的公开接口，闹钟本身无法回读。",
                    )
                }
            }

            "notifications" -> {
                val manager = ctx.getSystemService(NotificationManager::class.java)
                    ?: return failed("这台设备没有通知服务，无法回读")
                val remaining = runCatching { manager.activeNotifications.size }.getOrNull()
                    ?: return WipeOutcome(scope, WipeStatus.UNVERIFIED, "系统未返回活动通知列表，无法回读")
                if (remaining == 0) cleared() else failed("通知栏仍有 $remaining 条本应用通知")
            }

            "receipts_db" -> {
                val leftoverDbs = runCatching { ctx.databaseList().toList() }.getOrDefault(emptyList())
                if (leftoverDbs.isNotEmpty()) return failed("数据库文件仍在：${leftoverDbs.joinToString()}")
                val reopened = runCatching { ReceiptStores.open(ctx) }.getOrNull()
                    ?: return failed("无法重新打开存单库进行回读")
                val rows = runCatching { reopened.all().size }.getOrNull()
                runCatching { reopened.close() }
                when {
                    rows == null -> failed("存单库回读失败")
                    rows > 0 -> failed("存单库仍有 $rows 条存单")
                    else -> cleared()
                }
            }

            "receipt_files" -> {
                val left = ReceiptFiles.dir(ctx).listFiles()?.count { it.isFile } ?: 0
                if (left == 0) cleared() else failed("files/receipts 仍有 $left 个文件")
            }

            "artifacts" -> {
                val left = Artifacts.list(ctx).size
                if (left == 0) cleared() else failed("files/artifacts 仍有 $left 个文件")
            }

            "saf_grants" -> {
                val left = Saf.persisted(ctx)
                if (left.isEmpty()) cleared() else failed("仍有 ${left.size} 个目录的系统持久授权")
            }

            "first_run" -> {
                val left = firstRunFiles(ctx)
                val legacyLeft = prefs.contains(RITUAL_PREFERENCE_KEY) || prefs.contains("onboarded")
                when {
                    left.isNotEmpty() -> failed("DataStore 文件未删除：${left.joinToString { it.name }}")
                    legacyLeft -> failed("旧键 ritual_seen_v1 / onboarded 仍在")
                    else -> WipeOutcome(
                        scope, WipeStatus.CLEARED,
                        "标记文件与旧键均已删除；进程内的 DataStore 缓存随 APP 重启失效。",
                    )
                }
            }

            "business_prefs" -> if (prefs.all.isEmpty()) cleared() else failed("还剩 ${prefs.all.size} 个键")

            "other_prefs" -> {
                val names = prefsFileNames(ctx).filterNot { it == PREFS_MAIN || it == PREFS_SEALED }
                val dirty = names.filterNot { prefsEmpty(ctx, it) }
                if (dirty.isEmpty()) cleared() else failed("未清空：${dirty.joinToString()}")
            }

            "cloud_session" -> {
                val load = runCatching { MobileSessionVault(secrets).load() }.getOrNull()
                val left = (MobileSessionVault.FIELD_NAMES.map(MobileSessionVault::fieldKey) + listOf(MobileSessionVault.LEGACY_V2_KEY))
                    .filter { secrets.readSecret(it).status != SecretReadStatus.MISSING }
                when {
                    load == null -> failed("云端会话回读异常")
                    load !is MobileSessionVault.LoadResult.Missing -> failed("云端会话仍然可读")
                    left.isNotEmpty() -> failed("仍有 ${left.size} 条会话字段未删除")
                    !accountAliasReset -> failed("KeyStore 别名 phone.account.v1 未能删除")
                    else -> cleared()
                }
            }

            "desktop_pairing" -> {
                val left = listOf("desktopToken", "account").filter { secrets.readSecret(it).status != SecretReadStatus.MISSING }
                when {
                    left.isNotEmpty() -> failed("仍有 ${left.joinToString()} 未删除")
                    !workspaceAliasReset -> failed("KeyStore 别名 phone.workspace.v1 未能删除")
                    else -> cleared()
                }
            }

            "custom_model_keys" -> {
                val sealed = ctx.getSharedPreferences(PREFS_SEALED, Context.MODE_PRIVATE)
                val left = sealed.all.keys.filter {
                    it.startsWith(CUSTOM_MODEL_KEY_PREFIX) || it.startsWith(CUSTOM_MODEL_HEADERS_PREFIX)
                }
                val configLeft = prefs.contains("mt.custom.models.v1") || prefs.contains("mt.custom.risk_ack.v1")
                when {
                    left.isNotEmpty() -> failed("加密存储仍有 ${left.size} 条模型密钥/请求头")
                    configLeft -> failed("模型配置 mt.custom.models.v1 / mt.custom.risk_ack.v1 仍在")
                    else -> cleared()
                }
            }

            "mcp_grants" -> {
                val read = secrets.readSecret(GatewayRpc.KEY_GRANTS)
                if (read.status == SecretReadStatus.MISSING) cleared() else failed("MCP 授权记录仍在（${read.status}）")
            }

            else -> WipeOutcome(scope, WipeStatus.UNVERIFIED, "没有为这一项实现回读")
        }
    }

    // ── 动作 ────────────────────────────────────────────────────────────────

    private fun knownSecretNames(): List<String> = listOf(
        "account",
        "desktopToken",
        GatewayRpc.KEY_GRANTS,
        MobileSessionVault.LEGACY_V2_KEY,
    ) + MobileSessionVault.FIELD_NAMES.map(MobileSessionVault::fieldKey)

    private fun cancelAlarms(ctx: Context, prefs: SharedPreferences) {
        val records = runCatching { ReminderStore(ctx).all() }.getOrDefault(emptyList())
        records.forEach { record ->
            runCatching { ReminderScheduler.cancel(ctx, record.id) }
            if (record.id.startsWith(ReminderScheduler.TASK_ID_PREFIX)) {
                runCatching {
                    Reminders.cancelLegacyAlarm(ctx, record.id.removePrefix(ReminderScheduler.TASK_ID_PREFIX))
                }
            }
        }
        legacyTaskIds(prefs).forEach { id -> runCatching { Reminders.cancelLegacyAlarm(ctx, id) } }
    }

    /** 旧版本直接排进 AlarmManager 的任务闹钟：台账里可能已经没有，但系统里还留着。 */
    private fun legacyTaskIds(prefs: SharedPreferences): List<String> = runCatching {
        val array = JSONArray(prefs.getString("tasks", "[]") ?: "[]")
        (0 until array.length()).mapNotNull { index ->
            array.optJSONObject(index)?.optString("id")?.takeIf { it.isNotBlank() }
        }
    }.getOrDefault(emptyList())

    private fun clearReceipts(ctx: Context) {
        val store = runCatching { ReceiptStores.shared(ctx) }.getOrNull()
        if (store != null) {
            runCatching { store.all().forEach { store.delete(it.id) } }
            runCatching { store.close() }
        }
        runCatching { ctx.databaseList().toList() }.getOrDefault(emptyList())
            .forEach { runCatching { ctx.deleteDatabase(it) } }
    }

    private fun deleteFilesIn(dir: File) {
        runCatching { dir.listFiles()?.forEach { file -> file.deleteRecursively() } }
    }

    private fun firstRunFiles(ctx: Context): List<File> {
        val dir = File(ctx.filesDir, "datastore")
        return runCatching {
            dir.listFiles()?.filter { it.isFile && it.name.startsWith(FirstRunState.FILE_NAME) }.orEmpty()
        }.getOrDefault(emptyList())
    }

    private fun deleteFirstRunFiles(ctx: Context) {
        firstRunFiles(ctx).forEach { runCatching { it.delete() } }
    }

    private fun prefsFileNames(ctx: Context): List<String> {
        val onDisk = runCatching {
            File(ctx.filesDir.parentFile ?: ctx.filesDir, "shared_prefs")
                .listFiles()?.filter { it.isFile && it.name.endsWith(".xml") }
                ?.map { it.name.removeSuffix(".xml") }.orEmpty()
        }.getOrDefault(emptyList())
        return (onDisk + listOf(PREFS_MAIN, PREFS_SEALED, ReminderStore.PREFS, PREFS_DELIVERY, PREFS_MIGRATION))
            .distinct()
    }

    private fun clearPrefs(ctx: Context, name: String): Boolean = runCatching {
        ctx.getSharedPreferences(name, Context.MODE_PRIVATE).edit().clear().commit()
    }.getOrDefault(false)

    private fun prefsEmpty(ctx: Context, name: String): Boolean = runCatching {
        ctx.getSharedPreferences(name, Context.MODE_PRIVATE).all.isEmpty()
    }.getOrDefault(false)
}

// ── 界面：范围确认 → 二次确认 → 结果；都是对话框，不新增路由 ──────────────────────

@Composable
fun WipeScopeDialog(onContinue: () -> Unit, onDismiss: () -> Unit) {
    val mq = LocalMq.current
    AlertDialog(
        onDismissRequest = onDismiss,
        containerColor = mq.surface,
        titleContentColor = mq.text,
        title = { Text("清除本机数据") },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState())) {
                Text(
                    "只清本机，不删除云端账户与云端数据。清除后无法恢复。",
                    style = MaterialTheme.typography.bodyMedium, color = mq.text,
                )
                Spacer(Modifier.height(SpaceSmPlus))
                Text(LocalDataWipe.scopeText(), style = MaterialTheme.typography.bodySmall, color = mq.textSoft)
            }
        },
        confirmButton = { TextButton(onClick = onContinue) { Text("继续", color = Red) } },
        dismissButton = { TextButton(onClick = onDismiss) { Text("取消", color = mq.textSoft) } },
    )
}

@Composable
fun WipeConfirmDialog(onConfirm: () -> Unit, onDismiss: () -> Unit) {
    val mq = LocalMq.current
    AlertDialog(
        onDismissRequest = onDismiss,
        containerColor = mq.surface,
        titleContentColor = mq.text,
        title = { Text("最后确认") },
        text = {
            Text(
                "将立即清除上面列出的 ${LocalDataWipe.SCOPE.size} 项本机数据；" +
                    "只清本机，不删除云端账户与云端数据。清除后无法恢复。",
                style = MaterialTheme.typography.bodyMedium, color = mq.textSoft,
            )
        },
        confirmButton = { TextButton(onClick = onConfirm) { Text("确认清除", color = Red) } },
        dismissButton = { TextButton(onClick = onDismiss) { Text("取消", color = mq.textSoft) } },
    )
}

@Composable
fun WipeResultDialog(outcomes: List<WipeOutcome>, onRestart: () -> Unit) {
    val mq = LocalMq.current
    AlertDialog(
        onDismissRequest = onRestart,
        containerColor = mq.surface,
        titleContentColor = mq.text,
        title = { Text("清除结果") },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState())) {
                Text(LocalDataWipe.outcomeText(outcomes), style = MaterialTheme.typography.bodySmall, color = mq.textSoft)
                Spacer(Modifier.height(SpaceSmPlus))
                Text("重启后 APP 回到首次启动状态。", style = MaterialTheme.typography.bodySmall, color = mq.text)
            }
        },
        confirmButton = { TextButton(onClick = onRestart) { Text("重启 APP", color = mq.accent) } },
    )
}
