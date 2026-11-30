<template>
  <section class="margin-note" :aria-label="label" @keydown.esc.stop.prevent="emit('close', $event)">
    <header>
      <strong>{{ label }}</strong>
      <button type="button" :aria-label="t('common.close')" @click="emit('close', $event)"><Icon name="x" :size="15" /></button>
    </header>
    <slot />
  </section>
</template>

<script setup lang="ts">
import { useI18n } from 'vue-i18n'
import Icon from '@/components/Icon.vue'

defineProps<{ label: string }>()
const emit = defineEmits<{ close: [event: Event] }>()
const { t } = useI18n()
</script>

<style scoped>
.margin-note {
  min-width: 0;
  margin-block: .5rem;
  padding: .35rem .8rem .7rem;
  border-inline-start: 2px solid var(--accent);
  background: var(--bg-surface);
  color: var(--text);
  overflow-wrap: anywhere;
}
header { display: flex; align-items: center; justify-content: space-between; gap: .75rem; border-bottom: 1px solid var(--hairline); }
strong { color: var(--text-muted); font-size: var(--fs-xs); letter-spacing: .04em; }
button { display: grid; place-items: center; width: 2rem; height: 2rem; background: transparent; border: 0; color: var(--text-muted); cursor: pointer; }
button:hover { color: var(--text); background: var(--bg-hover); }
button:focus-visible { outline: 2px solid var(--accent); }
@media (max-width: 768px) { button { width: 2.75rem; height: 2.75rem; } }
</style>
