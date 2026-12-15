package app.marguerite.phone

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * 心跳闸门（契约档位）的纯逻辑用例：不起 Robolectric，不发任何真实请求。
 *
 * 钉的四件事：
 *  1. 暂停判定 = 契约档位：NEVER / MANUAL 暂停发请求，BACKOFF 才允许下一拍再试；
 *  2. 网关自称 `retryable` 抬不动档位；
 *  3. 暂停期**一个请求都不发**，直到解除条件生效；
 *  4. 解除条件只认真实动作留下的状态差（改地址 / 换凭据 / 真实回执 / 契约投影变化）。
 */
class HeartbeatGateTest {

    private fun epoch(
        origin: String = "http://127.0.0.1:18790",
        credentialPresent: Boolean = true,
        pairingInvalid: Boolean = false,
        lastSync: Long = 0L,
        error: ContractError? = null,
    ) = HeartbeatGate.LinkEpoch(origin, credentialPresent, pairingInvalid, lastSync, error)

    private fun neverError(): ContractError =
        ErrorContract.classifyHttp(404, null, true, path = "/api/phone/progress")

    private fun manualError(): ContractError =
        ErrorContract.classifyHttp(500, null, true, path = "/api/phone/progress")

    private fun backoffError(): ContractError =
        ErrorContract.classifyHttp(503, null, true, path = "/api/phone/progress")

    @Test fun everyContractEntrySuspendsUnlessItIsBackoff() {
        assertEquals("NEVER 档必须暂停", ErrorRetry.NEVER, neverError().retry)
        assertEquals("MANUAL 档必须暂停", ErrorRetry.MANUAL, manualError().retry)
        assertEquals("BACKOFF 档才允许下一拍再试", ErrorRetry.BACKOFF, backoffError().retry)

        ErrorContract.ENTRIES.forEach { entry ->
            val error = ContractError(entry.code, entry.reason, entry.retry, entry.guidance, entry.surface)
            assertEquals(
                "条目 ${entry.code}/${entry.reason} 的暂停判定必须等于「不是 BACKOFF」",
                entry.retry != ErrorRetry.BACKOFF,
                HeartbeatGate.mustSuspend(error),
            )
        }
        assertFalse("成功（没有契约错误）不得暂停", HeartbeatGate.mustSuspend(null))
    }

    @Test fun gatewayRetryableHintCannotLiftTheTier() {
        val hinted = ErrorContract.classifyRpcError("chat.send", RpcError("SCOPE_MISSING", "raw", retryable = true))
        assertEquals(ErrorRetry.MANUAL, hinted.retry)
        assertTrue("网关自称可重试也抬不动档位", HeartbeatGate.mustSuspend(hinted))

        val unknown = ErrorContract.classifyRpcError("chat.send", RpcError("WEIRD_NEW_CODE", "raw", retryable = true))
        assertEquals(ErrorRetry.NEVER, unknown.retry)
        assertTrue(HeartbeatGate.mustSuspend(unknown))
    }

    @Test fun suspendedHeartbeatSendsNoRequestAtAll() {
        val latch = HeartbeatGate.Latch()
        var sends = 0
        fun tick(now: HeartbeatGate.LinkEpoch, error: ContractError?): Boolean {
            if (!latch.shouldSend(now)) return false
            sends += 1
            if (error == null) latch.onSuccess() else latch.onFailure(error, now)
            return true
        }

        val at = epoch()
        assertTrue("第一拍必须真的发请求", tick(at, neverError()))
        assertEquals(1, sends)
        assertTrue("NEVER 档失败后必须进入暂停", latch.suspended)
        repeat(5) { assertFalse("NEVER 档暂停期不得发请求", tick(at, neverError())) }
        assertEquals("暂停期一个请求都不能多发", 1, sends)

        // 手动刷新 / 错误动作入口显式解除后，下一拍才重新发请求。
        latch.resume()
        assertFalse(latch.suspended)
        assertTrue(tick(at, neverError()))
        assertEquals(2, sends)
    }

    @Test fun manualTierAlsoStopsAndBackoffKeepsRetrying() {
        val manual = HeartbeatGate.Latch()
        assertTrue(manual.shouldSend(epoch()))
        assertTrue("MANUAL 档失败后必须暂停", manual.onFailure(manualError(), epoch()))
        assertTrue(manual.suspended)
        assertFalse("MANUAL 档暂停期不得发请求", manual.shouldSend(epoch()))

        val backoff = HeartbeatGate.Latch()
        assertTrue(backoff.shouldSend(epoch()))
        assertFalse("BACKOFF 档不得暂停", backoff.onFailure(backoffError(), epoch()))
        assertFalse(backoff.suspended)
        assertTrue("BACKOFF 档下一拍必须还能发", backoff.shouldSend(epoch()))
    }

    @Test fun resumeTriggersCoverTheFourRealActions() {
        val at = epoch(error = neverError())
        assertNull("没有任何状态变化时不得解除", HeartbeatGate.resumeTrigger(at, at))
        assertEquals(
            HeartbeatGate.Resume.ORIGIN_CHANGED,
            HeartbeatGate.resumeTrigger(at, at.copy(origin = "http://192.168.1.10:18790")),
        )
        assertEquals(
            "撤销配对：凭据不在场了",
            HeartbeatGate.Resume.CREDENTIAL_CHANGED,
            HeartbeatGate.resumeTrigger(at, at.copy(credentialPresent = false)),
        )
        assertEquals(
            "重新配对：失效标记被真实回执清掉",
            HeartbeatGate.Resume.CREDENTIAL_CHANGED,
            HeartbeatGate.resumeTrigger(at, at.copy(pairingInvalid = true)),
        )
        assertEquals(
            "手动刷新真的成功：回执时刻变了",
            HeartbeatGate.Resume.RECEIPT_CHANGED,
            HeartbeatGate.resumeTrigger(at, at.copy(lastSync = 1_700_000_000_000L)),
        )
        assertEquals(
            "外部刷新改写了契约投影（成功清空）",
            HeartbeatGate.Resume.ERROR_CHANGED,
            HeartbeatGate.resumeTrigger(at, at.copy(error = null)),
        )
        assertEquals(
            "外部刷新换成了别的失败",
            HeartbeatGate.Resume.ERROR_CHANGED,
            HeartbeatGate.resumeTrigger(at, at.copy(error = manualError())),
        )
    }

    @Test fun pauseLiftsOnlyAfterARealStateChange() {
        val latch = HeartbeatGate.Latch()
        val at = epoch(error = neverError())
        assertTrue(latch.onFailure(neverError(), at))
        assertFalse("暂停期不得发请求", latch.shouldSend(at))

        val changed = at.copy(origin = "http://192.168.1.10:18790")
        assertTrue("改了网关地址后必须恢复", latch.shouldSend(changed))
        assertFalse("恢复后闸门必须真的解除", latch.suspended)
    }

    @Test fun successLiftsTheGate() {
        val latch = HeartbeatGate.Latch()
        assertTrue(latch.onFailure(neverError(), epoch()))
        assertTrue(latch.suspended)
        latch.onSuccess()
        assertFalse(latch.suspended)
        assertTrue(latch.shouldSend(epoch()))
    }

    @Test fun epochCarriesNoCopyAndNoCredential() {
        val link = epoch(error = neverError())
        val text = link.toString()
        assertFalse("暂停期快照不得含 UI 文案", Regex("[\\u4e00-\\u9fff]").containsMatchIn(text))
        assertFalse("暂停期快照不得含令牌", text.contains("token", ignoreCase = true))
        assertEquals("快照只留结构化投影", neverError(), link.error)
    }
}
