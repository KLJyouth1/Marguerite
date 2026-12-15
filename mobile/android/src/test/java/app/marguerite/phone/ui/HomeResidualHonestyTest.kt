package app.marguerite.phone.ui

import androidx.compose.ui.graphics.Color
import app.marguerite.phone.MallowGrowth
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File
import kotlin.math.pow

/**
 * 首页残留缺陷的回归守卫（四处，全部对着**真实源码**与**真实令牌值**判，不对着「我以为」判）。
 *
 *  1. 摸头 snack 不得再显示已废止的「亲密度」，也不得显示会被误读成成长值的数字；
 *  2. 首页注释不得再把摸头 / 每日首访说成养成来源 —— 注释也是事实来源；
 *  3. 已解锁装扮的名字必须走 [MallowGrowthCopy.outfitLabel] 单一真源，首页不得另写映射
 *     （旧映射把 moon-scarf 与 leaf-badge 都显示成「云披」）；
 *  4. 简报气泡描边**叠在气泡底色上之后**，非文本对比度仍须 ≥ 3:1（浅 / 深两套都判）。
 *
 * 每一处都带一条变异自证：把源码改回修复前的原文，同一套判据必须判红。
 * 判据函数只读源码文本与 Theme.kt 的令牌，**不引用 Home.kt 里的任何符号** ——
 * 所以「把 Home.kt 改回原文」永远只是判红，不会退化成编译失败。
 */
class HomeResidualHonestyTest {

    private companion object {
        const val NON_TEXT = 3.0
        val NEGATIONS = listOf("不计入", "不改变", "不参与", "不再")
        val OUTFIT_LABELS = listOf("雏菊冠", "星徽", "月白围巾", "金缎", "云披", "叶徽")
    }

    private val phoneDir = listOf(
        File("src/main/java/app/marguerite/phone"),
        File("mobile/android/src/main/java/app/marguerite/phone"),
    ).first { it.isDirectory }

    private val home = File(phoneDir, "ui/Home.kt").readText(Charsets.UTF_8)

    /** 判代码用：注释置空、字符串原样保留（复用 RouteReachabilityTest 的同一套剥离）。 */
    private fun codeOf(src: String): String = stripKotlinComments(src)

    private fun mutate(src: String, from: String, to: String): String {
        assertTrue("变异夹具没有命中原文（判红而不是放行）：$from", src.contains(from))
        return src.replace(from, to)
    }

    // ── 1. 摸头 snack：不显示已废止指标，也不显示任何数字 ───────────────────

    private fun patSnack(src: String): String {
        val code = codeOf(src)
        assertTrue("Home.kt 里找不到摸头入口（MallowGrowth.recordPat(）", code.contains("MallowGrowth.recordPat("))
        val block = code.substringAfter("MallowGrowth.recordPat(").substringBefore("outfit =")
        val hit = Regex("nav\\.snack\\s*=\\s*\"([^\"]*)\"").find(block)
        assertNotNull("摸头入口必须给一条固定文案的 snack（判红而不是放行）：$block", hit)
        return hit!!.groupValues[1]
    }

    private fun snackViolations(src: String): List<String> {
        val text = patSnack(src)
        val out = ArrayList<String>()
        if (text.contains("亲密度")) out += "摸头 snack 仍显示已废止的「亲密度」：$text"
        if (Regex("\\d").containsMatchIn(text)) out += "摸头 snack 仍显示数字（会被误读成成长值）：$text"
        if (text.contains("\$")) out += "摸头 snack 仍插值计数（会被误读成成长值）：$text"
        return out
    }

    @Test fun patSnackShowsNoRetiredMetricAndNoNumber() {
        val violations = snackViolations(home)
        assertTrue("摸头 snack 必须如实表述：$violations", violations.isEmpty())
    }

    @Test fun revertingThePatSnackIsCaught() {
        val old = mutate(
            home,
            "nav.snack = \"摸了摸 Mallow · 成长值不变\"",
            "nav.snack = \"摸了摸 Mallow · 亲密度 \${growth.affection}\"",
        )
        assertTrue("把摸头 snack 改回原文必须判红", snackViolations(old).isNotEmpty())
    }

    // ── 2. 注释：不得再把摸头 / 首访说成养成来源 ────────────────────────────

    private fun commentLines(src: String): List<String> =
        src.lineSequence().map { it.trim() }
            .filter { it.startsWith("//") || it.startsWith("/*") || it.startsWith("*") }
            .toList()

    private fun commentViolations(src: String): List<String> {
        val lines = commentLines(src)
        assertTrue("Home.kt 里应当还能取到注释（判红而不是放行）", lines.isNotEmpty())
        val out = ArrayList<String>()
        lines.forEach { line ->
            if (line.contains("亲密度")) out += "注释仍把已废止的「亲密度」当指标：$line"
            if (line.contains("连续天数")) out += "注释仍把已废止的「连续天数」当指标：$line"
            if ((line.contains("摸头") || line.contains("首访")) && NEGATIONS.none { line.contains(it) }) {
                out += "提到摸头 / 首访的注释必须明说它不计入成长值：$line"
            }
        }
        return out
    }

    @Test fun homeCommentsNeverClaimRetiredGrowthDrivers() {
        val violations = commentViolations(home)
        assertTrue("首页注释必须与现行养成规则一致：$violations", violations.isEmpty())
    }

    @Test fun revertingTheCommentsIsCaught() {
        var old = mutate(
            home,
            "// Mallow 养成（S3）：首访只记陪伴天数（缺席不清零），不计入成长值；摸头只记真实次数，也不计入成长值。",
            "// Mallow 养成（U57）：首访记连续天数；摸头/完成任务在各自入口记真实事件。",
        )
        old = mutate(
            old,
            "// 顶部居中的角色头像 + 名字胶囊（参考图 113）；头像可点，摸头只记真实次数，不改变成长值。",
            "// 顶部居中的角色头像 + 名字胶囊（参考图 113）；头像可点，摸头记亲密度。",
        )
        old = mutate(
            old,
            "// Mallow 养成卡（S3）：阶段/成长值/陪伴天数/进度/已解锁装扮。",
            "// Mallow 养成卡（U57 养成感）：阶段/亲密度/连续天数/进度/已解锁装扮。",
        )
        old = mutate(
            old,
            "// 成长值只由真实行为推得（已完成任务 / 已保存记忆 / 真实对话）；摸头与每日首访都不计入，也不造假进度。",
            "// 全部来自本地真实计数（摸头/完成任务/每日首访），不造假进度。",
        )
        assertTrue("把首页注释改回原文必须判红", commentViolations(old).isNotEmpty())
    }

    // ── 3. 已解锁装扮：单一真源 MallowGrowthCopy.outfitLabel ────────────────

    private fun outfitViolations(src: String): List<String> {
        val code = codeOf(src)
        assertTrue("Home.kt 里找不到 Mallow 养成卡（HomeCard.MALLOW ->）", code.contains("HomeCard.MALLOW ->"))
        assertTrue("Home.kt 里找不到养成卡边界（HomeCard.PLAN ->）", code.contains("HomeCard.PLAN ->"))
        val card = code.substringAfter("HomeCard.MALLOW ->").substringBefore("HomeCard.PLAN ->")
        val out = ArrayList<String>()
        if (!card.contains("MallowGrowthCopy.outfitLabel(")) {
            out += "首页已解锁装扮必须走 MallowGrowthCopy.outfitLabel 单一真源"
        }
        OUTFIT_LABELS.forEach { label ->
            if (code.contains(label)) out += "首页不得另写装扮名映射：$label"
        }
        MallowGrowth.OUTFITS.forEach { id ->
            if (code.contains("\"" + id + "\"")) out += "首页不得另写装扮 id 映射：$id"
        }
        return out
    }

    @Test fun unlockedOutfitNamesComeFromTheSingleCopySource() {
        val violations = outfitViolations(home)
        assertTrue("首页不得自带第二份装扮映射：$violations", violations.isEmpty())
    }

    @Test fun everyUnlockedOutfitShowsItsOwnDistinctName() {
        val labels = MallowGrowth.OUTFITS.map { MallowGrowthCopy.outfitLabel(it) }
        assertTrue("每件已解锁装扮都必须有名字：$labels", labels.none { it == "未知装扮" })
        assertTrue("两件不同装扮不得同名：$labels", labels.toSet().size == labels.size)
        assertTrue(
            "moon-scarf 与 leaf-badge 不得同名（旧映射两件都显示「云披」）",
            MallowGrowthCopy.outfitLabel("moon-scarf") != MallowGrowthCopy.outfitLabel("leaf-badge"),
        )
        assertTrue("moon-scarf 必须叫月白围巾", MallowGrowthCopy.outfitLabel("moon-scarf") == "月白围巾")
        assertTrue("leaf-badge 必须叫叶徽", MallowGrowthCopy.outfitLabel("leaf-badge") == "叶徽")
        val bloom = MallowGrowth.State(affection = MallowGrowth.BLOOM_POINTS, tasksDone = 20)
        val unlocked = MallowGrowth.deriveUnlockedOutfits(bloom)
        assertTrue("开花阶段六件装扮都应解锁：$unlocked", unlocked.size == MallowGrowth.OUTFITS.size)
    }

    @Test fun revertingTheOutfitMappingIsCaught() {
        val old = mutate(
            home,
            "MallowGrowthCopy.outfitLabel(it)",
            "when (it) { \"daisy-crown\" -> \"雏菊冠\"; \"star-pin\" -> \"星徽\"; \"golden-ribbon\" -> \"金缎\"; else -> \"云披\" }",
        )
        assertTrue("把已解锁装扮改回首页自带的旧映射必须判红", outfitViolations(old).isNotEmpty())
    }

    // ── 4. 简报气泡描边：叠加后仍须 ≥ 非文本 3:1 ────────────────────────────

    private fun bubbleExpressions(src: String): Pair<String, String> {
        val code = codeOf(src)
        val start = code.indexOf("val briefingLine")
        assertTrue("Home.kt 里找不到简报气泡（val briefingLine）", start >= 0)
        val end = code.indexOf("TodayDashboard(", start)
        assertTrue("Home.kt 里找不到简报气泡的边界（TodayDashboard(）", end > start)
        val region = code.substring(start, end)
        val borderAt = region.indexOf(".border(")
        assertTrue("简报气泡必须有一条描边（.border(）", borderAt >= 0)
        val borderArgs = splitArgs(callInner(region, borderAt))
        assertTrue("简报气泡描边必须是（宽度, 颜色, 形状）三个实参：$borderArgs", borderArgs.size == 3)
        val fillAt = region.lastIndexOf(".background(", borderAt)
        assertTrue("简报气泡必须有底色（.background(）", fillAt >= 0)
        return callInner(region, fillAt) to borderArgs[1]
    }

    private fun callInner(text: String, callIndex: Int): String {
        val open = text.indexOf('(', callIndex)
        assertTrue("调用缺少左括号：${text.substring(callIndex, minOf(text.length, callIndex + 40))}", open >= 0)
        var depth = 0
        var i = open
        while (i < text.length) {
            val c = text[i]
            if (c == '(') depth++ else if (c == ')') {
                depth--
                if (depth == 0) return text.substring(open + 1, i)
            }
            i++
        }
        throw AssertionError("括号没有配平：${text.substring(callIndex, minOf(text.length, callIndex + 60))}")
    }

    private fun splitArgs(inner: String): List<String> {
        val out = ArrayList<String>()
        val cur = StringBuilder()
        var depth = 0
        inner.forEach { c ->
            when (c) {
                '(', '[', '{' -> { depth++; cur.append(c) }
                ')', ']', '}' -> { depth--; cur.append(c) }
                ',' -> if (depth == 0) { out.add(cur.toString()); cur.setLength(0) } else cur.append(c)
                else -> cur.append(c)
            }
        }
        out.add(cur.toString())
        return out.map { it.trim() }
    }

    private val ifDark = Regex("""^if\s*\(\s*mq\.dark\s*\)\s*(.+?)\s+else\s+(.+)$""", RegexOption.DOT_MATCHES_ALL)
    private val copyAlpha = Regex("""^(mq\.[A-Za-z]+)\s*\.\s*copy\s*\(\s*alpha\s*=\s*(.+?)\s*\)$""", RegexOption.DOT_MATCHES_ALL)
    private val slotName = Regex("""^mq\.[A-Za-z]+$""")
    private val numberLiteral = Regex("""^([0-9]*\.?[0-9]+)f?$""")

    /** 认不出表达式就判红（绝不静默放行）：只认 `mq.<槽位>` / `X.copy(alpha = N)` / `if (mq.dark) A else B`。 */
    private fun evalAlpha(expr: String, mq: Mq): Float {
        val e = expr.trim()
        ifDark.find(e)?.let { return evalAlpha(if (mq.dark) it.groupValues[1] else it.groupValues[2], mq) }
        val n = numberLiteral.find(e) ?: throw AssertionError("alpha 表达式无法解析（判红而不是放行）：$e")
        return n.groupValues[1].toFloat()
    }

    private fun evalColor(expr: String, mq: Mq): Color {
        val e = expr.trim()
        ifDark.find(e)?.let { return evalColor(if (mq.dark) it.groupValues[1] else it.groupValues[2], mq) }
        copyAlpha.find(e)?.let { return slotColor(it.groupValues[1], mq).copy(alpha = evalAlpha(it.groupValues[2], mq)) }
        if (slotName.matches(e)) return slotColor(e, mq)
        throw AssertionError("颜色表达式无法解析（判红而不是放行）：$e")
    }

    private fun slotColor(name: String, mq: Mq): Color = when (name.trim()) {
        "mq.ground" -> mq.ground
        "mq.surface" -> mq.surface
        "mq.surfaceAlt" -> mq.surfaceAlt
        "mq.line" -> mq.line
        "mq.text" -> mq.text
        "mq.textSoft" -> mq.textSoft
        "mq.textFaint" -> mq.textFaint
        "mq.accent" -> mq.accent
        "mq.onAccent" -> mq.onAccent
        "mq.accentSoft" -> mq.accentSoft
        "mq.petal" -> mq.petal
        "mq.strike" -> mq.strike
        "mq.blue" -> mq.blue
        else -> throw AssertionError("未知令牌槽位（判红而不是放行）：$name")
    }

    /** 前景按自身 alpha 叠在不透明底上（与 Compose 默认的 sRGB 混合一致），返回 sRGB 通道。 */
    private fun over(fg: Color, bg: Color): Triple<Float, Float, Float> {
        val a = fg.alpha
        return Triple(
            fg.red * a + bg.red * (1f - a),
            fg.green * a + bg.green * (1f - a),
            fg.blue * a + bg.blue * (1f - a),
        )
    }

    /** 前景按自身 alpha 叠在**已经合成好的不透明底色**上（描边压在气泡底色之上）。 */
    private fun overRgb(fg: Color, bg: Triple<Float, Float, Float>): Triple<Float, Float, Float> {
        val a = fg.alpha
        return Triple(
            fg.red * a + bg.first * (1f - a),
            fg.green * a + bg.second * (1f - a),
            fg.blue * a + bg.third * (1f - a),
        )
    }

    private fun channel(v: Float): Double {
        val x = v.toDouble()
        return if (x <= 0.03928) x / 12.92 else ((x + 0.055) / 1.055).pow(2.4)
    }

    private fun luminance(rgb: Triple<Float, Float, Float>): Double =
        0.2126 * channel(rgb.first) + 0.7152 * channel(rgb.second) + 0.0722 * channel(rgb.third)

    private fun contrast(a: Triple<Float, Float, Float>, b: Triple<Float, Float, Float>): Double {
        val la = luminance(a)
        val lb = luminance(b)
        return (maxOf(la, lb) + 0.05) / (minOf(la, lb) + 0.05)
    }

    /** 气泡可能压在云海三段渐变或页面底色上：逐个底色都判，取最坏情况。 */
    private fun backdrops(mq: Mq): List<Pair<String, Color>> {
        val hero = if (mq.dark) {
            listOf("CsNightTop" to CsNightTop, "CsNightMid" to CsNightMid, "CsNightHorizon" to CsNightHorizon)
        } else {
            listOf("CsSkyTop" to CsSkyTop, "CsSkyMid" to CsSkyMid, "CsHorizon" to CsHorizon)
        }
        return hero + listOf("ground" to mq.ground, "surface" to mq.surface, "surfaceAlt" to mq.surfaceAlt)
    }

    private fun borderViolations(src: String, mq: Mq, theme: String): List<String> {
        val (fillExpr, borderExpr) = bubbleExpressions(src)
        val fill = evalColor(fillExpr, mq)
        val border = evalColor(borderExpr, mq)
        val out = ArrayList<String>()
        backdrops(mq).forEach { (name, backdrop) ->
            val effFill = over(fill, backdrop)
            val effBorder = overRgb(border, effFill)
            val ratio = contrast(effBorder, effFill)
            if (ratio < NON_TEXT) {
                out += "$theme 简报气泡描边叠在底色上只有 ${"%.2f".format(ratio)}:1（底色压在 $name 上），低于非文本 $NON_TEXT:1"
            }
        }
        return out
    }

    @Test fun briefingBubbleBorderMeetsNonTextContrastInLightTheme() {
        val violations = borderViolations(home, lightMq, "浅色")
        assertTrue("简报气泡描边必须达到非文本 3:1：$violations", violations.isEmpty())
    }

    @Test fun briefingBubbleBorderMeetsNonTextContrastInDarkTheme() {
        val violations = borderViolations(home, darkMq, "深色")
        assertTrue("简报气泡描边必须达到非文本 3:1：$violations", violations.isEmpty())
    }

    @Test fun revertingTheBubbleBorderAlphaIsCaught() {
        val old = mutate(
            home,
            ".border(1.dp, mq.line, RoundedCornerShape(CornerCard))",
            ".border(1.dp, mq.line.copy(alpha = if (mq.dark) 1f else 0.55f), RoundedCornerShape(CornerCard))",
        )
        assertTrue(
            "把简报气泡描边改回 alpha 0.55 必须判红（浅色）",
            borderViolations(old, lightMq, "浅色").isNotEmpty(),
        )
    }
}
