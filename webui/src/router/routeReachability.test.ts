// @vitest-environment happy-dom
import { describe, expect, it } from 'vitest'
import type { RouteRecordRaw } from 'vue-router'

import { sharedRoutes } from './sharedRoutes'
import { webRoutes } from './webRoutes'
import { desktopRoutes } from './desktopRoutes'
import { navPathOf, REGISTERED_DEEP_LINKS } from './nav'
import {
  destinationPaths,
} from '@/components/settings/settingsDestinations'
import {
  NESTED_SETTINGS_SECTION_IDS,
  SETTINGS_SECTIONS,
} from '@/composables/setup/settingsSections'

/**
 * Static reachability contract for the complete route table, including the
 * four records appended by router/index.ts (three aliases + catch-all).
 *
 * This proves every record has an explicit navigation/surface classification;
 * it does NOT mount all 60 lazy views or prove their backend RPCs are healthy.
 */
const INDEX_ROUTES: RouteRecordRaw[] = [
  { path: '/models', redirect: '/local-models' },
  { path: '/capabilities', redirect: '/capabilities-hub' },
  { path: '/cache', redirect: '/control-center' },
  { path: '/:pathMatch(.*)*', name: 'not-found', component: { template: '<div />' } },
]

const ALL_ROUTES = [...sharedRoutes, ...webRoutes, ...desktopRoutes, ...INDEX_ROUTES]

type RouteKind =
  | 'redirect'
  | 'grouped'
  | 'primary-work'
  | 'settings-card'
  | 'registered-deep-link'
  | 'action-alias'
  | 'settings-overlay'
  | 'boot'
  | 'tauri-window'
  | 'not-found'

const SPECIAL: Record<string, RouteKind> = {
  '/': 'redirect',
  '/approvals': 'redirect',
  '/health': 'redirect',
  '/config': 'redirect',
  '/setup': 'redirect',
  '/models': 'redirect',
  '/capabilities': 'redirect',
  '/cache': 'redirect',
  '/chat/new': 'action-alias',
  '/overview': 'registered-deep-link',
  '/agents': 'registered-deep-link',
  '/channels': 'registered-deep-link',
  '/graph': 'registered-deep-link',
  '/settings': 'settings-overlay',
  '/settings/:section': 'settings-overlay',
  '/splash': 'boot',
  '/mallow-pet': 'tauri-window',
  '/task-overlay': 'tauri-window',
  '/conversation-float': 'tauri-window',
  '/:pathMatch(.*)*': 'not-found',
}

const REDIRECTS: Record<string, string> = {
  '/approvals': '/sessions',
  '/health': '/overview',
  '/config': '/settings',
  '/setup': '/settings/auto',
  '/models': '/local-models',
  '/capabilities': '/capabilities-hub',
  '/cache': '/control-center',
}

const WINDOW_RETURNS: Record<string, string> = {
  '/mallow-pet': 'mallow_pet_open_chat / hide; main-window companion never pushes this route',
  '/task-overlay': 'taskBall.focusConversation / hide',
  '/conversation-float': 'window.close / main-window approval path',
}

function pathOf(route: RouteRecordRaw): string {
  return String(route.path)
}

function kindOf(route: RouteRecordRaw): RouteKind | null {
  const path = pathOf(route)
  if (SPECIAL[path]) return SPECIAL[path]
  if (route.redirect) return 'redirect'
  if (route.meta?.group) return 'grouped'
  const normalized = navPathOf(path)
  if (destinationPaths().includes(normalized)) return 'settings-card'
  if (route.meta?.nav === 'primary') return 'primary-work'
  return null
}

describe('complete published route reachability contract', () => {
  it('covers all 69 shared/web/desktop/index records without adding routes', () => {
    expect(sharedRoutes.length + webRoutes.length + desktopRoutes.length).toBe(65)
    expect(ALL_ROUTES).toHaveLength(69)
  })

  it('classifies every route exactly once, with no unclassified page', () => {
    const unclassified: string[] = []
    for (const route of ALL_ROUTES) {
      if (!kindOf(route)) unclassified.push(pathOf(route))
    }
    expect(unclassified).toEqual([])
  })

  it('pins every concrete redirect target and leaves root to its tested boot resolver', () => {
    for (const [path, target] of Object.entries(REDIRECTS)) {
      const route = ALL_ROUTES.find(candidate => pathOf(candidate) === path)
      expect(route, path).toBeDefined()
      expect(route?.redirect, path).toBe(target)
    }
    const root = ALL_ROUTES.find(route => pathOf(route) === '/')
    expect(typeof root?.redirect).toBe('function')
  })

  it('registers exactly the three missing palette deep links without adding groups', () => {
    expect(REGISTERED_DEEP_LINKS.map(item => item.path)).toEqual([
      '/overview', '/agents', '/graph',
    ])
    for (const item of REGISTERED_DEEP_LINKS) {
      const route = ALL_ROUTES.find(candidate => pathOf(candidate) === item.path)
      expect(route?.meta?.group, item.path).toBeUndefined()
      expect(destinationPaths(), `${item.path} settings card`).toContain(item.path === '/overview' ? '/overview' : item.path)
    }
    expect(SPECIAL['/channels']).toBe('registered-deep-link')
    expect(ALL_ROUTES.find(route => pathOf(route) === '/channels')?.meta?.group).toBeUndefined()
  })

  it('expands settings sections for deep-link validation without treating :section as a page link', () => {
    const ids = [
      ...SETTINGS_SECTIONS.map(section => section.id),
      ...NESTED_SETTINGS_SECTION_IDS,
    ]
    expect(new Set(ids).size).toBe(ids.length)
    for (const id of ['agentPresets', 'graph', 'insights', 'dataMigration']) {
      expect(ids).toContain(id)
    }
    for (const id of ids) {
      expect(`/settings/${id}`).toMatch(/^\/settings\/[A-Za-z0-9]+$/)
    }
    expect(SETTINGS_SECTIONS.find(section => section.id === 'runtime')?.desktopOnly).toBe(true)
  })

  it('records shell-window return semantics separately from ordinary pages', () => {
    for (const [path, returnContract] of Object.entries(WINDOW_RETURNS)) {
      expect(SPECIAL[path]).toBe('tauri-window')
      expect(returnContract.length).toBeGreaterThan(0)
    }
    expect(SPECIAL['/splash']).toBe('boot')
    expect(SPECIAL['/chat/new']).toBe('action-alias')
    expect(SPECIAL['/:pathMatch(.*)*']).toBe('not-found')
  })
})
