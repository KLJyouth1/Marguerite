<template>
  <!--
    MallowPetView.vue — Mallow 桌宠窗口宿主（路由 /mallow-pet）。
    全屏只挂 MallowPetWindow：无导航、无主窗口外壳（App.vue 的无壳路由名单里有 mallow-pet）。
    娃娃的事件由本宿主翻译成 Tauri 命令：
    - open-chat → mallow_pet_open_chat（显示并聚焦主窗口）
    - hide → mallow_pet_hide（关原生窗口；娃娃自身的 visible 偏好已由组件写好）
    - mode-change / dnd-change 由 useMallowPet 内部持久化，宿主无需再写。
    原生窗口的显隐与 Vue 的 visible 是两层状态：托盘 show 只管窗口，
    娃娃的 Vue 显隐不会自己回来。窗口重新可见时（托盘恢复 / 再次 show），
    在 visibilitychange 里调子组件暴露的 restorePet() 把娃娃同步回来，
    否则会留下一个空窗口。
  -->
  <div class="mallow-pet-view">
    <MallowPetWindow ref="petWindowRef" @open-chat="onOpenChat" @hide="onHide" />
  </div>
</template>

<script setup lang="ts">
import { onMounted, onUnmounted, ref } from 'vue'
import MallowPetWindow from '@/components/marguerite/MallowPetWindow.vue'
import { getTauriInvoke } from '@/utils/tauriBridge'

const petWindowRef = ref<InstanceType<typeof MallowPetWindow> | null>(null)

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

onMounted(() => {
  document.addEventListener('visibilitychange', onVisibilityChange)
})

onUnmounted(() => {
  document.removeEventListener('visibilitychange', onVisibilityChange)
})
</script>

<style scoped>
.mallow-pet-view {
  width: 100%;
  height: 100%;
  background: transparent;
}
</style>
