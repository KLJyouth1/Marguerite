// 外壳视口 / 停靠区 / 右侧面板布局（从 ChatView.vue 抽出，行为不变）。
//
// 这几条 computed 只回答「聊天列给右栏让多少宽、底栏占多少高、根节点写哪些 CSS 变量」：
// 判据全部来自实测容器宽度（不是视口断点），因为 `.content--chat` 的宽度已经扣掉了
// docked 侧栏与工作台占位，而面板宽度又是用户可拖的（280..55vw）。实测容器宽度与
// 面板当前宽度一起交给 `chatSidePanelPlacement`：扣掉面板后仍有 ≥560px 才并排，
// 否则聊天列保住整宽、面板改覆盖式抽屉。
import { computed, nextTick, onMounted, onUnmounted, ref, type Ref } from 'vue'
import type { ShellDockMode } from '@/composables/shell/shellLayout'
import {
  chatSidePanelPlacement,
  chatSidePanelReserve,
} from '@/composables/chat/chatColumnLayout'
import { bindingToAriaKeyshortcuts } from '@/composables/shell/shellShortcuts'
import { shellDockPlan } from '@/composables/shell/shellLayout'
import { formatBinding } from '@/utils/keychord'
import { isMacPlatform } from '@/utils/browser'
import { useShortcutsStore } from '@/stores/shortcuts'
import { usePanelResize } from '@/composables/usePanelResize'

export interface ChatShellFrameDeps {
  /** 根节点 DOM ref：模板 `ref="chatRootRef"` 与容器宽度测量共用同一份。 */
  chatRootRef: Ref<HTMLElement | null>
  shellViewportWidth: Readonly<Ref<number>>
  shellViewportHeight: Readonly<Ref<number>>
  dockTopbarHeight: Readonly<Ref<number>>
  rightSidebarOpen: Readonly<Ref<boolean>>
  /** 底栏模式只在调用时读取，避免把 store 的响应式对象整份传进本单元。 */
  dockMode: () => ShellDockMode
  /** 可直接绑到 `:style` 的根字号（例如 `'14px'`）。 */
  chatFontPx: Readonly<Ref<string>>
  /** 视口尺寸同步（挂载时与 resize 时各跑一次）。 */
  syncShellViewport: () => void
  openBottomSheet: () => void
  closeBottomSheet: () => void
}

export function useChatShellFrame(deps: ChatShellFrameDeps) {
  const {
    chatRootRef,
    shellViewportWidth,
    shellViewportHeight,
    dockTopbarHeight,
    rightSidebarOpen,
    dockMode,
    chatFontPx,
    syncShellViewport,
    openBottomSheet,
    closeBottomSheet,
  } = deps

  const { width: rightPanelWidth, resizing: rightPanelResizing } = usePanelResize()
  const chatFrameWidth = ref(0)
  let chatFrameObserver: ResizeObserver | null = null

  function measureChatFrameWidth() {
    const root = chatRootRef.value
    const parent = root?.parentElement
    if (!root || !parent) return
    const style = getComputedStyle(parent)
    const inner = parent.clientWidth
      - (Number.parseFloat(style.paddingLeft) || 0)
      - (Number.parseFloat(style.paddingRight) || 0)
    chatFrameWidth.value = Math.max(0, inner)
  }

  const rightPanelPlacement = computed(() => chatSidePanelPlacement(
    chatFrameWidth.value,
    rightPanelWidth.value,
  ))
  const rightPanelReserve = computed(() => (
    rightSidebarOpen.value
      ? chatSidePanelReserve(chatFrameWidth.value, rightPanelWidth.value)
      : 0
  ))

  const chatDockPlan = computed(() => shellDockPlan({
    containerWidth: shellViewportWidth.value,
    containerHeight: shellViewportHeight.value,
    topbarHeight: dockTopbarHeight.value,
    mode: dockMode(),
  }))
  const chatDockHeight = computed(() => chatDockPlan.value.height)

  /* 上拉面板的快捷键提示/ARIA 跟随用户改键，不写死 Ctrl+Shift+J。
     打开/关闭都只改 store；焦点归还统一回到底栏可见入口（若入口不存在，
     例如路由切换中，则保持当前焦点不动）。 */
  const shortcutsStore = useShortcutsStore()
  const shellMac = isMacPlatform()
  const bottomSheetBinding = computed(() => shortcutsStore.effectiveBinding('toggle-bottom-panel'))
  const bottomSheetShortcutHint = computed(() => formatBinding(bottomSheetBinding.value, shellMac))
  const bottomSheetAriaShortcut = computed(() => bindingToAriaKeyshortcuts(bottomSheetBinding.value, shellMac))

  function openBottomSheetFromDock() {
    openBottomSheet()
  }

  function closeBottomSheetFromSheet() {
    closeBottomSheet()
    // 两级延后：nextTick 让 v-if 移除与 inert 解除完成，setTimeout(0) 再避开
    // 浏览器对“被移除的关闭按钮”做的默认 focus 重置。
    void nextTick(() => {
      window.setTimeout(() => {
        document.querySelector<HTMLElement>('[data-testid="dock-pullup"]')?.focus()
      }, 0)
    })
  }
  const chatRootStyle = computed(() => ({
    fontSize: chatFontPx.value,
    '--right-panel-w': `${rightPanelReserve.value}px`,
    // 悬浮输入框是 absolute bottom:0；有底栏时把它抬起，避免盖住停靠区头部。
    '--chat-dock-h': `${chatDockHeight.value}px`,
  }) as Record<string, string>)

  onMounted(() => {
    measureChatFrameWidth()
    syncShellViewport()
    window.addEventListener('resize', syncShellViewport)
    if (typeof ResizeObserver === 'undefined') return
    const parent = chatRootRef.value?.parentElement
    if (!parent) return
    chatFrameObserver = new ResizeObserver(measureChatFrameWidth)
    chatFrameObserver.observe(parent)
  })
  onUnmounted(() => {
    chatFrameObserver?.disconnect()
    chatFrameObserver = null
    window.removeEventListener('resize', syncShellViewport)
  })

  return {
    rightPanelResizing,
    rightPanelPlacement,
    chatDockHeight,
    chatRootStyle,
    bottomSheetShortcutHint,
    bottomSheetAriaShortcut,
    openBottomSheetFromDock,
    closeBottomSheetFromSheet,
  }
}
