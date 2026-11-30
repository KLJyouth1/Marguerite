<script setup lang="ts">
import { ref, toRef } from 'vue'
import { useI18n } from 'vue-i18n'
import Icon from '@/components/Icon.vue'
import ConversationNames from './ConversationNames.vue'
import LicensePanel from '@/components/settings/LicensePanel.vue'
import { useDialogA11y } from '@/composables/useDialogA11y'

const props = defineProps<{ open: boolean }>()
const emit = defineEmits<{ 'update:open': [boolean] }>()
const { t } = useI18n()
const modalRef = ref<HTMLElement | null>(null)
const closeBtn = ref<HTMLElement | null>(null)

function close() {
  emit('update:open', false)
}

useDialogA11y(modalRef, toRef(props, 'open'), close, { initialFocus: closeBtn })
</script>

<template>
  <Teleport to="body">
    <div v-if="open" class="account-overlay" @click.self="close">
      <section
        ref="modalRef"
        class="account-modal"
        role="dialog"
        aria-modal="true"
        aria-labelledby="account-dialog-title"
        data-testid="account-dialog"
      >
        <header class="account-modal__head">
          <span class="account-modal__avatar" aria-hidden="true">
            <Icon name="user" :size="20" />
          </span>
          <div class="account-modal__heading">
            <h2 id="account-dialog-title" class="account-modal__title">{{ t('account.dialog.title') }}</h2>
            <p class="account-modal__desc">{{ t('account.dialog.desc') }}</p>
          </div>
          <button
            ref="closeBtn"
            type="button"
            class="account-modal__close"
            :aria-label="t('common.close')"
            :title="t('common.close')"
            data-testid="account-dialog-close"
            @click="close"
          >
            <Icon name="x" :size="16" />
          </button>
        </header>
        <div class="account-modal__body">
          <LicensePanel />
          <ConversationNames />
        </div>
      </section>
    </div>
  </Teleport>
</template>

<style scoped>
.account-overlay {
  position: fixed;
  inset: 0;
  z-index: var(--layer-modal);
  display: flex;
  align-items: center;
  justify-content: center;
  padding: var(--sp-6);
  background: var(--scrim);
}
.account-modal {
  display: flex;
  flex-direction: column;
  width: min(680px, 100%);
  max-height: min(86vh, 100%);
  overflow: hidden;
  border: 1px solid color-mix(in srgb, var(--border) 78%, var(--accent));
  border-radius: var(--radius-modal);
  background:
    radial-gradient(circle at 8% 0%, color-mix(in srgb, var(--accent) 10%, transparent), transparent 34%),
    var(--bg-surface);
  box-shadow: var(--shadow-xl);
}
.account-modal__head {
  display: flex;
  align-items: flex-start;
  gap: var(--sp-3);
  padding: var(--sp-4) var(--sp-4) var(--sp-3);
  border-bottom: 1px solid color-mix(in srgb, var(--border) 78%, transparent);
}
.account-modal__avatar {
  display: inline-flex;
  width: 42px;
  height: 42px;
  flex: 0 0 42px;
  align-items: center;
  justify-content: center;
  border: 1px solid color-mix(in srgb, var(--accent) 42%, var(--border));
  border-radius: 50%;
  background:
    radial-gradient(circle at 30% 20%, color-mix(in srgb, var(--accent) 34%, transparent), transparent 62%),
    color-mix(in srgb, var(--surface-2) 84%, var(--accent));
  color: color-mix(in srgb, var(--accent) 74%, var(--text));
}
.account-modal__heading {
  flex: 1;
  min-width: 0;
}
.account-modal__title {
  margin: 0;
  font-size: var(--fs-lg);
  font-weight: 700;
}
.account-modal__desc {
  margin: 4px 0 0;
  color: var(--text-dim);
  font-size: var(--fs-xs);
  line-height: 1.6;
}
.account-modal__close {
  display: inline-flex;
  width: 30px;
  height: 30px;
  flex: 0 0 30px;
  align-items: center;
  justify-content: center;
  border: 1px solid transparent;
  border-radius: var(--radius-control);
  background: none;
  color: var(--text-dim);
  cursor: pointer;
}
.account-modal__close:hover,
.account-modal__close:focus-visible {
  border-color: var(--border);
  background: color-mix(in srgb, var(--surface-2) 76%, transparent);
  color: var(--text);
}
.account-modal__body {
  overflow-y: auto;
  padding: var(--sp-4);
}
@media (max-width: 640px) {
  .account-overlay { padding: var(--sp-2); }
  .account-modal { max-height: 94vh; }
  .account-modal__head { padding: var(--sp-3); }
  .account-modal__body { padding: var(--sp-3); }
}
</style>