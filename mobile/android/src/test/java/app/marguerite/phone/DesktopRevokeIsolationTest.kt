package app.marguerite.phone

import android.content.Context
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import java.io.BufferedInputStream
import java.net.InetAddress
import java.net.ServerSocket

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class DesktopRevokeIsolationTest {
    private class JceKeyBridge : KeyBridge {
        private val keys = linkedMapOf<String, javax.crypto.SecretKey>()
        override fun getOrCreate(alias: String): javax.crypto.SecretKey = keys.getOrPut(alias) {
            javax.crypto.KeyGenerator.getInstance("AES").apply { init(256) }.generateKey()
        }
        override fun delete(alias: String) { keys.remove(alias) }
    }

    @Test fun desktopRevokeClearsOnlyDesktopTokenAndLeavesMobileSessionIntact() = runBlocking {
        val context = RuntimeEnvironment.getApplication()
        val preferences = context.getSharedPreferences("desktop-isolation-${System.nanoTime()}", Context.MODE_PRIVATE)
        val vault = PrivateStore(context, JceKeyBridge())
        val mobile = AccountSession(
            site = OfficialAccount.SITE,
            userId = "mobile-user",
            accessToken = "mobile-access-secret",
            refreshToken = "mobile-refresh-secret",
            accessExpiresAtMs = System.currentTimeMillis() + 60_000,
            refreshExpiresAtMs = System.currentTimeMillis() + 86_400_000,
            identity = AccountIdentity("mobile-user", "mobile@example.test"),
        )
        assertTrue(MobileSessionVault(vault).save(mobile))
        assertTrue(vault.write("desktopToken", "desktop-pairing-secret"))
        preferences.edit().putString("desktopOrigin", "http://127.0.0.1:18790").commit()

        val received = mutableListOf<String>()
        val server = ServerSocket(0, 1, InetAddress.getByName("127.0.0.1"))
        server.soTimeout = 5_000
        val worker = Thread {
            try {
                server.accept().use { socket ->
                    socket.soTimeout = 5_000
                    val input = BufferedInputStream(socket.getInputStream())
                    val headers = StringBuilder()
                    while (!headers.toString().endsWith("\r\n\r\n")) {
                        val next = input.read()
                        if (next < 0) break
                        headers.append(next.toChar())
                    }
                    val headerText = headers.toString()
                    received += headerText.lineSequence().firstOrNull().orEmpty()
                    val body = """{"revoked":true}""".toByteArray(Charsets.UTF_8)
                    socket.getOutputStream().write(
                        ("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n" +
                            "Content-Length: ${body.size}\r\nConnection: close\r\n\r\n")
                            .toByteArray(Charsets.US_ASCII),
                    )
                    socket.getOutputStream().write(body)
                    socket.getOutputStream().flush()
                }
            } catch (_: Exception) {
                // Main assertions and received request line identify fixture failure.
            }
        }.apply { isDaemon = true; start() }

        try {
            preferences.edit().putString("desktopOrigin", "http://127.0.0.1:${server.localPort}").commit()
            // AppModel reads origin during construction after the ephemeral port is known.
            val linked = AppModel(preferences, vault)
            assertTrue(linked.desktop.paired)
            assertEquals("http://127.0.0.1:${server.localPort}", linked.desktop.origin)

            val revoked = linked.desktop.revoke()

            assertTrue(revoked)
            assertFalse(linked.desktop.paired)
            assertEquals("", vault.read("desktopToken"))
            assertEquals(CloudPhase.OFFLINE_CACHED, linked.cloud.currentStatus().phase)
            assertEquals("mobile-user", linked.cloud.currentIdentity()?.userId)
            assertEquals("mobile-refresh-secret", linked.cloud.currentSessionForTest()?.refreshToken)
            assertTrue(received.single().startsWith("POST /api/phone/revoke "))
            assertTrue(linked.sessions.isEmpty())
        } finally {
            server.close()
        }
    }
}
