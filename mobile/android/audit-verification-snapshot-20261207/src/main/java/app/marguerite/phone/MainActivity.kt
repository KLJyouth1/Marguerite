package app.marguerite.phone

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import app.marguerite.phone.ui.CloudseaSplash
import app.marguerite.phone.ui.DawnRitual
import app.marguerite.phone.ui.MargueriteApp
import app.marguerite.phone.ui.RITUAL_PREFERENCE_KEY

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
        // 首开仪式「晨光序章」只在全新安装后的第一次冷启动播一次（ritual_seen_v1），
        // 播完即写标记、交回主界面（未 onboarding 的会自然进入 Onboarding）；
        // 回归用户维持 1.65s 云海启动页。标记读写都直接走 SharedPreferences。
        val ritualSeen = prefs.getBoolean(RITUAL_PREFERENCE_KEY, false)
        setContent {
            var showRitual by remember { mutableStateOf(!ritualSeen) }
            Box(Modifier.fillMaxSize()) {
                MargueriteApp(model, openTarget = openTarget, openGeneration = openGeneration, onOpenConsumed = { openTarget = null })
                if (showRitual) {
                    DawnRitual(onFinished = {
                        prefs.edit().putBoolean(RITUAL_PREFERENCE_KEY, true).apply()
                        showRitual = false
                    })
                } else if (ritualSeen) {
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
