package app.marguerite.phone.ui

import android.app.Activity
import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.content.pm.ActivityInfo
import android.content.pm.PackageManager
import android.content.pm.ResolveInfo
import android.hardware.camera2.CameraManager
import android.net.Uri
import android.provider.MediaStore
import androidx.activity.compose.LocalActivityResultRegistryOwner
import androidx.activity.result.ActivityResultRegistry
import androidx.activity.result.ActivityResultRegistryOwner
import androidx.activity.result.contract.ActivityResultContract
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.platform.ComposeView
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performSemanticsAction
import androidx.core.app.ActivityOptionsCompat
import app.marguerite.phone.AppModel
import app.marguerite.phone.KeyBridge
import app.marguerite.phone.MainActivity
import app.marguerite.phone.PrivateStore
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import org.robolectric.shadows.ShadowCameraCharacteristics
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey

/**
 * 拍照入口的预检与失败反馈（模拟机取证缺陷 1）。
 *
 * 实测（AVD，`hw.camera.back/front=none`）：`pm list features` 仍声明 camera、query-activities 仍返回
 * com.android.camera2，应用直接 startActivityForResult(IMAGE_CAPTURE) → 系统相机崩溃 → 系统连带
 * Force finishing 本应用，用户被踢回桌面，而应用自身没有任何失败提示（RESULT_CANCELED 走静默路径）。
 *
 * 这里钉住四件事：
 *  1. 没有相机硬件 / 没有能接 IMAGE_CAPTURE 的应用 / **声明与 Activity 都在但实际相机设备数为 0** 时
 *     **不发 Intent**，界面如实说「本机没有可用的相机」并给出下一步；
 *  2. 相机可用时外跳能力不得被删掉（IMAGE_CAPTURE 真的发出去）；
 *  3. 取消（RESULT_CANCELED）与 ActivityNotFoundException 都必须给出失败反馈，且失败时绝不伪造附件；
 *  4. 实际设备数这一项走真实 `CameraManager.getCameraIdList()`（Robolectric 的 ShadowCameraManager），
 *     预检的接缝 [ChatAttachments.cameraAvailable] 的 `cameraDevices` 参数也单独取证。
 *
 * 边界：Robolectric 的临时 dataDir 下 FileProvider 解析不到配置根（实测 "Failed to find configured root
 * that contains …"），所以拍照输出 URI 由 [ChatScreen] 的 captureOutput 注入；预检、Intent 发出、
 * 结果回放与文案全部走真实实现。这是 JVM 行为证据，**不是**真机验收。
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class ChatCameraEntryTest {
    private class JceKeyBridge : KeyBridge {
        private val keys = linkedMapOf<String, SecretKey>()
        override fun getOrCreate(alias: String): SecretKey = keys.getOrPut(alias) {
            KeyGenerator.getInstance("AES").apply { init(256) }.generateKey()
        }
        override fun delete(alias: String) { keys.remove(alias) }
    }

    /** 本机没有任何应用能接 IMAGE_CAPTURE：与真机「相机应用不在 / 起不来」同构。 */
    private class ThrowingRegistry : ActivityResultRegistry() {
        override fun <I, O> onLaunch(
            requestCode: Int,
            contract: ActivityResultContract<I, O>,
            input: I,
            options: ActivityOptionsCompat?,
        ) {
            throw ActivityNotFoundException("本机没有能接 IMAGE_CAPTURE 的应用")
        }
    }

    private class ThrowingOwner : ActivityResultRegistryOwner {
        private val registry = ThrowingRegistry()
        override val activityResultRegistry: ActivityResultRegistry get() = registry
    }

    @get:Rule
    val compose = createAndroidComposeRule<MainActivity>()

    private val fakeCapture: (Context, String) -> Uri? = { _, id ->
        Uri.parse("content://app.marguerite.phone.test/capture-$id.jpg")
    }

    private fun model(name: String): AppModel {
        val context = RuntimeEnvironment.getApplication()
        val prefs = context.getSharedPreferences("chat-camera-$name-${System.nanoTime()}", Context.MODE_PRIVATE)
        prefs.edit().clear()
            .putBoolean("onboarded", true)
            .putString("theme", "light")
            .putString("userName", "验收用户")
            .putString("assistantName", "玛格丽特")
            .commit()
        return AppModel(prefs, PrivateStore(context, JceKeyBridge()))
    }

    private fun setCameraFeature(present: Boolean) {
        shadowOf(compose.activity.packageManager).setSystemFeature(PackageManager.FEATURE_CAMERA_ANY, present)
    }

    private fun registerCameraApp() {
        shadowOf(compose.activity.packageManager).addResolveInfoForIntent(
            Intent(MediaStore.ACTION_IMAGE_CAPTURE),
            ResolveInfo().apply {
                activityInfo = ActivityInfo().apply {
                    packageName = "com.android.camera2"
                    name = "com.android.camera2.CameraActivity"
                }
            },
        )
    }

    private fun cameraManager(): CameraManager =
        compose.activity.getSystemService(CameraManager::class.java)

    /** 实际相机设备：真机上是 CameraManager 的读数，这里由 ShadowCameraManager 提供同构读数。 */
    private fun setCameraDevice(present: Boolean) {
        val shadow = shadowOf(cameraManager())
        val exists = cameraManager().cameraIdList.contains("0")
        if (present && !exists) {
            shadow.addCamera("0", ShadowCameraCharacteristics.newCameraCharacteristics())
        } else if (!present && exists) {
            shadow.removeCamera("0")
        }
    }

    private fun renderChat(model: AppModel, owner: ActivityResultRegistryOwner? = null) {
        val activity = compose.activity
        activity.runOnUiThread {
            val view = ComposeView(activity)
            activity.setContentView(view)
            view.setContent {
                MargueriteTheme("light") {
                    if (owner == null) {
                        ChatScreen(model, Navigator(), captureOutput = fakeCapture)
                    } else {
                        CompositionLocalProvider(LocalActivityResultRegistryOwner provides owner) {
                            ChatScreen(model, Navigator(), captureOutput = fakeCapture)
                        }
                    }
                }
            }
        }
        compose.waitForIdle()
    }

    private fun tapCameraEntry() {
        compose.onNodeWithContentDescription("添加").performClick()
        compose.waitForIdle()
        compose.onNodeWithText("拍照").performSemanticsAction(SemanticsActions.OnClick)
        compose.waitForIdle()
    }

    private fun assertNoCaptureIntentSent() {
        val activity = compose.activity
        assertNull("没有可用相机时不得发出拍照 Intent", shadowOf(activity).peekNextStartedActivityForResult())
        assertNull("没有可用相机时不得发出任何跳转", shadowOf(activity).peekNextStartedActivity())
    }

    @Test fun noCameraHardwareNeverSendsTheCaptureIntentAndSaysSo() {
        setCameraFeature(present = false)
        setCameraDevice(present = true)
        assertFalse(
            "夹具必须真的没有相机硬件",
            compose.activity.packageManager.hasSystemFeature(PackageManager.FEATURE_CAMERA_ANY),
        )
        assertFalse("预检必须判不可用", ChatAttachments.cameraAvailable(compose.activity))
        renderChat(model("no-feature"))

        tapCameraEntry()

        assertNoCaptureIntentSent()
        compose.onNodeWithText(ChatAttachments.NO_CAMERA_NOTE).assertExists()
        compose.onAllNodesWithText("移除").assertCountEquals(0)
    }

    @Test fun cameraFeatureWithoutResolvableCameraAppNeverSendsTheCaptureIntent() {
        setCameraFeature(present = true)
        setCameraDevice(present = true)
        assertTrue(
            "夹具必须真的声明了相机硬件",
            compose.activity.packageManager.hasSystemFeature(PackageManager.FEATURE_CAMERA_ANY),
        )
        assertNull(
            "夹具必须真的没有能接 IMAGE_CAPTURE 的应用",
            compose.activity.packageManager.resolveActivity(Intent(MediaStore.ACTION_IMAGE_CAPTURE), 0),
        )
        assertFalse("预检必须判不可用", ChatAttachments.cameraAvailable(compose.activity))
        renderChat(model("no-app"))

        tapCameraEntry()

        assertNoCaptureIntentSent()
        compose.onNodeWithText(ChatAttachments.NO_CAMERA_NOTE).assertExists()
        compose.onAllNodesWithText("移除").assertCountEquals(0)
    }

    /**
     * 上一轮设备实测漏掉的情形：声明与相机 Activity 都在，**实际相机设备数却是 0**。
     * 这时发了 Intent 只会让系统相机起手就崩并把本应用踢回桌面，必须不发 Intent、如实说没有可用相机。
     */
    @Test fun cameraFeatureAndAppButNoActualCameraDeviceNeverSendsTheCaptureIntent() {
        setCameraFeature(present = true)
        registerCameraApp()
        setCameraDevice(present = false)
        assertTrue(
            "夹具必须真的声明了相机硬件",
            compose.activity.packageManager.hasSystemFeature(PackageManager.FEATURE_CAMERA_ANY),
        )
        assertTrue(
            "夹具必须真的解析得到能接 IMAGE_CAPTURE 的应用",
            compose.activity.packageManager.resolveActivity(Intent(MediaStore.ACTION_IMAGE_CAPTURE), 0) != null,
        )
        assertEquals("夹具必须真的一个实际相机设备都没有", 0, cameraManager().cameraIdList.size)
        assertFalse("预检必须判不可用", ChatAttachments.cameraAvailable(compose.activity))
        // 接缝取证：唯一不成立的只有「实际设备数」，把设备数脚本化成 1 预检就放行。
        assertTrue(
            "实际设备数这一项必须真的参与判定",
            ChatAttachments.cameraAvailable(compose.activity, cameraDevices = { 1 }),
        )
        renderChat(model("no-device"))

        tapCameraEntry()

        assertNoCaptureIntentSent()
        compose.onNodeWithText(ChatAttachments.NO_CAMERA_NOTE).assertExists()
        compose.onAllNodesWithText("移除").assertCountEquals(0)
    }

    @Test fun cameraAvailableStillSendsTheCaptureIntent() {
        setCameraFeature(present = true)
        registerCameraApp()
        setCameraDevice(present = true)
        assertEquals("夹具必须真的有一个实际相机设备", 1, cameraManager().cameraIdList.size)
        assertTrue("预检必须判可用", ChatAttachments.cameraAvailable(compose.activity))
        renderChat(model("available"))

        tapCameraEntry()

        val started = shadowOf(compose.activity).peekNextStartedActivityForResult()
        assertEquals("相机可用时拍照能力不得被删掉", MediaStore.ACTION_IMAGE_CAPTURE, started?.intent?.action)
        compose.onNodeWithText(ChatAttachments.NO_CAMERA_NOTE).assertDoesNotExist()
    }

    @Test fun canceledCaptureStatesTheFailureInsteadOfSilence() {
        setCameraFeature(present = true)
        registerCameraApp()
        setCameraDevice(present = true)
        renderChat(model("cancel"))

        tapCameraEntry()

        val started = shadowOf(compose.activity).peekNextStartedActivityForResult()
        assertEquals("相机必须真的被发起", MediaStore.ACTION_IMAGE_CAPTURE, started?.intent?.action)
        val dispatched = compose.activity.activityResultRegistry.dispatchResult(
            started!!.requestCode, Activity.RESULT_CANCELED, Intent(),
        )
        assertTrue("测试必须把取消结果送进真实 ActivityResultRegistry", dispatched)
        compose.waitForIdle()

        compose.onNodeWithText(ChatAttachments.CAPTURE_CANCELED_NOTE).assertExists()
        compose.onAllNodesWithText("移除").assertCountEquals(0)
    }

    @Test fun captureLaunchFailureStatesTheFailureInsteadOfSilence() {
        setCameraFeature(present = true)
        registerCameraApp()
        setCameraDevice(present = true)
        renderChat(model("launch-failed"), ThrowingOwner())

        tapCameraEntry()

        compose.onNodeWithText(ChatAttachments.CAPTURE_LAUNCH_FAILED_NOTE).assertExists()
        compose.onAllNodesWithText("移除").assertCountEquals(0)
    }
}
