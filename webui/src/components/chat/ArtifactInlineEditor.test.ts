// @vitest-environment happy-dom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { createApp, h, nextTick, ref, type App } from 'vue'

import ArtifactInlineEditor from './ArtifactInlineEditor.vue'
import type { ArtifactPayload } from '@/types/rpc'

const apps: App<Element>[] = []
const rpc = {
  supportsMethod: (_method: string) => true,
  markMethodUnavailable: (_method: string) => undefined,
  call: async <T = unknown>(_method: string, _params?: Record<string, unknown>) => ({ ok: true }) as T,
}

function deferred<T>() {
  let resolve!: (value: T) => void
  const promise = new Promise<T>((res) => { resolve = res })
  return { promise, resolve }
}

function textResponse(text: string): Response {
  return {
    ok: true,
    headers: new Headers({ 'Content-Length': String(text.length) }),
    blob: async () => new Blob([text]),
  } as Response
}

async function settle() {
  await Promise.resolve()
  await Promise.resolve()
  await Promise.resolve()
  await nextTick()
}

function mountEditor(initial: ArtifactPayload) {
  const host = document.createElement('div')
  document.body.appendChild(host)
  const current = ref(initial)
  const app = createApp({
    render: () => h(ArtifactInlineEditor, {
      artifact: current.value,
      rpc,
      sessionKey: 'session-1',
      baseOrigin: 'http://localhost',
    }),
  })
  app.mount(host)
  apps.push(app)
  return { host, current }
}

beforeEach(() => {
  vi.stubGlobal('fetch', vi.fn(async () => textResponse('content')))
})

afterEach(() => {
  apps.splice(0).forEach(app => app.unmount())
  document.body.innerHTML = ''
  vi.unstubAllGlobals()
})

describe('ArtifactInlineEditor', () => {
  it('reclassifies the artifact when the editor is reused for another file type', async () => {
    const { host, current } = mountEditor({
      id: 'doc', name: 'note.md', download_url: '/note.md', mime: 'text/markdown',
    })
    await settle()
    expect(host.querySelector('.aie__textarea')).not.toBeNull()

    current.value = {
      id: 'image', name: 'pixel.png', download_url: '/pixel.png', mime: 'image/png',
    }
    await settle()

    expect(host.querySelector('.aie__blocked')).not.toBeNull()
    expect(host.querySelector('.aie__textarea')).toBeNull()
    expect(host.querySelector('.aie')?.getAttribute('data-editable')).toBe('false')
  })

  it('does not let an older read overwrite the newly selected artifact', async () => {
    const oldRead = deferred<Response>()
    const newRead = deferred<Response>()
    const fetchMock = vi.fn((input: RequestInfo | URL) => (
      String(input).includes('/new.md') ? newRead.promise : oldRead.promise
    ))
    vi.stubGlobal('fetch', fetchMock)
    const { host, current } = mountEditor({
      id: 'old', name: 'old.md', download_url: '/old.md', mime: 'text/markdown',
    })

    current.value = {
      id: 'new', name: 'new.md', download_url: '/new.md', mime: 'text/markdown',
    }
    await nextTick()
    newRead.resolve(textResponse('new draft'))
    await settle()
    expect(host.querySelector<HTMLTextAreaElement>('.aie__textarea')?.value).toBe('new draft')

    oldRead.resolve(textResponse('stale draft'))
    await settle()
    expect(host.querySelector<HTMLTextAreaElement>('.aie__textarea')?.value).toBe('new draft')
  })
})
