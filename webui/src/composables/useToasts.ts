import { ref } from 'vue'

export type ToastTone = 'info' | 'ok' | 'warn' | 'danger'

export interface ToastItem {
  id: number
  message: string
  tone: ToastTone
}

const TOAST_DURATION_MS = 5000
/** 错误要读得像事故报告：5 秒读不完（含 stderr 摘录时尤其），给 30 秒。 */
const DANGER_TOAST_DURATION_MS = 30_000
const MAX_TOASTS = 4
/** 剩余时长被暂停/恢复反复扣减后可能为负；0 表示「不再等待，立即消失」。 */
const MIN_REMAINING_MS = 0

// Module-level singleton so any composable or component can raise a toast
// without prop drilling; ToastHost renders the shared queue.
const toasts = ref<ToastItem[]>([])
interface ToastTimer {
  timeout: ReturnType<typeof setTimeout> | null
  startedAt: number
  remaining: number
}
const timers = new Map<number, ToastTimer>()
let nextId = 0

function schedule(id: number) {
  const timer = timers.get(id)
  if (!timer) return
  timer.startedAt = Date.now()
  timer.timeout = setTimeout(() => dismissToast(id), Math.max(MIN_REMAINING_MS, timer.remaining))
}

function dismissToast(id: number) {
  const timer = timers.get(id)
  if (timer?.timeout) clearTimeout(timer.timeout)
  timers.delete(id)
  toasts.value = toasts.value.filter(toast => toast.id !== id)
}

function pushToast(message: string, options: { tone?: ToastTone; duration?: number } = {}) {
  const text = message.trim()
  if (!text) return
  while (toasts.value.length >= MAX_TOASTS) {
    dismissToast(toasts.value[0].id)
  }
  const id = ++nextId
  const tone = options.tone ?? 'info'
  toasts.value = [...toasts.value, { id, message: text, tone }]
  const fallback = tone === 'danger' ? DANGER_TOAST_DURATION_MS : TOAST_DURATION_MS
  timers.set(id, { timeout: null, startedAt: 0, remaining: options.duration ?? fallback })
  schedule(id)
}

/** 悬停/聚焦时暂停倒计时，避免用户还没读完就消失。 */
function pauseToast(id: number) {
  const timer = timers.get(id)
  if (!timer || timer.timeout === null) return
  clearTimeout(timer.timeout)
  timer.timeout = null
  timer.remaining = Math.max(0, timer.remaining - (Date.now() - timer.startedAt))
}

function resumeToast(id: number) {
  const timer = timers.get(id)
  if (!timer || timer.timeout !== null) return
  schedule(id)
}

/** Esc 只关最新一条（LIFO），不把整摞通知一起清掉。 */
function dismissLatestToast() {
  const latest = toasts.value[toasts.value.length - 1]
  if (latest) dismissToast(latest.id)
}

export function useToasts() {
  return {
    toasts,
    pushToast,
    dismissToast,
    pauseToast,
    resumeToast,
    dismissLatestToast,
  }
}
