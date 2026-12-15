import { onBeforeUnmount, onMounted, ref } from 'vue'

// 「设置 → 宠物 → 顶栏状态头像」开关。
//
// 背景（瓣光 P0）：外壳撤掉 DesktopPet 后，`pet.desktopEnabled` 这个键一度空转。
// 这里让它重新有意义，但**只**控制外壳的次要状态位（顶栏那枚 still 头像），
// 侧栏主状态视频是核心视觉，任何开关都不该把它关掉。
//
// 键名沿用旧值而不是新建一个：老安装里关过桌宠的用户，顶栏头像保持关闭，
// 语义连续（「我不要外壳上多出一个小东西」）。设置面板写的是同一个键。
export const TOPBAR_AVATAR_PREF_KEY = 'pet.desktopEnabled'

/** 缺省开启：只有显式关过（'false'）才算关，与旧桌宠判据一致。 */
export function readTopbarAvatarPref(): boolean {
  return localStorage.getItem(TOPBAR_AVATAR_PREF_KEY) !== 'false'
}

export function useTopbarAvatarPref() {
  const visible = ref(readTopbarAvatarPref())
  function onStorage(event: StorageEvent) {
    if (event.key === TOPBAR_AVATAR_PREF_KEY) visible.value = readTopbarAvatarPref()
  }
  onMounted(() => window.addEventListener('storage', onStorage))
  onBeforeUnmount(() => window.removeEventListener('storage', onStorage))
  return { visible }
}
