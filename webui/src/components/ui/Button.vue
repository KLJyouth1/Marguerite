<script setup lang="ts">
withDefaults(defineProps<{
  variant?: 'primary' | 'secondary' | 'ghost' | 'danger'
  size?: 'md' | 'sm'
  shape?: 'control' | 'capsule'
  type?: 'button' | 'submit' | 'reset'
  disabled?: boolean
  loading?: boolean
}>(), {
  variant: 'secondary',
  size: 'md',
  shape: 'control',
  type: 'button',
  disabled: false,
  loading: false,
})

const emit = defineEmits<{ click: [event: MouseEvent] }>()

function onClick(event: MouseEvent): void {
  const button = event.currentTarget as HTMLButtonElement | null
  if (button?.disabled) return
  emit('click', event)
}
</script>

<template>
  <button
    :type="type"
    class="btn"
    :class="{
      'btn--primary': variant === 'primary',
      'btn--ghost': variant === 'ghost',
      'btn--danger': variant === 'danger',
      'btn--sm': size === 'sm',
      'ui-btn--pill': shape === 'capsule',
    }"
    :disabled="disabled || loading"
    :aria-busy="loading ? 'true' : undefined"
    @click="onClick"
  >
    <slot />
  </button>
</template>

<style scoped>
.ui-btn--pill {
  border-radius: var(--radius-pill);
}
</style>
