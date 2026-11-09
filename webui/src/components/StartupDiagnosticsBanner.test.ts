// @vitest-environment happy-dom
import { createApp, nextTick, type App } from 'vue'
import { createI18n } from 'vue-i18n'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import StartupDiagnosticsBanner from './StartupDiagnosticsBanner.vue'

const i18n = createI18n({
  legacy: false,
  locale: 'en',
  missingWarn: false,
  fallbackWarn: false,
  messages: {
    en: {
      startupDiagnostics: {
        title: 'Model settings were reset at startup',
        body: 'The model configuration file (models.json) could not be read or was corrupted.',
        advice: 'Restore from the backup or reconfigure your models.',
        dismiss: 'Dismiss',
      },
    },
  },
})

let app: App | null = null
let host: HTMLElement

type Invoke = (command: string) => Promise<unknown>

function mount(invoke?: Invoke): void {
  if (invoke) {
    ;(window as unknown as Record<string, unknown>).__TAURI__ = { core: { invoke } }
  }
  host = document.createElement('div')
  document.body.appendChild(host)
  app = createApp(StartupDiagnosticsBanner)
  app.use(i18n)
  app.mount(host)
}

/** 冲掉 onMounted 里的 `await invoke(...)` 与随后的重渲染。 */
async function flush(): Promise<void> {
  await new Promise((resolve) => setTimeout(resolve, 0))
  await nextTick()
}

function banner(): Element | null {
  return host.querySelector('[data-testid="startup-diagnostics-banner"]')
}

beforeEach(() => {
  delete (window as unknown as Record<string, unknown>).__TAURI__
})

afterEach(() => {
  app?.unmount()
  app = null
  host?.remove()
  delete (window as unknown as Record<string, unknown>).__TAURI__
})

describe('StartupDiagnosticsBanner', () => {
  it('behaves silently when the command returns an empty array', async () => {
    const invoke = vi.fn<Invoke>().mockResolvedValue([])
    mount(invoke)
    await flush()
    expect(invoke).toHaveBeenCalledWith('app_startup_diagnostics')
    expect(banner()).toBeNull()
  })

  it('renders a dismissible, non-blocking status banner with backend details', async () => {
    const detail = 'models.json 已损坏，原文件已备份到 /tmp/models.corrupt.json'
    const invoke = vi.fn<Invoke>().mockResolvedValue([detail])
    mount(invoke)
    await flush()

    const el = banner()
    expect(el).not.toBeNull()
    expect(el?.getAttribute('role')).toBe('status')
    expect(el?.textContent).toContain('Model settings were reset at startup')
    expect(el?.textContent).toContain(detail)
    expect(el?.textContent).toContain('/tmp/models.corrupt.json')

    const dismiss = host.querySelector('[data-testid="startup-diagnostics-dismiss"]')
    expect(dismiss).not.toBeNull()
    ;(dismiss as HTMLButtonElement).click()
    await nextTick()
    expect(banner()).toBeNull()
  })

  it('stays silent in a plain browser (no Tauri bridge)', async () => {
    mount(undefined)
    await flush()
    expect(banner()).toBeNull()
  })
})
