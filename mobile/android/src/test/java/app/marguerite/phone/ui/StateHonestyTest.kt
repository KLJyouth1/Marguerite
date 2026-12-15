package app.marguerite.phone.ui

import android.content.Context
import app.marguerite.phone.AppModel
import app.marguerite.phone.Brain
import app.marguerite.phone.BridgeCtl
import app.marguerite.phone.CatalogSnapshotView
import app.marguerite.phone.KeyBridge
import app.marguerite.phone.McpDiagnosticResult
import app.marguerite.phone.McpDiagnosticStage
import app.marguerite.phone.McpHealth
import app.marguerite.phone.McpRow
import app.marguerite.phone.McpServerTools
import app.marguerite.phone.PrivateStore
import app.marguerite.phone.RpcPhase
import app.marguerite.phone.fmtTime
import app.marguerite.phone.label
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import java.io.File
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey

/**
 * R10 状态诚实性（五个状态域各自独立呈现，不得跨域推断）。
 *
 * 每条用例钉一条判据：
 * 1. 不可得的数据必须显示为未知，不得写成 0 / 正常 / 在线 / 未连接；
 * 2. 被禁用的开关必须同屏说明原因，不得只禁用不解释；
 * 3. 跳过 / 未运行 / 不可评不得显示为通过，也不得把已运行的失败写成未运行；
 * 4. 「在线 / 已连接 / 已同步 / 实时」类断言必须由最近一次成功回执支撑，不得沿用旧状态。
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class StateHonestyTest {
    private class Bridge : KeyBridge {
        private val keys = linkedMapOf<String, SecretKey>()
        override fun getOrCreate(alias: String): SecretKey = keys.getOrPut(alias) {
            KeyGenerator.getInstance("AES").apply { init(256) }.generateKey()
        }
        override fun delete(alias: String) { keys.remove(alias) }
    }

    private fun pairedModel(): AppModel {
        val context = RuntimeEnvironment.getApplication()
        val prefs = context.getSharedPreferences("state-honesty-${System.nanoTime()}", Context.MODE_PRIVATE)
        val vault = PrivateStore(context, Bridge())
        assertTrue(vault.write("desktopToken", "device-token-fixture"))
        prefs.edit().putString("desktopOrigin", "http://127.0.0.1:18790").commit()
        return AppModel(prefs, vault)
    }

    private fun pairedModelAt(origin: String): AppModel {
        val context = RuntimeEnvironment.getApplication()
        val prefs = context.getSharedPreferences("state-honesty-${System.nanoTime()}", Context.MODE_PRIVATE)
        val vault = PrivateStore(context, Bridge())
        assertTrue(vault.write("desktopToken", "device-token-fixture"))
        prefs.edit().putString("desktopOrigin", origin).commit()
        return AppModel(prefs, vault)
    }

    /** 极简假网关：读掉请求头后回一份预置 JSON；夹具自身出错时留痕，避免把坏夹具当成产品缺陷。 */
    private class ProgressGateway(private val body: String) : AutoCloseable {
        private val server = java.net.ServerSocket(0, 1, java.net.InetAddress.getByName("127.0.0.1"))
        val port: Int get() = server.localPort
        val failure = java.util.concurrent.atomic.AtomicReference<String>()
        private val worker = Thread {
            try {
                server.accept().use { socket ->
                    socket.soTimeout = 5_000
                    val input = java.io.BufferedInputStream(socket.getInputStream())
                    val head = StringBuilder()
                    while (!head.toString().endsWith("\r\n\r\n")) {
                        val next = input.read()
                        if (next < 0) break
                        head.append(next.toChar())
                    }
                    val bytes = body.toByteArray(Charsets.UTF_8)
                    val out = socket.getOutputStream()
                    out.write(
                        ("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n" +
                            "Content-Length: ${bytes.size}\r\nConnection: close\r\n\r\n").toByteArray(Charsets.US_ASCII),
                    )
                    out.write(bytes)
                    out.flush()
                }
            } catch (e: Exception) {
                failure.set("${e.javaClass.simpleName}: ${e.message}")
            }
        }.apply { isDaemon = true; start() }

        override fun close() { runCatching { server.close() } }
    }

    /** BridgeCtl 是进程级单例：每条用例自己摆好心跳态，用完清零。 */
    private fun resetHeartbeat() {
        BridgeCtl.running = false
        BridgeCtl.lastBeat = 0L
        BridgeCtl.lastAttempt = 0L
        BridgeCtl.lastBeatOk = false
        BridgeCtl.lastError = ""
        BridgeCtl.consecutiveFails = 0
        BridgeCtl.self = null
    }

    private fun sourceRoot(): File {
        val root = listOf(
            File("src/main/java/app/marguerite/phone"),
            File("mobile/android/src/main/java/app/marguerite/phone"),
        ).firstOrNull { it.isDirectory }
        assertTrue("找不到源码根（工作目录 ${File(".").absolutePath}）", root != null)
        return root!!
    }

    private fun sourceText(rel: String): String {
        val file = File(sourceRoot(), rel)
        assertTrue("找不到源码 $rel", file.isFile)
        return file.readText(Charsets.UTF_8)
    }

    private fun mcpRow(toolCount: Int?) = McpRow(
        name = "fs",
        transport = "HTTP",
        version = "1",
        source = "自配",
        enabled = true,
        health = McpHealth.UNKNOWN,
        toolCount = toolCount,
        lastError = "",
        endpoint = "https://example.invalid/mcp",
        command = "",
        args = emptyList(),
        envKeys = emptyList(),
        dsnRequired = false,
        dsnConfigured = false,
    )

    private fun catalogOf(models: List<app.marguerite.phone.OfficialModel>) = CatalogSnapshotView(
        models = models,
        fetchedAtMs = 1_700_000_000_000L,
        tierId = "tier",
        syncedAtServerMs = null,
        fromCache = true,
        accountUserId = "user-1",
        orgId = "org-1",
    )

    // ── 域 2「桌面在线」：心跳轴三态，任务进度不得参与 ─────────────────────────

    @Test fun desktopLinkState_isHeartbeatOnlyAndUnknownWhenNotProbing() {
        val nowMs = 1_700_000_000_000L
        // 没配对：谈不上在线也谈不上离线。
        assertNull(desktopLinkState(false, true, true, nowMs, nowMs, nowMs))
        // 常驻链路没开：手机根本没在探测，只能未知。
        assertNull(desktopLinkState(true, false, true, nowMs, nowMs, nowMs))
        assertNull(desktopLinkState(true, false, false, nowMs, nowMs, nowMs))
        // 在跑但还没拍过：未知。
        assertNull(desktopLinkState(true, true, false, 0L, 0L, nowMs))
        // 心跳已过期：未知（没在探测，不得断言离线）。
        assertNull(desktopLinkState(true, true, true, nowMs - 600_000L, nowMs - 600_000L, nowMs))

        val offline = desktopLinkState(true, true, false, nowMs, nowMs - 60_000L, nowMs)
        assertNotNull("最近一拍真的失败必须判离线", offline)
        assertFalse(offline!!)

        val online = desktopLinkState(true, true, true, nowMs, nowMs, nowMs)
        assertNotNull("最近一拍成功且新鲜才判在线", online)
        assertTrue(online!!)
    }

    @Test fun desktopPetal_unknownNeverReadsAsOfflineOrZero() {
        val petals = attentionOf(emptyList(), emptyList(), emptyList(), 0, desktopActive = null, nowMs = 1_700_000_000_000L)
        val desktop = petals.first { it.key == "desktop" }
        assertFalse("未知不得点亮「桌面」瓣", desktop.lit)
        assertTrue(desktop.line, desktop.line.contains("未知"))
        assertFalse(desktop.line, desktop.line.contains("未连接"))
        assertFalse(desktop.line, desktop.line.contains("在线"))
        assertFalse(desktop.line, desktop.line.contains("在跑任务"))
    }

    @Test fun desktopPetal_neverClaimsTaskProgress() {
        val lit = attentionOf(emptyList(), emptyList(), emptyList(), 0, desktopActive = true, nowMs = 1_700_000_000_000L)
            .first { it.key == "desktop" }
        assertTrue(lit.lit)
        assertTrue(lit.line, lit.line.contains("心跳"))
        assertFalse(lit.line, lit.line.contains("任务"))
        assertFalse(lit.line, lit.line.contains("在跑"))

        val failed = attentionOf(emptyList(), emptyList(), emptyList(), 0, desktopActive = false, nowMs = 1_700_000_000_000L)
            .first { it.key == "desktop" }
        assertFalse(failed.lit)
        assertTrue(failed.line, failed.line.contains("心跳失败"))
    }

    @Test fun homeDesktopPetalReadsHeartbeatNotTaskProgress() {
        val home = sourceText("ui/Home.kt")
        assertTrue("首页「桌面」瓣必须读桌面在线域", home.contains("desktopLinkState("))
        assertFalse("首页不得再拿任务进度推断桌面在线", home.contains("progress?.percent ?: 100"))
        assertFalse("首页不得再读进度百分比判在线", home.contains("model.desktop.progress?.percent"))
    }

    // ── 域 2「桌面在线」：设备页的失败原因 / 配对诊断不得把未知写成「无」 ──────

    @Test fun devicePage_neverProbed_reportsUnknownNotNoFailure() {
        resetHeartbeat()
        val reading = readDesktopDevice(pairedModel())
        val reason = reading.rows.first { it.first == "失败原因" }.second
        assertTrue(reason, reason.contains("未知"))
        assertFalse("从未探测过不得断言没有失败", reason.trim() == "无")

        val diag = reading.rows.first { it.first == "配对诊断" }.second
        assertTrue(diag, diag.contains("未知"))
        assertFalse("从未探测过不得断言暂无错误", diag.contains("暂无错误"))
    }

    @Test fun devicePage_lastBeatOk_reportsNoFailureWithReceipt() {
        resetHeartbeat()
        val nowMs = System.currentTimeMillis()
        BridgeCtl.running = true
        BridgeCtl.lastBeat = nowMs
        BridgeCtl.lastAttempt = nowMs
        BridgeCtl.lastBeatOk = true
        val reading = readDesktopDevice(pairedModel())
        val reason = reading.rows.first { it.first == "失败原因" }.second
        assertTrue(reason, reason.contains("最近一拍成功"))
        val diag = reading.rows.first { it.first == "配对诊断" }.second
        assertTrue(diag, diag.contains("最近一拍成功"))
        resetHeartbeat()
    }

    // ── 域 3「官网账户」：目录不可得不得写成 0 ────────────────────────────────

    @Test fun officialCatalogChip_unknownIsNeverZero() {
        val unknown = officialCatalogChipLabel(null)
        assertTrue(unknown, unknown.contains("未知"))
        assertFalse("不可得的目录不得显示 0", unknown.contains("0"))
        // 网关真的回了空目录：0 是有信息量的断言，必须原样保留。
        assertEquals("官网 0", officialCatalogChipLabel(catalogOf(emptyList())))

        val models = sourceText("ui/Models.kt")
        assertTrue("账户页目录 chip 必须走诚实口径", models.contains("officialCatalogChipLabel(catalog)"))
        assertFalse("账户页不得再把不可得的目录写成 0", models.contains("catalog?.models?.size ?: 0"))
    }

    // ── 域 5「RPC 状态」：工具数不可得 / 枚举失败不得写成 0 ───────────────────

    @Test fun mcpToolCount_failedEnumerationNeverReadsAsZero() {
        val text = mcpToolCountText(mcpRow(null), McpServerTools("fs", ok = false, tools = emptyList(), error = "连不上"))
        assertTrue(text, text.contains("枚举失败"))
        assertFalse("枚举失败留下的空清单不是「0 个工具」", text.contains("0 个工具"))
    }

    @Test fun mcpToolCount_unreportedNeverReadsAsZero() {
        val text = mcpToolCountText(mcpRow(null), null)
        assertEquals("工具数未上报", text)
        assertFalse(text, text.contains("0"))
    }

    @Test fun mcpToolCount_realZeroStaysZero() {
        assertEquals("0 个工具", mcpToolCountText(mcpRow(0), null))
        assertEquals(
            "3 个工具",
            mcpToolCountText(mcpRow(null), McpServerTools("fs", ok = true, tools = listOf("a", "b", "c"), error = "")),
        )
    }

    // ── 判据：被禁用的开关必须同屏说明原因 ───────────────────────────────────

    @Test fun mcpRowStatus_alwaysExplainsWhyTheToggleIsUnavailable() {
        val notConnected = mcpRowStatusText(mcpRow(null), null, connected = false, supported = false)
        assertTrue(notConnected, notConnected.contains("未连接"))
        assertTrue(notConnected, notConnected.contains("未同步到桌面端"))

        val unsupported = mcpRowStatusText(mcpRow(null), null, connected = true, supported = false)
        assertTrue(unsupported, unsupported.contains("当前网关版本不支持"))

        val usable = mcpRowStatusText(mcpRow(null), null, connected = true, supported = true)
        assertTrue(usable, usable.contains("已同步到桌面端"))

        val mcp = sourceText("ui/Mcp.kt")
        assertTrue("MCP 行必须走带原因的状态文案", mcp.contains("mcpRowStatusText("))
    }

    // ── 判据：不得沿用旧状态 ─────────────────────────────────────────────────

    @Test fun gatewayRowsAreHiddenUnlessChannelIsReady() {
        assertTrue(gatewayRowsVisible(RpcPhase.READY))
        for (phase in listOf(RpcPhase.IDLE, RpcPhase.CONNECTING, RpcPhase.RPC_UNAUTHORIZED, RpcPhase.UNREACHABLE)) {
            assertFalse("通道 ${phase.label()} 时不得渲染旧回包行", gatewayRowsVisible(phase))
        }
        val mcp = sourceText("ui/Mcp.kt")
        assertTrue("MCP 页必须按通道相位决定是否画网关行", mcp.contains("if (gatewayRowsVisible(rpc.phase))"))
    }

    @Test fun skillsSectionNeverClaimsRealtimeWhenChannelIsDown() {
        assertTrue(gatewaySkillsSectionLabel(RpcPhase.READY).contains("skills.list 实时"))
        for (phase in listOf(RpcPhase.IDLE, RpcPhase.CONNECTING, RpcPhase.RPC_UNAUTHORIZED, RpcPhase.UNREACHABLE)) {
            val label = gatewaySkillsSectionLabel(phase)
            assertFalse(label, label.contains("skills.list 实时"))
            assertTrue(label, label.contains("非实时"))
        }
        val pages = sourceText("ui/Pages.kt")
        assertTrue("Skills 页必须按通道相位决定标题", pages.contains("gatewaySkillsSectionLabel(rpc.phase)"))
    }

    // ── 判据：已运行的失败不得写成未运行 ─────────────────────────────────────

    @Test fun officialDiagnosticBadge_failedRunIsNeverUndiagnosed() {
        assertEquals("未诊断", officialDiagnosticBadge(null))
        val failed = McpDiagnosticResult(
            stage = McpDiagnosticStage.HTTP_401,
            connected = false,
            message = "initialize 未通过",
            errorStage = "initialize",
            completedThrough = null,
        )
        assertEquals("诊断失败", officialDiagnosticBadge(failed))
        assertFalse(officialDiagnosticBadge(failed).contains("已连接"))
        val ok = McpDiagnosticResult(
            stage = McpDiagnosticStage.OK,
            connected = true,
            message = "ok",
            completedThrough = "tools/list",
        )
        assertEquals("已连接", officialDiagnosticBadge(ok))

        val mcp = sourceText("ui/Mcp.kt")
        assertTrue("诊断区必须走区分「未诊断 / 诊断失败 / 已连接」的徽标", mcp.contains("officialDiagnosticBadge("))
    }

    // ── 域 3「官网账户」：登录态不得由在线相位推断 ────────────────────────────

    @Test fun chatSourceLineNeverInfersBindingFromOnlinePhase() {
        val chat = sourceText("ui/Chat.kt")
        assertFalse("会话页不得再用在线相位写「已授权 / 未绑定」", chat.contains("model.account.hasAccess"))
        assertTrue("会话页必须读真实云端相位徽标", chat.contains("cloudStatusCopy(cloud).badge"))
        assertFalse("已登录但云端不可用时不得写成未绑定", chat.contains("\"未绑定\""))
    }

    // ── 域 4「任务进度」：网关没给 state 时不得编造运行态 ─────────────────────

    @Test fun desktopProgressWithoutGatewayState_reportsUnknownNeverRunning() = runBlocking {
        // 非 conforming 网关：progress 存在但没有 state 字段。
        val gateway = ProgressGateway("""{"progress":{"step":1,"total":3,"percent":40}}""")
        try {
            val model = pairedModelAt("http://127.0.0.1:${gateway.port}")
            assertTrue("假网关必须真的被读到（夹具=${gateway.failure.get()}）", model.desktop.refresh())

            val state = model.desktop.progress?.state.orEmpty()
            assertTrue("网关未返回 state 时必须写未知，实际：$state", state.contains("未知"))
            assertFalse("不可得的 state 不得编造成运行态：$state", state.contains("运行中"))

            val text = model.desktop.progressText()
            assertTrue("进度文案必须如实呈现未知：$text", text.contains("未知"))
            assertFalse("进度文案不得出现编造的运行态：$text", text.contains("运行中"))

            // 网关真给的字段仍须原样呈现，不得被未知口径吃掉。
            assertEquals(1, model.desktop.progress?.step ?: -1)
            assertEquals(3, model.desktop.progress?.total ?: -1)
            assertEquals(40, model.desktop.progress?.percent ?: -1)
        } finally {
            gateway.close()
        }
    }

    @Test fun desktopProgressWithGatewayState_keepsReportedStateVerbatim() = runBlocking {
        val gateway = ProgressGateway("""{"progress":{"state":"已完成","step":3,"total":3,"percent":100}}""")
        try {
            val model = pairedModelAt("http://127.0.0.1:${gateway.port}")
            assertTrue("假网关必须真的被读到（夹具=${gateway.failure.get()}）", model.desktop.refresh())

            assertEquals("已完成", model.desktop.progress?.state)
            assertFalse("网关真给了 state 时不得改写成未知", model.desktop.progressText().contains("未知"))
        } finally {
            gateway.close()
        }
    }

    // ── 域 4「上次同步」：不可得时不得留空尾巴 ────────────────────────────────

    @Test fun brainPairingReplyWithoutSync_saysUnknownNotEmptyTail() {
        val model = pairedModel()
        assertTrue(model.desktop.paired)
        assertEquals(0L, model.desktop.lastSync)

        val reply = Brain.respond(model, "配对")
        val tail = reply.text.substringAfter("上次同步：")
        assertTrue("还没有成功同步过时必须写未知：${reply.text}", tail.contains("未知"))
        assertTrue("「上次同步：」后面不得为空：${reply.text}", tail.isNotBlank())
        assertFalse("不得出现空尾巴「上次同步：」结尾：${reply.text}", reply.text.trimEnd().endsWith("上次同步："))
    }

    @Test fun brainPairingReplyWithSync_keepsRealTime() {
        val context = RuntimeEnvironment.getApplication()
        val prefs = context.getSharedPreferences("state-honesty-sync-${System.nanoTime()}", Context.MODE_PRIVATE)
        val vault = PrivateStore(context, Bridge())
        assertTrue(vault.write("desktopToken", "device-token-fixture"))
        val at = 1_700_000_000_000L
        prefs.edit().putString("desktopOrigin", "http://127.0.0.1:18790").putLong("desktopSync", at).commit()
        val model = AppModel(prefs, vault)
        assertEquals(at, model.desktop.lastSync)

        val reply = Brain.respond(model, "配对")
        assertTrue(reply.text, reply.text.contains("上次同步：" + fmtTime(at)))
        assertFalse("真同步过就不得写未知：${reply.text}", reply.text.contains("未知"))
    }
}
