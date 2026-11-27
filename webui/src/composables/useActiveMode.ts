// Shared runtime-mode state (upgrade-masterplan §5).
//
// The Rust gateway broadcasts `mode.changed` on every `mode.switch`
// (core/src/events/bus.rs → envelope → gateway/events.rs maps it to
// `session.event.mode.changed`). Historically only ControlCenterView polled
// `mode.get` on a 12s timer, so a mode switch never propagated to the top bar,
// sidebar, or any other open view until the next poll tick.
//
// App.vue calls `initActiveMode()` once on mount and `disposeActiveMode()` on
// unmount; every view that needs to react to a mode change reads the same state.
//
// ---------------------------------------------------------------------------
// WHY THE STATE LIVES IN A PINIA STORE (`@/stores/activeMode`), NOT HERE
// ---------------------------------------------------------------------------
// A module-level `ref` does NOT work in this codebase. `webui/` is route-lazy
// loaded and bundles this module into multiple chunks — verified in
// `webui/dist`:
//   * `session.event.mode.changed` (this module's hydrate + subscribe) appears
//     ONLY in `index-*.js`;
//   * `MODE_KINDS`'s `omni_transcend` appears in BOTH `index-*.js` and
//     `ChatView-*.js`.
// So the module has two copies and a module-level `ref(null)` has two
// instances. `initActiveMode()` runs from App.vue (main chunk) and hydrates
// only the main chunk's copy; `ModeHintBar` (inside the lazy `ChatView` chunk)
// reads its own copy, stays `null` forever, and renders
// "Initializing · The gateway is loading its runtime configuration…"
// while the topbar — reading the hydrated copy — shows the correct state.
//
// This is the same class of bug that made gateway readiness look inconsistent.
// Pinia hangs its state off the app instance, so it is genuinely shared.
//
// `activeMode` is exposed as a **computed returning the store's ref**, which
// keeps the existing `activeMode.value` call sites working unchanged while the
// underlying state is the shared one.

import { computed } from 'vue'
import { useRpcStore } from '@/stores/rpc'
import {
  MODE_KINDS,
  normalizeModeKind,
  normalizeModePayload,
  useActiveModeStore,
  USER_MODE_META,
  USER_MODE_INTENSITY,
  USER_MODE_WORKING,
  userModeKeyForKind,
  userModeInfoFor,
  type ModePayload,
  type UserModeInfo,
} from '@/stores/activeMode'

export { MODE_KINDS, normalizeModeKind, USER_MODE_META, USER_MODE_INTENSITY, USER_MODE_WORKING, userModeKeyForKind, userModeInfoFor }
export type { ModePayload, UserModeInfo }

import type { AppNotice } from '@/utils/modeNotice'

// Some consumers intentionally mount the composer as an isolated component
// (unit tests, visual harnesses, and embedders) before installing Pinia. The
// app itself always has an active Pinia instance, but the shared computed
// exports must not make those lightweight consumers crash during setup.
function activeModeStoreOrNull() {
  try {
    return useActiveModeStore()
  } catch {
    return null
  }
}

/**
 * Shared, cross-chunk reactive ref of the active runtime mode.
 *
 * Writable on purpose: it delegates both directions to the Pinia store, so
 *   * readers in any chunk see the same value (the store is app-scoped), and
 *   * existing writers/tests keep using `activeMode.value = …` unchanged.
 * A plain module-level `ref` here would give each chunk its own instance — the
 * exact bug this refactor fixes (see the header comment).
 */
export const activeMode = computed({
  get: () => activeModeStoreOrNull()?.mode ?? null,
  set: (value: ModePayload | null) => {
    const store = activeModeStoreOrNull()
    if (store) store.mode = value
  },
})

/** Who requested the last change (broadcast payload's `from`). */
export const lastChangedFrom = computed(() => activeModeStoreOrNull()?.lastChangedFrom ?? null)

/** 当前 3×3 用户模式格位（来自 `mode.get.userMode`），未 hydrate 时为 null。 */
export const activeUserMode = computed<UserModeInfo | null>(
  () => activeModeStoreOrNull()?.mode?.userMode ?? null,
)

/**
 * Last `mode.switch` failure, or `null`. Read by the top-bar badge to show an
 * honest error instead of silently keeping the old mode.
 */
export const switchError = computed(() => activeModeStoreOrNull()?.switchError ?? null)

/**
 * 最近一次切换附带的告知（别名迁移等）。与 `switchError` 是两条独立的线：
 * 一个是「失败了」，一个是「成功了但发生了别的事」，顶栏分开渲染。
 */
export const switchNotice = computed<AppNotice | null>(
  () => activeModeStoreOrNull()?.switchNotice ?? null,
)

/** True while a `mode.switch` round-trip is in flight (drives the badge busy state). */
export const switching = computed(() => activeModeStoreOrNull()?.switching ?? false)

let unsubscribe: (() => void) | null = null
/** Transport-state listener used only while waiting for the first `connected`. */
let stateUnsub: (() => void) | null = null
let initialised = false

function applyMode(to: string) {
  // The broadcast payload carries `to` = new mode kind. Reconcile the shared
  // ref so subscribers re-render without waiting for a poll. Also refresh the
  // 3×3 grid highlight via the canonical reverse map (Rust default_user_mode_for).
  const store = useActiveModeStore()
  const userMode = userModeInfoFor(userModeKeyForKind(to))
  store.mode = {
    ...(store.mode ?? {}),
    kind: to,
    mode: to,
    ...(userMode ? { userMode } : {}),
  }
}

/**
 * Water the shared mode once, then subscribe to live `mode.changed` frames.
 *
 * ⚠️ HYDRATION MUST WAIT FOR THE TRANSPORT (this was a real bug, do not "simplify" it):
 * `App.vue` calls this from `onMounted`, which runs while `rpc.state` is still
 * `'disconnected'` — the socket only starts connecting in `useRpcStore.init()`.
 * The original implementation fired `void rpc.call('mode.get')` immediately and
 * swallowed the rejection with `.catch(() => undefined)`. Measured consequence:
 * **`mode.get` never even left the browser** (0 frames sent), `activeMode` stayed
 * `null` forever, and the UI showed:
 *   - `.mode-badge` -> `mode-badge__dot--unknown` with an empty label
 *   - `.mode-hint-bar` -> "Initializing · The gateway is loading its runtime configuration…"
 * while the topbar (whose own RPC calls are readiness-gated) correctly said "Ready".
 *
 * So: hydrate once the socket reports `connected`, and if the call still fails,
 * say so instead of pretending the gateway has no mode.
 */
export function initActiveMode(): void {
  if (initialised) return
  initialised = true
  const rpc = useRpcStore()
  const store = useActiveModeStore()

  let hydrated = false

  const hydrate = () => {
    if (hydrated) return
    hydrated = true
    rpc
      .call<ModePayload>('mode.get', {})
      .then((md) => {
        // 归一化：老网关可能只回 kind，或字段命名不一致；不让 UI 拿到半截载荷。
        const payload = normalizeModePayload(md)
        if (payload) store.mode = payload
        else console.warn('[activeMode] mode.get returned an empty payload')
      })
      .catch((err: unknown) => {
        // No longer silent: a failed hydration leaves the badge/mode bar empty,
        // which previously had no visible cause at all.
        console.warn(
          '[activeMode] mode.get hydration failed:',
          err instanceof Error ? err.message : String(err),
        )
      })
  }

  // Already connected (this is the common case when the app is re-entered).
  if (rpc.isConnected) {
    hydrate()
  } else {
    // Otherwise wait for the transport, mirroring useRpcCall's readiness gating.
    const stop = rpc.on('_state', (s: string) => {
      if (s === 'connected') {
        stop()
        hydrate()
      }
    })
    stateUnsub = stop
  }

  // Core maps `mode.changed` → `session.event.mode.changed` (gateway/events.rs).
  unsubscribe = rpc.on('session.event.mode.changed', (frame: unknown) => {
    const to =
      (frame as { payload?: { to?: string } })?.payload?.to ??
      (frame as { to?: string })?.to
    // 事件路径同样携带 notice：只接回包路径的话，别的客户端切换时这条提示就丢了
    // （本机切换也有两条路径，事件先到时就看不到提示）。
    const notice = (frame as { payload?: { notice?: AppNotice } })?.payload?.notice
    if (notice) store.switchNotice = notice
    if (typeof to === 'string' && to) {
      store.lastChangedFrom =
        (frame as { payload?: { from?: string } })?.payload?.from ?? null
      applyMode(to)
    }
  })
}

/** Tear down both the state listener and the frame subscription. */
export function disposeActiveMode(): void {
  unsubscribe?.()
  unsubscribe = null
  stateUnsub?.()
  stateUnsub = null
  initialised = false
}

/**
 * Build the `mode.switch` payload for one of its two axes.
 *
 * ⚠️ `userMode` and `kind` are two ORTHOGONAL axes of the SAME RPC — this is not
 * a typo and they must never be merged into a single parameter:
 *   · `userMode` — a 3×3 grid slot (e.g. `standard_doit`). The gateway derives
 *     the runtime execution kind through `from_user_mode`.
 *   · `kind`     — the legacy runtime kind (e.g. `bloom`). Kept for callers /
 *     older gateways that already speak the execution tier directly.
 * Each call sends exactly ONE key, so a consumer that reads the wrong axis
 * fails loudly instead of receiving a silently blended payload. If a third axis
 * is ever added, register it here — that keeps both shapes in one reviewable
 * place instead of drifting across two call sites.
 */
function buildModeSwitchPayload(
  axis: { userMode: string } | { kind: string },
): Record<string, string> {
  return 'userMode' in axis
    ? { userMode: axis.userMode }
    : { kind: axis.kind }
}

/**
 * Switch the runtime mode — honestly.
 *
 * T05 (P1-3): the previous implementation was **optimistic** — it wrote the new
 * kind into the shared badge *before* awaiting `mode.switch` and swallowed every
 * failure with `catch { return null }`. So when the gateway rejected the switch
 * (the classic case being the underscore/hyphen name drift) the badge flipped to
 * a mode that was never active and no error was shown: the UI lied.
 *
 * Now the badge only changes once the gateway confirms. On failure the previous
 * mode is kept and `switchError` is exposed so the badge can say so.
 */

/**
 * Switch via the 3×3 grid: send `{ userMode }` so the gateway derives the
 * runtime execution kind through `from_user_mode`. Same honest semantics as
 * `switchActiveMode` — no optimistic write; a broadcast `mode.changed` refines it.
 */
export async function switchUserMode(key: string): Promise<ModePayload | null> {
  const rpc = useRpcStore()
  const store = useActiveModeStore()
  if (store.switching) return null
  store.switching = true
  store.switchError = null
  store.switchNotice = null
  try {
    const r = await rpc.call<ModePayload>('mode.switch', buildModeSwitchPayload({ userMode: key }))
    // 网关的 `mode.switch` 把 `userMode` 回成**字符串**（mode.get 回对象）。
    // 必须归一化，否则 store 里的 userMode 变成裸字符串，胶囊/网格/发送门禁
    // 三处同时读不到 key（真机：切到「标准·执行」后仍按「标准·方案」拒发）。
    const payload = normalizeModePayload(r)
    if (payload) store.mode = payload
    else {
      const userMode = userModeInfoFor(key)
      if (userMode) store.mode = { ...(store.mode ?? {}), userMode }
    }
    // 回包顶层的 notice：别名迁移等告知。没有就是没有（写 null，界面不出现空行）。
    store.switchNotice = payload?.notice ?? null
    return payload
  } catch (err) {
    store.switchError = err instanceof Error ? err.message : String(err)
    return null
  } finally {
    store.switching = false
  }
}

export async function switchActiveMode(kind: string): Promise<ModePayload | null> {
  const rpc = useRpcStore()
  const store = useActiveModeStore()
  // Ignore re-entrant clicks while a switch is already in flight.
  if (store.switching) return null
  store.switching = true
  store.switchError = null
  store.switchNotice = null
  try {
    const r = await rpc.call<ModePayload>('mode.switch', buildModeSwitchPayload({ kind }))
    // Only reflect the change AFTER the gateway confirms it. A broadcast
    // `mode.changed` will refine the payload; when `mode.switch` returns no
    // body we still fall back to the requested kind because the call succeeded.
    const payload = normalizeModePayload(r)
    if (payload) store.mode = payload
    else applyMode(kind)
    store.switchNotice = payload?.notice ?? null
    return payload
  } catch (err) {
    // Honest failure: keep the previous mode and surface the reason.
    store.switchError = err instanceof Error ? err.message : String(err)
    return null
  } finally {
    store.switching = false
  }
}

export function useActiveMode() {
  return {
    activeMode,
    activeUserMode,
    lastChangedFrom,
    switchError,
    switchNotice,
    switching,
    initActiveMode,
    disposeActiveMode,
    switchActiveMode,
    switchUserMode,
  }
}
