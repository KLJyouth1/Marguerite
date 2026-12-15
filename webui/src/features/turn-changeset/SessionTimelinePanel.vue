<!--
  会话执行时间轴（默认折叠）。

  · 事件只来自后端 `sessions.timeline`（工具 / 编排 / 审批 / 失败 / 变更）；
  · 框选后的「只看该段」把 since/until 发给后端，界面显示后端返回的
    「范围内 N / 全会话 M」证据，而不是前端过滤；
  · 「回退该段改动」走 `sessions.timeline.revert`，后端只把窗内改动放进执行集合；
  · 「重跑失败节点」在后端没有执行器时禁用，并直接展示后端给出的限制原因。
-->
<template>
  <section
    class="stl"
    data-testid="session-timeline"
    :data-state="state"
    :aria-label="t('chat.timeline.title')"
  >
    <div class="stl__head">
      <button
        type="button"
        class="stl__toggle"
        :aria-expanded="expanded"
        :title="t('chat.timeline.toggle')"
        data-testid="session-timeline-toggle"
        @click="toggle"
      >
        <Icon name="clock" :size="13" aria-hidden="true" />
        <span class="stl__title">{{ t('chat.timeline.title') }}</span>
        <span v-if="response" class="stl__count" data-testid="session-timeline-count">
          {{ t('chat.timeline.count', { n: response.totals.events }) }}
        </span>
        <span v-if="totalKindChips.length" class="stl__kinds">
          <span
            v-for="chip in totalKindChips"
            :key="chip.kind"
            class="stl__kind"
            :class="`stl__kind--${chip.kind}`"
          >{{ chip.label }} {{ chip.count }}</span>
        </span>
        <Icon :name="expanded ? 'chevronDown' : 'chevronRight'" :size="11" aria-hidden="true" />
      </button>

      <div v-if="expanded && state === 'list'" class="stl__zoom">
        <button type="button" class="stl__tool" :title="t('chat.timeline.zoomOut')" @click="zoomBy(-1)">−</button>
        <span class="stl__zoom-label">{{ zoomLabel }}</span>
        <button type="button" class="stl__tool" :title="t('chat.timeline.zoomIn')" @click="zoomBy(1)">+</button>
        <button type="button" class="stl__tool stl__tool--text" :title="t('chat.timeline.fit')" @click="fitToWidth">
          {{ t('chat.timeline.fit') }}
        </button>
      </div>
    </div>

    <p v-if="state === 'degraded'" class="stl__note" data-testid="session-timeline-degraded">
      {{ t('chat.timeline.degraded') }}
    </p>
    <p v-else-if="state === 'error'" class="stl__note stl__note--danger" data-testid="session-timeline-error">
      {{ errorMessage || t('chat.timeline.loadFailed') }}
    </p>
    <p v-else-if="expanded && state === 'loading'" class="stl__note">{{ t('chat.timeline.loading') }}</p>
    <p v-else-if="expanded && state === 'empty'" class="stl__note" data-testid="session-timeline-empty">
      {{ t('chat.timeline.empty') }}
    </p>

    <div v-else-if="expanded && events.length" class="stl__body">
      <div class="stl__grid">
        <div class="stl__lane-labels" aria-hidden="true">
          <span class="stl__axis-spacer" />
          <span
            v-for="lane in visibleLanes"
            :key="lane.id"
            class="stl__lane-label"
            :class="`stl__lane-label--${lane.id}`"
          >{{ t(lane.labelKey) }}</span>
        </div>

        <div
          ref="viewportRef"
          class="stl__viewport"
          data-testid="session-timeline-viewport"
          @pointerdown="onPointerDown"
        >
          <div class="stl__canvas" :style="{ width: `${contentWidth}px` }">
            <div class="stl__axis">
              <span
                v-for="tick in ticks"
                :key="tick.ts"
                class="stl__tick"
                :style="{ left: `${xFor(tick.ts)}px` }"
              >{{ tick.label }}</span>
            </div>

            <div
              v-for="lane in visibleLanes"
              :key="lane.id"
              class="stl__lane"
              :class="`stl__lane--${lane.id}`"
            >
              <div class="stl__lane-track">
                <button
                  v-for="event in laneEvents(lane.id)"
                  :key="event.id"
                  type="button"
                  class="stl__event"
                  :class="[
                    `stl__event--${event.lane}`,
                    `stl__event--status-${event.status}`,
                  ]"
                  :style="{ left: `${xFor(event.ts)}px` }"
                  :title="eventTitle(event)"
                  data-testid="session-timeline-event"
                  :data-event-kind="event.kind"
                  :data-event-source="event.source"
                  @click.stop="focusEvent(event)"
                >
                  <span class="stl__dot" />
                  <span v-if="showEventLabels" class="stl__event-label">{{ event.label }}</span>
                </button>
              </div>
            </div>

            <div
              v-if="selection"
              class="stl__selection"
              data-testid="session-timeline-selection"
              :style="selectionStyle"
            />
            <div
              v-if="draftSelection"
              class="stl__selection stl__selection--draft"
              :style="draftSelectionStyle"
            />
          </div>
        </div>
      </div>

      <p class="stl__hint">{{ t('chat.timeline.selectHint') }}</p>

      <div v-if="selection" class="stl__scope" data-testid="session-timeline-scope">
        <div class="stl__scope-head">
          <Icon name="clock" :size="12" aria-hidden="true" />
          <span class="stl__scope-range" data-testid="session-timeline-range">
            {{ t('chat.timeline.range', {
              from: formatTimelineClock(selection.sinceMs),
              to: formatTimelineClock(selection.untilMs),
            }) }}
          </span>
          <span v-if="scopeEvidence" class="stl__scope-evidence" data-testid="session-timeline-evidence">
            {{ scopeEvidence }}
          </span>
        </div>

        <div class="stl__scope-actions">
          <button
            type="button"
            class="stl__action stl__action--primary"
            :disabled="loading"
            data-testid="session-timeline-view-scope"
            @click="applyScope"
          >
            {{ t('chat.timeline.scopeView') }}
          </button>
          <button
            type="button"
            class="stl__action stl__action--danger"
            :disabled="!capabilities.revert || reverting || loading"
            data-testid="session-timeline-revert-scope"
            @click="revertScope"
          >
            {{ reverting ? t('chat.timeline.reverting') : t('chat.timeline.scopeRevert') }}
          </button>
          <button
            type="button"
            class="stl__action"
            :disabled="!capabilities.rerun || loading"
            :title="capabilities.rerunReason || t('chat.timeline.rerunUnavailableShort')"
            data-testid="session-timeline-rerun-scope"
            @click="rerunScope"
          >
            {{ t('chat.timeline.scopeRerun') }}
          </button>
          <button
            type="button"
            class="stl__action"
            :disabled="loading"
            data-testid="session-timeline-clear"
            @click="clearScope"
          >
            {{ t('chat.timeline.clear') }}
          </button>
        </div>

        <p
          v-if="!capabilities.rerun && capabilities.rerunReason"
          class="stl__note stl__note--warn"
          data-testid="session-timeline-rerun-limit"
        >
          {{ t('chat.timeline.rerunUnavailable', { reason: capabilities.rerunReason }) }}
        </p>
        <p v-if="revertError" class="stl__note stl__note--danger" role="alert">
          {{ revertError }}
        </p>
        <p
          v-if="revertResult"
          class="stl__note"
          data-testid="session-timeline-revert-result"
        >
          {{ t('chat.timeline.revertEvidence', {
            candidates: revertResult.candidates,
            total: revertResult.totalSessionChanges,
            excluded: revertResult.excludedByRange,
            reverted: revertResult.reverted,
            failed: revertResult.failed,
          }) }}
        </p>
      </div>

      <div class="stl__list-wrap">
        <div class="stl__list-head">
          <span>{{ listTitle }}</span>
          <span class="stl__list-count">{{ t('chat.timeline.showing', { n: listedEvents.length }) }}</span>
        </div>
        <ul class="stl__list" data-testid="session-timeline-list">
          <li v-for="event in listedEvents" :key="`row-${event.id}`" class="stl__row">
            <time class="stl__row-time" :datetime="event.at">{{ formatTimelineClock(event.ts) }}</time>
            <span class="stl__row-kind" :class="`stl__row-kind--${event.lane}`">{{ kindLabel(event) }}</span>
            <span class="stl__row-label">{{ event.label }}</span>
            <span v-if="event.detail" class="stl__row-detail">{{ event.detail }}</span>
            <span class="stl__row-source" :title="event.source">{{ sourceLabel(event) }}</span>
          </li>
        </ul>
      </div>
    </div>
  </section>
</template>

<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import Icon from '@/components/Icon.vue'
import { useRpcStore } from '@/stores/rpc'
import {
  TIMELINE_LANES,
  clampRange,
  eventsInRange,
  formatElapsed,
  formatTimelineClock,
  formatTimelineTime,
  tickIntervalMs,
  timelineDomain,
  zoomedPxPerSecond,
  type SelectionRange,
  type SessionTimelineEvent,
  type TimelineLaneId,
} from './timelineModel'
import { useSessionTimeline } from './useSessionTimeline'

const props = defineProps<{
  sessionKey: string
  /** 回合结束等信号变化时，若面板已展开则重载（折叠时只标脏）。 */
  refreshToken?: string | number
}>()

const { t } = useI18n()
const rpc = useRpcStore()
const timeline = useSessionTimeline({
  rpc,
  sessionKey: () => props.sessionKey,
})

const expanded = ref(false)
const stale = ref(false)
const zoom = ref(2)
const viewportRef = ref<HTMLElement | null>(null)
const selection = ref<SelectionRange | null>(null)
const dragging = ref(false)
const draftStart = ref<number | null>(null)
const draftEnd = ref<number | null>(null)
const draftSelection = ref<SelectionRange | null>(null)
const focusedEvent = ref<SessionTimelineEvent | null>(null)
const revertError = ref('')

const PAD_LEFT = 18
const PAD_RIGHT = 24

const { state, response, errorMessage, loading, reverting, scopedView, revertResult } = timeline
const events = computed(() => response.value?.events ?? [])
const capabilities = computed(() => response.value?.capabilities ?? {
  view: false,
  revert: false,
  rerun: false,
  rerunReason: '',
})
const domain = computed(() => timelineDomain(events.value))
const pxPerSecond = computed(() => zoomedPxPerSecond(zoom.value))
const pxPerMs = computed(() => pxPerSecond.value / 1000)

const contentWidth = computed(() => {
  const spanMs = Math.max(1, domain.value.end - domain.value.start)
  return Math.max(320, spanMs * pxPerMs.value + PAD_LEFT + PAD_RIGHT)
})

const visibleLanes = computed(() => TIMELINE_LANES.filter(lane =>
  lane.id !== 'config' || laneEvents('config').length > 0,
))

const showEventLabels = computed(() => events.value.length <= 24 || pxPerSecond.value >= 6)

const totalKindChips = computed(() => {
  const byKind = response.value?.totals.byKind ?? {}
  return (['tool', 'orchestration', 'approval', 'failure', 'change', 'config'] as const)
    .map(kind => ({ kind, count: Number(byKind[kind] ?? 0), label: kindLabelById(kind) }))
    .filter(item => item.count > 0)
})

const zoomLabel = computed(() => `${pxPerSecond.value.toFixed(pxPerSecond.value < 1 ? 1 : 0)} px/s`)

const ticks = computed(() => {
  const interval = tickIntervalMs(pxPerSecond.value)
  const start = Math.floor(domain.value.start / interval) * interval
  const out: Array<{ ts: number, label: string }> = []
  for (let ts = start; ts <= domain.value.end + interval; ts += interval) {
    if (ts < domain.value.start - interval) continue
    out.push({
      ts,
      label: interval >= 60_000
        ? formatTimelineClock(ts, false)
        : formatTimelineClock(ts, true),
    })
    if (out.length > 80) break
  }
  return out
})

const scopeEvidence = computed(() => {
  const data = response.value
  if (!data || !scopedView.value) return ''
  return t('chat.timeline.backendScoped', {
    inScope: data.scopeTotals.events,
    total: data.totals.events,
    excluded: data.scopeTotals.excludedByRange ?? 0,
  })
})

const listedEvents = computed(() => {
  if (focusedEvent.value) return [focusedEvent.value]
  if (selection.value) {
    return eventsInRange(events.value, selection.value).slice(-40)
  }
  return events.value.slice(-40)
})

const listTitle = computed(() => {
  if (focusedEvent.value) return t('chat.timeline.focusedEvent')
  if (scopedView.value) return t('chat.timeline.scopedEvents')
  if (selection.value) return t('chat.timeline.selectionPreview')
  return t('chat.timeline.allEvents')
})

function kindLabelById(kind: string): string {
  const key = `chat.timeline.kind.${kind}`
  const translated = t(key)
  return translated === key ? kind : translated
}

function kindLabel(event: SessionTimelineEvent): string {
  return kindLabelById(event.kind)
}

function sourceLabel(event: SessionTimelineEvent): string {
  const map: Record<string, string> = {
    'session_messages': t('chat.timeline.source.sessionMessages'),
    'turn_attempts': t('chat.timeline.source.turnAttempts'),
    'file_ledger': t('chat.timeline.source.fileLedger'),
    'artifact_ledger': t('chat.timeline.source.artifactLedger'),
    'event_bus': t('chat.timeline.source.eventBus'),
  }
  return map[event.source] || event.source
}

function eventTitle(event: SessionTimelineEvent): string {
  return [
    formatTimelineTime(event.ts),
    event.label,
    event.detail,
    sourceLabel(event),
    event.elapsedMs !== null ? formatElapsed(event.elapsedMs) : '',
  ].filter(Boolean).join('\n')
}

function laneEvents(lane: TimelineLaneId): SessionTimelineEvent[] {
  return events.value.filter(event => event.lane === lane)
}

function xFor(ts: number): number {
  return PAD_LEFT + (ts - domain.value.start) * pxPerMs.value
}

const selectionStyle = computed(() => {
  if (!selection.value) return {}
  const left = xFor(selection.value.sinceMs)
  const width = Math.max(2, xFor(selection.value.untilMs) - left)
  return { left: `${left}px`, width: `${width}px` }
})

const draftSelectionStyle = computed(() => {
  if (!draftSelection.value) return {}
  const left = xFor(draftSelection.value.sinceMs)
  const width = Math.max(2, xFor(draftSelection.value.untilMs) - left)
  return { left: `${left}px`, width: `${width}px` }
})

function localX(clientX: number): number {
  const viewport = viewportRef.value
  if (!viewport) return 0
  const rect = viewport.getBoundingClientRect()
  return clientX - rect.left + viewport.scrollLeft
}

function tsAt(x: number): number {
  return domain.value.start + (x - PAD_LEFT) / Math.max(pxPerMs.value, 0.0001)
}

function onPointerDown(event: PointerEvent) {
  if (event.button !== 0) return
  if ((event.target as HTMLElement | null)?.closest('button,a,input,textarea,select')) return
  const x = localX(event.clientX)
  dragging.value = true
  draftStart.value = x
  draftEnd.value = x
  draftSelection.value = null
  window.addEventListener('pointermove', onPointerMove)
  window.addEventListener('pointerup', onPointerUp, { once: true })
}

function onPointerMove(event: PointerEvent) {
  if (!dragging.value || draftStart.value === null) return
  draftEnd.value = localX(event.clientX)
  const startX = Math.min(draftStart.value, draftEnd.value)
  const endX = Math.max(draftStart.value, draftEnd.value)
  if (endX - startX >= 4) {
    draftSelection.value = clampRange(
      tsAt(startX),
      tsAt(endX),
      domain.value.start,
      domain.value.end,
    )
  }
}

function onPointerUp() {
  window.removeEventListener('pointermove', onPointerMove)
  if (draftStart.value !== null && draftEnd.value !== null) {
    const startX = Math.min(draftStart.value, draftEnd.value)
    const endX = Math.max(draftStart.value, draftEnd.value)
    if (endX - startX >= 4) {
      selection.value = clampRange(
        tsAt(startX),
        tsAt(endX),
        domain.value.start,
        domain.value.end,
      )
    } else {
      // 单击：给一个 10 秒窗口，方便键盘/触控在没有拖拽时也能定位。
      const center = tsAt(startX)
      selection.value = clampRange(
        center - 5_000,
        center + 5_000,
        domain.value.start,
        domain.value.end,
      )
    }
  }
  dragging.value = false
  draftStart.value = null
  draftEnd.value = null
  draftSelection.value = null
  focusedEvent.value = null
  revertError.value = ''
}

function focusEvent(event: SessionTimelineEvent) {
  focusedEvent.value = event
}

// 范围变化后，焦点事件若不在范围内就不再展示。
watch(selection, range => {
  if (focusedEvent.value && range) {
    const event = focusedEvent.value
    if (event.ts < range.sinceMs || event.ts > range.untilMs) focusedEvent.value = null
  }
})

function toggle() {
  expanded.value = !expanded.value
  if (expanded.value) {
    if (!response.value || stale.value) {
      stale.value = false
      void timeline.load(selection.value)
    }
  }
}

function zoomBy(direction: -1 | 1) {
  const factor = direction === 1 ? 1.6 : 0.625
  zoom.value = Math.min(60, Math.max(0.2, zoom.value * factor))
}

async function fitToWidth() {
  await nextTick()
  const viewport = viewportRef.value
  if (!viewport) return
  const spanSeconds = Math.max(1, (domain.value.end - domain.value.start) / 1000)
  const available = Math.max(160, viewport.clientWidth - PAD_LEFT - PAD_RIGHT)
  zoom.value = Math.min(60, Math.max(0.2, available / spanSeconds))
}

async function applyScope() {
  if (!selection.value) return
  focusedEvent.value = null
  revertError.value = ''
  await timeline.load(selection.value)
}

async function revertScope() {
  if (!selection.value) return
  revertError.value = ''
  const result = await timeline.revertRange(selection.value)
  if (!result) {
    revertError.value = t('chat.timeline.revertFailed', {
      error: capabilities.value.revert ? 'unknown' : t('chat.timeline.revertUnsupported'),
    })
    return
  }
  if (!result.ok) {
    revertError.value = t('chat.timeline.revertFailed', {
      error: result.error || result.code || 'unknown',
    })
  }
}

function rerunScope() {
  // 后端 capabilities.rerun=false 时按钮已禁用；这里只在真支持时才可能被调用。
}

function clearScope() {
  selection.value = null
  draftSelection.value = null
  focusedEvent.value = null
  revertError.value = ''
  void timeline.load(null)
}

watch(() => props.sessionKey, () => {
  selection.value = null
  focusedEvent.value = null
  stale.value = false
  if (expanded.value) void timeline.load(null)
  else response.value = null
})

watch(() => props.refreshToken, () => {
  if (!expanded.value) {
    stale.value = true
    return
  }
  void timeline.load(selection.value)
})

onBeforeUnmount(() => {
  window.removeEventListener('pointermove', onPointerMove)
})
</script>

<style scoped>
.stl {
  width: 100%;
  min-width: 0;
  margin: 0.75rem 0 0;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-elevated, var(--bg-surface));
  color: var(--text);
  font-size: var(--fs-xs);
  overflow: hidden;
}

.stl__head {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  min-width: 0;
  padding: var(--sp-2) var(--sp-3);
}

.stl__toggle {
  display: flex;
  flex: 1 1 auto;
  align-items: center;
  gap: var(--sp-2);
  min-width: 0;
  padding: 0;
  border: 0;
  background: transparent;
  color: var(--text);
  font: inherit;
  text-align: start;
  cursor: pointer;
}

.stl__toggle:focus-visible,
.stl__tool:focus-visible,
.stl__action:focus-visible,
.stl__event:focus-visible {
  outline: none;
  box-shadow: var(--focus-ring);
}

.stl__title {
  font-weight: 600;
  white-space: nowrap;
}

.stl__count {
  flex: 0 0 auto;
  color: var(--text-dim);
  font-variant-numeric: tabular-nums;
}

.stl__kinds {
  display: inline-flex;
  flex-wrap: wrap;
  gap: var(--sp-1);
  min-width: 0;
}

.stl__kind {
  padding: 0 var(--sp-1);
  border-radius: var(--radius-pill);
  background: var(--bg-hover);
  color: var(--text-muted);
  font-size: var(--fs-2xs);
  white-space: nowrap;
}

.stl__kind--tool { color: var(--accent); }
.stl__kind--orchestration { color: var(--text); }
.stl__kind--approval { color: var(--warn); }
.stl__kind--failure { color: var(--danger); }
.stl__kind--change,
.stl__kind--config { color: var(--ok); }

.stl__zoom {
  display: inline-flex;
  flex: 0 0 auto;
  align-items: center;
  gap: var(--sp-1);
}

.stl__tool {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  min-width: 1.5rem;
  height: 1.5rem;
  padding: 0 var(--sp-1);
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  background: transparent;
  color: var(--text-muted);
  font: inherit;
  cursor: pointer;
}

.stl__tool:hover {
  background: var(--bg-hover);
  color: var(--text);
}

.stl__tool--text {
  font-size: var(--fs-2xs);
  white-space: nowrap;
}

.stl__zoom-label {
  min-width: 3.6rem;
  color: var(--text-dim);
  font-family: var(--font-mono);
  font-size: var(--fs-2xs);
  text-align: center;
}

.stl__note {
  margin: 0;
  padding: 0 var(--sp-3) var(--sp-2);
  color: var(--text-muted);
  line-height: 1.55;
}

.stl__note--danger { color: var(--danger); }
.stl__note--warn { color: var(--warn); }

.stl__body {
  padding: 0 var(--sp-3) var(--sp-3);
}

.stl__grid {
  display: flex;
  min-width: 0;
  border-top: 1px solid var(--hairline);
}

.stl__lane-labels {
  display: flex;
  flex: 0 0 4.25rem;
  flex-direction: column;
  padding-top: 0;
  border-right: 1px solid var(--hairline);
}

.stl__axis-spacer {
  height: 1.5rem;
}

.stl__lane-label {
  display: flex;
  align-items: center;
  height: 1.75rem;
  color: var(--text-dim);
  font-size: var(--fs-2xs);
  white-space: nowrap;
}

.stl__lane-label--failure { color: var(--danger); }
.stl__lane-label--approval { color: var(--warn); }

.stl__viewport {
  flex: 1 1 auto;
  min-width: 0;
  overflow-x: auto;
  overflow-y: hidden;
  cursor: crosshair;
  touch-action: pan-x;
}

.stl__canvas {
  position: relative;
  min-height: 1.5rem + 1.75rem * 6;
  padding-bottom: 2px;
}

.stl__axis {
  position: relative;
  height: 1.5rem;
  border-bottom: 1px solid var(--hairline);
}

.stl__tick {
  position: absolute;
  top: 2px;
  color: var(--text-dim);
  font-family: var(--font-mono);
  font-size: var(--fs-2xs);
  white-space: nowrap;
  transform: translateX(-50%);
}

.stl__lane {
  position: relative;
  height: 1.75rem;
  border-bottom: 1px dashed var(--hairline);
}

.stl__lane-track {
  position: absolute;
  inset: 0;
}

.stl__event {
  position: absolute;
  top: 50%;
  display: inline-flex;
  align-items: center;
  gap: 3px;
  max-width: 11rem;
  padding: 0 var(--sp-1);
  border: 1px solid transparent;
  border-radius: var(--radius-sm);
  background: transparent;
  color: var(--text-muted);
  font: inherit;
  font-size: var(--fs-2xs);
  white-space: nowrap;
  cursor: pointer;
  transform: translate(-4px, -50%);
}

.stl__event:hover {
  z-index: 2;
  background: var(--bg-hover);
  color: var(--text);
}

.stl__dot {
  flex: 0 0 auto;
  width: 7px;
  height: 7px;
  border-radius: 50%;
  background: var(--text-dim);
  box-shadow: 0 0 0 2px color-mix(in srgb, var(--bg-surface) 82%, transparent);
}

.stl__event--tool .stl__dot { background: var(--accent); }
.stl__event--orchestration .stl__dot { background: color-mix(in srgb, var(--text) 70%, var(--bg)); }
.stl__event--approval .stl__dot { background: var(--warn); }
.stl__event--failure .stl__dot { background: var(--danger); }
.stl__event--change .stl__dot,
.stl__event--config .stl__dot { background: var(--ok); }

.stl__event--status-error .stl__dot,
.stl__event--status-denied .stl__dot {
  background: var(--danger);
  box-shadow: 0 0 0 3px color-mix(in srgb, var(--danger) 20%, transparent);
}

.stl__event--status-pending .stl__dot {
  background: var(--warn);
  box-shadow: 0 0 0 3px color-mix(in srgb, var(--warn) 18%, transparent);
}

.stl__event-label {
  max-width: 9rem;
  overflow: hidden;
  text-overflow: ellipsis;
}

.stl__selection {
  position: absolute;
  top: 1.5rem;
  bottom: 0;
  border-left: 1px solid var(--accent);
  border-right: 1px solid var(--accent);
  background: color-mix(in srgb, var(--accent) 12%, transparent);
  pointer-events: none;
}

.stl__selection--draft {
  background: color-mix(in srgb, var(--accent) 18%, transparent);
}

.stl__hint {
  margin: 0.375rem 0 0;
  color: var(--text-dim);
  font-size: var(--fs-2xs);
}

.stl__scope {
  margin-top: var(--sp-2);
  padding: var(--sp-2) var(--sp-2);
  border: 1px solid color-mix(in srgb, var(--accent) 28%, var(--border));
  border-radius: var(--radius-sm);
  background: color-mix(in srgb, var(--accent) 5%, var(--bg-surface));
}

.stl__scope-head {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--sp-2);
}

.stl__scope-range {
  color: var(--text);
  font-family: var(--font-mono);
  font-size: var(--fs-2xs);
  font-variant-numeric: tabular-nums;
}

.stl__scope-evidence {
  flex: 1 1 auto;
  color: var(--text-muted);
  font-size: var(--fs-2xs);
}

.stl__scope-actions {
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-1);
  margin-top: var(--sp-1);
}

.stl__action {
  padding: 2px 8px;
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  background: transparent;
  color: var(--text-muted);
  font: inherit;
  font-size: var(--fs-2xs);
  white-space: nowrap;
  cursor: pointer;
}

.stl__action:hover:not(:disabled) {
  background: var(--bg-hover);
  color: var(--text);
}

.stl__action:disabled {
  opacity: var(--state-disabled-opacity);
  cursor: not-allowed;
}

.stl__action--primary {
  border-color: color-mix(in srgb, var(--accent) 45%, var(--border));
  color: var(--accent);
}

.stl__action--danger {
  border-color: color-mix(in srgb, var(--danger) 35%, var(--border));
  color: var(--danger);
}

.stl__scope .stl__note {
  padding: var(--sp-1) 0 0;
}

.stl__list-wrap {
  margin-top: var(--sp-2);
  border-top: 1px solid var(--hairline);
}

.stl__list-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--sp-2);
  padding: var(--sp-1) 0;
  color: var(--text-dim);
  font-size: var(--fs-2xs);
}

.stl__list-count {
  font-family: var(--font-mono);
}

.stl__list {
  display: flex;
  flex-direction: column;
  gap: 2px;
  max-height: 14rem;
  margin: 0;
  padding: 0;
  overflow-y: auto;
  list-style: none;
}

.stl__row {
  display: flex;
  align-items: baseline;
  gap: var(--sp-2);
  min-width: 0;
  padding: 1px 0;
}

.stl__row-time {
  flex: 0 0 auto;
  color: var(--text-dim);
  font-family: var(--font-mono);
  font-size: var(--fs-2xs);
  font-variant-numeric: tabular-nums;
}

.stl__row-kind {
  flex: 0 0 auto;
  padding: 0 var(--sp-1);
  border-radius: var(--radius-xs);
  background: var(--bg-hover);
  color: var(--text-muted);
  font-size: var(--fs-2xs);
}

.stl__row-kind--failure { color: var(--danger); }
.stl__row-kind--approval { color: var(--warn); }
.stl__row-kind--tool { color: var(--accent); }
.stl__row-kind--change,
.stl__row-kind--config { color: var(--ok); }

.stl__row-label {
  flex: 0 1 auto;
  min-width: 0;
  overflow: hidden;
  color: var(--text);
  text-overflow: ellipsis;
  white-space: nowrap;
}

.stl__row-detail {
  flex: 1 1 auto;
  min-width: 0;
  overflow: hidden;
  color: var(--text-muted);
  text-overflow: ellipsis;
  white-space: nowrap;
}

.stl__row-source {
  flex: 0 0 auto;
  color: var(--text-dim);
  font-size: var(--fs-2xs);
}

@media (max-width: 767.98px) {
  .stl__row-detail,
  .stl__row-source,
  .stl__kinds {
    display: none;
  }

  .stl__lane-labels {
    flex-basis: 3.4rem;
  }
}
</style>
