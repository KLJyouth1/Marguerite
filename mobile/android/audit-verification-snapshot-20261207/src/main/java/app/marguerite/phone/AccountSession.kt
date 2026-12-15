package app.marguerite.phone

import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.withContext
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import org.json.JSONObject
import java.net.URLEncoder

enum class SecretReadStatus { OK, MISSING, CORRUPT, UNAVAILABLE }

data class SecretRead(val value: String, val status: SecretReadStatus)

interface EncryptedStore {
    val recoveryRequired: Boolean
    fun readSecret(name: String): SecretRead
    fun writeBatch(values: Map<String, String>): Boolean
    fun removeSecrets(names: Collection<String>): Boolean
    fun resetEncryption(namePrefix: String): Boolean
}

data class AccountSession(
    val site: String,
    val userId: String,
    val accessToken: String,
    val refreshToken: String,
    val accessExpiresAtMs: Long,
    val refreshExpiresAtMs: Long,
    val identity: AccountIdentity,
    val terminal: String = "",
) {
    val hasTokens: Boolean get() = accessToken.isNotEmpty() && refreshToken.isNotEmpty()

    fun toEncryptedJson(): JSONObject = JSONObject()
        .put("schema", SESSION_SCHEMA)
        .put("site", site)
        .put("user_id", userId)
        .put("access_token", accessToken)
        .put("refresh_token", refreshToken)
        .put("access_expires_at_ms", accessExpiresAtMs)
        .put("refresh_expires_at_ms", refreshExpiresAtMs)
        .put("terminal", terminal)
        .put("identity", identity.toJson())

    override fun toString(): String =
        "AccountSession(site=$site, userId=$userId, tokens=[REDACTED], terminal=$terminal)"

    companion object {
        const val SESSION_SCHEMA = 1
        const val TERMINAL_REVOKED = "revoked"
        const val TERMINAL_EXPIRED = "expired"

        fun fromEncryptedJson(raw: String, expectedSite: String = ""): AccountSession? {
            return try {
                val o = JSONObject(raw)
                if (o.optInt("schema", 0) != SESSION_SCHEMA) return null
                val site = o.optString("site")
                if (site.isEmpty() || (expectedSite.isNotEmpty() && site != expectedSite)) return null
                val userId = o.optString("user_id")
                val identityJson = o.optJSONObject("identity") ?: return null
                val identity = identityFromJson(identityJson, fallbackUserId = userId) ?: return null
                if (userId.isEmpty() || identity.userId != userId) return null
                AccountSession(
                    site = site,
                    userId = userId,
                    accessToken = o.optString("access_token"),
                    refreshToken = o.optString("refresh_token"),
                    accessExpiresAtMs = o.optLong("access_expires_at_ms"),
                    refreshExpiresAtMs = o.optLong("refresh_expires_at_ms"),
                    identity = identity,
                    terminal = o.optString("terminal"),
                )
            } catch (e: Exception) {
                null
            }
        }

        fun identityFromJson(o: JSONObject, fallbackUserId: String = ""): AccountIdentity? {
            val userId = o.optString("user_id", fallbackUserId).ifEmpty { fallbackUserId }
            if (userId.isEmpty()) return null
            val memberships = ArrayList<OrgMembership>()
            o.optJSONArray("memberships")?.let { array ->
                for (i in 0 until array.length()) {
                    array.optJSONObject(i)?.let { OrgMembership.fromJson(it)?.let(memberships::add) }
                }
            }
            return AccountIdentity(
                userId = userId,
                email = o.optString("email", ""),
                displayName = o.optString("display_name", ""),
                emailVerifiedAtMs = o.optLong("email_verified_at_ms", 0L),
                memberships = memberships,
                selectedOrgId = o.optString("selected_org_id", ""),
            )
        }
    }
}

data class AuthResult(
    val ok: Boolean,
    val status: CloudStatus,
    val httpStatus: Int = 0,
    val code: String = "",
)

data class CloudHttpResult(
    val reply: Http.Reply,
    val status: CloudStatus,
    val refreshed: Boolean = false,
    val retried: Boolean = false,
) {
    val ok: Boolean get() = reply.status in 200..299
}

data class RefreshOutcome(
    val ok: Boolean,
    val session: AccountSession?,
    val failure: CloudFailure,
    val httpStatus: Int = 0,
    val code: String = "",
)

typealias CloudHttpTransport = suspend (
    url: String,
    method: String,
    bearer: String,
    body: JSONObject?,
    timeoutMs: Int,
) -> Http.Reply

/**
 * Mobile mt Bearer session lifecycle.
 *
 * One encrypted JSON record contains access/refresh tokens, expiries, site and
 * identity. No token is written to ordinary preferences or logs. Business data
 * lives in separate local keys and is never cleared by this class.
 */
class AccountSessionManager(
    private val secrets: EncryptedStore,
    private val site: String,
    private val snapshots: CloudSnapshotStore,
    private val pending: PendingMutationStore,
    private val nowMs: () -> Long = ::now,
    private val transport: CloudHttpTransport = defaultTransport,
) {
    companion object {
        const val SESSION_KEY = MobileSessionVault.LEGACY_V2_KEY
        private const val ACCESS_LEEWAY_MS = 30_000L
        private const val DEFAULT_TIMEOUT_MS = 8_000

        val defaultTransport: CloudHttpTransport = { url, method, bearer, body, timeout ->
            kotlinx.coroutines.withContext(kotlinx.coroutines.Dispatchers.IO) {
                Http.call(url, method, bearer, body, timeout)
            }
        }

        fun parseAuthPayload(json: JSONObject, previous: AccountIdentity? = null): AccountSession? {
            return try {
                val access = json.optString("access_token")
                val refresh = json.optString("refresh_token")
                val accessExpires = json.optLong("access_expires_at_ms", 0L)
                val refreshExpires = json.optLong("refresh_expires_at_ms", 0L)
                val user = json.optJSONObject("user") ?: return null
                val userId = user.optString("id")
                if (access.isEmpty() || refresh.isEmpty() || userId.isEmpty()) return null
                if (accessExpires <= 0L || refreshExpires <= 0L || refreshExpires < accessExpires) return null
                val memberships = ArrayList<OrgMembership>()
                json.optJSONArray("memberships")?.let { array ->
                    for (i in 0 until array.length()) {
                        array.optJSONObject(i)?.let { OrgMembership.fromJson(it)?.let(memberships::add) }
                    }
                }
                val parsed = AccountIdentity(
                    userId = userId,
                    email = user.optString("email", ""),
                    displayName = user.optString("display_name", ""),
                    emailVerifiedAtMs = user.optLong("email_verified_at_ms", 0L),
                    memberships = memberships,
                    selectedOrgId = previous?.selectedOrgId?.takeIf { selected ->
                        memberships.any { it.orgId == selected }
                    } ?: if (memberships.size == 1) memberships.first().orgId else "",
                )
                AccountSession(
                    site = "",
                    userId = userId,
                    accessToken = access,
                    refreshToken = refresh,
                    accessExpiresAtMs = accessExpires,
                    refreshExpiresAtMs = refreshExpires,
                    identity = parsed,
                )
            } catch (e: Exception) {
                null
            }
        }
    }

    private val _status = MutableStateFlow(CloudStatus())
    val status: StateFlow<CloudStatus> = _status.asStateFlow()

    private val sessionVault = MobileSessionVault(secrets)
    private var session: AccountSession? = null
    private var pendingUserId: String? = null
    private val refreshMutex = Mutex()
    private var inFlightRefresh: RefreshJob? = null
    private var lastRefreshFailure: RefreshAttempt? = null

    private data class RefreshAttempt(
        val oldAccess: String,
        val oldRefresh: String,
        val outcome: RefreshOutcome,
    )

    /** The mutex only guards creation/completion of the shared in-flight rotation. */
    private data class RefreshJob(
        val oldAccess: String,
        val oldRefresh: String,
        val result: CompletableDeferred<RefreshOutcome>,
    )

    init {
        restore()
    }

    fun currentStatus(): CloudStatus = _status.value
    fun currentIdentity(): AccountIdentity? = session?.identity
    fun currentSessionForTest(): AccountSession? = session

    private fun pendingCount(): Int {
        val userId = session?.userId ?: _status.value.identity?.userId ?: pendingUserId
        return if (userId.isNullOrEmpty()) pending.countForSite(site) else pending.count(site, userId)
    }

    private fun publish(next: CloudStatus) {
        _status.value = next.copy(pendingLocalChanges = pendingCount())
    }

    private fun restore() {
        when (val loaded = sessionVault.load()) {
            MobileSessionVault.LoadResult.Missing -> {
                session = null
                pendingUserId = null
                publish(CloudStatus(pendingLocalChanges = pendingCount()))
            }
            is MobileSessionVault.LoadResult.Failure -> {
                // Do not retain a partially readable identity as a signed-in cloud
                // account. Local pending markers are counted independently.
                session = null
                pendingUserId = loaded.identity?.userId
                publish(CloudStatus(
                    phase = CloudPhase.CLOUD_EXPIRED,
                    failure = loaded.failure,
                    message = loaded.message,
                    identity = loaded.identity,
                    recoveryRequired = true,
                    pendingLocalChanges = pendingCount(),
                ))
            }
            is MobileSessionVault.LoadResult.Found -> {
                val parsed = loaded.session
                session = parsed
                pendingUserId = parsed.userId
                if (parsed.site != site) {
                    publish(expiredStatus(parsed, CloudFailure.SITE_MISMATCH, CloudPhase.CLOUD_EXPIRED))
                    return
                }
                when (parsed.terminal) {
                    AccountSession.TERMINAL_REVOKED -> {
                        publish(expiredStatus(parsed, CloudFailure.REVOKED, CloudPhase.REVOKED))
                        return
                    }
                    AccountSession.TERMINAL_EXPIRED -> {
                        publish(expiredStatus(parsed, CloudFailure.REAUTH_REQUIRED, CloudPhase.CLOUD_EXPIRED))
                        return
                    }
                }
                if (parsed.refreshToken.isEmpty() || parsed.refreshExpiresAtMs <= nowMs()) {
                    val expired = parsed.copy(
                        terminal = AccountSession.TERMINAL_EXPIRED,
                        accessToken = "",
                        refreshToken = "",
                        accessExpiresAtMs = 0L,
                        refreshExpiresAtMs = 0L,
                    )
                    session = expired
                    val persisted = persist(expired)
                    publish(expiredStatus(expired, CloudFailure.REAUTH_REQUIRED, CloudPhase.CLOUD_EXPIRED).let {
                        if (persisted) it else it.copy(
                            recoveryRequired = true,
                            message = it.message + " 过期状态未能写入安全存储，请使用“修复云端登录”。",
                        )
                    })
                    return
                }
                val cached = loadSnapshots(parsed.identity)
                val migrationNote = if (loaded.migratedFromV2) {
                    "旧版会话已迁移到分字段加密存储。"
                } else {
                    ""
                }
                val cleanupNote = if (loaded.legacyCleanupFailed) {
                    " 旧版加密记录未能删除；新版读取以 v3 为准，可在修复云端登录时清理。"
                } else {
                    ""
                }
                publish(CloudStatus(
                    phase = CloudPhase.OFFLINE_CACHED,
                    identity = parsed.identity,
                    entitlement = cached.first,
                    catalog = cached.second,
                    message = migrationNote + cleanupNote +
                        "登录已恢复；云端尚未联网核验。上次成功快照会标注时间，本地数据可正常编辑。",
                    pendingLocalChanges = pendingCount(),
                ))
            }
        }
    }

    private fun expiredStatus(
        current: AccountSession,
        failure: CloudFailure,
        phase: CloudPhase,
    ): CloudStatus {
        val cached = loadSnapshots(current.identity)
        return CloudStatus(
            phase = phase,
            failure = failure,
            code = current.terminal,
            message = CloudErrors.message(failure),
            identity = current.identity,
            entitlement = cached.first,
            catalog = cached.second,
            recoveryRequired = failure == CloudFailure.STORAGE || failure == CloudFailure.SITE_MISMATCH,
            pendingLocalChanges = pendingCount(),
        )
    }

    private fun snapshotOrg(identity: AccountIdentity): String = identity.selectedOrgId
    private fun snapshotOwner(identity: AccountIdentity): List<String> =
        listOf(site, identity.userId, snapshotOrg(identity))

    private fun loadSnapshots(identity: AccountIdentity): Pair<CachedCloudSnapshot?, CachedCloudSnapshot?> {
        val org = snapshotOrg(identity)
        return snapshots.load(site, identity.userId, org, "entitlement") to
            snapshots.load(site, identity.userId, org, "catalog")
    }

    private fun persist(next: AccountSession): Boolean = sessionVault.save(next)

    private fun statusForFailure(
        failure: CloudFailure,
        httpStatus: Int,
        code: String,
        current: AccountSession?,
        previous: CloudStatus = _status.value,
        message: String? = null,
    ): CloudStatus {
        val identity = current?.identity ?: previous.identity
        val phase = when (failure) {
            CloudFailure.REVOKED -> CloudPhase.REVOKED
            CloudFailure.REAUTH_REQUIRED -> CloudPhase.CLOUD_EXPIRED
            CloudFailure.STORAGE, CloudFailure.SITE_MISMATCH -> CloudPhase.CLOUD_EXPIRED
            else -> if (identity != null) CloudPhase.OFFLINE_CACHED else CloudPhase.LOCAL_ONLY
        }
        val cached = identity?.let { loadSnapshots(it) }
        val owner = identity?.let { snapshotOwner(it) }
        val entitlement = cached?.first ?: previous.entitlement?.takeIf { it.ownerKey() == owner }
        val catalog = cached?.second ?: previous.catalog?.takeIf { it.ownerKey() == owner }
        return CloudStatus(
            phase = phase,
            failure = failure,
            httpStatus = httpStatus,
            code = code,
            message = message ?: CloudErrors.message(failure, httpStatus, code),
            identity = identity,
            entitlement = entitlement,
            catalog = catalog,
            recoveryRequired = failure == CloudFailure.STORAGE || failure == CloudFailure.SITE_MISMATCH,
            serverLogoutConfirmed = previous.serverLogoutConfirmed,
            pendingLocalChanges = pendingCount(),
        )
    }

    suspend fun login(email: String, password: String, deviceName: String): AuthResult =
        refreshMutex.withLock { loginLocked(email, password, deviceName) }

    private suspend fun loginLocked(email: String, password: String, deviceName: String): AuthResult {
        if (site.isEmpty()) {
            val failure = CloudFailure.SITE_MISMATCH
            publish(statusForFailure(failure, 0, "", session))
            return AuthResult(false, _status.value, code = failure.name)
        }
        publish(_status.value.copy(phase = CloudPhase.AUTHENTICATING, failure = CloudFailure.NONE, message = "正在登录官网…"))
        val body = JSONObject()
            .put("email", email.trim())
            .put("password", password)
            .put("device_name", deviceName.ifBlank { "Marguerite Android" })
        val reply = try {
            transport("$site/api/v1/auth/mobile/login", "POST", "", body, DEFAULT_TIMEOUT_MS)
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            // Never surface exception text: some HTTP stacks include request headers/body.
            Http.Reply(0, null, Http.TransportError.NETWORK)
        }
        if (reply.status !in 200..299 || reply.json == null) {
            val failure = when {
                reply.status == 401 -> CloudFailure.INVALID_CREDENTIALS
                else -> CloudErrors.fromHttp(reply.status, errorCode(reply), reply.transportError)
            }
            val next = statusForFailure(failure, reply.status, errorCode(reply), session)
            publish(next)
            return AuthResult(false, next, reply.status, errorCode(reply))
        }
        val parsed = parseAuthPayload(reply.json, session?.identity)?.copy(site = site)
        if (parsed == null) {
            val next = statusForFailure(CloudFailure.INVALID_RESPONSE, reply.status, "", session)
            publish(next)
            return AuthResult(false, next, reply.status)
        }
        if (!persist(parsed)) {
            val next = statusForFailure(
                CloudFailure.STORAGE, 0, "", parsed,
                message = "登录成功，但安全存储写入失败；为避免重启后丢失会话，已暂停云端请求。请检查 KeyStore 后使用“修复云端登录”，本地业务数据未受影响。",
            ).copy(phase = CloudPhase.CLOUD_EXPIRED, recoveryRequired = true, identity = parsed.identity)
            session = parsed
            publish(next)
            return AuthResult(false, next, reply.status, "SECURE_STORE_WRITE_FAILED")
        }
        session = parsed
        pendingUserId = parsed.userId
        lastRefreshFailure = null
        val cached = loadSnapshots(parsed.identity)
        val next = CloudStatus(
            phase = CloudPhase.ONLINE,
            identity = parsed.identity,
            entitlement = cached.first,
            catalog = cached.second,
            message = "已登录官网。云端快照需联网刷新后才会更新。",
            pendingLocalChanges = pendingCount(),
        )
        publish(next)
        return AuthResult(true, next, reply.status)
    }

    private fun errorCode(reply: Http.Reply): String {
        val json = reply.json ?: return ""
        json.optString("code").takeIf { it.isNotEmpty() }?.let { return it }
        return json.optJSONObject("error")?.optString("code", "") ?: ""
    }

    private fun accessIsFresh(current: AccountSession): Boolean =
        current.accessToken.isNotEmpty() && current.accessExpiresAtMs > nowMs() + ACCESS_LEEWAY_MS

    private suspend fun refresh(expectedAccess: String, force: Boolean): RefreshOutcome {
        var ownerSession: AccountSession? = null
        var job: RefreshJob? = null
        var owner = false
        refreshMutex.withLock {
            val current = session
            if (current == null || current.terminal.isNotEmpty() || current.refreshToken.isEmpty()) {
                val failure = if (current?.terminal == AccountSession.TERMINAL_REVOKED) {
                    CloudFailure.REVOKED
                } else {
                    CloudFailure.REAUTH_REQUIRED
                }
                return RefreshOutcome(false, current, failure, 0, "NO_REFRESH_TOKEN")
            }
            if (current.accessToken != expectedAccess) {
                return RefreshOutcome(true, current, CloudFailure.NONE)
            }
            val existing = inFlightRefresh?.takeIf {
                it.oldAccess == expectedAccess && it.oldRefresh == current.refreshToken
            }
            if (existing != null) {
                job = existing
            } else {
                if (!force) {
                    lastRefreshFailure?.takeIf {
                        it.oldAccess == expectedAccess && it.oldRefresh == current.refreshToken
                    }?.let { return it.outcome }
                }
                val created = RefreshJob(expectedAccess, current.refreshToken, CompletableDeferred())
                inFlightRefresh = created
                job = created
                ownerSession = current
                owner = true
            }
        }
        val activeJob = job ?: return RefreshOutcome(false, session, CloudFailure.REAUTH_REQUIRED)
        if (!owner) return activeJob.result.await()

        val current = ownerSession ?: return RefreshOutcome(false, session, CloudFailure.REAUTH_REQUIRED)
        val outcome = try {
            performRefresh(current, expectedAccess)
        } catch (e: CancellationException) {
            withContext(NonCancellable) {
                refreshMutex.withLock {
                    if (inFlightRefresh === activeJob) inFlightRefresh = null
                }
                activeJob.result.completeExceptionally(e)
            }
            throw e
        }
        withContext(NonCancellable) {
            refreshMutex.withLock {
                lastRefreshFailure = if (outcome.ok) null else RefreshAttempt(
                    activeJob.oldAccess, activeJob.oldRefresh, outcome,
                )
                activeJob.result.complete(outcome)
                if (inFlightRefresh === activeJob) inFlightRefresh = null
            }
        }
        return outcome
    }

    private suspend fun performRefresh(current: AccountSession, expectedAccess: String): RefreshOutcome {
        val oldRefresh = current.refreshToken
        publish(_status.value.copy(
            phase = CloudPhase.REFRESHING,
            failure = CloudFailure.NONE,
            httpStatus = 0,
            code = "",
            message = "正在安全刷新云端登录…",
        ))
        val body = JSONObject().put("refresh_token", oldRefresh)
        val reply = try {
            transport("$site/api/v1/auth/mobile/refresh", "POST", "", body, DEFAULT_TIMEOUT_MS)
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            // Injectable transports may throw. Never include the request body or
            // exception message because either could contain a refresh token.
            Http.Reply(0, null, Http.TransportError.NETWORK)
        }
        if (reply.status in 200..299 && reply.json != null) {
            val parsed = parseAuthPayload(reply.json, session?.identity ?: current.identity)?.copy(site = site)
            if (parsed != null) {
                // A login/logout may have replaced the account while the request was in flight.
                if (session?.refreshToken != oldRefresh || session?.userId != current.userId) {
                    return RefreshOutcome(false, session, CloudFailure.REAUTH_REQUIRED, reply.status, "SESSION_CHANGED")
                }
                if (!persist(parsed)) {
                    val outcome = RefreshOutcome(false, current, CloudFailure.STORAGE)
                    publish(statusForFailure(CloudFailure.STORAGE, 0, "", current))
                    return outcome
                }
                session = parsed
                val outcome = RefreshOutcome(true, parsed, CloudFailure.NONE, reply.status)
                publish(CloudStatus(
                    phase = CloudPhase.ONLINE,
                    identity = parsed.identity,
                    entitlement = _status.value.entitlement,
                    catalog = _status.value.catalog,
                    pendingLocalChanges = pendingCount(),
                ))
                return outcome
            }
        }
        if (session?.refreshToken != oldRefresh || session?.userId != current.userId) {
            return RefreshOutcome(
                false, session, CloudFailure.REAUTH_REQUIRED, reply.status, "SESSION_CHANGED",
            )
        }
        val code = errorCode(reply)
        if (reply.status == 401) {
            val revoked = current.copy(
                accessToken = "",
                refreshToken = "",
                accessExpiresAtMs = 0L,
                refreshExpiresAtMs = 0L,
                terminal = AccountSession.TERMINAL_REVOKED,
            )
            session = revoked
            val persisted = persist(revoked)
            val outcome = RefreshOutcome(false, revoked, CloudFailure.REVOKED, reply.status, code)
            val next = statusForFailure(
                CloudFailure.REVOKED, reply.status, code, revoked,
                message = CloudErrors.message(CloudFailure.REVOKED) +
                    if (persisted) "" else " 失效状态未能写入安全存储，请重新登录并检查 KeyStore。",
            )
            publish(next)
            return outcome
        }
        val failure = if (reply.status in 200..299) CloudFailure.INVALID_RESPONSE
            else CloudErrors.fromHttp(reply.status, code, reply.transportError)
        val outcome = RefreshOutcome(false, current, failure, reply.status, code)
        publish(statusForFailure(failure, reply.status, code, current))
        return outcome
    }

    /** Explicit user/network-retry action; a new attempt is allowed after a transient failure. */
    suspend fun refreshNow(): RefreshOutcome {
        val current = session ?: return RefreshOutcome(false, null, CloudFailure.REAUTH_REQUIRED)
        return refresh(current.accessToken, force = true)
    }

    suspend fun authorizedHttp(
        path: String,
        method: String = "GET",
        body: JSONObject? = null,
        timeoutMs: Int = DEFAULT_TIMEOUT_MS,
        orgId: String? = null,
    ): CloudHttpResult {
        val previous = _status.value
        if (previous.recoveryRequired && previous.failure == CloudFailure.STORAGE) {
            val next = statusForFailure(CloudFailure.STORAGE, 0, "", session, previous)
            publish(next)
            return CloudHttpResult(Http.Reply(0, null, Http.TransportError.NETWORK), next)
        }
        val current = session
        if (current == null) {
            val next = statusForFailure(CloudFailure.REAUTH_REQUIRED, 0, "", null)
            publish(next)
            return CloudHttpResult(Http.Reply(401, null), next)
        }
        if (current.site != site) {
            val next = statusForFailure(CloudFailure.SITE_MISMATCH, 0, "", current)
            publish(next)
            return CloudHttpResult(Http.Reply(0, null, Http.TransportError.BAD_URL), next)
        }
        if (current.terminal.isNotEmpty() || current.refreshToken.isEmpty()) {
            val failure = if (current.terminal == AccountSession.TERMINAL_REVOKED) CloudFailure.REVOKED else CloudFailure.REAUTH_REQUIRED
            val next = statusForFailure(failure, 401, "", current)
            publish(next)
            return CloudHttpResult(Http.Reply(401, null), next)
        }
        val url = buildUrl(path, orgId ?: current.identity.selectedOrgId)
        var active = current
        var refreshed = false
        var refreshAttempts = 0
        if (!accessIsFresh(active)) {
            refreshAttempts += 1
            val outcome = refresh(active.accessToken, force = false)
            if (!outcome.ok) {
                return CloudHttpResult(
                    Http.Reply(0, null),
                    _status.value,
                    refreshed = false,
                )
            }
            active = outcome.session ?: session ?: active
            refreshed = true
        }
        var reply = transport(url, method, active.accessToken, body, timeoutMs)
        var retried = false
        if (reply.status == 401 && refreshAttempts == 0) {
            refreshAttempts += 1
            val outcome = refresh(active.accessToken, force = false)
            if (!outcome.ok) {
                return CloudHttpResult(reply, _status.value, refreshed = outcome.ok)
            }
            active = outcome.session ?: session ?: active
            refreshed = true
            retried = true
            // Exactly one replay. A second 401 is never followed by another refresh.
            reply = transport(url, method, active.accessToken, body, timeoutMs)
        }
        val code = errorCode(reply)
        if (reply.status in 200..299) {
            val currentIdentity = session?.identity ?: active.identity
            val owner = snapshotOwner(currentIdentity)
            val next = CloudStatus(
                phase = CloudPhase.ONLINE,
                identity = currentIdentity,
                entitlement = _status.value.entitlement?.takeIf { it.ownerKey().take(3) == owner },
                catalog = _status.value.catalog?.takeIf { it.ownerKey().take(3) == owner },
                pendingLocalChanges = pendingCount(),
            )
            publish(next)
            return CloudHttpResult(reply, next, refreshed, retried)
        }
        if (retried && reply.status == 401) {
            val revoked = active.copy(
                accessToken = "", refreshToken = "", accessExpiresAtMs = 0L,
                refreshExpiresAtMs = 0L, terminal = AccountSession.TERMINAL_REVOKED,
            )
            session = revoked
            persist(revoked)
            val next = statusForFailure(CloudFailure.REVOKED, 401, code, revoked)
            publish(next)
            return CloudHttpResult(reply, next, refreshed, true)
        }
        val failure = CloudErrors.fromHttp(reply.status, code, reply.transportError)
        val next = statusForFailure(failure, reply.status, code, session ?: active)
        publish(next)
        return CloudHttpResult(reply, next, refreshed, retried)
    }

    private fun buildUrl(path: String, orgId: String): String {
        val base = if (path.startsWith("/api/")) site else "$site/api/v1"
        val withPath = if (path.startsWith("/")) "$base$path" else "$base/$path"
        if (orgId.isBlank()) return withPath
        val separator = if (withPath.contains('?')) '&' else '?'
        return withPath + separator + "org_id=" + URLEncoder.encode(orgId, "UTF-8")
    }

    suspend fun syncEntitlement(orgId: String? = null): CloudHttpResult {
        val requestedOrg = orgId ?: session?.identity?.selectedOrgId ?: ""
        val result = authorizedHttp("/api/license/mobile/entitlement", "GET", orgId = requestedOrg)
        val data = result.reply.json
        if (!result.ok || data == null || data.optJSONObject("entitlement") == null) {
            if (result.ok) {
                val next = statusForFailure(CloudFailure.INVALID_RESPONSE, result.reply.status, "", session)
                publish(next)
                return CloudHttpResult(result.reply, next, result.refreshed, result.retried)
            }
            return result
        }
        val current = session
        if (current == null) return result
        val fetchedAt = nowMs()
        val snapshot = CachedCloudSnapshot(
            schema = CachedCloudSnapshot.SCHEMA,
            site = site,
            userId = current.userId,
            orgId = requestedOrg,
            kind = "entitlement",
            fetchedAtMs = fetchedAt,
            payload = JSONObject(data.toString()),
        )
        val saved = snapshots.save(snapshot)
        val next = _status.value.copy(
            phase = CloudPhase.ONLINE,
            failure = CloudFailure.NONE,
            httpStatus = result.reply.status,
            code = "",
            message = if (saved) "权益已于 ${fmtTime(fetchedAt)} 同步；缓存按当前账户和组织隔离。"
                else "官网权益已读取，但本地快照写入失败；重启后不能把它当作最近成功缓存。",
            identity = current.identity,
            entitlement = if (requestedOrg == current.identity.selectedOrgId) snapshot else _status.value.entitlement,
            pendingLocalChanges = pendingCount(),
        )
        publish(next)
        return CloudHttpResult(result.reply, next, result.refreshed, result.retried)
    }

    suspend fun syncCatalog(orgId: String? = null): CloudHttpResult {
        val requestedOrg = orgId ?: session?.identity?.selectedOrgId ?: ""
        val result = authorizedHttp("/api/license/mobile/models/catalog", "GET", orgId = requestedOrg)
        val data = result.reply.json
        val catalog = data?.optJSONArray("models_catalog")
        if (!result.ok || data == null || catalog == null) {
            if (result.ok) {
                val next = statusForFailure(CloudFailure.INVALID_RESPONSE, result.reply.status, "", session)
                publish(next)
                return CloudHttpResult(result.reply, next, result.refreshed, result.retried)
            }
            return result
        }
        val current = session ?: return result
        val fetchedAt = nowMs()
        val snapshot = CachedCloudSnapshot(
            schema = CachedCloudSnapshot.SCHEMA,
            site = site,
            userId = current.userId,
            orgId = requestedOrg,
            kind = "catalog",
            fetchedAtMs = fetchedAt,
            payload = JSONObject(data.toString()),
        )
        val saved = snapshots.save(snapshot)
        val next = _status.value.copy(
            phase = CloudPhase.ONLINE,
            failure = CloudFailure.NONE,
            httpStatus = result.reply.status,
            code = "",
            message = if (saved) "模型目录已于 ${fmtTime(fetchedAt)} 同步。"
                else "模型目录已读取，但本地快照写入失败；旧快照未被覆盖。",
            catalog = if (requestedOrg == current.identity.selectedOrgId) snapshot else _status.value.catalog,
            pendingLocalChanges = pendingCount(),
        )
        publish(next)
        return CloudHttpResult(result.reply, next, result.refreshed, result.retried)
    }

    fun selectOrg(orgId: String) {
        val current = session ?: return
        if (current.identity.memberships.none { it.orgId == orgId }) return
        val identity = current.identity.withOrg(orgId)
        val updated = current.copy(identity = identity)
        if (!persist(updated)) {
            publish(statusForFailure(CloudFailure.STORAGE, 0, "", current))
            return
        }
        session = updated
        lastRefreshFailure = null
        val cached = loadSnapshots(identity)
        publish(_status.value.copy(identity = identity, entitlement = cached.first, catalog = cached.second))
    }

    suspend fun logout(): AuthResult {
        val current = session
        var confirmed = false
        var httpStatus = 0
        if (current != null && current.terminal.isEmpty() && current.accessToken.isNotEmpty()) {
            val result = authorizedHttp(
                "/api/v1/auth/mobile/logout", "POST", JSONObject(), orgId = "",
            )
            httpStatus = result.reply.status
            confirmed = result.reply.status in 200..299 &&
                result.reply.json?.optBoolean("revoked", false) == true
        }
        // Local sign-out always removes mt tokens. Business keys and the separate
        // desktop pairing token are not touched, even when the network is down.
        session = null
        lastRefreshFailure = null
        val removed = sessionVault.clear()
        pendingUserId = current?.userId ?: _status.value.identity?.userId ?: pendingUserId
        val message = when {
            confirmed -> "已退出并撤销当前云端会话；本地会话、任务和记忆均保留。"
            removed && httpStatus == 0 -> "本地已退出；官网撤销未确认（网络不可用）。之后可在官网会话管理中撤销，本地数据未删除。"
            removed -> "本地云端凭据已清除；官网撤销未获确认（HTTP $httpStatus），可在官网会话管理中核对。本地数据未删除。"
            else -> "本地退出未能安全清除云端凭据，请检查 KeyStore 并使用“修复云端登录”；本地业务数据未删除。"
        }
        val next = CloudStatus(
            phase = CloudPhase.LOCAL_ONLY,
            failure = if (removed) CloudFailure.NONE else CloudFailure.STORAGE,
            httpStatus = httpStatus,
            message = message,
            recoveryRequired = !removed,
            serverLogoutConfirmed = if (confirmed) true else null,
            pendingLocalChanges = pendingCount(),
        )
        publish(next)
        return AuthResult(removed, next, httpStatus)
    }

    /** Recovery only removes the dedicated mt record/alias, never desktop/RPC secrets or local data. */
    fun repairCloudLogin(): Boolean {
        val removed = sessionVault.clear()
        val aliasReset = secrets.resetEncryption("mt.")
        session = null
        lastRefreshFailure = null
        val ok = removed && aliasReset
        publish(CloudStatus(
            phase = CloudPhase.LOCAL_ONLY,
            failure = if (ok) CloudFailure.NONE else CloudFailure.STORAGE,
            message = if (ok) "云端登录凭据已重置，请重新登录；本地业务数据和快照仍保留。"
                else "KeyStore 修复失败，请重启手机或检查系统密钥库后重试；不要清除应用数据，以免影响本地记录。",
            recoveryRequired = !ok,
            pendingLocalChanges = pendingCount(),
        ))
        return ok
    }

    fun recordLocalChange(kind: String, localId: String) {
        val identity = session?.identity ?: _status.value.identity ?: return
        val phase = _status.value.phase
        if (phase == CloudPhase.LOCAL_ONLY) return
        val saved = pending.mark(site, identity.userId, kind, localId, nowMs())
        val next = _status.value.copy(
            identity = identity,
            message = if (saved) _status.value.message.ifEmpty {
                "修改仅保存在本机，尚未确认云同步；本地记录不会因云端失效而删除。"
            } else "本地待同步标记写入失败；业务编辑仍保留，但“未同步”数量可能不准确。",
            pendingLocalChanges = pendingCount(),
        )
        publish(next)
    }

    fun clearPendingOnlyAfterRealSync(): Boolean {
        // Task 2 has no business-data cloud sync endpoint. Callers must invoke
        // this only after a real sync acknowledgement for the current user,
        // never after entitlement/catalog refresh or a mere HTTP 200.
        val userId = session?.userId ?: return false
        val cleared = pending.clear(site, userId)
        publish(_status.value.copy(pendingLocalChanges = pendingCount()))
        return cleared
    }
}
