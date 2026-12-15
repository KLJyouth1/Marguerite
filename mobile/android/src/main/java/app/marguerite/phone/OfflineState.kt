package app.marguerite.phone

import android.content.SharedPreferences
import org.json.JSONObject

/**
 * Cloud authentication is deliberately independent from the local workspace.
 * Every [CloudStatus] keeps [localDataUsable] true: a cloud failure must never
 * become a gate for sessions, tasks, memories, evidence, drafts or settings.
 */
enum class CloudPhase {
    LOCAL_ONLY,
    AUTHENTICATING,
    ONLINE,
    REFRESHING,
    OFFLINE_CACHED,
    CLOUD_EXPIRED,
    REVOKED,
}

enum class CloudFailure {
    NONE,
    INVALID_CREDENTIALS,
    EMAIL_NOT_VERIFIED,
    RATE_LIMITED,
    ORG_SUSPENDED,
    ACCOUNT_LINK_REQUIRED,
    LICENSE_REVOKED,
    FORBIDDEN,
    NOT_FOUND,
    NETWORK,
    TIMEOUT,
    TLS,
    SERVER,
    INVALID_RESPONSE,
    STORAGE,
    SITE_MISMATCH,
    REAUTH_REQUIRED,
    REVOKED,
    BAD_REQUEST,
}

data class OrgMembership(
    val orgId: String,
    val role: String = "",
    val orgName: String = "",
    val orgKind: String = "",
) {
    fun toJson(): JSONObject = JSONObject()
        .put("org_id", orgId)
        .put("role", role)
        .put("org_name", orgName)
        .put("org_kind", orgKind)

    companion object {
        fun fromJson(o: JSONObject): OrgMembership? {
            val id = o.optString("org_id", "").trim()
            if (id.isEmpty()) return null
            return OrgMembership(
                id,
                o.optString("role", ""),
                o.optString("org_name", ""),
                o.optString("org_kind", ""),
            )
        }
    }
}

data class AccountIdentity(
    val userId: String,
    val email: String = "",
    val displayName: String = "",
    val emailVerifiedAtMs: Long = 0L,
    val memberships: List<OrgMembership> = emptyList(),
    val selectedOrgId: String = "",
) {
    fun toJson(): JSONObject = JSONObject()
        .put("user_id", userId)
        .put("email", email)
        .put("display_name", displayName)
        .put("email_verified_at_ms", emailVerifiedAtMs)
        .put("selected_org_id", selectedOrgId)
        .put("memberships", org.json.JSONArray().also { array ->
            memberships.forEach { array.put(it.toJson()) }
        })

    fun withOrg(orgId: String): AccountIdentity = copy(selectedOrgId = orgId)
}

data class CachedCloudSnapshot(
    val schema: Int,
    val site: String,
    val userId: String,
    val orgId: String,
    val kind: String,
    val fetchedAtMs: Long,
    val payload: JSONObject,
) {
    internal fun ownerKey(): List<String> = listOf(site, userId, orgId, kind)

    fun envelopeJson(): JSONObject = JSONObject()
        .put("schema", schema)
        .put("site", site)
        .put("user_id", userId)
        .put("org_id", orgId)
        .put("kind", kind)
        .put("fetched_at_ms", fetchedAtMs)
        .put("payload", JSONObject(payload.toString()))

    companion object {
        const val SCHEMA = 1

        fun fromEnvelope(raw: String, expectedSite: String, expectedUser: String, expectedKind: String): CachedCloudSnapshot? {
            return try {
                val o = JSONObject(raw)
                if (o.optInt("schema", 0) != SCHEMA) return null
                if (o.optString("site") != expectedSite) return null
                if (o.optString("user_id") != expectedUser) return null
                if (o.optString("kind") != expectedKind) return null
                val payload = o.optJSONObject("payload") ?: return null
                CachedCloudSnapshot(
                    SCHEMA,
                    expectedSite,
                    expectedUser,
                    o.optString("org_id", ""),
                    expectedKind,
                    o.optLong("fetched_at_ms", 0L),
                    payload,
                )
            } catch (e: Exception) {
                null
            }
        }
    }
}

data class CloudStatus(
    val phase: CloudPhase = CloudPhase.LOCAL_ONLY,
    val failure: CloudFailure = CloudFailure.NONE,
    val httpStatus: Int = 0,
    val code: String = "",
    val message: String = "",
    val identity: AccountIdentity? = null,
    val entitlement: CachedCloudSnapshot? = null,
    val catalog: CachedCloudSnapshot? = null,
    val pendingLocalChanges: Int = 0,
    val recoveryRequired: Boolean = false,
    val serverLogoutConfirmed: Boolean? = null,
) {
    /** Local editing is intentionally available in every cloud phase. */
    val localDataUsable: Boolean get() = true
    val hasAccount: Boolean get() = identity != null
    val signedIn: Boolean get() = identity != null && phase != CloudPhase.LOCAL_ONLY
    val needsReconnect: Boolean
        get() = phase == CloudPhase.CLOUD_EXPIRED || phase == CloudPhase.REVOKED || recoveryRequired
    val cloudReadOnly: Boolean
        get() = phase == CloudPhase.OFFLINE_CACHED || needsReconnect
}

interface CloudSnapshotStore {
    fun load(site: String, userId: String, orgId: String, kind: String): CachedCloudSnapshot?
    fun save(snapshot: CachedCloudSnapshot): Boolean
    fun deleteForUser(site: String, userId: String): Boolean
}

interface PendingMutationStore {
    fun mark(site: String, userId: String, kind: String, localId: String, atMs: Long): Boolean
    fun count(site: String, userId: String): Int
    fun countForSite(site: String): Int
    fun clear(site: String, userId: String): Boolean
}

/**
 * One preference key per local entity avoids a corrupt JSON array taking the
 * whole pending journal down. These markers never contain message bodies.
 */
class SharedPreferencesPendingMutationStore(private val prefs: SharedPreferences) : PendingMutationStore {
    companion object {
        private const val PREFIX = "mt.pending.local.v1."
        private val MISSING = Any()
        fun key(site: String, userId: String, kind: String, localId: String): String =
            PREFIX + listOf(site, userId, kind, localId).joinToString("\u0000")
        fun identityOf(key: String): Pair<String, String>? {
            if (!key.startsWith(PREFIX)) return null
            val parts = key.removePrefix(PREFIX).split('\u0000')
            return if (parts.size == 4) parts[0] to parts[1] else null
        }
    }

    override fun mark(site: String, userId: String, kind: String, localId: String, atMs: Long): Boolean {
        if (site.isBlank() || userId.isBlank() || kind.isBlank() || localId.isBlank()) return false
        return try {
            prefs.edit().putLong(key(site, userId, kind, localId), atMs).commit()
        } catch (e: Exception) {
            false
        }
    }

    override fun count(site: String, userId: String): Int = try {
        prefs.all.keys.count { identityOf(it) == site to userId }
    } catch (e: Exception) {
        0
    }

    override fun countForSite(site: String): Int = try {
        prefs.all.keys.mapNotNull(::identityOf).count { it.first == site }
    } catch (e: Exception) {
        0
    }

    override fun clear(site: String, userId: String): Boolean = try {
        val edit = prefs.edit()
        prefs.all.keys.filter { identityOf(it) == site to userId }.forEach { edit.remove(it) }
        edit.commit()
    } catch (e: Exception) {
        false
    }
}

class SharedPreferencesCloudSnapshotStore(private val prefs: SharedPreferences) : CloudSnapshotStore {
    companion object {
        private const val PREFIX = "mt.cloud.snapshot.v1."
        fun cacheKey(site: String, userId: String, orgId: String, kind: String): String {
            val raw = listOf(site, userId, orgId, kind).joinToString("\u0000")
            val digest = java.security.MessageDigest.getInstance("SHA-256").digest(raw.toByteArray(Charsets.UTF_8))
            return PREFIX + digest.joinToString("") { "%02x".format(it) }
        }
    }

    override fun load(site: String, userId: String, orgId: String, kind: String): CachedCloudSnapshot? {
        if (userId.isBlank()) return null
        return try {
            val raw = prefs.getString(cacheKey(site, userId, orgId, kind), null) ?: return null
            val snapshot = CachedCloudSnapshot.fromEnvelope(raw, site, userId, kind) ?: return null
            if (snapshot.orgId != orgId) null else snapshot
        } catch (e: Exception) {
            null
        }
    }

    override fun save(snapshot: CachedCloudSnapshot): Boolean {
        return try {
            val key = cacheKey(snapshot.site, snapshot.userId, snapshot.orgId, snapshot.kind)
            prefs.edit().putString(key, snapshot.envelopeJson().toString()).commit()
        } catch (e: Exception) {
            false
        }
    }

    override fun deleteForUser(site: String, userId: String): Boolean {
        // Keys are hashed, so remove only keys whose sealed envelope can be read
        // and matches this exact site/user. Other accounts remain untouched.
        return try {
            val edit = prefs.edit()
            for ((key, value) in prefs.all) {
                if (!key.startsWith(PREFIX) || value !is String) continue
                val matches = try {
                    val o = JSONObject(value)
                    o.optString("site") == site && o.optString("user_id") == userId
                } catch (e: Exception) {
                    false
                }
                if (matches) edit.remove(key)
            }
            edit.commit()
        } catch (e: Exception) {
            false
        }
    }
}

object CloudErrors {
    fun fromHttp(status: Int, code: String, transport: Http.TransportError?): CloudFailure {
        if (status == 0) return when (transport) {
            Http.TransportError.TIMEOUT -> CloudFailure.TIMEOUT
            Http.TransportError.TLS -> CloudFailure.TLS
            Http.TransportError.DNS -> CloudFailure.NETWORK
            Http.TransportError.BAD_URL -> CloudFailure.SITE_MISMATCH
            else -> CloudFailure.NETWORK
        }
        return when {
            status == 401 -> CloudFailure.REAUTH_REQUIRED
            status == 429 -> CloudFailure.RATE_LIMITED
            status == 404 -> CloudFailure.NOT_FOUND
            status >= 500 -> CloudFailure.SERVER
            status == 403 -> when (code) {
                "EMAIL_NOT_VERIFIED" -> CloudFailure.EMAIL_NOT_VERIFIED
                "ORG_SUSPENDED" -> CloudFailure.ORG_SUSPENDED
                else -> CloudFailure.FORBIDDEN
            }
            status == 409 && code == "ACCOUNT_LINK_REQUIRED" -> CloudFailure.ACCOUNT_LINK_REQUIRED
            status == 409 && code.startsWith("LICENSE_") -> CloudFailure.LICENSE_REVOKED
            status in 400..499 -> CloudFailure.BAD_REQUEST
            else -> CloudFailure.SERVER
        }
    }

    fun message(failure: CloudFailure, httpStatus: Int = 0, code: String = ""): String = when (failure) {
        CloudFailure.NONE -> ""
        CloudFailure.INVALID_CREDENTIALS -> "邮箱或密码不正确；本地数据未受影响。"
        CloudFailure.EMAIL_NOT_VERIFIED -> "邮箱尚未验证。可稍后在官网完成验证；本机功能仍可使用。"
        CloudFailure.RATE_LIMITED -> "官网登录尝试过于频繁，请稍后再试；本地数据仍可编辑。"
        CloudFailure.ORG_SUSPENDED -> "所属组织已停用，云端服务暂不可用；请联系管理员。本地数据仍保留。"
        CloudFailure.ACCOUNT_LINK_REQUIRED -> "官网账户尚不能唯一绑定授权组织，请在账户页选择组织或联系管理员。"
        CloudFailure.LICENSE_REVOKED -> "官网权益已吊销或失效；已缓存快照保留，本地数据不受影响。"
        CloudFailure.FORBIDDEN -> "当前账户无权执行此云端操作（HTTP 403）；本地功能仍可使用。"
        CloudFailure.NOT_FOUND -> "官网接口不存在或客户端版本不匹配（HTTP 404），请升级 APP 后重试。"
        CloudFailure.NETWORK -> "官网暂不可达；已切换为离线状态，本地会话、任务和记忆仍可使用。"
        CloudFailure.TIMEOUT -> "连接官网超时；云端操作未确认成功，本地修改仍保留。"
        CloudFailure.TLS -> "官网 TLS 连接失败；请检查网络、证书与站点地址，不要改用明文传输。"
        CloudFailure.SERVER -> "官网暂时不可用（HTTP $httpStatus）；可稍后重试，本地数据未被清除。"
        CloudFailure.INVALID_RESPONSE -> "官网响应缺少必要字段或格式异常；未把它当成成功，也未覆盖旧快照。"
        CloudFailure.STORAGE -> "云端凭据无法解密或安全写入。请重新登录，或使用账户页的“修复云端登录”；本地业务数据未改动。"
        CloudFailure.SITE_MISMATCH -> "保存的官网站点与当前构建不一致；为避免把令牌发送到其他站点，已暂停云端访问。"
        CloudFailure.REAUTH_REQUIRED -> "云端登录已过期，请重新连接；不会阻断本地工作台，也不会删除本地数据。"
        CloudFailure.REVOKED -> "云端会话已失效、被吊销或刷新令牌已重放。请重新登录；本地会话和任务仍保留。"
        CloudFailure.BAD_REQUEST -> "官网拒绝了请求（HTTP $httpStatus${if (code.isEmpty()) "" else ", $code"}）；请检查输入或升级 APP。"
    }

    fun phaseFor(failure: CloudFailure, hasAccount: Boolean): CloudPhase = when (failure) {
        CloudFailure.NONE -> CloudPhase.ONLINE
        CloudFailure.REVOKED -> CloudPhase.REVOKED
        CloudFailure.REAUTH_REQUIRED, CloudFailure.STORAGE, CloudFailure.SITE_MISMATCH -> CloudPhase.CLOUD_EXPIRED
        else -> if (hasAccount) CloudPhase.OFFLINE_CACHED else CloudPhase.LOCAL_ONLY
    }
}
