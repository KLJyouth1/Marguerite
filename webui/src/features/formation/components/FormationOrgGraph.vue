<template>
  <section class="org">
    <header class="org__toolbar">
      <div class="org__stats" data-testid="formation-org-stats">
        <span class="org__stat">
          <b>{{ stats.nodes }}</b>
          {{ C.org.nodes }}
        </span>
        <span class="org__stat org__stat--running">
          <b>{{ stats.running }}</b>
          {{ C.org.running }}
        </span>
        <span class="org__stat org__stat--waiting">
          <b>{{ stats.waiting }}</b>
          {{ C.org.waiting }}
        </span>
        <span class="org__stat org__stat--failed">
          <b>{{ stats.failed }}</b>
          {{ C.org.failed }}
        </span>
        <span class="org__stat">
          <b>{{ stats.tokens === null ? C.org.noToken : formatTokens(stats.tokens) }}</b>
          {{ C.org.tokens }}
        </span>
      </div>
      <p class="org__hint">{{ C.org.dependencyHint }}</p>
    </header>

    <div v-if="!nodes.length" class="org__empty" data-testid="formation-org-empty">
      <strong>{{ emptyTitle }}</strong>
      <p>{{ emptyHint }}</p>
    </div>

    <div v-else class="org__map">
      <div v-if="leadNodes.length" class="org__lead">
        <div class="org__lead-head">
          <span class="control-panel__eyebrow">{{ C.org.eyebrow }} · LEAD</span>
        </div>
        <FormationNodeCard
          v-for="node in leadNodes"
          :key="node.id"
          :node="node"
          :status="statusFor(node)"
          :expanded="expandedId === node.id"
          :pending-approval="approvalFor(node.id)"
          :busy="resolvingId !== null"
          @toggle="toggle(node.id)"
          @open-session="emit('open-session', $event)"
          @resolve="(id, approved) => emit('resolve', id, approved)"
        />
      </div>

      <section v-if="executionNodes.length" class="org-tier" data-tier="execution">
        <header class="org-tier__head">
          <span class="org-tier__dot" aria-hidden="true"></span>
          <h3 class="org-tier__title">{{ C.org.tierExecution }}</h3>
          <span class="org-tier__count">{{ executionNodes.length }}</span>
          <span class="org-tier__rule" aria-hidden="true"></span>
        </header>
        <div class="org-tier__nodes">
          <div v-for="node in executionNodes" :key="node.id" class="org-tier__node">
            <FormationNodeCard
              :node="node"
              :status="statusFor(node)"
              :expanded="expandedId === node.id"
              :pending-approval="approvalFor(node.id)"
              :busy="resolvingId !== null"
              @toggle="toggle(node.id)"
              @open-session="emit('open-session', $event)"
              @resolve="(id, approved) => emit('resolve', id, approved)"
            />
          </div>
        </div>
      </section>

      <section v-if="reviewNodes.length" class="org-tier org-tier--review" data-tier="review">
        <header class="org-tier__head">
          <span class="org-tier__dot" aria-hidden="true"></span>
          <h3 class="org-tier__title">{{ C.org.tierReview }}</h3>
          <span class="org-tier__count">{{ reviewNodes.length }}</span>
          <span class="org-tier__rule" aria-hidden="true"></span>
        </header>
        <div class="org-tier__nodes">
          <div v-for="node in reviewNodes" :key="node.id" class="org-tier__node">
            <FormationNodeCard
              :node="node"
              :status="statusFor(node)"
              :expanded="expandedId === node.id"
              :pending-approval="approvalFor(node.id)"
              :busy="resolvingId !== null"
              @toggle="toggle(node.id)"
              @open-session="emit('open-session', $event)"
              @resolve="(id, approved) => emit('resolve', id, approved)"
            />
          </div>
        </div>
      </section>
    </div>
  </section>
</template>

<script setup lang="ts">
import { computed, nextTick, ref, watch } from 'vue'
import { C } from '../copy'
import { formatTokens } from '../format'
import type { AgentStatus, FormationApproval, FormationNode } from '../types'
import FormationNodeCard from './FormationNodeCard.vue'

const props = defineProps<{
  nodes: FormationNode[]
  hasRun: boolean
  hasCompile: boolean
  phase: 'disconnected' | 'compiling' | 'ready' | 'running' | 'done' | 'error'
  approvals: FormationApproval[]
  resolvingId: string | null
  focusNodeId: string | null
}>()

const emit = defineEmits<{
  'open-session': [string]
  resolve: [string, boolean]
}>()

const expandedId = ref<string | null>(null)

const approvalByNode = computed(() => {
  const map = new Map<string, FormationApproval>()
  for (const approval of props.approvals) {
    if (approval.nodeId) map.set(approval.nodeId, approval)
  }
  return map
})

const leadNodes = computed(() => props.nodes.filter((node) => node.kind === 'lead'))
const executionNodes = computed(() => props.nodes.filter((node) => node.kind === 'worker'))
const reviewNodes = computed(() =>
  props.nodes.filter((node) => node.kind === 'reviewer' || node.kind === 'swarm_node' || node.kind === 'unknown'),
)

const stats = computed(() => {
  const count = (status: AgentStatus) => props.nodes.filter((node) => statusFor(node) === status).length
  const tokens = props.nodes.reduce<number | null>((sum, node) => {
    if (node.tokensUsed === null) return sum
    return (sum ?? 0) + node.tokensUsed
  }, null)
  return {
    nodes: props.nodes.length,
    running: count('running'),
    waiting: count('waitingApproval'),
    failed: count('failed') + count('blocked'),
    tokens,
  }
})

const emptyTitle = computed(() => {
  if (props.phase === 'disconnected') return C.org.emptyDisconnected
  if (!props.hasCompile) return C.compiler.compileIdle
  if (props.hasCompile && props.nodes.length === 0) return C.org.emptyNoDag
  return C.org.empty
})

const emptyHint = computed(() =>
  props.phase === 'disconnected' ? C.page.rpcRequired : C.org.dependencyHint,
)

function statusFor(node: FormationNode): AgentStatus {
  if (approvalByNode.value.has(node.id)) return 'waitingApproval'
  return node.state
}

function approvalFor(nodeId: string): FormationApproval | null {
  return approvalByNode.value.get(nodeId) ?? null
}

function toggle(id: string) {
  expandedId.value = expandedId.value === id ? null : id
}

watch(
  () => props.focusNodeId,
  (id) => {
    if (!id) return
    expandedId.value = id
    void nextTick(() => {
      const head = document.querySelector<HTMLElement>(`[data-node-head="${id}"]`)
      if (!head) return
      head.focus({ preventScroll: true })
      head.scrollIntoView?.({ block: 'center' })
    })
  },
  { immediate: true },
)
</script>

<style scoped>
.org {
  display: flex;
  flex-direction: column;
  gap: var(--sp-4);
}

.org__toolbar {
  align-items: flex-start;
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-3);
  justify-content: space-between;
}

.org__stats {
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-2);
}

.org__stat {
  align-items: baseline;
  background: var(--bg-elevated);
  border: 1px solid var(--hairline);
  border-radius: var(--radius-pill);
  color: var(--text-dim);
  display: inline-flex;
  font-size: var(--fs-xs);
  gap: var(--sp-1);
  padding: var(--sp-1) var(--sp-3);
}

.org__stat b {
  color: var(--text);
  font-family: var(--font-mono);
  font-variant-numeric: tabular-nums;
  font-weight: 600;
}

.org__stat--running b {
  color: var(--info);
}

.org__stat--waiting b {
  color: var(--warn);
}

.org__stat--failed b {
  color: var(--danger);
}

.org__hint {
  color: var(--text-dim);
  font-size: var(--fs-xs);
  line-height: 1.5;
  margin: 0;
  max-width: 46ch;
}

.org__empty {
  background: var(--bg-surface);
  border: 1px dashed var(--border);
  border-radius: var(--radius-card);
  display: flex;
  flex-direction: column;
  gap: var(--sp-1);
  padding: var(--sp-4) var(--sp-5);
}

.org__empty strong {
  color: var(--text);
  font-size: var(--fs-sm);
}

.org__empty p {
  color: var(--text-dim);
  font-size: var(--fs-xs);
  line-height: 1.55;
  margin: 0;
}

.org__map {
  display: flex;
  flex-direction: column;
  gap: var(--sp-4);
  max-width: 1100px;
  padding-left: 28px;
  position: relative;
}

.org__map::before {
  background: var(--border-strong);
  bottom: 0;
  content: "";
  left: 12px;
  position: absolute;
  top: 34px;
  width: 1px;
}

.org__lead {
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
  position: relative;
}

.org__lead::before {
  background: var(--border-strong);
  content: "";
  height: 1px;
  left: -16px;
  position: absolute;
  top: 50%;
  width: 16px;
}

.org__lead-head {
  align-items: baseline;
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-2);
  justify-content: space-between;
}

.org-tier {
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
}

.org-tier__head {
  align-items: center;
  display: flex;
  gap: var(--sp-2);
  position: relative;
}

.org-tier__dot {
  background: var(--text-dim);
  border-radius: 50%;
  height: 5px;
  left: -19px;
  position: absolute;
  width: 5px;
}

.org-tier__title {
  color: var(--text);
  font-size: var(--fs-sm);
  font-weight: 600;
  margin: 0;
}

.org-tier__count {
  color: var(--text-dim);
  font-family: var(--font-mono);
  font-size: var(--fs-xs);
}

.org-tier__rule {
  background: var(--hairline);
  flex: 1 1 auto;
  height: 1px;
}

.org-tier__nodes {
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
}

.org-tier__node {
  position: relative;
}

.org-tier__node::before {
  background: var(--border-strong);
  content: "";
  height: 1px;
  left: -16px;
  position: absolute;
  top: 30px;
  width: 16px;
}

.org-tier__node::after {
  background: var(--text-dim);
  border-radius: 50%;
  content: "";
  height: 5px;
  left: -19px;
  position: absolute;
  top: 28px;
  width: 5px;
}

.org-tier--review .org-tier__node::before {
  background: none;
  border-top: 1px dashed var(--text-dim);
  height: 0;
}

@media (max-width: 640px) {
  .org__map {
    padding-left: 20px;
  }

  .org__map::before {
    left: 8px;
  }

  .org__lead::before {
    left: -12px;
    width: 12px;
  }

  .org-tier__dot {
    left: -15px;
  }

  .org-tier__node::before {
    left: -12px;
    width: 12px;
  }

  .org-tier__node::after {
    left: -15px;
  }
}

@media (prefers-reduced-motion: reduce) {
  .org-tier__node::before {
    border-top-style: solid;
  }
}
</style>
