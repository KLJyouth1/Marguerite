/**
 * McpCatalog.test.ts — vitest-style tests for McpCatalog.vue.
 *
 * Run in the webui with:
 *   npm run test:unit -- src/components/marguerite/McpCatalog.test.ts
 *
 * McpCatalog is the preconfigured MCP directory component shipped in commit
 * 59d1acbc (2026-11-29) with NO test file. These tests lock in the honesty
 * rules from MCP-CATALOG.md / AUTHORIZATION-FLOW.md before the component is
 * wired into McpView: pending items stay disabled, "request authorization"
 * only emits an event (no network, no authorization call), and the summary
 * counts match the default item list.
 *
 * The component makes no network requests, so it needs no mocks.
 */
import { describe, expect, it } from 'vitest'
import { mount } from '@vue/test-utils'
import McpCatalog from './McpCatalog.vue'

function filterButton(wrapper: ReturnType<typeof mount>, startsWith: string) {
  const btns = wrapper.findAll('.mcp-catalog__filters button')
  const btn = btns.find((b) => b.text().startsWith(startsWith))
  if (!btn) throw new Error(`filter button not found: ${startsWith}`)
  return btn
}

function cardNames(wrapper: ReturnType<typeof mount>): string[] {
  return wrapper.findAll('li.mcp-card strong').map((el) => el.text())
}

describe('McpCatalog', () => {
  it('renders all 12 default items with honest summary counts (9 verified, 0 guide, 3 pending)', () => {
    const wrapper = mount(McpCatalog)
    expect(wrapper.findAll('li.mcp-card')).toHaveLength(12)
    const summary = wrapper.find('.mcp-catalog__summary').text()
    expect(summary).toContain('12')
    expect(summary).toContain('9')
    expect(summary).toContain('0')
    expect(summary).toContain('3')
  })

  it('filters by category: 社交 shows only X and the Instagram/Facebook pending entry', async () => {
    const wrapper = mount(McpCatalog)
    await filterButton(wrapper, '社交').trigger('click')
    expect(cardNames(wrapper)).toEqual(['X', 'Instagram / Facebook（自然发帖）'])
  })

  it('filters by region: 中国 includes the global built-in item (stock-agent)', async () => {
    const wrapper = mount(McpCatalog)
    await filterButton(wrapper, '中国').trigger('click')
    expect(cardNames(wrapper)).toEqual([
      '滴滴出行',
      '麦当劳中国',
      '瑞幸咖啡',
      '飞书 / Lark',
      'stock-agent（行情，本地）',
    ])
  })

  it('searches by name and shows the empty state when nothing matches', async () => {
    const wrapper = mount(McpCatalog)
    const input = wrapper.find('input[type="search"]')
    await input.setValue('滴滴')
    expect(cardNames(wrapper)).toEqual(['滴滴出行'])
    await input.setValue('不存在的服务 xyz')
    expect(wrapper.findAll('li.mcp-card')).toHaveLength(0)
    expect(wrapper.find('.mcp-catalog__empty').text()).toContain('没有匹配的服务')
  })

  it('pending items have a disabled button and no docs link; verified items have a docs link', () => {
    const wrapper = mount(McpCatalog)
    const cards = wrapper.findAll('li.mcp-card')
    const doordash = cards.find((c) => c.find('strong').text() === 'DoorDash')
    expect(doordash).toBeDefined()
    const disabled = doordash!.find('button[disabled]')
    expect(disabled.exists()).toBe(true)
    expect(disabled.text()).toContain('暂不可连接')
    expect(disabled.attributes('title')).toContain('未核实官方入口')
    expect(doordash!.find('a').exists()).toBe(false)
    const didi = cards.find((c) => c.find('strong').text() === '滴滴出行')
    expect(didi!.find('a').attributes('href')).toBe('https://mcp.didichuxing.com/')
  })

  it('"请求授权" only emits request-authorization with the item id — no authorization happens here', async () => {
    const wrapper = mount(McpCatalog)
    const cards = wrapper.findAll('li.mcp-card')
    const didi = cards.find((c) => c.find('strong').text() === '滴滴出行')!
    const btn = didi.findAll('button').find((b) => b.text() === '请求授权')!
    await btn.trigger('click')
    expect(wrapper.emitted('request-authorization')).toEqual([['didi']])
  })

  it('respects a custom items prop', () => {
    const wrapper = mount(McpCatalog, {
      props: {
        items: [
          {
            id: 'demo', name: '演示服务', category: 'email', categoryLabel: '邮箱',
            region: 'us', regionLabel: '美国', description: '演示',
            scopes: '读信', auth: 'OAuth', status: 'guide',
          },
        ],
      },
    })
    expect(wrapper.findAll('li.mcp-card')).toHaveLength(1)
    expect(wrapper.find('.mcp-card__badge').text()).toBe('指南')
  })
})
