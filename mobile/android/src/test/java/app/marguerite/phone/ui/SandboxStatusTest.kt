package app.marguerite.phone.ui

import app.marguerite.phone.Json
import app.marguerite.phone.failedSandboxStatus
import app.marguerite.phone.parseSandboxStatus
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * `sandbox.status` 的诚实性单测：没有真实回包时不得出现「在跑 / 运行中」，
 * 有回包时只按 isolationState 的真实语义映射，不合成 VM 生命周期。
 */
class SandboxStatusTest {
    private fun probe(json: String) = parseSandboxStatus(Json.parse(json), 1_000L)

    @Test fun noProbe_isUnknownAndNeverRunning() {
        val copy = sandboxCopy(null, paired = true, busy = false)
        assertEquals(SandboxTone.UNKNOWN, copy.tone)
        assertEquals("未知（未接通）", copy.badge)
        assertFalse(copy.badge.contains("在跑"))
        assertFalse(copy.body.contains("虚拟机在跑"))
        assertFalse(copy.body.contains("运行中"))
    }

    @Test fun unreachableProbe_isUnknownWithAction() {
        val copy = sandboxCopy(failedSandboxStatus("连不上桌面网关。", 1L), paired = true, busy = false)
        assertEquals(SandboxTone.UNKNOWN, copy.tone)
        assertEquals("未知（未接通）", copy.badge)
        assertTrue(copy.body.contains("adb reverse"))
    }

    @Test fun unpaired_isUnknown() {
        val copy = sandboxCopy(null, paired = false, busy = false)
        assertEquals(SandboxTone.UNKNOWN, copy.tone)
        assertEquals("未配对", copy.badge)
    }

    @Test fun readyMapsToEnvironmentReadyWithoutVmClaim() {
        val copy = sandboxCopy(
            probe("""{"policy":"ready","isolation":"not_bundled","isolationState":"ready","backend":"local-process","platform":"windows"}"""),
            paired = true,
            busy = false,
        )
        assertEquals(SandboxTone.READY, copy.tone)
        assertEquals("运行环境就绪", copy.badge)
        assertTrue(copy.body.contains("isolationState=ready"))
        assertTrue(copy.body.contains("backend=local-process"))
        assertFalse(copy.badge.contains("在跑"))
    }

    @Test fun stateCodes_mapToTheirOwnSemantics() {
        assertEquals("运行环境未安装", sandboxCopy(probe("""{"isolationState":"not_setup"}"""), true, false).badge)
        assertEquals(SandboxTone.OFF, sandboxCopy(probe("""{"isolationState":"unavailable"}"""), true, false).tone)
        assertEquals("运行环境不可用", sandboxCopy(probe("""{"isolationState":"unavailable"}"""), true, false).badge)
        assertEquals(SandboxTone.BAD, sandboxCopy(probe("""{"isolationState":"failed"}"""), true, false).tone)
        assertEquals("运行环境异常", sandboxCopy(probe("""{"isolationState":"failed"}"""), true, false).badge)
        val unknown = sandboxCopy(probe("""{"isolationState":"brand_new_state"}"""), true, false)
        assertEquals(SandboxTone.UNKNOWN, unknown.tone)
        assertEquals("状态未知", unknown.badge)
    }

    @Test fun missingFields_areReportedAsUnreportedNotGuessed() {
        val copy = sandboxCopy(probe("{}"), true, false)
        assertTrue(copy.body.contains("isolationState=未上报"))
        assertTrue(copy.body.contains("backend=未上报"))
        assertEquals("状态未知", copy.badge)
    }

    @Test fun consoleUrl_pointsAtGatewayControlPath() {
        assertEquals("http://127.0.0.1:18790/control/", desktopConsoleUrl("http://127.0.0.1:18790/"))
        assertEquals("http://192.168.1.8:18790/control/", desktopConsoleUrl(" http://192.168.1.8:18790 "))
    }
}
