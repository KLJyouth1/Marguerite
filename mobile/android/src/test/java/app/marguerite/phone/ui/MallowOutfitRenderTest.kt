package app.marguerite.phone.ui

import android.graphics.Bitmap
import android.graphics.Canvas
import android.view.View
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.ComposeView
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.unit.dp
import app.marguerite.phone.MainActivity
import app.marguerite.phone.MallowGrowth
import org.junit.Assert.assertFalse
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/**
 * 解锁物不是纯装饰：每一件状态形象都必须**真的画在形象上**。
 *
 * 判据是像素而不是源码字面：在「减少动效」下形象落静态终态，所以两次渲染的差异只可能来自装扮本身；
 * 任何一件装扮画出来与「不穿」一模一样，就说明它是装饰性占位（变异：把绘制分支删掉 → 本用例必须红）。
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class MallowOutfitRenderTest {
    @get:Rule
    val compose = createAndroidComposeRule<MainActivity>()

    private fun pixelsOf(outfit: String?): IntArray {
        val activity = compose.activity
        activity.runOnUiThread {
            val view = ComposeView(activity)
            activity.setContentView(view)
            view.setContent {
                MargueriteTheme("light") {
                    CompositionLocalProvider(LocalReduceMotion provides true) {
                        Box(Modifier.size(120.dp)) { MallowAvatar(120.dp, MallowState.IDLE, outfit = outfit) }
                    }
                }
            }
        }
        compose.waitForIdle()
        val view = activity.window.decorView
        check(view.width > 0 && view.height > 0) { "Compose 视图尚未完成布局：${view.width}x${view.height}" }
        val bitmap = Bitmap.createBitmap(view.width, view.height, Bitmap.Config.ARGB_8888)
        activity.runOnUiThread {
            view.setLayerType(View.LAYER_TYPE_SOFTWARE, null)
            view.draw(Canvas(bitmap))
        }
        val pixels = IntArray(bitmap.width * bitmap.height)
        bitmap.getPixels(pixels, 0, bitmap.width, 0, 0, bitmap.width, bitmap.height)
        return pixels
    }

    @Test fun everyUnlockableOutfitIsActuallyDrawnOnTheAvatar() {
        val bare = pixelsOf(null)
        MallowGrowth.OUTFITS.forEach { id ->
            val dressed = pixelsOf(id)
            assertFalse("装扮 $id 必须真的画在形象上（与不穿时的像素必须不同）", bare.contentEquals(dressed))
        }
    }

    @Test fun differentOutfitsDoNotDrawTheSameThing() {
        val scarf = pixelsOf("moon-scarf")
        val ribbon = pixelsOf("golden-ribbon")
        assertFalse("两件不同装扮不得画出同一张图", scarf.contentEquals(ribbon))
    }
}
