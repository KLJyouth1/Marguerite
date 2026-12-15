<template>
  <div class="hub control-stage sessions-stage">
    <header class="control-stage__header sessions-topnav__head">
      <div class="control-stage__title-block">
        <h1 class="control-stage__title">{{ t('sessions.title') }}</h1>
        <p class="control-stage__subtitle">
          {{ t('sessions.subtitle') }}
        </p>
      </div>
      <div class="control-stage__actions">
        <input
          ref="importInput"
          type="file"
          accept=".json,application/json"
          class="sessions-io__file"
          @change="onImportFile"
        />
        <button
          class="btn btn--sm btn--ghost"
          :disabled="ioBusy"
          :title="t('sessions.io.importHint')"
          @click="pickImport"
        >
          <Icon name="download" :size="14" style="transform: rotate(180deg)" />
          {{ t('sessions.io.import') }}
        </button>
        <button
          class="btn btn--sm btn--ghost"
          :disabled="ioBusy"
          :title="t('sessions.io.exportAllHint')"
          @click="exportAll"
        >
          <Icon name="download" :size="14" />
          {{ t('sessions.io.exportAll') }}
        </button>
        <button
          class="btn btn--sm btn--ghost"
          :disabled="ioBusy"
          :title="t('sessions.io.shareHint')"
          @click="shareMarkdown"
        >
          <Icon name="share" :size="14" />
          {{ t('sessions.io.share') }}
        </button>
        <button
          class="btn btn--icon btn--ghost sessions-refresh"
          :title="refreshing ? t('sessions.refreshing') : t('sessions.refresh')"
          :aria-label="refreshing ? t('sessions.refreshing') : t('sessions.refresh')"
          :disabled="refreshing"
          @click="refresh"
        >
          <Icon name="refresh" :size="16" />
        </button>
      </div>
    </header>

    <nav class="sessions-topnav__bar" :aria-label="t('sessions.filter.ariaLabel')">
      <div class="hub-filters control-segmented" role="group" :aria-label="t('sessions.filter.ariaLabel')">
        <button
          v-for="chip in FILTER_CHIPS"
          :key="chip.id"
          type="button"
          class="hub-filter control-segmented__btn"
          :class="{ 'is-active': filter === chip.id }"
          :aria-pressed="filter === chip.id"
          @click="setFilter(chip.id)"
        >
          {{ t(chip.labelKey) }}
          <span class="sessions-topnav__count" aria-hidden="true">{{ filterCounts[chip.id] }}</span>
        </button>
      </div>
      <div class="hub-search">
        <span class="hub-search__icon" aria-hidden="true">
          <Icon name="search" :size="14" />
        </span>
        <input
          v-model="search"
          type="text"
          class="hub-search__input"
          :placeholder="t('sessions.search.placeholder')"
          :aria-label="t('sessions.search.ariaLabel')"
          autocomplete="off"
        />
      </div>
      <button
        type="button"
        class="hub-filter control-segmented__btn sessions-group-toggle"
        :class="{ 'is-active': groupByProject }"
        :aria-pressed="groupByProject"
        :title="t('sessions.group.toggleHint')"
        @click="groupByProject = !groupByProject"
      >
        {{ t('sessions.group.toggle') }}
      </button>
    </nav>

    <SessionsTaskInput
      ref="taskInput"
      :workspaces="workspaces"
      :busy="launching"
      @submit="startTask"
    />

    <!-- 0 任务时只留一个空态：此刻「运行中/跨项目/SSH」三行全是零值噪声，
         会和下面的空态重复表达「这里没有内容」（G3 装饰层、H6 状态表达）。 -->
    <AgentWindowSummary
      v-if="!initialLoading && allSessions.length > 0"
      :running-count="runningCount"
      :queued-count="queuedCount"
      :approval-count="pendingApprovals.length"
      :cost-text="costText"
      :project-count="projectCount"
      :root-count="rootCount"
      :multi-root-task-count="multiRootTaskCount"
      :ssh="sshState"
      :running-filter-active="filter === 'running'"
      :group-by-project="groupByProject"
      @filter-running="onSummaryFilterRunning"
      @toggle-group="onSummaryToggleGroup"
      @open-ssh="onSummaryOpenSsh"
    />

    <section class="hub-list">
      <ErrorState
        v-if="sessionListError"
        :message="t('sessions.error.load')"
        :on-retry="loadAll"
      />

      <!-- 已归档 / 回收站视图（P1 会话架构）：与默认列表分开渲染 —— 恢复与
           彻底删除是不同风险级的动作，绝不共用 SessionsLedger 的删除按钮。 -->
      <template v-else-if="isArchiveFilter">
        <EmptyState
          v-if="archiveEntries.length === 0"
          icon="trash"
          :title="filter === 'trash' ? t('sessions.trash.empty') : t('sessions.archived.empty')"
          :description="filter === 'trash' ? t('sessions.trash.emptyBody') : t('sessions.archived.emptyBody')"
          test-id="sessions-archive-empty"
        />
        <ul v-else class="sessions-recycle" :aria-label="t('sessions.title')" data-testid="sessions-archive-list">
          <li
            v-for="item in archiveEntries"
            :key="item.key"
            class="sessions-recycle__row"
            :data-kind="item.sessionKind"
          >
            <span class="sessions-recycle__main">
              <span class="hub-row__icon" aria-hidden="true">
                <Icon name="trash" :size="15" />
              </span>
              <span class="sessions-recycle__body">
                <span class="sessions-recycle__title" :title="item.title">{{ item.title }}</span>
                <span class="sessions-recycle__meta">
                  {{ filter === 'trash' ? trashRetentionHint(item) : formatRelativeTime(item.archivedAt ?? null) }}
                </span>
              </span>
            </span>
            <button
              type="button"
              class="btn btn--sm btn--ghost"
              @click="restoreArchiveRow(item)"
            >
              {{ filter === 'trash' ? t('sessions.trash.restore') : t('sessions.trash.unarchive') }}
            </button>
            <button
              v-if="filter === 'trash'"
              type="button"
              class="btn btn--sm btn--danger"
              @click="purgeArchiveRow(item)"
            >
              {{ t('sessions.trash.purge') }}
            </button>
          </li>
        </ul>
      </template>

      <!-- 首屏骨架（D6）：数据落地前先画出「列表长什么样」。
           骨架行与真实 .hub-row 同高（44px），列表到位时不发生高度跳变；
           旋转指示器只能说明「在转」，说明不了「会得到什么」。 -->
      <div
        v-else-if="isLoading && allSessions.length === 0"
        class="hub-state hub-skeleton"
        role="status"
        aria-live="polite"
        aria-busy="true"
        data-testid="sessions-loading"
      >
        <span class="hub-skeleton__hint">{{ t('sessions.loading') }}</span>
        <ul class="hub-skeleton__list" aria-hidden="true">
          <li v-for="row in 5" :key="row" class="hub-skeleton__row">
            <span class="hub-skeleton__dot"></span>
            <span class="hub-skeleton__icon"></span>
            <span class="hub-skeleton__body">
              <span class="hub-skeleton__bar hub-skeleton__bar--title"></span>
              <span class="hub-skeleton__bar hub-skeleton__bar--sub"></span>
            </span>
            <span class="hub-skeleton__chip"></span>
          </li>
        </ul>
      </div>

      <EmptyState
        v-else-if="allSessions.length === 0"
        icon="sessions"
        :title="t('sessions.empty.title')"
        :description="t('sessions.empty.body')"
        :action-label="t('sessions.empty.action')"
        test-id="sessions-empty"
        @action="focusComposer"
      />

      <EmptyState
        v-else-if="ledgerEntries.length === 0"
        icon="search"
        :icon-size="32"
        :title="t('sessions.noMatches.title')"
        :description="t('sessions.noMatches.body')"
        test-id="sessions-no-match"
      >
        <button class="btn btn--ghost btn--sm" @click="clearFilters">{{ t('sessions.noMatches.clear') }}</button>
      </EmptyState>

      <SessionsLedger
        v-else
        :entries="ledgerEntries"
        :agent-names="agentNames"
        :agents-loaded="agentsLoaded"
        :needs-input-keys="needsInputKeys"
        @open="openSession"
        @remove="removeSession"
        @export="exportSession"
      />
    </section>

    <!-- 会话脉络图：只有真的存在 fork 血缘时才出现（PRD §3.2）。 -->
    <SessionLineageGraph
      v-if="!isArchiveFilter && lineageModel.edges.length > 0"
      :model="lineageModel"
      @open="openLineageNode"
    />

    <SessionInspectDrawer
      :open="inspectItem !== null"
      :item="inspectItem"
      :agent-name="inspectAgentName"
      :parent-item="inspectParent"
      :needs-input="inspectItem ? needsInputKeys.has(inspectItem.key) : false"
      @close="closeInspect"
      @open-chat="openInChat"
      @aborted="onInspectAborted"
    />
  </div>
</template>

<script setup lang="ts">
import { computed, onActivated, onDeactivated, onUnmounted, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { useRoute, useRouter } from 'vue-router'
import { useRpcStore } from '@/stores/rpc'
import { readAuthToken } from '@/views/chat/read-auth-token'
import Icon from '@/components/Icon.vue'
import EmptyState from '@/components/EmptyState.vue'
import ErrorState from '@/components/ErrorState.vue'
import { useConfirm } from '@/composables/useConfirm'
import { useToasts } from '@/composables/useToasts'
import { requestUsageSnapshot } from '@/composables/usage/useUsageQuery'
import type { UsageSnapshot } from '@/types/usage'
import SessionsTaskInput from '@/components/sessions/SessionsTaskInput.vue'
import AgentWindowSummary, { type AgentWindowSshState } from '@/components/sessions/AgentWindowSummary.vue'
import SessionsLedger from '@/components/sessions/SessionsLedger.vue'
import SessionInspectDrawer from '@/components/sessions/SessionInspectDrawer.vue'
import SessionLineageGraph from '@/components/sessions/SessionLineageGraph.vue'
import { buildSessionLineage } from '@/utils/sessionLineage'
import {
  sessionExportBoundary,
  sessionImportWasPartial,
  unrestoredFieldList,
  type SessionPortabilityMetadata,
} from '@/utils/sessionPortability'
import {
  arrangeSessionLedger,
  arrangeSessionLedgerByProject,
  archiveSessions,
  itemKey,
  normalizeSessionItem,
  restoreSessions,
  sessionMatches,
  sessionParentKey,
  useSessions,
  type SessionItem,
} from '@/composables/useSessions'
import { useProjectWorkspaces } from '@/composables/useProjectWorkspaces'
import { readSshProbeMemory } from '@/utils/ssh/probeMemory'
import { createClientRequestId } from '@/utils/chat/messageIdentity'
import {
  dispatchLocalSessionsDeleted,
  localSessionResetDetail,
  localSessionsDeletedDetail,
  LOCAL_SESSION_RESET_EVENT,
  LOCAL_SESSIONS_DELETED_EVENT,
} from '@/utils/sessionSync'
import { formatRelativeTime, sessionAgentIdentity } from '@/components/sessions/sessionDisplay'

type FilterId = 'all' | 'running' | 'chats' | 'automations' | 'channels' | 'archived' | 'trash'

interface AgentsListResponse {
  agents?: Array<{ id?: string; name?: string }>
}

interface DeleteResponse {
  ok?: boolean
  error?: string
  deleted?: string[]
  errors?: unknown[]
}

const FILTER_CHIPS: Array<{ id: FilterId; labelKey: string }> = [
  { id: 'all', labelKey: 'sessions.filter.all' },
  { id: 'running', labelKey: 'sessions.filter.running' },
  { id: 'chats', labelKey: 'sessions.filter.chats' },
  { id: 'automations', labelKey: 'sessions.filter.automations' },
  { id: 'channels', labelKey: 'sessions.filter.channels' },
  // P1 会话架构：已归档（默认列表隐藏、可恢复）与回收站（软删除 30 天保留期）。
  { id: 'archived', labelKey: 'sessions.filter.archived' },
  { id: 'trash', labelKey: 'sessions.filter.trash' },
]

const FILTER_KINDS: Partial<Record<Exclude<FilterId, 'all' | 'running'>, string>> = {
  chats: 'chat',
  automations: 'cron',
  channels: 'channel',
}

const REFRESH_DEBOUNCE_MS = 150
const FALLBACK_POLL_MS = 30000
// 导入边界/敏感内容警告比普通 toast 信息更长，给用户留出阅读时间；不是自动重试计时。
const IMPORT_WARNING_TOAST_MS = 12000
const SESSIONS_VIEW_SYNC_SOURCE = 'sessions-view'

const { t } = useI18n()
const router = useRouter()
const route = useRoute()
const rpc = useRpcStore()
const { confirm } = useConfirm()
const { sessionsList, allSessions, isLoading, sessionListError, loadSessions } = useSessions()

/**
 * 会话脉络图（PRD §3.2，P2）。三域归属：工作区共享 —— 它是会话列表的
 * 衍生视图（同 SessionsView 顶部的归档/回收站两份列表），随列表刷新
 * 整体重建，绝不进全局 store；字段缺失（Rust 网关不下发 fork 血缘）时
 * edges 为空，图整体隐藏，绝不画假 DAG。
 */
const lineageModel = computed(() => buildSessionLineage(allSessions.value))
const {
  workspaces,
  loadWorkspaces,
  openWorkspace,
  hasLoaded: workspacesLoaded,
  error: workspacesError,
} = useProjectWorkspaces()

/**
 * 总览分组：默认按项目/目录分组 —— 这正是「一个窗口看全部项目」的核心，
 * 关掉后退回按时间平铺（保留老行为，方便按最近活动扫列表）。
 */
const groupByProject = ref(true)
const GROUP_STORAGE_KEY = 'marguerite.sessions.groupByProject'
try {
  const storedGroup = sessionStorage.getItem(GROUP_STORAGE_KEY)
  if (storedGroup === '0') groupByProject.value = false
} catch (err) {
  // 存储不可用：保持默认分组，不影响数据。
  console.warn('[SessionsView] 读取分组偏好失败，使用默认分组', err)
}
watch(groupByProject, value => {
  try {
    sessionStorage.setItem(GROUP_STORAGE_KEY, value ? '1' : '0')
  } catch (err) {
    // 与筛选条件同一策略：写不进去也不阻断。
    console.warn('[SessionsView] 写入分组偏好失败', err)
  }
}, { flush: 'sync' })

/** 发起任务中：只用于禁用表单，不用来伪造行状态。 */
const launching = ref(false)

/** 空态 CTA 的落点：复用页面唯一的任务输入框，不再造第二个入口。 */
const taskInput = ref<InstanceType<typeof SessionsTaskInput> | null>(null)
function focusComposer(): void {
  taskInput.value?.focus()
}

/**
 * 首屏「还没有任何会话数据、正在拉列表」的窗口期。
 *
 * 真机缺陷（08-sessions.png）：「一切正常」绿勾与「正在加载任务」转圈同时出现——
 * 状态摘要把 `runningCount=0` 当成"确实没事"，但它此刻的语义只是"还没读到"。
 * 这个窗口期不显示摘要，等列表落地后再给结论。
 */
const initialLoading = computed(() => isLoading.value && allSessions.value.length === 0)

// ── Agent 窗口摘要（跨项目 / 多目录 / SSH）─────────────────────────────
// 三行都读真实来源；读不到就是 null（渲染「不可用」），不用 0 冒充。
const projectCount = computed<number | null>(() => {
  if (!rpc.canManageProjectWorkspaces) return null
  if (workspacesError.value) return null
  return workspacesLoaded.value ? workspaces.value.length : null
})

const multiRootTaskCount = computed<number | null>(() => {
  if (initialLoading.value || sessionListError.value) return null
  return allSessions.value.filter(item => (item.projectPaths?.length || 0) > 1).length
})

/** 所有会话实际绑定的根目录（去重、去尾部分隔符）；没有会话绑定目录时是真实的 0。 */
const rootCount = computed<number | null>(() => {
  if (initialLoading.value || sessionListError.value) return null
  const roots = new Set<string>()
  for (const item of allSessions.value) {
    for (const path of item.projectPaths || []) {
      const normalized = path.replace(/[\\/]+$/, '')
      if (normalized) roots.add(normalized)
    }
  }
  return roots.size
})

const costText = computed<string | null>(() => {
  if (costUsd.value == null) return null
  return t(
    costPeriod.value === 'today' ? 'sessions.agentWindow.costToday' : 'sessions.agentWindow.costTotal',
    { amount: `$${costUsd.value.toFixed(2)}` },
  )
})

const sshState = ref<AgentWindowSshState | null>(null)

/**
 * SSH 行只读「台账里登记了几台 + 本地记忆里最近探测结果」，不自动发起远端连接：
 * `collab.ssh.probe` 会走审批门，页面加载时探测等于偷偷跑远端命令。
 */
async function refreshSsh() {
  if (!rpc.isLocalOwner || !rpc.supportsMethod('collab.ssh.list')) {
    sshState.value = { status: 'unavailable', hosts: 0, probed: 0, ok: 0 }
    return
  }
  try {
    const response = await rpc.call<{ ok?: boolean; entries?: Array<{ name?: string }> }>('collab.ssh.list')
    if (response?.ok === false) {
      sshState.value = { status: 'unavailable', hosts: 0, probed: 0, ok: 0 }
      return
    }
    const entries = response?.entries || []
    const memory = readSshProbeMemory()
    let probed = 0
    let ok = 0
    for (const entry of entries) {
      const record = memory[String(entry?.name || '')]
      if (!record) continue
      probed += 1
      if (record.ok) ok += 1
    }
    sshState.value = { status: 'ready', hosts: entries.length, probed, ok }
  } catch {
    sshState.value = { status: 'unavailable', hosts: 0, probed: 0, ok: 0 }
  }
}

const filter = ref<FilterId>('all')
const search = ref('')
const FILTER_STORAGE_KEY = 'marguerite.sessions.filters'

try {
  const stored = JSON.parse(sessionStorage.getItem(FILTER_STORAGE_KEY) || 'null') as { filter?: unknown; search?: unknown } | null
  if (stored && typeof stored === 'object') {
    if (FILTER_CHIPS.some(chip => chip.id === stored.filter)) filter.value = stored.filter as FilterId
    if (typeof stored.search === 'string') search.value = stored.search
  }
} catch (error) {
  // 存储不可用时退回默认筛选；原因留痕。
  console.warn('[sessions-view] 恢复筛选条件失败，按默认筛选处理', error)
}

let filterPersistWarned = false
watch([filter, search], () => {
  try {
    sessionStorage.setItem(FILTER_STORAGE_KEY, JSON.stringify({ filter: filter.value, search: search.value }))
  } catch (error) {
    // 隐私模式或额度不足不影响筛选本身；只提示一次，避免每次输入都刷屏。
    if (!filterPersistWarned) {
      filterPersistWarned = true
      console.warn('[sessions-view] 筛选条件无法写入 sessionStorage，本次会话不再重试提示', error)
    }
  }
}, { flush: 'sync' })

/**
 * 筛选切换：`running` 同时写进 URL（`?filter=running`），
 * 这样顶栏「N 个运行中」跳过来就能直接落到运行中列表，也便于分享/回退。
 */
function setFilter(next: FilterId) {
  filter.value = next
  const query = { ...route.query }
  if (next === 'running') query.filter = 'running'
  else delete query.filter
  void router.replace({ query })
}

/** 从 URL 恢复 running 筛选（顶栏跳转 / 浏览器前进后退 / 激活缓存页）。 */
function applyFilterFromRoute() {
  const queryFilter = Array.isArray(route.query.filter) ? route.query.filter[0] : route.query.filter
  if (queryFilter === 'running') filter.value = 'running'
  else if (filter.value === 'running') filter.value = 'all'
}

function onSummaryFilterRunning() {
  setFilter(filter.value === 'running' ? 'all' : 'running')
}

function onSummaryToggleGroup() {
  groupByProject.value = !groupByProject.value
}

function onSummaryOpenSsh() {
  void router.push('/ssh-collab')
}

watch(() => route.query.filter, applyFilterFromRoute)

// ── 会话可移植性（导出 / 分享 / 导入）──────────────────────────────
// 导出走 Rust `sessions.export`（可移植子集，不是完整备份）；分享生成 Markdown；
// 导入先落盘再 `loadAll()` 回读，避免前端伪造"已导入"。未恢复字段必须可见。
const importInput = ref<HTMLInputElement | null>(null)
const ioBusy = ref(false)
const importBoundary = ref('')
const { pushToast } = useToasts()

function notifyExportBoundary(r: SessionExportResult, n: number) {
  pushToast(t('sessions.io.exportDone', { n }), { tone: 'ok' })
  const warning = sessionExportBoundary(r).sensitiveWarning
  if (warning) pushToast(warning, { tone: 'warn', duration: IMPORT_WARNING_TOAST_MS })
}

interface SessionExportResult extends SessionPortabilityMetadata {
  ok: boolean
  sessions?: unknown[]
  markdown?: string
  error?: string
  code?: string
}

function fileStamp(): string {
  const d = new Date()
  const p = (n: number) => String(n).padStart(2, '0')
  return `${d.getFullYear()}${p(d.getMonth() + 1)}${p(d.getDate())}-${p(d.getHours())}${p(d.getMinutes())}${p(d.getSeconds())}`
}

function downloadText(filename: string, text: string, mime: string) {
  const url = URL.createObjectURL(new Blob([text], { type: mime }))
  const a = document.createElement('a')
  a.href = url
  a.download = filename
  a.click()
  URL.revokeObjectURL(url)
}

function ioError(e: unknown): string {
  return e instanceof Error ? e.message : String(e)
}

async function exportAll() {
  ioBusy.value = true
  try {
    const r = await rpc.call<SessionExportResult>('sessions.export', {})
    if (!r.ok) {
      pushToast(t('sessions.io.exportFailed', { error: r.error || r.code || 'unknown' }), { tone: 'danger' })
      return
    }
    downloadText(`marguerite-sessions-${fileStamp()}.json`, JSON.stringify(r, null, 2), 'application/json')
    notifyExportBoundary(r, r.sessions?.length ?? 0)
  } catch (e) {
    pushToast(t('sessions.io.exportFailed', { error: ioError(e) }), { tone: 'danger' })
  } finally {
    ioBusy.value = false
  }
}

async function exportSession(item: { key: string }) {
  ioBusy.value = true
  try {
    const r = await rpc.call<SessionExportResult>('sessions.export', { sessionId: item.key })
    if (!r.ok) {
      pushToast(t('sessions.io.exportFailed', { error: r.error || r.code || 'unknown' }), { tone: 'danger' })
      return
    }
    const safe = item.key.replace(/[^\w.-]+/g, '_')
    downloadText(`marguerite-session-${safe}.json`, JSON.stringify(r, null, 2), 'application/json')
    notifyExportBoundary(r, r.sessions?.length ?? 0)
  } catch (e) {
    pushToast(t('sessions.io.exportFailed', { error: ioError(e) }), { tone: 'danger' })
  } finally {
    ioBusy.value = false
  }
}

/** 分享：生成 Markdown（含思考与工具调用）→ 复制 + 下载 .md。 */
async function shareMarkdown() {
  ioBusy.value = true
  try {
    const r = await rpc.call<SessionExportResult>('sessions.export', { format: 'markdown' })
    if (!r.ok || !r.markdown) {
      pushToast(t('sessions.io.shareFailed', { error: r.error || r.code || 'unknown' }), { tone: 'danger' })
      return
    }
    downloadText(`marguerite-share-${fileStamp()}.md`, r.markdown, 'text/markdown')
    try {
      await navigator.clipboard.writeText(r.markdown)
      pushToast(t('sessions.io.shareCopied'), { tone: 'ok' })
    } catch {
      // 剪贴板被拒（非安全上下文）时，下载已完成，如实提示。
      pushToast(t('sessions.io.shareDownloaded'), { tone: 'info' })
    }
  } catch (e) {
    pushToast(t('sessions.io.shareFailed', { error: ioError(e) }), { tone: 'danger' })
  } finally {
    ioBusy.value = false
  }
}

function pickImport() {
  importInput.value?.click()
}

async function onImportFile(event: Event) {
  const input = event.target as HTMLInputElement
  const file = input.files?.[0]
  if (!file) return
  ioBusy.value = true
  try {
    const payload = await file.text()
    const r = await rpc.call<{
      ok: boolean
      total?: number
      skipped?: unknown[]
      imported?: unknown[]
      omittedMessages?: number
      partial?: boolean
      error?: string
      code?: string
    } & SessionPortabilityMetadata>('sessions.import', { payload })
    if (!r.ok) {
      pushToast(t('sessions.io.importFailed', { error: r.error || r.code || 'unknown' }), { tone: 'danger' })
      return
    }
    const partial = sessionImportWasPartial(r)
    const omitted = unrestoredFieldList(r)
    const omittedMessages = r.omittedMessages ?? 0
    importBoundary.value = t('sessions.io.importSubsetDetail', {
      fields: omitted.join(', '),
      omittedMessages,
    })
    pushToast(
      t('sessions.io.importDone', { n: r.total ?? 0, skipped: r.skipped?.length ?? 0 }),
      // 部分成功（有跳过/截断）不能显示成完全成功；子集导入也不能声称无损恢复。
      { tone: partial ? 'warn' : 'ok' },
    )
    pushToast(importBoundary.value, { tone: 'warn', duration: IMPORT_WARNING_TOAST_MS })
    const sensitiveWarning = sessionExportBoundary(r).sensitiveWarning
    if (sensitiveWarning) {
      pushToast(sensitiveWarning, { tone: 'warn', duration: IMPORT_WARNING_TOAST_MS })
    }
    await loadAll()
  } catch (e) {
    pushToast(t('sessions.io.importFailed', { error: ioError(e) }), { tone: 'danger' })
  } finally {
    ioBusy.value = false
    input.value = ''
  }
}
const agentNames = ref<Map<string, string>>(new Map())
const agentsLoaded = ref(false)
let agentsRequestGeneration = 0
const pendingApprovals = ref<string[]>([])
const costUsd = ref<number | null>(null)
const costPeriod = ref<'today' | 'total'>('total')

let refreshTimer: ReturnType<typeof setTimeout> | null = null
let pollTimer: ReturnType<typeof setInterval> | null = null
let unsubs: Array<() => void> = []
let lastCostSnapshot: UsageSnapshot | null = null

// ---------------------------------------------------------------------------
// Derivations
// ---------------------------------------------------------------------------

const runningCount = computed(() => allSessions.value.filter(s => s.runStatus === 'running').length)
const queuedCount = computed(() => allSessions.value.filter(s => s.runStatus === 'queued').length)
const needsInputKeys = computed(() => new Set(pendingApprovals.value))

function matchesKind(item: SessionItem, kind: string | null, byKey: Map<string, SessionItem>): boolean {
  if (!kind) return true
  // Subagent rows follow their parent through the filter.
  let current: SessionItem | undefined = item
  for (let hop = 0; current && hop < 4; hop++) {
    if (current.sessionKind === kind) return true
    const parentKey = sessionParentKey(current)
    current = parentKey ? byKey.get(parentKey) : undefined
  }
  return false
}

function matchesFilter(item: SessionItem, byKey: Map<string, SessionItem>): boolean {
  if (filter.value === 'all') return true
  if (filter.value === 'running') return item.runStatus === 'running'
  return matchesKind(item, FILTER_KINDS[filter.value] ?? null, byKey)
}

/** Tab badges read the same kind matcher as the ledger so counts never drift. */
const filterCounts = computed<Record<FilterId, number>>(() => {
  const byKey = new Map(allSessions.value.map(item => [item.key, item]))
  const counts: Record<FilterId, number> = {
    all: allSessions.value.length,
    running: 0,
    chats: 0,
    automations: 0,
    channels: 0,
    // P1 会话架构：计数读各自的视图数据，不拿默认列表冒克。
    archived: archivedSessions.value.length,
    trash: trashSessions.value.length,
  }
  for (const item of allSessions.value) {
    if (item.runStatus === 'running') counts.running += 1
    for (const id of ['chats', 'automations', 'channels'] as const) {
      if (matchesKind(item, FILTER_KINDS[id] ?? null, byKey)) counts[id] += 1
    }
  }
  return counts
})

const ledgerEntries = computed(() => {
  const query = search.value.trim().toLowerCase()
  const byKey = new Map(allSessions.value.map(item => [item.key, item]))
  const visible = allSessions.value.filter(item =>
    matchesFilter(item, byKey) && (!query || sessionMatches(item, query)))
  if (!groupByProject.value) return arrangeSessionLedger(visible)
  return arrangeSessionLedgerByProject(
    visible,
    workspaces.value.map(workspace => ({ id: workspace.id, name: workspace.name, path: workspace.path })),
  )
})

// The inspected row tracks the live session list by key so status flips keep
// rendering; the click-time snapshot covers rows that drop out of the list.
const inspectKey = ref('')
const inspectFallback = ref<SessionItem | null>(null)

const inspectItem = computed(() => {
  if (!inspectKey.value) return null
  return allSessions.value.find(item => item.key === inspectKey.value) || inspectFallback.value
})

const inspectParent = computed(() => {
  const item = inspectItem.value
  if (!item) return null
  const parentKey = sessionParentKey(item)
  return parentKey ? allSessions.value.find(candidate => candidate.key === parentKey) || null : null
})

const inspectAgentName = computed(() => {
  const identity = sessionAgentIdentity(
    inspectItem.value?.effectiveAgentId,
    agentNames.value,
    agentsLoaded.value,
  )
  if (identity.kind === 'unknown') return t('sessions.unknownAgent')
  if (identity.kind === 'deleted') return t('sessions.deletedAgent', { id: identity.value })
  return identity.value
})

// ── 已归档 / 回收站（P1 会话架构）───
//
// 三域归属：这两份列表是「会话列表」的衍生视图，随 sessions.changed 刷新，
// 不进全局 store（只有会话页这一处消费）；行内不缓存任何全局状态。
// SESSION_LIST_MISSING_TOLERANCE 语义仅适用于默认列表的降级容忍，
 // 这两份视图读失败时保留上一次数据并在控制台留痕，不静默清空。
const archivedSessions = ref<SessionItem[]>([])
const trashSessions = ref<SessionItem[]>([])

interface ArchiveListResponse {
  sessions?: unknown[]
  keys?: unknown[]
}

async function loadArchiveView(trash: boolean): Promise<void> {
  try {
    const data = await rpc.call<ArchiveListResponse>('sessions.list', trash ? { trash: true } : { archived: true })
    const raw = (data?.sessions || data?.keys || []).filter(entry => !!itemKey(entry))
    const items = raw
      .map(normalizeSessionItem)
      .filter((entry): entry is SessionItem => !!entry)
    if (trash) trashSessions.value = items
    else archivedSessions.value = items
  } catch (error) {
    // 读取失败保留上一次数据：清空会让刚归档/刚删除的会话从视图里消失，
    // 比旧数据更误导。失败原因进控制台（轮询路径，不刷 toast）。
    console.warn('[sessions-view] 归档/回收站列表读取失败，保留上次数据', error)
  }
}

function loadArchivedAndTrash(): void {
  void loadArchiveView(true)
  void loadArchiveView(false)
}

const isArchiveFilter = computed(() => filter.value === 'archived' || filter.value === 'trash')

/** 当前筛选（已归档/回收站）下的行，按搜索词过滤后平铺。 */
const archiveEntries = computed<SessionItem[]>(() => {
  if (!isArchiveFilter.value) return []
  const source = filter.value === 'trash' ? trashSessions.value : archivedSessions.value
  const query = search.value.trim().toLowerCase()
  return source.filter(item => !query || sessionMatches(item, query))
})

/** 回收站保留期（天），与后端 SESSION_DELETE_RETENTION_DAYS 一致；仅用于展示。 */
const TRASH_RETENTION_DAYS = 30

function trashRetentionHint(item: SessionItem): string {
  if (!item.deletedAt) return ''
  const daysLeft = Math.max(0, TRASH_RETENTION_DAYS - Math.floor((Date.now() - item.deletedAt) / 86_400_000))
  return t('sessions.trash.retentionHint', { days: daysLeft })
}

/**
 * 已归档 / 回收站行的恢复：归档 → 取消归档；回收站 → 清 deleted_at。
 * 成功后刷新对应视图与默认列表（sessions.changed 也会触发，这里主动刷一次保证即时）。
 */
async function restoreArchiveRow(item: SessionItem) {
  const fromTrash = filter.value === 'trash'
  try {
    const result = fromTrash ? await restoreSessions([item.key]) : await archiveSessions([item.key], false)
    const touched = new Set(
      // 联合类型窄化：restore 回 `restored`、archive 回 `changed`，按动作取各自的确认键集。
      'restored' in (result ?? {})
        ? (result as { restored?: string[] }).restored ?? []
        : (result as { changed?: string[] }).changed ?? [],
    )
    if (!touched.has(item.key)) {
      throw new Error(result?.error || '后端未确认恢复')
    }
    pushToast(t('sessions.trash.restored', { title: item.title }), { tone: 'ok' })
  } catch (error) {
    pushToast(t('sessions.trash.restoreFailed', { error: ioError(error) }), { tone: 'danger' })
  }
  loadArchivedAndTrash()
  void loadSessions()
}

/** 回收站「彻底删除」：物理删除（purge:true），不可恢复，必须显式确认。 */
async function purgeArchiveRow(item: SessionItem) {
  const ok = await confirm({
    title: t('sessions.trash.purgeTitle'),
    body: t('sessions.trash.purgeBody', { title: item.title }),
    primaryLabel: t('sessions.trash.purgeConfirm'),
  })
  if (!ok) return
  try {
    const result = await rpc.call<DeleteResponse>('sessions.delete', { keys: [item.key], purge: true })
    if (!result?.deleted?.includes(item.key)) {
      throw new Error(result?.error || '后端未确认彻底删除')
    }
    pushToast(t('sessions.trash.purged', { title: item.title }), { tone: 'ok' })
  } catch (error) {
    pushToast(t('sessions.trash.purgeFailed', { error: ioError(error) }), { tone: 'danger' })
  }
  loadArchivedAndTrash()
  void loadSessions()
}

// ---------------------------------------------------------------------------
// Data loading
// ---------------------------------------------------------------------------

async function loadAgents() {
  const generation = ++agentsRequestGeneration
  try {
    const data = await rpc.call<AgentsListResponse>('agents.list')
    if (generation !== agentsRequestGeneration) return
    agentNames.value = new Map(
      (data?.agents || [])
        .filter(agent => agent.id)
        .map(agent => [String(agent.id), String(agent.name || agent.id)]))
    agentsLoaded.value = true
  } catch {
    if (generation === agentsRequestGeneration) {
      // A stale directory must not produce false “Deleted agent” labels after
      // the current authoritative lookup failed.
      agentsLoaded.value = false
    }
  }
}

function approvalAuthHeaders(): Record<string, string> {
  const headers: Record<string, string> = {}
  const token = readAuthToken()
  if (token) headers['Authorization'] = `Bearer ${token}`
  return headers
}

async function refreshApprovals() {
  try {
    const res = await fetch('/api/approvals', { headers: approvalAuthHeaders() })
    if (!res.ok) return
    const data = await res.json() as { pending?: Array<{ sessionKey?: string }> }
    pendingApprovals.value = (data.pending || [])
      .map(item => String(item.sessionKey || '').trim())
      .filter(Boolean)
  } catch (error) {
    // 保留上一次已知的待审批数量；失败原因进控制台（该轮询每 5s 一次，不刷屏提示）。
    console.warn('[sessions-view] /api/approvals 轮询失败，保留上次计数', error)
  }
}

async function refreshCost() {
  try {
    const snapshot = await requestUsageSnapshot(rpc, 'today', {
      days: false,
      models: false,
      sessions: false,
      // Old gateways only expose lifetime totals. Showing that value is safe
      // as long as the label says total rather than incorrectly claiming today.
      fallbackRange: 'all',
      cachedSnapshot: lastCostSnapshot,
    })
    lastCostSnapshot = snapshot
    costUsd.value = snapshot.totals.cost
    costPeriod.value = snapshot.source === 'usage_ledger' ? 'today' : 'total'
  } catch {
    costUsd.value = null
    costPeriod.value = 'total'
  }
}

function loadAll() {
  void loadSessions()
  void loadAgents()
  void refreshApprovals()
  void refreshCost()
  void refreshSsh()
  loadArchivedAndTrash()
  // 项目清单失败不能拖垮会话列表：分组会退回「未注册目录」桶，UI 仍可用。
  void loadWorkspaces().catch(() => {})
}

const refreshing = ref(false)

// Manual refresh shows a busy state; the fallback poll keeps calling loadAll so
// the button reacts only to user clicks, not background refreshes.
async function refresh() {
  if (refreshing.value) return
  refreshing.value = true
  try {
    await Promise.all([loadSessions(), loadAgents(), refreshApprovals(), refreshCost(), refreshSsh(), loadWorkspaces().catch(() => [])])
    loadArchivedAndTrash()
  } finally {
    refreshing.value = false
  }
}

function scheduleSessionRefresh() {
  if (refreshTimer) clearTimeout(refreshTimer)
  refreshTimer = setTimeout(() => {
    refreshTimer = null
    void loadSessions()
    loadArchivedAndTrash()
  }, REFRESH_DEBOUNCE_MS)
}

function applyLocalDeletedSessions(keys: Set<string>) {
  if (keys.size === 0) return
  sessionsList.value = sessionsList.value.filter(item => !keys.has(itemKey(item)))
  pendingApprovals.value = pendingApprovals.value.filter(key => !keys.has(key))
  if (inspectKey.value && keys.has(inspectKey.value)) closeInspect()
}

function handleLocalSessionsDeleted(event: Event) {
  const detail = localSessionsDeletedDetail(event)
  if (!detail || detail.source === SESSIONS_VIEW_SYNC_SOURCE) return
  applyLocalDeletedSessions(new Set(detail.keys))
  scheduleSessionRefresh()
}

// 清空不改会话存在性，但本表里的消息计数与更新时间都会变，所以只刷新数据，
// 不动列表成员（也不关 inspect 抽屉 —— 会话还在）。
function handleLocalSessionReset(event: Event) {
  if (!localSessionResetDetail(event)) return
  scheduleSessionRefresh()
}

function handleApprovalPush() {
  void refreshApprovals()
}

// ---------------------------------------------------------------------------
// Actions
// ---------------------------------------------------------------------------

/**
 * 「开始任务」：
 * - 未选目录 → 保持原行为（跳到新对话，由对话页决定工作区）；
 * - 选了目录 → 注册项目 → 建任务会话（绑定目录）→ `chat.send` 真正开跑。
 *
 * 三步都失败可见：注册失败只降级（目录仍绑到会话台账，`chat.send` 会按台账
 * 回退解析工作区），建会话/发送失败则直接弹错误，绝不把空会话说成「已开始」。
 */
async function startTask(text: string, path: string) {
  if (!path) {
    router.push({
      path: '/chat/new',
      query: { agent: 'main' },
      // autosend asks the draft to fire the prefill in one step, so "Start task"
      // actually starts the task instead of dropping the operator at the composer.
      state: { prefill: text, autosend: true },
    }).catch((err) => {
      console.warn('[SessionsView] 启动预填任务失败', err)
    })
    return
  }
  if (launching.value) return
  launching.value = true
  let workspaceId = ''
  try {
    try {
      const workspace = await openWorkspace(path)
      workspaceId = workspace?.id || ''
      if (!workspaceId) {
        pushToast(t('sessions.launch.registerFallback'), { tone: 'warn' })
      }
    } catch (error) {
      // 非桌面宿主/无项目权限时不阻断：会话仍按 projectPath 绑定目录。
      console.warn('[sessions-view] 目录注册失败，按目录直接发起', error)
      pushToast(t('sessions.launch.registerFallback'), { tone: 'warn' })
    }
    const title = text.length > 60 ? `${text.slice(0, 60)}…` : text
    const created = await rpc.call<{ ok?: boolean; session?: string; error?: string }>(
      'taskBall.createTask',
      { title, projectPath: path },
    )
    const sessionKey = String(created?.session || '').trim()
    if (created?.ok === false || !sessionKey) {
      throw new Error(created?.error || 'taskBall.createTask returned no session')
    }
    const sent = await rpc.call<{ ok?: boolean; error?: string }>('chat.send', {
      sessionKey,
      message: text,
      clientRequestId: createClientRequestId(),
      queueMode: 'followup',
      ...(workspaceId ? { workspaceId } : {}),
    })
    if (sent?.ok === false) throw new Error(sent.error || 'chat.send failed')
    pushToast(t('sessions.launch.started', { title }), { tone: 'ok' })
    router.push({ path: '/chat', query: { session: sessionKey } }).catch(() => {})
  } catch (error) {
    pushToast(t('sessions.launch.failed', { error: ioError(error) }), { tone: 'danger' })
  } finally {
    launching.value = false
  }
}

// Row click opens the inspect drawer; navigation moved to the drawer's
// explicit "Open in chat" action.
function openSession(item: SessionItem) {
  inspectKey.value = item.key
  inspectFallback.value = item
}

// 脉络图节点点击与台账行同语义：开检查抽屉，跳转留给抽屉里的显式动作。
function openLineageNode(key: string) {
  const item = allSessions.value.find(entry => entry.key === key)
  if (item) openSession(item)
}

function closeInspect() {
  inspectKey.value = ''
  inspectFallback.value = null
}

function openInChat(item: SessionItem) {
  closeInspect()
  router.push({ path: '/chat', query: { session: item.key } })
}

function onInspectAborted() {
  void loadSessions()
}

function clearFilters() {
  setFilter('all')
  search.value = ''
}

async function removeSession(item: SessionItem) {
  const ok = await confirm({
    title: t('sessions.delete.title'),
    body: t('sessions.delete.body', { title: item.title }),
    primaryLabel: t('sessions.delete.confirm'),
  })
  if (!ok) {
    return
  }
  let result: DeleteResponse | null = null
  try {
    result = await rpc.call<DeleteResponse>('sessions.delete', { keys: [item.key] })
  } catch (err) {
    // 删除失败必须让用户看见：此前只 console.warn，按钮点完像“已经删了”。
    pushToast(t('sessions.delete.failed', { error: ioError(err) }), { tone: 'danger' })
    void loadSessions()
    return
  }
  if (result?.ok === false) {
    pushToast(t('sessions.delete.failed', { error: result.error || 'sessions.delete returned ok:false' }), { tone: 'danger' })
    void loadSessions()
    return
  }
  const deleted = new Set(result?.deleted || [])
  if (!deleted.has(item.key)) {
    const detail = result?.errors?.length
      ? JSON.stringify(result.errors)
      : '后端未报告该会话已删除'
    pushToast(t('sessions.delete.failed', { error: detail }), { tone: 'danger' })
    void loadSessions()
    return
  }
  applyLocalDeletedSessions(deleted)
  dispatchLocalSessionsDeleted(deleted, SESSIONS_VIEW_SYNC_SOURCE)
  void loadSessions()
}

// ---------------------------------------------------------------------------
// Lifecycle
// ---------------------------------------------------------------------------

// This view is kept-alive (route meta.keepAlive), so live subscriptions and the
// fallback poll are bound on activation and released on deactivation — they must
// not keep firing while the view is cached and off-screen. onActivated also runs
// on first display, covering the initial load. onUnmounted is a final safety net
// for the rare case the KeepAlive cache evicts this instance.
function teardownLive() {
  unsubs.forEach(unsub => unsub())
  unsubs = []
  if (refreshTimer) { clearTimeout(refreshTimer); refreshTimer = null }
  if (pollTimer) { clearInterval(pollTimer); pollTimer = null }
  window.removeEventListener(LOCAL_SESSIONS_DELETED_EVENT, handleLocalSessionsDeleted)
  window.removeEventListener(LOCAL_SESSION_RESET_EVENT, handleLocalSessionReset)
}

onActivated(() => {
  applyFilterFromRoute()
  loadAll()
  window.removeEventListener(LOCAL_SESSIONS_DELETED_EVENT, handleLocalSessionsDeleted)
  window.addEventListener(LOCAL_SESSIONS_DELETED_EVENT, handleLocalSessionsDeleted)
  window.removeEventListener(LOCAL_SESSION_RESET_EVENT, handleLocalSessionReset)
  window.addEventListener(LOCAL_SESSION_RESET_EVENT, handleLocalSessionReset)
  unsubs = [
    rpc.on('sessions.changed', scheduleSessionRefresh),
    rpc.on('exec.approval.requested', handleApprovalPush),
    rpc.on('exec.approval.resolved', handleApprovalPush),
    rpc.on('plugin.approval.requested', handleApprovalPush),
    rpc.on('plugin.approval.resolved', handleApprovalPush),
  ]
  pollTimer = setInterval(loadAll, FALLBACK_POLL_MS)
})

onDeactivated(teardownLive)
onUnmounted(teardownLive)
</script>

<style scoped>
.sessions-stage {
  margin-inline: auto;
  max-width: 1280px;
  padding-bottom: var(--sp-8);
  width: 100%;
}

.sessions-stage .control-stage__header {
  align-items: flex-start;
}

/* 任务记录页此前单独把 H1 压到 30.64px（与其它页 37.36px 并存），属于
   同一角色多种尺寸。尺寸统一走 .control-stage__title（A1/#1）。 */

.sessions-io__file {
  display: none;
}

/* 已归档 / 回收站：与台账同一套扁平行语言（无卡片、细线分隔），
   但行尾是显式按钮而非图标，因为这里的动作不可逆性更高。 */
.sessions-recycle {
  display: flex;
  flex-direction: column;
  margin: 0;
  padding: 0;
  list-style: none;
}

.sessions-recycle__row {
  align-items: center;
  display: flex;
  gap: var(--sp-3);
  min-height: 44px;
  padding: 4px var(--sp-2) 4px var(--sp-4);
  border-bottom: 1px solid color-mix(in srgb, var(--border) 50%, transparent);
}

.sessions-recycle__row:last-child {
  border-bottom: none;
}

.sessions-recycle__main {
  align-items: center;
  display: flex;
  flex: 1 1 auto;
  gap: var(--sp-2);
  min-width: 0;
}

.sessions-recycle__body {
  display: flex;
  flex-direction: column;
  min-width: 0;
}

.sessions-recycle__title {
  color: var(--text);
  font-size: var(--fs-sm);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.sessions-recycle__meta {
  color: var(--text-muted);
  font-size: var(--fs-xs);
}

/* 分组开关与筛选 chip 同高同形，避免在筛选栏里出现第三个视觉体系。 */
.sessions-group-toggle {
  flex-shrink: 0;
  margin-left: auto;
  min-height: 32px;
  padding-inline: var(--sp-3);
  white-space: nowrap;
}

.sessions-refresh {
  border-radius: var(--radius-control);
  color: var(--text-muted);
  height: 36px;
  padding: 0;
  width: 36px;
}

.sessions-refresh:hover:not(:disabled) {
  background: var(--bg-surface-2);
  color: var(--text);
}

.hub-list {
  display: flex;
  flex-direction: column;
  gap: var(--sp-3);
}

.hub-state {
  min-height: 240px;
}

/* 骨架行与真实 .hub-row__main 对齐：44px 高、同样的左起内边距与列间距。
   这样「加载中 → 有数据」只换内容，不换版式。 */
.hub-skeleton {
  display: block;
  min-height: 0;
}

.hub-skeleton__hint {
  position: absolute;
  width: 1px;
  height: 1px;
  margin: -1px;
  padding: 0;
  overflow: hidden;
  clip-path: inset(50%);
  white-space: nowrap;
  border: 0;
}

/* 与真实 .hub-ledger 同一套扁平语言：没有外层卡片，只有细线行分隔，
   所以「加载中 → 有数据」时不会凭空出现一个卡片轮廓。 */
.hub-skeleton__list {
  display: flex;
  flex-direction: column;
  margin: 0;
  padding: 0;
  list-style: none;
  background: transparent;
  border: 0;
  border-radius: 0;
  overflow: visible;
}

.hub-skeleton__row {
  align-items: center;
  display: flex;
  gap: var(--sp-2);
  min-height: 44px;
  padding: 4px var(--sp-2) 4px var(--sp-4);
  border-bottom: 1px solid color-mix(in srgb, var(--border) 50%, transparent);
}

.hub-skeleton__row:last-child {
  border-bottom: none;
}

.hub-skeleton__dot,
.hub-skeleton__icon,
.hub-skeleton__bar,
.hub-skeleton__chip {
  background: color-mix(in srgb, var(--text) 8%, transparent);
  border-radius: var(--radius-pill);
  animation: hub-skeleton-pulse var(--dur-pulse) var(--ease-standard) infinite;
}

.hub-skeleton__dot {
  flex: 0 0 auto;
  width: 6px;
  height: 6px;
}

.hub-skeleton__icon {
  flex: 0 0 auto;
  width: 16px;
  height: 16px;
  border-radius: var(--radius-control);
}

.hub-skeleton__body {
  display: flex;
  flex: 1 1 auto;
  flex-direction: column;
  gap: var(--sp-2);
  min-width: 0;
}

/* 两条占位条宽度不一致：等宽会读成「表格线」而不是「一段标题 + 一行说明」。 */
.hub-skeleton__bar {
  height: 10px;
}

.hub-skeleton__bar--title {
  width: 38%;
  min-width: 6rem;
}

.hub-skeleton__bar--sub {
  width: 22%;
  min-width: 4rem;
  height: 8px;
}

.hub-skeleton__chip {
  flex: 0 0 auto;
  width: 4.5rem;
  height: 20px;
  border-radius: var(--radius-pill);
}

@keyframes hub-skeleton-pulse {
  0%,
  100% {
    opacity: 0.55;
  }
  50% {
    opacity: 1;
  }
}

@media (prefers-reduced-motion: reduce) {
  .hub-skeleton__dot,
  .hub-skeleton__icon,
  .hub-skeleton__bar,
  .hub-skeleton__chip {
    animation: none;
  }
}

.hub-state--empty {
  align-items: flex-start;
  display: grid;
  gap: var(--sp-3);
  grid-template-columns: 24px minmax(0, 1fr);
  justify-content: stretch;
  min-height: 0;
  padding: 40px 4px 32px;
  text-align: left;
}

.hub-state--empty .control-empty__icon {
  margin: 1px 0 0;
}

.hub-state__copy {
  display: grid;
  gap: 5px;
}

.hub-state--empty .control-empty__hint {
  margin: 0;
  max-width: 52ch;
}

.sessions-topnav__bar {
  align-items: center;
  border-bottom: 1px solid var(--border);
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-3);
  justify-content: space-between;
  padding-bottom: var(--sp-3);
}

.sessions-topnav__count {
  color: var(--text-dim);
  font-variant-numeric: tabular-nums;
  font-weight: 500;
  margin-left: 6px;
}

.hub-filter.is-active .sessions-topnav__count {
  color: var(--text-muted);
}

.hub-filter:focus-visible {
  box-shadow: var(--focus-ring);
  outline: none;
}

.hub-search {
  align-items: center;
  background: var(--bg-elevated);
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  display: flex;
  gap: var(--sp-2);
  /* 固定 32px 与筛选条/分组切换同基线；min-height 会被行内 stretch 拉回 40px。 */
  height: 32px;
  min-width: 200px;
  padding: 0 var(--sp-3);
}

.hub-search__icon {
  color: var(--text-dim);
  display: inline-flex;
  flex-shrink: 0;
}

.hub-search__input {
  background: transparent;
  border: none;
  color: var(--text);
  font-size: var(--fs-sm);
  min-height: 30px;
  outline: none;
  padding: 0;
  width: 100%;
}

.hub-search__input::placeholder {
  color: var(--text-dim);
}


@media (max-width: 767.98px) {
  .sessions-stage {
    padding-bottom: var(--sp-6);
  }

  .sessions-topnav__bar {
    align-items: stretch;
    flex-direction: column;
  }

  /* 390 实测：5 个筛选 chip 单行放不下，第 4 个被裁一半且没有滚动提示。
     3 列网格排成 3+2，比 flex 换行后的"最后一行孤零零一个"更整齐。 */
  .hub-filters {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    width: 100%;
  }

  .hub-filter.control-segmented__btn {
    justify-content: center;
  }

  .hub-search {
    min-width: 0;
    width: 100%;
  }

  .hub-state--empty {
    padding-block: var(--sp-6);
  }
}
</style>
