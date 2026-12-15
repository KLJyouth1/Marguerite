package app.marguerite.phone.ui

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import androidx.test.core.app.ApplicationProvider
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import java.io.File

/** LOGO.md: Android 与 APP 内 mark 必须来自 brand/，不得重绘、改色。 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class Task115BrandAssetsTest {
    private val repoRoot = File("../../").canonicalFile

    private fun decodeOfficial(path: String): Bitmap {
        val file = File(repoRoot, path)
        assertTrue("缺少官方品牌资产：${file.absolutePath}", file.isFile)
        val options = BitmapFactory.Options().apply { inScaled = false; inPreferredConfig = Bitmap.Config.ARGB_8888 }
        return BitmapFactory.decodeFile(file.absolutePath, options)
    }

    private fun decodePackaged(resourceType: String, name: String): Bitmap? {
        val context = ApplicationProvider.getApplicationContext<android.content.Context>()
        val id = context.resources.getIdentifier(name, resourceType, context.packageName)
        assertNotEquals("APP 未打包官方资源 $resourceType/$name", 0, id)
        val options = BitmapFactory.Options().apply { inScaled = false; inPreferredConfig = Bitmap.Config.ARGB_8888 }
        // decodeResource 会按 density 缩放；直接读原始 PNG 流才能验证打包资产未被重绘。
        return context.resources.openRawResource(id).use { BitmapFactory.decodeStream(it, null, options) }
    }

    private fun assertSamePixels(expected: Bitmap, actual: Bitmap) {
        assertEquals(expected.width, actual.width)
        assertEquals(expected.height, actual.height)
        val a = IntArray(expected.width * expected.height)
        val b = IntArray(actual.width * actual.height)
        expected.getPixels(a, 0, expected.width, 0, 0, expected.width, expected.height)
        actual.getPixels(b, 0, actual.width, 0, 0, actual.width, actual.height)
        assertTrue("打包后的 logo 像素必须与 brand/ 母版一致（不得重绘/改色）", a.contentEquals(b))
    }

    @Test fun officialAndroidForegroundIsPackagedPixelIdentical() {
        // Robolectric 默认 density=160，资源解析选中 mdpi；与同一密度母版比较。
        val official = decodeOfficial("brand/app/android/mipmap-mdpi/ic_launcher_foreground.png")
        val packaged = decodePackaged("mipmap", "ic_launcher_foreground")
        checkNotNull(packaged)
        assertSamePixels(official, packaged)
    }

    @Test fun officialLightAndDarkMarksArePackagedForCompose() {
        val light = decodeOfficial("brand/logo/png/marguerite-mark-512.png")
        val dark = decodeOfficial("brand/logo/png/marguerite-mark-dark-512.png")
        assertSamePixels(light, checkNotNull(decodePackaged("drawable", "brand_mark_light")))
        assertSamePixels(dark, checkNotNull(decodePackaged("drawable", "brand_mark_dark")))
    }
}
