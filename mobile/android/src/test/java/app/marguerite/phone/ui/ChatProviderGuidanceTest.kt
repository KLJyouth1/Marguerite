package app.marguerite.phone.ui

import androidx.compose.foundation.layout.Column
import androidx.compose.runtime.Composable
import androidx.compose.ui.platform.ComposeView
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithText
import app.marguerite.phone.ContractError
import app.marguerite.phone.ErrorContract
import app.marguerite.phone.MainActivity
import app.marguerite.phone.ModelSource
import app.marguerite.phone.chatFailureView
import app.marguerite.phone.streamInterruptedView
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import java.io.File

/**
 * 会话失败气泡的 guidance 投影取证：供应商 / 自定义端点来源的失败也必须给出「下一步」，
 * 且**永不**要求重新配对；桌面来源既有的四态投影一个字节不回退。
 *
 * 边界：这里钉的是 [chatFailurePlan]（生产路径上 `say()` 唯一的投影入口）与 [FailedTurnBubble] 的真实呈现；
 * guidance → 动作入口的映射仍只在 [ErrorGuidanceActions] 一处，本文件不另写码表。
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class ChatProviderGuidanceTest {

    @get:Rule
    val compose = createAndroidComposeRule<MainActivity>()

    private fun render(content: @Composable () -> Unit) {
        val activity = compose.activity
        activity.runOnUiThread {
            val view = ComposeView(activity)
            activity.setContentView(view)
            view.setContent { MargueriteTheme("light") { content() } }
        }
        compose.waitForIdle()
    }

    // ---------- 1. 供应商来源：给出下一步，永不要求重新配对 ----------

    @Test fun providerFailuresProjectTheirNextStepAndNeverAskForRepair() {
        val providerEntries = ErrorContract.ENTRIES.filter { it.code.startsWith("PROVIDER_") }
        assertTrue("供应商面条目必须存在", providerEntries.isNotEmpty())
        providerEntries.forEach { entry ->
            val error = ContractError(entry.code, entry.reason, entry.retry, entry.guidance, entry.surface)
            listOf(ModelSource.CUSTOM, ModelSource.OFFICIAL).forEach { source ->
                val plan = chatFailurePlan(source, entry.code, error)
                assertNotNull("${entry.code}/$source 必须投影出下一步", plan)
                assertFalse("${entry.code}/$source 不得要求重新配对", plan!!.requiresRepair)
                assertNotEquals(
                    "${entry.code}/$source 不得引导去配对页",
                    ErrorActionEntry.OPEN_PAIRING,
                    plan.entry,
                )
                assertTrue(
                    "${entry.code}/$source 的下一步说明不得为空",
                    errorActionNote(plan.entry).isNotEmpty(),
                )
            }
        }
    }

    @Test fun realThrottledTurnProjectsTheWaitAndRetryNextStep() {
        val error = ErrorContract.classifyProviderHttp(429, null, "custom.chat", retryAfterSeconds = 30)
        val plan = chatFailurePlan(ModelSource.CUSTOM, "RATE_LIMITED", error)!!
        assertEquals(ErrorActionEntry.RETRY_LATER, plan.entry)
        assertFalse(plan.requiresRepair)
        assertFalse("不得自动重发", plan.autoResend)
        assertFalse("不得自动清设备凭据", plan.clearsDeviceCredential)
    }

    // ---------- 2. 桌面来源：四态投影不回退 ----------

    @Test fun desktopFourStatesKeepTheirExistingEntries() {
        val table = listOf(
            "SCOPE_MISSING" to ErrorActionEntry.EXPLAIN_DESKTOP_SCOPE,
            "DEVICE_METHOD_NOT_ALLOWED" to ErrorActionEntry.EXPLAIN_DESKTOP_OPERATION,
            "UNAUTHORIZED" to ErrorActionEntry.OPEN_PAIRING,
            "UNREACHABLE" to ErrorActionEntry.CHECK_DESKTOP_RUNNING,
        )
        val providerError = ErrorContract.classifyProviderHttp(401, null, "custom.chat")
        table.forEach { (code, entry) ->
            assertEquals("桌面码 $code 的入口", entry, chatFailurePlan(ModelSource.DESKTOP, code, null)!!.entry)
            // 桌面来源即使同轮带着供应商投影，也必须仍走冻结网关码映射。
            assertEquals("桌面码 $code 的入口", entry, chatFailurePlan(ModelSource.DESKTOP, code, providerError)!!.entry)
        }
        assertTrue(
            "只有令牌失效要求重新配对",
            chatFailurePlan(ModelSource.DESKTOP, "UNAUTHORIZED", null)!!.requiresRepair,
        )
        listOf("SCOPE_MISSING", "DEVICE_METHOD_NOT_ALLOWED", "UNREACHABLE").forEach { code ->
            assertFalse("$code 不得要求重新配对", chatFailurePlan(ModelSource.DESKTOP, code, null)!!.requiresRepair)
        }
    }

    // ---------- 3. 没有契约投影：不猜 ----------

    @Test fun turnsWithoutAContractProjectionAreNeverGuessed() {
        assertNull(chatFailurePlan(ModelSource.CUSTOM, "CUSTOM_MODEL_MISSING", null))
        assertNull(chatFailurePlan(ModelSource.CUSTOM, "API_KEY_CORRUPT", null))
        assertNull(chatFailurePlan(ModelSource.LEGACY, "MODEL_UNKNOWN", null))
        assertNull(chatFailurePlan(ModelSource.OFFICIAL, "RELAY_STATUS_UNAVAILABLE", null))
    }

    // ---------- 4. 真实呈现：供应商失败气泡给出下一步，且没有重新配对 ----------

    @Test fun providerFailureBubbleShowsTheNextStepAndNeverAsksForRepair() {
        val error = ErrorContract.classifyProviderHttp(429, null, "custom.chat", retryAfterSeconds = 30)
        val plan = chatFailurePlan(ModelSource.CUSTOM, "RATE_LIMITED", error)!!
        val view = chatFailureView("RATE_LIMITED", "上游限流（429），本轮未生成回复。", accepted = false, lastSuccessAtMs = 0L)
        render {
            Column {
                FailedTurnBubble(
                    detail = view.body,
                    view = view,
                    plan = plan,
                    onRetry = {},
                    onCancel = {},
                    onEntry = {},
                )
            }
        }
        compose.onNodeWithText(errorActionNote(plan.entry)).assertExists()
        compose.onNodeWithText(view.title).assertExists()
        compose.onNodeWithText("重试本轮").assertExists()
        compose.onAllNodesWithText("重新配对").assertCountEquals(0)
        // 本页不支持的入口不得画成「点了没反应」的假按钮（说明文字仍然如实给出）。
        compose.onAllNodesWithText(errorActionLabel(plan.entry)).assertCountEquals(0)
    }

    @Test fun providerStreamInterruptionBubbleStillOffersVerifyBeforeResend() {
        val error = ErrorContract.classifyProviderStreamInterrupted("STREAM_TRUNCATED", "custom.chat")
        val plan = chatFailurePlan(ModelSource.CUSTOM, "STREAM_TRUNCATED", error)!!
        assertEquals(ErrorActionEntry.VERIFY_THEN_RESEND, plan.entry)
        val view = streamInterruptedView(
            "STREAM_TRUNCATED",
            "增量输出中断：增量流没有收到结束标记就结束了。",
            accepted = true,
            lastSuccessAtMs = 0L,
        )
        render {
            Column {
                FailedTurnBubble(detail = view.body, view = view, plan = plan, onRetry = {}, onCancel = {}, onEntry = {})
            }
        }
        compose.onNodeWithText(errorActionNote(plan.entry)).assertExists()
        compose.onNodeWithText("核对后重发").assertExists()
        compose.onAllNodesWithText("重新配对").assertCountEquals(0)
    }

    @Test fun desktopCredentialFailureBubbleStillOffersRepairPairing() {
        val view = chatFailureView("UNAUTHORIZED", "raw", accepted = false, lastSuccessAtMs = 0L)
        val plan = chatFailurePlan(ModelSource.DESKTOP, "UNAUTHORIZED", null)!!
        render {
            Column {
                FailedTurnBubble(detail = view.body, view = view, plan = plan, onRetry = {}, onCancel = {}, onEntry = {})
            }
        }
        compose.onNodeWithText(view.title).assertExists()
        compose.onNodeWithText("重新配对").assertExists()
        compose.onNodeWithText("重试本轮").assertExists()
    }

    // ---------- 5. 接线：失败与中断两处都走同一投影，过期口径已退场 ----------

    @Test fun chatScreenProjectsBothFailureBranchesThroughTheSingleMapping() {
        val root = listOf(
            File("src/main/java/app/marguerite/phone"),
            File("mobile/android/src/main/java/app/marguerite/phone"),
        ).firstOrNull { it.isDirectory }
        assertTrue("找不到源码根（工作目录 ${File(".").absolutePath}）", root != null)
        val chat = File(root!!, "ui/Chat.kt").readText(Charsets.UTF_8)

        assertEquals(
            "失败与中断两处都必须走同一 guidance 投影",
            2,
            Regex("failurePlan = chatFailurePlan\\(").findAll(chat).count(),
        )
        assertTrue("供应商面必须读本轮真实的供应商契约投影", chat.contains("model.modelRouter.lastContractError"))
        assertTrue("桌面来源仍走冻结网关码映射", chat.contains("ErrorGuidanceActions.planForGatewayCode("))
        assertTrue("会话页必须仍用 chatFailureView 呈现四态", chat.contains("chatFailureView("))
        assertFalse("过期口径必须退场：供应商面已在契约覆盖范围内", chat.contains("契约只覆盖桌面网关面"))
    }
}
