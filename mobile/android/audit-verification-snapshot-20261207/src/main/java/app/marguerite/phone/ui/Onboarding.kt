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
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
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
import androidx.compose.ui.unit.dp
import app.marguerite.phone.AppModel
import app.marguerite.phone.Purposes
import kotlin.math.roundToInt
import kotlinx.coroutines.launch

/** iPhone-style setup: name the human, name the assistant, choose what to start with, preview permissions. */
@Composable
fun Onboarding(model: AppModel, context: Context, nav: Navigator) {
    val mq = LocalMq.current
    val scope = rememberCoroutineScope()
    val pages = 6
    val state = rememberPagerState(initialPage = 0) { pages }
    var name by remember { mutableStateOf("") }
    var assistant by remember { mutableStateOf("玛格丽特") }
    var chosen by remember { mutableStateOf(setOf<String>()) }
    var permTick by remember { mutableStateOf(0) }
    val notify = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { permTick++ }
    fun next() { if (state.currentPage < pages - 1) scope.launch { state.animateScrollToPage(state.currentPage + 1) } else { model.completeOnboarding(name, assistant, chosen); if (Build.VERSION.SDK_INT >= 33) notify.launch(Manifest.permission.POST_NOTIFICATIONS) } }

    // 输入名字后，第 1 页的雏菊被「点亮」一次：花瓣色向晨光金偏一点、光晕淡进淡出。
    // 不改 DaisyMark 源码（它在 Ui.kt，只读），用它的 petals 可选参数 + 外层光晕实现。
    val nameLit = name.isNotBlank()
    val glow = remember { Animatable(0f) }
    LaunchedEffect(nameLit) {
        if (nameLit) {
            glow.animateTo(1f, tween(420))
            glow.animateTo(0f, tween(1100))
        }
    }
    val lift = glow.value
    val litPetals = if (lift > 0.02f) lerp(if (mq.dark) mq.petal else PetalWhite, CsHorizon, lift * 0.72f) else null

    Column(Modifier.fillMaxSize().background(mq.ground).statusBarsPadding().imePadding()) {
        if (state.currentPage > 0) {
            IconButton(onClick = { scope.launch { state.animateScrollToPage(state.currentPage - 1) } }, modifier = Modifier.padding(start = 6.dp, top = 2.dp)) { Icon(Icons.AutoMirrored.Rounded.ArrowBack, "返回", tint = mq.textSoft) }
        } else Spacer(Modifier.height(8.dp))
        HorizontalPager(state = state, modifier = Modifier.weight(1f), userScrollEnabled = false) { page ->
            // 每页入场：元素上移 12dp + 淡入，级差 80ms（动画关闭时 tween 归零、瞬间落位）。
            var shown by remember(page) { mutableStateOf(false) }
            LaunchedEffect(page) { shown = true }
            Column(Modifier.fillMaxSize().padding(horizontal = 28.dp), verticalArrangement = Arrangement.Center) {
                when (page) {
                    0 -> {
                        Reveal(0, shown) {
                            Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.Center) {
                                Box(contentAlignment = Alignment.Center) {
                                    DaisyMark(140.dp, petals = litPetals)
                                    if (lift > 0.02f) {
                                        Canvas(Modifier.size(220.dp)) {
                                            val c = center
                                            val r = this.size.minDimension / 2f
                                            drawCircle(
                                                brush = Brush.radialGradient(listOf(CsHorizon.copy(alpha = 0.4f * lift), CsHorizon.copy(alpha = 0f)), center = c, radius = r),
                                                radius = r, center = c,
                                            )
                                        }
                                    }
                                }
                            }
                        }
                        Spacer(Modifier.height(36.dp))
                        Reveal(1, shown) { Text("你好，我是$assistant", style = MaterialTheme.typography.displayMedium, color = mq.text) }
                        Spacer(Modifier.height(14.dp))
                        Reveal(2, shown) { Text("一个替你记住、替你跟、替你把事做完的助理。手机上记录和提醒，桌面端研究与执行。", style = MaterialTheme.typography.bodyLarge, color = mq.textSoft) }
                        Spacer(Modifier.height(10.dp))
                        Reveal(3, shown) { Text("Marguerite · 手机端", style = MaterialTheme.typography.labelSmall, color = mq.textFaint) }
                    }
                    1 -> {
                        Reveal(0, shown) { Text("怎么称呼你？", style = MaterialTheme.typography.headlineMedium, color = mq.text) }
                        Spacer(Modifier.height(10.dp))
                        Reveal(1, shown) { Text("只保存在这台手机上。", style = MaterialTheme.typography.bodyMedium, color = mq.textSoft) }
                        Spacer(Modifier.height(24.dp))
                        Reveal(2, shown) { MqField(name, { name = it.take(24) }, label = "你的称呼", placeholder = "例如：Daddy", singleLine = true, maxLines = 1) }
                    }
                    2 -> {
                        Reveal(0, shown) { Text("想给我取个名字？", style = MaterialTheme.typography.headlineMedium, color = mq.text) }
                        Spacer(Modifier.height(10.dp))
                        Reveal(1, shown) { Text("默认叫玛格丽特，像一朵雏菊。随时可以改。", style = MaterialTheme.typography.bodyMedium, color = mq.textSoft) }
                        Spacer(Modifier.height(24.dp))
                        Reveal(2, shown) { MqField(assistant, { assistant = it.take(16) }, label = "助理的名字", placeholder = "玛格丽特") }
                    }
                    3 -> {
                        Reveal(0, shown) { Text("先从哪开始？", style = MaterialTheme.typography.headlineMedium, color = mq.text) }
                        Spacer(Modifier.height(10.dp))
                        Reveal(1, shown) { Text("选几个方向，首页会优先放对应的东西。", style = MaterialTheme.typography.bodyMedium, color = mq.textSoft) }
                        Spacer(Modifier.height(24.dp))
                        Purposes.forEachIndexed { i, p ->
                            val on = p in chosen
                            Reveal(2 + i, shown) {
                                FilterChip(
                                    selected = on, onClick = { chosen = if (on) chosen - p else chosen + p }, label = { Text(p, style = MaterialTheme.typography.bodyMedium) },
                                    modifier = Modifier.fillMaxWidth().padding(vertical = 5.dp),
                                    colors = FilterChipDefaults.filterChipColors(containerColor = mq.surface, labelColor = mq.text, selectedContainerColor = mq.accent, selectedLabelColor = mq.onAccent, iconColor = mq.accent),
                                    leadingIcon = if (on) ({ Icon(Icons.Rounded.AutoAwesome, null, Modifier.size(18.dp)) }) else null
                                )
                            }
                        }
                    }
                    4 -> {
                        Reveal(0, shown) { Text("需要时再问我", style = MaterialTheme.typography.headlineMedium, color = mq.text) }
                        Spacer(Modifier.height(10.dp))
                        Reveal(1, shown) { Text("这些只在本机读取，用到时才申请。现在不连也行，之后随时能连。", style = MaterialTheme.typography.bodyMedium, color = mq.textSoft) }
                        Spacer(Modifier.height(16.dp))
                        val notif = if (Build.VERSION.SDK_INT >= 33) Manifest.permission.POST_NOTIFICATIONS else ""
                        val photos = if (Build.VERSION.SDK_INT >= 33) Manifest.permission.READ_MEDIA_IMAGES else Manifest.permission.READ_EXTERNAL_STORAGE
                        Reveal(2, shown) { ConnectRow(Icons.Rounded.Notifications, "通知", "到点提醒你，不催", Green, notif, notify, permTick) }
                        Reveal(3, shown) { ConnectRow(Icons.Rounded.CalendarMonth, "日历", "看今天的安排，少问一句", BlueBright, Manifest.permission.READ_CALENDAR, notify, permTick) }
                        Reveal(4, shown) { ConnectRow(Icons.Rounded.Contacts, "通讯录", "按名字找到人", BrandBlue, Manifest.permission.READ_CONTACTS, notify, permTick) }
                        Reveal(5, shown) { ConnectRow(Icons.Rounded.Sms, "短信", "只读，用来说明上下文", Amber, Manifest.permission.READ_SMS, notify, permTick) }
                        Reveal(6, shown) { ConnectRow(Icons.Rounded.PhotoLibrary, "相册", "把截图和文件当证据", BlueBright, photos, notify, permTick) }
                        Spacer(Modifier.height(14.dp))
                        // 引导页只覆盖「会弹框的那几项」；闹钟/使用时长/文件夹/位置不弹框，状态得去授权中心现问现答。
                        Reveal(7, shown) {
                            LinkText("闹钟、使用时长、文件夹、位置等 8 项的真实状态与收回 → 系统授权", onClick = { nav.go(Route.Permissions) })
                        }
                        Spacer(Modifier.height(10.dp))
                    }
                    else -> {
                        // 末页：花瓣庆祝（复用 Ritual.kt 的轻量粒子，cs-petals ≤12 纪律）。
                        Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                            PetalCelebration(count = 10, modifier = Modifier.matchParentSize())
                            Column(horizontalAlignment = Alignment.CenterHorizontally) {
                                val who = name.ifBlank { "你" }
                                Reveal(0, shown) { Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.Center) { DaisyMark(110.dp) } }
                                Spacer(Modifier.height(30.dp))
                                Reveal(1, shown) { Text("准备好了，$who。", style = MaterialTheme.typography.headlineMedium, color = mq.text) }
                                Spacer(Modifier.height(12.dp))
                                Reveal(2, shown) { Text("$assistant 会一直在首页等你。先记一条、建一个任务，或者把桌面配对，都行。", style = MaterialTheme.typography.bodyMedium, color = mq.textSoft) }
                            }
                        }
                    }
                }
            }
        }
        // 页码点：当前页平滑变宽成胶囊（animateDpAsState），不再是硬切换。
        Row(Modifier.fillMaxWidth().padding(horizontal = 28.dp), horizontalArrangement = Arrangement.Center, verticalAlignment = Alignment.CenterVertically) {
            repeat(pages) { i ->
                val dotW by animateDpAsState(if (i == state.currentPage) 20.dp else 7.dp, tween(280), label = "dot-width")
                Box(
                    Modifier.padding(horizontal = 4.dp, vertical = 10.dp)
                        .width(dotW).height(7.dp)
                        .clip(CircleShape)
                        .background(if (i == state.currentPage) mq.accent else mq.line),
                )
            }
        }
        val last = state.currentPage == pages - 1
        val ready = when (state.currentPage) { 1 -> name.isNotBlank(); 2 -> assistant.isNotBlank(); else -> true }
        PrimaryButton(if (last) "开始使用" else "继续", onClick = { next() }, enabled = ready, modifier = Modifier.padding(horizontal = 28.dp))
        Spacer(Modifier.navigationBarsPadding().height(18.dp))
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
        enter = fadeIn(tween(420, delayMillis = delay)) + slideInVertically(tween(420, delayMillis = delay)) { shiftPx },
        exit = fadeOut(tween(160)),
    ) { content() }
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
            .padding(horizontal = 12.dp, vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically
    ) {
        Box(Modifier.size(42.dp).clip(RoundedCornerShape14).background(tint.copy(alpha = if (mq.dark) 0.22f else 0.16f)), contentAlignment = Alignment.Center) {
            Icon(icon, null, Modifier.size(20.dp), tint = tint)
        }
        Spacer(Modifier.width(14.dp))
        Column(Modifier.weight(1f)) {
            Text(title, style = MaterialTheme.typography.titleSmall, color = mq.text)
            Text(sub, style = MaterialTheme.typography.bodySmall, color = mq.textSoft)
        }
        val pill = if (granted) Green else if (noRuntime) Amber else mq.accent
        Text(
            if (granted) "已连接" else if (noRuntime) "开关未开" else "+ 连接", style = MaterialTheme.typography.labelSmall, color = pill,
            modifier = Modifier.clip(CircleShape).background(pill.copy(alpha = if (mq.dark) 0.18f else 0.12f)).padding(horizontal = 12.dp, vertical = 6.dp)
        )
    }
}
