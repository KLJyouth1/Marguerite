/**
 * Hardcoded boot-orchestra script — the visual shell sequence shown after
 * mount when splash tier is `full`. Pure presentation data; not gateway truth.
 */

export type BootNodeKind = 'agent' | 'subagent' | 'tool' | 'memory' | 'retrieval' | 'knowledge'

export interface BootNode {
  id: string
  kind: BootNodeKind
  label: string
  detail: string
  /** polar placement: angle degrees, radius 0..1 */
  angle: number
  radius: number
}

export interface BootLogLine {
  id: string
  text: string
  delayMs: number
}

export const BOOT_NODES: BootNode[] = [
  { id: 'lead', kind: 'agent', label: 'Lead Agent', detail: 'orchestrating', angle: -90, radius: 0.78 },
  { id: 'arch', kind: 'subagent', label: 'Architect', detail: 'planning', angle: -30, radius: 0.82 },
  { id: 'build', kind: 'subagent', label: 'Builder', detail: 'coding', angle: 30, radius: 0.82 },
  { id: 'review', kind: 'subagent', label: 'Reviewer', detail: 'verifying', angle: 90, radius: 0.78 },
  { id: 'tools', kind: 'tool', label: 'Tool Runtime', detail: '12 adapters', angle: 150, radius: 0.84 },
  { id: 'mem', kind: 'memory', label: 'Memory', detail: 'episodic + semantic', angle: 210, radius: 0.8 },
  { id: 'retr', kind: 'retrieval', label: 'Retrieval', detail: 'hybrid search', angle: 250, radius: 0.86 },
  { id: 'kb', kind: 'knowledge', label: 'Knowledge', detail: 'graph online', angle: 310, radius: 0.82 },
]

// `BOOT NN/06` stage names mirror the case-4 "BUILD 01/15" progress narrative:
// each line tells the user the shell is genuinely walking through subsystems,
// at the ~120-260ms staggered log cadence. This is presentation timing, NOT
// gateway readiness truth — the `ready` gate still only opens on its own hold.
//
// 端口不写死：控制台由网关自己托管，`location.port` 才是用户此刻连着的那一个。
// 此前固定成 `:18790`，一旦网关以非默认端口起（CLI 的 `gateway --port`）就在说谎。
const gatewayEndpoint =
  typeof window !== 'undefined' && window.location && window.location.port
    ? `gateway :${window.location.port} attached`
    : 'gateway attached'

export const BOOT_LOG: BootLogLine[] = [
  { id: 'l1', text: 'BOOT 01/06 · dual-engine core online', delayMs: 120 },
  { id: 'l2', text: `BOOT 02/06 · ${gatewayEndpoint}`, delayMs: 380 },
  { id: 'l3', text: 'BOOT 03/06 · agent fleet + subagents linked', delayMs: 640 },
  { id: 'l4', text: 'BOOT 04/06 · tool runtime attached · token-efficient path', delayMs: 900 },
  { id: 'l5', text: 'BOOT 05/06 · memory · retrieval · knowledge warm', delayMs: 1160 },
  { id: 'l6', text: 'BOOT 06/06 · workspace standing by', delayMs: 1420 },
]

/**
 * Boot-orchestra display window — the single source of truth for its timing.
 *
 * 为什么是 1.5s–3s（2026-11-02 改造，替代旧的 10s–30s）：
 *   · 旧值「最短 10s」把「从加载到可点击」拖到约 17s（首启实测），全屏层还拦截
 *     了所有点击 —— 这是 P2 可用性缺陷，本次按「1s 内可交互 / 最长 3s 自动淡出」重定。
 *   · 最短 1.5s —— 节点点灯（≤0.93s）与末条日志（1.42s）刚好走完；网关若已就绪
 *     就在此收尾，不再空等。
 *   · 最长 2.5s —— 淡出耗时 0.3s（BOOT_ORCHESTRA_EXIT_MS），整层在 2.8s 内消失，
 *     给主线程抖动留出 0.2s 余量，用户可见的最长停留不超过 3s；网关始终不就绪也照样
 *     淡出（不再拦截点击，只打一条 console.warn 便于诊断）。
 *   · 用户显式跳过（Enter / Esc / 跳过按钮 / 继续按钮）不受这两个数字约束，立即进入。
 *   · 第二次启动不再播放：localStorage 记录首次播放；在 Appearance 重新选择「完全」
 *     会清掉该记录以便重播。
 */
export const BOOT_ORCHESTRA_MIN_MS = 1_500
/** Fade-out duration in JS; kept just above the CSS `--dur-enter` (280ms). */
export const BOOT_ORCHESTRA_EXIT_MS = 300
/** Auto-dismiss (fade start) — the overlay is gone before the 3s budget. */
export const BOOT_ORCHESTRA_MAX_MS = 2_500

export const BOOT_ORCHESTRA_SEEN_KEY = 'marguerite-boot-orchestra-seen'

/**
 * 首启门控（2026-11-02 收口）：`/splash` 路由级启动页与 BootOrchestra 合并成一条。
 *
 * 规则：
 *   1. 首启只出现一次 —— 持久标记 `BOOT_SPLASH_SEEN_KEY`（localStorage，跨启动保留）；
 *   2. 老用户不播放 —— 已有 `Marguerite-last-route` 的 profile 视为老用户，
 *      直接把两个标记补齐后进入工作区（升级后不额外拦一次）；
 *   3. 同一 boot 内 splash 已播 → BootOrchestra 不再叠加（否则 2.3s + 2.5s 超出 3s 预算）。
 *
 * 为什么「本 boot 已播」用模块级变量而不是 sessionStorage：
 *   WebView2 桌面壳的 sessionStorage 会跨启动保留（仓库既有结论，见 sharedRoutes
 *   旧注释），拿它当 per-boot 标记会让 BootOrchestra 永久消失；模块变量随页面
 *   加载重置，语义恰好是「这一次启动」。
 */
export const BOOT_SPLASH_SEEN_KEY = 'marguerite-boot-splash-seen'

let splashRanInThisBoot = false

function readFlag(key: string): boolean {
  try {
    return localStorage.getItem(key) === '1'
  } catch {
    return false
  }
}

function writeFlag(key: string): void {
  try {
    localStorage.setItem(key, '1')
  } catch {
    /* private mode：标记写不进去时按「已看过」处理不了，只能下次再判断 */
  }
}

export function hasSeenSplash(): boolean {
  return readFlag(BOOT_SPLASH_SEEN_KEY)
}

export function markSplashSeen(): void {
  writeFlag(BOOT_SPLASH_SEEN_KEY)
}

export function markBootOrchestraSeen(): void {
  writeFlag(BOOT_ORCHESTRA_SEEN_KEY)
}

export function markSplashRanThisBoot(): void {
  splashRanInThisBoot = true
}

export function splashRanThisBoot(): boolean {
  return splashRanInThisBoot
}

/**
 * 路由 `/` 的唯一首启判定。纯逻辑 + 标记副作用，便于单测：
 *   · 已看过 splash → workspace（不再播任何启动层）；
 *   · 首次但已有 last-route（老用户迁移）→ 补标记，workspace；
 *   · 首次且无任何使用痕迹 → splash（且只此一次）。
 */
export function resolveBootGate(hasLastRoute: boolean): 'splash' | 'workspace' {
  if (hasSeenSplash()) return 'workspace'
  if (hasLastRoute) {
    markSplashSeen()
    markBootOrchestraSeen()
    return 'workspace'
  }
  return 'splash'
}
