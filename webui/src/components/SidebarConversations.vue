<script lang="ts">
import type { SidebarSection, SidebarSectionFamily, SidebarSectionRow } from '@/composables/useSessions'

export type { SidebarSection, SidebarSectionFamily, SidebarSectionRow } from '@/composables/useSessions'

/** Legacy family id kept for the agent-initial filter callers. */
export type SidebarFamilyId = SidebarSectionFamily

/**
 * A rendered sidebar row: the pure `SidebarSectionRow` produced by
 * `arrangeSidebarSections`, with `agentName` resolved by App.vue (the composable
 * leaves it empty so the display-name lookup stays in one place).
 */
export type SidebarConversationItem = SidebarSectionRow

const COLLAPSE_STORAGE_KEY = 'Marguerite-sidebar-sections'

export function readSidebarCollapsedState(): Record<string, boolean> {
  try {
    const raw = localStorage.getItem(COLLAPSE_STORAGE_KEY)
    if (!raw) return {}
    const parsed = JSON.parse(raw)
    return parsed && typeof parsed === 'object' ? parsed as Record<string, boolean> : {}
  } catch {
    return {}
  }
}

function writeSidebarCollapsedState(state: Record<string, boolean>) {
  try {
    localStorage.setItem(COLLAPSE_STORAGE_KEY, JSON.stringify(state))
  } catch {
    // Storage can be unavailable in restricted browser contexts.
  }
}

export { COLLAPSE_STORAGE_KEY, writeSidebarCollapsedState }
export type { SidebarSection as SidebarSectionType }
</script>

<script setup lang="ts">
import { computed, nextTick, ref, watch, type ComponentPublicInstance } from 'vue'
import { useI18n } from 'vue-i18n'
import type { SessionTaskAttention } from '@/composables/useSessionTaskAttention'
import Icon from './Icon.vue'
import { useConfirm } from '@/composables/useConfirm'
import { useDocumentEvent } from '@/composables/useDocumentEvent'
import { shouldShowAgentFilterBadge } from '@/utils/sidebarConversations'
import { sessionListTime } from '@/utils/messageTime'
import { formatPathForDisplay, pathBasename } from '@/utils/displayPath'

const props = withDefaults(defineProps<{
  sections: SidebarSection[]
  error: boolean
  loading: boolean
  currentKey: string
  contractDebugEnabled: boolean
  /** Command-palette chord, shown in the search button's tooltip. */
  searchHint: string
  canManageProjects?: boolean
  canCreateProjects?: boolean
}>(), {
  canManageProjects: false,
  canCreateProjects: false,
})

const emit = defineEmits<{
  (e: 'select', key: string): void
  (e: 'refresh'): void
  (e: 'rename', payload: { key: string; title: string }): void
  (e: 'reset', key: string): void
  (e: 'archive', key: string): void
  (e: 'delete', key: string): void
  (e: 'bulk-delete', keys: string[]): void
  (e: 'reorder', payload: { draggedKey: string; targetKey: string; position: 'before' | 'after' }): void
  (e: 'session-pin', payload: { key: string; pinned: boolean }): void
  (e: 'new-chat'): void
  (e: 'new-project'): void
  (e: 'new-project-task', workspaceId: string): void
  (e: 'project-pin', payload: { workspaceId: string; pinned: boolean }): void
  (e: 'project-edit', workspaceId: string): void
  (e: 'project-delete-history', workspaceId: string): void
  (e: 'project-remove', workspaceId: string): void
  (e: 'search'): void
}>()

const { confirm } = useConfirm()
const { t, te } = useI18n()

const TASK_ATTENTION_LABEL_KEYS: Record<Exclude<SessionTaskAttention, 'none'>, string> = {
  running: 'shared.sidebar.taskRunning',
  completed: 'shared.sidebar.taskCompletedUnread',
  failed: 'shared.sidebar.taskUnfinishedUnread',
}

function taskAttentionLabel(attention: SessionTaskAttention | undefined): string {
  if (!attention || attention === 'none') return ''
  const key = TASK_ATTENTION_LABEL_KEYS[attention]
  return key ? t(key) : ''
}

/**
 * A1：recents 折叠阈值。真机实测（R65）单个「项目/最近」区会平铺 ~100 条会话，
 * 既找不到最近的，也看不出新旧。这里把 Chats 族**默认只渲染最近这么多条**，
 * 其余收在「显示更多」之后（点开即展开、可再收起）。计数与分组都在 `arrangeSidebarSections`
 * 里，这里只裁剪**渲染**，不改会话契约、不动排序。
 */
const RECENTS_PAGE_SIZE = 25
const recentsExpanded = ref(false)

function formatIdleTitle(ts: number | undefined): string {
  if (!ts) return ''
  return new Date(Number(ts)).toLocaleString()
}

/** 极短标题（≤ 8 字符）无法自我区分；两个会话同名则更是无法分辨。 */
const AMBIGUOUS_TITLE_MAX = 8

/**
 * A8：真实区分信息。最近会话里出现两条都叫「hi」时，光看模糊的「刚刚 / N 分钟前」
 * 无法分辨；这里对**极短或重名**的会话补出**真实**的更新时间（HH:MM）。绝不凭空
 * 编造标题——只把既有事实（时间）显式化，并在 `title` 兜底提示里带上完整首句。
 */
const sessionTitleCounts = computed(() => {
  const counts = new Map<string, number>()
  for (const section of props.sections) {
    for (const row of section.rows) {
      if (row.rowKind !== 'session') continue
      const title = row.title.trim()
      counts.set(title, (counts.get(title) ?? 0) + 1)
    }
  }
  return counts
})

function needsDistinctMeta(row: SidebarConversationItem): boolean {
  if (row.rowKind !== 'session') return false
  const title = row.title.trim()
  if (!title) return true
  if ([...title].length <= AMBIGUOUS_TITLE_MAX) return true
  return (sessionTitleCounts.value.get(title) ?? 0) > 1
}

/**
 * 会话行时间统一规则（2026-11-02）：
 *   · 今天 → HH:MM
 *   · 7 天内 → 相对时长
 *   · 更早 → 日期
 *
 * 以前同一屏混着「20:13 / 20 分钟前 / 2026/10/27」三套：短标题走裸时刻、
 * 长标题走闲置时长、跨天走日期。现在无论标题长短、无论是否重名，都只走
 * `sessionListTime` 这一把尺子，横向比较新旧不再靠猜。
 */
function rowClock(ts: number | undefined, now = Date.now()): string {
  if (!ts) return ''
  const d = new Date(Number(ts))
  if (Number.isNaN(d.getTime())) return ''
  return sessionListTime(ts, now)
}

/**
 * 闲置锚点：优先用服务端算好的 `idleSeconds` 反推「最后活跃时刻」；
 * 旧网关没下发时回退 `updatedAt`（诚实降级，不伪造）。
 */
function idleAnchorMs(row: SidebarConversationItem): number | undefined {
  if (row.idleSeconds != null && Number.isFinite(row.idleSeconds) && row.idleSeconds >= 0) {
    return Date.now() - row.idleSeconds * 1000
  }
  return row.updatedAt
}

/**
 * 行内 meta：统一走 `rowClock`（今天 HH:MM / 7 天内相对 / 更早日期）。
 * 锚点优先服务端 `idleSeconds`（按最后一条消息时间算）；旧网关省略时回退
 * `updatedAt`，绝不把「排序用的更新时间」伪装成「闲置时长」。
 */
function rowMetaLabel(row: SidebarConversationItem): string {
  const anchor = idleAnchorMs(row) ?? row.updatedAt
  return anchor ? rowClock(anchor) : ''
}

/** 悬停/读屏兜底：完整标题；极短/重名时附带同一把尺子的时间，避免两条同名无从区分。 */
function rowTitleHint(row: SidebarConversationItem): string {
  if (!needsDistinctMeta(row)) return row.title
  const clock = rowClock(row.updatedAt)
  return clock ? `${row.title} · ${clock}` : row.title
}

/* ── Agent filter (lives within the Chats section) ─────────────────── */

const agentFilter = ref('')

function toggleAgentFilter(agentId: string) {
  agentFilter.value = agentFilter.value === agentId ? '' : agentId
}

function clearAgentFilter() {
  agentFilter.value = ''
}

const agentFilterName = computed(() => {
  if (!agentFilter.value) return ''
  for (const section of props.sections) {
    const match = section.rows.find(row => row.effectiveAgentId === agentFilter.value)
    if (match) return match.agentName || agentFilter.value
  }
  return agentFilter.value
})

function agentInitial(name: string): string {
  return name.trim().charAt(0).toUpperCase() || '?'
}

function isWorkspaceRow(row: SidebarConversationItem): boolean {
  return row.rowKind === 'workspace'
}

function filterChatRowsByAgent(rows: SidebarConversationItem[], agentId: string): SidebarConversationItem[] {
  const result: SidebarConversationItem[] = []
  let pendingWorkspace: SidebarConversationItem | null = null
  let pendingWorkspaceHasMatch = false

  const flushPendingWorkspace = () => {
    if (pendingWorkspace && pendingWorkspaceHasMatch) result.push(pendingWorkspace)
    pendingWorkspace = null
    pendingWorkspaceHasMatch = false
  }

  for (const row of rows) {
    if (isWorkspaceRow(row)) {
      flushPendingWorkspace()
      pendingWorkspace = row
      continue
    }
    if (row.effectiveAgentId !== agentId) continue
    if (pendingWorkspace && !pendingWorkspaceHasMatch) {
      result.push(pendingWorkspace)
      pendingWorkspaceHasMatch = true
    }
    result.push(row)
  }
  flushPendingWorkspace()
  return result
}

/* ── Collapsible sections ──────────────────────────────────────────── */

// Persisted collapse state, keyed by family. A family is open unless an
// explicit `true` (collapsed) flag was stored for it; Chats opens by default.
const collapsed = ref<Record<string, boolean>>(readSidebarCollapsedState())

function isCollapsed(family: SidebarFamilyId): boolean {
  return collapsed.value[family] === true
}

function toggleSection(family: SidebarFamilyId) {
  const next = { ...collapsed.value, [family]: !isCollapsed(family) }
  collapsed.value = next
  writeSidebarCollapsedState(next)
}

function projectCollapseKey(workspaceId: string): string {
  return `project:${workspaceId}`
}

function isProjectCollapsed(row: SidebarConversationItem): boolean {
  return Boolean(row.workspaceId && collapsed.value[projectCollapseKey(row.workspaceId)] === true)
}

function toggleProject(row: SidebarConversationItem) {
  if (!row.workspaceId) return
  const key = projectCollapseKey(row.workspaceId)
  const next = { ...collapsed.value, [key]: !isProjectCollapsed(row) }
  collapsed.value = next
  writeSidebarCollapsedState(next)
}

function startProjectTask(row: SidebarConversationItem) {
  if (!row.workspaceId || row.workspaceAvailable === false) return
  const key = projectCollapseKey(row.workspaceId)
  const next = { ...collapsed.value, [key]: false }
  collapsed.value = next
  writeSidebarCollapsedState(next)
  emit('new-project-task', row.workspaceId)
}

function filterCollapsedProjectRows(rows: SidebarConversationItem[]): SidebarConversationItem[] {
  const hiddenProjects = new Set<string>()
  const result: SidebarConversationItem[] = []
  for (const row of rows) {
    if (row.rowKind === 'workspace') {
      if (row.workspaceId && isProjectCollapsed(row)) hiddenProjects.add(row.workspaceId)
      result.push(row)
      continue
    }
    if (row.workspaceId && hiddenProjects.has(row.workspaceId)) continue
    result.push(row)
  }
  return result
}

// Sections with at least one row, honoring the agent filter inside Chats.
const filteredSections = computed(() => {
  return props.sections
    .map(section => {
      const filteredRows = section.family === 'chats' && agentFilter.value
        ? filterChatRowsByAgent(section.rows, agentFilter.value)
        : section.rows
      return {
        ...section,
        rows: filterCollapsedProjectRows(filteredRows)
          .filter(row => row.rowKind !== 'workspace-empty'),
      }
    })
    .filter(section => section.rows.length > 0)
})

// A1：默认把 Chats 族的会话行折叠到最近 RECENTS_PAGE_SIZE 条（保留项目头与其
// 直接子行），其余交给「显示更多」按钮 —— 避免 ~100 条平铺。展开状态只活在组件内。
const visibleSections = computed(() => {
  if (recentsExpanded.value) return filteredSections.value
  let remaining = RECENTS_PAGE_SIZE
  return filteredSections.value.map(section => {
    if (section.family !== 'chats') return section
    const kept: SidebarSectionRow[] = []
    for (const row of section.rows) {
      if (row.rowKind === 'session') {
        if (remaining <= 0) continue
        remaining -= 1
      }
      kept.push(row)
    }
    return { ...section, rows: kept }
  })
})

/** 被折叠起来的会话行数（0 表示无可展开内容）。 */
const collapsedRecentsCount = computed(() => {
  if (recentsExpanded.value) return 0
  const chats = filteredSections.value.find(section => section.family === 'chats')
  if (!chats) return 0
  const total = chats.rows.filter(row => row.rowKind === 'session').length
  return Math.max(0, total - RECENTS_PAGE_SIZE)
})

const visibleProjectCount = computed(() =>
  visibleSections.value.reduce(
    (sum, section) => sum + section.rows.filter(row => row.rowKind === 'workspace').length,
    0,
  ),
)

/**
 * `arrangeSidebarSections` emits project rows as a small ordered ledger:
 * a workspace header followed by its task rows. Track those task keys without
 * treating every session cwd as a project — ordinary tasks can still carry a
 * workspace path even when they are not bound to a persisted project.
 */
const projectRowKeys = computed(() => {
  const keys = new Set<string>()
  const chats = props.sections.find(section => section.family === 'chats')
  let project: SidebarConversationItem | null = null

  for (const row of chats?.rows || []) {
    if (row.rowKind === 'workspace') {
      project = row
      keys.add(row.key)
      continue
    }
    if (row.rowKind === 'workspace-empty') {
      if (project) keys.add(row.key)
      continue
    }
    const belongsToProject = Boolean(
      project
      && (
        project.workspaceId
          ? row.workspaceId === project.workspaceId
          : Boolean(project.workspace && row.workspace === project.workspace)
      ),
    )
    if (belongsToProject) keys.add(row.key)
    else project = null
  }
  return keys
})

const firstRecentRowKey = computed(() => {
  for (const section of visibleSections.value) {
    const row = section.rows.find(item =>
      item.rowKind === 'session' && !projectRowKeys.value.has(item.key),
    )
    if (row) return row.key
  }
  return ''
})

const hasVisibleRecentRows = computed(() =>
  visibleSections.value.some(section =>
    section.rows.some(row =>
      row.rowKind === 'session' && !projectRowKeys.value.has(row.key),
    ),
  ),
)

// Total rendered rows: drives the onboarding empty-state and the filter's
// "No matches" message separately from a true first-run empty list.
const totalRows = computed(() =>
  props.sections.reduce(
    (sum, section) => sum + section.rows.filter(row => row.rowKind === 'session').length,
    0,
  ),
)

const hasFilterMatches = computed(() =>
  visibleSections.value.some(section => section.rows.some(row => !isWorkspaceRow(row))),
)

/* ── Date grouping (Ekko-style checklist) ─────────────────────────── */

type DateBucket = 'today' | 'yesterday' | 'week' | 'earlier'

/**
 * 分组头文案优先复用既有 key：
 *   · 今天 / 昨天 → 聊天日分隔符 `chat.daySep.*`（六语齐全）；
 *   · 过去 7 天 → 内容检索的时间档 `contentSearch.last7d`（"近 7 天"，六语齐全）；
 *   · 更早 → `shared.sidebar.groupEarlier`（待主代理落盘六语；`te()` 兜底成
 *     英文 "Earlier"，绝不让分组头渲染成裸 key 路径）。
 */
const DATE_GROUP_KEYS: Record<DateBucket, string> = {
  today: 'chat.daySep.today',
  yesterday: 'chat.daySep.yesterday',
  week: 'contentSearch.last7d',
  earlier: 'shared.sidebar.groupEarlier',
}

const DATE_GROUP_FALLBACK: Record<DateBucket, string> = {
  today: 'Today',
  yesterday: 'Yesterday',
  week: 'Last 7 days',
  earlier: 'Earlier',
}

function startOfDayMs(ms: number): number {
  const d = new Date(ms)
  d.setHours(0, 0, 0, 0)
  return d.getTime()
}

/**
 * 落到四个**自然日**桶之一（今天 / 昨天 / 过去 7 天 / 更早）。用自然日而不是
 * 24 小时滚动窗口：昨天 23:00 的会话不满 24 小时，但绝不能落进「今天」。
 * Math.round 消化 DST 造成的 ±1 小时日长抖动；未来时钟偏差按今天处理。
 */
function dateBucketOf(ts: number | null | undefined, now = Date.now()): DateBucket {
  if (ts == null || !Number.isFinite(ts)) return 'earlier'
  const dayDiff = Math.round((startOfDayMs(now) - startOfDayMs(Number(ts))) / 86_400_000)
  if (dayDiff <= 0) return 'today'
  if (dayDiff === 1) return 'yesterday'
  if (dayDiff < 7) return 'week'
  return 'earlier'
}

function dateBucketOfRow(row: SidebarConversationItem): DateBucket {
  // 与行尾时间同一把锚（最后活跃时刻），分组头与行尾读数永不互相矛盾。
  return dateBucketOf(idleAnchorMs(row) ?? row.updatedAt)
}

/**
 * 只有 recents 区的顶层会话行参与日期分组：项目任务行（depth > 0 或属于
 * workspace 账本）继续归项目头管，空项目占位也不是会话。
 */
function isDateGroupable(row: SidebarConversationItem): boolean {
  return row.rowKind === 'session'
    && row.depth === 0
    && !projectRowKeys.value.has(row.key)
}

/** row.key → 应渲染在该行**上方**的日期分组头（桶变化时才记一次）。 */
const dateGroupAbove = computed(() => {
  const map = new Map<string, DateBucket>()
  for (const section of visibleSections.value) {
    let lastBucket: DateBucket | null = null
    for (const row of section.rows) {
      if (!isDateGroupable(row)) continue
      const bucket = dateBucketOfRow(row)
      if (bucket !== lastBucket) map.set(row.key, bucket)
      lastBucket = bucket
    }
  }
  return map
})

function dateGroupAboveRow(rowKey: string): DateBucket | undefined {
  return dateGroupAbove.value.get(rowKey)
}

function dateGroupLabel(bucket: DateBucket): string {
  const key = DATE_GROUP_KEYS[bucket]
  return te(key) ? t(key) : DATE_GROUP_FALLBACK[bucket]
}

/* ── Session drag ordering ────────────────────────────────────────── */

const draggedRowKey = ref('')
const draggedRowScope = ref('')
const dropTargetKey = ref('')
const dropPosition = ref<'before' | 'after'>('before')
const pointerDrag = ref<{
  key: string
  scope: string
  startX: number
  startY: number
  active: boolean
} | null>(null)
const suppressSelectKey = ref('')

function reorderScope(row: SidebarConversationItem): string {
  const pinGroup = row.pinned ? 'pinned' : 'regular'
  if (!projectRowKeys.value.has(row.key)) return `recents:${pinGroup}`
  return `project:${row.workspaceId || row.workspace || ''}:${pinGroup}`
}

function canDragRow(row: SidebarConversationItem): boolean {
  return row.rowKind === 'session'
    && row.sessionKind === 'chat'
    && !row.provisional
    && !selectionMode.value
    && !agentFilter.value
    && renamingKey.value !== row.key
}

function clearRowDrag() {
  draggedRowKey.value = ''
  draggedRowScope.value = ''
  dropTargetKey.value = ''
  pointerDrag.value = null
}

function findSessionRow(key: string): SidebarConversationItem | undefined {
  for (const section of props.sections) {
    const row = section.rows.find(candidate => candidate.key === key)
    if (row) return row
  }
  return undefined
}

function onRowPointerDown(row: SidebarConversationItem, event: PointerEvent) {
  if (event.button !== 0 || !canDragRow(row)) return
  const target = event.target
  if (target instanceof Element && target.closest('.sidebar-row-menu-wrap, input, .sidebar-agent-badge')) return
  pointerDrag.value = {
    key: row.key,
    scope: reorderScope(row),
    startX: event.clientX,
    startY: event.clientY,
    active: false,
  }
}

useDocumentEvent('pointermove', (event) => {
  const drag = pointerDrag.value
  if (!drag) return
  if (!drag.active) {
    if (Math.hypot(event.clientX - drag.startX, event.clientY - drag.startY) < 6) return
    drag.active = true
    draggedRowKey.value = drag.key
    draggedRowScope.value = drag.scope
  }
  event.preventDefault()
  const target = document.elementFromPoint(event.clientX, event.clientY)
    ?.closest<HTMLElement>('.sidebar-history-row[data-session-key]')
  const targetKey = target?.dataset.sessionKey || ''
  const row = findSessionRow(targetKey)
  if (!target || !row || row.key === drag.key || !canDragRow(row) || reorderScope(row) !== drag.scope) {
    dropTargetKey.value = ''
    return
  }
  const rect = target.getBoundingClientRect()
  dropTargetKey.value = row.key
  dropPosition.value = event.clientY < rect.top + rect.height / 2 ? 'before' : 'after'
}, { passive: false })

useDocumentEvent('pointerup', () => {
  const drag = pointerDrag.value
  if (!drag) return
  if (drag.active) {
    suppressSelectKey.value = drag.key
    if (dropTargetKey.value) {
      emit('reorder', {
        draggedKey: drag.key,
        targetKey: dropTargetKey.value,
        position: dropPosition.value,
      })
    }
  }
  clearRowDrag()
})

useDocumentEvent('pointercancel', clearRowDrag)

/* ── Bulk selection ───────────────────────────────────────────────── */

const selectedKeys = ref<Set<string>>(new Set())
const selectionMode = ref(false)

const visibleSelectableRows = computed(() =>
  visibleSections.value.flatMap(section =>
    isCollapsed(section.family)
      ? []
      : section.rows.filter(row => row.rowKind === 'session' && !row.provisional),
  ),
)

const visibleSelectableKeySet = computed(() =>
  new Set(visibleSelectableRows.value.map(row => row.key)),
)

const selectedCount = computed(() => selectedKeys.value.size)
const visibleSelectableCount = computed(() => visibleSelectableRows.value.length)

const allVisibleSelected = computed(() =>
  visibleSelectableCount.value > 0
  && visibleSelectableRows.value.every(row => selectedKeys.value.has(row.key)),
)

watch(visibleSelectableKeySet, (keys) => {
  const next = new Set([...selectedKeys.value].filter(key => keys.has(key)))
  if (next.size !== selectedKeys.value.size) selectedKeys.value = next
})

function isRowSelected(key: string): boolean {
  return selectedKeys.value.has(key)
}

function setRowSelected(key: string, checked: boolean) {
  const next = new Set(selectedKeys.value)
  if (checked) next.add(key)
  else next.delete(key)
  selectedKeys.value = next
}

function toggleVisibleSelection() {
  const checked = !allVisibleSelected.value
  const next = new Set(selectedKeys.value)
  for (const row of visibleSelectableRows.value) {
    if (checked) next.add(row.key)
    else next.delete(row.key)
  }
  selectedKeys.value = next
}

function clearSelection() {
  selectedKeys.value = new Set()
}

function exitSelectionMode() {
  selectionMode.value = false
  clearSelection()
}

function toggleSelectionMode() {
  if (selectionMode.value) {
    exitSelectionMode()
    return
  }
  selectionMode.value = true
}

useDocumentEvent('keydown', (event) => {
  if (event.key !== 'Escape' || !selectionMode.value) return
  event.preventDefault()
  exitSelectionMode()
})

async function requestBulkDelete() {
  closeMenu()
  const keys = [...selectedKeys.value].filter(key => visibleSelectableKeySet.value.has(key))
  if (keys.length === 0) return
  const ok = await confirm({
    title: t('shared.sidebar.bulkDeleteTitle'),
    body: t('shared.sidebar.bulkDeleteBody', { count: keys.length }),
    primaryLabel: t('shared.sidebar.bulkDeleteConfirm'),
  })
  if (!ok) return
  clearSelection()
  selectionMode.value = false
  emit('bulk-delete', keys)
}

/* ── Per-row ⋯ menu + inline rename ────────────────────────────────── */

const openMenuKey = ref('')
// The ⋯ trigger that opened the active menu, captured so Escape can return
// focus to it. A function-ref on the single open .sidebar-row-menu scopes the
// roving-focus queries (only one menu renders at a time).
const menuTriggerEl = ref<HTMLElement | null>(null)
const openMenuEl = ref<HTMLElement | null>(null)
function setOpenMenu(el: Element | ComponentPublicInstance | null) {
  openMenuEl.value = el instanceof HTMLElement ? el : null
}
// Fixed-position style for the teleported menu, computed from the trigger rect
// on open so the menu escapes the Recents scroll-clip.
const menuStyle = ref<Record<string, string>>({})
const renamingKey = ref('')
const renameDraft = ref('')
// A function ref captures the single active rename input. A string ref inside
// the v-for would collect into an array even though only one input renders, so
// the explicit callback keeps a direct element handle for focus/select.
const renameInputEl = ref<HTMLInputElement | null>(null)
function setRenameInput(el: Element | ComponentPublicInstance | null) {
  renameInputEl.value = el instanceof HTMLInputElement ? el : null
}
// Guards the blur-saves behavior so an Enter/Esc keystroke does not also fire a
// duplicate save through the input's blur handler.
let renameCommitting = false

function toggleMenu(key: string, event?: Event) {
  if (openMenuKey.value === key) {
    closeMenu()
    return
  }
  openMenuKey.value = key
  const trigger = event?.currentTarget
  menuTriggerEl.value = trigger instanceof HTMLElement ? trigger : null
  // The menu is teleported to <body>; anchor it to the trigger, flipping upward
  // near the viewport bottom so the Delete item is never clipped off-screen.
  if (menuTriggerEl.value) {
    const r = menuTriggerEl.value.getBoundingClientRect()
    const openUp = r.bottom + 220 > window.innerHeight
    const isProjectMenu = Boolean(
      menuTriggerEl.value.closest('.sidebar-history-row--workspace'),
    )
    const openProjectMenuRight = isProjectMenu && r.right + 160 < window.innerWidth
    menuStyle.value = {
      position: 'fixed',
      left: `${openProjectMenuRight ? r.right + 6 : r.right}px`,
      top: `${openUp ? r.top : r.bottom + 4}px`,
      transform: openProjectMenuRight
        ? (openUp ? 'translateY(-100%)' : 'none')
        : (openUp ? 'translate(-100%, -100%)' : 'translateX(-100%)'),
    }
  }
  // Move focus into the menu so keyboard users land on an actionable item.
  nextTick(() => {
    const items = openMenuEl.value?.querySelectorAll<HTMLElement>('.sidebar-row-menu__item')
    items?.[0]?.focus()
  })
}

function closeMenu() {
  openMenuKey.value = ''
  openMenuEl.value = null
  menuTriggerEl.value = null
}

// Escape closes and returns focus to the row's ⋯ trigger; arrows rove between
// the menu items, wrapping at the ends.
function onMenuKeydown(e: KeyboardEvent) {
  if (e.key === 'Escape') {
    e.preventDefault()
    // The menu is teleported to <body>; on mobile its Escape bubbles to App's
    // document handler, which would also dismiss the sidebar drawer and blur the
    // trigger we are about to restore. Consume it here so one Escape only closes
    // the menu.
    e.stopPropagation()
    const trigger = menuTriggerEl.value
    closeMenu()
    nextTick(() => trigger?.focus())
    return
  }
  if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp' && e.key !== 'Home' && e.key !== 'End') return
  const items = Array.from(
    openMenuEl.value?.querySelectorAll<HTMLElement>('.sidebar-row-menu__item') ?? [],
  )
  if (!items.length) return
  e.preventDefault()
  if (e.key === 'Home') {
    items[0]?.focus()
    return
  }
  if (e.key === 'End') {
    items[items.length - 1]?.focus()
    return
  }
  const current = items.indexOf(document.activeElement as HTMLElement)
  const delta = e.key === 'ArrowDown' ? 1 : -1
  const next = (current + delta + items.length) % items.length
  items[next]?.focus()
}

useDocumentEvent('click', (e) => {
  if (!openMenuKey.value) return
  if (e.target instanceof Node) {
    const host = (e.target as Element).closest?.('.sidebar-row-menu-wrap, .sidebar-row-menu')
    if (host) return
  }
  closeMenu()
})

function startRename(row: SidebarConversationItem) {
  closeMenu()
  renamingKey.value = row.key
  renameDraft.value = row.title
  renameCommitting = false
  nextTick(() => {
    renameInputEl.value?.focus()
    renameInputEl.value?.select()
  })
}

function commitRename() {
  if (renameCommitting) return
  const key = renamingKey.value
  if (!key) return
  renameCommitting = true
  const title = renameDraft.value.trim()
  const original = props.sections
    .flatMap(section => section.rows)
    .find(row => row.key === key)?.title || ''
  renamingKey.value = ''
  renameDraft.value = ''
  if (title && title !== original) emit('rename', { key, title })
}

function cancelRename() {
  renameCommitting = true
  renamingKey.value = ''
  renameDraft.value = ''
}

function onRenameBlur() {
  // Enter/Esc already settled this row; only a genuine focus-loss commits.
  if (renameCommitting) return
  commitRename()
}

async function requestDelete(row: SidebarConversationItem) {
  closeMenu()
  const ok = await confirm({
    title: t('shared.sidebar.deleteSessionTitle'),
    body: t('shared.sidebar.deleteSessionBody', { title: row.title }),
    primaryLabel: t('shared.sidebar.deleteSessionConfirm'),
  })
  if (!ok) return
  emit('delete', row.key)
}

// 清空的确认弹窗在 App.vue：文案要写「删除 N 条消息」，而消息数只在那边
// 的会话列表里。这里只负责关菜单并把意图交上去。
function requestReset(row: SidebarConversationItem) {
  closeMenu()
  emit('reset', row.key)
}

// 归档：低风险动作不弹确认（确认与 toast 都在 App.vue）。归档不是删除 ——
// 会话仍在任务记录页「已归档」分区可见、可恢复。
function requestArchive(row: SidebarConversationItem) {
  closeMenu()
  emit('archive', row.key)
}

function emitProjectPin(row: SidebarConversationItem) {
  closeMenu()
  if (!row.workspaceId) return
  emit('project-pin', {
    workspaceId: row.workspaceId,
    pinned: !row.workspacePinned,
  })
}

function emitProjectEdit(row: SidebarConversationItem) {
  closeMenu()
  if (row.workspaceId) emit('project-edit', row.workspaceId)
}

async function requestProjectHistoryDelete(row: SidebarConversationItem) {
  closeMenu()
  if (!row.workspaceId) return
  const ok = await confirm({
    title: t('workspaces.deleteHistoryTitle'),
    body: t('workspaces.deleteHistoryBody', {
      count: row.workspaceTaskCount ?? 0,
      name: row.title,
    }),
    primaryLabel: t('workspaces.deleteHistoryConfirm'),
    primaryClass: 'btn--danger',
  })
  if (ok) emit('project-delete-history', row.workspaceId)
}

function emitProjectRemove(row: SidebarConversationItem) {
  closeMenu()
  if (row.workspaceId) emit('project-remove', row.workspaceId)
}

function emitSessionPin(row: SidebarConversationItem) {
  closeMenu()
  if (row.rowKind === 'session') emit('session-pin', { key: row.key, pinned: !row.pinned })
}

function onSelectRow(row: SidebarConversationItem) {
  if (row.rowKind !== 'session') return
  if (suppressSelectKey.value === row.key) {
    suppressSelectKey.value = ''
    return
  }
  if (row.provisional) return
  if (renamingKey.value === row.key) return
  if (selectionMode.value) {
    setRowSelected(row.key, !isRowSelected(row.key))
    return
  }
  emit('select', row.key)
}
</script>

<template>
  <div
    v-if="error || totalRows > 0 || visibleProjectCount > 0 || props.canManageProjects"
    class="sidebar-section sidebar-history"
    :class="{
      'is-selecting': selectionMode,
      'has-projects': visibleProjectCount > 0,
    }"
    :aria-label="t('shared.sidebar.recentConversations')"
  >
    <div class="sidebar-recents-header">
      <span class="sidebar-recents-eyebrow">
        {{
          selectionMode
            ? selectedCount > 0
              ? t('shared.sidebar.selectedCountLabel', { count: selectedCount })
              : t('shared.sidebar.selectionModeLabel')
            : props.canManageProjects
              ? t('workspaces.projects')
              : t('shared.sidebar.recents')
        }}
      </span>
      <span
        v-if="!selectionMode && visibleProjectCount === 0 && totalRows > 0"
        class="sidebar-recents-count"
      >{{ totalRows }}</span>
      <button
        v-if="!selectionMode && props.canManageProjects && props.canCreateProjects"
        type="button"
        class="sidebar-project-create-btn"
        data-testid="sidebar-create-project"
        :aria-label="t('workspaces.createProject')"
        :title="t('workspaces.createProject')"
        @click="emit('new-project')"
      >
        <Icon name="plus" :size="13" />
      </button>
      <!-- Conversation search lives on the recents header, beside the selection
           and refresh controls, because the palette's hits are these rows.
           Hidden while selecting: that mode owns the header's spare width. -->
      <button
        v-if="!selectionMode"
        type="button"
        class="sidebar-cmd-btn"
        :aria-label="`${t('chrome.searchChats')} (${props.searchHint})`"
        :title="`${t('chrome.searchChats')} (${props.searchHint})`"
        aria-haspopup="dialog"
        @click="emit('search')"
      >
        <Icon name="search" :size="13" />
      </button>
      <button
        v-if="selectionMode"
        type="button"
        class="sidebar-select-all-btn"
        :disabled="visibleSelectableCount === 0"
        :aria-label="allVisibleSelected ? t('shared.sidebar.clearVisibleSelection') : t('shared.sidebar.selectVisible')"
        :title="allVisibleSelected ? t('shared.sidebar.clearVisibleSelection') : t('shared.sidebar.selectVisible')"
        @click="toggleVisibleSelection"
      >
        {{ allVisibleSelected ? t('shared.sidebar.clearAllShort') : t('shared.sidebar.selectAllShort') }}
      </button>
      <button
        v-if="selectionMode"
        type="button"
        class="sidebar-bulk-delete-btn"
        :disabled="selectedCount === 0"
        :aria-label="t('shared.sidebar.deleteSelectedAria', { count: selectedCount })"
        :title="t('shared.sidebar.deleteSelectedAria', { count: selectedCount })"
        @click="requestBulkDelete"
      >
        <Icon name="trash" :size="12" />
      </button>
      <button
        v-if="selectionMode"
        type="button"
        class="sidebar-selection-done-btn"
        :aria-label="t('shared.sidebar.exitSelectionMode')"
        :title="t('shared.sidebar.exitSelectionMode')"
        @click="exitSelectionMode"
      >
        {{ t('shared.sidebar.selectionDone') }}
      </button>
      <button
        v-if="totalRows > 0 && !selectionMode"
        type="button"
        class="sidebar-bulk-mode-btn"
        :aria-label="t('shared.sidebar.enterSelectionMode')"
        :title="t('shared.sidebar.enterSelectionMode')"
        @click="toggleSelectionMode"
      >
        <Icon name="listChecks" :size="13" />
      </button>
    </div>

    <div v-if="agentFilter" class="sidebar-filter-row">
      <button
        type="button"
        class="sidebar-agent-chip"
        :aria-label="t('shared.sidebar.clearAgentFilter', { name: agentFilterName })"
        @click="clearAgentFilter"
      >
        {{ agentFilterName }} <span aria-hidden="true">&times;</span>
      </button>
    </div>

    <!-- The header no longer carries a standing refresh control, so the retry
         lives here — the one moment it is actually needed. -->
    <div v-if="error" class="sidebar-history-empty">
      <p>{{ t('shared.sidebar.loadError') }}</p>
      <button
        type="button"
        class="sidebar-history-retry"
        :disabled="loading"
        @click="emit('refresh')"
      >
        {{ t('shared.sidebar.refresh') }}
      </button>
    </div>

    <!-- Filtered to nothing within the Chats agent filter -->
    <div v-else-if="agentFilter && !hasFilterMatches" class="sidebar-history-empty">
      {{ t('shared.sidebar.noMatches') }}
    </div>

    <div v-else class="sidebar-history-list">
      <div
        v-for="section in visibleSections"
        :key="section.family"
        class="sidebar-group"
        :data-family="section.family"
      >
        <!-- One vocabulary, one header: with a single family the panel's own
             "Chats" eyebrow already labels the list, so the per-family header
             renders only when there are actually multiple families to tell
             apart (chats vs cron vs channels). -->
        <button
          v-if="visibleSections.length > 1"
          type="button"
          class="sidebar-group__header"
          :aria-expanded="!isCollapsed(section.family)"
          :aria-controls="`sidebar-group-${section.family}`"
          @click="toggleSection(section.family)"
        >
          <Icon class="sidebar-group__chevron" name="chevronRight" :size="12" />
          <span class="sidebar-group__label">{{ section.label }}</span>
          <span v-if="section.rows.length > 0" class="sidebar-group__count">{{ section.rows.length }}</span>
        </button>

        <TransitionGroup
          v-show="visibleSections.length === 1 || !isCollapsed(section.family)"
          :id="`sidebar-group-${section.family}`"
          name="sidebar-row"
          tag="div"
          class="sidebar-group__body"
        >
          <template v-for="row in section.rows" :key="row.key">
            <!-- Ekko-style checklist: a calendar-bucket header (今天 / 昨天 /
                 过去 7 天 / 更早) whenever the bucket changes. Only recents-zone
                 top-level session rows get one; project rows stay under their
                 workspace header. -->
            <div
              v-if="dateGroupAboveRow(row.key)"
              class="sidebar-date-group"
              :data-bucket="dateGroupAboveRow(row.key)"
              data-testid="sidebar-date-group"
            >{{ dateGroupLabel(dateGroupAboveRow(row.key)!) }}</div>
          <div
            class="sidebar-history-row"
            :class="{
              'is-selected': row.rowKind === 'session' && isRowSelected(row.key),
              'sidebar-history-row--workspace': row.rowKind === 'workspace',
              'sidebar-history-row--workspace-empty': row.rowKind === 'workspace-empty',
              'sidebar-history-row--recent-start': row.key === firstRecentRowKey,
              'has-date-group-above': Boolean(dateGroupAboveRow(row.key)),
              'is-unavailable': row.rowKind === 'workspace' && row.workspaceAvailable === false,
              'is-reorderable': canDragRow(row),
              'is-dragging': draggedRowKey === row.key,
              'is-drop-before': dropTargetKey === row.key && dropPosition === 'before',
              'is-drop-after': dropTargetKey === row.key && dropPosition === 'after',
            }"
            :data-family="section.family"
            :data-sidebar-zone="projectRowKeys.has(row.key) ? 'projects' : 'recents'"
            :data-zone-label="row.key === firstRecentRowKey ? t('shared.sidebar.recents') : undefined"
            :data-depth="row.depth"
            :data-session-key="row.rowKind === 'session' ? row.key : undefined"
            :style="{ '--row-depth': row.depth }"
            @pointerdown="onRowPointerDown(row, $event)"
          >
            <div
              v-if="row.rowKind === 'workspace'"
              class="sidebar-workspace-header"
            >
              <div class="sidebar-project-info-wrap">
                <button
                  type="button"
                  class="sidebar-project-info"
                  data-testid="project-workspace-info"
                  :aria-label="t('workspaces.projectInfo', {
                    path: pathBasename(row.workspaceDisplayPath || row.workspace || row.title),
                    count: row.workspaceTaskCount ?? 0,
                  })"
                >
                  <Icon name="folder" :size="15" />
                </button>
                <div class="sidebar-project-info-popover" role="tooltip">
                  <span
                    class="sidebar-project-info-path"
                    :title="row.workspaceDisplayPath || row.workspace || row.title"
                  >
                    {{ formatPathForDisplay(row.workspaceDisplayPath || row.workspace || row.title) }}
                  </span>
                  <span>{{ t('workspaces.taskCount', { count: row.workspaceTaskCount ?? 0 }) }}</span>
                  <span v-if="row.workspaceAvailable === false" class="sidebar-project-unavailable">
                    {{ t('workspaces.unavailable') }}
                  </span>
                </div>
              </div>
              <button
                type="button"
                class="sidebar-project-disclosure"
                data-testid="project-workspace-disclosure"
                :aria-expanded="!isProjectCollapsed(row)"
                :aria-label="row.title"
                @click="toggleProject(row)"
              >
                <Icon class="sidebar-project-chevron" name="chevronRight" :size="12" />
                <span class="sidebar-workspace-label">{{ row.title }}</span>
              </button>
              <div
                v-if="!selectionMode && props.canManageProjects && row.workspaceId"
                class="sidebar-project-actions"
              >
                <button
                  type="button"
                  class="sidebar-project-action sidebar-project-action--new-task"
                  data-testid="project-workspace-new-task"
                  :aria-label="row.workspaceAvailable === false
                    ? t('workspaces.unavailableProjectCannotStartTask')
                    : t('workspaces.newTask')"
                  :title="row.workspaceAvailable === false
                    ? t('workspaces.unavailableProjectCannotStartTask')
                    : t('workspaces.newTask')"
                  :disabled="row.workspaceAvailable === false"
                  @click.stop="startProjectTask(row)"
                >
                  <Icon name="plus" :size="13" />
                </button>
                <button
                  type="button"
                  class="sidebar-project-action sidebar-row-menu-btn"
                  data-testid="project-workspace-more"
                  aria-haspopup="menu"
                  :aria-expanded="openMenuKey === row.key"
                  :aria-label="t('workspaces.moreActions')"
                  :title="t('workspaces.moreActions')"
                  @click.stop="toggleMenu(row.key, $event)"
                >
                  <Icon name="moreHorizontal" :size="14" />
                </button>
              </div>
            </div>

            <span
              v-if="row.depth > 0 && row.rowKind !== 'workspace'"
              class="sidebar-history-rail"
              aria-hidden="true"
            />

            <div
              v-if="row.rowKind === 'workspace-empty'"
              class="sidebar-workspace-empty"
            >
              {{ row.title }}
            </div>

            <!-- Inline rename input replaces the row button while editing -->
            <input
              v-if="row.rowKind === 'session' && renamingKey === row.key"
              :ref="setRenameInput"
              v-model="renameDraft"
              class="sidebar-history-rename"
              type="text"
              :aria-label="t('shared.sidebar.renameLabel', { title: row.title })"
              @keydown.enter.prevent="commitRename"
              @keydown.esc.prevent="cancelRename"
              @blur="onRenameBlur"
            />

            <button
              v-else-if="row.rowKind === 'session'"
              class="sidebar-history-item"
              :class="{ 'is-current': row.key === currentKey }"
              :title="rowTitleHint(row)"
              :aria-pressed="selectionMode && !row.provisional ? isRowSelected(row.key) : undefined"
              @click="onSelectRow(row)"
            >
              <span
                v-if="selectionMode && !row.provisional"
                class="sidebar-selection-box"
                :class="{ 'is-checked': isRowSelected(row.key) }"
                aria-hidden="true"
              >
                <Icon v-if="isRowSelected(row.key)" name="check" :size="11" />
              </span>
              <span class="sidebar-history-title">{{ row.title }}</span>
              <span
                v-if="row.runStatus === 'running'"
                class="sidebar-run-indicator"
                :title="t('shared.sidebar.taskRunning')"
                :aria-label="t('shared.sidebar.taskRunning')"
              >
                <span class="sidebar-run-dot" />
                <span class="sidebar-run-text">{{ t('shared.sidebar.taskRunning') }}</span>
              </span>
              <span
                v-else-if="row.idleSeconds != null || row.updatedAt"
                class="sidebar-idle-time"
                :title="formatIdleTitle(idleAnchorMs(row))"
              >{{ rowMetaLabel(row) }}</span>
              <Icon
                v-if="row.pinned"
                class="sidebar-history-pin"
                name="arrowUp"
                :size="11"
                aria-hidden="true"
              />
              <span
                v-if="contractDebugEnabled && row.hasContractGaps"
                class="sidebar-history-gap"
                :aria-label="t('shared.sidebar.contractGap')"
                :title="t('shared.sidebar.contractGap')"
              >{{ t('shared.sidebar.contractGapBadge') }}</span>
              <span
                v-if="!selectionMode"
                class="sidebar-task-attention"
                :class="`sidebar-task-attention--${row.taskAttention}`"
                :role="row.taskAttention === 'none' ? undefined : 'img'"
                :aria-hidden="row.taskAttention === 'none' ? 'true' : undefined"
                :aria-label="taskAttentionLabel(row.taskAttention) || undefined"
                :title="taskAttentionLabel(row.taskAttention) || undefined"
                data-testid="sidebar-task-attention"
              />
            </button>

            <!-- Chat-only ⋯ menu: rename + delete -->
            <Teleport to="body">
              <div
                v-if="
                  props.canManageProjects
                  && row.rowKind === 'workspace'
                  && openMenuKey === row.key
                "
                :ref="setOpenMenu"
                class="sidebar-row-menu sidebar-project-menu"
                :style="menuStyle"
                role="menu"
                :aria-label="t('workspaces.moreActions')"
                @keydown="onMenuKeydown"
              >
                <button
                  type="button"
                  class="sidebar-row-menu__item"
                  data-project-action="pin"
                  role="menuitem"
                  @click.stop="emitProjectPin(row)"
                >
                  <Icon name="arrowUp" :size="13" />
                  <span>{{ row.workspacePinned ? t('workspaces.unpin') : t('workspaces.pin') }}</span>
                </button>
                <button
                  type="button"
                  class="sidebar-row-menu__item"
                  data-project-action="edit"
                  role="menuitem"
                  @click.stop="emitProjectEdit(row)"
                >
                  <Icon name="pencil" :size="13" />
                  <span>{{ t('workspaces.editProject') }}</span>
                </button>
                <button
                  type="button"
                  class="sidebar-row-menu__item"
                  data-project-action="delete-history"
                  role="menuitem"
                  @click.stop="requestProjectHistoryDelete(row)"
                >
                  <Icon name="trash" :size="13" />
                  <span>{{ t('workspaces.menuDeleteHistory') }}</span>
                </button>
                <button
                  type="button"
                  class="sidebar-row-menu__item"
                  data-project-action="remove"
                  role="menuitem"
                  @click.stop="emitProjectRemove(row)"
                >
                  <Icon name="x" :size="13" />
                  <span>{{ t('workspaces.menuRemove') }}</span>
                </button>
              </div>
            </Teleport>

            <div
              v-if="
                row.rowKind === 'session'
                && (row.sessionKind === 'chat' || row.sessionKind === 'cron')
                && !row.provisional
                && renamingKey !== row.key
                && !selectionMode
              "
              class="sidebar-row-menu-wrap"
            >
              <button
                type="button"
                class="sidebar-row-menu-btn"
                aria-haspopup="menu"
                :aria-expanded="openMenuKey === row.key"
                :aria-label="t('shared.sidebar.rowActions', { title: row.title })"
                :title="t('shared.sidebar.rowActions', { title: row.title })"
                @click.stop="toggleMenu(row.key, $event)"
              >
                <span aria-hidden="true">&#8943;</span>
              </button>
              <Teleport to="body">
              <div
                v-if="openMenuKey === row.key"
                :ref="setOpenMenu"
                class="sidebar-row-menu"
                :style="menuStyle"
                role="menu"
                :aria-label="t('shared.sidebar.rowActions', { title: row.title })"
                @keydown="onMenuKeydown"
              >
                <button
                  type="button"
                  class="sidebar-row-menu__item"
                  role="menuitem"
                  @click.stop="emitSessionPin(row)"
                >
                  <Icon name="arrowUp" :size="14" />
                  <span>{{ row.pinned ? t('shared.sidebar.unpinTask') : t('shared.sidebar.pinTask') }}</span>
                </button>
                <button
                  type="button"
                  class="sidebar-row-menu__item"
                  role="menuitem"
                  @click.stop="startRename(row)"
                >
                  <Icon name="pencil" :size="14" />
                  <span>{{ t('shared.sidebar.rename') }}</span>
                </button>
                <button
                  type="button"
                  class="sidebar-row-menu__item"
                  role="menuitem"
                  @click.stop="requestReset(row)"
                >
                  <Icon name="refresh" :size="14" />
                  <span>{{ t('shared.sidebar.resetConversation') }}</span>
                </button>
                <button
                  type="button"
                  class="sidebar-row-menu__item"
                  role="menuitem"
                  @click.stop="requestArchive(row)"
                >
                  <Icon name="archive" :size="14" />
                  <span>{{ t('shared.sidebar.archiveConversation') }}</span>
                </button>
                <button
                  type="button"
                  class="sidebar-row-menu__item sidebar-row-menu__item--danger"
                  role="menuitem"
                  @click.stop="requestDelete(row)"
                >
                  <Icon name="trash" :size="14" />
                  <span>{{ t('shared.sidebar.delete') }}</span>
                </button>
              </div>
              </Teleport>
            </div>

            <!-- Agent-initial badge: indicator + click-to-filter (Chats only) -->
            <button
              v-else-if="
                row.rowKind === 'session'
                && !row.provisional
                && shouldShowAgentFilterBadge(section.family, row)
                && renamingKey !== row.key
                && !selectionMode
              "
              type="button"
              class="sidebar-agent-badge"
              :class="{ 'is-active': agentFilter === row.effectiveAgentId }"
              :aria-pressed="agentFilter === row.effectiveAgentId"
              :aria-label="t('shared.sidebar.filterByAgent', { name: row.agentName })"
              :title="t('shared.sidebar.filterByAgent', { name: row.agentName })"
              @click.stop="toggleAgentFilter(row.effectiveAgentId)"
            >
              {{ agentInitial(row.agentName) }}
            </button>
          </div>
          </template>
        </TransitionGroup>
      </div>
      <!-- A1：默认只渲染最近 N 条会话，其余收在这里（可展开/收起），
           避免上百条平铺把最近的会话挤出视口。 -->
      <button
        v-if="collapsedRecentsCount > 0"
        type="button"
        class="sidebar-recents-more"
        data-testid="sidebar-recents-more"
        @click="recentsExpanded = true"
      >{{ t('shared.sidebar.showMore', { count: collapsedRecentsCount }) }}</button>
      <button
        v-else-if="recentsExpanded"
        type="button"
        class="sidebar-recents-more"
        data-testid="sidebar-recents-less"
        @click="recentsExpanded = false"
      >{{ t('shared.sidebar.showLess') }}</button>
      <div
        v-if="visibleProjectCount > 0 && !hasVisibleRecentRows"
        class="sidebar-zone-empty"
      >
        <div class="sidebar-zone-empty__label">{{ t('shared.sidebar.recents') }}</div>
        <div class="sidebar-zone-empty__body">{{ t('shared.sidebar.noConversations') }}</div>
      </div>
    </div>
  </div>
</template>

<style scoped>
/* 日期分组头（今天 / 昨天 / 过去 7 天 / 更早）：muted 小字 + 发丝线，
   与 eyebrow 同层级但更安静，让会话行成为视觉主角。 */
.sidebar-date-group {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  margin: var(--sp-3) var(--sp-2) 0;
  padding: 0 var(--sp-1);
  color: var(--sidebar-text-soft);
  font-size: var(--fs-2xs);
  font-weight: 600;
  letter-spacing: 0.05em;
  user-select: none;
}

.sidebar-date-group::after {
  flex: 1;
  height: 1px;
  background: var(--border);
  content: "";
}

/* 首个 recents 行由日期头领起时，日期头就是该区的标签：base.css 的
   「Recents」伪元素（::before, top:-35px）与 43px 区隔边距会正好压在日期头
   位置上，两者只能留一个。data-zone-label 属性本身保留（测试与读屏仍可用）。 */
.sidebar-history-row--recent-start.has-date-group-above {
  margin-top: 1px;
}

.sidebar-history-row--recent-start.has-date-group-above::before {
  content: none;
}
</style>
