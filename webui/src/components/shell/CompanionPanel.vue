<!--
  CompanionPanel — 桌面端四支柱侧panel（视觉调研 2026-12-02 图 4-7 muse.ai 右panel）。
  Today / 任务 / 记忆 / Mallow 四 tab：
    · Today：实时状态 chips（运行/审批，断连显示「—」不造假）+ 四支柱快捷入口 + 养成摘要；
    · 任务：复用 CronView（定时任务真视图）；
    · 记忆：复用 MemoryView（记忆真视图）；
    · Mallow：DollCompanion 状态形象 + 养成徽章 + 进桌宠页入口。
  数据全部来自既有 store / 组合式函数，不新增后端、不编造计数。
-->
<template>
  <aside class="companion-panel" role="complementary" :aria-label="t('companion.title')">
    <header class="companion-panel__head">
      <div class="companion-panel__tabs" role="tablist">
        <button
          v-for="tab in tabs"
          :key="tab.id"
          type="button"
          role="tab"
          :aria-selected="active === tab.id"
          class="companion-panel__tab"
          :class="{ 'is-active': active === tab.id }"
          @click="active = tab.id"
        >{{ t(tab.labelKey) }}</button>
      </div>
      <button type="button" class="companion-panel__close" :aria-label="t('companion.close')" @click="emit('close')">✕</button>
    </header>

    <div class="companion-panel__body">
      <template v-if="active === 'today'">
        <div class="companion-panel__chips">
          <span class="companion-panel__chip">{{ t('companion.running') }} {{ runningCount === null ? '—' : runningCount }}</span>
          <span class="companion-panel__chip" :class="{ 'is-alert': (approvalCount ?? 0) > 0 }">{{ t('companion.approvals') }} {{ approvalCount === null ? '—' : approvalCount }}</span>
        </div>
        <button v-for="q in quick" :key="q.route" type="button" class="companion-panel__quick" @click="emit('navigate', q.route)">
          <strong>{{ t(q.labelKey) }}</strong>
          <span>{{ t(q.descKey) }}</span>
        </button>
        <div class="companion-panel__growth">
          <strong>{{ t('companion.growth') }}</strong>
          <span>{{ stageLabel }} · {{ t('companion.affection') }} {{ growth.state.value.affection }} · {{ t('companion.streak') }} {{ growth.state.value.streakDays }}</span>
        </div>
      </template>
      <CronView v-else-if="active === 'tasks'" />
      <MemoryView v-else-if="active === 'memory'" />
      <template v-else>
        <div class="companion-panel__mallow">
          <DollCompanion state="idle" mode="home" :size="96" />
          <strong>{{ t('companion.mallowName') }}</strong>
          <span>{{ stageLabel }} · {{ t('companion.affection') }} {{ growth.state.value.affection }}</span>
          <button type="button" class="companion-panel__quick" @click="emit('navigate', '/mallow-pet')">
            <strong>{{ t('companion.openMallow') }}</strong>
            <span>{{ t('companion.openMallowDesc') }}</span>
          </button>
        </div>
      </template>
    </div>
  </aside>
</template>

<script setup lang="ts">
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import CronView from '@/views/CronView.vue'
import MemoryView from '@/views/MemoryView.vue'
import DollCompanion from '@/components/marguerite/DollCompanion.vue'
import { useMallowGrowth, MALLOW_GROWTH_STAGE_LABELS } from '@/composables/useMallowGrowth'

const props = defineProps<{
  runningCount: number | null
  approvalCount: number | null
}>()
const emit = defineEmits<{
  (e: 'close'): void
  (e: 'navigate', route: string): void
}>()

const { t } = useI18n()
const active = ref<'today' | 'tasks' | 'memory' | 'mallow'>('today')
const growth = useMallowGrowth()
const stageLabel = computed(() => MALLOW_GROWTH_STAGE_LABELS[growth.stage.value] ?? '')

const tabs = [
  { id: 'today', labelKey: 'companion.tabToday' },
  { id: 'tasks', labelKey: 'companion.tabTasks' },
  { id: 'memory', labelKey: 'companion.tabMemory' },
  { id: 'mallow', labelKey: 'companion.tabMallow' },
] as const
const quick = [
  { route: '/task', labelKey: 'companion.quickTask', descKey: 'companion.quickTaskDesc' },
  { route: '/cron', labelKey: 'companion.quickCron', descKey: 'companion.quickCronDesc' },
  { route: '/memory', labelKey: 'companion.quickMemory', descKey: 'companion.quickMemoryDesc' },
  { route: '/mallow-pet', labelKey: 'companion.quickMallow', descKey: 'companion.quickMallowDesc' },
]
</script>

<style scoped>
.companion-panel {
  position: fixed;
  /* CH-1（2026-12-03）：让出顶栏高度，否则面板自己的 tab 头/关闭钮被
     顶栏（--layer-aux）盖住，用户无法在面板内切 tab / 关闭。 */
  top: var(--shell-topbar-h, 52px);
  right: 0;
  bottom: 0;
  width: min(460px, 92vw);
  /* CH-1：侧抽屉语义引用抽屉层 token，不写裸数字（原先 60 低于顶栏 100）。 */
  z-index: var(--layer-drawer);
  display: flex;
  flex-direction: column;
  background: var(--bg-surface);
  border-left: 1px solid var(--border);
  box-shadow: var(--shadow-lg);
}
.companion-panel__head {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  padding: var(--sp-3) var(--sp-3);
  border-bottom: 1px solid var(--border);
}
.companion-panel__tabs {
  display: flex;
  gap: var(--sp-1);
  flex: 1;
  background: var(--bg-surface-2);
  border-radius: var(--radius-pill);
  padding: var(--sp-1);
}
.companion-panel__tab {
  flex: 1;
  border: 0;
  background: transparent;
  color: var(--text-muted);
  border-radius: var(--radius-pill);
  padding: var(--sp-2) var(--sp-2);
  font-size: var(--fs-xs);
  cursor: pointer;
}
.companion-panel__tab.is-active {
  background: var(--bg-surface);
  color: var(--text);
  font-weight: 600;
}
.companion-panel__close {
  border: 0;
  background: transparent;
  color: var(--text-muted);
  cursor: pointer;
  font-size: 14px;
  padding: var(--sp-2);
}
.companion-panel__body {
  flex: 1;
  overflow: auto;
  padding: var(--sp-4);
  display: flex;
  flex-direction: column;
  gap: var(--sp-3);
}
.companion-panel__chips {
  display: flex;
  gap: var(--sp-2);
}
.companion-panel__chip {
  padding: var(--sp-1) var(--sp-3);
  border-radius: var(--radius-pill);
  background: var(--bg-surface-2);
  border: 1px solid var(--border);
  color: var(--text-muted);
  font-size: var(--fs-xs);
  font-variant-numeric: tabular-nums;
}
.companion-panel__chip.is-alert {
  border-color: color-mix(in srgb, var(--danger) 35%, var(--border));
  color: color-mix(in srgb, var(--danger) 85%, var(--text));
}
.companion-panel__quick {
  display: flex;
  flex-direction: column;
  gap: 2px;
  text-align: left;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-surface-2);
  padding: var(--sp-3) var(--sp-3);
  cursor: pointer;
  color: var(--text);
}
.companion-panel__quick span {
  color: var(--text-muted);
  font-size: var(--fs-xs);
}
.companion-panel__growth,
.companion-panel__mallow {
  display: flex;
  flex-direction: column;
  gap: var(--sp-1);
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  padding: var(--sp-3);
  color: var(--text);
}
.companion-panel__growth span,
.companion-panel__mallow span {
  color: var(--text-muted);
  font-size: var(--fs-xs);
}
.companion-panel__mallow {
  align-items: center;
  text-align: center;
}
</style>
