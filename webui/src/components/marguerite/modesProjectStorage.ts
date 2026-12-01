/**
 * modesProjectStorage.ts — localStorage persistence for the ModesView
 * video project (A6, minimal honest step).
 *
 * The marguerite README requires the host to save/restore the VideoCanvas
 * `nodes`/`links`, otherwise a project cannot survive a refresh. ModesView
 * (the only host) does that here: it reads once at setup and writes
 * (debounced) on every `project-changed` event from VideoCanvas.
 *
 * Honest limits, stated up front:
 * - localStorage only — no cloud sync, no file-level persistence into the
 *   workspace (that is a later item). One browser, one project.
 * - Storage is best-effort: private mode / quota / unavailable storage
 *   never throws; the canvas keeps working in memory.
 * - The key carries a version (`v1`). A future shape change must bump
 *   the version and treat older payloads as absent.
 */
import type { CanvasLink, CharacterSheet, VideoNode } from './VideoCanvas.vue'

/** Versioned key — bump the suffix when the stored shape changes. */
export const MODES_PROJECT_STORAGE_KEY = 'marguerite.modes.project.v1'

export interface StoredModesProject {
  version: 1
  nodes: VideoNode[]
  links: CanvasLink[]
  /** Character sheet (A-07): three turnaround references + lock state.
   *  Additive optional field — payloads stored before A-07 have no
   *  `character` and load with `null` (canvas default), so the version
   *  and key stay at v1 and no saved project is orphaned. */
  character?: CharacterSheet | null
}

function isStoredNode(value: unknown): value is VideoNode {
  if (!value || typeof value !== 'object') return false
  const n = value as Record<string, unknown>
  return (
    typeof n.id === 'string' &&
    typeof n.kind === 'string' &&
    typeof n.title === 'string' &&
    typeof n.x === 'number' &&
    typeof n.y === 'number' &&
    typeof n.prompt === 'string' &&
    typeof n.status === 'string' &&
    Array.isArray(n.assets)
  )
}

function isStoredLink(value: unknown): value is CanvasLink {
  if (!value || typeof value !== 'object') return false
  const l = value as Record<string, unknown>
  return typeof l.id === 'string' && typeof l.from === 'string' && typeof l.to === 'string'
}

function isStoredCharacter(value: unknown): value is CharacterSheet {
  if (!value || typeof value !== 'object') return false
  const c = value as Record<string, unknown>
  if (typeof c.locked !== 'boolean') return false
  const t = c.turnarounds as Record<string, unknown> | null
  if (!t || typeof t !== 'object') return false
  return (['front', 'side', 'back'] as const).every(
    (slot) => t[slot] === null || typeof t[slot] === 'string',
  )
}

/** Read the stored project, or null when absent / malformed / wrong shape. Never throws. */
export function loadStoredProject(): StoredModesProject | null {
  try {
    const raw = window.localStorage.getItem(MODES_PROJECT_STORAGE_KEY)
    if (!raw) return null
    const parsed: unknown = JSON.parse(raw)
    if (!parsed || typeof parsed !== 'object') return null
    const { nodes, links, character } = parsed as { nodes?: unknown; links?: unknown; character?: unknown }
    if (!Array.isArray(nodes) || !Array.isArray(links)) return null
    if (!nodes.every(isStoredNode) || !links.every(isStoredLink)) return null
    // A malformed character card never rejects the whole project — the
    // canvas falls back to its default sheet (same rule as VideoCanvas).
    return {
      version: 1,
      nodes: nodes as VideoNode[],
      links: links as CanvasLink[],
      character: isStoredCharacter(character) ? character : null,
    }
  } catch {
    return null
  }
}

/** Write the project. Plain copies only — never the reactive originals. Never throws.
 *  `character` omitted (`undefined`) keeps the previously stored card, so an
 *  emitter that predates A-07 can never wipe it; pass `null` to clear it. */
export function saveStoredProject(
  nodes: VideoNode[],
  links: CanvasLink[],
  character?: CharacterSheet | null,
): void {
  try {
    const storedCharacter =
      character === undefined ? (loadStoredProject()?.character ?? null) : character
    const payload: StoredModesProject = {
      version: 1,
      nodes: nodes.map((n) => ({ ...n, assets: [...n.assets] })),
      links: links.map((l) => ({ ...l })),
      character: storedCharacter
        ? { locked: storedCharacter.locked, turnarounds: { ...storedCharacter.turnarounds } }
        : null,
    }
    window.localStorage.setItem(MODES_PROJECT_STORAGE_KEY, JSON.stringify(payload))
  } catch {
    // Storage unavailable (private mode, quota, SSR) — persistence is
    // best-effort; the canvas keeps working in memory.
  }
}
