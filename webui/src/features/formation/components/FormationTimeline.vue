<template>
  <section class="timeline">
    <header class="timeline__head">
      <div>
        <span class="control-panel__eyebrow">{{ C.timeline.eyebrow }}</span>
        <h2 class="timeline__title">{{ C.timeline.title }}</h2>
      </div>
      <p class="timeline__hint">{{ C.timeline.hint }}</p>
    </header>

    <div v-if="!run" class="timeline__empty" data-testid="formation-timeline-empty">
      <strong>{{ phase === 'disconnected' ? C.timeline.emptyDisconnected : C.timeline.empty }}</strong>
    </div>

    <ol v-else-if="events.length" class="timeline__list" data-testid="formation-timeline-list">
      <li v-for="(event, index) in events" :key="`${event.kind}-${index}`" class="event">
        <span class="event__index" aria-hidden="true">{{ index + 1 }}</span>
        <div class="event__body">
          <div class="event__head">
            <span class="event__kind">{{ event.kind }}</span>
            <span v-if="event.nodeId" class="event__chip">{{ C.timeline.node }} {{ event.nodeId }}</span>
            <span v-if="event.role" class="event__chip">{{ C.timeline.role }} {{ event.role }}</span>
          </div>
          <p v-if="event.reason" class="event__reason">{{ event.reason }}</p>
          <details v-if="hasData(event)" class="event__data">
            <summary class="event__data-summary">{{ C.timeline.item }} #{{ index + 1 }}</summary>
            <pre class="event__json">{{ prettyData(event) }}</pre>
          </details>
          <p v-else class="event__reason event__reason--muted">{{ C.timeline.emptyData }}</p>
        </div>
      </li>
    </ol>

    <div v-else class="timeline__empty" data-testid="formation-timeline-no-events">
      <strong>{{ C.timeline.empty }}</strong>
    </div>
  </section>
</template>

<script setup lang="ts">
import { computed } from 'vue'
import { C } from '../copy'
import type { FormationEvent, FormationRun } from '../types'

const props = defineProps<{
  run: FormationRun | null
  phase: 'disconnected' | 'compiling' | 'ready' | 'running' | 'done' | 'error'
}>()

const events = computed(() => props.run?.events ?? [])

function hasData(event: FormationEvent): boolean {
  return event.data !== null && event.data !== undefined
}

function prettyData(event: FormationEvent): string {
  try {
    return JSON.stringify(event.data, null, 2)
  } catch (error) {
    // 循环引用等无法序列化时降级为字符串；留痕便于发现异常事件载荷。
    console.warn('FormationTimeline: event data is not serializable', error)
    return String(event.data)
  }
}
</script>

<style scoped>
.timeline {
  display: flex;
  flex-direction: column;
  gap: var(--sp-4);
}

.timeline__head {
  align-items: flex-start;
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-3);
  justify-content: space-between;
}

.timeline__title {
  font-size: var(--fs-lg);
  font-weight: 600;
  margin: 0;
}

.timeline__hint {
  color: var(--text-dim);
  font-size: var(--fs-xs);
  line-height: 1.5;
  margin: 0;
  max-width: 60ch;
}

.timeline__empty {
  background: var(--bg-surface);
  border: 1px dashed var(--border);
  border-radius: var(--radius-card);
  padding: var(--sp-4) var(--sp-5);
}

.timeline__empty strong {
  color: var(--text);
  font-size: var(--fs-sm);
}

.timeline__list {
  display: flex;
  flex-direction: column;
  gap: 0;
  list-style: none;
  margin: 0;
  padding: 0;
}

.event {
  display: flex;
  gap: var(--sp-3);
  position: relative;
}

.event::before {
  background: var(--hairline);
  bottom: 0;
  content: "";
  left: 11px;
  position: absolute;
  top: 22px;
  width: 1px;
}

.event:last-child::before {
  display: none;
}

.event__index {
  background: var(--bg-elevated);
  border: 1px solid var(--hairline);
  border-radius: 50%;
  color: var(--text-dim);
  flex: 0 0 auto;
  font-family: var(--font-mono);
  font-size: var(--fs-2xs);
  height: 22px;
  line-height: 20px;
  text-align: center;
  width: 22px;
  z-index: 1;
}

.event__body {
  border-bottom: 1px dashed var(--hairline);
  display: flex;
  flex-direction: column;
  gap: var(--sp-1);
  min-width: 0;
  padding: var(--sp-2) 0 var(--sp-3);
  width: 100%;
}

.event:last-child .event__body {
  border-bottom: 0;
}

.event__head {
  align-items: baseline;
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-2);
}

.event__kind {
  color: var(--text);
  font-family: var(--font-mono);
  font-size: var(--fs-xs);
  font-weight: 600;
}

.event__chip {
  background: var(--bg-elevated);
  border: 1px solid var(--hairline);
  border-radius: var(--radius-pill);
  color: var(--text-dim);
  font-family: var(--font-mono);
  font-size: var(--fs-2xs);
  padding: 1px 8px;
}

.event__reason {
  color: var(--text-muted);
  font-size: var(--fs-xs);
  line-height: 1.5;
  margin: 0;
  overflow-wrap: anywhere;
}

.event__reason--muted {
  color: var(--text-dim);
}

.event__data {
  margin-top: 2px;
}

.event__data-summary {
  color: var(--text-dim);
  cursor: pointer;
  font-size: var(--fs-2xs);
  list-style: none;
}

.event__data-summary::-webkit-details-marker {
  display: none;
}

.event__json {
  background: var(--bg-surface-2);
  border: 1px solid var(--hairline);
  border-radius: var(--radius-sm);
  color: var(--text-dim);
  font-family: var(--font-mono);
  font-size: var(--fs-2xs);
  line-height: 1.5;
  margin: var(--sp-2) 0 0;
  max-height: 220px;
  overflow: auto;
  padding: var(--sp-2);
  white-space: pre-wrap;
}
</style>
