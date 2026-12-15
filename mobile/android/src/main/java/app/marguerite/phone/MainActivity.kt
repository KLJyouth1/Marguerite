package app.marguerite.phone

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.lifecycle.lifecycleScope
import app.marguerite.phone.ui.CloudseaSplash
import app.marguerite.phone.ui.DawnRitual
import app.marguerite.phone.ui.MargueriteApp
import app.marguerite.phone.ui.RITUAL_PREFERENCE_KEY
import kotlinx.coroutines.withTimeoutOrNull

class MainActivity : ComponentActivity() {
    private var openTarget by mutableStateOf<String?>(null)
    private var openGeneration by mutableStateOf(0)

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        consumeOpenIntent(intent)
        val prefs = getSharedPreferences("marguerite", MODE_PRIVATE)
        val model = AppModel(prefs, PrivateStore(this))
        Reminders.ensureChannel(this)
        // 用户开过「常驻链路」就恢复服务（BridgeCtl.running 由服务真实回执置位，不虚标）。
        if (BridgeCtl.desired(this)) BridgeCtl.start(this)
        // 首开仪式只在全新安装第一次冷启动出现；DataStore 状态会迁移旧 ritual_seen_v1
        // 与已完成 onboarding 的升级用户。读取失败/超时退回旧证据，绝不阻塞主界面装配。
        val firstRun = firstRunStore(this)
        val legacyRitualSeen = prefs.getBoolean(RITUAL_PREFERENCE_KEY, false) ||
            prefs.getBoolean("onboarded", false)
        setContent {
            var ritualSeen by remember { mutableStateOf<Boolean?>(null) }
            LaunchedEffect(firstRun) {
                ritualSeen = withTimeoutOrNull(1_500L) { firstRun.resolvedSeen() } ?: legacyRitualSeen
            }
            val seen = ritualSeen
            Box(Modifier.fillMaxSize()) {
                MargueriteApp(model, openTarget = openTarget, openGeneration = openGeneration, onOpenConsumed = { openTarget = null })
                if (seen == false) {
                    DawnRitual(onFinished = {
                        firstRun.markSeenAsync(lifecycleScope)
                        prefs.edit().putBoolean(RITUAL_PREFERENCE_KEY, true).apply()
                        ritualSeen = true
                    })
                } else if (seen == true) {
                    // 云海启动页：覆盖层按时间淡出（1.65s 卸载），不阻塞主界面装配。
                    CloudseaSplash()
                }
            }
        }
    }

    override fun onNewIntent(intent: android.content.Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        consumeOpenIntent(intent)
    }

    private fun consumeOpenIntent(intent: android.content.Intent?) {
        val target = intent?.getStringExtra("open") ?: return
        openTarget = target
        openGeneration++
        intent.removeExtra("open")
    }
}
