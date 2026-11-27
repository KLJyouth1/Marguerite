<!--
  设置内的「目的地分区」（信息架构收敛，2026-11-03）。

  左栏收敛后，从侧栏撤下的所有目的地仍然**真实可达**：这里按用途分组成卡片，
  点击进入原来的工作区（不新增路由、不复制页面）。三个分区（工作区 / 运行观测 /
  资源库）合计覆盖全部撤下的入口，缺一条由 `router/primaryRail.test.ts` 判红。
-->
<template>
  <div class="hub-panel">
    <header class="hub-panel__head">
      <h3 class="hub-panel__title">{{ t(`settings.hub.${sectionId}.title`) }}</h3>
      <p class="hub-panel__desc">{{ t(`settings.hub.${sectionId}.desc`) }}</p>
    </header>

    <!-- 能力包不属于任何页面：它是对话内的可展开面板。这里只给一个打开入口。 -->
    <section v-if="sectionId === 'workspace'" class="hub-packs">
      <div class="hub-packs__copy">
        <h4 class="hub-group__title">{{ t('settings.hub.packs.title') }}</h4>
        <p class="hub-packs__desc">{{ t('settings.hub.packs.desc') }}</p>
      </div>
      <button type="button" class="btn btn--ghost" data-testid="settings-open-packs" @click="openPacks">
        {{ t('settings.hub.packs.open') }}
      </button>
    </section>

    <section v-for="group in groups" :key="group.id" class="hub-group">
      <h4 class="hub-group__title">{{ t(group.titleKey) }}</h4>
      <div class="hub-grid">
        <RouterLink
          v-for="item in group.items"
          :key="item.path"
          class="hub-card"
          :to="{ path: item.path }"
          :data-hub-path="item.path"
        >
          <span class="hub-card__icon"><Icon :name="item.icon" :size="16" /></span>
          <span class="hub-card__body">
            <span class="hub-card__label" :title="labelFor(item.path)">{{ labelFor(item.path) }}</span>
            <span class="hub-card__path" :title="item.path">{{ item.path }}</span>
          </span>
          <span v-if="item.workspace" class="hub-card__tag">{{ t('settings.hub.workspaceTag') }}</span>
        </RouterLink>
      </div>
    </section>
  </div>
</template>

<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import Icon from '@/components/Icon.vue'
import { getNavLabelForPath } from '@/router/nav'
import {
  DESTINATION_SECTIONS,
  type DestinationSectionId,
} from '@/components/settings/settingsDestinations'
import { useCapabilityPacks } from '@/capabilities/packs/store'

const props = defineProps<{ sectionId: DestinationSectionId }>()
const { t } = useI18n()
const packs = useCapabilityPacks()

const groups = computed(() => (
  DESTINATION_SECTIONS.find(section => section.id === props.sectionId)?.groups ?? []
))

function labelFor(path: string): string {
  return getNavLabelForPath(path)
}

function openPacks() {
  packs.openPanel({ reason: 'settings-entry' })
}
</script>

<style scoped>
.hub-panel {
  display: flex;
  flex-direction: column;
  gap: var(--sp-4);
}

.hub-panel__title {
  font-size: var(--fs-md);
  margin: 0 0 var(--sp-1);
}

.hub-panel__desc {
  color: var(--text-muted);
  font-size: var(--fs-sm);
  margin: 0;
  max-width: 68ch;
}

.hub-packs {
  align-items: center;
  background: var(--bg-elevated);
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  display: flex;
  gap: var(--sp-3);
  justify-content: space-between;
  padding: var(--sp-3);
}

.hub-packs__copy {
  min-width: 0;
}

.hub-packs__desc {
  color: var(--text-muted);
  font-size: var(--fs-sm);
  margin: var(--sp-1) 0 0;
}

.hub-group {
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
}

.hub-group__title {
  color: var(--text-muted);
  font-size: var(--fs-xs);
  font-weight: 600;
  letter-spacing: 0.04em;
  margin: 0;
  text-transform: uppercase;
}

.hub-grid {
  display: grid;
  gap: var(--sp-2);
  grid-template-columns: repeat(auto-fill, minmax(220px, 1fr));
}

.hub-card {
  align-items: center;
  background: var(--bg-surface);
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  color: var(--text);
  display: flex;
  gap: var(--sp-2);
  min-width: 0;
  padding: var(--sp-2) var(--sp-3);
  text-decoration: none;
}

.hub-card:hover {
  background: var(--bg-hover);
  border-color: var(--border-strong);
}

.hub-card:focus-visible {
  outline: 2px solid var(--accent);
  outline-offset: 2px;
}

.hub-card__icon {
  color: var(--text-muted);
  display: inline-flex;
  flex-shrink: 0;
}

.hub-card__body {
  display: flex;
  flex-direction: column;
  min-width: 0;
}

.hub-card__label {
  font-size: var(--fs-sm);
  font-weight: 600;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.hub-card__path {
  color: var(--text-dim);
  font-family: var(--font-mono);
  font-size: var(--fs-2xs);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.hub-card__tag {
  background: var(--bg-elevated);
  border-radius: var(--radius-sm);
  color: var(--text-muted);
  flex-shrink: 0;
  font-size: var(--fs-2xs);
  padding: 2px 6px;
}
</style>
