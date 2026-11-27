// @vitest-environment happy-dom
// 能力分组批量开关：分组标题一键全选/全不选、顶部全部启用/全部清空，
// 以及空数组真实语义（未选择任何能力组）不在挂载时自动补全。
import { beforeEach, describe, expect, it } from 'vitest'
import { createApp, nextTick } from 'vue'
import { createPinia } from 'pinia'
import i18n from '@/i18n'
import ChatModeCapabilityPanel from './ChatModeCapabilityPanel.vue'
import { CAPABILITY_GROUPS } from '@/composables/chat/orchestration'

const PLANNING = CAPABILITY_GROUPS[0]
const ALL_IDS = CAPABILITY_GROUPS.flatMap((group) => group.items.map((item) => item.id))
const PLANNING_IDS = PLANNING.items.map((item) => item.id)

function sorted(values: string[]): string[] {
  return [...values].sort()
}

async function mountPanel(capabilities: string[], capture: (value: string[]) => void) {
  const el = document.createElement('div')
  document.body.appendChild(el)
  const app = createApp(ChatModeCapabilityPanel, {
    open: true,
    modeKey: 'standard_doit',
    capabilities,
    'onUpdate:capabilities': (value: string[]) => capture(value),
  })
  app.use(createPinia())
  app.use(i18n)
  app.mount(el)
  await nextTick()
  return { app, el }
}

function groupButton(el: HTMLElement, groupLabel: string): HTMLButtonElement {
  const buttons = [...el.querySelectorAll<HTMLButtonElement>('.orch-mode__group-title')]
  const found = buttons.find((button) => button.textContent?.includes(groupLabel))
  if (!found) throw new Error(`group button not found: ${groupLabel}`)
  return found
}

function bulkButtons(el: HTMLElement): HTMLButtonElement[] {
  return [...el.querySelectorAll<HTMLButtonElement>('.orch-mode__bulk-btn')]
}

beforeEach(() => {
  i18n.global.locale.value = 'en'
  document.body.innerHTML = ''
})

describe('ChatModeCapabilityPanel bulk toggles', () => {
  it('selects every id of a group when its title is clicked', async () => {
    let emitted: string[] = []
    const { app, el } = await mountPanel([], (value) => { emitted = value })

    groupButton(el, PLANNING.label).click()
    await nextTick()
    expect(sorted(emitted)).toEqual(sorted(PLANNING_IDS))

    app.unmount()
  })

  it('clears only that group and keeps other selections when the group is fully selected', async () => {
    let emitted: string[] = []
    const { app, el } = await mountPanel([...PLANNING_IDS, 'shell'], (value) => { emitted = value })

    groupButton(el, PLANNING.label).click()
    await nextTick()
    expect(sorted(emitted)).toEqual(['shell'])

    app.unmount()
  })

  it('enables every capability group from the top bulk action', async () => {
    let emitted: string[] = []
    const { app, el } = await mountPanel([], (value) => { emitted = value })

    const [selectAll] = bulkButtons(el)
    selectAll.click()
    await nextTick()
    expect(sorted(emitted)).toEqual(sorted(ALL_IDS))

    app.unmount()
  })

  it('clears every capability from the top bulk action', async () => {
    let emitted: string[] = ['analyze', 'shell']
    const { app, el } = await mountPanel(['analyze', 'shell'], (value) => { emitted = value })

    const [, clearAll] = bulkButtons(el)
    clearAll.click()
    await nextTick()
    expect(emitted).toEqual([])

    app.unmount()
  })

  it('does not submit an empty capability array as all-selected on mount', async () => {
    let emitted: string[] | null = null
    const { app, el } = await mountPanel([], (value) => { emitted = value })

    // 空数组 = 用户未选择任何能力组；挂载不得自动改成全选提交给后端。
    expect(el.querySelector('.orch-mode__empty')).toBeTruthy()
    expect(el.querySelector('.orch-mode__empty-text')?.textContent).toContain('0 selected')
    expect(emitted).toBeNull()

    el.querySelector<HTMLButtonElement>('.orch-mode__empty-action')?.click()
    await nextTick()
    expect(emitted).not.toBeNull()
    expect(sorted(emitted as unknown as string[])).toEqual(sorted(ALL_IDS))

    app.unmount()
  })
})