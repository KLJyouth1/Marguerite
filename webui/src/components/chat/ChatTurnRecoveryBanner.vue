<template>
  <div
    class="chat-turn-recovery"
    :class="`chat-turn-recovery--${state}`"
    :data-state="state"
    role="status"
    aria-live="polite"
    aria-atomic="true"
  >
    <span v-if="state !== 'interrupted'" class="chat-turn-recovery__spinner" aria-hidden="true" />
    <span class="chat-turn-recovery__copy">
      <strong>{{ title }}</strong>
      <span>{{ description }}</span>
    </span>
    <button
      v-if="state === 'interrupted'"
      type="button"
      class="btn btn--primary chat-turn-recovery__action"
      data-testid="turn-recovery-resume"
      :disabled="busy"
      @click="emit('resume')"
    >
      {{ busy ? t('chat.networkRecovery.resuming') : t('chat.networkRecovery.continue') }}
    </button>
    <button
      v-else-if="state === 'waiting_network'"
      type="button"
      class="btn btn--ghost chat-turn-recovery__action"
      data-testid="turn-recovery-cancel"
      :disabled="busy"
      @click="emit('cancel')"
    >
      {{ t('chat.networkRecovery.cancel') }}
    </button>
  </div>
</template>

<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'

export type ChatTurnRecoveryBannerState = 'waiting_network' | 'network_recovered' | 'interrupted'

const props = defineProps<{
  state: ChatTurnRecoveryBannerState
  round?: number
  reason?: string
  busy?: boolean
}>()

const emit = defineEmits<{
  resume: []
  cancel: []
}>()

const { t } = useI18n()
const title = computed(() => {
  if (props.state === 'waiting_network') return t('chat.networkRecovery.waiting')
  if (props.state === 'network_recovered') return t('chat.networkRecovery.recovered')
  return t('chat.networkRecovery.interruptedTitle', { round: props.round ?? 1 })
})
const description = computed(() => {
  if (props.state === 'waiting_network') return t('chat.networkRecovery.waitingDescription')
  if (props.state === 'network_recovered') return t('chat.networkRecovery.recoveredDescription')
  return t('chat.networkRecovery.interruptedDescription', {
    reason: t(`chat.networkRecovery.reason.${props.reason || 'execution_interrupted'}`),
  })
})
</script>

<style scoped>
.chat-turn-recovery {
  align-items: center;
  align-self: center;
  background: var(--bg-elevated);
  border: 1px solid var(--border);
  border-radius: var(--radius-lg);
  box-shadow: var(--shadow-xs);
  box-sizing: border-box;
  color: var(--text-muted);
  display: flex;
  flex: 0 0 auto;
  flex-wrap: wrap;
  font-size: var(--fs-xs);
  gap: var(--sp-2);
  margin: var(--sp-2) auto;
  max-width: min(calc(100% - var(--sp-4)), var(--chat-reading-width, 680px));
  padding: var(--sp-2) var(--sp-3);
  width: 100%;
}

.chat-turn-recovery--waiting_network {
  border-color: color-mix(in srgb, var(--info) 36%, var(--border));
}

.chat-turn-recovery--interrupted {
  background: color-mix(in srgb, var(--warn) 8%, var(--bg-surface));
  border-color: color-mix(in srgb, var(--warn) 35%, var(--border));
}

.chat-turn-recovery__copy {
  display: flex;
  flex: 1;
  flex-direction: column;
  gap: var(--sp-1);
  min-width: 0;
}

.chat-turn-recovery__copy strong {
  color: var(--text);
  font-weight: 600;
}

.chat-turn-recovery__spinner {
  animation: chat-turn-recovery-spin var(--dur-ambient-800) linear infinite;
  border: 2px solid var(--border-strong);
  border-radius: 50%;
  border-top-color: var(--info);
  flex: 0 0 auto;
  height: var(--sp-3);
  width: var(--sp-3);
}

.chat-turn-recovery__action {
  flex: 0 0 auto;
}

@keyframes chat-turn-recovery-spin {
  to { transform: rotate(360deg); }
}

@media (prefers-reduced-motion: reduce) {
  .chat-turn-recovery__spinner { animation: none; }
}
</style>
