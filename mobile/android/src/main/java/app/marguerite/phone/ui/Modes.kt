package app.marguerite.phone.ui

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.MutableTransitionState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.scale
import androidx.compose.ui.unit.dp

// APP 不做桌面工作台模式（2026-12-11 产品指令，Task 1.14 收口）。
// 本文件只保留首页卡片顺序、中性会话建议和与模式无关的按压/入场动效；
// 不再存在 WorkMode、ModeSpec、模式色或按模式重排的规格。

/** 首页各卡片的稳定标识；卡片背后的任务、证据、记忆等数据不随模式迁移。 */
enum class HomeCard { VM, PLAN, MALLOW, EVIDENCE, DAISY, BRIEFING, QUICK, TASKS, PENDING, SCHEDULE, MEMORY }

private val HomeCardOrder = listOf(
    HomeCard.MALLOW,
    HomeCard.PLAN,
    HomeCard.VM,
    HomeCard.EVIDENCE,
    HomeCard.DAISY,
    HomeCard.BRIEFING,
    HomeCard.QUICK,
    HomeCard.TASKS,
    HomeCard.PENDING,
    HomeCard.SCHEDULE,
    HomeCard.MEMORY,
)

/** 首页固定顺序：不再读取旧 work_mode，也不按房间重排真实数据。 */
fun homeCards(): List<HomeCard> = HomeCardOrder

internal const val HOME_EMPTY_STATE_LINE =
    "这里是本机规则驱动的助手：记事、建任务、定提醒、查证据、交接桌面。答不了的问题我会直说，不编。"

private val HomeQuickPrompts = listOf(
    "记一下我周三要交稿",
    "提醒我明早九点开会",
    "看看今天的任务",
    "记一条灵感：把证据链做成卡片",
)

/** 会话页输入框占位里的助手名。 */
internal fun homeComposerHint(assistant: String): String = "跟${assistant}说点什么…"

/** 输入框上方的横滑建议条；建议固定为中性首页内容，点击后填入并发送。 */
@Composable
fun PromptSuggestionStrip(
    onPick: (String) -> Unit,
    modifier: Modifier = Modifier,
) {
    val mq = LocalMq.current
    Row(
        modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(horizontal = SpaceHairline),
        horizontalArrangement = Arrangement.spacedBy(SpaceSm),
    ) {
        HomeQuickPrompts.forEach { prompt ->
            val shape = RoundedCornerShape(CornerControl)
            Text(
                prompt,
                style = MaterialTheme.typography.labelMedium,
                color = mq.accent,
                maxLines = 1,
                modifier = Modifier
                    .clip(shape)
                    .background(if (mq.dark) mq.accentSoft.copy(alpha = 0.55f) else mq.accentSoft)
                    .pressable { onPick(prompt) }
                    .padding(horizontal = SpaceMd, vertical = SpaceSm),
            )
        }
    }
}

/**
 * 轻按压缩放（交付 B 的 0.97 手感）。自带 interactionSource，
 * 不复用 Ui.kt 的 `clickableNoRipple`（那个把 source 写死成 null，采不到按压态）。
 */
@Composable
fun Modifier.pressable(pressedScale: Float = 0.97f, onClick: () -> Unit): Modifier {
    val source = remember { MutableInteractionSource() }
    val pressed by source.collectIsPressedAsState()
    val scale by animateFloatAsState(if (pressed) pressedScale else 1f, tween(MotionFast), label = "press")
    return this.scale(scale).clickable(interactionSource = source, indication = null) { onClick() }
}

/**
 * 卡片逐项入场：淡入 + 上移，每张比前一张晚 [stagger] 起步。
 * 由调用方用「首次进入」标记决定是否包这一层——回到 tab 时直接渲染内容，不重播。
 * 用 tween 的 delayMillis 而不是协程排队，滚动列表重组时也不会重新计时。
 */
@Composable
fun StaggeredReveal(index: Int, stagger: Int = 60, content: @Composable () -> Unit) {
    val state = remember { MutableTransitionState(false) }
    LaunchedEffect(Unit) { state.targetState = true }
    val delay = (index * stagger).coerceAtMost(720)
    AnimatedVisibility(
        visibleState = state,
        enter = fadeIn(tween(MotionEnter, delayMillis = delay)) + slideInVertically(tween(MotionEnterSlide, delayMillis = delay)) { it / 9 },
        exit = fadeOut(tween(MotionExitFast)),
        label = "stagger",
    ) { content() }
}
