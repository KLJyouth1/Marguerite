<template>
  <div
    class="router-fx"
    :data-source="message.routerSource"
    :data-observe="message.routerObserve ? 'true' : undefined"
    :data-static="message.routerStatic ? 'true' : undefined"
    :data-settled="routerDataSettled"
    :data-panel="message.routerPanel || 'real-candidates'"
    :data-phase="isEnsemblePanel ? undefined : motionPhase"
    :aria-label="routerAriaLabel"
    :aria-busy="isEnsemblePanel ? undefined : motionPhase === 'scanning' ? 'true' : 'false'"
    :role="isEnsemblePanel ? undefined : 'group'"
  >
    <template v-if="isEnsemblePanel">
      <button
        class="router-fx-ensemble"
        type="button"
        :aria-label="ensembleButtonLabel"
        :aria-expanded="inspectorOpen ? 'true' : 'false'"
        :aria-controls="inspectorId"
        :aria-busy="!isEnsembleDone ? 'true' : 'false'"
        :disabled="!hasInspector"
        data-testid="router-ensemble-toggle"
        @click="toggleInspector"
      >
        <span :class="['router-fx-ensemble__dot', { done: isEnsembleDone, pending: !hasEnsembleModels }]" aria-hidden="true"></span>
        <span class="router-fx-ensemble__label" role="status" aria-live="polite">
          <span v-if="isBloomPanel" class="router-fx-ensemble__bloom" aria-hidden="true">{{ t('chat.routerFx.swarmBadge') }}</span>
          {{ ensembleStatusLabel }}
        </span>
        <span class="router-fx-ensemble__badge" :title="routeBadge.label">
          <Icon :name="routeBadge.icon" :size="13" />
          <span v-if="routeBadge.tokens" class="router-fx-route-tokens" :title="routeTokenTitle">
            <Icon name="coins" :size="11" aria-hidden="true" />{{ routeBadge.tokens }}
          </span>
        </span>
        <span class="router-fx-ensemble__meta">{{ ensembleMetaLabel }}</span>
        <span v-if="!isEnsembleDone" class="router-fx-ensemble__scan" aria-hidden="true"></span>
      </button>

      <div
        v-if="inspectorOpen && hasInspector"
        :id="inspectorId"
        class="router-fx-inspector"
        data-testid="router-ensemble-inspector"
      >
        <div class="router-fx-inspector__head">
          <span class="router-fx-inspector__title">{{ inspectorTitle }}</span>
          <span class="router-fx-inspector__mode">{{ ensembleInspectorMeta }}</span>
        </div>
        <div class="router-fx-inspector__rows">
          <div
            v-for="model in ensembleModels"
            :key="`${model.role}:${model.provider}:${model.model}:${model.sampleIndex || 0}`"
            class="router-fx-inspector__row"
            :class="{
              'router-fx-inspector__row--running': model.status === 'running',
              'router-fx-inspector__row--failed': model.status === 'failed',
              'router-fx-inspector__row--skipped': model.status === 'skipped',
            }"
            :data-status="model.status || undefined"
          >
            <span class="router-fx-inspector__role" :title="model.role">{{ model.role }}</span>
            <span class="router-fx-inspector__model" :title="model.model">{{ model.modelShort }}</span>
            <span class="router-fx-inspector__usage" :title="ensembleModelTitle(model)">
              <span
                v-if="model.status === 'running'"
                class="router-fx-inspector__spin"
                aria-hidden="true"
              ></span>
              <template v-else-if="model.status === 'skipped'">{{ ensembleModelSkipped(model) }}</template>
              <template v-else-if="model.status === 'failed'">{{ ensembleModelFailure(model) }}</template>
              <template v-else>{{ ensembleModelUsage(model) }}</template>
            </span>
          </div>
          <div
            v-if="!hasEnsembleModels"
            class="router-fx-inspector__row router-fx-inspector__row--empty"
            data-testid="router-ensemble-detail-unavailable"
          >
            <span class="router-fx-inspector__empty">{{ emptyTraceLabel }}</span>
          </div>
        </div>
        <div class="router-fx-inspector__foot">
          <span>{{ fallbackLabel }}</span>
          <span>{{ t('chat.routerFx.ensembleRouterPoolHidden') }}</span>
        </div>
      </div>
    </template>

    <template v-else>
      <div class="router-fx-header">
        <span class="glyph">&#8592;</span>
        <span class="title">{{ t('chat.aiModelRouter') }}</span>
        <span class="glyph">&#8594;</span>
        <span v-if="routeBadge.icon" class="router-fx-route-badge" :title="routeBadge.label">
          <Icon :name="routeBadge.icon" :size="13" />
          <span v-if="routeBadge.tokens" class="router-fx-route-tokens" :title="routeTokenTitle">
            <Icon name="coins" :size="11" aria-hidden="true" />{{ routeBadge.tokens }}
          </span>
        </span>
        <span
          v-if="activeFailover"
          class="router-fx-failover"
          :title="failoverTitle"
          data-testid="router-failover"
        >
          <Icon name="alertTriangle" :size="12" aria-hidden="true" />
          <span class="router-fx-failover__label" :title="failoverLabel">{{ failoverLabel }}</span>
        </span>
      </div>
      <div ref="gridElement" class="router-fx-grid" :style="gridStyle">
        <div
          v-for="(cell, cellIndex) in gridCells"
          :key="cell.tiers?.join(':') || `${cell.displayName}-${cellIndex}`"
          class="router-fx-cell"
          :data-cell-idx="cellIndex"
          :data-scan-active="cellIndex === scanIndex ? 'true' : undefined"
          :class="{
            win: cellIndex === visibleWinnerIndex,
            'scan-active': cellIndex === scanIndex,
          }"
        >
          <span class="nm" :title="cell.displayName" :aria-label="cell.displayName">
            <span class="nm-base" :title="cell.displayName">{{ cell.displayName }}</span>
            <span class="nm-win" aria-hidden="true" :title="cell.displayName">{{ cell.displayName }}</span>
          </span>
        </div>
        <span
          v-if="motionPhase === 'scanning'"
          class="router-fx-selector"
          :class="{ visible: selectorVisible }"
          :style="selectorStyle"
          aria-hidden="true"
        ></span>
      </div>
      <span
        class="router-fx-sr-only"
        role="status"
        aria-live="polite"
        aria-atomic="true"
      >{{ resultAnnouncement }}</span>
    </template>
  </div>
</template>

<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { useMediaQuery } from '@/composables/chat/useMediaQuery'
import type { ChatEnsembleMetaModel, ChatRenderedMessage } from '@/types/chat'
import Icon from '@/components/Icon.vue'
import type { IconName } from '@/utils/icons'

const ROUTER_FX_SCAN_STEP_MS = 190
const ROUTER_FX_SCAN_WINDOW_MS = 600

type RouterFxMotionPhase = 'idle' | 'scanning' | 'locked' | 'static'

const { t } = useI18n()

const props = defineProps<{
  message: ChatRenderedMessage
}>()

const inspectorOpen = ref(false)
const motionPhase = ref<RouterFxMotionPhase>('idle')
const scanIndex = ref(-1)
const resultAnnouncement = ref('')
const selectorVisible = ref(false)
const selectorStyle = ref<Record<string, string>>({})
const gridElement = ref<HTMLElement | null>(null)
const gridCells = computed(() => props.message.gridCells || [])
const ensemble = computed(() => props.message.ensemble)
const ensembleModels = computed(() => ensemble.value?.models || [])
const isEnsemblePanel = computed(() => props.message.routerPanel === 'llm-ensemble')
const isBloomPanel = computed(() =>
  isEnsemblePanel.value
  && (props.message.routerSource === 'bloom_ensemble' || props.message.routerMode === 'bloom_ensemble'),
)
const inspectorTitle = computed(() => {
  const strategy = String(props.message.routerStrategy || '').trim()
  if (isBloomPanel.value && strategy) {
    return t('chat.routerFx.bloomInspectorTitle', { strategy })
  }
  return t('chat.routerFx.ensembleTraceTitle')
})
const prefersReducedMotion = useMediaQuery('(prefers-reduced-motion: reduce)')
const realCandidateIndices = computed(() => gridCells.value.flatMap((cell, index) => cell.kind === 'real' ? [index] : []))
const winnerIndex = computed(() => {
  const index = Number(props.message.winnerIdx ?? -1)
  if (!Number.isInteger(index) || index < 0 || index >= gridCells.value.length) return -1
  return gridCells.value[index]?.kind === 'real' ? index : -1
})
const winnerName = computed(() => winnerIndex.value >= 0 ? gridCells.value[winnerIndex.value]?.displayName || '' : '')
const visibleWinnerIndex = computed(() => {
  return motionPhase.value === 'locked' || motionPhase.value === 'static' ? winnerIndex.value : -1
})
const routerDataSettled = computed(() => {
  if (isEnsemblePanel.value) return props.message.routerSettled ? 'true' : undefined
  return motionPhase.value === 'static' ? 'true' : undefined
})
const routerAriaLabel = computed(() => {
  if (isEnsemblePanel.value) return undefined
  if (visibleWinnerIndex.value >= 0 && winnerName.value) {
    return t('chat.routerFx.selectedModel', { model: winnerName.value })
  }
  return t('chat.aiModelRouter')
})
const animationIdentity = computed(() => [
  props.message.messageId || props.message.id || props.message.ts || '',
  props.message.routerPanel || 'real-candidates',
  gridCells.value.map(cell => `${cell.kind}:${cell.displayName}:${cell.tiers?.join(',') || ''}`).join('|'),
].join('::'))
const hasEnsembleModels = computed(() => ensembleModels.value.length > 0)
const isEnsembleHandoff = computed(() => props.message.routerState === 'handoff' && !hasEnsembleModels.value)
// Ensemble strips are trace surfaces, not only animations: keep them openable
// even while candidate details are still unknown so the empty/pending state is
// visible instead of looking broken.
const hasInspector = computed(() =>
  isEnsemblePanel.value || hasEnsembleModels.value || (ensemble.value?.modelCount || 0) > 0,
)
// A live ensemble is complete only after the aggregator has reached a terminal
// state. Proposer completion alone is the handoff into synthesis, not the end.
const hasAggregator = computed(() =>
  ensembleModels.value.some(member => member.role === 'aggregator'),
)

type RouteBadge = { icon: IconName; tokens: string; label: string }

/** Compact route signature: one icon for the dispatch shape, the fused token
 * spend in monospace. Drives both the ensemble toggle and the plain router
 * header so a Bloom fusion reads as cyan/sparkles and a serial fan-out as a
 * branch, at a glance (SPEC §8 Bloom token + fusion-ownership colours). */
/**
 * Fused token spend across every candidate in the route.
 *
 * Summed from the ensemble members' own `input`/`output` — the same fields the
 * inspector rows render — so the badge total always reconciles with the numbers
 * a user can expand and verify.
 *
 * Do NOT read `usage`/`turn_usage` off `props.message` here: `ChatRenderedMessage`
 * carries no turn-level usage payload (see types/chat.ts), so casting the prop to
 * `ChatMessage` to reach for one type-checks but resolves to `undefined` at
 * runtime — the badge would silently render zero tokens forever.
 */
const routeTokenTotal = computed(() =>
  ensembleModels.value.reduce(
    (sum, member) => sum + (member.input || 0) + (member.output || 0),
    0,
  ),
)

/**
 * The badge abbreviates past 1k ("1.2k"), so the tooltip carries the exact count
 * — an abbreviated number with no way to see the real one is unusable for anyone
 * actually watching spend.
 */
const routeTokenTitle = computed<string>(() => {
  const total = routeTokenTotal.value
  if (total <= 0) return ''
  return t('chat.routerFx.ensembleTokens', { count: total })
})

/**
 * 故障转移必须可见：主模型失败、备用模型接住时，用户要看到「谁降的、降到谁」，
 * 而不是一条看起来正常的回答。数据来自后端 `router_decision.failover`。
 */
const failoverRecords = computed(() => {
  const list = props.message.routerFailover
  return Array.isArray(list) && list.length > 0 ? list : []
})
const activeFailover = computed(() => failoverRecords.value[failoverRecords.value.length - 1] || null)
const failoverLabel = computed(() => {
  const record = activeFailover.value
  if (!record) return ''
  return t('chat.routerFx.failoverBadge', { from: record.from, to: record.to })
})
const failoverTitle = computed(() => {
  const record = activeFailover.value
  if (!record) return ''
  return t('chat.routerFx.failoverTitle', {
    from: record.from,
    to: record.to,
    reason: record.reason_class || record.reason || '-',
  })
})

const routeBadge = computed<RouteBadge>(() => {
  const total = routeTokenTotal.value
  const tokens = total > 0
    ? total >= 1000
      ? `${(total / 1000).toFixed(1)}k`
      : String(total)
    : ''

  if (isBloomPanel.value) {
    return { icon: 'sparkles', tokens, label: t('chat.routerFx.swarmRouteLabel') }
  }
  if (hasAggregator.value) {
    return { icon: 'gitMerge', tokens, label: t('chat.routerFx.aggregatorLabel') }
  }
  const realCount = gridCells.value.filter(c => c.kind === 'real').length
  if (realCount > 1) {
    return { icon: 'boxes', tokens, label: t('chat.routerFx.parallelCandidates', { count: realCount }) }
  }
  if (realCount === 1) {
    return { icon: 'zap', tokens, label: t('chat.routerFx.directRoute') }
  }
  return { icon: 'gitBranch', tokens, label: t('chat.routerFx.serialRoute') }
})

const allMembersTerminal = computed(() =>
  hasEnsembleModels.value && ensembleModels.value.every(
    member => member.status === 'done' || member.status === 'failed' || member.status === 'skipped',
  ),
)
const isEnsembleDone = computed(
  () => (hasAggregator.value && allMembersTerminal.value)
    || (Boolean(ensemble.value) && props.message.routerSettled === true),
)
const isLegacyGrid = computed(() => props.message.routerPanel === 'legacy-grid')
const gridColumnCount = computed(() => isLegacyGrid.value ? 5 : Math.min(4, Math.max(2, gridCells.value.length)))
const mobileGridColumnCount = computed(() => isLegacyGrid.value ? 3 : (gridCells.value.length > 2 ? 2 : Math.max(1, gridCells.value.length)))
// The terminal breakdown contains the aggregator as a model row, while the
// router label describes proposer candidates. Prefer the trace's explicit
// candidate count and otherwise exclude the aggregator row.
const candidateCount = computed(() => {
  const traced = Number(ensemble.value?.totalCandidates || 0)
  if (traced > 0) return traced
  const proposers = ensembleModels.value.filter(member => member.role !== 'aggregator').length
  return proposers || ensemble.value?.modelCount || ensembleModels.value.length
})
const totalCandidates = computed(() => ensemble.value?.totalCandidates || 0)
const hasKnownCandidateCount = computed(() => candidateCount.value > 0)
const emptyTraceLabel = computed(() =>
  isEnsembleHandoff.value
    ? t('chat.routerFx.ensembleTraceUnavailable')
    : hasKnownCandidateCount.value
    ? t('chat.routerFx.ensembleDetailUnavailable', { count: candidateCount.value })
    : t('chat.routerFx.ensembleTracePending'),
)
const inspectorId = computed(() => `router-ensemble-inspector-${props.message.messageId || props.message.id || 'current'}`)
const gridStyle = computed<Record<string, string>>(() => {
  return {
    '--router-fx-cols': String(gridColumnCount.value),
    '--router-fx-mobile-cols': String(mobileGridColumnCount.value),
  }
})
const ensembleStatusLabel = computed(() => {
  if (isEnsembleHandoff.value) return t('chat.routerFx.ensembleHandedOff')
  if (!hasEnsembleModels.value) return t('chat.routerFx.ensembleSelecting')
  if (isEnsembleDone.value) return t('chat.routerFx.ensembleDone', { count: candidateCount.value })
  return t('chat.routerFx.ensembleRunning', { count: candidateCount.value })
})
const ensembleMetaLabel = computed(() =>
  hasInspector.value ? t('chat.routerFx.ensembleViewTrace') : t('chat.routerFx.ensembleMode'),
)
const ensembleButtonLabel = computed(() => {
  return hasInspector.value
    ? t('chat.routerFx.ensembleToggleTrace')
    : ensembleStatusLabel.value
})
const ensembleInspectorMeta = computed(() => {
  const pool = totalCandidates.value > 0 ? totalCandidates.value : candidateCount.value
  if (pool <= 0) return t('chat.routerFx.ensembleTelemetryPendingMeta')
  return t('chat.routerFx.ensemblePlanMeta', { count: pool })
})
const fallbackLabel = computed(() => {
  if (!ensemble.value?.fallbackUsed) return t('chat.routerFx.ensembleFallbackNone')
  return ensemble.value.fallbackReason
    ? t('chat.routerFx.ensembleFallbackReason', { reason: ensemble.value.fallbackReason })
    : t('chat.routerFx.ensembleFallbackUsed')
})

let scanStepTimer: ReturnType<typeof setTimeout> | null = null
let scanFinishTimer: ReturnType<typeof setTimeout> | null = null
let selectorFrame: number | null = null
let scanCursor = -1
let mounted = false

function clearMotionTimers() {
  if (scanStepTimer !== null) {
    clearTimeout(scanStepTimer)
    scanStepTimer = null
  }
  if (scanFinishTimer !== null) {
    clearTimeout(scanFinishTimer)
    scanFinishTimer = null
  }
  if (selectorFrame !== null) {
    cancelAnimationFrame(selectorFrame)
    selectorFrame = null
  }
}

function selectedAnnouncement(): string {
  return winnerName.value
    ? t('chat.routerFx.selectedModel', { model: winnerName.value })
    : ''
}

function shouldAnimate(): boolean {
  return !isEnsemblePanel.value
    && winnerIndex.value >= 0
    && realCandidateIndices.value.length > 1
    && props.message.routerStatic !== true
    && props.message.routerObserve !== true
    && props.message.routerSettled !== true
    && prefersReducedMotion.value !== true
}

function settleStatic(announce = false) {
  clearMotionTimers()
  scanIndex.value = -1
  selectorVisible.value = false
  selectorStyle.value = {}
  motionPhase.value = 'static'
  resultAnnouncement.value = announce ? selectedAnnouncement() : ''
}

function lockWinner() {
  clearMotionTimers()
  scanIndex.value = -1
  selectorVisible.value = false
  selectorStyle.value = {}
  motionPhase.value = winnerIndex.value >= 0 ? 'locked' : 'static'
  resultAnnouncement.value = selectedAnnouncement()
}

function nextCandidateIndex(): number {
  const candidates = realCandidateIndices.value
  if (!candidates.length) return -1
  scanCursor = (scanCursor + 1) % candidates.length
  return candidates[scanCursor]
}

function syncSelectorPosition() {
  if (motionPhase.value !== 'scanning' || scanIndex.value < 0) return
  void nextTick(() => {
    const grid = gridElement.value
    const cell = grid?.querySelector<HTMLElement>(`.router-fx-cell[data-cell-idx="${scanIndex.value}"]`)
    if (!grid || !cell || motionPhase.value !== 'scanning') return
    const gridRect = grid.getBoundingClientRect()
    const cellRect = cell.getBoundingClientRect()
    selectorStyle.value = {
      width: `${cellRect.width}px`,
      height: `${cellRect.height}px`,
      transform: `translate(${cellRect.left - gridRect.left}px, ${cellRect.top - gridRect.top}px) rotate(${scanIndex.value % 2 ? '-1.4deg' : '1.4deg'})`,
    }
    if (selectorVisible.value) return
    selectorFrame = requestAnimationFrame(() => {
      selectorFrame = null
      if (motionPhase.value === 'scanning') selectorVisible.value = true
    })
  })
}

function scheduleScanStep() {
  scanStepTimer = setTimeout(() => {
    scanStepTimer = null
    if (motionPhase.value !== 'scanning') return
    scanIndex.value = nextCandidateIndex()
    syncSelectorPosition()
    scheduleScanStep()
  }, ROUTER_FX_SCAN_STEP_MS)
}

function startScanning() {
  clearMotionTimers()
  resultAnnouncement.value = ''
  selectorVisible.value = false
  selectorStyle.value = {}
  scanCursor = -1
  motionPhase.value = 'scanning'
  scanIndex.value = nextCandidateIndex()
  syncSelectorPosition()
  scheduleScanStep()
  scanFinishTimer = setTimeout(lockWinner, ROUTER_FX_SCAN_WINDOW_MS)
}

function initializeMotion() {
  if (isEnsemblePanel.value) return
  if (shouldAnimate()) {
    startScanning()
    return
  }
  const shouldAnnounce = winnerIndex.value >= 0
    && props.message.routerStatic !== true
    && props.message.routerObserve !== true
  settleStatic(shouldAnnounce)
}

watch(animationIdentity, () => {
  if (mounted) initializeMotion()
})

watch(winnerIndex, (next, previous) => {
  if (!mounted || next < 0 || next === previous) return
  if (motionPhase.value === 'idle') {
    initializeMotion()
    return
  }
  if (motionPhase.value === 'locked') startScanning()
})

watch(
  () => [
    props.message.routerStatic === true,
    props.message.routerObserve === true,
    props.message.routerSettled === true,
    prefersReducedMotion.value,
  ],
  ([routerStatic, routerObserve, routerSettled, reduceMotion]) => {
    if (!mounted || (!routerStatic && !routerObserve && !routerSettled && !reduceMotion)) return
    const shouldAnnounce = winnerIndex.value >= 0 && !routerStatic && !routerObserve
    settleStatic(shouldAnnounce)
  },
)

onMounted(() => {
  mounted = true
  window.addEventListener('resize', syncSelectorPosition)
  initializeMotion()
})

onBeforeUnmount(() => {
  mounted = false
  window.removeEventListener('resize', syncSelectorPosition)
  clearMotionTimers()
})

function toggleInspector() {
  if (!hasInspector.value) return
  inspectorOpen.value = !inspectorOpen.value
}

function ensembleModelUsage(model: ChatEnsembleMetaModel): string {
  const total = model.input + model.output
  const usage = total > 0 ? t('chat.routerFx.ensembleTokens', { count: total }) : t('chat.routerFx.ensembleUsed')
  const elapsed = ensembleModelElapsed(model)
  return elapsed ? `${usage} · ${elapsed}` : usage
}

function ensembleModelFailure(model: ChatEnsembleMetaModel): string {
  const failed = t('chat.routerFx.ensembleFailed')
  const elapsed = ensembleModelElapsed(model)
  return elapsed ? `${failed} · ${elapsed}` : failed
}

function ensembleModelSkipped(model: ChatEnsembleMetaModel): string {
  const skipped = t('chat.routerFx.ensembleQuorumSkipped')
  const elapsed = ensembleModelElapsed(model)
  return elapsed ? `${skipped} · ${elapsed}` : skipped
}

function ensembleModelTitle(model: ChatEnsembleMetaModel): string | undefined {
  if (model.status === 'skipped' && model.errorCode === 'quorum_cancelled') {
    return t('chat.routerFx.ensembleQuorumSkippedDetail')
  }
  return model.error || undefined
}

function ensembleModelElapsed(model: ChatEnsembleMetaModel): string {
  const elapsedMs = Number(model.elapsedMs || 0)
  if (!Number.isFinite(elapsedMs) || elapsedMs <= 0) return ''
  const seconds = elapsedMs / 1000
  return `${seconds >= 10 ? Math.round(seconds) : Number(seconds.toFixed(1))}s`
}
</script>

<style scoped>
.router-fx {
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
  width: min(calc(100% - 48px), 620px);
  margin: 0.375rem auto 0.25rem;
  padding: 0;
  user-select: none;
  --router-accent: var(--accent);
  --router-bg: var(--bg-surface);
  --router-surface: var(--bg-elevated);
  --router-hairline: var(--hairline);
  --router-text: var(--text);
  --router-muted: var(--text-dim);
  --router-danger: var(--danger);
  --router-cell-bg: color-mix(in srgb, var(--bg-surface) 72%, transparent);
}

.router-fx-header {
  display: flex;
  align-items: center;
  justify-content: center;
  gap: var(--sp-4);
  padding: 2px 0 0;
  color: var(--router-muted);
  font-family: var(--font-mono);
  font-size: var(--fs-2xs);
  font-weight: 600;
  text-transform: uppercase;
  letter-spacing: 0.44em;
  white-space: nowrap;
}

@media (max-width: 480px) {
  .router-fx-header {
    gap: var(--sp-2);
    font-size: var(--fs-2xs);
    letter-spacing: 0.18em;
  }

  .router-fx-header .title {
    padding-left: 0.18em;
  }
}

.router-fx-header .title {
  padding-left: 0.44em;
}

.router-fx-header .glyph {
  color: var(--router-accent);
  font-size: var(--fs-xs);
  letter-spacing: 0;
}

.router-fx-grid {
  position: relative;
  display: grid;
  grid-template-columns: repeat(var(--router-fx-cols, 2), 1fr);
  grid-auto-rows: 34px;
  gap: var(--sp-1);
  padding: var(--sp-2);
  background:
    radial-gradient(color-mix(in srgb, var(--router-text) 8%, transparent) 0.7px, transparent 1.2px) 0 0 / 8px 8px,
    var(--router-surface);
  border: 1px solid var(--router-hairline);
  border-radius: var(--radius-md);
  overflow: hidden;
}

.router-fx-cell {
  position: relative;
  display: flex;
  align-items: center;
  justify-content: center;
  min-width: 0;
  padding: 0 var(--sp-2);
  background: var(--router-cell-bg);
  border: 1px solid var(--router-hairline);
  border-radius: var(--radius-sm);
  color: var(--router-text);
  font-family: var(--font-mono);
  font-size: var(--fs-2xs);
  letter-spacing: 0.01em;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  transition: transform var(--dur-base) var(--ease-out), background var(--dur-base) var(--ease-out), color var(--dur-base) var(--ease-out), border-color var(--dur-base) var(--ease-out), box-shadow var(--dur-base) var(--ease-out);
}

.router-fx-cell.scan-active {
  z-index: 3;
  border-color: color-mix(in srgb, var(--router-accent) 56%, var(--router-hairline));
  animation: router-fx-candidate-scan var(--dur-base) var(--ease-spring) both;
}

.router-fx-selector {
  position: absolute;
  z-index: 2;
  top: 0;
  left: 0;
  box-sizing: border-box;
  border: 2px solid color-mix(in srgb, var(--router-accent) 82%, transparent);
  border-radius: var(--radius-sm);
  background: color-mix(in srgb, var(--router-accent) 6%, transparent);
  box-shadow: 0 0 0 1px color-mix(in srgb, var(--router-accent) 16%, transparent);
  pointer-events: none;
  opacity: 0;
  transform: translate(0, 0);
  transition: transform var(--dur-fast) var(--ease-spring), opacity var(--dur-fast) var(--ease-out);
  will-change: transform;
}

.router-fx-selector.visible {
  opacity: 1;
}

@keyframes router-fx-candidate-scan {
  0%, 100% {
    transform: translateY(0) scale(1);
    background: var(--router-cell-bg);
  }
  42% {
    transform: translateY(-2px) scale(1.045);
    background: color-mix(in srgb, var(--router-accent) 12%, var(--router-bg));
  }
}

.router-fx-ensemble {
  position: relative;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--sp-3);
  min-height: 44px;
  width: 100%;
  padding: 9px 11px;
  border: 1px solid var(--router-hairline);
  border-radius: var(--radius-md);
  background:
    radial-gradient(color-mix(in srgb, var(--router-text) 6%, transparent) 0.7px, transparent 1.2px) 0 0 / 8px 8px,
    var(--router-surface);
  color: var(--router-text);
  font: inherit;
  text-align: left;
  overflow: hidden;
  cursor: pointer;
  transition: background var(--dur-base) var(--ease-out), border-color var(--dur-base) var(--ease-out);
}

.router-fx-ensemble:hover:not(:disabled),
.router-fx-ensemble[aria-expanded="true"] {
  border-color: color-mix(in srgb, var(--router-accent) 48%, var(--router-hairline));
  background:
    radial-gradient(color-mix(in srgb, var(--router-text) 6%, transparent) 0.7px, transparent 1.2px) 0 0 / 8px 8px,
    color-mix(in srgb, var(--router-accent) 3%, var(--router-surface));
}

.router-fx-ensemble:disabled {
  cursor: default;
}

.router-fx-ensemble__dot {
  flex: 0 0 auto;
  width: 5px;
  height: 5px;
  border-radius: 50%;
  background: var(--router-accent);
  box-shadow: 0 0 11px color-mix(in srgb, var(--router-accent) 72%, transparent);
  animation: router-fx-ensemble-beat var(--dur-ambient-1550) var(--ease-out) infinite;
}

.router-fx-ensemble__dot.pending {
  background: var(--router-muted);
  box-shadow: none;
  animation-name: router-fx-ensemble-pending;
}

.router-fx-ensemble__dot.done {
  background: var(--ok);
  box-shadow: 0 0 10px color-mix(in srgb, var(--ok) 58%, transparent);
  animation: none;
}

.router-fx-ensemble__label {
  flex: 1 1 auto;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  color: var(--router-text);
  font-size: var(--fs-xs);
  font-weight: 650;
  white-space: nowrap;
}

.router-fx-ensemble__bloom {
  display: inline-flex;
  align-items: center;
  margin-right: 7px;
  padding: 1px 6px 1px 5px;
  border: 1px solid color-mix(in srgb, var(--bloom-accent) 42%, transparent);
  border-radius: var(--radius-sm);
  background: color-mix(in srgb, var(--bloom-accent) 10%, transparent);
  color: var(--bloom-accent);
  font-family: var(--font-mono);
  font-size: var(--fs-2xs);
  font-weight: 700;
  letter-spacing: 0.16em;
  line-height: 1.35;
  text-transform: uppercase;
  vertical-align: 1px;
}

.router-fx-ensemble__meta {
  flex: 0 0 auto;
  color: var(--router-muted);
  font-size: var(--fs-xs);
  font-weight: 400;
  white-space: nowrap;
}

/* 路由形态徽标：dispatch 形状图标 + 融合 token 消耗（mono）。Bloom 融合用
   --bloom-accent（青色），其余回落到 --accent，保证 ≤2 强调色/屏。 */
.router-fx-ensemble__badge {
  display: inline-flex;
  align-items: center;
  gap: var(--sp-1);
  margin-left: auto;
  padding: 2px 7px;
  border-radius: var(--radius-sm);
  background: color-mix(in srgb, var(--accent) 10%, transparent);
  color: var(--accent);
  font-size: var(--fs-2xs);
}
.router-fx-route-badge .router-fx-route-tokens,
.router-fx-ensemble__badge .router-fx-route-tokens {
  /* Mono + tabular so a strip that re-renders mid-turn does not jitter as the
     digit count grows. */
  display: inline-flex;
  align-items: center;
  gap: 3px;
  font-family: var(--font-mono, monospace);
  font-size: var(--fs-2xs);
  font-weight: 600;
  font-variant-numeric: tabular-nums;
  letter-spacing: 0.02em;
}
/* The coins mark is a unit label, not a second accent — hold it below the
   number's weight so the count stays the thing you read first. */
.router-fx-route-badge .router-fx-route-tokens > :deep(svg),
.router-fx-ensemble__badge .router-fx-route-tokens > :deep(svg) {
  opacity: 0.75;
}
.router-fx-route-badge {
  display: inline-flex;
  align-items: center;
  gap: var(--sp-1);
  margin-left: var(--sp-2);
  padding: 1px 6px;
  border-radius: var(--radius-sm);
  background: color-mix(in srgb, var(--accent) 10%, transparent);
  color: var(--accent);
  font-size: var(--fs-2xs);
}

.router-fx-failover {
  display: inline-flex;
  align-items: center;
  gap: var(--sp-1);
  margin-left: var(--sp-2);
  padding: 1px 6px;
  border-radius: var(--radius-sm);
  background: color-mix(in srgb, var(--warn) 14%, transparent);
  color: var(--warn);
  font-size: var(--fs-2xs);
  max-width: 220px;
}
.router-fx-failover__label {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.router-fx-ensemble__scan {
  position: absolute;
  left: 11px;
  right: 11px;
  bottom: 5px;
  height: 1px;
  background: linear-gradient(90deg, transparent, color-mix(in srgb, var(--router-accent) 20%, transparent), var(--router-accent), color-mix(in srgb, var(--router-accent) 18%, transparent), transparent);
  transform-origin: center;
  animation: router-fx-ensemble-sweep var(--dur-ambient-2800) var(--ease-out) infinite;
}

.router-fx-inspector {
  position: relative;
  margin-top: var(--sp-2);
  padding: var(--sp-3);
  border: 1px solid color-mix(in srgb, var(--router-accent) 26%, var(--router-hairline));
  border-radius: var(--radius-md);
  background:
    linear-gradient(180deg, color-mix(in srgb, var(--router-accent) 4%, transparent), transparent 42%),
    var(--router-bg);
  box-shadow: var(--shadow-lg);
}

.router-fx-inspector::before {
  content: '';
  position: absolute;
  top: -7px;
  left: 50%;
  width: 1px;
  height: 7px;
  background: linear-gradient(180deg, color-mix(in srgb, var(--router-accent) 60%, transparent), transparent);
}

.router-fx-inspector__head,
.router-fx-inspector__foot {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--sp-3);
}

.router-fx-inspector__head {
  padding-bottom: var(--sp-2);
  border-bottom: 1px solid color-mix(in srgb, var(--router-hairline) 78%, transparent);
}

.router-fx-inspector__title {
  color: var(--router-text);
  font-size: var(--fs-xs);
  font-weight: 700;
}

.router-fx-inspector__mode,
.router-fx-inspector__foot {
  color: var(--router-muted);
  font-family: var(--font-mono);
  font-size: var(--fs-2xs);
  text-transform: uppercase;
}

.router-fx-inspector__rows {
  display: grid;
  gap: var(--sp-1);
  margin-top: var(--sp-2);
}

.router-fx-inspector__row {
  display: grid;
  grid-template-columns: 74px minmax(0, 1fr) minmax(64px, max-content);
  align-items: center;
  gap: 7px;
  min-height: 24px;
  padding: 0 var(--sp-2);
  border: 1px solid color-mix(in srgb, var(--router-hairline) 80%, transparent);
  border-radius: var(--radius-sm);
  background: color-mix(in srgb, var(--router-bg) 64%, transparent);
  font-family: var(--font-mono);
  font-size: var(--fs-2xs);
}

.router-fx-inspector__role {
  overflow: hidden;
  text-overflow: ellipsis;
  color: var(--router-muted);
  text-transform: uppercase;
  white-space: nowrap;
}

.router-fx-inspector__model {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  color: var(--router-text);
  font-weight: 650;
  white-space: nowrap;
}

.router-fx-inspector__usage {
  color: var(--router-accent);
  text-align: right;
  white-space: nowrap;
}

.router-fx-inspector__row--empty {
  grid-template-columns: 1fr;
  justify-items: start;
}

.router-fx-inspector__empty {
  color: var(--router-muted);
  text-transform: none;
}

.router-fx-inspector__row--running .router-fx-inspector__model {
  color: var(--router-accent);
}

.router-fx-inspector__row--failed .router-fx-inspector__model,
.router-fx-inspector__row--failed .router-fx-inspector__usage {
  color: var(--danger);
}

.router-fx-inspector__row--skipped .router-fx-inspector__model,
.router-fx-inspector__row--skipped .router-fx-inspector__usage {
  color: var(--router-muted);
}

.router-fx-inspector__spin {
  display: inline-block;
  width: 8px;
  height: 8px;
  border: 1.4px solid color-mix(in srgb, var(--router-accent) 32%, transparent);
  border-top-color: var(--router-accent);
  border-radius: 50%;
  animation: router-fx-inspector-spin var(--dur-ambient-800) linear infinite;
}

@keyframes router-fx-inspector-spin {
  to {
    transform: rotate(360deg);
  }
}

.router-fx-inspector__foot {
  margin-top: var(--sp-2);
}

.router-fx[data-panel="legacy-grid"] .router-fx-grid {
  grid-auto-rows: 30px;
}

.router-fx-cell .nm {
  display: grid;
  max-width: 100%;
  min-width: 0;
}

.router-fx-sr-only {
  position: absolute;
  width: 1px;
  height: 1px;
  padding: 0;
  margin: -1px;
  overflow: hidden;
  clip: rect(0, 0, 0, 0);
  white-space: nowrap;
  border: 0;
}

/* Normal and bold name variants are stacked from first paint so the winner
   reveal is a pure opacity crossfade: the cell never reflows text. */
.router-fx-cell .nm-base,
.router-fx-cell .nm-win {
  grid-area: 1 / 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  text-align: center;
}

.router-fx-cell .nm-win {
  font-weight: 600;
  opacity: 0;
}

.router-fx-cell.win {
  z-index: 4;
  font-style: normal;
  animation: router-fx-winner-reveal var(--dur-enter) var(--ease-out) both;
}

.router-fx-cell.win .nm-base {
  animation: router-fx-winner-name-swap-out var(--dur-enter) var(--ease-out) both;
}

.router-fx-cell.win .nm-win {
  color: var(--router-accent);
  animation: router-fx-winner-name-swap-in var(--dur-enter) var(--ease-out) both;
}

.router-fx[data-source="fallback"] .router-fx-cell.win .nm-win {
  color: var(--router-danger);
}

.router-fx-cell.win::after {
  content: '';
  position: absolute;
  top: 3px;
  right: 3px;
  width: 4px;
  height: 4px;
  border-radius: 50%;
  background: var(--router-accent);
  opacity: 1;
  box-shadow: 0 0 8px color-mix(in srgb, var(--router-accent) 72%, transparent);
  animation: router-fx-winner-dot-locked var(--dur-pulse) var(--ease-out) infinite;
}

.router-fx-cell.win::before {
  content: '';
  position: absolute;
  z-index: 1;
  top: 0;
  left: 0;
  right: 0;
  height: 1px;
  background: linear-gradient(90deg, transparent, color-mix(in srgb, var(--router-accent) 92%, transparent), transparent);
  pointer-events: none;
  opacity: 0;
  animation: router-fx-winner-scan calc(var(--dur-enter) * 2.5) var(--ease-standard) both;
}

.router-fx[data-source="fallback"] .router-fx-cell.win {
  animation-name: router-fx-winner-reveal-fallback;
}

.router-fx[data-source="fallback"] .router-fx-cell.win::after {
  background: var(--router-danger);
  box-shadow: 0 0 8px color-mix(in srgb, var(--router-danger) 72%, transparent);
}

.router-fx[data-source="fallback"] .router-fx-cell.win::before {
  background: linear-gradient(90deg, transparent, color-mix(in srgb, var(--router-danger) 92%, transparent), transparent);
}

.router-fx.router-fx[data-settled="true"] .router-fx-cell,
.router-fx.router-fx[data-settled="true"] .router-fx-cell.win,
.router-fx.router-fx[data-settled="true"] .router-fx-cell.win::before,
.router-fx.router-fx[data-settled="true"] .router-fx-cell.win::after,
.router-fx.router-fx[data-settled="true"] .router-fx-cell .nm-base,
.router-fx.router-fx[data-settled="true"] .router-fx-cell .nm-win,
.router-fx.router-fx[data-settled="true"] .router-fx-header .glyph {
  animation: none;
}

.router-fx[data-settled="true"] .router-fx-cell.win {
  background: color-mix(in srgb, var(--router-accent) 9%, var(--router-bg));
  border-color: var(--router-accent);
}

.router-fx[data-settled="true"] .router-fx-cell.win .nm-base {
  opacity: 0;
}

.router-fx[data-settled="true"] .router-fx-cell.win .nm-win {
  opacity: 1;
}

.router-fx[data-settled="true"][data-source="fallback"] .router-fx-cell.win {
  background: color-mix(in srgb, var(--router-danger) 9%, var(--router-bg));
  border-color: var(--router-danger);
}

@keyframes router-fx-winner-reveal {
  0% {
    background: var(--router-cell-bg);
    border-color: var(--router-hairline);
    transform: translateY(0);
    box-shadow: none;
  }
  100% {
    background: color-mix(in srgb, var(--router-accent) 9%, var(--router-bg));
    border-color: var(--router-accent);
    transform: translateY(-1px);
    box-shadow:
      0 0 0 1px color-mix(in srgb, var(--router-accent) 28%, transparent),
      0 8px 20px -12px color-mix(in srgb, var(--router-accent) 66%, transparent),
      inset 0 1px 0 color-mix(in srgb, var(--router-accent) 32%, transparent);
  }
}

@keyframes router-fx-winner-reveal-fallback {
  0% {
    background: var(--router-cell-bg);
    border-color: var(--router-hairline);
    transform: translateY(0);
    box-shadow: none;
  }
  100% {
    background: color-mix(in srgb, var(--router-danger) 9%, var(--router-bg));
    border-color: var(--router-danger);
    transform: translateY(-1px);
    box-shadow:
      0 0 0 1px color-mix(in srgb, var(--router-danger) 28%, transparent),
      0 8px 20px -12px color-mix(in srgb, var(--router-danger) 66%, transparent),
      inset 0 1px 0 color-mix(in srgb, var(--router-danger) 32%, transparent);
  }
}

@keyframes router-fx-winner-name-swap-out {
  0% { opacity: 1; }
  100% { opacity: 0; }
}

@keyframes router-fx-winner-name-swap-in {
  0% { opacity: 0; }
  100% { opacity: 1; }
}

@keyframes router-fx-winner-dot-locked {
  0%, 100% { opacity: 0.82; transform: scale(0.86); }
  50% { opacity: 1; transform: scale(1); }
}

@keyframes router-fx-winner-scan {
  0% { top: 0; opacity: 0; }
  18% { top: 10%; opacity: 1; }
  82% { top: 90%; opacity: 0.82; }
  100% { top: 100%; opacity: 0; }
}

@keyframes router-fx-ensemble-beat {
  0%, 100% { opacity: 0.42; transform: scale(0.82); }
  50% { opacity: 1; transform: scale(1); }
}

@keyframes router-fx-ensemble-pending {
  0%, 100% { opacity: 0.35; }
  50% { opacity: 0.85; }
}

@keyframes router-fx-ensemble-sweep {
  0%, 100% { transform: scaleX(0.18); opacity: 0.28; }
  48% { transform: scaleX(0.86); opacity: 0.95; }
}

.router-fx[data-observe="true"] {
  opacity: 0.55;
}

.router-fx[data-observe="true"] .router-fx-header::after {
  content: 'observe';
  margin-left: var(--sp-3);
  padding: 1px 6px;
  border-radius: var(--radius-sm);
  background: color-mix(in srgb, var(--router-muted) 16%, transparent);
  color: var(--router-muted);
  font-family: var(--font-mono);
  font-size: var(--fs-2xs);
  letter-spacing: 0.12em;
  text-transform: uppercase;
}

.router-fx[data-observe="true"] .router-fx-cell.win {
  animation: none;
  background: color-mix(in srgb, var(--router-muted) 8%, transparent);
  border-color: color-mix(in srgb, var(--router-muted) 35%, transparent);
  color: var(--router-muted);
  font-weight: 500;
}

.router-fx[data-observe="true"] .router-fx-cell.win .nm-base,
.router-fx[data-observe="true"] .router-fx-cell.win .nm-win {
  animation: none;
}

.router-fx[data-observe="true"] .router-fx-cell.win .nm-base {
  opacity: 1;
}

.router-fx[data-observe="true"] .router-fx-cell.win .nm-win {
  opacity: 0;
}

.router-fx[data-static="true"] .router-fx-cell,
.router-fx[data-static="true"] .router-fx-cell::before,
.router-fx[data-static="true"] .router-fx-cell::after,
.router-fx[data-static="true"] .router-fx-cell .nm-base,
.router-fx[data-static="true"] .router-fx-cell .nm-win {
  animation: none;
}

.router-fx[data-static="true"] .router-fx-cell.win {
  animation: none;
  background: color-mix(in srgb, var(--router-accent) 9%, var(--router-bg));
  border-color: var(--router-accent);
  transform: translateY(-1px);
  box-shadow: 0 1px 0 color-mix(in srgb, var(--router-accent) 35%, transparent);
}

.router-fx[data-static="true"] .router-fx-cell.win .nm-base {
  opacity: 0;
}

.router-fx[data-static="true"] .router-fx-cell.win .nm-win {
  opacity: 1;
}

.router-fx[data-static="true"][data-source="fallback"] .router-fx-cell.win {
  background: color-mix(in srgb, var(--router-danger) 9%, var(--router-bg));
  border-color: var(--router-danger);
  box-shadow: 0 1px 0 color-mix(in srgb, var(--router-danger) 35%, transparent);
}

.router-fx[data-static="true"] .router-fx-cell.win::after {
  animation: none;
  opacity: 1;
}

@media (prefers-reduced-motion: reduce) {
  .router-fx .router-fx-cell,
  .router-fx .router-fx-cell::before,
  .router-fx .router-fx-cell::after,
  .router-fx .router-fx-cell .nm-base,
  .router-fx .router-fx-cell .nm-win,
  .router-fx .router-fx-selector,
  .router-fx .router-fx-ensemble__dot,
  .router-fx .router-fx-ensemble__scan,
  .router-fx .router-fx-inspector__spin {
    animation: none;
    transition: none;
  }
}

@media (max-width: 640px) {
  .router-fx {
    width: min(calc(100% - 24px), 620px);
  }

  .router-fx-grid {
    grid-template-columns: repeat(var(--router-fx-mobile-cols, var(--router-fx-cols, 2)), 1fr);
    grid-auto-rows: 30px;
    padding: var(--sp-2);
    gap: 3px;
  }

  .router-fx-cell {
    font-size: var(--fs-2xs);
    padding: 0 var(--sp-1);
  }

  .router-fx-header {
    font-size: var(--fs-2xs);
    letter-spacing: 0.36em;
  }

  .router-fx-ensemble {
    align-items: flex-start;
    flex-direction: column;
    gap: var(--sp-1);
  }

  .router-fx-inspector__row {
    grid-template-columns: 64px minmax(0, 1fr);
  }

  .router-fx-inspector__usage {
    display: none;
  }
}
</style>
