package app.marguerite.phone

import android.content.Context
import androidx.test.core.app.ApplicationProvider
import kotlinx.coroutines.runBlocking
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import java.io.ByteArrayInputStream
import java.nio.charset.StandardCharsets
import java.util.concurrent.atomic.AtomicInteger
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey

/**
 * 端点流式能力缓存（Task 2.1e）。
 *
 * 拒绝增量的端点上一轮已经明确拒绝过，本轮就不该再发一次必败的 `stream:true`。
 * 但标记有四条硬纪律，这里逐条钉住：
 *  1. 持久化（跨重启仍生效）且带时间戳，不存任何密钥 / 令牌 / 原始 URL；
 *  2. TTL 到期必须重新探测，绝不永久锁死；端点恢复增量后立即清除；
 *  3. 只有「该端点确实拒绝增量」才落标记：抖动 / 超时 / 5xx / 整段也失败一律不落；
 *  4. 命中标记不得让界面谎称流式：回放文案仍然不含「流式」二字。
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class StreamCapabilityCacheTest {
    private class Bridge : KeyBridge {
        private val keys = linkedMapOf<String, SecretKey>()
        override fun getOrCreate(alias: String): SecretKey = keys.getOrPut(alias) {
            KeyGenerator.getInstance("AES").apply { init(256) }.generateKey()
        }
        override fun delete(alias: String) { keys.remove(alias) }
    }

    private fun prefs(): android.content.SharedPreferences =
        ApplicationProvider.getApplicationContext<Context>()
            .getSharedPreferences("stream-cap-${System.nanoTime()}", Context.MODE_PRIVATE)

    private val model = CustomModel("c1", "缓存夹具", "https://provider.example.test/v1", "m1", ownerUserId = "local")
    private val wholeBody = """{"id":"req-2","model":"m1","choices":[{"message":{"content":"整段回复"}}]}"""
    private val refusedBody = """{"error":{"code":"stream_not_supported"}}"""
    private val incrementalBytes = (
        "data: {\"id\":\"req-1\",\"model\":\"m1\",\"choices\":[{\"delta\":{\"content\":\"增量正文\"},\"finish_reason\":\"stop\"}]}\n\n" +
            "data: [DONE]\n\n"
        ).toByteArray(StandardCharsets.UTF_8)

    private fun wholeTransport(calls: AtomicInteger): ModelHttpTransport = { _, _, _, _, _, _ ->
        calls.incrementAndGet()
        Http.Reply(200, JSONObject(wholeBody), body = wholeBody)
    }

    private fun refusedStream(calls: AtomicInteger, status: Int = 400): StreamTransport = { _, _, _, _, _ ->
        calls.incrementAndGet()
        StreamOpen.Rejected(status, "application/json", refusedBody)
    }

    private fun incrementalStream(calls: AtomicInteger): StreamTransport = { _, _, _, _, _ ->
        calls.incrementAndGet()
        StreamOpen.Opened(200, "text/event-stream", ByteArrayInputStream(incrementalBytes))
    }

    private fun ask(): List<ChatModelMessage> = listOf(ChatModelMessage("user", "hi"))

    @Test fun refusedEndpointIsMarkedAndTheNextTurnSkipsTheProbe() = runBlocking {
        val preferences = prefs()
        var clock = 1_000_000L
        val memory = PrefsStreamSupportMemory(preferences, nowMs = { clock })
        val streamCalls = AtomicInteger()
        val wholeCalls = AtomicInteger()
        val client = OpenAiChatClient(
            transport = wholeTransport(wholeCalls),
            streamTransport = refusedStream(streamCalls),
            streamSupport = memory,
        )

        val first = client.chatStreaming(model, "unit-key", emptyMap(), ask())
        assertTrue("首轮必须先探测再回退，实际是 $first", first is StreamTurn.Replayed)
        assertEquals(1, streamCalls.get())
        assertEquals(1, wholeCalls.get())

        val second = client.chatStreaming(model, "unit-key", emptyMap(), ask())
        assertTrue(second is StreamTurn.Replayed)
        assertEquals("命中标记后不得再发 stream:true", 1, streamCalls.get())
        assertEquals("命中标记后只发一次整段请求", 2, wholeCalls.get())
        val note = ReplyDelivery.replayNote((second as StreamTurn.Replayed).reason)
        assertTrue(note, note.contains("整段返回"))
        assertFalse("回放文案不得出现「流式」：$note", note.contains("流式"))

        // 标记必须持久化：换一个新的记忆实例（模拟进程重启）仍然命中。
        val restarted = PrefsStreamSupportMemory(preferences, nowMs = { clock })
        assertTrue("标记必须跨重启仍生效", restarted.refusesIncremental(model.id, model.baseUrl))
        // 标记里不得出现任何密钥、令牌或原始 URL。
        val raw = preferences.getString(PrefsStreamSupportMemory.KEY, "")!!
        assertFalse("标记不得存密钥", raw.contains("unit-key"))
        assertFalse("标记不得回存原始 URL", raw.contains(model.baseUrl))
    }

    @Test fun markerExpiresAfterTtlAndTheEndpointIsProbedAgain() = runBlocking {
        val preferences = prefs()
        var clock = 5_000_000L
        val memory = PrefsStreamSupportMemory(preferences, nowMs = { clock })
        val streamCalls = AtomicInteger()
        val wholeCalls = AtomicInteger()
        val client = OpenAiChatClient(
            transport = wholeTransport(wholeCalls),
            streamTransport = refusedStream(streamCalls),
            streamSupport = memory,
        )
        client.chatStreaming(model, "unit-key", emptyMap(), ask())
        assertEquals(1, streamCalls.get())

        clock += PrefsStreamSupportMemory.TTL_MS - 1
        client.chatStreaming(model, "unit-key", emptyMap(), ask())
        assertEquals("TTL 之内必须继续跳过试错", 1, streamCalls.get())

        clock += 1
        client.chatStreaming(model, "unit-key", emptyMap(), ask())
        assertEquals("TTL 到期必须重新探测，标记不得永久锁死端点", 2, streamCalls.get())
        assertEquals(3, wholeCalls.get())
    }

    @Test fun markerWithAFutureTimestampIsNotTrusted() {
        val preferences = prefs()
        var clock = 10_000L
        val memory = PrefsStreamSupportMemory(preferences, nowMs = { clock })
        memory.markRefused(model.id, model.baseUrl)
        assertTrue(memory.refusesIncremental(model.id, model.baseUrl))
        // 系统时间被回调：标记不得因此把端点永久锁死。
        clock -= 60_000L
        assertFalse(memory.refusesIncremental(model.id, model.baseUrl))
    }

    @Test fun markerIsClearedOnceTheEndpointStreamsAgain() = runBlocking {
        val preferences = prefs()
        var clock = 7_000_000L
        val memory = PrefsStreamSupportMemory(preferences, nowMs = { clock })
        val streamCalls = AtomicInteger()
        val wholeCalls = AtomicInteger()
        var refusing = true
        val stream: StreamTransport = { _, _, _, _, _ ->
            streamCalls.incrementAndGet()
            if (refusing) StreamOpen.Rejected(400, "application/json", refusedBody)
            else StreamOpen.Opened(200, "text/event-stream", ByteArrayInputStream(incrementalBytes))
        }
        val client = OpenAiChatClient(
            transport = wholeTransport(wholeCalls),
            streamTransport = stream,
            streamSupport = memory,
        )
        client.chatStreaming(model, "unit-key", emptyMap(), ask())
        assertTrue(memory.refusesIncremental(model.id, model.baseUrl))

        clock += PrefsStreamSupportMemory.TTL_MS
        refusing = false
        val recovered = client.chatStreaming(model, "unit-key", emptyMap(), ask())
        assertTrue("端点恢复增量后必须真增量，实际是 $recovered", recovered is StreamTurn.Streamed)
        assertEquals("增量正文", (recovered as StreamTurn.Streamed).text)
        assertFalse("重新探测成功必须清除标记", memory.refusesIncremental(model.id, model.baseUrl))

        val again = client.chatStreaming(model, "unit-key", emptyMap(), ask())
        assertTrue("标记清除后不得再被跳过，实际是 $again", again is StreamTurn.Streamed)
        assertEquals(3, streamCalls.get())
    }

    @Test fun jitterTimeoutAnd5xxNeverMarkTheEndpointAsRefusing() = runBlocking {
        val preferences = prefs()
        val memory = PrefsStreamSupportMemory(preferences, nowMs = { 9_000L })
        val wholeCalls = AtomicInteger()

        // 1) 传输层抖动（超时）：与是否支持增量无关。
        val jitterClient = OpenAiChatClient(
            transport = wholeTransport(wholeCalls),
            streamTransport = { _, _, _, _, _ -> StreamOpen.Transport(Http.TransportError.TIMEOUT) },
            streamSupport = memory,
        )
        val jitter = jitterClient.chatStreaming(model, "unit-key", emptyMap(), ask())
        assertTrue("抖动必须交给整段请求，实际是 $jitter", jitter is StreamTurn.Replayed)
        assertFalse("网络抖动不得落标记", memory.refusesIncremental(model.id, model.baseUrl))

        // 2) 5xx：硬失败，不得落标记。
        val serverClient = OpenAiChatClient(
            transport = wholeTransport(wholeCalls),
            streamTransport = { _, _, _, _, _ ->
                StreamOpen.Rejected(503, "application/json", """{"error":{"code":"upstream_down"}}""")
            },
            streamSupport = memory,
        )
        val server = runCatching { serverClient.chatStreaming(model, "unit-key", emptyMap(), ask()) }
        assertTrue("5xx 必须按硬失败抛出，实际是 $server", server.isFailure)
        assertFalse("5xx 不得落标记", memory.refusesIncremental(model.id, model.baseUrl))

        // 3) 增量流中途断开且已收到正文：按中断保留，不得落标记。
        val interruptedClient = OpenAiChatClient(
            transport = wholeTransport(wholeCalls),
            streamTransport = { _, _, _, _, _ ->
                StreamOpen.Opened(
                    200,
                    "text/event-stream",
                    ByteArrayInputStream(
                        "data: {\"choices\":[{\"delta\":{\"content\":\"半句\"}}]}\n\n".toByteArray(StandardCharsets.UTF_8),
                    ),
                )
            },
            streamSupport = memory,
        )
        val interrupted = interruptedClient.chatStreaming(model, "unit-key", emptyMap(), ask())
        assertTrue("没有结束标记必须按中断处理，实际是 $interrupted", interrupted is StreamTurn.Interrupted)
        assertFalse("流中断不得落标记", memory.refusesIncremental(model.id, model.baseUrl))

        // 4) 400 拒绝增量、整段请求也失败：400 可能与增量无关，不得落标记。
        val authBody = """{"error":{"code":"bad_key"}}"""
        val bothFail = OpenAiChatClient(
            transport = { _, _, _, _, _, _ -> Http.Reply(401, JSONObject(authBody), body = authBody) },
            streamTransport = refusedStream(AtomicInteger()),
            streamSupport = memory,
        )
        val failed = runCatching { bothFail.chatStreaming(model, "unit-key", emptyMap(), ask()) }
        assertTrue("整段请求也失败时必须抛出，实际是 $failed", failed.isFailure)
        assertFalse("整段也失败时不得落标记", memory.refusesIncremental(model.id, model.baseUrl))
    }

    @Test fun routerSkipsTheProbeOnceTheEndpointIsKnownToRefuseIncremental() = runBlocking {
        val upstream = LoopbackSseUpstream()
        upstream.responder = { req ->
            if (JSONObject(req.body).optBoolean("stream", false)) {
                LoopbackSseUpstream.Response(400, "application/json") { out ->
                    out.write(refusedBody.toByteArray(StandardCharsets.UTF_8)); out.flush()
                }
            } else {
                LoopbackSseUpstream.Response(200, "application/json") { out ->
                    out.write(wholeBody.toByteArray(StandardCharsets.UTF_8)); out.flush()
                }
            }
        }
        try {
            val context = RuntimeEnvironment.getApplication()
            val preferences = context.getSharedPreferences("stream-cap-router-${System.nanoTime()}", Context.MODE_PRIVATE)
            val vault = PrivateStore(context, Bridge())
            val app = AppModel(preferences, vault)
            app.customModels.setRiskAcknowledged(true)
            val saved = app.customModels.saveDraft(CustomModelDraft(
                displayName = "拒绝增量的端点",
                baseUrl = "http://127.0.0.1:${upstream.port}/v1",
                modelId = "m1",
                apiKey = "synthetic-key",
            ), "local").getOrThrow()
            val session = app.newSession("s")
            suspend fun turn(model: AppModel, session: Session) = model.modelRouter.run(TurnRequest(
                session = session,
                userText = "你好",
                history = listOf(ChatModelMessage("user", "你好")),
                selection = ModelSelection(ModelSource.CUSTOM, "m1", saved.id, "拒绝增量的端点"),
                ownerUserId = "local",
                requestId = "req-1",
            ))

            val first = turn(app, session)
            assertTrue("首轮必须回退成功，实际是 $first", first is TurnOutcome.Success)
            assertEquals("首轮必须先探测一次", 2, upstream.requests.size)
            assertFalse((first as TurnOutcome.Success).streamed)

            val second = turn(app, session)
            assertTrue(second is TurnOutcome.Success)
            assertEquals("命中标记后不得再发 stream:true", 3, upstream.requests.size)
            assertFalse(JSONObject(upstream.requests[2].body).getBoolean("stream"))
            val success = second as TurnOutcome.Success
            assertFalse("命中标记不得谎称流式", success.streamed)
            assertFalse("回放文案不得出现「流式」：${success.detail}", success.detail.contains("流式"))

            // 模拟进程重启：新的 AppModel 读同一份 Preferences，标记必须仍然生效。
            val restarted = AppModel(preferences, vault)
            val third = turn(restarted, restarted.sessions.first())
            assertTrue(third is TurnOutcome.Success)
            assertEquals("重启后标记必须仍然生效", 4, upstream.requests.size)
        } finally {
            upstream.close()
        }
    }
}
