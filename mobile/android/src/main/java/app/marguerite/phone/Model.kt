package app.marguerite.phone

import android.content.SharedPreferences
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import org.json.JSONArray
import org.json.JSONObject
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.util.UUID

fun now(): Long = System.currentTimeMillis()
fun newId(): String = UUID.randomUUID().toString().replace("-", "").substring(0, 10)
fun fmtTime(ms: Long, pattern: String = "MM月dd日 HH:mm"): String =
    if (ms <= 0) "" else DateTimeFormatter.ofPattern(pattern).format(Instant.ofEpochMilli(ms).atZone(ZoneId.systemDefault()))
fun fmtDate(ms: Long): String = fmtTime(ms, "yyyy年MM月dd日")

object Status {
    const val TODO = "待办"; const val DOING = "进行中"; const val DONE = "已完成"; const val BLOCKED = "阻塞"
    val all = listOf(TODO, DOING, BLOCKED, DONE)
}
object Trust {
    const val HIGH = "已核验"; const val MID = "可信"; const val LOW = "存疑"; const val CHECK = "待核验"
    val all = listOf(CHECK, HIGH, MID, LOW)
}
val EvidenceKinds = listOf("论文", "文档", "网页", "代码", "数据", "笔记")
val MemoryTags = listOf("事实", "偏好", "承诺", "灵感", "情绪")
val Purposes = listOf("项目助理", "生活助理", "研究调研", "日程与提醒", "文件与成果")

data class Step(val text: String, val done: Boolean)
data class Task(
    val id: String, val title: String, val project: String, val status: String, val due: Long,
    val steps: List<Step>, val note: String, val created: Long, val reminded: Boolean = false
) {
    val progress: Float get() = if (steps.isEmpty()) (if (status == Status.DONE) 1f else 0f) else steps.count { it.done }.toFloat() / steps.size
    fun toJson(): JSONObject = JSONObject().put("id", id).put("title", title).put("project", project).put("status", status).put("due", due)
        .put("steps", JSONArray().also { a -> steps.forEach { a.put(JSONObject().put("text", it.text).put("done", it.done)) } })
        .put("note", note).put("created", created).put("reminded", reminded)
    companion object {
        fun fromJson(o: JSONObject): Task {
            val steps = ArrayList<Step>()
            o.optJSONArray("steps")?.let { a -> for (i in 0 until a.length()) { val s = a.getJSONObject(i); steps.add(Step(s.getString("text"), s.optBoolean("done"))) } }
            return Task(o.getString("id"), o.getString("title"), o.optString("project"), o.optString("status", Status.TODO),
                o.optLong("due"), steps, o.optString("note"), o.optLong("created"), o.optBoolean("reminded"))
        }
    }
}
data class Evidence(val id: String, val title: String, val url: String, val kind: String, val trust: String, val note: String, val created: Long) {
    fun toJson(): JSONObject = JSONObject().put("id", id).put("title", title).put("url", url).put("kind", kind).put("trust", trust).put("note", note).put("created", created)
    companion object { fun fromJson(o: JSONObject) = Evidence(o.getString("id"), o.getString("title"), o.optString("url"), o.optString("kind", "网页"), o.optString("trust", Trust.CHECK), o.optString("note"), o.optLong("created")) }
}
data class MemoryItem(val id: String, val text: String, val tag: String, val pinned: Boolean, val created: Long) {
    fun toJson(): JSONObject = JSONObject().put("id", id).put("text", text).put("tag", tag).put("pinned", pinned).put("created", created)
    companion object { fun fromJson(o: JSONObject) = MemoryItem(o.getString("id"), o.getString("text"), o.optString("tag", "事实"), o.optBoolean("pinned"), o.optLong("created")) }
}
data class Message(val role: String, val text: String, val time: Long, val meta: String = "", val refId: String = "")
data class Session(val id: String, val title: String, val updated: Long, val messages: List<Message>) {
    fun toJson(): JSONObject = JSONObject().put("id", id).put("title", title).put("updated", updated)
        .put("messages", JSONArray().also { a -> messages.forEach { a.put(JSONObject().put("role", it.role).put("text", it.text).put("time", it.time).put("meta", it.meta).put("refId", it.refId)) } })
    companion object {
        fun fromJson(o: JSONObject): Session {
            val ms = ArrayList<Message>()
            o.optJSONArray("messages")?.let { a -> for (i in 0 until a.length()) { val m = a.getJSONObject(i); ms.add(Message(m.getString("role"), m.getString("text"), m.optLong("time"), m.optString("meta"), m.optString("refId"))) } }
            return Session(o.getString("id"), o.getString("title"), o.optLong("updated"), ms)
        }
    }
}
data class Skill(val key: String, val name: String, val group: String, val desc: String)
data class McpServer(val name: String, val url: String, val transport: String, val enabled: Boolean)
data class Artifact(val name: String, val size: Long, val time: Long, val path: String)
data class Member(val name: String, val role: String, val email: String)

val BuiltInSkills = listOf(
    Skill("research", "深度研究", "研究", "多源检索、证据归并与结论草稿"),
    Skill("evidence", "证据链", "研究", "为每条结论附来源、快照与引用"),
    Skill("paper", "论文精读", "研究", "arXiv / PubMed 一手资料与撤稿检查"),
    Skill("code", "代码智能体", "编程", "仓库勘察、实现、测试与修复闭环"),
    Skill("review", "代码评审", "编程", "按风险分级输出评审意见"),
    Skill("sql", "数据与 SQL", "编程", "查询优化、范式分解与并发控制"),
    Skill("docx", "Word / PPT", "办公", "大纲、改写、排版与二次加工"),
    Skill("xlsx", "表格", "办公", "公式、审计与可视化"),
    Skill("memory", "分层记忆", "工作台", "工作 / 会话 / 长期三层记忆"),
    Skill("cron", "定时任务", "工作台", "按计划运行并在手机查看进度"),
    Skill("browser", "浏览器操控", "工具", "受监管的网页操作与截图"),
    Skill("shell", "终端", "工具", "命令执行、回执与审批"),
    Skill("video", "视频洞察", "创作", "视频转写、切片与脚本"),
    Skill("design", "设计稿", "创作", "品牌约束下的界面与视觉稿"),
    Skill("calendar", "日程", "生活", "读取日历、生成提醒与交接"),
    Skill("handoff", "跨端交接", "生活", "手机记录 → 桌面执行")
)

class AppModel(val prefs: SharedPreferences, val vault: PrivateStore) {
    var onboarded by mutableStateOf(prefs.getBoolean("onboarded", false)); private set
    var userName by mutableStateOf(prefs.getString("userName", "") ?: ""); private set
    var assistantName by mutableStateOf(prefs.getString("assistantName", "玛格丽特") ?: "玛格丽特"); private set
    var purposes by mutableStateOf((prefs.getStringSet("purposes", emptySet()) ?: emptySet()).toSet()); private set
    var theme by mutableStateOf(prefs.getString("theme", "system") ?: "system"); private set
    var notifications by mutableStateOf(prefs.getBoolean("notifications", true)); private set
    var tasks by mutableStateOf(load("tasks") { Task.fromJson(it) }); private set
    var evidence by mutableStateOf(load("evidence") { Evidence.fromJson(it) }); private set
    var memories by mutableStateOf(load("memories") { MemoryItem.fromJson(it) }); private set
    var sessions by mutableStateOf(load("sessions") { Session.fromJson(it) }); private set
    var enabledSkills by mutableStateOf((prefs.getStringSet("skills", null) ?: BuiltInSkills.map { it.key }.toSet()).toSet()); private set
    var mcpServers by mutableStateOf(loadMcp()); private set
    var members by mutableStateOf(load("members") { it }.map { Member(it.getString("name"), it.getString("role"), it.getString("email")) }); private set
    var moodLog by mutableStateOf(load("mood") { it }.map { it.getString("mood") + "|" + it.optLong("time") }); private set

    val desktop = DesktopLink(this)
    val account = OfficialAccount(vault)

    private fun <T> load(key: String, map: (JSONObject) -> T): List<T> {
        val raw = prefs.getString(key, null) ?: return emptyList()
        return try { val a = JSONArray(raw); (0 until a.length()).map { map(a.getJSONObject(it)) } } catch (e: Exception) { emptyList() }
    }
    private fun save(key: String, items: List<JSONObject>) { prefs.edit().putString(key, JSONArray(items).toString()).apply() }
    private fun loadMcp(): List<McpServer> = load("mcp") { it }.map { McpServer(it.getString("name"), it.optString("url"), it.optString("transport", "HTTP"), it.optBoolean("enabled", true)) }

    fun completeOnboarding(user: String, assistant: String, chosen: Set<String>) {
        onboarded = true; userName = user.trim(); assistantName = assistant.trim().ifEmpty { "玛格丽特" }; purposes = chosen
        prefs.edit().putBoolean("onboarded", true).putString("userName", userName).putString("assistantName", assistantName).putStringSet("purposes", purposes).apply()
    }
    fun rename(user: String, assistant: String) {
        userName = user.trim(); assistantName = assistant.trim().ifEmpty { "玛格丽特" }
        prefs.edit().putString("userName", userName).putString("assistantName", assistantName).apply()
    }
    fun applyTheme(v: String) { theme = v; prefs.edit().putString("theme", v).apply() }
    fun applyNotifications(v: Boolean) { notifications = v; prefs.edit().putBoolean("notifications", v).apply() }

    fun addTask(t: Task) { tasks = listOf(t) + tasks; save("tasks", tasks.map { it.toJson() }) }
    fun updateTask(t: Task) { tasks = tasks.map { if (it.id == t.id) t else it }; save("tasks", tasks.map { it.toJson() }) }
    fun removeTask(id: String) { tasks = tasks.filter { it.id != id }; save("tasks", tasks.map { it.toJson() }) }
    fun addEvidence(e: Evidence) { evidence = listOf(e) + evidence; save("evidence", evidence.map { it.toJson() }) }
    fun updateEvidence(e: Evidence) { evidence = evidence.map { if (it.id == e.id) e else it }; save("evidence", evidence.map { it.toJson() }) }
    fun removeEvidence(id: String) { evidence = evidence.filter { it.id != id }; save("evidence", evidence.map { it.toJson() }) }
    fun addMemory(text: String, tag: String, pinned: Boolean = false) { memories = listOf(MemoryItem(newId(), text.trim(), tag, pinned, now())) + memories; save("memories", memories.map { it.toJson() }) }
    fun updateMemory(m: MemoryItem) { memories = memories.map { if (it.id == m.id) m else it }; save("memories", memories.map { it.toJson() }) }
    fun removeMemory(id: String) { memories = memories.filter { it.id != id }; save("memories", memories.map { it.toJson() }) }
    fun addMood(mood: String) { moodLog = listOf(mood + "|" + now()) + moodLog; save("mood", moodLog.map { JSONObject().put("mood", it.substringBefore('|')).put("time", it.substringAfter('|').toLong()) }) }
    fun setSkills(keys: Set<String>) { enabledSkills = keys; prefs.edit().putStringSet("skills", keys).apply() }
    fun setMcp(list: List<McpServer>) { mcpServers = list; save("mcp", list.map { JSONObject().put("name", it.name).put("url", it.url).put("transport", it.transport).put("enabled", it.enabled) }) }
    fun saveMembers(list: List<Member>) { members = list; save("members", list.map { JSONObject().put("name", it.name).put("role", it.role).put("email", it.email) }) }

    fun currentSession(): Session = sessions.firstOrNull() ?: Session(newId(), "与 $assistantName 的对话", now(), emptyList()).also { sessions = listOf(it); save("sessions", sessions.map { it.toJson() }) }
    fun appendMessage(sessionId: String, m: Message) {
        sessions = sessions.map { if (it.id == sessionId) it.copy(messages = it.messages + m, updated = now()) else it }.sortedByDescending { it.updated }
        save("sessions", sessions.map { it.toJson() })
    }
    fun newSession(title: String): Session { val s = Session(newId(), title, now(), emptyList()); sessions = listOf(s) + sessions; save("sessions", sessions.map { it.toJson() }); return s }
    fun renameSession(id: String, title: String) { sessions = sessions.map { if (it.id == id) it.copy(title = title) else it }; save("sessions", sessions.map { it.toJson() }) }
    fun removeSession(id: String) { sessions = sessions.filter { it.id != id }; save("sessions", sessions.map { it.toJson() }) }

    fun greeting(): String {
        val h = Instant.ofEpochMilli(now()).atZone(ZoneId.systemDefault()).hour
        return when { h < 5 -> "夜深了"; h < 11 -> "早上好"; h < 14 -> "中午好"; h < 18 -> "下午好"; else -> "晚上好" }
    }
}
