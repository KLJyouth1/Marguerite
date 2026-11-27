// @vitest-environment happy-dom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { App } from 'vue'

const mocks = vi.hoisted(() => ({
  invoke: vi.fn(),
  buildChannel: 'public' as 'public' | 'internal',
}))

vi.mock('@/platform', () => ({
  getPlatform: () => ({
    id: 'desktop',
    license: { getBuildChannel: async () => mocks.buildChannel },
  }),
}))

vi.mock('@/utils/tauriBridge', () => ({
  getTauriInvoke: () => mocks.invoke,
}))

const mountedApps: Array<{ app: App; el: HTMLElement }> = []

async function flush(): Promise<void> {
  const { nextTick } = await import('vue')
  for (let index = 0; index < 12; index += 1) await Promise.resolve()
  await nextTick()
  await nextTick()
}

function desktopInvoke(overrides: Record<string, unknown> = {}) {
  return vi.fn(async (command: string) => {
    switch (command) {
      case 'update_recovery_state':
        return { pending: false, completed: false }
      case 'check_for_updates':
        return { available: true, version: '0.2.21', date: '2026-11-02', body: 'Release notes' }
      case 'update_preflight':
        return {
          ok: true,
          available: true,
          currentVersion: '0.2.20',
          latestVersion: '0.2.21',
          checks: [
            { id: 'version', ok: true, detail: '0.2.20 → 0.2.21' },
            { id: 'gateway', ok: true, detail: '版本一致' },
            { id: 'tasks', ok: true, detail: '没有进行中的任务' },
            { id: 'disk', ok: true, detail: '可用 12.0 GB（需要 1.0 GB）' },
            { id: 'write', ok: true, detail: '可写' },
          ],
          blocking: [],
          ...overrides,
        }
      case 'download_update':
        return { ok: true, version: '0.2.21', path: 'C:/updates/Marguerite_0.2.21_x64-setup.exe', bytes: 4096, logPath: 'C:/updates/last-update.log' }
      case 'install_downloaded_update':
        return { ok: false, code: 'install_permission', error: 'Access is denied. (os error 5)', installerPath: 'C:/updates/Marguerite_0.2.21_x64-setup.exe', rollbackAvailable: true }
      case 'export_diagnostics_bundle':
        return { ok: true, path: 'C:/diagnostics/Marguerite-diagnostics.tar', bytes: 2048, entries: ['environment.json', 'config/config.yaml'], excluded: [], collectionErrors: [], truncations: [] }
      case 'open_url':
      case 'reveal_path':
      case 'rollback_update':
      case 'dismiss_update_recovery':
        return { ok: true }
      default:
        return undefined
    }
  })
}

async function mountDialog(): Promise<void> {
  document.body.innerHTML = ''
  const { createApp } = await import('vue')
  const i18n = (await import('@/i18n')).default
  i18n.global.locale.value = 'en'
  const Component = (await import('./UpdateDialog.vue')).default
  const el = document.createElement('div')
  document.body.appendChild(el)
  const app = createApp(Component)
  app.use(i18n)
  app.mount(el)
  mountedApps.push({ app, el })
  await flush()
  await vi.advanceTimersByTimeAsync(5000)
  await flush()
}

function button(testId: string): HTMLButtonElement {
  const found = document.body.querySelector<HTMLButtonElement>(`[data-testid="${testId}"]`)
  expect(found, `missing ${testId}`).toBeTruthy()
  return found!
}

beforeEach(() => {
  vi.useFakeTimers()
  localStorage.clear()
  mocks.buildChannel = 'public'
  mocks.invoke.mockReset()
  mocks.invoke.mockImplementation(desktopInvoke())
})

afterEach(() => {
  while (mountedApps.length) {
    const { app, el } = mountedApps.pop()!
    app.unmount()
    el.remove()
  }
  document.body.innerHTML = ''
  localStorage.clear()
  vi.useRealTimers()
  vi.restoreAllMocks()
})

describe('UpdateDialog update failure paths', () => {
  it('blocks before downloading when disk space is insufficient and names the shortfall', async () => {
    mocks.invoke.mockImplementation(desktopInvoke({
      ok: false,
      blocking: ['disk'],
      checks: [
        { id: 'disk', ok: false, detail: '可用 64.0 MB，至少需要 1.0 GB' },
        { id: 'write', ok: true, detail: '可写' },
      ],
    }))
    await mountDialog()

    button('update-start-preflight').click()
    await flush()

    expect(document.body.textContent).toContain('Not ready to update yet')
    const failed = document.body.querySelector('.update-dialog__check.is-failed')
    expect(failed?.textContent).toContain('Disk space')
    expect(failed?.textContent).toContain('64.0 MB')
    expect(failed?.textContent).toContain('1.0 GB')
    expect(button('update-retry-check')).toBeTruthy()
    // 自检未通过时绝不能调用下载命令。
    expect(mocks.invoke).not.toHaveBeenCalledWith('download_update')
  })

  it('shows an actionable failure when the download fails and exports diagnostics on demand', async () => {
    mocks.invoke.mockImplementation(async (command: string) => {
      if (command === 'download_update') {
        return {
          ok: false,
          code: 'download_failed',
          error: 'network reset by peer',
          installerPath: 'C:/updates/Marguerite_0.2.21_x64-setup.exe',
          logPath: 'C:/updates/last-update.log',
        }
      }
      return desktopInvoke()(command)
    })
    await mountDialog()

    button('update-start-preflight').click()
    await flush()

    expect(document.body.textContent).toContain('Download did not finish')
    expect(document.body.textContent).toContain('network reset by peer')
    expect(button('update-retry')).toBeTruthy()
    expect(button('update-support-channel')).toBeTruthy()
    expect(document.body.textContent).toContain('https://github.com/KLJyouth1/Marguerite/issues')

    button('update-export-diagnostics').click()
    await flush()
    const result = document.body.querySelector('[data-testid="update-diagnostics-result"]')
    expect(result?.textContent).toContain('C:/diagnostics/Marguerite-diagnostics.tar')
    expect(result?.textContent).toContain('2.0 KB')
  })

  it('reports a permission failure at install time and offers rollback', async () => {
    await mountDialog()

    button('update-start-preflight').click()
    await flush()
    button('update-install-now').click()
    await flush()

    expect(document.body.textContent).toContain('No write access to the install folder')
    expect(document.body.textContent).toContain('Access is denied. (os error 5)')
    expect(button('update-retry')).toBeTruthy()
    expect(button('update-rollback')).toBeTruthy()
    expect(document.body.textContent).toContain('C:/updates/Marguerite_0.2.21_x64-setup.exe')

    button('update-rollback').click()
    await flush()
    expect(mocks.invoke).toHaveBeenCalledWith('rollback_update', undefined)
  })

  it('keeps recovery visible as an error when its dismissal cannot be persisted', async () => {
    mocks.invoke.mockImplementation(async (command: string) => {
      if (command === 'update_recovery_state') {
        return { pending: true, completed: false, phase: 'install_failed', failureMessage: 'install failed' }
      }
      if (command === 'dismiss_update_recovery') {
        return { ok: false, error: 'archive is read-only' }
      }
      return desktopInvoke()(command)
    })
    await mountDialog()

    button('update-dismiss-recovery').click()
    await flush()

    expect(mocks.invoke).toHaveBeenCalledWith('dismiss_update_recovery', undefined)
    expect(document.body.textContent).toContain('archive is read-only')
    expect(document.body.querySelector('[data-testid="update-dismiss-recovery"]')).toBeNull()
    expect(document.body.querySelector('.update-dialog')).not.toBeNull()
    expect(document.body.querySelector('[data-testid="update-retry"]')).toBeTruthy()
  })

  it('snapshots the theme and layout before installing', async () => {
    localStorage.setItem('marguerite-theme', 'ink')
    localStorage.setItem('marguerite-locale', 'zh-Hans')
    await mountDialog()

    button('update-start-preflight').click()
    await flush()
    button('update-install-now').click()
    await flush()

    const snapshot = JSON.parse(String(localStorage.getItem('marguerite.update.ui-state')))
    expect(snapshot.values['marguerite-theme']).toBe('ink')
    expect(snapshot.values['marguerite-locale']).toBe('zh-Hans')
  })
})

describe('UpdateDialog internal channel', () => {
  it('issues no update command at all on an internal build', async () => {
    mocks.buildChannel = 'internal'
    await mountDialog()
    await vi.advanceTimersByTimeAsync(60000)
    await flush()

    expect(mocks.invoke).not.toHaveBeenCalled()
    expect(document.body.querySelector('.update-dialog')).toBeNull()
  })
})
