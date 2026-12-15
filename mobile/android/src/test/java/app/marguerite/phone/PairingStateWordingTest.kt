package app.marguerite.phone

import android.content.Context
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import java.io.File
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey

/**
 * 「从未配对」与「配对已失效」必须分开说（配对失效期不得被说成从未配对）。
 *
 * 每条用例钉一条判据：
 * - 本机没有设备令牌（`credentialPresent == false`）→ 「尚未配对」；
 * - 令牌仍在但已被网关判失效（`pairingInvalid == true`）→ 「配对已失效，需重新签发配对码」；
 * - 正常（凭据在场且未失效）→ 既有文案不变，且不产生任何暂停文案；
 * - 失效期任何一处都不得出现「已配对 / 在线」，也不得出现「尚未配对 / 还没有配对桌面」。
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class PairingStateWordingTest {

    private class Bridge : KeyBridge {
        private val keys = linkedMapOf<String, SecretKey>()
        override fun getOrCreate(alias: String): SecretKey = keys.getOrPut(alias) {
            KeyGenerator.getInstance("AES").apply { init(256) }.generateKey()
        }
        override fun delete(alias: String) { keys.remove(alias) }
    }

    private fun model(token: String): AppModel {
        val context = RuntimeEnvironment.getApplication()
        val prefs = context.getSharedPreferences("pairing-wording-${System.nanoTime()}", Context.MODE_PRIVATE)
        val vault = PrivateStore(context, Bridge())
        // 空值即删除：从未配对的夹具必须真的没有令牌（sealed prefs 在本 JVM 内跨夹具共享）。
        assertTrue(vault.write("desktopToken", token))
        prefs.edit().putString("desktopOrigin", "http://127.0.0.1:18790").commit()
        return AppModel(prefs, vault)
    }

    private fun neverPaired(): AppModel = model("").also {
        assertFalse("从未配对夹具不得有凭据", it.desktop.credentialPresent)
        assertFalse("从未配对夹具不得带失效标记", it.desktop.pairingInvalid)
    }

    private fun pairingInvalid(): AppModel = model("device-token-fixture").also {
        assertTrue("有凭据才谈得上失效", it.desktop.markPairingInvalid())
        assertTrue("失效夹具必须仍有令牌", it.desktop.credentialPresent)
        assertTrue("失效夹具必须带失效标记", it.desktop.pairingInvalid)
        assertFalse("失效期不得算已配对", it.desktop.paired)
    }

    private fun paired(): AppModel = model("device-token-fixture").also {
        assertTrue("正常夹具必须有凭据", it.desktop.credentialPresent)
        assertFalse("正常夹具不得带失效标记", it.desktop.pairingInvalid)
        assertTrue("正常夹具必须算已配对", it.desktop.paired)
    }

    private fun sourceText(rel: String): String {
        val root = listOf(
            File("src/main/java/app/marguerite/phone"),
            File("mobile/android/src/main/java/app/marguerite/phone"),
        ).firstOrNull { it.isDirectory }
        assertTrue("找不到源码根（工作目录 ${File(".").absolutePath}）", root != null)
        val file = File(root!!, rel)
        assertTrue("找不到源码 $rel", file.isFile)
        return file.readText(Charsets.UTF_8)
    }

    /** 失效期不得出现任何「已配对 / 在线」断言。 */
    private fun assertNeverClaimsPaired(text: String, where: String) {
        assertFalse("$where：失效期不得显示已配对（$text）", text.contains("已配对"))
        assertFalse("$where：失效期不得显示在线（$text）", text.contains("在线"))
    }

    // ── BridgeService 心跳暂停提示 ───────────────────────────────────────────

    @Test fun bridgePausedCopy_neverPaired_keepsNotPairedWording() {
        val copy = BridgeService.pausedCopy(credentialPresent = false, pairingInvalid = false)
        assertNotNull("从未配对必须给出暂停文案", copy)
        assertEquals("尚未配对，心跳暂停。", copy!!.error)
        assertEquals("尚未配对", copy.progress)
        assertTrue("通知必须仍是尚未配对：${copy.note}", copy.note.contains("尚未配对"))
        assertFalse("从未配对不得说成已失效：${copy.error}", copy.error.contains("已失效"))
        assertFalse("从未配对不得说成已失效：${copy.note}", copy.note.contains("已失效"))
    }

    @Test fun bridgePausedCopy_pairingInvalid_saysReissueAndNeverClaimsPaired() {
        val copy = BridgeService.pausedCopy(credentialPresent = true, pairingInvalid = true)
        assertNotNull("失效期必须给出暂停文案（心跳仍暂停）", copy)
        assertTrue("失效期必须写明重新签发配对码：${copy!!.error}", copy.error.contains("配对已失效，需重新签发配对码"))
        assertEquals("配对已失效", copy.progress)
        assertTrue("通知必须写明重新签发配对码：${copy.note}", copy.note.contains("配对已失效，需重新签发配对码"))
        for ((field, text) in listOf("error" to copy.error, "progress" to copy.progress, "note" to copy.note)) {
            assertFalse("$field：失效期不得说成从未配对（$text）", text.contains("尚未配对"))
            assertNeverClaimsPaired(text, "心跳暂停文案.$field")
        }
    }

    @Test fun bridgePausedCopy_paired_returnsNullSoHeartbeatIsNotPaused() {
        assertNull(
            "已配对不得产生暂停文案（既有行为不变）",
            BridgeService.pausedCopy(credentialPresent = true, pairingInvalid = false),
        )
    }

    @Test fun bridgePausedCopy_twoPausedStatesAreDistinguishable() {
        val never = BridgeService.pausedCopy(credentialPresent = false, pairingInvalid = false)
        val invalid = BridgeService.pausedCopy(credentialPresent = true, pairingInvalid = true)
        assertNotNull(never)
        assertNotNull(invalid)
        assertNotEquals("两种暂停态的错误文案必须可区分", never!!.error, invalid!!.error)
        assertNotEquals("两种暂停态的短标必须可区分", never.progress, invalid.progress)
        assertNotEquals("两种暂停态的通知文案必须可区分", never.note, invalid.note)
    }

    // ── Brain 配对应答 ───────────────────────────────────────────────────────

    @Test fun brainPairingReply_neverPaired_keepsExistingGuide() {
        val reply = Brain.respond(neverPaired(), "配对")
        assertEquals("pairing", reply.action)
        assertTrue("从未配对必须仍是既有引导：${reply.text}", reply.text.contains("还没有配对桌面"))
        assertTrue("引导必须指向真实入口：${reply.text}", reply.text.contains("首页「本地虚拟机」卡点「去配对」"))
        assertFalse("从未配对不得说成已失效：${reply.text}", reply.text.contains("配对已失效"))
    }

    @Test fun brainPairingReply_pairingInvalid_saysReissueAndNeverClaimsPaired() {
        val reply = Brain.respond(pairingInvalid(), "配对")
        assertEquals("pairing", reply.action)
        assertTrue("失效期必须写明重新签发配对码：${reply.text}", reply.text.contains("配对已失效，需重新签发配对码"))
        assertFalse("失效期不得说成从未配对：${reply.text}", reply.text.contains("还没有配对桌面"))
        assertTrue("失效期仍须指向真实入口：${reply.text}", reply.text.contains("首页「本地虚拟机」卡点「去配对」"))
        assertNeverClaimsPaired(reply.text, "Brain 配对应答")
    }

    @Test fun brainPairingReply_paired_keepsExistingCopy() {
        val reply = Brain.respond(paired(), "配对")
        assertEquals("pairing", reply.action)
        assertTrue("正常态文案必须不变：${reply.text}", reply.text.contains("桌面已配对。"))
        assertTrue("正常态必须保留上次同步：${reply.text}", reply.text.contains("上次同步："))
        assertFalse("正常态不得说成已失效：${reply.text}", reply.text.contains("配对已失效"))
        assertFalse("正常态不得说成从未配对：${reply.text}", reply.text.contains("还没有配对桌面"))
    }

    // ── Brain「今日一页」 ────────────────────────────────────────────────────

    @Test fun brainBriefing_neverPaired_keepsExistingCopy() {
        val text = Brain.briefing(neverPaired(), agendaToday = 0, nowMs = 1_700_000_000_000L)
        assertTrue("从未配对必须仍是既有文案：$text", text.contains("桌面还没配对"))
        assertFalse("从未配对不得说成已失效：$text", text.contains("配对已失效"))
    }

    @Test fun brainBriefing_pairingInvalid_saysReissueAndNeverClaimsPaired() {
        val text = Brain.briefing(pairingInvalid(), agendaToday = 0, nowMs = 1_700_000_000_000L)
        assertTrue("失效期必须写明重新签发配对码：$text", text.contains("配对已失效，需重新签发配对码"))
        assertFalse("失效期不得说成从未配对：$text", text.contains("桌面还没配对"))
        assertNeverClaimsPaired(text, "Brain 今日一页")
    }

    @Test fun brainBriefing_paired_keepsExistingCopy() {
        val text = Brain.briefing(paired(), agendaToday = 0, nowMs = 1_700_000_000_000L)
        assertTrue("正常态文案必须不变：$text", text.contains("桌面端："))
        assertFalse("正常态不得说成已失效：$text", text.contains("配对已失效"))
        assertFalse("正常态不得说成从未配对：$text", text.contains("桌面还没配对"))
    }

    // ── 接线：判定仍走真实状态，行为不变 ─────────────────────────────────────

    @Test fun heartbeatPauseStillGatedOnUnpairedAndRoutesThroughTwoStateCopy() {
        val service = sourceText("BridgeService.kt")
        assertTrue("心跳暂停闸门必须不变", service.contains("if (!model.desktop.paired)"))
        assertTrue(
            "暂停文案必须按凭据真值取两种状态",
            service.contains("pausedCopy(model.desktop.credentialPresent, model.desktop.pairingInvalid)"),
        )
        assertTrue("暂停期仍须如实置心跳失败", service.contains("BridgeCtl.lastBeatOk = false"))
    }

    @Test fun brainPairingSurfacesReadCredentialAndInvalidFlags() {
        val brain = sourceText("Brain.kt")
        assertTrue("配对应答必须读失效标记", brain.contains("d.pairingInvalid"))
        assertTrue("配对应答必须读凭据在场", brain.contains("!d.credentialPresent"))
    }
}
