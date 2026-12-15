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
    enum class TransportError { TIMEOUT, NETWORK, TLS, BAD_URL, DNS }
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

        internal fun failureMessage(
            status: Int,
            transport: Http.TransportError?,
            what: String,
            origin: String,
        ): String = when {
            status == 0 && transport == Http.TransportError.TIMEOUT ->
                "连接桌面网关超时；请确认桌面端正在运行、USB 端口转发正常后重试。"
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
    }

    var origin: String = model.prefs.getString("desktopOrigin", DEFAULT_ORIGIN) ?: DEFAULT_ORIGIN; private set
    var token: String = model.vault.read("desktopToken"); private set
    var progress by mutableStateOf(loadProgress()); private set
    var lastSync by mutableStateOf(model.prefs.getLong("desktopSync", 0L)); private set
    var busy by mutableStateOf(false); private set
    var notice by mutableStateOf("")
    val paired: Boolean get() = token.isNotEmpty()

    private fun loadProgress(): Progress? {
        val raw = model.prefs.getString("desktopProgress", "") ?: ""
        if (raw.isEmpty()) return null
        return try { val o = JSONObject(raw); Progress(o.getString("state"), if (o.isNull("step")) null else o.getInt("step"), if (o.isNull("total")) null else o.getInt("total"), if (o.isNull("percent")) null else o.getInt("percent")) } catch (e: Exception) { null }
    }
    private fun setToken(v: String) { token = v; model.vault.write("desktopToken", v) }
    private fun storeProgress(p: Progress?) {
        progress = p
        model.prefs.edit().putString("desktopProgress", if (p == null) "" else JSONObject().put("state", p.state).put("step", p.step ?: JSONObject.NULL).put("total", p.total ?: JSONObject.NULL).put("percent", p.percent ?: JSONObject.NULL).toString()).apply()
    }
    private fun fail(status: Int, what: String, transport: Http.TransportError? = null) {
        if (status == 401) {
            setToken("")
            storeProgress(null)
            notice = failureMessage(status, transport, what, origin)
            model.rpc.reset("配对已失效，RPC 通道随之关闭；官网云端登录未被退出。")
        } else {
            notice = failureMessage(status, transport, what, origin)
        }
    }
    suspend fun probe(): Boolean {
        busy = true; notice = ""
        val r = withContext(Dispatchers.IO) { Http.call("$origin/phone", method = "GET", timeoutMs = 4000) }
        busy = false
        return if (r.status == 200) { notice = "已连上桌面配对页，可以输入配对码。"; true } else { fail(r.status, "连接", r.transportError); false }
    }
    suspend fun redeem(code: String): Boolean {
        busy = true; notice = "正在联系桌面…"
        val r = withContext(Dispatchers.IO) { Http.call("$origin/api/phone/redeem", bearer = code) }
        busy = false
        val t = r.json?.optString("token", "") ?: ""
        return if (r.status == 200 && t.isNotEmpty()) { setToken(t); lastSync = 0; storeProgress(null); model.rpc.reset("已重新配对，等待下次连接时建立通道。"); refresh(); true } else { fail(r.status, "配对", r.transportError); false }
    }
    suspend fun refresh(): Boolean {
        if (!paired) { notice = "尚未配对。"; return false }
        busy = true
        val r = withContext(Dispatchers.IO) { Http.call("$origin/api/phone/progress", bearer = token) }
        busy = false
        if (r.status != 200 || r.json == null) { fail(r.status, "读取进度", r.transportError); return false }
        val p = r.json!!.optJSONObject("progress")
        storeProgress(if (p == null) null else Progress(p.optString("state", "运行中"), if (p.isNull("step")) null else p.optInt("step"), if (p.isNull("total")) null else p.optInt("total"), if (p.isNull("percent")) null else p.optInt("percent")))
        lastSync = now(); model.prefs.edit().putLong("desktopSync", lastSync).apply(); notice = ""
        return true
    }
    suspend fun revoke(): Boolean {
        busy = true
        val r = withContext(Dispatchers.IO) { Http.call("$origin/api/phone/revoke", bearer = token) }
        busy = false
        val ok = r.status == 200 && r.json?.optBoolean("revoked", false) == true
        if (ok) { setToken(""); storeProgress(null); notice = "本机配对已撤销；官网登录不受影响。"; model.rpc.reset("配对已撤销，RPC 通道随之关闭。") } else fail(r.status, "撤销", r.transportError)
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

/** Official-site device license (device-code flow). Tokens are only ever sent to the pinned origin. */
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
    var busy by mutableStateOf(false); private set
    var message by mutableStateOf("")
    val authorized: Boolean get() = session.optString("site", "") == SITE
    /** Legacy activation token, retained only for the device-code migration card. */
    val hasLegacyAccess: Boolean get() = session.has("access")
    /**
     * Compatibility projection for old status chips/source lines. It must not
     * claim that a legacy activation token is a mobile mt session or that an
     * unreachable cloud is currently authorized.
     */
    @get:androidx.compose.runtime.Composable
    val hasAccess: Boolean
        get() = cloudStatus?.collectAsState()?.value?.phase == CloudPhase.ONLINE
    val userCode: String get() = session.optString("user_code", "")
    val deadline: Long get() = session.optLong("deadline", 0L)
    private fun load(): JSONObject = try { JSONObject(vault.read("account").ifEmpty { "{}" }) } catch (e: Exception) { JSONObject() }
    private fun store(next: JSONObject) { session = next; vault.write("account", if (next.length() == 0) "" else next.toString()) }
    fun forget() { store(JSONObject()); message = "本机授权信息已清除。" }
    suspend fun start(): Boolean {
        busy = true; message = "正在联系官网…"
        val r = withContext(Dispatchers.IO) { Http.call("$SITE/api/license/device/start", body = JSONObject().put("client_name", "Marguerite Android")) }
        busy = false
        val data = r.json
        if (r.status != 200 || data == null || !data.has("device_code") || !data.has("user_code") || !data.has("expires_in")) { message = denied(r.status, "start"); return false }
        store(JSONObject().put("site", SITE).put("device_code", data.getString("device_code")).put("user_code", data.getString("user_code")).put("deadline", now() + 1000L * data.getInt("expires_in")))
        message = "请到官网登录，核对设备码后批准此设备。"
        return true
    }
    suspend fun poll(): Boolean {
        if (!authorized || hasLegacyAccess) return false
        if (now() >= deadline) { forget(); message = "设备码已过期，请重新申请。"; return false }
        busy = true
        val r = withContext(Dispatchers.IO) { Http.call("$SITE/api/license/device/poll", body = JSONObject().put("device_code", session.getString("device_code"))) }
        busy = false
        val token = r.json?.optString("access_token", "") ?: ""
        if (r.status != 200 || token.isEmpty()) { message = denied(r.status, "poll"); return false }
        store(JSONObject().put("site", SITE).put("access", token)); return refresh()
    }
    suspend fun refresh(): Boolean {
        if (!authorized || !hasLegacyAccess) return false
        busy = true
        val r = withContext(Dispatchers.IO) { Http.call("$SITE/api/license/entitlement", method = "GET", bearer = session.getString("access")) }
        busy = false
        val rights = r.json?.optJSONObject("entitlement")
        if (r.status != 200 || rights == null) { message = denied(r.status, "entitlement"); return false }
        if (rights.optLong("exp", 0) > 0 && rights.optLong("exp", 0) <= now() / 1000) {
            forget(); message = "官网权益已过期，请重新申请。"; return false
        }
        val text = StringBuilder()
        val membership = r.json?.optJSONObject("membership")
        val orgs = membership?.optJSONArray("orgs")
        if (orgs != null && orgs.length() > 0) {
            for (i in 0 until orgs.length()) {
                val org = orgs.optJSONObject(i) ?: continue
                if (text.isNotEmpty()) text.append("\n\n")
                text.append(org.optString("tier_name", org.optString("tier_id", "会员")))
                val plan = org.optString("plan_code", "")
                if (plan.isNotBlank()) text.append(" · ").append(plan)
                val grants = org.optJSONArray("grants")
                var latestEnd = 0L
                if (grants != null) {
                    for (j in 0 until grants.length()) {
                        val grant = grants.optJSONObject(j) ?: continue
                        latestEnd = maxOf(latestEnd, grant.optLong("ends_at_ms", 0L))
                    }
                }
                if (latestEnd > 0) text.append("\n赠送/试用到期：").append(java.text.SimpleDateFormat("yyyy-MM-dd HH:mm", java.util.Locale.CHINA).format(java.util.Date(latestEnd)))
                val features = org.optJSONArray("features")
                if (features != null && features.length() > 0) {
                    text.append("\n能力：")
                    for (j in 0 until features.length()) text.append(if (j == 0) "" else "、").append(features.optString(j))
                }
            }
        } else {
            text.append("本次查询 · ").append(rights.optString("tier", "—"))
            val feats = rights.optJSONArray("features")
            feats?.let { for (i in 0 until it.length()) text.append('\n').append(it.optString(i)) }
        }
        message = text.toString(); return true
    }
    private fun denied(status: Int, op: String): String = when {
        status == 0 -> "未能读取官网响应，请核对网址和网络后重试。"
        op == "poll" && status == 400 -> "官网尚未批准此设备，请在账户中心核对设备码后批准，再回来领取权益。"
        status == 401 || status == 403 || status == 404 || status == 409 || status == 410 -> "授权不可用（HTTP $status），请在官网核对设备、档位和名额后重新申请。"
        else -> "官网请求失败（HTTP $status），可稍后重试。"
    }
}
