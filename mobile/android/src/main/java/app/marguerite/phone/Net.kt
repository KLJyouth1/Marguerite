package app.marguerite.phone

import android.content.Context
import android.content.SharedPreferences
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import androidx.compose.runtime.getValue
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONObject
import java.net.HttpURLConnection
import java.net.URI
import java.net.URL
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

internal interface KeyBridge {
    fun getOrCreate(alias: String): SecretKey
    fun delete(alias: String)
}

internal class AndroidKeyBridge : KeyBridge {
    override fun getOrCreate(alias: String): SecretKey {
        val keys = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
        if (keys.containsAlias(alias)) return keys.getKey(alias, null) as SecretKey
        val gen = KeyGenerator.getInstance("AES", "AndroidKeyStore")
        gen.init(KeyGenParameterSpec.Builder(alias, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT).setBlockModes("GCM").setEncryptionPaddings("NoPadding").build())
        return gen.generateKey()
    }

    override fun delete(alias: String) {
        val keys = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
        if (keys.containsAlias(alias)) keys.deleteEntry(alias)
    }
}

/** AES-GCM sealed values under AndroidKeyStore (same scheme as the previous Java shell). */
class PrivateStore internal constructor(
    context: Context,
    private val keyBridge: KeyBridge = AndroidKeyBridge(),
) : EncryptedStore {
    private val prefs = context.getSharedPreferences("sealed", Context.MODE_PRIVATE)
    private val failedNames = java.util.Collections.synchronizedSet(mutableSetOf<String>())
    override val recoveryRequired: Boolean get() = failedNames.isNotEmpty()

    private fun aliasFor(name: String): String =
        if (name.startsWith("mt.")) "phone.account.v1" else "phone.workspace.v1"

    private fun key(name: String): SecretKey = keyBridge.getOrCreate(aliasFor(name))

    override fun readSecret(name: String): SecretRead {
        val raw = try {
            prefs.getString(name, null)
        } catch (e: Exception) {
            failedNames.add(name)
            return SecretRead("", SecretReadStatus.UNAVAILABLE)
        }
        if (raw == null) {
            failedNames.remove(name)
            return SecretRead("", SecretReadStatus.MISSING)
        }
        return try {
            val parts = raw.split(":", limit = 2)
            if (parts.size != 2) throw IllegalArgumentException("invalid sealed value")
            val cipher = Cipher.getInstance("AES/GCM/NoPadding")
            cipher.init(Cipher.DECRYPT_MODE, key(name), GCMParameterSpec(128, Base64.decode(parts[0], Base64.NO_WRAP)))
            cipher.updateAAD(name.toByteArray(Charsets.UTF_8))
            val value = String(cipher.doFinal(Base64.decode(parts[1], Base64.NO_WRAP)), Charsets.UTF_8)
            failedNames.remove(name)
            SecretRead(value, SecretReadStatus.OK)
        } catch (e: javax.crypto.AEADBadTagException) {
            failedNames.add(name)
            SecretRead("", SecretReadStatus.CORRUPT)
        } catch (e: IllegalArgumentException) {
            failedNames.add(name)
            SecretRead("", SecretReadStatus.CORRUPT)
        } catch (e: Exception) {
            failedNames.add(name)
            SecretRead("", SecretReadStatus.UNAVAILABLE)
        }
    }

    fun read(name: String): String = readSecret(name).value

    override fun writeBatch(values: Map<String, String>): Boolean {
        if (values.isEmpty()) return true
        return try {
            val edit = prefs.edit()
            for ((name, value) in values) {
                if (value.isEmpty()) {
                    edit.remove(name)
                    continue
                }
                val cipher = Cipher.getInstance("AES/GCM/NoPadding")
                cipher.init(Cipher.ENCRYPT_MODE, key(name))
                cipher.updateAAD(name.toByteArray(Charsets.UTF_8))
                val sealed = Base64.encodeToString(cipher.iv, Base64.NO_WRAP) + ":" +
                    Base64.encodeToString(cipher.doFinal(value.toByteArray(Charsets.UTF_8)), Base64.NO_WRAP)
                edit.putString(name, sealed)
            }
            val committed = edit.commit()
            if (committed) failedNames.removeAll(values.keys)
            else failedNames.addAll(values.keys)
            committed
        } catch (e: Exception) {
            failedNames.addAll(values.keys)
            false
        }
    }

    fun write(name: String, value: String): Boolean = writeBatch(mapOf(name to value))

    override fun removeSecrets(names: Collection<String>): Boolean {
        if (names.isEmpty()) return true
        return try {
            val edit = prefs.edit()
            names.forEach { edit.remove(it) }
            val committed = edit.commit()
            if (committed) failedNames.removeAll(names.toSet())
            committed
        } catch (e: Exception) {
            failedNames.addAll(names)
            false
        }
    }

    /** Only deletes the dedicated mt-account key; desktop pairing/RPC credentials stay untouched. */
    override fun resetEncryption(namePrefix: String): Boolean {
        return try {
            keyBridge.delete(if (namePrefix == "mt.") "phone.account.v1" else "phone.workspace.v1")
            true
        } catch (e: Exception) {
            false
        }
    }
}

object Http {
    /**
     * 传输层失败原因。纪律：连接失败必须能区分「网关没在监听（拒绝连接）」与
     * 「连上了但超时」「域名解析不出」——三者给用户的下一步动作完全不同，
     * 不许一律塌缩成「网络异常」。
     */
    enum class TransportError { TIMEOUT, NETWORK, TLS, BAD_URL, DNS, CONNECT_REFUSED }
    data class Reply(
        val status: Int,
        val json: JSONObject?,
        val transportError: TransportError? = null,
        /** Bounded response body for protocol diagnosis. Never put request secrets here. */
        val body: String = "",
        val retryAfterSeconds: Long? = null,
    ) {
        override fun toString(): String = "Reply(status=$status, json=[REDACTED], transport=$transportError)"
    }

    const val MAX_RESPONSE_BYTES = 4 * 1024 * 1024

    fun call(
        url: String,
        method: String = "POST",
        bearer: String = "",
        body: JSONObject? = null,
        timeoutMs: Int = 6000,
        headers: Map<String, String> = emptyMap(),
        maxResponseBytes: Int = MAX_RESPONSE_BYTES,
    ): Reply {
        var conn: HttpURLConnection? = null
        return try {
            conn = URL(url).openConnection() as HttpURLConnection
            conn.instanceFollowRedirects = false
            conn.connectTimeout = timeoutMs
            conn.readTimeout = timeoutMs
            conn.useCaches = false
            conn.requestMethod = method
            if (bearer.isNotEmpty()) conn.setRequestProperty("Authorization", "Bearer $bearer")
            // User-defined provider headers are applied last by the model client, but
            // Http must never let them override Authorization/Content-Type/Host here.
            headers.forEach { (name, value) ->
                if (name.isNotBlank() && !isProtectedHeader(name)) conn.setRequestProperty(name, value)
            }
            if (body != null) {
                conn.doOutput = true
                conn.setRequestProperty("Content-Type", "application/json")
                conn.outputStream.use { it.write(body.toString().toByteArray(Charsets.UTF_8)) }
            }
            val code = conn.responseCode
            val stream = if (code in 200..299) conn.inputStream else conn.errorStream
            val limit = maxResponseBytes.coerceIn(1024, MAX_RESPONSE_BYTES)
            val text = stream?.let { responseStream ->
                responseStream.use { s ->
                    val buf = java.io.ByteArrayOutputStream(); val tmp = ByteArray(4096)
                    while (true) {
                        val n = s.read(tmp)
                        if (n < 0) break
                        if (buf.size() + n > limit) {
                            val remaining = limit - buf.size()
                            if (remaining > 0) buf.write(tmp, 0, remaining)
                            break
                        }
                        buf.write(tmp, 0, n)
                    }
                    buf.toString("UTF-8")
                }
            } ?: ""
            val json = if (text.trim().startsWith("{")) try { JSONObject(text) } catch (e: Exception) { null } else null
            Reply(code, json, body = text, retryAfterSeconds = parseRetryAfter(conn.getHeaderField("Retry-After")))
        } catch (e: java.net.ConnectException) {
            Reply(0, null, TransportError.CONNECT_REFUSED)
        } catch (e: java.net.SocketTimeoutException) {
            Reply(0, null, TransportError.TIMEOUT)
        } catch (e: java.net.UnknownHostException) {
            Reply(0, null, TransportError.DNS)
        } catch (e: javax.net.ssl.SSLException) {
            Reply(0, null, TransportError.TLS)
        } catch (e: java.net.MalformedURLException) {
            Reply(0, null, TransportError.BAD_URL)
        } catch (e: Exception) {
            Reply(0, null, TransportError.NETWORK)
        } finally { conn?.disconnect() }
    }

    internal fun isProtectedHeader(name: String): Boolean = when (name.trim().lowercase()) {
        "authorization", "content-type", "content-length", "host", "cookie", "proxy-authorization" -> true
        else -> false
    }

    private fun parseRetryAfter(raw: String?): Long? = raw?.trim()?.toLongOrNull()?.takeIf { it >= 0 }
}

/** Desktop gateway (Marguerite core) link over USB port-forward (adb reverse tcp:18790 tcp:18790). */
class DesktopLink(private val model: AppModel) {
    data class Progress(val state: String, val step: Int?, val total: Int?, val percent: Int?)

    companion object {
        const val DEFAULT_ORIGIN = "http://127.0.0.1:18790"

        /** 「配对已失效」标记的落盘键（SharedPreferences，跨重启有效）。 */
        internal const val KEY_PAIRING_INVALID = "desktopPairingInvalid"

        /** 403 回包里仍然属于「凭据问题」的拒绝码；scope_missing / no_scope_requested 是档位问题，绝不算。 */
        internal val CREDENTIAL_DENY_CODES = setOf("unknown_token", "revoked")

        /**
         * 401/403 里哪些算「本机凭据失效」。
         *
         * 网关 `access_deny_status` 的口径：401 = unknown_token / revoked（凭据问题），
         * 403 = scope_missing / no_scope_requested（档位问题，**不得**标记失效）。
         * 403 只有在回包 code 明写凭据问题时才算，兼容把凭据拒绝折进 403 的网关版本。
         */
        internal fun isCredentialFailure(status: Int, json: JSONObject?): Boolean = when (status) {
            401 -> true
            403 -> json?.optString("code", "").orEmpty().trim().lowercase() in CREDENTIAL_DENY_CODES
            else -> false
        }

        internal fun failureMessage(
            status: Int,
            transport: Http.TransportError?,
            what: String,
            origin: String,
        ): String = when {
            status == 0 && transport == Http.TransportError.CONNECT_REFUSED ->
                "桌面网关拒绝连接（$origin 没有进程在监听）。网关已退出或端口转发没建立；这不是配对问题，重新启动桌面端后再试。"
            status == 0 && transport == Http.TransportError.TIMEOUT ->
                "连接桌面网关超时；请确认桌面端正在运行、USB 端口转发正常后重试。"
            status == 0 && transport == Http.TransportError.DNS ->
                "桌面网关地址解析不出来（$origin）。地址写错或本机没有可用的解析；桌面端请用 127.0.0.1 形式。"
            status == 0 && transport == Http.TransportError.TLS ->
                "桌面网关 TLS 连接失败；请检查地址与证书，不要改用明文公网地址。"
            status == 0 && transport == Http.TransportError.BAD_URL ->
                "桌面网关地址无效，请核对本机地址和端口。"
            status == 0 ->
                "未能连上桌面网关（$origin）。请确认桌面端已启动，并用 USB 做了端口转发。"
            status == 401 ->
                "桌面配对凭据已失效，请在桌面工作台重新签发配对码；官网登录状态不受影响。"
            status == 403 ->
                "桌面网关拒绝了${what}请求（HTTP 403）。请核对配对码、权限和桌面端版本；官网登录状态不受影响。"
            status == 404 ->
                "桌面网关没有该接口（HTTP 404），可能是 APP 与桌面端版本不匹配；请升级后重试。"
            status in 500..599 ->
                "桌面网关暂时不可用（HTTP $status）；可稍后重试，本机数据不受影响。"
            else -> "$what 失败（HTTP $status）"
        }

        /**
         * 把一次失败归成机器可读的类别，供 UI 渲染**短**标签。
         * 「真实原因」纪律：网关没在监听（refused）与连上了但没应答（timeout）必须分开，
         * 401 与 403 也必须分开——前者是重新配对，后者是权限档位不够。
         */
        internal fun kindOf(status: Int, transport: Http.TransportError?): String = when {
            status == 0 -> when (transport) {
                Http.TransportError.CONNECT_REFUSED -> "refused"
                Http.TransportError.TIMEOUT -> "timeout"
                Http.TransportError.DNS -> "dns"
                Http.TransportError.TLS -> "tls"
                Http.TransportError.BAD_URL -> "bad_url"
                else -> "network"
            }
            status == 401 -> "unauthorized"
            status == 403 -> "forbidden"
            status == 404 -> "not_found"
            status in 500..599 -> "server"
            else -> "other"
        }
    }

    var origin: String = model.prefs.getString("desktopOrigin", DEFAULT_ORIGIN) ?: DEFAULT_ORIGIN; private set
    
        /**
         * 写入桌面网关地址并立即生效。
         *
         * 两种可达方式：
         * - USB 端口转发（`adb reverse tcp:18790 tcp:18790`）：保持默认回环地址即可；
         * - 局域网：填桌面端在局域网上的 RFC1918 地址（如 `http://192.168.1.10:18790`）。
         *   桌面端必须同时满足 decide_bind 的三重与（显式 opt-in ∧ 至少一台未撤销设备 ∧ RFC1918），
         *   否则它会回落回环并在日志里写明真实原因——此时本机填局域网地址只会连不上。
         *
         * 公网地址一律不填：明文回环之外的传输由调用方自行保证，桌面端对公网绑定是拒绝的。
         */
        fun setOrigin(value: String) {
            val next = value.trim()
            if (next.isEmpty() || next == origin) return
            model.prefs.edit().putString("desktopOrigin", next).apply()
            origin = next
            lastFailKind = ""
            // 换了地址，上一次失败的契约投影（DNS / 拒绝连接等）就不再描述现状，如实清空。
            lastContractError = null
            notice = "网关地址已更新为 $next；点「测试连接」确认可达。"
        }
    
    var token: String = model.vault.read("desktopToken"); private set
    var progress by mutableStateOf(loadProgress()); private set
    var lastSync by mutableStateOf(model.prefs.getLong("desktopSync", 0L)); private set
    var busy by mutableStateOf(false); private set
    /**
     * 最近一次提示。重启后若失效标记仍在，就把它还原成同一条「需重新配对」文案：
     * 只读 `notice` 判定是否需要重新配对的界面（首页 / 账户页）因此不会在重启后谎称已配对。
     */
    var notice by mutableStateOf(if (storedPairingInvalid()) failureMessage(401, null, "读取进度", origin) else "")
    /** 最近一次失败的机器可读类别（见 [kindOf]）；成功即清空。UI 的短标签只读它。 */
    var lastFailKind by mutableStateOf(""); private set
    /**
     * 最近一次 HTTP 失败的契约投影（`code` / `reason` / `retry` / `metadata` 冻结口径）；成功即 null。
     * 只服务决策与观测，**不改** [lastFailKind] / [notice] / [failureMessage] 的既有口径。
     */
    var lastContractError by mutableStateOf<ContractError?>(null); private set
    /** 本机是否还握着设备令牌（凭据在场）。失效标记不销毁令牌，所以它与 [paired] 不是同一件事。 */
    val credentialPresent: Boolean get() = token.isNotEmpty()
    /**
     * 「配对已失效」标记：网关判本机凭据无效（HTTP 401 / RPC UNAUTHORIZED）时落盘，跨重启有效。
     * **令牌原样保留**，只在用户重新配对成功、或凭据被网关重新接受（真实回执）时清除。
     */
    var pairingInvalid by mutableStateOf(storedPairingInvalid()); private set
    /** 界面口径的「已配对」：凭据在场且未被网关判失效；失效后任何界面都不得再显示已配对 / 在线。 */
    val paired: Boolean get() = token.isNotEmpty() && !pairingInvalid

    private fun loadProgress(): Progress? {
        val raw = model.prefs.getString("desktopProgress", "") ?: ""
        if (raw.isEmpty()) return null
        return try { val o = JSONObject(raw); Progress(o.getString("state"), if (o.isNull("step")) null else o.getInt("step"), if (o.isNull("total")) null else o.getInt("total"), if (o.isNull("percent")) null else o.getInt("percent")) } catch (e: Exception) { null }
    }
    private fun setToken(v: String) { token = v; model.vault.write("desktopToken", v) }
    private fun storedPairingInvalid(): Boolean = model.prefs.getBoolean(KEY_PAIRING_INVALID, false)
    private fun persistPairingInvalid(value: Boolean) { model.prefs.edit().putBoolean(KEY_PAIRING_INVALID, value).commit() }
    /**
     * 落「配对已失效」标记（持久化，跨重启有效）。**不清令牌、不清其它本机数据。**
     * 没有凭据就谈不上失效（未配对与已失效必须可区分），此时返回 false。
     */
    fun markPairingInvalid(): Boolean {
        if (token.isEmpty()) return false
        if (!pairingInvalid) {
            pairingInvalid = true
            persistPairingInvalid(true)
        }
        return true
    }
    /** 清除失效标记：重新配对成功、凭据被网关重新接受（真实回执）或用户撤销配对时调用。 */
    fun clearPairingInvalid() {
        if (!pairingInvalid) return
        pairingInvalid = false
        persistPairingInvalid(false)
    }
    private fun storeProgress(p: Progress?) {
        progress = p
        model.prefs.edit().putString("desktopProgress", if (p == null) "" else JSONObject().put("state", p.state).put("step", p.step ?: JSONObject.NULL).put("total", p.total ?: JSONObject.NULL).put("percent", p.percent ?: JSONObject.NULL).toString()).apply()
    }
    /**
     * 统一失败口径。`deviceCredentialSent` 决定这次 401 算不算本机凭据的判决：
     * 只有真的带着设备令牌被拒，才落「配对已失效」标记；探测（不带凭据）与配对码兑换
     * （带的是配对码）被 401 拒绝，都不代表本机令牌失效，既不标记也不动令牌。
     *
     * `path` 只进契约 metadata（结构化，不带文案）；文案仍由 [failureMessage] 负责。
     */
    private fun fail(r: Http.Reply, what: String, deviceCredentialSent: Boolean, path: String) {
        lastContractError = ErrorContract.classifyHttp(
            status = r.status,
            transport = r.transportError,
            deviceCredentialSent = deviceCredentialSent,
            jsonCode = r.json?.optString("code", "").orEmpty(),
            retryAfterSeconds = r.retryAfterSeconds,
            path = path,
        )
        if (r.status == 401 && !deviceCredentialSent) {
            lastFailKind = "unauthorized_without_credential"
            notice = "桌面网关以 HTTP 401 拒绝了本次$what（该请求未带设备令牌）；这不代表本机配对凭据已失效，令牌原样保留，请核对后重试。"
            return
        }
        lastFailKind = kindOf(r.status, r.transportError)
        notice = failureMessage(r.status, r.transportError, what, origin)
        if (deviceCredentialSent && isCredentialFailure(r.status, r.json) && markPairingInvalid()) {
            notice += "本机令牌原样保留，重新配对时才会被新令牌替换。"
            model.rpc.reset("配对已失效，RPC 通道随之关闭；旧令牌仍保留在本机，重新配对时才会被替换。官网云端登录未被退出。")
        }
    }
    suspend fun probe(): Boolean {
        busy = true; notice = ""
        val r = withContext(Dispatchers.IO) { Http.call("$origin/phone", method = "GET", timeoutMs = 4000) }
        busy = false
        return if (r.status == 200) { lastFailKind = ""; lastContractError = null; notice = "已连上桌面配对页，可以输入配对码。"; true } else { fail(r, "连接", deviceCredentialSent = false, path = "/phone"); false }
    }
    suspend fun redeem(code: String): Boolean {
        busy = true; notice = "正在联系桌面…"
        val r = withContext(Dispatchers.IO) { Http.call("$origin/api/phone/redeem", bearer = code) }
        busy = false
        val t = r.json?.optString("token", "") ?: ""
        return if (r.status == 200 && t.isNotEmpty()) {
            // 重新配对成功：新令牌落盘，失效标记必须一并清除（否则界面会继续谎称「配对已失效」）。
            setToken(t); clearPairingInvalid(); lastSync = 0; storeProgress(null); lastContractError = null
            model.rpc.reset("已重新配对，等待下次连接时建立通道。"); refresh(); true
        } else { fail(r, "配对", deviceCredentialSent = false, path = "/api/phone/redeem"); false }
    }
    suspend fun refresh(): Boolean {
        if (!credentialPresent) { lastContractError = ErrorContract.notPaired(); notice = "尚未配对。"; return false }
        busy = true
        val r = withContext(Dispatchers.IO) { Http.call("$origin/api/phone/progress", bearer = token) }
        busy = false
        if (r.status != 200 || r.json == null) { fail(r, "读取进度", deviceCredentialSent = true, path = "/api/phone/progress"); return false }
        val p = r.json!!.optJSONObject("progress")
        // 网关没给 state 时不得编造运行态：不可得就写未知，由 progressText() 如实呈现。
        storeProgress(if (p == null) null else Progress(if (p.isNull("state") || p.optString("state", "").isBlank()) "未知（网关未返回状态）" else p.optString("state"), if (p.isNull("step")) null else p.optInt("step"), if (p.isNull("total")) null else p.optInt("total"), if (p.isNull("percent")) null else p.optInt("percent")))
        lastSync = now(); model.prefs.edit().putLong("desktopSync", lastSync).apply(); notice = ""; lastFailKind = ""; lastContractError = null
        // 凭据真的被网关接受了：失效标记必须跟着真实回执清掉，否则界面会继续谎称「配对已失效」。
        clearPairingInvalid()
        return true
    }
    suspend fun revoke(): Boolean {
        busy = true
        val r = withContext(Dispatchers.IO) { Http.call("$origin/api/phone/revoke", bearer = token) }
        busy = false
        val ok = r.status == 200 && r.json?.optBoolean("revoked", false) == true
        if (ok) {
            // 用户显式撤销：凭据由用户亲手撤掉，失效标记一并清除（回到「未配对」而不是「已失效」）。
            setToken(""); clearPairingInvalid(); storeProgress(null); lastContractError = null; notice = "本机配对已撤销；官网登录不受影响。"
            model.rpc.reset("配对已撤销，RPC 通道随之关闭。")
        } else fail(r, "撤销", deviceCredentialSent = token.isNotEmpty(), path = "/api/phone/revoke")
        return ok
    }
    fun progressText(): String {
        val p = progress ?: return "尚未收到任务进度"
        var s = p.state
        if (p.step != null) s += " · 步骤 ${p.step}/${p.total ?: "—"}"
        if (p.percent != null) s += " · ${p.percent}%"
        return s
    }
}

/**
 * Retired device-code activation record, kept read-only for migration.
 *
 * The device-code flow is gone: nothing here can request a device code, poll for
 * approval, or mint/refresh an activation token, and no UI path sends the user
 * to the website to approve a device. Entitlement and online state come from
 * [AccountSessionManager] only. What remains is reading the local record and
 * clearing it once an in-app login succeeds.
 */
@Deprecated("设备码激活已退役；仅保留读取与清除旧激活记录的路径。")
class OfficialAccount(
    private val vault: PrivateStore,
    private val cloudStatus: kotlinx.coroutines.flow.StateFlow<CloudStatus>? = null,
) {
    companion object {
        val SITE: String = run {
            val uri = URI(BuildConfig.SITE_BASE_URL.trim())
            val local = "http" == uri.scheme && "127.0.0.1" == uri.host
            require(("https" == uri.scheme || local) && uri.host != null && uri.userInfo == null && uri.query == null && uri.fragment == null) { "Invalid MARGUERITE_SITE_BASE_URL" }
            uri.scheme + "://" + uri.rawAuthority
        }
    }
    var session by mutableStateOf(load()); private set
    /** 本机是否还留着旧激活令牌；只驱动只读迁移卡，不代表任何在线或已授权状态。 */
    val hasLegacyAccess: Boolean get() = session.has("access")
    /**
     * Compatibility projection for old status chips/source lines. It must not
     * claim that a legacy activation token is a mobile mt session or that an
     * unreachable cloud is currently authorized.
     */
    @get:androidx.compose.runtime.Composable
    val hasAccess: Boolean
        get() = cloudStatus?.collectAsState()?.value?.phase == CloudPhase.ONLINE
    private fun load(): JSONObject = try { JSONObject(vault.read("account").ifEmpty { "{}" }) } catch (e: Exception) { JSONObject() }
    private fun store(next: JSONObject) { session = next; vault.write("account", if (next.length() == 0) "" else next.toString()) }
    /**
     * 清除旧激活记录（access / device_code / user_code / site / deadline）。
     * 只删除 account 这一条密封记录；mt 会话、桌面配对凭据与本地业务数据都不受影响。
     */
    fun forget() { store(JSONObject()) }
}
