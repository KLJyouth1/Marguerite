package app.marguerite.phone.handoff

import android.net.Uri
import app.marguerite.phone.Artifacts
import app.marguerite.phone.ui.HandoffImageCopier
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.Shadows
import org.robolectric.annotation.Config
import java.io.IOException
import java.io.InputStream

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class HandoffImageCopierTest {
    @Before fun clearArtifacts() {
        Artifacts.dir(RuntimeEnvironment.getApplication()).listFiles()?.forEach { it.delete() }
    }

    @Test fun copy_readsSafStreamOnIoThreadAndWritesPrivateFile() {
        val context = RuntimeEnvironment.getApplication()
        val uri = Uri.parse("content://test/handoff-success")
        val bytes = byteArrayOf(1, 2, 3, 4, 5)
        var openedOnThread: String? = null
        val input = object : InputStream() {
            private var index = 0

            override fun read(): Int {
                openedOnThread = Thread.currentThread().name
                return if (index >= bytes.size) -1 else bytes[index++].toInt() and 0xff
            }
        }
        Shadows.shadowOf(context.contentResolver).registerInputStream(uri, input)
        val callerThread = Thread.currentThread().name

        val target = runBlocking { HandoffImageCopier.copy(context, uri) }

        assertTrue(target.isFile)
        assertArrayEquals(bytes, target.readBytes())
        assertNotEquals(callerThread, openedOnThread)
        assertFalse(openedOnThread.isNullOrBlank())
        assertEquals(target.absolutePath, Artifacts.dir(context).resolve(target.name).absolutePath)
    }

    @Test fun copy_readFailureThrowsAndDeletesPartialTarget() {
        val context = RuntimeEnvironment.getApplication()
        val uri = Uri.parse("content://test/handoff-failure")
        val failingInput = object : InputStream() {
            private var delivered = false

            override fun read(): Int {
                if (!delivered) {
                    delivered = true
                    return 42
                }
                throw IOException("simulated SAF read failure")
            }
        }
        Shadows.shadowOf(context.contentResolver).registerInputStream(uri, failingInput)

        val failure = runCatching {
            runBlocking { HandoffImageCopier.copy(context, uri) }
        }.exceptionOrNull()

        assertTrue("读取异常必须交给 UI，不得静默成功：$failure", failure is IOException)
        assertEquals(
            "失败后不得留下可被分享的残缺图片",
            emptyList<java.io.File>(),
            Artifacts.dir(context).listFiles()?.toList().orEmpty(),
        )
    }
}
