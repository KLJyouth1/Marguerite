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
import androidx.compose.foundation.shape.CircleShape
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

/** 通知 PendingIntent 的外部目标只允许映射到明确的一级路由，未知值不改变当前页。 */
fun routeForOpenTarget(target: String?): Route? = when (target) {
    "tasks" -> Route.Tasks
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
    /** 四支柱之「记忆」：文件夹总览 tab；全量列表在 MemoryAll。 */
    data object Memory : Route("memory")
    data class MemoryAll(val tag: String = "全部") : Route("memory-all")
    /** 四支柱之「Mallow」：角色/陪伴页 tab。 */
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

// 四支柱信息架构（视觉调研 2026-12-02 · muse.ai Today/任务/记忆/角色）：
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
}

/**
 * 悬浮胶囊底栏（2026-12-02 参照 muse 手机端截图）：白色圆角长条浮在内容之上，
 * 五个纯图标页签，选中项落在浅色圆角块里；文字标签转成语义描述供读屏使用。
 * 仅五个一级页签显示，子路由不显示。
 */
@Composable
fun FloatingDock(nav: Navigator) {
    val mq = LocalMq.current
    val mode = LocalWorkMode.current
    val spec = specOf(mode)
    val shape = RoundedCornerShape(CornerDock)
    // 选中块跟着当前模式走（Home = 品牌蓝，片场 = 琥珀，工程台 = 薄荷，书斋 = 棕褐）。
    // 颜色本身已在 MargueriteTheme 里做过渡，这里再给「选中/未选中」加一次淡入淡出，
    // 免得切 tab 时色块啪地跳过去。
    val onBg by animateColorAsState(
        if (mq.dark) mq.accent.copy(alpha = 0.18f) else mq.accentSoft,
        tween(260), label = "dockOnBg",
    )
    Box(
        Modifier.fillMaxWidth().navigationBarsPadding().padding(horizontal = 20.dp, vertical = 10.dp),
        contentAlignment = Alignment.Center,
    ) {
        Row(
            Modifier
                .fillMaxWidth()
                .then(if (mq.dark) Modifier else Modifier.shadow(14.dp, shape, clip = false, ambientColor = CardShadow, spotColor = CardShadow))
                .clip(shape)
                .background(mq.surface)
                .then(if (mq.dark) Modifier.border(1.dp, mq.line, shape) else Modifier)
                .padding(8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            tabs.forEach { (route, icon, label) ->
                val selected = nav.current::class == route::class
                val tint by animateColorAsState(if (selected) mq.accent else mq.textFaint, tween(240), label = "dockTint")
                val bg by animateColorAsState(if (selected) onBg else Color.Transparent, tween(240), label = "dockBg")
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
        // 模式色细标：底栏右上角一枚小点，切模式时这里先给一次反馈。
        Box(
            Modifier.align(Alignment.TopEnd).padding(top = 3.dp, end = 14.dp).size(6.dp)
                .clip(CircleShape).background(spec.accentFor(mq.dark)),
        )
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
    // 模式从 AppModel 起，往下由 MargueriteTheme 同时 provide LocalMq（已换装）与 LocalWorkMode，
    // 所以页面不需要一层层透传 mode。旧调用点仍可只传 model。
    MargueriteTheme(model.theme, model.workMode) {
        val nav = remember { Navigator() }
        val mq = LocalMq.current
        LaunchedEffect(openGeneration, model.onboarded) {
            if (openTarget != null && model.onboarded) {
                // 通知的 PendingIntent 只带目标，不伪造任务详情 id；从一级任务页返回栈底清晰。
                routeForOpenTarget(openTarget)?.let(nav::tab)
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
                // 只按路由做转场：模式切换靠 MargueriteTheme 里的强调层色过渡 + Home 自己的
                // 逐项重排动效来表达，不把整页销毁重建——否则切一次模式滚动位置就没了。
                targetState = nav.current,
                // 把 Scaffold 已占用的边距登记为已消费，页面里的 imePadding 才只补「键盘高出已占边距」的那一段。
                modifier = Modifier.fillMaxSize().padding(padding).consumeWindowInsets(padding), label = "route",
                transitionSpec = {
                    if (nav.isTab && targetState::class in tabs.map { it.first::class }) fadeIn(tween(220)) + scaleIn(initialScale = 0.985f, animationSpec = tween(240)) togetherWith fadeOut(tween(140))
                    else (slideInHorizontally(tween(280)) { it / 5 } + fadeIn(tween(200))) togetherWith (slideOutHorizontally(tween(220)) { -it / 7 } + fadeOut(tween(160)))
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


