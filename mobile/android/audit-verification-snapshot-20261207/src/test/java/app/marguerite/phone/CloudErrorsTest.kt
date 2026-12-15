package app.marguerite.phone

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class CloudErrorsTest {
    @Test fun httpAndTransportFailuresHaveDistinctReadableCategories() {
        assertEquals(CloudFailure.NETWORK, CloudErrors.fromHttp(0, "", Http.TransportError.NETWORK))
        assertEquals(CloudFailure.TIMEOUT, CloudErrors.fromHttp(0, "", Http.TransportError.TIMEOUT))
        assertEquals(CloudFailure.TLS, CloudErrors.fromHttp(0, "", Http.TransportError.TLS))
        assertEquals(CloudFailure.SERVER, CloudErrors.fromHttp(500, "", null))
        assertEquals(CloudFailure.SERVER, CloudErrors.fromHttp(503, "", null))
        assertEquals(CloudFailure.REAUTH_REQUIRED, CloudErrors.fromHttp(401, "", null))
        assertEquals(CloudFailure.FORBIDDEN, CloudErrors.fromHttp(403, "INSUFFICIENT_SCOPE", null))
        assertEquals(CloudFailure.EMAIL_NOT_VERIFIED, CloudErrors.fromHttp(403, "EMAIL_NOT_VERIFIED", null))
        assertEquals(CloudFailure.NOT_FOUND, CloudErrors.fromHttp(404, "", null))
        assertEquals(CloudFailure.RATE_LIMITED, CloudErrors.fromHttp(429, "", null))

        assertTrue(CloudErrors.message(CloudFailure.NETWORK).contains("离线"))
        assertTrue(CloudErrors.message(CloudFailure.TIMEOUT).contains("超时"))
        assertTrue(CloudErrors.message(CloudFailure.SERVER, 503).contains("503"))
        assertTrue(CloudErrors.message(CloudFailure.REAUTH_REQUIRED).contains("重新连接"))
        assertTrue(CloudErrors.message(CloudFailure.FORBIDDEN, 403).contains("403"))
        assertTrue(CloudErrors.message(CloudFailure.NOT_FOUND, 404).contains("版本"))
        assertTrue(CloudStatus().localDataUsable)
        assertTrue(CloudStatus(phase = CloudPhase.OFFLINE_CACHED).cloudReadOnly)
        assertTrue(CloudStatus(phase = CloudPhase.REVOKED).needsReconnect)
    }
}
