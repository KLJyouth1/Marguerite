package app.marguerite.phone

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import java.io.ByteArrayInputStream
import java.io.ByteArrayOutputStream
import java.nio.charset.StandardCharsets.UTF_8
import org.junit.Test

/**
 * RPC 通道与解析层的 JVM 单测：不连真机、不连真网关，用脚本化 [RpcPipe] 把整场
 * WebSocket 对话喂给 [RpcChannel]。断言的重点不是「能跑」，而是**诚实性**：
 * 没回读到的东西一律是 UNKNOWN / null / 未上报，绝不提前变绿。
 *
 * 注意：这里的 token 只是字面量 "unit-test-token"，与任何真实网关令牌无关。
 */
class RpcTest {

    /** 脚本化通道：read 依次吐出预置帧，读完就 null（等价于「没等到」）。 */
    private class ScriptedPipe(private val lines: List<String>) : RpcPipe {
        val written = ArrayList<String>()
        var closes = 0
        private var i = 0
        override fun read(timeoutMs: Long): String? = if (i < lines.size) lines[i++] else null
        override fun write(text: String): Boolean { written.add(text); return true }
        override fun close() { closes++ }
    }

    private fun helloFrame(methods: List<String> = listOf("mcp.servers.list", "skills.list")) =
        """{"type":"res","id":"r1","ok":true,"features":{"methods":[${methods.joinToString(",") { "\"$it\"" }}]},"policy":{"tick_interval_ms":15000}}"""

    private val challenge = """{"type":"event","event":"connect.challenge","nonce":"n1"}"""

    // ---------- 地址与帧编码 ----------

    @Test fun wsUrlFrom_mapsEveryScheme() {
        assertEquals("ws://127.0.0.1:18790/ws", wsUrlFrom("http://127.0.0.1:18790"))
        assertEquals("ws://127.0.0.1:18790/ws", wsUrlFrom("http://127.0.0.1:18790/"))
        assertEquals("wss://desk.example/ws", wsUrlFrom("https://desk.example"))
        assertEquals("ws://127.0.0.1:18790/ws", wsUrlFrom("ws://127.0.0.1:18790"))
    }

    @Test fun wsFrames_encodeMasksAndMatchesRfc6455() {
        val out = WsFrames.encode(WsFrames.OP_TEXT, "hi".toByteArray(UTF_8), byteArrayOf(1, 2, 3, 4))
        // FIN=1 opcode=1 ｜ MASK=1 len=2 ｜ 4 字节 mask ｜ 掩码后的载荷（统一按无符号读）
        assertEquals(listOf(0x81, 0x82, 1, 2, 3, 4, 'h'.code xor 1, 'i'.code xor 2), out.map { it.toInt() and 0xFF })
    }

    @Test fun wsFrames_encodeUsesExtendedLengthFor200Bytes() {
        val payload = ByteArray(200) { (it % 251).toByte() }
        val out = WsFrames.encode(WsFrames.OP_TEXT, payload, byteArrayOf(9, 9, 9, 9))
        assertEquals(0x81, out[0].toInt() and 0xFF)
        assertEquals(0x80 or 126, out[1].toInt() and 0xFF)
        assertEquals(0, out[2].toInt() and 0xFF); assertEquals(200, out[3].toInt() and 0xFF)
        assertEquals(200 + 8, out.size)   // 1 字节首 + 3 字节长度 + 4 字节 mask + 200 载荷
        assertEquals(payload[0].toInt() xor 9, out[8].toInt() and 0xFF)
    }

    @Test fun wsFrames_readRejectsMaskedServerFrames() {
        val payload = "hello gateway".toByteArray(UTF_8)
        val server = ByteArrayOutputStream()
        server.write(0x81); server.write(payload.size); server.write(payload)
        val f = WsFrames.read(ByteArrayInputStream(server.toByteArray()))
        assertTrue(f.fin); assertEquals(WsFrames.OP_TEXT, f.op)
        assertEquals(String(payload, UTF_8), String(f.payload, UTF_8))

        // 客户端帧带掩码位：read() 必须拒绝，不能把掩码字节当载荷
        val client = WsFrames.encode(WsFrames.OP_TEXT, payload, byteArrayOf(5, 6, 7, 8))
        try {
            WsFrames.read(ByteArrayInputStream(client))
            fail("masked server frame should be rejected")
        } catch (e: IllegalArgumentException) {
            assertTrue(e.message!!.contains("masked"))
        }
    }

    @Test fun wsFrames_nextMessageReassemblesFragmentsAndSurfacesPing() {
        fun frame(fin: Boolean, op: Int, text: String): ByteArray {
            val p = text.toByteArray(UTF_8)
            val b = ByteArrayOutputStream()
            b.write((if (fin) 0x80 else 0x00) or op); b.write(p.size); b.write(p)
            return b.toByteArray()
        }
        val stream = ByteArrayInputStream(frame(false, WsFrames.OP_TEXT, "ab") + frame(true, WsFrames.OP_CONT, "cd"))
        assertEquals("abcd", (WsFrames.nextMessage(stream) as WsFrames.In.Text).value)

        val ping = ByteArrayOutputStream().apply { write(0x80 or WsFrames.OP_PING); write(0) }
        assertTrue(WsFrames.nextMessage(ByteArrayInputStream(ping.toByteArray())) is WsFrames.In.Ping)

        val close = ByteArrayOutputStream().apply {
            write(0x80 or WsFrames.OP_CLOSE)
            write(2); write(0x03); write(0xE8) // 1000 = normal closure
        }
        assertEquals(1000, (WsFrames.nextMessage(ByteArrayInputStream(close.toByteArray())) as WsFrames.In.Closed).code)
    }

    // ---------- 握手状态机 ----------

    @Test fun handshakeHelloCapturesServerMethodFace() {
        val pipe = ScriptedPipe(listOf(challenge, """{"type":"event","event":"tick"}""", helloFrame()))
        val ch = RpcChannel(pipe, "unit-test-token")
        val hs = ch.handshake()
        assertTrue(hs is RpcChannel.Handshake.Hello)
        hs as RpcChannel.Handshake.Hello
        assertEquals(listOf("mcp.servers.list", "skills.list"), hs.methods)
        assertEquals(15000L, hs.tickMs)
        assertEquals(hs.methods, ch.methods)
        // 帧契约：type=req、method=connect、minProtocol/maxProtocol、auth.token 都得在
        val sent = Json.parseOrNull(pipe.written.single()) as JVal.JObj
        assertEquals("req", sent.str("type")); assertEquals("connect", sent.str("method"))
        assertEquals(3, sent.obj("params")?.intLoose("minProtocol"))
        assertEquals(3, sent.obj("params")?.intLoose("maxProtocol"))
        assertEquals("unit-test-token", sent.obj("params")?.obj("auth")?.str("token"))
    }

    @Test fun handshakeWithoutFeaturesStillHelloWithEmptyFace() {
        val hs = RpcChannel(ScriptedPipe(listOf(challenge, """{"type":"res","id":"r1","ok":true}""")), "t").handshake()
        assertTrue(hs is RpcChannel.Handshake.Hello)
        // 服务端没列 features.methods → 支持面为空，UI 的所有 supports() 都该是 false
        assertEquals(emptyList<String>(), (hs as RpcChannel.Handshake.Hello).methods)
    }

    @Test fun handshakeRejectIsReturnedNotThrown() {
        val pipe = ScriptedPipe(
            listOf(challenge, """{"type":"res","id":"r1","ok":false,"error":{"code":"UNAUTHORIZED","message":"bad token","retryable":false}}"""),
        )
        val hs = RpcChannel(pipe, "unit-test-token").handshake()
        assertTrue(hs is RpcChannel.Handshake.Rejected)
        assertEquals("UNAUTHORIZED", (hs as RpcChannel.Handshake.Rejected).code)
    }

    @Test fun handshakeBrokenWhenChannelNeverAnswers() {
        val pipe = ScriptedPipe(listOf(challenge))
        val ch = RpcChannel(pipe, "unit-test-token")
        val hs = ch.handshake(readTimeoutMs = 60)
        assertTrue(hs is RpcChannel.Handshake.Broken)
        // 通道由调用方负责关：GatewayRpc 收到 Broken 后会 ch.close()，这里验语义闭环
        ch.close()
        assertEquals(1, pipe.closes)
    }

    @Test fun handshakeFailsFastWithoutChallenge() {
        val hs = RpcChannel(ScriptedPipe(emptyList()), "unit-test-token").handshake(readTimeoutMs = 40)
        assertTrue(hs is RpcChannel.Handshake.Broken)
    }

    @Test fun callAnswersPingAndIgnoresEvents() {
        val pipe = ScriptedPipe(
            listOf(
                """{"type":"event","event":"run.update"}""",
                """{"type":"ping"}""",
                """{"type":"res","id":"r1","ok":true,"payload":{"servers":[{"name":"fs","url":"http://x"}]}}""",
            ),
        )
        val r = RpcChannel(pipe, "unit-test-token").call("mcp.servers.list", JVal.EMPTY_OBJ, timeoutMs = 500)
        assertTrue(r is RpcResult.Ok)
        assertEquals(1, (r as RpcResult.Ok).payload.arr("servers").size)
        assertTrue(pipe.written.any { it == """{"type":"pong"}""" })
    }

    @Test fun callMapsUnauthorizedAndMethodNotFoundDifferently() {
        val auth = RpcChannel(ScriptedPipe(listOf("""{"type":"res","id":"r1","ok":false,"error":{"code":"UNAUTHORIZED"}}""")), "t")
            .call("skills.list", JVal.EMPTY_OBJ, 500)
        assertTrue(auth === RpcResult.AuthRejected)

        val missing = RpcChannel(ScriptedPipe(listOf("""{"type":"res","id":"r1","ok":false,"error":{"code":"METHOD_NOT_FOUND","message":"no such method"}}""")), "t")
            .call("skills.setEnabled", JVal.EMPTY_OBJ, 500)
        assertTrue(missing is RpcResult.ServerError)
        assertEquals("METHOD_NOT_FOUND", (missing as RpcResult.ServerError).code)

        val numeric = RpcChannel(ScriptedPipe(listOf("""{"type":"res","id":"r1","ok":false,"error":{"code":2401,"message":"expired"}}""")), "t")
            .call("skills.list", JVal.EMPTY_OBJ, 500)
        assertEquals("2401", (numeric as RpcResult.ServerError).code)

        val nothing = RpcChannel(ScriptedPipe(emptyList()), "t").call("skills.list", JVal.EMPTY_OBJ, 40)
        assertTrue(nothing === RpcResult.Unreachable)
    }

    // ---------- 解析层：缺字段就标「未上报」，不许编 ----------

    @Test fun parseMcpServersLeavesUnknownsUnknown() {
        val payload = Json.parseOrNull(
            """{"ok":true,
               "servers":[{"name":"fs","url":"http://127.0.0.1:9"},{"name":"nope"},
                          {"name":"toolhost","command":"npx","args":["-y","x"],"env":["KEY"]}],
               "catalog":[{"id":"fs","display":"文件系统","domains":["研发"],"pin":{"version":"1.2.3"},"installTier":"official","repo":"https://fs/docs"},
                          {"id":"github","display":"GitHub","domains":["办公"],"repo":"https://x/y"}]}""",
        )!!
        val (rows, catalog) = parseMcpServers(payload)
        assertEquals(3, rows.size)
        val fs = rows.first { it.name == "fs" }
        assertEquals("HTTP", fs.transport)
        // status 不在 list 里，所以健康必须是 UNKNOWN（UI 写「未接通」），不能默认就绪。
        assertEquals(McpHealth.UNKNOWN, fs.health)
        assertNull(fs.toolCount)
        assertEquals("1.2.3", fs.version)
        assertEquals("official", fs.source)
        val host = rows.first { it.name == "toolhost" }
        assertEquals("STDIO", host.transport)
        assertEquals(listOf("-y", "x"), host.args)
        assertEquals(listOf("KEY"), host.envKeys)
        // 目录里没登记的服务器：版本/来源都得写「未上报 / 自配」
        assertEquals("未上报", rows.first { it.name == "nope" }.version)
        assertEquals("自配", rows.first { it.name == "nope" }.source)
        assertEquals(2, catalog.size)
        val gh = catalog.first { it.name == "github" }
        assertEquals("unmeasured", gh.countBasis)
        assertEquals(null, gh.toolsCount)
        assertEquals("未上报", gh.version)
        // 名字为空的行不进气泡列表（防御畸形返回）
        assertEquals(0, parseMcpServers(Json.parseOrNull("""{"servers":[{"url":"http://x"}]}""")!!).first.size)
    }

    @Test fun mergeMcpHealthOnlyTrustsReportedRows() {
        val payload = Json.parseOrNull("""{"servers":[{"name":"fs","status":"ready","tools":["a","b"],"lastError":""},{"name":"bad","status":"failed","lastError":"boom"}]}""")!!
        val status = parseMcpStatus(payload)
        val (rows, _) = parseMcpServers(Json.parseOrNull("""{"servers":[{"name":"fs","url":"http://a"},{"name":"bad","url":"http://b"},{"name":"ghost","url":"http://c"}]}""")!!)
        val merged = mergeMcpHealth(rows, status)
        assertEquals(McpHealth.READY, merged.first { it.name == "fs" }.health)
        assertEquals(2, merged.first { it.name == "fs" }.toolCount)
        assertEquals(McpHealth.FAILED, merged.first { it.name == "bad" }.health)
        assertEquals("boom", merged.first { it.name == "bad" }.lastError)
        // 状态表没提的 ghost：保持「未接通」，不算绿也不算红
        assertEquals(McpHealth.UNKNOWN, merged.first { it.name == "ghost" }.health)
        assertEquals("未接通", McpHealth.UNKNOWN.label())
        assertEquals("就绪", McpHealth.READY.label())
        assertEquals(emptyMap<String, McpStatusEntry>(), parseMcpStatus(Json.parseOrNull("{}")!!))
    }

    @Test fun parseToolsListKeepsPerServerErrorVisible() {
        val payload = Json.parseOrNull(
            """{"tools":[{"server":"fs","name":"read"},{"server":"fs","name":"write"},{"server":"bad","name":"never"}],
               "servers":[{"name":"fs","ok":true},{"name":"bad","ok":false,"error":"handshake timeout"}]}""",
        )!!
        val (toolRows, byServer) = parseToolsList(payload)
        assertEquals(3, toolRows.size)
        assertEquals(listOf("read", "write"), byServer.getValue("fs").tools)
        assertTrue(byServer.getValue("fs").ok)
        assertFalse(byServer.getValue("bad").ok)
        assertEquals("handshake timeout", byServer.getValue("bad").error)
        // tools[] 里出现但 servers[] 没列的名字不许凭空消失
        val orphan = parseToolsList(Json.parseOrNull("""{"tools":[{"server":"orphan","name":"t"}],"servers":[]}""")!!).second
        assertEquals(listOf("t"), orphan.getValue("orphan").tools)
    }

    @Test fun parseSkillsListMergesDisabledRows() {
        val payload = Json.parseOrNull(
            """{"skills":[{"name":"deep-research","description_zh":"深度研究","enabled":true,"layer":"core","triggers":["研究"],"file_path":"/s/a.md"},
               {"name":"no-enabled-field"}],
               "disabledSkills":[{"name":"paper","file_path":"/s/b.md","enabled":false},
                                 {"name":"deep-research","file_path":"/dup"}]}""",
        )!!
        val rows = parseSkillsList(payload)
        // deep-research 已在 skills 里，disabledSkills 的重复项不得覆盖真实状态
        assertEquals(3, rows.size)
        val first = rows.first { it.name == "deep-research" }
        assertTrue(first.enabled); assertEquals("深度研究", first.description); assertEquals(listOf("研究"), first.triggers)
        assertTrue(rows.first { it.name == "no-enabled-field" }.enabled)
        val off = rows.first { it.name == "paper" }
        assertFalse(off.enabled); assertEquals("disabled", off.status); assertEquals("/s/b.md", off.filePath)
        assertEquals("未上报", off.version)
    }

    @Test fun parseSkillGetRefusesAnonymousPayload() {
        assertNull(parseSkillGet(Json.parseOrNull("""{"content":"x"}""")!!))
        val d = parseSkillGet(Json.parseOrNull("""{"name":"a","description":"desc","content":"body","enabled":false}""")!!)
        assertEquals("body", d!!.content)
        assertFalse(d.row.enabled)
        assertEquals("desc", d.row.description)
    }

    // ---------- UI 口径：没连接就不许出现计数 ----------

    @Test fun subtitlesHideCountsUntilChannelIsReady() {
        val rows = listOf(
            McpRow("fs", "HTTP", "1", "official", true, McpHealth.READY, 3, "", "http://a", "", emptyList(), emptyList(), false, false),
            McpRow("off", "HTTP", "1", "自配", false, McpHealth.FAILED, null, "", "http://b", "", emptyList(), emptyList(), false, false),
        )
        assertEquals("1/2 启用 · 网关实时", mcpSubtitle(RpcPhase.READY, rows))
        for (p in listOf(RpcPhase.IDLE, RpcPhase.CONNECTING, RpcPhase.RPC_UNAUTHORIZED, RpcPhase.UNREACHABLE)) {
            val text = mcpSubtitle(p, rows)
            assertEquals("未连接 · 数据不落地", text)
            // 断网时的副标题里绝不能出现任何计数
            assertFalse(text.contains("/"))
        }
        assertEquals("网关里没有 MCP 服务器", mcpSubtitle(RpcPhase.READY, emptyList()))

        val skills = listOf(
            SkillRow("a", "", "1", "x", "ok", "core", "md", "builtin", "", true, emptyList(), "", true),
            SkillRow("b", "", "1", "x", "disabled", "core", "md", "builtin", "", false, emptyList(), "", false),
        )
        assertEquals("1/2 项网关技能启用 · 实时", skillsSubtitle(RpcPhase.READY, skills))
        assertEquals("未连接 · 显示本机清单", skillsSubtitle(RpcPhase.RPC_UNAUTHORIZED, skills))
        assertEquals("网关没有扫描到技能", skillsSubtitle(RpcPhase.READY, emptyList()))
    }

    @Test fun methodBadgeNeverCallsLocalWriteSynced() {
        assertEquals("未连接 · 未同步到桌面端", methodBadge(connected = false, supported = true))
        assertEquals("当前网关版本不支持", methodBadge(connected = true, supported = false))
        assertEquals("已同步到桌面端", methodBadge(connected = true, supported = true))
        assertEquals("本地暂存，未同步到桌面端", LOCAL_ONLY_BADGE)
        assertEquals("工具数未上报", toolCountLabel(null))
        assertEquals("3 个工具", toolCountLabel(3))
    }

    @Test fun phaseLabelsNeverPromiseSuccess() {
        // 未授权态的文案必须点名「设备令牌」这一真实原因，而不是笼统报错
        assertTrue(RpcPhase.RPC_UNAUTHORIZED.detail().contains("设备令牌"))
        assertTrue(RpcPhase.UNREACHABLE.detail().contains("端口转发"))
        assertEquals("RPC 未授权", RpcPhase.RPC_UNAUTHORIZED.label())
        assertEquals("RPC 已连接", RpcPhase.READY.label())
    }

    @Test fun errorTextNamesTheRealReason() {
        assertTrue(rpcErrorText("UNAUTHORIZED", "").contains("设备令牌"))
        assertTrue(rpcErrorText("NOT_FOUND", "x").contains("不支持"))
        assertTrue(rpcErrorText("MCP_PROBE_FAILED", "conn refused").contains("conn refused"))
        // 未知码原样回显，不粉饰成成功
        assertTrue(rpcErrorText("WEIRD_CODE", "").contains("WEIRD_CODE"))
        assertNull(rpcErrorFrameError(Json.parseOrNull("""{"ok":true}""")))
        assertEquals("1404", rpcErrorFrameError(Json.parseOrNull("""{"error":{"code":1404,"message":"gone","retryable":true}}"""))!!.code)
    }

    @Test fun desktopProfileErrorsPreservePermissionGuidanceInsteadOfRawCode() {
        val scope = desktopProfileRpcError("SCOPE_MISSING", "denied")
        assertTrue(scope, scope.contains("升档"))
        assertFalse(scope, scope.contains("网关版本不支持"))
        assertFalse(scope, scope.contains("重新签发配对码"))

        val method = desktopProfileRpcError("DEVICE_METHOD_NOT_ALLOWED", "denied")
        assertTrue(method, method.contains("桌面端"))
        assertFalse(method, method.contains("重新签发配对码"))

        val unsupported = desktopProfileRpcError("METHOD_NOT_FOUND", "missing")
        assertTrue(unsupported, unsupported.contains("不支持"))
        assertFalse(unsupported, unsupported.contains("重新签发配对码"))
    }

    @Test fun grantsRoundTripAndStayScopedPerServer() {
        val map = parseGrantMap("fs/read=1;fs/write=0;junk")
        assertEquals(Grant.ALLOWED, map.getValue("fs/read"))
        assertEquals(Grant.DENIED, map.getValue("fs/write"))
        assertEquals(Grant.UNSET, map[grantKey("other", "read")] ?: Grant.UNSET)
        // 不同服务器的同名工具互不串权
        assertEquals("fs/read", grantKey("fs", "read"))
        assertEquals(map, parseGrantMap(serializeGrantMap(map)))
        assertEquals("", serializeGrantMap(mapOf("x/y" to Grant.UNSET)))
        assertEquals(emptyMap<String, Grant>(), parseGrantMap(""))
    }

    @Test fun mcpHealthOfOnlyKnowsReportedStatuses() {
        assertEquals(McpHealth.READY, mcpHealthOf("ready"))
        assertEquals(McpHealth.NOT_STARTED, mcpHealthOf("not_started"))
        assertEquals(McpHealth.UNKNOWN, mcpHealthOf(null))
        assertEquals(McpHealth.UNKNOWN, mcpHealthOf("whatever-future-version-sends"))
    }

    @Test fun transportLabelNeedsAnActualEndpoint() {
        assertEquals("SSE", mcpTransportLabel("http://x/sse", ""))
        assertEquals("HTTP", mcpTransportLabel("https://x/mcp", ""))
        assertEquals("STDIO", mcpTransportLabel("", "npx"))
        // 两边都没填 = 未知，不许猜成 HTTP
        assertEquals("未知", mcpTransportLabel("", ""))
    }

    @Test fun jsonLayerRoundTripsRpcFrames() {
        val frame = JVal.obj(
            "type" to JVal.str("req"),
            "id" to JVal.str("r7"),
            "method" to JVal.str("mcp.servers.add"),
            "params" to JVal.obj("name" to JVal.str("中文 \"quoted\""), "enabled" to JVal.bool(false), "args" to JVal.arr(listOf(JVal.num(1)))),
        )
        val back = Json.parse(Json.write(frame))
        assertEquals("req", back.str("type"))
        assertEquals("中文 \"quoted\"", back.obj("params")?.str("name"))
        assertFalse(back.obj("params")!!.bool("enabled"))
        assertEquals(1, back.obj("params")?.arr("args")?.size)
        assertNull(Json.parseOrNull("{broken"))
    }

    // ---------- 预置目录：界面上的动态计数得有账可查 ----------

    @Test fun mcpPresetsCountsMatchTheirOwnLabels() {
        val all = McpPresets.ALL
        assertEquals(all.size, all.map { it.name }.distinct().size)
        assertTrue(all.none { it.name.isBlank() })
        // 桌面目录只收录 verified / guide（pending 不上手机）；官方运行时预设另用 needs_key 表示待授权诊断。
        assertTrue(all.all { it.status == "verified" || it.status == "guide" || it.status == "needs_key" })
        assertEquals(33, all.size)
        assertEquals(
            all.size,
            all.count { it.status == "verified" } +
                all.count { it.status == "guide" } +
                all.count { it.status == "needs_key" },
        )
        assertTrue(all.count { it.status == "verified" } > 0)
        assertTrue(all.count { it.status == "guide" } > 0)
        assertTrue(all.all { it.description.isNotBlank() })
    }
}
