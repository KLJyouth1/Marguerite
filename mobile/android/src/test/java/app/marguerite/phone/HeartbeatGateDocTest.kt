package app.marguerite.phone

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

/**
 * 心跳闸门 KDoc 的口径取证（纯 JVM，只读源码，不起 Robolectric、不发任何请求）。
 *
 * 钉的一件事：供应商错误**已在契约覆盖范围内**（供应商面条目已登记），KDoc 不得再声称它们
 * 「不在契约覆盖范围内」—— 那是供应商面纳入契约之前的旧口径，留着会让读者以为供应商错误没有契约判决。
 */
class HeartbeatGateDocTest {

    private fun sourceRoot(): File = listOf(
        File("src/main/java/app/marguerite/phone"),
        File("mobile/android/src/main/java/app/marguerite/phone"),
    ).firstOrNull { it.isDirectory } ?: error("找不到源码根（工作目录 ${File(".").absolutePath}）")

    @Test fun kdocNoLongerClaimsProviderErrorsAreOutsideTheContract() {
        val text = File(sourceRoot(), "HeartbeatGate.kt").readText(Charsets.UTF_8)
        assertFalse(
            "KDoc 不得再声称供应商错误不在契约覆盖范围内",
            text.contains("不在契约覆盖范围内"),
        )
        assertTrue(
            "KDoc 必须写明供应商错误已在契约覆盖范围内",
            text.contains("已在契约覆盖范围内"),
        )
        // 边界仍要说清楚：供应商错误不经过心跳链路，因此不参与本闸门判定。
        assertTrue("KDoc 必须保留心跳链路的边界说明", text.contains("不参与这里的判定"))
    }
}
