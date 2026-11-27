/**
 * SSH 探测结果的本地记忆。
 *
 * 为什么不是后端字段：`collab.ssh.probe` 是一次真实远端连接（且走审批门），
 * 不能在页面加载时自动跑。这里只记录「用户上次手动探测的结果 + 时间」，
 * 供 `/sessions` 的 Agent 窗口摘要显示连接态，避免把「未探测」说成「不可用」。
 */

export interface SshProbeRecord {
  ok: boolean
  /** 探测完成时间（毫秒时间戳）。 */
  at: number
  message?: string
}

const STORAGE_KEY = 'marguerite.ssh.lastProbe.v1'

export function readSshProbeMemory(): Record<string, SshProbeRecord> {
  try {
    const raw = localStorage.getItem(STORAGE_KEY)
    if (!raw) return {}
    const parsed = JSON.parse(raw) as unknown
    if (!parsed || typeof parsed !== 'object') return {}
    const out: Record<string, SshProbeRecord> = {}
    for (const [name, value] of Object.entries(parsed as Record<string, unknown>)) {
      if (!name || !value || typeof value !== 'object') continue
      const row = value as Record<string, unknown>
      if (typeof row.ok !== 'boolean' || typeof row.at !== 'number' || !Number.isFinite(row.at)) continue
      out[name] = {
        ok: row.ok,
        at: row.at,
        ...(typeof row.message === 'string' && row.message ? { message: row.message } : {}),
      }
    }
    return out
  } catch (err) {
    // 隐私模式/配额不足：只是看不到「最近可用」，不影响探测本身。
    console.warn('[probeMemory] 读取 SSH 探测记录失败，按空记录处理', err)
    return {}
  }
}

export function writeSshProbeRecord(name: string, ok: boolean, message?: string): void {
  if (!name) return
  try {
    const all = readSshProbeMemory()
    all[name] = { ok, at: Date.now(), ...(message ? { message } : {}) }
    localStorage.setItem(STORAGE_KEY, JSON.stringify(all))
  } catch (err) {
    // 隐私模式 / 配额不足：只是看不到「最近可用」，不影响探测本身。
    console.warn('[probeMemory] 写入 SSH 探测记录失败', err)
  }
}
