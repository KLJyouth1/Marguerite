<script setup lang="ts">
/**
 * 指挥台（/deck）：一屏聚合七个真实读数面，外加一个窗口编排动作。
 *
 * 数据源全部是既有网关 RPC，本页不新造契约、不拿旧读数冒充新读数：
 *   · health             网关 / 引擎 / 侧车预检 / 写入量自观测
 *   · events.health      事件总线水位与丢帧计数
 *   · taskBall.status    任务悬浮球窗口与未读提醒
 *   · run.liveness.list  运行状态卡（stall / 无证据 / 终态 / 可执行动作）
 *   · harness.status     harness 组件、钩子、能力成熟度、台账与 problems
 *   · usage.status       token 合计、模型分布、会话行
 *   · window.monitors / window.list / window.open  多屏与窗口编排
 *   · mcp.servers.status / plugins.list / models.list / host.metrics  拓扑分组读数
 *
 * 诚实纪律：
 *   · 每个源独立降级 —— 一个 RPC 挂住只让那张卡变红，其余照常渲染；
 *   · 方法表里没有的方法不发注定失败的调用，直接标注「网关未声明」；
 *   · payload 自带 ok:false（如 run.liveness.list 的 LEDGER_UNAVAILABLE）按失败展示，
 *     不当成「读到了 0 条」；
 *   · `health` 每次调用都会打开三个只读库连接，按 core 的口径它只随手动刷新读取，
 *     自动刷新不碰它（卡片上写明这一点）；
 *   · 拓扑分组的状态只由真实读数推出：读不到就是 `unknown`，不把「没读到」画成「健康」。
 */
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import type { Ref } from 'vue'
import { RouterLink } from 'vue-router'
import { useI18n } from 'vue-i18n'
import Icon from '@/components/Icon.vue'
import RunGraph from '@/components/deck/RunGraph.vue'
import SystemTopology from '@/components/deck/SystemTopology.vue'
import { getGroupedNavigation } from '@/router/nav'
import type { RunGraphCard } from '@/utils/deck/runGraph'
import { buildObserveLinks } from '@/utils/deck/observeLinks'
import type { TopologyGroup, TopologyStatus } from '@/utils/deck/topology'
import { useRpcStore } from '@/stores/rpc'

type SourceStatus = 'loading' | 'ready' | 'unsupported' | 'error'
type Payload = Record<string, unknown>

interface Source<T> {
  method: string
  status: SourceStatus
  data: T | null
  error: string
  code: string
}

interface Row {
  label: string
  value: string
}

interface RunCard {
  runId: string
  parentRunId: string | null
  kind: string
  state: string
  badge: string
  stallCode: string
  silenceSeconds: number | null
  thresholdMs: number | null
  percent: number | null
  step: number | null
  stepsTotal: number | null
  noEvidence: boolean
  isTerminal: boolean
  actions: string[]
}

interface TaskBallNotice {
  session: string
  title: string
  status: string
  severity: string
}

interface MonitorRow {
  index: number
  name: string
  primary: boolean
  width: number
  height: number
  scaleFactor: number
}

interface WindowRow {
  label: string
  title: string
  route: string
  visible: boolean
  alwaysOnTop: boolean
  monitor: number | null
}

/** 运行状态卡一次取多少条：与 EngineHealthView 的运行诊断面板同一口径。 */
const RUN_LIMIT = 50
/** 自动刷新周期：读数面都是只读快照，15s 足够看出变化又不给网关添乱。 */
const AUTO_REFRESH_MS = 15_000
/** 会话行只展示前几条：指挥台是总览，逐行明细在 /usage。 */
const USAGE_ROW_LIMIT = 5

const { t } = useI18n()
const rpc = useRpcStore()

function makeSource<T>(method: string): Source<T> {
  return { method, status: 'loading', data: null, error: '', code: '' }
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value)
}

function textOf(value: unknown): string {
  return typeof value === 'string' ? value.trim() : ''
}

function numOf(value: unknown): number | null {
  return typeof value === 'number' && Number.isFinite(value) ? value : null
}

function errorCode(error: unknown): string {
  const code = (error as { code?: unknown } | null | undefined)?.code
  return typeof code === 'string' ? code : ''
}

function describeError(error: unknown): string {
  const code = errorCode(error)
  const message = error instanceof Error ? error.message : String(error ?? '')
  const text = message || code || t('deck.unknown')
  return code ? `${text} (${code})` : text
}

function yesNo(value: unknown): string {
  if (value === true) return t('deck.yes')
  if (value === false) return t('deck.no')
  return t('deck.unknown')
}

function formatDuration(ms: number | null): string {
  if (ms === null || ms < 0) return t('deck.unknown')
  const totalSeconds = Math.floor(ms / 1000)
  const hours = Math.floor(totalSeconds / 3600)
  const minutes = Math.floor((totalSeconds % 3600) / 60)
  const seconds = totalSeconds % 60
  return `${hours}h ${minutes}m ${seconds}s`
}

function formatTimestamp(ms: number | null): string {
  if (ms === null) return t('deck.unknown')
  return new Date(ms).toLocaleString()
}

const health = ref<Source<Payload>>(makeSource('health'))
const events = ref<Source<Payload>>(makeSource('events.health'))
const taskBall = ref<Source<Payload>>(makeSource('taskBall.status'))
const runs = ref<Source<Payload>>(makeSource('run.liveness.list'))
const harness = ref<Source<Payload>>(makeSource('harness.status'))
const usage = ref<Source<Payload>>(makeSource('usage.status'))
const monitors = ref<Source<Payload>>(makeSource('window.monitors'))
const windows = ref<Source<Payload>>(makeSource('window.list'))
// 拓扑分组用的四个源：会读配置 / 枚举宿主进程，只随手动刷新读取。
const mcpStatus = ref<Source<Payload>>(makeSource('mcp.servers.status'))
const plugins = ref<Source<Payload>>(makeSource('plugins.list'))
const models = ref<Source<Payload>>(makeSource('models.list'))
const hostMetrics = ref<Source<Payload>>(makeSource('host.metrics'))

const loading = ref(false)
const autoRefresh = ref(true)
const lastRefreshedAt = ref(0)

const openBusy = ref(false)
const openStatus = ref('')
const openError = ref('')

const canOpenDeck = computed(() => rpc.supportsMethod('window.open'))

const allSources = computed<Source<Payload>[]>(() => [
  health.value,
  events.value,
  taskBall.value,
  runs.value,
  harness.value,
  usage.value,
  monitors.value,
  windows.value,
  mcpStatus.value,
  plugins.value,
  models.value,
  hostMetrics.value,
])

const failures = computed(() =>
  allSources.value
    .filter(source => source.status === 'error')
    .map(source => ({ method: source.method, reason: source.error })),
)

const updatedLabel = computed(() =>
  lastRefreshedAt.value === 0
    ? t('deck.never')
    : t('deck.updatedAt', { time: new Date(lastRefreshedAt.value).toLocaleTimeString() }),
)

async function loadSource<T>(target: Ref<Source<T>>, params: Record<string, unknown> = {}): Promise<void> {
  const method = target.value.method
  target.value = { ...target.value, status: 'loading', error: '', code: '' }
  if (!rpc.supportsMethod(method)) {
    target.value = { method, status: 'unsupported', data: null, error: '', code: '' }
    return
  }
  try {
    const raw = await rpc.call<unknown>(method, params)
    // payload 自带的失败（外层帧仍是成功）必须按失败展示，不能读成「0 条」。
    if (isRecord(raw) && raw.ok === false) {
      const reason = textOf(raw.message) || textOf(raw.error) || textOf(raw.code) || method
      const code = textOf(raw.code)
      target.value = {
        method,
        status: 'error',
        data: null,
        error: code ? `${reason} (${code})` : reason,
        code,
      }
      return
    }
    target.value = { method, status: 'ready', data: (raw ?? null) as T | null, error: '', code: '' }
  } catch (error) {
    target.value = {
      method,
      status: 'error',
      data: null,
      error: describeError(error),
      code: errorCode(error),
    }
  }
}

async function refreshAll(): Promise<void> {
  if (loading.value) return
  loading.value = true
  try {
    await rpc.waitForConnection()
    await Promise.all([
      loadSource(health),
      loadSource(events),
      loadSource(taskBall),
      loadSource(runs, { limit: RUN_LIMIT }),
      loadSource(harness),
      loadSource(usage),
      loadSource(monitors),
      loadSource(windows),
      loadSource(mcpStatus),
      loadSource(plugins),
      loadSource(models),
      loadSource(hostMetrics),
    ])
    lastRefreshedAt.value = Date.now()
  } finally {
    loading.value = false
  }
}

/** 自动刷新只读轻量源；`health` 会开库连接、拓扑四源会读配置与宿主状态，都留给手动刷新。 */
async function refreshLight(): Promise<void> {
  if (loading.value) return
  loading.value = true
  try {
    await Promise.all([
      loadSource(events),
      loadSource(taskBall),
      loadSource(runs, { limit: RUN_LIMIT }),
      loadSource(harness),
      loadSource(usage),
      loadSource(monitors),
      loadSource(windows),
    ])
    lastRefreshedAt.value = Date.now()
  } finally {
    loading.value = false
  }
}

let timer: ReturnType<typeof setInterval> | null = null

function stopTimer(): void {
  if (!timer) return
  clearInterval(timer)
  timer = null
}

function startTimer(): void {
  stopTimer()
  timer = setInterval(() => {
    if (typeof document !== 'undefined' && document.visibilityState === 'hidden') return
    void refreshLight()
  }, AUTO_REFRESH_MS)
}

function toggleAutoRefresh(): void {
  autoRefresh.value = !autoRefresh.value
}

watch(autoRefresh, (on) => {
  if (on) startTimer()
  else stopTimer()
})

async function openDeckWindow(): Promise<void> {
  if (openBusy.value) return
  openBusy.value = true
  openStatus.value = ''
  openError.value = ''
  try {
    const response = await rpc.call<Payload>('window.open', { view: '/deck' })
    const opened = isRecord(response?.opened) ? response.opened : {}
    const label = textOf(opened.label) || 'view-deck'
    openStatus.value = opened.created === true
      ? t('deck.windows.openCreated', { label })
      : t('deck.windows.openReused', { label })
    await loadSource(windows)
  } catch (error) {
    openError.value = errorCode(error) === 'UNAVAILABLE'
      ? t('deck.windows.noHost')
      : t('deck.windows.openFailed', { reason: describeError(error) })
  } finally {
    openBusy.value = false
  }
}

const gatewayRows = computed<Row[]>(() => {
  const data = health.value.data
  if (!data) return []
  const rows: Row[] = [
    { label: t('deck.gateway.status'), value: textOf(data.status) || t('deck.unknown') },
    { label: t('deck.gateway.engine'), value: textOf(data.engine) || t('deck.unknown') },
    { label: t('deck.gateway.protocol'), value: String(numOf(data.protocol) ?? t('deck.unknown')) },
    { label: t('deck.gateway.version'), value: textOf(data.version) || t('deck.unknown') },
    { label: t('deck.gateway.uptime'), value: formatDuration(numOf(data.uptime_ms)) },
    { label: t('deck.gateway.dataDir'), value: textOf(data.data_dir) || t('deck.unknown') },
    {
      label: t('deck.gateway.apiKey'),
      value: data.api_key_configured === true
        ? t('deck.gateway.apiKeyConfigured')
        : t('deck.gateway.apiKeyMissing'),
    },
  ]
  if (data.config_degraded === true) {
    rows.push({
      label: t('deck.gateway.configDegraded'),
      value: textOf(data.config_error) || t('deck.yes'),
    })
  }
  const sidecar = isRecord(data.sidecar) ? data.sidecar : null
  if (!sidecar) {
    rows.push({ label: t('deck.gateway.sidecar'), value: t('deck.gateway.sidecarMissing') })
  } else {
    const missing = Array.isArray(sidecar.missing)
      ? sidecar.missing.filter((item): item is string => typeof item === 'string')
      : []
    const state = sidecar.degraded === true
      ? t('deck.gateway.sidecarDegraded')
      : t('deck.gateway.sidecarOk')
    const detail = missing.length > 0
      ? ` · ${t('deck.gateway.sidecarMissingDeps', { list: missing.join(', ') })}`
      : ''
    rows.push({ label: t('deck.gateway.sidecar'), value: `${state}${detail}` })
  }
  const io = isRecord(data.io) ? data.io : null
  const writes = io && isRecord(io.process_writes) ? io.process_writes : null
  rows.push({
    label: t('deck.gateway.io'),
    value: writes
      ? `${t('deck.gateway.ioWrites', { count: numOf(writes.count) ?? 0 })} · ${t('deck.gateway.ioBytes', { bytes: numOf(writes.bytes) ?? 0 })}`
      : t('deck.unknown'),
  })
  return rows
})

const eventRows = computed<Row[]>(() => {
  const data = events.value.data
  if (!data) return []
  const historyLen = numOf(data.historyLen)
  const historyCapacity = numOf(data.historyCapacity)
  const respChannel = isRecord(data.respChannel) ? data.respChannel : null
  const rows: Row[] = [
    { label: t('deck.events.dropped'), value: String(numOf(data.droppedEvents) ?? 0) },
    { label: t('deck.events.terminalLost'), value: String(numOf(data.terminalLostEvents) ?? 0) },
    { label: t('deck.events.pendingResends'), value: String(numOf(data.pendingTerminalResends) ?? 0) },
    { label: t('deck.events.subscribers'), value: String(numOf(data.subscribers) ?? 0) },
    {
      label: t('deck.events.history'),
      value: `${historyLen ?? t('deck.unknown')} / ${historyCapacity ?? t('deck.unknown')}`,
    },
    {
      label: t('deck.events.subscriberBuffer'),
      value: String(numOf(data.subscriberBufferCapacity) ?? t('deck.unknown')),
    },
    {
      label: t('deck.events.maxResends'),
      value: String(numOf(data.maxTerminalResendsInFlight) ?? t('deck.unknown')),
    },
  ]
  if (respChannel) {
    rows.push({
      label: t('deck.events.respChannel'),
      value: `${t('deck.events.respCapacity', { count: numOf(respChannel.capacity) ?? 0 })} · ${t('deck.events.respOverflow', { count: numOf(respChannel.overflowDropped) ?? 0 })}`,
    })
  }
  return rows
})

const taskBallRows = computed<Row[]>(() => {
  const data = taskBall.value.data
  if (!data) return []
  return [
    { label: t('deck.taskBall.window'), value: yesNo(data.exists) },
    { label: t('deck.taskBall.enabled'), value: yesNo(data.enabled) },
    { label: t('deck.taskBall.floating'), value: yesNo(data.floating) },
    { label: t('deck.taskBall.pending'), value: String(numOf(data.pending) ?? 0) },
    { label: t('deck.taskBall.label'), value: textOf(data.label) || t('deck.unknown') },
  ]
})

const taskBallNotices = computed<TaskBallNotice[]>(() => {
  const data = taskBall.value.data
  if (!data || !Array.isArray(data.notifications)) return []
  const notices: TaskBallNotice[] = []
  for (const item of data.notifications) {
    if (!isRecord(item)) continue
    const session = textOf(item.session)
    if (!session) continue
    notices.push({
      session,
      title: textOf(item.title),
      status: textOf(item.status),
      severity: textOf(item.severity),
    })
  }
  return notices
})

const runTotal = computed<number | null>(() => {
  const data = runs.value.data
  if (!data) return null
  const total = numOf(data.total)
  if (total !== null) return total
  return Array.isArray(data.cards) ? data.cards.length : null
})

const runCards = computed<RunCard[]>(() => {
  const data = runs.value.data
  if (!data || !Array.isArray(data.cards)) return []
  const cards: RunCard[] = []
  for (const item of data.cards) {
    if (!isRecord(item)) continue
    const runId = textOf(item.runId)
    if (!runId) continue
    cards.push({
      runId,
      parentRunId: textOf(item.parentRunId) || null,
      kind: textOf(item.kind),
      state: textOf(item.state) || t('deck.unknown'),
      badge: textOf(item.badge),
      stallCode: textOf(item.stallCode),
      silenceSeconds: numOf(item.silenceSeconds),
      thresholdMs: numOf(item.thresholdMs),
      percent: numOf(item.percent),
      step: numOf(item.step),
      stepsTotal: numOf(item.stepsTotal),
      noEvidence: item.noEvidence === true,
      isTerminal: item.isTerminal === true,
      actions: Array.isArray(item.actions)
        ? item.actions.filter((action): action is string => typeof action === 'string')
        : [],
    })
  }
  return cards
})

const runGraphCards = computed<RunGraphCard[]>(() =>
  runCards.value.map(card => ({
    runId: card.runId,
    parentRunId: card.parentRunId,
    state: card.state,
    badge: card.badge,
    kind: card.kind,
    percent: card.percent,
    step: card.step,
    stepsTotal: card.stepsTotal,
  })),
)

const runStalledCount = computed(
  () => runCards.value.filter(card => card.stallCode.length > 0).length,
)

const harnessRows = computed<Row[]>(() => {
  const data = harness.value.data
  if (!data) return []
  const rows: Row[] = [
    {
      label: t('deck.harness.workspace'),
      value: `${textOf(data.workspace) || t('deck.unknown')}${data.workspaceExists === false ? ` · ${t('deck.harness.pathMissing')}` : ''}`,
    },
    {
      label: t('deck.harness.dataDir'),
      value: `${textOf(data.dataDir) || t('deck.unknown')}${data.dataDirExists === false ? ` · ${t('deck.harness.pathMissing')}` : ''}`,
    },
  ]
  const facade = isRecord(data.facade) ? data.facade : null
  rows.push({
    label: t('deck.harness.facade'),
    value: facade?.wired === true ? t('deck.harness.wired') : t('deck.harness.notWired'),
  })
  const subagents = isRecord(data.subagents) ? data.subagents : null
  if (subagents) {
    rows.push({
      label: t('deck.harness.subagents'),
      value: `${numOf(subagents.maxConcurrent) ?? t('deck.unknown')} / ${numOf(subagents.budgetPerSubagent) ?? t('deck.unknown')} / ${numOf(subagents.timeoutSecs) ?? t('deck.unknown')}s`,
    })
  }
  const routing = isRecord(data.routing) ? data.routing : null
  rows.push({
    label: t('deck.harness.routing'),
    value: textOf(routing?.policy) || t('deck.unknown'),
  })
  const counts = isRecord(data.capabilityCounts) ? data.capabilityCounts : null
  if (counts) {
    rows.push({
      label: t('deck.harness.capabilities'),
      value: `${numOf(counts.stable) ?? 0} / ${numOf(counts.beta) ?? 0} / ${numOf(counts.experimental) ?? 0}`,
    })
  }
  const ledger = isRecord(data.ledger) ? data.ledger : null
  rows.push({
    label: t('deck.harness.ledger'),
    value: ledger?.available === true
      ? `${t('deck.harness.runs', { count: numOf(ledger.runs) ?? 0 })} · ${t('deck.harness.items', { count: numOf(ledger.items) ?? 0 })} · ${t('deck.harness.bytes', { bytes: numOf(ledger.bytes) ?? 0 })}`
      : t('deck.harness.ledgerUnavailable'),
  })
  return rows
})

const harnessHooks = computed<Array<{ phase: string; count: number }>>(() => {
  const data = harness.value.data
  if (!data || !Array.isArray(data.hooks)) return []
  const hooks: Array<{ phase: string; count: number }> = []
  for (const item of data.hooks) {
    if (!isRecord(item)) continue
    const phase = textOf(item.phase)
    if (!phase) continue
    hooks.push({ phase, count: numOf(item.count) ?? 0 })
  }
  return hooks
})

const harnessProblems = computed<string[]>(() => {
  const data = harness.value.data
  if (!data || !Array.isArray(data.problems)) return []
  return data.problems.filter((item): item is string => typeof item === 'string' && item.trim().length > 0)
})

const usageRows = computed<Row[]>(() => {
  const data = usage.value.data
  if (!data) return []
  const models = Array.isArray(data.models) ? data.models : []
  const modelNames = models
    .map(item => (isRecord(item) ? textOf(item.model) : textOf(item)))
    .filter(name => name.length > 0)
  return [
    { label: t('deck.usage.totalTokens'), value: String(numOf(data.totalTokens) ?? 0) },
    { label: t('deck.usage.inputTokens'), value: String(numOf(data.totalInputTokens) ?? 0) },
    { label: t('deck.usage.outputTokens'), value: String(numOf(data.totalOutputTokens) ?? 0) },
    { label: t('deck.usage.sessions'), value: String(numOf(data.totalSessions) ?? 0) },
    { label: t('deck.usage.runs'), value: String(numOf(data.runs) ?? 0) },
    {
      label: t('deck.usage.models'),
      value: modelNames.length > 0 ? modelNames.join(', ') : t('deck.usage.noModels'),
    },
    { label: t('deck.usage.since'), value: formatTimestamp(numOf(data.since)) },
  ]
})

const usageSessionRows = computed<Array<{ session: string; model: string; totalTokens: number }>>(() => {
  const data = usage.value.data
  if (!data || !Array.isArray(data.sessions)) return []
  const rows: Array<{ session: string; model: string; totalTokens: number }> = []
  for (const item of data.sessions) {
    if (!isRecord(item)) continue
    const session = textOf(item.session) || textOf(item.sessionKey)
    if (!session) continue
    rows.push({
      session,
      model: textOf(item.model),
      totalTokens: numOf(item.totalTokens) ?? 0,
    })
    if (rows.length >= USAGE_ROW_LIMIT) break
  }
  return rows
})

const usageSessionTotal = computed<number>(() => {
  const data = usage.value.data
  if (!data || !Array.isArray(data.sessions)) return 0
  return data.sessions.length
})

const monitorRows = computed<MonitorRow[]>(() => {
  const data = monitors.value.data
  if (!data || !Array.isArray(data.monitors)) return []
  const rows: MonitorRow[] = []
  for (const item of data.monitors) {
    if (!isRecord(item)) continue
    const index = numOf(item.index)
    if (index === null) continue
    const size = isRecord(item.size) ? item.size : {}
    rows.push({
      index,
      name: textOf(item.name),
      primary: item.primary === true,
      width: numOf(size.width) ?? 0,
      height: numOf(size.height) ?? 0,
      scaleFactor: numOf(item.scaleFactor) ?? 1,
    })
  }
  return rows
})

const windowRows = computed<WindowRow[]>(() => {
  const data = windows.value.data
  if (!data || !Array.isArray(data.windows)) return []
  const rows: WindowRow[] = []
  for (const item of data.windows) {
    if (!isRecord(item)) continue
    const label = textOf(item.label)
    if (!label) continue
    rows.push({
      label,
      title: textOf(item.title),
      route: textOf(item.route),
      visible: item.visible === true,
      alwaysOnTop: item.alwaysOnTop === true,
      monitor: numOf(item.monitor),
    })
  }
  return rows
})

/** 拓扑四源里读取失败的条数：拓扑图照常画，但要把「有几个面没读到」写在图上方。 */
const topologyFailures = computed<string[]>(() =>
  [mcpStatus, plugins, models, hostMetrics]
    .map(source => source.value)
    .filter(source => source.status === 'error')
    .map(source => source.method),
)

const topologyHub = computed<TopologyGroup>(() => {
  const data = health.value.data
  if (health.value.status !== 'ready' || !data) {
    return {
      id: 'gateway',
      label: t('deck.topology.hub'),
      detail: health.value.status === 'error' ? health.value.error : t('deck.unknown'),
      status: 'unknown',
    }
  }
  const engine = textOf(data.engine)
  const version = textOf(data.version)
  let status: TopologyStatus = textOf(data.status) === 'ok' ? 'ok' : 'warn'
  if (data.config_degraded === true) status = 'warn'
  return {
    id: 'gateway',
    label: t('deck.topology.hub'),
    detail: [engine, version].filter(part => part.length > 0).join(' ') || t('deck.unknown'),
    status,
  }
})

const topologyGroups = computed<TopologyGroup[]>(() => {
  const groups: TopologyGroup[] = []
  const healthData = health.value.status === 'ready' ? health.value.data : null

  // 侧车：预检结论（health.sidecar）+ 真实 RSS（host.metrics）。两者都没有就是 unknown。
  {
    const sidecar = healthData && isRecord(healthData.sidecar) ? healthData.sidecar : null
    const rss = hostMetrics.value.status === 'ready' ? numOf(hostMetrics.value.data?.rss_mb) : null
    let status: TopologyStatus = 'unknown'
    let detail = t('deck.unknown')
    if (sidecar) {
      status = sidecar.degraded === true ? 'warn' : 'ok'
      detail = rss !== null ? `${rss} MB` : t('deck.unknown')
    } else if (healthData) {
      status = 'warn'
      detail = t('deck.topology.sidecarMissing')
    }
    groups.push({ id: 'sidecar', label: t('deck.topology.groups.sidecar'), detail, status })
  }

  // 模型：生效档案来自 models.list，密钥是否配好是它的真实健康信号。
  {
    const data = models.value.status === 'ready' ? models.value.data : null
    const current = data && isRecord(data.current) ? data.current : null
    const provider = textOf(current?.provider)
    const model = textOf(current?.model)
    let status: TopologyStatus = 'unknown'
    let detail = t('deck.topology.modelsMissing')
    if (current) {
      status = current.apiKeyConfigured === true ? 'ok' : 'warn'
      detail = [provider, model].filter(part => part.length > 0).join(' · ') || t('deck.unknown')
    }
    groups.push({ id: 'models', label: t('deck.topology.groups.models'), detail, status })
  }

  // MCP：就绪数 / 总数；只要有一台带 lastError 就是 danger。
  {
    const data = mcpStatus.value.status === 'ready' ? mcpStatus.value.data : null
    const servers = data && Array.isArray(data.servers) ? data.servers.filter(isRecord) : []
    const ready = servers.filter(server => server.ready === true).length
    const errored = servers.filter(server => textOf(server.lastError).length > 0).length
    let status: TopologyStatus = 'unknown'
    if (data) {
      if (errored > 0) status = 'danger'
      else if (servers.length === 0) status = 'unknown'
      else status = ready === servers.length ? 'ok' : 'warn'
    }
    groups.push({
      id: 'mcp',
      label: t('deck.topology.groups.mcp'),
      detail: t('deck.topology.mcpDetail', { ready, total: servers.length }),
      status,
    })
  }

  // 插件：插件注册表只给清单、不给健康；读到且非空才敢标 ok，读不到就是 unknown。
  {
    const data = plugins.value.status === 'ready' ? plugins.value.data : null
    const list = data && Array.isArray(data.plugins) ? data.plugins : []
    const total = numOf(data?.total) ?? list.length
    groups.push({
      id: 'plugins',
      label: t('deck.topology.groups.plugins'),
      detail: t('deck.topology.pluginsDetail', { total }),
      status: data && total > 0 ? 'ok' : 'unknown',
    })
  }

  // 窗口：编排面由 window.list 给出，窗口数为 0 时没有可断言的健康。
  {
    const count = windowRows.value.length
    groups.push({
      id: 'windows',
      label: t('deck.topology.groups.windows'),
      detail: t('deck.topology.windowsDetail', { count }),
      status: windows.value.status === 'ready' && count > 0 ? 'ok' : 'unknown',
    })
  }

  // 运行：停摆计数是真实红信号；读不到运行面时不给 ok。
  {
    const total = runTotal.value
    groups.push({
      id: 'runs',
      label: t('deck.topology.groups.runs'),
      detail: t('deck.topology.runsDetail', { total: total ?? 0, stalled: runStalledCount.value }),
      status: runs.value.status !== 'ready' || total === null
        ? 'unknown'
        : runStalledCount.value > 0 ? 'danger' : 'ok',
    })
  }

  // harness：problems 数组就是它的自报问题清单。
  {
    const problems = harnessProblems.value.length
    groups.push({
      id: 'harness',
      label: t('deck.topology.groups.harness'),
      detail: t('deck.topology.harnessDetail', { problems }),
      status: harness.value.status !== 'ready' ? 'unknown' : problems > 0 ? 'danger' : 'ok',
    })
  }

  return groups
})

/**
 * Observe 聚合入口（S3）：入口清单直接取导航注册表的 Observe 组，只做去宿主与分簇，
 * 不另抄路由表。导航分组是纯同步读取，随语言切换重新求值。
 */
const observeClusters = computed(() => buildObserveLinks(getGroupedNavigation()))

onMounted(() => {
  void refreshAll()
  if (autoRefresh.value) startTimer()
})

onBeforeUnmount(stopTimer)
</script>

<template>
  <div class="control-stage deck">
    <header class="control-stage__header">
      <div class="control-stage__title-block">
        <h1 class="control-stage__title">{{ t('deck.title') }}</h1>
        <p class="control-stage__subtitle">{{ t('deck.subtitle') }}</p>
      </div>
      <div class="control-stage__actions">
        <button
          type="button"
          class="btn btn--ghost"
          :aria-pressed="autoRefresh"
          data-testid="deck-auto-refresh"
          @click="toggleAutoRefresh"
        >
          <Icon name="refresh" :size="16" aria-hidden="true" />
          <span>{{ autoRefresh ? t('deck.autoRefreshOn') : t('deck.autoRefreshOff') }}</span>
        </button>
        <button
          type="button"
          class="btn btn--ghost"
          :disabled="loading"
          data-testid="deck-refresh"
          @click="refreshAll"
        >
          <Icon name="refresh" :size="16" aria-hidden="true" />
          <span>{{ loading ? t('deck.refreshing') : t('deck.refresh') }}</span>
        </button>
      </div>
    </header>

    <p class="deck__updated" data-testid="deck-updated">{{ updatedLabel }}</p>

    <section v-if="failures.length" class="deck__failures" data-testid="deck-failures">
      <strong>{{ t('deck.failuresTitle', { count: failures.length }) }}</strong>
      <p
        v-for="failure in failures"
        :key="failure.method"
        class="deck__failure"
        :data-testid="`deck-failure-${failure.method}`"
      >
        <code>{{ failure.method }}</code> · {{ failure.reason }}
      </p>
    </section>

    <div class="deck__grid">
      <section class="deck__card deck__card--wide" data-testid="deck-card-topology">
        <header class="deck__card-head">
          <h2 class="deck__card-title">{{ t('deck.topology.title') }}</h2>
          <code class="deck__card-method">health · harness · mcp · plugins · models · host · window · run</code>
        </header>
        <p
          v-if="topologyFailures.length"
          class="deck__state is-error"
          role="status"
          data-testid="deck-topology-partial"
        >
          {{ t('deck.topology.partial', { count: topologyFailures.length }) }}
          · {{ topologyFailures.join(', ') }}
        </p>
        <SystemTopology :hub="topologyHub" :groups="topologyGroups" />
        <p class="deck__note">{{ t('deck.topology.manualOnly') }}</p>
      </section>

      <section class="deck__card" data-testid="deck-card-gateway">
        <header class="deck__card-head">
          <h2 class="deck__card-title">{{ t('deck.gateway.title') }}</h2>
          <code class="deck__card-method">health</code>
        </header>
        <p v-if="health.status === 'unsupported'" class="deck__state" role="status" data-testid="deck-gateway-unsupported">
          {{ t('deck.unsupported', { method: health.method }) }}
        </p>
        <p v-else-if="health.status === 'error'" class="deck__state is-error" role="alert" data-testid="deck-gateway-error">
          {{ t('deck.failed', { method: health.method, reason: health.error }) }}
        </p>
        <p v-else-if="health.status === 'loading'" class="deck__state" role="status">{{ t('deck.loading') }}</p>
        <template v-else>
          <dl class="deck__rows" data-testid="deck-gateway-rows">
            <div v-for="row in gatewayRows" :key="row.label" class="deck__row">
              <dt class="deck__row-label">{{ row.label }}</dt>
              <dd class="deck__row-value">{{ row.value }}</dd>
            </div>
          </dl>
          <p class="deck__note">{{ t('deck.gateway.manualOnly') }}</p>
        </template>
      </section>

      <section class="deck__card" data-testid="deck-card-events">
        <header class="deck__card-head">
          <h2 class="deck__card-title">{{ t('deck.events.title') }}</h2>
          <code class="deck__card-method">events.health</code>
        </header>
        <p v-if="events.status === 'unsupported'" class="deck__state" role="status" data-testid="deck-events-unsupported">
          {{ t('deck.unsupported', { method: events.method }) }}
        </p>
        <p v-else-if="events.status === 'error'" class="deck__state is-error" role="alert" data-testid="deck-events-error">
          {{ t('deck.failed', { method: events.method, reason: events.error }) }}
        </p>
        <p v-else-if="events.status === 'loading'" class="deck__state" role="status">{{ t('deck.loading') }}</p>
        <dl v-else class="deck__rows" data-testid="deck-events-rows">
          <div v-for="row in eventRows" :key="row.label" class="deck__row">
            <dt class="deck__row-label">{{ row.label }}</dt>
            <dd class="deck__row-value">{{ row.value }}</dd>
          </div>
        </dl>
      </section>

      <section class="deck__card" data-testid="deck-card-taskball">
        <header class="deck__card-head">
          <h2 class="deck__card-title">{{ t('deck.taskBall.title') }}</h2>
          <code class="deck__card-method">taskBall.status</code>
        </header>
        <p v-if="taskBall.status === 'unsupported'" class="deck__state" role="status" data-testid="deck-taskball-unsupported">
          {{ t('deck.unsupported', { method: taskBall.method }) }}
        </p>
        <p v-else-if="taskBall.status === 'error'" class="deck__state is-error" role="alert" data-testid="deck-taskball-error">
          {{ t('deck.failed', { method: taskBall.method, reason: taskBall.error }) }}
        </p>
        <p v-else-if="taskBall.status === 'loading'" class="deck__state" role="status">{{ t('deck.loading') }}</p>
        <template v-else>
          <dl class="deck__rows" data-testid="deck-taskball-rows">
            <div v-for="row in taskBallRows" :key="row.label" class="deck__row">
              <dt class="deck__row-label">{{ row.label }}</dt>
              <dd class="deck__row-value">{{ row.value }}</dd>
            </div>
          </dl>
          <ul v-if="taskBallNotices.length" class="deck__list" data-testid="deck-taskball-notices">
            <li v-for="notice in taskBallNotices" :key="notice.session" class="deck__list-item">
              <strong>{{ notice.title || notice.session }}</strong>
              <div class="deck__meta">
                <span>{{ notice.session }}</span>
                <span v-if="notice.status">{{ notice.status }}</span>
                <span v-if="notice.severity">{{ notice.severity }}</span>
              </div>
            </li>
          </ul>
          <p v-else class="deck__note" data-testid="deck-taskball-empty">{{ t('deck.taskBall.noNotifications') }}</p>
        </template>
      </section>

      <section class="deck__card" data-testid="deck-card-runs">
        <header class="deck__card-head">
          <h2 class="deck__card-title">{{ t('deck.runs.title') }}</h2>
          <code class="deck__card-method">run.liveness.list</code>
        </header>
        <p v-if="runs.status === 'unsupported'" class="deck__state" role="status" data-testid="deck-runs-unsupported">
          {{ t('deck.unsupported', { method: runs.method }) }}
        </p>
        <p v-else-if="runs.status === 'error'" class="deck__state is-error" role="alert" data-testid="deck-runs-error">
          {{ t('deck.failed', { method: runs.method, reason: runs.error }) }}
        </p>
        <p v-else-if="runs.status === 'loading'" class="deck__state" role="status">{{ t('deck.loading') }}</p>
        <template v-else>
          <p class="deck__note" data-testid="deck-runs-total">
            {{ t('deck.runs.total', { count: runTotal ?? 0 }) }}
          </p>
          <RunGraph v-if="runGraphCards.length" :cards="runGraphCards" />
          <ul v-if="runCards.length" class="deck__list" data-testid="deck-runs-list">
            <li v-for="card in runCards" :key="card.runId" class="deck__list-item" :data-testid="`deck-run-${card.runId}`">
              <div class="deck__run-head">
                <strong>{{ card.runId }}</strong>
                <span class="deck__pill" :data-badge="card.badge">{{ card.state }}</span>
              </div>
              <div class="deck__meta">
                <span v-if="card.kind">{{ card.kind }}</span>
                <span v-if="card.stallCode">{{ card.stallCode }}</span>
                <span v-if="card.silenceSeconds !== null">{{ t('deck.runs.silence') }} {{ card.silenceSeconds }}s</span>
                <span v-if="card.thresholdMs !== null">{{ t('deck.runs.threshold') }} {{ card.thresholdMs }}ms</span>
                <span v-if="card.noEvidence">{{ t('deck.runs.noEvidence') }}</span>
                <span v-if="card.isTerminal">{{ t('deck.runs.terminal') }}</span>
                <span v-if="card.actions.length">{{ card.actions.join(', ') }}</span>
              </div>
            </li>
          </ul>
          <p v-else class="deck__note" data-testid="deck-runs-empty">{{ t('deck.runs.empty') }}</p>
        </template>
      </section>

      <section class="deck__card" data-testid="deck-card-harness">
        <header class="deck__card-head">
          <h2 class="deck__card-title">{{ t('deck.harness.title') }}</h2>
          <code class="deck__card-method">harness.status</code>
        </header>
        <p v-if="harness.status === 'unsupported'" class="deck__state" role="status" data-testid="deck-harness-unsupported">
          {{ t('deck.unsupported', { method: harness.method }) }}
        </p>
        <p v-else-if="harness.status === 'error'" class="deck__state is-error" role="alert" data-testid="deck-harness-error">
          {{ t('deck.failed', { method: harness.method, reason: harness.error }) }}
        </p>
        <p v-else-if="harness.status === 'loading'" class="deck__state" role="status">{{ t('deck.loading') }}</p>
        <template v-else>
          <dl class="deck__rows" data-testid="deck-harness-rows">
            <div v-for="row in harnessRows" :key="row.label" class="deck__row">
              <dt class="deck__row-label">{{ row.label }}</dt>
              <dd class="deck__row-value">{{ row.value }}</dd>
            </div>
          </dl>
          <ul v-if="harnessHooks.length" class="deck__meta" data-testid="deck-harness-hooks">
            <li v-for="hook in harnessHooks" :key="hook.phase">
              {{ hook.phase }} · {{ t('deck.harness.hooksCount', { count: hook.count }) }}
            </li>
          </ul>
          <ul v-if="harnessProblems.length" class="deck__list" data-testid="deck-harness-problems">
            <li v-for="problem in harnessProblems" :key="problem" class="deck__list-item">{{ problem }}</li>
          </ul>
          <p v-else class="deck__note" data-testid="deck-harness-no-problems">{{ t('deck.harness.noProblems') }}</p>
        </template>
      </section>

      <section class="deck__card" data-testid="deck-card-usage">
        <header class="deck__card-head">
          <h2 class="deck__card-title">{{ t('deck.usage.title') }}</h2>
          <code class="deck__card-method">usage.status</code>
        </header>
        <p v-if="usage.status === 'unsupported'" class="deck__state" role="status" data-testid="deck-usage-unsupported">
          {{ t('deck.unsupported', { method: usage.method }) }}
        </p>
        <p v-else-if="usage.status === 'error'" class="deck__state is-error" role="alert" data-testid="deck-usage-error">
          {{ t('deck.failed', { method: usage.method, reason: usage.error }) }}
        </p>
        <p v-else-if="usage.status === 'loading'" class="deck__state" role="status">{{ t('deck.loading') }}</p>
        <template v-else>
          <dl class="deck__rows" data-testid="deck-usage-rows">
            <div v-for="row in usageRows" :key="row.label" class="deck__row">
              <dt class="deck__row-label">{{ row.label }}</dt>
              <dd class="deck__row-value">{{ row.value }}</dd>
            </div>
          </dl>
          <ul v-if="usageSessionRows.length" class="deck__list" data-testid="deck-usage-sessions">
            <li v-for="row in usageSessionRows" :key="row.session" class="deck__list-item">
              <strong>{{ row.session }}</strong>
              <div class="deck__meta">
                <span v-if="row.model">{{ row.model }}</span>
                <span>{{ row.totalTokens }}</span>
              </div>
            </li>
          </ul>
          <p class="deck__note" data-testid="deck-usage-session-note">
            {{ t('deck.usage.rowsShown', { shown: usageSessionRows.length, total: usageSessionTotal }) }}
          </p>
        </template>
      </section>

      <section class="deck__card" data-testid="deck-card-windows">
        <header class="deck__card-head">
          <h2 class="deck__card-title">{{ t('deck.windows.title') }}</h2>
          <code class="deck__card-method">window.*</code>
        </header>
        <p v-if="monitors.status === 'unsupported'" class="deck__state" role="status" data-testid="deck-windows-unsupported">
          {{ t('deck.unsupported', { method: monitors.method }) }}
        </p>
        <p v-else-if="monitors.status === 'error'" class="deck__state is-error" role="alert" data-testid="deck-windows-error">
          {{ t('deck.failed', { method: monitors.method, reason: monitors.error }) }}
        </p>
        <p v-else-if="monitors.status === 'loading'" class="deck__state" role="status">{{ t('deck.loading') }}</p>
        <template v-else>
          <p class="deck__note" data-testid="deck-monitors-count">
            {{ t('deck.windows.monitors', { count: monitorRows.length }) }}
          </p>
          <ul v-if="monitorRows.length" class="deck__list" data-testid="deck-monitors">
            <li v-for="monitor in monitorRows" :key="monitor.index" class="deck__list-item">
              <strong>{{ monitor.name || t('deck.windows.screenFallback', { index: monitor.index }) }}</strong>
              <div class="deck__meta">
                <span v-if="monitor.primary">{{ t('deck.windows.primary') }}</span>
                <span>{{ monitor.width }}×{{ monitor.height }}</span>
                <span>{{ t('deck.windows.scale', { scale: monitor.scaleFactor }) }}</span>
              </div>
            </li>
          </ul>
          <p class="deck__note" data-testid="deck-windows-count">
            {{ t('deck.windows.windows', { count: windowRows.length }) }}
          </p>
          <ul v-if="windowRows.length" class="deck__list" data-testid="deck-windows-list">
            <li v-for="row in windowRows" :key="row.label" class="deck__list-item">
              <strong>{{ row.title || row.label }}</strong>
              <div class="deck__meta">
                <span>{{ row.label }}</span>
                <span v-if="row.route">{{ row.route }}</span>
                <span>{{ row.visible ? t('deck.windows.visible') : t('deck.windows.hidden') }}</span>
                <span v-if="row.alwaysOnTop">{{ t('deck.windows.onTop') }}</span>
                <span>{{ row.monitor === null ? t('deck.windows.monitorUnknown') : t('deck.windows.onMonitor', { index: row.monitor }) }}</span>
              </div>
            </li>
          </ul>
          <div class="deck__actions">
            <button
              type="button"
              class="btn btn--primary"
              :disabled="!canOpenDeck || openBusy"
              data-testid="deck-open-window"
              @click="openDeckWindow"
            >
              {{ openBusy ? t('deck.windows.openDeckBusy') : t('deck.windows.openDeck') }}
            </button>
          </div>
          <p v-if="openStatus" class="deck__status" role="status" data-testid="deck-open-status">{{ openStatus }}</p>
          <p v-if="openError" class="deck__status is-error" role="alert" data-testid="deck-open-error">{{ openError }}</p>
        </template>
      </section>

      <section
        v-if="observeClusters.length"
        class="deck__card deck__card--wide"
        data-testid="deck-card-observe"
      >
        <header class="deck__card-head">
          <h2 class="deck__card-title">{{ t('deck.observe.title') }}</h2>
          <code class="deck__card-method">Observe</code>
        </header>
        <p class="deck__note">{{ t('deck.observe.hint') }}</p>
        <div class="deck__observe" data-testid="deck-observe-links">
          <div
            v-for="cluster in observeClusters"
            :key="cluster.id"
            class="deck__observe-cluster"
            :data-observe-cluster="cluster.id"
          >
            <h3 class="deck__observe-cluster-title">{{ t(cluster.titleKey) }}</h3>
            <ul class="deck__observe-list">
              <li v-for="item in cluster.items" :key="item.path">
                <RouterLink
                  class="deck__observe-link"
                  :to="item.path"
                  :data-observe-path="item.path"
                >
                  <Icon :name="item.icon" :size="14" aria-hidden="true" />
                  <span>{{ item.title }}</span>
                </RouterLink>
              </li>
            </ul>
          </div>
        </div>
      </section>
    </div>
  </div>
</template>

<style scoped>
.deck__updated {
  margin: 0;
  color: var(--text-muted);
  font-size: var(--fs-xs);
}

.deck__failures {
  display: grid;
  gap: var(--sp-2);
  padding: var(--sp-3);
  border: 1px solid color-mix(in srgb, var(--danger) 45%, var(--border));
  border-radius: var(--radius-md);
  background: color-mix(in srgb, var(--danger) 8%, transparent);
}

.deck__failure {
  margin: 0;
  color: var(--text-muted);
  font-size: var(--fs-xs);
}

.deck__grid {
  display: grid;
  gap: var(--sp-4);
  grid-template-columns: repeat(auto-fit, minmax(320px, 1fr));
}

.deck__card {
  display: grid;
  align-content: start;
  gap: var(--sp-3);
  padding: var(--sp-4);
  border: 1px solid var(--border);
  border-radius: var(--radius-card);
  background: var(--bg-elevated);
  transition: border-color var(--dur-base) var(--ease-standard);
}

.deck__card--wide {
  grid-column: 1 / -1;
}

.deck__card-head {
  display: flex;
  align-items: baseline;
  flex-wrap: wrap;
  justify-content: space-between;
  gap: var(--sp-2);
}

.deck__card-title {
  margin: 0;
  font-size: var(--fs-lg);
}

.deck__card-method {
  color: var(--text-muted);
  font-family: var(--font-mono);
  font-size: var(--fs-xs);
}

.deck__state {
  margin: 0;
  color: var(--text-muted);
  font-size: var(--fs-sm);
}

.deck__state.is-error {
  color: var(--danger);
}

.deck__rows {
  display: grid;
  gap: var(--sp-2);
  margin: 0;
}

.deck__row {
  display: flex;
  align-items: baseline;
  justify-content: space-between;
  gap: var(--sp-3);
}

.deck__row-label {
  color: var(--text-muted);
  font-size: var(--fs-xs);
}

.deck__row-value {
  margin: 0;
  font-size: var(--fs-sm);
  text-align: right;
  overflow-wrap: anywhere;
}

.deck__list {
  display: grid;
  gap: var(--sp-2);
  margin: 0;
  padding: 0;
  list-style: none;
}

.deck__list-item {
  display: grid;
  gap: var(--sp-1);
  padding: var(--sp-2);
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  background: var(--bg);
}

.deck__run-head {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  justify-content: space-between;
  gap: var(--sp-2);
}

.deck__meta {
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-2);
  margin: 0;
  padding: 0;
  color: var(--text-muted);
  font-size: var(--fs-xs);
  list-style: none;
}

.deck__pill {
  padding: var(--sp-1) var(--sp-2);
  border: 1px solid var(--border);
  border-radius: var(--radius-pill);
  font-size: var(--fs-xs);
}

.deck__pill[data-badge='green'] {
  border-color: color-mix(in srgb, var(--ok) 55%, var(--border));
  color: var(--ok);
}

.deck__pill[data-badge='yellow'] {
  border-color: color-mix(in srgb, var(--warn) 55%, var(--border));
  color: var(--warn);
}

.deck__pill[data-badge='red'] {
  border-color: color-mix(in srgb, var(--danger) 55%, var(--border));
  color: var(--danger);
}

.deck__note {
  margin: 0;
  color: var(--text-muted);
  font-size: var(--fs-xs);
}

.deck__actions {
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-2);
}

.deck__status {
  margin: 0;
  font-size: var(--fs-sm);
}

.deck__status.is-error {
  color: var(--danger);
}

.deck__observe {
  display: grid;
  gap: var(--sp-3);
  grid-template-columns: repeat(auto-fit, minmax(180px, 1fr));
}

.deck__observe-cluster {
  display: grid;
  align-content: start;
  gap: var(--sp-2);
}

.deck__observe-cluster-title {
  margin: 0;
  color: var(--text-muted);
  font-size: var(--fs-xs);
  font-weight: 700;
  letter-spacing: 0.04em;
}

.deck__observe-list {
  display: grid;
  gap: var(--sp-1);
  margin: 0;
  padding: 0;
  list-style: none;
}

.deck__observe-link {
  display: inline-flex;
  align-items: center;
  gap: var(--sp-2);
  padding: var(--sp-1) var(--sp-2);
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  background: var(--bg);
  color: var(--text);
  font-size: var(--fs-xs);
  text-decoration: none;
  transition: border-color var(--dur-base) var(--ease-standard);
}

.deck__observe-link:hover {
  border-color: var(--border-strong);
}
</style>
