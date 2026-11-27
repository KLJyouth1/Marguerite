<!--
  Top-left workspace switcher (MegVideo / Work / Code).

  Owns only the product-level shell axis. The 3×3 agent intensity lives in
  ModeBadge and is intentionally untouched here: switching workbench must not
  silently rewrite how hard the agent thinks.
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
  megvideo: 'MegVideo',
  work: 'Work',
  code: 'Code',
}

function choose(id: WorkspaceModeId) {
  // Clicking the already-active workbench is a no-op: on a shared surface such
  // as /artifacts it must not bounce the user back to the mode landing page.
  if (current.value === id) return
  store.setMode(id)
  // Idempotent when the current route already belongs to the target mode;
  // otherwise land on that mode's canonical first screen.
  if (!store.ownsPath(route.path, id)) {
    const target = WORKSPACE_MODES.find(mode => mode.id === id)
    if (target) void router.push(target.defaultRoute)
  }
}
</script>

<template>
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
</template>

<style scoped>
.workspace-switcher {
  display: grid;
  grid-template-columns: minmax(0, 1.45fr) minmax(0, 0.8fr) minmax(0, 0.8fr);
  gap: var(--sp-1);
  margin: 0 var(--sp-3) var(--sp-2);
  padding: var(--sp-1);
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-elevated);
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
  font-size: var(--fs-2xs);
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
.workspace-switcher__label {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
</style>
