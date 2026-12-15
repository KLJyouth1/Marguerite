package app.marguerite.phone

import app.marguerite.phone.ui.WorkMode
import app.marguerite.phone.ui.specOf
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneId
import java.time.format.DateTimeFormatter

/** On-device assistant. Rule-based and honest about it: it can remember, schedule, create tasks,
 * look up evidence and relay desktop progress; deep reasoning happens on the desktop engine. */
object Brain {
    data class Reply(val text: String, val action: String = "", val payload: String = "")

    /**
     * 带模式的应答（1.4.0 · 交付 C）。规则引擎本身不分模式——变的只是开场语与后续建议的结构，
     * 让它们和当前工作台（片场 / 工程台 / 书斋）说得上一句话。
     * 仍然不联网、不冒充大模型；收尾固定留一条「去桌面端交给真引擎」的诚实引导。
     */
    fun respond(model: AppModel, input: String, mode: WorkMode = WorkMode.HOME): Reply {
        val base = respondLocal(model, input)
        if (mode == WorkMode.HOME) return base
        // 动作类回复（已记入记忆 / 已创建任务 / 便签）保持干脆，不套开场语。
        if (base.action.isNotEmpty()) return base
        val spec = specOf(mode)
        val lead = spec.replyLeads[(input.trim().hashCode() and 0x7fffffff) % spec.replyLeads.size]
        val hints = spec.quickPrompts.take(2).joinToString("\n") { "· $it" }
        val tail = if (base.text.contains("桌面")) "" else "\n\n要深度推理或操作电脑，在桌面端可以把这件事交给真引擎；本机这里只按规则答。"
        return Reply("$lead\n\n${base.text}\n\n在${spec.room}里还可以这样开口：\n$hints$tail", base.action, base.payload)
    }

    /** 纯规则匹配（模式无关），旧的两参调用走这里，行为与 1.3.1 完全一致。 */
    private fun respondLocal(model: AppModel, input: String): Reply {
        val q = input.trim()
        val low = q.lowercase()
        val name = model.userName.ifEmpty { "你" }
        val assistant = model.assistantName

        if (Regex("^(你好|您好|hi|hello|嗨|在吗|早上好|晚上好|下午好)[！!。.?？]*$").containsMatchIn(low)) {
            val talk = Regex("(早上好|晚上好|下午好|中午好)").find(q)?.value
            return Reply(if (talk != null) "$talk，$name。我在。要记点什么，还是看看今天的任务？" else "你好，$name。我是$assistant。可以让我记事、建任务、查证据，或者看桌面那边的进度。")
        }
        if (Regex("(你是谁|你叫什么|介绍.*自己|你能做什么|会什么|能做什么|帮我什么)").containsMatchIn(q)) {
            val skills = if (model.enabledSkills.isEmpty()) "" else "\n\n本机已启用的技能包：" + BuiltInSkills.filter { it.key in model.enabledSkills }.take(6).joinToString("、") { it.name }
            return Reply("我是$assistant，Marguerite 的手机端。现在运行在本机模式——由规则驱动，不接大模型，所以我能做的是确定的事：\n· 记一条事实、偏好或承诺\n· 把一句话变成任务并设提醒\n· 在证据库里按关键词找来源\n· 同步桌面端任务进度\n· 读取你授权的日历、联系人、短信\n\n深度研究、写代码和长文，请在桌面端会话里做，我可以把任务交接过去。$skills")
        }
        if (Regex("(几点|时间|今天几号|几月几号|星期几|周几|日期)").containsMatchIn(q)) {
            val z = java.time.Instant.ofEpochMilli(now()).atZone(ZoneId.systemDefault())
            val wd = listOf("周一", "周二", "周三", "周四", "周五", "周六", "周日")[z.dayOfWeek.value - 1]
            return Reply("现在是 ${z.format(DateTimeFormatter.ofPattern("yyyy年MM月dd日 HH:mm"))}，$wd。")
        }
        Regex("^(记一下|记住|记下|记录|备忘)[:：,，\\s]*(.+)$").find(q)?.let { m ->
            val body = m.groupValues[2].trim()
            val tag = when { Regex("(喜欢|不爱|讨厌|偏好|习惯)").containsMatchIn(body) -> "偏好"; Regex("(答应|承诺|说好|保证)").containsMatchIn(body) -> "承诺"; Regex("(累|开心|难过|焦虑|烦|压力|心情)").containsMatchIn(body) -> "情绪"; Regex("(想法|灵感|点子|也许|可以)").containsMatchIn(body) -> "灵感"; else -> "事实" }
            return Reply("记住了（$tag）：$body", "memory", body + "|" + tag)
        }
        Regex("^(提醒我|提醒|新建任务|建个任务|加个任务|待办)[:：,，\\s]*(.+)$").find(q)?.let { m ->
            val body = m.groupValues[2].trim()
            val timeText = Regex("(今天|明天|后天|今晚|明早|\\d{1,2}[:：点]\\d{0,2}|\\d{1,2}月\\d{1,2}号?)").find(body)?.value
            val title = body.replace(Regex("^(在|到)\\s*"), "").trim()
            val due = parseDue(body)
            return Reply(if (timeText != null) "已建任务「${title.take(30)}」，提醒时间 ${fmtTime(due)}。" else "已建任务「${title.take(30)}」。点开任务可以补步骤、改截止时间。", "task", title + "|" + due)
        }
        if (Regex("(任务|进度|待办|在做什么|做到哪)").containsMatchIn(q)) {
            val open = model.tasks.filter { it.status != Status.DONE }
            val doing = open.filter { it.status == Status.DOING }
            val sb = StringBuilder()
            sb.append("未完成 ${open.size} 项")
            if (doing.isNotEmpty()) sb.append("，进行中：").append(doing.take(3).joinToString("、") { it.title })
            sb.append("。")
            val d = model.desktop
            if (d.paired) sb.append("\n\n桌面端：").append(d.progressText())
            return Reply(sb.toString(), "tasks")
        }
        if (Regex("(证据|来源|引用|出处|依据)").containsMatchIn(q)) {
            val keys = q.split(Regex("[^\\p{L}\\p{N}]+")).filter { it.length >= 2 && it !in listOf("证据", "来源", "引用", "出处", "依据", "找", "查", "一下", "有", "没有", "哪些", "什么") }
            val hits = model.evidence.filter { e -> keys.any { e.title.contains(it, true) || e.note.contains(it, true) } }
            return if (hits.isEmpty()) Reply(if (model.evidence.isEmpty()) "证据库还是空的。研究时把来源、快照和结论一起放进来，之后每条结论都能翻回原文。" else "证据库里没有匹配「${keys.joinToString(" ")}」的条目。现有 ${model.evidence.size} 条，待核验 ${model.evidence.count { it.trust == Trust.CHECK }} 条。", "evidence")
            else Reply("找到 ${hits.size} 条：\n" + hits.take(4).joinToString("\n") { "· ${it.title}（${it.kind} · ${it.trust}）" }, "evidence")
        }
        if (Regex("(配对|桌面|连接|网关|电脑)").containsMatchIn(q)) {
            val d = model.desktop
            return Reply(if (d.paired) "桌面已配对。${d.progressText()}\n上次同步：${fmtTime(d.lastSync)}" else "还没有配对桌面。在桌面工作台的「会话」页签发一个六位配对码，用 USB 连接并做端口转发（adb reverse tcp:18790 tcp:18790），再到「我的 → 桌面配对」输入即可。", "pairing")
        }
        if (Regex("(累|难过|不开心|焦虑|烦|压力|崩溃|想哭|孤独|emo|泄气|丧)").containsMatchIn(q)) {
            val hour = java.time.Instant.ofEpochMilli(now()).atZone(ZoneId.systemDefault()).hour
            val sb = StringBuilder("听到你这么说。")
            sb.append(if (hour >= 23 || hour < 6) "现在很晚了，先别再逼自己——把没做完的事交给我记下来，去睡。" else "先把手里的事停十秒，喝口水。")
            val open = model.tasks.count { it.status != Status.DONE }
            sb.append("\n\n你还有 $open 项未完成，不用现在全部想清楚。想的话告诉我「提醒我…」，我替你记着；想说说发生了什么，我在听。")
            return Reply(sb.toString(), "mood", q.take(40))
        }
        if (Regex("(开心|高兴|太棒|搞定|完成了|顺利|爽)").containsMatchIn(q)) {
            return Reply("真好，$name。把这一刻记下来吧——以后翻到会想起来是怎么做到的。要不要我记一条「今天完成了什么」？", "mood", q.take(40))
        }
        if (Regex("(谢谢|感谢|辛苦)").containsMatchIn(q)) return Reply("不客气。下一步想做什么？")
        if (Regex("^(好吧|嗯|哦|行|好的|可以|ok)[。！!？?]?$").containsMatchIn(low)) return Reply("嗯。需要我做什么，直接说就行。")
        if (Regex("(日历|日程|今天有什么|安排|会议)").containsMatchIn(q)) return Reply(if (model.purposes.contains("日程与提醒") || model.purposes.contains("生活助理")) "去「我的 → 生活渠道」授权日历，我就能把今天的安排读出来；在这里我也会按你的任务截止时间提醒。" else "授权日历后（我的 → 生活渠道），我可以读今天的安排。", "life")
        if (Regex("(交接|桌面做|让桌面|发给电脑|交给电脑)").containsMatchIn(q)) {
            return Reply("已生成交接便签。复制后粘贴到桌面端会话，桌面智能体会带着这段上下文继续。\n\n【手机交接 · ${fmtTime(now())}】\n${q.replace(Regex("^(交接|让桌面|发给电脑|交给桌面|交给电脑)"), "").trim()}", "handoff")
        }
        val lower = q.lowercase()
        val handoff = "\n\n如果这件事需要深度推理或操作电脑，回复「交接」+任务描述，我把它整理成便签给你带到桌面。"
        return Reply("这是我在本机模式下给不了完整答案的问题。我能确定地做的是：记事、建任务与提醒、查证据库、同步桌面进度、读授权的日历与短信。$handoff", "", q.take(80))
    }

    /** 「今日一页」：只用本机真实数据拼出来的一段话，没有一项是编的。 */
    fun briefing(model: AppModel, agendaToday: Int, nowMs: Long = now()): String {
        val z = Instant.ofEpochMilli(nowMs).atZone(ZoneId.systemDefault())
        val wd = listOf("周一", "周二", "周三", "周四", "周五", "周六", "周日")[z.dayOfWeek.value - 1]
        val name = model.userName.ifEmpty { "你" }
        val open = model.tasks.filter { it.status != Status.DONE }
        val doing = open.filter { it.status == Status.DOING }
        val start = Life.dayStart(nowMs)
        val due = open.filter { it.due in start until (start + 86_400_000L) }
        val overdue = due.count { it.due < nowMs }
        val check = model.evidence.count { it.trust == Trust.CHECK }
        val weekAgo = nowMs - 7 * 86_400_000L
        val lastWeek = model.memories.filter { it.created in weekAgo until (weekAgo + 2 * 86_400_000L) && it.tag != "情绪" }
        val sb = StringBuilder("${model.greeting()}，$name。今天是${z.format(DateTimeFormatter.ofPattern("M月d日"))}，$wd。")
        if (agendaToday > 0) sb.append("今天有 $agendaToday 项日程。")
        if (open.isEmpty()) sb.append("手头没有没做完的事。")
        else {
            sb.append("还有 ${open.size} 件事没做完")
            if (doing.isNotEmpty()) sb.append("，「${doing.first().title.take(18)}」正在做")
            if (overdue > 0) sb.append("，其中 $overdue 件已经逾期，要么看一眼，要么改期")
            else if (due.isNotEmpty()) sb.append("，${due.size} 件今天到期")
            sb.append("。")
        }
        if (check > 0) sb.append("证据库有 $check 条待核验，核过才算数。")
        sb.append(if (model.desktop.paired) "桌面端：${model.desktop.progressText()}。" else "桌面还没配对，深度研究要先在电脑上做。")
        if (lastWeek.isNotEmpty()) sb.append("上周这时候你记下过：「${lastWeek.first().text.take(40)}」。")
        sb.append("先做一件小事就好。")
        return sb.toString()
    }

    /**
     * 把口语提醒解析成到期时间戳。
     *
     * `nowMillis` 默认取真实时钟；显式传入时「今天」与「是否已过点」都从同一个瞬间推导，
     * 单测因此可以在任意墙钟时刻得到确定结果（原实现取两次时钟，晚 20:00 后
     * 「今晚八点」会滚到明天，而旧断言写死今天 20:00 —— 每晚必红的墙钟依赖）。
     */
    fun parseDue(text: String, nowMillis: Long = now()): Long {
        val zone = ZoneId.systemDefault()
        var date = Instant.ofEpochMilli(nowMillis).atZone(zone).toLocalDate()
        var hour = 20; var minute = 0
        Regex("后天").find(text)?.let { date = date.plusDays(2) }
        Regex("明天|明早").find(text)?.let { date = date.plusDays(1); if (text.contains("明早")) { hour = 9 } }
        Regex("今晚").find(text)?.let { hour = 20 }
        Regex("(\\d{1,2})月(\\d{1,2})[日号]").find(text)?.let { m -> date = LocalDate.of(date.year, m.groupValues[1].toInt(), m.groupValues[2].toInt()) }
        Regex("(\\d{1,2})[:：点](\\d{1,2})?").find(text)?.let { m -> hour = m.groupValues[1].toInt().coerceIn(0, 23); if (m.groupValues[2].isNotEmpty()) minute = m.groupValues[2].toInt().coerceIn(0, 59) }
        val due = date.atTime(hour, minute).atZone(zone).toInstant().toEpochMilli()
        return if (due <= nowMillis && !Regex("明天|后天|(\\d{1,2})月").containsMatchIn(text)) due + 24 * 3600_000L else due
    }
}
