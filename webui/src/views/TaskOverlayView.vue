<template>
  <!-- WP-C：任务悬浮球（Tauri 独立透明窗口 120×120，label=task-overlay）。
       与 /pet-overlay 同构：无外壳、全透明背景，只渲染一个紧凑球体。
       有运行中任务 → 数量 + 旋转指示；无任务 → 静态小圆点；
       有未读完成提醒 → 脉冲角标（prefers-reduced-motion 下关闭动画）。

       本轮修的是**断链**：以前点击只会 `hideOverlay`（把自己藏掉），
       「点浮球回到对话」这条承诺在代码里根本不存在。现在：
         · 点击球体 → `taskBall.focusConversation`（网关 → TaskBallHost → 壳居中浮窗）；
         · 长按 600ms / 右键 → 原地紧凑菜单（新建任务 / 查看结果(n) / 隐藏浮球）；
         · 全部经 gateway RPC，**不用** `__TAURI__.invoke`（PRD 约束 5）。 -->
  <div
    class="task-overlay"
    data-testid="task-overlay"
    @contextmenu.prevent="onContextMenu"
    @click="onRootClick"
  >
    <!-- 菜单必须落在 120×120 窗口矩形**内**：Tauri 窗口不会为内容让位，
         浮在球外的气泡会被窗口边缘裁掉。故长按后球体原地换成三行紧凑菜单。 -->
    <div
      v-if="menuOpen"
      class="task-overlay__menu"
      data-testid="task-overlay-menu"
      role="menu"
      :aria-label="t('taskBall.title')"
    >
      <button
        type="button"
        class="task-overlay__menu-item"
        role="menuitem"
        data-testid="task-overlay-menu-new"
        @click.stop="onNewTask"
      >{{ t('taskBall.newTask') }}</button>
      <button
        type="button"
        class="task-overlay__menu-item"
        role="menuitem"
        data-testid="task-overlay-menu-result"
        :disabled="unreadCount === 0"
        @click.stop="onOpenResult"
      >{{ t('taskBall.openResult', { count: unreadCount }) }}</button>
      <button
        type="button"
        class="task-overlay__menu-item"
        role="menuitem"
        data-testid="task-overlay-menu-hide"
        @click.stop="onHideBall"
      >{{ t('taskBall.hide') }}</button>
    </div>

    <div
      v-else
      class="task-overlay__ball"
      :class="{ 'is-running': running }"
      data-testid="task-overlay-button"
      role="button"
      tabindex="0"
      :title="t('taskOverlay.hint')"
      :aria-label="ariaLabel"
      @click.stop="onBallClick"
      @keydown.enter.prevent="onBallClick"
      @keydown.space.prevent="onBallClick"
      @pointerdown="onPointerDown"
      @pointerup="cancelLongPress"
      @pointerleave="cancelLongPress"
      @pointercancel="cancelLongPress"
    >
      <span v-if="running" class="task-overlay__count" data-testid="task-overlay-count">{{ count }}</span>
      <span v-else class="task-overlay__dot" data-testid="task-overlay-idle" />
      <!-- 未读完成提醒：脉冲角标（只动 transform/opacity，不触发布局）。
           aria-label 用 notify.done / notify.failed：120×120 的窗口放不下文案，
           但读屏用户必须知道「有任务结束了」而不是「有个点」。 -->
      <span
        v-if="unreadCount > 0"
        class="task-overlay__pulse is-pulsing"
        data-testid="task-overlay-pulse"
        role="img"
        :aria-label="pulseLabel"
        :title="pulseLabel"
      />
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { useRpcStore } from '@/stores/rpc'
import { nextOverlayPollMs } from '@/utils/chat/overlayPoll'

const { t } = useI18n()
const rpc = useRpcStore()

/** 长按判定阈值：短于 600ms 会被当成一次普通点击（要唤浮窗，不能弹菜单）。 */
const LONG_PRESS_MS = 600
const EVENT_DEBOUNCE_MS = 400

/** `taskBall.status` 的一条完成提醒（契约见 docs/plans/2026-11-01-rpc-contract-pin.md §3）。 */
interface TaskBallNotification {
  session: string
  title?: string
  status?: string
  severity?: string
  at?: number
}

interface TaskBallStatusResponse {
  exists?: boolean
  enabled?: boolean
  pending?: number
  notifications?: TaskBallNotification[]
}

const count = ref(0)
const notifications = ref<TaskBallNotification[]>([])
/** 本窗口内已「看过结果」的会话：角标不必等下一次 status 才消。 */
const readSessions = ref<string[]>([])
const menuOpen = ref(false)

const running = computed(() => count.value > 0)
const unread = computed(() =>
  notifications.value.filter(item => item.session && !readSessions.value.includes(item.session)),
)
const unreadCount = computed(() => unread.value.length)
/** 点击球体时优先落在「最近一条提醒」的会话上；没有提醒就交给浮窗自己决定。 */
const focusSessionKey = computed(() => unread.value[0]?.session ?? '')
const ariaLabel = computed(() =>
  running.value ? t('taskBall.aria', { count: count.value }) : t('taskBall.idle'),
)
/** 角标的可读文案：熔断/失败必须与「完成」区分（PRD C4：熔断也要一条 warn 提醒）。 */
const pulseLabel = computed(() => {
  const latest = unread.value[0]
  const failed = latest?.status === 'failed' || latest?.severity === 'warn' || latest?.severity === 'error'
  return failed ? t('taskBall.notify.failed') : t('taskBall.notify.done')
})

let pollTimer: ReturnType<typeof setTimeout> | null = null
let debounceTimer: ReturnType<typeof setTimeout> | null = null
let longPressTimer: ReturnType<typeof setTimeout> | null = null
/** 长按已弹出菜单：抬起时那次点击不能再当成「唤浮窗」。 */
let longPressFired = false
let unsubs: Array<() => void> = []

/* ── 数据：只读 taskBall.status（pending 的口径由网关算好，前端不自己数） ── */
async function refresh(): Promise<void> {
  try {
    await rpc.waitForConnection(8_000)
    const data = await rpc.call<TaskBallStatusResponse>('taskBall.status', {})
    const pending = typeof data?.pending === 'number' && Number.isFinite(data.pending)
      ? Math.max(0, Math.trunc(data.pending))
      : 0
    count.value = pending
    notifications.value = Array.isArray(data?.notifications)
      ? data.notifications.filter(item => Boolean(item) && typeof item.session === 'string' && item.session !== '')
      : []
  } catch {
    // RPC 不可达 / 方法尚未就绪 → 中性空态。不报错、不弹窗、不显示连接状态。
    count.value = 0
    notifications.value = []
  }
}

/**
 * 兜底轮询自我续期：间隔按「有没有任务在跑 / 连没连上」现算，
 * 空闲时放慢到 60 s 而不是撤掉（理由与数字见 `utils/chat/overlayPoll`）。
 */
function schedulePoll(): void {
  if (pollTimer) clearTimeout(pollTimer)
  pollTimer = setTimeout(() => {
    pollTimer = null
    void refresh().finally(schedulePoll)
  }, nextOverlayPollMs(running.value, rpc.isConnected))
}

function scheduleRefresh(): void {
  if (debounceTimer) clearTimeout(debounceTimer)
  debounceTimer = setTimeout(() => {
    debounceTimer = null
    void refresh()
  }, EVENT_DEBOUNCE_MS)
}

/** 发一次 RPC，失败只吞掉（球体上不该出现任何红字：它没有地方摆）。 */
function fireAndForget(method: string, params: Record<string, unknown>): void {
  void Promise.resolve(rpc.call(method, params)).catch(() => {})
}

/* ── 交互 ─────────────────────────────────────────────────────────────── */
function cancelLongPress(): void {
  if (longPressTimer) clearTimeout(longPressTimer)
  longPressTimer = null
}

function onPointerDown(event: PointerEvent): void {
  // 右键由 contextmenu 负责；这里只管左键长按。
  if (event.button !== 0) return
  longPressFired = false
  cancelLongPress()
  longPressTimer = setTimeout(() => {
    longPressTimer = null
    longPressFired = true
    menuOpen.value = true
  }, LONG_PRESS_MS)
}

function onContextMenu(): void {
  cancelLongPress()
  menuOpen.value = true
}

function onRootClick(): void {
  // 点在空白处 = 关闭菜单（菜单项自身都 .stop 了）。
  if (menuOpen.value) menuOpen.value = false
}

/** 点击球体：唤起居中对话浮窗（不再 hideOverlay —— 那正是这轮要修的断链）。 */
function onBallClick(): void {
  if (longPressFired) {
    // 长按抬起：菜单刚打开，别顺手再开一个浮窗。
    longPressFired = false
    return
  }
  const session = focusSessionKey.value
  fireAndForget('taskBall.focusConversation', session ? { session } : {})
}

function onNewTask(): void {
  menuOpen.value = false
  // 不带 session：浮窗自己展示「新建任务」表单。
  fireAndForget('taskBall.focusConversation', {})
}

async function onOpenResult(): Promise<void> {
  const target = unread.value[0]
  menuOpen.value = false
  if (!target) return
  try {
    // 先让网关把这条提醒标为已读（幂等），再请它把这**一条**会话的浮窗端出来。
    // session 由 core 的 `focusConversation` 透传到宿主 `focus_conversation(session)`，
    // 浮窗据此带 `?session=` 直接落在该会话 —— 不需要任何跨窗口交接。
    await rpc.call('taskBall.openResult', { session: target.session })
  } catch {
    // 未获后端确认时保留未读角标，不能把一次失败的打开伪装成已读。
    return
  }
  if (!readSessions.value.includes(target.session)) {
    readSessions.value = [...readSessions.value, target.session]
  }
  fireAndForget('taskBall.focusConversation', { session: target.session })
}

function onHideBall(): void {
  menuOpen.value = false
  // 窗口由宿主（TaskBallHost::hide）真的隐藏，前端只表达意图。
  fireAndForget('taskBall.hide', {})
}

function onKeydown(event: KeyboardEvent): void {
  if (event.key === 'Escape' && menuOpen.value) menuOpen.value = false
}

onMounted(() => {
  // 悬浮窗背景必须完全透明（网关托管的页面，无外壳）
  const html = document.documentElement
  const body = document.body
  html.style.background = 'transparent'
  body.style.background = 'transparent'
  html.style.overflow = 'hidden'
  body.style.overflow = 'hidden'

  window.addEventListener('keydown', onKeydown)
  void refresh().finally(schedulePoll)
  unsubs = [
    rpc.on('sessions.changed', scheduleRefresh),
    rpc.on('task.queued', scheduleRefresh),
    rpc.on('task.running', scheduleRefresh),
    rpc.on('task.succeeded', scheduleRefresh),
    rpc.on('task.failed', scheduleRefresh),
    rpc.on('task.cancelled', scheduleRefresh),
    rpc.on('task.timeout', scheduleRefresh),
  ]
})

onUnmounted(() => {
  if (pollTimer) clearTimeout(pollTimer)
  pollTimer = null
  if (debounceTimer) clearTimeout(debounceTimer)
  debounceTimer = null
  cancelLongPress()
  window.removeEventListener('keydown', onKeydown)
  unsubs.forEach((off) => off())
  unsubs = []
})
</script>

<style scoped>
.task-overlay {
  position: fixed;
  inset: 0;
  display: flex;
  align-items: center;
  justify-content: center;
  background: transparent;
  color: var(--text);
  user-select: none;
  -webkit-user-select: none;
  font-family: var(--font-sans, system-ui);
}

.task-overlay__ball {
  position: relative;
  width: 84px;
  height: 84px;
  border-radius: var(--radius-full);
  display: flex;
  align-items: center;
  justify-content: center;
  background: color-mix(in srgb, var(--bg-surface) 88%, transparent);
  border: 1px solid color-mix(in srgb, var(--text) 12%, transparent);
  box-shadow: var(--shadow-lg);
  cursor: pointer;
  transition: transform var(--dur-fast) var(--ease-out), box-shadow var(--dur-fast) var(--ease-out);
}
.task-overlay__ball:hover {
  transform: scale(1.06);
  box-shadow: var(--shadow-xl);
}
.task-overlay__ball:active {
  transform: scale(0.96);
}
.task-overlay__ball:focus-visible {
  outline: 2px solid color-mix(in srgb, var(--accent) 60%, transparent);
  outline-offset: 3px;
}

/* 运行中：绕球体一圈的旋转指示（仅 transform，不触发布局） */
.task-overlay__ball.is-running::after {
  content: '';
  position: absolute;
  inset: -4px;
  border-radius: var(--radius-full);
  border: 2px solid transparent;
  border-top-color: var(--accent);
  border-right-color: color-mix(in srgb, var(--accent) 40%, transparent);
  animation: task-overlay-spin var(--dur-pulse) linear infinite;
}

.task-overlay__count {
  font-size: var(--fs-lg);
  font-weight: 700;
  line-height: 1;
  color: var(--accent);
  font-variant-numeric: tabular-nums;
}

/* 空闲：静态小圆点（不转动、不呼吸） */
.task-overlay__dot {
  width: 10px;
  height: 10px;
  border-radius: 50%;
  background: color-mix(in srgb, var(--text-muted) 55%, transparent);
}

/* 未读完成提醒：右上角脉冲点（scale + opacity，合成层内完成，不触发重排） */
.task-overlay__pulse {
  position: absolute;
  top: 4px;
  right: 4px;
  width: 12px;
  height: 12px;
  border-radius: var(--radius-full);
  background: var(--accent);
  box-shadow: 0 0 0 2px color-mix(in srgb, var(--bg-surface) 80%, transparent);
}
.task-overlay__pulse.is-pulsing {
  animation: task-overlay-pulse var(--dur-pulse) var(--ease-standard) infinite;
}

/* 菜单：三行紧凑列表，整体落在 120×120 的窗口矩形内 */
.task-overlay__menu {
  display: flex;
  flex-direction: column;
  gap: 4px;
  width: 112px;
  padding: 6px;
  border-radius: var(--radius-md);
  background: color-mix(in srgb, var(--bg-surface) 96%, transparent);
  border: 1px solid color-mix(in srgb, var(--text) 14%, transparent);
  box-shadow: var(--shadow-lg);
}
.task-overlay__menu-item {
  min-height: 30px;
  padding: 0 6px;
  border: 0;
  border-radius: var(--radius-sm);
  background: transparent;
  color: var(--text);
  font: inherit;
  font-size: var(--fs-2xs);
  line-height: 1.2;
  text-align: left;
  cursor: pointer;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.task-overlay__menu-item:hover:not(:disabled) {
  background: color-mix(in srgb, var(--accent) 14%, transparent);
}
.task-overlay__menu-item:disabled {
  color: var(--text-dim);
  cursor: default;
}
.task-overlay__menu-item:focus-visible {
  outline: none;
  box-shadow: var(--focus-ring);
}

@keyframes task-overlay-spin {
  from { transform: rotate(0deg); }
  to { transform: rotate(360deg); }
}

@keyframes task-overlay-pulse {
  0%, 100% { transform: scale(1); opacity: 1; }
  50% { transform: scale(1.35); opacity: 0.55; }
}

/* 尊重系统「减少动态效果」偏好：停转/停脉冲、去过渡，信息仍完整可读 */
@media (prefers-reduced-motion: reduce) {
  .task-overlay__ball {
    transition: none;
  }
  .task-overlay__ball.is-running::after {
    animation: none;
    border-right-color: var(--accent);
  }
  .task-overlay__pulse.is-pulsing {
    animation: none;
  }
  .task-overlay__menu-item {
    transition: none;
  }
}
</style>
