package app.marguerite.phone.ui

import app.marguerite.phone.CloudErrors
import app.marguerite.phone.CloudFailure
import app.marguerite.phone.CloudPhase
import app.marguerite.phone.CloudStatus

/**
 * Pure presentation mapping for the mobile account surface. It deliberately
 * keeps cloud authorization, legacy device-code authorization and desktop
 * pairing independent; no function here infers sync success from local data.
 */
enum class CloudTone { OK, BUSY, WARN, OFF, NEUTRAL }

data class CloudStatusCopy(
    val badge: String,
    val title: String,
    val detail: String,
    val tone: CloudTone,
    val showLoginForm: Boolean,
    val canRefresh: Boolean,
    val canRepair: Boolean,
    val showEmailVerificationHelp: Boolean,
    val entitlementFetchedAtMs: Long?,
    val pendingLocalChanges: Int,
)

fun cloudStatusCopy(status: CloudStatus): CloudStatusCopy {
    val hasIdentity = status.identity != null
    val loginFailure = status.failure == CloudFailure.INVALID_CREDENTIALS
    val showLogin = !hasIdentity || status.needsReconnect || loginFailure
    val canRefresh = hasIdentity && !status.needsReconnect &&
        status.phase != CloudPhase.AUTHENTICATING && status.phase != CloudPhase.REFRESHING
    val verificationHelp = status.failure == CloudFailure.EMAIL_NOT_VERIFIED ||
        (hasIdentity && status.identity?.emailVerifiedAtMs == 0L)
    val (badge, title, tone) = when (status.phase) {
        CloudPhase.LOCAL_ONLY -> Triple(
            if (status.recoveryRequired) "云端需修复" else "本机模式",
            if (status.recoveryRequired) "云端凭据需要修复" else "未登录官网，也可使用本机工作台",
            if (status.recoveryRequired) CloudTone.WARN else CloudTone.NEUTRAL,
        )
        CloudPhase.AUTHENTICATING -> Triple("正在登录", "正在验证邮箱与密码", CloudTone.BUSY)
        CloudPhase.ONLINE -> Triple("官网在线", "官网账户已连接", CloudTone.OK)
        CloudPhase.REFRESHING -> Triple("刷新中", "正在安全刷新云端会话", CloudTone.BUSY)
        CloudPhase.OFFLINE_CACHED -> Triple(
            if (hasIdentity) "云端离线" else "云端不可用",
            if (hasIdentity) "云端暂不可用 · 本机数据可继续编辑" else "官网暂不可用 · 本机模式不受影响",
            CloudTone.WARN,
        )
        CloudPhase.CLOUD_EXPIRED -> Triple(
            if (status.recoveryRequired) "云端需修复" else "云端需重连",
            if (status.recoveryRequired) "安全存储或站点配置需要修复" else "云端登录已过期",
            CloudTone.WARN,
        )
        CloudPhase.REVOKED -> Triple("云端已失效", "官网会话已被吊销或刷新令牌已失效", CloudTone.OFF)
    }
    val fallback = when (status.phase) {
        CloudPhase.ONLINE -> "云端请求正常；本地业务数据不会因权益刷新而被当成已同步。"
        CloudPhase.LOCAL_ONLY -> "会话、任务、记忆、证据、草稿与设置均保存在本机，不需要登录。"
        CloudPhase.AUTHENTICATING -> "正在连接官网，正常登录不会打开浏览器。"
        CloudPhase.REFRESHING -> "正在轮换短期访问凭据，请稍候。"
        else -> "云端操作未确认成功；本机已有内容仍可查看和编辑。"
    }
    return CloudStatusCopy(
        badge = badge,
        title = title,
        detail = status.message.ifBlank {
            if (status.failure != CloudFailure.NONE) {
                CloudErrors.message(status.failure, status.httpStatus, status.code)
            } else {
                fallback
            }
        },
        tone = tone,
        showLoginForm = showLogin,
        canRefresh = canRefresh,
        canRepair = status.recoveryRequired || status.failure == CloudFailure.STORAGE,
        showEmailVerificationHelp = verificationHelp,
        entitlementFetchedAtMs = status.entitlement?.fetchedAtMs,
        pendingLocalChanges = status.pendingLocalChanges,
    )
}

data class DesktopStatusCopy(
    val badge: String,
    val title: String,
    val detail: String,
    val tone: CloudTone,
    val needsReauth: Boolean,
)

fun desktopStatusCopy(
    paired: Boolean,
    needsReauth: Boolean,
    lastSyncMs: Long = 0L,
    notice: String = "",
): DesktopStatusCopy = when {
    needsReauth -> DesktopStatusCopy(
        badge = "桌面凭据失效",
        title = "请在桌面端重新签发配对码",
        detail = notice.ifBlank { "桌面配对已失效；官网登录状态不受影响。" },
        tone = CloudTone.OFF,
        needsReauth = true,
    )
    paired -> DesktopStatusCopy(
        badge = "桌面已配对",
        title = "桌面网关凭据保存在本机",
        detail = if (lastSyncMs > 0L) "最近一次真实进度回读成功；时间以设备页记录为准。"
            else "尚未成功回读任务进度；已配对不等于桌面在线。",
        tone = CloudTone.OK,
        needsReauth = false,
    )
    else -> DesktopStatusCopy(
        badge = "桌面未配对",
        title = "桌面网关与官网账户相互独立",
        detail = notice.ifBlank { "未配对不影响官网登录，也不影响本机记录；配对需输入桌面端签发的验证码。" },
        tone = CloudTone.NEUTRAL,
        needsReauth = false,
    )
}

/** Four AC-7 states, represented without coupling either credential to the other. */
data class DualDeviceCopy(
    val cloud: CloudStatusCopy,
    val desktop: DesktopStatusCopy,
)

fun dualDeviceCopy(
    cloud: CloudStatus,
    desktopPaired: Boolean,
    desktopNeedsReauth: Boolean,
    desktopLastSyncMs: Long = 0L,
    desktopNotice: String = "",
): DualDeviceCopy = DualDeviceCopy(
    cloud = cloudStatusCopy(cloud),
    desktop = desktopStatusCopy(desktopPaired, desktopNeedsReauth, desktopLastSyncMs, desktopNotice),
)
