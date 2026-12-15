package app.marguerite.phone

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class DesktopTurnTest {
    private class ScriptedPipe(private val frames: List<String>) : RpcPipe {
        val written = mutableListOf<String>()
        private var index = 0
        override fun read(timeoutMs: Long): String? = frames.getOrNull(index++)
        override fun write(text: String): Boolean { written += text; return true }
        override fun close() {}
    }

    private fun eventFrame(session: String, task: String, text: String? = null, error: String? = null): String {
        val payload = buildString {
            append("\"session_key\":\"$session\",\"task_id\":\"$task\"")
            if (text != null) append(",\"text_snapshot\":\"$text\"")
            if (error != null) append(",\"code\":\"$error\",\"message\":\"desktop failed\"")
        }
        val event = if (error == null) "session.event.done" else "session.event.error"
        return """{"type":"event","event":"$event","payload":{$payload}}"""
    }

    @Test fun terminalParserMatchesSessionAndTaskAndUsesRealTextSnapshot() {
        val pipe = ScriptedPipe(listOf(
            eventFrame("other", "turn-1", "wrong"),
            eventFrame("android:s1", "old-task", "stale"),
            eventFrame("android:s1", "turn-1", "真实桌面回复"),
        ))
        val channel = RpcChannel(pipe, "token")
        val frames = generateSequence { channel.nextEvent(100) }.toList()
        assertEquals(3, frames.size)
        assertFalse(GatewayRpc.matchesTerminalEvent(frames[0], "android:s1", "turn-1"))
        assertFalse(GatewayRpc.matchesTerminalEvent(frames[1], "android:s1", "turn-1"))
        assertTrue(GatewayRpc.matchesTerminalEvent(frames[2], "android:s1", "turn-1"))
        assertEquals("真实桌面回复", frames.last().payload.str("text_snapshot"))
    }

    @Test fun sourceCodecDistinguishesOfficialCustomDesktopAndLocal() {
        val official = Message("assistant", "a", 1, sourceKey = "official", sourceModelId = "m1")
        val custom = Message("assistant", "b", 2, sourceKey = "custom", sourceModelId = "m2")
        val desktop = Message("assistant", "c", 3, sourceKey = "desktop", sourceModelId = "m3")
        val local = Message("assistant", "d", 4, sourceKey = "local_rule", sourceModelId = "brain")
        assertEquals("官网模型 · m1", messageSource(official)?.label())
        assertEquals("自定义模型 · m2", messageSource(custom)?.label())
        assertEquals("桌面模型 · m3", messageSource(desktop)?.label())
        assertEquals("本机规则", messageSource(local)?.label())
        assertFalse(messageSource(local)!!.label().contains("官网"))
    }

    @Test fun officialAllowedCatalogDoesNotSetRelayCallableState() {
        val model = parseOfficialCatalog(JSONObject("""{"models_catalog":[{"id":"m","allowed":true,"available":true}]}""")).single()
        val selection = ModelSelection(ModelSource.OFFICIAL, model.id, displayName = model.displayName)
        assertEquals("unknown", selection.officialCallState)
        // No parser or mapper is allowed to turn allowed=true into a relay success.
        assertTrue(model.allowed)
    }
}
