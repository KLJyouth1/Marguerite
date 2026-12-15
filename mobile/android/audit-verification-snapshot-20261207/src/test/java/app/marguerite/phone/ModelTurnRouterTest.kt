package app.marguerite.phone

import android.content.Context
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class ModelTurnRouterTest {
    private class Bridge : KeyBridge {
        private val keys = linkedMapOf<String, SecretKey>()
        override fun getOrCreate(alias: String): SecretKey = keys.getOrPut(alias) {
            KeyGenerator.getInstance("AES").apply { init(256) }.generateKey()
        }
        override fun delete(alias: String) { keys.remove(alias) }
    }

    private fun appModel(): AppModel {
        val context = RuntimeEnvironment.getApplication()
        val prefs = context.getSharedPreferences("router-${System.nanoTime()}", Context.MODE_PRIVATE)
        return AppModel(prefs, PrivateStore(context, Bridge()))
    }

    private fun request(session: Session, selection: ModelSelection, text: String = "hello") = TurnRequest(
        session = session,
        userText = text,
        history = listOf(ChatModelMessage("user", text)),
        selection = selection,
        ownerUserId = "local",
        requestId = "req-1",
    )

    @Test fun customHttp401ReturnsFailureAndNoAssistantMessageIsAppendedByContract() = runBlocking {
        val upstream = LoopbackUpstream()
        upstream.responder = { LoopbackUpstream.Response(401, """{"error":{"code":"bad_key"}}""") }
        try {
            val model = appModel()
            model.customModels.setRiskAcknowledged(true)
            val saved = model.customModels.saveDraft(CustomModelDraft(
                displayName = "Bad upstream",
                baseUrl = "http://127.0.0.1:${upstream.port}/v1",
                modelId = "m1", apiKey = "synthetic-key",
            ), "local").getOrThrow()
            val session = model.newSession("s")
            val selection = ModelSelection(ModelSource.CUSTOM, "m1", saved.id, "Bad upstream")
            val outcome = model.modelRouter.run(request(session, selection))
            assertTrue(outcome is TurnOutcome.Failure)
            assertEquals("AUTH", (outcome as TurnOutcome.Failure).code)
            assertEquals(emptyList<Message>(), model.sessions.single().messages)
        } finally { upstream.close() }
    }

    @Test fun customSuccessReturnsExactTextAndCustomSourceWithoutOfficialBillingClaim() = runBlocking {
        val upstream = LoopbackUpstream()
        upstream.responder = {
            LoopbackUpstream.Response(200, """{"id":"req-real","model":"m1","choices":[{"message":{"role":"assistant","content":"真实模型文本"}}]}""")
        }
        try {
            val model = appModel()
            model.customModels.setRiskAcknowledged(true)
            val saved = model.customModels.saveDraft(CustomModelDraft(
                displayName = "Good upstream",
                baseUrl = "http://127.0.0.1:${upstream.port}/v1",
                modelId = "m1", apiKey = "synthetic-key",
            ), "local").getOrThrow()
            val session = model.newSession("s")
            val selection = ModelSelection(ModelSource.CUSTOM, "m1", saved.id, "Good upstream")
            val outcome = model.modelRouter.run(request(session, selection))
            assertTrue(outcome is TurnOutcome.Success)
            val success = outcome as TurnOutcome.Success
            assertEquals("真实模型文本", success.text)
            assertEquals(ModelSource.CUSTOM, success.source)
            assertEquals("req-real", success.requestId)
            assertTrue(success.detail.contains("不计入官网"))
        } finally { upstream.close() }
    }

    @Test fun missingCustomFromAnotherOwnerIsRejectedBeforeNetwork() = runBlocking {
        val model = appModel()
        val session = model.newSession("s")
        val selection = ModelSelection(ModelSource.CUSTOM, "m1", "other-owner-model", "other")
        val outcome = model.modelRouter.run(request(session, selection))
        assertTrue(outcome is TurnOutcome.Failure)
        assertEquals("CUSTOM_MODEL_MISSING", (outcome as TurnOutcome.Failure).code)
    }

    @Test fun desktopRequiresExplicitGlobalActivationAcknowledgement() = runBlocking {
        val model = appModel()
        val session = model.newSession("s")
        val outcome = model.modelRouter.run(request(
            session, ModelSelection(ModelSource.DESKTOP, "m1", "profile-1", "Desktop"),
        ))
        assertTrue(outcome is TurnOutcome.Failure)
        assertEquals("DESKTOP_SWITCH_NOT_ACKNOWLEDGED", (outcome as TurnOutcome.Failure).code)
    }
}
