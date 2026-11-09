<!-- 推理等级拖动条（Codex 风格 · 本桌面端实现）。
     设计取舍（为什么不是一枚开/关按钮）：
       后端 `chat.send` 的 `effort` 参数本来就有四档（off/normal/deep/max），
       旧 UI 只发 `thinking: true`，等于把「深度/极限」两档永久锁死。
       这里把四档做成一条**连续拖动 + 松手吸附**的滑轨：
         · 拖动时填充条连续跟手（无级），松手才吸附到最近档位 —— 手感像调音台，
           而不是四个离散按钮；
         · 档位越高，轨道填充推进为「镭射粒子渐变」：光谱色带 +
           斜向粒子流 + 扫描高光，极限档拇指核心轻微呼吸；
         · 键盘可达（←/→ 逐档、Home/End 到底），`role="slider"` + `aria-valuetext`。
     纪律：只用主题 token（禁止 hex/rgb）、动效只用 --dur-*/--ease-* 令牌、
     圆角只用 --radius-*；`prefers-reduced-motion` 下全部动效关闭。 -->
<template>
  <div ref="anchorEl" class="effort-picker" data-testid="composer-effort-bar">
    <button
      type="button"
      class="effort-picker__trigger"
      :class="{ 'is-open': open, 'is-hot': meta.index >= 2, 'is-max': meta.index === 3 }"
      :aria-expanded="open"
      aria-haspopup="dialog"
      :aria-label="t('chat.effort.title')"
      :title="`${t('chat.effort.title')} · ${t(displayLabelKey)}`"
      @click="toggle"
    >
      <Icon name="zap" :size="14" aria-hidden="true" class="effort-picker__bolt" />
      <span class="effort-picker__label">{{ t(displayLabelKey) }}</span>
      <span class="effort-picker__meter" aria-hidden="true">
        <i
          v-for="(level, i) in EFFORT_LEVELS"
          :key="level"
          class="effort-picker__cell"
          :class="{ 'is-lit': i <= meta.index, 'is-max': i === 3 && meta.index === 3 }"
        />
      </span>
      <span v-if="alwaysThinking" class="effort-picker__forced">{{ t('chat.effort.cannotDisable') }}</span>
    </button>

    <Transition name="effort-pop">
      <div
        v-if="open"
        class="effort-pop"
        role="dialog"
        :aria-label="t('chat.effort.title')"
      >
        <div class="effort-pop__head">
          <span class="effort-pop__title">{{ t('chat.effort.title') }}</span>
          <span class="effort-pop__current">{{ t(displayLabelKey) }}</span>
        </div>

        <div
          ref="trackEl"
          class="effort-track"
          :class="{ 'is-dragging': dragging, 'is-max': meta.index === 3 }"
          @pointerdown="onPointerDown"
          @pointermove="onPointerMove"
          @pointerup="onPointerUp"
          @pointercancel="onPointerUp"
        >
          <div class="effort-track__cloud" :style="{ transformOrigin: `${pct}% 50%` }" aria-hidden="true" />
          <div class="effort-track__rail" aria-hidden="true" />
          <div class="effort-track__fill" :style="{ width: `${pct}%` }" aria-hidden="true" />
          <span v-if="reasoningActive" class="effort-track__particles" aria-hidden="true" />
          <div class="effort-track__ticks" aria-hidden="true">
            <span v-for="(level, i) in EFFORT_LEVELS" :key="level" :class="{ 'is-lit': i <= displayIndex }" />
          </div>
          <span v-if="dragging" class="effort-track__bubble" :style="{ left: `${pct}%` }" aria-hidden="true">
            {{ t(dragLabelKey) }} · {{ dragBudgetLabel }}
          </span>
          <button
            type="button"
            class="effort-track__thumb"
            :style="{ left: `${pct}%` }"
            role="slider"
            :aria-valuemin="0"
            :aria-valuemax="EFFORT_LEVELS.length - 1"
            :aria-valuenow="meta.index"
            :aria-valuetext="t(displayLabelKey)"
            :aria-label="t('chat.effort.title')"
            :disabled="disabled || !hasAnySupport"
            @keydown="onThumbKeydown"
            @pointerdown.stop="onThumbPointerDown"
          >
            <span class="effort-track__thumb-core" aria-hidden="true" />
          </button>
        </div>

        <div class="effort-scale" :style="{ '--effort-levels': EFFORT_LEVELS.length }">
          <button
            v-for="(level, i) in EFFORT_LEVELS"
            :key="level"
            type="button"
            class="effort-scale__item"
            :class="{ 'is-active': i === meta.index, 'is-unsupported': !levelSupported(level) }"
            :disabled="disabled || !levelSupported(level)"
            :title="levelSupported(level) ? t(EFFORT_META[level].hintKey) : unsupportedReason(level)"
            :aria-pressed="i === meta.index"
            @click="pick(level)"
          >
            <span>{{ t(EFFORT_META[level].labelKey) }}</span>
            <small v-if="!levelSupported(level)">{{ unsupportedShort(level) }}</small>
          </button>
        </div>

        <p class="effort-pop__hint">
          {{ hasAnySupport ? t(meta.hintKey) : t('chat.effort.undeclaredHint') }}
          <span v-if="hasAnySupport && meta.budget > 0" class="effort-pop__budget">
            {{ t('chat.effort.budget', { tokens: budgetLabel }) }}
          </span>
        </p>
        <!-- 诚实性：高+ 与极限在 provider 侧共用 reasoning_effort="high"，
             差异只在思考预算与系统提示。不写清楚就是在暗示这是两个真实档位。 -->
        <p
          v-if="meta.level === 'xhigh' || meta.level === 'max'"
          class="effort-pop__shared-wire"
          data-testid="effort-shared-wire-note"
        >{{ t('chat.effort.sharedWireNote') }}</p>
        <p v-if="routingOn" class="effort-pop__routing">
          <Icon name="router" :size="12" aria-hidden="true" />
          <span>{{ t('chat.effort.routingOn') }}</span>
        </p>
        <label class="effort-pop__auto">
          <input
            type="checkbox"
            :checked="autoUpgrade"
            :disabled="disabled"
            @change="emit('update:autoUpgrade', ($event.target as HTMLInputElement).checked)"
          >
          <span>{{ t('chat.effort.autoUpgrade') }}</span>
        </label>
        <p
          v-if="autoUpgradeNoteKey"
          class="effort-pop__auto-reason"
          data-testid="effort-auto-upgrade-reason"
        >{{ t(autoUpgradeNoteKey) }}</p>
        <p v-if="appliesNextTurn" class="effort-pop__next">{{ t('chat.effort.appliesNextTurn') }}</p>
      </div>
    </Transition>
  </div>
</template>

<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import Icon from '@/components/Icon.vue'
import {
  EFFORT_LEVELS,
  EFFORT_META,
  effortFromIndex,
  effortIndex,
  type EffortLevel,
} from '@/types/effort'
import {
  lowestSupportedEffort,
  supportsEffort,
  type ModelCapabilityContract,
} from '@/types/modelCapability'
import type { ComposerEffortOrigin } from '@/composables/chat/composerEffortState'

const props = withDefaults(defineProps<{
  modelValue: EffortLevel
  /** 会话锁定/发送中：滑轨仍可读，但不可改（避免「点了不生效」的假反馈）。 */
  disabled?: boolean
  /** 「自动模型破甲」是否开启 —— 只做状态提示，不改变本轴语义。 */
  routingOn?: boolean
  /** 本轮已在执行：档位改动对下一轮生效，需显式告知。 */
  appliesNextTurn?: boolean
  /** 当前模型显式能力声明；未声明的档位不可选。 */
  capability?: ModelCapabilityContract | null
  /** 是否允许 Long/Code 自动升 deep；手动档位始终优先。 */
  autoUpgrade?: boolean
  /** 档位来源：user 才代表用户显式选档；normalized/legacy/unset 不得静默关闭自动升档。 */
  autoUpgradeOrigin?: ComposerEffortOrigin
  /** 真实推理进行中才显示轻粒子微光；其余状态不跑常驻动画。 */
  reasoningActive?: boolean
}>(), {
  disabled: false,
  routingOn: false,
  appliesNextTurn: false,
  capability: null,
  autoUpgrade: true,
  autoUpgradeOrigin: 'unset',
  reasoningActive: false,
})

const emit = defineEmits<{
  'update:modelValue': [level: EffortLevel]
  'update:autoUpgrade': [enabled: boolean]
}>()

const { t } = useI18n()

const open = ref(false)
const anchorEl = ref<HTMLElement | null>(null)
const trackEl = ref<HTMLElement | null>(null)

/** 拖动中的连续档位（0..3 小数）；未拖动时为 null。 */
const dragValue = ref<number | null>(null)
const dragging = computed(() => dragValue.value !== null)

const currentLevel = computed(() => (
  levelSupported(props.modelValue) ? props.modelValue : lowestSupportedEffort(props.capability)
))
const meta = computed(() => EFFORT_META[currentLevel.value] ?? EFFORT_META.normal)

/** 该模型是否至少声明了一个可发送的思考档。
 *  契约存在但 `efforts` 为空（例如 protocol=disabled 且未声明任何档位）等同「零档支持」：
 *  此时任何拖动都不得改变档位，否则会把 `params.effort` 从有值变成「不传」。 */
const hasAnySupport = computed(() => Boolean(props.capability) && EFFORT_LEVELS.some(levelSupported))
const interactive = computed(() => !props.disabled && hasAnySupport.value)
const alwaysThinking = computed(() => hasAnySupport.value && !levelSupported('off'))
const displayLabelKey = computed(() => hasAnySupport.value ? meta.value.labelKey : 'chat.effort.undeclared')
/** 自动升档状态的可读解释：关闭/手动优先/旧数据迁移都不能只体现在行为上。 */
const autoUpgradeNoteKey = computed(() => {
  if (!props.autoUpgrade) return 'chat.effort.autoUpgradeOffManual'
  if (props.autoUpgradeOrigin === 'user') return 'chat.effort.autoUpgradeUserPriority'
  if (props.autoUpgradeOrigin === 'legacy') return 'chat.effort.autoUpgradeMigrated'
  if (props.autoUpgradeOrigin === 'normalized') return 'chat.effort.autoUpgradeNormalized'
  return ''
})
const displayIndex = computed(() => dragValue.value ?? meta.value.index)
const pct = computed(() => (displayIndex.value / (EFFORT_LEVELS.length - 1)) * 100)
const dragMeta = computed(() => EFFORT_META[effortFromIndex(displayIndex.value)] ?? meta.value)
const dragLabelKey = computed(() => dragMeta.value.labelKey)

/** 只给区间：上限来自真实档位预算，下限取一半，避免制造精确计费错觉。 */
function budgetRange(level: EffortLevel): string {
  const upper = EFFORT_META[level].budget
  if (upper <= 0) return '0'
  const lower = Math.max(1, Math.floor(upper / 2))
  const compact = (value: number) => value >= 1024 ? `${Math.round(value / 1024)}K` : String(value)
  return `${compact(lower)}–${compact(upper)}`
}
const budgetLabel = computed(() => budgetRange(meta.value.level))
const dragBudgetLabel = computed(() => budgetRange(dragMeta.value.level))

function levelSupported(level: EffortLevel): boolean {
  return supportsEffort(props.capability, level)
}

function unsupportedReason(level: EffortLevel): string {
  const label = t(EFFORT_META[level].labelKey)
  if (!props.capability) return t('chat.effort.undeclaredHint')
  if (level === 'off' && alwaysThinking.value) return t('chat.effort.cannotDisableHint')
  if (!props.capability.thinking.efforts[level]) {
    return t('chat.effort.levelNotDeclared', { level: label })
  }
  return t('chat.effort.protocolDisabled')
}
function unsupportedShort(level: EffortLevel): string {
  if (level === 'off' && alwaysThinking.value) return t('chat.effort.cannotDisable')
  return props.capability?.thinking.efforts[level]
    ? t('chat.effort.unsupportedShort')
    : t('chat.effort.undeclared')
}

function nearestSupported(level: EffortLevel): EffortLevel {
  if (levelSupported(level)) return level
  const target = effortIndex(level)
  const candidates = EFFORT_LEVELS
    .filter(levelSupported)
    .sort((a, b) => Math.abs(effortIndex(a) - target) - Math.abs(effortIndex(b) - target))
  // 零档支持时没有任何候选：保持当前值，绝不回退到未声明的 default，
  // 否则拖动一下就会把 params.effort 从「有值」变成「不传」。
  return candidates[0] ?? props.modelValue
}

function toggle() {
  open.value = !open.value
}
function close() {
  open.value = false
}

/** 指针横坐标 → 连续档位（0..3），越界夹紧。 */
function valueFromClientX(clientX: number): number {
  const el = trackEl.value
  if (!el) return meta.value.index
  const rect = el.getBoundingClientRect()
  if (rect.width <= 0) return meta.value.index
  const ratio = (clientX - rect.left) / rect.width
  return Math.max(0, Math.min(1, ratio)) * (EFFORT_LEVELS.length - 1)
}

function onPointerDown(event: PointerEvent) {
  if (!interactive.value) return
  // 点在滑轨任意位置即开始拖动（无需先精确按住拇指）。
  trackEl.value?.setPointerCapture?.(event.pointerId)
  dragValue.value = valueFromClientX(event.clientX)
  event.preventDefault()
}

function onThumbPointerDown(event: PointerEvent) {
  if (!interactive.value) return
  trackEl.value?.setPointerCapture?.(event.pointerId)
  dragValue.value = displayIndex.value
  event.preventDefault()
}

function onPointerMove(event: PointerEvent) {
  if (dragValue.value === null) return
  dragValue.value = valueFromClientX(event.clientX)
}

function onPointerUp(event: PointerEvent) {
  if (dragValue.value === null) return
  // 防御：即使 pointerdown 被绕过，零档支持也绝不因松手改写档位。
  if (!hasAnySupport.value) {
    dragValue.value = null
    trackEl.value?.releasePointerCapture?.(event.pointerId)
    return
  }
  const next = nearestSupported(effortFromIndex(dragValue.value))
  dragValue.value = null
  trackEl.value?.releasePointerCapture?.(event.pointerId)
  if (next !== props.modelValue) emit('update:modelValue', next)
}

function pick(level: EffortLevel) {
  if (!interactive.value || !levelSupported(level) || level === props.modelValue) return
  emit('update:modelValue', level)
}

function onThumbKeydown(event: KeyboardEvent) {
  if (!interactive.value) return
  const i = effortIndex(props.modelValue)
  const last = EFFORT_LEVELS.length - 1
  let next: EffortLevel | null = null
  switch (event.key) {
    case 'ArrowLeft':
    case 'ArrowDown':
      next = effortFromIndex(i - 1)
      break
    case 'ArrowRight':
    case 'ArrowUp':
      next = effortFromIndex(i + 1)
      break
    case 'Home':
      next = EFFORT_LEVELS[0]
      break
    case 'End':
      next = EFFORT_LEVELS[last]
      break
    case 'Escape':
      close()
      return
    default:
      return
  }
  event.preventDefault()
  if (next) next = nearestSupported(next)
  if (next && next !== props.modelValue) emit('update:modelValue', next)
}

function onDocPointerDown(event: PointerEvent) {
  if (!open.value) return
  const root = anchorEl.value
  if (root && !(event.target instanceof Node && root.contains(event.target))) close()
}
function onKeydown(event: KeyboardEvent) {
  if (event.key === 'Escape') close()
}

onMounted(() => {
  document.addEventListener('pointerdown', onDocPointerDown, true)
  document.addEventListener('keydown', onKeydown)
})
onBeforeUnmount(() => {
  document.removeEventListener('pointerdown', onDocPointerDown, true)
  document.removeEventListener('keydown', onKeydown)
})
</script>

<style scoped>
.effort-pop__auto {
  display: flex;
  align-items: center;
  gap: 0.375rem;
  color: var(--text-dim);
  font-size: var(--fs-xs);
}

.effort-pop__auto-reason {
  margin: -0.125rem 0 0;
  color: var(--text-dim);
  font-size: var(--fs-xs);
  opacity: 0.85;
}

.effort-picker__forced {
  color: var(--text-dim);
  font-size: var(--fs-xs);
}

.effort-picker {
  position: relative;
  display: inline-flex;
  min-width: 0;
}

/* ── 触发器：输入框底栏里的胶囊 ─────────────────────────────── */
.effort-picker__trigger {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  min-height: 32px;
  padding: 3px 8px;
  border: 1px solid transparent;
  border-radius: var(--radius-pill);
  background: transparent;
  color: var(--text-muted);
  font: inherit;
  font-size: var(--fs-xs);
  font-weight: 600;
  cursor: pointer;
  transition:
    color var(--dur-fast) var(--ease-standard),
    background var(--dur-fast) var(--ease-standard),
    border-color var(--dur-fast) var(--ease-standard);
}
.effort-picker__trigger:hover,
.effort-picker__trigger:focus-visible,
.effort-picker__trigger.is-open {
  outline: 0;
  border-color: var(--border);
  background: var(--bg-hover);
  color: var(--text);
}
.effort-picker__trigger:focus-visible {
  box-shadow: var(--focus-ring);
}
.effort-picker__bolt {
  flex: 0 0 auto;
  color: var(--text-dim);
  transition: color var(--dur-fast) var(--ease-standard);
}
.effort-picker__trigger.is-hot .effort-picker__bolt {
  color: var(--accent);
}
.effort-picker__trigger.is-max .effort-picker__bolt {
  color: var(--warn);
}
.effort-picker__label {
  white-space: nowrap;
}

/* 四格电量条：一眼看出档位，不用展开面板。 */
.effort-picker__meter {
  display: inline-flex;
  align-items: flex-end;
  gap: 2px;
  height: 12px;
}
.effort-picker__cell {
  width: 3px;
  height: 5px;
  border-radius: var(--radius-xs);
  background: var(--border-strong);
  transition: background var(--dur-fast) var(--ease-standard);
}
.effort-picker__cell:nth-child(2) { height: 7px; }
.effort-picker__cell:nth-child(3) { height: 9px; }
.effort-picker__cell:nth-child(4) { height: 11px; }
.effort-picker__cell.is-lit {
  background: var(--accent);
}
.effort-picker__cell.is-max {
  background: var(--warn);
}

/* ── 弹出层 ─────────────────────────────────────────────── */
.effort-pop {
  position: absolute;
  z-index: 60;
  bottom: calc(100% + 0.5rem);
  /* 触发器在底栏右侧（发送键左边），浮层必须向左展开：
     之前 `left: 0` 会让 300px 的面板顶到窗口右缘、并被右侧栏压住一半。 */
  right: 0;
  width: min(300px, calc(100vw - 32px));
  display: flex;
  flex-direction: column;
  gap: 8px;
  padding: 10px 12px 9px;
  border: 1px solid var(--border);
  border-radius: var(--radius-lg);
  background: var(--bg-surface);
  box-shadow: var(--shadow-lg);
}
.effort-pop__head {
  display: flex;
  align-items: baseline;
  justify-content: space-between;
  gap: 8px;
}
.effort-pop__title {
  font-size: var(--fs-xs);
  font-weight: 600;
  color: var(--text);
}
.effort-pop__current {
  font-size: var(--fs-xs);
  font-weight: 600;
  color: var(--accent);
}

/* ── 滑轨：镭射粒子渐变 ───────────────────────────────────
   视觉语言：一条「光谱能量轨」—— 填充段是
   accent-deep → accent → accent-secondary → info → ok 的连续光谱，
   表面掠过一道扫描高光，内部是斜向粒子流；拇指为 conic 镭射核心 + 柔光。
   纪律：颜色只用主题 token + color-mix（换主题自动换色相，无 hex/rgb），
   动画只碰 transform/opacity 且为 linear 循环；reduced-motion 下全部静止。
   性能：粒子用 repeating-linear-gradient 单层伪元素，不新增 DOM、不跑 JS。 */
.effort-track {
  position: relative;
  height: 32px;
  display: flex;
  align-items: center;
  cursor: pointer;
  touch-action: none;
}
.effort-track__rail,
.effort-track__fill {
  position: absolute;
  left: 0;
  height: 5px;
  border-radius: var(--radius-pill);
}
.effort-track__rail {
  right: 0;
  overflow: hidden;
  background:
    linear-gradient(
      180deg,
      color-mix(in srgb, var(--bg) 55%, transparent) 0%,
      transparent 62%
    ),
    var(--bg-hover);
  box-shadow:
    inset 0 0 0 1px var(--border),
    inset 0 1px 2px color-mix(in srgb, var(--bg) 65%, transparent);
}
.effort-track__fill {
  overflow: hidden;
  background: linear-gradient(
    90deg,
    var(--accent-deep, var(--accent)) 0%,
    var(--accent) 52%,
    var(--info) 100%
  );
  box-shadow: inset 0 1px 0 color-mix(in srgb, var(--bg-surface) 45%, transparent);
}
.effort-track__cloud {
  position: absolute;
  left: 0;
  right: 0;
  height: 18px;
  pointer-events: none;
  background:
    radial-gradient(ellipse at 18% 50%, color-mix(in srgb, var(--accent-deep, var(--accent)) 54%, transparent) 0%, transparent 66%),
    radial-gradient(ellipse at 52% 45%, color-mix(in srgb, var(--accent) 48%, transparent) 0%, transparent 68%),
    radial-gradient(ellipse at 82% 55%, color-mix(in srgb, var(--info) 42%, transparent) 0%, transparent 64%);
  opacity: 0.42;
  transform: scaleX(1);
  transition:
    transform var(--dur-fast) var(--ease-out),
    opacity var(--dur-fast) var(--ease-out);
}
.effort-track.is-dragging .effort-track__cloud {
  transform: scaleX(0.06);
  opacity: 0.14;
}
.effort-track__particles {
  position: absolute;
  inset: -4px 0;
  pointer-events: none;
  background:
    radial-gradient(circle at 16% 42%, var(--info) 0 1px, transparent 1.5px),
    radial-gradient(circle at 43% 66%, var(--accent) 0 1px, transparent 1.5px),
    radial-gradient(circle at 68% 32%, var(--info) 0 1px, transparent 1.5px),
    radial-gradient(circle at 86% 58%, var(--accent-deep, var(--accent)) 0 1px, transparent 1.5px);
  opacity: 0.18;
  animation: effort-particles var(--dur-ambient-2600) linear infinite;
}
@keyframes effort-particles {
  0%, 100% { transform: translateX(0); opacity: 0.12; }
  50% { transform: translateX(6px); opacity: 0.28; }
}
.effort-track.is-dragging .effort-track__fill {
  transition: none;
}
.effort-track__ticks {
  position: absolute;
  left: 3px;
  right: 3px;
  display: flex;
  justify-content: space-between;
  pointer-events: none;
}
.effort-track__ticks span {
  width: 3px;
  height: 3px;
  border-radius: var(--radius-pill);
  background: var(--border-strong);
}
.effort-track__ticks span.is-lit {
  background: color-mix(in srgb, var(--bg-surface) 82%, var(--accent));
}
.effort-track__thumb {
  position: absolute;
  top: 50%;
  width: 32px;
  height: 32px;
  margin-left: -16px;
  transform: translateY(-50%);
  padding: 0;
  border: 1px solid color-mix(in srgb, var(--accent) 45%, var(--border-strong));
  border-radius: var(--radius-pill);
  background:
    radial-gradient(
      circle at 32% 28%,
      color-mix(in srgb, var(--bg-surface) 88%, var(--accent)) 0%,
      var(--bg-surface) 58%,
      var(--bg-surface-2) 100%
    );
  cursor: grab;
  box-shadow:
    0 0 0 1px color-mix(in srgb, var(--accent) 20%, transparent),
    0 0 10px color-mix(in srgb, var(--accent) 28%, transparent);
  transition:
    box-shadow var(--dur-fast) var(--ease-standard),
    border-color var(--dur-fast) var(--ease-standard),
    transform var(--dur-fast) var(--ease-spring);
}
.effort-track.is-dragging .effort-track__thumb {
  cursor: grabbing;
  transform: translateY(-50%) scale(1.08);
  box-shadow:
    0 0 0 2px color-mix(in srgb, var(--accent) 28%, transparent),
    0 0 18px color-mix(in srgb, var(--accent) 55%, transparent);
}
.effort-track__thumb:hover,
.effort-track__thumb:focus-visible {
  outline: 0;
  border-color: var(--accent);
  box-shadow: var(--focus-ring);
}
.effort-track__thumb:disabled {
  cursor: default;
  opacity: var(--state-disabled-opacity);
}
.effort-track__thumb-core {
  display: block;
  width: 8px;
  height: 8px;
  margin: 0 auto;
  border-radius: var(--radius-pill);
  background: conic-gradient(
    from 0deg,
    var(--accent),
    var(--accent-secondary),
    var(--info),
    var(--ok),
    var(--accent)
  );
  box-shadow: 0 0 6px color-mix(in srgb, var(--accent) 60%, transparent);
}
/* 拖动时的档位气泡：跟手显示"松手落到哪一档"，比顶部那行小字好读 */
.effort-track__bubble {
  position: absolute;
  bottom: calc(100% - 2px);
  transform: translateX(-50%);
  padding: 2px 7px;
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-pill);
  background: var(--bg-elevated, var(--bg-surface));
  color: var(--text);
  font-size: var(--fs-xs);
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
  pointer-events: none;
  box-shadow: var(--shadow);
  z-index: 1;
}

/* ── 刻度与说明 ─────────────────────────────────────────── */
.effort-scale {
  display: grid;
  /* 列数由档位表长度驱动：加档位不需要再改 CSS（此处曾写死 4 列）**/
  grid-template-columns: repeat(var(--effort-levels, 5), 1fr);
  gap: 4px;
}
.effort-scale__item {
  min-width: 0;
  padding: 4px 2px;
  border: 1px solid transparent;
  border-radius: var(--radius-sm);
  background: transparent;
  font: inherit;
  font-size: var(--fs-xs);
  color: var(--text-dim);
  text-align: center;
  cursor: pointer;
  transition:
    color var(--dur-fast) var(--ease-standard),
    background var(--dur-fast) var(--ease-standard),
    border-color var(--dur-fast) var(--ease-standard);
}
.effort-scale__item:hover,
.effort-scale__item:focus-visible {
  outline: 0;
  color: var(--text-muted);
  background: var(--bg-hover);
}
.effort-scale__item:focus-visible {
  box-shadow: var(--focus-ring);
}
.effort-scale__item:disabled {
  cursor: default;
}
.effort-scale__item.is-unsupported {
  opacity: var(--state-disabled-opacity);
}
.effort-scale__item small {
  display: block;
  color: var(--text-dim);
  font-size: var(--fs-2xs);
}
.effort-scale__item.is-active {
  border-color: var(--border);
  background: var(--bg-hover);
  color: var(--text);
  font-weight: 600;
}
.effort-pop__hint {
  font-size: var(--fs-xs);
  line-height: 1.5;
  color: var(--text-muted);
}
.effort-pop__shared-wire {
  font-size: var(--fs-2xs);
  line-height: 1.5;
  color: var(--text-dim);
}
.effort-pop__routing {
  display: flex;
  align-items: center;
  gap: 5px;
  font-size: var(--fs-xs);
  color: var(--accent);
}
.effort-pop__next {
  font-size: var(--fs-xs);
  color: var(--text-dim);
}

.effort-pop-enter-active,
.effort-pop-leave-active {
  transition:
    opacity var(--dur-fast) var(--ease-out),
    transform var(--dur-fast) var(--ease-out);
  transform-origin: bottom right;
}
.effort-pop-enter-from,
.effort-pop-leave-to {
  opacity: 0;
  transform: translateY(4px) scale(0.98);
}

@media (prefers-reduced-motion: reduce) {
  .effort-pop-enter-active,
  .effort-pop-leave-active,
  .effort-track__cloud,
  .effort-track__fill,
  .effort-track__thumb { transition: none; }
  .effort-track__particles { animation: none; }
}
</style>
