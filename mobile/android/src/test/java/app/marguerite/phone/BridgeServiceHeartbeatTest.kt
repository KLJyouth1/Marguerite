package app.marguerite.phone

import android.content.Context
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import java.io.BufferedInputStream
import java.io.File
import java.net.InetAddress
import java.net.ServerSocket
import java.util.Collections
import java.util.concurrent.atomic.AtomicReference
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey

/**
 * 心跳服从契约档位的**行为**取证：真的起 `BridgeService.beat()`，对回环假网关发真实 HTTP，
 * 用「网关收到了几个请求」判定暂停是否真的成立（不看文案、不看标志位自证）。
 *
 * 纪律：
 *  - NEVER / MANUAL 档失败后，心跳**一个请求都不再发**；
 *  - BACKOFF 档继续按退避重试（既有行为不回退）；
 *  - 解除条件生效后（改网关地址 / 显式手动刷新入口）心跳恢复发请求；
 *  - 凭据失效不得销毁本机令牌。
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class BridgeServiceHeartbeatTest {

    private class Bridge : KeyBridge {
        private val keys = linkedMapOf<String, SecretKey>()
        override fun getOrCreate(alias: String): SecretKey = keys.getOrPut(alias) {
            KeyGenerator.getInstance("AES").apply { init(256) }.generateKey()
        }
        override fun delete(alias: String) { keys.remove(alias) }
    }

    /** 回环假网关：逐连接读掉请求头后回预置状态码与 JSON，并如实计数。 */
    private class CountingGateway(private val status: Int, private val body: String) : AutoCloseable {
        private val server = ServerSocket(0, 8, InetAddress.getByName("127.0.0.1"))
        val port: Int get() = server.localPort
        val requests: MutableList<String> = Collections.synchronizedList(ArrayList())
        val failure = AtomicReference<String>()

        private val worker = Thread {
            try {
                while (!server.isClosed) {
                    server.accept().use { socket ->
                        socket.soTimeout = 5_000
                        val input = BufferedInputStream(socket.getInputStream())
                        val head = StringBuilder()
                        while (!head.toString().endsWith("\r\n\r\n")) {
                            val next = input.read()
                            if (next < 0) break
                            head.append(next.toChar())
                        }
                        requests += head.toString().lineSequence().firstOrNull().orEmpty()
                        val bytes = body.toByteArray(Charsets.UTF_8)
                        val out = socket.getOutputStream()
                        out.write(
                            ("HTTP/1.1 $status ${reasonOf(status)}\r\nContent-Type: application/json\r\n" +
                                "Content-Length: ${bytes.size}\r\nConnection: close\r\n\r\n").toByteArray(Charsets.US_ASCII),
                        )
                        out.write(bytes)
                        out.flush()
                    }
                }
            } catch (e: Exception) {
                failure.set("${e.javaClass.simpleName}: ${e.message}")
            }
        }.apply { isDaemon = true; start() }

        override fun close() { runCatching { server.close() } }

        private fun reasonOf(status: Int): String = when (status) {
            200 -> "OK"
            401 -> "Unauthorized"
            404 -> "Not Found"
            500 -> "Internal Server Error"
            503 -> "Service Unavailable"
            else -> "Status"
        }
    }

    private fun pairedModel(origin: String): AppModel {
        val context = RuntimeEnvironment.getApplication()
        val prefs = context.getSharedPreferences("heartbeat-gate-${System.nanoTime()}", Context.MODE_PRIVATE)
        val vault = PrivateStore(context, Bridge())
        assertTrue(vault.write("desktopToken", "device-token-fixture"))
        prefs.edit().putString("desktopOrigin", origin).commit()
        return AppModel(prefs, vault)
    }

    private fun service(): BridgeService = Robolectric.buildService(BridgeService::class.java).create().get()

    /** BridgeCtl 是进程级单例：每条用例自己摆好心跳态，用完清零。 */
    private fun resetBridge() {
        BridgeCtl.running = false
        BridgeCtl.lastBeat = 0L
        BridgeCtl.lastAttempt = 0L
        BridgeCtl.lastBeatOk = false
        BridgeCtl.lastError = ""
        BridgeCtl.consecutiveFails = 0
        BridgeCtl.lastProgressText = ""
        BridgeCtl.self = null
        BridgeCtl.heartbeat.resume()
        BridgeCtl.pausedByContract = false
    }

    @Before fun before() { resetBridge() }

    @After fun after() { resetBridge() }

    @Test fun neverTierStopsSendingHeartbeats() = runBlocking {
        val gateway = CountingGateway(404, """{"code":"not_found"}""")
        try {
            val model = pairedModel("http://127.0.0.1:${gateway.port}")
            val svc = service()
            svc.beat(model)
            assertEquals("NEVER 档失败后第一拍只发一个请求", 1, gateway.requests.size)
            assertEquals(ErrorRetry.NEVER, model.desktop.lastContractError?.retry)
            assertTrue("必须进入契约档位暂停", BridgeCtl.pausedByContract)
            assertFalse("暂停期不得声称心跳成功", BridgeCtl.lastBeatOk)

            repeat(4) { svc.beat(model) }
            assertEquals("NEVER 档暂停期一个请求都不能多发（夹具=${gateway.failure.get()}）", 1, gateway.requests.size)
        } finally {
            gateway.close()
        }
    }

    @Test fun manualTierStopsSendingHeartbeats() = runBlocking {
        val gateway = CountingGateway(500, """{"code":"internal"}""")
        try {
            val model = pairedModel("http://127.0.0.1:${gateway.port}")
            val svc = service()
            svc.beat(model)
            assertEquals(ErrorRetry.MANUAL, model.desktop.lastContractError?.retry)
            assertTrue(BridgeCtl.pausedByContract)

            repeat(4) { svc.beat(model) }
            assertEquals("MANUAL 档暂停期一个请求都不能多发（夹具=${gateway.failure.get()}）", 1, gateway.requests.size)
        } finally {
            gateway.close()
        }
    }

    @Test fun backoffTierKeepsRetrying() = runBlocking {
        val gateway = CountingGateway(503, """{"code":"unavailable"}""")
        try {
            val model = pairedModel("http://127.0.0.1:${gateway.port}")
            val svc = service()
            repeat(3) { svc.beat(model) }
            assertEquals("BACKOFF 档必须继续退避重试（夹具=${gateway.failure.get()}）", 3, gateway.requests.size)
            assertFalse("BACKOFF 档不得进入暂停", BridgeCtl.pausedByContract)
            assertEquals(ErrorRetry.BACKOFF, model.desktop.lastContractError?.retry)
        } finally {
            gateway.close()
        }
    }

    @Test fun originChangeResumesHeartbeat() = runBlocking {
        val dead = CountingGateway(404, """{"code":"not_found"}""")
        val alive = CountingGateway(200, """{"progress":{"state":"运行中","percent":40}}""")
        try {
            val model = pairedModel("http://127.0.0.1:${dead.port}")
            val svc = service()
            svc.beat(model)
            assertTrue(BridgeCtl.pausedByContract)
            assertEquals(1, dead.requests.size)

            model.desktop.setOrigin("http://127.0.0.1:${alive.port}")
            svc.beat(model)
            assertEquals("改网关地址后必须恢复发请求（夹具=${alive.failure.get()}）", 1, alive.requests.size)
            assertEquals("旧地址不得再多打一拍", 1, dead.requests.size)
            assertFalse("恢复成功后暂停必须解除", BridgeCtl.pausedByContract)
            assertTrue(BridgeCtl.lastBeatOk)
        } finally {
            dead.close()
            alive.close()
        }
    }

    @Test fun explicitManualRefreshEntryResumesHeartbeat() = runBlocking {
        val gateway = CountingGateway(404, """{"code":"not_found"}""")
        try {
            val model = pairedModel("http://127.0.0.1:${gateway.port}")
            val svc = service()
            svc.beat(model)
            assertEquals(1, gateway.requests.size)
            assertTrue(BridgeCtl.pausedByContract)

            // 错误动作入口 / 用户手动刷新：解除闸门后下一拍重新发请求。
            BridgeCtl.resumeHeartbeat()
            assertFalse(BridgeCtl.pausedByContract)
            svc.beat(model)
            assertEquals("解除后必须真的再发一次（夹具=${gateway.failure.get()}）", 2, gateway.requests.size)
            assertTrue("再次失败仍落在 NEVER 档 → 重新暂停", BridgeCtl.pausedByContract)
        } finally {
            gateway.close()
        }
    }

    @Test fun credentialFailureKeepsTokenAndStopsBeating() = runBlocking {
        val gateway = CountingGateway(401, """{"code":"unknown_token"}""")
        try {
            val model = pairedModel("http://127.0.0.1:${gateway.port}")
            val svc = service()
            svc.beat(model)
            assertTrue("令牌必须原样保留，不得被自动销毁", model.desktop.credentialPresent)
            assertTrue("凭据失效标记必须落下", model.desktop.pairingInvalid)

            repeat(3) { svc.beat(model) }
            assertEquals("凭据失效后不得继续打请求（夹具=${gateway.failure.get()}）", 1, gateway.requests.size)
        } finally {
            gateway.close()
        }
    }

    @Test fun beatDelegatesToTheContractGateAndKeepsExistingPauseGate() {
        val root = listOf(
            File("src/main/java/app/marguerite/phone"),
            File("mobile/android/src/main/java/app/marguerite/phone"),
        ).firstOrNull { it.isDirectory }
        assertTrue("找不到源码根（工作目录 ${File(".").absolutePath}）", root != null)
        val service = File(root!!, "BridgeService.kt").readText(Charsets.UTF_8)
        assertTrue("心跳必须先过契约档位闸门", service.contains("BridgeCtl.heartbeat.shouldSend("))
        assertTrue("失败后必须按契约档位判定", service.contains("BridgeCtl.heartbeat.onFailure("))
        assertTrue("成功必须解除暂停", service.contains("BridgeCtl.heartbeat.onSuccess()"))
        assertTrue("暂停期必须如实标记", service.contains("BridgeCtl.pausedByContract = true"))
        // 既有「未配对 / 配对已失效」暂停闸门一个字节都没动。
        assertTrue("既有暂停闸门必须不变", service.contains("if (!model.desktop.paired)"))
        assertTrue(
            "暂停文案必须按凭据真值取两种状态",
            service.contains("pausedCopy(model.desktop.credentialPresent, model.desktop.pairingInvalid)"),
        )
    }
}
