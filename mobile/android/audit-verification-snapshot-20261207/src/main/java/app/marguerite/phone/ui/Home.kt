package app.marguerite.phone.ui

import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.AddTask
import androidx.compose.material.icons.rounded.CalendarMonth
import androidx.compose.material.icons.rounded.Dns
import androidx.compose.material.icons.rounded.Extension
import androidx.compose.material.icons.rounded.Folder
import androidx.compose.material.icons.rounded.Forum
import androidx.compose.material.icons.rounded.DesktopWindows
import androidx.compose.material.icons.rounded.EditNote
import androidx.compose.material.icons.rounded.Person
import androidx.compose.material.icons.automirrored.rounded.FactCheck
import androidx.compose.material.icons.rounded.Link
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material.icons.rounded.Schedule
import androidx.compose.material.icons.rounded.VpnKey
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import app.marguerite.phone.AppModel
import app.marguerite.phone.Brain
import app.marguerite.phone.Life
import app.marguerite.phone.MallowGrowth
import app.marguerite.phone.Status
import app.marguerite.phone.Task
import app.marguerite.phone.Trust
import app.marguerite.phone.fmtTime
import app.marguerite.phone.now
import kotlinx.coroutines.launch
import java.time.Instant
import java.time.ZoneId

@Composable
fun HomeScreen(model: AppModel, nav: Navigator) {
    val mq = LocalMq.current
    val mode = LocalWorkMode.current
    val spec = specOf(mode)
    val context = LocalContext.current
    var quickTask by remember { mutableStateOf(false) }
    var quickMemory by remember { mutableStateOf(false) }
    // Mallow 养成（U57）：首访记连续天数；摸头/完成任务在各自入口记真实事件。
    var growth by remember { mutableStateOf(MallowGrowth.load(model.prefs)) }
    LaunchedEffect(Unit) { growth = MallowGrowth.recordVisit(model.prefs) }
    LaunchedEffect(Unit) { if (model.desktop.paired && now() - model.desktop.lastSync > 30_000) model.desktop.refresh() }
    val openTasks = model.tasks.filter { it.status != Status.DONE }.sortedWith(compareBy({ it.due <= 0 }, { it.due }))
    val doing = openTasks.filter { it.status == Status.DOING }
    val checkCount = model.evidence.count { it.trust == Trust.CHECK }
    val calendarOk = Life.granted(context, android.Manifest.permission.READ_CALENDAR)
    val events = if (calendarOk) Life.events(context, Life.dayStart(), Life.dayStart() + 3 * 86_400_000L) else emptyList()
    val dayStart0 = Life.dayStart()
    val todayEvents = events.count { it.begin < dayStart0 + 86_400_000L }
    val cloud by model.cloud.status.collectAsState()
    val cloudCopy = cloudStatusCopy(cloud)
    val desktopCopy = desktopStatusCopy(
        model.desktop.paired,
        isDesktopReauthNotice(model.desktop.notice),
        model.desktop.lastSync,
        model.desktop.notice,
    )
    val desktopActive = model.desktop.paired && (model.desktop.progress?.percent ?: 100) < 100
    val petals = attentionOf(model.tasks, model.evidence, model.memories, todayEvents, desktopActive, now())
    val nextDue = openTasks.filter { it.due > 0 }.minByOrNull { it.due }

    // 云海 hero 装饰层：延伸到状态栏之下、尾部渐隐到底色（2026-12-02 参照 muse 手机端截图，
    // 不再是一条 96dp 的硬边色带）。装饰层不随内容滚动，正文色仍走 Mq 令牌。
    // 1.4.0：hero 的三个 stop 按模式取色并各自 tween，所以切模式是「灯慢慢换色」，不是闪跳。
    val topInset = WindowInsets.statusBars.asPaddingValues().calculateTopPadding()
    val hero = spec.heroColors(mq.dark)
    val h0 by animateColorAsState(hero[0], tween(460), label = "heroTop")
    val h1 by animateColorAsState(hero[1], tween(460), label = "heroMid")
    val h2 by animateColorAsState(hero[2], tween(460), label = "heroGlow")

    // 卡片入场：每个「模式 × 首页」组合只跑一次（标记存在 Navigator 上，切回 tab 不重播）；
    // 换模式算新的房间，重排后的卡片会再逐项淡入上移一次。
    val introKey = "home:" + mode.key
    val animateCards = remember(mode) { nav.introPlayed[introKey] != true }
    LaunchedEffect(mode) { if (animateCards) nav.introPlayed[introKey] = true }

    val blocks = HomeBlocks(model, nav, openTasks, doing, checkCount, nextDue, events, calendarOk, petals, Brain.briefing(model, todayEvents), growth)

    Box(Modifier.fillMaxSize()) {
    Box(
        Modifier.fillMaxWidth().offset { IntOffset(0, -topInset.roundToPx()) }
            .height(topInset + 236.dp)
            .background(Brush.verticalGradient(0.00f to h0, 0.46f to h1, 0.72f to h2, 1.00f to h2.copy(alpha = 0f))),
    ) {
        // 模式专属装饰：片场齿孔 / 工程台电路网格 / 书斋稿纸线（首页不画，保持云海原构图）。
        ModeHeroOverlay(mode, mq.dark, Modifier.fillMaxSize())
    }
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState())) {
        Column(Modifier.fillMaxWidth().padding(horizontal = 20.dp)) {
        Spacer(Modifier.height(4.dp))
        HomeReveal(0, animateCards) {
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                StatusChip(cloudCopy.badge, cloudToneColor(cloudCopy.tone))
                Spacer(Modifier.width(6.dp))
                StatusChip(desktopCopy.badge, cloudToneColor(desktopCopy.tone))
                Spacer(Modifier.weight(1f))
                ModeBadge(mode)
            }
        }
        Spacer(Modifier.height(10.dp))
            // 仿 muse 动态状态头像（Mallow 形象）：有任务进行 = 在笔记本上打字；
            // 深夜 23–5 点 = 打瞌睡；其余待机呼吸。只由真实信号驱动，不摆拍。
            val mallowState = when {
                doing.isNotEmpty() -> MallowState.WORKING
                Instant.ofEpochMilli(now()).atZone(ZoneId.systemDefault()).let { it.hour >= 23 || it.hour < 5 } -> MallowState.DOZING
                else -> MallowState.IDLE
        }
        // 顶部居中的角色头像 + 名字胶囊（参考图 113）；头像可点，摸头记亲密度。
        HomeReveal(1, animateCards) {
        Column(Modifier.fillMaxWidth(), horizontalAlignment = Alignment.CenterHorizontally) {
            MallowAvatar(
                64.dp,
                mallowState,
                Modifier.clickableNoRipple {
                    growth = MallowGrowth.recordPat(model.prefs)
                    nav.snack = "摸了摸 Mallow · 亲密度 ${growth.affection}"
                },
                outfit = MallowGrowth.latestOutfit(growth),
            )
            Spacer(Modifier.height(8.dp))
            val pillShape = RoundedCornerShape(50)
            Text(
                model.assistantName, style = MaterialTheme.typography.labelLarge, color = mq.text,
                modifier = Modifier
                    .then(if (mq.dark) Modifier else Modifier.shadow(8.dp, pillShape, clip = false, ambientColor = CardShadow, spotColor = CardShadow))
                    .clip(pillShape).background(mq.surface).padding(horizontal = 16.dp, vertical = 6.dp),
            )
        }
        }
        Spacer(Modifier.height(22.dp))
        Text("${model.greeting()}，${model.userName}", style = MaterialTheme.typography.headlineMedium, color = mq.text, modifier = Modifier.align(Alignment.CenterHorizontally))
        Spacer(Modifier.height(10.dp))
        // 简报气泡（参考图 113）：一句话说明今天的状态，内容全部来自本地真实数据；
        // 没数据可报时，让当前模式的开场白顶上来（1.4.0 交付 A 的 spec.greeting）。
        val briefingLine = when {
            doing.isNotEmpty() -> "${doing.size} 件事正在进行" + if (checkCount > 0) "，$checkCount 条证据待核验" else ""
            openTasks.isNotEmpty() -> "还有 ${openTasks.size} 件事没做完，先做哪一件？"
            mode != WorkMode.HOME -> spec.greeting
            else -> "今天还没有安排。记一条想法，或者把桌面配对。"
        }
        HomeReveal(2, animateCards) {
        Box(
            Modifier.fillMaxWidth().clip(RoundedCornerShape(CornerCard))
                .background(if (mq.dark) mq.surfaceAlt else Color.White.copy(alpha = 0.74f))
                .border(1.dp, mq.line.copy(alpha = if (mq.dark) 1f else 0.55f), RoundedCornerShape(CornerCard))
                .padding(horizontal = 16.dp, vertical = 12.dp)
        ) {
        Text(
            briefingLine,
            style = MaterialTheme.typography.bodyMedium, color = mq.textSoft
        )
        }
        }
        Spacer(Modifier.height(16.dp))

        // 模式入口（交付 B）：首页 / 视频 / 编程 / 办公 四枚胶囊，点选即换房间并让下面的卡片重排。
        HomeReveal(3, animateCards) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text("工作台", style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
                Spacer(Modifier.width(10.dp))
                Box(Modifier.width(1.dp).height(16.dp).background(mq.line))
                Spacer(Modifier.width(10.dp))
                Text(spec.room, style = spec.decorate(MaterialTheme.typography.labelSmall), color = spec.accentFor(mq.dark))
            }
            Spacer(Modifier.height(8.dp))
            ModeSelectorRow(mode, onSelect = { picked ->
                if (picked != mode) {
                    model.setWorkMode(picked)
                    nav.snack = "已切到「${specOf(picked).label} · ${specOf(picked).room}」"
                }
            })
        }
        Spacer(Modifier.height(18.dp))

        // 卡片按模式重排（同一批本机真实数据，先给你看这个房间最该看的那几张）。
        key(mode) {
            homeCards(mode).forEachIndexed { i, card ->
                key(card) {
                    HomeReveal(i + 4, animateCards) {
                        HomeBlock(card, blocks, onNewTask = { quickTask = true }, onNewMemory = { quickMemory = true })
                    }
                }
            }
        }
        Spacer(Modifier.height(32.dp))
        }
    }
    }
    if (quickTask) TaskEditorSheet(model, null, onWarn = { nav.snack = it }) { quickTask = false }
    if (quickMemory) MemoryEditorSheet(model, null) { quickMemory = false }
}

/** 入场包装：首次（或换模式后的第一次）逐项淡入上移，之后直接渲染内容不再播。 */
@Composable
private fun HomeReveal(index: Int, animate: Boolean, content: @Composable () -> Unit) {
    if (animate) ModeStaggered(index, content = content) else content()
}

/** 首页各卡需要的真实输入，一次算好传下去（没有一项是编的）。 */
private class HomeBlocks(
    val model: AppModel,
    val nav: Navigator,
    val openTasks: List<Task>,
    val doing: List<Task>,
    val checkCount: Int,
    val nextDue: Task?,
    val events: List<Life.Event>,
    val calendarOk: Boolean,
    val petals: List<PetalState>,
    val briefingText: String,
    val growth: MallowGrowth.State,
)

@Composable
private fun HomeBlock(card: HomeCard, b: HomeBlocks, onNewTask: () -> Unit, onNewMemory: () -> Unit) {
    val mq = LocalMq.current
    val model = b.model
    val nav = b.nav
    when (card) {
        HomeCard.MALLOW -> {
            // Mallow 养成卡（U57 养成感）：阶段/亲密度/连续天数/进度/已解锁装扮。
            // 全部来自本地真实计数（摸头/完成任务/每日首访），不造假进度。
            MqCard {
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    Text(
                        "Mallow · ${MallowGrowth.stageLabel(MallowGrowth.stageFor(b.growth))}",
                        style = MaterialTheme.typography.titleSmall, color = mq.text,
                    )
                    Spacer(Modifier.weight(1f))
                    Text(
                        "亲密度 ${b.growth.affection} · 连续 ${b.growth.streakDays} 天",
                        style = MaterialTheme.typography.labelMedium, color = mq.textSoft,
                    )
                }
                Spacer(Modifier.height(8.dp))
                Box(
                    Modifier.fillMaxWidth().height(6.dp)
                        .clip(RoundedCornerShape(CornerHairline)).background(mq.line),
                ) {
                    Box(
                        Modifier.fillMaxWidth(MallowGrowth.progressFor(b.growth)).height(6.dp)
                            .clip(RoundedCornerShape(CornerHairline)).background(mq.accent),
                    )
                }
                Spacer(Modifier.height(8.dp))
                val unlocked = MallowGrowth.deriveUnlockedOutfits(b.growth)
                Text(
                    if (unlocked.isEmpty()) "装扮还没解锁：多摸头、完成任务、天天来。"
                    else "已解锁装扮：" + unlocked.joinToString("、") {
                        when (it) {
                            "daisy-crown" -> "雏菊冠"
                            "star-pin" -> "星徽"
                            "golden-ribbon" -> "金缎"
                            else -> "云披"
                        }
                    },
                    style = MaterialTheme.typography.labelMedium, color = mq.textSoft,
                )
            }
            Spacer(Modifier.height(12.dp))
        }

        HomeCard.PLAN -> {
            val nextDue = b.nextDue
            if (nextDue != null) {
                val daysLeft = ((nextDue.due - now()) / 86_400_000L).toInt()
                MqCard(onClick = { nav.go(Route.TaskDetail(nextDue.id)) }) {
                    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                        Text("计划", style = MaterialTheme.typography.labelMedium, color = mq.accent)
                        Spacer(Modifier.weight(1f))
                        Text(
                            fmtTime(nextDue.due, "M 月 d 日"),
                            style = MaterialTheme.typography.labelMedium, color = mq.textFaint,
                        )
                    }
                    Spacer(Modifier.height(6.dp))
                    Text(
                        nextDue.title,
                        style = MaterialTheme.typography.titleMedium, color = mq.text,
                    )
                    Spacer(Modifier.height(8.dp))
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Text(
                            if (daysLeft >= 0) "$daysLeft" else "0",
                            style = MaterialTheme.typography.headlineMedium, color = mq.accent,
                        )
                        Spacer(Modifier.width(6.dp))
                        Text(
                            if (daysLeft >= 0) "天后到期" else "今天到期",
                            style = MaterialTheme.typography.bodyMedium, color = mq.textSoft,
                        )
                    }
                    if (nextDue.steps.isNotEmpty()) {
                        Spacer(Modifier.height(8.dp))
                        Row(horizontalArrangement = Arrangement.spacedBy(6.dp), modifier = Modifier.horizontalScrollRow()) {
                            nextDue.steps.take(7).forEachIndexed { i, s ->
                                Text(
                                    "${i + 1} ${s.text.take(8)}",
                                    style = MaterialTheme.typography.labelSmall,
                                    color = if (s.done) mq.accent else mq.textSoft,
                                    modifier = Modifier.clip(RoundedCornerShape(CornerChip)).background(mq.surfaceAlt).padding(horizontal = 8.dp, vertical = 4.dp),
                                )
                            }
                        }
                    }
                }
                Spacer(Modifier.height(12.dp))
            }
        }

        HomeCard.VM -> {
            LocalVmCard(b)
        }

        HomeCard.EVIDENCE -> {
            MqCard(onClick = { nav.go(Route.Evidence) }) {
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    Text("证据", style = MaterialTheme.typography.titleSmall, color = mq.text)
                    Spacer(Modifier.weight(1f))
                    Text(
                        if (b.checkCount > 0) "${b.checkCount} 条待核验" else "${model.evidence.size} 条已归档",
                        style = MaterialTheme.typography.labelMedium,
                        color = if (b.checkCount > 0) Strike else mq.textFaint,
                    )
                }
            }
            Spacer(Modifier.height(12.dp))
        }

        HomeCard.DAISY -> {
            // 安静雏菊：六瓣 = 今天要你看的六件事；全暗就是「今天很安静」
            QuietDaisyCard(b.petals, onPetal = { p -> p.route?.let(nav::go) })
            Spacer(Modifier.height(12.dp))
        }

        HomeCard.BRIEFING -> {
            BriefingCard(b.briefingText, onNoEngine = { nav.snack = "这台设备没有可用的语音引擎，看文字版吧" })
            Spacer(Modifier.height(18.dp))
        }

        HomeCard.QUICK -> {
            // Quick actions
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                QuickAction(Icons.Rounded.AddTask, "新建任务", Modifier.weight(1f), onNewTask)
                QuickAction(Icons.Rounded.EditNote, "记一条", Modifier.weight(1f), onNewMemory)
                QuickAction(Icons.AutoMirrored.Rounded.FactCheck, "加证据", Modifier.weight(1f)) { nav.go(Route.Evidence) }
                QuickAction(Icons.Rounded.Forum, "新会话", Modifier.weight(1f)) { model.newSession("与 ${model.assistantName} 的对话"); nav.go(Route.Chat) }
            }
            // 第二行「工作台与账户」：入口表来自 Logic.kt 的 homeMoreEntries()（纯数据，LogicTest 对账）。
            // 补这一段是为了收口 ACCEPTANCE C-2/C-4：1.3.0 把底栏「我的」换成 Mallow 后，
            // Me / Skills / MCP 整簇、以及日历授权后的生活渠道都没有导航入口。
            // 底栏五支柱与上面的四模式胶囊都不动 —— 只补入口，不改 IA。
            Spacer(Modifier.height(14.dp))
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                Text("工作台与账户", style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
                Spacer(Modifier.width(10.dp))
                Box(Modifier.width(1.dp).height(12.dp).background(mq.line))
                Spacer(Modifier.width(10.dp))
                Text("只在本机，不同步到桌面", style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
            }
            Spacer(Modifier.height(8.dp))
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                homeMoreEntries().forEach { e ->
                    QuickAction(homeEntryIcon(e.key), e.label, Modifier.weight(1f)) { nav.go(e.route) }
                }
            }
            Spacer(Modifier.height(26.dp))
        }

        HomeCard.TASKS -> {
            SectionLabel("今天") {
                if (b.openTasks.isNotEmpty()) Text("全部", style = MaterialTheme.typography.labelSmall, color = mq.accent, modifier = Modifier.clickableNoRipple { nav.go(Route.Tasks) })
            }
            Spacer(Modifier.height(8.dp))
            if (b.openTasks.isEmpty()) {
                MqCard { Text("还没有任务。点「新建任务」，或者直接在会话里说「提醒我明天交稿」。", style = MaterialTheme.typography.bodySmall, color = mq.textSoft) }
            } else {
                b.openTasks.take(4).forEach { t -> TaskRow(t) { nav.go(Route.TaskDetail(t.id)) }; Spacer(Modifier.height(8.dp)) }
            }
            Spacer(Modifier.height(18.dp))
        }

        HomeCard.PENDING -> {
            if (b.checkCount > 0) {
                SectionLabel("待核验 · ${b.checkCount}") { Text("去核验", style = MaterialTheme.typography.labelSmall, color = Strike, modifier = Modifier.clickableNoRipple { nav.go(Route.Evidence) }) }
                Spacer(Modifier.height(8.dp))
                model.evidence.filter { it.trust == Trust.CHECK }.take(2).forEach { e ->
                    MqCard(tone = mq.surfaceAlt, onClick = { nav.go(Route.Evidence) }) {
                        Text(e.title, style = MaterialTheme.typography.titleSmall, color = mq.text, maxLines = 2)
                        Spacer(Modifier.height(4.dp))
                        Row(verticalAlignment = Alignment.CenterVertically) { Tag(e.kind); Spacer(Modifier.width(8.dp)); StatusChip(Trust.CHECK, Strike) }
                    }
                    Spacer(Modifier.height(8.dp))
                }
            }
        }

        HomeCard.SCHEDULE -> {
            SectionLabel("日程")
            Spacer(Modifier.height(8.dp))
            if (!b.calendarOk) {
                MqCard(tone = mq.surfaceAlt, onClick = { nav.go(Route.Life) }) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Icon(Icons.Rounded.CalendarMonth, null, Modifier.size(20.dp), tint = mq.accent)
                        Spacer(Modifier.width(12.dp))
                        Text("授权日历后，这里显示今天的安排。", style = MaterialTheme.typography.bodySmall, color = mq.textSoft)
                    }
                }
            } else if (b.events.isEmpty()) MqCard(tone = mq.surfaceAlt) { Text("接下来三天没有日程。", style = MaterialTheme.typography.bodySmall, color = mq.textSoft) }
            else b.events.take(3).forEach { e ->
                MqCard(tone = mq.surfaceAlt, padding = 14.dp) {
                    Text(fmtTime(e.begin, "MM月dd日 HH:mm") + (if (!e.location.isNullOrBlank()) " · " + e.location else ""), style = MaterialTheme.typography.labelSmall, color = mq.accent)
                    Spacer(Modifier.height(4.dp)); Text(e.title, style = MaterialTheme.typography.bodyMedium, color = mq.text)
                }
                Spacer(Modifier.height(8.dp))
            }
            Spacer(Modifier.height(18.dp))
        }

        HomeCard.MEMORY -> {
            if (model.memories.isNotEmpty()) {
                SectionLabel("最近记住的") { Text("全部", style = MaterialTheme.typography.labelSmall, color = mq.accent, modifier = Modifier.clickableNoRipple { nav.go(Route.MemoryAll()) }) }
                Spacer(Modifier.height(8.dp))
                model.memories.take(2).forEach { m ->
                    MqCard(tone = mq.surfaceAlt, onClick = { nav.go(Route.MemoryAll()) }) {
                        Text(m.text, style = MaterialTheme.typography.bodyMedium, color = mq.text, maxLines = 3)
                        Spacer(Modifier.height(6.dp)); Row { Tag(m.tag); Spacer(Modifier.width(8.dp)); Text(fmtTime(m.created, "MM月dd日"), style = MaterialTheme.typography.labelSmall, color = mq.textFaint) }
                    }
                    Spacer(Modifier.height(8.dp))
                }
            }
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// 本地虚拟机卡（1.4.0 · 交付 B）——取代原「团队与桌面」+「Desktop」两张卡。
//
// 设定：Mallow 的电脑操控跑在**配对的桌面端内置的本地虚拟机**里，所以它动的是那台虚拟机，
// 你自己手边的电脑照常是你的。这张卡只如实汇报两件事：配对没有、桌面网关有没有回过进度。
// 桌面网关（Net.kt 的 DesktopLink）目前只有 /api/phone/progress 这一条通道，
// **没有**任何 VM 状态 / 电源 / 快照 RPC，所以这里不显示假在线、假 CPU、假进度条：
// 拿不到字段就写「待桌面端开启」，而不是画一条绿的。
// ─────────────────────────────────────────────────────────────────────────────
@Composable
private fun LocalVmCard(b: HomeBlocks) {
    val mq = LocalMq.current
    val mode = LocalWorkMode.current
    val spec = specOf(mode)
    val scope = rememberCoroutineScope()
    val clipboard = LocalClipboardManager.current
    val nav = b.nav
    val d = b.model.desktop
    val pct = d.progress?.percent?.let { it / 100f }
    val running = d.paired && pct != null && pct < 1f
    val statusText = when {
        !d.paired -> "未配对"
        d.notice.isNotEmpty() -> "读取失败"
        d.busy -> "查询中"
        d.lastSync == 0L -> "待桌面端开启"
        running -> "虚拟机在跑"
        else -> "已连桌面"
    }
    val vmStatusColor = when {
        !d.paired -> mq.textFaint
        d.notice.isNotEmpty() -> Strike
        d.busy -> Amber
        d.lastSync > 0L -> Green
        else -> mq.textFaint
    }
    val body = when {
        !d.paired -> "配对的桌面端里住着你的虚拟机。Mallow 要点鼠标、跑命令都在那台虚拟机里，你手边的电脑照常归你用。"
        d.busy -> "正在读桌面网关的回执…"
        d.lastSync == 0L -> "已拿到配对凭据，但桌面端还没回过进度。把桌面端打开、确认 USB 端口转发（adb reverse tcp:18790 tcp:18790），虚拟机控制台在桌面端里开。"
        running -> "虚拟机控制台在桌面端打开 · 桌面正在跑：${d.progressText()}"
        else -> "已连桌面 · 虚拟机控制台在桌面端打开（上次回执 ${fmtTime(d.lastSync, "MM月dd日 HH:mm")}）。本机只读状态，不替它开工。"
    }
    MqCard(tone = if (mq.dark) mq.surfaceAlt else mq.accentSoft) {
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            Box(
                Modifier.size(40.dp).clip(RoundedCornerShape(CornerSmall))
                    .background(spec.accentFor(mq.dark).copy(alpha = if (mq.dark) 0.20f else 0.14f)),
                contentAlignment = Alignment.Center,
            ) { Icon(Icons.Rounded.DesktopWindows, null, Modifier.size(20.dp), tint = spec.accentFor(mq.dark)) }
            Spacer(Modifier.width(12.dp))
            Column(Modifier.weight(1f)) {
                Text("本地虚拟机", style = spec.decorate(MaterialTheme.typography.titleMedium).copy(fontWeight = androidx.compose.ui.text.font.FontWeight.SemiBold), color = mq.text)
                Text("跑在配对的桌面端里", style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
            }
            StatusChip(statusText, vmStatusColor)
        }
        Spacer(Modifier.height(10.dp))
        Text(body, style = MaterialTheme.typography.bodySmall, color = mq.textSoft)
        Spacer(Modifier.height(14.dp))
        Row(verticalAlignment = Alignment.CenterVertically) {
            if (d.paired) {
                GhostButton("刷新状态", { scope.launch { d.refresh() } }, Modifier.weight(1f), icon = Icons.Rounded.Refresh)
                Spacer(Modifier.width(10.dp))
                GhostButton("配对详情", { nav.go(Route.Pairing) }, Modifier.weight(1f))
            } else {
                GhostButton("去配对", { nav.go(Route.Pairing) }, Modifier.weight(1f), icon = Icons.Rounded.Link)
                Spacer(Modifier.width(10.dp))
                GhostButton(
                    "复制配对说明",
                    {
                        clipboard.setText(AnnotatedString(VM_PAIRING_NOTE))
                        nav.snack = "配对说明已复制，可以贴到电脑上看"
                    },
                    Modifier.weight(1f), icon = Icons.Rounded.VpnKey,
                )
            }
            if (d.paired && pct != null && running) {
                Spacer(Modifier.width(10.dp))
                ProgressRing(pct, 40.dp, 4.dp, spec.accentFor(mq.dark))
            }
        }
        if (d.notice.isNotEmpty()) {
            Spacer(Modifier.height(10.dp))
            Text(d.notice, style = MaterialTheme.typography.bodySmall, color = Strike)
        }
        Spacer(Modifier.height(10.dp))
        Row(
            Modifier.fillMaxWidth().clip(RoundedCornerShape(CornerTile)).clickableNoRipple { nav.go(Route.Team) }.padding(vertical = 6.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text("团队成员与交接 ›", style = MaterialTheme.typography.labelSmall, color = mq.accent)
            Spacer(Modifier.weight(1f))
            Text("${b.model.members.size} 人", style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
        }
    }
    Spacer(Modifier.height(12.dp))
}

/** 复制给桌面端看的说明——和 Brain 的配对引导同一套事实，不另编流程。 */
private const val VM_PAIRING_NOTE = "Marguerite 手机 ↔ 桌面端配对\n" +
    "1) 打开桌面工作台，在「会话」页签发一个六位配对码；\n" +
    "2) 用 USB 连上手机并做端口转发：adb reverse tcp:18790 tcp:18790；\n" +
    "3) 在手机端「我的 → 桌面配对」输入配对码。\n" +
    "配对后，智能体的电脑操控跑在桌面端内置的本地虚拟机里，不影响你用自己的电脑。"

/** 快捷入口的图标：key 与 Logic.kt 的 [homeMoreEntries] 一一对应，新增 key 必须在这里落一支图标。 */
fun homeEntryIcon(key: String): androidx.compose.ui.graphics.vector.ImageVector = when (key) {
    "me" -> Icons.Rounded.Person
    "skills" -> Icons.Rounded.Extension
    "mcp" -> Icons.Rounded.Dns
    "life" -> Icons.Rounded.CalendarMonth
    else -> Icons.Rounded.Folder
}

@Composable
fun QuickAction(icon: androidx.compose.ui.graphics.vector.ImageVector, label: String, modifier: Modifier = Modifier, onClick: () -> Unit) {
    val mq = LocalMq.current
    Column(modifier.lifted(RoundedCornerShape(CornerBubble), 8.dp).clip(RoundedCornerShape(CornerBubble)).background(mq.surface).clickableNoRipple(onClick).padding(vertical = 14.dp), horizontalAlignment = Alignment.CenterHorizontally) {
        Icon(icon, null, Modifier.size(22.dp), tint = mq.accent)
        Spacer(Modifier.height(8.dp))
        Text(label, style = MaterialTheme.typography.labelSmall, color = mq.text)
    }
}

@Composable
fun TaskRow(t: app.marguerite.phone.Task, onClick: () -> Unit) {
    val mq = LocalMq.current
    val overdue = t.due > 0 && t.due < now() && t.status != Status.DONE
    MqCard(onClick = onClick, padding = 14.dp) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Box(Modifier.size(10.dp).clip(RoundedCornerShape(CornerHairline)).background(statusColor(t.status)))
            Spacer(Modifier.width(12.dp))
            Column(Modifier.weight(1f)) {
                Text(t.title, style = MaterialTheme.typography.titleSmall, color = mq.text, maxLines = 2)
                Spacer(Modifier.height(4.dp))
                Row(verticalAlignment = Alignment.CenterVertically) {
                    if (t.project.isNotBlank()) { Tag(t.project); Spacer(Modifier.width(8.dp)) }
                    if (t.due > 0) { Icon(Icons.Rounded.Schedule, null, Modifier.size(14.dp), tint = if (overdue) Red else mq.textFaint); Spacer(Modifier.width(3.dp)); Text(fmtTime(t.due), style = MaterialTheme.typography.labelSmall, color = if (overdue) Red else mq.textSoft); Spacer(Modifier.width(8.dp)) }
                    if (t.steps.isNotEmpty()) Text("${t.steps.count { it.done }}/${t.steps.size}", style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
                }
            }
            Spacer(Modifier.width(8.dp)); StatusChip(t.status, statusColor(t.status))
        }
    }
}
