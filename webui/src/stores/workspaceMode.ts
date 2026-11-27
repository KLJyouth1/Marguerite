/**
 * Workspace mode: the product-level shell axis (MegVideo / Work / Code).
 *
 * This is deliberately **not** the 3×3 agent intensity grid in `stores/activeMode`:
 * that axis answers "how hard should the agent think", this one answers "which
 * workbench am I in". Keeping them separate avoids a second writer on the agent
 * mode and lets the rail switch instantly without a gateway round-trip.
 *
 * Persistence is browser-local and best-effort: the shell must still boot when
 * storage is unavailable (private mode / hardened browser).
 */
import { computed, ref } from 'vue'
import { defineStore } from 'pinia'
import type { IconName } from '@/utils/icons'

export type WorkspaceModeId = 'megvideo' | 'work' | 'code'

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

const STORAGE_KEY = 'marguerite.workspaceMode.v1'

const SHARED_ROUTE_PREFIXES = [
  '/chat',
  '/artifacts',
  '/market',
  '/capabilities-hub',
  '/settings',
  '/account',
]

function matchesRoutePrefix(path: string, prefix: string): boolean {
  return path === prefix || path.startsWith(`${prefix}/`)
}

export const WORKSPACE_MODES: WorkspaceModeDef[] = [
  {
    id: 'megvideo',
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
    id: 'work',
    labelKey: 'workspace.mode.work',
    shortLabelKey: 'workspace.mode.workShort',
    icon: 'listChecks',
    defaultRoute: '/task',
    ownedPrefixes: ['/task', '/sessions', '/skills', '/cron', '/knowledge'],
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
    id: 'code',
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
]

function isModeId(value: unknown): value is WorkspaceModeId {
  return value === 'megvideo' || value === 'work' || value === 'code'
}

function readStoredMode(): WorkspaceModeId {
  try {
    const raw = localStorage.getItem(STORAGE_KEY)
    return isModeId(raw) ? raw : 'megvideo'
  } catch (error) {
    console.warn('[F10] workspace mode read failed', error)
    return 'megvideo'
  }
}

/**
 * Route → mode inference used only for boot-time reconciliation.
 *
 * Shared surfaces (/chat, /artifacts, /market, /capabilities-hub, …) belong to
 * every workbench, so they return `null` and leave the user's chosen mode
 * untouched. Only a route that is unambiguous evidence of one workbench may
 * move the switcher.
 */
export function workspaceModeForPath(path: string): WorkspaceModeId | null {
  if (SHARED_ROUTE_PREFIXES.some(prefix => matchesRoutePrefix(path, prefix))) return null
  const code = WORKSPACE_MODES[2].ownedPrefixes
  const megvideo = WORKSPACE_MODES[0].ownedPrefixes
  const work = WORKSPACE_MODES[1].ownedPrefixes
  if (code.some(prefix => matchesRoutePrefix(path, prefix))) return 'code'
  if (megvideo.some(prefix => matchesRoutePrefix(path, prefix))) return 'megvideo'
  if (work.some(prefix => matchesRoutePrefix(path, prefix))) return 'work'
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
    if (!isModeId(next) || mode.value === next) return
    mode.value = next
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
