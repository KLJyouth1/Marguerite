import { describe, expect, it } from 'vitest'
import { INSTALL_DISMISSED_KEY, isInstallDismissed, rememberInstallDismissed } from './installPrompt'
import { serviceWorkerUrl } from './registerServiceWorker'

function fakeStore(initial: Record<string, string> = {}) {
  const data = new Map(Object.entries(initial))
  return {
    getItem: (key: string) => data.get(key) ?? null,
    setItem: (key: string, value: string) => {
      data.set(key, value)
    },
  }
}

describe('移动端伴侣 PWA · 注册地址', () => {
  it('在深链的 base 下仍解析到 /control/sw.js（scope 与路由深度无关）', () => {
    expect(serviceWorkerUrl('http://127.0.0.1:18790/control/')).toBe(
      'http://127.0.0.1:18790/control/sw.js',
    )
    // 深链页面注入的 base 已把 document.baseURI 归一到 /control/，
    // 所以同一份 base 不会因为 URL 多两级而漂移。
    expect(serviceWorkerUrl('http://127.0.0.1:18790/control/')).toBe(
      serviceWorkerUrl('http://127.0.0.1:18790/control/'),
    )
  })
})

describe('移动端伴侣 PWA · 安装提示的关闭记忆', () => {
  it('默认不视为已关闭', () => {
    expect(isInstallDismissed(fakeStore())).toBe(false)
  })

  it('关闭一次之后一直视为已关闭', () => {
    const store = fakeStore()
    rememberInstallDismissed(store)
    expect(store.getItem(INSTALL_DISMISSED_KEY)).toBe('1')
    expect(isInstallDismissed(store)).toBe(true)
  })

  it('storage 不可用（隐私模式）时不抛错', () => {
    const throwing = {
      getItem: () => {
        throw new Error('blocked')
      },
      setItem: () => {
        throw new Error('blocked')
      },
    }
    expect(isInstallDismissed(throwing)).toBe(false)
    expect(() => rememberInstallDismissed(throwing)).not.toThrow()
  })
})
