package app.marguerite.phone.ui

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
import androidx.compose.material.icons.rounded.Tune
import androidx.compose.material.icons.rounded.VpnKey
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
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
import app.marguerite.phone.BridgeCtl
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
    // APP 不做工作台模式：首页使用固定卡片顺序和品牌色，不读取旧 work_mode。
    val context = LocalContext.current
    var quickTask by remember { mutableStateOf(false) }
    var quickMemory by remember { mutableStateOf(false) }
    // 仪表盘个性化（面板显隐 + 密度）：只影响呈现，落本机 prefs，随时可改。
    var dashPrefs by remember { mutableStateOf(DashboardPrefs.load(model.prefs)) }
    var dashSheet by remember { mutableStateOf(false) }
    // Mallow 养成（S3）：首访只记陪伴天数（缺席不清零），不计入成长值；摸头只记真实次数，也不计入成长值。
    // 成长值只由真实行为推得（已完成任务 / 已保存记忆 / 真实对话），口径见 MallowGrowth.pointsOf。
    var growth by remember { mutableStateOf(MallowGrowth.load(model.prefs)) }
    LaunchedEffect(Unit) { growth = MallowGrowth.recordVisit(model.prefs) }
    LaunchedEffect(Unit) {
        if (model.desktop.paired) {
            if (now() - model.desktop.lastSync > 30_000) model.desktop.refresh()
            // 运行环境状态只认网关的真实回包；进入首页时补一次读取，失败也会留痕。
            if (model.rpc.sandbox == null) model.rpc.refreshSandboxStatus()
        }
    }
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
    // 「桌面」瓣只读桌面在线域（心跳轴）；任务进度是另一条域，不参与判定，未知就传 null。
    val desktopActive = desktopLinkState(
        paired = model.desktop.paired,
        beating = BridgeCtl.running,
        beatOk = BridgeCtl.lastBeatOk,
        attempt = BridgeCtl.lastAttempt,
        beat = BridgeCtl.lastBeat,
        nowMs = now(),
    )
    val petals = attentionOf(model.tasks, model.evidence, model.memories, todayEvents, desktopActive, now())
    val nextDue = openTasks.filter { it.due > 0 }.minByOrNull { it.due }

    // 云海 hero 装饰层：延伸到状态栏之下、尾部渐隐到底色，不随内容滚动。
    val topInset = WindowInsets.statusBars.asPaddingValues().calculateTopPadding()
    val hero = if (mq.dark) listOf(CsNightTop, CsNightMid, CsNightHorizon) else listOf(CsSkyTop, CsSkyMid, CsHorizon)
    val h0 = hero[0]
    val h1 = hero[1]
    val h2 = hero[2]

    // 卡片入场：首页只播一次（标记存在 Navigator 上，切回 tab 不重播）。
    val introKey = "home:neutral"
    val animateCards = remember { nav.introPlayed[introKey] != true }
    LaunchedEffect(Unit) { if (animateCards) nav.introPlayed[introKey] = true }

    val blocks = HomeBlocks(model, nav, openTasks, doing, checkCount, nextDue, events, calendarOk, petals, Brain.briefing(model, todayEvents), growth)

    Box(Modifier.fillMaxSize()) {
    Box(
        Modifier.fillMaxWidth().offset { IntOffset(0, -topInset.roundToPx()) }
            .height(topInset + 236.dp)
            .background(Brush.verticalGradient(0.00f to h0, 0.46f to h1, 0.72f to h2, 1.00f to h2.copy(alpha = 0f))),
    ) {
        // 只保留云海渐变，不绘制任何工作台模式专属装饰。
    }
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState())) {
        Column(Modifier.fillMaxWidth().padding(horizontal = SpaceLg)) {
        Spacer(Modifier.height(SpaceXs))
        HomeReveal(0, animateCards) {
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                StatusChip(cloudCopy.badge, cloudToneColor(cloudCopy.tone))
                Spacer(Modifier.width(SpaceXsPlus))
                StatusChip(desktopCopy.badge, cloudToneColor(desktopCopy.tone))
                Spacer(Modifier.weight(1f))
                IconButton(onClick = { dashSheet = true }) {
                    Icon(Icons.Rounded.Tune, "自定义仪表盘", tint = mq.accent)
                }
            }
        }
        Spacer(Modifier.height(SpaceSmPlus))
            // 仿 muse 动态状态头像（Mallow 形象）：有任务进行 = 在笔记本上打字；
            // 深夜 23–5 点 = 打瞌睡；其余待机呼吸。只由真实信号驱动，不摆拍。
            val mallowState = when {
                doing.isNotEmpty() -> MallowState.WORKING
                Instant.ofEpochMilli(now()).atZone(ZoneId.systemDefault()).let { it.hour >= 23 || it.hour < 5 } -> MallowState.DOZING
                else -> MallowState.IDLE
        }
        // 顶部居中的角色头像 + 名字胶囊（参考图 113）；头像可点，摸头只记真实次数，不改变成长值。
        HomeReveal(1, animateCards) {
        Column(Modifier.fillMaxWidth(), horizontalAlignment = Alignment.CenterHorizontally) {
            MallowAvatar(
                64.dp,
                mallowState,
                Modifier.clickableNoRipple {
                    growth = MallowGrowth.recordPat(model.prefs)
                    nav.snack = "摸了摸 Mallow · 成长值不变"
                },
                outfit = MallowGrowth.latestOutfit(growth),
            )
            Spacer(Modifier.height(SpaceSm))
            val pillShape = RoundedCornerShape(50)
            Text(
                model.assistantName, style = MaterialTheme.typography.labelLarge, color = mq.text,
                modifier = Modifier
                    .then(if (mq.dark) Modifier else Modifier.shadow(8.dp, pillShape, clip = false, ambientColor = CardShadow, spotColor = CardShadow))
                    .clip(pillShape).background(mq.surface).padding(horizontal = SpaceLg, vertical = SpaceXsPlus),
            )
        }
        }
        Spacer(Modifier.height(SpaceXl))
        Text("${model.greeting()}，${model.userName}", style = MaterialTheme.typography.headlineMedium, color = mq.text, modifier = Modifier.align(Alignment.CenterHorizontally))
        Spacer(Modifier.height(SpaceSmPlus))
        // 简报气泡（参考图 113）：一句话说明今天的状态，内容全部来自本地真实数据。
        val briefingLine = when {
            doing.isNotEmpty() -> "${doing.size} 件事正在进行" + if (checkCount > 0) "，$checkCount 条证据待核验" else ""
            openTasks.isNotEmpty() -> "还有 ${openTasks.size} 件事没做完，先做哪一件？"
            else -> "今天还没有安排。记一条想法，或者把桌面配对。"
        }
        HomeReveal(2, animateCards) {
        Box(
            Modifier.fillMaxWidth().clip(RoundedCornerShape(CornerCard))
                .background(if (mq.dark) mq.surfaceAlt else mq.surface.copy(alpha = 0.74f))
                .border(1.dp, mq.line, RoundedCornerShape(CornerCard))
                .padding(horizontal = SpaceLg, vertical = SpaceMd)
        ) {
        Text(
            briefingLine,
            style = MaterialTheme.typography.bodyMedium, color = mq.textSoft
        )
        }
        }
        Spacer(Modifier.height(SpaceLg))

        // 可配置仪表盘（S1）：聚合时间线 / 完成环 / 计数瓦片 / Up next / 已完成 / 快捷动作。
        // 面板显隐与密度落本机 prefs；数据全部来自真实来源，不可得一律写未知。
        TodayDashboard(
            model = model,
            nav = nav,
            prefsState = dashPrefs,
            onNewTask = { quickTask = true },
            onNewMemory = { quickMemory = true },
            onCustomize = { dashSheet = true },
        )
        Spacer(Modifier.height(SpaceLg))

        // 卡片：同一批本机真实数据，按固定优先级展示，不按旧模式重排。
        homeCards().forEachIndexed { i, card ->
            key(card) {
                HomeReveal(i + 3, animateCards) {
                    HomeBlock(card, blocks, onNewTask = { quickTask = true }, onNewMemory = { quickMemory = true })
                }
            }
        }
        Spacer(Modifier.height(SpaceXxl))
        }
    }
    }
    if (quickTask) TaskEditorSheet(model, null, onWarn = { nav.snack = it }) { quickTask = false }
    if (quickMemory) MemoryEditorSheet(model, null) { quickMemory = false }
    if (dashSheet) DashboardSettingsSheet(
        state = dashPrefs,
        onChange = { next -> dashPrefs = next; DashboardPrefs.save(model.prefs, next) },
        onDismiss = { dashSheet = false },
    )
}

/** 入场包装：首次进入时逐项淡入上移，之后直接渲染内容不再播。 */
@Composable
private fun HomeReveal(index: Int, animate: Boolean, content: @Composable () -> Unit) {
    if (animate) StaggeredReveal(index, content = content) else content()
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
            // Mallow 养成卡（S3）：阶段/成长值/陪伴天数/进度/已解锁装扮。
            // 成长值只由真实行为推得（已完成任务 / 已保存记忆 / 真实对话）；摸头与每日首访都不计入，也不造假进度。
            MqCard {
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    Text(
                        "Mallow · ${MallowGrowth.stageLabel(MallowGrowth.stageFor(b.growth))}",
                        style = MaterialTheme.typography.titleSmall, color = mq.text,
                    )
                    Spacer(Modifier.weight(1f))
                    Text(
                        "成长值 ${b.growth.affection} · 陪伴 ${b.growth.streakDays} 天",
                        style = MaterialTheme.typography.labelMedium, color = mq.textSoft,
                    )
                }
                Spacer(Modifier.height(SpaceSm))
                Box(
                    Modifier.fillMaxWidth().height(6.dp)
                        .clip(RoundedCornerShape(CornerHairline)).background(mq.line),
                ) {
                    Box(
                        Modifier.fillMaxWidth(MallowGrowth.progressFor(b.growth)).height(6.dp)
                            .clip(RoundedCornerShape(CornerHairline)).background(mq.accent),
                    )
                }
                Spacer(Modifier.height(SpaceSm))
                val unlocked = MallowGrowth.deriveUnlockedOutfits(b.growth)
                Text(
                    if (unlocked.isEmpty()) "装扮还没解锁：完成任务、保存记忆、真实对话都会让成长值上涨。"
                    else "已解锁装扮：" + unlocked.joinToString("、") { MallowGrowthCopy.outfitLabel(it) },
                    style = MaterialTheme.typography.labelMedium, color = mq.textSoft,
                )
            }
            Spacer(Modifier.height(SpaceMd))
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
                    Spacer(Modifier.height(SpaceXsPlus))
                    Text(
                        nextDue.title,
                        style = MaterialTheme.typography.titleMedium, color = mq.text,
                    )
                    Spacer(Modifier.height(SpaceSm))
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Text(
                            if (daysLeft >= 0) "$daysLeft" else "0",
                            style = MaterialTheme.typography.headlineMedium, color = mq.accent,
                        )
                        Spacer(Modifier.width(SpaceXsPlus))
                        Text(
                            if (daysLeft >= 0) "天后到期" else "今天到期",
                            style = MaterialTheme.typography.bodyMedium, color = mq.textSoft,
                        )
                    }
                    if (nextDue.steps.isNotEmpty()) {
                        Spacer(Modifier.height(SpaceSm))
                        Row(horizontalArrangement = Arrangement.spacedBy(SpaceXsPlus), modifier = Modifier.horizontalScrollRow()) {
                            nextDue.steps.take(7).forEachIndexed { i, s ->
                                Text(
                                    "${i + 1} ${s.text.take(8)}",
                                    style = MaterialTheme.typography.labelSmall,
                                    color = if (s.done) mq.accent else mq.textSoft,
                                    modifier = Modifier.clip(RoundedCornerShape(CornerChip)).background(mq.surfaceAlt).padding(horizontal = SpaceSm, vertical = SpaceXs),
                                )
                            }
                        }
                    }
                }
                Spacer(Modifier.height(SpaceMd))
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
            Spacer(Modifier.height(SpaceMd))
        }

        HomeCard.DAISY -> {
            // 安静雏菊：六瓣 = 今天要你看的六件事；全暗就是「今天很安静」
            QuietDaisyCard(b.petals, onPetal = { p -> p.route?.let(nav::go) })
            Spacer(Modifier.height(SpaceMd))
        }

        HomeCard.BRIEFING -> {
            BriefingCard(b.briefingText, onNoEngine = { nav.snack = "这台设备没有可用的语音引擎，看文字版吧" })
            Spacer(Modifier.height(SpaceLg))
        }

        HomeCard.QUICK -> {
            // Quick actions
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(SpaceSmPlus)) {
                QuickAction(Icons.Rounded.AddTask, "新建任务", Modifier.weight(1f), onNewTask)
                QuickAction(Icons.Rounded.EditNote, "记一条", Modifier.weight(1f), onNewMemory)
                QuickAction(Icons.AutoMirrored.Rounded.FactCheck, "加证据", Modifier.weight(1f)) { nav.go(Route.Evidence) }
                QuickAction(Icons.Rounded.Forum, "新会话", Modifier.weight(1f)) { model.newSession("与 ${model.assistantName} 的对话"); nav.go(Route.Chat) }
            }
            // 第二行「工作台与账户」：入口表来自 Logic.kt 的 homeMoreEntries()（纯数据，LogicTest 对账）。
            // 补这一段是为了收口 ACCEPTANCE C-2/C-4：1.3.0 把底栏「我的」换成 Mallow 后，
            // Me / Skills / MCP 整簇、以及日历授权后的生活渠道都没有导航入口。
            // 底栏五支柱与上方中性首页卡片都不动 —— 只补入口，不改 IA。
            Spacer(Modifier.height(SpaceMd))
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                Text("工作台与账户", style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
                Spacer(Modifier.width(SpaceSmPlus))
                Box(Modifier.width(1.dp).height(12.dp).background(mq.line))
                Spacer(Modifier.width(SpaceSmPlus))
                // 这一行的四个入口里，只有 Skills / MCP 的开关在网关就绪时会写回桌面网关
                // （skills.setEnabled、mcp.servers.setEnabled/add/remove）；其余是本机数据。
                Text("本机数据留在本机；Skills 与 MCP 的开关在网关就绪时写回桌面网关", style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
            }
            Spacer(Modifier.height(SpaceSm))
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(SpaceSmPlus)) {
                homeMoreEntries().forEach { e ->
                    QuickAction(homeEntryIcon(e.key), e.label, Modifier.weight(1f)) { nav.go(e.route) }
                }
            }
            Spacer(Modifier.height(SpaceXl))
        }

        HomeCard.TASKS -> {
            SectionLabel("今天") {
                if (b.openTasks.isNotEmpty()) Text("全部", style = MaterialTheme.typography.labelSmall, color = mq.accent, modifier = Modifier.clickableNoRipple { nav.go(Route.Tasks) })
            }
            Spacer(Modifier.height(SpaceSm))
            if (b.openTasks.isEmpty()) {
                MqCard { Text("还没有任务。点「新建任务」，或者直接在会话里说「提醒我明天交稿」。", style = MaterialTheme.typography.bodySmall, color = mq.textSoft) }
            } else {
                b.openTasks.take(4).forEach { t -> TaskRow(t) { nav.go(Route.TaskDetail(t.id)) }; Spacer(Modifier.height(SpaceSm)) }
            }
            Spacer(Modifier.height(SpaceLg))
        }

        HomeCard.PENDING -> {
            if (b.checkCount > 0) {
                SectionLabel("待核验 · ${b.checkCount}") { Text("去核验", style = MaterialTheme.typography.labelSmall, color = Strike, modifier = Modifier.clickableNoRipple { nav.go(Route.Evidence) }) }
                Spacer(Modifier.height(SpaceSm))
                model.evidence.filter { it.trust == Trust.CHECK }.take(2).forEach { e ->
                    MqCard(tone = mq.surfaceAlt, onClick = { nav.go(Route.Evidence) }) {
                        Text(e.title, style = MaterialTheme.typography.titleSmall, color = mq.text, maxLines = 2)
                        Spacer(Modifier.height(SpaceXs))
                        Row(verticalAlignment = Alignment.CenterVertically) { Tag(e.kind); Spacer(Modifier.width(SpaceSm)); StatusChip(Trust.CHECK, Strike) }
                    }
                    Spacer(Modifier.height(SpaceSm))
                }
            }
        }

        HomeCard.SCHEDULE -> {
            // 生活渠道的入口不随日历权限变化（ACCEPTANCE C-4）：未授权时下面那张卡本身是入口，
            // 已授权后日程卡变成纯展示，所以标题行常驻一条入口，任何权限状态下都走得到。
            SectionLabel("日程") {
                Text("生活渠道 ›", style = MaterialTheme.typography.labelSmall, color = mq.accent, modifier = Modifier.clickableNoRipple { nav.go(Route.Life) })
            }
            Spacer(Modifier.height(SpaceSm))
            if (!b.calendarOk) {
                MqCard(tone = mq.surfaceAlt, onClick = { nav.go(Route.Life) }) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Icon(Icons.Rounded.CalendarMonth, null, Modifier.size(20.dp), tint = mq.accent)
                        Spacer(Modifier.width(SpaceMd))
                        Text("授权日历后，这里显示今天的安排。", style = MaterialTheme.typography.bodySmall, color = mq.textSoft)
                    }
                }
            } else if (b.events.isEmpty()) MqCard(tone = mq.surfaceAlt) { Text("接下来三天没有日程。", style = MaterialTheme.typography.bodySmall, color = mq.textSoft) }
            else b.events.take(3).forEach { e ->
                MqCard(tone = mq.surfaceAlt, padding = 14.dp) {
                    Text(fmtTime(e.begin, "MM月dd日 HH:mm") + (if (!e.location.isNullOrBlank()) " · " + e.location else ""), style = MaterialTheme.typography.labelSmall, color = mq.accent)
                    Spacer(Modifier.height(SpaceXs)); Text(e.title, style = MaterialTheme.typography.bodyMedium, color = mq.text)
                }
                Spacer(Modifier.height(SpaceSm))
            }
            Spacer(Modifier.height(SpaceLg))
        }

        HomeCard.MEMORY -> {
            if (model.memories.isNotEmpty()) {
                SectionLabel("最近记住的") { Text("全部", style = MaterialTheme.typography.labelSmall, color = mq.accent, modifier = Modifier.clickableNoRipple { nav.go(Route.MemoryAll()) }) }
                Spacer(Modifier.height(SpaceSm))
                model.memories.take(2).forEach { m ->
                    MqCard(tone = mq.surfaceAlt, onClick = { nav.go(Route.MemoryAll()) }) {
                        Text(m.text, style = MaterialTheme.typography.bodyMedium, color = mq.text, maxLines = 3)
                        Spacer(Modifier.height(SpaceXsPlus)); Row { Tag(m.tag); Spacer(Modifier.width(SpaceSm)); Text(fmtTime(m.created, "MM月dd日"), style = MaterialTheme.typography.labelSmall, color = mq.textFaint) }
                    }
                    Spacer(Modifier.height(SpaceSm))
                }
            }
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// 本地运行环境卡（1.4.0 · 交付 B；2026-12-10 修「任务进度冒充虚拟机状态」）
//
// 状态唯一来源：网关 `sandbox.status`（core/src/gateway/sandbox.rs；设备令牌 Observe 档已开放，
// 见 core/src/node/scope_map.rs）。历史缺陷是拿 /api/phone/progress 的 percent<100
// 推断「虚拟机在跑」——任务进度不是运行环境状态，已移除；没有真实回包就写「未知（未接通）」。
// 任务进度仍展示，但单独成段并标明只来自 /api/phone/progress，不参与状态判定。
// ─────────────────────────────────────────────────────────────────────────────
@Composable
private fun LocalVmCard(b: HomeBlocks) {
    val mq = LocalMq.current
    val scope = rememberCoroutineScope()
    val clipboard = LocalClipboardManager.current
    val nav = b.nav
    val d = b.model.desktop
    val rpc = b.model.rpc
    val copy = sandboxCopy(rpc.sandbox, d.paired, d.busy || rpc.sandboxBusy)
    val toneColor = when (copy.tone) {
        SandboxTone.READY -> Green
        SandboxTone.OFF -> Amber
        SandboxTone.BAD -> Strike
        SandboxTone.UNKNOWN -> mq.textFaint
    }
    // 桌面控制台由网关在 /control/ 托管；手机端没有跳转协议，只能复制地址。
    val consoleUrl = desktopConsoleUrl(d.origin)
    MqCard(tone = if (mq.dark) mq.surfaceAlt else mq.accentSoft) {
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            Box(
                Modifier.size(40.dp).clip(RoundedCornerShape(CornerSmall))
                    .background(mq.accent.copy(alpha = if (mq.dark) 0.20f else 0.14f)),
                contentAlignment = Alignment.Center,
            ) { Icon(Icons.Rounded.DesktopWindows, null, Modifier.size(20.dp), tint = mq.accent) }
            Spacer(Modifier.width(SpaceMd))
            Column(Modifier.weight(1f)) {
                Text("本地虚拟机", style = MaterialTheme.typography.titleMedium.copy(fontWeight = androidx.compose.ui.text.font.FontWeight.SemiBold), color = mq.text)
                Text("跑在配对的桌面端里", style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
            }
            StatusChip(copy.badge, toneColor)
        }
        Spacer(Modifier.height(SpaceSmPlus))
        Text(copy.body, style = MaterialTheme.typography.bodySmall, color = mq.textSoft)
        val probedAt = rpc.sandbox?.checkedAt ?: 0L
        if (probedAt > 0L) {
            Spacer(Modifier.height(SpaceXsPlus))
            Text("上次读取 sandbox.status：${fmtTime(probedAt, "MM月dd日 HH:mm")}", style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
        }
        Spacer(Modifier.height(SpaceMd))
        Row(verticalAlignment = Alignment.CenterVertically) {
            if (d.paired) {
                GhostButton(
                    "读取状态",
                    { scope.launch { d.refresh(); rpc.refreshSandboxStatus() } },
                    Modifier.weight(1f),
                    icon = Icons.Rounded.Refresh,
                )
                Spacer(Modifier.width(SpaceSmPlus))
                GhostButton("配对详情", { nav.go(Route.Pairing) }, Modifier.weight(1f))
            } else {
                GhostButton("去配对", { nav.go(Route.Pairing) }, Modifier.weight(1f), icon = Icons.Rounded.Link)
                Spacer(Modifier.width(SpaceSmPlus))
                GhostButton(
                    "复制配对说明",
                    {
                        clipboard.setText(AnnotatedString(VM_PAIRING_NOTE))
                        nav.snack = "配对说明已复制，可以贴到电脑上看"
                    },
                    Modifier.weight(1f), icon = Icons.Rounded.VpnKey,
                )
            }
        }
        Spacer(Modifier.height(SpaceMd))
        // 任务进度单独一段：它只说明桌面端最近回执的任务做到哪，和运行环境状态无关。
        Text("任务进度（与运行环境状态无关，来自 /api/phone/progress）", style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
        Spacer(Modifier.height(SpaceHairline))
        Text(
            d.progressText() + if (d.lastSync > 0) " · 回读于 ${fmtTime(d.lastSync, "MM月dd日 HH:mm")}" else "",
            style = MaterialTheme.typography.bodySmall, color = mq.textSoft,
        )
        Spacer(Modifier.height(SpaceMd))
        Row(
            Modifier.fillMaxWidth().clip(RoundedCornerShape(CornerTile)).clickableNoRipple {
                clipboard.setText(AnnotatedString(consoleUrl))
                nav.snack = "桌面控制台地址已复制：$consoleUrl"
            }.padding(vertical = SpaceXsPlus),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text("复制桌面控制台地址 ›", style = MaterialTheme.typography.labelSmall, color = mq.accent)
            Spacer(Modifier.weight(1f))
            Text("本机无跳转协议", style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
        }
        Text("虚拟机控制台请在桌面端工作台打开：$consoleUrl", style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
        if (d.notice.isNotEmpty()) {
            Spacer(Modifier.height(SpaceSmPlus))
            Text(d.notice, style = MaterialTheme.typography.bodySmall, color = Strike)
        }
        Spacer(Modifier.height(SpaceSmPlus))
        Row(
            Modifier.fillMaxWidth().clip(RoundedCornerShape(CornerTile)).clickableNoRipple { nav.go(Route.Team) }.padding(vertical = SpaceXsPlus),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text("团队成员与交接 ›", style = MaterialTheme.typography.labelSmall, color = mq.accent)
            Spacer(Modifier.weight(1f))
            Text("${b.model.members.size} 人", style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
        }
    }
    Spacer(Modifier.height(SpaceMd))
}

/** 复制给桌面端看的说明——入口与首页「本地虚拟机」卡的实际按钮一致（ACCEPTANCE C-3），不另编流程。 */
private const val VM_PAIRING_NOTE = "Marguerite 手机 ↔ 桌面端配对\n" +
    "1) 打开桌面工作台，在「会话」页签发一个六位配对码；\n" +
    "2) 用 USB 连上手机并做端口转发：adb reverse tcp:18790 tcp:18790；\n" +
    "3) 在手机端首页「本地虚拟机」卡点「去配对」输入配对码（配对后该卡变成「配对详情」）。\n" +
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
    Column(modifier.lifted(RoundedCornerShape(CornerBubble), 8.dp).clip(RoundedCornerShape(CornerBubble)).background(mq.surface).clickableNoRipple(onClick).padding(vertical = SpaceLg), horizontalAlignment = Alignment.CenterHorizontally) {
        Icon(icon, null, Modifier.size(22.dp), tint = mq.accent)
        Spacer(Modifier.height(SpaceSm))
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
            Spacer(Modifier.width(SpaceMd))
            Column(Modifier.weight(1f)) {
                Text(t.title, style = MaterialTheme.typography.titleSmall, color = mq.text, maxLines = 2)
                Spacer(Modifier.height(SpaceXs))
                Row(verticalAlignment = Alignment.CenterVertically) {
                    if (t.project.isNotBlank()) { Tag(t.project); Spacer(Modifier.width(SpaceSm)) }
                    if (t.due > 0) { Icon(Icons.Rounded.Schedule, null, Modifier.size(14.dp), tint = if (overdue) Red else mq.textFaint); Spacer(Modifier.width(SpaceXs)); Text(fmtTime(t.due), style = MaterialTheme.typography.labelSmall, color = if (overdue) Red else mq.textSoft); Spacer(Modifier.width(SpaceSm)) }
                    if (t.steps.isNotEmpty()) Text("${t.steps.count { it.done }}/${t.steps.size}", style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
                }
            }
            Spacer(Modifier.width(SpaceSm)); StatusChip(t.status, statusColor(t.status))
        }
    }
}
