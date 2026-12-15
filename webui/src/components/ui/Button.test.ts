// @vitest-environment happy-dom
import { afterEach, describe, expect, it } from 'vitest'
import { mount } from '@vue/test-utils'
import Button from './Button.vue'

afterEach(() => {
  document.body.innerHTML = ''
})

describe('ui Button', () => {
  it('renders a native button with shared .btn semantics and slot text', () => {
    const wrapper = mount(Button, { slots: { default: 'Confirm' } })
    const button = wrapper.get('button')

    expect(button.attributes('type')).toBe('button')
    expect(button.classes()).toContain('btn')
    expect(button.classes()).not.toContain('btn--primary')
    expect(button.text()).toContain('Confirm')
  })

  it('maps variants, sizes and capsule shape to existing visual classes', () => {
    const wrapper = mount(Button, {
      props: { variant: 'primary', size: 'sm', shape: 'capsule' },
      slots: { default: 'Save' },
    })

    expect(wrapper.classes()).toContain('btn--primary')
    expect(wrapper.classes()).toContain('btn--sm')
    expect(wrapper.classes()).toContain('ui-btn--pill')
  })

  it('emits click once for an enabled button', async () => {
    const wrapper = mount(Button, { slots: { default: 'Retry' } })

    await wrapper.get('button').trigger('click')

    expect(wrapper.emitted('click')).toHaveLength(1)
    expect(wrapper.emitted('click')?.[0]?.[0]).toBeInstanceOf(MouseEvent)
  })

  it.each(['disabled', 'loading'] as const)('does not emit while %s', async (state) => {
    const wrapper = mount(Button, {
      props: { [state]: true },
      slots: { default: 'Submit' },
    })

    await wrapper.get('button').trigger('click')

    expect(wrapper.emitted('click')).toBeUndefined()
    expect(wrapper.get('button').attributes('disabled')).toBeDefined()
  })

  it('keeps the label visible, exposes aria-busy and restores interaction after loading', async () => {
    const wrapper = mount(Button, {
      props: { loading: true },
      slots: { default: 'Saving' },
    })

    expect(wrapper.text()).toContain('Saving')
    expect(wrapper.get('button').attributes('aria-busy')).toBe('true')

    await wrapper.setProps({ loading: false })

    expect(wrapper.get('button').attributes('aria-busy')).toBeUndefined()
    expect(wrapper.get('button').attributes('disabled')).toBeUndefined()
    await wrapper.get('button').trigger('click')
    expect(wrapper.emitted('click')).toHaveLength(1)
  })

  it('forwards accessible name, title and test id to the native button', () => {
    const wrapper = mount(Button, {
      attrs: {
        'aria-label': 'Confirm brief',
        title: 'Confirm and continue',
        'data-testid': 'confirm-brief',
      },
      slots: { default: 'Confirm' },
    })
    const button = wrapper.get('button')

    expect(button.attributes('aria-label')).toBe('Confirm brief')
    expect(button.attributes('title')).toBe('Confirm and continue')
    expect(button.attributes('data-testid')).toBe('confirm-brief')
  })

  it('supports programmatic focus for enabled buttons but not disabled ones', async () => {
    const enabled = mount(Button, { attachTo: document.body, slots: { default: 'Focus me' } })
    enabled.get('button').element.focus()
    expect(document.activeElement).toBe(enabled.get('button').element)
    enabled.unmount()

    const disabled = mount(Button, {
      attachTo: document.body,
      props: { disabled: true },
      slots: { default: 'Cannot focus' },
    })
    disabled.get('button').element.focus()
    expect(document.activeElement).not.toBe(disabled.get('button').element)
    disabled.unmount()
  })
})
