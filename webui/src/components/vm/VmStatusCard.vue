<!--
  VmStatusCard.vue — VM 控制台第一区：大状态卡与生命周期操作。

  诚实纪律（stores/vm.ts 头部注释同源）：
  · 网关没有 vm.* 时 status 恒为 'absent'，这里显示「等待网关提供 vm.status」，
    所有操作按钮禁用并写明原因（title 提示 + 面板脚注），绝不演成在线。
  · 关机与恢复快照是有损动作，必须经 ConfirmModal 二次确认。
-->
<template>
  <section class="vm-panel vm-status-block" :data-vm-state="vm.status" data-testid="vm-status-card">
    <div class="vm-panel__head">
      <h2 class="vm-panel__title">{{ t('vm.status.heading') }}</h2>
      <button
        type="button"
        class="btn btn--sm btn--ghost"
        data-testid="vm-refresh"
        :disabled="vm.refreshing"
        @click="void vm.refresh()"
      >
        <Icon name="refresh" :size="14" /><span>{{ t('vm.actions.refresh') }}</span>
      </button>
    </div>

    <div class="vm-status">
      <div
        class="vm-ring"
        :class="{
          'is-spinning': vm.status === 'starting' || vm.status === 'pausing',
          'is-breathing': vm.status === 'running',
        }"
        aria-hidden="true"
      >
        <span class="vm-ring__core">
          <Icon :name="ringIcon" :size="26" />
        </span>
      </div>
      <div class="vm-status__meta">
        <p class="vm-status__label" role="status" data-testid="vm-state-label">
          {{ t(`vm.state.${vm.status}`) }}
        </p>
        <p class="vm-status__hint" data-testid="vm-state-hint">{{ t(vm.statusHintKey) }}</p>
        <p v-if="vm.statusDetail" class="vm-status__detail">{{ vm.statusDetail }}</p>
        <p v-if="vm.lastCheckedAtMs" class="vm-status__detail">
          {{ t('vm.status.lastSeen', { time: formatTime(vm.lastCheckedAtMs) }) }}
        </p>
      </div>
    </div>

    <!-- 隔离后端边界：来自真实 RPC sandbox.provider.capabilities 的探针（与 vm.* 是否上线无关）。 -->
    <div
      class="vm-boundary"
      :class="vm.boundary?.probed && vm.boundary.reachable ? 'is-probed' : 'is-idle'"
      data-testid="vm-boundary"
      :title="vm.boundary?.reason || undefined"
    >
      <Icon :name="boundaryIcon" :size="13" />
      <span>{{ t(boundaryText.key, boundaryText.params ?? {}) }}</span>
      <span v-if="vm.boundaryCheckedAtMs" class="vm-boundary__time">
        {{ t('vm.boundary.checkedAt', { time: formatTime(vm.boundaryCheckedAtMs) }) }}
      </span>
    </div>

    <!-- 沙箱后端现状：真实 RPC sandbox.status 的投影（与 vm.* 是否上线无关）。 -->
    <div
      class="vm-boundary vm-sandbox"
      :class="vm.sandboxStatus?.probed && vm.sandboxStatus.reachable ? 'is-probed' : 'is-idle'"
      data-testid="vm-sandbox-status"
      :title="vm.sandboxStatus?.reason || undefined"
    >
      <Icon :name="sandboxIcon" :size="13" />
      <span>{{ t(sandboxText.key, sandboxText.params ?? {}) }}</span>
      <span v-if="vm.sandboxCheckedAtMs" class="vm-boundary__time">
        {{ t('vm.sandbox.checkedAt', { time: formatTime(vm.sandboxCheckedAtMs) }) }}
      </span>
    </div>
    <p
      v-if="vm.sandboxStatus?.reachable && vm.sandboxStatus.notCovered.length"
      class="vm-status__detail"
      data-testid="vm-sandbox-not-covered"
    >
      {{ t('vm.sandbox.notCovered', { entries: vm.sandboxStatus.notCovered.join(', ') }) }}
    </p>
    <!-- 还原点通道存在但入口不在本视图时，如实指路而不是假装可用。 -->
    <p
      v-if="vm.restorePointOwnedElsewhere"
      class="vm-disabled-note"
      data-testid="vm-restore-point-note"
    >
      {{ t('vm.restorePoint.ownedElsewhere') }}
    </p>

    <div class="vm-lifecycle">
      <button
        v-for="action in lifecycleActions"
        :key="action.id"
        type="button"
        class="btn btn--sm"
        :class="action.primary ? 'btn--primary' : 'btn--ghost'"
        :data-testid="`vm-action-${action.id}`"
        :disabled="Boolean(action.reason)"
        :title="action.reason ? t(action.reason) : undefined"
        @click="action.run()"
      >
        <Icon :name="action.icon" :size="14" /><span>{{ t(`vm.actions.${action.id}`) }}</span>
      </button>
    </div>

    <div v-if="firstDisabledReason" class="vm-disabled-note" data-testid="vm-disabled-note">
      {{ t('vm.actions.disabledLead') }} {{ t(firstDisabledReason) }}
    </div>

    <div class="vm-snapshot-bar">
      <input
        v-model="snapshotName"
        class="vm-input vm-input--wide"
        type="text"
        :placeholder="t('vm.actions.snapshotNamePlaceholder')"
        :aria-label="t('vm.actions.snapshotName')"
        data-testid="vm-snapshot-name"
      />
      <template v-if="vm.snapshots.length">
        <select
          v-model="restoreTargetId"
          class="vm-input"
          :aria-label="t('vm.actions.restore')"
          data-testid="vm-restore-select"
        >
          <option value="" disabled>{{ t('vm.actions.snapshotPick') }}</option>
          <option v-for="snap in vm.snapshots" :key="snap.id" :value="snap.id">
            {{ snap.name }}
          </option>
        </select>
      </template>
    </div>
    <p v-if="!vm.snapshots.length" class="vm-empty">{{ t('vm.actions.noSnapshots') }}</p>
  </section>
</template>

<script setup lang="ts">
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import Icon from '@/components/Icon.vue'
import { useConfirm } from '@/composables/useConfirm'
import { useVmStore } from '@/stores/vm'
import type { IconName } from '@/utils/icons'

const { t } = useI18n()
const vm = useVmStore()
const { confirm } = useConfirm()

const snapshotName = ref('')
const restoreTargetId = ref('')

const ringIcon = computed<IconName>(() => {
  switch (vm.status) {
    case 'running':
      return 'monitor'
    case 'starting':
    case 'pausing':
      return 'refresh'
    case 'paused':
      return 'pause'
    case 'error':
      return 'alertTriangle'
    case 'absent':
      return 'clock'
    default:
      // stopped
      return 'stop'
  }
})

// 边界探针文案：waiting=未探测/未连接；unreachable=探针失败；
// isolated=有真隔离边界（显示后端名）；nonIsolated=后端可用但无宿主外隔离，如实说明。
const boundaryText = computed<{ key: string; params?: Record<string, string> }>(() => {
  const probe = vm.boundary
  if (!probe?.probed) return { key: 'vm.boundary.waiting' }
  if (!probe.reachable) return { key: 'vm.boundary.unreachable' }
  if (probe.isolated) return { key: 'vm.boundary.isolated', params: { backend: probe.backend } }
  return { key: 'vm.boundary.nonIsolated', params: { backend: probe.backend } }
})

const boundaryIcon = computed<IconName>(() => {
  const probe = vm.boundary
  if (!probe?.probed) return 'clock'
  if (!probe.reachable) return 'alertTriangle'
  return probe.isolated ? 'shield' : 'monitor'
})

// 沙箱后端现状文案：字段全部来自真实回包，缺失就显示 '?'，不合成「就绪」判定。
const sandboxText = computed<{ key: string; params?: Record<string, string> }>(() => {
  const probe = vm.sandboxStatus
  if (!probe?.probed) return { key: 'vm.sandbox.waiting' }
  if (!probe.reachable) {
    const params: Record<string, string> = { reason: probe.reason }
    return { key: 'vm.sandbox.unreachable', params }
  }
  const params: Record<string, string> = {
    backend: probe.backend || '?',
    isolation: probe.isolation || '?',
    containment: probe.rustExecContainment || '?',
    network: probe.rustExecNetworkMode || '?',
  }
  return { key: 'vm.sandbox.reported', params }
})

const sandboxIcon = computed<IconName>(() => {
  const probe = vm.sandboxStatus
  if (!probe?.probed) return 'clock'
  if (!probe.reachable) return 'alertTriangle'
  return probe.rustExecIsolated ? 'shield' : 'monitor'
})

const firstDisabledReason = computed<string | null>(() => {
  const availability = vm.actionAvailability
  return (
    availability.start ??
    availability.pause ??
    availability.resume ??
    availability.stop ??
    null
  )
})

interface LifecycleAction {
  id: string
  icon: IconName
  primary?: boolean
  reason: string | null
  run: () => void
}

function formatTime(ms: number): string {
  const date = new Date(ms)
  return Number.isNaN(date.getTime()) ? String(ms) : date.toLocaleTimeString()
}

const lifecycleActions = computed<LifecycleAction[]>(() => {
  const availability = vm.actionAvailability
  return [
    {
      id: 'start',
      icon: 'play',
      primary: true,
      reason: availability.start,
      run: () => {
        void vm.start()
      },
    },
    {
      id: 'pause',
      icon: 'pause',
      reason: availability.pause,
      run: () => {
        void vm.pause()
      },
    },
    {
      id: 'resume',
      icon: 'zap',
      reason: availability.resume,
      run: () => {
        void vm.resume()
      },
    },
    {
      id: 'stop',
      icon: 'stop',
      reason: availability.stop,
      run: async () => {
        const ok = await confirm({
          title: t('vm.actions.stopConfirmTitle'),
          body: t('vm.actions.stopConfirmBody'),
          primaryLabel: t('vm.actions.stopConfirmPrimary'),
        })
        if (ok) await vm.stop()
      },
    },
    {
      id: 'snapshot',
      icon: 'camera',
      reason: availability.snapshot,
      run: () => {
        void vm.createSnapshot(snapshotName.value)
      },
    },
    {
      id: 'restore',
      icon: 'archive',
      reason: availability.restore,
      run: async () => {
        const target = vm.snapshots.find((snap) => snap.id === restoreTargetId.value)
        if (!target) return
        const ok = await confirm({
          title: t('vm.actions.restoreConfirmTitle', { name: target.name }),
          body: t('vm.actions.restoreConfirmBody'),
          primaryLabel: t('vm.actions.restoreConfirmPrimary'),
        })
        if (ok) await vm.restoreSnapshot(target.id, target.name)
      },
    },
  ]
})
</script>
