<template>
  <section class="video-canvas" data-testid="video-canvas" aria-label="Video post-production canvas">
    <!-- ── Header ─────────────────────────────────────────────── -->
    <header class="vc-header">
      <div class="vc-title-block">
        <p class="vc-eyebrow">Marguerite · Video</p>
        <h2 class="vc-title">{{ projectTitle }}</h2>
        <p class="vc-subtitle">Script → storyboard → shot → edit · one project, one canvas</p>
      </div>
      <div class="vc-header-actions">
        <span class="vc-count" data-testid="node-count">{{ nodes.length }} nodes · {{ links.length }} links</span>
        <button
          type="button"
          class="vc-btn vc-btn--ghost"
          :class="{ 'is-active': connectingFromId !== null }"
          data-testid="link-mode-btn"
          @click="toggleLinkMode"
        >
          {{ connectingFromId ? 'Linking… click a target node' : 'Link nodes' }}
        </button>
        <button type="button" class="vc-btn vc-btn--ghost" data-testid="reset-view-btn" @click="resetView">
          Reset view
        </button>
      </div>
    </header>

    <!-- Generation status (ref #2): one line is the only status outlet.
         Level 1: working or not. Level 2: which shot. Level 3: click
         to expand the step list. Level 4: click a step to focus the
         node — details live in the inspector. -->
    <div class="vc-statusbar">
      <button
        type="button"
        class="vc-status"
        :class="{ 'is-working': !!generatingShot }"
        data-testid="generation-status"
        :aria-expanded="showSteps"
        aria-controls="vc-generation-steps"
        @click="toggleSteps"
      >
        <span class="vc-status-dot" :class="{ 'is-working': !!generatingShot }" aria-hidden="true" />
        <span>{{ generationStatus }}</span>
        <span class="vc-status-caret" aria-hidden="true">{{ showSteps ? '\u25b4' : '\u25be' }}</span>
      </button>
      <div v-if="showSteps" id="vc-generation-steps" class="vc-steps" data-testid="generation-steps">
        <button
          v-for="(shot, i) in shotNodes"
          :key="shot.id"
          type="button"
          class="vc-step"
          :data-testid="`generation-step-${shot.id}`"
          @click="focusNode(shot.id)"
        >
          <span class="vc-step-mark" aria-hidden="true">{{ shot.status === 'ready' ? '\u2713' : shot.status === 'failed' ? '\u2715' : shot.status === 'generating' ? '\u2026' : '\u25cb' }}</span>
          <span class="vc-step-label">Shot {{ shot.shotNumber ?? i + 1 }} \u00b7 {{ shot.title }}</span>
          <span class="vc-step-status">{{ shot.status }}</span>
        </button>
        <p v-if="shotNodes.length === 0" class="vc-steps-empty">No shots yet \u2014 add Shot nodes and they will appear here.</p>
      </div>
    </div>

    <div class="vc-body">
      <!-- ── Left rail: palette + character sheet ─────────────── -->
      <aside class="vc-rail vc-rail--left">
        <div class="vc-panel">
          <h3 class="vc-panel-title">Add node</h3>
          <div class="vc-palette">
            <button
              v-for="kind in nodeKinds"
              :key="kind"
              type="button"
              class="vc-palette-btn"
              :data-testid="`add-${kind}-btn`"
              @click="addNode(kind)"
            >
              <span class="vc-palette-kind">{{ kindLabels[kind] }}</span>
              <span class="vc-palette-hint">{{ kindHints[kind] }}</span>
            </button>
          </div>
        </div>

        <!-- Character sheet -->
        <div class="vc-panel vc-character" data-testid="character-sheet">
          <div class="vc-panel-head">
            <h3 class="vc-panel-title">Character sheet</h3>
            <button
              type="button"
              class="vc-lock"
              :aria-pressed="character.locked"
              data-testid="character-lock-btn"
              @click="toggleCharacterLock"
            >
              {{ character.locked ? '🔒 Locked' : '🔓 Unlocked' }}
            </button>
          </div>
          <p class="vc-panel-note">
            One locked reference keeps the same character recognisable across every shot.
          </p>
          <div class="vc-turnarounds">
            <div
              v-for="slot in turnaroundSlots"
              :key="slot"
              class="vc-turnaround"
              :class="{ 'is-empty': !character.turnarounds[slot], 'is-locked': character.locked }"
              :data-testid="`turnaround-${slot}`"
            >
              <span class="vc-turnaround-label">{{ slot }}</span>
              <span v-if="character.turnarounds[slot]" class="vc-turnaround-asset">
                {{ character.turnarounds[slot] }}
              </span>
              <span v-else class="vc-turnaround-empty">No reference yet</span>
              <button
                v-if="!character.locked"
                type="button"
                class="vc-turnaround-set"
                :data-testid="`set-turnaround-${slot}-btn`"
                @click="setTurnaround(slot, `${slot} reference`)"
              >
                Set reference
              </button>
            </div>
          </div>
          <p v-if="character.locked" class="vc-lock-note" data-testid="character-lock-note">
            Reference locked — turnaround slots cannot be changed while locked.
          </p>
        </div>
      </aside>

      <!-- ── Centre: canvas + storyboard ──────────────────────── -->
      <div class="vc-centre">
        <div
          class="vc-canvas-wrap"
          data-testid="canvas"
          @pointermove="onCanvasPointerMove"
          @pointerup="onCanvasPointerUp"
          @click.self="onCanvasBackgroundClick"
        >
          <div class="vc-canvas" :style="canvasTransform">
            <!-- Edges -->
            <svg class="vc-edges" data-testid="edges-svg" aria-hidden="true">
              <path
                v-for="edge in edges"
                :key="edge.id"
                :d="edge.path"
                class="vc-edge"
                :class="{ 'is-focused': edge.isFocused }"
              />
            </svg>

            <!-- Nodes -->
            <article
              v-for="node in nodes"
              :key="node.id"
              class="vc-node"
              :class="[
                `vc-node--${node.kind}`,
                `is-${node.status}`,
                { 'is-focused': node.id === focusedNodeId, 'is-selected': node.id === selectedNodeId, 'is-link-source': node.id === connectingFromId },
              ]"
              :style="{ left: `${node.x}px`, top: `${node.y}px` }"
              :data-testid="`node-${node.id}`"
              @pointerdown="onNodePointerDown($event, node)"
              @click.stop="selectNode(node.id)"
            >
              <header class="vc-node-head">
                <span class="vc-node-kind">{{ kindLabels[node.kind] }}</span>
                <span class="vc-node-status" :data-testid="`node-status-${node.id}`">{{ node.status }}</span>
              </header>
              <h4 class="vc-node-title">{{ node.title }}</h4>
              <p v-if="node.kind === 'shot'" class="vc-node-meta">
                <span>Shot {{ node.shotNumber ?? '—' }}</span>
                <span>{{ node.camera ?? 'Camera —' }}</span>
                <span class="vc-timecode">{{ formatTimecode(node.durationSec ?? 0) }}</span>
              </p>
              <p class="vc-node-prompt">{{ node.prompt || 'No prompt yet — add one in the inspector.' }}</p>
              <div v-if="node.status === 'generating'" class="vc-node-shimmer" :data-testid="`node-shimmer-${node.id}`" aria-hidden="true">
                <span class="vc-node-shimmer-bar" />
                <span class="vc-node-shimmer-bar vc-node-shimmer-bar--short" />
              </div>
              <p class="vc-node-assets" :data-testid="`node-assets-${node.id}`">
                {{ node.assets.length ? `${node.assets.length} asset${node.assets.length === 1 ? '' : 's'}: ${node.assets.join(', ')}` : 'No assets yet' }}
              </p>
              <footer class="vc-node-foot">
                <button
                  type="button"
                  class="vc-port"
                  :aria-label="`Connect from ${node.title}`"
                  :data-testid="`connect-${node.id}-btn`"
                  @click.stop="onConnectPortClick(node.id)"
                >
                  ⬤ Connect
                </button>
                <button
                  type="button"
                  class="vc-btn vc-btn--ghost vc-btn--sm vc-btn--danger"
                  :aria-label="`Delete ${node.title}`"
                  :data-testid="`delete-${node.id}-btn`"
                  @click.stop="deleteNode(node.id)"
                >
                  Delete
                </button>
                <button
                  v-if="node.kind === 'shot'"
                  type="button"
                  class="vc-btn vc-btn--amber vc-btn--sm"
                  :data-testid="`regenerate-${node.id}-btn`"
                  @click.stop="regenerateShot(node.id)"
                >
                  ↻ Regenerate this shot
                </button>
                <button
                  v-else
                  type="button"
                  class="vc-btn vc-btn--ghost vc-btn--sm"
                  :data-testid="`generate-${node.id}-btn`"
                  @click.stop="requestGeneration(node.id)"
                >
                  Generate
                </button>
              </footer>
            </article>
          </div>
          <p v-if="connectingFromId" class="vc-link-hint" data-testid="link-hint">
            Linking from {{ nodeTitle(connectingFromId) }} — click a target node, or click empty canvas to cancel.
          </p>
          <p v-if="nodes.length === 0" class="vc-canvas-empty">Canvas is empty — add a Script node to start.</p>
        </div>

        <!-- Storyboard strip -->
        <div class="vc-storyboard" data-testid="storyboard">
          <div class="vc-storyboard-head">
            <h3 class="vc-panel-title">Storyboard</h3>
            <span class="vc-storyboard-count">{{ shotNodes.length }} shots · {{ formatTimecode(totalDurationSec) }} total</span>
          </div>
          <div class="vc-storyboard-strip">
            <article
              v-for="(shot, shotIndex) in shotNodes"
              :key="shot.id"
              class="vc-board-panel"
              :class="{ 'is-focused': shot.id === focusedNodeId, [`is-${shot.status}`]: true }"
              :data-testid="`storyboard-panel-${shot.id}`"
              role="button"
              tabindex="0"
              @click="focusNode(shot.id)"
              @keydown.enter="focusNode(shot.id)"
            >
              <span class="vc-board-thumb" :class="{ 'is-generating': shot.status === 'generating' }" aria-hidden="true">{{ shot.shotNumber ?? '·' }}</span>
              <span class="vc-board-body">
                <span class="vc-board-title">Shot {{ shot.shotNumber ?? '—' }} · {{ shot.camera ?? '—' }}</span>
                <span class="vc-board-meta">
                  <span class="vc-timecode">{{ formatTimecode(shot.durationSec ?? 0) }}</span>
                  <span>{{ shot.status }}</span>
                  <span>{{ t('videoCanvas.x127') }} {{ shotIndex + 1 }} / {{ shotNodes.length }} {{ t('videoCanvas.x128') }}</span>
                </span>
                <span class="vc-board-actions">
                  <button
                    type="button"
                    class="vc-board-copy"
                    :data-testid="`copy-step-${shot.id}-btn`"
                    @click.stop="copyStep(shot.id)"
                  >{{ copiedStepId === shot.id ? '\u5df2\u590d\u5236' : copyFailedId === shot.id ? '\u526a\u8d34\u677f\u4e0d\u53ef\u7528' : '\u590d\u5236\u8be5\u6b65' }}</button>
                </span>
              </span>
            </article>
            <p v-if="shotNodes.length === 0" class="vc-board-empty">
              No shots yet — add Shot nodes on the canvas and they will appear here.
            </p>
          </div>
        </div>
      </div>

      <!-- ── Right rail: inspector + export ───────────────────── -->
      <aside class="vc-rail vc-rail--right">
        <div class="vc-panel vc-inspector" data-testid="inspector">
          <h3 class="vc-panel-title">Inspector</h3>
          <template v-if="selectedNode">
            <p class="vc-inspector-kind">{{ kindLabels[selectedNode.kind] }} · {{ selectedNode.status }}</p>
            <h4 class="vc-inspector-title">{{ selectedNode.title }}</h4>
            <label class="vc-field">
              <span class="vc-field-label">Prompt</span>
              <textarea
                class="vc-field-input"
                rows="4"
                :value="selectedNode.prompt"
                data-testid="inspector-prompt"
                @input="updateSelectedPrompt(($event.target as HTMLTextAreaElement).value)"
              />
            </label>
            <label v-if="selectedNode.kind === 'shot'" class="vc-field">
              <span class="vc-field-label">Camera</span>
              <input
                class="vc-field-input"
                :value="selectedNode.camera ?? ''"
                data-testid="inspector-camera"
                @input="updateSelectedCamera(($event.target as HTMLInputElement).value)"
              />
            </label>
            <label v-if="selectedNode.kind === 'shot'" class="vc-field">
              <span class="vc-field-label">Duration (seconds)</span>
              <input
                class="vc-field-input"
                type="number"
                min="1"
                max="60"
                :value="selectedNode.durationSec ?? 4"
                data-testid="inspector-duration"
                @input="updateSelectedDuration(Number(($event.target as HTMLInputElement).value))"
              />
            </label>
            <p class="vc-inspector-assets">
              Assets: {{ selectedNode.assets.length ? selectedNode.assets.join(', ') : 'none yet' }}
            </p>
            <div v-if="selectedNodeLinks.length" class="vc-inspector-links" data-testid="inspector-links">
              <p class="vc-field-label">Links</p>
              <p
                v-for="link in selectedNodeLinks"
                :key="link.id"
                class="vc-link-row"
              >
                <span>{{ nodeTitle(link.from) }} → {{ nodeTitle(link.to) }}</span>
                <button
                  type="button"
                  class="vc-btn vc-btn--ghost vc-btn--sm vc-btn--danger"
                  :data-testid="`delete-link-${link.id}-btn`"
                  @click="deleteLink(link.id)"
                >
                  Delete link
                </button>
              </p>
            </div>
            <button
              type="button"
              class="vc-btn vc-btn--ghost vc-btn--danger"
              data-testid="delete-selected-node-btn"
              @click="deleteNode(selectedNode.id)"
            >
              Delete node
            </button>
            <p class="vc-inspector-note">
              Generation is not run by this canvas. “Generate” only emits a
              <code>request-generation</code> event for the host to hand to the existing
              skill / MCP call — no media is invented here.
            </p>
          </template>
          <p v-else class="vc-inspector-empty">Select a node to edit its prompt, camera and duration.</p>
        </div>

        <!-- Export panel -->
        <div class="vc-panel vc-export" data-testid="export-panel">
          <h3 class="vc-panel-title">Export</h3>
          <p class="vc-export-status" data-testid="export-status">
            Status: <strong>{{ exportState.status }}</strong>
          </p>
          <p v-if="exportState.fileName" class="vc-export-file" data-testid="export-file">
            Output: {{ exportState.fileName }}
          </p>
          <p v-if="exportState.error" class="vc-export-error" data-testid="export-error">{{ exportState.error }}</p>
          <p v-else class="vc-export-note">
            {{ readyShotCount }} of {{ shotNodes.length }} shots are ready.
            Only real, completed outputs are ever shown as ready.
          </p>
          <div class="vc-export-actions">
            <button
              type="button"
              class="vc-btn vc-btn--amber"
              data-testid="export-queue-btn"
              @click="queueExport"
            >
              Queue export
            </button>
            <button
              type="button"
              class="vc-btn vc-btn--ghost"
              data-testid="export-fail-btn"
              @click="markExportFailed('Export failed — no output was produced.')"
            >
              Simulate failure
            </button>
          </div>
          <p class="vc-export-honest">
            Honest states only: queued / generating / ready / failed.
            Nothing is presented as a finished video until the host reports a real file.
          </p>
        </div>
      </aside>
    </div>

    <!-- ── Timeline ───────────────────────────────────────────── -->
    <footer class="vc-timeline" data-testid="timeline">
      <div class="vc-timeline-head">
        <h3 class="vc-panel-title">Timeline</h3>
        <div class="vc-transport">
          <button
            type="button"
            class="vc-btn vc-btn--ghost vc-btn--sm"
            data-testid="play-btn"
            @click="togglePlay"
          >
            {{ isPlaying ? '⏸ Pause' : '▶ Play' }}
          </button>
          <span class="vc-timecode" data-testid="playhead-timecode">{{ formatTimecode(playheadSec) }} / {{ formatTimecode(totalDurationSec) }}</span>
          <span class="vc-timeline-note">Playhead preview only — no media is played or rendered by this layer.</span>
        </div>
      </div>
      <div class="vc-tracks" data-testid="tracks" @click="onTracksClick">
        <div
          v-for="track in timelineTracks"
          :key="track.id"
          class="vc-track"
          :data-testid="`track-${track.id}`"
        >
          <span class="vc-track-label">{{ track.label }}</span>
          <div class="vc-track-lane">
            <div
              v-for="clip in track.clips"
              :key="clip.id"
              class="vc-clip"
              :class="`vc-clip--${track.id}`"
              :style="{ left: `${clip.startSec * pxPerSec}px`, width: `${Math.max(24, clip.durationSec * pxPerSec)}px` }"
              :data-testid="`clip-${clip.id}`"
              :title="`${clip.label} · ${formatTimecode(clip.durationSec)}`"
            >
              <span class="vc-trim vc-trim--left" aria-hidden="true" title="Trim handle (visual only)" />
              <span class="vc-clip-label">{{ clip.label }}</span>
              <span class="vc-trim vc-trim--right" aria-hidden="true" title="Trim handle (visual only)" />
            </div>
          </div>
        </div>
        <div class="vc-playhead" :style="{ left: `calc(96px + ${playheadSec * pxPerSec}px)` }" data-testid="playhead" aria-hidden="true" />
      </div>
    </footer>
  </section>
</template>

<script setup lang="ts">
import { computed, onBeforeUnmount, reactive, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'

const { t } = useI18n()

/* ── Types ─────────────────────────────────────────────────── */

export type NodeKind = 'script' | 'character' | 'scene' | 'shot' | 'audio' | 'edit'
export type NodeStatus = 'draft' | 'ready' | 'generating' | 'failed'
/** Export is idle only before anything is queued; once queued it is
 *  queued / generating / ready / failed — never “ready” without a real file. */
export type ExportStatus = 'idle' | 'queued' | 'generating' | 'ready' | 'failed'
export type TurnaroundSlot = 'front' | 'side' | 'back'

export interface VideoNode {
  id: string
  kind: NodeKind
  title: string
  x: number
  y: number
  prompt: string
  status: NodeStatus
  /** Asset *labels* (e.g. “shot-03 reference frame”), never media URLs
   *  invented by this component. Empty until the host adds a real asset. */
  assets: string[]
  camera?: string
  durationSec?: number
  shotNumber?: number
}

export interface CanvasLink {
  id: string
  from: string
  to: string
}

export interface CharacterSheet {
  locked: boolean
  turnarounds: Record<TurnaroundSlot, string | null>
}

export interface ExportState {
  status: ExportStatus
  fileName: string | null
  error: string | null
}

export interface TimelineClip {
  id: string
  label: string
  startSec: number
  durationSec: number
}

export interface TimelineTrack {
  id: 'video' | 'audio' | 'subtitles'
  label: string
  clips: TimelineClip[]
}

export interface VideoCanvasProps {
  projectTitle?: string
  initialNodes?: VideoNode[]
  initialLinks?: CanvasLink[]
  /** Restored character sheet (A-07): three turnaround references + lock.
   *  Absent / malformed → the default empty, unlocked sheet. */
  initialCharacter?: CharacterSheet
  /** Pixels per second on the timeline. */
  pxPerSec?: number
}

const props = withDefaults(defineProps<VideoCanvasProps>(), {
  projectTitle: 'Untitled project',
  initialNodes: undefined,
  initialLinks: undefined,
  initialCharacter: undefined,
  pxPerSec: 28,
})

const emit = defineEmits<{
  (e: 'request-generation', payload: { nodeId: string; kind: NodeKind; prompt: string }): void
  (e: 'regenerate-requested', payload: { nodeId: string }): void
  (e: 'export-requested', payload: { readyShotIds: string[] }): void
  (e: 'node-focus', payload: { nodeId: string }): void
  (e: 'link-created', payload: CanvasLink): void
  (e: 'project-changed', payload: { nodes: VideoNode[]; links: CanvasLink[]; character: CharacterSheet }): void
}>()

/* ── Constants ─────────────────────────────────────────────── */

const NODE_W = 232
const NODE_H = 168
const nodeKinds: NodeKind[] = ['script', 'character', 'scene', 'shot', 'audio', 'edit']
const turnaroundSlots: TurnaroundSlot[] = ['front', 'side', 'back']

const kindLabels: Record<NodeKind, string> = {
  script: 'Script',
  character: 'Character',
  scene: 'Scene',
  shot: 'Shot',
  audio: 'Audio',
  edit: 'Edit',
}

const kindHints: Record<NodeKind, string> = {
  script: 'Beats & dialogue',
  character: 'Design & reference',
  scene: 'Location & mood',
  shot: 'Camera & duration',
  audio: 'Music & sound',
  edit: 'Cut & assembly',
}

const defaultPrompts: Record<NodeKind, string> = {
  script: '',
  character: '',
  scene: '',
  shot: '',
  audio: '',
  edit: '',
}

let idCounter = 0
function nextId(prefix: string): string {
  idCounter += 1
  return `${prefix}-${Date.now().toString(36)}-${idCounter}`
}

/** Seed project: script → character → scene → two shots → audio → edit.
 *  All nodes start as `draft` with no assets — nothing is faked as done. */
function seedNodes(): VideoNode[] {
  return [
    { id: 'node-script-1', kind: 'script', title: 'Opening scene', x: 24, y: 24, prompt: 'A quiet morning. The doll wakes, stretches, and opens the workshop shutters.', status: 'draft', assets: [] },
    { id: 'node-character-1', kind: 'character', title: 'Momo — lead character', x: 304, y: 24, prompt: 'Original doll companion: soft cream, round, blush cheeks. Same design in every shot.', status: 'draft', assets: [] },
    { id: 'node-scene-1', kind: 'scene', title: 'Workshop interior', x: 584, y: 24, prompt: 'Warm workshop, amber lamp light, shelves of tools. Cozy, work-ready.', status: 'draft', assets: [] },
    { id: 'node-shot-1', kind: 'shot', title: 'Shot 1 — waking up', x: 304, y: 248, prompt: 'Wide shot, slow push-in on Momo waking.', status: 'draft', assets: [], camera: 'Wide · slow push-in', durationSec: 4, shotNumber: 1 },
    { id: 'node-shot-2', kind: 'shot', title: 'Shot 2 — shutters open', x: 584, y: 248, prompt: 'Medium shot, light spills in as the shutters open.', status: 'draft', assets: [], camera: 'Medium · static', durationSec: 5, shotNumber: 2 },
    { id: 'node-audio-1', kind: 'audio', title: 'Gentle score', x: 864, y: 248, prompt: 'Soft piano, warm and unhurried.', status: 'draft', assets: [] },
    { id: 'node-edit-1', kind: 'edit', title: 'Assembly', x: 584, y: 472, prompt: 'Cut shots 1–2 together, fade in from black.', status: 'draft', assets: [] },
  ]
}

function seedLinks(): CanvasLink[] {
  return [
    { id: 'link-1', from: 'node-script-1', to: 'node-character-1' },
    { id: 'link-2', from: 'node-character-1', to: 'node-scene-1' },
    { id: 'link-3', from: 'node-scene-1', to: 'node-shot-1' },
    { id: 'link-4', from: 'node-shot-1', to: 'node-shot-2' },
    { id: 'link-5', from: 'node-shot-2', to: 'node-audio-1' },
    { id: 'link-6', from: 'node-shot-2', to: 'node-edit-1' },
  ]
}

/* ── Reactive store (local only — no backend calls) ────────── */

const nodes = reactive<VideoNode[]>(
  // Plain copy, not structuredClone: props arrive as reactive proxies
  // in tests / host apps, and structuredClone throws DataCloneError on them.
  props.initialNodes
    ? props.initialNodes.map((n) => ({ ...n, assets: [...n.assets] }))
    : seedNodes(),
)
const links = reactive<CanvasLink[]>(
  props.initialLinks ? props.initialLinks.map((l) => ({ ...l })) : seedLinks(),
)
/** Restored character sheet (A-07): only a well-shaped value is trusted;
 *  anything else falls back to the default empty, unlocked sheet so a
 *  corrupt stored card can never break the canvas. */
function isValidCharacter(value: unknown): value is CharacterSheet {
  if (!value || typeof value !== 'object') return false
  const c = value as Record<string, unknown>
  if (typeof c.locked !== 'boolean') return false
  const t = c.turnarounds as Record<string, unknown> | null
  if (!t || typeof t !== 'object') return false
  return turnaroundSlots.every((slot) => t[slot] === null || typeof t[slot] === 'string')
}
function defaultCharacter(): CharacterSheet {
  return { locked: false, turnarounds: { front: null, side: null, back: null } }
}

const character = reactive<CharacterSheet>(
  isValidCharacter(props.initialCharacter)
    ? { locked: props.initialCharacter.locked, turnarounds: { ...props.initialCharacter.turnarounds } }
    : defaultCharacter(),
)
/* ── Project change notifications (host persistence) ──────── */
/** Emit a plain (non-reactive) snapshot whenever nodes, links or the
 *  character sheet change, so the host (ModesView) can persist the
 *  project. No `immediate`: the initial seed / restored project must NOT
 *  be re-emitted on mount, or the host would overwrite a stored project
 *  with the seed. Debouncing the write is the host's job — this emit is
 *  cheap. */
watch(
  () => [nodes, links, character],
  () => {
    emit('project-changed', {
      // Plain copies, not structuredClone: props arrive as reactive
      // proxies in tests / host apps, and structuredClone throws
      // DataCloneError on them (same reason as the props copy above).
      nodes: nodes.map((n) => ({ ...n, assets: [...n.assets] })),
      links: links.map((l) => ({ ...l })),
      character: { locked: character.locked, turnarounds: { ...character.turnarounds } },
    })
  },
  { deep: true },
)
const exportState = reactive<ExportState>({ status: 'idle', fileName: null, error: null })

const focusedNodeId = ref<string | null>(null)
const showSteps = ref(false)
const copiedStepId = ref<string | null>(null)
const copyFailedId = ref<string | null>(null)
const selectedNodeId = ref<string | null>(null)
const connectingFromId = ref<string | null>(null)
const panX = ref(0)
const panY = ref(0)
const playheadSec = ref(0)
const isPlaying = ref(false)

let playTimer: ReturnType<typeof setInterval> | null = null
let drag: { nodeId: string; offsetX: number; offsetY: number } | null = null

/* ── Derived state ─────────────────────────────────────────── */

const selectedNode = computed(() => nodes.find((n) => n.id === selectedNodeId.value) ?? null)
/** Links touching the selected node (A-06): the inspector lists them so a
 *  link can be deleted without hunting for it on the canvas — the SVG
 *  edges themselves are pointer-events: none. */
const selectedNodeLinks = computed(() =>
  selectedNodeId.value
    ? links.filter((l) => l.from === selectedNodeId.value || l.to === selectedNodeId.value)
    : [],
)
const shotNodes = computed(() =>
  nodes.filter((n) => n.kind === 'shot').slice().sort((a, b) => (a.shotNumber ?? 0) - (b.shotNumber ?? 0)),
)
const readyShotCount = computed(() => shotNodes.value.filter((n) => n.status === 'ready').length)
const totalDurationSec = computed(() =>
  shotNodes.value.reduce((sum, n) => sum + (n.durationSec ?? 0), 0),
)
const pxPerSec = computed(() => props.pxPerSec)

/** First shot currently generating, if any — drives the status line. */
const generatingShot = computed(() => shotNodes.value.find((n) => n.status === 'generating') ?? null)

/** Level 1/2 status: one sentence, nothing more (ref #2). */
const generationStatus = computed(() => {
  if (generatingShot.value) {
    return `\u6b63\u5728\u751f\u6210\u7b2c ${generatingShot.value.shotNumber ?? '\u2014'} \u955c \u00b7 ${generatingShot.value.title}`
  }
  if (shotNodes.value.length === 0) return '\u5c31\u7eea \u2014 \u9009\u4e00\u4e2a\u8282\u70b9\u5f00\u59cb\u751f\u6210'
  return `\u5df2\u5c31\u7eea ${readyShotCount.value} / ${shotNodes.value.length} \u955c`
})

function toggleSteps(): void {
  showSteps.value = !showSteps.value
}

/** Copy one trajectory step's prompt. Honest clipboard handling:
 *  success is only reported when the clipboard write resolves;
 *  without a clipboard (e.g. tests, some embeds) the card says so. */
function copyStep(id: string): void {
  const node = nodeById(id)
  if (!node) return
  copiedStepId.value = null
  copyFailedId.value = null
  const clipboard = (navigator as Navigator & { clipboard?: Clipboard }).clipboard
  if (clipboard?.writeText) {
    clipboard.writeText(node.prompt || node.title).then(
      () => { copiedStepId.value = id },
      () => { copyFailedId.value = id },
    )
  } else {
    copyFailedId.value = id
  }
}

const canvasTransform = computed(() => ({
  transform: `translate(${panX.value}px, ${panY.value}px)`,
}))

function nodeById(id: string): VideoNode | undefined {
  return nodes.find((n) => n.id === id)
}
function nodeTitle(id: string): string {
  return nodeById(id)?.title ?? id
}

/** SVG bezier edges: right port of source → left port of target. */
const edges = computed(() =>
  links
    .map((link) => {
      const from = nodeById(link.from)
      const to = nodeById(link.to)
      if (!from || !to) return null
      const x1 = from.x + NODE_W
      const y1 = from.y + NODE_H / 2
      const x2 = to.x
      const y2 = to.y + NODE_H / 2
      const mx = (x1 + x2) / 2
      return {
        id: link.id,
        path: `M ${x1} ${y1} C ${mx} ${y1}, ${mx} ${y2}, ${x2} ${y2}`,
        isFocused: link.from === focusedNodeId.value || link.to === focusedNodeId.value,
      }
    })
    .filter((e): e is NonNullable<typeof e> => e !== null),
)

const timelineTracks = computed<TimelineTrack[]>(() => {
  let cursor = 0
  const videoClips: TimelineClip[] = shotNodes.value.map((shot) => {
    const clip = { id: `clip-${shot.id}`, label: `Shot ${shot.shotNumber ?? '—'}`, startSec: cursor, durationSec: shot.durationSec ?? 4 }
    cursor += shot.durationSec ?? 4
    return clip
  })
  const audioClips: TimelineClip[] = nodes
    .filter((n) => n.kind === 'audio')
    .map((n) => ({ id: `clip-${n.id}`, label: n.title, startSec: 0, durationSec: totalDurationSec.value || 4 }))
  const subtitleClips: TimelineClip[] = shotNodes.value.map((shot, i) => ({
    id: `clip-sub-${shot.id}`,
    label: shot.prompt ? shot.prompt.slice(0, 28) : `Shot ${shot.shotNumber ?? i + 1}`,
    startSec: videoClips[i]?.startSec ?? 0,
    durationSec: shot.durationSec ?? 4,
  }))
  return [
    { id: 'video', label: 'Video', clips: videoClips },
    { id: 'audio', label: 'Audio', clips: audioClips },
    { id: 'subtitles', label: 'Subtitles', clips: subtitleClips },
  ]
})

/* ── Helpers ───────────────────────────────────────────────── */

function formatTimecode(totalSeconds: number): string {
  const s = Math.max(0, Math.floor(totalSeconds))
  const mm = String(Math.floor(s / 60)).padStart(2, '0')
  const ss = String(s % 60).padStart(2, '0')
  return `${mm}:${ss}`
}

/* ── Node operations ───────────────────────────────────────── */

function addNode(kind: NodeKind): VideoNode {
  const count = nodes.filter((n) => n.kind === kind).length
  const node: VideoNode = {
    id: nextId(`node-${kind}`),
    kind,
    title: `${kindLabels[kind]} ${count + 1}`,
    x: 24 + (nodes.length % 4) * 280,
    y: 24 + Math.floor(nodes.length / 4) * 224,
    prompt: defaultPrompts[kind],
    status: 'draft',
    assets: [],
    ...(kind === 'shot'
      ? { camera: 'Medium · static', durationSec: 4, shotNumber: shotNodes.value.length + 1 }
      : {}),
  }
  nodes.push(node)
  selectNode(node.id)
  return node
}

function selectNode(id: string): void {
  selectedNodeId.value = id
  if (connectingFromId.value && connectingFromId.value !== id) {
    createLink(connectingFromId.value, id)
  }
}

function focusNode(id: string): void {
  const node = nodeById(id)
  if (!node) return
  focusedNodeId.value = id
  selectedNodeId.value = id
  // Centre the node in the visible canvas area (best effort; no scrolling of the page).
  panX.value = Math.min(0, 320 - node.x)
  panY.value = Math.min(0, 160 - node.y)
  emit('node-focus', { nodeId: id })
}
/** Storyboard panels focus their shot node. Alias kept for readability in tests. */
function focusShot(id: string): void {
  focusNode(id)
}

function resetView(): void {
  panX.value = 0
  panY.value = 0
  focusedNodeId.value = null
}

/* ── Linking (click-to-connect) ────────────────────────────── */

function toggleLinkMode(): void {
  connectingFromId.value = connectingFromId.value ? null : selectedNodeId.value
}

function onConnectPortClick(id: string): void {
  if (connectingFromId.value === id) {
    connectingFromId.value = null
    return
  }
  if (connectingFromId.value) {
    createLink(connectingFromId.value, id)
    return
  }
  connectingFromId.value = id
}

function createLink(from: string, to: string): CanvasLink | null {
  if (from === to) return null
  if (!nodeById(from) || !nodeById(to)) return null
  const existing = links.find((l) => l.from === from && l.to === to)
  if (existing) {
    connectingFromId.value = null
    return existing
  }
  const link: CanvasLink = { id: nextId('link'), from, to }
  links.push(link)
  connectingFromId.value = null
  emit('link-created', link)
  return link
}

/* ── Deleting (A-06) ───────────────────────────────────────── */
/**
 * Delete one node and every link touching it — a link is only meaningful
 * between two live nodes, so dangling edges are removed rather than left
 * behind. Selection / focus / link-source pointing at the node are
 * cleared with it. Shot numbers stay stable: deleting a shot leaves a
 * gap instead of renumbering surviving shots (their numbers are
 * referenced by the storyboard, the timeline and in-flight generation).
 * The reactive mutation flows through the existing `project-changed`
 * watch, so the host persists the deletion like any other change.
 */
function deleteNode(id: string): boolean {
  const index = nodes.findIndex((n) => n.id === id)
  if (index === -1) return false
  nodes.splice(index, 1)
  for (let i = links.length - 1; i >= 0; i -= 1) {
    if (links[i].from === id || links[i].to === id) links.splice(i, 1)
  }
  if (selectedNodeId.value === id) selectedNodeId.value = null
  if (focusedNodeId.value === id) focusedNodeId.value = null
  if (connectingFromId.value === id) connectingFromId.value = null
  return true
}

/** Delete one link. Returns false when the id does not exist. */
function deleteLink(id: string): boolean {
  const index = links.findIndex((l) => l.id === id)
  if (index === -1) return false
  links.splice(index, 1)
  return true
}

function onCanvasBackgroundClick(): void {
  connectingFromId.value = null
}

/* ── Dragging ──────────────────────────────────────────────── */

function onNodePointerDown(event: PointerEvent, node: VideoNode): void {
  drag = { nodeId: node.id, offsetX: event.clientX - node.x, offsetY: event.clientY - node.y }
  ;(event.target as HTMLElement).setPointerCapture?.(event.pointerId)
}

function onCanvasPointerMove(event: PointerEvent): void {
  if (!drag) return
  const node = nodeById(drag.nodeId)
  if (!node) return
  node.x = Math.max(0, event.clientX - drag.offsetX - panX.value)
  node.y = Math.max(0, event.clientY - drag.offsetY - panY.value)
}

function onCanvasPointerUp(): void {
  drag = null
}

/* ── Generation — request only, never faked ────────────────── */

function requestGeneration(id: string): void {
  const node = nodeById(id)
  if (!node) return
  node.status = 'generating'
  // No assets are invented here. The host reports real results back
  // (via markNodeReady / markNodeFailed) when the skill/MCP call returns.
  emit('request-generation', { nodeId: id, kind: node.kind, prompt: node.prompt })
}

/**
 * Regenerate ONE shot. Only that node is reset: its status returns to
 * `draft` and its own assets are cleared. Linked nodes — script,
 * character, scene, neighbouring shots, audio, edit — are untouched:
 * their status, prompt and assets are never modified here.
 */
function regenerateShot(id: string): VideoNode | null {
  const node = nodeById(id)
  if (!node || node.kind !== 'shot') return null
  node.status = 'draft'
  node.assets = []
  // Deliberately NOT touching: node.prompt, node.camera, node.durationSec,
  // node.shotNumber, node position, links, or any other node.
  emit('regenerate-requested', { nodeId: id })
  return node
}

/** Host-reported results — the only way a node becomes `ready`/`failed`. */
function markNodeReady(id: string, assets: string[]): void {
  const node = nodeById(id)
  if (!node) return
  node.status = 'ready'
  node.assets = [...assets]
}
function markNodeFailed(id: string): void {
  const node = nodeById(id)
  if (!node) return
  node.status = 'failed'
}
/**
 * Host-reported "generating": the regenerate path needs it, because
 * regenerateShot() resets the node to `draft` and only emits
 * `regenerate-requested` — without this the node would look idle while
 * the host is actually generating. Fresh Generate already sets
 * `generating` inside requestGeneration(); calling this again is a no-op
 * state-wise, so the host calls it uniformly for both paths.
 */
function markNodeGenerating(id: string): void {
  const node = nodeById(id)
  if (!node) return
  node.status = 'generating'
}
function addAsset(id: string, assetLabel: string): void {
  const node = nodeById(id)
  if (!node || !assetLabel.trim()) return
  node.assets.push(assetLabel.trim())
}

/* ── Inspector edits ───────────────────────────────────────── */

function updateSelectedPrompt(value: string): void {
  if (selectedNode.value) selectedNode.value.prompt = value
}
function updateSelectedCamera(value: string): void {
  if (selectedNode.value) selectedNode.value.camera = value
}
function updateSelectedDuration(value: number): void {
  if (!selectedNode.value) return
  selectedNode.value.durationSec = Number.isFinite(value) && value > 0 ? Math.min(60, value) : 4
}

/* ── Character sheet ───────────────────────────────────────── */

function setTurnaround(slot: TurnaroundSlot, label: string): void {
  if (character.locked) return
  character.turnarounds[slot] = label
}
function toggleCharacterLock(): void {
  character.locked = !character.locked
}

/* ── Export — honest states only ───────────────────────────── */

function queueExport(): void {
  const readyIds = shotNodes.value.filter((n) => n.status === 'ready').map((n) => n.id)
  if (readyIds.length === 0) {
    exportState.status = 'failed'
    exportState.fileName = null
    exportState.error = 'Nothing ready to export — mark at least one shot ready first.'
    return
  }
  exportState.status = 'queued'
  exportState.fileName = null
  exportState.error = null
  emit('export-requested', { readyShotIds: readyIds })
}
function setExportStatus(status: ExportStatus, fileName: string | null = null, error: string | null = null): void {
  // `ready` is only honest with a real output file name.
  if (status === 'ready' && !fileName) return
  exportState.status = status
  exportState.fileName = fileName
  exportState.error = error
}
function markExportReady(fileName: string): void {
  setExportStatus('ready', fileName, null)
}
function markExportFailed(error: string): void {
  setExportStatus('failed', null, error)
}

/* ── Timeline transport (playhead preview only) ────────────── */

function togglePlay(): void {
  if (isPlaying.value) {
    stopPlayback()
    return
  }
  if (totalDurationSec.value === 0) return
  if (playheadSec.value >= totalDurationSec.value) playheadSec.value = 0
  isPlaying.value = true
  playTimer = setInterval(() => {
    playheadSec.value += 0.25
    if (playheadSec.value >= totalDurationSec.value) stopPlayback()
  }, 250)
}
function stopPlayback(): void {
  isPlaying.value = false
  if (playTimer) {
    clearInterval(playTimer)
    playTimer = null
  }
}
function onTracksClick(event: MouseEvent): void {
  const lane = (event.currentTarget as HTMLElement).querySelector('.vc-track-lane')
  if (!lane) return
  const rect = lane.getBoundingClientRect()
  const seconds = Math.max(0, Math.min(totalDurationSec.value, (event.clientX - rect.left) / pxPerSec.value))
  playheadSec.value = seconds
}

onBeforeUnmount(() => stopPlayback())

defineExpose({
  nodes,
  links,
  character,
  exportState,
  focusedNodeId,
  selectedNodeId,
  playheadSec,
  showSteps,
  copiedStepId,
  copyFailedId,
  generatingShot,
  generationStatus,
  toggleSteps,
  copyStep,
  shotNodes,
  addNode,
  selectNode,
  deleteNode,
  deleteLink,
  focusNode,
  focusShot,
  createLink,
  regenerateShot,
  requestGeneration,
  markNodeReady,
  markNodeFailed,
  markNodeGenerating,
  addAsset,
  setTurnaround,
  toggleCharacterLock,
  queueExport,
  setExportStatus,
  markExportReady,
  markExportFailed,
  formatTimecode,
})
</script>

<style scoped>
/* Dark studio · warm amber · dense professional grid.
   Deliberately unlike Coding (cool slate/mint) and Office (light paper). */
.video-canvas {
  --vc-mono: ui-monospace, 'SF Mono', 'Cascadia Code', Menlo, Consolas, monospace;
  container-type: inline-size;
  display: flex;
  flex-direction: column;
  height: 100%;
  min-height: 640px;
  background: var(--vc-bg);
  color: var(--vc-text);
  font-family: system-ui, -apple-system, 'Segoe UI', sans-serif;
  font-size: 13px;
  border: 1px solid var(--vc-line);
  border-radius: var(--radius-md);
  overflow: hidden;
}

.vc-eyebrow,
.vc-panel-title,
.vc-node-kind,
.vc-track-label,
.vc-turnaround-label,
.vc-field-label {
  text-transform: uppercase;
  letter-spacing: 0.12em;
  font-size: 11px;
  font-weight: 700;
  color: var(--vc-muted);
}

.vc-timecode {
  font-family: var(--vc-mono);
  font-size: 11px;
  color: var(--vc-amber);
  letter-spacing: 0.04em;
}

/* Header */
/* Scrim header (ref #5): flat translucent surface, no decorative
   gradient, no divider rule — content fades under it. */
.vc-header {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: var(--sp-4);
  padding: var(--sp-4) var(--sp-4) var(--sp-3);
  background: var(--vc-scrim);
  backdrop-filter: blur(20px) saturate(180%);
  -webkit-backdrop-filter: blur(20px) saturate(180%);
}
/* Generation status bar (ref #2): the single status outlet. */
.vc-statusbar {
  border-bottom: 1px solid var(--vc-line);
  background: var(--vc-toolbar);
  padding: var(--sp-2) var(--sp-3);
}
.vc-status {
  display: inline-flex;
  align-items: center;
  gap: var(--sp-2);
  border: 1px solid transparent;
  border-radius: 999px;
  background: transparent;
  color: var(--vc-muted);
  font: inherit;
  font-size: 12px;
  padding: var(--sp-1) var(--sp-3) var(--sp-1) var(--sp-2);
  cursor: pointer;
}
.vc-status:hover { border-color: var(--vc-line); }
.vc-status.is-working { color: var(--vc-amber); background: var(--vc-amber-soft); }
.vc-status-dot {
  width: 8px; height: 8px; flex-shrink: 0;
  border-radius: 999px; background: var(--vc-muted);
}
.vc-status-dot.is-working {
  background: var(--vc-amber);
  animation: vc-breathe var(--dur-ambient-2400) ease-in-out infinite;
}
@keyframes vc-breathe {
  0%, 100% { opacity: 0.45; transform: scale(0.85); }
  50% { opacity: 1; transform: scale(1.15); }
}
.vc-status-caret { font-size: 11px; opacity: 0.7; }
.vc-steps { display: flex; flex-direction: column; gap: var(--sp-1); margin-top: var(--sp-2); }
.vc-step {
  display: flex; align-items: center; gap: var(--sp-2);
  background: var(--vc-panel); border: 1px solid var(--vc-line); border-radius: var(--radius-sm);
  padding: var(--sp-2) var(--sp-3); color: var(--vc-text); font: inherit; font-size: 12px;
  cursor: pointer; text-align: left;
}
.vc-step:hover { border-color: var(--vc-amber); }
.vc-step-mark { color: var(--vc-amber); font-family: var(--vc-mono); width: 14px; text-align: center; }
.vc-step-label { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.vc-step-status { color: var(--vc-muted); font-family: var(--vc-mono); font-size: 11px; }
.vc-steps-empty { color: var(--vc-muted); font-size: 12px; margin: var(--sp-1) 0; }
.vc-title { margin: 2px 0; font-size: var(--fs-md); font-weight: 650; letter-spacing: -0.01em; }
.vc-subtitle { margin: 0; color: var(--vc-muted); font-size: 12px; }
.vc-header-actions { display: flex; align-items: center; gap: var(--sp-2); flex-shrink: 0; }
.vc-count { color: var(--vc-muted); font-family: var(--vc-mono); font-size: 11px; }

.vc-btn {
  border: 1px solid var(--vc-line);
  background: var(--vc-panel-2);
  color: var(--vc-text);
  border-radius: var(--radius-sm);
  padding: 7px 12px;
  font: inherit;
  cursor: pointer;
}
.vc-btn:hover { border-color: var(--vc-amber); }
.vc-btn--amber { background: var(--vc-amber); border-color: var(--vc-amber); color: var(--vc-amber-ink); font-weight: 650; }
.vc-btn--amber:hover { filter: brightness(1.08); }
.vc-btn--ghost { background: transparent; }
.vc-btn--sm { padding: var(--sp-1) var(--sp-2); font-size: 12px; }
.vc-btn.is-active { border-color: var(--vc-amber); background: var(--vc-amber-soft); color: var(--vc-amber); }

/* Body grid */
.vc-body {
  display: grid;
  grid-template-columns: 232px minmax(0, 1fr) 264px;
  gap: 0;
  flex: 1;
  min-height: 0;
}
.vc-rail { display: flex; flex-direction: column; gap: var(--sp-3); padding: var(--sp-3); overflow-y: auto; background: var(--vc-panel-deep); }
.vc-rail--left { border-right: 1px solid var(--vc-line); }
.vc-rail--right { border-left: 1px solid var(--vc-line); }
.vc-centre { display: flex; flex-direction: column; min-width: 0; min-height: 0; }

.vc-panel {
  background: var(--vc-panel);
  border: 1px solid var(--vc-line);
  border-radius: var(--radius-sm);
  padding: var(--sp-3);
}
.vc-panel-title { margin: 0 0 var(--sp-2); color: var(--vc-text); }
.vc-panel-head { display: flex; justify-content: space-between; align-items: center; }
.vc-panel-note, .vc-inspector-note, .vc-export-honest { color: var(--vc-muted); font-size: 11px; line-height: 1.5; }
.vc-lock { background: none; border: 1px solid var(--vc-line); color: var(--vc-text); border-radius: var(--radius-xs); padding: 3px 7px; font-size: 11px; cursor: pointer; }

/* Palette */
.vc-palette { display: grid; gap: var(--sp-2); }
.vc-palette-btn {
  display: flex; flex-direction: column; align-items: flex-start; gap: 1px;
  background: var(--vc-panel-2); border: 1px solid var(--vc-line); border-radius: var(--radius-sm);
  padding: var(--sp-2) var(--sp-3); color: var(--vc-text); cursor: pointer; text-align: left;
}
.vc-palette-btn:hover { border-color: var(--vc-amber); }
.vc-palette-kind { font-weight: 650; font-size: 12px; }
.vc-palette-hint { color: var(--vc-muted); font-size: 11px; }

/* Character sheet */
.vc-turnarounds { display: grid; grid-template-columns: repeat(3, 1fr); gap: var(--sp-2); margin-top: var(--sp-2); }
.vc-turnaround {
  border: 1px dashed var(--vc-line); border-radius: var(--radius-sm); padding: var(--sp-2) var(--sp-2);
  display: flex; flex-direction: column; gap: var(--sp-2); min-height: 84px; background: var(--vc-panel-2);
}
.vc-turnaround.is-empty { color: var(--vc-muted); }
.vc-turnaround-asset { font-size: 11px; line-height: 1.35; word-break: break-word; }
.vc-turnaround-empty { font-size: 11px; }
.vc-turnaround-set { background: none; border: 1px solid var(--vc-line); color: var(--vc-amber); border-radius: var(--radius-xs); padding: 3px 5px; font-size: 11px; cursor: pointer; }
.vc-lock-note { color: var(--vc-amber); font-size: 11px; }

/* Canvas */
.vc-canvas-wrap {
  position: relative;
  flex: 1;
  min-height: 340px;
  overflow: hidden;
  background-color: var(--vc-bg-deep);
  background-image:
    linear-gradient(var(--vc-grid-amber) 1px, transparent 1px),
    linear-gradient(90deg, var(--vc-grid-amber) 1px, transparent 1px),
    linear-gradient(var(--vc-grid-white) 1px, transparent 1px),
    linear-gradient(90deg, var(--vc-grid-white) 1px, transparent 1px);
  background-size: 120px 120px, 120px 120px, 24px 24px, 24px 24px;
}
.vc-canvas { position: relative; width: 1400px; height: 760px; }
.vc-edges { position: absolute; inset: 0; width: 100%; height: 100%; overflow: visible; pointer-events: none; }
.vc-edge { fill: none; stroke: var(--vc-edge-ink); stroke-width: 1.5; }
.vc-edge.is-focused { stroke: var(--vc-amber); stroke-width: 2; }
.vc-link-hint {
  position: absolute; left: 12px; bottom: 12px; margin: 0; padding: var(--sp-2) var(--sp-3);
  background: var(--vc-amber-soft); border: 1px solid var(--vc-amber); border-radius: var(--radius-sm); color: var(--vc-amber); font-size: 12px;
}
.vc-canvas-empty { position: absolute; inset: 0; display: grid; place-items: center; color: var(--vc-muted); }

.vc-node {
  position: absolute;
  width: 232px;
  min-height: 168px;
  background: var(--vc-panel);
  border: 1px solid var(--vc-line);
  border-left: 3px solid var(--vc-edge-ink);
  border-radius: var(--radius-sm);
  padding: var(--sp-3) var(--sp-3);
  cursor: grab;
  box-shadow: 0 6px 18px var(--shade-45);
}
.vc-node:active { cursor: grabbing; }
.vc-node.is-focused, .vc-node.is-selected { border-color: var(--vc-amber); box-shadow: 0 0 0 1px var(--vc-amber), 0 6px 18px var(--shade-45); }
.vc-node.is-link-source { border-color: var(--vc-amber); border-style: dashed; }
.vc-node--script { border-left-color: var(--vc-script); }
.vc-node--character { border-left-color: var(--vc-clay); }
.vc-node--scene { border-left-color: var(--vc-blue); }
.vc-node--shot { border-left-color: var(--vc-amber); }
.vc-node--audio { border-left-color: var(--vc-purple); }
.vc-node--edit { border-left-color: var(--vc-green); }
.vc-node-head { display: flex; justify-content: space-between; align-items: center; }
.vc-node-status { font-family: var(--vc-mono); font-size: 11px; text-transform: uppercase; letter-spacing: 0.08em; color: var(--vc-muted); }
.vc-node.is-ready .vc-node-status { color: var(--vc-green); }
.vc-node.is-generating .vc-node-status { color: var(--vc-amber); }
.vc-node.is-failed .vc-node-status { color: var(--vc-red); }
.vc-node-title { margin: var(--sp-2) 0 var(--sp-1); font-size: 13px; font-weight: 650; }
.vc-node-meta { display: flex; gap: var(--sp-2); margin: 0 0 var(--sp-2); color: var(--vc-muted); font-size: 11px; }
.vc-node-prompt { margin: 0 0 var(--sp-2); color: var(--vc-node-text); font-size: 12px; line-height: 1.45; }
.vc-node-assets { margin: 0 0 var(--sp-2); color: var(--vc-muted); font-size: 11px; }
/* Generating media card: shimmer placeholder, layout-stable (ref §5.2).
   Fixed height, no layout jump while generating. */
.vc-node-shimmer { display: flex; flex-direction: column; gap: var(--sp-2); margin-bottom: var(--sp-2); }
.vc-node-shimmer-bar {
  display: block; height: 10px; border-radius: var(--radius-xs);
  background: linear-gradient(90deg, var(--vc-panel-2) 25%, var(--vc-amber-soft) 50%, var(--vc-panel-2) 75%);
  background-size: 200% 100%;
  animation: vc-shimmer var(--dur-ambient-2400) ease-in-out infinite;
}
.vc-node-shimmer-bar--short { width: 62%; }
@keyframes vc-shimmer {
  0% { background-position: 200% 0; }
  100% { background-position: -200% 0; }
}
.vc-board-thumb.is-generating {
  animation: vc-shimmer var(--dur-ambient-2400) ease-in-out infinite;
  background: linear-gradient(90deg, var(--vc-panel-2) 25%, var(--vc-amber-soft) 50%, var(--vc-panel-2) 75%);
  background-size: 200% 100%;
}
.vc-node-foot { display: flex; gap: var(--sp-2); align-items: center; justify-content: space-between; }
.vc-port { background: none; border: none; color: var(--vc-muted); font-size: 11px; cursor: pointer; padding: 2px 0; }
.vc-port:hover { color: var(--vc-amber); }
.vc-btn--danger { color: var(--vc-red); }
.vc-btn--danger:hover { border-color: var(--vc-red); }
.vc-inspector-links { display: flex; flex-direction: column; gap: var(--sp-2); margin: var(--sp-2) 0; }
.vc-link-row { display: flex; align-items: center; justify-content: space-between; gap: var(--sp-2); margin: 0; color: var(--vc-muted); font-size: 12px; }

/* Storyboard */
.vc-storyboard { border-top: 1px solid var(--vc-line); background: var(--vc-panel-deep); padding: var(--sp-3) var(--sp-3); }
.vc-storyboard-head { display: flex; justify-content: space-between; align-items: baseline; }
.vc-storyboard-count { color: var(--vc-muted); font-family: var(--vc-mono); font-size: 11px; }
.vc-storyboard-strip { display: flex; gap: var(--sp-2); overflow-x: auto; padding: 4px 0 2px; }
.vc-board-panel {
  display: flex; gap: var(--sp-2); align-items: center; min-width: 220px;
  background: var(--vc-panel); border: 1px solid var(--vc-line); border-radius: var(--radius-sm);
  padding: var(--sp-2); color: var(--vc-text); cursor: pointer; text-align: left;
}
.vc-board-panel:hover, .vc-board-panel.is-focused { border-color: var(--vc-amber); }
.vc-board-panel.is-ready { border-left: 3px solid var(--vc-green); }
.vc-board-panel.is-generating { border-left: 3px solid var(--vc-amber); }
.vc-board-panel.is-failed { border-left: 3px solid var(--vc-red); }
.vc-board-thumb {
  width: 36px; height: 36px; flex-shrink: 0; display: grid; place-items: center;
  background: var(--vc-panel-2); border: 1px solid var(--vc-line); border-radius: var(--radius-xs);
  font-family: var(--vc-mono); color: var(--vc-amber); font-weight: 700;
}
.vc-board-body { display: flex; flex-direction: column; gap: 3px; min-width: 0; }
.vc-board-title { font-size: 12px; font-weight: 600; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.vc-board-meta { display: flex; gap: var(--sp-3); color: var(--vc-muted); font-size: 11px; flex-wrap: wrap; }
.vc-board-actions { display: flex; gap: var(--sp-2); margin-top: var(--sp-1); }
.vc-board-copy {
  background: none; border: 1px solid var(--vc-line); color: var(--vc-amber);
  border-radius: var(--radius-xs); padding: 3px 7px; font-size: 11px; cursor: pointer;
}
.vc-board-copy:hover { border-color: var(--vc-amber); }
.vc-board-empty { color: var(--vc-muted); font-size: 12px; }

/* Inspector / export */
.vc-inspector-kind { margin: 0 0 var(--sp-1); color: var(--vc-amber); font-size: 11px; text-transform: uppercase; letter-spacing: 0.1em; }
.vc-inspector-title { margin: 0 0 var(--sp-3); font-size: 14px; }
.vc-field { display: block; margin-bottom: var(--sp-3); }
.vc-field-label { display: block; margin-bottom: var(--sp-1); }
.vc-field-input {
  width: 100%; box-sizing: border-box; background: var(--vc-panel-2); border: 1px solid var(--vc-line-strong);
  border-radius: var(--radius-sm); color: var(--vc-text); padding: var(--sp-2); font: inherit; resize: vertical;
}
.vc-field-input:focus { outline: 1px solid var(--vc-amber); }
.vc-inspector-assets, .vc-inspector-empty { color: var(--vc-muted); font-size: 12px; line-height: 1.5; }
.vc-export-status { margin: 0 0 var(--sp-2); font-size: 13px; }
.vc-export-file { font-family: var(--vc-mono); font-size: 11px; word-break: break-all; }
.vc-export-error { color: var(--vc-red); font-size: 12px; }
.vc-export-note { color: var(--vc-muted); font-size: 12px; }
.vc-export-actions { display: flex; gap: var(--sp-2); margin: var(--sp-3) 0; flex-wrap: wrap; }

/* Timeline */
.vc-timeline { border-top: 1px solid var(--vc-line); background: var(--vc-bg-deep); padding: var(--sp-3) var(--sp-3) var(--sp-3); }
.vc-timeline-head { display: flex; justify-content: space-between; align-items: center; gap: var(--sp-3); flex-wrap: wrap; }
.vc-transport { display: flex; align-items: center; gap: var(--sp-3); }
.vc-timeline-note { color: var(--vc-muted); font-size: 11px; }
.vc-tracks { position: relative; margin-top: var(--sp-2); }
.vc-track { display: flex; align-items: stretch; gap: 0; border-top: 1px solid var(--vc-line); min-height: 34px; }
.vc-track-label { width: 96px; flex-shrink: 0; display: flex; align-items: center; padding: var(--sp-1) var(--sp-2) var(--sp-1) 0; color: var(--vc-muted); }
.vc-track-lane { position: relative; flex: 1; }
.vc-clip {
  position: absolute; top: 4px; height: 26px; display: flex; align-items: center; justify-content: space-between;
  background: var(--vc-marker); border: 1px solid var(--vc-marker-line); border-radius: var(--radius-xs); padding: 0 var(--sp-1); overflow: hidden;
  font-size: 11px; white-space: nowrap;
}
.vc-clip--audio { background: var(--vc-clip-audio); border-color: var(--vc-clip-audio-line); }
.vc-clip--subtitles { background: var(--vc-clip-sub); border-color: var(--vc-clip-sub-line); }
.vc-clip-label { overflow: hidden; text-overflow: ellipsis; padding: 0 var(--sp-1); }
.vc-trim { width: 6px; height: 100%; flex-shrink: 0; cursor: ew-resize; background: var(--vc-trim); border-radius: var(--radius-xs); }
.vc-playhead {
  position: absolute; top: 0; bottom: 0; width: 2px; background: var(--vc-amber);
  pointer-events: none; box-shadow: 0 0 6px var(--vc-trim-glow);
}

@media (prefers-reduced-motion: reduce) {
  .vc-status-dot.is-working,
  .vc-node-shimmer-bar,
  .vc-board-thumb.is-generating { animation: none; }
}
/* 1440 实测：模式骨架右侧的 280px 分镜栏把舞台压到 714px，画布两侧 232 + 264 两条固定栏
   再吃掉 496px，画布可视区只剩 216px —— 画布本体固定 1400px，这一条缝里只看得到半个节点。
   栏位按**画布自身容器宽**判定而不是视口宽：容器放不下三栏时两条栏落到画布下方，
   画布拿到整幅舞台宽度（960 档 768px、390 档 316px 的排法与这一致）。 */
@container (max-width: 1100px) {
  .vc-body { grid-template-columns: 1fr; }
  .vc-rail--left, .vc-rail--right { border: none; border-top: 1px solid var(--vc-line); }
}
/* 宽视口 + 窄舞台（1440 档就是这一种）：两条栏落到画布下方后，画布必须排在最前面，
   否则它被 600px 高的节点面板挤到首屏之外，节点要滚动才看得见。960 / 390 两档保持
   既有的面板在前顺序。 */
@media (min-width: 1100px) {
  @container (max-width: 1100px) {
    .vc-centre { order: -1; }
  }
}
</style>
