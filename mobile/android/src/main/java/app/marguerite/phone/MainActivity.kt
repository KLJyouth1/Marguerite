package app.marguerite.phone

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.platform.LocalContext
import app.marguerite.phone.ui.MargueriteApp

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        val prefs = getSharedPreferences("marguerite", MODE_PRIVATE)
        val model = AppModel(prefs, PrivateStore(this))
        Reminders.ensureChannel(this)
        setContent { MargueriteApp(model) }
    }
}
