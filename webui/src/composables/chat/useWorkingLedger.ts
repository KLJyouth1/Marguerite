// 认知控制面 P1：工作账本（Goal / Core / Verified / Open / Next）的只读快照。
//
// 数据源是网关的 `harness.working_ledger`：编排器在每个**非 fast 档回合**结束时把
// 「已核验到哪」投影成账本，并按会话留在网关进程内。这里只在三个时刻各拉一次：
//   1. 会话切换（切换后旧会话的账本不得残留）；
//   2. 一个回合收口（isStreaming 由 true 变 false）；
//   3. 冷启动补拉 —— 网关的方法清单要等 hello 帧才到，首帧之前 supportsMethod 为 false。
// 不订阅、不轮询：账本是回合级状态，回合中间不会变。
//
// 账本只是观测面 —— 读取失败保留上一次快照并静默，绝不打断对话。
import { computed, ref, watch, type Ref } from 'vue'

import { useRpcStore } from '@/stores/rpc'

export type LedgerProgress = 'verified' | 'partial' | 'unverified' | 'gate_passed' | 'blocked'

/** 账本只会出现在非 fast 档回合，所以这里没有 `fast`。 */
export type LedgerTier = 'full' | 'loop'

export interface LedgerVerifiedEntry {
  checker: string
  summary: string
  coverage: string
}

/** 五槽账本本体。字段名与 Rust 侧 `WorkingLedger` 的 camelCase 序列化一一对应。 */
export interface WorkingLedgerData {
  passTier: LedgerTier
  status: LedgerProgress
  goal: string
  core: string[]
  verified: LedgerVerifiedEntry[]
  open: string[]
  next: string | null
  coverage: { verified: number; required: number } | null
}

export interface WorkingLedgerSnapshot {
  session: string
  turnSeq: number
  atMs: number
  ledger: WorkingLedgerData
  rendered: string
}

type WorkingLedgerResponse = Partial<WorkingLedgerSnapshot> & {
  ok?: boolean
  available?: boolean
  reason?: string
}

function isSnapshot(value: WorkingLedgerResponse): value is WorkingLedgerSnapshot {
  return Boolean(value.available && value.ledger)
}

export function useWorkingLedger(
  sessionKey: Readonly<Ref<string>>,
  isStreaming: Readonly<Ref<boolean>>,
) {
  const rpc = useRpcStore()
  const snapshot = ref<WorkingLedgerSnapshot | null>(null)
  // 请求代次：会话切换与回合收口可能紧挨着触发，只接受最后一次请求的结果。
  let generation = 0

  // 网关是否声明了这条只读 RPC。方法清单在 hello 帧到达后才填充，所以必须是响应式的。
  const ledgerReadable = computed(() =>
    typeof rpc.supportsMethod === 'function' ? rpc.supportsMethod('harness.working_ledger') : true,
  )

  async function load(): Promise<void> {
    if (!ledgerReadable.value) return
    const key = sessionKey.value
    const requestGeneration = ++generation
    if (!key) {
      snapshot.value = null
      return
    }
    try {
      const data = await rpc.call<WorkingLedgerResponse>('harness.working_ledger', { session: key })
      if (requestGeneration !== generation || key !== sessionKey.value) return
      snapshot.value = isSnapshot(data) ? data : null
    } catch (error) {
      // 账本是观测面：读取失败保留上一次快照，不打断对话。
      console.warn('[working-ledger] 读取失败，保留上一次快照', error)
    }
  }

  watch(
    sessionKey,
    () => {
      snapshot.value = null
      void load()
    },
    { immediate: true },
  )
  watch(isStreaming, (streaming, wasStreaming) => {
    if (wasStreaming && !streaming) void load()
  })
  watch(ledgerReadable, (readable, wasReadable) => {
    if (readable && !wasReadable) void load()
  })

  return { ledger: snapshot, reload: load }
}
