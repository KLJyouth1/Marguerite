package app.marguerite.phone

import android.content.Context
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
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
import java.net.Socket
import java.security.MessageDigest
import java.util.Base64
import java.util.Collections
import java.util.concurrent.atomic.AtomicReference
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey

/**
 * `refreshSandboxStatus` 退避重试路径的**端到端**取证：真 [AppModel] / [GatewayRpc] / [WsSocket]，
 * 对面是**本机回环假网关**（真 WebSocket 升级 + 真 JSON-RPC 帧），按**真实收到的请求**计数。
 *
 * 钉的五件事：
 *  1. `BACKOFF` 档（限流 / 网关暂时不可用 / 传输不可达）**真的**重试 —— 请求计数为证；
 *  2. `NEVER` / `MANUAL` 档**一次都不多发**；
 *  3. 退避序列单调不减且封顶（等待由注入的 sleep 记录，不依赖墙钟）；
 *  4. **非幂等写**即使遇到 `BACKOFF` 错误也只发一次 —— 避免重复执行与重复计费；
 *  5. 成功回读只有一次请求。
 *
 * 夹具自身的错（握手没成 / 写帧失败）记在 [CountingGateway.failure] 里，不把坏夹具当产品缺陷。
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class SandboxRetryGatewayTest {

    private companion object {
        val METHODS = listOf("sandbox.status", "skills.create", "skills.list")
        const val BREAK = "__BREAK__"
        const val MAGIC = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11"
    }

    private class Bridge : KeyBridge {
        private val keys = linkedMapOf<String, SecretKey>()
        override fun getOrCreate(alias: String): SecretKey = keys.getOrPut(alias) {
            KeyGenerator.getInstance("AES").apply { init(256) }.generateKey()
        }
        override fun delete(alias: String) { keys.remove(alias) }
    }

    private fun pairedModelAt(origin: String): AppModel {
        val context = RuntimeEnvironment.getApplication()
        val prefs = context.getSharedPreferences("sandbox-retry-${System.nanoTime()}", Context.MODE_PRIVATE)
        val vault = PrivateStore(context, Bridge())
        assertTrue(vault.write("desktopToken", "device-token-fixture"))
        prefs.edit().putString("desktopOrigin", origin).commit()
        return AppModel(prefs, vault)
    }

    private fun okPayload(payload: String) = """{"type":"res","id":"__ID__","ok":true,"payload":$payload}"""

    private fun errFrame(code: String, message: String) =
        """{"type":"res","id":"__ID__","ok":false,"error":{"code":"$code","message":"$message"}}"""

    /**
     * 可反复建连的极简假网关：每次连接都走 WS 升级 → connect.challenge → connect 应答，
     * 之后逐条按方法回预置帧；返回 [BREAK] 即硬断本条连接（模拟通道中途断开）。
     * [received] 只记**业务方法**（connect 不计），因此它就是「对面真的收到了几个请求」。
     */
    private class CountingGateway(
        private val methods: List<String>,
        private val responder: (method: String, attemptIndex: Int) -> String,
    ) : AutoCloseable {
        private val server = ServerSocket(0, 8, InetAddress.getByName("127.0.0.1"))
        val port: Int get() = server.localPort
        val failure = AtomicReference<String>()
        val received: MutableList<String> = Collections.synchronizedList(ArrayList<String>())
        @Volatile private var running = true

        private fun helloFrame(id: String): String =
            """{"type":"res","id":"$id","ok":true,"protocol":3,"features":{"methods":[${methods.joinToString(",") { "\"$it\"" }}]},""" +
                """"policy":{"tick_interval_ms":30000},"auth":{"principal":{"isOwner":false,"kind":"device",""" +
                """"deviceId":"dev-1","label":"test","scopes":["observe"]}}}"""

        init {
            Thread {
                while (running) {
                    val socket = try { server.accept() } catch (e: Exception) { break }
                    Thread { handle(socket) }.apply { isDaemon = true; start() }
                }
            }.apply { isDaemon = true; start() }
        }

        private fun handle(socket: Socket) {
            try {
                socket.soTimeout = 10_000
                val input = socket.getInputStream()
                val out = socket.getOutputStream()
                val head = readHttpHead(input)
                val key = head.firstOrNull { it.startsWith("Sec-WebSocket-Key:", ignoreCase = true) }
                    ?.substringAfter(':')?.trim().orEmpty()
                val accept = Base64.getEncoder().encodeToString(
                    MessageDigest.getInstance("SHA-1").digest((key + MAGIC).toByteArray(Charsets.US_ASCII)),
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
                        writeWsTextFrame(out, helloFrame(id))
                        continue
                    }
                    val attemptIndex = received.size
                    received += method
                    val body = responder(method, attemptIndex)
                    if (body == BREAK) break
                    writeWsTextFrame(out, body.replace("__ID__", id))
                }
            } catch (e: Exception) {
                failure.compareAndSet(null, "${e.javaClass.simpleName}: ${e.message}")
            } finally {
                runCatching { socket.close() }
            }
        }

        override fun close() {
            running = false
            runCatching { server.close() }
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

    // ---------- 1. BACKOFF 档真的重试（请求计数为证） ----------

    @Test fun backoffTierReallyRetriesAndTheGatewayCountsTwoRequests() = runBlocking {
        val gateway = CountingGateway(METHODS) { method, _ ->
            if (method == "sandbox.status") errFrame("RATE_LIMITED", "太频繁") else okPayload("{}")
        }
        try {
            val model = pairedModelAt("http://127.0.0.1:${gateway.port}")
            val r = model.rpc.refreshSandboxStatus()
            assertTrue("限流必须落 ServerError，实际 $r（夹具=${gateway.failure.get()}）", r is RpcResult.ServerError)
            assertEquals("RATE_LIMITED", (r as RpcResult.ServerError).code)
            // `sandbox.status` 是幂等只读 + BACKOFF 档 → 必须真的退避重试一次（maxAttempts = 2）。
            assertEquals(
                "BACKOFF 档必须真的重试：对面应收到两次 sandbox.status",
                listOf("sandbox.status", "sandbox.status"),
                gateway.received.toList(),
            )
            val error = model.rpc.lastContractError
            assertTrue("必须留下契约投影", error != null)
            assertEquals("REQUEST_THROTTLED", error!!.code)
            assertEquals(ErrorRetry.BACKOFF, error.retry)
            // 失败也必须写回一条 reachable=false 的探针，不得沿用上一次的绿。
            assertFalse(model.rpc.sandbox!!.reachable)
        } finally { gateway.close() }
    }

    @Test fun unavailableTierRetriesOnTheSameChannelAndUnreachableRetriesOnAFreshConnection() = runBlocking {
        // 网关暂时不可用（UNAVAILABLE → BACKOFF）：通道仍可用，重试走同一条连接。
        val unavailable = CountingGateway(METHODS) { method, _ ->
            if (method == "sandbox.status") errFrame("UNAVAILABLE", "网关暂时不可用") else okPayload("{}")
        }
        try {
            val model = pairedModelAt("http://127.0.0.1:${unavailable.port}")
            val r = model.rpc.refreshSandboxStatus()
            assertTrue(r is RpcResult.ServerError)
            assertEquals("UNAVAILABLE", (r as RpcResult.ServerError).code)
            assertEquals(2, unavailable.received.size)
            assertEquals("GATEWAY_UNAVAILABLE", model.rpc.lastContractError!!.code)
            assertEquals(ErrorRetry.BACKOFF, model.rpc.lastContractError!!.retry)
        } finally { unavailable.close() }

        // 通道中途断开（Unreachable → BACKOFF）：旧通道作废，重试必须真的重新建连并可成功。
        var calls = 0
        val broken = CountingGateway(METHODS) { method, _ ->
            if (method != "sandbox.status") okPayload("{}")
            else if (calls++ == 0) BREAK else okPayload("""{"isolationState":"ready","backend":"local-process"}""")
        }
        try {
            val model = pairedModelAt("http://127.0.0.1:${broken.port}")
            val r = model.rpc.refreshSandboxStatus()
            assertTrue("第二次连接必须成功，实际 $r（夹具=${broken.failure.get()}）", r is RpcResult.Ok)
            assertEquals(
                "传输不可达也必须重试：对面应收到两次 sandbox.status",
                listOf("sandbox.status", "sandbox.status"),
                broken.received.toList(),
            )
            assertTrue(model.rpc.sandbox!!.reachable)
        } finally { broken.close() }
    }

    // ---------- 2. NEVER / MANUAL 档一次都不多发 ----------

    @Test fun neverAndManualTiersSendExactlyOneRequest() = runBlocking {
        val cases = listOf(
            errFrame("METHOD_NOT_FOUND", "没有这个方法") to ErrorRetry.NEVER,
            errFrame("INVALID_REQUEST", "参数被拒") to ErrorRetry.NEVER,
            errFrame("SHAPE_UNKNOWN", "形状不可识别") to ErrorRetry.NEVER,
            errFrame("SCOPE_MISSING", "档位不足") to ErrorRetry.MANUAL,
            errFrame("INTERNAL", "内部错误") to ErrorRetry.MANUAL,
            errFrame("UNAUTHORIZED", "令牌失效") to ErrorRetry.MANUAL,
        )
        cases.forEach { (frame, tier) ->
            val gateway = CountingGateway(METHODS) { method, _ ->
                if (method == "sandbox.status") frame else okPayload("{}")
            }
            try {
                val model = pairedModelAt("http://127.0.0.1:${gateway.port}")
                model.rpc.refreshSandboxStatus()
                val error = model.rpc.lastContractError
                assertTrue("帧 $frame 必须留下契约投影", error != null)
                assertEquals("帧 $frame 的档位", tier, error!!.retry)
                assertFalse("帧 $frame 不得被当成可自动重试", ErrorRetryGate.autoRetryAllowed(error, idempotent = true))
                assertEquals(
                    "档位 $tier 的错误一次都不许重试（对面只应收到一次 sandbox.status）",
                    listOf("sandbox.status"),
                    gateway.received.toList(),
                )
            } finally { gateway.close() }
        }
    }

    @Test fun successfulReadIsExactlyOneRequest() = runBlocking {
        val gateway = CountingGateway(METHODS) { _, _ ->
            okPayload("""{"isolationState":"ready","backend":"local-process"}""")
        }
        try {
            val model = pairedModelAt("http://127.0.0.1:${gateway.port}")
            val r = model.rpc.refreshSandboxStatus()
            assertTrue("成功回读必须是 Ok，实际 $r（夹具=${gateway.failure.get()}）", r is RpcResult.Ok)
            assertEquals(listOf("sandbox.status"), gateway.received.toList())
            assertTrue(model.rpc.sandbox!!.reachable)
            assertEquals("成功不留契约投影", null, model.rpc.lastContractError)
        } finally { gateway.close() }
    }

    // ---------- 3. 非幂等写不得重试 ----------

    @Test fun nonIdempotentWriteIsNeverRetriedEvenOnABackoffError() = runBlocking {
        val gateway = CountingGateway(METHODS) { method, _ ->
            if (method == "skills.create") errFrame("RATE_LIMITED", "太频繁") else okPayload("{}")
        }
        try {
            val model = pairedModelAt("http://127.0.0.1:${gateway.port}")
            val sleeps = ArrayList<Long>()
            val r = ErrorRetryGate.run(
                idempotent = false,
                maxAttempts = 3,
                sleep = { sleeps += it },
                classify = { result -> ErrorContract.classifyRpc("skills.create", result) },
                attempt = {
                    model.rpc.invokeForModel(
                        "skills.create",
                        JVal.obj("name" to JVal.str("fixture"), "description" to JVal.str("d")),
                    )
                },
            )
            assertTrue(r is RpcResult.ServerError)
            assertEquals("RATE_LIMITED", (r as RpcResult.ServerError).code)
            // 错误本身是 BACKOFF 档，但调用不是幂等读 → 一次都不能重发。
            assertEquals(ErrorRetry.BACKOFF, model.rpc.lastContractError!!.retry)
            assertEquals(
                "非幂等写不得自动重试：对面只应收到一次 skills.create",
                listOf("skills.create"),
                gateway.received.toList(),
            )
            assertTrue("非幂等写不得退避等待", sleeps.isEmpty())
        } finally { gateway.close() }
    }

    // ---------- 4. 退避单调且封顶 ----------

    @Test fun backoffSleepsAreMonotonicAndCappedWhileRequestsKeepComing() = runBlocking {
        val gateway = CountingGateway(METHODS) { method, _ ->
            if (method == "sandbox.status") errFrame("RATE_LIMITED", "太频繁") else okPayload("{}")
        }
        try {
            val model = pairedModelAt("http://127.0.0.1:${gateway.port}")
            val sleeps = ArrayList<Long>()
            val r = ErrorRetryGate.run(
                idempotent = true,
                maxAttempts = 6,
                sleep = { sleeps += it },
                classify = { result -> ErrorContract.classifyRpc("sandbox.status", result) },
                attempt = { model.rpc.invokeForModel("sandbox.status", JVal.EMPTY_OBJ) },
            )
            assertTrue(r is RpcResult.ServerError)
            assertEquals("BACKOFF 档必须真的重试到 maxAttempts", 6, gateway.received.size)
            assertEquals(listOf(200L, 400L, 800L, 1600L, 2000L), sleeps)
            assertTrue("退避必须单调不减：$sleeps", sleeps.zipWithNext().all { (a, b) -> b >= a })
            assertTrue("退避必须封顶：$sleeps", sleeps.all { it <= ErrorRetryGate.MAX_DELAY_MS })
            assertEquals(ErrorRetryGate.MAX_DELAY_MS, sleeps.last())
        } finally { gateway.close() }
    }
}
