package app.marguerite.phone

import org.json.JSONObject

/**
 * Field-separated mobile session persistence.
 *
 * v3 deliberately encrypts access token, refresh token, both expiries, identity,
 * site and terminal state under distinct names. The encrypted SharedPreferences
 * XML therefore never contains the plaintext values. v2 was a single encrypted
 * JSON envelope; it is read once and migrated, never used as a fallback for the
 * legacy device-code `account` record.
 */
internal class MobileSessionVault(private val secrets: EncryptedStore) {
    companion object {
        const val V3_PREFIX = "mt.session.v3."
        const val LEGACY_V2_KEY = "mt.session.v2"
        const val ENVELOPE_SCHEMA = 3

        val FIELD_NAMES = listOf(
            "schema",
            "site",
            "user_id",
            "access_token",
            "refresh_token",
            "access_expires_at_ms",
            "refresh_expires_at_ms",
            "identity",
            "terminal",
        )

        fun fieldKey(name: String): String = V3_PREFIX + name
    }

    sealed class LoadResult {
        data object Missing : LoadResult()
        data class Found(
            val session: AccountSession,
            val migratedFromV2: Boolean = false,
            val legacyCleanupFailed: Boolean = false,
        ) : LoadResult()
        data class Failure(
            val failure: CloudFailure,
            val message: String,
            val identity: AccountIdentity? = null,
        ) : LoadResult()
    }

    fun load(): LoadResult {
        val reads = FIELD_NAMES.associateWith { secrets.readSecret(fieldKey(it)) }
        val present = reads.values.any { it.status != SecretReadStatus.MISSING }
        if (!present) return loadLegacyV2()

        reads.entries.firstOrNull { it.value.status == SecretReadStatus.UNAVAILABLE }?.let {
            return storageFailure("云端会话安全存储暂不可用（${it.key}）。请重新登录或使用“修复云端登录”；本地业务数据未被清除。")
        }
        reads.entries.firstOrNull { it.value.status == SecretReadStatus.CORRUPT }?.let {
            return storageFailure("云端会话字段已损坏（${it.key}）。请重新登录或使用“修复云端登录”；本地业务数据未被清除。")
        }
        val missingAllowedEmpty = setOf("access_token", "refresh_token", "terminal")
        reads.entries.firstOrNull {
            it.value.status == SecretReadStatus.MISSING && it.key.removePrefix(V3_PREFIX) !in missingAllowedEmpty
        }?.let {
            return storageFailure("云端会话记录不完整（${it.key}），需要重新登录；本地业务数据未被清除。")
        }

        val values = HashMap<String, String>()
        for ((name, read) in reads) {
            if (read.status == SecretReadStatus.MISSING) {
                values[name.removePrefix(V3_PREFIX)] = ""
                continue
            }
            val decoded = decodeField(read.value)
                ?: return storageFailure("云端会话字段格式异常（$name），需要重新登录；本地业务数据未被清除。")
            values[name.removePrefix(V3_PREFIX)] = decoded
        }
        if (values["schema"] != ENVELOPE_SCHEMA.toString()) {
            return storageFailure("云端会话存储版本不受支持，需要重新登录；本地业务数据未被清除。")
        }
        val session = sessionFromFields(values)
            ?: return storageFailure("云端会话记录缺少必要字段，需要重新登录；本地业务数据未被清除。")
        return LoadResult.Found(session)
    }

    fun save(session: AccountSession): Boolean {
        val fields = linkedMapOf(
            "schema" to ENVELOPE_SCHEMA.toString(),
            "site" to session.site,
            "user_id" to session.userId,
            "access_token" to session.accessToken,
            "refresh_token" to session.refreshToken,
            "access_expires_at_ms" to session.accessExpiresAtMs.toString(),
            "refresh_expires_at_ms" to session.refreshExpiresAtMs.toString(),
            "identity" to session.identity.toJson().toString(),
            "terminal" to session.terminal,
        )
        return secrets.writeBatch(fields.mapKeys { (name, _) -> fieldKey(name) })
    }

    fun clear(): Boolean = secrets.removeSecrets(FIELD_NAMES.map(::fieldKey) + LEGACY_V2_KEY)

    private fun loadLegacyV2(): LoadResult {
        val read = secrets.readSecret(LEGACY_V2_KEY)
        if (read.status == SecretReadStatus.MISSING ||
            (read.status == SecretReadStatus.OK && read.value.isEmpty())
        ) {
            return LoadResult.Missing
        }
        if (read.status != SecretReadStatus.OK) {
            return storageFailure("旧版云端会话无法解密。请重新登录或使用“修复云端登录”；本地业务数据未被清除。")
        }
        val parsed = AccountSession.fromEncryptedJson(read.value)
            ?: return storageFailure("旧版云端会话已损坏，需要重新登录；本地业务数据未被清除。")

        // Never migrate a token for another site. The manager retains the site
        // mismatch state and blocks all network use until explicit repair.
        if (parsed.site.isBlank()) {
            return storageFailure("旧版云端会话缺少站点信息，已暂停云端访问；本地业务数据未被清除。", parsed.identity)
        }
        if (!save(parsed)) {
            return LoadResult.Failure(
                CloudFailure.STORAGE,
                "旧版云端会话迁移写入失败。请检查 KeyStore 后重试或重新登录；本地业务数据未被清除。",
                parsed.identity,
            )
        }
        val cleanupFailed = !secrets.removeSecrets(listOf(LEGACY_V2_KEY))
        return LoadResult.Found(parsed, migratedFromV2 = true, legacyCleanupFailed = cleanupFailed)
    }

    private fun storageFailure(message: String, identity: AccountIdentity? = null): LoadResult.Failure =
        LoadResult.Failure(CloudFailure.STORAGE, message, identity)

    private fun decodeField(raw: String): String? {
        // Early Task 2 builds wrapped each value in {"v": ...}. Accept that
        // development schema too; new writes encrypt the exact field value.
        if (!raw.trimStart().startsWith("{")) return raw
        return try {
            val envelope = JSONObject(raw)
            if (envelope.length() == 1 && envelope.has("v")) envelope.optString("v") else raw
        } catch (e: Exception) {
            null
        }
    }

    private fun sessionFromFields(values: Map<String, String>): AccountSession? = try {
        val identity = AccountSession.identityFromJson(
            JSONObject(values.getValue("identity")),
            fallbackUserId = values["user_id"].orEmpty(),
        ) ?: throw IllegalArgumentException("missing identity")
        val userId = values["user_id"].orEmpty()
        if (userId.isEmpty() || identity.userId != userId) throw IllegalArgumentException("identity mismatch")
        val accessExpires = values.getValue("access_expires_at_ms").toLong()
        val refreshExpires = values.getValue("refresh_expires_at_ms").toLong()
        AccountSession(
            site = values["site"].orEmpty(),
            userId = userId,
            accessToken = values["access_token"].orEmpty(),
            refreshToken = values["refresh_token"].orEmpty(),
            accessExpiresAtMs = accessExpires,
            refreshExpiresAtMs = refreshExpires,
            identity = identity,
            terminal = values["terminal"].orEmpty(),
        )
    } catch (e: Exception) {
        null
    }
}
