package app.marguerite.phone

/**
 * Durable answer provenance. The key is stored in Message.sourceKey/sourceModelId;
 * legacy messages without it stay [LOCAL_RULE] only when they were produced by Brain
 * (legacy meta empty is ambiguous, so UI displays "旧版本地消息" instead of guessing).
 */
enum class ModelSource(val key: String, val label: String) {
    LOCAL_RULE("local_rule", "本机规则"),
    OFFICIAL("official", "官网模型"),
    CUSTOM("custom", "自定义模型"),
    DESKTOP("desktop", "桌面模型"),
    LEGACY("legacy", "历史消息");

    companion object {
        fun fromKey(raw: String): ModelSource = entries.firstOrNull { it.key == raw } ?: LEGACY
    }
}

data class ModelSelection(
    val source: ModelSource = ModelSource.LOCAL_RULE,
    val modelId: String = "",
    val customId: String = "",
    val displayName: String = "",
    /** Explicitly acknowledges that desktop activation changes the desktop's global active profile. */
    val acknowledgeDesktopSwitch: Boolean = false,
    /** Official catalog allowed is only display metadata until relay status is probed. */
    val officialCallState: String = "unknown",
) {
    fun toJson(): org.json.JSONObject = org.json.JSONObject()
        .put("source", source.key)
        .put("model_id", modelId)
        .put("custom_id", customId)
        .put("display_name", displayName)
        .put("ack_desktop_switch", acknowledgeDesktopSwitch)
        .put("official_call_state", officialCallState)

    fun selectionKey(): String = when (source) {
        ModelSource.CUSTOM -> "custom:${customId.ifBlank { modelId }}"
        ModelSource.OFFICIAL -> "official:$modelId"
        ModelSource.DESKTOP -> "desktop:$modelId"
        ModelSource.LOCAL_RULE -> "local_rule:brain"
        ModelSource.LEGACY -> "legacy:"
    }

    companion object {
        fun fromJson(o: org.json.JSONObject?): ModelSelection {
            if (o == null) return ModelSelection()
            return ModelSelection(
                source = ModelSource.fromKey(o.optString("source")),
                modelId = o.optString("model_id"),
                customId = o.optString("custom_id"),
                displayName = o.optString("display_name"),
                acknowledgeDesktopSwitch = o.optBoolean("ack_desktop_switch"),
                officialCallState = o.optString("official_call_state", "unknown"),
            )
        }
    }
}

/** Message metadata is machine-readable and separate from human-readable action meta. */
object MessageSourceCodec {
    const val META_PREFIX = "src1|"

    fun encode(selection: ModelSelection, detail: String = ""): String =
        META_PREFIX + selection.source.key + "|" + selection.modelId + "|" + detail

    fun decode(meta: String): SourceMarker? {
        if (!meta.startsWith(META_PREFIX)) return null
        val parts = meta.removePrefix(META_PREFIX).split('|', limit = 3)
        if (parts.size < 2) return null
        return SourceMarker(ModelSource.fromKey(parts[0]), parts[1], parts.getOrElse(2) { "" })
    }

    fun actionMeta(meta: String): String =
        if (meta.startsWith(META_PREFIX)) decode(meta)?.detail.orEmpty() else meta
}

data class SourceMarker(val source: ModelSource, val modelId: String, val detail: String) {
    fun label(): String = source.label + if (modelId.isNotBlank() && source != ModelSource.LOCAL_RULE) " · $modelId" else ""
}

fun messageSource(message: Message): SourceMarker? =
    if (message.sourceKey.isNotBlank()) {
        SourceMarker(ModelSource.fromKey(message.sourceKey), message.sourceModelId, MessageSourceCodec.actionMeta(message.meta))
    } else {
        MessageSourceCodec.decode(message.meta)
    }

/**
 * Fixed catalog mapping. Unknown fields are intentionally ignored; absence of
 * allowed is NOT treated as true. Server pricing is copied, never multiplied
 * into invented credits. There is currently no server-provided lock reason or
 * rate multiplier field in /models/catalog, so those remain null/unknown.
 */
data class OfficialModel(
    val id: String,
    val displayName: String,
    val family: String = "",
    val allowed: Boolean,
    val available: Boolean?,
    val contextWindow: Int?,
    val maxOutput: Int?,
    val capabilities: List<String>,
    val pricing: OfficialPricing?,
    val releaseStage: String = "",
    val lockReason: String?,
    val rateMultiplier: Double?,
    val raw: org.json.JSONObject,
) {
    fun contextLabel(): String? = contextWindow?.takeIf { it > 0 }?.let { "上下文 ${formatTokens(it)}" }
    fun priceLabel(): String? {
        val p = pricing ?: return null
        if (p.inputMicrosPerMtok == null && p.outputMicrosPerMtok == null) return "价格未返回"
        val currency = p.currency.ifBlank { "币种未返回" }
        val input = p.inputMicrosPerMtok?.let { formatMicros(it) } ?: "未返回"
        val output = p.outputMicrosPerMtok?.let { formatMicros(it) } ?: "未返回"
        return "$currency $input / $output 每百万 token（输入/输出）"
    }
}

data class OfficialPricing(
    val currency: String,
    val inputMicrosPerMtok: Long?,
    val outputMicrosPerMtok: Long?,
    val cachedInputMicrosPerMtok: Long?,
)

private fun formatTokens(value: Int): String = when {
    value >= 1000 && value % 1000 == 0 -> "${value / 1000}k"
    value >= 1000 -> String.format("%.1fk", value / 1000.0)
    else -> value.toString()
}

private fun formatMicros(micros: Long): String {
    // 1 currency unit = 1,000,000 micros. Do not convert to credits.
    val whole = micros / 1_000_000.0
    return if (whole == 0.0) "0" else String.format(java.util.Locale.ROOT, "%.6f", whole)
        .trimEnd('0').trimEnd('.')
}

fun parseOfficialCatalog(payload: org.json.JSONObject): List<OfficialModel> {
    val array = payload.optJSONArray("models_catalog")
        ?: payload.optJSONObject("entitlement_response")?.optJSONArray("models_catalog")
        ?: return emptyList()
    val out = ArrayList<OfficialModel>()
    for (i in 0 until array.length()) {
        val o = array.optJSONObject(i) ?: continue
        val id = o.optString("id").trim()
        if (id.isEmpty()) continue
        val pricingJson = o.optJSONObject("pricing")
        val capabilities = o.optJSONArray("capabilities")?.let { a ->
            (0 until a.length()).mapNotNull { a.optString(it).takeIf(String::isNotBlank) }
        } ?: emptyList()
        out.add(OfficialModel(
            id = id,
            displayName = o.optString("display_name").ifBlank { id },
            family = o.optString("family", ""),
            // optBoolean(name, false) is fail-closed for missing/wrong-typed allowed.
            allowed = o.optBoolean("allowed", false),
            available = if (o.has("available") && !o.isNull("available")) o.optBoolean("available", false) else null,
            contextWindow = o.optInt("context_window", 0).takeIf { it > 0 },
            maxOutput = o.optInt("max_output", 0).takeIf { it > 0 },
            capabilities = capabilities,
            pricing = pricingJson?.let { p ->
                OfficialPricing(
                    currency = p.optString("currency", ""),
                    inputMicrosPerMtok = p.optLong("input_micros_per_mtok", -1L).takeIf { it >= 0 },
                    outputMicrosPerMtok = p.optLong("output_micros_per_mtok", -1L).takeIf { it >= 0 },
                    cachedInputMicrosPerMtok = p.optLong("cached_input_micros_per_mtok", -1L).takeIf { it >= 0 },
                )
            },
            releaseStage = o.optString("release_stage", ""),
            lockReason = optionalString(o, "lock_reason", "locked_reason", "reason"),
            rateMultiplier = optionalDouble(o, "rate_multiplier", "multiplier", "credit_multiplier"),
            raw = org.json.JSONObject(o.toString()),
        ))
    }
    return out
}

private fun optionalString(o: org.json.JSONObject, vararg names: String): String? {
    for (name in names) {
        if (o.has(name) && !o.isNull(name)) {
            val value = o.optString(name, "").trim()
            if (value.isNotEmpty()) return value
        }
    }
    return null
}

private fun optionalDouble(o: org.json.JSONObject, vararg names: String): Double? {
    for (name in names) {
        if (o.has(name) && !o.isNull(name)) {
            val raw = o.opt(name)
            val value = when (raw) {
                is Number -> raw.toDouble()
                is String -> raw.trim().toDoubleOrNull()
                else -> null
            }
            if (value != null && value.isFinite() && value >= 0.0) return value
        }
    }
    return null
}

data class EntitlementView(
    val tierId: String,
    val tierName: String,
    val planCode: String,
    val features: List<String>,
    val currentPeriodEndsAtMs: Long?,
    val orgId: String,
    val raw: org.json.JSONObject,
)

fun parseEntitlement(payload: org.json.JSONObject, selectedOrgId: String = ""): EntitlementView? {
    val entitlement = payload.optJSONObject("entitlement") ?: return null
    val membership = payload.optJSONObject("membership")
    val requestedOrg = membership?.optJSONArray("orgs")?.let { orgs ->
        val candidates = (0 until orgs.length()).mapNotNull { orgs.optJSONObject(it) }
            .filter { it.optString("org_id").isNotBlank() }
        if (selectedOrgId.isNotBlank()) candidates.firstOrNull { it.optString("org_id") == selectedOrgId }
        else candidates.firstOrNull()
    }
    val features = entitlement.optJSONArray("features")?.let { a ->
        (0 until a.length()).map { a.optString(it) }.filter(String::isNotBlank)
    } ?: requestedOrg?.optJSONArray("features")?.let { a ->
        (0 until a.length()).map { a.optString(it) }.filter(String::isNotBlank)
    } ?: emptyList()
    val ends = requestedOrg?.let { o ->
        when {
            o.has("current_period_ends_at_ms") && !o.isNull("current_period_ends_at_ms") ->
                o.optLong("current_period_ends_at_ms", 0L)
            else -> 0L
        }
    } ?: 0L
    return EntitlementView(
        tierId = entitlement.optString("tier", requestedOrg?.optString("tier_id", "") ?: ""),
        tierName = requestedOrg?.optString("tier_name", "") ?: "",
        planCode = requestedOrg?.optString("plan_code", "") ?: "",
        features = features,
        currentPeriodEndsAtMs = ends.takeIf { it > 0 },
        orgId = requestedOrg?.optString("org_id", "") ?: "",
        raw = org.json.JSONObject(payload.toString()),
    )
}

data class CatalogSnapshotView(
    val models: List<OfficialModel>,
    val fetchedAtMs: Long,
    val tierId: String,
    val syncedAtServerMs: Long?,
    val fromCache: Boolean,
    val accountUserId: String,
    val orgId: String,
)

fun catalogSnapshot(
    snapshot: CachedCloudSnapshot?,
    accountUserId: String,
    selectedOrgId: String,
    entitlementSnapshot: CachedCloudSnapshot? = null,
    nowMs: Long = now(),
): CatalogSnapshotView? {
    val effective = snapshot?.takeIf { it.userId == accountUserId && it.orgId == selectedOrgId }
        ?: entitlementSnapshot?.takeIf {
            it.kind == "entitlement" && it.userId == accountUserId && it.orgId == selectedOrgId &&
                it.payload.has("models_catalog")
        }
    val chosen = effective ?: return null
    val payload = chosen.payload
    val catalogPayload = payload.optJSONArray("models_catalog")?.let { payload }
        ?: payload.optJSONObject("entitlement_response")
        ?: payload
    val serverSynced = catalogPayload.optLong("synced_at_ms", 0L).takeIf { it > 0 }
    val tier = catalogPayload.optString("tier_id")
        .ifBlank { payload.optJSONObject("entitlement")?.optString("tier", "") ?: "" }
    return CatalogSnapshotView(
        models = parseOfficialCatalog(payload),
        fetchedAtMs = chosen.fetchedAtMs,
        tierId = tier,
        syncedAtServerMs = serverSynced,
        fromCache = true,
        accountUserId = chosen.userId,
        orgId = chosen.orgId,
    )
}

/** Search is local over the last successful snapshot; locked items remain visible. */
fun filterOfficialModels(models: List<OfficialModel>, query: String, capabilities: Set<String> = emptySet()): List<OfficialModel> {
    val q = query.trim().lowercase()
    return models.filter { m ->
        (q.isEmpty() || m.id.lowercase().contains(q) || m.displayName.lowercase().contains(q) ||
            m.family.lowercase().contains(q) || m.capabilities.any { it.lowercase().contains(q) }) &&
            (capabilities.isEmpty() || capabilities.all { wanted ->
                m.capabilities.any { it.equals(wanted, ignoreCase = true) }
            })
    }
}
