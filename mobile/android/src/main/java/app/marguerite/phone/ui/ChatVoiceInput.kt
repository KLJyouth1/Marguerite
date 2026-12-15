package app.marguerite.phone.ui

import android.Manifest
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.media.AudioFormat
import android.media.AudioManager
import android.media.AudioRecord
import android.media.MediaRecorder
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.speech.RecognitionListener
import android.speech.RecognizerIntent
import android.speech.SpeechRecognizer
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Mic
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import androidx.core.content.ContextCompat
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch
import java.util.Locale

/**
 * 会话输入区的语音输入。
 *
 * 诚实口径：
 *  - 只有系统真的有识别服务、麦克风硬件真的在、且麦克风权限已给，才可能进入「正在听」；
 *  - 识别器不可用 / 没有麦克风硬件 / 权限被拒 / 创建失败，一律落到各自的真实状态，并给出可执行的下一步；
 *  - 麦克风是否可用按三层判据现问现答：声明层（[ChatMicrophoneProbe]）→ 权限层（未授权只走授权流程）
 *    → 能力层（[ChatMicrophoneCaptureProbe]，已授权才真开一次 AudioRecord 看它能不能初始化）；
 *  - 语音识别由系统的 SpeechRecognizer 交给本机识别服务完成，音频是否离开这台手机由该服务决定，
 *    隐私说明里按「未核实」如实写，APP 自身不保存音频；能力层探测同样不录音、不落盘。
 */
enum class ChatVoiceStatus { IDLE, LISTENING, PERMISSION_REQUIRED, PERMISSION_DENIED, UNAVAILABLE, MIC_UNAVAILABLE, FAILED }

object ChatVoicePolicy {
    fun statusText(status: ChatVoiceStatus): String = when (status) {
        ChatVoiceStatus.IDLE -> ""
        ChatVoiceStatus.LISTENING -> "正在听…说完点麦克风停止"
        ChatVoiceStatus.PERMISSION_REQUIRED -> "需要麦克风权限才能语音输入"
        ChatVoiceStatus.PERMISSION_DENIED -> "语音输入未授权：麦克风权限被拒绝"
        ChatVoiceStatus.UNAVAILABLE -> "语音输入不可用：这台设备没有可用的语音识别服务"
        ChatVoiceStatus.MIC_UNAVAILABLE -> "语音输入不可用：这台设备没有可用的麦克风"
        ChatVoiceStatus.FAILED -> "语音输入没听清"
    }

    /** 只有真的有下一步可走时才给入口；没有就返回 null，不画点了没反应的按钮。 */
    fun retryText(status: ChatVoiceStatus): String? = when (status) {
        ChatVoiceStatus.PERMISSION_REQUIRED, ChatVoiceStatus.PERMISSION_DENIED -> "再次申请麦克风权限"
        ChatVoiceStatus.UNAVAILABLE -> "重新检测语音识别"
        ChatVoiceStatus.MIC_UNAVAILABLE -> "重新检测麦克风"
        ChatVoiceStatus.FAILED -> "再说一次"
        ChatVoiceStatus.IDLE, ChatVoiceStatus.LISTENING -> null
    }

    fun iconDescription(status: ChatVoiceStatus): String = when (status) {
        ChatVoiceStatus.LISTENING -> "停止语音输入"
        ChatVoiceStatus.UNAVAILABLE, ChatVoiceStatus.MIC_UNAVAILABLE -> "语音输入不可用"
        ChatVoiceStatus.PERMISSION_DENIED -> "语音输入未授权"
        else -> "语音输入"
    }
}

/** 识别器的最小面：真实现包住系统的 SpeechRecognizer，单测注入脚本化实现。 */
interface VoiceRecognizer {
    fun setListener(listener: RecognitionListener)
    fun start(intent: Intent)
    fun stop()
    fun destroy()
}

private class PlatformVoiceRecognizer(private val delegate: SpeechRecognizer) : VoiceRecognizer {
    override fun setListener(listener: RecognitionListener) = delegate.setRecognitionListener(listener)
    override fun start(intent: Intent) = delegate.startListening(intent)
    override fun stop() = delegate.stopListening()
    override fun destroy() = delegate.destroy()
}

/**
 * 麦克风预检（声明层 + 平台设备层）：系统声明（FEATURE_MICROPHONE）**并且** AudioManager 至少报出一个实际输入设备。
 *
 * 只看声明是不够的：实测 AVD（`hw.audioInput=no`）上 `pm list features` 仍声明
 * `android.hardware.microphone`，于是预检放行 → 先弹 RECORD_AUDIO 授权框 → 授权后进监听态，
 * 再由系统识别器失败收场，用户白白交了一次权限。实际输入设备这一项不成立时必须直接落
 * `MIC_UNAVAILABLE`：不进监听态、不白要权限。
 *
 * 这一层仍可能被平台骗过：2026-12-15 实测 `dumpsys media.audio_policy` 报 `Available input devices (4):
 * "Built-In Mic" …`（`getMicrophones()` 非空），HAL 层却 `failed to create alsa source for
 * 'AUDIO_DEVICE_IN_BUILTIN_MIC'; creating a tone source instead`、`dumpsys media.audio_flinger` 的输入线程全是
 * `Input device: 0 (AUDIO_DEVICE_NONE)` —— 这一层没有公开 API 可读，所以还要过能力层
 * [ChatMicrophoneCaptureProbe]（**只在已授权时**跑）。
 *
 * [apiLevel] / [inputDevices] 是可注入接缝：minSdk 是 26，而 `getMicrophones()` 是 API 28 才有的，
 * 所以 API < 28 只能回落成只看声明；实际设备数默认读真实的 `AudioManager.getMicrophones()`。
 */
object ChatMicrophoneProbe {
    fun available(
        context: Context,
        apiLevel: Int = Build.VERSION.SDK_INT,
        inputDevices: (Context) -> Int = { ctx -> inputDeviceCount(ctx) },
    ): Boolean {
        if (!context.packageManager.hasSystemFeature(PackageManager.FEATURE_MICROPHONE)) return false
        // API < 28 没有 getMicrophones()：回落成只看系统声明，不去碰实际设备数。
        if (apiLevel < Build.VERSION_CODES.P) return true
        return inputDevices(context) > 0
    }

    /** 实际输入设备数；读不到（服务缺失 / 抛异常）一律按 0 处理，绝不冒充有麦克风。 */
    private fun inputDeviceCount(context: Context): Int {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.P) return 0
        val audio = context.getSystemService(Context.AUDIO_SERVICE) as? AudioManager ?: return 0
        return runCatching { audio.microphones.size }.getOrDefault(0)
    }
}

/**
 * 麦克风**能力层**探测：平台层读数说「有输入设备」，不等于这台机器真的开得出一路录音。
 *
 * 实测（2026-12-15，模拟机）：`getMicrophones()` 非空、`AudioManager` 一切正常，但 HAL 层建不出输入源
 * （详见 [ChatMicrophoneProbe] 的实测读数）。这一层没有任何公开 API 可读，只能在**已授权**的前提下
 * 真的创建一次 `AudioRecord` 看它能不能初始化：
 *  - `MediaRecorder.AudioSource.MIC` / 16 kHz / 单声道 / PCM_16BIT；
 *  - `getMinBufferSize(...) <= 0`（ERROR / ERROR_BAD_VALUE）直接判不可用，连实例都不创建；
 *  - `state != STATE_INITIALIZED` 判不可用；创建后**立刻** `release()`。
 *
 * 探测只做「创建 → 读 state → 释放」：**不** `startRecording()`、**不** `read()`、**不**落盘，
 * 所以不录音、也不保存任何音频。全程 `runCatching`：任何异常一律按不可用，绝不冒充可用。
 * 调用方必须把它放在后台线程上跑（见 [ChatVoiceController] 的 `probeDispatcher`），不得阻塞主线程。
 *
 * 边界（不要读成全称断言）：它只证明「此刻能创建出一个已初始化的 AudioRecord」，
 * 不证明录音质量、不证明识别服务可用、也不覆盖厂商 ROM 的静音策略；未授权时它必然失败，
 * 所以调用方必须先确认 RECORD_AUDIO 已给 —— 未授权时不得探测。
 */
object ChatMicrophoneCaptureProbe {
    private val sampleRate = 16_000
    private val channelConfig = AudioFormat.CHANNEL_IN_MONO
    private val audioFormat = AudioFormat.ENCODING_PCM_16BIT

    /** 探测句柄的最小面：真实现包住系统的 AudioRecord，单测注入脚本化实现。 */
    interface Handle {
        val initialized: Boolean
        fun release()
    }

    /**
     * [minBufferSize] / [opener] 是可注入接缝（与 [ChatMicrophoneProbe] 的 `inputDevices` 同一风格）；
     * 默认读真实的 `AudioRecord`，单测脚本化这两项即可钉住整条判据链。
     */
    fun available(
        minBufferSize: () -> Int = { AudioRecord.getMinBufferSize(sampleRate, channelConfig, audioFormat) },
        opener: (Int) -> Handle? = { buffer -> platformHandle(buffer) },
    ): Boolean = runCatching {
        val buffer = minBufferSize()
        if (buffer <= 0) return@runCatching false
        val handle = opener(buffer) ?: return@runCatching false
        try {
            handle.initialized
        } finally {
            handle.release()
        }
    }.getOrDefault(false)

    private fun platformHandle(buffer: Int): Handle {
        val record = AudioRecord(
            MediaRecorder.AudioSource.MIC,
            sampleRate,
            channelConfig,
            audioFormat,
            buffer,
        )
        return object : Handle {
            override val initialized: Boolean get() = record.state == AudioRecord.STATE_INITIALIZED
            override fun release() {
                record.release()
            }
        }
    }
}

class ChatVoiceController(
    private val context: Context,
    /** 麦克风是否真的可用（声明 + 实际输入设备）：开始监听前现问现答，没有就落不可用态、不白要一次权限。 */
    private val microphone: () -> Boolean = { ChatMicrophoneProbe.available(context) },
    private val available: () -> Boolean = { SpeechRecognizer.isRecognitionAvailable(context) },
    private val factory: () -> VoiceRecognizer? = {
        runCatching { SpeechRecognizer.createSpeechRecognizer(context) }.getOrNull()
            ?.let(::PlatformVoiceRecognizer)
    },
    /**
     * 麦克风能力层探测（[ChatMicrophoneCaptureProbe]）：**只在已授权时**跑。
     * 未授权的 AudioRecord 必然失败，会把「缺权限」误判成「没有麦克风」，所以未授权时一探测都不许发生。
     */
    private val capture: () -> Boolean = { ChatMicrophoneCaptureProbe.available() },
    /**
     * 探测跑在哪个调度器上：默认 IO —— 探测要创建并释放 AudioRecord，绝不占用主线程；
     * 单测注入 `Dispatchers.Unconfined` 让它同步完成，或注入脚本化调度器取证「不在调用线程上跑」。
     */
    private val probeDispatcher: CoroutineDispatcher = Dispatchers.IO,
) {
    var status by mutableStateOf(ChatVoiceStatus.IDLE)
        private set
    var detail by mutableStateOf("")
        private set

    /** 转写结果（已接上开始听那一刻输入框里的文字）。 */
    var listener: ((String) -> Unit)? = null

    /** 由按钮所在的组合挂上：真的把 RECORD_AUDIO 请求交给系统。 */
    var permissionRequester: (() -> Unit)? = null

    private var base = ""
    private var recognizer: VoiceRecognizer? = null
    private val probeScope = CoroutineScope(probeDispatcher)
    private var probeJob: Job? = null

    /** 探测代次：stop / dispose / 新一次 start 都会让它前进，过期探测的结果一律丢弃。 */
    private var probeGeneration = 0

    fun toggle(baseText: String, permissionGranted: Boolean) {
        if (status == ChatVoiceStatus.LISTENING) {
            stop()
            return
        }
        start(baseText, permissionGranted)
    }

    /** 状态行上的「再次申请 / 重新检测 / 再说一次」都回到同一条真实判定链。 */
    fun retry(baseText: String, permissionGranted: Boolean) = start(baseText, permissionGranted)

    fun onPermissionResult(granted: Boolean, baseText: String) {
        if (!granted) {
            cancelProbe()
            release()
            status = ChatVoiceStatus.PERMISSION_DENIED
            detail = "麦克风权限被拒绝；可以再次申请，或者继续打字。"
            return
        }
        start(baseText, true)
    }

    fun stop() {
        cancelProbe()
        val current = recognizer
        if (current != null) runCatching { current.stop() }
        release()
        if (status == ChatVoiceStatus.LISTENING) {
            status = ChatVoiceStatus.IDLE
            detail = ""
        }
    }

    fun dispose() {
        cancelProbe()
        release()
        status = ChatVoiceStatus.IDLE
        detail = ""
        listener = null
        permissionRequester = null
    }

    private fun start(baseText: String, permissionGranted: Boolean) {
        cancelProbe()
        if (!microphone()) {
            release()
            status = ChatVoiceStatus.MIC_UNAVAILABLE
            detail = "这台设备没有可用的麦克风；其余功能照常可用。"
            return
        }
        if (!available()) {
            release()
            status = ChatVoiceStatus.UNAVAILABLE
            detail = "系统里没有可用的语音识别服务；其余功能照常可用。"
            return
        }
        if (!permissionGranted) {
            status = ChatVoiceStatus.PERMISSION_REQUIRED
            detail = "点麦克风时才申请 RECORD_AUDIO。"
            val request = permissionRequester
            if (request != null) request() else detail = "没有可用的申请入口；请在系统设置里手动给麦克风权限。"
            return
        }
        // 能力层：只有走到这里（已授权）才探测；探测结果回来之前既不进监听态，也不假装在听。
        val generation = probeGeneration
        probeJob = probeScope.launch {
            // 探测本身抛异常一律按不可用，绝不冒充可用。
            val usable = runCatching { capture() }.getOrDefault(false)
            onMain {
                if (generation != probeGeneration) return@onMain
                probeJob = null
                if (!usable) {
                    release()
                    status = ChatVoiceStatus.MIC_UNAVAILABLE
                    detail = "这台设备没有可用的麦克风；其余功能照常可用。"
                } else {
                    listen(baseText)
                }
            }
        }
    }

    /** 探测通过后才真的创建识别器并开始听；识别器必须在主线程上创建与启动。 */
    private fun listen(baseText: String) {
        val created = factory()
        if (created == null) {
            release()
            status = ChatVoiceStatus.UNAVAILABLE
            detail = "系统语音识别器没能创建；其余功能照常可用。"
            return
        }
        release()
        recognizer = created
        base = baseText
        created.setListener(recognitionListener)
        try {
            created.start(intent())
            status = ChatVoiceStatus.LISTENING
            detail = ""
        } catch (error: Exception) {
            release()
            status = ChatVoiceStatus.FAILED
            detail = "语音识别没能启动：${error.javaClass.simpleName}"
        }
    }

    private fun cancelProbe() {
        probeGeneration++
        probeJob?.cancel()
        probeJob = null
    }

    /** 探测在后台线程上跑，结果必须回到主线程再落地：识别器与界面状态都只能在主线程上动。 */
    private fun onMain(block: () -> Unit) {
        if (Looper.myLooper() == Looper.getMainLooper()) block() else Handler(Looper.getMainLooper()).post(block)
    }

    private fun release() {
        val current = recognizer
        recognizer = null
        if (current != null) runCatching { current.destroy() }
    }

    private fun intent(): Intent = Intent(RecognizerIntent.ACTION_RECOGNIZE_SPEECH)
        .putExtra(RecognizerIntent.EXTRA_LANGUAGE_MODEL, RecognizerIntent.LANGUAGE_MODEL_FREE_FORM)
        .putExtra(RecognizerIntent.EXTRA_PARTIAL_RESULTS, true)
        .putExtra(RecognizerIntent.EXTRA_LANGUAGE, Locale.getDefault().toLanguageTag())
        .putExtra(RecognizerIntent.EXTRA_MAX_RESULTS, 1)

    private fun emit(bundle: Bundle?) {
        val text = bundle?.getStringArrayList(SpeechRecognizer.RESULTS_RECOGNITION)?.firstOrNull().orEmpty()
        if (text.isNotEmpty()) listener?.invoke(base + text)
    }

    private val recognitionListener = object : RecognitionListener {
        override fun onReadyForSpeech(params: Bundle?) {}
        override fun onBeginningOfSpeech() {}
        override fun onRmsChanged(rmsdB: Float) {}
        override fun onBufferReceived(buffer: ByteArray?) {}
        override fun onEndOfSpeech() {}
        override fun onError(error: Int) {
            status = if (error == SpeechRecognizer.ERROR_INSUFFICIENT_PERMISSIONS)
                ChatVoiceStatus.PERMISSION_DENIED else ChatVoiceStatus.FAILED
            detail = errorText(error)
            release()
        }
        override fun onResults(results: Bundle?) {
            emit(results)
            release()
            status = ChatVoiceStatus.IDLE
            detail = ""
        }
        override fun onPartialResults(partialResults: Bundle?) = emit(partialResults)
        override fun onEvent(eventType: Int, params: Bundle?) {}
    }

    private fun errorText(error: Int): String = when (error) {
        SpeechRecognizer.ERROR_AUDIO -> "录音出错了"
        SpeechRecognizer.ERROR_CLIENT -> "识别客户端出错"
        SpeechRecognizer.ERROR_INSUFFICIENT_PERMISSIONS -> "没有麦克风权限"
        SpeechRecognizer.ERROR_NETWORK -> "识别服务连不上网络"
        SpeechRecognizer.ERROR_NETWORK_TIMEOUT -> "识别服务响应超时"
        SpeechRecognizer.ERROR_NO_MATCH -> "没听清"
        SpeechRecognizer.ERROR_RECOGNIZER_BUSY -> "识别服务正忙"
        SpeechRecognizer.ERROR_SERVER -> "识别服务返回错误"
        SpeechRecognizer.ERROR_SPEECH_TIMEOUT -> "没有听到说话"
        else -> "识别失败（$error）"
    }
}

/** 麦克风按钮：按需申请 RECORD_AUDIO，识别器不可用时如实显示，不假装在听。 */
@Composable
internal fun ChatVoiceInput(
    controller: ChatVoiceController,
    draft: String,
    onTranscript: (String) -> Unit,
    modifier: Modifier = Modifier,
) {
    val context = LocalContext.current
    val mq = LocalMq.current
    val currentTranscript by rememberUpdatedState(onTranscript)
    val currentDraft by rememberUpdatedState(draft)
    val launcher = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
        controller.onPermissionResult(granted, currentDraft)
    }
    DisposableEffect(controller) {
        controller.listener = { text -> currentTranscript(text) }
        controller.permissionRequester = { launcher.launch(Manifest.permission.RECORD_AUDIO) }
        onDispose { controller.dispose() }
    }
    val status = controller.status
    val listening = status == ChatVoiceStatus.LISTENING
    Box(
        modifier.size(46.dp).clip(CircleShape)
            .background(if (listening) mq.accentSoft else mq.surface)
            .clickableNoRipple {
                val granted = ContextCompat.checkSelfPermission(context, Manifest.permission.RECORD_AUDIO) ==
                    PackageManager.PERMISSION_GRANTED
                controller.toggle(currentDraft, granted)
            },
        contentAlignment = Alignment.Center,
    ) {
        Icon(
            Icons.Rounded.Mic,
            ChatVoicePolicy.iconDescription(status),
            Modifier.size(21.dp),
            tint = if (listening) mq.accent else mq.textFaint,
        )
    }
}

/** 语音状态的如实说明 + 可执行的下一步；空闲时不占位。 */
@Composable
internal fun ChatVoiceStatusRow(
    controller: ChatVoiceController,
    draft: String,
    modifier: Modifier = Modifier,
) {
    val status = controller.status
    val text = ChatVoicePolicy.statusText(status)
    if (text.isEmpty()) return
    val mq = LocalMq.current
    val context = LocalContext.current
    val currentDraft by rememberUpdatedState(draft)
    Row(modifier, verticalAlignment = Alignment.CenterVertically) {
        Text(
            text,
            style = MaterialTheme.typography.labelSmall,
            color = if (status == ChatVoiceStatus.LISTENING) mq.accent else mq.textSoft,
            modifier = Modifier.weight(1f),
        )
        ChatVoicePolicy.retryText(status)?.let { retry ->
            Text(
                retry,
                style = MaterialTheme.typography.labelSmall,
                color = mq.accent,
                modifier = Modifier.clickableNoRipple {
                    val granted = ContextCompat.checkSelfPermission(context, Manifest.permission.RECORD_AUDIO) ==
                        PackageManager.PERMISSION_GRANTED
                    controller.retry(currentDraft, granted)
                }.padding(horizontal = SpaceXs, vertical = SpaceSm),
            )
        }
    }
}
