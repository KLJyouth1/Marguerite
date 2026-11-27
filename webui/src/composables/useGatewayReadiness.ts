// useGatewayReadiness — unified gateway readiness state.
//
// Problem: the topbar conn-pill shows green "CONNECTED" the moment the
// WebSocket is up, but the gateway might still need an API key, have a
// missing env var, or be mid-config. Users see green and think "I can chat
// now" — then the first turn fails with api_key_missing.
//
// This composable merges two independent signals into one readiness state:
//
//   1. WebSocket transport state (rpcStore.state):
//      'disconnected' | 'connecting' | 'connected'
//
//   2. Gateway business readiness (onboarding.status via useReadinessSummary):
//      needsAction (true when needsOnboarding or llmSource === 'missing_env')
//
// Unified readiness:
//   'disconnected'   — WS down; pill red
//   'connecting'     — WS connecting; pill yellow (pulsing)
//   'preview_only'   — WS up but only the Python preview backend is listening
//                      (no Rust core: `/api/health` is 404); pill neutral, NOT red
//                      and NOT green — see the probe below.
//   'not_ready'      — WS up, core is running, but the gateway needs config; yellow
//   'ready'          — WS up and gateway configured; pill green
//
// 为什么要有 'preview_only'：`/api/health` 是 Rust core 的真相来源，pyengine 网关
// 没有这个路由。把「只有预览后端」显示成红色的「未就绪」是假故障（用户去点重启
// 也修不好），显示成绿色则是假成功（发送会失败）。所以单独一档，如实说明。
//
// The composable is a thin wrapper over useRpcCall('onboarding.status') +
// useReadinessSummary, so it reuses the same RPC path and cross-component
// invalidation pattern as SidebarSetupBanner and OnboardingOverlay.
//
// ---------------------------------------------------------------------------
// KNOWN ISSUE (recorded 2026-09-22) — re-audited + fixed 2026-09-27:
//
// This composable is called from two places — `App.vue` (topbar conn-pill) and
// `components/ModeHintBar.vue` (rendered by the lazily-mounted `ChatView`).
// Each call built its own state, and on a live page the two disagreed:
//
//   .conn-pill     -> "Ready"
//   .mode-hint-bar -> "Initializing · The gateway is loading its runtime
//                     configuration..."
//
// A module-level singleton was tried and **did not work**; a Pinia store was
// tried and flipped the topbar to a permanent `Connecting` (a user-visible
// regression), so it was reverted.
//
// Re-audit evidence (2026-09-27):
//   * Original premise "Vite duplicates this module into several chunks" no
//     longer holds. `webui/dist/assets/*.js.map` shows the module sources
//     `composables/useGatewayReadiness.ts`, `composables/useRpc.ts` and
//     `composables/setup/useReadinessSummary.ts` each appear in a SINGLE chunk
//     (`index-*.js`); `sessionBootstrapAdmission.ts` is its own shared chunk.
//     The lazily-loaded `ChatView-*.js` imports them from `index-*.js`.
//   * The real, still-present defect is that `useGatewayReadiness()` builds a
//     FRESH state machine per call site (its own `useRpcCall('onboarding.status')`,
//     its own `loading`/`status` refs, its own `invalidate` watcher). So App's
//     instance and ModeHintBar's instance are independent and can legitimately
//     render different labels in the same frame — e.g. App's fetch resolves to
//     `ready` while ModeHintBar's gated fetch is still in flight (`connecting`).
//     `useRpcCall` coalesces the transport call, but each instance still keeps
//     its own `loading`/`status`, so the divergence survives the coalescing.
//
// Fix: a single runtime instance owned by the always-mounted `App.vue`,
// published through `provide`/`inject` with a STRING key (a Symbol would also
// work, but the string key is deliberate: it is immune to any future per-chunk
// module duplication because provide/inject walk the component instance tree,
// which is orthogonal to the bundler). `useGatewayReadiness()` now injects that
// instance and only falls back to a local one when no provider exists (e.g. a
// standalone panel mounted outside the app shell).
// ---------------------------------------------------------------------------

import {
  computed,
  inject,
  onUnmounted,
  provide,
  ref,
  watch,
  type ComputedRef,
  type Ref,
} from 'vue'
import { useRpcStore } from '@/stores/rpc'
import { useRpcCall } from '@/composables/useRpc'
import {
  onReadinessInvalidated,
  useReadinessSummary,
  type ReadinessStatus,
} from '@/composables/setup/useReadinessSummary'
import { readinessRpcCallOptions } from '@/composables/chat/sessionBootstrapAdmission'

export type GatewayReadiness = 'disconnected' | 'connecting' | 'preview_only' | 'not_ready' | 'ready'

/**
 * `/api/health` 的结论：
 * - `core`    —— 200 且回 JSON（Rust core 在跑）
 * - `preview` —— 404（这个监听口只有 pyengine 预览后端）
 * - `unknown` —— 探测失败/语义不明；保持原有判定，不凭猜测下结论
 */
export type CoreHealth = 'unknown' | 'core' | 'preview'

export interface GatewayReadinessState {
  /** Unified readiness — use for conn-pill CSS class and label. */
  readiness: ComputedRef<GatewayReadiness>
  /** Whether the gateway is fully ready for chat (WS up + config done). */
  isReady: ComputedRef<boolean>
  /** True when only the Python preview backend is listening (no Rust core). */
  isPreviewOnly: ComputedRef<boolean>
  /** Raw onboarding.status data, if loaded. */
  status: Ref<ReadinessStatus | null>
  /** True while the readiness RPC is in flight. */
  loading: Ref<boolean>
  /** Re-fetch onboarding.status now (e.g. after a save). */
  refresh: () => Promise<void>
}

/**
 * provide/inject key for the single shared readiness instance. A plain string
 * constant is used on purpose: unlike a module-scope singleton it cannot be
 * duplicated by the bundler because injection walks the component instance
 * tree.
 */
export const GATEWAY_READINESS_KEY = 'marguerite:gateway-readiness'

/** 就绪判定的输入（纯函数入参，便于穷举分支单测）。 */
export interface GatewayReadinessInput {
  /** WS 传输状态。 */
  wsState: 'disconnected' | 'connecting' | 'connected'
  /** `/api/health` 的结论。 */
  coreHealth: CoreHealth
  /** onboarding.status 是否在飞。 */
  loading: boolean
  /** onboarding.status 是否已拿到。 */
  hasStatus: boolean
  /** onboarding.status 认为还需要配置。 */
  needsAction: boolean
}

/**
 * 统一就绪态判定。顺序即语义优先级：
 * 传输没通 > 只有预览后端 > 首次读取未完成 > 需要配置 > 就绪。
 *
 * `hasStatus === false` 返回 'connecting' 而不是 'not_ready'：'not_ready' 是在
 * **断言**用户没配置，拿不到状态时我们没有这个证据；'connecting' 只表示「还没确认」。
 */
export function classifyGatewayReadiness(input: GatewayReadinessInput): GatewayReadiness {
  if (input.wsState === 'disconnected') return 'disconnected'
  if (input.wsState === 'connecting') return 'connecting'
  if (input.coreHealth === 'preview') return 'preview_only'
  if (input.loading && !input.hasStatus) return 'connecting'
  if (!input.hasStatus) return 'connecting'
  if (input.needsAction) return 'not_ready'
  return 'ready'
}

function createGatewayReadiness(): GatewayReadinessState {
  const rpc = useRpcStore()

  const { data: status, loading, execute } = useRpcCall<ReadinessStatus>(
    'onboarding.status',
    undefined,
    // 用 readiness 专用的 45s + reject，而不是 optionalSession 的 10s + reconnect。
    // 原因见 readinessRpcCallOptions 的注释：10s 超时撞上最长 30s 的 canary 会导致
    // 「超时→断连→重连→再超时」的自我维持循环，界面永久「连接中」。
    { callOptions: readinessRpcCallOptions },
  )
  const { needsAction } = useReadinessSummary(status)

  const coreHealth = ref<CoreHealth>('unknown')

  /**
   * 探测 `/api/health`，把「只有 pyengine 预览后端」与「Rust core 在跑」分开。
   *
   * 只看状态码 + 是否 JSON：`200` 且回 JSON = core；`404` = 这个监听口没有 core。
   * 被 SPA/代理兜底成 200 HTML 的情况一律记 unknown —— 不拿猜测当结论。
   */
  async function probeCoreHealth(): Promise<void> {
    if (typeof fetch !== 'function') return
    try {
      const response = await fetch('/api/health', { headers: { Accept: 'application/json' } })
      if (response.status === 404) {
        coreHealth.value = 'preview'
        return
      }
      if (!response.ok) {
        coreHealth.value = 'unknown'
        return
      }
      const body = await response.json().catch((error) => {
        console.warn('[F10] swallowed error at webui/src/composables/useGatewayReadiness.ts:189', error)
        return null
      })
      coreHealth.value = body && typeof body === 'object' ? 'core' : 'unknown'
    } catch {
      coreHealth.value = 'unknown'
    }
  }

  const readiness = computed<GatewayReadiness>(() => classifyGatewayReadiness({
    wsState: rpc.state,
    coreHealth: coreHealth.value,
    loading: loading.value,
    hasStatus: Boolean(status.value),
    needsAction: needsAction.value,
  }))

  const isReady = computed(() => readiness.value === 'ready')
  const isPreviewOnly = computed(() => readiness.value === 'preview_only')

  // Cross-component sync: when a save hot-applies config, invalidateReadiness()
  // fires; re-fetch so the pill transitions to green without a page reload.
  let readinessPending = false

  function flushReadiness() {
    if (readinessPending || loading.value) return
    readinessPending = true
    void execute().finally(() => { readinessPending = false })
  }

  const stopReadinessSync = onReadinessInvalidated(() => {
    readinessPending = true
    flushReadiness()
  })

  watch(
    [() => rpc.isConnected, loading],
    ([connected, busy]) => {
      if (connected && !busy) flushReadiness()
    },
    { flush: 'sync' },
  )

  // 连上/重连时确认「这个监听口有没有 core」。断开即清空结论，避免拿旧结论染色。
  watch(
    () => rpc.isConnected,
    connected => {
      if (connected) void probeCoreHealth()
      else coreHealth.value = 'unknown'
    },
    { immediate: true },
  )

  // The composable is used in App.vue which lives for the whole session;
  // stop the listener on unmount to be safe.
  onUnmounted(stopReadinessSync)

  async function refresh(): Promise<void> {
    readinessPending = false
    await execute()
    await probeCoreHealth()
  }

  return {
    readiness,
    isReady,
    isPreviewOnly,
    status,
    loading,
    refresh,
  }
}

/**
 * Build THE single readiness instance and publish it to the component subtree.
 * Must be called once, in the always-mounted root component (`App.vue`).
 */
export function provideGatewayReadiness(): GatewayReadinessState {
  const state = createGatewayReadiness()
  provide(GATEWAY_READINESS_KEY, state)
  return state
}

/**
 * Consume the shared readiness instance provided by `provideGatewayReadiness()`.
 * Falls back to a local instance only when no provider is present (standalone
 * mounts outside the app shell), so no call site ever crashes.
 */
export function useGatewayReadiness(): GatewayReadinessState {
  const provided = inject<GatewayReadinessState | null>(GATEWAY_READINESS_KEY, null)
  return provided ?? createGatewayReadiness()
}

/**
 * 可空版本：只读共享实例，**不**在缺少 provider 时新建。
 *
 * 给「可能被单独挂载」的叶子组件用（组件测试、Storybook 式挂载）：没有 provider
 * 时返回 null，调用方按「不知道」处理即可，不会去触发 RPC。
 */
export function useOptionalGatewayReadiness(): GatewayReadinessState | null {
  return inject<GatewayReadinessState | null>(GATEWAY_READINESS_KEY, null)
}
