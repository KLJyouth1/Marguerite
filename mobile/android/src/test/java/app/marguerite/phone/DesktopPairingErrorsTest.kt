package app.marguerite.phone

import app.marguerite.phone.ui.normalizePairingCode
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class DesktopPairingErrorsTest {
    @Test fun pairingCodePasteAcceptsOnlySixDigits() {
        assertEquals("123456", normalizePairingCode(" pairing code: 123456 "))
        assertEquals("123456", normalizePairingCode("12-34-56-789"))
        assertEquals("", normalizePairingCode("no digits"))
        assertEquals("123", normalizePairingCode("123"))
    }

    @Test fun desktopFailuresDistinguishTimeout401403404AndServerWithoutConfusingCloudLogin() {
        val timeout = DesktopLink.failureMessage(0, Http.TransportError.TIMEOUT, "读取进度", "http://127.0.0.1:18790")
        val unauthorized = DesktopLink.failureMessage(401, null, "读取进度", "origin")
        val forbidden = DesktopLink.failureMessage(403, null, "读取进度", "origin")
        val missing = DesktopLink.failureMessage(404, null, "读取进度", "origin")
        val unavailable = DesktopLink.failureMessage(503, null, "连接", "origin")

        assertTrue(timeout.contains("超时"))
        assertTrue(unauthorized.contains("桌面配对凭据"))
        assertTrue(unauthorized.contains("官网登录状态不受影响"))
        assertTrue(forbidden.contains("403"))
        assertTrue(missing.contains("版本不匹配"))
        assertTrue(unavailable.contains("503"))
        assertFalse(missing.contains("官网登录已过期"))
    }
}
