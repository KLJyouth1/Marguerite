import { computed, onActivated, onDeactivated, onUnmounted, ref } from 'vue'
import i18n from '@/i18n'
import { useRpcStore } from '@/stores/rpc'
import { useRequest } from '@/composables/useRequest'
import { useToasts } from '@/composables/useToasts'
import { errorSummary } from '@/lib/describeError'
import type { CronJob } from '@/types/cron'
import { humanCountdown, humanTime } from '@/utils/cron/time'
import { wasCronFinishNotified } from '@/utils/cron/notifications'

interface CronListResponse {
  jobs?: CronJob[]
  items?: CronJob[]
}

/**
 * 归一 `cron.list` 的三种合法形状：数组（pyengine）、`{jobs}`、`{items}`
 * （Rust 离线兜底与旧网关）。`next_run` 优先；缺失时把 Rust 的
 * `next_fire_ms`（epoch 毫秒）换算成 ISO——前端所有时间展示都按 ISO 解析。
 */
export function normalizeCronJobs(data: unknown): CronJob[] {
  const list: unknown[] = Array.isArray(data)
    ? data
    : (data && typeof data === 'object'
      ? ((data as CronListResponse).jobs ?? (data as CronListResponse).items ?? [])
      : [])
  if (!Array.isArray(list)) return []
  return list
    .filter((job): job is CronJob => Boolean(job) && typeof job === 'object')
    .map(job => {
      if (job.next_run) return job
      const rawMs = job.next_fire_ms ?? job.nextFireMs
      const ms = typeof rawMs === 'number' ? rawMs : Number.NaN
      if (!Number.isFinite(ms) || ms <= 0) return job
      const next = new Date(ms)
      return Number.isNaN(next.getTime()) ? job : { ...job, next_run: next.toISOString() }
    })
}

export function useCronJobs() {
  const rpc = useRpcStore()
  const { pushToast } = useToasts()
  const t = i18n.global.t
  const searchText = ref('')
  const viewMode = ref<'cards' | 'table'>('cards')
  const runningJobIds = ref<Set<string>>(new Set())
  const sortCol = ref('next_run')
  const sortAsc = ref(true)
  const now = ref(Date.now())

  const { data: cronData, loading, error, refresh, execute } = useRequest<CronListResponse | CronJob[]>(
    'cron.list',
    undefined,
    // onActivated owns the initial fetch as well as keep-alive revisits; an
    // immediate useRequest fetch would issue cron.list twice on first paint.
    { errorLabel: t('cronSkills.jobs.errLoad'), immediate: false },
  )

  const jobs = computed<CronJob[]>(() => normalizeCronJobs(cronData.value))

  let tickInterval: ReturnType<typeof setInterval> | null = null
  let reloadTimer: ReturnType<typeof setTimeout> | null = null
  let unsubRunFinished: (() => void) | null = null

  const enabledCount = computed(() => jobs.value.filter(j => j.enabled).length)
  const pausedCount = computed(() => jobs.value.length - enabledCount.value)
  const reminderCount = computed(() => jobs.value.filter(j => (j.payloadKind || j.payload_kind) === 'reminder').length)
  const agentTaskCount = computed(() => jobs.value.filter(j => (j.payloadKind || j.payload_kind) === 'agent_turn').length)

  const upcomingJobs = computed(() => jobs.value
    .filter(j => isUpcomingRun(j, now.value))
    .map(j => ({ job: j, ts: new Date(j.next_run!).getTime() }))
    .sort((a, b) => a.ts - b.ts))

  const nextJob = computed(() => upcomingJobs.value[0] || null)
  const nextCountdown = computed(() => nextJob.value ? humanCountdown(new Date(nextJob.value.ts), now.value) : '—')
  const nextRunHint = computed(() => nextJob.value
    ? `${nextJob.value.job.name || nextJob.value.job.id} · ${humanTime(new Date(nextJob.value.ts))}`
    : t('cronSkills.jobs.noUpcomingRuns'))

  const last24h = computed(() => jobs.value.reduce((acc, job) => {
    const ts = job.last_run ? new Date(job.last_run) : null
    if (ts && !isNaN(ts.getTime()) && now.value - ts.getTime() < 24 * 3600 * 1000) {
      acc.runs += 1
      const lastStatus = job.lastStatus || job.last_status
      if (lastStatus === 'ok' || lastStatus === 'success') acc.ok += 1
      if (lastStatus === 'error' || lastStatus === 'fail') acc.err += 1
    }
    return acc
  }, { runs: 0, ok: 0, err: 0 }))

  const upcomingHorizon = computed(() => jobs.value
    .filter(j => isUpcomingRun(j, now.value))
    .map(j => ({ job: j, ts: new Date(j.next_run!).getTime() }))
    .filter(o => o.ts > now.value && (o.ts - now.value) < 12 * 3600 * 1000)
    .sort((a, b) => a.ts - b.ts))

  const filteredSortedJobs = computed(() => {
    const st = searchText.value.toLowerCase()
    const filtered = jobs.value.filter(j => {
      if (!st) return true
      return (j.name || '').toLowerCase().includes(st) ||
        (j.message || j.prompt || '').toLowerCase().includes(st) ||
        (j.payloadKind || '').toLowerCase().includes(st) ||
        String(j.sessionTarget || j.session_target || '').toLowerCase().includes(st) ||
        (j.expression || j.schedule || '').toLowerCase().includes(st)
    })
    return [...filtered].sort((a, b) => {
      let va: unknown = a[sortCol.value as keyof CronJob] ?? ''
      let vb: unknown = b[sortCol.value as keyof CronJob] ?? ''
      if (sortCol.value === 'next_run' || sortCol.value === 'last_run') {
        va = va ? new Date(va as string).getTime() : (sortAsc.value ? Infinity : -Infinity)
        vb = vb ? new Date(vb as string).getTime() : (sortAsc.value ? Infinity : -Infinity)
      } else {
        va = String(va).toLowerCase()
        vb = String(vb).toLowerCase()
      }
      const cmp = (va as number | string) < (vb as number | string) ? -1 : (va as number | string) > (vb as number | string) ? 1 : 0
      return sortAsc.value ? cmp : -cmp
    })
  })

  const loadData = refresh

  /**
   * 冷加载竞态守卫：CronView 激活（含硬刷新首次显示）时 WS 可能仍在
   * `connecting`。此时直接 `refresh()` 会把
   * `Cannot call cron.list: not connected (state: connecting)` 经 useRpcCall 的
   * `toastOnError` 弹成原始错误 toast（用户 100% 可感知）。
   * 先等连接就绪再静默刷新；未就绪超时则直接返回，交给组件自身的骨架 / 错误态
   * 呈现，绝不弹原始内部串。
   */
  async function loadDataWhenConnected(): Promise<void> {
    if (!rpc.isConnected) {
      try {
        await rpc.waitForConnection(10_000)
      } catch {
        pushToast(t('cronSkills.jobs.toastConnectionRetry'), { tone: 'warn' })
        return
      }
    }
    await (jobs.value.length === 0 ? execute() : loadData())
  }

  function scheduleReload() {
    void refresh()
    if (reloadTimer) clearTimeout(reloadTimer)
    reloadTimer = setTimeout(() => { void refresh() }, 750)
  }

  async function recoverAfterConnectionRecycle(): Promise<void> {
    try {
      await rpc.waitForConnection(10_000)
      const result = await refresh()
      // `refresh()` 来自 useRpcCall：失败时内部已吞错并写入 `error`，返回 null，
      // 不会抛异常。旧实现无条件弹「已自动刷新」，等于把一次失败的刷新说成成功。
      if (result === null || error.value) {
        throw new Error(error.value || 'cron.list failed')
      }
      pushToast(t('cronSkills.jobs.toastConnectionRecovered'), { tone: 'info' })
    } catch {
      pushToast(t('cronSkills.jobs.toastConnectionRetry'), { tone: 'warn' })
    }
  }

  function onRunFinished() {
    scheduleReload()
  }

  function onSort(col: string) {
    if (sortCol.value === col) {
      sortAsc.value = !sortAsc.value
    } else {
      sortCol.value = col
      sortAsc.value = true
    }
  }

  /**
   * 网关按调用方声明的 `agentId` 校验提醒归属（`cron.run` / `cron.update` /
   * `cron.remove` 同一口径），而 `cron.list` 会把 bot 所属提醒一并列出。
   * 不声明条目自身的归属，这类提醒在界面上就会「删不掉 / 停不掉 / 触发不了」。
   */
  function jobAgentId(id: string): string | undefined {
    return jobs.value.find(j => j.id === id)?.agentId
  }

  async function toggleJob(job: CronJob) {
    try {
      const agentId = job.agentId ?? jobAgentId(job.id)
      const res = await rpc.call<{
        ok?: boolean
        enabled?: boolean
        error?: string | { code?: string; message?: string }
      }>('cron.update', agentId ? { id: job.id, enabled: !job.enabled, agentId } : { id: job.id, enabled: !job.enabled })
      // 后端显式失败时不得弹「已暂停 / 已恢复」：`cron.update` 的暂停是「删行」，
      // 恢复不存在的提醒会回 `cron.resume_unavailable`，界面必须说真话。
      if (res?.ok === false) {
        const reason = cronRunErrorText(res.error) || t('cronSkills.jobs.errorUnknown')
        pushToast(t('cronSkills.jobs.toastUpdateFailed', { error: reason }), { tone: 'danger' })
        return
      }
      pushToast(job.enabled ? t('cronSkills.jobs.toastPaused') : t('cronSkills.jobs.toastResumed'), { tone: 'ok' })
      void refresh()
    } catch (err) {
      pushToast(t('cronSkills.jobs.toastUpdateFailed', { error: errorSummary(err) }), { tone: 'danger' })
    }
  }

  function isJobRunning(id: string): boolean {
    return runningJobIds.value.has(id)
  }

  /** `cron.run` 的失败原因有两种形状：字符串，或网关返回的 `{code,message}` 对象。 */
  function cronRunErrorText(error: unknown): string {
    if (!error) return ''
    if (typeof error === 'string') return error
    if (typeof error === 'object') {
      const e = error as { code?: unknown; message?: unknown }
      if (typeof e.message === 'string' && e.message) return e.message
      if (typeof e.code === 'string' && e.code) return e.code
    }
    return ''
  }

  async function runJob(id: string) {
    runningJobIds.value = new Set(runningJobIds.value).add(id)
    try {
      const agentId = jobAgentId(id)
      const res = await rpc.call<{
        ok?: boolean
        runId?: string
        reply?: string
        delivered?: boolean
        error?: string | { code?: string; message?: string }
      }>('cron.run', agentId ? { id, agentId } : { id })
      // 网关显式失败必须显示真实原因。此前这里只认字符串 `res.error`，
      // 而 Rust 网关的错误是 `{code,message}` 对象 → 落到 else 分支弹
      // 「任务已触发」，界面替后端继续撒谎。
      if (res?.ok === false) {
        const reason = cronRunErrorText(res.error) || t('cronSkills.jobs.errorUnknown')
        pushToast(t('cronSkills.jobs.toastRunFailed', { error: reason }), { tone: 'danger' })
        return
      }
      // 后台回执已单独弹过「完成 / 失败」，这里不重复。
      if (res?.runId && wasCronFinishNotified(res.runId)) return
      if (res?.reply) {
        pushToast(t('cronSkills.jobs.toastRunComplete', { reply: res.reply.substring(0, 120) }), { tone: 'ok' })
        return
      }
      // 只有真的拿到执行回执（runId / delivered）才说「已触发」。
      if (res?.runId || res?.delivered) {
        pushToast(t('cronSkills.jobs.toastTriggered'), { tone: 'ok' })
        return
      }
      pushToast(t('cronSkills.jobs.toastRunFailed', { error: t('cronSkills.jobs.errorUnknown') }), { tone: 'danger' })
    } catch (err) {
      const message = err instanceof Error ? err.message : String(err)
      if (isConnectionRecycleError(message)) {
        await recoverAfterConnectionRecycle()
      } else {
        pushToast(t('cronSkills.jobs.toastRunFailed', { error: errorSummary(err) }), { tone: 'danger' })
      }
    } finally {
      const next = new Set(runningJobIds.value)
      next.delete(id)
      runningJobIds.value = next
    }
  }

  async function removeJob(id: string) {
    const agentId = jobAgentId(id)
    try {
      const res = await rpc.call<{
        ok?: boolean
        error?: string | { code?: string; message?: string }
      }>('cron.remove', agentId ? { id, agentId } : { id })
      // 后端显式失败时不得弹「已删除」：`cron.remove` 现在会回
      // `cron.agent_scope_conflict` / `cron.not_found` / `cron.cancel_failed`，
      // 旧实现无条件弹成功，等于界面替后端撒谎。
      if (res?.ok === false) {
        const reason = cronRunErrorText(res.error) || t('cronSkills.jobs.errorUnknown')
        pushToast(t('cronSkills.jobs.toastDeleteFailed', { error: reason }), { tone: 'danger' })
        return
      }
      pushToast(t('cronSkills.jobs.toastDeleted'), { tone: 'ok' })
      void refresh()
    } catch (err) {
      pushToast(t('cronSkills.jobs.toastDeleteFailed', { error: errorSummary(err) }), { tone: 'danger' })
    }
  }

  // CronView is kept-alive (route meta.keepAlive), so the clock tick, the cron
  // subscription, and the run-finished listener are bound on activation and
  // released on deactivation — they must not keep firing while the view is
  // cached off-screen. onActivated also runs on first display: the first empty
  // load uses execute() for the skeleton, while every populated revisit uses a
  // silent refresh. onUnmounted is a final safety net for KeepAlive eviction.
  function teardownLive() {
    if (tickInterval) { clearInterval(tickInterval); tickInterval = null }
    if (reloadTimer) { clearTimeout(reloadTimer); reloadTimer = null }
    if (unsubRunFinished) { unsubRunFinished(); unsubRunFinished = null }
  }

  onActivated(() => {
    void loadDataWhenConnected()
    tickInterval = setInterval(() => { now.value = Date.now() }, 1000)
    unsubRunFinished = rpc.on('cron.run.finished', onRunFinished)
  })

  onDeactivated(teardownLive)
  onUnmounted(teardownLive)

  return {
    jobs,
    loading,
    error,
    searchText,
    viewMode,
    runningJobIds,
    sortCol,
    sortAsc,
    now,
    enabledCount,
    pausedCount,
    reminderCount,
    agentTaskCount,
    nextCountdown,
    nextRunHint,
    last24h,
    upcomingHorizon,
    filteredSortedJobs,
    loadData,
    onSort,
    toggleJob,
    runJob,
    removeJob,
    isJobRunning,
  }
}

export function isUpcomingRun(job: CronJob, now = Date.now()): boolean {
  if (!job.enabled || !job.next_run || job.status === 'running') return false
  const ts = new Date(job.next_run)
  return !isNaN(ts.getTime()) && ts.getTime() > now
}

export function nextRunText(job: CronJob, now = Date.now()): string {
  if (!job.enabled) return '—'
  if (job.status === 'running') return i18n.global.t('cronSkills.jobs.running')
  if (!job.next_run) return '—'
  const ts = new Date(job.next_run)
  if (isNaN(ts.getTime())) return '—'
  if (ts.getTime() <= now) return i18n.global.t('cronSkills.jobs.awaitingUpdate')
  return humanCountdown(ts, now)
}

export function nextRunAbs(job: CronJob, now = Date.now()): string {
  if (!job.enabled || job.status === 'running' || !job.next_run) return ''
  const ts = new Date(job.next_run)
  if (isNaN(ts.getTime()) || ts.getTime() <= now) return ''
  return humanTime(ts)
}

export function dotClass(job: CronJob): string {
  if (!job.enabled) return 'is-off'
  const lastStatus = job.lastStatus || job.last_status || (job.last_run ? 'ok' : null)
  if (lastStatus === 'error' || lastStatus === 'fail') return 'is-error'
  return 'is-on'
}

export function jobKindLabel(job: CronJob): string {
  const kind = job.payloadKind || job.payload_kind
  if (kind === 'reminder') return i18n.global.t('cronSkills.jobs.kindReminder')
  if (kind === 'system_event') return i18n.global.t('cronSkills.jobs.kindSystemEvent')
  return i18n.global.t('cronSkills.jobs.kindAgentTask')
}

export function jobKindClass(job: CronJob): string {
  const kind = job.payloadKind || job.payload_kind
  return kind === 'reminder' ? 'is-reminder' : 'is-agent'
}

export function isImminent(job: CronJob, now = Date.now()): boolean {
  if (!job.next_run) return false
  const left = new Date(job.next_run).getTime() - now
  return left > 0 && left < 60_000
}

export function isConnectionRecycleError(message: string): boolean {
  const normalized = message.toLowerCase()
  return normalized.includes('connection recycled') ||
    normalized.includes('connection closed') ||
    normalized.includes('not connected')
}

export function isJobFailed(job: CronJob): boolean {
  const status = job.lastStatus || job.last_status
  return status === 'error' || status === 'fail'
}
