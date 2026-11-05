<template>
  <button
    type="button"
    class="btn btn--icon btn--ghost"
    :aria-label="C.dock.open"
    :title="C.dock.open"
    :aria-expanded="open"
    aria-controls="formation-dialog"
    data-testid="formation-open"
    @click="open = true"
  >
    <Icon name="swarm" :size="17" />
  </button>

  <ModalShell :open="open" padded @overlay="open = false">
    <section
      id="formation-dialog"
      ref="dialogRef"
      class="formation-dock"
      role="dialog"
      aria-modal="true"
      aria-labelledby="formation-dock-title"
      data-testid="formation-dialog"
      @click.stop
    >
      <header class="formation-dock__header">
        <span class="formation-dock__icon" aria-hidden="true">
          <Icon name="swarm" :size="18" />
        </span>
        <div class="formation-dock__heading">
          <h2 id="formation-dock-title">{{ C.page.title }}</h2>
          <p>{{ C.dock.subtitle }}</p>
        </div>
        <button
          ref="closeRef"
          type="button"
          class="btn btn--icon btn--ghost"
          :aria-label="C.dock.close"
          :title="C.dock.close"
          data-testid="formation-close"
          @click="open = false"
        >
          <Icon name="x" :size="17" />
        </button>
      </header>
      <div class="formation-dock__body">
        <FormationView embedded />
      </div>
    </section>
  </ModalShell>
</template>

<script setup lang="ts">
import { ref } from 'vue'
import Icon from '@/components/Icon.vue'
import ModalShell from '@/components/ModalShell.vue'
import { useDialogA11y } from '@/composables/useDialogA11y'
import FormationView from './FormationView.vue'
import { C } from './copy'

const open = ref(false)
const dialogRef = ref<HTMLElement | null>(null)
const closeRef = ref<HTMLButtonElement | null>(null)

useDialogA11y(dialogRef, open, () => {
  open.value = false
}, { initialFocus: closeRef })
</script>

<style scoped>
.formation-dock {
  background: var(--bg-surface);
  border: 1px solid var(--border);
  border-radius: var(--radius-modal);
  box-shadow: var(--shadow-lg);
  display: flex;
  flex-direction: column;
  height: calc(100vh - (2 * var(--sp-4)));
  height: calc(100dvh - (2 * var(--sp-4)));
  overflow: hidden;
  width: min(1180px, calc(100vw - (2 * var(--sp-4))));
}

.formation-dock__header {
  align-items: center;
  border-bottom: 1px solid var(--hairline);
  display: flex;
  flex: 0 0 auto;
  gap: var(--sp-3);
  padding: var(--sp-3) var(--sp-4);
}

.formation-dock__icon {
  align-items: center;
  background: var(--bg-surface-2);
  border-radius: var(--radius-md);
  color: var(--accent);
  display: inline-flex;
  flex: 0 0 36px;
  height: 36px;
  justify-content: center;
}

.formation-dock__heading {
  flex: 1;
  min-width: 0;
}

.formation-dock__heading h2 {
  font-size: var(--fs-md);
  margin: 0;
}

.formation-dock__heading p {
  color: var(--text-muted);
  font-size: var(--fs-xs);
  margin: 2px 0 0;
}

.formation-dock__body {
  flex: 1;
  min-height: 0;
  overflow: auto;
  padding: var(--sp-4);
}

@media (max-width: 640px) {
  .formation-dock__header {
    gap: var(--sp-2);
    padding: var(--sp-3);
  }

  .formation-dock__heading p {
    display: none;
  }

  .formation-dock__body {
    padding: var(--sp-3);
  }
}
</style>
