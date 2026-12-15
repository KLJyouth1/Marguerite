<!--
  VmEventLog.vue — VM 控制台第四区：本地事件时间线。

  记录来源全部是 stores/vm.ts 的真实动作（状态迁移、会话开始/结束、
  审批决定、快照动作、设置变更、方法缺失留痕），存 localStorage，
  可一键清空。文案模板走 i18n，params 是数据值（会话 id 等）不翻译。
-->
<template>
  <section class="vm-panel" data-testid="vm-event-panel">
    <div class="vm-panel__head">
      <h2 class="vm-panel__title">{{ t('vm.events.heading') }}</h2>
      <button
        type="button"
        class="btn btn--sm btn--ghost"
        data-testid="vm-events-clear"
        :disabled="!vm.events.length"
        @click="clearWithLog"
      >
        <Icon name="trash" :size="14" /><span>{{ t('vm.events.clear') }}</span>
      </button>
    </div>

    <ol v-if="vm.events.length" class="vm-timeline" data-testid="vm-timeline">
      <li v-for="event in vm.events" :key="event.id" class="vm-timeline__item">
        <span class="vm-timeline__time">{{ formatTime(event.atMs) }}</span>
        <span class="vm-timeline__dot" :data-kind="event.kind" aria-hidden="true" />
        <span class="vm-timeline__text">{{ describe(event) }}</span>
      </li>
    </ol>
    <p v-else class="vm-empty" data-testid="vm-events-empty">{{ t('vm.events.empty') }}</p>

    <p class="vm-contract-note">{{ t('vm.contract.note') }}</p>
  </section>
</template>

<script setup lang="ts">
import { useI18n } from 'vue-i18n'
import Icon from '@/components/Icon.vue'
import { useVmStore, type VmEvent } from '@/stores/vm'

const { t } = useI18n()
const vm = useVmStore()

/** kind → 标题模板 key；params 原样传给 i18n 插值。 */
const KIND_KEY: Record<VmEvent['kind'], string> = {
  status: 'vm.events.kindStatus',
  'session-start': 'vm.events.kindSessionStart',
  'session-end': 'vm.events.kindSessionEnd',
  'approval-allow': 'vm.events.kindApprovalAllow',
  'approval-deny': 'vm.events.kindApprovalDeny',
  snapshot: 'vm.events.kindSnapshot',
  'snapshot-restore': 'vm.events.kindSnapshotRestore',
  'gateway-missing': 'vm.events.kindGatewayMissing',
  error: 'vm.events.kindError',
  setting: 'vm.events.kindSetting',
}

function describe(event: VmEvent): string {
  const key = KIND_KEY[event.kind] ?? 'vm.events.kindSetting'
  // 状态迁移的 from/to 也是枚举词：能用 vm.state.* 翻就翻，翻不了原样显示。
  const params: Record<string, string | number> = { ...event.params }
  if (event.kind === 'status') {
    if (params.from && `vm.state.${params.from}` !== t(`vm.state.${params.from}`)) {
      params.from = t(`vm.state.${params.from}`)
    }
    if (params.to && `vm.state.${params.to}` !== t(`vm.state.${params.to}`)) {
      params.to = t(`vm.state.${params.to}`)
    }
  }
  return t(key, params)
}

function formatTime(ms: number): string {
  const date = new Date(ms)
  return Number.isNaN(date.getTime()) ? String(ms) : date.toLocaleTimeString()
}

function clearWithLog(): void {
  vm.clearEvents()
}
</script>
