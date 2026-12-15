package app.marguerite.phone

import app.marguerite.phone.ui.stripKotlinComments
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

/**
 * 设备方法白名单防漂移守卫（纯 JVM：只读源码，不起 Robolectric、不发任何请求）。
 *
 * 钉的一件事：core 把 13 个方法登记进设备授权白名单（`core/src/node/scope_map.rs`
 * 的 `device_method_policy`）之后，APP 侧**实际发送**的方法名必须与白名单对得上。
 *
 * 三条判据，全部对着真实源码判，不对着「我以为 APP 发了什么」判：
 *  1. 13 个新登记方法在 core 白名单里必须**逐个**在册 —— core 改名 / 漏登记即红；
 *  2. APP 为这些能力实际发送的方法名集合被钉死（当前只有模型源两条）——
 *     APP 改名即红；APP 悄悄多发一条本轮未授权实现的调用也红（须先改这条钉子）；
 *  3. APP 发送的**每一个**网关方法都必须在 core 白名单里在册 ——
 *     APP 发出一个 core 未登记的方法，激活阶段就会被 `DEVICE_METHOD_NOT_ALLOWED` 拒掉。
 *
 * 边界（先说清楚不覆盖什么）：本测试只对账**方法名**与白名单在册与否，
 * 不校验参数名、响应字段形状，也不校验作用域档位够不够 ——
 * 档位是否够用由服务端逐方法按 NodeScope 判定，APP 侧拿不到也不该猜。
 */
class DeviceMethodScopeDriftTest {

    private val repoRoot: File = listOf(
        File("../../").canonicalFile,
        File("..").canonicalFile,
        File(".").canonicalFile,
    ).firstOrNull { File(it, "mobile/android/src/main/java/app/marguerite/phone/Rpc.kt").isFile }
        ?: error("找不到仓库根（工作目录 ${File(".").absolutePath}）")

    private val phoneDir = File(repoRoot, "mobile/android/src/main/java/app/marguerite/phone")

    /** core 侧登记进设备白名单的方法名（本轮新增的 13 个）。 */
    private val newlyRegistered = listOf(
        "models.profiles.list",
        "models.profiles.set_active",
        "cron.runs",
        "cron.create",
        "cron.update",
        "cron.remove",
        "cron.run",
        "run.liveness.list",
        "run.liveness.get",
        "run.selfcheck",
        "run.control",
        "tasks.checkpoint.list",
        "tasks.checkpoint.abandon",
    )

    /**
     * APP 为这 13 个能力**实际**发送的方法名（钉子）：模型源两条 + 任务页「桌面定时任务 · 只读」
     * 分区的 `cron.runs`（Observe 档只读回读，发送面在 `ui/DesktopCronSection.kt`），其余 10 条 APP 未使用。
     * `cron.list` 是早已登记的方法、不在本轮 13 条里，所以不出现在这枚钉子里，由判据 3 覆盖。
     */
    private val appSentAmongNew = setOf("models.profiles.list", "models.profiles.set_active", "cron.runs")

    /**
     * core 侧登记的方法名字面量：至少一段 `a.b`。
     *
     * 大小写都收：core 的方法名族**不全是小写**（`mcp.servers.setEnabled` /
     * `skills.setEnabled` 就是 camelCase），只收小写会把它们漏成「未登记」，
     * 让判据 3 在基线上就红。`"node."` 这种前缀串因点后无字符而天然不匹配。
     */
    private val methodLiteral = Regex("\"([A-Za-z][A-Za-z0-9_]*(?:\\.[A-Za-z0-9_]+)+)\"")

    /**
     * 发送位：方法名作为 `invoke` / `invokeForModel` / `read` 的第一个实参（允许跨行）。
     *
     * 捕获组**刻意放宽到大写**：改名成带大写的方法名同样必须被抓进「实发集合」，
     * 否则它会从集合里静默消失、只剩另一条判据兜底。要求至少一段 `a.b`，
     * 用来把 `read("desktopToken")` 这类非网关方法的字面量排除掉。
     */
    private val sendSite = Regex("\\b(?:invoke|invokeForModel|read)\\(\\s*\"([A-Za-z][A-Za-z0-9_]*(?:\\.[A-Za-z0-9_]+)+)\"")

    private fun coreRegisteredMethods(): Set<String> {
        val file = File(repoRoot, "core/src/node/scope_map.rs")
        assertTrue("找不到 ${file.path}", file.isFile)
        val text = file.readText(Charsets.UTF_8)
        val start = text.indexOf("pub fn device_method_policy")
        val end = text.indexOf("pub fn scope_satisfies")
        assertTrue(
            "scope_map.rs 里找不到 device_method_policy / scope_satisfies 边界（start=$start end=$end）",
            start >= 0 && end > start,
        )
        return methodLiteral.findAll(text.substring(start, end)).map { it.groupValues[1] }.toSet()
    }

    private fun appSentMethods(): Set<String> {
        val files = phoneDir.walkTopDown().filter { it.isFile && it.extension == "kt" }.toList()
        val names = files.map { it.name }.toSet()
        // 扫描范围必须真的覆盖到两个发送面（路径解析坏掉时这里会红，而不是静默少扫）。
        assertTrue(
            "扫描未覆盖 Rpc.kt / ModelTurnRouter.kt（本次扫描 ${files.size} 个文件）",
            names.contains("Rpc.kt") && names.contains("ModelTurnRouter.kt"),
        )
        return files
            .flatMap { sendSite.findAll(stripKotlinComments(it.readText(Charsets.UTF_8))) }
            .map { it.groupValues[1] }
            .toSet()
    }

    @Test fun newlyRegisteredDeviceMethodsAreAllInCoreScopeMap() {
        assertEquals("本轮登记的方法数被改动", 13, newlyRegistered.size)
        val registered = coreRegisteredMethods()
        val missing = newlyRegistered.filterNot { it in registered }
        assertTrue("core 设备方法白名单漏登记 / 改名：$missing", missing.isEmpty())
    }

    @Test fun appSendsExactlyThePinnedSubsetOfTheNewlyRegisteredMethods() {
        val sent = appSentMethods()
        val actual = newlyRegistered.filter { it in sent }.toSet()
        assertEquals(
            "APP 为这 13 个能力实际发送的方法名集合漂移（实际=$actual）",
            appSentAmongNew,
            actual,
        )
    }

    @Test fun everyMethodTheAppSendsIsRegisteredInCoreScopeMap() {
        val sent = appSentMethods()
        val registered = coreRegisteredMethods()
        val unregistered = sent.filterNot { it in registered }
        assertTrue(
            "APP 发送了 core 设备白名单未登记的方法（激活阶段会被 DEVICE_METHOD_NOT_ALLOWED 拒掉）：$unregistered",
            unregistered.isEmpty(),
        )
    }
}
