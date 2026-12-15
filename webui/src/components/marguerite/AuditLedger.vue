<!--
  AuditLedger.vue — Marguerite 设备操控的审计台账。
  设计见 docs/design/device-control-2026-11-30.md §4.5。

  诚实边界：
  - 本组件只渲染 props 传进来的真实记录，不产生、不推断任何条目；
    没有后端结果的动作在台账里是 `not-executed`，不写成已完成。
  - 截图只按宿主给的本地路径展示；没有截图时写“无截图存证”，
    绝不拿占位图冒充。
  - 回放是只看不重做：点“回放”只发 `replay-entry` 事件（带当时截图
    与动作描述的展示数据），绝不重新执行那个动作。
  - “清空”只发 `clear-ledger` 事件，由宿主决定是否真的清掉台账与截图。
-->
<template>
  <section
    class="audit-ledger"
    :data-mode="mode"
    :style="cssVars"
    :aria-label="t('auditLedger.x1')"
  >
    <header class="audit-ledger__header">
      <h2 class="audit-ledger__title">{{ t('auditLedger.x2') }}</h2>
      <p class="audit-ledger__summary" data-testid="audit-summary">
{{ t('auditLedger.x3') }} {{ summary.total }} {{ t('auditLedger.x4') }} {{ summary.done }} {{ t('auditLedger.x5') }}
        {{ summary.failed }} {{ t('auditLedger.x6') }} {{ summary.denied }} {{ t('auditLedger.x7') }}
        {{ summary.stopped }} {{ t('auditLedger.x8') }} {{ summary.notExecuted }}
      </p>
    </header>

    <div class="audit-ledger__filters">
      <label class="audit-ledger__filter">
{{ t('auditLedger.x9') }}
        <select data-testid="audit-filter-tier" @change="onTierChange">
          <option value="">{{ t('market.tab.all') }}</option>
          <option value="L0">{{ t('auditLedger.x10') }}</option>
          <option value="L1">{{ t('auditLedger.x11') }}</option>
          <option value="L2">{{ t('auditLedger.x12') }}</option>
          <option value="L3">{{ t('auditLedger.x13') }}</option>
        </select>
      </label>
      <label class="audit-ledger__filter">
{{ t('settings.crossProjectMemory.kinds.toolResult') }}
        <select data-testid="audit-filter-result" @change="onResultChange">
          <option value="">{{ t('market.tab.all') }}</option>
          <option value="done">{{ t('workbench.goal.status.completed') }}</option>
          <option value="failed">{{ t('islandGame.quest.status.failed') }}</option>
          <option value="denied">{{ t('chat.approval.outcomeDenied') }}</option>
          <option value="stopped">{{ t('setup.runtime.statusStopped') }}</option>
          <option value="not-executed">{{ t('chat.line.run.statusNotRun') }}</option>
        </select>
      </label>
      <button
        type="button"
        class="audit-ledger__clear"
        data-testid="audit-clear"
        :disabled="entries.length === 0"
        @click="emit('clear-ledger')"
      >
{{ t('auditLedger.x14') }}
      </button>
    </div>

    <ul v-if="visibleEntries.length" class="audit-ledger__list">
      <li
        v-for="entry in visibleEntries"
        :key="entry.id"
        class="audit-ledger__entry"
        :data-testid="`audit-entry-${entry.id}`"
        :data-tier="entry.tier"
        :data-result="entry.result"
      >
        <div class="audit-ledger__entry-head">
          <span class="audit-ledger__entry-title">{{ entry.action.label }}</span>
          <span class="audit-ledger__entry-result" :data-testid="`audit-result-${entry.id}`">
            {{ auditResultLabel(entry.result) }}
          </span>
        </div>
        <p class="audit-ledger__entry-meta">
          <time :datetime="entry.at">{{ formatTime(entry.at) }}</time>
          · {{ tierLabel(entry.tier) }} {{ t('auditLedger.x15') }} {{ entry.action.target }}
          · 来源：{{ entry.source === 'user' ? t('settings.crossProjectMemory.kinds.userMessage') : 'Mallow' }}
        </p>
        <p class="audit-ledger__entry-detail">{{ entry.detail }}</p>
        <p v-if="entry.approvalId" class="audit-ledger__entry-approval">
{{ t('auditLedger.x16') }} {{ entry.approvalId }}
        </p>
        <p v-else-if="entry.tier === 'L2' || entry.tier === 'L3'" class="audit-ledger__entry-approval">
{{ t('auditLedger.x17') }}
        </p>
        <div class="audit-ledger__entry-shots">
          <figure v-if="entry.screenshotBefore" class="audit-ledger__shot">
            <img :src="entry.screenshotBefore" :alt="t('auditLedger.x18')" />
            <figcaption>{{ t('auditLedger.x19') }}</figcaption>
          </figure>
          <figure v-if="entry.screenshotAfter" class="audit-ledger__shot">
            <img :src="entry.screenshotAfter" :alt="t('auditLedger.x20')" />
            <figcaption>{{ t('auditLedger.x21') }}</figcaption>
          </figure>
          <p
            v-if="!entry.screenshotBefore && !entry.screenshotAfter"
            class="audit-ledger__no-shot"
          >
{{ t('auditLedger.x22') }}
          </p>
        </div>
        <button
          type="button"
          class="audit-ledger__replay"
          :data-testid="`audit-replay-${entry.id}`"
          @click="onReplay(entry)"
        >
{{ t('auditLedger.x23') }}
        </button>
      </li>
    </ul>
    <p v-else class="audit-ledger__empty">
{{ t('auditLedger.x24') }}
    </p>

    <div v-if="replay" class="audit-ledger__replay-view" data-testid="audit-replay-view" role="dialog" :aria-label="t('harness.detail.replay')">
      <h3 class="audit-ledger__replay-title">{{ t('auditLedger.x25') }} {{ replay.title }}</h3>
      <p class="audit-ledger__replay-meta">
        {{ formatTime(replay.at) }} · {{ tierLabel(replay.tier) }} ·
        {{ auditResultLabel(replay.result) }}
      </p>
      <p class="audit-ledger__replay-detail">{{ replay.detail }}</p>
      <div v-if="replay.screenshots.length" class="audit-ledger__entry-shots">
        <figure
          v-for="(shot, index) in replay.screenshots"
          :key="shot"
          class="audit-ledger__shot"
        >
          <img :src="shot" :alt="t('auditLedger.replayShotAlt', { n: index + 1 })" />
          <figcaption>{{ t('workbench.browserCdp.refresh') }} {{ index + 1 }}</figcaption>
        </figure>
      </div>
      <p v-else class="audit-ledger__no-shot">{{ t('auditLedger.x26') }}</p>
      <p class="audit-ledger__replay-note">{{ t('auditLedger.x27') }}</p>
      <button type="button" class="audit-ledger__replay" data-testid="audit-replay-close" @click="replay = null">
{{ t('auditLedger.x28') }}
      </button>
    </div>
  </section>
</template>

<script setup lang="ts">
import { computed, ref } from 'vue'
import type { CSSProperties } from 'vue'
import { modeCssVars } from './tokens'
import type { ModeId } from './tokens'
import {
  auditResultLabel,
  filterEntries,
  replayEntry,
  summarizeLedger,
} from '../../composables/useDeviceAudit'
import type {
  DeviceAuditEntry,
  DeviceAuditResult,
} from '../../composables/useDeviceAudit'
import { tierLabel } from '../../composables/useDeviceControl'
import type { DeviceRiskTier } from '../../composables/useDeviceControl'
import { useI18n } from 'vue-i18n'

const { t } = useI18n()

export interface AuditLedgerProps {
  mode?: ModeId
  entries?: DeviceAuditEntry[]
}

const props = withDefaults(defineProps<AuditLedgerProps>(), {
  mode: 'home',
  entries: () => [],
})

const emit = defineEmits<{
  /** 用户点了某条的回放：带只看不重做的展示数据，宿主只做展示。 */
  (e: 'replay-entry', payload: ReturnType<typeof replayEntry> & { id: string }): void
  /** 用户点了清空：由宿主决定是否真的清掉台账与截图。 */
  (e: 'clear-ledger'): void
}>()

const cssVars = computed<CSSProperties>(() => modeCssVars(props.mode) as CSSProperties)

const tierFilter = ref<DeviceRiskTier | null>(null)
const resultFilter = ref<DeviceAuditResult | null>(null)
const replay = ref<(ReturnType<typeof replayEntry> & { id: string }) | null>(null)

const summary = computed(() => summarizeLedger(props.entries))
const visibleEntries = computed(() =>
  filterEntries(props.entries, { tier: tierFilter.value, result: resultFilter.value }),
)

function onTierChange(event: Event): void {
  const el = event.target as HTMLSelectElement | null
  const value = el?.value ?? ''
  tierFilter.value = value === '' ? null : (value as DeviceRiskTier)
}

function onResultChange(event: Event): void {
  const el = event.target as HTMLSelectElement | null
  const value = el?.value ?? ''
  resultFilter.value = value === '' ? null : (value as DeviceAuditResult)
}

function onReplay(entry: DeviceAuditEntry): void {
  const data = { ...replayEntry(entry), id: entry.id }
  replay.value = data
  emit('replay-entry', data)
}

function formatTime(iso: string): string {
  const date = new Date(iso)
  if (Number.isNaN(date.getTime())) return iso
  return date.toLocaleString('zh-CN', { hour12: false })
}
</script>

<style scoped>
.audit-ledger {
  display: flex;
  flex-direction: column;
  gap: var(--sp-3);
  padding: var(--sp-4);
  background: var(--mode-surface);
  color: var(--mode-ink);
  border: 1px solid var(--mode-border);
  border-radius: var(--radius-md);
  font-family: var(--font-body);
}
.audit-ledger__title {
  margin: 0;
  font-size: 16px;
}
.audit-ledger__summary {
  margin: var(--sp-1) 0 0;
  color: var(--mode-muted);
  font-size: 13px;
}
.audit-ledger__filters {
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-2);
  align-items: center;
}
.audit-ledger__filter {
  font-size: 13px;
  color: var(--mode-muted);
  display: flex;
  gap: var(--sp-2);
  align-items: center;
}
.audit-ledger__filter select {
  font: inherit;
  color: var(--mode-ink);
  background: var(--mode-surface-raised);
  border: 1px solid var(--mode-border-strong);
  border-radius: var(--radius-sm);
  padding: var(--sp-1) var(--sp-2);
}
.audit-ledger__clear,
.audit-ledger__replay {
  cursor: pointer;
  border: 1px solid var(--mode-border);
  border-radius: 999px;
  background: var(--mode-surface-raised);
  color: var(--mode-ink);
  padding: var(--sp-2) var(--sp-4);
  font: inherit;
  font-size: 13px;
}
.audit-ledger__clear:disabled {
  cursor: not-allowed;
  opacity: 0.5;
}
.audit-ledger__list {
  list-style: none;
  margin: 0;
  padding: 0;
  display: flex;
  flex-direction: column;
  gap: var(--sp-3);
}
.audit-ledger__entry {
  border: 1px solid var(--mode-border);
  border-radius: var(--radius-sm);
  padding: var(--sp-3);
  background: var(--mode-bg);
}
.audit-ledger__entry-head {
  display: flex;
  justify-content: space-between;
  gap: var(--sp-2);
}
.audit-ledger__entry-title {
  font-weight: 600;
  font-size: 14px;
}
.audit-ledger__entry-result {
  font-size: 12px;
  color: var(--mode-muted);
  white-space: nowrap;
}
.audit-ledger__entry-meta,
.audit-ledger__entry-detail,
.audit-ledger__entry-approval {
  margin: var(--sp-2) 0 0;
  font-size: 13px;
  color: var(--mode-muted);
}
.audit-ledger__entry-shots {
  display: flex;
  gap: var(--sp-2);
  margin-top: var(--sp-2);
  flex-wrap: wrap;
}
.audit-ledger__shot {
  margin: 0;
}
.audit-ledger__shot img {
  display: block;
  max-width: 160px;
  border-radius: var(--radius-sm);
  border: 1px solid var(--mode-border);
}
.audit-ledger__shot figcaption {
  font-size: 12px;
  color: var(--mode-muted);
  margin-top: var(--sp-1);
}
.audit-ledger__no-shot {
  font-size: 13px;
  color: var(--mode-muted);
  margin: var(--sp-2) 0 0;
}
.audit-ledger__replay {
  margin-top: var(--sp-3);
}
.audit-ledger__empty {
  color: var(--mode-muted);
  font-size: 13px;
  margin: 0;
}
.audit-ledger__replay-view {
  border: 1px solid var(--mode-accent);
  border-radius: var(--radius-sm);
  padding: var(--sp-3);
  background: var(--mode-bg);
}
.audit-ledger__replay-title {
  margin: 0;
  font-size: 14px;
}
.audit-ledger__replay-meta,
.audit-ledger__replay-detail,
.audit-ledger__replay-note {
  margin: var(--sp-2) 0 0;
  font-size: 13px;
  color: var(--mode-muted);
}
</style>
