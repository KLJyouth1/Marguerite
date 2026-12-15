<!--
  底部上拉大面板（M2）。

  语义：从底栏 32px 的「上拉」按钮/快捷键打开，是**对话区内的模态面板**：
  `role="dialog" aria-modal="true"`，遮罩只盖住对话区（不压顶栏/底栏/右槽），
  面板底边贴住底栏上沿，内部滚动。层级只用 `--layer-drawer-scrim` /
  `--layer-drawer`，不写裸 z-index。

  互斥见 `stores/shellLayout.ts`：打开时右槽关闭、底栏收敛到 compact；
  底栏离开 compact 或右槽重新打开时自动关闭本面板。
-->
<template>
  <Transition name="shell-bottom-sheet">
    <div
      v-if="open"
      ref="rootRef"
      class="shell-bottom-sheet-layer"
      :style="{ '--bottom-sheet-bottom': `${safeDockHeight}px` }"
    >
      <div
        class="shell-bottom-sheet__scrim"
        aria-hidden="true"
        data-testid="bottom-sheet-scrim"
        @click="emit('close')"
      />
      <section
        id="shell-bottom-sheet"
        ref="panelRef"
        class="shell-bottom-sheet"
        role="dialog"
        aria-modal="true"
        :aria-label="copy.sheet.bottomTitle"
        data-testid="bottom-sheet"
      >
        <div class="shell-bottom-sheet__grip" aria-hidden="true"><span /></div>
        <header class="shell-bottom-sheet__head">
          <div class="shell-bottom-sheet__identity">
            <Icon name="listTree" :size="16" aria-hidden="true" />
            <div class="shell-bottom-sheet__title">
              <strong>{{ copy.sheet.bottomTitle }}</strong>
              <span>{{ copy.sheet.bottomSubtitle }}</span>
            </div>
          </div>
          <div v-roving-tabs class="shell-bottom-sheet__tabs" role="tablist" :aria-label="copy.dock.tabsLabel">
            <button
              v-for="item in TABS"
              :key="item"
              type="button"
              role="tab"
              class="shell-bottom-sheet__tab"
              :class="{ 'is-active': item === tab }"
              :aria-selected="item === tab"
              aria-controls="shell-bottom-sheet-body"
              :data-testid="`bottom-sheet-tab-${item}`"
              @click="emit('update:tab', item)"
            >
              <Icon :name="TAB_ICONS[item]" :size="12" aria-hidden="true" />
              {{ copy.dock[item] }}
            </button>
          </div>
          <span class="shell-bottom-sheet__spacer" />
          <span class="shell-bottom-sheet__hint">{{ shortcutHint }}</span>
          <button
            ref="closeRef"
            type="button"
            class="shell-bottom-sheet__close"
            :aria-label="copy.sheet.bottomClose"
            data-testid="bottom-sheet-close"
            @click="emit('close')"
          >
            <Icon name="x" :size="14" aria-hidden="true" />
          </button>
        </header>
        <div
          id="shell-bottom-sheet-body"
          class="shell-bottom-sheet__body"
          role="tabpanel"
          :aria-label="copy.dock[tab]"
        >
          <slot />
        </div>
      </section>
    </div>
  </Transition>
</template>

<script setup lang="ts">
import { computed, nextTick, onUnmounted, ref, watch } from 'vue'
import { vRovingTabs } from '@/directives/rovingTabs'
import Icon from '@/components/Icon.vue'
import { useShellCopy } from '@/composables/shell/shellCopy'
import type { ShellDockTab } from '@/stores/shellLayout'

const props = withDefaults(defineProps<{
  open: boolean
  /** 锚点底栏高度（compact 32 / 压缩值）。 */
  dockHeight: number
  tab?: ShellDockTab
  shortcutHint?: string
}>(), {
  tab: 'terminal',
  shortcutHint: '',
})

const emit = defineEmits<{
  close: []
  'update:tab': [tab: ShellDockTab]
}>()

const TABS: readonly ShellDockTab[] = ['terminal', 'logs', 'queue']
const TAB_ICONS = {
  terminal: 'terminal',
  logs: 'logs',
  queue: 'listChecks',
} as const

const copy = useShellCopy()
const rootRef = ref<HTMLElement | null>(null)
const panelRef = ref<HTMLElement | null>(null)
const closeRef = ref<HTMLButtonElement | null>(null)
const safeDockHeight = computed(() => (
  Number.isFinite(props.dockHeight) ? Math.max(0, Math.round(props.dockHeight)) : 0
))

/* 打开时把对话区其它兄弟节点设为 inert，关闭时逐条恢复。只改本组件亲自
   设置过的节点，绝不把别人已经设好的 inert 误清除。 */
const inerted = new Set<HTMLElement>()

function setSiblingsInert(on: boolean) {
  const root = rootRef.value
  const parent = root?.parentElement
  if (!parent) return
  if (on) {
    for (const child of Array.from(parent.children)) {
      if (!(child instanceof HTMLElement) || child === root) continue
      if (child.inert) continue
      child.inert = true
      inerted.add(child)
    }
    return
  }
  for (const child of inerted) child.inert = false
  inerted.clear()
}

function focusables(): HTMLElement[] {
  const panel = panelRef.value
  if (!panel) return []
  return Array.from(panel.querySelectorAll<HTMLElement>(
    'button:not([disabled]), [href], input:not([disabled]), select, textarea, [tabindex="0"]',
  )).filter(el => el.offsetParent !== null)
}

function onDocumentKeydown(event: KeyboardEvent) {
  if (!props.open) return
  if (event.key === 'Escape') {
    event.preventDefault()
    event.stopPropagation()
    emit('close')
    return
  }
  if (event.key !== 'Tab') return
  const list = focusables()
  if (!list.length) return
  const first = list[0]
  const last = list[list.length - 1]
  if (event.shiftKey && document.activeElement === first) {
    event.preventDefault()
    last.focus()
  } else if (!event.shiftKey && document.activeElement === last) {
    event.preventDefault()
    first.focus()
  }
}

watch(() => props.open, async (open) => {
  if (!open) {
    // 关闭时同步恢复兄弟节点的 inert：焦点归还（父组件 nextTick 聚焦底栏按钮）
    // 必须发生在 inert 解除之后，否则 focus() 会被浏览器静默拒绝。
    setSiblingsInert(false)
    return
  }
  await nextTick()
  setSiblingsInert(true)
  closeRef.value?.focus()
}, { immediate: true })

if (typeof document !== 'undefined') {
  document.addEventListener('keydown', onDocumentKeydown, true)
}
onUnmounted(() => {
  document.removeEventListener('keydown', onDocumentKeydown, true)
  setSiblingsInert(false)
})
</script>

<style scoped>
.shell-bottom-sheet-layer {
  inset: 0;
  pointer-events: none;
  position: absolute;
  z-index: var(--layer-drawer-scrim);
}

.shell-bottom-sheet__scrim {
  background: var(--scrim);
  inset: 0 0 calc(var(--bottom-sheet-bottom, 0px) + 1px) 0;
  pointer-events: auto;
  position: absolute;
}

.shell-bottom-sheet {
  background: var(--bg-surface);
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-panel);
  bottom: calc(var(--bottom-sheet-bottom, 0px) + 1px);
  box-shadow: var(--shadow-xl);
  box-sizing: border-box;
  color: var(--text);
  display: flex;
  flex-direction: column;
  height: min(560px, calc(100% - var(--bottom-sheet-bottom, 0px) - 25px));
  left: 12px;
  min-height: 0;
  overflow: hidden;
  pointer-events: auto;
  position: absolute;
  right: 12px;
  z-index: var(--layer-drawer);
}

.shell-bottom-sheet__grip {
  align-items: center;
  display: flex;
  flex: 0 0 14px;
  justify-content: center;
  padding-top: var(--sp-2);
}

.shell-bottom-sheet__grip span {
  background: var(--border-strong);
  border-radius: var(--radius-pill);
  height: 3px;
  width: 40px;
}

.shell-bottom-sheet__head {
  align-items: center;
  border-bottom: 1px solid var(--hairline);
  display: flex;
  flex: 0 0 42px;
  gap: var(--sp-2);
  min-width: 0;
  padding: 0 var(--sp-3);
}

.shell-bottom-sheet__identity {
  align-items: center;
  color: var(--text-muted);
  display: flex;
  flex: 0 0 auto;
  gap: var(--sp-2);
  min-width: 0;
}

.shell-bottom-sheet__title {
  display: flex;
  flex-direction: column;
  gap: 1px;
  min-width: 0;
}

.shell-bottom-sheet__title strong {
  color: var(--text);
  font-size: var(--fs-xs);
  font-weight: 600;
  white-space: nowrap;
}

.shell-bottom-sheet__title span {
  color: var(--text-dim);
  font-size: var(--fs-2xs);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.shell-bottom-sheet__tabs {
  align-items: center;
  display: flex;
  gap: 2px;
  min-width: 0;
}

.shell-bottom-sheet__tab {
  align-items: center;
  background: transparent;
  border: 0;
  border-radius: var(--radius-xs);
  color: var(--text-dim);
  cursor: pointer;
  display: inline-flex;
  font-size: var(--fs-xs);
  gap: var(--sp-1);
  min-height: 28px;
  padding: 0 var(--sp-2);
  white-space: nowrap;
}

.shell-bottom-sheet__tab:hover {
  background: var(--bg-hover);
  color: var(--text-muted);
}

.shell-bottom-sheet__tab.is-active {
  background: var(--bg-elevated);
  color: var(--text);
}

.shell-bottom-sheet__tab:focus-visible,
.shell-bottom-sheet__close:focus-visible {
  outline: 2px solid var(--accent);
  outline-offset: 2px;
}

.shell-bottom-sheet__spacer {
  flex: 1 1 auto;
  min-width: var(--sp-1);
}

.shell-bottom-sheet__hint {
  color: var(--text-dim);
  font-size: var(--fs-2xs);
  white-space: nowrap;
}

.shell-bottom-sheet__close {
  align-items: center;
  background: transparent;
  border: 1px solid transparent;
  border-radius: var(--radius-sm);
  color: var(--text-dim);
  cursor: pointer;
  display: inline-grid;
  flex: 0 0 auto;
  height: 28px;
  place-items: center;
  width: 28px;
}

.shell-bottom-sheet__close:hover {
  background: var(--bg-hover);
  color: var(--text);
}

.shell-bottom-sheet__body {
  flex: 1 1 auto;
  min-height: 0;
  overflow: auto;
  padding: var(--sp-3);
}

/* 上拉：面板从下往上 12px 进入，起点更低，不越过底栏/顶栏。 */
.shell-bottom-sheet-enter-active,
.shell-bottom-sheet-leave-active {
  transition: opacity var(--dur-base) var(--ease-standard);
}

.shell-bottom-sheet-enter-active .shell-bottom-sheet,
.shell-bottom-sheet-leave-active .shell-bottom-sheet {
  transition: transform var(--dur-enter) var(--ease-out);
}

.shell-bottom-sheet-enter-from,
.shell-bottom-sheet-leave-to {
  opacity: 0;
}

.shell-bottom-sheet-enter-from .shell-bottom-sheet,
.shell-bottom-sheet-leave-to .shell-bottom-sheet {
  transform: translateY(12px);
}

@media (max-width: 767.98px) {
  .shell-bottom-sheet__hint,
  .shell-bottom-sheet__title span {
    display: none;
  }
}

@media (prefers-reduced-motion: reduce) {
  .shell-bottom-sheet-enter-active,
  .shell-bottom-sheet-leave-active,
  .shell-bottom-sheet-enter-active .shell-bottom-sheet,
  .shell-bottom-sheet-leave-active .shell-bottom-sheet {
    transition: none;
  }
  .shell-bottom-sheet-enter-from .shell-bottom-sheet,
  .shell-bottom-sheet-leave-to .shell-bottom-sheet {
    transform: none;
  }
}
</style>
