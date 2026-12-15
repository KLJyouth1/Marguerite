package app.marguerite.phone.ui

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

/**
 * 半档间距令牌契约（6dp / 10dp，2026-12-15 迁移）。
 *
 * 迁移口径：`Spacer(...)` / `Arrangement.spacedBy(...)` / `padding(...)` / `PaddingValues(...)`
 * 四个间距载体里，值为 6dp / 10dp 的裸 dp 全部换成 Theme.kt 的 `SpaceXsPlus` / `SpaceSmPlus` ——
 * 数值逐处不变、只换来源，视觉零变化。
 *
 * 本测试钉四件事：
 *  1. 两档新令牌的声明值与运行期 `Dp.value` 不许被改 —— 改值等于改视觉，编译照过；
 *  2. 界面引用的每个 `Space*` 令牌都必须在 Theme.kt 真的声明（含新增的两档）；
 *  3. 两档新令牌必须真的被界面引用 —— 只声明不迁移等于没做；
 *  4. 四个间距载体里不许再出现「Theme.kt 里有同值令牌却仍写裸 dp」的站点 ——
 *     有人把令牌换回 `6.dp` / `10.dp` 这类硬编码时本用例必须红（变异自证）。
 *     同值表从 Theme.kt 的 `val Space… = <N>.dp` 声明读出，因此以后新增档位会立刻纳入棘轮。
 *
 * 口径与 AppPaletteContractTest / MotionTokenContractTest / SpaceTokenContractTest 一致：
 * 只读源码文本、不构造颜色，因此本文件自身不会给 scripts/check-mobile-tokens.py 添裸值。
 */
class SpaceHalfStepTokenContractTest {
    private val repoRoot = File("../../").canonicalFile
    private val mainDir = File(repoRoot, "mobile/android/src/main/java/app/marguerite/phone")
    private val theme = File(mainDir, "ui/Theme.kt").readText()

    /** 迁移前各调用点的实测 dp 值；令牌只许换来源，不许改数值。 */
    private val spaceTokens = mapOf(
        "SpaceHairline" to 2,
        "SpaceXs" to 4,
        "SpaceXsPlus" to 6,
        "SpaceSm" to 8,
        "SpaceSmPlus" to 10,
        "SpaceMd" to 12,
        "SpaceLg" to 16,
        "SpaceXl" to 24,
        "SpaceXxl" to 32,
    )

    private fun declaredDp(name: String): Int? =
        Regex("(?m)^val\\s+$name\\s*=\\s*(\\d+)\\.dp\\s*$").find(theme)?.groupValues?.get(1)?.toInt()

    /** Theme.kt 里全部 `val Space… = <N>.dp` 声明（值 → 名字），棘轮用。 */
    private fun declaredSpaceTokens(): Map<Int, String> {
        val found = linkedMapOf<Int, String>()
        Regex("(?m)^val\\s+(Space[A-Za-z0-9_]*)\\s*=\\s*(\\d+)\\.dp\\s*$").findAll(theme).forEach { match ->
            val value = match.groupValues[2].toInt()
            if (!found.containsKey(value)) found[value] = match.groupValues[1]
        }
        return found
    }

    private fun sourceFiles(): List<File> =
        mainDir.walkTopDown().filter { it.isFile && it.extension == "kt" && it.name != "Theme.kt" }.toList()

    @Test fun halfStepTokensKeepMigratedValues() {
        assertEquals("SpaceXsPlus 的声明值被改动（迁移口径是只换来源、不改数值）", 6, declaredDp("SpaceXsPlus"))
        assertEquals("SpaceSmPlus 的声明值被改动（迁移口径是只换来源、不改数值）", 10, declaredDp("SpaceSmPlus"))
        spaceTokens.forEach { (name, dp) ->
            val declared = declaredDp(name)
            assertTrue("Theme.kt 缺少间距令牌 $name", declared != null)
            assertEquals("令牌 $name 的 dp 值被改动（迁移口径是只换来源、不改数值）", dp, declared)
        }
    }

    @Test fun halfStepTokenRuntimeValuesMatchDeclaration() {
        assertEquals("SpaceXsPlus 运行期值漂移", 6f, SpaceXsPlus.value, 0f)
        assertEquals("SpaceSmPlus 运行期值漂移", 10f, SpaceSmPlus.value, 0f)
        assertEquals("SpaceHairline 运行期值漂移", 2f, SpaceHairline.value, 0f)
        assertEquals("SpaceXs 运行期值漂移", 4f, SpaceXs.value, 0f)
        assertEquals("SpaceSm 运行期值漂移", 8f, SpaceSm.value, 0f)
        assertEquals("SpaceMd 运行期值漂移", 12f, SpaceMd.value, 0f)
        assertEquals("SpaceLg 运行期值漂移", 16f, SpaceLg.value, 0f)
        assertEquals("SpaceXl 运行期值漂移", 24f, SpaceXl.value, 0f)
        assertEquals("SpaceXxl 运行期值漂移", 32f, SpaceXxl.value, 0f)
    }

    @Test fun everyReferencedSpaceTokenIsDeclared() {
        // 排除成员访问（`Arrangement.SpaceBetween` 这类框架 API 不是我方令牌引用）；
        // 注释与字符串先置空，避免文案里的 "SpaceXxx" 被当成令牌引用。
        val reference = Regex("(?<![A-Za-z0-9_.])Space[A-Z][A-Za-z0-9_]*")
        val referenced = sourceFiles()
            .flatMap { file -> reference.findAll(codeOnly(file.readText())).map { it.value }.toList() }
            .toSet()
        assertTrue("main 下没有任何文件引用间距令牌 —— 迁移被整体回退了", referenced.isNotEmpty())
        referenced.forEach { name ->
            assertTrue("界面引用了 Theme.kt 中不存在的间距令牌 $name", declaredDp(name) != null)
        }
    }

    @Test fun halfStepTokensAreActuallyUsed() {
        val sources = sourceFiles().map { codeOnly(it.readText()) }
        listOf("SpaceXsPlus", "SpaceSmPlus").forEach { name ->
            val hits = sources.sumOf { source ->
                Regex("(?<![A-Za-z0-9_.])$name(?![A-Za-z0-9_])").findAll(source).count()
            }
            assertTrue("界面里没有任何一处引用 $name —— 6dp / 10dp 的迁移被整体回退了", hits > 0)
        }
    }

    @Test fun noBareSameValueDpLeftInSpacingCarriers() {
        val tokens = declaredSpaceTokens()
        assertTrue("Theme.kt 里读不到任何 Space 令牌声明 —— 棘轮失效", tokens.isNotEmpty())
        val offenders = mutableListOf<String>()
        sourceFiles().forEach { file ->
            val code = codeOnly(file.readText())
            val corners = callSpans(code, cornerNames)
            callSpans(code, carrierNames).forEach { span ->
                dpLiterals(code, span).forEach { (offset, value) ->
                    val insideCorner = corners.any { offset >= it.first && offset < it.second }
                    val token = tokens[value]
                    if (!insideCorner && token != null) {
                        offenders.add("${file.name}:${lineOf(code, offset)} 间距载体里仍是裸 $value.dp（应改用 $token）")
                    }
                }
            }
        }
        assertTrue("间距载体里仍有同值裸 dp：\n" + offenders.joinToString("\n"), offenders.isEmpty())
    }

    // ── 源码扫描辅助（与 scripts/check-mobile-tokens.py 同一套口径） ──────────

    private val carrierNames = listOf("Spacer", "spacedBy", "padding", "PaddingValues")
    private val cornerNames = listOf(
        "RoundedCornerShape", "AbsoluteRoundedCornerShape", "CutCornerShape", "CornerRadius",
    )

    /** 注释与字符串内容全部置空（行号与原文一致）。 */
    private fun codeOnly(source: String): String {
        val buf = source.toCharArray()
        fun blank(from: Int, to: Int) {
            for (k in from until minOf(to, buf.size)) if (buf[k] != '\n') buf[k] = ' '
        }
        var i = 0
        var state = 0 // 0 代码 / 1 行注释 / 2 块注释 / 3 字符串 / 4 字符 / 5 原始字符串
        while (i < buf.size) {
            val c = buf[i]
            when (state) {
                0 -> when {
                    source.startsWith("//", i) -> { blank(i, i + 2); i += 2; state = 1 }
                    source.startsWith("/*", i) -> { blank(i, i + 2); i += 2; state = 2 }
                    source.startsWith("\"\"\"", i) -> { blank(i, i + 3); i += 3; state = 5 }
                    c == '"' -> { buf[i] = ' '; i++; state = 3 }
                    c == '\'' -> { buf[i] = ' '; i++; state = 4 }
                    else -> i++
                }
                1 -> { if (c == '\n') state = 0 else blank(i, i + 1); i++ }
                2 -> if (source.startsWith("*/", i)) {
                    blank(i, i + 2); i += 2; state = 0
                } else {
                    blank(i, i + 1); i++
                }
                3, 4 -> {
                    val quote = if (state == 3) '"' else '\''
                    when {
                        c == '\\' -> { blank(i, i + 2); i += 2 }
                        c == quote -> { buf[i] = ' '; i++; state = 0 }
                        c == '\n' -> { state = 0; i++ }
                        else -> { blank(i, i + 1); i++ }
                    }
                }
                else -> if (source.startsWith("\"\"\"", i)) {
                    blank(i, i + 3); i += 3; state = 0
                } else {
                    blank(i, i + 1); i++
                }
            }
        }
        return String(buf)
    }

    private fun callEnd(code: String, openIndex: Int): Int {
        var depth = 0
        var i = openIndex
        while (i < code.length) {
            when (code[i]) {
                '(' -> depth++
                ')' -> { depth--; if (depth == 0) return i + 1 }
            }
            i++
        }
        return code.length
    }

    private fun callSpans(code: String, names: List<String>): List<Pair<Int, Int>> {
        val spans = mutableListOf<Pair<Int, Int>>()
        names.forEach { name ->
            Regex("(?<![A-Za-z0-9_])" + Regex.escape(name) + "\\s*\\(").findAll(code).forEach { match ->
                spans.add(match.range.first to callEnd(code, match.range.last))
            }
        }
        return spans
    }

    private fun dpLiterals(code: String, span: Pair<Int, Int>): List<Pair<Int, Int>> =
        Regex("(?<![A-Za-z0-9_.])(\\d+)\\.dp\\b")
            .findAll(code, span.first)
            .takeWhile { it.range.last < span.second }
            .map { it.range.first to it.groupValues[1].toInt() }
            .toList()

    private fun lineOf(code: String, offset: Int): Int = code.substring(0, offset).count { it == '\n' } + 1
}
