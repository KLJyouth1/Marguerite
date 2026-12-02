package app.marguerite.phone.ui

import android.Manifest
import android.content.Context
import android.os.Build
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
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
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.unit.dp
import app.marguerite.phone.AppModel
import app.marguerite.phone.Purposes
import kotlinx.coroutines.launch

/** iPhone-style setup: name the human, name the assistant, choose what to start with, preview permissions. */
@Composable
fun Onboarding(model: AppModel, context: Context) {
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
    Column(Modifier.fillMaxSize().background(mq.ground).statusBarsPadding().imePadding()) {
        if (state.currentPage > 0) {
            IconButton(onClick = { scope.launch { state.animateScrollToPage(state.currentPage - 1) } }, modifier = Modifier.padding(start = 6.dp, top = 2.dp)) { Icon(Icons.AutoMirrored.Rounded.ArrowBack, "返回", tint = mq.textSoft) }
        } else Spacer(Modifier.height(8.dp))
        HorizontalPager(state = state, modifier = Modifier.weight(1f), userScrollEnabled = false) { page ->
            Column(Modifier.fillMaxSize().padding(horizontal = 28.dp), verticalArrangement = Arrangement.Center) {
                when (page) {
                    0 -> {
                        Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.Center) { DaisyMark(140.dp) }
                        Spacer(Modifier.height(36.dp))
                        Text("你好，我是$assistant", style = MaterialTheme.typography.displayMedium, color = mq.text)
                        Spacer(Modifier.height(14.dp))
                        Text("一个替你记住、替你跟、替你把事做完的助理。手机上记录和提醒，桌面端研究与执行。", style = MaterialTheme.typography.bodyLarge, color = mq.textSoft)
                        Spacer(Modifier.height(10.dp))
                        Text("Marguerite · 手机端", style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
                    }
                    1 -> {
                        Text("怎么称呼你？", style = MaterialTheme.typography.headlineMedium, color = mq.text)
                        Spacer(Modifier.height(10.dp))
                        Text("只保存在这台手机上。", style = MaterialTheme.typography.bodyMedium, color = mq.textSoft)
                        Spacer(Modifier.height(24.dp))
                        MqField(name, { name = it.take(24) }, label = "你的称呼", placeholder = "例如：Daddy", singleLine = true, maxLines = 1)
                    }
                    2 -> {
                        Text("想给我取个名字？", style = MaterialTheme.typography.headlineMedium, color = mq.text)
                        Spacer(Modifier.height(10.dp))
                        Text("默认叫玛格丽特，像一朵雏菊。随时可以改。", style = MaterialTheme.typography.bodyMedium, color = mq.textSoft)
                        Spacer(Modifier.height(24.dp))
                        MqField(assistant, { assistant = it.take(16) }, label = "助理的名字", placeholder = "玛格丽特")
                    }
                    3 -> {
                        Text("先从哪开始？", style = MaterialTheme.typography.headlineMedium, color = mq.text)
                        Spacer(Modifier.height(10.dp))
                        Text("选几个方向，首页会优先放对应的东西。", style = MaterialTheme.typography.bodyMedium, color = mq.textSoft)
                        Spacer(Modifier.height(24.dp))
                        Purposes.forEach { p ->
                            val on = p in chosen
                            FilterChip(
                                selected = on, onClick = { chosen = if (on) chosen - p else chosen + p }, label = { Text(p, style = MaterialTheme.typography.bodyMedium) },
                                modifier = Modifier.fillMaxWidth().padding(vertical = 5.dp),
                                colors = FilterChipDefaults.filterChipColors(containerColor = mq.surface, labelColor = mq.text, selectedContainerColor = mq.accent, selectedLabelColor = mq.onAccent, iconColor = mq.accent),
                                leadingIcon = if (on) ({ Icon(Icons.Rounded.AutoAwesome, null, Modifier.size(18.dp)) }) else null
                            )
                        }
                    }
                    4 -> {
                        Text("需要时再问我", style = MaterialTheme.typography.headlineMedium, color = mq.text)
                        Spacer(Modifier.height(10.dp))
                        Text("这些只在本机读取，用到时才申请。现在不连也行，之后随时能连。", style = MaterialTheme.typography.bodyMedium, color = mq.textSoft)
                        Spacer(Modifier.height(16.dp))
                        val notif = if (Build.VERSION.SDK_INT >= 33) Manifest.permission.POST_NOTIFICATIONS else ""
                        val photos = if (Build.VERSION.SDK_INT >= 33) Manifest.permission.READ_MEDIA_IMAGES else Manifest.permission.READ_EXTERNAL_STORAGE
                        ConnectRow(Icons.Rounded.Notifications, "通知", "到点提醒你，不催", Green, notif, notify, permTick)
                        ConnectRow(Icons.Rounded.CalendarMonth, "日历", "看今天的安排，少问一句", BlueBright, Manifest.permission.READ_CALENDAR, notify, permTick)
                        ConnectRow(Icons.Rounded.Contacts, "通讯录", "按名字找到人", BrandBlue, Manifest.permission.READ_CONTACTS, notify, permTick)
                        ConnectRow(Icons.Rounded.Sms, "短信", "只读，用来说明上下文", Amber, Manifest.permission.READ_SMS, notify, permTick)
                        ConnectRow(Icons.Rounded.PhotoLibrary, "相册", "把截图和文件当证据", BlueBright, photos, notify, permTick)
                        Spacer(Modifier.height(10.dp))
                    }
                    else -> {
                        val who = name.ifBlank { "你" }
                        Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.Center) { DaisyMark(110.dp) }
                        Spacer(Modifier.height(30.dp))
                        Text("准备好了，$who。", style = MaterialTheme.typography.headlineMedium, color = mq.text)
                        Spacer(Modifier.height(12.dp))
                        Text("$assistant 会一直在首页等你。先记一条、建一个任务，或者把桌面配对，都行。", style = MaterialTheme.typography.bodyMedium, color = mq.textSoft)
                    }
                }
            }
        }
        Row(Modifier.fillMaxWidth().padding(horizontal = 28.dp), horizontalArrangement = Arrangement.Center) {
            repeat(pages) { i ->
                Box(Modifier.padding(horizontal = 4.dp, vertical = 10.dp).size(if (i == state.currentPage) 8.dp else 6.dp).clip(CircleShape).background(if (i == state.currentPage) mq.accent else mq.line))
            }
        }
        val last = state.currentPage == pages - 1
        val ready = when (state.currentPage) { 1 -> name.isNotBlank(); 2 -> assistant.isNotBlank(); else -> true }
        PrimaryButton(if (last) "开始使用" else "继续", onClick = { next() }, enabled = ready, modifier = Modifier.padding(horizontal = 28.dp))
        Spacer(Modifier.navigationBarsPadding().height(18.dp))
    }
}

private val RoundedCornerShape14 = androidx.compose.foundation.shape.RoundedCornerShape(14.dp)

/** 连接器卡片：彩色方图标 + 一句人话 + 右侧「已连接 / + 连接」药丸。授权与否只报真实状态。 */
@Composable
private fun ConnectRow(icon: ImageVector, title: String, sub: String, tint: Color, permission: String, launcher: androidx.activity.result.ActivityResultLauncher<String>, tick: Int) {
    val mq = LocalMq.current
    val context = androidx.compose.ui.platform.LocalContext.current
    val granted = remember(permission, tick) { permission.isEmpty() || app.marguerite.phone.Life.granted(context, permission) }
    Row(
        Modifier.fillMaxWidth().clip(RoundedCornerShape14).background(mq.surface)
            .clickableNoRipple { if (!granted && permission.isNotEmpty()) launcher.launch(permission) }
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
        val pill = if (granted) Green else mq.accent
        Text(
            if (granted) "已连接" else "+ 连接", style = MaterialTheme.typography.labelSmall, color = pill,
            modifier = Modifier.clip(CircleShape).background(pill.copy(alpha = if (mq.dark) 0.18f else 0.12f)).padding(horizontal = 12.dp, vertical = 6.dp)
        )
    }
}
