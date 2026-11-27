import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { useToasts } from '@/composables/useToasts'

const { toasts, pushToast, dismissToast, pauseToast, resumeToast, dismissLatestToast } = useToasts()

function clearAll() {
  for (const toast of [...toasts.value]) dismissToast(toast.id)
}

describe('useToasts 倒计时', () => {
  beforeEach(() => {
    vi.useFakeTimers()
    clearAll()
  })

  afterEach(() => {
    clearAll()
    vi.useRealTimers()
  })

  it('到点自动消失', () => {
    pushToast('done', { duration: 5000 })
    expect(toasts.value).toHaveLength(1)
    vi.advanceTimersByTime(5000)
    expect(toasts.value).toHaveLength(0)
  })

  it('悬停暂停后不再倒计时，移出后按剩余时长消失', () => {
    pushToast('reading', { duration: 5000 })
    vi.advanceTimersByTime(2000)
    pauseToast(toasts.value[0].id)
    vi.advanceTimersByTime(10_000)
    expect(toasts.value).toHaveLength(1)

    resumeToast(toasts.value[0].id)
    vi.advanceTimersByTime(2999)
    expect(toasts.value).toHaveLength(1)
    vi.advanceTimersByTime(1)
    expect(toasts.value).toHaveLength(0)
  })

  it('Esc 只关闭最新一条', () => {
    pushToast('first', { duration: 5000 })
    pushToast('second', { duration: 5000 })
    dismissLatestToast()
    expect(toasts.value.map(toast => toast.message)).toEqual(['first'])
  })
})
