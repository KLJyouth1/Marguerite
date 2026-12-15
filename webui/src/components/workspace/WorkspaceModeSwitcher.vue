<!--
  Top-left workspace switcher (Video / Coding / Office / Home).

  Owns only the product-level shell axis. The 3×3 agent intensity lives in
  ModeBadge and is intentionally untouched here: switching workbench must not
  silently rewrite how hard the agent thinks.

  A-08 follow-up (2026-12-01): ids unified with ModesView's system
  (`video | coding | office | home`, key `marguerite.modes.mode.v1`).
  The old `megvideo | work | code` ids are gone; the labels below are the
  canonical English names from `components/marguerite/tokens.ts`.
-->
<script setup lang="ts">
import { computed } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { useI18n } from 'vue-i18n'
import {
  WORKSPACE_MODES,
  useWorkspaceModeStore,
  type WorkspaceModeId,
} from '@/stores/workspaceMode'

const { t } = useI18n()
const route = useRoute()
const router = useRouter()
const store = useWorkspaceModeStore()

const current = computed(() => store.mode)

/** Product names are proper nouns; the rail label below carries the locale. */
const MODE_LABELS: Record<WorkspaceModeId, string> = {
  video: 'Video',
  office: 'Office',
  coding: 'Coding',
  home: 'Home',
}

function choose(id: WorkspaceModeId) {
  // Clicking the already-active workbench is a no-op: on a shared surface such
  // as /artifacts it must not bounce the user back to the mode landing page.
  if (current.value === id) return
  store.setMode(id)
  // Idempotent when the current route already belongs to the target mode;
  // otherwise land on that mode's canonical first screen. Home owns no
  // routes, so choosing it always lands on the mode chooser (/modes).
  if (!store.ownsPath(route.path, id)) {
    const target = WORKSPACE_MODES.find(mode => mode.id === id)
    if (target) void router.push(target.defaultRoute)
  }
}
</script>

<template>
  <div class="workspace-switcher-host">
    <div
      class="workspace-switcher"
      role="tablist"
      :aria-label="t('workspace.mode.switcherLabel')"
    >
      <button
        v-for="mode in WORKSPACE_MODES"
        :key="mode.id"
        type="button"
        class="workspace-switcher__item"
        :class="{ 'is-active': current === mode.id }"
        role="tab"
        :aria-selected="current === mode.id"
        :data-testid="`workspace-mode-${mode.id}`"
        :title="t(mode.labelKey)"
        @click="choose(mode.id)"
      >
        <span class="workspace-switcher__label">{{ MODE_LABELS[mode.id] }}</span>
      </button>
    </div>
  </div>
</template>

<style scoped>
/*
  容器查询宿主：侧栏宽度是用户可调的（240–480px + 抽屉 280px），媒体查询看
  视口宽度猜不准这里有多少空间；以自身宽度决定单排/两列，才不会再截出
  「Codi...」。
*/
.workspace-switcher-host {
  container-type: inline-size;
}

.workspace-switcher {
  display: grid;
  /* 默认 2×2：紧凑/默认/抽屉侧栏宽度放不下四个完整标签，单排四列会把
     「Coding」裁成「Codi...」。标签完整性优先于单排。 */
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: var(--sp-1);
  margin: 0 var(--sp-3) var(--sp-2);
  padding: var(--sp-1);
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-elevated);
}

/* 宽侧栏（wide/custom 预设，≥480px 可用宽）回到单排四列；标签仍全显。 */
@container (min-width: 480px) {
  .workspace-switcher {
    grid-template-columns: repeat(4, minmax(0, 1fr));
  }
}

.workspace-switcher__item {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  min-width: 0;
  height: 30px;
  padding: 0 4px;
  border: 1px solid transparent;
  border-radius: var(--radius-sm);
  background: transparent;
  color: var(--text-dim);
  font: inherit;
  font-size: var(--fs-xs);
  font-weight: 600;
  cursor: pointer;
  transition: background var(--dur-fast) var(--ease-standard), color var(--dur-fast) var(--ease-standard);
}

.workspace-switcher__item:hover {
  color: var(--text);
  background: color-mix(in srgb, var(--accent) 10%, transparent);
}

.workspace-switcher__item.is-active {
  color: var(--text);
  background: color-mix(in srgb, var(--accent) 20%, transparent);
  border-color: color-mix(in srgb, var(--accent) 45%, transparent);
}

/* 禁 ellipsis：宁可换行成两列网格，也不裁标签（工单 C·SHELL-2）。 */
.workspace-switcher__label {
  white-space: nowrap;
}
</style>
