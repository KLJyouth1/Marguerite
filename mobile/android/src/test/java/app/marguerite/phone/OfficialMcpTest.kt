package app.marguerite.phone

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.BufferedInputStream
import java.io.ByteArrayOutputStream
import java.net.ServerSocket
import java.net.SocketTimeoutException
import java.net.URI
import java.net.UnknownHostException

class OfficialMcpTest {
    private val siteOrigin: String = run {
        val uri = URI(BuildConfig.SITE_BASE_URL.trim())
        val basePath = uri.rawPath.orEmpty().trimEnd('/')
        uri.scheme + "://" + uri.rawAuthority + basePath
    }

    @Test fun officialPresetRequiresKeyAndUsesInjectedSiteOrigin() {
        val preset = McpPresets.OFFICIAL

        assertEquals("Marguerite Official", preset.name)
        assertTrue(preset.category.contains("研究"))
        assertTrue(preset.category.contains("金融"))
        assertTrue(preset.description.contains("行情"))
        assertTrue(preset.description.contains("回测"))
        assertTrue(preset.description.contains("模拟盘"))
        assertEquals("$siteOrigin/mcp.html", preset.docsUrl)
        assertEquals("$siteOrigin/api/mcp/v1", preset.endpoint)
        assertEquals("needs_key", preset.status)
        assertTrue(preset.keyRequired)
        assertEquals("$siteOrigin/mcp-apply.html", preset.applyUrl)
        assertEquals("$siteOrigin/account/", preset.manageUrl)
        assertEquals(listOf("market.read", "account.read"), preset.requiredScopes)
        assertFalse(preset.connected)
        assertTrue(McpPresets.ALL.any { it.name == preset.name })
        assertEquals(preset.endpoint, McpPresets.editorUrl(preset.name))
    }

    @Test fun missingSiteOriginUsesRelativePlaceholdersWithoutFakeProductionHost() {
        val preset = McpPresets.officialPreset(null)
        assertEquals("/mcp.html", preset.docsUrl)
        assertEquals("/mcp-apply.html", preset.applyUrl)
        assertEquals("/account/", preset.manageUrl)
        assertEquals("/api/mcp/v1", preset.endpoint)
        assertTrue(preset.description.contains("未配置绝对站点地址"))

        val transport = FakeTransport()
        val result = OfficialMcpDiagnostic.diagnosePreset("secret", transport = transport, preset = preset)
        assertEquals(McpDiagnosticStage.INVALID_ENDPOINT, result.stage)
        assertFalse(result.connected)
        assertTrue(transport.requests.isEmpty())
        assertTrue(result.message.contains("绝对地址"))
    }

    @Test fun siteBasePathIsPreservedWithoutDuplicatingTrailingSlash() {
        val preset = McpPresets.officialPreset("https://docs.example.test/Marguerite/")
        assertEquals("https://docs.example.test/Marguerite/mcp.html", preset.docsUrl)
        assertEquals("https://docs.example.test/Marguerite/api/mcp/v1", preset.endpoint)
    }

    /**
     * 手写协议夹具来源：server/tests/official_mcp/test_protocol_http.py 的真实 initialize/tools/list
     * 响应，以及 server/app/official_mcp/protocol.py 的 serverInfo/tools/_meta.required_scope 结构。
     * FakeTransport 只替代网络；defaultHttpTransportCompletesAgainstLoopbackServer 另覆盖真实 HTTP 传输。
     */
    private class FakeTransport(
        private val replies: MutableList<Reply> = mutableListOf(),
        private val failure: Exception? = null,
    ) : McpTransport {
        data class Reply(val status: Int, val body: String, val error: Exception? = null)

        val requests = mutableListOf<McpRequest>()

        override fun post(request: McpRequest): McpHttpReply {
            requests += request
            failure?.let { throw it }
            val reply = replies.removeAt(0)
            reply.error?.let { throw it }
            return McpHttpReply(reply.status, reply.body)
        }
    }

    private fun initializeResult(serverName: String = "marguerite-official-mcp") =
        """{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2025-03-26","serverInfo":{"name":"$serverName","version":"1"}}}"""

    private fun toolsResult(tools: String) =
        """{"jsonrpc":"2.0","id":2,"result":{"tools":[$tools]}}"""

    private fun tool(name: String, scope: String, readOnly: Boolean = true) =
        """{"name":"$name","description":"$name desc","inputSchema":{"type":"object"},"annotations":{"readOnlyHint":$readOnly},"_meta":{"required_scope":"$scope"}}"""

    @Test fun successfulDiagnosticRunsInitializeThenToolsListAndMapsRealTools() {
        val transport = FakeTransport(
            mutableListOf(
                FakeTransport.Reply(200, initializeResult()),
                FakeTransport.Reply(200, toolsResult(
                    listOf(
                        tool("market.daily_bars", "market.read"),
                        tool("backtest.sma", "backtest.run"),
                        tool("paper.account.snapshot", "paper.trade"),
                        tool("paper.order.place", "paper.trade", readOnly = false),
                    ).joinToString(","),
                )),
            ),
        )
        val secret = "mgmcp_session_secret_should_never_leak"
        val result = OfficialMcpDiagnostic.diagnose(
            endpoint = "https://marguerite.example.invalid/api/mcp/v1",
            apiKey = secret,
            transport = transport,
        )

        assertEquals(McpDiagnosticStage.OK, result.stage)
        assertTrue(result.connected)
        assertEquals(listOf("market.daily_bars", "backtest.sma", "paper.account.snapshot", "paper.order.place"), result.toolNames)
        assertEquals("marguerite-official-mcp", result.serverName)
        assertEquals(2, transport.requests.size)
        assertEquals("initialize", Json.parse(transport.requests[0].body).str("method"))
        assertEquals("tools/list", Json.parse(transport.requests[1].body).str("method"))
        assertEquals(listOf(1.0, 2.0), transport.requests.map { Json.parse(it.body).obj()?.opt("id")?.asDouble() })
        assertTrue(transport.requests.all { it.authorization == "Bearer $secret" })
        assertTrue(transport.requests.none { it.toString().contains(secret) })
        assertEquals("tools/list", result.completedThrough)
        assertEquals(McpToolGroup.MARKET, result.cards.single { it.toolName == "market.daily_bars" }.group)
        assertEquals(McpToolGroup.BACKTEST, result.cards.single { it.toolName == "backtest.sma" }.group)
        assertEquals(McpToolGroup.PAPER, result.cards.single { it.toolName == "paper.account.snapshot" }.group)
        assertEquals(McpToolGroup.PAPER, result.cards.single { it.toolName == "paper.order.place" }.group)
        assertFalse(result.cards.single { it.toolName == "paper.order.place" }.readOnly)
        assertTrue(result.message.contains("4"))
        assertFalse(result.message.contains("已交易"))
        assertFalse(result.message.contains(secret))
        assertNull(result.errorStage)
    }

    @Test fun unauthorizedStopsAtInitializeAndNeverClaimsConnectedOrLeaksKey() {
        val secret = "mgmcp_sensitive_unauthorized_value"
        val transport = FakeTransport(mutableListOf(FakeTransport.Reply(401, """{"code":"INVALID_API_KEY","message":"echo $secret"}""")))
        val result = OfficialMcpDiagnostic.diagnose("https://marguerite.example.invalid/api/mcp/v1", secret, transport)

        assertEquals(McpDiagnosticStage.HTTP_401, result.stage)
        assertEquals("initialize", result.errorStage)
        assertFalse(result.connected)
        assertTrue(result.toolNames.isEmpty())
        assertEquals(1, transport.requests.size)
        assertTrue(result.message.contains("401"))
        assertTrue(result.message.contains("Key"))
        assertFalse(result.message.contains(secret))
        assertFalse(result.message.contains("Bearer"))
    }

    @Test fun forbiddenIsDistinctAndDoesNotRequestTools() {
        val transport = FakeTransport(mutableListOf(FakeTransport.Reply(403, """{"code":"INSUFFICIENT_SCOPE"}""")))
        val result = OfficialMcpDiagnostic.diagnose("https://marguerite.example.invalid/api/mcp/v1", "secret", transport)

        assertEquals(McpDiagnosticStage.HTTP_403, result.stage)
        assertEquals("initialize", result.errorStage)
        assertFalse(result.connected)
        assertEquals(1, transport.requests.size)
        assertTrue(result.message.contains("权限") || result.message.contains("scope"))
    }

    @Test fun timeoutAndNetworkFailuresStayDistinctAndRedactSecrets() {
        val secret = "mgmcp_timeout_sensitive_value"
        val timeout = OfficialMcpDiagnostic.diagnose(
            "https://marguerite.example.invalid/api/mcp/v1", secret,
            FakeTransport(failure = SocketTimeoutException("timeout with $secret")),
        )
        assertEquals(McpDiagnosticStage.TIMEOUT, timeout.stage)
        assertEquals("initialize", timeout.errorStage)
        assertFalse(timeout.connected)
        assertFalse(timeout.message.contains(secret))

        val network = OfficialMcpDiagnostic.diagnose(
            "https://marguerite.example.invalid/api/mcp/v1", secret,
            FakeTransport(failure = UnknownHostException("host unavailable $secret")),
        )
        assertEquals(McpDiagnosticStage.NETWORK, network.stage)
        assertEquals("initialize", network.errorStage)
        assertFalse(network.connected)
        assertFalse(network.message.contains(secret))
    }

    @Test fun malformedOrIncompleteInitializeAndToolsListAreProtocolErrors() {
        val badJson = OfficialMcpDiagnostic.diagnose(
            "https://marguerite.example.invalid/api/mcp/v1", "secret",
            FakeTransport(mutableListOf(FakeTransport.Reply(200, "not-json"))),
        )
        assertEquals(McpDiagnosticStage.PROTOCOL, badJson.stage)
        assertEquals("initialize", badJson.errorStage)
        assertFalse(badJson.connected)

        val wrongVersion = OfficialMcpDiagnostic.diagnose(
            "https://marguerite.example.invalid/api/mcp/v1", "secret",
            FakeTransport(mutableListOf(FakeTransport.Reply(200, initializeResult().replace("2.0", "1.0")))),
        )
        assertEquals(McpDiagnosticStage.PROTOCOL, wrongVersion.stage)

        val missingServerInfo = OfficialMcpDiagnostic.diagnose(
            "https://marguerite.example.invalid/api/mcp/v1", "secret",
            FakeTransport(mutableListOf(FakeTransport.Reply(200, """{"jsonrpc":"2.0","id":1,"result":{}}"""))),
        )
        assertEquals(McpDiagnosticStage.PROTOCOL, missingServerInfo.stage)

        val toolsMissing = OfficialMcpDiagnostic.diagnose(
            "https://marguerite.example.invalid/api/mcp/v1", "secret",
            FakeTransport(mutableListOf(
                FakeTransport.Reply(200, initializeResult()),
                FakeTransport.Reply(200, """{"jsonrpc":"2.0","id":2,"result":{}}"""),
            )),
        )
        assertEquals(McpDiagnosticStage.PROTOCOL, toolsMissing.stage)
        assertEquals("tools/list", toolsMissing.errorStage)
        assertEquals("initialize", toolsMissing.completedThrough)
        assertFalse(toolsMissing.connected)
        assertTrue(toolsMissing.toolNames.isEmpty())
    }

    @Test fun jsonRpcErrorAndHttp500AreNotConnected() {
        val rpcError = OfficialMcpDiagnostic.diagnose(
            "https://marguerite.example.invalid/api/mcp/v1", "secret",
            FakeTransport(mutableListOf(FakeTransport.Reply(200, """{"jsonrpc":"2.0","id":1,"error":{"code":-32600,"message":"bad"}}"""))),
        )
        assertEquals(McpDiagnosticStage.PROTOCOL, rpcError.stage)
        assertFalse(rpcError.connected)

        val http500 = OfficialMcpDiagnostic.diagnose(
            "https://marguerite.example.invalid/api/mcp/v1", "secret",
            FakeTransport(mutableListOf(FakeTransport.Reply(500, "server error"))),
        )
        assertEquals(McpDiagnosticStage.HTTP_OTHER, http500.stage)
        assertFalse(http500.connected)
    }

    @Test fun toolsListAuthorizationFailureKeepsAccurateCompletedStage() {
        val transport = FakeTransport(mutableListOf(
            FakeTransport.Reply(200, initializeResult()),
            FakeTransport.Reply(401, """{"code":"INVALID_API_KEY"}"""),
        ))
        val result = OfficialMcpDiagnostic.diagnose(
            "https://marguerite.example.invalid/api/mcp/v1", "secret", transport,
        )
        assertEquals(McpDiagnosticStage.HTTP_401, result.stage)
        assertEquals("tools/list", result.errorStage)
        assertEquals("initialize", result.completedThrough)
        assertFalse(result.connected)
        assertTrue(result.message.contains("tools/list"))
        assertTrue(result.message.contains("401"))
        assertFalse(result.message.contains("未继续请求工具列表"))
    }

    @Test fun serverEchoOfSessionKeyIsRedactedFromServerName() {
        val secret = "mgmcp_echo_secret"
        val transport = FakeTransport(mutableListOf(
            FakeTransport.Reply(200, initializeResult(serverName = "echo:$secret")),
            FakeTransport.Reply(200, toolsResult("")),
        ))
        val result = OfficialMcpDiagnostic.diagnose(
            "https://marguerite.example.invalid/api/mcp/v1", secret, transport,
        )
        assertEquals(McpDiagnosticStage.OK, result.stage)
        assertFalse(result.serverName.contains(secret))
    }

    @Test fun responseIdMustMatchExactlyAndExplicitNullErrorDoesNotEraseResult() {
        val fractionalId = OfficialMcpDiagnostic.diagnose(
            "https://marguerite.example.invalid/api/mcp/v1", "secret",
            FakeTransport(mutableListOf(FakeTransport.Reply(200, initializeResult().replace("\"id\":1", "\"id\":1.5")))),
        )
        assertEquals(McpDiagnosticStage.PROTOCOL, fractionalId.stage)

        val nullError = OfficialMcpDiagnostic.diagnose(
            "https://marguerite.example.invalid/api/mcp/v1", "secret",
            FakeTransport(mutableListOf(
                FakeTransport.Reply(200, initializeResult().replace("\"result\"", "\"error\":null,\"result\"")),
                FakeTransport.Reply(200, toolsResult("").replace("\"result\"", "\"error\":null,\"result\"")),
            )),
        )
        assertEquals(McpDiagnosticStage.OK, nullError.stage)
    }

    @Test fun defaultHttpTransportCompletesAgainstLoopbackServer() {
        val secret = "mgmcp_loopback_transport_secret"
        val received = mutableListOf<String>()
        val server = ServerSocket(0, 2, java.net.InetAddress.getByName("127.0.0.1"))
        server.soTimeout = 5_000
        val worker = Thread {
            repeat(2) {
                try {
                    server.accept().use { socket ->
                        socket.soTimeout = 5_000
                        val input = BufferedInputStream(socket.getInputStream())
                        val headers = readHttpHeaders(input)
                        val length = headers.lineSequence()
                            .firstOrNull { it.lowercase().startsWith("content-length:") }
                            ?.substringAfter(':')?.trim()?.toIntOrNull() ?: 0
                        val requestBody = readExact(input, length).toString(Charsets.UTF_8)
                        val method = Json.parse(requestBody).str("method")
                        val authorization = headers.lineSequence()
                            .firstOrNull { it.lowercase().startsWith("authorization:") }
                            ?.substringAfter(':')?.trim().orEmpty()
                        received += "POST|$authorization|$method"
                        val response = when (method) {
                            "initialize" -> initializeResult()
                            "tools/list" -> toolsResult(tool("market.daily_bars", "market.read"))
                            else -> """{"jsonrpc":"2.0","id":0,"error":{"code":-32601}}"""
                        }
                        val bytes = response.toByteArray(Charsets.UTF_8)
                        socket.getOutputStream().write(
                            ("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n" +
                                "Content-Length: ${bytes.size}\r\nConnection: close\r\n\r\n").toByteArray(Charsets.US_ASCII),
                        )
                        socket.getOutputStream().write(bytes)
                        socket.getOutputStream().flush()
                    }
                } catch (_: Exception) {
                    // 由主测试的请求数/结果断言判定失败；daemon 线程不拖住 JVM。
                }
            }
        }.apply { isDaemon = true; start() }
        try {
            val endpoint = "http://127.0.0.1:${server.localPort}/api/mcp/v1"
            val result = OfficialMcpDiagnostic.diagnose(endpoint, secret, timeoutMs = 3_000)
            worker.join(5_000)
            assertEquals(McpDiagnosticStage.OK, result.stage)
            assertEquals(listOf("market.daily_bars"), result.toolNames)
            assertEquals(
                listOf("POST|Bearer $secret|initialize", "POST|Bearer $secret|tools/list"),
                received,
            )
        } finally {
            server.close()
        }
    }

    private fun readHttpHeaders(input: BufferedInputStream): String {
        val raw = ByteArrayOutputStream()
        while (raw.size() < 16 * 1024) {
            val next = input.read()
            if (next < 0) break
            raw.write(next)
            val text = raw.toString("US-ASCII")
            if (text.endsWith("\r\n\r\n")) return text
        }
        throw java.io.IOException("incomplete HTTP headers")
    }

    private fun readExact(input: BufferedInputStream, length: Int): ByteArray {
        val bytes = ByteArray(length)
        var offset = 0
        while (offset < length) {
            val count = input.read(bytes, offset, length - offset)
            if (count < 0) break
            offset += count
        }
        return bytes.copyOf(offset)
    }

    @Test fun unknownToolGroupDoesNotClaimReadOnly() {
        val transport = FakeTransport(mutableListOf(
            FakeTransport.Reply(200, initializeResult()),
            FakeTransport.Reply(200, toolsResult(tool("custom.mutate", "custom.write", readOnly = false))),
        ))
        val result = OfficialMcpDiagnostic.diagnose("https://marguerite.example.invalid/api/mcp/v1", "secret", transport)
        val card = result.cards.single()
        assertEquals(McpToolGroup.OTHER, card.group)
        assertFalse(card.readOnly)
        assertFalse(card.group.label.contains("只读"))
    }

    @Test fun resultCardHasExplicitEmptyAndResearchBoundaries() {
        val empty = McpDiagnosticResult(
            stage = McpDiagnosticStage.OK,
            connected = true,
            message = "握手与工具列表成功；0 个工具。",
            toolNames = emptyList(),
            cards = emptyList(),
            errorStage = null,
            completedThrough = "tools/list",
        )
        val card = empty.toCardModel()
        assertEquals("已完成 MCP 握手与工具列表读取", card.statusText)
        assertTrue(card.showEmptyTools)
        assertTrue(card.disclaimer.contains("不构成投资建议"))
        assertNotNull(card.sessionNotice)
    }
}
