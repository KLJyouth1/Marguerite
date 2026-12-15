package app.marguerite.phone

import android.content.SharedPreferences
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import app.marguerite.phone.ui.WorkMode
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
data class Message(
    val role: String,
    val text: String,
    val time: Long,
    val meta: String = "",
    val refId: String = "",
    /** Explicit provenance for assistant replies; blank on legacy/user messages. */
    val sourceKey: String = "",
    val sourceModelId: String = "",
)
data class Session(
    val id: String,
    val title: String,
    val updated: Long,
    val messages: List<Message>,
    /** Model chosen for this conversation; old sessions default to on-device rules. */
    val modelSelection: ModelSelection = ModelSelection(),
) {
    fun toJson(): JSONObject = JSONObject().put("id", id).put("title", title).put("updated", updated)
        .put("model", modelSelection.toJson())
        .put("messages", JSONArray().also { a ->
            messages.forEach { m ->
                a.put(JSONObject().put("role", m.role).put("text", m.text).put("time", m.time)
                    .put("meta", m.meta).put("refId", m.refId)
                    .put("source_key", m.sourceKey).put("source_model_id", m.sourceModelId))
            }
        })
    companion object {
        fun fromJson(o: JSONObject): Session {
            val ms = ArrayList<Message>()
            o.optJSONArray("messages")?.let { a ->
                for (i in 0 until a.length()) {
                    val m = a.getJSONObject(i)
                    ms.add(Message(
                        m.getString("role"), m.getString("text"), m.optLong("time"),
                        m.optString("meta"), m.optString("refId"),
                        m.optString("source_key"), m.optString("source_model_id"),
                    ))
                }
            }
            return Session(
                o.getString("id"), o.getString("title"), o.optLong("updated"), ms,
                ModelSelection.fromJson(o.optJSONObject("model")),
            )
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
    /**
     * 当前工作台模式（1.4.0）。落盘键 `work_mode`，值与桌面端 workspaceMode 的 id 一致
     * （home / video / coding / office）；缺失或非法值回退 HOME，不崩、不猜。
     */
    @set:JvmName("persistWorkMode")
    var workMode by mutableStateOf(WorkMode.fromKey(prefs.getString("work_mode", null))); private set
    var notifications by mutableStateOf(prefs.getBoolean("notifications", true)); private set
    var tasks by mutableStateOf(load("tasks") { Task.fromJson(it) }); private set
    var evidence by mutableStateOf(load("evidence") { Evidence.fromJson(it) }); private set
    var memories by mutableStateOf(load("memories") { MemoryItem.fromJson(it) }); private set
    var sessions by mutableStateOf(load("sessions") { Session.fromJson(it) }); private set
    /** 置顶会话 id（会话管理用）。只影响列表排序，不改会话本身的顺序与内容。 */
    var pinnedSessions by mutableStateOf((prefs.getStringSet("pinnedSessions", emptySet()) ?: emptySet()).toSet()); private set
    var enabledSkills by mutableStateOf((prefs.getStringSet("skills", null) ?: BuiltInSkills.map { it.key }.toSet()).toSet()); private set
    var mcpServers by mutableStateOf(loadMcp()); private set
    var members by mutableStateOf(load("members") { it }.map { Member(it.getString("name"), it.getString("role"), it.getString("email")) }); private set
    var moodLog by mutableStateOf(load("mood") { it }.map { it.getString("mood") + "|" + it.optLong("time") }); private set
    /** Non-blocking local storage warning; corrupt source JSON is retained as a backup. */
    var localStorageWarning by mutableStateOf(""); private set

    val desktop = DesktopLink(this)
    val cloud = AccountSessionManager(
        vault,
        OfficialAccount.SITE,
        SharedPreferencesCloudSnapshotStore(prefs),
        SharedPreferencesPendingMutationStore(prefs),
    )
    val account = OfficialAccount(vault, cloud.status)
    val customModels = CustomModelStore(prefs, vault)
    /** /ws JSON-RPC 通道（MCP / Skills / 桌面模型对话共用）；诚实状态见 GatewayRpc.phase。 */
    val rpc = GatewayRpc(this)
    val modelRouter = ModelTurnRouter(this, rpc)

    private fun <T> load(key: String, map: (JSONObject) -> T): List<T> {
        val raw = prefs.getString(key, null) ?: return emptyList()
        return try {
            val a = JSONArray(raw)
            (0 until a.length()).mapNotNull { index ->
                try {
                    a.optJSONObject(index)?.let(map)
                } catch (e: Exception) {
                    // One malformed row must not hide every other local record.
                    localStorageWarning = "本地 $key 有一条记录无法读取，其余记录仍保留；损坏内容已备份。"
                    backupCorrupt(key, raw)
                    null
                }
            }
        } catch (e: Exception) {
            // Preserve the original JSON and never overwrite it with an empty list
            // during initialization. Later explicit user edits may replace it.
            localStorageWarning = "本地 $key 数据格式损坏，已暂停自动覆盖并保留原文；请通过备份恢复。"
            backupCorrupt(key, raw)
            emptyList()
        }
    }

    private fun backupCorrupt(key: String, raw: String) {
        try {
            val backupKey = "corrupt_backup.$key.${now()}"
            prefs.edit().putString(backupKey, raw).commit()
        } catch (e: Exception) {
            localStorageWarning += " 损坏原文备份失败，请勿清除应用数据。"
        }
    }
    private fun save(key: String, items: List<JSONObject>) { prefs.edit().putString(key, JSONArray(items).toString()).apply() }

    private fun localMutation(kind: String, localId: String) {
        cloud.recordLocalChange(kind, localId)
    }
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
    fun setWorkMode(mode: WorkMode) {
        if (mode == workMode) return
        workMode = mode; prefs.edit().putString("work_mode", mode.key).apply()
    }
    fun applyNotifications(v: Boolean) { notifications = v; prefs.edit().putBoolean("notifications", v).apply() }

    fun addTask(t: Task) { tasks = listOf(t) + tasks; save("tasks", tasks.map { it.toJson() }); localMutation("task", t.id) }
    fun updateTask(t: Task) { tasks = tasks.map { if (it.id == t.id) t else it }; save("tasks", tasks.map { it.toJson() }); localMutation("task", t.id) }
    fun removeTask(id: String) { tasks = tasks.filter { it.id != id }; save("tasks", tasks.map { it.toJson() }); localMutation("task", id) }
    fun addEvidence(e: Evidence) { evidence = listOf(e) + evidence; save("evidence", evidence.map { it.toJson() }); localMutation("evidence", e.id) }
    fun updateEvidence(e: Evidence) { evidence = evidence.map { if (it.id == e.id) e else it }; save("evidence", evidence.map { it.toJson() }); localMutation("evidence", e.id) }
    fun removeEvidence(id: String) { evidence = evidence.filter { it.id != id }; save("evidence", evidence.map { it.toJson() }); localMutation("evidence", id) }
    fun addMemory(text: String, tag: String, pinned: Boolean = false) { val memory = MemoryItem(newId(), text.trim(), tag, pinned, now()); memories = listOf(memory) + memories; save("memories", memories.map { it.toJson() }); localMutation("memory", memory.id) }
    fun updateMemory(m: MemoryItem) { memories = memories.map { if (it.id == m.id) m else it }; save("memories", memories.map { it.toJson() }); localMutation("memory", m.id) }
    fun removeMemory(id: String) { memories = memories.filter { it.id != id }; save("memories", memories.map { it.toJson() }); localMutation("memory", id) }
    fun addMood(mood: String) { moodLog = listOf(mood + "|" + now()) + moodLog; save("mood", moodLog.map { JSONObject().put("mood", it.substringBefore('|')).put("time", it.substringAfter('|').toLong()) }) }
    fun setSkills(keys: Set<String>) { enabledSkills = keys; prefs.edit().putStringSet("skills", keys).apply() }
    fun setMcp(list: List<McpServer>) { mcpServers = list; save("mcp", list.map { JSONObject().put("name", it.name).put("url", it.url).put("transport", it.transport).put("enabled", it.enabled) }) }
    fun saveMembers(list: List<Member>) { members = list; save("members", list.map { JSONObject().put("name", it.name).put("role", it.role).put("email", it.email) }) }

    fun currentSession(): Session = sessions.firstOrNull() ?: Session(newId(), "与 $assistantName 的对话", now(), emptyList()).also { sessions = listOf(it); save("sessions", sessions.map { it.toJson() }); localMutation("session", it.id) }
    fun appendMessage(sessionId: String, m: Message) {
        sessions = sessions.map { if (it.id == sessionId) it.copy(messages = it.messages + m, updated = now()) else it }.sortedByDescending { it.updated }
        save("sessions", sessions.map { it.toJson() })
        localMutation("session", sessionId)
    }
    fun newSession(title: String): Session { val s = Session(newId(), title, now(), emptyList()); sessions = listOf(s) + sessions; save("sessions", sessions.map { it.toJson() }); localMutation("session", s.id); return s }
    fun renameSession(id: String, title: String) { sessions = sessions.map { if (it.id == id) it.copy(title = title) else it }; save("sessions", sessions.map { it.toJson() }); localMutation("session", id) }
    fun setSessionModel(id: String, selection: ModelSelection): Boolean {
        if (sessions.none { it.id == id }) return false
        sessions = sessions.map { if (it.id == id) it.copy(modelSelection = selection) else it }
        save("sessions", sessions.map { it.toJson() })
        localMutation("session", id)
        return true
    }
    fun removeSession(id: String) {
        sessions = sessions.filter { it.id != id }
        save("sessions", sessions.map { it.toJson() })
        localMutation("session", id)
        if (id in pinnedSessions) { pinnedSessions = pinnedSessions - id; prefs.edit().putStringSet("pinnedSessions", pinnedSessions).apply() }
    }
    /** 置顶 / 取消置顶：写本机 prefs，列表按「置顶在前 + 更新时间倒序」呈现。 */
    fun togglePinSession(id: String) {
        val next = if (id in pinnedSessions) pinnedSessions - id else pinnedSessions + id
        pinnedSessions = next
        prefs.edit().putStringSet("pinnedSessions", next).apply()
    }

    fun greeting(): String {
        val h = Instant.ofEpochMilli(now()).atZone(ZoneId.systemDefault()).hour
        return when { h < 5 -> "夜深了"; h < 11 -> "早上好"; h < 14 -> "中午好"; h < 18 -> "下午好"; else -> "晚上好" }
    }
}
