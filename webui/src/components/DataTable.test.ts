import { describe, expect, it } from 'vitest'
import { h } from 'vue'
import { renderToString } from 'vue/server-renderer'
import DataTable from '@/components/DataTable.vue'

const columns = [
  { key: 'name', label: 'Name', sortable: true },
  { key: 'status', label: 'Status' },
]
const rows = [
  { name: 'beta', status: 'ok' },
  { name: 'alpha', status: 'ok' },
]

async function renderTable(): Promise<string> {
  const html = await renderToString(h(DataTable, { columns, rows }))
  return html.match(/<thead[^>]*>[\s\S]*?<\/thead>/)?.[0] ?? ''
}

describe('DataTable 列头语义', () => {
  it('可排序列用 th 内的真实按钮，th 不再冒充 button', async () => {
    const thead = await renderTable()

    expect(thead).not.toContain('role="button"')
    expect(thead).not.toContain('tabindex=')
    expect(thead).toContain('aria-sort="none"')
    expect(thead.match(/<button/g)).toHaveLength(1)
    expect(thead).toContain('th-sort')
    expect(thead.match(/<th[\s>]/g)).toHaveLength(2)
  })
})
