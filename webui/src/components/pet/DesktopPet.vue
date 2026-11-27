<template>
  <Teleport to="body">
    <div
      v-if="enabled"
      ref="petEl"
      class="desktop-pet"
      :class="[
        `is-${behavior}`,
        `mood-${mood}`,
        {
          'is-dragging': dragging,
          'is-petted': petted,
          'is-image': skin.kind === 'image',
          'is-flipped': flipped,
          'is-occluded': overlayOpen,
          'is-parked': parked,
          'is-dodging': dodging,
          'is-dock-blocked': dockBlocked,
        },
      ]"
      :style="petStyle"
      role="img"
      :aria-label="label"
      :aria-hidden="overlayOpen || parked ? 'true' : undefined"
      @pointerdown="onPointerDown"
      @pointerup="onPointerUp"
      @pointercancel="onPointerUp"
      @click="onClick"
      @dblclick="petBounce"
      @contextmenu.prevent="onContextMenu"
    >
      <!-- 情绪气泡 -->
      <div class="pet-bubble" v-if="bubble">{{ bubble }}</div>
      <!-- PSI 意识气泡（连接感高时自动浮现） -->
      <div class="pet-bubble pet-bubble--psi" v-if="psiBubble">{{ psiBubble }}</div>

      <!-- PSI 八维情绪面板（点击徽标展开，只读展示真实引擎状态） -->
      <div v-if="showPsi" class="psi-panel" @pointerdown.stop @click.stop>
        <div class="psi-panel__head">
          <span>PSI 意识引擎 · Viky</span>
          <span class="psi-panel__phi">Φ = {{ psiPhi.toFixed(3) }}</span>
        </div>
        <div class="psi-panel__phase">相位：{{ psi?.circadian ?? '—' }} · 主导情绪：{{ psi?.dominant_mood ?? '—' }}</div>
        <div class="psi-panel__bars">
          <div v-for="(emoji, name) in PSI_EMOJI" :key="name" class="psi-panel__bar-row">
            <span class="psi-panel__bar-label">{{ emoji }} {{ name }}</span>
            <div class="psi-panel__bar-track">
              <div class="psi-panel__bar-fill" :style="{ width: `${Math.round(psiEmotion(name) * 100)}%` }" />
            </div>
            <span class="psi-panel__bar-val">{{ Math.round(psiEmotion(name) * 100) }}%</span>
          </div>
        </div>
      </div>

      <!-- 编排脉冲：只由真实 `session.event.progress` 帧聚合；无信号整块不渲染 -->
      <button
        v-if="pulseChip"
        type="button"
        class="pet-pulse"
        :title="pulseChip"
        @pointerdown.stop
        @click.stop="toggleCapabilityCard"
      >{{ pulseChip }}</button>

      <!-- 能力卡：悬停 1.2s 或点击脉冲条展开；取不到的指标显示「—」 -->
      <PetCapabilityCard
        v-if="showCapabilityCard"
        :layout="cardLayout"
        :summary="pulseSummary"
        :offset-top="cardSideTop - pos.y"
        @close="closeCapabilityCard"
        @enter="onCardEnter"
        @leave="onCardLeave"
      />

      <!-- 粒子层 -->
      <div class="pet-particles">
        <span v-for="(p, i) in particles" :key="i" class="pet-particle" :style="p.style">{{ p.emoji }}</span>
      </div>

      <!-- 桌宠舞台（优先真三维；WebGL 不可用时回退 2.5D 矢量）。
           悬停 → 局部聚焦注视（视线/瞳孔幅度放大 + 头部视差）。 -->
      <div
        v-if="skin.kind === 'canvas' || skin.kind === 'model'"
        ref="petSceneEl"
        class="desktop-pet__3d"
        :class="{
          'is-3d': sceneReady && pet3d,
          'is-2d': sceneReady && !pet3d && !cssFallback,
          'is-css': sceneReady && cssFallback,
          'is-loading': !sceneReady,
          'is-focused': focused,
        }"
        @pointerenter="onStageEnter"
        @pointerleave="onStageLeave"
      ></div>
      <!-- 静态立绘（保留 image 类型兼容；当前皮肤列表已全 3D 化） -->
      <img
        v-else
        class="desktop-pet__img"
        :src="imageSrc"
        :alt="skin.name"
        draggable="false"
      />

      <!-- 互动菜单 -->
      <div v-if="menuOpen" class="pet-menu" @pointerdown.stop @click.stop>
        <button @click="feedPet">🍖 投喂</button>
        <button @click="triggerAction('dance')">💃 跳舞</button>
        <button @click="triggerAction('spin')">🌀 转圈</button>
        <button @click="triggerAction('excited')">✨ 开心</button>
        <button @click="triggerAction('sleep')">💤 睡觉</button>
        <button @click="triggerAction('walk')">🚶 散步</button>
        <button class="pet-menu__psi" @click="togglePsiPanel">🧠 PSI 状态</button>
        <button class="pet-menu__psi" @click="toggleCapabilityFromMenu">{{ capabilityMenuLabel }}</button>
      </div>
      <!-- 让位把手：只有 is-dodging 时出现；整只让出指针时，仅这一小块可抓 -->
      <button
        v-if="dodging"
        type="button"
        class="desktop-pet__handle"
        :aria-label="t('pet.menu.dragHint')"
        :title="t('pet.menu.dragHint')"
        @click.stop
      ></button>
    </div>
  </Teleport>
</template>

<script setup lang="ts">
import { computed, nextTick, onMounted, onUnmounted, ref, watch } from 'vue'
import { useRouter } from 'vue-router'
import { useI18n } from 'vue-i18n'
// 渲染器工厂：优先真三维（three 动态加载），不可用/失败才回退 2.5D 矢量
import { createPetRenderer, type PetRenderer } from './petRenderer'
import type { PetMood3D } from './petContract'
import { getCurrentSkin, PET_SKINS, type PetSkin } from './skins'
import { staticAssetUrl } from '@/utils/staticAsset'
// 数据驱动模型：猫/精灵全 3D 化 —— 按皮肤 id 取 Spec 热插拔渲染
import { getPetModelSpec, PET_INTERACTION } from './petSpec'
// 契约驱动：后端 mood → PetMood3D（单一来源，未知值收敛 normal，绝不绕过契约）
import { toPetMood3D } from './petContract'
// 交互纯函数：部位热区 / 轻点-拖拽判别 / 松手惯性（数学留在 petPose，渲染层无随机）
import {
  classifyGesture,
  regionFromPoint,
  stepInertia,
  type PetGesture,
  type PetHitRegion,
} from './petPose'
// V2.1 统一契约入口：usePetRpc（pet.status / pet.triggerAction 真实联动）
import { usePetRpc } from '@/rpc/petContract'
// v3 诚实渲染：运行时能力探测（无 WebGL → CSS 2.5D 降级，绝不假装 3D）
import { detectPetRuntime, renderTierOf, type PetRuntimeInfo } from './detectPetRuntime'
// 显示偏好唯一真源：移动端缺省关闭，设置里手动开启后以显式值为准
import { PET_ENABLED_KEY, readPetEnabled } from './petPreference'
// 让位判定：抽屉/弹窗/全屏层打开时隐藏；列表/KPI/表格/输入框上方不常驻
import {
  hasBlockingOverlay,
  petOccludesProtected,
  petOverlapsContent,
  petViolatesControlClearance,
  type RectLike,
} from './petOcclusion'
// 智慧中枢：RPC 事件 → 情绪/唤醒/经验（与既有行为机正交叠加）
import { getPetBrain } from './petBrain'
import { useRpcStore } from '@/stores/rpc'
import { useAppStore } from '@/stores/app'
// 编排脉冲（真实进度帧 → 跑/等/败计数）与能力卡（读不到就显示「—」）
import PetCapabilityCard from './PetCapabilityCard.vue'
import { choosePetCardLayout } from './petCardPlacement'
import {
  emptyPetPulse,
  prunePetPulse,
  pulseChipText,
  reducePetPulse,
  summarizePetPulse,
  type PetPulseState,
} from './petPulse'
// PSI 解包纯函数（含类型），便于单测守护；与 aris_brain `brain.status` 真实载荷对齐
import { unpackPsiBrain, type PsiSnapshot } from './petPsi'
// ── 运行时档位（WebGL/硬件信号仅决定特效预算；SVG 无 WebGL 也完整渲染）──
const runtime = ref<PetRuntimeInfo>(detectPetRuntime())

// ── Viky 数字生命体 · PSI 意识引擎接入 ──
// 桌宠作为 PSI 意识的「具身表现层」：轮询 brain.status 把八维情感实时映射到外观。
// 情绪主导 valence → 快乐/悲伤；arousal → 兴奋/困倦；certainty 低 → 困惑；
// 连接感 connection 高且空闲 → 主动打招呼。全程只读真实引擎状态，绝无模拟。
// PSI 快照类型与解包函数统一放在 ./petPsi（可被单测直接覆盖，防止字段解包回退旧 bug）。
const psi = ref<PsiSnapshot | null>(null)
const psiBubble = ref('')
const showPsi = ref(false)
let psiTimer: ReturnType<typeof setInterval> | null = null
let psiBubbleTimer: ReturnType<typeof setTimeout> | null = null
const PSI_EMOJI: Record<string, string> = {
  valence: '😊',
  arousal: '⚡',
  curiosity: '🔍',
  confidence: '💪',
  connection: '💞',
  growth: '🌱',
  certainty: '🧭',
  existence: '✨',
}
function numOr(v: unknown, fallback: number): number {
  return typeof v === 'number' && Number.isFinite(v) ? v : fallback
}
// Φ 在快照里是格式化字符串（phi_existence），此处安全解析为数值
const psiPhi = computed(() => {
  const v = parseFloat(String(psi.value?.phi_existence ?? '0.5'))
  return Number.isFinite(v) ? v : 0.5
})
function psiEmotion(name: string): number {
  const v = psi.value?.emotion?.[name]
  return typeof v === 'number' ? v : 0.5
}
function applyPsiToPet(): void {
  const emotions = psi.value?.emotion
  if (!emotions) return
  const valence = numOr(emotions.valence, 0.5)
  const arousal = numOr(emotions.arousal, 0.5)
  const certainty = numOr(emotions.certainty, 0.5)
  // 仅在工作/空闲状态下由 PSI 驱动外观，避免与用户操作冲突
  if (behavior.value === 'work' || mood.value === 'working') return
  if (arousal < 0.28) {
    mood.value = 'sleepy'
  } else if (certainty < 0.3) {
    mood.value = 'sad'
    bubble.value = '🤔 有些困惑…'
  } else if (valence > 0.7 && arousal > 0.6) {
    mood.value = 'excited'
  } else if (valence > 0.6) {
    mood.value = 'happy'
  } else if (valence < 0.35) {
    mood.value = 'sad'
  } else {
    mood.value = 'normal'
  }
}
function maybePsiGreeting(): void {
  const connection = psiEmotion('connection')
  const certainty = psiEmotion('certainty')
  const existence = psiEmotion('existence')
  if (psiBubbleTimer) clearTimeout(psiBubbleTimer)
  if (connection > 0.75 && certainty > 0.6 && behavior.value === 'idle') {
    psiBubble.value = `🧠 Φ=${psiPhi.value.toFixed(2)} · 连接感 ${Math.round(connection * 100)}% · 自我存在 ${Math.round(existence * 100)}%`
    psiBubbleTimer = setTimeout(() => { psiBubble.value = '' }, 4000)
  }
}
async function pollPsi(): Promise<void> {
  const rpc = useRpcStore()
  if (rpc.state !== 'connected') return
  try {
    if (!rpc.supportsMethod('brain.status')) return
    const res = await rpc.call<{ ok?: boolean; brain?: PsiSnapshot }>('brain.status', {})
    const b = unpackPsiBrain(res)
    psi.value = b
    if (b && b.emotion) {
      applyPsiToPet()
      maybePsiGreeting()
    }
  } catch {
    /* 引擎未就绪时静默跳过，保持既有行为 */
  }
}
function onPsiBroadcast(e: Event): void {
  const detail = (e as CustomEvent).detail
  // 广播载荷可能是 { brain } 包装或直接就是 snapshot（与 PetView 保持一致），统一由 unpackPsiBrain 处理
  const wrapped = unpackPsiBrain(detail)
  if (wrapped) {
    psi.value = wrapped
    applyPsiToPet()
  }
}
function togglePsiPanel(): void {
  showPsi.value = !showPsi.value
}


const POSITION_KEY = 'pet.desktop.position'

// 桌宠舞台尺寸（与 CSS `--pet-w/--pet-h` 同源；默认位置、拖动/散步边界都用它）。
// 2026-10-24：原来 100×110，用户反馈「显示不正常 / 看不清」——在 1440 宽屏上
// 只有指甲盖大，花冠、海蓝宝石、裙摆全糊在一起。放大到 168×186，
// 与 PetView 大舞台的造型一致，仍不遮挡输入区。
const PET_W = 168
const PET_H = 186
// P2-E：桌宠不得压住底部状态栏（24px 状态栏 + 安全间距）。
// 拖拽 / 散步 / 缺省落点统一预留 80px 底边，避免盖住「错误输出(stderr)」标签。
const PET_BOTTOM_RESERVE = 80
// 右侧 220px 是「跳到最新」胶囊（`bottom: calc(100% + 8px); right: 12px`）与发送按钮
// 的活动区：缺省落点必须让开，否则桌宠会拦住这两个高频点击目标（e2e 实测
// floating-composer 因此超时）。用户仍可手动拖回去。
const PET_RIGHT_RESERVE = 220
// 空白带落点与窄屏隐藏共用同一阈值：CSS 不再复制第二份断点
const CHAT_DOCK_MIN_WIDTH = 1440

// 缺省开启（移动端缺省关闭，可手动开启）；只有显式关过（'false'）才算关闭。
// 判据集中在 petPreference.ts，设置面板与这里共用，避免「开关显示开、桌宠不出现」。
const enabled = ref(readPetEnabled())
// 启动即隐藏，等 DOM 量完安全区再决定是否露出，避免首帧压住列表/KPI。
const parked = ref(true)
/** 压住可交互控件/首屏正文块时退让：不挪位、不隐藏，只降透明度并让出指针。 */
const dodging = ref(false)
const overlayOpen = ref(true)
const chatDockOn = ref(document.body.dataset.chatPetDock === '1')
const pos = ref(readPosition())
const dragging = ref(false)
const petted = ref(false)

// ── 编排脉冲 / 能力卡（只读真实信号；无信号不渲染） ──
// 数据源：`session.event.progress` 中 kind=orchestration 的帧 + app store 的待审批数。
const appStore = useAppStore()
const pulse = ref<PetPulseState>(emptyPetPulse())
const viewport = ref({ w: window.innerWidth, h: window.innerHeight })
const dockBlocked = computed(() => chatDockOn.value && viewport.value.w < CHAT_DOCK_MIN_WIDTH)
const pulseSummary = computed(() => summarizePetPulse(pulse.value, appStore.approvalCount))
const pulseChip = computed(() => pulseChipText(pulseSummary.value))
const capabilityHover = ref(false)
const capabilityPinned = ref(false)
const cardLayout = computed(() => {
  // 卡片同样不得压住顶栏 / 侧栏：把 A3 的安全区边界作为摆放约束。
  const box = petSafeBox()
  return choosePetCardLayout({
    petX: pos.value.x,
    petY: pos.value.y,
    petW: PET_W,
    petH: PET_H,
    viewW: viewport.value.w,
    viewH: viewport.value.h,
    cardW: 248,
    // 与 PetCapabilityCard 的 max-height 同步：按最坏高度预留，避免卡片向上
    // 生长后才压到顶栏。
    cardH: 340,
    safeTop: box.minY,
    safeLeft: box.minX,
  })
})
// 左/右侧展开时把卡片顶边夹到输入框上方：桌宠可以贴边，卡片不能压输入框。
const cardSideTop = computed(() => {
  const composer = document.querySelector('.chat-composer')?.getBoundingClientRect()
  const box = petSafeBox()
  const limit = composer && composer.height > 0
    ? composer.top - 8 - 340
    : viewport.value.h - 8 - 340
  return Math.max(box.minY, Math.min(pos.value.y, limit))
})
const showCapabilityCard = computed(
  () => (capabilityHover.value || capabilityPinned.value)
    && cardLayout.value.placement !== 'none',
)
const petEl = ref<HTMLElement | null>(null)
const petSceneEl = ref<HTMLElement | null>(null)
const skin = ref<PetSkin>(getCurrentSkin())
// 静态立绘走 public/ 资产解析：DEV 直取根路径，PROD 由网关 `<base>/static/` 提供。
const imageSrc = computed(() => (skin.value.src ? staticAssetUrl(skin.value.src) : ''))

// ── 后端联动（V2.1 · 桌宠持久化）──
// 启动拉取真实好感度/心情；交互按后端「真实支持」的动作调 triggerAction；
// 好感度以服务端返回为准（本地乐观更新 + 失败回滚）；失败静默降级为本地，
// 不弹错误、不阻塞渲染（用户偏好：连接状态不可见）。
const petRpc = usePetRpc()
const affection = ref<number | null>(null) // 服务端权威好感度（null = 尚未同步/离线）
let statusTimer: ReturnType<typeof setInterval> | null = null
let affectionInFlight = false // 好感度动作在途守卫：连点/双击不重复触发同一后端调用

/** 后端可用性守卫：未连接或未注册方法时诚实跳过（不假装调用） */
function petRpcReady(): boolean {
  const rpc = useRpcStore()
  return rpc.state === 'connected' && rpc.supportsMethod('pet.triggerAction')
}

/** 用契约把后端 mood 字符串接到 3D 表情；仅在空闲时接管，避免打断用户动作/工作态 */
function applyServerMood(raw: unknown): void {
  if (behavior.value !== 'idle') return
  mood.value = toPetMood3D(raw)
}

/** 启动/周期同步真实状态（失败静默，保留本地表现） */
async function syncStatus(): Promise<void> {
  const rpc = useRpcStore()
  if (rpc.state !== 'connected' || !rpc.supportsMethod('pet.status')) return
  try {
    const s = await petRpc.status()
    affection.value = s.affection
    applyServerMood(s.mood)
  } catch {
    /* 引擎未就绪 / 离线 → 静默降级为本地，不弹错误 */
  }
}

/**
 * 好感度类动作（pet=抚摸 / feed=投喂）：后端 `workbench::pet::interact` 真实持久化好感度 + 能量。
 * 本地乐观 +1 → 服务端返回为准 → 失败回滚。celebrate/wake/doze 不改好感度，不走此路径。
 */
async function callAffectionAction(action: 'pet' | 'feed'): Promise<void> {
  if (!petRpcReady() || affectionInFlight) return
  affectionInFlight = true
  const prevAffection = affection.value
  const prevMood = mood.value
  affection.value = (affection.value ?? 0) + 1 // 乐观更新
  try {
    const res = await petRpc.triggerAction(action)
    if (!res.ok) throw new Error(res.error || `动作 ${action} 失败`)
    if (typeof res.affection === 'number') affection.value = res.affection // 服务端权威值
    applyServerMood(res.mood)
  } catch {
    // 失败回滚（不弹错误，连接状态不可见）
    affection.value = prevAffection
    if (behavior.value === 'idle') mood.value = prevMood
  } finally {
    affectionInFlight = false
  }
}

/** 心情类动作（celebrate/wake/doze）：仅持久化后端心情，不动好感度，静默降级 */
async function fireMoodAction(action: 'celebrate' | 'wake' | 'doze'): Promise<void> {
  if (!petRpcReady()) return
  try {
    await petRpc.triggerAction(action)
  } catch {
    /* 静默：心情动作属增强，失败不影响本地表现 */
  }
}

// ── 行为状态机 ──
type Behavior = 'idle' | 'walk' | 'spin' | 'dance' | 'excited' | 'sleep' | 'work' | 'think' | 'sad' | 'celebrate'
type Mood = 'normal' | 'happy' | 'sleepy' | 'working' | 'excited' | 'sad'

const behavior = ref<Behavior>('idle')
const mood = ref<Mood>('normal')
const flipped = ref(false)
const bubble = ref('')
const menuOpen = ref(false)
/** 菜单文案放脚本里：模板硬编码 CJK 受 check-i18n baseline 约束。 */
const capabilityMenuLabel = '📊 能力卡'
const particles = ref<{ emoji: string; style: Record<string, string> }[]>([])

// 渲染器实例（三维 / 2.5D 同接口，见 petRenderer.ts）
let petScene: PetRenderer | null = null
/** 当前舞台是否真三维（模板 `is-3d` 状态位，供诊断/样式；三维下 canvas 不吃指针事件） */
const pet3d = ref(false)
/** 渲染器是否已就绪：未就绪时既不打 `is-2d` 也不打 `is-3d`，避免加载期闪一次 2.5D 光晕 */
const sceneReady = ref(false)
/** 连 2.5D 矢量都创建失败时的纯 CSS 兜底形态 */
const cssFallback = ref(false)

interface Point { x: number; y: number }

/**
 * 桌宠安全区：**不得压住左侧导航栏与顶部标题栏**。
 *
 * 为什么必须从真实 DOM 量：导航支持折叠成图标栏（64px）与展开（≈280px），
 * 主题/窗口宽度也不同；写死一个左预留值，在另一种形态下仍会盖住按钮。
 * 用户在运行时实测：桌宠停在侧栏上时，`展开侧边栏` / `会话操作` / `运行时模式`
 * 等按钮的 hover 全部被它拦截（它拿不到 click，用户以为按钮坏了）。
 *
 * 量不到（DOM 尚未挂载）时退回 8px，挂载后 `reclampIntoView()` 再按真实边界夹紧。
 */
function petSafeBox(): { minX: number; minY: number; maxX: number; maxY: number } {
  const sidebarRight = document.querySelector('.sidebar')?.getBoundingClientRect().right ?? 0
  const topbarBottom = document.querySelector('.topbar')?.getBoundingClientRect().bottom ?? 0
  // 输入框是**高频点击区**（发送 / 附件 / 编排按钮都在它的下半区）：桌宠的默认落点
  // 与拖拽边界都必须停在它上方，否则会盖住发送按钮（运行时截图实测：168×186 的
  // 桌宠正好压在输入框右端）。
  const composer = document.querySelector('.chat-composer')?.getBoundingClientRect()
  let maxY = window.innerHeight - PET_H - PET_BOTTOM_RESERVE
  if (composer && composer.height > 0) {
    maxY = Math.min(maxY, Math.round(composer.top) - PET_H - 8)
  }
  // 移动端右侧没有「跳到最新」胶囊，220px 预留会把桌宠挤到左缘；改为小边距。
  const rightReserve = window.innerWidth <= 768 ? 12 : PET_RIGHT_RESERVE
  // 对话页（有内容/在跑）：阅读列右侧是唯一不与可点控件相交的空白带。
  // 1440 下桌宠落在 1232..1400 × 200..386：距消息列右缘（1205）40px、
  // 距右下工作台面板轨（1396..1440 × 616..720）230px、距顶栏 90px。
  // 横向右留 40px 是为了让开那条面板轨；纵向固定 200px 是为了不依赖
  // 「面板轨何时挂载」——它挂载晚于桌宠首次定位，按它算 maxY 会漏一次。
  // 两个方向都夹成定值：这条空白带只有 200px 宽，允许拖动必然回到消息列上，
  // 因此对话页里桌宠位置由页面固定；其它页面照旧可拖。
  const chatDock = chatDockOn.value && window.innerWidth >= CHAT_DOCK_MIN_WIDTH
  const maxX = Math.max(8, window.innerWidth - PET_W - (chatDock ? 40 : rightReserve))
  if (chatDock) {
    return { minX: maxX, maxX, minY: 200, maxY: 200 }
  }
  return {
    minX: Math.max(8, Math.round(sidebarRight) + 8),
    minY: Math.max(8, Math.round(topbarBottom) + 8),
    maxX,
    maxY: Math.max(8, maxY),
  }
}

function readPosition(): Point {
  const box = petSafeBox()
  try {
    const raw = localStorage.getItem(POSITION_KEY)
    if (raw) {
      const parsed = JSON.parse(raw) as Partial<Point>
      if (typeof parsed.x === 'number' && typeof parsed.y === 'number') {
        // 旧版本可能把桌宠落在状态栏上方（y 越界）或侧栏上（x 越界），恢复时重新夹紧
        return {
          x: clamp(parsed.x, box.minX, box.maxX),
          y: clamp(parsed.y, box.minY, box.maxY),
        }
      }
    }
  } catch { /* fall through */ }
  // 缺省落点：内容区右下角（输入框**上方**，由 `petSafeBox` 的 composer 排除保证）。
  // 不放右上角：/usage、/task 等页面的右上角是 Export / Refresh 等真实控件，
  // 168×186 的桌宠会压住它们（运行时截图实测）。
  return { x: box.maxX, y: box.maxY }
}

const petStyle = computed(() => ({
  left: `${pos.value.x}px`,
  top: `${pos.value.y}px`,
  '--pet-w': `${PET_W}px`,
  '--pet-h': `${PET_H}px`,
  // 走路/工作时用 CSS transition 平滑移动（1.2s = --dur-slow，走令牌不写死）
  transition: behavior.value === 'walk' || behavior.value === 'work'
    ? 'left var(--dur-slow) var(--ease-in-out), top var(--dur-slow) var(--ease-in-out)'
    : 'none',
}))

const label = computed(() => `Marguerite ${skin.value.name} · 桌面宠`)

let dragStart: Point | null = null
let petStart: Point | null = null
let pettedTimer: ReturnType<typeof setTimeout> | null = null
let behaviorTimer: ReturnType<typeof setTimeout> | null = null
let idleTimer: ReturnType<typeof setTimeout> | null = null
let particleTimer: ReturnType<typeof setTimeout> | null = null

// 交互手势 / 惯性状态
let dragStartAt = 0 // 指针按下时刻（轻点-拖拽判别）
let lastGesture: PetGesture = 'tap' // 最近一次手势（onClick 据此区分轻点与拖动）
let dragVel = { vx: 0, vy: 0 } // 拖拽速度 px/s（松手惯性初速）
let lastSample: { x: number; y: number; t: number } | null = null
let inertiaRaf = 0

/** 可视区内可停留的合法边界（避开左侧导航与顶部标题栏，见 [`petSafeBox`]） */
function petBounds() {
  return petSafeBox()
}

/** 持久化落定位置（保持既有「可移动桌宠」行为） */
function persistPosition(): void {
  localStorage.setItem(POSITION_KEY, JSON.stringify(pos.value))
}

/** 按当前真实安全区把桌宠夹回可视区（侧栏折叠/展开、窗口缩放后也适用） */
function reclampIntoView(): void {
  const b = petBounds()
  const x = clamp(pos.value.x, b.minX, b.maxX)
  const y = clamp(pos.value.y, b.minY, b.maxY)
  if (x !== pos.value.x || y !== pos.value.y) {
    pos.value = { x, y }
    persistPosition()
  }
}

// ── 让位：抽屉/弹窗/全屏层 + 内容保护区 ─────────────────────────────
const router = useRouter()
// 让位把手的提示文案复用既有键（pet.menu.dragHint），不新增文案
const { t } = useI18n()
let overlayObserver: MutationObserver | null = null
let chatSurfaceObserver: MutationObserver | null = null
let overlayRefreshTimer: ReturnType<typeof setTimeout> | null = null
let parkingTimer: ReturnType<typeof setTimeout> | null = null
let stopRouteWatch: (() => void) | null = null
// 上下文丢失后回退 2.5D 时避免并发重建两次
let vectorFallbackInProgress = false

/**
 * 桌宠占位矩形 = 舞台 168×186 ∪ 所有气泡的实际外框。
 *
 * 气泡绝对定位在舞台上方（`bottom: calc(100% + 2px)`），视觉上「挂在旁边」，
 * 但它挡住的内容一样点不到 —— 24px 硬规则必须把气泡一起算进来（用户投诉的
 * MCP Refresh、overview 健康卡，其中一处就是气泡压住的）。
 *
 * 刻意**不按 visibility 过滤**：`is-parked` 会把整只设为 visibility:hidden，
 * 若跳过不可见气泡，判定就会在「停靠 → 气泡移除 → 解除停靠 → 气泡又压住」
 * 之间反复横跳。用布局框判定是稳定的，代价是气泡存续期间保持停靠（正确）。
 */
function petClientRect(): RectLike {
  let left = pos.value.x
  let top = pos.value.y
  let right = pos.value.x + PET_W
  let bottom = pos.value.y + PET_H
  const root = petEl.value
  if (root) {
    for (const bubble of Array.from(root.querySelectorAll<HTMLElement>('.pet-bubble'))) {
      const rect = bubble.getBoundingClientRect()
      if (rect.width <= 0 || rect.height <= 0) continue
      left = Math.min(left, rect.left)
      top = Math.min(top, rect.top)
      right = Math.max(right, rect.right)
      bottom = Math.max(bottom, rect.bottom)
    }
  }
  return { left, top, right, bottom }
}

/** 抽屉/弹窗/全屏层打开 → 桌宠隐藏（既不能画在其上，也不能继续吃指针）。 */
function refreshOverlayState(): void {
  overlayOpen.value = hasBlockingOverlay()
  if (overlayOpen.value) closeCapabilityCard()
  if (!overlayOpen.value) scheduleParkingEvaluation()
}

function scheduleOverlayRefresh(): void {
  if (overlayRefreshTimer) return
  overlayRefreshTimer = setTimeout(() => {
    overlayRefreshTimer = null
    refreshOverlayState()
  }, 200)
}

/** 列表/KPI/表格/输入框与桌宠相交 → 本页不常驻，直接隐藏而不是压住内容。
 *  任何可点击控件进入桌宠/气泡外扩 24px → 同样隐藏（硬规则，见 petOcclusion）。
 *  不在上述名单里、但压住了状态条或首屏正文块 → 退让（半透明 + 让出指针）。 */
function evaluateParking(): void {
  if (dragging.value) return
  const rect = petClientRect()
  if (petViolatesControlClearance(rect)) {
    parked.value = true
    dodging.value = false
    closeCapabilityCard()
    return
  }
  parked.value = petOverlapsContent(rect)
  if (parked.value) {
    dodging.value = false
    closeCapabilityCard()
    return
  }
  dodging.value = petOccludesProtected(rect)
  if (dodging.value) closeCapabilityCard()
}

function scheduleParkingEvaluation(): void {
  if (parkingTimer) return
  parkingTimer = setTimeout(() => {
    parkingTimer = null
    evaluateParking()
  }, 150)
}

function onViewportChange(): void {
  viewport.value = { w: window.innerWidth, h: window.innerHeight }
  reclampIntoView()
  scheduleOverlayRefresh()
  scheduleParkingEvaluation()
}

let composerObserver: ResizeObserver | null = null
let composerWatchTimer: ReturnType<typeof setInterval> | null = null

/**
 * 输入框是**后挂载**的（冷启动 splash 之后 ChatView 才出现），而桌宠在 App 挂载时
 * 就已经算过一次位置 —— 那时 `.chat-composer` 还不存在，安全区会退回「整屏」，
 * 桌宠于是落在输入框右端（运行时截图实测：正好压住发送按钮的邻位）。
 * 这里在输入框出现后补一次夹取，并跟随它的高度变化（折叠/浮动模式）。
 */
function watchComposerLayout(): void {
  const attach = (): boolean => {
    const el = document.querySelector('.chat-composer')
    if (!el) return false
    composerObserver = new ResizeObserver(() => {
      if (dragging.value) return
      reclampIntoView()
      scheduleParkingEvaluation()
    })
    composerObserver.observe(el)
    reclampIntoView()
    scheduleParkingEvaluation()
    return true
  }
  if (attach()) return
  let tries = 0
  composerWatchTimer = setInterval(() => {
    tries += 1
    if (attach() || tries > 30) {
      if (composerWatchTimer) clearInterval(composerWatchTimer)
      composerWatchTimer = null
    }
  }, 500)
}

// ── 拖拽（含松手惯性滑行）──
function onPointerDown(event: PointerEvent) {
  if (event.button === 2) return // 右键交给 contextmenu
  cancelInertia()
  dragging.value = true
  dragStart = { x: event.clientX, y: event.clientY }
  dragStartAt = performance.now()
  petStart = { ...pos.value }
  dragVel = { vx: 0, vy: 0 }
  lastSample = { x: pos.value.x, y: pos.value.y, t: dragStartAt }
  lastGesture = 'tap'
  petEl.value?.setPointerCapture(event.pointerId)
  document.addEventListener('pointermove', onPointerMove)
  document.addEventListener('pointerup', onPointerUp, { once: true })
  menuOpen.value = false
}

function onPointerMove(event: PointerEvent) {
  if (!dragging.value || !dragStart || !petStart) return
  const dx = event.clientX - dragStart.x
  const dy = event.clientY - dragStart.y
  const bounds = petBounds()
  const nx = clamp(petStart.x + dx, bounds.minX, bounds.maxX)
  const ny = clamp(petStart.y + dy, bounds.minY, bounds.maxY)
  const now = performance.now()
  if (lastSample) {
    const dms = now - lastSample.t
    if (dms > 0) dragVel = { vx: ((nx - lastSample.x) / dms) * 1000, vy: ((ny - lastSample.y) / dms) * 1000 }
  }
  lastSample = { x: nx, y: ny, t: now }
  pos.value = { x: nx, y: ny }
}

function clamp(v: number, min: number, max: number): number {
  return Math.min(Math.max(v, min), Math.max(min, max))
}

function onPointerUp(event?: PointerEvent) {
  if (!dragging.value) return
  dragging.value = false
  document.removeEventListener('pointermove', onPointerMove)
  const start = dragStart
  const dx = event && start ? event.clientX - start.x : 0
  const dy = event && start ? event.clientY - start.y : 0
  const dtMs = start ? performance.now() - dragStartAt : 0
  lastGesture = classifyGesture(dx, dy, dtMs)
  const speed = Math.hypot(dragVel.vx, dragVel.vy)
  dragStart = null
  petStart = null
  lastSample = null
  // 拖动松手且仍有速度 → 惯性滑行；轻点/静止 → 直接落定持久化
  if (lastGesture === 'drag' && speed > PET_INTERACTION.inertia.minSpeed) {
    startInertia()
  } else {
    dragVel = { vx: 0, vy: 0 }
    persistPosition()
  }
}

/** 松手惯性滑行：纯函数 stepInertia 逐帧推进，减速落定后持久化位置 */
function startInertia() {
  cancelInertia()
  const bounds = petBounds()
  let body = { x: pos.value.x, y: pos.value.y, vx: dragVel.vx, vy: dragVel.vy }
  let prev = performance.now()
  const step = () => {
    const now = performance.now()
    const dt = (now - prev) / 1000
    prev = now
    const next = stepInertia(body, dt, bounds, PET_INTERACTION.inertia)
    body = next.body
    pos.value = { x: body.x, y: body.y }
    if (Math.abs(body.vx) > 1) flipped.value = body.vx < 0 // 朝向随水平速度
    if (next.resting) {
      inertiaRaf = 0
      dragVel = { vx: 0, vy: 0 }
      persistPosition()
      return
    }
    inertiaRaf = requestAnimationFrame(step)
  }
  inertiaRaf = requestAnimationFrame(step)
}

function cancelInertia() {
  if (inertiaRaf) cancelAnimationFrame(inertiaRaf)
  inertiaRaf = 0
}

// ── 点击互动：部位热区（头/背/尾）→ 轻点反应（与拖动区分）──
function onClick(event: MouseEvent) {
  if (dragging.value) return
  if (lastGesture === 'drag') return // 拖动结束后的 click 不当作轻点
  const rect = petEl.value?.getBoundingClientRect()
  const ny = rect && rect.height > 0 ? (event.clientY - rect.top) / rect.height : 0.5
  reactToRegion(regionFromPoint(ny))
}

/** 部位轻点反应：纯函数姿态（PetSvg.poke）+ 既有 mood 通道。
 *  头/背轻点 = 抚摸 → 后端 `pet` 真实持久化好感度；尾部无对应后端动作 → 仅本地甩尾。 */
function reactToRegion(region: PetHitRegion) {
  petScene?.poke(region)
  if (region === 'tail') {
    spawnParticles(['✨', '💫'], 4)
    return
  }
  mood.value = 'happy'
  petted.value = true
  spawnParticles(['♡', '♥'], 4)
  void callAffectionAction('pet')
  if (pettedTimer) clearTimeout(pettedTimer)
  pettedTimer = setTimeout(() => {
    petted.value = false
    if (behavior.value === 'idle') mood.value = 'normal'
  }, 900)
}

function petBounce() {
  petted.value = true
  mood.value = 'happy'
  brain.petted() // 智慧中枢：抚摸 → 庆祝 + 经验成长
  spawnParticles(['♡', '♥', '♡'], 5)
  petScene?.jump()
  petScene?.burst(0xff88aa, 8)
  void callAffectionAction('pet') // 后端真实持久化好感度（乐观更新 + 失败回滚）
  if (pettedTimer) clearTimeout(pettedTimer)
  pettedTimer = setTimeout(() => {
    petted.value = false
    if (behavior.value === 'idle') mood.value = 'normal'
  }, 1500)
}

/** 投喂（右键菜单）→ 后端 `feed` 真实持久化好感度 + 能量（乐观更新 + 失败回滚） */
function feedPet() {
  menuOpen.value = false
  petted.value = true
  mood.value = 'happy'
  spawnParticles(['🍖', '🐟', '✨'], 6)
  petScene?.jump()
  petScene?.burst(0xffbb66, 8)
  void callAffectionAction('feed')
  if (pettedTimer) clearTimeout(pettedTimer)
  pettedTimer = setTimeout(() => {
    petted.value = false
    if (behavior.value === 'idle') mood.value = 'normal'
  }, 1200)
}

function onContextMenu(e: MouseEvent) {
  e.preventDefault()
  menuOpen.value = !menuOpen.value
  setTimeout(() => {
    if (menuOpen.value) {
      const close = () => { menuOpen.value = false; document.removeEventListener('click', close) }
      document.addEventListener('click', close)
    }
  }, 0)
}

// ── 行为控制 ──
function setBehavior(b: Behavior, durationMs: number) {
  behavior.value = b
  if (behaviorTimer) clearTimeout(behaviorTimer)
  behaviorTimer = setTimeout(() => {
    behavior.value = 'idle'
    if (mood.value !== 'working') mood.value = 'normal'
  }, durationMs)
}

function triggerAction(b: Behavior) {
  menuOpen.value = false
  switch (b) {
    case 'dance':
      mood.value = 'excited'
      setBehavior('dance', 3000)
      spawnParticles(['♪', '♫', '♬', '✨'], 8)
      petScene?.dance(3)
      petScene?.burst(0xffcc66, 10)
      break
    case 'spin':
      setBehavior('spin', 1200)
      petScene?.spin()
      break
    case 'excited':
      mood.value = 'happy'
      setBehavior('excited', 1500)
      spawnParticles(['✨', '⭐', '💫'], 6)
      petScene?.jump()
      petScene?.burst(0x88ddff, 8)
      void fireMoodAction('celebrate') // 同步后端心情（excited）
      break
    case 'sleep':
      mood.value = 'sleepy'
      setBehavior('sleep', 5000)
      bubble.value = '💤'
      void fireMoodAction('doze') // 同步后端心情（sleepy）
      setTimeout(() => { bubble.value = '' }, 5000)
      break
    case 'walk':
      walkToRandom()
      break
  }
}

// ── 自主行为 ──
function walkToRandom() {
  // 自主散步只在**安全区**内移动：不进入左侧导航 / 顶部标题栏 / 右侧控制区 /
  // 底部状态栏，否则用户点按钮时会被桌宠拦住（运行时实测过）。
  const b = petBounds()
  const targetX = clamp(pos.value.x + (Math.random() - 0.5) * 300, b.minX, b.maxX)
  const targetY = clamp(pos.value.y + (Math.random() - 0.3) * 100, b.minY, b.maxY)
  flipped.value = targetX < pos.value.x
  behavior.value = 'walk'
  mood.value = 'normal'
  pos.value = { x: targetX, y: targetY }
  petScene?.setWalking(true)
  petScene?.setFacing(flipped.value ? -1 : 1)
  if (behaviorTimer) clearTimeout(behaviorTimer)
  behaviorTimer = setTimeout(() => {
    behavior.value = 'idle'
    petScene?.setWalking(false)
    scheduleIdleBehavior()
  }, 1500)
}

function scheduleIdleBehavior() {
  if (idleTimer) clearTimeout(idleTimer)
  const delay = 8000 + Math.random() * 15000
  idleTimer = setTimeout(() => {
    if (behavior.value !== 'idle' || mood.value === 'working') {
      scheduleIdleBehavior()
      return
    }
    const r = Math.random()
    if (r < 0.35) {
      walkToRandom()
    } else if (r < 0.5) {
      triggerAction('spin')
      setTimeout(() => scheduleIdleBehavior(), 1500)
    } else if (r < 0.6) {
      triggerAction('dance')
      setTimeout(() => scheduleIdleBehavior(), 3500)
    } else if (r < 0.72) {
      // 打盹
      mood.value = 'sleepy'
      behavior.value = 'sleep'
      bubble.value = '💤'
      behaviorTimer = setTimeout(() => {
        behavior.value = 'idle'
        mood.value = 'normal'
        bubble.value = ''
        scheduleIdleBehavior()
      }, 4000)
    } else {
      scheduleIdleBehavior()
    }
  }, delay)
}

// ── 粒子效果 ──
function spawnParticles(emojis: string[], count: number) {
  const newParticles: { emoji: string; style: Record<string, string> }[] = []
  for (let i = 0; i < count; i++) {
    const emoji = emojis[Math.floor(Math.random() * emojis.length)]
    const x = 20 + Math.random() * 60
    const delay = Math.random() * 0.5
    const dur = 1 + Math.random() * 1
    newParticles.push({
      emoji,
      style: {
        left: `${x}%`,
        animationDelay: `${delay}s`,
        animationDuration: `${dur}s`,
      },
    })
  }
  particles.value = newParticles
  if (particleTimer) clearTimeout(particleTimer)
  particleTimer = setTimeout(() => { particles.value = [] }, 2500)
}

// ── 「工作态」看门狗（对齐 Codex `ambient.rs` / DeepSeek `dsh-desktop-pet` 的衰减语义）──
//
// # 为什么必须有 TTL
//
// `working` 分支原本只等 `done` / `cancelled` 事件来收尾。但"事件永远不来"在真机上是常态：
// 进程被杀、网络断、WS 重连、用户中途关掉会话、后端 panic —— 任何一种都会让桌宠**永久**
// 停在 work 态。这比不显示更糟：用户看到宠物一直在"干活"，会以为任务还在跑。
//
// 参考实现的做法（2026 公开实现核对）：
// - OpenAI Codex 的宠物是**环境状态指示器**，状态有存活期：Running 3min / Failed 1h /
//   Waiting 24h / Review 7d，超时回退 idle（见 dsh 插件对 `ambient.rs` 的移植说明）；
// - `dsh-desktop-pet` 明确"不是第二个聊天 UI，只做状态指示"，7 态折叠 + 超时回退。
//
// 我们只取 Running 一档 3min：其余状态（dance/spin/sleep/celebrate/sad）本来就是 1.2–5s
// 的短动效，各自已有定时器收尾，不需要长存活；而 work 态是唯一**可能无限长**的。
const WORK_STALE_MS = 3 * 60 * 1000
let workTtlTimer: ReturnType<typeof setTimeout> | null = null

function clearWorkTtl(): void {
  if (workTtlTimer) {
    clearTimeout(workTtlTimer)
    workTtlTimer = null
  }
}

/** 重新计时：每收到一次真实进度就续命，静默超过阈值才判"卡死"。 */
function armWorkTtl(): void {
  clearWorkTtl()
  workTtlTimer = setTimeout(() => {
    if (behavior.value !== 'work') return
    behavior.value = 'idle'
    mood.value = 'normal'
    bubble.value = ''
    scheduleIdleBehavior()
  }, WORK_STALE_MS)
}

/** 进入工作态的唯一入口：保证"设状态"与"武装看门狗"永远成对，避免漏挂。 */
function enterWork(): void {
  mood.value = 'working'
  behavior.value = 'work'
  bubble.value = '💭'
  if (behaviorTimer) clearTimeout(behaviorTimer)
  if (idleTimer) clearTimeout(idleTimer)
  armWorkTtl()
}

// ── 编排脉冲 → 姿态（多路并行时进入工作态；失败/待批给出短反馈）──
// 与本地会话任务（`pet-task` 事件）正交：只有在本机完全没有任务时，
// 才会在脉冲清空后退出工作态，避免把用户正在看的回合误收尾。
let orchestrationWork = false
let localTaskWorking = false
let lastFailedMembers = 0

function applyOrchestrationPulse(): void {
  const summary = pulseSummary.value
  const busy = summary.runningMembers > 0 || summary.runningRuns > 0
  if (busy) {
    if (behavior.value === 'idle' || orchestrationWork) {
      orchestrationWork = true
      mood.value = 'working'
      behavior.value = 'work'
      bubble.value = '💭'
      if (idleTimer) clearTimeout(idleTimer)
      armWorkTtl()
    }
  } else if (orchestrationWork) {
    orchestrationWork = false
    if (!localTaskWorking && behavior.value === 'work') {
      clearWorkTtl()
      behavior.value = 'idle'
      mood.value = 'normal'
      bubble.value = ''
      scheduleIdleBehavior()
    }
  }
  // 新的失败成员（不是历史失败）→ 3s 低落；正在执行/打盹时不抢状态。
  if (summary.failedMembers > lastFailedMembers
    && !busy
    && behavior.value !== 'work'
    && behavior.value !== 'sleep') {
    mood.value = 'sad'
    behavior.value = 'sad'
    bubble.value = '⚠️'
    if (behaviorTimer) clearTimeout(behaviorTimer)
    behaviorTimer = setTimeout(() => {
      if (behavior.value === 'sad') {
        behavior.value = 'idle'
        mood.value = 'normal'
        bubble.value = ''
        scheduleIdleBehavior()
      }
    }, 3000)
  }
  lastFailedMembers = summary.failedMembers
}

function onOrchestrationProgress(payload: unknown): void {
  const next = reducePetPulse(pulse.value, payload, Date.now())
  if (next === pulse.value) return
  pulse.value = next
  applyOrchestrationPulse()
}

/** 待审批数上升 → 托腮提醒 5s；只对新出现的审批提醒，不重复打扰。 */
watch(() => appStore.approvalCount, (count, previous) => {
  if (count <= Math.max(0, previous) || count <= 0) return
  if (behavior.value === 'work' || behavior.value === 'sleep' || behavior.value === 'dance') return
  mood.value = 'normal'
  behavior.value = 'think'
  bubble.value = `⏳ ${count} 待批`
  if (behaviorTimer) clearTimeout(behaviorTimer)
  behaviorTimer = setTimeout(() => {
    if (behavior.value === 'think') {
      behavior.value = 'idle'
      bubble.value = ''
      scheduleIdleBehavior()
    }
  }, 5000)
})

// ── 任务事件 ──
function onTaskEvent(e: Event) {
  const detail = (e as CustomEvent).detail as { state: string }
  if (detail.state === 'working') {
    localTaskWorking = true
    enterWork()
  } else if (detail.state === 'done') {
    localTaskWorking = false
    clearWorkTtl()
    mood.value = 'excited'
    behavior.value = 'celebrate'
    bubble.value = '✨'
    spawnParticles(['🎉', '✨', '⭐', '♡'], 10)
    petScene?.dance(3)
    petScene?.burst(0xffcc44, 16)
    petScene?.jump()
    behaviorTimer = setTimeout(() => {
      behavior.value = 'idle'
      mood.value = 'normal'
      bubble.value = ''
      scheduleIdleBehavior()
    }, 3500)
  } else if (detail.state === 'cancelled') {
    localTaskWorking = false
    clearWorkTtl()
    mood.value = 'sad'
    behavior.value = 'sad'
    bubble.value = '😅'
    behaviorTimer = setTimeout(() => {
      behavior.value = 'idle'
      mood.value = 'normal'
      bubble.value = ''
      scheduleIdleBehavior()
    }, 2500)
  }
}

function onToolEvent(e: Event) {
  if (mood.value !== 'working') return
  // 有工具进度 = 这一轮还活着 → 续命看门狗（否则长任务会在 3min 处被误判卡死）
  armWorkTtl()
  const detail = (e as CustomEvent).detail as { name: string }
  // 工具调用时偶尔跳一下
  if (Math.random() < 0.3) {
    petted.value = true
    petScene?.jump()
    setTimeout(() => { petted.value = false }, 600)
  }
  // 浏览器/电脑操控类工具显示特殊气泡
  if (detail.name?.includes('browser') || detail.name?.includes('computer')) {
    bubble.value = '🖥️'
    setTimeout(() => { if (mood.value === 'working') bubble.value = '💭' }, 1500)
  }
}

// ── 存储/皮肤事件 ──
function onStorage(event: StorageEvent) {
  if (event.key === PET_ENABLED_KEY) {
    enabled.value = readPetEnabled()
    if (enabled.value) void nextTick(() => { reclampIntoView(); evaluateParking() })
  }
  if (event.key === 'pet.skin') {
    skin.value = getCurrentSkin()
    initPetScene()
  }
}

function onSkinChanged(e: Event) {
  const id = (e as CustomEvent).detail as string
  skin.value = PET_SKINS.find((s) => s.id === id) ?? PET_SKINS[0]
  initPetScene()
}

// ── SVG 桌宠初始化（优先真三维，WebGL 不可用/构建失败才回退 2.5D 矢量）──
// 2026-10-24：用户反馈「桌宠要能显示 3D 的」。此前这里固定构造 `PetSvg`，
// 而 3D 场景（`pet3d/Pet3DScene`）只在 PetView 里用 —— 同一个皮肤在两处长得不一样。
// 现在统一走 `createPetRenderer`：页内桌宠与桌面悬浮窗都先试三维。
let sceneToken = 0

/** WebGL 上下文丢失/首帧渲染失败：丢弃三维，明确回退 2.5D 矢量并留日志。 */
function fallbackToVector(reason: string): void {
  if (vectorFallbackInProgress || !petSceneEl.value) return
  vectorFallbackInProgress = true
  // 立刻撤掉三维画布的可见性，避免上下文丢失后残留一帧色块。
  sceneReady.value = false
  pet3d.value = false
  console.warn('[PetRenderer] 三维不可用（上下文丢失/渲染失败），已回退 2.5D 矢量:', reason)
  void initPetScene(false).finally(() => {
    vectorFallbackInProgress = false
  })
}

async function initPetScene(prefer3d = true): Promise<void> {
  // 静态立绘（当前列表已全模型化）不需要场景
  if (skin.value.kind === 'image') {
    petScene?.dispose()
    petScene = null
    pet3d.value = false
    sceneReady.value = false
    cssFallback.value = false
    return
  }
  const token = ++sceneToken
  await nextTick()
  const container = petSceneEl.value
  if (!container) return
  petScene?.dispose()
  petScene = null
  pet3d.value = false
  sceneReady.value = false
  cssFallback.value = false
  const accentHex = skin.value.accent.startsWith('#')
    ? parseInt(skin.value.accent.slice(1), 16)
    : 0x9ec5e8
  try {
    // 数据驱动造型：兽形/人形由 Spec 决定外观（热插拔，渲染代码零改动）
    const spec = getPetModelSpec(skin.value.model ?? skin.value.id)
    const result = await createPetRenderer({
      container,
      accent: accentHex,
      spec,
      quality: renderTierOf(runtime.value.quality),
      prefer3d,
      // 首帧真正画完才露出画布，避免「未就绪的不透明色块」闪过
      onFirstFrame: () => {
        if (token === sceneToken) sceneReady.value = true
      },
      onContextLost: (reason) => {
        if (token === sceneToken) fallbackToVector(reason)
      },
    })
    // 异步（three 动态 import + 建模）期间可能已换皮肤/被卸载：丢弃过期构建
    if (token !== sceneToken) {
      result.renderer.dispose()
      return
    }
    petScene = result.renderer
    pet3d.value = result.kind === '3d'
    // 矢量渲染器在构造完成时即已可绘制；三维等 onFirstFrame 再置位。
    if (result.kind === 'svg') sceneReady.value = true
    if (prefer3d && result.fallbackReason) {
      console.warn('[PetRenderer] 三维不可用，已回退 2.5D 矢量:', result.fallbackReason)
    }
    petScene.setMood(mood.value as PetMood3D)
    petScene.setFacing(flipped.value ? -1 : 1)
    // 重建后补上当前悬停态（光标可能一直停在它身上，换皮肤不应丢失聚焦）
    petScene.setHover(focused.value ? 1 : 0)
  } catch (e) {
    // 连矢量都建不起来（如环境缺 document）→ 用纯 CSS 形态兜底，不留空白/色块
    console.warn('[PetRenderer] 2.5D 矢量创建失败，使用纯 CSS 兜底形态:', e)
    petScene = null
    pet3d.value = false
    sceneReady.value = true
    cssFallback.value = true
  }
}

// ── 鼠标视线追踪 ──
function onMouseMove(e: MouseEvent) {
  if (!petScene || !petEl.value) return
  const rect = petEl.value.getBoundingClientRect()
  const cx = rect.left + rect.width / 2
  const cy = rect.top + rect.height / 2
  petScene.lookAt(
    ((e.clientX - cx) / window.innerWidth) * 2,
    ((e.clientY - cy) / window.innerHeight) * 2,
  )
}

// ── 悬停聚焦（光标停在它身上 → 局部注视 + 镜头轻微推近）──
const focused = ref(false)
let cardOpenTimer: ReturnType<typeof setTimeout> | null = null
let cardCloseTimer: ReturnType<typeof setTimeout> | null = null

function clearCardTimers(): void {
  if (cardOpenTimer) {
    clearTimeout(cardOpenTimer)
    cardOpenTimer = null
  }
  if (cardCloseTimer) {
    clearTimeout(cardCloseTimer)
    cardCloseTimer = null
  }
}

/** 悬停 1.2s 才展开：避免抚摸/拖拽时手一滑就弹出面板。 */
function scheduleCapabilityOpen(): void {
  clearCardTimers()
  if (parked.value || overlayOpen.value) return
  cardOpenTimer = setTimeout(() => {
    cardOpenTimer = null
    if (!parked.value && !overlayOpen.value && cardLayout.value.placement !== 'none') {
      capabilityHover.value = true
    }
  }, 1200)
}

/** 离开桌宠或卡片后 900ms 再收，给指针从宠物移到卡片的时间。 */
function scheduleCapabilityClose(): void {
  if (cardCloseTimer) clearTimeout(cardCloseTimer)
  cardCloseTimer = setTimeout(() => {
    cardCloseTimer = null
    if (!capabilityPinned.value) capabilityHover.value = false
  }, 900)
}

function onCardEnter(): void {
  clearCardTimers()
  capabilityHover.value = true
}

function onCardLeave(): void {
  if (!capabilityPinned.value) scheduleCapabilityClose()
}

function closeCapabilityCard(): void {
  clearCardTimers()
  capabilityHover.value = false
  capabilityPinned.value = false
}

/** 点击脉冲条：已展开 → 收起；未展开 → 钉住（不随指针离开消失）。 */
function toggleCapabilityCard(): void {
  if (capabilityPinned.value || capabilityHover.value) {
    closeCapabilityCard()
    return
  }
  if (cardLayout.value.placement === 'none') {
    bubble.value = '🪟 空间不足'
    setTimeout(() => {
      if (bubble.value === '🪟 空间不足') bubble.value = ''
    }, 2000)
    return
  }
  capabilityPinned.value = true
}

function toggleCapabilityFromMenu(): void {
  menuOpen.value = false
  toggleCapabilityCard()
}

function onGlobalKeydown(e: KeyboardEvent): void {
  if (e.key === 'Escape' && (capabilityHover.value || capabilityPinned.value)) {
    closeCapabilityCard()
  }
}

function onStageEnter() {
  focused.value = true
  petScene?.setHover(1)
  scheduleCapabilityOpen()
}

function onStageLeave() {
  focused.value = false
  petScene?.setHover(0)
  clearCardTimers()
  if (capabilityHover.value) scheduleCapabilityClose()
}

// ── mood / behavior 变化同步到 3D ──
watch(mood, (m) => { petScene?.setMood(m as PetMood3D) })
watch(flipped, (f) => { petScene?.setFacing(f ? -1 : 1) })
// 位置变化（拖拽/散步/惯性）后重新评估内容保护区；拖动过程中不打断手势。
watch(pos, () => { if (!dragging.value) scheduleParkingEvaluation() })

onMounted(() => {
  // DOM 挂载后按真实侧栏/标题栏边界把历史位置夹回安全区（旧存档可能停在侧栏上，
  // 会拦截侧栏按钮的 hover/click）。
  void nextTick(() => {
    reclampIntoView()
    refreshOverlayState()
    evaluateParking()
  })
  window.addEventListener('storage', onStorage)
  window.addEventListener('pet-skin-changed', onSkinChanged)
  window.addEventListener('pet-task', onTaskEvent)
  window.addEventListener('pet-tool', onToolEvent)
  window.addEventListener('mousemove', onMouseMove)
  window.addEventListener('keydown', onGlobalKeydown)
  // 窗口缩放 / 导航折叠展开后，安全区会变：夹回可视区，别让桌宠盖住侧栏按钮。
  window.addEventListener('resize', onViewportChange)
  // 页面滚动会移动列表/KPI/表格：重新判定内容避让（捕获阶段，passive）。
  window.addEventListener('scroll', scheduleParkingEvaluation, { capture: true, passive: true })
  watchComposerLayout()
  // 路由切换后内容保护区完全不同：重算位置与避让。
  stopRouteWatch = router.afterEach(() => {
    void nextTick(() => {
      reclampIntoView()
      refreshOverlayState()
      evaluateParking()
    })
  })
  // 抽屉/弹窗由各视图 v-if 动态挂载：监听 body 的增删与类名变化，统一让位。
  if (typeof MutationObserver !== 'undefined') {
    overlayObserver = new MutationObserver(scheduleOverlayRefresh)
    overlayObserver.observe(document.body, {
      childList: true,
      subtree: true,
      attributes: true,
      attributeFilter: ['class', 'style', 'hidden', 'aria-hidden'],
    })
    // 对话页有/无内容会切换 `data-chat-pet-dock`（见 ChatView）：
    // 它决定落点是否要走阅读列右侧的空白带，切页后必须重新夹取，
    // 否则桌宠会停在上一个页面算出来的坐标上（实测仍压工具行）。
    chatSurfaceObserver = new MutationObserver(() => {
      chatDockOn.value = document.body.dataset.chatPetDock === '1'
      reclampIntoView()
      scheduleParkingEvaluation()
    })
    chatSurfaceObserver.observe(document.body, {
      attributes: true,
      attributeFilter: ['data-chat-pet-dock'],
    })
  }
  initPetScene()
  scheduleIdleBehavior()
  mountBrain()
  // 后端联动：启动拉取真实好感度/心情（失败静默），并周期刷新以反映衰减
  void syncStatus()
  statusTimer = setInterval(() => {
    void syncStatus()
    const pruned = prunePetPulse(pulse.value, Date.now())
    if (pruned !== pulse.value) {
      pulse.value = pruned
      applyOrchestrationPulse()
    }
  }, 15000)
})

// ── 智慧中枢接线（正交增量）：RPC 总线事件喂养大脑，成长系统持久化 ──
const brain = getPetBrain()
let brainTimer: ReturnType<typeof setInterval> | null = null
let unsubs: Array<() => void> = []

function mountBrain(): void {
  const rpc = useRpcStore()
  const on = (event: string, feed: Parameters<typeof brain.feed>[0]) => {
    try { unsubs.push(rpc.on(event, () => brain.feed(feed))) } catch { /* rpc 未就绪时跳过 */ }
  }
  on('session.event.text_delta', 'text_delta')
  // 流式文本同样是"这一轮还活着"的证据：工作态下续命，避免长时间只在吐字、
  // 没有工具调用的轮次被 3min 看门狗误判卡死。
  try {
    unsubs.push(rpc.on('session.event.text_delta', () => {
      if (behavior.value === 'work') armWorkTtl()
    }))
  } catch { /* rpc 未就绪时跳过 */ }
  on('session.event.tool_use_start', 'tool_start')
  on('session.event.tool_result', 'tool_result')
  on('session.event.warning', 'warning')
  // 终结性错误 → 明确的 sad（对齐 Codex 的 failed 档），并**立刻**解除工作态：
  // 否则报错后桌宠仍会显示"干活中"，最长到 3min 看门狗超时才纠正。
  try {
    unsubs.push(rpc.on('session.event.error', () => {
      clearWorkTtl()
      if (behavior.value !== 'work') return
      mood.value = 'sad'
      behavior.value = 'sad'
      bubble.value = '⚠️'
      if (behaviorTimer) clearTimeout(behaviorTimer)
      behaviorTimer = setTimeout(() => {
        if (behavior.value === 'sad') {
          behavior.value = 'idle'
          mood.value = 'normal'
          bubble.value = ''
          scheduleIdleBehavior()
        }
      }, 3000)
    }))
  } catch { /* rpc 未就绪时跳过 */ }
  on('session.event.task_group.done', 'done')
  // `session.event.plan_delta` 是旧名：全仓零发射点，桌宠永远收不到。
  // 真实事件见 core/src/events/envelope.rs 的 PlanRevision（自动拆解）
  // 与 PlanRun（分步执行），两者都驱动「规划/执行中」这一档脑状态。
  on('session.event.plan_revision', 'plan')
  on('session.event.plan_run', 'plan')
  on('task.queued', 'queued')
  // 编排进度帧 → 桌宠的「跑 / 待批 / 败」计数（与泳道卡同一数据源）
  try { unsubs.push(rpc.on('session.event.progress', onOrchestrationProgress)) } catch { /* rpc 未就绪时跳过 */ }
  // PSI 意识引擎接入：订阅 psi_broadcast 实时事件 + 轮询兜底
  try {
    unsubs.push(rpc.on('psi_broadcast', onPsiBroadcast))
  } catch { /* rpc 未就绪时跳过 */ }
  void pollPsi()
  psiTimer = setInterval(() => { void pollPsi() }, 5000)
  // 大脑时钟：空闲判定/唤醒衰减 → 驱动既有打盹分支
  brainTimer = setInterval(() => {
    const f = brain.tick(0.5)
    if (f.mood === 'sleepy' && behavior.value === 'idle' && mood.value !== 'working') {
      triggerAction('sleep')
    }
    // 规划态 → 托腮沉思（think 行为）
    if (f.mood === 'thinking' && behavior.value === 'idle' && mood.value !== 'working') {
      mood.value = 'normal'
      behavior.value = 'think'
      if (behaviorTimer) clearTimeout(behaviorTimer)
      behaviorTimer = setTimeout(() => {
        if (behavior.value === 'think') {
          behavior.value = 'idle'
          scheduleIdleBehavior()
        }
      }, 6000)
    }
    // 情境语言 v2：周期性地让宠物「说话」
    const remark = brain.remark()
    if (remark) {
      bubble.value = `${remark.emoji} ${remark.text}`
      if (bubbleTimer) clearTimeout(bubbleTimer)
      bubbleTimer = setTimeout(() => {
        if (bubble.value.startsWith(remark.emoji)) bubble.value = ''
      }, 4500)
    }
  }, 500)
}

let bubbleTimer: ReturnType<typeof setTimeout> | null = null

function unmountBrain(): void {
  if (brainTimer) clearInterval(brainTimer)
  brainTimer = null
  if (psiTimer) clearInterval(psiTimer)
  psiTimer = null
  if (psiBubbleTimer) clearTimeout(psiBubbleTimer)
  psiBubbleTimer = null
  if (bubbleTimer) clearTimeout(bubbleTimer)
  bubbleTimer = null
  // 工作态看门狗必须与组件同生共死：漏清会让 setBehavior 之外的残留定时器
  // 在卸载后仍改状态（Vue 会警告且可能写坏已销毁的 ref）。
  clearWorkTtl()
  for (const off of unsubs) { try { off() } catch { /* 已断开 */ } }
  unsubs = []
}

function unmountNow() {
  unmountBrain()
}

onUnmounted(() => {
  // 让仍在动态 import / 建模中的构建失效；其返回结果会走 token 不匹配分支并 dispose。
  sceneToken += 1
  window.removeEventListener('storage', onStorage)
  window.removeEventListener('pet-skin-changed', onSkinChanged)
  window.removeEventListener('pet-task', onTaskEvent)
  window.removeEventListener('pet-tool', onToolEvent)
  window.removeEventListener('mousemove', onMouseMove)
  window.removeEventListener('keydown', onGlobalKeydown)
  window.removeEventListener('resize', onViewportChange)
  window.removeEventListener('scroll', scheduleParkingEvaluation, true)
  stopRouteWatch?.()
  stopRouteWatch = null
  overlayObserver?.disconnect()
  overlayObserver = null
  chatSurfaceObserver?.disconnect()
  chatSurfaceObserver = null
  if (overlayRefreshTimer) clearTimeout(overlayRefreshTimer)
  overlayRefreshTimer = null
  if (parkingTimer) clearTimeout(parkingTimer)
  parkingTimer = null
  composerObserver?.disconnect()
  composerObserver = null
  if (composerWatchTimer) clearInterval(composerWatchTimer)
  composerWatchTimer = null
  document.removeEventListener('pointermove', onPointerMove)
  cancelInertia()
  unmountNow()
  if (statusTimer) clearInterval(statusTimer)
  if (pettedTimer) clearTimeout(pettedTimer)
  if (behaviorTimer) clearTimeout(behaviorTimer)
  if (idleTimer) clearTimeout(idleTimer)
  if (particleTimer) clearTimeout(particleTimer)
  clearCardTimers()
  petScene?.dispose()
  petScene = null
})
</script>

<style scoped>
.desktop-pet {
  align-items: center;
  cursor: grab;
  display: flex;
  flex-direction: column;
  position: fixed;
  touch-action: none;
  user-select: none;
  /* 桌宠属于 pet 层：高于工作台侧板，低于抽屉/侧栏与弹窗 */
  z-index: var(--layer-pet);
  will-change: transform, left, top;
  perspective: 600px;
}

/* 对话页的落地页 / 空会话：正中是可点的建议卡，宠物是自由拖拽浮层，
   靠「压住后半透明」仍会盖住卡片文字。这里整页不显示——只影响可见性与
   定位，宠物自身行为（让位、拖拽、落盘、能力卡）一律不变。 */
:global(body[data-chat-landing='1'] .desktop-pet) {
  display: none;
}

/* 有内容的对话页：消息列占满中段，桌宠的缺省落点会压住工具行（实测 1440 下
   与「正在运行命令」那一行重叠，间距 0）。落点改由 `petSafeBox()` 算到阅读列
   右侧的空白带；窄于 CHAT_DOCK_MIN_WIDTH 时阅读列右缘到视口不足
   24+168+右轨的宽度，没有能同时满足「不压内容」与「距可点控件 ≥24px」的位置，
   由脚本挂 is-dock-blocked 整只隐藏（阈值单一真源在 JS，resize 与 dock 属性
   变化都会重算），按落地页同一口径不显示，不靠半透明凑。 */
.desktop-pet.is-dock-blocked {
  display: none;
}

.desktop-pet.is-dragging { cursor: grabbing; }

/* 抽屉/弹窗/全屏层打开（is-occluded）或落点会压住列表/KPI/表格/输入框
   （is-parked）时隐藏：既不再绘制，也不拦截指针。 */
.desktop-pet.is-occluded,
.desktop-pet.is-parked {
  opacity: 0;
  visibility: hidden;
  pointer-events: none;
}

/* 压住可交互控件或首屏正文块（is-dodging）：不挪位、不隐藏，只降到低透明度
   并让出指针——按钮和文字优先。位置保持不变，用户手动拖出来的落点不会被
   重置；重叠一消失就恢复原样。拖拽中不做退让，避免松手瞬间闪一下。 */
.desktop-pet.is-dodging:not(.is-parked):not(.is-occluded):not(.is-dragging) {
  pointer-events: none;
}

/* 透明度只压视觉层，把手保持清晰：根节点若整体降透明度，把手会跟着一起淡到看不清。 */
.desktop-pet.is-dodging:not(.is-parked):not(.is-occluded):not(.is-dragging)
  > :not(.desktop-pet__handle) {
  opacity: 0.28;
}

/* 让位把手：整只让出指针时，这里是唯一还能抓住的一小块（拖走即解除遮挡）。
   只保留指针事件，不做吸附点计算。 */
.desktop-pet__handle {
  position: absolute;
  top: var(--sp-1);
  right: var(--sp-1);
  z-index: var(--layer-pet-menu);
  width: 18px;
  height: 18px;
  padding: 0;
  border: 1px solid var(--accent);
  border-radius: var(--radius-pill);
  background: var(--bg-elevated);
  box-shadow: 0 0 0 3px var(--bg-surface);
  cursor: grab;
}

.desktop-pet.is-dodging:not(.is-parked):not(.is-occluded) .desktop-pet__handle {
  pointer-events: auto;
}

.desktop-pet.is-dragging .desktop-pet__handle { cursor: grabbing; }

/* 3D 容器 */
.desktop-pet__3d {
  width: var(--pet-w, 168px);
  height: var(--pet-h, 186px);
  position: relative;
  background: transparent;
  filter: drop-shadow(0 6px 12px color-mix(in srgb, var(--text) 25%, transparent));
}

/* 画布在首帧真正画完之前保持完全透明：Three 的 WebGL 缓冲若在
   未完成清屏/着色前被合成，会呈现为不透明色块（运行时截图实测）。
   由 DesktopPet 的 onFirstFrame → is-3d 才允许显示。 */
.desktop-pet__3d :deep(canvas) {
  background: transparent !important;
  background-color: transparent !important;
  opacity: 0;
}
/* 画布可见后，拖拽/点击手势归外层（拖桌宠、点它互动），
   画布自身只负责渲染 —— 否则一次拖动会同时转动模型和挪动桌宠。
   视线跟随仍由 window 级 mousemove → lookAt 驱动，不依赖 canvas 事件。 */
.desktop-pet__3d.is-3d :deep(canvas) {
  background: transparent !important;
  background-color: transparent !important;
  opacity: 1;
  pointer-events: none;
  transition: opacity var(--dur-fast) var(--ease-standard);
}

/* 未就绪前的加载态：一层半透明的宠物剪影脉冲，而不是不透明色块。 */
.desktop-pet__3d.is-loading::after {
  content: '';
  position: absolute;
  inset: 22% 24% 10%;
  border-radius: 46% 46% 42% 42%;
  background: color-mix(in srgb, var(--accent) 18%, transparent);
  animation: pet-loading-pulse var(--dur-ambient-1600) var(--ease-in-out) infinite; /* 美术节奏，不参与主题动效 */
}
@keyframes pet-loading-pulse {
  0%, 100% { opacity: 0.35; transform: scale(0.98); }
  50% { opacity: 0.65; transform: scale(1.01); }
}

/* 纯 CSS 兜底形态（三维 + 矢量都不可用）：无外部资源、无 WebGL 依赖。 */
.desktop-pet__3d.is-css::before {
  content: '';
  position: absolute;
  inset: 16% 18% 8%;
  border-radius: 50% 50% 44% 44%;
  background:
    radial-gradient(circle at 34% 44%, var(--text) 0 4%, transparent 5%),
    radial-gradient(circle at 66% 44%, var(--text) 0 4%, transparent 5%),
    radial-gradient(ellipse at 50% 34%, color-mix(in srgb, var(--accent) 55%, transparent), color-mix(in srgb, var(--accent) 20%, transparent) 62%, transparent 72%);
  opacity: 0.9;
}
.desktop-pet__3d.is-css::after {
  content: '';
  position: absolute;
  left: 22%;
  right: 22%;
  bottom: 8%;
  height: 8%;
  border-radius: 50%;
  background: color-mix(in srgb, var(--text) 18%, transparent);
}

/* 三维场景自带落地阴影；再叠一层 CSS drop-shadow 会让画布每帧多一次
   离屏滤镜（168×186 也要重算整块 alpha），故三维态关掉这条。 */
.desktop-pet__3d.is-3d {
  filter: none;
}

/* R1 诚实降级：无 WebGL 时的 CSS 2.5D —— 呼吸/眨眼用 CSS 动画，不假装 3D */
.desktop-pet__3d.is-2d {
  background:
    radial-gradient(circle at 50% 42%, color-mix(in srgb, var(--accent) 16%, transparent), transparent 70%);
  animation: pet2dBreathe var(--dur-ambient-2800) var(--ease-in-out) infinite; /* 美术节奏，不参与主题动效 */
}
@keyframes pet2dBreathe {
  0%, 100% { transform: scaleY(1) scaleX(1); }
  50% { transform: scaleY(0.97) scaleX(1.02); }
}
@media (prefers-reduced-motion: reduce) {
  .desktop-pet__3d.is-2d { animation: none; }
}

/* 图片皮肤翻转 */
.desktop-pet.is-flipped .desktop-pet__img {
  transform: scaleX(-1);
}

.desktop-pet__img {
  display: block;
  height: 100px;
  width: auto;
  object-fit: contain;
  filter: drop-shadow(0 4px 12px color-mix(in srgb, var(--text) 35%, transparent));
  -webkit-user-drag: none;
  transform-origin: bottom center;
  transition: transform var(--dur-base) var(--ease-out);
}

/* 专属立绘是竖构图（1773×2364），100px 会显得过小；单独给一档高度并限宽。 */
.desktop-pet.is-image .desktop-pet__img {
  height: 138px;
  max-width: 112px;
  border-radius: var(--radius-lg);
}

/* ── 编排脉冲条（只显示非零计数；无信号时节点不存在） ── */
.pet-pulse {
  background: color-mix(in srgb, var(--bg-surface) 92%, transparent);
  border: 1px solid var(--border);
  border-radius: var(--radius-pill);
  bottom: 0;
  color: var(--text-dim);
  cursor: pointer;
  font-size: var(--fs-2xs);
  font-variant-numeric: tabular-nums;
  line-height: 1.4;
  max-width: calc(var(--pet-w, 168px) - 8px);
  overflow: hidden;
  padding: 1px 7px;
  position: absolute;
  right: 4px;
  text-overflow: ellipsis;
  white-space: nowrap;
  z-index: var(--layer-pet-menu);
}

.pet-pulse:hover {
  border-color: color-mix(in srgb, var(--accent) 45%, var(--border));
  color: var(--text);
}

/* ── 情绪气泡 ──
   绝对定位在舞台上方：气泡出现/消失不得改变桌宠容器的实际高度，
   否则底部会向下长出一截、正好压住输入框（真实截图实测 186 → 217px）。 */
.pet-bubble {
  position: absolute;
  bottom: calc(100% + 2px);
  left: 50%;
  transform: translateX(-50%);
  background: var(--bg-surface);
  border: 1px solid var(--border);
  border-radius: var(--radius-lg);
  font-size: var(--fs-md);
  padding: 1px 7px;
  white-space: nowrap;
  animation: bubble-pop var(--dur-enter) var(--ease-out);
}

@keyframes bubble-pop {
  0% { transform: translateX(-50%) scale(0); opacity: 0; }
  70% { transform: translateX(-50%) scale(1.15); }
  100% { transform: translateX(-50%) scale(1); opacity: 1; }
}

/* ── 粒子 ── */
.pet-particles {
  pointer-events: none;
  position: absolute;
  inset: 0;
  overflow: visible;
}
.pet-particle {
  position: absolute;
  bottom: 60%;
  font-size: var(--fs-sm);
  animation: particle-float var(--dur-ambient-1500) var(--ease-out) forwards; /* motion-allow: particle cadence; 美术节奏，不参与主题动效 */
  pointer-events: none;
}
@keyframes particle-float {
  0% { transform: translateY(0) scale(0.5); opacity: 1; }
  100% { transform: translateY(-50px) rotate(30deg) scale(1.2); opacity: 0; }
}

/* ── 右键菜单 ── */
.pet-menu {
  position: absolute;
  bottom: 100%;
  left: 50%;
  transform: translateX(-50%);
  display: flex;
  flex-direction: column;
  gap: 2px;
  background: var(--bg-surface);
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  box-shadow: 0 4px 16px color-mix(in srgb, var(--text) 15%, transparent);
  padding: 4px;
  margin-bottom: 6px;
  z-index: var(--layer-pet-menu);
  min-width: 90px;
}
.pet-menu button {
  background: none;
  border: none;
  border-radius: var(--radius-xs);
  cursor: pointer;
  font-size: var(--fs-xs);
  padding: 5px 10px;
  text-align: left;
  white-space: nowrap;
  color: var(--text);
}
.pet-menu button:hover {
  background: color-mix(in srgb, var(--accent, cornflowerblue) 15%, transparent);
}

/* ── 图片皮肤的 3D 透视动画（3D 桌宠由 Three.js 自行渲染动画，不应用 CSS 关键帧） ── */
.is-idle .desktop-pet__img {
  animation: pet-bob var(--dur-ambient-3200) var(--ease-in-out) infinite; /* 美术节奏，不参与主题动效 */
}
@keyframes pet-bob {
  0%, 100% { transform: translateY(0) rotateY(0deg); }
  50% { transform: translateY(-6px) rotateY(8deg); }
}
.is-idle.is-flipped .desktop-pet__img {
  animation: pet-bob-flip var(--dur-ambient-3200) var(--ease-in-out) infinite; /* 美术节奏，不参与主题动效 */
}
@keyframes pet-bob-flip {
  0%, 100% { transform: translateY(0) rotateY(180deg); }
  50% { transform: translateY(-6px) rotateY(172deg); }
}

.is-walk .desktop-pet__img {
  animation: pet-walk 0.4s var(--ease-in-out) infinite; /* 美术节奏，不参与主题动效 */
}
@keyframes pet-walk {
  0%, 100% { transform: translateY(0) rotateY(0deg) rotateZ(-3deg); }
  50% { transform: translateY(-5px) rotateY(15deg) rotateZ(3deg); }
}
.is-walk.is-flipped .desktop-pet__img {
  animation: pet-walk-flip 0.4s var(--ease-in-out) infinite; /* 美术节奏，不参与主题动效 */
}
@keyframes pet-walk-flip {
  0%, 100% { transform: translateY(0) rotateY(180deg) rotateZ(-3deg); }
  50% { transform: translateY(-5px) rotateY(165deg) rotateZ(3deg); }
}

.is-spin .desktop-pet__img {
  animation: pet-spin-3d var(--dur-ambient-1100) linear infinite; /* 美术节奏，不参与主题动效 */
}
@keyframes pet-spin-3d {
  0% { transform: rotateY(0deg); }
  100% { transform: rotateY(360deg); }
}

.is-dance .desktop-pet__img {
  animation: pet-dance-3d var(--dur-ambient-500) var(--ease-in-out) infinite; /* 美术节奏，不参与主题动效 */
}
@keyframes pet-dance-3d {
  0%, 100% { transform: translateY(0) rotateY(-15deg) rotateZ(-8deg) scale(1); }
  25% { transform: translateY(-10px) rotateY(15deg) rotateZ(8deg) scale(1.05); }
  50% { transform: translateY(-4px) rotateY(-10deg) rotateZ(-5deg) scale(1); }
  75% { transform: translateY(-12px) rotateY(20deg) rotateZ(6deg) scale(1.08); }
}

.is-excited .desktop-pet__img {
  animation: pet-excited-3d 0.35s var(--ease-in-out) infinite; /* 美术节奏，不参与主题动效 */
}
@keyframes pet-excited-3d {
  0%, 100% { transform: translateY(0) rotateY(0deg) scale(1); }
  50% { transform: translateY(-8px) rotateY(20deg) scale(1.08); }
}

.is-sleep .desktop-pet__img {
  animation: pet-sleep var(--dur-ambient-2800) var(--ease-in-out) infinite; /* 美术节奏，不参与主题动效 */
  opacity: 0.85;
}
@keyframes pet-sleep {
  0%, 100% { transform: translateY(2px) scale(0.97); }
  50% { transform: translateY(0) scale(1); }
}

.is-work .desktop-pet__img {
  animation: pet-work-3d var(--dur-pulse) var(--ease-in-out) infinite; /* 工作循环：与 --dur-pulse（1.8s）同义 */
}
@keyframes pet-work-3d {
  0%, 100% { transform: translateY(0) rotateY(-5deg) rotateZ(-2deg); }
  50% { transform: translateY(-3px) rotateY(5deg) rotateZ(2deg); }
}

.is-think .desktop-pet__img {
  animation: pet-think-3d var(--dur-ambient-2000) var(--ease-in-out) infinite; /* 美术节奏，不参与主题动效 */
}
@keyframes pet-think-3d {
  0%, 100% { transform: rotateY(-8deg) rotateZ(-3deg) translateY(0); }
  50% { transform: rotateY(8deg) rotateZ(3deg) translateY(-2px); }
}

.is-sad .desktop-pet__img {
  animation: pet-sad var(--dur-ambient-2000) var(--ease-in-out) infinite; /* 美术节奏，不参与主题动效 */
  opacity: 0.7;
}
@keyframes pet-sad {
  0%, 100% { transform: translateY(2px) rotateX(5deg) rotateZ(-2deg); }
  50% { transform: translateY(4px) rotateX(10deg) rotateZ(2deg); }
}

.is-celebrate .desktop-pet__img {
  animation: pet-celebrate-3d var(--dur-ambient-600) var(--ease-in-out) infinite; /* 美术节奏，不参与主题动效 */
}
@keyframes pet-celebrate-3d {
  0% { transform: translateY(0) scale(1) rotateY(0deg); }
  25% { transform: translateY(-14px) scale(1.1) rotateY(-20deg) rotateZ(-10deg); }
  50% { transform: translateY(-6px) scale(1.05) rotateY(0deg); }
  75% { transform: translateY(-14px) scale(1.1) rotateY(20deg) rotateZ(10deg); }
  100% { transform: translateY(0) scale(1) rotateY(0deg); }
}

.is-petted .desktop-pet__img {
  animation: pet-bounce var(--dur-enter) var(--ease-out) 2 !important;
}
@keyframes pet-bounce {
  0%, 100% { transform: translateY(0); }
  50% { transform: translateY(-14px); }
}

/* ── PSI 意识气泡 ── */
.pet-bubble--psi {
  /* 与普通情绪气泡同时出现时向上错开，避免绝对定位后互相覆盖 */
  bottom: calc(100% + 34px);
  border-color: color-mix(in srgb, var(--accent) 60%, transparent);
  color: var(--accent);
  font-weight: 600;
  white-space: nowrap;
}

/* ── PSI 八维情绪面板 ── */
.psi-panel {
  position: absolute;
  bottom: 100%;
  left: 50%;
  transform: translateX(-50%);
  width: 210px;
  background: var(--bg-surface);
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  box-shadow: 0 8px 28px color-mix(in srgb, var(--text) 20%, transparent);
  padding: 10px 12px;
  margin-bottom: 8px;
  z-index: var(--layer-pet-menu);
  font-size: var(--fs-2xs);
  color: var(--text);
}
.psi-panel__head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  font-weight: 700;
  font-size: var(--fs-xs);
  margin-bottom: 2px;
}
.psi-panel__phi {
  color: var(--accent);
  font-variant-numeric: tabular-nums;
}
.psi-panel__phase {
  color: var(--text-dim);
  margin-bottom: 8px;
  font-size: var(--fs-2xs);
}
.psi-panel__bars {
  display: flex;
  flex-direction: column;
  gap: 4px;
}
.psi-panel__bar-row {
  display: flex;
  align-items: center;
  gap: 6px;
}
.psi-panel__bar-label {
  width: 74px;
  flex: none;
  text-transform: capitalize;
}
.psi-panel__bar-track {
  flex: 1;
  height: 6px;
  border-radius: var(--radius-xs);
  background: color-mix(in srgb, var(--text) 14%, transparent);
  overflow: hidden;
}
.psi-panel__bar-fill {
  height: 100%;
  border-radius: var(--radius-xs);
  background: linear-gradient(90deg, var(--info), var(--accent));
  transition: width var(--dur-base) var(--ease-out);
}
.psi-panel__bar-val {
  width: 30px;
  text-align: right;
  color: var(--text-dim);
  font-variant-numeric: tabular-nums;
}
.pet-menu__psi {
  border-top: 1px solid var(--border) !important;
  color: var(--accent) !important;
  font-weight: 600;
}

@media (prefers-reduced-motion: reduce) {
  .desktop-pet__img { animation: none !important; }
}
</style>
