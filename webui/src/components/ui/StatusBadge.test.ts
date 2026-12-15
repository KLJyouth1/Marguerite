// @vitest-environment happy-dom
import { describe, expect, it } from 'vitest'
import { mount } from '@vue/test-utils'
import StatusBadge from './StatusBadge.vue'

describe('ui StatusBadge', () => {
  it('renders the existing control-pill semantics and text', () => {
    const wrapper = mount(StatusBadge, {
      props: { tone: 'ok', state: 'completed', dot: true },
      slots: { default: 'Completed' },
    })

    expect(wrapper.get('span').classes()).toContain('control-pill')
    expect(wrapper.get('span').classes()).toContain('control-pill--ok')
    expect(wrapper.get('span').attributes('data-state')).toBe('completed')
    expect(wrapper.text()).toContain('Completed')
    expect(wrapper.find('.ui-status-badge__dot').attributes('aria-hidden')).toBe('true')
  })

  it('keeps neutral as the default and does not invent a fill token for text', () => {
    const wrapper = mount(StatusBadge, { slots: { default: 'Queued' } })

    expect(wrapper.classes()).not.toContain('control-pill--queued')
    expect(wrapper.find('.ui-status-badge__dot').exists()).toBe(false)
  })
})
