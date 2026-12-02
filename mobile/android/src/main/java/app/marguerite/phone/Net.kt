package app.marguerite.phone

import android.content.Context
import android.content.SharedPreferences
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import androidx.compose.runtime.getValue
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

/** AES-GCM sealed values under AndroidKeyStore (same scheme as the previous Java shell). */
class PrivateStore(context: Context) {
    private val prefs = context.getSharedPreferences("sealed", Context.MODE_PRIVATE)
    private fun key(): SecretKey {
        val keys = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
        val alias = "phone.workspace.v1"
        if (keys.containsAlias(alias)) return keys.getKey(alias, null) as SecretKey
        val gen = KeyGenerator.getInstance("AES", "AndroidKeyStore")
        gen.init(KeyGenParameterSpec.Builder(alias, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT).setBlockModes("GCM").setEncryptionPaddings("NoPadding").build())
        return gen.generateKey()
    }
    fun read(name: String): String {
        val value = prefs.getString(name, null) ?: return ""
        val parts = value.split(":", limit = 2)
        if (parts.size != 2) return ""
        val cipher = Cipher.getInstance("AES/GCM/NoPadding")
        cipher.init(Cipher.DECRYPT_MODE, key(), GCMParameterSpec(128, Base64.decode(parts[0], Base64.NO_WRAP)))
        cipher.updateAAD(name.toByteArray(Charsets.UTF_8))
        return String(cipher.doFinal(Base64.decode(parts[1], Base64.NO_WRAP)), Charsets.UTF_8)
    }
    fun write(name: String, value: String) {
        val edit = prefs.edit()
        if (value.isEmpty()) edit.remove(name) else {
            val cipher = Cipher.getInstance("AES/GCM/NoPadding")
            cipher.init(Cipher.ENCRYPT_MODE, key())
            cipher.updateAAD(name.toByteArray(Charsets.UTF_8))
            edit.putString(name, Base64.encodeToString(cipher.iv, Base64.NO_WRAP) + ":" + Base64.encodeToString(cipher.doFinal(value.toByteArray(Charsets.UTF_8)), Base64.NO_WRAP))
        }
        edit.commit()
    }
}

object Http {
    data class Reply(val status: Int, val json: JSONObject?)
    fun call(url: String, method: String = "POST", bearer: String = "", body: JSONObject? = null, timeoutMs: Int = 6000): Reply {
        var conn: HttpURLConnection? = null
        return try {
            conn = URL(url).openConnection() as HttpURLConnection
            conn.instanceFollowRedirects = false
            conn.connectTimeout = timeoutMs
            conn.readTimeout = timeoutMs
            conn.useCaches = false
            if (bearer.isNotEmpty()) conn.setRequestProperty("Authorization", "Bearer $bearer")
            if (body != null) {
                conn.requestMethod = "POST"
                conn.doOutput = true
                conn.setRequestProperty("Content-Type", "application/json")
                conn.outputStream.use { it.write(body.toString().toByteArray(Charsets.UTF_8)) }
            } else if (method == "POST") conn.requestMethod = "POST"
            val code = conn.responseCode
            val stream = if (code in 200..299) conn.inputStream else conn.errorStream
            val text = stream?.use { s ->
                val buf = java.io.ByteArrayOutputStream(); val tmp = ByteArray(4096)
                while (true) { val n = s.read(tmp); if (n < 0) break; if (buf.size() + n > 4 * 1024 * 1024) break; buf.write(tmp, 0, n) }
                buf.toString("UTF-8")
            } ?: ""
            val json = if (text.trim().startsWith("{")) try { JSONObject(text) } catch (e: Exception) { null } else null
            Reply(code, json)
        } catch (e: Exception) { Reply(0, null) } finally { conn?.disconnect() }
    }
}

/** Desktop gateway (Marguerite core) link over USB port-forward (adb reverse tcp:18790 tcp:18790). */
class DesktopLink(private val model: AppModel) {
    companion object { const val DEFAULT_ORIGIN = "http://127.0.0.1:18790" }
    data class Progress(val state: String, val step: Int?, val total: Int?, val percent: Int?)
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
    private fun fail(status: Int, what: String) {
        if (status == 401) { setToken(""); storeProgress(null); notice = "授权已失效，请在桌面工作台重新签发配对码。" }
        else notice = if (status == 0) "未能连上桌面网关（$origin）。请确认桌面端已启动，并用 USB 做了端口转发。" else "$what 失败（HTTP $status）"
    }
    suspend fun probe(): Boolean {
        busy = true; notice = ""
        val r = withContext(Dispatchers.IO) { Http.call("$origin/phone", method = "GET", timeoutMs = 4000) }
        busy = false
        return if (r.status == 200) { notice = "已连上桌面配对页，可以输入配对码。"; true } else { fail(r.status, "连接"); false }
    }
    suspend fun redeem(code: String): Boolean {
        busy = true; notice = "正在联系桌面…"
        val r = withContext(Dispatchers.IO) { Http.call("$origin/api/phone/redeem", bearer = code) }
        busy = false
        val t = r.json?.optString("token", "") ?: ""
        return if (r.status == 200 && t.isNotEmpty()) { setToken(t); lastSync = 0; storeProgress(null); refresh(); true } else { fail(r.status, "配对"); false }
    }
    suspend fun refresh(): Boolean {
        if (!paired) { notice = "尚未配对。"; return false }
        busy = true
        val r = withContext(Dispatchers.IO) { Http.call("$origin/api/phone/progress", bearer = token) }
        busy = false
        if (r.status != 200 || r.json == null) { fail(r.status, "读取进度"); return false }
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
        if (ok) { setToken(""); storeProgress(null); notice = "本机配对已撤销。" } else fail(r.status, "撤销")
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
class OfficialAccount(private val vault: PrivateStore) {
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
    val hasAccess: Boolean get() = session.has("access")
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
        if (!authorized || hasAccess) return false
        if (now() >= deadline) { forget(); message = "设备码已过期，请重新申请。"; return false }
        busy = true
        val r = withContext(Dispatchers.IO) { Http.call("$SITE/api/license/device/poll", body = JSONObject().put("device_code", session.getString("device_code"))) }
        busy = false
        val token = r.json?.optString("access_token", "") ?: ""
        if (r.status != 200 || token.isEmpty()) { message = denied(r.status, "poll"); return false }
        store(JSONObject().put("site", SITE).put("access", token)); return refresh()
    }
    suspend fun refresh(): Boolean {
        if (!authorized || !hasAccess) return false
        busy = true
        val r = withContext(Dispatchers.IO) { Http.call("$SITE/api/license/entitlement", method = "GET", bearer = session.getString("access")) }
        busy = false
        val rights = r.json?.optJSONObject("entitlement")
        if (r.status != 200 || rights == null) { message = denied(r.status, "entitlement"); return false }
        if (rights.optLong("exp", 0) <= now() / 1000) { forget(); message = "官网权益已过期，请重新申请。"; return false }
        val feats = rights.optJSONArray("features")
        val text = StringBuilder("本次查询 · " + rights.optString("tier", "—"))
        feats?.let { for (i in 0 until it.length()) text.append('\n').append(it.optString(i)) }
        message = text.toString(); return true
    }
    private fun denied(status: Int, op: String): String = when {
        status == 0 -> "未能读取官网响应，请核对网址和网络后重试。"
        op == "poll" && status == 400 -> "官网尚未批准此设备，请在账户中心核对设备码后批准，再回来领取权益。"
        status == 401 || status == 403 || status == 404 || status == 409 || status == 410 -> "授权不可用（HTTP $status），请在官网核对设备、档位和名额后重新申请。"
        else -> "官网请求失败（HTTP $status），可稍后重试。"
    }
}
