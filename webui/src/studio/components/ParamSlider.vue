<script setup lang="ts">
/** One structured set parameter: slider + numeric input + unit. Out-of-range values are flagged, not clamped. */
import { computed } from 'vue'

const props = defineProps<{
  label: string
  modelValue: number
  min: number
  max: number
  step?: number
  unit?: string
  hint?: string
}>()

const emit = defineEmits<{ 'update:modelValue': [value: number] }>()

const invalid = computed(
  () => !Number.isFinite(props.modelValue) || props.modelValue < props.min || props.modelValue > props.max,
)

function commit(raw: string | number) {
  const value = typeof raw === 'number' ? raw : Number(raw)
  if (!Number.isFinite(value)) return
  emit('update:modelValue', value)
}
</script>

<template>
  <div class="param" :class="{ 'is-invalid': invalid }">
    <div class="param__head">
      <span class="param__label">{{ label }}</span>
      <span class="param__value">
        <input
          class="param__num"
          type="number"
          :value="modelValue"
          :min="min"
          :max="max"
          :step="step ?? 0.1"
          @input="commit(($event.target as HTMLInputElement).value)"
        />
        <em v-if="unit">{{ unit }}</em>
      </span>
    </div>
    <input
      class="param__range"
      type="range"
      :value="modelValue"
      :min="min"
      :max="max"
      :step="step ?? 0.1"
      @input="commit(($event.target as HTMLInputElement).value)"
    />
    <p v-if="hint" class="param__hint">{{ hint }}</p>
  </div>
</template>

<style scoped>
.param {
  display: flex;
  flex-direction: column;
  gap: 3px;
}
.param__head {
  display: flex;
  align-items: baseline;
  justify-content: space-between;
  gap: var(--sp-2);
  font-size: 11px;
  color: var(--text-muted);
}
.param__value {
  display: inline-flex;
  align-items: baseline;
  gap: 2px;
  color: var(--text);
  font-variant-numeric: tabular-nums;
}
.param__value em {
  font-style: normal;
  color: var(--text-dim);
  font-size: 11px;
}
.param__num {
  width: 52px;
  text-align: right;
  background: transparent;
  border: 1px solid transparent;
  border-radius: var(--radius-sm);
  color: var(--text);
  font: inherit;
  font-variant-numeric: tabular-nums;
  padding: 1px 2px;
}
.param__num:hover,
.param__num:focus {
  border-color: var(--border);
  outline: none;
}
.param__range {
  width: 100%;
  height: 14px;
  accent-color: var(--accent);
  cursor: pointer;
}
.param__hint {
  margin: 0;
  font-size: 11px;
  color: var(--text-dim);
}
.is-invalid .param__num {
  color: var(--danger);
  border-color: var(--danger);
}
</style>
