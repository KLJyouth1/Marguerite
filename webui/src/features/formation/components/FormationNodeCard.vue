<template>
  <article
    class="node"
    :class="[`node--${node.kind}`, `node--${status}`, { 'node--expanded': expanded, 'node--lead': node.kind === 'lead' }]"
    :data-testid="`formation-node-${node.id}`"
  >
    <button
      type="button"
      class="node__head"
      :data-node-head="node.id"
      :aria-expanded="expanded"
      :aria-controls="bodyId"
      :aria-label="`${node.role} ${STATUS_META[status].label}`"
      @click="$emit('toggle')"
    >
      <span class="node__mark" aria-hidden="true">{{ ROLE_META[node.kind].mark }}</span>
      <span class="node__ident">
        <span class="node__label">{{ node.id }}</span>
        <span class="node__role">{{ node.role }} · {{ ROLE_META[node.kind].label }}</span>
      </span>
      <span class="control-pill node__status" :class="STATUS_META[status].pill">
        {{ STATUS_META[status].label }}
      </span>
      <span class="node__tokens">{{ tokenLabel }}</span>
      <span class="node__chevron" :class="{ 'node__chevron--open': expanded }" aria-hidden="true">›</span>
    </button>

    <div class="node__meta">
      <span class="node__step">{{ node.territory ? `${node.role} @ ${node.territory}` : node.role }}</span>
      <span v-if="node.deps.length" class="node__upstream">
        {{ C.org.upstream }}：{{ node.deps.join(' · ') }}
      </span>
    </div>

    <div class="node__badges">
      <span v-if="node.costUnits !== null" class="node__badge">
        {{ C.org.budgetUnits }} {{ node.costUnits }}
      </span>
      <span v-if="node.evidenceCount > 0" class="node__badge">
        {{ C.org.evidence }} {{ node.evidenceCount }}
      </span>
      <span v-if="node.approvalId" class="node__badge node__badge--approval" data-testid="formation-node-approval">
        {{ C.org.approval }} {{ node.approvalId }}<em v-if="node.approvalStatus"> · {{ node.approvalStatus }}</em>
      </span>
      <span v-if="pendingApproval" class="control-pill control-pill--warn">{{ C.org.waiting }}</span>
    </div>

    <div v-show="expanded" :id="bodyId" class="node__body">
      <div class="node__section">
        <span class="node__section-label">{{ C.org.output }}</span>
        <p class="node__output" data-testid="formation-node-output">{{ node.output || noOutput }}</p>
      </div>

      <div v-if="node.verifiedArtifacts.length" class="node__section">
        <span class="node__section-label">{{ C.org.artifacts }}</span>
        <div class="node__files">
          <span v-for="file in node.verifiedArtifacts" :key="file" class="node__file">{{ file }}</span>
        </div>
      </div>

      <div class="node__facts">
        <span>{{ C.org.tools }} {{ node.toolCalls }}</span>
        <span>{{ C.org.denied }} {{ node.denials }}</span>
        <span>{{ C.org.evidence }} {{ node.evidenceCount }}</span>
      </div>

      <div v-if="pendingApproval" class="node__actions">
        <button
          type="button"
          class="btn btn--primary node__jump"
          :disabled="busy"
          @click="$emit('resolve', pendingApproval.id, true)"
        >
          {{ C.approvals.approve }}
        </button>
        <button
          type="button"
          class="btn btn--ghost node__jump"
          :disabled="busy"
          @click="$emit('resolve', pendingApproval.id, false)"
        >
          {{ C.approvals.deny }}
        </button>
      </div>

      <div v-else class="node__actions">
        <button type="button" class="btn btn--ghost node__jump" @click="$emit('open-session', node.id)">
          {{ C.org.jump }}
        </button>
      </div>
    </div>
  </article>
</template>

<script setup lang="ts">
import { computed } from 'vue'
import { C, ROLE_META, STATUS_META } from '../copy'
import { formatTokens } from '../format'
import type { AgentStatus, FormationApproval, FormationNode } from '../types'

const props = defineProps<{
  node: FormationNode
  expanded: boolean
  status: AgentStatus
  pendingApproval: FormationApproval | null
  busy: boolean
}>()

defineEmits<{
  toggle: []
  'open-session': [string]
  resolve: [string, boolean]
}>()

const bodyId = computed(() => `formation-node-body-${props.node.id}`)

const tokenLabel = computed(() => {
  if (props.node.tokensUsed !== null) return formatTokens(props.node.tokensUsed)
  return props.node.state === 'pending' ? C.org.notStarted : C.org.noToken
})

const noOutput = computed(() =>
  props.node.state === 'pending' ? C.org.notStarted : C.org.noOutput,
)
</script>

<style scoped>
.node {
  --node-ch: var(--text-dim);
  background: var(--bg-surface);
  border: 1px solid var(--border);
  border-radius: var(--radius-card);
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
  min-width: 0;
  padding: var(--sp-3) var(--sp-4);
  transition: border-color var(--dur-fast) var(--ease-standard);
}

.node--done {
  --node-ch: var(--ok);
}

.node--running {
  --node-ch: var(--info);
}

.node--waitingApproval {
  --node-ch: var(--warn);
}

.node--failed,
.node--blocked {
  --node-ch: var(--danger);
}

.node--pending,
.node--cancelled {
  --node-ch: var(--queued);
}

.node--lead {
  background: color-mix(in srgb, var(--accent) 5%, var(--bg-surface));
  border-color: color-mix(in srgb, var(--accent) 28%, var(--border));
  padding: var(--sp-4) var(--sp-5);
}

.node--expanded {
  border-color: color-mix(in srgb, var(--node-ch) 40%, var(--border));
}

.node__head {
  align-items: center;
  background: none;
  border: 0;
  border-radius: var(--radius-control);
  color: inherit;
  cursor: pointer;
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-2);
  padding: 0;
  text-align: left;
  width: 100%;
}

.node__head:focus-visible {
  outline: 2px solid var(--accent);
  outline-offset: 3px;
}

.node__mark {
  background: color-mix(in srgb, var(--node-ch) 14%, transparent);
  border: 1px solid color-mix(in srgb, var(--node-ch) 35%, var(--hairline));
  border-radius: var(--radius-sm);
  color: var(--node-ch);
  flex: 0 0 auto;
  font-size: var(--fs-2xs);
  font-weight: 700;
  line-height: 1;
  padding: var(--sp-2);
}

.node--running .node__mark {
  animation: node-breathe var(--dur-pulse) var(--ease-standard) infinite;
}

.node__ident {
  display: flex;
  flex: 1 1 130px;
  flex-direction: column;
  gap: 1px;
  min-width: 0;
}

.node__label {
  color: var(--text);
  font-family: var(--font-mono);
  font-size: var(--fs-sm);
  font-weight: 600;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.node__role {
  color: var(--text-dim);
  font-size: var(--fs-2xs);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.node__status {
  flex: 0 0 auto;
}

.node__tokens {
  color: var(--text-muted);
  flex: 0 0 auto;
  font-family: var(--font-mono);
  font-size: var(--fs-xs);
  font-variant-numeric: tabular-nums;
}

.node__chevron {
  color: var(--text-dim);
  flex: 0 0 auto;
  font-size: var(--fs-md);
  line-height: 1;
  transform: rotate(90deg);
  transition: transform var(--dur-base) var(--ease-out);
}

.node__chevron--open {
  transform: rotate(270deg);
}

.node__meta {
  color: var(--text-muted);
  display: flex;
  flex-direction: column;
  font-size: var(--fs-xs);
  gap: 2px;
  line-height: 1.45;
  min-width: 0;
}

.node__step,
.node__upstream {
  overflow-wrap: anywhere;
}

.node__upstream {
  color: var(--text-dim);
}

.node__badges {
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-2);
}

.node__badge {
  background: var(--bg-elevated);
  border: 1px solid var(--hairline);
  border-radius: var(--radius-pill);
  color: var(--text-dim);
  font-family: var(--font-mono);
  font-size: var(--fs-2xs);
  padding: 2px 8px;
}

.node__badge--approval {
  border-color: color-mix(in srgb, var(--warn) 40%, var(--hairline));
  color: var(--warn);
}

.node__badge em {
  color: var(--text-muted);
  font-style: normal;
}

.node__body {
  animation: node-reveal var(--dur-enter) var(--ease-out) both;
  border-top: 1px dashed var(--hairline);
  display: flex;
  flex-direction: column;
  gap: var(--sp-3);
  margin-top: var(--sp-1);
  padding-top: var(--sp-3);
}

.node__section {
  display: flex;
  flex-direction: column;
  gap: var(--sp-1);
}

.node__section-label {
  color: var(--text-dim);
  font-size: var(--fs-2xs);
  font-weight: 600;
  letter-spacing: 0.02em;
}

.node__output {
  color: var(--text-muted);
  font-size: var(--fs-xs);
  line-height: 1.55;
  margin: 0;
  overflow-wrap: anywhere;
  white-space: pre-wrap;
}

.node__facts {
  color: var(--text-dim);
  display: flex;
  flex-wrap: wrap;
  font-family: var(--font-mono);
  font-size: var(--fs-2xs);
  gap: var(--sp-3);
}

.node__files {
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-2);
}

.node__file {
  background: var(--bg-elevated);
  border: 1px solid var(--hairline);
  border-radius: var(--radius-xs);
  color: var(--text-muted);
  font-family: var(--font-mono);
  font-size: var(--fs-2xs);
  overflow-wrap: anywhere;
  padding: 2px 6px;
}

.node__actions {
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-2);
  justify-content: flex-end;
}

.node__jump {
  font-size: var(--fs-xs);
}

@keyframes node-breathe {
  0%,
  100% {
    opacity: 1;
  }

  50% {
    opacity: 0.55;
  }
}

@keyframes node-reveal {
  from {
    opacity: 0;
    transform: translateY(-4px);
  }

  to {
    opacity: 1;
    transform: none;
  }
}

@media (max-width: 640px) {
  .node--lead {
    padding: var(--sp-3) var(--sp-4);
  }

  .node__ident {
    order: 1;
  }

  .node__status {
    order: 2;
  }

  .node__tokens {
    margin-left: 0;
    order: 3;
  }

  .node__chevron {
    margin-left: auto;
    order: 4;
  }
}

@media (prefers-reduced-motion: reduce) {
  .node--running .node__mark,
  .node__body {
    animation: none;
  }

  .node__chevron {
    transition: none;
  }
}
</style>
