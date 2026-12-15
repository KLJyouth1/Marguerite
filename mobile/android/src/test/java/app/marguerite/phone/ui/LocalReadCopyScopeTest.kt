package app.marguerite.phone.ui

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

/**
 * 「不上传 / 只在本机」类文案的收口（Task 1.8 + 主会话裁决 3/4/5）。
 *
 * 事实只有一条（见 [PrivacyStatement] 的 `local_reads`）：授权后在 APP 内读取的系统数据
 * 没有被写进任何网络请求体，但用户自己粘贴进对话或交接卡的那条内容会随对话或系统分享发出去。
 * 所以界面文案要么带范围限定，要么明写粘贴例外 —— 不许再出现「不上传 / 不会发送到任何服务器」
 * 这类无范围的绝对断言。
 *
 * 判据对着真实源码判（注释已剥离），覆盖：
 *  - 生活渠道页两处 + 权限中心图例（本轮收口的三处）；
 *  - `Permissions.kt` 短信行读数、`Onboarding.kt` 连接器说明（裁决 3/5）；
 *  - `Profile.kt` 配对凭据、`Home.kt` 首页快捷区副标题（裁决 3/4：凭据会作为 Bearer 发往桌面网关、
 *    Skills/MCP 的开关会写回网关，「不上传 / 不同步到桌面」都不成立）；
 *  - `MallowScreen.kt` 账号入口副标题。
 */
class LocalReadCopyScopeTest {
    private val repoRoot = File("../../").canonicalFile
    private val phoneDir = File(repoRoot, "mobile/android/src/main/java/app/marguerite/phone")

    /** 判的是界面文案而不是注释：注释置空后再判（复用 RouteReachabilityTest 的同一套剥离）。 */
    private fun uiCopy(rel: String): String = stripKotlinComments(File(phoneDir, rel).readText())

    /** 无范围限定的绝对断言：出现在界面上就是在和 relay 上传事实打架。 */
    private val banned = listOf(
        "只在本机读取，不上传",
        "不上传桌面端或服务器",
        "不会发送到桌面端或任何服务器",
        "本机模式 · 只在本机",
        "只在本机读，不上传",
        "仅保存在本机加密存储，不上传",
        "只在本机，不同步到桌面",
        "这些只在本机读取",
    )

    /** 收口后的文案必须同时给出「读取结果不进网络请求体」与「粘进对话会发出去」两个限定。 */
    private fun scopedViolations(text: String, label: String): List<String> {
        val out = ArrayList<String>()
        banned.forEach { if (text.contains(it)) out += "$label 含无范围限定的绝对断言：$it" }
        if (!text.contains("不进网络请求")) out += "$label 缺少「读取结果不进网络请求体」的范围限定"
        if (!text.contains("对话")) out += "$label 缺少「粘进对话/交接卡的那条会发出」的例外说明"
        return out
    }

    @Test fun lifeChannelAndPermissionCopyCarryNoAbsoluteNoUploadClaim() {
        val pages = uiCopy("ui/Pages.kt")
        val center = uiCopy("ui/PermissionCenter.kt")
        assertTrue("Pages.kt 仍有绝对断言：${scopedViolations(pages, "Pages.kt")}", scopedViolations(pages, "Pages.kt").isEmpty())
        assertTrue("PermissionCenter.kt 仍有绝对断言：${scopedViolations(center, "PermissionCenter.kt")}", scopedViolations(center, "PermissionCenter.kt").isEmpty())
        assertFalse("Pages.kt 的界面文案不得再出现「不上传」", pages.contains("不上传"))
        assertFalse("PermissionCenter.kt 的界面文案不得再出现「不上传」", center.contains("不上传"))
    }

    @Test fun copyDisclosesThatPastedContentLeavesThePhone() {
        val pages = uiCopy("ui/Pages.kt")
        val center = uiCopy("ui/PermissionCenter.kt")
        assertTrue("生活渠道页必须写明粘贴例外", pages.contains("你自己粘贴进对话或交接卡的那条内容，会随对话或系统分享发出去"))
        assertTrue("权限中心图例必须写明粘贴例外", center.contains("你自己把其中内容粘进对话或交接卡时，那条才会发出去"))
        // 与隐私说明的唯一真源保持一致：那份说明自己的诚实性自检必须仍然为空。
        assertEquals("隐私说明自检必须为空", emptyList<String>(), PrivacyStatement.violations())
    }

    @Test fun permissionsSmsReadoutAndOnboardingCarryTheSameScope() {
        val permissions = uiCopy("Permissions.kt")
        val onboarding = uiCopy("ui/Onboarding.kt")
        assertTrue("Permissions.kt 仍有绝对断言：${scopedViolations(permissions, "Permissions.kt")}", scopedViolations(permissions, "Permissions.kt").isEmpty())
        assertTrue("Onboarding.kt 仍有绝对断言：${scopedViolations(onboarding, "Onboarding.kt")}", scopedViolations(onboarding, "Onboarding.kt").isEmpty())
        assertTrue("短信行读数必须写明粘贴例外", permissions.contains("你粘进对话的那条会发出"))
        assertTrue("引导页必须写明粘贴例外", onboarding.contains("你自己粘进对话的那条会发出"))
    }

    @Test fun pairingCredentialAndQuickEntryCaptionMatchTheRealWiring() {
        val profile = uiCopy("ui/Profile.kt")
        val home = uiCopy("ui/Home.kt")
        // 设备令牌经 vault 加密存在本机，但配对后作为 Bearer 发往桌面网关（/api/phone/progress、/revoke）。
        assertFalse("配对凭据不得再写「仅保存在本机加密存储，不上传」", profile.contains("仅保存在本机加密存储，不上传"))
        assertTrue("配对凭据必须写明会发往桌面网关", profile.contains("配对后作为 Bearer 发往你填的桌面网关"))
        // Skills / MCP 的开关在网关就绪时写回网关（skills.setEnabled、mcp.servers.setEnabled/add/remove）。
        assertFalse("首页快捷区不得再写「只在本机，不同步到桌面」", home.contains("只在本机，不同步到桌面"))
        assertTrue("首页快捷区必须区分本机数据与写回网关的配置", home.contains("Skills 与 MCP 的开关在网关就绪时写回桌面网关"))
    }

    @Test fun accountEntrySubtitleDoesNotClaimLocalOnly() {
        val mallow = uiCopy("ui/MallowScreen.kt")
        assertFalse("账号入口不得再写「本机模式 · 只在本机」", mallow.contains("本机模式 · 只在本机"))
        assertTrue("账号入口必须如实写出登录官网读权益与用量", mallow.contains("登录官网读权益与用量"))
    }

    @Test fun revertingToAnAbsoluteClaimWouldBeCaught() {
        // 变异对照：把各处置回绝对断言，同一套判据必须判红。
        val oldCopies = listOf(
            "只在本机读取，不上传；随时可以收回",
            "这些内容只用于在本机向你展示和说明上下文，不会发送到桌面端或任何服务器。",
            "位置/联系人/短信/日历/相册只用来给你自己看，不上传桌面端或服务器。",
            "只在本机读，不上传",
            "仅保存在本机加密存储，不上传",
            "只在本机，不同步到桌面",
            "这些只在本机读取，用到时才申请。",
        )
        oldCopies.forEach { text ->
            val violations = scopedViolations(text, "变异文案")
            assertTrue("绝对断言必须被判红：$text → $violations", violations.any { it.contains("绝对断言") })
        }
        assertTrue("缺范围限定必须被判红", scopedViolations("读取结果只在本机展示", "变异文案").any { it.contains("范围限定") })
        assertTrue("缺粘贴例外必须被判红", scopedViolations("读取结果不进网络请求体", "变异文案").any { it.contains("例外说明") })
    }
}
