import { ref, watch, type Ref } from 'vue'
import i18n from '@/i18n'
import { useRpcStore } from '@/stores/rpc'
import { useToasts } from '@/composables/useToasts'
import type { CronRun } from '@/types/cron'

export function useCronRuns(selectedId: Ref<string | null>) {
  const rpc = useRpcStore()
  const { pushToast } = useToasts()
  const runs = ref<CronRun[]>([])
  const runsLoading = ref(false)
  const runsError = ref('')
  let requestGeneration = 0

  async function loadRuns(jobId: string) {
    const generation = ++requestGeneration
    runsLoading.value = true
    runsError.value = ''
    try {
      const data = await rpc.call<{ runs?: CronRun[] } | CronRun[]>('cron.runs', { id: jobId, limit: 10 })
      if (generation !== requestGeneration || selectedId.value !== jobId) return
      runs.value = Array.isArray(data) ? data : (data.runs || [])
    } catch (error) {
      if (generation !== requestGeneration || selectedId.value !== jobId) return
      runs.value = []
      runsError.value = error instanceof Error ? error.message : String(error)
      pushToast(`${i18n.global.t('cronSkills.jobs.errLoad')}: ${runsError.value}`, { tone: 'danger' })
    } finally {
      if (generation === requestGeneration) runsLoading.value = false
    }
  }

  watch(selectedId, (id) => {
    if (id) {
      void loadRuns(id)
    } else {
      requestGeneration += 1
      runs.value = []
      runsError.value = ''
      runsLoading.value = false
    }
  })

  return { runs, runsLoading, runsError, loadRuns }
}
