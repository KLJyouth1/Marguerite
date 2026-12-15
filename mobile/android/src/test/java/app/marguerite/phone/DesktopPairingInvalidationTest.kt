package app.marguerite.phone

import android.content.Context
import android.content.SharedPreferences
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
import java.io.BufferedInputStream
import java.io.File
import java.io.InputStream
import java.io.OutputStream
import java.net.InetAddress
import java.net.ServerSocket
import java.security.MessageDigest
import java.util.Base64
import java.util.Collections
import java.util.concurrent.ConcurrentLinkedQueue
import java.util.concurrent.atomic.AtomicReference
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey

/**
 * 配对凭据失效的统一口径（HTTP 401/403 与 RPC UNAUTHORIZED 两条路径）。
 *
 * 每条用例钉一条判据：
 * - 鉴权失败 → 落**持久化**的「配对已失效」标记，**令牌与其它本机数据原样保留**；
 * - 失效后界面不得再显示「已配对 / 在线」，且必须与「未配对」可区分；
 * - 权限不足（SCOPE_MISSING / DEVICE_METHOD_NOT_ALLOWED / HTTP 403 scope_missing）**不得**落标记；
 * - 没带设备令牌的 401（探测 / 配对码兑换）不是本机凭据的判决，**不得**标记也**不得**动令牌；
 * - 重新配对成功后标记必须清除；凭据被网关重新接受（真实回执）时同样清除；
 * - 官网云端登录不受影响（失效标记只针对桌面配对）。
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class DesktopPairingInvalidationTest {

    private class Bridge : KeyBridge {
        private val keys = linkedMapOf<String, SecretKey>()
        override fun getOrCreate(alias: String): SecretKey = keys.getOrPut(alias) {
            KeyGenerator.getInstance("AES").apply { init(256) }.generateKey()
        }
        override fun delete(alias: String) { keys.remove(alias) }
    }

    private class Fixture(val model: AppModel, val prefs: SharedPreferences, val vault: PrivateStore)

    private fun fixture(tag: String, origin: String, paired: Boolean): Fixture {
        val context = RuntimeEnvironment.getApplication()
        val prefs = context.getSharedPreferences("pairing-invalidation-$tag-${System.nanoTime()}", Context.MODE_PRIVATE)
        val vault = PrivateStore(context, Bridge())
        // 空值即删除：未配对夹具必须真的没有令牌（sealed prefs 在本 JVM 内跨夹具共享）。
        assertTrue(vault.write("desktopToken", if (paired) "device-token-fixture" else ""))
        prefs.edit().putString("desktopOrigin", origin).commit()
        return Fixture(AppModel(prefs, vault), prefs, vault)
    }

    private fun resetHeartbeat() {
        BridgeCtl.running = false
        BridgeCtl.lastBeat = 0L
        BridgeCtl.lastAttempt = 0L
        BridgeCtl.lastBeatOk = false
        BridgeCtl.lastError = ""
        BridgeCtl.consecutiveFails = 0
        BridgeCtl.self = null
    }

    private fun errFrame(code: String, message: String) =
        """{"type":"res","id":"__ID__","ok":false,"error":{"code":"$code","message":"$message"}}"""

    private fun assertMarkedAndTokenKept(fx: Fixture, where: String) {
        assertTrue("$where：鉴权失败必须落失效标记", fx.model.desktop.pairingInvalid)
        assertTrue("$where：标记必须真的落盘", fx.prefs.getBoolean(DesktopLink.KEY_PAIRING_INVALID, false))
        assertTrue("$where：令牌必须原样保留", fx.model.desktop.credentialPresent)
        assertEquals("$where：令牌不得被销毁", "device-token-fixture", fx.vault.read("desktopToken"))
        assertFalse("$where：失效后不得再算已配对", fx.model.desktop.paired)
        val restarted = AppModel(fx.prefs, fx.vault)
        assertTrue("$where：标记必须跨重启有效", restarted.desktop.pairingInvalid)
        assertFalse("$where：重启后不得再算已配对", restarted.desktop.paired)
        assertEquals("$where：重启不得丢令牌", "device-token-fixture", fx.vault.read("desktopToken"))
        assertTrue("$where：重启后的提示必须仍是「需重新配对」", restarted.desktop.notice.startsWith("桌面配对凭据已失效"))
        resetHeartbeat()
        val reading = readDesktopDevice(restarted)
        assertFalse("$where：界面不得再显示已配对（${reading.online}）", reading.online.contains("已配对"))
        assertFalse("$where：界面不得再显示在线（${reading.online}）", reading.online.contains("在线"))
        assertEquals("$where：失效必须标红", DeviceTone.OFF, reading.tone)
        val state = reading.rows.first { it.first == "配对状态" }.second
        assertTrue("$where：配对状态必须写已失效（$state）", state.contains("已失效"))
        val unpaired = fixture("unpaired-compare", restarted.desktop.origin, paired = false)
        resetHeartbeat()
        val unpairedReading = readDesktopDevice(unpaired.model)
        assertTrue(unpairedReading.rows.first { it.first == "配对状态" }.second.contains("未配对"))
        assertTrue("$where：未配对与已失效必须可区分", unpairedReading.online != reading.online)
    }

    private fun assertNeverMarked(fx: Fixture, where: String) {
        assertFalse("$where：权限不足不得落失效标记", fx.model.desktop.pairingInvalid)
        assertFalse("$where：权限不足不得写盘", fx.prefs.getBoolean(DesktopLink.KEY_PAIRING_INVALID, false))
        assertTrue("$where：权限不足必须仍是已配对", fx.model.desktop.paired)
        assertEquals("$where：权限不足不得动令牌", "device-token-fixture", fx.vault.read("desktopToken"))
    }

    // ---------- HTTP 路径 ----------

    @Test fun httpUnauthorizedMarksInvalidKeepsTokenAndNeverShowsPaired() = runBlocking {
        val gateway = HttpFixture()
        try {
            gateway.enqueue(401, """{"error":"access_denied","code":"revoked","message":"本机配对已在桌面端被撤销"}""")
            val fx = fixture("http-401", "http://127.0.0.1:${gateway.port}", paired = true)
            val mobile = AccountSession(
                site = OfficialAccount.SITE,
                userId = "mobile-user",
                accessToken = "mobile-access-secret",
                refreshToken = "mobile-refresh-secret",
                accessExpiresAtMs = System.currentTimeMillis() + 60_000,
                refreshExpiresAtMs = System.currentTimeMillis() + 86_400_000,
                identity = AccountIdentity("mobile-user", "mobile@example.test"),
            )
            assertTrue(MobileSessionVault(fx.vault).save(mobile))
            val model = AppModel(fx.prefs, fx.vault)
            assertTrue(model.desktop.paired)

            assertFalse("401 必须让读取失败（夹具=${gateway.failure.get()}）", model.desktop.refresh())
            assertTrue(gateway.requests.any { it.startsWith("POST /api/phone/progress") })
            assertEquals("unauthorized", model.desktop.lastFailKind)

            assertMarkedAndTokenKept(Fixture(model, fx.prefs, fx.vault), "HTTP 401")
            // 官网登录状态不受影响：失效标记只针对桌面配对。
            assertEquals("mobile-user", model.cloud.currentIdentity()?.userId)
            assertEquals("mobile-refresh-secret", model.cloud.currentSessionForTest()?.refreshToken)
        } finally {
            gateway.close()
        }
    }

    @Test fun httpScopeForbiddenNeverMarksInvalid() = runBlocking {
        val gateway = HttpFixture()
        try {
            gateway.enqueue(403, """{"error":"access_denied","code":"scope_missing","message":"该设备作用域不足以执行此操作"}""")
            val fx = fixture("http-403-scope", "http://127.0.0.1:${gateway.port}", paired = true)

            assertFalse("403 必须让读取失败", fx.model.desktop.refresh())
            assertEquals("forbidden", fx.model.desktop.lastFailKind)
            assertNeverMarked(fx, "HTTP 403 scope_missing")
        } finally {
            gateway.close()
        }
    }

    @Test fun httpForbiddenWithCredentialCodeStillMarksInvalid() = runBlocking {
        val gateway = HttpFixture()
        try {
            gateway.enqueue(403, """{"error":"access_denied","code":"revoked","message":"本机配对已在桌面端被撤销"}""")
            val fx = fixture("http-403-revoked", "http://127.0.0.1:${gateway.port}", paired = true)

            assertFalse("403 必须让读取失败", fx.model.desktop.refresh())
            assertMarkedAndTokenKept(fx, "HTTP 403 revoked")
        } finally {
            gateway.close()
        }
    }

    @Test fun probeAndRedeem401WithoutDeviceTokenNeverTouchStoredCredential() = runBlocking {
        val gateway = HttpFixture()
        try {
            gateway.enqueue(401, """{"error":"missing_credential","message":"缺少配对码"}""")
            gateway.enqueue(401, """{"error":"pairing_denied","code":"unknown","message":"配对码无效"}""")
            val fx = fixture("http-401-no-credential", "http://127.0.0.1:${gateway.port}", paired = true)

            assertFalse(fx.model.desktop.probe())
            assertFalse(fx.model.desktop.redeem("000000"))
            assertEquals("unauthorized_without_credential", fx.model.desktop.lastFailKind)
            assertNeverMarked(fx, "未带设备令牌的 401")
        } finally {
            gateway.close()
        }
    }

    @Test fun successfulRepairClearsTheInvalidMark() = runBlocking {
        val gateway = HttpFixture()
        try {
            gateway.enqueue(401, """{"error":"access_denied","code":"unknown_token","message":"设备令牌无效"}""")
            gateway.enqueue(200, """{"token":"new-device-token","device_id":"dev-2","label":"phone","scopes":["observe"]}""")
            gateway.enqueue(200, """{"progress":{"state":"已完成","step":3,"total":3,"percent":100}}""")
            val fx = fixture("repair", "http://127.0.0.1:${gateway.port}", paired = true)

            assertFalse(fx.model.desktop.refresh())
            assertTrue(fx.model.desktop.pairingInvalid)

            assertTrue("重新配对必须成功（夹具=${gateway.failure.get()}）", fx.model.desktop.redeem("123456"))
            assertFalse("重新配对成功后标记必须清除", fx.model.desktop.pairingInvalid)
            assertFalse("清除必须真的落盘", fx.prefs.getBoolean(DesktopLink.KEY_PAIRING_INVALID, true))
            assertEquals("new-device-token", fx.vault.read("desktopToken"))
            assertTrue(fx.model.desktop.paired)
            assertFalse(AppModel(fx.prefs, fx.vault).desktop.pairingInvalid)
        } finally {
            gateway.close()
        }
    }

    @Test fun successfulAuthenticatedReadClearsTheInvalidMark() = runBlocking {
        val gateway = HttpFixture()
        try {
            gateway.enqueue(401, """{"error":"access_denied","code":"revoked","message":"已撤销"}""")
            gateway.enqueue(200, """{"progress":{"state":"进行中","step":1,"total":3,"percent":33}}""")
            val fx = fixture("recovered", "http://127.0.0.1:${gateway.port}", paired = true)

            assertFalse(fx.model.desktop.refresh())
            assertTrue(fx.model.desktop.pairingInvalid)

            assertTrue("凭据被网关重新接受时必须成功（夹具=${gateway.failure.get()}）", fx.model.desktop.refresh())
            assertFalse("真实回执必须清掉失效标记，否则界面会继续谎称已失效", fx.model.desktop.pairingInvalid)
            assertFalse(fx.prefs.getBoolean(DesktopLink.KEY_PAIRING_INVALID, true))
            assertTrue(fx.model.desktop.paired)
            assertEquals("device-token-fixture", fx.vault.read("desktopToken"))
        } finally {
            gateway.close()
        }
    }

    @Test fun unpairedModelCanNeverBeMarkedInvalid() {
        val fx = fixture("unpaired", "http://127.0.0.1:18790", paired = false)
        assertFalse("没有凭据就谈不上失效", fx.model.desktop.markPairingInvalid())
        assertFalse(fx.model.desktop.pairingInvalid)
        assertFalse(fx.model.desktop.paired)
        assertFalse(fx.prefs.getBoolean(DesktopLink.KEY_PAIRING_INVALID, false))
    }

    // ---------- RPC 路径 ----------

    @Test fun rpcHandshakeUnauthorizedMarksInvalidAndKeepsToken() = runBlocking {
        val gateway = WsFixture(helloError = errFrame("UNAUTHORIZED", "bad token")) { """{}""" }
        try {
            val fx = fixture("rpc-hello", "http://127.0.0.1:${gateway.port}", paired = true)

            val r = fx.model.rpc.refreshDesktopSessions()
            assertTrue("握手被拒必须落 AuthRejected，实际 $r（夹具=${gateway.failure.get()}）", r === RpcResult.AuthRejected)
            assertEquals(RpcPhase.RPC_UNAUTHORIZED, fx.model.rpc.phase)

            assertMarkedAndTokenKept(fx, "RPC 握手 UNAUTHORIZED")
        } finally {
            gateway.close()
        }
    }

    @Test fun rpcCallUnauthorizedMarksInvalidAndKeepsToken() = runBlocking {
        val gateway = WsFixture { errFrame("UNAUTHORIZED", "设备已被撤销") }
        try {
            val fx = fixture("rpc-call", "http://127.0.0.1:${gateway.port}", paired = true)

            val r = fx.model.rpc.refreshDesktopSessions()
            assertTrue("撤销后请求必须被拒，实际 $r（夹具=${gateway.failure.get()}）", r === RpcResult.AuthRejected)
            assertEquals(RpcPhase.RPC_UNAUTHORIZED, fx.model.rpc.phase)

            assertMarkedAndTokenKept(fx, "RPC 调用 UNAUTHORIZED")
        } finally {
            gateway.close()
        }
    }

    @Test fun rpcPermissionDenialsNeverMarkInvalid() = runBlocking {
        val scope = WsFixture { errFrame("SCOPE_MISSING", "需要 interact 作用域") }
        val method = WsFixture { errFrame("DEVICE_METHOD_NOT_ALLOWED", "未对设备开放") }
        try {
            val scopeFx = fixture("rpc-scope", "http://127.0.0.1:${scope.port}", paired = true)
            val scopeResult = scopeFx.model.rpc.refreshDesktopSessions()
            assertTrue("权限不足必须落 ServerError（夹具=${scope.failure.get()}）", scopeResult is RpcResult.ServerError)
            assertEquals("SCOPE_MISSING", (scopeResult as RpcResult.ServerError).code)
            assertEquals(RpcPhase.READY, scopeFx.model.rpc.phase)
            assertNeverMarked(scopeFx, "RPC SCOPE_MISSING")

            val methodFx = fixture("rpc-method", "http://127.0.0.1:${method.port}", paired = true)
            val methodResult = methodFx.model.rpc.refreshDesktopSessions()
            assertTrue("方法不开放必须落 ServerError（夹具=${method.failure.get()}）", methodResult is RpcResult.ServerError)
            assertEquals("DEVICE_METHOD_NOT_ALLOWED", (methodResult as RpcResult.ServerError).code)
            assertNeverMarked(methodFx, "RPC DEVICE_METHOD_NOT_ALLOWED")
        } finally {
            scope.close()
            method.close()
        }
    }

    // ---------- 配对态呈现的接线 ----------

    @Test fun pairingSurfacesReadThePersistedInvalidMark() {
        val root = listOf(
            File("src/main/java/app/marguerite/phone"),
            File("mobile/android/src/main/java/app/marguerite/phone"),
        ).firstOrNull { it.isDirectory }
        assertTrue("找不到源码根（工作目录 ${File(".").absolutePath}）", root != null)
        val profile = File(root!!, "ui/Profile.kt").readText(Charsets.UTF_8)
        val devices = File(root, "ui/Devices.kt").readText(Charsets.UTF_8)
        assertTrue("我的页徽标必须读失效标记", profile.contains("model.desktop.pairingInvalid || isDesktopReauthNotice(model.desktop.notice)"))
        assertTrue("账户页必须读失效标记", profile.contains("desktopNeedsReauth = desktop.pairingInvalid || isDesktopReauthNotice(desktop.notice)"))
        assertTrue("配对页必须给出失效态与重新配对入口", profile.contains("if (d.pairingInvalid)"))
        assertTrue("设备页必须读失效标记", devices.contains("val pairingInvalid = d.pairingInvalid"))
        assertTrue("设备页必须能区分未配对与已失效", devices.contains("\"配对状态\" to when"))
    }

    // ---------- 夹具 ----------

    /** 回环 HTTP 假网关：按入队顺序逐个应答，逐连接读取请求头后回预置状态码与 JSON。 */
    private class HttpFixture : AutoCloseable {
        private val server = ServerSocket(0, 8, InetAddress.getByName("127.0.0.1"))
        val port: Int get() = server.localPort
        val failure = AtomicReference<String>()
        val requests: MutableList<String> = Collections.synchronizedList(ArrayList())
        private val queue = ConcurrentLinkedQueue<Pair<Int, String>>()

        private val worker = Thread {
            try {
                while (!server.isClosed) {
                    server.accept().use { socket ->
                        socket.soTimeout = 5_000
                        val input = BufferedInputStream(socket.getInputStream())
                        val head = StringBuilder()
                        while (!head.toString().endsWith("\r\n\r\n")) {
                            val next = input.read()
                            if (next < 0) break
                            head.append(next.toChar())
                        }
                        requests += head.toString().lineSequence().firstOrNull().orEmpty()
                        val (status, body) = queue.poll() ?: (500 to "{}")
                        val bytes = body.toByteArray(Charsets.UTF_8)
                        val out = socket.getOutputStream()
                        out.write(
                            ("HTTP/1.1 $status ${reasonOf(status)}\r\nContent-Type: application/json\r\n" +
                                "Content-Length: ${bytes.size}\r\nConnection: close\r\n\r\n").toByteArray(Charsets.US_ASCII),
                        )
                        out.write(bytes)
                        out.flush()
                    }
                }
            } catch (e: Exception) {
                if (!server.isClosed) failure.set("${e.javaClass.simpleName}: ${e.message}")
            }
        }.apply { isDaemon = true; start() }

        fun enqueue(status: Int, body: String) { queue.add(status to body) }

        override fun close() { runCatching { server.close() } }

        private fun reasonOf(status: Int): String = when (status) {
            200 -> "OK"
            401 -> "Unauthorized"
            403 -> "Forbidden"
            else -> "Status"
        }
    }

    /** 回环 WebSocket 假网关：握手（可预置拒绝帧）→ 逐方法按 responder 回帧。 */
    private class WsFixture(
        private val methods: List<String> = listOf("sessions.list"),
        private val helloError: String? = null,
        private val responder: (String) -> String,
    ) : AutoCloseable {
        private val server = ServerSocket(0, 1, InetAddress.getByName("127.0.0.1"))
        val port: Int get() = server.localPort
        val failure = AtomicReference<String>()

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
                        writeWsTextFrame(out, responder(method).replace("__ID__", id))
                    }
                }
            } catch (e: Exception) {
                failure.set("${e.javaClass.simpleName}: ${e.message}")
            }
        }.apply { isDaemon = true; start() }

        override fun close() { runCatching { server.close() } }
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
        header.add((payload.size shr 8).toByte())
        header.add(payload.size.toByte())
    }
    out.write(header.toByteArray())
    out.write(payload)
    out.flush()
}

private fun readWsTextFrame(input: InputStream): String? {
    val b0 = input.read()
    val b1 = input.read()
    if (b0 < 0 || b1 < 0) return null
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
