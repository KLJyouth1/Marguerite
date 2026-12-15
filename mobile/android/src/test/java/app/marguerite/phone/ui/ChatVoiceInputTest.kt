package app.marguerite.phone.ui

import android.Manifest
import android.app.Activity
import android.content.Intent
import android.content.pm.PackageManager
import android.media.AudioRecord
import android.os.Build
import android.os.Bundle
import android.os.Looper
import android.speech.RecognitionListener
import android.speech.SpeechRecognizer
import androidx.compose.foundation.layout.Column
import androidx.compose.ui.platform.ComposeView
import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.core.content.ContextCompat
import app.marguerite.phone.MainActivity
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.Dispatchers
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotSame
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import kotlin.coroutines.CoroutineContext

/**
 * 会话输入区语音输入的诚实性用例。
 *
 * 钉住七件事：
 *  1. 识别器不可用时如实显示「不可用」，绝不出现「正在听」，并且不白要一次麦克风权限；
 *  2. 点麦克风才申请 RECORD_AUDIO（按需），被拒绝后如实显示「未授权」并给出**真的会再申请**的入口；
 *  3. 授权后才真的开始听，转写（partial / final）接在原有草稿后面写进输入框；
 *  4. 识别器创建失败同样落到「不可用」，不假装可用；
 *  5. 麦克风预检看的是**实际输入设备**：只声明 `android.hardware.microphone` 而实际设备数为 0 时
 *     直接落不可用态；API < 28 没有 `getMicrophones()`，回落成只看声明；
 *  6. **能力层**（2026-12-15 设备实测补的第三层）：平台层仍报有输入设备、但 HAL 层开不出输入源时，
 *     已授权必须真开一次 `AudioRecord` 探测；探测不成立直接落不可用态，不进监听、不白要权限；
 *     未授权时**一探测都不许发生**；探测抛异常按不可用，绝不冒充可用；
 *  7. 探测不在调用线程（主线程）上跑，探测结果回到主线程才创建并启动识别器。
 *
 * 边界：这是 Robolectric + Compose 语义树上的行为证据，**不是**真机验收 —— 不覆盖真实系统识别服务、
 * 真实录音与厂商 ROM 的权限弹窗行为；「实际输入设备数」与「AudioRecord 能否初始化」这两项在 Robolectric
 * 上没有对应 shadow，只能经 [ChatMicrophoneProbe] / [ChatMicrophoneCaptureProbe] 的接缝注入，
 * 真机读数见设备轮证据。
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class ChatVoiceInputTest {
    @get:Rule
    val compose = createAndroidComposeRule<MainActivity>()

    private class FakeRecognizer : VoiceRecognizer {
        var captured: RecognitionListener? = null
        var started = 0
        var destroyed = 0
        var startThread: Thread? = null
        override fun setListener(listener: RecognitionListener) { captured = listener }
        override fun start(intent: Intent) {
            started++
            startThread = Thread.currentThread()
        }
        override fun stop() {}
        override fun destroy() { destroyed++ }
    }

    /** 探测必须跑在后台线程上：这里用「另起线程 + 同步 join」的调度器，断言因此不必轮询墙钟。 */
    private object JoiningOffThreadDispatcher : CoroutineDispatcher() {
        override fun dispatch(context: CoroutineContext, block: Runnable) {
            val worker = Thread { block.run() }
            worker.start()
            worker.join()
        }

        override fun isDispatchNeeded(context: CoroutineContext): Boolean = true
    }

    private fun controller(
        available: Boolean,
        recognizer: VoiceRecognizer?,
        capture: () -> Boolean = { true },
    ): ChatVoiceController {
        // 夹具：这台设备既声明了麦克风、也真的有一个输入设备。声明项走真实的 PackageManager 读数；
        // 「实际输入设备数」经 ChatMicrophoneProbe 的接缝注入 —— Robolectric 没有
        // ShadowAudioManager.getMicrophones()，真实读数在 JVM 上不可得（真机取证见设备轮）。
        // 能力层探测同样经接缝注入：Unconfined 让它在测试线程上同步完成，判定链因此逐条可断言。
        shadowOf(compose.activity.packageManager).setSystemFeature(PackageManager.FEATURE_MICROPHONE, true)
        return ChatVoiceController(
            compose.activity,
            microphone = { ChatMicrophoneProbe.available(compose.activity, inputDevices = { 1 }) },
            available = { available },
            factory = { recognizer },
            capture = capture,
            probeDispatcher = Dispatchers.Unconfined,
        )
    }

    private fun render(controller: ChatVoiceController, draft: String = "", onTranscript: (String) -> Unit = {}) {
        val activity = compose.activity
        activity.runOnUiThread {
            val view = ComposeView(activity)
            activity.setContentView(view)
            view.setContent {
                MargueriteTheme("light") {
                    Column {
                        ChatVoiceStatusRow(controller, draft)
                        ChatVoiceInput(controller, draft, onTranscript)
                    }
                }
            }
        }
        compose.waitForIdle()
    }

    private fun clickMic(controller: ChatVoiceController) {
        compose.onNodeWithContentDescription(ChatVoicePolicy.iconDescription(controller.status)).performClick()
        compose.waitForIdle()
    }

    private fun results(text: String): Bundle = Bundle().apply {
        putStringArrayList(SpeechRecognizer.RESULTS_RECOGNITION, arrayListOf(text))
    }

    private val listeningText = ChatVoicePolicy.statusText(ChatVoiceStatus.LISTENING)

    @Test fun recognizerUnavailableShowsHonestUnavailableAndNeverFakeListening() {
        val recognizer = FakeRecognizer()
        val controller = controller(available = false, recognizer = recognizer)
        render(controller)

        clickMic(controller)

        assertEquals(ChatVoiceStatus.UNAVAILABLE, controller.status)
        compose.onNodeWithText(ChatVoicePolicy.statusText(ChatVoiceStatus.UNAVAILABLE)).assertExists()
        compose.onNodeWithContentDescription("语音输入不可用").assertExists()
        compose.onAllNodesWithText(listeningText).assertCountEquals(0)
        assertEquals("不可用时不得启动识别器", 0, recognizer.started)
        assertNull("没有识别器就不该白要一次麦克风权限", shadowOf(compose.activity).lastRequestedPermission)

        // 「重新检测」是真的入口：再点一次仍如实回到不可用，不崩、不假绿。
        compose.onNodeWithText("重新检测语音识别").performClick()
        compose.waitForIdle()
        assertEquals(ChatVoiceStatus.UNAVAILABLE, controller.status)
        compose.onAllNodesWithText(listeningText).assertCountEquals(0)
    }

    @Test fun micRequestsRecordAudioOnDemandAndDenialStaysHonestWithRetry() {
        val recognizer = FakeRecognizer()
        val controller = controller(available = true, recognizer = recognizer)
        render(controller)

        clickMic(controller)

        val request = shadowOf(compose.activity).lastRequestedPermission
        assertEquals(
            "点麦克风必须按需申请 RECORD_AUDIO",
            listOf(Manifest.permission.RECORD_AUDIO),
            request.requestedPermissions.toList(),
        )
        assertEquals("申请期间不得启动识别器", 0, recognizer.started)
        compose.onAllNodesWithText(listeningText).assertCountEquals(0)

        val dispatched = compose.activity.activityResultRegistry.dispatchResult(
            request.requestCode, Activity.RESULT_CANCELED, Intent(),
        )
        assertTrue("测试必须把拒绝结果送进真实 ActivityResultRegistry", dispatched)
        compose.waitForIdle()

        assertEquals(ChatVoiceStatus.PERMISSION_DENIED, controller.status)
        compose.onNodeWithText(ChatVoicePolicy.statusText(ChatVoiceStatus.PERMISSION_DENIED)).assertExists()
        compose.onNodeWithContentDescription("语音输入未授权").assertExists()
        compose.onAllNodesWithText(listeningText).assertCountEquals(0)
        assertEquals("被拒绝后不得启动识别器", 0, recognizer.started)

        // 再次申请入口是真的：点它会再把权限请求交给系统。
        compose.onNodeWithText("再次申请麦克风权限").performClick()
        compose.waitForIdle()
        assertEquals(
            listOf(Manifest.permission.RECORD_AUDIO),
            shadowOf(compose.activity).lastRequestedPermission.requestedPermissions.toList(),
        )
    }

    @Test fun grantedPermissionStartsListeningAndTranscriptFlowsIntoTheComposer() {
        val recognizer = FakeRecognizer()
        val controller = controller(available = true, recognizer = recognizer)
        var heard = ""
        render(controller, draft = "已有草稿", onTranscript = { heard = it })

        // 「已授权」分支走控制器真实判定链；系统弹框 RESULT_OK 的解析归 androidx 契约，这里不重放。
        compose.runOnIdle { controller.toggle("已有草稿", permissionGranted = true) }
        compose.waitForIdle()

        assertEquals(ChatVoiceStatus.LISTENING, controller.status)
        compose.onNodeWithText(listeningText).assertExists()
        assertEquals("授权后必须真的开始听", 1, recognizer.started)

        compose.runOnIdle { recognizer.captured!!.onPartialResults(results("你好")) }
        compose.waitForIdle()
        assertEquals("边说边转写必须接在原有草稿后面", "已有草稿你好", heard)

        compose.runOnIdle { recognizer.captured!!.onResults(results("你好世界")) }
        compose.waitForIdle()
        assertEquals("已有草稿你好世界", heard)
        assertEquals(ChatVoiceStatus.IDLE, controller.status)
        compose.onAllNodesWithText(listeningText).assertCountEquals(0)
        assertEquals("终态后识别器必须释放", 1, recognizer.destroyed)
    }

    @Test fun recognizerCreationFailureIsShownAsUnavailableNotListening() {
        val controller = controller(available = true, recognizer = null)
        render(controller)

        compose.runOnIdle { controller.toggle("", permissionGranted = true) }
        compose.waitForIdle()

        assertEquals(ChatVoiceStatus.UNAVAILABLE, controller.status)
        compose.onNodeWithText(ChatVoicePolicy.statusText(ChatVoiceStatus.UNAVAILABLE)).assertExists()
        compose.onNodeWithContentDescription("语音输入不可用").assertExists()
        compose.onAllNodesWithText(listeningText).assertCountEquals(0)
    }

    /**
     * 模拟机取证缺陷 2：AVD `hw.audioInput=no` 时，应用此前会先进入监听态「正在听…」，
     * 约 5s 后系统识别器失败才显示「没听清」。开始监听前必须先判定麦克风硬件。
     */
    @Test fun noMicrophoneHardwareLandsInUnavailableWithoutListeningOrAskingForPermission() {
        val pm = compose.activity.packageManager
        shadowOf(pm).setSystemFeature(PackageManager.FEATURE_MICROPHONE, false)
        assertFalse("夹具必须真的没有麦克风硬件", pm.hasSystemFeature(PackageManager.FEATURE_MICROPHONE))
        // 权限也给：即便已授权，没有硬件也不得进入监听态。
        shadowOf(RuntimeEnvironment.getApplication()).grantPermissions(Manifest.permission.RECORD_AUDIO)
        val recognizer = FakeRecognizer()
        val controller = ChatVoiceController(compose.activity, available = { true }, factory = { recognizer })
        render(controller)

        clickMic(controller)

        assertEquals(ChatVoiceStatus.MIC_UNAVAILABLE, controller.status)
        compose.onNodeWithText(ChatVoicePolicy.statusText(ChatVoiceStatus.MIC_UNAVAILABLE)).assertExists()
        compose.onNodeWithContentDescription("语音输入不可用").assertExists()
        compose.onAllNodesWithText(listeningText).assertCountEquals(0)
        assertEquals("没有麦克风时不得启动识别器", 0, recognizer.started)
        assertNull("没有麦克风时不得白要一次麦克风权限", shadowOf(compose.activity).lastRequestedPermission)

        // 「重新检测麦克风」是真的入口：再点一次仍如实回到不可用，不崩、不假绿。
        compose.onNodeWithText("重新检测麦克风").performClick()
        compose.waitForIdle()
        assertEquals(ChatVoiceStatus.MIC_UNAVAILABLE, controller.status)
        compose.onAllNodesWithText(listeningText).assertCountEquals(0)
    }

    /**
     * 上一轮设备实测漏掉的情形：系统**声明**了 `android.hardware.microphone`（AVD `hw.audioInput=no`
     * 时依然声明），但实际输入设备数为 0 —— 预检必须落不可用态，不进监听、不白要一次权限。
     */
    @Test fun microphoneFeatureWithoutAnyActualInputDeviceLandsInUnavailableWithoutListeningOrAskingForPermission() {
        val pm = compose.activity.packageManager
        shadowOf(pm).setSystemFeature(PackageManager.FEATURE_MICROPHONE, true)
        assertTrue("夹具必须真的声明了麦克风", pm.hasSystemFeature(PackageManager.FEATURE_MICROPHONE))
        // 权限也给：即便已授权，没有实际输入设备也不得进入监听态。
        shadowOf(RuntimeEnvironment.getApplication()).grantPermissions(Manifest.permission.RECORD_AUDIO)
        val recognizer = FakeRecognizer()
        var deviceQueries = 0
        val controller = ChatVoiceController(
            compose.activity,
            microphone = {
                ChatMicrophoneProbe.available(compose.activity, inputDevices = { deviceQueries++; 0 })
            },
            available = { true },
            factory = { recognizer },
        )
        render(controller)

        clickMic(controller)

        assertEquals("预检必须真的去问实际输入设备", 1, deviceQueries)
        assertEquals(ChatVoiceStatus.MIC_UNAVAILABLE, controller.status)
        compose.onNodeWithText(ChatVoicePolicy.statusText(ChatVoiceStatus.MIC_UNAVAILABLE)).assertExists()
        compose.onNodeWithContentDescription("语音输入不可用").assertExists()
        compose.onAllNodesWithText(listeningText).assertCountEquals(0)
        assertEquals("没有实际输入设备时不得启动识别器", 0, recognizer.started)
        assertNull("没有实际输入设备时不得白要一次麦克风权限", shadowOf(compose.activity).lastRequestedPermission)

        // 「重新检测麦克风」是真的入口：再点一次仍如实回到不可用，不崩、不假绿。
        compose.onNodeWithText("重新检测麦克风").performClick()
        compose.waitForIdle()
        assertEquals(ChatVoiceStatus.MIC_UNAVAILABLE, controller.status)
        compose.onAllNodesWithText(listeningText).assertCountEquals(0)
    }

    /**
     * `AudioManager.getMicrophones()` 是 API 28 才有的，而 minSdk 是 26：API < 28 必须回落成只看系统声明，
     * 既不去碰实际设备数，也不把「读不到」误判成没有麦克风。
     */
    @Test fun belowApi28FallsBackToTheFeatureDeclaration() {
        val pm = compose.activity.packageManager
        shadowOf(pm).setSystemFeature(PackageManager.FEATURE_MICROPHONE, true)
        var deviceQueries = 0
        val probe = ChatMicrophoneProbe.available(
            compose.activity,
            apiLevel = Build.VERSION_CODES.O,
            inputDevices = { deviceQueries++; 0 },
        )
        assertTrue("API < 28 没有 getMicrophones()，必须回落成只看系统声明", probe)
        assertEquals("回落时不得去问实际输入设备", 0, deviceQueries)

        // 控制器因此在 API < 28 上照常可用：授权后真的开始听（能力层探测经接缝放行）。
        val recognizer = FakeRecognizer()
        val controller = ChatVoiceController(
            compose.activity,
            microphone = { probe },
            available = { true },
            factory = { recognizer },
            capture = { true },
            probeDispatcher = Dispatchers.Unconfined,
        )
        compose.runOnIdle { controller.toggle("", permissionGranted = true) }
        compose.waitForIdle()
        assertEquals(ChatVoiceStatus.LISTENING, controller.status)
        assertEquals("授权后必须真的开始听", 1, recognizer.started)
    }

    // ------------------------------------------------------------------ 能力层（第三层）

    private fun grantRecordAudio() {
        shadowOf(RuntimeEnvironment.getApplication()).grantPermissions(Manifest.permission.RECORD_AUDIO)
        assertTrue(
            "夹具必须真的处于已授权（否则探测根本不成立）",
            ContextCompat.checkSelfPermission(compose.activity, Manifest.permission.RECORD_AUDIO) ==
                PackageManager.PERMISSION_GRANTED,
        )
    }

    /**
     * 2026-12-15 设备实测：平台层仍报有输入设备（`getMicrophones()` 非空），HAL 层却开不出输入源。
     * 这时只靠声明层 + 设备层会放行，用户白等约 5s 才看到「没听清」——已授权时必须真开一次 AudioRecord，
     * 探测不成立直接落不可用态：不进监听态、不白要权限。
     */
    @Test fun inputDevicesPresentButCaptureProbeFailsLandsInUnavailableWithoutListeningOrAskingForPermission() {
        val pm = compose.activity.packageManager
        shadowOf(pm).setSystemFeature(PackageManager.FEATURE_MICROPHONE, true)
        grantRecordAudio()
        val recognizer = FakeRecognizer()
        var probes = 0
        val controller = ChatVoiceController(
            compose.activity,
            microphone = { ChatMicrophoneProbe.available(compose.activity, inputDevices = { 1 }) },
            available = { true },
            factory = { recognizer },
            capture = { probes++; false },
            probeDispatcher = Dispatchers.Unconfined,
        )
        render(controller)

        clickMic(controller)

        assertEquals("已授权时必须真的做一次能力探测", 1, probes)
        assertEquals(ChatVoiceStatus.MIC_UNAVAILABLE, controller.status)
        compose.onNodeWithText(ChatVoicePolicy.statusText(ChatVoiceStatus.MIC_UNAVAILABLE)).assertExists()
        compose.onNodeWithContentDescription("语音输入不可用").assertExists()
        compose.onAllNodesWithText(listeningText).assertCountEquals(0)
        assertEquals("探测不成立时不得启动识别器", 0, recognizer.started)
        assertNull("探测不成立时不得白要一次麦克风权限", shadowOf(compose.activity).lastRequestedPermission)

        // 「重新检测麦克风」是真的入口：再点一次仍如实回到不可用，不崩、不假绿。
        compose.onNodeWithText("重新检测麦克风").performClick()
        compose.waitForIdle()
        assertEquals(ChatVoiceStatus.MIC_UNAVAILABLE, controller.status)
        compose.onAllNodesWithText(listeningText).assertCountEquals(0)
        assertEquals("重新检测必须再探一次", 2, probes)
    }

    /** 探测成立时既有流程一个字节都不许少：真的创建识别器、真的开始听。 */
    @Test fun captureProbeSuccessOnGrantedDeviceStillEntersTheExistingListeningFlow() {
        shadowOf(compose.activity.packageManager).setSystemFeature(PackageManager.FEATURE_MICROPHONE, true)
        grantRecordAudio()
        val recognizer = FakeRecognizer()
        var probes = 0
        val controller = ChatVoiceController(
            compose.activity,
            microphone = { ChatMicrophoneProbe.available(compose.activity, inputDevices = { 1 }) },
            available = { true },
            factory = { recognizer },
            capture = { probes++; true },
            probeDispatcher = Dispatchers.Unconfined,
        )
        render(controller)

        clickMic(controller)

        assertEquals("已授权时必须真的做一次能力探测", 1, probes)
        assertEquals(ChatVoiceStatus.LISTENING, controller.status)
        compose.onNodeWithText(listeningText).assertExists()
        assertEquals("探测成立后必须真的开始听", 1, recognizer.started)
    }

    /** 未授权时一探测都不许发生：未授权的 AudioRecord 必然失败，会把「缺权限」误判成「没有麦克风」。 */
    @Test fun ungrantedPermissionNeverRunsTheCaptureProbeAndStillAsksForPermission() {
        shadowOf(compose.activity.packageManager).setSystemFeature(PackageManager.FEATURE_MICROPHONE, true)
        shadowOf(RuntimeEnvironment.getApplication()).denyPermissions(Manifest.permission.RECORD_AUDIO)
        assertFalse(
            "夹具必须真的处于未授权",
            ContextCompat.checkSelfPermission(compose.activity, Manifest.permission.RECORD_AUDIO) ==
                PackageManager.PERMISSION_GRANTED,
        )
        val recognizer = FakeRecognizer()
        var probes = 0
        val controller = ChatVoiceController(
            compose.activity,
            microphone = { ChatMicrophoneProbe.available(compose.activity, inputDevices = { 1 }) },
            available = { true },
            factory = { recognizer },
            capture = { probes++; true },
            probeDispatcher = Dispatchers.Unconfined,
        )
        render(controller)

        clickMic(controller)

        assertEquals("未授权时不得触发能力探测", 0, probes)
        assertEquals(ChatVoiceStatus.PERMISSION_REQUIRED, controller.status)
        assertEquals(
            "未授权必须走既有授权流程",
            listOf(Manifest.permission.RECORD_AUDIO),
            shadowOf(compose.activity).lastRequestedPermission.requestedPermissions.toList(),
        )
        assertEquals("申请期间不得启动识别器", 0, recognizer.started)
        compose.onAllNodesWithText(listeningText).assertCountEquals(0)
    }

    /** 探测抛异常按不可用，绝不冒充可用。 */
    @Test fun captureProbeThrowingIsTreatedAsUnavailableNeverAsAvailable() {
        shadowOf(compose.activity.packageManager).setSystemFeature(PackageManager.FEATURE_MICROPHONE, true)
        grantRecordAudio()
        val recognizer = FakeRecognizer()
        val controller = ChatVoiceController(
            compose.activity,
            microphone = { ChatMicrophoneProbe.available(compose.activity, inputDevices = { 1 }) },
            available = { true },
            factory = { recognizer },
            capture = { throw IllegalStateException("failed to create alsa source for 'AUDIO_DEVICE_IN_BUILTIN_MIC'") },
            probeDispatcher = Dispatchers.Unconfined,
        )
        render(controller)

        clickMic(controller)

        assertEquals(ChatVoiceStatus.MIC_UNAVAILABLE, controller.status)
        compose.onNodeWithText(ChatVoicePolicy.statusText(ChatVoiceStatus.MIC_UNAVAILABLE)).assertExists()
        compose.onAllNodesWithText(listeningText).assertCountEquals(0)
        assertEquals("探测抛异常时不得启动识别器", 0, recognizer.started)
    }

    /** 探测不得阻塞主线程：探测跑在后台线程上，识别器仍回到主线程上创建与启动。 */
    @Test fun captureProbeRunsOffTheCallerThreadAndTheRecognizerStartsOnTheMainThread() {
        shadowOf(compose.activity.packageManager).setSystemFeature(PackageManager.FEATURE_MICROPHONE, true)
        grantRecordAudio()
        val recognizer = FakeRecognizer()
        val caller = Thread.currentThread()
        var probeThread: Thread? = null
        val controller = ChatVoiceController(
            compose.activity,
            microphone = { true },
            available = { true },
            factory = { recognizer },
            capture = { probeThread = Thread.currentThread(); true },
            probeDispatcher = JoiningOffThreadDispatcher,
        )
        render(controller)

        compose.runOnIdle { controller.toggle("", permissionGranted = true) }
        shadowOf(Looper.getMainLooper()).idle()
        compose.waitForIdle()

        assertNotSame("探测不得跑在调用线程（主线程）上", caller, probeThread)
        assertEquals(ChatVoiceStatus.LISTENING, controller.status)
        assertEquals("探测成立后必须真的开始听", 1, recognizer.started)
        assertSame("识别器必须在主线程上启动", caller, recognizer.startThread)
    }

    // ------------------------------------------------------------------ 能力层判据链（探测对象本身）

    private class ScriptedHandle(
        override val initialized: Boolean,
        private val onRelease: () -> Unit = {},
    ) : ChatMicrophoneCaptureProbe.Handle {
        var releases = 0
            private set
        override fun release() {
            releases++
            onRelease()
        }
    }

    @Test fun captureProbeReleasesTheRecordImmediatelyAndReportsInitialized() {
        var opened = 0
        val handle = ScriptedHandle(initialized = true)
        val usable = ChatMicrophoneCaptureProbe.available(
            minBufferSize = { 6400 },
            opener = { buffer ->
                opened++
                assertEquals("探测必须把 getMinBufferSize 的读数原样交给 AudioRecord", 6400, buffer)
                handle
            },
        )
        assertTrue("已初始化的 AudioRecord 必须判可用", usable)
        assertEquals("探测必须真的创建一次", 1, opened)
        assertEquals("探测完必须立刻 release，不得留着录音句柄", 1, handle.releases)
    }

    @Test fun captureProbeRejectsNonPositiveMinBufferSizeWithoutOpeningAnything() {
        var opened = 0
        val usable = ChatMicrophoneCaptureProbe.available(
            minBufferSize = { AudioRecord.ERROR },
            opener = { opened++; ScriptedHandle(initialized = true) },
        )
        assertFalse("getMinBufferSize <= 0 必须判不可用", usable)
        assertEquals("读不到缓冲区大小时连实例都不许创建", 0, opened)
    }

    @Test fun captureProbeRejectsUninitializedRecordAndStillReleasesIt() {
        val handle = ScriptedHandle(initialized = false)
        val usable = ChatMicrophoneCaptureProbe.available(
            minBufferSize = { 6400 },
            opener = { handle },
        )
        assertFalse("state != STATE_INITIALIZED 必须判不可用", usable)
        assertEquals("即便不可用也必须立刻释放", 1, handle.releases)
    }

    @Test fun captureProbeTreatsAnyExceptionAsUnavailable() {
        assertFalse(
            "创建抛异常不得冒充可用",
            ChatMicrophoneCaptureProbe.available(
                minBufferSize = { 6400 },
                opener = { throw IllegalStateException("failed to create alsa source") },
            ),
        )
        assertFalse(
            "getMinBufferSize 抛异常不得冒充可用",
            ChatMicrophoneCaptureProbe.available(
                minBufferSize = { throw RuntimeException("audio service is gone") },
                opener = { ScriptedHandle(initialized = true) },
            ),
        )
        assertFalse(
            "打开返回 null 不得冒充可用",
            ChatMicrophoneCaptureProbe.available(minBufferSize = { 6400 }, opener = { null }),
        )
    }
}
