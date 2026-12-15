package app.marguerite.phone.ui

import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.togetherWith
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.consumeWindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.isImeVisible
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.Assignment
import androidx.compose.material.icons.rounded.Folder
import androidx.compose.material.icons.rounded.LocalFlorist
import androidx.compose.material.icons.rounded.Today
import androidx.compose.material.icons.rounded.Person
import androidx.compose.material.icons.automirrored.rounded.Chat
import app.marguerite.phone.AppModel
import app.marguerite.phone.R

/** 通知 PendingIntent 的外部目标只允许映射到已有页面，未知值不猜测路由。 */
fun routeForOpenTarget(target: String?): Route? = when (target) {
    "tasks" -> Route.Tasks
    "connections" -> Route.Pairing
    else -> null
}

sealed class Route(val key: String) {
    data object Home : Route("home")
    data object Chat : Route("chat")
    data object Tasks : Route("tasks")
    data object Evidence : Route("evidence")
    /** 存单库（A2）：本机 OCR 生成的存单，发票样式 + 日志格式，附件只存本机 URI。 */
    data object Receipts : Route("receipts")
    /** 视频调研（A3）：每次用户明确授权的投屏抓帧 + 本机 OCR，结论落入存单库。 */
    data object VideoResearch : Route("video-research")
    /** 交接卡（A4）：文本/图片经系统分享器交给用户确认，不自动发送。 */
    data object Handoff : Route("handoff")
    data object Me : Route("me")
    data class TaskDetail(val id: String) : Route("task")
    data object Pairing : Route("pairing")
    /** 五支柱之「记忆」：文件夹总览 tab；全量列表在 MemoryAll。 */
    data object Memory : Route("memory")
    data class MemoryAll(val tag: String = "全部") : Route("memory-all")
    /** 五支柱之「Mallow」：角色/陪伴页 tab。 */
    data object Mallow : Route("mallow")
    data object Skills : Route("skills")
    /** Skills/MCP 的网关侧真页：列表全部来自 mcp.servers.list / status / tools.list。 */
    data object Mcp : Route("mcp")
    data object Market : Route("market")
    data object Files : Route("files")
    data object Team : Route("team")
    data object Life : Route("life")
    data object Settings : Route("settings")
    /** 系统授权中心（#15）：8 项能力逐项真实状态 + SAF 目录 + 应用枚举。 */
    data object Permissions : Route("permissions")
    data object Account : Route("account")
    data object About : Route("about")
}

// 五支柱信息架构（视觉调研 2026-12-02 · muse.ai Today/会话/任务/记忆/角色）：
// Today（晨间简报+倒计时+团队）/ 会话 / 任务（定时+推荐）/ 记忆（文件夹）/ Mallow（陪伴）。
// 证据与设置降为子路由，入口在 Today 卡与 Mallow 页内。
val tabs = listOf(
    Triple(Route.Home, Icons.Rounded.Today, "Today"),
    Triple(Route.Chat, Icons.AutoMirrored.Rounded.Chat, "会话"),
    Triple(Route.Tasks, Icons.AutoMirrored.Rounded.Assignment, "任务"),
    Triple(Route.Memory, Icons.Rounded.Folder, "记忆"),
    Triple(Route.Mallow, Icons.Rounded.LocalFlorist, "Mallow")
)

class Navigator {
    val stack = mutableStateListOf<Route>()
    var current: Route by mutableStateOf(Route.Home)
        private set
    var snack by mutableStateOf("")
    val isTab: Boolean get() = tabs.any { it.first::class == current::class }

    /**
     * 「这页的首屏入场动效已经播过了」。存在 Navigator 上而不是 remember 里，
     * 所以切走再切回 tab（composable 被 AnimatedContent 销毁重建）不会重播。
     */
    val introPlayed = mutableStateMapOf<String, Boolean>()

    fun go(route: Route) { if (route != current) { stack.add(current); current = route } }
    fun tab(route: Route) { stack.clear(); current = route }
    fun pop(): Boolean { if (stack.isEmpty()) return false; current = stack.removeAt(stack.lastIndex); return true }

    /** 通知是外部入口：一级任务页清旧栈；配对页必须落在会话 tab 之上，未知目标不动。 */
    fun openNotificationTarget(target: String?): Boolean = when (routeForOpenTarget(target)) {
        Route.Tasks -> {
            tab(Route.Tasks)
            true
        }
        Route.Pairing -> {
            tab(Route.Chat)
            go(Route.Pairing)
            true
        }
        else -> false
    }
}

/**
 * 悬浮胶囊底栏（2026-12-02 参照 muse 手机端截图）：白色圆角长条浮在内容之上，
 * 五个纯图标页签，选中项落在浅色圆角块里；文字标签转成语义描述供读屏使用。
 * 仅五个一级页签显示，子路由不显示。
 */
@Composable
fun FloatingDock(nav: Navigator) {
    val mq = LocalMq.current
    val shape = RoundedCornerShape(CornerDock)
    // 选中块只使用全局品牌强调色，不读取任何旧工作台模式。
    val onBg by animateColorAsState(
        if (mq.dark) mq.accent.copy(alpha = 0.18f) else mq.accentSoft,
        tween(MotionDock), label = "dockOnBg",
    )
    Box(
        Modifier.fillMaxWidth().navigationBarsPadding().padding(horizontal = SpaceLg, vertical = SpaceSmPlus),
        contentAlignment = Alignment.Center,
    ) {
        Row(
            Modifier
                .fillMaxWidth()
                .then(if (mq.dark) Modifier else Modifier.shadow(14.dp, shape, clip = false, ambientColor = CardShadow, spotColor = CardShadow))
                .clip(shape)
                .background(mq.surface)
                .then(if (mq.dark) Modifier.border(1.dp, mq.line, shape) else Modifier)
                .padding(SpaceSm),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            tabs.forEach { (route, icon, label) ->
                val selected = nav.current::class == route::class
                val tint by animateColorAsState(if (selected) mq.accent else mq.textFaint, tween(MotionBase), label = "dockTint")
                val bg by animateColorAsState(if (selected) onBg else Clear, tween(MotionBase), label = "dockBg")
                Box(
                    Modifier
                        .weight(1f)
                        .height(52.dp)
                        .clip(RoundedCornerShape(CornerMedium))
                        .background(bg)
                        .pressable(0.94f) { nav.tab(route) },
                    contentAlignment = Alignment.Center,
                ) {
                    Icon(icon, contentDescription = label, tint = tint, modifier = Modifier.size(26.dp))
                }
            }
        }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun MargueriteApp(
    model: AppModel,
    openTarget: String? = null,
    openGeneration: Int = 0,
    onOpenConsumed: () -> Unit = {},
) {
    val context = LocalContext.current
    MargueriteTheme(model.theme) {
        val nav = remember { Navigator() }
        val mq = LocalMq.current
        LaunchedEffect(openGeneration, model.onboarded) {
            if (openTarget != null && model.onboarded) {
                // 通知的 PendingIntent 只带目标，不伪造任务详情 id；未知值保留当前页并如实提示。
                if (!nav.openNotificationTarget(openTarget)) {
                    nav.snack = "无法打开这条通知的目标页面"
                }
                onOpenConsumed()
            }
        }
        if (!model.onboarded) {
            // 引导期也能进授权中心核对真实状态；同一个 Navigator，pop 之后自然回到引导页。
            BackHandler(enabled = nav.stack.isNotEmpty()) { nav.pop() }
            if (nav.current == Route.Permissions) {
                Column(Modifier.fillMaxSize().background(mq.ground).statusBarsPadding()) { PermissionCenterScreen(model, nav) }
            } else Onboarding(model, context, nav)
            return@MargueriteTheme
        }
        BackHandler(enabled = nav.stack.isNotEmpty()) { nav.pop() }
        // 软键盘弹出时收起悬浮底栏：否则输入框会被底栏的高度顶起，和键盘之间留出一段空隙。
        val imeVisible = WindowInsets.isImeVisible
        Scaffold(
            containerColor = mq.ground,
            snackbarHost = {
                val host = remember { SnackbarHostState() }
                LaunchedEffect(nav.snack) { if (nav.snack.isNotEmpty()) { host.showSnackbar(nav.snack); nav.snack = "" } }
                SnackbarHost(host)
            },
            bottomBar = { if (nav.isTab && !imeVisible) FloatingDock(nav) }
        ) { padding ->
            AnimatedContent(
                // 只按路由做转场；页面状态不依赖任何旧工作台模式。
                targetState = nav.current,
                // 把 Scaffold 已占用的边距登记为已消费，页面里的 imePadding 才只补「键盘高出已占边距」的那一段。
                modifier = Modifier.fillMaxSize().padding(padding).consumeWindowInsets(padding), label = "route",
                transitionSpec = {
                    if (nav.isTab && targetState::class in tabs.map { it.first::class }) fadeIn(tween(MotionQuick)) + scaleIn(initialScale = 0.985f, animationSpec = tween(MotionBase)) togetherWith fadeOut(tween(MotionTabExit))
                    else (slideInHorizontally(tween(MotionSlide)) { it / 5 } + fadeIn(tween(MotionFadeIn))) togetherWith (slideOutHorizontally(tween(MotionQuick)) { -it / 7 } + fadeOut(tween(MotionFast)))
                }
            ) { route ->
                when (route) {
                    is Route.Home -> HomeScreen(model, nav)
                    is Route.Chat -> ChatScreen(model, nav)
                    is Route.Tasks -> TasksScreen(model, nav)
                    is Route.Evidence -> EvidenceScreen(model, nav)
                    Route.Receipts -> ReceiptsScreen(nav)
                    Route.VideoResearch -> VideoResearchScreen(
                        onBack = { nav.pop() },
                        onOpenReceipts = { nav.go(Route.Receipts) },
                        onOpenPermissionCenter = { nav.go(Route.Permissions) },
                    )
                    Route.Handoff -> HandoffDeskScreen(nav)
                    is Route.Me -> ProfileScreen(model, nav)
                    is Route.TaskDetail -> TaskDetailScreen(model, nav, route.id)
                    Route.Pairing -> PairingScreen(model, nav)
                    Route.Memory -> MemoryHomeScreen(model, nav)
                    is Route.MemoryAll -> MemoryAllScreen(model, nav, route.tag)
                    Route.Mallow -> MallowScreen(model, nav)
                    Route.Skills -> SkillsScreen(model, nav)
                    Route.Mcp -> McpCatalogScreen(model, nav)
                    Route.Market -> MarketScreen(model, nav)
                    Route.Files -> FilesScreen(model, nav)
                    Route.Team -> TeamScreen(model, nav)
                    Route.Life -> LifeScreen(model, nav)
                    Route.Settings -> SettingsScreen(model, nav)
                    Route.Permissions -> PermissionCenterScreen(model, nav)
                    Route.Account -> AccountScreen(model, nav)
                    Route.About -> AboutScreen(model, nav)
                }
            }
        }
    }
}


