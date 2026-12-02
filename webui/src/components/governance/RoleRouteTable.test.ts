// @vitest-environment happy-dom

import { createApp, nextTick } from 'vue'
import { afterEach, describe, expect, it } from 'vitest'
import i18n from '@/i18n'
import type { AgentRoles } from '@/api/governance'
import RoleRouteTable from './RoleRouteTable.vue'

const mounted: Array<ReturnType<typeof createApp>> = []

afterEach(() => {
  mounted.splice(0).forEach(app => app.unmount())
  document.body.innerHTML = ''
})

function roles(overrides: Partial<AgentRoles> = {}): AgentRoles {
  return {
    builtin: [
      { role: 'architect', model: 'deepseek-v4-pro' },
      { role: 'reviewer', model: 'deepseek-v4-pro' },
    ],
    configured: { reviewer: 'glm-5-air' },
    effective: [
      { role: 'architect', model: 'deepseek-v4-pro' },
      { role: 'reviewer', model: 'glm-5-air' },
    ],
    source: 'builtin+config',
    ...overrides,
  }
}

function mount(props: Record<string, unknown> = {}) {
  i18n.global.locale.value = 'en'
  const root = document.createElement('div')
  document.body.appendChild(root)
  const app = createApp(RoleRouteTable, props)
  app.use(i18n)
  app.mount(root)
  mounted.push(app)
  return root
}

describe('RoleRouteTable', () => {
  it('renders one row per effective route, flagging configured overrides', async () => {
    const root = mount({ roles: roles() })
    await nextTick()
    const rows = Array.from(root.querySelectorAll('.role-table__grid tbody tr'))
    expect(rows).toHaveLength(2)
    expect(rows[0]?.textContent).toContain('architect')
    expect(rows[0]?.textContent).toContain('Built-in')
    expect(rows[1]?.textContent).toContain('glm-5-air')
    expect(rows[1]?.textContent).toContain('Configured override')
  })

  it('marks every row as built-in when nothing is configured', async () => {
    const root = mount({ roles: roles({ configured: {}, effective: roles().builtin }) })
    await nextTick()
    const rows = Array.from(root.querySelectorAll('.role-table__grid tbody tr'))
    expect(rows).toHaveLength(2)
    expect(rows.every(row => row.textContent?.includes('Built-in'))).toBe(true)
  })

  it('shows an explicit empty state without roles', async () => {
    const root = mount({ roles: roles({ builtin: [], configured: {}, effective: [] }) })
    await nextTick()
    expect(root.querySelector('.role-table__hint')?.textContent).toContain('No role routes')
    expect(root.querySelector('.role-table__grid')).toBeNull()
  })
})
