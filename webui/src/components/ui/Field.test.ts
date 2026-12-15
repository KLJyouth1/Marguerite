// @vitest-environment happy-dom
import { describe, expect, it } from 'vitest'
import { mount } from '@vue/test-utils'
import Field from './Field.vue'

describe('ui Field', () => {
  it('associates an explicit label and description with the native input', () => {
    const wrapper = mount(Field, {
      props: {
        id: 'brief-title',
        label: 'Brief title',
        description: 'Shown in the task header.',
      },
    })
    const input = wrapper.get('input')
    const label = wrapper.get('label')

    expect(label.attributes('for')).toBe('brief-title')
    expect(input.attributes('id')).toBe('brief-title')
    expect(input.attributes('aria-describedby')).toBe('brief-title-description')
    expect(wrapper.get('#brief-title-description').text()).toBe('Shown in the task header.')
  })

  it('links errors and preserves caller-provided aria-describedby ids', () => {
    const wrapper = mount(Field, {
      props: {
        id: 'brief-name',
        label: 'Name',
        description: 'Unique within this task.',
        error: 'Name is required.',
      },
      attrs: { 'aria-describedby': 'external-hint' },
    })
    const input = wrapper.get('input')

    expect(input.attributes('aria-invalid')).toBe('true')
    expect(input.attributes('aria-describedby')).toBe(
      'external-hint brief-name-description brief-name-error',
    )
    expect(wrapper.get('#brief-name-error').attributes('role')).toBe('alert')
  })

  it('supports explicit invalid, disabled, required and loading semantics', async () => {
    const wrapper = mount(Field, {
      props: { id: 'brief', label: 'Brief', invalid: true, required: true },
    })

    expect(wrapper.get('input').attributes('aria-invalid')).toBe('true')
    expect(wrapper.get('input').attributes('required')).toBeDefined()

    await wrapper.setProps({ disabled: true, loading: true })
    expect(wrapper.get('input').attributes('disabled')).toBeDefined()
    expect(wrapper.get('input').attributes('aria-busy')).toBe('true')
  })

  it('emits v-model updates through the native input', async () => {
    const wrapper = mount(Field, {
      props: { modelValue: 'Before' },
    })

    await wrapper.get('input').setValue('After')

    expect(wrapper.emitted('update:modelValue')?.[0]).toEqual(['After'])
  })

  it('renders a textarea with the same accessible naming', () => {
    const wrapper = mount(Field, {
      props: { as: 'textarea', id: 'brief-body', label: 'Body', rows: 5 },
    })

    expect(wrapper.find('textarea').exists()).toBe(true)
    expect(wrapper.get('textarea').attributes('rows')).toBe('5')
    expect(wrapper.get('label').attributes('for')).toBe('brief-body')
  })
})
