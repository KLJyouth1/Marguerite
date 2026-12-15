// 编排成员的活性卡片（REQ-RUN-03：名称 / 状态 / 开始时间 / 当前步骤 / 最后心跳 /
// 已耗时 / 判定依据缺一不可）。
//
// 为什么单独一个 composable，而不是塞进 OrchestrationRunCard：
//   · 卡片是纯展示组件（单测里不装 pinia 也能挂），拉数不该破坏这一点；
//   · `run.liveness.list` 一次返回整个会话**未收口**的 run，按 member id 归组即可
//     在成员行上显示「最后心跳 / 判定依据」，不必为每个成员打一次 get。
//
// 诚实边界：
//   · 列表默认只含未收口的 run —— 已终态成员不在列表里，行上就**不显示**心跳
//     （不写「0s」，也不写「—」冒充「没有心跳」：是「本次没有这张卡」）；
//   · 读失败时保留上一份真实快照并留错误，不把「读不到」画成「没有卡」；
//   · 完整单卡（含终止动作）仍在成员详情里按需 `run.liveness.get` 取。
import { getCurrentInstance, onBeforeUnmount, ref, watch } from 'vue'
import { useRpcStore } from '@/stores/rpc'
import type { OrchestrationRun } from './useOrchestrationRuns'

/** `run.liveness.list` / `run.liveness.get` 的状态卡（只声明本面真正读到的字段）。 */
export interface OrchestrationLivenessCard {
  runId?: string
  state?: string | null
  isTerminal?: boolean
  verdict?: string | null
  startedAtMs?: number | null
  lastHeartbeatAtMs?: number | null
  heartbeatAgeSeconds?: number | null
  silenceSeconds?: number | null
  thresholdMs?: number | null
  stallCode?: string | null
  stallReason?: string | null
  step?: number | null
  stepsTotal?: number | null
  evidenceSummary?: string[] | null
  noEvidence?: boolean
  actions?: string[] | null
  [key: string]: unknown
}

/** 心跳刷新间隔：监管器自己按秒级心跳，5s 足够看出「停住了」，又不至于打满网关。 */
const POLL_MS = 5000

export function useOrchestrationLiveness(
  sessionKey: { readonly value: string },
  runs: { readonly value: OrchestrationRun[] },
) {
  const rpc = useRpcStore()
  const cards = ref<Record<string, OrchestrationLivenessCard>>({})
  const error = ref('')
  let timer: ReturnType<typeof setInterval> | null = null
  let inFlight = false

  const hasRunning = () => runs.value.some(run => run.status === 'running')

  async function refresh(): Promise<void> {
    if (inFlight) return
    const session = sessionKey.value
    if (!session || !hasRunning()) return
    if (!rpc.supportsMethod('run.liveness.list')) {
      cards.value = {}
      return
    }
    inFlight = true
    try {
      const res = await rpc.call<{ ok?: boolean, cards?: unknown, message?: string, code?: string }>(
        'run.liveness.list',
        { session, limit: 50 },
      )
      // 切会话后的过期响应必须丢弃，否则会把别的会话的心跳贴到这张卡上。
      if (sessionKey.value !== session) return
      if (!res || res.ok !== true || !Array.isArray(res.cards)) {
        error.value = String(res?.message || res?.code || 'run.liveness.list failed')
        return
      }
      error.value = ''
      const memberIds = new Set<string>()
      for (const run of runs.value) for (const member of run.members) memberIds.add(member.id)
      const next: Record<string, OrchestrationLivenessCard> = {}
      for (const card of res.cards as OrchestrationLivenessCard[]) {
        const id = typeof card?.runId === 'string' ? card.runId : ''
        // 只收本会话编排成员自己的卡：主回合 / 其它后台任务的 run 不进这张表。
        if (id && memberIds.has(id)) next[id] = card
      }
      cards.value = next
    } catch (e) {
      error.value = e instanceof Error ? e.message : String(e)
    } finally {
      inFlight = false
    }
  }

  function stop(): void {
    if (!timer) return
    clearInterval(timer)
    timer = null
  }

  function start(): void {
    if (timer) return
    timer = setInterval(() => { void refresh() }, POLL_MS)
  }

  // 只有真有编排在跑时才轮询；全部收口就停表（不产生后台空转请求）。
  watch(hasRunning, (running) => {
    if (running) {
      void refresh()
      start()
    } else {
      stop()
    }
  }, { immediate: true })

  watch(() => sessionKey.value, () => {
    cards.value = {}
    error.value = ''
    if (hasRunning()) void refresh()
  })

  if (getCurrentInstance()) onBeforeUnmount(stop)

  return { cards, error, refresh }
}
