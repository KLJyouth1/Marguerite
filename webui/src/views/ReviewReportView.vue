<template>
  <!-- 线 A 的前端入口：把 `review.diff` 的结构化结果渲染成「可逐条裁决」的清单。
       设计取舍：这里不内联代码 diff（那属于编辑器的事），只回答三个问题——
       哪个文件、第几行、为什么有问题；补丁是否可用由 `fix_patch` 是否为空决定，
       用户不需要读懂 unified diff 才知道能不能一键修。

       2026-11-02 A6：失败不再合并成一句「请确认网关已连接、当前会话有改动」。
       那种文案把三个完全不同的原因（网关没连 / 没有改动 / 审查没返回结果）塞进
       同一句，用户在网关明明就绪时只会得到误导。现在按可观测证据分成三态，
       每一态都给下一步动作。 -->
  <div class="control-stage review-stage">
    <header class="control-stage__header">
      <div class="control-stage__title-block">
        <h1 class="control-stage__title">{{ t('review.title') }}</h1>
        <p class="control-stage__subtitle">{{ t('review.subtitle') }}</p>
      </div>
      <div class="control-stage__actions">
        <!-- 任务选择器：此前只能靠 ?session=<key> 深链进入，用户从侧栏打开本页
             只会看到「没有可审查的改动」。列表复用任务记录页同一个
             `sessions.list` 数据源，不新增 RPC；选项值仍是 session key，
             因此选完只需更新深链并重拉 review.diff。 -->
        <label class="review-picker">
          <span class="review-picker__label">{{ t('review.picker.label') }}</span>
          <select
            class="review-picker__select"
            data-testid="review-session-picker"
            :value="selectedSession"
            :disabled="pickerLoading || sessionOptions.length === 0"
            @change="onPickSession"
          >
            <option value="">
              {{ pickerLoading ? t('review.picker.loading') : t('review.picker.placeholder') }}
            </option>
            <option v-for="opt in pickerChoices" :key="opt.key" :value="opt.key">
              {{ opt.title }}
            </option>
          </select>
        </label>
        <button class="btn btn--primary" type="button" :disabled="loading" @click="load">
          {{ loading ? t('review.loading') : t('review.generate') }}
        </button>
        <button
          class="btn btn--ghost"
          type="button"
          :disabled="!report || !report.issues.length"
          @click="exportMarkdown"
        >
          {{ t('review.export') }}
        </button>
      </div>
    </header>

    <!-- 状态 1：网关未连接。先确认连接，再谈审查。 -->
    <section v-if="failure === 'gateway'" class="review-state review-state--error" role="alert" data-testid="review-gateway">
      <h2 class="review-state__title">{{ t('review.state.gatewayTitle') }}</h2>
      <p class="review-state__body">{{ t('review.state.gatewayBody') }}</p>
      <div class="review-state__actions">
        <button class="btn btn--ghost" type="button" @click="openSettings">
          {{ t('review.state.openSettings') }}
        </button>
        <button class="btn btn--primary" type="button" :disabled="loading" @click="load">
          {{ t('review.state.retry') }}
        </button>
      </div>
    </section>

    <!-- 状态 2：没有可审查的改动（未选择任务，或该任务没有写入文件）。 -->
    <EmptyState
      v-else-if="failure === 'noChanges'"
      icon="listChecks"
      :icon-size="32"
      :title="t('review.state.noChangesTitle')"
      :description="t('review.state.noChangesBody')"
      :action-label="t('review.state.openTasks')"
      test-id="review-no-changes"
      @action="openTasks"
    />

    <!-- 状态 3：网关已连接，但审查没有返回可用数据。 -->
    <section v-else-if="failure === 'noResult'" class="review-state review-state--error" role="alert" data-testid="review-no-result">
      <h2 class="review-state__title">{{ t('review.state.noResultTitle') }}</h2>
      <p class="review-state__body">{{ t('review.state.noResultBody') }}</p>
      <div class="review-state__actions">
        <button class="btn btn--ghost" type="button" @click="openEngine">
          {{ t('review.state.openEngine') }}
        </button>
        <button class="btn btn--primary" type="button" :disabled="loading" @click="load">
          {{ t('review.state.retry') }}
        </button>
      </div>
    </section>

    <section v-if="report" class="review-stats" aria-live="polite">
      <div class="review-stat"><b>{{ report.stats.files_changed }}</b><span>{{ t('review.stat.files') }}</span></div>
      <div class="review-stat"><b>+{{ report.stats.additions }}</b><span>{{ t('review.stat.additions') }}</span></div>
      <div class="review-stat"><b>-{{ report.stats.deletions }}</b><span>{{ t('review.stat.deletions') }}</span></div>
      <div class="review-stat"><b>{{ report.stats.issues }}</b><span>{{ t('review.stat.issues') }}</span></div>
    </section>

    <!-- 审查成功但没有命中规则：这是一个「通过」空态，不是失败。 -->
    <EmptyState
      v-if="report && !report.issues.length"
      icon="check"
      :icon-size="32"
      :title="t('review.state.passedTitle')"
      :description="t('review.state.passedBody')"
      test-id="review-passed"
    />

    <ul v-if="report" class="review-list">
      <li v-for="issue in report.issues" :key="issue.id" class="review-item">
        <div class="review-item__head">
          <span class="review-sev" :class="'is-' + issue.severity">{{ t('review.severity.' + issue.severity) }}</span>
          <button
            type="button"
            class="review-loc review-loc--link"
            :title="t('review.openInEditor')"
            @click="openInEditor(issue)"
          >{{ issue.file }}:{{ issue.line }}</button>
          <span class="review-rule">{{ issue.rule }}</span>
          <button
            v-if="issue.fix_patch"
            class="btn btn--ghost review-fix"
            type="button"
            :disabled="applying.includes(issue.id)"
            @click="applyOne(issue.id)"
          >
            {{ t('review.applyFix') }}
          </button>
          <span v-else class="review-nofix">{{ t('review.noFix') }}</span>
        </div>
        <p class="review-msg">{{ issue.message }}</p>
        <p v-if="issue.suggestion" class="review-sug">{{ issue.suggestion }}</p>
      </li>
    </ul>

    <p v-if="applyNote" class="review-note">{{ applyNote }}</p>

    <!-- 完成门禁（§3.3-④）：审查维的门禁裁决，由真实 review.diff 报告算出。
         error 命中时不渲染标记完成入口（不是禁用，是不存在）；无 error 时
         才出现入口。完整门禁（产物/时长/敷衍检测）以后端 completion_gate
         为准，这里不代行。 -->
    <section v-if="report" class="review-gate" :class="{ 'review-gate--blocked': !gateVerdict.allowed }" data-testid="review-gate">
      <template v-if="!gateVerdict.allowed">
        <h2 class="review-gate__title">{{ t('review.gate.blockedTitle') }}</h2>
        <p class="review-gate__body">{{ t('review.gate.blockedBody', { n: gateVerdict.errorCount }) }}</p>
        <ul class="review-gate__reasons">
          <li v-for="(reason, i) in gateVerdict.warnings" :key="i">{{ reason }}</li>
        </ul>
      </template>
      <template v-else>
        <h2 class="review-gate__title">{{ t('review.gate.allowedTitle') }}</h2>
        <p class="review-gate__body">{{ t('review.gate.allowedBody') }}</p>
        <button class="btn btn--primary" type="button" :disabled="markingComplete" data-testid="review-mark-complete" @click="markComplete">
          {{ markingComplete ? t('review.gate.marking') : t('review.gate.markComplete') }}
        </button>
      </template>
    </section>
    <p v-if="markCompleteNote" class="review-note" data-testid="review-mark-complete-note">{{ markCompleteNote }}</p>

    <!-- 完成回执：标记完成后拉取 task.receipt 的交付证据（改动/产物/验证/
         预算），作为本次完成的证据记录展示；审查维门禁只是其中一维。 -->
    <section v-if="completionReceipt" class="review-receipt" data-testid="review-completion-receipt">
      <h2 class="review-gate__title">{{ t('review.gate.receiptTitle') }}</h2>
      <p class="review-gate__body">{{ t('review.gate.receiptNote') }}</p>
      <dl class="review-receipt__meta">
        <div><dt>{{ t('review.gate.receiptVerification') }}</dt><dd>{{ receiptVerificationLabel }}</dd></div>
        <div><dt>{{ t('review.gate.receiptChecks') }}</dt><dd>{{ receiptChecksLabel }}</dd></div>
        <div><dt>{{ t('review.gate.receiptArtifacts') }}</dt><dd>{{ receiptArtifactsLabel }}</dd></div>
        <div><dt>{{ t('review.gate.receiptChanges') }}</dt><dd>{{ receiptChangesLabel }}</dd></div>
      </dl>
      <p v-if="completionReceipt.unattested?.length" class="review-note">{{ t('review.gate.receiptGaps', { items: completionReceipt.unattested.join('、') }) }}</p>
    </section>

    <!-- 基线分支对比（review.baseBranch）：review.diff 审的是「这次任务写了什么」，
         这里审的是「相对基线分支实际会合入什么」（merge-base..WORKTREE）。
         失败是 resolve 形态 { ok:false, code, error }，显式判别后如实呈现；
         base 审查不承诺补丁（fix_patch 恒空），所以不出「一键修」。 -->
    <section class="review-base" data-testid="review-base-branch">
      <h2 class="review-base__title">Base branch comparison <code class="review-base__method">review.baseBranch</code></h2>
      <div class="review-base__form">
        <label class="review-picker">
          <span class="review-picker__label">base</span>
          <input
            v-model="baseRef"
            class="review-base__input"
            data-testid="review-base-input"
            type="text"
            placeholder="main"
            aria-label="Base branch ref"
          />
        </label>
        <button
          class="btn btn--ghost"
          type="button"
          data-testid="review-base-compare"
          :disabled="baseLoading || !baseRef.trim()"
          @click="compareBaseBranch"
        >
          {{ baseLoading ? t('review.loading') : 'Compare base branch' }}
        </button>
      </div>
      <p v-if="baseError" class="review-note review-base__error" role="alert" data-testid="review-base-error">{{ baseError }}</p>
      <template v-if="baseResult && baseResult.ok">
        <div class="review-base__range" data-testid="review-base-range">
          <span><code>{{ baseResult.base }}</code> → <code>{{ baseResult.comparison }}</code></span>
          <span>merge-base <code>{{ baseResult.mergeBase }}</code></span>
          <span>head <code>{{ baseResult.head }}</code></span>
          <span>range <code>{{ baseResult.reviewedRange?.from }}..{{ baseResult.reviewedRange?.to }}</code></span>
        </div>
        <div v-if="baseResult.stats" class="review-stats review-stats--five">
          <div class="review-stat"><b>{{ baseResult.stats.files_changed }}</b><span>{{ t('review.stat.files') }}</span></div>
          <div class="review-stat"><b>+{{ baseResult.stats.additions }}</b><span>{{ t('review.stat.additions') }}</span></div>
          <div class="review-stat"><b>-{{ baseResult.stats.deletions }}</b><span>{{ t('review.stat.deletions') }}</span></div>
          <div class="review-stat"><b>{{ baseResult.stats.issues }}</b><span>{{ t('review.stat.issues') }}</span></div>
          <div class="review-stat"><b>{{ baseResult.stats.skipped }}</b><span>skipped</span></div>
        </div>
        <ul v-if="baseResult.issues && baseResult.issues.length" class="review-list">
          <li v-for="issue in baseResult.issues" :key="issue.id" class="review-item">
            <div class="review-item__head">
              <span class="review-sev" :class="'is-' + issue.severity">{{ t('review.severity.' + issue.severity) }}</span>
              <button
                type="button"
                class="review-loc review-loc--link"
                :title="t('review.openInEditor')"
                @click="openInEditor(issue)"
              >{{ issue.file }}:{{ issue.line }}</button>
              <span class="review-rule">{{ issue.rule }}</span>
              <span class="review-nofix">{{ t('review.noFix') }}</span>
            </div>
            <p class="review-msg">{{ issue.message }}</p>
            <p v-if="issue.suggestion" class="review-sug">{{ issue.suggestion }}</p>
          </li>
        </ul>
        <p v-else class="review-note" data-testid="review-base-passed">No rule matched the base-branch changeset.</p>
        <ul v-if="baseResult.notes && baseResult.notes.length" class="review-base__notes" data-testid="review-base-notes">
          <li v-for="(note, index) in baseResult.notes" :key="index">{{ note }}</li>
        </ul>
      </template>
    </section>
  </div>
</template>

<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { useRpcStore } from '@/stores/rpc'
import { useRoute, useRouter } from 'vue-router'
import EmptyState from '@/components/EmptyState.vue'
import { SESSION_LIST_VIEW } from '@/composables/useSessions'
import { reviewBaseBranch, type ReviewBaseBranchResult } from '@/api/reviewBaseBranch'
import { evaluateReviewGate, type ReviewGateVerdict } from '@/utils/reviewGate'

interface ReviewIssue {
  id: string
  file: string
  line: number
  severity: 'error' | 'warn' | 'info'
  rule: string
  message: string
  suggestion?: string
  fix_patch?: string
}
interface ReviewStats {
  files_changed: number
  additions: number
  deletions: number
  issues: number
  skipped?: number
}
interface ReviewReport {
  session: string
  stats: ReviewStats
  issues: ReviewIssue[]
  notes?: string[]
}
/** `review.diff` 失败时返回的是 `{ok:false, code, error}` 而不是抛异常 —— 必须显式判别，
 *  否则 `report.stats` 为 undefined，模板读取会把整页打进 Vue 错误兜底
 *  （用户看到的是 “Something went wrong / Cannot read properties of undefined”）。 */
interface ReviewCallResult extends ReviewReport {
  ok?: boolean
  code?: string
  error?: string
}
interface ApplyResult {
  ok?: boolean
  error?: string
  applied: string[]
  skipped: Array<{ id: string; reason: string }>
  failed: Array<{ id: string; error: string }>
}

/**
 * 失败归因只有三态，且每一态都必须能从代码里观测到依据：
 *   · gateway  : rpc.state 不是 connected，或调用被 Disconnected 拒绝；
 *   · noChanges: 未选择任务，或报告返回 files_changed === 0；
 *   · noResult : 其余情况（INVALID_REQUEST / INTERNAL / 形状不符 / 网络错误）。
 */
type ReviewFailure = 'gateway' | 'noChanges' | 'noResult' | null

const { t } = useI18n()
const rpc = useRpcStore()
const route = useRoute()
const router = useRouter()

const report = ref<ReviewReport | null>(null)
const loading = ref(false)
const failure = ref<ReviewFailure>(null)
const applying = ref<string[]>([])
const applyNote = ref('')

// 完成门禁（§3.3-④）：审查维裁决由真实 review.diff 报告算出；error 命中时
// 不渲染标记完成入口（不是禁用，是不存在）。
const gateVerdict = computed<ReviewGateVerdict>(() => evaluateReviewGate(report.value?.issues ?? []))

/** task.receipt 的完成证据（只取渲染要用的字段，其余原样不动）。 */
interface TaskReceiptResult {
  ok?: boolean
  error?: string
  counts?: { artifacts?: number, changes?: number }
  verification?: { status?: string, passedChecks?: number, totalChecks?: number }
  unattested?: string[]
}
const markingComplete = ref(false)
const markCompleteNote = ref('')
const completionReceipt = ref<TaskReceiptResult | null>(null)

const receiptVerificationLabel = computed(() => completionReceipt.value?.verification?.status ?? '—')
const receiptChecksLabel = computed(() => {
  const v = completionReceipt.value?.verification
  if (!v || typeof v.passedChecks !== 'number' || typeof v.totalChecks !== 'number') return '—'
  return `${v.passedChecks}/${v.totalChecks}`
})
const receiptArtifactsLabel = computed(() => {
  const n = completionReceipt.value?.counts?.artifacts
  return typeof n === 'number' ? String(n) : '—'
})
const receiptChangesLabel = computed(() => {
  const n = completionReceipt.value?.counts?.changes
  return typeof n === 'number' ? String(n) : '—'
})

/** 审查命中定位到编辑器：/editor?path=<file>&line=<line>（相对路径由
 *  编辑器按工作区根解析，见 WorkspaceEditorView.resolveEditorPath）。 */
function openInEditor(issue: Pick<ReviewIssue, 'file' | 'line'>): void {
  void router.push({ path: '/editor', query: { path: issue.file, line: String(issue.line) } })
}

/** 标记完成：点击时先重新审查一次（旧报告不能当放行依据）；仍干净时
 *  拉取 task.receipt 的交付证据作为本次完成的证据记录。完整门禁
 *  （产物/时长/敷衍检测）以后端 completion_gate 为准，本页只做审查维。 */
async function markComplete(): Promise<void> {
  if (markingComplete.value || !report.value) return
  markingComplete.value = true
  markCompleteNote.value = ''
  completionReceipt.value = null
  try {
    await load()
    if (!report.value) {
      markCompleteNote.value = t('review.gate.reverifyFailed')
      return
    }
    const verdict = evaluateReviewGate(report.value.issues)
    if (!verdict.allowed) {
      markCompleteNote.value = t('review.gate.reverifyBlocked', { n: verdict.errorCount })
      return
    }
    const session = currentSession()
    const receipt = await rpc.call<TaskReceiptResult>('task.receipt', { sessionKey: session })
    if (!receipt || receipt.ok === false) {
      markCompleteNote.value = t('review.gate.receiptFailed')
      return
    }
    completionReceipt.value = receipt
    markCompleteNote.value = t('review.gate.markedComplete')
  } catch (e) {
    markCompleteNote.value = `${t('review.failed')}: ${e instanceof Error ? e.message : String(e)}`
  } finally {
    markingComplete.value = false
  }
}

// 基线分支对比（review.baseBranch）：与 review.diff 报告相互独立，
// 失败只降级到本区块，不影响主报告的三态归因。
const baseRef = ref('main')
const baseLoading = ref(false)
const baseResult = ref<ReviewBaseBranchResult | null>(null)
const baseError = ref('')

async function compareBaseBranch(): Promise<void> {
  const base = baseRef.value.trim()
  if (!base || baseLoading.value) return
  baseLoading.value = true
  baseError.value = ''
  baseResult.value = null
  try {
    const session = currentSession()
    const data = await reviewBaseBranch({ base, session: session || undefined })
    // 业务失败是 resolve 形态：必须显式判别 ok，不能把失败当成「没有问题」。
    if (!data || data.ok === false) {
      const code = data?.code ? `(${data.code}) ` : ''
      baseError.value = `${code}${data?.error || t('review.failed')}`
      return
    }
    baseResult.value = data
  } catch (e) {
    baseError.value = e instanceof Error ? e.message : String(e)
  } finally {
    baseLoading.value = false
  }
}

/** 任务选择器的一行；`key` 就是 review.diff 需要的 session key。 */
interface SessionOption {
  key: string
  title: string
}
interface SessionsListPayload {
  sessions?: Array<Record<string, unknown> | string>
}

function querySession(): string {
  const q = route.query.session
  if (typeof q === 'string' && q.trim()) return q.trim()
  return ''
}

/**
 * 选择器是路由 query 的本地真源：挂载时从 `?session=` 初始化（深链照旧），
 * 选中后先写本值再更新 query。这样即使 router 的 query 传播晚于一次 tick，
 * 紧随其后的 review.diff 也不会拿到旧 key。
 */
const selectedSession = ref(querySession())
const sessionOptions = ref<SessionOption[]>([])
const pickerLoading = ref(false)

/** 深链 key 不在任务记录里（例如刚创建还没出现在列表）时也要能显示为已选项。 */
const pickerChoices = computed<SessionOption[]>(() => {
  const current = selectedSession.value
  if (current && !sessionOptions.value.some((opt) => opt.key === current)) {
    return [{ key: current, title: current }, ...sessionOptions.value]
  }
  return sessionOptions.value
})

function currentSession(): string {
  return selectedSession.value
}

/** 任务列表与 `/sessions` 任务记录同源（sessions.list / session-list-v1）。 */
async function loadSessions(): Promise<void> {
  pickerLoading.value = true
  try {
    // 冷加载时 WS 可能尚未握手，直接调用会拿到 Disconnected 并让选择器永久为空；
    // 先等一次握手（与 rpc.call 的 8s 上限同源），再读任务列表。
    if (typeof rpc.waitForConnection === 'function') {
      await rpc.waitForConnection(8_000)
    }
    const data = await rpc.call<SessionsListPayload>('sessions.list', {
      limit: 50,
      view: SESSION_LIST_VIEW,
    })
    const rows = Array.isArray(data?.sessions) ? data.sessions : []
    sessionOptions.value = rows.flatMap<SessionOption>((row) => {
      if (typeof row === 'string') {
        return row.trim() ? [{ key: row.trim(), title: row.trim() }] : []
      }
      const key = typeof row.key === 'string' ? row.key.trim() : ''
      if (!key) return []
      const title = typeof row.title === 'string' && row.title.trim() ? row.title.trim() : key
      return [{ key, title }]
    })
  } catch {
    // 选择器降级为空；review.diff 的三态归因不受影响，也不额外弹错。
  } finally {
    pickerLoading.value = false
  }
}

async function onPickSession(event: Event): Promise<void> {
  const key = (event.target as HTMLSelectElement).value
  selectedSession.value = key
  if (!key) return
  await router.push({ path: '/review', query: { ...route.query, session: key } })
  await load()
}

/** 网关是否不可用：优先读 store 的真实连接状态，其次看错误文本。 */
function gatewayUnavailable(cause?: unknown): boolean {
  const state = (rpc as unknown as { state?: string }).state
  if (state !== undefined && state !== 'connected') return true
  const text = cause instanceof Error ? cause.message : String(cause ?? '')
  return /not connected|disconnected|connection closed/i.test(text)
}

async function load(): Promise<void> {
  loading.value = true
  applyNote.value = ''
  failure.value = null
  report.value = null
  const session = currentSession()
  // 没有 session 时后端必回 INVALID_REQUEST。既然原因已经确定，就不发这次
  // 注定失败的请求；网关是否在线仍要先区分出来，否则又会把「没选任务」
  // 误报成「网关没连」。冷启动的 connecting 窗口不算「未连接」：先等一次
  // 握手（与 rpc.call 的 8s 上限同源），再下结论。
  if (!session) {
    if (
      (rpc as unknown as { state?: string }).state === 'connecting'
      && typeof rpc.waitForConnection === 'function'
    ) {
      try {
        await rpc.waitForConnection(8_000)
      } catch {
        // 等不到连接就按网关不可用处理。
      }
    }
    failure.value = gatewayUnavailable() ? 'gateway' : 'noChanges'
    loading.value = false
    return
  }
  try {
    const data = await rpc.call<ReviewCallResult>('review.diff', { session })
    if (!data || data.ok === false || !data.stats || !Array.isArray(data.issues)) {
      failure.value = 'noResult'
      return
    }
    if (data.stats.files_changed === 0) {
      failure.value = 'noChanges'
      return
    }
    report.value = data
  } catch (e) {
    failure.value = gatewayUnavailable(e) ? 'gateway' : 'noResult'
  } finally {
    loading.value = false
  }
}

async function applyOne(id: string): Promise<void> {
  applying.value = [...applying.value, id]
  try {
    const session = currentSession()
    const res = await rpc.call<ApplyResult>('review.applyFix', {
      session,
      ids: [id],
    })
    if (res.ok === false) {
      applyNote.value = `${t('review.failed')}: ${res.error || 'unknown'}`
      return
    }
    const failure = res.failed.find(entry => entry.id === id)
    if (failure) {
      applyNote.value = `${t('review.failed')}: ${failure.error}`
      return
    }
    if (res.applied.includes(id)) {
      await load()
      applyNote.value = t('review.applied')
      return
    }
    applyNote.value = t('review.skipped') + (res.skipped[0]?.reason ? `: ${res.skipped[0].reason}` : '')
  } catch (e) {
    // 用户点了“应用修复”就必须知道失败原因，不能只留一句“失败”。
    applyNote.value = `${t('review.failed')}: ${e instanceof Error ? e.message : String(e)}`
  } finally {
    applying.value = applying.value.filter((x) => x !== id)
  }
}

function openSettings(): void {
  void router.push('/settings')
}

function openTasks(): void {
  void router.push('/sessions')
}

function openEngine(): void {
  void router.push('/engine')
}

function exportMarkdown(): void {
  if (!report.value) return
  const lines: string[] = [`# ${t('review.title')}`, '']
  for (const i of report.value.issues) {
    lines.push(`- [${i.severity}] ${i.file}:${i.line} · ${i.rule} — ${i.message}`)
    if (i.suggestion) lines.push(`  - ${i.suggestion}`)
  }
  const blob = new Blob([lines.join('\n')], { type: 'text/markdown' })
  const url = URL.createObjectURL(blob)
  const a = document.createElement('a')
  a.href = url
  a.download = 'review-report.md'
  a.click()
  URL.revokeObjectURL(url)
}

onMounted(() => {
  // 两条读取互不阻塞：任务列表慢/失败不影响 ?session= 深链立即出报告。
  void loadSessions()
  void load()
})
</script>

<style scoped>
.review-stage {
  display: flex;
  flex-direction: column;
  gap: 1rem;
}
.review-picker {
  display: flex;
  align-items: center;
  gap: 0.4rem;
}
.review-picker__label {
  color: var(--text-dim);
  font-size: var(--fs-xs);
  white-space: nowrap;
}
.review-picker__select {
  max-width: 480px;
  padding: 0.35rem 0.5rem;
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  background: var(--bg-surface);
  color: var(--text);
  font-family: inherit;
  font-size: var(--fs-sm);
}
.review-picker__select:disabled {
  opacity: 0.6;
  cursor: default;
}
.review-stats {
  display: grid;
  grid-template-columns: repeat(4, minmax(0, 1fr));
  gap: 0.75rem;
}
.review-stat {
  padding: 0.75rem 0.9rem;
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  background: var(--bg-surface);
}
.review-stat b {
  display: block;
  font-size: var(--fs-lg);
  color: var(--text);
}
.review-stat span {
  color: var(--text-muted);
  font-size: var(--fs-xs);
}
.review-list {
  list-style: none;
  margin: 0;
  padding: 0;
  display: flex;
  flex-direction: column;
  gap: 0.6rem;
}
.review-item {
  padding: 0.8rem 0.95rem;
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  background: var(--bg-surface);
}
.review-item__head {
  display: flex;
  align-items: center;
  gap: 0.5rem;
  flex-wrap: wrap;
}
.review-sev {
  font-size: var(--fs-xs);
  padding: 0.05rem 0.4rem;
  border-radius: var(--radius-sm);
  border: 1px solid var(--border-strong);
  color: var(--text-muted);
}
.review-sev.is-error {
  color: var(--danger);
  border-color: var(--danger);
}
.review-loc {
  color: var(--text);
  font-size: var(--fs-xs);
}
.review-rule {
  color: var(--text-dim);
  font-size: var(--fs-xs);
}
.review-fix {
  margin-left: auto;
}
.review-nofix {
  margin-left: auto;
  color: var(--text-dim);
  font-size: var(--fs-xs);
}
.review-msg {
  margin: 0.45rem 0 0;
  color: var(--text);
  font-size: var(--fs-sm);
}
.review-sug {
  margin: 0.25rem 0 0;
  color: var(--text-muted);
  font-size: var(--fs-xs);
}
.review-state {
  display: flex;
  flex-direction: column;
  gap: 0.6rem;
  padding: 1rem 1.1rem;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-surface);
}
.review-state--error {
  border-color: color-mix(in srgb, var(--danger) 30%, var(--border));
  background: color-mix(in srgb, var(--danger) 6%, var(--bg-surface));
}
.review-state__title {
  margin: 0;
  color: var(--text);
  font-size: var(--fs-md);
  font-weight: 600;
}
.review-state__body {
  margin: 0;
  color: var(--text-muted);
  font-size: var(--fs-sm);
  line-height: 1.55;
}
.review-state__actions {
  display: flex;
  flex-wrap: wrap;
  gap: 0.5rem;
}
.review-note {
  color: var(--text-muted);
  font-size: var(--fs-sm);
}
.review-loc--link {
  padding: 0;
  border: 0;
  background: transparent;
  color: var(--accent);
  font: inherit;
  font-size: var(--fs-xs);
  cursor: pointer;
  text-align: left;
}
.review-loc--link:hover { text-decoration: underline; }

/* ── 完成门禁（§3.3-④）── */
.review-gate {
  display: flex;
  flex-direction: column;
  gap: 0.6rem;
  padding: 1rem 1.1rem;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-surface);
}
.review-gate--blocked {
  border-color: color-mix(in srgb, var(--danger) 30%, var(--border));
  background: color-mix(in srgb, var(--danger) 6%, var(--bg-surface));
}
.review-gate__title {
  margin: 0;
  color: var(--text);
  font-size: var(--fs-md);
  font-weight: 600;
}
.review-gate__body {
  margin: 0;
  color: var(--text-muted);
  font-size: var(--fs-sm);
  line-height: 1.55;
}
.review-gate__reasons {
  margin: 0;
  padding-left: 1.1rem;
  color: var(--text);
  font-size: var(--fs-sm);
  line-height: 1.6;
}
.review-receipt {
  display: flex;
  flex-direction: column;
  gap: 0.6rem;
  padding: 1rem 1.1rem;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-surface);
}
.review-receipt__meta {
  margin: 0;
  display: flex;
  flex-wrap: wrap;
  gap: 0.75rem 1.5rem;
  color: var(--text-muted);
  font-size: var(--fs-sm);
}
.review-receipt__meta dt { display: inline; }
.review-receipt__meta dd { display: inline; margin: 0 0 0 4px; color: var(--text); }
.review-base {
  display: flex;
  flex-direction: column;
  gap: 0.6rem;
  padding: 1rem 1.1rem;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-surface);
}
.review-base__title {
  margin: 0;
  color: var(--text);
  font-size: var(--fs-md);
  font-weight: 600;
}
.review-base__method {
  margin-left: 0.4rem;
  color: var(--text-dim);
  font-size: var(--fs-xs);
  font-weight: 400;
}
.review-base__form {
  display: flex;
  align-items: center;
  gap: 0.5rem;
  flex-wrap: wrap;
}
.review-base__input {
  width: 180px;
  padding: 0.35rem 0.5rem;
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-sm);
  background: var(--bg-surface);
  color: var(--text);
  font-family: inherit;
  font-size: var(--fs-sm);
}
.review-base__error {
  color: var(--danger);
}
.review-base__range {
  display: flex;
  flex-wrap: wrap;
  gap: 0.75rem;
  color: var(--text-dim);
  font-size: var(--fs-xs);
}
.review-base__range code {
  color: var(--text);
  overflow-wrap: anywhere;
}
.review-stats--five {
  grid-template-columns: repeat(5, minmax(0, 1fr));
}
.review-base__notes {
  margin: 0;
  padding-left: 1.1rem;
  color: var(--text-muted);
  font-size: var(--fs-xs);
  line-height: 1.6;
}
@media (max-width: 767.98px) {
  .review-stats {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
  .review-stats--five {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
  .review-picker {
    flex: 1 1 100%;
  }
  .review-picker__select {
    flex: 1;
    max-width: none;
  }
}
</style>
