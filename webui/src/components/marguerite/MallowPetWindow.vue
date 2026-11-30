<template>
  <!--
    MallowPetWindow.vue — Mallow 桌宠窗口。
    娃娃本体是 DollCompanion.vue（已在桥上的原创 Mallow，纯 SVG/CSS），
    本文件只做窗口外壳：显隐、拖拽、换装菜单、点击开聊天、勿扰。
    不重画娃娃，不复制任何竞品桌宠形象、文案与代码。

    两种定位模式（由运行环境决定，不由用户选）：
    - native（Tauri 内，window.__TAURI__ 存在）：根节点铺满整个原生窗口，
      拖拽走原生 startDragging()，窗口位置由壳管；
    - floating（浏览器预览 / 测试，jsdom）：根节点 position:fixed，
      按 useMallowPet 的 JS 拖拽数学移动，位置可测。
  -->
  <div
    v-if="pet.visible.value"
    class="pet-window"
    :class="{ 'pet-window--native': isNative, 'pet-window--dnd': pet.dnd.value }"
    :data-testid="'mallow-pet-window'"
    :data-state="pet.dollState.value"
    :data-mode="pet.mode.value"
    :data-dnd="pet.dnd.value ? 'true' : 'false'"
    :style="windowStyle"
    @contextmenu.prevent="openMenu"
  >
    <div
      class="pet-drag"
      data-testid="mallow-pet-drag"
      role="button"
      tabindex="0"
      :aria-label="pet.statusText.value + '。单击打开聊天，右键打开菜单。'"
      @click="onDollClick"
      @keydown.enter="onDollClick"
      @keydown.space.prevent="onDollClick"
      @mousedown="onDragStart"
    >
      <DollCompanion
        data-testid="mallow-pet-doll"
        :state="pet.dollState.value"
        :mode="pet.mode.value"
        :size="120"
      />
    </div>

    <p class="pet-status" data-testid="mallow-pet-status" aria-live="polite">
      {{ pet.statusText.value }}
    </p>
    <p v-if="pet.dollState.value === 'error'" class="pet-hint" data-testid="mallow-pet-error-hint">
      出错了，点我打开聊天看看
    </p>
    <p v-if="pet.dollState.value === 'done'" class="pet-hint" data-testid="mallow-pet-done-hint">
      已完成
    </p>

    <div v-if="menuOpen" class="pet-menu" data-testid="mallow-pet-menu" role="menu">
      <button type="button" data-testid="mallow-pet-menu-open-chat" role="menuitem" @click="onOpenChat">
        打开聊天
      </button>
      <div class="pet-menu-label" aria-hidden="true">换装（跟随模式）</div>
      <button
        v-for="m in modeOptions"
        :key="m.id"
        type="button"
        :data-testid="`mallow-pet-menu-mode-${m.id}`"
        role="menuitemradio"
        :aria-checked="pet.mode.value === m.id"
        @click="onModePick(m.id)"
      >
        {{ m.label }}{{ pet.mode.value === m.id ? ' ✓' : '' }}
      </button>
      <button type="button" data-testid="mallow-pet-menu-dnd" role="menuitemcheckbox" :aria-checked="pet.dnd.value" @click="onDndToggle">
        {{ pet.dnd.value ? '勿扰模式：开（点我关闭）' : '勿扰模式：关（点我开启）' }}
      </button>
      <button
        v-if="pet.dollState.value === 'error'"
        type="button"
        data-testid="mallow-pet-menu-clear-error"
        role="menuitem"
        @click="onClearError"
      >
        知道了，清除出错状态
      </button>
      <button type="button" data-testid="mallow-pet-menu-hide" role="menuitem" @click="onHide">
        隐藏 Mallow
      </button>
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, watch } from 'vue'
import type { CSSProperties } from 'vue'
import DollCompanion from './DollCompanion.vue'
import { useMallowPet } from '../../composables/useMallowPet'
import type { MallowPetAgentEvent } from '../../composables/useMallowPet'
import type { ModeId } from './tokens'

export interface MallowPetWindowProps {
  /** 宿主当前模式；不传时桌宠用自己记住的偏好模式。 */
  mode?: ModeId
  /** 宿主喂入的真实 Agent 事件；null 表示无事件。 */
  agentEvent?: MallowPetAgentEvent | null
}

const props = withDefaults(defineProps<MallowPetWindowProps>(), {
  mode: undefined,
  agentEvent: null,
})

const emit = defineEmits<{
  /** 用户单击娃娃：宿主应打开 / 聚焦主窗口聊天页。 */
  'open-chat': []
  /** 用户在菜单里选了隐藏：宿主应调 mallow_pet_hide 关原生窗口。 */
  hide: []
  /** 用户在菜单里换了模式（换装）。 */
  'mode-change': [mode: ModeId]
  /** 勿扰开关变化。 */
  'dnd-change': [dnd: boolean]
  /** 桌宠恢复显示（宿主调 restorePet 后）。 */
  restore: []
}>()

const pet = useMallowPet({ mode: props.mode })
const menuOpen = ref(false)

const modeOptions: Array<{ id: ModeId; label: string }> = [
  { id: 'video', label: '视频模式（琥珀贝雷帽）' },
  { id: 'coding', label: '编程模式（薄荷耳机）' },
  { id: 'office', label: '办公模式（墨蓝领结）' },
  { id: 'home', label: '主页（雏菊发夹）' },
]

/** 是否跑在 Tauri 原生窗口里：只看 window.__TAURI__ 是否存在，
 *  不 import @tauri-apps/api（harness 与浏览器预览里没有它）。 */
function hasTauri(): boolean {
  try {
    return typeof window !== 'undefined' && (window as unknown as { __TAURI__?: unknown }).__TAURI__ !== undefined
  } catch {
    return false
  }
}

const isNative = computed(() => hasTauri())

/** floating 模式下根节点按拖拽位置定位；native 模式下铺满窗口。 */
const windowStyle = computed<CSSProperties>(() => {
  if (isNative.value) return {}
  return {
    left: `${pet.position.value.x}px`,
    top: `${pet.position.value.y}px`,
  } as CSSProperties
})

/** 宿主 prop 模式变化 → 跟随换装（宿主是模式的事实来源）。 */
watch(
  () => props.mode,
  (next) => {
    if (next !== undefined) pet.setMode(next)
  },
)

/** 宿主喂入真实事件 → 只经 useMallowPet.applyAgentEvent 映射。 */
watch(
  () => props.agentEvent,
  (event) => {
    pet.applyAgentEvent(event)
  },
)

onMounted(() => {
  pet.applyAgentEvent(props.agentEvent)
  if (typeof window !== 'undefined') {
    window.addEventListener('keydown', onKeyDown)
  }
})

onUnmounted(() => {
  removeDragListeners()
  if (typeof window !== 'undefined') {
    window.removeEventListener('keydown', onKeyDown)
  }
  pet.dispose()
})

function onKeyDown(e: KeyboardEvent): void {
  if (e.key === 'Escape' && menuOpen.value) menuOpen.value = false
}

function onDollClick(): void {
  if (menuOpen.value) {
    menuOpen.value = false
    return
  }
  emit('open-chat')
}

function openMenu(): void {
  menuOpen.value = true
}

function onOpenChat(): void {
  menuOpen.value = false
  emit('open-chat')
}

function onModePick(next: ModeId): void {
  menuOpen.value = false
  if (pet.setMode(next)) emit('mode-change', next)
}

function onDndToggle(): void {
  pet.setDnd(!pet.dnd.value)
  emit('dnd-change', pet.dnd.value)
}

function onClearError(): void {
  menuOpen.value = false
  pet.clearError()
}

function onHide(): void {
  menuOpen.value = false
  pet.hidePet()
  emit('hide')
}

function restorePet(): void {
  pet.restorePet()
  emit('restore')
}

/* ---------- 拖拽 ---------- */

/** 原生拖拽：Tauri v2 的 startDragging。成功返回 true，失败 / 不存在返回 false。 */
function tryNativeDrag(): boolean {
  try {
    const tauri = (window as unknown as { __TAURI__?: { window?: { getCurrentWindow?: () => { startDragging?: () => Promise<void> } } } }).__TAURI__
    const startDragging = tauri?.window?.getCurrentWindow?.()?.startDragging
    if (typeof startDragging !== 'function') return false
    // startDragging 是异步的：调用即开始原生拖拽，失败只静默吞掉（JS 兜底接手）。
    void (startDragging() as Promise<void>).catch(() => undefined)
    return true
  } catch {
    return false
  }
}

function onDragStart(e: MouseEvent): void {
  if (e.button !== 0) return
  // 原生窗口里优先走壳的拖拽（窗口跟着鼠标走）；失败才退回 JS 兜底。
  if (isNative.value && tryNativeDrag()) return
  if (!pet.beginDrag(e.clientX, e.clientY)) return
  if (typeof window !== 'undefined') {
    window.addEventListener('mousemove', onDragMove)
    window.addEventListener('mouseup', onDragEnd)
  }
}

function onDragMove(e: MouseEvent): void {
  pet.updateDrag(e.clientX, e.clientY)
}

function onDragEnd(): void {
  removeDragListeners()
  pet.endDrag()
}

function removeDragListeners(): void {
  if (typeof window !== 'undefined') {
    window.removeEventListener('mousemove', onDragMove)
    window.removeEventListener('mouseup', onDragEnd)
  }
}

defineExpose({
  /** 宿主（托盘 / 主窗口）恢复桌宠时调：只改 Vue 显隐，原生窗口显隐另由 mallow_pet_show 管。 */
  restorePet,
  /** 便于宿主直接喂真实事件（不走 prop 时）。 */
  applyAgentEvent: pet.applyAgentEvent,
  pet,
})
</script>

<style scoped>
.pet-window {
  position: fixed;
  width: 168px;
  min-height: 208px;
  box-sizing: border-box;
  display: flex;
  flex-direction: column;
  align-items: center;
  padding: 8px 6px 10px;
  background: transparent;
  user-select: none;
  z-index: 9999;
}

.pet-window--native {
  position: absolute;
  inset: 0;
  width: 100%;
  height: 100%;
}

.pet-drag {
  cursor: grab;
  border-radius: 12px;
  outline: none;
}

.pet-drag:active {
  cursor: grabbing;
}

.pet-drag:focus-visible {
  outline: 2px solid rgba(61, 44, 46, 0.5);
  outline-offset: 2px;
}

.pet-status {
  margin: 2px 0 0;
  font-size: 12px;
  line-height: 1.4;
  color: #3d2c2e;
  background: rgba(253, 227, 234, 0.92);
  border: 1px solid rgba(0, 0, 0, 0.06);
  border-radius: 999px;
  padding: 2px 10px;
  white-space: nowrap;
}

.pet-hint {
  margin: 4px 0 0;
  font-size: 11px;
  line-height: 1.4;
  color: #6b565a;
  text-align: center;
}

.pet-menu {
  position: absolute;
  top: 8px;
  left: calc(100% + 6px);
  min-width: 188px;
  display: flex;
  flex-direction: column;
  gap: 2px;
  padding: 6px;
  background: #fffdf8;
  border: 1px solid rgba(0, 0, 0, 0.1);
  border-radius: 12px;
  box-shadow: 0 8px 24px rgba(0, 0, 0, 0.18);
  z-index: 10000;
}

.pet-menu button {
  text-align: left;
  font-size: 13px;
  line-height: 1.5;
  color: #3d2c2e;
  background: transparent;
  border: 0;
  border-radius: 8px;
  padding: 6px 8px;
  cursor: pointer;
}

.pet-menu button:hover,
.pet-menu button:focus-visible {
  background: rgba(253, 227, 234, 0.9);
  outline: none;
}

.pet-menu-label {
  font-size: 11px;
  color: #8a7579;
  padding: 6px 8px 2px;
}

/* 勿扰：娃娃静止（DollCompanion 内部动画全部停掉），只剩状态文字。 */
.pet-window--dnd :deep(.doll *),
.pet-window--dnd :deep(.doll *::before),
.pet-window--dnd :deep(.doll *::after) {
  animation: none !important;
  transition: none !important;
}

@media (prefers-reduced-motion: reduce) {
  .pet-window *,
  .pet-window *::before,
  .pet-window *::after {
    animation: none !important;
    transition: none !important;
  }
}
</style>
