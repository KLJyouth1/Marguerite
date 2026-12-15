package app.marguerite.phone.ui

import app.marguerite.phone.MallowGrowth

// ─────────────────────────────────────────────────────────────────────────────
// MallowGrowthCopy — 养成文案的单一真源（S3 伦理护栏的可判据载体）。
//
// 全部文案从 MallowGrowth 的常量生成（权重与阈值不散落魔法数字），并且只说事实：
//  · 明写「它由什么驱动」，并明写停留时长 / 打开次数 / 摸头不计入；
//  · 回来只给正向反馈：不写缺席天数、不写最长连续、不写任何施压话术；
//  · 不声称伙伴有真实情感，也不声称它记住了没保存的内容；
//  · 不可得就写「未知」，不补 0、不编造。
//
// 页面只渲染这里返回的字符串；测试用 [allLines] 把界面会说出口的话全部枚举出来判。
// ─────────────────────────────────────────────────────────────────────────────

object MallowGrowthCopy {

    fun outfitLabel(id: String): String = when (id) {
        "daisy-crown" -> "雏菊冠"
        "star-pin" -> "星徽"
        "moon-scarf" -> "月白围巾"
        "golden-ribbon" -> "金缎"
        "cloud-cape" -> "云披"
        "leaf-badge" -> "叶徽"
        MallowGrowth.OUTFIT_AUTO -> "自动"
        MallowGrowth.OUTFIT_NONE -> "不穿"
        else -> "未知装扮"
    }

    fun unlockLabel(id: String): String = when (id) {
        MallowGrowth.CAPABILITY_OUTFIT_CHOICE -> "自选装扮"
        MallowGrowth.CAPABILITY_NICKNAME -> "自定义昵称"
        else -> outfitLabel(id)
    }

    /** 「它由什么驱动」——界面上必须明写，且必须点名不计入的三类可刷来源。 */
    fun driversLine(): String =
        "成长值只由真实行为推得：每完成 1 项任务 +${MallowGrowth.POINTS_TASK_DONE}，" +
            "每保存 1 条记忆 +${MallowGrowth.POINTS_MEMORY_SAVED}，" +
            "每 1 轮真实对话 +${MallowGrowth.POINTS_CHAT_TURN}。" +
            "停留时长、打开次数、摸头都不计入。"

    fun unknownNote(): String =
        "本机数据读不全（有一条记录无法读取），真实计数暂时未知；这里不补 0，也不猜。"

    fun countsLine(known: Boolean, s: MallowGrowth.State): String =
        if (!known) unknownNote()
        else "真实计数：已完成任务 ${s.tasksDone} 项 · 已保存记忆 ${s.memoriesSaved} 条 · 真实对话 ${s.chatTurns} 轮"

    fun stageLine(s: MallowGrowth.State): String =
        "Mallow · ${MallowGrowth.stageLabel(MallowGrowth.stageFor(s))} · 成长值 ${s.affection}"

    fun nextStageLine(s: MallowGrowth.State): String {
        val stage = MallowGrowth.stageFor(s)
        if (stage == "bloom") return "已经是最高阶段「开花」。"
        val next = if (stage == "sprout") "开花" else "发芽"
        return "到「$next」还差 ${MallowGrowth.pointsToNextStage(s)} 点成长值。"
    }

    /** 恢复优先：展示「回来继续」的次数，而不是最长连续。 */
    fun recoveryLine(s: MallowGrowth.State): String =
        if (s.recoveries <= 0) "还没有「回来继续」的记录。"
        else "你回来继续过 ${s.recoveries} 次。"

    /** 回来时的正向反馈：只说「东西都还在」，不数缺席了多久，也不表达情绪。 */
    fun welcomeBackLine(): String =
        "欢迎回来。你之前攒下的成长值、装扮和昵称都还在，一项都没少。"

    fun unlockLine(s: MallowGrowth.State): String {
        val unlocked = MallowGrowth.UNLOCKS.filter { MallowGrowth.isUnlocked(s, it.id) }
        if (unlocked.isEmpty()) return "还没有解锁项：完成真实任务、保存记忆、真实对话都会让成长值上涨。"
        return "已解锁：" + unlocked.joinToString("、") { unlockLabel(it.id) } + "。"
    }

    fun outfitSectionTitle(): String = "穿哪件装扮"

    fun outfitLockedReason(): String = "到「发芽」后可以自己选穿哪件装扮。"

    fun nicknameFieldLabel(): String = "给 Mallow 起个昵称"

    fun nicknameLockedReason(): String = "到「发芽」后可以给 Mallow 起个昵称。"

    fun toggleTitle(enabled: Boolean): String = if (enabled) "关闭养成" else "打开养成"

    fun toggleSubtitle(enabled: Boolean): String =
        if (enabled) "关掉后成长值、装扮、昵称都原样留着，其它页面不受影响；随时可以再打开。"
        else "打开后继续按真实行为累计成长值；已保存的数据原样接着用。"

    fun disabledNote(): String = "养成已关闭。成长值、装扮与昵称都原样留在本机，没有被清掉。"

    fun settingsTitle(): String = "伙伴养成"

    fun settingsSubtitle(enabled: Boolean): String =
        if (enabled) "已开启 · 成长值只由真实行为推得" else "已关闭 · 数据原样保留"

    /** 界面会说出口的全部养成文案（测试用它逐条判伦理护栏）。 */
    fun allLines(
        s: MallowGrowth.State,
        known: Boolean,
        welcomeBack: Boolean,
        enabled: Boolean,
    ): List<String> {
        val lines = ArrayList<String>()
        lines += driversLine()
        lines += countsLine(known, s)
        if (known) {
            lines += stageLine(s)
            lines += nextStageLine(s)
            lines += recoveryLine(s)
            lines += unlockLine(s)
            if (welcomeBack) lines += welcomeBackLine()
            if (MallowGrowth.canChooseOutfit(s)) {
                lines += outfitSectionTitle()
                MallowGrowth.outfitOptions(s).forEach { lines += outfitLabel(it) }
            } else {
                lines += outfitLockedReason()
            }
            if (MallowGrowth.canNickname(s)) lines += nicknameFieldLabel() else lines += nicknameLockedReason()
        } else {
            lines += unknownNote()
        }
        lines += toggleTitle(enabled)
        lines += toggleSubtitle(enabled)
        if (!enabled) lines += disabledNote()
        lines += settingsTitle()
        lines += settingsSubtitle(enabled)
        return lines
    }
}
