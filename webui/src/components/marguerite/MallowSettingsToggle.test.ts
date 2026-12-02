// @vitest-environment happy-dom
/**
 * MallowSettingsToggle.test.ts — 设置页 Mallow 桌宠开关。
 *
 * 覆盖：默认开（偏好缺省 true）、开关调真实命令并写偏好、命令失败
 * 不改偏好且原样报错、无 invoke 时只写偏好并明示、存储不可用不谎报。
 *
 * Run: 独立 harness（见 p7-early/harness）。
 */
import { describe, expect, it, vi } from 'vitest'
import { mount } from '@vue/test-utils'
import i18n from '@/i18n'
import MallowSettingsToggle from './MallowSettingsToggle.vue'
import { MALLOW_PET_STORAGE_KEY } from '../../composables/useMallowPet'

/** 组件模板走 t()（i18n 守卫），挂载须带插件；statusText 断言仍是中文常量。 */
function mountToggle(props: Record<string, unknown>) {
  return mount(MallowSettingsToggle, { props, global: { plugins: [i18n] } })
}

function fakeStorage(initial: string | null = null) {
  let value = initial
  return {
    getItem: vi.fn(() => value),
    setItem: vi.fn((_: string, v: string) => {
      value = v
    }),
    read: () => value,
  }
}

function readPrefs(storage: { read: () => string | null }) {
  const raw = storage.read()
  return raw ? JSON.parse(raw) : null
}

describe('MallowSettingsToggle — 默认开', () => {
  it('无偏好时开关为开启（与桌宠默认开一致）', () => {
    const storage = fakeStorage(null)
    const wrapper = mountToggle({ storage })
    expect(wrapper.find('[data-testid="mallow-settings-toggle"]').attributes('aria-checked')).toBe('true')
    expect(wrapper.find('[data-testid="mallow-settings-status"]').text()).toBe('桌宠已开启')
  })

  it('偏好 visible=false 时开关为关闭', () => {
    const storage = fakeStorage(JSON.stringify({ visible: false, position: null, mode: 'home', dnd: false }))
    const wrapper = mountToggle({ storage })
    expect(wrapper.find('[data-testid="mallow-settings-toggle"]').attributes('aria-checked')).toBe('false')
    expect(wrapper.find('[data-testid="mallow-settings-status"]').text()).toBe('桌宠已关闭')
  })
})

describe('MallowSettingsToggle — 桌面壳里调真实命令', () => {
  it('关闭时调 mallow_pet_hide 并写偏好 visible=false', async () => {
    const storage = fakeStorage(null)
    const invoke = vi.fn().mockResolvedValue({ created: false, visible: false, label: 'mallow-pet' })
    const wrapper = mountToggle({ storage, invoke })
    await wrapper.find('[data-testid="mallow-settings-toggle"]').trigger('click')
    expect(invoke).toHaveBeenCalledWith('mallow_pet_hide')
    expect(readPrefs(storage)?.visible).toBe(false)
    expect(storage.setItem).toHaveBeenCalledWith(
      MALLOW_PET_STORAGE_KEY,
      expect.stringContaining('"visible":false'),
    )
    expect(wrapper.find('[data-testid="mallow-settings-status"]').text()).toBe('桌宠已隐藏')
  })

  it('再打开时调 mallow_pet_show 并写偏好 visible=true', async () => {
    const storage = fakeStorage(JSON.stringify({ visible: false, position: null, mode: 'home', dnd: false }))
    const invoke = vi.fn().mockResolvedValue({ created: true, visible: true, label: 'mallow-pet' })
    const wrapper = mountToggle({ storage, invoke })
    await wrapper.find('[data-testid="mallow-settings-toggle"]').trigger('click')
    expect(invoke).toHaveBeenCalledWith('mallow_pet_show')
    expect(readPrefs(storage)?.visible).toBe(true)
    expect(wrapper.find('[data-testid="mallow-settings-status"]').text()).toBe('桌宠已显示')
  })

  it('命令失败时不改偏好、原样显示错误、不谎报成功', async () => {
    const storage = fakeStorage(null)
    const invoke = vi.fn().mockRejectedValue(new Error('Mallow 桌宠隐藏失败: 窗口不存在'))
    const wrapper = mountToggle({ storage, invoke })
    await wrapper.find('[data-testid="mallow-settings-toggle"]').trigger('click')
    expect(invoke).toHaveBeenCalledWith('mallow_pet_hide')
    expect(storage.setItem).not.toHaveBeenCalled()
    expect(wrapper.find('[data-testid="mallow-settings-status"]').text()).toContain('操作失败')
    expect(wrapper.find('[data-testid="mallow-settings-status"]').text()).toContain('窗口不存在')
    expect(wrapper.find('[data-testid="mallow-settings-toggle"]').attributes('aria-checked')).toBe('true')
  })
})

describe('MallowSettingsToggle — 不在桌面壳里', () => {
  it('只写偏好并明示下次启动生效，不谎称窗口已打开', async () => {
    const storage = fakeStorage(null)
    const wrapper = mountToggle({ storage })
    await wrapper.find('[data-testid="mallow-settings-toggle"]').trigger('click')
    expect(readPrefs(storage)?.visible).toBe(false)
    expect(wrapper.find('[data-testid="mallow-settings-status"]').text()).toContain('下次在桌面端启动时生效')
    expect(wrapper.find('[data-testid="mallow-settings-note"]').text()).toContain('只保存了偏好')
  })
})

describe('MallowSettingsToggle — 存储不可用', () => {
  it('写偏好失败时报失败，不谎称已保存', async () => {
    const storage = {
      getItem: vi.fn(() => null),
      setItem: vi.fn(() => {
        throw new Error('denied')
      }),
    }
    const wrapper = mountToggle({ storage })
    await wrapper.find('[data-testid="mallow-settings-toggle"]').trigger('click')
    expect(wrapper.find('[data-testid="mallow-settings-status"]').text()).toContain('操作失败')
  })
})
