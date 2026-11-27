/**
 * 桌面端订阅/权益自动同步。
 *
 * 为什么需要它：`license_refresh` 之前只在用户点「刷新授权」时触发，
 * 网页买完套餐后桌面端不会自己知道，必须重启或手动刷新才生效。
 * 这里把刷新变成后台常驻行为：
 *   · 启动后立即拉一次；
 *   · 窗口重新获得焦点（从浏览器/微信回到桌面）立刻拉一次；
 *   · 可见状态下每 15 秒拉一次，支付回调最迟一个周期内到达桌面。
 *
 * 只在桌面壳内生效：web 端没有 `license.refresh`，直接跳过。
 */
import { getPlatform } from '../platform'

const POLL_INTERVAL_MS = 15_000
const MIN_GAP_MS = 3_000

let installed = false

export function installDesktopLicenseSync(): void {
  if (installed || typeof window === 'undefined') return
  const refresh = getPlatform().license?.refresh
  if (typeof refresh !== 'function') return
  installed = true

  let inflight = false
  let lastAt = 0

  const tick = async (force: boolean): Promise<void> => {
    if (!force && document.visibilityState === 'hidden') return
    if (inflight) return
    if (!force && Date.now() - lastAt < MIN_GAP_MS) return
    inflight = true
    try {
      await refresh()
    } catch (error) {
      // 离线/未激活/授权过期都由 LicensePanel 呈现，这里不制造全局错误提示；
      // warn 留痕供排障对账（后台轮询任务的上报通道）。
      console.warn('[license-sync] 后台刷新失败，错误呈现由 LicensePanel 负责', error)
    } finally {
      inflight = false
      lastAt = Date.now()
    }
  }

  void tick(true)
  window.setInterval(() => void tick(false), POLL_INTERVAL_MS)
  window.addEventListener('focus', () => void tick(true))
  document.addEventListener('visibilitychange', () => {
    if (document.visibilityState === 'visible') void tick(true)
  })
}
