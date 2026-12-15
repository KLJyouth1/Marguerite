package app.marguerite.phone

import android.content.Context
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
import java.io.InputStream
import java.io.OutputStream
import java.net.InetAddress
import java.net.ServerSocket
import java.security.MessageDigest
import java.util.Base64
import java.util.Collections
import java.util.concurrent.atomic.AtomicReference
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey

/**
 * 桌面会话回读的真通道测试：本地假网关（回环 WebSocket）+ 真 [AppModel] / [GatewayRpc]。
 *
 * 覆盖（每条都钉一条诚实纪律）：
 *  - 列表正常解析 + 成功回执才写「最近一次成功」；
 *  - 相位非 READY（握手被拒 / 网关不可达 / 通道中途断开）时不得留任何桌面会话行；
 *  - 权限不足 / 方法不开放 / 令牌失效 / 网关不可达四态可区分，权限不足**不清设备凭据**；
 *  - 设备被撤销后请求被拒（UNAUTHORIZED）且旧行作废；
 *  - 降级回执（DB 读失败、只剩台账兜底）保留真实行但不记成功；
 *  - 详情三来源各自报状态；通道断开后没发出去的方法记 Skipped，不得假装已读。
 *
 * 夹具自身的错（握手没成、帧写失败）记在 [FakeGateway.failure] 里，避免把坏夹具当产品缺陷。
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class DesktopSessionsGatewayTest {

    private companion object {
        val METHODS = listOf("sessions.list", "sessions.get", "sessions.timeline", "task.receipt")
        const val BREAK = "__BREAK__"
        const val LIST_PAYLOAD = """
        {"sessions":[
          {"key":"agent:main:webchat:abc","session":"agent:main:webchat:abc","sessionKey":"agent:main:webchat:abc",
           "title":"修一下登录页","summary":"修一下登录页","sessionKind":"chat","surface":"webchat",
           "messageCount":12,"updatedAt":1765700000000,"createdAt":1765600000000,"status":"idle","runStatus":"failed",
           "projectPath":"/work/proj","activeTask":null,
           "lastTask":{"taskId":"t-1","status":"failed","startedAtMs":1765699000000,"finishedAtMs":1765699500000},
           "terminalStatus":"failed","failure":{"code":"E42","class":"tool","message":"boom","atMs":1765699500000},
           "startedAtMs":1765699000000,"finishedAtMs":1765699500000,"attemptKnown":true,
           "live":{"known":false,"running":false},"lastActiveAt":1765699500000,"idleSeconds":3600},
          {"key":"agent:main:cli:only-key"}],
         "keys":["agent:main:webchat:abc","agent:main:cli:only-key"],"ok":true,"degraded":false,"error":null}
        """
    }

    private class Bridge : KeyBridge {
        private val keys = linkedMapOf<String, SecretKey>()
        override fun getOrCreate(alias: String): SecretKey = keys.getOrPut(alias) {
            KeyGenerator.getInstance("AES").apply { init(256) }.generateKey()
        }
        override fun delete(alias: String) { keys.remove(alias) }
    }

    private fun pairedModelAt(origin: String): Pair<AppModel, PrivateStore> {
        val context = RuntimeEnvironment.getApplication()
        val prefs = context.getSharedPreferences("desktop-sessions-${System.nanoTime()}", Context.MODE_PRIVATE)
        val vault = PrivateStore(context, Bridge())
        assertTrue(vault.write("desktopToken", "device-token-fixture"))
        prefs.edit().putString("desktopOrigin", origin).commit()
        return AppModel(prefs, vault) to vault
    }

    private fun okPayload(payload: String) = """{"type":"res","id":"__ID__","ok":true,"payload":$payload}"""

    private fun errFrame(code: String, message: String) =
        """{"type":"res","id":"__ID__","ok":false,"error":{"code":"$code","message":"$message"}}"""

    /** 极简假网关：WS 升级 → connect.challenge → connect 应答 → 逐条按方法回预置帧。 */
    private class FakeGateway(
        private val methods: List<String>,
        private val helloError: String? = null,
        private val responder: (String) -> String,
    ) : AutoCloseable {
        private val server = ServerSocket(0, 1, InetAddress.getByName("127.0.0.1"))
        val port: Int get() = server.localPort
        val failure = AtomicReference<String>()
        val received: MutableList<String> = Collections.synchronizedList(ArrayList<String>())

        private fun helloFrame(id: String): String =
            """{"type":"res","id":"$id","ok":true,"protocol":3,"features":{"methods":[${methods.joinToString(",") { "\"$it\"" }}]},""" +
                """"policy":{"tick_interval_ms":30000},"auth":{"principal":{"isOwner":false,"kind":"device",""" +
                """"deviceId":"dev-1","label":"test","scopes":["observe"]}}}"""

        private val worker = Thread {
            try {
                server.accept().use { socket ->
                    socket.soTimeout = 10_000
                    val input = socket.getInputStream()
                    val out = socket.getOutputStream()
                    val head = readHttpHead(input)
                    val key = head.firstOrNull { it.startsWith("Sec-WebSocket-Key:", ignoreCase = true) }
                        ?.substringAfter(':')?.trim().orEmpty()
                    val accept = Base64.getEncoder().encodeToString(
                        MessageDigest.getInstance("SHA-1")
                            .digest((key + "258EAFA5-E914-47DA-95CA-C5AB0DC85B11").toByteArray(Charsets.US_ASCII)),
                    )
                    out.write(
                        ("HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n" +
                            "Sec-WebSocket-Accept: $accept\r\n\r\n").toByteArray(Charsets.US_ASCII),
                    )
                    out.flush()
                    writeWsTextFrame(out, """{"type":"event","event":"connect.challenge","nonce":"n1"}""")
                    while (true) {
                        val text = readWsTextFrame(input) ?: break
                        val frame = Json.parseOrNull(text) as? JVal.JObj ?: continue
                        if (frame.str("type") != "req") continue
                        val id = frame.str("id").ifEmpty { "r0" }
                        val method = frame.str("method")
                        if (method == "connect") {
                            val body = helloError ?: helloFrame(id)
                            writeWsTextFrame(out, body.replace("__ID__", id))
                            if (helloError != null) break
                            continue
                        }
                        received += method
                        val body = responder(method)
                        if (body == "__BREAK__") break
                        writeWsTextFrame(out, body.replace("__ID__", id))
                    }
                }
            } catch (e: Exception) {
                failure.set("${e.javaClass.simpleName}: ${e.message}")
            }
        }.apply { isDaemon = true; start() }

        override fun close() { runCatching { server.close() } }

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

        /** 读一条文本帧；EOF / 关闭帧 / 半截帧一律返回 null（等价于「通道没了」）。 */
        private fun readWsTextFrame(input: InputStream): String? {
            val b0 = input.read()
            if (b0 < 0) return null
            val b1 = input.read()
            if (b1 < 0) return null
            if (b0 and 0x0F == 0x8) return null
            var len = b1 and 0x7F
            if (len == 126) {
                val hi = input.read()
                val lo = input.read()
                if (hi < 0 || lo < 0) return null
                len = (hi shl 8) or lo
            } else if (len == 127) {
                return null
            }
            val masked = b1 and 0x80 != 0
            val mask = ByteArray(4)
            if (masked) for (i in 0..3) mask[i] = input.read().toByte()
            val payload = ByteArray(len)
            var off = 0
            while (off < len) {
                val n = input.read(payload, off, len - off)
                if (n < 0) return null
                off += n
            }
            if (masked) for (i in payload.indices) payload[i] = (payload[i].toInt() xor mask[i and 3].toInt()).toByte()
            return String(payload, Charsets.UTF_8)
        }
    }

    // ---------- 列表 ----------

    @Test fun listReadbackKeepsReportedRowsAndStampsSuccess() {
        runBlocking {
            val gateway = FakeGateway(METHODS) { okPayload(LIST_PAYLOAD) }
            try {
                val (model, _) = pairedModelAt("http://127.0.0.1:${gateway.port}")
                val r = model.rpc.refreshDesktopSessions()
                assertTrue("假网关必须真的应答（夹具=${gateway.failure.get()}）：$r", r is RpcResult.Ok)
                assertEquals(RpcPhase.READY, model.rpc.phase)
                assertTrue(desktopSessionsVisible(model.rpc.phase))

                val snap = model.rpc.desktopSessions
                assertNotNull("真回执必须落到快照", snap)
                assertEquals(2, snap!!.rows.size)
                assertEquals("修一下登录页", snap.rows[0].title)
                assertEquals("failed", snap.rows[0].terminalStatus)
                assertNull("未知字段必须留未知", snap.rows[1].title)
                assertNull(model.rpc.desktopSessionsFailure)
                assertTrue("成功回执必须落时间戳", model.rpc.desktopSessionsLastSuccess > 0)
                assertTrue(gateway.received.contains("sessions.list"))
            } finally {
                gateway.close()
            }
        }
    }

    @Test fun degradedListKeepsLedgerRowsAndIsNotCountedAsSuccess() {
        runBlocking {
            // core `ok_frame` 会把 payload.ok=false 提升成帧级失败，同时保留原始 payload。
            val degraded = """{"type":"res","id":"__ID__","ok":false,"error":{"code":"INTERNAL","message":"读取会话数据库失败: boom"},""" +
                """"payload":{"sessions":[{"key":"agent:main:cli:x"}],"keys":["agent:main:cli:x"],"ok":false,"degraded":true,""" +
                """"error":"读取会话数据库失败: boom"}}"""
            val gateway = FakeGateway(METHODS) { degraded }
            try {
                val (model, _) = pairedModelAt("http://127.0.0.1:${gateway.port}")
                val r = model.rpc.refreshDesktopSessions()
                assertTrue(r is RpcResult.ServerError)
                val snap = model.rpc.desktopSessions
                assertNotNull("降级回执里的台账行不得丢", snap)
                assertEquals(1, snap!!.rows.size)
                assertEquals(false, snap.payloadOk)
                assertEquals("降级回执不得记成成功", 0L, model.rpc.desktopSessionsLastSuccess)
                assertEquals("INTERNAL", model.rpc.desktopSessionsFailure?.code)
                val line = desktopSessionsSyncLine(model.rpc.phase, snap, model.rpc.desktopSessionsLastSuccess)
                assertTrue(line, line.contains("降级"))
                assertFalse(line, line.contains("已回读"))
            } finally {
                gateway.close()
            }
        }
    }

    // ---------- 相位非 READY：一行都不给 ----------

    @Test fun handshakeRejectionAndDeadPortNeverExposeRows() {
        runBlocking {
            val rejected = FakeGateway(METHODS, helloError = errFrame("UNAUTHORIZED", "bad token")) { okPayload(LIST_PAYLOAD) }
            try {
                val (model, _) = pairedModelAt("http://127.0.0.1:${rejected.port}")
                val r = model.rpc.refreshDesktopSessions()
                assertTrue("握手被拒必须落 AuthRejected，实际 $r（夹具=${rejected.failure.get()}）", r === RpcResult.AuthRejected)
                assertEquals(RpcPhase.RPC_UNAUTHORIZED, model.rpc.phase)
                assertNull("相位非 READY 时不得留任何桌面会话行", model.rpc.desktopSessions)
                assertFalse(desktopSessionsVisible(model.rpc.phase))
                assertEquals("UNAUTHORIZED", model.rpc.desktopSessionsFailure?.code)
                assertEquals(0L, model.rpc.desktopSessionsLastSuccess)
            } finally {
                rejected.close()
            }

            val probe = ServerSocket(0, 1, InetAddress.getByName("127.0.0.1"))
            val deadPort = probe.localPort
            probe.close()
            val (model, _) = pairedModelAt("http://127.0.0.1:$deadPort")
            val r = model.rpc.refreshDesktopSessions()
            assertTrue("无监听端口必须落 Unreachable，实际 $r", r === RpcResult.Unreachable)
            assertEquals(RpcPhase.UNREACHABLE, model.rpc.phase)
            assertNull(model.rpc.desktopSessions)
            assertFalse(desktopSessionsVisible(model.rpc.phase))
            assertEquals("UNREACHABLE", model.rpc.desktopSessionsFailure?.code)
        }
    }

    @Test fun rowsAreDroppedWhenChannelDiesAfterASuccessfulRead() {
        runBlocking {
            var calls = 0
            val gateway = FakeGateway(METHODS) { method ->
                if (method != "sessions.list") okPayload("{}")
                else if (calls++ == 0) okPayload(LIST_PAYLOAD) else BREAK
            }
            try {
                val (model, _) = pairedModelAt("http://127.0.0.1:${gateway.port}")
                assertTrue(model.rpc.refreshDesktopSessions() is RpcResult.Ok)
                assertEquals(2, model.rpc.desktopSessions!!.rows.size)

                val second = model.rpc.refreshDesktopSessions()
                assertTrue("通道中途断开必须落 Unreachable，实际 $second", second === RpcResult.Unreachable)
                assertEquals(RpcPhase.UNREACHABLE, model.rpc.phase)
                assertNull("通道断开后旧行必须作废，不得沿用", model.rpc.desktopSessions)
                assertFalse(desktopSessionsVisible(model.rpc.phase))
            } finally {
                gateway.close()
            }
        }
    }

    // ---------- 四态可区分；权限不足不清凭据 ----------

    @Test fun fourFailureStatesStayDistinctAndScopeNeverClearsCredentials() {
        runBlocking {
            val scope = FakeGateway(METHODS) { errFrame("SCOPE_MISSING", "需要 observe 作用域") }
            val method = FakeGateway(METHODS) { errFrame("DEVICE_METHOD_NOT_ALLOWED", "未对设备开放") }
            val token = FakeGateway(METHODS) { errFrame("UNAUTHORIZED", "设备已撤销") }
            try {
                val (scopeModel, scopeVault) = pairedModelAt("http://127.0.0.1:${scope.port}")
                val scopeResult = scopeModel.rpc.refreshDesktopSessions()
                assertTrue(scopeResult is RpcResult.ServerError)
                assertEquals("SCOPE_MISSING", (scopeResult as RpcResult.ServerError).code)
                assertEquals("失败码必须原样记录，不得被当成令牌失效", "SCOPE_MISSING", scopeModel.rpc.desktopSessionsFailure?.code)
                assertNull(scopeModel.rpc.desktopSessions)
                assertEquals("权限不足不是通道故障", RpcPhase.READY, scopeModel.rpc.phase)
                assertTrue("权限不足不得清设备凭据", scopeModel.desktop.paired)
                assertEquals("device-token-fixture", scopeVault.read("desktopToken"))
                val scopeView = chatFailureView("SCOPE_MISSING", "", false, 0L)
                assertEquals(ChatFailureKind.SCOPE_INSUFFICIENT, scopeView.kind)
                assertFalse(scopeView.requiresRepair)
                assertFalse(scopeView.body, scopeView.body.contains("重新配对"))

                val (methodModel, methodVault) = pairedModelAt("http://127.0.0.1:${method.port}")
                val methodResult = methodModel.rpc.refreshDesktopSessions()
                assertEquals("DEVICE_METHOD_NOT_ALLOWED", (methodResult as RpcResult.ServerError).code)
                assertEquals("DEVICE_METHOD_NOT_ALLOWED", methodModel.rpc.desktopSessionsFailure?.code)
                assertNull(methodModel.rpc.desktopSessions)
                assertTrue("方法不开放同样不得清设备凭据", methodModel.desktop.paired)
                assertEquals("device-token-fixture", methodVault.read("desktopToken"))
                val methodView = chatFailureView("DEVICE_METHOD_NOT_ALLOWED", "", false, 0L)
                assertEquals(ChatFailureKind.METHOD_NOT_OPEN, methodView.kind)
                assertFalse(methodView.requiresRepair)

                val (tokenModel, _) = pairedModelAt("http://127.0.0.1:${token.port}")
                val tokenResult = tokenModel.rpc.refreshDesktopSessions()
                assertTrue("UNAUTHORIZED 必须落 AuthRejected", tokenResult === RpcResult.AuthRejected)
                assertEquals("UNAUTHORIZED", tokenModel.rpc.desktopSessionsFailure?.code)
                assertEquals(RpcPhase.RPC_UNAUTHORIZED, tokenModel.rpc.phase)
                assertNull(tokenModel.rpc.desktopSessions)
                val tokenView = chatFailureView("UNAUTHORIZED", "", false, 0L)
                assertEquals(ChatFailureKind.TOKEN_INVALID, tokenView.kind)
                assertTrue("只有令牌失效才引导重新配对", tokenView.requiresRepair)

                val probe = ServerSocket(0, 1, InetAddress.getByName("127.0.0.1"))
                val deadPort = probe.localPort
                probe.close()
                val (deadModel, deadVault) = pairedModelAt("http://127.0.0.1:$deadPort")
                assertTrue(deadModel.rpc.refreshDesktopSessions() === RpcResult.Unreachable)
                assertEquals("UNREACHABLE", deadModel.rpc.desktopSessionsFailure?.code)
                assertNull(deadModel.rpc.desktopSessions)
                assertTrue("网关不可达不得清设备凭据", deadModel.desktop.paired)
                assertEquals("device-token-fixture", deadVault.read("desktopToken"))
                val deadView = chatFailureView("UNREACHABLE", "", false, 0L)
                assertEquals(ChatFailureKind.GATEWAY_UNREACHABLE, deadView.kind)
                assertFalse(deadView.requiresRepair)

                assertEquals(
                    "四种失败必须两两可区分",
                    4,
                    listOf(scopeView.kind, methodView.kind, tokenView.kind, deadView.kind).distinct().size,
                )
                assertEquals(
                    4,
                    listOf(scopeView.title, methodView.title, tokenView.title, deadView.title).distinct().size,
                )
            } finally {
                scope.close()
                method.close()
                token.close()
            }
        }
    }

    // ---------- 撤销后请求被拒 ----------

    @Test fun revokedDeviceRequestIsRejectedAndOldRowsDisappear() {
        runBlocking {
            var calls = 0
            val gateway = FakeGateway(METHODS) { method ->
                if (method != "sessions.list") okPayload("{}")
                else if (calls++ == 0) okPayload(LIST_PAYLOAD) else errFrame("UNAUTHORIZED", "设备已被撤销")
            }
            try {
                val (model, _) = pairedModelAt("http://127.0.0.1:${gateway.port}")
                assertTrue(model.rpc.refreshDesktopSessions() is RpcResult.Ok)
                assertEquals(2, model.rpc.desktopSessions!!.rows.size)

                val second = model.rpc.refreshDesktopSessions()
                assertTrue("撤销后请求必须被拒，实际 $second", second === RpcResult.AuthRejected)
                assertEquals(RpcPhase.RPC_UNAUTHORIZED, model.rpc.phase)
                assertNull("被拒后不得沿用旧行", model.rpc.desktopSessions)
                assertEquals("UNAUTHORIZED", model.rpc.desktopSessionsFailure?.code)
                val view = chatFailureView("UNAUTHORIZED", "", false, model.rpc.desktopSessionsLastSuccess)
                assertTrue(view.requiresRepair)
                assertEquals(ChatFailureAction.OPEN_PAIRING, view.action)
            } finally {
                gateway.close()
            }
        }
    }

    // ---------- 详情三来源 ----------

    @Test fun detailSourcesReportIndependentlyAndNeverFakeTheFailedOne() {
        runBlocking {
            val gateway = FakeGateway(METHODS) { method ->
                when (method) {
                    "sessions.get" -> okPayload(
                        """{"ok":true,"session":{"key":"agent:main:webchat:abc","title":"修一下登录页","surface":"webchat",""" +
                            """"messageCount":12,"createdAt":1765600000000,"updatedAt":1765700000000,"status":"idle"}}""",
                    )
                    "sessions.timeline" -> errFrame("METHOD_NOT_FOUND", "no such method")
                    "task.receipt" -> okPayload(
                        """{"ok":true,"session":{"key":"agent:main:webchat:abc"},"terminalStatus":"unverified",""" +
                            """"delivery":{"status":"not_delivered"},"verification":{"status":"unverified","passedChecks":0,"totalChecks":0},""" +
                            """"counts":{"toolCalls":2},"scope":{"degraded":true},"unattested":[{"code":"no_verification"}]}""",
                    )
                    else -> errFrame("METHOD_NOT_FOUND", "unexpected method")
                }
            }
            try {
                val (model, _) = pairedModelAt("http://127.0.0.1:${gateway.port}")
                val detail = model.rpc.loadDesktopSessionDetail("agent:main:webchat:abc")
                assertTrue(detail.meta is DesktopRead.Ok)
                assertEquals("修一下登录页", (detail.meta as DesktopRead.Ok).value.title)
                val timeline = detail.timeline
                assertTrue("时间轴方法不存在必须如实失败", timeline is DesktopRead.Failed)
                assertEquals("METHOD_NOT_FOUND", (timeline as DesktopRead.Failed).code)
                assertTrue(detail.receipt is DesktopRead.Ok)
                assertEquals("unverified", (detail.receipt as DesktopRead.Ok).value.terminalStatus)
                assertEquals("not_delivered", (detail.receipt as DesktopRead.Ok).value.deliveryStatus)
                assertEquals(detail, model.rpc.desktopDetail)
                assertTrue(gateway.received.containsAll(listOf("sessions.get", "sessions.timeline", "task.receipt")))
            } finally {
                gateway.close()
            }
        }
    }

    @Test fun detailStopsAfterChannelBreaksAndNeverClaimsUnsentReads() {
        runBlocking {
            val gateway = FakeGateway(METHODS) { method ->
                when (method) {
                    "sessions.list" -> okPayload(LIST_PAYLOAD)
                    "sessions.get" -> BREAK
                    else -> okPayload("{}")
                }
            }
            try {
                val (model, _) = pairedModelAt("http://127.0.0.1:${gateway.port}")
                assertTrue(model.rpc.refreshDesktopSessions() is RpcResult.Ok)
                assertEquals(2, model.rpc.desktopSessions!!.rows.size)

                val detail = model.rpc.loadDesktopSessionDetail("k")
                val meta = detail.meta
                assertTrue("通道断开必须如实失败", meta is DesktopRead.Failed)
                assertEquals("UNREACHABLE", (meta as DesktopRead.Failed).code)
                assertTrue("没发出去的方法必须记 Skipped", detail.timeline is DesktopRead.Skipped)
                assertTrue(detail.receipt is DesktopRead.Skipped)
                assertEquals(listOf("sessions.list", "sessions.get"), gateway.received.toList())
                // 详情读取把通道打断后，列表的旧行必须一并作废（不得沿用旧回包）。
                assertEquals(RpcPhase.UNREACHABLE, model.rpc.phase)
                assertNull("通道断开后旧列表行必须作废", model.rpc.desktopSessions)
            } finally {
                gateway.close()
            }
        }
    }
}
