<template>
  <!--
    MallowPetWindow.vue — Mallow 桌宠窗口。
    娃娃本体是 DollCompanion.vue（已在桥上的原创 Mallow，纯 SVG/CSS），
    本文件只做窗口外壳：显隐、拖拽、换装菜单、点击开聊天、勿扰。
    不重画娃娃，不复制任何竞品桌宠形象、文案与代码。

    Mallow 升级（2026-11-30，第 4 路：桌宠与聊天页集成）：
    - 点娃娃 = 真实摸摸头：切 petted 1.5 秒后回落，同时养成 recordPat()。
    - 拖动时娃娃轻微 squash，松开回弹；拖出一段距离后的那次 click 不算摸头。
    - 打开时按真实本地时钟：早上 6–10 点 greeting 2 秒；深夜 23–5 点 dozing
      + 一句克制提醒（本次打开只显示一次，可点“知道了”关掉）。
    - 养成接线：打开时 recordVisit()；真实 agent-done 事件到时 recordTaskDone()；
      当前解锁的最新一件装扮传给 DollCompanion 的 outfit；角落放 MallowGrowthBadge。
    - 新表达态只由真实事件触发，绝不凭空摆拍。

    两种定位模式（由运行环境决定，不由用户选）：
    - native（Tauri 内，window.__TAURI__ 存在）：根节点铺满整个原生窗口，
      拖拽走原生 startDragging()，窗口位置由壳管；
    - floating（浏览器预览 / 测试，jsdom）：根节点 position:fixed，
      按 useMallowPet 的 JS 拖拽数学移动，位置可测。
  -->
  <div
    v-if="pet.visible.value"
    class="pet-window"
    :class="{
      'pet-window--native': isNative,
      'pet-window--dnd': pet.dnd.value,
      'pet-window--dragging': pet.dragging.value,
      'pet-window--petted': pet.dollState.value === 'petted',
    }"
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
      :aria-label="pet.statusText.value + t('mallowPetWindow.x64')"
      @click="onDollClick"
      @keydown.enter="onDollClick"
      @keydown.space.prevent="onDollClick"
      @mousedown="onDragStart"
    >
      <DollCompanion
        data-testid="mallow-pet-doll"
        :state="pet.dollState.value"
        :mode="pet.mode.value"
        :outfit="currentOutfit"
        :size="120"
      />
    </div>

    <p class="pet-status" data-testid="mallow-pet-status" aria-live="polite">
      {{ pet.statusText.value }}
    </p>
    <p v-if="pet.dollState.value === 'error'" class="pet-hint" data-testid="mallow-pet-error-hint">
      {{ t('mallowPetWindow.x65') }}
    </p>
    <p v-if="pet.dollState.value === 'done'" class="pet-hint" data-testid="mallow-pet-done-hint">
      {{ t('workbench.goal.status.completed') }}
    </p>
    <p v-if="restReminderVisible" class="pet-rest-reminder" data-testid="mallow-pet-rest-reminder">
      {{ MALLOW_PET_LATE_NIGHT_REMINDER }}
      <button type="button" data-testid="mallow-pet-rest-reminder-dismiss" @click="dismissRestReminder">
        {{ t('mallowPetWindow.x72') }}
      </button>
    </p>
    <p v-if="restReminderVisible" class="pet-rest-reminder" data-testid="mallow-pet-rest-reminder">
      {{ MALLOW_PET_LATE_NIGHT_REMINDER }}
      <button type="button" data-testid="mallow-pet-rest-reminder-dismiss" @click="dismissRestReminder">
        {{ t('mallowPetWindow.restReminderAck') }}
      </button>
    </p>

    <div class="pet-growth" data-testid="mallow-pet-growth">
      <MallowGrowthBadge :stage="growthStage" :progress="growthProgress" />
    </div>

    <div class="pet-growth" data-testid="mallow-pet-growth">
      <MallowGrowthBadge :stage="growthStage" :progress="growthProgress" />
    </div>

    <div v-if="menuOpen" class="pet-menu" data-testid="mallow-pet-menu" role="menu">
      <button type="button" data-testid="mallow-pet-menu-open-chat" role="menuitem" @click="onOpenChat">
        {{ t('mallowPetWindow.x66') }}
      </button>
      <div class="pet-menu-label" aria-hidden="true">{{ t('mallowPetWindow.x67') }}</div>
      <button
        v-for="m in modeOptions"
        :key="m.id"
        type="button"
        :data-testid="`mallow-pet-menu-mode-${m.id}`"
        role="menuitemradio"
        :aria-checked="pet.mode.value === m.id"
        @click="onModePick(m.id)"
      >
        {{ m.label }} {{ pet.mode.value === m.id ? ' ✓' : '' }}
      </button>
      <button type="button" data-testid="mallow-pet-menu-dnd" role="menuitemcheckbox" :aria-checked="pet.dnd.value" @click="onDndToggle">
        {{ pet.dnd.value ? t('mallowPetWindow.x68') : t('mallowPetWindow.x69') }}
      </button>
      <button
        v-if="pet.dollState.value === 'error'"
        type="button"
        data-testid="mallow-pet-menu-clear-error"
        role="menuitem"
        @click="onClearError"
      >
        {{ t('mallowPetWindow.x70') }}
      </button>
      <button type="button" data-testid="mallow-pet-menu-hide" role="menuitem" @click="onHide">
        {{ t('mallowPetWindow.x71') }}
      </button>
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, unref, watch } from 'vue'
import type { CSSProperties } from 'vue'
import DollCompanion from './DollCompanion.vue'
import type { MallowOutfit } from './DollCompanion.vue'
import MallowGrowthBadge from './MallowGrowthBadge.vue'
import { useMallowPet } from '../../composables/useMallowPet'
import type { MallowPetAgentEvent, PetPosition } from '../../composables/useMallowPet'
import { MALLOW_PET_LATE_NIGHT_REMINDER } from '../../composables/useMallowPet'
import { useMallowGrowth } from '../../composables/useMallowGrowth'
import type { MallowGrowthStage } from '../../composables/useMallowGrowth'
import type { ModeId } from './tokens'
import { useI18n } from 'vue-i18n'

const { t } = useI18n()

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

/* ---------- 养成接线（第 3 路 useMallowGrowth） ---------- */

const growth = useMallowGrowth()
// stage / progress 在第 3 路里是 ComputedRef；unref 后再取，保证
// 无论第 3 路返回 ref 还是普通值，这里拿到的都是裸值。
const growthStage = computed<MallowGrowthStage>(() => unref(growth.stage))
const growthProgress = computed<number>(() => unref(growth.progress))

/** 当前解锁的最新一件装扮：取成长记录已解锁列表的最后一件
 *  （第 3 路按 MALLOW_GROWTH_OUTFITS 的固定顺序输出，最后一件即最高阶）；
 *  一件都没解锁时不传 outfit，娃娃保持默认装扮。 */
const currentOutfit = computed<MallowOutfit | undefined>(() => {
  const unlocked = unref(growth.state).unlockedOutfits
  if (Array.isArray(unlocked) && unlocked.length > 0) {
    return unlocked[unlocked.length - 1]
  }
  return undefined
})

/** 深夜提醒只在本次打开显示一次：用户点“知道了”后本轮不再出现。 */
const restReminderDismissed = ref(false)
const restReminderVisible = computed(
  () => pet.dollState.value === 'dozing' && !restReminderDismissed.value,
)

function dismissRestReminder(): void {
  restReminderDismissed.value = true
}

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

/** 宿主喂入真实事件 → 只经 useMallowPet.applyAgentEvent 映射。
 *  真实 agent-done 到达时养成记一次任务完成；其余事件不记，
 *  绝不凭空造完成事件。 */
function feedAgentEvent(event: MallowPetAgentEvent | null | undefined): void {
  const outcome = pet.applyAgentEvent(event)
  if (outcome.applied && outcome.state === 'done') growth.recordTaskDone()
}

watch(
  () => props.agentEvent,
  (event) => {
    feedAgentEvent(event)
  },
)

onMounted(() => {
  feedAgentEvent(props.agentEvent)
  // 打开即一次真实访问（养成按自然日计，同日重复打开不重复计）。
  growth.recordVisit()
  // 按真实本地时钟：早上打招呼 / 深夜提醒，二者时段不重叠；
  // 勿扰时两者都静默（useMallowPet 内已判）。
  const hour = new Date().getHours()
  if (!pet.greetIfMorning(hour)) pet.restIfLateNight(hour)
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
  // 拖出一段距离后的那次 click 不是点娃娃：不摸头、不开聊天。
  if (suppressNextClick) {
    suppressNextClick = false
    return
  }
  // 真实点击 = 摸摸头：petted 1.5 秒后回落，养成记一次摸摸；
  // 勿扰时 pat() 返回 false，不记。随后仍按原行为打开聊天。
  if (pet.pat()) growth.recordPat()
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

/** 拖动起点（JS 兜底路径）：拖出超过 4px 即视为一次拖动，
 *  松开后紧跟的那次 click 不算点娃娃。原生路径由壳拖拽，量不到位移，不处理。 */
let dragStartPos: PetPosition | null = null
let suppressNextClick = false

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
  dragStartPos = { ...pet.position.value }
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
  const end = pet.endDrag()
  if (
    dragStartPos &&
    (Math.abs(end.x - dragStartPos.x) > 4 || Math.abs(end.y - dragStartPos.y) > 4)
  ) {
    suppressNextClick = true
  }
  dragStartPos = null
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
  z-index: var(--layer-pet);
}

.pet-window--native {
  position: absolute;
  inset: 0;
  width: 100%;
  height: 100%;
}

.pet-drag {
  cursor: grab;
  border-radius: var(--radius-md);
  outline: none;
  /* 拖动 squash 与摸头 squash 都走这个过渡，松开即回弹。 */
  transition: transform var(--dur-fast) var(--ease-standard);
}

.pet-drag:active {
  cursor: grabbing;
}

/* 拖动中：娃娃轻微 squash（横向微张、纵向微压），松开回弹。 */
.pet-window--dragging .pet-drag {
  transform: scale(0.96, 0.9);
}

/* 摸摸头：娃娃轻微 squash（眯眼笑由 DollCompanion 的 petted 态画）。 */
.pet-window--petted .pet-drag {
  transform: scale(1.03, 0.94);
}

.pet-drag:focus-visible {
  outline: 2px solid var(--pet-outline);
  outline-offset: 2px;
}

.pet-status {
  margin: 2px 0 0;
  font-size: 12px;
  line-height: 1.4;
  color: var(--pet-ink);
  background: var(--mw-bubble);
  border: 1px solid var(--pet-hairline-6);
  border-radius: 999px;
  padding: 2px 10px;
  white-space: nowrap;
}

.pet-hint {
  margin: 4px 0 0;
  font-size: 11px;
  line-height: 1.4;
  color: var(--mw-text-soft);
  text-align: center;
}

/* 深夜提醒：克制的一行小字 + “知道了”，本次打开只显示一次。 */
.pet-rest-reminder {
  margin: 4px 0 0;
  font-size: 11px;
  line-height: 1.4;
  color: var(--mw-text-soft);
  text-align: center;
  background: var(--mw-bubble);
  border: 1px solid var(--pet-hairline-6);
  border-radius: 999px;
  padding: 2px 6px 2px 10px;
  white-space: nowrap;
}

.pet-rest-reminder button {
  font-size: 11px;
  line-height: 1.4;
  color: var(--pet-ink);
  background: transparent;
  border: 0;
  border-radius: 999px;
  padding: 1px 6px;
  cursor: pointer;
}

.pet-rest-reminder button:hover,
.pet-rest-reminder button:focus-visible {
  background: var(--pet-white-80);
  outline: none;
}

/* 成长徽章：角落小小一枚，不打扰；纯展示，不拦截点击之外的交互。 */
.pet-growth {
  position: absolute;
  right: 4px;
  bottom: 4px;
  opacity: 0.92;
  transform: scale(0.92);
  transform-origin: bottom right;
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
  background: var(--mw-paper);
  border: 1px solid var(--pet-hairline-10);
  border-radius: var(--radius-md);
  box-shadow: 0 8px 24px var(--pet-shade-18);
  z-index: var(--layer-pet-menu);
}

.pet-menu button {
  text-align: left;
  font-size: 13px;
  line-height: 1.5;
  color: var(--pet-ink);
  background: transparent;
  border: 0;
  border-radius: var(--radius-sm);
  padding: 6px 8px;
  cursor: pointer;
}

.pet-menu button:hover,
.pet-menu button:focus-visible {
  background: var(--mw-bubble-soft);
  outline: none;
}

.pet-menu-label {
  font-size: 11px;
  color: var(--mw-text-mute);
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
