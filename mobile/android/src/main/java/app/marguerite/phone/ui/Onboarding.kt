package app.marguerite.phone.ui

import android.Manifest
import android.content.Context
import android.os.Build
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.ArrowBack
import androidx.compose.material.icons.rounded.AutoAwesome
import androidx.compose.material.icons.rounded.CalendarMonth
import androidx.compose.material.icons.rounded.Contacts
import androidx.compose.material.icons.rounded.Notifications
import androidx.compose.material.icons.rounded.PhotoLibrary
import androidx.compose.material.icons.rounded.Sms
import androidx.compose.material3.FilterChip
import androidx.compose.material3.FilterChipDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import app.marguerite.phone.AppModel
import app.marguerite.phone.Purposes
import kotlin.math.roundToInt
import kotlinx.coroutines.launch

/** 顶栏返回箭头的对侧占位：与 48dp 触控目标等宽，保证标题居中。几何尺寸，非节奏间距。 */
private val OnboardingTopBarBlock = 48.dp

/** iPhone-style setup: name the human, name the assistant, choose what to start with, preview permissions. */
@Composable
fun Onboarding(model: AppModel, context: Context, nav: Navigator) {
    val mq = LocalMq.current
    val scope = rememberCoroutineScope()
    val pages = ONBOARDING_STEPS
    val state = rememberPagerState(initialPage = 0) { pages }
    // 初值取自已保存的答案：全新安装时它们就是中性默认（空称呼 / 玛格丽特 / 不选方向）。
    var name by remember { mutableStateOf(model.userName) }
    var assistant by remember { mutableStateOf(model.assistantName) }
    var chosen by remember { mutableStateOf(model.purposes) }
    var permTick by remember { mutableStateOf(0) }
    val notify = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { permTick++ }
    // 跳过：不采纳本次草稿、不编造任何答案 —— 沿用已保存的值（全新安装即中性默认），直接进主界面，也不弹授权框。
    fun skip() {
        model.completeOnboarding(model.userName, model.assistantName, model.purposes)
        nav.snack = onboardingLandingNotice(model.userName, model.purposes)
    }
    fun finish() {
        model.completeOnboarding(name, assistant, chosen)
        nav.snack = onboardingLandingNotice(name, chosen)
        if (Build.VERSION.SDK_INT >= 33) notify.launch(Manifest.permission.POST_NOTIFICATIONS)
    }
    fun next() { if (state.currentPage < pages - 1) scope.launch { state.animateScrollToPage(state.currentPage + 1) } else finish() }

    Column(Modifier.fillMaxSize().background(mq.ground).statusBarsPadding().imePadding()) {
        // 顶栏：返回 / 进度 / 跳过。跳过在第 1 步就可见，之后每一步都在 —— 不把新用户困在问卷里。
        Row(Modifier.fillMaxWidth().padding(horizontal = SpaceSm), verticalAlignment = Alignment.CenterVertically) {
            if (state.currentPage > 0) {
                IconButton(onClick = { scope.launch { state.animateScrollToPage(state.currentPage - 1) } }) { Icon(Icons.AutoMirrored.Rounded.ArrowBack, "返回", tint = mq.textSoft) }
            } else Spacer(Modifier.size(OnboardingTopBarBlock))
            Text(
                onboardingProgressLabel(state.currentPage + 1, pages),
                style = MaterialTheme.typography.labelSmall,
                color = mq.textFaint,
                textAlign = TextAlign.Center,
                modifier = Modifier.weight(1f),
            )
            Text(
                "跳过",
                style = MaterialTheme.typography.labelLarge,
                color = mq.accent,
                modifier = Modifier.clip(RoundedCornerShape(CornerPill)).clickableNoRipple { skip() }
                    .padding(horizontal = SpaceLg, vertical = SpaceSm),
            )
        }
        HorizontalPager(state = state, modifier = Modifier.weight(1f), userScrollEnabled = false) { page ->
            // 每页入场：元素上移 12dp + 淡入，级差 80ms（动画关闭时 tween 归零、瞬间落位）。
            var shown by remember(page) { mutableStateOf(false) }
            LaunchedEffect(page) { shown = true }
            // 键盘弹出时外壳被 imePadding 压矮，页内容必须仍能滚到每一行（实测第 4 页的相册行与
            // 「系统授权」链接在键盘未收起时被挡住且无法到达）。
            Column(
                Modifier.fillMaxSize().padding(horizontal = SpaceXl).verticalScroll(rememberScrollState()),
                verticalArrangement = Arrangement.Center,
            ) {
                when (page) {
                    0 -> {
                        Reveal(0, shown) {
                            Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.Center) {
                                Box(contentAlignment = Alignment.Center) {
                                    DaisyMark(140.dp)
                                }
                            }
                        }
                        Spacer(Modifier.height(SpaceXxl))
                        Reveal(1, shown) { Text("你好，我是$assistant", style = MaterialTheme.typography.displayMedium, color = mq.text) }
                        Spacer(Modifier.height(SpaceMd))
                        Reveal(2, shown) { Text("一个替你记住、替你跟、替你把事做完的助理。手机上记录和提醒，桌面端研究与执行。", style = MaterialTheme.typography.bodyLarge, color = mq.textSoft) }
                        Spacer(Modifier.height(SpaceSmPlus))
                        Reveal(3, shown) { Text(ONBOARDING_HONEST_NOTE, style = MaterialTheme.typography.bodyMedium, color = mq.textSoft) }
                        Spacer(Modifier.height(SpaceSmPlus))
                        Reveal(4, shown) { Text("Marguerite · 手机端", style = MaterialTheme.typography.labelSmall, color = mq.textFaint) }
                    }
                    1 -> {
                        Reveal(0, shown) { Text("怎么称呼你？", style = MaterialTheme.typography.headlineMedium, color = mq.text) }
                        Spacer(Modifier.height(SpaceSmPlus))
                        Reveal(1, shown) { Text("可以留空，之后随时在设置里补上。", style = MaterialTheme.typography.bodyMedium, color = mq.textSoft) }
                        Spacer(Modifier.height(SpaceXl))
                        Reveal(2, shown) { MqField(name, { name = it.take(24) }, label = "你的称呼", placeholder = "例如：Daddy", singleLine = true, maxLines = 1) }
                    }
                    2 -> {
                        Reveal(0, shown) { Text("想给我取个名字？", style = MaterialTheme.typography.headlineMedium, color = mq.text) }
                        Spacer(Modifier.height(SpaceSmPlus))
                        Reveal(1, shown) { Text("默认叫玛格丽特，像一朵雏菊。随时可以改。", style = MaterialTheme.typography.bodyMedium, color = mq.textSoft) }
                        Spacer(Modifier.height(SpaceXl))
                        Reveal(2, shown) { MqField(assistant, { assistant = it.take(16) }, label = "助理的名字", placeholder = "玛格丽特") }
                    }
                    3 -> {
                        Reveal(0, shown) { Text("先从哪开始？", style = MaterialTheme.typography.headlineMedium, color = mq.text) }
                        Spacer(Modifier.height(SpaceSmPlus))
                        Reveal(1, shown) { Text("选几个方向，首页会优先放对应的东西。", style = MaterialTheme.typography.bodyMedium, color = mq.textSoft) }
                        Spacer(Modifier.height(SpaceXl))
                        Purposes.forEachIndexed { i, p ->
                            val on = p in chosen
                            Reveal(2 + i, shown) {
                                FilterChip(
                                    selected = on, onClick = { chosen = if (on) chosen - p else chosen + p }, label = { Text(p, style = MaterialTheme.typography.bodyMedium) },
                                    modifier = Modifier.fillMaxWidth().padding(vertical = SpaceXsPlus),
                                    colors = FilterChipDefaults.filterChipColors(containerColor = mq.surface, labelColor = mq.text, selectedContainerColor = mq.accent, selectedLabelColor = mq.onAccent, iconColor = mq.accent),
                                    leadingIcon = if (on) ({ Icon(Icons.Rounded.AutoAwesome, null, Modifier.size(18.dp)) }) else null
                                )
                            }
                        }
                    }
                    4 -> {
                        Reveal(0, shown) { Text("需要时再问我", style = MaterialTheme.typography.headlineMedium, color = mq.text) }
                        Spacer(Modifier.height(SpaceSmPlus))
                        Reveal(1, shown) { Text("这些只在 APP 内读取，读取结果不进网络请求；你自己粘进对话的那条会发出。用到时才申请，现在不连也行，之后随时能连。", style = MaterialTheme.typography.bodyMedium, color = mq.textSoft) }
                        Spacer(Modifier.height(SpaceLg))
                        val notif = if (Build.VERSION.SDK_INT >= 33) Manifest.permission.POST_NOTIFICATIONS else ""
                        val photos = if (Build.VERSION.SDK_INT >= 33) Manifest.permission.READ_MEDIA_IMAGES else Manifest.permission.READ_EXTERNAL_STORAGE
                        Reveal(2, shown) { ConnectRow(Icons.Rounded.Notifications, "通知", "到点提醒你，不催", Green, notif, notify, permTick) }
                        Reveal(3, shown) { ConnectRow(Icons.Rounded.CalendarMonth, "日历", "看今天的安排，少问一句", BlueBright, Manifest.permission.READ_CALENDAR, notify, permTick) }
                        Reveal(4, shown) { ConnectRow(Icons.Rounded.Contacts, "通讯录", "按名字找到人", BrandBlue, Manifest.permission.READ_CONTACTS, notify, permTick) }
                        Reveal(5, shown) { ConnectRow(Icons.Rounded.Sms, "短信", "只读，用来说明上下文", Amber, Manifest.permission.READ_SMS, notify, permTick) }
                        Reveal(6, shown) { ConnectRow(Icons.Rounded.PhotoLibrary, "相册", "把截图和文件当证据", BlueBright, photos, notify, permTick) }
                        Spacer(Modifier.height(SpaceMd))
                        // 引导页只覆盖「会弹框的那几项」；闹钟/使用时长/文件夹/位置不弹框，状态得去授权中心现问现答。
                        // 项数来自真实快照（permSummary → capabilitySnapshot 的行数），不写死。
                        val perm = rememberPermSummary(model)
                        Reveal(7, shown) {
                            LinkText(
                                perm?.let { "闹钟、使用时长、文件夹、位置等 ${it.total} 项的真实状态与收回 → 系统授权" }
                                    ?: "闹钟、使用时长、文件夹、位置等系统能力的真实状态与收回 → 系统授权",
                                onClick = { nav.go(Route.Permissions) },
                            )
                        }
                        Spacer(Modifier.height(SpaceSmPlus))
                    }
                    else -> {
                        // 末页：花瓣庆祝（复用 Ritual.kt 的轻量粒子，cs-petals ≤12 纪律）+ 起始提示词卡。
                        Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                            PetalCelebration(count = 10, modifier = Modifier.matchParentSize())
                            Column(horizontalAlignment = Alignment.CenterHorizontally) {
                                val who = name.ifBlank { "你" }
                                Reveal(0, shown) { Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.Center) { DaisyMark(110.dp) } }
                                Spacer(Modifier.height(SpaceXxl))
                                Reveal(1, shown) { Text("准备好了，$who。", style = MaterialTheme.typography.headlineMedium, color = mq.text) }
                                Spacer(Modifier.height(SpaceMd))
                                Reveal(2, shown) { Text("$assistant 会一直在首页等你。先记一条、建一个任务，或者把桌面配对，都行。", style = MaterialTheme.typography.bodyMedium, color = mq.textSoft) }
                                Spacer(Modifier.height(SpaceLg))
                                Reveal(3, shown) { StarterCard(onboardingStarterPrompt(name, chosen)) }
                            }
                        }
                    }
                }
            }
        }
        // 页码点：当前页平滑变宽成胶囊（animateDpAsState），不再是硬切换。
        Row(Modifier.fillMaxWidth().padding(horizontal = SpaceXl), horizontalArrangement = Arrangement.Center, verticalAlignment = Alignment.CenterVertically) {
            repeat(pages) { i ->
                val dotW by animateDpAsState(if (i == state.currentPage) 20.dp else 7.dp, tween(MotionSlide), label = "dot-width")
                Box(
                    Modifier.padding(horizontal = SpaceXs, vertical = SpaceSmPlus)
                        .width(dotW).height(7.dp)
                        .clip(CircleShape)
                        .background(if (i == state.currentPage) mq.accent else mq.line),
                )
            }
        }
        val last = state.currentPage == pages - 1
        // 姓名不再必填：留空也能走完，末页用中性称呼，不编造名字。
        val ready = when (state.currentPage) { 2 -> assistant.isNotBlank(); else -> true }
        PrimaryButton(if (last) "开始使用" else "继续", onClick = { next() }, enabled = ready, modifier = Modifier.padding(horizontal = SpaceXl))
        Spacer(Modifier.navigationBarsPadding().height(SpaceLg))
    }
}

/**
 * 元素级入场：上移 12dp + 淡入，第 index 个元素额外延迟 index*80ms。
 * 系统动画关闭时（ANIMATOR_DURATION_SCALE==0）动画规格自然归零、直接落终态。
 */
@Composable
private fun Reveal(index: Int, visible: Boolean, content: @Composable () -> Unit) {
    val shiftPx = with(LocalDensity.current) { 12.dp.toPx().roundToInt() }
    val delay = index * 80
    AnimatedVisibility(
        visible = visible,
        enter = fadeIn(tween(MotionReveal, delayMillis = delay)) + slideInVertically(tween(MotionReveal, delayMillis = delay)) { shiftPx },
        exit = fadeOut(tween(MotionFast)),
    ) { content() }
}

/** 起始提示词卡：把「可以直接开始的那一条」摆在末页，用户不必对着空白输入框发呆。 */
@Composable
private fun StarterCard(prompt: String) {
    val mq = LocalMq.current
    Column(
        Modifier.fillMaxWidth().clip(RoundedCornerShape(CornerSmall)).background(mq.surface)
            .padding(horizontal = SpaceLg, vertical = SpaceMd),
    ) {
        Text("先从这条开始", style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
        Spacer(Modifier.height(SpaceXs))
        Text(prompt, style = MaterialTheme.typography.bodyMedium, color = mq.text)
    }
}

private val RoundedCornerShape14 = androidx.compose.foundation.shape.RoundedCornerShape(CornerSmall)

/** 连接器卡片：彩色方图标 + 一句人话 + 右侧「已连接 / + 连接」药丸。授权与否只报真实状态。 */
@Composable
private fun ConnectRow(icon: ImageVector, title: String, sub: String, tint: Color, permission: String, launcher: androidx.activity.result.ActivityResultLauncher<String>, tick: Int) {
    val mq = LocalMq.current
    val context = androidx.compose.ui.platform.LocalContext.current
    // permission 为空 = Android 12 及以下：通知没有运行时权限可申，真实状态是系统里的总开关。
    val noRuntime = permission.isEmpty()
    val granted = remember(permission, tick) {
        if (!noRuntime) app.marguerite.phone.Life.granted(context, permission)
        else context.getSystemService(android.app.NotificationManager::class.java)?.areNotificationsEnabled() == true
    }
    Row(
        Modifier.fillMaxWidth().clip(RoundedCornerShape14).background(mq.surface)
            .clickableNoRipple {
                if (granted) return@clickableNoRipple
                if (noRuntime) {
                    app.marguerite.phone.PermLedger.markSentToSettings(context, "notification_switch")
                    runCatching { context.startActivity(app.marguerite.phone.appNotificationSettings(context)) }
                } else launcher.launch(permission)
            }
            .padding(horizontal = SpaceMd, vertical = SpaceSmPlus),
        verticalAlignment = Alignment.CenterVertically
    ) {
        Box(Modifier.size(42.dp).clip(RoundedCornerShape14).background(tint.copy(alpha = if (mq.dark) 0.22f else 0.16f)), contentAlignment = Alignment.Center) {
            Icon(icon, null, Modifier.size(20.dp), tint = tint)
        }
        Spacer(Modifier.width(SpaceMd))
        Column(Modifier.weight(1f)) {
            Text(title, style = MaterialTheme.typography.titleSmall, color = mq.text)
            Text(sub, style = MaterialTheme.typography.bodySmall, color = mq.textSoft)
        }
        val pill = if (granted) Green else if (noRuntime) Amber else mq.accent
        Text(
            if (granted) "已连接" else if (noRuntime) "开关未开" else "+ 连接", style = MaterialTheme.typography.labelSmall, color = pill,
            modifier = Modifier.clip(CircleShape).background(pill.copy(alpha = if (mq.dark) 0.18f else 0.12f)).padding(horizontal = SpaceMd, vertical = SpaceXsPlus)
        )
    }
}
