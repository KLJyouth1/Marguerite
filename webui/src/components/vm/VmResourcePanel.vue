<!--
  VmResourcePanel.vue — VM 控制台第二区：资源仪表 + 预算开关。

  诚实纪律：仪表数字只来自网关 vm.telemetry 的真实回包；通道未上线或
  VM 未运行时一律显示「暂无遥测」，绝不画假进度。预算四项开关是用户
  配置，先本地持久化（stores/vm.ts），等 vm.* 上线后由宿主下发。
-->
<template>
  <section class="vm-panel" data-testid="vm-resource-panel">
    <div class="vm-panel__head">
      <h2 class="vm-panel__title">{{ t('vm.resources.heading') }}</h2>
      <span class="vm-badge" data-testid="vm-telemetry-state">{{ telemetryStateLabel }}</span>
    </div>

    <div class="vm-gauges">
      <div v-for="gauge in gauges" :key="gauge.id" class="vm-gauge" :data-testid="`vm-gauge-${gauge.id}`">
        <div class="vm-gauge__head">
          <span>{{ t(`vm.resources.${gauge.id}`) }}</span>
          <span class="vm-gauge__value">{{ gauge.value }}</span>
        </div>
        <div v-if="gauge.percent !== null" class="vm-gauge__track">
          <div
            class="vm-gauge__fill"
            :class="{ 'is-hot': gauge.percent >= 80 }"
            :style="{ width: `${gauge.percent}%` }"
          />
        </div>
        <p v-else class="vm-gauge__empty">{{ t('vm.resources.noTelemetry') }}</p>
      </div>
    </div>
    <p class="vm-panel__hint">{{ t('vm.resources.noTelemetryHint') }}</p>

    <div class="vm-budget">
      <ControlSwitch
        :checked="vm.budget.enabled"
        :label="t('vm.budget.enabled')"
        :caption="t('vm.budget.enabledHint')"
        data-testid="vm-budget-enabled"
        @update:checked="setBudget('enabled', $event)"
      />
      <div class="vm-budget__row">
        <label class="vm-budget__label" for="vm-compute-cap">
          {{ t('vm.budget.computeCap') }}
          <small class="vm-budget__caption">{{ t('vm.budget.computeCapHint') }}</small>
        </label>
        <input
          id="vm-compute-cap"
          class="vm-input"
          type="number"
          min="1"
          max="100"
          step="5"
          :value="vm.budget.computeCapPercent"
          :disabled="!vm.budget.enabled"
          data-testid="vm-budget-compute"
          @change="onNumber('computeCapPercent', $event, 1, 100)"
        />
      </div>
      <div class="vm-budget__row">
        <label class="vm-budget__label" for="vm-memory-mb">
          {{ t('vm.budget.memoryMb') }}
          <small class="vm-budget__caption">{{ t('vm.budget.memoryMbHint') }}</small>
        </label>
        <input
          id="vm-memory-mb"
          class="vm-input"
          type="number"
          min="512"
          max="262144"
          step="512"
          :value="vm.budget.memoryMb"
          :disabled="!vm.budget.enabled"
          data-testid="vm-budget-memory"
          @change="onNumber('memoryMb', $event, 512, 262144)"
        />
      </div>
      <div class="vm-budget__row">
        <label class="vm-budget__label" for="vm-disk-gb">
          {{ t('vm.budget.diskGb') }}
          <small class="vm-budget__caption">{{ t('vm.budget.diskGbHint') }}</small>
        </label>
        <input
          id="vm-disk-gb"
          class="vm-input"
          type="number"
          min="10"
          max="4096"
          step="10"
          :value="vm.budget.diskGb"
          :disabled="!vm.budget.enabled"
          data-testid="vm-budget-disk"
          @change="onNumber('diskGb', $event, 10, 4096)"
        />
      </div>
      <div class="vm-budget__row">
        <label class="vm-budget__label" for="vm-idle-min">
          {{ t('vm.budget.idleSuspend') }}
          <small class="vm-budget__caption">{{ t('vm.budget.idleSuspendHint') }}</small>
        </label>
        <input
          id="vm-idle-min"
          class="vm-input"
          type="number"
          min="0"
          max="1440"
          step="5"
          :value="vm.budget.idleSuspendMinutes"
          :disabled="!vm.budget.enabled"
          data-testid="vm-budget-idle"
          @change="onNumber('idleSuspendMinutes', $event, 0, 1440)"
        />
      </div>
      <ControlSwitch
        :checked="vm.budget.autoStart"
        :label="t('vm.budget.autoStart')"
        :caption="t('vm.budget.autoStartHint')"
        data-testid="vm-budget-autostart"
        @update:checked="setBudget('autoStart', $event)"
      />
    </div>
  </section>
</template>

<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import ControlSwitch from '@/components/ControlSwitch.vue'
import { useVmStore } from '@/stores/vm'

const { t } = useI18n()
const vm = useVmStore()

interface GaugeView {
  id: 'cpu' | 'memory' | 'disk'
  percent: number | null
  value: string
}

const telemetryLive = computed(
  () => vm.status === 'running' && vm.telemetry !== null,
)

const telemetryStateLabel = computed(() => {
  if (!vm.vmApiAvailable) return t('vm.reasons.gatewayPending')
  if (telemetryLive.value) return t('vm.resources.live')
  return t('vm.resources.noTelemetry')
})

function clampPercent(v: number): number {
  return Math.max(0, Math.min(100, Math.round(v)))
}

const gauges = computed<GaugeView[]>(() => {
  const data = vm.telemetry
  const cpu = data?.cpuPercent ?? null
  const memUsed = data?.memUsedMb ?? null
  const memTotal = data?.memTotalMb ?? null
  const diskUsed = data?.diskUsedGb ?? null
  const diskTotal = data?.diskTotalGb ?? null
  return [
    {
      id: 'cpu',
      percent: telemetryLive.value && cpu !== null ? clampPercent(cpu) : null,
      value: cpu !== null ? `${clampPercent(cpu)}%` : '—',
    },
    {
      id: 'memory',
      percent:
        telemetryLive.value && memUsed !== null && memTotal
          ? clampPercent((memUsed / memTotal) * 100)
          : null,
      value:
        memUsed !== null && memTotal
          ? `${memUsed} / ${memTotal} MB`
          : '—',
    },
    {
      id: 'disk',
      percent:
        telemetryLive.value && diskUsed !== null && diskTotal
          ? clampPercent((diskUsed / diskTotal) * 100)
          : null,
      value:
        diskUsed !== null && diskTotal
          ? `${diskUsed} / ${diskTotal} GB`
          : '—',
    },
  ]
})

function setBudget(key: 'enabled' | 'autoStart', value: boolean): void {
  vm.updateBudget({ [key]: value } as Partial<typeof vm.budget>, {
    key: `budget.${key}`,
    value: String(value),
  })
}

function onNumber(
  key: 'computeCapPercent' | 'memoryMb' | 'diskGb' | 'idleSuspendMinutes',
  event: Event,
  min: number,
  max: number,
): void {
  const raw = Number((event.target as HTMLInputElement).value)
  const value = Number.isFinite(raw) ? Math.min(max, Math.max(min, Math.round(raw))) : vm.budget[key]
  vm.updateBudget({ [key]: value } as Partial<typeof vm.budget>, {
    key: `budget.${key}`,
    value,
  })
}
</script>
