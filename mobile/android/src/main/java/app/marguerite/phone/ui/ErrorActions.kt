package app.marguerite.phone.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import app.marguerite.phone.ContractError
import app.marguerite.phone.ErrorContract
import app.marguerite.phone.ErrorGuidance
import app.marguerite.phone.RpcResult

/**
 * 错误态的动作入口：每个取值都对应 APP 里**真实存在**的下一步。
 * 纯结构化标识，不含任何文案 —— 文案在 [errorActionLabel] / [errorActionNote]，可以随便改，
 * 不得被解析回契约。
 */
enum class ErrorActionEntry {
    NONE,
    /** 去重新配对（只引导；绝不自动销毁设备令牌）。 */
    OPEN_PAIRING,
    /** 去改网关地址（配对页的网关地址字段）。 */
    OPEN_GATEWAY_ADDRESS,
    /** 稍后重试（用户自己点；不是自动重试）。 */
    RETRY_LATER,
    /** 先核对桌面是否已收到这一轮，再决定是否重发（绝不直接自动重发）。 */
    VERIFY_THEN_RESEND,
    /** 只读核查：设备状态（看本机档位 / 最后一次成功心跳）。 */
    OPEN_DEVICE_STATUS,
    /** 如实说明：升档只能在桌面端做，手机端没有升档入口。 */
    EXPLAIN_DESKTOP_SCOPE,
    /** 如实说明：这个操作不对远程设备开放，要在桌面端做。 */
    EXPLAIN_DESKTOP_OPERATION,
    /** 如实说明：网关不支持该方法或回包形状不可识别，需要升级手机端或桌面端。 */
    EXPLAIN_UPGRADE,
    /** 如实说明：确认桌面端在运行、端口转发已建立。 */
    CHECK_DESKTOP_RUNNING,
    /** 如实说明：请求被拒（参数或未分类错误），先核对这次请求再发。 */
    REVIEW_REQUEST,
}

/**
 * 一个 guidance 驱动出来的动作计划。
 *
 * - [entry]：主入口；[canActOnPhone] 为 false 时界面只能如实说明，**不得画一个点了没用的按钮**。
 * - [inspect]：只读核查入口（不改变任何状态，也不夸大能力）；NONE = 没有。
 * - [autoResend] / [clearsDeviceCredential]：恒为 false —— 没有任何 guidance 允许自动重发或自动清凭据。
 */
data class ErrorActionPlan(
    val entry: ErrorActionEntry,
    val canActOnPhone: Boolean,
    val inspect: ErrorActionEntry = ErrorActionEntry.NONE,
    val autoResend: Boolean = false,
    val clearsDeviceCredential: Boolean = false,
) {
    /** 只有重新配对这一条要求用户重新配对；其余一律不得引导重新配对。 */
    val requiresRepair: Boolean get() = entry == ErrorActionEntry.OPEN_PAIRING
}

/**
 * guidance → 动作入口的**唯一**映射。UI 的错误动作入口一律读这里，不再各处手写判断。
 *
 * 纪律：映射如实，不夸大手机端能力 —— 升档、桌面端操作、升级版本、启动桌面端这四类
 * 手机端都做不到，[ErrorActionPlan.canActOnPhone] 必须是 false。
 */
object ErrorGuidanceActions {

    fun planFor(guidance: ErrorGuidance): ErrorActionPlan = when (guidance) {
        ErrorGuidance.REPAIR_PAIRING ->
            ErrorActionPlan(ErrorActionEntry.OPEN_PAIRING, canActOnPhone = true)
        ErrorGuidance.FIX_GATEWAY_ADDRESS ->
            ErrorActionPlan(ErrorActionEntry.OPEN_GATEWAY_ADDRESS, canActOnPhone = true)
        ErrorGuidance.WAIT_AND_RETRY ->
            ErrorActionPlan(ErrorActionEntry.RETRY_LATER, canActOnPhone = true)
        ErrorGuidance.VERIFY_BEFORE_RESEND ->
            ErrorActionPlan(ErrorActionEntry.VERIFY_THEN_RESEND, canActOnPhone = true)
        ErrorGuidance.UPGRADE_DEVICE_SCOPE ->
            ErrorActionPlan(ErrorActionEntry.EXPLAIN_DESKTOP_SCOPE, canActOnPhone = false, inspect = ErrorActionEntry.OPEN_DEVICE_STATUS)
        ErrorGuidance.OPERATE_ON_DESKTOP ->
            ErrorActionPlan(ErrorActionEntry.EXPLAIN_DESKTOP_OPERATION, canActOnPhone = false, inspect = ErrorActionEntry.OPEN_DEVICE_STATUS)
        ErrorGuidance.CHECK_DESKTOP_RUNNING ->
            ErrorActionPlan(ErrorActionEntry.CHECK_DESKTOP_RUNNING, canActOnPhone = false, inspect = ErrorActionEntry.OPEN_DEVICE_STATUS)
        ErrorGuidance.UPGRADE_CLIENT_OR_DESKTOP ->
            ErrorActionPlan(ErrorActionEntry.EXPLAIN_UPGRADE, canActOnPhone = false)
        ErrorGuidance.REVIEW_REQUEST ->
            ErrorActionPlan(ErrorActionEntry.REVIEW_REQUEST, canActOnPhone = false)
        ErrorGuidance.NONE ->
            ErrorActionPlan(ErrorActionEntry.NONE, canActOnPhone = false)
    }

    fun planFor(error: ContractError): ErrorActionPlan = planFor(error.guidance)

    /** 只有网关字符串码时（会话 / 桌面会话回读的失败卡）走冻结映射，不猜。 */
    fun planForGatewayCode(code: String): ErrorActionPlan =
        planFor(ErrorContract.classifyGatewayCode(code).guidance)

    /** 一次 RPC 结果 → 计划；成功（Ok）没有动作，返回 null。 */
    fun planForRpc(method: String, result: RpcResult): ErrorActionPlan? =
        ErrorContract.classifyRpc(method, result)?.let { planFor(it) }

    /**
     * 通道被挡住、还没有任何契约投影时的兜底：凭据不在场 = 未配对（如实引导去配对）；
     * 其余情况不猜，返回 NONE。
     */
    fun planForBlocked(error: ContractError?, credentialPresent: Boolean): ErrorActionPlan = when {
        error != null -> planFor(error)
        !credentialPresent -> planFor(ErrorContract.notPaired())
        else -> planFor(ErrorGuidance.NONE)
    }
}

/** 动作入口的按钮文案（UI 文案，可改；不得被解析回契约）。 */
internal fun errorActionLabel(entry: ErrorActionEntry): String = when (entry) {
    ErrorActionEntry.OPEN_PAIRING -> "重新配对"
    ErrorActionEntry.OPEN_GATEWAY_ADDRESS -> "去改网关地址"
    ErrorActionEntry.RETRY_LATER -> "稍后重试"
    ErrorActionEntry.VERIFY_THEN_RESEND -> "核对后重发"
    ErrorActionEntry.OPEN_DEVICE_STATUS -> "查看设备状态"
    else -> ""
}

/** 动作入口的如实说明（UI 文案，可改；不得被解析回契约）。 */
internal fun errorActionNote(entry: ErrorActionEntry): String = when (entry) {
    ErrorActionEntry.NONE -> ""
    ErrorActionEntry.OPEN_PAIRING ->
        "在桌面端重新签发配对码后回来重新配对；本机令牌不会被自动销毁。"
    ErrorActionEntry.OPEN_GATEWAY_ADDRESS ->
        "网关地址或证书有问题：去配对页把网关地址改对再试。"
    ErrorActionEntry.RETRY_LATER ->
        "这条失败适合稍后重试：先等一会儿再点重试，不要连续重发。"
    ErrorActionEntry.VERIFY_THEN_RESEND ->
        "桌面可能已经收到这一轮：先核对它是否还在跑，再决定是否重发。"
    ErrorActionEntry.OPEN_DEVICE_STATUS ->
        "查看本机档位与最后一次成功心跳（只读）。"
    ErrorActionEntry.EXPLAIN_DESKTOP_SCOPE ->
        "升档只能在桌面端完成：手机端没有升档入口，这里不会假装能升档。"
    ErrorActionEntry.EXPLAIN_DESKTOP_OPERATION ->
        "这个操作不对远程设备开放：需要在桌面端直接做。"
    ErrorActionEntry.EXPLAIN_UPGRADE ->
        "网关不支持这个方法，或回包形状不可识别：需要升级手机端或桌面端。"
    ErrorActionEntry.CHECK_DESKTOP_RUNNING ->
        "确认桌面端在运行、端口转发已建立；手机端无法替桌面端启动。"
    ErrorActionEntry.REVIEW_REQUEST ->
        "请求被拒绝（参数或未分类错误）：先核对这次请求内容再发。"
}

/**
 * 计划里手机端真实可点的入口（主入口 + 只读核查），按出现顺序去重。
 * [supported] 是宿主页面**真的能执行**的入口集合：做不到的一律不画按钮，
 * 免得出现「点了没反应」的假入口（说明文字仍然如实给出）。
 */
internal fun errorActionEntries(
    plan: ErrorActionPlan,
    supported: Set<ErrorActionEntry>,
): List<ErrorActionEntry> = listOfNotNull(
    plan.entry.takeIf { plan.canActOnPhone && it in supported && errorActionLabel(it).isNotEmpty() },
    plan.inspect.takeIf { it != ErrorActionEntry.NONE && it in supported && errorActionLabel(it).isNotEmpty() },
).distinct()

/**
 * 错误态动作行：guidance 计划 → 如实说明 + 手机端真实存在的入口。
 * 手机端做不到的（[ErrorActionPlan.canActOnPhone] 为 false）只写说明，不画按钮。
 */
@Composable
internal fun ErrorActionRow(
    plan: ErrorActionPlan,
    supported: Set<ErrorActionEntry>,
    onEntry: (ErrorActionEntry) -> Unit,
    modifier: Modifier = Modifier,
) {
    val mq = LocalMq.current
    val note = errorActionNote(plan.entry)
    if (note.isNotEmpty()) {
        Text(note, style = MaterialTheme.typography.labelSmall, color = mq.textSoft, modifier = modifier.fillMaxWidth())
    }
    val entries = errorActionEntries(plan, supported)
    if (entries.isNotEmpty()) {
        Spacer(Modifier.height(SpaceSm))
        Row(horizontalArrangement = Arrangement.spacedBy(SpaceSm), modifier = modifier.fillMaxWidth()) {
            entries.forEach { entry ->
                GhostButton(errorActionLabel(entry), { onEntry(entry) }, Modifier.weight(1f))
            }
        }
    }
}
