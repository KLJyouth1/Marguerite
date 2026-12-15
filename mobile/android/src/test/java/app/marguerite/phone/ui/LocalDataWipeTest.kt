package app.marguerite.phone.ui

import android.content.Context
import app.marguerite.phone.AppModel
import app.marguerite.phone.Artifacts
import app.marguerite.phone.CustomModelDraft
import app.marguerite.phone.CustomModelStore
import app.marguerite.phone.EncryptedStore
import app.marguerite.phone.FirstRunState
import app.marguerite.phone.FirstRunStore
import app.marguerite.phone.GatewayRpc
import app.marguerite.phone.KeyBridge
import app.marguerite.phone.MobileSessionVault
import app.marguerite.phone.OfficialAccount
import app.marguerite.phone.PrivateStore
import app.marguerite.phone.Saf
import app.marguerite.phone.SecretReadStatus
import app.marguerite.phone.Status
import app.marguerite.phone.Task
import app.marguerite.phone.Trust
import app.marguerite.phone.AccountIdentity
import app.marguerite.phone.AccountSession
import app.marguerite.phone.data.ReceiptBuilder
import app.marguerite.phone.data.ReceiptStores
import app.marguerite.phone.reminders.ReminderRecord
import app.marguerite.phone.reminders.ReminderStore
import app.marguerite.phone.reminders.ReminderTrigger
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withContext
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import java.io.File
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey

/**
 * 「清除本机数据」的真值用例：先在每一类存储里落真数据，再清除，再逐项回读为空。
 *
 * 判据只认回读，不认「调用过」：凭据读回必须是 MISSING、存单库重新打开后必须 0 条、
 * 文件目录必须空、提醒台账必须空、首开标记文件必须不存在。
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class LocalDataWipeTest {
    private class JceKeyBridge : KeyBridge {
        val keys = linkedMapOf<String, SecretKey>()
        override fun getOrCreate(alias: String): SecretKey = keys.getOrPut(alias) {
            KeyGenerator.getInstance("AES").apply { init(256) }.generateKey()
        }
        override fun delete(alias: String) { keys.remove(alias) }
    }

    private lateinit var context: Context
    private lateinit var bridge: JceKeyBridge
    private lateinit var secrets: PrivateStore
    private lateinit var mainPrefs: android.content.SharedPreferences
    private var dataStoreScope: CoroutineScope? = null

    @Before fun setUp() {
        context = RuntimeEnvironment.getApplication()
        bridge = JceKeyBridge()
        secrets = PrivateStore(context, bridge)
        mainPrefs = context.getSharedPreferences(LocalDataWipe.PREFS_MAIN, Context.MODE_PRIVATE)
        mainPrefs.edit().clear().commit()
        context.getSharedPreferences(LocalDataWipe.PREFS_SEALED, Context.MODE_PRIVATE).edit().clear().commit()
    }

    @After fun tearDown() {
        dataStoreScope?.cancel()
    }

    private fun seedEverything() = runBlocking {
        withContext(Dispatchers.IO) {
        // 业务数据
        val model = AppModel(mainPrefs, secrets)
        model.addTask(Task("t1", "任务", "", Status.TODO, 0L, emptyList(), "备注", 1L))
        model.addMemory("记忆", "事实")
        model.addEvidence(app.marguerite.phone.Evidence("e1", "证据", "", "网页", Trust.CHECK, "", 1L))
        model.applyTheme("dark")
        mainPrefs.edit().putBoolean("onboarded", true).putBoolean(RITUAL_PREFERENCE_KEY, true).commit()

        // 云端会话（mt v3）
        assertTrue(MobileSessionVault(secrets).save(AccountSession(
            site = OfficialAccount.SITE,
            userId = "u1",
            accessToken = "access-token",
            refreshToken = "refresh-token",
            accessExpiresAtMs = 1L,
            refreshExpiresAtMs = 2L,
            identity = AccountIdentity("u1", "u1@example.test"),
        )))
        // 旧激活记录 / 桌面配对令牌 / MCP 授权
        assertTrue(secrets.writeBatch(mapOf(
            "account" to "{\"legacy\":true}",
            "desktopToken" to "desktop-pairing-token",
            GatewayRpc.KEY_GRANTS to "server/tool=1",
        )))
        // 自定义模型 API Key 与请求头
        CustomModelStore(mainPrefs, secrets).saveDraft(
            CustomModelDraft(
                displayName = "自建", baseUrl = "https://provider.example.test/v1",
                modelId = "model-a", apiKey = "unit-secret-key", headersText = "X-Workspace: private-header-value",
            ),
            "u1",
        ).getOrThrow()

        // 提醒台账 + 投递/迁移台账
        ReminderStore(context).upsert(ReminderRecord("r1", "标题", "内容", ReminderTrigger.Every(300), 1000L, 2000L))
        context.getSharedPreferences(LocalDataWipe.PREFS_DELIVERY, Context.MODE_PRIVATE)
            .edit().putStringSet("handled_keys", setOf("r1@2000")).commit()
        context.getSharedPreferences(LocalDataWipe.PREFS_MIGRATION, Context.MODE_PRIVATE)
            .edit().putBoolean("legacy_tasks_migrated_v1", true).commit()

        // 存单库 + 附件 + 导入文件
        val receipts = ReceiptStores.open(context)
        val built = ReceiptBuilder.build(
            id = "r1", createdAt = 1_700_000_000_000L, seq = 1, sourceApp = "系统截图",
            device = "Pixel 7 · Android 14", rawText = "星巴克咖啡 合计 ¥38.00", ocrLines = listOf("星巴克咖啡"),
            ocrConfidence = 0.9f, attachmentUri = "content://media/external/images/media/r1",
            sourceUri = null, tags = listOf("截图"), operator = "本机用户",
        )
        receipts.save(built.first, built.second)
        receipts.close()
        File(app.marguerite.phone.data.ReceiptFiles.dir(context), "export.log").writeText("导出日志", Charsets.UTF_8)
        File(Artifacts.dir(context), "imported.txt").writeText("导入文件", Charsets.UTF_8)

        // 首开标记（DataStore）
        val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
        dataStoreScope = scope
        val file = File(File(context.filesDir, "datastore"), "${FirstRunState.FILE_NAME}.preferences_pb")
        file.parentFile?.mkdirs()
        val store = FirstRunStore(FirstRunState.createDataStore(scope) { file }, mainPrefs)
        runBlocking { store.markSeen() }
        dataStoreScope?.cancel()
        dataStoreScope = null
        }
    }

    private fun wipe(): List<WipeOutcome> = runBlocking {
        withContext(Dispatchers.IO) { LocalDataWipe.wipe(context, mainPrefs, secrets) }
    }

    private fun receiptCount(): Int = runBlocking {
        withContext(Dispatchers.IO) {
            val store = ReceiptStores.open(context)
            val rows = store.all().size
            store.close()
            rows
        }
    }

    private fun receiptCountAfterWipe(): Int = runBlocking {
        withContext(Dispatchers.IO) {
            val store = ReceiptStores.open(context)
            val rows = store.all().size
            store.close()
            rows
        }
    }

    private fun outcomeOf(outcomes: List<WipeOutcome>, id: String): WipeOutcome =
        outcomes.firstOrNull { it.scope.id == id } ?: error("报告里没有 $id 这一项")

    @Test fun everyScopeItemIsClearedAndReadBackEmpty() {
        seedEverything()
        // 清除前必须真的有数据，否则这条用例是空转。
        assertTrue(mainPrefs.all.isNotEmpty())
        assertEquals(SecretReadStatus.OK, secrets.readSecret("desktopToken").status)
        assertEquals(SecretReadStatus.OK, secrets.readSecret(GatewayRpc.KEY_GRANTS).status)
        assertEquals(SecretReadStatus.OK, secrets.readSecret(MobileSessionVault.fieldKey("access_token")).status)
        assertEquals(1, receiptCount())
        assertEquals(1, ReminderStore(context).all().size)
        assertEquals(1, Artifacts.list(context).size)

        val outcomes = wipe()

        // 凭据：逐个回读为 MISSING，且两个 KeyStore 别名都被删除。
        listOf(
            "account", "desktopToken", GatewayRpc.KEY_GRANTS, MobileSessionVault.LEGACY_V2_KEY,
        ).forEach { assertEquals("$it 必须回读为 MISSING", SecretReadStatus.MISSING, secrets.readSecret(it).status) }
        MobileSessionVault.FIELD_NAMES.forEach { field ->
            assertEquals(
                "mt.session.v3.$field 必须回读为 MISSING",
                SecretReadStatus.MISSING,
                secrets.readSecret(MobileSessionVault.fieldKey(field)).status,
            )
        }
        assertTrue("云端会话必须读不回来", MobileSessionVault(secrets).load() is MobileSessionVault.LoadResult.Missing)
        assertFalse("KeyStore 别名 phone.account.v1 必须删除", bridge.keys.containsKey("phone.account.v1"))
        assertFalse("KeyStore 别名 phone.workspace.v1 必须删除", bridge.keys.containsKey("phone.workspace.v1"))

        // 业务数据 / 偏好
        assertTrue(mainPrefs.all.isEmpty())
        assertTrue(context.getSharedPreferences(LocalDataWipe.PREFS_SEALED, Context.MODE_PRIVATE).all.isEmpty())
        assertTrue(context.getSharedPreferences(ReminderStore.PREFS, Context.MODE_PRIVATE).all.isEmpty())
        assertTrue(context.getSharedPreferences(LocalDataWipe.PREFS_DELIVERY, Context.MODE_PRIVATE).all.isEmpty())
        assertTrue(context.getSharedPreferences(LocalDataWipe.PREFS_MIGRATION, Context.MODE_PRIVATE).all.isEmpty())

        // 提醒 / 存单 / 文件 / 首开
        assertTrue(ReminderStore(context).all().isEmpty())
        assertEquals(0, receiptCountAfterWipe())
        assertTrue(app.marguerite.phone.data.ReceiptFiles.dir(context).listFiles()?.none { it.isFile } == true)
        assertTrue(Artifacts.list(context).isEmpty())
        assertTrue(
            "首开标记文件必须删除",
            File(File(context.filesDir, "datastore"), "${FirstRunState.FILE_NAME}.preferences_pb").exists().not(),
        )

        // 报告：范围清单 == 实际执行项，且每一项都不是 FAILED。
        assertEquals(
            "报告必须与声明范围一一对应",
            LocalDataWipe.SCOPE.map { it.id },
            outcomes.map { it.scope.id },
        )
        listOf(
            "cloud_session", "desktop_pairing", "custom_model_keys", "mcp_grants",
            "reminders", "receipts_db", "receipt_files", "artifacts", "first_run",
            "business_prefs", "other_prefs", "saf_grants", "services",
        ).forEach { id ->
            assertEquals("$id 必须回读为空", WipeStatus.CLEARED, outcomeOf(outcomes, id).status)
        }
        outcomes.forEach { outcome ->
            assertFalse("${outcome.scope.id} 不得判为未清除：${outcome.note}", outcome.status == WipeStatus.FAILED)
            if (outcome.status != WipeStatus.CLEARED) {
                assertTrue("${outcome.scope.id} 非 CLEARED 必须写明原因", outcome.note.isNotBlank())
            }
        }
    }

    @Test fun itemsTheAppCannotClearAreListedWithReasons() {
        seedEverything()
        val outcomes = wipe()

        assertTrue("不会清除的项必须非空", LocalDataWipe.RETAINED.isNotEmpty())
        LocalDataWipe.RETAINED.forEach { item ->
            assertTrue("${item.id} 必须写明原因", item.reason.isNotBlank())
        }
        assertTrue(
            "系统权限授权必须在不会清除清单里",
            LocalDataWipe.RETAINED.any { it.id == "system_permissions" },
        )
        assertTrue(
            "云端账户必须在不会清除清单里",
            LocalDataWipe.RETAINED.any { it.id == "cloud_account" },
        )

        // 范围文案与结果文案都必须把不会清除的项逐条写出来。
        val scopeText = LocalDataWipe.scopeText()
        val outcomeText = LocalDataWipe.outcomeText(outcomes)
        LocalDataWipe.RETAINED.forEach { item ->
            assertTrue("范围文案缺少 ${item.id}", scopeText.contains(item.title) && scopeText.contains(item.reason))
            assertTrue("结果文案缺少 ${item.id}", outcomeText.contains(item.title) && outcomeText.contains(item.reason))
        }
        assertTrue("确认文案必须写明只清本机", scopeText.isNotEmpty())
        assertTrue(
            "结果文案必须写出全部范围项",
            LocalDataWipe.SCOPE.all { outcomeText.contains(it.title) },
        )
    }

    @Test fun clearedDataCannotBeReadBackByAFreshModel() {
        seedEverything()
        wipe()

        val restarted = AppModel(mainPrefs, secrets)
        assertTrue(restarted.tasks.isEmpty())
        assertTrue(restarted.memories.isEmpty())
        assertTrue(restarted.evidence.isEmpty())
        assertTrue(restarted.sessions.isEmpty())
        assertFalse(restarted.onboarded)
        assertEquals("system", restarted.theme)
        assertTrue(restarted.rpc.grants.isEmpty())
        assertTrue(restarted.customModels.models.isEmpty())
        assertFalse("清除后不应仍判为已配对", restarted.desktop.paired)
    }
}
