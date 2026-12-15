<template>
  <!--
    MallowPetView.vue — Mallow 桌宠窗口宿主（路由 /mallow-pet）。
    全屏只挂 MallowPetWindow：无导航、无主窗口外壳（App.vue 的无壳路由名单里有 mallow-pet）。
    娃娃的事件由本宿主翻译成 Tauri 命令：
    - open-chat → mallow_pet_open_chat（显示并聚焦主窗口）
    - hide → mallow_pet_hide（关原生窗口；娃娃自身的 visible 偏好已由组件写好）
    - dnd-change 由 useMallowPet 内部持久化，宿主无需再写。
      （桌宠不再有 mode-change：状态视频没有 mode 变体，换装菜单项已随之移除。）
    Agent 状态：桌宠窗口是独立 webview，主窗口的事件流到不了它，所以这里自己订阅网关的
    真实会话 / 任务事件，经 useMallowPetAgentFeed 翻译后喂给 MallowPetWindow 的 agentEvent。
    原生窗口的显隐与 Vue 的 visible 是两层状态：托盘 show 只管窗口，
    娃娃的 Vue 显隐不会自己回来。窗口重新可见时（托盘恢复 / 再次 show），
    在 visibilitychange 里调子组件暴露的 restorePet() 把娃娃同步回来，
    否则会留下一个空窗口。
  -->
  <div class="mallow-pet-view">
    <MallowPetWindow
      ref="petWindowRef"
      :agent-event="agentEvent"
      @open-chat="onOpenChat"
      @hide="onHide"
    />
  </div>
</template>

<script setup lang="ts">
import { onMounted, onUnmounted, ref } from 'vue'
import MallowPetWindow from '@/components/marguerite/MallowPetWindow.vue'
import { getTauriInvoke } from '@/utils/tauriBridge'
import { useRpcStore } from '@/stores/rpc'
import { useMallowPetAgentFeed } from '@/composables/useMallowPetAgentFeed'

const petWindowRef = ref<InstanceType<typeof MallowPetWindow> | null>(null)

/** 桌宠窗口与主窗口共用同一个网关连接（main.ts 里 rpcStore.init() 已自动握手）。 */
const rpcStore = useRpcStore()
const feed = useMallowPetAgentFeed({
  on: (event, handler) => rpcStore.on(event, handler),
})
const agentEvent = feed.event
let unsubscribe: (() => void) | null = null

/** 调一条 Mallow 命令；不在桌面壳里（浏览器预览）时静默跳过。 */
async function invokeMallow(command: 'mallow_pet_hide' | 'mallow_pet_open_chat'): Promise<void> {
  const invoke = getTauriInvoke()
  if (!invoke) return
  try {
    await invoke(command)
  } catch {
    /* 失败不打扰用户：娃娃自身的 Vue 状态已由组件更新，窗口级调用失败只留日志 */
  }
}

function onOpenChat(): void {
  void invokeMallow('mallow_pet_open_chat')
}

function onHide(): void {
  void invokeMallow('mallow_pet_hide')
}

function onVisibilityChange(): void {
  if (document.visibilityState !== 'visible') return
  petWindowRef.value?.restorePet()
}

/**
 * 悬浮窗是独立 webview，主窗口的 AppContextMenu 不在这里，浏览器原生右键菜单
 * 会直接漏出来。娃娃根节点的 @contextmenu.prevent 只覆盖娃娃本体，空白区仍需
 * 窗口级兜底（与已退役的 PetOverlayView 同一契约，守卫见 AppContextMenu.suppression.test.ts）。
 */
function suppressNativeContextMenu(ev: Event): void {
  ev.preventDefault()
}

onMounted(() => {
  document.addEventListener('visibilitychange', onVisibilityChange)
  window.addEventListener('contextmenu', suppressNativeContextMenu)
  unsubscribe = feed.subscribe()
})

onUnmounted(() => {
  document.removeEventListener('visibilitychange', onVisibilityChange)
  window.removeEventListener('contextmenu', suppressNativeContextMenu)
  unsubscribe?.()
  unsubscribe = null
})
</script>

<style scoped>
.mallow-pet-view {
  width: 100%;
  height: 100%;
  background: transparent;
}
</style>
