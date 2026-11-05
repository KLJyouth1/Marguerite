<template>
  <section class="session">
    <div v-if="!run" class="session__empty" data-testid="formation-session-empty">
      <strong>{{ phase === 'disconnected' ? C.session.emptyDisconnected : C.session.empty }}</strong>
      <p>{{ C.session.agentsHint }}</p>
    </div>

    <template v-else>
      <section class="conclusion control-panel" data-testid="formation-conclusion">
        <header class="conclusion__head">
          <span class="conclusion__mark" aria-hidden="true">{{ ROLE_META.lead.mark }}</span>
          <div class="conclusion__ident">
            <span class="control-panel__eyebrow">{{ C.session.eyebrow }} · {{ C.session.verdictLabel }}</span>
            <h2 class="conclusion__title">{{ verdictLabel }}</h2>
          </div>
          <span class="control-pill" :class="verdictPill">{{ verdictLabel }}</span>
        </header>

        <p class="conclusion__summary" data-testid="formation-conclusion-summary">{{ run.verdict.reason }}</p>

        <div class="conclusion__meta">
          <span>{{ C.page.elapsed }} {{ (run.elapsedMs / 1000).toFixed(1) }}s</span>
          <span>{{ C.session.tokensLabel }} {{ run.tokens.total === null ? C.session.noData : formatTokens(run.tokens.total) }}</span>
          <span>{{ C.session.evidenceLabel }} {{ run.evidence.verified }} / {{ run.evidence.count }}</span>
          <span>{{ C.session.approvalLabel }} {{ run.approvals.count }}</span>
        </div>

        <div class="conclusion__block">
          <h3 class="conclusion__block-title">{{ C.session.replyLabel }}</h3>
          <p class="conclusion__reply" data-testid="formation-lead-reply">{{ run.leadReply || C.session.noOutput }}</p>
        </div>
      </section>

      <section class="agents">
        <header class="agents__head">
          <div>
            <h2 class="agents__title">
              {{ C.session.agentsLabel }}
              <span class="agents__count" data-testid="formation-agent-count">{{ cards.length }}</span>
            </h2>
            <p class="agents__hint">{{ C.session.agentsHint }}</p>
          </div>
        </header>

        <div v-if="cards.length" class="agents__grid" data-testid="formation-agent-cards">
          <article
            v-for="card in cards"
            :key="card.id"
            class="agent-card"
            :class="[`agent-card--${statusFor(card)}`, { 'agent-card--focused': focusCardId === card.id }]"
            :data-session-card="card.id"
            :data-testid="`formation-session-${card.id}`"
          >
            <button
              type="button"
              class="agent-card__head"
              :aria-expanded="isExpanded(card.id)"
              :aria-controls="bodyId(card.id)"
              @click="toggle(card.id)"
            >
              <span class="agent-card__mark" aria-hidden="true">{{ ROLE_META[card.kind].mark }}</span>
              <span class="agent-card__ident">
                <span class="agent-card__label">{{ card.id }}</span>
                <span class="agent-card__role">{{ card.role }} · {{ ROLE_META[card.kind].label }}</span>
              </span>
              <span class="control-pill" :class="STATUS_META[statusFor(card)].pill">
                {{ STATUS_META[statusFor(card)].label }}
              </span>
              <span class="agent-card__tokens">{{ card.tokensUsed === null ? C.session.noData : formatTokens(card.tokensUsed) }}</span>
              <span class="agent-card__chevron" :class="{ 'agent-card__chevron--open': isExpanded(card.id) }" aria-hidden="true">›</span>
            </button>

            <p class="agent-card__summary" :class="{ 'agent-card__summary--clamped': !isExpanded(card.id) }">
              {{ card.output || C.session.noOutput }}
            </p>

            <div class="evidence-strip">
              <span class="evidence-strip__item">{{ C.session.toolsLabel }} {{ card.toolCalls }}</span>
              <span class="evidence-strip__item">{{ C.session.filesLabel }} {{ card.verifiedArtifacts.length }}</span>
              <span class="evidence-strip__item">{{ C.session.evidenceLabel }} {{ card.evidenceCount }}</span>
              <span class="evidence-strip__item">{{ C.session.approvalLabel }} {{ card.approvalId ? `${card.approvalId}${card.approvalStatus ? ` · ${card.approvalStatus}` : ''}` : C.session.noData }}</span>
            </div>

            <div v-show="isExpanded(card.id)" :id="bodyId(card.id)" class="agent-card__body">
              <p class="agent-card__output">{{ card.output || C.session.noOutput }}</p>

              <div v-if="card.verifiedArtifacts.length" class="agent-card__files">
                <span v-for="file in card.verifiedArtifacts" :key="file" class="agent-card__file">{{ file }}</span>
              </div>

              <details class="agent-card__logs">
                <summary class="agent-card__logs-summary">
                  <span>{{ C.session.nodeEvents }}</span>
                  <span class="agent-card__logs-hint">{{ eventsFor(card.id).length }}</span>
                </summary>
                <ul v-if="eventsFor(card.id).length" class="agent-card__log-list">
                  <li v-for="(event, index) in eventsFor(card.id)" :key="`${event.kind}-${index}`">
                    <span class="agent-card__event-kind">{{ event.kind }}</span>
                    <span v-if="event.reason">{{ event.reason }}</span>
                  </li>
                </ul>
                <p v-else class="agent-card__log-empty">{{ C.session.noEvents }}</p>
              </details>

              <div class="agent-card__actions">
                <button type="button" class="btn btn--ghost agent-card__jump" @click="emit('open-org', card.id)">
                  {{ C.session.jumpOrg }}
                </button>
              </div>
            </div>
          </article>
        </div>

        <div v-else class="session__empty" data-testid="formation-session-no-cards">
          <strong>{{ C.session.noCards }}</strong>
        </div>
      </section>
    </template>
  </section>
</template>

<script setup lang="ts">
import { computed, nextTick, ref, watch } from 'vue'
import { C, ROLE_META, STATUS_META } from '../copy'
import { formatTokens } from '../format'
import type { AgentStatus, FormationNode, FormationRun } from '../types'

const props = defineProps<{
  run: FormationRun | null
  phase: 'disconnected' | 'compiling' | 'ready' | 'running' | 'done' | 'error'
  focusCardId: string | null
}>()

const emit = defineEmits<{ 'open-org': [string] }>()

const expandedIds = ref<string[]>([])

const cards = computed(() =>
  (props.run?.nodes ?? []).filter((node) => node.kind !== 'lead'),
)

const verdictLabel = computed(() => {
  const code = props.run?.verdict.code ?? ''
  const labels: Record<string, string> = {
    pass: '通过',
    failed: '失败',
    cancelled: '取消',
    stopped: '止损',
  }
  return labels[code] ?? (code || C.session.noData)
})

const verdictPill = computed(() => {
  const code = props.run?.verdict.code
  if (code === 'pass') return 'control-pill--ok'
  if (code === 'failed' || code === 'stopped') return 'control-pill--danger'
  return 'control-pill--info'
})

function statusFor(node: FormationNode): AgentStatus {
  return node.state
}

function isExpanded(id: string): boolean {
  return expandedIds.value.includes(id)
}

function toggle(id: string) {
  expandedIds.value = isExpanded(id)
    ? expandedIds.value.filter((item) => item !== id)
    : [...expandedIds.value, id]
}

function bodyId(id: string): string {
  return `formation-session-body-${id}`
}

function eventsFor(id: string) {
  return (props.run?.events ?? []).filter((event) => event.nodeId === id)
}

watch(
  () => props.focusCardId,
  (id) => {
    if (!id) return
    if (!isExpanded(id)) expandedIds.value = [...expandedIds.value, id]
    void nextTick(() => {
      const head = document.querySelector<HTMLElement>(`[data-session-card="${id}"] .agent-card__head`)
      if (!head) return
      head.focus({ preventScroll: true })
      head.scrollIntoView?.({ block: 'center' })
    })
  },
  { immediate: true },
)
</script>

<style scoped>
.session {
  display: flex;
  flex-direction: column;
  gap: var(--sp-4);
}

.session__empty,
.agent-card__log-empty {
  background: var(--bg-surface);
  border: 1px dashed var(--border);
  border-radius: var(--radius-card);
  display: flex;
  flex-direction: column;
  gap: 4px;
  padding: var(--sp-4) var(--sp-5);
}

.session__empty strong {
  color: var(--text);
  font-size: var(--fs-sm);
}

.session__empty p {
  color: var(--text-dim);
  font-size: var(--fs-xs);
  line-height: 1.55;
  margin: 0;
}

.conclusion {
  gap: var(--sp-3);
  overflow: hidden;
  position: relative;
}

.conclusion::before {
  background: var(--accent);
  bottom: 0;
  content: "";
  left: 0;
  position: absolute;
  top: 0;
  width: 3px;
}

.conclusion__head {
  align-items: flex-start;
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-3);
}

.conclusion__mark {
  background: color-mix(in srgb, var(--accent) 16%, transparent);
  border: 1px solid color-mix(in srgb, var(--accent) 40%, var(--hairline));
  border-radius: var(--radius-sm);
  color: var(--accent);
  flex: 0 0 auto;
  font-size: var(--fs-xs);
  font-weight: 700;
  line-height: 1;
  padding: 7px;
}

.conclusion__ident {
  display: flex;
  flex: 1 1 240px;
  flex-direction: column;
  gap: 2px;
  min-width: 0;
}

.conclusion__title {
  font-family: var(--font-display);
  font-size: clamp(1.125rem, 0.9rem + 0.7vw, 1.5rem);
  font-weight: 700;
  letter-spacing: 0;
  line-height: 1.2;
  margin: 0;
}

.conclusion__summary {
  color: var(--text-muted);
  font-size: var(--fs-sm);
  line-height: 1.6;
  margin: 0;
  max-width: 74ch;
}

.conclusion__meta {
  color: var(--text-dim);
  display: flex;
  flex-wrap: wrap;
  font-family: var(--font-mono);
  font-size: var(--fs-xs);
  gap: var(--sp-4);
}

.conclusion__block {
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
}

.conclusion__block-title {
  color: var(--text-dim);
  font-size: var(--fs-xs);
  font-weight: 600;
  margin: 0;
}

.conclusion__reply {
  color: var(--text);
  font-size: var(--fs-sm);
  line-height: 1.6;
  margin: 0;
  max-height: 320px;
  overflow: auto;
  white-space: pre-wrap;
}

.agents {
  display: flex;
  flex-direction: column;
  gap: var(--sp-3);
}

.agents__head {
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-2);
  justify-content: space-between;
}

.agents__title {
  align-items: baseline;
  display: flex;
  font-size: var(--fs-lg);
  font-weight: 600;
  gap: var(--sp-2);
  margin: 0;
}

.agents__count {
  background: var(--bg-elevated);
  border: 1px solid var(--hairline);
  border-radius: var(--radius-pill);
  color: var(--text-muted);
  font-family: var(--font-mono);
  font-size: var(--fs-xs);
  padding: 1px 8px;
}

.agents__hint {
  color: var(--text-dim);
  font-size: var(--fs-xs);
  line-height: 1.5;
  margin: 2px 0 0;
}

.agents__grid {
  display: grid;
  gap: var(--sp-3);
  grid-template-columns: repeat(auto-fit, minmax(320px, 1fr));
}

.agent-card {
  --card-ch: var(--text-dim);
  background: var(--bg-surface);
  border: 1px solid var(--border);
  border-radius: var(--radius-card);
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
  min-width: 0;
  padding: var(--sp-3) var(--sp-4);
}

.agent-card--done {
  --card-ch: var(--ok);
}

.agent-card--running {
  --card-ch: var(--info);
}

.agent-card--waitingApproval {
  --card-ch: var(--warn);
}

.agent-card--failed,
.agent-card--blocked {
  --card-ch: var(--danger);
}

.agent-card--focused {
  border-color: color-mix(in srgb, var(--accent) 55%, var(--border));
}

.agent-card__head {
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

.agent-card__head:focus-visible {
  outline: 2px solid var(--accent);
  outline-offset: 3px;
}

.agent-card__mark {
  background: color-mix(in srgb, var(--card-ch) 14%, transparent);
  border: 1px solid color-mix(in srgb, var(--card-ch) 35%, var(--hairline));
  border-radius: var(--radius-sm);
  color: var(--card-ch);
  flex: 0 0 auto;
  font-size: var(--fs-2xs);
  font-weight: 700;
  line-height: 1;
  padding: 6px;
}

.agent-card__ident {
  display: flex;
  flex: 1 1 120px;
  flex-direction: column;
  gap: 1px;
  min-width: 0;
}

.agent-card__label {
  color: var(--text);
  font-family: var(--font-mono);
  font-size: var(--fs-sm);
  font-weight: 600;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.agent-card__role {
  color: var(--text-dim);
  font-size: var(--fs-2xs);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.agent-card__tokens {
  color: var(--text-muted);
  font-family: var(--font-mono);
  font-size: var(--fs-xs);
  font-variant-numeric: tabular-nums;
}

.agent-card__chevron {
  color: var(--text-dim);
  font-size: var(--fs-md);
  line-height: 1;
  transform: rotate(90deg);
  transition: transform var(--dur-base) var(--ease-out);
}

.agent-card__chevron--open {
  transform: rotate(270deg);
}

.agent-card__summary {
  color: var(--text-muted);
  font-size: var(--fs-xs);
  line-height: 1.55;
  margin: 0;
  white-space: pre-wrap;
}

.agent-card__summary--clamped {
  -webkit-box-orient: vertical;
  -webkit-line-clamp: 2;
  display: -webkit-box;
  overflow: hidden;
  white-space: normal;
}

.evidence-strip {
  border-top: 1px dashed var(--hairline);
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-2) var(--sp-3);
  padding-top: var(--sp-2);
}

.evidence-strip__item {
  color: var(--text-dim);
  font-family: var(--font-mono);
  font-size: var(--fs-2xs);
  letter-spacing: 0.01em;
}

.agent-card__body {
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
}

.agent-card__output {
  color: var(--text-muted);
  font-size: var(--fs-xs);
  line-height: 1.6;
  margin: 0;
  max-height: 260px;
  overflow: auto;
  white-space: pre-wrap;
}

.agent-card__files {
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-2);
}

.agent-card__file {
  background: var(--bg-elevated);
  border: 1px solid var(--hairline);
  border-radius: var(--radius-xs);
  color: var(--text-muted);
  font-family: var(--font-mono);
  font-size: var(--fs-2xs);
  overflow-wrap: anywhere;
  padding: 2px 6px;
}

.agent-card__logs {
  background: var(--bg-surface-2);
  border: 1px solid var(--hairline);
  border-radius: var(--radius-sm);
  padding: var(--sp-2) var(--sp-3);
}

.agent-card__logs-summary {
  align-items: baseline;
  color: var(--text-muted);
  cursor: pointer;
  display: flex;
  font-size: var(--fs-xs);
  gap: var(--sp-2);
  list-style: none;
}

.agent-card__logs-summary::-webkit-details-marker {
  display: none;
}

.agent-card__logs-summary:focus-visible {
  outline: 2px solid var(--accent);
  outline-offset: 2px;
}

.agent-card__logs-hint {
  color: var(--text-dim);
  font-size: var(--fs-2xs);
}

.agent-card__log-list {
  color: var(--text-dim);
  display: flex;
  flex-direction: column;
  font-family: var(--font-mono);
  font-size: var(--fs-2xs);
  gap: 4px;
  line-height: 1.5;
  list-style: none;
  margin: var(--sp-2) 0 0;
  max-height: 180px;
  overflow: auto;
  padding: 0;
}

.agent-card__event-kind {
  color: var(--text-muted);
  margin-right: var(--sp-2);
}

.agent-card__log-empty {
  color: var(--text-dim);
  font-size: var(--fs-2xs);
  margin: var(--sp-2) 0 0;
}

.agent-card__actions {
  display: flex;
  justify-content: flex-end;
}

.agent-card__jump {
  font-size: var(--fs-xs);
}

@media (max-width: 767.98px) {
  .agents__grid {
    grid-template-columns: minmax(0, 1fr);
  }
}

@media (prefers-reduced-motion: reduce) {
  .agent-card__chevron {
    transition: none;
  }
}
</style>
