package app.marguerite.phone.ui

import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.togetherWith
import androidx.compose.animation.core.tween
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.NavigationBarItemDefaults
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Assignment
import androidx.compose.material.icons.rounded.FactCheck
import androidx.compose.material.icons.rounded.Home
import androidx.compose.material.icons.rounded.Person
import androidx.compose.material.icons.automirrored.rounded.Chat
import app.marguerite.phone.AppModel
import app.marguerite.phone.R

sealed class Route(val key: String) {
    data object Home : Route("home")
    data object Chat : Route("chat")
    data object Tasks : Route("tasks")
    data object Evidence : Route("evidence")
    data object Me : Route("me")
    data class TaskDetail(val id: String) : Route("task")
    data object Pairing : Route("pairing")
    data object Memory : Route("memory")
    data object Skills : Route("skills")
    data object Market : Route("market")
    data object Files : Route("files")
    data object Team : Route("team")
    data object Life : Route("life")
    data object Settings : Route("settings")
    data object Account : Route("account")
    data object About : Route("about")
}

val tabs = listOf(
    Triple(Route.Home, Icons.Rounded.Home, "首页"),
    Triple(Route.Chat, Icons.AutoMirrored.Rounded.Chat, "会话"),
    Triple(Route.Tasks, Icons.Rounded.Assignment, "任务"),
    Triple(Route.Evidence, Icons.Rounded.FactCheck, "证据"),
    Triple(Route.Me, Icons.Rounded.Person, "我的")
)

class Navigator {
    val stack = mutableStateListOf<Route>()
    var current: Route by mutableStateOf(Route.Home)
        private set
    var snack by mutableStateOf("")
    val isTab: Boolean get() = tabs.any { it.first::class == current::class }
    fun go(route: Route) { if (route != current) { stack.add(current); current = route } }
    fun tab(route: Route) { stack.clear(); current = route }
    fun pop(): Boolean { if (stack.isEmpty()) return false; current = stack.removeAt(stack.lastIndex); return true }
}

@Composable
fun MargueriteApp(model: AppModel) {
    val context = LocalContext.current
    MargueriteTheme(model.theme) {
        if (!model.onboarded) { Onboarding(model, context); return@MargueriteTheme }
        val nav = remember { Navigator() }
        val mq = LocalMq.current
        BackHandler(enabled = nav.stack.isNotEmpty()) { nav.pop() }
        Scaffold(
            containerColor = mq.ground,
            snackbarHost = {
                val host = remember { SnackbarHostState() }
                LaunchedEffect(nav.snack) { if (nav.snack.isNotEmpty()) { host.showSnackbar(nav.snack); nav.snack = "" } }
                SnackbarHost(host)
            },
            bottomBar = {
                if (nav.isTab) {
                    NavigationBar(containerColor = mq.surface, tonalElevation = 0.dp) {
                        tabs.forEach { (route, icon, label) ->
                            val selected = nav.current::class == route::class
                            NavigationBarItem(
                                selected = selected, onClick = { nav.tab(route) },
                                icon = { Icon(icon, contentDescription = label) },
                                label = { Text(label, style = MaterialTheme.typography.labelSmall) },
                                colors = NavigationBarItemDefaults.colors(
                                    selectedIconColor = mq.accent, selectedTextColor = mq.accent, indicatorColor = mq.accent.copy(alpha = if (mq.dark) 0.16f else 0.12f),
                                    unselectedIconColor = mq.textFaint, unselectedTextColor = mq.textFaint
                                )
                            )
                        }
                    }
                }
            }
        ) { padding ->
            AnimatedContent(
                targetState = nav.current, modifier = Modifier.fillMaxSize().padding(padding), label = "route",
                transitionSpec = {
                    if (nav.isTab && targetState::class in tabs.map { it.first::class }) fadeIn(tween(200)) + scaleIn(initialScale = 0.985f, animationSpec = tween(220)) togetherWith fadeOut(tween(120))
                    else (slideInHorizontally(tween(280)) { it / 5 } + fadeIn(tween(200))) togetherWith (slideOutHorizontally(tween(220)) { -it / 7 } + fadeOut(tween(160)))
                }
            ) { route ->
                when (route) {
                    is Route.Home -> HomeScreen(model, nav)
                    is Route.Chat -> ChatScreen(model, nav)
                    is Route.Tasks -> TasksScreen(model, nav)
                    is Route.Evidence -> EvidenceScreen(model, nav)
                    is Route.Me -> ProfileScreen(model, nav)
                    is Route.TaskDetail -> TaskDetailScreen(model, nav, route.id)
                    Route.Pairing -> PairingScreen(model, nav)
                    Route.Memory -> MemoryScreen(model, nav)
                    Route.Skills -> SkillsScreen(model, nav)
                    Route.Market -> MarketScreen(model, nav)
                    Route.Files -> FilesScreen(model, nav)
                    Route.Team -> TeamScreen(model, nav)
                    Route.Life -> LifeScreen(model, nav)
                    Route.Settings -> SettingsScreen(model, nav)
                    Route.Account -> AccountScreen(model, nav)
                    Route.About -> AboutScreen(model, nav)
                }
            }
        }
    }
}


