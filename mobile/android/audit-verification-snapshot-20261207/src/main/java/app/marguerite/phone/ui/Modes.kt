package app.marguerite.phone.ui

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.MutableTransitionState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Code
import androidx.compose.material.icons.rounded.Description
import androidx.compose.material.icons.rounded.Movie
import androidx.compose.material.icons.rounded.Today
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.scale
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.TextUnit
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlin.math.roundToInt

// ─────────────────────────────────────────────────────────────────────────────
// Modes.kt — 每模式独立视觉语言（1.4.0 · 交付 A）。
//
// 对齐桌面端 `webui/src/stores/workspaceMode.ts` 的 id 命名
// （`'video' | 'coding' | 'office' | 'home'`，prefs 键 `work_mode` 存同一个小写英文值），
// 色值参照桌面端 `webui/src/components/marguerite/tokens.ts` 的 per-mode token set
// （video 琥珀 #f5a524 / coding 薄荷 #34d399 / office 墨蓝 #1e4fa3 / home 桃粉 #e58aa0），
// 但按 APP 的浅色底做了可读性压暗（强调色要当按钮底色和正文链接色用，对比度必须够）。
//
// 纪律：模式只换「强调层」（accent / accentSoft / petal / blue）与「hero 装饰层」，
// 正文色、卡片色、底色（text / surface / ground）仍走 Theme.kt 的 Mq 令牌，
// 雾蓝底 Paper 与 Ink 70% 的面积配比不动——这是「同一栋房子里的不同房间」，不是换肤。
// Strike 橙（花心 / 警示）也不参与替换，≤4% 面积纪律保持不变。
// ─────────────────────────────────────────────────────────────────────────────

/** 工作台模式。[key] 与桌面端 workspaceMode 的 id 逐字一致，落盘到 prefs 的 `work_mode`。 */
enum class WorkMode(val key: String) {
    HOME("home"), VIDEO("video"), CODING("coding"), OFFICE("office");

    companion object {
        /** 非法 / 缺失值一律回退 HOME（旧版本 prefs 里没有这个键）。 */
        fun fromKey(raw: String?): WorkMode {
            val v = raw?.trim()?.lowercase()
            return entries.firstOrNull { it.key == v } ?: HOME
        }
    }
}

/**
 * 一个模式的完整视觉与文案规格。颜色成对给（浅色 / 深色），
 * 因为浅色底上要够深才能压住白字，深色底上要够亮才不糊。
 */
data class ModeSpec(
    val mode: WorkMode,
    val label: String,
    val room: String,
    val icon: ImageVector,
    val accent: Color,
    val accentNight: Color,
    val accentOn: Color,
    val accentSoft: Color,
    val accentSoftNight: Color,
    val petalTone: Color,
    val petalToneNight: Color,
    val blueTone: Color,
    val canvasTint: Color,
    val canvasTintNight: Color,
    val heroTop: Color,
    val heroMid: Color,
    val heroGlow: Color,
    val heroTopNight: Color,
    val heroMidNight: Color,
    val heroGlowNight: Color,
    val composerHint: String,
    val quickPrompts: List<String>,
    val greeting: String,
    val emptyStateLine: String,
    val skillGroups: List<String>,
    val replyLeads: List<String>,
    val titleFont: FontFamily? = null,
    val titleTracking: TextUnit = 0.sp,
    val titleWeight: FontWeight? = null,
) {
    fun accentFor(dark: Boolean): Color = if (dark) accentNight else accent
    fun softFor(dark: Boolean): Color = if (dark) accentSoftNight else accentSoft
    fun petalFor(dark: Boolean): Color = if (dark) petalToneNight else petalTone
    fun canvasFor(dark: Boolean): Color = if (dark) canvasTintNight else canvasTint

    /** hero 三段色：天顶 → 中段 → 地平线光。 */
    fun heroColors(dark: Boolean): List<Color> =
        if (dark) listOf(heroTopNight, heroMidNight, heroGlowNight) else listOf(heroTop, heroMid, heroGlow)

    /**
     * hero 渐变：与 [CloudseaGradientSoft] 同构图（0 / 0.46 / 0.72 / 渐隐到透明），
     * 所以换模式时首页顶部那条装饰带的形状不变，只有颜色在说话。
     */
    fun heroBrush(dark: Boolean): Brush {
        val c = heroColors(dark)
        return Brush.verticalGradient(
            0.00f to c[0],
            0.46f to c[1],
            0.72f to c[2],
            1.00f to c[2].copy(alpha = 0f),
        )
    }
}

/** 底栏 / 选择器 / 遍历用的固定顺序。 */
val WorkModeOrder = listOf(WorkMode.HOME, WorkMode.VIDEO, WorkMode.CODING, WorkMode.OFFICE)

// HOME 保持现状：hero 直接复用 AppChrome 的云海柔化色，动也不动。
private val HomeSpec = ModeSpec(
    mode = WorkMode.HOME,
    label = "首页",
    room = "云海",
    icon = Icons.Rounded.Today,
    accent = BrandBlue,
    accentNight = BlueBright,
    accentOn = Color.White,
    accentSoft = BlueWash,
    accentSoftNight = BlueDeep,
    petalTone = Petal,
    petalToneNight = Petal,
    blueTone = BrandBlue,
    canvasTint = Paper,
    canvasTintNight = Ink,
    heroTop = CsSkyTop, heroMid = CsSkyMid, heroGlow = CsHorizon,
    heroTopNight = CsNightTop, heroMidNight = CsNightMid, heroGlowNight = CsNightHorizon,
    composerHint = "跟\${assistant}说点什么…",
    quickPrompts = listOf(
        "记一下我周三要交稿",
        "提醒我明早九点开会",
        "看看今天的任务",
        "记一条灵感：把证据链做成卡片",
    ),
    greeting = "今天想从哪儿开始？我可以记事、建任务、查证据，或者看桌面那边的进度。",
    emptyStateLine = "这里是本机规则驱动的助手：记事、建任务、定提醒、查证据、交接桌面。答不了的问题我会直说，不编。",
    skillGroups = listOf("研究", "工作台", "生活"),
    replyLeads = listOf("好的。", "收到。", "我记下了这件事。"),
)

// 视频「深色片场」：琥珀 + 暖棕，浅色是暖米加琥珀，深色直接进暗场。
private val VideoSpec = ModeSpec(
    mode = WorkMode.VIDEO,
    label = "视频",
    room = "片场",
    icon = Icons.Rounded.Movie,
    accent = VideoAccent,
    accentNight = VideoAccentNight,
    accentOn = Color.White,
    accentSoft = VideoAccentSoft,
    accentSoftNight = VideoAccentSoftNight,
    petalTone = VideoPetal,
    petalToneNight = VideoPetalNight,
    blueTone = VideoAccent,
    canvasTint = VideoCanvas,
    canvasTintNight = VideoCanvasNight,
    heroTop = VideoHeroTop, heroMid = VideoHeroMid, heroGlow = VideoAccentNight,
    heroTopNight = VideoCanvasNight, heroMidNight = VideoHeroMidNight, heroGlowNight = VideoHeroGlowNight,
    composerHint = "说一段镜头，或者丢一句话进来…",
    quickPrompts = listOf(
        "把这周的素材剪成 30 秒预告片",
        "给这条视频写字幕和分镜脚本",
        "按镜头整理素材库",
        "出一版 16:9 封面",
    ),
    greeting = "片场已就位。素材、时间线、字幕、封面都可以从这里起头；渲染要在桌面端跑。",
    emptyStateLine = "片场模式：起镜头、理素材、写脚本。转写和渲染这类重活在桌面端，我可以把任务交接过去。",
    skillGroups = listOf("创作", "研究"),
    replyLeads = listOf("镜头语言我先记一笔。", "片场收到。", "按素材和时间线的顺序来。"),
    titleTracking = 1.2.sp,
    titleWeight = FontWeight.Bold,
)

// 编程「冷静工程台」：薄荷 + 冷灰蓝，标题走等宽，hero 是电路网格。
private val CodingSpec = ModeSpec(
    mode = WorkMode.CODING,
    label = "编程",
    room = "工程台",
    icon = Icons.Rounded.Code,
    accent = CodingAccent,
    accentNight = Green,
    accentOn = Color.White,
    accentSoft = CodingAccentSoft,
    accentSoftNight = CodingAccentSoftNight,
    petalTone = CodingPetal,
    petalToneNight = CodingPetalNight,
    blueTone = CodingBlue,
    canvasTint = CodingCanvas,
    canvasTintNight = CodingCanvasNight,
    heroTop = CodingHeroTop, heroMid = CodingHeroMid, heroGlow = CodingHeroGlow,
    heroTopNight = CodingCanvasNight, heroMidNight = CodingHeroMidNight, heroGlowNight = CodingHeroGlowNight,
    composerHint = "描述一个改动、一段报错，或者一个仓库…",
    quickPrompts = listOf(
        "修一个 Android 端编译错误",
        "给 core 补单元测试",
        "排查网关 18790 连不上",
        "写一份微信小程序起步方案",
    ),
    greeting = "工程台已通电。这边只做确定的事：把需求写成任务、记下报错、排好步骤；跑测试和改代码在桌面端。",
    emptyStateLine = "工程台模式：拆改动、记报错、列验证步骤。编译和测试要在桌面端跑，我可以把上下文交接过去。",
    skillGroups = listOf("编程", "工具"),
    replyLeads = listOf("按改动点来。", "工程台这边先列步骤。", "先把现象记清楚。"),
    titleFont = FontFamily.Monospace,
    titleTracking = 0.2.sp,
)

// 办公「纸感书斋」：棕褐主强调 + 墨蓝副色，纸米底，衬线感靠字重与字距表达（不引字体文件）。
private val OfficeSpec = ModeSpec(
    mode = WorkMode.OFFICE,
    label = "办公",
    room = "书斋",
    icon = Icons.Rounded.Description,
    accent = OfficeAccent,
    accentNight = OfficeAccentNight,
    accentOn = Color.White,
    accentSoft = OfficeAccentSoft,
    accentSoftNight = OfficeAccentSoftNight,
    petalTone = AppSand,
    petalToneNight = OfficePetalNight,
    blueTone = OfficeBlue,
    canvasTint = OfficeCanvas,
    canvasTintNight = OfficeCanvasNight,
    heroTop = OfficeHeroTop, heroMid = OfficeHeroMid, heroGlow = OfficeHeroGlow,
    heroTopNight = OfficeCanvasNight, heroMidNight = OfficeHeroMidNight, heroGlowNight = OfficeHeroGlowNight,
    composerHint = "纪要、周报、大纲，说一件就行…",
    quickPrompts = listOf(
        "把这份纪要整理成周报",
        "做一版 12 页的评审 PPT 大纲",
        "把这堆数据画成图并解读",
        "起草一封客户跟进邮件",
    ),
    greeting = "书斋里摊开的是文档与日程。排版、成稿、算数这些重活在桌面端，这里负责把它们排进今天。",
    emptyStateLine = "书斋模式：纪要、周报、文档大纲、日程排布。生成成品文件要在桌面端，我可以列好大纲再交接。",
    skillGroups = listOf("办公", "生活"),
    replyLeads = listOf("先落成文字。", "书斋记一笔。", "按文档结构来。"),
    titleTracking = 0.7.sp,
    titleWeight = FontWeight.SemiBold,
)

private val Specs: Map<WorkMode, ModeSpec> = mapOf(
    WorkMode.HOME to HomeSpec,
    WorkMode.VIDEO to VideoSpec,
    WorkMode.CODING to CodingSpec,
    WorkMode.OFFICE to OfficeSpec,
)

fun specOf(mode: WorkMode): ModeSpec = Specs[mode] ?: HomeSpec

/**
 * 当前工作台模式。由 Nav.kt 的 `MargueriteApp` 统一 provide（其实是在
 * `MargueriteTheme` 里随 LocalMq 一起给下去），全 app 的组件都从这里取模式，
 * 不需要一层层透传参数。默认 HOME，所以未接线的调用点行为不变。
 */
val LocalWorkMode = staticCompositionLocalOf { WorkMode.HOME }

/** 会话页输入框占位里的助手名（避免 ModeSpec 里硬编码某个名字）。 */
fun ModeSpec.composerHintFor(assistant: String): String = composerHint.replace("\${assistant}", assistant)

/** 按模式排布标题风格：编程等宽、办公拉开字距、视频加粗，首页保持原样。 */
fun ModeSpec.decorate(title: TextStyle): TextStyle {
    val font = titleFont
    val weight = titleWeight
    return when {
        mode == WorkMode.HOME -> title
        else -> title.copy(
            fontFamily = font ?: title.fontFamily,
            fontWeight = weight ?: title.fontWeight,
            letterSpacing = titleTracking,
        )
    }
}

/** 首页各卡片的先后顺序随模式重排（同一批真实数据，只是先给你看哪一张）。 */
enum class HomeCard { VM, PLAN, MALLOW, EVIDENCE, DAISY, BRIEFING, QUICK, TASKS, PENDING, SCHEDULE, MEMORY }

private val HomeOrder = listOf(HomeCard.MALLOW, HomeCard.PLAN, HomeCard.VM, HomeCard.EVIDENCE, HomeCard.DAISY, HomeCard.BRIEFING, HomeCard.QUICK, HomeCard.TASKS, HomeCard.PENDING, HomeCard.SCHEDULE, HomeCard.MEMORY)
private val VideoOrder = listOf(HomeCard.VM, HomeCard.EVIDENCE, HomeCard.PLAN, HomeCard.DAISY, HomeCard.BRIEFING, HomeCard.QUICK, HomeCard.TASKS, HomeCard.PENDING, HomeCard.MEMORY, HomeCard.SCHEDULE, HomeCard.MALLOW)
private val CodingOrder = listOf(HomeCard.VM, HomeCard.TASKS, HomeCard.PLAN, HomeCard.EVIDENCE, HomeCard.MEMORY, HomeCard.QUICK, HomeCard.DAISY, HomeCard.PENDING, HomeCard.SCHEDULE, HomeCard.BRIEFING, HomeCard.MALLOW)
private val OfficeOrder = listOf(HomeCard.PLAN, HomeCard.SCHEDULE, HomeCard.TASKS, HomeCard.MEMORY, HomeCard.BRIEFING, HomeCard.EVIDENCE, HomeCard.VM, HomeCard.DAISY, HomeCard.PENDING, HomeCard.QUICK, HomeCard.MALLOW)

fun homeCards(mode: WorkMode): List<HomeCard> = when (mode) {
    WorkMode.HOME -> HomeOrder
    WorkMode.VIDEO -> VideoOrder
    WorkMode.CODING -> CodingOrder
    WorkMode.OFFICE -> OfficeOrder
}

/** 首页模式入口：四枚横向胶囊，选中态填该模式自己的强调色，按压时轻微缩到 0.97。 */
@Composable
fun ModeSelectorRow(
    selected: WorkMode,
    onSelect: (WorkMode) -> Unit,
    modifier: Modifier = Modifier,
) {
    val mq = LocalMq.current
    Row(
        modifier.fillMaxWidth().horizontalScroll(rememberScrollState()),
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        WorkModeOrder.forEach { m ->
            val spec = specOf(m)
            val on = m == selected
            val bg by animateColorAsState(
                if (on) spec.accentFor(mq.dark) else (if (mq.dark) mq.surfaceAlt else mq.surface),
                tween(320), label = "modeChipBg",
            )
            val fg by animateColorAsState(
                if (on) spec.accentOn else mq.textSoft,
                tween(320), label = "modeChipFg",
            )
            val shape = RoundedCornerShape(50)
            Row(
                Modifier
                    .then(if (mq.dark || on) Modifier else Modifier.lifted(shape, 6.dp))
                    .clip(shape)
                    .background(bg)
                    .pressable { onSelect(m) }
                    .padding(horizontal = 13.dp, vertical = 8.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Icon(spec.icon, null, Modifier.size(15.dp), tint = fg)
                Spacer(Modifier.width(6.dp))
                Text(spec.label, style = MaterialTheme.typography.labelMedium, color = fg)
            }
        }
    }
}

/** 会话页顶栏的模式标识：一点模式色 + 模式名（房间名），一眼知道现在在哪个工作台。 */
@Composable
fun ModeBadge(mode: WorkMode, modifier: Modifier = Modifier) {
    val mq = LocalMq.current
    val spec = specOf(mode)
    val bg by animateColorAsState(spec.softFor(mq.dark), tween(320), label = "badgeBg")
    val fg by animateColorAsState(spec.accentFor(mq.dark), tween(320), label = "badgeFg")
    Row(
        modifier.clip(RoundedCornerShape(50)).background(bg).padding(horizontal = 10.dp, vertical = 5.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(Modifier.size(6.dp).background(fg, CircleShape))
        Spacer(Modifier.width(6.dp))
        Text("${spec.label} · ${spec.room}", style = MaterialTheme.typography.labelSmall, color = fg)
    }
}

/**
 * 轻按压缩放（交付 B 的 0.97 手感）。自带 interactionSource，
 * 不复用 Ui.kt 的 `clickableNoRipple`（那个把 source 写死成 null，采不到按压态）。
 */
@Composable
fun Modifier.pressable(pressedScale: Float = 0.97f, onClick: () -> Unit): Modifier {
    val source = remember { MutableInteractionSource() }
    val pressed by source.collectIsPressedAsState()
    val scale by animateFloatAsState(if (pressed) pressedScale else 1f, tween(160), label = "press")
    return this.scale(scale).clickable(interactionSource = source, indication = null) { onClick() }
}

/**
 * hero 上的模式装饰层：全代码绘制，透明度压到 0.06–0.20，只当质感，不抢正文。
 * 首页 = 什么都不画（云海本身已经是构图）；片场 = 齿孔与暗角；工程台 = 电路网格；书斋 = 稿纸横线。
 */
@Composable
fun ModeHeroOverlay(mode: WorkMode, dark: Boolean, modifier: Modifier = Modifier) {
    val spec = specOf(mode)
    if (mode == WorkMode.HOME) return
    val tone = spec.accentFor(dark)
    Canvas(modifier) {
        val w = size.width
        val h = size.height
        when (mode) {
            WorkMode.VIDEO -> {
                // 35mm 齿孔：上下各一排圆角方孔，孔数按宽度取整，不随屏幕忽密忽疏。
                val holeW = w * 0.030f
                val count = (w / (w * 0.115f)).roundToInt().coerceAtLeast(1)
                val step = w / count
                var i = 0
                while (i < count) {
                    val x = step * (i + 0.5f)
                    drawRoundRect(
                        color = if (dark) VideoPerforation.copy(alpha = 0.16f) else VideoPerforationDark.copy(alpha = 0.13f),
                        topLeft = Offset(x, h * 0.07f), size = androidx.compose.ui.geometry.Size(holeW, holeW * 0.72f),
                        cornerRadius = CornerRadius(holeW * 0.28f),
                    )
                    drawRoundRect(
                        color = if (dark) VideoPerforation.copy(alpha = 0.11f) else VideoPerforationDark.copy(alpha = 0.09f),
                        topLeft = Offset(x, h * 0.80f), size = androidx.compose.ui.geometry.Size(holeW, holeW * 0.72f),
                        cornerRadius = CornerRadius(holeW * 0.28f),
                    )
                    i++
                }
            }
            WorkMode.CODING -> {
                // 电路网格：等距细线 + 几个焊点，线宽不到 1dp，远了就化成质感。
                val gap = w / 9f
                val paint = Stroke(width = 1f.coerceAtMost(gap * 0.03f))
                var gx = gap
                while (gx < w) { drawLine(tone.copy(alpha = 0.10f), Offset(gx, 0f), Offset(gx, h), 1.1f); gx += gap }
                var gy = gap * 0.9f
                while (gy < h) { drawLine(tone.copy(alpha = 0.08f), Offset(0f, gy), Offset(w, gy), 1.1f); gy += gap * 0.9f }
                listOf(Offset(gap * 2f, gap * 0.9f), Offset(gap * 5f, gap * 1.8f), Offset(gap * 8f, gap * 0.9f)).forEach { p ->
                    drawCircle(tone.copy(alpha = 0.20f), radius = 2.6f, center = p)
                }
                // 一条走线：从左侧进来，折一下再走。
                val path = Path().apply {
                    moveTo(0f, h * 0.62f)
                    lineTo(w * 0.34f, h * 0.62f)
                    lineTo(w * 0.44f, h * 0.44f)
                    lineTo(w * 0.78f, h * 0.44f)
                }
                drawPath(path, tone.copy(alpha = 0.16f), style = paint)
            }
            WorkMode.OFFICE -> {
                // 稿纸：横线 + 左侧页边距竖线。
                var y = h * 0.30f
                while (y < h * 0.94f) {
                    drawLine(tone.copy(alpha = if (dark) 0.16f else 0.14f), Offset(w * 0.06f, y), Offset(w * 0.94f, y), 1f)
                    y += h * 0.115f
                }
                drawLine(OfficeMarginLine.copy(alpha = if (dark) 0.18f else 0.16f), Offset(w * 0.13f, h * 0.22f), Offset(w * 0.13f, h * 0.98f), 1.1f)
            }
            WorkMode.HOME -> {}
        }
    }
}

/** 输入框上方的横滑建议条（每模式 4 条，点了就填进去并发送）。 */
@Composable
fun ModePromptStrip(
    mode: WorkMode,
    onPick: (String) -> Unit,
    modifier: Modifier = Modifier,
) {
    val mq = LocalMq.current
    val spec = specOf(mode)
    if (spec.quickPrompts.isEmpty()) return
    Row(
        modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(horizontal = 2.dp),
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        spec.quickPrompts.forEach { p ->
            val shape = RoundedCornerShape(CornerControl)
            Text(
                p, style = MaterialTheme.typography.labelMedium, color = spec.accentFor(mq.dark), maxLines = 1,
                modifier = Modifier
                    .clip(shape)
                    .background(if (mq.dark) spec.softFor(true).copy(alpha = 0.55f) else spec.softFor(false))
                    .pressable { onPick(p) }
                    .padding(horizontal = 13.dp, vertical = 9.dp),
            )
        }
    }
}

/**
 * 卡片逐项入场（交付 B）：淡入 + 上移，每张比前一张晚 [stagger] 起步。
 * 由调用方用「首次进入」标记决定是否包这一层——回到 tab 时直接渲染内容，不重播。
 * 用 tween 的 delayMillis 而不是协程排队，滚动列表重组时也不会重新计时。
 */
@Composable
fun ModeStaggered(index: Int, stagger: Int = 60, content: @Composable () -> Unit) {
    val state = remember { MutableTransitionState(false) }
    LaunchedEffect(Unit) { state.targetState = true }
    val delay = (index * stagger).coerceAtMost(720)
    AnimatedVisibility(
        visibleState = state,
        enter = fadeIn(tween(300, delayMillis = delay)) + slideInVertically(tween(360, delayMillis = delay)) { it / 9 },
        exit = fadeOut(tween(120)),
        label = "stagger",
    ) { content() }
}
