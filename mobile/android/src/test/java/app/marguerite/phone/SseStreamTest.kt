package app.marguerite.phone

import android.content.Context
import kotlinx.coroutines.runBlocking
import org.json.JSONObject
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
import java.net.Socket
import java.nio.charset.StandardCharsets
import java.util.concurrent.Executors
import java.util.concurrent.atomic.AtomicInteger
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey

/**
 * 本地假 SSE 上游：逐段写、逐段 flush，可在中途硬断（SO_LINGER 0 → RST）。
 * 不依赖真实供应商；与 [LoopbackUpstream] 的区别是它能写出真正「分片到达」的响应体。
 */
class LoopbackSseUpstream {
    private val server = ServerSocket(0, 20, InetAddress.getByName("127.0.0.1"))
    private val pool = Executors.newCachedThreadPool()
    @Volatile private var running = true
    @Volatile var responder: ((Request) -> Response)? = null
    val requests = java.util.Collections.synchronizedList(mutableListOf<Request>())
    val failures = java.util.Collections.synchronizedList(mutableListOf<Throwable>())
    val port: Int get() = server.localPort

    data class Request(val method: String, val path: String, val headers: Map<String, String>, val body: String)

    class Response(
        val status: Int,
        val contentType: String,
        val headers: Map<String, String> = emptyMap(),
        /** 写完后用 SO_LINGER 0 硬断连接，模拟传输中断。 */
        val abortAfterWrite: Boolean = false,
        val body: (OutputStream) -> Unit,
    )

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
        val bytes = ByteArray(length)
        var read = 0
        while (read < length) {
            val n = input.read(bytes, read, length - read)
            if (n < 0) break
            read += n
        }
        val request = Request(parts[0], parts[1], headers, String(bytes, 0, read, StandardCharsets.UTF_8))
        requests += request
        val response = responder?.invoke(request)
            ?: Response(404, "application/json") { it.write("{}".toByteArray(StandardCharsets.UTF_8)) }
        val out = socket.getOutputStream()
        val reason = when (response.status) {
            200 -> "OK"; 400 -> "Bad Request"; 401 -> "Unauthorized"; else -> "Error"
        }
        val head = buildString {
            append("HTTP/1.1 ${response.status} $reason\r\n")
            append("Content-Type: ${response.contentType}\r\n")
            append("Cache-Control: no-cache\r\n")
            append("Connection: close\r\n")
            response.headers.forEach { (k, v) -> append("$k: $v\r\n") }
            append("\r\n")
        }
        out.write(head.toByteArray(StandardCharsets.US_ASCII))
        out.flush()
        response.body(out)
        out.flush()
        if (response.abortAfterWrite) socket.setSoLinger(true, 0)
        socket.close()
    }

    private fun readAsciiLine(input: InputStream): String? {
        val bytes = java.io.ByteArrayOutputStream()
        while (true) {
            val b = input.read()
            if (b < 0) return if (bytes.size() == 0) null else bytes.toString("US-ASCII")
            if (b == '\n'.code) break
            if (b != '\r'.code) bytes.write(b)
        }
        return bytes.toString("US-ASCII")
    }

    fun close() {
        running = false
        runCatching { server.close() }
        pool.shutdownNow()
    }
}

/** 每次只吐几个字节的输入流：确定性复现「一个分片被 TCP 切在中间」。 */
private class TrickleInputStream(private val raw: ByteArray, private val step: Int) : InputStream() {
    private var offset = 0
    override fun read(): Int = if (offset >= raw.size) -1 else raw[offset++].toInt() and 0xFF
    override fun read(b: ByteArray, off: Int, len: Int): Int {
        if (offset >= raw.size) return -1
        val n = minOf(step, len, raw.size - offset)
        System.arraycopy(raw, offset, b, off, n)
        offset += n
        return n
    }
}

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class SseStreamTest {
    private class Bridge : KeyBridge {
        private val keys = linkedMapOf<String, SecretKey>()
        override fun getOrCreate(alias: String): SecretKey = keys.getOrPut(alias) {
            KeyGenerator.getInstance("AES").apply { init(256) }.generateKey()
        }
        override fun delete(alias: String) { keys.remove(alias) }
    }

    private fun appModel(): AppModel {
        val context = RuntimeEnvironment.getApplication()
        val prefs = context.getSharedPreferences("sse-${System.nanoTime()}", Context.MODE_PRIVATE)
        return AppModel(prefs, PrivateStore(context, Bridge()))
    }

    private fun saveCustom(model: AppModel, port: Int): CustomModel {
        model.customModels.setRiskAcknowledged(true)
        return model.customModels.saveDraft(CustomModelDraft(
            displayName = "SSE upstream",
            baseUrl = "http://127.0.0.1:$port/v1",
            modelId = "m1",
            apiKey = "synthetic-key",
        ), "local").getOrThrow()
    }

    private fun request(session: Session, saved: CustomModel, text: String = "你好") = TurnRequest(
        session = session,
        userText = text,
        history = listOf(ChatModelMessage("user", text)),
        selection = ModelSelection(ModelSource.CUSTOM, "m1", saved.id, "SSE upstream"),
        ownerUserId = "local",
        requestId = "req-1",
    )

    private fun write(out: OutputStream, text: String) {
        out.write(text.toByteArray(StandardCharsets.UTF_8))
        out.flush()
    }

    private fun chunk(text: String, extra: String = ""): String =
        "data: {\"choices\":[{\"delta\":{\"content\":\"$text\"}$extra}]}\n\n"

    // ── 帧读取器（纯 JVM，不经过 socket）──────────────────────────────────────

    @Test fun frameReaderJoinsMultiLineDataAndStopsAtStreamEnd() {
        val raw = "data: {\"a\":1}\ndata: {\"b\":2}\n\ndata: [DONE]\n\n".toByteArray(StandardCharsets.UTF_8)
        val reader = SseFrameReader(TrickleInputStream(raw, 3))
        assertEquals("{\"a\":1}\n{\"b\":2}", reader.next()?.data)
        assertEquals("[DONE]", reader.next()?.data)
        assertNull(reader.next())
    }

    @Test fun frameReaderReassemblesLinesAndMultiByteCharsSplitAcrossReads() {
        val frame = "data: {\"choices\":[{\"delta\":{\"content\":\"跨包中文\"}}]}\r\n\r\n"
        val bytes = frame.toByteArray(StandardCharsets.UTF_8)
        // 切点落在「跨」这个三字节字符中间：按字节拼行才不会被解码成乱码。
        val cut = "data: {\"choices\":[{\"delta\":{\"content\":\"".toByteArray(StandardCharsets.UTF_8).size + 1
        val reader = SseFrameReader(TrickleInputStream(bytes, 1))
        val event = reader.next()
        assertNotNull(event)
        assertEquals("{\"choices\":[{\"delta\":{\"content\":\"跨包中文\"}}]}", event!!.data)
        assertNull(reader.next())
    }

    @Test fun frameReaderSkipsCommentsAndUnknownFieldsButKeepsData() {
        val raw = ": keep-alive\nid: 42\nretry: 100\nunknown-field\ndata: {\"x\":1}\n\n".toByteArray(StandardCharsets.UTF_8)
        val reader = SseFrameReader(TrickleInputStream(raw, 5))
        assertEquals("{\"x\":1}", reader.next()?.data)
        assertNull(reader.next())
    }

    @Test fun frameReaderDispatchesLastEventEvenWithoutTrailingBlankLine() {
        val raw = "data: {\"tail\":true}".toByteArray(StandardCharsets.UTF_8)
        val reader = SseFrameReader(TrickleInputStream(raw, 4))
        assertEquals("{\"tail\":true}", reader.next()?.data)
        assertNull(reader.next())
    }

    @Test fun malformedChunkIsNotTreatedAsText() {
        assertNull(openAiStreamChunk("not json at all"))
        assertNull(openAiStreamChunk(""))
        val chunk = openAiStreamChunk("""{"id":"c1","model":"m1","choices":[{"delta":{"content":"好"},"finish_reason":"stop"}]}""")
        assertNotNull(chunk)
        assertEquals("好", chunk!!.text)
        assertEquals("c1", chunk.requestId)
        assertEquals("m1", chunk.model)
        assertTrue(chunk.finished)
    }

    // ── 真实 socket：正常多 chunk + [DONE] ───────────────────────────────────

    @Test fun streamedChunksArriveIncrementallyAndDoneTerminates() = runBlocking {
        val upstream = LoopbackSseUpstream()
        upstream.responder = {
            LoopbackSseUpstream.Response(200, "text/event-stream") { out ->
                write(out, "data: {\"id\":\"chatcmpl-1\",\"model\":\"m1\",\"choices\":[{\"delta\":{\"content\":\"你\"}}]}\n\n")
                Thread.sleep(40)
                write(out, chunk("好"))
                Thread.sleep(40)
                write(out, "data: {\"choices\":[{\"delta\":{\"content\":\"，世界\"},\"finish_reason\":null}]}\n\n")
                write(out, "data: [DONE]\n\n")
            }
        }
        try {
            val deltas = ArrayList<String>()
            val client = OpenAiChatClient()
            val turn = client.chatStreaming(
                CustomModel("c1", "SSE", "http://127.0.0.1:${upstream.port}/v1", "m1", ownerUserId = "local"),
                "unit-key", emptyMap(), listOf(ChatModelMessage("user", "hi")),
            ) { deltas += it }
            assertTrue("应当是真增量，实际是 $turn", turn is StreamTurn.Streamed)
            val streamed = turn as StreamTurn.Streamed
            assertEquals("你好，世界", streamed.text)
            assertEquals("chatcmpl-1", streamed.requestId)
            assertEquals(0, streamed.skippedFrames)
            // 增量必须真的分片交给调用方，而不是一次性整段。
            assertEquals(listOf("你", "你好", "你好，世界"), deltas)
            val body = JSONObject(upstream.requests.single().body)
            assertTrue(body.getBoolean("stream"))
            assertEquals("Bearer unit-key", upstream.requests.single().headers["authorization"])
        } finally { upstream.close() }
    }

    @Test fun chunksSplitAcrossTcpPacketsAreReassembled() = runBlocking {
        val upstream = LoopbackSseUpstream()
        upstream.responder = {
            LoopbackSseUpstream.Response(200, "text/event-stream") { out ->
                val frame = chunk("跨包拼接").toByteArray(StandardCharsets.UTF_8)
                // 第一个写点落在多字节字符中间，第二个写点落在一行 JSON 的中间。
                val firstCut = "data: {\"choices\":[{\"delta\":{\"content\":\"".toByteArray(StandardCharsets.UTF_8).size + 2
                out.write(frame, 0, firstCut); out.flush(); Thread.sleep(80)
                out.write(frame, firstCut, frame.size - firstCut); out.flush(); Thread.sleep(80)
                val tail = chunk("完成").toByteArray(StandardCharsets.UTF_8)
                out.write(tail, 0, 9); out.flush(); Thread.sleep(80)
                out.write(tail, 9, tail.size - 9); out.flush()
                write(out, "data: [DONE]\n\n")
            }
        }
        try {
            val turn = OpenAiChatClient().chatStreaming(
                CustomModel("c1", "SSE", "http://127.0.0.1:${upstream.port}/v1", "m1", ownerUserId = "local"),
                "unit-key", emptyMap(), listOf(ChatModelMessage("user", "hi")),
            )
            assertTrue("跨包分片必须拼回来，实际是 $turn", turn is StreamTurn.Streamed)
            assertEquals("跨包拼接完成", (turn as StreamTurn.Streamed).text)
        } finally { upstream.close() }
    }

    @Test fun malformedFramesAreSkippedAndCountedInsteadOfBecomingText() = runBlocking {
        val upstream = LoopbackSseUpstream()
        upstream.responder = {
            LoopbackSseUpstream.Response(200, "text/event-stream") { out ->
                write(out, ": heartbeat\n\n")
                write(out, "garbage line without colon\n")
                write(out, "data: {not json}\n\n")
                write(out, chunk("A"))
                write(out, "id: 42\n")
                write(out, chunk("B"))
                write(out, "data: [DONE]\n\n")
            }
        }
        try {
            val turn = OpenAiChatClient().chatStreaming(
                CustomModel("c1", "SSE", "http://127.0.0.1:${upstream.port}/v1", "m1", ownerUserId = "local"),
                "unit-key", emptyMap(), listOf(ChatModelMessage("user", "hi")),
            )
            assertTrue(turn is StreamTurn.Streamed)
            val streamed = turn as StreamTurn.Streamed
            assertEquals("AB", streamed.text)
            assertEquals(1, streamed.skippedFrames)
        } finally { upstream.close() }
    }

    // ── 回退：非 SSE 响应 ────────────────────────────────────────────────────

    @Test fun nonSseEndpointFallsBackToWholeReplyAndSaysSoHonestly() = runBlocking {
        val upstream = LoopbackSseUpstream()
        upstream.responder = {
            LoopbackSseUpstream.Response(200, "application/json") { out ->
                write(out, """{"id":"req-1","model":"m1","choices":[{"message":{"role":"assistant","content":"整段回复"}}]}""")
            }
        }
        try {
            val model = appModel()
            val saved = saveCustom(model, upstream.port)
            val session = model.newSession("s")
            val outcome = model.modelRouter.run(request(session, saved))
            assertTrue("非 SSE 端点必须回退成整段返回，实际是 $outcome", outcome is TurnOutcome.Success)
            val success = outcome as TurnOutcome.Success
            assertEquals("整段回复", success.text)
            // 关键钉子：回放绝不能被标成增量。
            assertFalse(success.streamed)
            assertTrue(success.detail, success.detail.contains("整段返回"))
            assertTrue(success.detail, success.detail.contains("回放"))
            assertFalse(success.detail, success.detail.contains("流式"))
            // 端点只是忽略了 stream:true：就地解析，不发第二次请求、不重复计费。
            assertEquals(1, upstream.requests.size)
            assertTrue(JSONObject(upstream.requests.single().body).getBoolean("stream"))
            assertEquals(emptyList<Message>(), model.sessions.single().messages)
        } finally { upstream.close() }
    }

    @Test fun streamRefusalFallsBackToASecondNonStreamingRequest() = runBlocking {
        val upstream = LoopbackSseUpstream()
        upstream.responder = { req ->
            if (JSONObject(req.body).optBoolean("stream", false)) {
                LoopbackSseUpstream.Response(400, "application/json") { out ->
                    write(out, """{"error":{"code":"stream_not_supported"}}""")
                }
            } else {
                LoopbackSseUpstream.Response(200, "application/json") { out ->
                    write(out, """{"id":"req-2","choices":[{"message":{"content":"回退整段"}}]}""")
                }
            }
        }
        try {
            val model = appModel()
            val saved = saveCustom(model, upstream.port)
            val session = model.newSession("s")
            val outcome = model.modelRouter.run(request(session, saved))
            assertTrue(outcome is TurnOutcome.Success)
            val success = outcome as TurnOutcome.Success
            assertEquals("回退整段", success.text)
            assertFalse(success.streamed)
            assertTrue(success.detail, success.detail.contains("HTTP 400"))
            assertEquals(2, upstream.requests.size)
            assertTrue(JSONObject(upstream.requests[0].body).getBoolean("stream"))
            assertFalse(JSONObject(upstream.requests[1].body).getBoolean("stream"))
        } finally { upstream.close() }
    }

    @Test fun hardAuthFailureIsNotRetriedAsAWholeRequest() = runBlocking {
        val upstream = LoopbackSseUpstream()
        upstream.responder = {
            LoopbackSseUpstream.Response(401, "application/json") { out ->
                write(out, """{"error":{"code":"bad_key","message":"secret should not be echoed"}}""")
            }
        }
        try {
            val model = appModel()
            val saved = saveCustom(model, upstream.port)
            val session = model.newSession("s")
            val outcome = model.modelRouter.run(request(session, saved))
            assertTrue(outcome is TurnOutcome.Failure)
            assertEquals("AUTH", (outcome as TurnOutcome.Failure).code)
            assertEquals(1, upstream.requests.size)
            assertEquals(emptyList<Message>(), model.sessions.single().messages)
        } finally { upstream.close() }
    }

    // ── 中断：保留已输出内容 ─────────────────────────────────────────────────

    @Test fun streamEndingWithoutTerminatorKeepsDeliveredTextAndFlagsInterruption() = runBlocking {
        val upstream = LoopbackSseUpstream()
        upstream.responder = {
            LoopbackSseUpstream.Response(200, "text/event-stream") { out ->
                write(out, chunk("前半段"))
                write(out, chunk("后半段"))
                // 没有 [DONE]、没有 finish_reason：连接就这么结束了。
            }
        }
        try {
            val model = appModel()
            val saved = saveCustom(model, upstream.port)
            val session = model.newSession("s")
            val outcome = model.modelRouter.run(request(session, saved))
            assertTrue("没有结束标记必须按中断处理，实际是 $outcome", outcome is TurnOutcome.Interrupted)
            val interrupted = outcome as TurnOutcome.Interrupted
            assertEquals("前半段后半段", interrupted.text)
            assertEquals("STREAM_TRUNCATED", interrupted.code)
            assertTrue(interrupted.accepted)
            assertTrue(interrupted.retryable)
            assertTrue(interrupted.message, interrupted.message.contains("中断"))
            assertTrue(interrupted.message, interrupted.message.contains("重试"))
            assertEquals(ModelSource.CUSTOM, interrupted.source)
        } finally { upstream.close() }
    }

    @Test fun connectionResetMidStreamKeepsWhatWasAlreadyDelivered() = runBlocking {
        val upstream = LoopbackSseUpstream()
        upstream.responder = {
            LoopbackSseUpstream.Response(200, "text/event-stream", abortAfterWrite = true) { out ->
                write(out, chunk("前半段"))
                Thread.sleep(60)
                write(out, chunk("后半段"))
                Thread.sleep(300)
            }
        }
        try {
            val model = appModel()
            val saved = saveCustom(model, upstream.port)
            val session = model.newSession("s")
            val outcome = model.modelRouter.run(request(session, saved))
            assertTrue("硬断必须按中断处理，实际是 $outcome", outcome is TurnOutcome.Interrupted)
            val interrupted = outcome as TurnOutcome.Interrupted
            assertTrue("已输出的正文必须保留：${interrupted.text}", interrupted.text.startsWith("前半段"))
            assertTrue("已输出的正文不得为空", interrupted.text.isNotEmpty())
            assertTrue(interrupted.accepted)
            assertTrue(setOf("STREAM_INTERRUPTED", "STREAM_TRUNCATED").contains(interrupted.code))
        } finally { upstream.close() }
    }

    @Test fun emptyStreamIsNeverTurnedIntoAFakeReply() = runBlocking {
        val upstream = LoopbackSseUpstream()
        upstream.responder = {
            LoopbackSseUpstream.Response(200, "text/event-stream") { out -> write(out, "data: [DONE]\n\n") }
        }
        try {
            val model = appModel()
            val saved = saveCustom(model, upstream.port)
            val session = model.newSession("s")
            val outcome = model.modelRouter.run(request(session, saved))
            assertTrue(outcome is TurnOutcome.Failure)
            assertEquals("EMPTY_REPLY", (outcome as TurnOutcome.Failure).code)
            assertEquals(emptyList<Message>(), model.sessions.single().messages)
        } finally { upstream.close() }
    }

    // ── 口径：回放不得冒充增量；官网 relay 不得请求增量 ────────────────────────

    @Test fun replayCopyNeverClaimsStreaming() {
        assertFalse(ReplyDelivery.streamBubbleLabel(streamed = false).contains("流式"))
        assertTrue(ReplyDelivery.streamBubbleLabel(streamed = false).contains("回放"))
        assertTrue(ReplyDelivery.streamBubbleLabel(streamed = true).contains("流式"))
        val note = ReplyDelivery.replayNote("HTTP 400")
        assertTrue(note, note.contains("整段返回"))
        assertTrue(note, note.contains("回放"))
        assertFalse(note, note.contains("流式"))
    }

    @Test fun interruptionViewKeepsAcceptedSemanticsWithoutDesktopWording() {
        val view = streamInterruptedView("STREAM_INTERRUPTED", "增量输出中断：连接断开。", accepted = true, lastSuccessAtMs = 0L)
        assertTrue(view.accepted)
        assertFalse(view.body, view.body.contains("桌面已接受本轮"))
        assertTrue(view.body, view.body.contains("增量输出中断"))
        assertEquals(ChatFailureKind.OTHER, view.kind)
    }

    @Test fun officialRelayNeverAsksForStreaming() = runBlocking {
        val streamCalls = AtomicInteger()
        val recording = OpenAiChatClient(streamTransport = { _, _, _, _, _ ->
            streamCalls.incrementAndGet()
            StreamOpen.Transport(Http.TransportError.NETWORK)
        })
        val model = appModel()
        val router = ModelTurnRouter(model, model.rpc, recording)
        val session = model.newSession("s")
        val outcome = router.run(TurnRequest(
            session = session,
            userText = "你好",
            history = listOf(ChatModelMessage("user", "你好")),
            selection = ModelSelection(ModelSource.OFFICIAL, "m1", "", "官网模型"),
            ownerUserId = "local",
            requestId = "req-1",
        ))
        // 本机没有官网会话时 relay 状态探针直接失败；无论走多远都不得发出增量请求。
        assertTrue(outcome is TurnOutcome.Failure)
        assertEquals(0, streamCalls.get())
        // 请求体本身钉死：永远非流式。
        assertFalse(officialRelayBody("m1", listOf(ChatModelMessage("user", "hi"))).getBoolean("stream"))
    }

    @Test fun relayStreamRefusalIsPresentedHonestly() {
        val reply = Http.Reply(400, JSONObject("""{"error":{"code":"RELAY_STREAM_UNSUPPORTED"}}"""),
            body = """{"error":{"code":"RELAY_STREAM_UNSUPPORTED"}}""")
        val message = officialRelayFailureMessage("RELAY_STREAM_UNSUPPORTED", reply)
        assertTrue(message, message.contains("非流式"))
        assertFalse(message, message.contains(ReplyDelivery.LIVE_LABEL))
    }
}
