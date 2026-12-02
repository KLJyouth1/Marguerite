package app.marguerite.phone

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import app.marguerite.phone.ui.CloudseaSplash
import app.marguerite.phone.ui.MargueriteApp

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        val prefs = getSharedPreferences("marguerite", MODE_PRIVATE)
        val model = AppModel(prefs, PrivateStore(this))
        Reminders.ensureChannel(this)
        setContent {
            // 云海启动页：覆盖层按时间淡出（1.65s 卸载），不阻塞主界面装配。
            Box(Modifier.fillMaxSize()) {
                MargueriteApp(model)
                CloudseaSplash()
            }
        }
    }
}
