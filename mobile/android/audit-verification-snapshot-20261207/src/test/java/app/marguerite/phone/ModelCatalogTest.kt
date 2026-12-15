package app.marguerite.phone

import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class ModelCatalogTest {
    private fun catalogJson(): JSONObject = JSONObject().put("tier_id", "pro").put("synced_at_ms", 1_764_000_000_123L)
        .put("models_catalog", JSONArray().apply {
            put(JSONObject()
                .put("id", "official-pro")
                .put("display_name", "Official Pro")
                .put("family", "public-family")
                .put("allowed", true)
                .put("available", true)
                .put("context_window", 128_000)
                .put("max_output", 8192)
                .put("capabilities", JSONArray().put("chat").put("vision"))
                .put("pricing", JSONObject()
                    .put("currency", "USD")
                    .put("input_micros_per_mtok", 1_250_000L)
                    .put("output_micros_per_mtok", 2_500_000L)
                    .put("cached_input_micros_per_mtok", 250_000L))
                .put("unknown_future_field", JSONObject().put("x", true)))
            put(JSONObject()
                .put("id", "locked-max")
                .put("display_name", "Locked Max")
                .put("allowed", false)
                .put("available", true)
                .put("lock_reason", "tier_required")
                .put("context_window", 0)
                .put("pricing", JSONObject().put("currency", "USD")))
            // Missing allowed must fail closed, not default to true.
            put(JSONObject().put("id", "missing-allowed").put("available", true))
            put(JSONObject().put("id", "rate-known").put("allowed", true)
                .put("rate_multiplier", 1.75))
        })

    @Test fun fixedCatalogMapsAllowedLockedUnknownFieldsAndRealPricingWithoutInventingMultiplier() {
        val models = parseOfficialCatalog(catalogJson())
        assertEquals(4, models.size)
        val pro = models.first { it.id == "official-pro" }
        assertTrue(pro.allowed); assertEquals(true, pro.available)
        assertEquals(128_000, pro.contextWindow)
        assertEquals(listOf("chat", "vision"), pro.capabilities)
        assertEquals("USD", pro.pricing?.currency)
        assertEquals(1_250_000L, pro.pricing?.inputMicrosPerMtok)
        assertEquals(1.75, models.first { it.id == "rate-known" }.rateMultiplier!!, 0.0001)
        assertNull(pro.rateMultiplier)
        assertNull(pro.lockReason)
        assertTrue(pro.priceLabel()!!.contains("1.25"))
        assertTrue(pro.priceLabel()!!.contains("2.5"))
        assertFalse(pro.priceLabel()!!.contains("积分"))

        val locked = models.first { it.id == "locked-max" }
        assertFalse(locked.allowed)
        assertEquals("tier_required", locked.lockReason)
        assertNull(locked.contextWindow)
        assertNull(locked.rateMultiplier)
        assertFalse(models.first { it.id == "missing-allowed" }.allowed)
    }

    @Test fun snapshotIsScopedToSiteUserOrgAndKeepsFetchedTimeAndCacheStatus() {
        val payload = catalogJson()
        val snapshot = CachedCloudSnapshot(1, "https://site.test", "user-a", "org-a", "catalog", 1234L, payload)
        val view = catalogSnapshot(snapshot, "user-a", "org-a", nowMs = 9999L)
        assertEquals(4, view?.models?.size)
        assertEquals(1234L, view?.fetchedAtMs)
        assertEquals(1_764_000_000_123L, view?.syncedAtServerMs)
        assertEquals("pro", view?.tierId)
        assertTrue(view?.fromCache == true)
        assertNull(catalogSnapshot(snapshot, "user-b", "org-a"))
        assertNull(catalogSnapshot(snapshot, "user-a", "org-b"))
        assertNull(catalogSnapshot(null, "user-a", "org-a"))
    }

    @Test fun entitlementUsesSelectedOrgAndDoesNotInventExpiryOrFeatures() {
        val payload = JSONObject()
            .put("entitlement", JSONObject().put("tier", "personal").put("features", JSONArray().put("chat")))
            .put("membership", JSONObject().put("orgs", JSONArray().apply {
                put(JSONObject().put("org_id", "org-a").put("tier_name", "个人版")
                    .put("plan_code", "p").put("current_period_ends_at_ms", 456L)
                    .put("features", JSONArray().put("chat")))
                put(JSONObject().put("org_id", "org-b").put("tier_name", "企业版"))
            }))
        val a = parseEntitlement(payload, "org-a")
        assertEquals("个人版", a?.tierName); assertEquals(456L, a?.currentPeriodEndsAtMs)
        val b = parseEntitlement(payload, "org-b")
        assertEquals("企业版", b?.tierName)
        assertNull(b?.currentPeriodEndsAtMs)
    }

    @Test fun sessionSelectionAndSourceSurviveJsonAndLegacyMessagesDoNotClaimBrain() {
        val selection = ModelSelection(
            source = ModelSource.CUSTOM, modelId = "model-x", customId = "custom-1", displayName = "Mine",
        )
        val session = Session("s1", "title", 10L, listOf(
            Message("user", "hi", 1L),
            Message("assistant", "old", 2L),
            Message("assistant", "new", 3L, sourceKey = ModelSource.CUSTOM.key, sourceModelId = "model-x"),
        ), selection)
        val restored = Session.fromJson(session.toJson())
        assertEquals(selection, restored.modelSelection)
        assertEquals(ModelSource.CUSTOM, messageSource(restored.messages[2])?.source)
        assertEquals("model-x", messageSource(restored.messages[2])?.modelId)
        assertNull(messageSource(restored.messages[1]))
        assertEquals(ModelSource.LEGACY, ModelSource.fromKey("future-source"))
    }

    @Test fun historyIncludesCurrentUserOnceOnSendAndRetry() {
        val prior = Session("s", "t", 0L, listOf(
            Message("user", "old", 1L), Message("assistant", "answer", 2L),
        ))
        val sent = prior.copy(messages = prior.messages + Message("user", "new", 3L))
        // Normal append path: caller has not persisted the new user row yet.
        assertEquals(listOf("old", "answer", "new"), buildModelHistory(prior, "new", replaceTrailingUser = false).map { it.content })
        // Retry path: persisted trailing user must be replaced, not duplicated.
        assertEquals(listOf("old", "answer", "new"), buildModelHistory(sent, "new", replaceTrailingUser = true).map { it.content })
    }
}
