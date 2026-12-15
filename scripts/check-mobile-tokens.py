#!/usr/bin/env python3
"""手机端（mobile/android）设计令牌门禁 —— 把「色值/圆角/时长只许来自令牌」变成机械判据。

为什么存在
----------
手机端已有完整 Compose 设计体系：`ui/Theme.kt` 里 `Mq`（14 个色位）+ `darkMq`/`lightMq` +
`Shapes`（10/14/20/26/36dp）+ `MqType.typography`。但 `mobile/` 目录此前**没有任何
`scripts/check-*.py` 覆盖** —— 手机端的令牌改动没有任何机械保护：任何人都能在某个
Screen 里直接写 `Color(0xFF8A94AB)` 或 `RoundedCornerShape(18.dp)`，编译照过、
视觉照偏，而下一次「顺手修一下」会继续变差。本门禁就是补这个缺口。

判据（七条；1–5 与 7 全部机械可判、不设豁免，判据 6 带逐行显式豁免标记）
----------------------------------
1. 裸色值 —— `Color(...)` 构造调用（`Color(0xFF0B0E14)` / `Color(r, g, b)` / 全限定
   `androidx.compose.ui.graphics.Color(...)`）与 `#hex` 字面量（XML 资源、字符串里的
   颜色）**只许出现在 `Theme.kt` 的令牌定义区**。其余位置一律判红。
2. 裸 dp 圆角 —— `RoundedCornerShape(...)` 的实参里出现数值 `.dp` 字面量时，
   **只许出现在 `Shapes(...)` 定义调用内部**（`shapes = Shapes(extraSmall = RoundedCornerShape(10.dp), ...)`）。
   其余位置（`Modifier.clip(RoundedCornerShape(18.dp))`、`shape = RoundedCornerShape(16.dp)`）一律判红。
   `RoundedCornerShape(50)`（百分比，无 `.dp`）不在本判据范围内。
3. 命名色常量（2026-12-14 补的盲区）—— `Color.White` / `Color.Black` / `Color.Transparent`
   （含全限定 `androidx.compose.ui.graphics.Color.X`，以及 `Color.Black.copy(alpha = …)` 这类
   后续链式调用）**只许出现在 `Theme.kt` 的令牌区**。它们是具名常量，绕过了主题令牌：
   深色模式下不会跟着变（`AppChrome.kt` 的 `.background(Color.White)` 在暗色主题里仍是纯白），
   而判据 1 只认 `Color(...)` 构造、判不到这一类。其余位置一律判红。
4. 其余圆角写法（2026-12-14 补的盲区）—— `CutCornerShape(...)` / `AbsoluteRoundedCornerShape(...)` /
   `CornerRadius(...)` 的实参里出现数值 `.dp` 字面量时，**只许出现在 `Shapes(...)` 定义调用内部**，
   与判据 2 同构。判据 2 的正则只认 `RoundedCornerShape(`：切角写法根本没进视野，
   `AbsoluteRoundedCornerShape(` 因「前一个字符不是标识符」约束被整串漏掉（`RoundedCornerShape`
   前面紧挨着 `Absolute` 的 `e`），`CornerRadius(12.dp)`（`drawRoundRect` 的几何圆角，
   Compose 有 `CornerRadius(radius: Dp)` / `CornerRadius(x: Dp, y: Dp)` 重载）同样无人判。
   三者都是「圆角半径写死一个 dp」，与 `RoundedCornerShape(18.dp)` 是同一笔债，只许换一种写法就逃掉。
   实参里没有 `.dp` 字面量的（`CornerRadius(petalW / 2f)` 这类按画布尺寸算出的像素值、
   `RoundedCornerShape(50)` 百分比）不在本判据范围内。
5. 裸数值时长（2026-12-14 补的盲区）—— 动效规格构造 `tween(...)` / `spring(...)` /
   `snap(...)` / `keyframes(...)` 的实参里出现数值字面量（`tween(260)`、
   `tween(260, easing = LinearEasing)`、`spring(dampingRatio = 0.5f, stiffness = 300f)`），
   以及具名时长/物理实参 `durationMillis = 300` / `delayMillis = 100` / `stiffness = 300f` /
   `dampingRatio = 0.5f` 直接写数值时，**只许出现在 `Theme.kt` 的动效时长令牌区内**
   （顶层 `val Motion… = …` 声明的极大连续段）。其余位置一律判红。
   迁移前全仓 33 处（23 个档位、7 个文件）全部是这一笔债：改一个时长要全文搜数字，
   也没有任何机械保护能拦住「顺手把 260 改成 240」。命名常量与变量实参
   （`tween(SHIMMER_LOOP_MS)` / `tween(loopMs)` / `tween(MotionBase, delayMillis = delay)`）
   不在本判据范围内 —— 判的是写死的数值，不是所有时长。
   `repeatable` / `infiniteRepeatable` **不在**叶子规格名单里：它们的 `iterations = 3`
   是次数不是时长，误判只会让这道闸门被注释掉；包在里面的 `tween(2600)` 由本判据单独抓到。
6. 页面/容器级裸 dp 水平边距（2026-12-14 补的盲区）—— `padding(horizontal = <N>.dp)` 这种
   **只带 `horizontal` 一个实参**的 `padding(...)` 调用里出现数值 `.dp` 字面量时，一律判红。
   页面与容器的水平边距此前完全无机械保护：主页面（Today / 任务 / 记忆 / Mallow）已改成
   `padding(horizontal = SpaceLg)`，子路由却散落着 `padding(horizontal = 20.dp)`，
   同一条 gutter 在不同页面差 4dp，肉眼只在并排对比时才看得见，而判据 1–5 一条都判不到它。
   模式**刻意限定为这一个精确写法**：带 `vertical` 的组合写法
   （`padding(horizontal = 10.dp, vertical = 6.dp)`）绝大多数是组件内部的小间距
   （chip / 药丸 / 卡片内边距 / RowAction 行），判进去只会让这道闸门被注释掉。
   `PaddingValues(start = N.dp, end = N.dp)` 同样不在本判据范围内（写法不同，另属一笔债）。
   豁免：确实无法用任何间距令牌表达、且改动会破坏布局的写法，在**同一行或上一行**写
   `// token-allow: <理由>`（理由不能为空）即豁免该处 —— 逐行显式标记，不是 allowlist / baseline，
   且只对判据 6 生效，判据 1–5 一个字节都没放宽。
7. 间距载体里的同值裸 dp（2026-12-15 补的盲区）—— `Spacer(...)` / `Arrangement.spacedBy(...)` /
   `padding(...)` / `PaddingValues(...)` 四个**间距载体**的调用跨度内出现数值 `.dp` 字面量，
   且该数值在扫描根的 `Theme.kt` 里有**同值间距令牌**（顶层 `val Space… = <N>.dp`）时，一律判红。
   口径与 `mobile/android/src/test/java/app/marguerite/phone/ui/SpaceTokenContractTest.kt`
   的棘轮同构：载体跨度按括号配平、dp 字面量只认整数档位、落在圆角构造
   （`RoundedCornerShape` / `AbsoluteRoundedCornerShape` / `CutCornerShape` / `CornerRadius`）
   跨度内的 dp 不算间距站点、同一处偏移只报一次。
   **不同值**（扫描根 `Theme.kt` 里没有同值令牌）的裸 dp 不判红 —— 它们要视觉决策，不归本判据；
   载体之外的裸 dp（最近外层是 `size` / `MqCard` / `border` / `shadow` 这类尺寸与几何语义）同样不判红。
   令牌值**从扫描根的 `Theme.kt` 读出**、不写死数值：Theme.kt 没声明的档位本判据不触发。
   判据 7 **不认** `// token-allow:` 豁免标记（那只对判据 6 生效），也没有 baseline / allowlist。
   启用范围：仓库档（`python scripts/check-mobile-tokens.py`）与 `--root` 档一律启用；
   `--self-test` 只在判据 7 自己的两条用例上启用 —— 既有 13 条夹具写于判据 7 之前，
   其中 `positive-page-gutter-token` 的 `PaddingValues(bottom = 24.dp)` 本就带同值令牌，
   启用即变红，而本轮不得改动既有夹具。

「令牌定义区」怎么定（不许靠手感）
--------------------------------
`Theme.kt` 里**顶层** `val <Name> = Color(...)` 声明的极大连续段：段内允许空行与注释行，
遇到任何其它代码行即截断。当前文件即 `val Ink` … `val PaperTextFaint`。
推论（有意为之，不是漏洞）：`val darkMq = Mq(..., Color(0xFF1E3A8A), ...)`、
`darkColorScheme(primaryContainer = Color(0xFF1E3A8A), ...)` 里的内联色值**不在**定义区内，
必须判红 —— 它们是未命名的裸值，正是本门禁要抓的债。

判据 5 的「动效时长令牌区」是同一套「顶层声明极大连续段」口径的**只增不减**扩展：
声明形如 `val Motion<Name> = …`（**必须以 `Motion` 开头**，与 `Space*` / `Corner*` 同一命名纪律；
名字前缀约束让豁免面更窄 = 判据更紧）。与判据 1/2/3 的两处差异都是**收紧**而非放宽：
* 区域按**声明跨度**算而不是按行算：`val MotionFade = tween(\n    260,\n)` 的续行仍属同一条
  令牌声明，不因换行就被判成「令牌区之外」。
* **不是整文件豁免**：Theme.kt 里既不在令牌段、也不在上述声明跨度内的地方（例如某个普通函数体）
  出现 `tween(260)` 照样判红（见夹具 `negative-duration-in-theme-outside-zone`）。

判据 3 的「令牌区」是判据 1/2 那套区域的**只增不减**扩展，两侧互不干扰：
* 令牌声明 = `val <Name> = Color(...)` **或** 别名声明 `val <Name> = Color.White|Black|Transparent`
  （`TOKEN_DECL_RE` 保持原样供判据 1/2 使用，`NAMED_TOKEN_DECL_RE` 额外认别名声明），
  别名声明因此落在极大连续令牌段内、不被判红 —— 固定极值色（纯白/纯黑/全透明）就该先在
  Theme.kt 起个名字，界面再引用名字。
* 另加「令牌装配调用」：`Theme.kt` 里的 `Mq(...)` / `darkColorScheme(...)` / `lightColorScheme(...)`
  调用跨度内允许命名色常量（与判据 2 里 `Shapes(...)` 跨度的做法同构）。Theme.kt 既有的
  `val lightMq = Mq(..., Color.White, ...)` 与 `onTertiary = Color.White` 落在这里。
* **不是整文件豁免**：Theme.kt 里既不在令牌段、也不在上述装配调用内的地方（例如某个普通函数体）
  出现命名色常量，照样判红（见夹具 `negative-named-color-in-theme-outside-zone`）。

不做的事
--------
不设 baseline、不设 allowlist、不设「先红后绿」的宽限：现有裸值如实报红并列出位置。
判据只许收紧；本脚本不修改任何 Kotlin 源码。
判据 6 的 `// token-allow: <理由>` 是**逐行显式标记**（每处都要写清理由），不是 allowlist / baseline，
也不对判据 1–5 生效 —— 那五条仍然零豁免。
判据 7 同样零豁免：它只判「有同值令牌却仍写裸 dp」这一笔债，无同值令牌的裸 dp 不在范围内。

取证口径
--------
* 扫描面：`mobile/android/src` 下全部 `.kt` / `.kts` / `.xml`（当前即全部文件），含 `src/test`。
* 注释先剥离（Kotlin 行注释 `//`、块注释 `/* */`、三引号原始字符串、XML `<!-- -->`），行号与原文一致；
  注释里的 `#f5a524` 不算裸值（判的是代码，不是注释）。
* `Color(` / `RoundedCornerShape(` / `Shapes(` 一律带「前一个字符不是标识符」约束：
  `statusColor(` / `trustColor(` / `healthColor(` / `SolidColor(` 都不是裸色值。
* 命名色常量在 `code` 视图上判（注释与字符串已置空），同样带「前一个字符不是标识符」约束：
  `Color.White` / `Color . White` / `androidx.compose.ui.graphics.Color.White` 命中，
  `PaperColor.White` 这类自定义对象属性不误判；`Color.Black.copy(alpha = …)` 命中的是 `Color.Black` 那一处。
* 圆角判据在「字符串已剥离」的视图上做括号配平，字符串里的括号不会污染配平。
* 判据 4 的三个构造名同样带「前一个字符不是标识符」约束：`CornerRadius(` 命中，
  `cornerRadius = CornerRadius(` 的命名实参命中的是构造调用那一处，`petalCornerRadius(` 不误判。
* 判据 3 的装配调用跨度（`Mq(` / `darkColorScheme(` / `lightColorScheme(`）同样在 `code` 视图上配平，
  且**只在 `Theme.kt` 内生效** —— 别的文件里写 `Mq(..., Color.White, ...)` 照样判红。
* 判据 5 在 `code` 视图上判（字符串里的 `tween(260)` 文本不算代码），叶子规格构造的实参跨度用括号配平；
  数值字面量认整数 / 小数 / 下划线分节 / 十六进制（`260` / `0.5f` / `2_600` / `0x104`），
  且带「前一个字符不是标识符」约束：`Motion260` 这类名字里的数字不误判。
  具名时长实参（`durationMillis = 300`）落在某个叶子规格跨度内时**不重复报** —— 同一条债只报一次。
* 判据 6 在 `code` 视图上判（注释与字符串里的 `padding(horizontal = 20.dp)` 不算代码）。
  豁免标记 `// token-allow: <理由>` 只认**注释里**的那一处：`code` 与 `literal` 两个视图在同一段
  偏移上都被置空，才说明这段文字是注释（字符串内容在 `literal` 视图里原样保留），
  所以把标记写进字符串字面量骗不到豁免。
* 判据 7 在 `code` 视图上判（注释与字符串里的 `Spacer(Modifier.height(6.dp))` 不算代码），
  载体跨度用括号配平；同值令牌表取自扫描面内全部 `Theme.kt` 的顶层 `val Space… = <N>.dp` 声明
  （名字必须以 `Space` 开头、数值只认整数；`code` 视图上判，注释掉的声明不算）。
* 判据 7 与判据 6 相互独立：`padding(horizontal = 16.dp)` 这类站点在迁移前会被两条判据同时报出，
  换成令牌后两条都不再命中；判据 7 不复用判据 6 的豁免标记。

用法
----
  python scripts/check-mobile-tokens.py                # 仓库档（扫描 mobile/android/src 全量；判红即如实列出位置）
  python scripts/check-mobile-tokens.py --root <目录>  # 换扫描根（夹具自证用）
  python scripts/check-mobile-tokens.py --self-test    # 夹具自证：正例绿 / 负例红，两侧读数
退出码：0 通过 / 1 判红 / 2 仪器或参数错误（扫描面为 0、找不到 Theme.kt）。
"""
from __future__ import annotations

import argparse
import bisect
import re
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent
SCAN_REL = Path("mobile") / "android" / "src"
FIXTURES = HERE / "fixtures" / "mobile-tokens"
SOURCE_SUFFIXES = {".kt", ".kts", ".xml"}
THEME_NAME = "Theme.kt"

# 顶层令牌声明：`val Ink = Color(0xFF0B0E14)`（允许 private/internal/public 前缀）。
TOKEN_DECL_RE = re.compile(
    r"^(?:(?:private|internal|public)\s+)?val\s+[A-Za-z_][A-Za-z0-9_]*\s*=\s*Color\s*\("
)
# 命名色常量：`Color.White` / `Color.Black` / `Color.Transparent`（含全限定写法）。
# 前一个字符不能是标识符字符：`PaperColor.White` 这类自定义对象属性不误判。
NAMED_COLOR_RE = re.compile(
    r"(?<![A-Za-z0-9_])Color\s*\.\s*(?:White|Black|Transparent)\b"
)
# 别名令牌声明：`val PureWhite = Color.White`（允许 private/internal/public 前缀与全限定）。
ALIAS_TOKEN_DECL_RE = re.compile(
    r"^(?:(?:private|internal|public)\s+)?val\s+[A-Za-z_][A-Za-z0-9_]*\s*=\s*"
    r"(?:androidx\.compose\.ui\.graphics\.)?Color\s*\.\s*(?:White|Black|Transparent)\b"
)
# 判据 3 的令牌声明：`Color(...)` 构造声明 ∪ 别名声明（TOKEN_DECL_RE 本身保持原样，
# 判据 1/2 的区域因此一个字节都没变 —— 只许收紧，不许放宽）。
NAMED_TOKEN_DECL_RE = re.compile(
    r"^(?:(?:private|internal|public)\s+)?val\s+[A-Za-z_][A-Za-z0-9_]*\s*=\s*"
    r"(?:Color\s*\(|(?:androidx\.compose\.ui\.graphics\.)?Color\s*\.\s*(?:White|Black|Transparent)\b)"
)
# Theme.kt 的令牌装配调用：命名色常量只许出现在这些跨度的实参里。
THEME_WIRING_RE = re.compile(r"(?<![A-Za-z0-9_])(?:Mq|darkColorScheme|lightColorScheme)\s*\(")
# 前一个字符不是标识符字符：`statusColor(` / `SolidColor(` / `mqColor(` 都不算裸色值。
COLOR_CALL_RE = re.compile(r"(?<![A-Za-z0-9_])Color\s*\(")
HEX_RE = re.compile(r"#(?:[0-9A-Fa-f]{8}|[0-9A-Fa-f]{6}|[0-9A-Fa-f]{4}|[0-9A-Fa-f]{3})(?![0-9A-Fa-f])")
ROUNDED_RE = re.compile(r"(?<![A-Za-z0-9_])RoundedCornerShape\s*\(")
# 判据 4：其余圆角写法。`AbsoluteRoundedCornerShape` 整串写出（不是 `RoundedCornerShape` 的子串匹配），
# 否则判据 2 的负向 lookbehind 会把它漏掉；`CutCornerShape` 与 `CornerRadius` 判据 2 根本不认识。
OTHER_CORNER_RE = re.compile(
    r"(?<![A-Za-z0-9_])(?:CutCornerShape|AbsoluteRoundedCornerShape|CornerRadius)\s*\("
)
SHAPES_RE = re.compile(r"(?<![A-Za-z0-9_])Shapes\s*\(")
DP_LITERAL_RE = re.compile(r"(?<![A-Za-z0-9_.])\d+(?:\.\d+)?\.dp\b")

# 判据 5：动效时长。叶子规格构造（`repeatable` / `infiniteRepeatable` 刻意不在内：它们的
# `iterations = 3` 是次数不是时长，误判只会让这道闸门被注释掉）。
MOTION_SPEC_RE = re.compile(r"(?<![A-Za-z0-9_])(?:tween|spring|snap|keyframes)\s*\(")
# 动效时长令牌声明：`val MotionFast = 160` / `val MotionFade = tween(260)`。
# 名字必须以 `Motion` 开头 —— 与 `Space*` / `Corner*` 同一命名纪律；前缀约束让豁免面更窄 = 判据更紧。
MOTION_TOKEN_DECL_RE = re.compile(
    r"^(?:(?:private|internal|public)\s+)?val\s+Motion[A-Za-z0-9_]*\s*=",
    re.MULTILINE,
)
# 数值字面量：整数 / 小数 / 下划线分节 / 十六进制（`260` / `0.5f` / `2_600` / `0x104`）。
# 前一个字符不能是标识符字符或小数点：`Motion260` 这类名字里的数字不算裸值。
NUMERIC_LITERAL_RE = re.compile(
    r"(?<![A-Za-z0-9_.])(?:0[xX][0-9A-Fa-f][0-9A-Fa-f_]*|\d[\d_]*(?:\.\d[\d_]*)?)[fFlLuU]*(?![A-Za-z0-9_])"
)
# 具名时长/物理实参：`durationMillis = 300` / `delayMillis = 100` / `stiffness = 300f` / `dampingRatio = 0.5f`。
NAMED_DURATION_ARG_RE = re.compile(
    r"(?<![A-Za-z0-9_])(?:durationMillis|delayMillis|stiffness|dampingRatio)\s*=\s*"
    r"(?P<value>(?:0[xX][0-9A-Fa-f][0-9A-Fa-f_]*|\d[\d_]*(?:\.\d[\d_]*)?)[fFlLuU]*)(?![A-Za-z0-9_])"
)

# 判据 6：页面/容器级裸 dp 水平边距。刻意限定为「padding(horizontal = <N>.dp)」这一个精确写法
# （`padding(` 与 `horizontal` 之间允许空白/换行，实参只此一个）。带 vertical 的组合写法与
# `PaddingValues(start = …, end = …)` 都不在范围内 —— 判据过宽只会让这道闸门被注释掉。
PAGE_GUTTER_RE = re.compile(
    r"(?<![A-Za-z0-9_])padding\s*\(\s*horizontal\s*=\s*(?P<value>\d+(?:\.\d+)?)\s*\.dp\s*\)"
)
# 判据 6 的逐行显式豁免标记：`// token-allow: <理由>`（理由不能为空）。
ALLOW_MARKER_RE = re.compile(r"//\s*token-allow\s*:\s*(?P<reason>\S.*)")

# 判据 7：四个间距载体（与 SpaceTokenContractTest 的 carrierNames 同名同口径）。
SPACING_CARRIER_RE = re.compile(r"(?<![A-Za-z0-9_])(?:Spacer|spacedBy|padding|PaddingValues)\s*\(")
# 判据 7 的同值令牌声明：Theme.kt 顶层 `val Space… = <N>.dp`（名字必须以 Space 开头）。
SPACE_TOKEN_DECL_RE = re.compile(
    r"^(?:(?:private|internal|public)\s+)?val\s+(Space[A-Za-z0-9_]*)\s*=\s*(\d+)\s*\.dp\s*$",
    re.MULTILINE,
)
# 判据 7 的 dp 字面量：只认整数档位（与 SpaceTokenContractTest 的 `(\d+)\.dp` 同口径）。
SPACING_DP_RE = re.compile(r"(?<![A-Za-z0-9_.])(\d+)\.dp\b")


def _reconfigure() -> None:
    """Windows 控制台是 cp936：不重配置，中文重定向到文件会按 GBK 落盘变乱码。"""
    for stream in (sys.stdout, sys.stderr):
        if hasattr(stream, "reconfigure"):
            stream.reconfigure(encoding="utf-8", errors="replace")


# --------------------------------------------------------------------------- 掩码

def _blank(buf: list[str], start: int, end: int) -> None:
    for index in range(start, min(end, len(buf))):
        if buf[index] != "\n":
            buf[index] = " "


def mask_kotlin(text: str) -> tuple[str, str]:
    """返回 (code, literal) 两个等长视图，行号与原文一致。

    code    ：注释与字符串内容（含引号）全部置空 —— 用于 `Color(` / 圆角 / 括号配平；
    literal ：只置空注释，字符串原样保留 —— 用于 `#hex`（XML/字符串里的颜色要抓）。
    """
    code = list(text)
    literal = list(text)
    length = len(text)
    index = 0
    state = "normal"
    while index < length:
        char = text[index]
        if state == "normal":
            if text.startswith("//", index):
                _blank(code, index, index + 2)
                _blank(literal, index, index + 2)
                state = "line"
                index += 2
                continue
            if text.startswith("/*", index):
                _blank(code, index, index + 2)
                _blank(literal, index, index + 2)
                state = "block"
                index += 2
                continue
            if text.startswith('"""', index):
                _blank(code, index, index + 3)
                state = "raw"
                index += 3
                continue
            if char == '"':
                code[index] = " "
                state = "string"
                index += 1
                continue
            if char == "'":
                code[index] = " "
                state = "char"
                index += 1
                continue
            index += 1
        elif state == "line":
            if char == "\n":
                state = "normal"
            else:
                _blank(code, index, index + 1)
                _blank(literal, index, index + 1)
            index += 1
        elif state == "block":
            if text.startswith("*/", index):
                _blank(code, index, index + 2)
                _blank(literal, index, index + 2)
                state = "normal"
                index += 2
                continue
            _blank(code, index, index + 1)
            _blank(literal, index, index + 1)
            index += 1
        elif state in {"string", "char"}:
            quote = '"' if state == "string" else "'"
            if char == "\\":
                _blank(code, index, index + 2)
                index += 2
                continue
            if char == quote:
                code[index] = " "
                state = "normal"
                index += 1
                continue
            if char == "\n":
                # 未闭合字面量：按行恢复，避免把后半文件静默吞掉。
                state = "normal"
                index += 1
                continue
            _blank(code, index, index + 1)
            index += 1
        else:  # raw string
            if text.startswith('"""', index):
                _blank(code, index, index + 3)
                state = "normal"
                index += 3
                continue
            _blank(code, index, index + 1)
            index += 1
    return "".join(code), "".join(literal)


XML_COMMENT_RE = re.compile(r"<!--.*?-->", re.S)


def mask_xml(text: str) -> tuple[str, str]:
    code = list(text)
    literal = list(text)
    for match in XML_COMMENT_RE.finditer(text):
        _blank(code, match.start(), match.end())
        _blank(literal, match.start(), match.end())
    return "".join(code), "".join(literal)


def mask(text: str, suffix: str) -> tuple[str, str]:
    return mask_xml(text) if suffix == ".xml" else mask_kotlin(text)


# --------------------------------------------------------------------------- 判据

def line_mapper(text: str):
    newlines = [index for index, char in enumerate(text) if char == "\n"]
    return lambda offset: bisect.bisect_right(newlines, offset) + 1


def call_end(code: str, open_index: int) -> int:
    """`code[open_index] == "("` 时返回配平 `)` 之后的下标；配不平返回 len(code)。"""
    depth = 0
    for index in range(open_index, len(code)):
        char = code[index]
        if char == "(":
            depth += 1
        elif char == ")":
            depth -= 1
            if depth == 0:
                return index + 1
    return len(code)


def _declaration_regions(code: str, decl_re: re.Pattern[str]) -> list[tuple[int, int]]:
    """顶层声明的极大连续段（1-based 行号闭区间）：段内只允许空行/注释行。"""
    lines = code.split("\n")
    declarations = [index + 1 for index, line in enumerate(lines) if decl_re.match(line)]
    if not declarations:
        return []
    regions: list[tuple[int, int]] = []
    start = previous = declarations[0]
    for line in declarations[1:]:
        # 段内只允许空行/注释行（注释在 code 视图里已被置空）。
        if all(not lines[index - 1].strip() for index in range(previous + 1, line)):
            previous = line
            continue
        regions.append((start, previous))
        start = previous = line
    regions.append((start, previous))
    return regions


def token_regions(code: str) -> list[tuple[int, int]]:
    """Theme.kt 里顶层 `val X = Color(...)` 声明的极大连续段（判据 1/2 用，口径不变）。"""
    return _declaration_regions(code, TOKEN_DECL_RE)


def named_token_regions(code: str) -> list[tuple[int, int]]:
    """判据 3 的令牌区：`val X = Color(...)` 声明与别名声明 `val X = Color.White` 同属令牌声明。"""
    return _declaration_regions(code, NAMED_TOKEN_DECL_RE)


def _declaration_end(code: str, offset: int) -> int:
    """声明跨度的终点下标：括号配平后第一个 depth==0 的换行（多行声明的续行算同一条声明）。"""
    depth = 0
    for index in range(offset, len(code)):
        char = code[index]
        if char in "([{":
            depth += 1
        elif char in ")]}":
            depth -= 1
        elif char == "\n" and depth <= 0:
            return index
    return len(code)


def motion_token_spans(code: str) -> list[tuple[int, int]]:
    """判据 5 的令牌区：顶层 `val Motion… = …` 声明跨度的极大连续段（offset 闭开区间）。

    与判据 1/2/3 的行区间口径同构（段内只许空行/注释），差异只在按**跨度**而非行算：
    `val MotionFade = tween(\\n    260,\\n)` 的续行仍属同一条令牌声明。
    """
    declarations = [
        (match.start(), _declaration_end(code, match.end()))
        for match in MOTION_TOKEN_DECL_RE.finditer(code)
    ]
    if not declarations:
        return []
    spans: list[tuple[int, int]] = []
    start, end = declarations[0]
    for next_start, next_end in declarations[1:]:
        # 段内只允许空行（注释在 code 视图里已被置空）。
        if all(not line.strip() for line in code[end:next_start].split("\n")):
            end = next_end
            continue
        spans.append((start, end))
        start, end = next_start, next_end
    spans.append((start, end))
    return spans


def motion_token_declaration_count(code: str) -> int:
    """Theme.kt 里顶层 `val Motion… = …` 声明条数（读数用）。"""
    return len(MOTION_TOKEN_DECL_RE.findall(code))


def token_declaration_count(code: str, regions: list[tuple[int, int]]) -> int:
    """落在令牌定义区内的顶层声明条数（读数用；不是区域行数）。"""
    lines = code.split("\n")
    return sum(
        1
        for index, line in enumerate(lines)
        if TOKEN_DECL_RE.match(line)
        and any(start <= index + 1 <= end for start, end in regions)
    )


def alias_declaration_count(code: str, regions: list[tuple[int, int]]) -> int:
    """落在判据 3 令牌区内的别名声明条数（`val X = Color.White|Black|Transparent`）。"""
    lines = code.split("\n")
    return sum(
        1
        for index, line in enumerate(lines)
        if ALIAS_TOKEN_DECL_RE.match(line)
        and any(start <= index + 1 <= end for start, end in regions)
    )


def shapes_spans(code: str) -> list[tuple[int, int]]:
    spans: list[tuple[int, int]] = []
    for match in SHAPES_RE.finditer(code):
        open_index = code.find("(", match.start())
        if open_index < 0:
            continue
        spans.append((match.start(), call_end(code, open_index)))
    return spans


def theme_wiring_spans(code: str) -> list[tuple[int, int]]:
    """Theme.kt 里的令牌装配调用跨度：`Mq(...)` / `darkColorScheme(...)` / `lightColorScheme(...)`。"""
    spans: list[tuple[int, int]] = []
    for match in THEME_WIRING_RE.finditer(code):
        open_index = code.find("(", match.start())
        if open_index < 0:
            continue
        spans.append((match.start(), call_end(code, open_index)))
    return spans


def in_spans(offset: int, spans: list[tuple[int, int]]) -> bool:
    return any(start <= offset < end for start, end in spans)


def spacing_carrier_spans(code: str) -> list[tuple[int, int]]:
    """判据 7 的四个间距载体调用跨度（括号配平，与 SpaceTokenContractTest 同口径）。"""
    spans: list[tuple[int, int]] = []
    for match in SPACING_CARRIER_RE.finditer(code):
        open_index = code.find("(", match.start())
        if open_index < 0:
            continue
        spans.append((match.start(), call_end(code, open_index)))
    return spans


def corner_call_spans(code: str) -> list[tuple[int, int]]:
    """判据 7 的排除区：圆角构造跨度（判据 2 的 RoundedCornerShape + 判据 4 的其余三种）。"""
    spans: list[tuple[int, int]] = []
    for pattern in (ROUNDED_RE, OTHER_CORNER_RE):
        for match in pattern.finditer(code):
            open_index = code.find("(", match.start())
            if open_index < 0:
                continue
            spans.append((match.start(), call_end(code, open_index)))
    return spans


def space_token_values(files: list[Path]) -> dict[int, str]:
    """扫描面内 Theme.kt 顶层 `val Space… = <N>.dp` 声明 → {数值: 令牌名}（判据 7 的同值表）。"""
    values: dict[int, str] = {}
    for path in files:
        if path.name != THEME_NAME:
            continue
        code, _ = mask(path.read_text(encoding="utf-8-sig", errors="replace"), path.suffix.lower())
        for name, raw in SPACE_TOKEN_DECL_RE.findall(code):
            values.setdefault(int(raw), name)
    return values


def allow_marker_lines(text: str, code: str, literal: str, line_of) -> dict[int, str]:
    """判据 6 的豁免标记所在行 → 理由（只认**注释里**的标记）。

    一段文字在 `code` 与 `literal` 两个视图上都被置空，才说明它是注释：
    字符串内容在 `literal` 视图里原样保留，所以把 `// token-allow: …` 写进字符串字面量骗不到豁免。
    """
    marks: dict[int, str] = {}
    for match in ALLOW_MARKER_RE.finditer(text):
        span = slice(match.start(), match.end())
        if code[span].strip() or literal[span].strip():
            continue  # 出现在字符串字面量里，不是注释 → 不算豁免
        reason = match.group("reason").strip()
        if not reason:
            continue  # 理由为空 = 没写理由，不豁免
        marks.setdefault(line_of(match.start()), reason)
    return marks


def scan_file(path: Path, root: Path, space_tokens: dict[int, str] | None = None) -> tuple[list[dict], dict[str, int]]:
    relative = path.relative_to(root).as_posix()
    text = path.read_text(encoding="utf-8-sig", errors="replace")
    code, literal = mask(text, path.suffix.lower())
    line_of = line_mapper(text)
    source_lines = text.split("\n")
    is_theme = path.name == THEME_NAME
    regions = token_regions(code) if is_theme else []
    named_regions = named_token_regions(code) if is_theme else []
    wiring_spans = theme_wiring_spans(code) if is_theme else []
    motion_spans = motion_token_spans(code) if is_theme else []
    shape_spans = shapes_spans(code)

    def snippet(line: int) -> str:
        raw = source_lines[line - 1] if 0 < line <= len(source_lines) else ""
        return re.sub(r"\s+", " ", raw.strip())[:140]

    findings: list[dict] = []
    stats = {"token_decls": 0, "token_region_color": 0, "shapes_dp_corner": 0,
             "alias_decls": 0, "token_region_named_color": 0,
             "motion_token_decls": 0, "token_region_duration": 0,
             "page_gutter_allowed": 0}
    allow_lines = allow_marker_lines(text, code, literal, line_of)

    for match in COLOR_CALL_RE.finditer(code):
        line = line_of(match.start())
        if is_theme and any(start <= line <= end for start, end in regions):
            stats["token_region_color"] += 1
            continue
        findings.append({"file": relative, "line": line, "kind": "bare-color",
                         "detail": "Color(...) 构造", "snippet": snippet(line)})

    for match in HEX_RE.finditer(literal):
        line = line_of(match.start())
        if is_theme and any(start <= line <= end for start, end in regions):
            stats["token_region_color"] += 1
            continue
        findings.append({"file": relative, "line": line, "kind": "bare-color",
                         "detail": f"#hex {match.group()}", "snippet": snippet(line)})

    for match in NAMED_COLOR_RE.finditer(code):
        line = line_of(match.start())
        if is_theme and (
            any(start <= line <= end for start, end in named_regions)
            or in_spans(match.start(), wiring_spans)
        ):
            stats["token_region_named_color"] += 1
            continue
        findings.append({"file": relative, "line": line, "kind": "bare-named-color",
                         "detail": f"{re.sub(r'\s+', '', match.group())} 命名色常量",
                         "snippet": snippet(line)})

    for match in ROUNDED_RE.finditer(code):
        open_index = code.find("(", match.start())
        if open_index < 0:
            continue
        end = call_end(code, open_index)
        arguments = code[open_index + 1:max(open_index + 1, end - 1)]
        if not DP_LITERAL_RE.search(arguments):
            continue  # 百分比/无字面量圆角不在本判据内
        line = line_of(match.start())
        if in_spans(match.start(), shape_spans):
            stats["shapes_dp_corner"] += 1
            continue
        findings.append({"file": relative, "line": line, "kind": "bare-dp-corner",
                         "detail": "RoundedCornerShape(N.dp)", "snippet": snippet(line)})

    # 判据 4：其余圆角写法（CutCornerShape / AbsoluteRoundedCornerShape / CornerRadius）。
    # 与判据 2 同构：实参里有 .dp 字面量才算；Shapes(...) 定义跨度内豁免。
    for match in OTHER_CORNER_RE.finditer(code):
        open_index = code.find("(", match.start())
        if open_index < 0:
            continue
        end = call_end(code, open_index)
        arguments = code[open_index + 1:max(open_index + 1, end - 1)]
        if not DP_LITERAL_RE.search(arguments):
            continue  # 按画布尺寸算出的像素圆角 / 无字面量不在本判据内
        line = line_of(match.start())
        if in_spans(match.start(), shape_spans):
            stats["shapes_dp_corner"] += 1
            continue
        constructor = re.sub(r"\s+", "", code[match.start():open_index])
        findings.append({"file": relative, "line": line, "kind": "bare-dp-corner",
                         "detail": f"{constructor}(N.dp)", "snippet": snippet(line)})

    # 判据 5：裸数值时长。叶子规格构造的实参里出现数值字面量即判红；
    # 具名时长/物理实参（durationMillis = 300 等）落在叶子规格跨度内时已由上面覆盖，不重复报。
    leaf_spans: list[tuple[int, int]] = []
    for match in MOTION_SPEC_RE.finditer(code):
        open_index = code.find("(", match.start())
        if open_index < 0:
            continue
        end = call_end(code, open_index)
        leaf_spans.append((match.start(), end))
        arguments = code[open_index + 1:max(open_index + 1, end - 1)]
        numeric = NUMERIC_LITERAL_RE.search(arguments)
        if not numeric:
            continue  # 引用令牌名 / 命名常量 / 变量实参不在本判据内
        line = line_of(match.start())
        if in_spans(match.start(), motion_spans):
            stats["token_region_duration"] += 1
            continue
        constructor = re.sub(r"\s+", "", code[match.start():open_index])
        findings.append({"file": relative, "line": line, "kind": "bare-duration",
                         "detail": f"{constructor}({numeric.group()}) 裸数值时长",
                         "snippet": snippet(line)})

    for match in NAMED_DURATION_ARG_RE.finditer(code):
        if in_spans(match.start(), leaf_spans):
            continue  # 已在叶子规格跨度内报过，同一条债只报一次
        line = line_of(match.start())
        if in_spans(match.start(), motion_spans):
            stats["token_region_duration"] += 1
            continue
        findings.append({"file": relative, "line": line, "kind": "bare-duration",
                         "detail": f"{re.sub(r'\s+', '', match.group().split('=')[0])} = {match.group('value')} 裸数值时长",
                         "snippet": snippet(line)})

    # 判据 6：页面/容器级裸 dp 水平边距（精确模式：padding 调用只有 horizontal 一个实参）。
    for match in PAGE_GUTTER_RE.finditer(code):
        line = line_of(match.start())
        if allow_lines.get(line) or allow_lines.get(line - 1):
            stats["page_gutter_allowed"] += 1
            continue
        findings.append({"file": relative, "line": line, "kind": "bare-dp-page-gutter",
                         "detail": f"padding(horizontal = {match.group('value')}.dp) 裸 dp 页面级水平边距",
                         "snippet": snippet(line)})

    # 判据 7：间距载体里的同值裸 dp（有同值 Space 令牌却仍写裸 dp）。
    # 载体跨度内、圆角跨度外的整数 dp 字面量；同值表为空（本判据未启用）时整段跳过。
    if space_tokens:
        corners = corner_call_spans(code)
        seen_offsets: set[int] = set()
        for start, end in spacing_carrier_spans(code):
            for match in SPACING_DP_RE.finditer(code, start):
                if match.end() - 1 >= end:
                    break
                offset = match.start()
                if offset in seen_offsets:
                    continue
                seen_offsets.add(offset)
                token = space_tokens.get(int(match.group(1)))
                if token is None:
                    continue  # 无同值令牌：需视觉决策，不归本判据
                if in_spans(offset, corners):
                    continue  # 圆角跨度内的 dp 由判据 2/4 管
                line = line_of(offset)
                findings.append({"file": relative, "line": line, "kind": "bare-dp-same-value-spacing",
                                 "detail": f"{match.group(1)}.dp 间距载体裸 dp（有同值令牌 {token}）",
                                 "snippet": snippet(line)})

    stats["token_decls"] = token_declaration_count(code, regions)
    stats["alias_decls"] = alias_declaration_count(code, named_regions)
    stats["motion_token_decls"] = motion_token_declaration_count(code) if is_theme else 0
    return findings, stats


def scan_root(root: Path, spacing_gate: bool = False) -> tuple[list[dict], dict]:
    scan_dir = root / SCAN_REL
    if not scan_dir.is_dir():
        return [], {"error": f"扫描目录不存在：{scan_dir.as_posix()}"}
    files = sorted(
        path for path in scan_dir.rglob("*")
        if path.is_file() and path.suffix.lower() in SOURCE_SUFFIXES
    )
    if not files:
        return [], {"error": f"扫描面为 0：{scan_dir.as_posix()} 下没有 {sorted(SOURCE_SUFFIXES)} 源文件"}
    if not any(path.name == THEME_NAME for path in files):
        return [], {"error": f"找不到 {THEME_NAME}：令牌定义区无处判定，无法给出可信读数"}
    findings: list[dict] = []
    per_file: dict[str, dict[str, int]] = {}
    totals = {"token_decls": 0, "token_region_color": 0, "shapes_dp_corner": 0,
              "alias_decls": 0, "token_region_named_color": 0,
              "motion_token_decls": 0, "token_region_duration": 0,
              "page_gutter_allowed": 0}
    space_tokens = space_token_values(files) if spacing_gate else {}
    for path in files:
        found, stats = scan_file(path, root, space_tokens)
        findings.extend(found)
        for key, value in stats.items():
            totals[key] += value
        if found:
            counts = {"bare-color": 0, "bare-dp-corner": 0, "bare-named-color": 0,
                      "bare-duration": 0, "bare-dp-page-gutter": 0,
                      "bare-dp-same-value-spacing": 0}
            for item in found:
                counts[item["kind"]] += 1
            per_file[path.relative_to(root).as_posix()] = counts
    findings.sort(key=lambda item: (item["file"], item["line"], item["kind"], item["detail"]))
    return findings, {"files": len(files), "per_file": per_file, "totals": totals,
                      "space_token_decls": len(space_tokens)}


# --------------------------------------------------------------------------- 主流程

def run(root: Path, quiet: bool = False) -> int:
    findings, info = scan_root(root, spacing_gate=True)
    if "error" in info:
        print(f"[FAIL] {info['error']}")
        print("MOBILE_TOKENS files=0 bare_color=0 bare_dp_corner=0 named_color=0 bare_duration=0 "
              "bare_page_gutter=0 total=0")
        print("check-mobile-tokens: ERROR (instrument)")
        return 2

    color_hits = sum(1 for item in findings if item["kind"] == "bare-color")
    corner_hits = sum(1 for item in findings if item["kind"] == "bare-dp-corner")
    named_hits = sum(1 for item in findings if item["kind"] == "bare-named-color")
    duration_hits = sum(1 for item in findings if item["kind"] == "bare-duration")
    gutter_hits = sum(1 for item in findings if item["kind"] == "bare-dp-page-gutter")
    same_value_hits = sum(1 for item in findings if item["kind"] == "bare-dp-same-value-spacing")
    if not quiet:
        print(f"SCANNED={info['files']}")
        for item in findings:
            print(f"{item['file']}:{item['line']} / {item['kind']} / {item['detail']} / {item['snippet']}")
        for name in sorted(info["per_file"]):
            counts = info["per_file"][name]
            print(
                f"FILE {name} bare_color={counts['bare-color']} "
                f"bare_dp_corner={counts['bare-dp-corner']} named_color={counts['bare-named-color']} "
                f"bare_duration={counts['bare-duration']} "
                f"bare_page_gutter={counts['bare-dp-page-gutter']} "
                f"bare_same_value_spacing={counts['bare-dp-same-value-spacing']}"
            )
    totals = info["totals"]
    print(
        f"MOBILE_TOKENS files={info['files']} bare_color={color_hits} "
        f"bare_dp_corner={corner_hits} named_color={named_hits} "
        f"bare_duration={duration_hits} bare_page_gutter={gutter_hits} "
        f"bare_same_value_spacing={same_value_hits} total={len(findings)} "
        f"token_decls={totals['token_decls']} alias_decls={totals['alias_decls']} "
        f"shapes_dp_corner={totals['shapes_dp_corner']} "
        f"token_zone_named_color={totals['token_region_named_color']} "
        f"motion_token_decls={totals['motion_token_decls']} "
        f"token_zone_duration={totals['token_region_duration']} "
        f"page_gutter_allowed={totals['page_gutter_allowed']} "
        f"space_token_decls={info.get('space_token_decls', 0)}"
    )
    if findings:
        print(f"check-mobile-tokens: FAIL ({len(findings)} findings)")
        return 1
    print("check-mobile-tokens: PASS (0 findings)")
    return 0


# --------------------------------------------------------------------------- 夹具自证

CASES = (
    ("positive-token-region", 0),
    ("positive-comment-and-percent-shape", 0),
    ("positive-named-color-token-alias", 0),
    ("positive-other-corner-token", 0),
    ("negative-color-outside-token-region", 1),
    ("negative-dp-corner-outside-shapes", 1),
    ("negative-xml-hex", 1),
    ("negative-named-color-outside-token-region", 1),
    ("negative-named-color-in-theme-outside-zone", 1),
    ("negative-other-corner-outside-shapes", 1),
    ("positive-duration-token", 0),
    ("negative-duration-outside-token-zone", 1),
    ("negative-duration-in-theme-outside-zone", 1),
    ("positive-page-gutter-token", 0),
    ("negative-page-gutter-outside-token", 1),
    ("positive-same-value-spacing-token", 0),
    ("negative-same-value-spacing-outside-token", 1),
)

# 判据 7 只在这两条自证用例上启用：既有 13 条夹具写于判据 7 之前、且本轮不得改动，
# 其中 positive-page-gutter-token 的 `PaddingValues(bottom = 24.dp)` 本就带同值令牌，启用即变红。
SPACING_GATE_CASES = frozenset({
    "positive-same-value-spacing-token",
    "negative-same-value-spacing-outside-token",
})


def self_test() -> int:
    failed: list[str] = []
    positive = negative = 0
    for name, expected in CASES:
        case_root = FIXTURES / name
        if not case_root.is_dir():
            print(f"[FAIL] 夹具缺失：{case_root.as_posix()}")
            failed.append(name)
            continue
        findings, info = scan_root(case_root, spacing_gate=name in SPACING_GATE_CASES)
        if "error" in info:
            print(f"SELFTEST {name} expected_exit={expected} actual_exit=2 ERROR {info['error']}")
            failed.append(name)
            continue
        actual = 1 if findings else 0
        ok = actual == expected
        # 正例必须真的 0 条、负例必须真的 >0 条：防止「靠空集合假红/假绿」。
        ok = ok and (len(findings) == 0 if expected == 0 else len(findings) > 0)
        if expected == 0:
            positive += 1
        else:
            negative += 1
        print(
            f"SELFTEST {name} expected_exit={expected} actual_exit={actual} "
            f"findings={len(findings)} {'AS-EXPECTED' if ok else 'MISMATCH'}"
        )
        for item in findings:
            print(f"       {item['file']}:{item['line']} {item['kind']} {item['detail']}")
        if not ok:
            failed.append(name)
    print(f"POSITIVE_CASES={positive} NEGATIVE_CASES={negative} MISMATCH={len(failed)}")
    if failed:
        print(f"[FAIL] 门禁自证未通过：{','.join(failed)}")
        return 1
    print("check-mobile-tokens: SELF-TEST PASS")
    return 0


def main(argv: list[str]) -> int:
    _reconfigure()
    parser = argparse.ArgumentParser(description="手机端 Compose 设计令牌门禁（裸色值 / 裸 dp 圆角）")
    parser.add_argument("--self-test", action="store_true", help="夹具自证：正例绿 / 负例红")
    parser.add_argument("--root", default=str(ROOT), help="扫描根（默认仓库根）")
    parser.add_argument("--quiet", action="store_true", help="只打结论行，不打位置清单")
    args = parser.parse_args(argv)
    if args.self_test:
        return self_test()
    return run(Path(args.root).resolve(), quiet=args.quiet)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
