package app.marguerite.phone

import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * `models.profiles.list` 的 `effectiveCapabilities` 解析纪律（走真实的 [DesktopChatBridge.listModels]）。
 *
 * 夹具里的 8 个键名**故意写死在这里**，不从被测实现里取：夹具若跟着实现走，实现把白名单
 * 改坏（多一个 `declared` / 少一个 `text`）时夹具会一起漂移，断言就再也红不了。
 *
 * - 能力 = 白名单 8 键中值为 `true` 的；`false` / 缺失 / 非布尔一律不计入；
 * - `declared`（元标志）与 `*_endpoint` / `*_params`（端点与参数覆盖）不是能力；
 * - `null` = 未知（缺失 / 不是对象 / 形状不可识别），空列表 = 确认为无任何能力 —— 两者不得互相退化。
 */
class DesktopModelCapabilitiesTest {
    private class ProfilesGateway(private val payload: JVal) : DesktopRpcGateway {
        val calls = mutableListOf<String>()
        var lastParams: JVal? = null
        var lastTimeoutMs: Long = -1
        override val statusText: String = "unit-test"
        override suspend fun invokeForModel(method: String, params: JVal, timeoutMs: Long): RpcResult {
            calls += method
            lastParams = params
            lastTimeoutMs = timeoutMs
            return RpcResult.Ok(payload)
        }
        override suspend fun awaitTerminalEvent(sessionKey: String, taskId: String, timeoutMs: Long): DesktopTerminalEvent =
            DesktopTerminalEvent.Disconnected
    }

    /** core `ModelCapabilities` 的 8 个模态布尔键（`declared` 与端点/参数键不在其中）。 */
    private val flags = listOf(
        "text",
        "image_input",
        "image_output",
        "video_output",
        "video_end_frame",
        "video_reference_subject",
        "audio_input",
        "audio_output",
    )

    /** 造一个 8 键齐全、只有 [on] 为 true 的能力对象。 */
    private fun flagsJson(vararg on: String): String =
        flags.joinToString(",", "{", "}") { key -> "\"" + key + "\":" + if (key in on) "true" else "false" }

    private fun gateway(effective: String?): ProfilesGateway {
        val caps = if (effective == null) "" else ",\"effectiveCapabilities\":" + effective
        val row = "{\"id\":\"p1\",\"label\":\"桌面档案\",\"provider\":\"openai\",\"model\":\"m1\"," +
            "\"kind\":\"Cloud\",\"active\":true" + caps + "}"
        return ProfilesGateway(Json.parse("{\"ok\":true,\"profiles\":[" + row + "]}"))
    }

    private fun modelOf(effective: String?): DesktopModel {
        val rows = runBlocking { DesktopChatBridge(gateway(effective)).listModels() }.getOrThrow()
        assertEquals(1, rows.size)
        return rows.single()
    }

    @Test fun falseFlagIsNotACapability() {
        val caps = modelOf(flagsJson("image_input")).capabilities
        assertNotNull("8 键齐全且带布尔值，形状可识别", caps)
        assertFalse("text:false 不得算能力", caps!!.contains("text"))
        assertEquals(listOf("image_input"), caps)
    }

    @Test fun trueFlagsAreKept() {
        val caps = modelOf(flagsJson(*flags.toTypedArray())).capabilities
        assertNotNull(caps)
        assertEquals(8, caps!!.size)
        assertEquals(flags.toSet(), caps.toSet())
        assertTrue("text:true 必须保留", caps.contains("text"))
    }

    @Test fun declaredIsNotACapability() {
        val caps = modelOf("{\"text\":true,\"declared\":true}").capabilities
        assertEquals(listOf("text"), caps)
        assertFalse("declared 是元标志，不是能力", caps!!.contains("declared"))
    }

    @Test fun endpointsAndParamsAreNotCapabilities() {
        val caps = modelOf(
            "{\"text\":true,\"image_output\":false," +
                "\"image_endpoint\":\"/v1/images/generations\"," +
                "\"video_endpoint\":\"/v1/videos/generations\"," +
                "\"audio_endpoint\":\"/v1/audio/speech\"," +
                "\"image_params\":{\"size\":\"1024x1024\",\"n\":1}," +
                "\"video_params\":{\"duration\":5,\"aspect_ratio\":\"16:9\"}," +
                "\"audio_params\":{\"voice\":\"alloy\",\"format\":\"mp3\"}}",
        ).capabilities
        assertEquals(listOf("text"), caps)
        assertTrue("端点与参数不是能力", caps!!.none { it.contains("endpoint") || it.contains("params") })
    }

    @Test fun nonBooleanFlagValueIsNotACapability() {
        val caps = modelOf("{\"text\":\"true\",\"image_input\":true}").capabilities
        assertEquals(listOf("image_input"), caps)
        assertFalse("非布尔值不得算能力", caps!!.contains("text"))
    }

    @Test fun missingFieldIsUnknownNotEmpty() {
        assertNull("字段缺失是未知，不得退化成空列表", modelOf(null).capabilities)
    }

    @Test fun nonObjectFieldIsUnknown() {
        listOf("\"text\"", "[\"text\",\"image_input\"]", "null", "42", "true").forEach { raw ->
            assertNull("effectiveCapabilities=$raw 不是对象，必须判未知", modelOf(raw).capabilities)
        }
    }

    @Test fun unrecognizedShapeIsUnknown() {
        listOf(
            "{}",
            "{\"declared\":true}",
            "{\"capabilities\":[\"text\"]}",
            "{\"image_endpoint\":\"/v1/images/generations\"}",
        ).forEach { raw ->
            assertNull("effectiveCapabilities=$raw 形状不可识别，必须判未知（不得当成确认无能力）", modelOf(raw).capabilities)
        }
    }

    @Test fun allFlagsFalseIsConfirmedEmptyNotUnknown() {
        val caps = modelOf(flagsJson()).capabilities
        assertNotNull("8 键全 false 是「确认为无能力」，不是未知", caps)
        assertTrue(caps!!.isEmpty())
    }

    @Test fun listMethodNameAndOtherFieldsAreUnchanged() {
        val gateway = gateway(flagsJson("text"))
        val row = runBlocking { DesktopChatBridge(gateway).listModels() }.getOrThrow().single()
        assertEquals(listOf("models.profiles.list"), gateway.calls)
        assertEquals(JVal.EMPTY_OBJ, gateway.lastParams)
        assertEquals(10_000L, gateway.lastTimeoutMs)
        assertEquals("p1", row.id)
        assertEquals("桌面档案", row.label)
        assertEquals("openai", row.provider)
        assertEquals("m1", row.modelId)
        assertEquals("Cloud", row.kind)
        assertTrue(row.active)
    }
}
