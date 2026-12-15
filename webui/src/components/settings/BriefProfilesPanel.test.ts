// @vitest-environment happy-dom
//
// 简报模板面板的接线回归：证明 briefProfile.list / save / remove 三个方法都有
// 真实调用路径，且内置档删除被后端拒绝时原样展示错误码，不伪造成功。
// RPC 用 mock 替换，但面板自身的行为（列表渲染、保存参数、错误文案）走真实代码。

import { beforeEach, describe, expect, it, vi } from 'vitest'
import { flushPromises, mount, type VueWrapper } from '@vue/test-utils'
import BriefProfilesPanel from './BriefProfilesPanel.vue'
import i18n from '@/i18n'

const rpcMock = vi.hoisted(() => ({
  call: vi.fn(),
  supportsMethod: vi.fn(() => true),
  waitForConnection: vi.fn(async () => {}),
}))

vi.mock('@/stores/rpc', () => ({ useRpcStore: () => rpcMock }))

type Handler = (method: string, params?: Record<string, unknown>) => unknown

function respond(handler: Handler): void {
  rpcMock.call.mockImplementation(async (method: string, params?: Record<string, unknown>) =>
    handler(method, params))
}

function buttonByText(wrapper: VueWrapper, label: string) {
  const found = wrapper.findAll('button').find(button => button.text() === label)
  if (!found) throw new Error(`button not found: ${label}`)
  return found
}

function listResult() {
  return {
    ok: true,
    profiles: [
      {
        id: 'brief-default',
        name: 'Task brief · default',
        builtin: true,
        overridden: false,
        sections: [{ id: 'role', content: 'you distill' }],
      },
      {
        id: 'my-brief',
        name: 'Weekly report',
        builtin: false,
        overridden: false,
        sections: [
          { id: 'role', content: 'a' },
          { id: 'task', content: 'b' },
        ],
      },
    ],
  }
}

beforeEach(() => {
  rpcMock.call.mockReset()
  rpcMock.supportsMethod.mockReset()
  rpcMock.supportsMethod.mockReturnValue(true)
  i18n.global.locale.value = 'en'
})

describe('BriefProfilesPanel', () => {
  it('lists templates on mount and marks the built-in one', async () => {
    respond(() => listResult())
    const wrapper = mount(BriefProfilesPanel, { global: { plugins: [i18n] } })
    await flushPromises()

    expect(rpcMock.call).toHaveBeenCalledWith('briefProfile.list', {})
    expect(wrapper.text()).toContain('Task brief · default')
    expect(wrapper.text()).toContain('brief-default')
    expect(wrapper.text()).toContain('Built-in')
    expect(wrapper.text()).toContain('2 section(s)')
  })

  it('sends the trimmed draft as briefProfile.save params', async () => {
    respond((method) => {
      if (method === 'briefProfile.save') return { ok: true, id: 'my-brief' }
      return listResult()
    })
    const wrapper = mount(BriefProfilesPanel, { global: { plugins: [i18n] } })
    await flushPromises()

    const inputs = wrapper.findAll('input[type="text"]')
    await inputs[0].setValue('  my-brief  ')
    await inputs[1].setValue('  Weekly report  ')
    await wrapper.find('textarea').setValue('distill {{user_message}}')

    await buttonByText(wrapper, 'Save template').trigger('click')
    await flushPromises()

    expect(rpcMock.call).toHaveBeenCalledWith(
      'briefProfile.save',
      {
        profile: {
          id: 'my-brief',
          name: 'Weekly report',
          sections: [{ id: 'role', content: 'distill {{user_message}}' }],
        },
      },
      { queue: false },
    )
    expect(wrapper.text()).toContain('Template my-brief saved.')
  })

  it('shows the real gateway error when removing a built-in template', async () => {
    respond((method) => {
      if (method === 'briefProfile.remove') {
        throw Object.assign(new Error('模板 `brief-default` 是内置档，不可删除'), {
          code: 'brief_profile_builtin',
        })
      }
      return listResult()
    })
    const wrapper = mount(BriefProfilesPanel, { global: { plugins: [i18n] } })
    await flushPromises()

    const removeButtons = wrapper.findAll('button').filter(b => b.text() === 'Remove')
    await removeButtons[0].trigger('click')
    await flushPromises()

    expect(rpcMock.call).toHaveBeenCalledWith(
      'briefProfile.remove',
      { id: 'brief-default' },
      { queue: false },
    )
    expect(wrapper.text()).toContain('brief_profile_builtin')
    expect(wrapper.find('[role="alert"]').exists()).toBe(true)
    // 拒绝后不得出现成功提示。
    expect(wrapper.text()).not.toContain('Template brief-default removed.')
  })

  it('removes a user template and refreshes the list', async () => {
    let removed = false
    respond((method) => {
      if (method === 'briefProfile.remove') {
        removed = true
        return { ok: true }
      }
      if (method === 'briefProfile.list') {
        return removed
          ? { ok: true, profiles: [listResult().profiles[0]] }
          : listResult()
      }
      return {}
    })
    const wrapper = mount(BriefProfilesPanel, { global: { plugins: [i18n] } })
    await flushPromises()

    const removeButtons = wrapper.findAll('button').filter(b => b.text() === 'Remove')
    await removeButtons[1].trigger('click')
    await flushPromises()

    expect(rpcMock.call).toHaveBeenCalledWith(
      'briefProfile.remove',
      { id: 'my-brief' },
      { queue: false },
    )
    expect(wrapper.text()).toContain('Template my-brief removed.')
    expect(wrapper.text()).not.toContain('Weekly report')
  })
})
