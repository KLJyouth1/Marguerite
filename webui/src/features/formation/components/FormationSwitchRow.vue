<template>
  <div class="switch-row">
    <div class="switch-row__text">
      <span class="switch-row__label">{{ label }}</span>
      <span class="switch-row__hint">{{ hint }}</span>
    </div>
    <button
      type="button"
      role="switch"
      class="switch"
      :class="{ 'switch--on': checked }"
      :aria-checked="checked"
      :aria-label="label"
      @click="$emit('update:checked', !checked)"
    >
      <span class="switch__knob" aria-hidden="true"></span>
    </button>
  </div>
</template>

<script setup lang="ts">
defineProps<{
  label: string
  hint: string
  checked: boolean
}>()

defineEmits<{ 'update:checked': [boolean] }>()
</script>

<style scoped>
.switch-row {
  align-items: center;
  border-top: 1px solid var(--hairline);
  display: flex;
  gap: var(--sp-4);
  justify-content: space-between;
  padding: var(--sp-3) 0;
}

.switch-row:first-child {
  border-top: 0;
  padding-top: 0;
}

.switch-row__text {
  display: flex;
  flex-direction: column;
  gap: 2px;
  min-width: 0;
}

.switch-row__label {
  color: var(--text);
  font-size: var(--fs-sm);
  font-weight: 600;
}

.switch-row__hint {
  color: var(--text-dim);
  font-size: var(--fs-xs);
  line-height: 1.45;
}

.switch {
  background: var(--bg-elevated);
  border: 1px solid var(--border);
  border-radius: var(--radius-pill);
  cursor: pointer;
  flex: 0 0 auto;
  height: 24px;
  padding: 0;
  position: relative;
  transition:
    background-color var(--dur-fast) var(--ease-standard),
    border-color var(--dur-fast) var(--ease-standard);
  width: 44px;
}

.switch--on {
  background: color-mix(in srgb, var(--accent) 24%, var(--bg-elevated));
  border-color: color-mix(in srgb, var(--accent) 55%, var(--border));
}

.switch__knob {
  background: var(--text-dim);
  border-radius: 50%;
  height: 18px;
  left: 2px;
  position: absolute;
  top: 2px;
  transition:
    transform var(--dur-base) var(--ease-out),
    background-color var(--dur-fast) var(--ease-standard);
  width: 18px;
}

.switch--on .switch__knob {
  background: var(--accent);
  transform: translateX(20px);
}

.switch:focus-visible {
  outline: 2px solid var(--accent);
  outline-offset: 2px;
}

@media (prefers-reduced-motion: reduce) {
  .switch,
  .switch__knob {
    transition: none;
  }
}
</style>
