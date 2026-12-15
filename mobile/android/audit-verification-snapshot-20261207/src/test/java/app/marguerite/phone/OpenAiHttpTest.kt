package app.marguerite.phone

import kotlinx.coroutines.runBlocking
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import java.io.OutputStream
import java.net.InetAddress
import java.net.ServerSocket
import java.net.Socket
import java.nio.charset.StandardCharsets
import java.util.concurrent.Executors
import java.util.concurrent.atomic.AtomicInteger

/** Minimal deterministic HTTP/1.1 loopback upstream (no com.sun.net.httpserver on Android test classpath). */
class LoopbackUpstream {
    private val server = ServerSocket(0, 20, InetAddress.getByName("127.0.0.1"))
    private val pool = Executors.newCachedThreadPool()
    @Volatile private var running = true
    @Volatile var responder: ((request: Request) -> Response)? = null
    val requests = java.util.Collections.synchronizedList(mutableListOf<Request>())
    val failures = java.util.Collections.synchronizedList(mutableListOf<Throwable>())
    val port: Int get() = server.localPort

    data class Request(val method: String, val path: String, val headers: Map<String, String>, val body: String)
    data class Response(val status: Int, val body: String, val headers: Map<String, String> = emptyMap())

    init {
        pool.execute {
            while (running) {
                val socket = try { server.accept() } catch (e: Exception) { break }
                pool.execute {
                    try { handle(socket) } catch (e: Exception) {
                        failures += e
                        runCatching { socket.close() }
                    }
                }
            }
        }
    }

    private fun handle(socket: Socket) {
        socket.soTimeout = 5_000
        val input = socket.getInputStream()
        val requestLine = readAsciiLine(input) ?: run { socket.close(); return }
        val parts = requestLine.split(' ')
        if (parts.size < 2) { socket.close(); return }
        val headers = linkedMapOf<String, String>()
        while (true) {
            val line = readAsciiLine(input) ?: break
            if (line.isEmpty()) break
            val index = line.indexOf(':')
            if (index > 0) headers[line.substring(0, index).trim().lowercase()] = line.substring(index + 1).trim()
        }
        val length = headers["content-length"]?.toIntOrNull() ?: 0
        // Content-Length is bytes, not characters. Read the raw stream so UTF-8
        // Chinese content cannot make the test server wait for phantom bytes.
        val bytes = ByteArray(length)
        var read = 0
        while (read < length) {
            val n = input.read(bytes, read, length - read)
            if (n < 0) break
            read += n
        }
        val request = Request(parts[0], parts[1], headers, String(bytes, 0, read, StandardCharsets.UTF_8))
        requests += request
        val response = responder?.invoke(request) ?: Response(404, "not found")
        writeResponse(socket.getOutputStream(), response)
        socket.close()
    }

    private fun readAsciiLine(input: java.io.InputStream): String? {
        val bytes = java.io.ByteArrayOutputStream()
        while (true) {
            val b = input.read()
            if (b < 0) return if (bytes.size() == 0) null else bytes.toString("US-ASCII")
            if (b == '\n'.code) break
            if (b != '\r'.code) bytes.write(b)
        }
        return bytes.toString("US-ASCII")
    }

    private fun writeResponse(out: OutputStream, response: Response) {
        val bytes = response.body.toByteArray(StandardCharsets.UTF_8)
        val reason = when (response.status) { 200 -> "OK"; 401 -> "Unauthorized"; 404 -> "Not Found"; else -> "Error" }
        val head = buildString {
            append("HTTP/1.1 ${response.status} $reason\r\n")
            append("Content-Type: application/json; charset=utf-8\r\n")
            append("Content-Length: ${bytes.size}\r\n")
            append("Connection: close\r\n")
            response.headers.forEach { (k, v) -> append("$k: $v\r\n") }
            append("\r\n")
        }
        out.write(head.toByteArray(StandardCharsets.US_ASCII))
        out.write(bytes)
        out.flush()
    }

    fun close() {
        running = false
        runCatching { server.close() }
        pool.shutdownNow()
    }
}

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class OpenAiHttpTest {
    private fun model(base: String) = CustomModel(
        id = "c1", displayName = "Upstream", baseUrl = base, modelId = "test-model", ownerUserId = "u1",
    )

    @Test fun realHttpUpstreamModelsAndChatSendBearerCustomHeadersAndReturnRequestId() = runBlocking {
        val upstream = LoopbackUpstream()
        upstream.responder = { request ->
            when (request.path) {
                "/v1/models" -> LoopbackUpstream.Response(200, """{"object":"list","data":[{"id":"test-model"},{"id":"second"}]}""")
                "/v1/chat/completions" -> LoopbackUpstream.Response(200, """{"id":"chatcmpl-test-1","model":"test-model","choices":[{"index":0,"message":{"role":"assistant","content":"真实上游回复"},"finish_reason":"stop"}],"usage":{"prompt_tokens":7,"completion_tokens":3}}""")
                else -> LoopbackUpstream.Response(404, """{"error":"not_found"}""")
            }
        }
        try {
            val base = "http://127.0.0.1:${upstream.port}/v1"
            val client = OpenAiChatClient()
            val test = client.testModels(model(base), "unit-key", mapOf("X-Workspace" to "workspace-a"))
            assertTrue(test.message, test.ok)
            assertEquals(listOf("test-model", "second"), test.discoveredModelIds)

            val completion = client.chat(
                model(base), "unit-key", mapOf("X-Workspace" to "workspace-a"),
                listOf(ChatModelMessage("user", "你好")),
            )
            assertEquals("真实上游回复", completion.text)
            assertEquals("chatcmpl-test-1", completion.requestId)
            val modelsRequest = upstream.requests.single { it.path == "/v1/models" }
            assertEquals("Bearer unit-key", modelsRequest.headers["authorization"])
            assertEquals("workspace-a", modelsRequest.headers["x-workspace"])
            val chatRequest = upstream.requests.single { it.path == "/v1/chat/completions" }
            assertEquals("Bearer unit-key", chatRequest.headers["authorization"])
            assertEquals("workspace-a", chatRequest.headers["x-workspace"])
            val body = JSONObject(chatRequest.body)
            assertEquals("test-model", body.getString("model"))
            assertEquals(false, body.getBoolean("stream"))
            assertEquals("user", body.getJSONArray("messages").getJSONObject(0).getString("role"))
        } finally { upstream.close() }
    }

    @Test fun http401404AndInvalidJsonAreClassifiedAndNeverProduceAssistantText() = runBlocking {
        val upstream = LoopbackUpstream()
        val mode = AtomicInteger(401)
        upstream.responder = {
            when (mode.get()) {
                401 -> LoopbackUpstream.Response(401, """{"error":{"code":"invalid_api_key","message":"secret should not be echoed"}}""")
                404 -> LoopbackUpstream.Response(404, """{"error":{"code":"model_not_found"}}""")
                else -> LoopbackUpstream.Response(200, "not-json")
            }
        }
        try {
            val base = "http://127.0.0.1:${upstream.port}/v1"
            for ((status, code) in listOf(401 to "AUTH", 404 to "NOT_FOUND", 200 to "PROTOCOL")) {
                mode.set(status)
                val raw = Http.call(
                    OpenAiCompatible.chatUrl(base), "POST", "unit-key",
                    OpenAiCompatible.completionBody("test-model", listOf(ChatModelMessage("user", "hi"))),
                    20_000,
                )
                assertTrue("upstream failures=${upstream.failures.map { it.toString() }} requests=${upstream.requests.size}",
                    raw.status == status)
                val error = try {
                    OpenAiCompatible.parseCompletion(raw)
                    null
                } catch (e: ModelClientError) { e }
                assertEquals(code, error?.code)
                assertFalse(error?.safeMessage?.contains("secret should not be echoed") == true)
            }
        } finally { upstream.close() }
    }

    @Test fun timeoutMapsToReadableErrorUsingRealDelayedUpstream() {
        val server = ServerSocket(0, 10, InetAddress.getByName("127.0.0.1"))
        val thread = Thread {
            runCatching {
                server.accept().use { socket ->
                    socket.soTimeout = 2_000
                    socket.getInputStream().read(ByteArray(4096))
                    Thread.sleep(1_500)
                }
            }
        }.apply { isDaemon = true; start() }
        try {
            val url = "http://127.0.0.1:${server.localPort}/v1/models"
            val reply = Http.call(url, "GET", "key", null, 150)
            assertEquals(Http.TransportError.TIMEOUT, reply.transportError)
            val classified = OpenAiCompatible.classify(reply)
            assertEquals("TIMEOUT", classified.code)
            assertTrue(classified.safeMessage.contains("超时"))
        } finally {
            runCatching { server.close() }
            thread.interrupt()
        }
    }

    @Test fun emptyChoicesAreNotASuccessfulReply() {
        val reply = Http.Reply(200, JSONObject("""{"choices":[]}"""), body = """{"choices":[]}""")
        val error = try { OpenAiCompatible.parseCompletion(reply); null } catch (e: ModelClientError) { e }
        assertEquals("EMPTY_REPLY", error?.code)
    }
}
