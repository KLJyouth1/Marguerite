package app.marguerite.phone.ui

import app.marguerite.phone.McpDiagnosticResult
import app.marguerite.phone.McpDiagnosticStage
import app.marguerite.phone.McpToolCard
import app.marguerite.phone.McpToolGroup
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class OfficialMcpDiagnosticStateTest {
    private val success = McpDiagnosticResult(
        stage = McpDiagnosticStage.OK,
        connected = true,
        message = "initialize 与 tools/list 均已通过",
        toolNames = listOf("market.daily_bars"),
        cards = listOf(
            McpToolCard(
                toolName = "market.daily_bars",
                description = "日线",
                requiredScope = "market.read",
                readOnly = true,
                group = McpToolGroup.MARKET,
            ),
        ),
        completedThrough = "tools/list",
        serverName = "official-test",
    )

    private val unauthorized = McpDiagnosticResult(
        stage = McpDiagnosticStage.HTTP_401,
        connected = false,
        message = "initialize 未通过：HTTP 401",
        errorStage = "initialize",
    )

    @Test fun blankKeyCannotStartAndRemainsEditable() {
        val initial = OfficialMcpDiagnosticUiState()

        assertFalse(initial.canDiagnose)
        assertTrue(initial.keyEnabled)
        assertEquals(initial, OfficialMcpDiagnosticLogic.start(initial))
        val whitespaceKey = initial.copy(key = "   ")
        assertEquals(whitespaceKey, OfficialMcpDiagnosticLogic.start(whitespaceKey))
    }

    @Test fun startLocksKeyAndClearsStaleResult() {
        val withOldResult = OfficialMcpDiagnosticUiState(key = "mgmcp_old", result = success)

        val started = OfficialMcpDiagnosticLogic.start(withOldResult)

        assertTrue(started.diagnosing)
        assertFalse(started.canDiagnose)
        assertFalse(started.keyEnabled)
        assertNull(started.result)
        assertNull(started.card)
        assertEquals(
            started,
            OfficialMcpDiagnosticLogic.keyChanged(started, "mgmcp_attempted_change"),
        )
    }

    @Test fun finishSuccessExposesRealToolGroupsAndCompletedStages() {
        val started = OfficialMcpDiagnosticLogic.start(
            OfficialMcpDiagnosticUiState(key = "mgmcp_secret"),
        )

        val finished = OfficialMcpDiagnosticLogic.finish(started, success)

        assertFalse(finished.diagnosing)
        assertTrue(finished.canDiagnose)
        assertEquals(success, finished.result)
        assertEquals("tools/list", finished.result?.completedThrough)
        assertEquals("已完成 MCP 握手与工具列表读取", finished.card?.statusText)
        assertEquals(listOf(McpToolGroup.MARKET), finished.card?.sections?.map { it.group })
        assertEquals("market.daily_bars", finished.card?.sections?.single()?.tools?.single()?.toolName)
    }

    @Test fun failureKeepsErrorStageAndAllowsRetry() {
        val started = OfficialMcpDiagnosticLogic.start(
            OfficialMcpDiagnosticUiState(key = "mgmcp_secret"),
        )

        val finished = OfficialMcpDiagnosticLogic.finish(started, unauthorized)

        assertFalse(finished.result?.ok ?: true)
        assertFalse(finished.card?.connected ?: true)
        assertEquals("initialize", finished.card?.errorStage)
        assertEquals("initialize", finished.result?.errorStage)
        assertNull(finished.result?.completedThrough)
        assertTrue(finished.canDiagnose)
    }

    @Test fun stageTraceDistinguishesNotRequestedFromPassedAndFailed() {
        assertEquals(
            "initialize：通过 · tools/list：通过",
            officialStageTrace(success),
        )
        assertEquals(
            "initialize：未通过 · tools/list：未请求",
            officialStageTrace(unauthorized),
        )
        val toolsFailure = unauthorized.copy(errorStage = "tools/list", completedThrough = "initialize")
        assertEquals(
            "initialize：通过 · tools/list：未通过",
            officialStageTrace(toolsFailure),
        )
    }

    @Test fun changingKeyAfterResultImmediatelyInvalidatesOldConnection() {
        val finished = OfficialMcpDiagnosticUiState(
            key = "mgmcp_old",
            result = success,
        )

        val changed = OfficialMcpDiagnosticLogic.keyChanged(finished, "mgmcp_new")

        assertEquals("mgmcp_new", changed.key)
        assertNull(changed.result)
        assertNull(changed.card)
        assertFalse(changed.diagnosing)
        assertTrue(changed.canDiagnose)
    }

    @Test fun lateCompletionFromCancelledOrStaleRequestCannotEnterIdleState() {
        val idle = OfficialMcpDiagnosticUiState(key = "mgmcp_secret")

        assertEquals(idle, OfficialMcpDiagnosticLogic.finish(idle, success))
    }

    @Test fun stateToStringNeverIncludesTheKey() {
        val secret = "mgmcp_do_not_log_this_value"
        val state = OfficialMcpDiagnosticUiState(key = secret, result = success)

        assertFalse(state.toString().contains(secret))
        assertFalse(state.toString().contains("mgmcp_"))
        assertTrue(state.toString().contains("[REDACTED]"))
    }

    @Test fun websiteLinksRequireAbsoluteHttpOrLoopbackHttps() {
        assertEquals("https://example.test/mcp-apply.html", openableOfficialLink(" https://example.test/mcp-apply.html "))
        assertEquals("http://127.0.0.1:8000/account/", openableOfficialLink("http://127.0.0.1:8000/account/"))
        assertNull(openableOfficialLink("/mcp-apply.html"))
        assertNull(openableOfficialLink(null))
        assertNull(openableOfficialLink("javascript:alert(1)"))
        assertNull(openableOfficialLink("http://example.test/account/"))
        assertNull(openableOfficialLink("https://user:secret@example.test/account/"))
    }
}
