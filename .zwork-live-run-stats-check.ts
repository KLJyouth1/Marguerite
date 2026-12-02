import { computed, onMounted, onUnmounted, ref } from 'vue'
import Icon from '@/components/Icon.vue'
import { t } from '@/i18n'
import { useRpcStore } from '@/stores/rpc'
import {
  frameMatchesRun,
  isReconciled,
  normalizeBudgetFraction,
  runLive,
  type RunCountersSnapshot,
} from '@/api/liveRun'

const props = defineProps<{
  /** 监听/拉取目标 run（优先）；未传时回退到 session。两者都未传则只渲染传入的 snapshot。 */
  runId?: string
  session?: string
  /** 宿主已持有快照时直接传入（纯展示模式，组件不再取数/订阅）。 */
  snapshot?: RunCountersSnapshot | null
}>()

const counters = ref<RunCountersSnapshot | null>(props.snapshot ?? null)
const error = ref<string | null>(null)
const loading = ref(false)

const title = computed(() => String(t('agentGovernance.liveRun.title')))
const displayed = computed<RunCountersSnapshot | null>(() => props.snapshot ?? counters.value)
const reconciled = computed(() => isReconciled(displayed.value))
const budgetFraction = computed(() => normalizeBudgetFraction(displayed.value?.budget_fraction ?? null))
/** 进度条只画到 100%，数字按真实比例显示（超支如实 >100%）。 */
const budgetBarWidth = computed(() => `${Math.min(budgetFraction.value, 1) * 100}%`)
const budgetOver = computed(() => budgetFraction.value > 1)

const stats = computed(() => {
  const c = displayed.value
  if (!c) return []
  return [
    { label: String(t('agentGovernance.liveRun.llmCalls')), value: c.llm_calls },
    { label: String(t('agentGovernance.liveRun.totalTokens')), value: c.total_tokens },
    { label: String(t('agentGovernance.liveRun.promptTokens')), value: c.prompt_tokens },
    { label: String(t('agentGovernance.liveRun.completionTokens')), value: c.completion_tokens },
    { label: String(t('agentGovernance.liveRun.cacheRead')), value: c.cache_read_tokens },
  ]
})

function applyFrame(frame: unknown, meta?: { session?: string }): void {
  const f = frame as Partial<RunCountersSnapshot> | null
  const target = { runId: props.runId, session: props.session ?? meta?.session }
  if (!frameMatchesRun(f, target)) return
  counters.value = f as RunCountersSnapshot
}

let offEvent: (() => void) | null = null

onMounted(async () => {
  const rpc = useRpcStore()
  offEvent = rpc.on('session.event.run_counters', (payload: unknown, meta: unknown) =>
    applyFrame(payload, meta as { session?: string } | undefined),
  )
  if (props.snapshot != null || (!props.runId && !props.session)) return
  loading.value = true
  try {
    const result = await runLive({ runId: props.runId, session: props.session })
    if (result.ok) {
      counters.value = result.counters
    } else {
      error.value = result.reason ?? String(t('agentGovernance.liveRun.empty'))
    }
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e)
  } finally {
    loading.value = false
  }
})

onUnmounted(() => {
  offEvent?.()
  offEvent = null
})