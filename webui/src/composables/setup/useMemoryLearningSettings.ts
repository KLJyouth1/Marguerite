import { computed, ref } from 'vue'
import { useRpcStore } from '@/stores/rpc'
import { useToasts } from '@/composables/useToasts'
import { saveFailedMessage } from '@/lib/rpcErrors'

/** Config slice + status consumed by the Settings › Advanced
 *  "memory & self-learning" group. Dream and self-learning are separate
 *  opt-ins with an asymmetric linkage owned by the backend: enabling
 *  self-learning pulls dream up with it (`linked` in the patch response),
 *  disabling dream never touches self-learning. This composable only
 *  mirrors that contract — it never re-implements the linkage client-side. */

interface MemoryLearningConfig {
  memory?: { dream?: { enabled?: boolean; auto_schedule?: boolean } }
  squilla_router?: { self_learning?: { enabled?: boolean } }
}

interface PatchResponse {
  ok?: boolean
  error?: string
  restartRequired?: boolean
  linked?: string[]
  linkedLive?: boolean
}

export interface SelfLearningStatus {
  enabled?: boolean
  captureEnabled?: boolean
  trainingReachable?: boolean
  dream?: { enabled?: boolean; autoSchedule?: boolean; killSwitchActive?: boolean }
  activeModel?: { kind?: string; version?: string | null; promotedAt?: string | null }
  samples?: {
    total?: number
    highValue?: number
    requiredHighValue?: number
    complaintRate?: number
    lastCapturedAt?: string | null
    feedback?: { up?: number; down?: number; downSingle?: number }
  } | null
  gate?: {
    wouldTrain?: boolean
    reason?: string
    lastAttemptAt?: string | null
    lastTrainedAt?: string | null
    killSwitchActive?: boolean
  } | null
  lastReceipt?: { kind?: string; version?: string | null; reason?: string | null } | null
  error?: string
}

export function useMemoryLearningSettings() {
  const rpc = useRpcStore()
  const { pushToast } = useToasts()

  const loaded = ref(false)
  const loadError = ref('')
  const dreamEnabled = ref(false)
  const dreamAutoSchedule = ref(false)
  const selfLearningEnabled = ref(false)
  // True while the ON state of dream came from the linkage rather than the
  // user's own click — rendered as the "linked" (desaturated) switch state.
  const dreamLinkedOn = ref(false)
  const busy = ref(false)
  const restartRequired = ref(false)
  const status = ref<SelfLearningStatus | null>(null)
  const statusLoading = ref(false)

  // Training rides the dream cadence: on-but-unreachable is the warn state.
  const trainingPaused = computed(
    () => selfLearningEnabled.value && !(dreamEnabled.value && dreamAutoSchedule.value),
  )

  // Monotonic guard against a stale read clobbering a user toggle. load() fires
  // on every mount (the Advanced panel remounts each time its section opens),
  // and its config.get can still be in flight when the user flips a switch.
  // A toggle bumps the epoch, so a late config.get response is recognised as
  // stale and discarded instead of reverting the optimistic value — which is
  // exactly what made these switches snap back OFF after being turned on.
  let loadEpoch = 0

  async function load(): Promise<void> {
    const epoch = ++loadEpoch
    loadError.value = ''
    try {
      await rpc.waitForConnection()
      const cfg = await rpc.call<MemoryLearningConfig>('config.get')
      loaded.value = true
      if (epoch !== loadEpoch) return // superseded by a newer load() or a user edit
      dreamEnabled.value = cfg?.memory?.dream?.enabled === true
      dreamAutoSchedule.value = cfg?.memory?.dream?.auto_schedule === true
      selfLearningEnabled.value = cfg?.squilla_router?.self_learning?.enabled === true
      if (selfLearningEnabled.value) void refreshStatus()
    } catch (error) {
      if (epoch !== loadEpoch) return
      // Missing keys already have safe defaults in config.get. A rejected read
      // is a real transport/gateway failure, not evidence that learning is off.
      loadError.value = error instanceof Error ? error.message : String(error)
      pushToast(loadError.value, { tone: 'danger' })
    }
  }

  async function refreshStatus(): Promise<void> {
    if (statusLoading.value) return
    statusLoading.value = true
    try {
      status.value = await rpc.call<SelfLearningStatus>('router.selflearning.status')
    } catch {
      status.value = null
    } finally {
      statusLoading.value = false
    }
  }

  async function setSelfLearning(on: boolean): Promise<boolean> {
    if (busy.value) return false
    busy.value = true
    loadEpoch++ // invalidate any in-flight load() so it cannot revert this edit
    const prev = selfLearningEnabled.value
    selfLearningEnabled.value = on
    try {
      const res = await rpc.call<PatchResponse>('config.patch.safe', {
        patches: { 'squilla_router.self_learning.enabled': on },
      })
      if (res?.ok === false) throw new Error(res.error || 'config.patch.safe failed')
      if (res?.linked?.length) {
        // The backend enabled the dream chain alongside; mirror it.
        dreamEnabled.value = true
        dreamAutoSchedule.value = true
        dreamLinkedOn.value = true
        if (res.linkedLive === false) restartRequired.value = true
      }
      if (res?.restartRequired) restartRequired.value = true
      if (on) void refreshStatus()
      else status.value = null
      return true
    } catch (error) {
      selfLearningEnabled.value = prev
      pushToast(saveFailedMessage(error), { tone: 'danger' })
      return false
    } finally {
      busy.value = false
    }
  }

  async function setDream(on: boolean): Promise<boolean> {
    if (busy.value) return false
    busy.value = true
    loadEpoch++ // invalidate any in-flight load() so it cannot revert this edit
    const prevEnabled = dreamEnabled.value
    const prevSchedule = dreamAutoSchedule.value
    dreamEnabled.value = on
    dreamAutoSchedule.value = on
    dreamLinkedOn.value = false // the user has now touched it themselves
    try {
      const res = await rpc.call<PatchResponse>('config.patch.safe', {
        patches: { 'memory.dream.enabled': on, 'memory.dream.auto_schedule': on },
      })
      if (res?.ok === false) throw new Error(res.error || 'config.patch.safe failed')
      if (res?.restartRequired) restartRequired.value = true
      if (selfLearningEnabled.value) void refreshStatus()
      return true
    } catch (error) {
      dreamEnabled.value = prevEnabled
      dreamAutoSchedule.value = prevSchedule
      pushToast(saveFailedMessage(error), { tone: 'danger' })
      return false
    } finally {
      busy.value = false
    }
  }

  return {
    loaded,
    loadError,
    dreamEnabled,
    dreamAutoSchedule,
    dreamLinkedOn,
    selfLearningEnabled,
    trainingPaused,
    busy,
    restartRequired,
    status,
    statusLoading,
    load,
    refreshStatus,
    setSelfLearning,
    setDream,
  }
}
