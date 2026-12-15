import { readFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'

import { describe, expect, it } from 'vitest'

import appSourceRaw from './App.vue?raw'
import appStoreRaw from './stores/app.ts?raw'

// Icon-rail contract (2026-10-27): the sidebar gains a persisted icon-only
// mode. These assertions pin the wiring so a refactor cannot silently drop
// the mode while the preference keeps applying.
const appSource = appSourceRaw.replace(/\r\n/g, '\n')
const storeSource = appStoreRaw.replace(/\r\n/g, '\n')
// Read the stylesheet from disk rather than via `?raw`: a `base.css?raw`
// import resolves to an empty module under vitest's CSS stubbing (the same
// reason assets/sidebar-layout.contract.test.ts reads from the filesystem).
const baseCss = readFileSync(fileURLToPath(new URL('./assets/base.css', import.meta.url)), 'utf8')
  .replace(/\r\n/g, '\n')

describe('App sidebar icon-rail contract', () => {
  it('persists the icon-rail preference in the app store', () => {
    expect(storeSource).toContain("SIDEBAR_ICON_RAIL_KEY = 'marguerite.sidebar.iconRail.v1'")
    expect(storeSource).toContain('function toggleSidebarIconRail()')
    // The actions must be exposed on the store return object.
    expect(storeSource).toContain('toggleSidebarIconRail,')
    expect(storeSource).toContain('sidebarIconRail,')
  })

  it('binds the rail class and main offset only while docked', () => {
    expect(appSource).toContain("'sidebar--icons': iconRailActive")
    expect(appSource).toContain("'main--sidebar-icons': iconRailActive")
    // Docked-only: drawer mode keeps the full column. Two sources:
    // ① persisted preference; ② narrow-viewport auto collapse (per-window,
    //    with a manual opt-out so the user can expand it again).
    expect(appSource).toMatch(
      /const iconRailActive = computed\(\s*\(\) => \(appStore\.sidebarIconRail \|\| autoIconRail\.value\)\s*&& appStore\.sidebarOpen\s*&& !isSidebarDrawer\.value,/,
    )
    expect(appSource).toContain('const autoIconRailOptOut = ref(false)')
    expect(appSource).toContain('const AUTO_ICON_RAIL_MAX_WIDTH = 1100')
  })

  it('keeps the narrow auto-collapse per-window instead of writing it to storage', () => {
    // 自动折叠只改本次窗口的 computed；不得调用 setSidebarIconRail(true) 把
    // 一次 1024px 的窗口永久写进 localStorage。
    expect(appSource).toContain('function toggleIconRail()')
    expect(appSource).not.toMatch(/autoIconRail\.value\s*=\s*true/)
  })

  it('hides the conversations surface in icon-rail mode', () => {
    // The LibTV-style default rail keeps recent sessions visible under the
    // mode rail; icon-rail mode must still hide both it and the setup banner.
    expect(appSource).toContain('<SidebarSetupBanner v-if="!iconRailActive && showAllWorkspaceTools" />')
    expect(appSource).toContain('<SidebarConversations\n      v-if="!iconRailActive"')
  })

  it('keeps the resizable width handler out of icon-rail mode', () => {
    expect(appSource).toContain(
      'v-if="appStore.sidebarOpen && isSidebarResizable && !iconRailActive"',
    )
  })

  it('collapses to three primary routes plus New task and Settings — no group flyout', () => {
    // 2026-12-12 Task 1.4：primaryRail 4 → 3（/market 移回全部工具/设置卡），
    // 图标栏常驻目的地为三路由 + 新建任务 + 设置，共 5 个。
    expect(appSource).toContain('v-for="item in primaryRail"')
    expect(appSource).not.toContain('class="sidebar-icon-anchor"')
    expect(appSource).not.toContain('function isGroupNavActive(')
    expect(appSource).not.toContain('GROUP_ICONS')
  })

  it('renders the App pinned core only in icon mode, avoiding duplicate mode-rail rows', () => {
    expect(appSource).toContain(
      '<div v-if="iconRailActive" class="sidebar-section sidebar-core" role="navigation"',
    )
    expect(appSource).toContain('v-if="!iconRailActive"\n      :show-all="showAllWorkspaceTools"')
  })

  it('names navigation controls independently of their hidden labels', () => {
    const link = appSource.match(/<router-link\s+v-for="item in primaryRail"[\s\S]*?>/)?.[0]
    const settings = appSource.match(/<button[^>]*data-icon="settings"[^>]*>/)?.[0]
    const newTask = appSource.match(/<button\s+class="sidebar-new-session"[^>]*>/)?.[0]
    expect(link).toContain(':aria-label="item.title"')
    expect(link).toContain('v-tip="item.title"')
    expect(settings).toContain(':aria-label="t(\'chrome.settings\')"')
    expect(newTask).toContain(':aria-label="t(\'chrome.newTask\')"')
  })

  it('styles the rail with tokens and offsets the main pane', () => {
    expect(baseCss).toContain('.sidebar--icons {')
    expect(baseCss).toContain('.main.main--sidebar-icons.docked {')
    // The strip width and the main offset must stay in sync.
    expect(baseCss).toContain('width: 64px;')
  })
})
