// @vitest-environment happy-dom
import { describe, expect, it, vi } from 'vitest'
import { createI18n } from 'vue-i18n'
import { mount } from '@vue/test-utils'
import StatePanel from './StatePanel.vue'

const i18n = createI18n({
  legacy: false,
  locale: 'en',
  messages: {
    en: {
      shared: {
        loading: 'Loading',
        errorState: { retry: 'Retry' },
      },
    },
  },
})

type PanelProps = InstanceType<typeof StatePanel>['$props']

function mountPanel(props: Partial<PanelProps> = {}) {
  return mount(StatePanel, {
    props: {
      ...props,
      kind: props.kind ?? 'empty',
      title: props.title ?? 'State title',
      description: props.description ?? 'State description',
    },
    global: { plugins: [i18n] },
  })
}

const SEVEN_KINDS = ['loading', 'empty', 'success', 'error', 'disabled', 'permission', 'offline'] as const

describe('ui StatePanel', () => {
  it.each(SEVEN_KINDS)('renders the explicit %s state without dropping copy', (kind) => {
    const wrapper = mountPanel({ kind })
    const panel = wrapper.get(`[data-state="${kind}"]`)

    expect(panel.attributes('data-state')).toBe(kind)
    expect(wrapper.text()).toContain('State title')
    expect(wrapper.text()).toContain('State description')
  })

  it('exposes loading through status and aria-busy while retaining the spinner', () => {
    const wrapper = mountPanel({ kind: 'loading' })

    expect(wrapper.get('[data-state="loading"]').attributes('aria-busy')).toBe('true')
    expect(wrapper.find('[role="status"]').exists()).toBe(true)
    expect(wrapper.find('.loading-spinner').exists()).toBe(true)
    expect(wrapper.find('[role="alert"]').exists()).toBe(false)
  })

  it('does not announce every empty or success render as an alert', () => {
    expect(mountPanel({ kind: 'empty' }).find('[role="alert"]').exists()).toBe(false)
    expect(mountPanel({ kind: 'success' }).find('[role="alert"]').exists()).toBe(false)
  })

  it('uses an alert only for errors and invokes the supplied retry callback', async () => {
    const onRetry = vi.fn()
    const wrapper = mountPanel({ kind: 'error', onRetry })

    expect(wrapper.get('[role="alert"]').text()).toContain('State title')
    await wrapper.get('button').trigger('click')
    expect(onRetry).toHaveBeenCalledTimes(1)
  })

  it('keeps disabled actions inert even when a label is supplied', async () => {
    const wrapper = mountPanel({ kind: 'disabled', actionLabel: 'Apply' })
    const button = wrapper.get('button')

    expect(button.attributes('disabled')).toBeDefined()
    await button.trigger('click')
    expect(wrapper.emitted('action')).toBeUndefined()
  })

  it('emits caller actions for success without owning the operation result', async () => {
    const wrapper = mountPanel({ kind: 'success', actionLabel: 'Continue' })

    await wrapper.get('button').trigger('click')

    expect(wrapper.emitted('action')).toHaveLength(1)
  })

  it('keeps permission and offline as distinct caller-supplied states', () => {
    const permission = mountPanel({
      kind: 'permission',
      title: 'Permission required',
      description: '403: contact an administrator.',
    })
    const offline = mountPanel({
      kind: 'offline',
      title: 'Gateway unreachable',
      description: 'Check the local gateway connection.',
    })

    expect(permission.get('[data-state="permission"]').text()).toContain('403')
    expect(permission.find('[data-state="offline"]').exists()).toBe(false)
    expect(offline.get('[data-state="offline"]').text()).toContain('gateway')
    expect(offline.find('[data-state="permission"]').exists()).toBe(false)
  })
})
