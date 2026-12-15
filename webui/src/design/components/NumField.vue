<template>
  <label class="num" :class="{ 'num--locked': !!lock, 'num--disabled': disabled }" :title="lock ? t('design.inspector.lockedBy', { label: lock.label }) : undefined">
    <span class="num__label" @pointerdown="startScrub">{{ label }}</span>
    <input
      class="num__input"
      type="text"
      inputmode="decimal"
      :value="display"
      :disabled="disabled"
      @focus="draft = String(value)"
      @input="onInput"
      @keydown.enter.prevent="commitDraft"
      @keydown.esc.prevent="cancel"
      @blur="commitDraft"
    />
    <span v-if="suffix" class="num__suffix">{{ suffix }}</span>
  </label>
</template>

<script setup lang="ts">
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'

const { t } = useI18n()

const props = defineProps<{
  label: string
  value: number
  step?: number
  min?: number
  max?: number
  suffix?: string
  disabled?: boolean
  lock?: { label: string } | null
}>()

const emit = defineEmits<{ (event: 'commit', value: number): void }>()

const draft = ref('')
const scrubbing = ref(false)
const scrubValue = ref(0)

const display = computed(() => {
  if (scrubbing.value) return format(scrubValue.value)
  if (draft.value !== '') return draft.value
  return format(props.value)
})

function format(value: number): string {
  if (!Number.isFinite(value)) return '0'
  const rounded = Math.round(value * 10) / 10
  return String(rounded)
}

function clamp(value: number): number {
  let next = value
  if (typeof props.min === 'number') next = Math.max(props.min, next)
  if (typeof props.max === 'number') next = Math.min(props.max, next)
  return Math.round(next * 100) / 100
}

function onInput(event: Event) {
  draft.value = (event.target as HTMLInputElement).value
}

function commitDraft() {
  const parsed = Number.parseFloat(draft.value)
  draft.value = ''
  if (!Number.isFinite(parsed)) return
  emit('commit', clamp(parsed))
}

function cancel() {
  draft.value = ''
  ;(document.activeElement as HTMLElement | null)?.blur()
}

/** 拖标签改数值：设计工具里最省事的手感，一次拖动只在松手时提交一条 op。 */
function startScrub(event: PointerEvent) {
  if (props.disabled) return
  event.preventDefault()
  const startX = event.clientX
  const startValue = props.value
  const step = props.step ?? 1
  scrubbing.value = true
  scrubValue.value = startValue
  const target = event.currentTarget as HTMLElement
  target.setPointerCapture(event.pointerId)

  const move = (moveEvent: PointerEvent) => {
    const multiplier = moveEvent.shiftKey ? 10 : moveEvent.metaKey || moveEvent.ctrlKey ? 0.1 : 1
    scrubValue.value = clamp(startValue + (moveEvent.clientX - startX) * step * multiplier)
  }
  const up = () => {
    target.removeEventListener('pointermove', move)
    target.removeEventListener('pointerup', up)
    scrubbing.value = false
    const next = scrubValue.value
    if (next !== startValue) emit('commit', next)
  }
  target.addEventListener('pointermove', move)
  target.addEventListener('pointerup', up)
}
</script>

<style scoped>
.num {
  display: flex;
  align-items: center;
  height: 26px;
  border: 1px solid var(--border);
  border-radius: var(--radius-control);
  background: var(--bg);
  padding: 0 var(--sp-2);
  min-width: 0;
  transition: border-color var(--dur-fast) var(--ease-standard);
}

.num:focus-within {
  border-color: var(--accent);
}

.num--locked {
  border-style: dashed;
  border-color: var(--warn);
}

.num--disabled {
  opacity: 0.5;
}

.num__label {
  font-size: 11px;
  color: var(--text-dim);
  margin-right: var(--sp-1);
  cursor: ew-resize;
  user-select: none;
  flex-shrink: 0;
  font-variant-numeric: tabular-nums;
}

.num__input {
  flex: 1;
  min-width: 0;
  border: none;
  background: transparent;
  color: var(--text);
  font-size: 11px;
  outline: none;
  padding: 0;
  font-variant-numeric: tabular-nums;
}

.num__suffix {
  font-size: 11px;
  color: var(--text-dim);
  margin-left: 2px;
}
</style>
