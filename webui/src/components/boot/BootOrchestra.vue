<script setup lang="ts">
import { isMotionReduced } from '@/composables/useMotionPreference'
/**
 * Post-mount boot orchestra — continues the CSS splash with a live
 * constellation of agents / subagents / tools. Only runs when splash tier is
 * `full`, once per browser profile (localStorage). Under reduced motion it still
 * honours the min window but renders a frozen (animation-free) frame.
 * Choosing Full again in Appearance clears the seen flag so this can replay.
 *
 * 首启可用性（2026-11-02）：这一层是**非模态**的 —— 只有「跳过 / 继续」两个按钮
 * 接收点击，其余区域 pointer-events: none，动画播放期间下方工作台照常可点。
 * 两个按钮都立即可用（不等网关就绪），最长 BOOT_ORCHESTRA_MAX_MS 自动淡出，
 * 因此不存在「全屏层挡住首屏」的情况。两个按钮都执行同样的「立即进入」，
 * 区别只在语义侧重（跳过开场 / 继续进入），不承诺额外副作用。
 */
import { computed, onMounted, onUnmounted, ref, watch } from 'vue'
import { useRouter } from 'vue-router'
import { useI18n } from 'vue-i18n'
import { useAppStore } from '@/stores/app'
import { useGatewayReadiness } from '@/composables/useGatewayReadiness'
import {
  BOOT_LOG,
  BOOT_NODES,
  BOOT_ORCHESTRA_EXIT_MS,
  BOOT_ORCHESTRA_MAX_MS,
  BOOT_ORCHESTRA_MIN_MS,
  BOOT_ORCHESTRA_SEEN_KEY,
  splashRanThisBoot,
} from './bootSequence'

const { t } = useI18n()
const appStore = useAppStore()
// 初始导航的落点决定本层是否该出现（`/` → `/splash` 时不能叠加）。
const router = useRouter()
// 就绪信号来自 App.vue 提供的唯一 readiness 实例（inject），不新建第二个 RPC 轮询。
const gateway = useGatewayReadiness()

const visible = ref(false)
const exiting = ref(false)
const staticMode = ref(false)
const gatewayReady = ref(false)
const minElapsed = ref(false)
const visibleLogs = ref(0)
const litCount = ref(0)

/** 只有「网关就绪 + 最短展示已满」才算真正 ready，避免抢跑或拖尾。 */
const ready = computed(() => gatewayReady.value && minElapsed.value)

let timers: number[] = []
let onKey: ((e: KeyboardEvent) => void) | null = null
let stopReadyWatch: (() => void) | null = null

function reducedMotion(): boolean {
  return isMotionReduced()
}

function hasSeen(): boolean {
  try {
    return localStorage.getItem(BOOT_ORCHESTRA_SEEN_KEY) === '1'
  } catch {
    return false
  }
}

function markSeen(): void {
  try {
    localStorage.setItem(BOOT_ORCHESTRA_SEEN_KEY, '1')
  } catch {
    /* private mode */
  }
}

function clearTimers(): void {
  for (const id of timers) window.clearTimeout(id)
  timers = []
}

function detachKey(): void {
  if (onKey) {
    window.removeEventListener('keydown', onKey)
    onKey = null
  }
}

function dismiss(): void {
  if (exiting.value || !visible.value) return
  markSeen()
  exiting.value = true
  detachKey()
  const exitMs = reducedMotion() ? 80 : BOOT_ORCHESTRA_EXIT_MS
  timers.push(window.setTimeout(() => {
    visible.value = false
    exiting.value = false
  }, exitMs))
}

/** 当前是否停在路由级启动页（`/splash`）。挂载顺序可能先于 SplashView 的
 *  onMounted，因此不能只靠模块标记；URL 是同一帧就能读到的最强事实。 */
function onSplashRoute(): boolean {
  try {
    return window.location.pathname.replace(/\/+$/, '').endsWith('/splash')
  } catch {
    return false
  }
}

function startSequence(): void {
  if (appStore.bootAnimation !== 'full' || hasSeen()) return
  // 路由级 splash 正在放映时不叠加（首启总预算 ≤3s，叠两层必然超）。
  if (onSplashRoute()) return
  // 首启门控合并（2026-11-02 收口）：同一次启动里 `/splash` 已经播过就不再叠加
  // 这一层，否则 2.3s splash + 2.5s orchestra 会突破「首启 ≤3s」的预算。
  // 下一个 boot（模块状态随页面加载重置）若用户清过 seen 标记，orchestra 仍可单独重播。
  if (splashRanThisBoot()) return
  if (visible.value) return

  clearTimers()
  detachKey()
  stopReadyWatch?.()
  stopReadyWatch = null
  visible.value = true
  exiting.value = false
  // 减少动效时不再整块跳过：仍展示满最短窗口，但画面静止（CSS `.is-static`）。
  staticMode.value = reducedMotion()
  minElapsed.value = false
  gatewayReady.value = gateway.isReady.value
  visibleLogs.value = 0
  litCount.value = 0

  BOOT_NODES.forEach((_, i) => {
    timers.push(window.setTimeout(() => {
      litCount.value = i + 1
    }, 160 + i * 110))
  })

  BOOT_LOG.forEach((line, i) => {
    timers.push(window.setTimeout(() => {
      visibleLogs.value = i + 1
    }, line.delayMs))
  })

  // 最短展示窗口：就绪也不能早于它消失。
  timers.push(window.setTimeout(() => {
    minElapsed.value = true
    if (gatewayReady.value) dismiss()
  }, BOOT_ORCHESTRA_MIN_MS))

  // 最长展示窗口：到点无条件淡出（层本身不拦点击，只留下可观测原因）。
  timers.push(window.setTimeout(() => {
    if (!visible.value || exiting.value) return
    console.warn(
      `[BootOrchestra] auto-dismiss at ${BOOT_ORCHESTRA_MAX_MS}ms before gateway readiness ` +
      `(readiness=${gateway.readiness.value}); entering workspace anyway.`,
    )
    dismiss()
  }, BOOT_ORCHESTRA_MAX_MS))

  // 就绪即进入的前提是「已满最短展示」，否则等到 MIN 定时器再收尾。
  stopReadyWatch = watch(
    () => gateway.isReady.value,
    (isReady) => {
      gatewayReady.value = isReady
      if (isReady && minElapsed.value) dismiss()
    },
    { flush: 'sync' },
  )

  onKey = (e: KeyboardEvent) => {
    // 非模态层：用户可能已经在下方输入框里打字，Enter 不能再被这里抢走，
    // 否则「跳过开场」会和「发送消息」同时发生。Esc 仍可关闭本层。
    const target = e.target as HTMLElement | null
    const editable =
      !!target && (target.tagName === 'INPUT' || target.tagName === 'TEXTAREA' || target.isContentEditable)
    if (editable && e.key === 'Enter') return
    if (e.key === 'Enter' || e.key === 'Escape') dismiss()
  }
  window.addEventListener('keydown', onKey)
}

onMounted(() => {
  // App 挂载时 URL 可能还是 `/control/`，首个 redirect 尚未落定；等 router ready
  // 再决定，才能看到真实落点（`/splash` 时 onSplashRoute 会拦下本层）。
  // 没有 router 的隔离挂载（单测）直接开始，保持原有「挂载即可用」契约。
  if (!router || typeof router.isReady !== 'function') {
    startSequence()
    return
  }
  void router.isReady().catch(() => {}).then(() => startSequence())
})

watch(
  () => appStore.bootAnimation,
  (mode) => {
    if (mode === 'full') startSequence()
  },
)

onUnmounted(() => {
  clearTimers()
  detachKey()
  stopReadyWatch?.()
  stopReadyWatch = null
})

function nodeStyle(angle: number, radius: number): Record<string, string> {
  const rad = (angle * Math.PI) / 180
  const x = 50 + Math.cos(rad) * radius * 42
  const y = 50 + Math.sin(rad) * radius * 42
  return { left: `${x}%`, top: `${y}%` }
}
</script>

<template>
  <Teleport to="body">
    <div
      v-if="visible"
      class="boot-orch"
      :class="{ 'is-exiting': exiting, 'is-static': staticMode }"
      role="dialog"
      data-testid="boot-orch"
      :aria-label="t('boot.orchestraAria')"
    >
      <div class="boot-orch__field" aria-hidden="true">
        <div class="boot-orch__ring" />
        <div class="boot-orch__ring boot-orch__ring--inner" />
        <div
          v-for="(node, i) in BOOT_NODES"
          :key="node.id"
          class="boot-orch__node"
          :class="[`is-${node.kind}`, { 'is-lit': i < litCount }]"
          :style="nodeStyle(node.angle, node.radius)"
        >
          <span class="boot-orch__dot" />
          <span class="boot-orch__label">{{ node.label }}</span>
          <span class="boot-orch__detail">{{ node.detail }}</span>
        </div>
      </div>

      <div class="boot-orch__core">
        <p class="boot-orch__brand">Marguerite</p>
        <p class="boot-orch__tag">{{ t('boot.orchestraTagline') }}</p>
        <div class="boot-orch__bar" aria-hidden="true">
          <span :class="{ 'is-done': ready }" />
        </div>
        <!-- 控件从挂载起就在（不等网关就绪）：1s 内即可见、可点，非模态。 -->
        <div class="boot-orch__actions">
          <button
            type="button"
            class="boot-orch__enter"
            data-testid="boot-orch-continue"
            @click="dismiss"
          >
            {{ t('boot.continue') }}
          </button>
          <button
            type="button"
            class="boot-orch__skip"
            data-testid="boot-orch-skip"
            @click="dismiss"
          >
            {{ t('boot.skip') }}
          </button>
        </div>
        <p class="boot-orch__hint">{{ t('boot.keyHint') }}</p>
      </div>

      <ul class="boot-orch__log" aria-hidden="true">
        <li v-for="line in BOOT_LOG.slice(0, visibleLogs)" :key="line.id">
          <span class="boot-orch__ok">ok</span>{{ line.text }}
        </li>
      </ul>
    </div>
  </Teleport>
</template>

<style scoped>
.boot-orch {
  position: fixed;
  inset: 0;
  z-index: var(--layer-boot);
  display: grid;
  place-items: center;
  overflow: hidden;
  background:
    radial-gradient(ellipse 68% 52% at 50% 40%, color-mix(in srgb, var(--accent) 16%, transparent), transparent 70%),
    var(--bg);
  color: var(--text);
  animation: boot-orch-in var(--dur-enter) var(--ease-out) both;
  /* 非模态：整层不接收指针事件，只有 __actions 里的按钮重新打开。
     这样播放期间下方工作台照常可点，层不再是首屏路障。 */
  pointer-events: none;
}

.boot-orch.is-exiting {
  animation: boot-orch-out var(--dur-enter) var(--ease-in) both;
  pointer-events: none;
}

/* prefers-reduced-motion：仍展示满 10s（由 JS 的 MIN 常量负责），但整块静止。
   这里只关动效，不隐藏内容、不改变时长、不报错。 */
.boot-orch.is-static,
.boot-orch.is-static.is-exiting {
  animation: none;
}
.boot-orch.is-static .boot-orch__ring,
.boot-orch.is-static .boot-orch__dot,
.boot-orch.is-static .boot-orch__bar > span,
.boot-orch.is-static .boot-orch__log > li {
  animation: none;
}
.boot-orch.is-static .boot-orch__node,
.boot-orch.is-static .boot-orch__enter,
.boot-orch.is-static .boot-orch__skip,
.boot-orch.is-static .boot-orch__bar > span {
  transition: none;
}
.boot-orch.is-static .boot-orch__bar > span {
  width: 100%;
}
.boot-orch.is-static .boot-orch__log > li {
  opacity: 1;
  transform: none;
}

@media (prefers-reduced-motion: reduce) {
  .boot-orch,
  .boot-orch .boot-orch__ring,
  .boot-orch .boot-orch__dot,
  .boot-orch .boot-orch__bar > span,
  .boot-orch .boot-orch__log > li {
    animation: none;
  }
  .boot-orch .boot-orch__node,
  .boot-orch .boot-orch__enter,
  .boot-orch .boot-orch__skip,
  .boot-orch .boot-orch__bar > span {
    transition: none;
  }
  .boot-orch .boot-orch__log > li {
    opacity: 1;
    transform: none;
  }
}

.boot-orch__field {
  position: absolute;
  width: min(560px, 92vw);
  height: min(560px, 92vw);
  top: 48%;
  left: 50%;
  transform: translate(-50%, -54%);
}

.boot-orch__ring {
  position: absolute;
  inset: 10%;
  border-radius: var(--radius-full);
  border: 1px solid color-mix(in srgb, var(--text) 10%, transparent);
  animation: boot-orch-spin calc(var(--dur-pulse) * 5) linear infinite;
}

.boot-orch__ring--inner {
  inset: 26%;
  opacity: 0.65;
  animation-direction: reverse;
  animation-duration: calc(var(--dur-pulse) * 3.6);
}

.boot-orch__node {
  position: absolute;
  transform: translate(-50%, -50%) scale(0.85);
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 2px;
  opacity: 0.2;
  transition:
    opacity var(--dur-enter) var(--ease-out),
    transform var(--dur-enter) var(--ease-spring);
}

.boot-orch__node.is-lit {
  opacity: 1;
  transform: translate(-50%, -50%) scale(1);
}

.boot-orch__dot {
  width: 11px;
  height: 11px;
  border-radius: var(--radius-full);
  background: var(--accent);
  box-shadow: 0 0 0 5px color-mix(in srgb, var(--accent) 16%, transparent);
  animation: boot-orch-pulse var(--dur-pulse) linear infinite;
}

.boot-orch__node.is-subagent .boot-orch__dot { background: var(--ok, var(--accent)); box-shadow: 0 0 0 5px color-mix(in srgb, var(--ok, var(--accent)) 16%, transparent); }
.boot-orch__node.is-tool .boot-orch__dot { background: var(--info, var(--accent)); box-shadow: 0 0 0 5px color-mix(in srgb, var(--info, var(--accent)) 16%, transparent); }
.boot-orch__node.is-memory .boot-orch__dot,
.boot-orch__node.is-retrieval .boot-orch__dot,
.boot-orch__node.is-knowledge .boot-orch__dot { background: var(--warn, var(--accent)); box-shadow: 0 0 0 5px color-mix(in srgb, var(--warn, var(--accent)) 16%, transparent); }

.boot-orch__label {
  font-family: var(--font-mono);
  font-size: var(--fs-2xs);
  letter-spacing: 0.14em;
  text-transform: uppercase;
  color: var(--text);
  white-space: nowrap;
}

.boot-orch__detail {
  font-size: var(--fs-2xs);
  color: var(--text-dim);
  white-space: nowrap;
}

.boot-orch__core {
  position: relative;
  z-index: 2;
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: var(--sp-3);
  text-align: center;
  pointer-events: none;
}

.boot-orch__brand {
  margin: 0;
  font-family: var(--font-display);
  font-size: clamp(2rem, 1.4rem + 2.4vw, 3rem);
  font-weight: 700;
  letter-spacing: 0.02em;
  line-height: 1;
}

.boot-orch__tag {
  margin: 0;
  max-width: 36ch;
  font-size: var(--fs-sm);
  color: var(--text-muted);
}

.boot-orch__bar {
  width: 180px;
  height: 3px;
  margin-top: var(--sp-2);
  border-radius: var(--radius-pill);
  overflow: hidden;
  background: color-mix(in srgb, var(--text) 10%, transparent);
}

.boot-orch__bar > span {
  display: block;
  height: 100%;
  width: 38%;
  border-radius: var(--radius-pill);
  background: var(--accent);
  animation: boot-orch-slide var(--dur-pulse) linear infinite;
  transform-origin: left center;
}

.boot-orch__bar > span.is-done {
  width: 100%;
  animation: none;
}

/* 非模态层的唯一可点区域：容器接管指针事件，两个按钮从挂载起即可用。 */
.boot-orch__actions {
  display: flex;
  align-items: center;
  gap: var(--sp-3);
  margin-top: var(--sp-3);
  pointer-events: auto;
}

.boot-orch__enter {
  min-height: 36px;
  padding: 0 var(--sp-5);
  border: 1px solid color-mix(in srgb, var(--accent) 45%, transparent);
  border-radius: var(--radius-control);
  background: color-mix(in srgb, var(--accent) 12%, transparent);
  color: var(--accent);
  font-family: var(--font-mono);
  font-size: var(--fs-2xs);
  letter-spacing: 0.22em;
  text-transform: uppercase;
  cursor: pointer;
  transition:
    background var(--dur-fast) var(--ease-standard),
    transform var(--dur-fast) var(--ease-spring);
}

.boot-orch__enter:hover {
  background: color-mix(in srgb, var(--accent) 22%, transparent);
  transform: scale(1.03);
}

.boot-orch__skip {
  min-height: 36px;
  padding: 0 var(--sp-3);
  border: 1px solid transparent;
  border-radius: var(--radius-control);
  background: transparent;
  color: var(--text-muted);
  font-family: var(--font-mono);
  font-size: var(--fs-2xs);
  letter-spacing: 0.18em;
  text-transform: uppercase;
  cursor: pointer;
  transition: color var(--dur-fast) var(--ease-standard);
}

.boot-orch__skip:hover {
  color: var(--text);
}

.boot-orch__hint {
  margin: 0;
  font-family: var(--font-mono);
  font-size: var(--fs-2xs);
  letter-spacing: 0.12em;
  color: var(--text-dim);
}

.boot-orch__log {
  position: absolute;
  left: var(--sp-5);
  bottom: var(--sp-5);
  margin: 0;
  padding: 0;
  display: flex;
  flex-direction: column;
  gap: 4px;
  font-family: var(--font-mono);
  font-size: var(--fs-2xs);
  color: color-mix(in srgb, var(--text) 45%, transparent);
  pointer-events: none;
}

.boot-orch__log > li {
  list-style: none;
  animation: boot-orch-log var(--dur-base) var(--ease-out) both;
}

.boot-orch__ok {
  color: var(--ok, var(--accent));
  margin-right: 6px;
}

@keyframes boot-orch-in {
  from { opacity: 0; }
  to { opacity: 1; }
}

@keyframes boot-orch-out {
  from { opacity: 1; transform: scale(1); }
  to { opacity: 0; transform: scale(1.03); }
}

@keyframes boot-orch-spin {
  to { transform: rotate(360deg); }
}

@keyframes boot-orch-pulse {
  0%, 100% { opacity: 0.75; }
  50% { opacity: 1; }
}

@keyframes boot-orch-slide {
  0% { transform: translateX(-110%); }
  100% { transform: translateX(320%); }
}

@keyframes boot-orch-log {
  from { opacity: 0; transform: translateX(-6px); }
  to { opacity: 1; transform: translateX(0); }
}

@media (max-width: 767.98px) {
  .boot-orch__log,
  .boot-orch__detail {
    display: none;
  }
}
</style>
