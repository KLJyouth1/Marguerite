package app.marguerite.phone.ui

import android.speech.tts.TextToSpeech
import android.speech.tts.UtteranceProgressListener
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.height
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Stop
import androidx.compose.material.icons.rounded.VolumeUp
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp

/** 「今日一页」卡片：本机真实数据拼的一段话，可以读给我听。没有语音引擎就如实说。 */
@Composable
fun BriefingCard(text: String, onNoEngine: () -> Unit, modifier: Modifier = Modifier) {
    val mq = LocalMq.current
    val context = LocalContext.current
    var speaking by remember { mutableStateOf(false) }
    var ttsReady by remember { mutableStateOf(true) }
    val tts = remember { TextToSpeech(context) { status -> ttsReady = status == TextToSpeech.SUCCESS } }
    DisposableEffect(tts) {
        tts.setOnUtteranceProgressListener(object : UtteranceProgressListener() {
            override fun onStart(utteranceId: String?) {}
            override fun onDone(utteranceId: String?) { speaking = false }
            @Deprecated("Deprecated in Java")
            override fun onError(utteranceId: String?) { speaking = false }
        })
        onDispose { tts.stop(); tts.shutdown() }
    }
    MqCard(modifier, tone = mq.surfaceAlt) {
        Row(verticalAlignment = Alignment.Top) {
            Column(Modifier.weight(1f)) {
                Text("今日一页", style = MaterialTheme.typography.labelSmall, color = mq.textFaint)
                Spacer(Modifier.height(6.dp))
                Text(text, style = MaterialTheme.typography.bodyMedium, color = mq.text)
            }
            IconButton(onClick = {
                if (speaking) { tts.stop(); speaking = false }
                else if (ttsReady) {
                    speaking = true
                    val r = tts.speak(text, TextToSpeech.QUEUE_FLUSH, null, "mq-briefing")
                    if (r != TextToSpeech.SUCCESS) { speaking = false; onNoEngine() }
                } else onNoEngine()
            }) { Icon(if (speaking) Icons.Rounded.Stop else Icons.Rounded.VolumeUp, if (speaking) "停止朗读" else "读给我听", tint = mq.accent) }
        }
    }
}
