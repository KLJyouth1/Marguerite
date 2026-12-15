<!--
  LibTV-style left rail.

  The column answers three questions in order:
  1. which workbench am I in (the switcher above owns that),
  2. where are my things (home / projects / assets / plugins),
  3. what can I start right now in this workbench.

  It is deliberately not a route dump. Every legacy destination stays reachable
  behind "全部工具"; the disclosure also restores the full navigation index and
  recent-conversation ledger, so hiding the inbox here removes noise without
  deleting a single route or deep link.

  A-08 follow-up (2026-12-01): the call-to-action branches on the unified
  mode ids (`video | coding | office | home`). Task 1.4 gives Home the same
  single New task action as Office so every mode has 3 routes + 1 action;
  the existing `workspace.new.work` label is reused, with no new i18n key.
-->
<script setup lang="ts">
import { computed, ref } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { useI18n } from 'vue-i18n'
import Icon from '@/components/Icon.vue'
import {
  getGroupedNavigation,
  getWorkNavigationSection,
  type NavigationItem,
  type NavGroupId,
} from '@/router/nav'
import { useWorkspaceModeStore } from '@/stores/workspaceMode'
import type { IconName } from '@/utils/icons'

const props = defineProps<{ showAll: boolean }>()
const emit = defineEmits<{ 'toggle-all': []; navigate: [] }>()

const { t } = useI18n()
const route = useRoute()
const router = useRouter()
const store = useWorkspaceModeStore()

const mode = computed(() => store.current)

const primary = computed<Array<{ path: string; labelKey: string; icon: IconName }>>(() => [
  { path: mode.value.defaultRoute, labelKey: 'workspace.nav.home', icon: 'home' },
  { path: '/sessions', labelKey: 'workspace.nav.projects', icon: 'folder' },
  { path: '/artifacts', labelKey: 'workspace.nav.assets', icon: 'image' },
])

const primaryPaths = computed(() => new Set(primary.value.map(item => item.path)))

// `mode.items` remains the route-ownership/presentation data used elsewhere;
// it is intentionally no longer rendered as a permanent second nav row.
// Expanding “All tools” restores the Work flat band that getGroupedNavigation
// deliberately omits, then the existing four non-Work groups. Work is inserted
// as the first group so the stable five-group order does not change.
const groups = computed(() => {
  if (!props.showAll) return []
  const skip = primaryPaths.value
  const work = getWorkNavigationSection().filter(item => !skip.has(item.path))
  const rest = getGroupedNavigation().map(group => ({
    ...group,
    items: group.items.filter(item => !skip.has(item.path)),
  }))
  const workTitle = rest.find(group => group.id === 'Work')?.title
    ?? t('nav.groupWork')
  const result: Array<{ id: NavGroupId; title: string; items: NavigationItem[] }> = [
    { id: 'Work', title: workTitle, items: work },
    ...rest.filter(group => group.id !== 'Work'),
  ]
  const seen = new Set<string>()
  for (const group of result) {
    group.items = group.items.filter(item => {
      if (skip.has(item.path) || seen.has(item.path)) return false
      seen.add(item.path)
      return true
    })
  }
  return result.filter(group => group.items.length > 0)
})

// S3 导航收敛：Observe 组默认只露出聚合宿主 /deck，其余观测页收进一个可展开的
// 「更多观测」开关（路由一条不删，展开后与原清单逐项一致）。
const observeExpanded = ref(false)
const observeHub = computed<NavigationItem | null>(() => {
  const observe = groups.value.find(group => group.id === 'Observe')
  return observe?.items.find(item => item.path === '/deck') ?? null
})
const observeRest = computed<NavigationItem[]>(() => {
  const observe = groups.value.find(group => group.id === 'Observe')
  return observe?.items.filter(item => item.path !== '/deck') ?? []
})

const cta = computed(() => {
  if (mode.value.id === 'video') {
    return { label: t('workspace.new.megvideo'), to: '/studio?new=1', icon: 'plus' as const }
  }
  if (mode.value.id === 'office') {
    return { label: t('workspace.new.work'), to: '/chat/new', icon: 'plus' as const }
  }
  if (mode.value.id === 'coding') {
    return { label: t('workspace.new.code'), to: '/editor', icon: 'plus' as const }
  }
  // Home needs the same single New task action as the other modes so the
  // first-screen destination contract remains 3 routes + 1 action (+ footer
  // Settings in App). Reuse the existing Office/New-task i18n key and route.
  return { label: t('workspace.new.work'), to: '/chat/new', icon: 'plus' as const }
})

function isActive(path: string): boolean {
  return route.path === path || route.path.startsWith(`${path}/`)
}

function go(path: string) {
  emit('navigate')
  void router.push(path)
}
</script>

<template>
  <div class="workspace-rail" :data-workspace-mode="mode.id">
    <div class="workspace-rail__mode">
      <span class="workspace-rail__mode-dot" />
      <span class="workspace-rail__mode-label">{{ t(mode.labelKey) }}</span>
      <span class="workspace-rail__mode-hint">{{ t('workspace.mode.current') }}</span>
    </div>

    <button v-if="cta" class="workspace-rail__cta" type="button" @click="go(cta.to)">
      <Icon :name="cta.icon" :size="15" />
      <span>{{ cta.label }}</span>
    </button>

    <nav class="workspace-rail__nav" :aria-label="t('workspace.nav.primaryLabel')">
      <button
        v-for="item in primary"
        :key="item.path"
        type="button"
        class="workspace-rail__item"
        :class="{ 'is-active': isActive(item.path) }"
        :aria-current="isActive(item.path) ? 'page' : undefined"
        :data-workspace-item="item.path"
        @click="go(item.path)"
      >
        <Icon :name="item.icon" :size="16" />
        <span class="workspace-rail__item-label">{{ t(item.labelKey) }}</span>
      </button>
    </nav>

    <button
      class="workspace-rail__all"
      type="button"
      :aria-expanded="showAll"
      data-testid="workspace-all-tools"
      @click="emit('toggle-all')"
    >
      <Icon name="chevronDown" :size="14" :class="{ 'is-open': showAll }" />
      <span>{{ t('workspace.allTools') }}</span>
    </button>

    <div v-if="showAll" class="workspace-rail__groups">
      <section
        v-for="group in groups"
        :key="group.id"
        class="workspace-rail__group"
        :data-tools-group="group.id"
      >
        <p class="workspace-rail__group-title">{{ group.title }}</p>
        <template v-if="group.id === 'Observe' && observeHub">
          <button
            type="button"
            class="workspace-rail__item workspace-rail__item--small"
            :class="{ 'is-active': isActive(observeHub.path) }"
            :data-tools-path="observeHub.path"
            @click="go(observeHub.path)"
          >
            <Icon :name="observeHub.icon" :size="14" />
            <span class="workspace-rail__item-label">{{ observeHub.title }}</span>
          </button>
          <button
            v-if="observeRest.length"
            type="button"
            class="workspace-rail__item workspace-rail__item--small"
            :aria-expanded="observeExpanded"
            data-testid="workspace-observe-toggle"
            @click="observeExpanded = !observeExpanded"
          >
            <Icon name="chevronDown" :size="14" :class="{ 'is-open': observeExpanded }" />
            <span class="workspace-rail__item-label">
              {{ observeExpanded ? t('workspace.observeLess') : t('workspace.observeMore', { count: observeRest.length }) }}
            </span>
          </button>
          <template v-if="observeExpanded">
            <button
              v-for="item in observeRest"
              :key="item.path"
              type="button"
              class="workspace-rail__item workspace-rail__item--small"
              :class="{ 'is-active': isActive(item.path) }"
              :data-tools-path="item.path"
              @click="go(item.path)"
            >
              <Icon :name="item.icon" :size="14" />
              <span class="workspace-rail__item-label">{{ item.title }}</span>
            </button>
          </template>
        </template>
        <template v-else>
          <button
            v-for="item in group.items"
            :key="item.path"
            type="button"
            class="workspace-rail__item workspace-rail__item--small"
            :class="{ 'is-active': isActive(item.path) }"
            :data-tools-path="item.path"
            @click="go(item.path)"
          >
            <Icon :name="item.icon" :size="14" />
            <span class="workspace-rail__item-label">{{ item.title }}</span>
          </button>
        </template>
      </section>
    </div>
  </div>
</template>

<style scoped>
.workspace-rail {
  display: flex;
  flex-direction: column;
  gap: var(--sp-1);
  padding: 0 var(--sp-3) var(--sp-2);
  min-height: 0;
  max-height: 52vh;
  flex: 0 1 auto;
  overflow-y: auto;
  overscroll-behavior: contain;
}

.workspace-rail__mode {
  display: flex;
  align-items: baseline;
  gap: var(--sp-2);
  padding: 2px 2px var(--sp-1);
  color: var(--text-dim);
  font-size: var(--fs-2xs);
}

.workspace-rail__mode-dot {
  width: 6px;
  height: 6px;
  border-radius: 50%;
  background: var(--accent);
  flex: none;
}

.workspace-rail__mode-label {
  color: var(--text);
  font-size: var(--fs-xs);
  font-weight: 700;
}

.workspace-rail__mode-hint {
  margin-left: auto;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.workspace-rail__cta {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  width: 100%;
  height: 36px;
  padding: 0 var(--sp-3);
  border: 1px solid color-mix(in srgb, var(--accent) 45%, transparent);
  border-radius: var(--radius-md);
  background: color-mix(in srgb, var(--accent) 16%, transparent);
  color: var(--text);
  font: inherit;
  font-size: var(--fs-xs);
  font-weight: 600;
  cursor: pointer;
}

.workspace-rail__cta:hover {
  background: color-mix(in srgb, var(--accent) 24%, transparent);
}

.workspace-rail__nav {
  display: flex;
  flex-direction: column;
  gap: 1px;
}

.workspace-rail__section {
  margin: var(--sp-2) 0 2px;
  padding: 0 var(--sp-2);
  color: var(--text-dim);
  font-size: var(--fs-2xs);
  font-weight: 700;
  letter-spacing: 0.08em;
  text-transform: uppercase;
}

.workspace-rail__item {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  width: 100%;
  min-height: 32px;
  padding: 0 var(--sp-2);
  border: 1px solid transparent;
  border-radius: var(--radius-sm);
  background: transparent;
  color: var(--text-muted);
  font: inherit;
  font-size: var(--fs-xs);
  text-align: left;
  cursor: pointer;
}

.workspace-rail__item:hover {
  color: var(--text);
  background: color-mix(in srgb, var(--accent) 10%, transparent);
}

.workspace-rail__item.is-active {
  color: var(--text);
  background: color-mix(in srgb, var(--accent) 16%, transparent);
  border-color: color-mix(in srgb, var(--accent) 30%, transparent);
}

.workspace-rail__item--small {
  min-height: 28px;
  font-size: var(--fs-2xs);
}

.workspace-rail__item-label {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.workspace-rail__all {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  width: 100%;
  height: 30px;
  margin-top: var(--sp-1);
  padding: 0 var(--sp-2);
  border: none;
  border-top: 1px solid var(--border);
  background: transparent;
  color: var(--text-dim);
  font: inherit;
  font-size: var(--fs-2xs);
  cursor: pointer;
}

.workspace-rail__all:hover {
  color: var(--text);
}

.workspace-rail__all .icon {
  transition: transform var(--dur-fast) var(--ease-standard);
}

.workspace-rail__all .icon.is-open {
  transform: rotate(180deg);
}

.workspace-rail__groups {
  min-height: 0;
  max-height: 42vh;
  overflow: auto;
  padding-top: var(--sp-1);
}

.workspace-rail__group {
  margin-bottom: var(--sp-2);
}

.workspace-rail__group-title {
  margin: 0 0 2px;
  padding: 0 var(--sp-2);
  color: var(--text-dim);
  font-size: var(--fs-2xs);
  font-weight: 700;
  letter-spacing: 0.04em;
  text-transform: uppercase;
}
</style>
