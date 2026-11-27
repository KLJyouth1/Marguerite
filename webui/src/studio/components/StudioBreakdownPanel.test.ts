// @vitest-environment happy-dom
import { beforeEach, describe, expect, it } from 'vitest'
import { createApp, nextTick, type App } from 'vue'
import { createI18n } from 'vue-i18n'
import { createPinia, getActivePinia, setActivePinia } from 'pinia'
import StudioBreakdownPanel from './StudioBreakdownPanel.vue'
import { useStudioStore } from '../store'
import { createProject, normalizeProject } from '../model'
import en from '../../locales/en.json'

function mount(onInspect: (payload: { shotId: string }) => void = () => {}): { app: App; el: HTMLElement } {
  const host = document.createElement('div')
  document.body.appendChild(host)
  const app = createApp({
    components: { StudioBreakdownPanel },
    setup() {
      return { onInspect }
    },
    template: '<StudioBreakdownPanel @inspect="onInspect" />',
  })
  app.use(getActivePinia()!)
  app.use(createI18n({ legacy: false, locale: 'en', messages: { en } }))
  app.mount(host)
  return { app, el: host }
}

describe('StudioBreakdownPanel 拉片', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
    document.body.replaceChildren()
  })

  it('按镜头顺序输出景别、焦段、运镜、动作与质检', async () => {
    const store = useStudioStore()
    const project = normalizeProject(createProject('p'))
    project.shots = [
      {
        ...project.shots[0],
        id: 's2',
        index: 2,
        title: 'Second',
        durationSec: 4,
        action: 'She turns',
        dialogue: 'Listen',
        storyboard: { shot_size: 'CU', angle: 'low', lens_mm_ff: 50 },
        stage: { ...project.shots[0].stage, cameraMove: 'push_in' },
        quality: {
          checks: {
            identity: { status: 'pass' },
            hands: { status: 'fail' },
          },
        },
      },
      {
        ...project.shots[0],
        id: 's1',
        index: 1,
        title: 'First',
        durationSec: 6,
        action: 'Rain',
        dialogue: '',
        storyboard: { shot_size: 'WS', angle: 'eye', lens_mm_ff: 24 },
        stage: { ...project.shots[0].stage, cameraMove: 'static', durationSec: 6 },
      },
    ]
    store.project = project
    const seen: string[] = []
    const { app, el } = mount(payload => seen.push(payload.shotId))
    await nextTick()

    const rows = el.querySelectorAll('tbody tr')
    expect(rows).toHaveLength(2)
    expect(rows[0].textContent).toContain('S1')
    expect(rows[0].textContent).toContain('6s')
    expect(rows[0].textContent).toContain('WS · eye')
    expect(rows[0].textContent).toContain('24mm')
    expect(rows[0].textContent).toContain('Static')
    expect(rows[0].textContent).toContain('Rain')
    expect(rows[1].textContent).toContain('50mm')
    expect(rows[1].textContent).toContain('Push')
    expect(rows[1].textContent).toContain('2/2')

    ;(rows[1].querySelector('.breakdown__jump') as HTMLButtonElement).click()
    await nextTick()
    expect(seen).toEqual(['s2'])
    app.unmount()
  })

  it('时长以参数面板改过的 stage.durationSec 为准，不被建镜初值抢先', async () => {
    const store = useStudioStore()
    const project = normalizeProject(createProject('p'))
    project.shots = [
      {
        ...project.shots[0],
        durationSec: 5,
        stage: { ...project.shots[0].stage, durationSec: 10 },
      },
      {
        ...project.shots[0],
        id: 's2',
        index: 2,
        durationSec: 7,
        stage: { ...project.shots[0].stage, durationSec: 0 },
      },
    ]
    store.project = project
    const { app, el } = mount()
    await nextTick()

    const rows = el.querySelectorAll('tbody tr')
    expect(rows[0].textContent).toContain('10s')
    // 参数面板没给值时才退回建镜初值
    expect(rows[1].textContent).toContain('7s')
    app.unmount()
  })

  it('空项目如实说明没有镜头', async () => {
    const store = useStudioStore()
    const project = normalizeProject(createProject('p'))
    project.shots = []
    store.project = project
    const { app, el } = mount()
    await nextTick()
    expect(el.textContent).toContain('No shots yet')
    app.unmount()
  })
})