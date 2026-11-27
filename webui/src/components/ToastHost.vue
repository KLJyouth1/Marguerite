<template>
  <!-- 传送到 body：`#app` 自己是一个 z-index:1 的堆叠上下文，留在里面时
       即使 .toast-host 写了 var(--layer-toast)，也会整体被 body 上的
       设置弹层（var(--layer-modal)）盖住（真机实测：重连失败 toast 只剩
       右边缘一条）。 -->
  <Teleport to="body">
    <TransitionGroup
      name="toast-stack"
      tag="div"
      class="toast-host"
      data-testid="toast-host"
    >
      <div
        v-for="toast in toasts"
        :key="toast.id"
        class="toast"
        :class="`toast--${toast.tone}`"
        :role="toast.tone === 'warn' || toast.tone === 'danger' ? 'alert' : 'status'"
        data-testid="toast"
        @mouseenter="pauseToast(toast.id)"
        @mouseleave="resumeToast(toast.id)"
        @focusin="pauseToast(toast.id)"
        @focusout="resumeToast(toast.id)"
      >
        <Icon class="toast__icon" :name="toneIcon(toast.tone)" :size="15" aria-hidden="true" />
        <span class="toast__message">{{ toast.message }}</span>
        <button
          type="button"
          class="toast__dismiss"
          :aria-label="t('shared.toast.dismiss')"
          @click="dismissToast(toast.id)"
        >
          <Icon name="x" :size="14" />
        </button>
      </div>
    </TransitionGroup>
  </Teleport>
</template>

<script setup lang="ts">
import { onBeforeUnmount, onMounted } from 'vue'
import { useI18n } from 'vue-i18n'
import Icon from '@/components/Icon.vue'
import { hasOpenDialogLayer } from '@/composables/useDialogA11y'
import { useToasts, type ToastTone } from '@/composables/useToasts'
import type { IconName } from '@/utils/icons'

const { t } = useI18n()
const { toasts, dismissToast, pauseToast, resumeToast, dismissLatestToast } = useToasts()

const TONE_ICON: Record<ToastTone, IconName> = {
  info: 'info',
  ok: 'check',
  warn: 'alertTriangle',
  danger: 'alertTriangle',
}

function toneIcon(tone: ToastTone): IconName {
  return TONE_ICON[tone]
}

function onKeydown(ev: KeyboardEvent) {
  if (ev.key !== 'Escape' || !toasts.value.length) return
  // 浮层（弹窗/抽屉）优先消费 Esc；菜单自己处理，避免一次关两层。
  if (hasOpenDialogLayer()) return
  const target = ev.target as Element | null
  if (target?.closest?.('[role="menu"]')) return
  if (document.querySelector('[data-testid="app-context-menu"]')) return
  ev.preventDefault()
  dismissLatestToast()
}

onMounted(() => document.addEventListener('keydown', onKeydown))
onBeforeUnmount(() => document.removeEventListener('keydown', onKeydown))
</script>

<style scoped>
.toast-host {
  /* 右上角通知栈：右下角是桌宠（Viky）与底部状态栏的地盘，通知放那里必然遮挡
     （视觉审计 18/18 截图）。top 64px 让开 36px 高的顶栏（inset 12px）+ 间距。 */
  position: fixed;
  right: var(--sp-4);
  top: 64px;
  z-index: var(--layer-toast);
  display: flex;
  flex-direction: column;
  align-items: flex-end;
  gap: var(--sp-2);
  pointer-events: none;
}

.toast {
  position: relative;
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  max-width: 360px;
  padding: 11px 12px 11px 14px;
  overflow: hidden;
  border: 1px solid color-mix(in srgb, var(--border-strong) 72%, transparent);
  border-radius: var(--radius-card);
  background: color-mix(in srgb, var(--bg-elevated) 92%, transparent);
  color: var(--text);
  font-size: var(--fs-sm);
  box-shadow: var(--elev-3);
  backdrop-filter: blur(18px) saturate(1.1);
  -webkit-backdrop-filter: blur(18px) saturate(1.1);
  pointer-events: auto;
}

.toast::before {
  align-self: stretch;
  width: 3px;
  border-radius: var(--radius-pill);
  background: var(--accent);
  content: '';
  flex: 0 0 auto;
}

.toast--ok {
  border-color: color-mix(in srgb, var(--ok) 45%, var(--border-strong));
  background: color-mix(in srgb, var(--ok) 10%, var(--bg-elevated));
}

.toast--ok::before {
  background: var(--ok);
}

.toast--warn {
  border-color: color-mix(in srgb, var(--warn) 45%, var(--border-strong));
  background: color-mix(in srgb, var(--warn) 10%, var(--bg-elevated));
}

.toast--warn::before {
  background: var(--warn);
}

.toast--danger {
  border-color: color-mix(in srgb, var(--danger) 45%, var(--border-strong));
  background: color-mix(in srgb, var(--danger) 10%, var(--bg-elevated));
}

.toast--danger::before {
  background: var(--danger);
}

.toast__icon {
  flex: 0 0 auto;
  color: var(--accent);
}

.toast--ok .toast__icon {
  color: var(--ok);
}

.toast--warn .toast__icon {
  color: var(--warn);
}

.toast--danger .toast__icon {
  color: var(--danger);
}

.toast__message {
  min-width: 0;
  overflow-wrap: anywhere;
}

.toast__dismiss {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  flex-shrink: 0;
  padding: var(--sp-1);
  border: none;
  border-radius: var(--radius-sm);
  background: transparent;
  color: var(--text-muted);
  cursor: pointer;
  transition: var(--transition);
}

.toast__dismiss:hover {
  color: var(--text);
  background: var(--bg-hover);
}

.toast__dismiss:focus-visible {
  outline: none;
  box-shadow: var(--focus-ring);
}

.toast-stack-enter-active {
  transition:
    opacity var(--dur-base) var(--ease-out),
    transform var(--dur-base) var(--ease-spring);
}

.toast-stack-leave-active {
  position: absolute;
  right: 0;
  transition:
    opacity var(--dur-fast) var(--ease-in),
    transform var(--dur-fast) var(--ease-in);
}

.toast-stack-move {
  transition: transform var(--dur-base) var(--ease-out);
}

.toast-stack-enter-from {
  opacity: 0;
  transform: translateY(-8px) scale(0.97);
}

.toast-stack-leave-to {
  opacity: 0;
  transform: translateX(12px) scale(0.98);
}

@media (prefers-reduced-motion: reduce) {
  .toast-stack-enter-active,
  .toast-stack-leave-active,
  .toast-stack-move {
    transition: none;
  }
}

@media (max-width: 767.98px) {
  .toast-host {
    left: var(--sp-4);
    align-items: stretch;
  }

  .toast {
    max-width: none;
  }
}
</style>
