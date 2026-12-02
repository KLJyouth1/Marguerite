// @vitest-environment happy-dom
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
 * It does use vue-i18n (useI18n), so mounts go through the REAL locale
 * JSONs (zh-Hans default, en available for the locale-switch test) — the
 * mount tests therefore also exercise the real translations, including the
 * per-item copy under mcp.catalog.items.*. The "locale files" block below
 * asserts every mcp.page / mcp.catalog key the component needs, in all six
 * locales.
 */
import { describe, expect, it } from 'vitest'
import { mount } from '@vue/test-utils'
import { createI18n } from 'vue-i18n'
import McpCatalog from './McpCatalog.vue'
import enLocale from '../../locales/en.json'
import zhHansLocale from '../../locales/zh-Hans.json'
import jaLocale from '../../locales/ja.json'
import frLocale from '../../locales/fr.json'
import deLocale from '../../locales/de.json'
import esLocale from '../../locales/es.json'

function makeI18n() {
  return createI18n({
    legacy: false,
    locale: 'zh-Hans',
    fallbackLocale: 'en',
    messages: { 'zh-Hans': zhHansLocale, en: enLocale },
  })
}

function mountCatalog(props: Record<string, unknown> = {}) {
  const i18n = makeI18n()
  const wrapper = mount(McpCatalog, { props, global: { plugins: [i18n] } })
  return { wrapper, i18n }
}

function filterButton(wrapper: ReturnType<typeof mount>, startsWith: string) {
  const btns = wrapper.findAll('.mcp-catalog__filters button')
  const btn = btns.find((b) => b.text().startsWith(startsWith))
  if (!btn) throw new Error(`filter button not found: ${startsWith}`)
  return btn
}

function cardNames(wrapper: ReturnType<typeof mount>): string[] {
  return wrapper.findAll('li.mcp-card strong').map((el) => el.text())
}

function cardDescription(wrapper: ReturnType<typeof mount>, name: string): string {
  const cards = wrapper.findAll('li.mcp-card')
  const card = cards.find((c) => c.find('strong').text() === name)
  if (!card) throw new Error(`card not found: ${name}`)
  return card.find('.mcp-card__desc').text()
}

describe('McpCatalog', () => {
  it('renders all 44 default items with honest summary counts (25 verified, 7 guide, 12 pending)', () => {
    const { wrapper } = mountCatalog()
    expect(wrapper.findAll('li.mcp-card')).toHaveLength(44)
    const summary = wrapper.find('.mcp-catalog__summary').text()
    expect(summary).toContain('44')
    expect(summary).toContain('25')
    expect(summary).toContain('7')
    expect(summary).toContain('12')
  })

  it('filters by category: 社交 shows all 10 social entries', async () => {
    const { wrapper } = mountCatalog()
    await filterButton(wrapper, '社交').trigger('click')
    expect(cardNames(wrapper)).toEqual([
      'X',
      'Meta — 广告 / WhatsApp Business',
      'Meta — Facebook / Instagram / Threads（自然发帖）',
      'TikTok（自然内容）',
      'LinkedIn（自然发帖）',
      'YouTube',
      '抖音开放平台',
      '小红书',
      '微信',
      '微博 / Bilibili',
    ])
  })

  it('filters by region: 中国 includes the global items (TikTok, IMAP, both built-ins)', async () => {
    const { wrapper } = mountCatalog()
    await filterButton(wrapper, '中国').trigger('click')
    expect(cardNames(wrapper)).toEqual([
      'TikTok（自然内容）',
      '抖音开放平台',
      '小红书',
      '微信',
      '微博 / Bilibili',
      '飞书 / Lark',
      '钉钉',
      '企业微信',
      '腾讯文档',
      'WPS',
      '语雀',
      '腾讯会议',
      '腾讯 SkillHub',
      '阿里云 Agent Skills',
      'QQ 邮箱',
      '其他 IMAP 邮箱',
      '麦当劳中国',
      '瑞幸咖啡',
      '美团 — 跑腿 / 红包助手',
      '美团外卖（点餐）',
      '饿了么',
      '蜜雪冰城',
      '滴滴出行',
      '高德地图',
      '百度地图',
      '腾讯地图',
      '飞猪 FlyAI（旅行）',
      'stock-agent（行情，本地）',
      'local-skill-router（聚合技能，本地）',
    ])
  })

  it('searches by name and shows the empty state when nothing matches', async () => {
    const { wrapper } = mountCatalog()
    const input = wrapper.find('input[type="search"]')
    await input.setValue('滴滴')
    expect(cardNames(wrapper)).toEqual(['滴滴出行'])
    await input.setValue('不存在的服务 xyz')
    expect(wrapper.findAll('li.mcp-card')).toHaveLength(0)
    expect(wrapper.find('.mcp-catalog__empty').text()).toContain('没有匹配的服务')
  })

  it('pending items have a disabled button and no docs link; verified items have a docs link', () => {
    const { wrapper } = mountCatalog()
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

  it('all 12 pending items are disabled — none can be connected or authorized', () => {
    const { wrapper } = mountCatalog()
    const cards = wrapper.findAll('li.mcp-card')
    const pending = cards.filter((c) => c.attributes('data-status') === 'pending')
    expect(pending).toHaveLength(12)
    for (const card of pending) {
      expect(card.find('button[disabled]').exists()).toBe(true)
      expect(card.find('a').exists()).toBe(false)
      expect(card.findAll('button').find((b) => b.text() === '请求授权')).toBeUndefined()
    }
    // The built-in local-skill-router is verified, not pending.
    const router = cards.find((c) => c.find('strong').text().includes('local-skill-router'))
    expect(router).toBeDefined()
    expect(router!.attributes('data-status')).toBe('verified')
  })

  it('"请求授权" only emits request-authorization with the item id — no authorization happens here', async () => {
    const { wrapper } = mountCatalog()
    const cards = wrapper.findAll('li.mcp-card')
    const didi = cards.find((c) => c.find('strong').text() === '滴滴出行')!
    const btn = didi.findAll('button').find((b) => b.text() === '请求授权')!
    await btn.trigger('click')
    expect(wrapper.emitted('request-authorization')).toEqual([['didi']])
  })

  it('respects a custom items prop (key-based item shape)', () => {
    // The demo item keys live only in this test's i18n: clone the real
    // zh-Hans messages and add one demo item under mcp.catalog.items.
    const demoZh = structuredClone(zhHansLocale) as any
    demoZh.mcp.catalog.items.demo = {
      name: '演示服务', description: '演示', scopes: '读信', auth: 'OAuth',
    }
    const i18n = createI18n({
      legacy: false,
      locale: 'zh-Hans',
      fallbackLocale: 'en',
      messages: { 'zh-Hans': demoZh, en: enLocale },
    })
    const wrapper = mount(McpCatalog, {
      props: {
        items: [
          {
            id: 'demo',
            nameKey: 'mcp.catalog.items.demo.name',
            category: 'email',
            region: 'us',
            descriptionKey: 'mcp.catalog.items.demo.description',
            scopesKey: 'mcp.catalog.items.demo.scopes',
            authKey: 'mcp.catalog.items.demo.auth',
            status: 'guide',
          },
        ],
      },
      global: { plugins: [i18n] },
    })
    expect(wrapper.findAll('li.mcp-card')).toHaveLength(1)
    expect(wrapper.find('li.mcp-card strong').text()).toBe('演示服务')
    expect(wrapper.find('.mcp-card__desc').text()).toBe('演示')
    expect(wrapper.find('.mcp-card__badge').text()).toBe('指南')
  })

  it('switching locale changes the rendered title, filter labels, and item copy', async () => {
    const { wrapper, i18n } = mountCatalog()
    expect(wrapper.find('h1').text()).toBe('预置 MCP')
    expect(filterButton(wrapper, '社交').exists()).toBe(true)
    expect(cardDescription(wrapper, '滴滴出行')).toBe(
      '估价、叫车、查单、取消；或只生成回 App 下单的链接（默认推荐）。',
    )
    i18n.global.locale.value = 'en'
    await wrapper.vm.$nextTick()
    expect(wrapper.find('h1').text()).toBe('Preconfigured MCP')
    expect(wrapper.findAll('.mcp-catalog__filters button').some((b) => b.text().startsWith('Social'))).toBe(true)
    expect(wrapper.findAll('.mcp-catalog__filters button').some((b) => b.text().startsWith('社交'))).toBe(false)
    // The item copy follows the locale too: DiDi's card is now English.
    expect(cardNames(wrapper)).toContain('DiDi')
    expect(cardDescription(wrapper, 'DiDi')).toBe(
      'Fare estimates, hailing, order lookup, cancellation; or just generate an in-app ordering link (recommended by default).',
    )
  })
})

describe('McpCatalog — locale files', () => {
  const CATALOG_KEYS = [
    'title', 'intro', 'filtersLabel', 'searchPlaceholder', 'summary',
    'categoryAll', 'categorySocial', 'categoryOffice', 'categoryEmail', 'categoryFood', 'categoryRide',
    'regionAll', 'regionCn', 'regionUs',
    'statusVerified', 'statusGuide', 'statusPending',
    'scopesLabel', 'authLabel', 'pendingNote',
    'docsLink', 'requestAuthorization', 'notConnectable',
    'empty', 'footer',
  ]

  const ITEM_IDS = [
    'x', 'meta-ads-whatsapp', 'meta-natural', 'tiktok', 'linkedin', 'youtube',
    'douyin', 'xiaohongshu', 'wechat', 'weibo-bilibili', 'feishu', 'dingtalk',
    'wecom', 'tencent-docs', 'wps', 'yuque', 'tencent-meeting', 'notion',
    'slack', 'github', 'tencent-skillhub', 'aliyun-skills', 'gmail',
    'microsoft-365', 'qq-mail', 'imap-generic', 'mcdonalds-cn', 'luckin',
    'meituan-paotui', 'meituan-waimai', 'eleme', 'uber-eats', 'doordash',
    'zomato', 'mixue', 'didi', 'amap', 'baidu-map', 'tencent-map', 'uber',
    'lyft', 'fliggy-flyai', 'stock-agent', 'local-skill-router',
  ]

  it('all six locales carry the 3 mcp.page catalog keys and all 25 mcp.catalog keys', () => {
    const locales = [enLocale, zhHansLocale, jaLocale, frLocale, deLocale, esLocale]
    expect(CATALOG_KEYS).toHaveLength(25)
    for (const locale of locales) {
      for (const key of ['catalogTitle', 'catalogHint', 'catalogRequestRecorded']) {
        expect((locale as any).mcp.page[key], `mcp.page.${key}`).toBeTruthy()
      }
      for (const key of CATALOG_KEYS) {
        expect((locale as any).mcp.catalog[key], `mcp.catalog.${key}`).toBeTruthy()
      }
    }
  })

  it('the ja/fr/de/es catalogTitle is translated, not the provider "add provider" key', () => {
    // The provider key lives elsewhere (e.g. "プロバイダーを追加" in ja) and
    // must not be confused with mcp.page.catalogTitle.
    expect((jaLocale as any).mcp.page.catalogTitle).toBe('プリセットサービスカタログ')
    expect((frLocale as any).mcp.page.catalogTitle).toBe('Catalogue de services préconfiguré')
    expect((deLocale as any).mcp.page.catalogTitle).toBe('Vorkonfigurierter Dienstkatalog')
    expect((esLocale as any).mcp.page.catalogTitle).toBe('Catálogo de servicios preconfigurados')
  })

  it('all six locales carry every mcp.catalog.items key (44 items × name/description/scopes/auth) + the new region keys', () => {
    const locales = [enLocale, zhHansLocale, jaLocale, frLocale, deLocale, esLocale]
    expect(ITEM_IDS).toHaveLength(44)
    for (const locale of locales) {
      const items = (locale as any).mcp.catalog.items
      expect(Object.keys(items)).toHaveLength(44)
      for (const id of ITEM_IDS) {
        for (const field of ['name', 'description', 'scopes', 'auth']) {
          expect(items[id][field], `mcp.catalog.items.${id}.${field}`).toBeTruthy()
        }
      }
      // Zomato is the only item with its own region label ("United States / India").
      expect(items.zomato.regionLabel, 'mcp.catalog.items.zomato.regionLabel').toBeTruthy()
      for (const key of ['regionBuiltin', 'regionGeneric', 'regionGlobal']) {
        expect((locale as any).mcp.catalog[key], `mcp.catalog.${key}`).toBeTruthy()
      }
    }
  })

  it('the batch-1 workspace.mode.home/homeShort keys survive in all six locales', () => {
    // Regression guard for the 2026-12-02 small-fixes batch: these 12 keys
    // were added then and must not be lost by any later locale edit.
    const locales = [enLocale, zhHansLocale, jaLocale, frLocale, deLocale, esLocale]
    for (const locale of locales) {
      expect((locale as any).workspace.mode.home, 'workspace.mode.home').toBeTruthy()
      expect((locale as any).workspace.mode.homeShort, 'workspace.mode.homeShort').toBeTruthy()
    }
  })
})
