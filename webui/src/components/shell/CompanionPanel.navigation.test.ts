// @vitest-environment happy-dom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { flushPromises, mount, type VueWrapper } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import { defineComponent, h } from 'vue'

import i18n from '@/i18n'

const invoke = vi.fn()
const routerPush = vi.fn()
const pushToast = vi.fn()

vi.mock('@/utils/tauriBridge', () => ({
  getTauriInvoke: () => invoke,
}))
vi.mock('@/composables/useToasts', () => ({
  useToasts: () => ({ pushToast }),
}))
vi.mock('@/views/CronView.vue', () => ({
  default: defineComponent({ setup: () => () => h('div') }),
}))
vi.mock('@/views/MemoryView.vue', () => ({
  default: defineComponent({ setup: () => () => h('div') }),
}))
vi.mock('@/components/marguerite/DollCompanion.vue', () => ({
  default: defineComponent({ setup: () => () => h('div', { 'data-testid': 'doll-companion' }) }),
}))

import CompanionPanel from './CompanionPanel.vue'
import { handleCompanionNavigate } from '@/app/companionNavigation'

let wrapper: VueWrapper | null = null

beforeEach(() => {
  setActivePinia(createPinia())
  invoke.mockReset()
  routerPush.mockReset()
  pushToast.mockReset()
})

afterEach(() => {
  wrapper?.unmount()
  wrapper = null
  document.body.innerHTML = ''
})

describe('CompanionPanel Mallow navigation integration', () => {
  it('routes the real Mallow button through the native-window handler', async () => {
    invoke.mockResolvedValue({ created: true, visible: true, label: 'mallow-pet' })
    wrapper = mount(CompanionPanel, {
      props: { runningCount: 0, approvalCount: 0 },
      global: { plugins: [i18n] },
    })

    await wrapper.get('[role="tab"]:nth-child(4)').trigger('click')
    const open = wrapper.findAll('button').find(button =>
      button.text().includes(i18n.global.t('companion.openMallow')),
    )
    expect(open).toBeDefined()
    await open!.trigger('click')
    await flushPromises()

    const events = wrapper.emitted('navigate')
    const lastEvent = events?.[events.length - 1]
    expect(lastEvent).toEqual(['/mallow-pet'])

    // App.vue owns this exact wiring. Execute it with the emitted route and a
    // real router-shaped push mock, proving no main-window /mallow-pet push.
    await handleCompanionNavigate(String(lastEvent![0]), { push: routerPush } as never, pushToast)
    expect(invoke).toHaveBeenCalledWith('mallow_pet_show')
    expect(routerPush).not.toHaveBeenCalled()
  })
})
