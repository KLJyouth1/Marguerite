import type { Ref } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import {
  agentIdFromSessionKey,
  canonicalSessionKey,
  webchatSessionKey,
} from '@/utils/chat/sessionKeys'
import {
  forgetDraftSessionKey,
  readDraftSessionKey,
  writeDraftSessionKey,
} from '@/utils/chat/draftSessionKey'
import { recordSessionNavigationDiag } from '@/utils/chat/sessionNavigationDiag'

const ACTIVE_SESSION_STORAGE_KEY = 'Marguerite_active_session'
const DRAFT_CHAT_PATH = '/chat/new'

export interface PersistSessionOptions {
  updateRoute?: boolean
  source?: string
}

export interface InitialDraftCanonicalizationState {
  disposed: boolean
  initialFullPath: string
  currentFullPath: string
  currentPathIsDraft: boolean
  hasLegacyNewChatQuery: boolean
}

export function shouldCanonicalizeInitialDraftRoute(
  state: InitialDraftCanonicalizationState,
): boolean {
  return (
    !state.disposed
    && state.currentFullPath === state.initialFullPath
    && (!state.currentPathIsDraft || state.hasLegacyNewChatQuery)
  )
}

function routeStringParam(value: unknown): string {
  return typeof value === 'string' ? value : ''
}

function writeStoredSession(key: string) {
  try {
    localStorage.setItem(ACTIVE_SESSION_STORAGE_KEY, key)
  } catch {
    // Storage can be unavailable in restricted browser contexts.
  }
}

export function useChatSessionRoute(sessionKey: Ref<string>) {
  const route = useRoute()
  const router = useRouter()

  function persistSession(key: string, options: PersistSessionOptions = {}) {
    const previous = sessionKey.value
    const next = canonicalSessionKey(key)
    const routeSession = readSessionFromUrl()
    recordSessionNavigationDiag(options.source || 'persistSession', {
      from: previous,
      to: next,
      routeSession,
      reason: options.updateRoute === false ? 'state_only' : 'route_replace',
    })

    sessionKey.value = next
    writeStoredSession(sessionKey.value)
    // Persisting a key makes it authoritative (URL / active session), so it is
    // no longer a provisional draft to restore on the next bare chat entry.
    forgetDraftSessionKey(sessionKey.value)
    if (options.updateRoute === false) return
    if (readSessionFromUrl() === sessionKey.value) return
    router.replace({ path: '/chat', query: { session: sessionKey.value } }).catch(() => {})
  }

  function isDraftRoute(): boolean {
    return route.path === DRAFT_CHAT_PATH
  }

  function hasLegacyNewChatQuery(): boolean {
    return route.query.newChat === '1' || route.query.new === '1'
  }

  function readSessionFromUrl(): string {
    return routeStringParam(route.query.session)
  }

  function readAgentFromUrl(): string {
    return routeStringParam(route.query.agent)
  }

  function readProjectFromUrl(): string {
    return routeStringParam(route.query.project)
  }

  function draftAgentId(): string {
    return readAgentFromUrl() || 'main'
  }

  function goToDraft(options: {
    agentId?: string
    projectId?: string | null
    replace?: boolean
  } = {}) {
    const agent = options.agentId || readAgentFromUrl()
    const project = options.projectId === undefined
      ? readProjectFromUrl()
      : options.projectId || ''
    const target = {
      path: DRAFT_CHAT_PATH,
      query: {
        ...(agent ? { agent } : {}),
        ...(project ? { project } : {}),
      },
    }
    const navigation = options.replace ? router.replace(target) : router.push(target)
    navigation.catch(() => {})
  }

  function createSessionKey(agentId?: string): string {
    const agent = agentId || agentIdFromSessionKey(sessionKey.value)
    return webchatSessionKey(agent, Math.random().toString(36).slice(2, 10))
  }

  function rememberDraftSession(key: string): void {
    if (!key) return
    writeDraftSessionKey(agentIdFromSessionKey(key), key)
  }

  function resolveInitialSession(): { sessionKey: string; hasUrlSession: boolean; draft: boolean } {
    const urlSession = readSessionFromUrl()
    if (urlSession) {
      // The URL is authoritative; a matching provisional pointer has already
      // been materialized and must not be restored as a draft later.
      forgetDraftSessionKey(urlSession)
      return { sessionKey: canonicalSessionKey(urlSession), hasUrlSession: true, draft: false }
    }
    // No explicit session in the URL: open a clean draft instead of silently
    // restoring a previous session. Reuse the provisional key remembered for
    // this Agent so a remount (route round-trip, browser back/forward) resolves
    // the composer draft saved under the same key instead of orphaning it.
    const agentId = draftAgentId()
    const remembered = readDraftSessionKey(agentId)
    const key = remembered || createSessionKey(agentId)
    writeDraftSessionKey(agentId, key)
    return { sessionKey: key, hasUrlSession: false, draft: true }
  }

  return {
    route,
    createSessionKey,
    draftAgentId,
    goToDraft,
    hasLegacyNewChatQuery,
    isDraftRoute,
    persistSession,
    readAgentFromUrl,
    readProjectFromUrl,
    readSessionFromUrl,
    rememberDraftSession,
    resolveInitialSession,
  }
}
