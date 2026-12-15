package app.marguerite.phone.ui

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

/**
 * 注释置空（保留换行，行号不变），字符串原样保留。
 *
 * 判的是代码里真实存在的导航调用，不是注释里写着「nav.go(Route.Me)」的那种字样 ——
 * 不剥注释的话，Profile.kt 里的一句说明就会把已经失去入口的路由继续算成可达（假绿）。
 */
internal fun stripKotlinComments(text: String): String {
    val out = StringBuilder(text.length)
    var i = 0
    var state = 0 // 0 代码 · 1 行注释 · 2 块注释 · 3 字符串 · 4 原始字符串 · 5 字符字面量
    while (i < text.length) {
        val c = text[i]
        when (state) {
            0 -> when {
                text.startsWith("//", i) -> { state = 1; i += 2 }
                text.startsWith("/*", i) -> { state = 2; i += 2 }
                text.startsWith("\"\"\"", i) -> { out.append("\"\"\""); state = 4; i += 3 }
                c == '"' -> { out.append(c); state = 3; i++ }
                c == '\'' -> { out.append(c); state = 5; i++ }
                else -> { out.append(c); i++ }
            }
            1 -> { if (c == '\n') { out.append(c); state = 0 }; i++ }
            2 -> {
                if (text.startsWith("*/", i)) { state = 0; i += 2 }
                else { if (c == '\n') out.append(c); i++ }
            }
            3, 5 -> {
                val quote = if (state == 3) '"' else '\''
                if (c == '\\') { out.append(text, i, minOf(i + 2, text.length)); i += 2 }
                else if (c == quote) { out.append(c); state = 0; i++ }
                else if (c == '\n') { out.append(c); state = 0; i++ }
                else { out.append(c); i++ }
            }
            else -> {
                if (text.startsWith("\"\"\"", i)) { out.append("\"\"\""); state = 0; i += 3 }
                else { out.append(c); i++ }
            }
        }
    }
    return out.toString()
}

/**
 * 全量路由可达性守卫（Task 3.4 · 孤儿路由守卫从 4 条扩到全量）。
 *
 * 判据三条，全部对着真实源码判，不对着一份「我以为可达」的清单判：
 *  1. [allRouteKeys] 必须与 Nav.kt 里 Route 的声明逐条一致 —— 新增路由漏登记即红；
 *  2. 每条路由在源码里至少有一个真实存在的导航调用（nav.go / nav.tab / 底栏 Triple /
 *     首页入口表 QuickEntry / 通知目标映射）—— 拿掉任一路由的最后一个入口即红；
 *  3. 生活渠道（Route.Life）必须有不依赖日历权限状态的入口 —— 日程卡在日历授权后变成纯展示
 *     （ACCEPTANCE C-4），把 Home.kt 里的入口整份拿掉后它仍要可达。
 *
 * 入口集合来自扫描源码，不来自手写表：所以「页面还在、入口没了」这种 IA 回退一定会红。
 */
class RouteReachabilityTest {
    private val repoRoot = File("../../").canonicalFile
    private val phoneDir = File(repoRoot, "mobile/android/src/main/java/app/marguerite/phone")
    private val navSource = stripKotlinComments(File(phoneDir, "ui/Nav.kt").readText())
    private val sources: List<Pair<String, String>> = phoneDir.walkTopDown()
        .filter { it.isFile && it.extension == "kt" }
        .map { it.relativeTo(phoneDir).path.replace('\\', '/') to stripKotlinComments(it.readText()) }
        .toList()

    /** Nav.kt 里 `data object X : Route("key")` / `data class Y(...) : Route("key")` 的名字 → key。 */
    private val routeNames: Map<String, String> = Regex("""data\s+(?:object|class)\s+(\w+)\b[^\n]*?:\s*Route\(\s*"([^"]+)"\s*\)""")
        .findAll(navSource).associate { it.groupValues[1] to it.groupValues[2] }

    private val navCallRegex = Regex("""(?:\bnav\.)?\b(?:go|tab)\(\s*Route\.(\w+)""")
    private val tabTripleRegex = Regex("""Triple\(\s*Route\.(\w+)""")
    private val quickEntryRegex = Regex("""QuickEntry\(\s*"[^"]*"\s*,\s*"[^"]*"\s*,\s*Route\.(\w+)""")
    private val openTargetRegex = Regex(""""[^"]+"\s*->\s*Route\.(\w+)""")

    /** 一个真实入口：命中它的路由名、源码文件与行号。 */
    private data class EntrySite(val routeName: String, val file: String, val line: Int)

    private fun sitesOf(text: String, file: String): List<EntrySite> {
        val out = ArrayList<EntrySite>()
        fun collect(regex: Regex) {
            regex.findAll(text).forEach { m ->
                val name = m.groupValues[1]
                val line = text.substring(0, m.range.first).count { it == '\n' } + 1
                out += EntrySite(name, file, line)
            }
        }
        collect(navCallRegex)
        collect(tabTripleRegex)
        collect(quickEntryRegex)
        collect(openTargetRegex)
        return out
    }

    private fun allSites(texts: List<Pair<String, String>> = sources): List<EntrySite> =
        texts.flatMap { (file, text) -> sitesOf(text, file) }

    private fun reachableKeys(sites: List<EntrySite>): Set<String> = sites.mapNotNull { routeNames[it.routeName] }.toSet()

    @Test fun routeInventoryMatchesNavDeclarations() {
        val declared = routeNames.values.toList()
        assertTrue("Nav.kt 里应当解析出路由声明，实际 ${declared.size} 条", declared.size >= 20)
        assertEquals("allRouteKeys 必须与 Nav.kt 的 Route 声明完全一致", declared.sorted(), allRouteKeys.sorted())
        assertEquals("allRouteKeys 不许重复", allRouteKeys.size, allRouteKeys.distinct().size)
    }

    @Test fun everyRouteHasAtLeastOneRealNavigationEntry() {
        val sites = allSites()
        val unknown = sites.map { it.routeName }.filter { it !in routeNames }
        assertTrue("源码引用了 Nav.kt 里不存在的路由：$unknown", unknown.isEmpty())
        assertEquals(
            "存在没有任何导航入口的孤儿路由：${routesWithoutEntry(reachableKeys(sites))}",
            emptyList<String>(),
            routesWithoutEntry(reachableKeys(sites)),
        )
        // 每条路由都真的被某个入口覆盖到（不只是「没有被判红」）。
        val reached = reachableKeys(sites)
        allRouteKeys.forEach { key ->
            assertTrue("路由 $key 没有任何真实入口", key in reached)
        }
    }

    @Test fun removingAnyRoutesEntryTurnsTheGuardRed() {
        // 变异对照：逐条把某路由的全部入口从扫描结果里拿掉，守卫必须正好报出这一条。
        // 这条证明守卫不是靠「全量都在」假绿，而是真的按入口存在与否判。
        val sites = allSites()
        allRouteKeys.forEach { key ->
            val names = routeNames.filterValues { it == key }.keys
            val kept = sites.filterNot { it.routeName in names }
            val orphans = routesWithoutEntry(reachableKeys(kept))
            assertTrue("拿掉 $key 的全部入口后，守卫必须判红，实际：$orphans", key in orphans)
        }
    }

    @Test fun lifeEntryDoesNotDependOnCalendarPermission() {
        // 日历授权后日程卡变纯展示：把 Home.kt 里的 Life 入口整份拿掉（模拟那张卡不再可点），
        // 生活渠道仍必须可达 —— 入口表（首页快捷区）与「我的」页各留一条。
        val withoutHome = sources.filterNot { it.first == "ui/Home.kt" }
        val kept = allSites(withoutHome)
        assertTrue("拿掉 Home.kt 的全部入口后，生活渠道仍必须可达（入口表 + 我的页）", "life" in reachableKeys(kept))
        assertTrue(
            "日历授权后生活渠道必须仍有稳定入口",
            homeMoreEntries().any { it.route == Route.Life },
        )
        // 首页快捷区那一行按 homeMoreEntries() 渲染，日程卡标题行另有一条常驻入口。
        val homeLifeSites = allSites(listOf(sources.first { it.first == "ui/Home.kt" }))
            .filter { routeNames[it.routeName] == "life" }
        assertTrue("首页应同时有快捷区入口与日程卡入口，实际 ${homeLifeSites.size} 处", homeLifeSites.size >= 2)
    }

    @Test fun pairingNotePointsAtTheRealEntry() {
        // ACCEPTANCE C-3：复制给桌面端看的配对说明与 Brain 的应答引导必须指向真实存在的入口，
        // 不能再引导用户去「我的 → 桌面配对 / 生活渠道」这种与当前 IA 不一致的路径。
        val home = sources.first { it.first == "ui/Home.kt" }.second
        assertFalse("配对说明不得再引导到「我的 → 桌面配对」", home.contains("「我的 → 桌面配对」"))
        assertTrue("配对说明必须指向首页「本地虚拟机」卡的「去配对」", home.contains("首页「本地虚拟机」卡点「去配对」"))
        // 该入口必须真的存在：首页 VM 卡未配对时的「去配对」按钮。
        assertTrue("首页必须真的有「去配对」入口", home.contains("GhostButton(\"去配对\", { nav.go(Route.Pairing) }"))

        val brain = sources.first { it.first == "Brain.kt" }.second
        assertFalse("Brain 的配对引导不得再指向「我的 → 桌面配对」", brain.contains("「我的 → 桌面配对」"))
        assertFalse("Brain 的日历引导不得再指向「我的 → 生活渠道」", brain.contains("「我的 → 生活渠道」"))
        assertTrue("Brain 的配对引导必须指向首页「本地虚拟机」卡", brain.contains("首页「本地虚拟机」卡点「去配对」"))
        assertTrue("Brain 的日历引导必须指向首页日程卡 / 快捷区", brain.contains("首页日程卡或首页快捷区「生活渠道」"))
    }
}
