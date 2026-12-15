package app.marguerite.phone

/**
 * 心跳闸门：把「下一拍要不要真的发请求」交给错误契约的重试档位决定。
 *
 * 纪律：
 *  - 失败落在 `NEVER` / `MANUAL` 档 → 心跳**暂停发请求**（一个请求都不发，不猜、不重试）；
 *  - 只有 `BACKOFF` 档才允许下一拍退避重试；
 *  - 网关回包里的 `retryable` 只是 metadata，永远抬不动档位；
 *  - 解除暂停只看真实动作留下的状态差（改网关地址 / 重新配对 / 撤销配对 / 手动刷新的真实回执），
 *    不看文案、不看时间、不看网关自称能不能重试。
 *
 * 边界：本闸门只管**心跳这一条链路**（`/api/phone/progress`）。自定义端点 / 官网 relay 的供应商错误
 * **已在契约覆盖范围内**（供应商面条目已登记在 [ErrorContract.ENTRIES]），只是它们不经过心跳链路，
 * 因此不参与这里的判定。
 */
object HeartbeatGate {

    /**
     * 暂停期快照：只看链接状态这几格。
     * 不含 UI 文案、不含令牌原文 —— 与「契约字段与文案解耦」同一条纪律。
     */
    data class LinkEpoch(
        val origin: String,
        val credentialPresent: Boolean,
        val pairingInvalid: Boolean,
        val lastSync: Long,
        val error: ContractError?,
    )

    fun epochOf(link: DesktopLink): LinkEpoch = LinkEpoch(
        origin = link.origin,
        credentialPresent = link.credentialPresent,
        pairingInvalid = link.pairingInvalid,
        lastSync = link.lastSync,
        error = link.lastContractError,
    )

    /** 失败落在 NEVER / MANUAL 档 → 必须暂停发请求；BACKOFF 才允许下一拍再试。 */
    fun mustSuspend(error: ContractError?): Boolean =
        error != null && error.retry != ErrorRetry.BACKOFF

    /** 解除暂停的触发：每个取值对应一个真实动作；null = 没有任何解除条件。 */
    enum class Resume {
        /** setOrigin：网关地址变了。 */
        ORIGIN_CHANGED,
        /** redeem / revoke：凭据在场性或失效标记变了。 */
        CREDENTIAL_CHANGED,
        /** 手动刷新 / 配对后刷新真的成功：真实回执时刻变了。 */
        RECEIPT_CHANGED,
        /** 外部刷新改写了契约投影（成功清空，或换成了别的失败）。 */
        ERROR_CHANGED,
    }

    fun resumeTrigger(suspendedAt: LinkEpoch, now: LinkEpoch): Resume? = when {
        suspendedAt.origin != now.origin -> Resume.ORIGIN_CHANGED
        suspendedAt.credentialPresent != now.credentialPresent -> Resume.CREDENTIAL_CHANGED
        suspendedAt.pairingInvalid != now.pairingInvalid -> Resume.CREDENTIAL_CHANGED
        suspendedAt.lastSync != now.lastSync -> Resume.RECEIPT_CHANGED
        suspendedAt.error != now.error -> Resume.ERROR_CHANGED
        else -> null
    }

    /**
     * 暂停闸门（纯状态机；服务与单测共用）。
     * 暂停中且没有任何解除条件 → [shouldSend] 为 false，调用方**一个请求都不发**。
     */
    class Latch {
        var suspendedAt: LinkEpoch? = null
            private set

        val suspended: Boolean get() = suspendedAt != null

        /** 本拍是否真的发请求；解除条件生效时一并解除暂停。 */
        fun shouldSend(now: LinkEpoch): Boolean {
            val at = suspendedAt ?: return true
            if (resumeTrigger(at, now) == null) return false
            suspendedAt = null
            return true
        }

        /** 一次真实失败后的判定：NEVER / MANUAL 记下快照并暂停；返回是否进入暂停。 */
        fun onFailure(error: ContractError?, now: LinkEpoch): Boolean {
            if (!mustSuspend(error)) return false
            suspendedAt = now
            return true
        }

        /** 一次真实成功：暂停立刻解除。 */
        fun onSuccess() { suspendedAt = null }

        /** 错误动作入口 / 用户手动刷新：显式解除。 */
        fun resume() { suspendedAt = null }
    }
}
