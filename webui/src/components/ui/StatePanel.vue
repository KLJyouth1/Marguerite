<script setup lang="ts">
import { computed } from 'vue'
import EmptyState from '@/components/EmptyState.vue'
import ErrorState from '@/components/ErrorState.vue'
import LoadingSpinner from '@/components/LoadingSpinner.vue'

type StatePanelKind =
  | 'loading'
  | 'empty'
  | 'success'
  | 'error'
  | 'disabled'
  | 'permission'
  | 'offline'

const props = withDefaults(defineProps<{
  kind: StatePanelKind
  title?: string
  description?: string
  actionLabel?: string
  actionDisabled?: boolean
  testId?: string
  onRetry?: () => void
}>(), {
  title: undefined,
  description: undefined,
  actionLabel: undefined,
  actionDisabled: false,
  testId: undefined,
  onRetry: undefined,
})

const emit = defineEmits<{ action: [] }>()

const errorMessage = computed(() => (
  [props.title, props.description].filter(Boolean).join('\n')
))
</script>

<template>
  <div
    class="ui-state-panel"
    :class="`ui-state-panel--${kind}`"
    :data-state="kind"
    :aria-busy="kind === 'loading' ? 'true' : undefined"
    :data-testid="testId"
  >
    <ErrorState
      v-if="kind === 'error'"
      :message="errorMessage"
      :on-retry="onRetry"
    />
    <EmptyState
      v-else
      :title="title"
      :description="description"
      :action-label="actionLabel"
      :action-disabled="actionDisabled || kind === 'disabled'"
      @action="emit('action')"
    >
      <LoadingSpinner v-if="kind === 'loading'" />
      <slot />
    </EmptyState>
    <div v-if="kind === 'error' && $slots.default" class="ui-state-panel__error-actions">
      <slot />
    </div>
  </div>
</template>

<style scoped>
.ui-state-panel {
  min-width: 0;
}

.ui-state-panel__error-actions {
  display: flex;
  justify-content: center;
  padding: 0 var(--sp-6) var(--sp-6);
}

.ui-state-panel :deep(.error-state__message) {
  white-space: pre-line;
}
</style>
