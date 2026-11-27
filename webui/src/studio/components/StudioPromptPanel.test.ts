// @vitest-environment happy-dom
import { afterEach, describe, expect, it, vi } from 'vitest'
import { createApp, nextTick } from 'vue'
import { createPinia } from 'pinia'
import { createI18n } from 'vue-i18n'
import StudioPromptPanel from './StudioPromptPanel.vue'
import { useStudioStore } from '../store'
import { createProject, normalizeProject, type GenerationJob } from '../model'
import en from '@/locales/en.json'

const host = document.createElement('div')
document.body.appendChild(host)

afterEach(() => {
  host.remove()
})

describe('StudioPromptPanel interrupted jobs', () => {
  it('renders a localized interrupted state and offers a real retry', async () => {
    const pinia = createPinia()
    const store = useStudioStore(pinia)
    const project = normalizeProject(createProject('interrupted'))
    const shot = project.shots[0]
    const job: GenerationJob = {
      id: 'jb_lost',
      shotId: shot.id,
      promptVersionId: shot.activePromptVersionId || '',
      prompt: 'wide shot',
      status: 'interrupted',
      progress: 0,
      attempts: 1,
      errorCode: 'JOB_INTERRUPTED',
      errorMessage: '进程重启：任务已中断，可重试',
      createdAt: '',
      updatedAt: '',
      log: [],
    }
    project.jobs = [job]
    store.project = project
    store.selectedShotId = shot.id
    const retry = vi.spyOn(store, 'retry').mockResolvedValue(undefined)

    const app = createApp(StudioPromptPanel)
    app.use(pinia)
    app.use(createI18n({
      legacy: false,
      locale: 'en',
      messages: { en },
    }))
    app.mount(host)
    await nextTick()

    expect(host.querySelector('.job__state')?.textContent).toContain('Interrupted')
    expect(host.querySelector('.job__state')?.textContent).not.toContain('interrupted')
    const button = Array.from(host.querySelectorAll('button')).find(item => item.textContent?.trim().startsWith('Retry'))
    expect(button).toBeTruthy()
    button!.click()
    await nextTick()
    expect(retry).toHaveBeenCalledWith('jb_lost')
    app.unmount()
  })
})
