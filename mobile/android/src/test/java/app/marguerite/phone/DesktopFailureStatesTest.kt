package app.marguerite.phone

import android.content.Context
import app.marguerite.phone.ui.DeviceTone
import app.marguerite.phone.ui.readDesktopDevice
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import java.io.File
import java.io.InputStream
import java.io.OutputStream
import java.net.InetAddress
import java.net.ServerSocket
import java.security.MessageDigest
import java.util.Base64
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey

/**
 * 桌面对话失败的四态可区分性：档位不足 / 方法不开放 / 令牌失效 / 网关不可达。
 *
 * 纪律（每条用例都在钉它）：
 * - 权限不足（SCOPE_MISSING / DEVICE_METHOD_NOT_ALLOWED）**不得**清设备凭据、**不得**引导重新配对；
 * - 只有 UNAUTHORIZED 才引导重新签发配对码；
 * - UNREACHABLE 必须写失败 + 最近一次成功时间，且不得沿用旧心跳显示在线；
 * - 激活阶段的真实 code 不能被塌缩成 DESKTOP_ACTIVATE_FAILED；
 * - 任何用户可见字符串（含 ui/Models.kt）都不得再声称「设备令牌不能驱动 /ws」；
 * - 设备页在 RPC 通道 UNREACHABLE / RPC_UNAUTHORIZED 时不得凭心跳断言在线。
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class DesktopFailureStatesTest {
    private class Bridge : KeyBridge {
        private val keys = linkedMapOf<String, SecretKey>()
        override fun getOrCreate(alias: String): SecretKey = keys.getOrPut(alias) {
            KeyGenerator.getInstance("AES").apply { init(256) }.generateKey()
        }
        override fun delete(alias: String) { keys.remove(alias) }
    }

    /** 脚本化网关：激活与发送各返回一个预置判决，四种失败各一条用例。 */
    private class ScriptedGateway(
        private val activate: RpcResult,
        private val send: RpcResult,
    ) : DesktopRpcGateway {
        val calls = mutableListOf<String>()
        override val statusText: String = "连不上桌面网关（http://127.0.0.1:18790）。"
        override suspend fun invokeForModel(method: String, params: JVal, timeoutMs: Long): RpcResult {
            calls += method
            return when (method) {
                "models.profiles.set_active" -> activate
                "chat.send" -> send
                else -> RpcResult.Unreachable
            }
        }
        override suspend fun awaitTerminalEvent(sessionKey: String, taskId: String, timeoutMs: Long): DesktopTerminalEvent =
            DesktopTerminalEvent.Disconnected
    }

    private fun fixture(activate: RpcResult, send: RpcResult): Triple<AppModel, PrivateStore, ScriptedGateway> {
        val context = RuntimeEnvironment.getApplication()
        val prefs = context.getSharedPreferences("failure-states-${System.nanoTime()}", Context.MODE_PRIVATE)
        val vault = PrivateStore(context, Bridge())
        assertTrue(vault.write("desktopToken", "device-token-fixture"))
        prefs.edit().putString("desktopOrigin", "http://127.0.0.1:18790").commit()
        return Triple(AppModel(prefs, vault), vault, ScriptedGateway(activate, send))
    }

    private fun desktopRequest(session: Session) = TurnRequest(
        session = session,
        userText = "hello",
        history = listOf(ChatModelMessage("user", "hello")),
        selection = ModelSelection(ModelSource.DESKTOP, "m1", "profile-1", "Desktop", acknowledgeDesktopSwitch = true),
        ownerUserId = "local",
        requestId = "req-1",
    )

    private suspend fun runDesktop(model: AppModel, gateway: ScriptedGateway): TurnOutcome.Failure {
        val outcome = ModelTurnRouter(model, model.rpc, desktop = DesktopChatBridge(gateway))
            .run(desktopRequest(model.newSession("s")))
        assertTrue("桌面失败必须落成 Failure，实际是 $outcome", outcome is TurnOutcome.Failure)
        return outcome as TurnOutcome.Failure
    }

    private val activated = RpcResult.Ok(JVal.obj("ok" to JVal.bool(true)))

    @Test fun scopeMissingKeepsPairingCredentialsAndGuidesUpgrade() = runBlocking {
        val (model, vault, gateway) = fixture(
            activate = activated,
            send = RpcResult.ServerError(
                "SCOPE_MISSING",
                "`chat.send` 需要 `interact` 作用域，本设备当前只有 [observe]；请在桌面端「连接设备」里把它升档",
                JVal.EMPTY_OBJ,
            ),
        )
        val failure = runDesktop(model, gateway)

        assertEquals("SCOPE_MISSING", failure.code)
        assertFalse(failure.accepted)
        // 权限不足：设备凭据必须原样留着，重新配对毫无用处。
        assertTrue("权限不足不得清除设备凭据", model.desktop.paired)
        assertEquals("device-token-fixture", vault.read("desktopToken"))

        val view = chatFailureView(failure.code, failure.message, failure.accepted, 0L)
        assertEquals(ChatFailureKind.SCOPE_INSUFFICIENT, view.kind)
        assertFalse(view.requiresRepair)
        assertEquals(ChatFailureAction.OPEN_DEVICE_STATUS, view.action)
        assertTrue(view.body, view.body.contains("升档"))
        assertTrue(view.body, view.body.contains("桌面"))
        assertTrue(view.body, view.body.contains("配对仍然有效"))
        assertFalse(view.body, view.body.contains("重新签发配对码"))
        assertFalse(view.body, view.body.contains("重新配对"))
    }

    @Test fun deviceMethodNotAllowedKeepsPairingAndTellsDesktopOperation() = runBlocking {
        // 真实情形：models.profiles.set_active 不在 scope_map 里，设备令牌会被判 DEVICE_METHOD_NOT_ALLOWED。
        val (model, vault, gateway) = fixture(
            activate = RpcResult.ServerError(
                "DEVICE_METHOD_NOT_ALLOWED",
                "设备令牌不能调用 `models.profiles.set_active`（未对设备开放；请在桌面端用主令牌发起）",
                JVal.EMPTY_OBJ,
            ),
            send = activated,
        )
        val failure = runDesktop(model, gateway)

        // 激活阶段的真实 code 不能被塌缩成 DESKTOP_ACTIVATE_FAILED。
        assertEquals("DEVICE_METHOD_NOT_ALLOWED", failure.code)
        assertFalse(failure.accepted)
        assertTrue("方法不开放同样不得清除设备凭据", model.desktop.paired)
        assertEquals("device-token-fixture", vault.read("desktopToken"))

        val view = chatFailureView(failure.code, failure.message, failure.accepted, 0L)
        assertEquals(ChatFailureKind.METHOD_NOT_OPEN, view.kind)
        assertFalse(view.requiresRepair)
        assertEquals(ChatFailureAction.OPEN_DEVICE_STATUS, view.action)
        assertTrue(view.body, view.body.contains("桌面端直接操作"))
        assertFalse(view.body, view.body.contains("重新签发配对码"))
        assertFalse(view.body, view.body.contains("重新配对"))
    }

    @Test fun unauthorizedGuidesRepairAndNamesTokenStates() = runBlocking {
        val (model, _, gateway) = fixture(activate = activated, send = RpcResult.AuthRejected)
        val failure = runDesktop(model, gateway)

        assertEquals("UNAUTHORIZED", failure.code)
        assertFalse(failure.accepted)

        val view = chatFailureView(failure.code, failure.message, failure.accepted, 0L)
        assertEquals(ChatFailureKind.TOKEN_INVALID, view.kind)
        assertTrue("只有令牌失效才引导重新配对", view.requiresRepair)
        assertEquals(ChatFailureAction.OPEN_PAIRING, view.action)
        assertEquals("重新配对", view.actionLabel)
        assertTrue(view.body, view.body.contains("重新签发配对码"))
        assertTrue(view.body, view.body.contains("已被撤销"))
        assertTrue(view.body, view.body.contains("已换发"))
    }

    @Test fun unreachableShowsFailureAndLastSuccessWithoutOnlineClaim() = runBlocking {
        val (model, _, gateway) = fixture(activate = activated, send = RpcResult.Unreachable)
        val failure = runDesktop(model, gateway)

        assertEquals("UNREACHABLE", failure.code)
        assertFalse(failure.accepted)

        val lastSuccess = 1_700_000_000_000L
        val view = chatFailureView(failure.code, failure.message, failure.accepted, lastSuccess)
        assertEquals(ChatFailureKind.GATEWAY_UNREACHABLE, view.kind)
        assertFalse(view.requiresRepair)
        assertEquals(ChatFailureAction.OPEN_DEVICE_STATUS, view.action)
        assertTrue(view.body, view.body.contains("最近一次成功"))
        assertTrue(view.body, view.body.contains(fmtTime(lastSuccess, "MM月dd日 HH:mm:ss")))
        // 旧心跳不得被当成「在线」。
        assertFalse(view.body, view.body.contains("在线"))
        assertFalse(view.title, view.title.contains("在线"))

        val never = chatFailureView("UNREACHABLE", "", false, 0L)
        assertTrue(never.body, never.body.contains("从未成功过"))
    }

    @Test fun fourStatesAreDistinguishableAndAcceptedSemanticsSurvive() {
        val scope = chatFailureView("SCOPE_MISSING", "raw", false, 0L)
        val method = chatFailureView("DEVICE_METHOD_NOT_ALLOWED", "raw", false, 0L)
        val token = chatFailureView("UNAUTHORIZED", "raw", false, 0L)
        val unreachable = chatFailureView("UNREACHABLE", "raw", false, 0L)

        assertEquals(4, listOf(scope.kind, method.kind, token.kind, unreachable.kind).distinct().size)
        assertEquals(4, listOf(scope.title, method.title, token.title, unreachable.title).distinct().size)
        assertEquals(4, listOf(scope.body, method.body, token.body, unreachable.body).distinct().size)
        assertTrue(token.requiresRepair)
        assertFalse(scope.requiresRepair)
        assertFalse(method.requiresRepair)
        assertFalse(unreachable.requiresRepair)
        assertEquals(ChatFailureAction.OPEN_PAIRING, token.action)

        // accepted 语义：桌面已接受本轮时，重试前必须先核对，不得盲目重发。
        val accepted = chatFailureView("RESULT_UNCONFIRMED", "桌面已接受本轮", true, 0L)
        assertTrue(accepted.accepted)
        assertTrue(accepted.body, accepted.body.contains("桌面已接受本轮"))
        assertTrue(accepted.body, accepted.body.contains("避免重复发送"))

        // 未知 code 保留原始 message，不粉饰、不编造入口。
        val other = chatFailureView("WEIRD_CODE", "原始服务端消息", false, 0L)
        assertEquals(ChatFailureKind.OTHER, other.kind)
        assertTrue(other.body, other.body.contains("原始服务端消息"))
        assertEquals(ChatFailureAction.NONE, other.action)
    }

    @Test fun noUserVisibleStringClaimsDeviceTokenCannotDriveWs() {
        val forbidden = listOf(
            "设备令牌不能驱动",
            "不能驱动 /ws",
            "不能驱动/ws",
            "令牌不能驱动",
            "需要桌面端开放受控 RPC",
            "签发网关主令牌",
            // 同族过期口径：把「设备令牌进不了 /ws」说成可能无权 / 不能 / 无法访问。
            "无权访问 /ws",
            "无权访问/ws",
            "不能访问 /ws",
            "不能访问/ws",
            "无法驱动 /ws",
            "无法访问 /ws",
        )
        val root = listOf(
            File("src/main/java/app/marguerite/phone"),
            File("mobile/android/src/main/java/app/marguerite/phone"),
        ).firstOrNull { it.isDirectory }
        assertTrue("找不到源码根（工作目录 ${File(".").absolutePath}）", root != null)
        val sources = root!!
        val offenders = ArrayList<String>()
        val scanned = ArrayList<String>()
        sources.walkTopDown().filter { it.isFile && it.extension == "kt" }.forEach { file ->
            scanned += file.name
            file.readLines(Charsets.UTF_8).forEachIndexed { index, raw ->
                val line = raw.trim()
                if (line.startsWith("//") || line.startsWith("*") || line.startsWith("/*")) return@forEachIndexed
                forbidden.filter { line.contains(it) }.forEach { hit ->
                    offenders += "${file.name}:${index + 1} 命中过期断言「$hit」"
                }
            }
        }
        // 扫描范围必须真的覆盖到 ui/Models.kt（路径解析坏掉时这里会红，而不是静默少扫）。
        assertTrue("扫描未覆盖 ui/Models.kt（本次扫描 ${scanned.size} 个文件）", scanned.contains("Models.kt"))
        val modelsFile = File(sources, "ui/Models.kt")
        assertTrue("找不到 ui/Models.kt", modelsFile.isFile)
        forbidden.filter { modelsFile.readText(Charsets.UTF_8).contains(it) }.forEach { hit ->
            offenders += "ui/Models.kt 命中过期断言「$hit」"
        }
        // 运行期真正会渲染给用户的字符串同样不许出现。
        listOf(
            rpcErrorText("UNAUTHORIZED", ""),
            desktopProfileRpcError("SCOPE_MISSING", "denied"),
            desktopProfileRpcError("DEVICE_METHOD_NOT_ALLOWED", "denied"),
            chatFailureView("SCOPE_MISSING", "", false, 0L).body,
            chatFailureView("DEVICE_METHOD_NOT_ALLOWED", "", false, 0L).body,
            chatFailureView("UNAUTHORIZED", "", false, 0L).body,
            chatFailureView("UNREACHABLE", "", false, 0L).body,
        ).forEach { text ->
            forbidden.filter { text.contains(it) }.forEach { offenders += "运行期文案命中「$it」：$text" }
        }
        assertTrue(
            "用户可见字符串里不得再声称「设备令牌不能驱动 /ws」：\n" + offenders.joinToString("\n"),
            offenders.isEmpty(),
        )
        // 会话页必须真的走映射，而不是继续直接渲染服务端原文。
        val chat = File(sources, "ui/Chat.kt")
        assertTrue("Chat.kt 必须用 chatFailureView 呈现四态", chat.readText(Charsets.UTF_8).contains("chatFailureView("))
    }

    // ---------- 设备页：RPC 通道被挡住时不得凭心跳断言在线 ----------

    /** 极简假网关：完成 WS 升级 → 发 connect.challenge → 读 connect req → 回预置 res 帧。 */
    private class FakeWsServer(private val resFrame: String) : AutoCloseable {
        private val server = ServerSocket(0, 1, InetAddress.getByName("127.0.0.1"))
        val port: Int get() = server.localPort
        /** 夹具自身出错时留痕，避免把「假网关坏了」误判成产品缺陷。 */
        val failure = java.util.concurrent.atomic.AtomicReference<String>()
        private val worker = Thread {
            try {
                server.accept().use { socket ->
                    val input = socket.getInputStream()
                    val out = socket.getOutputStream()
                    val head = readHttpHead(input)
                    val key = head.firstOrNull { it.startsWith("Sec-WebSocket-Key:", ignoreCase = true) }
                        ?.substringAfter(':')?.trim().orEmpty()
                    val accept = Base64.getEncoder().encodeToString(
                        MessageDigest.getInstance("SHA-1")
                            .digest((key + "258EAFA5-E914-47DA-95CA-C5AB0DC85B11").toByteArray(Charsets.US_ASCII)),
                    )
                    out.write((
                        "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n" +
                            "Sec-WebSocket-Accept: $accept\r\n\r\n"
                        ).toByteArray(Charsets.US_ASCII),
                    )
                    out.flush()
                    writeWsTextFrame(out, """{"type":"event","event":"connect.challenge","nonce":"n1"}""")
                    val request = readWsTextFrame(input)
                    val id = (Json.parseOrNull(request) as? JVal.JObj)?.str("id").orEmpty().ifEmpty { "r1" }
                    writeWsTextFrame(out, resFrame.replace("__ID__", id))
                    Thread.sleep(1_000)
                }
            } catch (e: Exception) {
                failure.set("${e.javaClass.simpleName}: ${e.message}")
            }
        }.apply { isDaemon = true; start() }

        override fun close() { runCatching { server.close() } }
    }

    private fun pairedModelAt(origin: String): AppModel {
        val context = RuntimeEnvironment.getApplication()
        val prefs = context.getSharedPreferences("device-guard-${System.nanoTime()}", Context.MODE_PRIVATE)
        val vault = PrivateStore(context, Bridge())
        assertTrue(vault.write("desktopToken", "device-token-fixture"))
        prefs.edit().putString("desktopOrigin", origin).commit()
        return AppModel(prefs, vault)
    }

    /** 造一个「心跳新鲜且成功」的状态：没有相位守卫时设备页会显示「在线（心跳新鲜）」。 */
    private fun freshHeartbeat(): Long {
        BridgeCtl.running = true
        BridgeCtl.lastBeat = now()
        BridgeCtl.lastBeatOk = true
        BridgeCtl.lastAttempt = BridgeCtl.lastBeat
        BridgeCtl.lastError = ""
        BridgeCtl.consecutiveFails = 0
        return BridgeCtl.lastBeat
    }

    private fun assertBlockedReading(model: AppModel, phase: RpcPhase) {
        val beat = freshHeartbeat()
        val reading = readDesktopDevice(model)
        assertFalse("RPC 相位 ${phase.label()} 时设备页不得断言在线：${reading.online}", reading.online.contains("在线"))
        assertTrue(reading.online, reading.online.contains(phase.label()))
        assertTrue(reading.online, reading.online.contains(fmtTime(beat, "MM月dd日 HH:mm:ss")))
        assertEquals(DeviceTone.OFF, reading.tone)
        // 通道状态与最近心跳仍然如实显示。
        assertEquals(model.rpc.statusText, reading.rows.first { it.first == "RPC 通道" }.second)
        assertEquals(fmtTime(beat, "MM月dd日 HH:mm:ss"), reading.rows.first { it.first == "最后成功心跳" }.second)
        // 「本机档位」行不受影响。
        assertTrue(reading.rows.any { it.first == "本机档位" })
    }

    @Test fun devicePageNeverClaimsOnlineWhenRpcChannelIsBlocked() = runBlocking {
        // 1) RPC_UNAUTHORIZED：假网关完成 WS 升级后对 connect 回 UNAUTHORIZED。
        val server = FakeWsServer("""{"type":"res","id":"__ID__","ok":false,"error":{"code":"UNAUTHORIZED","message":"bad token"}}""")
        try {
            val model = pairedModelAt("http://127.0.0.1:${server.port}")
            val rejected = model.rpc.invokeForModel("chat.send", JVal.EMPTY_OBJ, 3_000)
            assertTrue(
                "假网关必须让握手落到 AuthRejected，实际 $rejected（phase=${model.rpc.phase} status=${model.rpc.statusText} 夹具=${server.failure.get()}）",
                rejected === RpcResult.AuthRejected,
            )
            assertEquals(RpcPhase.RPC_UNAUTHORIZED, model.rpc.phase)
            assertBlockedReading(model, RpcPhase.RPC_UNAUTHORIZED)
        } finally {
            server.close()
        }

        // 2) UNREACHABLE：地址上没有进程在监听。
        val probe = ServerSocket(0, 1, InetAddress.getByName("127.0.0.1"))
        val deadPort = probe.localPort
        probe.close()
        val unreachable = pairedModelAt("http://127.0.0.1:$deadPort")
        val result = unreachable.rpc.invokeForModel("chat.send", JVal.EMPTY_OBJ, 3_000)
        assertTrue("无监听端口必须落到 Unreachable，实际 $result", result === RpcResult.Unreachable)
        assertEquals(RpcPhase.UNREACHABLE, unreachable.rpc.phase)
        assertBlockedReading(unreachable, RpcPhase.UNREACHABLE)

        // 3) 相位没被挡住时，既有诚实口径不得被误伤。
        val idle = pairedModelAt("http://127.0.0.1:18790")
        freshHeartbeat()
        val reading = readDesktopDevice(idle)
        assertEquals("在线（心跳新鲜）", reading.online)
        assertEquals(DeviceTone.OK, reading.tone)
    }
}

private fun readHttpHead(input: InputStream): List<String> {
    val lines = ArrayList<String>()
    val sb = StringBuilder()
    while (true) {
        val c = input.read()
        if (c < 0) break
        if (c == '\n'.code) {
            val line = sb.toString().trimEnd('\r')
            sb.setLength(0)
            lines += line
            if (line.isEmpty()) break
        } else sb.append(c.toChar())
    }
    return lines
}

private fun writeWsTextFrame(out: OutputStream, text: String) {
    val payload = text.toByteArray(Charsets.UTF_8)
    require(payload.size <= 0xFFFF) { "测试帧不写扩展长度" }
    val header = ArrayList<Byte>()
    header.add(0x81.toByte())
    if (payload.size < 126) {
        header.add(payload.size.toByte())
    } else {
        header.add(126.toByte())
        header.add(((payload.size shr 8) and 0xFF).toByte())
        header.add((payload.size and 0xFF).toByte())
    }
    out.write(header.toByteArray())
    out.write(payload)
    out.flush()
}

private fun readWsTextFrame(input: InputStream): String {
    val b0 = input.read()
    val b1 = input.read()
    require(b0 >= 0 && b1 >= 0) { "通道在客户端帧之前就断了" }
    var len = b1 and 0x7F
    require(len != 127) { "测试帧不读 64 位长度" }
    if (len == 126) len = (input.read() shl 8) or input.read()
    val masked = b1 and 0x80 != 0
    val mask = ByteArray(4)
    if (masked) for (i in 0..3) mask[i] = input.read().toByte()
    val payload = ByteArray(len)
    var off = 0
    while (off < len) {
        val n = input.read(payload, off, len - off)
        if (n < 0) break
        off += n
    }
    if (masked) for (i in payload.indices) payload[i] = (payload[i].toInt() xor mask[i and 3].toInt()).toByte()
    return String(payload, Charsets.UTF_8)
}
