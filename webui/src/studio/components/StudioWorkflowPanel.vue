<script setup lang="ts">
/**
 * Workflow: `Script -> Shot -> Prompt -> Continuity -> Sound -> Generate -> Asset -> Review -> Canvas`.
 *
 * Two views over the same persisted graph:
 * - compact rail in the left column (connection state is visible per stage);
 * - full graph editor (`整理流程`) with real edges, connect mode, standard planning,
 *   and edge deletion. Edges are persisted in `project.workflow.edges`.
 *
 * Every status still comes from backend fields (`project.workflow.nodes` plus shot/job
 * state). No invented animation; failed nodes keep the manual retry.
 */
import { computed, nextTick, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { useDialogA11y } from '@/composables/useDialogA11y'
import { useStudioStore } from '../store'
import { workflowEdgesFor, workflowNodesFor, type WorkflowEdge, type WorkflowNode } from '../model'

const emit = defineEmits<{ inspect: [payload: { shotId: string; kind: string }] }>()
const { t } = useI18n()
const store = useStudioStore()
const shot = computed(() => store.selectedShot)
const nodes = computed(() =>
  store.project && shot.value ? workflowNodesFor(store.project, shot.value.id) : [],
)
const edges = computed(() =>
  store.project && shot.value ? workflowEdgesFor(store.project, shot.value.id) : [],
)
const job = computed(() => store.shotJob)
const open = ref(false)
const connectMode = ref(false)
const connectFrom = ref('')
const dialogPanel = ref<HTMLElement | null>(null)
const rootEl = ref<HTMLElement | null>(null)
/**
 * S-1（2026-12-03）：图编辑器模态不能 Teleport 到 body——那会逃出
 * data-skin="studio-amber" 的挂载点（main#content），整套 L1 token 回落
 * 浅色主题（白底 + 蓝 accent）。也不能就地渲染：宿主 .studio-float 带
 * backdrop-filter，会成为 fixed 后代的包含块并把模态裁进 296px 侧板。
 * 所以打开时解析最近的 [data-skin] 祖先作为 Teleport 目标，模态继承
 * 当前生效的皮肤（不写死 skin id）；无皮肤祖先（独立挂载/测试）回落 body。
 */
const modalHost = ref<Element | string>('body')

const LABEL: Record<string, string> = {
  script: 'studio.workflow.nodeScript',
  shot: 'studio.workflow.nodeShot',
  prompt: 'studio.workflow.nodePrompt',
  continuity: 'studio.workflow.nodeContinuity',
  sound: 'studio.workflow.nodeSound',
  generate: 'studio.workflow.nodeGenerate',
  asset: 'studio.workflow.nodeAsset',
  review: 'studio.workflow.nodeReview',
  canvas: 'studio.workflow.nodeCanvas',
}

const NODE_W = 148
const NODE_H = 94
const GAP_X = 54
const X0 = 20
const Y0 = 64
const EDGE_LANE_GAP = 36

const graphWidth = computed(
  () => X0 * 2 + nodes.value.length * NODE_W + Math.max(0, nodes.value.length - 1) * GAP_X,
)
const graphHeight = 252
const edgeKeys = computed(() => new Set(edges.value.map(edge => `${edge.from}>${edge.to}`)))
const chainLinks = computed(() => Math.max(0, nodes.value.length - 1))
const connectedLinks = computed(
  () =>
    edges.value.filter((edge: WorkflowEdge) => {
      const from = nodes.value.findIndex(node => node.id === edge.from)
      const to = nodes.value.findIndex(node => node.id === edge.to)
      return from >= 0 && to === from + 1
    }).length,
)

function statusLabel(node: WorkflowNode): string {
  return t(`studio.workflow.status.${node.status}`)
}

function hasEdge(from: WorkflowNode | undefined, to: WorkflowNode | undefined): boolean {
  return Boolean(from && to && edgeKeys.value.has(`${from.id}>${to.id}`))
}

function nodeX(index: number): number {
  return X0 + index * (NODE_W + GAP_X)
}

const edgeOffsets = computed(() => {
  const offsets = new Map<string, number>()
  const placed: { x: number; y: number }[] = []
  for (const edge of edges.value) {
    const from = nodes.value.findIndex(node => node.id === edge.from)
    const to = nodes.value.findIndex(node => node.id === edge.to)
    const siblings = edges.value.filter(candidate => candidate.from === edge.from)
    const lane = siblings.findIndex(candidate => candidate.to === edge.to)
    let offset = (lane - (siblings.length - 1) / 2) * EDGE_LANE_GAP
    const x = from >= 0 && to >= 0
      ? (nodeX(from) + NODE_W + nodeX(to)) / 2
      : 0
    while (placed.some(point =>
      Math.abs(point.x - x) < EDGE_LANE_GAP
      && Math.abs(point.y - (Y0 + NODE_H / 2 + offset * 0.75)) < EDGE_LANE_GAP,
    )) {
      offset += EDGE_LANE_GAP
    }
    offsets.set(`${edge.from}>${edge.to}`, offset)
    placed.push({ x, y: Y0 + NODE_H / 2 + offset * 0.75 })
  }
  return offsets
})

function edgeLaneOffset(edge: WorkflowEdge): number {
  return edgeOffsets.value.get(`${edge.from}>${edge.to}`) ?? 0
}

function edgeMidpoint(edge: WorkflowEdge): { x: number; y: number } {
  const from = nodes.value.findIndex(node => node.id === edge.from)
  const to = nodes.value.findIndex(node => node.id === edge.to)
  if (from < 0 || to < 0) return { x: 0, y: 0 }
  return {
    x: (nodeX(from) + NODE_W + nodeX(to)) / 2,
    y: Y0 + NODE_H / 2 + edgeLaneOffset(edge) * 0.75,
  }
}

function edgePath(edge: WorkflowEdge): string {
  const from = nodes.value.findIndex(node => node.id === edge.from)
  const to = nodes.value.findIndex(node => node.id === edge.to)
  if (from < 0 || to < 0) return ''
  const x1 = nodeX(from) + NODE_W
  const x2 = nodeX(to)
  const centerY = Y0 + NODE_H / 2
  const laneY = centerY + edgeLaneOffset(edge)
  const bend = Math.max(24, Math.abs(x2 - x1) / 2)
  return `M ${x1} ${centerY} C ${x1 + bend} ${laneY}, ${x2 - bend} ${laneY}, ${x2} ${centerY}`
}

function edgeLabel(edge: WorkflowEdge): string {
  const from = nodes.value.find(node => node.id === edge.from)
  const to = nodes.value.find(node => node.id === edge.to)
  const fromLabel = from ? t(LABEL[from.kind]) : edge.from
  const toLabel = to ? t(LABEL[to.kind]) : edge.to
  return `${t('studio.workflow.removeEdge')}: ${fromLabel} → ${toLabel}`
}

async function removeEdge(edge: WorkflowEdge, index: number): Promise<void> {
  const panel = dialogPanel.value
  store.disconnectWorkflow(edge.from, edge.to)
  await nextTick()
  const buttons = Array.from(
    panel?.querySelectorAll<HTMLElement>('[data-testid^="studio-workflow-edge-"]') ?? [],
  )
  const target = buttons[Math.min(index, buttons.length - 1)]
    ?? panel?.querySelector<HTMLElement>('.flow-card')
  target?.focus()
}

function openFlow() {
  modalHost.value = rootEl.value?.closest('[data-skin]') ?? 'body'
  open.value = true
  connectMode.value = false
  connectFrom.value = ''
}

function closeFlow() {
  open.value = false
  connectMode.value = false
  connectFrom.value = ''
}

function toggleConnect() {
  connectMode.value = !connectMode.value
  connectFrom.value = ''
}

function pickNode(node: WorkflowNode) {
  if (!connectMode.value) {
    if (!node.shotId) return
    emit('inspect', { shotId: node.shotId, kind: node.kind })
    closeFlow()
    return
  }
  if (!connectFrom.value) {
    connectFrom.value = node.id
    return
  }
  if (connectFrom.value === node.id) {
    connectFrom.value = ''
    return
  }
  const from = connectFrom.value
  connectFrom.value = ''
  if (store.connectWorkflow(from, node.id)) {
    // 连线成功后保持连线模式，方便一次规划多条支路。
  }
}

useDialogA11y(dialogPanel, open, closeFlow)
</script>

<template>
  <section ref="rootEl" class="flow" data-testid="studio-workflow">
    <header class="flow__head">
      <h2 class="flow__title">{{ t('studio.workflow.title') }}</h2>
      <span class="flow__sub">{{ shot ? shot.title : t('studio.workflow.noShot') }}</span>
      <button class="mini mini--accent" type="button" data-testid="studio-workflow-open" @click="openFlow">
        {{ t('studio.workflow.open') }}
      </button>
    </header>
    <div class="flow__meta">
      <span class="flow__count">
        {{ t('studio.workflow.linkCount', { linked: connectedLinks, total: chainLinks }) }}
      </span>
      <button class="mini" type="button" data-testid="studio-workflow-plan" @click="store.planWorkflow('shot')">
        {{ t('studio.workflow.plan') }}
      </button>
    </div>
    <ol v-if="nodes.length" class="flow__list">
      <li
        v-for="(node, index) in nodes"
        :key="node.kind"
        class="flow__node"
        :class="`s--${node.status}`"
      >
        <span
          v-if="index"
          class="flow__link"
          :class="{ 'is-on': hasEdge(nodes[index - 1], node) }"
          :title="hasEdge(nodes[index - 1], node) ? t('studio.workflow.linked') : t('studio.workflow.unlinked')"
        />
        <div class="flow__row">
          <span class="flow__dot" />
          <span class="flow__label">{{ t(LABEL[node.kind]) }}</span>
          <span class="flow__status">{{ statusLabel(node) }}</span>
          <span v-if="node.lastRunAt" class="flow__time">{{ node.lastRunAt.slice(11, 19) }}</span>
        </div>
      </li>
    </ol>
    <p v-if="job?.status === 'failed' || job?.status === 'interrupted'" class="flow__error">
      {{ job.errorCode }} · {{ job.errorMessage }}
    </p>
    <button
      v-if="job?.status === 'failed' || job?.status === 'interrupted'"
      class="mini"
      type="button"
      data-testid="studio-retry"
      @click="store.retry(job.id)"
    >
      {{ t('studio.workflow.retry') }}
    </button>
    <p v-if="!nodes.length" class="flow__empty">{{ t('studio.workflow.empty') }}</p>

    <Teleport :to="modalHost">
      <div v-if="open" class="flow-modal" @click.self="closeFlow">
        <section ref="dialogPanel" class="flow-modal__panel" role="dialog" aria-modal="true" :aria-label="t('studio.workflow.graphTitle')">
          <header class="flow-modal__head">
            <div class="flow-modal__title">
              <h2>{{ t('studio.workflow.graphTitle') }}</h2>
              <span>{{ shot ? shot.title : t('studio.workflow.noShot') }}</span>
            </div>
            <button class="mini" type="button" data-testid="studio-workflow-close" @click="closeFlow">
              {{ t('studio.workflow.close') }}
            </button>
          </header>

          <div class="flow-modal__bar">
            <button class="mini mini--accent" type="button" data-testid="studio-workflow-plan-all" @click="store.planWorkflow('all')">
              {{ t('studio.workflow.planAll') }}
            </button>
            <button class="mini" type="button" data-testid="studio-workflow-clear" @click="store.clearWorkflow()">
              {{ t('studio.workflow.clear') }}
            </button>
            <button
              class="mini"
              :class="{ 'is-active': connectMode }"
              type="button"
              data-testid="studio-workflow-connect"
              @click="toggleConnect"
            >
              {{ connectMode ? t('studio.workflow.connecting') : t('studio.workflow.connect') }}
            </button>
            <span class="flow-modal__hint">
              {{
                connectMode
                  ? connectFrom
                    ? t('studio.workflow.pickTarget')
                    : t('studio.workflow.pickSource')
                  : t('studio.workflow.graphHint')
              }}
            </span>
          </div>

          <div class="flow-graph" data-testid="studio-workflow-graph">
            <svg
              class="flow-graph__edges"
              :viewBox="`0 0 ${graphWidth} ${graphHeight}`"
              :style="{ width: `${graphWidth}px`, height: `${graphHeight}px` }"
              aria-hidden="true"
            >
              <defs>
                <marker
                  id="flow-arrow"
                  viewBox="0 0 10 10"
                  refX="9"
                  refY="5"
                  markerWidth="7"
                  markerHeight="7"
                  orient="auto-start-reverse"
                >
                  <path d="M 0 0 L 10 5 L 0 10 z" class="flow-graph__arrow" />
                </marker>
              </defs>
              <path
                v-for="edge in edges"
                :key="`${edge.from}>${edge.to}`"
                class="flow-graph__edge"
                :d="edgePath(edge)"
                marker-end="url(#flow-arrow)"
              >
                <title>{{ t('studio.workflow.removeEdge') }}</title>
              </path>
            </svg>

            <button
              v-for="(edge, index) in edges"
              :key="`remove-${edge.from}>${edge.to}`"
              class="flow-graph__edge-remove"
              :style="{
                left: `${edgeMidpoint(edge).x}px`,
                top: `${edgeMidpoint(edge).y}px`,
              }"
              type="button"
              :data-testid="`studio-workflow-edge-${index}`"
              :aria-label="edgeLabel(edge)"
              :title="edgeLabel(edge)"
              @click="removeEdge(edge, index)"
            >
              ×
            </button>

            <button
              v-for="(node, index) in nodes"
              :key="node.id"
              class="flow-card"
              :class="[
                `s--${node.status}`,
                {
                  'is-source': connectFrom === node.id,
                  'is-connectable': connectMode,
                },
              ]"
              :style="{
                left: `${nodeX(index)}px`,
                top: `${Y0}px`,
                width: `${NODE_W}px`,
                height: `${NODE_H}px`,
              }"
              type="button"
              :data-testid="`studio-workflow-node-${node.kind}`"
              @click="pickNode(node)"
            >
              <span v-if="index" class="flow-card__port flow-card__port--in" />
              <span v-if="index < nodes.length - 1" class="flow-card__port flow-card__port--out" />
              <span class="flow-card__kind">{{ t(LABEL[node.kind]) }}</span>
              <span class="flow-card__status">{{ statusLabel(node) }}</span>
              <span v-if="node.lastRunAt" class="flow-card__time">{{ node.lastRunAt.slice(11, 19) }}</span>
              <span v-if="node.error" class="flow-card__error">{{ node.error }}</span>
            </button>
          </div>

          <footer class="flow-modal__foot">
            <span>{{ t('studio.workflow.edgeCount', { count: edges.length }) }}</span>
            <span>{{ t('studio.workflow.saveHint') }}</span>
          </footer>
        </section>
      </div>
    </Teleport>
  </section>
</template>

<style scoped>
.flow {
  display: flex;
  flex-direction: column;
  gap: 7px;
  padding: var(--sp-3) var(--sp-3);
  border: 1px solid var(--border);
  border-radius: var(--radius-lg);
  background: var(--bg-surface);
}
.flow__head {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
}
.flow__title {
  margin: 0;
  font-size: 12px;
  letter-spacing: 0.04em;
}
.flow__sub {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-size: 11px;
  color: var(--text-dim);
}
.flow__meta {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
}
.flow__count {
  flex: 1;
  font-size: 11px;
  color: var(--text-dim);
  font-variant-numeric: tabular-nums;
}
.flow__list {
  list-style: none;
  margin: 0;
  padding: 0;
  display: flex;
  flex-direction: column;
}
.flow__node {
  display: flex;
  flex-direction: column;
}
.flow__row {
  display: grid;
  grid-template-columns: 8px 1fr auto auto;
  align-items: center;
  gap: var(--sp-2);
  padding: var(--sp-1) var(--sp-2);
  border-radius: var(--radius-sm);
  font-size: 11px;
  color: var(--text-muted);
  background: color-mix(in srgb, var(--text) 3%, transparent);
}
.flow__link {
  display: block;
  width: 1px;
  height: 7px;
  margin-left: 9px;
  border-left: 1px dashed var(--border);
}
.flow__link.is-on {
  border-left-style: solid;
  border-left-color: color-mix(in srgb, var(--accent) 70%, transparent);
}
.flow__dot {
  width: 6px;
  height: 6px;
  border-radius: 50%;
  background: var(--text-dim);
}
.flow__label {
  color: var(--text);
}
.flow__status {
  font-size: 11px;
  color: var(--text-dim);
}
.flow__time {
  font-size: 11px;
  color: var(--text-dim);
  font-variant-numeric: tabular-nums;
}
.s--done .flow__dot { background: var(--ok); }
.s--done .flow__status { color: var(--ok); }
.s--running .flow__dot { background: var(--accent); box-shadow: 0 0 6px var(--accent); }
.s--running .flow__status { color: var(--accent); }
.s--failed .flow__dot { background: var(--danger); }
.s--failed .flow__status { color: var(--danger); }
.s--ready .flow__dot { background: var(--warn); }
.flow__error {
  margin: 0;
  font-size: 11px;
  color: var(--danger);
  word-break: break-all;
}
.flow__empty {
  margin: 0;
  font-size: 11px;
  color: var(--text-dim);
}
.mini {
  align-self: flex-start;
  padding: 3px 8px;
  font-size: 11px;
  color: var(--text-muted);
  background: var(--bg-elevated);
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  cursor: pointer;
}
.mini:hover {
  color: var(--text);
  border-color: color-mix(in srgb, var(--accent) 45%, var(--border));
}
.mini--accent {
  color: var(--accent);
  border-color: color-mix(in srgb, var(--accent) 45%, var(--border));
}
.mini.is-active {
  color: var(--accent);
  background: color-mix(in srgb, var(--accent) 14%, transparent);
  border-color: var(--accent);
}

.flow-modal {
  position: fixed;
  inset: 0;
  /* 应用级浮层：只引用 layers.css token（原裸数字 90 违反令牌纪律）。 */
  z-index: var(--layer-modal-scrim);
  display: flex;
  align-items: center;
  justify-content: center;
  padding: var(--sp-5);
  background: var(--scrim);
  backdrop-filter: blur(3px);
}
.flow-modal__panel {
  width: min(1280px, calc(100vw - 48px));
  max-height: calc(100vh - 48px);
  display: flex;
  flex-direction: column;
  gap: 10px;
  padding: 14px 16px;
  border: 1px solid var(--border);
  border-radius: var(--radius-lg);
  background: var(--bg-surface);
  box-shadow: var(--shadow-xl);
}
.flow-modal__head {
  display: flex;
  align-items: center;
  gap: var(--sp-3);
}
.flow-modal__title {
  display: flex;
  align-items: baseline;
  gap: 10px;
  min-width: 0;
}
.flow-modal__title h2 {
  margin: 0;
  font-size: 14px;
}
.flow-modal__title span {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-size: 11px;
  color: var(--text-dim);
}
.flow-modal__head .mini {
  margin-left: auto;
}
.flow-modal__bar {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: var(--sp-2);
}
.flow-modal__hint {
  flex: 1;
  min-width: 220px;
  font-size: 11px;
  color: var(--text-dim);
}
.flow-graph {
  position: relative;
  flex: 1;
  min-height: 252px;
  overflow: auto;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background:
    linear-gradient(color-mix(in srgb, var(--text) 4%, transparent) 1px, transparent 1px) 0 0 / 24px 24px,
    linear-gradient(90deg, color-mix(in srgb, var(--text) 4%, transparent) 1px, transparent 1px) 0 0 / 24px 24px,
    var(--bg-elevated);
}
.flow-graph__edges {
  position: absolute;
  left: 0;
  top: 0;
  overflow: visible;
}
.flow-graph__edge {
  fill: none;
  stroke: color-mix(in srgb, var(--accent) 72%, transparent);
  stroke-width: 1.8;
  pointer-events: none;
}
.flow-graph__edge-remove {
  position: absolute;
  z-index: 2;
  display: grid;
  place-items: center;
  inline-size: var(--sp-5);
  block-size: var(--sp-5);
  padding: 0;
  transform: translate(-50%, -50%);
  border: 1px solid var(--border);
  border-radius: var(--radius-full);
  background: var(--bg-surface);
  color: var(--text-muted);
  font: inherit;
  line-height: 1;
  cursor: pointer;
  opacity: 0.72;
}
.flow-graph__edge-remove:hover {
  border-color: var(--danger);
  color: var(--danger);
  opacity: 1;
}
.flow-graph__edge-remove:focus-visible {
  outline: 2px solid var(--focus-ring);
  outline-offset: 2px;
  opacity: 1;
}
.flow-graph__arrow {
  fill: color-mix(in srgb, var(--accent) 72%, transparent);
}
.flow-card {
  position: absolute;
  z-index: 1;
  display: flex;
  flex-direction: column;
  align-items: flex-start;
  gap: var(--sp-1);
  padding: 10px 11px;
  text-align: left;
  color: var(--text);
  background: var(--bg-surface);
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  box-shadow: var(--shadow-md);
  cursor: default;
}
.flow-card.is-connectable {
  cursor: crosshair;
}
.flow-card.is-connectable:hover {
  border-color: var(--accent);
}
.flow-card.is-source {
  border-color: var(--accent);
  box-shadow: 0 0 0 2px color-mix(in srgb, var(--accent) 28%, transparent);
}
.flow-card__port {
  position: absolute;
  top: calc(50% - 4px);
  width: 7px;
  height: 7px;
  border-radius: 50%;
  background: var(--accent);
  opacity: 0.55;
}
.flow-card__port--in { left: -4px; }
.flow-card__port--out { right: -4px; }
.flow-card__kind {
  font-size: 12px;
  font-weight: 600;
}
.flow-card__status {
  font-size: 11px;
  color: var(--text-dim);
}
.flow-card__time {
  font-size: 11px;
  color: var(--text-dim);
  font-variant-numeric: tabular-nums;
}
.flow-card__error {
  max-width: 100%;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-size: 11px;
  color: var(--danger);
}
.flow-card.s--done { border-color: color-mix(in srgb, var(--ok) 45%, var(--border)); }
.flow-card.s--running { border-color: var(--accent); }
.flow-card.s--failed { border-color: color-mix(in srgb, var(--danger) 60%, var(--border)); }
.flow-card.s--ready { border-color: color-mix(in srgb, var(--warn) 45%, var(--border)); }
.flow-card.s--done .flow-card__status { color: var(--ok); }
.flow-card.s--running .flow-card__status { color: var(--accent); }
.flow-card.s--failed .flow-card__status { color: var(--danger); }
.flow-card.s--ready .flow-card__status { color: var(--warn); }
.flow-modal__foot {
  display: flex;
  justify-content: space-between;
  gap: var(--sp-3);
  font-size: 11px;
  color: var(--text-dim);
}
</style>
