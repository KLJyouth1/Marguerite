/**
 * Workspace mode: the product-level shell axis (Video / Coding / Office / Home).
 *
 * A-08 (2026-11-30): this store used to be a SECOND mode system —
 * `'megvideo' | 'work' | 'code'` persisted under
 * `marguerite.workspaceMode.v1` — while ModesView kept its own
 * `'video' | 'coding' | 'office' | 'home'` under
 * `marguerite.modes.mode.v1`, and the two never synced. ModesView's
 * system is now the single source of truth: this store reads and writes
 * the same key with the same values, so the shell switcher and the mode
 * view can no longer disagree about which mode the user is in.
 *
 * This is deliberately **not** the 3×3 agent intensity grid in `stores/activeMode`:
 * that axis answers "how hard should the agent think", this one answers "which
 * workbench am I in". Keeping them separate avoids a second writer on the agent
 * mode and lets the rail switch instantly without a gateway round-trip.
 *
 * Persistence is browser-local and best-effort: the shell must still boot when
 * storage is unavailable (private mode / hardened browser).
 *
 * One-time migration: a value stored under the old key is read once, mapped
 * (`megvideo` → `video`, `work` → `office`, `code` → `coding`), re-saved
 * under the new key and the old key removed. The mapping is by workbench,
 * not by name: the old Work bench (task / sessions / skills / cron /
 * knowledge) keeps its routes and items under the `office` id — it is the
 * same surface under the unified name, not the OfficeStudio document
 * surface. If the two ever need to split, that is a follow-up, not a
 * silent rename here.
 *
 * Follow-up (NOT done in this batch, routed separately): the consumers
 * still speak the old ids and must be updated to the unified values —
 * `components/workspace/WorkspaceModeSwitcher.vue` (hardcoded MODE_LABELS
 * for megvideo/work/code, 3-column grid), `components/workspace/
 * WorkspaceModeRail.vue` (cta branches on 'megvideo' / 'work'),
 * `stores/workspaceMode.test.ts` (asserts the old ids and old key).
 * The label keys below are intentionally left on their old values in
 * this batch so no i18n key is invented; the switcher/rail follow-up
 * renames them together with the presentation.
 */
import { computed, ref } from 'vue'
import { defineStore } from 'pinia'
import type { IconName } from '@/utils/icons'
import { isModeId, type ModeId } from '@/components/marguerite/tokens'

/** Unified mode id — identical to ModesView's `ModeId` (tokens.ts). */
export type WorkspaceModeId = ModeId

export interface WorkspaceModeItem {
  path: string
  labelKey: string
  icon: IconName
}

export interface WorkspaceModeDef {
  id: WorkspaceModeId
  labelKey: string
  shortLabelKey: string
  icon: IconName
  /** Landing route when the user switches into this mode from elsewhere. */
  defaultRoute: string
  /** Route prefix owned by this mode; used to keep the switcher idempotent. */
  ownedPrefixes: string[]
  items: WorkspaceModeItem[]
}

/** ModesView's key (A-11) — the single source of truth for the mode. */
const STORAGE_KEY = 'marguerite.modes.mode.v1'
/** Pre-A-08 key: read once for migration, then removed. */
const LEGACY_STORAGE_KEY = 'marguerite.workspaceMode.v1'

const SHARED_ROUTE_PREFIXES = [
  '/chat',
  '/artifacts',
  '/market',
  '/capabilities-hub',
  '/settings',
  '/account',
  // M-2（2026-12-03）：/sessions 是侧栏「项目」入口，四个模式的 rail 都挂它
  // （WorkspaceModeRail.primary 与模式无关）。它归 Office 独占时，从 Video
  // 点「项目」会被 syncFromPath 静默改写成 Office。共享路由不得劫持当前模式。
  '/sessions',
]

function matchesRoutePrefix(path: string, prefix: string): boolean {
  return path === prefix || path.startsWith(`${prefix}/`)
}

/** Old workbench id → unified id (one-time migration only). */
const LEGACY_MODE_MAP: Record<string, WorkspaceModeId> = {
  megvideo: 'video',
  work: 'office',
  code: 'coding',
}

export const WORKSPACE_MODES: WorkspaceModeDef[] = [
  {
    id: 'video',
    labelKey: 'workspace.mode.megvideo',
    shortLabelKey: 'workspace.mode.megvideoShort',
    icon: 'play',
    defaultRoute: '/studio',
    ownedPrefixes: ['/studio', '/design'],
    items: [
      { path: '/studio', labelKey: 'workspace.item.studio', icon: 'play' },
      { path: '/chat', labelKey: 'workspace.item.chat', icon: 'chat' },
      { path: '/design', labelKey: 'workspace.item.design', icon: 'image' },
      { path: '/capabilities-hub', labelKey: 'workspace.item.capabilities', icon: 'blocks' },
      { path: '/artifacts', labelKey: 'workspace.item.artifacts', icon: 'folder' },
      { path: '/market', labelKey: 'workspace.item.market', icon: 'store' },
    ],
  },
  {
    id: 'office',
    labelKey: 'workspace.mode.work',
    shortLabelKey: 'workspace.mode.workShort',
    icon: 'listChecks',
    defaultRoute: '/task',
    // /sessions 已移入 SHARED_ROUTE_PREFIXES（M-2）：它仍是 Office 的导航
    // 目的地（见 items），但不再作为模式归属证据改写当前模式。
    ownedPrefixes: ['/task', '/skills', '/cron', '/knowledge'],
    items: [
      { path: '/task', labelKey: 'task.title', icon: 'listChecks' },
      { path: '/chat', labelKey: 'workspace.item.chat', icon: 'chat' },
      { path: '/sessions', labelKey: 'sessions.title', icon: 'sessions' },
      { path: '/artifacts', labelKey: 'artifacts.navLabel', icon: 'folder' },
      { path: '/skills', labelKey: 'nav.skillsChannels', icon: 'skills' },
      { path: '/knowledge', labelKey: 'workspace.item.knowledge', icon: 'knowledge' },
    ],
  },
  {
    id: 'coding',
    labelKey: 'workspace.mode.code',
    shortLabelKey: 'workspace.mode.codeShort',
    icon: 'fileCode',
    defaultRoute: '/editor',
    ownedPrefixes: [
      '/editor',
      '/terminal',
      '/browser-cockpit',
      '/computer-use',
      '/mcp',
      '/tools',
      '/plugins',
      '/harness',
    ],
    items: [
      { path: '/editor', labelKey: 'workspace.item.editor', icon: 'fileCode' },
      { path: '/chat', labelKey: 'workspace.item.chat', icon: 'chat' },
      { path: '/terminal', labelKey: 'workspace.item.terminal', icon: 'command' },
      { path: '/browser-cockpit', labelKey: 'workspace.item.browser', icon: 'appWindow' },
      { path: '/computer-use', labelKey: 'workspace.item.computerUse', icon: 'cursor' },
      { path: '/mcp', labelKey: 'nav.mcp', icon: 'plugin' },
      { path: '/capabilities-hub', labelKey: 'workspace.item.capabilities', icon: 'capabilities' },
    ],
  },
  {
    // Home is the mode chooser, not a workbench: no owned routes, no
    // workbench destinations. Its presentation (switcher button, rail
    // label, i18n keys) belongs to the switcher/rail follow-up.
    id: 'home',
    labelKey: 'workspace.mode.home',
    shortLabelKey: 'workspace.mode.homeShort',
    icon: 'home',
    defaultRoute: '/modes',
    ownedPrefixes: [],
    items: [],
  },
]

/**
 * 是否已有落盘的模式偏好（新键，或待一次性迁移的旧键）。
 *
 * App 启动时用它区分「新档案」与「老用户」：新档案由 App 显式落到中性 Home
 * （见 App.vue 的启动初始化），老用户的显式选择一律不被覆盖。store 自身的
 * 缺省值仍是 video —— 那是「读不到任何偏好」时的内存回退，不是新档案的落点。
 */
export function hasStoredWorkspaceMode(): boolean {
  try {
    return Boolean(localStorage.getItem(STORAGE_KEY) || localStorage.getItem(LEGACY_STORAGE_KEY))
  } catch (error) {
    console.warn('[F10] workspace mode presence check failed', error)
    return false
  }
}

function readStoredMode(): WorkspaceModeId {
  try {
    const raw = localStorage.getItem(STORAGE_KEY)
    if (raw && isModeId(raw)) return raw
    // One-time migration from the pre-A-08 key.
    const legacy = localStorage.getItem(LEGACY_STORAGE_KEY)
    const mapped = legacy ? LEGACY_MODE_MAP[legacy] : undefined
    if (mapped) {
      try {
        localStorage.setItem(STORAGE_KEY, mapped)
        localStorage.removeItem(LEGACY_STORAGE_KEY)
      } catch (error) {
        // Best-effort: the mode still lives in memory this boot. Surface the
        // failed migration write so a persistent storage problem is visible.
        console.warn('[F10] workspace mode migration write failed', error)
      }
      return mapped
    }
  } catch (error) {
    console.warn('[F10] workspace mode read failed', error)
  }
  return 'video'
}

/**
 * Route → mode inference used only for boot-time reconciliation.
 *
 * Shared surfaces (/chat, /artifacts, /market, /capabilities-hub, …) belong to
 * every workbench, so they return `null` and leave the user's chosen mode
 * untouched. Only a route that is unambiguous evidence of one workbench may
 * move the switcher. `/modes/<mode>` deep-links are evidence too: the
 * segment is the mode ModesView itself would open.
 */
export function workspaceModeForPath(path: string): WorkspaceModeId | null {
  if (SHARED_ROUTE_PREFIXES.some(prefix => matchesRoutePrefix(path, prefix))) return null
  if (path === '/modes' || path.startsWith('/modes/')) {
    const segment = path.split('/')[2] ?? ''
    return isModeId(segment) ? segment : null
  }
  const coding = WORKSPACE_MODES[2].ownedPrefixes
  const video = WORKSPACE_MODES[0].ownedPrefixes
  const office = WORKSPACE_MODES[1].ownedPrefixes
  if (coding.some(prefix => matchesRoutePrefix(path, prefix))) return 'coding'
  if (video.some(prefix => matchesRoutePrefix(path, prefix))) return 'video'
  if (office.some(prefix => matchesRoutePrefix(path, prefix))) return 'office'
  return null
}

export function workspaceModeDef(id: WorkspaceModeId): WorkspaceModeDef {
  return WORKSPACE_MODES.find(mode => mode.id === id) ?? WORKSPACE_MODES[0]
}

export const useWorkspaceModeStore = defineStore('workspaceMode', () => {
  const mode = ref<WorkspaceModeId>(readStoredMode())

  const current = computed<WorkspaceModeDef>(() => workspaceModeDef(mode.value))

  function persist(next: WorkspaceModeId) {
    try {
      localStorage.setItem(STORAGE_KEY, next)
    } catch (error) {
      console.warn('[F10] workspace mode persist failed', error)
    }
  }

  /** Explicit switch: the caller decides whether to navigate. */
  function setMode(next: WorkspaceModeId) {
    if (!isModeId(next)) return
    if (mode.value !== next) mode.value = next
    // M-2（2026-12-03）：显式选择即使与当前值相同也落盘（write-through），
    // 保证「从 Video 点共享路由再 reload」仍恢复用户显式选择，而非仅靠默认值巧合。
    persist(next)
  }

  /**
   * Boot reconciliation: a restored last-route may belong to another mode
   * (e.g. user last worked in Code and relaunches straight into /editor).
   * The route wins over the stored mode in that case.
   */
  function syncFromPath(path: string) {
    const inferred = workspaceModeForPath(path)
    if (inferred && inferred !== mode.value) {
      mode.value = inferred
      persist(inferred)
    }
  }

  function ownsPath(path: string, id: WorkspaceModeId = mode.value): boolean {
    if (SHARED_ROUTE_PREFIXES.some(prefix => matchesRoutePrefix(path, prefix))) return false
    return workspaceModeDef(id).ownedPrefixes.some(prefix => matchesRoutePrefix(path, prefix))
  }

  return { mode, current, setMode, syncFromPath, ownsPath }
})
