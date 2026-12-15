<!--
  状态视频动态头像 · AgentAvatar（瓣光系统 Petal & Scale）

  它替代「桌宠」，但不是新的角色，而是**仪表**：一个 96px 以内的圆，只回答一件事
  —— 智能体此刻在做什么。因此：

    · 对外只有 state / size / motion 三个 prop，**零个事件、零个可聚焦元素**；
      没有播放/暂停键、没有切换键、没有进度条（状态只表达质，量交给旁边的文字）。
    · 真实 `<video>` 双缓冲：新视频先 play() 成功、首帧就绪后才淡入，
      旧视频在 600ms 内退到 0 再 pause()，永不出现黑帧。
    · 三档降级（失败 / 低性能 / reduced-motion）统一在 canPlay 判定里收口，
      渲染层不各自判断；静帧 + 状态环是共同退路。
    · **单解码宿主**：`motion="still"` 只出静帧 + 状态环、连 `<video>` 都不挂。
      外壳同屏有侧栏 / 顶栏 / 消息行三处头像位，而一个实例的双缓冲就要占 2 个
      video 元素 —— 所以只有侧栏那一处用 auto，其余一律 still（§8 解码预算 ≤ 2）。

  触发源是真实事件（run 生命周期 / PlanGate 挂起 / 连接断开），由调用方传入。
-->
<template>
  <div
    ref="rootRef"
    class="av"
    :class="[`av--${size}`, stateClass]"
    :style="{ '--av-tone': meta.tone }"
    role="img"
    :aria-label="ariaLabel"
    :data-avatar-state="state"
    :data-avatar-motion="motion"
  >
    <div class="av__frame">
      <!-- 静帧永远先到位：所有降级的共同退路（不出现破图、不出现黑底）。 -->
      <img
        class="av__poster"
        :class="{ 'is-hidden': posterHidden }"
        :src="posterSrc"
        alt=""
        aria-hidden="true"
        draggable="false"
      />
      <!-- 双缓冲：两个常驻槽位轮换，解码并发 ≤ 2。still 模式不挂 video。 -->
      <template v-if="motion === 'auto'">
        <video
          v-for="(slot, index) in slots"
          :key="slot.id"
          :ref="(el) => setVideoRef(el, index)"
          class="av__vid"
          :class="{ 'is-live': slot.live, 'is-out': slot.out }"
          muted
          playsinline
          loop
          :preload="preloadMode"
          aria-hidden="true"
          tabindex="-1"
          @error="onVideoError(index)"
        ></video>
      </template>
    </div>
    <!-- 执行环：只有 working 才出现，1800ms 线性旋转（节拍 = 有进度可等）。 -->
    <span class="av__hair" aria-hidden="true"></span>
  </div>
</template>

<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, reactive, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import {
  AGENT_AVATAR_UNAVAILABLE_KEY,
  avatarPosterUrl,
  avatarStateMeta,
  avatarVideoUrl,
  normalizeAgentAvatarState,
  type AgentAvatarSize,
  type AgentAvatarState,
} from './avatarStates'

const props = withDefaults(
  defineProps<{
    state?: AgentAvatarState
    size?: AgentAvatarSize
    /**
     * `auto` = 本实例是唯一视频解码宿主（侧栏主位）；
     * `still` = 只出静帧 + 状态环，不挂 `<video>`（顶栏 / 消息行等副位）。
     */
    motion?: 'auto' | 'still'
  }>(),
  { state: 'idle', size: 'xs', motion: 'auto' },
)

const { t } = useI18n()

const meta = computed(() => avatarStateMeta(props.state))
const posterSrc = computed(() => avatarPosterUrl(normalizeAgentAvatarState(props.state)))
// idle 立即预取，其余等首屏可见 / 进状态前再拉（见 §8 资源预算）。
const preloadMode = computed(() =>
  normalizeAgentAvatarState(props.state) === 'idle' ? 'auto' : 'metadata',
)
const ariaLabel = computed(() =>
  t('avatar.statusLabel', { state: t(`avatar.state.${meta.value.i18n}`) }),
)

/* ── 双缓冲槽位 ─────────────────────────────────────────────────────── */
interface VideoSlot {
  id: number
  live: boolean
  out: boolean
}

const slots = reactive<VideoSlot[]>([
  { id: 0, live: false, out: false },
  { id: 1, live: false, out: false },
])

const rootRef = ref<HTMLElement | null>(null)
const videoEls: Array<HTMLVideoElement | null> = [null, null]
const posterHidden = ref(false)

function setVideoRef(el: unknown, index: number) {
  videoEls[index] = (el as HTMLVideoElement | null) ?? null
}

/* ── 降级判定（三档统一收口） ───────────────────────────────────────── */
const reduceMotion = ref(false)
const lowPerf = ref(false)
const unavailable = ref(false)
const failCount = ref(0)
const onscreen = ref(true)
const docVisible = ref(true)

/**
 * 低性能判据：核数 ≤ 4 或 deviceMemory ≤ 2。
 * 命中后停播视频，改用静帧 + 呼吸光（环动画降为 opacity，不触发布局）。
 */
function detectLowPerformance(): boolean {
  if (typeof navigator === 'undefined') return false
  const cores = Number(navigator.hardwareConcurrency ?? 0)
  const memory = Number((navigator as Navigator & { deviceMemory?: number }).deviceMemory ?? 0)
  return (cores > 0 && cores <= 4) || (memory > 0 && memory <= 2)
}

const motionOff = computed(() => reduceMotion.value || lowPerf.value || unavailable.value)
// still 实例永远不进入播放分支：静帧 + 状态环，零解码。
const canPlay = computed(
  () => props.motion === 'auto' && !motionOff.value && onscreen.value && docVisible.value,
)

const stateClass = computed(() => ({
  'is-breathing': meta.value.breath && !motionOff.value,
  'is-running': meta.value.running && !motionOff.value,
  'is-failed': unavailable.value,
}))

/* ── 淡入 / 淡出 / 回收 ─────────────────────────────────────────────── */
// 与 tokens-petal.css 的 --mv-dur-fade-out（600ms）和回收延迟（5s）对齐；
// JS 侧用独立常量，避免把 CSS 变量读成字符串再解析（那是运行期解析风险）。
const OUT_FADE_MS = 620
const RECYCLE_MS = 5000

let active = 1
let paintToken = 0
const timers: number[] = []

function later(fn: () => void, ms: number) {
  const id = window.setTimeout(fn, ms)
  timers.push(id)
  return id
}

function clearTimers() {
  while (timers.length) {
    const id = timers.pop()
    if (id !== undefined) window.clearTimeout(id)
  }
}

function pauseSlot(index: number) {
  const video = videoEls[index]
  if (!video) return
  try {
    video.pause()
  } catch {
    /* 播放尚未开始 / 元素已卸载：pause() 抛错不影响降级 */
  }
}

function stopAll() {
  clearTimers()
  slots.forEach((slot, index) => {
    slot.live = false
    slot.out = false
    pauseSlot(index)
  })
  posterHidden.value = false
}

function commit(nextIndex: number, prevIndex: number, token: number) {
  if (token !== paintToken) return
  slots[nextIndex].live = true
  slots[nextIndex].out = false
  slots[prevIndex].live = false
  slots[prevIndex].out = true
  posterHidden.value = true

  // 等淡出走完再停，避免视觉上「被掐断」；随后回收 src（并发解码 ≤ 2）。
  later(() => {
    if (nextIndex !== active) return
    pauseSlot(prevIndex)
  }, OUT_FADE_MS)
  later(() => {
    if (prevIndex === active) return
    const video = videoEls[prevIndex]
    if (!video) return
    video.removeAttribute('src')
    try {
      video.load()
    } catch {
      /* 卸载竞态：忽略 */
    }
  }, OUT_FADE_MS + RECYCLE_MS)
}

function markUnavailable() {
  unavailable.value = true
  try {
    window.localStorage.setItem(AGENT_AVATAR_UNAVAILABLE_KEY, '1')
  } catch {
    /* 隐私模式 / 存储被禁用：本会话仍然按失败降级，只是不落盘 */
  }
}

function fail(index: number) {
  failCount.value += 1
  slots[index].live = false
  slots[index].out = false
  posterHidden.value = false
  // 不弹 toast、不出破图：静帧 + 状态环；连续 2 次失败后本会话不再拉流。
  if (failCount.value >= 2) markUnavailable()
}

function onVideoError(index: number) {
  fail(index)
}

/**
 * 一次「上色 + 换片」。
 * 顺序不可交换：准备 → 着色 → 淡入 → 淡出 → 回收。
 * 若先淡出旧视频再准备新视频，中间必然出现一帧黑底（暗色界面上像闪了一下）。
 */
function paint() {
  const token = ++paintToken
  posterHidden.value = false
  if (!canPlay.value) {
    stopAll()
    return
  }

  const prevIndex = active
  const nextIndex = 1 - active
  active = nextIndex

  const next = videoEls[nextIndex]
  if (!next) return

  const url = avatarVideoUrl(normalizeAgentAvatarState(props.state))
  if (next.getAttribute('src') !== url) {
    next.setAttribute('src', url)
    try {
      next.load()
    } catch {
      return fail(nextIndex)
    }
  }

  const go = () => {
    if (token !== paintToken) return
    let played: Promise<void> | undefined
    try {
      played = next.play() as Promise<void> | undefined
    } catch {
      return fail(nextIndex)
    }
    if (!played || typeof played.then !== 'function') {
      commit(nextIndex, prevIndex, token)
      return
    }
    played
      .then(() => commit(nextIndex, prevIndex, token))
      .catch(() => fail(nextIndex))
  }

  if (next.readyState >= 2) go()
  else next.addEventListener('canplay', go, { once: true })
}

/* ── 生命周期 ───────────────────────────────────────────────────────── */
let mediaQuery: MediaQueryList | null = null
let observer: IntersectionObserver | null = null

function syncReducedMotion(event?: MediaQueryListEvent) {
  reduceMotion.value = event ? event.matches : Boolean(mediaQuery?.matches)
}

function onVisibilityChange() {
  docVisible.value = document.visibilityState !== 'hidden'
}

function markUnavailableFromStorage() {
  try {
    if (window.localStorage.getItem(AGENT_AVATAR_UNAVAILABLE_KEY) === '1') unavailable.value = true
  } catch {
    /* 存储不可用：按「未标记」处理，最多重试一次视频 */
  }
}

onMounted(() => {
  docVisible.value = document.visibilityState !== 'hidden'
  markUnavailableFromStorage()

  if (props.motion === 'still') {
    // 副位实例：不探测性能、不挂 observer、不建 video —— 只出静帧 + 状态环。
    paint()
    return
  }

  lowPerf.value = detectLowPerformance()

  if (typeof window.matchMedia === 'function') {
    mediaQuery = window.matchMedia('(prefers-reduced-motion: reduce)')
    syncReducedMotion()
    mediaQuery.addEventListener?.('change', syncReducedMotion)
  }

  document.addEventListener('visibilitychange', onVisibilityChange)

  // 离开首屏即停：避免 10 条历史消息同时解码。
  if (typeof IntersectionObserver === 'function' && rootRef.value) {
    observer = new IntersectionObserver(
      (entries) => {
        const entry = entries[0]
        if (!entry) return
        onscreen.value = entry.isIntersecting
      },
      { rootMargin: '80px' },
    )
    observer.observe(rootRef.value)
  }

  paint()
})

onBeforeUnmount(() => {
  paintToken += 1
  clearTimers()
  stopAll()
  observer?.disconnect()
  observer = null
  mediaQuery?.removeEventListener?.('change', syncReducedMotion)
  mediaQuery = null
  document.removeEventListener('visibilitychange', onVisibilityChange)
})

watch(() => props.state, () => paint())
watch(canPlay, () => paint())
</script>

<style scoped>
.av {
  position: relative;
  flex: none;
  display: grid;
  place-items: center;
  border-radius: var(--mv-r-pill);
  isolation: isolate;
  /* 调用方可覆写 --av-tone；缺省时跟随模式签名，再退到强调色。 */
  --av-tone: var(--mv-mode-tone, var(--mv-chan-accent));
}

.av--xs { width: var(--mv-avatar-size-xs); height: var(--mv-avatar-size-xs); }
.av--sm { width: var(--mv-avatar-size-sm); height: var(--mv-avatar-size-sm); }
.av--md { width: var(--mv-avatar-size-md); height: var(--mv-avatar-size-md); }
.av--hero { width: var(--mv-avatar-size-hero); height: var(--mv-avatar-size-hero); }

.av__frame {
  position: relative;
  width: 100%;
  height: 100%;
  border-radius: inherit;
  overflow: hidden;
  background: var(--mv-ink-000);
  box-shadow:
    0 0 0 var(--mv-avatar-ring-w) color-mix(in srgb, var(--av-tone) 45%, transparent),
    0 8px 26px -12px color-mix(in srgb, var(--av-tone) 60%, transparent);
  transition: box-shadow var(--mv-dur-base) var(--mv-ease-standard);
}

.av__poster,
.av__vid {
  position: absolute;
  inset: 0;
  width: 100%;
  height: 100%;
  object-fit: cover;
  border-radius: inherit;
}

/* 静帧先到位；新视频首帧就绪后才把它藏起来 —— 永不黑帧。 */
.av__poster {
  opacity: 1;
  transition: opacity var(--mv-dur-fade-out) var(--mv-ease-fade);
}
.av__poster.is-hidden { opacity: 0; }

/* 两条淡入曲线刻意不等长（720 / 600），避免中间「双亮」显得脏。 */
.av__vid {
  opacity: 0;
  transition: opacity var(--mv-dur-fade) var(--mv-ease-fade);
  will-change: opacity;
}
.av__vid.is-live { opacity: 1; }
.av__vid.is-out {
  opacity: 0;
  transition-duration: var(--mv-dur-fade-out);
}

/* 执行环：conic-gradient + mask，不引 SVG 滤镜；只有 working 出现。 */
.av__hair {
  position: absolute;
  inset: -3px;
  border-radius: inherit;
  pointer-events: none;
  background: conic-gradient(
    from 180deg,
    transparent 0 62%,
    color-mix(in srgb, var(--av-tone) 55%, transparent) 78%,
    transparent 92%
  );
  -webkit-mask: radial-gradient(farthest-side, transparent calc(100% - 3px), var(--mv-ink-000) calc(100% - 2px));
  mask: radial-gradient(farthest-side, transparent calc(100% - 3px), var(--mv-ink-000) calc(100% - 2px));
  opacity: 0;
  transition: opacity var(--mv-dur-base);
}

.av.is-running .av__hair {
  opacity: 1;
  animation: av-spin var(--mv-dur-beat) linear infinite;
}

@keyframes av-spin {
  to { transform: rotate(1turn); }
}

/* 待机呼吸：只有「无进度可等」的状态才呼吸，周期 4600ms。 */
.av.is-breathing .av__frame {
  animation: av-breath var(--mv-dur-breath) var(--mv-ease-standard) infinite;
}

@keyframes av-breath {
  0%,
  100% {
    box-shadow:
      0 0 0 var(--mv-avatar-ring-w) color-mix(in srgb, var(--av-tone) 34%, transparent),
      0 8px 22px -14px color-mix(in srgb, var(--av-tone) 40%, transparent);
  }
  50% {
    box-shadow:
      0 0 0 var(--mv-avatar-ring-w) color-mix(in srgb, var(--av-tone) 66%, transparent),
      0 10px 34px -12px color-mix(in srgb, var(--av-tone) 66%, transparent);
  }
}

/* 失败：不出现破图，退回静帧 + 状态色环。 */
.av.is-failed .av__frame {
  box-shadow:
    0 0 0 var(--mv-avatar-ring-w) color-mix(in srgb, var(--av-tone) 30%, transparent),
    inset 0 0 22px -8px color-mix(in srgb, var(--av-tone) 40%, transparent);
}
.av.is-failed .av__vid { display: none; }

/* reduced-motion：不旋转、不呼吸、不掉电；静帧间只做一次短淡入。 */
@media (prefers-reduced-motion: reduce) {
  .av.is-breathing .av__frame,
  .av.is-running .av__hair {
    animation: none;
  }
  .av__vid,
  .av__poster {
    transition-duration: var(--mv-dur-fast);
  }
  .av.is-running .av__hair { opacity: 1; }
}
</style>
