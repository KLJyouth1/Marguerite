package app.marguerite.phone.ui

import app.marguerite.phone.McpDiagnosticCardModel
import app.marguerite.phone.McpDiagnosticResult
import app.marguerite.phone.McpDiagnosticStage
import java.net.URI

/**
 * 官方 MCP 诊断页的进程内状态。Key 只存在于 Compose/这个数据类中：
 * 不进 AppModel、SharedPreferences、数据库、请求日志或页面展示模型。
 */
internal data class OfficialMcpDiagnosticUiState(
    val key: String = "",
    val diagnosing: Boolean = false,
    val result: McpDiagnosticResult? = null,
) {
    val card: McpDiagnosticCardModel? get() = result?.toCardModel()
    val canDiagnose: Boolean get() = key.isNotBlank() && !diagnosing
    val keyEnabled: Boolean get() = !diagnosing

    /** 防止意外把整个 UI 状态打进日志时泄露 Bearer Key。 */
    override fun toString(): String =
        "OfficialMcpDiagnosticUiState(key=[REDACTED], diagnosing=$diagnosing, stage=${result?.stage})"
}

internal object OfficialMcpDiagnosticLogic {
    fun start(state: OfficialMcpDiagnosticUiState): OfficialMcpDiagnosticUiState {
        if (!state.canDiagnose) return state
        // 新请求开始时清掉上一次结果，避免旧工具列表与新请求状态同时可见。
        return state.copy(diagnosing = true, result = null)
    }

    fun keyChanged(state: OfficialMcpDiagnosticUiState, value: String): OfficialMcpDiagnosticUiState {
        // 诊断中输入框本就禁用；这里再挡住状态层的误更新，避免请求期间替换凭据。
        if (state.diagnosing) return state
        // Key 一变，旧 Key 的 connected/tools 结果就不再属于当前输入，必须立即作废。
        return state.copy(key = value, result = null)
    }

    fun finish(
        state: OfficialMcpDiagnosticUiState,
        result: McpDiagnosticResult,
    ): OfficialMcpDiagnosticUiState {
        // 只接受运行中请求的完成回调；页面销毁/取消后的迟到结果不能落回空闲新状态。
        if (!state.diagnosing) return state
        return state.copy(diagnosing = false, result = result)
    }
}

/** 将真实 errorStage/completedThrough 映射成阶段轨迹；不把未发送的请求写成失败或成功。 */
internal fun officialStageTrace(result: McpDiagnosticResult): String {
    if (result.stage == McpDiagnosticStage.KEY_REQUIRED ||
        result.stage == McpDiagnosticStage.INVALID_ENDPOINT
    ) {
        return "initialize：未发起（前置校验） · tools/list：未请求"
    }
    val initializePassed = result.completedThrough == "initialize" ||
        result.completedThrough == "tools/list"
    val toolsPassed = result.completedThrough == "tools/list" && result.ok
    val initialize = when {
        initializePassed -> "通过"
        result.errorStage == "initialize" -> "未通过"
        else -> "未请求"
    }
    val tools = when {
        toolsPassed -> "通过"
        result.errorStage == "tools/list" -> "未通过"
        else -> "未请求"
    }
    return "initialize：$initialize · tools/list：$tools"
}

/**
 * 诊断状态徽标：没跑过写「未诊断」；跑过但没过写「诊断失败」；
 * 只有 initialize 与 tools/list 都通过（[McpDiagnosticResult.ok]）才写「已连接」。
 * 已运行的失败诊断不得被写成「未诊断」——那会把失败洗成没跑过。
 */
internal fun officialDiagnosticBadge(result: McpDiagnosticResult?): String = when {
    result == null -> "未诊断"
    result.ok -> "已连接"
    else -> "诊断失败"
}

/** 申请/账户按钮只打开预设中的绝对 HTTPS 地址；本机开发仅允许 127.0.0.1 HTTP。 */
internal fun openableOfficialLink(raw: String?): String? {
    if (raw.isNullOrBlank()) return null
    val value = raw.trim()
    val uri = runCatching { URI(value) }.getOrNull() ?: return null
    val scheme = uri.scheme?.lowercase()
    val loopbackHttp = scheme == "http" && uri.host == "127.0.0.1"
    if ((scheme != "https" && !loopbackHttp) || uri.host.isNullOrBlank() ||
        uri.userInfo != null || uri.query != null || uri.fragment != null
    ) {
        return null
    }
    return value
}
