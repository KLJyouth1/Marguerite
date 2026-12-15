<template>
  <div
    ref="rootRef"
    class="chat-header"
    :data-layout="layout"
    data-testid="chat-header-actions"
  >
    <div class="chat-header__identity">
      <h1 class="chat-header__title chat-label" :title="sessionKey">{{ title }}</h1>
      <AgentPersonaBadge />
      <button
        v-if="layout === 'wide'"
        ref="wideCopyRef"
        type="button"
        class="chat-header__copy"
        :class="{ 'is-success': copyState === 'ok' }"
        :title="copyLabel"
        :aria-label="copyLabel"
        @click="emit('copy-session-key')"
      >
        <Icon :name="copyIcon" :size="14" />
      </button>
      <span class="chat-header__copy-live" aria-live="polite">{{ copyLiveText }}</span>
    </div>

    <div v-if="layout === 'wide'" class="chat-header__actions">
      <ExpertSessionPicker />
      <button
        v-if="deliverableCount > 0"
        ref="wideDeliverablesRef"
        type="button"
        class="chat-header__action chat-header__action--deliverables chat-share-btn chat-deliverables-btn"
        :title="deliverablesLabel"
        :aria-label="deliverablesLabel"
        data-testid="chat-session-action-deliverables"
        @click="emit('open-deliverables')"
      >
        <Icon name="download" :size="14" />
        <span class="chat-share-btn__label">{{ deliverablesLabel }}</span>
      </button>
      <button
        v-if="fileChangesVisible"
        ref="wideFileChangesRef"
        type="button"
        class="chat-header__action chat-header__action--icon"
        :title="fileChangesLabel"
        :aria-label="fileChangesLabel"
        data-testid="chat-session-action-file-changes"
        @click="emit('open-file-changes')"
      >
        <Icon name="fileText" :size="16" />
      </button>
      <button
        v-if="!shareMode"
        ref="wideShareRef"
        type="button"
        class="chat-header__action chat-share-btn"
        :disabled="shareableMessageCount === 0"
        :title="shareLabel"
        :aria-label="shareAriaLabel"
        data-testid="chat-session-action-share"
        @click="emit('start-share')"
      >
        <Icon name="share" :size="14" />
        <span class="chat-share-btn__label">{{ t('chat.share') }}</span>
      </button>
      <button
        ref="wideCompactRef"
        type="button"
        class="chat-header__action chat-header__action--icon"
        :disabled="compactBusy"
        :title="compactLabel"
        :aria-label="compactLabel"
        data-testid="chat-session-action-compact"
        @click="emit('compact-context')"
      >
        <Icon name="collapse" :size="16" />
      </button>
    </div>

    <div v-else ref="compactActionsRef" class="chat-header__actions chat-header__actions--compact">
      <button
        v-if="primaryAction"
        ref="primaryActionRef"
        type="button"
        class="chat-header__action chat-header__action--icon"
        :class="{
          'chat-header__action--deliverables chat-deliverables-btn': primaryAction === 'deliverables',
        }"
        :title="primaryActionLabel"
        :aria-label="primaryActionLabel"
        :data-action="primaryAction"
        data-testid="chat-header-primary-action"
        @click="invoke(primaryAction)"
      >
        <Icon :name="primaryAction === 'deliverables' ? 'download' : 'share'" :size="16" />
      </button>

      <button
        ref="menuTriggerRef"
        type="button"
        class="chat-header__action chat-header__action--icon"
        :class="{ 'is-open': menuOpen }"
        :title="t('chat.sessionActions')"
        :aria-label="t('chat.sessionActions')"
        aria-haspopup="menu"
        :aria-expanded="menuOpen"
        aria-controls="chat-session-actions-menu"
        data-testid="chat-session-actions-trigger"
        @click.stop="toggleMenu"
        @keydown.down.prevent="openMenu('first')"
        @keydown.up.prevent="openMenu('last')"
      >
        <Icon name="moreHorizontal" :size="18" />
      </button>

      <div
        v-if="menuOpen"
        id="chat-session-actions-menu"
        ref="menuRef"
        class="chat-header__menu"
        role="menu"
        :aria-label="t('chat.sessionActions')"
        data-testid="chat-session-actions-menu"
        @keydown="onMenuKeydown"
      >
        <button
          v-if="menuActions.includes('deliverables')"
          type="button"
          class="chat-header__menu-item"
          role="menuitem"
          data-testid="chat-session-action-deliverables"
          @click="invoke('deliverables', true)"
        >
          <Icon name="download" :size="16" />
          <span>{{ deliverablesLabel }}</span>
        </button>
        <button
          v-if="menuActions.includes('share')"
          type="button"
          class="chat-header__menu-item"
          role="menuitem"
          :aria-disabled="shareableMessageCount === 0"
          data-testid="chat-session-action-share"
          @click="invoke('share', true)"
        >
          <Icon name="share" :size="16" />
          <span class="chat-header__menu-copy">
            <span>{{ t('chat.share') }}</span>
            <small v-if="shareableMessageCount === 0">{{ t('chat.shareSendFirst') }}</small>
          </span>
        </button>
        <button
          v-if="menuActions.includes('file-changes')"
          type="button"
          class="chat-header__menu-item"
          role="menuitem"
          data-testid="chat-session-action-file-changes"
          @click="invoke('file-changes', true)"
        >
          <Icon name="fileText" :size="16" />
          <span>{{ fileChangesLabel }}</span>
        </button>
        <button
          type="button"
          class="chat-header__menu-item"
          role="menuitem"
          :disabled="compactBusy"
          data-testid="chat-session-action-compact"
          @click="invoke('compact-context', true)"
        >
          <Icon name="collapse" :size="16" />
          <span>{{ compactLabel }}</span>
        </button>
        <button
          type="button"
          class="chat-header__menu-item"
          role="menuitem"
          data-testid="chat-session-action-copy"
          @click="invoke('copy-session-key', true)"
        >
          <Icon :name="copyIcon" :size="16" />
          <span>{{ copyLabel }}</span>
        </button>
        <button
          v-if="menuActions.includes('export-session-markdown')"
          type="button"
          class="chat-header__menu-item"
          role="menuitem"
          data-testid="chat-session-action-export-session-markdown"
          @click="invoke('export-session-markdown', true)"
        >
          <Icon name="fileText" :size="16" />
          <span>{{ t('chat.exportSessionMarkdown') }}</span>
        </button>
      </div>
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed, nextTick, onMounted, onUnmounted, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import Icon from '@/components/Icon.vue'
import AgentPersonaBadge from '@/components/chat/AgentPersonaBadge.vue'
import ExpertSessionPicker from '@/components/chat/ExpertSessionPicker.vue'
import { useDialogLayer } from '@/composables/useDialogA11y'
import { useDocumentEvent } from '@/composables/useDocumentEvent'
import type { IconName } from '@/utils/icons'

type Layout = 'wide' | 'compact' | 'tight'
type Action = 'deliverables' | 'share' | 'copy-session-key' | 'compact-context' | 'file-changes' | 'export-session-markdown'

const props = defineProps<{
  title: string
  sessionKey: string
  copyState: string | null
  copyIcon: IconName
  copyLiveText: string
  deliverableCount: number
  shareMode: boolean
  shareableMessageCount: number
  compactBusy?: boolean
  fileChangesVisible?: boolean
  /** 有无可导出的会话档案：没有持久化 sessionKey 时后端 `sessions.export` 无历史可回放。 */
  sessionExportEnabled?: boolean
}>()

const emit = defineEmits<{
  'open-deliverables': []
  'open-file-changes': []
  'start-share': []
  'copy-session-key': []
  'compact-context': []
  'export-session-markdown': []
}>()

const { t } = useI18n()
const rootRef = ref<HTMLDivElement | null>(null)
const compactActionsRef = ref<HTMLDivElement | null>(null)
const menuTriggerRef = ref<HTMLButtonElement | null>(null)
const menuRef = ref<HTMLDivElement | null>(null)
const primaryActionRef = ref<HTMLButtonElement | null>(null)
const wideDeliverablesRef = ref<HTMLButtonElement | null>(null)
const wideFileChangesRef = ref<HTMLButtonElement | null>(null)
const wideShareRef = ref<HTMLButtonElement | null>(null)
const wideCompactRef = ref<HTMLButtonElement | null>(null)
const wideCopyRef = ref<HTMLButtonElement | null>(null)
const layout = ref<Layout>('wide')
const menuOpen = ref(false)
useDialogLayer(computed(() => menuOpen.value))
let resizeObserver: ResizeObserver | null = null
// 与 base.css 隐藏主按钮的断点同源（max-width: 480px）。
const narrowViewport = ref(false)
let narrowQuery: MediaQueryList | null = null
function syncNarrowViewport() {
  narrowViewport.value = narrowQuery?.matches ?? false
}

const copyLabel = computed(() => props.copyState === 'ok' ? t('chat.copied') : t('chat.copySessionKey'))
const deliverablesLabel = computed(() => t('chat.deliverablesCount', { count: props.deliverableCount }))
const fileChangesLabel = computed(() => t('chat.fileChange.title'))
const compactLabel = computed(() => t('chat.compactContext'))
const shareLabel = computed(() => props.shareableMessageCount === 0
  ? t('chat.shareSendFirst')
  : t('chat.shareSelectHint'))
const shareAriaLabel = computed(() => props.shareableMessageCount === 0
  ? t('chat.shareSendFirst')
  : t('chat.share'))

const primaryAction = computed<Action | null>(() => {
  if (layout.value === 'tight') return null
  // ≤480px 的样式把会话动作主按钮隐藏（顶栏路由区只留模型名与会话动作菜单）。
  // 组件必须按同一断点不渲染它：菜单按「主按钮已承载该动作」省略对应条目，
  // 主按钮一旦被样式藏掉，那个动作就既不在按钮上、也不在菜单里 —— 入口不可达。
  // 实测：375 宽下交付物入口整体消失（e2e/deliverables.spec.ts:247）。
  if (narrowViewport.value) return null
  if (props.deliverableCount > 0) return 'deliverables'
  if (!props.shareMode && props.shareableMessageCount > 0) return 'share'
  return null
})

const primaryActionLabel = computed(() => primaryAction.value === 'deliverables'
  ? deliverablesLabel.value
  : shareAriaLabel.value)

const menuActions = computed<Action[]>(() => {
  const actions: Action[] = []
  if (props.deliverableCount > 0 && primaryAction.value !== 'deliverables') actions.push('deliverables')
  if (!props.shareMode && primaryAction.value !== 'share') actions.push('share')
  if (props.fileChangesVisible) actions.push('file-changes')
  actions.push('compact-context')
  actions.push('copy-session-key')
  if (props.sessionExportEnabled) actions.push('export-session-markdown')
  return actions
})

function isVisible(element: HTMLElement | null): element is HTMLElement {
  return Boolean(element && element.getClientRects().length > 0)
}

function syncLayout() {
  const width = rootRef.value?.getBoundingClientRect().width ?? 0
  const next: Layout = width < 144
    ? 'tight'
    : (window.innerWidth <= 768 || width < 560 ? 'compact' : 'wide')
  if (next === layout.value) return
  const restoreFocus = menuOpen.value
    && menuRef.value?.contains(document.activeElement)
  layout.value = next
  menuOpen.value = false
  if (restoreFocus) {
    void nextTick(() => {
      if (next !== 'wide') {
        menuTriggerRef.value?.focus()
        return
      }
      const fallback = wideDeliverablesRef.value
        || wideFileChangesRef.value
        || wideShareRef.value
        || wideCopyRef.value
      fallback?.focus()
    })
  }
}

function menuItems(): HTMLButtonElement[] {
  return Array.from(menuRef.value?.querySelectorAll<HTMLButtonElement>('[role="menuitem"]') ?? [])
}

function focusMenuItem(position: 'first' | 'last') {
  const items = menuItems()
  const target = position === 'last' ? items[items.length - 1] : items[0]
  target?.focus()
}

function openMenu(position: 'first' | 'last' = 'first') {
  menuOpen.value = true
  void nextTick(() => focusMenuItem(position))
}

function closeMenu(restoreFocus = false) {
  if (restoreFocus) menuTriggerRef.value?.focus()
  menuOpen.value = false
}

function toggleMenu() {
  if (menuOpen.value) closeMenu(true)
  else openMenu()
}

function invoke(action: Action, fromMenu = false) {
  if (action === 'share' && props.shareableMessageCount === 0) return
  // Dialogs capture their invoker synchronously. Move focus to a stable node
  // before the menu item is unmounted so close-focus never falls back to body.
  if (fromMenu) closeMenu(true)
  if (action === 'deliverables') emit('open-deliverables')
  if (action === 'file-changes') emit('open-file-changes')
  if (action === 'share') emit('start-share')
  if (action === 'compact-context') emit('compact-context')
  if (action === 'copy-session-key') emit('copy-session-key')
  if (action === 'export-session-markdown') emit('export-session-markdown')
}

function onMenuKeydown(event: KeyboardEvent) {
  const items = menuItems()
  if (!items.length) return
  const current = items.indexOf(document.activeElement as HTMLButtonElement)
  if (event.key === 'Escape') {
    event.preventDefault()
    closeMenu(true)
    return
  }
  if (event.key === 'Tab') {
    menuOpen.value = false
    return
  }
  let nextIndex: number | null = null
  if (event.key === 'ArrowDown') nextIndex = current < 0 ? 0 : (current + 1) % items.length
  if (event.key === 'ArrowUp') nextIndex = current < 0 ? items.length - 1 : (current - 1 + items.length) % items.length
  if (event.key === 'Home') nextIndex = 0
  if (event.key === 'End') nextIndex = items.length - 1
  if (nextIndex == null) return
  event.preventDefault()
  items[nextIndex]?.focus()
}

function focusAction(action: Action): boolean {
  const direct = action === 'deliverables'
    ? wideDeliverablesRef.value
    : action === 'file-changes'
      ? wideFileChangesRef.value
      : action === 'share'
        ? wideShareRef.value
        : action === 'compact-context'
          ? wideCompactRef.value
          : wideCopyRef.value
  if (isVisible(direct)) {
    direct.focus()
    return true
  }
  if (primaryAction.value === action && isVisible(primaryActionRef.value)) {
    primaryActionRef.value.focus()
    return true
  }
  if (isVisible(menuTriggerRef.value)) {
    menuTriggerRef.value.focus()
    return true
  }
  return false
}

useDocumentEvent('click', (event) => {
  if (!menuOpen.value) return
  if (event.target instanceof Node && !compactActionsRef.value?.contains(event.target)) {
    menuOpen.value = false
  }
})

useDocumentEvent('keydown', (event) => {
  if (event.key === 'Escape' && menuOpen.value) {
    event.preventDefault()
    closeMenu(true)
  }
})

watch(() => [
  props.deliverableCount,
  props.shareMode,
  props.shareableMessageCount,
  props.fileChangesVisible,
], () => {
  if (menuOpen.value) closeMenu(true)
})

onMounted(() => {
  syncLayout()
  if (typeof window.matchMedia === 'function') {
    narrowQuery = window.matchMedia('(max-width: 480px)')
    syncNarrowViewport()
    narrowQuery.addEventListener('change', syncNarrowViewport)
  }
  if (typeof ResizeObserver !== 'undefined' && rootRef.value) {
    resizeObserver = new ResizeObserver(syncLayout)
    resizeObserver.observe(rootRef.value)
  }
  window.addEventListener('resize', syncLayout)
})

onUnmounted(() => {
  resizeObserver?.disconnect()
  resizeObserver = null
  narrowQuery?.removeEventListener('change', syncNarrowViewport)
  narrowQuery = null
  window.removeEventListener('resize', syncLayout)
})

defineExpose({ focusAction, closeMenu })
</script>

<style scoped>
.chat-header {
  align-items: center;
  display: flex;
  gap: var(--sp-2);
  height: 100%;
  min-width: 0;
  width: 100%;
}

.chat-header__identity {
  align-items: center;
  display: flex;
  flex: 1 1 auto;
  gap: var(--sp-1);
  min-width: 0;
}

.chat-header__title {
  color: var(--text);
  flex: 1 1 auto;
  font-size: var(--fs-md);
  font-weight: 500;
  line-height: 1.3;
  margin: 0;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.chat-header__copy {
  align-items: center;
  background: none;
  border: 0;
  color: var(--text-muted);
  cursor: pointer;
  display: inline-flex;
  flex: 0 0 auto;
  justify-content: center;
  min-height: 30px;
  min-width: 30px;
  padding: var(--sp-1);
}

.chat-header__copy:hover,
.chat-header__copy:focus-visible {
  color: var(--text);
}

.chat-header__copy.is-success {
  color: var(--ok);
}

.chat-header__copy-live {
  border: 0;
  clip: rect(0 0 0 0);
  height: 1px;
  margin: -1px;
  overflow: hidden;
  padding: 0;
  position: absolute;
  white-space: nowrap;
  width: 1px;
}

.chat-header__actions {
  align-items: center;
  display: flex;
  flex: 0 0 auto;
  gap: var(--sp-2);
  min-width: 0;
  position: relative;
}

.chat-header__actions--compact {
  gap: var(--sp-1);
}

.chat-header__action {
  align-items: center;
  background: var(--bg-surface);
  border: 1px solid var(--border);
  border-radius: var(--radius-full);
  color: var(--text-muted);
  cursor: pointer;
  display: inline-flex;
  font: inherit;
  font-size: var(--fs-xs);
  gap: var(--sp-1);
  justify-content: center;
  min-height: 30px;
  padding: 0.25rem 0.625rem;
  white-space: nowrap;
}

.chat-header__action:hover:not(:disabled),
.chat-header__action:focus-visible,
.chat-header__action.is-open {
  background: var(--bg-hover);
  border-color: var(--border-strong);
  color: var(--text);
}

.chat-header__action:disabled {
  cursor: not-allowed;
  opacity: 0.6;
}

.chat-header__action--deliverables {
  color: var(--accent);
}

.chat-header__action--icon {
  background: var(--bg-elevated);
  flex: 0 0 44px;
  height: 44px;
  min-height: 44px;
  min-width: 44px;
  padding: 0;
  width: 44px;
}

.chat-header__action--icon-small {
  min-width: 30px;
  padding: 0.25rem;
}

.chat-header__menu {
  background: var(--bg-elevated);
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  box-shadow: var(--shadow-lg);
  max-width: calc(100vw - (2 * var(--sp-3)));
  min-width: min(250px, calc(100vw - (2 * var(--sp-3))));
  padding: var(--sp-1);
  position: absolute;
  right: 0;
  top: calc(100% + 6px);
  z-index: 80;
}

.chat-header__menu-item {
  align-items: center;
  background: none;
  border: 0;
  border-radius: var(--radius-sm);
  color: var(--text-muted);
  cursor: pointer;
  display: flex;
  font: inherit;
  font-size: var(--fs-sm);
  gap: var(--sp-2);
  min-height: 44px;
  padding: var(--sp-2) var(--sp-3);
  text-align: left;
  width: 100%;
}

.chat-header__menu-item:hover,
.chat-header__menu-item:focus-visible {
  background: var(--bg-hover);
  color: var(--text);
  outline: none;
}

.chat-header__menu-item[aria-disabled='true'] {
  cursor: not-allowed;
  opacity: 0.62;
}

.chat-header__menu-copy,
.chat-header__menu-copy > span,
.chat-header__menu-copy > small {
  display: block;
}

.chat-header__menu-copy {
  min-width: 0;
}

.chat-header__menu-copy > small {
  color: var(--text-muted);
  font-size: var(--fs-xs);
  margin-top: 2px;
}

.chat-header[data-layout='tight'] .chat-header__identity {
  flex-basis: 0;
}

@media (max-width: 767.98px) {
  .chat-header__copy,
  .chat-header__action {
    min-height: 44px;
  }
}

@media (max-width: 480px) {
  .chat-header__menu {
    left: var(--sp-3);
    max-width: none;
    min-width: 0;
    position: fixed;
    right: var(--sp-3);
    top: calc(64px + env(safe-area-inset-top, 0px));
    width: auto;
  }
}
</style>
