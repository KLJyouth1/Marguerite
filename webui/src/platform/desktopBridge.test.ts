// @vitest-environment happy-dom
import { afterEach, describe, expect, it, vi } from 'vitest'
import { detectDesktop, installDesktopBridge, invokeDesktop } from './desktopBridge'
import { detectPlatformId } from './capabilities'

interface Bridge {
  getOsLocale: () => Promise<string | undefined>
  getGatewayStatus: () => Promise<{
    url: string
    port: number
    owned: boolean
    status: string
    logPath: string
    error?: string
  }>
  retryStartup: () => Promise<{ ok: boolean; error?: string }>
  chooseProjectDirectory: (request?: { initialPath?: string }) => Promise<{ path: string } | null>
}

function bridge(): Bridge {
  return (window as unknown as { MargueriteDesktop: Bridge }).MargueriteDesktop
}

function installTauri(invoke: (cmd: string, args?: Record<string, unknown>) => Promise<unknown>) {
  ;(window as unknown as { __TAURI__?: unknown }).__TAURI__ = { core: { invoke } }
}

afterEach(() => {
  delete (window as unknown as { __TAURI__?: unknown }).__TAURI__
  delete (window as unknown as { MargueriteDesktop?: unknown }).MargueriteDesktop
  vi.unstubAllGlobals()
  vi.restoreAllMocks()
})

describe('detectDesktop / invokeDesktop（唯一判据）', () => {
  it('reports unavailable outside any desktop API', () => {
    expect(detectDesktop()).toEqual({
      available: false,
      runtime: 'none',
      capabilities: { invoke: false, events: false, windows: false },
    })
    expect(() => invokeDesktop('sidecar_status')).toThrow('desktop bridge unavailable')
  })

  it('detects __TAURI__.core.invoke and forwards command + args', async () => {
    const invoke = vi.fn(async () => ({ ok: true }))
    ;(window as unknown as { __TAURI__?: unknown }).__TAURI__ = { core: { invoke } }

    expect(detectDesktop()).toMatchObject({
      available: true,
      runtime: 'tauri',
      capabilities: { invoke: true },
    })
    await expect(invokeDesktop('license_status', { deviceCode: 'd-1' }))
      .resolves.toEqual({ ok: true })
    expect(invoke).toHaveBeenCalledWith('license_status', { deviceCode: 'd-1' })
  })

  it('detects the legacy __TAURI__.invoke shape', async () => {
    const invoke = vi.fn(async () => null)
    ;(window as unknown as { __TAURI__?: unknown }).__TAURI__ = { invoke }

    expect(detectDesktop().capabilities.invoke).toBe(true)
    await invokeDesktop('sidecar_status')
    // 无参数命令只转发一个实参：Tauri 的签名是 `invoke(cmd, args?)`，
    // 多塞一个 undefined 会让按参数断言的调用方（单测 / 埋点包装）看到幻影实参。
    expect(invoke).toHaveBeenCalledWith('sidecar_status')
  })

  it('detects window.MargueriteDesktop.invoke', async () => {
    const invoke = vi.fn(async () => 'picked')
    ;(window as unknown as { MargueriteDesktop?: unknown }).MargueriteDesktop = { invoke }

    expect(detectDesktop()).toMatchObject({
      available: true,
      runtime: 'tauri',
      capabilities: { invoke: true },
    })
    await expect(invokeDesktop('plugin:dialog|open')).resolves.toBe('picked')
  })

  it('keeps a fixed priority when both APIs exist (native __TAURI__ wins)', async () => {
    const coreInvoke = vi.fn(async () => 'core')
    const bridgeInvoke = vi.fn(async () => 'bridge')
    ;(window as unknown as { __TAURI__?: unknown }).__TAURI__ = { core: { invoke: coreInvoke } }
    ;(window as unknown as { MargueriteDesktop?: unknown }).MargueriteDesktop = { invoke: bridgeInvoke }

    await expect(invokeDesktop('sidecar_status')).resolves.toBe('core')
    expect(coreInvoke).toHaveBeenCalledTimes(1)
    expect(bridgeInvoke).not.toHaveBeenCalled()
  })
})

describe('installDesktopBridge', () => {
  it('is a no-op outside the Tauri shell and keeps the platform as web', () => {
    expect(installDesktopBridge()).toBe(false)
    expect((window as unknown as { MargueriteDesktop?: unknown }).MargueriteDesktop).toBeUndefined()
    expect(detectPlatformId()).toBe('web')
  })

  it('installs the bridge inside the shell so the platform flips to desktop', () => {
    installTauri(async () => null)

    expect(installDesktopBridge()).toBe(true)
    expect(detectPlatformId()).toBe('desktop')
  })

  it('never overwrites a bridge that the shell already provided', () => {
    installTauri(async () => null)
    const existing = { marker: true }
    ;(window as unknown as { MargueriteDesktop?: unknown }).MargueriteDesktop = existing

    expect(installDesktopBridge()).toBe(true)
    expect((window as unknown as { MargueriteDesktop?: unknown }).MargueriteDesktop).toBe(existing)
  })

  it('reports the host locale from the WebView', async () => {
    installTauri(async () => null)
    installDesktopBridge()

    await expect(bridge().getOsLocale()).resolves.toBe(navigator.language || undefined)
  })

  it('maps a running sidecar into a ready gateway status', async () => {
    installTauri(async (cmd) => {
      if (cmd === 'sidecar_status') return { status: 'running', port: 54321, base_url: 'http://127.0.0.1:54321' }
      return null
    })
    installDesktopBridge()

    await expect(bridge().getGatewayStatus()).resolves.toEqual({
      url: 'http://127.0.0.1:54321',
      port: 54321,
      owned: true,
      status: 'ready',
      logPath: '',
    })
  })

  it('surfaces the sidecar log directory so the runtime panel is not stuck at 不可用', async () => {
    installTauri(async (cmd) => {
      if (cmd === 'sidecar_status') return { status: 'running', port: 18790 }
      if (cmd === 'sidecar_log_dir') return 'C:\\Temp\\marguerite-sidecar'
      return null
    })
    installDesktopBridge()

    await expect(bridge().getGatewayStatus()).resolves.toMatchObject({
      status: 'ready',
      logPath: 'C:\\Temp\\marguerite-sidecar',
    })
  })

  it('keeps the gateway status readable when the log directory command is unavailable', async () => {
    installTauri(async (cmd) => {
      if (cmd === 'sidecar_status') return { status: 'running', port: 18790 }
      throw new Error(`Command ${cmd} not allowed by ACL`)
    })
    installDesktopBridge()

    await expect(bridge().getGatewayStatus()).resolves.toMatchObject({
      status: 'ready',
      logPath: '',
    })
  })

  it('treats the gateway serving this page as the active one (Rust-owned, sidecar idle)', async () => {
    // 实机缺陷复现：Rust 引擎托管网关时 sidecar_status 回 idle，
    // 但页面正是从这个网关加载的 —— 必须报 ready，而不是「无活动网关」。
    installTauri(async (cmd) => (cmd === 'sidecar_status' ? { status: 'idle' } : null))
    vi.stubGlobal('fetch', vi.fn(async () => ({
      ok: true,
      json: async () => ({ status: 'ok', version: '0.2.16' }),
    })))
    installDesktopBridge()

    await expect(bridge().getGatewayStatus()).resolves.toMatchObject({
      status: 'ready',
      port: Number(window.location.port) || 0,
    })
    const version = await (window.MargueriteDesktop as unknown as {
      getAppVersion: () => Promise<string | undefined>
    }).getAppVersion()
    expect(version).toBe('0.2.16')
  })

  it('maps a degraded sidecar to an error status instead of pretending it is fine', async () => {
    installTauri(async (cmd) => (cmd === 'sidecar_status' ? { status: 'degraded' } : null))
    installDesktopBridge()

    const status = await bridge().getGatewayStatus()
    expect(status.status).toBe('error')
  })

  it('restarts a dead sidecar through the desktop commands', async () => {
    const calls: string[] = []
    installTauri(async (cmd) => {
      calls.push(cmd)
      if (cmd === 'sidecar_status') return { status: 'failed' }
      if (cmd === 'sidecar_start') return { status: 'running', port: 41000 }
      return null
    })
    installDesktopBridge()

    await expect(bridge().retryStartup()).resolves.toEqual({ ok: true })
    expect(calls).toEqual(['sidecar_status', 'sidecar_stop', 'sidecar_start'])
  })

  it('surfaces a restart failure instead of reporting success', async () => {
    installTauri(async (cmd) => {
      if (cmd === 'sidecar_status') return { status: 'failed' }
      if (cmd === 'sidecar_start') throw new Error('python missing')
      return null
    })
    installDesktopBridge()

    await expect(bridge().retryStartup()).resolves.toEqual({ ok: false, error: 'python missing' })
  })

  it('opens the native directory picker with the documented dialog options', async () => {
    const invoke = vi.fn(async (cmd: string, args?: Record<string, unknown>) => {
      if (cmd === 'plugin:dialog|open') {
        expect(args).toEqual({
          options: { directory: true, multiple: false, defaultPath: 'D:\\work' },
        })
        return 'D:\\work\\chosen'
      }
      return null
    })
    installTauri(invoke)
    installDesktopBridge()

    await expect(bridge().chooseProjectDirectory({ initialPath: 'D:\\work' }))
      .resolves.toEqual({ path: 'D:\\work\\chosen' })
  })

  it('treats a cancelled picker as no selection', async () => {
    installTauri(async () => null)
    installDesktopBridge()

    await expect(bridge().chooseProjectDirectory()).resolves.toBeNull()
  })

  it('declares managed updater so the passive banner stays suppressed on desktop', async () => {
    installTauri(async () => null)
    installDesktopBridge()
    const api = window.MargueriteDesktop as unknown as {
      isAutoUpdateEnabled: () => Promise<boolean>
      isDesktopUpdateManaged: () => Promise<boolean>
    }

    await expect(api.isAutoUpdateEnabled()).resolves.toBe(true)
    await expect(api.isDesktopUpdateManaged()).resolves.toBe(true)
  })

  it('restarts the app after a downloaded update installs successfully', async () => {
    const calls: string[] = []
    installTauri(async (cmd) => {
      calls.push(cmd)
      if (cmd === 'install_downloaded_update') return { ok: true }
      return null
    })
    installDesktopBridge()
    const api = window.MargueriteDesktop as unknown as {
      relaunchToUpdate: () => Promise<{ status: string }>
    }

    await expect(api.relaunchToUpdate()).resolves.toMatchObject({ status: 'applying' })
    expect(calls).toEqual(['install_downloaded_update', 'restart_app'])
  })

  it('allows update progress listener registration to retry after an asynchronous ACL failure', async () => {
    const warn = vi.spyOn(console, 'warn').mockImplementation(() => {})
    const listen = vi.fn()
      .mockRejectedValueOnce(new Error('event listen denied'))
      .mockResolvedValueOnce(() => {})
    installTauri(async () => null)
    ;(window as unknown as { __TAURI__: { event: unknown } }).__TAURI__.event = { listen }
    installDesktopBridge()
    const api = window.MargueriteDesktop as unknown as {
      onUpdateState: (callback: (payload: unknown) => void) => () => void
    }

    const firstOff = api.onUpdateState(() => {})
    await Promise.resolve()
    await Promise.resolve()
    expect(warn).toHaveBeenCalledWith(
      'Desktop update progress listener registration failed',
      expect.objectContaining({ message: 'event listen denied' }),
    )

    const secondOff = api.onUpdateState(() => {})
    expect(listen).toHaveBeenCalledTimes(2)
    secondOff()
    firstOff()
    await Promise.resolve()
    expect(warn).not.toHaveBeenCalledWith(
      'Desktop update progress listener cleanup failed',
      expect.anything(),
    )
  })
})
