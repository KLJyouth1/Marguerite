<script setup lang="ts">
import { computed } from 'vue'

type StatusTone = 'neutral' | 'ok' | 'warn' | 'danger' | 'info' | 'accent' | 'queued'

const props = withDefaults(defineProps<{
  tone?: StatusTone
  state?: string
  dot?: boolean
}>(), {
  tone: 'neutral',
  state: undefined,
  dot: false,
})

const classes = computed(() => ({
  [`control-pill--${props.tone}`]: props.tone !== 'neutral',
  'ui-status-badge--dot': props.dot,
}))
</script>

<template>
  <span
    class="control-pill ui-status-badge"
    :class="classes"
    :data-state="state"
  >
    <span v-if="dot" class="ui-status-badge__dot" aria-hidden="true" />
    <slot />
  </span>
</template>

<style scoped>
.ui-status-badge__dot {
  width: 6px;
  height: 6px;
  flex: 0 0 auto;
  border-radius: 50%;
  background: currentColor;
}

.ui-status-badge.control-pill--ok { background: var(--ok-surface); }
.ui-status-badge.control-pill--warn { background: var(--warn-surface); }
.ui-status-badge.control-pill--danger { background: var(--danger-surface); }
.ui-status-badge.control-pill--info { background: var(--info-surface); }
.ui-status-badge.control-pill--accent { background: var(--accent-soft); }
</style>
